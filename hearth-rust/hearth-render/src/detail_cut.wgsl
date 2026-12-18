// Nanite-style detail picked on the graphics card (the GPU-driven half). One workgroup per piece: the first thread
// decides whether the piece is drawn from this camera (its own error looks small enough, or nothing finer is in
// memory, and its simpler version's doesn't, or that isn't in memory) and in view, and if so takes room in the
// index list; then every thread copies one of its triangles there. One indirect draw draws the list.

struct Cluster {
    lod: vec4<f32>,       // the ball its own error is judged from (model space)
    parent: vec4<f32>,    // the ball its simpler version's error is judged from
    bounds: vec4<f32>,    // holds its triangles
    error: f32,
    parent_error: f32,    // +infinity: nothing replaces it
    first: u32,           // its triangles in the page pool's index list
    count: u32,           // indices
    flags: u32,           // 1 in memory, 2 finer pieces in memory, 4 its group in memory, 8 has a simpler version, 16 made from finer pieces
    p0: u32,
    p1: u32,
    p2: u32,
};

struct Cut {
    model: mat4x4<f32>,
    planes: array<vec4<f32>, 6>,
    camera: vec4<f32>,    // the camera in the model's space, and pixels per unit one unit away
    info: vec4<f32>,      // most pixels an error may look, the model's biggest scale, cull to the planes (1) or not
    counts: vec4<u32>,    // pieces, workgroups per row, where this list starts in the index list
};

struct Args { index_count: atomic<u32>, instance_count: u32, first_index: u32, base_vertex: i32, first_instance: u32 };

@group(0) @binding(0) var<uniform> cut: Cut;
@group(0) @binding(1) var<storage, read> clusters: array<Cluster>;
@group(0) @binding(2) var<storage, read> pool_indices: array<u32>;
@group(0) @binding(3) var<storage, read_write> drawn: array<u32>;
@group(0) @binding(4) var<storage, read_write> args: Args;

var<workgroup> room: u32;
var<workgroup> keep: u32;

fn looks(error: f32, s: vec4<f32>) -> f32 {
    if (error > 3.0e38) { return 3.4e38; }
    let d = max(distance(s.xyz, cut.camera.xyz) - s.w, 0.001);
    return error / d * cut.camera.w;
}

@compute @workgroup_size(128)
fn main(@builtin(workgroup_id) wg: vec3<u32>, @builtin(local_invocation_index) li: u32) {
    let i = wg.x + wg.y * cut.counts.y;
    if (li == 0u) {
        keep = 0u;
        if (i < cut.counts.x) {
            let c = clusters[i];
            let resident = (c.flags & 1u) != 0u;
            let own_ok = (c.flags & 16u) == 0u || (c.flags & 2u) == 0u || looks(c.error, c.lod) <= cut.info.x;
            let parent_ok = (c.flags & 8u) != 0u && ((c.flags & 4u) == 0u || looks(c.parent_error, c.parent) <= cut.info.x);
            var visible = true;
            if (cut.info.z > 0.5) {
                let centre = (cut.model * vec4<f32>(c.bounds.xyz, 1.0)).xyz;
                let r = c.bounds.w * cut.info.y;
                for (var k = 0; k < 6; k = k + 1) {
                    let p = cut.planes[k];
                    if (dot(p.xyz, centre) + p.w < -r) { visible = false; }
                }
            }
            if (resident && own_ok && !parent_ok && visible) {
                keep = 1u;
                room = atomicAdd(&args.index_count, c.count);
            }
        }
    }
    let kept = workgroupUniformLoad(&keep);
    let to = workgroupUniformLoad(&room);
    if (kept == 1u) {
        let c = clusters[i];
        let at = li * 3u;
        if (at < c.count) {
            let o = cut.counts.z + to + at;
            drawn[o] = pool_indices[c.first + at];
            drawn[o + 1u] = pool_indices[c.first + at + 1u];
            drawn[o + 2u] = pool_indices[c.first + at + 2u];
        }
    }
}
