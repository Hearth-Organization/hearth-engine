// Atom in Rust, the main pass: physically based lighting (GGX specular, Smith shadowing, Schlick Fresnel, Lambert
// diffuse) like Atom's standard PBR, a shadow-mapped sun with soft edges, a sky that lights and is reflected, base
// colour textures, drawn in high range (post.wgsl tone maps it).

// along / across: a tube's or panel's half sides (xyz) and its kind in along.w (0 a ball, 1 a tube, 2 a panel).
struct Light { pos_range: vec4<f32>, color: vec4<f32>, spot: vec4<f32>, spot_more: vec4<f32>, along: vec4<f32>, across: vec4<f32> };
struct Frame {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    light_view_proj: mat4x4<f32>,
    camera: vec4<f32>,
    sun_dir: vec4<f32>,
    sun_color: vec4<f32>,
    ambient: vec4<f32>,
    counts: vec4<f32>,      // lights, exposure
    sky_zenith: vec4<f32>,  // w: 1 when there's a sky
    sky_horizon: vec4<f32>,
    sky_ground: vec4<f32>,
    shadow: vec4<f32>,      // on, bias, texel size
    rays: vec4<f32>,        // god rays: density, steps (0 = off), toward the sun, strength
    rays_more: vec4<f32>,   // farthest reach
    fog: vec4<f32>,         // height fog: density, how fast it thins going up, base height, most it hides
    fog_color: vec4<f32>,   // colour, sun glow
    sky_more: vec4<f32>,    // cloud cover, time, moon brightness
    sun_near_view_proj: mat4x4<f32>,
    cascade: vec4<f32>,     // near sun shadow: on, bias, used within this far of the camera
    spot_view_proj: array<mat4x4<f32>, 4>,
    point_view_proj: array<mat4x4<f32>, 12>,
    lights: array<Light, 64>,  // MAX_LIGHTS
    stains: array<vec4<f32>, 16>,  // where stains are: centre, reach
    stain_count: vec4<f32>,
    weather: vec4<f32>,     // wetness, snow, dirt, puddles (0 to 1)
    wind: vec4<f32>,        // the wind (m/s), its time (s)
    cluster: vec4<f32>,      // clustered lamps: the camera's forward, the first slice's depth
    cluster_more: vec4<f32>, // the last slice's depth, the picture's width and height, any clustered lamps (1)
    mirror: vec4<f32>,       // drawing the mirror view for water: on, the water's height
    probes: array<vec4<f32>, 8>, // reflection and light probes: where, reach (0: not photographed yet)
    probe_count: vec4<f32>,  // how many, their smallest size's level
    plain_view_proj: mat4x4<f32>, // the camera now without TAA's jitter
    prev_view_proj: mat4x4<f32>,  // and last frame
    vt: vec4<f32>,           // virtual texturing: the ground area (min x, min y, size x, size y)
    vt_more: vec4<f32>,      // its pages across, sizes, on, the cache's pages across
    sun_mid_view_proj: mat4x4<f32>,
    cascade_mid: vec4<f32>,  // middle sun shadow: on, bias, used within this far of the camera
    gi: vec4<f32>,           // the light probe grid: its lowest cell, spacing (metres)
    gi_more: vec4<f32>,      // its probes across, along, up; on
    froxel: vec4<f32>,       // volumetric fog: on, slices, the grid's near and far ends
    clip_view_proj: array<mat4x4<f32>, 8>, // the sun's clipmap rings
    clip_info: vec4<f32>,    // how many rings, the first one's reach, the maps' size, their depth (metres)
};
struct Object {
    model: mat4x4<f32>,
    normal: mat4x4<f32>,
    color: vec4<f32>,
    params: vec4<f32>,   // metallic, roughness
    emissive: vec4<f32>,
    wear: vec4<f32>,     // texture scale in metres (0: the model's), bump strength, yellowing, damp
    more: vec4<f32>,     // fade under stains, damp height (0: anywhere), damp edge softness, sheltered
    relief: vec4<f32>,   // height map depth (m), has a height map, ground blend (m), has a ground
    ground: vec4<f32>,   // the ground's area: min x, min y, size x, size y
    ground_z: vec4<f32>, // the ground's lowest and highest heights; how much nearer it's drawn (lies_on)
    motion: vec4<f32>,   // sway in the wind (how far 1 m up bends at 1 m/s); cut out where the colour's alpha is under y (leaves)
    prev_model: mat4x4<f32>, // where it was last frame (motion blur)
    kind: vec4<f32>,     // 0 standard, 1 enhanced, 2 skin, 3 eye, 4 hair, 5 glass, 6 toon, 7 cloth, 8 strands; clear coat; has an occlusion picture
    scatter: vec4<f32>,  // skin: the colour light comes out as
    dye: vec4<f32>,      // the picture's own colour, and how it's dyed (0 not; Dye in lib.rs)
    dye_to: vec4<f32>,   // the new colour, w -1; or a crowd: x which of the person's colours, w the first row of them
};

// Picture coordinates: the model's, or laid on in the world's metres along the way the surface faces.
fn surface_uv(uv: vec2<f32>, world: vec3<f32>, normal: vec3<f32>) -> vec2<f32> {
    let scale = object.wear.x;
    let a = abs(normal);
    let p = world / max(scale, 0.001);
    let along = select(select(p.xz, p.yz, a.x >= a.y), p.xy, a.z >= a.x && a.z >= a.y);
    return select(uv, vec2<f32>(along.x, -along.y), scale > 0.0);
}

fn wear_hash(p: vec3<f32>) -> f32 {
    let q = fract(p * 0.1031);
    let r = q + dot(q, q.yzx + 33.33);
    return fract((r.x + r.y) * r.z);
}

// Smooth noise in the world (0 to 1), a few sizes on top of each other: where damp patches are.
fn damp_noise(p: vec3<f32>) -> f32 {
    var total = 0.0;
    var amp = 0.55;
    var q = p;
    for (var o = 0; o < 3; o++) {
        let i = floor(q);
        let f = fract(q);
        let u = f * f * (3.0 - 2.0 * f);
        let x00 = mix(wear_hash(i), wear_hash(i + vec3<f32>(1.0, 0.0, 0.0)), u.x);
        let x10 = mix(wear_hash(i + vec3<f32>(0.0, 1.0, 0.0)), wear_hash(i + vec3<f32>(1.0, 1.0, 0.0)), u.x);
        let x01 = mix(wear_hash(i + vec3<f32>(0.0, 0.0, 1.0)), wear_hash(i + vec3<f32>(1.0, 0.0, 1.0)), u.x);
        let x11 = mix(wear_hash(i + vec3<f32>(0.0, 1.0, 1.0)), wear_hash(i + vec3<f32>(1.0, 1.0, 1.0)), u.x);
        total += amp * mix(mix(x00, x10, u.y), mix(x01, x11, u.y), u.z);
        q = q * 2.03 + vec3<f32>(5.1, 1.7, 3.3);
        amp *= 0.5;
    }
    return total / 0.9625;
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var shadow_map: texture_depth_2d_array;  // 0: the whole place, 1: near the camera
@group(0) @binding(2) var shadow_sampler: sampler_comparison;
@group(0) @binding(3) var spot_shadows: texture_depth_2d_array;
@group(0) @binding(4) var ao_tex: texture_2d<f32>;
@group(0) @binding(5) var lamp_shadows: texture_depth_2d_array;
@group(0) @binding(6) var rt_shadow_tex: texture_2d<f32>;
// The lamps past the first 64, and the clusters' lists of them (clusters.rs: 16 x 9 tiles, 24 depth slices).
@group(0) @binding(7) var<storage, read> cluster_lights: array<Light>;
@group(0) @binding(8) var<storage, read> cluster_ranges: array<vec2<u32>>;
@group(0) @binding(9) var<storage, read> cluster_items: array<u32>;
// Reflection and light probes (probes.rs): six views each, every size kept (blurrier the smaller).
@group(0) @binding(10) var probe_tex: texture_2d_array<f32>;
@group(0) @binding(11) var probe_samp: sampler;

// Virtual texturing (vt.rs): the page cache and the page table (one level per size; each texel the slot holding
// that page, or the best blurrier one loaded so far: slot x, slot y, its size, loaded).
@group(0) @binding(12) var vt_pages: texture_2d<f32>;
@group(0) @binding(13) var vt_table: texture_2d<f32>;
// Many lamps' shadows (many_lights.rs): an atlas of small shadow views (a layer each) and where each looks.
struct AtlasView { view_proj: mat4x4<f32>, info: vec4<f32> };  // info: layer, drawn yet, texel size, views of the lamp
@group(0) @binding(14) var lamp_atlas: texture_depth_2d_array;
@group(0) @binding(15) var<storage, read> atlas_views: array<AtlasView>;
// The light probe grid (gi.rs): six colours a probe (+x, -x, +y, -y, +z, -z; w 1 once photographed).
@group(0) @binding(16) var<storage, read> gi_probes: array<vec4<f32>>;
// Volumetric fog (fog.rs), added up from the camera: the light it scatters toward the camera (rgb) and how much of
// what's behind still shows (a), per screen tile and depth slice.
@group(0) @binding(17) var fog_volume: texture_3d<f32>;
// The sun's clipmap (clipmap.rs): rings of shadow maps round the camera, each twice as wide as the one before.
@group(0) @binding(18) var clip_shadows: texture_depth_2d_array;

// How lit a point is in ring `k` (3 x 3 samples), or -1 when it's outside the ring.
fn clip_ring_lit(k: u32, world: vec3<f32>, n: vec3<f32>) -> f32 {
    let r = frame.clip_info.y * f32(1u << k);
    let texel = 2.0 * r / frame.clip_info.z;
    let q = frame.clip_view_proj[k] * vec4<f32>(world + n * texel * 1.5, 1.0);
    let p = q.xyz / q.w;
    if (abs(p.x) > 0.98 || abs(p.y) > 0.98 || p.z < 0.0 || p.z > 1.0) {
        return -1.0;
    }
    let uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    let t = 1.0 / frame.clip_info.z;
    let bias = texel * 1.5 / frame.clip_info.w;
    var lit = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            lit += textureSampleCompareLevel(clip_shadows, shadow_sampler, uv + vec2<f32>(f32(x), f32(y)) * t, i32(k), p.z - bias);
        }
    }
    return lit / 9.0;
}

// How lit a point is by the sun through the clipmap: the sharpest ring that holds it, blended into the next near its
// edge; -1 past the last ring.
fn clip_lit(world: vec3<f32>, n: vec3<f32>) -> f32 {
    let rings = u32(frame.clip_info.x);
    for (var k = 0u; k < rings; k++) {
        let here = clip_ring_lit(k, world, n);
        if (here < 0.0) {
            continue;
        }
        // near the ring's edge: fade into the next, wider one
        let q = frame.clip_view_proj[k] * vec4<f32>(world, 1.0);
        let edge = max(abs(q.x / q.w), abs(q.y / q.w));
        let fade = smoothstep(0.8, 0.95, edge);
        if (fade > 0.0 && k + 1u < rings) {
            let next = clip_ring_lit(k + 1u, world, n);
            if (next >= 0.0) {
                return mix(here, next, fade);
            }
        }
        return here;
    }
    return -1.0;
}

// The volumetric fog in front of a point `dist` metres away along `dir` from the camera.
fn froxel_fog(dir: vec3<f32>, dist: f32) -> vec4<f32> {
    let p = frame.camera.xyz + dir * min(dist, 1.0e5);
    let c = frame.plain_view_proj * vec4<f32>(p, 1.0);
    var uv = vec2<f32>(0.5);
    if (c.w > 1.0e-4) {
        uv = vec2<f32>(c.x / c.w * 0.5 + 0.5, 0.5 - c.y / c.w * 0.5);
    }
    let z = max(dot(p - frame.camera.xyz, frame.cluster.xyz), frame.froxel.z);
    let w = log(z / frame.froxel.z) / log(frame.froxel.w / frame.froxel.z);
    // the slices' values are at their far ends: half a slice back to line up with the texels' middles
    let tz = clamp(w - 0.5 / frame.froxel.y, 0.0, 1.0);
    let f = textureSampleLevel(fog_volume, probe_samp, vec3<f32>(clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0)), tz), 0.0);
    return vec4<f32>(max(f.rgb, vec3<f32>(0.0)), clamp(f.a, 0.0, 1.0));
}

// A probe's light from the way `n` faces (its ambient cube).
fn gi_cube(at: u32, n: vec3<f32>) -> vec3<f32> {
    let n2 = n * n;
    let x = gi_probes[at * 6u + select(1u, 0u, n.x > 0.0)].rgb;
    let y = gi_probes[at * 6u + select(3u, 2u, n.y > 0.0)].rgb;
    let z = gi_probes[at * 6u + select(5u, 4u, n.z > 0.0)].rgb;
    return x * n2.x + y * n2.y + z * n2.z;
}

// Light from all round at a point, from the eight grid probes round it (rgb), and how much of it the grid covers
// (a): probes not photographed yet or outside the grid don't count; those behind the surface count little.
fn gi_light(world: vec3<f32>, n: vec3<f32>) -> vec4<f32> {
    if (frame.gi_more.w < 0.5) {
        return vec4<f32>(0.0);
    }
    let sp = frame.gi.w;
    let base = vec3<i32>(frame.gi.xyz);
    let dims = vec3<i32>(frame.gi_more.xyz);
    // probes sit in the middle of their cells; nudged off the surface a little
    let f = (world + n * sp * 0.2) / sp - vec3<f32>(0.5);
    let c0 = vec3<i32>(floor(f));
    let t = f - floor(f);
    var sum = vec3<f32>(0.0);
    var wsum = 0.0;
    var cover = 0.0;
    for (var k = 0; k < 8; k++) {
        let o = vec3<i32>(k & 1, (k >> 1u) & 1, (k >> 2u) & 1);
        let c = c0 + o;
        let rel = c - base;
        if (any(rel < vec3<i32>(0)) || any(rel >= dims)) {
            continue;
        }
        let wrap = ((c % dims) + dims) % dims;
        let slot = u32((wrap.z * dims.y + wrap.y) * dims.x + wrap.x);
        if (gi_probes[slot * 6u].w < 0.5) {
            continue;
        }
        let tri = select(vec3<f32>(1.0) - t, t, o == vec3<i32>(1));
        let w0 = tri.x * tri.y * tri.z;
        let d = (vec3<f32>(c) + vec3<f32>(0.5)) * sp - world;
        let facing = (dot(d / max(length(d), 1.0e-4), n) + 1.0) * 0.5;
        let w = w0 * (facing * facing + 0.05);
        sum += gi_cube(slot, n) * w;
        wsum += w;
        cover += w0;
    }
    if (wsum <= 0.0) {
        return vec4<f32>(0.0);
    }
    return vec4<f32>(sum / wsum, clamp(cover, 0.0, 1.0));
}

// The virtual texture's colour at a ground point; `lod` the size wanted (0 sharpest, from how fast uv changes).
fn vt_color(world_xy: vec2<f32>, lod: f32) -> vec4<f32> {
    let uv = clamp((world_xy - frame.vt.xy) / max(frame.vt.zw, vec2<f32>(0.001)), vec2<f32>(0.0), vec2<f32>(0.99999));
    let pages = frame.vt_more.x;
    let mips = u32(frame.vt_more.y);
    let m = min(u32(max(lod, 0.0)), mips - 1u);
    let n = max(u32(pages) >> m, 1u);
    let e = textureLoad(vt_table, vec2<u32>(uv * f32(n)), i32(m));
    if (e.a < 0.5) {
        return vec4<f32>(0.0);
    }
    let slot = vec2<f32>(round(e.r * 255.0), round(e.g * 255.0));
    let pm = u32(round(e.b * 255.0));
    let pn = f32(max(u32(pages) >> pm, 1u));
    let page = 128.0;
    // inside the page, kept half a texel from its edges (pages sit side by side in the cache)
    let local = clamp(fract(uv * pn), vec2<f32>(0.5 / page), vec2<f32>(1.0 - 0.5 / page));
    let cuv = (slot + local) / frame.vt_more.w;
    return textureSampleLevel(vt_pages, probe_samp, cuv, 0.0);
}

// Smooth noise along a line (0 to 1).
fn line_noise(x: f32, seed: f32) -> f32 {
    let i = floor(x);
    let f = fract(x);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(wear_hash(vec3<f32>(i, seed, 1.7)), wear_hash(vec3<f32>(i + 1.0, seed, 1.7)), u);
}

// The rock's broken planes: which chunk of rock this point is in (its own shade, 0 to 1), and how near the edge it
// shares with the next chunk (0 on it). `p` in chunks.
fn rock_chunk(p: vec3<f32>, seed: f32) -> vec2<f32> {
    let c = floor(p - 0.5);
    var a = 9.0;
    var b = 9.0;
    var id = vec3<f32>(0.0);
    for (var k = 0; k < 8; k++) {
        let i = c + vec3<f32>(f32(k & 1), f32((k >> 1) & 1), f32(k >> 2));
        let j = vec3<f32>(wear_hash(i + seed), wear_hash(i.yzx + seed + 3.1), wear_hash(i.zxy + seed + 7.7));
        let q = p - (i + 0.22 + 0.56 * j);
        // (chunks with flat, slanting sides, not round ones)
        let d = max(abs(q.x + q.y * 0.35), max(abs(q.y - q.x * 0.35), abs(q.z + (q.x - q.y) * 0.45) * 0.9)) + 0.25 * length(q);
        if (d < a) {
            b = a;
            a = d;
            id = i;
        } else if (d < b) {
            b = d;
        }
    }
    return vec2<f32>(wear_hash(id + seed + 11.3), b - a);
}

// A cliff face as anime paints rock seen from the side (a ground picture laid on from above can only stretch down
// a wall): big broken planes, taller than wide, each in one of a few flat shades, smaller ones breaking them up
// nearer to, a thin dark crease here and there where two meet, and slow bands of lighter and darker beds up the
// face. All by where the rock is, so nothing jumps where the face turns. `px` metres a pixel covers (each size of
// plane melts into its middle shade before it could shimmer). Near 1 on the whole, to multiply the rock's colour.
fn rock_face(w: vec3<f32>, px: f32) -> f32 {
    let bend = vec3<f32>(damp_noise(w * 0.021 + 3.7), damp_noise(w * 0.021 + 19.1), damp_noise(w * 0.017 + 41.3)) - 0.5;
    let q = w + bend * vec3<f32>(16.0, 16.0, 22.0);
    var tone = 1.0;
    var size = 24.0;
    var deep = 0.30;
    for (var k = 0; k < 3; k++) {
        let seen = 1.0 - smoothstep(0.10, 0.34, px / size);
        if (seen > 0.0) {
            let c = rock_chunk(q / vec3<f32>(size, size, size * 1.9), f32(k) * 23.0 + 5.0);
            // (three flat shades, more of them light than dark)
            let shade = select(select(0.0, 0.55, c.x > 0.26), 1.0, c.x > 0.58);
            let edge = 1.0 - smoothstep(0.0, 0.035 + 1.5 * px / size, c.y);
            let broken = smoothstep(0.42, 0.62, damp_noise(w * (2.2 / size) + 7.0 + f32(k)));
            tone *= mix(1.0, (1.0 - deep * 0.62 + deep * shade) * (1.0 - 0.20 * edge * broken), seen);
        }
        size *= 0.27;
        deep *= 0.62;
    }
    // beds of rock: slow, uneven, never a ruled line
    let zz = w.z + (damp_noise(vec3<f32>(w.xy * 0.006, 1.3)) - 0.5) * 34.0;
    let bed = damp_noise(vec3<f32>(3.1, 8.7, zz * 0.055)) * 0.65 + damp_noise(vec3<f32>(9.4, 2.2, zz * 0.19)) * 0.35;
    let mottle = 0.93 + 0.14 * damp_noise(vec3<f32>(w.xy * 0.02, w.z * 0.02));
    return tone * (0.86 + 0.28 * smoothstep(0.30, 0.70, bed)) * mottle;
}

// What a probe saw in direction d, `lod` sizes down (the faces as probes.rs's cameras drew them).
fn probe_sample(k: u32, d: vec3<f32>, lod: f32) -> vec3<f32> {
    let a = abs(d);
    var face = 0u;
    var f = vec3<f32>(1.0, 0.0, 0.0);
    var up = vec3<f32>(0.0, 0.0, 1.0);
    if (a.x >= a.y && a.x >= a.z) {
        face = select(1u, 0u, d.x > 0.0);
        f = vec3<f32>(sign(d.x), 0.0, 0.0);
    } else if (a.y >= a.z) {
        face = select(3u, 2u, d.y > 0.0);
        f = vec3<f32>(0.0, sign(d.y), 0.0);
    } else {
        face = select(5u, 4u, d.z > 0.0);
        f = vec3<f32>(0.0, 0.0, sign(d.z));
        up = vec3<f32>(0.0, 1.0, 0.0);
    }
    let r = normalize(cross(f, up));
    let u = cross(r, f);
    let kk = max(dot(d, f), 1.0e-4);
    let uv = vec2<f32>((dot(d, r) / kk + 1.0) * 0.5, (1.0 - dot(d, u) / kk) * 0.5);
    return textureSampleLevel(probe_tex, probe_samp, clamp(uv, vec2<f32>(0.002), vec2<f32>(0.998)), i32(k * 6u + face), lod).rgb;
}

// The probe lighting a point (its number, how much: fading out at the edge of its reach), or -1.
fn probe_for(world: vec3<f32>) -> vec2<f32> {
    var best = -1.0;
    var best_d = 1.0;
    for (var k = 0u; k < u32(frame.probe_count.x); k++) {
        let p = frame.probes[k];
        if (p.w > 0.0) {
            let d = distance(world, p.xyz) / p.w;
            if (d < best_d) {
                best_d = d;
                best = f32(k);
            }
        }
    }
    return vec2<f32>(best, clamp((1.0 - best_d) / 0.2, 0.0, 1.0));
}

// Is this point lit by shadowed lamp `slot` at `from`? The lamp looked six ways; use the view this point is in.
fn lamp_lit(slot: i32, bulb: vec3<f32>, world: vec3<f32>, n: vec3<f32>) -> f32 {
    let d = world - bulb;
    let a = abs(d);
    var face = 0;
    if (a.x >= a.y && a.x >= a.z) {
        face = select(1, 0, d.x > 0.0);
    } else if (a.y >= a.z) {
        face = select(3, 2, d.y > 0.0);
    } else {
        face = select(5, 4, d.z > 0.0);
    }
    let layer = slot * 6 + face;
    let p = frame.point_view_proj[layer] * vec4<f32>(world + n * 0.04, 1.0);
    if (p.w <= 0.0) {
        return 1.0;
    }
    let ndc = p.xyz / p.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    if (ndc.z > 1.0) {
        return 1.0;
    }
    let t = 1.0 / 512.0;
    var lit = 0.0;
    for (var y = 0; y < 2; y++) {
        for (var x = 0; x < 2; x++) {
            lit += textureSampleCompareLevel(lamp_shadows, shadow_sampler, clamp(uv + (vec2<f32>(f32(x), f32(y)) - 0.5) * t, vec2<f32>(0.0), vec2<f32>(1.0)), layer, ndc.z - 0.0004);
        }
    }
    return lit * 0.25;
}

// Is this point lit by a lamp whose shadow is in the many-lamp atlas (its first view `first`)? A lamp shining all
// round has six views (the one this point is in is used); a view not drawn yet counts as lit.
fn atlas_lit(first: i32, bulb: vec3<f32>, world: vec3<f32>, n: vec3<f32>) -> f32 {
    var k = first;
    if (atlas_views[first].info.w > 1.5) {
        let d = world - bulb;
        let a = abs(d);
        if (a.x >= a.y && a.x >= a.z) {
            k = first + select(1, 0, d.x > 0.0);
        } else if (a.y >= a.z) {
            k = first + select(3, 2, d.y > 0.0);
        } else {
            k = first + select(5, 4, d.z > 0.0);
        }
    }
    let v = atlas_views[k];
    if (v.info.y < 0.5) {
        return 1.0;
    }
    let t = v.info.z;
    let p = v.view_proj * vec4<f32>(world + n * max(0.03, t * 6.0), 1.0);
    if (p.w <= 0.0) {
        return 1.0;
    }
    let ndc = p.xyz / p.w;
    if (ndc.z > 1.0 || abs(ndc.x) > 1.0 || abs(ndc.y) > 1.0) {
        return 1.0;
    }
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    var lit = 0.0;
    for (var y = 0; y < 2; y++) {
        for (var x = 0; x < 2; x++) {
            let at = clamp(uv + (vec2<f32>(f32(x), f32(y)) - 0.5) * t, vec2<f32>(t * 0.5), vec2<f32>(1.0 - t * 0.5));
            lit += textureSampleCompareLevel(lamp_atlas, shadow_sampler, at, i32(v.info.x + 0.5), ndc.z - 0.0005);
        }
    }
    return lit * 0.25;
}

// Is this point lit by spot light shadow `layer`? (2 x 2 samples for a soft edge.)
fn spot_lit(layer: i32, world: vec3<f32>, n: vec3<f32>) -> f32 {
    let p = frame.spot_view_proj[layer] * vec4<f32>(world + n * 0.03, 1.0);
    if (p.w <= 0.0) {
        return 1.0;
    }
    let ndc = p.xyz / p.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0 || ndc.z > 1.0) {
        return 1.0;
    }
    let t = 1.0 / 1024.0;
    var lit = 0.0;
    for (var y = 0; y < 2; y++) {
        for (var x = 0; x < 2; x++) {
            lit += textureSampleCompareLevel(spot_shadows, shadow_sampler, uv + (vec2<f32>(f32(x), f32(y)) - 0.5) * t, layer, ndc.z - 0.0005);
        }
    }
    return lit * 0.25;
}
@group(1) @binding(0) var<uniform> object: Object;
@group(1) @binding(1) var base_tex: texture_2d<f32>;
@group(1) @binding(2) var base_sampler: sampler;
@group(1) @binding(3) var normal_tex: texture_2d<f32>;
@group(1) @binding(4) var metal_rough_tex: texture_2d<f32>;
@group(1) @binding(5) var glow_tex: texture_2d<f32>;
@group(1) @binding(7) var height_tex: texture_2d<f32>;
@group(1) @binding(8) var ground_color_tex: texture_2d<f32>;
@group(1) @binding(9) var ground_height_tex: texture_2d<f32>;
@group(1) @binding(10) var occlusion_tex: texture_2d<f32>;

// Close-up depth: the view traced down into the height map (white high) until it meets the surface, so stones stand
// up and hide what's behind them as you move (parallax occlusion; Iron Horizon's ballast and cobbles).
fn relief_uv(uv: vec2<f32>, v: vec3<f32>, n: vec3<f32>, dp1: vec3<f32>, dp2: vec3<f32>, duv1: vec2<f32>, duv2: vec2<f32>, depth: f32) -> vec2<f32> {
    let dp2perp = cross(dp2, n);
    let dp1perp = cross(n, dp1);
    let t = dp2perp * duv1.x + dp1perp * duv2.x;
    let b = -(dp2perp * duv1.y + dp1perp * duv2.y);
    let scale = inverseSqrt(max(max(dot(t, t), dot(b, b)), 1e-34));
    // The view in the surface's own directions, and how far the picture moves for 1 m of depth.
    let tt = t * scale;
    let bb = b * scale;
    let vt = vec3<f32>(dot(v, tt), dot(v, bb), max(dot(v, n), 0.08));
    let uv_per_m = (length(duv1) + length(duv2)) / max(length(dp1) + length(dp2), 1e-6);
    let steps = 24.0;
    let shift = vec2<f32>(vt.x, -vt.y) / vt.z * depth * uv_per_m / steps;
    var cur = uv;
    var layer = 0.0;
    var h = 1.0 - textureSampleLevel(height_tex, base_sampler, cur, 0.0).r;
    var prev_h = h;
    var prev = cur;
    for (var k = 0; k < 24; k = k + 1) {
        if (layer >= h) { break; }
        prev = cur;
        prev_h = h - layer;
        cur = cur - shift;
        layer = layer + 1.0 / steps;
        h = 1.0 - textureSampleLevel(height_tex, base_sampler, cur, 0.0).r;
    }
    // between the last two steps, where it crossed
    let after = h - layer;
    let f = clamp(prev_h / max(prev_h - after, 1e-5), 0.0, 1.0);
    return mix(prev, cur, f);
}

// Bumps from a normal map, without stored tangents: the surface's directions worked out from how the position and
// the texture coordinates change across the screen.
fn bumped(n: vec3<f32>, p: vec3<f32>, uv: vec2<f32>, dp1: vec3<f32>, dp2: vec3<f32>, duv1: vec2<f32>, duv2: vec2<f32>, tn: vec3<f32>) -> vec3<f32> {
    let dp2perp = cross(dp2, n);
    let dp1perp = cross(n, dp1);
    let t = dp2perp * duv1.x + dp1perp * duv2.x;
    // glTF's texture coordinates run downwards, so the second direction is flipped.
    let b = -(dp2perp * duv1.y + dp1perp * duv2.y);
    // (never cut off by a floor meant for zero: close up, a pixel's steps are millionths, and bumps used to vanish)
    let scale = inverseSqrt(max(max(dot(t, t), dot(b, b)), 1e-34));
    return normalize(t * scale * tn.x + b * scale * tn.y + n * tn.z);
}

// What a material's own shader gets and gives back (`hearth_surface`).
struct Surface {
    albedo: vec3<f32>,
    alpha: f32,
    rough: f32,
    metallic: f32,
    emissive: vec3<f32>,
    normal: vec3<f32>,
    world: vec3<f32>,
    uv: vec2<f32>,
    time: f32,
};

// HEARTH_SURFACE_BEGIN (a material shader's own hearth_surface goes here)
fn hearth_surface(s: Surface) -> Surface {
    return s;
}
// HEARTH_SURFACE_END

// i0..i3: where this copy is (instancing; one copy at the object's own place for everything else).
struct VIn { @location(0) pos: vec3<f32>, @location(1) normal: vec3<f32>, @location(2) uv: vec2<f32>, @location(3) joints: vec4<u32>, @location(4) weights: vec4<f32>, @location(5) i0: vec4<f32>, @location(6) i1: vec4<f32>, @location(7) i2: vec4<f32>, @location(8) i3: vec4<f32> };
fn copy_place(v: VIn) -> mat4x4<f32> {
    // A crowd copy keeps its animation (or its impostor picture) in the spare corners: read as zero here.
    return mat4x4<f32>(vec4<f32>(v.i0.xyz, 0.0), vec4<f32>(v.i1.xyz, 0.0), vec4<f32>(v.i2.xyz, 0.0), vec4<f32>(v.i3.xyz, 1.0));
}
struct Bones { m: array<mat4x4<f32>, 256> };
@group(1) @binding(6) var<uniform> bones: Bones;

// A picture's colour in the person's own colours: hair, eyes, skin and cloth of one picture worn in any colour, by
// everyone in a crowd differently. A crowd's colours are rows under their baked clips: 8 for each person.
const LUMA: vec3<f32> = vec3<f32>(0.2126, 0.7152, 0.0722);
fn dyed(tex: vec4<f32>, who: u32) -> vec3<f32> {
    if (object.dye.w < 0.5) {
        return tex.rgb;
    }
    var how = u32(object.dye.w + 0.5);
    var to = object.dye_to.rgb;
    var slot = u32(object.dye_to.x + 0.5);
    if (how == 4u) {
        // a far figure: each triangle's alpha says which colour (1: none), its picture's already set against it
        slot = u32((1.0 - tex.a) * 255.0 / 16.0 + 0.5);
        if (slot == 0u) {
            return tex.rgb;
        }
        slot = slot - 1u;
    }
    if (object.dye_to.w > -0.5) {
        if (who == 0u) {
            return tex.rgb;
        }
        let wide = textureDimensions(anim_tex).x;
        let at = (who - 1u) * 8u + slot;
        to = textureLoad(anim_tex, vec2<i32>(i32(at % wide), i32(object.dye_to.w + 0.5) + i32(at / wide)), 0).rgb;
    }
    if (how == 4u) {
        return to * tex.rgb * 2.5;
    }
    let was = max(object.dye.rgb, vec3<f32>(1.0e-3));
    if (how == 2u) {
        return tex.rgb * to / was;
    }
    let l = dot(tex.rgb, LUMA);
    let r = l / max(dot(was, LUMA), 1.0e-3);
    let to_l = dot(to, LUMA);
    if (how == 1u) {
        let base = to * r;
        let over = min(max(to_l * r - 1.0, 0.0) / max(to_l, 0.05), 1.0);
        return base + max(vec3<f32>(1.0) - base, vec3<f32>(0.0)) * over * 0.8;
    }
    // cloth: white linen, gold thread and leather stay as they are
    let hi = max(tex.r, max(tex.g, tex.b));
    let sat = (hi - min(tex.r, min(tex.g, tex.b))) / max(hi, 1.0e-3);
    let white = smoothstep(0.42, 0.62, l) * (1.0 - smoothstep(0.25, 0.45, sat));
    let g = tex.g / max(tex.r, 1.0e-3);
    let gold = smoothstep(0.5, 0.65, sat) * smoothstep(0.28, 0.36, g) * (1.0 - smoothstep(0.8, 0.88, g)) * step(tex.b, tex.g) * smoothstep(0.05, 0.12, l);
    return mix(to * clamp(r, 0.12, 2.4), tex.rgb, max(white, gold));
}

// Where a vertex's bones have moved it (or as it is, for things that don't bend).
fn bone_matrix(j: vec4<u32>, w: vec4<f32>) -> mat4x4<f32> {
    if (object.params.w < 0.5) {
        return mat4x4<f32>(vec4<f32>(1.0, 0.0, 0.0, 0.0), vec4<f32>(0.0, 1.0, 0.0, 0.0), vec4<f32>(0.0, 0.0, 1.0, 0.0), vec4<f32>(0.0, 0.0, 0.0, 1.0));
    }
    return bones.m[min(j.x, 255u)] * w.x + bones.m[min(j.y, 255u)] * w.y + bones.m[min(j.z, 255u)] * w.z + bones.m[min(j.w, 255u)] * w.w;
}

// Animated crowds (crowd.rs): every frame of every clip baked into a picture, a row a frame, three texels a bone
// (the rows of its 3x4 matrix). Each copy says which clip, how fast and from when in its place's spare corners:
// i0.w the clip's first row, i1.w its frames (+ speed / 4), i2.w its start (s). Two frames are mixed for smoothness.
@group(1) @binding(11) var anim_tex: texture_2d<f32>;
const BAKE_FPS: f32 = 30.0;
fn baked_bone(bone: u32, row: i32) -> mat4x4<f32> {
    let x = i32(min(bone, 2729u)) * 3;
    let r0 = textureLoad(anim_tex, vec2<i32>(x, row), 0);
    let r1 = textureLoad(anim_tex, vec2<i32>(x + 1, row), 0);
    let r2 = textureLoad(anim_tex, vec2<i32>(x + 2, row), 0);
    return mat4x4<f32>(vec4<f32>(r0.x, r1.x, r2.x, 0.0), vec4<f32>(r0.y, r1.y, r2.y, 0.0), vec4<f32>(r0.z, r1.z, r2.z, 0.0), vec4<f32>(r0.w, r1.w, r2.w, 1.0));
}
fn baked_skin(v: VIn, time: f32) -> mat4x4<f32> {
    let first = i32(v.i0.w + 0.5);
    let frames = max(floor(v.i1.w + 0.001), 1.0);
    let speed = clamp(v.i1.w - floor(v.i1.w + 0.001), 0.0, 1.0) * 4.0;
    let f = (time * speed + v.i2.w) * BAKE_FPS;
    let fm = f - floor(f / frames) * frames;
    let a = i32(floor(fm)) % i32(frames);
    let b = (a + 1) % i32(frames);
    let k = fm - floor(fm);
    var j = v.joints;
    var w = v.weights;
    var m = mat4x4<f32>(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0));
    for (var n = 0; n < 4; n = n + 1) {
        if (w[n] > 0.0) {
            let one = baked_bone(j[n], first + a) * (1.0 - k) + baked_bone(j[n], first + b) * k;
            m = m + one * w[n];
        }
    }
    return m;
}
// The bones for this vertex: its own (a character), its copy's baked clip (a crowd), or none (an impostor too).
fn skin_matrix(v: VIn) -> mat4x4<f32> {
    if (object.params.w > 2.5) {
        return mat4x4<f32>(vec4<f32>(1.0, 0.0, 0.0, 0.0), vec4<f32>(0.0, 1.0, 0.0, 0.0), vec4<f32>(0.0, 0.0, 1.0, 0.0), vec4<f32>(0.0, 0.0, 0.0, 1.0));
    }
    if (object.params.w > 1.5) {
        return baked_skin(v, frame.wind.w);
    }
    return bone_matrix(v.joints, v.weights);
}
// An impostor (a far crowd copy, a flat card): its picture is one cell of the atlas (i0.w the cell, i1.w across,
// i2.w down).
fn impostor_uv(v: VIn) -> vec2<f32> {
    if (object.params.w < 2.5) {
        return v.uv;
    }
    let cols = max(v.i1.w, 1.0);
    let rows = max(v.i2.w, 1.0);
    let cell = floor(v.i0.w + 0.5);
    let cx = cell - floor(cell / cols) * cols;
    let cy = floor(cell / cols);
    return (vec2<f32>(cx, cy) + clamp(v.uv, vec2<f32>(0.0), vec2<f32>(1.0))) / vec2<f32>(cols, rows);
}

struct VOut {
    @builtin(position) @invariant clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    // where it is now and was last frame on screen (without jitter): its movement, for motion blur
    @location(3) now_clip: vec4<f32>,
    @location(4) was_clip: vec4<f32>,
    // which person of a crowd this is, from 1 (their own colours, `dyed`)
    @location(5) @interpolate(flat) who: u32,
    // a copy's own colour (houses in one street): 1 for all else
    @location(6) @interpolate(flat) own: vec3<f32>,
};

@vertex
fn vs_main(v: VIn) -> VOut {
    var o: VOut;
    let b = skin_matrix(v);
    let place = copy_place(v);
    // (its shape first, about its own middle, and only then out to where it stands: a mile or two from the world's middle
    // the numbers are too coarse to tell a coat from its lining, so what's seen is worked out from the camera, not from there)
    let whole = place * object.model;
    let shape = (whole * vec4<f32>((b * vec4<f32>(v.pos, 1.0)).xyz, 0.0)).xyz;
    let stands = vec4<f32>(shape + whole[3].xyz, 1.0);
    var w = stands;
    // Grass, crops and trees sway in the wind: more the higher up (from the copy's foot), each copy in its own time.
    if (object.motion.x > 0.0) {
        let foot = whole[3].xyz;
        let up = max(w.z - foot.z, 0.0);
        let gust = 0.65 + 0.35 * sin(frame.wind.w * 1.7 + foot.x * 0.37 + foot.y * 0.53) + 0.15 * sin(frame.wind.w * 4.3 + foot.x * 1.3);
        w = vec4<f32>(w.xy + frame.wind.xy * object.motion.x * up * up * gust, w.z, w.w);
    }
    let wn = (place * (object.normal * b * vec4<f32>(v.normal, 0.0))).xyz;
    // Displaced up close (its finer mesh): pushed in where the height map is low, by the material's depth.
    if (object.scatter.w > 0.5 && object.relief.y > 0.5) {
        let n = normalize(wn);
        let duv = surface_uv(v.uv, w.xyz, n);
        let hgt = textureSampleLevel(height_tex, base_sampler, duv, 0.0).r;
        w = vec4<f32>(w.xyz + n * (hgt - 1.0) * object.relief.x, 1.0);
    }
    o.world = w.xyz;
    let from_eye = shape + (whole[3].xyz - frame.camera.xyz) + (w.xyz - stands.xyz);
    o.clip = frame.view_proj * vec4<f32>(from_eye, 0.0) + frame.view_proj * vec4<f32>(frame.camera.xyz, 1.0);
    // (lying on another surface: only its depth is nearer, not its place in the picture)
    o.clip.z += (o.clip.z - o.clip.w) * object.ground_z.z;
    o.normal = wn;
    o.uv = impostor_uv(v);
    o.who = u32(max(v.i3.w - 0.5, 0.0));
    o.own = select(vec3<f32>(1.0), vec3<f32>(v.i0.w, v.i1.w, v.i2.w), v.i3.w < -0.5);
    o.now_clip = frame.plain_view_proj * w;
    let was = place * object.prev_model * b * vec4<f32>(v.pos, 1.0);
    o.was_clip = frame.prev_view_proj * vec4<f32>(was.xyz + (w.xyz - stands.xyz), 1.0);
    return o;
}

// The depth pass also notes each surface's facing and how shiny it is (for reflections).
struct Prepass { @location(0) surface: vec4<f32>, @location(1) tint: vec4<f32>, @location(2) velocity: vec2<f32> };

@fragment
fn fs_prepass(i: VOut, @builtin(front_facing) facing: bool) -> Prepass {
    let suv = surface_uv(i.uv, i.world, normalize(i.normal));
    let mr = textureSample(metal_rough_tex, base_sampler, suv);
    let tex = textureSample(base_tex, base_sampler, suv);
    if (object.motion.y > 0.0 && tex.a * object.color.a < object.motion.y) {
        discard;
    }
    var metallic = clamp(object.params.x * mr.b, 0.0, 1.0);
    let rough = clamp(object.params.y * mr.g, 0.0, 1.0);
    let shine = mix(0.04, 1.0, metallic) * pow(1.0 - rough, 3.0);
    var o: Prepass;
    o.surface = vec4<f32>(normalize(i.normal) * select(-1.0, 1.0, facing), shine);
    // a toon surface drawn without ink lines (the painted background): marked by a shine below zero
    if (u32(object.kind.x + 0.5) == 6u && object.kind.y < 0.5) {
        o.surface.w = -1.0;
    }
    // The surface's colour and how metal it is: metals colour their reflections, and light bouncing off walls
    // takes the colour of what it lands on.
    o.tint = vec4<f32>(object.color.rgb * i.own * dyed(tex, i.who), metallic);
    // how far it moved on screen since last frame (screen fractions, y down like the picture)
    let now = i.now_clip.xy / max(i.now_clip.w, 1.0e-4);
    let was = i.was_clip.xy / max(i.was_clip.w, 1.0e-4);
    o.velocity = vec2<f32>(now.x - was.x, was.y - now.y) * 0.5;
    return o;
}

// The sun's view, for the shadow map.
struct ShadowOut { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32> };
@vertex
fn vs_shadow(v: VIn) -> ShadowOut {
    var o: ShadowOut;
    o.pos = frame.light_view_proj * copy_place(v) * object.model * skin_matrix(v) * vec4<f32>(v.pos, 1.0);
    o.uv = impostor_uv(v);
    return o;
}

// Cut-out materials (leaves, needles, grass cards) cast the shadow of what's drawn, not of their whole cards.
@fragment
fn fs_shadow(i: ShadowOut) {
    let a = textureSample(base_tex, base_sampler, i.uv).a * object.color.a;
    if (object.motion.y > 0.0 && a < object.motion.y) {
        discard;
    }
}

const PI: f32 = 3.14159265;

fn d_ggx(nh: f32, a: f32) -> f32 {
    let a2 = a * a;
    // never 0 / 0 (a mirror-smooth surface seen exactly along its shine)
    let d = max(nh * nh * (a2 - 1.0) + 1.0, 1.0e-4);
    return a2 / (PI * d * d);
}

fn g_smith(nv: f32, nl: f32, r: f32) -> f32 {
    let k = (r + 1.0) * (r + 1.0) / 8.0;
    return (nv / (nv * (1.0 - k) + k)) * (nl / (nl * (1.0 - k) + k));
}

// Cloth and strands: the way the threads (or the hair) run at this pixel, worked out in fs_main from how the picture
// coordinates lie on the surface (along them: v), and a strand's own shift of its shine.
var<private> thread_dir: vec3<f32>;
var<private> thread_shift: f32;
// (skin: its facing without pores and creases, and how thin it is here)
var<private> skin_round: vec3<f32>;
var<private> skin_thin: f32;
var<private> skin_dark: f32;
// (a tube or panel: the way to its middle, for what it lights evenly; its shine sits elsewhere on it. w: in use)
var<private> lamp_way: vec4<f32>;
fn lit_from(l: vec3<f32>) -> vec3<f32> {
    return select(l, lamp_way.xyz, lamp_way.w > 0.5);
}

// Cloth: threads. Silky cloth's shine is narrow along its threads and wide across them (GGX, stretched); fuzz (wool,
// velvet, cotton's down) glows toward the edges (Charlie sheen); thin cloth lets some light through from behind.
fn shade_cloth(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, h: vec3<f32>, radiance: vec3<f32>, albedo: vec3<f32>, metallic: f32, rough: f32, spread: f32) -> vec3<f32> {
    let nl_raw = dot(n, lit_from(l));
    let nl = max(dot(n, l), 0.0);
    let nv = max(dot(n, v), 0.02);
    let nh = max(dot(n, h), 0.0);
    let silky = object.kind.y;
    let a = rough * rough;
    let t = normalize(thread_dir - n * dot(thread_dir, n) + vec3<f32>(1.0e-5, 0.0, 0.0));
    let b = cross(n, t);
    let at = clamp(a * (1.0 - 0.75 * silky) + spread * 0.5, 0.01, 1.0);
    let ab = clamp(a * (1.0 + 0.9 * silky) + spread * 0.5, 0.01, 1.0);
    let th = dot(t, h);
    let bh = dot(b, h);
    let q = th * th / (at * at) + bh * bh / (ab * ab) + nh * nh;
    let keep = (a * a * (1.0 - 0.75 * silky) * (1.0 + 0.9 * silky)) / max(at * ab, 1.0e-4);
    let d = min(keep, 1.0) / (PI * at * ab * max(q * q, 1.0e-4));
    // threads shine in their own colour a little (dyed fibre), metal thread wholly
    let f0 = mix(mix(vec3<f32>(0.04), albedo * 0.35 + vec3<f32>(0.03), silky * 0.8), albedo, metallic);
    let f = f0 + (vec3<f32>(1.0) - f0) * pow(1.0 - clamp(dot(h, v), 0.0, 1.0), 5.0);
    let spec = d * g_smith(nv, max(nl, 0.0001), rough) * f / (4.0 * nv * max(nl, 0.0001));
    // fuzz
    let sr = 0.38;
    let sin_h = sqrt(max(1.0 - nh * nh, 0.0));
    let charlie = (2.0 + 1.0 / sr) * pow(sin_h, 1.0 / sr) / (2.0 * PI);
    let fuzz = object.scatter.rgb * charlie / (4.0 * (nl + nv - nl * nv) + 0.0001);
    // the light a thread field spreads: a soft turn into shadow, tinted by the cloth
    let wrap = 0.18 * (1.0 - silky);
    let soft = max((nl_raw + wrap) / ((1.0 + wrap) * (1.0 + wrap)), 0.0);
    let kd = (vec3<f32>(1.0) - f) * (1.0 - metallic);
    let through = object.motion.z * max(-nl_raw, 0.0) * 0.8;
    return (kd * albedo / PI * (soft + through) + (spec + fuzz) * nl) * radiance;
}

// Strands of hair (after Marschner): a white shine shifted toward the root, a second in the hair's own colour shifted
// toward the tip and broken into glints, light glowing through thin hair from behind, and light that has bounced
// among the strands. `n` is which way the head of hair faces here, thread_dir the way the strand runs.
fn shade_strand(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, h: vec3<f32>, radiance: vec3<f32>, albedo: vec3<f32>, rough: f32, spread: f32) -> vec3<f32> {
    let t = normalize(thread_dir);
    let wide = spread * 0.35;
    let t1 = normalize(t - n * (0.10 + thread_shift * 0.10));
    let t2 = normalize(t + n * (0.16 + thread_shift * 0.22));
    let s1 = dot(t1, h);
    let s2 = dot(t2, h);
    let r1 = rough * 0.55 + wide;
    let r2 = rough * 1.05 + wide;
    let m1 = exp(-s1 * s1 / (2.0 * r1 * r1)) / (r1 * 2.5066);
    let m2 = exp(-s2 * s2 / (2.0 * r2 * r2)) / (r2 * 2.5066);
    let tl = dot(t, l);
    let sin_l = sqrt(max(1.0 - tl * tl, 0.0));
    let ndl = dot(n, lit_from(l));
    // the hair in front of a strand shades it: only what faces the light shines
    let face = smoothstep(-0.25, 0.45, ndl);
    let fr = 0.045 + 0.95 * pow(1.0 - clamp(dot(h, v), 0.0, 1.0), 5.0);
    let glint = 0.55 + 0.9 * thread_shift * thread_shift;
    let tint = pow(max(albedo, vec3<f32>(0.001)), vec3<f32>(0.6));
    let body = max((ndl + 0.45) / 2.1, 0.0) * sin_l;
    let back = pow(max(dot(-v, l), 0.0), 6.0) * object.motion.z;
    return (vec3<f32>(m1 * fr * 0.24) * face + tint * m2 * 0.115 * glint * face + albedo / PI * body * 1.15 + tint * albedo * back * 0.9) * radiance * mix(1.0, sin_l, 0.4);
}

// Skin seen closer than any picture is sharp: the real grain of it, worked out where it's looked at. Pores and the fine
// lines that run between them, as a height in millimetres, `q` in millimetres over the skin.
fn skin_hash(p: vec2<f32>) -> vec3<f32> {
    let q = vec3<f32>(dot(p, vec2<f32>(127.1, 311.7)), dot(p, vec2<f32>(269.5, 183.3)), dot(p, vec2<f32>(419.2, 371.9)));
    return fract(sin(q) * 43758.5453);
}
fn skin_cells(q: vec2<f32>) -> vec2<f32> {
    // the nearest two cell middles: how far the nearest is, and how near the line between them is
    let c = floor(q);
    var a = 9.0;
    var b = 9.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let i = c + vec2<f32>(f32(x), f32(y));
            let h = skin_hash(i);
            let d = distance(q, i + 0.15 + 0.7 * h.xy) ;
            if (d < a) {
                b = a;
                a = d;
            } else if (d < b) {
                b = d;
            }
        }
    }
    return vec2<f32>(a, b - a);
}
fn skin_grain(q: vec2<f32>) -> f32 {
    let big = skin_cells(q / 0.62);
    let small = skin_cells(vec2<f32>(q.x * 0.9 + q.y * 0.3, q.y - q.x * 0.2) / 0.27 + 7.3);
    // soft little pillows with creases between them, a pit where the larger ones meet a hair
    return 0.030 * smoothstep(0.0, 0.42, big.y) - 0.045 * (1.0 - smoothstep(0.04, 0.24, big.x)) + 0.013 * smoothstep(0.0, 0.40, small.y);
}

// Living skin. Light sinks in and comes out a little way off, red the furthest, so each colour is spread by its own
// width and sees its own share of the pores (red almost none); two shines, a broad soft one and a tighter one from the
// oil on top; thin places (ears, nostrils, fingers) glow red with a light behind them; pale down catches grazing light.
fn shade_skin(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, h: vec3<f32>, radiance: vec3<f32>, albedo: vec3<f32>, rough: f32, spread: f32) -> vec3<f32> {
    let round = skin_round;
    let from_lamp = lit_from(l);
    let lr = dot(normalize(mix(n, round, 0.60)), from_lamp);
    let lg = dot(normalize(mix(n, round, 0.25)), from_lamp);
    let lb = dot(n, from_lamp);
    let w = vec3<f32>(0.22, 0.12, 0.08);
    let soaked = clamp((vec3<f32>(lr, lg, lb) + w) / ((vec3<f32>(1.0) + w) * (vec3<f32>(1.0) + w)), vec3<f32>(0.0), vec3<f32>(1.0));
    let nl = max(dot(n, l), 0.0);
    let nv = clamp(dot(n, v), 0.0001, 1.0);
    let nh = max(dot(n, h), 0.0);
    // (the down and cells of real skin break the mirror at its edges: it never gets as bright as glass)
    let f = 0.028 + 0.45 * pow(1.0 - clamp(dot(h, v), 0.0, 1.0), 5.0);
    let a1 = clamp(rough * rough, 0.01, 1.0);
    let a2 = clamp(rough * rough * 0.36, 0.01, 1.0);
    let w1 = clamp(a1 + spread * 0.5, 0.0, 1.0);
    let w2 = clamp(a2 + spread * 0.5, 0.0, 1.0);
    let lobes = d_ggx(nh, w1) * (a1 / w1) * (a1 / w1) * 0.84 + d_ggx(nh, w2) * (a2 / w2) * (a2 / w2) * 0.16;
    let shine = lobes * g_smith(nv, max(nl, 0.0001), rough) * f / (4.0 * nv * max(nl, 0.0001)) * (0.4 + 2.0 * object.kind.y);
    let down = pow(1.0 - nv, 3.0) * 0.30 * object.kind.y;
    let behind = pow(clamp(dot(v, -normalize(from_lamp + round * 0.4)), 0.0, 1.0), 3.0) + 0.35 * clamp(-dot(round, from_lamp), 0.0, 1.0);
    let glow = object.scatter.rgb * behind * skin_thin * object.motion.z * 0.55;
    return ((1.0 - f) * albedo / PI * soaked + vec3<f32>(shine * nl) + albedo * down * nl + glow * albedo / PI) * radiance;
}

fn shade(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, radiance: vec3<f32>, albedo: vec3<f32>, metallic: f32, rough: f32) -> vec3<f32> {
    return shade_wide(n, v, l, radiance, albedo, metallic, rough, 0.0);
}

// The same, for a ball of light `spread` wide as seen from here (its radius over its distance): the shine is
// widened to the lamp's size and kept to the same total brightness (Karis's sphere lights).
fn shade_wide(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, radiance: vec3<f32>, albedo: vec3<f32>, metallic: f32, rough: f32, spread: f32) -> vec3<f32> {
    // v + l is zero when the light is exactly behind the eye's line: no half vector (it was NaN)
    let hv = v + l;
    let h = select(n, hv / sqrt(max(dot(hv, hv), 1.0e-12)), dot(hv, hv) > 1.0e-12);
    let kind = u32(object.kind.x + 0.5);
    if (kind == 4u) {
        // Hair (Kajiya-Kay): n is the strand's direction; light wraps round it, the shine runs along it (a white
        // one shifted toward the root, a coloured one toward the tip).
        let t = n;
        let tl = dot(t, l);
        let diffuse = sqrt(max(1.0 - tl * tl, 0.0));
        let t1 = normalize(t + vec3<f32>(0.0, 0.0, 0.08));
        let t2 = normalize(t - vec3<f32>(0.0, 0.0, 0.12));
        let th1 = dot(t1, h);
        let th2 = dot(t2, h);
        let e = mix(300.0, 20.0, rough);
        let spec1 = pow(sqrt(max(1.0 - th1 * th1, 0.0)), e);
        let spec2 = pow(sqrt(max(1.0 - th2 * th2, 0.0)), e * 0.4) * 0.5;
        // light through the strands: a lamp behind the hair lights it from the far side, tinted by the hair
        let through = pow(max(dot(-v, l), 0.0), 4.0) * 0.6;
        return (albedo / PI * diffuse * 0.7 + vec3<f32>(spec1 * 0.15) + albedo * spec2 * 0.25 + albedo * through) * radiance;
    }
    if (kind == 7u) {
        return shade_cloth(n, v, l, h, radiance, albedo, metallic, rough, spread);
    }
    if (kind == 8u) {
        return shade_strand(n, v, l, h, radiance, albedo, rough, spread);
    }
    if (kind == 2u && object.kind.y > 0.0) {
        return shade_skin(n, v, l, h, radiance, albedo, rough, spread);
    }
    let nl = max(dot(n, l), 0.0);
    let nv = clamp(dot(n, v), 0.0001, 1.0);
    let nh = max(dot(n, h), 0.0);
    let f0 = mix(vec3<f32>(0.04), albedo, metallic);
    let f = f0 + (vec3<f32>(1.0) - f0) * pow(1.0 - clamp(dot(h, v), 0.0, 1.0), 5.0);
    let a = rough * rough;
    let wide = clamp(a + spread * 0.5, 0.0, 1.0);
    let keep = (a / max(wide, 0.0001)) * (a / max(wide, 0.0001));
    let spec = d_ggx(nh, wide) * keep * g_smith(nv, nl, rough) * f / (4.0 * nv * max(nl, 0.0001));
    let kd = (vec3<f32>(1.0) - f) * (1.0 - metallic);
    let even = max(dot(n, lit_from(l)), 0.0);
    var lit = (kd * albedo / PI * even + spec * nl) * radiance;
    if (kind == 2u) {
        // Skin: light soaks in and comes out past the shadow's edge, reddened (wrapped lighting).
        let wrap = 0.5;
        let soaked = max((dot(n, lit_from(l)) + wrap) / (1.0 + wrap), 0.0) - even;
        lit += kd * albedo / PI * object.scatter.rgb * max(soaked, 0.0) * radiance;
    }
    if ((kind == 1u || kind == 3u) && object.kind.y > 0.0) {
        // A clear coat (enhanced, the eye's cornea): a second glossy layer on top.
        let cc_a = 0.05;
        let fc = 0.04 + 0.96 * pow(1.0 - clamp(dot(h, v), 0.0, 1.0), 5.0);
        let cc = d_ggx(nh, max(cc_a, spread * 0.5)) * g_smith(nv, nl, 0.2) * fc / (4.0 * nv * max(nl, 0.0001));
        lit = lit * (1.0 - fc * object.kind.y) + vec3<f32>(cc * object.kind.y) * radiance * nl;
    }
    return lit;
}

// The lamps past the first MAX_LIGHTS: only the ones listed for this pixel's cluster.
fn cluster_lamps(world: vec3<f32>, clip: vec2<f32>, n: vec3<f32>, v: vec3<f32>, albedo: vec3<f32>, metallic: f32, rough: f32) -> vec3<f32> {
    var c = vec3<f32>(0.0);
    if (frame.cluster_more.w > 0.5) {
        let near = frame.cluster.w;
        let far = frame.cluster_more.x;
        let z = dot(world - frame.camera.xyz, frame.cluster.xyz);
        var slice = 0u;
        if (z > near) {
            slice = u32(clamp(floor(log(z / near) / log(far / near) * 24.0), 0.0, 23.0));
        }
        let tx = min(u32(clip.x / frame.cluster_more.y * 16.0), 15u);
        let ty = min(u32(clip.y / frame.cluster_more.z * 9.0), 8u);
        let range = cluster_ranges[(slice * 9u + ty) * 16u + tx];
        for (var j = 0u; j < range.y; j++) {
            c += lamp_light(cluster_lights[cluster_items[range.x + j]], world, n, v, albedo, metallic, rough);
        }
    }
    return c;
}

fn lamp_light(lt: Light, world: vec3<f32>, n: vec3<f32>, v: vec3<f32>, albedo: vec3<f32>, metallic: f32, rough: f32) -> vec3<f32> {
    // A ball lights from its middle; a tube or panel from its nearest point, its shine from where the
    // reflection meets it; a panel shines only from its front (its -Z, like a spot).
    var near = lt.pos_range.xyz;
    var shine = lt.pos_range.xyz;
    var front = 1.0;
    if (lt.along.w > 0.5 && lt.spot_more.y < 0.5) {
        let r = reflect(-v, n);
        if (lt.along.w < 1.5) {
            let a = lt.pos_range.xyz - lt.along.xyz;
            let b = lt.pos_range.xyz + lt.along.xyz;
            near = segment_nearest(a, b, world);
            shine = segment_near_ray(a, b, world, r);
        } else {
            near = panel_clamp(lt.pos_range.xyz, lt.along.xyz, lt.across.xyz, world);
            shine = panel_near_ray(lt.pos_range.xyz, lt.along.xyz, lt.across.xyz, world, r);
            let facing = -normalize(cross(lt.along.xyz, lt.across.xyz));
            front = smoothstep(-0.05, 0.15, dot(normalize(world - near), facing));
        }
    }
    let d = near - world;
    let dist = length(d);
    let range = lt.pos_range.w;
    // a ball of light is never brighter than at its own surface (a big soft lamp doesn't burn a white spot into
    // what passes close to it)
    var fall = pow(clamp(1.0 - pow(dist / range, 4.0), 0.0, 1.0), 2.0) / max(dist * dist, max(0.01, lt.color.w * lt.color.w));
    if (lt.spot_more.y > 0.5) {
        // A spot: full inside the inner angle, fading to nothing at the outer one.
        let along = dot(-d / max(dist, 0.0001), lt.spot.xyz);
        fall *= smoothstep(lt.spot.w, lt.spot_more.x, along);
        if (lt.spot_more.z > 0.5) {
            fall *= spot_lit(i32(lt.spot_more.z) - 1, world, n);
        }
    } else if (lt.spot_more.w > 0.5) {
        fall *= lamp_lit(i32(lt.spot_more.w) - 1, lt.pos_range.xyz, world, n);
    }
    if (lt.across.w > 0.5 && fall > 0.0) {
        fall *= atlas_lit(i32(lt.across.w) - 1, lt.pos_range.xyz, world, n);
    }
    let to_shine = shine - world;
    if (lt.along.w > 0.5 && lt.spot_more.y < 0.5) {
        lamp_way = vec4<f32>(normalize(mix(near, lt.pos_range.xyz, 0.5) - world), 1.0);
    }
    let c = shade_wide(n, v, to_shine / max(length(to_shine), 0.0001), lt.color.rgb * fall * front, albedo, metallic, rough, clamp(lt.color.w / max(dist, 0.0001), 0.0, 2.0));
    lamp_way = vec4<f32>(0.0);
    return c;
}

// Long and flat lights (tubes, panels): the point on the light nearest a surface point (for how bright it is there)
// and the point nearest the reflected ray (for where its shine sits), Karis's representative points.
fn segment_nearest(a: vec3<f32>, b: vec3<f32>, p: vec3<f32>) -> vec3<f32> {
    let ab = b - a;
    return a + ab * clamp(dot(p - a, ab) / max(dot(ab, ab), 1.0e-6), 0.0, 1.0);
}

fn segment_near_ray(a: vec3<f32>, b: vec3<f32>, o: vec3<f32>, r: vec3<f32>) -> vec3<f32> {
    let ab = b - a;
    let ao = a - o;
    let rab = dot(r, ab);
    let t = (dot(ao, r) * rab - dot(ao, ab)) / max(dot(ab, ab) - rab * rab, 1.0e-6);
    return a + ab * clamp(t, 0.0, 1.0);
}

fn panel_clamp(c: vec3<f32>, u: vec3<f32>, v: vec3<f32>, q: vec3<f32>) -> vec3<f32> {
    let du = clamp(dot(q - c, u) / max(dot(u, u), 1.0e-6), -1.0, 1.0);
    let dv = clamp(dot(q - c, v) / max(dot(v, v), 1.0e-6), -1.0, 1.0);
    return c + u * du + v * dv;
}

fn panel_near_ray(c: vec3<f32>, u: vec3<f32>, v: vec3<f32>, o: vec3<f32>, r: vec3<f32>) -> vec3<f32> {
    let nrm = normalize(cross(u, v));
    let den = dot(r, nrm);
    // (a ray that runs past the panel's plane meets it far out: its edge on that side, with no jump between the two)
    let s = dot(c - o, nrm) / select(den, 1.0e-5, abs(den) < 1.0e-5);
    return panel_clamp(c, u, v, o + r * select(1000.0, min(s, 1000.0), s > 0.0));
}

// The sky in a direction (Z up): ground below, horizon to zenith above.
fn sky(d: vec3<f32>) -> vec3<f32> {
    let up = d.z;
    if (up < 0.0) {
        return mix(frame.sky_horizon.rgb, frame.sky_ground.rgb, clamp(-up * 4.0, 0.0, 1.0));
    }
    return mix(frame.sky_horizon.rgb, frame.sky_zenith.rgb, pow(clamp(up, 0.0, 1.0), 0.6));
}

fn sun_visible(world: vec3<f32>, n: vec3<f32>, px: vec2<f32>) -> f32 {
    // Ray traced this frame (graphics cards with ray tracing).
    if (frame.rays_more.w > 0.5) {
        return textureLoad(rt_shadow_tex, vec2<i32>(px), 0).r;
    }
    if (frame.shadow.x < 0.5) {
        return 1.0;
    }
    if (frame.clip_info.x > 0.5) {
        let c = clip_lit(world, n);
        if (c >= 0.0) {
            return c;
        }
    }
    // lift the point off its surface toward the light by about a shadow texel (they grow with distance), more at grazing
    // angles: stops a surface shadowing itself in stripes and specks ("shadow acne")
    let l_dir = normalize(-frame.sun_dir.xyz);
    let graze = 1.0 - clamp(dot(n, l_dir), 0.0, 1.0);
    let lifted = vec4<f32>(world + n * (0.02 + distance(world, frame.camera.xyz) * 0.004 * (0.5 + graze)), 1.0);
    var p = frame.light_view_proj * lifted;
    var layer = 0;
    var bias = frame.shadow.y;
    // Farther: the middle ring, where a game has one.
    if (frame.cascade_mid.x > 0.5 && distance(world, frame.camera.xyz) < frame.cascade_mid.z) {
        let q = frame.sun_mid_view_proj * lifted;
        let qn = q.xyz / q.w;
        if (abs(qn.x) < 0.98 && abs(qn.y) < 0.98 && qn.z <= 1.0) {
            p = q;
            layer = 2;
            bias = frame.cascade_mid.y;
        }
    }
    // Close to the camera: the sharper near shadow, where it reaches.
    if (frame.cascade.x > 0.5 && distance(world, frame.camera.xyz) < frame.cascade.z) {
        let q = frame.sun_near_view_proj * lifted;
        let qn = q.xyz / q.w;
        if (abs(qn.x) < 0.98 && abs(qn.y) < 0.98 && qn.z <= 1.0) {
            p = q;
            layer = 1;
            bias = frame.cascade.y;
        }
    }
    let ndc = p.xyz / p.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0 || ndc.z > 1.0) {
        return 1.0;
    }
    // 3 x 3 samples for soft edges.
    var lit = 0.0;
    let t = frame.shadow.z;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            lit += textureSampleCompareLevel(shadow_map, shadow_sampler, uv + vec2<f32>(f32(x), f32(y)) * t, layer, ndc.z - bias);
        }
    }
    return lit / 9.0;
}

// Is this point in the air lit by the sun? (One sample: the steps blur it anyway.)
fn air_lit(p: vec3<f32>) -> f32 {
    if (frame.shadow.x < 0.5) {
        return 1.0;
    }
    let c = frame.light_view_proj * vec4<f32>(p, 1.0);
    let ndc = c.xyz / c.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0 || ndc.z > 1.0) {
        return 1.0;
    }
    return textureSampleCompareLevel(shadow_map, shadow_sampler, uv, 0, ndc.z - frame.shadow.y);
}

// God rays: sunlight scattered toward the camera by the air between the camera and `to`. Gives the light added
// (rgb) and how much of what's behind still shows through (a).
fn air(to: vec3<f32>, px: vec2<f32>) -> vec4<f32> {
    let steps = u32(frame.rays.y);
    // volumetric fog's own beams take the god rays' place
    if (steps == 0u || frame.sun_color.a <= 0.0 || frame.froxel.x > 0.5) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    let start = frame.camera.xyz;
    let span = to - start;
    let dist = min(length(span), frame.rays_more.x);
    let dir = span / max(length(span), 0.0001);
    let ds = dist / f32(steps);
    // A different start in each pixel, so steps show as fine grain instead of bands.
    let jitter = fract(52.9829189 * fract(dot(px, vec2<f32>(0.06711056, 0.00583715))));
    // Henyey-Greenstein: brighter looking toward the sun (scaled so that even all round is 1).
    let g = frame.rays.z;
    let facing = dot(dir, -frame.sun_dir.xyz);
    let scatter = (1.0 - g * g) / pow(max(1.0 + g * g - 2.0 * g * facing, 0.0001), 1.5);
    let sigma = frame.rays.x;
    let step_seen = exp(-sigma * ds);
    var seen = 1.0;
    var gathered = 0.0;
    for (var k = 0u; k < steps; k++) {
        let p = start + dir * ((f32(k) + jitter) * ds);
        gathered += seen * air_lit(p) * (1.0 - step_seen);
        seen *= step_seen;
    }
    return vec4<f32>(frame.sun_color.rgb * scatter * frame.rays.w * gathered, seen);
}


// Height fog between the camera and `to` (`dist` long, along `dir`): the light it adds (rgb) and how much of what's
// behind still shows (a). The fog's thickness falls off exponentially with height, worked out exactly along the
// ray.
fn height_fog(dir: vec3<f32>, dist: f32) -> vec4<f32> {
    if (frame.froxel.x > 0.5) {
        return froxel_fog(dir, dist);
    }
    let density = frame.fog.x;
    if (density <= 0.0) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    let k = frame.fog.y;
    let start = frame.camera.z - frame.fog.z;
    let rise = dir.z * k * dist;
    var amount = density * dist * exp(-k * start);
    if (abs(rise) > 0.0001) {
        amount = amount * (1.0 - exp(-rise)) / rise;
    }
    let seen = max(exp(-amount), 1.0 - frame.fog.w);
    var colour = frame.fog_color.rgb;
    if (frame.sun_color.a > 0.0) {
        let toward = max(dot(dir, -normalize(frame.sun_dir.xyz)), 0.0);
        colour += frame.sun_color.rgb * frame.fog_color.w * pow(toward, 8.0) * 0.25;
    }
    return vec4<f32>(colour * (1.0 - seen), seen);
}

@fragment
fn fs_main(i: VOut, @builtin(front_facing) facing: bool) -> @location(0) vec4<f32> {
    // The mirror view for planar water reflections shows only what's above the water.
    if (frame.mirror.x > 0.5 && i.world.z < frame.mirror.y - 0.02) {
        discard;
    }
    let suv0 = surface_uv(i.uv, i.world, normalize(i.normal));
    let dp1 = dpdx(i.world);
    let dp2 = dpdy(i.world);
    let duv1 = dpdx(suv0);
    let duv2 = dpdy(suv0);
    var suv = suv0;
    let to_eye = distance(frame.camera.xyz, i.world);
    if (object.relief.y > 0.5 && object.relief.x > 0.0 && to_eye < 20.0 && object.scatter.w < 0.5) {
        let fade = 1.0 - smoothstep(12.0, 20.0, to_eye);
        suv = relief_uv(suv0, normalize(frame.camera.xyz - i.world), normalize(i.normal), dp1, dp2, duv1, duv2, object.relief.x * fade);
    }
    var tex = textureSampleGrad(base_tex, base_sampler, suv, duv1, duv2);
    // Laid on by world position (`Material::uv_scale`): the picture from the three sides blended by which way the
    // surface faces (triplanar), so rock dug into any shape (caves, craters) shows no stretching or seams.
    if (object.wear.x > 0.0) {
        let k = 1.0 / object.wear.x;
        let p = i.world * k;
        let d1 = dp1 * k;
        let d2 = dp2 * k;
        var w = pow(abs(normalize(i.normal)), vec3<f32>(4.0));
        w = w / max(w.x + w.y + w.z, 1e-4);
        let tx = textureSampleGrad(base_tex, base_sampler, vec2<f32>(p.y, -p.z), vec2<f32>(d1.y, -d1.z), vec2<f32>(d2.y, -d2.z));
        let ty = textureSampleGrad(base_tex, base_sampler, vec2<f32>(p.x, -p.z), vec2<f32>(d1.x, -d1.z), vec2<f32>(d2.x, -d2.z));
        let tz = textureSampleGrad(base_tex, base_sampler, p.xy, d1.xy, d2.xy);
        tex = tx * w.x + ty * w.y + tz * w.z;
    }
    // a little kinder than the depth pass's cut: a pixel the depth pass kept but this pass threw away would leave a
    // hole through to the sky (white specks in tree crowns), since what's behind it was already hidden
    if (object.motion.y > 0.0 && tex.a * object.color.a < object.motion.y * 0.75) {
        discard;
    }
    let mr = textureSampleGrad(metal_rough_tex, base_sampler, suv, duv1, duv2);
    let glow = textureSampleGrad(glow_tex, base_sampler, suv, duv1, duv2).rgb;
    var nm = textureSampleGrad(normal_tex, base_sampler, suv, duv1, duv2).xyz * 2.0 - vec3<f32>(1.0);
    nm = vec3<f32>(nm.xy * object.wear.y, nm.z);
    // a two-sided surface seen from behind is lit as its back
    // (toon cut-outs keep their mesh's facing on both sides: a painted crown shades as one mass)
    let keep_side = u32(object.kind.x + 0.5) == 6u && object.motion.y > 0.0;
    var n = normalize(i.normal) * select(-1.0, 1.0, facing || keep_side);
    if (u32(object.kind.x + 0.5) == 2u && object.kind.y > 0.0 && object.relief.x > 0.0 && object.relief.y < 0.5) {
        // (`height_scale` is how many metres of skin the picture covers, top to bottom)
        let q = suv * object.relief.x * 1000.0;
        let far = max(length(duv1), length(duv2)) * object.relief.x * 1000.0;
        // (blue of the rough-metal picture: how strong the grain is here; none on lids and lips)
        let near = (1.0 - smoothstep(0.05, 0.22, far)) * mr.b;
        if (near > 0.0) {
            let e = max(far, 0.02);
            let h = skin_grain(q);
            let slope = vec2<f32>(skin_grain(q + vec2<f32>(e, 0.0)) - h, skin_grain(q + vec2<f32>(0.0, e)) - h) / e;
            nm = vec3<f32>(nm.x - slope.x * near * nm.z * 0.75, nm.y + slope.y * near * nm.z * 0.75, nm.z);
            skin_dark = near * clamp(0.02 - h, 0.0, 0.05) * 7.0;
        }
    }
    if (object.params.z > 0.5) {
        n = bumped(n, i.world, suv, dp1, dp2, duv1, duv2, nm);
    }
    let v = normalize(frame.camera.xyz - i.world);
    var albedo = object.color.rgb * i.own * dyed(tex, i.who);
    // Painted detail (toon, `Material::painted_detail`): a picture stretched over a whole building blurs up close,
    // so where it's magnified it's sharpened against its neighbouring texels, and fine painted grain is laid on in the
    // world's metres by what the colour is (light plaster, dark timber, reddish sloping roof tiles).
    if (u32(object.kind.x + 0.5) == 6u && object.motion.w > 0.0) {
        let amt = object.motion.w;
        let size = vec2<f32>(textureDimensions(base_tex));
        let texel = 1.0 / size;
        // how many screen pixels a texel covers: above 1 the picture is magnified (blurry)
        let px = 1.0 / max(max(length(duv1 * size), length(duv2 * size)), 1e-4);
        let mag = smoothstep(0.8, 2.5, px);
        if (mag > 0.0) {
            // two rings of neighbours (1.5 and 3 texels): an unsharp mask that crisps edges a few texels wide
            var b = vec3<f32>(0.0);
            for (var k = 0; k < 8; k++) {
                let a = f32(k) * 0.785398;
                let r = select(1.5, 3.0, k % 2 == 1);
                b += textureSampleGrad(base_tex, base_sampler, suv + vec2<f32>(cos(a), sin(a)) * texel * r, duv1, duv2).rgb;
            }
            b *= 0.125;
            let sharp = clamp(tex.rgb + (tex.rgb - b) * 2.6 * mag * amt, vec3<f32>(0.0), vec3<f32>(1.0));
            albedo = object.color.rgb * i.own * sharp;
        }
        // the grain, in world metres along the way the surface faces, fading out with distance
        let near = 1.0 - smoothstep(25.0, 60.0, to_eye);
        if (near > 0.0) {
            let nn = normalize(i.normal);
            let an = abs(nn);
            let w = i.world;
            let along = select(select(w.xz, w.yz, an.x >= an.y), w.xy, an.z >= an.x && an.z >= an.y);
            let lum = dot(albedo, vec3<f32>(0.3, 0.59, 0.11));
            let reddish = smoothstep(0.04, 0.14, albedo.r - albedo.b);
            let slope = smoothstep(0.25, 0.45, an.z) * (1.0 - smoothstep(0.92, 0.99, an.z));
            // plaster: soft mottling and fine stipple
            let mottle = damp_noise(w * 1.3) - 0.5;
            let stipple = wear_hash(floor(w * 40.0)) - 0.5;
            let plaster = smoothstep(0.45, 0.7, lum) * (1.0 - reddish * slope);
            // timber: grain streaks running along the beam
            let grain = sin((along.x + along.y) * 60.0 + damp_noise(w * 6.0) * 8.0) * 0.5;
            let timber = (1.0 - smoothstep(0.18, 0.35, lum)) * (1.0 - slope);
            // roof tiles: rows down the slope, each tile's edge a little darker, tiles staggered
            let row = fract(w.z * 3.2);
            let col = fract((w.x + w.y) * 2.6 + floor(w.z * 3.2) * 0.5);
            let tile = -0.5 * (1.0 - smoothstep(0.0, 0.12, row)) - 0.25 * (1.0 - smoothstep(0.0, 0.06, col)) + (wear_hash(floor(vec3<f32>(w.z * 3.2, (w.x + w.y) * 2.6, 0.0))) - 0.5) * 0.4;
            let roof = reddish * slope;
            let d = plaster * (mottle * 0.16 + stipple * 0.06) + timber * grain * 0.18 + roof * tile * 0.3;
            albedo = albedo * (1.0 + d * amt * near);
        }
    }
    // A huge ground picture streamed in pages, by where this is on the ground.
    if (object.kind.w > 0.5 && frame.vt_more.z > 0.5) {
        let vuv = (i.world.xy - frame.vt.xy) / max(frame.vt.zw, vec2<f32>(0.001));
        let texels = frame.vt_more.x * 128.0;
        // ground seen at a low angle stretches a pixel far along the view: one look at the middle of it misses what's in the
        // rest, and the cobbles sparkle as the camera moves. So a few looks along its long side, each as sharp as its
        // short side needs, shared out between the two nearest sizes so no line shows where one gives way to the next.
        let gx = dpdx(vuv);
        let gy = dpdy(vuv);
        let wide = length(gx) > length(gy);
        let far_way = select(gy, gx, wide);
        let long_side = length(far_way) * texels;
        let short_side = max(length(select(gx, gy, wide)) * texels, long_side / 8.0);
        let lod = log2(max(short_side, 1.0));
        let looks = clamp(i32(ceil(long_side / max(short_side, 0.001))), 2, 8);
        var g = vec4<f32>(0.0);
        for (var k = 0; k < looks; k++) {
            let at = (f32(k) + 0.5) / f32(looks);
            let size = floor(lod) + select(0.0, 1.0, fract(lod) > fract(at + 0.25));
            let c = vt_color(i.world.xy + far_way * (at - 0.5) * frame.vt.zw, size);
            g += vec4<f32>(c.rgb * c.a, c.a);
        }
        g = vec4<f32>(g.rgb / max(g.a, 0.001), g.a);
        if (g.a > 0.0) {
            // a steep face: its rock drawn from the side (layers, ledges, joints) in the colour the ground picture
            // gives it a few sizes down (sharp, it's only the stretched streaks of a picture laid on from above)
            let up = abs(normalize(i.normal).z);
            let steep = 1.0 - smoothstep(0.58, 0.80, up);
            if (steep > 0.0) {
                let nn = normalize(i.normal.xy + vec2<f32>(1e-4, 0.0));
                // the rock's own colour: the picture averaged along the wall (its streaks go), never across it (a
                // blurrier size would pull in the fields or sand below and above, running their colour up the rock)
                let along = vec2<f32>(-nn.y, nn.x);
                var sum = vec3<f32>(0.0);
                var cnt = 0.0;
                for (var k = -2; k <= 2; k++) {
                    let c = vt_color(i.world.xy + along * f32(k) * 2.2, lod + 1.0);
                    if (c.a > 0.0) {
                        sum += c.rgb;
                        cnt += 1.0;
                    }
                }
                let base = select(g.rgb, sum / max(cnt, 1.0), cnt > 0.0);
                let px = max(length(dp1), length(dp2));
                g = vec4<f32>(mix(g.rgb, base * rock_face(i.world, px), steep), g.a);
            }
            albedo = object.color.rgb * g.rgb;
        }
    }
    var metallic = clamp(object.params.x * mr.b, 0.0, 1.0);
    var rough = clamp(object.params.y * mr.g, 0.04, 1.0);
    // Wear: yellowed with age, damp patches (darker and wetter), paler round stains.
    albedo *= mix(vec3<f32>(1.0), vec3<f32>(1.0, 0.84, 0.52), object.wear.z * 0.85);
    if (object.wear.w > 0.0) {
        var wet = smoothstep(1.0 - object.wear.w, 1.0 - object.wear.w + object.more.z, damp_noise(i.world * 0.8));
        // Damp rising from the floor: only so high up.
        if (object.more.y > 0.0) {
            wet *= 1.0 - smoothstep(object.more.y * 0.7, object.more.y, i.world.z);
        }
        albedo *= 1.0 - 0.4 * wet;
        rough = max(rough * (1.0 - 0.45 * wet), 0.04);
    }
    // The weather on everything out in it (Iron Horizon): rain darkens and shines it, puddles on flat ground, snow on
    // what faces up (thicker the flatter), dirt in patches; a sheltered material keeps out of it.
    if (object.more.w < 0.5 && dot(frame.weather, vec4<f32>(1.0)) > 0.0) {
        let up = normalize(i.normal).z;
        let blot = damp_noise(i.world * 0.35);
        let wet = frame.weather.x;
        albedo *= 1.0 - 0.38 * wet * (1.0 - metallic);
        rough = mix(rough, max(rough * 0.35, 0.06), wet);
        let pool = smoothstep(0.92, 0.99, up) * smoothstep(1.0 - frame.weather.w * wet, 1.02 - frame.weather.w * wet, damp_noise(i.world * 0.6));
        albedo *= 1.0 - 0.3 * pool;
        rough = mix(rough, 0.03, pool);
        n = normalize(mix(n, normalize(i.normal), pool));
        let dirt = frame.weather.z * smoothstep(0.45, 0.75, blot + (1.0 - up) * 0.1);
        albedo = mix(albedo, vec3<f32>(0.22, 0.17, 0.11), dirt * 0.85);
        rough = mix(rough, 0.9, dirt * (1.0 - wet));
        // snow lies thick on what's flat (a car's roof, the ties, a tender's deck) once a little has fallen, thinner and
        // patchier as a surface tilts, and fills in the small bumps of what it covers
        let lying = min(1.0, frame.weather.y * 2.2);
        let cover = lying * smoothstep(0.3, 0.72, up + (blot - 0.5) * 0.35 - (1.0 - frame.weather.y) * 0.2);
        albedo = mix(albedo, vec3<f32>(0.88, 0.91, 0.96), cover);
        rough = mix(rough, 0.55, cover);
        metallic = metallic * (1.0 - cover);
        n = normalize(mix(n, normalize(i.normal), cover * 0.7));
    }
    // Grown out of the ground: a rock's or trunk's foot takes the terrain's colour, fading out going up.
    if (object.relief.w > 0.5 && object.relief.z > 0.0) {
        let guv = (i.world.xy - object.ground.xy) / object.ground.zw;
        if (all(guv >= vec2<f32>(0.0)) && all(guv <= vec2<f32>(1.0))) {
            let gh = mix(object.ground_z.x, object.ground_z.y, textureSampleLevel(ground_height_tex, base_sampler, guv, 0.0).r);
            let above = i.world.z - gh;
            let t = (1.0 - smoothstep(0.0, object.relief.z, above + (damp_noise(i.world * 2.0) - 0.5) * object.relief.z * 0.4)) * step(-0.5, above);
            albedo = mix(albedo, textureSampleLevel(ground_color_tex, base_sampler, guv, 0.0).rgb, t);
            rough = mix(rough, 0.9, t);
            n = normalize(mix(n, vec3<f32>(0.0, 0.0, 1.0), t * 0.4));
        }
    }
    if (object.more.x > 0.5) {
        var faded = 0.0;
        for (var k = 0u; k < u32(frame.stain_count.x); k++) {
            let s = frame.stains[k];
            faded = max(faded, 1.0 - smoothstep(s.w * 0.5, s.w * 1.6, distance(i.world, s.xyz)));
        }
        let grey = vec3<f32>(dot(albedo, vec3<f32>(0.3, 0.59, 0.11)));
        albedo = mix(albedo, min(mix(albedo, grey, 0.55) * 1.2, vec3<f32>(1.0)), faded * 0.7);
    }
    // The material's own shader (a game's WGSL, `Renderer::add_material_shader`): it changes the surface here.
    // a cut-out (leaves, grass) that survived the alpha test is solid: blending its edge pixels' partial alpha would
    // mix in whatever was drawn behind them first (often the sky) as a pale fringe round every leaf
    let cut = object.motion.y > 0.0;
    var surf = Surface(albedo, select(object.color.a * tex.a, 1.0, cut), rough, metallic, object.emissive.rgb * glow, n, i.world, suv, frame.wind.w);
    surf = hearth_surface(surf);
    albedo = clamp(surf.albedo, vec3<f32>(0.0), vec3<f32>(1.0));
    rough = clamp(surf.rough, 0.04, 1.0);
    metallic = clamp(surf.metallic, 0.0, 1.0);
    n = normalize(surf.normal);
    skin_round = normalize(i.normal) * select(-1.0, 1.0, facing);
    skin_thin = mr.r;
    // (light is lost in the pores, the blue of it first)
    albedo *= vec3<f32>(1.0) - skin_dark * vec3<f32>(0.7, 1.0, 1.1);
    if (object.kind.x > 6.5) {
        // cloth and strands: which way the threads run here (v of the picture coordinates), laid flat on the surface
        // (against the smooth facing, not each triangle's own, or silk's shine breaks up into facets)
        let smooth_n = normalize(i.normal) * select(-1.0, 1.0, facing);
        let q1 = cross(dp2, smooth_n);
        let q2 = cross(smooth_n, dp1);
        let along = q1 * duv1.y + q2 * duv2.y;
        thread_dir = select(vec3<f32>(0.0, 0.0, -1.0), normalize(along), dot(along, along) > 1.0e-20);
        if (object.kind.x > 7.5) {
            var id = 0.5;
            if (object.kind.y > 0.5) {
                // single strands: uv.x holds the strand's own number (after the point) and how deep in the hair it
                // lies (before it, 0 outside .. 15), uv.y how far along it is
                id = fract(suv.x);
                let deep = floor(suv.x) / 15.0;
                albedo = mix(object.color.rgb, object.scatter.rgb, smoothstep(0.15, 1.0, suv.y)) * (0.80 + 0.40 * fract(id * 7.31));
                albedo *= mix(1.0, 0.30, deep) * mix(0.62, 1.0, smoothstep(0.0, 0.22, suv.y));
            }
            thread_shift = fract(id * 13.7);
        }
    }
    var c = surf.emissive;
    // How open this point is to light from all round (ambient occlusion).
    var open = 1.0;
    if (frame.shadow.w > 0.5) {
        open = textureLoad(ao_tex, vec2<i32>(i.clip.xy), 0).r;
    }
    // Baked occlusion from the material's picture (packed occlusion-rough-metal).
    if (object.emissive.w > 0.5) {
        open *= mr.r;
    }
    // ... or from an occlusion picture of its own.
    if (object.kind.z > 0.5) {
        open *= textureSampleGrad(occlusion_tex, base_sampler, suv, duv1, duv2).r;
    }
    // Toon (anime cel shading): flat colour in two or three tones, a hard shadow edge, a rim of light and a sharp
    // highlight; the light from all round is one flat cool tone, not shaded by the surface's direction.
    if (u32(object.kind.x + 0.5) == 6u) {
        let l = normalize(-frame.sun_dir.xyz);
        let ndl = dot(n, l);
        let nv = clamp(dot(n, v), 0.0, 1.0);
        var lit = 0.0;
        if (frame.sun_color.a > 0.0) {
            let vis = smoothstep(0.35, 0.65, sun_visible(i.world, n, i.clip.xy));
            // cut-out leaves and grass: shaded as one mass by their shape, their own small shadows only a hint
            let soft = select(vis, 0.7 + 0.3 * vis, object.motion.y > 0.0);
            // (anime skin: a softer edge that turns a little further round, and no hard teeth from its own small shadows)
            let skin_here = object.scatter.w > 2.5;
            lit = select(smoothstep(0.0, 0.05, ndl) * soft, smoothstep(-0.06, 0.16, ndl) * smoothstep(0.15, 0.85, vis), skin_here);
        }
        var flat_sky = frame.ambient.rgb;
        if (frame.sky_zenith.w > 0.5) {
            flat_sky = sky(vec3<f32>(0.0, 0.0, 1.0)) * 0.55 + sky(normalize(vec3<f32>(1.0, 0.0, 0.2))) * 0.45;
            flat_sky = mix(flat_sky, vec3<f32>(dot(flat_sky, vec3<f32>(0.333))), 0.55);
        }
        let shadow_tint = vec3<f32>(0.86, 0.86, 1.02);
        let sun = frame.sun_color.rgb * 1.05;
        // the lit tone, and a brighter third tone facing the sun
        let lit_tone = albedo / PI * sun * (0.82 + 0.18 * smoothstep(0.8, 0.84, ndl));
        if (object.scatter.w > 1.5) {
            // the model's own painted shadow colour (a VRM's MToon shade colour)
            // (indoors, with no sun at all, the soft light of the room is all there is)
            let fill = albedo * flat_sky * select(0.62, 0.12, frame.sun_color.a > 0.0 && dot(sun, sun) > 0.0);
            let shade_tone = albedo * object.scatter.rgb * (sun / PI * 0.82) * mix(1.0, open, 0.4) + fill;
            if (object.scatter.w > 2.5) {
                // painted skin: round, not flat (the lit side brightens toward the light, the shade toward the sky);
                // warm where light turns to shade, as blood shows there; a soft sheen where it faces between eye and sun
                let round_lit = albedo / PI * sun * (0.90 + 0.12 * smoothstep(0.1, 0.95, ndl));
                let round_shade = shade_tone * (0.93 + 0.12 * smoothstep(-0.4, 0.8, n.z)) + albedo * flat_sky * 0.05;
                c += mix(round_shade, round_lit + fill, lit);
                c += albedo * vec3<f32>(1.0, 0.30, 0.20) * sun / PI * lit * (1.0 - lit) * 0.42;
                c += sun / PI * smoothstep(0.90, 1.0, dot(n, normalize(v + l))) * lit * 0.055;
            } else {
                c += mix(shade_tone, lit_tone + fill, lit);
            }
        } else {
            c += albedo * flat_sky * shadow_tint * mix(1.0, open, 0.6) * 0.62;
            c += lit_tone * lit;
        }
        // rim light round the edge (strongest on the lit side)
        // (none on cut-out leaves and grass: their cards turn edge-on everywhere and would all glow)
        // (the ground and what's laid on it has it all over: seen at a low angle it had it from a few steps off, and a
        // darker disc went along with the camera)
        let ground_here = object.kind.w > 0.5 || object.ground_z.z > 0.0;
        let rim = select(smoothstep(0.66, 0.7, 1.0 - nv), 1.0, ground_here) * (0.3 + 0.7 * lit) * select(1.0, 0.0, object.motion.y > 0.0);
        c += albedo / PI * sun * rim * 0.45;
        // anime hair's shine band (the "angel ring"): a bright ring across the hair where it turns from the top of the
        // head towards the eye, its edges broken into strands; strength from the material (Toon hair's clear coat)
        if (object.motion.z > 0.0) {
            let up = vec3<f32>(0.0, 0.0, 1.0);
            // a few wide strands, each its own length: a crisp zigzag edge, as it's painted
            // (each strand's end comes to a point, and its neighbours' lengths run into each other: no square teeth)
            let lane = suv.x * 30.0;
            let own = fract(sin(floor(lane) * 12.9898) * 43758.547);
            let point = 1.0 - abs(fract(lane) - 0.5) * 2.0;
            let strand = (point - 0.5) * (0.45 + 0.55 * own);
            let hh = dot(n, normalize(v * 0.75 + up * 0.55));
            let aa = max(fwidth(hh) * 1.5, 0.006);
            // (none on the very crown, where every strand meets: it made a star of splinters there; the ring goes round it)
            let crown = 1.0 - smoothstep(0.66, 0.84, n.z);
            let band = smoothstep(0.885 - aa, 0.885 + aa, hh + strand * 0.045) * (1.0 - smoothstep(0.945 - aa, 0.945 + aa, hh - strand * 0.028)) * crown;
            let shine = band * object.motion.z * (0.45 + 0.55 * lit);
            c += (albedo * 1.3 + vec3<f32>(0.12)) * sun / PI * shine * 0.9;
        }
        // a sharp highlight (glossier materials only)
        let hv = normalize(v + l);
        // (none on cut-out leaves and petals: on hundreds of tiny cards it reads as white specks)
        let spec = smoothstep(0.985, 0.99, dot(n, hv)) * (1.0 - rough) * lit * select(1.0, 0.0, object.motion.y > 0.0);
        c += sun / PI * spec * 0.35;
        let count_t = u32(frame.counts.x);
        for (var k = 0u; k < count_t; k++) {
            c += lamp_light(frame.lights[k], i.world, n, v, albedo, 0.0, 1.0);
        }
        // and the lamps past the first MAX_LIGHTS (toon surfaces used to miss them: a cave lit by many glows went dark)
        c += cluster_lamps(i.world, i.clip.xy, n, v, albedo, 0.0, 1.0);
        let to_p = i.world - frame.camera.xyz;
        let fog_t = height_fog(to_p / max(length(to_p), 0.0001), length(to_p));
        c = c * fog_t.a + fog_t.rgb;
        let haze_t = air(i.world, i.clip.xy);
        c = c * haze_t.a + haze_t.rgb;
        return vec4<f32>(c, clamp(surf.alpha, 0.0, 1.0));
    }
    // The eye: a dark ring where the iris meets the white (round the picture's middle).
    if (u32(object.kind.x + 0.5) == 3u) {
        let r = distance(i.uv, vec2<f32>(0.5));
        albedo *= 1.0 - 0.6 * smoothstep(0.17, 0.2, r) * (1.0 - smoothstep(0.2, 0.26, r));
    }
    // Light from all round and its reflection: the sky's, or a probe's (what's round here, off screen too).
    var env = false;
    var irradiance = frame.ambient.rgb;
    var reflected = frame.ambient.rgb;
    if (frame.sky_zenith.w > 0.5) {
        env = true;
        irradiance = sky(n) * 0.5 + sky(vec3<f32>(0.0, 0.0, 1.0)) * 0.25 + sky(vec3<f32>(0.0, 0.0, -1.0)) * 0.25;
        reflected = mix(sky(reflect(-v, n)), irradiance, rough * rough);
    }
    if (frame.probe_count.x > 0.5) {
        let pk = probe_for(i.world);
        if (pk.x >= 0.0) {
            let top = frame.probe_count.y;
            // irradiance: the light it saw from the side this point faces, in its blurriest sizes
            let p_irr = probe_sample(u32(pk.x), n, top - 1.0);
            let p_ref = probe_sample(u32(pk.x), reflect(-v, n), rough * (top - 1.0));
            if (env) {
                irradiance = mix(irradiance, p_irr, pk.y);
                reflected = mix(reflected, p_ref, pk.y);
            } else {
                irradiance = mix(irradiance, p_irr + frame.ambient.rgb, pk.y);
                reflected = mix(irradiance, p_ref, pk.y);
            }
            env = true;
        }
    }
    // The light probe grid: the light that really reaches here from all round (the room, not the sky).
    let gi = gi_light(i.world, n);
    if (gi.a > 0.0) {
        if (!env) {
            irradiance = frame.ambient.rgb;
            reflected = frame.ambient.rgb;
        }
        irradiance = mix(irradiance, gi.rgb, gi.a);
        reflected = mix(reflected, mix(reflected, gi.rgb, rough), gi.a);
        env = true;
    }
    if (env) {
        let f0 = mix(vec3<f32>(0.04), albedo, metallic);
        let nv = clamp(dot(n, v), 0.0, 1.0);
        let fres = f0 + (max(vec3<f32>(1.0 - rough), f0) - f0) * pow(1.0 - nv, 5.0);
        if (object.kind.x > 7.5) {
            // hair: soft light from all round, and a faint streaky mirror of what's round it
            let tn = normalize(n - thread_dir * dot(n, thread_dir) * 0.999);
            let r = reflect(-v, normalize(tn + v * 0.35));
            c += (albedo * irradiance * 0.95 + (vec3<f32>(0.03) + pow(max(albedo, vec3<f32>(0.001)), vec3<f32>(0.6)) * 0.05) * mix(sky(r), irradiance, 0.45) * (0.6 + 0.8 * thread_shift)) * open;
        } else if (object.kind.x > 6.5) {
            // cloth: the mirror stretched across its threads (the facing bent toward the eye round them), and the
            // fuzz's glow at the edges
            let silky = object.kind.y;
            let bent = cross(cross(thread_dir, v), thread_dir);
            let rn = normalize(mix(n, normalize(bent + n * 0.001), silky * 0.55 * (1.0 - rough)));
            let fc = mix(mix(vec3<f32>(0.04), albedo * 0.35 + vec3<f32>(0.03), silky * 0.8), albedo, metallic);
            let fe = fc + (max(vec3<f32>(1.0 - rough), fc) - fc) * pow(1.0 - nv, 5.0);
            let round_it = mix(sky(reflect(-v, rn)), irradiance, clamp(rough * rough * 1.4, 0.0, 1.0));
            let mirror = select(reflected, round_it, frame.sky_zenith.w > 0.5 && frame.probe_count.x < 0.5);
            c += ((vec3<f32>(1.0) - fe) * (1.0 - metallic) * albedo * irradiance + fe * mirror + object.scatter.rgb * irradiance * pow(1.0 - nv, 3.0) * 0.55) * open;
        } else {
            let soft_skin = object.kind.x > 1.5 && object.kind.x < 2.5 && object.kind.y > 0.0;
            c += ((vec3<f32>(1.0) - fres) * (1.0 - metallic) * albedo * irradiance + fres * reflected * select(1.0, 0.5, soft_skin)) * open;
        }
    } else {
        c += frame.ambient.rgb * albedo * open;
    }
    if (frame.sun_color.a > 0.0) {
        let seen = sun_visible(i.world, n, i.clip.xy);
        var lit_by = vec3<f32>(seen);
        if (object.kind.x > 1.5 && object.kind.x < 2.5 && object.kind.y > 0.0) {
            // a shadow's edge on skin is red: light soaks in under it (and through what's thin)
            lit_by = max(vec3<f32>(pow(seen, 0.55), seen, pow(seen, 1.2)), vec3<f32>(skin_thin * object.motion.z * 0.5));
        }
        c += shade(n, v, normalize(-frame.sun_dir.xyz), frame.sun_color.rgb, albedo, metallic, rough) * lit_by;
    }
    let count = u32(frame.counts.x);
    // the nearest lamps' shadows, ray traced this frame (graphics cards with ray tracing): green, blue, alpha
    let traced = u32(frame.counts.z);
    var lamp_rays = vec4<f32>(1.0);
    if (traced > 0u) {
        lamp_rays = textureLoad(rt_shadow_tex, vec2<i32>(i.clip.xy), 0);
    }
    for (var k = 0u; k < count; k++) {
        var seen = 1.0;
        if (k < traced) {
            seen = select(select(lamp_rays.a, lamp_rays.b, k == 1u), lamp_rays.g, k == 0u);
        }
        c += lamp_light(frame.lights[k], i.world, n, v, albedo, metallic, rough) * seen;
    }
    c += cluster_lamps(i.world, i.clip.xy, n, v, albedo, metallic, rough);
    let to_point = i.world - frame.camera.xyz;
    let fogged = height_fog(to_point / max(length(to_point), 0.0001), length(to_point));
    c = c * fogged.a + fogged.rgb;
    let haze = air(i.world, i.clip.xy);
    c = c * haze.a + haze.rgb;
    // High range, before exposure: the finishing pass tone maps it.
    var alpha = clamp(surf.alpha, 0.0, 1.0);
    if (u32(object.kind.x + 0.5) == 5u) {
        // Thin glass: see-through face on, a mirror at a glance (more of what it reflects, less of what's behind).
        let fres = 0.04 + 0.96 * pow(1.0 - clamp(dot(n, v), 0.0, 1.0), 5.0);
        alpha = clamp(mix(alpha, 1.0, fres), 0.0, 1.0);
        if (object.kind.y > 0.0) {
            // its shine shown in full however clear it is (the wet front of an eye)
            alpha = max(alpha, 0.02);
            c = c * mix(1.0, 1.0 / alpha, clamp(object.kind.y, 0.0, 1.0));
        }
    }
    return vec4<f32>(c, alpha);
}

// The physical sky (the same maths as atmosphere.rs).
fn ray_top(o: vec3<f32>, d: vec3<f32>, r: f32) -> f32 {
    let b = dot(o, d);
    let c = dot(o, o) - r * r;
    let h = b * b - c;
    if (h < 0.0) {
        return -1.0;
    }
    return -b + sqrt(h);
}

fn atmosphere(dir: vec3<f32>, to_sun: vec3<f32>) -> vec3<f32> {
    let earth = 6360000.0;
    let top = 6420000.0;
    let rayleigh = vec3<f32>(5.8e-6, 13.5e-6, 33.1e-6);
    let mie = 21e-6;
    let g = 0.76;
    let o = vec3<f32>(0.0, 0.0, earth + 2.0);
    let d = normalize(vec3<f32>(dir.x, dir.y, max(dir.z, 0.0)) + vec3<f32>(0.0, 0.0, 1e-5));
    let len = ray_top(o, d, top);
    if (len <= 0.0) {
        return vec3<f32>(0.0);
    }
    let ds = len / 16.0;
    let mu = dot(d, to_sun);
    let phase_r = 3.0 / (16.0 * PI) * (1.0 + mu * mu);
    let phase_m = 3.0 / (8.0 * PI) * ((1.0 - g * g) * (1.0 + mu * mu)) / ((2.0 + g * g) * pow(1.0 + g * g - 2.0 * g * mu, 1.5));
    var sum_r = vec3<f32>(0.0);
    var sum_m = vec3<f32>(0.0);
    var od_r = 0.0;
    var od_m = 0.0;
    for (var i = 0; i < 16; i++) {
        let p = o + d * (ds * (f32(i) + 0.5));
        let h = length(p) - earth;
        let hr = exp(-h / 7994.0) * ds;
        let hm = exp(-h / 1200.0) * ds;
        od_r += hr;
        od_m += hm;
        let l_len = ray_top(p, to_sun, top);
        let lds = l_len / 8.0;
        var lr = 0.0;
        var lm = 0.0;
        var blocked = false;
        for (var j = 0; j < 8; j++) {
            let q = p + to_sun * (lds * (f32(j) + 0.5));
            let qh = length(q) - earth;
            if (qh < 0.0) {
                blocked = true;
                break;
            }
            lr += exp(-qh / 7994.0) * lds;
            lm += exp(-qh / 1200.0) * lds;
        }
        if (blocked) {
            continue;
        }
        let tau = rayleigh * (od_r + lr) + vec3<f32>(mie * 1.1 * (od_m + lm));
        let att = exp(-tau);
        sum_r += att * hr;
        sum_m += att * hm;
    }
    return (sum_r * rayleigh * phase_r + sum_m * mie * phase_m) * 22.0;
}

// (whole-number hashes: `fract(sin(x) * 43758.5)` needs more digits than some graphics cards' sine has, and clouds came
// out shattered into straight-edged pieces on Nvidia)
fn mixed(n0: u32) -> f32 {
    var n = (n0 ^ (n0 >> 15u)) * 2246822519u;
    n = (n ^ (n >> 13u)) * 3266489917u;
    n = n ^ (n >> 16u);
    return f32(n >> 8u) / 16777216.0;
}

fn hash3(p: vec3<f32>) -> f32 {
    let q = vec3<i32>(floor(p));
    return mixed((bitcast<u32>(q.x) * 1597334677u) ^ (bitcast<u32>(q.y) * 3812015801u) ^ (bitcast<u32>(q.z) * 2798796415u));
}

// Smooth 2D noise and layers of it, for clouds.
fn hash2(p: vec2<f32>) -> f32 {
    let q = vec2<i32>(floor(p));
    return mixed((bitcast<u32>(q.x) * 1597334677u) ^ (bitcast<u32>(q.y) * 3812015801u));
}

fn noise2(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash2(i), hash2(i + vec2<f32>(1.0, 0.0)), u.x), mix(hash2(i + vec2<f32>(0.0, 1.0)), hash2(i + vec2<f32>(1.0, 1.0)), u.x), u.y);
}

fn fbm2(p0: vec2<f32>) -> f32 {
    var p = p0;
    var total = 0.0;
    var amp = 0.5;
    for (var k = 0; k < 5; k++) {
        total += noise2(p) * amp;
        p = p * 2.03 + vec2<f32>(17.0, 9.0);
        amp *= 0.5;
    }
    return total / 0.97;
}

// ---- Painted clouds: banks of heaped cumulus in rings round the sky, far small ones low down and nearer bigger ones
// higher, each lit from the sun's side in three soft tones (light, warm half, cool shade) with a flat shaded base.

fn sky_hash(x: i32, y: i32, k: i32) -> f32 {
    return mixed((bitcast<u32>(x) * 1597334677u) ^ (bitcast<u32>(y) * 3812015801u) ^ (bitcast<u32>(k) * 2798796415u));
}

// noise that comes round to itself every `per` cells across (once round the sky)
fn round_noise(p: vec2<f32>, per: i32, k: i32) -> f32 {
    let i = vec2<i32>(floor(p));
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let x0 = ((i.x % per) + per) % per;
    let x1 = (x0 + 1) % per;
    return mix(mix(sky_hash(x0, i.y, k), sky_hash(x1, i.y, k), u.x), mix(sky_hash(x0, i.y + 1, k), sky_hash(x1, i.y + 1, k), u.x), u.y);
}

// one layer of round puffs
fn puffs(p: vec2<f32>, per: i32, k: i32) -> f32 {
    let i = vec2<i32>(floor(p));
    var best = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let c = i + vec2<i32>(x, y);
            let w = ((c.x % per) + per) % per;
            let at = vec2<f32>(c) + 0.15 + 0.7 * vec2<f32>(sky_hash(w, c.y, k), sky_hash(w, c.y, k + 7));
            let r = 0.62 + 0.33 * sky_hash(w, c.y, k + 13);
            let d = p - at;
            best = max(best, 1.0 - dot(d, d) / (r * r));
        }
    }
    return sqrt(best);
}

// How thick a bank is (above 0: cloud) at `az` (0 to 1 round the sky) and `el` (degrees up). bank: its base and height
// in degrees, its puffs round the sky, how much of the sky it covers.
fn bank_thick(bank: vec4<f32>, k: i32, az: f32, el: f32) -> f32 {
    let per = i32(bank.z);
    let x = az * bank.z;
    let y = (el - bank.x) / bank.y;
    if (y > 1.6 || y < -0.6) {
        return -1.0;
    }
    let m = round_noise(vec2<f32>(x * 0.25, 3.1), per / 4, k + 40) * 0.65 + round_noise(vec2<f32>(x * 0.5, 8.3), per / 2, k + 41) * 0.35;
    let heap = smoothstep(0.80 - bank.w, 1.22 - bank.w, m);
    if (heap <= 0.0) {
        return -1.0;
    }
    let p = vec2<f32>(x, el / 360.0 * bank.z);
    let b = puffs(p, per, k) * 0.52 + puffs(p * 2.0, per * 2, k + 1) * 0.27 + puffs(p * 4.0, per * 4, k + 2) * 0.14 + puffs(p * 8.0, per * 8, k + 3) * 0.07;
    return heap * 0.95 - max(y, 0.0) * 0.95 - 0.30 + b * 0.55 * (0.25 + heap) - smoothstep(-0.04, 0.26, -y - 0.14 * (b - 0.45)) * 1.3;
}

fn painted_sky(d: vec3<f32>, to_sun: vec3<f32>) -> vec3<f32> {
    let deg = 57.29578;
    let el = asin(clamp(d.z, -1.0, 1.0)) * deg;
    let sun_el = asin(clamp(to_sun.z, -1.0, 1.0)) * deg;
    let az0 = atan2(d.x, d.y) / 6.2831853;
    var da = az0 - atan2(to_sun.x, to_sun.y) / 6.2831853;
    da = da - round(da);
    let az = az0 + 0.5 + frame.sky_more.y * 0.00003;
    let dusk = (1.0 - smoothstep(12.0, 30.0, sun_el)) * step(0.0, frame.sun_color.a - 0.0001);
    let horizon = frame.sky_horizon.rgb;
    let zenith = frame.sky_zenith.rgb;
    let middle = mix(mix(zenith, horizon, 0.38), horizon * vec3<f32>(0.62, 0.42, 1.05) + zenith * 0.10, dusk);
    let away = acos(clamp(dot(d, to_sun), -1.0, 1.0)) * deg;
    let near = exp(-away / 26.0);

    var c = mix(mix(horizon, middle, smoothstep(-2.0, 17.0, el)), zenith, smoothstep(9.0, 52.0, el));
    c = mix(c, vec3<f32>(1.15, 0.68, 0.26), near * 0.8 * dusk);
    c = mix(c, vec3<f32>(3.2, 2.7, 1.7), smoothstep(1.9, 1.6, away));

    let light = mix(vec3<f32>(1.06, 1.06, 1.04), vec3<f32>(1.12, 0.60, 0.33), dusk);
    let half_tone = mix(vec3<f32>(0.74, 0.86, 1.02), vec3<f32>(0.80, 0.235, 0.235), dusk);
    let shade = mix(vec3<f32>(0.36, 0.49, 0.82), vec3<f32>(0.175, 0.095, 0.265), dusk);
    // thin streaks high up
    let st = round_noise(vec2<f32>(az * 40.0 + el * 0.06, el * 0.42), 40, 71) * 0.6 + round_noise(vec2<f32>(az * 120.0 + el * 0.1, el * 1.1), 120, 72) * 0.4;
    c = mix(c, mix(light, c, 0.35), smoothstep(0.60, 0.80, st) * 0.5 * smoothstep(6.0, 20.0, el));

    let more = (frame.sky_more.x - 0.85) * 0.4;
    var banks = array<vec4<f32>, 4>(vec4<f32>(0.5, 8.0, 112.0, 0.56), vec4<f32>(3.0, 13.0, 80.0, 0.50), vec4<f32>(12.0, 13.0, 72.0, 0.46), vec4<f32>(27.0, 11.0, 48.0, 0.44));
    var seeds = array<i32, 4>(11, 29, 41, 57);
    var hazy = array<f32, 4>(0.50, 0.24, 0.05, 0.05);
    // (across the sky from the sun the light comes from straight behind the eye: the way to it eases round, or a hard
    // seam ran up the clouds there)
    let to = vec2<f32>(-sin(da * 6.2831853) * 70.0, sun_el - el + 18.0);
    let way = to / max(length(to), 0.001);
    for (var n = 0; n < 4; n++) {
        var bank = banks[n];
        bank.w += more;
        let k = seeds[n];
        let t = bank_thick(bank, k, az, el);
        let cover = smoothstep(0.0, 0.035 + 0.01 * f32(n), t);
        if (cover <= 0.0) {
            continue;
        }
        let far = bank.y * 0.10;
        let t2 = bank_thick(bank, k, az + way.x * far / 360.0, el + way.y * far);
        let t3 = bank_thick(bank, k, az + way.x * far * 2.6 / 360.0, el + way.y * far * 2.6);
        let per = i32(bank.z * 0.5);
        let q = vec2<f32>(az, el / 360.0) * bank.z * 0.5;
        var l = clamp((t - t2) * 1.5 + 0.42, 0.0, 1.0) * 0.55 + clamp((t - t3) * 0.8 + 0.40, 0.0, 1.0) * 0.45;
        l += (puffs(q, per, k + 90) - puffs(q + way * 0.22, per, k + 90)) * 0.20;
        l = l * 0.8 + clamp((el - bank.x) / bank.y, 0.0, 1.0) * 0.28;
        var tone = mix(shade, half_tone, smoothstep(0.24, 0.42, l));
        tone = mix(tone, light, smoothstep(0.46, 0.62, l));
        tone = mix(tone, vec3<f32>(1.5, 1.0, 0.45), near * 0.55 * dusk * smoothstep(0.45, 0.7, l));
        tone = mix(tone, vec3<f32>(2.0, 1.45, 0.65), smoothstep(0.10, 0.0, t) * near * 0.8 * dusk);
        c = mix(c, mix(tone, mix(horizon, middle, 0.4), hazy[n]), cover);
    }
    return c;
}

// The sky behind everything: one triangle over the whole screen.
struct SkyOut { @builtin(position) clip: vec4<f32>, @location(0) ndc: vec2<f32> };

@vertex
fn vs_sky(@builtin(vertex_index) i: u32) -> SkyOut {
    var o: SkyOut;
    let xy = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
    o.clip = vec4<f32>(xy, 1.0, 1.0);
    o.ndc = xy;
    return o;
}

@fragment
fn fs_sky(i: SkyOut) -> @location(0) vec4<f32> {
    let far = frame.inv_view_proj * vec4<f32>(i.ndc, 1.0, 1.0);
    let near = frame.inv_view_proj * vec4<f32>(i.ndc, 0.0, 1.0);
    let d = normalize(far.xyz / far.w - near.xyz / near.w);
    let haze = air(frame.camera.xyz + d * max(frame.rays_more.x, 0.1), i.clip.xy);
    var c = sky(d);
    if (frame.sky_ground.w > 0.5) {
        var to_sun = normalize(vec3<f32>(0.3, 0.2, 0.9));
        if (frame.sun_color.a > 0.0) {
            to_sun = -normalize(frame.sun_dir.xyz);
        }
        if (d.z >= 0.0) {
            c = atmosphere(d, to_sun);
            // The sun's disc (dimmed by the air it shines through).
            let disc = smoothstep(0.99985, 0.99995, dot(d, to_sun));
            c += disc * 40.0 * atmosphere(to_sun, to_sun) / max(dot(atmosphere(to_sun, to_sun), vec3<f32>(0.333)), 0.001);
            // Stars, as the sky gets dark.
            let dark = clamp(1.0 - dot(c, vec3<f32>(3.0)), 0.0, 1.0);
            let cell = floor(d * 280.0);
            let star = step(0.9965, hash3(cell)) * hash3(cell + vec3<f32>(7.0)) * frame.rays_more.y * dark;
            c += vec3<f32>(star);
            // The moon, opposite the sun, when it's up.
            let to_moon = -to_sun;
            if (frame.sky_more.z > 0.0 && to_moon.z > -0.05) {
                let m = dot(d, to_moon);
                let disc = smoothstep(0.99955, 0.99970, m);
                // A little darker in places, like the moon's seas.
                let seas = 0.8 + 0.2 * hash3(floor(d * 4000.0));
                c += vec3<f32>(0.92, 0.94, 1.0) * disc * seas * frame.sky_more.z * (0.4 + 0.6 * dark);
                c += vec3<f32>(0.5, 0.55, 0.7) * pow(max(m, 0.0), 400.0) * frame.sky_more.z * 0.05 * dark;
            }
            // Clouds: a layer 2 km up, drifting, lit by the sun and the sky.
            let cover = frame.sky_more.x;
            if (cover > 0.0 && d.z > 0.01) {
                let at = d.xy / d.z * 2000.0 + vec2<f32>(frame.sky_more.y * 6.0, frame.sky_more.y * 2.0);
                let n = fbm2(at * 0.0006);
                let thick = smoothstep(1.0 - cover, 1.0 - cover + 0.35, n);
                let lit = atmosphere(vec3<f32>(0.0, 0.0, 1.0), to_sun) * 1.6 + frame.sun_color.rgb * 0.05 * max(to_sun.z, 0.0);
                let shade = mix(1.0, 0.55, smoothstep(0.0, 1.0, (n - (1.0 - cover)) * 2.0));
                let fade = smoothstep(0.01, 0.15, d.z);
                c = mix(c, lit * shade + vec3<f32>(0.01), thick * fade);
            }
        } else {
            // Below the horizon: the ground, lit a little by the sky.
            c = frame.sky_ground.rgb * (dot(frame.sky_zenith.rgb, vec3<f32>(0.333)) + 0.02);
        }
    }
    if (frame.sky_ground.w <= 0.5 && frame.sky_more.x > 0.0 && d.z > 0.0) {
        var to_sun = normalize(vec3<f32>(0.3, 0.2, 0.9));
        if (frame.sun_color.a > 0.0) {
            to_sun = -normalize(frame.sun_dir.xyz);
        }
        c = painted_sky(d, to_sun);
    }
    let fogged = height_fog(d, 2000.0);
    c = c * fogged.a + fogged.rgb;
    return vec4<f32>(c * haze.a + haze.rgb, 1.0);
}
