enable wgpu_ray_query;

// Ray-traced sun shadows: start each surface on screen, one ray toward the sun through the scene's real triangles.
// Only built on graphics cards with ray tracing hardware.

struct View { inv_view_proj: mat4x4<f32>, to_sun: vec4<f32>, lamps: array<vec4<f32>, 3> };
@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var depth_tex: texture_depth_2d;
@group(0) @binding(2) var surface_tex: texture_2d<f32>;
@group(0) @binding(3) var scene: acceleration_structure;

struct Out { @builtin(position) clip: vec4<f32>, @location(0) uv: vec2<f32> };

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> Out {
    var o: Out;
    let xy = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
    o.clip = vec4<f32>(xy, 0.0, 1.0);
    o.uv = vec2<f32>(xy.x * 0.5 + 0.5, 0.5 - xy.y * 0.5);
    return o;
}

// One ray start p along dir, `far` long: 1 if nothing is in the way.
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
