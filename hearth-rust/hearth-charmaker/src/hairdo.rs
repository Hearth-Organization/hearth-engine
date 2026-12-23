//! Hair by number, made from locks: ways the whole head is worn (slicked back, locs, curls, an afro, cornrows, a crest)
//! and things to add to any hair: buns, ponytails, plaits, drill curls, a crown of plaits, a lock standing up. A fringe
//! from one hand-made head, the back of another or one of these, and an addition make thousands of heads of hair.

use std::f32::consts::{PI, TAU};

use glam::{Vec3, vec2, vec3};

use crate::garments::{Corner, Dummy, Garment, Pattern, Pick, Stuff, mix, smooth};

/// Ways to wear the whole head, but for the fringe.
pub const HEADS: &[&str] = &["slick", "locs", "curls", "afro", "rows", "crest"];
/// What can be added to a head of hair.
pub const ADDS: &[&str] = &["buns", "twinbuns", "tails", "twintails", "braids", "twinbraids", "drills", "crowns", "ahoges", "sidelocks"];

pub(crate) fn numbered(name: &str) -> Option<(&'static str, u32)> {
    let at = name.find(|c: char| c.is_ascii_digit())?;
    let n = name[at..].parse().ok()?;
    HEADS.iter().chain(ADDS).find(|k| **k == &name[..at]).map(|k| (*k, n))
}

const H: Stuff = Stuff::Hair;

/// The head: its middle and how far out the scalp is each way.
struct Skull {
    c: Vec3,
    r: Vec3,
}

impl Skull {
    fn new(d: &Dummy) -> Skull {
        let (lo, hi) = d.head;
        let r = vec3((hi.x - lo.x) / 2.0 + 0.004, 0.110, (hi.z - lo.z) / 2.0 + 0.004);
        Skull { c: vec3((lo.x + hi.x) / 2.0, hi.y - 0.104, (lo.z + hi.z) / 2.0 - 0.004), r }
    }
    /// A place on the scalp: `a` round from straight ahead toward her left, `e` up from level; `out` metres off it.
    fn at(&self, a: f32, e: f32, out: f32) -> Vec3 {
        let way = vec3(a.sin() * e.cos(), e.sin(), a.cos() * e.cos());
        self.c + way * (self.r + Vec3::splat(out))
    }
    fn way(&self, p: Vec3) -> Vec3 {
        ((p - self.c) / self.r).normalize_or(Vec3::Y)
    }
    /// Kept outside the head by at least `out`.
    fn off(&self, p: Vec3, out: f32) -> Vec3 {
        let q = (p - self.c) / (self.r + Vec3::splat(out));
        if q.length_squared() < 1.0 { self.c + q.normalize_or(Vec3::Y) * (self.r + Vec3::splat(out)) } else { p }
    }
}

/// How low hair grows at each way round: the forehead, over the ears, the nape.
fn hairline(a: f32) -> f32 {
    let b = a.abs().min(TAU - a.abs()) / PI;
    // (a little lower in the middle than at the temples, then down before the ears)
    if b < 0.24 { mix(0.52, 0.56, smooth(0.0, 0.12, b)) - 0.10 * smooth(0.12, 0.24, b) } else if b < 0.50 { mix(0.46, -0.02, smooth(0.24, 0.50, b)) } else { mix(-0.02, -0.62, smooth(0.52, 0.80, b)) }
}

struct Make<'a> {
    d: &'a Dummy,
    s: Skull,
    g: &'a mut Garment,
}

impl Make<'_> {
    /// Hair on the head goes with the head; what hangs on the shoulders and back rests there.
    fn bend(&self, p: Vec3) -> Vec<(usize, f32)> {
        let w = smooth(self.d.neck.y - 0.12, self.d.neck.y + 0.03, p.y);
        if w > 0.995 { vec![(self.d.bones.head, 1.0)] } else { vec![(self.d.bones.head, w), (self.d.bones.chest, 1.0 - w)] }
    }

    /// Kept clear of the head, the neck, the shoulders and the back.
    fn clear(&self, p: Vec3, r: f32) -> Vec3 {
        let mut p = self.s.off(p, r * 0.8);
        if p.y < self.d.neck.y + 0.03 {
            let y = p.y;
            let mid = self.d.out(y, 0.0).1;
            let a = (p.x - mid.x).atan2(p.z - mid.y);
            let out = self.d.out(y, a).0.min(0.24) + r + 0.030;
            let now = vec2(p.x - mid.x, p.z - mid.y);
            if now.length() < out {
                let q = now.normalize_or(vec2(0.0, -1.0)) * out;
                p = vec3(mid.x + q.x, y, mid.y + q.y);
            }
        }
        p
    }

    /// A lock along a line: `wide` across at its thickest, a rounded ribbon tapering to a point (`blunt`: not).
    fn lock(&mut self, s: Stuff, line: &[Vec3], face: &dyn Fn(Vec3) -> Vec3, wide: f32, thick: f32, blunt: bool) {
        let n = line.len();
        let mut far = vec![0.0f32];
        for w in line.windows(2) {
            far.push(far[far.len() - 1] + w[0].distance(w[1]));
        }
        let long = far[n - 1].max(1e-4);
        let bends: Vec<_> = line.iter().map(|p| self.bend(*p)).collect();
        let cols = 8;
        let seed = (line[0].x * 37.0 + line[0].z * 91.0 + line[0].y * 13.0).fract();
        self.g.sheet(s, n, cols, true, &|i, k| {
            let t = far[i] / long;
            let way = (line[(i + 1).min(n - 1)] - line[i.saturating_sub(1)]).normalize_or(Vec3::NEG_Y);
            let up = face(line[i]);
            let side = way.cross(up).normalize_or(Vec3::X);
            let up = side.cross(way);
            let q = if blunt { mix(0.86, 1.0, (t * PI).sin()) } else { smooth(0.0, 0.10, t).max(0.55) * (1.0 - smooth(0.45, 1.02, t).powf(1.4)) };
            let a = k as f32 / cols as f32 * TAU;
            Corner { p: line[i] + side * a.cos() * wide * 0.5 * q + up * a.sin() * thick * 0.5 * q.sqrt().min(1.0) * if blunt { 1.0 } else { q.max(0.02).sqrt() }, uv: vec2(seed + a.cos() * wide * 0.5, 0.06 + far[i] * 0.55), bend: bends[i].clone() }
        });
    }

    fn cord(&mut self, s: Stuff, line: &[Vec3], r: &dyn Fn(f32) -> f32, cols: usize) {
        let n = line.len();
        let bends: Vec<_> = line.iter().map(|p| self.bend(*p)).collect();
        let mut far = 0.0;
        let along: Vec<f32> = (0..n).map(|i| { if i > 0 { far += line[i].distance(line[i - 1]); } far }).collect();
        let mut side = (line[1] - line[0]).any_orthogonal_vector().normalize_or(Vec3::X);
        let frames: Vec<(Vec3, Vec3)> = (0..n).map(|i| {
            let way = (line[(i + 1).min(n - 1)] - line[i.saturating_sub(1)]).normalize_or(Vec3::NEG_Y);
            side = (side - way * side.dot(way)).normalize_or(way.any_orthonormal_vector());
            (side, way.cross(side))
        }).collect();
        self.g.sheet(s, n, cols, true, &|i, k| {
            let a = k as f32 / cols as f32 * TAU;
            let q = r(i as f32 / (n - 1) as f32);
            Corner { p: line[i] + (frames[i].0 * a.cos() + frames[i].1 * a.sin()) * q, uv: vec2(a / TAU * 0.05, 0.04 + along[i] * 0.6), bend: bends[i].clone() }
        });
    }

    fn ball(&mut self, s: Stuff, c: Vec3, r: Vec3) {
        let b = self.bend(c);
        self.g.sheet(s, 7, 10, true, &|i, k| {
            let (v, u) = (i as f32 / 6.0 * PI, k as f32 / 10.0 * TAU);
            Corner { p: c + vec3(v.sin() * u.sin(), v.cos(), v.sin() * u.cos()) * r, uv: vec2(u * 0.02, v * 0.02), bend: b.clone() }
        });
    }

    /// A band or ribbon tying hair at `p`, round the way it goes.
    fn tie(&mut self, q: &mut Pick, p: Vec3, way: Vec3, r: f32) {
        let way = way.normalize_or(Vec3::NEG_Y);
        let x = way.any_orthonormal_vector();
        let y = way.cross(x);
        let s = q.of(&[Stuff::Second(Pattern::Plain), Stuff::Second(Pattern::Plain), Stuff::Main(Pattern::Plain), Stuff::Gold, Stuff::Leather]);
        let ring: Vec<Vec3> = (0..=16).map(|k| { let a = k as f32 / 16.0 * TAU; p + (x * a.cos() + y * a.sin()) * r }).collect();
        self.cord(s, &ring, &|_| 0.0042, 7);
        if q.maybe(0.35) && !matches!(s, Stuff::Gold | Stuff::Leather) {
            // a bow
            let out = (p - self.s.c).normalize_or(Vec3::NEG_Z);
            let across = Vec3::Y.cross(out).normalize_or(Vec3::X);
            let c = p + out * (r + 0.004);
            for sd in [-1.0f32, 1.0] {
                let loop_: Vec<Vec3> = (0..=10).map(|k| { let t = k as f32 / 10.0; c + across * sd * 0.062 * (t * PI).sin() + Vec3::Y * 0.024 * (t * TAU).sin() + out * 0.012 * (t * PI).sin() }).collect();
                self.lock(s, &loop_, &|_| out, 0.026, 0.006, true);
                let tail: Vec<Vec3> = (0..=6).map(|k| { let t = k as f32 / 6.0; c + across * sd * (0.010 + 0.030 * t) - Vec3::Y * 0.10 * t + out * 0.006 }).collect();
                self.lock(s, &tail, &|_| out, 0.022, 0.004, true);
            }
            self.ball(s, c + out * 0.004, Vec3::splat(0.011));
        }
    }

    /// The scalp covered with hair combed toward `to` (a place on the head).
    fn cap(&mut self, to: Vec3, lift: f32, q: &mut Pick) {
        let (rows, cols) = (14usize, 72usize);
        let pole = self.s.way(to);
        let head = self.d.bones.head;
        let (c, r) = (self.s.c, self.s.r);
        // each comb line from the hairline to where it's gathered
        let seed = q.unit() * 9.0;
        self.g.sheet(H, rows, cols, true, &|i, k| {
            let a = -(k as f32) / cols as f32 * TAU;
            let t = i as f32 / (rows - 1) as f32;
            let e = hairline(a.rem_euclid(TAU).min(TAU - a.rem_euclid(TAU))) + 0.02 * (a * 23.0 + seed).sin();
            let from = vec3(a.sin() * e.cos(), e.sin(), a.cos() * e.cos());
            let way = from.lerp(pole, t).normalize_or(pole);
            // (thin at the hairline, full above, small ridges of combed locks)
            let out = lift * smooth(0.0, 0.30, t) + 0.0015 + 0.0022 * (a * 18.0 + seed).sin() * smooth(0.0, 0.2, t) * smooth(1.0, 0.7, t);
            Corner { p: c + way * (r + Vec3::splat(out)), uv: vec2(a / TAU * 0.55, 0.05 + t * 0.20), bend: vec![(head, 1.0)] }
        });
    }

    /// A plait of three along a line.
    fn braid(&mut self, q: &mut Pick, line: &[Vec3], r: f32, taper: f32, tied: bool) {
        let n = line.len();
        let mut far = vec![0.0f32];
        for w in line.windows(2) {
            far.push(far[far.len() - 1] + w[0].distance(w[1]));
        }
        let long = far[n - 1];
        let at = |f: f32| -> (Vec3, Vec3) {
            let f = f.clamp(0.0, long);
            let i = far.partition_point(|x| *x < f).clamp(1, n - 1);
            let (a, b) = (line[i - 1], line[i]);
            (a.lerp(b, (f - far[i - 1]) / (far[i] - far[i - 1]).max(1e-5)), (b - a).normalize_or(Vec3::NEG_Y))
        };
        let size = |t: f32| r * mix(1.0, taper, t);
        let turns = long / (r * 4.4);
        let steps = ((turns * 14.0) as usize).max(12);
        let c = self.s.c;
        let out_of = |p: Vec3| { let o = p - c; vec3(o.x, if p.y > c.y - 0.08 { o.y } else { 0.0 }, o.z).normalize_or(Vec3::NEG_Z) };
        for k in 0..3 {
            let l: Vec<Vec3> = (0..=steps).map(|i| {
                let t = i as f32 / steps as f32;
                let (p, way) = at(t * long);
                let up = out_of(p);
                let side = way.cross(up).normalize_or(Vec3::X);
                let up = side.cross(way);
                let f = t * turns * TAU + k as f32 * TAU / 3.0;
                p + side * f.sin() * size(t) * 0.62 + up * (f * 2.0).sin() * size(t) * 0.36
            }).collect();
            self.cord(H, &l, &|t| size(t) * 0.60, 8);
        }
        if tied {
            let (p, way) = at(long);
            let w = size(1.0);
            self.tie(q, p - way * 0.006, way, w * 0.95);
            for k in 0..5 {
                let a = k as f32 / 5.0 * TAU;
                let x = way.any_orthonormal_vector();
                let o = (x * a.cos() + way.cross(x) * a.sin()) * w;
                let l: Vec<Vec3> = (0..6).map(|i| { let t = i as f32 / 5.0; p - way * 0.012 + o * (0.4 + 0.7 * (t * 2.6).sin()) + way * (0.075 * t) }).collect();
                self.lock(H, &l, &|_| o.normalize_or(Vec3::X), w * 1.1, w * 0.7, false);
            }
        }
    }

    /// Where a hanging length of hair falls: from `p`, thrown out along `out`, down `long`, kept clear of the body.
    fn fall(&self, p: Vec3, out: Vec3, throw: f32, long: f32, r: f32, sway: f32, n: usize) -> Vec<Vec3> {
        let mut v = out.normalize_or(Vec3::NEG_Z) * throw * 9.0 + Vec3::Y * throw * 3.0;
        let mut at = p;
        let step = long / (n - 1) as f32;
        let mut l = vec![p];
        for i in 1..n {
            // (gravity bends it over; then it hangs)
            v += Vec3::NEG_Y * step * 26.0;
            v *= 0.92;
            let t = i as f32 / n as f32;
            let way = (v + vec3((t * 5.0 + sway * 7.0).sin(), 0.0, (t * 4.0 + sway * 3.0).cos()) * 0.10 * sway * v.length()).normalize_or(Vec3::NEG_Y);
            at = self.clear(at + way * step, r);
            l.push(at);
        }
        l
    }

    /// A tail of hair from a tie: many locks falling together.
    fn tail(&mut self, q: &mut Pick, p: Vec3, out: Vec3, long: f32, full: f32, wave: f32) {
        let n = 15 + (full * 5.0) as usize;
        let out = out.normalize_or(Vec3::NEG_Z);
        let x = out.any_orthonormal_vector();
        let y = out.cross(x);
        for k in 0..n {
            let f = (k as f32 + 0.5) / n as f32;
            let a = k as f32 * 2.399_963;
            let spread = f.sqrt();
            let o = (x * a.cos() + y * a.sin()) * spread;
            let own = long * mix(1.0, 0.72, q.unit() * spread);
            let mut l = self.fall(p + o * 0.012, out + o * 0.55 * full, 0.055 * full * q.from(0.8, 1.15), own, 0.012 * full * (1.0 + spread), q.unit() * 0.6, 18);
            for (i, c) in l.iter_mut().enumerate() {
                let t = i as f32 / 17.0;
                let w = (o * 0.030 * full * (t * PI * 0.9).sin()) + x * (t * 11.0 + a).sin() * wave * t;
                *c += w;
            }
            for c in l.iter_mut().skip(3) {
                *c = self.clear(*c, 0.010);
            }
            let c = self.s.c;
            self.lock(H, &l, &move |p| { let o2 = p - c; vec3(o2.x, 0.0, o2.z).normalize_or(Vec3::NEG_Z) }, 0.036 * full.max(0.8), 0.020, false);
        }
    }

    /// Hair wound into a knot, `r` across, standing on the head at `p`.
    fn bun(&mut self, q: &mut Pick, p: Vec3, r: f32, style: u32) {
        let out = (p - self.s.c).normalize_or(Vec3::Y);
        let x = out.any_orthonormal_vector();
        let y = out.cross(x);
        let c = p + out * r * 0.52;
        let place = |v: Vec3| c + x * v.x + y * v.y + out * v.z;
        // its heart, so nothing shows through
        self.ball(H, c, Vec3::splat(r * 0.80));
        if style == 1 {
            // a plait wound round
            let l: Vec<Vec3> = (0..64).map(|k| { let t = k as f32 / 63.0; let a = t * TAU * 2.2; let q = r * mix(0.92, 0.22, t); place(vec3(a.cos() * q, a.sin() * q, mix(-0.20, 0.62, t) * r)) }).collect();
            self.braid(q, &l, r * 0.34, 0.8, false);
        } else {
            // locks sweeping round and in at the top
            let n = 11;
            for k in 0..n {
                let a0 = k as f32 / n as f32 * TAU;
                let l: Vec<Vec3> = (0..14).map(|i| { let t = i as f32 / 13.0; let v = mix(-0.75, 1.45, t); let a = a0 + t * q_turn(style); let q = v.cos().max(0.0) * r * 0.98; place(vec3(a.cos() * q, a.sin() * q, v.sin() * r * 0.92)) }).collect();
                self.lock(H, &l, &move |p| (p - c).normalize_or(Vec3::Y), r * 0.74, r * 0.30, true);
            }
        }
        self.tie(q, p + out * r * 0.02, out, r * 0.80);
        if q.maybe(0.25) {
            // a pin through it
            let way = (x * 0.9 + y * 0.35 + Vec3::Y * 0.2).normalize();
            let l = [c - way * r * 1.9, c, c + way * r * 1.9];
            self.cord(Stuff::Gold, &l, &|_| 0.0028, 6);
            let s = q.of(&[Stuff::Gem(0), Stuff::Gem(1), Stuff::Gem(2), Stuff::Gem(4), Stuff::Gold]);
            self.ball(s, l[2], Vec3::splat(0.0095));
        }
    }

    /// A curl hanging like a wood shaving.
    fn drill(&mut self, p: Vec3, out: Vec3, long: f32, r: f32, turns: f32, way: f32) {
        let line = self.fall(p, out, 0.030, long, r, 0.0, 14);
        let n = (turns * 14.0) as usize;
        let l: Vec<Vec3> = (0..=n).map(|i| {
            let t = i as f32 / n as f32;
            let f = t * 13.0;
            let k = (f as usize).min(12);
            let c = line[k].lerp(line[k + 1], f - k as f32);
            let a = t * turns * TAU * way;
            c + vec3(a.cos(), 0.0, a.sin()) * r * smooth(0.0, 0.10, t) * mix(1.0, 0.30, t * t)
        }).collect();
        self.cord(H, &l, &|t| r * 0.62 * smooth(-0.05, 0.10, t) * mix(1.0, 0.24, t * t), 9);
    }
}

fn q_turn(style: u32) -> f32 {
    [2.4, 0.0, 1.2, 3.4][style as usize % 4]
}

/// Hair by its name ("buns12", "locs3"), on a body.
pub fn hair(d: &Dummy, name: &str) -> Option<Garment> {
    let (kind, n) = numbered(name)?;
    let mut g = Garment::default();
    let q = &mut Pick::new(kind, n);
    let mut m = Make { d, s: Skull::new(d), g: &mut g };
    let back = |e: f32| (PI, e);
    // (azimuths past a half turn read as her right)
    match kind {
        "slick" => {
            // combed back smooth to where it's tied
            let (a, e) = q.of(&[back(0.95), back(0.55), back(0.15), back(-0.25)]);
            let p = m.s.at(a, e, 0.006);
            m.cap(p, q.from(0.008, 0.018), q);
            let out = p - m.s.c;
            match q.of(&[0, 0, 1, 1, 2, 3, 4]) {
                0 => { let (r, s) = (q.from(0.036, 0.060), q.of(&[0, 1, 2, 3])); m.bun(q, p, r, s) }
                1 => { m.tie(q, p + out.normalize() * 0.010, out, 0.019); let (l, f, w) = (q.from(0.22, 0.75), q.from(0.8, 1.35), q.of(&[0.0, 0.008, 0.020])); m.tail(q, p, out, l, f, w) }
                2 => { let r = q.from(0.018, 0.030); let l = m.fall(p, out, 0.03, q.from(0.35, 0.80), r * 1.4, 0.0, 30); m.braid(q, &l, r, 0.6, true) }
                3 => { m.tie(q, p + out.normalize() * 0.008, out, 0.016); let l = q.from(0.07, 0.14); m.tail(q, p, out, l, 0.7, 0.0) }
                _ => {
                    for k in 0..q.of(&[2usize, 3]) {
                        let p = m.s.at(PI + (k as f32 - 1.0) * 0.35, e - 0.1, 0.004);
                        let l = m.fall(p, p - m.s.c, 0.02, 0.45, 0.02, 0.0, 26);
                        m.braid(q, &l, 0.014, 0.6, true);
                    }
                }
            }
        }
        "locs" | "curls" => {
            let (long, w) = if kind == "locs" { (q.from(0.10, 0.62), q.from(0.0068, 0.0115)) } else { (q.from(0.09, 0.42), q.from(0.011, 0.020)) };
            m.cap(m.s.at(PI, 1.35, 0.0), 0.022, q);
            let up = q.maybe(0.25);
            let mut k = 0;
            let rings = 6;
            for i in 0..rings {
                let ring = i as f32 / (rings - 1) as f32;
                let count = ((mix(24.0, 7.0, ring)) * if kind == "locs" { 1.35 } else { 1.0 }) as usize;
                for j in 0..count {
                    k += 1;
                    let a = (j as f32 + 0.5 * (i % 2) as f32) / count as f32 * TAU;
                    let b = a.min(TAU - a);
                    let low = hairline(b);
                    let e = mix(low + 0.06, 1.35, ring);
                    // (none hangs over the face: those from the front go to the sides)
                    let sd = if a < PI { 1.0 } else { -1.0 };
                    let to = if b < 1.15 { mix(b, 1.45, 0.85 + 0.15 * q.unit()) * sd } else { a };
                    let p = m.s.at(a, e, 0.003);
                    let out = vec3(to.sin(), 0.25, to.cos());
                    let own = long * mix(0.85, 1.1, q.unit()) + (e - low) * 0.05;
                    let mut l: Vec<Vec3> = Vec::new();
                    // over the scalp first, to where it hangs from
                    let (a1, e1) = (to, hairline(b.max(1.15)) + 0.16 + 0.10 * ring);
                    let d0 = (p, m.s.at(a1, e1, 0.010 + 0.016 * ring));
                    for s in 0..7 {
                        let t = s as f32 / 6.0;
                        let v = m.s.way(d0.0).lerp(m.s.way(d0.1), t).normalize_or(Vec3::Y);
                        l.push(m.s.c + v * (m.s.r + Vec3::splat(0.004 + (0.012 + 0.018 * ring) * smooth(0.0, 0.5, t))));
                    }
                    let from = l[6];
                    let f = m.fall(from, out, 0.012, own, w * 1.2, q.unit() * 0.5, 14);
                    l.extend(&f[1..]);
                    if up && kind == "locs" && k % 3 == 0 {
                        l.truncate(9);
                    }
                    if kind == "locs" {
                        let s = q.unit() * 9.0;
                        m.cord(H, &l, &move |t| w * (1.0 + 0.10 * (t * 60.0 + s).sin()) * mix(1.0, 0.72, t), 6);
                        if k % 5 == 0 {
                            let at = l[l.len() - 3];
                            m.ball(Stuff::Gold, at, vec3(w * 1.35, w * 1.1, w * 1.35));
                        }
                    } else {
                        let turns = (own + 0.06) / 0.040;
                        let n = (turns * 9.0) as usize;
                        let c = l.clone();
                        let s = q.unit() * TAU;
                        let curl: Vec<Vec3> = (0..=n).map(|i| { let t = i as f32 / n as f32; let f = t * (c.len() - 1) as f32; let k = (f as usize).min(c.len() - 2); let a = t * turns * TAU + s; m.s.off(c[k].lerp(c[k + 1], f - k as f32) + vec3(a.cos(), a.sin() * 0.3, a.sin()) * w * smooth(0.0, 0.3, t), 0.006) }).collect();
                        m.cord(H, &curl, &move |t| w * 0.52 * mix(1.0, 0.45, t), 6);
                    }
                }
            }
        }
        "afro" => {
            let big = q.from(0.035, 0.105);
            let puffs = q.maybe(0.35);
            if puffs {
                // parted and gathered into two
                m.cap(m.s.at(PI, 1.2, 0.0), 0.008, q);
                for sd in [-1.0f32, 1.0] {
                    let r = big.max(0.055) * 0.95;
                    let p = m.s.at(sd * 2.0, 0.85, 0.0);
                    let c = p + (p - m.s.c).normalize() * r * 0.75;
                    tight(&mut m, q, c, Vec3::splat(r), 150, None);
                    m.tie(q, p + (p - m.s.c).normalize() * 0.008, p - m.s.c, r * 0.55);
                }
            } else {
                let c = m.s.c + vec3(0.0, big * 0.35, -big * 0.15);
                let r = m.s.r + vec3(big, big * 0.85, big);
                m.cap(m.s.at(PI, 1.35, 0.0), 0.014, q);
                tight(&mut m, q, c, r, 420, Some(()));
            }
        }
        "rows" => {
            // plaits close on the scalp, front to back, their ends hanging
            let count = q.of(&[7usize, 9, 9, 11]);
            m.cap(m.s.at(PI, 0.1, 0.0), 0.002, q);
            let long = q.from(0.04, 0.50);
            for k in 0..count {
                let f = (k as f32 + 0.5) / count as f32 * 2.0 - 1.0;
                let x = f * 0.98;
                let l: Vec<Vec3> = (0..26).map(|i| {
                    // over the head in a plane, from the hairline to the nape
                    let t = i as f32 / 25.0;
                    let lean = x * 1.18;
                    let start = 0.75 + x.abs() * 0.25;
                    let v = mix(start, PI + 0.42 - x.abs() * 0.25, t);
                    let w = vec3(lean.sin(), lean.cos() * v.sin(), lean.cos() * v.cos());
                    m.s.c + w * (m.s.r + Vec3::splat(0.0055))
                }).collect();
                let end = l[25];
                let mut l = l;
                let fall = m.fall(end, vec3(x * 0.4, -0.3, -1.0), 0.008, long, 0.012, 0.0, 22);
                l.extend(&fall[1..]);
                m.braid(q, &l, 0.0105, 0.75, k % 3 == 0 && long > 0.12);
            }
        }
        "crest" => {
            // shaved close at the sides, standing in the middle
            m.cap(m.s.at(PI, 1.3, 0.0), 0.0015, q);
            let tall = q.from(0.05, 0.13);
            for i in 0..26 {
                let t = i as f32 / 25.0;
                let v = mix(0.80, PI + 0.30, t);
                for sd in [-1.0f32, 0.0, 1.0] {
                    let w = vec3(sd * 0.16, v.sin(), v.cos()).normalize();
                    let p = m.s.c + w * (m.s.r + Vec3::splat(-0.002));
                    let h = tall * mix(0.75, 1.0, (t * PI).sin()) * q.from(0.85, 1.1);
                    let l: Vec<Vec3> = (0..8).map(|k| { let s = k as f32 / 7.0; p + w * h * s + vec3(sd * 0.010 * s, 0.0, -0.030 * s * s) }).collect();
                    m.lock(H, &l, &|_| Vec3::X, 0.030, 0.018, false);
                }
            }
        }
        "buns" => {
            let (a, e) = q.of(&[(PI, 1.05), (PI, 0.75), (PI, 0.25), (PI, -0.20), (2.3, 0.75), (0.0, 1.5)]);
            let p = m.s.at(a, e, 0.018);
            let (r, s) = (q.from(0.034, 0.062), q.of(&[0, 1, 2, 3]));
            m.bun(q, p, r, s);
        }
        "twinbuns" => {
            let (a, e, r, s, tails) = (q.from(1.55, 2.25), q.from(0.60, 1.0), q.from(0.028, 0.048), q.of(&[0, 1, 3]), q.maybe(0.35));
            for sd in [-1.0f32, 1.0] {
                let mut same = Pick::new("twinbun", n);
                let p = m.s.at(sd * a, e, 0.016);
                m.bun(&mut same, p, r, s);
                if tails {
                    let out = vec3(sd, 0.1, -0.4);
                    let l = same.from(0.30, 0.80);
                    m.tail(&mut same, p, out, l, 0.62, 0.006);
                }
            }
        }
        "tails" => {
            let (a, e) = q.of(&[(PI, 0.95), (PI, 0.70), (PI, 0.20), (2.2, 0.75), (-2.2, 0.75), (2.0, -0.1)]);
            let p = m.s.at(a, e, 0.016);
            let out = p - m.s.c;
            m.tie(q, p + out.normalize() * 0.008, out, 0.020);
            let (l, f, w) = (q.from(0.15, 0.80), q.from(0.75, 1.35), q.of(&[0.0, 0.0, 0.010, 0.022]));
            m.tail(q, p, out, l, f, w);
        }
        "twintails" => {
            let (a, e, l, f, w) = (q.from(1.6, 2.3), q.from(-0.05, 0.85), q.from(0.14, 0.85), q.from(0.6, 1.05), q.of(&[0.0, 0.0, 0.012, 0.022]));
            for sd in [-1.0f32, 1.0] {
                let mut same = Pick::new("twintail", n);
                let p = m.s.at(sd * a, e, 0.014);
                let out = p - m.s.c + Vec3::X * sd * 0.05;
                m.tie(&mut same, p + out.normalize() * 0.008, out, 0.016);
                m.tail(&mut same, p, out, l, f, w);
            }
        }
        "braids" => {
            // down the back, or over a shoulder
            let (r, long) = (q.from(0.016, 0.032), q.from(0.30, 0.90));
            let l = if q.maybe(0.45) {
                let sd = q.of(&[-1.0f32, 1.0]);
                over(&m, sd, long, r)
            } else {
                let p = m.s.at(PI, q.from(-0.35, 0.30), 0.012);
                m.fall(p, vec3(0.0, 0.0, -1.0), 0.012, long, r * 1.4, 0.0, 34)
            };
            let t = q.from(0.5, 0.85);
            m.braid(q, &l, r, t, true);
        }
        "twinbraids" => {
            let (r, long, front, t) = (q.from(0.012, 0.024), q.from(0.22, 0.60), q.maybe(0.6), q.from(0.5, 0.85));
            for sd in [-1.0f32, 1.0] {
                let mut same = Pick::new("twinbraid", n);
                let l = if front { over(&m, sd, long, r) } else { let p = m.s.at(sd * 2.45, -0.22, 0.010); m.fall(p, vec3(sd * 0.5, 0.0, -1.0), 0.012, long, r * 1.4, 0.0, 30) };
                m.braid(&mut same, &l, r, t, true);
            }
        }
        "drills" => {
            let pairs = q.of(&[1usize, 1, 2, 3]);
            let (long, r, turns) = (q.from(0.18, 0.48), q.from(0.020, 0.036), q.from(3.5, 6.5));
            for sd in [-1.0f32, 1.0] {
                for k in 0..pairs {
                    let f = k as f32;
                    let p = m.s.at(sd * (1.75 + f * 0.42), 0.25 - f * 0.18, 0.012);
                    m.drill(p, vec3(sd * (1.0 - f * 0.25), 0.2, -0.15 - f * 0.35), long * (1.0 - f * 0.12), r * (1.0 - f * 0.12), turns, sd);
                }
            }
        }
        "crowns" => {
            // a plait round the head like a crown
            let (e, tilt, r) = (q.from(0.55, 0.85), q.from(0.0, 0.35), q.from(0.013, 0.021));
            let l: Vec<Vec3> = (0..=60).map(|k| { let a = k as f32 / 60.0 * TAU; m.s.at(a, e - tilt * (0.5 - 0.5 * a.cos()), 0.020 + r * 0.3) }).collect();
            m.braid(q, &l, r, 1.0, false);
            if q.maybe(0.5) {
                let s = q.of(&[Stuff::Linen, Stuff::Second(Pattern::Plain), Stuff::Gold]);
                for k in 0..7 {
                    let a = (k as f32 / 6.0 - 0.5) * 2.4;
                    let p = m.s.at(a, e - tilt * (0.5 - 0.5 * a.cos()), 0.026 + r);
                    for j in 0..5 {
                        let w = j as f32 / 5.0 * TAU;
                        let o = (p - m.s.c).normalize();
                        let x = o.any_orthonormal_vector();
                        m.ball(s, p + (x * w.cos() + o.cross(x) * w.sin()) * 0.0075, Vec3::splat(0.0052));
                    }
                    m.ball(Stuff::Gold, p, Vec3::splat(0.0048));
                }
            }
        }
        "ahoges" => {
            // the lock that won't lie down
            for k in 0..q.of(&[1usize, 1, 1, 2]) {
                let (sd, tall, curl) = (if k == 0 { 1.0f32 } else { -1.0 }, q.from(0.07, 0.15), q.from(0.6, 2.6));
                let p = m.s.at(0.25 * sd, 1.25, 0.012);
                let l: Vec<Vec3> = (0..14).map(|i| { let t = i as f32 / 13.0; let a = t * curl; p + vec3(sd * a.sin() * 0.35, a.cos() * 0.5 + 0.5, 0.45 * t) * tall * t }).collect();
                m.lock(H, &l, &|_| Vec3::Z, 0.022, 0.010, false);
            }
        }
        _ => {
            // long locks framing the face, tied or loose
            let (long, w, bound) = (q.from(0.16, 0.42), q.from(0.024, 0.040), q.maybe(0.4));
            for sd in [-1.0f32, 1.0] {
                for k in 0..3 {
                    let f = k as f32;
                    let p = m.s.at(sd * (1.02 + f * 0.13), 0.42 - f * 0.05, 0.010);
                    let l = m.fall(p, vec3(sd, 0.0, 0.35), 0.010, long * (1.0 - f * 0.10), 0.010, 0.2 * f, 16);
                    m.lock(H, &l, &move |_| vec3(sd * 0.75, 0.0, 0.66), w * (1.0 - f * 0.16), 0.014, false);
                    if bound && k == 0 {
                        let mut same = Pick::new("sidelock", n);
                        m.tie(&mut same, l[10], Vec3::NEG_Y, w * 0.42);
                    }
                }
            }
        }
    }
    Some(g)
}

/// A line from behind an ear over the shoulder and down the front.
fn over(m: &Make, sd: f32, long: f32, r: f32) -> Vec<Vec3> {
    let p = m.s.at(sd * 2.25, -0.25, 0.010);
    let d = m.d;
    let y1 = d.neck.y - 0.055;
    let a = sd * 0.95;
    let on = |y: f32, a: f32, more: f32| { let (o, mid) = d.out(y, a); vec3(mid.x + a.sin() * (o + more), y, mid.y + a.cos() * (o + more)) };
    let top = vec3(sd * (d.shoulder.x * 0.72), d.neck.y + 0.004 + r, d.neck.z - 0.012);
    let mut l: Vec<Vec3> = Vec::new();
    for k in 0..12 {
        let t = k as f32 / 12.0;
        let c = m.s.off(p.lerp(top, 0.5) + vec3(sd * 0.022, -0.01, -0.012), r);
        l.push(p * (1.0 - t) * (1.0 - t) + c * 2.0 * t * (1.0 - t) + top * t * t);
    }
    let first = on(y1 - 0.05, a, r + 0.026);
    for k in 0..8 {
        let t = k as f32 / 8.0;
        let c = vec3(top.x, top.y + 0.004, first.z);
        l.push(top * (1.0 - t) * (1.0 - t) + c * 2.0 * t * (1.0 - t) + first * t * t);
    }
    let n = (long / 0.025) as usize;
    for k in 0..n {
        let y = first.y - k as f32 * 0.025;
        let a = sd * mix(0.95, 0.62, smooth(0.0, 0.25, k as f32 * 0.025));
        // (it hangs from the fullest part of the chest, and doesn't follow her in below)
        let mut q = on(y, a, r + 0.026);
        for up in 0..8 {
            q.z = q.z.max(on(y + up as f32 * 0.025, a, r + 0.026).z.min(q.z + 0.05));
        }
        l.push(q);
    }
    l
}

/// Tight curls all over a round shape (`above`: only where hair grows).
fn tight(m: &mut Make, q: &mut Pick, c: Vec3, r: Vec3, count: usize, above: Option<()>) {
    let head = m.d.bones.head;
    let line = |a: f32| hairline(a.min(TAU - a));
    // the shape itself, lumpy
    m.g.sheet(H, 18, 40, true, &|i, k| {
        let a = -(k as f32) / 40.0 * TAU;
        let low = if above.is_some() { line(a.rem_euclid(TAU)) + 0.10 } else { -PI * 0.5 };
        let e = mix(PI * 0.5, low, i as f32 / 17.0);
        let bump = 0.95 + 0.03 * (a * 9.0 + e * 7.0).sin() * (e * 11.0 + a * 3.0).cos();
        let w = vec3(a.sin() * e.cos(), e.sin(), a.cos() * e.cos());
        let p = c + w * r * bump * if above.is_some() { mix(1.0, 0.86, smooth(0.8, 1.0, i as f32 / 17.0)) } else { 1.0 };
        Corner { p, uv: vec2(a / TAU * 0.6, 0.05 + (e + 1.6) * 0.06), bend: vec![(head, 1.0)] }
    });
    for k in 0..count {
        let f = (k as f32 + 0.5) / count as f32;
        let e = (1.0 - 2.0 * f).asin();
        let a = (k as f32 * 2.399_963).rem_euclid(TAU);
        if above.is_some() && e < line(a) + 0.10 {
            continue;
        }
        let w = vec3(a.sin() * e.cos(), e.sin(), a.cos() * e.cos());
        let p = c + w * r * 0.95;
        let x = w.any_orthonormal_vector();
        let y = w.cross(x);
        let s = q.from(0.0095, 0.0150);
        let t0 = q.unit() * TAU;
        let l: Vec<Vec3> = (0..11).map(|i| { let t = i as f32 / 10.0; let a = t0 + t * TAU * 1.35; p + (x * a.cos() + y * a.sin()) * s * mix(1.0, 0.35, t) + w * s * (0.2 + t * 0.9) }).collect();
        m.cord(H, &l, &move |t| s * 0.40 * mix(1.0, 0.55, t), 5);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hair_has_names() {
        assert_eq!(numbered("buns12"), Some(("buns", 12)));
        assert_eq!(numbered("twinbuns3"), Some(("twinbuns", 3)));
        assert!(numbered("swords3").is_none() && numbered("buns").is_none());
        // the hairline: high on the forehead, low at the nape, no jumps
        let mut last = hairline(0.0);
        for k in 1..=100 {
            let h = hairline(k as f32 / 100.0 * PI);
            assert!(h <= last + 0.03 && last - h < 0.06, "{k}: {last} {h}");
            last = h;
        }
        assert!(last < -0.5);
    }
}
