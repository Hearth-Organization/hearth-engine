//! The people of a town. How many there are comes from its homes; most are indoors, and how many are out follows the
//! hour. Those out sell and buy at the market, walk the streets (turning off where streets meet), stand talking in
//! twos and threes, and keep watch at the gates and the castle.
//!
//! Everyone out is kept track of all the time, wherever the player is. The nearest are whole characters with their
//! own swinging hair and clothes; the rest play a recorded walk on the graphics card, simpler the further off.

use glam::{Mat4, Vec2, Vec3};
use hearth_game::creator::{is_face, Character, CrowdLook, Faces, Hero};
use hearth_game::folk::{Dice, Land, Someone};
use hearth_render::crowd::{crowd_place, of_person};
use hearth_render::{CrowdDraw, Instanced, InstancesId, Material, MaterialKind, Object, Renderer, SkinnedObject};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// Whole characters within this (metres), and how many of each look at most.
const WHOLE: f32 = 17.0;
const EACH: usize = 24;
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
    /// Who they are, and what they've put on: which kind of body, which outfit and which hair (looks).
    who: Someone,
    kind: usize,
    outfit: usize,
    hair: usize,
    does: Does,
    at: Vec3,
    yaw: f32,
    /// Their own easy walk (metres a second) and how fast they're going now.
    pace: f32,
    speed: f32,
    /// How far through the walk's loop, and through a breath (0 to 1).
    step: f32,
    breath: f32,
    /// Their whole character (of their kind's), when they're near enough to have one.
    whole: Option<usize>,
    waited: f32,
    /// On a floor of a building (a castle's terrace, its stairs), not on the ground.
    floor: bool,
}

/// One model on the graphics card: an outfit on a body, and a head of hair, each worn by whoever wears it.
struct Look {
    hero: Hero,
    crowd: CrowdLook,
    /// The sets of copies and what's drawn at each: the outfit's (near, far), the hair's (near, far), ears, tail, horns.
    sets: Vec<(InstancesId, Vec<Instanced>)>,
    places: Vec<Vec<Mat4>>,
}
const OUTFIT: usize = 0;
const HAIR: usize = 2;
const EARS: usize = 4;
const TAIL: usize = 5;
const HORNS: usize = 6;

/// What a part of a model is, by its material's name in small letters.
#[derive(Clone, Copy, PartialEq)]
enum Part {
    Outfit,
    Face,
    Hair,
    Ears,
    Tail,
    Horns,
    /// A costume's own animal ears and tails: only beastfolk have those, and their own.
    Costume,
}

fn part(name: &str) -> Part {
    if name.contains("catear_") && !name.contains("accessory") {
        Part::Ears
    } else if name.contains("tail_fur") {
        Part::Tail
    } else if name.contains("horn_dark") {
        Part::Horns
    } else if name.contains("accessory") && ["ear", "tail", "horn", "halo", "wing"].iter().any(|w| name.contains(w)) {
        Part::Costume
    } else if name.contains("hair") {
        Part::Hair
    } else if is_face(name) {
        Part::Face
    } else {
        Part::Outfit
    }
}

/// A person near enough to be whole: their outfit's body, their hair, what else grows on them, moving together, and
/// their own face.
struct Near {
    who: Option<usize>,
    body: Option<Hero>,
    hair: Option<Hero>,
    more: Option<Hero>,
    face: Vec<(String, hearth_render::MeshId)>,
}

struct Kind {
    man: bool,
    faces: Faces,
    /// (look, what it's for).
    outfits: Vec<(usize, Vec<String>)>,
    hairs: Vec<(usize, Vec<String>)>,
    /// The look with ears, a tail and horns.
    more: usize,
    near: Vec<Near>,
}

/// The wardrobe file: for women and for men, a body, the outfits and the hair to go round.
#[derive(serde::Deserialize)]
struct Wardrobe {
    kinds: Vec<Closet>,
}
#[derive(serde::Deserialize)]
struct Closet {
    man: bool,
    base: String,
    #[serde(default)]
    body: String,
    outfits: Vec<Garment>,
    hairs: Vec<Garment>,
}
#[derive(serde::Deserialize)]
struct Garment {
    wear: String,
    /// Who wears it: "guard", "court", "folk", "old", "work" (nobody in particular: anyone).
    #[serde(default)]
    by: Vec<String>,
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
    kinds: Vec<Kind>,
    streets: Vec<Street>,
    rounds: Vec<Vec<Vec3>>,
    /// Those who've come near and are about to be whole: (who, kind, which of its).
    wait: Vec<(usize, usize, usize)>,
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
    pub fn gather(r: &mut Renderer, file: &str, land: &Land, seed: u64, stand: &[Stand], rounds: Vec<Round>, mut streets: Vec<Street>, strollers: &[usize]) -> Result<People, String> {
        let closets: Wardrobe = serde_json::from_str(&std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?).map_err(|e| format!("{file}: {e}"))?;
        // the models: each outfit with one of the hairs (or the other way round), so each is made once
        let mut jobs: Vec<(usize, Character)> = Vec::new();
        for (k, c) in closets.kinds.iter().enumerate() {
            for i in 0..c.outfits.len().max(c.hairs.len()) {
                let extras = if i == 0 { "ears,tail,horns".to_string() } else { String::new() };
                jobs.push((k, Character { name: format!("{k} {i}"), base: c.base.clone(), body: c.body.clone(), hair: c.hairs[i % c.hairs.len()].wear.clone(), outfit: c.outfits[i % c.outfits.len()].wear.clone(), extras, ..Default::default() }));
            }
        }
        let next = std::sync::atomic::AtomicUsize::new(0);
        let made: Vec<std::sync::Mutex<Option<Result<Made, String>>>> = jobs.iter().map(|_| Default::default()).collect();
        std::thread::scope(|s| {
            for _ in 0..std::thread::available_parallelism().map(|n| n.get().min(12)).unwrap_or(4) {
                s.spawn(|| {
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some((_, c)) = jobs.get(i) else { break };
                        *made[i].lock().unwrap() = Some(make(c, i == 0 || jobs[i - 1].0 != jobs[i].0));
                    }
                });
            }
        });
        let mut p = People::default();
        // who's who: everyone out, each by their own number
        let mut all: Vec<Person> = Vec::new();
        let closet_of = |man: bool| closets.kinds.iter().position(|c| c.man == man).unwrap_or(0);
        let mut first = Vec::new();
        let mut n = 0;
        for c in &closets.kinds {
            first.push(n);
            n += c.outfits.len().max(c.hairs.len());
        }
        let mut add = |all: &mut Vec<Person>, at: Vec3, yaw: f32, does: Does, role: &str, floor: bool| {
            let k = all.len();
            let number = seed.wrapping_mul(1_000_003).wrapping_add(k as u64);
            let trade = match role { "guard" => Some("of the watch"), "court" => Some("of the castle"), "sells" => Some("trader"), _ => None };
            let mut who = Someone::new(number, land, trade);
            let mut d = Dice::new(number ^ 0xC107_4E5);
            let kind = closet_of(who.man);
            let choose = |d: &mut Dice, of: &[Garment], want: &str| -> usize {
                let fit: Vec<usize> = (0..of.len()).filter(|i| of[*i].by.iter().any(|b| b == want)).collect();
                let any: Vec<usize> = (0..of.len()).filter(|i| of[*i].by.is_empty() || of[*i].by.iter().any(|b| b == "folk")).collect();
                if !fit.is_empty() { *d.pick(&fit) } else if !any.is_empty() { *d.pick(&any) } else { 0 }
            };
            let outfit = choose(&mut d, &closets.kinds[kind].outfits, match role { "guard" | "court" => role, _ if who.old => "old", _ => "folk" });
            let hair = choose(&mut d, &closets.kinds[kind].hairs, if who.old { "old" } else { "folk" });
            if role == "guard" {
                // the watch in their town's colours
                let mut t = Dice::new(seed);
                let town = Someone::new(t.unit().to_bits() as u64, land, None);
                for s in [hearth_game::creator::slot::CLOTH, hearth_game::creator::slot::SECOND, hearth_game::creator::slot::BOTTOM] {
                    who.colors[s as usize] = town.colors[s as usize];
                }
            }
            all.push(Person { who, kind, outfit: first[kind] + outfit, hair: first[kind] + hair, does, at, yaw, pace: 0.0, speed: 0.0, step: rnd(k, 3), breath: rnd(k, 4), whole: None, waited: 0.0, floor });
        };
        join(&mut streets);
        for (k, s) in stand.iter().enumerate() {
            add(&mut all, s.at, s.yaw + if s.guard { 0.0 } else { (rnd(k, 5) - 0.5) * 0.5 }, Does::Stands, if s.guard { "guard" } else if s.floor { "court" } else { "folk" }, s.floor);
        }
        for (which, r) in rounds.iter().enumerate() {
            let (round, n) = (&r.line, r.people);
            for i in 0..n {
                let d = long(round) * (i as f32 + rnd(all.len(), 6) * 0.6) / n as f32;
                let (a, b) = (along(round, d), along(round, d + 0.5));
                add(&mut all, a, (b.y - a.y).atan2(b.x - a.x), Does::Rounds { which, along: d }, if r.floor { "court" } else { "folk" }, r.floor);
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
                    add(&mut all, q.extend(0.0), a + PI, Does::Stands, "folk", false);
                }
                n += many;
            } else {
                let way = if rnd(k, 11) < 0.5 { 1.0 } else { -1.0 };
                let side = room * (0.18 + 0.8 * rnd(k, 13));
                let q = at + right * way * side;
                add(&mut all, q.extend(0.0), (on.y * way).atan2(on.x * way), Does::Street { which, along: d, way, side }, "folk", false);
                n += 1;
            }
        }
        }
        // everything onto the graphics card, everyone's colours with it
        let colors: Vec<[f32; 3]> = all.iter().flat_map(|q| q.who.colors).collect();
        let mut shared = Default::default();
        let nowhere = [Mat4::from_translation(Vec3::Z * -5000.0) * Mat4::from_scale(Vec3::splat(1e-3)); 32];
        let mut faces: Vec<Option<Faces>> = Vec::new();
        for ((k, c), m) in jobs.iter().zip(made) {
            let m = m.into_inner().unwrap().unwrap_or_else(|| Err("it wasn't made".into())).map_err(|e| format!("{}, {}: {e}", c.outfit, c.hair))?;
            if faces.len() <= *k {
                faces.push(m.faces);
            }
            let hero = Hero::for_wardrobe(r, m.file, &mut shared)?;
            let crowd = hero.for_crowds()?;
            let moves = crowd
                .moves
                .iter()
                .map(|f| {
                    let mut f = f.clone();
                    f.colors = colors.clone();
                    r.add_baked_animation(&f)
                })
                .collect::<Result<Vec<_>, _>>()?;
            let mut sets = Vec::new();
            for of in [Part::Outfit, Part::Outfit, Part::Hair, Part::Hair, Part::Ears, Part::Tail, Part::Horns] {
                let set = r.add_instances(&nowhere)?;
                let far = sets.len() == OUTFIT + 1 || sets.len() == HAIR + 1;
                let draws = if far {
                    // from further off: one light figure, each triangle in one of their colours
                    let f = if of == Part::Hair { &m.far_hair } else { &m.far_body };
                    match f {
                        Some(f) => {
                            let mut bend = f.moves(&crowd.skins, &crowd.moves)?;
                            bend.colors = colors.clone();
                            let bend = r.add_baked_animation(&bend)?;
                            let dye = Some(hearth_render::Dye { how: hearth_render::DyeHow::Figure, from: [1.0; 3], to: hearth_render::DyeTo::Person(0) });
                            let material = Material { color: [1.0; 4], texture: Some(r.add_texture(&f.picture.rgba, f.picture.width, f.picture.height)?), kind: MaterialKind::Toon, roughness: 0.9, double_sided: true, ink: false, shade: Some([0.72, 0.66, 0.76]), dye, ..Material::default() };
                            vec![Instanced { mesh: r.add_mesh(&f.mesh)?, material, set, max_distance: 0.0, min_distance: 0.0, crowd: Some(CrowdDraw::Baked(bend)) }]
                        }
                        None => Vec::new(),
                    }
                } else {
                    crowd
                        .parts
                        .iter()
                        .filter(|q| !q.small && (part(&q.name) == of || of == Part::Outfit && part(&q.name) == Part::Face))
                        .map(|q| Instanced { mesh: q.simpler.first().copied().unwrap_or(q.mesh), material: q.material, set, max_distance: 0.0, min_distance: 0.0, crowd: Some(CrowdDraw::Baked(moves[q.moves])) })
                        .collect()
                };
                sets.push((set, draws));
            }
            let places = sets.iter().map(|_| Vec::new()).collect();
            p.looks.push(Look { hero, crowd, sets, places });
        }
        for (k, c) in closets.kinds.into_iter().enumerate() {
            let faces = faces[k].take().ok_or("no faces were kept")?;
            let near = (0..EACH).map(|_| Ok(Near { who: None, body: None, hair: None, more: None, face: faces.meshes(r)? })).collect::<Result<Vec<_>, String>>()?;
            let looks = |of: Vec<Garment>| of.into_iter().enumerate().map(|(i, g)| (first[k] + i, g.by)).collect();
            p.kinds.push(Kind { man: c.man, faces, outfits: looks(c.outfits), hairs: looks(c.hairs), more: first[k], near });
        }
        eprintln!("the wardrobe: {}", p.kinds.iter().map(|k| format!("{} outfits and {} heads of hair for {}", k.outfits.len(), k.hairs.len(), if k.man { "men" } else { "women" })).collect::<Vec<_>>().join(", "));
        for (k, q) in all.iter_mut().enumerate() {
            q.pace = p.looks[q.outfit].crowd.walk * q.who.size[1] * (0.84 + rnd(k, 2) * 0.32) * if q.who.old { 0.75 } else { 1.0 };
            q.speed = if matches!(q.does, Does::Stands) { 0.0 } else { q.pace };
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
            p.step = (p.step + go / (self.looks[p.outfit].crowd.length * p.who.size[1]).max(0.1)).fract();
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
        for (l, kind) in self.kinds.iter_mut().enumerate() {
            let mut near: Vec<(f32, usize)> = close.iter().filter(|(k, q)| self.all[*k].kind == l && q.distance(eye) < WHOLE + 3.0).map(|(k, q)| (q.distance(eye) - if self.all[*k].whole.is_some() { 3.0 } else { 0.0 }, *k)).filter(|n| n.0 < WHOLE).collect();
            near.sort_by(|a, b| a.0.total_cmp(&b.0));
            near.truncate(EACH);
            for one in kind.near.iter_mut() {
                if one.who.is_some_and(|k| !near.iter().any(|n| n.1 == k)) {
                    self.all[one.who.take().unwrap()].whole = None;
                }
            }
            for (_, k) in near {
                if self.all[k].whole.is_none() {
                    if let Some(i) = kind.near.iter().position(|w| w.who.is_none()) {
                        self.wait.retain(|w| w.0 != k);
                        self.wait.push((k, l, i));
                        kind.near[i].who = Some(k);
                    }
                }
            }
        }
        self.wait.retain(|(k, l, i)| self.kinds[*l].near[*i].who == Some(*k));
        let all = &self.all;
        let mut moving: Vec<(&mut Hero, f32)> = Vec::new();
        for one in self.kinds.iter_mut().flat_map(|k| k.near.iter_mut()) {
            let Some(p) = one.who.map(|k| &all[k]).filter(|p| p.whole.is_some()) else { continue };
            for h in [&mut one.body, &mut one.hair, &mut one.more].into_iter().flatten() {
                // (longer legs, longer steps)
                moving.push((h, p.speed / p.who.size[1]));
            }
        }
        if !moving.is_empty() {
            let each = moving.len().div_ceil(std::thread::available_parallelism().map(|n| n.get().min(8)).unwrap_or(4)).max(1);
            std::thread::scope(|s| {
                for group in moving.chunks_mut(each) {
                    s.spawn(move || {
                        for (h, speed) in group {
                            h.step(dt, *speed, 0.0);
                        }
                    });
                }
            });
        }
    }

    /// Dresses those who've come near and are waiting for their whole selves, `most` of them now: their face shaped and
    /// put on the graphics card.
    pub fn dress(&mut self, r: &mut Renderer, most: usize) {
        for _ in 0..most {
            let Some((k, l, i)) = self.wait.pop() else { return };
            let more = self.kinds[l].more;
            let p = &mut self.all[k];
            let one = &mut self.kinds[l].near[i];
            let twin = |look: usize| {
                let mut h = self.looks[look].hero.twin(p.breath).ok()?;
                h.take_over(p.step, p.speed > 0.2);
                h.step(1.0 / 60.0, p.speed / p.who.size[1], 0.0);
                Some(h)
            };
            one.body = twin(p.outfit);
            one.hair = twin(p.hair);
            one.more = if p.who.ears || p.who.tail || p.who.horns { twin(more) } else { None };
            let one = &self.kinds[l].near[i];
            for ((name, mesh), (n, corners)) in one.face.iter().zip(self.kinds[l].faces.shape(&p.who.face)) {
                debug_assert_eq!(name, n);
                let _ = r.update_mesh(*mesh, &corners);
            }
            p.whole = Some(i);
        }
    }

    /// The whole characters in front of the eye.
    pub fn draw(&self, eye: Vec3, target: Vec3, skinned: &mut Vec<SkinnedObject>) {
        let ahead = (target - eye).truncate().normalize_or_zero();
        for (kind, one) in self.kinds.iter().flat_map(|k| k.near.iter().map(move |n| (k, n))) {
            let Some(p) = one.who.map(|k| &self.all[k]).filter(|p| p.whole.is_some()) else { continue };
            let d = (p.at - eye).truncate();
            if d.length() > 6.0 && d.normalize().dot(ahead) < 0.5 {
                continue;
            }
            let mut draw = |h: &Option<Hero>, look: usize, want: &dyn Fn(Part) -> bool| {
                let Some(h) = h else { return };
                let own: Vec<_> = self.looks[look].hero.part_names().map(|(m, _)| m).collect();
                skinned.extend(h.parts_worn(p.at, p.yaw, d.length(), p.who.size, &p.who.colors, &|k, name| {
                    let what = part(name);
                    if !want(what) {
                        return None;
                    }
                    if what == Part::Face { one.face.iter().find(|f| f.0 == name).map(|f| f.1) } else { own.get(k).copied() }
                }));
            };
            draw(&one.body, p.outfit, &|w| matches!(w, Part::Outfit | Part::Face));
            draw(&one.hair, p.hair, &|w| w == Part::Hair);
            draw(&one.more, kind.more, &|w| w == Part::Ears && p.who.ears || w == Part::Tail && p.who.tail || w == Part::Horns && p.who.horns);
        }
    }

    /// Everyone else: their places this frame sent to the card, and what to draw at them.
    pub fn crowd(&mut self, r: &mut Renderer, eye: Vec3, target: Vec3, out: &mut Vec<Instanced>) {
        self.dress(r, 2);
        let ahead = (target - eye).truncate().normalize_or_zero();
        for l in &mut self.looks {
            l.places.iter_mut().for_each(Vec::clear);
        }
        for (k, p) in self.all.iter().enumerate().filter(|(_, p)| p.whole.is_none()) {
            let d = (p.at - eye).truncate();
            let off = d.length();
            if off > FAR || off > 8.0 && d.dot(ahead) < off * 0.45 {
                continue;
            }
            let far = off > FINE;
            let size = Mat4::from_scale(Vec3::new(p.who.size[0], p.who.size[0], p.who.size[1]));
            let place = Mat4::from_translation(p.at) * Mat4::from_rotation_z(p.yaw + FRAC_PI_2) * size;
            let mut put = |look: usize, set: usize| {
                let l = &mut self.looks[look];
                let clips = &l.crowd.moves[0].clips;
                let (clip, through) = if p.speed > 0.2 { (&clips[1], p.step) } else { (&clips[0], p.breath) };
                // (held at the very moment they're at: their place is sent anew each frame anyway)
                l.places[set].push(of_person(crowd_place(place * l.crowd.upright, clip, 0.0, through * clip.frames as f32 / hearth_render::crowd::BAKE_FPS), k));
            };
            put(p.outfit, OUTFIT + usize::from(far));
            put(p.hair, HAIR + usize::from(far));
            let more = self.kinds[p.kind].more;
            for (has, set) in [(p.who.ears, EARS), (p.who.tail, TAIL), (p.who.horns, HORNS)] {
                if has && off < FINE * 2.0 {
                    put(more, set);
                }
            }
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

    /// Whoever `at` is facing (`yaw`), close enough to talk to: their name, and what they do.
    pub fn facing(&self, at: Vec3, yaw: f32) -> Option<&Someone> {
        let ahead = Vec2::new(yaw.cos(), yaw.sin());
        self.all
            .iter()
            .filter(|p| (p.at.z - at.z).abs() < 1.5)
            .map(|p| ((p.at - at).truncate(), p))
            .filter(|(d, _)| d.length() < 3.2 && d.normalize_or_zero().dot(ahead) > 0.55)
            .min_by(|a, b| a.0.length().total_cmp(&b.0.length()))
            .map(|(_, p)| &p.who)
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

/// A model made ready off the graphics card: its light figures for far off, and its faces if it's its kind's first.
struct Made {
    file: hearth_assets::ModelFile,
    far_body: Option<hearth_game::figure::Figure>,
    far_hair: Option<hearth_game::figure::Figure>,
    faces: Option<Faces>,
}

fn make(c: &Character, first: bool) -> Result<Made, String> {
    let mut file = Hero::dressed(c, false)?;
    let tiny = |n: &str| ["lash", "brow", "eye", "highlight", "mouth", "iris"].iter().any(|w| n.contains(w));
    let far_body = hearth_game::figure::figure(&file, 0.07, &|n| tiny(n) || !matches!(part(n), Part::Outfit | Part::Face));
    let far_hair = hearth_game::figure::figure(&file, 0.06, &|n| part(n) != Part::Hair);
    let faces = first.then(|| Faces::new(&file));
    // (a crowd's cloth at half its size: hundreds of outfits' pictures wouldn't fit otherwise)
    let cloth: Vec<usize> = file.materials.iter().filter(|m| m.name.to_ascii_lowercase().contains("cloth")).flat_map(|m| [m.texture, m.normal_map, m.emissive_map]).flatten().collect();
    for i in cloth {
        let Some(img) = file.images.get_mut(i).filter(|i| i.width >= 2048 && i.height >= 2048) else { continue };
        let (w, h) = (img.width as usize / 2, img.height as usize / 2);
        let mut out = Vec::with_capacity(w * h * 4);
        for y in 0..h {
            for x in 0..w {
                for k in 0..4 {
                    let at = |a: usize, b: usize| img.rgba[((y * 2 + b) * w * 2 + x * 2 + a) * 4 + k] as u32;
                    out.push(((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1) + 2) / 4) as u8);
                }
            }
        }
        (img.rgba, img.width, img.height) = (out, w as u32, h as u32);
    }
    Ok(Made { file, far_body, far_hair, faces })
}
