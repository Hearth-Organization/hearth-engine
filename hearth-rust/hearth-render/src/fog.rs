//! Volumetric fog (froxels, our own take on the public technique: Wronski, "Volumetric Fog" (SIGGRAPH 2014);
//! Hillaire, "Physically Based and Unified Volumetric Rendering in Frostbite" (SIGGRAPH 2015)): the view in front of
//! the camera cut into a grid of little boxes (screen tiles × depth slices, thinner near the camera). A compute pass
//! works out each box's fog (the height fog plus the local fog volumes) and the light it scatters toward the camera
//! (the sun through its shadow map, the first lamps, light from all round); a second adds them up from the camera
//! outward. Every surface and the sky then look up how much fog is in front of them: beams of light through windows
//! and trees, lamps glowing in the mist, a misty pit in Noclip Protocol, a foggy yard in Iron Horizon. It replaces
//! the height fog and god rays while it's on.

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};

/// How fine the fog's grid is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum FogQuality {
    /// The height fog and god rays as before.
    #[default]
    Off,
    /// The i3/Intel laptop: 80 x 45 tiles, 32 slices, the first 8 lamps.
    Low,
    /// 120 x 68, 48 slices, 32 lamps.
    Medium,
    /// 160 x 90, 64 slices, every lamp of the first 64.
    High,
}

impl FogQuality {
    pub const ALL: [FogQuality; 4] = [FogQuality::Off, FogQuality::Low, FogQuality::Medium, FogQuality::High];

    pub fn dims(self) -> [u32; 3] {
        match self {
            FogQuality::Off => [1, 1, 1],
            FogQuality::Low => [80, 45, 32],
            FogQuality::Medium => [120, 68, 48],
            FogQuality::High => [160, 90, 64],
        }
    }

    pub fn lamps(self) -> u32 {
        match self {
            FogQuality::Off => 0,
            FogQuality::Low => 8,
            FogQuality::Medium => 32,
            FogQuality::High => 64,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            FogQuality::Off => "Off",
            FogQuality::Low => "Low",
            FogQuality::Medium => "Medium",
            FogQuality::High => "High",
        }
    }
}

/// Volumetric fog's settings (the fog itself is `Scene::fog`'s height fog plus `Scene::fog_volumes`).
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct VolumetricFog {
    pub quality: FogQuality,
    /// How far it reaches (metres): past this the last slice's fog is used.
    pub distance: f32,
    /// How much light goes on forward rather than every way (0 = every way, 0.7 = strong beams looking toward
    /// a light; Henyey-Greenstein's g).
    pub forward: f32,
    /// How bright the scattered light is (1 = as the fog's colour says).
    pub brightness: f32,
    /// Lamps light the fog (the first ones; how many by the quality).
    pub lamps: bool,
}

impl Default for VolumetricFog {
    fn default() -> VolumetricFog {
        VolumetricFog { quality: FogQuality::Off, distance: 120.0, forward: 0.5, brightness: 1.0, lamps: true }
    }
}

/// A local fog volume: a box of mist (a pit, a doorway's haze, steam over a yard), soft at its edges.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct FogVolume {
    pub center: [f32; 3],
    /// Half its size each way (metres).
    pub half_size: [f32; 3],
    /// How thick it is inside (like `Fog::density`: 0.05 light, 0.3 thick).
    pub density: f32,
    /// Its colour (linear; the light it scatters is tinted by it).
    pub color: [f32; 3],
    /// How far in from its sides it fades in (metres).
    pub soft: f32,
}

impl Default for FogVolume {
    fn default() -> FogVolume {
        FogVolume { center: [0.0; 3], half_size: [2.0; 3], density: 0.2, color: [0.8, 0.85, 0.9], soft: 0.5 }
    }
}

/// The most fog volumes at once.
pub const MAX_FOG_VOLUMES: usize = 16;

/// The near end of the fog grid (metres).
pub const FOG_NEAR: f32 = 0.5;

/// Which slice (0..slices, fractional) a distance ahead of the camera falls in: thin near the camera, thick far off.
pub fn slice_of(z: f32, far: f32, slices: u32) -> f32 {
    let far = far.max(FOG_NEAR * 2.0);
    ((z.max(FOG_NEAR) / FOG_NEAR).ln() / (far / FOG_NEAR).ln() * slices as f32).clamp(0.0, slices as f32)
}

/// The distance where slice `k` starts.
pub fn slice_start(k: f32, far: f32, slices: u32) -> f32 {
    FOG_NEAR * (far.max(FOG_NEAR * 2.0) / FOG_NEAR).powf(k / slices.max(1) as f32)
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuVolume {
    center_density: [f32; 4],
    half_soft: [f32; 4],
    color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FogParams {
    /// Tiles across and down, slices, lamps.
    dims: [f32; 4],
    /// Near, far, forward (g), brightness.
    range: [f32; 4],
    /// Height fog: density, falloff, base height, on.
    height: [f32; 4],
    /// The fog's colour; how many volumes.
    color: [f32; 4],
    /// The camera's forward (unit) and its place.
    forward: [f32; 4],
    eye: [f32; 4],
    /// The plain (unjittered) view and projection's inverse.
    inv_view_proj: [[f32; 4]; 4],
    volumes: [GpuVolume; MAX_FOG_VOLUMES],
}

/// What the fog is worked out from this frame.
pub struct FogInput<'a> {
    pub settings: &'a VolumetricFog,
    pub fog: Option<&'a crate::Fog>,
    pub volumes: &'a [FogVolume],
    pub view_proj: Mat4,
    pub eye: Vec3,
    pub forward: Vec3,
}

pub(crate) struct FogPass {
    quality: FogQuality,
    scatter: wgpu::Texture,
    /// Kept with its view (what the main shader reads).
    _integrated: wgpu::Texture,
    pub integrated_view: wgpu::TextureView,
    params: wgpu::Buffer,
    inject_layout: wgpu::BindGroupLayout,
    integrate_layout: wgpu::BindGroupLayout,
    inject: wgpu::ComputePipeline,
    integrate: wgpu::ComputePipeline,
}

/// The fog compute shaders, with the main shader's Light and Frame (one definition of each).
pub(crate) fn shader_source() -> String {
    let main = include_str!("shader.wgsl");
    let from = main.find("struct Light").expect("the main shader has its Light");
    let to = main.find("struct Object").expect("and its Object after the Frame");
    format!("{}\n{}", &main[from..to], include_str!("fog.wgsl"))
}

fn volume_texture(device: &wgpu::Device, label: &str, d: [u32; 3]) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: d[0], height: d[1], depth_or_array_layers: d[2] },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D3,
        format: wgpu::TextureFormat::Rgba16Float,
        usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    })
}

impl FogPass {
    pub fn new(device: &wgpu::Device, quality: FogQuality) -> FogPass {
        let d = quality.dims();
        let scatter = volume_texture(device, "fog scatter", d);
        let integrated = volume_texture(device, "fog integrated", d);
        let integrated_view = integrated.create_view(&Default::default());
        let params = device.create_buffer(&wgpu::BufferDescriptor { label: Some("fog params"), size: std::mem::size_of::<FogParams>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::COMPUTE, ty, count: None };
        let uniform = wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None };
        let store = wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format: wgpu::TextureFormat::Rgba16Float, view_dimension: wgpu::TextureViewDimension::D3 };
        let inject_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("fog inject"),
            entries: &[
                entry(0, uniform),
                entry(1, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2Array, multisampled: false }),
                entry(2, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison)),
                entry(3, uniform),
                entry(4, store),
            ],
        });
        let integrate_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("fog integrate"),
            entries: &[entry(3, uniform), entry(5, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D3, multisampled: false }), entry(6, store)],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("hearth fog"), source: wgpu::ShaderSource::Wgsl(shader_source().into()) });
        let make = |layout: &wgpu::BindGroupLayout, entry: &str| {
            let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some(entry), bind_group_layouts: &[Some(layout)], immediate_size: 0 });
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some(entry), layout: Some(&pl), module: &module, entry_point: Some(entry), compilation_options: Default::default(), cache: None })
        };
        let inject = make(&inject_layout, "inject");
        let integrate = make(&integrate_layout, "integrate");
        FogPass { quality, scatter, _integrated: integrated, integrated_view, params, inject_layout, integrate_layout, inject, integrate }
    }

    pub fn quality(&self) -> FogQuality {
        self.quality
    }

    /// Works the fog out for this frame (`frame`: the frame's numbers, for the sun, its shadow and the lamps).
    #[allow(clippy::too_many_arguments)]
    pub fn run(&self, device: &wgpu::Device, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, input: &FogInput, frame: &wgpu::Buffer, shadow: &wgpu::TextureView, shadow_sampler: &wgpu::Sampler) {
        let d = self.quality.dims();
        let s = input.settings;
        let mut volumes = [GpuVolume::zeroed(); MAX_FOG_VOLUMES];
        let n = input.volumes.len().min(MAX_FOG_VOLUMES);
        for (g, v) in volumes.iter_mut().zip(input.volumes) {
            *g = GpuVolume { center_density: [v.center[0], v.center[1], v.center[2], v.density.max(0.0)], half_soft: half_size_soft(v), color: [v.color[0], v.color[1], v.color[2], 0.0] };
        }
        let (height, color) = match input.fog {
            Some(f) => ([f.density.max(0.0), f.height_falloff.max(0.0), f.base_height, 1.0], [f.color[0], f.color[1], f.color[2], n as f32]),
            None => ([0.0; 4], [0.6, 0.65, 0.7, n as f32]),
        };
        let p = FogParams {
            dims: [d[0] as f32, d[1] as f32, d[2] as f32, if s.lamps { self.quality.lamps() as f32 } else { 0.0 }],
            range: [FOG_NEAR, s.distance.max(FOG_NEAR * 4.0), s.forward.clamp(-0.95, 0.95), s.brightness.max(0.0)],
            height,
            color,
            forward: [input.forward.x, input.forward.y, input.forward.z, 0.0],
            eye: [input.eye.x, input.eye.y, input.eye.z, 1.0],
            inv_view_proj: input.view_proj.inverse().to_cols_array_2d(),
            volumes,
        };
        queue.write_buffer(&self.params, 0, bytemuck::bytes_of(&p));
        let scatter_view = self.scatter.create_view(&Default::default());
        let inject_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("fog inject"),
            layout: &self.inject_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: frame.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(shadow) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(shadow_sampler) },
                wgpu::BindGroupEntry { binding: 3, resource: self.params.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&scatter_view) },
            ],
        });
        let integrate_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("fog integrate"),
            layout: &self.integrate_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 3, resource: self.params.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(&scatter_view) },
                wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(&self.integrated_view) },
            ],
        });
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("hearth fog"), timestamp_writes: None });
        pass.set_pipeline(&self.inject);
        pass.set_bind_group(0, &inject_group, &[]);
        pass.dispatch_workgroups(d[0].div_ceil(4), d[1].div_ceil(4), d[2].div_ceil(4));
        pass.set_pipeline(&self.integrate);
        pass.set_bind_group(0, &integrate_group, &[]);
        pass.dispatch_workgroups(d[0].div_ceil(8), d[1].div_ceil(8), 1);
    }
}

fn half_size_soft(v: &FogVolume) -> [f32; 4] {
    [v.half_size[0].abs(), v.half_size[1].abs(), v.half_size[2].abs(), v.soft.max(0.01)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slices_are_thin_near_the_camera_and_meet_end_to_end() {
        let (far, n) = (120.0, 64);
        assert!((slice_start(0.0, far, n) - FOG_NEAR).abs() < 1e-5);
        assert!((slice_start(n as f32, far, n) - far).abs() < 1e-2);
        assert!(slice_start(1.0, far, n) - slice_start(0.0, far, n) < slice_start(64.0, far, n) - slice_start(63.0, far, n));
        for k in 0..n {
            let z = slice_start(k as f32 + 0.5, far, n);
            assert!((slice_of(z, far, n) - (k as f32 + 0.5)).abs() < 1e-3);
        }
        assert_eq!(slice_of(0.01, far, n), 0.0);
        assert_eq!(slice_of(5000.0, far, n), n as f32);
    }

    #[test]
    fn older_scenes_have_it_off_and_the_shaders_are_valid() {
        let v: VolumetricFog = serde_json::from_str("{}").unwrap();
        assert_eq!(v.quality, FogQuality::Off);
        assert!(FogQuality::Low.dims().iter().product::<u32>() < FogQuality::High.dims().iter().product::<u32>() / 6, "the laptop's grid is far smaller");
        let src = shader_source();
        let m = naga::front::wgsl::parse_str(&src).unwrap_or_else(|e| panic!("{}", e.emit_to_string(&src)));
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&m).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(std::mem::size_of::<FogParams>() % 16, 0);
    }
}
