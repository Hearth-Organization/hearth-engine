//! Reflection and light probes (Atom's reflection probes and DiffuseProbeGrid's remembered light): a probe is a
//! point that photographs everything round it, six ways (a cube of 128 x 128 views, sharp to blurred in its smaller
//! sizes), once when it's placed and again when asked. Things inside its reach reflect what it saw, off screen too
//! (the room behind the camera in a shiny floor), and are lit by the light it saw bouncing round (a red wall lighting
//! the corner red even when the wall isn't in view).

use glam::{Mat4, Vec3};

use crate::Camera;

/// The most probes at once.
pub const MAX_PROBES: usize = 8;
/// Each view's size, and the sizes kept (128, 64 ... 1).
pub const PROBE_SIZE: u32 = 128;
pub const PROBE_MIPS: u32 = 8;

/// A probe: where it is, how far it reaches (metres) and a number to change when it should look again.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Probe {
    pub position: Vec3,
    pub radius: f32,
    pub version: u32,
}

/// The six ways a probe looks: forward and up (the shader picks a face the same way: `face_uv`).
pub const FACES: [(Vec3, Vec3); 6] = [(Vec3::X, Vec3::Z), (Vec3::NEG_X, Vec3::Z), (Vec3::Y, Vec3::Z), (Vec3::NEG_Y, Vec3::Z), (Vec3::Z, Vec3::Y), (Vec3::NEG_Z, Vec3::Y)];

/// The camera for one face of a probe (90 degrees, square).
pub fn face_camera(p: &Probe, face: usize) -> Camera {
    let (f, up) = FACES[face];
    Camera { eye: p.position, target: p.position + f, up, fov: 90.0, near: 0.05, far: p.radius.max(1.0) * 4.0 + 50.0 }
}

pub fn face_view_proj(p: &Probe, face: usize) -> Mat4 {
    face_camera(p, face).view_proj(1.0)
}

/// Which face a direction falls on and where on it (0..1), as the capture cameras drew it.
pub fn face_uv(d: Vec3) -> (usize, [f32; 2]) {
    let a = d.abs();
    let face = if a.x >= a.y && a.x >= a.z {
        if d.x > 0.0 { 0 } else { 1 }
    } else if a.y >= a.z {
        if d.y > 0.0 { 2 } else { 3 }
    } else if d.z > 0.0 {
        4
    } else {
        5
    };
    let (f, up) = FACES[face];
    let r = f.cross(up).normalize();
    let u = r.cross(f);
    let k = d.dot(f).max(1e-6);
    let (x, y) = (d.dot(r) / k, d.dot(u) / k);
    (face, [(x + 1.0) * 0.5, (1.0 - y) * 0.5])
}

/// Which probe lights a point and how much (1 inside, fading to 0 at its edge): the nearest whose reach it's in.
pub fn probe_for(probes: &[Probe], at: Vec3) -> Option<(usize, f32)> {
    probes
        .iter()
        .enumerate()
        .take(MAX_PROBES)
        .map(|(k, p)| (k, (at - p.position).length() / p.radius.max(0.01)))
        .filter(|(_, d)| *d < 1.0)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(k, d)| (k, ((1.0 - d) / 0.2).clamp(0.0, 1.0)))
}

/// The probes on the graphics card: their views (a 2D array, six layers a probe, every size kept), a depth for
/// drawing them, a frame for each face, and the pass that makes the smaller sizes.
pub(crate) struct ProbeKit {
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    pub depth: wgpu::Texture,
    pub frames: Vec<wgpu::Buffer>,
    pub sampler: wgpu::Sampler,
    /// What each slot last photographed.
    pub captured: Vec<Option<Probe>>,
    blit_layout: wgpu::BindGroupLayout,
    blit: wgpu::RenderPipeline,
}

impl ProbeKit {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat, depth_format: wgpu::TextureFormat, frame_size: u64) -> ProbeKit {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("probes"),
            size: wgpu::Extent3d { width: PROBE_SIZE, height: PROBE_SIZE, depth_or_array_layers: (MAX_PROBES * 6) as u32 },
            mip_level_count: PROBE_MIPS,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
        let depth = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("probe depth"),
            size: wgpu::Extent3d { width: PROBE_SIZE, height: PROBE_SIZE, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: depth_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let frames = (0..6).map(|_| device.create_buffer(&wgpu::BufferDescriptor { label: Some("probe face frame"), size: frame_size, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false })).collect();
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor { label: Some("probes"), mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, mipmap_filter: wgpu::MipmapFilterMode::Linear, ..Default::default() });
        let blit_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("probe blit"),
            entries: &[
                wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None },
                wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
            ],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("probe blit"), source: wgpu::ShaderSource::Wgsl(include_str!("probe_blit.wgsl").into()) });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("probe blit"), bind_group_layouts: &[Some(&blit_layout)], immediate_size: 0 });
        let blit = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("probe blit"),
            layout: Some(&pl),
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_full"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some("fs_down"), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })] }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        ProbeKit { texture, view, depth, frames, sampler, captured: vec![None; MAX_PROBES], blit_layout, blit }
    }

    /// One face's view at one size (for drawing into).
    pub fn face_view(&self, layer: u32, mip: u32) -> wgpu::TextureView {
        self.texture.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2), base_array_layer: layer, array_layer_count: Some(1), base_mip_level: mip, mip_level_count: Some(1), ..Default::default() })
    }

    /// The smaller sizes of one probe's six views, each from the size above.
    pub fn make_smaller(&self, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder, slot: usize) {
        for face in 0..6u32 {
            let layer = slot as u32 * 6 + face;
            for mip in 1..PROBE_MIPS {
                let src = self.face_view(layer, mip - 1);
                let dst = self.face_view(layer, mip);
                let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("probe blit"),
                    layout: &self.blit_layout,
                    entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&src) }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) }],
                });
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("probe blit"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &dst, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })],
                    depth_stencil_attachment: None,
                    occlusion_query_set: None,
                    timestamp_writes: None,
                    multiview_mask: None,
                });
                pass.set_pipeline(&self.blit);
                pass.set_bind_group(0, &group, &[]);
                pass.draw(0..3, 0..1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_direction_lands_where_the_face_camera_drew_it() {
        let p = Probe { position: Vec3::new(1.0, 2.0, 3.0), radius: 10.0, version: 0 };
        for d in [Vec3::new(1.0, 0.3, -0.2), Vec3::new(-0.2, 1.0, 0.5), Vec3::new(0.1, -0.4, -1.0), Vec3::new(-1.0, 0.9, 0.95), Vec3::new(0.2, 0.1, 1.0)] {
            let d = d.normalize();
            let (face, uv) = face_uv(d);
            let clip = face_view_proj(&p, face) * (p.position + d * 5.0).extend(1.0);
            let (nx, ny) = (clip.x / clip.w, clip.y / clip.w);
            let want = [(nx + 1.0) * 0.5, (1.0 - ny) * 0.5];
            assert!((uv[0] - want[0]).abs() < 1e-4 && (uv[1] - want[1]).abs() < 1e-4, "{d:?}: face {face} uv {uv:?} vs drawn {want:?}");
            assert!((0.0..=1.0).contains(&uv[0]) && (0.0..=1.0).contains(&uv[1]));
        }
        let probes = [Probe { position: Vec3::ZERO, radius: 5.0, version: 0 }, Probe { position: Vec3::new(8.0, 0.0, 0.0), radius: 5.0, version: 0 }];
        assert_eq!(probe_for(&probes, Vec3::new(7.0, 0.0, 0.0)).map(|p| p.0), Some(1));
        assert_eq!(probe_for(&probes, Vec3::new(1.0, 0.0, 0.0)), Some((0, 1.0)));
        assert_eq!(probe_for(&probes, Vec3::new(20.0, 0.0, 0.0)), None);
    }
}
