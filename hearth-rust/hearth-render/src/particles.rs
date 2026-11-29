//! Drawing particles (see particles.wgsl). The game simulates them; the renderer draws what it's given.

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuView {
    view_proj: [[f32; 4]; 4],
    right: [f32; 4],
    up: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuParticle {
    pos_size: [f32; 4],
    color: [f32; 4],
    more: [f32; 4],
}

pub(crate) struct ParticlePass {
    layout: wgpu::BindGroupLayout,
    blend: wgpu::RenderPipeline,
    glow: wgpu::RenderPipeline,
    view: wgpu::Buffer,
}

impl ParticlePass {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat, depth: wgpu::TextureFormat) -> ParticlePass {
        let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry { binding, visibility, ty, count: None };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("particles"),
            entries: &[
                entry(0, wgpu::ShaderStages::VERTEX, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }),
                entry(1, wgpu::ShaderStages::FRAGMENT, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }),
                entry(2, wgpu::ShaderStages::FRAGMENT, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
            ],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("hearth particles"), source: wgpu::ShaderSource::Wgsl(include_str!("particles.wgsl").into()) });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("particles"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
        let attrs = [
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 0, shader_location: 0 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 16, shader_location: 1 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 32, shader_location: 2 },
        ];
        let make = |label: &str, blend: wgpu::BlendState| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pl),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_particle"),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout { array_stride: 48, step_mode: wgpu::VertexStepMode::Instance, attributes: &attrs })],
                },
                fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some("fs_particle"), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format, blend: Some(blend), write_mask: wgpu::ColorWrites::ALL })] }),
                primitive: wgpu::PrimitiveState::default(),
                // Hidden behind walls, but they don't hide each other.
                depth_stencil: Some(wgpu::DepthStencilState { format: depth, depth_write_enabled: Some(false), depth_compare: Some(wgpu::CompareFunction::LessEqual), stencil: Default::default(), bias: Default::default() }),
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let glow = wgpu::BlendState {
            color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::SrcAlpha, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
            alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
        };
        ParticlePass {
            blend: make("hearth particles", wgpu::BlendState::ALPHA_BLENDING),
            glow: make("hearth glowing particles", glow),
            view: device.create_buffer(&wgpu::BufferDescriptor { label: Some("particle view"), size: std::mem::size_of::<GpuView>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false }),
            layout,
        }
    }

    /// Draws the batches into the open main pass (see-through ones far to near).
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&self, device: &wgpu::Device, queue: &wgpu::Queue, pass: &mut wgpu::RenderPass<'_>, batches: &[crate::ParticleBatch], view_proj: Mat4, eye: Vec3, forward: Vec3, up: Vec3, textures: &dyn Fn(Option<crate::TextureId>) -> Option<wgpu::TextureView>, sampler: &wgpu::Sampler) {
        if batches.iter().all(|b| b.particles.is_empty()) {
            return;
        }
        let right = forward.cross(up).normalize_or(Vec3::X);
        let up = right.cross(forward).normalize_or(Vec3::Z);
        queue.write_buffer(&self.view, 0, bytemuck::bytes_of(&GpuView { view_proj: view_proj.to_cols_array_2d(), right: right.extend(0.0).to_array(), up: up.extend(0.0).to_array() }));
        for b in batches.iter().filter(|b| !b.particles.is_empty()) {
            let mut list: Vec<&crate::Particle> = b.particles.iter().collect();
            if !b.glow {
                list.sort_by(|a, c| (c.position - eye).length_squared().total_cmp(&(a.position - eye).length_squared()));
            }
            let data: Vec<GpuParticle> = list
                .iter()
                .map(|p| GpuParticle { pos_size: p.position.extend(p.size).to_array(), color: p.color, more: [p.rotation, if b.texture.is_none() { 1.0 } else { 0.0 }, 0.0, 0.0] })
                .collect();
            let Some(view) = textures(b.texture) else { continue };
            let instances = wgpu::util::DeviceExt::create_buffer_init(device, &wgpu::util::BufferInitDescriptor { label: Some("particles"), contents: bytemuck::cast_slice(&data), usage: wgpu::BufferUsages::VERTEX });
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("particles"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.view.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(sampler) },
                ],
            });
            pass.set_pipeline(if b.glow { &self.glow } else { &self.blend });
            pass.set_bind_group(0, &group, &[]);
            pass.set_vertex_buffer(0, instances.slice(..));
            pass.draw(0..6, 0..data.len() as u32);
        }
    }
}
