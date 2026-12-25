//! The monsters with a person's shape and a face of their own (orcs, goblins, kobolds, lizardfolk, skeletons, living
//! armour): they stand on the same body as everyone else with a monster's head, tail or bones on it
//! (`hearth_charmaker::beast`), so they wear what people wear. This says which parts, what build, and what each one of a
//! kind has on and in hand: no two alike, better the higher they've risen.

use super::Form;
use crate::creator::slot;
use crate::folk::Dice;

/// What a form's body is made of.
#[derive(Clone, Debug, PartialEq)]
pub struct Kin {
    /// The parts' file (`<parts>.glb`), and the build for a man's body and a woman's.
    pub parts: &'static str,
    pub man: &'static str,
    pub woman: &'static str,
    pub skin: u32,
    /// Whether there are women among them that show it.
    pub women: bool,
}

const WOMAN: &str = "height=1.10,head=0.900,neck=1.050,legs=1.100,shoulders=1.060,waist=0.950,bust=0.95";

/// Which of them a form is, if any.
pub fn kin(f: &Form) -> Option<Kin> {
    if !matches!(f.body.as_str(), "humanoid" | "small-humanoid" | "skeleton") {
        return None;
    }
    let name = f.name.to_ascii_lowercase();
    let has = |l: &[&str]| l.iter().any(|w| name.contains(w));
    let of = |parts, man, woman, skin, women| Some(Kin { parts, man, woman, skin, women });
    match f.track.as_str() {
        _ if has(&["oni", "bugbear", "ogre", "troll", "rider"]) => None,
        "Orc" | "Bloodrite" => of("orc", "height=1.10,head=0.98,neck=0.95,neck_width=1.30,legs=1.00,shoulders=1.34,chest=1.25,waist=1.20,hips=1.05,bust=0.6,muscle=1.30,arm_thickness=1.30,hands=1.20,feet=1.15,thighs=1.15", "height=1.24,head=0.95,neck=0.98,neck_width=1.15,legs=1.05,shoulders=1.24,chest=1.12,waist=1.12,hips=1.06,bust=1.0,muscle=1.25,arm_thickness=1.22,hands=1.15,feet=1.1,thighs=1.1", 0x7b8a5a, true),
        "Tribe" | "Hob" | "Hex" | "Knife" => of("goblin", "height=0.80,head=1.20,neck=0.90,legs=0.86,shoulders=1.02,chest=0.95,waist=0.95,hips=0.92,bust=0.6,arms=1.12,hands=1.25,feet=1.2,arm_thickness=0.95", WOMAN, 0x647f5e, false),
        "Tunnels" => of("kobold", "height=0.84,head=1.12,neck=0.90,neck_width=1.15,legs=0.88,shoulders=1.18,chest=1.10,waist=1.15,bust=0.6,muscle=1.2,arm_thickness=1.2,hands=1.2,feet=1.2", WOMAN, 0x76835a, false),
        "Lizard" | "Scale" => of("lizardman", "height=1.06,neck=1.10,neck_width=1.20,legs=1.04,shoulders=1.22,chest=1.10,hips=0.95,bust=0.6,muscle=1.20,arm_thickness=1.12", WOMAN, 0x54705a, false),
        "Bone" => of("skeleton", "height=1.04,bust=0.6", WOMAN, 0x6fa3a4, false),
        _ if has(&["cursed armor", "living armor", "knight shell"]) => of("living-armor", "height=1.10,head=0.96,neck=0.95,legs=1.06,shoulders=1.28,chest=1.18,waist=1.02,hips=0.96,bust=0.6", WOMAN, 0x1c1f38, false),
        _ => None,
    }
}

/// What one of them has on (names from `hearth_charmaker::garments`), in hand (`weapons/<name>.glb`), and their colours.
#[derive(Clone, Debug)]
pub struct Gear {
    pub wears: Vec<String>,
    pub weapon: &'static str,
    pub colors: Vec<(u8, u32)>,
}

/// The armour's designs that suit monsters: rough ones, and dark or rich ones for those who lead.
const ROUGH: [u32; 5] = [1, 3, 5, 12, 11];
const RICH: [u32; 3] = [18, 4, 12];
/// (cloth, second, trousers, shoes): hides, soot, old blood, moss, dust.
const DYES: [[u32; 4]; 8] = [[0x5a4632, 0x9a8868, 0x3a3630, 0x3e2c1e], [0x6c2e28, 0x40383a, 0x2e2a2c, 0x3a281c], [0x46503a, 0x6a5a3a, 0x3a322a, 0x46321f], [0x3c3a44, 0x6e2f2a, 0x2a282c, 0x30241c], [0x7a5a34, 0x3c4c40, 0x40382e, 0x4a3420], [0x34485a, 0x7e7466, 0x322e2a, 0x3a2a1e], [0x4a3a52, 0x5e5648, 0x2c2830, 0x2e221a], [0x8a8272, 0x54402c, 0x34302c, 0x40301f]];

/// Whether it's one who shoots: archers, rangers, and most of the scouts and hunters.
fn bowman(id: &str) -> bool {
    ["archer", "ranger", "scout", "hunter"].iter().any(|w| id.ends_with(w)) && !["ghoul", "shark", "yeti"].iter().any(|w| id.contains(w))
}

/// Whether a garment covers someone below the waist.
fn below(w: &str) -> bool {
    use hearth_charmaker::garments::{item, Slot};
    item(w).is_some_and(|i| matches!(i.slot, Slot::Bottom | Slot::Gown))
}

/// Under a robe to the ground: no trousers and low shoes, which would come through its back at every stride.
fn under_robes(wears: &mut Vec<String>) {
    if wears.iter().any(|w| w.starts_with("robes")) {
        wears.retain(|w| !w.starts_with("pants") && !w.starts_with("greaves"));
        for w in wears.iter_mut().filter(|w| w.starts_with("boots")) {
            *w = "boots1".into();
        }
    }
}

/// The `which`th one of a form's gear.
pub fn gear(f: &Form, k: &Kin, which: usize) -> Gear {
    let mut seed = 0xcbf2_9ce4_8422_2325u64;
    f.id.bytes().for_each(|b| seed = (seed ^ b as u64).wrapping_mul(0x100_0000_01b3));
    let d = &mut Dice::new(seed ^ (which as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let name = f.name.to_ascii_lowercase();
    let has = |l: &[&str]| l.iter().any(|w| name.contains(w));
    let mage = has(&["shaman", "seer", "witch", "priest", "speaker", "sage", "mother", "weaver", "caller", "hexer", "keeper", "mystic", "elder", "herald", "lich"]);
    let lord = !mage && has(&["captain", "boss", "chief", "lord", "king", "emperor", "champion", "general", "marshal", "commander", "blade"]);
    let soldier = !mage && !lord && has(&["warrior", "soldier", "guard", "knight", "spearmaster", "veteran", "armor", "shell", "warden", "hobgoblin"]);
    let of = |d: &mut Dice, l: &[u32]| l[(d.unit() * l.len() as f32) as usize % l.len()];
    let n = |d: &mut Dice, most: f32| 1 + (d.unit() * most) as u32;
    let bare = k.parts == "skeleton" && f.stage < 3;
    let mut wears = Vec::new();
    if mage {
        wears.extend([format!("robes{}", n(d, 30.0)), "belts4".into(), format!("boots{}", of(d, &[9, 1, 5]))]);
        if d.unit() < 0.5 {
            wears.push(format!("cloaks{}", n(d, 12.0)));
        }
    } else if lord || soldier {
        let s = of(d, if lord { &RICH } else { &ROUGH });
        wears.extend(["mail", "cuirass", "vambraces", "greaves", "belts", "boots"].iter().map(|p| format!("{p}{s}")));
        wears.push(format!("pants{s}t"));
        if lord || d.unit() < 0.75 {
            wears.push(format!("pauldrons{s}"));
        }
        if lord || d.unit() < 0.7 {
            wears.push(format!("helms{s}"));
        }
        if lord {
            wears.push(format!("cloaks{}", n(d, 12.0)));
        }
    } else {
        // raiders, brawlers, the young: a vest over a tunic, trousers, a piece or two of somebody else's armour
        if !bare {
            wears.push(format!("tunics{}", n(d, 40.0)));
            wears.push(format!("vests{}", n(d, 20.0)));
        }
        wears.push("belts4".into());
        if d.unit() < 0.7 {
            wears.extend([format!("pants{}t", n(d, 30.0)), format!("boots{}", of(d, &[9, 1, 5]))]);
        } else {
            wears.extend([format!("pants{}", n(d, 30.0)), "boots4".into()]);
        }
        let s = of(d, &ROUGH);
        for (p, often) in [("pauldrons", 0.45), ("vambraces", 0.6), ("helms", 0.3)] {
            if !bare && f.stage > 1 && d.unit() < often {
                wears.push(format!("{p}{s}"));
            }
        }
    }
    under_robes(&mut wears);
    let arms: &[&'static str] = match k.parts {
        _ if mage => &["staff"],
        "orc" if lord || has(&["berserker"]) => &["greataxe"],
        "orc" => &["axe", "cleaver", "club"],
        "goblin" if has(&["sneak", "cutthroat", "assassin", "knife", "shadow"]) => &["dagger"],
        "goblin" if lord || soldier => &["cleaver", "axe"],
        "goblin" => &["club", "dagger", "spear"],
        "kobold" => &["pick", "spear"],
        "lizardman" => &["spear"],
        _ => &["sword"],
    };
    let c = DYES[(d.unit() * DYES.len() as f32) as usize % DYES.len()];
    Gear { wears, weapon: arms[which % arms.len()], colors: vec![(slot::SKIN, k.skin), (slot::HAIR, 0x1c1814), (slot::EYES, 0xa03028), (slot::CLOTH, c[0]), (slot::SECOND, c[1]), (slot::BOTTOM, c[2]), (slot::SHOES, c[3])] }
}

/// How everyone else with a person's shape is made (`folk.json`, by the form's id): our own people's body, what makes them a
/// monster (`folk/<parts>.glb`), their colours, what they have on. One of each list for each of them.
#[derive(Clone, Debug, serde::Deserialize)]
pub struct Shaped {
    #[serde(default)]
    pub parts: String,
    /// The women's, where theirs are not the men's.
    #[serde(default)]
    pub parts_woman: String,
    /// Its parts are a whole body, with whatever it wears below the waist on it already.
    #[serde(default)]
    pub whole: bool,
    #[serde(default)]
    pub man: String,
    #[serde(default)]
    pub woman: String,
    /// How many in a hundred are women.
    #[serde(default)]
    pub women: u32,
    pub skin: Vec<String>,
    #[serde(default)]
    pub hair: Vec<String>,
    #[serde(default)]
    pub eyes: Vec<String>,
    /// Outfits: pieces with a `+` between (`tunics3+pants2t+boots9`; `tunics?40`: any of the first forty).
    pub wears: Vec<String>,
    /// (cloth, second, trousers, shoes)
    #[serde(default)]
    pub dyes: Vec<[String; 4]>,
    /// In hand (`folk/weapons/<name>.glb`); none: empty hands.
    #[serde(default)]
    pub weapons: Vec<String>,
}

/// Reads `folk.json`.
pub fn shaped(file: &std::path::Path) -> Result<std::collections::HashMap<String, Shaped>, String> {
    serde_json::from_str(&std::fs::read_to_string(file).map_err(|e| e.to_string())?).map_err(|e| format!("{}: {e}", file.display()))
}

/// The `which`th one of them: a man or a woman, which head of hair (any number), what they have on, in hand (nothing: an
/// empty name), their colours.
pub struct One {
    pub man: bool,
    pub hair: usize,
    pub wears: Vec<String>,
    pub weapon: String,
    pub colors: Vec<(u8, u32)>,
}

impl Shaped {
    /// Whose parts a man or a woman of them has.
    pub fn parts(&self, man: bool) -> &str {
        if man || self.parts_woman.is_empty() { &self.parts } else { &self.parts_woman }
    }

    pub fn one(&self, id: &str, which: usize) -> One {
        let mut seed = 0xcbf2_9ce4_8422_2325u64;
        id.bytes().for_each(|b| seed = (seed ^ b as u64).wrapping_mul(0x100_0000_01b3));
        let d = &mut Dice::new(seed ^ (which as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let hex = |s: &str| u32::from_str_radix(s.trim_start_matches('#'), 16).unwrap_or(0x808080);
        let pick = |d: &mut Dice, l: &[String], or: u32| if l.is_empty() { or } else { hex(&l[(d.unit() * l.len() as f32) as usize % l.len()]) };
        let man = d.unit() * 100.0 >= self.women as f32;
        let set = if self.wears.is_empty() { "" } else { &self.wears[(seed as usize / 3 + which) % self.wears.len()] };
        let mut wears: Vec<String> = Vec::new();
        for w in set.split('+').filter(|w| !w.is_empty()) {
            let (kind, tail) = w.split_once('?').unwrap_or((w, ""));
            let name = if tail.is_empty() { w.to_string() } else {
                let n: String = tail.chars().take_while(|c| c.is_ascii_digit()).collect();
                format!("{kind}{}{}", 1 + (d.unit() * n.parse::<f32>().unwrap_or(1.0)) as u32, &tail[n.len()..])
            };
            // (a woman's blouse or gown is a man's tunic)
            let known = hearth_charmaker::garments::item(&name);
            let fits = known.as_ref().is_some_and(|i| i.by.contains(&if man { "m" } else { "w" }));
            // (and a man's breeches are a woman's trousers)
            wears.push(if fits { name } else if !man && known.is_some_and(|i| i.slot == hearth_charmaker::garments::Slot::Bottom) { "trousers".into() } else { format!("tunics{}", 1 + (d.unit() * 40.0) as u32) });
        }
        // (nobody goes without something below the waist: a skirt that became a tunic leaves the legs bare)
        // (asked of the clothes themselves: the dead once wore plaid over their own plain trousers)
        if !self.whole && !wears.iter().any(|w| ["pants", "skirts", "robes", "dresses"].iter().any(|k| w.starts_with(k)) || below(w)) {
            wears.push(format!("pants{}", 1 + (d.unit() * 30.0) as u32));
        }
        under_robes(&mut wears);
        let c = if self.dyes.is_empty() { DYES[(d.unit() * DYES.len() as f32) as usize % DYES.len()] } else { let k = &self.dyes[(d.unit() * self.dyes.len() as f32) as usize % self.dyes.len()]; [0, 1, 2, 3].map(|i| hex(&k[i])) };
        let weapon = if bowman(id) { "bow".into() } else if self.weapons.is_empty() { String::new() } else { self.weapons[which % self.weapons.len()].clone() };
        let colors = vec![(slot::SKIN, pick(d, &self.skin, 0xe8c8b0)), (slot::HAIR, pick(d, &self.hair, 0x2a2018)), (slot::EYES, pick(d, &self.eyes, 0x6a4a30)), (slot::CLOTH, c[0]), (slot::SECOND, c[1]), (slot::BOTTOM, c[2]), (slot::SHOES, c[3])];
        One { man, hair: seed as usize / 7 + which * 5, wears, weapon, colors }
    }
}

/// The person of one of the half-people (lamias, mermaids, arachnes, scorpion lords), from the hips up: our own people's body,
/// in clothes and armour like anyone's. The rest of them is an animal's (`<id>-half.glb`).
#[derive(Clone, Debug)]
pub struct Half {
    pub man: bool,
    pub build: &'static str,
    /// Which of the wardrobe's heads of hair (any number).
    pub hair: usize,
    pub gear: Gear,
}

/// The `which`th one of a form's people, if it's one of the half-people.
pub fn half(f: &Form, which: usize) -> Option<Half> {
    let mut seed = 0xcbf2_9ce4_8422_2325u64;
    f.id.bytes().for_each(|b| seed = (seed ^ b as u64).wrapping_mul(0x100_0000_01b3));
    let d = &mut Dice::new(seed ^ (which as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let name = f.name.to_ascii_lowercase();
    let has = |l: &[&str]| l.iter().any(|w| name.contains(w));
    let of = |d: &mut Dice, l: &[u32]| l[(d.unit() * l.len() as f32) as usize % l.len()];
    // (skins, hairs, eyes, cloths, their second colours)
    let (skins, hairs, eyes, cloths, seconds): (&[u32], &[u32], u32, &[u32], &[u32]) = match f.body.as_str() {
        "half-serpent" => (&[0xf0d8b8, 0xd8c49a, 0xc8d0a8, 0xe8c8a0], &[0x1c2a20, 0x2a5a48, 0x6a2a3a, 0xd8c070, 0x141418, 0x4a7a5a], 0xe0b020, &[0x6a2434, 0x1f5a4a, 0x7a5a1c, 0x3a2a5a], &[0xd8b050, 0xe8dcc0, 0x20302a]),
        "half-fish" => (&[0xf8e4d8, 0xe8dcd8, 0xd8e4e8, 0xe8c4a8], &[0x3a8aa8, 0xf0a0b8, 0x58b8a0, 0xf4e4b0, 0x7a68c0, 0xd05a4a], 0x2a90c0, &[0x2a6a9a, 0xe8d8e8, 0x3a9a8a, 0xc85a78], &[0xf4ecd8, 0xe0b860, 0x7ac8d8]),
        "half-spider" => (&[0xf0e4ea, 0xd8c8d8, 0xe8d8d0], &[0x141218, 0xe8e4f0, 0x4a2a5a, 0x7a1c2c], 0xc02848, &[0x241a2c, 0x5a1a2a, 0x3a3048], &[0xb83048, 0xd8d0e0, 0x8a6ab0]),
        "half-scorpion" => (&[0xc08a5a, 0xa87048, 0xd8a878], &[0x181210, 0x5a2a18, 0xe0c890], 0xe09020, &[0x7a3a1c, 0x2a2430, 0x8a6a2a], &[0xd8a840, 0xc8b898, 0x5a1c18]),
        "half-horse" => (&[0xf0cfae, 0xd8a47c, 0xa8744c, 0x7a5236, 0xe8c4a0], &[0x2a1c14, 0x6a4426, 0xc89a58, 0x1a1a1e, 0x8a3a20, 0xe8e0d0], 0x6a4a2a, &[0x2f4a30, 0x6a2c22, 0x2c3c5a, 0x5a4326, 0x7a5a2a], &[0xd8b878, 0xe8dcc0, 0x3a2a1c]),
        "half-lion" => (&[0xd8a878, 0xb88050, 0xf0d0a0, 0x8a5c3c], &[0x14100e, 0x1c2a4a, 0xe8d8a0, 0x4a1c1c], 0xe8b020, &[0xf4ecd8, 0x1f4a7a, 0x7a1f2a, 0x1c1c24], &[0xe8b840, 0x2aa0a0, 0xc85a30]),
        _ => return None,
    };
    let man = f.body == "half-horse" && which % 2 == 0 || f.body == "half-scorpion" && which % 3 != 1 || f.body == "half-fish" && f.stage < 6 && which % 4 == 2;
    let mage = has(&["sorceress", "priest", "witch", "sage", "spinner", "singer", "singer", "song", "spirit", "siren", "goddess", "matriarch", "mother", "voice", "sage", "stargazer", "oracle", "riddles", "unanswered", "sphinx of"]);
    let soldier = !mage && has(&["warrior", "warlord", "general", "sovereign", "emperor", "queen", "empress", "coil of", "lancer", "captain", "khan", "warden", "guardian", "lord of", "great sphinx", "charger"]);
    let n = |d: &mut Dice, most: f32| 1 + (d.unit() * most) as u32;
    let mut wears = Vec::new();
    if soldier {
        let s = of(d, if f.stage > 9 { &RICH } else { &ROUGH });
        wears.extend(["mail", "cuirass", "vambraces", "pauldrons", "belts"].iter().map(|p| format!("{p}{s}")));
        if man && d.unit() < 0.6 {
            wears.push(format!("helms{s}"));
        } else if f.stage > 7 {
            wears.push(format!("crowns{}", n(d, 12.0)));
        }
    } else if f.body == "half-lion" {
        // (plain linen: the numbered ones are too modern on a sphinx)
        wears.extend(["squareblouse".into(), "belts4".into()]);
    } else {
        wears.push(format!("{}{}t", if man { "tunics" } else { ["blouses", "wraps", "tunics"][(d.unit() * 3.0) as usize % 3] }, n(d, 40.0)));
        wears.push(format!("vests{}", n(d, 20.0)));
        wears.push("belts4".into());
        if !man {
            wears.push(format!("{}{}", ["braids", "tails", "twintails", "sidelocks", "buns"][(d.unit() * 5.0) as usize % 5], n(d, 20.0)));
        }
    }
    let weapon = if bowman(&f.id) { "bow" } else if mage { "staff" } else if soldier || matches!(f.body.as_str(), "half-scorpion" | "half-horse") { "spear" } else { ["dagger", "spear", "staff"][which % 3] };
    let colors = vec![(slot::SKIN, of(d, skins)), (slot::HAIR, of(d, hairs)), (slot::EYES, eyes), (slot::CLOTH, of(d, cloths)), (slot::SECOND, of(d, seconds)), (slot::BOTTOM, 0x2a2628), (slot::SHOES, 0x2a2420)];
    let build = if man { "height=1.03,shoulders=1.16,chest=1.10,waist=0.98,bust=0.6,muscle=1.20,arm_thickness=1.10" } else { "height=1.04,head=0.90,neck=1.05,waist=0.92,bust=0.95" };
    Some(Half { man, build, hair: seed as usize / 7 + which * 5, gear: Gear { wears, weapon, colors } })
}

/// A race a player can start as in the character creator: its parts' file, its name, a man's and a woman's build, its skin.
pub struct Race {
    pub parts: &'static str,
    pub name: &'static str,
    pub man: &'static str,
    pub woman: &'static str,
    pub skin: u32,
    /// Its hair and eyes, for one with a person's face (0: left as they are).
    pub hair: u32,
    pub eyes: u32,
}

/// In the order they're offered; a pack's `creator/folk/<parts>.glb` puts one on the Race page.
pub const RACES: &[Race] = &[
    Race { parts: "dark-elf", name: "Dark Elf", man: "height=1.03,head=0.880,neck=1.080,legs=1.120,shoulders=1.080,waist=0.960,hips=0.900,bust=0.6", woman: "height=1.03,head=0.890,neck=1.060,legs=1.120,waist=0.930", skin: 0x9c94b0, hair: 0xe6e2ee, eyes: 0xb04ac0 },
    Race { parts: "orc", name: "Orc", man: "height=1.10,neck=0.95,neck_width=1.30,shoulders=1.34,chest=1.25,waist=1.20,hips=1.05,bust=0.6,muscle=1.30,arm_thickness=1.30,hands=1.20,feet=1.15,thighs=1.15", woman: "height=1.14,head=0.95,neck_width=1.15,shoulders=1.18,chest=1.10,waist=1.08,hips=1.06,muscle=1.25,arm_thickness=1.20,hands=1.12,thighs=1.10", skin: 0x9ab57a, hair: 0x3a2a26, eyes: 0xe09a28 },
    Race { parts: "goblin", name: "Goblin", man: "height=0.80,head=1.20,neck=0.90,legs=0.86,waist=0.95,hips=0.92,bust=0.6,arms=1.12,hands=1.25,feet=1.2", woman: "height=0.80,head=1.15,neck=0.92,legs=0.90,arms=1.10,hands=1.18", skin: 0xa9c47e, hair: 0xb8623a, eyes: 0xf0c030 },
    Race { parts: "kobold", name: "Kobold", man: "height=0.84,head=1.12,neck=0.90,neck_width=1.15,legs=0.88,shoulders=1.18,chest=1.10,waist=1.15,bust=0.6,muscle=1.2,arm_thickness=1.2,hands=1.2,feet=1.2", woman: "height=0.84,head=1.08,legs=0.92,shoulders=1.08,waist=1.06,hands=1.15", skin: 0xe0bf94, hair: 0x7a4e30, eyes: 0x5aa84a },
    Race { parts: "lizardman", name: "Lizardfolk", man: "height=1.06,neck=1.10,neck_width=1.20,legs=1.04,shoulders=1.22,chest=1.10,hips=0.95,bust=0.6,muscle=1.20,arm_thickness=1.12", woman: "height=1.05,neck=1.08,neck_width=1.12,legs=1.04,shoulders=1.12,muscle=1.15", skin: 0xa6cdb8, hair: 0x23524e, eyes: 0xe8b828 },
    Race { parts: "harpy", name: "Harpy", man: "height=1.00,legs=1.05,waist=0.95,bust=0.6", woman: "height=0.98,head=0.92,legs=1.06,waist=0.94", skin: 0xf0cfae, hair: 0xf0dc90, eyes: 0x3f8fa6 },
    Race { parts: "vampire", name: "Vampire", man: "height=1.03,legs=1.08,shoulders=1.10,waist=0.92,hips=0.92,bust=0.6", woman: "height=1.03,head=0.94,legs=1.08,waist=0.92", skin: 0xf3e4e6, hair: 0xd8d6e2, eyes: 0xd02840 },
    Race { parts: "skeleton", name: "Skeleton", man: "height=1.04,bust=0.6", woman: "height=1.04", skin: 0xe6dcc2, hair: 0x000000, eyes: 0x000000 },
    Race { parts: "living-armor", name: "Living Armor", man: "height=1.10,head=0.90,shoulders=1.28,chest=1.18,hips=0.96,bust=0.6", woman: "height=1.10,head=0.88,shoulders=1.18", skin: 0x1c1f38, hair: 0x000000, eyes: 0x000000 },
    Race { parts: "doll", name: "Living Doll", man: "height=1.00,head=0.92,legs=1.05,waist=0.95,bust=0.6", woman: "height=1.00,head=0.92,legs=1.08,waist=0.92", skin: 0xf2f0f4, hair: 0x8fa6e0, eyes: 0xc8323c },
    Race { parts: "orc-beast", name: "Orc Beast", man: "height=1.10,neck=0.95,neck_width=1.30,shoulders=1.34,chest=1.25,waist=1.20,hips=1.05,bust=0.6,muscle=1.30,arm_thickness=1.30,hands=1.20,feet=1.15,thighs=1.15", woman: "height=1.14,head=0.95,neck_width=1.15,shoulders=1.18,chest=1.10,waist=1.08,hips=1.06,muscle=1.25,arm_thickness=1.20,hands=1.12,thighs=1.10", skin: 0x7b8a5a, hair: 0x000000, eyes: 0x000000 },
    Race { parts: "goblin-beast", name: "Goblin Beast", man: "height=0.80,head=1.20,neck=0.90,legs=0.86,waist=0.95,hips=0.92,bust=0.6,arms=1.12,hands=1.25,feet=1.2", woman: "height=0.80,head=1.15,neck=0.92,legs=0.90,arms=1.10,hands=1.18", skin: 0x647f5e, hair: 0x000000, eyes: 0x000000 },
    Race { parts: "kobold-beast", name: "Kobold Beast", man: "height=0.84,head=1.12,neck=0.90,neck_width=1.15,legs=0.88,shoulders=1.18,chest=1.10,waist=1.15,bust=0.6,muscle=1.2,arm_thickness=1.2,hands=1.2,feet=1.2", woman: "height=0.84,head=1.08,legs=0.92,shoulders=1.08,waist=1.06,hands=1.15", skin: 0x76835a, hair: 0x000000, eyes: 0x000000 },
    Race { parts: "lizardman-beast", name: "Lizard Beast", man: "height=1.06,neck=1.10,neck_width=1.20,legs=1.04,shoulders=1.22,chest=1.10,hips=0.95,bust=0.6,muscle=1.20,arm_thickness=1.12", woman: "height=1.05,neck=1.08,neck_width=1.12,legs=1.04,shoulders=1.12,muscle=1.15", skin: 0x54705a, hair: 0x000000, eyes: 0x000000 },
    Race { parts: "vampire-beast", name: "Night Ghoul", man: "height=1.00,neck=0.95,legs=1.02,shoulders=1.14,waist=0.95,hips=0.92,bust=0.6,arms=1.08,hands=1.15", woman: "height=1.00,legs=1.05,shoulders=1.04,waist=0.92,arms=1.06,hands=1.10", skin: 0x8a4240, hair: 0x000000, eyes: 0x000000 },
];

/// The race a parts file makes.
pub fn race(file: &std::path::Path) -> Option<&'static Race> {
    let stem = file.file_stem()?.to_str()?;
    RACES.iter().find(|r| r.parts == stem)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_race_has_a_build_of_its_own() {
        for r in RACES {
            for spec in [r.man, r.woman] {
                // (a misspelt slider would be left out without a word)
                let b = hearth_charmaker::shape::Body::from_spec(spec);
                assert_eq!(b.to_spec().split(',').filter(|s| !s.is_empty()).count(), spec.split(',').filter(|s| !s.ends_with("=1.00")).count(), "{}: {spec} became {}", r.name, b.to_spec());
            }
            assert_eq!(race(std::path::Path::new(&format!("mods/a/creator/folk/{}.glb", r.parts))).unwrap().name, r.name);
        }
    }

    #[test]
    fn the_shaped_are_dressed_by_their_file() {
        let s: Shaped = serde_json::from_str(r##"{"parts": "angel", "women": 50, "skin": ["#ffeedd"], "wears": ["blouses?40+skirts?20+boots9", "mail4+cuirass4+pants4t+boots4"]}"##).unwrap();
        for i in 0..12 {
            let o = s.one("seraph", i);
            assert!(o.weapon.is_empty() && o.wears.iter().any(|w| ["pants", "skirts", "robes", "dresses"].iter().any(|k| w.starts_with(k))), "{:?}", o.wears);
            for w in &o.wears {
                assert!(hearth_charmaker::garments::item(w).is_some_and(|k| k.by.contains(&if o.man { "m" } else { "w" })), "{w}");
            }
        }
        assert!((0..12).any(|i| s.one("seraph", i).man) && (0..12).any(|i| !s.one("seraph", i).man));
    }

    #[test]
    fn women_have_parts_of_their_own() {
        let s: Shaped = serde_json::from_str(r##"{"parts": "hob-goblin", "parts_woman": "hob-goblin-w", "skin": [], "wears": [""]}"##).unwrap();
        assert_eq!((s.parts(true), s.parts(false)), ("hob-goblin", "hob-goblin-w"));
        let s: Shaped = serde_json::from_str(r##"{"parts": "wild-orc", "skin": [], "wears": [""]}"##).unwrap();
        assert_eq!((s.parts(true), s.parts(false)), ("wild-orc", "wild-orc"));
    }

    #[test]
    fn one_pair_of_trousers_each() {
        let s: Shaped = serde_json::from_str(r##"{"parts": "undead-rot", "women": 50, "skin": ["#7d8578"], "wears": ["linenshirt+trousers", "rolledshirt+breeches", "knit+hose", "robe"]}"##).unwrap();
        for i in 0..24 {
            let one = s.one("zombie", i);
            assert_eq!(one.wears.iter().filter(|w| below(w)).count(), 1, "{:?}", one.wears);
        }
    }

    #[test]
    fn half_people_wear_real_clothes() {
        for (name, body) in [("Lamia", "half-serpent"), ("Naga Warrior", "half-serpent"), ("Mermaid", "half-fish"), ("Arachne", "half-spider"), ("Sand Warlord", "half-scorpion"), ("Silk Empress", "half-spider"), ("Centaur Archer", "half-horse"), ("Centaur Khan", "half-horse"), ("Great Sphinx", "half-lion")] {
            for stage in [4, 12] {
                let f = Form { id: name.to_lowercase().replace(' ', "-"), name: name.into(), family: String::new(), track: String::new(), stage, body: body.into(), size_ft: 9.0 };
                for i in 0..6 {
                    let h = half(&f, i).unwrap();
                    for w in &h.gear.wears {
                        assert!(hearth_charmaker::garments::item(w).is_some(), "{name}: no {w}");
                    }
                    assert!(h.gear.wears.iter().any(|w| ["tunics", "blouses", "wraps", "mail", "squareblouse"].iter().any(|t| w.starts_with(t))), "{name} isn't dressed: {:?}", h.gear.wears);
                }
            }
        }
    }

    #[test]
    fn everyone_is_dressed_armed_and_not_all_alike() {
        let form = |name: &str, track: &str, stage: u32| Form { id: name.to_lowercase().replace(' ', "-"), name: name.into(), family: String::new(), track: track.into(), stage, body: if track == "Bone" { "skeleton" } else { "humanoid" }.into(), size_ft: 6.0 };
        for (name, track, stage, parts) in [("Orc Raider", "Orc", 3, "orc"), ("Orc Warrior", "Orc", 4, "orc"), ("Orc Captain", "Orc", 7, "orc"), ("Orc Shaman", "Bloodrite", 2, "orc"), ("Goblin Scrapper", "Tribe", 2, "goblin"), ("Kobold Miner", "Tunnels", 3, "kobold"), ("Lizardman Hunter", "Lizard", 2, "lizardman"), ("Skeleton Soldier", "Bone", 3, "skeleton"), ("Skeleton", "Bone", 1, "skeleton")] {
            let f = form(name, track, stage);
            let k = kin(&f).unwrap();
            assert_eq!(k.parts, parts);
            let all: Vec<Gear> = (0..4).map(|i| gear(&f, &k, i)).collect();
            for g in &all {
                for w in &g.wears {
                    assert!(hearth_charmaker::garments::item(w).is_some(), "{name}: no {w}");
                }
                assert!(g.wears.iter().any(|w| w.starts_with("pants") || w.starts_with("robes")) && g.wears.iter().any(|w| w.starts_with("boots")), "{name} isn't dressed: {:?}", g.wears);
                // (only bones go without something on top)
                assert!(parts == "skeleton" || g.wears.iter().any(|w| ["tunics", "mail", "robes"].iter().any(|t| w.starts_with(t))), "{name}: {:?}", g.wears);
            }
            assert!(all.windows(2).any(|w| w[0].wears != w[1].wears), "every {name} wears the same");
            assert_eq!(gear(&f, &k, 1).wears, all[1].wears);
        }
        assert!(kin(&form("Red Oni", "Orc", 12)).is_none() && kin(&form("Wolf Rider", "Tribe", 5)).is_none() && kin(&form("Slime Maiden", "Jelly", 11)).is_none());
    }
}
