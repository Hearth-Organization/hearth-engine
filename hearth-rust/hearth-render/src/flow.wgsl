// Real falling water (the shared look, `Renderer::flow_material`, on `hearth_game::flow::Fall::mesh`): every parcel of
// water is a card stretched the way it moves, cut to a torn, tapering lick of water and painted in flat anime tones:
// white where the strand is thick or broken into air, clear blue where it's thin or behind. Its uv.x packs the card's
// own number (whole part) and how far along it is; uv.y how lit it is (0 to 31), how white (times 32, 0 to 7) and
// how far across. The material's colour is its shadow blue.

fn fl_hash(p: vec2<f32>) -> f32 {
    // (from the number's own bits: a sine this large differs between graphics cards, and breaks up on some)
    let q = bitcast<vec2<u32>>(p + vec2<f32>(0.0));
    var n = (q.x * 1597334677u) ^ (q.y * 3812015801u);
    n = (n ^ (n >> 15u)) * 2246822519u;
    n = (n ^ (n >> 13u)) * 3266489917u;
    n = n ^ (n >> 16u);
    return f32(n >> 8u) / 16777216.0;
}

fn fl_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(fl_hash(i), fl_hash(i + vec2<f32>(1.0, 0.0)), u.x), mix(fl_hash(i + vec2<f32>(0.0, 1.0)), fl_hash(i + vec2<f32>(1.0, 1.0)), u.x), u.y);
}

fn hearth_surface(s0: Surface) -> Surface {
    var s = s0;
    let number = floor(s0.uv.x);
    let along = clamp((fract(s0.uv.x) - 0.05) / 0.9, 0.0, 1.0);
    let packed = floor(s0.uv.y);
    let across = clamp((fract(s0.uv.y) - 0.05) / 0.9, 0.0, 1.0) * 2.0 - 1.0;
    let white = floor(packed / 32.0) / 7.0;
    let lit = (packed - floor(packed / 32.0) * 32.0) / 31.0;
    // a lick of water: blunt at its leading end, drawn out to a tail, its sides torn into threads
    let body = smoothstep(0.0, 0.55, along) * (1.0 - smoothstep(0.80, 1.0, along));
    let tear = fl_noise(vec2<f32>(across * 3.5 + number * 7.3, along * 1.6 + number * 3.1)) * 0.62 + fl_noise(vec2<f32>(across * 7.0 + number, along * 2.0)) * 0.38;
    let half = pow(body, 1.4) * (0.45 + 0.85 * tear);
    if (abs(across) > half || body < 0.04) {
        discard;
    }
    // three flat tones, from how thick and how lit the water is; the finest threads one tone lighter
    let thread = fl_noise(vec2<f32>(across * 6.0 + number * 5.7, along * 1.2 + number));
    let k = lit * 0.90 + white * 0.10 + (thread - 0.5) * 0.16;
    let deep = s0.albedo;
    let mid = mix(deep, vec3<f32>(0.62, 0.84, 0.97), 0.62);
    let pale = vec3<f32>(0.80, 0.93, 1.0);
    var col = mix(deep, mid, smoothstep(0.22, 0.26, k));
    col = mix(col, pale, smoothstep(0.38, 0.42, k));
    col = mix(col, vec3<f32>(0.98, 0.99, 1.0), smoothstep(0.58, 0.62, k));
    s.albedo = col * 0.36;
    s.emissive = col * 0.60;
    s.rough = 1.0;
    s.metallic = 0.0;
    s.alpha = 1.0;
    return s;
}
