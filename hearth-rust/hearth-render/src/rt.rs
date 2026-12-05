//! Ray tracing (only on graphics cards with ray tracing hardware; elsewhere the renderer uses shadow maps and
//! screen-space effects): each mesh's triangles go into a ray tracing structure when it's added, each frame the
//! scene's placements are rebuilt, and the sun's and the nearest lamps' shadows are traced through the real
//! triangles.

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
}

pub(crate) struct RayTracing {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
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
        let view = device.create_buffer(&wgpu::BufferDescriptor { label: Some("ray tracing view"), size: std::mem::size_of::<GpuView>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        if let Some(err) = pollster::block_on(scope.pop()) {
            return Err(format!("ray tracing couldn't start on this graphics card, so normal shadows are used: {err}"));
        }
        Ok(RayTracing { layout, pipeline, view })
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

    /// Traces the sun's and the nearest lamps' shadows for this frame into `out` (1 lit, 0 shadowed).
    #[allow(clippy::too_many_arguments)]
    pub fn sun_shadows(&self, device: &wgpu::Device, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, placed: &[(&wgpu::Blas, Mat4)], depth: &wgpu::Texture, surface: &wgpu::Texture, view_proj: Mat4, to_sun: Option<Vec3>, lamps: &[Option<Vec3>], out: &wgpu::TextureView) {
        let mut tlas = device.create_tlas(&wgpu::CreateTlasDescriptor {
            label: Some("scene rays"),
            max_instances: placed.len().max(1) as u32,
            flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE,
            update_mode: wgpu::AccelerationStructureUpdateMode::Build,
        });
        for (k, (blas, m)) in placed.iter().enumerate() {
            // Rows of the 3 x 4 placement.
            let rows: [f32; 12] = m.transpose().to_cols_array()[..12].try_into().unwrap_or([0.0; 12]);
            tlas[k] = Some(wgpu::TlasInstance::new(blas, rows, 0, 0xff));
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
        queue.write_buffer(&self.view, 0, bytemuck::bytes_of(&GpuView { inv_view_proj: view_proj.inverse().to_cols_array_2d(), to_sun: sun.to_array(), lamps: l }));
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
    }
}
