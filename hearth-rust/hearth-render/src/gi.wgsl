// The light probe grid (gi.rs): each probe's six tiny views (+x, -x, +y, -y, +z, -z) averaged into the colour of the
// light reaching it from that way, blended with what it had (steadier when photographed again).

struct Jobs { count: vec4<u32>, slots: array<vec4<u32>, 8> };  // slots: the probe's slot, its first view

@group(0) @binding(0) var views: texture_2d_array<f32>;
@group(0) @binding(1) var<storage, read_write> probes: array<vec4<f32>>;
@group(0) @binding(2) var<uniform> jobs: Jobs;

var<workgroup> part: array<vec3<f32>, 64>;

@compute @workgroup_size(64)
fn reduce(@builtin(workgroup_id) wg: vec3<u32>, @builtin(local_invocation_index) li: u32) {
    let job = wg.x / 6u;
    let face = wg.x % 6u;
    if (job >= jobs.count.x) {
        return;
    }
    let size = textureDimensions(views).x;
    let layer = i32(jobs.slots[job].y + face);
    var sum = vec3<f32>(0.0);
    for (var k = li; k < size * size; k += 64u) {
        let c = textureLoad(views, vec2<i32>(i32(k % size), i32(k / size)), layer, 0).rgb;
        let ok = (c == c) & (abs(c) < vec3<f32>(1.0e6));
        sum += max(select(vec3<f32>(0.0), c, ok), vec3<f32>(0.0));
    }
    part[li] = sum;
    workgroupBarrier();
    if (li == 0u) {
        var total = vec3<f32>(0.0);
        for (var i = 0u; i < 64u; i++) {
            total += part[i];
        }
        let avg = total / f32(size * size);
        let at = jobs.slots[job].x * 6u + face;
        let old = probes[at];
        // the first time taken whole; after, half the new look (steadier, and light bounces build up gently)
        let k = select(1.0, 0.5, old.w > 0.5);
        probes[at] = vec4<f32>(mix(old.rgb, avg, k), 1.0);
    }
}
