//! The finishing pass: bloom, exposure, tone mapping, colour grading, vignette and grain. The scene is drawn in high
//! range (brighter than white allowed) and this turns it into the picture.

use bytemuck::{Pod, Zeroable};

pub const HDR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// How the finished picture looks.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Post {
    /// How much bright things glow (0 = off).
    pub bloom: f32,
    /// Only what's brighter than this glows (1 = white).
    pub bloom_threshold: f32,
    /// 0 = grey, 1 = as is, 2 = very colourful.
    pub saturation: f32,
    /// 1 = as is.
    pub contrast: f32,
    /// Below 0 cooler (blue), above warmer (orange).
    pub warmth: f32,
    /// How much the corners darken (0 = off).
    pub vignette: f32,
    /// Film grain (0 = off; Noclip Protocol turns it up as sanity drops).
    pub grain: f32,
    /// Soft darkening where things meet (ambient occlusion): 0 = off, 1 = normal.
    pub ao: f32,
    /// How far ambient occlusion looks (metres).
    pub ao_radius: f32,
    /// Smooth the jagged edges (FXAA).
    pub smooth_edges: bool,
    /// Reflections of what's on screen in shiny surfaces (0 = off, 1 = normal).
    pub reflections: f32,
    /// How far reflections look (metres).
    pub reflection_reach: f32,
    /// Light bouncing off what's near (global illumination): 0 = off, 1 = normal.
    pub bounce: f32,
    /// How far bounced light reaches (metres).
    pub bounce_reach: f32,
}

impl Default for Post {
    fn default() -> Post {
        Post { bloom: 0.06, bloom_threshold: 1.0, saturation: 1.0, contrast: 1.0, warmth: 0.0, vignette: 0.0, grain: 0.0, ao: 1.0, ao_radius: 0.5, smooth_edges: true, reflections: 1.0, reflection_reach: 40.0, bounce: 1.0, bounce_reach: 3.0 }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuPost {
    bloom: [f32; 4],
    grade: [f32; 4],
    fx: [f32; 4],
}

pub(crate) struct PostChain {
    layout: wgpu::BindGroupLayout,
    down_first: wgpu::RenderPipeline,
    down: wgpu::RenderPipeline,
    up: wgpu::RenderPipeline,
    compose: wgpu::RenderPipeline,
    fxaa: wgpu::RenderPipeline,
    /// The finished picture before edge smoothing.
    ldr: wgpu::Texture,
    sampler: wgpu::Sampler,
    uniform: wgpu::Buffer,
    pub hdr: wgpu::Texture,
    bloom: Vec<wgpu::Texture>,
    frame: u32,
}

fn texture(device: &wgpu::Device, label: &str, w: u32, h: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: HDR,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    })
}

fn ldr_texture(device: &wgpu::Device, format: wgpu::TextureFormat, w: u32, h: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("hearth before smoothing"),
        size: wgpu::Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    })
}

fn chain(device: &wgpu::Device, w: u32, h: u32) -> (wgpu::Texture, Vec<wgpu::Texture>) {
    let levels = ((w.min(h).max(1) as f32).log2().floor() as i32 - 3).clamp(1, 6) as u32;
    let bloom = (0..levels).map(|i| texture(device, "hearth bloom", w >> (i + 1), h >> (i + 1))).collect();
    (texture(device, "hearth hdr", w, h), bloom)
}

impl PostChain {
    pub fn new(device: &wgpu::Device, out: wgpu::TextureFormat, w: u32, h: u32) -> PostChain {
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT, ty, count: None };
        let tex = wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("post"),
            entries: &[
                entry(0, tex),
                entry(1, tex),
                entry(2, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
                entry(3, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }),
            ],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("hearth post"), source: wgpu::ShaderSource::Wgsl(include_str!("post.wgsl").into()) });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("post"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
        let make = |entry: &str, format: wgpu::TextureFormat, blend: Option<wgpu::BlendState>| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entry),
                layout: Some(&pl),
                vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_full"), compilation_options: Default::default(), buffers: &[] },
                fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some(entry), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })] }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let add = wgpu::BlendState { color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add }, alpha: wgpu::BlendComponent::OVER };
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("post"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor { label: Some("post"), size: std::mem::size_of::<GpuPost>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let (hdr, bloom) = chain(device, w, h);
        PostChain {
            down_first: make("fs_down_first", HDR, None),
            down: make("fs_down", HDR, None),
            up: make("fs_up", HDR, Some(add)),
            compose: make("fs_compose", out, None),
            fxaa: make("fs_fxaa", out, None),
            ldr: ldr_texture(device, out, w, h),
            layout,
            sampler,
            uniform,
            hdr,
            bloom,
            frame: 0,
        }
    }

    pub fn resize(&mut self, device: &wgpu::Device, w: u32, h: u32) {
        (self.hdr, self.bloom) = chain(device, w, h);
        self.ldr = ldr_texture(device, self.ldr.format(), w, h);
    }

    #[allow(clippy::too_many_arguments)]
    fn pass(&self, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder, pipeline: &wgpu::RenderPipeline, src: &wgpu::Texture, extra: &wgpu::Texture, target: &wgpu::TextureView, clear: bool) {
        let (a, b) = (src.create_view(&Default::default()), extra.create_view(&Default::default()));
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("post"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&a) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&b) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 3, resource: self.uniform.as_entire_binding() },
            ],
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("hearth post"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: if clear { wgpu::LoadOp::Clear(wgpu::Color::BLACK) } else { wgpu::LoadOp::Load }, store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            occlusion_query_set: None,
            timestamp_writes: None,
            multiview_mask: None,
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }

    /// From the high-range picture to the finished one in `out`.
    pub fn run(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, p: &Post, exposure: f32, out: &wgpu::TextureView) {
        self.frame = self.frame.wrapping_add(1);
        let bloom_on = p.bloom > 0.0 && !self.bloom.is_empty();
        let data = GpuPost {
            bloom: [p.bloom.max(0.0), p.bloom_threshold.max(0.0), 0.5, if bloom_on { 1.0 } else { 0.0 }],
            grade: [exposure.max(0.0), p.saturation.max(0.0), p.contrast.max(0.0), p.warmth],
            fx: [p.vignette.clamp(0.0, 1.0), p.grain.max(0.0), (self.frame % 1000) as f32, 0.0],
        };
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&data));
        if bloom_on {
            let views: Vec<wgpu::TextureView> = self.bloom.iter().map(|t| t.create_view(&Default::default())).collect();
            self.pass(device, encoder, &self.down_first, &self.hdr, &self.hdr, &views[0], true);
            for i in 1..self.bloom.len() {
                self.pass(device, encoder, &self.down, &self.bloom[i - 1], &self.bloom[i - 1], &views[i], true);
            }
            for i in (0..self.bloom.len() - 1).rev() {
                self.pass(device, encoder, &self.up, &self.bloom[i + 1], &self.bloom[i + 1], &views[i], false);
            }
        }
        let extra = if bloom_on { &self.bloom[0] } else { &self.hdr };
        if p.smooth_edges {
            let ldr = self.ldr.create_view(&Default::default());
            self.pass(device, encoder, &self.compose, &self.hdr, extra, &ldr, true);
            self.pass(device, encoder, &self.fxaa, &self.ldr, &self.ldr, out, true);
        } else {
            self.pass(device, encoder, &self.compose, &self.hdr, extra, out, true);
        }
    }
}
