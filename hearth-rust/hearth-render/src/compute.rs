//! The game's own compute shaders, run on the graphics card every frame, each one's result a texture materials can
//! use like any other (Iron Horizon: the bow wave and wakes around a train on a causeway, snow and mud ruts behind
//! wheels). A shader keeps its state from frame to frame: it reads what it made last frame and writes this frame's.
//!
//! The game's WGSL gets these, put in front of it:
//!
//! ```wgsl
//! struct Hearth { time: f32, dt: f32, frame: u32, _pad: u32, size: vec2<f32>, texel: vec2<f32>, params: array<vec4<f32>, 16> };
//! @group(0) @binding(0) var<uniform> hearth: Hearth;          // params: 64 numbers the game gives each frame
//! @group(0) @binding(1) var previous: texture_2d<f32>;        // what this shader made last frame (zero at first)
//! @group(0) @binding(2) var output: texture_storage_2d<rgba16float, write>;
//! @group(0) @binding(3) var input: texture_2d<f32>;           // a texture the game names (another shader's result), or white
//! @group(0) @binding(4) var input_sampler: sampler;
//! ```
//!
//! and writes `@compute @workgroup_size(8, 8) fn step(@builtin(global_invocation_id) id: vec3<u32>)`, which writes
//! `output` at `id.xy`. Three come with the engine: [`WAVES`], [`RUTS`] and [`NORMALS`].

use bytemuck::{Pod, Zeroable};

/// What's put in front of every game compute shader.
pub const PRELUDE: &str = r#"
struct Hearth { time: f32, dt: f32, frame: u32, _pad: u32, size: vec2<f32>, texel: vec2<f32>, params: array<vec4<f32>, 16> };
@group(0) @binding(0) var<uniform> hearth: Hearth;
@group(0) @binding(1) var previous: texture_2d<f32>;
@group(0) @binding(2) var output: texture_storage_2d<rgba16float, write>;
@group(0) @binding(3) var input: texture_2d<f32>;
@group(0) @binding(4) var input_sampler: sampler;
fn hearth_prev(p: vec2<i32>) -> vec4<f32> {
    return textureLoad(previous, clamp(p, vec2<i32>(0), vec2<i32>(hearth.size) - 1), 0);
}
"#;

/// Water moving around things in it (a bow wave and wakes behind a train on a causeway, a boat, a paddle wheel):
/// the wave equation on a height field. Red is the water's height (metres, above 0 up), green last frame's.
/// params[0]: x wave speed (texels a frame, under 0.7), y how quickly waves die (0.0 to 0.1), w how many pushers. params[1..16]: pushers, each x, y (0 to 1 across the texture), radius (0 to 1), how hard
/// (metres; above 0 pushes the water up and out, a moving one leaves a wake).
pub const WAVES: &str = r#"
@compute @workgroup_size(8, 8)
fn step(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= u32(hearth.size.x) || id.y >= u32(hearth.size.y)) { return; }
    let p = vec2<i32>(id.xy);
    let c = hearth_prev(p);
    let n = hearth_prev(p + vec2<i32>(0, -1)).r + hearth_prev(p + vec2<i32>(0, 1)).r + hearth_prev(p + vec2<i32>(-1, 0)).r + hearth_prev(p + vec2<i32>(1, 0)).r;
    let k = clamp(hearth.params[0].x, 0.0, 0.7);
    let damp = clamp(hearth.params[0].y, 0.0, 0.5);
    var h = (2.0 * c.r - c.g + k * k * (n - 4.0 * c.r)) * (1.0 - damp);
    let uv = (vec2<f32>(id.xy) + 0.5) * hearth.texel;
    let count = min(u32(hearth.params[0].w), 15u);
    for (var i = 0u; i < count; i = i + 1u) {
        let s = hearth.params[i + 1u];
        let d = distance(uv, s.xy) / max(s.z, 0.0001);
        if (d < 1.0) {
            let w = 1.0 - d * d;
            h = mix(h, s.w * w, w * 0.5);
        }
    }
    // The edges let waves out instead of bouncing them back.
    let edge = min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y));
    h = h * smoothstep(0.0, 0.04, edge);
    textureStore(output, p, vec4<f32>(h, c.r, 0.0, 1.0));
}
"#;

/// Ruts and tracks pressed into snow or mud (wheels, feet, a plough): red is how deep (0 untouched, 1 the deepest),
/// filling back in slowly. params[0]: x how quickly it fills back (0 never, 0.1 in seconds), w how many stamps.
/// params[1..16]: stamps, each x, y (0 to 1 across the texture), radius (0 to 1), how deep (0 to 1).
pub const RUTS: &str = r#"
@compute @workgroup_size(8, 8)
fn step(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= u32(hearth.size.x) || id.y >= u32(hearth.size.y)) { return; }
    let p = vec2<i32>(id.xy);
    var depth = max(hearth_prev(p).r - hearth.params[0].x * hearth.dt, 0.0);
    let uv = (vec2<f32>(id.xy) + 0.5) * hearth.texel;
    let count = min(u32(hearth.params[0].w), 15u);
    for (var i = 0u; i < count; i = i + 1u) {
        let s = hearth.params[i + 1u];
        let d = distance(uv, s.xy) / max(s.z, 0.0001);
        if (d < 1.0) {
            depth = max(depth, s.w * (1.0 - d * d));
        }
    }
    textureStore(output, p, vec4<f32>(depth, 0.0, 0.0, 1.0));
}
"#;

/// A normal map from a height (red) in `input` (WAVES' or RUTS' result): for a material's bumps.
/// params[0]: x how tall (bigger: steeper bumps), y 1 when deeper is down (ruts: red is how deep).
pub const NORMALS: &str = r#"
@compute @workgroup_size(8, 8)
fn step(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= u32(hearth.size.x) || id.y >= u32(hearth.size.y)) { return; }
    let p = vec2<i32>(id.xy);
    let isz = vec2<i32>(textureDimensions(input));
    let q = p * isz / vec2<i32>(hearth.size);
    let at = clamp(q, vec2<i32>(0), isz - 1);
    let l = textureLoad(input, clamp(at + vec2<i32>(-1, 0), vec2<i32>(0), isz - 1), 0).r;
    let r = textureLoad(input, clamp(at + vec2<i32>(1, 0), vec2<i32>(0), isz - 1), 0).r;
    let d = textureLoad(input, clamp(at + vec2<i32>(0, -1), vec2<i32>(0), isz - 1), 0).r;
    let u = textureLoad(input, clamp(at + vec2<i32>(0, 1), vec2<i32>(0), isz - 1), 0).r;
    let flip = select(1.0, -1.0, hearth.params[0].y > 0.5);
    let k = hearth.params[0].x * flip;
    let n = normalize(vec3<f32>((l - r) * k, (d - u) * k, 1.0));
    textureStore(output, p, vec4<f32>(n * 0.5 + 0.5, 1.0));
}
"#;

/// A game compute shader's id (`Renderer::add_compute`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ComputeId(pub(crate) u32);

/// One run of a game compute shader this frame.
#[derive(Clone, Debug, PartialEq)]
pub struct ComputeRun {
    pub id: ComputeId,
    /// Up to 64 numbers, as the shader's `hearth.params` (16 vec4s); more are left out.
    pub params: Vec<f32>,
    /// A texture it reads as `input` (another compute shader's result, a height map); none gives white.
    pub input: Option<crate::TextureId>,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct Uniform {
    pub time: f32,
    pub dt: f32,
    pub frame: u32,
    pub pad: u32,
    pub size: [f32; 2],
    pub texel: [f32; 2],
    pub params: [[f32; 4]; 16],
}

/// The params as the shader sees them: 64 numbers, the rest zero.
pub fn pack(params: &[f32]) -> [[f32; 4]; 16] {
    let mut out = [[0.0; 4]; 16];
    for (i, v) in params.iter().take(64).enumerate() {
        out[i / 4][i % 4] = if v.is_finite() { *v } else { 0.0 };
    }
    out
}

pub(crate) struct GameCompute {
    pub pipeline: wgpu::ComputePipeline,
    /// Kept with their views (what reads and writes them).
    pub _textures: [wgpu::Texture; 2],
    pub views: [wgpu::TextureView; 2],
    /// Which of the two holds the latest result.
    pub current: usize,
    pub size: [u32; 2],
    pub uniform: wgpu::Buffer,
    pub out: crate::TextureId,
    pub frame: u32,
    pub last_time: Option<f32>,
}

pub(crate) fn layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let e = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::COMPUTE, ty, count: None };
    let tex = wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false };
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("game compute"),
        entries: &[
            e(0, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }),
            e(1, tex),
            e(2, wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format: wgpu::TextureFormat::Rgba16Float, view_dimension: wgpu::TextureViewDimension::D2 }),
            e(3, tex),
            e(4, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
        ],
    })
}

/// Makes a game compute shader and its two textures; Err with the shader's mistake (it never panics the game).
pub(crate) fn make(device: &wgpu::Device, queue: &wgpu::Queue, layout: &wgpu::BindGroupLayout, wgsl: &str, width: u32, height: u32, out: crate::TextureId) -> Result<GameCompute, String> {
    if width == 0 || height == 0 || width > 8192 || height > 8192 {
        return Err(format!("a compute shader's texture is 1 to 8192 texels a side, not {width} x {height}"));
    }
    if !wgsl.contains("fn step") {
        return Err("the compute shader needs `@compute @workgroup_size(8, 8) fn step(@builtin(global_invocation_id) id: vec3<u32>)`".into());
    }
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let source = format!("{PRELUDE}\n{wgsl}");
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("game compute"), source: wgpu::ShaderSource::Wgsl(source.into()) });
    let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("game compute"), bind_group_layouts: &[Some(layout)], immediate_size: 0 });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some("game compute"), layout: Some(&pl), module: &module, entry_point: Some("step"), compilation_options: Default::default(), cache: None });
    if let Some(err) = pollster::block_on(scope.pop()) {
        return Err(format!("the compute shader has a mistake: {err}"));
    }
    let make_tex = || {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some("game compute result"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        })
    };
    let textures = [make_tex(), make_tex()];
    // Zero to start (a calm sea, untouched snow).
    let zero = vec![0u8; (width * height * 8) as usize];
    for t in &textures {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: t, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &zero,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width * 8), rows_per_image: Some(height) },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );
    }
    let views = [textures[0].create_view(&Default::default()), textures[1].create_view(&Default::default())];
    let uniform = device.create_buffer(&wgpu::BufferDescriptor { label: Some("game compute"), size: std::mem::size_of::<Uniform>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    Ok(GameCompute { pipeline, _textures: textures, views, current: 0, size: [width, height], uniform, out, frame: 0, last_time: None })
}

/// Runs one frame of it: reads the latest, writes the other, which becomes the latest (and the texture materials see).
#[allow(clippy::too_many_arguments)]
pub(crate) fn run(device: &wgpu::Device, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, layout: &wgpu::BindGroupLayout, c: &mut GameCompute, params: &[f32], input: &wgpu::TextureView, sampler: &wgpu::Sampler, time: f32) {
    let dt = c.last_time.map(|l| (time - l).clamp(0.0, 0.1)).unwrap_or(0.0);
    c.last_time = Some(time);
    let u = Uniform { time, dt, frame: c.frame, pad: 0, size: [c.size[0] as f32, c.size[1] as f32], texel: [1.0 / c.size[0] as f32, 1.0 / c.size[1] as f32], params: pack(params) };
    c.frame = c.frame.wrapping_add(1);
    queue.write_buffer(&c.uniform, 0, bytemuck::bytes_of(&u));
    let next = 1 - c.current;
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("game compute"),
        layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: c.uniform.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&c.views[c.current]) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&c.views[next]) },
            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(input) },
            wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(sampler) },
        ],
    });
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("game compute"), timestamp_writes: None });
        pass.set_pipeline(&c.pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(c.size[0].div_ceil(8), c.size[1].div_ceil(8), 1);
    }
    c.current = next;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_fill_sixteen_vec4s_in_order() {
        let p = pack(&[1.0, 2.0, 3.0, 4.0, 5.0, f32::NAN]);
        assert_eq!(p[0], [1.0, 2.0, 3.0, 4.0]);
        assert_eq!(p[1], [5.0, 0.0, 0.0, 0.0], "a broken number is 0");
        assert_eq!(pack(&[7.0; 100])[15], [7.0; 4], "64 at most");
        assert_eq!(std::mem::size_of::<Uniform>(), 32 + 256, "the shader's Hearth struct: 32 bytes then 16 vec4s");
    }

    #[test]
    fn the_engines_own_shaders_are_valid_wgsl() {
        for (name, s) in [("waves", WAVES), ("ruts", RUTS), ("normals", NORMALS)] {
            let src = format!("{PRELUDE}\n{s}");
            let m = naga::front::wgsl::parse_str(&src).unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(&src)));
            naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&m).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        }
    }
}
