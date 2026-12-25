//! Who someone in a town is: made from one number, so the same person is there again next time. Everyone has their own
//! face (22 sliders), skin, hair, eyes, height, build, clothes and the colours they wear them in, a name and a trade; what they
//! look like, how they're called and which peoples live there follow the land they're from.

use crate::creator::slot;
use hearth_charmaker::face::Face;
use hearth_render::crowd::COLORS;

/// Quick repeatable numbers from a person's own.
#[derive(Clone)]
pub struct Dice(u64);

impl Dice {
    pub fn new(seed: u64) -> Dice {
        Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x5851_F42D_4C95_7F2D)
    }
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// 0 to 1.
    pub fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / 16_777_216.0
    }
    pub fn between(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.unit()
    }
    /// Mostly near the middle: `spread` either way at the most.
    pub fn about(&mut self, middle: f32, spread: f32) -> f32 {
        middle + (self.unit() + self.unit() + self.unit() - 1.5) / 1.5 * spread
    }
    pub fn pick<'a, T>(&mut self, of: &'a [T]) -> &'a T {
        &of[(self.unit() * of.len() as f32) as usize % of.len()]
    }
    pub fn chance(&mut self, p: f32) -> bool {
        self.unit() < p
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum People {
    Human,
    Elf,
    Dwarf,
    Beastfolk,
    Demon,
}

impl People {
    pub fn name(self) -> &'static str {
        match self {
            People::Human => "human",
            People::Elf => "elf",
            People::Dwarf => "dwarf",
            People::Beastfolk => "beastfolk",
            People::Demon => "demon",
        }
    }
}

/// How the people of one land look and are called.
pub struct Land {
    /// Which peoples live there, and how many of each (shares).
    peoples: &'static [(People, f32)],
    skins: &'static [u32],
    hairs: &'static [u32],
    eyes: &'static [u32],
    cloths: &'static [u32],
    /// How tall they are against most (1).
    tall: f32,
    women: &'static [&'static str],
    men: &'static [&'static str],
    families: &'static [&'static str],
}

const EYES: &[u32] = &[0x5a3a22, 0x6e4a28, 0x8a6430, 0x3f6f96, 0x5a8cb8, 0x4a7a4e, 0x7a9a5a, 0x6a7280, 0x3a2c28];
const ELF_HAIR: &[u32] = &[0xe8dfc4, 0xf0ead8, 0xd6d8e0, 0xc8b070, 0x9a8a52, 0x6a7a4a, 0x4a3a2a, 0xb8c4a8, 0xa88a6a];
const ELF_EYES: &[u32] = &[0x3a9a5a, 0x58b090, 0x4a86c8, 0x7a5ac0, 0xc0a040, 0x88c0c8];
const DEMON_SKIN: &[u32] = &[0xb8a4b4, 0x9a8aa8, 0xc87a6a, 0xa85a58, 0x8a94a8, 0xd8c8cc, 0x7a6a7a, 0xc89aa0];
const DEMON_HAIR: &[u32] = &[0x1a1618, 0x2a2030, 0xd8d4dc, 0x7a1a24, 0x4a2a5a, 0xa04028, 0x3a4458];
const DEMON_EYES: &[u32] = &[0xd83a2a, 0xe8a020, 0xc050d0, 0xe0d040, 0x50d0b0];
const DWARF_HAIR: &[u32] = &[0x8a3a1c, 0xa85a28, 0x5a3420, 0x2e221c, 0xc89048, 0x8a8078, 0x6a2a1a];
const FUR: &[u32] = &[0xc86a30, 0x8a5a34, 0x2a2624, 0xe8e0d4, 0x8a8a90, 0xd8a860, 0x5a4a44, 0x4a5060];

/// The land's people by its continent, and the region's name where one city is of another people.
pub fn land(continent: &str, region: &str) -> Land {
    use People::*;
    let r = region.to_ascii_lowercase();
    match continent {
        "Elunwyr" if r.contains("khazrun") => Land {
            peoples: &[(Dwarf, 0.82), (Human, 0.10), (Elf, 0.04), (Beastfolk, 0.04)],
            skins: &[0xf0c8a8, 0xe4b08c, 0xd89c78, 0xf4d4bc],
            hairs: DWARF_HAIR,
            eyes: EYES,
            cloths: &[0x7a3428, 0x4a5a6a, 0x5a4a34, 0x8a6a2c, 0x3a4a3c, 0x6a5a58, 0x2c3a54],
            tall: 0.98,
            women: &["Brynja", "Dagna", "Hilde", "Torva", "Gudrun", "Marta", "Sigga", "Helka", "Ragna", "Asta", "Disa", "Kelda", "Runa", "Thyra", "Vigga"],
            men: &["Borik", "Durgan", "Throk", "Orvik", "Haldor", "Brokk", "Garrim", "Dolgan", "Hogni", "Kargan", "Rurik", "Stein", "Torben", "Ulfar", "Vorn"],
            families: &["Ironbrow", "Deepdelver", "Coalhand", "Stonemantle", "Hammerhall", "Copperkettle", "Granitefist", "Emberforge", "Oreheart", "Anvilson", "Blackmine", "Silverseam"],
        },
        "Elunwyr" => Land {
            peoples: &[(Elf, 0.88), (Human, 0.05), (Beastfolk, 0.07)],
            skins: &[0xfbe6d8, 0xf6dcc8, 0xeed0b4, 0xfdeee4, 0xd8b090],
            hairs: ELF_HAIR,
            eyes: ELF_EYES,
            cloths: &[0x5a7a4a, 0x8aa06a, 0xd8d4c0, 0x4a6a78, 0xa89868, 0x7a8aa0, 0xb0c4b0, 0x6a5a7a],
            tall: 1.05,
            women: &["Aelis", "Lirien", "Nimwen", "Sylwen", "Ithiel", "Faelith", "Elowen", "Maireth", "Thalia", "Caelia", "Oriel", "Seraith", "Vaelis", "Yllena", "Ariniel"],
            men: &["Aerion", "Caelith", "Faelar", "Thalion", "Lorian", "Eryndor", "Sylvar", "Ilmar", "Haldren", "Vaelor", "Myrion", "Elarin", "Tathren", "Orivane", "Nerion"],
            families: &["Starbough", "Silverleaf", "Moonwater", "Dawnglade", "Willowmere", "Brightfern", "Nightsong", "Greenmantle", "Riverlight", "Ashenwood", "Everbloom", "Skylark"],
        },
        "Hrimgard" => Land {
            peoples: &[(Human, 0.86), (Dwarf, 0.08), (Beastfolk, 0.06)],
            skins: &[0xfbe0d2, 0xf6d4c0, 0xf0c8b0, 0xfde8de],
            hairs: &[0xe4cc98, 0xd0a868, 0xb86a34, 0x8a5a34, 0xeadfc4, 0x5a4030, 0x9a4a28, 0x2e2622],
            eyes: &[0x5a8cb8, 0x88b0cc, 0x6a8a90, 0x4a7a6a, 0x6a7280, 0x6e4a28],
            cloths: &[0x3a4a62, 0x6a3a34, 0x7a6a54, 0x4a5a50, 0x8a8a90, 0x2c3440, 0x8a5a34],
            tall: 1.05,
            women: &["Astrid", "Ingrid", "Freydis", "Solveig", "Sigrun", "Ylva", "Eira", "Thora", "Halla", "Liv", "Ragnhild", "Svana", "Tove", "Unn", "Gerda"],
            men: &["Bjorn", "Leif", "Sigurd", "Eirik", "Harald", "Ivar", "Knut", "Orm", "Rolf", "Sten", "Torsten", "Ulf", "Vidar", "Asger", "Frode"],
            families: &["Frostborn", "Whitewake", "Seawolf", "Longwinter", "Icehand", "Ravensson", "Stormrow", "Hallgard", "Snowmere", "Iron-Oar", "Grimstad", "Northlight"],
        },
        "Sahrun" => Land {
            peoples: &[(Human, 0.90), (Beastfolk, 0.08), (Elf, 0.02)],
            skins: &[0xc89064, 0xb47a50, 0x9a6440, 0x7e4e32, 0xd8a47a, 0x65402a],
            hairs: &[0x1a1412, 0x2a1e18, 0x3a2820, 0x15151a, 0x5a3a24, 0x6a6460],
            eyes: &[0x5a3a22, 0x3a2418, 0x8a6430, 0x6a8a4a, 0x4a7a90, 0xa07830],
            cloths: &[0xe0d0a8, 0xb8482c, 0x2a7a88, 0xd89a3a, 0x7a2c48, 0xe8e0d0, 0x3a4a8a, 0x8a6a3a],
            tall: 1.0,
            women: &["Amira", "Layla", "Nadira", "Samira", "Zahra", "Yasmin", "Farida", "Hanan", "Inaya", "Jamila", "Karima", "Leila", "Mariam", "Rania", "Safiya"],
            men: &["Amir", "Farid", "Hakim", "Idris", "Jamal", "Karim", "Malik", "Nasir", "Omar", "Rashid", "Salim", "Tariq", "Yusuf", "Zaid", "Harun"],
            families: &["al-Qasir", "of the Wells", "Sandstrider", "al-Zarq", "Sunhand", "Dustwalker", "al-Bahra", "Goldweir", "Nightcaravan", "al-Nekhet", "Brightdune", "Palmgrove"],
        },
        "Kaelthos" => Land {
            peoples: &[(Human, 0.68), (Beastfolk, 0.30), (Elf, 0.02)],
            skins: &[0xd8a078, 0xc08458, 0xa86a44, 0xeabc98, 0x8a5636, 0xe0ac84],
            hairs: &[0x2a1e18, 0x4a3020, 0x7a4a28, 0xc89048, 0x1a1412, 0xa86030, 0xe0c080],
            eyes: EYES,
            cloths: &[0xe86a4a, 0x2a9a9a, 0xf0c048, 0x4a7ac8, 0xe8e4d8, 0xd85a80, 0x5aa05a, 0xf0a060],
            tall: 1.0,
            women: &["Kailani", "Mahina", "Leilani", "Nalu", "Tiare", "Marisol", "Coral", "Isla", "Noelani", "Pearl", "Sirena", "Talia", "Vaihere", "Ondina", "Kiri"],
            men: &["Kai", "Makoa", "Tane", "Koa", "Mateo", "Rafe", "Tavita", "Keanu", "Ronan", "Diego", "Finn", "Ikaika", "Nico", "Salvo", "Teo"],
            families: &["Saltwind", "Reefborn", "Tidecaller", "Longnet", "Seaspray", "Pearldiver", "Driftwood", "Bluewater", "Shellhand", "Stormsail", "Lagoon", "Gullwing"],
        },
        "Aurelan" => Land {
            peoples: &[(Human, 0.93), (Beastfolk, 0.07)],
            skins: &[0xecc49c, 0xe0b084, 0xd09c70, 0xf2d2b0, 0xb8845a],
            hairs: &[0x16141a, 0x221c1c, 0x32261f, 0x4a3426, 0x7a7674],
            eyes: &[0x3a2418, 0x5a3a22, 0x6e4a28, 0x4a4038, 0x6a7a4a],
            cloths: &[0xa83a2c, 0x2c5a9a, 0xd8a838, 0x5a3a6a, 0x3a7a6a, 0xe0d4b8, 0x7a4a2c],
            tall: 0.99,
            women: &["Altan", "Sarangerel", "Oyun", "Tuya", "Khulan", "Nomin", "Enkhtuya", "Solongo", "Bolor", "Narantuya", "Zaya", "Uranchimeg", "Tsetseg", "Anu", "Saran"],
            men: &["Temur", "Batu", "Ganbold", "Otgon", "Bataar", "Chuluun", "Dorj", "Erden", "Jargal", "Naran", "Sukh", "Tomor", "Zorig", "Altai", "Munkh"],
            families: &["of the Wind", "Skyhorse", "Eagle-Hand", "Longgrass", "Blackfelt", "of the Khal", "Bowstring", "Greymare", "Farrider", "Goldsteppe", "Hawkeye", "Seven-Tents"],
        },
        "Mordessa" => Land {
            peoples: &[(Demon, 0.80), (Human, 0.08), (Beastfolk, 0.08), (Elf, 0.04)],
            skins: DEMON_SKIN,
            hairs: DEMON_HAIR,
            eyes: DEMON_EYES,
            cloths: &[0x2a2428, 0x6a1c24, 0x4a2a5a, 0x3a3a48, 0x8a3a20, 0x54484a, 0xa08038],
            tall: 1.03,
            women: &["Velmora", "Sarithe", "Nyxara", "Morwen", "Lilura", "Zevra", "Isolde", "Ravenna", "Malissa", "Xanthe", "Drusilla", "Kessandra", "Umbriel", "Thessaly", "Vexia"],
            men: &["Azrael", "Malric", "Draven", "Vorath", "Kael", "Zagan", "Belial", "Corvin", "Mordane", "Thorne", "Xander", "Raziel", "Silas", "Varek", "Gorath"],
            families: &["Ashwing", "Cinderhorn", "Bloodmoor", "Nightthorn", "Emberveil", "Gravesong", "Duskbane", "Blackflame", "Hollowmere", "Scorchmark", "Dreadmoor", "Ravenscar"],
        },
        // Valdmere, the heartland: people from everywhere come to its river cities
        _ => Land {
            peoples: &[(Human, 0.86), (Beastfolk, 0.07), (Elf, 0.04), (Dwarf, 0.03)],
            skins: &[0xfbe0cc, 0xf4d0b4, 0xeabc98, 0xd8a078, 0xb47a50, 0xf8d8c4, 0x8a5a3c],
            hairs: &[0x2a1e1a, 0x4a3020, 0x6a4428, 0x8a5a34, 0xb88048, 0xd8b070, 0xa84a28, 0x1c1a20, 0x7a7470, 0x5a2a20],
            eyes: EYES,
            cloths: &[0x3a5a8a, 0x8a3a34, 0x5a7048, 0xb08a48, 0x6a5078, 0x7a5a40, 0xa86a50, 0x4a7078, 0xd0c4a8, 0x3a4048],
            tall: 1.0,
            women: &["Mirela", "Adeline", "Rosalind", "Clara", "Elsbeth", "Greta", "Helene", "Isabeau", "Johanna", "Katrin", "Lisbet", "Marian", "Odette", "Petra", "Sabine", "Tilda", "Verena", "Wilhelmina", "Annika", "Brigitte"],
            men: &["Aldric", "Bertram", "Conrad", "Dietrich", "Emeric", "Florian", "Gerhard", "Hugo", "Joachim", "Konrad", "Lambert", "Matthias", "Oswin", "Reinhard", "Stefan", "Tobias", "Ulrich", "Werner", "Anselm", "Caspar"],
            families: &["Thorn", "Ashford", "Millward", "Brandt", "Oststrom", "Weaver", "Falkner", "Rosenhof", "Steinbruck", "Vogel", "Kellner", "Lindqvist", "Hartmann", "Riverton", "Silberman", "Ostwald", "Greystone", "Wainwright", "Holloway", "Ambrose"],
        },
    }
}

#[derive(Clone, Debug)]
pub struct Someone {
    pub people: People,
    pub man: bool,
    /// Their own colours (`creator::slot`), linear.
    pub colors: [[f32; 3]; COLORS],
    pub face: Face,
    /// How broad and how tall against the model they're made from.
    pub size: [f32; 2],
    pub ears: bool,
    pub tail: bool,
    pub horns: bool,
    /// Past sixty: gray, a little shorter, walks slower.
    pub old: bool,
    pub name: String,
    pub trade: String,
    /// What they have to say (somebody known for something); empty: small talk (`talk`).
    pub says: Vec<String>,
}

fn color(hex: u32) -> [f32; 3] {
    [16, 8, 0].map(|s| (((hex >> s) & 255) as f32 / 255.0).powf(2.2))
}

/// A colour a little off another: lighter or darker, warmer or cooler (each person's own shade of brown).
fn shade_of(d: &mut Dice, c: [f32; 3], much: f32) -> [f32; 3] {
    let light = d.about(1.0, much);
    let warm = d.about(0.0, much * 0.5);
    [c[0] * light * (1.0 + warm), c[1] * light, c[2] * light * (1.0 - warm)].map(|v| v.clamp(0.002, 0.98))
}

const TRADES: &[&str] = &["baker", "weaver", "mason", "carpenter", "cooper", "tanner", "smith's hand", "potter", "candle maker", "scribe", "apothecary", "ferryman", "porter", "tailor", "cobbler", "brewer", "washer", "gardener", "messenger", "lamplighter", "carter", "glassblower", "bookbinder", "minstrel", "stable hand", "fishmonger", "dyer", "rope maker", "clerk", "innkeeper"];

impl Someone {
    /// The person with this number, from this land. `trade`: what they do, if it's known from where they stand.
    pub fn new(seed: u64, land: &Land, trade: Option<&str>) -> Someone {
        let mut d = Dice::new(seed);
        let whole: f32 = land.peoples.iter().map(|p| p.1).sum();
        let mut pick = d.unit() * whole;
        let people = land.peoples.iter().find(|p| { pick -= p.1; pick <= 0.0 }).unwrap_or(&land.peoples[0]).0;
        let man = d.chance(if people == People::Dwarf { 0.7 } else { 0.5 });
        let native = land.peoples[0].0 == people;
        let old = d.chance(if people == People::Elf { 0.03 } else { 0.14 });
        const FAIR: &[u32] = &[0xf6d8c0, 0xeabc98, 0xd8a078, 0xfbe4d4];
        let skins = if native { land.skins } else { match people { People::Demon => DEMON_SKIN, _ => if land.peoples[0].0 == People::Demon { FAIR } else { land.skins } } };
        let hairs = if native && people != People::Beastfolk { land.hairs } else { match people { People::Elf => ELF_HAIR, People::Dwarf => DWARF_HAIR, People::Demon => DEMON_HAIR, People::Beastfolk => FUR, People::Human => if land.peoples[0].0 == People::Human { land.hairs } else { DWARF_HAIR } } };
        let eyes = if native { land.eyes } else { match people { People::Elf => ELF_EYES, People::Demon => DEMON_EYES, _ => EYES } };
        let skin = { let c = color(*d.pick(skins)); shade_of(&mut d, c, 0.10) };
        // (deep skin in a painted world goes orange in a low sun: a little of its colour taken back)
        let light = 0.2126 * skin[0] + 0.7152 * skin[1] + 0.0722 * skin[2];
        let calm = ((0.45 - light) * 0.9).clamp(0.0, 0.34);
        let skin = skin.map(|c| c + (light - c) * calm);
        let mut hair = { let c = color(*d.pick(hairs)); shade_of(&mut d, c, 0.28) };
        // (an anime world: one in twenty has hair like nobody else's)
        if !old && d.chance(0.05) {
            let c = color(*d.pick(&[0x5a7ac8u32, 0xd87a9a, 0x6aa88a, 0x8a6ac0, 0xc84a5a, 0x78b8d0]));
            hair = shade_of(&mut d, c, 0.2);
        }
        if old {
            let gray = d.between(0.32, 0.72);
            let k = d.between(0.6, 0.95);
            hair = [0, 1, 2].map(|i| hair[i] * (1.0 - k) + [gray, gray * 0.98, gray * 1.0][i] * k);
        }
        let eye = { let c = color(*d.pick(eyes)); shade_of(&mut d, c, 0.25) };
        let first = *d.pick(land.cloths);
        let mut second = *d.pick(land.cloths);
        if second == first {
            second = *d.pick(&[0xd8ccb4u32, 0x4a4038, 0x8a7a64, 0x2c2c34]);
        }
        let cloth = shade_of(&mut d, color(first), 0.22);
        let under = shade_of(&mut d, color(second), 0.22);
        let bottom = { let c = color(*d.pick(&[0x4a3a2cu32, 0x2c2a30, 0x5a4a3a, 0x3a4250, 0x6a5a48, 0x30382c])); shade_of(&mut d, c, 0.25) };
        let shoes = { let c = color(*d.pick(&[0x4a2e1cu32, 0x2a1e18, 0x6a4628, 0x1c1a1c, 0x7a5a3c])); shade_of(&mut d, c, 0.2) };
        let horns = { let c = color(*d.pick(&[0x2a2226u32, 0x5a4a44, 0x8a7a68, 0x3a1a20])); shade_of(&mut d, c, 0.2) };
        let mut colors = [[0.5f32; 3]; COLORS];
        for (s, c) in [(slot::SKIN, skin), (slot::HAIR, hair), (slot::EYES, eye), (slot::CLOTH, cloth), (slot::SECOND, under), (slot::BOTTOM, bottom), (slot::SHOES, shoes), (slot::HORNS, horns)] {
            colors[s as usize] = c;
        }
        // a face of their own: every slider a little off, and one or two things about it that you'd remember
        let mut face = Face::default();
        let base = match (people, man, old) {
            (_, true, _) => Face { eye_size: 0.86, eye_height: 0.04, jaw_width: 1.06, chin_length: 1.10, chin_width: 1.12, brow_height: -0.10, nose_length: 1.2, nose_size: 1.08, mouth_width: 1.08, ..Face::default() },
            (_, _, true) => Face { eye_size: 0.88, nose_length: 1.15, chin_length: 1.06, ..Face::default() },
            _ => Face::default(),
        };
        let mut from = base.clone();
        for ((name, v), (_, b)) in face.sliders().into_iter().zip(from.sliders()) {
            let much = match name {
                "ear_point" => 0.0,
                "eye_tilt" => 0.13,
                "eye_spacing" => 0.12,
                "eye_height" | "mouth_height" | "nose_height" => 0.16,
                "brow_height" | "brow_tilt" | "brow_spacing" => 0.24,
                "cheeks" | "chin_forward" => 0.45,
                "face_width" => 0.045,
                "nose_length" | "nose_size" | "mouth_width" | "mouth_size" => 0.17,
                "eye_size" | "eye_width" => 0.11,
                _ => 0.10,
            };
            *v = *b + d.about(0.0, much);
        }
        match (d.unit() * 9.0) as u32 {
            0 => face.eye_tilt += 0.10,
            1 => face.eye_tilt -= 0.09,
            2 => face.eye_size += 0.12,
            3 => face.jaw_width += 0.10,
            4 => face.chin_length += 0.12,
            5 => face.nose_size += 0.2,
            6 => face.cheeks += 0.5,
            7 => face.mouth_width += 0.18,
            _ => face.brow_tilt += 0.35,
        }
        match people {
            People::Elf => {
                face.ear_point = d.between(0.7, 1.35);
                face.ear_size += 0.08;
                face.eye_tilt += 0.07;
            }
            People::Demon => {
                face.ear_point = d.between(0.3, 0.9);
                face.eye_tilt += 0.09;
            }
            People::Dwarf => {
                face.nose_size += 0.14;
                face.jaw_width += 0.06;
            }
            _ => {}
        }
        for (name, v) in face.sliders() {
            let (lo, hi) = Face::range(name);
            *v = v.clamp(lo, hi);
        }
        // tall and short, slight and stout
        // (the models everyone's made from stand about 6 ft; as the owner has them, everybody's own height at random: women about
        // 5 ft 6, men 5 ft 10, elves 6 ft, five or six inches either way; a tall land's people a little over that)
        let mut up = d.about(if man { 0.972 } else { 0.917 }, 0.085) * (1.0 + (land.tall - 1.0) * 0.6) * if old { 0.975 } else { 1.0 };
        let mut wide = d.about(1.0, 0.085);
        match people {
            People::Dwarf => {
                // (4 ft 6 to 5 ft)
                up = d.about(0.80, 0.03);
                wide = d.about(1.26, 0.05);
            }
            People::Elf => up = d.about(if man { 1.015 } else { 0.985 }, 0.06),
            _ => {}
        }
        let name = format!("{} {}", d.pick(if man { land.men } else { land.women }), d.pick(land.families));
        let trade = trade.map(str::to_string).unwrap_or_else(|| if old && d.chance(0.4) { "elder".into() } else { d.pick(TRADES).to_string() });
        Someone { people, man, colors, face, size: [up.sqrt() * wide, up], ears: people == People::Beastfolk, tail: people == People::Beastfolk || people == People::Demon && d.chance(0.6), horns: people == People::Demon, old, name, trade, says: Vec::new() }
    }

    /// What they say the `time`th time they're spoken to.
    pub fn talk(&self, time: usize) -> &str {
        if !self.says.is_empty() {
            return &self.says[time % self.says.len()];
        }
        let own = self.name.bytes().chain(self.trade.bytes()).fold(17usize, |a, b| a.wrapping_mul(31).wrapping_add(b as usize));
        let of: &[&str] = match self.trade.as_str() {
            "of the watch" => &["Keep your blade in its sheath and we'll get on fine.", "Quiet watch. I like a quiet watch.", "Something howled past the wall last night. Something big.", "Move along, please. Unless you're lost. Are you lost?", "I had a perfectly good knee until this job. Now I have two bad ones."],
            "of the castle" => &["You may look at the tapestries. You may not touch the tapestries.", "The court is in a mood today. Walk softly.", "There are four hundred steps to the top. I have counted. Daily.", "If anyone asks, I was here the whole time."],
            "trader" => &["Fresh this morning! Well. This week.", "For you? The same price as for everyone. It's a good price.", "Touch it, smell it, buy it. In that order.", "I had one just like it yesterday. Sold it to somebody with a cape.", "No refunds on potions. You know why."],
            "innkeeper" => &["Beds upstairs, trouble outside.", "Stew's hot. Don't ask, just eat it.", "The table in the corner's taken. It's always taken. Hooded fellow."],
            "elder" => &["In my day the monsters had manners.", "I was at the wall when it held. Remind me to tell you. Remind me who you are, too.", "Sit a while. Nobody sits any more."],
            _ => &["Lovely sky, isn't it? It's always a lovely sky here.", "You're not from here. It's the boots.", "They say there's a door in a field that opens one day in seven. I've never seen it.", "My cousin found a lamp-lit bath house over a red bridge. Couldn't find it again.", "If a slime follows you home, that's that. It's your slime now.", "I could have been an adventurer. I have the hat.", "Did you see the lights over the old ruins? No? Me neither, then.", "Watch the camps past the fields. They've been drumming.", "Some fool paid gold for a ball of blue glass. Said there were seven.", "I'm late. I'm always late. Good morning!", "You look like someone about to do something loud.", "Never trust a chest in an empty room. That's just sense.", "The labyrinth goes down for ever. My brother-in-law said so. He's still down there.", "Somebody sang at my window all night. Beautiful. Get them to stop."],
        };
        // (each has two or three things to say, their own)
        of[(own + time % 3) % of.len()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everyone_in_a_city_is_someone_else_and_the_same_again_next_time() {
        let l = land("Valdmere", "Varenhold");
        let mut seen = std::collections::HashSet::new();
        for k in 0..13_280u64 {
            let p = Someone::new(k, &l, None);
            let mut f = p.face.clone();
            let face: Vec<i32> = f.sliders().iter().map(|(_, v)| (**v * 1000.0) as i32).collect();
            let colors: Vec<i32> = p.colors.iter().flatten().map(|c| (c * 1000.0) as i32).collect();
            assert!(seen.insert((face, colors)), "person {k} is somebody else's double");
            let again = Someone::new(k, &l, None);
            assert_eq!((again.name, again.colors, again.size), (p.name, p.colors, p.size));
            assert!((0.76..1.12).contains(&p.size[1]) && (0.8..1.35).contains(&p.size[0]), "{:?}", p.size);
        }
    }

    #[test]
    fn each_land_has_its_own_peoples() {
        let share = |c: &str, r: &str, w: People| {
            let l = land(c, r);
            (0..2000u64).filter(|k| Someone::new(*k, &l, None).people == w).count() as f32 / 2000.0
        };
        assert!(share("Elunwyr", "Sylvarith", People::Elf) > 0.8);
        assert!(share("Elunwyr", "Khazrun", People::Dwarf) > 0.75);
        assert!(share("Mordessa", "Nyxmoor", People::Demon) > 0.7);
        assert!(share("Kaelthos", "Corallis", People::Beastfolk) > 0.2);
        assert!(share("Valdmere", "Varenhold", People::Human) > 0.8);
    }
}
