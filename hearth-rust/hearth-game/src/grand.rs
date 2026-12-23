//! Varenhold's great buildings, made from real parts like `town`'s houses and `landmarks`' castles but with far more
//! of them: a long river bridge on round arches, the city's gate between two huge round towers, and a white and gold
//! palace-cathedral on terraces, with a glowing rose window and a golden spire. Everything curved is really curved,
//! arches have their own wedge stones, windows their frames, balustrades turned balusters. Our own designs.
//!
//! Each is one `Building` (a mesh per surface). `Surface::LitGlass` should glow (`Surface::glows`).

use crate::town::{Builder, Building, Surface};
use glam::{Quat, Vec3};
use hearth_render::Vertex;
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use Surface::{Banner, Door, Glass, Gold, Iron, LitGlass, PaleStone, Slate, Stone};

#[path = "palaces.rs"]
pub mod palaces;
#[path = "harbor.rs"]
pub mod harbor;

pub(crate) fn rnd(seed: &mut u64) -> f32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    (*seed % 100_000) as f32 / 100_000.0
}

// ------------------------------------------------------------------------------------------------ the drawing board:
// flat and curved pieces laid out on a wall's own directions

/// A place to build from: `o`, with `u` running along a wall to the right as seen from outside, `n` straight out
/// of it, and z up.
#[derive(Clone, Copy)]
pub(crate) struct Fr {
    pub(crate) o: Vec3,
    pub(crate) u: Vec3,
    pub(crate) n: Vec3,
}

impl Fr {
    /// `ang` 0 faces -Y (u is +X); it turns with the counter-clockwise angle.
    pub(crate) fn new(o: Vec3, ang: f32) -> Fr {
        Fr { o, u: Vec3::new(ang.cos(), ang.sin(), 0.0), n: Vec3::new(ang.sin(), -ang.cos(), 0.0) }
    }
    /// Facing outward from a round wall's middle at compass angle `a`, `r` out.
    fn round(c: Vec3, a: f32, r: f32) -> Fr {
        Fr::new(c + Vec3::new(a.cos(), a.sin(), 0.0) * r, a + FRAC_PI_2)
    }
    pub(crate) fn p(&self, x: f32, d: f32, z: f32) -> Vec3 {
        self.o + self.u * x + self.n * d + Vec3::Z * z
    }
    fn at(&self, x: f32, d: f32, z: f32) -> Fr {
        Fr { o: self.p(x, d, z), ..*self }
    }
    fn ang(&self) -> f32 {
        self.u.y.atan2(self.u.x)
    }
}

/// A flat piece with any number of corners (convex), facing `want`; its picture by the metre, upright on walls and
/// running down roofs, so neighbouring pieces line up.
pub(crate) fn poly(b: &mut Builder, s: Surface, pts: &[Vec3], want: Vec3) {
    let mut n = Vec3::ZERO;
    for i in 1..pts.len() - 1 {
        n += (pts[i] - pts[0]).cross(pts[i + 1] - pts[0]);
    }
    if n.length_squared() < 1e-10 {
        return;
    }
    let n = n.normalize();
    let flip = n.dot(want) < 0.0;
    let n = if flip { -n } else { n };
    let t = if n.z.abs() > 0.97 { Vec3::X } else { Vec3::Z.cross(n).normalize() };
    let up = n.cross(t);
    let tile = s.tile();
    let m = b.mesh(s);
    let base = m.vertices.len() as u32;
    for p in pts {
        m.vertices.push(Vertex { pos: (*p).into(), normal: n.into(), uv: [p.dot(t) / tile, -p.dot(up) / tile] });
    }
    for i in 1..pts.len() as u32 - 1 {
        if flip { m.indices.extend([base, base + i + 1, base + i]) } else { m.indices.extend([base, base + i, base + i + 1]) }
    }
}

/// A four-cornered piece of a curved surface with its own normals and picture coordinates (in metres).
pub(crate) fn patch(b: &mut Builder, s: Surface, p: [Vec3; 4], n: [Vec3; 4], uv: [[f32; 2]; 4]) {
    let tile = s.tile();
    let face = (p[2] - p[0]).cross(p[3] - p[1]);
    let flip = face.dot(n[0] + n[1] + n[2] + n[3]) < 0.0;
    let m = b.mesh(s);
    let base = m.vertices.len() as u32;
    for i in 0..4 {
        m.vertices.push(Vertex { pos: p[i].into(), normal: n[i].into(), uv: [uv[i][0] / tile, uv[i][1] / tile] });
    }
    let q = if flip { [0, 2, 1, 0, 3, 2] } else { [0, 1, 2, 0, 2, 3] };
    m.indices.extend(q.map(|i| base + i));
}

/// Any six-sided block: its four bottom corners in a ring, then the four above them.
fn hexa(b: &mut Builder, s: Surface, c: [Vec3; 8]) {
    hexa_faces(b, s, c, false);
}

/// The same; `sunk` leaves out the first four corners' face, for a block whose foot is buried in what it stands on.
fn hexa_faces(b: &mut Builder, s: Surface, c: [Vec3; 8], sunk: bool) {
    let mid = c.iter().fold(Vec3::ZERO, |a, p| a + *p) / 8.0;
    for f in [[0, 1, 2, 3], [4, 5, 6, 7], [0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6], [3, 0, 4, 7]].into_iter().skip(sunk as usize) {
        let q = f.map(|i: usize| c[i]);
        let fm = (q[0] + q[1] + q[2] + q[3]) / 4.0;
        poly(b, s, &q, fm - mid);
    }
}

/// A block that is one single stone: like `hexa`, but its picture is a small patch of one place in the surface's
/// (picked by `k`), so no painted joints run across it and each has its own tint.
fn one_stone(b: &mut Builder, s: Surface, c: [Vec3; 8], k: f32) {
    let from = b.mesh(s).vertices.len();
    hexa_faces(b, s, c, true);
    one_tint(b, s, from, c[0], k);
}

/// Shrinks the pictures of everything added to `s` since vertex `from` to a small patch picked by `k`.
fn one_tint(b: &mut Builder, s: Surface, from: usize, about: Vec3, k: f32) {
    // the middle of one of the painted blocks (rows are a twelfth of the pale stone's picture, a quarter of the grey's)
    let rows = if s == Stone { 4.0 } else { 12.0 };
    let at = [(k * 7.13).fract(), ((k * 31.7).fract() * rows).floor() / rows + 0.5 / rows];
    for v in &mut b.mesh(s).vertices[from..] {
        let p = Vec3::from(v.pos) - about;
        v.uv = [at[0] + (p.x + p.y) * 0.015, at[1] - p.z * 0.015];
    }
}

/// A box on a wall's own directions: along x0..x1, out d0..d1, up z0..z1.
pub(crate) fn fbox(b: &mut Builder, s: Surface, f: &Fr, x: (f32, f32), d: (f32, f32), z: (f32, f32)) {
    let c = f.p((x.0 + x.1) / 2.0, (d.0 + d.1) / 2.0, (z.0 + z.1) / 2.0);
    b.boxr(s, c, Vec3::new((x.1 - x.0).abs(), (d.1 - d.0).abs(), (z.1 - z.0).abs()), Quat::from_rotation_z(f.ang()));
}

/// A straight square bar from `p` to `q`, `w` thick.
pub(crate) fn bar(b: &mut Builder, s: Surface, p: Vec3, q: Vec3, w: f32) {
    let d = (q - p).normalize();
    let side = if d.z.abs() > 0.98 { Vec3::X } else { Vec3::Z.cross(d).normalize() } * (w / 2.0);
    let up = d.cross(side).normalize() * (w / 2.0);
    hexa(b, s, [p - side - up, p + side - up, p + side + up, p - side + up, q - side - up, q + side - up, q + side + up, q - side + up]);
}

/// A shape turned on a lathe about an upright axis: `prof` is (radius, height) from the bottom up, `segs` sides.
/// `faceted` gives flat sides (a square or eight-sided pier), turned so a flat side faces -Y.
fn lathe(b: &mut Builder, s: Surface, c: Vec3, prof: &[(f32, f32)], segs: u32, faceted: bool) {
    let mut run = 0.0f32;
    let phase = if faceted { -FRAC_PI_2 - PI / segs as f32 } else { -FRAC_PI_2 };
    // (a faceted shape's radius is to its flat sides, like a square pier's half width)
    let grow = if faceted { 1.0 / (PI / segs as f32).cos() } else { 1.0 };
    let tile = s.tile();
    for w in prof.windows(2) {
        let ((r0, z0), (r1, z1)) = (w[0], w[1]);
        let (dr, dz) = (r1 - r0, z1 - z0);
        let len = (dr * dr + dz * dz).sqrt();
        if len < 1e-5 {
            continue;
        }
        let (nr, nz) = (dz / len, -dr / len);
        let around = ((r0.max(r1) * 0.75 + r0.min(r1) * 0.25) * TAU / tile).round().max(1.0) * tile;
        // walls keep their courses level with the walls beside them; slopes count down from the top
        let (v0, v1) = if dr.abs() < dz.abs() * 0.15 { (-(c.z + z0), -(c.z + z1)) } else { (-run, -(run + len)) };
        run += len;
        let m = b.mesh(s);
        let base = m.vertices.len() as u32;
        for k in 0..segs {
            let (a0, a1) = (phase + k as f32 / segs as f32 * TAU, phase + (k + 1) as f32 / segs as f32 * TAU);
            let am = (a0 + a1) / 2.0;
            for (a, r, z, v, kk) in [(a0, r0, z0, v0, k), (a1, r0, z0, v0, k + 1), (a1, r1, z1, v1, k + 1), (a0, r1, z1, v1, k)] {
                let na = if faceted { am } else { a };
                let p = c + Vec3::new(a.cos() * r * grow, a.sin() * r * grow, z);
                let n = Vec3::new(na.cos() * nr, na.sin() * nr, nz);
                m.vertices.push(Vertex { pos: p.into(), normal: n.into(), uv: [kk as f32 / segs as f32 * around / tile, v / tile] });
            }
            let i = base + k * 4;
            if r0 > 1e-4 {
                m.indices.extend([i, i + 1, i + 2]);
            }
            if r1 > 1e-4 {
                m.indices.extend([i, i + 2, i + 3]);
            }
        }
    }
}

/// A flat ring standing on a wall (a rose window's mouldings): inner and outer radius, from `d0` out to `d1`.
fn ring(b: &mut Builder, s: Surface, f: &Fr, cx: f32, cz: f32, r: (f32, f32), d: (f32, f32), segs: u32) {
    for k in 0..segs {
        let (a0, a1) = (k as f32 / segs as f32 * TAU, (k + 1) as f32 / segs as f32 * TAU);
        let at = |a: f32, r: f32, d: f32| f.p(cx + a.cos() * r, d, cz + a.sin() * r);
        let out = |a: f32| f.u * a.cos() + Vec3::Z * a.sin();
        poly(b, s, &[at(a0, r.0, d.1), at(a1, r.0, d.1), at(a1, r.1, d.1), at(a0, r.1, d.1)], f.n);
        for (rr, sign) in [(r.0, -1.0f32), (r.1, 1.0)] {
            if rr < 0.01 {
                continue;
            }
            let (u0, u1) = (a0 * rr, a1 * rr);
            patch(b, s, [at(a0, rr, d.0), at(a1, rr, d.0), at(a1, rr, d.1), at(a0, rr, d.1)], [out(a0) * sign, out(a1) * sign, out(a1) * sign, out(a0) * sign], [[u0, d.0], [u1, d.0], [u1, d.1], [u0, d.1]]);
        }
    }
}

/// An arch's line from its left foot over to its right one, `off` outside an opening `r` in half width: (x, z,
/// outward x, outward z). `k` 1 is a half circle, 2 a pointed arch as tall as an even triangle, more is sharper.
fn arch(r: f32, k: f32, off: f32, segs: u32) -> Vec<[f32; 4]> {
    let big = r * k;
    let c = big - r;
    let rad = big + off;
    let top = (c / rad).clamp(-1.0, 1.0).acos();
    let half = (segs / 2).max(1);
    let mut v = Vec::new();
    for i in 0..=half {
        let t = top * i as f32 / half as f32;
        v.push([c - rad * t.cos(), rad * t.sin(), -t.cos(), t.sin()]);
    }
    for i in (0..half).rev() {
        let p = v[i as usize];
        v.push([-p[0], p[1], -p[2], p[3]]);
    }
    v
}

fn arch_height(r: f32, k: f32) -> f32 {
    let big = r * k;
    (big * big - (big - r) * (big - r)).max(0.0).sqrt()
}

/// An opening in a wall: its middle, sill, where the arch springs from, half width and shape (see `arch`).
#[derive(Clone, Copy)]
struct Hole {
    x: f32,
    sill: f32,
    spring: f32,
    r: f32,
    k: f32,
    segs: u32,
}

/// A wall's face from x0..x1 and z0..z1 with an arched opening through it, and the opening's sides `depth` deep.
fn holed_wall(b: &mut Builder, s: Surface, f: &Fr, x: (f32, f32), z: (f32, f32), h: Hole, depth: f32) {
    holed_gable(b, s, f, x, z.0, |_| z.1, h, depth);
}

/// The same under a top that slopes (a gable's: straight from each end to the opening's middle).
#[allow(clippy::too_many_arguments)]
fn holed_gable(b: &mut Builder, s: Surface, f: &Fr, x: (f32, f32), z0: f32, top: impl Fn(f32) -> f32, h: Hole, depth: f32) {
    let n = f.n;
    for (x0, x1) in [(x.0, h.x - h.r), (h.x + h.r, x.1)] {
        if x1 - x0 > 1e-3 {
            poly(b, s, &[f.p(x0, 0.0, z0), f.p(x1, 0.0, z0), f.p(x1, 0.0, top(x1)), f.p(x0, 0.0, top(x0))], n);
        }
    }
    if h.sill - z0 > 1e-3 {
        poly(b, s, &[f.p(h.x - h.r, 0.0, z0), f.p(h.x + h.r, 0.0, z0), f.p(h.x + h.r, 0.0, h.sill), f.p(h.x - h.r, 0.0, h.sill)], n);
    }
    let a = arch(h.r, h.k, 0.0, h.segs);
    for w in a.windows(2) {
        let (p, q) = (w[0], w[1]);
        poly(b, s, &[f.p(h.x + p[0], 0.0, h.spring + p[1]), f.p(h.x + q[0], 0.0, h.spring + q[1]), f.p(h.x + q[0], 0.0, top(h.x + q[0])), f.p(h.x + p[0], 0.0, top(h.x + p[0]))], n);
    }
    soffit(b, s, f, h, -depth, 0.0);
}

/// The inside faces of an arched opening from `d0` out to `d1`: its sides, its curved underside, its sill.
fn soffit(b: &mut Builder, s: Surface, f: &Fr, h: Hole, d0: f32, d1: f32) {
    for side in [-1.0f32, 1.0] {
        let x = h.x + side * h.r;
        poly(b, s, &[f.p(x, d0, h.sill), f.p(x, d1, h.sill), f.p(x, d1, h.spring), f.p(x, d0, h.spring)], f.u * -side);
    }
    // (an opening down to the wall's foot is walked through: the ground is its floor)
    if h.sill.abs() > 1e-3 {
        poly(b, s, &[f.p(h.x - h.r, d0, h.sill), f.p(h.x + h.r, d0, h.sill), f.p(h.x + h.r, d1, h.sill), f.p(h.x - h.r, d1, h.sill)], Vec3::Z);
    }
    let a = arch(h.r, h.k, 0.0, h.segs);
    let mut run = 0.0;
    for w in a.windows(2) {
        let (p, q) = (w[0], w[1]);
        let len = ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2)).sqrt();
        let (np, nq) = (-(f.u * p[2] + Vec3::Z * p[3]), -(f.u * q[2] + Vec3::Z * q[3]));
        let at = |p: [f32; 4], d: f32| f.p(h.x + p[0], d, h.spring + p[1]);
        patch(b, s, [at(p, d0), at(q, d0), at(q, d1), at(p, d1)], [np, nq, nq, np], [[d0, run], [d0, run + len], [d1, run + len], [d1, run]]);
        run += len;
    }
}

/// Fills an arched opening with a flat pane (glass, a door), `d` out.
fn pane(b: &mut Builder, s: Surface, f: &Fr, h: Hole, d: f32) {
    let mut pts = vec![f.p(h.x - h.r, d, h.sill), f.p(h.x + h.r, d, h.sill)];
    for p in arch(h.r, h.k, 0.0, h.segs).iter().rev() {
        pts.push(f.p(h.x + p[0], d, h.spring + p[1]));
    }
    poly(b, s, &pts, f.n);
}

/// A moulding round an arched opening: `w` wide outside it, from `d0` out to `d1`, down its sides to the sill.
fn band(b: &mut Builder, s: Surface, f: &Fr, h: Hole, w: f32, d0: f32, d1: f32) {
    let (a, c) = (arch(h.r, h.k, 0.0, h.segs), arch(h.r, h.k, w, h.segs));
    let line = |v: Vec<[f32; 4]>, x: f32| {
        let mut l = vec![[-x, h.sill - h.spring, -1.0, 0.0]];
        l.extend(v);
        l.push([x, h.sill - h.spring, 1.0, 0.0]);
        l
    };
    let (a, c) = (line(a, h.r), line(c, h.r + w));
    let at = |p: [f32; 4], d: f32| f.p(h.x + p[0], d, h.spring + p[1]);
    let mut run = 0.0;
    for i in 0..a.len() - 1 {
        let (p, q, pp, qq) = (a[i], a[i + 1], c[i], c[i + 1]);
        poly(b, s, &[at(p, d1), at(q, d1), at(qq, d1), at(pp, d1)], f.n);
        let len = ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2)).sqrt();
        let dir = |p: [f32; 4]| f.u * p[2] + Vec3::Z * p[3];
        let (np, nq) = (dir(p), dir(q));
        let uv = [[d0, run], [d0, run + len], [d1, run + len], [d1, run]];
        patch(b, s, [at(p, d0), at(q, d0), at(q, d1), at(p, d1)], [-np, -nq, -nq, -np], uv);
        patch(b, s, [at(pp, d0), at(qq, d0), at(qq, d1), at(pp, d1)], [np, nq, nq, np], uv);
        run += len;
    }
}

/// The wedge stones round an arch: `n` of them (an odd number puts one at the top), `w` long, standing from `d0`
/// out to `d1`; every other one a little longer and prouder, the top one a keystone.
fn voussoirs(b: &mut Builder, s: Surface, f: &Fr, h: Hole, w: f32, d0: f32, d1: f32, n: u32) {
    let fine = 8;
    let line = arch(h.r, h.k, 0.0, n * fine);
    let last = line.len() - 1;
    for i in 0..n {
        let key = n % 2 == 1 && i == n / 2;
        let long = if key { 1.35 } else if i % 2 == 0 { 1.0 } else { 0.86 };
        let out = d1 + if key { 0.12 } else if i % 2 == 0 { 0.03 } else { 0.0 };
        // (a small gap each side is the joint)
        let gap = 0.03 / (PI * h.r / n as f32);
        let at = |t: f32| {
            let x = t * last as f32;
            let i = (x.floor() as usize).min(last - 1);
            let k = x - i as f32;
            let (p, q) = (line[i], line[i + 1]);
            [0, 1, 2, 3].map(|j| p[j] + (q[j] - p[j]) * k)
        };
        let (p, q) = (at((i as f32 + gap) / n as f32), at((i as f32 + 1.0 - gap) / n as f32));
        let v = |p: [f32; 4], o: f32, d: f32| f.p(h.x + p[0] + p[2] * o, d, h.spring + p[1] + p[3] * o);
        let l = w * long;
        one_stone(b, s, [v(p, -0.02, d0), v(q, -0.02, d0), v(q, l, d0), v(p, l, d0), v(p, -0.02, out), v(q, -0.02, out), v(q, l, out), v(p, l, out)], (i * 37 % 101) as f32 / 101.0 + h.x * 0.013);
    }
}

/// A tall lit window standing on a wall (`x`, sill `z`, width, height to the point): glass between deep stone
/// sides, a sill, and on wide ones uprights that part into small arches with a round light over them.
fn lancet(b: &mut Builder, f: &Fr, x: f32, z: f32, w: f32, h: f32, trim: Surface) {
    let r = w / 2.0;
    let k = 2.2;
    let hole = Hole { x, sill: z, spring: z + h - arch_height(r, k), r, k, segs: if w > 1.6 { 12 } else if w > 0.95 { 8 } else { 6 } };
    let t = (w * 0.16).clamp(0.12, 0.38);
    pane(b, LitGlass, f, hole, 0.05);
    band(b, trim, f, hole, t, -0.25, 0.12 + t * 0.9);
    fbox(b, trim, f, (x - r - t * 1.5, x + r + t * 1.5), (-0.2, 0.2 + t * 1.3), (z - t * 1.1, z));
    if w > 1.5 {
        let lights = if w > 3.2 { 3 } else { 2 };
        let lw = w / lights as f32;
        let m = (w * 0.045).clamp(0.07, 0.16);
        let sp = hole.spring - lw * 0.35;
        for i in 0..lights {
            let lx = x - r + (i as f32 + 0.5) * lw;
            let sub = Hole { x: lx, sill: z, spring: sp, r: lw / 2.0 - m, k: 1.6, segs: 6 };
            band(b, trim, f, sub, m, 0.05, 0.05 + m * 1.6);
        }
        // the round light where the big arch comes together
        let rr = r * 0.36;
        ring(b, trim, f, x, hole.spring + arch_height(r, k) * 0.42, (rr - m, rr + m * 0.4), (0.05, 0.05 + m * 1.6), 12);
        for i in 1..3 {
            let zz = z + (sp - z) * i as f32 / 3.0;
            fbox(b, trim, f, (x - r, x + r), (0.05, 0.05 + m * 0.9), (zz - m * 0.4, zz + m * 0.4));
        }
    }
}

/// A gold finial: a stem, a ball, a ring under it and a long point; `h` tall.
fn finial(b: &mut Builder, c: Vec3, h: f32) {
    let w = h * 0.085;
    lathe(b, Gold, c, &[(w * 0.75, -h * 0.06), (w * 0.45, h * 0.1), (w * 0.45, h * 0.2), (w * 0.95, h * 0.22), (w * 0.95, h * 0.25), (w * 0.5, h * 0.27), (w * 1.0, h * 0.33), (w * 1.35, h * 0.39), (w * 1.0, h * 0.45), (w * 0.35, h * 0.5), (w * 0.22, h * 0.7), (0.0, h)], if h > 3.5 { 8 } else { 5 }, false);
}

/// The roof on a round tower, in the way of the city it's in (`palaces::Way`). `r` is the eaves' radius.
fn cone_roof(b: &mut Builder, c: Vec3, r: f32, h: f32, segs: u32) {
    if palaces::crown(b, c, r, h, segs) {
        return;
    }
    slate_cone(b, c, r, h, segs);
}

/// A slate cone: a flared foot, a steep curve to the point, boards under its eaves and a gold finial.
fn slate_cone(b: &mut Builder, c: Vec3, r: f32, h: f32, segs: u32) {
    let n = 7;
    let line = |t: f32| (r * ((1.0 - t) * 0.76 + 0.24 * (1.0 - t).powi(5)), h * t);
    lathe(b, PaleStone, c, &[(r * 0.72, -0.05), (r * 0.98, -0.02)], segs, false);
    lathe(b, Gold, c, &[(r * 0.98, -0.02), (r * 1.015, 0.0), (r * 1.015, (h * 0.012).max(0.1)), (r * 0.985, (h * 0.012).max(0.1) + 0.03)], segs, false);
    let mut prof = vec![];
    for i in 0..=n {
        // (closer together at the flare)
        let t = (i as f32 / n as f32).powf(1.5);
        let (rr, z) = line(t * 0.985);
        prof.push((rr, z + (h * 0.012).max(0.1) * (1.0 - t)));
    }
    // the slates drawn a little larger on the great cones, so their rows still show from afar; smooth up the curve
    smooth_cone(b, Slate, c, &prof, segs, 1.0 + r * 0.12);
    finial(b, c + Vec3::Z * (h * 0.965), (h * 0.17).clamp(1.2, 4.6));
}

/// Like `lathe` for a curving roof: shading runs smoothly up the curve; the picture is drawn `big` times larger.
fn smooth_cone(b: &mut Builder, s: Surface, c: Vec3, prof: &[(f32, f32)], segs: u32, big: f32) {
    let tile = s.tile() * big;
    let slope = |i: usize| {
        let (p, q) = (prof[i.saturating_sub(1)], prof[(i + 1).min(prof.len() - 1)]);
        let d = Vec3::new(q.0 - p.0, 0.0, q.1 - p.1).normalize();
        (d.z, -d.x)
    };
    let total: f32 = prof.windows(2).map(|w| ((w[1].0 - w[0].0).powi(2) + (w[1].1 - w[0].1).powi(2)).sqrt()).sum();
    let mut run = 0.0;
    for i in 0..prof.len() - 1 {
        let ((r0, z0), (r1, z1)) = (prof[i], prof[i + 1]);
        let len = ((r1 - r0).powi(2) + (z1 - z0).powi(2)).sqrt();
        let (n0, n1) = (slope(i), slope(i + 1));
        let around = ((r0 + r1) / 2.0 * TAU / tile).round().max(1.0);
        let m = b.mesh(s);
        let base = m.vertices.len() as u32;
        for k in 0..=segs {
            let a = -FRAC_PI_2 + k as f32 / segs as f32 * TAU;
            let d = Vec3::new(a.cos(), a.sin(), 0.0);
            let u = k as f32 / segs as f32 * around;
            m.vertices.push(Vertex { pos: (c + d * r0 + Vec3::Z * z0).into(), normal: (d * n0.0 + Vec3::Z * n0.1).into(), uv: [u, (total - run) / tile] });
            m.vertices.push(Vertex { pos: (c + d * r1 + Vec3::Z * z1).into(), normal: (d * n1.0 + Vec3::Z * n1.1).into(), uv: [u, (total - run - len) / tile] });
        }
        for k in 0..segs {
            let j = base + k * 2;
            m.indices.extend([j, j + 2, j + 3, j, j + 3, j + 1]);
        }
        run += len;
    }
}

/// A steep roof with its ridge along `f.u` from x0 to x1, eaves `half` out each way at height `z`, rising `rise`:
/// flared eaves, thick edges, a gold ridge with small points, stone gables at the ends that are `ends`.
fn pitched(b: &mut Builder, f: &Fr, x: (f32, f32), half: f32, z: f32, rise: f32, over: f32, ends: [bool; 2], roof: Surface) {
    let slope = rise / half;
    // the line of one side from the eaves up: a flatter foot, then the steep run
    let prof = [(half + over, z - over * slope * 0.45), (half * 0.80, z + rise * 0.20 + 0.10), (0.0, z + rise + 0.25)];
    let (xa, xb) = (x.0 - if ends[0] { over * 0.6 } else { 0.0 }, x.1 + if ends[1] { over * 0.6 } else { 0.0 });
    let t = 0.3;
    for side in [-1.0f32, 1.0] {
        for w in prof.windows(2) {
            let ((d0, z0), (d1, z1)) = (w[0], w[1]);
            let up = f.n * side * (z1 - z0) + Vec3::Z * (d0 - d1);
            poly(b, roof, &[f.p(xa, side * d0, z0), f.p(xb, side * d0, z0), f.p(xb, side * d1, z1), f.p(xa, side * d1, z1)], up);
            // its underside and the edges that show
            poly(b, PaleStone, &[f.p(xa, side * d0, z0 - t), f.p(xb, side * d0, z0 - t), f.p(xb, side * d1, z1 - t), f.p(xa, side * d1, z1 - t)], -up);
            for (xx, s) in [(xa, -1.0f32), (xb, 1.0)] {
                poly(b, PaleStone, &[f.p(xx, side * d0, z0 - t), f.p(xx, side * d0, z0), f.p(xx, side * d1, z1), f.p(xx, side * d1, z1 - t)], f.u * s);
            }
        }
        let (d0, z0) = prof[0];
        poly(b, Gold, &[f.p(xa, side * d0, z0 - t), f.p(xb, side * d0, z0 - t), f.p(xb, side * d0, z0), f.p(xa, side * d0, z0)], f.n * side);
    }
    for (e, xx, s) in [(ends[0], x.0, -1.0f32), (ends[1], x.1, 1.0)] {
        if e {
            poly(b, PaleStone, &[f.p(xx, -half, z - 0.4), f.p(xx, half, z - 0.4), f.p(xx, half * 0.80, z + rise * 0.20), f.p(xx, 0.0, z + rise), f.p(xx, -half * 0.80, z + rise * 0.20)], f.u * s);
        }
    }
    let top = z + rise + 0.25;
    fbox(b, Gold, f, (xa, xb), (-0.16, 0.16), (top - 0.25, top + 0.14));
    let n = ((xb - xa) / 1.7) as u32;
    for i in 0..=n {
        let p = f.p(xa + 0.1 + (xb - xa - 0.2) * i as f32 / n.max(1) as f32, 0.0, top + 0.1);
        lathe(b, Gold, p, &[(0.13, 0.0), (0.05, 0.35), (0.12, 0.5), (0.0, 0.95)], 4, true);
    }
}

/// A small gabled dormer with a lit window: `f` is at the middle of its sill line on the roof, facing out; it runs
/// `back` into the roof.
fn dormer(b: &mut Builder, f: &Fr, w: f32, h: f32, back: f32) {
    let r = w / 2.0;
    let rise = w * 0.95;
    poly(b, PaleStone, &[f.p(-r, 0.0, -0.4), f.p(r, 0.0, -0.4), f.p(r, 0.0, h), f.p(0.0, 0.0, h + rise), f.p(-r, 0.0, h)], f.n);
    for s in [-1.0f32, 1.0] {
        poly(b, PaleStone, &[f.p(s * r, 0.0, -0.4), f.p(s * r, -back, -0.4), f.p(s * r, -back, h), f.p(s * r, 0.0, h)], f.u * s);
        let (ex, ez) = (r + 0.22 * w.min(1.5), h - 0.20 * w.min(1.5) * rise / r);
        let up = f.u * s * rise + Vec3::Z * r;
        let o = 0.18;
        poly(b, Slate, &[f.p(s * ex, o, ez + 0.1), f.p(s * ex, -back, ez + 0.1), f.p(0.0, -back, h + rise + 0.12), f.p(0.0, o, h + rise + 0.12)], up);
        poly(b, PaleStone, &[f.p(s * ex, o, ez - 0.05), f.p(s * ex, -back, ez - 0.05), f.p(0.0, -back, h + rise - 0.06), f.p(0.0, o, h + rise - 0.06)], -up);
        poly(b, Gold, &[f.p(s * ex, o, ez - 0.05), f.p(s * ex, o, ez + 0.1), f.p(0.0, o, h + rise + 0.12), f.p(0.0, o, h + rise - 0.06)], f.n);
        poly(b, Gold, &[f.p(s * ex, o, ez - 0.05), f.p(s * ex, o, ez + 0.1), f.p(s * ex, -back, ez + 0.1), f.p(s * ex, -back, ez - 0.05)], f.u * s);
    }
    lancet(b, f, 0.0, 0.15, w * 0.5, h * 0.98 + rise * 0.18, PaleStone);
    lathe(b, Gold, f.p(0.0, 0.05, h + rise), &[(0.07, 0.0), (0.04, 0.3), (0.12, 0.42), (0.0, 0.9 + w * 0.15)], 6, false);
}

/// A square stone needle: a shaft with a small gable on each face and a steep point with leaf knobs, a gold tip.
/// `w` across, `h` tall in all.
fn pinnacle(b: &mut Builder, c: Vec3, ang: f32, w: f32, h: f32) {
    let r = w / 2.0;
    let shaft = h * 0.42;
    let q = Quat::from_rotation_z(ang);
    b.boxr(PaleStone, c + Vec3::Z * (shaft / 2.0 - 0.1), Vec3::new(w, w, shaft + 0.2), q);
    b.boxr(PaleStone, c + Vec3::Z * shaft, Vec3::new(w * 1.25, w * 1.25, w * 0.18), q);
    let z = shaft + w * 0.09;
    let top = c + Vec3::Z * (h * 0.94);
    for i in 0..4 {
        let f = Fr::new(c, ang + i as f32 * FRAC_PI_2);
        poly(b, PaleStone, &[f.p(-r, r, z), f.p(r, r, z), top], f.n + Vec3::Z * 0.1);
        // the gable on this face
        poly(b, PaleStone, &[f.p(-r * 1.05, r * 1.12, z), f.p(r * 1.05, r * 1.12, z), f.p(0.0, r * 1.12, z + w * 1.35)], f.n);
        for s in [-1.0f32, 1.0] {
            poly(b, PaleStone, &[f.p(s * r * 1.05, r * 1.12, z), f.p(0.0, r * 1.12, z + w * 1.35), f.p(0.0, r * 0.4, z + w * 1.35), f.p(s * r * 1.05, r * 0.6, z)], f.u * s + Vec3::Z * 0.4);
        }
        // leaf knobs up the corner
        let corner = f.p(-r, r, z);
        for j in 1..3 {
            let p = corner.lerp(top, j as f32 * 0.30);
            let s = w * 0.16 * (1.15 - j as f32 * 0.2);
            b.boxr(PaleStone, p, Vec3::splat(s), q * Quat::from_rotation_x(0.7));
        }
    }
    lathe(b, Gold, top - Vec3::Z * (h * 0.03), &[(w * 0.10, 0.0), (w * 0.2, h * 0.02), (w * 0.07, h * 0.04), (0.0, h * 0.10)], 6, false);
}

/// Merlons round a round tower's parapet: curved blocks between radii `r.0` and `r.1`, each with a sloped cap.
fn ring_merlons(b: &mut Builder, c: Vec3, r: (f32, f32), h: f32, n: u32) {
    for i in 0..n {
        let a = i as f32 / n as f32 * TAU;
        let w = TAU / n as f32 * 0.30;
        for (a0, a1) in [(a - w, a), (a, a + w)] {
            let v = |a: f32, r: f32, z: f32| c + Vec3::new(a.cos() * r, a.sin() * r, z);
            hexa_faces(b, PaleStone, [v(a0, r.0, -0.05), v(a0, r.1, -0.05), v(a1, r.1, -0.05), v(a1, r.0, -0.05), v(a0, r.0, h), v(a0, r.1, h), v(a1, r.1, h), v(a1, r.0, h)], true);
            let (ri, ro, rm) = (r.0 - 0.08, r.1 + 0.08, (r.0 + r.1) / 2.0);
            hexa(b, PaleStone, [v(a0 - 0.008, ri, h), v(a0 - 0.008, ro, h), v(a1 + 0.008, ro, h), v(a1 + 0.008, ri, h), v(a0, rm - 0.06, h + 0.3), v(a0, rm + 0.06, h + 0.3), v(a1, rm + 0.06, h + 0.3), v(a1, rm - 0.06, h + 0.3)]);
        }
    }
}

/// Stepped stone brackets round a tower, carrying a ring that stands out from radius `r0` to `r1`, `h` tall.
fn ring_corbels(b: &mut Builder, c: Vec3, r0: f32, r1: f32, h: f32, n: u32) {
    for i in 0..n {
        let f = Fr::round(c, i as f32 / n as f32 * TAU, r0);
        let w = TAU * r0 / n as f32 * 0.24;
        for j in 0..3 {
            let (z0, z1) = (h * j as f32 / 3.0, h * (j + 1) as f32 / 3.0 + 0.02);
            let out = (r1 - r0) * (j + 1) as f32 / 3.0;
            fbox(b, PaleStone, &f, (-w, w), (-0.3, out), (z0, z1));
        }
    }
}

/// How a round tower ends.
#[derive(Clone, Copy, PartialEq)]
enum Top {
    /// The cone sits straight on a moulded ring.
    Plain,
    /// A walk on brackets with crenels, the cone standing on a narrower drum inside it.
    Walk,
}

/// A round tower standing at `c`: radius, height to the eaves, the cone's height. `feet` is a splayed foot, `win`
/// the middle direction its windows look (compass angle; they go right round, more on that side).
#[allow(clippy::too_many_arguments)]
fn tower(b: &mut Builder, c: Vec3, r: f32, h: f32, cone: f32, top: Top, feet: bool, segs: u32, s: &mut u64) {
    let mut prof = vec![];
    if feet {
        prof.extend([(r * 1.16, -1.0), (r * 1.14, 1.2), (r * 1.05, h * 0.09), (r * 1.05, h * 0.09 + 0.35)]);
    } else {
        prof.push((r, -1.0));
    }
    let body = match top {
        Top::Plain => h - r * 0.55,
        Top::Walk => h - (r * 0.55 + 2.6),
    };
    // moulded bands up the shaft
    let bands = ((h / (r * 3.4)) as i32).clamp(1, 5);
    let z0 = if feet { h * 0.09 + 0.4 } else { 0.0 };
    prof.push((r, z0));
    let mut zs = vec![z0];
    for i in 1..=bands {
        let z = z0 + (body - z0) * i as f32 / (bands as f32 + 0.35);
        let t = r * 0.055 + 0.06;
        prof.extend([(r, z - t), (r + t, z), (r + t, z + t), (r, z + t * 1.8)]);
        zs.push(z);
    }
    prof.push((r, body));
    if let Top::Plain = top {
        let o = r * 0.24;
        prof.extend([(r + o * 0.45, body + r * 0.2), (r + o * 0.45, body + r * 0.3), (r + o, body + r * 0.42), (r + o, h)]);
    }
    lathe(b, PaleStone, c, &prof, segs, false);
    // (the great gate's towers keep theirs even about the front, clear of their banners)
    let start = rnd(s) * if r > 6.0 { 0.0 } else { 0.5 };
    if let Top::Plain = top {
        // a ring of small brackets under the eaves' moulding
        let n = ((TAU * r / 1.05) as u32).max(10);
        for k in 0..n {
            let f = Fr::round(c, k as f32 / n as f32 * TAU, r);
            fbox(b, PaleStone, &f, (-0.17, 0.17), (-0.2, r * 0.10 + 0.14), (body - 0.62 - r * 0.05, body + 0.12));
        }
        if r > 3.8 {
            // slim round shafts up the great front towers, with a gold ring at each band
            for k in 0..8 {
                let q = Fr::round(c, (k as f32 + 0.5) / 8.0 * TAU, r + 0.02);
                lathe(b, PaleStone, q.o, &[(0.34, 0.0), (0.34, 1.0), (0.22, 1.4), (0.22, body - 1.2), (0.40, body - 0.5)], 7, false);
            }
        }
    }
    // tall lit windows between the bands, turning a step each storey
    zs.push(if top == Top::Walk { body - r * 0.42 } else { body });
    for (i, w) in zs.windows(2).enumerate() {
        let room = w[1] - w[0];
        if room < 3.0 || (i == 0 && feet && room < 6.0) {
            continue;
        }
        let ww = (r * 0.30).clamp(0.5, 1.5);
        let hh = (ww * 3.4).min(room * 0.62);
        let n = if r > 3.0 { 6 } else { 5 };
        for k in 0..n {
            let a = -FRAC_PI_2 + (k as f32 + start + i as f32 * 0.5) / n as f32 * TAU;
            lancet(b, &Fr::round(c, a, r - 0.02), 0.0, w[0] + (room - hh) * 0.55, ww, hh, PaleStone);
        }
    }
    match top {
        Top::Plain => {
            cone_roof(b, c + Vec3::Z * h, r * 1.42, cone, segs);
        }
        Top::Walk => {
            let ro = r * 1.20;
            let ch = r * 0.42;
            let n = ((TAU * r / 1.35) as u32).max(10);
            ring_corbels(b, c + Vec3::Z * (body - ch), r, ro - 0.05, ch, n);
            let wall = 0.45;
            // the walk: a ring standing out on the brackets, a low wall round it, its floor and the drum inside
            let walk = body + 0.55;
            lathe(b, PaleStone, c, &[(r * 0.98, body), (ro, body), (ro, body + 0.3), (ro + 0.10, body + 0.42), (ro + 0.10, body + 0.6), (ro, body + 0.7), (ro, walk + 1.0), (ro - wall, walk + 1.0)], segs, false);
            lathe(b, PaleStone, c, &[(ro - wall, walk + 1.0), (ro - wall, walk), (r * 0.70, walk), (r * 0.80, walk), (r * 0.80, h - 0.3), (r * 0.90, h - 0.15), (r * 0.90, h)], segs, false);
            ring_merlons(b, c + Vec3::Z * (walk + 1.0), (ro - wall, ro), 1.15, ((TAU * ro / 2.0) as u32).clamp(8, 28));
            let dh = h - walk;
            if dh > 2.4 {
                for k in 0..8 {
                    lancet(b, &Fr::round(c, k as f32 / 8.0 * TAU + 0.2, r * 0.79), 0.0, walk + 0.5, (r * 0.17).max(0.4), (dh - 1.0).min(r * 0.62), PaleStone);
                }
            }
            cone_roof(b, c + Vec3::Z * h, r * 1.16, cone, segs);
            // small dormers round the cone
            if r > 2.6 {
                let dn = 4;
                for k in 0..dn {
                    let a = -FRAC_PI_2 + (k as f32 + 0.5 + start * 0.2) / dn as f32 * TAU;
                    let t = 0.20;
                    let at = r * 1.16 * ((1.0 - t) * 0.76 + 0.24 * (1.0f32 - t).powi(5));
                    let w = r * 0.30;
                    dormer(b, &Fr::round(c + Vec3::Z * (h + cone * t), a, at + 0.12), w, w * 1.25, w * 2.4);
                }
            }
        }
    }
}

/// A long banner hung flat on a wall: `f` at the middle of its top, `w` wide, `h` long, its foot drawn to a point,
/// a little sway in the cloth, a gold rod with balls on two iron arms.
fn banner(b: &mut Builder, f: &Fr, w: f32, h: f32, sway: f32) {
    let off = 0.30 + w * 0.04;
    let (nx, nz) = (6, 12);
    let pos = |i: i32, j: i32| {
        let (u, v) = (i as f32 / nx as f32, j as f32 / nz as f32);
        let x = (u - 0.5) * w * (1.0 - 0.03 * (v * PI).sin());
        let point = (1.0 - (2.0 * u - 1.0).abs()) * w * 0.42 * ((v - 0.75) / 0.25).clamp(0.0, 1.0);
        let d = off + ((u * 5.0 + sway).sin() * 0.030 + (v * 6.0 + u * 2.0 + sway * 3.0).sin() * 0.05 * v) * w.min(2.5);
        f.p(x, d, -v * h - point)
    };
    for j in 0..nz {
        for i in 0..nx {
            let p = [pos(i, j), pos(i, j + 1), pos(i + 1, j + 1), pos(i + 1, j)];
            let uv = [(i, j), (i, j + 1), (i + 1, j + 1), (i + 1, j)].map(|(i, j)| [i as f32 / nx as f32 / 3.0, j as f32 / nz as f32]);
            let mut n = (p[2] - p[0]).cross(p[3] - p[1]).normalize();
            if n.dot(f.n) < 0.0 {
                n = -n;
            }
            patch(b, Banner, p, [n; 4], uv);
            patch(b, Banner, p.map(|q| q - f.n * 0.03), [-n; 4], uv);
        }
    }
    let t = (w * 0.035).clamp(0.05, 0.12);
    bar(b, Gold, f.p(-w * 0.56, off, 0.03), f.p(w * 0.56, off, 0.03), t);
    for s in [-1.0f32, 1.0] {
        lathe(b, Gold, f.p(s * w * 0.58, off, 0.03 - t * 1.4), &[(0.0, 0.0), (t * 1.2, t * 0.6), (t * 1.2, t * 2.0), (0.0, t * 2.8)], 6, false);
        bar(b, Iron, f.p(s * w * 0.40, -0.1, 0.03), f.p(s * w * 0.40, off, 0.03), t * 0.7);
    }
}

/// How high a standing lantern's light is above its foot, for one `h` tall.
const LANTERN_LIGHT: f32 = 0.50;

/// A lantern standing on `c`, `h` tall: a black iron foot, a six-sided cage tapering down, glowing glass in it, a
/// little roof, a ring and a point.
pub(crate) fn lantern(b: &mut Builder, c: Vec3, h: f32) {
    let r = h * 0.21;
    lathe(b, Iron, c, &[(r * 1.05, -0.02), (r * 1.05, h * 0.05), (r * 0.55, h * 0.09), (r * 0.40, h * 0.17), (r * 0.80, h * 0.22), (r * 0.80, h * 0.26), (0.0, h * 0.27)], 6, true);
    let (z0, z1, r0, r1) = (h * 0.26, h * 0.70, r * 0.62, r * 0.98);
    lathe(b, LitGlass, c, &[(r0 * 0.92, z0), (r1 * 0.92, z1)], 6, true);
    for k in 0..6 {
        let a = -FRAC_PI_2 + (k as f32 + 0.5) / 6.0 * TAU;
        let d = Vec3::new(a.cos(), a.sin(), 0.0) / (PI / 6.0).cos();
        bar(b, Iron, c + d * r0 + Vec3::Z * z0, c + d * r1 + Vec3::Z * z1, h * 0.028);
        // a cross bar half way up each face
        let a2 = a + TAU / 6.0;
        let d2 = Vec3::new(a2.cos(), a2.sin(), 0.0) / (PI / 6.0).cos();
        let (rm, zm) = ((r0 + r1) / 2.0, (z0 + z1) / 2.0);
        bar(b, Iron, c + d * rm + Vec3::Z * zm, c + d2 * rm + Vec3::Z * zm, h * 0.016);
    }
    lathe(b, Iron, c, &[(r1 * 0.5, z1 - h * 0.005), (r1 * 1.28, z1 - h * 0.01), (r1 * 1.28, z1 + h * 0.025), (r1 * 0.72, h * 0.80), (r1 * 0.40, h * 0.835), (r1 * 0.40, h * 0.87), (r1 * 0.55, h * 0.88), (r1 * 0.12, h * 0.92), (r1 * 0.2, h * 0.94), (0.0, h)], 6, true);
}

/// A turned stone baluster, `h` tall, standing on `c`.
fn baluster(b: &mut Builder, c: Vec3, h: f32, segs: u32) {
    let r = h * 0.135;
    if segs < 6 {
        // (seen from the town below: the shape without its small beads)
        let prof = [(r * 1.2, 0.0), (r * 0.7, h * 0.14), (r * 1.25, h * 0.36), (r * 0.55, h * 0.74), (r * 1.2, h)];
        return smooth_cone(b, PaleStone, c, &prof, segs, 1.0);
    }
    let prof = [(r, 0.0), (r, h * 0.09), (r * 0.5, h * 0.14), (r * 0.98, h * 0.34), (r * 0.80, h * 0.50), (r * 0.40, h * 0.74), (r * 0.72, h * 0.81), (r * 0.45, h * 0.86), (r, h * 0.91), (r, h)];
    smooth_cone(b, PaleStone, c, &prof, segs, 1.0);
}

/// A balustrade between `p` and `q` (its foot's middle line): a kerb, turned balusters, a moulded rail; `h` tall.
fn balustrade(b: &mut Builder, p: Vec3, q: Vec3, h: f32, step: f32, segs: u32) {
    let len = (q - p).length();
    if len < 0.3 {
        return;
    }
    let side = Vec3::Z.cross(q - p).normalize();
    let mut slab = |hw: f32, z0: f32, z1: f32| {
        let v = |c: Vec3, s: f32, z: f32| c + side * s * hw + Vec3::Z * z;
        hexa(b, PaleStone, [v(p, -1.0, z0), v(q, -1.0, z0), v(q, 1.0, z0), v(p, 1.0, z0), v(p, -1.0, z1), v(q, -1.0, z1), v(q, 1.0, z1), v(p, 1.0, z1)]);
    };
    slab(h * 0.17, -0.1, h * 0.14);
    slab(h * 0.15, h * 0.82, h * 0.88);
    slab(h * 0.20, h * 0.88, h);
    let n = (len / step).floor().max(1.0) as u32;
    for i in 0..n {
        baluster(b, p.lerp(q, (i as f32 + 0.5) / n as f32) + Vec3::Z * (h * 0.13), h * 0.70, segs);
    }
}

/// A square post with a foot, sunk panels' worth of moulding and a stepped cap; returns the top's height.
fn post(b: &mut Builder, c: Vec3, ang: f32, w: f32, h: f32) -> f32 {
    let q = Quat::from_rotation_z(ang);
    let mut block = |w: f32, z0: f32, z1: f32| b.boxr(PaleStone, c + Vec3::Z * ((z0 + z1) / 2.0), Vec3::new(w, w, z1 - z0), q);
    block(w * 1.16, -0.1, h * 0.14);
    block(w, h * 0.14, h * 0.86);
    block(w * 1.14, h * 0.84, h * 0.90);
    block(w * 1.32, h * 0.90, h);
    let f = Fr::new(c, ang);
    let (r, t, up) = (w * 0.62, w * 0.40, w * 0.12);
    hexa(b, PaleStone, [f.p(-r, -r, h), f.p(r, -r, h), f.p(r, r, h), f.p(-r, r, h), f.p(-t, -t, h + up), f.p(t, -t, h + up), f.p(t, t, h + up), f.p(-t, t, h + up)]);
    h + up
}

// ------------------------------------------------------------------------------------------------ the bridge

/// The deck's gentle hump: how high its top is at `x`.
pub fn hump(len: f32, x: f32) -> f32 {
    let t = 2.0 * x / len - 1.0;
    (len * 0.012).min(1.5) * (1.0 - t * t)
}

const POST: f32 = 1.25; // the balustrade's height (metres)
const LAMP: f32 = 1.9;

fn bridge_post_top() -> f32 {
    POST * 1.12 + 1.15 * 0.12
}

/// How high a street lamp's light is (metres).
pub const STREET_LAMP: f32 = 3.75;

/// A street lamp: a turned iron post on a stone foot, two scrolled arms, a lantern on top.
pub fn street_lamp() -> Building {
    let mut b = Builder::new();
    lathe(&mut b, PaleStone, Vec3::Z * -0.3, &[(0.34, 0.0), (0.34, 0.55), (0.26, 0.64), (0.0, 0.65)], 8, true);
    lathe(&mut b, Iron, Vec3::Z * 0.3, &[(0.17, 0.0), (0.17, 0.12), (0.10, 0.24), (0.075, 0.5), (0.10, 0.8), (0.06, 0.95), (0.045, 2.5), (0.075, 2.62), (0.05, 2.74), (0.05, 2.95), (0.0, 2.96)], 12, false);
    for s in [-1.0f32, 1.0] {
        bar(&mut b, Iron, Vec3::new(0.0, 0.0, 2.62), Vec3::new(s * 0.36, 0.0, 2.82), 0.035);
        bar(&mut b, Iron, Vec3::new(s * 0.36, 0.0, 2.82), Vec3::new(s * 0.30, 0.0, 2.96), 0.03);
    }
    lantern(&mut b, Vec3::Z * 3.22, 1.05);
    b.finish()
}

/// Where `great_bridge`'s lanterns shine (the middle of each one's glass), both sides, from x = 0 to `len`.
pub fn great_bridge_lanterns(len: f32, width: f32, arches: u32) -> Vec<Vec3> {
    let arches = arches.max(1);
    let mut v = Vec::new();
    for k in 0..=arches {
        let x = (len * k as f32 / arches as f32).clamp(0.75, len - 0.75);
        for side in [-1.0f32, 1.0] {
            v.push(Vec3::new(x, side * (width / 2.0 - 0.1), hump(len, x) + bridge_post_top() + LAMP * LANTERN_LIGHT));
        }
    }
    v
}

/// A great stone bridge along +X from x = 0 to `len`, centred on y = 0, `width` across. Its walking deck is at z = 0
/// at both ends and humps up to 5 ft in the middle; the water is `rise` below z = 0 (the piers go on 4 m under it).
/// `arches` round arches with wedge stones, piers with pointed cutwaters on rough stone footings, a cornice, a
/// balustrade with posts and iron lanterns over every pier, long red banners down the piers.
pub fn great_bridge(len: f32, width: f32, rise: f32, arches: u32) -> Building {
    let mut b = Builder::new();
    let b = &mut b;
    let mut s = (len * 97.0 + arches as f32 * 13.0) as u64 | 1;
    let arches = arches.max(1);
    let span = len / arches as f32;
    let hw = width / 2.0;
    let pier = (span * 0.20).clamp(1.6, 6.0);
    let r = (span - pier) / 2.0;
    let bottom = -rise - 4.0;
    let crown = 1.25; // stone between an arch's top and the deck
    let segs = 40u32;
    let level = |x: f32| hump(len, x);
    let fronts = [Fr::new(Vec3::new(0.0, -hw, 0.0), 0.0), Fr::new(Vec3::new(0.0, hw, 0.0), PI)];
    for bay in 0..arches {
        let mid = (bay as f32 + 0.5) * span;
        let top = level(mid) - crown;
        // a half circle where there's height for it, else the same arch pressed flatter
        let flat = ((top + rise - 0.6) / r).clamp(0.25, 1.0);
        let spring = top - r * flat;
        // the arch's line: x and z round it, and which way is outward
        let line: Vec<[f32; 4]> = (0..=segs)
            .map(|i| {
                let t = PI * i as f32 / segs as f32;
                let n = Vec3::new(-t.cos() * flat, t.sin(), 0.0).normalize();
                [mid - r * t.cos(), spring + r * flat * t.sin(), n.x, n.y]
            })
            .collect();
        for (fi, f) in fronts.iter().enumerate() {
            // (the far side's own x runs the other way)
            let fx = |x: f32| if fi == 0 { x } else { -x };
            for w in line.windows(2) {
                let (p, q) = (w[0], w[1]);
                poly(b, PaleStone, &[f.p(fx(p[0]), 0.0, p[1]), f.p(fx(q[0]), 0.0, q[1]), f.p(fx(q[0]), 0.0, level(q[0]) - 0.2), f.p(fx(p[0]), 0.0, level(p[0]) - 0.2)], f.n);
            }
            // the ring of wedge stones, and a thin moulding outside it
            let n = ((PI * r * (1.0 + flat) / 2.0 / 0.95).round() as u32) | 1;
            let at = |t: f32| {
                let a = PI * t;
                let nn = Vec3::new(-a.cos() * flat, a.sin(), 0.0).normalize();
                (mid - r * a.cos(), spring + r * flat * a.sin(), nn.x, nn.y)
            };
            for i in 0..n {
                let key = i == n / 2;
                let l = if key { 1.35 } else if i % 2 == 0 { 1.0 } else { 0.82 };
                let out = if key { 0.34 } else { 0.17 + (i % 2) as f32 * 0.04 + rnd(&mut s) * 0.03 };
                let (g0, g1) = ((i as f32 + 0.022) / n as f32, (i as f32 + 0.978) / n as f32);
                let (p, q) = (at(g0), at(g1));
                let v = |p: (f32, f32, f32, f32), o: f32, d: f32| f.p(fx(p.0 + p.2 * o), d, p.1 + p.3 * o);
                one_stone(b, PaleStone, [v(p, -0.04, -0.5), v(q, -0.04, -0.5), v(q, l, -0.2), v(p, l, -0.2), v(p, -0.04, out), v(q, -0.04, out), v(q, l, out), v(p, l, out)], rnd(&mut s));
            }
            for w in 0..segs {
                let (p, q) = (at(w as f32 / segs as f32), at((w + 1) as f32 / segs as f32));
                let v = |p: (f32, f32, f32, f32), o: f32, d: f32| f.p(fx(p.0 + p.2 * o), d, p.1 + p.3 * o);
                hexa(b, PaleStone, [v(p, 1.06, -0.1), v(q, 1.06, -0.1), v(q, 1.28, -0.1), v(p, 1.28, -0.1), v(p, 1.06, 0.12), v(q, 1.06, 0.12), v(q, 1.28, 0.10), v(p, 1.28, 0.10)]);
            }
        }
        // the underside
        let mut run = 0.0;
        for w in line.windows(2) {
            let (p, q) = (w[0], w[1]);
            let l = ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2)).sqrt();
            let (np, nq) = (Vec3::new(-p[2], 0.0, -p[3]), Vec3::new(-q[2], 0.0, -q[3]));
            patch(b, PaleStone, [Vec3::new(p[0], -hw, p[1]), Vec3::new(q[0], -hw, q[1]), Vec3::new(q[0], hw, q[1]), Vec3::new(p[0], hw, p[1])], [np, nq, nq, np], [[-hw, run], [-hw, run + l], [hw, run + l], [hw, run]]);
            run += l;
        }
        // the piers' sides down into the water
        for (x, n) in [(mid - r, Vec3::X), (mid + r, -Vec3::X)] {
            poly(b, PaleStone, &[Vec3::new(x, -hw, bottom), Vec3::new(x, hw, bottom), Vec3::new(x, hw, spring), Vec3::new(x, -hw, spring)], n);
            // a moulded ledge where the arch springs
            let e = n.x * 0.16;
            b.boxa(PaleStone, Vec3::new((x - e).min(x + e), -hw - 0.24, spring - 0.42), Vec3::new((x - e).max(x + e), hw + 0.24, spring));
        }
    }
    // the ends
    for (x, n) in [(0.0f32, -Vec3::X), (len, Vec3::X)] {
        poly(b, PaleStone, &[Vec3::new(x, -hw, bottom), Vec3::new(x, hw, bottom), Vec3::new(x, hw, 0.0), Vec3::new(x, -hw, 0.0)], n);
    }
    // the piers' faces, their cutwaters, footings, half-round shafts and banners
    for k in 0..=arches {
        let x = k as f32 * span;
        let (x0, x1) = ((x - pier / 2.0).max(0.0), (x + pier / 2.0).min(len));
        let end = k == 0 || k == arches;
        for (fi, f) in fronts.iter().enumerate() {
            let sx = if fi == 0 { 1.0 } else { -1.0 };
            let g = Fr { o: Vec3::new(0.0, f.o.y, 0.0), ..*f };
            let xs = |v: f32| v * sx;
            poly(b, PaleStone, &[g.p(xs(x0), 0.0, bottom), g.p(xs(x1), 0.0, bottom), g.p(xs(x1), 0.0, level(x1) - 0.2), g.p(xs(x), 0.0, level(x) - 0.2), g.p(xs(x0), 0.0, level(x0) - 0.2)], g.n);
            let c = Fr { o: g.p(xs((x0 + x1) / 2.0), 0.0, 0.0), ..g };
            let half = (x1 - x0) / 2.0;
            // the flat shaft up to the balustrade's post
            let sw = (pier * 0.30).min(half * 0.8);
            fbox(b, PaleStone, &c, (-sw, sw), (-0.1, 0.42), (bottom, level(x) - 0.35));
            fbox(b, PaleStone, &c, (-sw - 0.14, sw + 0.14), (-0.1, 0.60), (level(x) - 1.05, level(x) - 0.74));
            // the pointed cutwater: straight-sided, up to where the arches spring, with a sloped stone cap
            let out = half * 1.15;
            let wz = -rise + rise * 0.36;
            let ring = |g: f32, z: f32| [c.p(-half * 0.98 * g, 0.0, z), c.p(-half * 0.55 * g, out * 0.60 * g, z), c.p(0.0, out * g, z), c.p(half * 0.55 * g, out * 0.60 * g, z), c.p(half * 0.98 * g, 0.0, z)];
            let stage = |b: &mut Builder, s: Surface, g0: f32, z0: f32, g1: f32, z1: f32| {
                let (lo, hi) = (ring(g0, z0), ring(g1, z1));
                for i in 0..4 {
                    let m = (lo[i] + lo[i + 1]) / 2.0 - c.p(0.0, 0.0, z0);
                    poly(b, s, &[lo[i], lo[i + 1], hi[i + 1], hi[i]], m.normalize() + Vec3::Z * if z1 - z0 < (g0 - g1).abs() * half { 2.0 } else { 0.0 });
                }
            };
            stage(b, PaleStone, 1.0, bottom, 1.0, wz);
            stage(b, PaleStone, 1.0, wz, 1.10, wz + 0.12);
            stage(b, PaleStone, 1.10, wz + 0.12, 1.10, wz + 0.42);
            stage(b, PaleStone, 1.10, wz + 0.42, 0.24, wz + 0.42 + out * 0.72);
            // rough stones heaped round its foot, big ones below, smaller ones between and on top
            for course in 0..4 {
                let z = -rise - 1.0 + course as f32 * (0.50 + rise * 0.028);
                let g = 1.62 - course as f32 * 0.17;
                let pts = [c.p(-half * g, -1.4, z), c.p(-half * 0.66 * g, out * 0.66 * g, z), c.p(0.0, out * 1.02 * g, z), c.p(half * 0.66 * g, out * 0.66 * g, z), c.p(half * g, -1.4, z)];
                for w in pts.windows(2) {
                    let l = (w[1] - w[0]).length();
                    let size = 1.75 - course as f32 * 0.25;
                    let n = (l / (size * 0.72)).round().max(1.0) as u32;
                    for i in 0..n {
                        let p = w[0].lerp(w[1], (i as f32 + 0.2 + rnd(&mut s) * 0.6) / n as f32) + Vec3::Z * (rnd(&mut s) - 0.5) * 0.4;
                        let k = size * (0.75 + rnd(&mut s) * 0.65);
                        rubble(b, p, Vec3::new(k, k * (0.8 + rnd(&mut s) * 0.4), k * (0.6 + rnd(&mut s) * 0.35)), rnd(&mut s) * TAU, &mut s);
                    }
                }
            }
            if !end && rise > 5.0 {
                let bw = (sw * 1.55).min(1.9);
                let top = level(x) - 1.15;
                let room = top - (wz + 0.42 + out * 0.62);
                if room > 2.0 {
                    banner(b, &c.at(0.0, 0.42, top), bw, (bw * 2.9).min(room - bw * 0.42), k as f32 * 1.7 + fi as f32);
                }
            }
        }
    }
    // the deck: paving, kerbs, the cornice with its small brackets under it
    let n = ((len / 3.0).ceil() as u32).max(8);
    for i in 0..n {
        let (xa, xb) = (len * i as f32 / n as f32, len * (i + 1) as f32 / n as f32);
        let (za, zb) = (level(xa), level(xb));
        poly(b, Stone, &[Vec3::new(xa, -hw, za), Vec3::new(xb, -hw, zb), Vec3::new(xb, hw, zb), Vec3::new(xa, hw, za)], Vec3::Z);
        for side in [-1.0f32, 1.0] {
            let mut run = |d0: f32, d1: f32, z0: f32, z1: f32| {
                let v = |x: f32, z: f32, d: f32, dz: f32| Vec3::new(x, side * (hw + d), z + dz);
                hexa(b, PaleStone, [v(xa, za, d0, z0), v(xb, zb, d0, z0), v(xb, zb, d1, z0), v(xa, za, d1, z0), v(xa, za, d0, z1), v(xb, zb, d0, z1), v(xb, zb, d1, z1), v(xa, za, d1, z1)]);
            };
            run(-0.30, 0.22, -0.52, -0.34);
            run(-0.30, 0.38, -0.34, -0.16);
            run(-0.70, 0.52, -0.16, 0.12);
        }
    }
    let teeth = (len / 0.85) as u32;
    for i in 0..teeth {
        let x = (i as f32 + 0.5) / teeth as f32 * len;
        for side in [-1.0f32, 1.0] {
            let (y0, y1) = (side * (hw - 0.1), side * (hw + 0.34));
            b.boxa(PaleStone, Vec3::new(x - 0.17, y0.min(y1), level(x) - 0.74), Vec3::new(x + 0.17, y0.max(y1), level(x) - 0.33));
        }
    }
    // the balustrade: posts with lanterns over the piers, plain posts between
    let y = hw - 0.1;
    let small = if span > 14.0 { 3 } else if span > 8.0 { 2 } else { 1 };
    let bsegs = if len > 160.0 { 7 } else { 10 };
    for side in [-1.0f32, 1.0] {
        let mut stops = Vec::new();
        for k in 0..=arches {
            stops.push(((k as f32 * span).clamp(0.75, len - 0.75), true));
            if k < arches {
                stops.extend((1..small).map(|j| ((k as f32 + j as f32 / small as f32) * span, false)));
            }
        }
        let foot = |x: f32| Vec3::new(x, side * y, level(x) + 0.1);
        for &(x, big) in &stops {
            let p = Vec3::new(x, side * y, level(x));
            if big {
                let top = post(b, p, 0.0, 1.15, POST * 1.12);
                lantern(b, p + Vec3::Z * top, LAMP);
            } else {
                post(b, p, 0.0, 0.62, POST * 1.04);
            }
        }
        for w in stops.windows(2) {
            let (a, c) = (w[0].0 + if w[0].1 { 0.58 } else { 0.31 }, w[1].0 - if w[1].1 { 0.58 } else { 0.31 });
            let parts = ((c - a) / 4.0).ceil().max(1.0) as u32;
            for i in 0..parts {
                let (p, q) = (a + (c - a) * i as f32 / parts as f32, a + (c - a) * (i + 1) as f32 / parts as f32);
                balustrade(b, foot(p), foot(q), POST - 0.1, 0.42, bsegs);
            }
        }
    }
    std::mem::replace(b, Builder::new()).finish()
}

/// One rough boulder about `size` across, its middle at `c`, turned by `ang`: a lump with every corner pushed about
/// and flat broken faces.
fn rubble(b: &mut Builder, c: Vec3, size: Vec3, ang: f32, s: &mut u64) {
    let f = Fr::new(c, ang);
    let segs = 7usize;
    let rings = [(0.80f32, -1.0f32), (1.0, -0.25), (0.86, 0.55), (0.42, 0.98)];
    let mut p = Vec::new();
    for (r, z) in rings {
        for k in 0..segs {
            let a = (k as f32 + rnd(s) * 0.45) / segs as f32 * TAU;
            // (a squarish outline, as cut and fallen stones have)
            let sq = 1.0 / (a.cos().abs().powf(3.0) + a.sin().abs().powf(3.0)).powf(0.333);
            let j = sq * r * (0.86 + rnd(s) * 0.26);
            p.push(f.p(a.cos() * j * size.x / 2.0, a.sin() * j * size.y / 2.0, (z + (rnd(s) - 0.5) * 0.3) * size.z / 2.0));
        }
    }
    let from = b.mesh(Stone).vertices.len();
    for j in 0..rings.len() - 1 {
        for k in 0..segs {
            let q = [p[j * segs + k], p[j * segs + (k + 1) % segs], p[(j + 1) * segs + (k + 1) % segs], p[(j + 1) * segs + k]];
            for t in [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] {
                poly(b, Stone, &t, (t[0] + t[1] + t[2]) / 3.0 - c);
            }
        }
    }
    let top = &p[(rings.len() - 1) * segs..];
    let mid = top.iter().fold(Vec3::ZERO, |a, q| a + *q) / segs as f32 + Vec3::Z * size.z * 0.05;
    for k in 0..segs {
        poly(b, Stone, &[top[k], top[(k + 1) % segs], mid], Vec3::Z);
    }
    let k = rnd(s);
    one_tint(b, Stone, from, c, k);
}

// ------------------------------------------------------------------------------------------------ arcades

/// What runs along a terrace's top edge.
#[derive(Clone, Copy, PartialEq)]
enum Edge {
    Balusters,
    Crenels,
}

/// How thick an arcade's wall is behind its face (metres).
const ARCADE_DEEP: f32 = 4.6;

/// A wall of tall round arches: its face's top line runs from `a` to `c` and it goes `h` down; it faces the right
/// hand of someone walking from `a` to `c`. Deep niches between buttressed piers, wedge stones, a bracketed cornice.
/// Every `lit`-th niche has a tall lit window in it (0: none).
fn arcade(b: &mut Builder, a: Vec3, c: Vec3, h: f32, bay: f32, edge: Edge, lit: u32) {
    let flat = Vec3::new(c.x - a.x, c.y - a.y, 0.0);
    let len = flat.length();
    let f = Fr::new(Vec3::new(a.x, a.y, 0.0), flat.y.atan2(flat.x));
    let n = (len / bay).round().max(1.0) as u32;
    let bw = len / n as f32;
    // the tallest walls get a second row of arches under the first, like an aqueduct
    let tiers = if h > 2.9 * bw { 2 } else { 1 };
    let level = |i: u32| a.z + (c.z - a.z) * (i as f32 + 0.5) / n as f32;
    for i in 0..n {
        let top = level(i);
        let (x0, x1) = (i as f32 * bw, (i + 1) as f32 * bw);
        let mid = (x0 + x1) / 2.0;
        for t in 0..tiers {
            let (z1, z0) = if tiers == 1 { (top, top - h) } else if t == 0 { (top, top - h * 0.46) } else { (top - h * 0.46, top - h) };
            let crown = 1.15 + bw * 0.06;
            let r = (bw * 0.38).min((z1 - z0 - crown) * 0.8);
            let hole = Hole { x: mid, sill: z0 + if t + 1 < tiers { 0.5 } else { 0.0 }, spring: z1 - crown - r, r, k: 1.0, segs: 16 };
            holed_wall(b, PaleStone, &f, (x0, x1), (z0, z1), hole, 3.6);
            pane(b, Stone, &f, hole, -3.6);
            voussoirs(b, PaleStone, &f, hole, 0.45 + bw * 0.035, -0.3, 0.14, 13);
            // a moulded course where the arch springs, right through the niche
            for (xa, xb) in [(x0, mid - r + 0.12), (mid + r - 0.12, x1)] {
                fbox(b, PaleStone, &f, (xa, xb), (-0.4, 0.17), (hole.spring - 0.34, hole.spring));
            }
            if t > 0 {
                fbox(b, PaleStone, &f, (x0, x1), (-0.3, 0.30), (z1 - 0.2, z1 + 0.25));
            }
            if lit > 0 && i % lit == lit / 2 && hole.spring - z0 > 3.0 {
                lancet(b, &f.at(0.0, -3.6, 0.0), mid, z0 + 1.2, (r * 0.62).min(1.9), (hole.spring - z0) * 0.80 + r * 0.3, PaleStone);
            }
        }
        // the cornice on its brackets
        fbox(b, PaleStone, &f, (x0, x1), (-0.5, 0.34), (top - 0.42, top - 0.18));
        fbox(b, PaleStone, &f, (x0, x1), (-0.8, 0.52), (top - 0.18, top + 0.10));
        let m = (bw / 1.1) as u32;
        for j in 0..m {
            let x = x0 + (j as f32 + 0.5) * bw / m as f32;
            fbox(b, PaleStone, &f, (x - 0.16, x + 0.16), (-0.1, 0.30), (top - 0.80, top - 0.41));
        }
        match edge {
            Edge::Balusters => balustrade(b, f.p(x0 + 0.42, 0.05, top + 0.1), f.p(x1 - 0.42, 0.05, top + 0.1), 1.15, 0.85, 5),
            Edge::Crenels => {
                fbox(b, PaleStone, &f, (x0, x1), (-0.15, 0.42), (top + 0.1, top + 1.0));
                let m = (bw / 1.9).round().max(1.0) as u32;
                for j in 0..m {
                    let x = x0 + (j as f32 + 0.5) * bw / m as f32;
                    let w = bw / m as f32 * 0.29;
                    fbox(b, PaleStone, &f, (x - w, x + w), (-0.15, 0.42), (top + 0.95, top + 1.95));
                    fbox(b, PaleStone, &f, (x - w - 0.07, x + w + 0.07), (-0.22, 0.49), (top + 1.95, top + 2.10));
                }
            }
        }
    }
    // the piers' buttresses, in two steps, a post on each
    for i in 0..=n {
        let x = i as f32 * bw;
        let top = if i == 0 { level(0) } else if i == n { level(n - 1) } else { level(i).max(level(i - 1)) };
        let w = bw * 0.085 + 0.12;
        let foot = top.min(if i > 0 { level(i - 1) } else { top }) - h;
        for (d, z, g) in [(1.15f32, h * 0.42, 1.12f32), (0.62, h - 0.42, 1.0)] {
            let z1 = foot + z;
            fbox(b, PaleStone, &f, (x - w * g, x + w * g), (-0.3, d), (foot, z1));
            // its sloped top
            let v = |x: f32, d: f32, z: f32| f.p(x, d, z);
            hexa(b, PaleStone, [v(x - w * g, -0.2, z1), v(x + w * g, -0.2, z1), v(x + w * g, d, z1), v(x - w * g, d, z1), v(x - w * g, -0.2, z1 + d * 0.8), v(x + w * g, -0.2, z1 + d * 0.8), v(x + w * g, 0.0, z1 + d * 0.8), v(x - w * g, 0.0, z1 + d * 0.8)]);
        }
        if edge == Edge::Balusters {
            post(b, f.p(x, 0.05, top + 0.1), f.ang(), 0.72, 1.25);
        }
    }
    // the back, the top and the ends, so it stands on its own
    for i in 0..n {
        let (x0, x1, top) = (i as f32 * bw, (i + 1) as f32 * bw, level(i));
        poly(b, PaleStone, &[f.p(x0, -ARCADE_DEEP, top - h), f.p(x1, -ARCADE_DEEP, top - h), f.p(x1, -ARCADE_DEEP, top), f.p(x0, -ARCADE_DEEP, top)], -f.n);
        poly(b, Stone, &[f.p(x0, -ARCADE_DEEP, top), f.p(x1, -ARCADE_DEEP, top), f.p(x1, 0.0, top), f.p(x0, 0.0, top)], Vec3::Z);
        // each bay's own ends show where the wall steps, and at both ends of it
        for (x, s) in [(x0, -1.0f32), (x1, 1.0)] {
            let next = if s < 0.0 { if i == 0 { top - h } else { level(i - 1) } } else if i + 1 == n { top - h } else { level(i + 1) };
            if next < top - 0.01 {
                poly(b, PaleStone, &[f.p(x, -ARCADE_DEEP, next), f.p(x, 0.0, next), f.p(x, 0.0, top), f.p(x, -ARCADE_DEEP, top)], f.u * s);
            }
        }
    }
}

/// A tall retaining wall or aqueduct of round arches for terracing a hill. The top edge of its face runs from `a` to
/// `c` (a balustrade stands about 4 ft above that), it is `h` metres tall below that line and 4.6 m thick, and it
/// faces the right hand of someone walking from `a` to `c`. Where `a` and `c` differ in height it steps down bay by bay. Very
/// tall ones get two rows of arches.
pub fn arcade_wall(a: Vec3, c: Vec3, h: f32) -> Building {
    let mut b = Builder::new();
    arcade(&mut b, a, c, h, (h * 0.62).clamp(4.5, 11.0), Edge::Balusters, 0);
    b.finish()
}

// ------------------------------------------------------------------------------------------------ the gate

/// A stretch of the great city's wall from `a` to `c` (its foot), `h` tall to the walk: tall blind arches between
/// buttresses, lit windows here and there, a crenelled walk on brackets. It faces the right hand of someone walking
/// from `a` to `c`; `flag` hangs a banner on its middle.
pub fn city_wall(a: Vec3, c: Vec3, h: f32, flag: bool) -> Building {
    let mut b = Builder::new();
    let up = Vec3::Z * h;
    arcade(&mut b, a + up, c + up, h, 9.0, Edge::Crenels, 3);
    if flag {
        let d = c - a;
        let f = Fr::new((a + c) * 0.5 + Vec3::Z * (h - 0.9), d.y.atan2(d.x)).at(0.0, 1.25, 0.0);
        banner(&mut b, &f, 2.2, h * 0.52, 0.4);
    }
    b.finish()
}

/// A round tower of the great city's wall, about 60 ft to its walk, with a tall slate cone; its foot at z = 0.
pub fn city_tower(seed: u64) -> Building {
    let mut b = Builder::new();
    let mut s = seed.wrapping_mul(0x9E3779B97F4A7C15) | 1;
    let (h, cone) = (18.5 + rnd(&mut s) * 2.5, 11.5 + rnd(&mut s) * 2.0);
    tower(&mut b, Vec3::ZERO, 4.7, h, cone, Top::Walk, true, 28, &mut s);
    b.finish()
}

/// An arrow slit: a dark cross in a dressed stone frame.
fn slit(b: &mut Builder, f: &Fr, z: f32) {
    fbox(b, PaleStone, f, (-0.42, 0.42), (-0.25, 0.10), (z - 0.25, z + 2.25));
    fbox(b, Iron, f, (-0.085, 0.085), (0.0, 0.13), (z, z + 2.0));
    fbox(b, Iron, f, (-0.27, 0.27), (0.0, 0.125), (z + 1.12, z + 1.32));
}

/// An eight-pointed star in gold, flat on a wall.
fn star(b: &mut Builder, f: &Fr, x: f32, z: f32, r: f32, d: f32) {
    for k in 0..8 {
        let a = k as f32 / 8.0 * TAU + FRAC_PI_2;
        let at = |a: f32, r: f32, d: f32| f.p(x + a.cos() * r, d, z + a.sin() * r);
        for s in [-1.0f32, 1.0] {
            // each point is two slopes meeting at a ridge
            let (o, tip, notch) = (at(a, 0.0, d + r * 0.16), at(a, r, d), at(a + s * PI / 8.0, r * 0.46, d));
            poly(b, Gold, &[o, tip, notch], f.n);
        }
    }
}

/// The city's great gate. It faces -Y; the road runs through along Y at x = 0, the ground is z = 0. The opening is 9 m
/// wide and 11 m high. Two huge round towers with bracketed walks and blue cones, an archway in two orders of wedge
/// stones with its portcullis drawn up, a lit gallery over it, crenels, a slate roof with dormers, pinnacles, red
/// banners and lanterns. About 40 m wide and 14 m deep; a town wall can run into the towers' sides at x = +-13.2, y = 2.
pub fn great_gate(seed: u64) -> Building {
    let mut b = Builder::new();
    let b = &mut b;
    let mut s = seed.wrapping_mul(0x9E3779B97F4A7C15) | 1;
    let (tx, ty, tr, th) = (13.2f32, 2.0f32, 6.2f32, 33.2f32);
    for side in [-1.0f32, 1.0] {
        let c = Vec3::new(side * tx, ty, 0.0);
        tower(b, c, tr, th, 17.5 + rnd(&mut s) * 0.4, Top::Walk, true, 40, &mut s);
        // arrow slits low down, turning round the tower
        for k in -2i32..=2 {
            slit(b, &Fr::round(c, -FRAC_PI_2 + k as f32 * PI / 6.0, tr), 5.4);
        }
        // flat ribs up the shaft between the windows, joined under the walk by small round arches
        let head = th - (tr * 0.55 + 2.6) - tr * 0.42;
        for k in 0..12 {
            let a = -FRAC_PI_2 + (k as f32 + 0.5) * PI / 6.0;
            let f = Fr::round(c, a, tr);
            fbox(b, PaleStone, &f, (-0.30, 0.30), (-0.2, 0.20), (th * 0.09, head + 0.1));
            fbox(b, PaleStone, &f, (-0.42, 0.42), (-0.2, 0.30), (th * 0.09 + 0.3, th * 0.09 + 0.95));
            for j in 0..3 {
                let g = Fr::round(c, a + (j as f32 + 0.5) * PI / 18.0, tr);
                band(b, PaleStone, &g, Hole { x: 0.0, sill: head - 0.95, spring: head - 0.50, r: 0.36, k: 1.0, segs: 8 }, 0.18, -0.2, 0.20);
            }
        }
        // the long banner on each tower's front, a little turned to the road
        let f = Fr::round(c + Vec3::Z * 25.2, -FRAC_PI_2 - side * 0.10, tr + 0.25);
        banner(b, &f, 3.3, 9.6, side * 1.3);
        // and standing on posts by the road, before and behind
        for (y, h) in [(-7.4f32, 2.5f32), (12.6, 2.5)] {
            let p = Vec3::new(side * 6.4, y, 0.0);
            let top = post(b, p, 0.0, 1.3, h);
            lantern(b, p + Vec3::Z * top, 2.3);
        }
    }
    // the gatehouse between them
    let (y0, y1, hw) = (-2.0f32, 9.0f32, 9.4f32);
    let wall = 18.6f32;
    let inner = Hole { x: 0.0, sill: 0.0, spring: 6.5, r: 4.5, k: 1.0, segs: 32 };
    let outer = Hole { x: 0.0, sill: 0.0, spring: 6.5, r: 5.5, k: 1.0, segs: 32 };
    for (f, front) in [(Fr::new(Vec3::new(0.0, y0, 0.0), 0.0), true), (Fr::new(Vec3::new(0.0, y1, 0.0), PI), false)] {
        holed_wall(b, PaleStone, &f, (-hw, hw), (0.0, wall), outer, 1.1);
        let back = f.at(0.0, -1.1, 0.0);
        // the second order, set back: a narrower ring of wall round the passage
        for w in 0..32 {
            let (o, i) = (arch(5.6, 1.0, 0.0, 32), arch(4.5, 1.0, 0.0, 32));
            let v = |p: [f32; 4]| back.p(p[0], 0.0, 6.5 + p[1]);
            poly(b, PaleStone, &[v(i[w]), v(i[w + 1]), v(o[w + 1]), v(o[w])], f.n);
        }
        for sd in [-1.0f32, 1.0] {
            poly(b, PaleStone, &[back.p(sd * 4.5, 0.0, 0.0), back.p(sd * 5.6, 0.0, 0.0), back.p(sd * 5.6, 0.0, 6.5), back.p(sd * 4.5, 0.0, 6.5)], f.n);
            // small round shafts in the corners of the jambs, with moulded feet and heads
            lathe(b, PaleStone, back.p(sd * 5.12, 0.36, 0.0), &[(0.42, 0.0), (0.42, 0.5), (0.24, 0.8), (0.24, 5.7), (0.30, 5.8), (0.44, 6.3), (0.44, 6.5)], 12, false);
        }
        voussoirs(b, PaleStone, &f, outer, 1.15, -0.5, 0.22, 21);
        voussoirs(b, PaleStone, &back, inner, 0.80, -0.4, 0.16, 19);
        band(b, PaleStone, &f, Hole { r: 6.75, sill: 6.2, segs: 40, ..outer }, 0.30, -0.1, 0.42);
        // the courses across the front, and the lit gallery between them
        fbox(b, PaleStone, &f, (-hw, hw), (-0.1, 0.30), (13.45, 13.75));
        fbox(b, PaleStone, &f, (-hw, hw), (-0.1, 0.45), (13.75, 13.95));
        for k in 0..7 {
            let x = (k as f32 - 3.0) * 1.95;
            lancet(b, &f, x, 14.4, 1.02, 2.9, PaleStone);
        }
        for k in 0..8 {
            let x = (k as f32 - 3.5) * 1.95;
            lathe(b, PaleStone, f.p(x, 0.22, 13.95), &[(0.20, 0.0), (0.20, 0.25), (0.12, 0.35), (0.12, 2.5), (0.22, 2.8), (0.22, 3.0)], 8, false);
        }
        // the walk on its brackets, crenels on it
        for k in 0..14 {
            let x = (k as f32 - 6.5) * 1.2;
            for (d, z) in [(0.35f32, 17.3f32), (0.7, 17.7), (1.0, 18.1)] {
                fbox(b, PaleStone, &f, (x - 0.24, x + 0.24), (-0.2, d), (z, z + 0.45));
            }
        }
        fbox(b, PaleStone, &f, (-hw, hw), (-1.4, 1.10), (18.5, 18.95));
        fbox(b, PaleStone, &f, (-hw, hw), (0.55, 1.05), (18.9, 19.9));
        for k in 0..8 {
            let x = (k as f32 - 3.5) * 2.1;
            if front && x.abs() < 2.2 {
                continue;
            }
            fbox(b, PaleStone, &f, (x - 0.62, x + 0.62), (0.55, 1.05), (19.85, 21.0));
            fbox(b, PaleStone, &f, (x - 0.70, x + 0.70), (0.47, 1.13), (21.0, 21.18));
        }
    }
    // a gabled crest over the arch, with the star, between two pinnacles
    let f = Fr::new(Vec3::new(0.0, y0 - 1.10, 0.0), 0.0);
    let g = |x: f32, d: f32, z: f32| f.p(x, d, z);
    for d in [0.06f32, -0.9] {
        poly(b, PaleStone, &[g(-2.3, d, 18.9), g(2.3, d, 18.9), g(2.3, d, 21.6), g(0.0, d, 25.8), g(-2.3, d, 21.6)], if d > 0.0 { f.n } else { -f.n });
    }
    for sd in [-1.0f32, 1.0] {
        poly(b, PaleStone, &[g(sd * 2.3, 0.06, 18.9), g(sd * 2.3, -0.9, 18.9), g(sd * 2.3, -0.9, 21.6), g(sd * 2.3, 0.06, 21.6)], f.u * sd);
        let (p, q) = (Vec3::new(sd * 2.6, 0.0, 21.2), Vec3::new(0.0, 0.0, 25.95));
        let v = |p: Vec3, d: f32, up: f32| g(p.x, d, p.z + up);
        hexa(b, Gold, [v(p, -1.0, 0.0), v(p, 0.22, 0.0), v(q, 0.22, 0.0), v(q, -1.0, 0.0), v(p, -1.0, 0.34), v(p, 0.22, 0.34), v(q, 0.22, 0.34), v(q, -1.0, 0.34)]);
        for k in 1..5 {
            let c = p.lerp(q, k as f32 / 5.0);
            b.boxr(Gold, g(c.x, -0.39, c.z + 0.5), Vec3::splat(0.32), Quat::from_rotation_y(FRAC_PI_2 / 2.0) * Quat::from_rotation_x(0.6));
        }
        pinnacle(b, g(sd * 3.15, -0.42, 18.9), 0.0, 1.05, 7.4);
    }
    ring(b, Gold, &f, 0.0, 21.9, (1.42, 1.66), (0.0, 0.26), 28);
    star(b, &f, 0.0, 21.9, 1.36, 0.10);
    finial(b, g(0.0, -0.4, 26.2), 2.6);
    // the crest over the keystone
    let f0 = Fr::new(Vec3::new(0.0, y0, 0.0), 0.0);
    lathe(b, PaleStone, f0.p(0.0, 0.0, 12.0), &[(0.0, 0.0), (0.55, 0.25), (0.75, 0.6), (0.75, 0.75)], 12, false);
    // the slate roof behind the crenels
    let rf = Fr::new(Vec3::new(0.0, (y0 + y1) / 2.0, 0.0), 0.0);
    poly(b, Stone, &[Vec3::new(-hw, y0, 18.95), Vec3::new(hw, y0, 18.95), Vec3::new(hw, y1, 18.95), Vec3::new(-hw, y1, 18.95)], Vec3::Z);
    fbox(b, PaleStone, &rf, (-hw + 0.5, hw - 0.5), (-4.0, 4.0), (18.9, 20.6));
    pitched(b, &rf, (-hw + 0.5, hw - 0.5), 4.0, 20.6, 7.6, 0.35, [false, false], Slate);
    for dir in [0.0f32, PI] {
        let g = Fr::new(rf.o, dir);
        for x in [-5.0f32, 5.0] {
            dormer(b, &g.at(x, 3.15, 22.0), 1.7, 1.7, 3.0);
        }
    }
    // the passage: its sides and vault, ribs across it
    let f = Fr::new(Vec3::new(0.0, y0 + 1.1, 0.0), 0.0);
    let deep = y1 - y0 - 2.2;
    soffit(b, PaleStone, &f, inner, -deep, 0.0);
    for k in 1..4 {
        let d = -deep * k as f32 / 4.0;
        band(b, PaleStone, &f.at(0.0, d, 0.0), Hole { r: 4.28, ..inner }, 0.30, -0.35, 0.35);
    }
    // the portcullis, drawn up: iron bars with points, still showing under the arch
    let d = -1.0;
    let low = 7.7;
    for k in -5i32..=5 {
        let x = k as f32 * 0.80;
        let top = 6.5 + (4.5f32 * 4.5 - x * x).max(0.0).sqrt();
        if top - low < 0.3 {
            continue;
        }
        fbox(b, Iron, &f, (x - 0.09, x + 0.09), (d - 0.09, d + 0.09), (low, top + 0.05));
        lathe(b, Iron, f.p(x, d, low - 0.42), &[(0.0, 0.0), (0.13, 0.30), (0.10, 0.45)], 4, true);
    }
    for k in 0..4 {
        let z = low + 0.35 + k as f32 * 0.80;
        let half = (4.5f32 * 4.5 - (z - 6.5) * (z - 6.5)).max(0.0).sqrt();
        fbox(b, Iron, &f, (-half, half), (d - 0.06, d + 0.06), (z - 0.08, z + 0.08));
    }
    // the doors, folded back along the passage, strapped with iron
    for sd in [-1.0f32, 1.0] {
        let x = sd * 4.5;
        let (xa, xb) = (x.min(x - sd * 0.22), x.max(x - sd * 0.22));
        b.boxa(Door, Vec3::new(xa, y0 + 3.6, 0.05), Vec3::new(xb, y0 + 7.8, 6.6));
        for z in [0.9f32, 2.6, 4.3, 5.9] {
            b.boxa(Iron, Vec3::new((x - sd * 0.28).min(x - sd * 0.2), y0 + 3.7, z), Vec3::new((x - sd * 0.28).max(x - sd * 0.2), y0 + 7.7, z + 0.2));
        }
    }
    std::mem::replace(b, Builder::new()).finish()
}

// ------------------------------------------------------------------------------------------------ the castle

/// A wall's face with a round opening through it, its side `depth` deep.
fn round_holed_wall(b: &mut Builder, f: &Fr, x: (f32, f32), z: (f32, f32), at: (f32, f32), r: f32, depth: f32, segs: u32) {
    let (cx, cz) = at;
    for (x0, x1) in [(x.0, cx - r), (cx + r, x.1)] {
        poly(b, PaleStone, &[f.p(x0, 0.0, z.0), f.p(x1, 0.0, z.0), f.p(x1, 0.0, z.1), f.p(x0, 0.0, z.1)], f.n);
    }
    for k in 0..segs / 2 {
        let (a0, a1) = (k as f32 / segs as f32 * TAU, (k + 1) as f32 / segs as f32 * TAU);
        for (s, edge) in [(1.0f32, z.1), (-1.0, z.0)] {
            let v = |a: f32| (cx - a.cos() * r, cz + s * a.sin() * r);
            let (p, q) = (v(a0), v(a1));
            poly(b, PaleStone, &[f.p(p.0, 0.0, p.1), f.p(q.0, 0.0, q.1), f.p(q.0, 0.0, edge), f.p(p.0, 0.0, edge)], f.n);
        }
    }
    for k in 0..segs {
        let (a0, a1) = (k as f32 / segs as f32 * TAU, (k + 1) as f32 / segs as f32 * TAU);
        let v = |a: f32, d: f32| f.p(cx + a.cos() * r, d, cz + a.sin() * r);
        let n = |a: f32| -(f.u * a.cos() + Vec3::Z * a.sin());
        patch(b, PaleStone, [v(a0, -depth), v(a1, -depth), v(a1, 0.0), v(a0, 0.0)], [n(a0), n(a1), n(a1), n(a0)], [[a0 * r, 0.0], [a1 * r, 0.0], [a1 * r, depth], [a0 * r, depth]]);
    }
}

/// A rose window `r` in radius, its glass `deep` behind the wall's face: stone mouldings round it, and tracery of
/// gold: rings, petals with round heads, a ring of small round lights, the eight-pointed star in its heart.
fn rose(b: &mut Builder, f: &Fr, cx: f32, cz: f32, r: f32, deep: f32, petals: u32) {
    let segs = petals * 4;
    // the glass, laid out round the middle so its panes turn with the petals
    let steps = [0.0f32, 0.27, 0.50, 0.745, 1.0];
    for w in steps.windows(2) {
        for k in 0..segs {
            let (a0, a1) = (k as f32 / segs as f32 * TAU, (k + 1) as f32 / segs as f32 * TAU);
            let at = |a: f32, q: f32| f.p(cx + a.cos() * r * q, -deep, cz + a.sin() * r * q);
            let across = (w[1] * r * TAU / 3.2).round().max(1.0) * 1.6;
            let uv = |k: u32, q: f32| [k as f32 / segs as f32 * across, q * r * 0.7];
            // (lit petals; deep blue glass behind the small round lights and in the heart, so they stand out)
            let s = if w[0] < 0.2 || w[0] > 0.7 { Glass } else { LitGlass };
            let uv = |k: u32, q: f32| if s == Glass { [k as f32 * 0.02, 0.75] } else { uv(k, q) };
            patch(b, s, [at(a0, w[0]), at(a1, w[0]), at(a1, w[1]), at(a0, w[1])], [f.n; 4], [uv(k, w[0]), uv(k + 1, w[0]), uv(k + 1, w[1]), uv(k, w[1])]);
        }
    }
    let t = r * 0.034;
    let (back, front) = (-deep, -deep + r * 0.09);
    // the mouldings round it, stepping out of the wall
    ring(b, PaleStone, f, cx, cz, (r, r * 1.045), (-0.2, 0.34), segs);
    ring(b, PaleStone, f, cx, cz, (r * 1.045, r * 1.13), (-0.2, 0.60), segs);
    ring(b, Gold, f, cx, cz, (r * 1.13, r * 1.155), (-0.2, 0.40), segs);
    ring(b, Gold, f, cx, cz, (r * 0.945, r), (back, front + r * 0.05), segs);
    let ray = |a: f32| f.u * a.cos() + Vec3::Z * a.sin();
    let mid = f.p(cx, 0.0, cz);
    // small round lights between the petals' heads and the rim
    for k in 0..petals {
        let a = (k as f32 + 0.5) / petals as f32 * TAU;
        let c = (a.cos() * r * 0.852, a.sin() * r * 0.852);
        let rr = (PI / petals as f32 * r * 0.82).min(r * 0.093);
        ring(b, Gold, f, cx + c.0, cz + c.1, (rr - t * 0.9, rr), (back, front), 12);
        let disc: Vec<Vec3> = (0..12).map(|j| (j as f32 / 12.0 * TAU, rr - t * 0.4)).map(|(q, w)| f.p(cx + c.0 + q.cos() * w, back + 0.05, cz + c.1 + q.sin() * w)).collect();
        poly(b, LitGlass, &disc, f.n);
        // knobs on the outer moulding
        let k2 = ray((k as f32 + 0.5) / petals as f32 * TAU) * r * 1.088;
        b.boxr(Gold, mid + k2 + f.n * 0.62, Vec3::splat(r * 0.045), Quat::from_rotation_z(f.ang()) * Quat::from_rotation_y(-a + FRAC_PI_2 / 2.0));
    }
    // the petals: spokes from the heart, each pair joined by a round head
    let (r0, r1) = (r * 0.27, r * 0.63);
    for k in 0..petals {
        let a = k as f32 / petals as f32 * TAU;
        let d = ray(a);
        let side = f.n.cross(d);
        let v = |q: f32, w: f32, o: f32| mid + d * q + side * w + f.n * o;
        hexa(b, Gold, [v(r0, -t * 0.55, back), v(r0, t * 0.55, back), v(r1, t * 0.7, back), v(r1, -t * 0.7, back), v(r0, -t * 0.55, front), v(r0, t * 0.55, front), v(r1, t * 0.7, front), v(r1, -t * 0.7, front)]);
        let am = a + PI / petals as f32;
        let hr = r1 * (PI / petals as f32).tan();
        // the head: a half ring outward
        let c = mid + ray(am) * (r1 / (PI / petals as f32).cos());
        let (od, os) = (ray(am), f.n.cross(ray(am)));
        for j in 0..6 {
            let (b0, b1) = (-FRAC_PI_2 + j as f32 / 6.0 * PI, -FRAC_PI_2 + (j + 1) as f32 / 6.0 * PI);
            let w = |b: f32, q: f32, o: f32| c + od * b.cos() * q + os * b.sin() * q + f.n * o;
            let (i, o) = (hr - t * 0.6, hr + t * 0.6);
            hexa(b, Gold, [w(b0, i, back), w(b0, o, back), w(b1, o, back), w(b1, i, back), w(b0, i, front), w(b0, o, front), w(b1, o, front), w(b1, i, front)]);
        }
    }
    ring(b, Gold, f, cx, cz, (r0 - t * 1.1, r0 + t * 0.6), (back, front + r * 0.02), segs);
    star(b, f, cx, cz, r * 0.215, front);
    ring(b, Gold, f, cx, cz, (r * 0.05, r * 0.075), (back, front + r * 0.06), 16);
}

/// Gold-edged stone copings up a gable from (+-half, z0) to (0, z1) on a wall's face, with leaf knobs and a finial.
fn coping(b: &mut Builder, f: &Fr, half: f32, z0: f32, z1: f32, d: (f32, f32), t: f32) {
    for s in [-1.0f32, 1.0] {
        let (p, q) = (Vec3::new(s * half, 0.0, z0), Vec3::new(0.0, 0.0, z1));
        let v = |p: Vec3, d: f32, up: f32| f.p(p.x, d, p.z + up);
        let slab = |b: &mut Builder, m: Surface, d: (f32, f32), u0: f32, u1: f32| hexa(b, m, [v(p, d.0, u0), v(p, d.1, u0), v(q, d.1, u0), v(q, d.0, u0), v(p, d.0, u1), v(p, d.1, u1), v(q, d.1, u1), v(q, d.0, u1)]);
        slab(b, PaleStone, d, -t, t);
        slab(b, Gold, ((d.1 - 0.62).max(d.0 + 0.1), d.1 - 0.05), t, t * 1.35);
        slab(b, Slate, (d.0 + 0.05, (d.1 - 0.62).max(d.0 + 0.1)), t * 0.9, t * 1.1);
        let n = ((q - p).length() / (t * 4.5)).round().max(2.0) as u32;
        for k in 1..n {
            let c = p.lerp(q, k as f32 / n as f32);
            let at = f.p(c.x, d.1 - t * 0.6, c.z + t * 1.7);
            lathe(b, PaleStone, at, &[(t * 0.25, -t * 0.6), (t * 0.62, t * 0.1), (t * 0.42, t * 0.5), (0.0, t * 1.0)], 5, false);
        }
    }
    finial(b, f.p(0.0, (d.0 + d.1) / 2.0, z1 + t), t * 8.0);
}

/// Half an arch leaning from a pier to a high wall, in the plane of `f`: from (x0, z0) up to (x1, z1), `w` thick.
fn flyer(b: &mut Builder, f: &Fr, x0: f32, z0: f32, x1: f32, z1: f32, w: f32) {
    let n = 10;
    let dz = z1 - z0;
    let under = |t: f32| {
        let a = t * FRAC_PI_2;
        (x0 + (x1 - x0) * (1.0 - a.cos()), z0 + dz * a.sin())
    };
    let top = |x: f32| {
        let k = (x - x0) / (x1 - x0);
        z0 + dz * 0.86 + (dz * 0.14 + 1.5) * k + 0.4
    };
    for i in 0..n {
        let (p, q) = (under(i as f32 / n as f32), under((i + 1) as f32 / n as f32));
        for s in [-1.0f32, 1.0] {
            let d = s * w / 2.0;
            poly(b, PaleStone, &[f.p(p.0, d, p.1), f.p(q.0, d, q.1), f.p(q.0, d, top(q.0)), f.p(p.0, d, top(p.0))], f.n * s);
        }
        let down = (Vec3::Z * (p.0 - q.0).abs() - f.u * (x1 - x0).signum() * (q.1 - p.1)).normalize() * -1.0;
        poly(b, PaleStone, &[f.p(p.0, -w / 2.0, p.1), f.p(p.0, w / 2.0, p.1), f.p(q.0, w / 2.0, q.1), f.p(q.0, -w / 2.0, q.1)], down);
        // its coping
        let o = w / 2.0 + 0.12;
        hexa(b, PaleStone, [f.p(p.0, -o, top(p.0)), f.p(p.0, o, top(p.0)), f.p(q.0, o, top(q.0)), f.p(q.0, -o, top(q.0)), f.p(p.0, -o, top(p.0) + 0.3), f.p(p.0, o, top(p.0) + 0.3), f.p(q.0, o, top(q.0) + 0.3), f.p(q.0, -o, top(q.0) + 0.3)]);
    }
}

/// A tall stepped buttress pier with a needle on it: `f` at the middle of its foot, `w` wide, standing out `d`,
/// `h` to the needle's foot.
fn buttress(b: &mut Builder, f: &Fr, w: f32, d: f32, h: f32, needle: f32) {
    for (k, (dd, z)) in [(d, h * 0.46), (d * 0.72, h * 0.80), (d * 0.48, h)].into_iter().enumerate() {
        let g = w / 2.0 * (1.0 - k as f32 * 0.04);
        fbox(b, PaleStone, f, (-g, g), (-0.3, dd), (0.0, z));
        let v = |x: f32, d: f32, z: f32| f.p(x, d, z);
        let o = g + 0.12;
        hexa(b, PaleStone, [v(-o, -0.2, z), v(o, -0.2, z), v(o, dd + 0.14, z), v(-o, dd + 0.14, z), v(-g, -0.2, z + dd * 0.55), v(g, -0.2, z + dd * 0.55), v(g, dd * 0.4, z + dd * 0.4), v(-g, dd * 0.4, z + dd * 0.4)]);
    }
    if needle > 0.0 {
        pinnacle(b, f.p(0.0, d * 0.2, h), f.ang(), w * 0.78, needle);
    }
}

/// A long hall under a steep slate roof, its ridge along `f.u` from x0 to x1, `half` deep each way, standing from z0
/// to its eaves: a storey of small windows, tall ones over them, buttresses with needles between, a cornice with
/// a balustrade's worth of small arches, dormers.
#[allow(clippy::too_many_arguments)]
fn hall(b: &mut Builder, f: &Fr, x: (f32, f32), half: f32, z: (f32, f32), rise: f32, bays: u32, ends: [bool; 2]) {
    let (z0, z1) = z;
    fbox(b, PaleStone, f, x, (-half, half), (z0 - 1.0, z1));
    fbox(b, PaleStone, f, (x.0 - 0.25, x.1 + 0.25), (-half - 0.25, half + 0.25), (z0 - 1.0, z0 + 1.0));
    fbox(b, PaleStone, f, (x.0 - 0.18, x.1 + 0.18), (-half - 0.18, half + 0.18), (z1 - 0.7, z1 - 0.2));
    fbox(b, PaleStone, f, (x.0 - 0.38, x.1 + 0.38), (-half - 0.38, half + 0.38), (z1 - 0.3, z1 + 0.15));
    let bw = (x.1 - x.0) / bays as f32;
    let h = z1 - z0;
    let low = if h > 11.0 { h * 0.30 } else { 0.0 };
    for side in [0.0f32, PI] {
        let g = Fr { u: if side == 0.0 { f.u } else { -f.u }, n: if side == 0.0 { f.n } else { -f.n }, ..*f };
        let g = g.at(0.0, half, 0.0);
        let sx = if side == 0.0 { 1.0 } else { -1.0 };
        for i in 0..bays {
            let m = sx * (x.0 + (i as f32 + 0.5) * bw);
            if low > 0.0 {
                for o in [-0.2f32, 0.2] {
                    lancet(b, &g, m + o * bw, z0 + 1.4, bw * 0.17, low - 1.5, PaleStone);
                }
                fbox(b, PaleStone, &g, (m - bw / 2.0, m + bw / 2.0), (-0.1, 0.22), (z0 + low, z0 + low + 0.3));
            }
            lancet(b, &g, m, z0 + low + 1.3, bw * 0.46, h - low - 2.6, PaleStone);
            // small blind arches under the cornice
            let n = (bw / 1.2) as u32;
            for j in 0..n {
                let xx = m - bw / 2.0 + (j as f32 + 0.5) * bw / n as f32;
                fbox(b, PaleStone, &g, (xx - 0.14, xx + 0.14), (-0.1, 0.30), (z1 - 1.1, z1 - 0.65));
            }
            if i % 2 == 0 {
                let w = (bw * 0.42).min(2.0);
                // (sitting on the roof's steep part, a quarter of the way up)
                let t = 0.30;
                let d = -half * t * 1.0;
                dormer(b, &g.at(m, d + 0.35, z1 + rise * t - 0.2), w, w * 1.15, w * 1.5);
            }
        }
        for i in 0..=bays {
            let m = sx * (x.0 + i as f32 * bw);
            buttress(b, &g.at(m, 0.0, z0), bw * 0.17, 1.25, h - 0.6, bw * 0.85);
        }
    }
    pitched(b, f, x, half, z1, rise, 0.45, ends, Slate);
    // its open ends: three tall lights and a small round one in the gable
    for (e, xx, turn) in [(ends[0], x.0, -FRAC_PI_2), (ends[1], x.1, FRAC_PI_2)] {
        if e {
            let g = Fr::new(f.p(xx, 0.0, 0.0), f.ang() + turn);
            for k in -1i32..=1 {
                lancet(b, &g, k as f32 * half * 0.55, z0 + low + 1.3, half * 0.36, h - low - 2.4 + if k == 0 { 1.0 } else { 0.0 }, PaleStone);
            }
            rose_small(b, &g, 0.0, z1 + rise * 0.36, half * 0.20);
        }
    }
}

/// A gabled front for a hall's end, on the plane `f` (its middle at the foot): `half` wide each way, walls to `h`,
/// peak `rise` above, tall lights in a stepped row, a small rose over them, needles at its corners.
fn gable_front(b: &mut Builder, f: &Fr, half: f32, h: f32, rise: f32, door: bool) {
    let deep = 1.4;
    for (d, s) in [(0.0f32, 1.0f32), (-deep, -1.0)] {
        poly(b, PaleStone, &[f.p(-half, d, 0.0), f.p(half, d, 0.0), f.p(half, d, h), f.p(0.0, d, h + rise), f.p(-half, d, h)], f.n * s);
    }
    for s in [-1.0f32, 1.0] {
        poly(b, PaleStone, &[f.p(s * half, 0.0, 0.0), f.p(s * half, -deep, 0.0), f.p(s * half, -deep, h), f.p(s * half, 0.0, h)], f.u * s);
    }
    coping(b, f, half + 0.35, h - 0.1, h + rise + 0.25, (-deep - 0.1, 0.42), 0.28);
    let base = if door { h * 0.36 } else { h * 0.12 };
    let w = half * 0.40;
    lancet(b, f, 0.0, base, w * 1.15, h * 1.02 - base, PaleStone);
    for s in [-1.0f32, 1.0] {
        lancet(b, f, s * half * 0.52, base, w, h * 0.86 - base, PaleStone);
        buttress(b, &f.at(s * (half - 0.1), 0.0, 0.0), half * 0.22, 1.5, h - 0.4, half * 1.0);
    }
    fbox(b, PaleStone, f, (-half, half), (-0.1, 0.25), (base - 0.95, base - 0.6));
    let r = half * 0.24;
    rose_small(b, f, 0.0, h + rise * 0.36, r);
    if door {
        portal(b, f, half * 0.34, h * 0.13, 3);
    }
}

/// A small round window with six lights.
fn rose_small(b: &mut Builder, f: &Fr, x: f32, z: f32, r: f32) {
    let segs = 24;
    let pts: Vec<Vec3> = (0..segs).map(|k| f.p(x + (k as f32 / segs as f32 * TAU).cos() * r, 0.06, z + (k as f32 / segs as f32 * TAU).sin() * r)).collect();
    poly(b, LitGlass, &pts, f.n);
    ring(b, PaleStone, f, x, z, (r * 0.98, r * 1.24), (-0.2, 0.36), segs);
    ring(b, Gold, f, x, z, (r * 0.90, r * 0.99), (0.0, 0.26), segs);
    for k in 0..6 {
        let a = (k as f32 + 0.5) / 6.0 * TAU;
        ring(b, Gold, f, x + a.cos() * r * 0.58, z + a.sin() * r * 0.58, (r * 0.22, r * 0.29), (0.05, 0.18), 8);
    }
    ring(b, Gold, f, x, z, (r * 0.18, r * 0.27), (0.05, 0.2), 10);
}

/// A deep pointed doorway standing out of a wall: `orders` rings stepping back to a pair of doors under a lit head,
/// round shafts in the steps, a steep gable over it all. `r` is the outer half width, `spring` where it curves.
fn portal(b: &mut Builder, f: &Fr, r: f32, spring: f32, orders: u32) {
    let k = 1.9;
    let out = orders as f32 * 0.62 + 0.35;
    let step = r * 0.105;
    let g = f.at(0.0, out, 0.0);
    let half = r * 1.36;
    let peak = spring + arch_height(r, k) * 1.42 + r * 0.25;
    let side = spring + arch_height(r, k) * 0.52;
    let line = |x: f32| side + (peak - side) * (1.0 - x.abs() / half);
    let first = Hole { x: 0.0, sill: 0.0, spring, r, k, segs: 20 };
    holed_gable(b, PaleStone, &g, (-half, half), 0.0, line, first, 0.62);
    for s in [-1.0f32, 1.0] {
        poly(b, PaleStone, &[g.p(s * half, 0.0, 0.0), g.p(s * half, -out - 0.2, 0.0), g.p(s * half, -out - 0.2, side), g.p(s * half, 0.0, side)], g.u * s);
        poly(b, PaleStone, &[g.p(s * half, 0.0, side), g.p(s * half, -out - 0.2, side), g.p(0.0, -out - 0.2, peak), g.p(0.0, 0.0, peak)], g.u * s * (peak - side) + Vec3::Z * half);
        pinnacle(b, g.p(s * (half + r * 0.13), -0.3, 0.0), g.ang(), r * 0.30, side * 1.55);
    }
    coping(b, &g, half, side, peak, (-0.5, 0.34), r * 0.055);
    ring(b, Gold, &g, 0.0, spring + arch_height(r, k) + (peak - spring - arch_height(r, k)) * 0.40, (r * 0.12, r * 0.17), (0.0, 0.16), 16);
    for i in 0..orders {
        let ri = r - step * i as f32;
        let h = Hole { r: ri, ..first };
        let d = -(i as f32) * 0.62;
        band(b, if i % 2 == 0 { PaleStone } else { Gold }, &g.at(0.0, d, 0.0), Hole { r: ri, sill: spring, ..first }, step * 0.42, -0.2, 0.13);
        // the step back to the next order
        let inner = arch(ri - step, k, 0.0, 20);
        let outer = arch(ri, k, 0.0, 20);
        let gg = g.at(0.0, d - 0.62, 0.0);
        for w in 0..inner.len() - 1 {
            let v = |p: [f32; 4]| gg.p(p[0], 0.0, spring + p[1]);
            poly(b, PaleStone, &[v(inner[w]), v(inner[w + 1]), v(outer[w + 1]), v(outer[w])], g.n);
        }
        for s in [-1.0f32, 1.0] {
            poly(b, PaleStone, &[gg.p(s * (ri - step), 0.0, 0.0), gg.p(s * ri, 0.0, 0.0), gg.p(s * ri, 0.0, spring), gg.p(s * (ri - step), 0.0, spring)], g.n);
            lathe(b, PaleStone, gg.p(s * (ri - step * 0.42), 0.26, 0.0), &[(0.26, 0.0), (0.26, 0.35), (0.15, 0.6), (0.15, spring - 0.75), (0.28, spring - 0.2), (0.28, spring)], 8, false);
        }
        soffit(b, PaleStone, &gg, Hole { r: ri - step, ..h }, if i + 1 == orders { -0.35 } else { -0.62 }, 0.0);
    }
    // the doors and the lit head over them
    let ri = r - step * orders as f32;
    let back = f.at(0.0, 0.06, 0.0);
    let h = Hole { r: ri, ..first };
    pane(b, LitGlass, &back, h, 0.0);
    fbox(b, Gold, &back, (-ri, ri), (-0.1, 0.28), (spring - 0.35, spring));
    for s in [-1.0f32, 1.0] {
        let (xa, xb) = (s * 0.06, s * ri);
        fbox(b, Door, &back, (xa.min(xb), xa.max(xb)), (-0.1, 0.14), (0.0, spring - 0.3));
        for j in 1..4 {
            let z = (spring - 0.3) * j as f32 / 4.0;
            fbox(b, Gold, &back, (xa.min(xb), xa.max(xb)), (0.0, 0.18), (z - 0.09, z + 0.09));
        }
    }
    fbox(b, PaleStone, &back, (-0.13, 0.13), (-0.1, 0.30), (0.0, spring));
    ring(b, Gold, &back, 0.0, spring + arch_height(ri, k) * 0.42, (ri * 0.30, ri * 0.38), (0.0, 0.2), 16);
    for s in [-1.0f32, 1.0] {
        band(b, Gold, &back, Hole { x: s * ri * 0.5, sill: spring, spring, r: ri * 0.44, k: 1.5, segs: 8 }, ri * 0.055, 0.0, 0.18);
    }
}

/// A flight of steps rising from y0 (at z0) to y1 (at z1), `half` wide each way, between stone walls with balustrades,
/// a lantern on a post at each corner.
fn stairs(b: &mut Builder, half: f32, y: (f32, f32), z: (f32, f32)) {
    let n = ((z.1 - z.0) / 0.32).round() as u32;
    let (dy, dz) = ((y.1 - y.0) / n as f32, (z.1 - z.0) / n as f32);
    for i in 0..n {
        let (ya, zt) = (y.0 + i as f32 * dy, z.0 + (i + 1) as f32 * dz);
        poly(b, Stone, &[Vec3::new(-half, ya, zt), Vec3::new(half, ya, zt), Vec3::new(half, ya + dy, zt), Vec3::new(-half, ya + dy, zt)], Vec3::Z);
        poly(b, PaleStone, &[Vec3::new(-half, ya, zt - dz), Vec3::new(half, ya, zt - dz), Vec3::new(half, ya, zt), Vec3::new(-half, ya, zt)], -Vec3::Y);
    }
    for s in [-1.0f32, 1.0] {
        let (xa, xb) = (s * half, s * (half + 1.3));
        let (x0, x1) = (xa.min(xb), xa.max(xb));
        hexa(b, PaleStone, [Vec3::new(x0, y.0 - 0.4, z.0 - 1.0), Vec3::new(x1, y.0 - 0.4, z.0 - 1.0), Vec3::new(x1, y.1 + 0.4, z.0 - 1.0), Vec3::new(x0, y.1 + 0.4, z.0 - 1.0), Vec3::new(x0, y.0 - 0.4, z.0 + 0.5), Vec3::new(x1, y.0 - 0.4, z.0 + 0.5), Vec3::new(x1, y.1 + 0.4, z.1 + 0.5), Vec3::new(x0, y.1 + 0.4, z.1 + 0.5)]);
        // blind arches along the wall's outer face, climbing with the steps, a moulding under the rail
        let side = Fr::new(Vec3::new(xb, 0.0, 0.0), s * FRAC_PI_2);
        let run = y.1 - y.0;
        let m = (run / 3.4).round() as u32;
        for i in 0..m {
            let yy = y.0 + (i as f32 + 0.5) * run / m as f32;
            let r = run / m as f32 * 0.36;
            let top = z.0 + (z.1 - z.0) * (i as f32 + 0.5) / m as f32 - 0.75 - r * dz / dy;
            if top - r - z.0 < 0.5 {
                continue;
            }
            let h = Hole { x: yy * s, sill: z.0 + 0.02, spring: top - r, r, k: 1.0, segs: 12 };
            pane(b, Stone, &side, h, 0.03);
            band(b, PaleStone, &side, h, 0.28, -0.1, 0.24);
        }
        let (a0, a1) = (side.p(y.0 * s, 0.1, z.0 + 0.32), side.p(y.1 * s, 0.1, z.1 + 0.32));
        bar(b, PaleStone, a0, a1, 0.34);
        let x = (x0 + x1) / 2.0;
        let (p, q) = (Vec3::new(x, y.0 + 0.7, z.0 + 0.55 + dz / dy * 1.0), Vec3::new(x, y.1 - 0.7, z.1 + 0.55 - dz / dy * 1.0));
        balustrade(b, p, q, 1.15, 0.7, 5);
        for (yy, zz) in [(y.0, z.0), (y.1, z.1)] {
            let c = Vec3::new(x, yy, zz + 0.3);
            let top = post(b, c, 0.0, 1.5, 2.0);
            lantern(b, c + Vec3::Z * top, 2.2);
        }
    }
}

/// Who's outdoors at the `grand_castle`, in its own measure (before it's scaled): the watch (where, on its floors),
/// the middles of groups who've stopped to talk, and walks with how many are on each. All face away from the castle.
pub struct CastleFolk {
    pub watch: Vec<Vec3>,
    pub groups: Vec<Vec3>,
    pub walks: Vec<(Vec<Vec3>, usize)>,
}

/// How high the water stands in a `grand_fountain`'s basin and in its bowl, and how far across each reaches (metres).
pub const FOUNTAIN_WATER: [(f32, f32); 2] = [(0.72, 6.35), (3.52, 2.45)];

/// A palace's fountain, some 15 m across and 7 m tall: a wide basin with a moulded rim to sit on, a turned stem in
/// its middle carrying a scalloped bowl, and a gilded finial.
pub fn grand_fountain() -> Building {
    let mut b = Builder::new();
    let z = Vec3::ZERO;
    lathe(&mut b, PaleStone, z, &[(7.7, -0.6), (7.7, 0.16), (7.25, 0.2), (7.25, 0.3), (6.95, 0.42), (6.9, 0.72), (7.05, 0.84), (7.3, 0.9), (7.34, 1.02), (7.2, 1.1), (6.5, 1.1), (6.4, 1.02), (6.4, 0.1), (0.0, 0.1)], 48, false);
    lathe(&mut b, PaleStone, z, &[(1.5, 0.0), (1.5, 0.95), (1.32, 1.05), (1.0, 1.15), (0.62, 1.45), (0.5, 1.9), (0.62, 2.3), (0.86, 2.55), (0.7, 2.7), (0.95, 2.85), (1.9, 3.1), (2.65, 3.45), (2.85, 3.62), (2.85, 3.72), (2.55, 3.72), (2.45, 3.5), (1.0, 3.3), (0.0, 3.3)], 32, false);
    lathe(&mut b, PaleStone, z, &[(0.55, 3.2), (0.42, 3.7), (0.3, 4.1), (0.36, 4.5), (0.55, 4.8), (0.42, 4.95), (0.6, 5.05), (1.05, 5.3), (1.12, 5.42), (0.95, 5.42), (0.0, 5.3)], 24, false);
    lathe(&mut b, Gold, z, &[(0.3, 5.3), (0.16, 5.6), (0.3, 5.85), (0.42, 6.15), (0.34, 6.45), (0.14, 6.7), (0.05, 7.1), (0.0, 7.3)], 16, false);
    // posts round the basin, a gilded ball on each
    for k in 0..8 {
        let a = (k as f32 + 0.5) * PI / 4.0;
        let c = Vec3::new(a.cos() * 7.1, a.sin() * 7.1, 0.0);
        lathe(&mut b, PaleStone, c, &[(0.42, 0.0), (0.42, 1.25), (0.5, 1.32), (0.5, 1.42), (0.3, 1.5), (0.0, 1.5)], 8, true);
        lathe(&mut b, Gold, c, &[(0.12, 1.48), (0.26, 1.64), (0.28, 1.8), (0.18, 1.98), (0.0, 2.05)], 12, false);
    }
    b.finish()
}

/// The paved forecourt before the `grand_castle` (x, then y), its fountains and its lamps.
pub const FORECOURT: [(f32, f32); 2] = [(-84.0, 84.0), (-92.0, -24.0)];
pub const FORECOURT_FOUNTAINS: [Vec3; 2] = [Vec3::new(-30.0, -66.0, 0.0), Vec3::new(30.0, -66.0, 0.0)];
pub fn forecourt_lamps() -> Vec<Vec3> {
    let row = |x: f32, y: f32| [Vec3::new(-x, y, 0.0), Vec3::new(x, y, 0.0)];
    [(12.0, -90.0), (30.0, -90.0), (48.0, -90.0), (66.0, -90.0), (81.0, -72.0), (81.0, -48.0), (46.0, -46.0), (17.0, -73.0)].into_iter().flat_map(|(x, y)| row(x, y)).collect()
}

pub fn grand_castle_folk() -> CastleFolk {
    let (t1, t0, t2) = (11.0f32, 6.5f32, 20.0f32);
    let v = Vec3::new;
    let mut f = CastleFolk { watch: Vec::new(), groups: Vec::new(), walks: Vec::new() };
    for s in [-1.0f32, 1.0] {
        // the top of each stair, the great door, then along the terraces' edges
        f.watch.extend([v(s * 8.8, -38.4, t1), v(s * 6.6, -17.8, t2), v(s * 6.0, -14.6, t2)]);
        f.watch.extend([18.0, 27.0, 36.0].map(|x| v(s * x, -38.6, t1)));
        f.watch.extend([23.0, 37.0, 51.0].map(|x| v(s * x, -18.6, t2)));
        f.watch.extend([50.0, 62.0, 74.0].map(|x| v(s * x, -23.4, t0)));
        f.groups.extend([v(s * 17.0, -33.0, t1), v(s * 25.0, -26.0, t1), v(s * 33.0, -33.5, t1), v(s * 30.0, -17.4, t2), v(s * 44.0, -17.4, t2)]);
        f.walks.push((vec![v(s * 12.0, -36.6, t1), v(s * 40.0, -36.6, t1), v(s * 40.0, -23.5, t1), v(s * 12.0, -23.5, t1)], 6));
    }
    // the forecourt: round its two fountains, by the lamps, and across it
    for s in [-1.0f32, 1.0] {
        f.groups.extend([v(s * 24.5, -68.0, 0.0), v(s * 34.0, -61.0, 0.0), v(s * 36.0, -72.0, 0.0), v(s * 15.0, -84.0, 0.0), v(s * 52.0, -80.0, 0.0), v(s * 60.0, -52.0, 0.0)]);
        f.walks.push((vec![v(s * 6.0, -88.0, 0.0), v(s * 20.0, -78.0, 0.0), v(s * 66.0, -78.0, 0.0), v(s * 66.0, -48.0, 0.0), v(s * 18.0, -48.0, 0.0), v(s * 18.0, -74.0, 0.0)], 7));
        f.watch.extend([v(s * 13.2, -60.5, 0.0), v(s * 9.0, -90.0, 0.0)]);
    }
    // up the great stairs to the door and down again
    let up = |x: f32| [v(x, -59.0, 0.0), v(x, -40.0, t1), v(x, -36.0, t1), v(x, -20.0, t2), v(x, -14.5, t2)];
    f.walks.push((up(3.4).into_iter().chain(up(-3.4).into_iter().rev()).collect(), 16));
    f
}

/// The terraces every palace stands on: the middle one (up the great stair, 11 m), the sides (6.5 m) and the upper one
/// (20 m, from x -58 to 58 and y -20 to 55), their arches, balustrades and stairs.
fn terraces(b: &mut Builder) {
    let (t1, t0, t2) = (11.0f32, 6.5f32, 20.0f32);
    let v = Vec3::new;
    let floor = |b: &mut Builder, x: (f32, f32), y: (f32, f32), z: f32| poly(b, Stone, &[v(x.0, y.0, z), v(x.1, y.0, z), v(x.1, y.1, z), v(x.0, y.1, z)], Vec3::Z);
    floor(b, (-42.0, 42.0), (-40.0, -19.0), t1);
    floor(b, (-80.0, 80.0), (-25.0, 50.0), t0);
    floor(b, (-58.0, 58.0), (-20.0, 55.0), t2);
    // the middle one's front either side of the stair, and its returns
    for sd in [-1.0f32, 1.0] {
        let run = |b: &mut Builder, p: Vec3, q: Vec3, h: f32, bay: f32, e: Edge, lit: u32| {
            // (mirrored: walked the other way, so it still faces out)
            let m = |p: Vec3| v(p.x * sd, p.y, p.z);
            if sd > 0.0 { arcade(b, m(p), m(q), h, bay, e, lit) } else { arcade(b, m(q), m(p), h, bay, e, lit) }
        };
        run(b, v(11.6, -40.0, t1), v(42.0, -40.0, t1), t1, 6.0, Edge::Balusters, 2);
        run(b, v(42.0, -40.0, t1), v(42.0, -25.0, t1), t1, 5.0, Edge::Balusters, 0);
        run(b, v(42.0, -25.0, t0), v(80.0, -25.0, t0), t0, 4.8, Edge::Crenels, 4);
        run(b, v(80.0, -25.0, t0), v(80.0, 50.0, t0), t0, 5.0, Edge::Crenels, 0);
        run(b, v(80.0, 50.0, t0), v(58.0, 50.0, t0), t0, 5.0, Edge::Crenels, 0);
        // the upper one: tall arches, lit windows in every third
        run(b, v(9.4, -20.0, t2), v(58.0, -20.0, t2), t2 - t0, 7.0, Edge::Balusters, 3);
        run(b, v(58.0, -20.0, t2), v(58.0, 55.0, t2), t2 - t0, 7.5, Edge::Balusters, 3);
        run(b, v(58.0, 55.0, t2), v(0.0, 55.0, t2), t2, 8.3, Edge::Balusters, 0);
        // long banners on the upper terrace's front
        for x in [23.0f32, 37.0] {
            banner(b, &Fr::new(v(sd * x + 0.35 * sd, -20.75, t2 - 0.7), 0.0), 2.0, 6.2, x);
        }
        // a wall from the upper terrace's stair down to the middle terrace, closing its sides
        b.boxa(PaleStone, v((sd * 8.0).min(sd * 9.5), -20.4, t0), v((sd * 8.0).max(sd * 9.5), -16.4, t2));
        b.boxa(PaleStone, v((sd * 10.0).min(sd * 11.7), -40.6, 0.0), v((sd * 10.0).max(sd * 11.7), -36.4, t1));
    }
    stairs(b, 10.0, (-59.0, -40.0), (0.0, t1));
    stairs(b, 8.0, (-36.0, -20.0), (t1, t2));
    b.boxa(PaleStone, v(-8.2, -20.0, t1 - 1.0), v(8.2, -16.0, t2 - 0.02));
    b.boxa(PaleStone, v(-10.2, -40.0, 0.0), v(10.2, -36.0, t1 - 0.02));
}

/// The palace-cathedral of Varenhold: white and pale gold, on terraces of tall arches. It faces -Y and stands on
/// z = 0, inside x -85..85 and y -60..60, its golden spire about 120 m up. In the middle a great front with a glowing
/// rose window 16 m across over a deep doorway, flying buttresses, a lit crossing tower; to both sides halls, gabled
/// wings and slender towers stepping down to the terraces' round corner towers. `seed` turns windows and varies the
/// towers' heights a little.
pub fn grand_castle(seed: u64) -> Building {
    let mut b = Builder::new();
    let b = &mut b;
    let mut s = seed.wrapping_mul(0x9E3779B97F4A7C15) | 1;
    let (t0, t2) = (6.5f32, 20.0f32); // the side and upper terraces' heights
    let v = Vec3::new;
    terraces(b);

    // ---------------------------------------------------------------- the great front
    let f = Fr::new(v(0.0, -11.0, t2), 0.0);
    let (hw, wall, peak) = (10.4f32, 35.4f32, 55.0f32);
    let rz = 26.0f32;
    poly(b, PaleStone, &[f.p(-hw, 0.0, -0.5), f.p(hw, 0.0, -0.5), f.p(hw, 0.0, 15.0), f.p(-hw, 0.0, 15.0)], f.n);
    round_holed_wall(b, &f, (-hw, hw), (15.0, wall), (0.0, rz), 8.0, 1.3, 64);
    rose(b, &f, 0.0, rz, 8.0, 1.2, 16);
    poly(b, PaleStone, &[f.p(-hw, 0.0, wall), f.p(hw, 0.0, wall), f.p(0.0, 0.0, peak)], f.n);
    poly(b, PaleStone, &[f.p(-hw, -2.4, 0.0), f.p(hw, -2.4, 0.0), f.p(hw, -2.4, wall), f.p(0.0, -2.4, peak), f.p(-hw, -2.4, wall)], -f.n);
    coping(b, &f, hw + 0.4, wall, peak + 0.4, (-2.6, 0.55), 0.42);
    fbox(b, PaleStone, &f, (-hw, hw), (-0.2, 0.55), (wall - 0.15, wall + 0.35));
    // a row of small lit arches over the rose, in the gable's foot, stepping up to the middle
    for k in -4i32..=4 {
        let h = 7.4 - k.abs() as f32 * 1.25;
        lancet(b, &f, k as f32 * 1.62, wall + 1.2, 1.02, h, PaleStone);
    }
    rose_small(b, &f, 0.0, wall + 11.8, 1.25);
    portal(b, &f, 4.7, 4.6, 4);
    // the rose's square frame, a small round window in each of its corners
    for sd in [-1.0f32, 1.0] {
        fbox(b, PaleStone, &f, (sd * 9.75 - 0.22, sd * 9.75 + 0.22), (-0.1, 0.42), (15.6, wall));
        for z in [rz - 7.9, rz + 7.6] {
            rose_small(b, &f, sd * 7.9, z, 1.08);
        }
        // blind arches under it, either side of the doorway's gable
        for k in 0..3 {
            let x = sd * (4.6 + k as f32 * 1.7);
            band(b, PaleStone, &f, Hole { x, sill: 13.6 + if k == 0 { 1.1 } else { 0.0 }, spring: 15.2, r: 0.62, k: 1.6, segs: 6 }, 0.16, -0.1, 0.26);
        }
    }
    fbox(b, PaleStone, &f, (-hw, hw), (-0.2, 0.34), (16.55, 16.85));
    // tall lights either side of the doorway, statues' worth of pinnacles between
    for sd in [-1.0f32, 1.0] {
        lancet(b, &f, sd * 8.35, 2.0, 1.9, 11.4, PaleStone);
        buttress(b, &f.at(sd * (hw - 0.1), 0.0, 0.0), 1.9, 2.6, wall - 1.0, 12.5);
        // long banners on the buttresses' flanks: over the towers' fronts
        banner(b, &Fr::new(v(sd * 15.6, -14.95, t2 + 20.5), 0.0), 2.7, 10.5, sd);
    }
    // the two front towers
    for (sd, h, c) in [(-1.0f32, 43.5f32, 22.0f32), (1.0, 46.0, 22.5)] {
        tower(b, v(sd * 15.6, -10.4, t2), 4.1, h, c, Top::Plain, false, 32, &mut s);
        corner_needles(b, v(sd * 15.6, -10.4, t2 + h * 0.66), 4.6, 1.15, 8.0);
        // half arches leaning on them, seen face on from the city
        let fl = Fr::new(v(0.0, -9.6, t2), 0.0);
        let g = Fr::new(v(sd * 26.6, -9.6, t2), 0.0);
        fbox(b, PaleStone, &g, (-1.5, 1.5), (-1.5, 1.5), (-0.5, 20.0));
        fbox(b, PaleStone, &g, (-1.75, 1.75), (-1.75, 1.75), (9.6, 10.1));
        fbox(b, PaleStone, &g, (-1.7, 1.7), (-1.7, 1.7), (20.0, 20.5));
        lancet(b, &g.at(0.0, 1.5, 0.0), 0.0, 11.2, 1.3, 7.0, PaleStone);
        lancet(b, &g.at(0.0, 1.5, 0.0), 0.0, 1.2, 1.3, 7.2, PaleStone);
        pinnacle(b, g.p(0.0, 0.0, 20.4), 0.0, 2.3, 15.0);
        flyer(b, &fl, sd * 25.2, 16.0, sd * 19.2, 29.0, 1.3);
        flyer(b, &fl, sd * 25.2, 6.0, sd * 19.2, 17.0, 1.3);
    }

    // ---------------------------------------------------------------- the nave, the aisles, the cross arms
    let nave = Fr::new(v(0.0, 0.0, 0.0), FRAC_PI_2); // u runs back (+Y), n to the right (+X)
    let eaves = 50.0f32;
    b.boxa(PaleStone, v(-9.6, -9.0, t2 - 1.0), v(9.6, 45.0, eaves));
    pitched(b, &nave, (-9.0, 45.0), 9.6, eaves, 17.0, 0.5, [false, true], Slate);
    b.boxa(PaleStone, v(-18.0, -8.0, t2 - 1.0), v(18.0, 43.0, 33.0));
    for sd in [-1.0f32, 1.0] {
        let g = if sd > 0.0 { nave } else { Fr { u: -nave.u, n: -nave.n, ..nave } };
        poly(b, Slate, &[v(sd * 18.5, -8.0, 32.8), v(sd * 18.5, 43.2, 32.8), v(sd * 9.5, 43.2, 39.0), v(sd * 9.5, -8.0, 39.0)], v(sd * 6.0, 0.0, 9.0));
        poly(b, PaleStone, &[v(sd * 18.0, 43.0, 32.8), v(sd * 9.5, 43.0, 32.8), v(sd * 9.5, 43.0, 39.0)], Vec3::Y);
        fbox(b, PaleStone, &g, if sd > 0.0 { (-8.0, 43.0) } else { (-43.0, 8.0) }, (17.6, 18.35), (32.2, 32.75));
        fbox(b, PaleStone, &g, if sd > 0.0 { (-9.0, 45.0) } else { (-45.0, 9.0) }, (9.2, 10.05), (eaves - 0.8, eaves));
        for y in [-5.0f32, 20.0, 25.6, 31.2, 36.8] {
            let x = y * sd;
            lancet(b, &g.at(0.0, 9.6, 0.0), x, 40.2, 2.4, 8.6, PaleStone);
            lancet(b, &g.at(0.0, 18.0, 0.0), x, 22.0, 2.4, 9.2, PaleStone);
        }
        // two rows of small dormers up the great roof
        for (t, ys, w) in [(0.24f32, [22.5f32, 28.1, 33.7, 39.3], 1.7f32), (0.55, [25.3, 30.9, 36.5, 42.1], 1.1)] {
            for y in ys {
                dormer(b, &g.at(y * sd, 9.6 * (1.0 - t) - 0.1, eaves + 17.0 * t + 0.2), w, w * 1.15, w * 1.6);
            }
        }
        // the flying buttresses down each side
        for y in [22.8f32, 28.4, 34.0, 39.6] {
            let fl = Fr::new(v(0.0, y, 0.0), 0.0);
            let c = v(sd * 20.6, y, t2);
            b.boxa(PaleStone, c + v(-1.5, -0.9, -1.0), c + v(1.5, 0.9, 20.0));
            b.boxa(PaleStone, c + v(-1.65, -1.05, 12.6), c + v(1.65, 1.05, 13.0));
            pinnacle(b, c + v(0.3 * sd, 0.0, 20.0), 0.0, 1.7, 12.0);
            flyer(b, &fl, sd * 19.6, 36.0, sd * 9.4, 47.0, 1.1);
        }
        // the cross arm: a gabled end with its own rose window, facing out to the side
        let cy = 8.0;
        let end = 27.0;
        let (x0, x1) = (9.0f32.min(end) * sd, end * sd);
        b.boxa(PaleStone, v(x0.min(x1), cy - 8.4, t2 - 1.0), v(x0.max(x1), cy + 8.4, eaves));
        let arm = Fr::new(v(0.0, cy, 0.0), 0.0);
        pitched(b, &arm, if sd > 0.0 { (0.0, end) } else { (-end, 0.0) }, 8.4, eaves, 16.0, 0.4, [sd < 0.0, sd > 0.0], Slate);
        let e = Fr { o: v(sd * (end + 1.0), cy, t2), ..g };
        gable_shell(b, &e, 8.6, eaves - t2 + 0.6, 17.4, 2.0);
        round_window(b, &e, 0.0, 22.5, 5.0, 12);
        for k in -2i32..=2 {
            lancet(b, &e, k as f32 * 2.9, 3.0, 1.9, 11.6, PaleStone);
        }
        for (y, face) in [(cy - 8.4, -Vec3::Y), (cy + 8.4, Vec3::Y)] {
            let w = Fr::new(v(0.0, y, 0.0), if face.y < 0.0 { 0.0 } else { PI });
            let fx = if face.y < 0.0 { 1.0 } else { -1.0 };
            for x in [14.0f32, 21.0] {
                lancet(b, &w, fx * sd * x, 34.5, 3.0, 13.6, PaleStone);
                fbox(b, PaleStone, &w, (fx * sd * x - 3.5, fx * sd * x + 3.5), (-0.1, 0.4), (eaves - 0.8, eaves));
            }
        }
        for (k, y) in [cy - 8.8, cy + 8.8].into_iter().enumerate() {
            tower(b, v(sd * (end + 0.4), y, t2), 2.5, 41.0 + k as f32 * 3.0 + sd * 1.2, 18.0, Top::Plain, false, 24, &mut s);
        }
    }
    // the rounded east end, with its own half ring of windows
    lathe(b, PaleStone, v(0.0, 43.0, 0.0), &[(9.4, t2 - 1.0), (9.4, 43.0), (9.9, 43.3), (9.9, 43.9), (9.4, 44.0)], 32, false);
    for k in 0..5 {
        let a = (k as f32 + 0.5) / 5.0 * PI;
        lancet(b, &Fr::round(v(0.0, 43.0, 0.0), a, 9.35), 0.0, 24.0, 2.2, 15.5, PaleStone);
    }
    cone_roof(b, v(0.0, 43.0, 44.0), 10.0, 11.0, 32);
    let rear = Fr::new(v(0.0, 45.0, 0.0), PI);
    coping(b, &rear, 10.0, eaves - 0.2, eaves + 17.4, (-1.2, 0.5), 0.34);
    round_window(b, &rear, 0.0, eaves + 7.6, 2.3, 8);

    // ---------------------------------------------------------------- the crossing tower and the golden spire
    crossing(b, v(0.0, 8.0, 0.0), 48.0);

    // ---------------------------------------------------------------- the palace to both sides, stepping down
    for sd in [-1.0f32, 1.0] {
        let flat = Fr::new(Vec3::ZERO, 0.0);
        let xr = |a: f32, c: f32| if sd > 0.0 { (a, c) } else { (-c, -a) };
        // the long hall on the upper terrace, from the cross arm out, and a lower one behind it
        hall(b, &flat.at(0.0, -8.0, 0.0), xr(28.5, 55.0), 6.6, (t2, 37.0), 13.5, 5, [sd < 0.0, sd > 0.0]);
        hall(b, &flat.at(0.0, -43.5, 0.0), xr(21.0, 53.0), 6.0, (t2, 33.0), 11.5, 5, [sd < 0.0, sd > 0.0]);
        // the gabled wing coming forward out of it
        let wx = sd * 41.5;
        let wing = Fr::new(v(wx, 0.0, 0.0), FRAC_PI_2);
        hall(b, &wing, (-12.4, 3.0), 5.8, (t2, 38.0), 14.0, 3, [false, false]);
        gable_front(b, &Fr::new(v(wx, -13.4, t2), 0.0), 6.2, 18.6, 15.2, true);
        for (dx, h) in [(-7.3f32, 26.0f32), (7.3, 23.5)] {
            tower(b, v(wx + dx * sd, -12.2, t2), 1.75, h + rnd(&mut s) * 2.0, 11.5, Top::Plain, false, 20, &mut s);
        }
        // a tall slim tower where the wing meets the hall, another at the hall's outer end
        tower(b, v(sd * 33.5, 1.2, t2), 2.7, 37.0 + sd * 1.6, 17.0, Top::Plain, false, 24, &mut s);
        tower(b, v(sd * 54.6, 2.0, t2), 2.9, 28.0 - sd * 1.5, 14.0, Top::Plain, false, 24, &mut s);
        // the side hall on the lower terrace, end on to the city
        let low = Fr::new(v(sd * 68.0, 0.0, 0.0), FRAC_PI_2);
        hall(b, &low, (-11.0, 31.0), 5.2, (t0, 18.5), 10.5, 6, [false, true]);
        gable_front(b, &Fr::new(v(sd * 68.0, -12.0, t0), 0.0), 5.5, 12.4, 11.6, true);
        // the terraces' corner towers, with walks and crenels
        tower(b, v(sd * 42.0, -39.6, 0.0), 3.1, 22.0 + sd * 0.8, 10.5, Top::Walk, true, 28, &mut s);
        tower(b, v(sd * 58.0, -19.6, t0), 3.5, 31.0 - sd, 13.5, Top::Walk, true, 28, &mut s);
        tower(b, v(sd * 79.6, -24.8, 0.0), 3.7, 22.5 + rnd(&mut s) * 2.0, 12.0, Top::Walk, true, 28, &mut s);
        tower(b, v(sd * 79.6, 13.0, 0.0), 3.0, 18.5, 10.0, Top::Walk, true, 24, &mut s);
        tower(b, v(sd * 79.6, 49.6, 0.0), 3.6, 21.0 + rnd(&mut s) * 2.0, 12.0, Top::Walk, true, 28, &mut s);
        tower(b, v(sd * 57.0, 53.6, t2 - 6.0), 3.0, 27.0, 13.0, Top::Walk, false, 24, &mut s);
        // slim towers behind the nave
        tower(b, v(sd * 12.4, 47.0, t2), 2.3, 44.0 + sd * 2.0, 17.0, Top::Plain, false, 20, &mut s);
    }
    // the two sides aren't twins: a big old keep on the left, a pair of slim towers on the right
    tower(b, v(-60.5, 40.5, t0), 5.6, 49.0, 18.0, Top::Walk, true, 36, &mut s);
    tower(b, v(62.0, 42.0, t0), 3.4, 46.0, 17.0, Top::Plain, true, 28, &mut s);
    tower(b, v(56.0, 33.0, t2), 2.3, 39.0, 15.0, Top::Plain, false, 20, &mut s);
    std::mem::replace(b, Builder::new()).finish()
}

/// Four stone needles standing square round a tower, on brackets growing out of it.
fn corner_needles(b: &mut Builder, c: Vec3, r: f32, w: f32, h: f32) {
    for k in 0..4 {
        let f = Fr::round(c, (k as f32 + 0.5) * FRAC_PI_2, r);
        lathe(b, PaleStone, f.p(0.0, 0.0, -w * 2.0), &[(0.05, -w * 0.6), (w * 0.35, 0.0), (w * 0.5, w * 1.2), (w * 0.72, w * 1.7), (w * 0.72, w * 2.0), (0.0, w * 2.0)], 8, false);
        pinnacle(b, f.o, f.ang(), w, h);
    }
}

/// A gable wall standing free: both faces, its sides, a coping. `f` at the middle of its foot, `d` thick.
fn gable_shell(b: &mut Builder, f: &Fr, half: f32, h: f32, rise: f32, d: f32) {
    for (o, s) in [(0.0f32, 1.0f32), (-d, -1.0)] {
        poly(b, PaleStone, &[f.p(-half, o, -0.5), f.p(half, o, -0.5), f.p(half, o, h), f.p(0.0, o, h + rise), f.p(-half, o, h)], f.n * s);
    }
    for s in [-1.0f32, 1.0] {
        poly(b, PaleStone, &[f.p(s * half, 0.0, -0.5), f.p(s * half, -d, -0.5), f.p(s * half, -d, h), f.p(s * half, 0.0, h)], f.u * s);
    }
    coping(b, f, half + 0.3, h - 0.1, h + rise + 0.3, (-d - 0.1, 0.45), 0.34);
}

/// A round window standing on a wall (not cut into it): lit glass in deep mouldings with petals.
fn round_window(b: &mut Builder, f: &Fr, x: f32, z: f32, r: f32, petals: u32) {
    rose(b, f, x, z, r, -0.06, petals);
}

/// The tower over the crossing and its spire: a square lantern storey with tall lit windows, needles at its corners,
/// an eight-sided storey nearly all glass inside a ring of needles, then the golden spire with ribs and small lit gables.
fn crossing(b: &mut Builder, c: Vec3, z0: f32) {
    let at = |z: f32| c + Vec3::Z * z;
    let r = 7.9f32;
    let (z1, z2) = (z0 + 26.0, z0 + 40.0);
    b.boxa(PaleStone, c + Vec3::new(-r, -r, z0 - 6.0), c + Vec3::new(r, r, z1));
    for k in 0..4 {
        let f = Fr::new(c, k as f32 * FRAC_PI_2).at(0.0, r, 0.0);
        for x in [-2.75f32, 2.75] {
            lancet(b, &f, x, z0 + 11.0, 3.5, 13.6, PaleStone);
        }
        fbox(b, PaleStone, &f, (-r - 0.3, r + 0.3), (-0.2, 0.35), (z0 + 9.4, z0 + 10.0));
        fbox(b, PaleStone, &f, (-r - 0.5, r + 0.5), (-0.2, 0.55), (z1 - 0.5, z1 + 0.1));
        balustrade(b, f.p(-r + 1.2, 0.1, z1 + 0.1), f.p(r - 1.2, 0.1, z1 + 0.1), 1.3, 0.6, 5);
        // a small gable over the middle of each side
        let g = f.at(0.0, 0.2, z1);
        poly(b, PaleStone, &[g.p(-2.3, 0.0, 0.0), g.p(2.3, 0.0, 0.0), g.p(0.0, 0.0, 5.6)], g.n);
        poly(b, PaleStone, &[g.p(-2.3, -0.5, 0.0), g.p(2.3, -0.5, 0.0), g.p(0.0, -0.5, 5.6)], -g.n);
        coping(b, &g, 2.5, 0.0, 5.9, (-0.55, 0.25), 0.18);
        rose_small(b, &g, 0.0, 1.9, 0.78);
        // the corner: a stout stepped pier and a tall needle, a half arch over to the eight-sided storey
        let d = (f.u + f.n).normalize();
        let p = c + (f.u + f.n) * (r - 0.1);
        b.boxr(PaleStone, p + Vec3::Z * (z0 + 11.0), Vec3::new(2.5, 2.5, 34.0), Quat::from_rotation_z(f.ang()));
        pinnacle(b, p + Vec3::Z * (z0 + 28.0), f.ang(), 2.1, 15.5);
        let fl = Fr { o: c, u: d, n: d.cross(Vec3::Z) };
        flyer(b, &fl, r * 1.414 - 1.3, z1 + 3.0, 5.1, z1 + 9.0, 0.7);
    }
    // the eight-sided storey
    let ro = 6.0f32;
    let side = ro * (PI / 8.0).tan() * 2.0;
    lathe(b, PaleStone, c, &[(ro, z1 - 0.5), (ro, z2 - 0.9), (ro + 0.45, z2 - 0.6), (ro + 0.45, z2), (ro - 0.6, z2)], 8, true);
    for k in 0..8 {
        let f = Fr::new(c, k as f32 / 8.0 * TAU).at(0.0, ro, 0.0);
        lancet(b, &f, 0.0, z1 + 1.6, side * 0.70, z2 - z1 - 3.4, Gold);
        // its corner shafts end in gold-tipped needles
        let q = Fr::new(c, (k as f32 + 0.5) / 8.0 * TAU);
        pinnacle(b, q.p(0.0, ro * 1.07, z2 - 1.5), q.ang(), 0.85, 8.2);
        // a gable over each side, gold-edged
        let g = f.at(0.0, 0.35, z2);
        poly(b, Gold, &[g.p(-side * 0.42, 0.0, 0.0), g.p(side * 0.42, 0.0, 0.0), g.p(0.0, 0.0, 4.6)], g.n);
        poly(b, Gold, &[g.p(-side * 0.42, 0.0, 0.0), g.p(0.0, 0.0, 4.6), g.p(0.0, -1.2, 4.6), g.p(-side * 0.42, -0.5, 0.0)], -g.u + Vec3::Z);
        poly(b, Gold, &[g.p(side * 0.42, 0.0, 0.0), g.p(0.0, 0.0, 4.6), g.p(0.0, -1.2, 4.6), g.p(side * 0.42, -0.5, 0.0)], g.u + Vec3::Z);
        lancet(b, &g, 0.0, 0.3, side * 0.30, 2.5, PaleStone);
    }
    // the spire
    let (sr, sh) = (5.5f32, 29.5f32);
    lathe(b, Gold, at(0.0), &[(sr, z2), (sr * 0.70, z2 + sh * 0.27), (sr * 0.72, z2 + sh * 0.275), (sr * 0.72, z2 + sh * 0.295), (sr * 0.66, z2 + sh * 0.30), (sr * 0.36, z2 + sh * 0.60), (sr * 0.39, z2 + sh * 0.605), (sr * 0.39, z2 + sh * 0.625), (sr * 0.33, z2 + sh * 0.63), (0.10, z2 + sh)], 8, true);
    for k in 0..8 {
        let q = Fr::new(c, (k as f32 + 0.5) / 8.0 * TAU);
        let grow = 1.0 / (PI / 8.0).cos();
        let line = |t: f32| q.p(0.0, (sr * (1.0 - t) + 0.10 * t) * grow, z2 + sh * t);
        // pale ribs up the corners with leaf knobs
        bar(b, PaleStone, line(0.0), line(0.97), 0.26);
        for j in 1..12 {
            let t = j as f32 / 12.5;
            let w = 0.46 * (1.0 - t) + 0.14;
            b.boxr(PaleStone, line(t) + q.n * w * 0.4, Vec3::splat(w), Quat::from_rotation_z(q.ang()) * Quat::from_rotation_x(0.75));
        }
        // two rings of small lit gables
        for (t, w, turn) in [(0.075f32, 1.35f32, 0.0f32), (0.36, 0.85, 0.0)] {
            let f = Fr::new(c, k as f32 / 8.0 * TAU + turn).at(0.0, sr * (1.0 - t) + 0.12, z2 + sh * t);
            if t > 0.1 || k % 2 == 0 {
                dormer(b, &f, w, w * 1.7, w * 0.9);
            } else {
                lancet(b, &Fr { n: (f.n + Vec3::Z * 0.17).normalize(), ..f }, 0.0, 0.0, 0.9, 3.4, PaleStone);
            }
        }
    }
    finial(b, at(z2 + sh - 0.6), 4.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(b: &Building) -> (Vec3, Vec3) {
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for (_, m) in &b.parts {
            for v in &m.vertices {
                lo = lo.min(v.pos.into());
                hi = hi.max(v.pos.into());
            }
        }
        (lo, hi)
    }

    fn whole(b: &Building) {
        assert!(!b.parts.is_empty());
        let mut tris = 0;
        for (s, m) in &b.parts {
            assert!(!m.indices.is_empty(), "{s:?} is empty");
            assert!(m.indices.len() % 3 == 0 && m.indices.iter().all(|&i| (i as usize) < m.vertices.len()));
            for v in &m.vertices {
                assert!(v.pos.iter().chain(&v.normal).chain(&v.uv).all(|c| c.is_finite()), "{s:?} has a point that isn't a number");
                assert!((Vec3::from(v.normal).length() - 1.0).abs() < 0.01, "{s:?} has a normal {:?}", v.normal);
            }
            // every face is wound the way its normals look, so none is seen from behind
            for t in m.indices.chunks(3) {
                let [a, c, d] = [t[0], t[1], t[2]].map(|i| m.vertices[i as usize]);
                let n = (Vec3::from(c.pos) - Vec3::from(a.pos)).cross(Vec3::from(d.pos) - Vec3::from(a.pos));
                if n.length() > 1e-4 {
                    let want = Vec3::from(a.normal) + Vec3::from(c.normal) + Vec3::from(d.normal);
                    assert!(n.dot(want) > 0.0, "{s:?} has a face inside out at {:?}", a.pos);
                }
            }
            tris += m.indices.len() / 3;
        }
        assert!(tris < 400_000, "{tris} triangles");
    }

    #[test]
    fn the_great_bridge_is_whole_and_level_at_its_ends() {
        for (len, width, rise, arches) in [(130.0f32, 11.0f32, 12.0f32, 6u32), (60.0, 8.0, 5.0, 3), (240.0, 14.0, 16.0, 9), (30.0, 6.0, 9.0, 1)] {
            let b = great_bridge(len, width, rise, arches);
            whole(&b);
            let (lo, hi) = bounds(&b);
            assert!(lo.x > -4.0 && hi.x < len + 4.0 && lo.z < -rise && hi.y < width / 2.0 + 6.0 + rise, "{lo} {hi}");
            // the paving is the only grey stone lying flat: at both ends it is at z = 0, and nowhere over 1.5 m
            let deck = &b.parts.iter().find(|(s, _)| *s == Stone).unwrap().1;
            let at = |x: f32| deck.vertices.iter().filter(|v| v.normal[2] > 0.99 && (v.pos[0] - x).abs() < 0.01 && (v.pos[1].abs() - width / 2.0).abs() < 0.01).map(|v| v.pos[2]).collect::<Vec<_>>();
            for x in [0.0, len] {
                assert!(!at(x).is_empty() && at(x).iter().all(|z| z.abs() < 1e-4), "{:?}", at(x));
            }
            assert!(hump(len, len / 2.0) <= 1.5 && hump(len, len / 2.0) > 0.0);
            // the lights sit in the lanterns' glass
            let glass = &b.parts.iter().find(|(s, _)| *s == LitGlass).unwrap().1;
            let lights = great_bridge_lanterns(len, width, arches);
            assert_eq!(lights.len(), 2 * (arches as usize + 1));
            for l in lights {
                assert!(glass.vertices.iter().any(|v| (Vec3::from(v.pos) - l).length() < 0.7), "no glass by {l}");
            }
        }
    }

    #[test]
    fn the_great_gate_is_whole_and_open() {
        let b = great_gate(3);
        whole(&b);
        let (lo, hi) = bounds(&b);
        assert!(lo.x > -22.0 && hi.x < 22.0 && hi.z > 50.0 && hi.z < 60.0, "{lo} {hi}");
        // the way through is clear: nothing in the middle 8 m up to 7 m
        for (s, m) in &b.parts {
            for v in &m.vertices {
                assert!(!(v.pos[0].abs() < 4.0 && v.pos[1] > -3.0 && v.pos[1] < 10.0 && v.pos[2] > 0.1 && v.pos[2] < 7.0), "{s:?} stands in the way at {:?}", v.pos);
            }
        }
    }

    #[test]
    fn the_grand_castle_is_whole_and_fits() {
        let b = grand_castle(5);
        whole(&b);
        let (lo, hi) = bounds(&b);
        assert!(lo.x >= -85.0 && hi.x <= 85.0 && lo.y >= -60.0 && hi.y <= 60.0, "{lo} {hi}");
        assert!(hi.z > 115.0 && hi.z < 125.0, "{hi}");
    }

    #[test]
    fn arcade_walls_reach_from_end_to_end() {
        for (a, c, h) in [(Vec3::new(0.0, 0.0, 12.0), Vec3::new(50.0, 20.0, 12.0), 12.0f32), (Vec3::new(5.0, 5.0, 20.0), Vec3::new(-30.0, 5.0, 12.0), 9.0), (Vec3::ZERO, Vec3::new(3.0, 0.0, 0.0), 34.0)] {
            whole(&arcade_wall(a, c, h));
        }
    }
}
