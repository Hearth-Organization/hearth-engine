//! What she can carry, hold and put on: weapons, shields, clothes and armour by their designs (`hearth_charmaker` makes
//! some eighty thousand weapons alone), trinkets, food. Each design's name, worth and strength come from its number, so the
//! same sword is the same sword everywhere.

use crate::arms::Edge;
use serde::{Deserialize, Serialize};

/// Where a thing goes, in the order the bag shows them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Spot { Main, Off, Head, Body, Hands, Back, Legs, Feet, Neck, Ring }

impl Spot {
    pub const ALL: [Spot; 10] = [Spot::Main, Spot::Off, Spot::Head, Spot::Body, Spot::Hands, Spot::Back, Spot::Legs, Spot::Feet, Spot::Neck, Spot::Ring];
    pub fn says(self) -> &'static str { match self { Spot::Main => "Main hand", Spot::Off => "Off hand", Spot::Head => "Head", Spot::Body => "Body", Spot::Hands => "Hands", Spot::Back => "Back", Spot::Legs => "Legs", Spot::Feet => "Feet", Spot::Neck => "Neck", Spot::Ring => "Ring" } }
    pub fn icon(self) -> &'static str { match self { Spot::Main => "slash", Spot::Off => "shield", Spot::Head => "helm", Spot::Body => "chest", Spot::Hands => "glove", Spot::Back => "cloak", Spot::Legs => "legs", Spot::Feet => "boots", Spot::Neck => "neck", Spot::Ring => "ring" } }
}

/// One thing in the bag (or some of the same).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Thing {
    pub design: String,
    /// 0 common, 1 fine, 2 rare, 3 epic, 4 legendary.
    #[serde(default)]
    pub grade: u8,
    #[serde(default = "one")]
    pub n: u32,
    /// Being worn or held.
    #[serde(default)]
    pub on: bool,
}

fn one() -> u32 { 1 }

pub const GRADES: [&str; 5] = ["Common", "Fine", "Rare", "Epic", "Legendary"];
const MIGHT: [f32; 5] = [1.0, 1.18, 1.42, 1.75, 2.2];

/// Her own coat, as she was made; and the katana she sets out with.
pub const OWN: &str = "own-coat";
pub const FIRST_BLADE: &str = "first-katana";

/// What the great weapons do besides (only epic and legendary ones).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gift { Bursts, Drinks, Light, Keen, Wind, Cornered }

impl Gift {
    pub fn says(self) -> &'static str {
        match self {
            Gift::Bursts => "The third blow bursts and strikes everything round you.",
            Gift::Drinks => "Gives you back a little health with every hit.",
            Gift::Light => "Your moves take half the breath.",
            Gift::Keen => "Every sixth hit lands twice as hard.",
            Gift::Wind => "Beating a foe gives you your breath back.",
            Gift::Cornered => "Strikes harder the lower your health.",
        }
    }
}

/// A trinket: its name, how fine, what it says it does, and that (harm, defence, breath, health a second, pace; as shares).
pub struct Trinket { pub id: &'static str, pub name: &'static str, pub grade: u8, pub says: &'static str, pub harm: f32, pub guard: f32, pub breath: f32, pub heals: f32, pub pace: f32 }

const PLAIN: Trinket = Trinket { id: "", name: "", grade: 1, says: "", harm: 0.0, guard: 0.0, breath: 0.0, heals: 0.0, pace: 0.0 };
pub const TRINKETS: [Trinket; 12] = [
    Trinket { id: "ring-embers", name: "Ring of Embers", grade: 3, says: "Your blows do 12% more.", harm: 0.12, ..PLAIN },
    Trinket { id: "ring-oak", name: "Oakheart Ring", grade: 1, says: "Blows on you do less: 14 more defense.", guard: 14.0, ..PLAIN },
    Trinket { id: "ring-gull", name: "Gull-Feather Ring", grade: 1, says: "Your breath comes back 25% faster.", breath: 0.25, ..PLAIN },
    Trinket { id: "ring-spring", name: "Ring of the Quiet Spring", grade: 2, says: "Heals you slowly, all the time.", heals: 0.004, ..PLAIN },
    Trinket { id: "ring-road", name: "Milestone Ring", grade: 2, says: "You go 6% faster.", pace: 0.06, ..PLAIN },
    Trinket { id: "ring-king", name: "The Barrow King's Ring", grade: 4, says: "Your blows do 18% more, and your breath comes back slower.", harm: 0.18, breath: -0.15, ..PLAIN },
    Trinket { id: "charm-wolf", name: "Wolf-Tooth Charm", grade: 2, says: "Your blows do 8% more.", harm: 0.08, ..PLAIN },
    Trinket { id: "charm-owl", name: "Owl-Post Feather", grade: 1, says: "Your breath comes back 20% faster.", breath: 0.20, ..PLAIN },
    Trinket { id: "charm-bell", name: "Orlan's Little Bell", grade: 2, says: "Blows on you do less: 20 more defense.", guard: 20.0, ..PLAIN },
    Trinket { id: "charm-moss", name: "Moss Locket", grade: 1, says: "Heals you very slowly, all the time.", heals: 0.0025, ..PLAIN },
    Trinket { id: "charm-star", name: "Fallen Star on a String", grade: 3, says: "Your blows do 6% more and you go 5% faster.", harm: 0.06, pace: 0.05, ..PLAIN },
    Trinket { id: "charm-turnip", name: "Sale-Day Turnip", grade: 4, says: "One hit in twenty does ten times as much. It's still a turnip.", ..PLAIN },
];

/// A kind of weapon: its name to say, its harm, how quick (1: the katana), how much further it reaches (metres), pounds.
struct Kind { id: &'static str, one: &'static str, harm: f32, quick: f32, reach: f32, lb: f32 }
const WEAPONS: [Kind; 14] = [
    Kind { id: "swords", one: "longsword", harm: 15.0, quick: 1.0, reach: 0.05, lb: 3.0 },
    Kind { id: "sabres", one: "saber", harm: 13.5, quick: 1.10, reach: 0.0, lb: 2.6 },
    Kind { id: "daggers", one: "dagger", harm: 9.5, quick: 1.38, reach: -0.45, lb: 1.0 },
    Kind { id: "rapiers", one: "rapier", harm: 11.5, quick: 1.24, reach: 0.15, lb: 2.2 },
    Kind { id: "greatswords", one: "greatsword", harm: 22.0, quick: 0.78, reach: 0.5, lb: 7.0 },
    Kind { id: "axes", one: "axe", harm: 16.5, quick: 0.93, reach: -0.1, lb: 3.5 },
    Kind { id: "greataxes", one: "greataxe", harm: 24.0, quick: 0.74, reach: 0.4, lb: 8.0 },
    Kind { id: "maces", one: "mace", harm: 16.0, quick: 0.94, reach: -0.1, lb: 4.0 },
    Kind { id: "hammers", one: "warhammer", harm: 25.0, quick: 0.72, reach: 0.35, lb: 9.0 },
    Kind { id: "spears", one: "spear", harm: 14.5, quick: 1.0, reach: 0.7, lb: 4.0 },
    Kind { id: "halberds", one: "halberd", harm: 20.0, quick: 0.82, reach: 0.75, lb: 7.0 },
    Kind { id: "tridents", one: "trident", harm: 16.0, quick: 0.94, reach: 0.65, lb: 5.0 },
    Kind { id: "glaives", one: "glaive", harm: 18.5, quick: 0.87, reach: 0.75, lb: 6.0 },
    Kind { id: "staffs", one: "staff", harm: 11.0, quick: 1.08, reach: 0.45, lb: 3.0 },
];

/// Clothes and armour: the kind, where it goes, what to call one, its defence, pounds.
const WORN: [(&str, Spot, &str, f32, f32); 17] = [
    ("shields", Spot::Off, "shield", 24.0, 7.0), ("hats", Spot::Head, "hat", 3.0, 0.5), ("helms", Spot::Head, "helm", 16.0, 4.0),
    ("shirt", Spot::Body, "shirt", 4.0, 1.0), ("blouses", Spot::Body, "blouse", 4.0, 1.0), ("tunics", Spot::Body, "tunic", 6.0, 1.5), ("jackets", Spot::Body, "doublet", 9.0, 2.5), ("wraps", Spot::Body, "wrap jacket", 7.0, 2.0),
    ("dresses", Spot::Body, "dress", 6.0, 2.5), ("robes", Spot::Body, "robe", 8.0, 3.0), ("mail", Spot::Body, "mail shirt", 26.0, 14.0), ("cuirass", Spot::Body, "cuirass", 38.0, 22.0),
    ("vambraces", Spot::Hands, "bracers", 10.0, 2.5), ("cloaks", Spot::Back, "cloak", 5.0, 2.0), ("pants", Spot::Legs, "trousers", 4.0, 1.5), ("skirts", Spot::Legs, "skirt", 4.0, 1.5),
    ("boots", Spot::Feet, "boots", 5.0, 2.0),
];

fn split(design: &str) -> (&str, u32) {
    let at = design.find(|c: char| c.is_ascii_digit()).unwrap_or(design.len());
    (&design[..at], design[at..].parse().unwrap_or(0))
}

fn roll(n: u32, salt: u32) -> usize {
    let mut h = n.wrapping_mul(0x9E37_79B9) ^ salt.wrapping_mul(0x85EB_CA6B);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    (h ^ (h >> 15)) as usize
}

fn title(s: &str) -> String {
    s.split(' ').map(|w| { let mut c = w.chars(); c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default() }).collect::<Vec<_>>().join(" ")
}

impl Thing {
    pub fn new(design: impl Into<String>, grade: u8) -> Thing { Thing { design: design.into(), grade, n: 1, on: false } }

    pub fn trinket(&self) -> Option<&'static Trinket> { TRINKETS.iter().find(|t| t.id == self.design) }
    fn weapon(&self) -> Option<&'static Kind> { let k = split(if self.design == FIRST_BLADE { "sabres" } else { &self.design }).0; WEAPONS.iter().find(|w| w.id == k) }
    fn worn(&self) -> Option<&'static (&'static str, Spot, &'static str, f32, f32)> { let k = split(&self.design).0; WORN.iter().find(|w| w.0 == k) }

    pub fn spot(&self) -> Option<Spot> {
        if self.design == OWN { return Some(Spot::Body) }
        if self.weapon().is_some() { return Some(Spot::Main) }
        if let Some(t) = self.trinket() { return Some(if t.id.starts_with("ring") { Spot::Ring } else { Spot::Neck }) }
        self.worn().map(|w| w.1)
    }

    /// Held in two hands: no shield with it.
    pub fn two_handed(&self) -> bool { matches!(split(&self.design).0, "greatswords" | "greataxes" | "hammers" | "halberds" | "glaives" | "staffs") }

    pub fn is_food(&self) -> bool { self.design == "bread" }

    /// What it's called.
    pub fn name(&self) -> String {
        match self.design.as_str() { OWN => return "Star-Sailor Coat".into(), FIRST_BLADE => return "Knightmoon Katana".into(), "bread" => return "Bread".into(), _ => {} }
        if let Some(t) = self.trinket() { return t.name.into() }
        let (kind, n) = split(&self.design);
        let pick = |l: &[&'static str], salt: u32| l[roll(n ^ kind.len() as u32 * 7919, salt) % l.len()];
        let one = self.weapon().map(|w| w.one).or(self.worn().map(|w| w.2)).unwrap_or(kind);
        let soft = matches!(kind, "shirt" | "blouses" | "tunics" | "jackets" | "wraps" | "dresses" | "robes" | "hats" | "cloaks" | "pants" | "skirts" | "boots");
        match (self.grade, soft) {
            (0, false) => title(&format!("{} {one}", pick(&["iron", "old", "plain", "worn", "militia", "farmhand's", "rusty", "borrowed"], 1))),
            (0, true) => title(&format!("{} {one}", pick(&["road", "linen", "market-day", "patched", "wool", "plain", "homespun", "well-worn"], 1))),
            (1, false) => title(&format!("{} {one}", pick(&["gilded", "corsair", "ferryman's", "watchman's", "hillfolk", "riverbend", "guild", "border", "drover's", "bellfounder's"], 1))),
            (1, true) => title(&format!("{} {one}", pick(&["traveler's", "soft", "minstrel's", "blue-thread", "harvest", "ferry", "festival", "quilted", "orchard"], 1))),
            (2, false) => title(&format!("{} {one}", pick(&["frostwake", "tidecaller", "thornguard", "warden's", "rimebound", "ashwood", "stormglass", "hollow hill", "sunken bell", "greywolf"], 1))),
            (2, true) => title(&format!("{} {one}", pick(&["starlit", "wayfinder's", "court", "fox-road", "silverleaf", "nightfair", "lantern", "heron"], 1))),
            (_, true) => title(&format!("{} {one}", pick(&["moonlit", "queen's own", "dreamwoven", "last-light", "seven-star", "dawn-dyed", "nobody's"], 1))),
            // (the great ones have names, not descriptions)
            (3, _) => format!("{} {}", pick(&["Moonlit", "Hollow", "Winter's", "Ember", "Raven", "Silent", "Glass", "Wandering"], 1), pick(match kind { "shields" => &["Vow", "Wall", "Sun", "Gate"], "helms" | "cuirass" | "mail" | "vambraces" => &["Watch", "Oath", "Shell", "Promise"], "maces" | "hammers" | "staffs" => &["Toll", "Verdict", "Thunder", "Knock"], _ => &["Edge", "Song", "Tooth", "Sorrow", "Kiss", "Reply"] }, 2)),
            _ => format!("{} {}", pick(&["Oathbreaker's", "The Last King's", "Dragonwife's", "Saint Orlan's", "The Unlit", "Nobody's", "The Deep's", "Stormmother's"], 1), pick(match kind { "shields" => &["Door", "Refusal", "Morning"], "helms" | "cuirass" | "mail" | "vambraces" => &["Second Skin", "Armor", "Long Night"], "maces" | "hammers" | "staffs" => &["Bell", "Final Word", "Heartbeat"], _ => &["Dawn", "Answer", "Farewell", "Debt", "Mercy"] }, 2)),
        }
    }

    /// `Legendary greatsword`, `Fine boots`.
    pub fn sort(&self) -> String {
        let one = if self.design == OWN { "coat" } else if self.is_food() { return "Food".into() } else if let Some(t) = self.trinket() { if t.id.starts_with("ring") { "ring" } else { "charm" } } else { self.weapon().map(|w| w.one).or(self.worn().map(|w| w.2)).unwrap_or("thing") };
        format!("{} {}", GRADES[self.grade as usize % 5], if self.design == FIRST_BLADE { "katana" } else { one })
    }

    /// Its harm (the first katana: 15), a little different for each.
    pub fn attack(&self) -> f32 {
        if self.design == FIRST_BLADE { return 15.0 }
        self.weapon().map_or(0.0, |w| w.harm * MIGHT[self.grade as usize % 5] * (0.94 + 0.12 * (roll(split(&self.design).1, 5) % 100) as f32 / 100.0))
    }

    pub fn defense(&self) -> f32 {
        if self.design == OWN { return 14.0 }
        if let Some(t) = self.trinket() { return t.guard }
        self.worn().map_or(0.0, |w| w.3 * MIGHT[self.grade as usize % 5] * (0.92 + 0.16 * (roll(split(&self.design).1, 6) % 100) as f32 / 100.0))
    }

    pub fn quick(&self) -> f32 { self.weapon().map_or(1.0, |w| if self.design == FIRST_BLADE { 1.0 } else { w.quick }) }
    pub fn swing(&self) -> &'static str { match self.quick() { q if q < 0.80 => "slow", q if q < 0.96 => "steady", q if q < 1.12 => "quick", _ => "very quick" } }
    pub fn reach(&self) -> f32 { self.weapon().map_or(0.0, |w| w.reach) }
    pub fn edge(&self) -> Edge { Edge::of(split(&self.design).0) }

    pub fn pounds(&self) -> f32 {
        if self.design == OWN { return 3.0 }
        if self.is_food() { return 0.5 }
        self.weapon().map(|w| w.lb).or(self.worn().map(|w| w.4)).unwrap_or(0.1)
    }

    pub fn gift(&self) -> Option<Gift> {
        (self.grade >= 3 && self.weapon().is_some()).then(|| [Gift::Bursts, Gift::Drinks, Gift::Light, Gift::Keen, Gift::Wind, Gift::Cornered][roll(split(&self.design).1, 9) % 6])
    }

    /// Its own few words.
    pub fn says(&self) -> String {
        if self.design == OWN { return "The coat you woke up in. It still smells of the sea, and you've never seen the sea.".into() }
        if self.design == FIRST_BLADE { return "Yours. It was lying beside you.".into() }
        if self.is_food() { return "Eat it and mend a little, slowly.".into() }
        if let Some(t) = self.trinket() { return t.says.into() }
        if let Some(g) = self.gift() { return g.says().into() }
        if self.two_handed() { return "Takes both hands.".into() }
        String::new()
    }

    /// What it's worth in crowns.
    pub fn worth(&self) -> u32 {
        const UP: [f32; 5] = [1.0, 3.2, 9.0, 26.0, 80.0];
        let g = UP[self.grade as usize % 5];
        if self.is_food() { return 3 }
        if self.design == OWN || self.design == FIRST_BLADE { return 60 }
        if self.trinket().is_some() { return (40.0 * g) as u32 }
        ((self.weapon().map_or(0.0, |w| 14.0 + w.harm * 2.2) + self.worn().map_or(0.0, |w| 6.0 + w.3 * 1.9)) * g * (0.9 + 0.2 * (roll(split(&self.design).1, 8) % 100) as f32 / 100.0)).round() as u32
    }
}

/// Something found: what turns up, by luck (`luck` 0 to 1, higher finds better) and a running number.
pub fn find(seed: u32, luck: f32) -> Thing {
    let q = |s: u32| (roll(seed, 100 + s) % 10_000) as f32 / 10_000.0;
    let g = q(1) - luck * 0.35;
    let grade = if g < -0.29 { 4 } else if g < -0.18 { 3 } else if g < 0.06 { 2 } else if g < 0.38 { 1 } else { 0 };
    if q(2) < 0.10 {
        // (a ring or a charm, one of about that grade)
        let of: Vec<&Trinket> = TRINKETS.iter().filter(|t| t.grade <= grade.max(1)).collect();
        let t = of[(q(3) * of.len() as f32) as usize % of.len()];
        return Thing::new(t.id, t.grade);
    }
    let kind = if q(2) < 0.55 { WEAPONS[(q(3) * WEAPONS.len() as f32) as usize % WEAPONS.len()].id } else { WORN[(q(3) * WORN.len() as f32) as usize % WORN.len()].0 };
    make(kind, seed, grade)
}

/// One of a kind of about this grade: made of what such a grade is made of.
pub fn make(kind: &str, seed: u32, grade: u8) -> Thing {
    let fits = |n: u32| { let f = hearth_charmaker::weapons::fineness(&format!("{kind}{n}")); match grade { 0 => f < 0.35, 1 => (0.35..0.60).contains(&f), 2 => (0.60..0.80).contains(&f), _ => f >= 0.80 } };
    let armed = WEAPONS.iter().any(|w| w.id == kind) || kind == "shields";
    let n = (0..60).map(|k| (roll(seed, 200 + k) % 5000) as u32).find(|n| !armed || fits(*n)).unwrap_or(1);
    Thing::new(format!("{kind}{n}"), grade)
}

/// All that what she has on comes to.
#[derive(Clone, Debug)]
pub struct Sum { pub attack: f32, pub defense: f32, pub pace: f32, pub carrying: f32, pub harm: f32, pub breath: f32, pub heals: f32 }

/// How much she can carry (pounds) before it slows her.
pub const MOST: f32 = 80.0;

pub fn sum(bag: &[Thing], potions: u32, torches: u32) -> Sum {
    let on = || bag.iter().filter(|t| t.on);
    let main = on().find(|t| t.spot() == Some(Spot::Main));
    let of = |f: fn(&Trinket) -> f32| on().filter_map(|t| t.trinket()).map(f).sum::<f32>();
    let carrying = bag.iter().map(|t| t.pounds() * t.n as f32).sum::<f32>() + potions as f32 * 0.5 + torches as f32;
    let worn = on().map(|t| t.pounds()).sum::<f32>();
    let pace = 1.0 + of(|t| t.pace) - (worn - 14.0).max(0.0) * 0.0045;
    Sum { attack: main.map_or(6.0, |t| t.attack()) * (1.0 + of(|t| t.harm)), defense: on().map(|t| t.defense()).sum(), pace: if carrying > MOST { pace * 0.70 } else { pace }, carrying, harm: main.map_or(6.0, |t| t.attack()) / 15.0 * (1.0 + of(|t| t.harm)), breath: 1.0 + of(|t| t.breath), heals: of(|t| t.heals) }
}

/// How much of a blow gets through that much defence.
pub fn through(defense: f32) -> f32 { 100.0 / (100.0 + defense) }
