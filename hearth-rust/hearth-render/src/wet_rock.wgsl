// Rock dark and wet with a waterfall's spray (`Renderer::wet_rock_material`): a thin layer laid just in front of the
// cliff beside and behind the fall, darkening it in streaks that run down the face, darkest and widest near the
// water, with moss greening it low down where the spray never stops.
// The mesh's uv: x is metres across from the fall's middle, y metres down from the lip. The material's colour carries
// the settings: red = how far out to either side it reaches (metres), green = how far it runs down (metres).

fn wr_hash(p: vec2<f32>) -> f32 {
    // (from the number's own bits: a sine this large differs between graphics cards, and breaks up on some)
    let q = bitcast<vec2<u32>>(p + vec2<f32>(0.0));
    var n = (q.x * 1597334677u) ^ (q.y * 3812015801u);
    n = (n ^ (n >> 15u)) * 2246822519u;
    n = (n ^ (n >> 13u)) * 3266489917u;
    n = n ^ (n >> 16u);
    return f32(n >> 8u) / 16777216.0;
}

fn wr_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(wr_hash(i), wr_hash(i + vec2<f32>(1.0, 0.0)), u.x), mix(wr_hash(i + vec2<f32>(0.0, 1.0)), wr_hash(i + vec2<f32>(1.0, 1.0)), u.x), u.y);
}

fn hearth_surface(s0: Surface) -> Surface {
    var s = s0;
    let reach = max(s0.albedo.x, 1.0);
    let length = max(s0.albedo.y, 1.0);
    let across = s0.uv.x;
    let down = s0.uv.y;
    let part = clamp(down / length, 0.0, 1.0);
    // streaks running down the face: long in the fall's direction, narrow across it
    let streak = wr_noise(vec2<f32>(across * 0.35, down * 0.012)) * 0.6 + wr_noise(vec2<f32>(across * 1.1, down * 0.03 + 3.0)) * 0.4;
    // wider the further down (the spray spreads), ragged at its edge
    let edge = reach * (0.55 + 0.25 * part) * (0.75 + 0.3 * streak);
    let side = 1.0 - smoothstep(edge * 0.7, edge, abs(across));
    // (fading out unevenly at its top and bottom too, in tongues running down the face, never in a straight line)
    let tongue = wr_noise(vec2<f32>(across * 0.18 + 2.0, 1.0));
    let wet = side * smoothstep(0.25, 0.55, streak + 0.25 * (1.0 - abs(across) / reach)) * smoothstep(0.0, 0.04 + 0.08 * tongue, part) * (1.0 - smoothstep(0.78 + 0.12 * tongue, 0.95, part));
    // moss low down, in patches
    let moss = smoothstep(0.82, 0.97, part) * smoothstep(0.5, 0.7, wr_noise(vec2<f32>(across * 0.25 + 9.0, down * 0.08)));
    // (lit as the toon ground is: about half the sandstone's brightness)
    var col = mix(vec3<f32>(0.19, 0.11, 0.065), vec3<f32>(0.08, 0.11, 0.04), moss);
    s.albedo = col;
    s.emissive = vec3<f32>(0.0);
    // (matte: a shiny layer picks up the bright sky at this angle and washes the dark out)
    s.rough = 1.0;
    s.metallic = 0.0;
    s.alpha = wet * (0.85 + 0.1 * moss);
    return s;
}
