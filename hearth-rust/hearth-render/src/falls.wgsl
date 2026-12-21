// Falling water (the shared waterfall look, `Renderer::falls_material`): a sheet of water pouring down, drawn the
// anime way: long white streaks racing down over a clear blue-green body, the sheet thinning to see-through between
// them, white water where it starts to fall.
// The mesh's uv is in metres with uv.x running down the fall from its lip (0) and uv.y across it.
// The material's colour carries the settings: red = how fast it falls (metres a second), green = how much white
// water (0 to 1), blue = how solid the sheet is (0 see-through, 1 solid).

fn wf_hash(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453);
}

fn wf_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(wf_hash(i), wf_hash(i + vec2<f32>(1.0, 0.0)), u.x), mix(wf_hash(i + vec2<f32>(0.0, 1.0)), wf_hash(i + vec2<f32>(1.0, 1.0)), u.x), u.y);
}

fn hearth_surface(s0: Surface) -> Surface {
    var s = s0;
    let speed = max(s0.albedo.x, 0.5);
    let white = clamp(s0.albedo.y, 0.0, 1.0);
    let solid = clamp(s0.albedo.z, 0.0, 1.0);
    let t = s0.time;
    let down = s0.uv.x;
    let across = s0.uv.y;
    // streaks: noise drawn out long down the fall, racing down; two layers at different speeds
    let a = wf_noise(vec2<f32>(down * 0.35 - t * speed * 0.35, across * 2.2));
    let b = wf_noise(vec2<f32>(down * 0.8 - t * speed * 0.8, across * 5.0 + 7.0));
    let streak = smoothstep(0.55, 0.62, a * 0.6 + b * 0.4);
    let fine = smoothstep(0.66, 0.7, b) * 0.6;
    // the lip: white water breaking over the edge, fading in a few metres
    let lip = (1.0 - smoothstep(0.0, 2.5, down)) * smoothstep(0.35, 0.55, wf_noise(vec2<f32>(across * 3.0, t * 1.5)));
    let w = clamp(max(streak, fine) * (0.5 + 0.5 * white) + lip * white, 0.0, 1.0);
    let body = vec3<f32>(0.16, 0.42, 0.48);
    s.albedo = mix(body, vec3<f32>(0.93, 0.97, 1.0), w);
    s.alpha = clamp(mix(0.35, 0.95, solid) + w * 0.5, 0.0, 1.0);
    s.rough = mix(0.15, 0.7, w);
    s.metallic = 0.0;
    return s;
}
