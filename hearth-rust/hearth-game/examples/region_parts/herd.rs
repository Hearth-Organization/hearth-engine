//! The animals: herds in the fields, deer in the woods, dogs and cats in the streets, horses to ride. They live where their
//! kind would, are there when somebody's near enough to see them, and mind their own business: graze, wander, run off from
//! whoever comes too near, or turn on them.

use crate::monsters::{Bite, Struck};
use crate::people::rnd;
use crate::{Grower, Land, FT};
use glam::{Vec2, Vec3};
use hearth_game::steed::{Breed, Creature, Doing};
use hearth_physics::Physics;
use hearth_render::{Renderer, SkinnedObject};
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq)]
enum Nature {
    /// Grazes, and steps out of the way.
    Mild,
    /// Off at a run when anyone's near (metres).
    Shy(f32),
    /// Leaves people alone till they come this near, then goes for them.
    Fierce(f32),
    /// Wanders among people.
    Tame,
}

#[derive(Clone, Copy, PartialEq)]
enum Home {
    Field,
    Meadow,
    Wood,
    Town,
    High,
    /// Dry ground beside water.
    Shore,
    /// On the water, and in it.
    Water,
    /// Round and round overhead.
    Sky,
}

use Home::*;
use Nature::*;

/// Every kind: where it lives, how many together, how often such a place has them, how it is, what it can take.
#[rustfmt::skip]
const LIVES: &[(&str, Home, [u32; 2], f32, Nature, f32)] = &[
    ("cow", Field, [3, 6], 1.0, Mild, 60.0), ("bull", Field, [1, 1], 0.2, Fierce(5.0), 110.0), ("ox", Field, [1, 2], 0.3, Mild, 90.0),
    ("sheep", Field, [5, 9], 1.0, Shy(4.0), 25.0), ("sheep", Meadow, [5, 9], 0.6, Shy(4.0), 25.0), ("ram", Meadow, [1, 1], 0.2, Fierce(4.0), 40.0),
    ("goat", Field, [3, 5], 0.6, Shy(3.0), 25.0), ("pig", Field, [2, 5], 0.6, Mild, 35.0), ("donkey", Field, [1, 2], 0.4, Mild, 60.0), ("mule", Field, [1, 1], 0.2, Mild, 70.0),
    ("draft-horse", Field, [1, 2], 0.4, Mild, 100.0), ("pony", Meadow, [2, 4], 0.3, Shy(7.0), 50.0), ("horse", Meadow, [3, 6], 0.4, Shy(9.0), 70.0), ("camel", Meadow, [2, 4], 0.9, Mild, 80.0), ("camel", Town, [1, 2], 0.4, Mild, 80.0),
    ("chicken", Town, [3, 6], 0.8, Shy(1.8), 5.0), ("chicken", Field, [3, 6], 0.6, Shy(1.8), 5.0), ("rooster", Town, [1, 1], 0.4, Shy(1.5), 6.0),
    ("duck", Meadow, [3, 5], 0.3, Shy(3.0), 5.0), ("goose", Field, [3, 5], 0.4, Fierce(2.2), 8.0), ("turkey", Field, [2, 4], 0.3, Shy(3.0), 8.0),
    ("hound", Town, [1, 2], 0.8, Tame, 25.0), ("sheepdog", Field, [1, 1], 0.5, Tame, 25.0), ("sheepdog", Town, [1, 1], 0.4, Tame, 25.0), ("cat", Town, [1, 2], 1.0, Shy(1.2), 10.0),
    ("rat", Town, [1, 2], 0.3, Shy(4.0), 3.0), ("mouse", Field, [1, 2], 0.2, Shy(4.0), 1.0), ("pigeon", Town, [4, 8], 0.7, Shy(3.5), 2.0),
    ("deer", Wood, [2, 4], 1.0, Shy(22.0), 25.0), ("deer", Meadow, [2, 5], 0.4, Shy(26.0), 25.0), ("stag", Wood, [1, 1], 0.5, Shy(16.0), 45.0), ("elk", Meadow, [2, 4], 0.2, Shy(20.0), 70.0), ("moose", Wood, [1, 1], 0.12, Fierce(7.0), 120.0),
    ("fox", Wood, [1, 1], 0.4, Shy(16.0), 14.0), ("rabbit", Meadow, [2, 4], 0.9, Shy(9.0), 4.0), ("hare", Field, [1, 2], 0.3, Shy(13.0), 5.0), ("hare", Meadow, [1, 2], 0.5, Shy(13.0), 5.0), ("squirrel", Wood, [1, 3], 0.7, Shy(7.0), 3.0),
    ("badger", Wood, [1, 1], 0.2, Fierce(2.5), 22.0), ("hedgehog", Wood, [1, 1], 0.2, Mild, 5.0), ("wild-boar", Wood, [1, 3], 0.4, Fierce(8.0), 55.0), ("brown-bear", Wood, [1, 1], 0.14, Fierce(10.0), 140.0), ("gray-wolf", Wood, [2, 4], 0.22, Fierce(16.0), 40.0),
    ("mountain-goat", High, [2, 5], 0.8, Shy(14.0), 30.0), ("snow-leopard", High, [1, 1], 0.14, Fierce(11.0), 60.0), ("reindeer", High, [3, 7], 0.4, Shy(18.0), 50.0), ("white-bear", High, [1, 1], 0.08, Fierce(12.0), 160.0),
    ("reindeer", Meadow, [4, 8], 0.6, Shy(18.0), 50.0), ("white-bear", Meadow, [1, 1], 0.1, Fierce(12.0), 160.0),
    ("crow", Field, [2, 5], 0.5, Shy(9.0), 2.0), ("crow", Wood, [1, 3], 0.2, Shy(9.0), 2.0), ("crow", Town, [1, 3], 0.2, Shy(4.0), 2.0),
    ("songbird", Wood, [2, 4], 0.7, Shy(5.0), 1.0), ("songbird", Meadow, [3, 6], 0.6, Shy(5.5), 1.0), ("songbird", Field, [3, 7], 0.6, Shy(5.5), 1.0), ("songbird", Town, [2, 5], 0.6, Shy(3.0), 1.0),
    ("mule", Town, [1, 1], 0.25, Mild, 70.0), ("draft-horse", Town, [1, 1], 0.25, Mild, 100.0), ("ox", Town, [1, 1], 0.12, Mild, 90.0),
    ("frog", Shore, [2, 4], 1.0, Shy(2.5), 1.0), ("duck", Shore, [2, 4], 0.7, Shy(5.0), 5.0), ("goose", Shore, [3, 6], 0.4, Fierce(2.2), 8.0),
    ("duck", Water, [3, 6], 0.7, Shy(9.0), 5.0), ("swan", Water, [2, 3], 0.45, Shy(6.0), 14.0), ("trout", Water, [4, 8], 0.8, Shy(3.0), 1.0), ("salmon", Water, [3, 6], 0.7, Shy(3.0), 1.0), ("carp", Water, [3, 5], 0.6, Shy(2.5), 1.0),
    ("hawk", Sky, [1, 2], 0.7, Mild, 6.0), ("eagle", Sky, [1, 1], 0.35, Mild, 9.0),
];

/// Whether this country has that kind: `cold`, up in the snow or in the north.
fn suits(name: &str, lk: &crate::Look, cold: bool) -> bool {
    match name {
        "camel" => lk.desert,
        "white-bear" | "reindeer" | "snow-leopard" => cold,
        "frog" | "turkey" | "carp" | "duck" if cold => false,
        "crow" | "rat" | "mouse" | "fox" | "hound" | "cat" | "goat" | "horse" | "pony" | "donkey" | "mule" | "chicken" | "rooster" | "hawk" | "eagle" | "songbird" | "pigeon" | "carp" | "hare" => !lk.demon || !matches!(name, "songbird" | "pigeon" | "hare" | "pony" | "cat"),
        _ if lk.desert => matches!(name, "sheep" | "trout" | "duck" | "frog" | "mountain-goat"),
        _ if lk.demon => matches!(name, "gray-wolf" | "wild-boar" | "brown-bear" | "badger" | "ram" | "bull" | "ox" | "pig" | "salmon" | "draft-horse" | "stag"),
        "moose" | "elk" | "brown-bear" | "gray-wolf" | "badger" | "hedgehog" | "sheep" | "ram" | "squirrel" | "salmon" => !lk.tropical,
        _ => true,
    }
}

/// On the wing: round a place high up, or off to somewhere else.
struct Air {
    to: Vec3,
    /// Circling this wide (0: going there to land), which way round, how high over the ground.
    round: f32,
    way: f32,
    up: f32,
    t: f32,
}

struct Animal {
    c: Creature,
    breed: usize,
    nature: Nature,
    /// The square it was born in, and where it stays near.
    square: Option<(i32, i32)>,
    home: Vec3,
    to: Option<Vec3>,
    wait: f32,
    pace: f32,
    health: f32,
    max: f32,
    angry: bool,
    bit: f32,
    fallen: Option<f32>,
    push: Vec3,
    /// Which way round something in its way, and for how long yet.
    around: (f32, f32),
    looked: f32,
    grounded: bool,
    late: f32,
    air: Option<Air>,
    /// At home on the water, or in it.
    wet: bool,
}

pub struct Herd {
    breeds: Vec<Breed>,
    all: Vec<Animal>,
    squares: HashMap<(i32, i32), ()>,
    /// The one being ridden, and the one that comes to a whistle.
    pub ridden: Option<usize>,
    pub hers: Option<usize>,
    pub bites: Vec<Bite>,
    seed: usize,
    called: bool,
    /// Where something broke the water, and how hard.
    pub splashes: Vec<(Vec3, f32)>,
}

/// A square of country with its own animals (metres), and how many squares out they're there.
const SQUARE: f32 = 72.0;
const OUT: i32 = 4;

impl Herd {
    /// No animals at all (under the ground).
    pub fn none() -> Herd {
        Herd { breeds: Vec::new(), all: Vec::new(), squares: HashMap::new(), ridden: None, hers: None, bites: Vec::new(), seed: 0, called: false, splashes: Vec::new() }
    }

    pub fn gather(r: &mut Renderer, dir: &std::path::Path) -> Herd {
        let mut files: Vec<_> = std::fs::read_dir(dir).map(|d| d.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "glb")).collect()).unwrap_or_default();
        files.sort();
        let mut breeds = Vec::new();
        for f in files {
            match Breed::load(r, &f) {
                Ok(mut b) => {
                    b.name = f.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                    breeds.push(b);
                }
                Err(e) => eprintln!("an animal left out: {e}"),
            }
        }
        eprintln!("animals: {}", if breeds.is_empty() { "none".into() } else { breeds.iter().map(|b| b.name.as_str()).collect::<Vec<_>>().join(", ") });
        Herd { breeds, all: Vec::new(), squares: HashMap::new(), ridden: None, hers: None, bites: Vec::new(), seed: 0, called: false, splashes: Vec::new() }
    }

    fn kind(&self, name: &str) -> Option<usize> {
        self.breeds.iter().position(|b| b.name == name)
    }

    fn add(&mut self, breed: usize, at: Vec3, yaw: f32, nature: Nature, life: f32) -> usize {
        self.seed += 1;
        let coats = self.breeds[breed].coats.len().max(1);
        let c = Creature::new(&self.breeds[breed], at, yaw, (rnd(self.seed, 41) * coats as f32) as usize);
        self.all.push(Animal { c, breed, nature, square: None, home: at, to: None, wait: rnd(self.seed, 42) * 6.0, pace: 0.0, health: life, max: life, angry: false, bit: 9.0, fallen: None, push: Vec3::ZERO, around: (0.0, 0.0), looked: rnd(self.seed, 43) * 0.3, grounded: true, late: 0.0, air: None, wet: false });
        self.all.len() - 1
    }

    /// Saddled horses waiting by `at`.
    pub fn saddled(&mut self, at: Vec3, yaw: f32, g: &Grower) {
        let desk: [(&str, usize); 4] = [("horse", 0), if g.lk.desert { ("camel", 0) } else { ("warhorse", 0) }, if g.lk.northern { ("reindeer", 0) } else if g.lk.elven { ("elk", 0) } else { ("horse", 1) }, ("pony", 0)];
        let left = Vec3::new(-yaw.sin(), yaw.cos(), 0.0);
        let ahead = Vec3::new(yaw.cos(), yaw.sin(), 0.0);
        for (n, (kind, coat)) in desk.into_iter().enumerate() {
            let Some(k) = self.kind(kind) else { continue };
            // (the nearest dry, open spot to where it's wanted)
            let want = at + ahead * (5.0 + n as f32 * 2.6) + left * if n % 2 == 0 { 3.4 } else { -3.6 };
            let spot = (0..40).map(|i| { let a = i as f32 * 2.4; want + Vec3::new(a.cos(), a.sin(), 0.0) * 0.5 * i as f32 }).find(|q| open(g, *q) && self.all.iter().all(|a| a.c.at.distance(*q) > 2.4));
            let Some(q) = spot else { continue };
            let i = self.add(k, q.truncate().extend(g.stand(q.x as f64, q.y as f64)), yaw + 0.5 - n as f32 * 0.7, Mild, 90.0);
            (self.all[i].c.tack, self.all[i].c.coat, self.all[i].wait) = (true, coat, 1e9);
            if n == 0 {
                self.hers = Some(i);
            }
        }
    }

    /// What the one she's on is, for the square beside this one (`her_own` has it again).
    pub fn mark(&self) -> Option<usize> {
        self.ridden.map(|k| self.all[k].breed * 100 + self.all[k].c.coat)
    }

    /// The one she came on, and she's on it.
    pub fn her_own(&mut self, at: Vec3, yaw: f32, coat: usize) {
        let (k, coat) = (coat / 100, coat % 100);
        if k < self.breeds.len() {
            let i = self.add(k, at, yaw, Mild, 90.0);
            (self.all[i].c.tack, self.all[i].c.coat) = (true, coat);
            self.mount(i);
        }
    }

    /// Animals come where somebody's near, and are gone where nobody is.
    fn settle(&mut self, eye: Vec3, g: &Grower) {
        let (cx, cy) = ((eye.x / SQUARE).floor() as i32, (eye.y / SQUARE).floor() as i32);
        let far = |s: &(i32, i32), r: i32| (s.0 - cx).pow(2) + (s.1 - cy).pow(2) > r * r;
        self.squares.retain(|s, _| !far(s, OUT + 1));
        for k in (0..self.all.len()).rev() {
            let a = &self.all[k];
            let keep = Some(k) == self.ridden || Some(k) == self.hers || a.square.is_none_or(|s| !far(&s, OUT + 1)) && a.fallen.is_none_or(|t| t < 90.0);
            if !keep {
                self.all.swap_remove(k);
                let last = self.all.len();
                for w in [&mut self.ridden, &mut self.hers] {
                    if *w == Some(last) {
                        *w = Some(k);
                    }
                }
            }
        }
        // (one new square a frame)
        let fresh = (-OUT..=OUT).flat_map(|j| (-OUT..=OUT).map(move |i| (cx + i, cy + j))).filter(|s| !far(s, OUT) && !self.squares.contains_key(s)).min_by_key(|s| (s.0 - cx).pow(2) + (s.1 - cy).pow(2));
        let Some(s) = fresh else { return };
        self.squares.insert(s, ());
        if self.breeds.is_empty() {
            return;
        }
        let key = (s.0 as i64 * 7919 + s.1 as i64 * 104_729).unsigned_abs() as usize;
        // something soaring over this square
        if rnd(key, 60) < 0.055 {
            let kinds: Vec<_> = LIVES.iter().filter(|l| l.1 == Sky).filter_map(|l| Some((self.kind(l.0)?, l))).collect();
            let high = rnd(key, 61) < 0.35;
            if let Some((k, l)) = kinds.into_iter().find(|(_, l)| (l.0 == "eagle") == high) {
                let mid = Vec3::new((s.0 as f32 + 0.5) * SQUARE, (s.1 as f32 + 0.5) * SQUARE, 0.0);
                for i in 0..l.2[0] + (rnd(key, 62) * (l.2[1] - l.2[0] + 1) as f32) as u32 {
                    let up = 26.0 + 26.0 * rnd(key + i as usize, 63);
                    let round = 16.0 + 16.0 * rnd(key + i as usize, 64);
                    let a = rnd(key + i as usize, 65) * 6.28;
                    let e = self.add(k, (mid + Vec3::new(a.cos(), a.sin(), 0.0) * round).truncate().extend(g.stand(mid.x as f64, mid.y as f64) + up), a + 1.57, l.4, l.5);
                    (self.all[e].square, self.all[e].home) = (Some(s), mid);
                    self.all[e].air = Some(Air { to: mid, round, way: if rnd(key, 66) < 0.5 { 1.0 } else { -1.0 }, up, t: a });
                }
            }
        }
        for herd in 0..5u64 {
            let mid = Vec3::new((s.0 as f32 + 0.15 + 0.7 * rnd(key, 1 + herd * 9)) * SQUARE, (s.1 as f32 + 0.15 + 0.7 * rnd(key, 2 + herd * 9)) * SQUARE, 0.0);
            let Some(home) = place(g, mid) else { continue };
            let z = g.stand(mid.x as f64, mid.y as f64) as f64 + Land::drop(mid.x as f64, mid.y as f64);
            let cold = g.lk.northern || z > g.lk.snow_line - 60.0;
            let wet = home == Water;
            // (swans and ducks keep to the shore; out at sea there are only shoals)
            let out = wet && g.land.sea_there(mid.x as f64, mid.y as f64).is_some_and(|(_, off)| off > 200.0);
            let sown = home == Field && crop(g, mid);
            let lives: Vec<_> = LIVES.iter().filter(|l| l.1 == home && suits(l.0, &g.lk, cold)).filter(|l| !sown || matches!(l.0, "mouse" | "crow" | "hare" | "pigeon")).filter(|l| !out || l.0 == "salmon").filter_map(|l| Some((self.kind(l.0)?, l))).collect();
            // (some squares have nothing living in them)
            let whole: f32 = lives.iter().map(|l| l.1 .3).sum::<f32>();
            let mut roll = rnd(key, 3 + herd * 9) * whole.max(match home { Field => 2.2, Town => 2.0, _ => 3.0 });
            let Some((k, l)) = lives.into_iter().find(|l| { roll -= l.1 .3; roll < 0.0 }) else { continue };
            let n = l.2[0] + (rnd(key, 4 + herd * 9) * (l.2[1] - l.2[0] + 1) as f32) as u32;
            let wide = 1.6 + self.breeds[k].speeds()[0] * 1.6;
            for i in 0..n {
                let (a, r) = (i as f32 * 2.4 + rnd(key, 5) * 6.0, wide * (i as f32).sqrt() * (0.8 + 0.5 * rnd(key + i as usize, 6)));
                let q = mid + Vec3::new(a.cos(), a.sin(), 0.0) * r;
                if if wet { !afloat(g, q) } else { !open(g, q) } {
                    continue;
                }
                let e = self.add(k, q.truncate().extend(g.stand(q.x as f64, q.y as f64)), rnd(key + i as usize, 7) * 6.28, l.4, l.5);
                self.all[e].square = Some(s);
                self.all[e].c.size = 0.92 + 0.16 * rnd(key + i as usize, 8);
                self.all[e].wet = wet;
                if wet {
                    self.all[e].c.at.z = top(g, q).unwrap_or(q.z) - self.breeds[k].waterline;
                    self.all[e].home = mid;
                }
                // (beasts of burden stand where they were left, in their harness)
                if home == Town && matches!(l.0, "mule" | "draft-horse" | "ox" | "camel") {
                    (self.all[e].c.tack, self.all[e].wait) = (true, 1e9);
                }
            }
        }
    }

    /// The one near enough to get on (not one that shies away).
    pub fn mountable(&self, at: Vec3) -> Option<usize> {
        self.all.iter().enumerate().filter(|(_, a)| a.c.tack && a.square.is_none() && a.fallen.is_none() && a.c.at.distance(at) < 2.6).min_by(|a, b| a.1.c.at.distance(at).total_cmp(&b.1.c.at.distance(at))).map(|a| a.0)
    }

    pub fn at(&self, k: usize) -> (&Creature, &Breed) {
        (&self.all[k].c, &self.breeds[self.all[k].breed])
    }

    pub fn mount(&mut self, k: usize) {
        (self.ridden, self.hers, self.called) = (Some(k), Some(k), false);
        self.all[k].c.graze(false);
    }

    pub fn leave(&mut self) {
        if let Some(k) = self.ridden.take() {
            let a = &mut self.all[k];
            (a.home, a.wait, a.to) = (a.c.at, 1e9, None);
            a.c.swim(false);
        }
    }

    /// Her horse comes to her, from wherever it is: out of sight, it's already on its way.
    pub fn whistle(&mut self, at: Vec3, behind: Vec3, g: &Grower) -> bool {
        let Some(k) = self.hers.filter(|_| self.ridden.is_none()) else { return false };
        let a = &mut self.all[k];
        if a.fallen.is_some() {
            return false;
        }
        if a.c.at.distance(at) > 70.0 {
            let spot = (0..60).map(|i| { let t = (i as f32 * 0.21) * if i % 2 == 0 { 1.0 } else { -1.0 }; let w = Vec3::new(behind.x * t.cos() - behind.y * t.sin(), behind.x * t.sin() + behind.y * t.cos(), 0.0); at + w * (52.0 - (i / 6) as f32 * 4.0) }).find(|q| open(g, *q));
            if let Some(q) = spot {
                a.c.at = q.truncate().extend(g.stand(q.x as f64, q.y as f64));
            }
        }
        self.called = true;
        true
    }

    /// The ridden one, put where its rider has steered it.
    #[allow(clippy::too_many_arguments)]
    pub fn steer(&mut self, at: Vec3, yaw: f32, speed: f32, swims: bool, jumps: bool, grounded: bool, g: &Grower, dt: f32) {
        let Some(k) = self.ridden else { return };
        let a = &mut self.all[k];
        let b = &self.breeds[a.breed];
        (a.c.at, a.c.yaw, a.c.speed) = (at, yaw, speed);
        a.c.swim(swims);
        if jumps {
            a.c.once(b, "Jump");
        }
        a.grounded = grounded;
        a.c.pitch += (if grounded && !swims { slope(g, at, yaw) } else { 0.0 } - a.c.pitch) * (1.0 - (-dt * 7.0).exp());
        a.c.step(b, dt);
    }

    /// The ridden one is hurt: it rears if it's standing.
    pub fn startle(&mut self) {
        if let Some(k) = self.ridden {
            let a = &mut self.all[k];
            if a.c.speed < 1.0 && !matches!(a.c.doing(), Doing::Once(_)) {
                a.c.once(&self.breeds[a.breed], "Rear");
            }
        }
    }

    pub fn step(&mut self, dt: f32, hero: Option<Vec3>, eye: Vec3, g: &Grower, solid: Option<&Physics>) {
        self.settle(eye, g);
        let (ridden, hers, called) = (self.ridden, self.hers, self.called);
        let stands: Vec<(Vec3, f32)> = self.all.iter().map(|a| (a.c.at, if a.fallen.is_some() || a.air.is_some() { 0.0 } else { self.breeds[a.breed].speeds()[0].min(1.6) * 0.55 * a.c.size })).collect();
        for (k, a) in self.all.iter_mut().enumerate() {
            if Some(k) == ridden {
                continue;
            }
            // (far off they move by jumps too small to see from there)
            let off = a.c.at.distance(eye);
            a.late += dt;
            if a.air.is_none() && (off > 110.0 && a.late < 0.07 || off > 200.0 && a.late < 0.2) {
                continue;
            }
            let dt = std::mem::take(&mut a.late).min(0.25);
            let b = &self.breeds[a.breed];
            a.bit += dt;
            if let Some(t) = &mut a.fallen {
                *t += dt;
                a.c.speed = 0.0;
                // (one shot out of the air comes down)
                let z = top(g, a.c.at).map_or(-1e9, |t| t - b.waterline).max(g.stand(a.c.at.x as f64, a.c.at.y as f64));
                a.c.at.z = (a.c.at.z - dt * 9.0).max(z.min(a.c.at.z));
                a.c.step(b, dt);
                continue;
            }
            if a.air.is_some() {
                wing(a, b, g, dt, k);
                continue;
            }
            let [walk, trot, gallop] = b.speeds();
            let me = a.c.at;
            let toward = hero.map(|h| (h - me).truncate());
            let near = toward.map_or(999.0, |d| d.length());
            let mut want = 0.0;
            let mut way = None;
            // off it goes, if it has wings to go on
            let bolts = match a.nature { Shy(d) => near < if a.wet { d * 0.45 } else { d }, _ => a.angry && near < 12.0 };
            if bolts && b.flies().is_some() && !matches!(b.name.as_str(), "chicken" | "rooster" | "turkey") {
                self.seed += 1;
                let q = |s: u64| rnd(self.seed, s);
                let from = toward.map_or(0.0, |d| (-d.y).atan2(-d.x));
                let to = (0..12u64).map(|i| { let (t, r) = (from + (q(20 + i) - 0.5) * (1.2 + i as f32 * 0.35), 26.0 + 34.0 * q(40 + i)); me + Vec3::new(t.cos(), t.sin(), 0.0) * r }).find(|p| if a.wet { afloat(g, *p) } else { open(g, *p) });
                if let Some(to) = to {
                    a.air = Some(Air { to, round: 0.0, way: 1.0, up: 4.0 + 7.0 * q(60), t: 0.0 });
                    (a.home, a.to, a.wait, a.angry) = (to, None, 2.0 + 5.0 * q(61), false);
                    if a.wet {
                        self.splashes.push((me + Vec3::Z * b.waterline, 0.5));
                    }
                    continue;
                }
            }
            if called && Some(k) == hers {
                if near < 2.4 {
                    self.called = false;
                    (a.home, a.wait, a.to) = (me, 1e9, None);
                } else {
                    way = toward;
                    want = if near > 14.0 { gallop } else if near > 5.0 { trot } else { walk };
                }
            } else {
                let afraid = match a.nature {
                    Shy(d) => near < d || a.angry && near < 45.0,
                    Mild => a.angry && near < 25.0,
                    Tame => a.angry && near < 18.0,
                    Fierce(_) => a.health < a.max * 0.25 && near < 30.0,
                };
                if let Fierce(d) = a.nature {
                    a.angry |= near < d;
                    a.angry &= near < d * 3.0 + 12.0 && me.distance(a.home) < 90.0;
                }
                let bites = matches!(a.nature, Fierce(_)) && a.angry && !afraid;
                if a.wait > 1e8 && !a.angry {
                    // (tied up, or told to stay)
                } else if afraid {
                    way = toward.map(|d| -d);
                    want = gallop.min(if a.angry || !matches!(a.nature, Mild | Tame) { gallop } else { trot });
                    (a.to, a.wait) = (None, 1.0 + rnd(k, 12) * 2.0);
                    a.home = me;
                } else if bites {
                    let reach = 0.75 + walk * 0.35;
                    way = toward;
                    if near > reach {
                        want = if near > 3.5 { gallop * 0.8 } else { trot };
                    } else if a.bit > 1.7 {
                        a.bit = 0.0;
                        a.c.once(b, "Attack");
                    }
                    if a.bit > 0.35 && a.bit - dt <= 0.35 && near < reach + 0.7 {
                        self.bites.push(Bite { harm: 3.0 + a.max * 0.09, from: me, brings: None });
                    }
                } else if let Some(to) = a.to {
                    let d = (to - me).truncate();
                    a.wait -= dt;
                    if d.length() < 0.6 || a.wait < 0.0 {
                        (a.to, a.wait) = (None, 5.0 + rnd(self.seed + k, 13) * 16.0);
                    } else {
                        (way, want) = (Some(d), a.pace);
                    }
                } else {
                    a.wait -= dt;
                    if a.wait < 0.0 {
                        self.seed += 1;
                        let q = |s: u64| rnd(self.seed, s);
                        let reach = if a.nature == Tame { 14.0 } else { 4.0 + walk * 4.0 };
                        a.to = Some(a.home + Vec3::new(q(14) - 0.5, q(15) - 0.5, 0.0) * 2.0 * reach);
                        a.wait = 14.0;
                        a.pace = if a.nature == Tame && q(16) < 0.35 { trot } else { walk };
                    }
                }
                a.c.graze(want == 0.0 && (a.nature != Tame) && (a.wait > 1e8 || a.wait > 2.0) && (me.x * 3.7 + me.y).rem_euclid(1.0) + (a.wait * 0.09).sin() * 0.4 > 0.3 && !a.c.tack);
            }
            // round whatever's in the way
            a.looked -= dt;
            a.around.1 -= dt;
            if let Some(w) = way {
                let ang = w.y.atan2(w.x);
                if a.looked < 0.0 && off < 90.0 {
                    a.looked = 0.22;
                    let from = me + Vec3::Z * 0.55;
                    let ahead = 1.2 + want.max(1.0) * 0.45;
                    let clear = |t: f32| { let d = Vec3::new((ang + t).cos(), (ang + t).sin(), 0.0); solid.and_then(|p| p.ray_past(from, d + Vec3::Z * a.c.pitch.tan().max(0.0), ahead, &[])).is_none() && if a.wet { afloat(g, me + d * ahead.min(3.0)) } else { open(g, me + d * ahead.min(3.0)) } };
                    if a.around.1 < 0.0 || !clear(a.around.0) {
                        let round = [0.0f32, 0.5, -0.5, 1.0, -1.0, 1.6, -1.6, 2.4, -2.4].into_iter().find(|t| clear(*t));
                        a.around = (round.unwrap_or(std::f32::consts::PI), if round == Some(0.0) { 0.0 } else { 0.9 });
                        if round.is_none() {
                            (a.to, want) = (None, 0.0);
                        }
                    }
                }
                let ang = ang + a.around.0;
                let turn = (ang - a.c.yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
                let quick = 5.5 / (1.0 + a.c.speed * 0.16) / (0.6 + walk * 0.4);
                a.c.yaw += turn.clamp(-quick * dt, quick * dt);
                // (it slows to turn about)
                want *= (1.0 - (turn.abs() - 0.5).max(0.0) * 0.45).max(0.25);
            }
            a.c.speed += (want - a.c.speed) * (1.0 - (-dt * if want > a.c.speed { 2.8 } else { 5.0 }).exp());
            if want == 0.0 && a.c.speed < 0.08 {
                a.c.speed = 0.0;
            }
            let mut go = Vec3::new(a.c.yaw.cos(), a.c.yaw.sin(), 0.0) * a.c.speed + a.push;
            a.push *= (-dt * 6.0).exp();
            // (not through one another)
            for (i, (q, r)) in stands.iter().enumerate() {
                let d = (me - *q).truncate();
                let room = r + stands[k].1;
                if i != k && *r > 0.0 && d.length_squared() < room * room {
                    go += (d.normalize_or(Vec2::X) * (room - d.length()) * 3.0).extend(0.0);
                }
            }
            let next = me + go * dt;
            let z = g.stand(next.x as f64, next.y as f64);
            let top = g.land.water_level_near(next.x as f64, next.y as f64).map(|l| (l - Land::drop(next.x as f64, next.y as f64)) as f32).filter(|t| t - z > if b.waterline > 0.0 && !b.ridden() { b.waterline * 1.1 } else { 1.1 });
            if b.fish {
                // under the top of it, each at its own depth; now and then one jumps
                let surface = top.unwrap_or(z + 0.4);
                let leaps = matches!(a.c.doing(), Doing::Once(_));
                if !leaps && off < 60.0 && rnd(self.seed + k, (a.wait * 50.0) as u64) < dt * 0.02 && surface - z > 1.4 && a.c.once(b, "Jump") {
                    self.seed += 1;
                    a.c.speed = a.c.speed.max(1.6);
                    self.splashes.push((next.truncate().extend(surface), 1.0));
                }
                let deep = if leaps { surface } else { (surface - b.waterline - 0.25 - 0.9 * rnd(k, 71)).max(z + 0.12).min(surface - b.waterline) };
                a.c.at = next.truncate().extend(me.z + (deep - me.z) * (1.0 - (-dt * if leaps { 20.0 } else { 3.0 }).exp()));
                a.c.step(b, dt);
                continue;
            }
            a.c.swim(top.is_some());
            let sits = if b.ridden() || b.waterline == 0.0 { 0.35 + 0.62 * walk.min(1.75) } else { b.waterline * a.c.size };
            let floor = top.map_or(z, |t| (t - sits).max(z));
            a.c.at = next.truncate().extend(me.z + (floor - me.z) * (1.0 - (-dt * 14.0).exp()));
            a.c.pitch += (if top.is_some() || walk < 0.7 { 0.0 } else { slope(g, a.c.at, a.c.yaw) } - a.c.pitch) * (1.0 - (-dt * 6.0).exp());
            a.c.step(b, dt);
        }
    }

    /// Out from under her feet: she doesn't walk through them.
    pub fn push_out(&self, at: Vec3) -> Vec3 {
        let mut out = Vec2::ZERO;
        for (k, a) in self.all.iter().enumerate().filter(|(k, a)| Some(*k) != self.ridden && a.fallen.is_none()) {
            let _ = k;
            let long = (self.breeds[a.breed].speeds()[0] * 0.55 * a.c.size).min(1.0);
            let along = Vec2::new(a.c.yaw.cos(), a.c.yaw.sin());
            let d = (at - a.c.at).truncate();
            // (long rather than round: the nearest point of its back to her)
            let d = d - along * d.dot(along).clamp(-long * 0.8, long * 0.8);
            let room = 0.25 + long * 0.42;
            if d.length() < room && (a.c.at.z - at.z).abs() < 1.8 {
                out += d.normalize_or(along.perp()) * (room - d.length());
            }
        }
        out.extend(0.0)
    }

    pub fn strike(&mut self, at: Vec3, yaw: f32, reach: f32, half: f32, harm: f32) -> Vec<Struck> {
        let ahead = Vec2::new(yaw.cos(), yaw.sin());
        let mut out = Vec::new();
        for (k, a) in self.all.iter_mut().enumerate() {
            // (never her own horse, nor one that's saddled)
            if Some(k) == self.ridden || a.c.tack || a.fallen.is_some() {
                continue;
            }
            let way = (a.c.at - at).truncate();
            let b = &self.breeds[a.breed];
            let body = b.speeds()[0].min(1.8) * 0.4;
            if way.length() > reach + body || (a.c.at.z - at.z).abs() > 2.4 || way.length() > body + 0.4 && way.angle_to(ahead).abs() > half {
                continue;
            }
            a.health -= harm;
            a.angry = true;
            a.push = way.normalize_or(ahead).extend(0.0) * 2.4;
            let fell = a.health <= 0.0;
            if fell {
                a.fallen = Some(0.0);
            }
            a.c.once(b, if fell { "Death" } else { "Hit" });
            out.push(Struck { at: a.c.at + Vec3::Z * 0.6, harm, fell, stage: 1, worst: false, name: String::new() });
        }
        out
    }

    pub fn draw(&self, eye: Vec3, target: Vec3, out: &mut Vec<SkinnedObject>) {
        let look = (target - eye).normalize_or(Vec3::X);
        for a in &self.all {
            let d = a.c.at - eye;
            let far = d.length();
            // (behind the camera, or too small to see from there)
            if far > 14.0 && d.dot(look) < far * 0.1 || far > 60.0 + 170.0 * self.breeds[a.breed].speeds()[0].min(1.6) + if a.air.is_some() { 160.0 } else { 0.0 } {
                continue;
            }
            a.c.draw(&self.breeds[a.breed], out);
        }
    }

    pub fn count(&self) -> usize {
        self.all.len()
    }
}

/// One on the wing, a step on: round and round, or over to where it's going and down.
fn wing(a: &mut Animal, b: &Breed, g: &Grower, dt: f32, k: usize) {
    let Some(air) = &mut a.air else { return };
    air.t += dt;
    let fast = b.flies().unwrap_or(9.0) * 0.72;
    let me = a.c.at;
    let d = (air.to - me).truncate();
    let far = d.length();
    let under = g.stand(me.x as f64, me.y as f64).max(top(g, me).unwrap_or(-1e9));
    let (ang, want, high, quick) = if air.round > 0.0 {
        // along the ring, leaning in when it's wide of it
        let out = ((far - air.round) / air.round).clamp(-0.8, 0.8);
        (d.y.atan2(d.x) - air.way * (1.57 - out), fast, under + air.up + (air.t * 0.21).sin() * 4.0, 0.9)
    } else {
        let end = if a.wet { top(g, air.to).unwrap_or(under) - b.waterline } else { g.stand(air.to.x as f64, air.to.y as f64) };
        (d.y.atan2(d.x), fast.min(1.2 + far * 0.9), (end + far * 0.55).min(under + air.up).max(end), 2.6 + 14.0 / (far + 0.5))
    };
    let turn = (ang - a.c.yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
    a.c.yaw += turn.clamp(-quick * dt, quick * dt);
    a.c.speed += (want - a.c.speed) * (1.0 - (-dt * 3.0).exp());
    let climb = ((high - me.z) * 1.8).clamp(-a.c.speed.max(1.5) * 0.7, a.c.speed.max(2.0) * 0.7);
    a.c.at = me + Vec3::new(a.c.yaw.cos(), a.c.yaw.sin(), 0.0) * a.c.speed * dt + Vec3::Z * climb * dt;
    a.c.pitch += ((climb / a.c.speed.max(2.0)).atan() * 0.6 - a.c.pitch) * (1.0 - (-dt * 4.0).exp());
    let beats = if air.round > 0.0 { (air.t * 0.45 + k as f32).sin() > 0.72 } else { climb > -1.5 || far < 4.0 };
    a.c.fly(Some(!beats));
    if air.round == 0.0 && (far < 0.9 && (a.c.at.z - high).abs() < 0.5 || air.t > 25.0) {
        (a.air, a.c.speed) = (None, 0.0);
        a.c.fly(None);
    }
    a.c.step(b, dt);
}

/// The top of the water at a spot, if there's any over the ground (and it's water, not lava).
fn top(g: &Grower, q: Vec3) -> Option<f32> {
    let (x, y) = (q.x as f64, q.y as f64);
    g.land.water_level_near(x, y).map(|l| (l - Land::drop(x, y)) as f32).filter(|t| *t > g.stand(x, y) + 0.05)
}

/// Water deep enough to swim in.
fn afloat(g: &Grower, q: Vec3) -> bool {
    top(g, q).is_some_and(|t| t - g.stand(q.x as f64, q.y as f64) > 0.9) && q.x.abs() < g.half as f32 - 60.0 && q.y.abs() < g.half as f32 - 60.0 && !g.land.molten(q.x as f64, q.y as f64)
}

/// How the ground rises ahead (radians), over a body's length.
fn slope(g: &Grower, at: Vec3, yaw: f32) -> f32 {
    let (c, s) = ((yaw.cos() * 0.8) as f64, (yaw.sin() * 0.8) as f64);
    let (x, y) = (at.x as f64, at.y as f64);
    ((g.stand(x + c, y + s) - g.stand(x - c, y - s)) / 1.6).atan().clamp(-0.6, 0.6)
}

/// Dry ground with nothing built on it.
fn open(g: &Grower, q: Vec3) -> bool {
    let (x, y) = (q.x as f64, q.y as f64);
    let k = |x: f64, y: f64| ((x / 2.0).floor() as i64, (y / 2.0).floor() as i64);
    !g.occupied.contains(&k(x, y)) && x.abs() < g.half - 60.0 && y.abs() < g.half - 60.0 && g.land.water_level_near(x, y).is_none_or(|l| (l - Land::drop(x, y)) as f32 <= g.stand(x, y) + 0.15) && g.land.lava_heat(x, y) < 0.1
}

/// Whether something's growing there that nobody lets a cow into.
fn crop(g: &Grower, q: Vec3) -> bool {
    let mut w = g.ground.base_weights(q.x as f64, q.y as f64);
    g.ground.cover(q.x as f64, q.y as f64, &mut w);
    w[crate::WHEAT] + w[crate::CROP] > 0.4
}

/// What kind of place this is for an animal (none: water, a building, a cliff).
fn place(g: &Grower, q: Vec3) -> Option<Home> {
    if afloat(g, q) {
        return Some(Water);
    }
    if !open(g, q) {
        return None;
    }
    let (x, y) = (q.x as f64, q.y as f64);
    let steep = [(4.0, 0.0), (0.0, 4.0)].iter().map(|(a, b)| (g.stand(x + a, y + b) - g.stand(x - a, y - b)).abs() / 8.0).fold(0.0f32, f32::max);
    if g.land.towns.iter().any(|t| ((x - t.at[0] * FT).powi(2) + (y - t.at[1] * FT).powi(2)).sqrt() < t.radius * FT) {
        return Some(Town);
    }
    if steep > 0.75 {
        return None;
    }
    if (0..6).any(|i| { let a = i as f32 * 1.047; afloat(g, q + Vec3::new(a.cos(), a.sin(), 0.0) * 9.0) }) {
        return Some(Shore);
    }
    let cover = g.land.cover.as_ref().and_then(|c| Some((c, c.idx(x, y)?)));
    Some(match cover {
        Some((c, i)) if c.wood[i] > 0 => Wood,
        Some((c, i)) if c.field[i] > 0 => Field,
        _ if steep > 0.42 => High,
        _ => Meadow,
    })
}
