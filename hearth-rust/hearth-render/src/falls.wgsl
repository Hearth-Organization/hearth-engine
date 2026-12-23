// Falling water (the shared waterfall look, `Renderer::falls_material`), drawn as anime draws a tall fall seen from
// life: not one sheet but strands. Each strand is a ribbon whose edges are ragged and torn, wandering as the water
// races down, light and see-through at its thin edges, with darker blue runs where it's thin, white streaks
// stretching longer as it speeds up, and white water spreading through it toward the foot.
// The mesh's uv: x is metres down the fall from its lip (0; negative along the stream above it), y packs the strand
// and where across it the point is: y = f + 4 k, with f from -1 to 1 across the strand and k the strand's number.
// The material's colour carries the settings: red = how fast it falls (metres a second), green = how much white
// water (0 to 1), blue = how far it falls (metres, for the white water at its foot).

fn wf_hash(p: vec2<f32>) -> f32 {
    // (from the number's own bits: a sine this large differs between graphics cards, and breaks up on some)
    let q = bitcast<vec2<u32>>(p + vec2<f32>(0.0));
    var n = (q.x * 1597334677u) ^ (q.y * 3812015801u);
    n = (n ^ (n >> 15u)) * 2246822519u;
    n = (n ^ (n >> 13u)) * 3266489917u;
    n = n ^ (n >> 16u);
    return f32(n >> 8u) / 16777216.0;
}

fn wf_noise(p0: vec2<f32>) -> f32 {
    let p = vec2<f32>(p0.x * 0.8 - p0.y * 0.6, p0.x * 0.6 + p0.y * 0.8) + vec2<f32>(11.3, 3.7);
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(wf_hash(i), wf_hash(i + vec2<f32>(1.0, 0.0)), u.x), mix(wf_hash(i + vec2<f32>(0.0, 1.0)), wf_hash(i + vec2<f32>(1.0, 1.0)), u.x), u.y);
}

fn hearth_surface(s0: Surface) -> Surface {
    var s = s0;
    let speed = max(s0.albedo.x, 0.5);
    let white = clamp(s0.albedo.y, 0.0, 1.0);
    let height = max(s0.albedo.z, 1.0);
    let t = s0.time;
    let down = s0.uv.x;
    let k = floor((s0.uv.y + 2.0) / 4.0);
    let f = s0.uv.y - 4.0 * k;
    let seed = k * 17.13;
    let dn = max(down, 0.0);
    // the further it has fallen, the faster: everything drawn on it is stretched longer down the fall
    let stretch = max(1.0 / (1.0 + dn * 0.012), 0.45);
    let flow = (down - t * speed) * stretch;
    // ragged, torn edges that race down with the water; wider tears lower down, where the strand starts to break up
    let fall_part = clamp(dn / height, 0.0, 1.0);
    let tear = wf_noise(vec2<f32>(flow * 0.22, seed)) * 0.6 + wf_noise(vec2<f32>(flow * 0.7, seed + 5.0)) * 0.4;
    let edge = 1.0 - (0.08 + 0.6 * fall_part) * tear;
    let af = abs(f);
    var alpha = 1.0 - smoothstep(edge - 0.06, edge, af);
    // gaps opening through the strand lower down: see-through where it parts
    let gap = smoothstep(0.6, 0.68, wf_noise(vec2<f32>(flow * 0.1, f * 2.2 + seed))) * smoothstep(0.1, 0.55, fall_part);
    // (the round gaps' ends came out square on so long a strand: the slits below part it instead)
    alpha = alpha * (1.0 - gap * 0.0);
    // long slits opening down it as it parts into threads: in lanes across it, each slit opening and closing
    // smoothly down the fall (so it tapers to a point at both ends), more and wider the further it has fallen
    let lw = f * 2.5 + seed + (wf_noise(vec2<f32>(flow * 0.04, f * 2.0 + seed)) - 0.5) * 0.5;
    // (which lane by the straight column, not the wandering one: a lane number that changed partway down made a
    // slit start in a square cut)
    let lane = floor(f * 2.5 + seed);
    let lx = abs(fract(lw) - 0.5);
    let open = clamp((wf_noise(vec2<f32>(flow * 0.025 + lane * 3.7, lane * 7.1 + seed)) - (0.6 - 0.25 * fall_part)) * (1.4 + fall_part), 0.0, 0.7) * smoothstep(0.06, 0.3, fall_part);
    alpha = alpha * smoothstep(open * 0.5 - 0.02, open * 0.5, lx);
    // the lower part of a tall fall frays into fine threads and veils with sky and rock between them: drawn as many
    // thin lines running down the strand, more of them gone the further it has fallen, each line breaking into
    // dashes near the foot
    let fray = smoothstep(0.3, 0.95, fall_part);
    let tw = f * 4.5 + seed * 3.0 + (wf_noise(vec2<f32>(flow * 0.03, f * 3.0 + seed)) - 0.5) * 1.6;
    let thread = wf_noise(vec2<f32>(floor(tw) * 1.7 + seed, flow * (0.006 + 0.03 * fray)));
    let tx = abs(fract(tw) - 0.5);
    let keep = 1.0 - smoothstep(0.75 - 0.5 * fray, 0.8 - 0.5 * fray, thread);
    let thin = 0.5 - 0.32 * fray * smoothstep(0.3, 0.7, thread);
    alpha = alpha * select(1.0, keep * (1.0 - smoothstep(thin - 0.03, thin, tx)), fray > 0.0);
    // its foot: each thread ends raggedly a little above the water, at its own height, into the white water there
    // (never a straight cut across)
    let foot_n = wf_noise(vec2<f32>(floor(tw) * 2.3 + seed, flow * 0.05)) * 0.7 + wf_noise(vec2<f32>(f * 11.0 + seed, flow * 0.3)) * 0.3;
    let foot_at = 1.0 - (0.025 + 0.07 * foot_n) * min(1.0, 60.0 / height);
    alpha = alpha * (1.0 - step(foot_at, fall_part));

    // A tall fall is mostly white: the water breaks up and fills with air as it drops. Drawn in clean cel tones: a
    // near-white body, fine light-blue lines running down it, one side in blue shade (it's a column, not a ribbon),
    // the shade broken by white plumes, and toward the foot nearly all white.
    let fine_lines = wf_noise(vec2<f32>(flow * 0.06, f * 14.0 + seed));
    let lines = smoothstep(0.62, 0.68, fine_lines);
    let plume = wf_noise(vec2<f32>(flow * 0.09, f * 3.0 + seed + 5.0)) * 0.65 + wf_noise(vec2<f32>(flow * 0.25, f * 6.0 + seed + 9.0)) * 0.35;
    let shade_side = smoothstep(0.05, 0.55, f + (plume - 0.5) * 0.9);
    let shade = shade_side * (1.0 - smoothstep(0.55, 0.62, plume)) * (1.0 - smoothstep(0.6, 1.0, fall_part) * 0.8);
    let rim = smoothstep(edge - 0.3, edge - 0.1, af);
    let lip = (1.0 - smoothstep(0.0, 4.0, abs(down))) * smoothstep(0.3, 0.55, wf_noise(vec2<f32>(f * 4.0 + seed, t * 1.5)));
    let white_c = vec3<f32>(0.95, 0.98, 1.0);
    let line_c = vec3<f32>(0.62, 0.84, 0.97);
    let shade_c = vec3<f32>(0.36, 0.64, 0.88);
    var col = mix(white_c, line_c, lines * (1.0 - smoothstep(0.7, 1.0, fall_part)) * (0.6 + 0.4 * white));
    col = mix(col, shade_c, shade * (1.0 - lip));
    // a deeper line of shade along the shaded edge, as cel shading draws a form's turning edge
    col = mix(col, shade_c * 0.8, rim * shade_side * (1.0 - lip) * 0.6);
    // drawn in its own flat tones, lit a little by the scene (a shiny sheet's sky reflection greyed it out)
    s.albedo = col * 0.35;
    s.emissive = col * 0.62;
    s.rough = 1.0;
    s.metallic = 0.0;
    // drawn solid with torn edges and holes (cut out, as anime draws it): mist and spray in front of it then show
    if (alpha < 0.5) {
        discard;
    }
    s.alpha = 1.0;
    return s;
}
