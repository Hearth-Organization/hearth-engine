//! Anime trees, the way the shows' backgrounds paint them (Neverdeep, Dec 2026, after the owner asked for research
//! on how trees look in the shows): a trunk that forks into branches reaching up into the crown; the crown made of
//! many small leaf clusters with ragged edges and sky showing through the gaps; each cluster lit as its own small
//! ball (its leaves take the cluster's sphere normals), so the light lands on the tops of the clusters in flat
//! blocks; dark blue-green cores and undersides, warm yellow-green lit tops, and small bright flecks where single
//! leaves catch the sun. Every tree has its own lopsided shape.
//!
//! A tree stands at the origin, Z up. `AnimeTree` holds four meshes: bark, the dark cores inside the clusters, the
//! leaf cards (cut out by `leaf_picture`'s alpha) and the highlight flecks (the same picture, smaller and brighter).

use glam::{Quat, Vec3};
use hearth_render::{MeshData, Vertex};

pub struct AnimeTree {
    pub bark: MeshData,
    pub cores: MeshData,
    pub leaves: MeshData,
    /// The leaves deep in each cluster and on its underside: painted in the dark shadow green.
    pub shadow_leaves: MeshData,
    pub flecks: MeshData,
    /// Height to the crown's top (metres).
    pub height: f32,
}

fn rnd(seed: &mut u64) -> f32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    (*seed % 100_000) as f32 / 100_000.0
}

/// A tapered limb from `a` to `b`, radius `ra` to `rb`.
fn limb(m: &mut MeshData, a: Vec3, b: Vec3, ra: f32, rb: f32) {
    let sides = 8;
    let axis = (b - a).normalize_or(Vec3::Z);
    let side = if axis.z.abs() > 0.9 { Vec3::X } else { Vec3::Z };
    let u = axis.cross(side).normalize();
    let v = axis.cross(u);
    let base = m.vertices.len() as u32;
    let len = (b - a).length();
    for (k, (p, r)) in [(a, ra), (b, rb)].iter().enumerate() {
        for j in 0..=sides {
            let t = j as f32 / sides as f32 * std::f32::consts::TAU;
            let n = u * t.cos() + v * t.sin();
            m.vertices.push(Vertex { pos: (*p + n * *r).into(), normal: n.into(), uv: [j as f32 / sides as f32 * 2.0, k as f32 * len / (std::f32::consts::PI * (ra + rb) * 0.5).max(1e-4)] });
        }
    }
    for j in 0..sides as u32 {
        let (i0, i1) = (base + j, base + j + 1);
        let (k0, k1) = (i0 + sides as u32 + 1, i1 + sides as u32 + 1);
        m.indices.extend([i0, k0, i1, i1, k0, k1]);
    }
}

/// The trunk: a slow bend up to where it forks, spreading into roots at its foot.
fn trunk(m: &mut MeshData, top: Vec3, r: f32, seed: u64) {
    let mut s = seed.wrapping_mul(0xA24B_AED4_963E_E407) | 1;
    let (rows, sides) = ([-0.02f32, 0.015, 0.05, 0.11, 0.22, 0.42, 0.68, 1.0], 12u32);
    let roots = 4.0 + (rnd(&mut s) * 2.99).floor();
    let (turn, bend) = (rnd(&mut s) * 6.28, Vec3::new(rnd(&mut s) - 0.5, rnd(&mut s) - 0.5, 0.0) * r * 2.4);
    let base = m.vertices.len() as u32;
    let place = |t: f32, a: f32| {
        let mid = top * t + bend * (t.max(0.0) * std::f32::consts::PI).sin();
        // (each root a ridge running down out of the trunk, widest at the ground)
        let foot = (1.0 - t / 0.24).clamp(0.0, 1.0).powi(2);
        let ridge = (0.5 + 0.5 * (a * roots + turn).cos()).powf(1.6);
        let wide = r * (1.0 - 0.32 * t) * (1.0 + foot * (0.25 + 1.55 * ridge) + 0.05 * (a * 3.0 + t * 9.0).sin());
        mid + Vec3::new(a.cos(), a.sin(), 0.0) * wide
    };
    for t in rows {
        for j in 0..=sides {
            let a = j as f32 / sides as f32 * std::f32::consts::TAU;
            let (p, e) = (place(t, a), 0.02);
            let n = (place(t, a + e) - place(t, a - e)).cross(place(t + 0.01, a) - place(t - 0.01, a)).normalize_or(Vec3::new(a.cos(), a.sin(), 0.0));
            m.vertices.push(Vertex { pos: p.into(), normal: n.into(), uv: [j as f32 / sides as f32 * 2.0, t * top.length() / (r * std::f32::consts::PI)] });
        }
    }
    for i in 0..rows.len() as u32 - 1 {
        for j in 0..sides {
            let a = base + i * (sides + 1) + j;
            let b = a + sides + 1;
            m.indices.extend([a, a + 1, b, a + 1, b + 1, b]);
        }
    }
}

/// Bark as it's painted: long plates between wandering dark cracks, a light edge on one side of each. White: the trunk's
/// colour tints it. Repeats every picture.
pub fn bark_picture(n: usize) -> Vec<u8> {
    let tau = std::f32::consts::TAU;
    let h = |a: i32, b: i32| { let mut k = (a.rem_euclid(9) as u64 * 73_856_093) ^ (b.rem_euclid(64) as u64 * 19_349_663) ^ 0x9E37_79B9_7F4A_7C15; rnd(&mut k); rnd(&mut k) };
    let mut out = Vec::with_capacity(n * n * 4);
    for y in 0..n {
        for x in 0..n {
            let (u, v) = (x as f32 / n as f32, y as f32 / n as f32);
            // nine plates round, their edges wandering
            let w = u + 0.020 * (v * tau * 2.0 + u * tau).sin() + 0.011 * (v * tau * 5.0 + 1.3).sin() + 0.006 * (v * tau * 11.0 + u * tau * 2.0).sin();
            let c = (w * 9.0).rem_euclid(9.0);
            let (col, f) = (c.floor() as i32, c.fract());
            // each cut across now and then
            let along = v * 4.0 + h(col, 1) * 4.0;
            let (row, g) = (along.floor() as i32, along.fract());
            let cut = (g.min(1.0 - g) * 0.25 + 0.012 * (f * 7.0 + h(col, row) * 6.0).sin()) * 9.0;
            let crack = 0.018 + 0.045 * h(col, 2 + row.rem_euclid(4));
            let edge = f.min(1.0 - f).min(cut);
            let ink = ((edge - crack) / 0.05).clamp(0.0, 1.0);
            let light = if f < 0.5 && edge < crack + 0.16 { 0.13 } else if f > 0.72 { -0.09 } else { 0.0 };
            let grain = 0.035 * (v * tau * 23.0 + f * 9.0 + h(col, 7) * 6.0).sin() * (f * tau * 2.0).sin();
            let k = (0.80 + 0.16 * h(col, 20 + row.rem_euclid(4)) + light + grain) * (0.60 + 0.40 * ink);
            for c in [1.0, 0.985 - 0.03 * (1.0 - ink), 0.96 - 0.07 * (1.0 - ink)] {
                out.push((k * c * 255.0).clamp(0.0, 255.0) as u8);
            }
            out.push(255);
        }
    }
    out
}

/// A ball (a cluster's dark core), its normals pointing out.
fn ball(m: &mut MeshData, c: Vec3, r: Vec3) {
    ball_of(m, c, r, 6, 10);
}

fn ball_of(m: &mut MeshData, c: Vec3, r: Vec3, rows: u32, cols: u32) {
    let base = m.vertices.len() as u32;
    for i in 0..=rows {
        let th = i as f32 / rows as f32 * std::f32::consts::PI;
        for j in 0..=cols {
            let ph = j as f32 / cols as f32 * std::f32::consts::TAU;
            let d = Vec3::new(th.sin() * ph.cos(), th.sin() * ph.sin(), th.cos());
            m.vertices.push(Vertex { pos: (c + d * r).into(), normal: d.into(), uv: [j as f32 / cols as f32, i as f32 / rows as f32] });
        }
    }
    for i in 0..rows {
        for j in 0..cols {
            let a = base + i * (cols + 1) + j;
            let b = a + cols + 1;
            m.indices.extend([a, b, a + 1, a + 1, b, b + 1]);
        }
    }
}

/// A leaf card on a cluster: a square facing out from the cluster, turned at random, its normal the cluster's
/// sphere normal at that point (so the cluster shades as one soft ball, the way painters block it in).
fn card(m: &mut MeshData, at: Vec3, n: Vec3, size: f32, spin: f32) {
    let t1 = n.cross(if n.z.abs() > 0.9 { Vec3::X } else { Vec3::Z }).normalize();
    let t2 = n.cross(t1);
    let (a, b) = (t1 * spin.cos() + t2 * spin.sin(), t2 * spin.cos() - t1 * spin.sin());
    let base = m.vertices.len() as u32;
    for (du, dv, uu, vv) in [(-1.0f32, -1.0f32, 0.0, 1.0), (1.0, -1.0, 1.0, 1.0), (-1.0, 1.0, 0.0, 0.0), (1.0, 1.0, 1.0, 0.0)] {
        let p = at + (a * du + b * dv) * size;
        m.vertices.push(Vertex { pos: p.into(), normal: n.into(), uv: [uu, vv] });
    }
    m.indices.extend([base, base + 1, base + 2, base + 1, base + 3, base + 2]);
}

/// The same tree for a few hundred feet off, about a quarter of the triangles: a third of the leaf cards, each
/// bigger to cover as much, and plainer cores. No flecks (they're under a pixel by then).
pub fn middle(t: &AnimeTree) -> AnimeTree {
    let fewer = |m: &MeshData| {
        let mut out = MeshData::default();
        for q in m.vertices.chunks_exact(4).step_by(3) {
            let c = q.iter().map(|v| Vec3::from(v.pos)).sum::<Vec3>() / 4.0;
            let base = out.vertices.len() as u32;
            out.vertices.extend(q.iter().map(|v| Vertex { pos: (c + (Vec3::from(v.pos) - c) * 1.55).into(), ..*v }));
            out.indices.extend([base, base + 1, base + 2, base + 1, base + 3, base + 2]);
        }
        out
    };
    let mut cores = MeshData::default();
    // (a core's own points: 7 rows of 11)
    for b in t.cores.vertices.chunks_exact(77) {
        let (lo, hi) = b.iter().fold((Vec3::MAX, Vec3::MIN), |(lo, hi), v| (lo.min(v.pos.into()), hi.max(v.pos.into())));
        ball_of(&mut cores, (lo + hi) / 2.0, (hi - lo) / 2.0 * 1.12, 3, 6);
    }
    AnimeTree { bark: t.bark.clone(), cores, leaves: fewer(&t.leaves), shadow_leaves: fewer(&t.shadow_leaves), flecks: MeshData::default(), height: t.height }
}

/// A broadleaf tree about `height` metres tall (an oak, linden or chestnut of a town street or a forest).
pub fn anime_tree(seed: u64, height: f32) -> AnimeTree {
    let mut s = seed.wrapping_mul(0x9E3779B97F4A7C15) | 1;
    let mut bark = MeshData::default();
    let mut cores = MeshData::default();
    let mut leaves = MeshData::default();
    let mut shadow_leaves = MeshData::default();
    let mut flecks = MeshData::default();
    // a lean and a lopsided spread, so no two trees share a silhouette
    let lean = Vec3::new(rnd(&mut s) - 0.5, rnd(&mut s) - 0.5, 0.0) * 0.25;
    let spread = Vec3::new(0.8 + rnd(&mut s) * 0.4, 0.8 + rnd(&mut s) * 0.4, 1.0);
    let trunk_top = Vec3::new(0.0, 0.0, height * (0.38 + rnd(&mut s) * 0.1)) + lean * height * 0.3;
    let r0 = height * 0.035;
    trunk(&mut bark, trunk_top, r0, seed);
    // the crown's middle and size
    let crown_c = trunk_top + Vec3::new(0.0, 0.0, height * 0.27) + lean * height * 0.2;
    let crown_r = Vec3::new(height * 0.33 * spread.x, height * 0.33 * spread.y, height * 0.3);
    // main branches fork from the trunk's top into the crown, then fork again; their tips carry clusters
    let mut tips: Vec<(Vec3, f32)> = Vec::new();
    let mains = 3 + (rnd(&mut s) * 3.0) as usize;
    for k in 0..mains {
        let a = (k as f32 + rnd(&mut s) * 0.6) / mains as f32 * std::f32::consts::TAU;
        let out = Vec3::new(a.cos() * crown_r.x, a.sin() * crown_r.y, 0.0) * (0.45 + rnd(&mut s) * 0.25);
        let up = crown_r.z * (0.0 + rnd(&mut s) * 0.7);
        let mid = crown_c + out + Vec3::Z * up - Vec3::Z * crown_r.z * 0.35;
        limb(&mut bark, trunk_top, mid, r0 * 0.6, r0 * 0.35);
        for _ in 0..2 + (rnd(&mut s) * 2.0) as usize {
            let a2 = a + (rnd(&mut s) - 0.5) * 1.6;
            let tip = mid + Vec3::new(a2.cos() * crown_r.x, a2.sin() * crown_r.y, 0.0) * (0.25 + rnd(&mut s) * 0.25) + Vec3::Z * crown_r.z * (0.2 + rnd(&mut s) * 0.5);
            limb(&mut bark, mid, tip, r0 * 0.3, r0 * 0.12);
            tips.push((tip, 1.0));
        }
    }
    // the clusters: at the branch tips and filling the crown's shell, a few hanging low on one side
    let mut clusters: Vec<(Vec3, f32)> = tips.iter().map(|(p, _)| (*p, height * (0.11 + rnd(&mut s) * 0.05))).collect();
    let fill = 26 + (rnd(&mut s) * 20.0) as usize;
    for _ in 0..fill {
        let th = (rnd(&mut s) * 2.0 - 1.0).acos();
        let ph = rnd(&mut s) * std::f32::consts::TAU;
        let d = Vec3::new(th.sin() * ph.cos(), th.sin() * ph.sin(), th.cos() * 0.9);
        // more on the top and the heavy side, fewer underneath
        if d.z < -0.55 && rnd(&mut s) < 0.6 {
            continue;
        }
        let shell = 0.62 + rnd(&mut s) * 0.38;
        let p = crown_c + d * crown_r * shell + lean * height * 0.15 * d.z.max(0.0);
        clusters.push((p, height * (0.07 + rnd(&mut s) * 0.07)));
    }
    let tip_z = clusters.iter().map(|(p, r)| p.z + r).fold(0.0, f32::max);
    for (c, r) in &clusters {
        let (c, r) = (*c, *r);
        // the dark core (fills the cluster so gaps show darker leaves, not daylight, except at the crown's edge)
        ball(&mut cores, c, Vec3::new(r * 0.6, r * 0.6, r * 0.5));
        // leaf cards over the cluster's surface, ragged at the edge
        let cards = 48 + (rnd(&mut s) * 20.0) as usize;
        for _ in 0..cards {
            let th = (rnd(&mut s) * 2.0 - 1.0).acos() * 0.95;
            let ph = rnd(&mut s) * std::f32::consts::TAU;
            let d = Vec3::new(th.sin() * ph.cos(), th.sin() * ph.sin(), th.cos() * 0.8);
            let n = (d + Vec3::Z * 0.15).normalize();
            let depth = 0.62 + rnd(&mut s) * 0.38;
            let at = c + d * r * depth;
            // deep in the cluster, or on its underside, or on the crown's lower half: in shadow
            let low = (c.z - crown_c.z) / crown_r.z;
            let shaded = depth < 0.78 || d.z < -0.2 + low * 0.3 || (low < -0.35 && d.z < 0.3);
            let size = r * (0.42 + rnd(&mut s) * 0.22);
            card(if shaded { &mut shadow_leaves } else { &mut leaves }, at, n, size, rnd(&mut s) * std::f32::consts::TAU);
        }
        // highlight flecks on the cluster's sunny top
        for _ in 0..3 {
            let th = rnd(&mut s).sqrt() * 0.8;
            let ph = rnd(&mut s) * std::f32::consts::TAU;
            let d = Vec3::new(th.sin() * ph.cos(), th.sin() * ph.sin(), th.cos());
            let at = c + d * r * 1.02;
            card(&mut flecks, at, d, r * (0.06 + rnd(&mut s) * 0.05), rnd(&mut s) * std::f32::consts::TAU);
        }
    }
    let _ = Quat::IDENTITY;
    AnimeTree { bark, cores, leaves, shadow_leaves, flecks, height: tip_z }
}

/// A leaf-cluster brush stamp (RGBA, alpha cut out): a dozen small pointed leaves fanned into a clump with a
/// ragged edge, slightly lighter toward the tips; a painter's foliage brush.
pub fn leaf_picture(n: usize) -> Vec<u8> {
    // the colour everywhere is leaf grey (only the alpha cuts the shape), so filtering never pulls a pale or dark
    // fringe in from outside the leaves
    let mut img: Vec<u8> = (0..n * n).flat_map(|_| [214u8, 214, 214, 0]).collect();
    let mut s = 0x1eafu64;
    let leaves: Vec<(f32, f32, f32, f32)> = (0..34)
        .map(|_| {
            let a = rnd(&mut s) * std::f32::consts::TAU;
            let r = rnd(&mut s).sqrt() * 0.62;
            (r * a.cos(), r * a.sin(), a + (rnd(&mut s) - 0.5) * 1.2, 0.2 + rnd(&mut s) * 0.14)
        })
        .collect();
    for y in 0..n {
        for x in 0..n {
            let (u, v) = (x as f32 / n as f32 * 2.0 - 1.0, y as f32 / n as f32 * 2.0 - 1.0);
            let mut best = 0.0f32;
            for &(cx, cy, ang, len) in &leaves {
                // a pointed leaf: an ellipse along `ang`, narrower toward its tip
                let (dx, dy) = (u - cx, v - cy);
                let (along, across) = (dx * ang.cos() + dy * ang.sin(), -dx * ang.sin() + dy * ang.cos());
                let t = (along / len).clamp(-1.0, 1.0);
                let width = len * 0.42 * (1.0 - t * t).sqrt() * (1.0 - 0.35 * t.max(0.0));
                if along.abs() < len && across.abs() < width {
                    best = best.max(0.8 + 0.2 * (t * 0.5 + 0.5));
                }
            }
            if best > 0.0 {
                let i = (y * n + x) * 4;
                let k = (best * 255.0) as u8;
                img[i..i + 4].copy_from_slice(&[k, k, k, 255]);
            }
        }
    }
    img
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_middle_tree_is_lighter_and_the_same_shape() {
        let t = anime_tree(7, 10.0);
        let m = middle(&t);
        let count = |t: &AnimeTree| [&t.bark, &t.cores, &t.leaves, &t.shadow_leaves, &t.flecks].iter().map(|m| m.indices.len() / 3).sum::<usize>();
        assert!(count(&m) * 3 < count(&t), "{} of {}", count(&m), count(&t));
        let size = |m: &MeshData| m.vertices.iter().fold((Vec3::MAX, Vec3::MIN), |(lo, hi), v| (lo.min(v.pos.into()), hi.max(v.pos.into())));
        let (a, b) = (size(&t.leaves), size(&m.leaves));
        assert!((a.0 - b.0).abs().max_element() < 0.8 && (a.1 - b.1).abs().max_element() < 0.8, "{a:?} {b:?}");
    }

    #[test]
    fn trees_are_whole_and_varied() {
        let mut heights = Vec::new();
        for seed in 0..12 {
            let t = anime_tree(seed, 9.0);
            for m in [&t.bark, &t.cores, &t.leaves, &t.shadow_leaves, &t.flecks] {
                assert!(!m.vertices.is_empty());
                assert!(m.indices.iter().all(|&i| (i as usize) < m.vertices.len()));
                assert!(m.vertices.iter().all(|v| v.pos.iter().all(|c| c.is_finite())));
            }
            assert!(t.height > 6.0 && t.height < 13.0, "height {}", t.height);
            heights.push(t.height);
        }
        // not every tree the same
        let spread = heights.iter().cloned().fold(0.0, f32::max) - heights.iter().cloned().fold(f32::MAX, f32::min);
        assert!(spread > 0.3, "trees too alike: {spread}");
    }

    #[test]
    fn leaf_picture_has_leaves_and_gaps() {
        let p = leaf_picture(128);
        let solid = p.chunks(4).filter(|c| c[3] == 255).count();
        let total = 128 * 128;
        assert!(solid > total / 5 && solid < total * 9 / 10, "solid {solid} of {total}");
    }
}

/// A planted flower bush (geraniums, petunias, hydrangeas in a box or tub), painted like the trees: leaf cards round
/// a dark core in sunlit and shadow greens, and clusters of five-petal flower cards on its top and sunny side.
/// About 1 m across before scaling; `wide` stretches it along X for a window box. Its foot is at z = 0.
pub struct FlowerBush {
    pub core: MeshData,
    pub leaves: MeshData,
    pub shadow_leaves: MeshData,
    pub flowers: MeshData,
}

pub fn flower_bush(seed: u64, wide: f32) -> FlowerBush {
    let mut s = seed.wrapping_mul(0x9E3779B97F4A7C15) | 1;
    let (mut core, mut leaves, mut shadow_leaves, mut flowers) = (MeshData::default(), MeshData::default(), MeshData::default(), MeshData::default());
    let mounds = (2.0 * wide).ceil().max(1.0) as usize;
    for m in 0..mounds {
        let x = if mounds == 1 { 0.0 } else { (m as f32 / (mounds - 1) as f32 - 0.5) * (wide - 0.5) };
        let c = Vec3::new(x + (rnd(&mut s) - 0.5) * 0.1, (rnd(&mut s) - 0.5) * 0.1, 0.22 + rnd(&mut s) * 0.06);
        let r = 0.3 + rnd(&mut s) * 0.06;
        ball(&mut core, c, Vec3::new(r * 0.7, r * 0.6, r * 0.5));
        for _ in 0..40 {
            let th = (rnd(&mut s) * 2.0 - 1.0).acos() * 0.85;
            let ph = rnd(&mut s) * std::f32::consts::TAU;
            let d = Vec3::new(th.sin() * ph.cos(), th.sin() * ph.sin(), th.cos() * 0.7);
            let depth = 0.6 + rnd(&mut s) * 0.4;
            let n = (d + Vec3::Z * 0.2).normalize();
            let shaded = depth < 0.75 || d.z < -0.05;
            card(if shaded { &mut shadow_leaves } else { &mut leaves }, c + d * r * depth, n, r * (0.28 + rnd(&mut s) * 0.14), rnd(&mut s) * std::f32::consts::TAU);
        }
        // flower heads: clusters of small flowers on the top half, spilling a little over the front
        for _ in 0..13 {
            let th = rnd(&mut s).sqrt() * 1.35;
            let ph = rnd(&mut s) * std::f32::consts::TAU;
            let head = c + Vec3::new(th.sin() * ph.cos(), th.sin() * ph.sin(), th.cos()) * r * 0.95;
            for _ in 0..7 {
                let off = Vec3::new(rnd(&mut s) - 0.5, rnd(&mut s) - 0.5, rnd(&mut s) - 0.3) * r * 0.4;
                let n = ((head - c).normalize() + Vec3::Z * 0.4).normalize();
                card(&mut flowers, head + off * 1.0 + (head - c).normalize() * r * 0.06, n, r * (0.11 + rnd(&mut s) * 0.05), rnd(&mut s) * std::f32::consts::TAU);
            }
        }
    }
    FlowerBush { core, leaves, shadow_leaves, flowers }
}

/// A flower (RGBA, alpha cut out): five rounded petals, pale toward the middle, a small yellow-ish centre (white:
/// the material's colour tints the petals; the centre stays warm).
pub fn flower_picture(n: usize) -> Vec<u8> {
    let mut img: Vec<u8> = (0..n * n).flat_map(|_| [236u8, 236, 236, 0]).collect();
    for y in 0..n {
        for x in 0..n {
            let (u, v) = (x as f32 / n as f32 * 2.0 - 1.0, y as f32 / n as f32 * 2.0 - 1.0);
            let r = (u * u + v * v).sqrt();
            let a = v.atan2(u);
            // five rounded petals: the edge swells out five times round
            let edge = 0.62 + 0.3 * (0.5 + 0.5 * (a * 5.0).cos()).powf(0.6);
            if r < edge {
                let i = (y * n + x) * 4;
                let c = if r < 0.17 {
                    [250u8, 214, 120]
                } else {
                    // a darker vein line down each petal, paler near the middle
                    let vein = (1.0 - ((a * 5.0).sin().abs() * 6.0).min(1.0)) * 0.12;
                    let k = (0.82 + 0.18 * (1.0 - r / edge) - vein) * 255.0;
                    [k as u8, k as u8, k as u8]
                };
                img[i..i + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
    }
    img
}
