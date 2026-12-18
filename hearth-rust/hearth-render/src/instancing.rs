//! Many copies of one mesh (instancing.wgsl): Iron Horizon's trees, grass and rocks by the million. The copies'
//! places are put on the graphics card once (`Renderer::add_instances`), and each frame a compute pass keeps the ones
//! the camera can see and counts them, so the draw costs only what's on screen (an indirect draw).

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3, Vec4};

/// The most copies in one set (what one buffer on every card can hold: 128 MB); a million trees is one set, a
/// forest of tens of millions is several (by area, which culls well too).
pub const MAX_COPIES: usize = 2_000_000;

/// A set of copies' places (`Renderer::add_instances`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct InstancesId(pub(crate) u32);

/// A mesh drawn at every place in a set this frame (the ones in view).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Instanced {
    pub mesh: crate::MeshId,
    pub material: crate::Material,
    pub set: InstancesId,
    /// Copies further than this many metres away aren't drawn (0: all of them in view); a nearer, detailed mesh
    /// and a far, simple one can share a set with different distances.
    pub max_distance: f32,
    /// Copies nearer than this aren't drawn (the far, simple mesh of a pair starts where the detailed one stops).
    pub min_distance: f32,
    /// A crowd: the copies play a baked clip each (`crate::crowd::crowd_place`) or show a cell of an impostor
    /// picture (`crate::crowd::impostor_place`); None for trees, rocks and grass.
    pub crowd: Option<crate::CrowdDraw>,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct Cull {
    pub planes: [[f32; 4]; 6],
    pub center_radius: [f32; 4],
    pub eye_max: [f32; 4],
    pub near: [f32; 4],
    pub count: [u32; 4],
}

/// The six planes of what a camera sees (pointing in), from its view-projection (wgpu: depth 0 to 1).
pub fn frustum_planes(vp: Mat4) -> [Vec4; 6] {
    let r = |i: usize| vp.row(i);
    let raw = [r(3) + r(0), r(3) - r(0), r(3) + r(1), r(3) - r(1), r(2), r(3) - r(2)];
    raw.map(|p| {
        let l = p.truncate().length();
        if l > 0.0 { p / l } else { p }
    })
}

/// Whether a ball is (at least partly) inside the planes: what the compute pass does for each copy.
pub fn sphere_visible(planes: &[Vec4; 6], center: Vec3, radius: f32) -> bool {
    planes.iter().all(|p| p.truncate().dot(center) + p.w >= -radius)
}

pub(crate) struct Set {
    pub src: wgpu::Buffer,
    pub count: u32,
}

/// One mesh's culled copies of one set, made again when the set changes size.
pub(crate) struct Culled {
    pub dst: wgpu::Buffer,
    pub args: wgpu::Buffer,
    pub uniform: wgpu::Buffer,
    pub count: u32,
}

pub(crate) struct CullPass {
    pub layout: wgpu::BindGroupLayout,
    pub pipeline: wgpu::ComputePipeline,
}

impl CullPass {
    pub fn new(device: &wgpu::Device) -> CullPass {
        let e = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::COMPUTE, ty, count: None };
        let storage = |read_only| wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only }, has_dynamic_offset: false, min_binding_size: None };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("instances: cull"),
            entries: &[e(0, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }), e(1, storage(true)), e(2, storage(false)), e(3, storage(false))],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("hearth instances: cull"), source: wgpu::ShaderSource::Wgsl(include_str!("instancing.wgsl").into()) });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("instances: cull"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some("hearth instances: cull"), layout: Some(&pl), module: &shader, entry_point: Some("cull"), compilation_options: Default::default(), cache: None });
        CullPass { layout, pipeline }
    }
}

pub(crate) fn new_set(device: &wgpu::Device, places: &[Mat4]) -> Set {
    let data: Vec<[[f32; 4]; 4]> = if places.is_empty() { vec![Mat4::IDENTITY.to_cols_array_2d()] } else { places.iter().map(|m| m.to_cols_array_2d()).collect() };
    let src = wgpu::util::DeviceExt::create_buffer_init(device, &wgpu::util::BufferInitDescriptor { label: Some("instances"), contents: bytemuck::cast_slice(&data), usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST });
    Set { src, count: places.len() as u32 }
}

pub(crate) fn new_culled(device: &wgpu::Device, count: u32) -> Culled {
    let dst = device.create_buffer(&wgpu::BufferDescriptor { label: Some("instances in view"), size: count.max(1) as u64 * 64, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::VERTEX, mapped_at_creation: false });
    let args = device.create_buffer(&wgpu::BufferDescriptor { label: Some("instances: draw"), size: 20, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    let uniform = device.create_buffer(&wgpu::BufferDescriptor { label: Some("instances: cull"), size: std::mem::size_of::<Cull>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    Culled { dst, args, uniform, count }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_planes_keep_what_the_camera_sees() {
        let vp = crate::Camera { eye: Vec3::ZERO, target: Vec3::new(0.0, 1.0, 0.0), up: Vec3::Z, fov: 60.0, near: 0.1, far: 1000.0 }.view_proj(1.0);
        let p = frustum_planes(vp);
        assert!(sphere_visible(&p, Vec3::new(0.0, 50.0, 0.0), 1.0), "straight ahead");
        assert!(!sphere_visible(&p, Vec3::new(0.0, -50.0, 0.0), 1.0), "behind");
        assert!(!sphere_visible(&p, Vec3::new(200.0, 50.0, 0.0), 1.0), "far off to the side");
        assert!(sphere_visible(&p, Vec3::new(30.0, 50.0, 0.0), 5.0), "at the edge, partly in");
        assert!(!sphere_visible(&p, Vec3::new(0.0, 2000.0, 0.0), 1.0), "past the far plane");
    }
}
