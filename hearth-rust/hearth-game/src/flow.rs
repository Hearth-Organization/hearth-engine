//! Real water: it pours over a cliff's edge, breaks up as it falls, strikes rock, lands in a pool and fills it; the
//! pool sloshes, rises when more comes in than runs out, spills down its stream and sinks again (Iron Horizon's rules
//! for water, its `Sim/Ground` and `Sim/Ponds`: nothing is made or lost, water stands level, runs downhill and slows
//! over rough ground). [`Pool`] is the standing and running water, [`Fall`] the falling water. Metres, seconds, Z up.

use glam::{Vec2, Vec3};

use hearth_render::{MeshData, Particle, Vertex};

const G: f32 = 9.81;

fn dice(n: u32) -> f32 {
    let mut h = n.wrapping_mul(0x9e37_79b9) ^ 0x5bd1_e995;
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    (h ^ (h >> 15)) as f32 / u32::MAX as f32
}

/// Smooth noise along a line and with time, 0 to 1.
fn waver(x: f32, t: f32, id: u32) -> f32 {
    let (i, j) = (x.floor(), t.floor());
    let s = |f: f32| f * f * (3.0 - 2.0 * f);
    let (u, v) = (s(x - i), s(t - j));
    let at = |a: f32, b: f32| dice((a as i32 as u32).wrapping_mul(7919) ^ (b as i32 as u32).wrapping_mul(104_729) ^ id.wrapping_mul(1_299_709));
    let row = |b: f32| at(i, b) + (at(i + 1.0, b) - at(i, b)) * u;
    row(j) + (row(j + 1.0) - row(j)) * v
}

/// Water standing and running over a square of ground: a depth in every cell, and how fast it's running to each
/// neighbour (it keeps moving once it moves, so it makes waves and sloshes).
pub struct Pool {
    pub n: usize,
    /// How wide a cell is.
    pub cell: f32,
    /// The square's corner.
    pub corner: Vec2,
    pub bed: Vec<f32>,
    pub depth: Vec<f32>,
    /// Out of each cell to its east, west, north and south neighbours (cubic metres a second).
    runs: Vec<[f32; 4]>,
    /// White water, fading.
    pub foam: Vec<f32>,
    /// Water outside the square standing at this height (a lake, the sea): the edges ease to it. None: water runs off
    /// the edges and is gone.
    pub beyond: Option<f32>,
    /// Cubic metres that have run off the edges.
    pub gone: f64,
}

impl Pool {
    /// A square `size` metres across around `middle`, over the ground `bed` gives, filled to `level`.
    pub fn new(middle: Vec2, size: f32, n: usize, bed: impl Fn(f32, f32) -> f32, level: f32) -> Pool {
        let cell = size / n as f32;
        let corner = middle - Vec2::splat(size / 2.0);
        let bed: Vec<f32> = (0..n * n).map(|k| bed(corner.x + (k % n) as f32 * cell + cell / 2.0, corner.y + (k / n) as f32 * cell + cell / 2.0)).collect();
        let depth = bed.iter().map(|b| (level - b).max(0.0)).collect();
        Pool { n, cell, corner, bed, depth, runs: vec![[0.0; 4]; n * n], foam: vec![0.0; n * n], beyond: None, gone: 0.0 }
    }

    fn at(&self, p: Vec2) -> Option<usize> {
        let q = (p - self.corner) / self.cell;
        (q.x >= 0.0 && q.y >= 0.0 && (q.x as usize) < self.n && (q.y as usize) < self.n).then(|| q.y as usize * self.n + q.x as usize)
    }

    /// The water's surface here (None where it's dry or outside).
    pub fn surface(&self, p: Vec2) -> Option<f32> {
        self.at(p).filter(|k| self.depth[*k] > 0.02).map(|k| self.bed[k] + self.depth[k])
    }

    /// Cubic metres of water in it.
    pub fn volume(&self) -> f64 {
        self.depth.iter().map(|d| f64::from(*d)).sum::<f64>() * f64::from(self.cell * self.cell)
    }

    /// The level it stands at: the middle one of its wet cells' surfaces deeper than a foot.
    pub fn level(&self) -> Option<f32> {
        let mut s: Vec<f32> = (0..self.n * self.n).filter(|k| self.depth[*k] > 0.3).map(|k| self.bed[k] + self.depth[k]).collect();
        s.sort_by(f32::total_cmp);
        s.get(s.len() / 2).copied()
    }

    /// Cubic metres of water dropped in; false (and nothing added) outside the square.
    pub fn pour(&mut self, p: Vec2, volume: f32, white: f32) -> bool {
        let Some(k) = self.at(p) else { return false };
        self.depth[k] += volume / (self.cell * self.cell);
        self.foam[k] = (self.foam[k] + white).min(1.5);
        true
    }

    /// Rain on all of it: metres deep.
    pub fn rain(&mut self, metres: f32) {
        self.depth.iter_mut().for_each(|d| *d += metres);
    }

    pub fn step(&mut self, dt: f32) {
        // (small enough that a wave crosses less than half a cell a step)
        let deep = self.depth.iter().fold(0.1f32, |a, b| a.max(*b)).min(12.0);
        let steps = (dt * (G * deep).sqrt() / (self.cell * 0.4)).ceil().max(1.0) as usize;
        for _ in 0..steps {
            self.small_step(dt / steps as f32);
        }
        // white water rides the current and spreads out as it fades
        let (n, fade, spread) = (self.n, (-dt * 0.30).exp(), (dt * 7.0 / (self.cell * self.cell)).min(0.2));
        let old = self.foam.clone();
        for k in 0..n * n {
            let (x, y) = (k % n, k / n);
            let r = self.runs[k];
            let w = self.depth[k].max(0.05) * self.cell;
            let (vx, vy) = (((r[0] - r[1]) / w).clamp(-4.0, 4.0), ((r[2] - r[3]) / w).clamp(-4.0, 4.0));
            let from = |a: f32, m: usize| a.clamp(0.0, m as f32 - 1.001);
            let (fx, fy) = (from(x as f32 - vx * dt / self.cell, n), from(y as f32 - vy * dt / self.cell, n));
            let (i, j) = (fx as usize, fy as usize);
            let (a, b) = (fx - i as f32, fy - j as f32);
            let ride = (old[j * n + i] * (1.0 - a) + old[j * n + i + 1] * a) * (1.0 - b) + (old[(j + 1) * n + i] * (1.0 - a) + old[(j + 1) * n + i + 1] * a) * b;
            let round = old[y * n + (x + 1).min(n - 1)] + old[y * n + x.saturating_sub(1)] + old[(y + 1).min(n - 1) * n + x] + old[y.saturating_sub(1) * n + x];
            self.foam[k] = if self.depth[k] > 0.02 { (ride + (round - 4.0 * old[k]) * spread).max(0.0) * fade } else { 0.0 };
        }
    }

    fn small_step(&mut self, dt: f32) {
        let (n, cell) = (self.n, self.cell);
        let area = cell * cell;
        let next = |k: usize, d: usize| -> Option<usize> {
            let (x, y) = (k % n, k / n);
            match d {
                0 => (x + 1 < n).then_some(k + 1),
                1 => (x > 0).then(|| k - 1),
                2 => (y + 1 < n).then_some(k + n),
                _ => (y > 0).then(|| k - n),
            }
        };
        for k in 0..n * n {
            let w = self.depth[k];
            if w <= 1e-5 {
                self.runs[k] = [0.0; 4];
                continue;
            }
            let top = self.bed[k] + w;
            let mut out = 0.0;
            for d in 0..4 {
                let other = match (next(k, d), self.beyond) {
                    (Some(j), _) => self.bed[j] + self.depth[j],
                    (None, Some(level)) => level.max(self.bed[k]),
                    // off the edge: on down at the slope the ground here has
                    (None, None) => next(k, d ^ 1).map_or(top, |j| top - ((self.bed[j] - self.bed[k]).max(0.0) + w * 0.5)),
                };
                // rough ground holds shallow water back much more than deep (Manning's formula)
                let v = self.runs[k][d] / (w * cell);
                let hold = G * 0.035 * 0.035 * v / w.max(0.03).powf(4.0 / 3.0);
                let open = w.min((top - other).max(0.0) + w * 0.5) * cell;
                let f = ((self.runs[k][d] + dt * G * open * (top - other) / cell) / (1.0 + dt * (hold + 0.10))).max(0.0);
                self.runs[k][d] = f;
                out += f;
            }
            // never more than there is
            let most = w * area / dt;
            if out > most {
                self.runs[k].iter_mut().for_each(|f| *f *= most / out);
            }
        }
        let mut change = vec![0.0f32; n * n];
        for k in 0..n * n {
            for d in 0..4 {
                let v = self.runs[k][d] * dt / area;
                if v > 0.0 {
                    change[k] -= v;
                    match next(k, d) {
                        Some(j) => change[j] += v,
                        None => self.gone += f64::from(v * area),
                    }
                }
            }
        }
        for k in 0..n * n {
            self.depth[k] = (self.depth[k] + change[k]).max(0.0);
        }
        if let Some(level) = self.beyond {
            // the wide water past the edge takes the waves in and gives back what level it stands at
            let band = (n / 10).max(2);
            for k in 0..n * n {
                let (x, y) = (k % n, k / n);
                let e = x.min(y).min(n - 1 - x).min(n - 1 - y);
                if e < band {
                    let want = (level - self.bed[k]).max(0.0);
                    let t = (1.0 - e as f32 / band as f32) * (dt * 4.0).min(1.0);
                    let add = (want - self.depth[k]) * t;
                    self.depth[k] += add;
                    self.gone -= f64::from(add * area);
                    self.runs[k].iter_mut().for_each(|f| *f *= 1.0 - t);
                }
            }
        }
    }

    /// Its waves and white water as pictures for `Water::normal_map` and `foam_map` (north at the top as those are
    /// read: the first row is the lowest y).
    pub fn pictures(&self) -> (Vec<u8>, Vec<u8>) {
        let n = self.n;
        let level = self.level().unwrap_or(0.0);
        let top = |x: usize, y: usize| { let k = y * n + x; if self.depth[k] > 0.05 { self.bed[k] + self.depth[k] } else { level } };
        let mut normal = Vec::with_capacity(n * n * 4);
        let mut foam = Vec::with_capacity(n * n * 4);
        for y in 0..n {
            for x in 0..n {
                let dx = (top((x + 1).min(n - 1), y) - top(x.saturating_sub(1), y)) / (2.0 * self.cell);
                let dy = (top(x, (y + 1).min(n - 1)) - top(x, y.saturating_sub(1))) / (2.0 * self.cell);
                let v = Vec3::new(-dx.clamp(-0.6, 0.6), -dy.clamp(-0.6, 0.6), 1.0).normalize();
                normal.extend([v.x, v.y, v.z].map(|c| ((c * 0.5 + 0.5) * 255.0 + 0.5) as u8));
                normal.push(255);
                let f = (self.foam[y * n + x].clamp(0.0, 1.0) * 255.0) as u8;
                // (see-through where it's dry, a cell's margin round the water: the ground's own shape makes the shore)
                let near = |a: isize, b: isize| { let (i, j) = (x as isize + a, y as isize + b); i >= 0 && j >= 0 && i < n as isize && j < n as isize && self.depth[j as usize * n + i as usize] > 0.03 };
                let edge = x.min(y).min(n - 1 - x).min(n - 1 - y) < 2;
                let wet = self.beyond.is_some() || (!edge && (near(0, 0) || near(1, 0) || near(-1, 0) || near(0, 1) || near(0, -1)));
                foam.extend([f, f, f, if wet { 255 } else { 0 }]);
            }
        }
        (normal, foam)
    }
}

/// One parcel of falling water.
#[derive(Clone, Copy, Debug)]
struct Drop {
    at: Vec3,
    v: Vec3,
    /// Cubic metres it carries (splashes carry none: their water is counted where it landed).
    water: f32,
    age: f32,
    life: f32,
    /// 0 pouring water, 1 thrown-up spray, 2 mist.
    kind: u8,
    id: u32,
    /// How lit it is drawn: strands and gaps run down the fall with the water that made them.
    shade: f32,
    /// How far back in the fall it is (0 at the front, 1 against the rock).
    back: f32,
    /// How broken up and white (0 clear, 1 all air).
    white: f32,
}

/// Water pouring over a cliff's edge.
pub struct Fall {
    pub lip: Vec3,
    /// Out from the cliff, level.
    pub out: Vec3,
    /// Half its width at the lip.
    pub half: f32,
    /// Cubic metres a second going over.
    pub rate: f32,
    /// How many parcels a second that's split into.
    pub parcels: f32,
    pub wind: Vec3,
    /// Water below at this height all round (a lake, the sea), where there's no [`Pool`] square.
    pub below: Option<f32>,
    drops: Vec<Drop>,
    owed: f32,
    made: u32,
    time: f32,
    /// Cubic metres let go over the lip, and landed.
    pub poured: f64,
    pub landed: f64,
}

impl Fall {
    pub fn new(lip: Vec3, out: Vec3, half: f32, rate: f32) -> Fall {
        Fall { lip, out: Vec3::new(out.x, out.y, 0.0).normalize_or(Vec3::X), half, rate, parcels: 2600.0, wind: Vec3::ZERO, below: None, drops: Vec::new(), owed: 0.0, made: 0, time: 0.0, poured: 0.0, landed: 0.0 }
    }

    /// Cubic metres in the air.
    pub fn falling(&self) -> f64 {
        self.drops.iter().map(|d| f64::from(d.water)).sum()
    }

    pub fn count(&self) -> usize {
        self.drops.len()
    }

    /// Runs on `dt` seconds: more water over the lip, everything in the air falling, striking `rock` (the ground's
    /// height at x, y) and landing in the pool.
    pub fn step(&mut self, dt: f32, rock: &dyn Fn(f32, f32) -> f32, mut pool: Option<&mut Pool>) {
        self.time += dt;
        let side = Vec3::Z.cross(self.out);
        // a river pours faster and thicker the more of it there is (a broad weir's depth goes as its flow to the 2/3)
        let thick = (self.rate / (1.7 * self.half * 2.0)).max(0.0).powf(2.0 / 3.0);
        let speed = 1.2 + (G * thick).sqrt();
        self.owed += self.parcels * dt * if self.rate > 0.0 { 1.0 } else { 0.0 };
        let water = self.rate / self.parcels;
        while self.owed >= 1.0 {
            self.owed -= 1.0;
            self.made += 1;
            let n = self.made;
            let h = |k: u32| dice(n.wrapping_mul(31).wrapping_add(k));
            let when = h(2) * dt;
            let back = h(3);
            // where the lip is lower more goes over: the water gathers into strands, thick and thin, that wander
            // slowly along the lip; a tenth of it runs thinly between them
            let strands = (5.0 + self.half * 0.35).min(14.0).floor();
            // (a thick strand takes more of it: the better of two draws)
            let pick = |k: u32| (h(k) * strands).floor().min(strands - 1.0);
            let bulk = |i: f32| 0.35 + 0.65 * dice(i as u32 * 17 + 5);
            let (i, j) = (pick(5), pick(6));
            let i = if bulk(i) * h(7) > bulk(j) * h(8) { i } else { j };
            let middle = ((i + 0.5) / strands * 2.0 - 1.0) * 0.90 + (waver(i * 3.7 + 11.0, self.time * 0.13, 3) - 0.5) * 0.30;
            // (three draws' mean: most of a strand's water runs down its middle)
            let off = (h(9) + h(10) + h(11)) / 1.5 - 1.0;
            let loose = h(12) < 0.10;
            let wide = (0.40 + bulk(i)) * 0.95 / strands;
            // (and each leans its own way a little: they part, cross and join on the way down)
            let lean = (waver(i * 7.7 + 2.0, self.time * 0.22, 6) - 0.5) * 3.4 + middle * 0.7;
            let u = if loose { h(1) * 2.0 - 1.0 } else { middle + off * wide };
            // it comes in surges, each strand's its own: they race down as brighter heads with thinner water between
            let surge = waver(i * 5.3 + 3.0, self.time * 1.5, 4) * 0.6 + waver(i * 9.1, self.time * 4.1, 5) * 0.4;
            let lane = bulk(i);
            // lit as a round column is: bright on the side toward the light, shaded on the other
            let form = if loose { 0.16 } else { 0.36 + 0.26 * lane - off * 0.60 + (surge - 0.5) * 0.85 };
            let v = self.out * speed * (0.80 + 0.45 * lane + 0.30 * (1.0 - back)) + self.out * ((surge - 0.5) * 1.2) + side * (lean + off * 0.45 + (h(4) - 0.5) * 0.5) - Vec3::Z * 0.3;
            let at = self.lip + side * (u * self.half) + Vec3::Z * (thick * (0.5 - back)) + v * when;
            self.poured += f64::from(water);
            self.drops.push(Drop { at, v, water, age: when, life: 60.0, kind: 0, id: n, shade: form.clamp(0.0, 1.0), back, white: 0.0 });
        }
        let mut thrown: Vec<Drop> = Vec::new();
        let below = self.below;
        let (wind, lip_z) = (self.wind, self.lip.z);
        let mut landed = 0.0f64;
        let busy = self.drops.len();
        self.drops.retain_mut(|d| {
            d.age += dt;
            if d.age > d.life {
                return false;
            }
            if d.kind == 2 {
                // mist: hangs, drifts with the wind and the air the fall drags down and out
                d.v += (wind + Vec3::Z * 0.7 - d.v) * (dt * 0.7).min(1.0);
                d.at += d.v * dt;
                return true;
            }
            // solid water drops nearly free; as it breaks up, the air holds the pieces to a slower and slower fall
            let fallen = (lip_z - d.at.z).max(0.0);
            if d.kind == 0 {
                d.white = d.white.max((fallen / (22.0 + 34.0 * dice(d.id ^ 77))).min(1.0));
            }
            let most = if d.kind == 1 { 11.0 } else { 46.0 - 17.0 * d.white - 7.0 * dice(d.id ^ 5) };
            let past = d.v - wind * 0.5;
            d.v += (-Vec3::Z * G - past * (past.length() * G / (most * most))) * dt;
            // the air tears a fine spray off broken water on its way down
            if d.kind == 0 && d.white > 0.6 && dice(d.id.wrapping_mul(61).wrapping_add((d.age * 40.0) as u32)) < 0.0016 {
                thrown.push(Drop { v: d.v * 0.25 + wind, water: 0.0, age: 0.0, life: 4.0 + 4.0 * dice(d.id ^ 906), kind: 2, id: d.id ^ 0x3c3c, ..*d });
            }
            // each piece swirls a little in the air it drags with it
            if d.kind == 0 && d.white > 0.2 {
                let a = d.age * 2.1 + d.id as f32;
                d.v += Vec3::new(a.sin(), (a * 1.3).cos(), 0.0) * (d.white * 2.2 * dt);
            }
            d.at += d.v * dt;
            let p = Vec2::new(d.at.x, d.at.y);
            let wet = pool.as_ref().and_then(|q| q.surface(p)).or(below.filter(|b| rock(p.x, p.y) < *b));
            if let Some(top) = wet.filter(|t| d.at.z <= *t) {
                if d.water > 0.0 {
                    landed += f64::from(d.water);
                    if let Some(q) = pool.as_mut() {
                        q.pour(p, d.water, 0.10);
                    }
                    // what it throws back up
                    if busy < 60_000 {
                        let hit = d.v.length();
                        for k in 0..2u32 {
                            let h = |i: u32| dice(d.id.wrapping_mul(97).wrapping_add(k * 13 + i));
                            if h(9) > 0.55 {
                                continue;
                            }
                            let a = h(1) * std::f32::consts::TAU;
                            let r = hit * (0.05 + 0.16 * h(2));
                            thrown.push(Drop { at: Vec3::new(p.x, p.y, top + 0.1), v: Vec3::new(a.cos() * r, a.sin() * r, hit * (0.10 + 0.24 * h(3) * h(3))), water: 0.0, age: 0.0, life: 3.0, kind: 1, id: d.id ^ (k + 1).wrapping_mul(0x51ed), shade: 1.0, back: 0.0, white: 1.0 });
                        }
                        if dice(d.id ^ 901) < 0.075 {
                            let a = dice(d.id ^ 902) * std::f32::consts::TAU;
                            thrown.push(Drop { at: Vec3::new(p.x, p.y, top + 1.0), v: Vec3::new(a.cos(), a.sin(), 0.0) * (hit * (0.08 + 0.42 * dice(d.id ^ 904))) + Vec3::Z * (hit * (0.05 + 0.40 * dice(d.id ^ 905).powi(2))), water: 0.0, age: 0.0, life: 5.0 + 9.0 * dice(d.id ^ 903), kind: 2, id: d.id ^ 0x77aa, shade: 1.0, back: 0.0, white: 1.0 });
                        }
                    }
                }
                return false;
            }
            let g = rock(p.x, p.y);
            if d.at.z < g {
                // struck rock: it's knocked off along the face, slower, white, and runs on down
                let e = 0.6;
                let up = Vec3::new(rock(p.x - e, p.y) - rock(p.x + e, p.y), rock(p.x, p.y - e) - rock(p.x, p.y + e), 2.0 * e).normalize();
                let into = d.v.dot(up);
                if into < 0.0 {
                    let along = d.v - up * into;
                    let h = |i: u32| dice(d.id.wrapping_mul(53).wrapping_add((d.age * 60.0) as u32 * 7 + i)) - 0.5;
                    d.v = along * 0.90 - up * (into * (0.10 + 0.22 * dice(d.id ^ 31))) + Vec3::new(h(1), h(2), 0.0) * (-into * 0.25);
                }
                // out of the rock the way its face looks, never lifted straight up a cliff
                let deep = g - d.at.z;
                d.at += up * (deep * up.z + 0.05).min(3.0);
                d.white = (d.white + 0.35).min(1.0);
                if d.kind == 1 {
                    return false;
                }
            }
            // gone over dry land out of the pool's square, or stopped for good
            if d.age > 45.0 {
                landed += f64::from(d.water);
                return false;
            }
            true
        });
        self.landed += landed;
        self.drops.extend(thrown);
        if let Some(q) = pool {
            q.step(dt);
        }
    }

    /// The falling water and its spray as cards turned to face `eye`, for `Renderer::flow_material`. `size`: how wide
    /// a parcel is drawn (metres).
    pub fn mesh(&self, eye: Vec3, size: f32) -> MeshData {
        let mut m = MeshData::default();
        for d in self.drops.iter().filter(|d| d.kind != 2) {
            let speed = d.v.length().max(0.5);
            let run = d.v / speed;
            let to = (eye - d.at).normalize_or(Vec3::Z);
            let side = run.cross(to).normalize_or(Vec3::X);
            let grow = 0.75 + 0.5 * dice(d.id ^ 3);
            let (long, wide) = if d.kind == 0 {
                // stretched by its speed; thick strands wide, broken water in smaller pieces
                ((speed * 0.40).clamp(2.2, 15.0) * grow, size * grow * (0.85 - 0.25 * d.white))
            } else {
                let fade = 1.0 - (d.age / 1.8).min(0.85);
                ((speed * 0.06).clamp(0.25, 0.9) * fade * size * 0.8, 0.22 * size * grow * fade)
            };
            let base = m.vertices.len() as u32;
            // (packed: which card and how far along it; how lit and how far across; the look unpacks them)
            let lit = (d.shade * (1.0 - 0.45 * d.back)).clamp(0.0, 0.999);
            let number = (dice(d.id) * 64.0).floor();
            let tone = (lit * 32.0).floor() + (d.white * 7.0).round() * 32.0;
            for (a, b) in [(-1.0f32, -1.0f32), (-1.0, 1.0), (1.0, 1.0), (1.0, -1.0)] {
                let p = d.at + run * (a * long * 0.5) + side * (b * wide * 0.5);
                m.vertices.push(Vertex { pos: p.to_array(), normal: to.to_array(), uv: [number + 0.05 + 0.9 * (a * 0.5 + 0.5), tone + 0.05 + 0.9 * (b * 0.5 + 0.5)] });
            }
            m.indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        }
        m
    }

    /// Its mist as soft puffs, `size` metres across to begin with.
    pub fn mist(&self, size: f32, colour: [f32; 3], strength: f32) -> Vec<Particle> {
        self.drops.iter().filter(|d| d.kind == 2).map(|d| {
            let t = d.age / d.life;
            Particle { position: d.at, size: size * (0.6 + 1.7 * t), color: [colour[0], colour[1], colour[2], strength * (t * 6.0).min(1.0) * (1.0 - t)], rotation: dice(d.id) * 6.0 }
        }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bowl(x: f32, y: f32) -> f32 {
        // a bowl 3 m deep and 20 m across in flat ground, a notch out of its east side 0.5 m below the rim
        let r = (x * x + y * y).sqrt();
        let b = if r < 10.0 { -3.0 * (1.0 - (r / 10.0).powi(2)) } else { 0.0 };
        if x > 0.0 && y.abs() < 1.5 { b.min(-0.5 - (x - 8.0).max(0.0) * 0.05) } else { b }
    }

    #[test]
    fn no_water_is_made_or_lost() {
        let mut p = Pool::new(Vec2::ZERO, 40.0, 64, bowl, -1.0);
        let mut f = Fall::new(Vec3::new(-14.0, 0.0, 40.0), Vec3::X, 2.0, 6.0);
        let start = p.volume();
        for _ in 0..60 * 12 {
            f.step(1.0 / 60.0, &bowl, Some(&mut p));
        }
        let now = p.volume() + p.gone + f.falling();
        assert!((now - start - f.poured).abs() < f.poured * 0.02, "started {start}, poured {}, now {now}", f.poured);
        assert!(f.landed > f.poured * 0.5, "it reaches the pool");
    }

    #[test]
    fn a_pool_rises_with_more_water_spills_out_of_its_notch_and_sinks_again() {
        let mut p = Pool::new(Vec2::ZERO, 40.0, 64, bowl, -0.55);
        let mut feed = |p: &mut Pool, rate: f32, seconds: usize| {
            for _ in 0..seconds * 30 {
                p.pour(Vec2::new(-5.0, 0.0), rate / 30.0, 0.0);
                p.step(1.0 / 30.0);
            }
            p.level().unwrap()
        };
        let low = feed(&mut p, 0.4, 60);
        let high = feed(&mut p, 4.0, 60);
        let again = feed(&mut p, 0.4, 150);
        assert!(high > low + 0.15, "rose from {low} to {high}");
        assert!(again < high - 0.12, "sank from {high} to {again}");
        assert!(p.gone > 100.0, "it ran out down the notch");
    }

    #[test]
    fn still_water_stays_still() {
        let mut p = Pool::new(Vec2::ZERO, 40.0, 48, |x, y| bowl(x, y).min(-0.8), -0.6);
        p.beyond = Some(-0.6);
        for _ in 0..200 {
            p.step(1.0 / 30.0);
        }
        assert!(p.depth.iter().zip(&p.bed).all(|(d, b)| (d + b + 0.6).abs() < 1e-3));
    }

    #[test]
    fn a_tall_fall_doesnt_go_faster_and_faster_forever() {
        let mut f = Fall::new(Vec3::new(0.0, 0.0, 300.0), Vec3::X, 5.0, 10.0);
        f.below = Some(0.0);
        for _ in 0..60 * 14 {
            f.step(1.0 / 60.0, &|_, _| -50.0, None);
        }
        assert!(f.drops.iter().all(|d| d.v.length() < 50.0));
        assert!(f.landed > 0.0 && f.count() < 60_000);
        assert!(!f.mesh(Vec3::new(200.0, 0.0, 50.0), 1.5).indices.is_empty());
    }
}
