// Decals: a box in the world paints what's inside it (seen from its -Z side, like a projector pointing down).

struct View { view_proj: mat4x4<f32>, inv_view_proj: mat4x4<f32>, size: vec4<f32>, sun: vec4<f32> };
struct Decal { model: mat4x4<f32>, inv_model: mat4x4<f32>, color: vec4<f32>, kind: vec4<f32>, more: vec4<f32> };  // kind: shape, mode, seed, has picture; more: cos of the widest angle (-2: all), shine, bump

struct Out {
    @location(0) color: vec4<f32>,
    // Only the alpha (how shiny) is written, and only ever raised.
    @location(1) surface: vec4<f32>,
};

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var depth_tex: texture_depth_2d;
@group(1) @binding(0) var<uniform> decal: Decal;
@group(1) @binding(1) var pic: texture_2d<f32>;
@group(1) @binding(2) var samp: sampler;

@vertex
fn vs_decal(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    // The 36 corners of a unit cube's triangles.
    var c = array<vec3<f32>, 8>(vec3<f32>(-0.5, -0.5, -0.5), vec3<f32>(0.5, -0.5, -0.5), vec3<f32>(0.5, 0.5, -0.5), vec3<f32>(-0.5, 0.5, -0.5), vec3<f32>(-0.5, -0.5, 0.5), vec3<f32>(0.5, -0.5, 0.5), vec3<f32>(0.5, 0.5, 0.5), vec3<f32>(-0.5, 0.5, 0.5));
    var idx = array<u32, 36>(0u, 2u, 1u, 0u, 3u, 2u, 4u, 5u, 6u, 4u, 6u, 7u, 0u, 1u, 5u, 0u, 5u, 4u, 2u, 3u, 7u, 2u, 7u, 6u, 1u, 2u, 6u, 1u, 6u, 5u, 3u, 0u, 4u, 3u, 4u, 7u);
    return view.view_proj * decal.model * vec4<f32>(c[idx[i]], 1.0);
}

fn hash2(p: vec2<f32>) -> f32 {
    // (from the number's own bits: a sine this large differs between graphics cards, and breaks up on some)
    let q = bitcast<vec2<u32>>(p + vec2<f32>(0.0));
    var n = (q.x * 1597334677u) ^ (q.y * 3812015801u);
    n = (n ^ (n >> 15u)) * 2246822519u;
    n = (n ^ (n >> 13u)) * 3266489917u;
    n = n ^ (n >> 16u);
    return f32(n >> 8u) / 16777216.0;
}

fn vnoise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (vec2<f32>(3.0) - 2.0 * f);
    let a = hash2(i);
    let b = hash2(i + vec2<f32>(1.0, 0.0));
    let c = hash2(i + vec2<f32>(0.0, 1.0));
    let d = hash2(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn fbm(p: vec2<f32>) -> f32 {
    var s = 0.0;
    var a = 0.5;
    var q = p;
    for (var k = 0; k < 5; k++) {
        s += vnoise(q) * a;
        q *= 2.07;
        a *= 0.5;
    }
    return s;
}

// How much of the decal covers this spot (uv from 0 to 1 across the box).
fn coverage(uv: vec2<f32>) -> f32 {
    let p = uv - vec2<f32>(0.5);
    let r = length(p) * 2.0;
    let seed = decal.kind.z;
    let shape = i32(decal.kind.x);
    if (shape == 0) {
        // Blot: soft round.
        return 1.0 - smoothstep(0.6, 1.0, r);
    }
    if (shape == 1) {
        // Splat: a ragged middle and droplets round it.
        let a = atan2(p.y, p.x);
        let edge = 0.45 + 0.25 * fbm(vec2<f32>(a * 2.0 + seed, seed * 3.1)) + 0.15 * vnoise(vec2<f32>(a * 9.0, seed));
        var c = 1.0 - smoothstep(edge - 0.06, edge, r);
        let drops = step(0.86, vnoise(uv * 22.0 + vec2<f32>(seed * 5.0))) * (1.0 - smoothstep(0.7, 1.0, r));
        return max(c, drops);
    }
    // Stain: patchy, like mould or water marks, fading out at the edges.
    let n = fbm(uv * 6.0 + vec2<f32>(seed * 1.7));
    return smoothstep(0.42, 0.58, n) * (1.0 - smoothstep(0.65, 1.0, r));
}

@fragment
fn fs_decal(@builtin(position) frag: vec4<f32>) -> Out {
    let px = vec2<i32>(frag.xy);
    let d = textureLoad(depth_tex, px, 0);
    let uv = (frag.xy) / view.size.xy;
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let w = view.inv_view_proj * vec4<f32>(ndc, d, 1.0);
    let world = w.xyz / w.w;
    // The surface's facing, from how the point moves across the screen (worked out before anything is skipped),
    // turned towards the camera.
    var n = normalize(cross(dpdx(world), dpdy(world)));
    let near = view.inv_view_proj * vec4<f32>(ndc, 0.0, 1.0);
    let far = view.inv_view_proj * vec4<f32>(ndc, 1.0, 1.0);
    let ray = far.xyz / far.w - near.xyz / near.w;
    if (dot(n, ray) > 0.0) {
        n = -n;
    }
    if (d >= 1.0) {
        discard;
    }
    let local = (decal.inv_model * vec4<f32>(world, 1.0)).xyz;
    if (any(abs(local) > vec3<f32>(0.5))) {
        discard;
    }
    let duv = vec2<f32>(local.x + 0.5, 0.5 - local.y);
    var a = decal.color.a * (1.0 - smoothstep(0.35, 0.5, abs(local.z)));
    var rgb = decal.color.rgb;
    if (decal.kind.w > 0.5) {
        let t = textureSample(pic, samp, duv);
        a *= t.a;
        rgb *= t.rgb;
    } else {
        a *= coverage(duv);
    }
    // Surfaces turned away from facing back up the box are skipped (softly at the edge of the angle).
    if (decal.more.x > -1.5) {
        let up = normalize((decal.model * vec4<f32>(0.0, 0.0, 1.0, 0.0)).xyz);
        let facing = dot(n, up);
        a *= smoothstep(decal.more.x - 0.08, decal.more.x + 0.02, facing);
    }
    if (a <= 0.002) {
        discard;
    }
    // Bumps: the paint's edges and pattern tilt the surface (raised or sunk in), lit from the sun's side. The
    // decal is drawn over the lit picture, so it brightens the side facing the sun and darkens the other.
    var lit = 1.0;
    if (abs(decal.more.z) > 0.001) {
        let e = 1.0 / 128.0;
        var hx = 0.0;
        var hy = 0.0;
        if (decal.kind.w > 0.5) {
            hx = textureSample(pic, samp, duv + vec2<f32>(e, 0.0)).a - textureSample(pic, samp, duv - vec2<f32>(e, 0.0)).a;
            hy = textureSample(pic, samp, duv + vec2<f32>(0.0, e)).a - textureSample(pic, samp, duv - vec2<f32>(0.0, e)).a;
        } else {
            hx = coverage(duv + vec2<f32>(e, 0.0)) - coverage(duv - vec2<f32>(e, 0.0));
            hy = coverage(duv + vec2<f32>(0.0, e)) - coverage(duv - vec2<f32>(0.0, e));
        }
        // The box's sides in the world: duv.x runs along +X, duv.y along -Y.
        let tx = normalize((decal.model * vec4<f32>(1.0, 0.0, 0.0, 0.0)).xyz);
        let ty = normalize((decal.model * vec4<f32>(0.0, -1.0, 0.0, 0.0)).xyz);
        let slope = decal.more.z * 6.0;
        let bent = normalize(n - slope * (hx * tx + hy * ty));
        let l = normalize(view.sun.xyz);
        let before = max(dot(n, l), 0.2);
        lit = clamp(max(dot(bent, l), 0.0) / before, 0.55, 1.6);
        lit = mix(1.0, lit, clamp(a / max(decal.color.a, 0.001), 0.0, 1.0));
    }
    var o: Out;
    o.surface = vec4<f32>(0.0, 0.0, 0.0, decal.more.y * clamp(a / max(decal.color.a, 0.001), 0.0, 1.0));
    // Tint (multiply what's there: keeps its light) or paint (cover it).
    if (decal.kind.y < 0.5) {
        o.color = vec4<f32>(mix(vec3<f32>(1.0), rgb, a) * lit, 1.0);
    } else {
        o.color = vec4<f32>(rgb * lit, a);
    }
    return o;
}
