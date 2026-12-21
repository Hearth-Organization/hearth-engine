// Molten rock (the shared lava look, `Renderer::lava_material`): a slow flow of dark crust plates that cool, crack
// and drift apart, bright molten rock showing in the cracks and where the crust is young, drawn the way anime paints
// it: clean bands of heat from deep red through orange to a near-white core, not a smear.
// The mesh's uv is in metres with uv.x running downstream (a lake's uv is just its world x and y, with no flow).
// The material's colour carries the settings: red = how fast it flows (metres a second), green = how big a crust
// plate is (metres), blue = how hot it is overall (0 mostly crust, 1 mostly molten); its emissive is the glow.

fn lv_hash(p: vec2<f32>) -> vec2<f32> {
    let q = vec2<f32>(dot(p, vec2<f32>(127.1, 311.7)), dot(p, vec2<f32>(269.5, 183.3)));
    return fract(sin(q) * 43758.5453);
}

// value noise turned off the axes: plain value noise shows straight lines along its grid, which a river running
// along x picks out as a seam down its middle
fn lv_noise(p0: vec2<f32>) -> f32 {
    let p = vec2<f32>(0.8 * p0.x - 0.6 * p0.y, 0.6 * p0.x + 0.8 * p0.y) + vec2<f32>(13.7, 7.3);
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = lv_hash(i).x;
    let b = lv_hash(i + vec2<f32>(1.0, 0.0)).x;
    let c = lv_hash(i + vec2<f32>(0.0, 1.0)).x;
    let d = lv_hash(i + vec2<f32>(1.0, 1.0)).x;
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

// The crust's plates: distance to the nearest plate's middle, the gap to the second nearest (small at a crack), and
// which plate it is. The plates' middles wander slowly, so cracks open and close.
fn lv_cells(p: vec2<f32>, t: f32) -> vec3<f32> {
    let i = floor(p);
    let f = fract(p);
    var d1 = 8.0;
    var d2 = 8.0;
    var id = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let g = vec2<f32>(f32(x), f32(y));
            let o = lv_hash(i + g);
            let wander = 0.5 + 0.38 * sin(vec2<f32>(t * 0.11, t * 0.09) + 6.2831853 * o);
            let r = g + wander - f;
            let d = dot(r, r);
            if (d < d1) {
                d2 = d1;
                d1 = d;
                id = o.x;
            } else if (d < d2) {
                d2 = d;
            }
        }
    }
    return vec3<f32>(sqrt(d1), sqrt(d2) - sqrt(d1), id);
}

fn hearth_surface(s0: Surface) -> Surface {
    var s = s0;
    let flow = s0.albedo.x;
    let plate = max(s0.albedo.y, 0.2);
    let heat = clamp(s0.albedo.z, 0.0, 1.0);
    let glow = s0.emissive;
    let t = s0.time;
    // how many plates one pixel covers: once the cracks are thinner than a pixel they can't be drawn (they'd only
    // sparkle), so far lava settles into its average glow
    let fw = length(fwidth(s0.uv)) / plate;
    let far = smoothstep(0.5, 1.2, fw);
    // fast lava (a fall, a steep run) drags its plates out into streaks
    let stretch = 1.0 + min(flow, 0.6) * 1.2 + max(flow - 0.6, 0.0) * 0.8;
    var p = s0.uv / plate;
    p.x = (p.x - flow * t / plate) / stretch;
    // the whole surface churns slowly, so the plates bend and turn as they drift
    let churn = vec2<f32>(lv_noise(p * 0.35 + vec2<f32>(t * 0.02, 0.0)), lv_noise(p * 0.35 + vec2<f32>(4.1, -t * 0.017))) - 0.5;
    p = p + churn * 1.3;
    // the plates' edges wander (torn, not cut): a finer warp at the plate's own size
    let tear = vec2<f32>(lv_noise(p * 1.9 + vec2<f32>(1.3, 0.0)), lv_noise(p * 1.9 + vec2<f32>(0.0, 7.7))) - 0.5;
    let pw = p + tear * 0.45;
    // big rafts of crust, each broken into smaller plates
    let c = lv_cells(pw * 0.55, t * 0.7);
    let cs = lv_cells(pw * 1.4 + vec2<f32>(17.0, 3.0), t);
    // cracks: thin lines between plates, wider where the plates pull apart; each crack thins and swells along its length
    let open = lv_noise(p * 0.5 + vec2<f32>(0.0, t * 0.05));
    let along = lv_noise(pw * 4.0);
    let width = (0.025 + 0.09 * open + 0.06 * heat) * (0.45 + along);
    // the rafts' edges are the main cracks; the small plates' only faint lines, fading in from the rafts' rims
    // never thinner than about a pixel and a half (the rafts' cells are 1 / 0.55 plates across), dimmed as it's
    // widened so it doesn't look brighter far off: the network stays visible and steady instead of sparkling
    let wb = max(width, fw * 0.55 * 1.5);
    let big = (1.0 - smoothstep(wb * 0.4, wb, c.y)) * mix(0.45, 1.0, open * open) * (width / wb);
    let ws = max(width * 0.55, fw * 1.4 * 1.5);
    let small = (1.0 - smoothstep(ws * 0.35, ws, cs.y)) * 0.38 * (0.4 + open) * (width * 0.55 / ws) * (1.0 - smoothstep(0.15, 0.4, fw));
    let crack = max(big, small);
    // young crust: patches where the molten rock has only just skinned over
    let q = vec2<f32>(0.47 * p.x - 0.88 * p.y, 0.88 * p.x + 0.47 * p.y);
    let young = smoothstep(0.66, 0.92, lv_noise(p * 0.09 - vec2<f32>(t * 0.012, 0.0)) * 0.5 + lv_noise(q * 0.13 + vec2<f32>(5.0, 1.0)) * 0.3 + lv_noise(p * 0.3) * 0.2 + heat * 0.25);
    // each plate is warmer at its rim
    let rim = 1.0 - smoothstep(0.0, 0.22, c.y);
    var h = max(crack, young * 0.85);
    h = max(h, rim * 0.22 * (0.5 + heat));
    // a slow breathing of the heat, each plate in its own time
    h = h * (0.88 + 0.12 * sin(t * 0.9 + c.z * 25.0));
    // ropy folds pressed into the crust across the flow (pahoehoe), catching the light a little
    let ropes = sin((pw.x * 9.0 + lv_noise(pw * 2.5) * 6.0)) * 0.5 + 0.5;
    // anime: clean steps of heat, softened just enough not to alias
    let banded = smoothstep(0.12, 0.17, h) * 0.34 + smoothstep(0.42, 0.47, h) * 0.33 + smoothstep(0.74, 0.79, h) * 0.33;
    var hv = mix(h, banded, 0.75);
    hv = mix(hv, max(young * 0.85, 0.04 + heat * 0.04), far);
    // the crust: near-black rock with a faint warm cast, each plate a little different
    let crust = mix(vec3<f32>(0.030, 0.022, 0.022), vec3<f32>(0.085, 0.05, 0.038), lv_noise(p * 2.7) * 0.5 + c.z * 0.25 + cs.z * 0.15) * (0.8 + 0.4 * ropes);
    s.albedo = crust * 0.35 * (1.0 - hv);
    // the glow: deep red where it's barely hot, the material's own colour, a pale near-white core in the widest cracks
    // kept below white so the tone curve shows the colour, not a burnt-out blank
    let g = glow / max(max(glow.x, glow.y), 0.001);
    let deep = g * vec3<f32>(0.55, 0.12, 0.06) * 1.6;
    let mid = g * vec3<f32>(1.0, 0.75, 0.6) * 2.4;
    let core = vec3<f32>(3.2, 2.4, 1.1);
    var e = mix(deep, mid, smoothstep(0.25, 0.6, hv));
    e = mix(e, core, smoothstep(0.85, 1.0, hv) * 0.8);
    s.emissive = e * hv;
    s.rough = mix(0.97, 0.6, hv);
    s.metallic = 0.0;
    // the plates stand a little proud of the cracks: their edges tilt the surface
    let ex = 0.05;
    let cx = lv_cells((pw + vec2<f32>(ex, 0.0)) * 0.55, t * 0.7).y - c.y;
    let cy = lv_cells((pw + vec2<f32>(0.0, ex)) * 0.55, t * 0.7).y - c.y;
    let edge = (1.0 - smoothstep(0.0, 0.25, c.y)) * 0.6;
    s.normal = normalize(s0.normal + vec3<f32>(-cx, -cy, 0.0) / ex * edge * 0.15);
    return s;
}
