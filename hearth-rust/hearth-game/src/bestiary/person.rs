//! The forms that have grown into people: vampires, foxfolk, dark elves, demons, slime maidens. They're made with the
//! character maker, not sculpted: this says who each is (skin, hair, horns, tail, wings, what they wear), from the same
//! paint their line has always had.

use super::*;
use crate::creator::slot;

/// What a townsperson's own looks are changed to.
#[derive(Clone, Debug)]
pub struct Like {
    /// A man or a woman, where the name says so.
    pub man: Option<bool>,
    /// (`creator::slot`, linear colour)
    pub colors: Vec<(u8, [f32; 3])>,
    pub horns: bool,
    pub ears: bool,
    pub tail: bool,
    /// Which wings (`wings`): 0 leather, 1 feathers, 2 glassy, 3 a moth's.
    pub wings: Option<u32>,
    /// In armour with a weapon; or in court clothes; or plainly dressed.
    pub fights: bool,
    pub court: bool,
    /// Against a grown person's height.
    pub tall: f32,
    /// How long and pointed the ears are (0 round).
    pub ear_point: f32,
}

fn linear(c: Vec3) -> [f32; 3] {
    c.to_array().map(|v| v.clamp(0.0, 1.0).powf(2.2).clamp(0.002, 0.98))
}

/// Who a form is, if it has a person's shape.
pub fn person(f: &Form) -> Option<Like> {
    if !matches!(f.body.as_str(), "humanoid" | "winged-humanoid") {
        return None;
    }
    let mut d = Dice::new(&f.id);
    let p = Paint::of(f, &mut d);
    let w = Way { f, name: f.name.to_ascii_lowercase(), d, t: (f.stage as f32 / 20.0).min(1.0) };
    let mut d = Dice::new(&format!("{}'s looks", f.id));
    let track = f.track.as_str();
    let lady = ["maiden", "princess", "queen", "lady", "witch", "mother", "empress", "matriarch", "sorceress", "priestess", "mistress", "bride", "banshee", "sylph", "undine", "harpy", "dancer", "duchess", "countess", "baroness", "goddess", "valkyrie", "twilight mother"];
    let lord = ["king", "lord", "prince", "duke", "baron", "count", "emperor", "sultan", "squire", "master", "herald", "champion", "djinn", "ifrit", "general", "marshal"];
    let bestial = matches!(track, "Kin" | "Tails" | "Shrine" | "Moonhop") || track == "Pack" && f.family == "beasts";
    let winged = f.body == "winged-humanoid";
    let bug = matches!(track, "Colony" | "Hive" | "Silk" | "Dust" | "Stinger" | "Weaver" | "Shell");
    let kin = bestial || track == "Sky" && f.stage > 2 || track == "Dragonblood" && f.stage > 3 || track == "Infernal" && winged && f.stage > 7 || bug && (w.has(&lady) || w.has(&["kin", "sage"]) || f.stage > 11);
    let face_of_its_own = matches!(track, "Tribe" | "Hob" | "Tunnels" | "Hex" | "Knife" | "Ratkin" | "Rot" | "Hunger" | "Giantkin" | "Swamp" | "Lizard" | "Scale" | "Orc" | "Bloodrite" | "Gravemage" | "Earth" | "Bone" | "Horn" | "Blade" | "Steel" | "Golem" | "Wood" | "Infernal");
    if !kin && (face_of_its_own || bug || track == "Sky" || track == "Dragonblood") {
        return None;
    }
    // a person's own skin under a beast's hair, or its line's colour all over
    let fair = [0xf6d8c0u32, 0xeabc98, 0xd8a078, 0xfbe4d4, 0xa8704c];
    let of = |h: u32| vec3(((h >> 16) & 255) as f32, ((h >> 8) & 255) as f32, (h & 255) as f32) / 255.0;
    let natural = bestial || bug || matches!(track, "Sky" | "Dragonblood" | "Song" | "Grove" | "Light" | "Strings");
    let skin = if natural { of(fair[(d.unit() * 4.99) as usize]) } else if track == "Blood" { of(0xf2e2e0) } else { p.pal[MAIN].lerp(Vec3::ONE, 0.10) };
    let hair = if natural { p.pal[MAIN] } else if track == "Blood" { [of(0x1c1822), of(0xe8e4ec), of(0x8a1828), of(0xd8c080)][(d.unit() * 3.99) as usize] } else { p.pal[ACCENT].lerp(p.pal[DARK], d.from(0.0, 0.4)) };
    let mage = w.has(&["mage", "witch", "priest", "sage", "sorcer", "oracle", "mystic", "lich", "adept", "caller", "druid", "dancer", "elder", "seer"]);
    let noble = w.royal() || w.has(&["noble", "baron", "count", "courtier", "lady", "maiden", "sultan"]) || mage;
    let warrior = w.has(&["knight", "guard", "warrior", "hunter", "champion", "squire", "captain", "general", "blade", "lancer", "duelist", "scout", "ranger", "paladin", "warden", "marshal", "warlord", "rider"]);
    let demon = matches!(track, "Pact" | "Infernal" | "Fallen") || w.has(&["demon", "devil", "fiend", "ifrit", "djinn", "infernal"]);
    let wings = winged.then_some(match f.family.as_str() {
        "spirits" if track != "Pact" => 1,
        "monster-folk" => 1,
        "insects" if track == "Hive" => 2,
        "insects" => 3,
        "elementals" => 2,
        _ => 0,
    });
    Some(Like {
        man: if w.has(&lady) { Some(false) } else if w.has(&lord) { Some(true) } else { None },
        colors: vec![(slot::SKIN, linear(skin)), (slot::HAIR, linear(hair)), (slot::EYES, linear(p.pal[IRIS])), (slot::CLOTH, linear(if track == "Blood" { [of(0x2a1820), of(0x7a1828), of(0x282430)][(d.unit() * 2.99) as usize] } else { p.pal[CLOTH] })), (slot::SECOND, linear(if track == "Blood" { [of(0x5a1420), of(0x1c1820), of(0x3a2430)][(d.unit() * 2.99) as usize] } else { p.pal[PALE].lerp(p.pal[CLOTH], 0.35) })), (slot::BOTTOM, linear(p.pal[DARK])), (slot::HORNS, linear(p.pal[BONE].lerp(p.pal[DARK], 0.5)))],
        horns: demon && track != "Fallen" || track == "Dragonblood" || w.has(&["dragon"]),
        ears: bestial,
        tail: bestial || track == "Pact" || track == "Infernal",
        wings,
        fights: warrior || !noble && f.stage % 3 == 0,
        court: noble && !warrior,
        tall: (f.size_ft / 5.8).clamp(0.62, 2.3),
        ear_point: if bestial { 0.0 } else if matches!(track, "Underdark" | "Grove" | "Blood" | "Bloom" | "Pact" | "Song" | "Air") { d.from(0.7, 1.3) } else { d.from(0.0, 0.5) },
    })
}

/// Only its wings, to be worn by the person it's become: placed where they stand, `tall` feet high.
pub fn wings(f: &Form, kind: u32, fine: u32) -> Monster {
    let mut d = Dice::new(&f.id);
    let p = Paint::of(f, &mut d);
    let mut b = Body { melt: 0.02, stride: 0.8, beat: (3.0, 0.9), ..Default::default() };
    let root = b.bone(None, vec3(0.0, 0.0, 0.5));
    for s in [-1.0f32, 1.0] {
        kinds::wing(&mut b, root, vec3(s * 0.035, 0.075, 0.76), s, 0.60, kind, (0.10, 0.30));
    }
    let (lo, hi) = b.hard.iter().flat_map(|h| &h.pos).fold(reach(&b.lumps), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
    solid(&Form { size_ft: f.size_ft.clamp(3.6, 13.3) * (hi - lo).max_element(), ..f.clone() }, &b, &p, fine)
}
