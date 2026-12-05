//! Decals (see decals.wgsl): painted after the solid things, reading the depth picture to find the surface.

use bytemuck::{Pod, Zeroable};
use glam::Mat4;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuView {
    view_proj: [[f32; 4]; 4],
    inv_view_proj: [[f32; 4]; 4],
    size: [f32; 4],
    /// Towards the sun (for bumps).
    sun: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuDecal {
    model: [[f32; 4]; 4],
    inv_model: [[f32; 4]; 4],
    color: [f32; 4],
    kind: [f32; 4],
    /// The cosine of the widest angle it paints at, how much it shines, its bump.
    more: [f32; 4],
}

pub(crate) struct DecalPass {
    view_layout: wgpu::BindGroupLayout,
    decal_layout: wgpu::BindGroupLayout,
    tint: wgpu::RenderPipeline,
    paint: wgpu::RenderPipeline,
    view: wgpu::Buffer,
}

impl DecalPass {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> DecalPass {
        let e = |binding, visibility, ty| wgpu::BindGroupLayoutEntry { binding, visibility, ty, count: None };
        let uni = wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None };
        let vf = wgpu::ShaderStages::VERTEX_FRAGMENT;
        let view_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("decal view"),
            entries: &[e(0, vf, uni), e(1, wgpu::ShaderStages::FRAGMENT, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false })],
        });
        let decal_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("decal"),
            entries: &[
                e(0, vf, uni),
                e(1, wgpu::ShaderStages::FRAGMENT, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }),
                e(2, wgpu::ShaderStages::FRAGMENT, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
            ],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("hearth decals"), source: wgpu::ShaderSource::Wgsl(include_str!("decals.wgsl").into()) });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("decals"), bind_group_layouts: &[Some(&view_layout), Some(&decal_layout)], immediate_size: 0 });
        let max = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Max };
        let wet = wgpu::BlendState { color: max, alpha: max };
        let make = |blend: wgpu::BlendState| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("hearth decals"),
                layout: Some(&pl),
                vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_decal"), compilation_options: Default::default(), buffers: &[] },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_decal"),
                    compilation_options: Default::default(),
                    targets: &[
                        Some(wgpu::ColorTargetState { format, blend: Some(blend), write_mask: wgpu::ColorWrites::COLOR }),
                        // How shiny the surface is (for the reflections): a wet decal raises it, never lowers it.
                        Some(wgpu::ColorTargetState { format: crate::ssr::SURFACE, blend: Some(wet), write_mask: wgpu::ColorWrites::ALPHA }),
                    ],
                }),
                // The back faces, so the decal still shows with the camera inside its box.
                primitive: wgpu::PrimitiveState { cull_mode: Some(wgpu::Face::Front), ..Default::default() },
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let multiply = wgpu::BlendState {
            color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Dst, dst_factor: wgpu::BlendFactor::Zero, operation: wgpu::BlendOperation::Add },
            alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
        };
        DecalPass {
            tint: make(multiply),
            paint: make(wgpu::BlendState::ALPHA_BLENDING),
            view: device.create_buffer(&wgpu::BufferDescriptor { label: Some("decal view"), size: std::mem::size_of::<GpuView>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false }),
            view_layout,
            decal_layout,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw(&self, device: &wgpu::Device, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, [target, surface]: [&wgpu::TextureView; 2], depth: &wgpu::Texture, decals: &[crate::Decal], view_proj: Mat4, size: [u32; 2], sun: glam::Vec3, textures: &dyn Fn(Option<crate::TextureId>) -> Option<wgpu::TextureView>, sampler: &wgpu::Sampler) {
        if decals.is_empty() {
            return;
        }
        queue.write_buffer(&self.view, 0, bytemuck::bytes_of(&GpuView { view_proj: view_proj.to_cols_array_2d(), inv_view_proj: view_proj.inverse().to_cols_array_2d(), size: [size[0] as f32, size[1] as f32, 0.0, 0.0], sun: [sun.x, sun.y, sun.z, 0.0] }));
        let depth_view = depth.create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() });
        let view_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("decal view"),
            layout: &self.view_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: self.view.as_entire_binding() }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&depth_view) }],
        });
        let groups: Vec<(bool, wgpu::BindGroup)> = decals
            .iter()
            .filter_map(|d| {
                let pic = textures(d.texture)?;
                let data = GpuDecal {
                    model: d.transform.to_cols_array_2d(),
                    inv_model: d.transform.inverse().to_cols_array_2d(),
                    color: d.color,
                    kind: [d.shape as u32 as f32, if d.paint { 1.0 } else { 0.0 }, d.seed, if d.texture.is_some() { 1.0 } else { 0.0 }],
                    more: [if d.max_angle >= 180.0 { -2.0 } else { d.max_angle.max(0.0).to_radians().cos() }, d.shine.clamp(0.0, 1.0), d.bump.clamp(-1.0, 1.0), 0.0],
                };
                let buf = wgpu::util::DeviceExt::create_buffer_init(device, &wgpu::util::BufferInitDescriptor { label: Some("decal"), contents: bytemuck::bytes_of(&data), usage: wgpu::BufferUsages::UNIFORM });
                Some((
                    d.paint,
                    device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("decal"),
                        layout: &self.decal_layout,
                        entries: &[
                            wgpu::BindGroupEntry { binding: 0, resource: buf.as_entire_binding() },
                            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&pic) },
                            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(sampler) },
                        ],
                    }),
                ))
            })
            .collect();
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("hearth decals"),
            color_attachments: &[
                Some(wgpu::RenderPassColorAttachment { view: target, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store } }),
                Some(wgpu::RenderPassColorAttachment { view: surface, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store } }),
            ],
            depth_stencil_attachment: None,
            occlusion_query_set: None,
            timestamp_writes: None,
            multiview_mask: None,
        });
        pass.set_bind_group(0, &view_group, &[]);
        for (paint, g) in &groups {
            pass.set_pipeline(if *paint { &self.paint } else { &self.tint });
            pass.set_bind_group(1, g, &[]);
            pass.draw(0..36, 0..1);
        }
    }
}
