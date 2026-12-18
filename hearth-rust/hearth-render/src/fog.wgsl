// Volumetric fog (fog.rs). Put after the main shader's Light and Frame (fog.rs `shader_source`).

struct FogVol { center_density: vec4<f32>, half_soft: vec4<f32>, color: vec4<f32> };
struct FogParams {
    dims: vec4<f32>,     // tiles across, down, slices, lamps
    range: vec4<f32>,    // near, far, forward (g), brightness
    height: vec4<f32>,   // height fog: density, falloff, base, on
    color: vec4<f32>,    // the fog's colour, how many volumes
    forward: vec4<f32>,
    eye: vec4<f32>,
    inv_view_proj: mat4x4<f32>,
    volumes: array<FogVol, 16>,
};

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var shadow_map: texture_depth_2d_array;
@group(0) @binding(2) var shadow_sampler: sampler_comparison;
@group(0) @binding(3) var<uniform> fog: FogParams;
@group(0) @binding(4) var scatter_out: texture_storage_3d<rgba16float, write>;
@group(0) @binding(5) var scatter_in: texture_3d<f32>;
@group(0) @binding(6) var integrated_out: texture_storage_3d<rgba16float, write>;

const PI: f32 = 3.14159265;

fn slice_start(k: f32) -> f32 {
    return fog.range.x * pow(fog.range.y / fog.range.x, k / fog.dims.z);
}

// The way through the middle of tile (x, y) (unit), from the camera.
fn ray_through(x: f32, y: f32) -> vec3<f32> {
    let uv = vec2<f32>((x + 0.5) / fog.dims.x, (y + 0.5) / fog.dims.y);
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let a = fog.inv_view_proj * vec4<f32>(ndc, 0.0, 1.0);
    let b = fog.inv_view_proj * vec4<f32>(ndc, 1.0, 1.0);
    return normalize(b.xyz / b.w - a.xyz / a.w);
}

fn henyey_greenstein(cos_t: f32, g: f32) -> f32 {
    let d = 1.0 + g * g - 2.0 * g * cos_t;
    return (1.0 - g * g) / (4.0 * PI * pow(max(d, 1.0e-4), 1.5));
}

// How much of the sun reaches a point in the air (its whole-place shadow map, 2 x 2 samples).
fn sun_reaches(p: vec3<f32>) -> f32 {
    if (frame.shadow.x < 0.5) {
        return 1.0;
    }
    let q = frame.light_view_proj * vec4<f32>(p, 1.0);
    let n = q.xyz / q.w;
    if (abs(n.x) > 1.0 || abs(n.y) > 1.0 || n.z > 1.0 || n.z < 0.0) {
        return 1.0;
    }
    let uv = vec2<f32>(n.x * 0.5 + 0.5, 0.5 - n.y * 0.5);
    let t = 1.0 / 2048.0;
    var lit = 0.0;
    for (var k = 0; k < 4; k++) {
        let o = vec2<f32>(f32(k & 1), f32(k >> 1u)) - 0.5;
        lit += textureSampleCompareLevel(shadow_map, shadow_sampler, uv + o * t, 0, n.z - frame.shadow.y);
    }
    return lit * 0.25;
}

// The fog's thickness at a point (per metre) and its colour there.
fn fog_at(p: vec3<f32>) -> vec4<f32> {
    var density = 0.0;
    var colour = fog.color.rgb;
    if (fog.height.w > 0.5) {
        density = fog.height.x * exp(-fog.height.y * (p.z - fog.height.z));
    }
    let count = u32(fog.color.w);
    var tint = vec3<f32>(0.0);
    var tinted = 0.0;
    for (var k = 0u; k < count; k++) {
        let v = fog.volumes[k];
        let outside = abs(p - v.center_density.xyz) - v.half_soft.xyz;
        let inside = clamp(-max(outside.x, max(outside.y, outside.z)) / v.half_soft.w, 0.0, 1.0);
        let d = v.center_density.w * inside;
        density += d;
        tint += v.color.rgb * d;
        tinted += d;
    }
    if (tinted > 0.0) {
        colour = mix(colour, tint / tinted, clamp(tinted / max(density, 1.0e-5), 0.0, 1.0));
    }
    return vec4<f32>(colour, min(density, 50.0));
}

// Each little box: its fog, and the light it scatters toward the camera (rgb: per metre; a: extinction per metre).
@compute @workgroup_size(4, 4, 4)
fn inject(@builtin(global_invocation_id) id: vec3<u32>) {
    if (f32(id.x) >= fog.dims.x || f32(id.y) >= fog.dims.y || f32(id.z) >= fog.dims.z) {
        return;
    }
    let dir = ray_through(f32(id.x), f32(id.y));
    let ahead = max(dot(dir, fog.forward.xyz), 0.05);
    let z = slice_start(f32(id.z) + 0.5);
    let p = fog.eye.xyz + dir * (z / ahead);
    let f = fog_at(p);
    if (f.a <= 0.0) {
        textureStore(scatter_out, vec3<i32>(id), vec4<f32>(0.0));
        return;
    }
    let g = fog.range.z;
    var light = vec3<f32>(0.0);
    // the sun, through its shadow (beams where it gets through)
    if (frame.sun_color.a > 0.0) {
        let to_sun = -normalize(frame.sun_dir.xyz);
        light += frame.sun_color.rgb * henyey_greenstein(dot(dir, to_sun), g) * sun_reaches(p);
    }
    // light from all round (the sky's or the ambient colour)
    var around = frame.ambient.rgb;
    if (frame.sky_zenith.w > 0.5) {
        around = frame.sky_zenith.rgb * 0.5 + frame.sky_horizon.rgb * 0.5;
    }
    light += around / (4.0 * PI);
    // the first lamps (no shadows in the air)
    let lamps = min(u32(frame.counts.x), u32(fog.dims.w));
    for (var k = 0u; k < lamps; k++) {
        let l = frame.lights[k];
        let d = l.pos_range.xyz - p;
        let dist = length(d);
        let range = l.pos_range.w;
        if (dist >= range) {
            continue;
        }
        var fall = pow(clamp(1.0 - pow(dist / range, 4.0), 0.0, 1.0), 2.0) / max(dist * dist, 0.25);
        let to_lamp = d / max(dist, 1.0e-4);
        if (l.spot_more.y > 0.5) {
            fall *= smoothstep(l.spot.w, l.spot_more.x, dot(-to_lamp, l.spot.xyz));
        }
        light += l.color.rgb * fall * henyey_greenstein(dot(dir, to_lamp), g);
    }
    textureStore(scatter_out, vec3<i32>(id), vec4<f32>(f.rgb * f.a * light * fog.range.w, f.a));
}

// Front to back along each tile: the light scattered toward the camera so far (rgb) and how much of what's behind
// still shows (a), at the far end of each slice (Hillaire 2015's energy-keeping step).
@compute @workgroup_size(8, 8, 1)
fn integrate(@builtin(global_invocation_id) id: vec3<u32>) {
    if (f32(id.x) >= fog.dims.x || f32(id.y) >= fog.dims.y) {
        return;
    }
    let dir = ray_through(f32(id.x), f32(id.y));
    let ahead = max(dot(dir, fog.forward.xyz), 0.05);
    var lit = vec3<f32>(0.0);
    var seen = 1.0;
    let slices = u32(fog.dims.z);
    for (var k = 0u; k < slices; k++) {
        let s = textureLoad(scatter_in, vec3<i32>(i32(id.x), i32(id.y), i32(k)), 0);
        let thick = (slice_start(f32(k) + 1.0) - slice_start(f32(k))) / ahead;
        let through = exp(-s.a * thick);
        if (s.a > 1.0e-6) {
            lit += seen * s.rgb * (1.0 - through) / s.a;
        }
        seen *= through;
        textureStore(integrated_out, vec3<i32>(i32(id.x), i32(id.y), i32(k)), vec4<f32>(lit, seen));
    }
}
