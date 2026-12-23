//! The people of a town: sellers behind their stalls, buyers in front of them, and others out walking. A few looks
//! (PEOPLE=people.json, characters from the creator), each worn by several people who move on their own.

use glam::Vec3;
use hearth_game::creator::{Character, Hero};
use hearth_render::{Object, Renderer, SkinnedObject};

/// Past this they aren't drawn (metres), and past the nearer one they're moved every third frame.
const SEEN: f32 = 120.0;
const NEAR: f32 = 40.0;

struct Walk {
    /// Round and round these points.
    round: Vec<Vec3>,
    along: f32,
    pace: f32,
}

struct Person {
    who: Hero,
    at: Vec3,
    yaw: f32,
    walk: Option<Walk>,
    speed: f32,
    waited: f32,
}

#[derive(Default)]
pub struct People {
    all: Vec<Person>,
    frame: usize,
}

fn along(round: &[Vec3], d: f32) -> Vec3 {
    let n = round.len();
    let whole: f32 = (0..n).map(|i| round[i].distance(round[(i + 1) % n])).sum();
    let mut left = d.rem_euclid(whole.max(0.01));
    for i in 0..n {
        let (a, b) = (round[i], round[(i + 1) % n]);
        let len = a.distance(b);
        if left <= len {
            return a.lerp(b, left / len.max(1e-3));
        }
        left -= len;
    }
    round[0]
}

fn turn_to(now: f32, want: f32, k: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    now + ((want - now + PI).rem_euclid(TAU) - PI) * k
}

impl People {
    /// `stand`: where someone stands and which way they face (radians, 0 along +x). `rounds`: walks, and how many
    /// people are on each.
    pub fn gather(r: &mut Renderer, file: &str, stand: &[(Vec3, f32)], rounds: &[(Vec<Vec3>, usize)]) -> Result<People, String> {
        let looks: Vec<Character> = serde_json::from_str(&std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?).map_err(|e| format!("{file}: {e}"))?;
        let made: Vec<_> = std::thread::scope(|s| {
            let jobs: Vec<_> = looks.iter().map(|c| s.spawn(move || Hero::dressed(c, false))).collect();
            jobs.into_iter().map(|j| j.join().map_err(|_| "a person couldn't be made".to_string())?).collect()
        });
        let mut first = Vec::new();
        for (c, m) in looks.iter().zip(made) {
            match m.and_then(|m| Hero::from_model(r, m, c)) {
                Ok(h) => first.push(h),
                Err(e) => eprintln!("{} stayed home: {e}", c.name),
            }
        }
        if first.is_empty() {
            return Err("nobody to put in the town".into());
        }
        let rnd = |k: usize| ((k as f32 * 0.618_034 + 0.13).fract(), (k as f32 * 0.754_877 + 0.41).fract());
        let mut p = People::default();
        // (a look isn't worn by two neighbours)
        let mut next = 0;
        let mut dress = |k: usize| {
            next = (next + 3) % first.len() + usize::from(first.len() % 3 == 0 && k % (first.len() / 3).max(1) == 0);
            first[next % first.len()].twin(rnd(k).0)
        };
        for (k, (at, yaw)) in stand.iter().enumerate() {
            p.all.push(Person { who: dress(k)?, at: *at, yaw: yaw + (rnd(k).1 - 0.5) * 0.5, walk: None, speed: 0.0, waited: 0.0 });
        }
        for (round, n) in rounds {
            for i in 0..*n {
                let k = p.all.len();
                let whole: f32 = (0..round.len()).map(|i| round[i].distance(round[(i + 1) % round.len()])).sum();
                let d = whole * (i as f32 + rnd(k).0 * 0.6) / *n as f32;
                let (a, b) = (along(round, d), along(round, d + 0.5));
                let who = dress(k)?;
                let pace = who.speeds().0 * (0.86 + rnd(k).1 * 0.26);
                p.all.push(Person { who, at: a, yaw: (b.y - a.y).atan2(b.x - a.x), walk: Some(Walk { round: round.clone(), along: d, pace }), speed: pace, waited: 0.0 });
            }
        }
        eprintln!("{} people in {} looks", p.all.len(), first.len());
        Ok(p)
    }

    /// Everyone moves on by `dt`; walkers stop for whoever's in their way (`player` too) and stand on `ground`.
    pub fn step(&mut self, dt: f32, player: Option<Vec3>, eye: Vec3, ground: &dyn Fn(Vec3) -> f32) {
        self.frame += 1;
        let places: Vec<Vec3> = self.all.iter().map(|p| p.at).collect();
        for (k, p) in self.all.iter_mut().enumerate() {
            let Some(w) = p.walk.as_mut() else { continue };
            let ahead = Vec3::new(p.yaw.cos(), p.yaw.sin(), 0.0);
            let blocks = |q: Vec3, room: f32| {
                let d = (q - p.at).truncate().extend(0.0);
                d.length() < room && d.normalize_or_zero().dot(ahead) > 0.62
            };
            let held = player.is_some_and(|q| blocks(q, 1.3)) || places.iter().enumerate().any(|(i, q)| i != k && blocks(*q, 0.95));
            // (two who've stopped for each other: after a moment they squeeze by)
            p.waited = if held { p.waited + dt } else { (p.waited - dt).max(0.0) };
            let want = if held && p.waited < 2.5 { 0.0 } else { w.pace };
            p.speed += (want - p.speed) * (1.0 - (-dt * 6.0).exp());
            w.along += p.speed * dt;
            let (a, b) = (along(&w.round, w.along), along(&w.round, w.along + 0.7));
            p.yaw = turn_to(p.yaw, (b.y - a.y).atan2(b.x - a.x), 1.0 - (-dt * 5.0).exp());
            p.at.x += (a.x - p.at.x) * (1.0 - (-dt * 8.0).exp());
            p.at.y += (a.y - p.at.y) * (1.0 - (-dt * 8.0).exp());
            p.at.z = ground(p.at);
        }
        let frame = self.frame;
        let each = self.all.len().div_ceil(std::thread::available_parallelism().map(|n| n.get().min(8)).unwrap_or(4)).max(1);
        std::thread::scope(|s| {
            for (g, group) in self.all.chunks_mut(each).enumerate() {
                s.spawn(move || {
                    for (i, p) in group.iter_mut().enumerate() {
                        let off = p.at.distance(eye);
                        let often = if off > NEAR { 3 } else { 1 };
                        if off < SEEN && (frame + g * 31 + i) % often == 0 {
                            p.who.step(dt * often as f32, p.speed, 0.0);
                        }
                    }
                });
            }
        });
    }

    /// Everyone near enough and in front of the eye.
    pub fn draw(&self, eye: Vec3, target: Vec3, skinned: &mut Vec<SkinnedObject>, still: &mut Vec<Object>) {
        let ahead = (target - eye).truncate().normalize_or_zero();
        for p in &self.all {
            let d = (p.at - eye).truncate();
            if d.length() > SEEN || d.length() > 6.0 && d.normalize().dot(ahead) < 0.58 {
                continue;
            }
            let (a, b) = p.who.parts_from(p.at, p.yaw, d.length());
            skinned.extend(a);
            still.extend(b);
        }
    }

    /// Someone moving by `go` from `at` is turned aside by whoever stands there.
    pub fn round(&self, at: Vec3, mut go: Vec3) -> Vec3 {
        for p in &self.all {
            let d = (at - p.at).truncate().extend(0.0);
            let off = d.length();
            if off < 0.62 && off > 1e-3 && (p.at.z - at.z).abs() < 1.5 {
                let n = d / off;
                let into = go.dot(n);
                if into < 0.0 {
                    go -= n * into;
                }
                go += n * (0.62 - off) * 4.0;
            }
        }
        go
    }
}
