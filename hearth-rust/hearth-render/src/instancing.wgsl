// Many copies of one mesh (Iron Horizon's trees and grass by the million): each frame the graphics card keeps only
// the copies the camera can see (inside its view, nearer than the farthest wanted) and counts them for the draw.

struct Cull {
    planes: array<vec4<f32>, 6>,
    center_radius: vec4<f32>,   // the mesh's middle and how far it reaches (its own space)
    eye_max: vec4<f32>,         // the camera, the farthest drawn (0: no limit)
    near: vec4<f32>,            // the nearest drawn
    count: vec4<u32>,           // how many copies, how many indices the mesh has
};
struct Args { index_count: u32, instance_count: atomic<u32>, first_index: u32, base_vertex: i32, first_instance: u32 };

@group(0) @binding(0) var<uniform> c: Cull;
@group(0) @binding(1) var<storage, read> src: array<mat4x4<f32>>;
@group(0) @binding(2) var<storage, read_write> dst: array<mat4x4<f32>>;
@group(0) @binding(3) var<storage, read_write> args: Args;

@compute @workgroup_size(64)
fn cull(@builtin(global_invocation_id) gid: vec3<u32>) {
    let i = gid.x;
    if (i >= c.count.x) { return; }
    let m = src[i];
    let center = (m * vec4<f32>(c.center_radius.xyz, 1.0)).xyz;
    let scale = max(length(m[0].xyz), max(length(m[1].xyz), length(m[2].xyz)));
    let r = c.center_radius.w * scale;
    for (var k = 0; k < 6; k = k + 1) {
        let p = c.planes[k];
        if (dot(p.xyz, center) + p.w < -r) { return; }
    }
    // (a copy whose last corner is below zero is measured from its foot, so all of a building's parts change together)
    if (m[3].w < -0.5) {
        let far = distance(m[3].xyz, c.eye_max.xyz);
        if (c.eye_max.w > 0.0 && far >= c.eye_max.w || far < c.near.x) { return; }
        let at = atomicAdd(&args.instance_count, 1u);
        dst[at] = m;
        return;
    }
    let d = distance(center, c.eye_max.xyz);
    if (c.eye_max.w > 0.0 && d - r > c.eye_max.w) { return; }
    if (d < c.near.x) { return; }
    let slot = atomicAdd(&args.instance_count, 1u);
    dst[slot] = m;
}
