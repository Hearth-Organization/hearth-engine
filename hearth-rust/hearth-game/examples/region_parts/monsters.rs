//! The monsters of a region: those living in the lairs (standing about their fires, on watch, wandering their yards) and
//! those out in the wild (herds and packs roaming a stretch of country). Everyone is kept track of all the time and
//! drawn as a crowd, simpler the further off.

use super::people::{rnd, turn_to};
use glam::{Mat4, Vec2, Vec3};
use hearth_game::bestiary::{self, Form};
use hearth_render::crowd::{BakedClip, CrowdOf, Crowds, crowd_place};
use hearth_render::{CrowdDraw, Material, MaterialKind, Renderer};
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, TAU};

/// The fine ones reach this far (metres, for one 6 feet tall), and the last of them this far.
const FINE: f32 = 26.0;
const FAR: f32 = 380.0;

/// One to place: which form (its name), where, looking which way, and how far from there it wanders (0: it stays).
pub struct Place {
    pub form: String,
    pub at: Vec3,
    pub yaw: f32,
    pub range: f32,
    /// On something's floor: its height kept.
    pub floor: bool,
    /// Only its wings (a person wears them).
    pub wings: Option<u32>,
    pub grown: Option<f32>,
}

impl Place {
    pub fn new(form: &str, at: Vec3, yaw: f32) -> Place {
        Place { form: form.to_string(), at, yaw, range: 0.0, floor: false, wings: None, grown: None }
    }
    fn key(&self) -> (String, Option<u32>) {
        (self.form.clone(), self.wings)
    }
}

/// The game's list of forms.
pub fn forms(file: &std::path::Path) -> Result<Vec<Form>, String> {
    let list: List = serde_json::from_str(&std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?).map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(list.forms)
}

/// Takes those with a person's shape out of the list, to be made as people; their wings, where they have them, stay.
pub fn people_among(forms: &[Form], all: &mut Vec<Place>) -> Vec<(Place, Form, bestiary::Like)> {
    let mut out = Vec::new();
    for p in std::mem::take(all) {
        let Some((f, like)) = forms.iter().find(|f| f.name == p.form).and_then(|f| Some((f.clone(), bestiary::person(f)?))) else {
            all.push(p);
            continue;
        };
        if like.wings.is_some() {
            all.push(Place { wings: like.wings, grown: Some(1.0), range: 0.0, ..Place { form: p.form.clone(), ..p } });
        }
        out.push((p, f, like));
    }
    out
}

struct Kind {
    draws: [CrowdOf; 2],
    clips: [BakedClip; 2],
    stride: f32,
    pace: f32,
    tall: f32,
    round: f32,
    /// Keeps off the ground, turning wide.
    name: String,
    stage: u32,
    size_ft: f32,
}

struct Beast {
    kind: usize,
    home: Vec2,
    range: f32,
    at: Vec3,
    yaw: f32,
    to: Option<Vec2>,
    wait: f32,
    speed: f32,
    step: f32,
    breath: f32,
    size: f32,
    floor: bool,
    turns: u64,
    health: f32,
    whole: f32,
    /// Fighting the player; how far into a blow of its own (seconds; below 0: catching its breath).
    angry: bool,
    blow: f32,
    /// Since it was last hit (seconds), being knocked back (metres a second), and since it fell.
    hurt: f32,
    push: Vec2,
    fallen: Option<f32>,
}

/// What a monster's blow does and where it came from.
pub struct Bite {
    pub harm: f32,
    pub from: Vec3,
}

/// One the player struck: where, how hard, and whether it fell.
pub struct Struck {
    pub at: Vec3,
    pub harm: f32,
    pub fell: bool,
}

/// How long its blow takes to come (its warning), when it lands, and when it's over (seconds).
const WIND: f32 = 0.50;
const LAND: f32 = 0.62;
const OVER: f32 = 1.05;
/// It lies this long, sinks away, and another is there after a while (seconds).
const LIES: f32 = 5.0;
const BACK: f32 = 90.0;

#[derive(Default)]
pub struct Horde {
    all: Vec<Beast>,
    kinds: Vec<Kind>,
    places: Vec<[Vec<Mat4>; 2]>,
    /// Whether they fight (only when somebody plays), and the blows that reached the player since last asked.
    pub fights: bool,
    pub bites: Vec<Bite>,
}

#[derive(serde::Deserialize)]
struct List {
    forms: Vec<Form>,
}

impl Horde {
    /// `art`: the folder of those made from their pictures (`<id>.glb`, `<id>-far.glb`); the rest are made here.
    pub fn gather(r: &mut Renderer, forms: &[Form], art: Option<&std::path::Path>, want: Vec<Place>) -> Result<Horde, String> {
        let mut names: Vec<(String, Option<u32>)> = want.iter().map(Place::key).collect();
        names.sort_unstable();
        names.dedup();
        let by: HashMap<&str, &Form> = forms.iter().map(|f| (f.name.as_str(), f)).collect();
        for n in names.iter().filter(|n| !by.contains_key(n.0.as_str())) {
            eprintln!("no monster called {}", n.0);
        }
        names.retain(|n| by.contains_key(n.0.as_str()));
        // each form made twice, near and far, as many at once as there are threads
        let next = std::sync::atomic::AtomicUsize::new(0);
        let made: Vec<std::sync::Mutex<Option<(bestiary::Monster, bestiary::Monster)>>> = names.iter().map(|_| Default::default()).collect();
        std::thread::scope(|s| {
            for _ in 0..std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4) {
                s.spawn(|| {
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(n) = names.get(i) else { break };
                        let f = by[n.0.as_str()];
                        let drawn = art.filter(|d| n.1.is_none() && d.join(format!("{}.glb", f.id)).exists()).and_then(|d| bestiary::art::load(&d.join(format!("{}.glb", f.id)), &d.join(format!("{}-far.glb", f.id)), f.size_ft).map_err(|e| eprintln!("{}: {e}", f.name)).ok());
                        *made[i].lock().unwrap() = Some(match n.1 {
                            _ if drawn.is_some() => drawn.unwrap(),
                            Some(w) => (bestiary::wings(by[n.0.as_str()], w, 60), bestiary::wings(by[n.0.as_str()], w, 24)),
                            None => (bestiary::make(by[n.0.as_str()], 84), bestiary::make(by[n.0.as_str()], 26)),
                        });
                    }
                });
            }
        });
        let mut h = Horde::default();
        for (n, m) in names.iter().zip(made) {
            let (near, far) = m.into_inner().unwrap().ok_or("a monster wasn't made")?;
            let moves = CrowdDraw::Baked(r.add_baked_animation(&near.moves)?);
            let mut draw = |m: &bestiary::Monster, far: bool| -> Result<CrowdOf, String> {
                let skin = r.add_texture(&m.skin, m.side, m.side)?;
                let glow = if m.glow.is_empty() { None } else { Some(r.add_texture(&m.glow, m.side, m.side)?) };
                let material = Material { color: [1.0; 4], texture: Some(skin), emissive: if glow.is_some() { [0.9; 3] } else { [0.0; 3] }, emissive_map: glow, kind: MaterialKind::Toon, roughness: 0.85, double_sided: true, shade: Some([0.62, 0.58, 0.74]), ..Default::default() };
                Ok(CrowdOf { mesh: r.add_mesh(&m.mesh)?, material, first: 0, count: 0, moves, far })
            };
            let draws = [draw(&near, false)?, draw(&far, true)?];
            h.kinds.push(Kind { draws, clips: [near.moves.clips[0].clone(), near.moves.clips[1].clone()], stride: near.stride, pace: near.pace.clamp(0.25, 4.5), tall: near.tall, round: near.round, name: n.0.clone(), stage: by[n.0.as_str()].stage, size_ft: by[n.0.as_str()].size_ft });
            h.places.push(Default::default());
        }
        for (k, p) in want.into_iter().enumerate() {
            let Some(kind) = names.iter().position(|n| *n == p.key()) else { continue };
            h.all.push(Beast { kind, home: p.at.truncate(), range: p.range, at: p.at, yaw: p.yaw, to: None, wait: rnd(k, 41) * 9.0, speed: 0.0, step: rnd(k, 42), breath: rnd(k, 43), // (the smallest a little bigger than life: a spider you'd run from)
                size: p.grown.unwrap_or_else(|| (0.88 + 0.26 * rnd(k, 44)) * (0.80 / h.kinds[kind].tall.max(h.kinds[kind].round * 1.3)).clamp(1.0, 2.3)), floor: p.floor, turns: 0, health: 1.0, whole: 1.0, angry: false, blow: 0.0, hurt: 9.0, push: Vec2::ZERO, fallen: None });
        }
        for b in &mut h.all {
            let k = &h.kinds[b.kind];
            b.whole = (16.0 + k.stage as f32 * 13.0 + k.size_ft * 2.0) * b.size.max(0.8);
            b.health = b.whole;
        }
        Ok(h)
    }

    pub fn count(&self) -> (usize, usize) {
        (self.all.len(), self.kinds.len())
    }

    /// Everyone moves on by `dt`: those who wander pick a spot, walk to it, and stand a while.
    pub fn step(&mut self, dt: f32, player: Option<Vec3>, eye: Vec3, ground: &dyn Fn(Vec3) -> f32) {
        let mut roused: Vec<Vec3> = Vec::new();
        let crowding: Vec<(Vec2, f32)> = if self.fights { self.all.iter().map(|b| if b.angry && b.fallen.is_none() { (b.at.truncate(), self.kinds[b.kind].round * b.size) } else { (Vec2::splat(1e9), 0.0) }).collect() } else { Vec::new() };
        // two go for the player at a time (one of them already at it, first), the rest wait their turn round about
        let mut turn: Vec<(f32, usize)> = player.filter(|_| self.fights).map(|p| self.all.iter().enumerate().filter(|(_, b)| b.angry && b.fallen.is_none()).map(|(k, b)| (b.at.truncate().distance(p.truncate()) - self.kinds[b.kind].round * b.size - if b.blow > 0.0 { 6.0 } else { 0.0 }, k)).collect()).unwrap_or_default();
        turn.sort_by(|a, b| a.0.total_cmp(&b.0));
        turn.truncate(2);
        for (k, b) in self.all.iter_mut().enumerate() {
            let kind = &self.kinds[b.kind];
            let off = b.at.truncate().distance(eye.truncate());
            let mut want = 0.0;
            b.hurt += dt;
            if let Some(t) = &mut b.fallen {
                *t += dt;
                if *t > BACK {
                    (b.fallen, b.health, b.angry, b.blow, b.at) = (None, b.whole, false, 0.0, b.home.extend(b.at.z));
                }
                b.at += (b.push * dt).extend(0.0);
                b.push *= (-dt * 5.0).exp();
                continue;
            }
            b.at += (b.push * dt).extend(0.0);
            b.push *= (-dt * 6.0).exp();
            let near = player.filter(|p| self.fights && p.truncate().distance(b.at.truncate()) < 70.0);
            if let Some(p) = near {
                let way = (p - b.at).truncate();
                let d = way.length();
                let ahead = Vec2::new(b.yaw.cos(), b.yaw.sin()).dot(way) > d * 0.2;
                // (the small and young leave people alone until they're hit)
                if !b.angry && kind.stage > 2 && d < if ahead { 13.0 } else { 6.0 } + kind.round && (p.z - b.at.z).abs() < 6.0 {
                    b.angry = true;
                    b.blow = -0.6 - rnd(k, 47);
                    roused.push(b.at);
                }
            }
            if b.angry && (near.is_none() || b.at.truncate().distance(b.home) > b.range + 60.0) {
                // given up: home, and well again
                b.angry = false;
                b.health = b.whole;
                b.to = Some(b.home);
            }
            if let Some(p) = near.filter(|_| b.angry) {
                let mut way = (p - b.at).truncate();
                let mine = turn.iter().any(|t| t.1 == k);
                let wide = kind.round * b.size;
                // (waiting: a place on a ring round the player, slowly going round it)
                let mut stroll = false;
                if !mine {
                    let side = if k % 2 == 0 { 1.0 } else { -1.0 };
                    let out = (-way).normalize_or(Vec2::X);
                    // (never between the camera and the player: round to the nearer side of it)
                    let seen = (eye - p).truncate().normalize_or(-out);
                    let off = seen.angle_to(out);
                    let hides = off.abs() < 1.15;
                    let by = if hides { off.signum() * 1.1 } else if (off + side * 0.45).abs() < 1.15 { 0.0 } else { side * 0.45 };
                    if hides {
                        b.wait = b.wait.max(0.3);
                    }
                    let to = p.truncate() + Vec2::from_angle(by).rotate(out) * (3.4 + wide + (k % 3) as f32 * 0.8);
                    let go = to - b.at.truncate();
                    if way.length() > wide + 7.0 || b.wait > 0.0 {
                        way = if b.wait > 0.0 && way.length() < wide + 9.0 { go } else { way };
                        stroll = b.wait > 0.0 && way == go;
                    }
                    b.wait -= dt;
                    if b.wait < -1.6 - 1.5 * rnd(k, 51 + b.turns) {
                        b.wait = 1.0 + 1.2 * rnd(k, 52 + b.turns);
                        b.turns += 1;
                    }
                }
                let reach = 0.9 + kind.round * b.size * 0.8;
                if b.hurt > 0.25 {
                    b.yaw = turn_to(b.yaw, way.y.atan2(way.x), 1.0 - (-dt * if b.blow > WIND { 1.0 } else { 7.0f32 }).exp());
                }
                let was = b.blow;
                if was < 0.0 {
                    b.blow = (was + dt).min(0.0);
                } else if was > 0.0 || mine && way.length() < reach + 0.35 {
                    b.blow += dt;
                    if was < LAND && b.blow >= LAND && way.length() < reach + 1.0 && (p.z - b.at.z).abs() < 2.0 + kind.tall {
                        self.bites.push(Bite { harm: 4.0 + kind.stage as f32 * 1.2, from: b.at });
                    }
                    if b.blow > OVER {
                        b.blow = -(0.5 + 1.1 * rnd(k, 48 + b.turns));
                        b.turns += 1;
                    }
                }
                if stroll {
                    want = if way.length() > 0.5 { (kind.pace * 1.5).clamp(1.2, 4.2) } else { 0.0 };
                } else if way.length() > if mine { reach } else { wide + 6.5 } && b.blow <= 0.0 && b.hurt > 0.3 {
                    want = (kind.pace * 2.3).clamp(2.6, 6.2);
                }
                // (they come from all sides, not through each other)
                for (_, q) in crowding.iter().enumerate().filter(|(j, _)| *j != k) {
                    let apart = b.at.truncate() - q.0;
                    let least = (kind.round * b.size + q.1) * 0.8;
                    if apart.length_squared() > 1e-4 && apart.length() < least {
                        b.at += (apart.normalize() * (least - apart.length()) * (dt * 4.0).min(1.0)).extend(0.0);
                    }
                }
            } else if b.range > 0.0 || b.to.is_some() {
                match b.to {
                    None => {
                        b.wait -= dt;
                        if b.wait <= 0.0 {
                            b.turns += 1;
                            let (a, d) = (rnd(k, 100 + b.turns * 2) * TAU, rnd(k, 101 + b.turns * 2).sqrt() * b.range);
                            b.to = Some(b.home + Vec2::new(a.cos(), a.sin()) * d);
                            b.wait = 2.5 + rnd(k, 102 + b.turns * 2) * 11.0;
                        }
                    }
                    Some(to) => {
                        let way = to - b.at.truncate();
                        // (nobody walks through the player)
                        let blocked = player.is_some_and(|p| (p - b.at).truncate().length() < kind.round * 0.7 + 0.9 && (p - b.at).truncate().dot(way) > 0.0);
                        if way.length() < 0.4 + kind.round * 0.3 || blocked {
                            b.to = None;
                        } else {
                            want = kind.pace;
                            b.yaw = turn_to(b.yaw, way.y.atan2(way.x), 1.0 - (-dt * 2.2).exp());
                        }
                    }
                }
            }
            b.speed += (want - b.speed) * (1.0 - (-dt * 4.0).exp());
            let go = b.speed * dt * b.size;
            b.at += Vec3::new(b.yaw.cos(), b.yaw.sin(), 0.0) * go;
            b.step = (b.step + go / (kind.stride * b.size).max(0.05)).fract();
            b.breath = (b.breath + dt * hearth_render::crowd::BAKE_FPS / kind.clips[0].frames.max(1) as f32).fract();
            if !b.floor && (off < FAR * 1.5 || b.at.z == 0.0) {
                b.at.z = ground(b.at);
            }
        }
        // one that notices calls the rest of its pack
        for at in roused {
            for b in self.all.iter_mut().filter(|b| b.fallen.is_none() && !b.angry && b.at.distance(at) < 12.0 && self.kinds[b.kind].stage > 2) {
                b.angry = true;
                b.blow = -1.0;
            }
        }
    }

    /// Everything in front of `at` (looking `yaw`) within `reach` is struck, `half` radians either side.
    pub fn strike(&mut self, at: Vec3, yaw: f32, reach: f32, half: f32, harm: f32) -> Vec<Struck> {
        let ahead = Vec2::new(yaw.cos(), yaw.sin());
        let mut out = Vec::new();
        for (k, b) in self.all.iter_mut().enumerate().filter(|(_, b)| b.fallen.is_none()) {
            let kind = &self.kinds[b.kind];
            let way = (b.at - at).truncate();
            let body = kind.round * b.size * 0.6;
            if way.length() > reach + body || (b.at.z - at.z).abs() > 2.2 + kind.tall || way.length() > body + 0.4 && way.angle_to(ahead).abs() > half {
                continue;
            }
            let harm = (harm * (0.85 + 0.3 * rnd(k, 60 + (b.health * 10.0) as u64))).round();
            b.health -= harm;
            (b.hurt, b.angry) = (0.0, true);
            // (the big hardly budge)
            b.push = way.normalize_or(ahead) * 5.5 / (0.7 + kind.round * b.size);
            if b.blow > 0.0 && b.blow < WIND && kind.size_ft < 7.0 {
                b.blow = -0.5;
            }
            let fell = b.health <= 0.0;
            if fell {
                b.fallen = Some(0.0);
                b.push *= 1.6;
            }
            out.push(Struck { at: b.at + Vec3::Z * kind.tall * b.size * 0.6, harm, fell });
        }
        out
    }

    /// The nearest one in front to turn to when striking.
    pub fn nearest(&self, at: Vec3, yaw: f32, within: f32) -> Option<Vec3> {
        let ahead = Vec2::new(yaw.cos(), yaw.sin());
        self.all.iter().filter(|b| b.fallen.is_none()).map(|b| (b, (b.at - at).truncate())).filter(|(b, d)| d.length() < within + self.kinds[b.kind].round * b.size * 0.6 && d.normalize_or_zero().dot(ahead) > -0.2)
            .min_by(|a, b| a.1.length().total_cmp(&b.1.length())).map(|(b, _)| b.at)
    }

    /// Whether a blow is about to land on somebody at `at` (a moment to dodge).
    pub fn landing(&self, at: Vec3) -> bool {
        self.all.iter().any(|b| b.fallen.is_none() && b.blow > LAND - 0.17 && b.blow < LAND && b.at.distance(at) < 2.2 + self.kinds[b.kind].round * b.size)
    }

    /// Those in a fight: over whose head, how much is left (0 to 1), its name, and whether its blow is coming.
    pub fn bars(&self) -> impl Iterator<Item = (Vec3, f32, &str, bool)> {
        self.all.iter().filter(|b| b.fallen.is_none() && (b.angry || b.health < b.whole)).map(|b| {
            let k = &self.kinds[b.kind];
            (b.at + Vec3::Z * (k.tall * b.size + 0.35), (b.health / b.whole).clamp(0.0, 1.0), k.name.as_str(), b.blow > 0.0 && b.blow < LAND)
        })
    }

    /// Adds everyone in view to the crowd.
    pub fn crowd(&mut self, eye: Vec3, target: Vec3, out: &mut Crowds) {
        let ahead = (target - eye).truncate().normalize_or_zero();
        self.places.iter_mut().flatten().for_each(Vec::clear);
        for b in &self.all {
            let kind = &self.kinds[b.kind];
            let big = (kind.tall.max(kind.round) * b.size / 1.8).max(0.45);
            let d = (b.at - eye).truncate();
            let off = d.length();
            if off > FAR * big || off > 8.0 + kind.round * 2.0 && d.dot(ahead) < off * 0.40 {
                continue;
            }
            let (clip, through) = if b.speed > 0.12 { (&kind.clips[1], b.step) } else { (&kind.clips[0], b.breath) };
            let mut place = Mat4::from_translation(b.at) * Mat4::from_rotation_z(b.yaw + FRAC_PI_2);
            // its own blow: drawn back low, then thrown forward (it faces -y here)
            if b.blow > 0.0 {
                let ease = |a: f32, c: f32| { let t = ((b.blow - a) / (c - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) };
                let (back, out, home) = (ease(0.0, WIND * 0.8), ease(WIND, LAND + 0.03), ease(LAND + 0.10, OVER));
                let far = -0.35 * back * (1.0 - out) + 0.85 * out * (1.0 - home);
                let tip = -0.16 * back * (1.0 - out) + 0.24 * out * (1.0 - home);
                place = place * Mat4::from_translation(Vec3::new(0.0, -far * (0.6 + kind.round * b.size * 0.4), 0.0)) * Mat4::from_rotation_x(tip);
            }
            if b.hurt < 0.28 {
                place = place * Mat4::from_rotation_x(-0.22 * (b.hurt / 0.28 * std::f32::consts::PI).sin() * (1.0 / (0.6 + kind.round * b.size * 0.4)).min(1.0));
            }
            if let Some(t) = b.fallen {
                if t > LIES + 2.0 {
                    continue;
                }
                let k = (t / 0.55).min(1.0);
                let over = k * k * 1.5;
                place = Mat4::from_translation(Vec3::Z * (kind.tall * b.size * 0.16 * over.sin() - (t - LIES).max(0.0) * kind.tall * b.size * 0.6)) * place * Mat4::from_rotation_y(over);
            }
            let place = place * Mat4::from_scale(Vec3::splat(b.size));
            self.places[b.kind][usize::from(off > FINE * big)].push(crowd_place(place, clip, 0.0, through * clip.frames as f32 / hearth_render::crowd::BAKE_FPS));
        }
        for (k, p) in self.kinds.iter().zip(&self.places) {
            for (draw, places) in k.draws.iter().zip(p).filter(|(_, p)| !p.is_empty()) {
                let first = out.places.len() as u32;
                out.places.extend_from_slice(places);
                out.draws.push(CrowdOf { first, count: places.len() as u32, ..*draw });
            }
        }
    }

    /// The monster `at` is facing (`yaw`) from close by.
    pub fn facing(&self, at: Vec3, yaw: f32) -> Option<&str> {
        let ahead = Vec2::new(yaw.cos(), yaw.sin());
        self.all.iter().filter(|b| b.fallen.is_none()).map(|b| (b, (b.at - at).truncate())).filter(|(b, d)| d.length() < 3.0 + self.kinds[b.kind].round && d.normalize_or_zero().dot(ahead) > 0.6).min_by(|a, b| a.1.length().total_cmp(&b.1.length())).map(|(b, _)| self.kinds[b.kind].name.as_str())
    }
}
