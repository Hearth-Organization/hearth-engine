// Water (Iron Horizon's causeways, rivers and lakes): see the bottom through it, bent by the waves and fading into
// the water's colour with depth; the sky and what's around reflected in it (traced across the screen, the sky where
// that runs out), the sun's glitter, light rippling on the bottom (caustics) and foam along shores and wakes.
// The world is Z-up, in metres; the surface is flat at its height, its waves are in its normals.

struct W {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    eye_time: vec4<f32>,
    screen: vec4<f32>,       // width, height, refraction, reflections
    center: vec4<f32>,       // centre (z: the surface's height)
    size_flow: vec4<f32>,    // size x, y, flow x, y (m/s)
    absorb: vec4<f32>,       // how much each colour fades a metre, roughness
    scatter: vec4<f32>,      // the water's own colour, ripples (how strong)
    sun_dir: vec4<f32>,      // towards the sun, ripple size (m)
    sun_color: vec4<f32>,    // caustics
    ambient: vec4<f32>,      // foam
    zenith: vec4<f32>,       // has a normal map
    horizon: vec4<f32>,      // has a foam map
    map: vec4<f32>,          // the maps' centre x, y and size x, y (m)
    mirror_view_proj: mat4x4<f32>, // planar reflections: the mirror camera
    mirror: vec4<f32>,       // on, the height it's for, how it falls away along x and y
    waves: vec4<f32>,        // big waves: height, longest length, grid cells across; the open sea (1)
    trains: array<vec4<f32>, 20>, // the open sea's trains of waves (water.rs `Ocean::trains`): way times wavenumber, phase speed, height
    sea: vec4<f32>,          // how sharp its crests, how high it stands, its top at the camera, has a shore map
    shore: vec4<f32>,        // the shore map's middle and size
    fan: vec4<f32>,          // which way the camera looks, how far to each side, the finest step, the farthest
    bend: vec4<f32>,         // one over twice the planet's radius
};

@group(0) @binding(0) var<uniform> w: W;
@group(0) @binding(1) var scene_color: texture_2d<f32>;
@group(0) @binding(2) var scene_depth: texture_depth_2d;
@group(0) @binding(3) var normal_map: texture_2d<f32>;
@group(0) @binding(4) var foam_map: texture_2d<f32>;
@group(0) @binding(5) var samp: sampler;
@group(0) @binding(6) var mirror_tex: texture_2d<f32>;

@group(0) @binding(7) var shore_map: texture_2d<f32>;

struct Out { @builtin(position) clip: vec4<f32>, @location(0) world: vec3<f32>, @location(1) wave_slope: vec2<f32>, @location(2) rest: vec2<f32> };

const RINGS: u32 = 400u;
const SPOKES: u32 = 300u;

// How deep it is and how far off the shore is (metres), by the game's map; far out, both are great.
fn shore_at(p: vec2<f32>) -> vec2<f32> {
    if (w.sea.w < 0.5) { return vec2<f32>(100.0, 1000.0); }
    let uv = (p - w.shore.xy) / w.shore.zw + 0.5;
    if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0))) { return vec2<f32>(100.0, 1000.0); }
    let m = textureSampleLevel(shore_map, samp, uv, 0.0).rg;
    return vec2<f32>(m.x * 25.5, m.y * 255.0);
}

// Swell dies away as the bottom comes up under it (`Ocean::open_over`).
fn open_at(at: vec2<f32>) -> f32 {
    return smoothstep(0.0, 1.0, at.x / (2.4 * w.sea.y + 0.9)) * (0.35 + 0.65 * smoothstep(0.0, 220.0, at.y));
}

struct Sea { off: vec3<f32>, slope: vec2<f32>, fold: f32 };

// The open sea at the water that lies at `p` when it's calm: where it's carried to, how it slopes there, and how far it's
// folded together (over 0: a crest so sharp it breaks). `fine`: the shortest wave worth drawing here (metres).
fn sea_at(p: vec2<f32>, t: f32, open: f32, fine: f32, count: i32) -> Sea {
    var o: Sea;
    var a = vec3<f32>(0.0);
    var g = vec2<f32>(0.0);
    for (var k = 0; k < count; k++) {
        let q = w.trains[k];
        let n = length(q.xy);
        let long = 6.2831853 / n;
        let keep = smoothstep(fine, fine * 2.6, long);
        if (keep <= 0.0) { break; }
        let ph = dot(q.xy, p) - q.z * t + f32(k) * 2.399;
        let s = sin(ph);
        let c = cos(ph);
        let high = q.w * open * keep;
        let d = q.xy / n;
        o.off += vec3<f32>(-d * s * high * w.sea.x, c * high);
        g -= q.xy * s * high;
        a += vec3<f32>(d.x * d.x, d.x * d.y, d.y * d.y) * (n * c * high * w.sea.x);
    }
    // (the slope as it lies in the world, the water having been drawn together under the crests)
    let m00 = 1.0 - a.x;
    let m11 = 1.0 - a.z;
    let j = m00 * m11 - a.y * a.y;
    let safe = max(j, 0.18);
    o.slope = vec2<f32>(g.x * m11 + g.y * a.y, g.x * a.y + g.y * m00) / safe;
    o.fold = 1.0 - j;
    return o;
}

// Breakers: walls of water rolling in on a shore, steep before and long behind, higher where it shoals and gone at the
// beach. Gives the height, how much of it is white, and how steep it is toward the shore.
fn breaker(p: vec2<f32>, at: vec2<f32>, t: f32, step: f32) -> vec3<f32> {
    let off = at.y;
    if (off > 120.0 || off <= 0.0) { return vec3<f32>(0.0); }
    let long = 15.0 + 5.0 * min(w.sea.y, 3.0);
    let every = 6.0 + 1.2 * min(w.sea.y, 3.0);
    let ph = off / long + t / every + (noise(p * 0.011) - 0.5) * 2.2;
    let f = fract(ph);
    // each wall is higher in some places than others, and they come in sets
    // (a wall's own from its foot, over its top and down its back: changed over in the trough, where it doesn't show)
    let own = floor(ph + 0.35);
    let part = smoothstep(0.25, 0.62, noise(p * 0.028 + vec2<f32>(own * 7.31, own * 3.7)));
    let sets = 0.55 + 0.45 * sin(own * 0.9);
    let tall = min(0.16 + w.sea.y * 0.42, at.x * 0.62 + 0.05) * (1.0 - smoothstep(45.0, 120.0, off)) * (0.35 + 0.65 * part) * sets;
    let back = exp(-f * 4.2);
    // (never steeper than the surface has corners for)
    let sharp = min(17.0, long / max(step, 0.05) * 0.7);
    let front = exp(-(1.0 - f) * sharp);
    let h = tall * max(back, front);
    let breaking = (1.0 - smoothstep(0.9, 2.6 + w.sea.y, at.x));
    let lace = noise(p * 1.7) * 0.45 + noise(p * 4.9 + vec2<f32>(t * 0.2, 0.0)) * 0.33 + noise(p * 13.0 - vec2<f32>(0.0, t * 0.5)) * 0.22;
    // the lip as it falls, and the churned water at its foot: thick, but torn, never one flat white
    let lip = max(smoothstep(0.30, 0.95, front), 1.0 - smoothstep(0.02, 0.16, f)) * part;
    var white = smoothstep(0.78 - lip * 0.62, 0.92 - lip * 0.50, lace + 0.10) * smoothstep(0.02, 0.25, lip);
    // the torn sheet it leaves behind it
    white = max(white, (1.0 - smoothstep(0.05, 0.62, f)) * smoothstep(0.40 + f * 0.5, 0.62 + f * 0.5, lace) * 0.9);
    let steep = tall * select(-4.2 * back, sharp * front, front > back) / long;
    return vec3<f32>(h, white * breaking, steep);
}

// The big waves (water.rs `wave_at`, the same sums): height and slope.
fn gerstner(p: vec2<f32>, t: f32) -> vec4<f32> {
    let base = atan2(w.size_flow.w, w.size_flow.z);
    var lf = array<f32, 4>(1.0, 0.61, 0.37, 0.23);
    var af = array<f32, 4>(0.5, 0.27, 0.15, 0.08);
    var turn = array<f32, 4>(0.0, 0.6, -0.9, 1.7);
    var z = 0.0;
    var slope = vec2<f32>(0.0);
    for (var k = 0; k < 4; k++) {
        let a = base + turn[k];
        let d = vec2<f32>(cos(a), sin(a));
        let wl = max(w.waves.y * lf[k], 0.1);
        let kk = 6.2831853 / wl;
        let c = sqrt(9.8 / kk);
        let ph = kk * (dot(d, p) - c * t);
        let amp = w.waves.x * af[k];
        z += amp * sin(ph);
        slope += amp * kk * d * cos(ph);
    }
    return vec4<f32>(z, slope, 0.0);
}

@vertex
fn vs_water(@builtin(vertex_index) vi: u32) -> Out {
    var corners = array<vec2<f32>, 6>(vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0));
    var o: Out;
    o.wave_slope = vec2<f32>(0.0);
    o.rest = vec2<f32>(0.0);
    if (w.waves.w > 0.5) {
        // the open sea: rings and spokes round the camera, each ring a little farther than the last
        let cell = vi / 6u;
        let c = (corners[vi % 6u] + 1.0) * 0.5;
        let j = f32(cell / SPOKES) + c.x;
        let i = f32(cell % SPOKES) + c.y;
        let grow = log(w.fan.w / w.fan.z + 1.0) / f32(RINGS);
        let far = w.fan.z * (exp(j * grow) - 1.0);
        let a = w.fan.x + (i / f32(SPOKES) * 2.0 - 1.0) * w.fan.y;
        // (from a little behind her, when she only looks ahead)
        let back = select(vec2<f32>(0.0), vec2<f32>(cos(w.fan.x), sin(w.fan.x)) * -(2.0 + w.fan.z * 4.0), w.fan.y < 3.0);
        let p = w.eye_time.xy + back + vec2<f32>(cos(a), sin(a)) * far;
        let step = max((far + w.fan.z) * grow, far * w.fan.y * 2.0 / f32(SPOKES));
        let q = p - w.size_flow.zw * w.eye_time.w;
        let at = shore_at(p);
        let s = sea_at(q, w.eye_time.w, open_at(at), step * 1.6, 20);
        var up = s.off;
        if (step < 6.0 && w.sea.w > 0.5) {
            up.z += breaker(p, at, w.eye_time.w, step).x * (1.0 - smoothstep(1.8, 4.5, step));
            // the wash: it runs up the sand and draws back
            up.z += sin(w.eye_time.w * 0.85 + noise(p * 0.02) * 7.0) * (0.10 + 0.05 * min(w.sea.y, 3.0)) * exp(-at.y / 16.0) * (1.0 - smoothstep(2.0, 6.0, step));
        }
        let v = vec3<f32>(p + up.xy, w.center.z + up.z + dot(p - w.center.xy, w.mirror.zw) - dot(p, p) * w.bend.x);
        o.clip = w.view_proj * vec4<f32>(v, 1.0);
        o.world = v;
        o.rest = p;
        return o;
    }
    if (w.waves.x <= 0.0) {
        let c = corners[vi];
        let off = c * w.size_flow.xy * 0.5;
        let p = vec3<f32>(w.center.xy + off, w.center.z + dot(off, w.mirror.zw));
        o.clip = w.view_proj * vec4<f32>(p, 1.0);
        o.world = p;
        return o;
    }
    // A grid of cells whose corners ride the waves.
    let g = u32(w.waves.z);
    let cell = vi / 6u;
    let corner = (corners[vi % 6u] + 1.0) * 0.5;
    let cxy = (vec2<f32>(f32(cell % g), f32(cell / g)) + corner) / f32(g) * 2.0 - 1.0;
    let flat = w.center.xy + cxy * w.size_flow.xy * 0.5;
    let wave = gerstner(flat, w.eye_time.w);
    let p = vec3<f32>(flat, w.center.z + wave.x);
    o.clip = w.view_proj * vec4<f32>(p, 1.0);
    o.world = p;
    o.wave_slope = wave.yz;
    return o;
}

fn world_at(uv: vec2<f32>) -> vec3<f32> {
    let size = vec2<i32>(w.screen.xy);
    let px = clamp(vec2<i32>(uv * w.screen.xy), vec2<i32>(0), size - 1);
    let d = textureLoad(scene_depth, px, 0);
    let q = w.inv_view_proj * vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, d, 1.0);
    return q.xyz / q.w;
}

fn depth_at(uv: vec2<f32>) -> f32 {
    let size = vec2<i32>(w.screen.xy);
    return textureLoad(scene_depth, clamp(vec2<i32>(uv * w.screen.xy), vec2<i32>(0), size - 1), 0);
}

// Small waves: travelling ripples, their slopes (the surface's tilt) worked out exactly. `fw` is how many metres
// one pixel covers here: a ripple shorter than a few pixels can't be drawn, only flickers into bands (the moire on
// far water), so it fades out there and the far water settles into a calm mirror, as it looks to the eye.
fn ripples(p: vec2<f32>, t: f32, fw: f32) -> vec2<f32> {
    let k = 6.2831853 / max(w.sun_dir.w, 0.05);
    var slope = vec2<f32>(0.0);
    var dirs = array<vec2<f32>, 7>(vec2<f32>(1.0, 0.2), vec2<f32>(-0.4, 1.0), vec2<f32>(0.7, -0.7), vec2<f32>(-0.9, -0.3), vec2<f32>(0.2, 0.95), vec2<f32>(0.95, 0.55), vec2<f32>(-0.6, -0.8));
    // uneven lengths (no two a simple ratio apart), so the crests never fall into step
    var scales = array<f32, 7>(1.0, 0.77, 0.58, 0.43, 0.29, 0.21, 0.137);
    var phase = array<f32, 7>(0.0, 1.7, 4.1, 2.6, 5.3, 0.9, 3.4);
    // the whole field is warped by a slow noise a few ripples across, so no set of crests runs straight and evenly
    // spaced for long; each ripple's crests also sway from place to place
    let wl = max(w.sun_dir.w, 0.05);
    let warp = vec2<f32>(noise(p / (wl * 4.0) + vec2<f32>(3.1, 0.0)), noise(p / (wl * 4.0) + vec2<f32>(0.0, 8.7))) - 0.5;
    let pw = p + warp * wl * 2.2;
    let gusts = noise(p / (wl * 9.0) + vec2<f32>(t * 0.03, 1.3));
    for (var i = 0; i < 7; i = i + 1) {
        // (a heading that turned from place to place, dotted with the position far from the map's middle, made
        // the phase race and drew fine rings near the eye: the crests wander by a warp of the phase instead)
        let d = normalize(dirs[i]);
        let side = vec2<f32>(-d.y, d.x);
        let sway = (noise(p / (wl * 6.0) + vec2<f32>(f32(i) * 5.3, 2.0)) - 0.5) * 2.4 * (noise(vec2<f32>(dot(side, p) / (wl * 3.0), f32(i) * 1.7)) - 0.5) * 2.0;
        let kk = k / scales[i];
        let len = 6.2831853 / kk;
        // (the warp squeezes a ripple to about two thirds of its length in places, so it fades out sooner)
        let keep = smoothstep(fw * 7.0, fw * 22.0, len);
        if (keep <= 0.0) { continue; }
        let speed = sqrt(9.81 / kk); // deep water: longer waves are faster
        // each ripple's crests bend a little (a slow warp), so they never line up into a regular grid
        let bend = (noise(p * (0.07 / scales[i]) + vec2<f32>(phase[i], 0.0)) - 0.5) * 2.5;
        let ph = dot(d, pw - w.size_flow.zw * t) * kk - speed * kk * t + phase[i] + bend + sway * 3.0;
        // patches of rougher and calmer water (wind gusts), the long ripples most
        let gust = mix(0.35, 1.25, smoothstep(0.2, 0.8, gusts)) * (1.0 - 0.3 * scales[i]);
        slope = slope + d * cos(ph) * scales[i] * 0.08 * keep * gust;
    }
    // and a soft broken chop on top: the slope of a drifting noise, its own size about a ripple's
    let q = (p - w.size_flow.zw * t * 1.1) / max(w.sun_dir.w, 0.05);
    let e = 0.15;
    let keep2 = smoothstep(fw * 4.0, fw * 12.0, w.sun_dir.w * 0.6);
    let n0 = noise(q * 1.7 + vec2<f32>(t * 0.21, -t * 0.17));
    let nx = noise((q + vec2<f32>(e, 0.0)) * 1.7 + vec2<f32>(t * 0.21, -t * 0.17));
    let ny = noise((q + vec2<f32>(0.0, e)) * 1.7 + vec2<f32>(t * 0.21, -t * 0.17));
    slope = slope + vec2<f32>(nx - n0, ny - n0) / e * 0.05 * keep2;
    return slope;
}

// Light on the bottom, focused by the waves into a moving net of bright lines.
fn caustic(p: vec2<f32>, t: f32) -> f32 {
    var c = 0.0;
    var q = p * 1.3;
    for (var i = 0; i < 3; i = i + 1) {
        let a = sin(q.x + sin(q.y * 1.7 + t * 0.9) + t * 0.6);
        let b = sin(q.y + sin(q.x * 1.3 - t * 0.7) - t * 0.5);
        c = c + pow(1.0 - abs(a * b), 6.0);
        q = q * 1.9 + vec2<f32>(3.1, 1.7);
    }
    return c / 3.0;
}

fn hash2(p: vec2<f32>) -> f32 {
    // (from the number's own bits: a sine this large differs between graphics cards, and breaks up on some)
    let q = bitcast<vec2<u32>>(p + vec2<f32>(0.0));
    var n = (q.x * 1597334677u) ^ (q.y * 3812015801u);
    n = (n ^ (n >> 15u)) * 2246822519u;
    n = (n ^ (n >> 13u)) * 3266489917u;
    n = n ^ (n >> 16u);
    return f32(n >> 8u) / 16777216.0;
}

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash2(i), hash2(i + vec2<f32>(1.0, 0.0)), u.x), mix(hash2(i + vec2<f32>(0.0, 1.0)), hash2(i + vec2<f32>(1.0, 1.0)), u.x), u.y);
}

// Under the water: everything seen fades into the water's colour with the distance through it.
struct Full { @builtin(position) clip: vec4<f32> };

@vertex
fn vs_full(@builtin(vertex_index) vi: u32) -> Full {
    var o: Full;
    let p = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
    o.clip = vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
    return o;
}

@fragment
fn fs_under(f: Full) -> @location(0) vec4<f32> {
    let eye = w.eye_time.xyz;
    let uv = f.clip.xy / w.screen.xy;
    // (inside a ship's hull it's dry, however deep she sits)
    let muv = (eye.xy - w.map.xy) / max(w.map.zw, vec2<f32>(0.001)) + 0.5;
    if (w.horizon.w > 0.5 && all(muv >= vec2<f32>(0.0)) && all(muv <= vec2<f32>(1.0))) {
        if (textureSampleLevel(foam_map, samp, muv, 0.0).a < 0.5) { discard; }
    }
    let top = w.center.z + w.sea.z;
    let col = textureSampleLevel(scene_color, samp, uv, 0.0).rgb;
    var far = 400.0;
    if (depth_at(uv) < 1.0) {
        far = distance(eye, world_at(uv));
    }
    let p = select(eye + normalize(world_at(uv) - eye) * far, world_at(uv), depth_at(uv) < 1.0);
    // Only the part of the way that's under the surface.
    var len = far;
    if (p.z > top) {
        len = far * clamp((top - eye.z) / max(p.z - eye.z, 1e-4), 0.0, 1.0);
    }
    let lit = w.ambient.rgb + w.sun_color.rgb * (0.25 + 0.5 * max(w.sun_dir.z, 0.0));
    let fade = exp(-w.absorb.rgb * len);
    return vec4<f32>(col * fade + w.scatter.rgb * lit * (1.0 - fade), 1.0);
}

@fragment
fn fs_water(i: Out) -> @location(0) vec4<f32> {
    let t = w.eye_time.w;
    let eye = w.eye_time.xyz;
    let uv = i.clip.xy / w.screen.xy;
    // The surface's tilt: the ripples, and the game's own waves (a compute shader's normal map: wakes).
    // how many metres a pixel covers here (the surface seen at a glance covers more)
    let fw = max(length(fwidth(i.world.xy)), 0.001);
    var slope = ripples(i.world.xy, t, fw) * w.scatter.w + i.wave_slope;
    let ocean = w.waves.w > 0.5;
    var caps = 0.0;
    var surf = 0.0;
    var crest = 0.0;
    if (ocean) {
        let q = i.rest - w.size_flow.zw * t;
        let at = shore_at(i.rest);
        let open = open_at(at);
        let s = sea_at(q, t, open, fw * 2.2, 20);
        slope = slope * (0.55 + 0.45 * open) + s.slope;
        crest = s.off.z / max(w.sea.y, 0.2);
        let off = distance(w.eye_time.xyz, i.world);
        // Whitecaps: where a crest folds over it breaks, and the white stays on the water a while after, tearing into lace
        // as it sinks (looked back for: how folded the same water was a moment ago).
        let breaks = mix(0.72, 0.30, smoothstep(0.4, 3.0, w.sea.y));
        var fresh = smoothstep(breaks, breaks + 0.16, s.fold);
        if (off < 700.0) {
            for (var b = 1; b < 4; b++) {
                let was = sea_at(q, t - f32(b) * 0.75, open, max(fw * 2.2, 3.0), 13);
                fresh = max(fresh, smoothstep(breaks - 0.05, breaks + 0.15, was.fold) * (0.86 - 0.20 * f32(b)));
            }
        }
        let lace = noise(q * 0.9) * 0.45 + noise(q * 2.7 + vec2<f32>(t * 0.10, 0.0)) * 0.35 + noise(q * 7.1 - vec2<f32>(0.0, t * 0.16)) * 0.20;
        caps = fresh * smoothstep(0.78 - fresh * 0.75, 0.90 - fresh * 0.55, lace + 0.12);
        // long streaks of old foam drawn out down the wind, when it blows
        let along = normalize(w.trains[0].xy);
        let sq = vec2<f32>(dot(q, along) * 0.045, dot(q, vec2<f32>(-along.y, along.x)) * 0.42);
        caps = max(caps, smoothstep(0.66, 0.84, noise(sq) * 0.65 + lace * 0.42) * 0.55 * smoothstep(1.0, 3.2, w.sea.y) * open);
        if (w.sea.w > 0.5) {
            let b = breaker(i.rest, at, t, fw);
            surf = b.y;
            let e = 9.0;
            let toward = vec2<f32>(shore_at(i.rest + vec2<f32>(e, 0.0)).y - shore_at(i.rest - vec2<f32>(e, 0.0)).y, shore_at(i.rest + vec2<f32>(0.0, e)).y - shore_at(i.rest - vec2<f32>(0.0, e)).y);
            slope += normalize(toward + vec2<f32>(1e-5, 0.0)) * clamp(b.z, -1.6, 1.6) * step(0.001, dot(toward, toward));
            crest = max(crest, b.x / max(w.sea.y, 0.3));
        }
    }
    let muv = (i.world.xy - w.map.xy) / max(w.map.zw, vec2<f32>(0.001)) + 0.5;
    let in_map = all(muv >= vec2<f32>(0.0)) && all(muv <= vec2<f32>(1.0));
    // where the game's own water says it's dry (its foam picture see-through there), there's none of this sheet
    if (in_map && w.horizon.w > 0.5) {
        if (textureSampleLevel(foam_map, samp, muv, 0.0).a < 0.5) {
            discard;
        }
    }
    if (w.zenith.w > 0.5 && in_map) {
        let nm = textureSampleLevel(normal_map, samp, muv, 0.0).xyz * 2.0 - 1.0;
        slope = slope + nm.xy / max(nm.z, 0.2);
    }
    let n = normalize(vec3<f32>(-slope, 1.0));
    let v = normalize(eye - i.world);
    let surface_dist = distance(eye, i.world);
    // Seen from under the water: the world above through a bright window straight overhead (bent by the waves),
    // the water's own colour mirrored back beyond it, both dimmed by the water between.
    if (eye.z < w.center.z + select(dot(eye.xy - w.center.xy, w.mirror.zw), w.sea.z, ocean)) {
        let up_cos = max(dot(-v, vec3<f32>(0.0, 0.0, 1.0)), 0.0);
        let window = smoothstep(0.62, 0.72, up_cos); // past about 48 degrees from straight up, it's a mirror
        let above = textureSampleLevel(scene_color, samp, uv + n.xy * 0.03, 0.0).rgb;
        let lit_u = w.ambient.rgb + w.sun_color.rgb * (0.25 + 0.5 * max(w.sun_dir.z, 0.0));
        let fade_u = exp(-w.absorb.rgb * surface_dist);
        let seen = mix(w.scatter.rgb * lit_u, above, window);
        return vec4<f32>(seen * fade_u + w.scatter.rgb * lit_u * (1.0 - fade_u), 1.0);
    }

    // What's under it: straight through first, to know how deep it is here.
    let bottom0 = world_at(uv);
    let sky0 = depth_at(uv) >= 1.0;
    let deep0 = select(max(distance(eye, bottom0) - surface_dist, 0.0), 1000.0, sky0);
    // how fast that depth changes across a pixel: the shore line is drawn a steady couple of pixels wide whatever
    // the bank's slope, so it runs on unbroken where the bank steepens instead of thinning away
    let ddeep = clamp(fwidth(deep0), 1e-4, 0.5);
    // Bent by the waves (more where it's deeper), but never onto something in front of the water.
    var ruv = uv + n.xy * w.screen.z * 0.04 * clamp(deep0, 0.0, 1.0);
    let bent = world_at(ruv);
    if (depth_at(ruv) < 1.0 && distance(eye, bent) < surface_dist) {
        ruv = uv;
    }
    let bottom = world_at(ruv);
    let sky_under = depth_at(ruv) >= 1.0;
    let deep = select(max(distance(eye, bottom) - surface_dist, 0.0), 1000.0, sky_under);
    var under = textureSampleLevel(scene_color, samp, ruv, 0.0).rgb;
    // Caustics on the bottom: brightest in the shallows, under the sun.
    let sun_on = max(w.sun_dir.z, 0.0);
    let below = max(i.world.z - bottom.z, 0.0);
    under = under * (1.0 + w.sun_color.w * caustic(bottom.xy, t) * 2.0 * exp(-below * 0.35) * sun_on * select(1.0, 0.0, sky_under));
    // Through the water: each colour fades with the distance travelled in it; the water's own colour comes in.
    let fade = exp(-w.absorb.rgb * deep);
    let lit = w.ambient.rgb + w.sun_color.rgb * (0.25 + 0.5 * sun_on);
    var water = under * fade + w.scatter.rgb * lit * (1.0 - fade);
    if (ocean) {
        // the sea's own colour runs from deep blue in the troughs to green in the crests, where the light comes through them
        let tops = smoothstep(-0.10, 0.55, crest);
        let toward = pow(clamp(dot(-v, normalize(vec3<f32>(w.sun_dir.xy, w.sun_dir.z * 0.4))) * 0.5 + 0.5, 0.0, 1.0), 4.0);
        let thin = clamp(1.0 - abs(dot(n, v)), 0.0, 1.0);
        water = mix(water * 0.86, water * 1.12, tops);
        water += vec3<f32>(0.010, 0.150, 0.145) * lit * tops * (0.22 + 1.15 * toward * (0.35 + thin)) * (1.0 - fade.g);
        // cat's paws: patches the wind has roughened, far and wide
        water *= 0.90 + 0.20 * noise(i.world.xy * 0.0042 + vec2<f32>(t * 0.006, 0.0));
    }

    // Reflected: traced across the screen, the sky where that finds nothing.
    let r = reflect(-v, n);
    let up = clamp(r.z, 0.0, 1.0);
    var reflected = mix(w.horizon.rgb, w.zenith.rgb, sqrt(up));
    if (w.screen.w > 0.0) {
        var p = i.world;
        var stride = 0.3;
        for (var k = 0; k < 40; k = k + 1) {
            p = p + r * stride;
            stride = stride * 1.12;
            let c = w.view_proj * vec4<f32>(p, 1.0);
            if (c.w <= 0.0) { break; }
            let s = c.xyz / c.w;
            let suv = vec2<f32>(s.x * 0.5 + 0.5, 0.5 - s.y * 0.5);
            if (any(suv < vec2<f32>(0.0)) || any(suv > vec2<f32>(1.0))) { break; }
            let d = depth_at(suv);
            if (d < 1.0 && s.z > d) {
                let hit = world_at(suv);
                if (distance(hit, p) < stride * 2.0 + 0.2 && hit.z > i.world.z - 0.05) {
                    let edge = min(min(suv.x, 1.0 - suv.x), min(suv.y, 1.0 - suv.y));
                    reflected = mix(reflected, textureSampleLevel(scene_color, samp, suv, 0.0).rgb, smoothstep(0.0, 0.08, edge) * w.screen.w);
                }
                break;
            }
        }
    }
    // Planar: the mirror view (what's above the water, off screen too), bent by the waves. Where the waves bend it
    // faster than a pixel or two from one pixel to the next, fine detail in it (a cliff's streaks) would shimmer into
    // rings, so it's softened there by as much as it's bent.
    let q = vec3<f32>(i.world.xy + n.xy * (0.4 + w.absorb.w * 1.5), i.world.z);
    let mc = w.mirror_view_proj * vec4<f32>(q, 1.0);
    let ms = mc.xy / max(abs(mc.w), 1e-4);
    let muv0 = vec2<f32>(ms.x * 0.5 + 0.5, 0.5 - ms.y * 0.5);
    let spread = min(length(fwidth(muv0)) * 0.9, 8.0 / max(w.screen.x, 1.0));
    if (w.mirror.x > 0.5 && mc.w > 0.0) {
        let muv = clamp(muv0, vec2<f32>(0.001), vec2<f32>(0.999));
        var seen = textureSampleLevel(mirror_tex, samp, muv, 0.0).rgb * 0.36;
        let o1 = vec2<f32>(spread, spread * 0.35);
        let o2 = vec2<f32>(-spread * 0.35, spread);
        seen += textureSampleLevel(mirror_tex, samp, clamp(muv + o1, vec2<f32>(0.001), vec2<f32>(0.999)), 0.0).rgb * 0.16;
        seen += textureSampleLevel(mirror_tex, samp, clamp(muv - o1, vec2<f32>(0.001), vec2<f32>(0.999)), 0.0).rgb * 0.16;
        seen += textureSampleLevel(mirror_tex, samp, clamp(muv + o2, vec2<f32>(0.001), vec2<f32>(0.999)), 0.0).rgb * 0.16;
        seen += textureSampleLevel(mirror_tex, samp, clamp(muv - o2, vec2<f32>(0.001), vec2<f32>(0.999)), 0.0).rgb * 0.16;
        reflected = mix(reflected, seen, clamp(w.screen.w, 0.0, 1.0));
    }
    let rough = clamp(w.absorb.w + select(0.0, 0.10 + 0.22 * smoothstep(60.0, 2500.0, surface_dist), ocean), 0.02, 1.0);
    let fres = 0.02 + 0.98 * pow(1.0 - max(dot(n, v), 0.0), 5.0);
    var col = mix(water, reflected, fres * (1.0 - rough * 0.5));
    // The sun's glitter on the waves.
    // drawn the way anime draws it: hard-edged sparkles where the sun catches a ripple, not a soft smear
    let shine = pow(max(dot(r, normalize(w.sun_dir.xyz)), 0.0), mix(2000.0, 60.0, rough)) * mix(40.0, 3.0, rough);
    let sparkle = smoothstep(0.55, 0.75, shine) * 3.0 + shine * 0.15;
    col = col + w.sun_color.rgb * sparkle * sun_on;

    // Foam: along shores and around what stands in the water (shallow), and where the game's foam map says (wakes).
    // Drawn as anime draws a shore: a clean white line where the water meets the land, and a second, thinner,
    // broken line a little way out that laps in and out with the waves.
    let flowp = i.world.xy - w.size_flow.zw * t;
    let wobble = noise(flowp * 0.35 + vec2<f32>(t * 0.08, 0.0));
    let lap = 0.5 + 0.5 * sin(t * 0.9 + wobble * 6.0);
    // The shore is measured in feet across the map, not in depth: depth over a gentle bank changes slowly and
    // over a steep one fast, so a depth line came out as the ground's straight triangle edges on one bank and a
    // wide blotch on another. Depth over its slope is the distance to the shoreline; the white band reaches a
    // wavy distance out from it, so its edge is one soft curve whatever the ground beneath.
    // (straight down, not along the view: along a low view ray the depth jitters by feet far off)
    let below0 = select(max(i.world.z - bottom0.z, 0.0), 1000.0, sky0);
    let bank = clamp(fwidth(below0) / fw, 0.02, 60.0);
    let dist = below0 / bank;
    // grass blades or rocks just under the surface make the depth jump from pixel to pixel: no foam there
    // and only in the shallows: out in the river the bed's creases would draw dotted lines
    let calm = (1.0 - smoothstep(2.5, 6.0, bank)) * (1.0 - smoothstep(0.8, 1.6, below0));
    // where the bed's slope jumps from one pixel to the next (a crease, a stone) the distance is not to be trusted
    // something standing in the water (a swimmer's legs, a post, a quay's wall) isn't a shore: a line round it at the
    // waterline, none on its sides below
    let side = cross(dpdx(bottom0), dpdy(bottom0));
    let sheer = smoothstep(0.9, 1.9, length(side.xy) / max(abs(side.z), 1e-9)) * (1.0 - smoothstep(30.0, 60.0, surface_dist));
    let calm2 = calm * (1.0 - smoothstep(0.35, 0.8, fwidth(bank) / bank)) * (1.0 - sheer * smoothstep(0.05, 0.14, below0));
    let wav = (noise(i.world.xy * 0.09 + vec2<f32>(3.0, 1.0)) - 0.5) * 2.0 + (noise(i.world.xy * 0.31 + vec2<f32>(t * 0.05, 0.0)) - 0.5) * 0.7;
    // the band's outer edge swells and narrows along the shore, so the ground's straight runs read as a curve
    let reach = max(0.45 + 0.2 * lap + wav * 0.35, 0.12);
    let soft = max(fwidth(dist) * 1.5, 0.05);
    let edge = 1.0 - smoothstep(reach - soft, reach + soft, dist);
    // brightest at the very edge, a touch paler toward the shore: drawn foam, not a painted stripe
    // broken into dashes along the shore that drift with the water, and fading off into the distance (far off it
    // would be thinner than a pixel, so it's let go rather than left as a thick painted stripe)
    let breaks = smoothstep(0.32, 0.52, noise(flowp * 0.45 + vec2<f32>(t * 0.05, 7.0)) * 0.7 + noise(i.world.xy * 1.6) * 0.3);
    let far_fade = 1.0 - smoothstep(90.0, 420.0, surface_dist);
    let line1 = edge * mix(0.65, 0.95, smoothstep(reach * 0.3, reach, dist)) * mix(0.35, 1.0, breaks) * far_fade * calm2;
    // a soft wash of paler water past the band
    let wash = (1.0 - smoothstep(reach, reach + 3.0, dist)) * 0.16 * mix(0.4, 1.0, far_fade) * calm2;
    let at2 = reach + 1.6 + 0.8 * lap + wav;
    let line2 = (1.0 - smoothstep(0.0, max(soft * 1.2, 0.08), abs(dist - at2))) * smoothstep(0.35, 0.6, noise(flowp * 0.5 + vec2<f32>(0.0, t * 0.2))) * far_fade * calm2;
    var foam = max(max(line1, line2 * 0.7), wash);
    var white = 0.0;
    // white water where the flow is fast: broken patches drifting with it (still water has none)
    let pattern = smoothstep(0.45, 0.8, noise(flowp * 3.0 + vec2<f32>(t * 0.3, 0.0)) * 0.6 + noise(flowp * 9.0 - vec2<f32>(0.0, t * 0.5)) * 0.4);
    let fast = smoothstep(0.8, 2.0, length(w.size_flow.zw));
    foam = max(foam, smoothstep(0.1, 0.2, deep0) * (1.0 - smoothstep(0.2, 0.6, deep0)) * pattern * 0.3 * fast);
    if (w.horizon.w > 0.5 && in_map) {
        // (the game's own white water: solid where it's thick, breaking into patches as it thins; seen from afar too)
        let churned = textureSampleLevel(foam_map, samp, muv, 0.0).r;
        white = smoothstep(0.42, 0.56, churned * 1.15 + (pattern - 0.5) * 0.45) * smoothstep(0.02, 0.12, churned);
    }
    if (ocean) {
        // the sea's edge moves up and down a beach all the time, so its foam goes by how thin the water is: solid at the very
        // lip, torn into lace behind it
        let lace = noise(i.world.xy * 1.1 + vec2<f32>(t * 0.06, 0.0)) * 0.6 + noise(i.world.xy * 3.7) * 0.4;
        let lip = 1.0 - smoothstep(0.02, 0.07 + 0.05 * lap, below0);
        let torn = (1.0 - smoothstep(0.05, 0.34 + 0.12 * lap, below0)) * smoothstep(0.50, 0.60, lace);
        foam = max(lip * 0.95, torn * 0.8) * far_fade * (1.0 - sheer * smoothstep(0.05, 0.14, below0));
    }
    // too far to draw a line a few centimetres wide: fade it as it shrinks under a pixel
    let f = max(clamp(foam * w.ambient.w, 0.0, 1.0) * (1.0 - smoothstep(0.15, 0.6, fw)), white * min(w.ambient.w, 1.0) * 0.92);
    col = mix(col, vec3<f32>(0.95, 0.97, 1.0) * (lit * 0.85 + 0.15), f);
    if (ocean) {
        let foamy = max(caps * (1.0 - 0.45 * smoothstep(900.0, 5000.0, surface_dist)), surf);
        // (thick foam is bright and a little blue in its hollows; it takes the light as snow does)
        let froth = 0.80 + 0.20 * smoothstep(0.35, 0.65, noise(i.rest * 5.3 + vec2<f32>(t * 0.12, 0.0)) * 0.6 + noise(i.rest * 14.0) * 0.4);
        let bright = min(lit * (0.52 + 0.24 * clamp(n.z, 0.0, 1.0)) + 0.08, vec3<f32>(0.92)) * froth;
        col = mix(col, vec3<f32>(0.93, 0.97, 1.0) * bright, clamp(foamy, 0.0, 1.0) * 0.94);
    }
    return vec4<f32>(col, 1.0);
}
