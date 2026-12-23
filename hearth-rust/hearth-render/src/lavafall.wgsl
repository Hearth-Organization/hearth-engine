// Molten rock pouring down a cliff (the shared lavafall look, `Renderer::lavafall_material`): heavy, not water in
// orange. A few thick ropes, each lit like a rope: a white-yellow core down its middle, orange to deep red toward its
// sides, its edges sagging and bulging slowly; plates of dark crust riding down on it, breaking and showing the
// glow in their cracks; a white-hot band where it tips over the vent's lip.
// The mesh's uv is packed as the waterfall's (`falls.wgsl`): x metres down from the lip, y = f + 4 k (f across the
// rope from -1 to 1, k the rope's number). The material's colour: red = how fast it moves (metres a second), green =
// how much it glows (0 to 1), blue = how far it falls (metres); its emissive is its hottest orange.

fn lf_hash(p: vec2<f32>) -> f32 {
    // (from the number's own bits: a sine this large differs between graphics cards, and breaks up on some)
    let q = bitcast<vec2<u32>>(p + vec2<f32>(0.0));
    var n = (q.x * 1597334677u) ^ (q.y * 3812015801u);
    n = (n ^ (n >> 15u)) * 2246822519u;
    n = (n ^ (n >> 13u)) * 3266489917u;
    n = n ^ (n >> 16u);
    return f32(n >> 8u) / 16777216.0;
}

fn lf_noise(p0: vec2<f32>) -> f32 {
    let p = vec2<f32>(p0.x * 0.8 - p0.y * 0.6, p0.x * 0.6 + p0.y * 0.8) + vec2<f32>(17.3, 5.1);
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(lf_hash(i), lf_hash(i + vec2<f32>(1.0, 0.0)), u.x), mix(lf_hash(i + vec2<f32>(0.0, 1.0)), lf_hash(i + vec2<f32>(1.0, 1.0)), u.x), u.y);
}

// Crust plates: cells of a grid jittered per cell, their edges the cracks (0 in a crack, 1 in a plate's middle).
fn lf_plates(p: vec2<f32>) -> vec2<f32> {
    let i = floor(p);
    var d1 = 9.0;
    var d2 = 9.0;
    var id = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let c = i + vec2<f32>(f32(x), f32(y));
            let o = vec2<f32>(lf_hash(c), lf_hash(c + 7.7)) * 0.8 + 0.1;
            let d = length(c + o - p);
            if (d < d1) {
                d2 = d1;
                d1 = d;
                id = lf_hash(c + 3.1);
            } else if (d < d2) {
                d2 = d;
            }
        }
    }
    return vec2<f32>(d2 - d1, id);
}

fn hearth_surface(s0: Surface) -> Surface {
    var s = s0;
    let speed = max(s0.albedo.x, 0.2);
    let heat = clamp(s0.albedo.y, 0.0, 1.0);
    let height = max(s0.albedo.z, 1.0);
    let glow = s0.emissive;
    let t = s0.time;
    let down = s0.uv.x;
    let k = floor((s0.uv.y + 2.0) / 4.0);
    let f = s0.uv.y - 4.0 * k;
    let seed = k * 9.31;
    let dn = max(down, 0.0);
    let flow = down - t * speed;
    // the rope's sides sag and bulge slowly: heavy, not torn
    let bulge = lf_noise(vec2<f32>(flow * 0.05, seed)) * 0.7 + lf_noise(vec2<f32>(flow * 0.15, seed + 4.0)) * 0.3;
    let edge = 0.78 + 0.22 * bulge;
    let af = abs(f);
    if (af > edge) {
        discard;
    }
    s.alpha = 1.0;
    let across = af / edge;
    // lit like a rope: hottest down its middle
    let core = 1.0 - smoothstep(0.0, 0.85, across);
    // dark crust plates riding down, fewer near the vent (it's freshly out), cracking open as they go
    // (big, stretched along the flow as they're pulled down; most of the rope stays molten)
    let pl = lf_plates(vec2<f32>(f * 1.5 + seed, flow * 0.03));
    let plate_on = step(0.62 - 0.22 * smoothstep(5.0, height * 0.6, dn), pl.y);
    let crack = smoothstep(0.05, 0.14, pl.x);
    // finer cracks opening inside each plate as it's stretched, a dim glow in them
    let fine = lf_plates(vec2<f32>(f * 5.0 + seed + 3.0, flow * 0.1));
    let fine_crack = 1.0 - smoothstep(0.02, 0.06, fine.x);
    let crust = plate_on * crack * smoothstep(1.5, 8.0, dn) * (0.6 + 0.4 * across) * (1.0 - fine_crack * 0.55);
    // clean anime bands of heat: deep red, orange, a yellow-white core
    let hv = clamp(core * 0.8 + lf_noise(vec2<f32>(flow * 0.2, f * 3.0 + seed)) * 0.35, 0.0, 1.0);
    let deep = vec3<f32>(0.9, 0.14, 0.02);
    let white = vec3<f32>(min(glow.x * 1.25, 12.0), glow.y * 1.8 + 0.9, glow.z * 2.0 + 0.4);
    var e = mix(deep, glow, smoothstep(0.3, 0.38, hv));
    e = mix(e, white, smoothstep(0.75, 0.82, hv) * 0.7);
    // white-hot where it pours over the lip
    let lip = 1.0 - smoothstep(0.0, 5.0, abs(down));
    e = mix(e, white, lip * 0.8);
    s.emissive = e * mix(0.55, 1.0, heat) * (1.0 - crust * 0.9);
    s.albedo = mix(vec3<f32>(0.12, 0.05, 0.03), vec3<f32>(0.06, 0.045, 0.04), crust);
    s.rough = mix(0.5, 0.95, crust);
    s.metallic = 0.0;
    return s;
}
