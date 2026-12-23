// Where a fall lands (the shared splash look, `Renderer::splash_material`): a ring of churning white water (or for
// molten rock, a bright spreading pool) pushing outward from the foot, breaking up toward its edge.
// The mesh is a disc: uv.x metres out from the middle, uv.y metres round. The material's colour: red = 0 for water,
// 1 for lava; green = the disc's radius (metres); its emissive is lava's hottest orange.

fn sp_hash(p: vec2<f32>) -> f32 {
    // (from the number's own bits: a sine this large differs between graphics cards, and breaks up on some)
    let q = bitcast<vec2<u32>>(p + vec2<f32>(0.0));
    var n = (q.x * 1597334677u) ^ (q.y * 3812015801u);
    n = (n ^ (n >> 15u)) * 2246822519u;
    n = (n ^ (n >> 13u)) * 3266489917u;
    n = n ^ (n >> 16u);
    return f32(n >> 8u) / 16777216.0;
}

fn sp_noise(p0: vec2<f32>) -> f32 {
    let p = vec2<f32>(p0.x * 0.8 - p0.y * 0.6, p0.x * 0.6 + p0.y * 0.8) + vec2<f32>(5.3, 2.9);
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(sp_hash(i), sp_hash(i + vec2<f32>(1.0, 0.0)), u.x), mix(sp_hash(i + vec2<f32>(0.0, 1.0)), sp_hash(i + vec2<f32>(1.0, 1.0)), u.x), u.y);
}

fn hearth_surface(s0: Surface) -> Surface {
    var s = s0;
    let lava = s0.albedo.x > 0.5;
    let big = max(s0.albedo.y, 1.0);
    let t = s0.time;
    let r = s0.uv.x / big;
    let round = s0.uv.y;
    // rings pushed out from the foot, slowing as they spread
    let out = sqrt(max(r, 0.0)) * 6.0 - t * 0.9;
    let churn = sp_noise(vec2<f32>(out * 2.0, round * 0.25)) * 0.6 + sp_noise(vec2<f32>(out * 5.0, round * 0.7)) * 0.4;
    // thick in the middle, breaking up into patches toward the edge
    let thick = 1.0 - smoothstep(0.15, 1.0, r);
    let on = smoothstep(0.62 - 0.45 * thick, 0.7 - 0.45 * thick, churn);
    if (lava) {
        let glow = s0.emissive;
        let white = vec3<f32>(min(glow.x * 1.2, 12.0), glow.y * 1.7 + 0.8, glow.z * 2.0 + 0.3);
        let rings = smoothstep(0.55, 0.6, sp_noise(vec2<f32>(out * 3.0, round * 0.4)));
        s.emissive = mix(glow * 0.8, white, max(thick * thick, rings * thick)) * mix(0.0, 1.0, 1.0 - smoothstep(0.7, 1.0, r));
        s.albedo = vec3<f32>(0.1, 0.05, 0.03);
        s.alpha = 1.0 - smoothstep(0.75, 1.0, r + (churn - 0.5) * 0.3);
        s.rough = 0.7;
        return s;
    }
    // churning white where it lands, foam spreading out over the pool in drifting patches and lines, and ripples
    // running outward from the foot: thin rings, broken, fading as they spread
    let metres = s0.uv.x;
    let ring_p = metres * 0.32 - t * 1.4;
    let ring = (1.0 - smoothstep(0.0, 0.09, abs(fract(ring_p) - 0.5) - 0.38)) * smoothstep(0.35, 0.55, sp_noise(vec2<f32>(round * 0.35, floor(ring_p) * 3.1)));
    let spread = smoothstep(0.55, 0.66, sp_noise(vec2<f32>(out * 1.2, round * 0.12)) * 0.65 + sp_noise(vec2<f32>(out * 4.0 + 3.0, round * 0.5)) * 0.35);
    let foam = max(on, spread * (1.0 - smoothstep(0.55, 1.0, r)) * 0.9);
    let rip = ring * (1.0 - foam) * smoothstep(0.1, 0.25, r) * (1.0 - smoothstep(0.7, 1.0, r));
    let core = 1.0 - smoothstep(0.0, 0.04, r - (0.24 + 0.1 * churn));
    let col = mix(vec3<f32>(0.80, 0.94, 0.99), vec3<f32>(1.0), max(foam, core));
    s.albedo = col * 0.35;
    s.emissive = col * 0.62;
    s.rough = 1.0;
    s.metallic = 0.0;
    // (solid white where it plunges in, its edge ragged: nothing is mirrored in water that's all churned to foam)
    // (drawn solid, cut out in crisp cel shapes: a see-through layer is drawn over by the pool's water)
    let a = max(max(foam, rip), core) * (1.0 - smoothstep(0.85, 1.0, r));
    if (a < 0.5) {
        discard;
    }
    s.alpha = 1.0;
    return s;
}
