enable wgpu_ray_query;

// Ray tracing through the scene's real triangles, from each surface on screen (only built on graphics cards with ray
// tracing hardware): shadows (one ray toward the sun and each of the nearest lamps), reflections (one ray along the
// mirror direction, so things off screen or hidden behind others show in shiny floors and metal) and bounced light
// (a few rays round each surface, so light off a wall lights what's near it even when the wall is off screen).

// eye: where the camera is; sun_light: the sun's colour times its strength; sun_way: toward the sun (w 1 when there is
// one; lights what the rays hit even with shadows off); ambient: the light from all round (rgb);
// params: x 1 when reflections are traced, y bounced light's strength (0: not traced), z how far bounced light reaches.
struct View { inv_view_proj: mat4x4<f32>, to_sun: vec4<f32>, lamps: array<vec4<f32>, 3>, eye: vec4<f32>, sun_light: vec4<f32>, sun_way: vec4<f32>, ambient: vec4<f32>, params: vec4<f32> };
@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var depth_tex: texture_depth_2d;
@group(0) @binding(2) var surface_tex: texture_2d<f32>;
@group(0) @binding(3) var scene: acceleration_structure;
// Two per placed thing (its custom data is its number): its colour (rgb) and what it gives off (rgb).
@group(0) @binding(4) var<storage, read> looks: array<vec4<f32>>;

struct Out { @builtin(position) clip: vec4<f32>, @location(0) uv: vec2<f32> };

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> Out {
    var o: Out;
    let xy = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
    o.clip = vec4<f32>(xy, 0.0, 1.0);
    o.uv = vec2<f32>(xy.x * 0.5 + 0.5, 0.5 - xy.y * 0.5);
    return o;
}

// One ray from p along dir, `far` long: 1 if nothing is in the way.
fn clear_way(p: vec3<f32>, dir: vec3<f32>, far: f32) -> f32 {
    var rq: ray_query;
    // 4: stop at the first thing hit (any hit means shadow).
    rayQueryInitialize(&rq, scene, RayDesc(4u, 0xFFu, 0.001, far, p, dir));
    rayQueryProceed(&rq);
    let hit = rayQueryGetCommittedIntersection(&rq);
    return select(1.0, 0.0, hit.kind != RAY_QUERY_INTERSECTION_NONE);
}

@fragment
fn fs_rt_shadow(i: Out) -> @location(0) vec4<f32> {
    let px = vec2<i32>(i.clip.xy);
    let d = textureLoad(depth_tex, px, 0);
    if (d >= 1.0) {
        return vec4<f32>(1.0);
    }
    let w = view.inv_view_proj * vec4<f32>(i.uv.x * 2.0 - 1.0, 1.0 - i.uv.y * 2.0, d, 1.0);
    let p = w.xyz / w.w;
    let n = normalize(textureLoad(surface_tex, px, 0).xyz);
    let start = p + n * 0.02;
    var out = vec4<f32>(1.0);
    if (view.to_sun.w > 0.5) {
        let to_sun = normalize(view.to_sun.xyz);
        out.r = select(clear_way(start, to_sun, 100000.0), 0.0, dot(n, to_sun) <= 0.0);
    }
    // the nearest lamps: a ray to each, stopping short of the lamp itself
    for (var k = 0; k < 3; k++) {
        let lamp = view.lamps[k];
        if (lamp.w > 0.5) {
            let span = lamp.xyz - start;
            let dist = length(span);
            let lit = select(clear_way(start, span / max(dist, 1.0e-4), max(dist - 0.05, 0.001)), 0.0, dot(n, span) <= 0.0);
            if (k == 0) { out.g = lit; } else if (k == 1) { out.b = lit; } else { out.a = lit; }
        }
    }
    return out;
}

// What a ray along dir from p hits, as light coming back along it: the thing's own colour lit by the sun (with a shadow
// ray from where it was hit) and the light from all round, plus what it gives off. a is how far away the hit was, -1
// when nothing was.
fn light_from(p: vec3<f32>, dir: vec3<f32>, far: f32) -> vec4<f32> {
    var rq: ray_query;
    // 1: every model counts as solid; the nearest hit is the one kept.
    rayQueryInitialize(&rq, scene, RayDesc(1u, 0xFFu, 0.001, far, p, dir));
    rayQueryProceed(&rq);
    let hit = rayQueryGetCommittedIntersection(&rq);
    if (hit.kind == RAY_QUERY_INTERSECTION_NONE) {
        return vec4<f32>(0.0, 0.0, 0.0, -1.0);
    }
    let k = hit.instance_custom_data * 2u;
    let colour = looks[k].rgb;
    let glow = looks[k + 1u].rgb;
    let at = p + dir * hit.t;
    var lit = view.ambient.rgb;
    if (view.sun_way.w > 0.5) {
        let to_sun = normalize(view.sun_way.xyz);
        // which way the hit face points isn't known here, so the sun lights it as an average face would (half)
        lit += view.sun_light.rgb * 0.5 * clear_way(at - dir * 0.02, to_sun, 100000.0);
    }
    return vec4<f32>(colour * lit + glow, hit.t);
}

fn hash(p: vec2<f32>, k: f32) -> f32 {
    return fract(sin(dot(p + vec2<f32>(k * 17.13, k * 3.71), vec2<f32>(12.9898, 78.233))) * 43758.5453);
}

struct Light { @location(0) reflected: vec4<f32>, @location(1) bounced: vec4<f32> };

@fragment
fn fs_rt_light(i: Out) -> Light {
    var o: Light;
    o.reflected = vec4<f32>(0.0);
    o.bounced = vec4<f32>(0.0);
    let px = vec2<i32>(i.clip.xy);
    let d = textureLoad(depth_tex, px, 0);
    if (d >= 1.0) {
        return o;
    }
    let w = view.inv_view_proj * vec4<f32>(i.uv.x * 2.0 - 1.0, 1.0 - i.uv.y * 2.0, d, 1.0);
    let p = w.xyz / w.w;
    let s = textureLoad(surface_tex, px, 0);
    let n = normalize(s.xyz);
    let start = p + n * 0.02;
    // Reflections: only for surfaces with some shine (the reflections pass weighs them by how shiny).
    if (view.params.x > 0.5 && s.a > 0.01) {
        let v = normalize(p - view.eye.xyz);
        let got = light_from(start, reflect(v, n), 1000.0);
        o.reflected = vec4<f32>(got.rgb, select(0.0, 1.0, got.a >= 0.0));
    }
    // Bounced light: a few rays spread round the surface (more straight out than sideways); a marks it traced.
    if (view.params.y > 0.0) {
        var t = normalize(cross(n, select(vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(1.0, 0.0, 0.0), abs(n.z) > 0.9)));
        let b = cross(n, t);
        let reach = max(view.params.z, 0.5);
        var gathered = vec3<f32>(0.0);
        let rays = 4;
        for (var k = 0; k < rays; k++) {
            let u1 = hash(vec2<f32>(px), f32(k) * 2.0 + 0.5);
            let u2 = hash(vec2<f32>(px), f32(k) * 2.0 + 1.5);
            let r = sqrt(u1);
            let a = 6.2831853 * u2;
            let dir = normalize(t * (r * cos(a)) + b * (r * sin(a)) + n * sqrt(max(1.0 - u1, 0.0)));
            let got = light_from(start, dir, reach);
            if (got.a >= 0.0) {
                gathered += got.rgb * max(1.0 - got.a / reach, 0.0);
            }
        }
        o.bounced = vec4<f32>(gathered / f32(rays), 1.0);
    }
    return o;
}
