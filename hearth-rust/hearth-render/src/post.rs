//! The finishing pass: bloom, exposure, tone mapping, colour grading, vignette and grain. The scene is drawn in high
//! range (brighter than white allowed) and this turns it into the picture. Before it, the lens (lens.wgsl): depth
//! of field and motion blur from the depth picture; and the eye getting used to dark and bright (exposure following
//! the picture's average brightness over time).

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};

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
    /// Smooth edges over time (TAA): each frame is drawn a fraction of a pixel off, and the frames are blended
    /// where the camera says they line up; shimmering edges and thin things settle. Best with the camera moving
    /// smoothly; things that move on their own are kept sharp by not blending past what's around them.
    pub temporal: bool,
    /// Reflections of what's on screen in shiny surfaces (0 = off, 1 = normal).
    pub reflections: f32,
    /// How far reflections look (metres).
    pub reflection_reach: f32,
    /// Light bouncing off what's near (global illumination): 0 = off, 1 = normal.
    pub bounce: f32,
    /// How far bounced light reaches (metres).
    pub bounce_reach: f32,
    /// Depth of field: what's this many metres away is sharp, nearer and further blurs (0 = off).
    pub focus_distance: f32,
    /// How far either side of the focus stays sharp (metres).
    pub focus_range: f32,
    /// The most blur, as a share of the picture's height (0.01 = 1 %).
    pub focus_blur: f32,
    /// Blur from the camera moving and turning (0 = off, 1 = like a film camera).
    pub motion_blur: f32,
    /// The eye getting used to dark and bright: exposure follows what's on screen.
    pub eye_adaptation: bool,
    /// How quickly it adjusts (1 = about a second).
    pub adapt_speed: f32,
    /// The furthest it turns exposure down and up (times).
    pub adapt_min: f32,
    pub adapt_max: f32,
    /// Ink lines like a drawn anime (0 = off): outlines where one thing stands in front of another and lines where a
    /// surface folds, this many pixels wide close up (within 10 ft), thinning with distance.
    pub ink: f32,
    /// The ink's colour (linear); lines take a little of the colour under them, as painted cels do.
    pub ink_color: [f32; 3],
    /// Flat anime colours: a gentle tone curve that keeps colours bright and clean instead of the film curve (ACES)
    /// that darkens and greys them.
    pub flat_tone: bool,
    /// Anime light: a wash of soft light from one corner of the picture, as a show's compositing adds (0 = off),
    /// and the way it comes from (degrees round the picture, 0 the top left, 90 the top right).
    pub light_wash: f32,
    pub light_wash_from: f32,
    /// The temporal upscaler (TSR-style): the 3D picture is drawn smaller and rebuilt to full size over several
    /// frames from the jittered frames before it and how each pixel moved. Off draws at full size.
    pub upscale: Upscale,
    /// How much the upscaled picture is sharpened (0 = none, 1 = strong); only with `upscale` on.
    pub upscale_sharpen: f32,
}

/// The temporal upscaler's quality: how much smaller the 3D picture is drawn before it's rebuilt to full size.
/// Off on a picture that already runs well; Quality for most cards; Performance for the i3/Intel laptop and
/// handhelds (a quarter of the pixels to light, a little softer).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Upscale {
    #[default]
    Off,
    /// 67 % of the width and height (about 45 % of the pixels).
    Quality,
    /// 58 % (about a third of the pixels).
    Balanced,
    /// 50 % (a quarter of the pixels).
    Performance,
}

impl Upscale {
    pub const ALL: [Upscale; 4] = [Upscale::Off, Upscale::Quality, Upscale::Balanced, Upscale::Performance];

    /// The share of the width and height the 3D picture is drawn at.
    pub fn scale(self) -> f32 {
        match self {
            Upscale::Off => 1.0,
            Upscale::Quality => 0.67,
            Upscale::Balanced => 0.58,
            Upscale::Performance => 0.5,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Upscale::Off => "Off",
            Upscale::Quality => "Quality",
            Upscale::Balanced => "Balanced",
            Upscale::Performance => "Performance",
        }
    }

    /// The size the 3D picture is drawn at for a picture of `width` by `height` (never smaller than 1).
    pub fn render_size(self, width: u32, height: u32) -> (u32, u32) {
        let k = self.scale();
        (((width as f32 * k).round() as u32).clamp(1, width.max(1)), ((height as f32 * k).round() as u32).clamp(1, height.max(1)))
    }

    /// How many different sub-pixel offsets it cycles through: enough that every full-size pixel is landed on
    /// (more for a smaller picture: about 8 per drawn pixel's worth of full-size ones).
    pub fn jitter_phases(self) -> u32 {
        let k = self.scale();
        ((8.0 / (k * k)).round() as u32).clamp(8, 32)
    }
}

impl Default for Post {
    fn default() -> Post {
        Post { bloom: 0.06, bloom_threshold: 1.0, saturation: 1.0, contrast: 1.0, warmth: 0.0, vignette: 0.0, grain: 0.0, ao: 1.0, ao_radius: 0.5, smooth_edges: true, temporal: false, reflections: 1.0, reflection_reach: 40.0, bounce: 1.0, bounce_reach: 3.0, focus_distance: 0.0, focus_range: 2.0, focus_blur: 0.01, motion_blur: 0.0, eye_adaptation: false, adapt_speed: 1.0, adapt_min: 0.25, adapt_max: 4.0, ink: 0.0, ink_color: [0.05, 0.03, 0.06], flat_tone: false, light_wash: 0.0, light_wash_from: 0.0, upscale: Upscale::Off, upscale_sharpen: 0.25 }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuPost {
    bloom: [f32; 4],
    grade: [f32; 4],
    fx: [f32; 4],
    lens: [f32; 4],
    adapt: [f32; 4],
    camera: [f32; 4],
    inv_view_proj: [[f32; 4]; 4],
    prev_view_proj: [[f32; 4]; 4],
    /// TAA: on, the frame's history usable (0 after a resize or when it was off), how much of this frame (0..1).
    taa: [f32; 4],
    /// Ink: width (pixels), flat tone on; its colour.
    ink: [f32; 4],
    ink_color: [f32; 4],
    /// The upscaler (only tsr.wgsl reads it; the other passes' structs stop before it): this frame's sub-pixel
    /// offset (drawn pixels, x right and y down), on, sharpening.
    upscale: [f32; 4],
}

/// The sub-pixel offsets TAA draws each frame at (Halton 2 and 3, -0.5..0.5 of a pixel), eight then round again.
pub fn halton_jitter(frame: u32) -> (f32, f32) {
    let h = |mut i: u32, b: u32| {
        let (mut f, mut r) = (1.0f32, 0.0f32);
        while i > 0 {
            f /= b as f32;
            r += f * (i % b) as f32;
            i /= b;
        }
        r
    };
    let i = frame % 8 + 1;
    (h(i, 2) - 0.5, h(i, 3) - 0.5)
}

/// The same over a longer cycle of `phases` offsets (the upscaler: a smaller picture needs more of them).
pub fn halton_jitter_n(frame: u32, phases: u32) -> (f32, f32) {
    let h = |mut i: u32, b: u32| {
        let (mut f, mut r) = (1.0f32, 0.0f32);
        while i > 0 {
            f /= b as f32;
            r += f * (i % b) as f32;
            i /= b;
        }
        r
    };
    let i = frame % phases.max(1) + 1;
    (h(i, 2) - 0.5, h(i, 3) - 0.5)
}

/// Where the camera is this frame (for the lens) and the game's clock (for the eye's adjusting).
#[derive(Clone, Copy, Debug)]
pub(crate) struct LensView {
    /// What the scene was drawn with (TAA's sub-pixel offset in it).
    pub view_proj: Mat4,
    /// The same without the offset (what the next frame lines up against).
    pub plain_view_proj: Mat4,
    pub eye: Vec3,
    pub time: f32,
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
    lens_layout: wgpu::BindGroupLayout,
    lens: wgpu::RenderPipeline,
    lum: wgpu::RenderPipeline,
    /// The lens's result, copied back over `hdr`.
    hdr2: wgpu::Texture,
    /// The eye's adjusted brightness (log), one pixel, two to swap between.
    lum_tex: [wgpu::Texture; 2],
    lum_now: usize,
    adapted: bool,
    prev_view_proj: Option<Mat4>,
    last_time: Option<f32>,
    taa_layout: wgpu::BindGroupLayout,
    taa: wgpu::RenderPipeline,
    /// The blended picture so far (TAA, or the upscaler's at full size), and whether it can be used this frame.
    history: wgpu::Texture,
    history_ok: bool,
    /// What the history was made by (0 TAA, 1 the upscaler): switching starts it again.
    history_kind: u8,
    /// The temporal upscaler: its pipeline and bindings, and its full-size result (made when first used).
    tsr_layout: wgpu::BindGroupLayout,
    tsr: wgpu::RenderPipeline,
    upscaled: Option<wgpu::Texture>,
    /// The finished picture's size (the 3D picture, `hdr`, is smaller with the upscaler on).
    out_size: [u32; 2],
}

fn texture(device: &wgpu::Device, label: &str, w: u32, h: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: HDR,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST,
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

/// The glow's smaller and smaller copies of the finished picture (full size: after the upscaler).
fn bloom_chain(device: &wgpu::Device, w: u32, h: u32) -> Vec<wgpu::Texture> {
    let levels = ((w.min(h).max(1) as f32).log2().floor() as i32 - 3).clamp(1, 6) as u32;
    (0..levels).map(|i| texture(device, "hearth bloom", w >> (i + 1), h >> (i + 1))).collect()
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
                entry(4, tex),
            ],
        });
        let lens_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("lens"),
            entries: &[
                entry(0, tex),
                entry(1, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }),
                entry(2, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
                entry(3, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }),
                entry(4, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }),
                entry(5, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }),
            ],
        });
        let lens_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("hearth lens"), source: wgpu::ShaderSource::Wgsl(include_str!("lens.wgsl").into()) });
        let lens_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("lens"), bind_group_layouts: &[Some(&lens_layout)], immediate_size: 0 });
        let lens = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("fs_lens"),
            layout: Some(&lens_pl),
            vertex: wgpu::VertexState { module: &lens_shader, entry_point: Some("vs_full"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(wgpu::FragmentState { module: &lens_shader, entry_point: Some("fs_lens"), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format: HDR, blend: None, write_mask: wgpu::ColorWrites::ALL })] }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let taa_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("taa"),
            entries: &[
                entry(0, tex),
                entry(1, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }),
                entry(2, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
                entry(3, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }),
                entry(4, tex),
            ],
        });
        let taa_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("hearth taa"), source: wgpu::ShaderSource::Wgsl(include_str!("taa.wgsl").into()) });
        let taa_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("taa"), bind_group_layouts: &[Some(&taa_layout)], immediate_size: 0 });
        let taa = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("fs_taa"),
            layout: Some(&taa_pl),
            vertex: wgpu::VertexState { module: &taa_shader, entry_point: Some("vs_full"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(wgpu::FragmentState { module: &taa_shader, entry_point: Some("fs_taa"), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format: HDR, blend: None, write_mask: wgpu::ColorWrites::ALL })] }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let tsr_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("tsr"),
            entries: &[
                entry(0, tex),
                entry(1, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }),
                entry(2, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
                entry(3, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }),
                entry(4, tex),
                entry(5, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }),
            ],
        });
        let tsr_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("hearth tsr"), source: wgpu::ShaderSource::Wgsl(include_str!("tsr.wgsl").into()) });
        let tsr_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("tsr"), bind_group_layouts: &[Some(&tsr_layout)], immediate_size: 0 });
        let tsr = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("fs_tsr"),
            layout: Some(&tsr_pl),
            vertex: wgpu::VertexState { module: &tsr_shader, entry_point: Some("vs_full"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(wgpu::FragmentState { module: &tsr_shader, entry_point: Some("fs_tsr"), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format: HDR, blend: None, write_mask: wgpu::ColorWrites::ALL })] }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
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
        let (hdr, bloom) = (texture(device, "hearth hdr", w, h), bloom_chain(device, w, h));
        PostChain {
            history_kind: 0,
            tsr_layout,
            tsr,
            upscaled: None,
            out_size: [w.max(1), h.max(1)],
            down_first: make("fs_down_first", HDR, None),
            down: make("fs_down", HDR, None),
            up: make("fs_up", HDR, Some(add)),
            compose: make("fs_compose", out, None),
            fxaa: make("fs_fxaa", out, None),
            lum: make("fs_lum", HDR, None),
            ldr: ldr_texture(device, out, w, h),
            lens_layout,
            lens,
            hdr2: texture(device, "hearth lens", w, h),
            lum_tex: [texture(device, "hearth eye", 1, 1), texture(device, "hearth eye", 1, 1)],
            lum_now: 0,
            adapted: false,
            prev_view_proj: None,
            last_time: None,
            taa_layout,
            taa,
            history: texture(device, "hearth taa history", w, h),
            history_ok: false,
            layout,
            sampler,
            uniform,
            hdr,
            bloom,
            frame: 0,
        }
    }

    /// New sizes: the 3D picture's (`w` by `h`) and the finished picture's (`out_w` by `out_h`; bigger with the
    /// upscaler on, else the same).
    pub fn resize(&mut self, device: &wgpu::Device, w: u32, h: u32, out_w: u32, out_h: u32) {
        self.hdr = texture(device, "hearth hdr", w, h);
        self.hdr2 = texture(device, "hearth lens", w, h);
        self.bloom = bloom_chain(device, out_w, out_h);
        self.ldr = ldr_texture(device, self.ldr.format(), out_w, out_h);
        self.history = texture(device, "hearth taa history", out_w, out_h);
        self.history_ok = false;
        self.upscaled = None;
        self.out_size = [out_w.max(1), out_h.max(1)];
    }

    /// Whether the upscaler rebuilds the picture this frame (it's on and the 3D picture is smaller).
    pub fn upscaling(&self, p: &Post) -> bool {
        p.upscale != Upscale::Off && [self.hdr.width(), self.hdr.height()] != self.out_size
    }

    /// This frame's sub-pixel offset for drawing the scene (TAA), as a matrix put in front of the camera's; the same
    /// all frame, the next one at the next `run`. Nothing when TAA is off.
    pub fn jitter(&self, p: &Post, w: u32, h: u32) -> Mat4 {
        if w == 0 || h == 0 {
            return Mat4::IDENTITY;
        }
        if self.upscaling(p) {
            // The upscaler: a whole drawn pixel's worth over a longer cycle, so the full-size pixels in between
            // are all landed on in turn.
            let (jx, jy) = halton_jitter_n(self.frame.wrapping_add(1), p.upscale.jitter_phases());
            return Mat4::from_translation(Vec3::new(2.0 * jx / w as f32, 2.0 * jy / h as f32, 0.0));
        }
        if !p.temporal {
            return Mat4::IDENTITY;
        }
        // half the textbook offset: enough to smooth edges and shading samples, small enough not to wobble
        let (jx, jy) = halton_jitter(self.frame.wrapping_add(1));
        Mat4::from_translation(Vec3::new(jx / w as f32, jy / h as f32, 0.0))
    }

    #[allow(clippy::too_many_arguments)]
    fn pass(&self, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder, pipeline: &wgpu::RenderPipeline, src: &wgpu::Texture, extra: &wgpu::Texture, target: &wgpu::TextureView, clear: bool) {
        let (a, b) = (src.create_view(&Default::default()), extra.create_view(&Default::default()));
        let eye = self.lum_tex[self.lum_now].create_view(&Default::default());
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("post"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&a) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&b) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 3, resource: self.uniform.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&eye) },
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

    /// From the high-range picture to the finished one in `out` (`depth`: the scene's depth picture, for the lens).
    #[allow(clippy::too_many_arguments)]
    pub fn run(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, p: &Post, exposure: f32, out: &wgpu::TextureView, depth: &wgpu::Texture, velocity: &wgpu::TextureView, surface: &wgpu::TextureView, view: LensView) {
        self.frame = self.frame.wrapping_add(1);
        let upscaling = self.upscaling(p);
        let kind = u8::from(upscaling);
        if kind != self.history_kind {
            self.history_ok = false;
            self.history_kind = kind;
        }
        let bloom_on = p.bloom > 0.0 && !self.bloom.is_empty();
        let prev = self.prev_view_proj.unwrap_or(view.plain_view_proj);
        self.prev_view_proj = Some(view.plain_view_proj);
        let dt = self.last_time.map(|t| (view.time - t).clamp(0.0, 0.5)).unwrap_or(0.0);
        self.last_time = Some(view.time);
        // The first frame the eye adjusts at once; then over time.
        let k = if self.adapted { 1.0 - (-dt * p.adapt_speed.max(0.0) * 3.0).exp() } else { 1.0 };
        let h = self.hdr.height() as f32;
        let data = GpuPost {
            bloom: [p.bloom.max(0.0), p.bloom_threshold.max(0.0), 0.5, if bloom_on { 1.0 } else { 0.0 }],
            grade: [exposure.max(0.0), p.saturation.max(0.0), p.contrast.max(0.0), p.warmth],
            fx: [p.vignette.clamp(0.0, 1.0), p.grain.max(0.0), (self.frame % 1000) as f32, 0.0],
            lens: [p.focus_distance.max(0.0), p.focus_range.max(0.0), (p.focus_blur.clamp(0.0, 0.05) * h).min(32.0), p.motion_blur.clamp(0.0, 2.0)],
            adapt: [if p.eye_adaptation { 1.0 } else { 0.0 }, k, p.adapt_min.max(0.01), p.adapt_max.max(p.adapt_min.max(0.01))],
            camera: [view.eye.x, view.eye.y, view.eye.z, 1.0],
            inv_view_proj: view.view_proj.inverse().to_cols_array_2d(),
            prev_view_proj: prev.to_cols_array_2d(),
            taa: [if p.temporal || upscaling { 1.0 } else { 0.0 }, if (p.temporal || upscaling) && self.history_ok { 1.0 } else { 0.0 }, 0.1, 0.0],
            ink: [p.ink.clamp(0.0, 8.0), if p.flat_tone { 1.0 } else { 0.0 }, p.light_wash.clamp(0.0, 2.0), p.light_wash_from.to_radians()],
            ink_color: [p.ink_color[0], p.ink_color[1], p.ink_color[2], 1.0],
            upscale: {
                let (jx, jy) = halton_jitter_n(self.frame, p.upscale.jitter_phases());
                // the projection moved +jx, +jy (clip space, y up): on the picture that's +jx, -jy pixels
                [jx, -jy, if upscaling { 1.0 } else { 0.0 }, p.upscale_sharpen.clamp(0.0, 1.0)]
            },
        };
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&data));
        if upscaling {
            // The upscaler: the lens first, on the small picture (depth of field and motion blur match its depth
            // and movement pictures), then the full-size picture rebuilt from it and the frames before.
            if p.focus_distance > 0.0 || p.motion_blur > 0.0 || p.ink > 0.0 {
                self.lens_pass(device, encoder, depth, velocity, surface);
            }
            let [ow, oh] = self.out_size;
            if self.upscaled.as_ref().is_none_or(|t| t.width() != ow || t.height() != oh) {
                self.upscaled = Some(texture(device, "hearth upscaled", ow, oh));
            }
            let up = self.upscaled.as_ref().expect("made above");
            let (src, d, hist) = (self.hdr.create_view(&Default::default()), depth.create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() }), self.history.create_view(&Default::default()));
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("tsr"),
                layout: &self.tsr_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&src) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&d) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                    wgpu::BindGroupEntry { binding: 3, resource: self.uniform.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&hist) },
                    wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(velocity) },
                ],
            });
            let target = up.create_view(&Default::default());
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("hearth tsr"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &target, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })],
                    depth_stencil_attachment: None,
                    occlusion_query_set: None,
                    timestamp_writes: None,
                    multiview_mask: None,
                });
                pass.set_pipeline(&self.tsr);
                pass.set_bind_group(0, &group, &[]);
                pass.draw(0..3, 0..1);
            }
            encoder.copy_texture_to_texture(up.as_image_copy(), self.history.as_image_copy(), self.history.size());
            self.history_ok = true;
        }
        // TAA first: this frame blended with the ones before, where they line up, into hdr2; kept as the history and
        // copied back over the picture.
        else if p.temporal {
            let (src, d, hist) = (self.hdr.create_view(&Default::default()), depth.create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() }), self.history.create_view(&Default::default()));
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("taa"),
                layout: &self.taa_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&src) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&d) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                    wgpu::BindGroupEntry { binding: 3, resource: self.uniform.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&hist) },
                ],
            });
            let target = self.hdr2.create_view(&Default::default());
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("hearth taa"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &target, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })],
                    depth_stencil_attachment: None,
                    occlusion_query_set: None,
                    timestamp_writes: None,
                    multiview_mask: None,
                });
                pass.set_pipeline(&self.taa);
                pass.set_bind_group(0, &group, &[]);
                pass.draw(0..3, 0..1);
            }
            encoder.copy_texture_to_texture(self.hdr2.as_image_copy(), self.history.as_image_copy(), self.history.size());
            encoder.copy_texture_to_texture(self.hdr2.as_image_copy(), self.hdr.as_image_copy(), self.hdr.size());
            self.history_ok = true;
        } else {
            self.history_ok = false;
        }
        // The lens: depth of field and motion blur, into hdr2 and back over the picture.
        if !upscaling && (p.focus_distance > 0.0 || p.motion_blur > 0.0 || p.ink > 0.0) {
            self.lens_pass(device, encoder, depth, velocity, surface);
        }
        // What the rest works from: the upscaled picture, or the 3D picture as drawn.
        let finished = if upscaling { self.upscaled.clone().expect("made above") } else { self.hdr.clone() };
        let finished = &finished;
        // The eye: this frame's average brightness, mixed into what it had got used to.
        if p.eye_adaptation {
            let next = 1 - self.lum_now;
            let target = self.lum_tex[next].create_view(&Default::default());
            self.pass(device, encoder, &self.lum, finished, finished, &target, true);
            self.lum_now = next;
            self.adapted = true;
        } else {
            self.adapted = false;
        }
        if bloom_on {
            let views: Vec<wgpu::TextureView> = self.bloom.iter().map(|t| t.create_view(&Default::default())).collect();
            self.pass(device, encoder, &self.down_first, finished, finished, &views[0], true);
            for (i, view) in views.iter().enumerate().skip(1) {
                self.pass(device, encoder, &self.down, &self.bloom[i - 1], &self.bloom[i - 1], view, true);
            }
            for i in (0..self.bloom.len() - 1).rev() {
                self.pass(device, encoder, &self.up, &self.bloom[i + 1], &self.bloom[i + 1], &views[i], false);
            }
        }
        let extra = if bloom_on { &self.bloom[0] } else { finished };
        if p.smooth_edges {
            let ldr = self.ldr.create_view(&Default::default());
            self.pass(device, encoder, &self.compose, finished, extra, &ldr, true);
            self.pass(device, encoder, &self.fxaa, &self.ldr, &self.ldr, out, true);
        } else {
            self.pass(device, encoder, &self.compose, finished, extra, out, true);
        }
    }

    /// The lens (depth of field, motion blur, ink lines) on the 3D picture, into hdr2 and back over it.
    fn lens_pass(&self, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder, depth: &wgpu::Texture, velocity: &wgpu::TextureView, surface: &wgpu::TextureView) {
        let (src, d) = (self.hdr.create_view(&Default::default()), depth.create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() }));
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("lens"),
            layout: &self.lens_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&src) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&d) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 3, resource: self.uniform.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(velocity) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(surface) },
            ],
        });
        let target = self.hdr2.create_view(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("hearth lens"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &target, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.lens);
            pass.set_bind_group(0, &group, &[]);
            pass.draw(0..3, 0..1);
        }
        encoder.copy_texture_to_texture(self.hdr2.as_image_copy(), self.hdr.as_image_copy(), self.hdr.size());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upscale_sizes_follow_the_quality() {
        assert_eq!(Upscale::Off.render_size(1920, 1080), (1920, 1080));
        assert_eq!(Upscale::Quality.render_size(1920, 1080), (1286, 724));
        assert_eq!(Upscale::Balanced.render_size(1920, 1080), (1114, 626));
        assert_eq!(Upscale::Performance.render_size(1920, 1080), (960, 540));
        // never nothing, never bigger
        assert_eq!(Upscale::Performance.render_size(1, 1), (1, 1));
        for u in Upscale::ALL {
            let (w, h) = u.render_size(1280, 800);
            assert!(w <= 1280 && h <= 800 && w > 0 && h > 0, "{}", u.name());
        }
        // smaller pictures need more offsets to land on every full-size pixel
        assert!(Upscale::Performance.jitter_phases() > Upscale::Quality.jitter_phases());
        assert!(Upscale::ALL.iter().all(|u| (8..=32).contains(&u.jitter_phases())));
    }

    #[test]
    fn the_long_jitter_cycle_covers_the_pixel() {
        let n = Upscale::Performance.jitter_phases();
        let offs: Vec<(f32, f32)> = (0..n).map(|f| halton_jitter_n(f, n)).collect();
        assert!(offs.iter().all(|(x, y)| x.abs() <= 0.5 && y.abs() <= 0.5));
        // every quarter of the pixel is visited (a half-size picture's four full-size pixels)
        for (sx, sy) in [(-1.0f32, -1.0f32), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)] {
            assert!(offs.iter().any(|(x, y)| x * sx > 0.0 && y * sy > 0.0), "quarter {sx},{sy} never visited");
        }
        assert_eq!(halton_jitter_n(3, 8), halton_jitter(3), "the short cycle is TAA's");
    }

    #[test]
    fn the_upscaler_settings_load_from_older_files() {
        // a game's saved look from before the upscaler: it stays off
        let p: Post = serde_json::from_str(r#"{"bloom": 0.1}"#).unwrap();
        assert_eq!(p.upscale, Upscale::Off);
        let p: Post = serde_json::from_str(r#"{"upscale": "Performance"}"#).unwrap();
        assert_eq!(p.upscale, Upscale::Performance);
    }

    #[test]
    fn the_upscaler_shaders_are_valid_wgsl() {
        for (name, src) in [("tsr", include_str!("tsr.wgsl")), ("post", include_str!("post.wgsl"))] {
            let m = naga::front::wgsl::parse_str(src).unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(src)));
            naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&m).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        }
        assert_eq!(std::mem::size_of::<GpuPost>() % 16, 0);
    }
}
