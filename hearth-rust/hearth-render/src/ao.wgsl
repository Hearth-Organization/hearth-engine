// Ambient occlusion: how shut in each point is by what's near it (corners, under things), from the depth picture.
// It darkens only the soft light from all round (sky, ambient), never the sun or lamps.

struct Ao {
    proj: mat4x4<f32>,
    inv_proj: mat4x4<f32>,
    params: vec4<f32>,          // radius (m), strength, samples
    kernel: array<vec4<f32>, 16>,
};

@group(0) @binding(0) var depth_tex: texture_depth_2d;
@group(0) @binding(1) var<uniform> ao: Ao;
@group(0) @binding(2) var ao_in: texture_2d<f32>;

struct Out { @builtin(position) clip: vec4<f32>, @location(0) uv: vec2<f32> };

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> Out {
    var o: Out;
    let xy = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
    o.clip = vec4<f32>(xy, 0.0, 1.0);
    o.uv = vec2<f32>(xy.x * 0.5 + 0.5, 0.5 - xy.y * 0.5);
    return o;
}

fn view_at(px: vec2<i32>, size: vec2<i32>) -> vec3<f32> {
    let q = clamp(px, vec2<i32>(0), size - vec2<i32>(1));
    let d = textureLoad(depth_tex, q, 0);
    let uv = (vec2<f32>(q) + vec2<f32>(0.5)) / vec2<f32>(size);
    let v = ao.inv_proj * vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, d, 1.0);
    return v.xyz / v.w;
}

@fragment
fn fs_ao(i: Out) -> @location(0) vec4<f32> {
    let size = vec2<i32>(textureDimensions(depth_tex));
    let px = vec2<i32>(i.clip.xy);
    if (textureLoad(depth_tex, px, 0) >= 1.0) {
        return vec4<f32>(1.0);
    }
    let p = view_at(px, size);
    // The surface's facing, from the neighbours (the nearer side on each axis, so edges stay sharp).
    let r = view_at(px + vec2<i32>(1, 0), size) - p;
    let l = p - view_at(px - vec2<i32>(1, 0), size);
    let u = view_at(px + vec2<i32>(0, 1), size) - p;
    let dn = p - view_at(px - vec2<i32>(0, 1), size);
    let dx = select(l, r, abs(r.z) < abs(l.z));
    let dy = select(dn, u, abs(u.z) < abs(dn.z));
    var n = normalize(cross(dx, dy));
    if (dot(n, -p) < 0.0) {
        n = -n;
    }
    // A different turn of the sample pattern in each pixel (blurred away after).
    let noise = fract(52.9829189 * fract(dot(vec2<f32>(px), vec2<f32>(0.06711056, 0.00583715))));
    let a = noise * 6.2831853;
    var t = normalize(vec3<f32>(cos(a), sin(a), 0.0) - n * dot(vec3<f32>(cos(a), sin(a), 0.0), n));
    if (length(t) < 0.5) {
        t = normalize(cross(n, vec3<f32>(0.0, 1.0, 0.0)));
    }
    let b = cross(n, t);
    let radius = ao.params.x;
    var shut = 0.0;
    let count = u32(ao.params.z);
    for (var k = 0u; k < count; k++) {
        let kv = ao.kernel[k].xyz;
        let s = p + (t * kv.x + b * kv.y + n * kv.z) * radius;
        let c = ao.proj * vec4<f32>(s, 1.0);
        if (c.w <= 0.0) {
            continue;
        }
        let suv = vec2<f32>(c.x / c.w * 0.5 + 0.5, 0.5 - c.y / c.w * 0.5);
        let spx = vec2<i32>(suv * vec2<f32>(size));
        let scene = view_at(spx, size);
        // In front of the sample point (nearer the camera) means something is there; far away doesn't count.
        let near = smoothstep(0.0, 1.0, radius / max(abs(p.z - scene.z), 0.0001));
        shut += select(0.0, 1.0, scene.z >= s.z + 0.02) * near;
    }
    let open = 1.0 - ao.params.y * shut / f32(max(count, 1u));
    return vec4<f32>(vec3<f32>(clamp(open, 0.0, 1.0)), 1.0);
}

// A 4 x 4 blur that keeps edges (only neighbours at about the same depth).
@fragment
fn fs_blur(i: Out) -> @location(0) vec4<f32> {
    let size = vec2<i32>(textureDimensions(depth_tex));
    let px = vec2<i32>(i.clip.xy);
    let here = view_at(px, size).z;
    var sum = 0.0;
    var weight = 0.0;
    for (var y = -2; y < 2; y++) {
        for (var x = -2; x < 2; x++) {
            let q = clamp(px + vec2<i32>(x, y), vec2<i32>(0), size - vec2<i32>(1));
            let w = select(0.0, 1.0, abs(view_at(q, size).z - here) < 0.2 * max(1.0, abs(here) * 0.05));
            sum += textureLoad(ao_in, q, 0).r * w;
            weight += w;
        }
    }
    let v = sum / max(weight, 1.0);
    return vec4<f32>(vec3<f32>(select(1.0, v, weight > 0.0)), 1.0);
}
