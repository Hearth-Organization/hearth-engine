//! The labyrinth viewer's look: painted cave rock (its own surface shader, with light from all round baked into its
//! cracks and hollows), town houses (plaster, timber, tiled roofs, lit windows), market goods, paving.

use glam::{Vec2, Vec3};
use hearth_game::interiors;
use hearth_game::terrain_cuts::CutField;
use hearth_render::{MeshData, Vertex};
use serde::Deserialize;

// ---------------------------------------------------------------- small helpers

pub fn hash(x: i64, y: i64, k: u64) -> f32 {
    let mut h = (x as u64).wrapping_mul(0x9E3779B97F4A7C15) ^ (y as u64).wrapping_mul(0xC2B2AE3D27D4EB4F) ^ k.wrapping_mul(0x165667B19E3779F9);
    h ^= h >> 31;
    h = h.wrapping_mul(0xD6E8FEB86659FD93);
    h ^= h >> 32;
    (h & 0xFFFFFF) as f32 / 0xFFFFFF as f32
}

/// Seamless periodic value noise on a grid `cells` across, 0..1.
pub fn pnoise(u: f32, v: f32, cells: i64, k: u64) -> f32 {
    let (gx, gy) = (u * cells as f32, v * cells as f32);
    let (xi, yi) = (gx.floor() as i64, gy.floor() as i64);
    let (fx, fy) = (gx - xi as f32, gy - yi as f32);
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let h = |a: i64, b: i64| hash(a.rem_euclid(cells), b.rem_euclid(cells), k);
    let a = h(xi, yi) + (h(xi + 1, yi) - h(xi, yi)) * sx;
    let b = h(xi, yi + 1) + (h(xi + 1, yi + 1) - h(xi, yi + 1)) * sx;
    a + (b - a) * sy
}

fn fbm(u: f32, v: f32, cells: i64, k: u64, octaves: u32) -> f32 {
    let (mut t, mut a, mut c, mut s) = (0.0, 0.5, cells, 0.0);
    for o in 0..octaves {
        t += pnoise(u, v, c, k + o as u64 * 7) * a;
        s += a;
        a *= 0.5;
        c *= 2;
    }
    t / s
}

fn srgb(c: f32) -> u8 {
    (c.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8
}

/// Nearest and second-nearest of a wrapping grid of jittered points: (d1, d2, id of the nearest, its point).
fn voronoi(u: f32, v: f32, cells: i64, k: u64) -> (f32, f32, f32, Vec2) {
    let (gu, gv) = (u * cells as f32, v * cells as f32);
    let (mut d1, mut d2, mut id, mut at) = (9.0f32, 9.0f32, 0.0, Vec2::ZERO);
    for dy in -2..=2 {
        for dx in -2..=2 {
            let (cx, cy) = (gu.floor() as i64 + dx, gv.floor() as i64 + dy);
            let (wx, wy) = (cx.rem_euclid(cells), cy.rem_euclid(cells));
            let p = Vec2::new(cx as f32 + 0.15 + hash(wx, wy, k) * 0.7, cy as f32 + 0.15 + hash(wx, wy, k + 1) * 0.7);
            let d = p.distance(Vec2::new(gu, gv));
            if d < d1 {
                d2 = d1;
                d1 = d;
                id = hash(wx, wy, k + 2);
                at = p;
            } else if d < d2 {
                d2 = d;
            }
        }
    }
    (d1, d2, id, at)
}

/// A normal map from a height field (wrapping), `depth` how steep a step of 1 is across one pixel's width.
fn normals_from(height: &[f32], n: usize, depth: f32) -> Vec<u8> {
    let mut out = vec![0u8; n * n * 4];
    let h = |i: i64, j: i64| height[(j.rem_euclid(n as i64) as usize) * n + i.rem_euclid(n as i64) as usize];
    for j in 0..n as i64 {
        for i in 0..n as i64 {
            let dx = (h(i + 1, j) - h(i - 1, j)) * depth;
            let dy = (h(i, j + 1) - h(i, j - 1)) * depth;
            // picture rows run down: the second direction flipped (as glTF's)
            let nn = Vec3::new(-dx, dy, 1.0).normalize();
            let k = ((j as usize) * n + i as usize) * 4;
            out[k] = ((nn.x * 0.5 + 0.5) * 255.0) as u8;
            out[k + 1] = ((nn.y * 0.5 + 0.5) * 255.0) as u8;
            out[k + 2] = ((nn.z * 0.5 + 0.5) * 255.0) as u8;
            out[k + 3] = 255;
        }
    }
    out
}

// ---------------------------------------------------------------- cave rock

/// Painted cave rock, as an anime background paints it: broken into plates and ledges with crisp dark cracks between,
/// each plate its own tone, lighter on its upper edge where it catches light, soft mottling over all; no strata
/// stripes. Returns the colour picture, its normal map and the colour's average brightness (linear).
pub fn rock_paint(n: usize) -> (Vec<u8>, Vec<u8>, f32) {
    let mut col = vec![0u8; n * n * 4];
    let mut height = vec![0.0f32; n * n];
    let mut lum_sum = 0.0f64;
    for j in 0..n {
        for i in 0..n {
            let (u, v) = (i as f32 / n as f32, j as f32 / n as f32);
            // warped plates: big ones, and smaller ones breaking them up
            let wu = u + (fbm(u, v, 3, 3, 3) - 0.5) * 0.16;
            let wv = v + (fbm(u, v, 3, 5, 3) - 0.5) * 0.16;
            let (a1, a2, id, at) = voronoi(wu, wv, 3, 101);
            let (b1, b2, id2, _) = voronoi(wu, wv, 7, 131);
            // not every edge is a crack: some plates run into each other with only a change of tone
            let shows = smooth(0.35, 0.6, fbm(u, v, 4, 151, 2));
            let shows2 = smooth(0.45, 0.7, fbm(u, v, 6, 157, 2));
            let edge = a2 - a1; // 0 on a big crack
            let edge2 = b2 - b1;
            // the plate rises from its cracks to a flat-ish face, tilted a little its own way
            let tilt = Vec2::new(hash((id * 999.0) as i64, 1, 7) - 0.5, hash((id * 999.0) as i64, 2, 7) - 0.5);
            let face = (Vec2::new(wu, wv) * 3.0 - at).dot(tilt) * 0.6;
            let rise = 1.0 - (1.0 - smooth(0.0, 0.25, edge)) * shows;
            let rise2 = 1.0 - (1.0 - smooth(0.0, 0.14, edge2)) * shows2;
            let grain = fbm(u, v, 32, 17, 3);
            let h = rise * 0.7 + rise2 * 0.25 + face * 0.25 + grain * 0.12;
            height[j * n + i] = h;
            // colour: the plate's tone, its catching edge (the upper side of each plate, light from above in a wall's
            // picture), the dark crack lines, a soft mottle
            let tone = 0.8 + id * 0.26 + (id2 - 0.5) * 0.08;
            let crack = 1.0 - (1.0 - smooth(0.0, 0.025, edge)) * 0.6 * shows;
            let crack2 = 1.0 - (1.0 - smooth(0.0, 0.02, edge2)) * 0.3 * shows2;
            let catch = 1.0 + smooth(0.02, 0.09, edge) * (1.0 - smooth(0.09, 0.2, edge)) * shows * (if wv * 3.0 < at.y { 0.16 } else { -0.05 });
            let mottle = 0.86 + fbm(u, v, 6, 41, 3) * 0.28;
            let speck = 0.95 + hash(i as i64, j as i64, 23) * 0.1;
            let k = tone * crack * crack2 * catch * mottle * speck;
            let warm = (fbm(u, v, 3, 61, 2) - 0.5) * 0.06;
            let c = [0.34 * k + warm, 0.315 * k + warm * 0.5, 0.29 * k - warm * 0.3];
            lum_sum += (0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]) as f64;
            let p = (j * n + i) * 4;
            col[p] = srgb(c[0]);
            col[p + 1] = srgb(c[1]);
            col[p + 2] = srgb(c[2]);
            col[p + 3] = 255;
        }
    }
    let nm = normals_from(&height, n, n as f32 / 110.0);
    (col, nm, (lum_sum / (n * n) as f64) as f32)
}

/// Broken rock for walls seen close up, as an anime background paints a crag: chiselled faces at three sizes, each a
/// flat facet tilted its own way (lighter where it tips up to the light, darker where it tips under), wider than they
/// are tall, meeting in crisp steps; no drawn outlines, so it never reads as quilted cloth. Outputs as `rock_paint`.
pub fn rock_paint_fine(n: usize) -> (Vec<u8>, Vec<u8>, f32) {
    let mut col = vec![0u8; n * n * 4];
    let mut height = vec![0.0f32; n * n];
    let mut lum_sum = 0.0f64;
    for j in 0..n {
        for i in 0..n {
            let (u, v) = (i as f32 / n as f32, j as f32 / n as f32);
            // edges wander a little, and break up finely, so no facet is a neat polygon
            let wu = u + (fbm(u, v, 3, 3, 3) - 0.5) * 0.14 + (fbm(u, v, 14, 7, 3) - 0.5) * 0.028;
            let wv = v + (fbm(u, v, 3, 5, 3) - 0.5) * 0.14 + (fbm(u, v, 14, 9, 3) - 0.5) * 0.028;
            let (mut h, mut tone) = (0.0f32, 1.0f32);
            for (k, &(cells, amp, shade)) in [(3, 0.62f32, 0.30f32), (7, 0.30, 0.20), (15, 0.13, 0.12)].iter().enumerate() {
                let seed = 211 + k as u64 * 37;
                let (a1, a2, id, at) = voronoi(wu, wv * 2.0, cells, seed);
                let q = Vec2::new(wu, wv * 2.0) * cells as f32 - at;
                let key = (id * 9973.0) as i64;
                let tilt = Vec2::new(hash(key, 1, 7) - 0.5, hash(key, 2, 7) - 0.5) * 2.0;
                // each face's own slope and height come in from its edge, so neighbours meet in a worn bevel, not a cut
                let inside = smooth(0.0, 0.42, a2 - a1);
                h += (q.dot(tilt) * 0.6 + (id - 0.5) * 0.35) * amp * inside;
                // the picture's rows run down a wall: a facet whose height falls down the picture faces the light above
                tone *= 1.0 + (tilt.y * shade + (id - 0.5) * shade * 0.5) * (0.35 + 0.65 * smooth(0.0, 0.12, a2 - a1));
                // a soft shadow where two of the big faces meet, only here and there
                let gap = 1.0 - smooth(0.0, 0.16, a2 - a1);
                let shows = smooth(0.52, 0.78, fbm(u, v, 5, 151 + k as u64, 2));
                tone *= 1.0 - gap * shows * [0.3, 0.16, 0.0][k];
            }
            let grain = fbm(u, v, 32, 17, 3);
            let grain2 = fbm(u, v, 13, 19, 4);
            h += grain * 0.10 + grain2 * 0.16;
            height[j * n + i] = h;
            let mottle = 0.88 + fbm(u, v, 6, 41, 3) * 0.24;
            let speck = 0.96 + hash(i as i64, j as i64, 23) * 0.08;
            let k = tone.clamp(0.45, 1.6) * mottle * speck * (0.88 + grain2 * 0.24);
            let warm = (fbm(u, v, 3, 61, 2) - 0.5) * 0.06;
            let c = [(0.34 * k + warm).max(0.0), (0.315 * k + warm * 0.5).max(0.0), (0.29 * k - warm * 0.3).max(0.0)];
            lum_sum += (0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]) as f64;
            let p = (j * n + i) * 4;
            col[p] = srgb(c[0]);
            col[p + 1] = srgb(c[1]);
            col[p + 2] = srgb(c[2]);
            col[p + 3] = 255;
        }
    }
    let nm = normals_from(&height, n, n as f32 / 95.0);
    (col, nm, (lum_sum / (n * n) as f64) as f32)
}

/// Cracked basalt for the fire floors: flat dark plates with straight edges (lava that cooled and split), split by
/// deep sunken cracks, a few smaller cracks across the plates; the plates' faces nearly flat, so the floor reads as
/// cracked stone, not raised veins. Same outputs as `rock_paint`.
pub fn rock_paint_basalt(n: usize) -> (Vec<u8>, Vec<u8>, f32) {
    let mut col = vec![0u8; n * n * 4];
    let mut height = vec![0.0f32; n * n];
    let mut lum_sum = 0.0f64;
    for j in 0..n {
        for i in 0..n {
            let (u, v) = (i as f32 / n as f32, j as f32 / n as f32);
            // cooled lava: plates whose edges wander, split by cracks that widen, narrow and die out, the surface
            // itself rough and pocked with gas holes; fine fractures here and there
            let wu = u + (fbm(u, v, 3, 7, 3) - 0.5) * 0.11;
            let wv = v + (fbm(u, v, 3, 9, 3) - 0.5) * 0.11;
            let (a1, a2, id, at) = voronoi(wu, wv, 4, 211);
            let (m1, m2, _, _) = voronoi(wu, wv, 9, 217);
            let (b1, b2, _, _) = voronoi(wu, wv, 20, 223);
            let edge = a2 - a1;
            let edge2 = b2 - b1;
            let width = 0.012 + 0.04 * fbm(u, v, 8, 241, 2);
            let shows = smooth(0.28, 0.48, fbm(u, v, 4, 251, 2));
            let mid = 1.0 - (1.0 - smooth(0.0, width * 0.7, m2 - m1)) * smooth(0.45, 0.6, fbm(u, v, 3, 271, 2));
            let crack = (1.0 - (1.0 - smooth(0.0, width, edge)) * shows) * mid;
            let shows2 = smooth(0.55, 0.75, fbm(u, v, 5, 229, 2));
            let crack2 = 1.0 - (1.0 - smooth(0.0, 0.01, edge2)) * shows2;
            let tilt = Vec2::new(hash((id * 999.0) as i64, 3, 11) - 0.5, hash((id * 999.0) as i64, 4, 11) - 0.5);
            let face = (Vec2::new(wu, wv) * 4.0 - at).dot(tilt) * 0.3;
            let rough = fbm(u, v, 22, 257, 4);
            let holes = smooth(0.74, 0.8, fbm(u, v, 110, 263, 1));
            let pits = fbm(u, v, 48, 233, 2);
            let h = smooth(0.0, width * 2.5, edge) * 0.1 + mid * 0.05 + crack2 * 0.03 + face * 0.2 + rough * 0.3 - holes * 0.05 + pits * 0.04;
            height[j * n + i] = h;
            let tone = (0.7 + id * 0.18) * (0.5 + rough * 1.0) * (0.8 + fbm(u, v, 3, 239, 3) * 0.4);
            let k = tone * (0.15 + 0.85 * crack) * (0.65 + 0.35 * crack2) * (1.0 - holes * 0.3) * (0.92 + pits * 0.16);
            let c = [0.3 * k, 0.29 * k, 0.3 * k];
            lum_sum += (0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]) as f64;
            let p = (j * n + i) * 4;
            col[p] = srgb(c[0]);
            col[p + 1] = srgb(c[1]);
            col[p + 2] = srgb(c[2]);
            col[p + 3] = 255;
        }
    }
    let nm = normals_from(&height, n, n as f32 / 110.0);
    (col, nm, (lum_sum / (n * n) as f64) as f32)
}

/// Old bone: ivory, stained brown where it lay, pitted with fine pores, hairline cracks along it (a trunk's picture
/// runs round it in u and along it in v). Colour (white-ish, multiplied by the trunk's colour) and normals.
pub fn bone_paint(n: usize) -> (Vec<u8>, Vec<u8>) {
    let mut col = vec![0u8; n * n * 4];
    let mut height = vec![0.0f32; n * n];
    for j in 0..n {
        for i in 0..n {
            let (u, v) = (i as f32 / n as f32, j as f32 / n as f32);
            let stain = smooth(0.45, 0.8, fbm(u, v, 3, 301, 3));
            let pores = fbm(u, v, 40, 307, 2);
            let pit = smooth(0.62, 0.72, pores);
            // hairline cracks running along the bone (v), wandering a little
            // (few, and broken off often, or rows of them read as the grain of wood)
            let cu = u * 4.0 + (fbm(u, v, 2, 311, 2) - 0.5) * 2.4;
            let line = (cu - cu.round()).abs();
            let crack = 1.0 - (1.0 - smooth(0.0, 0.018, line)) * smooth(0.62, 0.72, fbm(u, v, 4, 313, 2)) * 0.8;
            let chip = smooth(0.7, 0.74, fbm(u, v, 6, 317, 2));
            height[j * n + i] = 1.0 - pit * 0.25 - (1.0 - crack) * 0.6 - chip * 0.35;
            let k = (0.96 - stain * 0.32 - pit * 0.12) * (0.55 + 0.45 * crack) * (1.0 - chip * 0.1);
            let c = [k, k * (0.96 - stain * 0.08), k * (0.9 - stain * 0.18)];
            let p = (j * n + i) * 4;
            col[p] = srgb(c[0]);
            col[p + 1] = srgb(c[1]);
            col[p + 2] = srgb(c[2]);
            col[p + 3] = 255;
        }
    }
    (col, normals_from(&height, n, n as f32 / 90.0))
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The rock's own surface shader. Its colour picture comes in as the glow picture (so the material's colour is the
/// floor's rock tint untouched) and its bumps as the normal map, both laid on from three sides by world position at
/// two sizes; the mesh's first picture coordinate carries how open each point is (baked: 0 deep in a crack, 1 open).
pub fn rock_shader(mean: f32) -> String {
    format!(
        r#"
fn kit_tri(t: texture_2d<f32>, p: vec3<f32>, w: vec3<f32>) -> vec4<f32> {{
    return textureSample(t, base_sampler, vec2<f32>(p.y, -p.z)) * w.x + textureSample(t, base_sampler, vec2<f32>(p.x, -p.z)) * w.y + textureSample(t, base_sampler, p.xy) * w.z;
}}
fn kit_bump(p: vec3<f32>, n: vec3<f32>, w: vec3<f32>, strength: f32) -> vec3<f32> {{
    // three planar normal maps, each turned to its side and blended ("whiteout")
    var tx = textureSample(normal_tex, base_sampler, vec2<f32>(p.y, -p.z)).xyz * 2.0 - 1.0;
    var ty = textureSample(normal_tex, base_sampler, vec2<f32>(p.x, -p.z)).xyz * 2.0 - 1.0;
    var tz = textureSample(normal_tex, base_sampler, p.xy).xyz * 2.0 - 1.0;
    tx = vec3<f32>(tx.xy * strength, tx.z);
    ty = vec3<f32>(ty.xy * strength, ty.z);
    tz = vec3<f32>(tz.xy * strength, tz.z);
    let sx = select(-1.0, 1.0, n.x >= 0.0);
    let sy = select(-1.0, 1.0, n.y >= 0.0);
    let sz = select(-1.0, 1.0, n.z >= 0.0);
    let nx = vec3<f32>(abs(tx.z) * n.x, n.y + tx.x * sx, n.z - tx.y);
    let ny = vec3<f32>(n.x + ty.x * sy, abs(ty.z) * n.y, n.z - ty.y);
    let nz = vec3<f32>(n.x + tz.x * sz, n.y - tz.y * sz, abs(tz.z) * n.z);
    return normalize(nx * w.x + ny * w.y + nz * w.z);
}}
fn hearth_surface(s: Surface) -> Surface {{
    var o = s;
    let n0 = normalize(s.normal);
    var w = pow(abs(n0), vec3<f32>(6.0));
    w = w / max(w.x + w.y + w.z, 1e-4);
    let p1 = s.world / 9.0;
    let p2 = s.world / 2.3 + vec3<f32>(0.37, 0.11, 0.73);
    // the big picture twice, at two sizes, blended by a slow noise, so a long flat wall shows no repeat
    let p1b = s.world / 13.7 + vec3<f32>(0.53, 0.29, 0.61);
    let blend = smoothstep(0.3, 0.7, damp_noise(s.world * 0.03 + vec3<f32>(3.0, 9.0, 1.0)));
    let c1 = mix(kit_tri(glow_tex, p1, w).rgb, kit_tri(glow_tex, p1b, w).rgb, blend);
    let c2 = kit_tri(glow_tex, p2, w).rgb;
    let mean = {mean:.5};
    // the fine picture as a pattern laid over the big one, not a second colour
    let fine = dot(c2, vec3<f32>(0.3, 0.59, 0.11)) / mean;
    var col = c1 / mean * mix(1.0, fine, 0.35) * 0.5;
    // big patches of warmer and cooler rock, and lighter and darker, metres across
    let pa = damp_noise(s.world * 0.055);
    let pb = damp_noise(s.world * 0.16 + vec3<f32>(7.0, 3.0, 1.0));
    col *= mix(vec3<f32>(1.08, 0.99, 0.9), vec3<f32>(0.9, 0.96, 1.08), smoothstep(0.3, 0.7, pa)) * (0.82 + 0.36 * pb);
    // what faces up gathers pale grit; the roof is a shade cooler and darker
    let up = n0.z;
    let dusty = smoothstep(0.5, 0.92, up) * (0.6 + 0.4 * damp_noise(s.world * 0.7));
    col = mix(col, col * vec3<f32>(1.18, 1.12, 1.02) + vec3<f32>(0.02, 0.018, 0.012), dusty * 0.55);
    col *= mix(vec3<f32>(1.0), vec3<f32>(0.86, 0.9, 1.0), smoothstep(0.45, 0.9, -up));
    // damp streaks running down the walls
    let wall = 1.0 - abs(up);
    let streak = smoothstep(0.58, 0.78, damp_noise(vec3<f32>(s.world.x * 0.8, s.world.y * 0.8, s.world.z * 0.07)));
    col *= 1.0 - 0.2 * streak * wall;
    // light from all round, baked: deep cracks and hollows go dark and a little cool
    let open = clamp(s.uv.x, 0.0, 1.0);
    let occ = mix(0.28, 1.0, smoothstep(0.05, 0.85, open));
    col *= occ * mix(vec3<f32>(0.9, 0.95, 1.1), vec3<f32>(1.0), occ);
    o.albedo = s.albedo * col;
    o.normal = normalize(mix(kit_bump(p1, n0, w, 1.0), kit_bump(p1b, n0, w, 1.0), blend));
    o.normal = normalize(mix(o.normal, kit_bump(p2, o.normal, w, 0.5), 0.35));
    o.rough = 0.92;
    o.emissive = vec3<f32>(0.0);
    return o;
}}
"#
    )
}

/// How open each point of the dug surface is (0 shut in, 1 open to the air all round), from the voxels: looked out
/// along its normal and round it at a few distances. Carried to the rock's shader in the first picture coordinate.
pub fn openness(field: &CutField, positions: &[Vec3], normals: &[Vec3]) -> Vec<f32> {
    positions
        .iter()
        .zip(normals)
        .map(|(p, n)| {
            let n = n.normalize_or(Vec3::Z);
            let t = n.any_orthonormal_vector();
            let b = n.cross(t);
            let mut sum = 0.0;
            let mut wsum = 0.0;
            for (k, d) in [0.7f32, 1.8, 4.0, 8.0].iter().enumerate() {
                let wt = [1.0, 1.0, 0.8, 0.5][k];
                let dirs = [n, (n + t * 0.8).normalize(), (n - t * 0.8).normalize(), (n + b * 0.8).normalize(), (n - b * 0.8).normalize()];
                for dir in dirs {
                    let f = field.at(*p + dir * *d);
                    sum += (f / (*d * 0.85)).clamp(0.0, 1.0) * wt;
                    wsum += wt;
                }
            }
            sum / wsum
        })
        .collect()
}

// ---------------------------------------------------------------- pictures for built things

/// Lime plaster: soft mottled warm white, faint trowel strokes and a little grime low down (the picture's bottom).
pub fn plaster(n: usize) -> Vec<u8> {
    let mut out = vec![0u8; n * n * 4];
    for j in 0..n {
        for i in 0..n {
            let (u, v) = (i as f32 / n as f32, j as f32 / n as f32);
            let m = 0.9 + fbm(u, v, 4, 201, 4) * 0.16;
            let stroke = 1.0 + ((u * 9.0 + fbm(u, v, 3, 203, 2) * 3.0).sin() * 0.5) * 0.015;
            let pit = if hash(i as i64, j as i64, 205) > 0.985 { 0.9 } else { 1.0 };
            let k = m * stroke * pit;
            let p = (j * n + i) * 4;
            out[p] = srgb(0.86 * k);
            out[p + 1] = srgb(0.83 * k);
            out[p + 2] = srgb(0.78 * k);
            out[p + 3] = 255;
        }
    }
    out
}

/// Timber and boards: grain along the picture's first direction, knots, boards a hand wide.
pub fn timber(n: usize) -> Vec<u8> {
    let mut out = vec![0u8; n * n * 4];
    for j in 0..n {
        for i in 0..n {
            let (u, v) = (i as f32 / n as f32, j as f32 / n as f32);
            let board = (v * 8.0).floor() as i64;
            let fv = (v * 8.0).fract();
            let tone = 0.8 + hash(board, 0, 301) * 0.35;
            let grain = 0.88 + ((v * 160.0 + fbm(u, v, 4, 303 + board as u64, 3) * 14.0).sin() * 0.5 + 0.5) * 0.16;
            let seam = 0.55 + 0.45 * smooth(0.0, 0.04, fv.min(1.0 - fv));
            let k = tone * grain * seam;
            let p = (j * n + i) * 4;
            out[p] = srgb(0.36 * k);
            out[p + 1] = srgb(0.24 * k);
            out[p + 2] = srgb(0.15 * k);
            out[p + 3] = 255;
        }
    }
    out
}

/// Roof tiles: overlapping rows, each tile its own shade, a shadow under each row's lip (rows run along the picture's
/// first direction, one row a quarter of the picture).
pub fn tiles(n: usize) -> Vec<u8> {
    let mut out = vec![0u8; n * n * 4];
    for j in 0..n {
        for i in 0..n {
            let (u, v) = (i as f32 / n as f32, j as f32 / n as f32);
            let row = (v * 6.0).floor() as i64;
            let fv = (v * 6.0).fract();
            let uu = u * 9.0 + if row % 2 == 1 { 0.5 } else { 0.0 };
            let col = uu.floor() as i64;
            let fu = uu.fract();
            let curve = 0.86 + 0.14 * (fu * std::f32::consts::PI).sin();
            let lip = 0.3 + 0.7 * smooth(0.0, 0.25, fv);
            let gap = 0.6 + 0.4 * smooth(0.0, 0.05, fu.min(1.0 - fu));
            let tone = 0.82 + hash(col.rem_euclid(9), row, 401) * 0.3;
            let k = curve * lip * gap * tone * (0.94 + fbm(u, v, 8, 403, 2) * 0.12);
            let p = (j * n + i) * 4;
            out[p] = srgb(0.8 * k);
            out[p + 1] = srgb(0.8 * k);
            out[p + 2] = srgb(0.8 * k);
            out[p + 3] = 255;
        }
    }
    out
}

/// Cobbles: rounded setts in rough rows, dark joints of grit between, each stone its own tone.
pub fn cobbles(n: usize) -> (Vec<u8>, Vec<u8>) {
    let mut out = vec![0u8; n * n * 4];
    let mut height = vec![0.0f32; n * n];
    for j in 0..n {
        for i in 0..n {
            let (u, v) = (i as f32 / n as f32, j as f32 / n as f32);
            let (d1, d2, id, _) = voronoi(u + (fbm(u, v, 8, 501, 2) - 0.5) * 0.02, v, 7, 503);
            let e = d2 - d1;
            let dome = smooth(0.0, 0.3, e);
            height[j * n + i] = dome.sqrt() * 0.8 + fbm(u, v, 32, 505, 2) * 0.1;
            let tone = 0.7 + id * 0.5;
            let joint = 0.12 + 0.88 * smooth(0.03, 0.1, e);
            let top = 1.0 + dome * 0.1;
            let k = tone * joint * top * (0.92 + hash(i as i64, j as i64, 507) * 0.1);
            let warm = (id - 0.5) * 0.05;
            let p = (j * n + i) * 4;
            out[p] = srgb(0.42 * k + warm);
            out[p + 1] = srgb(0.39 * k);
            out[p + 2] = srgb(0.36 * k - warm * 0.5);
            out[p + 3] = 255;
        }
    }
    (out, normals_from(&height, n, n as f32 / 48.0))
}

// ---------------------------------------------------------------- houses

/// A town house standing on the floor below `at`: a stone footing, plastered walls in a timber frame (one or two
/// storeys, the upper one jutting out a little), windows with shutters and frames, lit from inside if `lit`, a plank
/// door under a little roof, a steep tiled roof with a chimney, and now and then a sign or a window box of flowers.
#[derive(Deserialize, Clone)]
pub struct House {
    pub at: [f32; 3],
    /// Across x, across y, to the eaves (metres).
    pub size: [f32; 3],
    /// The side the door is on: "x-", "x+", "y-" or "y+".
    pub door: String,
    #[serde(default = "yes")]
    pub lit: bool,
    /// Picks its colours and its little differences.
    #[serde(default)]
    pub seed: u64,
    /// Rooms inside that you can walk into (the door stands open, the windows are glass).
    #[serde(default)]
    pub open: bool,
    /// Whether its front door stands open (by default some do).
    #[serde(default)]
    pub door_open: Option<bool>,
}

fn yes() -> bool {
    true
}

/// The parts of every house, by what they're made of.
#[derive(Default)]
pub struct HouseParts {
    pub plaster: Vec<(MeshData, [f32; 3])>,
    pub timber: MeshData,
    pub stone: MeshData,
    pub roofs: Vec<(MeshData, [f32; 3])>,
    pub painted: Vec<(MeshData, [f32; 3])>,
    pub windows: MeshData,
    pub dark_windows: MeshData,
    pub flowers: Vec<(MeshData, [f32; 3])>,
    /// Things set out by the doors: pots, sacks (their own colours).
    pub props: Vec<(MeshData, [f32; 3])>,
    /// Warm lights: in each lit window and over each door (place, colour, strength).
    pub lights: Vec<(Vec3, [f32; 3], f32)>,
    /// The panes of houses you can walk into.
    pub glass: MeshData,
    /// Those houses' rooms, and their walls' plaster inside.
    pub interiors: Vec<(hearth_game::interiors::InteriorParts, [f32; 3], [f32; 3])>,
}

pub const PLASTERS: [[f32; 3]; 6] = [[0.86, 0.82, 0.74], [0.88, 0.78, 0.62], [0.84, 0.74, 0.66], [0.88, 0.76, 0.72], [0.74, 0.78, 0.8], [0.82, 0.8, 0.7]];
pub const ROOFS: [[f32; 3]; 6] = [[0.66, 0.3, 0.2], [0.34, 0.4, 0.55], [0.36, 0.48, 0.32], [0.5, 0.28, 0.36], [0.42, 0.3, 0.22], [0.7, 0.42, 0.22]];
pub const PAINTS: [[f32; 3]; 6] = [[0.2, 0.45, 0.48], [0.62, 0.2, 0.18], [0.28, 0.45, 0.24], [0.22, 0.32, 0.6], [0.72, 0.55, 0.18], [0.45, 0.25, 0.5]];
pub const BLOOMS: [[f32; 3]; 5] = [[0.95, 0.3, 0.35], [0.98, 0.8, 0.25], [0.95, 0.55, 0.8], [0.6, 0.45, 0.95], [1.0, 0.98, 0.95]];

/// A rectangular ring of beams round `c`: outer half-sizes `hx`, `hy`, each beam `width` in from the outside, `half_h`
/// up and down.
fn ring(m: &mut MeshData, c: Vec3, hx: f32, hy: f32, width: f32, half_h: f32) {
    let w = width * 0.5;
    for e in [-1.0f32, 1.0] {
        add_box_raw(m, c + Vec3::Y * e * (hy - w), Vec3::X * hx, Vec3::Y * w, Vec3::Z * half_h);
        add_box_raw(m, c + Vec3::X * e * (hx - w), Vec3::X * w, Vec3::Y * (hy - width), Vec3::Z * half_h);
    }
}

fn add_box_raw(m: &mut MeshData, c: Vec3, a: Vec3, b: Vec3, h: Vec3) {
    hearth_game::interiors::add_box(m, c, a, b, h);
}

/// A triangle facing `out`.
fn tri(m: &mut MeshData, a: Vec3, b: Vec3, c: Vec3, out: Vec3) {
    let n = out.normalize_or_zero();
    let i = m.vertices.len() as u32;
    for p in [a, b, c] {
        m.vertices.push(Vertex { pos: p.to_array(), normal: n.to_array(), uv: [0.0, 0.0] });
    }
    if (b - a).cross(c - a).dot(n) >= 0.0 {
        m.indices.extend([i, i + 1, i + 2]);
    } else {
        m.indices.extend([i, i + 2, i + 1]);
    }
}

/// Builds one house into the parts. `floor_at` finds the floor's height under a point.
pub fn build_house(h: &House, ground: f32, parts: &mut HouseParts, add_box: &dyn Fn(&mut MeshData, Vec3, Vec3, Vec3, Vec3), ball: &dyn Fn(f32) -> MeshData) {
    let r = |k: u64| hash(h.seed as i64, k as i64, 7001);
    let pick = |k: u64, n: usize| (r(k) * n as f32) as usize % n;
    let plaster_c = PLASTERS[pick(1, 6)];
    let roof_c = ROOFS[pick(2, 6)];
    let paint_c = PAINTS[pick(3, 6)];
    let (w, l, eave) = (h.size[0], h.size[1], h.size[2].max(4.2));
    let c = Vec3::new(h.at[0], h.at[1], ground);
    let storeys = if eave >= 7.5 { 2 } else { 1 };
    // storeys of a height you'd live in (the eaves come down to suit)
    let storey_h = ((eave - 0.7) / storeys as f32).min(3.5);
    let jut = if storeys == 2 { 0.45 } else { 0.0 };
    let (mut plas, mut paint, mut roof, mut flower) = (MeshData::default(), MeshData::default(), MeshData::default(), MeshData::default());
    let tm = &mut parts.timber;
    // the footing: dressed stone a little wider than the walls, set into the floor
    add_box(&mut parts.stone, c + Vec3::Z * 0.25, Vec3::X * (w * 0.5 + 0.12), Vec3::Y * (l * 0.5 + 0.12), Vec3::Z * 0.55);
    // each storey: a plaster box, its frame, its windows
    let door_side = h.door.as_str();
    // a house you can walk into: its storeys and its holes, for the rooms' builder
    let mut shell_storeys = Vec::new();
    let mut openings = Vec::new();
    let mut door_opening = None;
    for s in 0..storeys {
        let z0 = c.z + 0.7 + s as f32 * storey_h;
        let grow = if s == 1 { jut } else { 0.0 };
        let (hw, hl) = (w * 0.5 + grow, l * 0.5 + grow);
        if h.open {
            shell_storeys.push(interiors::Storey { floor: z0, height: storey_h, half: [hw, hl] });
        } else {
            add_box(&mut plas, Vec3::new(c.x, c.y, z0 + storey_h * 0.5), Vec3::X * hw, Vec3::Y * hl, Vec3::Z * storey_h * 0.5);
        }
        // the jetty: joists' ends showing under the upper storey
        // (a ring round the walls, not a slab through the house, so rooms inside stay clear)
        if s == 1 {
            ring(tm, Vec3::new(c.x, c.y, z0 - 0.12), hw + 0.05, hl + 0.05, 0.75, 0.14);
        }
        // a square post up each corner, over the corner's edge, so the two walls' frames meet
        for (ex, ey) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            add_box(tm, Vec3::new(c.x + ex * (hw + 0.01), c.y + ey * (hl + 0.01), z0 + storey_h * 0.5), Vec3::X * 0.15, Vec3::Y * 0.15, Vec3::Z * storey_h * 0.5);
        }
        // sills and plates: beams round the bottom and top of the storey
        for zz in [z0 + 0.1, z0 + storey_h - 0.1] {
            ring(tm, Vec3::new(c.x, c.y, zz), hw + 0.06, hl + 0.06, 0.24, 0.11);
        }
        // the four walls: posts, a brace at each end, windows between
        for (side, len, along, out) in [("y-", 2.0 * hw, Vec3::X, -Vec3::Y), ("y+", 2.0 * hw, Vec3::X, Vec3::Y), ("x-", 2.0 * hl, Vec3::Y, -Vec3::X), ("x+", 2.0 * hl, Vec3::Y, Vec3::X)] {
            let half_out = if out.x != 0.0 { hw } else { hl };
            let face = Vec3::new(c.x, c.y, 0.0) + out * (half_out + 0.04);
            let nwin = ((len - 1.6) / 2.8).floor().max(1.0) as i32;
            let door_here = s == 0 && side == door_side;
            // posts at the corners and between the windows
            for k in 0..=nwin {
                let t = k as f32 / nwin as f32 - 0.5;
                let p = face + along * t * (len - 0.3) + Vec3::Z * (z0 + storey_h * 0.5);
                add_box(tm, p, along * 0.12, out * 0.06, Vec3::Z * storey_h * 0.5);
            }
            // a brace from each corner post up to the middle of the bay next to it
            for e in [-1.0f32, 1.0] {
                let bottom = face + along * e * (len * 0.5 - 0.2) + Vec3::Z * (z0 + 0.2);
                let top = face + along * e * (len * 0.5 - 0.2 - (len / nwin as f32) * 0.38) + Vec3::Z * (z0 + storey_h - 0.25);
                let mid = (bottom + top) * 0.5;
                add_box(tm, mid, (top - bottom) * 0.5, out * 0.05, (top - bottom).cross(out).normalize() * 0.09);
            }
            for k in 0..nwin {
                let t = (k as f32 + 0.5) / nwin as f32 - 0.5;
                let mid = face + along * t * (len - 0.3);
                let is_door = door_here && k == nwin / 2;
                if is_door {
                    // a plank door in a frame, a step, and a little roof over it on brackets
                    let dc = mid + Vec3::Z * (z0 + 1.05);
                    if h.open {
                        door_opening = Some(interiors::Opening { side: interiors::Side::from_name(side).unwrap(), storey: 0, at: t * (len - 0.3), half_width: 0.64, bottom: 0.0, top: 2.12 });
                    } else {
                        add_box(&mut paint, dc + out * 0.02, along * 0.62, out * 0.05, Vec3::Z * 1.05);
                    }
                    add_box(tm, dc + out * 0.06 + along * 0.7, along * 0.08, out * 0.06, Vec3::Z * 1.15);
                    add_box(tm, dc + out * 0.06 - along * 0.7, along * 0.08, out * 0.06, Vec3::Z * 1.15);
                    add_box(tm, dc + out * 0.06 + Vec3::Z * 1.15, along * 0.78, out * 0.06, Vec3::Z * 0.1);
                    add_box(&mut parts.stone, mid + Vec3::Z * (z0 - 0.15) + out * 0.45, along * 0.9, out * 0.45, Vec3::Z * 0.15);
                    let hood = dc + Vec3::Z * 1.55 + out * 0.45;
                    add_box(&mut roof, hood, along * 1.1, (out * 0.5 + Vec3::Z * 0.22).normalize() * 0.55, (Vec3::Z - out * 0.4).normalize() * 0.05);
                    parts.lights.push((dc + Vec3::Z * 0.9 + out * 0.9 + along * 0.95, [1.0, 0.66, 0.32], 0.9));
                    // a lantern on a bracket beside the door
                    add_box(tm, dc + Vec3::Z * 0.75 + out * 0.25 + along * 0.95, out * 0.25, along * 0.03, Vec3::Z * 0.03);
                    add_box(&mut parts.windows, dc + Vec3::Z * 0.55 + out * 0.45 + along * 0.95, Vec3::X * 0.1, Vec3::Y * 0.1, Vec3::Z * 0.15);
                    // things set out by the door: a barrel or two, crates, a bench, a plant in a pot, sacks
                    let g = c.z;
                    let by = |t: f32, o: f32| Vec3::new(mid.x, mid.y, g) + along * t + out * o;
                    let put_ball = |m: &mut MeshData, at: Vec3, rad: f32, sz: f32| {
                        let b = ball(rad);
                        let base = m.vertices.len() as u32;
                        m.vertices.extend(b.vertices.iter().map(|v| Vertex { pos: (Vec3::from(v.pos) * Vec3::new(1.0, 1.0, sz / 1.6) + at).to_array(), ..*v }));
                        m.indices.extend(b.indices.iter().map(|i| i + base));
                    };
                    let side_t = if r(30) < 0.5 { -1.0 } else { 1.0 };
                    match pick(31, 4) {
                        0 => {
                            for q in 0..2 {
                                let at = by(side_t * (1.6 + q as f32 * 0.75), 0.55) + Vec3::Z * 0.45;
                                put_ball(tm, at, 0.33, 1.45);
                                for hz in [-0.28f32, 0.28] {
                                    add_box(&mut parts.stone, at + Vec3::Z * hz, Vec3::X * 0.33, Vec3::Y * 0.33, Vec3::Z * 0.025);
                                }
                            }
                        }
                        1 => {
                            add_box(tm, by(side_t * 1.8, 0.5) + Vec3::Z * 0.3, along * 0.32, out * 0.3, Vec3::Z * 0.3);
                            add_box(tm, by(side_t * 2.5, 0.45) + Vec3::Z * 0.26, along * 0.27, out * 0.27, Vec3::Z * 0.26);
                            add_box(tm, by(side_t * 2.0, 0.48) + Vec3::Z * 0.82, along * 0.25, out * 0.24, Vec3::Z * 0.22);
                        }
                        2 => {
                            add_box(tm, by(side_t * 2.2, 0.45) + Vec3::Z * 0.45, along * 0.8, out * 0.2, Vec3::Z * 0.04);
                            for e in [-0.65f32, 0.65] {
                                add_box(tm, by(side_t * 2.2 + e, 0.45) + Vec3::Z * 0.21, along * 0.05, out * 0.17, Vec3::Z * 0.21);
                            }
                        }
                        _ => {
                            let mut sack = MeshData::default();
                            for q in 0..3 {
                                put_ball(&mut sack, by(side_t * (1.6 + q as f32 * 0.5), 0.5) + Vec3::Z * 0.28, 0.26, 1.2);
                            }
                            parts.props.push((sack, [0.72, 0.62, 0.45]));
                        }
                    }
                    // and nearly always a plant in a pot on the other side
                    if r(32) < 0.8 {
                        let mut pot = MeshData::default();
                        lathe(&mut pot, by(-side_t * 1.5, 0.5), &[(0.16, 0.0), (0.2, 0.05), (0.24, 0.38), (0.27, 0.42), (0.27, 0.46)], 1.0);
                        parts.props.push((pot, [0.7, 0.36, 0.22]));
                        let mut leaves = MeshData::default();
                        fern(&mut leaves, by(-side_t * 1.5, 0.5) + Vec3::Z * 0.42, 0.75, h.seed as i64 * 17 + 5, add_box);
                        fern(&mut leaves, by(-side_t * 1.5, 0.5) + Vec3::Z * 0.44, 0.5, h.seed as i64 * 17 + 6, add_box);
                        parts.props.push((leaves, [0.3, 0.55, 0.25]));
                    }
                    continue;
                }
                // a house you can walk into has its stair along the back wall downstairs: no windows behind it
                let back_side = match door_side { "x-" => "x+", "x+" => "x-", "y-" => "y+", _ => "y-" };
                if h.open && s == 0 && side == back_side {
                    continue;
                }
                // a window: frame, panes (lit or dark), shutters open against the wall, sometimes a box of flowers
                let wz = z0 + (storey_h * 0.55).min(1.65);
                let (ww, wh) = (0.55, 0.62);
                let lit = h.lit && r(100 + s as u64 * 10 + k as u64) < 0.8 && !h.open;
                let pane = mid + Vec3::Z * wz - out * 0.02;
                if h.open {
                    openings.push(interiors::Opening { side: interiors::Side::from_name(side).unwrap(), storey: s, at: t * (len - 0.3), half_width: ww + 0.02, bottom: (storey_h * 0.55).min(1.65) - wh - 0.02, top: (storey_h * 0.55).min(1.65) + wh + 0.02 });
                    add_box(&mut parts.glass, pane - out * 0.06, along * ww, out * 0.012, Vec3::Z * wh);
                } else {
                    add_box(if lit { &mut parts.windows } else { &mut parts.dark_windows }, pane, along * ww, out * 0.04, Vec3::Z * wh);
                }
                add_box(tm, pane + out * 0.06, along * 0.03, out * 0.03, Vec3::Z * wh);
                add_box(tm, pane + out * 0.06, along * ww, out * 0.03, Vec3::Z * 0.03);
                for e in [-1.0f32, 1.0] {
                    add_box(tm, pane + out * 0.06 + along * e * (ww + 0.05), along * 0.05, out * 0.06, Vec3::Z * (wh + 0.08));
                    add_box(tm, pane + out * 0.06 + Vec3::Z * e * (wh + 0.05), along * (ww + 0.1), out * 0.07, Vec3::Z * 0.05);
                    // a shutter folded back flat against the wall
                    add_box(&mut paint, pane + out * 0.09 + along * e * (ww + 0.42), along * 0.3, out * 0.03, Vec3::Z * wh);
                    for q in [-0.5f32, 0.0, 0.5] {
                        add_box(tm, pane + out * 0.13 + along * e * (ww + 0.42) + Vec3::Z * q * wh, along * 0.28, out * 0.015, Vec3::Z * 0.025);
                    }
                }
                if lit {
                    parts.lights.push((pane + out * 1.2, [1.0, 0.68, 0.34], 1.1));
                }
                if r(200 + s as u64 * 10 + k as u64) < 0.45 {
                    let bx = pane + out * 0.28 - Vec3::Z * (wh + 0.22);
                    add_box(&mut paint, bx, along * (ww + 0.05), out * 0.2, Vec3::Z * 0.14);
                    let bloom = BLOOMS[pick(300 + s as u64 * 10 + k as u64, 5)];
                    let mut fl = MeshData::default();
                    let mut hearts = MeshData::default();
                    for q in 0..7 {
                        let t = q as f32 / 6.0 - 0.5;
                        let at = bx + along * t * ww * 1.75 + Vec3::Z * (0.3 + r(410 + q) * 0.16) + out * (r(420 + q) - 0.5) * 0.16;
                        bloom_head(&mut fl, &mut hearts, at, 0.13 + r(400 + q) * 0.05, out, r(430 + q), add_box);
                        // its stem
                        add_box(&mut flower, at - Vec3::Z * 0.1, along * 0.008, out * 0.008, Vec3::Z * 0.1);
                    }
                    parts.flowers.push((fl, bloom));
                    parts.flowers.push((hearts, [0.95, 0.78, 0.25]));
                    // leaves spilling over the box's edge
                    for q in 0..3 {
                        fern(&mut flower, bx + out * 0.06 + along * (q as f32 - 1.0) * ww * 0.6 + Vec3::Z * 0.1, 0.27, s as i64 * 31 + k as i64 * 7 + q as i64 + h.seed as i64 * 101, add_box);
                    }
                }
            }
        }
    }
    // the roof: a steep gable along the longer side, eaves and verges overhanging, a ridge beam, a chimney
    let top_z = c.z + 0.7 + storeys as f32 * storey_h;
    let (hw, hl) = (w * 0.5 + jut, l * 0.5 + jut);
    let ridge_along_x = w >= l;
    let (span, run) = if ridge_along_x { (hl, hw) } else { (hw, hl) };
    let pitch = 0.8f32 + r(5) * 0.25; // rise over run
    let rise = span * pitch;
    let (along, across) = if ridge_along_x { (Vec3::X, Vec3::Y) } else { (Vec3::Y, Vec3::X) };
    let over = 0.55;
    for e in [-1.0f32, 1.0] {
        // a slope from the ridge down past the wall, thick enough to read
        let low = Vec3::new(c.x, c.y, top_z) + across * e * (span + over) - Vec3::Z * over * pitch;
        let high = Vec3::new(c.x, c.y, top_z + rise);
        let mid = (low + high) * 0.5;
        let down = (low - high) * 0.5;
        let nrm = down.cross(along).normalize() * if e > 0.0 { -1.0 } else { 1.0 };
        let nrm = if nrm.z < 0.0 { -nrm } else { nrm };
        add_box(tm, mid + nrm * 0.1, along * (run + over), down, nrm * 0.1);
        // the tiles on top: their own picture coordinates, a tile course every foot down the slope
        let (ua, ud) = ((run + over) * 2.0, down.length() * 2.0);
        let q = |sa: f32, sd: f32| mid + nrm * 0.205 + along * sa * (run + over) + down * sd;
        let base = roof.vertices.len() as u32;
        for (sa, sd) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            roof.vertices.push(Vertex { pos: q(sa, sd).to_array(), normal: nrm.to_array(), uv: [(sa + 1.0) * 0.5 * ua / 2.4, (sd + 1.0) * 0.5 * ud / 1.8] });
        }
        let (p0, p1, p2) = (q(-1.0, -1.0), q(1.0, -1.0), q(1.0, 1.0));
        if (p1 - p0).cross(p2 - p0).dot(nrm) >= 0.0 {
            roof.indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        } else {
            roof.indices.extend([base, base + 2, base + 1, base, base + 3, base + 2]);
        }
        // the barge boards along its gable edges
        for g in [-1.0f32, 1.0] {
            add_box(tm, mid + along * g * (run + over + 0.04) + nrm * 0.05, along * 0.05, down, nrm * 0.16);
        }
        // the gable wall under it (a triangle of plaster each end)
        for g in [-1.0f32, 1.0] {
            let gc = Vec3::new(c.x, c.y, top_z) + along * g * run;
            tri(&mut plas, gc + across * e * span, gc + Vec3::Z * rise, gc, along * g);
            // a timber post up the middle of the gable, and a little round vent
            if e > 0.0 {
                add_box(tm, gc + along * g * 0.05 + Vec3::Z * rise * 0.5, across * 0.1, along * 0.06, Vec3::Z * rise * 0.5);
                add_box(tm, gc + along * g * 0.05 + Vec3::Z * rise * 0.33, across * span * 0.66, along * 0.06, Vec3::Z * 0.09);
            }
        }
    }
    add_box(tm, Vec3::new(c.x, c.y, top_z + rise + 0.18), along * (run + over + 0.08), across * 0.16, Vec3::Z * 0.14);
    // the chimney: stone, up through one slope, a cap
    let chx = Vec3::new(c.x, c.y, 0.0) + along * (run * (0.25 + r(6) * 0.45) * if r(7) < 0.5 { -1.0 } else { 1.0 }) + across * span * 0.35;
    let ch_top = top_z + rise + 1.2;
    // its foot just over the top storey's ceiling slab, not level with the ceiling (where it showed through as a grey
    // patch in the room under it)
    let ch_foot = top_z + 0.15;
    add_box(&mut parts.stone, Vec3::new(chx.x, chx.y, (ch_foot + ch_top) * 0.5), Vec3::X * 0.5, Vec3::Y * 0.5, Vec3::Z * (ch_top - ch_foot) * 0.5);
    add_box(&mut parts.stone, Vec3::new(chx.x, chx.y, ch_top + 0.08), Vec3::X * 0.62, Vec3::Y * 0.62, Vec3::Z * 0.08);
    // now and then a hanging sign over the door
    if r(8) < 0.45 {
        let (dx, dy) = match door_side { "x-" => (-1.0, 0.0), "x+" => (1.0, 0.0), "y-" => (0.0, -1.0), _ => (0.0, 1.0) };
        let out = Vec3::new(dx, dy, 0.0);
        let side = out.cross(Vec3::Z);
        let half = if dx != 0.0 { hw } else { hl };
        let base = Vec3::new(c.x, c.y, c.z + 3.2) + out * half + side * 1.6;
        // a bracket out from the wall with a brace under it, the board hanging from it on two short chains
        add_box(tm, base + out * 0.55, out * 0.6, side * 0.05, Vec3::Z * 0.05);
        let (b0, b1) = (base + out * 0.08 - Vec3::Z * 0.55, base + out * 0.6);
        add_box(tm, (b0 + b1) * 0.5, (b1 - b0) * 0.5, side * 0.04, (b1 - b0).cross(side).normalize() * 0.04);
        for e in [0.5f32, 1.0] {
            add_box(tm, base + out * e - Vec3::Z * 0.12, out * 0.012, side * 0.012, Vec3::Z * 0.1);
        }
        add_box(&mut paint, base + out * 0.75 - Vec3::Z * 0.5, out * 0.38, side * 0.04, Vec3::Z * 0.28);
        add_box(tm, base + out * 0.75 - Vec3::Z * 0.5, out * 0.42, side * 0.03, Vec3::Z * 0.32);
    }
    if h.open {
        if let Some(door) = door_opening {
            let shell = interiors::Shell { center: [c.x, c.y], storeys: shell_storeys, wall: 0.25, door, windows: openings };
            let cloth = [PAINTS[pick(11, 6)], [0.62, 0.22, 0.2], [0.9, 0.88, 0.8], [0.85, 0.8, 0.66]];
            let inside = [0.93, 0.89, 0.8];
            let style = interiors::Style { plaster_out: plaster_c, plaster_in: inside, cloth, seed: h.seed, mirror: (h.seed / 7) % 2 == 1, door_swing: if h.door_open.unwrap_or(r(77) < 0.45) { 1.2 } else { 0.0 } };
            parts.interiors.push((interiors::build(&shell, &style), plaster_c, inside));
        }
    }
    parts.plaster.push((plas, plaster_c));
    parts.roofs.push((roof, roof_c));
    parts.painted.push((paint, paint_c));
    if !flower.indices.is_empty() {
        parts.flowers.push((flower, [0.25, 0.5, 0.22]));
    }
}

// ---------------------------------------------------------------- market goods

/// A turned shape (a pot, a jug, a bowl): a profile of (radius, height) points round the upright at `at`.
pub fn lathe(m: &mut MeshData, at: Vec3, prof: &[(f32, f32)], scale: f32) {
    let segs = 14u32;
    let base = m.vertices.len() as u32;
    for (i, &(rr, hz)) in prof.iter().enumerate() {
        let (pr, ph) = prof[i.saturating_sub(1)];
        let (nr, nh) = prof[(i + 1).min(prof.len() - 1)];
        let slope = Vec2::new(nh - ph, -(nr - pr)).normalize_or(Vec2::X);
        for j in 0..segs {
            let a = j as f32 / segs as f32 * std::f32::consts::TAU;
            let d = Vec3::new(a.cos(), a.sin(), 0.0);
            let n = (d * slope.x + Vec3::Z * slope.y).normalize_or(d);
            m.vertices.push(Vertex { pos: (at + d * rr * scale + Vec3::Z * hz * scale).to_array(), normal: n.to_array(), uv: [j as f32 / segs as f32, i as f32 / prof.len() as f32] });
        }
    }
    for i in 0..prof.len() as u32 - 1 {
        for j in 0..segs {
            let (a, b) = (base + i * segs + j, base + i * segs + (j + 1) % segs);
            let (c, d) = (a + segs, b + segs);
            m.indices.extend([a, b, d, a, d, c]);
        }
    }
}

/// What a stall sells, by its number: a counter laid out with that one kind of thing.
pub const GOODS: [&str; 6] = ["fruit", "greens", "bread", "pots", "cloth", "fish"];

/// Goods for one counter, `front` its middle, `side` along it (half its width), `fwd` toward the street: a list of
/// (mesh, colour) small piles, baskets and rolls.
#[allow(clippy::too_many_arguments)]
pub fn goods(kind: &str, front: Vec3, side: Vec3, fwd: Vec3, hw: f32, seed: i64, add_box: &dyn Fn(&mut MeshData, Vec3, Vec3, Vec3, Vec3), ball: &dyn Fn(f32) -> MeshData) -> Vec<(MeshData, [f32; 3])> {
    let r = |k: i64| hash(seed, k, 8101);
    let mut out: Vec<(MeshData, [f32; 3])> = Vec::new();
    let put_ball = |m: &mut MeshData, at: Vec3, rad: f32, squash: f32| {
        let b = ball(rad);
        let base = m.vertices.len() as u32;
        m.vertices.extend(b.vertices.iter().map(|v| Vertex { pos: (Vec3::from(v.pos) * Vec3::new(1.0, 1.0, squash / 1.6) + at).to_array(), ..*v }));
        m.indices.extend(b.indices.iter().map(|i| i + base));
    };
    let top = front + Vec3::Z * 0.95;
    let slots = ((hw * 2.0) / 0.55).floor().max(1.0) as i64;
    let mut basket = MeshData::default();
    match kind {
        "fruit" | "greens" => {
            let cols: &[[f32; 3]] = if kind == "fruit" { &[[0.85, 0.15, 0.12], [0.98, 0.62, 0.12], [0.95, 0.85, 0.25], [0.55, 0.75, 0.2]] } else { &[[0.35, 0.62, 0.22], [0.55, 0.75, 0.3], [0.7, 0.35, 0.55], [0.9, 0.55, 0.2]] };
            for k in 0..slots {
                let at = top + side * ((k as f32 + 0.5) / slots as f32 * 2.0 - 1.0) * hw * 0.92;
                // a shallow basket heaped with one colour
                add_box(&mut basket, at + Vec3::Z * 0.06, side * 0.24, fwd * 0.24, Vec3::Z * 0.06);
                let mut heap = MeshData::default();
                let rad = if kind == "greens" { 0.09 } else { 0.065 };
                for q in 0..9 {
                    let a = q as f32 * 2.4;
                    let d = (q as f32).sqrt() * 0.07;
                    put_ball(&mut heap, at + side * a.cos() * d + fwd * a.sin() * d + Vec3::Z * (0.16 + (3.0 - (q as f32).sqrt()) * 0.03), rad * (0.85 + r(k * 20 + q) * 0.3), if kind == "greens" { 1.3 } else { 1.6 });
                }
                out.push((heap, cols[((r(k) * cols.len() as f32) as usize).min(cols.len() - 1)]));
            }
        }
        "bread" => {
            let mut loaves = MeshData::default();
            for k in 0..slots * 2 {
                let at = top + side * ((k as f32 + 0.5) / (slots * 2) as f32 * 2.0 - 1.0) * hw * 0.92 + fwd * (r(k) - 0.5) * 0.25;
                put_ball(&mut loaves, at + Vec3::Z * 0.06, 0.1 + r(k + 50) * 0.04, 0.9);
            }
            out.push((loaves, [0.78, 0.5, 0.24]));
        }
        "pots" => {
            let glazes = [[0.72, 0.38, 0.22], [0.25, 0.42, 0.55], [0.82, 0.74, 0.58], [0.38, 0.5, 0.32]];
            for k in 0..slots + 1 {
                let at = top + side * ((k as f32 + 0.5) / (slots + 1) as f32 * 2.0 - 1.0) * hw * 0.92 + fwd * (r(k + 9) - 0.5) * 0.2;
                let s = 1.15 + r(k) * 0.4;
                // a jug or a bowl: a profile turned round
                let prof: &[(f32, f32)] = if r(k + 20) < 0.6 { &[(0.07, 0.0), (0.12, 0.05), (0.14, 0.13), (0.11, 0.22), (0.05, 0.28), (0.06, 0.33), (0.07, 0.34)] } else { &[(0.06, 0.0), (0.13, 0.03), (0.18, 0.08), (0.19, 0.1)] };
                let mut pot = MeshData::default();
                lathe(&mut pot, at, prof, s);
                out.push((pot, glazes[(r(k + 30) * 4.0) as usize % 4]));
            }
        }
        "cloth" => {
            let cols = [[0.75, 0.2, 0.25], [0.2, 0.4, 0.7], [0.85, 0.7, 0.3], [0.3, 0.6, 0.45], [0.6, 0.35, 0.65]];
            for k in 0..slots {
                let at = top + side * ((k as f32 + 0.5) / slots as f32 * 2.0 - 1.0) * hw * 0.92;
                let mut roll = MeshData::default();
                add_box(&mut roll, at + Vec3::Z * 0.1, side * 0.2, fwd * 0.28, Vec3::Z * 0.1);
                add_box(&mut roll, at + Vec3::Z * 0.27, side * 0.18, fwd * 0.26, Vec3::Z * 0.07);
                out.push((roll, cols[(r(k) * 5.0) as usize % 5]));
            }
        }
        _ => {
            let mut fish = MeshData::default();
            add_box(&mut basket, top + Vec3::Z * 0.05, side * hw * 0.9, fwd * 0.3, Vec3::Z * 0.05);
            for k in 0..slots * 3 {
                let at = top + side * ((k as f32 + 0.5) / (slots * 3) as f32 * 2.0 - 1.0) * hw * 0.85 + Vec3::Z * 0.12;
                put_ball(&mut fish, at, 0.06, 0.6);
                add_box(&mut fish, at + fwd * 0.14, side * 0.04, fwd * 0.1, Vec3::Z * 0.035);
            }
            out.push((fish, [0.62, 0.68, 0.74]));
            let mut ice = MeshData::default();
            add_box(&mut ice, top + Vec3::Z * 0.08, side * hw * 0.88, fwd * 0.28, Vec3::Z * 0.02);
            out.push((ice, [0.85, 0.92, 0.96]));
        }
    }
    if !basket.indices.is_empty() {
        out.push((basket, [0.62, 0.45, 0.25]));
    }
    out
}

// ---------------------------------------------------------------- dressing a carved hall

/// Dressing for a carved hall (the box it fills, its floor at `min`'s z): a tiled floor and a carpet up the middle,
/// trim along the foot and top of the walls (hiding where wall meets floor and roof), pilasters with niches between
/// them holding statues and urns, two rows of columns if it's wide, beams across the roof, hanging lamps, and at the
/// far end (`toward`) a dais with an altar, a great statue, banners and two tall braziers.
#[derive(Deserialize, Clone)]
pub struct Dress {
    pub min: [f32; 3],
    pub max: [f32; 3],
    /// Toward the far end (one of the axes): [0, 1], [0, -1], [1, 0] or [-1, 0].
    pub toward: [f32; 2],
    /// Its colours: "temple" (marble and gold, red cloth) or "hall" (sandstone and bronze, blue cloth).
    #[serde(default)]
    pub style: String,
    #[serde(default)]
    pub seed: u64,
}

#[derive(Default)]
pub struct DressParts {
    pub stone: MeshData,
    /// The statues, carved in the same stone but drawn a little darker so their shapes shade.
    pub statues: MeshData,
    pub light_tiles: MeshData,
    pub dark_tiles: MeshData,
    pub metal: MeshData,
    pub carpet: MeshData,
    pub carpet_edge: MeshData,
    pub cloth: Vec<(MeshData, [f32; 3])>,
    pub shadow: MeshData,
    /// Flames to draw and light (place, colour, strength).
    pub flames: Vec<(Vec3, [f32; 3], f32)>,
    /// Soft lamps with no flame (place, colour, strength, reach).
    pub glows: Vec<(Vec3, [f32; 3], f32, f32)>,
    /// Spot lights that model a statue: (where, pointing, colour, how bright, how far).
    pub keys: Vec<(Vec3, Vec3, [f32; 3], f32, f32)>,
}

fn quad(m: &mut MeshData, c: Vec3, a: Vec3, b: Vec3, n: Vec3, uv_scale: f32) {
    let base = m.vertices.len() as u32;
    for (sa, sb) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        let p = c + a * sa + b * sb;
        m.vertices.push(Vertex { pos: p.to_array(), normal: n.to_array(), uv: [(sa + 1.0) * 0.5 * a.length() * 2.0 / uv_scale, (sb + 1.0) * 0.5 * b.length() * 2.0 / uv_scale] });
    }
    let (p0, p1, p2) = (c - a - b, c + a - b, c + a + b);
    if (p1 - p0).cross(p2 - p0).dot(n) >= 0.0 {
        m.indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    } else {
        m.indices.extend([base, base + 2, base + 1, base, base + 3, base + 2]);
    }
}

/// A smooth flat band round `c` in the plane of `u` and `v` (facing `n`), from radius `r0` to `r1`, between angles
/// `a0` and `a1`, `thick` deep: halos, rings, arches.
#[allow(clippy::too_many_arguments)]
pub fn ring_band(m: &mut MeshData, c: Vec3, u: Vec3, v: Vec3, n: Vec3, r0: f32, r1: f32, a0: f32, a1: f32, thick: f32) {
    let steps = (((a1 - a0).abs() * r1.max(0.3) / 0.08).ceil() as usize).clamp(12, 160);
    let dir = |a: f32| u * a.cos() + v * a.sin();
    let mut quad4 = |p: [Vec3; 4], nn: Vec3| {
        let i = m.vertices.len() as u32;
        for q in p {
            m.vertices.push(Vertex { pos: q.to_array(), normal: nn.to_array(), uv: [0.5, 0.5] });
        }
        if (p[1] - p[0]).cross(p[2] - p[0]).dot(nn) >= 0.0 {
            m.indices.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
        } else {
            m.indices.extend([i, i + 2, i + 1, i, i + 3, i + 2]);
        }
    };
    for k in 0..steps {
        let (t0, t1) = (a0 + (a1 - a0) * k as f32 / steps as f32, a0 + (a1 - a0) * (k + 1) as f32 / steps as f32);
        let (d0, d1) = (dir(t0), dir(t1));
        for (off, nn) in [(n * thick * 0.5, n), (-n * thick * 0.5, -n)] {
            quad4([c + off + d0 * r0, c + off + d0 * r1, c + off + d1 * r1, c + off + d1 * r0], nn);
        }
        let h = n * thick * 0.5;
        quad4([c + d0 * r1 - h, c + d0 * r1 + h, c + d1 * r1 + h, c + d1 * r1 - h], (d0 + d1).normalize());
        if r0 > 0.0 {
            quad4([c + d0 * r0 - h, c + d0 * r0 + h, c + d1 * r0 + h, c + d1 * r0 - h], -(d0 + d1).normalize());
        }
    }
}

/// A ball stretched along a frame: `x`, `y` and `z` half-sizes along `side`, `face` and up.
fn blob(m: &mut MeshData, ball: &dyn Fn(f32) -> MeshData, c: Vec3, side: Vec3, face: Vec3, size: Vec3) {
    let b = ball(1.0);
    let base = m.vertices.len() as u32;
    let up = Vec3::Z;
    for v in &b.vertices {
        // the ball comes 1.6 tall: undo that, then lay it on the frame
        let p = Vec3::from(v.pos) * Vec3::new(1.0, 1.0, 1.0 / 1.6);
        let nn = Vec3::from(v.normal);
        let pos = c + side * p.x * size.x + face * p.y * size.y + up * p.z * size.z;
        let nrm = (side * nn.x / size.x + face * nn.y / size.y + up * nn.z / size.z).normalize_or(nn);
        m.vertices.push(Vertex { pos: pos.to_array(), normal: nrm.to_array(), uv: v.uv });
    }
    m.indices.extend(b.indices.iter().map(|i| i + base));
}

/// How far cloth stands out at angle `a` round a robe with `folds` folds: rounded ridges and narrow valleys between,
/// unevenly spaced, some deep and some shallow.
fn fold_at(a: f32, folds: f32, seed: i64) -> f32 {
    let ph = seed as f32 * 1.7;
    let warp = a + 0.22 * (a * 3.0 + ph).sin() + 0.12 * (a * 5.0 + ph * 2.3).sin();
    let w = (warp * folds).sin() * 0.5 + 0.5;
    let amp = 0.6 + 0.4 * ((a * 2.0 + ph * 0.7).sin() * 0.6 + (a * 7.0 + ph * 1.3).sin() * 0.4);
    (w.powf(0.6) * 1.2 - 0.7) * amp + (warp * folds * 2.0 + 1.3).sin() * 0.08
}

/// A turned shape whose surface falls in folds like cloth: `folds` round it, deepest at the hem.
fn lathe_folds(m: &mut MeshData, at: Vec3, prof: &[(f32, f32)], scale: f32, folds: f32, depth: f32, seed: i64) {
    // about twelve steps across each fold, so its valley comes out sharp
    let segs = ((folds * 12.0) as u32).max(48);
    let base = m.vertices.len() as u32;
    let top = prof.last().map(|p| p.1).unwrap_or(1.0).max(0.01);
    for &(rr, hz) in prof.iter() {
        let hem = (1.0 - hz / top).clamp(0.0, 1.0);
        for j in 0..segs {
            let a = j as f32 / segs as f32 * std::f32::consts::TAU;
            let fold = fold_at(a, folds, seed);
            let r = rr * (1.0 + depth * (0.25 + 0.75 * hem) * fold);
            let d = Vec3::new(a.cos(), a.sin(), 0.0);
            m.vertices.push(Vertex { pos: (at + d * r * scale + Vec3::Z * hz * scale).to_array(), normal: d.to_array(), uv: [0.0, 0.0] });
        }
    }
    let idx0 = m.indices.len();
    for i in 0..prof.len() as u32 - 1 {
        for j in 0..segs {
            let (a, b) = (base + i * segs + j, base + i * segs + (j + 1) % segs);
            let (c, d) = (a + segs, b + segs);
            m.indices.extend([a, b, d, a, d, c]);
        }
    }
    // normals from the finished surface, so the folds shade
    let mut nrm = vec![Vec3::ZERO; m.vertices.len() - base as usize];
    for t in m.indices[idx0..].chunks(3) {
        let (a, b, c) = (Vec3::from(m.vertices[t[0] as usize].pos), Vec3::from(m.vertices[t[1] as usize].pos), Vec3::from(m.vertices[t[2] as usize].pos));
        let f = (b - a).cross(c - a);
        for &i in t {
            nrm[(i - base) as usize] += f;
        }
    }
    for (i, n) in nrm.iter().enumerate() {
        let v = &mut m.vertices[base as usize + i];
        let old = Vec3::from(v.normal);
        let nn = n.normalize_or(old);
        v.normal = (if nn.dot(old) < 0.0 { -nn } else { nn }).to_array();
    }
}

/// A calm head for a statue, sculpted as one surface: a rounded crown, a narrower jaw and soft chin, a small nose,
/// shallow eye hollows and the faint line of a mouth; the closed eyes' lashes, the brows and the lips drawn as thin
/// carved lines into `lines` (stone a shade darker). Centred on `c`, looking along `face`, `s` its size.
fn sculpted_head(m: &mut MeshData, lines: &mut MeshData, c: Vec3, side: Vec3, face: Vec3, s: f32) {
    let rad = Vec3::new(0.088, 0.1, 0.12) * s;
    let g = |x: f32, z: f32, w: f32, h: f32| (-((x * x) / w + (z * z) / h)).exp();
    let (eye_x, eye_z) = (0.4f32, -0.08f32);
    // a point on the head for a direction (x along side, y to the front, z up), in the head's own frame
    let surf = |d: Vec3| -> Vec3 {
        let front = d.y.max(0.0);
        let low = smooth(0.0, 1.0, -d.z);
        let mut p = d;
        p.x *= 1.0 - 0.3 * low;
        p.y *= 1.0 - 0.08 * low - 0.1 * front.powi(4);
        p.y += 0.1 * low * front * front;
        if d.y < 0.0 && d.z > -0.2 {
            p.y *= 1.06;
        }
        let mut out = 0.0;
        // the nose: a narrow bridge from between the eyes down to a small rounded tip
        let bridge = smooth(0.15, -0.05, d.z) * smooth(-0.42, -0.3, d.z);
        out += 0.06 * (-(d.x * d.x) / 0.004).exp() * bridge * front.powi(3);
        out += 0.12 * g(d.x, d.z + 0.36, 0.006, 0.012) * front.powi(3);
        // the brow: a soft shelf over each eye, the eyes set in under it
        out += 0.045 * (g(d.x - eye_x, d.z - eye_z - 0.2, 0.05, 0.008) + g(d.x + eye_x, d.z - eye_z - 0.2, 0.05, 0.008)) * front;
        out -= 0.06 * (g(d.x - eye_x, d.z - eye_z, 0.03, 0.01) + g(d.x + eye_x, d.z - eye_z, 0.03, 0.01)) * front;
        // the lips: a fuller lower lip, a thin upper, the mouth's line between
        out += 0.03 * g(d.x, d.z + 0.53, 0.012, 0.002) * front;
        out += 0.045 * g(d.x, d.z + 0.64, 0.01, 0.003) * front;
        out -= 0.025 * g(d.x, d.z + 0.58, 0.013, 0.0006) * front;
        // cheeks, round and high
        out += 0.045 * (g(d.x - 0.45, d.z + 0.28, 0.03, 0.03) + g(d.x + 0.45, d.z + 0.28, 0.03, 0.03)) * front;
        p * (1.0 + out)
    };
    let to_world = |p: Vec3| c + side * p.x * rad.x + face * p.y * rad.y + Vec3::Z * p.z * rad.z;
    let (rings, segs) = (30u32, 40u32);
    let base = m.vertices.len() as u32;
    for i in 0..=rings {
        let th = i as f32 / rings as f32 * std::f32::consts::PI;
        for j in 0..=segs {
            let ph = j as f32 / segs as f32 * std::f32::consts::TAU;
            let d = Vec3::new(th.sin() * ph.cos(), th.sin() * ph.sin(), th.cos());
            m.vertices.push(Vertex { pos: to_world(surf(d)).to_array(), normal: (side * d.x + face * d.y + Vec3::Z * d.z).to_array(), uv: [0.5, 0.5] });
        }
    }
    let row = segs + 1;
    let idx0 = m.indices.len();
    for i in 0..rings {
        for j in 0..segs {
            let (a, b) = (base + i * row + j, base + i * row + j + 1);
            let (cc, dd) = (a + row, b + row);
            m.indices.extend([a, cc, dd, a, dd, b]);
        }
    }
    smooth_normals(m, base, idx0);
    // carved lines: a thin ribbon along a curve given as (x, z) on the face, standing just off the surface
    let mut line = |pts: &[(f32, f32)], width: &dyn Fn(f32) -> f32| {
        let on = |x: f32, z: f32| {
            let d = Vec3::new(x, (1.0 - x * x - z * z).max(0.0).sqrt(), z);
            let p = surf(d);
            (to_world(p * 1.02), side * d.x + face * d.y + Vec3::Z * d.z)
        };
        let lb = lines.vertices.len() as u32;
        let n = pts.len();
        for (k, &(x, z)) in pts.iter().enumerate() {
            let t = k as f32 / (n - 1) as f32;
            let (prev, next) = (pts[k.saturating_sub(1)], pts[(k + 1).min(n - 1)]);
            let along = Vec2::new(next.0 - prev.0, next.1 - prev.1).normalize_or(Vec2::X);
            let w = width(t);
            for e in [-1.0f32, 1.0] {
                let (q, nn) = on(x - along.y * w * e, z + along.x * w * e);
                lines.vertices.push(Vertex { pos: q.to_array(), normal: nn.normalize().to_array(), uv: [0.5, 0.5] });
            }
        }
        for k in 0..n as u32 - 1 {
            let (a, b) = (lb + k * 2, lb + k * 2 + 1);
            lines.indices.extend([a, b, b + 2, a, b + 2, a + 2, a, b + 2, b, a, a + 2, b + 2]);
        }
    };
    for e in [-1.0f32, 1.0] {
        // closed eyes: a long lash line curving down, heavier at its outer end
        let lash: Vec<(f32, f32)> = (0..=12).map(|k| { let t = k as f32 / 12.0; let x = 0.18 + t * 0.34; (e * x, eye_z - 0.02 - 0.07 * (1.0 - ((t - 0.5) * 2.0).powi(2))) }).collect();
        line(&lash, &|t| 0.012 + 0.02 * t * t);
        // the brow: a fine soft arc above
        let brow: Vec<(f32, f32)> = (0..=10).map(|k| { let t = k as f32 / 10.0; (e * (0.16 + t * 0.36), eye_z + 0.2 + 0.05 * (1.0 - ((t - 0.4) * 2.0).powi(2))) }).collect();
        line(&brow, &|t| 0.012 * (1.0 - (t - 0.4).abs()));
    }
    // a small calm mouth, the faintest smile
    let mouth: Vec<(f32, f32)> = (0..=8).map(|k| { let t = k as f32 / 8.0; let x = (t - 0.5) * 0.2; (x, -0.58 + 0.03 * (x / 0.1).powi(2)) }).collect();
    line(&mouth, &|t| 0.011 * (1.0 - (t - 0.5).abs() * 1.4));
}

/// Normals for the faces from `idx0` on, from the finished surface, over the vertices from `base`.
fn smooth_normals(m: &mut MeshData, base: u32, idx0: usize) {
    let mut nrm = vec![Vec3::ZERO; m.vertices.len() - base as usize];
    for t in m.indices[idx0..].chunks(3) {
        let (a, b, c) = (Vec3::from(m.vertices[t[0] as usize].pos), Vec3::from(m.vertices[t[1] as usize].pos), Vec3::from(m.vertices[t[2] as usize].pos));
        let f = (b - a).cross(c - a);
        for &i in t {
            nrm[(i - base) as usize] += f;
        }
    }
    for (i, n) in nrm.iter().enumerate() {
        let v = &mut m.vertices[base as usize + i];
        let old = Vec3::from(v.normal);
        let nn = n.normalize_or(old);
        v.normal = (if nn.dot(old) < 0.0 { -nn } else { nn }).to_array();
    }
}

/// A flat point hanging under a banner: from its foot (`top`, its half-width `half`) down `down` to a tip, `thick`
/// half its thickness.
fn point_end(m: &mut MeshData, top: Vec3, half: Vec3, down: Vec3, thick: Vec3) {
    let pts = [top - half, top + half, top + down];
    for e in [-1.0f32, 1.0] {
        let n = thick.normalize() * e;
        let base = m.vertices.len() as u32;
        for p in pts {
            m.vertices.push(Vertex { pos: (p + thick * e).to_array(), normal: n.to_array(), uv: [0.5, 0.5] });
        }
        if (pts[1] - pts[0]).cross(pts[2] - pts[0]).dot(n) > 0.0 { m.indices.extend([base, base + 1, base + 2]) } else { m.indices.extend([base, base + 2, base + 1]) }
    }
    for (a, b) in [(0usize, 2usize), (1, 2)] {
        let out = (pts[a] + pts[b] - pts[1 - a.min(1)] * 2.0).normalize_or(Vec3::Z);
        let base = m.vertices.len() as u32;
        for q in [pts[a] - thick, pts[a] + thick, pts[b] + thick, pts[b] - thick] {
            m.vertices.push(Vertex { pos: q.to_array(), normal: out.to_array(), uv: [0.5, 0.5] });
        }
        m.indices.extend([base, base + 1, base + 2, base, base + 2, base + 3, base, base + 2, base + 1, base, base + 3, base + 2]);
    }
}

/// A four-pointed star, flat on a wall (`n` out of it), `r` from its middle to a point.
fn star4(m: &mut MeshData, c: Vec3, u: Vec3, v: Vec3, n: Vec3, r: f32) {
    let base = m.vertices.len() as u32;
    m.vertices.push(Vertex { pos: c.to_array(), normal: n.to_array(), uv: [0.5, 0.5] });
    for k in 0..8 {
        let a = k as f32 / 8.0 * std::f32::consts::TAU;
        let rr = if k % 2 == 0 { r } else { r * 0.28 };
        m.vertices.push(Vertex { pos: (c + (u * a.cos() + v * a.sin()) * rr).to_array(), normal: n.to_array(), uv: [0.5, 0.5] });
    }
    for k in 0..8u32 {
        let (a, b) = (base + 1 + k, base + 1 + (k + 1) % 8);
        if u.cross(v).dot(n) > 0.0 { m.indices.extend([base, a, b]) } else { m.indices.extend([base, b, a]) }
    }
}

/// A robed figure on a plinth, `h` tall, facing `face`: a long robe falling in folds, a sash, a veil over the hair
/// falling down the back, a calm face (brow, nose, chin), wide sleeves, both hands holding an open book before it, and a
/// ring of light behind its head (into `halo`, drawn in gilt).
#[allow(clippy::too_many_arguments)]
pub fn statue(m: &mut MeshData, halo: &mut MeshData, lines: &mut MeshData, at: Vec3, face: Vec3, h: f32, add_box: &dyn Fn(&mut MeshData, Vec3, Vec3, Vec3, Vec3), ball: &dyn Fn(f32) -> MeshData) {
    let s = h / 2.0;
    let side = face.cross(Vec3::Z);
    // the plinth: a stepped block
    add_box(m, at + Vec3::Z * 0.22 * s, face * 0.42 * s, side * 0.42 * s, Vec3::Z * 0.22 * s);
    add_box(m, at + Vec3::Z * 0.5 * s, face * 0.36 * s, side * 0.36 * s, Vec3::Z * 0.06 * s);
    let foot = at + Vec3::Z * 0.56 * s;
    // the robe, hem to shoulders, in folds
    let robe = [(0.34, 0.0), (0.33, 0.05), (0.28, 0.35), (0.22, 0.6), (0.2, 0.66), (0.22, 0.78), (0.24, 0.9), (0.23, 1.0), (0.16, 1.07), (0.07, 1.1)];
    lathe_folds(m, foot, &robe, s, 11.0, 0.3, 3);
    // the sash at the waist
    lathe(m, foot + Vec3::Z * 0.61 * s, &[(0.215, 0.0), (0.225, 0.03), (0.225, 0.07), (0.215, 0.1)], s);
    let shoulder_z = foot + Vec3::Z * 1.02 * s;
    blob(m, ball, shoulder_z, side, face, Vec3::new(0.23, 0.13, 0.07) * s);
    // the neck and head: an oval, a little forward and tilted down, with brow, nose and chin
    lathe(m, foot + Vec3::Z * 1.06 * s, &[(0.065, 0.0), (0.06, 0.1)], s);
    let head = foot + Vec3::Z * 1.25 * s + face * 0.02 * s;
    sculpted_head(m, lines, head, side, face, s);
    // hair under the veil: a fringe parted in the middle, swept out to each temple, and a lock down each cheek
    for e in [-1.0f32, 1.0] {
        blob(m, ball, head + side * e * 0.04 * s + face * 0.074 * s + Vec3::Z * 0.062 * s, side, face, Vec3::new(0.052, 0.024, 0.03) * s);
    }
    for e in [-1.0f32, 1.0] {
        blob(m, ball, head + side * e * 0.078 * s + face * 0.035 * s - Vec3::Z * 0.06 * s, side, face, Vec3::new(0.018, 0.026, 0.09) * s);
    }
    // the veil: over the crown of the head, framing the face, down the back to the waist
    blob(m, ball, head - face * 0.035 * s + Vec3::Z * 0.025 * s, side, face, Vec3::new(0.112, 0.11, 0.14) * s);
    for e in [-1.0f32, 1.0] {
        // the veil's edges falling past the cheeks to the shoulders
        blob(m, ball, head + side * e * 0.085 * s - face * 0.03 * s - Vec3::Z * 0.12 * s, side, face, Vec3::new(0.035, 0.07, 0.17) * s);
    }
    lathe_folds(m, foot + Vec3::Z * 0.62 * s - face * 0.08 * s, &[(0.2, 0.0), (0.19, 0.2), (0.17, 0.42), (0.13, 0.55)], s, 6.0, 0.1, 5);
    // the arms in wide sleeves, the hands holding an open book before the breast
    let book = foot + Vec3::Z * 0.86 * s + face * 0.27 * s;
    for e in [-1.0f32, 1.0] {
        let sh = foot + Vec3::Z * 1.0 * s + side * e * 0.24 * s;
        let elbow = foot + Vec3::Z * 0.76 * s + side * e * 0.235 * s + face * 0.05 * s;
        let wrist = book + side * e * 0.15 * s - face * 0.03 * s - Vec3::Z * 0.02 * s;
        // a wide sleeve, opening out like a bell at the wrist, the rest of it hanging in a long fold below the forearm
        let sleeve = Trunk { points: vec![[sh.x, sh.y, sh.z, 0.055 * s], [elbow.x, elbow.y, elbow.z, 0.07 * s], [wrist.x, wrist.y, wrist.z, 0.11 * s]], bark: [0.0; 3], flare: 0.0, smooth: true, flat: 0.0, flat_axis: None };
        build_trunk(&sleeve, m, 900 + e as i64);
        let hang = (elbow * 0.4 + wrist * 0.6) - Vec3::Z * 0.3 * s;
        interiors::lathe_flat(m, hang, &[(0.0, 0.0), (0.035, 0.03), (0.07, 0.12), (0.085, 0.22), (0.08, 0.28), (0.05, 0.31), (0.0, 0.32)].map(|(r, z)| (r * s, z * s)), side, 0.4);
        // the hand: a slim palm under the book's edge
        blob(m, ball, wrist + face * 0.05 * s + side * -e * 0.02 * s, side, face, Vec3::new(0.028, 0.045, 0.02) * s);
    }
    // the book, open: two leaves at a slight angle, a cover under them
    let tilt = (face * 0.6 + Vec3::Z * 0.8).normalize();
    let along_page = tilt.cross(side).normalize();
    add_box(m, book + Vec3::Z * 0.0, side * 0.16 * s, along_page * 0.11 * s, tilt * 0.01 * s);
    for e in [-1.0f32, 1.0] {
        let leaf = (side * e * 0.97 + tilt * 0.24).normalize();
        add_box(halo, book + tilt * 0.022 * s + side * e * 0.075 * s, leaf * 0.072 * s, along_page * 0.1 * s, leaf.cross(along_page).normalize() * 0.008 * s);
    }
    // fingers curled round the cover's outer edges, a thumb laid on each page
    for e in [-1.0f32, 1.0] {
        for f in 0..4 {
            let fp = book + side * e * 0.165 * s + along_page * (f as f32 - 1.5) * 0.024 * s + tilt * 0.004 * s;
            blob(m, ball, fp, along_page.cross(Vec3::Z).normalize_or(side), along_page, Vec3::new(0.011, 0.01, 0.016) * s);
        }
        blob(m, ball, book + side * e * 0.125 * s + tilt * 0.028 * s - along_page * 0.02 * s, side, along_page, Vec3::new(0.03, 0.011, 0.009) * s);
    }
    // the ring of light behind the head, and a thin outer ring
    ring_band(halo, head - face * 0.17 * s + Vec3::Z * 0.02 * s, side, Vec3::Z, -face, 0.2 * s, 0.235 * s, 0.0, std::f32::consts::TAU, 0.02 * s);
    ring_band(halo, head - face * 0.17 * s + Vec3::Z * 0.02 * s, side, Vec3::Z, -face, 0.26 * s, 0.27 * s, 0.0, std::f32::consts::TAU, 0.015 * s);
}

pub fn build_dress(d: &Dress, parts: &mut DressParts, add_box: &dyn Fn(&mut MeshData, Vec3, Vec3, Vec3, Vec3), ball: &dyn Fn(f32) -> MeshData) {
    let r = |k: u64| hash(d.seed as i64, k as i64, 9001);
    // the statues' carved lines (closed eyes, brows, lips): the same stone a shade darker
    let mut carved = MeshData::default();
    let lo = Vec3::from(d.min);
    let hi = Vec3::from(d.max);
    let c = (lo + hi) * 0.5;
    let fz = lo.z;
    let hgt = hi.z - lo.z;
    let fwd = Vec3::new(d.toward[0], d.toward[1], 0.0).normalize_or(Vec3::Y);
    let side = fwd.cross(Vec3::Z);
    let len = (hi - lo).abs().dot(fwd.abs());
    let wid = (hi - lo).abs().dot(side.abs());
    let (hl, hw) = (len * 0.5, wid * 0.5);
    let at = |f: f32, s: f32, z: f32| Vec3::new(c.x, c.y, fz + z) + fwd * f + side * s;
    // the floor: squares in two tones inside a dark border
    let tile = 1.5f32;
    let (nf, ns) = (((len - 2.0) / tile).floor() as i32, ((wid - 2.0) / tile).floor() as i32);
    for i in 0..nf {
        for j in 0..ns {
            let f = -((nf as f32) * tile) * 0.5 + (i as f32 + 0.5) * tile;
            let s = -((ns as f32) * tile) * 0.5 + (j as f32 + 0.5) * tile;
            let m = if (i + j) % 2 == 0 { &mut parts.light_tiles } else { &mut parts.dark_tiles };
            quad(m, at(f, s, 0.03), fwd * (tile * 0.5 - 0.02), side * (tile * 0.5 - 0.02), Vec3::Z, 1.5);
        }
    }
    quad(&mut parts.dark_tiles, at(0.0, 0.0, 0.015), fwd * hl, side * hw, Vec3::Z, 1.5);
    // the carpet from the door to the dais
    let dais_d = 6.0f32.min(len * 0.25);
    let carpet_len = len - dais_d - 1.0;
    quad(&mut parts.carpet_edge, at(-hl + carpet_len * 0.5, 0.0, 0.05), fwd * carpet_len * 0.5, side * 1.45, Vec3::Z, 1.0);
    quad(&mut parts.carpet, at(-hl + carpet_len * 0.5, 0.0, 0.065), fwd * carpet_len * 0.5, side * 1.2, Vec3::Z, 1.0);
    // trim along the foot and top of every wall (the door's gap left at the near end)
    for (wf, ws, along, half) in [(0.0, hw, fwd, hl), (0.0, -hw, fwd, hl), (hl, 0.0, side, hw), (-hl, 0.0, side, hw)] {
        let inward = -(fwd * wf.signum() + side * ws.signum()).normalize_or(Vec3::Z);
        let base = at(wf, ws, 0.0);
        let near_end = wf < 0.0;
        for seg in if near_end { vec![(-half, -3.2), (3.2, half)] } else { vec![(-half, half)] } {
            let (a, b) = seg;
            let mid = base + along * (a + b) * 0.5;
            add_box(&mut parts.stone, mid + inward * 0.18 + Vec3::Z * 0.35, along * (b - a) * 0.5, inward * 0.18, Vec3::Z * 0.35);
            add_box(&mut parts.metal, mid + inward * 0.2 + Vec3::Z * 0.74, along * (b - a) * 0.5, inward * 0.21, Vec3::Z * 0.04);
        }
        let top = base + Vec3::Z * hgt;
        add_box(&mut parts.stone, top + inward * 0.25 - Vec3::Z * 0.3, along * half, inward * 0.25, Vec3::Z * 0.3);
        add_box(&mut parts.stone, top + inward * 0.45 - Vec3::Z * 0.75, along * half, inward * 0.45, Vec3::Z * 0.15);
        add_box(&mut parts.metal, top + inward * 0.12 - Vec3::Z * 1.0, along * half, inward * 0.13, Vec3::Z * 0.06);
    }
    // corner pilasters (hiding the corners' seams) and pilasters down the long walls with niches between
    let bays = ((len - 2.0) / 4.5).round().max(2.0) as i32;
    let bay = (len - 2.0) / bays as f32;
    let mut niche_k = 0u64;
    for e in [-1.0f32, 1.0] {
        for k in 0..=bays {
            let f = -hl + 1.0 + k as f32 * bay;
            let p = at(f, e * hw, 0.0) - side * e * 0.22;
            add_box(&mut parts.stone, p + Vec3::Z * hgt * 0.5, fwd * 0.48, side * 0.22, Vec3::Z * hgt * 0.5);
            add_box(&mut parts.stone, p + Vec3::Z * 0.4 - side * e * 0.08, fwd * 0.62, side * 0.3, Vec3::Z * 0.4);
            add_box(&mut parts.metal, p + Vec3::Z * (hgt - 1.45) - side * e * 0.1, fwd * 0.62, side * 0.32, Vec3::Z * 0.18);
            // a beam across the roof from this pilaster to its twin
            if e > 0.0 {
                add_box(&mut parts.stone, at(f, 0.0, hgt - 0.45), fwd * 0.35, side * hw, Vec3::Z * 0.45);
            }
            if k == bays {
                continue;
            }
            // high on the wall: a painted panel in a gilt frame (a band of colour with a pale disc)
            {
                let wall = at(f + bay * 0.5, e * hw, 0.0);
                let inward = -side * e;
                let pz = hgt * 0.62;
                add_box(&mut parts.metal, wall + inward * 0.05 + Vec3::Z * pz, fwd * (bay * 0.32 + 0.1), inward * 0.05, Vec3::Z * 1.15);
                let mut panel = MeshData::default();
                add_box(&mut panel, wall + inward * 0.08 + Vec3::Z * pz, fwd * bay * 0.32, inward * 0.04, Vec3::Z * 1.05);
                parts.cloth.push((panel, if d.style == "hall" { [0.18, 0.3, 0.45] } else { [0.16, 0.32, 0.42] }));
                roundel(&mut parts.metal, wall + inward * 0.12 + Vec3::Z * pz, fwd, inward, 0.5, add_box);
            }
            // the niche: a dark recess in a frame, a statue or an urn in it, a cool lamp over it
            let f2 = f + bay * 0.5;
            let wall = at(f2, e * hw, 0.0);
            let inward = -side * e;
            let (nw, nh, nz) = (bay * 0.24, 1.9, 1.2);
            add_box(&mut parts.shadow, wall + inward * 0.02 + Vec3::Z * (nz + nh), fwd * nw, inward * 0.03, Vec3::Z * nh);
            for g in [-1.0f32, 1.0] {
                add_box(&mut parts.stone, wall + inward * 0.12 + fwd * g * (nw + 0.12) + Vec3::Z * (nz + nh), fwd * 0.14, inward * 0.12, Vec3::Z * (nh + 0.1));
            }
            add_box(&mut parts.metal, wall + inward * 0.14 + Vec3::Z * (nz + nh * 2.0 + 0.2), fwd * (nw + 0.3), inward * 0.14, Vec3::Z * 0.12);
            add_box(&mut parts.stone, wall + inward * 0.3 + Vec3::Z * (nz - 0.1), fwd * (nw + 0.3), inward * 0.32, Vec3::Z * 0.1);
            if niche_k.is_multiple_of(2) {
                let mut halo = MeshData::default();
                statue(&mut parts.statues, &mut halo, &mut carved, wall + inward * 0.45 + Vec3::Z * nz, inward, 3.2, add_box, ball);
                parts.metal.vertices.extend(halo.vertices.iter().copied());
                let off = parts.metal.vertices.len() as u32 - halo.vertices.len() as u32;
                parts.metal.indices.extend(halo.indices.iter().map(|i| i + off));
            } else {
                lathe(&mut parts.stone, wall + inward * 0.45 + Vec3::Z * nz, &[(0.12, 0.0), (0.18, 0.05), (0.3, 0.35), (0.32, 0.5), (0.22, 0.75), (0.14, 0.85), (0.17, 0.92), (0.17, 0.95)], 1.6);
            }
            parts.glows.push((wall + inward * 1.1 + Vec3::Z * (nz + nh * 1.7), [0.5, 0.7, 1.0], 3.2, 5.5));
            niche_k += 1;
        }
    }
    // two rows of columns, if it's wide
    if wid > 15.0 {
        let n = ((len - dais_d - 4.0) / 6.0).floor() as i32;
        for k in 0..n {
            let f = -hl + 4.0 + k as f32 * 6.0;
            for e in [-1.0f32, 1.0] {
                let p = at(f, e * hw * 0.48, 0.0);
                add_box(&mut parts.stone, p + Vec3::Z * 0.3, fwd * 0.85, side * 0.85, Vec3::Z * 0.3);
                lathe(&mut parts.stone, p + Vec3::Z * 0.6, &[(0.72, 0.0), (0.75, 0.15), (0.62, 0.3), (0.58, 0.5), (0.52, hgt - 2.6), (0.6, hgt - 2.2), (0.78, hgt - 1.9), (0.8, hgt - 1.7)], 1.0);
                add_box(&mut parts.metal, p + Vec3::Z * (hgt - 1.2), fwd * 0.9, side * 0.9, Vec3::Z * 0.12);
                add_box(&mut parts.stone, p + Vec3::Z * (hgt - 0.6), fwd * 0.8, side * 0.8, Vec3::Z * 0.48);
            }
        }
    }
    // hanging lamps down the middle
    let nl = ((len - dais_d) / 7.0).floor().max(1.0) as i32;
    for k in 0..nl {
        let f = -hl + 3.5 + k as f32 * 7.0;
        let bowl = at(f, 0.0, hgt - 4.2);
        add_box(&mut parts.metal, (bowl + at(f, 0.0, hgt)) * 0.5, fwd * 0.03, side * 0.03, Vec3::Z * 2.1);
        lathe(&mut parts.metal, bowl - Vec3::Z * 0.35, &[(0.05, 0.0), (0.3, 0.12), (0.5, 0.3), (0.55, 0.36)], 1.0);
        parts.flames.push((bowl + Vec3::Z * 0.05, [1.0, 0.62, 0.3], 1.0));
    }
    // the dais at the far end: steps, the altar, the great statue, banners, braziers
    for k in 0..3 {
        let depth = dais_d - k as f32 * 0.9;
        add_box(&mut parts.stone, at(hl - depth * 0.5, 0.0, 0.2 + k as f32 * 0.4), fwd * depth * 0.5, side * (hw - 1.4 - k as f32 * 0.6), Vec3::Z * 0.2);
        add_box(&mut parts.metal, at(hl - depth, 0.0, 0.38 + k as f32 * 0.4), fwd * 0.04, side * (hw - 1.4 - k as f32 * 0.6), Vec3::Z * 0.03);
    }
    let top = 1.2;
    add_box(&mut parts.stone, at(hl - dais_d * 0.62, 0.0, top + 0.55), fwd * 0.8, side * 1.6, Vec3::Z * 0.55);
    add_box(&mut parts.metal, at(hl - dais_d * 0.62, 0.0, top + 1.13), fwd * 0.9, side * 1.7, Vec3::Z * 0.05);
    add_box(&mut parts.carpet, at(hl - dais_d * 0.62, 0.0, top + 0.6), fwd * 0.82, side * 0.5, Vec3::Z * 0.56);
    let mut halo = MeshData::default();
    let sh = (hgt - top - 1.6).min(7.0);
    statue(&mut parts.statues, &mut halo, &mut carved, at(hl - 1.4, 0.0, top), -fwd, sh, add_box, ball);
    parts.cloth.push((std::mem::take(&mut carved), [0.44, 0.39, 0.36]));
    // a soft light from high on one side, so the great figure's folds and face shade
    let key = at(hl - 6.5, 4.8, top + sh * 1.35);
    parts.keys.push((key, (at(hl - 1.4, 0.0, top + sh * 0.85) - key).normalize(), [1.0, 0.88, 0.7], 40.0, sh * 4.0));
    parts.metal.vertices.extend(halo.vertices.iter().copied());
    let off = parts.metal.vertices.len() as u32 - halo.vertices.len() as u32;
    parts.metal.indices.extend(halo.indices.iter().map(|i| i + off));
    parts.glows.push((at(hl - 3.5, 0.0, hgt - 2.0), [1.0, 0.85, 0.6], 26.0, 16.0));
    // an arch framing the statue on the end wall, its inside painted deep blue with gold stars
    let (aw, ah) = (2.6f32, (hgt - 3.0).min(10.0));
    let mut apse = MeshData::default();
    add_box(&mut apse, at(hl - 0.08, 0.0, top + ah * 0.5), fwd * 0.04, side * aw, Vec3::Z * ah * 0.5);
    parts.cloth.push((apse, [0.1, 0.14, 0.32]));
    for e in [-1.0f32, 1.0] {
        add_box(&mut parts.stone, at(hl - 0.3, e * (aw + 0.3), top + ah * 0.4), fwd * 0.3, side * 0.3, Vec3::Z * ah * 0.4);
    }
    ring_band(&mut parts.metal, at(hl - 0.3, 0.0, top + ah * 0.8), side, Vec3::Z, -fwd, aw + 0.05, aw + 0.55, 0.0, std::f32::consts::PI, 0.6);
    ring_band(&mut parts.stone, at(hl - 0.36, 0.0, top + ah * 0.8), side, Vec3::Z, -fwd, aw + 0.55, aw + 0.75, 0.0, std::f32::consts::PI, 0.5);
    for k in 0..26 {
        // gold stars of every size, a few large ones and many small, kept off the figure
        let (u, z) = ((r(500 + k) - 0.5) * aw * 1.8, top + 1.0 + r(520 + k) * (ah - 1.5));
        if u.abs() < 0.9 && z < top + sh * 1.05 {
            continue;
        }
        let size = 0.05 + r(540 + k).powi(3) * 0.2;
        star4(&mut parts.metal, at(hl - 0.15, u, z), side, Vec3::Z, -fwd, size);
    }
    let cloth = if d.style == "hall" { [0.2, 0.32, 0.6] } else { [0.62, 0.12, 0.14] };
    for e in [-1.0f32, 1.0] {
        // banners on the end wall, each side of the statue: a rod, a long cloth, a pale roundel on it
        for q in 0..2 {
            let s = e * (hw * 0.35 + q as f32 * hw * 0.25);
            let rod = at(hl - 0.25, s, hgt - 1.6);
            add_box(&mut parts.metal, rod, fwd * 0.05, side * 0.75, Vec3::Z * 0.05);
            let mut ban = MeshData::default();
            let bl = (hgt - 3.0).min(6.0);
            add_box(&mut ban, rod - Vec3::Z * bl * 0.5 - fwd * 0.03, fwd * 0.02, side * 0.62, Vec3::Z * bl * 0.5);
            // a pointed foot, the way a banner's end is cut
            point_end(&mut ban, rod - Vec3::Z * bl - fwd * 0.03, side * 0.62, Vec3::Z * -0.5, fwd * 0.02);
            parts.cloth.push((ban, cloth));
            roundel(&mut parts.metal, rod - Vec3::Z * bl * 0.32 - fwd * 0.06, side, -fwd, 0.36, add_box);
        }
        // a tall brazier each side of the altar
        let bp = at(hl - dais_d - 0.8, e * 3.2, 0.0);
        lathe(&mut parts.metal, bp, &[(0.35, 0.0), (0.12, 0.15), (0.08, 0.3), (0.07, 1.4), (0.2, 1.5), (0.45, 1.7), (0.5, 1.78)], 1.0);
        parts.flames.push((bp + Vec3::Z * 1.9, [1.0, 0.58, 0.26], 2.4));
    }
    let _ = r(0);
}

/// A gilt ring with a boss in the middle, flat on a wall (`along` and up span it, `out` faces away from the wall).
fn roundel(m: &mut MeshData, c: Vec3, along: Vec3, out: Vec3, rad: f32, add_box: &dyn Fn(&mut MeshData, Vec3, Vec3, Vec3, Vec3)) {
    ring_band(m, c, along, Vec3::Z, out, rad * 0.86, rad * 1.1, 0.0, std::f32::consts::TAU, 0.05);
    ring_band(m, c + out * 0.01, along, Vec3::Z, out, 0.0, rad * 0.3, 0.0, std::f32::consts::TAU, 0.07);
    for k in 0..8 {
        let a = k as f32 / 8.0 * std::f32::consts::TAU;
        let p = c + (along * a.cos() + Vec3::Z * a.sin()) * rad * 0.62;
        add_box(m, p, (along * a.cos() + Vec3::Z * a.sin()) * rad * 0.2, out * 0.025, (along * -a.sin() + Vec3::Z * a.cos()) * rad * 0.04);
    }
}

/// Polished stone with soft veins.
pub fn marble(n: usize, base: [f32; 3], vein: [f32; 3], k: u64) -> Vec<u8> {
    let mut out = vec![0u8; n * n * 4];
    for j in 0..n {
        for i in 0..n {
            let (u, v) = (i as f32 / n as f32, j as f32 / n as f32);
            let w = fbm(u, v, 3, k, 5);
            let vv = (((u + v) * 6.0 + w * 9.0) * std::f32::consts::PI).sin().abs();
            let line = 1.0 - smooth(0.0, 0.08, vv);
            let cloud = 0.9 + fbm(u, v, 5, k + 3, 3) * 0.18;
            let p = (j * n + i) * 4;
            for ch in 0..3 {
                out[p + ch] = srgb((base[ch] * cloud) * (1.0 - line * 0.5) + vein[ch] * line * 0.5);
            }
            out[p + 3] = 255;
        }
    }
    out
}

// ---------------------------------------------------------------- trunks and roots

/// A great root or trunk drawn as wood over its rock: a tube through `points` (x, y, z, radius), bark furrowed along
/// it, swelling and twisting a little; `bark` its colour.
#[derive(Deserialize, Clone)]
pub struct Trunk {
    pub points: Vec<[f32; 4]>,
    #[serde(default = "bark_default")]
    pub bark: [f32; 3],
    /// Buttresses swelling out round its last point (a trunk's foot): how far, as a share of its radius.
    #[serde(default)]
    pub flare: f32,
    /// Smooth, not barked: bone, horn, polished stone (drawn in its colour with no furrows).
    #[serde(default)]
    pub smooth: bool,
    /// Flattened across `flat_axis` by this share (0 round, 0.6 a blade like a rib or a horn's ridge).
    #[serde(default)]
    pub flat: f32,
    #[serde(default)]
    pub flat_axis: Option<[f32; 3]>,
}

fn bark_default() -> [f32; 3] {
    [0.5, 0.38, 0.27]
}

/// Builds a trunk's tube: rings along a smooth curve through its points, picture coordinates in metres / 2.
pub fn build_trunk(t: &Trunk, m: &mut MeshData, seed: i64) {
    let pts: Vec<(Vec3, f32)> = t.points.iter().map(|p| (Vec3::new(p[0], p[1], p[2]), p[3])).collect();
    if pts.len() < 2 {
        return;
    }
    // a Catmull-Rom curve through the points, sampled about every half radius
    let at = |i: usize, u: f32| -> (Vec3, f32) {
        let g = |k: isize| pts[(k.max(0) as usize).min(pts.len() - 1)];
        let (p0, p1, p2, p3) = (g(i as isize - 1), g(i as isize), g(i as isize + 1), g(i as isize + 2));
        let (u2, u3) = (u * u, u * u * u);
        let pos = (p1.0 * 2.0 + (p2.0 - p0.0) * u + (p0.0 * 2.0 - p1.0 * 5.0 + p2.0 * 4.0 - p3.0) * u2 + (p1.0 * 3.0 - p0.0 - p2.0 * 3.0 + p3.0) * u3) * 0.5;
        (pos, p1.1 + (p2.1 - p1.1) * u)
    };
    let mut ring_c: Vec<(Vec3, f32)> = Vec::new();
    for i in 0..pts.len() - 1 {
        let seg = pts[i].0.distance(pts[i + 1].0);
        let n = ((seg / (pts[i].1.min(pts[i + 1].1) * 0.35).max(0.3)).ceil() as usize).max(2);
        for k in 0..n {
            ring_c.push(at(i, k as f32 / n as f32));
        }
    }
    ring_c.push(*pts.last().unwrap());
    let segs = 40usize;
    let base = m.vertices.len() as u32;
    let total: f32 = ring_c.windows(2).map(|w| w[0].0.distance(w[1].0)).sum();
    // one count of bark repeats round the whole tube (a count that changed along it would show as rings)
    let mean_r = ring_c.iter().map(|r| r.1).sum::<f32>() / ring_c.len() as f32;
    // roots (thinner than a trunk) get their plates narrower and drawn out along them
    let rootish = mean_r < 9.0;
    let repeats = (std::f32::consts::TAU * mean_r / if rootish { 10.5 } else { 13.0 }).round().max(1.0);
    let v_len = if rootish { 21.0 } else { 14.0 };
    // smooth bone and horn: their picture as wide as it is long, or its pores and stains draw out into a wood grain
    let (repeats, v_len) = if t.smooth { let k = (std::f32::consts::TAU * mean_r / 7.0).round().max(1.0); (k, std::f32::consts::TAU * mean_r / k) } else { (repeats, v_len) };
    let mut along = 0.0f32;
    let mut prev_side = Vec3::ZERO;
    for (k, &(c, rad)) in ring_c.iter().enumerate() {
        let dir = (ring_c[(k + 1).min(ring_c.len() - 1)].0 - ring_c[k.saturating_sub(1)].0).normalize_or(Vec3::Z);
        let mut side = if prev_side == Vec3::ZERO { dir.any_orthonormal_vector() } else { (prev_side - dir * prev_side.dot(dir)).normalize_or(dir.any_orthonormal_vector()) };
        side = side.normalize();
        prev_side = side;
        let up = dir.cross(side);
        if k > 0 {
            along += ring_c[k].0.distance(ring_c[k - 1].0);
        }
        for j in 0..=segs {
            let a = j as f32 / segs as f32 * std::f32::consts::TAU;
            // furrows and swellings: the bark's ridges run along it, twisting slowly
            let twist = along * 0.03;
            // an old trunk's shape: uneven swellings and hollows, buttresses near its foot
            let u = (a + twist) / std::f32::consts::TAU;
            let lump = 1.0 + 0.1 * (pnoise(u, along / 30.0, 5, seed as u64 + 71) - 0.5) * 2.0 + 0.04 * (pnoise(u, along / 9.0, 11, seed as u64 + 73) - 0.5) * 2.0;
            let foot = if t.flare > 0.0 { (1.0 - (total - along) / (rad * 1.6)).clamp(0.0, 1.0).powf(2.0) } else { 0.0 };
            let lobes = (0..5).map(|q| { let ph = hash(seed, q, 75) * std::f32::consts::TAU; let w = 0.6 + hash(seed, q, 77) * 0.8; ((a * 1.0 - ph).cos().max(0.0)).powf(6.0) * w }).sum::<f32>();
            let d = side * a.cos() + up * a.sin();
            let mut off = d * rad * lump * (1.0 + foot * t.flare * (0.35 + lobes));
            if t.flat > 0.0 {
                let ax = Vec3::from(t.flat_axis.unwrap_or([0.0, 0.0, 1.0]));
                let ax = (ax - dir * ax.dot(dir)).normalize_or_zero();
                off -= ax * off.dot(ax) * t.flat.min(0.95);
            }
            let p = c + off;
            m.vertices.push(Vertex { pos: p.to_array(), normal: d.to_array(), uv: [j as f32 / segs as f32 * repeats, along / v_len] });
        }
    }
    let row = (segs + 1) as u32;
    let idx_start = m.indices.len();
    for k in 0..ring_c.len() as u32 - 1 {
        for j in 0..segs as u32 {
            let (a, b) = (base + k * row + j, base + k * row + j + 1);
            let (c, d) = (a + row, b + row);
            m.indices.extend([a, b, d, a, d, c]);
        }
    }
    // a cap at each end, a little inside the last ring
    for (k, sgn) in [(0usize, -1.0f32), (ring_c.len() - 1, 1.0)] {
        let (c, _) = ring_c[k];
        let ci = m.vertices.len() as u32;
        let dir = (ring_c[(k + 1).min(ring_c.len() - 1)].0 - ring_c[k.saturating_sub(1)].0).normalize_or(Vec3::Z) * sgn;
        m.vertices.push(Vertex { pos: c.to_array(), normal: dir.to_array(), uv: [0.0, 0.0] });
        for j in 0..segs as u32 {
            let (a, b) = (base + k as u32 * row + j, base + k as u32 * row + j + 1);
            m.indices.extend([ci, a, b, ci, b, a]);
        }
    }
    // the normals: from the finished tube, so the furrows shade
    let mut nrm = vec![Vec3::ZERO; m.vertices.len() - base as usize];
    for tri in m.indices[idx_start..].chunks(3) {
        let (a, b, c) = (Vec3::from(m.vertices[tri[0] as usize].pos), Vec3::from(m.vertices[tri[1] as usize].pos), Vec3::from(m.vertices[tri[2] as usize].pos));
        let f = (b - a).cross(c - a);
        for &i in tri {
            nrm[(i - base) as usize] += f;
        }
    }
    for (i, n) in nrm.iter().enumerate() {
        let v = &mut m.vertices[base as usize + i];
        let old = Vec3::from(v.normal);
        let nn = n.normalize_or(old);
        v.normal = (if nn.dot(old) < 0.0 { -nn } else { nn }).to_array();
    }
}

/// Bark as old trees have it: broad uneven plates, longer than wide, split by deep dark cracks that follow the
/// trunk (the picture's second direction), fine fibre along each plate, moss settled in and round the cracks.
/// Returns the colour and its normal map.
/// Value noise that wraps with `cu` cells across and `cv` up (so it can be stretched one way).
fn pnoise2(u: f32, v: f32, cu: i64, cv: i64, k: u64) -> f32 {
    let (gx, gy) = (u * cu as f32, v * cv as f32);
    let (xi, yi) = (gx.floor() as i64, gy.floor() as i64);
    let (fx, fy) = (gx - xi as f32, gy - yi as f32);
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let h = |a: i64, b: i64| hash(a.rem_euclid(cu), b.rem_euclid(cv), k);
    let a = h(xi, yi) + (h(xi + 1, yi) - h(xi, yi)) * sx;
    let b = h(xi, yi + 1) + (h(xi + 1, yi + 1) - h(xi, yi + 1)) * sx;
    a + (b - a) * sy
}

fn fbm2(u: f32, v: f32, cu: i64, cv: i64, k: u64, octaves: u32) -> f32 {
    let (mut t, mut a, mut s) = (0.0, 0.5, 0.0);
    for o in 0..octaves {
        t += pnoise2(u, v, cu << o, cv << o, k + o as u64 * 7) * a;
        s += a;
        a *= 0.5;
    }
    t / s
}

/// Old bark: long plates in an interlaced net, furrows wandering up the trunk and splitting and joining again, each
/// plate cracked across here and there, its own shade, moss down in the furrows.
pub fn bark(n: usize) -> (Vec<u8>, Vec<u8>) {
    let mut out = vec![0u8; n * n * 4];
    let mut height = vec![0.0f32; n * n];
    // plates: a net of tall cells (wrapping, 10 across and 3 up each tile), their edges the furrows, so the furrows
    // wander up the trunk splitting and joining round each plate
    let (cu, cv) = (10i64, 3i64);
    let cell = |gx: i64, gy: i64| -> Vec2 {
        let (a, b) = (gx.rem_euclid(cu), gy.rem_euclid(cv));
        Vec2::new(gx as f32 + 0.15 + hash(a, b, 841) * 0.7, gy as f32 + 0.1 + hash(a, b, 843) * 0.8)
    };
    for j in 0..n {
        for i in 0..n {
            let (u, v) = (i as f32 / n as f32, j as f32 / n as f32);
            // a little wander so the plates' sides are not straight
            let wu = u + (fbm2(u, v, 4, 2, 845, 3) - 0.5) * 0.05;
            let wv = v + (fbm2(u, v, 3, 3, 847, 2) - 0.5) * 0.08;
            let p = Vec2::new(wu * cu as f32, wv * cv as f32);
            let (xi, yi) = (p.x.floor() as i64, p.y.floor() as i64);
            let (mut d1, mut d2, mut id_c) = (9.0f32, 9.0f32, (0i64, 0i64));
            for dy in -3..=3 {
                for dx in -1..=1 {
                    let q = cell(xi + dx, yi + dy);
                    // measured squashed up and down, so the cells come out tall
                    let dd = Vec2::new(p.x - q.x, (p.y - q.y) * 0.32).length();
                    if dd < d1 {
                        d2 = d1;
                        d1 = dd;
                        id_c = ((xi + dx).rem_euclid(cu), (yi + dy).rem_euclid(cv));
                    } else if dd < d2 {
                        d2 = dd;
                    }
                }
            }
            let edge = d2 - d1;
            let id = hash(id_c.0, id_c.1, 849);
            let furrow_w = 0.3 + fbm2(u, v, 6, 3, 831, 2) * 0.16;
            let side = smooth(0.02, furrow_w * 0.6, edge) * (0.75 + 0.25 * smooth(0.0, furrow_w * 1.8, edge));
            let deep = 1.0 - smooth(0.0, furrow_w * 0.7, edge);
            // the plate's face: rounded, roughened, with fine fibres up it
            let fibre = fbm2(u, v, 64, 4, 833, 2);
            let plate = side;
            let h = plate.powf(0.6) * (0.8 + id * 0.3) + (fibre - 0.5) * 0.08 * plate + fbm(u, v, 20, 815, 2) * 0.06;
            height[j * n + i] = h;
            let tone = (0.8 + id * 0.3) * (0.88 + fbm(u, v, 5, 817, 3) * 0.24);
            let k = tone * (0.32 + 0.68 * plate.powf(0.8)) * (0.94 + (fibre - 0.5) * 0.25);
            let base = [0.4 * k, 0.32 * k, 0.25 * k];
            let patch = smooth(0.5, 0.72, fbm(u, v, 3, 819, 3));
            let moss = patch * deep * 0.85 + patch * 0.05;
            let mc = [0.2 * tone, 0.34 * tone, 0.14 * tone];
            let p = (j * n + i) * 4;
            out[p] = srgb(base[0] + (mc[0] - base[0]) * moss);
            out[p + 1] = srgb(base[1] + (mc[1] - base[1]) * moss);
            out[p + 2] = srgb(base[2] + (mc[2] - base[2]) * moss);
            out[p + 3] = 255;
        }
    }
    (out, normals_from(&height, n, n as f32 / 26.0))
}

// ---------------------------------------------------------------- ground cover

/// Plants and stones over the floor round `center` out to `radius`: "ferns", "grass", "moss", "glowferns",
/// "pebbles", or several joined with commas.
#[derive(Deserialize, Clone)]
pub struct Cover {
    pub center: [f32; 3],
    pub radius: f32,
    pub kind: String,
    /// About how many plants a square metre.
    #[serde(default = "one")]
    pub density: f32,
}

fn one() -> f32 {
    1.0
}

#[derive(Default)]
pub struct CoverParts {
    pub leaves: Vec<(MeshData, [f32; 3])>,
    pub glowing: Vec<(MeshData, [f32; 3])>,
    pub stones: MeshData,
}

/// A flower's head: five petals round a small heart, tipped up and out a little (petals into `petals`, the heart into
/// `heart`).
fn bloom_head(petals: &mut MeshData, heart: &mut MeshData, at: Vec3, size: f32, out: Vec3, turn: f32, add_box: &dyn Fn(&mut MeshData, Vec3, Vec3, Vec3, Vec3)) {
    let face = (out * 0.6 + Vec3::Z * 0.8).normalize();
    let a0 = face.any_orthonormal_vector();
    let b0 = face.cross(a0);
    for p in 0..5 {
        let a = p as f32 / 5.0 * std::f32::consts::TAU + turn * 6.0;
        let d = a0 * a.cos() + b0 * a.sin();
        let w = d.cross(face);
        // an oval petal, cupped up a little at its tip, both faces drawn
        let base = petals.vertices.len() as u32;
        let centre = at + d * size * 0.5;
        petals.vertices.push(Vertex { pos: centre.to_array(), normal: face.to_array(), uv: [0.5, 0.5] });
        let segs = 10;
        for k in 0..segs {
            let t = k as f32 / segs as f32 * std::f32::consts::TAU;
            let q = centre + d * t.cos() * size * 0.48 + w * t.sin() * size * 0.24 + face * (t.cos().max(0.0) * size * 0.15);
            petals.vertices.push(Vertex { pos: q.to_array(), normal: face.to_array(), uv: [0.5, 0.5] });
        }
        for k in 0..segs {
            let (i1, i2) = (base + 1 + k, base + 1 + (k + 1) % segs);
            petals.indices.extend([base, i1, i2, base, i2, i1]);
        }
    }
    add_box(heart, at + face * size * 0.04, a0 * size * 0.14, b0 * size * 0.14, face * size * 0.08);
}

/// A fern: fronds arching out from the middle, each a chain of thin leaf boxes narrowing to its tip.
fn fern(m: &mut MeshData, at: Vec3, size: f32, seed: i64, add_box: &dyn Fn(&mut MeshData, Vec3, Vec3, Vec3, Vec3)) {
    let fronds = 6 + (hash(seed, 1, 951) * 4.0) as i64;
    for f in 0..fronds {
        let a = f as f32 / fronds as f32 * std::f32::consts::TAU + hash(seed, f, 953) * 0.5;
        let dir = Vec3::new(a.cos(), a.sin(), 0.0);
        let side = dir.cross(Vec3::Z);
        let l = size * (0.75 + hash(seed, f, 955) * 0.5);
        let steps = 7;
        let mut p = at;
        for k in 0..steps {
            let t = (k as f32 + 0.5) / steps as f32;
            // up and out, then drooping
            let next = at + dir * l * t + Vec3::Z * l * (0.9 * t - 0.75 * t * t);
            let seg = next - p;
            let w = l * 0.13 * (1.0 - t * 0.7);
            add_box(m, (p + next) * 0.5, seg * 0.5, side * w, seg.cross(side).normalize_or(Vec3::Z) * 0.012);
            p = next;
        }
    }
}

/// A tuft of grass: blades leaning out from the middle.
fn tuft(m: &mut MeshData, at: Vec3, size: f32, seed: i64, add_box: &dyn Fn(&mut MeshData, Vec3, Vec3, Vec3, Vec3)) {
    for b in 0..9 {
        let a = hash(seed, b, 961) * std::f32::consts::TAU;
        let lean = 0.15 + hash(seed, b, 963) * 0.35;
        let dir = (Vec3::new(a.cos() * lean, a.sin() * lean, 1.0)).normalize();
        let h = size * (0.6 + hash(seed, b, 965) * 0.6);
        let side = dir.cross(Vec3::Z).normalize_or(Vec3::X);
        add_box(m, at + dir * h * 0.5, dir * h * 0.5, side * 0.025, dir.cross(side) * 0.006);
    }
}

pub fn build_cover(c: &Cover, floor_at: &dyn Fn(f32, f32) -> Option<f32>, parts: &mut CoverParts, add_box: &dyn Fn(&mut MeshData, Vec3, Vec3, Vec3, Vec3), ball: &dyn Fn(f32) -> MeshData, seed: i64) {
    let kinds: Vec<&str> = c.kind.split(',').map(|s| s.trim()).collect();
    let area = std::f32::consts::PI * c.radius * c.radius;
    let n = (area * c.density).min(14000.0) as i64;
    let greens = [[0.32, 0.55, 0.22], [0.4, 0.62, 0.25], [0.26, 0.4, 0.16], [0.48, 0.6, 0.24]];
    let mut ferns = MeshData::default();
    let mut grass = MeshData::default();
    let mut moss = MeshData::default();
    let mut glow = MeshData::default();
    let put_ball = |m: &mut MeshData, at: Vec3, rad: f32, squash: f32| {
        let b = ball(rad);
        let base = m.vertices.len() as u32;
        m.vertices.extend(b.vertices.iter().map(|v| Vertex { pos: (Vec3::from(v.pos) * Vec3::new(1.0, 1.0, squash / 1.6) + at).to_array(), ..*v }));
        m.indices.extend(b.indices.iter().map(|i| i + base));
    };
    for k in 0..n {
        let a = hash(seed, k, 971) * std::f32::consts::TAU;
        let d = hash(seed, k, 973).sqrt() * c.radius;
        let (x, y) = (c.center[0] + a.cos() * d, c.center[1] + a.sin() * d);
        // in drifts and clumps: a smooth chance across the ground, at two sizes
        // (the noise's grid is 1024 cells: one cell to every 31 m, and to every 7 m)
        let drift = pnoise(x / 31.0 / 1024.0, y / 31.0 / 1024.0, 1024, seed as u64 + 977) * 0.65 + pnoise(x / 7.0 / 1024.0, y / 7.0 / 1024.0, 1024, seed as u64 + 978) * 0.35;
        if drift < 0.56 {
            continue;
        }
        let Some(z) = floor_at(x, y) else { continue };
        let at = Vec3::new(x, y, z);
        let kind = kinds[(hash(seed, k, 979) * kinds.len() as f32) as usize % kinds.len()];
        let s = 0.7 + hash(seed, k, 981) * 0.8;
        match kind {
            "ferns" => fern(&mut ferns, at, 1.5 * s, seed * 7919 + k, add_box),
            "glowferns" => fern(&mut glow, at, 1.1 * s, seed * 7919 + k, add_box),
            "grass" => tuft(&mut grass, at, 0.7 * s, seed * 7919 + k, add_box),
            "moss" => {
                for q in 0..6 {
                    put_ball(&mut moss, at + Vec3::new(hash(k, q, 989) - 0.5, hash(k, q, 991) - 0.5, 0.0) * 2.2 * s, (0.8 + hash(k, q, 993) * 0.7) * s, 0.22);
                }
            }
            "pebbles" => {
                for q in 0..3 {
                    put_ball(&mut parts.stones, at + Vec3::new(hash(k, q, 983) - 0.5, hash(k, q, 985) - 0.5, 0.0) * 0.8, 0.1 + hash(k, q, 987) * 0.18, 0.9);
                }
            }
            _ => {}
        }
    }
    for (m, i) in [(ferns, 0usize), (grass, 1), (moss, 2)] {
        if !m.indices.is_empty() {
            parts.leaves.push((m, greens[i]));
        }
    }
    if !glow.indices.is_empty() {
        parts.glowing.push((glow, [0.45, 1.0, 0.8]));
    }
}

// ---------------------------------------------------------------- a stair winding round something

/// A wooden stair winding round a trunk or a shaft: treads on brackets out from the middle, posts and a rope rail at
/// the outer edge, a lantern every so often.
#[derive(Deserialize, Clone)]
pub struct Helix {
    pub center: [f32; 2],
    /// From the middle to the treads' inner edge.
    pub radius: f32,
    pub from_z: f32,
    pub to_z: f32,
    pub turns: f32,
    #[serde(default = "helix_width")]
    pub width: f32,
}

fn helix_width() -> f32 {
    2.6
}

/// The stair's wood, its rope, and its lanterns' places.
pub fn build_helix(h: &Helix, wood: &mut MeshData, rope: &mut MeshData, lamps: &mut Vec<Vec3>, add_box: &dyn Fn(&mut MeshData, Vec3, Vec3, Vec3, Vec3)) {
    let c = Vec3::new(h.center[0], h.center[1], 0.0);
    let total_a = h.turns * std::f32::consts::TAU;
    let rise = h.to_z - h.from_z;
    let mid_r = h.radius + h.width * 0.5;
    let length = (total_a * mid_r).hypot(rise);
    let steps = (rise / 0.28).ceil() as i32;
    let at = |t: f32, rr: f32| -> Vec3 {
        let a = t * total_a;
        c + Vec3::new(a.cos(), a.sin(), 0.0) * rr + Vec3::Z * (h.from_z + rise * t)
    };
    for k in 0..steps {
        let t = (k as f32 + 0.5) / steps as f32;
        let a = t * total_a;
        let out = Vec3::new(a.cos(), a.sin(), 0.0);
        let tang = Vec3::new(-a.sin(), a.cos(), 0.0);
        let tread = (length / steps as f32).max(0.6) * 0.55;
        let p = at(t, mid_r);
        add_box(wood, p, out * h.width * 0.5, tang * tread, Vec3::Z * 0.12);
        // a stringer along the outer edge, under the treads
        add_box(wood, at(t, h.radius + h.width - 0.05) - Vec3::Z * 0.25, out * 0.08, tang * tread * 1.05, Vec3::Z * 0.2);
        // a bracket under every other tread, into the trunk
        if k % 2 == 0 {
            let inner = at(t, h.radius + 0.1) - Vec3::Z * 0.4;
            let outer = at(t, h.radius + h.width * 0.8) - Vec3::Z * 0.06;
            add_box(wood, (inner + outer) * 0.5, (outer - inner) * 0.5, tang * 0.07, (outer - inner).cross(tang).normalize() * 0.07);
        }
        // a post every few treads at the outer edge, the rail from post to post
        if k % 4 == 0 {
            let base = at(t, h.radius + h.width - 0.1);
            add_box(wood, base + Vec3::Z * 0.55, out * 0.09, tang * 0.09, Vec3::Z * 0.6);
            if k + 4 < steps {
                let t2 = (k as f32 + 4.5) / steps as f32;
                let (a0, a1) = (base + Vec3::Z * 1.05, at(t2, h.radius + h.width - 0.1) + Vec3::Z * 1.05);
                let n = 6;
                for q in 0..n {
                    let (u0, u1) = (q as f32 / n as f32, (q + 1) as f32 / n as f32);
                    let sag = |u: f32| Vec3::Z * -0.12 * (u * std::f32::consts::PI).sin();
                    let (p0, p1) = (a0.lerp(a1, u0) + sag(u0), a0.lerp(a1, u1) + sag(u1));
                    add_box(rope, (p0 + p1) * 0.5, (p1 - p0) * 0.5, out * 0.05, Vec3::Z * 0.05);
                }
            }
        }
        if k % 12 == 6 {
            let post = at(t, h.radius + h.width - 0.1);
            add_box(wood, post + Vec3::Z * 1.0, out * 0.09, tang * 0.09, Vec3::Z * 1.0);
            add_box(wood, post + Vec3::Z * 1.95 + out * 0.3, out * 0.35, tang * 0.05, Vec3::Z * 0.05);
            lamps.push(post + out * 0.62 + Vec3::Z * 1.6);
        }
    }
}

/// A woven carpet: a field of small diamonds in two reds, a gold-and-dark border down both edges (the picture's first
/// direction runs across the carpet), the weave's fine grain.
pub fn carpet(n: usize) -> Vec<u8> {
    let mut out = vec![0u8; n * n * 4];
    for j in 0..n {
        for i in 0..n {
            let (u, v) = (i as f32 / n as f32, j as f32 / n as f32);
            let weave = 0.92 + (((i / 2 + j / 2) % 2) as f32) * 0.08;
            let du = ((u * 3.0).fract() - 0.5).abs();
            let dv = ((v * 3.0).fract() - 0.5).abs();
            let diamond = du + dv;
            let c = if diamond < 0.18 { [0.8, 0.6, 0.25] } else if diamond < 0.24 { [0.18, 0.06, 0.06] } else if diamond > 0.46 { [0.45, 0.06, 0.08] } else { [0.62, 0.1, 0.11] };
            let p = (j * n + i) * 4;
            for ch in 0..3 {
                out[p + ch] = srgb(c[ch] * weave);
            }
            out[p + 3] = 255;
        }
    }
    out
}
