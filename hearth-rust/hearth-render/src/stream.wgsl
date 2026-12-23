// A small stream running downhill (the shared stream look, `Renderer::stream_material`): clear water drawn in the
// lake's clean tones, deeper blue down its middle and pale at its banks, with white flow lines racing along it and
// broken foam where it runs fast. The mesh is a ribbon: uv.x metres along it (downstream), uv.y metres across from
// its middle. The material's colour: rgb its deep water colour, alpha how see-through (below 1).

fn st_hash(p: vec2<f32>) -> f32 {
    // (from the number's own bits: a sine this large differs between graphics cards, and breaks up on some)
    let q = bitcast<vec2<u32>>(p + vec2<f32>(0.0));
    var n = (q.x * 1597334677u) ^ (q.y * 3812015801u);
    n = (n ^ (n >> 15u)) * 2246822519u;
    n = (n ^ (n >> 13u)) * 3266489917u;
    n = n ^ (n >> 16u);
    return f32(n >> 8u) / 16777216.0;
}

fn st_noise(p0: vec2<f32>) -> f32 {
    let p = vec2<f32>(p0.x * 0.8 - p0.y * 0.6, p0.x * 0.6 + p0.y * 0.8) + vec2<f32>(3.1, 8.7);
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(st_hash(i), st_hash(i + vec2<f32>(1.0, 0.0)), u.x), mix(st_hash(i + vec2<f32>(0.0, 1.0)), st_hash(i + vec2<f32>(1.0, 1.0)), u.x), u.y);
}

fn hearth_surface(s0: Surface) -> Surface {
    var s = s0;
    let deep = s0.albedo;
    let t = s0.time;
    let along = s0.uv.x - t * 2.2;
    let across = s0.uv.y;
    let half = 2.6;
    let side = clamp(abs(across) / half, 0.0, 1.0);
    // clear at its banks (the bed shows), deeper blue-green down the middle
    let shallow = vec3<f32>(0.55, 0.85, 0.86);
    var col = mix(deep * 3.2 + vec3<f32>(0.05, 0.25, 0.3), shallow, smoothstep(0.3, 1.0, side));
    // flow lines: long thin white dashes racing downstream, wandering across
    let wander = (st_noise(vec2<f32>(s0.uv.x * 0.05, 3.0)) - 0.5) * 1.5;
    let lines = smoothstep(0.7, 0.78, st_noise(vec2<f32>(along * 0.18, (across + wander) * 2.2)));
    // broken foam along the banks and where it runs over stones
    let foam = smoothstep(0.62, 0.7, st_noise(vec2<f32>(along * 0.6, across * 1.6 + 7.0)) * 0.6 + side * 0.5);
    col = mix(col, vec3<f32>(0.97, 0.99, 1.0), max(lines * 0.85, foam * 0.9));
    s.albedo = col * 0.4;
    s.emissive = col * 0.55;
    s.rough = 0.4;
    s.metallic = 0.0;
    s.alpha = mix(0.92, 0.55, smoothstep(0.6, 1.0, side)) * (1.0 - smoothstep(0.92, 1.0, side));
    return s;
}
