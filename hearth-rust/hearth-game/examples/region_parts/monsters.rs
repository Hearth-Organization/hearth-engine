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
}

#[derive(Default)]
pub struct Horde {
    all: Vec<Beast>,
    kinds: Vec<Kind>,
    places: Vec<[Vec<Mat4>; 2]>,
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
            h.kinds.push(Kind { draws, clips: [near.moves.clips[0].clone(), near.moves.clips[1].clone()], stride: near.stride, pace: near.pace.clamp(0.25, 4.5), tall: near.tall, round: near.round, name: n.0.clone() });
            h.places.push(Default::default());
        }
        for (k, p) in want.into_iter().enumerate() {
            let Some(kind) = names.iter().position(|n| *n == p.key()) else { continue };
            h.all.push(Beast { kind, home: p.at.truncate(), range: p.range, at: p.at, yaw: p.yaw, to: None, wait: rnd(k, 41) * 9.0, speed: 0.0, step: rnd(k, 42), breath: rnd(k, 43), // (the smallest a little bigger than life: a spider you'd run from)
                size: p.grown.unwrap_or_else(|| (0.88 + 0.26 * rnd(k, 44)) * (0.80 / h.kinds[kind].tall.max(h.kinds[kind].round * 1.3)).clamp(1.0, 2.3)), floor: p.floor, turns: 0 });
        }
        Ok(h)
    }

    pub fn count(&self) -> (usize, usize) {
        (self.all.len(), self.kinds.len())
    }

    /// Everyone moves on by `dt`: those who wander pick a spot, walk to it, and stand a while.
    pub fn step(&mut self, dt: f32, player: Option<Vec3>, eye: Vec3, ground: &dyn Fn(Vec3) -> f32) {
        for (k, b) in self.all.iter_mut().enumerate() {
            let kind = &self.kinds[b.kind];
            let off = b.at.truncate().distance(eye.truncate());
            let mut want = 0.0;
            if b.range > 0.0 {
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
            let place = Mat4::from_translation(b.at) * Mat4::from_rotation_z(b.yaw + FRAC_PI_2) * Mat4::from_scale(Vec3::splat(b.size));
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
        self.all.iter().map(|b| (b, (b.at - at).truncate())).filter(|(b, d)| d.length() < 3.0 + self.kinds[b.kind].round && d.normalize_or_zero().dot(ahead) > 0.6).min_by(|a, b| a.1.length().total_cmp(&b.1.length())).map(|(b, _)| self.kinds[b.kind].name.as_str())
    }
}
