// The lens: depth of field (what's nearer or further than the focus blurs, without sharp things in front smearing
// over it) and motion blur (from how the camera moved since the last frame), from the depth picture.

struct Post {
    bloom: vec4<f32>,
    grade: vec4<f32>,
    fx: vec4<f32>,
    lens: vec4<f32>,    // focus distance (0 = no depth of field), focus range, most blur (pixels), motion blur
    adapt: vec4<f32>,
    camera: vec4<f32>,
    inv_view_proj: mat4x4<f32>,
    prev_view_proj: mat4x4<f32>,
    taa: vec4<f32>,
    ink: vec4<f32>,       // width (pixels), flat tone
    ink_color: vec4<f32>,
};

@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var depth_tex: texture_depth_2d;
@group(0) @binding(2) var samp: sampler;
@group(0) @binding(3) var<uniform> post: Post;
// How far each pixel moved since last frame (screen fractions), from each thing's own movement and the camera's.
@group(0) @binding(4) var velocity_tex: texture_2d<f32>;
// Each surface's facing (xyz) and shine (w; below zero: a toon surface drawn without ink).
@group(0) @binding(5) var surface_tex: texture_2d<f32>;

struct Out { @builtin(position) clip: vec4<f32>, @location(0) uv: vec2<f32> };

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> Out {
    var o: Out;
    let xy = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
    o.clip = vec4<f32>(xy, 0.0, 1.0);
    o.uv = vec2<f32>(xy.x * 0.5 + 0.5, 0.5 - xy.y * 0.5);
    return o;
}

fn world_at(uv: vec2<f32>, d: f32) -> vec3<f32> {
    let w = post.inv_view_proj * vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, d, 1.0);
    return w.xyz / w.w;
}

// How far from the camera the thing at a pixel is (the sky: very far).
fn dist_at(px: vec2<i32>) -> f32 {
    let size = vec2<i32>(textureDimensions(depth_tex));
    let q = clamp(px, vec2<i32>(0), size - vec2<i32>(1));
    let d = textureLoad(depth_tex, q, 0);
    if (d >= 1.0) {
        return 1.0e6;
    }
    let uv = (vec2<f32>(q) + vec2<f32>(0.5)) / vec2<f32>(size);
    return length(world_at(uv, d) - post.camera.xyz);
}

// How blurred (pixels across the blur's radius) something that far away is.
fn blur_at(dist: f32) -> f32 {
    if (post.lens.x <= 0.0) {
        return 0.0;
    }
    let off = max(abs(dist - post.lens.x) - post.lens.y, 0.0);
    return clamp(off / max(post.lens.y, 0.5), 0.0, 1.0) * post.lens.z;
}

// Ink along one direction: the depth bends sharply here (second difference large against the first), which a flat
// surface never does at any angle, but an outline (a jump) or a fold does. Only the near side of a jump is inked,
// so the line sits on the thing in front, like a drawn outline.
fn ink_along(px: vec2<i32>, dc: f32, step: vec2<i32>) -> f32 {
    let a = dist_at(px - step);
    let b = dist_at(px + step);
    let second = abs(a + b - 2.0 * dc);
    let first = abs(a - dc) + abs(b - dc);
    if (second < dc * 0.02 + 0.01) {
        return 0.0;
    }
    // the far side of a jump: not inked
    if (dc - min(a, b) > dc * 0.06) {
        return 0.0;
    }
    return smoothstep(0.55, 0.85, second / max(first, 1.0e-4));
}

@fragment
fn fs_lens(i: Out) -> @location(0) vec4<f32> {
    let size = vec2<f32>(textureDimensions(src));
    let px = vec2<i32>(i.clip.xy);
    var col = textureSampleLevel(src, samp, i.uv, 0.0).rgb;
    // Depth of field: a disc of samples (spread by the golden angle), each counted only if its own blur reaches
    // this far, so a sharp thing in front stays sharp-edged.
    let r0 = blur_at(dist_at(px));
    if (r0 > 0.5) {
        var sum = col;
        var weight = 1.0;
        for (var k = 0; k < 32; k++) {
            let a = f32(k) * 2.39996;
            let rad = sqrt((f32(k) + 0.5) / 32.0) * r0;
            let off = vec2<f32>(cos(a), sin(a)) * rad;
            let rs = blur_at(dist_at(px + vec2<i32>(off)));
            let w = clamp(rs - rad + 1.0, 0.0, 1.0);
            sum += textureSampleLevel(src, samp, i.uv + off / size, 0.0).rgb * w;
            weight += w;
        }
        col = sum / weight;
    }
    // Motion blur: where this point was on screen last frame; smeared along the way it moved.
    if (post.lens.w > 0.0) {
        let d = textureLoad(depth_tex, px, 0);
        let before = post.prev_view_proj * vec4<f32>(world_at(i.uv, d), 1.0);
        if (before.w > 0.0) {
            let was = vec2<f32>(before.x / before.w * 0.5 + 0.5, 0.5 - before.y / before.w * 0.5);
            let most = vec2<f32>(40.0) / size;
            // things: their own movement (the depth pass worked it out); the sky: the camera's turning
            var way = i.uv - was;
            if (d < 1.0) {
                way = textureLoad(velocity_tex, px, 0).xy;
            }
            // A thing moving past smears over what's around it too (the background behind a passing car), not
            // only over itself: the fastest-moving thing within reach along the rows and columns near here.
            let dims = vec2<i32>(textureDimensions(velocity_tex));
            for (var k = -4; k <= 4; k++) {
                if (k == 0) { continue; }
                for (var axis = 0; axis < 2; axis++) {
                    var off = vec2<i32>(k * 6, 0);
                    if (axis == 1) { off = vec2<i32>(0, k * 3); }
                    let q = clamp(px + off, vec2<i32>(0), dims - vec2<i32>(1));
                    if (textureLoad(depth_tex, q, 0) < 1.0) {
                        let v = textureLoad(velocity_tex, q, 0).xy;
                        // only one whose smear reaches this pixel
                        let reach = length(v * size) * 0.5;
                        if (length(v) > length(way) && length(vec2<f32>(off)) <= reach) {
                            way = v;
                        }
                    }
                }
            }
            let moved = clamp(way * post.lens.w, -most, most);
            if (length(moved * size) > 0.5) {
                var sum = col;
                for (var k = 1; k < 8; k++) {
                    let t = f32(k) / 7.0 - 0.5;
                    sum += textureSampleLevel(src, samp, i.uv + moved * t, 0.0).rgb;
                }
                col = sum / 8.0;
            }
        }
    }
    // Ink lines (anime): outlines and folds from the depth picture, thinner with distance, faded far off.
    if (post.ink.x > 0.0) {
        let dc = dist_at(px);
        if (dc < 1.0e5) {
            let w = max(post.ink.x * clamp(3.0 / max(dc, 0.1), 0.35, 1.0), 1.0);
            let s = i32(round(w));
            var s_skip = false;
            var e = 0.0;
            let here = textureLoad(surface_tex, px, 0);
            if (here.w < -0.5) {
                s_skip = true;
            }
            // outlines drawn bolder than the lines inside (as an anime key artist draws them): half again as wide
            let so = max(i32(round(w * 1.5)), s);
            e = max(e, ink_along(px, dc, vec2<i32>(so, 0)));
            e = max(e, ink_along(px, dc, vec2<i32>(0, so)));
            e = max(e, ink_along(px, dc, vec2<i32>(so, so)));
            e = max(e, ink_along(px, dc, vec2<i32>(so, -so)));
            // folds: the facing turns sharply between neighbours on the same thing
            let dims_s = vec2<i32>(textureDimensions(surface_tex)) - vec2<i32>(1);
            for (var k = 0; k < 4; k++) {
                var o = vec2<i32>(s, 0);
                if (k == 1) { o = vec2<i32>(0, s); }
                if (k == 2) { o = vec2<i32>(-s, 0); }
                if (k == 3) { o = vec2<i32>(0, -s); }
                let q = clamp(px + o, vec2<i32>(0), dims_s);
                let there = textureLoad(surface_tex, q, 0);
                if (abs(dist_at(q) - dc) < dc * 0.05 && length(there.xyz) > 0.5) {
                    // inner lines a little lighter than outlines
                    e = max(e, smoothstep(0.6, 0.35, dot(normalize(here.xyz), normalize(there.xyz))) * 0.7);
                }
            }
            if (s_skip) {
                e = 0.0;
            }
            // anime cast shadows close up (the bangs' shadow on the forehead, the chin's on the neck, a collar's):
            // something just above, a finger's width in front, paints a hard-edged shadow tone here
            if (!s_skip && dc < 6.0) {
                let fh = f32(textureDimensions(depth_tex).y);
                let reach = fh * 0.04 / max(dc, 0.2);
                // only under an edge of something else (a jump in depth on the way up), never the face's own curve
                // (measured from the nearest thing met so far: a mouth or an eye is a dip, and the lip or lid past it is
                // still the same face; and it must go on for a way: lashes and thin threads cast nothing worth painting)
                // three columns side by side, so a shadow's edge is smooth where hair ends in points
                let beside = max(i32(round(fh * 0.0012 / max(dc, 0.2) * 1.2)), 1);
                var under = 0.0;
                for (var c = -1; c <= 1; c++) {
                    let from_px = px + vec2<i32>(c * beside, 0);
                    var nearest = dc;
                    for (var k = 1; k <= 16; k++) {
                        let q = from_px - vec2<i32>(0, i32(round(reach * f32(k) / 16.0)));
                        let d = dist_at(q);
                        if (nearest - d > 0.008 && dc - d < 0.09) {
                            let on = dist_at(q - vec2<i32>(0, i32(round(reach * 0.22))));
                            let further = dist_at(q - vec2<i32>(0, i32(round(reach * 0.40))));
                            if (min(on, further) < d + 0.001 || dc - min(on, further) > 0.016) {
                                under += 1.0 / 3.0;
                                break;
                            }
                        }
                        nearest = min(nearest, d);
                    }
                }
                under = smoothstep(0.2, 0.8, under);
                // a warm, rosy shadow tone (as painted on anime skin), never grey
                col = mix(col, col * vec3<f32>(0.9, 0.74, 0.76), under * (1.0 - smoothstep(3.0, 6.0, dc)));
            }
            e *= 1.0 - smoothstep(60.0, 220.0, dc);
            let line = col * 0.12 + post.ink_color.rgb;
            col = mix(col, line, e);
        }
    }
    return vec4<f32>(col, 1.0);
}
