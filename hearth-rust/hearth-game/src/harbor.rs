//! A stone harbour's parts: sea walls with a walk on them, tall ships, treadwheel cranes, a great lighthouse, quays'
//! bollards and piled cargo. Our own designs.

use super::*;
use palaces::tapering;
use Surface::{Awning, Frame, Timber};

/// A wooden hull, bow to +X, keel under `c`, `tall` from keel to rail in the waist, `half` half across.
pub(super) fn ship_hull(b: &mut Builder, c: Vec3, long: f32, tall: f32, half: f32) {
    let n = 28usize;
    let rows = 9usize;
    // how wide at `t` along (0 stern, 1 bow), and how high the rail stands there
    let wide = |t: f32| half * if t < 0.35 { 0.80 + 0.20 * (t / 0.35).sin().min(1.0) } else { (1.0 - ((t - 0.35) / 0.65).powf(2.6)).max(0.0).sqrt() };
    let rail = |t: f32| tall * (1.0 + 0.62 * (1.0 - t / 0.26).clamp(0.0, 1.0).powf(0.5) + 0.30 * ((t - 0.78) / 0.22).clamp(0.0, 1.0));
    let at = |i: usize, r: usize, sd: f32| {
        let (t, u) = (i as f32 / n as f32, r as f32 / rows as f32);
        // round at the bilge, falling in a little toward the rail
        let w = wide(t) * (u * 1.9).min(1.0).powf(0.55) * (1.0 - 0.12 * (u - 0.5).max(0.0) * 2.0);
        let bow = 1.0 + 0.06 * u * ((t - 0.8) / 0.2).max(0.0);
        c + Vec3::new((t - 0.5) * long * bow, sd * w, rail(t) * u)
    };
    for sd in [-1.0f32, 1.0] {
        for i in 0..n {
            for r in 0..rows {
                let p = [at(i, r, sd), at(i + 1, r, sd), at(i + 1, r + 1, sd), at(i, r + 1, sd)];
                let mut nn = (p[2] - p[0]).cross(p[3] - p[1]);
                if nn.length_squared() < 1e-9 {
                    continue;
                }
                if nn.y * sd < 0.0 {
                    nn = -nn;
                }
                let nn = nn.normalize();
                let uv = |i: usize, r: usize| [r as f32 / rows as f32 * tall * 1.2 / 1.5, i as f32 / n as f32 * long / 1.5];
                patch(b, Timber, p, [nn; 4], [uv(i, r), uv(i + 1, r), uv(i + 1, r + 1), uv(i, r + 1)]);
                patch(b, Timber, p.map(|q| q - nn * 0.12), [-nn; 4], [uv(i, r), uv(i + 1, r), uv(i + 1, r + 1), uv(i, r + 1)]);
            }
            // painted wales along it, a gilded rail
            for (r, s, w) in [(4usize, Frame, 0.16f32), (6, Frame, 0.12), (rows, Gold, 0.18)] {
                bar(b, s, at(i, r, sd) + Vec3::Y * sd * 0.05, at(i + 1, r, sd) + Vec3::Y * sd * 0.05, w * tall * 0.10);
            }
        }
        // gunports
        for k in 0..((long / 5.5) as usize) {
            let t = 0.20 + 0.56 * k as f32 / (long / 5.5);
            let i = (t * n as f32) as usize;
            let p = at(i, 5, sd);
            b.boxr(Surface::Shutter, p + Vec3::Y * sd * 0.05, Vec3::new(tall * 0.13, 0.25, tall * 0.12), Quat::IDENTITY);
        }
    }
    // decks: the waist, the quarterdeck over the stern, the forecastle
    for (t0, t1, u) in [(0.02f32, 0.98f32, 0.80f32), (0.0, 0.25, 1.32), (0.80, 0.97, 1.08)] {
        let m = 10;
        for k in 0..m {
            let (a, d) = (mix(t0, t1, k as f32 / m as f32), mix(t0, t1, (k + 1) as f32 / m as f32));
            let q = |t: f32, sd: f32| c + Vec3::new((t - 0.5) * long, sd * wide(t) * 0.93, tall * u);
            poly(b, Timber, &[q(a, -1.0), q(d, -1.0), q(d, 1.0), q(a, 1.0)], Vec3::Z);
        }
        for t in [t0, t1] {
            let w = wide(t) * 0.92;
            if u > 1.0 && w > 0.5 {
                let x = c.x + (t - 0.5) * long;
                b.boxa(Timber, Vec3::new(x - 0.12, c.y - w, c.z + tall * 0.8), Vec3::new(x + 0.12, c.y + w, c.z + tall * u));
            }
        }
    }
    // the stern: a flat face of lit windows under a carved arch
    let f = Fr { o: c + Vec3::new(-long * 0.5 - 0.02, 0.0, 0.0), u: -Vec3::Y, n: -Vec3::X };
    let w = half * 0.78;
    poly(b, Timber, &[f.p(-w * 0.2, 0.0, tall * 0.1), f.p(w * 0.2, 0.0, tall * 0.1), f.p(w, 0.0, tall * 0.6), f.p(w * 0.9, 0.0, tall * 1.62), f.p(-w * 0.9, 0.0, tall * 1.62), f.p(-w, 0.0, tall * 0.6)], f.n);
    for (z, m) in [(0.78f32, 5i32), (1.18, 4)] {
        for k in 0..m {
            let x = (k as f32 - (m - 1) as f32 / 2.0) * w * 0.40;
            fbox(b, LitGlass, &f, (x - w * 0.14, x + w * 0.14), (0.0, 0.10), (tall * z, tall * (z + 0.24)));
        }
        fbox(b, Gold, &f, (-w * 0.98, w * 0.98), (0.0, 0.24), (tall * (z - 0.07), tall * (z - 0.03)));
    }
    lantern(b, f.p(0.0, 0.3, tall * 1.64), tall * 0.30);
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// A tall ship, bow to +X, floating with the water at z = 0: `long` from stem to stern, three masts. `set`: under sail,
/// else her sails furled on the yards (at a quay). Its sails are `Awning` (dye them), its flags `Banner`.
pub fn tall_ship(seed: u64, long: f32, set: bool) -> Building {
    let mut b = Builder::new();
    let b = &mut b;
    let mut s = seed.wrapping_mul(0x9E3779B97F4A7C15) | 1;
    let (tall, half) = (long * 0.155, long * 0.125);
    let keel = Vec3::Z * (-tall * 0.42);
    ship_hull(b, keel, long, tall, half);
    let deck = tall * 0.38;
    // the bowsprit
    let bow = Vec3::new(long * 0.47, 0.0, tall * 0.75);
    let tip = Vec3::new(long * 0.70, 0.0, tall * 1.6);
    tapering(b, Timber, &[bow, bow.lerp(tip, 0.5), tip], &|t| long * mix(0.010, 0.004, t), 8);
    let mut heads = Vec::new();
    for (x, h) in [(0.27f32, 0.74f32), (0.02, 0.86), (-0.25, 0.62)] {
        let foot = Vec3::new(x * long, 0.0, deck);
        let top = foot + Vec3::new(-0.02 * long, 0.0, h * long);
        tapering(b, Timber, &[foot, foot.lerp(top, 0.5), top], &|t| long * mix(0.0125, 0.0040, t), 9);
        // the top: a round stand two thirds up
        let nest = foot.lerp(top, 0.60);
        lathe(b, Timber, nest, &[(long * 0.008, -long * 0.012), (long * 0.026, 0.0), (long * 0.028, long * 0.016), (long * 0.025, long * 0.016), (long * 0.024, 0.02), (0.0, 0.02)], 12, false);
        // yards and square sails, three to a mast, each smaller than the one below
        for (t0, t1, w) in [(0.13f32, 0.40f32, 0.40f32), (0.42, 0.68, 0.31), (0.70, 0.90, 0.21)] {
            let (lo, hi) = (foot.lerp(top, t0), foot.lerp(top, t1));
            let w = w * long * 0.5 * h / 0.86;
            tapering(b, Timber, &[hi - Vec3::Y * w * 1.08, hi, hi + Vec3::Y * w * 1.08], &|t| long * 0.0045 * (1.0 - (t - 0.5).abs()), 6);
            if set {
                let (nx, nz) = (8, 7);
                let p = |i: usize, j: usize| {
                    let (u, q) = (i as f32 / nx as f32 * 2.0 - 1.0, j as f32 / nz as f32);
                    let belly = (1.0 - u * u) * (q * PI).sin().max(0.0).powf(0.7) * w * 0.38;
                    let c = hi.lerp(lo, q);
                    c + Vec3::new(belly + long * 0.006, u * w * mix(0.94, 1.12, q), 0.0)
                };
                for i in 0..nx {
                    for j in 0..nz {
                        let q = [p(i, j), p(i + 1, j), p(i + 1, j + 1), p(i, j + 1)];
                        let mut n = (q[2] - q[0]).cross(q[3] - q[1]).normalize_or(Vec3::X);
                        if n.x < 0.0 {
                            n = -n;
                        }
                        let uv = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)].map(|(i, j)| [i as f32 * w * 0.25, j as f32 * 0.6]);
                        patch(b, Awning, q, [n; 4], uv);
                        patch(b, Awning, q.map(|v| v - n * 0.03), [-n; 4], uv);
                    }
                }
            } else {
                // rolled up along the yard, tied every so often
                let l: Vec<Vec3> = (0..=12).map(|k| hi + Vec3::new(long * 0.005, (k as f32 / 6.0 - 1.0) * w, -long * 0.006 - 0.004 * long * ((k % 2) as f32))).collect();
                tapering(b, Awning, &l, &|t| long * 0.0095 * (1.0 - (t * 2.0 - 1.0).abs().powi(4) * 0.6), 7);
            }
        }
        // shrouds down to the sides, with ratlines
        for sd in [-1.0f32, 1.0] {
            let feet: Vec<Vec3> = (0..5).map(|k| Vec3::new(foot.x + (k as f32 - 2.6) * long * 0.018, sd * half * 0.96, tall * 0.60)).collect();
            for f in &feet {
                bar(b, Iron, *f, nest, long * 0.0011);
            }
            for k in 1..9 {
                let t = k as f32 / 10.0;
                bar(b, Iron, feet[0].lerp(nest, t), feet[4].lerp(nest, t), long * 0.0008);
            }
        }
        // a long flag at the head
        let f = Fr { o: top, u: -Vec3::X, n: Vec3::Y };
        let fl = |u: f32, v: f32| f.p(u * long * 0.12, (u * 7.0 + x * 9.0).sin() * long * 0.006 * u, -v * long * 0.028 * (1.0 - u * 0.75));
        for k in 0..6 {
            let (a, d) = (k as f32 / 6.0, (k + 1) as f32 / 6.0);
            let q = [fl(a, 0.0), fl(d, 0.0), fl(d, 1.0), fl(a, 1.0)];
            let uv = [[a / 3.0, 0.0], [d / 3.0, 0.0], [d / 3.0, 1.0], [a / 3.0, 1.0]];
            patch(b, Banner, q, [Vec3::Y; 4], uv);
            patch(b, Banner, q, [-Vec3::Y; 4], uv);
        }
        heads.push(top);
    }
    for (p, q) in [(tip, heads[0]), (heads[0], heads[1]), (heads[1], heads[2]), (heads[2], Vec3::new(-long * 0.49, 0.0, tall * 1.2)), (bow, heads[0].lerp(Vec3::new(long * 0.27, 0.0, deck), 0.4))] {
        bar(b, Iron, p, q, long * 0.0013);
    }
    // the foresails
    if set {
        for (k, m) in [(0.55f32, 0.92f32), (0.98, 0.66)] {
            let (a, c, d) = (bow.lerp(tip, k), Vec3::new(long * 0.27, 0.0, deck).lerp(heads[0], m), Vec3::new(long * 0.31, long * 0.03, tall * 1.1));
            for n in [Vec3::Y, -Vec3::Y] {
                poly(b, Awning, &[a, c, d], n);
            }
        }
    }
    let _ = rnd(&mut s);
    std::mem::replace(b, Builder::new()).finish()
}

/// A crane on a quay: a timber tower on a stone foot, the great wheel men walk in to turn it, a jib out over the water
/// (-Y) with a net of cargo on its rope. About 14 m tall.
pub fn crane(seed: u64) -> Building {
    let mut b = Builder::new();
    let mut s = seed.wrapping_mul(0x9E3779B97F4A7C15) | 1;
    lathe(&mut b, PaleStone, Vec3::ZERO, &[(3.4, -1.0), (3.4, 0.6), (3.0, 0.9), (3.0, 2.6), (3.3, 2.8), (3.3, 3.2), (0.0, 3.2)], 20, false);
    for (x, y) in [(-1.6f32, -1.6f32), (1.6, -1.6), (1.6, 1.6), (-1.6, 1.6)] {
        bar(&mut b, Timber, Vec3::new(x, y, 3.0), Vec3::new(x * 0.6, y * 0.6, 11.0), 0.36);
    }
    for z in [5.4f32, 8.0, 10.6] {
        let w = mix(1.6, 0.96, (z - 3.0) / 8.0);
        for (p, q) in [((-w, -w), (w, -w)), ((w, -w), (w, w)), ((w, w), (-w, w)), ((-w, w), (-w, -w))] {
            bar(&mut b, Timber, Vec3::new(p.0, p.1, z), Vec3::new(q.0, q.1, z), 0.24);
        }
    }
    // its roof
    b.boxa(Timber, Vec3::new(-1.7, -1.9, 10.9), Vec3::new(1.7, 1.9, 11.2));
    pitched(&mut b, &Fr::new(Vec3::Z * 11.2, FRAC_PI_2), (-1.9, 1.9), 1.7, 0.0, 1.9, 0.3, [true, true], Slate);
    // the wheel
    for x in [1.75f32, 2.75] {
        for k in 0..16 {
            let p = |k: i32| { let a = k as f32 / 16.0 * TAU; Vec3::new(x, a.cos() * 2.5, 6.0 + a.sin() * 2.5) };
            bar(&mut b, Timber, p(k), p(k + 1), 0.20);
            if k % 4 == 0 {
                bar(&mut b, Timber, Vec3::new(x, 0.0, 6.0), p(k), 0.15);
            }
            let q = p(k);
            bar(&mut b, Timber, Vec3::new(1.75, q.y, q.z), Vec3::new(2.75, q.y, q.z), 0.14);
        }
    }
    // the jib, its stays, the rope and the load
    let (foot, tip) = (Vec3::new(0.0, -0.9, 9.0), Vec3::new(0.0, -8.6, 14.2));
    bar(&mut b, Timber, foot, tip, 0.34);
    bar(&mut b, Timber, Vec3::new(0.0, 0.5, 12.6), tip, 0.10);
    bar(&mut b, Iron, tip, Vec3::new(0.0, tip.y, 5.6 + rnd(&mut s) * 2.0), 0.05);
    let z = 4.4 + rnd(&mut s) * 1.2;
    bar(&mut b, Iron, tip, Vec3::new(0.0, tip.y, z + 1.4), 0.05);
    b.boxr(Timber, Vec3::new(0.0, tip.y, z), Vec3::new(1.3, 1.1, 1.0), Quat::from_rotation_z(0.4));
    b.boxr(Timber, Vec3::new(0.25, tip.y - 0.2, z + 0.75), Vec3::new(0.8, 0.8, 0.6), Quat::from_rotation_z(-0.2));
    b.finish()
}

/// A stretch of sea wall from `a` to `c` (its middle line on the walk), `wide` across: rough stone faces battered out into
/// the water `deep` below, a paved walk, a parapet on the seaward side (the right hand walking from `a` to `c`).
/// `guard`: with the parapet (else a jetty, open both sides).
pub fn sea_wall(a: Vec3, c: Vec3, wide: f32, deep: f32, guard: bool) -> Building {
    let mut b = Builder::new();
    let d = c - a;
    let f = Fr::new(a, d.y.atan2(d.x));
    let len = d.length();
    let hw = wide / 2.0;
    let batter = deep * 0.16;
    hexa(&mut b, PaleStone, [f.p(0.0, hw + batter, -deep), f.p(len, hw + batter, -deep), f.p(len, -hw - batter, -deep), f.p(0.0, -hw - batter, -deep), f.p(0.0, hw, -0.05), f.p(len, hw, -0.05), f.p(len, -hw, -0.05), f.p(0.0, -hw, -0.05)]);
    poly(&mut b, Stone, &[f.p(0.0, hw - 0.6, 0.0), f.p(len, hw - 0.6, 0.0), f.p(len, -hw + 0.4, 0.0), f.p(0.0, -hw + 0.4, 0.0)], Vec3::Z);
    // a round moulding along both edges, the parapet with its cap, a mooring ring here and there
    for sd in [-1.0f32, 1.0] {
        fbox(&mut b, PaleStone, &f, (0.0, len), if sd > 0.0 { (hw - 0.6, hw + 0.2) } else { (-hw - 0.2, -hw + 0.4) }, (-0.5, if sd > 0.0 && guard { 1.25 } else { 0.22 }));
    }
    if guard {
        fbox(&mut b, PaleStone, &f, (0.0, len), (hw - 0.75, hw + 0.35), (1.25, 1.5));
    }
    let n = (len / 6.0).round().max(1.0) as u32;
    for k in 0..n {
        let x = (k as f32 + 0.5) / n as f32 * len;
        fbox(&mut b, PaleStone, &f, (x - 0.75, x + 0.75), (hw - 0.3, hw + batter * 0.55 + 0.5), (-deep * 0.75, -0.8));
        let p = f.p(x, -hw + 0.9, 0.0);
        lathe(&mut b, Iron, p, &[(0.30, 0.0), (0.24, 0.12), (0.20, 0.55), (0.34, 0.70), (0.30, 0.85), (0.0, 0.92)], 10, false);
    }
    b.finish()
}

/// A lighthouse to steer by from thirty miles out, about 70 m tall: a square storey, an eight-sided one and a round one,
/// each with its gallery, the light itself in a cage of gold and glass. Foot at z = 0.
pub fn great_light(seed: u64) -> Building {
    let mut b = Builder::new();
    let _ = seed;
    let c = Vec3::ZERO;
    let mut z = 0.0;
    b.boxa(PaleStone, Vec3::new(-11.0, -11.0, -9.0), Vec3::new(11.0, 11.0, 2.0));
    for (w, h, sides) in [(8.0f32, 26.0f32, 4u32), (6.2, 19.0, 8), (4.4, 13.0, 24)] {
        let z0 = z + if z == 0.0 { 2.0 } else { 0.0 };
        let grow = if sides == 4 { 1.0 } else { 1.0 };
        lathe(&mut b, PaleStone, c, &[(w * 1.10 * grow, z0 - 0.5), (w * 1.10, z0 + 1.2), (w, z0 + 1.6), (w * 0.93, z0 + h - 2.2), (w * 1.16, z0 + h - 0.9), (w * 1.16, z0 + h), (0.0, z0 + h)], sides, sides < 20);
        let n = if sides == 4 { 4 } else { 8 };
        for k in 0..n {
            for row in 0..2 {
                let f = Fr::new(c, k as f32 / n as f32 * TAU).at(0.0, w * mix(0.99, 0.945, row as f32 * 0.6 + 0.2), 0.0);
                for x in if sides == 4 { vec![-2.6f32, 0.0, 2.6] } else { vec![0.0] } {
                    lancet(&mut b, &f, x, z0 + h * (0.14 + 0.42 * row as f32), 1.2, h * 0.26, PaleStone);
                }
            }
        }
        // the gallery's rail
        let m = (TAU * w * 1.12 / 1.3) as u32;
        for k in 0..m {
            let a = k as f32 / m as f32 * TAU;
            let q = if sides == 4 { w * 1.12 / a.cos().abs().max(a.sin().abs()) } else { w * 1.12 };
            baluster(&mut b, c + Vec3::new(a.cos() * q, a.sin() * q, z0 + h), 1.1, 5);
        }
        z = z0 + h;
    }
    // the light
    lathe(&mut b, PaleStone, c, &[(3.4, z), (3.4, z + 1.4), (3.7, z + 1.6)], 16, false);
    lathe(&mut b, LitGlass, c, &[(2.9, z + 1.5), (2.9, z + 7.5)], 12, true);
    for k in 0..12 {
        let f = Fr::round(c, (k as f32 + 0.5) / 12.0 * TAU, 3.05);
        fbox(&mut b, Gold, &f, (-0.14, 0.14), (-0.1, 0.18), (z + 1.5, z + 7.5));
    }
    palaces::in_the_way_of(palaces::Way::Dome, || cone_roof(&mut b, Vec3::Z * (z + 7.5), 3.9, 4.0, 24));
    b.finish()
}

/// How high a `great_light`'s light burns.
pub const GREAT_LIGHT: f32 = 64.5;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_harbors_parts_are_whole() {
        for (n, b, lo_z, hi_z) in [("ship", tall_ship(3, 46.0, true), -6.0, 60.0), ("moored", tall_ship(4, 34.0, false), -6.0, 45.0), ("crane", crane(5), -2.0, 18.0), ("wall", sea_wall(Vec3::ZERO, Vec3::new(30.0, 8.0, 0.0), 8.0, 9.0, true), -10.0, 3.0), ("light", great_light(1), -10.0, 85.0)] {
            let mut tris = 0;
            for (s, m) in &b.parts {
                tris += m.indices.len() / 3;
                for v in &m.vertices {
                    assert!(v.pos.iter().chain(&v.normal).chain(&v.uv).all(|c| c.is_finite()), "{n} {s:?}");
                    assert!(v.pos[2] > lo_z && v.pos[2] < hi_z, "{n} {s:?} {:?}", v.pos);
                }
            }
            assert!(tris > 50 && tris < 40_000, "{n}: {tris}");
        }
    }
}
