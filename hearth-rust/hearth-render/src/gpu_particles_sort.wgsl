// Sorting particles on the graphics card, far to near, so see-through ones (smoke, steam, mist) blend in the right
// order: a counting sort into 1024 depth slices along the view (count each slice, add them up, then place each
// particle after the ones in farther slices). Three passes, each going through the particles once: cheap enough for
// tens of thousands. Within a slice (a few centimetres) the order doesn't show.

struct Particle { a: vec4<f32>, b: vec4<f32>, c: vec4<f32> };

struct SortView {
    eye_far: vec4<f32>,    // eye, farthest depth sorted
    fwd_near: vec4<f32>,   // the way the camera looks, nearest depth sorted
    count: vec4<u32>,      // particles, 0, 0, 0
};

const SLICES: u32 = 1024u;

@group(0) @binding(0) var<uniform> sv: SortView;
@group(0) @binding(1) var<storage, read> parts: array<Particle>;
@group(0) @binding(2) var<storage, read_write> counts: array<atomic<u32>>;
@group(0) @binding(3) var<storage, read_write> starts: array<atomic<u32>>;
@group(0) @binding(4) var<storage, read_write> sorted: array<Particle>;

fn slice_of(p: Particle) -> u32 {
    let d = dot(p.a.xyz - sv.eye_far.xyz, sv.fwd_near.xyz);
    let t = clamp((d - sv.fwd_near.w) / max(sv.eye_far.w - sv.fwd_near.w, 0.001), 0.0, 1.0);
    // Slice 0 is the farthest: drawn first.
    return min(u32((1.0 - t) * f32(SLICES)), SLICES - 1u);
}

@compute @workgroup_size(64)
fn count(@builtin(global_invocation_id) gid: vec3<u32>) {
    let i = gid.x;
    if (i >= sv.count.x) { return; }
    let p = parts[i];
    if (p.a.w >= p.b.w) { return; }
    atomicAdd(&counts[slice_of(p)], 1u);
}

@compute @workgroup_size(1)
fn add_up() {
    var sum = 0u;
    for (var s = 0u; s < SLICES; s = s + 1u) {
        let c = atomicLoad(&counts[s]);
        atomicStore(&starts[s], sum);
        sum = sum + c;
        // Ready for the next frame.
        atomicStore(&counts[s], 0u);
    }
}

@compute @workgroup_size(64)
fn place(@builtin(global_invocation_id) gid: vec3<u32>) {
    let i = gid.x;
    if (i >= sv.count.x) { return; }
    let p = parts[i];
    if (p.a.w >= p.b.w) { return; }
    let at = atomicAdd(&starts[slice_of(p)], 1u);
    sorted[at] = p;
}
