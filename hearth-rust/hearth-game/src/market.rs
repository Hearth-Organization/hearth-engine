//! A market: stalls under striped awnings with what they sell laid out on them, and what stands about between them
//! (barrels, crates, sacks, a cart, strings of flags). The woodwork is a `Building` like the houses'; the goods are
//! plain coloured shapes, gathered by colour so a whole market is a few dozen draws. Our own designs.

use crate::grand::{bar, lantern, patch, rnd};
use crate::town::{Builder, Building, Surface};
use glam::{Quat, Vec3};
use hearth_render::{MeshData, Vertex};
use std::collections::BTreeMap;
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use Surface::{Awning, Door, Iron, Timber};

/// Coloured shapes, one mesh a colour (sRGB, 0 to 255).
#[derive(Clone, Default)]
pub struct Goods(pub BTreeMap<[u8; 3], MeshData>);

type Colour = [u8; 3];

impl Goods {
    /// Rings of points joined into a skin: `rings` of `n` points each, normals pointing out.
    fn skin(&mut self, c: Colour, rings: &[Vec<(Vec3, Vec3)>]) {
        let m = self.0.entry(c).or_default();
        let n = rings[0].len() as u32;
        let base = m.vertices.len() as u32;
        for r in rings {
            m.vertices.extend(r.iter().map(|(p, d)| Vertex { pos: (*p).into(), normal: d.normalize_or(Vec3::Z).into(), uv: [0.0, 0.0] }));
        }
        for i in 0..rings.len() as u32 - 1 {
            for j in 0..n {
                let (a, b) = (base + i * n + j, base + i * n + (j + 1) % n);
                m.indices.extend([a, b, a + n, b, b + n, a + n]);
            }
        }
    }

    /// Something turned on a lathe round `axis` from `at`: (how far along, how wide) from its foot to its top.
    fn turned(&mut self, c: Colour, at: Vec3, axis: Quat, line: &[(f32, f32)], n: usize) {
        let rings: Vec<Vec<(Vec3, Vec3)>> = (0..line.len())
            .map(|i| {
                let (a, b) = (line[i.saturating_sub(1)], line[(i + 1).min(line.len() - 1)]);
                let (dz, dr) = (b.0 - a.0, b.1 - a.1);
                (0..n)
                    .map(|j| {
                        let t = j as f32 / n as f32 * TAU;
                        let d = Vec3::new(t.cos(), t.sin(), 0.0);
                        (at + axis * (d * line[i].1 + Vec3::Z * line[i].0), axis * (d * dz.max(1e-4) - Vec3::Z * dr))
                    })
                    .collect()
            })
            .collect();
        self.skin(c, &rings);
    }

    fn ball(&mut self, c: Colour, at: Vec3, r: Vec3, turn: Quat) {
        let (rows, n) = (5, 8);
        let rings: Vec<Vec<(Vec3, Vec3)>> = (0..=rows)
            .map(|i| {
                let th = PI * (1.0 - i as f32 / rows as f32);
                (0..n)
                    .map(|j| {
                        let t = j as f32 / n as f32 * TAU;
                        let d = Vec3::new(th.sin() * t.cos(), th.sin() * t.sin(), th.cos());
                        (at + turn * (d * r), turn * (d / r))
                    })
                    .collect()
            })
            .collect();
        self.skin(c, &rings);
    }

    fn block(&mut self, c: Colour, at: Vec3, size: Vec3, turn: Quat) {
        let m = self.0.entry(c).or_default();
        for (n, u) in [(Vec3::X, Vec3::Y), (Vec3::NEG_X, Vec3::Z), (Vec3::Y, Vec3::Z), (Vec3::NEG_Y, Vec3::X), (Vec3::Z, Vec3::X), (Vec3::NEG_Z, Vec3::Y)] {
            let v = n.cross(u);
            let base = m.vertices.len() as u32;
            for (a, b) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                m.vertices.push(Vertex { pos: (at + turn * ((n + u * a + v * b) * size / 2.0)).into(), normal: (turn * n).into(), uv: [0.0, 0.0] });
            }
            m.indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }

    /// A flat cloth flag or leaf, seen from both sides.
    fn flat(&mut self, c: Colour, pts: &[Vec3]) {
        let m = self.0.entry(c).or_default();
        let n = (pts[1] - pts[0]).cross(pts[2] - pts[0]).normalize_or(Vec3::Y);
        for (n, turned) in [(n, false), (-n, true)] {
            let base = m.vertices.len() as u32;
            m.vertices.extend(pts.iter().map(|p| Vertex { pos: (*p + n * 0.002).into(), normal: n.into(), uv: [0.0, 0.0] }));
            for i in 1..pts.len() as u32 - 1 {
                m.indices.extend(if turned { [base, base + i + 1, base + i] } else { [base, base + i, base + i + 1] });
            }
        }
    }

    /// These, turned and moved, added to `to`.
    pub fn add_to(&self, to: &mut Goods, t: glam::Mat4) {
        for (c, m) in &self.0 {
            let dst = to.0.entry(*c).or_default();
            let base = dst.vertices.len() as u32;
            dst.vertices.extend(m.vertices.iter().map(|v| Vertex { pos: t.transform_point3(v.pos.into()).into(), normal: t.transform_vector3(v.normal.into()).normalize_or(Vec3::Z).into(), uv: v.uv }));
            dst.indices.extend(m.indices.iter().map(|i| i + base));
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sells {
    Fruit,
    Bread,
    Cloth,
    Pots,
    Flowers,
    Arms,
    Potions,
    Fish,
}

impl Sells {
    pub const ALL: [Sells; 8] = [Sells::Fruit, Sells::Bread, Sells::Cloth, Sells::Pots, Sells::Flowers, Sells::Arms, Sells::Potions, Sells::Fish];
}

/// Something with its woodwork and its goods.
pub struct Made {
    pub wood: Building,
    pub goods: Goods,
}

const WOOD: Colour = [150, 104, 62];
const DARK_WOOD: Colour = [104, 68, 40];
const STRAW: Colour = [226, 196, 118];
const LEAF: Colour = [86, 142, 58];

/// How wide and deep a stall is (metres).
pub const WIDE: f32 = 3.1;
pub const DEEP: f32 = 1.9;
/// Where a stall's lantern hangs.
pub const LIGHT: Vec3 = Vec3::new(1.15, -0.75, 1.95);

/// A stall, its counter's front along -Y at y = -0.95, the seller's side behind.
pub fn stall(seed: u64, sells: Sells) -> Made {
    let mut s = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut board = Builder::new();
    let b = &mut board;
    let mut g = Goods::default();
    let (hw, hd) = (WIDE / 2.0, DEEP / 2.0);
    let (low, high) = (2.12 + rnd(&mut s) * 0.12, 2.72 + rnd(&mut s) * 0.15);
    // four posts, the back ones taller; braces up to the rails
    for x in [-hw, hw] {
        bar(b, Timber, Vec3::new(x, -hd, -0.4), Vec3::new(x, -hd, low), 0.11);
        bar(b, Timber, Vec3::new(x, hd, -0.4), Vec3::new(x, hd, high), 0.11);
        bar(b, Timber, Vec3::new(x, -hd - 0.3, low - 0.09), Vec3::new(x, hd + 0.08, high + 0.02), 0.075);
        let inn = -x.signum() * 0.42;
        bar(b, Timber, Vec3::new(x, -hd, low - 0.5), Vec3::new(x + inn, -hd, low - 0.05), 0.06);
        bar(b, Timber, Vec3::new(x, hd, high - 0.5), Vec3::new(x + inn, hd, high - 0.05), 0.06);
    }
    bar(b, Timber, Vec3::new(-hw - 0.1, -hd, low), Vec3::new(hw + 0.1, -hd, low), 0.085);
    bar(b, Timber, Vec3::new(-hw - 0.1, hd, high), Vec3::new(hw + 0.1, hd, high), 0.085);
    // the counter: a plank top on a boarded front, a lower shelf inside
    let top = 0.94;
    b.boxr(Door, Vec3::new(0.0, -hd + 0.28, top - 0.03), Vec3::new(WIDE + 0.16, 0.86, 0.06), Quat::IDENTITY);
    b.boxr(Door, Vec3::new(0.0, -hd + 0.02, top / 2.0 - 0.02), Vec3::new(WIDE - 0.1, 0.04, top - 0.1), Quat::IDENTITY);
    bar(b, Timber, Vec3::new(-hw, -hd - 0.02, 0.12), Vec3::new(hw, -hd - 0.02, 0.12), 0.07);
    bar(b, Timber, Vec3::new(-hw, -hd - 0.02, top - 0.12), Vec3::new(hw, -hd - 0.02, top - 0.12), 0.07);
    // shelves along the back
    for z in [0.55f32, 1.15, 1.72] {
        b.boxr(Door, Vec3::new(0.0, hd - 0.12, z), Vec3::new(WIDE - 0.12, 0.34, 0.04), Quat::IDENTITY);
    }
    b.boxr(Door, Vec3::new(0.0, hd + 0.05, 1.0), Vec3::new(WIDE - 0.08, 0.03, 1.9), Quat::IDENTITY);
    awning(b, hw + 0.16, Vec3::new(0.0, hd + 0.16, high + 0.08), Vec3::new(0.0, -hd - 0.62, low - 0.06), &mut s);
    // its lantern, on a hook from the front rail
    lantern(b, LIGHT + Vec3::new(0.0, 0.0, -0.22), 0.36);
    bar(b, Iron, LIGHT + Vec3::Z * 0.12, Vec3::new(LIGHT.x, LIGHT.y, low - 0.05), 0.018);

    let shelf = |z: f32| Vec3::new(0.0, hd - 0.14, z + 0.02);
    match sells {
        Sells::Fruit => {
            // crates tipped toward the street, each heaped with one thing
            let kinds: [(Colour, Vec3); 6] = [([206, 44, 38], Vec3::new(0.05, 0.05, 0.046)), ([238, 142, 36], Vec3::splat(0.05)), ([246, 210, 66], Vec3::new(0.062, 0.044, 0.044)), ([138, 180, 62], Vec3::new(0.045, 0.045, 0.058)), ([116, 48, 108], Vec3::new(0.038, 0.038, 0.042)), ([226, 92, 58], Vec3::splat(0.055))];
            let from = (rnd(&mut s) * 6.0) as usize;
            for k in 0..4 {
                let c = Vec3::new(-hw + 0.42 + k as f32 * 0.755, -hd + 0.2, top + 0.13);
                let tip = Quat::from_rotation_x(0.32);
                crate_box(&mut g, c, Vec3::new(0.66, 0.6, 0.2), tip);
                heap(&mut g, &mut s, kinds[(from + k) % 6], c, tip, Vec3::new(0.29, 0.26, 0.09));
            }
            for k in 0..3 {
                let c = shelf(1.15) + Vec3::new(-1.0 + k as f32, 0.0, 0.09);
                crate_box(&mut g, c, Vec3::new(0.7, 0.3, 0.16), Quat::IDENTITY);
                heap(&mut g, &mut s, kinds[(from + 4 + k) % 6], c, Quat::IDENTITY, Vec3::new(0.3, 0.11, 0.07));
            }
            // melons and pumpkins below and above
            for k in 0..5 {
                let r = 0.12 + rnd(&mut s) * 0.05;
                g.ball(if k % 2 == 0 { [92, 138, 56] } else { [232, 132, 40] }, shelf(1.72) + Vec3::new(-1.15 + k as f32 * 0.56, 0.0, r * 0.85), Vec3::new(r, r, r * 0.85), Quat::from_rotation_z(rnd(&mut s) * 3.0));
            }
        }
        Sells::Bread => {
            for k in 0..3 {
                let c = Vec3::new(-1.0 + k as f32 * 0.98, -hd + 0.22, top + 0.05);
                basket(&mut g, c, 0.36, 0.16);
                for i in 0..7 {
                    let a = i as f32 * 0.9;
                    let at = c + Vec3::new(a.cos() * 0.17 * (i % 3) as f32 / 1.6, a.sin() * 0.15 * (i % 3) as f32 / 1.6, 0.14 + 0.03 * (6 - i) as f32 / 2.0);
                    match k {
                        0 => loaf(&mut g, at, Vec3::new(0.12, 0.085, 0.07), a),
                        1 => g.ball([216, 164, 100], at, Vec3::new(0.075, 0.075, 0.055), Quat::IDENTITY),
                        _ => loaf(&mut g, at + Vec3::Z * 0.02, Vec3::new(0.3, 0.045, 0.04), a * 0.12 - 0.3),
                    }
                }
            }
            // cheeses, whole and cut
            for k in 0..4 {
                let c = shelf(1.15) + Vec3::new(-1.1 + k as f32 * 0.72, -0.02, 0.0);
                let col: Colour = [[242, 200, 92], [232, 168, 64], [246, 226, 160], [206, 74, 52]][k];
                for z in 0..1 + k % 2 {
                    g.turned(col, c + Vec3::Z * z as f32 * 0.12, Quat::IDENTITY, &[(0.0, 0.0), (0.0, 0.15), (0.02, 0.165), (0.09, 0.165), (0.11, 0.15), (0.11, 0.0)], 14);
                }
            }
            for k in 0..6 {
                loaf(&mut g, shelf(1.72) + Vec3::new(-1.2 + k as f32 * 0.47, 0.0, 0.08), Vec3::new(0.18, 0.11, 0.09), 0.15 * (k as f32 - 2.0));
            }
        }
        Sells::Cloth => {
            let dyes: [Colour; 8] = [[186, 44, 58], [44, 82, 160], [228, 178, 62], [70, 132, 96], [132, 66, 140], [236, 226, 206], [214, 112, 58], [60, 146, 160]];
            // rolls stacked on the counter and the shelves
            for (row, z, y) in [(5, top + 0.07, -hd + 0.12), (4, top + 0.19, -hd + 0.12), (5, top + 0.07, -hd + 0.5)] {
                for k in 0..row {
                    let c = dyes[(k * 3 + row + (rnd(&mut s) * 8.0) as usize) % 8];
                    let at = Vec3::new(-hw + 0.25 + k as f32 * 0.54 + (5 - row) as f32 * 0.27, y - 0.16, z);
                    g.turned(c, at, Quat::from_rotation_x(-FRAC_PI_2), &[(0.0, 0.0), (0.0, 0.066), (0.36, 0.066), (0.36, 0.0)], 12);
                    g.turned(STRAW, at - Vec3::Y * 0.012, Quat::from_rotation_x(-FRAC_PI_2), &[(0.0, 0.0), (0.0, 0.02), (0.386, 0.02), (0.386, 0.0)], 8);
                }
            }
            for z in [1.15f32, 1.72] {
                for k in 0..6 {
                    for i in 0..3 {
                        let c = dyes[(k + i * 3 + (z * 7.0) as usize) % 8];
                        g.block(c, shelf(z) + Vec3::new(-1.22 + k as f32 * 0.48, 0.0, 0.03 + i as f32 * 0.058), Vec3::new(0.38, 0.27, 0.052), Quat::from_rotation_z((rnd(&mut s) - 0.5) * 0.12));
                    }
                }
            }
            // lengths hanging from the front rail
            for k in 0..3 {
                let x = -hw + 0.34 + k as f32 * 0.5;
                drape(&mut g, dyes[(k * 2 + 1) % 8], Vec3::new(x, -hd - 0.02, low - 0.06), 0.4, 0.8 + rnd(&mut s) * 0.25);
            }
        }
        Sells::Pots => {
            let glazes: [Colour; 6] = [[196, 104, 62], [62, 104, 150], [226, 214, 190], [92, 128, 92], [150, 68, 50], [70, 70, 84]];
            for k in 0..6 {
                pot(&mut g, glazes[k], Vec3::new(-hw + 0.3 + k as f32 * 0.5, -hd + 0.2 + (k % 2) as f32 * 0.16, top), 0.2 + rnd(&mut s) * 0.14, k);
            }
            for (i, z) in [0.55f32, 1.15, 1.72].into_iter().enumerate() {
                for k in 0..7 {
                    pot(&mut g, glazes[(k * 5 + i * 2) % 6], shelf(z) + Vec3::new(-1.25 + k as f32 * 0.42, 0.0, 0.0), 0.17 + rnd(&mut s) * 0.12, k + i);
                }
            }
            for x in [-hw - 0.32, hw + 0.36] {
                pot(&mut g, glazes[(rnd(&mut s) * 6.0) as usize % 6], Vec3::new(x, -hd + 0.15, 0.0), 0.62, 0);
            }
        }
        Sells::Flowers => {
            let petals: [Colour; 6] = [[238, 96, 132], [250, 206, 72], [246, 240, 236], [150, 98, 206], [230, 58, 62], [120, 156, 236]];
            for k in 0..5 {
                bucket(&mut g, &mut s, petals[k % 6], Vec3::new(-hw + 0.32 + k as f32 * 0.61, -hd + 0.2, top));
            }
            for k in 0..5 {
                bucket(&mut g, &mut s, petals[(k * 2 + 1) % 6], Vec3::new(-hw + 0.32 + k as f32 * 0.61, -hd - 0.32, 0.0));
            }
            for k in 0..5 {
                bucket(&mut g, &mut s, petals[(k * 5 + 2) % 6], shelf(1.15) + Vec3::new(-1.2 + k as f32 * 0.6, 0.0, 0.0));
            }
        }
        Sells::Arms => {
            // swords laid out on a red cloth, shields and axes on the back boards
            g.block([150, 36, 44], Vec3::new(0.0, -hd + 0.24, top + 0.006), Vec3::new(WIDE - 0.3, 0.78, 0.012), Quat::IDENTITY);
            g.block([150, 36, 44], Vec3::new(0.0, -hd - 0.155, top - 0.13), Vec3::new(WIDE - 0.3, 0.012, 0.28), Quat::IDENTITY);
            for k in 0..6 {
                sword(&mut g, Vec3::new(-hw + 0.36 + k as f32 * 0.47, -hd - 0.08, top + 0.03), Quat::from_rotation_z((rnd(&mut s) - 0.5) * 0.1), 0.62 + 0.1 * (k % 3) as f32);
            }
            for k in 0..4 {
                shield(&mut g, Vec3::new(-1.12 + k as f32 * 0.75, hd - 0.02, 1.5), [[52, 82, 150], [168, 42, 46], [66, 120, 84], [214, 176, 78]][k]);
            }
            for k in 0..4 {
                let at = shelf(0.55) + Vec3::new(-1.1 + k as f32 * 0.72, 0.0, 0.0);
                // helms: a dome, a brim, a nose guard
                g.turned([150, 156, 168], at, Quat::IDENTITY, &[(0.0, 0.145), (0.03, 0.15), (0.12, 0.135), (0.2, 0.09), (0.25, 0.02), (0.27, 0.0)], 12);
                g.block([116, 120, 132], at + Vec3::new(0.0, -0.145, 0.03), Vec3::new(0.03, 0.02, 0.16), Quat::IDENTITY);
            }
        }
        Sells::Potions => {
            let brews: [Colour; 6] = [[232, 58, 74], [70, 140, 238], [96, 208, 116], [240, 190, 66], [176, 92, 226], [80, 212, 214]];
            for k in 0..9 {
                bottle(&mut g, brews[(k * 5 + 1) % 6], Vec3::new(-hw + 0.24 + k as f32 * 0.33, -hd + 0.08 + (k % 2) as f32 * 0.2, top), 0.2 + 0.09 * rnd(&mut s), k % 3);
            }
            for (i, z) in [1.15f32, 1.72].into_iter().enumerate() {
                for k in 0..10 {
                    bottle(&mut g, brews[(k + i * 2) % 6], shelf(z) + Vec3::new(-1.3 + k as f32 * 0.29, 0.0, 0.0), 0.16 + 0.1 * rnd(&mut s), (k + i) % 3);
                }
            }
            // a big book and bundles of herbs hung to dry
            g.block([110, 52, 44], Vec3::new(0.95, -hd + 0.45, top + 0.05), Vec3::new(0.34, 0.26, 0.07), Quat::from_rotation_z(0.3));
            g.block([238, 226, 196], Vec3::new(0.95, -hd + 0.45, top + 0.05), Vec3::new(0.325, 0.272, 0.05), Quat::from_rotation_z(0.3));
            for k in 0..5 {
                let at = Vec3::new(-hw + 0.35 + k as f32 * 0.38, -hd, low - 0.1);
                g.turned([[104, 142, 74], [150, 120, 170], [172, 156, 90]][k % 3], at, Quat::from_rotation_x(PI), &[(0.0, 0.015), (0.08, 0.02), (0.2, 0.07), (0.3, 0.05), (0.32, 0.0)], 8);
            }
        }
        Sells::Fish => {
            // a bed of ice in a long tray, fish in rows, more on hooks
            crate_box(&mut g, Vec3::new(0.0, -hd + 0.2, top + 0.09), Vec3::new(WIDE - 0.3, 0.74, 0.16), Quat::from_rotation_x(0.14));
            g.block([222, 238, 246], Vec3::new(0.0, -hd + 0.2, top + 0.115), Vec3::new(WIDE - 0.36, 0.68, 0.13), Quat::from_rotation_x(0.14));
            for k in 0..11 {
                let c: Colour = [[142, 166, 184], [226, 128, 104], [116, 142, 132]][k % 3];
                fish(&mut g, c, Vec3::new(-hw + 0.3 + k as f32 * 0.25, -hd + 0.2, top + 0.215), Quat::from_rotation_z(FRAC_PI_2 + 0.12) * Quat::from_rotation_x(FRAC_PI_2), 0.27 + 0.05 * rnd(&mut s));
            }
            for k in 0..5 {
                fish(&mut g, [142, 166, 184], Vec3::new(-hw + 0.4 + k as f32 * 0.36, -hd, low - 0.32), Quat::from_rotation_y(FRAC_PI_2), 0.22);
            }
            for k in 0..3 {
                bucketless_tub(&mut g, shelf(0.55) + Vec3::new(-1.0 + k as f32, 0.0, 0.0));
            }
        }
    }
    Made { wood: board.finish(), goods: g }
}

/// A striped cloth from the back rail down over the front, sagging between them, with a scalloped edge.
fn awning(b: &mut Builder, hw: f32, back: Vec3, front: Vec3, s: &mut u64) {
    let (across, down) = (10usize, 6usize);
    let sag = 0.07 + rnd(s) * 0.05;
    let at = |i: usize, j: usize| {
        let (u, v) = (i as f32 / across as f32 * 2.0 - 1.0, j as f32 / down as f32);
        let dip = (v * PI).sin() * sag + (1.0 - u * u) * 0.05 * v;
        back.lerp(front, v) + Vec3::X * u * hw - Vec3::Z * dip
    };
    let normal = |i: usize, j: usize| {
        let (a, c) = (at(i.min(across - 1) + 1, j) - at(i.min(across - 1), j), at(i, j.min(down - 1) + 1) - at(i, j.min(down - 1)));
        let n = a.cross(c).normalize();
        if n.z < 0.0 { -n } else { n }
    };
    let uv = |i: usize, j: usize| [i as f32 / across as f32 * hw * 2.0, j as f32 / down as f32 * (back - front).length()];
    for up in [1.0f32, -1.0] {
        let off = |n: Vec3| n * up * 0.012;
        for i in 0..across {
            for j in 0..down {
                let q = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
                patch(b, Awning, q.map(|(i, j)| at(i, j) + off(normal(i, j))), q.map(|(i, j)| normal(i, j) * up), q.map(|(i, j)| uv(i, j)));
            }
            // the scallops
            let (l, r) = (at(i, down), at(i + 1, down));
            let len = (back - front).length();
            let (x0, x1) = (uv(i, 0)[0], uv(i + 1, 0)[0]);
            for k in 0..4 {
                let drop = |t: f32| 0.10 + 0.13 * (t * PI).sin().max(0.0).sqrt();
                let (t0, t1) = (k as f32 / 4.0, (k + 1) as f32 / 4.0);
                let (a, c) = (l.lerp(r, t0), l.lerp(r, t1));
                let n = Vec3::new(0.0, -up, 0.0);
                let o = n * 0.012;
                patch(b, Awning, [a + o, c + o, c + o - Vec3::Z * drop(t1), a + o - Vec3::Z * drop(t0)], [n; 4], [[x0 + (x1 - x0) * t0, len], [x0 + (x1 - x0) * t1, len], [x0 + (x1 - x0) * t1, len + 0.2], [x0 + (x1 - x0) * t0, len + 0.2]]);
            }
        }
    }
}

/// An open slatted box.
fn crate_box(g: &mut Goods, c: Vec3, size: Vec3, turn: Quat) {
    let h = size / 2.0;
    let mut put = |at: Vec3, s: Vec3, col: Colour| g.block(col, c + turn * at, s, turn);
    put(Vec3::new(0.0, 0.0, -h.z), Vec3::new(size.x, size.y, 0.015), DARK_WOOD);
    let slats = if size.z > 0.3 { 4 } else { 2 };
    for k in 0..slats {
        let z = -h.z + size.z * (k as f32 + 0.5) / slats as f32;
        let t = size.z / slats as f32 * 0.8;
        for y in [-h.y, h.y] {
            put(Vec3::new(0.0, y, z), Vec3::new(size.x, 0.016, t), WOOD);
        }
        for x in [-h.x, h.x] {
            put(Vec3::new(x, 0.0, z), Vec3::new(0.016, size.y, t), WOOD);
        }
    }
    for (x, y) in [(-h.x, -h.y), (h.x, -h.y), (h.x, h.y), (-h.x, h.y)] {
        put(Vec3::new(x * 0.96, y * 0.94, 0.0), Vec3::new(0.035, 0.035, size.z + 0.015), DARK_WOOD);
    }
}

/// A heap of one kind of fruit in a box: `(colour, size)`, over `room` (half sizes).
fn heap(g: &mut Goods, s: &mut u64, (c, r): (Colour, Vec3), at: Vec3, turn: Quat, room: Vec3) {
    // something under them, so the heap has no holes
    g.block(c.map(|v| (v as f32 * 0.62) as u8), at + turn * Vec3::Z * (room.z * 0.2), Vec3::new(room.x * 2.0, room.y * 2.0, room.z), turn);
    let step = r.x.max(r.y) * 1.85;
    let (nx, ny) = (((room.x * 2.0) / step).max(1.0) as i32, ((room.y * 2.0) / step).max(1.0) as i32);
    for (up, less) in [(0, 0), (1, 1), (2, 2)] {
        for i in 0..nx - less {
            for j in 0..ny - less {
                let p = Vec3::new((i as f32 - (nx - less - 1) as f32 / 2.0) * step, (j as f32 - (ny - less - 1) as f32 / 2.0) * step, room.z * 0.75 + up as f32 * r.z * 1.35);
                // (its own shade, a few to a colour)
                let k = [1.0, 0.9, 1.08][(rnd(s) * 2.99) as usize];
                g.ball(c.map(|v| (v as f32 * k).min(255.0) as u8), at + turn * (p + Vec3::new(rnd(s) - 0.5, rnd(s) - 0.5, 0.0) * 0.012), r, turn * Quat::from_rotation_z(rnd(s) * 3.0));
            }
        }
    }
}

fn loaf(g: &mut Goods, at: Vec3, r: Vec3, turn: f32) {
    let q = Quat::from_rotation_z(turn);
    g.ball([202, 146, 88], at, r, q);
    let n = if r.x > 0.2 { 5 } else { 3 };
    for k in 0..n {
        let x = ((k as f32 + 0.5) / n as f32 * 2.0 - 1.0) * r.x * 0.7;
        let z = r.z * (1.0 - (x / r.x).powi(2)).sqrt();
        g.block([240, 216, 168], at + q * Vec3::new(x, 0.0, z * 0.97), Vec3::new(r.x * 0.09, r.y * 1.1, r.z * 0.12), q * Quat::from_rotation_z(0.5));
    }
}

/// A round wicker basket.
fn basket(g: &mut Goods, at: Vec3, r: f32, h: f32) {
    g.turned([166, 130, 86], at, Quat::IDENTITY, &[(0.0, 0.0), (0.0, r * 0.72), (h * 0.5, r * 0.9), (h, r), (h, r * 0.93), (h * 0.55, r * 0.8), (h * 0.5, 0.0)], 16);
    g.turned([128, 94, 58], at + Vec3::Z * (h - 0.012), Quat::IDENTITY, &[(0.0, r * 1.0), (0.012, r * 1.045), (0.024, r * 1.0)], 16);
}

/// A length of cloth hanging in folds.
fn drape(g: &mut Goods, c: Colour, top: Vec3, w: f32, h: f32) {
    let n = 6;
    for k in 0..n {
        let (a, b) = (k as f32 / n as f32 - 0.5, (k + 1) as f32 / n as f32 - 0.5);
        let f = |t: f32| Vec3::new(t * w, (t * 26.0).sin() * 0.018, 0.0);
        let (p, q) = (top + f(a), top + f(b));
        g.flat(c, &[p, q, q - Vec3::Z * h, p - Vec3::Z * h]);
    }
}

fn pot(g: &mut Goods, c: Colour, at: Vec3, h: f32, shape: usize) {
    let line: &[(f32, f32)] = match shape % 4 {
        0 => &[(0.0, 0.0), (0.0, 0.17), (0.2, 0.31), (0.45, 0.36), (0.7, 0.28), (0.86, 0.15), (0.95, 0.17), (1.0, 0.21), (1.0, 0.16), (0.9, 0.0)],
        1 => &[(0.0, 0.0), (0.0, 0.2), (0.1, 0.24), (0.55, 0.42), (0.6, 0.45), (0.6, 0.4), (0.4, 0.0)],
        2 => &[(0.0, 0.0), (0.0, 0.14), (0.25, 0.26), (0.5, 0.24), (0.75, 0.1), (0.92, 0.09), (1.0, 0.15), (1.0, 0.1), (0.9, 0.0)],
        _ => &[(0.0, 0.0), (0.0, 0.22), (0.35, 0.3), (0.62, 0.26), (0.7, 0.27), (0.72, 0.24), (0.8, 0.15), (0.84, 0.04), (0.9, 0.06), (0.94, 0.0)],
    };
    let line: Vec<(f32, f32)> = line.iter().map(|&(z, r)| (z * h, r * h)).collect();
    g.turned(c, at, Quat::IDENTITY, &line, 14);
    // a painted band
    let (z, r) = line[3];
    g.turned([238, 222, 184], at + Vec3::Z * (z - h * 0.02), Quat::IDENTITY, &[(0.0, r * 1.012), (h * 0.045, r * 1.016)], 14);
}

fn bottle(g: &mut Goods, c: Colour, at: Vec3, h: f32, shape: usize) {
    let line: &[(f32, f32)] = match shape {
        0 => &[(0.0, 0.0), (0.0, 0.2), (0.12, 0.33), (0.34, 0.36), (0.54, 0.22), (0.62, 0.1), (0.84, 0.09)],
        1 => &[(0.0, 0.0), (0.0, 0.2), (0.55, 0.2), (0.68, 0.09), (0.84, 0.09)],
        _ => &[(0.0, 0.0), (0.0, 0.36), (0.5, 0.12), (0.6, 0.09), (0.84, 0.09)],
    };
    let line: Vec<(f32, f32)> = line.iter().map(|&(z, r)| (z * h, r * h)).collect();
    g.turned(c, at, Quat::IDENTITY, &line, 10);
    g.turned([196, 150, 96], at + Vec3::Z * h * 0.84, Quat::IDENTITY, &[(0.0, h * 0.11), (h * 0.02, h * 0.115), (h * 0.16, h * 0.085), (h * 0.16, 0.0)], 8);
}

fn bucket(g: &mut Goods, s: &mut u64, petals: Colour, at: Vec3) {
    g.turned([128, 134, 142], at, Quat::IDENTITY, &[(0.0, 0.0), (0.0, 0.1), (0.24, 0.14), (0.25, 0.15), (0.25, 0.13), (0.2, 0.0)], 12);
    for k in 0..12 {
        let a = k as f32 * 2.4;
        let r = (k as f32 / 12.0).sqrt() * 0.17;
        let head = at + Vec3::new(a.cos() * r, a.sin() * r, 0.42 + rnd(s) * 0.1 - r * 0.4);
        let foot = at + Vec3::new(a.cos() * r * 0.4, a.sin() * r * 0.4, 0.2);
        let side = (head - foot).cross(Vec3::Z).normalize_or(Vec3::X) * 0.008;
        g.flat(LEAF, &[foot - side, foot + side, head + side, head - side]);
        let out = Vec3::new(a.cos(), a.sin(), 0.5).normalize();
        g.flat(LEAF, &[foot.lerp(head, 0.35), foot.lerp(head, 0.55) + out * 0.07 + side * 4.0, foot.lerp(head, 0.75) + out * 0.09]);
        // five petals round a yellow eye
        let up = (head - at).normalize();
        let turn = Quat::from_rotation_arc(Vec3::Z, up);
        for i in 0..5 {
            let b = i as f32 / 5.0 * TAU + a;
            let p = |r: f32, d: f32, z: f32| head + turn * Vec3::new((b + d).cos() * r, (b + d).sin() * r, z);
            g.flat(petals, &[head, p(0.036, -0.52, 0.012), p(0.052, 0.0, 0.018), p(0.036, 0.52, 0.012)]);
        }
        g.ball([250, 214, 90], head + up * 0.008, Vec3::splat(0.014), Quat::IDENTITY);
    }
}

fn sword(g: &mut Goods, at: Vec3, turn: Quat, len: f32) {
    // the blade away from the buyer, a ridge down its middle
    let p = |x: f32, y: f32, z: f32| at + turn * Vec3::new(x, y, z);
    for side in [-1.0f32, 1.0] {
        g.flat([206, 212, 222], &[p(0.0, 0.16, 0.012), p(side * 0.028, 0.16, 0.0), p(side * 0.024, len - 0.08, 0.0), p(0.0, len, 0.006)]);
    }
    g.block([212, 170, 76], p(0.0, 0.15, 0.005), Vec3::new(0.19, 0.026, 0.03), turn);
    g.block([92, 54, 40], p(0.0, 0.08, 0.005), Vec3::new(0.026, 0.13, 0.026), turn);
    g.ball([212, 170, 76], p(0.0, 0.005, 0.005), Vec3::splat(0.022), turn);
}

fn shield(g: &mut Goods, at: Vec3, c: Colour) {
    let edge: Vec<Vec3> = (0..14)
        .map(|k| {
            let t = k as f32 / 13.0;
            if t < 0.25 { Vec3::new(-0.24 + t * 1.92, 0.0, 0.26) } else { let a = (t - 0.25) / 0.75 * PI; Vec3::new(0.24 * a.cos() * (1.0 - 0.12 * a.sin()), 0.0, 0.26 - 0.62 * a.sin().max(0.0).powf(0.8)) }
        })
        .collect();
    for (scale, y, col) in [(1.0, 0.0, [196, 200, 210]), (0.88, -0.014, c)] {
        let mut pts: Vec<Vec3> = edge.iter().map(|p| at + *p * scale + Vec3::Y * y).collect();
        pts.reverse();
        // (fanned from the middle, bulging a little toward the street)
        let mid = at + Vec3::new(0.0, y - 0.06, -0.02);
        for k in 0..pts.len() {
            g.flat(col, &[mid, pts[k], pts[(k + 1) % pts.len()]]);
        }
    }
    g.ball([224, 184, 88], at + Vec3::new(0.0, -0.07, -0.02), Vec3::new(0.055, 0.03, 0.055), Quat::IDENTITY);
}

fn fish(g: &mut Goods, c: Colour, at: Vec3, turn: Quat, len: f32) {
    g.ball(c, at, Vec3::new(len, len * 0.13, len * 0.27), turn);
    let p = |x: f32, z: f32| at + turn * (Vec3::new(x, 0.0, z) * len);
    g.flat(c.map(|v| (v as f32 * 0.72) as u8), &[p(-0.85, 0.0), p(-1.3, 0.3), p(-1.18, 0.0), p(-1.3, -0.3)]);
    g.flat(c.map(|v| (v as f32 * 0.72) as u8), &[p(0.25, 0.22), p(-0.1, 0.42), p(-0.35, 0.2)]);
    for side in [-1.0f32, 1.0] {
        g.ball([26, 28, 34], at + turn * (Vec3::new(0.72, side * 0.085, 0.05) * len), Vec3::splat(len * 0.045), turn);
    }
}

fn bucketless_tub(g: &mut Goods, at: Vec3) {
    g.turned(WOOD, at, Quat::IDENTITY, &[(0.0, 0.0), (0.0, 0.15), (0.2, 0.17), (0.2, 0.15), (0.16, 0.0)], 14);
    g.turned([90, 92, 100], at + Vec3::Z * 0.05, Quat::IDENTITY, &[(0.0, 0.158), (0.025, 0.161)], 14);
}

/// A barrel standing on its end, about 3 ft tall.
pub fn barrel(goods: &mut Goods, at: Vec3, open: Option<Colour>) {
    let bulge = [(0.0, 0.0), (0.0, 0.25), (0.15, 0.292), (0.44, 0.318), (0.73, 0.292), (0.88, 0.25), (0.88, 0.225), (0.8, 0.22), (0.8, 0.0)];
    goods.turned(WOOD, at, Quat::IDENTITY, &bulge, 18);
    for (z, r) in [(0.1, 0.282), (0.25, 0.308), (0.6, 0.308), (0.75, 0.29)] {
        goods.turned([78, 80, 90], at + Vec3::Z * z, Quat::IDENTITY, &[(0.0, r), (0.045, r + 0.002)], 18);
    }
    if let Some(c) = open {
        let mut s = 0x51ED_u64;
        for k in 0..16 {
            let a = k as f32 * 2.4;
            let r = (k as f32 / 16.0).sqrt() * 0.19;
            goods.ball(c, at + Vec3::new(a.cos() * r, a.sin() * r, 0.86 + rnd(&mut s) * 0.02 + 0.05 * (1.0 - r * 5.0)), Vec3::splat(0.055), Quat::IDENTITY);
        }
    }
}

/// A stack of closed crates.
pub fn crates(goods: &mut Goods, seed: u64, at: Vec3) {
    let mut s = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    for (p, turn) in [(Vec3::new(0.0, 0.0, 0.3), 0.1), (Vec3::new(0.72, 0.08, 0.3), -0.15), (Vec3::new(0.3, 0.02, 0.92), 0.3)] {
        let q = Quat::from_rotation_z(turn + (rnd(&mut s) - 0.5) * 0.2);
        goods.block(DARK_WOOD, at + p, Vec3::splat(0.55), q);
        for n in [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y] {
            let u = Vec3::Z.cross(n);
            let turn_face = q * Quat::from_rotation_z(n.y.atan2(n.x));
            for k in 0..4 {
                goods.block(WOOD, at + p + q * (n * 0.282 + Vec3::Z * (-0.22 + k as f32 * 0.147)), Vec3::new(0.016, 0.58, 0.13), turn_face);
            }
            goods.block(DARK_WOOD, at + p + q * (n * 0.296 + u * 0.25), Vec3::new(0.018, 0.06, 0.58), turn_face);
            goods.block(DARK_WOOD, at + p + q * (n * 0.296 - u * 0.25), Vec3::new(0.018, 0.06, 0.58), turn_face);
        }
        for k in 0..4 {
            goods.block(WOOD, at + p + q * Vec3::new(0.0, -0.22 + k as f32 * 0.147, 0.285), Vec3::new(0.58, 0.13, 0.016), q);
        }
    }
}

/// Grain sacks leaning together, one open.
pub fn sacks(goods: &mut Goods, at: Vec3) {
    const HEMP: Colour = [204, 178, 132];
    for (p, lean, open) in [(Vec3::ZERO, 0.0, true), (Vec3::new(0.5, 0.1, 0.0), -0.12, false), (Vec3::new(0.2, 0.42, 0.0), 0.1, false)] {
        let q = Quat::from_rotation_y(lean);
        if open {
            goods.turned(HEMP, at + p, q, &[(0.0, 0.0), (0.0, 0.2), (0.12, 0.27), (0.34, 0.25), (0.5, 0.2), (0.56, 0.23), (0.54, 0.25), (0.5, 0.21), (0.46, 0.18)], 14);
            goods.ball(STRAW, at + p + q * Vec3::Z * 0.45, Vec3::new(0.19, 0.19, 0.1), q);
        } else {
            goods.turned(HEMP, at + p, q, &[(0.0, 0.0), (0.0, 0.2), (0.12, 0.27), (0.4, 0.25), (0.56, 0.12), (0.6, 0.06), (0.63, 0.06), (0.72, 0.13), (0.73, 0.0)], 14);
            goods.turned([120, 84, 52], at + p + q * Vec3::Z * 0.595, q, &[(0.0, 0.066), (0.04, 0.066)], 10);
        }
    }
}

/// A two-wheeled cart, its shafts toward -Y resting on the ground, loaded with hay and a few barrels' worth of goods.
pub fn cart(goods: &mut Goods) {
    let tilt = Quat::from_rotation_x(0.13);
    let bed = Vec3::new(0.0, 0.0, 0.82);
    let at = |p: Vec3| bed + tilt * p;
    goods.block(WOOD, at(Vec3::ZERO), Vec3::new(1.25, 2.1, 0.05), tilt);
    for x in [-0.62f32, 0.62] {
        for z in [0.14f32, 0.32] {
            goods.block(WOOD, at(Vec3::new(x * 1.03, 0.0, z)), Vec3::new(0.03, 2.1, 0.13), tilt);
        }
        for y in [-0.95f32, -0.32, 0.32, 0.95] {
            goods.block(DARK_WOOD, at(Vec3::new(x * 1.08, y, 0.2)), Vec3::new(0.05, 0.06, 0.5), tilt);
        }
        goods.block(DARK_WOOD, at(Vec3::new(x * 0.7, -1.75, -0.02)), Vec3::new(0.07, 1.9, 0.08), tilt);
        // the wheel: rim, hub and ten spokes
        let c = Vec3::new(x * 1.32, 0.1, 0.62);
        let axis = Quat::from_rotation_y(FRAC_PI_2);
        goods.turned(DARK_WOOD, c - Vec3::X * 0.035, axis, &[(0.0, 0.53), (0.0, 0.62), (0.07, 0.62), (0.07, 0.53), (0.0, 0.53)], 28);
        goods.turned([78, 80, 90], c - Vec3::X * 0.036, axis, &[(0.0, 0.62), (0.0, 0.632), (0.072, 0.632), (0.072, 0.62)], 28);
        goods.turned(DARK_WOOD, c - Vec3::X * 0.09, axis, &[(0.0, 0.0), (0.0, 0.07), (0.03, 0.1), (0.15, 0.1), (0.18, 0.07), (0.18, 0.0)], 12);
        for k in 0..10 {
            let a = k as f32 / 10.0 * TAU;
            goods.block(WOOD, c + Vec3::new(0.0, a.cos(), a.sin()) * 0.32, Vec3::new(0.04, 0.46, 0.05), Quat::from_rotation_x(a));
        }
    }
    goods.block(DARK_WOOD, Vec3::new(0.0, 0.1, 0.62), Vec3::new(1.6, 0.08, 0.08), Quat::IDENTITY);
    let mut s = 77u64;
    for k in 0..14 {
        let p = Vec3::new((rnd(&mut s) - 0.5) * 0.7, (rnd(&mut s) - 0.5) * 1.4, 0.18 + rnd(&mut s) * 0.22);
        goods.ball(if k % 3 == 0 { [206, 172, 92] } else { STRAW }, at(p), Vec3::new(0.3, 0.36, 0.19), tilt * Quat::from_rotation_z(rnd(&mut s) * 3.0));
    }
}

/// A string of little flags from `a` to `b`, sagging, in `colours` in turn.
pub fn flags(goods: &mut Goods, a: Vec3, b: Vec3, colours: &[Colour]) {
    let len = a.distance(b);
    let n = (len / 0.42).round().max(2.0) as usize;
    let sag = len * 0.055;
    let at = |t: f32| a.lerp(b, t) - Vec3::Z * (4.0 * t * (1.0 - t) * sag);
    for k in 0..n {
        let (p, q) = (at(k as f32 / n as f32), at((k + 1) as f32 / n as f32));
        let side = (q - p).cross(Vec3::Z).normalize_or(Vec3::X) * 0.008;
        goods.flat([92, 74, 58], &[p - side, q - side, q + side, p + side]);
        goods.flat([92, 74, 58], &[p - Vec3::Z * 0.008, q - Vec3::Z * 0.008, q + Vec3::Z * 0.008, p + Vec3::Z * 0.008]);
        let (l, r) = (p.lerp(q, 0.12), p.lerp(q, 0.88));
        let wind = side * (4.0 + 5.0 * (k as f32 * 1.7).sin());
        goods.flat(colours[k % colours.len()], &[l, r, (l + r) / 2.0 - Vec3::Z * 0.34 + wind]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_stall_is_sound_and_keeps_to_its_plot() {
        for (k, what) in Sells::ALL.into_iter().enumerate() {
            let m = stall(k as u64 + 3, what);
            let mut tris = 0;
            for mesh in m.wood.parts.iter().map(|(_, m)| m).chain(m.goods.0.values()) {
                assert!(mesh.indices.iter().all(|&i| (i as usize) < mesh.vertices.len()));
                tris += mesh.indices.len() / 3;
                for v in &mesh.vertices {
                    let (p, n) = (Vec3::from(v.pos), Vec3::from(v.normal));
                    assert!(p.is_finite() && (n.length() - 1.0).abs() < 0.02, "{what:?}: {p} {n}");
                    assert!(p.x.abs() < 2.3 && p.y.abs() < 1.8 && p.z > -0.5 && p.z < 3.2, "{what:?} sticks out at {p}");
                }
            }
            assert!(!m.goods.0.is_empty() && tris > 1500 && tris < 30_000, "{what:?}: {tris} triangles");
        }
    }

    #[test]
    fn round_goods_face_outward() {
        let mut g = Goods::default();
        g.ball([1, 2, 3], Vec3::new(5.0, 1.0, 2.0), Vec3::new(0.3, 0.2, 0.1), Quat::from_rotation_z(0.4));
        g.turned([4, 5, 6], Vec3::new(5.0, 1.0, 2.0), Quat::IDENTITY, &[(0.0, 0.1), (0.5, 0.2), (1.0, 0.1)], 12);
        g.block([7, 8, 9], Vec3::new(5.0, 1.0, 2.0), Vec3::splat(0.4), Quat::from_rotation_x(0.3));
        for (c, m) in &g.0 {
            let mid = if *c == [4, 5, 6] { Vec3::new(5.0, 1.0, 2.5) } else { Vec3::new(5.0, 1.0, 2.0) };
            for t in m.indices.chunks_exact(3) {
                let p = [t[0], t[1], t[2]].map(|i| Vec3::from(m.vertices[i as usize].pos));
                let n = (p[1] - p[0]).cross(p[2] - p[0]);
                assert!(n.length() < 1e-7 || n.dot((p[0] + p[1] + p[2]) / 3.0 - mid) > 0.0, "{c:?}: a face points inward");
            }
        }
    }
}
