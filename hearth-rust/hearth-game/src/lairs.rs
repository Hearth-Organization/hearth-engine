//! Where monsters live: stockades, war camps, diggings, reed villages, graveyards, webs, dens, hives, ruins, mushroom
//! rings, demon pits, wrecks, pools and dragons' hoards. Each is built whole from its seed, with the places its own
//! stand, sit and sleep.

pub mod eggs;

use crate::grand::{bar, poly, rnd};
use crate::landmarks::{dome, mine_mouth, wreck};
use crate::town::{Builder, Building, Surface};
use glam::{Quat, Vec3, vec3};
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Stockade,
    WarCamp,
    Diggings,
    Warren,
    Reeds,
    Graves,
    Web,
    Den,
    Hive,
    Ruin,
    Grove,
    Pit,
    Wreck,
    Pool,
    Hoard,
}

impl Kind {
    pub const ALL: [(&'static str, Kind); 15] = [("stockade", Kind::Stockade), ("warcamp", Kind::WarCamp), ("diggings", Kind::Diggings), ("warren", Kind::Warren), ("reeds", Kind::Reeds), ("graves", Kind::Graves), ("web", Kind::Web), ("den", Kind::Den), ("hive", Kind::Hive), ("ruin", Kind::Ruin), ("grove", Kind::Grove), ("pit", Kind::Pit), ("wreck", Kind::Wreck), ("pool", Kind::Pool), ("hoard", Kind::Hoard)];
    pub fn named(s: &str) -> Option<Kind> {
        Kind::ALL.iter().find(|k| k.0 == s).map(|k| k.1)
    }
}

/// A lair, its middle at the origin on flat ground, its way in to -Y.
pub struct Lair {
    pub building: Building,
    /// The colours its cloth, hides, webs and rocks are (linear), where they aren't the surface's own.
    pub tints: Vec<(Surface, [f32; 3])>,
    /// Where one may stand, and which way it looks (radians, 0 along +X).
    pub spots: Vec<(Vec3, f32)>,
    /// Its fires.
    pub fires: Vec<Vec3>,
    pub radius: f32,
}

struct Make {
    b: Builder,
    s: u64,
    spots: Vec<(Vec3, f32)>,
    fires: Vec<Vec3>,
}

/// The last `n` corners of a mesh all take their colour from one spot of the picture, `off` from the usual one.
fn plain(m: &mut hearth_render::MeshData, n: usize, off: f32) {
    let from = m.vertices.len() - n;
    m.vertices[from..].iter_mut().for_each(|v| v.uv = [SPOT[0] + off, SPOT[1] + off * 0.7]);
}
/// A spot in the middle of a stone, a tile or a pane, away from the lines between them.
const SPOT: [f32; 2] = [0.375, 0.125];
/// The brightest of a lit window: flames are all this.
const PANE: [f32; 2] = [0.75, 0.6875];

fn round(a: f32, r: f32) -> Vec3 {
    vec3(a.cos() * r, a.sin() * r, 0.0)
}

impl Make {
    fn r(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * rnd(&mut self.s)
    }

    /// A boulder: a ball knocked out of round, flat-sided.
    fn rock(&mut self, s: Surface, c: Vec3, size: Vec3, fine: u32) {
        let salt = (rnd(&mut self.s) * 9000.0) as i32;
        let bump = |d: Vec3| {
            let q = (d * 40.0).round().as_ivec3();
            let h = (q.x.wrapping_mul(73_856_093) ^ q.y.wrapping_mul(19_349_663) ^ q.z.wrapping_mul(83_492_791) ^ salt.wrapping_mul(49_979_687)) as u32;
            0.80 + 0.30 * ((h ^ (h >> 11)) % 1000) as f32 / 1000.0
        };
        let turn = Quat::from_rotation_z(self.r(0.0, TAU));
        let at = |d: Vec3| c + turn * (d * bump(d) * size);
        let n = fine as i32;
        for (sx, sy, sz) in [(1.0f32, 1.0f32, 1.0f32), (-1.0, 1.0, 1.0), (1.0, -1.0, 1.0), (-1.0, -1.0, 1.0), (1.0, 1.0, -1.0), (-1.0, 1.0, -1.0), (1.0, -1.0, -1.0), (-1.0, -1.0, -1.0)] {
            let p = |i: i32, j: i32| (vec3(i as f32 * sx, j as f32 * sy, (n - i - j) as f32 * sz)).normalize();
            for i in 0..n {
                for j in 0..n - i {
                    let mut tris = vec![[p(i, j), p(i + 1, j), p(i, j + 1)]];
                    if i + j < n - 1 {
                        tris.push([p(i + 1, j), p(i + 1, j + 1), p(i, j + 1)]);
                    }
                    for t in tris {
                        let [mut a, q, mut e] = t.map(at);
                        let mut m = (q - a).cross(e - a);
                        if m.dot((a + q + e) / 3.0 - c) < 0.0 {
                            std::mem::swap(&mut a, &mut e);
                            m = -m;
                        }
                        self.b.tri(s, a, q, e, m.normalize_or(Vec3::Z));
                        // (one spot of its picture to a face: each a shade of its own, no courses of masonry on it)
                        let k = (a.x * 91.7 + a.y * 57.3 + a.z * 33.1).fract().abs() - 0.5;
                        plain(self.b.mesh(s), 3, k * 0.06);
                    }
                }
            }
        }
    }

    /// A rounded peg: a log set in the ground, cut to a point.
    fn stake(&mut self, s: Surface, p: Vec3, r: f32, h: f32, point: f32) {
        self.b.cyl(s, p, r, h, 6, false);
        self.b.cone(s, p + Vec3::Z * h, r, point, 6);
    }

    /// A wall of sharpened logs all the way round, open to the south.
    fn palisade(&mut self, r: f32, h: f32, gap: f32) {
        let step = 0.46;
        let n = (TAU * r / step) as usize;
        for k in 0..n {
            let a = k as f32 / n as f32 * TAU - FRAC_PI_2;
            let off = (a + FRAC_PI_2).min(TAU - (a + FRAC_PI_2)) * r;
            if off < gap / 2.0 {
                continue;
            }
            let (q, tall, thick) = (r + self.r(-0.10, 0.10), h * self.r(0.88, 1.12), self.r(0.20, 0.25));
            self.stake(Surface::Timber, round(a, q) - Vec3::Z * 0.4, thick, tall + 0.4, 0.45);
        }
        // rails inside, and posts at the way in with a beam and skulls over it
        for z in [h * 0.35, h * 0.78] {
            let m = 40;
            for k in 0..m {
                let (a, c) = (k as f32 / m as f32 * TAU - FRAC_PI_2, (k + 1) as f32 / m as f32 * TAU - FRAC_PI_2);
                if (k as f32 + 0.5 - m as f32).abs().min(k as f32 + 0.5) * TAU * r / (m as f32) < gap / 2.0 + 0.6 {
                    continue;
                }
                bar(&mut self.b, Surface::Timber, round(a, r - 0.32) + Vec3::Z * z, round(c, r - 0.32) + Vec3::Z * z, 0.14);
            }
        }
        for s in [-1.0f32, 1.0] {
            self.stake(Surface::Timber, vec3(s * gap / 2.0, -r, -0.4), 0.34, h + 2.0, 0.7);
            self.torch(vec3(s * (gap / 2.0 + 0.9), -r - 0.7, 0.0), 2.3);
        }
        bar(&mut self.b, Surface::Timber, vec3(-gap / 2.0 - 0.7, -r, h + 0.9), vec3(gap / 2.0 + 0.7, -r, h + 1.1), 0.36);
        self.skull(vec3(0.0, -r - 0.25, h + 1.5), 0.42, -FRAC_PI_2, true);
        for x in [-1.0f32, 1.0] {
            self.skull(vec3(x * gap * 0.28, -r - 0.22, h + 1.3), 0.24, -FRAC_PI_2, false);
        }
        // stakes leaning out round the foot of it
        let m = (r * 1.1) as usize;
        for k in 0..m {
            let a = (k as f32 + 0.5) / m as f32 * TAU - FRAC_PI_2;
            if (a + FRAC_PI_2).min(TAU - (a + FRAC_PI_2)) * r > gap / 2.0 + 2.0 {
                let (p, q) = (round(a, r + 0.7) - Vec3::Z * 0.3, round(a, r + 2.3) + Vec3::Z * 1.15);
                bar(&mut self.b, Surface::Timber, p, q, 0.16);
                bar(&mut self.b, Surface::Timber, q, q + (q - p).normalize() * 0.5, 0.07);
            }
        }
    }

    fn skull(&mut self, c: Vec3, r: f32, yaw: f32, horned: bool) {
        let s = Surface::PaleStone;
        let (f, side) = (round(yaw, 1.0), round(yaw + FRAC_PI_2, 1.0));
        let was = self.b.mesh(s).vertices.len();
        dome(&mut self.b, s, c, r, 0.95, 10);
        self.b.cyl(s, c - Vec3::Z * r * 0.55, r * 0.90, r * 0.56, 10, false);
        self.b.boxr(s, c + f * r * 0.55 - Vec3::Z * r * 0.72, vec3(r * 0.8, r * 0.9, r * 0.5), Quat::from_rotation_z(yaw));
        for k in [-1.0f32, 1.0] {
            self.b.boxr(Surface::Glass, c + f * r * 0.86 + side * k * r * 0.38 + Vec3::Z * r * 0.05, vec3(r * 0.22, r * 0.42, r * 0.40), Quat::from_rotation_z(yaw + k * 0.3));
            if horned {
                let (p, q, e) = (c + side * k * r * 0.8 + Vec3::Z * r * 0.4, c + side * k * r * 1.9 + Vec3::Z * r * 0.8, c + side * k * r * 2.2 + Vec3::Z * r * 1.8);
                bar(&mut self.b, s, p, q, r * 0.36);
                bar(&mut self.b, s, q, e, r * 0.20);
            }
        }
        let m = self.b.mesh(s);
        let n = m.vertices.len() - was;
        plain(m, n, 0.0);
    }

    /// Tongues of flame.
    fn flame(&mut self, c: Vec3, r: f32, h: f32) {
        let was = self.b.mesh(Surface::LitGlass).vertices.len();
        for k in 0..6 {
            let a = k as f32 * 2.4;
            let q = if k == 0 { 0.0 } else { r * 0.55 };
            let (x, tall) = (self.r(0.55, 0.85), if k == 0 { h } else { h * self.r(0.45, 0.8) });
            self.b.cone(Surface::LitGlass, c + round(a, q), r * x, tall, 6);
        }
        self.b.mesh(Surface::LitGlass).vertices[was..].iter_mut().for_each(|v| v.uv = PANE);
    }

    fn torch(&mut self, p: Vec3, h: f32) {
        bar(&mut self.b, Surface::Timber, p - Vec3::Z * 0.2, p + Vec3::Z * h, 0.13);
        self.b.cyl(Surface::Iron, p + Vec3::Z * h, 0.17, 0.22, 8, true);
        self.flame(p + Vec3::Z * (h + 0.18), 0.16, 0.62);
    }

    /// A fire in a ring of stones with logs to sit on, and maybe a pot over it.
    fn fire(&mut self, c: Vec3, r: f32, pot: bool) {
        for k in 0..11 {
            let (a, z) = (k as f32 / 11.0 * TAU, self.r(0.24, 0.36) * r.max(0.8));
            self.rock(Surface::Stone, c + round(a, r) + Vec3::Z * 0.05, Vec3::splat(z), 2);
        }
        for k in 0..5 {
            let a = k as f32 / 5.0 * TAU;
            bar(&mut self.b, Surface::Timber, c + round(a, r * 0.8) + Vec3::Z * 0.05, c + Vec3::Z * r * 0.75, 0.17 * r.max(0.7));
        }
        self.flame(c + Vec3::Z * 0.12, r * 0.55, r * 1.7);
        self.fires.push(c);
        if pot {
            let top = c + Vec3::Z * r * 3.0;
            for k in 0..3 {
                bar(&mut self.b, Surface::Timber, c + round(k as f32 / 3.0 * TAU + 0.4, r * 1.5), top, 0.12);
            }
            bar(&mut self.b, Surface::Iron, top, c + Vec3::Z * r * 2.2, 0.04);
            self.b.cyl(Surface::Iron, c + Vec3::Z * r * 1.45, r * 0.62, r * 0.60, 14, false);
            dome(&mut self.b, Surface::Glass, c + Vec3::Z * r * 1.90, r * 0.56, 0.12, 12);
        }
        let seats = 5;
        for k in 0..seats {
            let a = k as f32 / seats as f32 * TAU + 0.9;
            let p = c + round(a, r * 2.9);
            let along = round(a + FRAC_PI_2, 0.85);
            if k % 2 == 0 {
                bar(&mut self.b, Surface::Timber, p - along + Vec3::Z * 0.2, p + along + Vec3::Z * 0.2, 0.40);
            }
            self.spots.push((c + round(a + 0.35, r * 2.9 + 0.8), a + 0.35 + PI));
        }
    }

    /// A hide stretched over poles tied at the top, its flap open toward `yaw`.
    fn tent(&mut self, c: Vec3, yaw: f32, r: f32, h: f32) {
        let n = 9;
        let top = c + Vec3::Z * h;
        for k in 0..n {
            let (a, e) = (yaw + (k as f32 - 0.5) / n as f32 * TAU, yaw + (k as f32 + 0.5) / n as f32 * TAU);
            let foot = c + round(a, r) - Vec3::Z * 0.1;
            let over = self.r(0.4, 0.9);
            bar(&mut self.b, Surface::Timber, foot, top + (top - foot).normalize() * over, 0.11);
            let (p, q) = (foot, c + round(e, r) - Vec3::Z * 0.1);
            let brow = top.lerp((p + q) / 2.0, 0.06);
            let sag = round((a + e) / 2.0, 0.10);
            if k == 0 {
                // the way in: the hide drawn back to either side, dark within
                let (u, v) = (p.lerp(top, 0.55), q.lerp(top, 0.55));
                poly(&mut self.b, Surface::Plaster, &[u, v, brow], round(yaw, 1.0));
                let deep = |x: Vec3| x.lerp(c + Vec3::Z * x.z, 0.14);
                poly(&mut self.b, Surface::Glass, &[deep(p), deep(q), deep(v), deep(u)], round(yaw, 1.0));
                poly(&mut self.b, Surface::Plaster, &[p, p.lerp(q, 0.26), u], round(yaw + 0.4, 1.0));
            } else {
                let m = [p.lerp(top, 0.5) - sag, q.lerp(top, 0.5) - sag];
                poly(&mut self.b, Surface::Plaster, &[p, q, m[1], m[0]], round((a + e) / 2.0, 1.0));
                poly(&mut self.b, Surface::Plaster, &[m[0], m[1], brow], round((a + e) / 2.0, 1.0) + Vec3::Z * 0.4);
            }
            // stones holding the hide down
            if k % 2 == 1 {
                self.rock(Surface::Stone, c + round(e, r + 0.12), vec3(0.24, 0.24, 0.18), 2);
            }
        }
        // a band of paint round it
        for k in 1..n {
            let (a, e) = (yaw + (k as f32 - 0.5) / n as f32 * TAU, yaw + (k as f32 + 0.5) / n as f32 * TAU);
            let at = |a: f32, t: f32| (c + round(a, r)).lerp(top, t) + round(a, 0.05);
            poly(&mut self.b, Surface::Shutter, &[at(a, 0.20), at(e, 0.20), at(e, 0.27), at(a, 0.27)], round((a + e) / 2.0, 1.0));
        }
        self.spots.push((c + round(yaw + 0.5, r + 1.3), yaw + 0.5));
    }

    /// A long hall of logs under hides, its door toward `yaw`.
    fn hall(&mut self, c: Vec3, yaw: f32, w: f32, d: f32, h: f32) {
        let (f, s) = (round(yaw, 1.0), round(yaw + FRAC_PI_2, 1.0));
        let at = |x: f32, y: f32, z: f32| c + s * x + f * y + Vec3::Z * z;
        for x in [-1.0f32, 1.0] {
            for k in 0..(d / 0.5) as usize {
                let y = -d / 2.0 + 0.25 + k as f32 * 0.5;
                self.b.cyl(Surface::Timber, at(x * w / 2.0, y, -0.3), 0.24, h * 0.55 + 0.3, 6, false);
            }
            // the roof, hides over rafters, down past the walls
            let (e0, e1, r0, r1) = (at(x * (w / 2.0 + 0.8), -d / 2.0 - 0.6, h * 0.42), at(x * (w / 2.0 + 0.8), d / 2.0 + 0.6, h * 0.42), at(0.0, -d / 2.0 - 0.6, h), at(0.0, d / 2.0 + 0.6, h));
            let up = s * x * h + Vec3::Z * w;
            poly(&mut self.b, Surface::Plaster, &[e0, e1, r1, r0], up);
            poly(&mut self.b, Surface::Plaster, &[e0, e1, r1, r0], -up);
            let m = (d / 1.6) as usize;
            for k in 0..=m {
                let t = k as f32 / m as f32;
                bar(&mut self.b, Surface::Timber, e0.lerp(e1, t) + Vec3::Z * 0.06, r0.lerp(r1, t) + (r0 - e0).normalize() * 0.9, 0.13);
            }
        }
        for y in [-1.0f32, 1.0] {
            let n = (w / 0.5) as usize;
            for k in 0..n {
                let x = -w / 2.0 + 0.25 + k as f32 * 0.5;
                if y > 0.0 && x.abs() < 0.9 {
                    continue;
                }
                self.b.cyl(Surface::Timber, at(x, y * d / 2.0, -0.3), 0.24, h * (1.0 - 0.58 * x.abs() / (w / 2.0)) - 0.1, 6, false);
            }
        }
        self.b.boxr(Surface::Glass, at(0.0, d / 2.0 - 0.15, 1.2), vec3(0.2, 1.8, 2.4), Quat::from_rotation_z(yaw));
        self.skull(at(0.0, d / 2.0 + 0.55, h * 0.72), 0.55, yaw, true);
        for x in [-1.0f32, 1.0] {
            self.torch(at(x * 1.6, d / 2.0 + 1.2, 0.0), 1.9);
            self.spots.push((at(x * 1.7, d / 2.0 + 2.2, 0.0), yaw));
            // cloth hung by the door
            let (p, q) = (at(x * (w / 2.0 - 0.1), d / 2.0 + 0.32, h * 0.45), at(x * (w / 2.0 - 1.0), d / 2.0 + 0.32, h * 0.62));
            poly(&mut self.b, Surface::Awning, &[p, q, q - Vec3::Z * 2.0, p - Vec3::Z * 1.7], f);
        }
    }

    /// A tower on four legs to watch from.
    fn tower(&mut self, c: Vec3, h: f32) {
        for (x, y) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            bar(&mut self.b, Surface::Timber, c + vec3(x * 1.6, y * 1.6, -0.3), c + vec3(x * 1.1, y * 1.1, h + 2.3), 0.22);
            let (p, q) = (c + vec3(x * 1.55, y * 1.55, 0.4), c + vec3(-y * 1.25, x * 1.25, h - 0.3));
            bar(&mut self.b, Surface::Timber, p, q, 0.12);
            let (p, q) = (c + vec3(x * 1.35, y * 1.35, h + 1.0), c + vec3(-y * 1.35, x * 1.35, h + 1.0));
            bar(&mut self.b, Surface::Timber, p, q, 0.12);
        }
        self.b.boxa(Surface::Door, c + vec3(-1.6, -1.6, h - 0.1), c + vec3(1.6, 1.6, h + 0.08));
        self.b.cone(Surface::Plaster, c + Vec3::Z * (h + 2.1), 2.3, 1.7, 7);
        for k in 0..(h / 0.45) as usize {
            let z = k as f32 * 0.45 + 0.3;
            self.b.boxa(Surface::Timber, c + vec3(-0.35, -1.75 + z / h * 0.3, z - 0.04), c + vec3(0.35, -1.65 + z / h * 0.3, z + 0.04));
        }
        self.spots.push((c + Vec3::Z * (h + 0.08), -FRAC_PI_2));
    }

    /// A post with a horned skull, feathers and rags.
    fn totem(&mut self, c: Vec3, h: f32, yaw: f32) {
        bar(&mut self.b, Surface::Timber, c - Vec3::Z * 0.3, c + Vec3::Z * h, 0.26);
        let side = round(yaw + FRAC_PI_2, 1.0);
        bar(&mut self.b, Surface::Timber, c + side * 1.0 + Vec3::Z * h * 0.66, c - side * 1.0 + Vec3::Z * h * 0.70, 0.15);
        self.skull(c + Vec3::Z * (h + 0.25), 0.40, yaw, true);
        for k in [-1.0f32, 1.0] {
            let p = c + side * k * 0.9 + Vec3::Z * h * 0.68 + round(yaw, 0.1);
            poly(&mut self.b, Surface::Awning, &[p, p - side * k * 0.45, p - side * k * 0.40 - Vec3::Z * 1.1, p - Vec3::Z * 0.8], round(yaw, 1.0));
            self.skull(c + side * k * 1.0 + Vec3::Z * (h * 0.68 - 0.1), 0.16, yaw, false);
        }
    }

    /// Boxes, barrels and sacks they've carried off.
    fn loot(&mut self, c: Vec3, n: usize) {
        for k in 0..n {
            let p = c + round(k as f32 * 2.4, 0.55 * (k as f32).sqrt());
            let turn = self.r(0.0, 1.5);
            match k % 4 {
                0 | 2 => {
                    let z = self.r(0.6, 0.95);
                    self.b.boxr(Surface::Door, p + Vec3::Z * z / 2.0, Vec3::splat(z), Quat::from_rotation_z(turn));
                    self.b.boxr(Surface::Timber, p + Vec3::Z * z * 0.96, vec3(z * 1.05, z * 1.05, 0.08), Quat::from_rotation_z(turn));
                }
                1 => {
                    self.b.cyl(Surface::Door, p, 0.36, 0.95, 12, true);
                    for z in [0.12f32, 0.74] {
                        self.b.cyl(Surface::Iron, p + Vec3::Z * z, 0.375, 0.09, 12, false);
                    }
                }
                _ => self.rock(Surface::Plaster, p + Vec3::Z * 0.3, vec3(0.42, 0.34, 0.42), 3),
            }
        }
    }

    fn cage(&mut self, c: Vec3) {
        self.b.boxa(Surface::Door, c + vec3(-1.1, -1.1, 0.0), c + vec3(1.1, 1.1, 0.15));
        self.b.boxa(Surface::Door, c + vec3(-1.1, -1.1, 2.0), c + vec3(1.1, 1.1, 2.15));
        for k in 0..6 {
            let t = -1.0 + k as f32 * 0.4;
            for (x, y) in [(t, -1.0), (t, 1.0), (-1.0, t), (1.0, t)] {
                bar(&mut self.b, Surface::Timber, c + vec3(x, y, 0.1), c + vec3(x, y, 2.05), 0.08);
            }
        }
    }

    /// The ribs and backbone of something great.
    fn bones(&mut self, c: Vec3, yaw: f32, long: f32) {
        let (f, s) = (round(yaw, 1.0), round(yaw + FRAC_PI_2, 1.0));
        let n = 7;
        for k in 0..=n * 2 {
            let y = (k as f32 / (n * 2) as f32 - 0.5) * long;
            self.b.boxr(Surface::PaleStone, c + f * y + Vec3::Z * 0.16, vec3(long / n as f32 * 0.36, 0.32, 0.34), Quat::from_rotation_z(yaw));
        }
        for k in 0..n {
            let t = k as f32 / (n - 1) as f32;
            let y = (t - 0.5) * long * 0.8;
            let r = long * 0.16 * (0.55 + 0.45 * (t * PI).sin());
            for x in [-1.0f32, 1.0] {
                let mut p = c + f * y + Vec3::Z * 0.2;
                for i in 1..=5 {
                    let a = i as f32 / 5.0 * 2.3;
                    let q = c + f * (y - 0.03 * long * a) + s * x * r * a.sin() * 1.25 + Vec3::Z * (0.2 + r * 1.2 * (1.0 - a.cos()));
                    bar(&mut self.b, Surface::PaleStone, p, q, 0.20 * (1.15 - i as f32 * 0.17) * (long / 6.0).min(1.6));
                    p = q;
                }
            }
        }
        self.skull(c + f * long * 0.62 + Vec3::Z * long * 0.06, long * 0.10, yaw, true);
    }

    /// A web between two posts, or rocks, or trees.
    fn web(&mut self, a: Vec3, b: Vec3, h: f32) {
        let c = (a + b) / 2.0 + Vec3::Z * h * 0.52;
        let w = a.distance(b) / 2.0;
        let u = (b - a).normalize();
        let n = 14;
        let rim = |k: usize| {
            let t = k as f32 / n as f32 * TAU;
            c + u * t.cos() * w * 0.98 + Vec3::Z * t.sin() * h * 0.50
        };
        for k in 0..n {
            bar(&mut self.b, Surface::Frame, c, rim(k), 0.035);
            for ring in 1..8 {
                let t = ring as f32 / 8.0;
                let (p, q) = (c.lerp(rim(k), t), c.lerp(rim((k + 1) % n), t));
                let m = p.lerp(q, 0.5).lerp(c, 0.05);
                bar(&mut self.b, Surface::Frame, p, m, 0.024);
                bar(&mut self.b, Surface::Frame, m, q, 0.024);
            }
        }
    }

    /// Eggs, or somebody wrapped up.
    fn silk(&mut self, c: Vec3, r: f32, hung: f32) {
        self.rock(Surface::Frame, c, vec3(r * 0.62, r * 0.62, r), 4);
        if hung > 0.0 {
            bar(&mut self.b, Surface::Frame, c + Vec3::Z * r * 0.8, c + Vec3::Z * (r + hung), 0.06);
        }
    }

    fn grave(&mut self, c: Vec3, yaw: f32, k: usize) {
        let tilt = Quat::from_rotation_z(yaw) * Quat::from_rotation_x(self.r(-0.14, 0.14)) * Quat::from_rotation_y(self.r(-0.16, 0.10));
        let s = Surface::Stone;
        match k % 4 {
            0 | 1 => {
                self.b.boxr(s, c + tilt * vec3(0.0, 0.0, 0.5), vec3(0.20, 0.85, 1.2), tilt);
                for i in 0..5 {
                    let y = (i as f32 - 2.0) * 0.17;
                    self.b.boxr(s, c + tilt * vec3(0.0, y, 1.10 + 0.13 * (1.0 - (y / 0.42).powi(2)).max(0.0).sqrt()), vec3(0.20, 0.17, 0.26), tilt);
                }
            }
            2 => {
                self.b.boxr(s, c + Vec3::Z * 0.2, vec3(0.9, 0.9, 0.5), tilt);
                self.b.boxr(s, c + tilt * vec3(0.0, 0.0, 1.2), vec3(0.42, 0.42, 1.8), tilt);
                self.b.cone(s, c + tilt * vec3(0.0, 0.0, 2.1), 0.30, 0.5, 4);
            }
            _ => self.b.boxr(s, c + Vec3::Z * 0.25, vec3(2.0, 0.95, 0.55), tilt),
        }
        // the mound
        self.rock(Surface::Timber, c + round(yaw, 1.2) - Vec3::Z * 0.18, vec3(1.15, 0.55, 0.42), 3);
    }

    /// A broken pillar.
    fn pillar(&mut self, c: Vec3, r: f32, h: f32) {
        self.b.boxa(Surface::PaleStone, c + vec3(-r * 1.4, -r * 1.4, -0.4), c + vec3(r * 1.4, r * 1.4, 0.35));
        self.b.cyl(Surface::PaleStone, c + Vec3::Z * 0.35, r, h, 14, true);
        for k in 0..3 {
            let a = k as f32 * 2.1 + h;
            self.rock(Surface::PaleStone, c + round(a, r * 0.45) + Vec3::Z * (h + 0.3), vec3(r * 0.5, r * 0.5, r * 0.6), 2);
        }
    }

    fn mushroom(&mut self, c: Vec3, h: f32, s: Surface) {
        let r = h * self.r(0.48, 0.70);
        self.b.cyl(Surface::Frame, c - Vec3::Z * 0.3, h * 0.12, h * 0.8 + 0.3, 12, false);
        self.b.cone(Surface::Frame, c - Vec3::Z * 0.1, h * 0.19, h * 0.4, 12);
        let top = c + Vec3::Z * h * 0.74;
        let was = self.b.mesh(s).vertices.len();
        dome(&mut self.b, s, top, r, 0.62, 22);
        let m = self.b.mesh(s);
        let n = m.vertices.len() - was;
        plain(m, n, 0.0);
        // its gills
        for k in 0..18 {
            let a = k as f32 / 18.0 * TAU;
            let (p, q) = (top + round(a, h * 0.12), top + round(a, r * 0.97));
            poly(&mut self.b, Surface::Frame, &[p - Vec3::Z * h * 0.10, q, top + round(a + TAU / 18.0, r * 0.97), top + round(a + TAU / 18.0, h * 0.12) - Vec3::Z * h * 0.10], -Vec3::Z);
        }
        for k in 0..7 {
            let (a, t) = (k as f32 * 2.4, 0.35 + 0.14 * k as f32);
            let p = top + vec3(a.cos() * t.sin() * r, a.sin() * t.sin() * r, t.cos() * r * 0.62);
            dome(&mut self.b, Surface::Frame, p - Vec3::Z * 0.04 * h, h * 0.075, 0.8, 8);
        }
    }

    /// A great dark horn out of the ground.
    fn spike(&mut self, c: Vec3, lean: Vec3, h: f32, s: Surface) {
        let mut p = c - Vec3::Z * 0.6;
        for k in 1..=7 {
            let t = k as f32 / 7.0;
            let q = c + Vec3::Z * h * t + lean * h * 0.5 * t * t;
            bar(&mut self.b, s, p, q + (q - p) * 0.06, h * 0.17 * (1.06 - t).max(0.04));
            p = q;
        }
    }

    /// Places to stand, scattered between the middle and `r`.
    fn scatter(&mut self, n: usize, r0: f32, r: f32) {
        for k in 0..n {
            let a = k as f32 * 2.4 + 0.7;
            let q = mixed(r0, r, ((k as f32 + 0.5) / n as f32).sqrt());
            let yaw = self.r(-PI, PI);
            self.spots.push((round(a, q), yaw));
        }
    }
}

fn mixed(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// A lair of a kind; `size` 1 is a common one's (some 60 to 80 feet across its yard), 2 a great one's.
pub fn lair(kind: Kind, seed: u64, size: f32) -> Lair {
    let mut m = Make { b: Builder::new(), s: seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1, spots: Vec::new(), fires: Vec::new() };
    let k = size.clamp(0.5, 3.0);
    let g = k.sqrt();
    let mut tints: HashMap<Surface, [f32; 3]> = HashMap::new();
    // hides, their paint, cloth: a few colours for each kind
    let hides = [[0.52f32, 0.36, 0.21], [0.42, 0.33, 0.25], [0.60, 0.46, 0.30], [0.36, 0.25, 0.17]];
    let paints = [[0.62f32, 0.10, 0.07], [0.10, 0.28, 0.45], [0.75, 0.48, 0.08], [0.16, 0.34, 0.12]];
    let (h, p) = (hides[(m.r(0.0, 3.99)) as usize], paints[(m.r(0.0, 3.99)) as usize]);
    tints.insert(Surface::Plaster, h);
    tints.insert(Surface::Shutter, p);
    tints.insert(Surface::Awning, p);
    // (holes and doorways: dark)
    tints.insert(Surface::Glass, [0.035, 0.03, 0.04]);
    let radius = match kind {
        Kind::Stockade | Kind::WarCamp | Kind::Warren => {
            let war = kind == Kind::WarCamp;
            let r = if war { 24.0 } else { 17.0 } * g;
            if kind != Kind::Warren {
                m.palisade(r, if war { 4.4 } else { 3.2 }, if war { 6.0 } else { 4.4 });
            }
            m.fire(vec3(0.0, -r * 0.12, 0.0), if war { 1.5 } else { 1.1 }, true);
            m.hall(vec3(0.0, r * 0.62, 0.0), -FRAC_PI_2, if war { 9.0 } else { 6.0 }, if war { 12.0 } else { 7.0 }, if war { 6.5 } else { 4.6 });
            let n = (if war { 7.0 } else { 6.0 } * g) as usize;
            for i in 0..n {
                let a = -FRAC_PI_2 + TAU * (i as f32 + 1.0) / (n as f32 + 1.0);
                if (a - FRAC_PI_2).abs() < if war { 0.55 } else { 0.62 } {
                    continue;
                }
                let (w, tall) = (m.r(2.0, 2.6) * if war { 1.25 } else { 1.0 }, m.r(3.2, 4.2) * if war { 1.25 } else { 1.0 });
                m.tent(round(a, r * 0.70), a + PI, w, tall);
            }
            if kind == Kind::Warren {
                // heaps of what others threw away, holes in the ground
                for i in 0..9 {
                    let p = round(i as f32 * 0.7 + 0.3, r * m.r(0.85, 1.1));
                    m.loot(p, 9);
                    m.rock(Surface::Timber, p + Vec3::Z * 0.1, vec3(2.4, 2.0, 1.0), 4);
                }
            } else {
                m.tower(vec3(-r * 0.42, -r * 0.72, 0.0), if war { 7.0 } else { 5.0 });
                if war {
                    m.tower(vec3(r * 0.42, -r * 0.72, 0.0), 7.0);
                }
            }
            m.totem(vec3(r * 0.24, -r * 0.42, 0.0), 3.4, -FRAC_PI_2);
            m.totem(vec3(-r * 0.24, -r * 0.42, 0.0), 3.0, -FRAC_PI_2);
            m.loot(vec3(r * 0.36, r * 0.36, 0.0), 10);
            m.cage(vec3(-r * 0.40, r * 0.30, 0.0));
            m.scatter(8, r * 0.25, r * 0.5);
            // the watch at the way in
            m.spots.extend([(vec3(-1.7, -r - 1.6, 0.0), -FRAC_PI_2), (vec3(1.7, -r - 1.6, 0.0), -FRAC_PI_2)]);
            r
        }
        Kind::Diggings => {
            let r = 17.0 * g;
            for (s, mesh) in mine_mouth(seed).parts {
                let to = m.b.mesh(s);
                let base = to.vertices.len() as u32;
                to.vertices.extend(mesh.vertices.iter().map(|v| hearth_render::Vertex { pos: [v.pos[0], v.pos[1] + r * 0.45, v.pos[2]], ..*v }));
                to.indices.extend(mesh.indices.iter().map(|i| i + base));
            }
            for i in 0..26 {
                let a = i as f32 / 25.0 * PI * 1.3 - 0.47;
                let z = m.r(2.2, 5.0) * g * (0.7 + 0.6 * a.sin().max(0.0));
                let q = vec3(a.cos() * r * 0.75, r * 0.55 + a.sin() * r * 0.52, 0.0);
                m.rock(Surface::Stone, q, vec3(z, z * 0.9, z * 1.05), 4);
            }
            for (x, y, z, q) in [(-4.6f32, 0.0f32, 1.4f32, 2.9f32), (4.7, 0.0, 1.5, 3.0), (-3.3, 0.2, 5.2, 2.4), (3.2, 0.2, 5.4, 2.5), (0.0, 0.8, 7.2, 3.6), (-4.0, 4.0, 7.0, 4.0), (4.0, 4.0, 7.2, 4.2), (0.0, 6.0, 8.0, 4.4)] {
                m.rock(Surface::Stone, vec3(x, r * 0.45 + y, z), vec3(q, q * 0.75, q * 0.85), 5);
            }
            m.fire(vec3(-r * 0.40, -r * 0.35, 0.0), 1.0, true);
            for (a, q) in [(-2.7f32, 0.85f32), (-1.9, 0.90), (-0.35, 0.80)] {
                m.tent(round(a, r * q), a + PI, 1.9, 2.8);
            }
            m.loot(vec3(r * 0.42, -r * 0.30, 0.0), 12);
            m.tower(vec3(r * 0.55, -r * 0.75, 0.0), 4.0);
            // heaps of ore, some of it gold
            for i in 0..14 {
                let p = vec3(r * 0.12, -r * 0.55, 0.0) + round(i as f32 * 2.4, 0.42 * (i as f32).sqrt());
                let z = m.r(0.30, 0.55);
                m.rock(if i % 4 == 0 { Surface::Gold } else { Surface::Stone }, p + Vec3::Z * 0.15, Vec3::splat(z), 2);
            }
            m.scatter(7, 3.0, r * 0.6);
            r
        }
        Kind::Reeds => {
            tints.insert(Surface::Plaster, [0.66, 0.56, 0.28]);
            let r = 18.0 * g;
            let n = (6.0 * g) as usize;
            for i in 0..n {
                let a = i as f32 / n as f32 * TAU + 0.5;
                let c = round(a, r * 0.72);
                let w = m.r(2.3, 3.0);
                for j in 0..6 {
                    let q = c + round(j as f32 / 6.0 * TAU, w * 0.85);
                    bar(&mut m.b, Surface::Timber, q - Vec3::Z * 0.5, q + Vec3::Z * 1.7, 0.20);
                }
                m.b.cyl(Surface::Door, c + Vec3::Z * 1.5, w * 1.12, 0.18, 14, true);
                m.b.cyl(Surface::Plaster, c + Vec3::Z * 1.68, w * 0.86, 1.9, 14, false);
                m.b.cone(Surface::Plaster, c + Vec3::Z * 3.4, w * 1.45, 2.8, 16);
                m.b.cone(Surface::Timber, c + Vec3::Z * 5.7, 0.30, 1.1, 6);
                let f = round(a + PI, 1.0);
                m.b.boxr(Surface::Glass, c + f * w * 0.84 + Vec3::Z * 2.5, vec3(0.16, 1.1, 1.6), Quat::from_rotation_z(a + PI));
                for j in 0..5 {
                    let t = j as f32 / 5.0;
                    m.b.boxr(Surface::Door, c + f * (w * 1.2 + 1.5 * t) + Vec3::Z * (1.5 - 1.4 * t), vec3(0.34, 1.0, 0.09), Quat::from_rotation_z(a + PI));
                }
                m.spots.push((c + f * (w + 2.6), a + PI));
            }
            m.fire(Vec3::ZERO, 1.2, true);
            for x in [-1.0f32, 1.0] {
                // racks of fish
                let c = vec3(x * r * 0.30, -r * 0.34, 0.0);
                for y in [-1.4f32, 1.4] {
                    bar(&mut m.b, Surface::Timber, c + vec3(0.0, y, -0.2), c + vec3(0.0, y, 1.9), 0.12);
                }
                bar(&mut m.b, Surface::Timber, c + vec3(0.0, -1.6, 1.8), c + vec3(0.0, 1.6, 1.8), 0.10);
                for j in 0..7 {
                    m.rock(Surface::Slate, c + vec3(0.0, -1.2 + j as f32 * 0.4, 1.35), vec3(0.07, 0.12, 0.34), 2);
                }
                m.totem(vec3(x * 3.2, -r, 0.0), 3.6, -FRAC_PI_2);
            }
            m.scatter(8, 4.0, r * 0.5);
            r
        }
        Kind::Graves => {
            let r = 18.0 * g;
            tints.insert(Surface::Timber, [0.20, 0.17, 0.15]);
            let mut j = 0;
            for row in 0..5 {
                for x in 0..7u32 {
                    let c = vec3((x as f32 - 3.0) * r * 0.25 + m.r(-0.5, 0.5), -r * 0.62 + row as f32 * r * 0.27, 0.0);
                    if c.length() > r * 0.92 || c.x.abs() < 1.6 || row == 4 && x.abs_diff(3) < 2 {
                        continue;
                    }
                    let y = -FRAC_PI_2 + m.r(-0.12, 0.12);
                    m.grave(c, y, j * 5 + row);
                    if j % 3 == 0 {
                        m.spots.push((c + vec3(1.2, -1.6, 0.0), y));
                    }
                    j += 1;
                }
            }
            // the crypt, a light on in it
            let c = vec3(0.0, r * 0.72, 0.0);
            m.b.boxa(Surface::Stone, c + vec3(-3.4, -2.6, -0.4), c + vec3(3.4, 3.2, 0.5));
            m.b.boxa(Surface::Stone, c + vec3(-2.7, -1.6, 0.5), c + vec3(2.7, 2.8, 4.0));
            m.b.boxa(Surface::LitGlass, c + vec3(-0.85, -1.66, 0.5), c + vec3(0.85, -1.4, 2.7));
            for i in 0..6 {
                m.b.boxa(Surface::Iron, c + vec3(-0.80 + i as f32 * 0.30, -1.74, 0.5), c + vec3(-0.74 + i as f32 * 0.30, -1.68, 2.7));
            }
            for x in [-1.0f32, 1.0] {
                m.b.cyl(Surface::Stone, c + vec3(x * 2.2, -2.1, 0.5), 0.32, 3.4, 12, false);
                poly(&mut m.b, Surface::Slate, &[c + vec3(x * 3.5, -2.7, 3.9), c + vec3(x * 3.5, 3.2, 3.9), c + vec3(0.0, 3.2, 6.0), c + vec3(0.0, -2.7, 6.0)], vec3(x, 0.0, 1.5));
                m.spots.push((c + vec3(x * 2.4, -4.2, 0.0), -FRAC_PI_2));
            }
            poly(&mut m.b, Surface::Stone, &[c + vec3(-3.4, -2.6, 3.9), c + vec3(3.4, -2.6, 3.9), c + vec3(0.0, -2.6, 5.9)], -Vec3::Y);
            m.skull(c + vec3(0.0, -2.75, 4.7), 0.42, -FRAC_PI_2, false);
            // an iron fence, some of it down
            let n = (TAU * r / 0.9) as usize;
            for i in 0..n {
                let a = i as f32 / n as f32 * TAU;
                if (a - 1.5 * PI).abs() * r < 2.4 || (i / 6) % 7 == 3 {
                    continue;
                }
                let p = round(a, r);
                m.stake(Surface::Iron, p, 0.045, 1.5, 0.22);
                let q = round((i + 1) as f32 / n as f32 * TAU, r);
                for z in [0.35f32, 1.25] {
                    bar(&mut m.b, Surface::Iron, p + Vec3::Z * z, q + Vec3::Z * z, 0.05);
                }
            }
            for i in 0..4 {
                m.dead_tree(round(i as f32 * 1.6 + 0.6, r * 0.86));
            }
            for x in [-1.0f32, 1.0] {
                m.b.boxa(Surface::Stone, vec3(x * 2.6 - 0.5, -r - 0.5, -0.4), vec3(x * 2.6 + 0.5, -r + 0.5, 2.6));
                crate::grand::lantern(&mut m.b, vec3(x * 2.6, -r, 2.7), 0.9);
            }
            m.scatter(6, 3.0, r * 0.7);
            r
        }
        Kind::Web => {
            let r = 15.0 * g;
            tints.insert(Surface::Timber, [0.24, 0.19, 0.20]);
            tints.insert(Surface::Frame, [0.80, 0.82, 0.88]);
            let n = 9;
            let posts: Vec<Vec3> = (0..n).map(|i| round(i as f32 / n as f32 * TAU + 0.3, r * m.r(0.72, 0.95))).collect();
            for (i, p) in posts.iter().enumerate() {
                if i % 3 == 0 {
                    let z = m.r(2.4, 3.6) * g;
                    m.rock(Surface::Stone, *p + Vec3::Z * z * 0.5, vec3(z * 0.6, z * 0.6, z * 1.3), 4);
                } else {
                    m.dead_tree(*p);
                }
            }
            for i in 0..n {
                if i != 6 {
                    let tall = m.r(4.5, 6.5);
                    m.web(posts[i], posts[(i + 1) % n], tall);
                }
            }
            for i in 0..11 {
                let p = vec3(0.0, r * 0.35, 0.0) + round(i as f32 * 2.4, 0.75 * (i as f32).sqrt());
                let z = m.r(0.5, 0.9);
                m.silk(p + Vec3::Z * z * 0.7, z, 0.0);
            }
            for p in posts.iter().step_by(2) {
                let c = *p * 0.80;
                m.silk(c + Vec3::Z * 3.0, 0.95, 2.2);
            }
            m.bones(vec3(-r * 0.35, -r * 0.30, 0.0), 0.5, 5.0);
            m.scatter(9, 2.0, r * 0.8);
            r
        }
        Kind::Den | Kind::Hoard => {
            let hoard = kind == Kind::Hoard;
            let r = if hoard { 24.0 } else { 14.0 } * g;
            // a horseshoe of rocks, highest at the back, a dark hole in it
            for i in 0..34 {
                let a = i as f32 / 33.0 * PI * 1.5 - PI * 0.25;
                let z = r * m.r(0.13, 0.22) * (0.75 + 0.75 * a.sin().max(0.0));
                let q = round(a, r * m.r(0.74, 0.92));
                m.rock(Surface::Stone, q + Vec3::Z * z * 0.2, vec3(z, z, z * 1.15), 4);
                if a.sin() > 0.55 {
                    m.rock(Surface::Stone, round(a, r * 0.95) + Vec3::Z * z * 1.3, vec3(z, z, z), 4);
                }
            }
            let c = vec3(0.0, r * 0.60, 0.0);
            m.b.cyl(Surface::Glass, c - Vec3::Z * 0.5, r * 0.16, r * 0.24, 14, true);
            for x in [-1.0f32, 1.0] {
                m.rock(Surface::Stone, c + vec3(x * r * 0.21, -r * 0.04, r * 0.10), vec3(r * 0.10, r * 0.12, r * 0.22), 4);
            }
            m.rock(Surface::Stone, c + vec3(0.0, 0.0, r * 0.30), vec3(r * 0.32, r * 0.20, r * 0.12), 5);
            m.bones(vec3(-r * 0.36, -r * 0.22, 0.0), 2.4, if hoard { 9.0 } else { 4.0 });
            m.bones(vec3(r * 0.40, -r * 0.40, 0.0), 0.9, if hoard { 7.0 } else { 3.2 });
            for i in 0..7 {
                let p = round(i as f32 * 2.4, r * 0.12 * (i as f32).sqrt()) + vec3(r * 0.1, -r * 0.1, 0.1);
                m.skull(p, 0.17, i as f32, false);
            }
            if hoard {
                // the gold it sleeps on
                m.rock(Surface::Gold, vec3(0.0, r * 0.16, -0.3), vec3(r * 0.36, r * 0.27, 2.0), 7);
                for i in 0..60 {
                    let p = vec3(0.0, r * 0.14, 0.1) + round(i as f32 * 2.4, r * 0.055 * (i as f32).sqrt());
                    let q = Quat::from_rotation_x(m.r(-0.5, 0.5));
                    m.b.boxr(Surface::Gold, p + Vec3::Z * 0.05, vec3(0.34, 0.34, 0.09), q);
                }
                m.loot(vec3(r * 0.34, r * 0.24, 0.0), 14);
                m.loot(vec3(-r * 0.34, r * 0.30, 0.0), 9);
                m.spots.push((vec3(0.0, r * 0.05, 1.2), -FRAC_PI_2));
            }
            m.scatter(9, r * 0.12, r * 0.66);
            r
        }
        Kind::Hive => {
            let r = 15.0 * g;
            tints.insert(Surface::Plaster, [0.62, 0.42, 0.20]);
            for i in 0..8 {
                let a = i as f32 / 8.0 * TAU + 0.2;
                let c = if i == 0 { vec3(0.0, r * 0.25, 0.0) } else { round(a, r * m.r(0.55, 0.88)) };
                let z = if i == 0 { 7.5 * g } else { m.r(2.2, 4.2) * g };
                // a mound of rings of mud
                for ring in 0..9 {
                    let t = ring as f32 / 9.0;
                    let w = z * 0.42 * (1.0 - t * 0.80);
                    let o = m.r(-0.06, 0.06) * z;
                    m.rock(Surface::Plaster, c + vec3(o, 0.0, z * t), vec3(w, w, z * 0.12), 4);
                }
                for j in 0..5 {
                    let (b, t) = (j as f32 * 2.4 - FRAC_PI_2, 0.10 + 0.16 * j as f32);
                    let w = z * 0.42 * (1.0 - t * 0.80);
                    let q = c + round(b, w * 0.86) + Vec3::Z * z * t;
                    dome(&mut m.b, Surface::Glass, q, z * 0.085, 1.0, 10);
                    m.b.cyl(Surface::Glass, q - Vec3::Z * z * 0.05, z * 0.085, z * 0.05, 10, false);
                }
                m.spots.push((c + round(-FRAC_PI_2, z * 0.42 + 1.4), -FRAC_PI_2));
            }
            for i in 0..12 {
                let p = vec3(0.0, -r * 0.35, 0.0) + round(i as f32 * 2.4, 0.6 * (i as f32).sqrt());
                m.rock(Surface::Frame, p + Vec3::Z * 0.25, vec3(0.28, 0.28, 0.45), 3);
            }
            m.scatter(12, 2.0, r * 0.95);
            r
        }
        Kind::Ruin => {
            let r = 17.0 * g;
            // a ring of pillars, some still carrying their stones, a cracked floor, an altar with a light in it
            m.b.cyl(Surface::PaleStone, Vec3::Z * -0.35, r * 0.84, 0.5, 40, true);
            m.b.cyl(Surface::PaleStone, Vec3::Z * 0.15, r * 0.34, 0.35, 28, true);
            let n = 12;
            let tall: Vec<f32> = (0..n).map(|i| if i % 5 < 3 { 5.6 } else { m.r(1.0, 4.2) }).collect();
            for i in 0..n {
                let p = round(i as f32 / n as f32 * TAU + 0.26, r * 0.70);
                m.pillar(p + Vec3::Z * 0.15, 0.55, tall[i]);
                if tall[i] > 5.0 && tall[(i + 1) % n] > 5.0 {
                    let q = round((i + 1) as f32 / n as f32 * TAU + 0.26, r * 0.70);
                    bar(&mut m.b, Surface::PaleStone, p + Vec3::Z * 6.6, q + Vec3::Z * 6.6, 0.95);
                }
                if tall[i] < 5.0 {
                    let a = i as f32 * 1.9;
                    let q = p * 1.25;
                    bar(&mut m.b, Surface::PaleStone, q + round(a, 1.5) + Vec3::Z * 0.4, q - round(a, 1.5) + Vec3::Z * 0.35, 0.95);
                }
            }
            m.b.boxa(Surface::PaleStone, vec3(-1.3, -0.8, 0.5), vec3(1.3, 0.8, 1.5));
            m.b.boxa(Surface::LitGlass, vec3(-0.35, -0.35, 2.1), vec3(0.35, 0.35, 2.8));
            for i in 0..16 {
                let (p, z) = (round(i as f32 * 2.4, r * m.r(0.4, 1.0)), m.r(0.3, 0.8));
                m.rock(Surface::PaleStone, p + Vec3::Z * z * 0.3, Vec3::splat(z), 2);
            }
            m.scatter(11, r * 0.16, r * 0.60);
            m.spots.iter_mut().for_each(|s| s.0.z = 0.16);
            r
        }
        Kind::Grove => {
            let r = 15.0 * g;
            let caps = [Surface::Terracotta, Surface::Shutter, Surface::Terracotta, Surface::Slate];
            let n = (15.0 * k) as usize;
            for i in 0..n {
                let a = i as f32 / n as f32 * TAU;
                let h = m.r(2.6, 6.8) * g;
                let q = m.r(0.80, 1.0);
                m.mushroom(round(a, r * q), h, caps[i % 4]);
            }
            for i in 0..26 {
                let (p, h) = (round(i as f32 * 2.4, r * m.r(0.30, 0.95)), m.r(0.4, 1.3));
                m.mushroom(p, h, caps[(i + 1) % 4]);
            }
            m.b.cyl(Surface::Door, Vec3::Z * -0.3, 1.5, 0.9, 14, true);
            m.scatter(11, 2.4, r * 0.66);
            r
        }
        Kind::Pit => {
            let r = 18.0 * g;
            tints.insert(Surface::Slate, [0.10, 0.07, 0.08]);
            tints.insert(Surface::Stone, [0.20, 0.13, 0.13]);
            let n = 14;
            for i in 0..n {
                let a = i as f32 / n as f32 * TAU + 0.11;
                if (a - 1.5 * PI).abs() < 0.25 {
                    continue;
                }
                let h = m.r(6.0, 10.0) * g;
                m.spike(round(a, r), -round(a, 1.0), h, Surface::Slate);
            }
            m.b.cyl(Surface::Stone, Vec3::Z * -0.4, r * 0.42, 0.75, 32, true);
            m.b.cyl(Surface::LitGlass, Vec3::Z * 0.3, r * 0.17, 0.09, 26, true);
            m.b.cyl(Surface::LitGlass, Vec3::Z * 0.1, r * 0.33, 0.27, 32, false);
            for i in 0..5 {
                // lines of a star, burning
                let (a, c) = (i as f32 / 5.0 * TAU + 0.31, (i + 2) as f32 / 5.0 * TAU + 0.31);
                bar(&mut m.b, Surface::LitGlass, round(a, r * 0.40) + Vec3::Z * 0.33, round(c, r * 0.40) + Vec3::Z * 0.33, 0.12);
                let p = round(a, r * 0.52);
                m.b.cyl(Surface::Iron, p, 0.16, 1.6, 8, false);
                m.b.cone(Surface::Iron, p + Vec3::Z * 0.0, 0.5, 0.5, 8);
                m.b.cyl(Surface::Iron, p + Vec3::Z * 1.6, 0.62, 0.35, 12, true);
                m.flame(p + Vec3::Z * 1.9, 0.46, 1.6);
                m.fires.push(p);
            }
            for i in 0..5 {
                let p = round(0.5 + i as f32 * 0.55, r * 0.74);
                m.skull(p + Vec3::Z * 0.4, m.s as f32 % 3.0 * 0.12 + 0.35, -FRAC_PI_2, true);
            }
            // a black throne
            let c = vec3(0.0, r * 0.62, 0.0);
            m.b.boxa(Surface::Slate, c + vec3(-2.6, -1.6, -0.3), c + vec3(2.6, 2.0, 0.8));
            m.b.boxa(Surface::Slate, c + vec3(-1.2, -0.6, 0.8), c + vec3(1.2, 1.2, 1.7));
            m.b.boxa(Surface::Slate, c + vec3(-1.2, 0.8, 1.7), c + vec3(1.2, 1.3, 4.4));
            for x in [-1.0f32, 1.0] {
                m.spike(c + vec3(x * 1.3, 1.1, 2.0), vec3(x * 0.5, 0.0, 0.0), 4.4, Surface::Slate);
            }
            m.scatter(10, r * 0.46, r * 0.86);
            r
        }
        Kind::Wreck => {
            let r = 16.0 * g;
            for (s, mesh) in wreck(seed, 24.0 * g).parts {
                let to = m.b.mesh(s);
                let base = to.vertices.len() as u32;
                to.vertices.extend(mesh.vertices.iter().map(|v| hearth_render::Vertex { pos: [v.pos[0], v.pos[1] + r * 0.40, v.pos[2] + 1.2], ..*v }));
                to.indices.extend(mesh.indices.iter().map(|i| i + base));
            }
            m.fire(vec3(0.0, -r * 0.35, 0.0), 1.0, false);
            m.loot(vec3(r * 0.35, -r * 0.20, 0.0), 14);
            m.loot(vec3(-r * 0.45, -r * 0.30, 0.0), 8);
            for i in 0..12 {
                let (p, z) = (round(i as f32 * 0.55, r * m.r(0.75, 1.0)), m.r(0.5, 1.5));
                m.rock(Surface::Stone, p, Vec3::splat(z), 3);
            }
            m.scatter(9, 3.0, r * 0.7);
            m.spots.retain(|s| s.0.y < r * 0.15);
            r
        }
        Kind::Pool => {
            let r = 12.0 * g;
            for i in 0..26 {
                let a = i as f32 / 26.0 * TAU;
                let z = m.r(0.5, 1.6);
                let q = m.r(0.82, 1.0);
                m.rock(Surface::Stone, round(a, r * q), vec3(z, z, z * 0.8), 3);
            }
            for i in 0..12 {
                let (p, h) = (round(i as f32 * 2.4, r * m.r(0.55, 0.95)), m.r(0.5, 1.6));
                m.mushroom(p, h, Surface::Shutter);
            }
            m.bones(vec3(r * 0.3, r * 0.3, 0.0), 1.0, 3.0);
            m.scatter(12, 0.5, r * 0.78);
            r
        }
    };
    if matches!(kind, Kind::Pit | Kind::Ruin) {
        // (what burns there is one light, not a window)
        m.b.mesh(Surface::LitGlass).vertices.iter_mut().for_each(|v| v.uv = PANE);
    }
    Lair { building: m.b.finish(), tints: tints.into_iter().collect(), spots: m.spots, fires: m.fires, radius }
}

impl Make {
    /// A bare black tree.
    fn dead_tree(&mut self, c: Vec3) {
        let h = self.r(4.5, 7.0);
        let mut p = c - Vec3::Z * 0.4;
        let lean = round(self.r(0.0, TAU), 0.5);
        for k in 1..=5 {
            let t = k as f32 / 5.0;
            let q = c + Vec3::Z * h * t + lean * (t * 5.0).sin() * 0.8;
            bar(&mut self.b, Surface::Timber, p, q, 0.55 * (1.12 - t));
            if k > 1 {
                for _ in 0..2 {
                    let d = (round(self.r(0.0, TAU), 1.0) + Vec3::Z * self.r(0.3, 0.9)).normalize();
                    let l = h * self.r(0.18, 0.36);
                    let e = q + d * l;
                    bar(&mut self.b, Surface::Timber, q, e, 0.17);
                    bar(&mut self.b, Surface::Timber, e, e + (d + Vec3::Z * 0.7).normalize() * l * 0.6, 0.08);
                    bar(&mut self.b, Surface::Timber, q.lerp(e, 0.6), q.lerp(e, 0.6) + (d.cross(Vec3::Z) + Vec3::Z * 0.6).normalize() * l * 0.5, 0.07);
                }
            }
            p = q;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_one_spot_is_no_line_between_stones() {
        let p = crate::town::Pictures::make(256);
        for (s, rgba) in &p.pictures {
            let at = |u: f32, v: f32| { let (x, y) = ((u.rem_euclid(1.0) * p.size as f32) as usize, (v.rem_euclid(1.0) * p.size as f32) as usize); let o = (y * p.size as usize + x) * 4; rgba[o] as f32 + rgba[o + 1] as f32 + rgba[o + 2] as f32 };
            let mean = (0..4096).map(|i| at((i % 64) as f32 / 64.0, (i / 64) as f32 / 64.0)).sum::<f32>() / 4096.0;
            let here = if *s == Surface::LitGlass { at(PANE[0], PANE[1]) } else { at(SPOT[0], SPOT[1]) };
            if matches!(s, Surface::Stone | Surface::LitGlass | Surface::PaleStone | Surface::Terracotta | Surface::Slate) {
                assert!(here > mean * 0.85, "{s:?}: the spot is dark");
            }
        }
    }

    #[test]
    fn every_lair_is_whole_with_room_for_its_own() {
        for (name, kind) in Kind::ALL {
            for size in [1.0f32, 2.0] {
                let l = lair(kind, 7, size);
                let tris: usize = l.building.parts.iter().map(|(_, m)| m.indices.len() / 3).sum();
                assert!(tris > 1000 && tris < 120_000, "{name}: {tris} triangles");
                assert!(l.spots.len() >= 6, "{name}: {} places", l.spots.len());
                assert!(l.building.parts.iter().flat_map(|(_, m)| &m.vertices).all(|v| v.pos.iter().chain(&v.normal).all(|c| c.is_finite())), "{name}");
                assert!(l.spots.iter().all(|s| s.0.truncate().length() < l.radius * 1.2 + 2.0), "{name}: someone's outside");
            }
        }
    }
}
