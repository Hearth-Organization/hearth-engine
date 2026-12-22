// Molten rock pouring down a cliff (the shared lavafall look, `Renderer::lavafall_material`): drawn the anime way,
// bright orange-to-yellow streaks racing down with dark strands of cooling crust among them, a white-hot band where
// it tips over the lip, and a deep red glow where the sheet thins.
// The mesh's uv is in metres with uv.x running down the fall from its lip (0) and uv.y across it.
// The material's colour carries the settings: red = how fast it falls (metres a second), green = how much of it
// glows (0 to 1); its emissive is its brightest colour.

fn lf_hash(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453);
}

fn lf_noise(p0: vec2<f32>) -> f32 {
    // turned, so the grid of the noise never lines up down the fall
    let p = vec2<f32>(p0.x * 0.8 - p0.y * 0.6, p0.x * 0.6 + p0.y * 0.8) + vec2<f32>(17.3, 5.1);
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(lf_hash(i), lf_hash(i + vec2<f32>(1.0, 0.0)), u.x), mix(lf_hash(i + vec2<f32>(0.0, 1.0)), lf_hash(i + vec2<f32>(1.0, 1.0)), u.x), u.y);
}

fn hearth_surface(s0: Surface) -> Surface {
    var s = s0;
    let speed = max(s0.albedo.x, 0.5);
    let heat = clamp(s0.albedo.y, 0.0, 1.0);
    let glow = s0.emissive;
    let t = s0.time;
    let down = s0.uv.x;
    let across = s0.uv.y;
    // it speeds up as it falls: the streaks stretch longer further down
    let stretch = 1.0 / (1.0 + down * 0.03);
    let a = lf_noise(vec2<f32>((down * 0.22 - t * speed * 0.22) * stretch, across * 1.3));
    let b = lf_noise(vec2<f32>((down * 0.55 - t * speed * 0.55) * stretch, across * 3.4 + 7.0));
    let c = lf_noise(vec2<f32>((down * 0.12 - t * speed * 0.1) * stretch, across * 0.6 + 2.0));
    let v = a * 0.5 + b * 0.3 + c * 0.2;
    // dark strands of crust, thin, riding down in the flow
    let crust = smoothstep(0.53, 0.6, v) * smoothstep(1.0, 6.0, down);
    // the hot body in clean anime bands: deep red, orange, a yellow-white core
    let band = smoothstep(0.25, 0.32, 1.0 - v) * 0.5 + smoothstep(0.5, 0.56, 1.0 - v) * 0.5;
    let deep = vec3<f32>(0.85, 0.12, 0.02);
    let mid = glow;
    let core = vec3<f32>(glow.x * 1.3, glow.y * 1.6 + 0.6, glow.z * 2.0 + 0.3);
    var e = mix(deep, mid, band);
    // white-hot where it tips over the lip, in a broken band
    let lip = (1.0 - smoothstep(0.0, 3.5, down)) * smoothstep(0.3, 0.6, lf_noise(vec2<f32>(across * 1.8, t * 1.2)));
    e = mix(e, core, clamp(lip + smoothstep(0.8, 0.95, 1.0 - v) * 0.6, 0.0, 1.0));
    s.emissive = e * mix(0.5, 1.0, heat) * (1.0 - crust * 0.9);
    s.albedo = mix(vec3<f32>(0.10, 0.05, 0.04), vec3<f32>(0.05, 0.04, 0.04), crust);
    s.rough = mix(0.55, 0.95, crust);
    s.metallic = 0.0;
    s.alpha = 1.0;
    return s;
}
