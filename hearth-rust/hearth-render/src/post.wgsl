// Hearth's finishing pass: bloom (bright things glow), then exposure, ACES tone mapping, colour grading
// (saturation, contrast, warmth), vignette and film grain.

struct Post {
    bloom: vec4<f32>,   // strength, threshold, softness, on
    grade: vec4<f32>,   // exposure, saturation, contrast, warmth
    fx: vec4<f32>,      // vignette, grain, time
    lens: vec4<f32>,    // focus distance, focus range, most blur (pixels), motion blur (lens.wgsl)
    adapt: vec4<f32>,   // eye adaptation on, how much this frame moves it, lowest, highest
    camera: vec4<f32>,
    inv_view_proj: mat4x4<f32>,
    prev_view_proj: mat4x4<f32>,
    taa: vec4<f32>,
    ink: vec4<f32>,       // width (pixels), flat tone
    ink_color: vec4<f32>,
    upscale: vec4<f32>,   // the upscaler: jitter (drawn pixels), on, sharpening
};

@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var extra: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;
@group(0) @binding(3) var<uniform> post: Post;
// The brightness the eye has got used to (log), one pixel.
@group(0) @binding(4) var eye_tex: texture_2d<f32>;

struct Out { @builtin(position) clip: vec4<f32>, @location(0) uv: vec2<f32> };

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> Out {
    var o: Out;
    let xy = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
    o.clip = vec4<f32>(xy, 0.0, 1.0);
    o.uv = vec2<f32>(xy.x * 0.5 + 0.5, 0.5 - xy.y * 0.5);
    return o;
}

// A colour with no NaN or infinity in it: one bad pixel (a lamp's maths at a grazing angle) must never spread
// through the bloom into a black square with a glowing edge.
fn finite3(c: vec3<f32>) -> vec3<f32> {
    let ok = (c == c) & (abs(c) < vec3<f32>(1.0e20));
    return select(vec3<f32>(0.0), c, ok);
}

// Four bilinear samples around the point: a 4 x 4 average, smooth when shrinking.
fn box4(uv: vec2<f32>) -> vec3<f32> {
    let t = 1.0 / vec2<f32>(textureDimensions(src));
    var c = finite3(textureSampleLevel(src, samp, uv + vec2<f32>(-t.x, -t.y), 0.0).rgb);
    c += finite3(textureSampleLevel(src, samp, uv + vec2<f32>(t.x, -t.y), 0.0).rgb);
    c += finite3(textureSampleLevel(src, samp, uv + vec2<f32>(-t.x, t.y), 0.0).rgb);
    c += finite3(textureSampleLevel(src, samp, uv + vec2<f32>(t.x, t.y), 0.0).rgb);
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

// The eye getting used to the light: the picture's average brightness (log, over a grid of points), mixed into
// what it had got used to by how much time passed.
@fragment
fn fs_lum(i: Out) -> @location(0) vec4<f32> {
    var total = 0.0;
    for (var y = 0; y < 16; y++) {
        for (var x = 0; x < 16; x++) {
            let uv = (vec2<f32>(f32(x), f32(y)) + vec2<f32>(0.5)) / 16.0;
            let c = finite3(textureSampleLevel(src, samp, uv, 0.0).rgb);
            total += log(max(dot(c, vec3<f32>(0.2126, 0.7152, 0.0722)), 0.0001));
        }
    }
    let now = total / 256.0;
    let before = textureLoad(eye_tex, vec2<i32>(0, 0), 0).r;
    return vec4<f32>(mix(before, now, post.adapt.y), 0.0, 0.0, 1.0);
}

@fragment
fn fs_compose(i: Out) -> @location(0) vec4<f32> {
    var exposure = post.grade.x;
    if (post.adapt.x > 0.5) {
        // Middle grey for what the eye is used to, within its limits.
        let used_to = exp(textureLoad(eye_tex, vec2<i32>(0, 0), 0).r) * post.grade.x;
        exposure *= clamp(0.18 / max(used_to, 0.0001), post.adapt.z, post.adapt.w);
    }
    var hdr = finite3(textureSampleLevel(src, samp, i.uv, 0.0).rgb) * exposure;
    if (post.upscale.z > 0.5 && post.upscale.w > 0.0) {
        // The upscaled picture sharpened a little (only what's shown; the history it's rebuilt from stays as is):
        // each pixel pushed away from its four neighbours' average, never past their brightest or darkest
        // (no halos), less where they differ a lot already.
        let t = 1.0 / vec2<f32>(textureDimensions(src));
        let n = finite3(textureSampleLevel(src, samp, i.uv + vec2<f32>(0.0, -t.y), 0.0).rgb) * exposure;
        let s = finite3(textureSampleLevel(src, samp, i.uv + vec2<f32>(0.0, t.y), 0.0).rgb) * exposure;
        let e = finite3(textureSampleLevel(src, samp, i.uv + vec2<f32>(t.x, 0.0), 0.0).rgb) * exposure;
        let w = finite3(textureSampleLevel(src, samp, i.uv + vec2<f32>(-t.x, 0.0), 0.0).rgb) * exposure;
        let lo = min(min(min(n, s), min(e, w)), hdr);
        let hi = max(max(max(n, s), max(e, w)), hdr);
        let calm = 1.0 - clamp(length(hi - lo) / (length(hi) + 0.05), 0.0, 1.0);
        let sharp = hdr + (hdr - (n + s + e + w) * 0.25) * post.upscale.w * (0.5 + 0.5 * calm);
        hdr = clamp(sharp, lo, hi);
    }
    if (post.bloom.w > 0.5) {
        hdr += finite3(textureSampleLevel(extra, samp, i.uv, 0.0).rgb) * post.bloom.x;
    }
    var c = aces(hdr);
    if (post.ink.y > 0.5) {
        // Flat anime colours: brightness rolls off gently and the hue stays as painted (no film curve).
        let peak = max(max(hdr.r, hdr.g), hdr.b);
        let rolled = peak / (1.0 + peak * 0.35) * 1.18;
        c = clamp(hdr * (rolled / max(peak, 1.0e-4)), vec3<f32>(0.0), vec3<f32>(1.0));
    }
    if (post.ink.z > 0.0) {
        // Anime light: a soft wash from one corner, with faint streaks along it (a show's compositing).
        let a = post.ink.w;
        let origin = vec2<f32>(mix(-0.1, 1.1, clamp(a / 1.5708, 0.0, 1.0)), -0.15);
        let to = i.uv - origin;
        let reach = clamp(1.0 - length(to * vec2<f32>(1.0, 1.3)) / 1.25, 0.0, 1.0);
        let ang = atan2(to.y, to.x);
        let streak = 0.75 + 0.25 * sin(ang * 23.0) * sin(ang * 9.0 + 1.3);
        let wash = pow(reach, 1.6) * streak * post.ink.z;
        c = c + (vec3<f32>(1.0, 0.99, 0.94) - c) * clamp(wash, 0.0, 1.0) * 0.6;
    }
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
