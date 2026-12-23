//! Ray tracing (only on graphics cards with ray tracing hardware; elsewhere the renderer uses shadow maps and
//! screen-space effects): each mesh's triangles go into a ray tracing structure when it's added, each frame the
//! scene's placements are rebuilt, and the sun's and the nearest lamps' shadows are traced through the real
//! triangles; so are reflections and bounced light (into the reflections pass's own pictures, which it uses where the
//! screen alone can't see what's reflected or what lights a surface).

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};

/// Red: the sun; green, blue, alpha: the nearest three lamps (1 lit, 0 shadowed).
pub const SHADOW: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// Lamps whose shadows are traced (the scene's first ones: the nearest to the camera).
pub const TRACED_LAMPS: usize = 3;

/// The ray tracing shader, for checking it without the hardware (a test parses it).
pub const SHADER: &str = include_str!("rt_shadows.wgsl");

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuView {
    inv_view_proj: [[f32; 4]; 4],
    to_sun: [f32; 4],
    /// Each traced lamp: where it is, and 1 when it's there.
    lamps: [[f32; 4]; TRACED_LAMPS],
    eye: [f32; 4],
    sun_light: [f32; 4],
    sun_way: [f32; 4],
    ambient: [f32; 4],
    /// x: reflections traced (1), y: bounced light's strength (0: not traced), z: how far bounced light reaches.
    params: [f32; 4],
}

/// What the reflections and bounced light rays need besides the shadows'.
pub(crate) struct TracedLight<'a> {
    pub eye: Vec3,
    /// The sun's colour times its strength.
    pub sun_light: Vec3,
    /// Toward the sun, if there is one.
    pub to_sun: Option<Vec3>,
    pub ambient: Vec3,
    pub reflections: bool,
    pub bounce: f32,
    pub bounce_reach: f32,
    /// Each placed thing's colour (rgb) and what it gives off (rgb), in the same order as the placements.
    pub looks: &'a [([f32; 3], [f32; 3])],
    /// Where the reflected light and the bounced light go (the reflections pass's pictures).
    pub reflected: &'a wgpu::TextureView,
    pub bounced: &'a wgpu::TextureView,
}

/// The pictures the traced reflections and bounced light are written to.
pub const LIGHT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

pub(crate) struct RayTracing {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
    light: wgpu::RenderPipeline,
    view: wgpu::Buffer,
}

/// A mesh's triangles, ready for rays.
pub(crate) struct MeshBlas {
    pub blas: wgpu::Blas,
}

impl RayTracing {
    /// Sets ray tracing up, or says why it can't be (a shader the card's driver rejects, say).
    pub fn new(device: &wgpu::Device) -> Result<RayTracing, String> {
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("hearth ray traced shadows"), source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
        let e = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT, ty, count: None };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ray tracing"),
            entries: &[
                e(0, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }),
                e(1, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }),
                e(2, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }),
                e(3, wgpu::BindingType::AccelerationStructure { vertex_return: false }),
                e(4, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None }),
            ],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("ray tracing"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("hearth ray traced shadows"),
            layout: Some(&pl),
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_full"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some("fs_rt_shadow"), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format: SHADOW, blend: None, write_mask: wgpu::ColorWrites::ALL })] }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let light = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("hearth ray traced light"),
            layout: Some(&pl),
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_full"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_rt_light"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: LIGHT, blend: None, write_mask: wgpu::ColorWrites::ALL }), Some(wgpu::ColorTargetState { format: LIGHT, blend: None, write_mask: wgpu::ColorWrites::ALL })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let view = device.create_buffer(&wgpu::BufferDescriptor { label: Some("ray tracing view"), size: std::mem::size_of::<GpuView>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        if let Some(err) = pollster::block_on(scope.pop()) {
            return Err(format!("ray tracing couldn't start on this graphics card, so normal shadows are used: {err}"));
        }
        Ok(RayTracing { layout, pipeline, light, view })
    }

    /// A mesh's triangles into a ray tracing structure (built straight away).
    pub fn add_mesh(device: &wgpu::Device, queue: &wgpu::Queue, vertices: &wgpu::Buffer, indices: &wgpu::Buffer, vertex_count: u32, index_count: u32, stride: u64) -> MeshBlas {
        let size = wgpu::BlasTriangleGeometrySizeDescriptor {
            vertex_format: wgpu::VertexFormat::Float32x3,
            vertex_count,
            index_format: Some(wgpu::IndexFormat::Uint32),
            index_count: Some(index_count),
            flags: wgpu::AccelerationStructureGeometryFlags::OPAQUE,
        };
        let blas = device.create_blas(
            &wgpu::CreateBlasDescriptor { label: Some("mesh rays"), flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE, update_mode: wgpu::AccelerationStructureUpdateMode::Build },
            wgpu::BlasGeometrySizeDescriptors::Triangles { descriptors: vec![size.clone()] },
        );
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("mesh rays") });
        encoder.build_acceleration_structures(
            std::iter::once(&wgpu::BlasBuildEntry {
                blas: &blas,
                geometry: wgpu::BlasGeometries::TriangleGeometries(vec![wgpu::BlasTriangleGeometry {
                    size: &size,
                    vertex_buffer: vertices,
                    first_vertex: 0,
                    vertex_stride: stride,
                    index_buffer: Some(indices),
                    first_index: Some(0),
                    transform_buffer: None,
                    transform_buffer_offset: None,
                }]),
            }),
            std::iter::empty(),
        );
        queue.submit(Some(encoder.finish()));
        MeshBlas { blas }
    }

    /// Traces the sun's and the nearest lamps' shadows for this frame into `out` (1 lit, 0 shadowed), and with
    /// `light`, reflections and bounced light into its pictures.
    #[allow(clippy::too_many_arguments)]
    /// (`placed`'s last: whether it casts a shadow. Shadow rays look for the first bit of a thing's mask, the rest for any.)
    pub fn sun_shadows(&self, device: &wgpu::Device, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, placed: &[(&wgpu::Blas, Mat4, bool)], depth: &wgpu::Texture, surface: &wgpu::Texture, view_proj: Mat4, to_sun: Option<Vec3>, lamps: &[Option<Vec3>], out: &wgpu::TextureView, light: Option<&TracedLight>) {
        let mut tlas = device.create_tlas(&wgpu::CreateTlasDescriptor {
            label: Some("scene rays"),
            max_instances: placed.len().max(1) as u32,
            flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE,
            update_mode: wgpu::AccelerationStructureUpdateMode::Build,
        });
        for (k, (blas, m, casts)) in placed.iter().enumerate() {
            // Rows of the 3 x 4 placement.
            let rows: [f32; 12] = m.transpose().to_cols_array()[..12].try_into().unwrap_or([0.0; 12]);
            // its number is its custom data: the shader looks its colour up with it
            tlas[k] = Some(wgpu::TlasInstance::new(blas, rows, k as u32, if *casts { 0xff } else { 0xfe }));
        }
        encoder.build_acceleration_structures(std::iter::empty(), std::iter::once(&tlas));
        let sun = to_sun.map(|d| d.normalize_or(Vec3::Z).extend(1.0)).unwrap_or(glam::Vec4::ZERO);
        let mut l = [[0.0f32; 4]; TRACED_LAMPS];
        // a lamp with its shadows off stays unmarked (its channel stays lit)
        for (k, p) in lamps.iter().take(TRACED_LAMPS).enumerate() {
            if let Some(p) = p {
                l[k] = [p.x, p.y, p.z, 1.0];
            }
        }
        let (eye, sun_light, sun_way, ambient, params) = match light {
            Some(t) => (
                t.eye.extend(1.0).to_array(),
                t.sun_light.extend(0.0).to_array(),
                t.to_sun.map(|d| d.normalize_or(Vec3::Z).extend(1.0)).unwrap_or(glam::Vec4::ZERO).to_array(),
                t.ambient.extend(0.0).to_array(),
                [if t.reflections { 1.0 } else { 0.0 }, t.bounce.max(0.0), t.bounce_reach, 0.0],
            ),
            None => ([0.0; 4], [0.0; 4], [0.0; 4], [0.0; 4], [0.0; 4]),
        };
        queue.write_buffer(&self.view, 0, bytemuck::bytes_of(&GpuView { inv_view_proj: view_proj.inverse().to_cols_array_2d(), to_sun: sun.to_array(), lamps: l, eye, sun_light, sun_way, ambient, params }));
        let looks: Vec<[f32; 4]> = match light {
            Some(t) => (0..placed.len()).flat_map(|k| {
                let (c, g) = t.looks.get(k).copied().unwrap_or(([0.5; 3], [0.0; 3]));
                [[c[0], c[1], c[2], 1.0], [g[0], g[1], g[2], 0.0]]
            }).collect(),
            None => vec![[0.0; 4]; 2],
        };
        let looks = wgpu::util::DeviceExt::create_buffer_init(device, &wgpu::util::BufferInitDescriptor { label: Some("ray tracing looks"), contents: bytemuck::cast_slice(if looks.is_empty() { &[[0.0f32; 4]; 2][..] } else { &looks[..] }), usage: wgpu::BufferUsages::STORAGE });
        let depth_view = depth.create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() });
        let surface_view = surface.create_view(&Default::default());
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ray tracing"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.view.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&depth_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&surface_view) },
                wgpu::BindGroupEntry { binding: 3, resource: tlas.as_binding() },
                wgpu::BindGroupEntry { binding: 4, resource: looks.as_entire_binding() },
            ],
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("hearth ray traced shadows"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: out, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::WHITE), store: wgpu::StoreOp::Store } })],
            depth_stencil_attachment: None,
            occlusion_query_set: None,
            timestamp_writes: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
        drop(pass);
        if let Some(t) = light.filter(|t| t.reflections || t.bounce > 0.0) {
            let clear = |view| Some(wgpu::RenderPassColorAttachment { view, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store } });
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("hearth ray traced light"),
                color_attachments: &[clear(t.reflected), clear(t.bounced)],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.light);
            pass.set_bind_group(0, &group, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}
