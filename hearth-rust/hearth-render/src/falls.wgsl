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
    // streaks: noise drawn out long down the fall, racing down; two layers at different speeds, stretching longer
    // as the water speeds up further down
    let stretch = 1.0 / (1.0 + down * 0.012);
    let a = wf_noise(vec2<f32>((down * 0.18 - t * speed * 0.18) * stretch, across * 0.55));
    let b = wf_noise(vec2<f32>((down * 0.45 - t * speed * 0.45) * stretch, across * 1.5 + 7.0));
    let streak = smoothstep(0.6, 0.65, a * 0.6 + b * 0.4);
    let fine = smoothstep(0.64, 0.68, b) * 0.8;
    // white water thickening as it falls: a tall sheet is near all white by its foot
    let churn = smoothstep(8.0, 200.0, down) * 0.2;
    // the lip: white water breaking over the edge, fading in a few metres
    let lip = (1.0 - smoothstep(0.0, 2.5, down)) * smoothstep(0.35, 0.55, wf_noise(vec2<f32>(across * 3.0, t * 1.5)));
    let w = clamp(max(max(streak, fine), churn) * (0.55 + 0.45 * white) + lip * white, 0.0, 1.0);
    // clean anime colours in three tones: a light sheet, darker blue stripes where it runs thin, white streaks
    let sheet = vec3<f32>(0.5, 0.78, 0.92);
    let stripe = vec3<f32>(0.12, 0.42, 0.62);
    let c2 = wf_noise(vec2<f32>((down * 0.1 - t * speed * 0.1) * stretch, across * 0.9 + 3.0));
    let thin = smoothstep(0.46, 0.4, c2 * 0.7 + a * 0.3) * (1.0 - w);
    var col = mix(sheet, stripe, thin);
    col = mix(col, vec3<f32>(1.0, 1.0, 1.0), w);
    s.alpha = clamp(mix(0.35, 0.95, solid) + w * 0.5, 0.0, 1.0);
    // drawn in its own flat tones, as anime draws falling water: lit a little by the scene, mostly by itself (the
    // sky's reflection on a shiny sheet washed its colours out to one pale grey)
    s.albedo = col * 0.35;
    s.rough = 1.0;
    s.emissive = col * 0.62;
    s.metallic = 0.0;
    return s;
}
