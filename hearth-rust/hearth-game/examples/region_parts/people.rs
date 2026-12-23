//! The people of a town. How many there are comes from its homes; most are indoors, and how many are out follows the
//! hour. Those out sell and buy at the market, walk the streets (turning off where streets meet), stand talking in
//! twos and threes, and keep watch at the gates and the castle.
//!
//! Everyone out is kept track of all the time, wherever the player is. The nearest are whole characters with their
//! own swinging hair and clothes; the rest play a recorded walk on the graphics card, simpler the further off.

use glam::{Mat4, Vec2, Vec3};
use hearth_game::creator::{Character, CrowdLook, Hero};
use hearth_render::crowd::crowd_place;
use hearth_render::{CrowdDraw, Instanced, InstancesId, Material, MaterialKind, Object, Renderer, SkinnedObject};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// Whole characters within this (metres), and how many of each look at most.
const WHOLE: f32 = 20.0;
const EACH: usize = 6;
/// The recorded ones' two versions reach this far.
const FINE: f32 = 42.0;
const FAR: f32 = 420.0;

/// People in a home, on average (a medieval city's).
pub const IN_A_HOME: f32 = 5.0;

/// The share of a town that's out of doors at an hour of the day.
pub fn out_of_doors(hour: f32) -> f32 {
    const DAY: [(f32, f32); 10] = [(0.0, 0.01), (5.0, 0.03), (7.0, 0.16), (9.0, 0.24), (12.0, 0.26), (15.0, 0.23), (18.0, 0.17), (20.0, 0.09), (22.0, 0.03), (24.0, 0.01)];
    let h = hour.rem_euclid(24.0);
    let i = DAY.iter().rposition(|d| d.0 <= h).unwrap_or(0).min(DAY.len() - 2);
    let (a, b) = (DAY[i], DAY[i + 1]);
    a.1 + (b.1 - a.1) * (h - a.0) / (b.0 - a.0)
}

/// A street to walk: its line, how wide it is, and where others meet it: (metres along, which, metres along that).
#[derive(Clone, Default)]
pub struct Street {
    pub line: Vec<Vec2>,
    pub wide: f32,
    /// Which town it's in.
    pub town: usize,
    far: Vec<f32>,
    meets: Vec<(f32, usize, f32)>,
}

impl Street {
    pub fn new(line: Vec<Vec2>, wide: f32, town: usize) -> Street {
        let mut far = vec![0.0];
        for w in line.windows(2) {
            far.push(far[far.len() - 1] + w[0].distance(w[1]));
        }
        Street { line, wide, town, far, meets: Vec::new() }
    }
    fn long(&self) -> f32 {
        self.far.last().copied().unwrap_or(0.0)
    }
    /// The place `d` along and the way on from there.
    fn at(&self, d: f32) -> (Vec2, Vec2) {
        let i = self.far.partition_point(|f| *f <= d).clamp(1, self.line.len() - 1);
        let (a, b) = (self.line[i - 1], self.line[i]);
        let long = (self.far[i] - self.far[i - 1]).max(1e-3);
        (a.lerp(b, ((d - self.far[i - 1]) / long).clamp(0.0, 1.0)), (b - a) / long)
    }
}

/// Finds where the streets meet.
pub fn join(streets: &mut [Street]) {
    let mut found: Vec<Vec<(f32, usize, f32)>> = vec![Vec::new(); streets.len()];
    for a in 0..streets.len() {
        for b in 0..streets.len() {
            if a == b || streets[a].town != streets[b].town {
                continue;
            }
            let mut last = f32::MIN;
            let mut d = 0.0;
            while d < streets[a].long() {
                let (p, _) = streets[a].at(d);
                let near = (0..streets[b].line.len()).map(|i| (streets[b].line[i].distance(p), i)).min_by(|x, y| x.0.total_cmp(&y.0));
                if let Some((off, i)) = near.filter(|n| n.0 < 3.5 && d - last > 12.0) {
                    let _ = off;
                    found[a].push((d, b, streets[b].far[i]));
                    last = d;
                }
                d += 2.0;
            }
        }
    }
    for (s, mut m) in streets.iter_mut().zip(found) {
        m.sort_by(|x, y| x.0.total_cmp(&y.0));
        s.meets = m;
    }
}

enum Does {
    Stands,
    /// Round and round these points, this far along.
    Rounds { which: usize, along: f32 },
    /// Along a street, one way (+1, -1), this far from its middle to the right.
    Street { which: usize, along: f32, way: f32, side: f32 },
}

struct Person {
    look: usize,
    does: Does,
    at: Vec3,
    yaw: f32,
    /// Their own easy walk (metres a second) and how fast they're going now.
    pace: f32,
    speed: f32,
    /// How far through the walk's loop, and through a breath (0 to 1).
    step: f32,
    breath: f32,
    /// Their whole character, when they're near enough to have one.
    whole: Option<usize>,
    waited: f32,
    /// On a floor of a building (a castle's terrace, its stairs), not on the ground.
    floor: bool,
}

struct Look {
    crowd: CrowdLook,
    whole: Vec<(Hero, Option<usize>)>,
    /// The two sets of copies (nearer, farther) and what's drawn at each.
    sets: [(InstancesId, Vec<Instanced>); 2],
    places: [Vec<Mat4>; 2],
}

/// Who stands where.
pub struct Stand {
    pub at: Vec3,
    pub yaw: f32,
    /// A guard's post (a guard's look).
    pub guard: bool,
    /// On a building's floor: its height kept as it is.
    pub floor: bool,
}

/// A walk round and round.
pub struct Round {
    pub line: Vec<Vec3>,
    /// How many are on it.
    pub people: usize,
    pub floor: bool,
}

#[derive(Default)]
pub struct People {
    all: Vec<Person>,
    looks: Vec<Look>,
    streets: Vec<Street>,
    rounds: Vec<Vec<Vec3>>,
}

fn along(round: &[Vec3], d: f32) -> Vec3 {
    let n = round.len();
    let mut left = d.rem_euclid(long(round).max(0.01));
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

fn long(round: &[Vec3]) -> f32 {
    (0..round.len()).map(|i| round[i].distance(round[(i + 1) % round.len()])).sum()
}

fn turn_to(now: f32, want: f32, k: f32) -> f32 {
    now + ((want - now + PI).rem_euclid(TAU) - PI) * k
}

fn rnd(k: usize, salt: u64) -> f32 {
    let mut h = (k as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ salt.wrapping_mul(0xD6E8_FEB8_6659_FD93);
    h = (h ^ (h >> 32)).wrapping_mul(0xD6E8_FEB8_6659_FD93);
    ((h ^ (h >> 32)) & 0xFFFFFF) as f32 / 16_777_216.0
}

impl People {
    /// `rounds`: walks, and how many people are on each. `strollers`: how many are out on each town's `streets` (some of them
    /// standing about in twos and threes).
    pub fn gather(r: &mut Renderer, file: &str, stand: &[Stand], rounds: Vec<Round>, mut streets: Vec<Street>, strollers: &[usize]) -> Result<People, String> {
        let looks: Vec<Character> = serde_json::from_str(&std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?).map_err(|e| format!("{file}: {e}"))?;
        let made: Vec<_> = std::thread::scope(|s| {
            let jobs: Vec<_> = looks
                .iter()
                .map(|c| {
                    s.spawn(move || {
                        let file = Hero::dressed(c, false)?;
                        let tiny = |n: &str| ["lash", "brow", "eye", "highlight", "mouth", "iris"].iter().any(|w| n.contains(w));
                        let far = hearth_game::figure::figure(&file, 0.07, &tiny).ok_or("nothing to draw from far off")?;
                        Ok::<_, String>((file, far))
                    })
                })
                .collect();
            jobs.into_iter().map(|j| j.join().map_err(|_| "a person couldn't be made".to_string())?).collect()
        });
        let mut p = People::default();
        let mut guards = Vec::new();
        for (c, m) in looks.iter().zip(made) {
            let look = m.and_then(|(m, far)| Hero::from_model(r, m, c).map(|h| (h, far))).and_then(|(h, far)| {
                let crowd = h.for_crowds()?;
                let moves = crowd.moves.iter().map(|f| r.add_baked_animation(f)).collect::<Result<Vec<_>, _>>()?;
                let nowhere = [Mat4::from_translation(Vec3::Z * -5000.0) * Mat4::from_scale(Vec3::splat(1e-3)); 32];
                let near_set = r.add_instances(&nowhere)?;
                let near = crowd
                    .parts
                    .iter()
                    .filter(|q| !q.small)
                    .map(|q| Instanced { mesh: q.simpler.first().copied().unwrap_or(q.mesh), material: q.material, set: near_set, max_distance: 0.0, min_distance: 0.0, crowd: Some(CrowdDraw::Baked(moves[q.moves])) })
                    .collect();
                // from further off: one light figure in the same colours
                let far_set = r.add_instances(&nowhere)?;
                let far_moves = r.add_baked_animation(&far.moves(&crowd.skins, &crowd.moves)?)?;
                let material = Material { texture: Some(r.add_texture(&far.picture.rgba, far.picture.width, far.picture.height)?), kind: MaterialKind::Toon, roughness: 0.9, double_sided: true, ink: false, shade: Some([0.72, 0.66, 0.76]), ..Material::default() };
                let material = Material { color: [1.0; 4], ..material };
                let figure = Instanced { mesh: r.add_mesh(&far.mesh)?, material, set: far_set, max_distance: 0.0, min_distance: 0.0, crowd: Some(CrowdDraw::Baked(far_moves)) };
                let sets = [(near_set, near), (far_set, vec![figure])];
                if p.looks.is_empty() {
                    eprintln!("a person from far off: {} triangles", far.mesh.indices.len() / 3);
                }
                let whole = (0..EACH).map(|k| h.twin(k as f32 / EACH as f32).map(|t| (t, None))).collect::<Result<Vec<_>, _>>()?;
                Ok(Look { crowd, whole, sets, places: Default::default() })
            });
            match look {
                Ok(l) => {
                    if c.name.to_ascii_lowercase().contains("guard") {
                        guards.push(p.looks.len());
                    }
                    p.looks.push(l);
                }
                Err(e) => eprintln!("{} stayed home: {e}", c.name),
            }
        }
        let folk: Vec<usize> = (0..p.looks.len()).filter(|k| !guards.contains(k)).collect();
        if folk.is_empty() {
            return Err("nobody to put in the town".into());
        }
        if guards.is_empty() {
            guards = folk.clone();
        }
        join(&mut streets);
        // (a look isn't worn by two neighbours: each takes one of the others after the last)
        let mut last = 0usize;
        let mut add = |all: &mut Vec<Person>, at: Vec3, yaw: f32, does: Does, guard: bool, floor: bool| {
            let k = all.len();
            let from = if guard { &guards } else { &folk };
            last += 1 + (rnd(k, 1) * (from.len().saturating_sub(1)) as f32) as usize;
            let look = from[last % from.len()];
            let pace = p.looks[look].crowd.walk * (0.84 + rnd(k, 2) * 0.32);
            let speed = if matches!(does, Does::Stands) { 0.0 } else { pace };
            all.push(Person { look, does, at, yaw, pace, speed, step: rnd(k, 3), breath: rnd(k, 4), whole: None, waited: 0.0, floor });
        };
        let mut all = Vec::new();
        for (k, s) in stand.iter().enumerate() {
            add(&mut all, s.at, s.yaw + if s.guard { 0.0 } else { (rnd(k, 5) - 0.5) * 0.5 }, Does::Stands, s.guard, s.floor);
        }
        for (which, r) in rounds.iter().enumerate() {
            let (round, n) = (&r.line, r.people);
            for i in 0..n {
                let d = long(round) * (i as f32 + rnd(all.len(), 6) * 0.6) / n as f32;
                let (a, b) = (along(round, d), along(round, d + 0.5));
                add(&mut all, a, (b.y - a.y).atan2(b.x - a.x), Does::Rounds { which, along: d }, false, r.floor);
            }
        }
        // the streets: by their length, wider ones busier
        for (town, &strollers) in strollers.iter().enumerate() {
        let room: Vec<f32> = streets.iter().map(|s| if s.town == town { s.long() * s.wide.min(10.0) } else { 0.0 }).collect();
        let whole: f32 = room.iter().sum();
        let mut n = 0;
        while n < strollers && whole > 1.0 {
            let k = all.len() + n * 7;
            let mut pick = rnd(k, 7) * whole;
            let which = room.iter().position(|l| { pick -= l; *l > 0.0 && pick <= 0.0 }).unwrap_or_else(|| room.iter().position(|l| *l > 0.0).unwrap_or(0));
            let s = &streets[which];
            let d = rnd(k, 8) * s.long();
            let (at, on) = s.at(d);
            let right = Vec2::new(on.y, -on.x);
            let room = (s.wide / 2.0 - 0.7).max(0.4);
            if rnd(k, 9) < 0.3 {
                // two to four stopped to talk, by the side of the street
                let many = 2 + (rnd(k, 10) * 2.6) as usize;
                let c = at + right * (room - 0.35) * if rnd(k, 11) < 0.5 { 1.0 } else { -1.0 };
                let from = rnd(k, 12) * TAU;
                for i in 0..many {
                    let a = from + i as f32 / many as f32 * TAU;
                    let q = c + Vec2::new(a.cos(), a.sin()) * (0.42 + 0.09 * many as f32);
                    add(&mut all, q.extend(0.0), a + PI, Does::Stands, false, false);
                }
                n += many;
            } else {
                let way = if rnd(k, 11) < 0.5 { 1.0 } else { -1.0 };
                let side = room * (0.18 + 0.8 * rnd(k, 13));
                let q = at + right * way * side;
                add(&mut all, q.extend(0.0), (on.y * way).atan2(on.x * way), Does::Street { which, along: d, way, side }, false, false);
                n += 1;
            }
        }
        }
        p.all = all;
        p.streets = streets;
        p.rounds = rounds.into_iter().map(|r| r.line).collect();
        Ok(p)
    }

    /// How many are out.
    pub fn count(&self) -> usize {
        self.all.len()
    }

    /// Everyone moves on by `dt`, wherever they are; those near the eye look out for each other and for the `player`,
    /// and stand on `ground`.
    pub fn step(&mut self, dt: f32, player: Option<Vec3>, eye: Vec3, ground: &dyn Fn(Vec3) -> f32) {
        let close: Vec<(usize, Vec3)> = self.all.iter().enumerate().filter(|(_, p)| p.at.truncate().distance(eye.truncate()) < FINE).map(|(k, p)| (k, p.at)).collect();
        for (k, p) in self.all.iter_mut().enumerate() {
            let off = p.at.truncate().distance(eye.truncate());
            if !matches!(p.does, Does::Stands) {
                let ahead = Vec2::new(p.yaw.cos(), p.yaw.sin());
                let blocks = |q: Vec3, room: f32| {
                    let d = (q - p.at).truncate();
                    d.length() < room && d.normalize_or_zero().dot(ahead) > 0.62
                };
                let held = off < FINE && (player.is_some_and(|q| blocks(q, 1.3)) || close.iter().any(|(i, q)| *i != k && blocks(*q, 0.95)));
                // (two who've stopped for each other: after a moment they squeeze by)
                p.waited = if held { p.waited + dt } else { (p.waited - dt).max(0.0) };
                let want = if held && p.waited < 2.0 { 0.0 } else { p.pace };
                p.speed += (want - p.speed) * (1.0 - (-dt * 6.0).exp());
            }
            let go = p.speed * dt;
            let (to, face) = match &mut p.does {
                Does::Stands => (None, p.yaw),
                Does::Rounds { which, along: d } => {
                    *d += go;
                    let r = &self.rounds[*which];
                    let (a, b) = (along(r, *d), along(r, *d + 0.7));
                    (Some(a.truncate()), (b.y - a.y).atan2(b.x - a.x))
                }
                Does::Street { which, along: d, way, side } => {
                    let s = &self.streets[*which];
                    let was = *d;
                    *d += go * *way;
                    // where another street meets this one, some turn off
                    let (lo, hi) = (was.min(*d), was.max(*d));
                    let i = s.meets.partition_point(|m| m.0 <= lo);
                    if let Some(m) = s.meets.get(i).filter(|m| m.0 <= hi) {
                        let roll = rnd(k, 100 + (m.0 * 7.0) as u64 + (was * 3.0) as u64);
                        if roll < 0.45 {
                            (*which, *d) = (m.1, m.2);
                            *way = if roll < 0.225 { 1.0 } else { -1.0 };
                        }
                    }
                    let s = &self.streets[*which];
                    if *d < 0.5 || *d > s.long() - 0.5 {
                        *way = if *d < 0.5 { 1.0 } else { -1.0 };
                        *d = d.clamp(0.5, (s.long() - 0.5).max(0.5));
                    }
                    let (at, on) = s.at(*d);
                    *side = side.min((s.wide / 2.0 - 0.7).max(0.4));
                    (Some(at + Vec2::new(on.y, -on.x) * *way * *side), (on.y * *way).atan2(on.x * *way))
                }
            };
            if let Some(to) = to {
                let ease = 1.0 - (-dt * 3.5).exp();
                let was = p.at.truncate();
                // (turning a corner: walked over to the new line, not jumped)
                let mut step = (to - was) * ease;
                let most = (p.speed * 1.35 * dt).max(go);
                if step.length() > most {
                    step = step.normalize() * most;
                }
                let now = was + step;
                p.at = now.extend(p.at.z);
                let way = if step.length() > dt * 0.3 { step.y.atan2(step.x) } else { face };
                p.yaw = turn_to(p.yaw, way, 1.0 - (-dt * 5.0).exp());
            }
            p.step = (p.step + go / self.looks[p.look].crowd.length.max(0.1)).fract();
            p.breath = (p.breath + dt * 1.5 / TAU).fract();
            if p.floor {
                if let Does::Rounds { which, along: d } = &p.does {
                    p.at.z = along(&self.rounds[*which], *d).z;
                }
            } else if off < FAR + 20.0 || p.at.z == 0.0 {
                p.at.z = ground(p.at);
            }
        }
        // the nearest get whole characters; whoever's gone gives theirs up
        for (l, look) in self.looks.iter_mut().enumerate() {
            let mut near: Vec<(f32, usize)> = close.iter().filter(|(k, q)| self.all[*k].look == l && q.distance(eye) < WHOLE + 3.0).map(|(k, q)| (q.distance(eye) - if self.all[*k].whole.is_some() { 3.0 } else { 0.0 }, *k)).filter(|n| n.0 < WHOLE).collect();
            near.sort_by(|a, b| a.0.total_cmp(&b.0));
            near.truncate(EACH);
            for (_, held) in look.whole.iter_mut() {
                if held.is_some_and(|k| !near.iter().any(|n| n.1 == k)) {
                    self.all[held.take().unwrap()].whole = None;
                }
            }
            for (_, k) in near {
                if self.all[k].whole.is_none() {
                    if let Some(i) = look.whole.iter().position(|w| w.1.is_none()) {
                        look.whole[i].1 = Some(k);
                        look.whole[i].0.take_over(self.all[k].step, self.all[k].speed > 0.2);
                        self.all[k].whole = Some(i);
                    }
                }
            }
        }
        let all = &self.all;
        let mut moving: Vec<(&mut Hero, usize)> = self.looks.iter_mut().flat_map(|l| l.whole.iter_mut().filter_map(|(h, k)| k.map(|k| (h, k)))).collect();
        if !moving.is_empty() {
            let each = moving.len().div_ceil(std::thread::available_parallelism().map(|n| n.get().min(8)).unwrap_or(4)).max(1);
            std::thread::scope(|s| {
                for group in moving.chunks_mut(each) {
                    s.spawn(move || {
                        for (h, k) in group {
                            h.step(dt, all[*k].speed, 0.0);
                        }
                    });
                }
            });
        }
    }

    /// The whole characters in front of the eye.
    pub fn draw(&self, eye: Vec3, target: Vec3, skinned: &mut Vec<SkinnedObject>, still: &mut Vec<Object>) {
        let ahead = (target - eye).truncate().normalize_or_zero();
        for (h, k) in self.looks.iter().flat_map(|l| &l.whole).filter_map(|(h, k)| k.map(|k| (h, k))) {
            let p = &self.all[k];
            let d = (p.at - eye).truncate();
            if d.length() > 6.0 && d.normalize().dot(ahead) < 0.5 {
                continue;
            }
            let (a, b) = h.parts_from(p.at, p.yaw, d.length());
            skinned.extend(a);
            still.extend(b);
        }
    }

    /// Everyone else: their places this frame sent to the card, and what to draw at them.
    pub fn crowd(&mut self, r: &mut Renderer, eye: Vec3, target: Vec3, out: &mut Vec<Instanced>) {
        let ahead = (target - eye).truncate().normalize_or_zero();
        for l in &mut self.looks {
            l.places.iter_mut().for_each(Vec::clear);
        }
        for p in self.all.iter().filter(|p| p.whole.is_none()) {
            let d = (p.at - eye).truncate();
            let off = d.length();
            if off > FAR || off > 8.0 && d.dot(ahead) < off * 0.45 {
                continue;
            }
            let l = &mut self.looks[p.look];
            let clips = &l.crowd.moves[0].clips;
            let (clip, through) = if p.speed > 0.2 { (&clips[1], p.step) } else { (&clips[0], p.breath) };
            let at = Mat4::from_translation(p.at) * Mat4::from_rotation_z(p.yaw + FRAC_PI_2) * l.crowd.upright;
            // (held at the very moment they're at: their place is sent anew each frame anyway)
            l.places[usize::from(off > FINE)].push(crowd_place(at, clip, 0.0, through * clip.frames as f32 / hearth_render::crowd::BAKE_FPS));
        }
        let nowhere = Mat4::from_translation(Vec3::Z * -5000.0) * Mat4::from_scale(Vec3::splat(1e-3));
        for l in &mut self.looks {
            for ((set, draws), places) in l.sets.iter().zip(&mut l.places) {
                if places.is_empty() {
                    continue;
                }
                // (always a whole number of thirty-twos, so the card's buffer is seldom made again)
                places.resize(places.len().next_multiple_of(32), nowhere);
                if r.update_instances(*set, places).is_ok() {
                    out.extend(draws.iter().copied());
                }
            }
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
