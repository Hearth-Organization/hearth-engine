// Screen-space reflections: from each shiny surface, a reflected ray is traced across the depth picture; where it
// hits something on screen, that thing's colour is reflected (added on top, by how shiny and how glancing).

struct View { view_proj: mat4x4<f32>, inv_view_proj: mat4x4<f32>, camera: vec4<f32>, params: vec4<f32> }; // strength, reach, thickness
@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var depth_tex: texture_depth_2d;
@group(0) @binding(2) var surface_tex: texture_2d<f32>;
@group(0) @binding(3) var colour_tex: texture_2d<f32>;
@group(0) @binding(4) var samp: sampler;
@group(0) @binding(5) var tint_tex: texture_2d<f32>;
// Ray traced reflections and bounced light (on graphics cards with ray tracing; a is 1 where there is some, else 0).
@group(0) @binding(6) var rt_reflected_tex: texture_2d<f32>;
@group(0) @binding(7) var rt_bounced_tex: texture_2d<f32>;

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
    let w = view.inv_view_proj * vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, d, 1.0);
    return w.xyz / w.w;
}

fn depth_at(uv: vec2<f32>) -> f32 {
    let size = vec2<i32>(textureDimensions(depth_tex));
    return textureLoad(depth_tex, clamp(vec2<i32>(uv * vec2<f32>(size)), vec2<i32>(0), size - vec2<i32>(1)), 0);
}

@fragment
fn fs_trace(i: Out) -> @location(0) vec4<f32> {
    let px = vec2<i32>(i.clip.xy);
    let d = textureLoad(depth_tex, px, 0);
    let s = textureLoad(surface_tex, px, 0);
    let shine = s.a * view.params.x;
    if (d >= 1.0 || shine < 0.01) {
        return vec4<f32>(0.0);
    }
    let p = world_at(i.uv, d);
    let n = normalize(s.xyz);
    let v = normalize(p - view.camera.xyz);
    let r = reflect(v, n);
    let glance = pow(1.0 - max(dot(-v, n), 0.0), 5.0);
    let amount = clamp(shine + (1.0 - shine) * glance * shine * 2.0, 0.0, 1.0);
    let cam_dist = distance(view.camera.xyz, p);
    var t = 0.05;
    var step = max(0.04, cam_dist * 0.01);
    var prev = 0.0;
    for (var k = 0; k < 48; k++) {
        t += step;
        step *= 1.12;
        if (t > view.params.y) {
            break;
        }
        let q = p + r * t;
        let c = view.view_proj * vec4<f32>(q, 1.0);
        if (c.w <= 0.0) {
            break;
        }
        let uv = vec2<f32>(c.x / c.w * 0.5 + 0.5, 0.5 - c.y / c.w * 0.5);
        if (uv.x < 0.0 || uv.y < 0.0 || uv.x > 1.0 || uv.y > 1.0) {
            break;
        }
        let sd = depth_at(uv);
        if (sd >= 1.0) {
            prev = t;
            continue;
        }
        let scene = world_at(uv, sd);
        let behind = distance(view.camera.xyz, q) - distance(view.camera.xyz, scene);
        if (behind > 0.0 && behind < view.params.z + t * 0.06) {
            // Narrow it down between the last two steps.
            var lo = prev;
            var hi = t;
            for (var j = 0; j < 5; j++) {
                let mid = (lo + hi) * 0.5;
                let qm = p + r * mid;
                let cm = view.view_proj * vec4<f32>(qm, 1.0);
                let um = vec2<f32>(cm.x / cm.w * 0.5 + 0.5, 0.5 - cm.y / cm.w * 0.5);
                let sm = world_at(um, depth_at(um));
                if (distance(view.camera.xyz, qm) > distance(view.camera.xyz, sm)) {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            let qh = p + r * hi;
            let ch = view.view_proj * vec4<f32>(qh, 1.0);
            let uh = vec2<f32>(ch.x / ch.w * 0.5 + 0.5, 0.5 - ch.y / ch.w * 0.5);
            let edge = smoothstep(0.0, 0.08, min(min(uh.x, uh.y), min(1.0 - uh.x, 1.0 - uh.y)));
            let far = 1.0 - smoothstep(view.params.y * 0.6, view.params.y, hi);
            let colour = textureSampleLevel(colour_tex, samp, uh, 0.0).rgb;
            let st = textureLoad(tint_tex, px, 0);
            let tint = mix(vec3<f32>(1.0), st.rgb, st.a);
            return vec4<f32>(colour * tint * amount * edge * far, 1.0);
        }
        prev = t;
    }
    // Not on screen: what the ray traced reflection hit, if anything (only with ray tracing).
    let rr = textureLoad(rt_reflected_tex, px, 0);
    if (rr.a > 0.5) {
        let st = textureLoad(tint_tex, px, 0);
        let tint = mix(vec3<f32>(1.0), st.rgb, st.a);
        return vec4<f32>(rr.rgb * tint * amount, 1.0);
    }
    return vec4<f32>(0.0);
}

@fragment
fn fs_add(i: Out) -> @location(0) vec4<f32> {
    let px = vec2<i32>(i.clip.xy);
    return vec4<f32>(textureLoad(surface_tex, px, 0).rgb, 1.0);
}

// Light bouncing off what's near (global illumination, from the picture): a few short rays round each surface
// gather the colour of what they hit; the surface takes that light in its own colour.
fn hash(p: vec2<f32>, k: f32) -> f32 {
    return fract(sin(dot(p + vec2<f32>(k * 17.13, k * 3.71), vec2<f32>(12.9898, 78.233))) * 43758.5453);
}

@fragment
fn fs_gi(i: Out) -> @location(0) vec4<f32> {
    let px = vec2<i32>(i.clip.xy);
    let d = textureLoad(depth_tex, px, 0);
    if (d >= 1.0) {
        return vec4<f32>(0.0);
    }
    let s = textureLoad(surface_tex, px, 0);
    let st = textureLoad(tint_tex, px, 0);
    let p = world_at(i.uv, d);
    let n = normalize(s.xyz);
    var t = normalize(cross(n, select(vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(1.0, 0.0, 0.0), abs(n.z) > 0.9)));
    let b = cross(n, t);
    let reach = view.params.w;
    var gathered = vec3<f32>(0.0);
    let rays = 6;
    for (var k = 0; k < rays; k++) {
        // Spread like light falling on a surface (more straight out than sideways).
        let u1 = hash(vec2<f32>(px), f32(k) * 2.0 + 0.5);
        let u2 = hash(vec2<f32>(px), f32(k) * 2.0 + 1.5);
        let r = sqrt(u1);
        let a = 6.2831853 * u2;
        let dir = normalize(t * (r * cos(a)) + b * (r * sin(a)) + n * sqrt(max(1.0 - u1, 0.0)));
        var dist = reach / 10.0 * (0.5 + hash(vec2<f32>(px), f32(k) + 9.0));
        for (var j = 0; j < 10; j++) {
            let q = p + n * 0.02 + dir * dist;
            let c = view.view_proj * vec4<f32>(q, 1.0);
            if (c.w <= 0.0) {
                break;
            }
            let uv = vec2<f32>(c.x / c.w * 0.5 + 0.5, 0.5 - c.y / c.w * 0.5);
            if (uv.x < 0.0 || uv.y < 0.0 || uv.x > 1.0 || uv.y > 1.0) {
                break;
            }
            let sd = depth_at(uv);
            if (sd < 1.0) {
                let scene = world_at(uv, sd);
                let behind = distance(view.camera.xyz, q) - distance(view.camera.xyz, scene);
                if (behind > 0.0 && behind < 0.5) {
                    gathered += textureSampleLevel(colour_tex, samp, uv, 0.0).rgb * max(1.0 - dist / max(reach, 0.01), 0.0);
                    break;
                }
            }
            dist += reach / 10.0;
        }
    }
    var light = gathered / f32(rays);
    // With ray tracing, the traced bounce sees what's off screen and behind too: it's used instead.
    let rb = textureLoad(rt_bounced_tex, px, 0);
    if (rb.a > 0.5) {
        light = rb.rgb;
    }
    return vec4<f32>(light * st.rgb * (1.0 - st.a) * view.params.x, 1.0);
}

// The bounced light is grainy: blur it, keeping edges (only neighbours at about the same depth and facing).
@fragment
fn fs_gi_blur(i: Out) -> @location(0) vec4<f32> {
    let px = vec2<i32>(i.clip.xy);
    let size = vec2<i32>(textureDimensions(depth_tex));
    let d = textureLoad(depth_tex, px, 0);
    if (d >= 1.0) {
        return vec4<f32>(0.0);
    }
    let here = world_at(i.uv, d);
    var sum = vec3<f32>(0.0);
    var weight = 0.0;
    for (var y = -3; y <= 3; y++) {
        for (var x = -3; x <= 3; x++) {
            let q = clamp(px + vec2<i32>(x, y) * 2, vec2<i32>(0), size - vec2<i32>(1));
            let qd = textureLoad(depth_tex, q, 0);
            let quv = (vec2<f32>(q) + vec2<f32>(0.5)) / vec2<f32>(size);
            let there = world_at(quv, qd);
            let w = select(0.0, 1.0, distance(here, there) < 0.3 && qd < 1.0);
            sum += textureLoad(surface_tex, q, 0).rgb * w;
            weight += w;
        }
    }
    return vec4<f32>(sum / max(weight, 1.0), 1.0);
}
