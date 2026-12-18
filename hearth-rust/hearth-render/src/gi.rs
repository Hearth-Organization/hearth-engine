//! World-space light from all round (Lumen Lite-style, our own take): a grid of light probes round the camera, each
//! remembering the light that reaches it from six ways (an "ambient cube"), so indoors is lit by the room instead of
//! the sky, colour bleeds off walls, and it works off screen. The grid moves with the camera in whole cells (a probe
//! leaving one side becomes a new one on the other); a few probes are photographed again each frame, as six tiny
//! views drawn with the scene's own lighting (that light includes the grid's, so light bounces more each time), and
//! a small compute pass turns each view into the probe's colour that way. Points are lit by the eight probes round
//! them, the ones behind the surface counting less (less light through walls). Screen-space bounce (`Post::bounce`)
//! still adds the near detail on top.

use glam::{IVec3, Vec3};

/// The grid's size and how quickly it's kept up to date.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum GiVolume {
    /// Light from all round is the sky's (or the ambient colour) and the reflection probes'.
    #[default]
    Off,
    /// The i3/Intel laptop: 12 x 12 x 6 probes 3 m apart (36 m across), 1 photographed a frame, 8-pixel views.
    Low,
    /// 16 x 16 x 8 probes 2 m apart (32 m across), 3 a frame, 16-pixel views.
    Medium,
    /// 24 x 24 x 12 probes 1.5 m apart (36 m across), 8 a frame, 16-pixel views (the RTX 5070).
    High,
}

impl GiVolume {
    pub const ALL: [GiVolume; 4] = [GiVolume::Off, GiVolume::Low, GiVolume::Medium, GiVolume::High];

    /// Probes across, along and up.
    pub fn dims(self) -> [i32; 3] {
        match self {
            GiVolume::Off => [0, 0, 0],
            GiVolume::Low => [12, 12, 6],
            GiVolume::Medium => [16, 16, 8],
            GiVolume::High => [24, 24, 12],
        }
    }

    /// Metres between probes.
    pub fn spacing(self) -> f32 {
        match self {
            GiVolume::Off | GiVolume::Low => 3.0,
            GiVolume::Medium => 2.0,
            GiVolume::High => 1.5,
        }
    }

    /// Probes photographed a frame.
    pub fn per_frame(self) -> usize {
        match self {
            GiVolume::Off => 0,
            GiVolume::Low => 1,
            GiVolume::Medium => 3,
            GiVolume::High => 8,
        }
    }

    /// Each of a probe's six views (pixels across).
    pub fn view_size(self) -> u32 {
        match self {
            GiVolume::Low => 8,
            _ => 16,
        }
    }

    pub fn probes(self) -> usize {
        let [x, y, z] = self.dims();
        (x * y * z) as usize
    }

    pub fn name(self) -> &'static str {
        match self {
            GiVolume::Off => "Off",
            GiVolume::Low => "Low",
            GiVolume::Medium => "Medium",
            GiVolume::High => "High",
        }
    }
}

/// The most probes photographed in one frame at any setting.
pub const MOST_PER_FRAME: usize = 8;

/// The grid's bookkeeping (CPU side): which world cell each slot holds and when it was last photographed. A cell's
/// slot is its coordinates wrapped round the grid's size, so moving the grid only changes the slots that fall off one
/// side and come back on the other.
#[derive(Debug, Default)]
pub struct GiGrid {
    dims: [i32; 3],
    spacing: f32,
    /// The lowest cell in the grid now.
    pub base: IVec3,
    /// Per slot: the cell it holds, the frame it was photographed (None: not yet) and the frame it got that cell.
    slots: Vec<(IVec3, Option<u64>, u64)>,
    frame: u64,
}

impl GiGrid {
    pub fn new(s: GiVolume) -> GiGrid {
        let dims = s.dims();
        GiGrid { dims, spacing: s.spacing(), base: IVec3::new(i32::MIN / 2, 0, 0), slots: vec![(IVec3::new(i32::MIN / 2, 0, 0), None, 0); s.probes()], frame: 0 }
    }

    pub fn spacing(&self) -> f32 {
        self.spacing
    }

    pub fn dims(&self) -> [i32; 3] {
        self.dims
    }

    /// A cell's slot (its coordinates wrapped round the grid).
    pub fn slot(&self, cell: IVec3) -> usize {
        let [dx, dy, dz] = self.dims;
        let w = |v: i32, d: i32| v.rem_euclid(d.max(1));
        ((w(cell.z, dz) * dy + w(cell.y, dy)) * dx + w(cell.x, dx)) as usize
    }

    /// Where a cell's probe is in the world: its middle (so a floor at a whole number of metres isn't on a probe).
    pub fn position(&self, cell: IVec3) -> Vec3 {
        (cell.as_vec3() + Vec3::splat(0.5)) * self.spacing
    }

    /// Centres the grid on the camera; returns the slots whose cell changed (forgotten: their light must be cleared).
    pub fn follow(&mut self, eye: Vec3) -> Vec<usize> {
        self.frame += 1;
        let half = IVec3::new(self.dims[0] / 2, self.dims[1] / 2, self.dims[2] / 2);
        let base = (eye / self.spacing - Vec3::splat(0.5)).floor().as_ivec3() - half + IVec3::ONE;
        let mut changed = Vec::new();
        if base == self.base {
            return changed;
        }
        self.base = base;
        for z in 0..self.dims[2] {
            for y in 0..self.dims[1] {
                for x in 0..self.dims[0] {
                    let cell = base + IVec3::new(x, y, z);
                    let s = self.slot(cell);
                    if self.slots[s].0 != cell {
                        self.slots[s] = (cell, None, self.frame);
                        changed.push(s);
                    }
                }
            }
        }
        changed
    }

    /// The probes to photograph this frame (at most `budget`), by how near the camera they are (in cells) less half
    /// a cell for every frame since they were last photographed (or got their cell), never-photographed ones two
    /// cells ahead: probes near the camera come round every few frames, far ones now and then, every one in the end.
    /// Each is marked photographed now.
    pub fn pick(&mut self, eye: Vec3, budget: usize) -> Vec<(usize, IVec3)> {
        let sp = self.spacing;
        let now = self.frame;
        let mut order: Vec<(f32, usize)> = self
            .slots
            .iter()
            .enumerate()
            .map(|(s, (cell, when, got))| {
                let d = ((cell.as_vec3() + Vec3::splat(0.5)) * sp).distance(eye) / sp;
                let key = match when {
                    Some(w) => d - 0.5 * now.saturating_sub(*w) as f32,
                    None => d - 2.0 - 0.5 * now.saturating_sub(*got) as f32,
                };
                (key, s)
            })
            .collect();
        let n = budget.min(order.len());
        if n == 0 {
            return Vec::new();
        }
        order.select_nth_unstable_by(n - 1, |a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        order.truncate(n);
        order.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        order
            .into_iter()
            .map(|(_, s)| {
                self.slots[s].1 = Some(self.frame);
                (s, self.slots[s].0)
            })
            .collect()
    }

    /// Probes photographed at least once.
    pub fn ready(&self) -> usize {
        self.slots.iter().filter(|s| s.1.is_some()).count()
    }
}

/// What the compute pass is told: how many probes, and each one's slot and first view.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Jobs {
    count: [u32; 4],
    slots: [[u32; 4]; MOST_PER_FRAME],
}

/// The grid on the graphics card: each probe's six colours (rgb, and w 1 once photographed), the views probes are
/// photographed into, and the pass that turns views into colours.
pub(crate) struct GiGpu {
    pub probes: wgpu::Buffer,
    pub views: wgpu::Texture,
    pub depth: wgpu::Texture,
    jobs: wgpu::Buffer,
    layout: wgpu::BindGroupLayout,
    reduce: wgpu::ComputePipeline,
}

/// Bytes per probe (six colours).
pub const PROBE_BYTES: u64 = 6 * 16;

impl GiGpu {
    pub fn new(device: &wgpu::Device, s: GiVolume, hdr: wgpu::TextureFormat, depth_format: wgpu::TextureFormat) -> GiGpu {
        let probes = device.create_buffer(&wgpu::BufferDescriptor { label: Some("gi probes"), size: (s.probes().max(1) as u64) * PROBE_BYTES, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let vs = if s == GiVolume::Off { 1 } else { s.view_size() };
        let views = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("gi probe views"),
            size: wgpu::Extent3d { width: vs, height: vs, depth_or_array_layers: (6 * MOST_PER_FRAME) as u32 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: hdr,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let depth = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("gi probe depth"),
            size: wgpu::Extent3d { width: vs, height: vs, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: depth_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let jobs = device.create_buffer(&wgpu::BufferDescriptor { label: Some("gi jobs"), size: std::mem::size_of::<Jobs>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("gi reduce"),
            entries: &[
                wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::COMPUTE, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2Array, multisampled: false }, count: None },
                wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::COMPUTE, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: false }, has_dynamic_offset: false, min_binding_size: None }, count: None },
                wgpu::BindGroupLayoutEntry { binding: 2, visibility: wgpu::ShaderStages::COMPUTE, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None },
            ],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("hearth gi"), source: wgpu::ShaderSource::Wgsl(include_str!("gi.wgsl").into()) });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("gi reduce"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
        let reduce = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some("gi reduce"), layout: Some(&pl), module: &module, entry_point: Some("reduce"), compilation_options: Default::default(), cache: None });
        GiGpu { probes, views, depth, jobs, layout, reduce }
    }

    /// One probe view to draw into (job `j`, `face`).
    pub fn view(&self, j: usize, face: usize) -> wgpu::TextureView {
        self.views.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2), base_array_layer: (j * 6 + face) as u32, array_layer_count: Some(1), ..Default::default() })
    }

    /// Turns this frame's views into their probes' colours (`slots`: each job's probe slot).
    pub fn reduce(&self, device: &wgpu::Device, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, slots: &[usize]) {
        if slots.is_empty() {
            return;
        }
        let mut jobs = Jobs { count: [slots.len().min(MOST_PER_FRAME) as u32, 0, 0, 0], slots: [[0; 4]; MOST_PER_FRAME] };
        for (j, s) in slots.iter().take(MOST_PER_FRAME).enumerate() {
            jobs.slots[j] = [*s as u32, (j * 6) as u32, 0, 0];
        }
        queue.write_buffer(&self.jobs, 0, bytemuck::bytes_of(&jobs));
        let views = self.views.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("gi reduce"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&views) },
                wgpu::BindGroupEntry { binding: 1, resource: self.probes.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: self.jobs.as_entire_binding() },
            ],
        });
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("hearth gi reduce"), timestamp_writes: None });
        pass.set_pipeline(&self.reduce);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups((slots.len().min(MOST_PER_FRAME) * 6) as u32, 1, 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grid_follows_the_camera_and_only_forgets_what_falls_off() {
        let mut g = GiGrid::new(GiVolume::Medium);
        let all = g.follow(Vec3::new(1.5, 1.5, 2.5));
        assert_eq!(all.len(), GiVolume::Medium.probes(), "the first time, every slot is new");
        assert!(g.follow(Vec3::new(1.9, 1.2, 2.2)).is_empty(), "inside the same cell nothing changes");
        // one cell along x: one face of the grid (16 x 8) comes back on the other side
        let moved = g.follow(Vec3::new(3.5, 1.2, 2.2));
        assert_eq!(moved.len(), 16 * 8);
        // every cell in the grid has its own slot
        let mut seen = std::collections::HashSet::new();
        let [dx, dy, dz] = g.dims();
        for z in 0..dz {
            for y in 0..dy {
                for x in 0..dx {
                    assert!(seen.insert(g.slot(g.base + IVec3::new(x, y, z))));
                }
            }
        }
        // the camera is inside the grid, near its middle
        let lo = g.position(g.base);
        let hi = g.position(g.base + IVec3::new(dx - 1, dy - 1, dz - 1));
        let eye = Vec3::new(3.5, 1.2, 2.2);
        assert!(eye.cmpgt(lo).all() && eye.cmplt(hi).all(), "{lo} {eye} {hi}");
    }

    #[test]
    fn nearest_probes_are_photographed_first_then_the_oldest() {
        let s = GiVolume::Low;
        let mut g = GiGrid::new(s);
        let eye = Vec3::new(10.0, 10.0, 2.0);
        g.follow(eye);
        let first = g.pick(eye, 4);
        assert_eq!(first.len(), 4);
        for (_, cell) in &first {
            assert!(g.position(*cell).distance(eye) <= s.spacing() * 1.8, "near the camera first: {cell}");
        }
        // frame by frame every probe is photographed in the end, the near ones again and again meanwhile
        let total = s.probes();
        let nearest = first[0].0;
        let mut nearest_again = 0;
        for _ in 0..2000 {
            g.follow(eye);
            let picked = g.pick(eye, 8);
            nearest_again += picked.iter().filter(|(s, _)| *s == nearest).count();
            if g.ready() == total {
                break;
            }
        }
        assert_eq!(g.ready(), total, "every probe photographed");
        assert!(nearest_again >= 1, "the nearest came round again {nearest_again} times meanwhile");
        assert!(GiGrid::new(GiVolume::Off).pick(eye, 4).is_empty());
    }

    #[test]
    fn the_gi_shaders_are_valid_wgsl() {
        let src = include_str!("gi.wgsl");
        let m = naga::front::wgsl::parse_str(src).unwrap_or_else(|e| panic!("{}", e.emit_to_string(src)));
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&m).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(std::mem::size_of::<Jobs>(), 16 + 16 * MOST_PER_FRAME);
    }
}
