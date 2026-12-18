// The temporal upscaler (TSR-style; our own, built from public ideas: Karis, "High Quality Temporal Supersampling"
// (SIGGRAPH 2014) for the jittered history and its neighbourhood clamp; Salvi's variance clipping (GDC 2016); the
// filmic Catmull-Rom history fetch in five bilinear taps (Jimenez, "Filmic SMAA", SIGGRAPH 2016); and the idea of
// accumulating each low-resolution sample into the full-size history weighted by how close it lands to a full-size
// pixel, as public temporal-upscaler write-ups describe).
//
// The 3D picture is drawn smaller (50-67 % of the width and height) and a whole drawn pixel off each frame (post.rs
// `jitter`): over a few frames every full-size pixel gets landed on. This pass, at full size, takes this frame's
// samples near each full-size pixel, finds where that spot was last frame (the movement picture; the camera's own
// movement for the sky), and mixes them into the full-size history, which keeps in its alpha how many frames' worth
// it holds.

struct Post {
    bloom: vec4<f32>,
    grade: vec4<f32>,
    fx: vec4<f32>,
    lens: vec4<f32>,
    adapt: vec4<f32>,
    camera: vec4<f32>,
    inv_view_proj: mat4x4<f32>,
    prev_view_proj: mat4x4<f32>,
    taa: vec4<f32>,       // on, history usable, how much of this frame
    ink: vec4<f32>,
    ink_color: vec4<f32>,
    upscale: vec4<f32>,   // this frame's jitter (drawn pixels, x right, y down), on, sharpening
};

@group(0) @binding(0) var src: texture_2d<f32>;          // the small, jittered picture
@group(0) @binding(1) var depth_tex: texture_depth_2d;   // its depth
@group(0) @binding(2) var samp: sampler;
@group(0) @binding(3) var<uniform> post: Post;
@group(0) @binding(4) var history: texture_2d<f32>;      // full size; alpha: frames' worth held
@group(0) @binding(5) var velocity_tex: texture_2d<f32>; // small: how far each pixel moved (screen fractions)

struct Out { @builtin(position) clip: vec4<f32>, @location(0) uv: vec2<f32> };

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> Out {
    var o: Out;
    let xy = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
    o.clip = vec4<f32>(xy, 0.0, 1.0);
    o.uv = vec2<f32>(xy.x * 0.5 + 0.5, 0.5 - xy.y * 0.5);
    return o;
}

// The most frames' worth the history keeps (more: smoother and slower to follow change).
const MOST: f32 = 16.0;

fn squash(c: vec3<f32>) -> vec3<f32> {
    return c / (1.0 + max(c.r, max(c.g, c.b)));
}

fn unsquash(c: vec3<f32>) -> vec3<f32> {
    return c / max(1.0 - max(c.r, max(c.g, c.b)), 0.0001);
}

fn finite3(c: vec3<f32>) -> vec3<f32> {
    let ok = (c == c) & (abs(c) < vec3<f32>(1.0e20));
    return select(vec3<f32>(0.0), c, ok);
}

// The history at `uv`, sharp (Catmull-Rom in five bilinear taps) so it doesn't soften a little every frame.
fn history_at(uv: vec2<f32>) -> vec3<f32> {
    let size = vec2<f32>(textureDimensions(history));
    let pos = uv * size;
    let c = floor(pos - 0.5) + 0.5;
    let f = pos - c;
    let w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
    let w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    let w2 = f * (0.5 + f * (2.0 - 1.5 * f));
    let w3 = f * f * (-0.5 + 0.5 * f);
    let w12 = w1 + w2;
    let t12 = (c + w2 / w12) / size;
    let t0 = (c - 1.0) / size;
    let t3 = (c + 2.0) / size;
    var sum = textureSampleLevel(history, samp, vec2<f32>(t12.x, t0.y), 0.0).rgb * (w12.x * w0.y);
    sum += textureSampleLevel(history, samp, vec2<f32>(t0.x, t12.y), 0.0).rgb * (w0.x * w12.y);
    sum += textureSampleLevel(history, samp, t12, 0.0).rgb * (w12.x * w12.y);
    sum += textureSampleLevel(history, samp, vec2<f32>(t3.x, t12.y), 0.0).rgb * (w3.x * w12.y);
    sum += textureSampleLevel(history, samp, vec2<f32>(t12.x, t3.y), 0.0).rgb * (w12.x * w3.y);
    let total = w12.x * w0.y + w0.x * w12.y + w12.x * w12.y + w3.x * w12.y + w12.x * w3.y;
    return max(finite3(sum / total), vec3<f32>(0.0));
}

@fragment
fn fs_tsr(i: Out) -> @location(0) vec4<f32> {
    let in_i = vec2<i32>(textureDimensions(src));
    let in_size = vec2<f32>(in_i);
    let out_size = vec2<f32>(textureDimensions(history));
    let ratio = out_size / in_size;
    let jit = post.upscale.xy;
    // This full-size pixel's centre among the drawn pixels: drawn pixel m's centre (m + 0.5) saw the scene at
    // (m + 0.5 - jitter), so the spot under this pixel is at q in the drawn picture.
    let q = i.uv * in_size + jit;
    let near = vec2<i32>(floor(q));
    // This frame's samples round it: a soft reconstruction (a Gaussian about a drawn pixel wide), how sure each
    // full-size pixel can be of it (samples that land on it count most), the neighbourhood's spread for the clamp,
    // and the nearest thing's depth for where it was last frame.
    var sum = vec3<f32>(0.0);
    var weight = 0.0;
    var sure = 0.0;
    var m1 = vec3<f32>(0.0);
    var m2 = vec3<f32>(0.0);
    var lo = vec3<f32>(1.0e9);
    var hi = vec3<f32>(-1.0e9);
    var nearest_d = 1.0;
    var nearest_px = clamp(near, vec2<i32>(0), in_i - vec2<i32>(1));
    for (var dy = -1; dy <= 1; dy++) {
        for (var dx = -1; dx <= 1; dx++) {
            let m = clamp(near + vec2<i32>(dx, dy), vec2<i32>(0), in_i - vec2<i32>(1));
            let c = squash(finite3(textureLoad(src, m, 0).rgb));
            let off = vec2<f32>(near + vec2<i32>(dx, dy)) + vec2<f32>(0.5) - q;
            let w = exp(-1.5 * dot(off, off));
            sum += c * w;
            weight += w;
            let off_out = off * ratio;
            sure += exp(-2.29 * dot(off_out, off_out));
            m1 += c;
            m2 += c * c;
            lo = min(lo, c);
            hi = max(hi, c);
            let d = textureLoad(depth_tex, m, 0);
            if (d < nearest_d) {
                nearest_d = d;
                nearest_px = m;
            }
        }
    }
    let now = sum / max(weight, 1.0e-5);
    sure = clamp(sure, 0.05, 1.0);
    if (post.taa.y < 0.5) {
        return vec4<f32>(unsquash(now), sure);
    }
    // The history kept within this frame's colours round here (their spread, not their bare range: fine detail
    // flickers less), so what moved or appeared leaves no ghost.
    let mean = m1 / 9.0;
    let dev = sqrt(max(m2 / 9.0 - mean * mean, vec3<f32>(0.0)));
    lo = max(lo, mean - dev * 1.25);
    hi = min(hi, mean + dev * 1.25);
    lo = min(lo, now);
    hi = max(hi, now);
    // Where this spot was last frame: the nearest thing's own movement, or for the sky the camera's.
    var moved = vec2<f32>(0.0);
    if (nearest_d < 1.0) {
        moved = textureLoad(velocity_tex, nearest_px, 0).xy;
    } else {
        let ndc = vec2<f32>(i.uv.x * 2.0 - 1.0 + 2.0 * jit.x / in_size.x, 1.0 - i.uv.y * 2.0 - 2.0 * jit.y / in_size.y);
        let w = post.inv_view_proj * vec4<f32>(ndc, 0.999999, 1.0);
        let before = post.prev_view_proj * vec4<f32>(w.xyz / w.w, 1.0);
        if (before.w > 0.0) {
            let was = vec2<f32>(before.x / before.w * 0.5 + 0.5, 0.5 - before.y / before.w * 0.5);
            moved = i.uv - was;
        }
    }
    let was_uv = i.uv - moved;
    if (any(was_uv < vec2<f32>(0.0)) || any(was_uv > vec2<f32>(1.0))) {
        return vec4<f32>(unsquash(now), sure);
    }
    let old_raw = squash(history_at(was_uv));
    let old = clamp(old_raw, lo, hi);
    // How much the clamp had to pull the history in: that much of it is forgotten.
    let pulled = clamp(length(old_raw - old) / (length(hi - lo) + 0.02), 0.0, 1.0);
    var held = textureSampleLevel(history, samp, was_uv, 0.0).a * (1.0 - pulled);
    // Moving fast, the history is resampled every frame and softens: keep fewer frames.
    let speed = length(moved * out_size);
    held = min(held, mix(MOST, 4.0, clamp(speed / 12.0, 0.0, 1.0)));
    let total = min(held + sure, MOST);
    let k = clamp(sure / max(total, 1.0e-4), 1.0 / MOST, 1.0);
    return vec4<f32>(unsquash(mix(old, now, k)), total);
}
