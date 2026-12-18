//! Nanite-style detail drawn by the graphics card (the GPU-driven half, built from Nanite's public talks, nothing
//! copied). A detail model's pieces sit in a pool of page slots on the card, with a table of its pieces; each frame a
//! compute pass (`detail_cut.wgsl`) picks the pieces for the camera by the same rule as `hearth_detail::pages::
//! Paged::cut`, keeps the ones in view and writes their triangles into an index list that one indirect draw draws.
//! The processor never builds index lists any more (it still does when `Renderer::detail_on_gpu` is off: the
//! fallback for weak cards). Models read from a paged `.hdetail` file stream their pages in from the file on another
//! thread as the camera wants them, the finest let go first when the pool is full.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use hearth_detail::pages::{self, PageData, Paged, NONE};
use wgpu::util::DeviceExt;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuCluster {
    lod: [f32; 4],
    parent: [f32; 4],
    bounds: [f32; 4],
    error: f32,
    parent_error: f32,
    first: u32,
    count: u32,
    flags: u32,
    pad: [u32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct CutParams {
    pub model: [[f32; 4]; 4],
    pub planes: [[f32; 4]; 6],
    pub camera: [f32; 4],
    pub info: [f32; 4],
    pub counts: [u32; 4],
}

pub(crate) struct CutPass {
    pub layout: wgpu::BindGroupLayout,
    pub pipeline: wgpu::ComputePipeline,
}

impl CutPass {
    pub fn new(device: &wgpu::Device) -> CutPass {
        let e = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::COMPUTE, ty, count: None };
        let storage = |read_only| wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only }, has_dynamic_offset: false, min_binding_size: None };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("detail: cut"),
            entries: &[e(0, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }), e(1, storage(true)), e(2, storage(true)), e(3, storage(false)), e(4, storage(false))],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("hearth detail: cut"), source: wgpu::ShaderSource::Wgsl(include_str!("detail_cut.wgsl").into()) });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("detail: cut"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some("hearth detail: cut"), layout: Some(&pl), module: &shader, entry_point: Some("main"), compilation_options: Default::default(), cache: None });
        CutPass { layout, pipeline }
    }
}

/// One placed detail model's index lists this frame (the camera's from the start, the near sun shadow's from
/// `capacity` on) and their draws (counted on the card).
pub(crate) struct Lists {
    pub out: wgpu::Buffer,
    /// The camera's draw and its cut's numbers.
    pub args: wgpu::Buffer,
    pub uniform: wgpu::Buffer,
    /// The near sun shadow's (culled to its box), when there is one.
    pub shadow: Option<(wgpu::Buffer, wgpu::Buffer)>,
    pub capacity: u64,
    /// The pieces' triangles by the processor's own count of the same cut (before culling to the view), for the
    /// frame's numbers.
    pub triangles: u32,
}

impl Lists {
    pub fn new(device: &wgpu::Device, capacity: u64, shadow: bool) -> Lists {
        let out = device.create_buffer(&wgpu::BufferDescriptor { label: Some("detail: drawn pieces"), size: capacity.max(3) * 8, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::INDEX, mapped_at_creation: false });
        let args = || device.create_buffer(&wgpu::BufferDescriptor { label: Some("detail: draw"), size: 20, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
        let uniform = || device.create_buffer(&wgpu::BufferDescriptor { label: Some("detail: cut"), size: std::mem::size_of::<CutParams>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        Lists { out, args: args(), uniform: uniform(), shadow: if shadow { Some((args(), uniform())) } else { None }, capacity, triangles: 0 }
    }
}

/// Reads pages from a paged file on another thread.
struct Reader {
    ask: Sender<u32>,
    got: Receiver<(u32, Result<PageData, String>)>,
}

impl Reader {
    fn start(path: PathBuf, table: Vec<pages::Page>) -> Option<Reader> {
        let (ask, asked) = channel::<u32>();
        let (give, got) = channel();
        std::thread::Builder::new()
            .name("detail pages".into())
            .spawn(move || {
                while let Ok(p) = asked.recv() {
                    let r = table.get(p as usize).ok_or_else(|| format!("there's no page {p}")).and_then(|pg| pages::read_page_from(&path, pg));
                    if give.send((p, r)).is_err() {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Reader { ask, got })
    }
}

/// A detail model on the graphics card: its pieces' table and a pool of page slots.
pub(crate) struct Pool {
    pub paged: Paged,
    slots: Vec<Option<u32>>,
    slot_of: HashMap<u32, u32>,
    max_v: u32,
    max_i: u32,
    pub vertices: wgpu::Buffer,
    pub skin: wgpu::Buffer,
    indices: wgpu::Buffer,
    clusters: wgpu::Buffer,
    dirty: bool,
    pub bounds: (Vec3, Vec3),
    reader: Option<Reader>,
    in_flight: Vec<u32>,
    /// Pages read but waiting for what they need.
    waiting: Vec<(u32, PageData)>,
    /// From where it was last seen (its own space), pixels per unit and the most pixels an error may look.
    pub seen_from: Option<([f32; 3], f32, f32)>,
    pub notes: Vec<String>,
}

fn pool_bounds(p: &Paged) -> (Vec3, Vec3) {
    let mut lo = Vec3::splat(f32::MAX);
    let mut hi = Vec3::splat(f32::MIN);
    for c in &p.clusters {
        let s = c.cluster.bounds;
        let centre = Vec3::from(s.center);
        lo = lo.min(centre - Vec3::splat(s.radius));
        hi = hi.max(centre + Vec3::splat(s.radius));
    }
    if lo.x > hi.x {
        (Vec3::ZERO, Vec3::ZERO)
    } else {
        (lo, hi)
    }
}

impl Pool {
    /// A pool with room for `slots` pages (at least what's in memory already, and the pinned pages and a few more).
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, paged: Paged, slots: u32, file: Option<PathBuf>) -> Result<Pool, String> {
        if paged.clusters.is_empty() {
            return Err("the detail model has no pieces".into());
        }
        let (max_v, max_i) = paged.largest_page();
        let (max_v, max_i) = (max_v.max(3), max_i.max(3));
        let pinned = paged.pages.iter().filter(|p| p.pinned).count() as u32;
        let resident = paged.resident_pages() as u32;
        let slots = slots.max(resident).max(pinned + 8).min(paged.pages.len() as u32).max(1);
        let v_bytes = slots as u64 * max_v as u64 * 32;
        let i_bytes = slots as u64 * max_i as u64 * 4;
        let limit = device.limits().max_storage_buffer_binding_size as u64;
        if i_bytes > limit {
            return Err(format!("the detail model's page pool ({} MB of triangles) is bigger than this card allows; use a smaller pool", i_bytes >> 20));
        }
        let vertices = device.create_buffer(&wgpu::BufferDescriptor { label: Some("detail: page pool vertices"), size: v_bytes, usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let skin = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("detail: page pool skin"), contents: &vec![0u8; (slots as u64 * max_v as u64 * 8) as usize], usage: wgpu::BufferUsages::VERTEX });
        let indices = device.create_buffer(&wgpu::BufferDescriptor { label: Some("detail: page pool triangles"), size: i_bytes, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let clusters = device.create_buffer(&wgpu::BufferDescriptor { label: Some("detail: pieces"), size: (paged.clusters.len() * std::mem::size_of::<GpuCluster>()) as u64, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let reader = file.as_ref().and_then(|f| Reader::start(f.clone(), paged.pages.clone()));
        let bounds = pool_bounds(&paged);
        let mut pool = Pool { paged, slots: vec![None; slots as usize], slot_of: HashMap::new(), max_v, max_i, vertices, skin, indices, clusters, dirty: true, bounds, reader, in_flight: Vec::new(), waiting: Vec::new(), seen_from: None, notes: Vec::new() };
        // What's in memory already goes in, coarsest first.
        for p in 0..pool.paged.pages.len() as u32 {
            if pool.paged.resident(p) {
                let slot = pool.free_slot().ok_or("the page pool is too small for what's in memory")?;
                pool.write_page(queue, p, slot);
            }
        }
        pool.write_table(queue);
        Ok(pool)
    }

    /// Index-list room needed for the most it can draw (every slot full).
    pub fn capacity(&self) -> u64 {
        self.slots.len() as u64 * self.max_i as u64
    }

    pub fn clusters(&self) -> &wgpu::Buffer {
        &self.clusters
    }

    pub fn indices(&self) -> &wgpu::Buffer {
        &self.indices
    }

    fn free_slot(&self) -> Option<u32> {
        self.slots.iter().position(|s| s.is_none()).map(|s| s as u32)
    }

    fn write_page(&mut self, queue: &wgpu::Queue, page: u32, slot: u32) {
        let Some(d) = self.paged.page_data(page) else { return };
        let verts: Vec<crate::Vertex> = d.vertices.iter().map(|v| crate::Vertex { pos: v.pos, normal: v.normal, uv: v.uv }).collect();
        let base = slot * self.max_v;
        let idx: Vec<u32> = d.indices.iter().map(|i| i + base).collect();
        if !verts.is_empty() {
            queue.write_buffer(&self.vertices, base as u64 * 32, bytemuck::cast_slice(&verts));
        }
        if !idx.is_empty() {
            queue.write_buffer(&self.indices, slot as u64 * self.max_i as u64 * 4, bytemuck::cast_slice(&idx));
        }
        self.slots[slot as usize] = Some(page);
        self.slot_of.insert(page, slot);
        self.dirty = true;
    }

    /// The pieces' table as the card reads it (where each one's triangles are in the pool, and what's in memory).
    fn write_table(&mut self, queue: &wgpu::Queue) {
        let p = &self.paged;
        let table: Vec<GpuCluster> = p
            .clusters
            .iter()
            .map(|c| {
                let resident = p.resident(c.page);
                let slot = self.slot_of.get(&c.page).copied();
                let mut flags = 0u32;
                if resident && slot.is_some() {
                    flags |= 1;
                }
                if p.group_in(c.made_from) {
                    flags |= 2;
                }
                if p.group_in(c.group) {
                    flags |= 4;
                }
                if c.group != NONE {
                    flags |= 8;
                }
                if c.made_from != NONE {
                    flags |= 16;
                }
                let s = |x: &hearth_detail::math::Sphere| [x.center[0], x.center[1], x.center[2], x.radius];
                GpuCluster {
                    lod: s(&c.cluster.lod_bounds),
                    parent: s(&c.cluster.parent_bounds),
                    bounds: s(&c.cluster.bounds),
                    error: c.cluster.error,
                    parent_error: c.cluster.parent_error,
                    first: slot.map(|s| s * self.max_i + c.cluster.first_index).unwrap_or(0),
                    count: c.cluster.index_count,
                    flags,
                    pad: [0; 3],
                }
            })
            .collect();
        queue.write_buffer(&self.clusters, 0, bytemuck::cast_slice(&table));
        self.dirty = false;
    }

    /// Puts a page that was read into a slot (letting the page used longest ago go when the pool is full). Err when
    /// it can't go in yet (what it needs isn't in) or there's no room.
    fn place(&mut self, queue: &wgpu::Queue, page: u32, data: PageData) -> Result<(), (String, Option<PageData>)> {
        if self.paged.resident(page) {
            return Ok(());
        }
        if let Some(n) = self.paged.needs(page).iter().find(|&&n| !self.paged.resident(n)) {
            return Err((format!("page {page} needs page {n} first"), Some(data)));
        }
        let slot = match self.free_slot() {
            Some(s) => s,
            None => {
                let Some(gone) = self.paged.evict_oldest() else { return Err(("the page pool is full of pages still needed".into(), None)) };
                let s = self.slot_of.remove(&gone).unwrap_or(0);
                self.slots[s as usize] = None;
                self.dirty = true;
                s
            }
        };
        self.paged.insert(page, data).map_err(|e| (e, None))?;
        self.write_page(queue, page, slot);
        Ok(())
    }

    /// Takes in pages that were read and asks for the ones the camera wants next (a few at a time). Gives how many
    /// went in.
    pub fn stream(&mut self, queue: &wgpu::Queue, at_once: usize) -> usize {
        let mut placed = 0;
        if let Some(r) = &self.reader {
            while let Ok((p, got)) = r.got.try_recv() {
                self.in_flight.retain(|&x| x != p);
                match got {
                    Ok(d) => self.waiting.push((p, d)),
                    Err(e) => self.notes.push(format!("a detail page couldn't be read: {e}")),
                }
            }
        }
        // Coarsest first: a page waits until what it needs is in.
        self.waiting.sort_by_key(|(p, _)| *p);
        let waiting = std::mem::take(&mut self.waiting);
        for (p, d) in waiting {
            match self.place(queue, p, d) {
                Ok(()) => placed += 1,
                Err((_, Some(d))) => self.waiting.push((p, d)),
                Err((e, None)) => self.notes.push(e),
            }
        }
        if let (Some(r), Some((camera, ppu, max))) = (&self.reader, self.seen_from) {
            let want = self.paged.wanted(camera, ppu, max);
            for p in want {
                if self.in_flight.len() >= at_once {
                    break;
                }
                if self.in_flight.contains(&p) || self.waiting.iter().any(|(w, _)| *w == p) {
                    continue;
                }
                if r.ask.send(p).is_ok() {
                    self.in_flight.push(p);
                }
            }
        }
        if self.dirty {
            self.write_table(queue);
        }
        placed
    }

    /// Still reading pages, or holding read ones.
    pub fn busy(&self) -> bool {
        !self.in_flight.is_empty() || !self.waiting.is_empty()
    }

    /// The pieces to draw from `camera` (the model's space), by the processor (the fallback, and the frame's count).
    pub fn cut(&self, camera: [f32; 3], ppu: f32, max_pixels: f32) -> Vec<u32> {
        self.paged.cut(camera, ppu, max_pixels)
    }

    /// The pieces' triangles in the pool's vertex numbers (the processor fallback's index list).
    pub fn indices_of(&self, clusters: &[u32]) -> Vec<u32> {
        let mut out = Vec::new();
        for &c in clusters {
            let pc = &self.paged.clusters[c as usize];
            let (Some(d), Some(&slot)) = (self.paged.page_data(pc.page), self.slot_of.get(&pc.page)) else { continue };
            let base = slot * self.max_v;
            out.extend(d.indices[pc.cluster.first_index as usize..(pc.cluster.first_index + pc.cluster.index_count) as usize].iter().map(|i| i + base));
        }
        out
    }
}

/// A paged model from a file: its table and the pinned pages read now (the rest stream in).
pub(crate) fn open(path: &Path) -> Result<Paged, String> {
    let mut paged = pages::open_table(path)?;
    for p in 0..paged.pages.len() as u32 {
        if paged.pages[p as usize].pinned {
            let d = pages::read_page_from(path, &paged.pages[p as usize])?;
            paged.insert(p, d)?;
        }
    }
    Ok(paged)
}

/// The cut's numbers for one placed model.
pub(crate) fn params(transform: &Mat4, planes: Option<[[f32; 4]; 6]>, camera: [f32; 3], ppu: f32, max_pixels: f32, clusters: u32, offset: u32) -> CutParams {
    let (scale, _, _) = transform.to_scale_rotation_translation();
    let per_row = clusters.clamp(1, 65535);
    CutParams {
        model: transform.to_cols_array_2d(),
        planes: planes.unwrap_or([[0.0; 4]; 6]),
        camera: [camera[0], camera[1], camera[2], ppu],
        info: [max_pixels, scale.abs().max_element(), if planes.is_some() { 1.0 } else { 0.0 }, 0.0],
        counts: [clusters, per_row, offset, 0],
    }
}

/// Workgroups for a cut: one per piece, in rows of at most 65535.
pub(crate) fn groups(clusters: u32) -> (u32, u32) {
    let per_row = clusters.clamp(1, 65535);
    (per_row, clusters.div_ceil(per_row).max(1))
}
