//! What she can do in a fight besides her three blows, what she has to hand, and what's come over her: four moves with the
//! blade (keys 1 to 4), potions and torches, and burning, poison, cold and the rest. What's shown of them is in `hud.rs`.

use glam::Vec3;
use hearth_game::moves::SKILLS;

/// One of her moves: what it's called, how far it reaches, how wide (radians to either side) and hard each of its blows is,
/// how long till it can be done again (seconds) and how much breath it takes.
pub struct Skill { pub name: &'static str, pub reach: f32, pub half: f32, pub harm: f32, pub wait: f32, pub breath: f32 }

pub const SKILL: [Skill; SKILLS] = [
    Skill { name: "Twin cut", reach: 2.4, half: 1.3, harm: 19.0, wait: 4.0, breath: 0.12 },
    Skill { name: "Whirl", reach: 2.9, half: std::f32::consts::PI, harm: 17.0, wait: 8.0, breath: 0.22 },
    Skill { name: "Rush", reach: 2.9, half: 0.9, harm: 36.0, wait: 7.0, breath: 0.18 },
    Skill { name: "Moonfall", reach: 3.8, half: std::f32::consts::PI, harm: 52.0, wait: 14.0, breath: 0.32 },
];

/// How a weapon does its harm; every monster takes one of them worst.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge { Cuts, Pierces, Crushes }

impl Edge {
    /// From what a weapon's called.
    pub fn of(name: &str) -> Edge {
        let n = name.to_ascii_lowercase();
        let has = |l: &[&str]| l.iter().any(|w| n.split(|c: char| !c.is_alphabetic()).any(|p| p.starts_with(w)));
        if has(&["hammer", "mace", "club", "staff", "flail", "maul", "star"]) { Edge::Crushes } else if has(&["spear", "lance", "rapier", "dagger", "pike", "trident", "bow"]) { Edge::Pierces } else { Edge::Cuts }
    }

    pub fn says(self) -> &'static str {
        match self { Edge::Cuts => "blades", Edge::Pierces => "points", Edge::Crushes => "hammers" }
    }

    /// What a monster takes worst, from what it is.
    pub fn worst(name: &str) -> Edge {
        let n = name.to_ascii_lowercase();
        let has = |l: &[&str]| l.iter().any(|w| n.split(|c: char| !c.is_alphabetic()).any(|p| p.starts_with(w)));
        if has(&["skelet", "bone", "golem", "stone", "gargoyle", "crystal", "colossus", "construct", "machine", "armor", "knight", "lich", "shell", "crab", "beetle", "scarab", "scorpion", "iron", "forge", "obsidian", "guardian", "statue"]) { Edge::Crushes }
        else if has(&["tree", "treant", "thorn", "vine", "bloom", "flower", "mushroom", "myco", "moss", "root", "zombie", "ghoul", "slime", "ooze", "spider", "arachn", "worm", "serpent", "naga", "goblin", "imp", "mummy", "rot", "corpse", "harpy", "bat"]) { Edge::Cuts }
        else { Edge::Pierces }
    }
}

/// How much more it hurts.
pub const WORST: f32 = 1.35;

/// What a monster's blow can leave behind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ill { Burning, Poisoned, Chilled, Numbed }

impl Ill {
    /// What one like this brings, if anything.
    pub fn from(name: &str) -> Option<Ill> {
        let n = name.to_ascii_lowercase();
        let has = |l: &[&str]| l.iter().any(|w| n.split(|c: char| !c.is_alphabetic()).any(|p| p.starts_with(w)));
        if has(&["fire", "flame", "ember", "ash", "lava", "magma", "cinder", "furnace", "pit", "hell", "burning"]) { Some(Ill::Burning) }
        else if has(&["ice", "frost", "rime", "snow", "yeti", "winter", "glacier"]) { Some(Ill::Chilled) }
        else if has(&["thunder", "storm", "lightning", "spark", "volt"]) { Some(Ill::Numbed) }
        else if has(&["venom", "poison", "spider", "widow", "arachn", "serpent", "naga", "scorpion", "plague", "ghoul", "rot", "myco", "toxic", "viper", "basilisk"]) { Some(Ill::Poisoned) }
        else { None }
    }
}

/// What's helping her or hurting her now, as its little picture shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Upon { Torch, Mending, Spent, Burning, Poisoned, Chilled, Numbed, Soaked }

/// How long a torch burns, and how far its light goes (its light is known by this among the others).
const TORCH: f32 = 480.0;
pub const TORCH_REACH: f32 = 17.77;
/// How much of her health a potion gives back (of 1), and over how long.
const POTION: (f32, f32) = (0.45, 2.5);

/// Seconds left of each (0: none).
#[derive(Clone, Debug, Default)]
pub struct Kit {
    pub waits: [f32; SKILLS],
    /// Why the last thing she asked for couldn't be done, and how long ago.
    pub no: (&'static str, f32),
    pub torch: f32,
    pub lit: bool,
    mending: f32,
    fed: f32,
    burning: f32,
    poisoned: f32,
    chilled: f32,
    numbed: f32,
    soaked: f32,
}

impl Kit {
    pub fn new() -> Kit { Kit { no: ("", 99.0), ..Kit::default() } }

    pub fn refuse(&mut self, why: &'static str) { self.no = (why, 0.0) }

    /// Lights one, or puts out the one she has (to light again). False when there's none to light.
    pub fn torch(&mut self, have: &mut u32) -> bool {
        if self.lit { self.lit = false; return true }
        if self.torch <= 0.0 {
            if *have == 0 { return false }
            (*have, self.torch) = (*have - 1, TORCH);
        }
        self.lit = true;
        true
    }

    /// Something eaten: a sixth of her health back, slowly.
    pub fn eat(&mut self) { self.fed = 8.0 }

    pub fn drink(&mut self) {
        self.mending = POTION.1;
        // (it clears poison too)
        self.poisoned = 0.0;
    }

    pub fn struck(&mut self, what: Ill) {
        match what {
            Ill::Burning if self.soaked <= 0.0 => self.burning = 3.5,
            Ill::Burning => {}
            Ill::Poisoned => self.poisoned = 9.0,
            Ill::Chilled => self.chilled = if self.soaked > 0.0 { 10.0 } else { 5.0 },
            Ill::Numbed => self.numbed = 4.0,
        }
    }

    /// Nothing left of any of it (up again after a fall).
    pub fn clear(&mut self) { *self = Kit { waits: self.waits, torch: self.torch, lit: self.lit, ..Kit::new() } }

    /// On by `dt`; `wet`: in water over her chest. Gives how much her health changes (of 1).
    pub fn step(&mut self, dt: f32, wet: bool) -> f32 {
        self.no.1 += dt;
        self.waits.iter_mut().for_each(|w| *w = (*w - dt).max(0.0));
        let mut gives = 0.0;
        let mut on = |t: &mut f32, rate: f32| { gives += t.min(dt) * rate; *t = (*t - dt).max(0.0) };
        on(&mut self.mending, POTION.0 / POTION.1);
        on(&mut self.fed, 0.16 / 8.0);
        on(&mut self.burning, -0.025);
        on(&mut self.poisoned, -0.012);
        on(&mut self.chilled, 0.0);
        on(&mut self.numbed, 0.0);
        on(&mut self.soaked, 0.0);
        if wet { (self.soaked, self.burning, self.lit) = (20.0, 0.0, false) }
        if self.lit { self.torch = (self.torch - dt).max(0.0); self.lit = self.torch > 0.0 }
        gives
    }

    /// How fast she goes, and how fast her breath comes back.
    pub fn pace(&self) -> f32 { if self.chilled > 0.0 { 0.72 } else { 1.0 } }
    pub fn breath(&self) -> f32 { if self.numbed > 0.0 { 0.0 } else if self.soaked > 0.0 { 0.75 } else { 1.0 } }

    pub fn upon(&self, spent: bool) -> Vec<Upon> {
        [(self.lit, Upon::Torch), (self.mending > 0.0 || self.fed > 0.0, Upon::Mending), (self.burning > 0.0, Upon::Burning), (self.poisoned > 0.0, Upon::Poisoned), (self.chilled > 0.0, Upon::Chilled), (self.numbed > 0.0, Upon::Numbed), (self.soaked > 0.0, Upon::Soaked), (spent, Upon::Spent)].into_iter().filter(|u| u.0).map(|u| u.1).collect()
    }

    /// The torch's own light, its flame at `at` (hardly seen by day: 0 night, 1 day).
    pub fn light(at: Vec3, t: f32, day: f32) -> hearth_render::PointLight {
        let flick = 1.0 + 0.07 * (t * 11.0).sin() + 0.05 * (t * 17.3 + 1.0).sin();
        hearth_render::PointLight { position: at + Vec3::Z * 0.22, color: [1.0, 0.62, 0.28], intensity: (6.5 - 5.6 * day) * flick, range: TORCH_REACH, spot: None, shadows: false, size: 0.18, along: Vec3::ZERO, across: Vec3::ZERO }
    }
}
