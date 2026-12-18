//! Particles on the graphics card (gpu_particles.wgsl): spray, mist, steam, smoke and sparks by the thousand. Each
//! emitter keeps its particles in a buffer on the card between frames (a ring: the oldest slot is reused first), and
//! a compute pass moves them every frame: gravity, air drag, wind, the ground and water planes, and whatever is on
//! screen (the depth picture), so spray bounces off the rails and the train without the game knowing where they are.
//! They're drawn lit by the sun and sky, and soft where they meet a surface.
//!
//! The game describes emitters in [`crate::Scene::gpu_particles`], each with an id that stays the same from frame to
//! frame; an emitter left out of a frame is let go (its particles with it).

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use std::collections::HashMap;

/// How GPU particles meet things.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GpuCollide {
    /// Bounce off (or end on) whatever is on screen: the depth picture.
    pub screen: bool,
    /// A flat ground at this height (off screen too).
    pub floor: Option<f32>,
    /// A water surface at this height: spray ends there (`end_on_water`) or bounces off it.
    pub water: Option<f32>,
    pub end_on_water: bool,
    /// How much of their speed into a surface they keep (0 stop and slide, 1 all of it).
    pub bounce: f32,
    /// They end where they hit anything (rain, sparks dying).
    pub end_on_hit: bool,
}

impl Default for GpuCollide {
    fn default() -> GpuCollide {
        GpuCollide { screen: true, floor: None, water: None, end_on_water: true, bounce: 0.3, end_on_hit: false }
    }
}

/// One emitter of particles simulated on the graphics card.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GpuEmitter {
    /// The same every frame for the same emitter (an entity's number): its particles live on between frames.
    pub id: u64,
    /// At most this many alive (the buffer's size; changing it starts the emitter afresh). Up to 1,000,000.
    pub max: u32,
    /// A second.
    pub rate: f32,
    /// All at once, this frame (a splash, a burst of sparks).
    pub burst: u32,
    pub position: Vec3,
    /// The way they leave, and how far from it they can go (degrees; 180 = every way).
    pub direction: Vec3,
    pub spread: f32,
    /// Born anywhere in a box this many metres from `position` each way (0 = a point).
    pub radius: f32,
    /// Metres a second leaving (between).
    pub speed: [f32; 2],
    /// The emitter's own velocity, added (spray thrown off a moving train keeps its speed).
    pub inherit: Vec3,
    /// Seconds each lives (between).
    pub lifetime: [f32; 2],
    /// Across at birth and at death (metres).
    pub size: [f32; 2],
    /// Linear colour at birth and at death (above 1 glows; alpha fades).
    pub color_start: [f32; 4],
    pub color_end: [f32; 4],
    /// Times Earth's gravity: 1 falls (spray, sparks), 0 floats (mist), below 0 rises (steam, hot smoke).
    pub gravity: f32,
    /// How quickly the air takes them along (1/s): 0 none (sparks fly far), 3 and up (steam goes with the wind).
    pub drag: f32,
    /// How much the scene's wind carries them (0 none, 1 all of it).
    pub wind: f32,
    pub collide: GpuCollide,
    /// Added light (sparks) instead of covering (smoke, steam, spray).
    pub glow: bool,
    /// Lit by the sun and sky (smoke, steam, spray) instead of their own colour everywhere.
    pub lit: bool,
    /// Fade over this many metres where they meet a surface (0 = a hard edge).
    pub soft: f32,
    /// A picture on each (a smoke puff); none draws soft round dots.
    pub texture: Option<crate::TextureId>,
    /// Turning, up to this many radians a second either way.
    pub spin: f32,
    /// Drawn far to near (see-through smoke, steam and mist blend right; sorted on the card each frame).
    pub sorted: bool,
    /// Darker in the sun's shadow (a smoke plume crossing into the shade of a building).
    pub shadowed: bool,
}

impl Default for GpuEmitter {
    fn default() -> GpuEmitter {
        GpuEmitter {
            id: 0,
            max: 10_000,
            rate: 500.0,
            burst: 0,
            position: Vec3::ZERO,
            direction: Vec3::Z,
            spread: 20.0,
            radius: 0.0,
            speed: [2.0, 4.0],
            inherit: Vec3::ZERO,
            lifetime: [1.0, 2.0],
            size: [0.05, 0.2],
            color_start: [0.9, 0.95, 1.0, 0.6],
            color_end: [0.9, 0.95, 1.0, 0.0],
            gravity: 1.0,
            drag: 0.5,
            wind: 1.0,
            collide: GpuCollide::default(),
            glow: false,
            lit: true,
            soft: 0.3,
            texture: None,
            spin: 1.0,
            sorted: false,
            shadowed: false,
        }
    }
}

impl GpuEmitter {
    /// Fine spray thrown up by wheels and bow waves: falls, bounces off what's on screen, ends in the water.
    pub fn spray() -> GpuEmitter {
        GpuEmitter { rate: 4000.0, max: 20_000, speed: [3.0, 7.0], spread: 25.0, lifetime: [0.8, 1.6], size: [0.03, 0.12], gravity: 1.0, drag: 0.4, ..GpuEmitter::default() }
    }
    /// Mist: hangs in the air and drifts with the wind.
    pub fn mist() -> GpuEmitter {
        GpuEmitter { rate: 300.0, max: 4000, speed: [0.1, 0.4], spread: 180.0, radius: 1.5, lifetime: [4.0, 8.0], size: [0.8, 2.5], color_start: [0.85, 0.9, 0.95, 0.12], color_end: [0.85, 0.9, 0.95, 0.0], gravity: 0.0, drag: 2.0, soft: 1.0, ..GpuEmitter::default() }
    }
    /// Steam: rises, grows and goes with the wind (a locomotive's stack, its cylinder cocks).
    pub fn steam() -> GpuEmitter {
        GpuEmitter { rate: 120.0, max: 3000, speed: [2.0, 4.0], spread: 12.0, lifetime: [3.0, 6.0], size: [0.4, 4.0], color_start: [0.95, 0.95, 0.95, 0.5], color_end: [0.9, 0.9, 0.9, 0.0], gravity: -0.15, drag: 1.5, soft: 1.0, spin: 0.4, ..GpuEmitter::default() }
    }
    /// Smoke: darker, rises slowly, lingers.
    pub fn smoke() -> GpuEmitter {
        GpuEmitter { rate: 60.0, max: 3000, speed: [1.0, 2.0], spread: 15.0, lifetime: [5.0, 10.0], size: [0.6, 6.0], color_start: [0.12, 0.12, 0.12, 0.55], color_end: [0.3, 0.3, 0.3, 0.0], gravity: -0.08, drag: 1.0, soft: 1.5, spin: 0.3, sorted: true, shadowed: true, ..GpuEmitter::default() }
    }
    /// Sparks (brake shoes, a wheel slipping): glowing, fast, bouncing, gone in a moment.
    pub fn sparks() -> GpuEmitter {
        GpuEmitter { rate: 800.0, max: 8000, speed: [4.0, 10.0], spread: 35.0, lifetime: [0.3, 0.9], size: [0.03, 0.01], color_start: [8.0, 4.0, 1.0, 1.0], color_end: [3.0, 0.6, 0.1, 0.0], gravity: 1.0, drag: 0.2, wind: 0.2, glow: true, lit: false, soft: 0.0, spin: 0.0, collide: GpuCollide { bounce: 0.4, ..GpuCollide::default() }, ..GpuEmitter::default() }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Sim {
    view_proj: [[f32; 4]; 4],
    inv_view_proj: [[f32; 4]; 4],
    pos_radius: [f32; 4],
    dir_spread: [f32; 4],
    speed_life: [f32; 4],
    inherit_gravity: [f32; 4],
    wind_drag: [f32; 4],
    collide: [f32; 4],
    spawn: [u32; 4],
    more: [f32; 4],
    /// How far (0, 0, 0) moved since last frame (the floating origin): alive particles move back by it.
    shift: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Look {
    view_proj: [[f32; 4]; 4],
    inv_view_proj: [[f32; 4]; 4],
    right: [f32; 4],
    up: [f32; 4],
    eye: [f32; 4],
    sun_dir: [f32; 4],
    sun_color: [f32; 4],
    ambient: [f32; 4],
    size: [f32; 4],
    color_start: [f32; 4],
    color_end: [f32; 4],
    sun_view_proj: [[f32; 4]; 4],
    shadow: [f32; 4],
}

/// The sort's view of a frame (gpu_particles_sort.wgsl's SortView).
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct SortView {
    eye_far: [f32; 4],
    fwd_near: [f32; 4],
    count: [u32; 4],
}

/// Depth slices the sort puts particles in.
const SLICES: u64 = 1024;

/// A sorted emitter's buffers: its view, the slices' counts and starts, the particles in order.
struct Sorting {
    view: wgpu::Buffer,
    counts: wgpu::Buffer,
    starts: wgpu::Buffer,
    sorted: wgpu::Buffer,
}

/// One particle on the card: 48 bytes.
pub const PARTICLE_BYTES: u64 = 48;
/// The most one emitter may keep (48 MB of particles).
pub const MAX_PARTICLES: u32 = 1_000_000;

struct Live {
    parts: wgpu::Buffer,
    sim: wgpu::Buffer,
    look: wgpu::Buffer,
    cap: u32,
    head: u32,
    /// Particles owed (a fraction carried to the next frame).
    owed: f32,
    last_time: Option<f32>,
    frame: u32,
    origin: Option<glam::DVec3>,
    sort: Option<Sorting>,
}

/// What the frame gives the pass.
pub(crate) struct FrameView<'a> {
    pub view_proj: Mat4,
    pub eye: Vec3,
    pub forward: Vec3,
    pub up: Vec3,
    pub size: [u32; 2],
    pub time: f32,
    pub origin: glam::DVec3,
    pub wind: Vec3,
    pub sun_dir: Vec3,
    pub sun_color: Vec3,
    pub ambient: Vec3,
    pub depth: &'a wgpu::Texture,
    /// The sun's shadow map (one layer) and its view, for particles darkened in the shade.
    pub sun_shadow: Option<(&'a wgpu::TextureView, Mat4)>,
}

pub(crate) struct GpuParticlePass {
    sim_layout: wgpu::BindGroupLayout,
    draw_layout: wgpu::BindGroupLayout,
    simulate: wgpu::ComputePipeline,
    blend: wgpu::RenderPipeline,
    glow: wgpu::RenderPipeline,
    live: HashMap<u64, Live>,
    sort_layout: wgpu::BindGroupLayout,
    sort_count: wgpu::ComputePipeline,
    sort_add: wgpu::ComputePipeline,
    sort_place: wgpu::ComputePipeline,
    /// Bound when there's no sun shadow (never read then).
    no_shadow: wgpu::TextureView,
    shadow_cmp: wgpu::Sampler,
}

/// How many are born this frame (the rate's share of the time passed, the fraction carried), plus a burst.
pub fn born(rate: f32, dt: f32, owed: f32, burst: u32, cap: u32) -> (u32, f32) {
    let want = owed + rate.max(0.0) * dt.max(0.0);
    let whole = want.floor();
    let n = (whole as u64 + burst as u64).min(cap as u64) as u32;
    (n, (want - whole).clamp(0.0, 1.0))
}

/// The seconds simulated this frame: the scene's clock since the emitter's last frame, never more than a tenth of a
/// second (a long hitch doesn't throw everything through the floor) and never backwards (paused: nothing moves).
pub fn step(last: Option<f32>, now: f32) -> f32 {
    match last {
        Some(l) => (now - l).clamp(0.0, 0.1),
        None => 0.0,
    }
}

impl GpuParticlePass {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat, depth: wgpu::TextureFormat) -> GpuParticlePass {
        let e = |binding, visibility, ty| wgpu::BindGroupLayoutEntry { binding, visibility, ty, count: None };
        let uni = wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None };
        let depth_tex = wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false };
        let sim_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("gpu particles: simulate"),
            entries: &[
                e(0, wgpu::ShaderStages::COMPUTE, uni),
                e(1, wgpu::ShaderStages::COMPUTE, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: false }, has_dynamic_offset: false, min_binding_size: None }),
                e(2, wgpu::ShaderStages::COMPUTE, depth_tex),
            ],
        });
        let vf = wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT;
        let draw_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("gpu particles: draw"),
            entries: &[
                e(0, vf, uni),
                e(1, wgpu::ShaderStages::FRAGMENT, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }),
                e(2, wgpu::ShaderStages::FRAGMENT, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
                e(3, wgpu::ShaderStages::FRAGMENT, depth_tex),
                e(4, vf, depth_tex),
                e(5, vf, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison)),
            ],
        });
        let storage = |read_only| wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only }, has_dynamic_offset: false, min_binding_size: None };
        let sort_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("gpu particles: sort"),
            entries: &[
                e(0, wgpu::ShaderStages::COMPUTE, uni),
                e(1, wgpu::ShaderStages::COMPUTE, storage(true)),
                e(2, wgpu::ShaderStages::COMPUTE, storage(false)),
                e(3, wgpu::ShaderStages::COMPUTE, storage(false)),
                e(4, wgpu::ShaderStages::COMPUTE, storage(false)),
            ],
        });
        let sort_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("hearth gpu particles: sort"), source: wgpu::ShaderSource::Wgsl(include_str!("gpu_particles_sort.wgsl").into()) });
        let sort_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("gpu particles: sort"), bind_group_layouts: &[Some(&sort_layout)], immediate_size: 0 });
        let sorter = |entry: &str| device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some("hearth gpu particles: sort"), layout: Some(&sort_pl), module: &sort_shader, entry_point: Some(entry), compilation_options: Default::default(), cache: None });
        let (sort_count, sort_add, sort_place) = (sorter("count"), sorter("add_up"), sorter("place"));
        let no_shadow = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("gpu particles: no shadow"),
                size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: depth,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let shadow_cmp = device.create_sampler(&wgpu::SamplerDescriptor { label: Some("gpu particles: shadow"), mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, compare: Some(wgpu::CompareFunction::LessEqual), ..Default::default() });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("hearth gpu particles"), source: wgpu::ShaderSource::Wgsl(include_str!("gpu_particles.wgsl").into()) });
        let sim_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("gpu particles: simulate"), bind_group_layouts: &[Some(&sim_layout)], immediate_size: 0 });
        let simulate = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some("hearth gpu particles: simulate"), layout: Some(&sim_pl), module: &shader, entry_point: Some("simulate"), compilation_options: Default::default(), cache: None });
        let draw_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("gpu particles: draw"), bind_group_layouts: &[Some(&draw_layout)], immediate_size: 0 });
        let attrs = [
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 0, shader_location: 0 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 16, shader_location: 1 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 32, shader_location: 2 },
        ];
        let make = |label: &str, blend: wgpu::BlendState| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&draw_pl),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_draw"),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout { array_stride: PARTICLE_BYTES, step_mode: wgpu::VertexStepMode::Instance, attributes: &attrs })],
                },
                fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some("fs_draw"), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format, blend: Some(blend), write_mask: wgpu::ColorWrites::ALL })] }),
                primitive: wgpu::PrimitiveState::default(),
                // Hidden behind solid things; they don't hide each other (the depth picture is only read).
                depth_stencil: Some(wgpu::DepthStencilState { format: depth, depth_write_enabled: Some(false), depth_compare: Some(wgpu::CompareFunction::LessEqual), stencil: Default::default(), bias: Default::default() }),
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        // The fragment shader gives colour times alpha (premultiplied).
        let over = wgpu::BlendState {
            color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add },
            alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add },
        };
        let add = wgpu::BlendState {
            color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
            alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
        };
        GpuParticlePass { blend: make("hearth gpu particles", over), glow: make("hearth glowing gpu particles", add), simulate, sim_layout, draw_layout, live: HashMap::new(), sort_layout, sort_count, sort_add, sort_place, no_shadow, shadow_cmp }
    }

    /// Particles alive on the card now (all emitters' buffers' sizes; the most that can be alive).
    pub fn capacity(&self) -> u64 {
        self.live.values().map(|l| l.cap as u64).sum()
    }

    /// Moves every emitter's particles one frame (a compute pass; reads the depth picture, so after the solid things).
    pub fn simulate(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, emitters: &[GpuEmitter], f: &FrameView<'_>) {
        // An emitter left out of this frame is let go.
        self.live.retain(|id, _| emitters.iter().any(|e| e.id == *id));
        if emitters.is_empty() {
            return;
        }
        let depth_view = f.depth.create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() });
        let inv = f.view_proj.inverse();
        // Sorted ones start each frame with an empty list (zeroed: dead).
        for em in emitters.iter().filter(|e| e.sorted) {
            if let Some(s) = self.live.get(&em.id).filter(|l| l.cap == em.max.clamp(1, MAX_PARTICLES)).and_then(|l| l.sort.as_ref()) {
                encoder.clear_buffer(&s.sorted, 0, None);
            }
        }
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("hearth gpu particles"), timestamp_writes: None });
        for em in emitters {
            pass.set_pipeline(&self.simulate);
            let cap = em.max.clamp(1, MAX_PARTICLES);
            let fresh = self.live.get(&em.id).map(|l| l.cap != cap).unwrap_or(true);
            if fresh {
                let parts = device.create_buffer(&wgpu::BufferDescriptor { label: Some("gpu particles"), size: cap as u64 * PARTICLE_BYTES, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::VERTEX, mapped_at_creation: false });
                // all dead: zeroed (age 0 >= life 0)
                let small = |label, size| device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
                self.live.insert(em.id, Live { parts, sim: small("gpu particles: simulate", std::mem::size_of::<Sim>() as u64), look: small("gpu particles: look", std::mem::size_of::<Look>() as u64), cap, head: 0, owed: 0.0, last_time: None, frame: 0, origin: None, sort: None });
            }
            let Some(l) = self.live.get_mut(&em.id) else { continue };
            let dt = step(l.last_time, f.time);
            // The first frame gives its burst at once (nothing has moved yet).
            let (n, owed) = born(em.rate, dt, l.owed, em.burst, cap);
            l.last_time = Some(f.time);
            let shift = l.origin.map(|o| (f.origin - o).as_vec3()).unwrap_or(Vec3::ZERO);
            l.origin = Some(f.origin);
            l.owed = owed;
            l.frame = l.frame.wrapping_add(1);
            let flags = (em.collide.screen as u32) | ((em.collide.end_on_hit as u32) << 1) | ((em.collide.end_on_water as u32) << 2);
            let off = -1.0e30;
            let s = Sim {
                view_proj: f.view_proj.to_cols_array_2d(),
                inv_view_proj: inv.to_cols_array_2d(),
                pos_radius: em.position.extend(em.radius.max(0.0)).to_array(),
                dir_spread: em.direction.normalize_or(Vec3::Z).extend(em.spread.clamp(0.0, 180.0).to_radians().cos()).to_array(),
                speed_life: [em.speed[0], em.speed[1].max(em.speed[0]), em.lifetime[0].max(0.001), em.lifetime[1].max(em.lifetime[0]).max(0.001)],
                inherit_gravity: em.inherit.extend(em.gravity).to_array(),
                wind_drag: (f.wind * em.wind).extend(em.drag.max(0.0)).to_array(),
                collide: [em.collide.floor.unwrap_or(off), em.collide.water.unwrap_or(off), em.collide.bounce.clamp(0.0, 1.0), em.spin.max(0.0)],
                spawn: [l.head, n, cap, (em.id as u32) ^ l.frame.wrapping_mul(0x9e37_79b9)],
                more: [dt, f.size[0] as f32, f.size[1] as f32, flags as f32],
                shift: shift.extend(0.0).to_array(),
            };
            l.head = (l.head + n) % cap;
            queue.write_buffer(&l.sim, 0, bytemuck::bytes_of(&s));
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("gpu particles: simulate"),
                layout: &self.sim_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: l.sim.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: l.parts.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&depth_view) },
                ],
            });
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(cap.div_ceil(64), 1, 1);
            if em.sorted {
                let sort = l.sort.get_or_insert_with(|| {
                    let buf = |label, size, usage| device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage, mapped_at_creation: false });
                    Sorting {
                        view: buf("gpu particles: sort view", std::mem::size_of::<SortView>() as u64, wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST),
                        counts: buf("gpu particles: slice counts", SLICES * 4, wgpu::BufferUsages::STORAGE),
                        starts: buf("gpu particles: slice starts", SLICES * 4, wgpu::BufferUsages::STORAGE),
                        sorted: buf("gpu particles: sorted", cap as u64 * PARTICLE_BYTES, wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST),
                    }
                });
                // The depths sorted: round the emitter, as far as its particles can get.
                let along = (em.position - f.eye).dot(f.forward);
                let reach = em.speed[1].max(em.speed[0]) * em.lifetime[1].max(em.lifetime[0]) + em.radius + em.size[0].max(em.size[1]) + 5.0;
                let v = SortView { eye_far: f.eye.extend(along + reach).to_array(), fwd_near: f.forward.extend((along - reach).max(0.0)).to_array(), count: [cap, 0, 0, 0] };
                queue.write_buffer(&sort.view, 0, bytemuck::bytes_of(&v));
                let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("gpu particles: sort"),
                    layout: &self.sort_layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: sort.view.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 1, resource: l.parts.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 2, resource: sort.counts.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 3, resource: sort.starts.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 4, resource: sort.sorted.as_entire_binding() },
                    ],
                });
                pass.set_bind_group(0, &group, &[]);
                pass.set_pipeline(&self.sort_count);
                pass.dispatch_workgroups(cap.div_ceil(64), 1, 1);
                pass.set_pipeline(&self.sort_add);
                pass.dispatch_workgroups(1, 1, 1);
                pass.set_pipeline(&self.sort_place);
                pass.dispatch_workgroups(cap.div_ceil(64), 1, 1);
            }
        }
    }

    /// Draws them (their own pass: the depth picture is read for hiding and the soft edges, not written).
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&self, device: &wgpu::Device, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, color: &wgpu::TextureView, emitters: &[GpuEmitter], f: &FrameView<'_>, textures: &dyn Fn(Option<crate::TextureId>) -> Option<wgpu::TextureView>, sampler: &wgpu::Sampler) {
        if emitters.is_empty() {
            return;
        }
        let depth_view = f.depth.create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() });
        let right = f.forward.cross(f.up).normalize_or(Vec3::X);
        let up = right.cross(f.forward).normalize_or(Vec3::Z);
        let inv = f.view_proj.inverse();
        let mut groups = Vec::new();
        for em in emitters {
            let Some(l) = self.live.get(&em.id) else { continue };
            let Some(view) = textures(em.texture) else { continue };
            let look = Look {
                view_proj: f.view_proj.to_cols_array_2d(),
                inv_view_proj: inv.to_cols_array_2d(),
                right: right.extend(0.0).to_array(),
                up: up.extend(0.0).to_array(),
                eye: f.eye.extend(em.soft.max(0.0)).to_array(),
                sun_dir: f.sun_dir.extend(if em.lit && !em.glow { 1.0 } else { 0.0 }).to_array(),
                sun_color: f.sun_color.extend(0.0).to_array(),
                ambient: f.ambient.extend(if em.texture.is_none() { 1.0 } else { 0.0 }).to_array(),
                size: [em.size[0], em.size[1], f.size[0] as f32, f.size[1] as f32],
                color_start: em.color_start,
                color_end: em.color_end,
                sun_view_proj: f.sun_shadow.map(|(_, m)| m).unwrap_or(Mat4::IDENTITY).to_cols_array_2d(),
                shadow: [if em.shadowed && f.sun_shadow.is_some() { 1.0 } else { 0.0 }, 0.002, 0.0, 0.0],
            };
            queue.write_buffer(&l.look, 0, bytemuck::bytes_of(&look));
            let shadow_view = f.sun_shadow.map(|(v, _)| v).unwrap_or(&self.no_shadow);
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("gpu particles: draw"),
                layout: &self.draw_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: l.look.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(sampler) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&depth_view) },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(shadow_view) },
                    wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&self.shadow_cmp) },
                ],
            });
            let parts = match (&l.sort, em.sorted) {
                (Some(s), true) => &s.sorted,
                _ => &l.parts,
            };
            groups.push((group, l, em.glow, parts));
        }
        if groups.is_empty() {
            return;
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("hearth gpu particles"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: color, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store } })],
            // Read only: the same picture is read by the shader for the soft edges.
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &depth_view, depth_ops: None, stencil_ops: None }),
            occlusion_query_set: None,
            timestamp_writes: None,
            multiview_mask: None,
        });
        // Covering ones first, glowing ones over them.
        groups.sort_by_key(|g| g.2);
        for (group, l, glow, parts) in &groups {
            pass.set_pipeline(if *glow { &self.glow } else { &self.blend });
            pass.set_bind_group(0, group, &[]);
            pass.set_vertex_buffer(0, parts.slice(..));
            pass.draw(0..6, 0..l.cap);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rate_is_kept_across_frames_and_a_burst_comes_at_once() {
        // 90 a second at 60 frames a second: 1.5 a frame, so 1, 2, 1, 2 ...
        let (mut owed, mut total) = (0.0, 0);
        for _ in 0..60 {
            let (n, o) = born(90.0, 1.0 / 60.0, owed, 0, 10_000);
            owed = o;
            total += n;
        }
        assert!((89..=90).contains(&total), "a second at 90 a second: {total}");
        assert_eq!(born(0.0, 0.016, 0.0, 500, 10_000).0, 500, "a burst, all at once");
        assert_eq!(born(1.0e9, 1.0, 0.0, 0, 2000).0, 2000, "never more than fit");
    }

    #[test]
    fn a_hitch_or_a_pause_doesnt_throw_them_through_the_floor() {
        assert_eq!(step(None, 5.0), 0.0, "the first frame only starts it");
        assert!((step(Some(1.0), 1.016) - 0.016).abs() < 1e-6);
        assert_eq!(step(Some(1.0), 4.0), 0.1, "a three-second hitch: a tenth of a second");
        assert_eq!(step(Some(4.0), 1.0), 0.0, "time going back (a restart): nothing moves");
    }

    #[test]
    fn the_presets_make_sense_for_what_they_are() {
        assert!(GpuEmitter::steam().gravity < 0.0 && GpuEmitter::smoke().gravity < 0.0, "steam and smoke rise");
        assert!(GpuEmitter::spray().gravity > 0.0 && GpuEmitter::spray().collide.end_on_water, "spray falls back into the water");
        assert!(GpuEmitter::sparks().glow && !GpuEmitter::sparks().lit, "sparks are their own light");
        assert_eq!(GpuEmitter::mist().gravity, 0.0, "mist hangs");
        assert_eq!(PARTICLE_BYTES as usize, 3 * 16, "the shader's Particle is three vec4s");
    }
}
