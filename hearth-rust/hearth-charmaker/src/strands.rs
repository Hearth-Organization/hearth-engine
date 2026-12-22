//! Hair, brows and lashes strand by strand: thin ribbons lying the way they grow, for the engine's strand material
//! (`MaterialKind::Strands` with `clear_coat` 1). A head of hair is grown from a parting and a few settings, combed
//! into locks that overlap, with loose hairs over them; fewer, wider ribbons make the lighter versions for distance
//! and small devices.

use glam::{Vec2, Vec3, vec2, vec3};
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

/// A lock of hair: the line its middle follows, how wide it is, and how it's combed.
#[derive(Clone)]
pub struct Lock {
    pub line: Vec<Vec3>,
    /// Half its width at the root, middle and tip (metres).
    pub half: [f32; 3],
    /// How thick through (metres), at its fullest.
    pub thick: f32,
    /// How deep under the others it lies (0 on top .. 1).
    pub deep: f32,
    pub hairs: u32,
    /// Stray hairs: how far they wander (metres).
    pub stray: f32,
}

fn three(v: [f32; 3], t: f32) -> f32 {
    // through the three values, smoothly
    let (a, b, c) = (v[0], v[1], v[2]);
    let l = (1.0 - t) * (1.0 - t);
    let m = 2.0 * t * (1.0 - t);
    a * l + (2.0 * b - 0.5 * (a + c)) * m + c * t * t
}

/// Draws the locks as strands `width` metres across. `head` is the solid they lie on (pushed out of it), `crown` where
/// hair grows on it.
pub fn comb(locks: &[Lock], share: f32, width: f32, steps: usize, head: &Field, crown: &Crown, seed: u32) -> MeshData {
    let middle = crown.middle;
    let mut m = MeshData::default();
    let mut d = Dice(seed.max(1));
    let out_of = |p: Vec3| {
        let o = p - middle;
        // below the head the hair faces out sideways
        vec3(o.x, o.y.max(-0.02) * 0.9, o.z).normalize_or(Vec3::Y)
    };
    for l in locks {
        let n = ((l.hairs as f32 * share) as u32).max(3);
        // the lock's own frame along its line
        let k = 48;
        let mut line: Vec<Vec3> = (0..=k).map(|i| along(&l.line, i as f32 / k as f32)).collect();
        for p in line.iter_mut() {
            if head.at(*p) < 0.002 {
                *p = head.onto(*p, 0.002);
            }
        }
        let frames: Vec<(Vec3, Vec3)> = (0..=k)
            .map(|i| {
                let run = (line[(i + 1).min(k)] - line[i.saturating_sub(1)]).normalize_or(-Vec3::Y);
                let o = out_of(line[i]);
                let side = run.cross(o).normalize_or(Vec3::X);
                (side, side.cross(run).normalize_or(o))
            })
            .collect();
        let long: f32 = line.windows(2).map(|w| w[0].distance(w[1])).sum();
        // little bunches within the lock, each drawn together toward its tip
        let bunches: Vec<(Vec2, f32)> = (0..(n as usize / 22).clamp(2, 24)).map(|_| (vec2(d.both(), d.both()), 0.75 + 0.35 * d.roll())).collect();
        for _ in 0..n {
            let b = &bunches[(d.roll() * bunches.len() as f32) as usize % bunches.len()];
            let own = vec2(d.both(), d.both());
            let id = d.roll();
            let reach = (b.1 * (0.80 + 0.22 * d.roll())).min(1.0) * (1.0 - 0.22 * d.roll() * d.roll());
            let (wa, wb, wc) = (d.roll() * std::f32::consts::TAU, d.roll() * std::f32::consts::TAU, 0.6 + d.roll());
            let wander = l.stray * (0.25 + if d.roll() > 0.94 { 3.0 * d.roll() } else { 0.0 });
            let layer = l.deep;
            let at = vec2(d.bell(), d.bell()) * 0.95;
            let first = (line[1] - line[0]).normalize_or(Vec3::Y);
            let mut root = line[0] + frames[0].0 * at.x * 0.013 + first * at.y * 0.013;
            // none grows below the hairline, which thins out unevenly
            let short = 0.001 + 0.007 * d.roll() * d.roll() - crown.above(root);
            if short > 0.0 {
                root += (middle + Vec3::Y * 0.10 - root).normalize_or(Vec3::Y) * short;
            }
            let root = head.onto(root, 0.000_4);
            let pts: Vec<Vec3> = (0..=steps)
                .map(|i| {
                    let t = i as f32 / steps as f32 * reach;
                    let x = t * k as f32;
                    let j = (x as usize).min(k - 1);
                    let f = x - j as f32;
                    let mid = along(&line, t);
                    let side = frames[j].0.lerp(frames[j + 1].0, f);
                    let up = frames[j].1.lerp(frames[j + 1].1, f);
                    let together = smooth(0.15, 1.0, t) * 0.90;
                    let q = own.lerp(b.0, together);
                    let half = three(l.half, t).max(0.0004);
                    // rounded across: thickest in the middle, the edges tucked in
                    let round = (1.0 - q.x * q.x).max(0.0).sqrt();
                    let lift = (q.y * 0.5 + 0.5) * l.thick * round * smooth(0.02, 0.30, t) * (1.0 - 0.55 * t);
                    let sway = vec2((t * 9.0 * wc + wa).sin(), (t * 7.0 * wc + wb).sin()) * wander * t;
                    let p = mid + side * (q.x * half + sway.x) + up * (lift + sway.y);
                    // each hair starts at its own place on the scalp, and joins the lock further on
                    let own_way = 1.0 - smooth(0.0, 0.9, t * long / 0.055);
                    let p = p + (root - p) * own_way;
                    let high = head.at(p);
                    if high < 0.0008 {
                        return head.onto(p, 0.0008);
                    }
                    // it leaves the scalp lying nearly flat, under the hair that comes from nearer the parting
                    let top = 0.001 + t * long * 0.16;
                    if t * long < 0.075 && high > top { p - head.out(p) * (high - top) * smooth(0.075, 0.045, t * long) } else { p }
                })
                .collect();
            let w = width * (0.75 + 0.5 * d.roll());
            strand(&mut m, &pts, |t| w * (1.0 - smooth(0.55, 1.0, t) * 0.85) * (0.45 + 0.55 * smooth(0.0, 0.05, t)), out_of, id, layer, None);
        }
    }
    m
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

/// A hairstyle: long hair falling from a parting.
#[derive(Clone, Copy, Debug)]
pub struct Style {
    /// How long, at the back and at the front (metres).
    pub long: [f32; 2],
    /// How far the top layer stands off the head (metres).
    pub body: f32,
    /// How far waves swing (metres), and how long one is.
    pub wave: [f32; 2],
    pub locks: u32,
    pub hairs: u32,
}

impl Default for Style {
    fn default() -> Style {
        Style { long: [0.60, 0.44], body: 0.012, wave: [0.013, 0.17], locks: 300, hairs: 110 }
    }
}

/// Grows the hair: locks from all over the scalp, each following the head away from the parting, then falling over
/// neck, shoulders and clothes. `solid` is everything it lies on.
pub fn grow(s: &Style, crown: &Crown, solid: &Field, seed: u32) -> Vec<Lock> {
    let mut d = Dice(seed.max(1));
    let mut out = Vec::new();
    let golden = 2.399_963;
    let spread = s.locks * 2;
    for i in 0..spread {
        // evenly over the ball round the head; only what lies above the hairline grows
        let y = 1.0 - 2.0 * (i as f32 + 0.5) / spread as f32;
        let r = (1.0 - y * y).sqrt();
        let a = i as f32 * golden;
        let way = vec3(r * a.sin(), y, r * a.cos());
        let root = solid.leave(crown.middle, way, 0.2, 0.0);
        let high = crown.above(root);
        if high < 0.0 {
            continue;
        }
        let q = root - crown.middle;
        let turn = q.x.atan2(q.z);
        let front = (1.0 - turn.abs() / std::f32::consts::PI).clamp(0.0, 1.0);
        // which side of the parting (it fades out past the crown)
        let over = (q.x - crown.part * smooth(-0.06, 0.02, q.z)).signum();
        // rims and undersides lie close; the top layers stand further off
        let layer = d.roll();
        let ahead = smooth(0.055, 0.02, high) * smooth(0.6, 0.85, front);
        let off = 0.003 + s.body * (1.0 - 0.75 * ahead) * (0.25 + 0.75 * layer) * smooth(0.0, 0.03, high) * (0.22 + 0.78 * smooth(0.0, 0.045, (q.x - crown.part).abs()));
        let long = s.long[0] + (s.long[1] - s.long[0]) * smooth(0.45, 0.8, front);
        let long = long * (0.86 + 0.22 * d.roll()) + 0.06 * smooth(0.02, 0.10, high);
        // away from the parting and back off the face
        let back = 0.55 + 1.1 * smooth(0.55, 0.9, front) * (1.0 - smooth(0.02, 0.07, high));
        let behind = smooth(0.01, -0.05, q.z);
        let mut dir = vec3(over * (1.0 - 0.80 * behind), 0.25 * smooth(0.04, 0.0, high) + 0.15 - 0.75 * behind, -back * (1.0 - 0.4 * behind)).normalize();
        let phase = noise1(turn * 2.2 + 3.0) * 9.0 + d.bell() * 0.35;
        let step = 0.012;
        let n = (long / step) as usize;
        let mut p = root;
        let mut line = vec![root - solid.out(root) * 0.001];
        let mut side = Vec3::X * over;
        for k in 1..=n {
            let far = k as f32 * step;
            // gravity takes over as it leaves the crown
            let pull = 0.10 + 0.22 * smooth(0.02, 0.16, far);
            dir = (dir + vec3(0.0, -pull, 0.0)).normalize();
            p += dir * step;
            let want = off * smooth(0.0, 0.07, far) + 0.002;
            let now = solid.at(p);
            if now < want {
                p += solid.out(p) * (want - now);
            } else if p.y > crown.eyes - 0.02 && now > want {
                // held to the head by the hair over it
                p -= solid.out(p) * (now - want) * 0.5;
            }
            // never across the face
            let f = p - crown.middle;
            let below = crown.eyes + 0.045 - p.y;
            if f.z > 0.0 && below > 0.0 && below < 0.24 {
                let edge = 0.063 + 0.012 * smooth(0.0, 0.05, below) - 0.028 * smooth(0.10, 0.20, below);
                if f.x.abs() < edge && f.z > 0.02 {
                    let to = edge * if f.x.abs() > 0.03 { f.x.signum() } else { over };
                    p.x += (crown.middle.x + to - p.x).clamp(-0.005, 0.005);
                }
            }
            // it falls in front of the shoulders or behind them, not out over the arms
            let low = crown.eyes - 0.14 - p.y;
            let beside = smooth(crown.eyes - 0.02, crown.eyes - 0.10, p.y);
            if beside > 0.0 {
                let to = 0.055 - 0.125 * smooth(1.05, 1.40, turn.abs());
                p.z += (to - f.z).clamp(-0.007, 0.007) * beside * if (to - f.z) * to.signum() > 0.0 { 1.0 } else { 0.35 };
            }
            if low > 0.0 {
                p.x -= f.x.signum() * (f.x.abs() - 0.100 + 0.028 * smooth(1.2, 1.8, turn.abs())).clamp(0.0, 0.007);
            }
            let was = line[k - 1];
            // caught on a shoulder: it slides off to the front or the back, never piling up
            let gone = p - was;
            if low_down(p.y, crown) && gone.length() < step * 0.7 {
                let n = solid.out(p);
                let way = vec3(-f.x.signum() * 0.25, -0.3, if turn.abs() < 1.22 { 1.0 } else { -1.0 });
                p = was + (way - n * way.dot(n)).normalize_or(-Vec3::Y) * step;
                let now = solid.at(p);
                if now < off {
                    p += solid.out(p) * (off - now);
                }
            }
            dir = (p - was).normalize_or(dir);
            if k == 1 || dir.cross(side).length() < 0.2 {
                side = dir.cross(Vec3::Y).normalize_or(side);
            }
            line.push(p);
        }
        // waves, growing toward the ends
        let m = line.len();
        let base = line.clone();
        for k in 1..m {
            let far = k as f32 * step;
            let run = (base[(k + 1).min(m - 1)] - base[k - 1]).normalize_or(-Vec3::Y);
            let o = vec3(base[k].x - crown.middle.x, 0.0, base[k].z - crown.middle.z + 0.02).normalize_or(Vec3::Z);
            let across = run.cross(o).normalize_or(Vec3::X);
            let w = s.wave[0] * smooth(0.10, 0.36, far);
            let t = far / s.wave[1] * std::f32::consts::TAU + phase;
            line[k] += across * t.sin() * w + o * (t * 1.0 + 1.3).cos() * w * 0.55;
        }
        let wide = 0.011 + 0.006 * d.roll();
        out.push(Lock { line, half: [wide * 0.8, wide * 1.5, wide * 0.12], thick: 0.007 + 0.006 * layer, deep: (1.0 - layer) * 0.75, hairs: s.hairs, stray: 0.0022 });
    }
    out
}

fn low_down(y: f32, crown: &Crown) -> bool {
    y < crown.eyes - 0.10
}

/// A fringe: wisps from above the forehead, falling to the brows and swept aside from the parting, the outer ones
/// longer and running into the hair at the temples.
pub fn fringe(s: &Style, crown: &Crown, solid: &Field, count: u32, seed: u32) -> Vec<Lock> {
    let mut d = Dice(seed.max(1));
    (0..count)
        .map(|i| {
            let u = ((i as f32 + 0.5 + 0.4 * d.both()) / count as f32 * 2.0 - 1.0).clamp(-1.0, 1.0);
            let layer = d.roll();
            let a = u * 0.92;
            // the root, a little way behind the hairline
            let way = vec3(a.sin(), 0.0, a.cos());
            let edge = crown.middle + way * 0.09;
            let high = crown.eyes + 0.047 + 0.010 + 0.020 * layer + 0.030 * d.roll() * d.roll();
            let root = solid.leave(vec3(crown.middle.x, high - 0.02, crown.middle.z), (edge - crown.middle + Vec3::Y * 0.045).normalize(), 0.2, 0.0);
            let side = if root.x - crown.part >= 0.0 { 1.0 } else { -1.0 };
            let out = (root.x - crown.part).abs() / 0.07;
            // how far down it hangs: to the brows in the middle, past the cheekbone at the sides
            let end = crown.eyes + 0.024 - 0.016 * d.roll() - 0.105 * smooth(0.55, 1.15, out) + 0.006 * d.both();
            let sweep = side * (0.010 + 0.020 * smooth(0.0, 0.7, out) + 0.010 * d.roll());
            let front = |x: f32, y: f32, off: f32| {
                // on the face's front at this place, `off` metres out
                let r = vec3(x, y, crown.middle.z);
                let w = vec3(x * 0.55, 0.0, 0.085).normalize();
                solid.leave(r - w * 0.01, w, 0.16, off)
            };
            let lift = 0.010 + 0.010 * layer;
            let mut line = vec![root - solid.out(root) * 0.001, root + solid.out(root) * (lift * 0.8) + vec3(sweep * 0.12, 0.004, 0.004)];
            let top = root.y - 0.008;
            for k in 1..=5 {
                let t = k as f32 / 5.0;
                let y = top + (end - top) * t;
                let x = root.x + sweep * (0.25 * t + 1.1 * t * t) * if out > 0.55 { 1.25 } else { 1.0 };
                line.push(front(x, y, lift * (1.0 - 0.45 * t) + 0.004 + 0.004 * (std::f32::consts::PI * t).sin()));
            }
            let wide = 0.0075 + 0.004 * d.roll();
            Lock { line, half: [wide * 0.9, wide * 1.15, wide * 0.10], thick: 0.0045, deep: (1.0 - layer) * 0.35, hairs: (s.hairs as f32 * 0.55) as u32, stray: 0.0012 }
        })
        .collect()
}

/// A curtain fringe: locks from the front of the parting, lifted a little, sweeping aside over the forehead and falling
/// along the cheekbones; a few short wisps stay on the forehead.
pub fn curtain(s: &Style, crown: &Crown, solid: &Field, count: u32, seed: u32) -> Vec<Lock> {
    let mut d = Dice(seed.max(1));
    let front = |x: f32, y: f32, off: f32| {
        let w = vec3(x * 0.62, 0.0, 0.085).normalize();
        solid.leave(vec3(x * 0.6, y, crown.middle.z), w, 0.16, off)
    };
    let mut out = Vec::new();
    for i in 0..count {
        let side = if i % 2 == 0 { 1.0f32 } else { -1.0 };
        let u = (i / 2) as f32 / (count / 2).max(1) as f32;
        let layer = 0.2 + 0.5 * d.roll();
        let wisp = d.roll() > 0.80;
        // the root: beside the parting, from the hairline back
        let x0 = crown.part + side * (0.002 + 0.020 * u + 0.004 * d.roll());
        let root = front(x0, crown.eyes + 0.050 + 0.052 * d.roll() * d.roll().max(0.3), 0.0);
        let lift = 0.003 + 0.006 * layer;
        let own = d.both() * 0.004;
        let far = |k: f32| (k + own) * side + crown.part * 0.35;
        let mut line = vec![root - solid.out(root) * 0.001, root + solid.out(root) * lift * 0.7 + vec3(side * 0.009, 0.001, 0.0)];
        if wisp {
            let drop = 0.016 + 0.018 * d.roll();
            line.push(front(x0 + side * 0.008, root.y - drop * 0.5, 0.006));
            line.push(front(x0 + side * (0.016 + 0.01 * d.roll()), root.y - drop, 0.003));
        } else {
            line.push(front(far(0.030 + 0.012 * u), crown.eyes + 0.046 + own, lift + 0.004));
            // (they fan out: the later ones fall further back, over the temple)
            let aside = |p: Vec3, k: f32| p + vec3(side * 0.006, 0.0, -0.046) * u * k;
            line.push(aside(front(far(0.051 + 0.010 * u), crown.eyes + 0.025 + own, lift + 0.004), 0.45));
            line.push(aside(front(far(0.067 + 0.005 * u), crown.eyes - 0.006, lift + 0.002), 0.7));
            let long = 0.045 + 0.055 * d.roll() + 0.03 * u;
            let low = aside(front(far(0.071), crown.eyes - 0.040, 0.006 + lift * 0.5), 1.0);
            line.push(low);
            line.push(low + vec3(side * (0.001 + 0.006 * d.roll()), -long * 0.5, -0.006));
            line.push(low + vec3(-side * 0.004 * d.roll(), -long, -0.004 - 0.006 * d.roll()));
        }
        let wide = if wisp { 0.0022 } else { 0.0070 + 0.004 * d.roll() };
        let hairs = if wisp { 0.10 } else { 0.62 };
        out.push(Lock { line, half: [wide * 0.8, wide * 1.2, wide * 0.10], thick: if wisp { 0.001 } else { 0.0045 }, deep: (1.0 - layer) * 0.35, hairs: (s.hairs as f32 * hairs) as u32, stray: 0.0016 });
    }
    out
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
