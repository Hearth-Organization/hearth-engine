//! Hair, brows and lashes strand by strand: thin ribbons lying the way they grow, for the engine's strand material
//! (`MaterialKind::Strands` with `clear_coat` 1). A head of hair is grown from a parting and a few settings, combed
//! into locks that overlap, with loose hairs over them; fewer, wider ribbons make the lighter versions for distance
//! and small devices.

use glam::{Vec3, vec2, vec3};
use hearth_render::{MeshData, Vertex};

use crate::tailor::{Field, Weights};

/// Quick repeatable random numbers.
#[derive(Clone)]
pub struct Dice(pub u32);

impl Dice {
    /// 0 to 1.
    pub fn roll(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1u32 << 24) as f32
    }
    /// -1 to 1.
    pub fn both(&mut self) -> f32 {
        self.roll() * 2.0 - 1.0
    }
    /// Mostly near 0, sometimes far.
    pub fn bell(&mut self) -> f32 {
        (self.roll() + self.roll() + self.roll() + self.roll() - 2.0) * 0.866
    }
}

/// A smooth curve through points, at `t` (0..1).
pub fn along(p: &[Vec3], t: f32) -> Vec3 {
    let n = p.len() - 1;
    let x = t.clamp(0.0, 1.0) * n as f32;
    let i = (x as usize).min(n - 1);
    let f = x - i as f32;
    let at = |k: i64| p[k.clamp(0, n as i64) as usize];
    let (a, b, c, d) = (at(i as i64 - 1), at(i as i64), at(i as i64 + 1), at(i as i64 + 2));
    0.5 * (2.0 * b + (c - a) * f + (2.0 * a - 5.0 * b + 4.0 * c - d) * f * f + (3.0 * b - a - 3.0 * c + d) * f * f * f)
}

/// Adds one strand: a ribbon along `pts`, `width(t)` metres across, lying flat to `out(p)` (the way the head of hair
/// faces there). `id` 0..1 its own number, `deep` 0..1 how far under the other hair.
pub fn strand(m: &mut MeshData, pts: &[Vec3], width: impl Fn(f32) -> f32, out: impl Fn(Vec3) -> Vec3, id: f32, deep: f32, weights: Option<&dyn Fn(f32) -> Weights>) {
    let n = pts.len();
    if n < 2 {
        return;
    }
    let base = m.vertices.len() as u32;
    let u = (deep.clamp(0.0, 1.0) * 15.0).round() + id.clamp(0.002, 0.998);
    for (i, p) in pts.iter().enumerate() {
        let t = i as f32 / (n - 1) as f32;
        let run = pts[(i + 1).min(n - 1)] - pts[i.saturating_sub(1)];
        let o = out(*p);
        let side = run.cross(o).normalize_or(Vec3::X) * width(t) * 0.5;
        let face = (o - run.normalize_or(Vec3::Y) * o.dot(run.normalize_or(Vec3::Y)) * 0.6).normalize_or(o);
        for s in [-1.0, 1.0] {
            m.vertices.push(Vertex { pos: (*p + side * s).into(), normal: face.into(), uv: [u, t] });
            if let Some(w) = weights {
                let (j, x) = w(t);
                m.joints.push(j);
                m.weights.push(x);
            }
        }
    }
    for i in 0..n as u32 - 1 {
        let (a, b, c, d) = (base + i * 2, base + i * 2 + 1, base + i * 2 + 2, base + i * 2 + 3);
        m.indices.extend([a, b, c, b, d, c]);
    }
}

pub fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Where hair grows on a head (its middle, and the height of the eyes).
#[derive(Clone, Copy, Debug)]
pub struct Crown {
    pub middle: Vec3,
    pub eyes: f32,
    /// How far to the side the parting lies (metres, + to her left).
    pub part: f32,
}

impl Crown {
    /// How far above the hairline (metres, about; negative below it).
    pub fn above(&self, p: Vec3) -> f32 {
        let q = p - self.middle;
        let a = q.x.abs().atan2(q.z).to_degrees();
        // the hairline's height round the head: forehead, temple, before the ear, over it, behind it, nape
        const LINE: [(f32, f32); 9] = [(0.0, 0.047), (22.0, 0.049), (42.0, 0.041), (56.0, 0.024), (74.0, 0.004), (88.0, 0.016), (108.0, -0.004), (135.0, -0.038), (180.0, -0.056)];
        let k = LINE.iter().rposition(|l| l.0 <= a).unwrap_or(0).min(LINE.len() - 2);
        let t = (a - LINE[k].0) / (LINE[k + 1].0 - LINE[k].0);
        let high = LINE[k].1 + (LINE[k + 1].1 - LINE[k].1) * t * t * (3.0 - 2.0 * t);
        p.y - self.eyes - high
    }
}

/// A hairstyle: long hair falling from a parting, every hair rooted in the scalp and following one combing of the
/// whole head, so no two layers ever cross.
#[derive(Clone, Copy, Debug)]
pub struct Style {
    /// How many hairs are drawn, and how wide each is (metres).
    pub hairs: u32,
    pub width: f32,
    /// How long, at the back and at the front (metres).
    pub long: [f32; 2],
    /// How far the top of the hair stands off the head (metres).
    pub body: f32,
    /// How far waves swing (metres), and how long one is.
    pub wave: [f32; 2],
    /// How strongly hairs draw together into locks toward their ends (0..1), and how many locks.
    pub draw: f32,
    pub locks: u32,
}

impl Default for Style {
    fn default() -> Style {
        Style { hairs: 60_000, width: 0.000_24, long: [0.56, 0.43], body: 0.015, wave: [0.019, 0.155], draw: 0.82, locks: 420 }
    }
}

/// The parting and the whorl it runs to, as a line on the scalp.
struct Combing<'a> {
    crown: Crown,
    solid: &'a Field,
    part: Vec<Vec3>,
}

const STEP: f32 = 0.011;

/// One hair as it grows: where its root is and how its line runs.
struct Hair {
    root: Vec3,
    line: Vec<Vec3>,
    high: f32,
}

impl<'a> Combing<'a> {
    fn new(crown: Crown, solid: &'a Field) -> Combing<'a> {
        let part = (0..=16)
            .map(|i| {
                let t = i as f32 / 16.0;
                // from just before the hairline over the top to the whorl at the back of the crown
                let a = 0.42 + t * 1.50;
                let x = crown.part * (1.0 - 0.6 * t);
                solid.leave(crown.middle + vec3(x, 0.0, 0.0), vec3(0.0, a.sin(), a.cos()), 0.2, 0.0)
            })
            .collect();
        Combing { crown, solid, part }
    }

    /// Straight away from the nearest place on the parting, and how far that is.
    fn away(&self, p: Vec3) -> (Vec3, f32) {
        let mut best = (Vec3::X, f32::MAX);
        for w in self.part.windows(2) {
            let run = w[1] - w[0];
            let t = ((p - w[0]).dot(run) / run.length_squared()).clamp(0.0, 1.0);
            let o = p - w[0] - run * t;
            if o.length() < best.1 {
                best = (o, o.length());
            }
        }
        best
    }

    /// Which way hair is combed at a place on or round the head. `turn` is the root's own way round (0 in front, pi
    /// behind), `frame` (0..1) how much it hangs round the face.
    fn way(&self, p: Vec3, turn: f32, far: f32, frame: f32) -> Vec3 {
        let c = &self.crown;
        let q = p - c.middle;
        let n = self.solid.out(p);
        let (o, d) = self.away(p);
        let flat = |v: Vec3| v - n * v.dot(n);
        let side = flat(o).normalize_or(vec3(q.x.signum(), 0.0, 0.0));
        // it leaves the parting sideways, bends back a little over the temples, and falls
        let front = smooth(-0.01, 0.06, q.z);
        let wide = q.x.abs();
        let fall = 0.10 + 1.7 * smooth(0.03, 0.13, d) * (1.0 - front * smooth(0.066, 0.040, wide)) + 0.5 * smooth(0.05, 0.16, far);
        let back = front * (0.30 + 0.75 * smooth(0.02, 0.07, d)) * smooth(-0.07, 0.01, q.y) * (1.0 - 0.85 * frame);
        let mut w = side * (1.0 - 0.75 * smooth(0.09, 0.15, d)) + vec3(0.0, -fall, -back);
        // the front is brushed up off the forehead, over and aside
        let brow = front * smooth(0.075, 0.045, wide) * smooth(c.eyes + 0.085, c.eyes + 0.055, p.y) * smooth(c.eyes - 0.01, c.eyes + 0.03, p.y);
        w = w.lerp(vec3(q.x.signum(), 0.02 - 0.75 * smooth(0.02, 0.06, wide), -0.35 + 0.30 * frame), brow * (0.8 - 0.35 * frame));
        // round the face, not over it
        if q.z > 0.0 {
            // how far out the hair keeps at each height over the eyes
            const FACE: [(f32, f32); 8] = [(-0.200, 0.030), (-0.140, 0.046), (-0.090, 0.060), (-0.040, 0.069), (0.0, 0.067), (0.022, 0.060), (0.040, 0.046), (0.060, 0.0)];
            let y = p.y - c.eyes;
            let k = FACE.iter().rposition(|f| f.0 <= y).unwrap_or(0).min(FACE.len() - 2);
            let edge = FACE[k].1 + (FACE[k + 1].1 - FACE[k].1) * ((y - FACE[k].0) / (FACE[k + 1].0 - FACE[k].0)).clamp(0.0, 1.0);
            let short = (edge - 0.004 * frame - q.x.abs()) / 0.012;
            if short > -0.5 && y < 0.060 {
                w.x += q.x.signum() * (short + 0.5).min(2.0) * 1.3;
            }
        }
        // lower down the front hair falls before the shoulder and the rest behind it
        let low = smooth(c.eyes - 0.03, c.eyes - 0.12, p.y);
        if low > 0.0 {
            let to = if turn < 1.12 { 0.062 + 0.034 * frame } else { -0.128 - 0.012 * smooth(1.2, 2.2, turn) };
            w.z += ((to - q.z) * 26.0).clamp(-1.5, 1.5) * if turn < 1.12 { low } else { smooth(c.eyes + 0.02, c.eyes - 0.05, p.y) };
            let wide = if turn < 1.12 { 0.080 + 0.026 * smooth(c.eyes - 0.13, c.eyes - 0.26, p.y) } else { 0.074 };
            w.x -= q.x.signum() * ((q.x.abs() - wide) * 30.0).clamp(0.0, 1.5) * low;
            w.y -= low * 0.8;
        }
        w.normalize_or(-Vec3::Y)
    }

    /// Grows one hair. `layer` (0..1) is how high in the hair it lies, `long` how long it is.
    fn grow(&self, root: Vec3, layer: f32, long: f32, body: f32) -> Hair {
        let (c, solid) = (&self.crown, self.solid);
        let q = root - c.middle;
        let turn = q.x.atan2(q.z).abs();
        let n = (long / STEP) as usize;
        let start = self.away(root).1;
        let frame = smooth(0.034, 0.012, c.above(root)) * smooth(1.10, 0.75, turn);
        let up = solid.out(root);
        let mut line = vec![root - up * 0.0008];
        let mut dir = (self.way(root, turn, 0.0, frame) + up * 0.12).normalize();
        let mut p = root;
        for k in 1..=n {
            let far = k as f32 * STEP;
            let want = self.way(p, turn, far, frame);
            dir = (dir + (want - dir) * if k < 3 { 0.8 } else { 0.38 }).normalize_or(want);
            let was = p;
            p += dir * STEP;
            // the further it has come from its root, the more hair lies under it
            let from_part = (start + far).min(0.20);
            let depth = 0.0009 + body * smooth(0.0, 0.065, far) * (0.18 + 0.82 * layer).max(0.75 * smooth(0.06, 0.02, from_part)) * smooth(-0.045, 0.045, from_part) * (1.0 - 0.45 * smooth(0.07, 0.14, from_part)) + 0.007 * frame * layer.max(0.4) * smooth(0.02, 0.09, far);
            let head = smooth(c.eyes - 0.075, c.eyes - 0.01, p.y);
            // on the shoulders it lies where it falls, not running out along them
            let most = 0.080 + 0.030 * smooth(c.eyes - 0.14, c.eyes - 0.30, p.y);
            let x = p.x - c.middle.x;
            if head < 0.5 && x.abs() > most {
                p.x -= x.signum() * (x.abs() - most).min(STEP * 0.6);
            }
            let now = solid.at(p);
            let push = |p: Vec3| {
                let n = solid.out(p);
                let o = vec3(n.x * (0.15 + 0.85 * head), n.y, n.z).normalize_or(n);
                o / o.dot(n).max(0.4)
            };
            if now < depth {
                p += push(p) * (depth - now) * if far < 0.05 { 1.0 } else { 0.7 };
            } else if head > 0.0 {
                p -= solid.out(p) * (now - depth) * 0.45 * head;
            }
            let now = solid.at(p);
            if now < 0.0009 {
                p += push(p) * (0.0009 - now);
            }
            // caught on a shoulder: it slides off to the front or the back
            if p.distance(was) < STEP * 0.7 && head <= 0.0 {
                let o = solid.out(p);
                let w = vec3(-(p.x - c.middle.x).signum() * 0.08, -0.4, if turn < 1.12 { 1.0 } else { -1.0 });
                p = was + (w - o * w.dot(o)).normalize_or(-Vec3::Y) * STEP;
                if solid.at(p) < depth {
                    p = solid.onto(p, depth);
                }
            }
            dir = (p - was).normalize_or(dir);
            line.push(p);
        }
        // no kinks where it met a shoulder or a seam
        for _ in 0..4 {
            let old = line.clone();
            for k in 4..line.len().saturating_sub(1) {
                line[k] = (old[k - 1] + old[k] * 2.0 + old[k + 1]) * 0.25;
                let now = solid.at(line[k]);
                if now < 0.0012 {
                    let out = solid.out(line[k]);
                    line[k] += out * (0.0012 - now);
                }
            }
        }
        Hair { root, line, high: c.above(root) }
    }

    fn long(&self, s: &Style, root: Vec3) -> f32 {
        let q = root - self.crown.middle;
        let front = 1.0 - q.x.atan2(q.z).abs() / std::f32::consts::PI;
        s.long[0] + (s.long[1] - s.long[0]) * smooth(0.45, 0.72, front) + 0.05 * smooth(0.02, 0.10, self.crown.above(root))
    }
}

/// The head of hair: `share` of its hairs, each `1 / share` as wide, so a lighter version covers the same.
pub fn mane(s: &Style, crown: &Crown, solid: &Field, share: f32, seed: u32) -> MeshData {
    let combing = Combing::new(*crown, solid);
    let golden = 2.399_963;
    // places spread evenly over the scalp
    let roots = |count: u32, seed: u32, ragged: bool| -> Vec<Vec3> {
        let mut d = Dice(seed.max(1));
        let all = (count as f32 / 0.56) as u32;
        (0..all)
            .filter_map(|i| {
                let y = 1.0 - 2.0 * (i as f32 + 0.5) / all as f32;
                let r = (1.0 - y * y).sqrt();
                let a = i as f32 * golden;
                let jog = vec3(d.both(), d.both(), d.both()) * 1.6 / (all as f32).sqrt();
                let p = solid.leave(crown.middle, (vec3(r * a.sin(), y, r * a.cos()) + jog).normalize(), 0.2, 0.0);
                // the hairline thins out over a finger's width
                let thin = if ragged { 0.009 * d.roll() * d.roll() } else { 0.0 };
                let high = crown.above(p);
                // thicker along the hairline and the parting, where nothing from further up lies over it
                let want = if ragged { 0.48 + 0.52 * smooth(0.035, 0.012, high).max(smooth(0.016, 0.006, combing.away(p).1)) } else { 1.0 };
                (high > thin && d.roll() < want).then_some(p)
            })
            .collect()
    };
    let heads: Vec<Hair> = roots(s.locks, seed, false).into_iter().map(|p| combing.grow(p, 0.6, combing.long(s, p) * 1.06, s.body)).collect();
    let small: Vec<Hair> = roots(s.locks * 9, seed + 7, false).into_iter().map(|p| combing.grow(p, 0.6, combing.long(s, p) * 1.04, s.body)).collect();
    let part = |p: Vec3| p.x - crown.part;
    let nearest = |l: &[Hair], p: Vec3| -> usize {
        let cost = |h: &Hair| h.root.distance_squared(p) + if part(h.root) * part(p) < 0.0 { 1.0 } else { 0.0 };
        (0..l.len()).min_by(|&a, &b| cost(&l[a]).total_cmp(&cost(&l[b]))).unwrap_or(0)
    };
    let all = roots((s.hairs as f32 * share * 1.7) as u32, seed + 31, true);
    let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
    let per = all.len().div_ceil(cores).max(1);
    let parts: Vec<MeshData> = std::thread::scope(|scope| {
        let jobs: Vec<_> = all
            .chunks(per)
            .enumerate()
            .map(|(c, chunk)| {
                let (combing, heads, small) = (&combing, &heads, &small);
                scope.spawn(move || {
                    let mut m = MeshData::default();
                    let mut d = Dice(seed.wrapping_mul(977) + c as u32 * 7919 + 1);
                    for &root in chunk {
                        let layer = d.roll();
                        let (id, reach) = (d.roll(), 1.0 - 0.10 * d.roll() - 0.45 * d.roll().powi(5));
                        let mut h = combing.grow(root, layer, combing.long(s, root) * reach, s.body);
                        let (a, b) = (nearest(heads, root), nearest(small, root));
                        // a few go their own way
                        let loose = if d.roll() > 0.965 { 0.75 } else { 0.0 };
                        let keep = s.draw * (0.55 + 0.45 * d.roll()) * (1.0 - loose);
                        let (wa, wb, wc) = (d.roll() * 6.3, d.roll() * 6.3, 0.7 + 0.8 * d.roll());
                        let wander = 0.0004 + 0.0007 * d.roll() + 0.006 * loose * d.roll();
                        let (ga, gb) = (&heads[a], &small[b]);
                        let phase = noise1(ga.root.x * 15.0 + ga.root.z * 11.0 + 5.0) * 1.9 + noise1(gb.root.x * 90.0 - gb.root.z * 70.0 + 9.0) * 0.18;
                        let n = h.line.len();
                        let ease = |l: &Hair, k: usize| l.line[k.min(l.line.len() - 1)];
                        let base = h.line.clone();
                        for k in 1..n {
                            let far = k as f32 * STEP;
                            let t = far / (0.5 * (s.long[0] + s.long[1]));
                            // drawn first into a strand, then the strand into its lock
                            let near = gb.line[0].distance(root) + 0.004;
                            let hold = |g: Vec3, p: Vec3, by: f32| if g.distance(p) < 0.05 { (g - p) * by } else { Vec3::ZERO };
                            let one = hold(ease(gb, k), h.line[k], keep * smooth(0.05, 0.26, far) * (0.006 / near).min(1.0));
                            let p = h.line[k] + one;
                            let p = p + hold(ease(ga, k), p, keep * 0.62 * smooth(0.12, 0.42, far));
                            // waves, growing toward the ends
                            let run = (base[(k + 1).min(n - 1)] - base[k - 1]).normalize_or(-Vec3::Y);
                            let o = vec3(p.x - crown.middle.x, 0.0, p.z - crown.middle.z + 0.02).normalize_or(Vec3::Z);
                            let across = run.cross(o).normalize_or(Vec3::X);
                            let w = s.wave[0] * smooth(0.10, 0.27, far);
                            let q = far / s.wave[1] * std::f32::consts::TAU + phase;
                            let sway = vec2((t * 8.0 * wc + wa).sin(), (t * 6.5 * wc + wb).sin()) * wander * smooth(0.04, 0.4, far);
                            h.line[k] = p + across * (q.sin() * w + sway.x) + o * ((q + 1.3).cos() * w * 0.5 + sway.y);
                            let high = solid.at(h.line[k]);
                            if high < 0.0008 {
                                h.line[k] = solid.onto(h.line[k], 0.0008 + 0.002 * layer);
                            }
                        }
                        let fine = smooth(0.0, 0.012, h.high) * 0.5 + 0.5;
                        let w = s.width / share.sqrt().max(0.05) * (0.75 + 0.5 * d.roll()) * fine;
                        let out_of = |p: Vec3| {
                            let o = p - crown.middle;
                            vec3(o.x, o.y.max(-0.02) * 0.9, o.z).normalize_or(Vec3::Y)
                        };
                        strand(&mut m, &h.line, |t| w * (1.0 - smooth(0.6, 1.0, t) * 0.85) * (0.7 + 0.3 * smooth(0.0, 0.03, t)), out_of, id, (1.0 - layer) * 0.75, None);
                    }
                    m
                })
            })
            .collect();
        jobs.into_iter().map(|j| j.join().unwrap()).collect()
    });
    let mut m = MeshData::default();
    for p in parts {
        let base = m.vertices.len() as u32;
        m.vertices.extend(p.vertices);
        m.indices.extend(p.indices.iter().map(|i| i + base));
    }
    m
}

/// The short fine hairs along the hairline, lying on the skin and swept the way the rest is combed.
pub fn downy(crown: &Crown, solid: &Field, count: u32, seed: u32) -> MeshData {
    let mut m = MeshData::default();
    let mut d = Dice(seed.max(1));
    for _ in 0..count {
        // from temple to temple
        let a = d.both() * 1.05;
        let way = vec3(a.sin(), 0.0, a.cos());
        let mut root = crown.middle + way * 0.09 + Vec3::Y * 0.02;
        for _ in 0..3 {
            root = solid.onto(root, 0.0003);
            root.y += 0.0005 + 0.007 * d.roll() * d.roll() - 0.0035 * d.roll() * d.roll() - crown.above(root);
        }
        let root = solid.onto(root, 0.0003);
        let side = if root.x >= crown.part { 1.0 } else { -1.0 };
        let long = 0.006 + 0.014 * d.roll() * d.roll();
        let turn = d.bell() * 0.5;
        let mut dir = vec3(side * (0.75 + 0.4 * a.abs()), 0.55 - 0.9 * a.abs() + turn, -0.3).normalize();
        let mut p = root;
        let mut pts = vec![p];
        for _ in 0..8 {
            let n = solid.out(p);
            dir = (dir - n * dir.dot(n) + vec3(side * 0.05, -0.10, 0.0)).normalize_or(dir);
            p = solid.onto(p + dir * long / 8.0, 0.0005 + 0.0004 * d.roll());
            pts.push(p);
        }
        strand(&mut m, &pts, |t| 0.000_13 * (1.0 - t * 0.85), |p| solid.out(p), d.roll(), 0.0, None);
    }
    m
}

/// Smooth repeatable noise along a line (0..1).
fn noise1(x: f32) -> f32 {
    let at = |i: i32| (((i as f32) * 12.9898).sin() * 43_758.547).fract().abs();
    let i = x.floor();
    at(i as i32) + (at(i as i32 + 1) - at(i as i32)) * smooth(0.0, 1.0, x - i)
}
