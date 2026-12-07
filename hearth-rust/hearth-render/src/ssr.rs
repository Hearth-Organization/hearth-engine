//! Screen-space reflections (see ssr.wgsl).

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};

pub const SURFACE: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
pub const TINT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuView {
    view_proj: [[f32; 4]; 4],
    inv_view_proj: [[f32; 4]; 4],
    camera: [f32; 4],
    params: [f32; 4],
}

pub(crate) struct SsrPass {
    layout: wgpu::BindGroupLayout,
    trace: wgpu::RenderPipeline,
    add: wgpu::RenderPipeline,
    gi: wgpu::RenderPipeline,
    gi_blur: wgpu::RenderPipeline,
    gi_raw: wgpu::Texture,
    gi_soft: wgpu::Texture,
    view: wgpu::Buffer,
    /// The bounce pass's own settings (the reflections' are written in the same frame).
    bounce_view: wgpu::Buffer,
    sampler: wgpu::Sampler,
    /// Each pixel's facing (xyz) and how shiny it is (a), written by the depth pass.
    pub surface: wgpu::Texture,
    /// The colour metals give their reflections.
    pub tint: wgpu::Texture,
    result: wgpu::Texture,
    /// Ray traced reflections and bounced light (rt.rs writes them on graphics cards with ray tracing; a is 1 where
    /// there is something). Cleared when nothing traced them this frame, so the screen-space ones are used alone.
    pub rt_reflected: wgpu::Texture,
    pub rt_bounced: wgpu::Texture,
    /// Whether the ray traced pictures hold this frame's light.
    rt_fresh: std::sync::atomic::AtomicBool,
}

fn target(device: &wgpu::Device, label: &str, w: u32, h: u32) -> wgpu::Texture {
    target_as(device, label, w, h, SURFACE)
}

fn target_as(device: &wgpu::Device, label: &str, w: u32, h: u32, format: wgpu::TextureFormat) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    })
}

impl SsrPass {
    pub fn new(device: &wgpu::Device, hdr: wgpu::TextureFormat, w: u32, h: u32) -> SsrPass {
        let e = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT, ty, count: None };
        let float = |filterable| wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ssr"),
            entries: &[
                e(0, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }),
                e(1, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }),
                e(2, float(false)),
                e(3, float(true)),
                e(4, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
                e(5, float(false)),
                e(6, float(false)),
                e(7, float(false)),
            ],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("hearth ssr"), source: wgpu::ShaderSource::Wgsl(include_str!("ssr.wgsl").into()) });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("ssr"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
        let make = |entry: &str, format, blend| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entry),
                layout: Some(&pl),
                vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_full"), compilation_options: Default::default(), buffers: &[] },
                fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some(entry), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::COLOR })] }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let add = wgpu::BlendState { color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add }, alpha: wgpu::BlendComponent::OVER };
        SsrPass {
            trace: make("fs_trace", SURFACE, None),
            gi: make("fs_gi", SURFACE, None),
            gi_blur: make("fs_gi_blur", SURFACE, None),
            gi_raw: target(device, "hearth bounce", w, h),
            gi_soft: target(device, "hearth bounce soft", w, h),
            add: make("fs_add", hdr, Some(add)),
            view: device.create_buffer(&wgpu::BufferDescriptor { label: Some("ssr view"), size: std::mem::size_of::<GpuView>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false }),
            bounce_view: device.create_buffer(&wgpu::BufferDescriptor { label: Some("bounce view"), size: std::mem::size_of::<GpuView>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false }),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor { label: Some("ssr"), mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() }),
            surface: target(device, "hearth surfaces", w, h),
            tint: target_as(device, "hearth reflection tint", w, h, TINT),
            result: target(device, "hearth reflections", w, h),
            rt_reflected: target(device, "hearth ray traced reflections", w, h),
            rt_bounced: target(device, "hearth ray traced bounce", w, h),
            rt_fresh: std::sync::atomic::AtomicBool::new(false),
            layout,
        }
    }

    pub fn resize(&mut self, device: &wgpu::Device, w: u32, h: u32) {
        self.surface = target(device, "hearth surfaces", w, h);
        self.tint = target_as(device, "hearth reflection tint", w, h, TINT);
        self.result = target(device, "hearth reflections", w, h);
        self.gi_raw = target(device, "hearth bounce", w, h);
        self.gi_soft = target(device, "hearth bounce soft", w, h);
        self.rt_reflected = target(device, "hearth ray traced reflections", w, h);
        self.rt_bounced = target(device, "hearth ray traced bounce", w, h);
        self.rt_fresh.store(false, std::sync::atomic::Ordering::Relaxed);
    }

    /// The ray traced pictures were written this frame (rt.rs); `forget_rt` at the frame's start undoes it.
    pub fn rt_traced(&self) {
        self.rt_fresh.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    /// No ray traced light this frame: its pictures are cleared so last frame's isn't reflected.
    pub fn forget_rt(&self, encoder: &mut wgpu::CommandEncoder) {
        if !self.rt_fresh.swap(false, std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        let (a, b) = (self.rt_reflected.create_view(&Default::default()), self.rt_bounced.create_view(&Default::default()));
        let clear = |view| Some(wgpu::RenderPassColorAttachment { view, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store } });
        drop(encoder.begin_render_pass(&wgpu::RenderPassDescriptor { label: Some("hearth ray traced light cleared"), color_attachments: &[clear(&a), clear(&b)], depth_stencil_attachment: None, occlusion_query_set: None, timestamp_writes: None, multiview_mask: None }));
    }

    /// Light bouncing off what's near, added onto the scene (see fs_gi). Run before the reflections.
    #[allow(clippy::too_many_arguments)]
    pub fn run_bounce(&self, device: &wgpu::Device, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, depth: &wgpu::Texture, hdr: &wgpu::Texture, view_proj: Mat4, eye: Vec3, strength: f32, reach: f32) {
        queue.write_buffer(&self.bounce_view, 0, bytemuck::bytes_of(&GpuView { view_proj: view_proj.to_cols_array_2d(), inv_view_proj: view_proj.inverse().to_cols_array_2d(), camera: eye.extend(1.0).to_array(), params: [strength, 40.0, 0.35, reach.max(0.5)] }));
        let depth_view = depth.create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() });
        let (surface, colour, tint) = (self.surface.create_view(&Default::default()), hdr.create_view(&Default::default()), self.tint.create_view(&Default::default()));
        let (raw, soft) = (self.gi_raw.create_view(&Default::default()), self.gi_soft.create_view(&Default::default()));
        let dummy = target(device, "bounce dummy", 1, 1).create_view(&Default::default());
        let (rt_reflected, rt_bounced) = (self.rt_reflected.create_view(&Default::default()), self.rt_bounced.create_view(&Default::default()));
        let run = |encoder: &mut wgpu::CommandEncoder, pipeline: &wgpu::RenderPipeline, second: &wgpu::TextureView, colour_in: &wgpu::TextureView, out: &wgpu::TextureView, add: bool| {
            let g = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("bounce"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.bounce_view.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&depth_view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(second) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(colour_in) },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                    wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(&tint) },
                    wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(&rt_reflected) },
                    wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::TextureView(&rt_bounced) },
                ],
            });
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("hearth bounce"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: out, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: if add { wgpu::LoadOp::Load } else { wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT) }, store: wgpu::StoreOp::Store } })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
                multiview_mask: None,
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &g, &[]);
            pass.draw(0..3, 0..1);
        };
        run(encoder, &self.gi, &surface, &colour, &raw, false);
        run(encoder, &self.gi_blur, &raw, &dummy, &soft, false);
        run(encoder, &self.add, &soft, &dummy, &colour, true);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn run(&self, device: &wgpu::Device, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, depth: &wgpu::Texture, hdr: &wgpu::Texture, view_proj: Mat4, eye: Vec3, strength: f32, reach: f32) {
        queue.write_buffer(&self.view, 0, bytemuck::bytes_of(&GpuView { view_proj: view_proj.to_cols_array_2d(), inv_view_proj: view_proj.inverse().to_cols_array_2d(), camera: eye.extend(1.0).to_array(), params: [strength, reach.max(1.0), 0.35, 0.0] }));
        let depth_view = depth.create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() });
        let (surface, result, colour) = (self.surface.create_view(&Default::default()), self.result.create_view(&Default::default()), hdr.create_view(&Default::default()));
        let tint = self.tint.create_view(&Default::default());
        let (rt_reflected, rt_bounced) = (self.rt_reflected.create_view(&Default::default()), self.rt_bounced.create_view(&Default::default()));
        let group = |second: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("ssr"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.view.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&depth_view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(second) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&colour) },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                    wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(&tint) },
                    wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(&rt_reflected) },
                    wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::TextureView(&rt_bounced) },
                ],
            })
        };
        // Trace into the reflections picture...
        {
            let g = group(&surface);
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("hearth ssr"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &result, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store } })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.trace);
            pass.set_bind_group(0, &g, &[]);
            pass.draw(0..3, 0..1);
        }
        // ...then add them onto the scene (a separate layout use: colour isn't read here).
        let dummy = target(device, "ssr dummy", 1, 1).create_view(&Default::default());
        let g = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ssr add"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.view.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&depth_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&result) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&dummy) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(&tint) },
                    wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(&rt_reflected) },
                    wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::TextureView(&rt_bounced) },
            ],
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("hearth ssr add"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &colour, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store } })],
            depth_stencil_attachment: None,
            occlusion_query_set: None,
            timestamp_writes: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.add);
        pass.set_bind_group(0, &g, &[]);
        pass.draw(0..3, 0..1);
    }
}
