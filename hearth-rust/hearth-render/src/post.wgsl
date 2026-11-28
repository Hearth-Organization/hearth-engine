// Hearth's finishing pass: bloom (bright things glow), then exposure, ACES tone mapping, colour grading
// (saturation, contrast, warmth), vignette and film grain.

struct Post {
    bloom: vec4<f32>,   // strength, threshold, softness, on
    grade: vec4<f32>,   // exposure, saturation, contrast, warmth
    fx: vec4<f32>,      // vignette, grain, time
};

@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var extra: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;
@group(0) @binding(3) var<uniform> post: Post;

struct Out { @builtin(position) clip: vec4<f32>, @location(0) uv: vec2<f32> };

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> Out {
    var o: Out;
    let xy = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
    o.clip = vec4<f32>(xy, 0.0, 1.0);
    o.uv = vec2<f32>(xy.x * 0.5 + 0.5, 0.5 - xy.y * 0.5);
    return o;
}

// Four bilinear samples around the point: a 4 x 4 average, smooth when shrinking.
fn box4(uv: vec2<f32>) -> vec3<f32> {
    let t = 1.0 / vec2<f32>(textureDimensions(src));
    var c = textureSampleLevel(src, samp, uv + vec2<f32>(-t.x, -t.y), 0.0).rgb;
    c += textureSampleLevel(src, samp, uv + vec2<f32>(t.x, -t.y), 0.0).rgb;
    c += textureSampleLevel(src, samp, uv + vec2<f32>(-t.x, t.y), 0.0).rgb;
    c += textureSampleLevel(src, samp, uv + vec2<f32>(t.x, t.y), 0.0).rgb;
    return c * 0.25;
}

// The first, half-size step keeps only what's brighter than the threshold (with a soft edge).
@fragment
fn fs_down_first(i: Out) -> @location(0) vec4<f32> {
    let c = min(box4(i.uv) * post.grade.x, vec3<f32>(64.0));
    let bright = max(c.r, max(c.g, c.b));
    let knee = max(post.bloom.z, 0.0001);
    var soft = clamp(bright - post.bloom.y + knee, 0.0, 2.0 * knee);
    soft = soft * soft / (4.0 * knee);
    let keep = max(soft, bright - post.bloom.y) / max(bright, 0.0001);
    return vec4<f32>(c * keep, 1.0);
}

@fragment
fn fs_down(i: Out) -> @location(0) vec4<f32> {
    return vec4<f32>(box4(i.uv), 1.0);
}

// Back up: a 3 x 3 tent from the smaller step, added onto this one.
@fragment
fn fs_up(i: Out) -> @location(0) vec4<f32> {
    let t = 1.0 / vec2<f32>(textureDimensions(src));
    var c = textureSampleLevel(src, samp, i.uv, 0.0).rgb * 4.0;
    c += (textureSampleLevel(src, samp, i.uv + vec2<f32>(-t.x, 0.0), 0.0).rgb + textureSampleLevel(src, samp, i.uv + vec2<f32>(t.x, 0.0), 0.0).rgb
        + textureSampleLevel(src, samp, i.uv + vec2<f32>(0.0, -t.y), 0.0).rgb + textureSampleLevel(src, samp, i.uv + vec2<f32>(0.0, t.y), 0.0).rgb) * 2.0;
    c += textureSampleLevel(src, samp, i.uv + vec2<f32>(-t.x, -t.y), 0.0).rgb + textureSampleLevel(src, samp, i.uv + vec2<f32>(t.x, -t.y), 0.0).rgb
        + textureSampleLevel(src, samp, i.uv + vec2<f32>(-t.x, t.y), 0.0).rgb + textureSampleLevel(src, samp, i.uv + vec2<f32>(t.x, t.y), 0.0).rgb;
    return vec4<f32>(c / 16.0, 1.0);
}

fn aces(x: vec3<f32>) -> vec3<f32> {
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn hash(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(12.9898, 78.233))) * 43758.5453);
}

@fragment
fn fs_compose(i: Out) -> @location(0) vec4<f32> {
    var hdr = textureSampleLevel(src, samp, i.uv, 0.0).rgb * post.grade.x;
    if (post.bloom.w > 0.5) {
        hdr += textureSampleLevel(extra, samp, i.uv, 0.0).rgb * post.bloom.x;
    }
    var c = aces(hdr);
    let luma = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    c = mix(vec3<f32>(luma), c, post.grade.y);
    c = (c - vec3<f32>(0.18)) * post.grade.z + vec3<f32>(0.18);
    c *= vec3<f32>(1.0 + post.grade.w * 0.08, 1.0, 1.0 - post.grade.w * 0.08);
    let d = length((i.uv - vec2<f32>(0.5)) * vec2<f32>(1.0, 0.8)) * 1.6;
    c *= 1.0 - post.fx.x * smoothstep(0.35, 1.0, d);
    if (post.fx.y > 0.0) {
        let px = i.uv * vec2<f32>(textureDimensions(src));
        c += (hash(floor(px) + vec2<f32>(post.fx.z * 37.0, post.fx.z * 91.0)) - 0.5) * post.fx.y * 0.15;
    }
    return vec4<f32>(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}

// FXAA: finds jagged edges by their brightness steps and blurs along them only.
fn luma(c: vec3<f32>) -> f32 {
    return dot(sqrt(max(c, vec3<f32>(0.0))), vec3<f32>(0.299, 0.587, 0.114));
}

@fragment
fn fs_fxaa(i: Out) -> @location(0) vec4<f32> {
    let t = 1.0 / vec2<f32>(textureDimensions(src));
    let m = textureSampleLevel(src, samp, i.uv, 0.0).rgb;
    let nw = luma(textureSampleLevel(src, samp, i.uv + vec2<f32>(-t.x, -t.y), 0.0).rgb);
    let ne = luma(textureSampleLevel(src, samp, i.uv + vec2<f32>(t.x, -t.y), 0.0).rgb);
    let sw = luma(textureSampleLevel(src, samp, i.uv + vec2<f32>(-t.x, t.y), 0.0).rgb);
    let se = luma(textureSampleLevel(src, samp, i.uv + vec2<f32>(t.x, t.y), 0.0).rgb);
    let lm = luma(m);
    let lo = min(lm, min(min(nw, ne), min(sw, se)));
    let hi = max(lm, max(max(nw, ne), max(sw, se)));
    if (hi - lo < max(0.0312, hi * 0.125)) {
        return vec4<f32>(m, 1.0);
    }
    var dir = vec2<f32>(-((nw + ne) - (sw + se)), (nw + sw) - (ne + se));
    let reduce = max((nw + ne + sw + se) * 0.03125, 1.0 / 128.0);
    let scale = 1.0 / (min(abs(dir.x), abs(dir.y)) + reduce);
    dir = clamp(dir * scale, vec2<f32>(-8.0), vec2<f32>(8.0)) * t;
    let a = 0.5 * (textureSampleLevel(src, samp, i.uv + dir * (1.0 / 3.0 - 0.5), 0.0).rgb + textureSampleLevel(src, samp, i.uv + dir * (2.0 / 3.0 - 0.5), 0.0).rgb);
    let b = a * 0.5 + 0.25 * (textureSampleLevel(src, samp, i.uv - dir * 0.5, 0.0).rgb + textureSampleLevel(src, samp, i.uv + dir * 0.5, 0.0).rgb);
    let lb = luma(b);
    if (lb < lo || lb > hi) {
        return vec4<f32>(a, 1.0);
    }
    return vec4<f32>(b, 1.0);
}
