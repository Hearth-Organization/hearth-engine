//! The people of a town. How many there are comes from its homes; most are indoors, and how many are out follows the
//! hour. Those out sell and buy at the market, walk the streets (turning off where streets meet), stand talking in
//! twos and threes, and keep watch at the gates and the castle.
//!
//! Everyone out is kept track of all the time, wherever the player is. The nearest are whole characters with their
//! own swinging hair and clothes; the rest play a recorded walk on the graphics card, simpler the further off.

use glam::{Mat4, Vec2, Vec3};
use hearth_game::closet::Closet;
use hearth_game::creator::{is_face, Character, CrowdLook, Faces, Hero};
use hearth_game::folk::{Dice, Land, Someone};
use hearth_render::crowd::{crowd_place, of_person, CrowdOf, Crowds};
use hearth_render::{CrowdDraw, Material, MaterialKind, Renderer, SkinnedObject};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// Whole characters within this (metres), and how many of each look at most.
const WHOLE: f32 = 17.0;
const EACH: usize = 24;
/// The recorded ones' two versions reach this far.
const FINE: f32 = 25.0;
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
    /// Who they are, their kind of body, and all they have on: which look, and which of its things.
    who: Someone,
    kind: usize,
    wears: Vec<(usize, usize)>,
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

/// One model on the graphics card: a body with a whole town's wardrobe on it, or half a head of hair. What each person
/// wears of it is drawn at them.
struct Look {
    hero: Hero,
    crowd: CrowdLook,
    /// Which of its things each part is (a garment, a stretch of skin, the hair...: `key`).
    key_of: Vec<Option<usize>>,
    /// For each thing: what's drawn near and further off.
    sets: Vec<[Vec<CrowdOf>; 2]>,
    places: Vec<[Vec<Mat4>; 2]>,
}

/// Which thing a part belongs to, by its material's name in small letters.
fn key(name: &str) -> Option<String> {
    if let Some(rest) = name.strip_prefix("cut_") {
        return Some(format!("cut_{}", rest.split('_').next().unwrap_or("")));
    }
    if let Some((_, z)) = name.split_once("_zone_") {
        return Some(format!("zone_{z}"));
    }
    Some(match part(name) {
        Part::Outfit => "skin",
        Part::Face => "face",
        Part::Hair => "hair",
        Part::Ears => "ears",
        Part::Tail => "tail",
        Part::Horns => "horns",
        Part::Costume => return None,
    }.to_string())
}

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

/// A person near enough to be whole: their body in their clothes and their hair, moving together, and their own face.
struct Near {
    who: Option<usize>,
    worn: Vec<(usize, Hero)>,
    face: Vec<(String, hearth_render::MeshId)>,
}

struct Kind {
    faces: Faces,
    near: Vec<Near>,
}

/// The wardrobe file: for women and for men, a body, and the hand-made hair to go round (fringes and backs, worn in any
/// pairs). The clothes are the town's own (`hearth_game::closet`).
#[derive(serde::Deserialize)]
struct Wardrobe {
    kinds: Vec<Base>,
}
#[derive(serde::Deserialize)]
struct Base {
    man: bool,
    base: String,
    #[serde(default)]
    body: String,
    /// Characters whose skin makes up for what the body's own maker left out under its clothes.
    skins: Vec<String>,
    fronts: Vec<String>,
    backs: Vec<String>,
}

/// Who stands where.
pub struct Known {
    pub at: Vec3,
    pub yaw: f32,
    pub name: String,
    pub trade: String,
    pub says: Vec<String>,
    pub people: hearth_game::folk::People,
    pub man: bool,
    pub old: bool,
    /// Their own colours: which (`creator::slot`), linear.
    pub colors: Vec<(u8, [f32; 3])>,
    /// guard, court or folk: what they're dressed in; a cloak over it.
    pub role: String,
    pub cloak: bool,
    pub tall: f32,
}

/// Somebody standing about.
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
    /// Those asked indoors, and where each was before.
    guests: Vec<(usize, Vec3, f32, bool, Option<Does>, String)>,
    /// Those who've come near and are about to be whole: (who, kind, which of its).
    wait: Vec<(usize, usize, usize)>,
    /// The land's monsters.
    pub horde: super::monsters::Horde,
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

pub fn turn_to(now: f32, want: f32, k: f32) -> f32 {
    now + ((want - now + PI).rem_euclid(TAU) - PI) * k
}

pub fn rnd(k: usize, salt: u64) -> f32 {
    let mut h = (k as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ salt.wrapping_mul(0xD6E8_FEB8_6659_FD93);
    h = (h ^ (h >> 32)).wrapping_mul(0xD6E8_FEB8_6659_FD93);
    ((h ^ (h >> 32)) & 0xFFFFFF) as f32 / 16_777_216.0
}

/// The place among the near ones for someone who has none yet: the first that's free.
pub fn place_for(k: usize, has: &[Option<usize>]) -> Option<usize> {
    if has.contains(&Some(k)) {
        return None;
    }
    has.iter().position(Option::is_none)
}

#[cfg(test)]
#[test]
fn nobody_gets_two_places() {
    // (someone waiting to be dressed was given another place every frame, each still in the last person's clothes)
    let mut has = [None, Some(4), None, None];
    for _ in 0..5 {
        if let Some(i) = place_for(7, &has) {
            has[i] = Some(7);
        }
    }
    assert_eq!(has, [Some(7), Some(4), None, None]);
}

impl People {
    /// `rounds`: walks, and how many people are on each. `strollers`: how many are out on each town's `streets` (some of them
    /// standing about in twos and threes).
    pub fn gather(r: &mut Renderer, file: &str, continent: &str, land: &Land, seed: u64, stand: &[Stand], rounds: Vec<Round>, mut streets: Vec<Street>, strollers: &[usize], strangers: &[(super::monsters::Place, hearth_game::bestiary::Form, hearth_game::bestiary::Like)], known: &[Known]) -> Result<People, String> {
        let closets: Wardrobe = serde_json::from_str(&std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?).map_err(|e| format!("{file}: {e}"))?;
        // the models: each kind's body with every design the town has, each fringe and each back of the head
        struct Job {
            kind: usize,
            hair: Option<(bool, String)>,
        }
        let mut jobs: Vec<Job> = Vec::new();
        let shops: Vec<Closet> = closets.kinds.iter().map(|c| Closet::for_town(c.man, continent, seed, 1.0)).collect();
        for (kind, c) in closets.kinds.iter().enumerate() {
            jobs.push(Job { kind, hair: None });
            jobs.extend(c.fronts.iter().map(|p| Job { kind, hair: Some((true, p.clone())) }));
            jobs.extend(c.backs.iter().map(|p| Job { kind, hair: Some((false, p.clone())) }));
        }
        let next = std::sync::atomic::AtomicUsize::new(0);
        let made: Vec<std::sync::Mutex<Option<Result<Made, String>>>> = jobs.iter().map(|_| Default::default()).collect();
        std::thread::scope(|s| {
            for _ in 0..std::thread::available_parallelism().map(|n| n.get().min(7)).unwrap_or(4) {
                s.spawn(|| {
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(j) = jobs.get(i) else { break };
                        let c = &closets.kinds[j.kind];
                        let who = Character { base: c.base.clone(), body: c.body.clone(), ..Default::default() };
                        let done = match &j.hair {
                            None => {
                                let names = shops[j.kind].all();
                                let names: Vec<&str> = names.iter().map(String::as_str).collect();
                                Hero::with_wardrobe(&Character { outfit: format!("skin:{}", c.skins.join("|")), extras: "ears,tail,horns".into(), ..who }, c.man, &names).map(|f| make(f, true))
                            }
                            Some((front, p)) => Hero::dressed(&Character { hair: format!("{}:{p}", if *front { "front" } else { "back" }), ..who }, false).map(|f| make(f, false)),
                        };
                        *made[i].lock().unwrap() = Some(done);
                    }
                });
            }
        });
        let made: Vec<Made> = jobs.iter().zip(made).map(|(j, m)| m.into_inner().unwrap().unwrap_or_else(|| Err("it wasn't made".into())).map_err(|e| format!("{:?}: {e}", j.hair))).collect::<Result<_, _>>()?;
        let find = |look: usize, k: &str| made[look].keys.iter().position(|x| x == k).map(|i| (look, i));
        let mut p = People::default();
        // who's who: everyone out, each by their own number
        let mut all: Vec<Person> = Vec::new();
        let closet_of = |man: bool| closets.kinds.iter().position(|c| c.man == man).unwrap_or(0);
        let looks_of = |kind: usize, front: bool| -> Vec<usize> { jobs.iter().enumerate().filter(|(_, j)| j.kind == kind && j.hair.as_ref().is_some_and(|h| h.0 == front)).map(|(i, _)| i).collect() };
        let body_of = |kind: usize| jobs.iter().position(|j| j.kind == kind && j.hair.is_none()).unwrap_or(0);
        let add = |all: &mut Vec<Person>, at: Vec3, yaw: f32, does: Does, role: &str, floor: bool, like: Option<(&hearth_game::bestiary::Form, &hearth_game::bestiary::Like)>, known: Option<&Known>| {
            let k = all.len();
            let number = seed.wrapping_mul(1_000_003).wrapping_add(k as u64);
            let trade = match role { "guard" => Some("of the watch"), "court" => Some("of the castle"), "sells" => Some("trader"), _ => None };
            let mut who = Someone::new(number, land, trade);
            if let Some((f, l)) = like {
                // one of the monsters that's become a person: its line's own colours, horns, tail and size
                for j in 1..60u64 {
                    if l.man.is_none_or(|m| m == who.man) && !who.old {
                        break;
                    }
                    who = Someone::new(number ^ (j << 40), land, trade);
                }
                for (s, c) in &l.colors {
                    who.colors[*s as usize] = *c;
                }
                (who.ears, who.tail, who.horns, who.old) = (l.ears, l.tail, l.horns, false);
                who.face.ear_point = l.ear_point;
                who.size = [who.size[0] * l.tall, l.tall];
                (who.name, who.trade) = (f.name.clone(), format!("{} kind", f.track.to_ascii_lowercase()));
            }
            if let Some(q) = known {
                for j in 1..400u64 {
                    if who.man == q.man && who.old == q.old && (who.people == q.people || j > 200) {
                        break;
                    }
                    who = Someone::new(number ^ (j << 40), land, trade);
                }
                use hearth_game::folk::People as P;
                let beast = q.people == P::Beastfolk;
                (who.people, who.ears, who.tail, who.horns) = (q.people, beast, beast, q.people == P::Demon);
                who.face.ear_point = match q.people { P::Elf => 1.1, P::Demon => 0.6, _ => 0.0 };
                for (s, c) in &q.colors {
                    who.colors[*s as usize] = *c;
                }
                who.size = [who.size[0] * q.tall, who.size[1] * q.tall];
                (who.name, who.trade, who.says) = (q.name.clone(), q.trade.clone(), q.says.clone());
            }
            let mut d = Dice::new(number ^ 0xC107_4E5);
            let kind = closet_of(who.man);
            let body = body_of(kind);
            let shop = &shops[kind];
            let mut names = shop.dress(&mut d, role, who.old);
            // (deep skin goes with locs, curls and rows more often)
            let c = who.colors[hearth_game::creator::slot::SKIN as usize];
            let dark = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2] < 0.24;
            if known.is_some_and(|q| q.cloak) && !names.iter().any(|n| n.starts_with("cloaks")) {
                names.extend(shop.all().into_iter().find(|n| n.starts_with("cloaks")));
            }
            let (head, more) = shop.hair(&mut d, dark, role == "guard" && known.is_none());
            names.extend(more);
            if known.is_some() {
                // (a face worth knowing isn't hidden)
                names.retain(|n| !["helm", "hats", "hoods", "caps", "coifs"].iter().any(|k| n.starts_with(k)) && !hearth_charmaker::garments::item(n).is_some_and(|i| i.covers.contains(&"hair")));
            }
            let covers: Vec<&str> = names.iter().filter_map(|n| hearth_charmaker::garments::item(n)).flat_map(|i| i.covers).collect();
            let mut wears: Vec<(usize, usize)> = Vec::new();
            wears.extend(find(body, "skin"));
            wears.extend(find(body, "face"));
            for z in hearth_charmaker::garments::ZONES {
                if !covers.contains(&z) {
                    wears.extend(find(body, &format!("zone_{z}")));
                }
            }
            if !covers.contains(&"hair") {
                let (fronts, backs) = (looks_of(kind, true), looks_of(kind, false));
                let fringe = match &head {
                    Some(h) => { names.push(h.clone()); h.starts_with("slick") && d.unit() < 0.75 }
                    None => { wears.extend(find(*d.pick(&backs), "hair")); true }
                };
                if fringe {
                    wears.extend(find(*d.pick(&fronts), "hair"));
                }
            }
            wears.extend(names.iter().filter_map(|n| find(body, &format!("cut_{n}"))));
            for (has, k) in [(who.ears, "ears"), (who.tail, "tail"), (who.horns, "horns")] {
                if has {
                    wears.extend(find(body, k));
                }
            }
            if role == "guard" && like.is_none() && known.is_none() {
                // the watch in their town's colours
                let mut t = Dice::new(seed);
                let town = Someone::new(t.unit().to_bits() as u64, land, None);
                for s in [hearth_game::creator::slot::CLOTH, hearth_game::creator::slot::SECOND, hearth_game::creator::slot::BOTTOM] {
                    who.colors[s as usize] = town.colors[s as usize];
                }
            }
            all.push(Person { who, kind, wears, does, at, yaw, pace: 0.0, speed: 0.0, step: rnd(k, 3), breath: rnd(k, 4), whole: None, waited: 0.0, floor });
        };
        join(&mut streets);
        for (k, s) in stand.iter().enumerate() {
            add(&mut all, s.at, s.yaw + if s.guard { 0.0 } else { (rnd(k, 5) - 0.5) * 0.5 }, Does::Stands, if s.guard { "guard" } else if s.floor { "court" } else { "folk" }, s.floor, None, None);
        }
        for (which, r) in rounds.iter().enumerate() {
            let (round, n) = (&r.line, r.people);
            for i in 0..n {
                let d = long(round) * (i as f32 + rnd(all.len(), 6) * 0.6) / n as f32;
                let (a, b) = (along(round, d), along(round, d + 0.5));
                add(&mut all, a, (b.y - a.y).atan2(b.x - a.x), Does::Rounds { which, along: d }, if r.floor { "court" } else { "folk" }, r.floor, None, None);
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
                    add(&mut all, q.extend(0.0), a + PI, Does::Stands, "folk", false, None, None);
                }
                n += many;
            } else {
                let way = if rnd(k, 11) < 0.5 { 1.0 } else { -1.0 };
                let side = room * (0.18 + 0.8 * rnd(k, 13));
                let q = at + right * way * side;
                add(&mut all, q.extend(0.0), (on.y * way).atan2(on.x * way), Does::Street { which, along: d, way, side }, "folk", false, None, None);
                n += 1;
            }
        }
        }
        for (p, f, l) in strangers {
            add(&mut all, p.at, p.yaw, Does::Stands, if l.fights { "guard" } else if l.court { "court" } else { "folk" }, p.floor, Some((f, l)), None);
        }
        for q in known {
            add(&mut all, q.at, q.yaw, Does::Stands, &q.role, false, None, Some(q));
        }
        // everything onto the graphics card, everyone's colours with it
        let colors: Vec<[f32; 3]> = all.iter().flat_map(|q| q.who.colors).collect();
        let mut shared = Default::default();
        let mut faces: Vec<Option<Faces>> = closets.kinds.iter().map(|_| None).collect();
        let bodies: Vec<usize> = (0..closets.kinds.len()).map(body_of).collect();
        let (mut things, mut heads) = (0, 0);
        for (j, m) in jobs.iter().zip(made) {
            if let Some(f) = m.faces {
                faces[j.kind] = Some(f);
                things += m.keys.iter().filter(|k| k.starts_with("cut_")).count();
            } else {
                heads += 1;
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
            // from further off: light figures, each triangle in one of the wearer's colours
            let light = match &m.far {
                Some(f) => {
                    let mut bend = f.moves(&crowd.skins, &crowd.moves)?;
                    bend.colors = colors.clone();
                    let bend = r.add_baked_animation(&bend)?;
                    let dye = Some(hearth_render::Dye { how: hearth_render::DyeHow::Figure, from: [1.0; 3], to: hearth_render::DyeTo::Person(0) });
                    Some((bend, Material { color: [1.0; 4], texture: Some(r.add_texture(&f.picture.rgba, f.picture.width, f.picture.height)?), kind: MaterialKind::Toon, roughness: 0.9, double_sided: true, ink: false, shade: Some([0.72, 0.66, 0.76]), dye, ..Material::default() }))
                }
                None => None,
            };
            let keys_of = |name: &str| key(name).and_then(|k| m.keys.iter().position(|x| *x == k));
            let mut sets = Vec::new();
            for (i, _) in m.keys.iter().enumerate() {
                let close: Vec<CrowdOf> = crowd
                    .parts
                    .iter()
                    .filter(|q| !q.small && keys_of(&q.name) == Some(i))
                    .map(|q| CrowdOf { mesh: q.simpler.first().copied().unwrap_or(q.mesh), material: q.material, first: 0, count: 0, moves: CrowdDraw::Baked(moves[q.moves]), far: false })
                    .collect();
                let mut off = Vec::new();
                if let (Some(f), Some((bend, material))) = (&m.far, &light) {
                    if !f.meshes[i].indices.is_empty() {
                        off.push(CrowdOf { mesh: r.add_mesh(&f.meshes[i])?, material: *material, first: 0, count: 0, moves: CrowdDraw::Baked(*bend), far: true });
                    }
                }
                sets.push([close, off]);
            }
            let places = sets.iter().map(|_| Default::default()).collect();
            let key_of = hero.part_names().map(|(_, n)| keys_of(n)).collect();
            p.looks.push(Look { hero, crowd, key_of, sets, places });
        }
        for faces in faces {
            let faces = faces.ok_or("no faces were kept")?;
            let near = (0..EACH).map(|_| Ok(Near { who: None, worn: Vec::new(), face: faces.meshes(r)? })).collect::<Result<Vec<_>, String>>()?;
            p.kinds.push(Kind { faces, near });
        }
        let mut different = std::collections::HashSet::new();
        all.iter().for_each(|q| { different.insert(q.wears.clone()); });
        eprintln!("the wardrobe: {things} garments, weapons and ways to do hair, {heads} hand-made fringes and backs; {} people, {} different looks before colours", all.len(), different.len());
        for (k, q) in all.iter_mut().enumerate() {
            q.pace = p.looks[bodies[q.kind]].crowd.walk * q.who.size[1] * (0.84 + rnd(k, 2) * 0.32) * if q.who.old { 0.75 } else { 1.0 };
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
        self.horde.step(dt, player, eye, ground);
        let close: Vec<(usize, Vec3)> = self.all.iter().enumerate().filter(|(_, p)| p.at.truncate().distance(eye.truncate()) < FINE && (p.at.z - eye.z).abs() < FINE).map(|(k, p)| (k, p.at)).collect();
        for (k, p) in self.all.iter_mut().enumerate() {
            let off = p.at.truncate().distance(eye.truncate()) + if (p.at.z - eye.z).abs() > 70.0 { FAR } else { 0.0 };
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
            p.step = (p.step + go / (self.looks[p.wears[0].0].crowd.length * p.who.size[1]).max(0.1)).fract();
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
                // (one place each: whoever's still waiting to be dressed keeps the one they were given)
                let has: Vec<Option<usize>> = kind.near.iter().map(|w| w.who).collect();
                if let Some(i) = place_for(k, &has) {
                    self.wait.push((k, l, i));
                    kind.near[i].who = Some(k);
                    kind.near[i].worn.clear();
                }
            }
        }
        self.wait.retain(|(k, l, i)| self.kinds[*l].near[*i].who == Some(*k));
        let all = &self.all;
        let mut moving: Vec<(&mut Hero, f32)> = Vec::new();
        for one in self.kinds.iter_mut().flat_map(|k| k.near.iter_mut()) {
            let Some(p) = one.who.map(|k| &all[k]).filter(|p| p.whole.is_some()) else { continue };
            for (_, h) in &mut one.worn {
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

    /// Some of the town's people live behind the door she's gone in by: they stand at these places (which way they face, what
    /// they do there) until [`People::go_home`]. The same house always has the same ones.
    pub fn invite(&mut self, spots: &[(Vec3, f32, String)], seed: u64, away_from: Vec3) {
        self.go_home();
        let n = self.all.len();
        for (i, (at, yaw, trade)) in spots.iter().enumerate() {
            let first = (rnd(seed as usize, 700 + i as u64) * n as f32) as usize;
            // (nobody she's just been looking at in the street, and nobody with a name of their own)
            let Some(k) = (0..n.min(400)).map(|j| (first + j * 7) % n.max(1)).find(|k| { let p = &self.all[*k]; p.who.size[1] < 1.2 && p.who.says.is_empty() && !p.floor && p.at.distance(away_from) > 30.0 && !self.guests.iter().any(|g| g.0 == *k) }) else { return };
            let p = &mut self.all[k];
            let was = std::mem::replace(&mut p.does, Does::Stands);
            let did = if trade.is_empty() { p.who.trade.clone() } else { std::mem::replace(&mut p.who.trade, trade.clone()) };
            self.guests.push((k, p.at, p.yaw, p.floor, Some(was), did));
            (p.at, p.yaw, p.floor, p.speed) = (*at, *yaw, true, 0.0);
            if std::env::var("GUESTS").is_ok() {
                eprintln!("at home: {} ({}), {}, at {:.2?}, size {:?}", p.who.name, p.who.trade, p.who.man, at, p.who.size);
            }
        }
    }

    /// Everybody back to where they were.
    pub fn go_home(&mut self) {
        for (k, at, yaw, floor, does, trade) in std::mem::take(&mut self.guests) {
            let p = &mut self.all[k];
            (p.at, p.yaw, p.floor, p.who.trade) = (at, yaw, floor, trade);
            if let Some(d) = does {
                p.does = d;
            }
        }
    }

    /// Dresses those who've come near and are waiting for their whole selves, `most` of them now: their face shaped and
    /// put on the graphics card.
    pub fn dress(&mut self, r: &mut Renderer, most: usize) {
        for _ in 0..most {
            let Some((k, l, i)) = self.wait.pop() else { return };
            let p = &mut self.all[k];
            let mut looks: Vec<usize> = p.wears.iter().map(|w| w.0).collect();
            looks.dedup();
            looks.sort_unstable();
            looks.dedup();
            self.kinds[l].near[i].worn = looks
                .into_iter()
                .filter_map(|look| {
                    let has = &self.looks[look];
                    let mut h = has.hero.twin_wearing(p.breath, &|k| has.key_of[k].is_some_and(|t| p.wears.contains(&(look, t)))).ok()?;
                    h.take_over(p.step, p.speed > 0.2);
                    h.step(1.0 / 60.0, p.speed / p.who.size[1], 0.0);
                    Some((look, h))
                })
                .collect();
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
        for one in self.kinds.iter().flat_map(|k| k.near.iter()) {
            let Some(p) = one.who.map(|k| &self.all[k]).filter(|p| p.whole.is_some()) else { continue };
            let d = (p.at - eye).truncate();
            if d.length() > 6.0 && d.normalize().dot(ahead) < 0.5 {
                continue;
            }
            for (_, h) in &one.worn {
                let own: Vec<_> = h.part_names().map(|(m, _)| m).collect();
                skinned.extend(h.parts_worn(p.at, p.yaw, d.length(), p.who.size, &p.who.colors, &|k, name| if part(name) == Part::Face { one.face.iter().find(|f| f.0 == name).map(|f| f.1) } else { own.get(k).copied() }));
            }
        }
    }

    /// Everyone else: their places this frame, and what to draw at them.
    pub fn crowd(&mut self, r: &mut Renderer, eye: Vec3, target: Vec3, out: &mut Crowds) {
        out.places.clear();
        out.draws.clear();
        let ahead = (target - eye).truncate().normalize_or_zero();
        for l in &mut self.looks {
            l.places.iter_mut().flatten().for_each(Vec::clear);
        }
        for (k, p) in self.all.iter().enumerate().filter(|(_, p)| p.whole.is_none()) {
            let d = (p.at - eye).truncate();
            let off = d.length();
            if (p.at.z - eye.z).abs() > 70.0 || off > FAR || off > 8.0 && d.dot(ahead) < off * 0.45 {
                continue;
            }
            let far = off > FINE;
            let size = Mat4::from_scale(Vec3::new(p.who.size[0], p.who.size[0], p.who.size[1]));
            let place = Mat4::from_translation(p.at) * Mat4::from_rotation_z(p.yaw + FRAC_PI_2) * size;
            for &(look, thing) in &p.wears {
                let l = &mut self.looks[look];
                if l.sets[thing][usize::from(far)].is_empty() {
                    continue;
                }
                let clips = &l.crowd.moves[0].clips;
                let (clip, through) = if p.speed > 0.2 { (&clips[1], p.step) } else { (&clips[0], p.breath) };
                // (held at the very moment they're at: their place is sent anew each frame anyway)
                l.places[thing][usize::from(far)].push(of_person(crowd_place(place * l.crowd.upright, clip, 0.0, through * clip.frames as f32 / hearth_render::crowd::BAKE_FPS), k));
            }
        }
        for l in &self.looks {
            for (draws, places) in l.sets.iter().flatten().zip(l.places.iter().flatten()).filter(|(_, p)| !p.is_empty()) {
                let first = out.places.len() as u32;
                out.places.extend_from_slice(places);
                out.draws.extend(draws.iter().map(|d| CrowdOf { first, count: places.len() as u32, ..*d }));
            }
        }
        self.horde.crowd(eye, target, out);
        // (dressed last: the whole ones were gathered before this, so somebody made whole any earlier would be in neither for
        // a frame, and a busy street flickers; the owner, Dec 24)
        self.dress(r, 2);
    }

    /// Whoever `at` is facing (`yaw`), close enough to talk to: their name, and what they do.
    /// Where somebody known by name is.
    pub fn whereabouts(&self, name: &str) -> Option<Vec3> {
        self.all.iter().find(|p| p.who.name == name).map(|p| p.at)
    }

    /// Somebody stops, and turns to whoever's talking to them: where they stand, and how tall they are.
    pub fn attend(&mut self, name: &str, to: Vec3, dt: f32) -> Option<(Vec3, f32)> {
        let p = self.all.iter_mut().filter(|p| p.who.name == name).min_by(|a, b| a.at.distance(to).total_cmp(&b.at.distance(to)))?;
        let d = (to - p.at).truncate();
        p.yaw = turn_to(p.yaw, d.y.atan2(d.x), 1.0 - (-dt * 7.0).exp());
        (p.speed, p.waited) = (0.0, 0.0);
        Some((p.at, 1.68 * p.who.size[1]))
    }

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

/// A model made ready off the graphics card: its things, its light figures for far off, and its faces if it has them.
struct Made {
    file: hearth_assets::ModelFile,
    keys: Vec<String>,
    far: Option<hearth_game::figure::Figures>,
    faces: Option<Faces>,
}

fn make(file: hearth_assets::ModelFile, body: bool) -> Made {
    let mut keys: Vec<String> = Vec::new();
    // (a body's own hair goes: everyone's comes from their own head; and a head of hair's body)
    let mine = |n: &str| key(n).filter(|k| if body { k != "hair" } else { k == "hair" });
    for m in &file.materials {
        if let Some(k) = mine(&m.name.to_ascii_lowercase()).filter(|k| !keys.contains(k)) {
            keys.push(k);
        }
    }
    let tiny = |n: &str| !n.starts_with("cut_") && ["lash", "brow", "eye", "highlight", "mouth", "iris"].iter().any(|w| n.contains(w));
    let far = hearth_game::figure::figures(&file, if body { 0.040 } else { 0.045 }, keys.len(), &|n| if tiny(n) { None } else { mine(n).and_then(|k| keys.iter().position(|x| *x == k)) });
    let faces = body.then(|| Faces::new(&file));
    let mut file = file;
    if !body {
        // (a head of hair needs none of the body's pictures: fifty heads each with a whole body's took 20 GB while they waited)
        let used: std::collections::HashSet<usize> = file.materials.iter().filter(|m| key(&m.name.to_ascii_lowercase()).as_deref() == Some("hair")).flat_map(|m| [m.texture, m.normal_map, m.metal_rough_map, m.emissive_map]).flatten().collect();
        for (i, img) in file.images.iter_mut().enumerate() {
            if !used.contains(&i) && img.rgba.len() > 4 {
                *img = hearth_assets::Image { rgba: vec![255; 4], width: 1, height: 1 };
            }
        }
    }
    Made { file, keys, far, faces }
}
