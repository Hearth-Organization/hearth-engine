//! Water surfaces (water.wgsl): refraction (the bottom seen through it, bent by the waves), absorption and the
//! water's own colour with depth, reflections traced across the screen and the sky, the sun's glitter, caustics on
//! the bottom and foam along shores and wakes. Drawn after the solid things, from copies of the picture and its
//! depth, so the water sees what's under and around it.

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};

/// A flat stretch of water (a lake, a river's reach, the sea along a causeway): its waves are in how it's lit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Water {
    /// The middle; its z is the surface's height.
    pub center: Vec3,
    /// Across x and y (metres).
    pub size: [f32; 2],
    /// How much each colour (red, green, blue) fades every metre through it: clear sea water loses red first.
    pub absorb: [f32; 3],
    /// The water's own colour, seen where it's deep (linear).
    pub color: [f32; 3],
    /// How rough the surface is (0 a mirror, 1 choppy and dull).
    pub roughness: f32,
    /// How strong the small waves are (0 flat), and how long (metres).
    pub ripples: f32,
    pub ripple_size: f32,
    /// Which way and how fast it flows (metres a second): a river.
    pub flow: [f32; 2],
    /// How much the bottom is bent by the waves (0 none, 1 a lot).
    pub refraction: f32,
    /// How much of what's around is reflected (0 only the sky).
    pub reflections: f32,
    /// Light rippling on the bottom (0 none).
    pub caustics: f32,
    /// Mirror reflections of what's around, off screen too (the scene drawn again from under the surface): sharp
    /// reflections of the far bank, the train on the causeway. Costs a second, half-size view. Off: traced across the
    /// screen only.
    pub planar: bool,
    /// Big waves that move the surface itself (four travelling waves across the flow): how high (metres,
    /// 0 a flat surface) and how long the longest are (metres). The sea along a causeway, a wind-blown lake.
    pub waves: f32,
    pub wave_length: f32,
    /// Foam along shores and around things standing in it, and from `foam_map` (0 none).
    pub foam: f32,
    /// How it falls away: metres up for each metre along x and y (a river running downhill). 0: level.
    pub tilt: [f32; 2],
    /// The game's own waves: a normal map over `map_center`/`map_size` (a compute shader's NORMALS: wakes).
    pub normal_map: Option<crate::TextureId>,
    /// Foam where its red is (a compute shader's WAVES height, a painted mask), over the same area.
    /// Where it's see-through (alpha under a half) there's no water at all: a flood's own ragged edge.
    pub foam_map: Option<crate::TextureId>,
    pub map_center: [f32; 2],
    pub map_size: [f32; 2],
    /// The open sea: real swell and chop out to the horizon, breaking on its shores (`waves` and `wave_length` don't count).
    pub ocean: Option<Ocean>,
}

/// The state of the sea.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ocean {
    /// How high its waves stand, trough to crest, as a sailor would say it (metres): 0.3 a calm day, 1.5 a fresh breeze, 4 a storm.
    pub height: f32,
    /// Which way the wind drives them (radians from +x).
    pub wind: f32,
    /// The planet's radius, the sea bending away with it from the middle of the map (metres; 0: flat).
    pub round: f32,
    /// How open the water is where the camera is (0 on the beach, 1 out at sea).
    pub open: f32,
    /// How deep it is and how far off the shore, over `shore_center`/`shore_size`: red the depth (0 to 25.5 m), green the
    /// metres to the shoreline (0 to 255).
    pub shore: Option<crate::TextureId>,
    pub shore_center: [f32; 2],
    pub shore_size: [f32; 2],
}

impl Default for Ocean {
    fn default() -> Ocean {
        Ocean { height: 1.0, wind: 0.6, round: 0.0, open: 1.0, shore: None, shore_center: [0.0; 2], shore_size: [1.0; 2] }
    }
}

/// How many trains of waves make a sea.
pub const TRAINS: usize = 20;

impl Ocean {
    /// Its trains of waves, longest first: the way each runs times its wavenumber (x, y), how fast its phase runs (radians a
    /// second), how high it is (metres); the last number of the pair is how sharp the crests can be drawn. The lengths never
    /// change, only how much of each there is, so a rising sea grows and doesn't jump.
    pub fn trains(&self) -> ([[f32; 4]; TRAINS], f32) {
        // (which way each strays from the wind's, and where it starts: uneven, so no two ever keep step)
        const STRAY: [f32; TRAINS] = [0.10, -0.42, 0.55, -0.16, 0.34, -0.71, 0.05, 0.82, -0.36, 0.61, -0.92, 0.22, -0.58, 0.97, -0.08, 0.46, -0.79, 0.70, -0.27, 0.88];
        let height = self.height.max(0.02);
        // a wind that raises them so high makes the most of waves about this long
        let peak = (26.0 * height).clamp(6.0, 130.0);
        let mut out = [[0.0f32; 4]; TRAINS];
        let mut sum = 0.0;
        for (k, w) in out.iter_mut().enumerate() {
            let long = 170.0 * 0.785f32.powi(k as i32);
            let kk = std::f32::consts::TAU / long;
            let a = self.wind + STRAY[k] * (0.42 + 0.045 * k as f32);
            let much = long / peak * (-0.625 * (long / peak).powi(2)).exp();
            sum += much * much * 0.5;
            *w = [a.cos() * kk, a.sin() * kk, (9.81 * kk).sqrt(), much];
        }
        let scale = height / 4.0 / sum.sqrt().max(1e-6);
        let mut steep = 0.0;
        for w in &mut out {
            w[3] *= scale;
            steep += w[3] * (w[0] * w[0] + w[1] * w[1]).sqrt();
        }
        (out, (0.92 / steep.max(0.01)).min(1.15))
    }

    /// The sea's top over a spot (metres above its level) and how it slopes there, where the water's `open` so much (0 to 1).
    pub fn at(&self, x: f32, y: f32, t: f32, open: f32) -> (f32, [f32; 2]) {
        let (trains, sharp) = self.trains();
        // (the water that's here came from a little way off: found by going back a few times)
        let (mut px, mut py) = (x, y);
        for _ in 0..3 {
            let (mut dx, mut dy) = (0.0, 0.0);
            for (k, w) in trains.iter().enumerate() {
                let n = (w[0] * w[0] + w[1] * w[1]).sqrt();
                let s = (w[0] * px + w[1] * py - w[2] * t + k as f32 * 2.399).sin() * w[3] * sharp * open;
                dx -= w[0] / n * s;
                dy -= w[1] / n * s;
            }
            (px, py) = (x - dx, y - dy);
        }
        let (mut z, mut slope) = (0.0, [0.0, 0.0]);
        for (k, w) in trains.iter().enumerate() {
            let (s, c) = (w[0] * px + w[1] * py - w[2] * t + k as f32 * 2.399).sin_cos();
            z += w[3] * c * open;
            slope[0] -= w[3] * w[0] * s * open;
            slope[1] -= w[3] * w[1] * s * open;
        }
        (z, slope)
    }

    /// How open the sea is over water so deep, so far off the shore (water.wgsl's `open_at`).
    pub fn open_over(&self, depth: f32, off: f32) -> f32 {
        let ease = |t: f32| { let t = t.clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) };
        ease(depth / (2.4 * self.height + 0.9)) * (0.35 + 0.65 * ease(off / 220.0))
    }
}

impl Default for Water {
    fn default() -> Water {
        Water {
            center: Vec3::ZERO,
            size: [100.0, 100.0],
            absorb: [0.45, 0.09, 0.06],
            color: [0.01, 0.06, 0.08],
            roughness: 0.08,
            ripples: 1.0,
            ripple_size: 2.0,
            flow: [0.0, 0.0],
            refraction: 0.5,
            reflections: 1.0,
            caustics: 0.6,
            planar: false,
            waves: 0.0,
            wave_length: 12.0,
            foam: 0.8,
            normal_map: None,
            foam_map: None,
            tilt: [0.0, 0.0],
            map_center: [0.0, 0.0],
            map_size: [50.0, 50.0],
            ocean: None,
        }
    }
}

impl Water {
    /// Muddy river water: brown, you see a foot or two into it, flowing.
    pub fn river() -> Water {
        Water { absorb: [1.2, 1.4, 1.8], color: [0.06, 0.05, 0.02], caustics: 0.1, flow: [0.6, 0.0], roughness: 0.15, planar: true, ..Water::default() }
    }
    /// A clear mountain lake: you see the stones far down.
    pub fn clear_lake() -> Water {
        Water { absorb: [0.25, 0.05, 0.03], color: [0.005, 0.03, 0.05], ripples: 0.5, caustics: 0.9, planar: true, ..Water::default() }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniform {
    view_proj: [[f32; 4]; 4],
    inv_view_proj: [[f32; 4]; 4],
    eye_time: [f32; 4],
    screen: [f32; 4],
    center: [f32; 4],
    size_flow: [f32; 4],
    absorb: [f32; 4],
    scatter: [f32; 4],
    sun_dir: [f32; 4],
    sun_color: [f32; 4],
    ambient: [f32; 4],
    zenith: [f32; 4],
    horizon: [f32; 4],
    map: [f32; 4],
    mirror_view_proj: [[f32; 4]; 4],
    /// on, the height
    mirror: [f32; 4],
    /// big waves: height, longest length, grid cells across
    waves: [f32; 4],
    /// the open sea: its trains; how sharp, how high, the height of its top at the camera, whether there's a shore map; the
    /// shore map's middle and size; which way the camera looks, how far to each side to draw, the finest step, the farthest
    trains: [[f32; 4]; TRAINS],
    sea: [f32; 4],
    shore: [f32; 4],
    fan: [f32; 4],
    /// one over twice the planet's radius
    bend: [f32; 4],
}

/// Rings and spokes of the open sea's surface (finest by the camera).
const RINGS: u32 = 400;
const SPOKES: u32 = 300;

/// Cells across a wavy surface's grid (its corners move with the waves).
pub const WAVE_GRID: u32 = 96;

/// The big waves' height and slope at a place and time (as water.wgsl moves the surface): for floating things.
pub fn wave_at(height: f32, length: f32, flow: [f32; 2], x: f32, y: f32, t: f32) -> (f32, [f32; 2]) {
    let base = flow[1].atan2(flow[0]);
    let (mut z, mut slope) = (0.0, [0.0, 0.0]);
    for (lf, af, turn) in [(1.0f32, 0.5f32, 0.0f32), (0.61, 0.27, 0.6), (0.37, 0.15, -0.9), (0.23, 0.08, 1.7)] {
        let a = base + turn;
        let d = [a.cos(), a.sin()];
        let wl = (length * lf).max(0.1);
        let kk = std::f32::consts::TAU / wl;
        let c = (9.8 / kk).sqrt();
        let ph = kk * (d[0] * x + d[1] * y - c * t);
        let amp = height * af;
        z += amp * ph.sin();
        slope[0] += amp * kk * d[0] * ph.cos();
        slope[1] += amp * kk * d[1] * ph.cos();
    }
    (z, slope)
}

/// The light around, for the water.
pub(crate) struct Around {
    pub view_proj: Mat4,
    pub eye: Vec3,
    pub time: f32,
    pub sun_dir: Vec3,
    pub sun_color: Vec3,
    pub ambient: Vec3,
    pub zenith: Vec3,
    pub horizon: Vec3,
    /// Planar reflections this frame: the mirror view's picture, its view and projection, the height it's for.
    pub mirror: Option<(wgpu::TextureView, Mat4, f32)>,
}

pub(crate) struct WaterPass {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
    /// Under the water (the camera in it): everything fades into the water's colour.
    under: wgpu::RenderPipeline,
    /// Copies of the picture and its depth, as they were before the water.
    copies: Option<(wgpu::Texture, wgpu::Texture, [u32; 2])>,
}

impl WaterPass {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat, depth: wgpu::TextureFormat) -> WaterPass {
        let e = |binding, visibility, ty| wgpu::BindGroupLayoutEntry { binding, visibility, ty, count: None };
        let vf = wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT;
        let f = wgpu::ShaderStages::FRAGMENT;
        let tex = wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("water"),
            entries: &[
                e(0, vf, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }),
                e(1, f, tex),
                e(2, f, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }),
                e(3, f, tex),
                e(4, f, tex),
                e(5, vf, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
                e(6, f, tex),
                e(7, vf, tex),
            ],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("hearth water"), source: wgpu::ShaderSource::Wgsl(include_str!("water.wgsl").into()) });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("water"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("hearth water"),
            layout: Some(&pl),
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_water"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some("fs_water"), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })] }),
            // Seen from above and below.
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
            // Hidden behind what's in front; hides what's under it from what's drawn after (particles, lines).
            depth_stencil: Some(wgpu::DepthStencilState { format: depth, depth_write_enabled: Some(true), depth_compare: Some(wgpu::CompareFunction::Less), stencil: Default::default(), bias: Default::default() }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let under = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("hearth under water"),
            layout: Some(&pl),
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_full"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some("fs_under"), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })] }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState { format: depth, depth_write_enabled: Some(false), depth_compare: Some(wgpu::CompareFunction::Always), stencil: Default::default(), bias: Default::default() }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        WaterPass { layout, pipeline, under, copies: None }
    }

    /// Draws the water surfaces into `color` (the HDR picture) over what's there, writing `depth`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&mut self, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder, color: &wgpu::Texture, depth: &wgpu::Texture, waters: &[Water], a: &Around, textures: &dyn Fn(Option<crate::TextureId>) -> Option<wgpu::TextureView>, sampler: &wgpu::Sampler) {
        if waters.is_empty() {
            return;
        }
        let size = [color.width(), color.height()];
        if self.copies.as_ref().map(|c| c.2 != size).unwrap_or(true) {
            let make = |label, format, usage| {
                device.create_texture(&wgpu::TextureDescriptor { label: Some(label), size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format, usage, view_formats: &[] })
            };
            let u = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST;
            self.copies = Some((make("water: the picture under it", color.format(), u), make("water: the depth under it", depth.format(), u), size));
        }
        let Some((ccopy, dcopy, _)) = &self.copies else { return };
        let extent = wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 };
        encoder.copy_texture_to_texture(color.as_image_copy(), ccopy.as_image_copy(), extent);
        encoder.copy_texture_to_texture(depth.as_image_copy(), dcopy.as_image_copy(), extent);
        let cview = ccopy.create_view(&Default::default());
        let dview = dcopy.create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() });
        let inv = a.view_proj.inverse();
        let white = textures(None);
        let mut groups = Vec::new();
        for wa in waters {
            let nm = wa.normal_map.and_then(|t| textures(Some(t)));
            let fm = wa.foam_map.and_then(|t| textures(Some(t)));
            let sm = wa.ocean.and_then(|o| o.shore).and_then(|t| textures(Some(t)));
            let Some(smv) = sm.clone().or_else(|| white.clone()) else { continue };
            let ahead = { let p = |z: f32| { let q = inv * glam::Vec4::new(0.0, 0.0, z, 1.0); q.truncate() / q.w }; (p(0.5) - p(0.0)).normalize_or(Vec3::Y) };
            let bend = wa.ocean.filter(|o| o.round > 0.0).map_or(0.0, |o| 0.5 / o.round);
            let (trains, sea, shore, fan, top) = match &wa.ocean {
                Some(o) => {
                    let (trains, sharp) = o.trains();
                    let q = [a.eye.x - wa.flow[0] * a.time, a.eye.y - wa.flow[1] * a.time];
                    let top = o.at(q[0], q[1], a.time, o.open).0 + (a.eye.x - wa.center.x) * wa.tilt[0] + (a.eye.y - wa.center.y) * wa.tilt[1] - (a.eye.x * a.eye.x + a.eye.y * a.eye.y) * bend;
                    // (looking well down, it's all round her feet)
                    let steep = ((ahead.z.abs() - 0.25) / 0.35).clamp(0.0, 1.0);
                    let wide = 1.35 + (std::f32::consts::PI - 1.35) * steep;
                    let fine = 0.7 + (a.eye.z - wa.center.z).abs() * 0.10;
                    (trains, [sharp, o.height, top, if sm.is_some() { 1.0 } else { 0.0 }], [o.shore_center[0], o.shore_center[1], o.shore_size[0].max(0.01), o.shore_size[1].max(0.01)], [ahead.y.atan2(ahead.x), wide, fine, (wa.size[0].min(wa.size[1]) * 0.5).min(60_000.0)], top)
                }
                None => ([[0.0; 4]; TRAINS], [0.0; 4], [0.0, 0.0, 1.0, 1.0], [0.0; 4], 0.0),
            };
            let (Some(nmv), Some(fmv)) = (nm.clone().or_else(|| white.clone()), fm.clone().or_else(|| white.clone())) else { continue };
            let u = Uniform {
                view_proj: a.view_proj.to_cols_array_2d(),
                inv_view_proj: inv.to_cols_array_2d(),
                eye_time: a.eye.extend(a.time).to_array(),
                screen: [size[0] as f32, size[1] as f32, wa.refraction.max(0.0), wa.reflections.clamp(0.0, 1.0)],
                center: wa.center.extend(0.0).to_array(),
                size_flow: [wa.size[0].max(0.01), wa.size[1].max(0.01), wa.flow[0], wa.flow[1]],
                absorb: [wa.absorb[0].max(0.0), wa.absorb[1].max(0.0), wa.absorb[2].max(0.0), wa.roughness.clamp(0.0, 1.0)],
                scatter: [wa.color[0], wa.color[1], wa.color[2], wa.ripples.max(0.0)],
                sun_dir: a.sun_dir.extend(wa.ripple_size.max(0.05)).to_array(),
                sun_color: a.sun_color.extend(wa.caustics.max(0.0)).to_array(),
                ambient: a.ambient.extend(wa.foam.max(0.0)).to_array(),
                zenith: a.zenith.extend(if nm.is_some() { 1.0 } else { 0.0 }).to_array(),
                horizon: a.horizon.extend(if fm.is_some() { 1.0 } else { 0.0 }).to_array(),
                map: [wa.map_center[0], wa.map_center[1], wa.map_size[0].max(0.01), wa.map_size[1].max(0.01)],
                mirror_view_proj: a.mirror.as_ref().map(|m| m.1).unwrap_or(Mat4::IDENTITY).to_cols_array_2d(),
                waves: [wa.waves.max(0.0), wa.wave_length.max(0.5), WAVE_GRID as f32, if wa.ocean.is_some() { 1.0 } else { 0.0 }],
                trains,
                sea,
                shore,
                fan,
                bend: [bend, 0.0, 0.0, 0.0],
                mirror: match &a.mirror {
                    Some(m) if wa.planar && (m.2 - wa.center.z).abs() < 0.5 => [1.0, m.2, wa.tilt[0], wa.tilt[1]],
                    _ => [0.0, 0.0, wa.tilt[0], wa.tilt[1]],
                },
            };
            let buffer = wgpu::util::DeviceExt::create_buffer_init(device, &wgpu::util::BufferInitDescriptor { label: Some("water"), contents: bytemuck::bytes_of(&u), usage: wgpu::BufferUsages::UNIFORM });
            let inside = a.eye.z < wa.center.z + top && (a.eye.x - wa.center.x).abs() <= wa.size[0] * 0.5 && (a.eye.y - wa.center.y).abs() <= wa.size[1] * 0.5;
            let verts = if wa.ocean.is_some() { 6 * RINGS * SPOKES } else if wa.waves > 0.0 { 6 * WAVE_GRID * WAVE_GRID } else { 6 };
            groups.push((inside, verts, device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("water"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&cview) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&dview) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&nmv) },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&fmv) },
                    wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(sampler) },
                    wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(a.mirror.as_ref().map(|m| &m.0).unwrap_or(&cview)) },
                    wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::TextureView(&smv) },
                ],
            })));
        }
        let color_view = color.create_view(&Default::default());
        let depth_view = depth.create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("hearth water"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &color_view, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store } })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &depth_view, depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }), stencil_ops: None }),
            occlusion_query_set: None,
            timestamp_writes: None,
            multiview_mask: None,
        });
        // The camera under one of them: the whole picture through its water first.
        if let Some((_, _, g)) = groups.iter().find(|(inside, _, _)| *inside) {
            pass.set_pipeline(&self.under);
            pass.set_bind_group(0, g, &[]);
            pass.draw(0..3, 0..1);
        }
        pass.set_pipeline(&self.pipeline);
        for (_, verts, g) in &groups {
            pass.set_bind_group(0, g, &[]);
            pass.draw(0..*verts, 0..1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_water_shader_is_valid_wgsl() {
        let src = include_str!("water.wgsl");
        let m = naga::front::wgsl::parse_str(src).unwrap_or_else(|e| panic!("{}", e.emit_to_string(src)));
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&m).unwrap_or_else(|e| panic!("{e:?}"));
    }

    /// A sea said to stand so high does: its waves, trough to crest, are four times how much its top strays (the sailor's
    /// measure), it never folds over everywhere, and it's still on the beach.
    #[test]
    fn a_sea_stands_as_high_as_it_says() {
        for height in [0.3f32, 1.0, 2.5, 4.5] {
            let o = Ocean { height, ..Ocean::default() };
            let (mut sum, mut n) = (0.0f64, 0);
            for i in 0..120 {
                for j in 0..60 {
                    let z = o.at(i as f32 * 13.7, j as f32 * 17.3, 40.0, 1.0).0 as f64;
                    sum += z * z;
                    n += 1;
                }
            }
            let stands = 4.0 * (sum / n as f64).sqrt() as f32;
            assert!((stands / height - 1.0).abs() < 0.25, "said {height}, stands {stands}");
            assert_eq!(o.at(10.0, 20.0, 5.0, 0.0).0, 0.0);
            assert!(o.open_over(0.0, 0.0) == 0.0 && o.open_over(40.0, 300.0) == 1.0);
        }
    }
}
