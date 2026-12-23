//! What a form is painted with: its line's colours from young to old, the words in its name, and marks on its skin.

use super::*;
use glam::IVec3;

fn hex(h: u32) -> Vec3 {
    vec3(((h >> 16) & 255) as f32, ((h >> 8) & 255) as f32, (h & 255) as f32) / 255.0
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Coat {
    Plain,
    Stripes,
    Spots,
    Scales,
    Marble,
    Rings,
    Cracks,
}

fn h3(p: IVec3, s: i32) -> f32 {
    let mut h = (p.x.wrapping_mul(374_761_393) ^ p.y.wrapping_mul(668_265_263) ^ p.z.wrapping_mul(1_274_126_177) ^ s.wrapping_mul(1_103_515_245)) as u32;
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    ((h ^ (h >> 16)) & 0xFFFF) as f32 / 65_535.0
}

fn noise(p: Vec3, s: i32) -> f32 {
    let i = p.floor();
    let f = p - i;
    let f = f * f * (Vec3::splat(3.0) - 2.0 * f);
    let i = i.as_ivec3();
    let at = |x, y, z| h3(i + IVec3::new(x, y, z), s);
    let x = |y, z| mix(at(0, y, z), at(1, y, z), f.x);
    mix(mix(x(0, 0), x(1, 0), f.y), mix(x(0, 1), x(1, 1), f.y), f.z)
}

/// Distance to the nearest of a scatter of points, and to the next (cells: scales, cracks, spots).
fn cells(p: Vec3, s: i32) -> (f32, f32) {
    let i = p.floor().as_ivec3();
    let (mut a, mut b) = (9.0f32, 9.0f32);
    for x in -1..=1 {
        for y in -1..=1 {
            for z in -1..=1 {
                let c = i + IVec3::new(x, y, z);
                let q = c.as_vec3() + vec3(h3(c, s), h3(c, s + 1), h3(c, s + 2));
                let d = q.distance(p);
                if d < a {
                    b = a;
                    a = d;
                } else if d < b {
                    b = d;
                }
            }
        }
    }
    (a, b)
}

pub(super) struct Paint {
    pub pal: [Vec3; 12],
    coat: Coat,
    /// How much marks on it glow (0 none).
    marks: f32,
    /// The whole of it shines from inside (spirits, flames).
    pub lit: f32,
    fine: f32,
}

/// A line's young colour and its old one, its pale side, its marks, and its coat.
fn line(f: &Form) -> (u32, u32, u32, u32, Coat) {
    match f.track.as_str() {
        "Jelly" => (0x5fc8f0, 0xd88af0, 0xd8f6ff, 0x2f7fd0, Coat::Plain),
        "Acid" => (0x9fe04a, 0x5a8a1e, 0xe8ffb0, 0x3f6a10, Coat::Spots),
        "Metal" => (0xb8c4d0, 0x7f93b8, 0xf0f6ff, 0x5a6a80, Coat::Marble),
        "Shadow" | "Dark" => (0x4a3f68, 0x1c1630, 0x7a68a8, 0x9a5aff, Coat::Marble),
        "Swarm" if f.family == "ooze" => (0xf0a0b8, 0xe05a8a, 0xffe4ee, 0xb03060, Coat::Plain),
        "Sticky" => (0xf0b84a, 0xb8701e, 0xffe8a8, 0x8a4a10, Coat::Plain),
        "Weaver" => (0x4a3a5a, 0x2a1c3a, 0xa890c0, 0xe04a6a, Coat::Stripes),
        "Stinger" => (0xc89048, 0x7a3a20, 0xf0d090, 0x4a2010, Coat::Rings),
        "Coil" if f.family == "crawlers" => (0x9a3a28, 0x3a2430, 0xe0a060, 0xf0c040, Coat::Rings),
        "Colony" => (0x8a3a28, 0x3a1a18, 0xd08a60, 0xf0a040, Coat::Plain),
        "Hunter" => (0x5a6a48, 0x2a3040, 0xa8b888, 0x40d0c0, Coat::Spots),
        "Bone" | "Vermin" => (0xe8dcc0, 0xb0a890, 0xfff6e0, 0x5a4a3a, Coat::Cracks),
        "Gravemage" => (0xe0d8c8, 0xa8a8b8, 0xfff8f0, 0x4a3a6a, Coat::Cracks),
        "Rot" => (0x8aa070, 0x5a6a48, 0xc0c8a0, 0x6a3a40, Coat::Spots),
        "Hunger" => (0xb8a8a0, 0x786878, 0xe8dcd8, 0x7a2030, Coat::Marble),
        "Blood" => (0xe8d8d8, 0xd0c0d0, 0xfff4f4, 0x8a1028, Coat::Plain),
        "Light" => (0xfff4c0, 0xffe080, 0xffffff, 0xffc840, Coat::Plain),
        "Haunt" => (0xc8d8f0, 0x7a88c8, 0xf4f8ff, 0x5a60b0, Coat::Plain),
        "Noise" => (0xc0e8d8, 0x60a8a0, 0xf0fff8, 0x308078, Coat::Plain),
        "Fallen" => (0x6a6088, 0x2a2440, 0xa8a0c8, 0xd050a0, Coat::Plain),
        "Pact" => (0x9a3a4a, 0x501828, 0xe09a90, 0xff7030, Coat::Marble),
        "Tribe" => (0x7ab04a, 0x4a7a2a, 0xc8d890, 0x3a5a20, Coat::Plain),
        "Hob" => (0xc87a40, 0xb03a28, 0xf0b888, 0x6a2a18, Coat::Plain),
        "Tunnels" => (0xc06a48, 0x8a3a28, 0xf0c090, 0x5a2a18, Coat::Scales),
        "Hex" => (0x6a9a78, 0x3a5a5a, 0xb8d8b8, 0xa050c0, Coat::Plain),
        "Infernal" => (0xd84a38, 0x7a1820, 0xf0a080, 0xffa030, Coat::Marble),
        "Knife" => (0x6a8a58, 0x3a4a48, 0xb8c8a0, 0x283028, Coat::Plain),
        "Pack" if f.family == "beasts" => (0x9aa0a8, 0x5a6478, 0xe8ecf0, 0x3a4050, Coat::Plain),
        "Pack" => (0xa0d8ff, 0xc0b0ff, 0xf0faff, 0x60a0f0, Coat::Plain),
        "Kin" => (0x4a4458, 0x2a2838, 0x9890a8, 0x8a70d0, Coat::Plain),
        "Tails" => (0xe88a40, 0xf0c078, 0xfff4e4, 0x5a2a18, Coat::Plain),
        "Shrine" => (0xfff0e8, 0xffe0c0, 0xffffff, 0xe04a38, Coat::Plain),
        "Horn" if f.family == "beasts" => (0xb89878, 0x6a5048, 0xf0e4d0, 0x4a3428, Coat::Spots),
        "Moonhop" => (0xe8e8f4, 0xb8c0e8, 0xffffff, 0x7a88d0, Coat::Plain),
        "Wing" => (0x5a4a58, 0x3a3858, 0xa090a0, 0x302838, Coat::Plain),
        "Night" => (0x5a2838, 0x301828, 0xb07080, 0xd02848, Coat::Plain),
        "Plague" => (0x7a6a58, 0x5a5a40, 0xc0b0a0, 0x7a9a30, Coat::Spots),
        "Ratkin" => (0x8a7868, 0x6a5a58, 0xd0c4b8, 0x4a3a34, Coat::Plain),
        "Scale" => (0x6a9a4a, 0x3a6a50, 0xd8e0a0, 0x304a28, Coat::Scales),
        "Wyrm" => (0x4a8ac0, 0xb03828, 0xf0d8a0, 0x283048, Coat::Scales),
        "Dragonblood" => (0xd87038, 0xa03048, 0xf8e0a8, 0x602028, Coat::Scales),
        "Serpent" => (0x5a9a48, 0x2a5a50, 0xe8e0a0, 0x2a3a20, Coat::Rings),
        "Coil" => (0x4a9a80, 0x6a4aa0, 0xe8e8c0, 0x2a4a50, Coat::Scales),
        "Flame" => (0xe85a28, 0x5a2420, 0xffc060, 0x2a1414, Coat::Spots),
        "Tide" => (0x3a90b0, 0x2a4a90, 0xc8f0e8, 0x1a3a60, Coat::Scales),
        "Wood" => (0x8a6848, 0x5a4a3a, 0xc0a880, 0x4a7a30, Coat::Cracks),
        "Bloom" => (0x78b058, 0x4a8a50, 0xd8f0b0, 0xf07aa8, Coat::Plain),
        "Spore" => (0xe8dcc8, 0xc8b8d0, 0xfff8ec, 0xd04a48, Coat::Spots),
        "Thorn" => (0x4a7a3a, 0x2a4a34, 0xa8c878, 0xc02848, Coat::Stripes),
        "Grove" => (0xa8c888, 0x6a9a68, 0xf0f4d8, 0x3a6a38, Coat::Plain),
        "Maw" => (0x6aa838, 0x3a6a30, 0xe0f0a0, 0xd83058, Coat::Spots),
        "Hoard" => (0x9a6a3a, 0x6a3a28, 0xd0a870, 0xf0c040, Coat::Stripes),
        "Steel" => (0x98a4b4, 0x4a5064, 0xd8e0ec, 0x60b0ff, Coat::Plain),
        "Golem" => (0xb8906a, 0x707880, 0xe0d0b8, 0x50d0e0, Coat::Cracks),
        "Strings" => (0xf0dcc4, 0xe8e0e8, 0xfff8f0, 0xb02848, Coat::Plain),
        "Gears" => (0xc89a48, 0x8a6a48, 0xf0dca0, 0x50e0d0, Coat::Plain),
        "Blade" if f.family == "insects" => (0x40a0a0, 0x305080, 0xd0f0f0, 0x203040, Coat::Stripes),
        "Blade" => (0xc0ccd8, 0x8a98b8, 0xf0f8ff, 0xa060ff, Coat::Plain),
        "Fire" => (0xff9a30, 0xff5a28, 0xffe890, 0xd02818, Coat::Plain),
        "Water" => (0x58b8f0, 0x2a78c8, 0xd0f4ff, 0x1a50a0, Coat::Marble),
        "Earth" => (0xa89078, 0x6a6460, 0xd8c8a8, 0x70d068, Coat::Cracks),
        "Air" => (0xe0f0f0, 0xa8b8e8, 0xffffff, 0xf0e060, Coat::Marble),
        "Ice" => (0xb8e8ff, 0x78b0e8, 0xf8ffff, 0x4080d0, Coat::Cracks),
        "Swamp" => (0x6aa848, 0x4a6a40, 0xe8e8a0, 0x2a4a28, Coat::Spots),
        "Shell" => (0xe06a48, 0x8a5a58, 0xf8d8b0, 0x5a2828, Coat::Spots),
        "Current" => (0x4a78a0, 0x2a3a68, 0xd8e8e0, 0xf0e050, Coat::Stripes),
        "Drift" => (0xc8a8f0, 0x5a4a90, 0xf4e8ff, 0xf070c0, Coat::Spots),
        "Song" => (0x60c0c0, 0x4a80b8, 0xfff0e4, 0xf08a90, Coat::Scales),
        "Reef" => (0xf08a58, 0xc05080, 0xfff0d0, 0x3a90b0, Coat::Stripes),
        "Silk" => (0xf4ecd8, 0xe8e0f4, 0xffffff, 0xc8a860, Coat::Rings),
        "Dust" => (0xa89070, 0x6a5a70, 0xf0e0c8, 0xe0a040, Coat::Spots),
        "Horn" => (0x3a5a48, 0x2a3850, 0x88a890, 0xe0b048, Coat::Plain),
        "Hive" => (0xf0b830, 0xd88a20, 0xfff0b0, 0x2a2018, Coat::Rings),
        "Swarm" => (0x8a8a40, 0x4a4a30, 0xe0e090, 0xf0f060, Coat::Stripes),
        "Gaze" => (0xd89a90, 0x8a5078, 0xf8e0d8, 0x60e060, Coat::Marble),
        "Page" => (0x7a4a38, 0x4a3050, 0xf4e8d0, 0xf0c050, Coat::Plain),
        "Glass" => (0xc0d8e8, 0xa0a8d8, 0xffffff, 0x70c8ff, Coat::Cracks),
        "Dream" => (0xb090d8, 0x6a5aa8, 0xf4e8ff, 0xffd070, Coat::Marble),
        "Orc" => (0x7a9a58, 0x4a6a48, 0xc0c898, 0x3a4a28, Coat::Plain),
        "Bloodrite" => (0x7a9068, 0x5a5a58, 0xc0c0a0, 0xc02830, Coat::Plain),
        "Lizard" => (0x4a9a88, 0x3a6a80, 0xe0e8b8, 0x284848, Coat::Scales),
        "Sky" => (0xf0d0b0, 0xe8c8b0, 0xfff4e8, 0x4a90c8, Coat::Plain),
        "Underdark" => (0x6a5a88, 0x4a4068, 0xa898c0, 0xe0e0f0, Coat::Plain),
        "Giantkin" => (0xb89a78, 0x788898, 0xe0d0b8, 0x5a4a3a, Coat::Marble),
        _ => (0xa09080, 0x605850, 0xe0d8d0, 0x403830, Coat::Plain),
    }
}

/// Words in a name, the colour they bring, how much of it, and what their marks glow with.
type Said = (&'static [&'static str], u32, f32, Option<u32>);
const SAID: [Said; 16] = [
    (&["red ", "crimson", "blood", "rose"], 0xb02030, 0.55, None),
    (&["gold", "sun", "amber", "honey", "treasure", "hoard"], 0xf0b838, 0.55, None),
    (&["silver", "moon", "mirror", "pearl", "quicksilver"], 0xd8e0f0, 0.60, None),
    (&["black", "night", "shadow", "dusk", "dark", "abyss", "eclipse", "doom", "void", "null"], 0x201c30, 0.62, Some(0xa050ff)),
    (&["frost", "ice", "snow", "winter", "glacier", "cold"], 0xc0e8ff, 0.65, Some(0x60b0ff)),
    (&["fire", "flame", "ember", "inferno", "lava", "volcan", "hell", "burning", "magma"], 0xd84020, 0.50, Some(0xffa030)),
    (&["venom", "acid", "poison", "plague", "bile", "toxic", "rot"], 0x7aa030, 0.40, Some(0xb0f040)),
    (&["bone", "skull", "grave", "ossuary"], 0xe8dcc4, 0.55, None),
    (&["iron", "steel", "armor"], 0x8a94a4, 0.55, None),
    (&["stone", "rock", "boulder", "granite", "mountain"], 0x8a8480, 0.55, None),
    (&["storm", "thunder", "spark", "electric", "lightning"], 0x4a68b8, 0.40, Some(0xf8f070)),
    (&["star", "celestial", "heaven", "dawn", "holy", "light"], 0xfff0c0, 0.45, Some(0xffe080)),
    (&["dream", "arcane", "rune", "witch", "hex"], 0x9068c8, 0.35, Some(0xd090ff)),
    (&["emerald", "jade", "forest", "moss"], 0x3a8a50, 0.40, None),
    (&["sea", "tide", "ocean", "coral", "deep"], 0x2a80a8, 0.25, None),
    (&["rainbow", "prism"], 0xf0a0f0, 0.45, Some(0x80f0ff)),
];

impl Paint {
    pub fn of(f: &Form, d: &mut Dice) -> Paint {
        let t = f.stage as f32 / 20.0;
        let (young, old, pale, mark, mut coat) = line(f);
        let mut main = hex(young).lerp(hex(old), (t * 1.15).min(1.0));
        let (mut pale, mut mark) = (hex(pale), hex(mark));
        let n = f.name.to_ascii_lowercase();
        let has = |w: &[&str]| w.iter().any(|w| n.contains(w));
        for (words, c, much, m) in SAID {
            if has(words) {
                main = main.lerp(hex(c), much);
                pale = pale.lerp(hex(c), much * 0.25);
                if let Some(m) = m {
                    mark = hex(m);
                }
            }
        }
        // (a line's later forms wander from its first colours, unless their name says what they are)
        if !SAID.iter().any(|q| has(q.0)) && !matches!(f.family.as_str(), "beasts" | "undead" | "goblin-kin") {
            let turn = hex([0x3aa0d8, 0xe08a28, 0x8a4ac8, 0x3ab878, 0xd84a7a, 0xe0c040, 0x4a58c8, 0xd8d0c0][(d.unit() * 7.99) as usize]);
            mark = mark.lerp(turn, d.from(0.0, 0.35 + 0.65 * t));
            main = main.lerp(turn, d.from(0.0, 0.10 + 0.22 * t));
        }
        let mut lit = if f.body == "spirit" && (f.family == "spirits" || f.track == "Shrine") { 0.40 } else { 0.0 };
        let mut marks: f32 = if f.stage >= 14 { 1.0 } else if f.stage >= 9 { 0.55 } else { 0.0 };
        if has(&["glow", "rune", "spark", "electric", "lantern", "ember", "star", "eclipse", "arcane", "lava", "magma"]) || matches!(f.track.as_str(), "Flame" | "Golem" | "Current") && f.stage > 3 {
            marks = marks.max(0.7);
        }
        if f.body == "elemental" && matches!(f.track.as_str(), "Fire" | "Air") {
            lit = if f.track == "Fire" { 0.55 } else { 0.25 };
        }
        if has(&["twin", "tiger", "stripe"]) {
            coat = Coat::Stripes;
        }
        // each its own shade
        let main = (main.lerp(mark, d.from(0.0, 0.26)) * d.from(0.78, 1.18)).clamp(Vec3::ZERO, Vec3::ONE);
        let pale = (pale.lerp(main, d.from(0.0, 0.35)) * d.from(0.92, 1.06)).clamp(Vec3::ZERO, Vec3::ONE);
        if matches!(coat, Coat::Plain | Coat::Spots | Coat::Stripes) && matches!(f.body.as_str(), "beast" | "small-beast" | "serpent") && d.unit() < 0.55 {
            coat = [Coat::Plain, Coat::Spots, Coat::Stripes, Coat::Marble][(d.unit() * 3.99) as usize];
        }
        let glow = if marks > 0.0 { mark } else { mark.lerp(Vec3::ONE, 0.3) };
        let eye = hex([0xffd040, 0xff5040, 0x60e0a0, 0x60b0ff, 0xd070ff, 0xf09030][(d.unit() * 5.99) as usize]);
        let cloth = hex([0x8a3a2c, 0x46628a, 0x6a5638, 0x5a4270, 0x3f6a4c, 0x8a6a30, 0x3a3c48, 0xb09a78][(d.unit() * 7.99) as usize]);
        // iron, blackened iron, bronze, bone-pale steel; gold for those who rule
        let metal = if has(&["gold", "king", "queen", "emperor", "empress", "sun"]) { 0xd8a840 } else { [0x98a2b0, 0x4c505e, 0xa87c48, 0xc4c8c8, 0x6a7488][(d.unit() * 4.99) as usize] };
        let iris = if marks > 0.5 { mark.lerp(eye, 0.4) } else { eye };
        let pal = [main, pale, mark.lerp(main * 0.35, 0.55), mark, hex(0xf2e8d4), hex(0xfbf8f2), iris, hex(0x18141c), glow, hex(metal), cloth, hex(0x5a9a3c).lerp(mark, 0.15)];
        Paint { pal, coat, marks, lit, fine: d.from(0.85, 1.2) }
    }

    /// The colour at a place on the skin (by the lumps near it), and how much it glows.
    pub fn at(&self, near: &[&Lump], at: Vec3, n: Vec3) -> (Vec3, f32) {
        // its hues where lumps meet, melted together too
        let (mut sum, mut all, mut own) = (Vec3::ZERO, 0.0f32, 0.0f32);
        for l in near {
            let k = (-field(l, at).max(0.0) * 160.0).exp();
            sum += self.pal[l.hue] * k;
            all += k;
            if l.hue == MAIN {
                own += k;
            }
        }
        let mut c = if all > 1e-6 { sum / all } else { self.pal[MAIN] };
        let own = own / all.max(1e-6);
        let f = self.fine;
        let mut glow = self.lit;
        let warp = (noise(at * 7.0, 3) - 0.5) * 0.10;
        let mark = match self.coat {
            Coat::Plain | Coat::Scales => 0.0,
            Coat::Stripes => smooth(0.25, 0.55, ((at.y + warp + at.z * 0.25) * 34.0 * f).sin()) * smooth(-0.35, 0.35, n.z),
            Coat::Rings => smooth(0.30, 0.50, ((at.y + warp * 0.3) * 46.0 * f).sin()) * smooth(-0.55, 0.0, n.z),
            Coat::Spots => 1.0 - smooth(0.24, 0.32, cells(at * 11.0 * f + Vec3::splat(warp * 3.0), 5).0),
            Coat::Marble => smooth(0.52, 0.72, noise(at * 9.0 * f + Vec3::splat(noise(at * 5.0, 9) * 2.5), 7)) * 0.7,
            Coat::Cracks => {
                let (a, b) = cells(at * 7.0 * f, 11);
                1.0 - smooth(0.02, 0.07, b - a)
            }
        };
        // (paler beneath)
        c = c.lerp(self.pal[PALE], own * smooth(-0.25, -0.85, n.z) * 0.75);
        if self.coat == Coat::Scales {
            let (a, b) = cells(at * 30.0 * f, 17);
            c *= mix(0.72, 1.06, smooth(0.0, 0.16, b - a)) + 0.10 * (0.5 - a);
        }
        c = c.lerp(self.pal[DARK], mark * own.max(0.25) * if self.coat == Coat::Cracks { 0.7 } else { 0.85 });
        if self.marks > 0.0 && own > 0.4 {
            // signs that shine: lines winding over its back and sides
            let q = noise(at * 6.5 * f + Vec3::splat(4.0), 23);
            let line = 1.0 - smooth(0.012, 0.030, (q - 0.5).abs());
            let k = line * smooth(-0.2, 0.3, n.z) * smooth(0.45, 0.60, noise(at * 3.0, 29)) * self.marks;
            c = c.lerp(self.pal[GLOW], k);
            glow = glow.max(k * 0.9);
        }
        c *= 0.93 + 0.14 * noise(at * 24.0, 31);
        // a little darker underneath
        c *= mix(0.86, 1.04, smooth(-1.0, 0.6, n.z));
        (c.clamp(Vec3::ZERO, Vec3::ONE), glow)
    }
}
