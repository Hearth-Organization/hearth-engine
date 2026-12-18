// TAA: each frame is drawn a fraction of a pixel off (post.rs `jitter`); this blends it with the frames before,
// found where the camera says the same spot was last frame (from the depth picture). What the history holds is kept
// within this frame's own colours around the pixel, so things that moved or appeared don't leave ghosts.

struct Post {
    bloom: vec4<f32>,
    grade: vec4<f32>,
    fx: vec4<f32>,
    lens: vec4<f32>,
    adapt: vec4<f32>,
    camera: vec4<f32>,
    inv_view_proj: mat4x4<f32>,
    prev_view_proj: mat4x4<f32>,
    taa: vec4<f32>,     // on, history usable, how much of this frame
    ink: vec4<f32>,
    ink_color: vec4<f32>,
};

@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var depth_tex: texture_depth_2d;
@group(0) @binding(2) var samp: sampler;
@group(0) @binding(3) var<uniform> post: Post;
@group(0) @binding(4) var history: texture_2d<f32>;

struct Out { @builtin(position) clip: vec4<f32>, @location(0) uv: vec2<f32> };

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> Out {
    var o: Out;
    let xy = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
    o.clip = vec4<f32>(xy, 0.0, 1.0);
    o.uv = vec2<f32>(xy.x * 0.5 + 0.5, 0.5 - xy.y * 0.5);
    return o;
}

// Blending in a squashed range keeps bright highlights from eating their edges.
fn squash(c: vec3<f32>) -> vec3<f32> {
    return c / (1.0 + max(c.r, max(c.g, c.b)));
}

fn unsquash(c: vec3<f32>) -> vec3<f32> {
    return c / max(1.0 - max(c.r, max(c.g, c.b)), 0.0001);
}

@fragment
fn fs_taa(i: Out) -> @location(0) vec4<f32> {
    let size = vec2<i32>(textureDimensions(src));
    let px = vec2<i32>(i.clip.xy);
    let cur = squash(finite3(textureLoad(src, px, 0).rgb));
    if (post.taa.y < 0.5) {
        return vec4<f32>(unsquash(cur), 1.0);
    }
    // This frame's colours around the pixel: the history may not stray far outside them. Their spread (mean and
    // deviation, "variance clipping"), not their bare min and max: on fine detail (snow, twigs) the min and max of a
    // jittered frame jump about, snapping the history to this frame's jitter, and the whole picture shook.
    var m1 = vec3<f32>(0.0);
    var m2 = vec3<f32>(0.0);
    var lo = cur;
    var hi = cur;
    for (var dy = -1; dy <= 1; dy++) {
        for (var dx = -1; dx <= 1; dx++) {
            let c = squash(finite3(textureLoad(src, clamp(px + vec2<i32>(dx, dy), vec2<i32>(0), size - vec2<i32>(1)), 0).rgb));
            m1 += c;
            m2 += c * c;
            lo = min(lo, c);
            hi = max(hi, c);
        }
    }
    let mean = m1 / 9.0;
    let dev = sqrt(max(m2 / 9.0 - mean * mean, vec3<f32>(0.0)));
    lo = max(lo, mean - dev * 1.25);
    hi = min(hi, mean + dev * 1.25);
    lo = min(lo, cur);
    hi = max(hi, cur);
    // Where this spot was on screen last frame.
    let d = textureLoad(depth_tex, px, 0);
    let w = post.inv_view_proj * vec4<f32>(i.uv.x * 2.0 - 1.0, 1.0 - i.uv.y * 2.0, min(d, 0.999999), 1.0);
    let before = post.prev_view_proj * vec4<f32>(w.xyz / w.w, 1.0);
    if (before.w <= 0.0) {
        return vec4<f32>(unsquash(cur), 1.0);
    }
    let ndc = before.xy / before.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0))) {
        return vec4<f32>(unsquash(cur), 1.0);
    }
    let old = clamp(squash(finite3(textureSampleLevel(history, samp, uv, 0.0).rgb)), lo, hi);
    return vec4<f32>(unsquash(mix(old, cur, clamp(post.taa.z, 0.02, 1.0))), 1.0);
}

// No NaN or infinity carried into the history (it would stay on screen).
fn finite3(c: vec3<f32>) -> vec3<f32> {
    let ok = (c == c) & (abs(c) < vec3<f32>(1.0e20));
    return select(vec3<f32>(0.0), c, ok);
}
