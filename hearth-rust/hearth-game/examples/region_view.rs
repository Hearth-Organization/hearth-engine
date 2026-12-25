//! A region of one of Neverdeep's continents at real 1 to 1 scale, built from its design file (Neverdeep
//! `data/world/regions/*.json`): the land's hills, ridges and far mountains, rivers and lakes and the sea, farmland
//! split into fields with hedgerows, woods, roads, walled towns and villages, castles, temples, windmills and
//! bridges, all placed on purpose in the file; only the small detail (each field, tree, house and bump) is filled
//! in by rules that follow it. Drawn in the anime look (toon shading, painted ground streamed sharp up close).
//!
//! `region_view <region.json> <pictures folder> [views]`: views are the file's (by name, comma-separated; default
//! all), plus `map` (straight down over the whole region, for the region's map). SIZE=WxH (default 1920x1080).
//! Positions in the file are feet east (x) and north (y) of the region's middle; heights are feet.

use glam::{Mat4, Quat, Vec3};
use hearth_game::town::{Building, Surface};
use hearth_render::{Camera, Fog, Instanced, Material, MaterialKind, MeshData, Object, Post, Renderer, Scene, Sky, Sun, Vertex, Water};
use serde::Deserialize;
use std::collections::HashMap;

#[path = "region_parts/play.rs"]
mod play;
#[path = "region_parts/people.rs"]
mod people;
#[path = "region_parts/monsters.rs"]
mod monsters;
#[path = "region_parts/talk.rs"]
mod talk;
#[path = "region_parts/deep.rs"]
mod deep;
#[path = "region_parts/colossus.rs"]
mod colossus;
#[path = "region_parts/sea.rs"]
mod sea;
#[path = "region_parts/voyage.rs"]
mod voyage;
#[path = "region_parts/skiff.rs"]
mod skiff;
#[path = "region_parts/arms.rs"]
mod arms;
#[path = "region_parts/things.rs"]
mod things;
#[path = "region_parts/bag.rs"]
mod bag;
#[path = "region_parts/quests.rs"]
mod quests;
#[path = "region_parts/hud.rs"]
mod hud;
#[path = "region_parts/home.rs"]
mod home;
#[path = "region_parts/stock.rs"]
mod stock;
#[path = "region_parts/weather.rs"]
mod weather;
#[path = "region_parts/herd.rs"]
mod herd;
#[path = "region_parts/plants.rs"]
mod plants;
#[path = "region_parts/planet.rs"]
mod planet;
#[path = "region_parts/journey.rs"]
mod journey;
#[path = "labyrinth_view.rs"]
#[allow(dead_code)]
mod labyrinth;
#[path = "region_parts/below.rs"]
mod below;

const FT: f64 = 0.3048;
const R_M: f64 = 6_371_000.0;

// ------------------------------------------------------------------------------------------------ the design file

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Ridge {
    name: String,
    points: Vec<[f64; 2]>,
    /// Feet above the ground around.
    height: f64,
    /// Feet from the crest to the foot.
    width: f64,
    /// 0 rounded hills, 1 sharp anime peaks.
    sharp: f64,
    /// Mesas and buttes instead: flat tops on sheer cliffs in two tiers (the desert's sandstone).
    mesa: bool,
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Hill {
    name: String,
    at: [f64; 2],
    height: f64,
    radius: f64,
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct River {
    name: String,
    points: Vec<[f64; 2]>,
    /// Feet across where it enters and where it leaves.
    width: [f64; 2],
    /// The water's height (feet, the region's middle ground at 0).
    level: f64,
    depth: f64,
    /// Feet of flat meadow along each bank.
    plain: f64,
    /// Molten rock, not water (the demon lands).
    lava: bool,
    /// How much higher than `level` the water stands at each point (feet): it runs downhill.
    rise: Vec<f64>,
}

impl River {
    /// The water's height (metres) `s` metres along its line.
    fn level_at(&self, l: &Line, s: f64) -> f64 {
        if self.rise.len() < 2 {
            return (self.level + self.rise.first().copied().unwrap_or(0.0)) * FT;
        }
        let k = l.acc.partition_point(|a| *a <= s).clamp(1, l.acc.len().min(self.rise.len()) - 1);
        let f = ((s - l.acc[k - 1]) / (l.acc[k] - l.acc[k - 1]).max(1e-6)).clamp(0.0, 1.0);
        (self.level + self.rise[k - 1] + (self.rise[k] - self.rise[k - 1]) * f) * FT
    }
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Lake {
    name: String,
    outline: Vec<[f64; 2]>,
    level: f64,
    depth: f64,
    lava: bool,
    /// Feet the water stands over `level`.
    rise: f64,
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Coast {
    name: String,
    /// The land's outline; the sea is outside it.
    outline: Vec<[f64; 2]>,
    level: f64,
    depth: f64,
    /// Feet of shallow reef shelf off the beach before the sea floor drops away.
    reef: f64,
    /// Feet over which the land eases down to the beach (0: the usual 2,000); small for fjords' sheer sides.
    shore: f64,
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Area {
    name: String,
    outline: Vec<[f64; 2]>,
    /// Woods: broadleaf, pine, mixed. Farmland: the crops' mix (wheat, green, plowed, meadow, vines).
    kind: String,
    /// Woods: 0 to 1 how close the trees stand. Farmland: feet across a field.
    density: f64,
    /// Farmland: the fields' rows run this way (degrees from east).
    angle: f64,
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Dunes {
    name: String,
    outline: Vec<[f64; 2]>,
    /// Feet from trough to crest.
    height: f64,
    /// Feet between crests.
    spacing: f64,
    /// The wind blows toward this way (degrees from east); the dunes' steep slip faces look that way.
    angle: f64,
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Floating {
    name: String,
    at: [f64; 2],
    /// Feet across.
    size: f64,
    /// Feet from the ground below to its grassy top.
    height: f64,
    /// A ring of standing stones on its top.
    shrine: bool,
    /// The sky temple on its top.
    temple: bool,
    seed: u64,
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Road {
    name: String,
    points: Vec<[f64; 2]>,
    /// Feet across.
    width: f64,
    /// paved, dirt, street.
    kind: String,
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Town {
    name: String,
    at: [f64; 2],
    /// capital, town, village.
    kind: String,
    /// Feet from the middle to the wall (or the last houses).
    radius: f64,
    walls: bool,
    /// Rings of streets inside the walls (0: only the roads through it).
    rings: u32,
    /// How far the middle stands over the walls (feet): a hill city, climbing in terraces with cliffs between them,
    /// a ring of streets on each, to the castle on top (0: the town lies flat).
    crown: f64,
    /// The ground's height at a hill city's walls (feet); left out, it's what the ground there is.
    foot: Option<f64>,
    /// Whose way it's built in (`palaces::Order`): its walls' towers and its gates.
    order: String,
    /// A stone harbour outside the walls, from one way round to another (degrees; -90 south): a quay on an arc round
    /// the town, two sea walls closing a basin before it, jetties, ships, cranes and a great light. (The coast's
    /// outline should run along the arc, `QUAY` of the town's radius out.)
    harbor: Option<[f64; 2]>,
    /// Where a hill city's top stands from its middle (feet): its hill leans that way, steep there, long on the other.
    lean: [f64; 2],
    /// Its market squares, beside a street that runs along y through their middle.
    markets: Vec<Market>,
    seed: u64,
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Market {
    at: [f64; 2],
    /// Feet across and along the street.
    size: [f64; 2],
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Castle {
    name: String,
    at: [f64; 2],
    size: f64,
    /// Degrees: which way its gate faces (0 south).
    facing: f64,
    /// A great palace instead of a walled castle.
    grand: bool,
    /// Whose palace (`palaces::Order`): each city's own.
    order: String,
    /// The palace made in Blender (`palace-<city>`), where there's one; the order's own till then.
    made: String,
    seed: u64,
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Thing {
    name: String,
    at: [f64; 2],
    /// windmill, temple, farm, camp, inn, toll, watchtower...
    kind: String,
    /// The road through it (feet), for a toll gate.
    wide: f64,
    facing: f64,
    seed: u64,
    /// Where it leads (a labyrinth's floor), for one that can be gone into.
    to: String,
}

impl Thing {
    /// The floor a mouth in the ground opens on. The planet's own mouths go by their names.
    fn leads(&self) -> Option<&str> {
        if !self.to.is_empty() {
            return Some(&self.to);
        }
        const MOUTHS: &[(&str, &str)] = &[("Old Cellar", "neverdeep-floor-1"), ("Delvers", "neverdeep-floor-1"), ("Singing Drain", "neverdeep-floor-1"), ("Adit", "neverdeep-floor-1"), ("Undertunnel", "neverdeep-floor-1"), ("Maw", "cinder-maw-floor-1"), ("Archivist", "sunken-archive-floor-1"), ("Bat Gate", "sunken-archive-floor-1"), ("Rootgate", "rootdeep-floor-1")];
        MOUTHS.iter().find(|m| self.kind == "mine" && self.name.contains(m.0)).map(|m| m.1)
    }
}

/// Where monsters live (`hearth_game::lairs`).
#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct LairSpot {
    name: String,
    /// About where: it settles on the nearest level, dry ground clear of roads and towns.
    at: [f64; 2],
    /// `lairs::Kind`: stockade, warcamp, web...
    kind: String,
    size: f64,
    /// Degrees: which way its way in faces (0 south).
    facing: f64,
    seed: u64,
    /// Who lives in it: each form's name and how many.
    folk: Vec<(String, u32)>,
}

/// Somebody worth meeting.
#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct KnownSpot {
    name: String,
    trade: String,
    says: Vec<String>,
    /// The hidden thing or lair they're at, or `market` (the first town's), and feet from its middle (its way round).
    by: String,
    off: [f64; 2],
    /// Degrees, from facing out to the south.
    turn: f64,
    /// human, elf, dwarf, beastfolk, demon.
    people: String,
    man: bool,
    old: bool,
    /// skin, hair, eyes, cloth, second, bottom, shoes, horns: "#rrggbb".
    colors: std::collections::BTreeMap<String, String>,
    role: String,
    cloak: bool,
    tall: f64,
}

impl KnownSpot {
    /// Where they stand (metres) and which way they look.
    fn place(&self, land: &Land) -> Option<([f64; 2], f64)> {
        let (c, turn) = if self.by == "market" {
            let m = land.f.towns.first()?.markets.first()?;
            ([m.at[0], m.at[1] - m.size[1] / 2.0], 0.0)
        } else {
            let l = land.f.lairs.iter().find(|l| l.name == self.by)?;
            (l.at, l.facing.to_radians())
        };
        let (s, k) = turn.sin_cos();
        Some(([(c[0] + self.off[0] * k - self.off[1] * s) * FT, (c[1] + self.off[0] * s + self.off[1] * k) * FT], turn + (self.turn - 90.0).to_radians()))
    }
}

/// Monsters out in the open: so many, roaming within `radius` feet.
#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Wild {
    at: [f64; 2],
    radius: f64,
    folk: Vec<(String, u32)>,
}

impl LairSpot {
    /// How far round it the earth is worn, meters.
    fn worn(&self) -> f64 {
        26.0 * self.size.max(if self.kind.starts_with("egg:") { 0.02 } else { 0.5 }).sqrt()
    }

    fn made(&self) -> Option<hearth_game::lairs::Lair> {
        // (or something hidden: `egg:lone-door`)
        if let Some(e) = self.kind.strip_prefix("egg:") {
            let made = hearth_game::lairs::eggs::egg(e, self.seed);
            if made.is_none() {
                eprintln!("{}: no egg is called {e:?}", self.name);
            }
            return made;
        }
        let kind = hearth_game::lairs::Kind::named(&self.kind);
        if kind.is_none() {
            eprintln!("{}: no lair is called {:?}", self.name, self.kind);
        }
        kind.map(|k| hearth_game::lairs::lair(k, self.seed + 3, self.size.max(0.5) as f32))
    }
}

impl Town {
    fn order(&self) -> hearth_game::grand::palaces::Order {
        hearth_game::grand::palaces::Order::named(&self.order).unwrap_or(hearth_game::grand::palaces::Order::Varen)
    }

    /// How much of a spot is its harbour's (0 to 1), and how far out it is (of the radius).
    fn in_harbor(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        let [a0, a1] = self.harbor?;
        let (dx, dy) = (x / FT - self.at[0], y / FT - self.at[1]);
        let rho = (dx * dx + dy * dy).sqrt() / self.radius;
        if !(0.9..2.1).contains(&rho) {
            return None;
        }
        let a = dy.atan2(dx).to_degrees();
        let w = smooth(a0 - 5.0, a0, a) * (1.0 - smooth(a1, a1 + 5.0, a)) * (1.0 - smooth(1.85, 2.1, rho));
        (w > 0.0).then_some((w, rho))
    }

    /// A spot of its harbour, `rho` out toward `a` degrees (metres).
    fn harbor_at(&self, rho: f64, a: f64) -> [f64; 2] {
        let a = a.to_radians();
        [(self.at[0] + a.cos() * rho * self.radius) * FT, (self.at[1] + a.sin() * rho * self.radius) * FT]
    }

    /// A spot of a hill city: `rho` of the way out from its top to its walls, toward `a` (radians). Feet.
    fn spot(&self, rho: f64, a: f64) -> [f64; 2] {
        [self.at[0] + self.lean[0] * (1.0 - rho) + a.cos() * rho * self.radius, self.at[1] + self.lean[1] * (1.0 - rho) + a.sin() * rho * self.radius]
    }

    /// How far out a terrace's edge (`at` by rule) really runs toward `a`.
    fn edge(&self, at: f64, a: f64) -> f64 {
        (0..6).fold(at, |d, _| at - self.warp(a) * smooth(0.1, 0.4, d) * (1.0 - smooth(0.82, 1.0, d)))
    }

    /// The other way: how far out a spot (feet) is, and which way.
    fn polar(&self, x: f64, y: f64) -> (f64, f64) {
        let o = [self.lean[0] / self.radius, self.lean[1] / self.radius];
        let v = [(x - self.at[0]) / self.radius - o[0], (y - self.at[1]) / self.radius - o[1]];
        let (vo, oo, vv) = (v[0] * o[0] + v[1] * o[1], o[0] * o[0] + o[1] * o[1], v[0] * v[0] + v[1] * v[1]);
        let rho = (vo + (vo * vo + (1.0 - oo) * vv).sqrt()) / (1.0 - oo);
        (rho, (v[1] + o[1] * rho).atan2(v[0] + o[0] * rho))
    }

    /// How far a hill city's terraces draw in (+) or bulge out (-) toward `a` (radians; of the town's radius): no hill
    /// is a round cake. The streets keep to them.
    fn warp(&self, a: f64) -> f64 {
        (fbm(a.cos() * 1.1 + 9.0, a.sin() * 1.1 + 9.0, self.seed + 71, 3) as f64 - 0.5) * 0.26 + 0.05 * (a - 1.1).cos()
    }
}

/// Where a fall's stream (or a lavafall's vent) runs to the cliff's edge: a channel cut back into the rim from the lip.
struct Notch {
    /// Which of the region's falls.
    fall: usize,
    /// The lip (metres) and the way back from it, up the stream (a unit vector).
    lip: [f64; 2],
    back: [f64; 2],
    /// How far back it runs, how wide its half is (metres), and its water's (or lava's) height.
    len: f64,
    hw: f64,
    level: f64,
    lava: bool,
    /// Where its water first meets the ground (or water) below, falling free from the lip, and the ground's height
    /// there.
    landing: [f64; 2],
    foot: f64,
}

/// A waterfall or lavafall: a sheet pouring down a cliff from its lip (`from`, feet) to the water or lava below
/// (`to`), `width` feet across. It runs over the rock in a straight line between the two.
#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Fall {
    name: String,
    from: [f64; 2],
    to: [f64; 2],
    width: f64,
    lava: bool,
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Stack {
    name: String,
    at: [f64; 2],
    radius: f64,
    height: f64,
}

/// A marsh: low wet ground broken into winding pools and channels among reed beds, all at one water level.
#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Marsh {
    name: String,
    outline: Vec<[f64; 2]>,
    /// The water's height (feet above the sea).
    level: f64,
    /// 0 to 1 how much of it is open water (0: 0.45).
    pools: f64,
    /// Feet across a typical pool (0: 300).
    size: f64,
    /// Feet the water stands over `level`.
    rise: f64,
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct View {
    name: String,
    /// x, y (feet) and feet above the ground.
    eye: [f64; 3],
    look: [f64; 3],
    /// Instead: on a hill city's street, the ring (1 the highest) and the way round it (degrees; 0 east, -90 south),
    /// looking along it (`look`'s last number: feet up at the far end; 180 more degrees to look back).
    ring: Option<[f64; 2]>,
    /// Instead: behind the hero (HERO=character.json, from the creator) as she walks this way: points (x, y feet),
    /// the camera over her shoulder as in the game.
    walk: Vec<[f64; 2]>,
    /// Feet along `walk` she's gone when the picture's taken (or the clip starts).
    from: f64,
    /// Instead: `eye` and `look` are from this lair's middle, its way in to the south.
    lair: String,
    /// Degrees across the picture's height.
    fov: f64,
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct RegionFile {
    name: String,
    continent: String,
    look: String,
    /// Longitude, latitude on the world map.
    place: [f64; 2],
    /// Feet from the middle to the detailed square's edge.
    half: f64,
    /// The middle ground's height above the sea (feet).
    base: f64,
    /// Feet up and down of the rolling ground between the designed hills.
    rolling: f64,
    /// The planet's own lie of the land, feet over `base`: a grid over the square (its south edge first), and a wide one out
    /// to the horizon (a million feet each way).
    lift: Vec<Vec<f64>>,
    lift_far: Vec<Vec<f64>>,
    /// What the ground's made of here: a kind, its colour, how much of it.
    ground: Vec<(String, String, f64)>,
    ridges: Vec<Ridge>,
    hills: Vec<Hill>,
    rivers: Vec<River>,
    lakes: Vec<Lake>,
    coast: Option<Coast>,
    /// More land in the sea (a coast's level and depth go for all of them).
    islands: Vec<Coast>,
    woods: Vec<Area>,
    farmland: Vec<Area>,
    roads: Vec<Road>,
    towns: Vec<Town>,
    castles: Vec<Castle>,
    things: Vec<Thing>,
    lairs: Vec<LairSpot>,
    /// Hidden things for those who look; they settle after the lairs, the same way.
    eggs: Vec<LairSpot>,
    wilds: Vec<Wild>,
    /// People known for something, by a market or a hidden place.
    known: Vec<KnownSpot>,
    dunes: Vec<Dunes>,
    /// Stones floating in the sky (Aurelan's).
    floating: Vec<Floating>,
    /// Sea stacks: pillars of rock standing out of the sea.
    stacks: Vec<Stack>,
    /// Marshes: pools and channels among reed beds.
    marshes: Vec<Marsh>,
    /// Waterfalls and lavafalls.
    falls: Vec<Fall>,
    /// The town houses' kind when not the look's own: "stilt" (huts on posts, for marsh and shore towns), "dwarf".
    houses: String,
    /// How many lone trees stand on open ground, over the look's own (0: keep the look's).
    wild_trees: f64,
    views: Vec<View>,
    /// day, evening, sunset.
    time: String,
    /// The region's own colours for what its great buildings are made of ("PaleStone", "Slate", "Banner", "Gold"...).
    tints: HashMap<String, [f32; 3]>,
}

/// How far out a harbour's quay stands, and its sea walls (of the town's radius).
const QUAY: f64 = 1.10;
const MOLE: f64 = 1.78;

// ------------------------------------------------------------------------------------------------ noise

fn hash(x: i64, y: i64, k: u64) -> f32 {
    let mut h = (x as u64).wrapping_mul(0x9E3779B97F4A7C15) ^ (y as u64).wrapping_mul(0xC2B2AE3D27D4EB4F) ^ k.wrapping_mul(0x165667B19E3779F9);
    h ^= h >> 31;
    h = h.wrapping_mul(0xBF58476D1CE4E5B9);
    h ^= h >> 29;
    (h & 0xFFFFFF) as f32 / 16777215.0
}
fn vnoise(x: f64, y: f64, k: u64) -> f32 {
    let (xi, yi) = (x.floor() as i64, y.floor() as i64);
    let (fx, fy) = ((x - xi as f64) as f32, (y - yi as f64) as f32);
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let a = hash(xi, yi, k) + (hash(xi + 1, yi, k) - hash(xi, yi, k)) * sx;
    let b = hash(xi, yi + 1, k) + (hash(xi + 1, yi + 1, k) - hash(xi, yi + 1, k)) * sx;
    a + (b - a) * sy
}
fn fbm(x: f64, y: f64, k: u64, oct: u32) -> f32 {
    let (mut s, mut a, mut f, mut t) = (0.0, 1.0, 1.0, 0.0);
    for o in 0..oct {
        s += vnoise(x * f, y * f, k + o as u64) * a;
        t += a;
        a *= 0.5;
        f *= 2.03;
    }
    s / t
}
fn ridged(x: f64, y: f64, k: u64, oct: u32) -> f64 {
    let (mut s, mut a, mut f, mut t) = (0.0, 1.0, 1.0, 0.0);
    for o in 0..oct {
        let n = 1.0 - (2.0 * vnoise(x * f, y * f, k + o as u64) as f64 - 1.0).abs();
        s += n * n * a;
        t += a;
        a *= 0.5;
        f *= 2.1;
    }
    s / t
}
fn smooth(e0: f64, e1: f64, x: f64) -> f64 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

// ------------------------------------------------------------------------------------------------ shapes

/// A line through points (metres), with its lengths so far and its box.
#[derive(Clone)]
struct Line {
    p: Vec<[f64; 2]>,
    acc: Vec<f64>,
    lo: [f64; 2],
    hi: [f64; 2],
}

impl Line {
    fn new(pts: &[[f64; 2]]) -> Line {
        let p: Vec<[f64; 2]> = pts.iter().map(|q| [q[0] * FT, q[1] * FT]).collect();
        let mut acc = vec![0.0];
        for k in 1..p.len() {
            let d = ((p[k][0] - p[k - 1][0]).powi(2) + (p[k][1] - p[k - 1][1]).powi(2)).sqrt();
            acc.push(acc[k - 1] + d);
        }
        let mut lo = [f64::MAX; 2];
        let mut hi = [f64::MIN; 2];
        for q in &p {
            for i in 0..2 {
                lo[i] = lo[i].min(q[i]);
                hi[i] = hi[i].max(q[i]);
            }
        }
        Line { p, acc, lo, hi }
    }
    fn len(&self) -> f64 {
        *self.acc.last().unwrap_or(&0.0)
    }
    fn near_box(&self, x: f64, y: f64, r: f64) -> bool {
        x > self.lo[0] - r && x < self.hi[0] + r && y > self.lo[1] - r && y < self.hi[1] + r
    }
    /// Distance to the line and how far along it the nearest point is.
    fn dist(&self, x: f64, y: f64) -> (f64, f64) {
        let mut best = (f64::MAX, 0.0);
        for k in 1..self.p.len() {
            let (a, b) = (self.p[k - 1], self.p[k]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let l2 = dx * dx + dy * dy;
            let t = if l2 > 0.0 { (((x - a[0]) * dx + (y - a[1]) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
            let (px, py) = (a[0] + dx * t, a[1] + dy * t);
            let d = ((x - px).powi(2) + (y - py).powi(2)).sqrt();
            if d < best.0 {
                best = (d, self.acc[k - 1] + t * l2.sqrt());
            }
        }
        best
    }
    /// The point and direction `s` metres along.
    fn at(&self, s: f64) -> ([f64; 2], [f64; 2]) {
        let s = s.clamp(0.0, self.len());
        for k in 1..self.p.len() {
            if s <= self.acc[k] || k == self.p.len() - 1 {
                let seg = (self.acc[k] - self.acc[k - 1]).max(1e-9);
                let t = ((s - self.acc[k - 1]) / seg).clamp(0.0, 1.0);
                let (a, b) = (self.p[k - 1], self.p[k]);
                return ([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t], [(b[0] - a[0]) / seg, (b[1] - a[1]) / seg]);
            }
        }
        (self.p[0], [1.0, 0.0])
    }
}

/// A closed outline (metres): inside test and signed distance (+ inside).
#[derive(Clone)]
struct Shape {
    line: Line,
}

impl Shape {
    fn new(pts: &[[f64; 2]]) -> Shape {
        let mut p = pts.to_vec();
        if let Some(f) = p.first().cloned() {
            p.push(f);
        }
        Shape { line: Line::new(&p) }
    }
    fn inside(&self, x: f64, y: f64) -> bool {
        let p = &self.line.p;
        let mut c = false;
        for k in 1..p.len() {
            let (a, b) = (p[k - 1], p[k]);
            if (a[1] > y) != (b[1] > y) && x < a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) {
                c = !c;
            }
        }
        c
    }
    fn sdist(&self, x: f64, y: f64) -> f64 {
        let d = self.line.dist(x, y).0;
        if self.inside(x, y) { d } else { -d }
    }
}

// ------------------------------------------------------------------------------------------------ the land

/// What the ground is, cell by cell (2 m squares over the detailed square): fields, woods, roads.
struct Cover {
    n: usize,
    half: f64,
    cell: f64,
    /// Field number (0: none) and metres to its edge (decimetres).
    field: Vec<u16>,
    field_edge: Vec<u8>,
    /// Woods: which (0 none).
    wood: Vec<u8>,
    /// Metres to the nearest road's middle (decimetres, 255 far) and which road.
    road_d: Vec<u8>,
    road_k: Vec<u8>,
}

impl Cover {
    fn idx(&self, x: f64, y: f64) -> Option<usize> {
        let (i, j) = (((x + self.half) / self.cell).floor(), ((y + self.half) / self.cell).floor());
        if i < 0.0 || j < 0.0 || i >= self.n as f64 || j >= self.n as f64 {
            return None;
        }
        Some(j as usize * self.n + i as usize)
    }
    /// The road distance (metres) smoothly between cells.
    fn road_dist(&self, x: f64, y: f64) -> (f64, usize) {
        let (gx, gy) = ((x + self.half) / self.cell - 0.5, (y + self.half) / self.cell - 0.5);
        let (i, j) = (gx.floor(), gy.floor());
        if i < 0.0 || j < 0.0 || i >= (self.n - 1) as f64 || j >= (self.n - 1) as f64 {
            return (25.5, 0);
        }
        let (fx, fy) = (gx - i, gy - j);
        let k = j as usize * self.n + i as usize;
        let v = |k: usize| self.road_d[k] as f64 / 10.0;
        let d = (v(k) * (1.0 - fx) + v(k + 1) * fx) * (1.0 - fy) + (v(k + self.n) * (1.0 - fx) + v(k + self.n + 1) * fx) * fy;
        (d, self.road_k[k] as usize)
    }
}

struct Land {
    f: RegionFile,
    ridges: Vec<(Line, Ridge)>,
    rivers: Vec<(Line, River)>,
    lakes: Vec<(Shape, Lake)>,
    coast: Option<(Shape, Coast)>,
    islands: Vec<(Shape, Coast)>,
    roads: Vec<(Line, Road, Vec<f64>)>,
    towns: Vec<Town>,
    castles: Vec<Castle>,
    woods: Vec<(Shape, Area)>,
    farms: Vec<(Shape, Area)>,
    dunes: Vec<(Shape, Dunes)>,
    marshes: Vec<(Shape, Marsh)>,
    cover: Option<Cover>,
    /// The town and castle pads' heights (metres), worked out before the pads flatten the ground.
    pads: Vec<([f64; 2], f64, f64, f64)>,
    /// The pools at the feet of waterfalls that don't land in a river or lake: where, how wide (metres), the water's
    /// height (metres).
    pools: Vec<([f64; 2], f64, f64)>,
    /// Streams running out of those pools, downhill to other water: points along the bed (x, y, the bed's height,
    /// metres), with the whole stream's box for a quick test.
    streams: Vec<(Vec<[f64; 3]>, [f64; 4])>,
    /// The notches the falls' streams cut through their cliffs' rims.
    notches: Vec<Notch>,
}

impl Land {
    /// The ground before the towns, roads, rivers, lakes and sea shape it (metres, the middle near 0).
    fn raw(&self, x: f64, y: f64) -> f64 {
        self.raw_of(x, y)
    }

    /// The planet's lie of the land (metres over the square's middle): smoothly between its grid's points, and past the
    /// square's edges on into the wide one.
    fn lift(&self, x: f64, y: f64) -> f64 {
        fn grid(g: &[Vec<f64>], half: f64, x: f64, y: f64) -> f64 {
            let n = g.len();
            let at = |v: f64| ((v / half * 0.5 + 0.5).clamp(0.0, 1.0)) * (n - 1) as f64;
            let (gx, gy) = (at(x), at(y));
            let (i, j) = ((gx.floor() as usize).min(n - 2), (gy.floor() as usize).min(n - 2));
            let (fx, fy) = (gx - i as f64, gy - j as f64);
            let p = |i: i64, j: i64| g[j.clamp(0, n as i64 - 1) as usize][i.clamp(0, n as i64 - 1) as usize];
            let spline = |a: f64, b: f64, c: f64, d: f64, t: f64| b + 0.5 * t * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a)));
            let rows = [-1i64, 0, 1, 2].map(|k| { let j = j as i64 + k; let i = i as i64; spline(p(i - 1, j), p(i, j), p(i + 1, j), p(i + 2, j), fx) });
            spline(rows[0], rows[1], rows[2], rows[3], fy)
        }
        if self.f.lift.len() < 2 {
            return 0.0;
        }
        let half = self.f.half * FT;
        let near = grid(&self.f.lift, half, x, y);
        let out = (x.abs().max(y.abs()) - half).max(0.0);
        if out <= 0.0 || self.f.lift_far.len() < 2 {
            return near * FT;
        }
        let far = grid(&self.f.lift_far, 1_000_000.0 * FT, x, y);
        (near + (far - near) * smooth(0.0, 12_000.0, out)) * FT
    }

    fn raw_of(&self, x: f64, y: f64) -> f64 {
        let roll = self.f.rolling * FT;
        let lift = self.lift(x, y);
        // (each square of the planet its own bumps, running on over its east and west edges)
        let (ex, ey) = (x, y);
        let (x, y) = if self.f.lift.is_empty() { (x, y) } else { let [lon, lat] = self.f.place; (x + lon * lat.to_radians().cos() * 111_195.0, y + lat * 111_195.0) };
        let mut h = lift + (fbm(x / 1700.0, y / 1700.0, 11, 5) as f64 - 0.5) * roll * 2.0 + (fbm(x / 260.0, y / 260.0, 23, 3) as f64 - 0.5) * roll * 0.25 + (fbm(x / 40.0, y / 40.0, 29, 3) as f64 - 0.5) * 0.6;
        let (px, py) = (x, y);
        let (x, y) = (ex, ey);
        for (l, r) in &self.ridges {
            let w = r.width * FT;
            if !l.near_box(x, y, w * 1.3) {
                continue;
            }
            let (d, s) = l.dist(x, y);
            if d > w * 1.3 {
                continue;
            }
            let f = 1.0 - smooth(0.0, w * 1.25, d + (fbm(px / 900.0, py / 900.0, 41, 3) as f64 - 0.5) * w * 0.5);
            let crest = 0.7 + 0.6 * fbm(s / 2400.0, 0.5, 43, 3) as f64;
            if r.mesa {
                // flat tops on cliffs, a lower bench and the top tier, broken into buttes by the noise in `f`
                // `sharp` on a mesa makes its cliffs steeper (0: the old gentle slopes, 1: near sheer walls)
                let k = 1.0 - 0.85 * r.sharp.clamp(0.0, 1.0);
                let tiers = smooth(0.35 - 0.05 * k, 0.35 + 0.05 * k, f) * 0.62 + smooth(0.59 - 0.04 * k, 0.59 + 0.04 * k, f) * 0.38;
                let top = 0.92 + 0.08 * fbm(px / 500.0, py / 500.0, 49, 2) as f64;
                h += r.height * FT * (0.8 + 0.2 * crest) * tiers * top;
                continue;
            }
            let peaks = ridged(px / 3200.0, py / 3200.0, 47, 5);
            let body = f.powf(1.2 + r.sharp * 0.6);
            h += r.height * FT * crest * body * (1.0 - r.sharp * 0.45 + r.sharp * 0.9 * peaks);
        }
        h += self.hills_at(x, y);
        // sand seas: rows of dunes across the wind, a long gentle back and a steep slip face, the crests wandering
        // and breaking, big and small, on broad swells
        for (sh, du) in &self.dunes {
            let sp = du.spacing * FT;
            if !sh.line.near_box(x, y, sp * 2.0) && !sh.inside(x, y) {
                continue;
            }
            let fade = smooth(-sp * 0.3, sp * 1.5, sh.sdist(x, y));
            if fade <= 0.0 {
                continue;
            }
            let a = du.angle.to_radians();
            let (ca, sa) = (a.cos(), a.sin());
            let (u, v) = (x * ca + y * sa, -x * sa + y * ca);
            let warp = (fbm(v / (sp * 2.2), u / (sp * 4.0), 401, 3) as f64 - 0.5) * sp * 1.6 + (fbm(x / (sp * 0.7), y / (sp * 0.7), 403, 2) as f64 - 0.5) * sp * 0.25;
            let ph = (u + warp) / sp;
            let f = ph - ph.floor();
            let prof = if f < 0.76 { let t = f / 0.76; t * t * (3.0 - 2.0 * t) } else { let t = (f - 0.76) / 0.24; 1.0 - t.powf(0.65) };
            let size = 0.5 + 0.7 * fbm(v / (sp * 3.0), u / (sp * 3.0), 407, 3) as f64;
            let swell = fbm(x / (sp * 6.0), y / (sp * 6.0), 409, 3) as f64;
            h += du.height * FT * fade * (prof * size + swell * 0.9);
        }
        h
    }

    /// The designed hills' rise at a spot (metres).
    fn hills_at(&self, x: f64, y: f64) -> f64 {
        let mut h = 0.0;
        for hl in &self.f.hills {
            let (dx, dy) = (x - hl.at[0] * FT, y - hl.at[1] * FT);
            let rr = hl.radius * FT;
            let d2 = (dx * dx + dy * dy) / (rr * rr);
            if d2 < 9.0 {
                h += hl.height * FT * (-d2 * 1.6).exp() * (0.85 + 0.3 * fbm(x / 300.0, y / 300.0, 53, 3) as f64);
            }
        }
        h
    }

    /// A hill city's terraces at a spot: their height (metres) and how much of the ground they make (0 to 1).
    fn terraces(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        let t = self.towns.iter().find(|t| t.crown > 0.0)?;
        let (d, a) = t.polar(x / FT, y / FT);
        if d > 1.6 {
            return None;
        }
        // the cliffs wander in and out a little, and are broken into buttresses
        let f = d + t.warp(a) * smooth(0.1, 0.4, d) * (1.0 - smooth(0.82, 1.0, d)) + (fbm(x / 45.0, y / 45.0, t.seed + 75, 2) as f64 - 0.5) * 0.03 + (fbm(x / 13.0, y / 13.0, t.seed + 73, 2) as f64 - 0.5) * 0.012;
        // each terrace's edge (of the town's radius) and how much of the climb its cliff is
        let mut up = 0.0;
        for (edge, part) in [(0.330, 0.30), (0.465, 0.21), (0.575, 0.17), (0.685, 0.14), (0.795, 0.10)] {
            up += part * (1.0 - smooth(edge - 0.012, edge + 0.018, f));
        }
        up += 0.08 * (1.0 - d.min(1.0));
        let foot = t.foot.unwrap_or(0.0) * FT;
        Some((foot + up * t.crown * FT, 1.0 - smooth(1.02, 1.5, d)))
    }

    /// The ground's height (metres, the middle near 0), every feature shaped in.
    fn height(&self, x: f64, y: f64) -> f64 {
        let mut h = self.raw(x, y);
        // town and castle pads: the ground eased flat to the pad's height
        for (c, r, level, dome) in &self.pads {
            let d = ((x - c[0]).powi(2) + (y - c[1]).powi(2)).sqrt();
            if d < r * 1.5 {
                let w = 1.0 - smooth(r * 0.85, r * 1.5, d);
                let gentle = (fbm(x / 160.0, y / 160.0, 59, 3) as f64 - 0.5) * 2.0;
                let rise = dome * (1.0 - (d / r).min(1.0).powi(2));
                h = h + (level + gentle + rise - h) * w;
            }
        }
        if let Some((level, w)) = self.terraces(x, y) {
            h += (level - h) * w;
        }
        // roads: graded to an even slope along them
        for (l, r, prof) in &self.roads {
            let hw = r.width * FT / 2.0;
            if !l.near_box(x, y, hw + 14.0) {
                continue;
            }
            let (d, s) = l.dist(x, y);
            if d < hw + 14.0 {
                let w = 1.0 - smooth(hw + 1.0, hw + 14.0, d);
                let k = ((s / 20.0) as usize).min(prof.len().saturating_sub(2));
                let f = (s / 20.0 - k as f64).clamp(0.0, 1.0);
                let target = prof[k] + (prof[k + 1] - prof[k]) * f;
                h = h + (target - h) * w;
            }
        }
        // rivers: a channel below the water, flat meadows along the banks, nothing lower than the banks nearby
        for (l, r) in &self.rivers {
            let plain = r.plain * FT;
            if !l.near_box(x, y, plain + if r.lava { 1000.0 } else { 400.0 }) {
                continue;
            }
            let (d, s) = l.dist(x, y);
            let t = s / l.len().max(1.0);
            let hw = (r.width[0] + (r.width[1] - r.width[0]) * t) * FT / 2.0 * (0.9 + 0.2 * fbm(s / 300.0, 0.0, 61, 2) as f64);
            let level = r.level_at(l, s);
            let chan = |d: f64| level - r.depth * FT * (1.0 - (d / hw).powi(2)) - 0.4;
            if !r.lava && d < hw + plain + 400.0 {
                // The bank, and the channel climbing up to it over its last few metres: the ground has no step
                // at the water's edge, so the shore is a smooth curve along the river (a step drawn on a grid of
                // points comes out as a staircase).
                let dd = d.max(hw);
                let bank = level + 1.1 + (dd - hw) * 0.012 + (fbm(x / 70.0, y / 70.0, 67, 2) as f64 - 0.5) * 0.5;
                let w = 1.0 - smooth(hw, hw + plain, dd);
                let out = (h + (bank - h) * w).max(level + 0.7 + (dd - hw).min(4.0) * 0.1);
                // (a hill city's own bank is a stone quay: a promenade a little over the water, its edge held by a wall)
                let out = if self.quay(x, y) { out.max(level + 0.7 + 2.9 * smooth(hw - 4.0, hw - 1.0, d)) } else { out };
                h = if self.quay(x, y) && d > hw - 4.0 {
                    out
                } else if d < hw {
                    let c = chan(d);
                    c + (out - c) * smooth(hw - (hw * 0.4).min(6.0), hw, d)
                } else {
                    out
                };
            } else if d < hw {
                // a lava channel climbs to the foot of its gorge wall over its last few metres too: no step, so the
                // lava's edge runs along the wall in a smooth curve, not in the ground's straight pieces
                let c = chan(d);
                let wall0 = level + 1.5 + (fbm(x / 18.0, y / 18.0, 69, 3) as f64 - 0.5) * 3.0;
                let out0 = h.min(wall0).max(level + 0.8);
                h = c + (out0 - c) * smooth(hw - (hw * 0.3).min(8.0), hw, d);
            } else if r.lava && d < hw + 950.0 {
                // molten rock runs in a gorge: black rock walls rising steeply from the flow, opening into a
                // wider valley where it cuts through high ground (no slot through the mountains)
                let e = d - hw;
                let wall = level + 1.5 + e * 0.45 + (e / 110.0).powi(2) * 38.0 + (fbm(x / 18.0, y / 18.0, 69, 3) as f64 - 0.5) * 3.0;
                h = h.min(wall).max(level + 0.8);
            }
        }
        for (sh, lk) in &self.lakes {
            if !sh.line.near_box(x, y, 300.0) {
                continue;
            }
            let sd = sh.sdist(x, y);
            let level = lk.level * FT;
            if sd > 0.0 {
                h = level - (0.6 + sd * 0.05).min(lk.depth * FT);
                if !lk.lava {
                    // climbing to the shore over its last few metres: no step at the water's edge
                    h += (level + 0.6 - h) * (1.0 - smooth(0.0, 6.0, sd));
                }
            } else if lk.lava && sd > -90.0 {
                // a lava lake's shore: a rim of black rock standing up round it
                // (a low lip, sloping gently: a high wall rising away from the lava hid its own glowing shore)
                let rim = level + 1.0 + (-sd) * 0.07 + (fbm(x / 20.0, y / 20.0, 73, 3) as f64 - 0.5) * 2.0;
                let w = 1.0 - smooth(40.0, 90.0, -sd);
                h = (h + (rim - h) * w).max(level + 0.8);
            } else if sd > -300.0 && !lk.lava {
                let shore = level + 0.6 + (-sd) * 0.02;
                let w = 1.0 - smooth(0.0, 300.0, -sd);
                h = h + (shore - h) * w;
                h = h.max(level + 0.5);
            }
        }
        if let Some((sd, c)) = self.sea(x, y) {
            let level = c.level * FT;
            let reef = c.reef * FT;
            if sd < 0.0 && -sd < reef {
                // the reef shelf: a shallow lagoon floor of sand and coral heads, a lip at its outer edge
                let heads = ((fbm(x / 9.0, y / 9.0, 421, 3) as f64 - 0.55) * 4.0).clamp(0.0, 1.0) * 1.1;
                let lip = smooth(reef * 0.75, reef * 0.95, -sd) * 0.9;
                h = level - 1.6 - (fbm(x / 120.0, y / 120.0, 423, 3) as f64) * 1.2 + heads + lip - smooth(0.0, 25.0, -sd) * 0.0;
                h = h.min(level - 0.35);
                // a gentle beach into the lagoon
                h = h.max(level - (-sd) * 0.06 - 0.3);
            } else if sd < 0.0 {
                let fall = if c.shore > 0.0 { 0.6 } else { 0.08 };
                h = level - (0.5 + (-sd - reef) * fall + if reef > 0.0 { 2.4 } else { 0.0 }).min(c.depth * FT);
            }
            if sd < 0.0 {
                // up to the beach over the last few metres: no step at the water's edge
                h += (level + 0.4 - h) * (1.0 - smooth(0.0, 6.0, -sd));
            } else if sd < if c.shore > 0.0 { c.shore * FT } else { 600.0 } {
                let reach = if c.shore > 0.0 { c.shore * FT } else { 600.0 };
                let shore = level + 0.4 + sd * 0.012;
                // (a hill city climbs right from its quay)
                let w = (1.0 - smooth(0.0, reach, sd)) * (1.0 - self.terraces(x, y).map(|t| t.1).unwrap_or(0.0));
                h = h + (shore - h) * w;
            }
        }
        // a harbour: a level quay, and deep water right up to its wall
        for t in &self.towns {
            let Some((w, rho)) = t.in_harbor(x, y) else { continue };
            let level = self.coast.as_ref().map(|c| c.1.level).unwrap_or(0.0) * FT;
            let edge = (rho - QUAY) * t.radius * FT;
            if rho > 1.0 {
                let want = level + 3.4 - 10.0 * smooth(-1.6, 0.4, edge);
                h += (want - h) * w * smooth(1.0, 1.02, rho);
            }
        }
        // marshes: the ground eased down to just about the water, rising a little into reed beds and hummocks and
        // dipping under it into winding pools and channels
        for (sh, m) in &self.marshes {
            if !sh.line.near_box(x, y, 400.0) && !sh.inside(x, y) {
                continue;
            }
            let w = smooth(-350.0, 250.0, sh.sdist(x, y));
            if w <= 0.0 {
                continue;
            }
            let (level, pools, size) = (m.level * FT, if m.pools > 0.0 { m.pools } else { 0.45 }, if m.size > 0.0 { m.size * FT } else { 300.0 * FT });
            let warp = (fbm(x / (size * 3.0), y / (size * 3.0), 455, 2) as f64 - 0.5) * size * 1.5;
            let n = fbm((x + warp) / size, (y - warp) / size, 451, 4) as f64 * 0.8 + fbm(x / (size * 0.25), y / (size * 0.25), 453, 2) as f64 * 0.2;
            // fbm's middle is near 0.5: shift it so about `pools` of the ground lies under the water
            let t = (n - 0.5) * 3.2 + 0.5 - pools;
            // the designed hills still rise out of it as islands
            let target = level + (t * 7.0).clamp(-2.6, 2.4) + (fbm(x / 6.0, y / 6.0, 457, 2) as f64 - 0.5) * 0.25 + self.hills_at(x, y);
            h = h + (target - h) * w;
        }
        // sea stacks: pillars of rock standing straight up out of the water, a little wider at the foot
        for st in &self.f.stacks {
            let (cx, cy, r) = (st.at[0] * FT, st.at[1] * FT, st.radius * FT);
            let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
            if d < r * 1.4 {
                let wob = 1.0 + (fbm(x / 14.0, y / 14.0, 431, 3) as f64 - 0.5) * 0.35;
                let t = (d * wob / r).min(1.4);
                let top = st.height * FT * (1.0 - (t / 1.15).powi(8)).max(0.0) + (fbm(x / 8.0, y / 8.0, 433, 2) as f64 - 0.5) * 2.0;
                let base = self.sea(x, y).map(|(_, c)| c.level * FT).unwrap_or(0.0);
                if t < 1.15 {
                    h = h.max(base + top);
                }
            }
        }
        // waterfall pools: a bowl under the water, its rim climbing to the ground round it
        for &(c, r, level) in &self.pools {
            let d = ((x - c[0]).powi(2) + (y - c[1]).powi(2)).sqrt();
            if d < r * 1.6 {
                let wob = (fbm(x / 9.0, y / 9.0, 461, 2) as f64 - 0.5) * r * 0.25;
                let dd = d + wob;
                // (its rim climbs steeply: a gentle one cut the cliff behind it back)
                let bowl = if dd < r { level - 0.3 - 9.0 * (1.0 - (dd / r).powi(2)) } else { level - 0.3 + (dd - r) * 1.5 };
                h = h.min(bowl);
            }
        }
        // the streams out of them: a channel a few metres wide, its banks climbing gently
        for (pts, bx) in &self.streams {
            if x < bx[0] - 12.0 || x > bx[2] + 12.0 || y < bx[1] - 12.0 || y > bx[3] + 12.0 {
                continue;
            }
            for w in pts.windows(2) {
                let (a, b) = (w[0], w[1]);
                if (x - a[0]).abs() > 16.0 && (x - b[0]).abs() > 16.0 && (x - a[0]).signum() == (x - b[0]).signum() {
                    continue;
                }
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let l2 = (dx * dx + dy * dy).max(1e-6);
                let t = (((x - a[0]) * dx + (y - a[1]) * dy) / l2).clamp(0.0, 1.0);
                let d = ((x - a[0] - dx * t).powi(2) + (y - a[1] - dy * t).powi(2)).sqrt();
                if d < 12.0 {
                    let bed = a[2] + (b[2] - a[2]) * t;
                    let hw = 2.6 + (fbm(x / 20.0, y / 20.0, 497, 2) as f64 - 0.5) * 1.2;
                    h = h.min(if d < hw { bed - 0.5 * (1.0 - (d / hw).powi(2)) } else { bed + (d - hw) * 0.8 });
                }
            }
        }
        // falls' notches: a channel through the rim, its bed under the stream, its banks climbing to the rim
        for n in &self.notches {
            let (px, py) = (x - n.lip[0], y - n.lip[1]);
            let t = px * n.back[0] + py * n.back[1];
            if t < -12.0 || t > n.len {
                continue;
            }
            let d = (px * n.back[1] - py * n.back[0]).abs() + (fbm(x / 7.0, y / 7.0, 467, 2) as f64 - 0.5) * n.hw * 0.4;
            if d < n.hw * 2.0 {
                let bed = n.level - 0.8 - 1.2 * (1.0 - (d / n.hw).min(1.0).powi(2));
                let cut = if d < n.hw { bed } else { n.level - 0.8 + (d - n.hw) * 2.5 };
                h = h.min(cut);
            }
        }
        h
    }

    /// Whether a spot is on the water side of a hill city's walls (its quay, where a river passes).
    fn quay(&self, x: f64, y: f64) -> bool {
        self.towns.iter().any(|t| t.crown > 0.0 && {
            let (rho, a) = t.polar(x / FT, y / FT);
            rho < 1.32 && a.sin() < -0.55
        })
    }

    /// Where the planet bends away from the middle (metres down).
    fn drop(x: f64, y: f64) -> f64 {
        (x * x + y * y) / (2.0 * R_M)
    }

    /// The water's height (metres) of the marsh a spot is in or near.
    fn marsh_level(&self, x: f64, y: f64) -> Option<f64> {
        self.marshes.iter().find(|(sh, _)| sh.sdist(x, y) > -300.0).map(|(_, m)| m.level * FT)
    }

    /// Whether what's there is molten rock, not water.
    fn molten(&self, x: f64, y: f64) -> bool {
        self.rivers.iter().any(|(l, r)| r.lava && l.near_box(x, y, 200.0) && l.dist(x, y).0 < r.width[0].max(r.width[1]) * FT) || self.lakes.iter().any(|(sh, lk)| lk.lava && sh.line.near_box(x, y, 50.0) && sh.sdist(x, y) > -30.0)
    }

    fn water_level_near(&self, x: f64, y: f64) -> Option<f64> {
        self.water_level_around(x, y, 0.0)
    }

    /// How much a spot is lit by the molten rock beside it (0 to 1): full at a lava river's or lava lake's edge,
    /// dying away over a few dozen metres up its banks.
    fn lava_heat(&self, x: f64, y: f64) -> f64 {
        // each source of glow on its own, the brightest kept: taking only the nearest one's left a straight seam
        // where one source's reach met another's
        let here = self.height(x, y);
        let mut heat: f64 = 0.0;
        let bank = |d: f64, up: f64| ((-d / 6.0).exp() * 0.85 + (-d / 28.0).exp() * 0.15) * (-up / 9.0).exp();
        for (l, r) in &self.rivers {
            if !r.lava || !l.near_box(x, y, 300.0) {
                continue;
            }
            let (d, s) = l.dist(x, y);
            let t = s / l.len().max(1.0);
            let hw = (r.width[0] + (r.width[1] - r.width[0]) * t) * FT / 2.0 * (0.9 + 0.2 * fbm(s / 300.0, 0.0, 61, 2) as f64);
            heat = heat.max(bank((d - hw).max(0.0), (here - r.level_at(l, s)).max(0.0)));
        }
        for n in self.notches.iter().filter(|n| n.lava) {
            // the vent's channel glows like a little lava river
            let (px, py) = (x - n.lip[0], y - n.lip[1]);
            let t = (px * n.back[0] + py * n.back[1]).clamp(0.0, n.len);
            let d = ((px - n.back[0] * t).powi(2) + (py - n.back[1] * t).powi(2)).sqrt();
            heat = heat.max(bank((d - n.hw).max(0.0), (here - n.level).max(0.0)));
        }
        for (k, fall) in self.f.falls.iter().enumerate().filter(|(_, f)| f.lava) {
            // a lavafall lights the cliff it pours down, a long way to either side, fading softly
            let a = self.notches.iter().find(|n| n.fall == k).map(|n| n.lip).unwrap_or([fall.from[0] * FT, fall.from[1] * FT]);
            let b = [fall.to[0] * FT, fall.to[1] * FT];
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let l2 = (dx * dx + dy * dy).max(1e-6);
            let t = (((x - a[0]) * dx + (y - a[1]) * dy) / l2).clamp(0.0, 1.0);
            let d = (((x - a[0] - dx * t).powi(2) + (y - a[1] - dy * t).powi(2)).sqrt() - fall.width * FT / 2.0).max(0.0);
            heat = heat.max((-d / 30.0).exp() * 0.7 + (-d / 110.0).exp() * 0.3);
        }
        for (sh, lk) in &self.lakes {
            if lk.lava && sh.line.near_box(x, y, 300.0) {
                // a whole lake of it lights much further: brightest on the ground lying just over the lava's level
                // (its shore, whatever the rim's shape), then a long dim reach up over the rim
                let d = (-sh.sdist(x, y)).max(0.0);
                let up = (here - lk.level * FT).max(0.0);
                heat = heat.max((-up / 12.0).exp() * (-d / 45.0).exp() + (-d / 150.0).exp() * 0.35 * (-up / 90.0).exp());
            }
        }
        heat.min(1.0)
    }

    /// The same, reaching `pad` metres further up the banks.
    fn water_level_around(&self, x: f64, y: f64, pad: f64) -> Option<f64> {
        for (c, r, level) in &self.pools {
            if ((x - c[0]).powi(2) + (y - c[1]).powi(2)).sqrt() < r + pad {
                return Some(*level);
            }
        }
        for (l, r) in &self.rivers {
            if l.near_box(x, y, 200.0 + pad) {
                let (d, s) = l.dist(x, y);
                if d < r.width[0].max(r.width[1]) * FT + pad {
                    return Some(r.level_at(l, s));
                }
            }
        }
        for (sh, lk) in &self.lakes {
            if sh.line.near_box(x, y, 50.0 + pad) && sh.sdist(x, y) > -30.0 - pad {
                return Some(lk.level * FT);
            }
        }
        for (sh, m) in &self.marshes {
            if sh.line.near_box(x, y, 50.0 + pad) && sh.sdist(x, y) > -300.0 - pad {
                return Some(m.level * FT);
            }
        }
        if let Some((sd, c)) = self.sea(x, y) {
            if sd < 40.0 + pad {
                return Some(c.level * FT);
            }
        }
        None
    }

    /// How deep the sea is at a spot, and how far off its shore that is (metres; nothing of either on land), if it's near one.
    pub fn sea_there(&self, x: f64, y: f64) -> Option<(f32, f32)> {
        let (sd, c) = self.sea(x, y)?;
        Some((((c.level * FT - self.height(x, y)) as f32).max(0.0), (-sd as f32).max(0.0)))
    }

    /// The nearest shore's signed distance (metres, + on land) and its coast, over the coast and the islands.
    fn sea(&self, x: f64, y: f64) -> Option<(f64, &Coast)> {
        let mut best: Option<(f64, &Coast)> = None;
        for (sh, c) in self.coast.iter().chain(self.islands.iter()) {
            let sd = sh.sdist(x, y);
            if best.map(|(b, _)| sd > b).unwrap_or(true) {
                best = Some((sd, c));
            }
        }
        best
    }
}

/// The PC's memory this game holds (GB).
pub fn rss() -> f64 {
    std::fs::read_to_string("/proc/self/status").ok().and_then(|s| s.lines().find(|l| l.starts_with("VmRSS"))?.split_whitespace().nth(1)?.parse::<f64>().ok()).unwrap_or(0.0) / 1e6
}

fn load(path: &std::path::Path) -> Land {
    let f: RegionFile = serde_json::from_str(&std::fs::read_to_string(path).expect("the region's file")).expect("a region file");
    let ridges = f.ridges.iter().map(|r| (Line::new(&r.points), r.clone())).collect();
    let rivers = f.rivers.iter().map(|r| (Line::new(&r.points), r.clone())).collect();
    let lakes = f.lakes.iter().map(|l| (Shape::new(&l.outline), Lake { level: l.level + l.rise, ..l.clone() })).collect();
    let coast = f.coast.as_ref().map(|c| (Shape::new(&c.outline), c.clone()));
    let islands = f.islands.iter().map(|c| (Shape::new(&c.outline), c.clone())).collect();
    let woods = f.woods.iter().map(|a| (Shape::new(&a.outline), a.clone())).collect();
    let farms = f.farmland.iter().map(|a| (Shape::new(&a.outline), a.clone())).collect();
    let dunes = f.dunes.iter().map(|d| (Shape::new(&d.outline), d.clone())).collect();
    let marshes = f.marshes.iter().map(|m| (Shape::new(&m.outline), Marsh { level: m.level + m.rise, ..m.clone() })).collect();
    let mut towns = f.towns.clone();
    let mut castles = f.castles.clone();
    let mut roads: Vec<(Line, Road, Vec<f64>)> = f.roads.iter().map(|r| (Line::new(&r.points), r.clone(), Vec::new())).collect();
    // streets: rings inside the walled towns, and a street from the square out to each ring
    for t in &mut towns {
        if t.seed == 0 {
            t.seed = t.name.bytes().fold(7u64, |a, b| a.wrapping_mul(31).wrapping_add(b as u64));
        }
        for k in 0..t.rings {
            let rr = t.radius * (0.3 + 0.62 * (k as f64 + 1.0) / (t.rings as f64 + 0.6));
            let n = 40;
            let pts: Vec<[f64; 2]> = (0..=n).map(|i| {
                let a = i as f64 / n as f64 * std::f64::consts::TAU + k as f64 * 0.3;
                let wob = 1.0 + (fbm(a * 3.0, k as f64, t.seed, 2) as f64 - 0.5) * if t.crown > 0.0 { 0.02 } else { 0.12 };
                let rr = if t.crown > 0.0 {
                    // where the terrace's own middle is this way
                    t.edge(rr / t.radius, a) * t.radius
                } else { rr };
                if t.crown > 0.0 { t.spot(rr / t.radius * wob, a) } else { [t.at[0] + a.cos() * rr * wob, t.at[1] + a.sin() * rr * wob] }
            }).collect();
            roads.push((Line::new(&pts), Road { name: format!("{} ring {}", t.name, k + 1), points: pts, width: 22.0, kind: "street".into() }, Vec::new()));
        }
        // a harbour's quay is a street too, wide enough for carts and cargo
        if let Some([a0, a1]) = t.harbor {
            let pts: Vec<[f64; 2]> = (0..=48).map(|k| { let a = (a0 + 0.5 + (a1 - a0 - 1.0) * k as f64 / 48.0).to_radians(); let q = (QUAY - 0.0265) * t.radius; [t.at[0] + a.cos() * q, t.at[1] + a.sin() * q] }).collect();
            roads.push((Line::new(&pts), Road { name: "the Quay".into(), points: pts, width: 0.046 * t.radius, kind: "street".into() }, Vec::new()));
        }
        if t.rings > 0 {
            let spokes = 6;
            for i in 0..spokes {
                let a = (i as f64 + 0.5) / spokes as f64 * std::f64::consts::TAU + (t.seed % 7) as f64 * 0.1;
                let inner = if t.crown > 0.0 { 0.41 } else { 0.12 };
                let pts = if t.crown > 0.0 { vec![t.spot(inner, a), t.spot(0.9, a)] } else { vec![[t.at[0] + a.cos() * t.radius * inner, t.at[1] + a.sin() * t.radius * inner], [t.at[0] + a.cos() * t.radius * 0.9, t.at[1] + a.sin() * t.radius * 0.9]] };
                roads.push((Line::new(&pts), Road { name: format!("{} lane {}", t.name, i), points: pts, width: 16.0, kind: "street".into() }, Vec::new()));
            }
        }
    }
    // a road that stops inside a hill city just short of a street goes on until it's on it
    for k in 0..f.roads.len() {
        if roads[k].1.kind == "dirt" {
            continue;
        }
        let mut pts = roads[k].1.points.clone();
        let mut grew = false;
        for end in [true, false] {
            if end {
                pts.reverse();
            }
            let n = pts.len();
            if n >= 2 {
                let (p, q) = (pts[n - 1], pts[n - 2]);
                let far = ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2)).sqrt().max(1.0);
                let dir = [(p[0] - q[0]) / far, (p[1] - q[1]) / far];
                let inside = towns.iter().any(|t| t.crown > 0.0 && (p[0] - t.at[0]).powi(2) + (p[1] - t.at[1]).powi(2) < (t.radius * 1.05).powi(2));
                let on = |s: f64| roads.iter().enumerate().any(|(j, (l, _, _))| j != k && l.dist((p[0] + dir[0] * s) * FT, (p[1] + dir[1] * s) * FT).0 < 1.0);
                if inside {
                    if let Some(s) = (0..=90).map(|s| s as f64).find(|&s| on(s)) {
                        if s > 0.0 {
                            pts.push([p[0] + dir[0] * s, p[1] + dir[1] * s]);
                            grew = true;
                        }
                    }
                }
            }
            if end {
                pts.reverse();
            }
        }
        if grew {
            roads[k].0 = Line::new(&pts);
            roads[k].1.points = pts;
        }
    }
    for c in castles.iter_mut() {
        c.grand |= !c.order.is_empty();
    }
    let mut land = Land { f, ridges, rivers, lakes, coast, islands, roads: Vec::new(), towns, castles, woods, farms, dunes, marshes, cover: None, pads: Vec::new(), pools: Vec::new(), streams: Vec::new(), notches: Vec::new() };
    for k in 0..land.towns.len() {
        if land.towns[k].crown > 0.0 && land.towns[k].foot.is_none() {
            let at = land.towns[k].at;
            land.towns[k].foot = Some(land.raw(at[0] * FT, at[1] * FT) / FT);
        }
    }
    // pads: towns sit on their middle's ground; castles on theirs
    let mut pads = Vec::new();
    for t in land.towns.iter().filter(|t| t.crown <= 0.0) {
        let c = [t.at[0] * FT, t.at[1] * FT];
        // a walled town rises gently to its middle, so its roofs and towers step up toward the square
        let r = t.radius * FT * if t.walls { 1.08 } else { 0.9 };
        pads.push((c, r, land.raw(c[0], c[1]), if t.walls { r * 0.028 } else { 0.0 }));
    }
    for c in &land.castles {
        let p = [c.at[0] * FT, c.at[1] * FT];
        if land.terraces(p[0], p[1]).is_some_and(|t| t.1 > 0.5) {
            continue;
        }
        pads.push((p, 95.0 * c.size.max(0.3), land.raw(p[0], p[1]), 0.0));
    }
    land.pads = pads;
    // each fall's lip: walking from where it's set toward where it lands, the first place the rim drops away; its
    // stream cuts a notch back into the rim from there
    let mut notches = Vec::new();
    for (k, fall) in land.f.falls.iter().enumerate() {
        let (a, b) = ([fall.from[0] * FT, fall.from[1] * FT], [fall.to[0] * FT, fall.to[1] * FT]);
        let len = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt().max(1.0);
        let dir = [(b[0] - a[0]) / len, (b[1] - a[1]) / len];
        let h0 = land.height(a[0], a[1]);
        let mut s = 0.0;
        while s < len && land.height(a[0] + dir[0] * s, a[1] + dir[1] * s) > h0 - 1.5 {
            s += 0.5;
        }
        let lip = [a[0] + dir[0] * s, a[1] + dir[1] * s];
        let level = h0 - 3.0;
        // falling free from the lip (leaving it at about 2.5 m a second), where it first meets the ground or water
        let mut landing = b;
        let mut dz = 0.5;
        while dz < 3000.0 {
            let out = 2.2 * (2.0 * dz / 9.81f64).sqrt() + 1.0;
            let p = [lip[0] + dir[0] * out, lip[1] + dir[1] * out];
            let under = land.water_level_near(p[0], p[1]).map(|w| w.max(land.height(p[0], p[1]))).unwrap_or(land.height(p[0], p[1]));
            // (a steep face or a narrow bench it slides down or over; it lands on flat ground or water)
            let slope = ((land.height(p[0] + 4.0, p[1]) - land.height(p[0] - 4.0, p[1])).powi(2) + (land.height(p[0], p[1] + 4.0) - land.height(p[0], p[1] - 4.0)).powi(2)).sqrt() / 8.0;
            let flat_ahead = (land.height(p[0] + dir[0] * 25.0, p[1] + dir[1] * 25.0) - land.height(p[0], p[1])).abs() < 6.0;
            if under >= level - dz && slope < 0.35 && flat_ahead {
                landing = [lip[0] + dir[0] * (out + 2.0), lip[1] + dir[1] * (out + 2.0)];
                break;
            }
            dz += 0.5;
        }
        notches.push(Notch { fall: k, lip, back: [-dir[0], -dir[1]], len: if land.terraces(a[0], a[1]).is_some_and(|t| t.1 > 0.9) { 26.0 } else { 140.0 }, hw: fall.width * FT / 2.0 * 0.75, level, lava: fall.lava, landing, foot: land.height(landing[0], landing[1]) });
    }
    land.notches = notches;
    // a waterfall that lands on dry ground digs itself a pool there
    let mut pools = Vec::new();
    for n in land.notches.iter().filter(|n| !n.lava) {
        let b = n.landing;
        if land.water_level_near(b[0], b[1]).is_none() {
            // a plunge pool dug right at the cliff's foot, where it lands (cut back into the rock's foot), its water
            // as high as the lowest ground round its open side
            let city = land.terraces(b[0], b[1]).is_some_and(|t| t.1 > 0.9);
            let r = if city { n.hw * 1.7 } else { (n.hw * 3.6).max(28.0) };
            let out = [-n.back[0], -n.back[1]];
            let c = [b[0] + out[0] * r * 0.2, b[1] + out[1] * r * 0.2];
            let mut level = f64::MAX;
            for k in 0..9 {
                let a = (k as f64 / 8.0 - 0.5) * 2.2;
                let (ca, sa) = (a.cos(), a.sin());
                let d = [out[0] * ca - out[1] * sa, out[0] * sa + out[1] * ca];
                level = level.min(land.height(c[0] + d[0] * r * 1.05, c[1] + d[1] * r * 1.05));
            }
            pools.push((c, r, level - 0.7));
        }
    }
    // and a stream running out of each, downhill to other water (or a good way out across the plain)
    let mut streams = Vec::new();
    for &(c, r, level) in &pools {
        let n = land.notches.iter().find(|n| ((n.landing[0] - c[0]).powi(2) + (n.landing[1] - c[1]).powi(2)).sqrt() < r).unwrap();
        let mut dir = [-n.back[0], -n.back[1]];
        let mut p = [c[0] + dir[0] * r * 0.9, c[1] + dir[1] * r * 0.9];
        let mut z = level - 0.6;
        let mut pts = vec![[c[0] + dir[0] * r * 0.6, c[1] + dir[1] * r * 0.6, z]];
        for step in 0..260 {
            // the lowest way within a turn either side of the way it's going, meandering a little
            let mut best = (f64::MAX, dir);
            for k in 0..9 {
                let a = (k as f64 / 8.0 - 0.5) * 1.4 + (fbm(p[0] / 60.0, p[1] / 60.0, 491, 2) as f64 - 0.5) * 0.6;
                let (ca, sa) = (a.cos(), a.sin());
                let d = [dir[0] * ca - dir[1] * sa, dir[0] * sa + dir[1] * ca];
                let h = land.height(p[0] + d[0] * 6.0, p[1] + d[1] * 6.0) + (k as f64 - 4.0).abs() * 0.05;
                if h < best.0 {
                    best = (h, d);
                }
            }
            dir = [dir[0] * 0.6 + best.1[0] * 0.4, dir[1] * 0.6 + best.1[1] * 0.4];
            let l = (dir[0] * dir[0] + dir[1] * dir[1]).sqrt();
            dir = [dir[0] / l, dir[1] / l];
            p = [p[0] + dir[0] * 4.0, p[1] + dir[1] * 4.0];
            z = z.min(land.height(p[0], p[1]) - 0.7);
            pts.push([p[0], p[1], z]);
            if step > 3 && land.water_level_near(p[0], p[1]).map(|w| w > z - 1.5).unwrap_or(false) {
                break;
            }
        }
        let bx = pts.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])]);
        streams.push((pts, bx));
    }
    land.pools = pools;
    land.streams = streams;
    // the lairs settle: out from where each is wanted, the nearest level dry ground with room for it
    let mut spots = land.f.lairs.clone();
    spots.append(&mut land.f.eggs);
    for (k, l) in spots.iter_mut().enumerate() {
        let Some(made) = l.made() else { continue };
        let r = (made.radius as f64 * 1.25).max(12.0);
        let mut best = (f64::MAX, [l.at[0] * FT, l.at[1] * FT]);
        for step in 0..9000 {
            let (a, d) = (step as f64 * 2.399, 9.0 * (step as f64).sqrt());
            if d * 0.03 > best.0 {
                break;
            }
            let p = [l.at[0] * FT + a.cos() * d, l.at[1] * FT + a.sin() * d];
            let h = land.height(p[0], p[1]);
            let clear = land.towns.iter().all(|t| ((p[0] - t.at[0] * FT).powi(2) + (p[1] - t.at[1] * FT).powi(2)).sqrt() > t.radius * FT * 1.12 + r)
                && land.castles.iter().all(|c| ((p[0] - c.at[0] * FT).powi(2) + (p[1] - c.at[1] * FT).powi(2)).sqrt() > 100.0 + r)
                && land.pads.iter().all(|(c, q, _, _)| ((p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2)).sqrt() > q + r)
                && roads.iter().all(|(l, road, _)| !l.near_box(p[0], p[1], r + 40.0) || l.dist(p[0], p[1]).0 > r + road.width * FT)
                && land.lakes.iter().all(|(sh, _)| sh.sdist(p[0], p[1]) < -(r + 18.0))
                && land.rivers.iter().all(|(l, v)| !l.near_box(p[0], p[1], r + 60.0) || l.dist(p[0], p[1]).0 > r + 8.0 + v.width[0].max(v.width[1]) * FT * 0.6)
                && land.sea(p[0], p[1]).is_none_or(|(d, _)| d > r + 12.0);
            if !clear || land.sea(p[0], p[1]).is_some_and(|(_, c)| h < c.level * FT + 1.2) {
                continue;
            }
            let mut worst: f64 = 0.0;
            let mut wet = false;
            for i in 0..12 {
                let b = i as f64 * 0.5236;
                let q = [p[0] + b.cos() * r, p[1] + b.sin() * r];
                let z = land.height(q[0], q[1]);
                worst = worst.max((z - h).abs());
                wet |= land.water_level_near(q[0], q[1]).is_some_and(|w| z.min(h) < w + 0.8);
            }
            if wet {
                continue;
            }
            // (a little further for much flatter ground)
            // (nor in a farmer's field, if there's wild ground near)
            let cost = worst * if l.kind.starts_with("egg:") { 2.5 } else { 1.0 } + d * 0.03 + if land.farms.iter().any(|(sh, _)| sh.inside(p[0], p[1])) { 45.0 } else { 0.0 };
            if cost < best.0 {
                best = (cost, p);
            }
        }
        if best.0 == f64::MAX {
            eprintln!("{}: no room for it near there", l.name);
        }
        if l.seed == 0 {
            l.seed = l.name.bytes().fold(7u64 + k as u64, |a, b| a.wrapping_mul(31).wrapping_add(b as u64)) % 1_000_000;
        }
        l.at = [best.1[0] / FT, best.1[1] / FT];
        // its way in faces the open side: turned from the way it was given only where a slope stands before it
        let here = land.height(best.1[0], best.1[1]);
        let shut = |facing: f64| {
            let (sn, cs) = facing.to_radians().sin_cos();
            let (u, v) = (-0.387 * cs + 0.922 * sn, -0.387 * sn - 0.922 * cs);
            (1..=8).map(|k| { let d = r + k as f64 * r * 0.25; let up = land.height(best.1[0] + u * d, best.1[1] + v * d) - here; up.max(-up * 0.45) }).fold(0.0, f64::max)
        };
        let given = l.facing;
        if shut(given) > 4.0 {
            l.facing = (0..12).map(|k| given + k as f64 * 30.0).min_by(|a, b| shut(*a).total_cmp(&shut(*b))).unwrap_or(given);
        }
        land.pads.push((best.1, (made.radius as f64 * 1.12).max(12.0), land.height(best.1[0], best.1[1]), 0.0));
    }
    land.f.lairs = spots;
    // the roads' even slopes: the ground every 20 m along, smoothed over 300 m
    let mut done = Vec::new();
    for (l, r, _) in &roads {
        let n = (l.len() / 20.0) as usize + 2;
        let raw: Vec<f64> = (0..n).map(|k| {
            let (p, _) = l.at(k as f64 * 20.0);
            let mut h = land.raw(p[0], p[1]);
            for (c, rr, level, dome) in &land.pads {
                let d = ((p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2)).sqrt();
                let w = 1.0 - smooth(rr * 0.85, rr * 1.5, d);
                h += (level + dome * (1.0 - (d / rr).min(1.0).powi(2)) - h) * w;
            }
            if let Some((level, w)) = land.terraces(p[0], p[1]) {
                h += (level - h) * w;
            }
            h
        }).collect();
        let win = if r.kind == "street" { 2 } else { 7 };
        let prof: Vec<f64> = (0..n).map(|k| {
            let (a, b) = (k.saturating_sub(win), (k + win).min(n - 1));
            raw[a..=b].iter().sum::<f64>() / (b - a + 1) as f64
        }).collect();
        done.push((l.clone(), r.clone(), prof));
    }
    land.roads = done;
    land
}

/// Fields split from the farmland by rule (each a jittered cell in a grid turned to the rows' angle), woods and
/// roads drawn into 2 m cells.
fn make_cover(land: &Land, half: f64) -> Cover {
    let cell = 2.0;
    let n = (2.0 * half / cell) as usize;
    let mut cov = Cover { n, half, cell, field: vec![0; n * n], field_edge: vec![0; n * n], wood: vec![0; n * n], road_d: vec![255; n * n], road_k: vec![0; n * n] };
    // roads first (fields and woods stay off them)
    for (k, (l, r, _)) in land.roads.iter().enumerate() {
        let reach = r.width * FT / 2.0 + 24.0;
        let steps = (l.len() / 1.0) as usize + 1;
        for s in 0..=steps {
            let (p, _) = l.at(s as f64);
            let (i0, j0) = (((p[0] - reach + half) / cell).floor() as i64, ((p[1] - reach + half) / cell).floor() as i64);
            let (i1, j1) = (((p[0] + reach + half) / cell).ceil() as i64, ((p[1] + reach + half) / cell).ceil() as i64);
            if s % 8 != 0 {
                continue;
            }
            for j in j0.max(0)..j1.min(n as i64) {
                for i in i0.max(0)..i1.min(n as i64) {
                    let (x, y) = (-half + (i as f64 + 0.5) * cell, -half + (j as f64 + 0.5) * cell);
                    let d = l.dist(x, y).0 - r.width * FT / 2.0 + 12.0; // stored offset so the edge sits mid-range
                    let q = (d.max(0.0) * 10.0).min(255.0) as u8;
                    let at = j as usize * n + i as usize;
                    if q < cov.road_d[at] {
                        cov.road_d[at] = q;
                        cov.road_k[at] = k as u8;
                    }
                }
            }
        }
    }
    for (w, (sh, _)) in land.woods.iter().enumerate() {
        fill(&mut cov, sh, |cov, at, x, y| {
            let wob = (fbm(x / 60.0, y / 60.0, 71, 3) as f64 - 0.5) * 60.0;
            if sh.sdist(x, y) + wob > 0.0 {
                cov.wood[at] = w as u8 + 1;
            }
        });
    }
    let mut next = 1u32;
    for (sh, a) in &land.farms {
        let size = a.density.max(200.0) * FT;
        let (ca, sa) = (a.angle.to_radians().cos(), a.angle.to_radians().sin());
        let base = next;
        next += 5000;
        fill(&mut cov, sh, |cov, at, x, y| {
            if sh.sdist(x, y) < 6.0 || land.f.lairs.iter().any(|l| ((x - l.at[0] * FT).powi(2) + (y - l.at[1] * FT).powi(2)).sqrt() < l.worn() * 1.2) {
                return;
            }
            // the fields: long strips in bands turned to the rows' angle, each band's strips their own lengths, the
            // edges bending gently (the old open-field patchwork)
            let bend = (fbm(x / 900.0, y / 900.0, 85, 2) as f64 - 0.5) * 0.5;
            let v = (-x * sa + y * ca) / size + bend;
            let iv = v.floor() as i64;
            let fv = v - iv as f64;
            let len = 1.4 + 1.8 * hash(iv, 1, 81) as f64;
            let u = (x * ca + y * sa) / (size * len) + hash(iv, 2, 83) as f64 * 7.0 + bend * 0.6;
            let iu = u.floor() as i64;
            let fu = u - iu as f64;
            let edge = (fv.min(1.0 - fv) * size).min(fu.min(1.0 - fu) * size * len);
            let id = base + ((iu * 73 + iv * 131).rem_euclid(4999)) as u32;
            cov.field[at] = (id % 65535) as u16 + 1;
            cov.field_edge[at] = (edge * 10.0).min(255.0) as u8;
        });
    }
    cov
}

fn fill(cov: &mut Cover, sh: &Shape, mut f: impl FnMut(&mut Cover, usize, f64, f64)) {
    let (n, half, cell) = (cov.n, cov.half, cov.cell);
    let (i0, j0) = (((sh.line.lo[0] - 80.0 + half) / cell).floor().max(0.0) as usize, ((sh.line.lo[1] - 80.0 + half) / cell).floor().max(0.0) as usize);
    let (i1, j1) = ((((sh.line.hi[0] + 80.0 + half) / cell).ceil() as usize).min(n), (((sh.line.hi[1] + 80.0 + half) / cell).ceil() as usize).min(n));
    for j in j0..j1 {
        let y = -half + (j as f64 + 0.5) * cell;
        for i in i0..i1 {
            let x = -half + (i as f64 + 0.5) * cell;
            f(cov, j * n + i, x, y);
        }
    }
}

// ------------------------------------------------------------------------------------------------ the look

/// Each continent's colours: its ground's kinds, its trees, its buildings, its sky.
struct Look {
    /// (base, dark, light) per ground kind, as stored (sRGB 0-1).
    kinds: Vec<([f32; 3], [f32; 3], [f32; 3])>,
    leaf: [[f32; 3]; 3],
    leaf_dark: [f32; 3],
    /// Red-leaved trees (the demon lands' blood-bark woods).
    blood: [f32; 3],
    pine: [f32; 3],
    trunk: [f32; 3],
    water: [f32; 3],
    absorb: [f32; 3],
    sky: Sky,
    fog: Fog,
    sun: Sun,
    ambient: [f32; 3],
    /// Metres above the sea.
    snow_line: f64,
    tree_line: f64,
    /// The plants up close (grass, wheat, crop, flowers, dry grass): their (root, tip) colours.
    plants: [([f32; 3], [f32; 3]); 5],
    /// The buildings' surfaces tinted (stone, plaster, terracotta, slate, timber).
    stone: [f32; 3],
    plaster: [f32; 3],
    terracotta: [f32; 3],
    slate: [f32; 3],
    timber: [f32; 3],
    /// Window frames and trim.
    frame: [f32; 3],
    /// The lava's glow (linear, bright).
    lava: [f32; 3],
    /// The desert's ways: flat-roofed houses, domes, palms, ripples in the sand.
    desert: bool,
    /// The elves' ways: round houses under flared spires, halls of slender towers, giant trees in the towns with
    /// platforms, stairs and walkways round and between them.
    elven: bool,
    /// The islands' ways: clear turquoise sea, white sand, stilt huts in the villages, jungle.
    tropical: bool,
    /// The north's ways: longhouses, stave halls, palisades and timber towers, snow down to the shore.
    northern: bool,
    /// The steppe's ways: felt tents, the khan's court, standing stones.
    steppe: bool,
    /// The demon lands' ways: dark jettied houses with steep spiked roofs.
    demon: bool,
    /// Palm fronds.
    palm: [f32; 3],
    /// How many lone trees stand on open ground, and how thick the grass grows up close (1 = Valdmere's).
    wild_trees: f32,
    tufts: f32,
    /// How steep (rise over run) ground turns to bare rock: sand holds a slip face without showing rock.
    rock_slope: f64,
}

// the ground kinds
const GRASS: usize = 0;
const DIRT: usize = 1;
const ROCK: usize = 2;
const SNOW: usize = 3;
const GOLDEN: usize = 4;
const SCRUB: usize = 5;
const WHEAT: usize = 6;
const CROP: usize = 7;
const PLOWED: usize = 8;
const COBBLE: usize = 9;
const TRACK: usize = 10;
const PEBBLES: usize = 11;
const LITTER: usize = 12;
const MEADOW: usize = 13;
/// Green, well-watered ground round a waterfall's pool (even in the desert).
const OASIS: usize = 14;
/// Rock dark and wet with a waterfall's spray (the region's rock, darkened).
const WET: usize = 15;
const KINDS: usize = 16;

impl Look {
    /// The ground's own colours where the plan gives them (sRGB `#RRGGBB`): the look's kinds eased most of the way there.
    fn lies_on(&mut self, ground: &[(String, String, f64)]) {
        for (kind, hex, _) in ground {
            let Ok(c) = u32::from_str_radix(hex.trim_start_matches('#'), 16) else { continue };
            let c = [16, 8, 0].map(|s| ((c >> s) & 255) as f32 / 255.0);
            let has = |w: &[&str]| w.iter().any(|w| kind.contains(w));
            if has(&["water", "glowing", "crack", "streak"]) {
                continue;
            }
            let to: &[usize] = if has(&["snow", "ice"]) { &[SNOW] }
                else if has(&["stubble", "straw", "dry grass", "golden", "savanna", "steppe grass"]) { &[GOLDEN] }
                else if has(&["heather", "scrub", "thyme", "lichen", "bracken", "sage", "moor"]) { &[SCRUB] }
                else if has(&["needle", "leaf", "litter", "duff", "forest floor", "mulch"]) { &[LITTER] }
                else if has(&["grass", "meadow", "moss", "turf", "clover", "fern", "pasture"]) { &[GRASS, MEADOW] }
                else if has(&["rock", "granite", "stone", "basalt", "slate", "limestone", "marble", "obsidian", "scree", "glass"]) { &[ROCK] }
                else if has(&["sand", "earth", "dirt", "mud", "clay", "loam", "soil", "ash", "peat", "dust", "salt"]) { &[DIRT] }
                else { &[] };
            for k in to {
                let (base, dark, light) = &mut self.kinds[*k];
                let old = *base;
                for ch in 0..3 {
                    base[ch] += (c[ch] - base[ch]) * 0.6;
                    let r = (base[ch] / old[ch].max(0.02)).clamp(0.4, 2.2);
                    dark[ch] = (dark[ch] * r).min(1.0);
                    light[ch] = (light[ch] * r).min(1.0);
                }
            }
            // the blades grow in the ground's own green
            if to.contains(&GRASS) {
                for k in [0usize, 3] {
                    let (root, tip) = &mut self.plants[k];
                    for ch in 0..3 {
                        let want = (c[ch] * 1.18).min(1.0);
                        let r = 1.0 + (want / tip[ch].max(0.05) - 1.0) * 0.45;
                        root[ch] = (root[ch] * r).clamp(0.0, 1.0);
                        tip[ch] = (tip[ch] * r).clamp(0.0, 1.0);
                    }
                }
            }
        }
    }
}

fn look(name: &str, time: &str) -> Look {
    let sunset = time == "sunset";
    let evening = time == "evening" || sunset;
    let mut kinds = vec![
        ([0.37, 0.45, 0.22], [0.23, 0.31, 0.13], [0.55, 0.60, 0.31]), // grass
        ([0.46, 0.35, 0.24], [0.30, 0.22, 0.15], [0.62, 0.50, 0.36]), // dirt
        ([0.52, 0.51, 0.52], [0.30, 0.30, 0.34], [0.72, 0.72, 0.73]), // rock
        ([0.90, 0.93, 0.98], [0.70, 0.78, 0.90], [1.00, 1.00, 1.00]), // snow
        ([0.66, 0.59, 0.40], [0.47, 0.41, 0.27], [0.80, 0.73, 0.52]), // golden grass
        ([0.36, 0.36, 0.24], [0.22, 0.23, 0.15], [0.50, 0.47, 0.32]), // scrub
        ([0.80, 0.66, 0.34], [0.58, 0.45, 0.22], [0.92, 0.82, 0.50]), // wheat
        ([0.42, 0.56, 0.20], [0.26, 0.38, 0.12], [0.58, 0.70, 0.30]), // green crop
        ([0.45, 0.33, 0.22], [0.28, 0.20, 0.13], [0.58, 0.45, 0.31]), // plowed
        ([0.58, 0.55, 0.50], [0.36, 0.33, 0.30], [0.74, 0.71, 0.66]), // cobbles
        ([0.60, 0.50, 0.36], [0.42, 0.34, 0.24], [0.74, 0.64, 0.48]), // a packed earth road
        ([0.62, 0.60, 0.55], [0.40, 0.38, 0.35], [0.80, 0.78, 0.72]), // pebbles at the water
        ([0.35, 0.38, 0.19], [0.24, 0.27, 0.13], [0.50, 0.47, 0.25]), // the woods' floor
        ([0.44, 0.55, 0.24], [0.28, 0.38, 0.14], [0.62, 0.70, 0.34]), // lush meadow with flowers
        ([0.32, 0.54, 0.18], [0.18, 0.38, 0.10], [0.48, 0.68, 0.27]), // green by a waterfall's pool
    ];
    let mut lk = Look {
        kinds: Vec::new(),
        leaf: [[0.40, 0.58, 0.14], [0.45, 0.60, 0.16], [0.34, 0.52, 0.16]],
        leaf_dark: [0.07, 0.17, 0.11],
        blood: [0.62, 0.10, 0.10],
        pine: [0.13, 0.30, 0.13],
        trunk: [0.20, 0.15, 0.11],
        water: [0.02, 0.10, 0.12],
        absorb: [0.40, 0.10, 0.08],
        sky: Sky { zenith: if evening { [0.10, 0.18, 0.46] } else { [0.06, 0.28, 0.80] }, horizon: if evening { [0.98, 0.72, 0.52] } else { [0.78, 0.86, 0.96] }, ground: [0.2, 0.3, 0.15], physical: false, stars: 0.0, clouds: 0.85, moon: 0.0 },
        fog: Fog { color: if evening { [0.92, 0.74, 0.62] } else { [0.76, 0.85, 0.96] }, density: 0.00006, height_falloff: 0.0004, base_height: 0.0, max: 0.82, sun_glow: if evening { 0.5 } else { 0.2 } },
        sun: Sun { direction: if evening { Vec3::new(0.75, 0.45, -0.22).normalize() } else { Vec3::new(0.45, 0.4, -0.62).normalize() }, color: if evening { [1.0, 0.78, 0.55] } else { [1.0, 0.95, 0.88] }, intensity: 3.0 },
        ambient: if evening { [0.36, 0.32, 0.40] } else { [0.32, 0.36, 0.48] },
        snow_line: 3800.0,
        tree_line: 3200.0,
        plants: [([0.16, 0.28, 0.08], [0.58, 0.70, 0.26]), ([0.55, 0.42, 0.18], [0.95, 0.82, 0.46]), ([0.16, 0.30, 0.08], [0.50, 0.68, 0.24]), ([0.16, 0.28, 0.08], [0.58, 0.70, 0.26]), ([0.46, 0.40, 0.20], [0.86, 0.78, 0.50])],
        stone: [1.0, 1.0, 1.0],
        plaster: [1.0, 1.0, 1.0],
        terracotta: [1.0, 1.0, 1.0],
        slate: [1.0, 1.0, 1.0],
        timber: [1.0, 1.0, 1.0],
        frame: [1.0, 1.0, 1.0],
        lava: [9.0, 2.6, 0.5],
        desert: false,
        elven: false,
        tropical: false,
        northern: false,
        steppe: false,
        demon: false,
        palm: [0.30, 0.48, 0.12],
        wild_trees: 1.0,
        tufts: 1.0,
        rock_slope: 0.5,
    };
    match name {
        // the demon continent: black volcanic ground, ash, dead rust grass, blood-red crops, snow on the peaks,
        // a smoky red sky
        "mordessa" => {
            kinds[0] = ([0.30, 0.25, 0.25], [0.17, 0.14, 0.14], [0.44, 0.37, 0.35]);
            kinds[1] = ([0.18, 0.16, 0.16], [0.10, 0.09, 0.09], [0.28, 0.25, 0.24]);
            kinds[2] = ([0.22, 0.21, 0.24], [0.11, 0.10, 0.12], [0.36, 0.34, 0.38]);
            kinds[4] = ([0.40, 0.24, 0.17], [0.26, 0.14, 0.10], [0.54, 0.34, 0.24]);
            kinds[5] = ([0.17, 0.13, 0.15], [0.09, 0.07, 0.08], [0.28, 0.21, 0.24]);
            kinds[6] = ([0.32, 0.10, 0.10], [0.19, 0.05, 0.06], [0.44, 0.16, 0.14]);
            kinds[7] = ([0.30, 0.16, 0.27], [0.18, 0.08, 0.16], [0.44, 0.24, 0.40]);
            kinds[8] = ([0.15, 0.12, 0.11], [0.08, 0.06, 0.06], [0.24, 0.20, 0.18]);
            kinds[9] = ([0.30, 0.28, 0.31], [0.16, 0.15, 0.17], [0.42, 0.40, 0.44]);
            kinds[10] = ([0.32, 0.27, 0.25], [0.20, 0.16, 0.15], [0.44, 0.38, 0.35]);
            kinds[11] = ([0.26, 0.24, 0.25], [0.14, 0.13, 0.14], [0.38, 0.36, 0.37]);
            kinds[3] = ([0.66, 0.64, 0.68], [0.46, 0.44, 0.50], [0.80, 0.78, 0.82]); // snow greyed with ash
            kinds[12] = ([0.10, 0.08, 0.08], [0.05, 0.04, 0.04], [0.20, 0.14, 0.12]);
            kinds[13] = ([0.27, 0.18, 0.26], [0.15, 0.09, 0.14], [0.40, 0.28, 0.38]);
            lk.leaf = [[0.40, 0.08, 0.08], [0.46, 0.10, 0.12], [0.34, 0.06, 0.10]];
            lk.leaf_dark = [0.08, 0.02, 0.03];
            lk.blood = [0.55, 0.06, 0.07];
            lk.pine = [0.06, 0.06, 0.07];
            lk.trunk = [0.07, 0.06, 0.06];
            lk.water = [0.04, 0.02, 0.03];
            lk.sky = Sky { zenith: [0.035, 0.008, 0.025], horizon: [0.42, 0.11, 0.07], ground: [0.1, 0.05, 0.05], physical: false, stars: 0.0, clouds: 0.0, moon: 0.0 };
            lk.lava = [3.2, 0.95, 0.2];
            lk.fog = Fog { color: [0.24, 0.08, 0.08], density: 0.000040, height_falloff: 0.00035, base_height: 0.0, max: 0.50, sun_glow: 0.6 };
            lk.sun = Sun { direction: Vec3::new(0.7, 0.45, -0.3).normalize(), color: [1.0, 0.55, 0.35], intensity: 2.4 };
            lk.ambient = [0.34, 0.20, 0.22];
            lk.snow_line = 2900.0;
            lk.tree_line = 1500.0;
            lk.plants = [([0.12, 0.09, 0.09], [0.38, 0.30, 0.28]), ([0.18, 0.04, 0.03], [0.40, 0.09, 0.07]), ([0.14, 0.05, 0.12], [0.40, 0.18, 0.36]), ([0.10, 0.08, 0.09], [0.34, 0.27, 0.26]), ([0.24, 0.12, 0.08], [0.52, 0.30, 0.20])];
            lk.stone = [0.24, 0.22, 0.27];
            lk.plaster = [0.19, 0.15, 0.18];
            lk.terracotta = [0.50, 0.20, 0.18];
            lk.slate = [0.22, 0.19, 0.26];
            lk.timber = [0.22, 0.14, 0.14];
            lk.frame = [0.50, 0.14, 0.12];
            lk.demon = true;
        }
        // the desert continent: golden sand seas, sandstone, a dusty blue sky, green only where water reaches
        "sahrun" => {
            kinds[0] = ([0.86, 0.69, 0.45], [0.74, 0.55, 0.33], [0.95, 0.83, 0.60]);
            kinds[1] = ([0.72, 0.56, 0.38], [0.56, 0.42, 0.27], [0.84, 0.70, 0.52]);
            kinds[2] = ([0.72, 0.50, 0.34], [0.50, 0.33, 0.21], [0.86, 0.67, 0.50]);
            kinds[4] = ([0.92, 0.79, 0.56], [0.80, 0.66, 0.44], [0.98, 0.89, 0.70]);
            kinds[5] = ([0.62, 0.55, 0.36], [0.44, 0.40, 0.24], [0.76, 0.70, 0.50]);
            kinds[7] = ([0.34, 0.54, 0.16], [0.20, 0.38, 0.09], [0.50, 0.68, 0.26]);
            kinds[8] = ([0.36, 0.27, 0.18], [0.24, 0.17, 0.11], [0.48, 0.37, 0.26]);
            kinds[9] = ([0.80, 0.69, 0.52], [0.58, 0.48, 0.35], [0.92, 0.84, 0.68]);
            kinds[10] = ([0.80, 0.66, 0.46], [0.64, 0.50, 0.33], [0.90, 0.78, 0.58]);
            kinds[11] = ([0.64, 0.57, 0.46], [0.44, 0.38, 0.30], [0.78, 0.72, 0.60]);
            kinds[12] = ([0.56, 0.45, 0.30], [0.38, 0.30, 0.19], [0.70, 0.60, 0.42]);
            kinds[13] = ([0.84, 0.66, 0.42], [0.72, 0.53, 0.31], [0.93, 0.80, 0.57]);
            lk.leaf = [[0.30, 0.50, 0.14], [0.36, 0.54, 0.16], [0.26, 0.46, 0.14]];
            lk.pine = [0.16, 0.30, 0.12];
            lk.trunk = [0.40, 0.29, 0.19];
            lk.palm = [0.30, 0.50, 0.13];
            lk.water = [0.02, 0.15, 0.17];
            lk.absorb = [0.32, 0.08, 0.06];
            lk.sky = Sky { zenith: [0.08, 0.34, 0.80], horizon: [0.93, 0.87, 0.74], ground: [0.5, 0.4, 0.3], physical: false, stars: 0.0, clouds: 0.18, moon: 0.0 };
            lk.fog = Fog { color: [0.92, 0.84, 0.70], density: 0.00005, height_falloff: 0.0004, base_height: 0.0, max: 0.6, sun_glow: 0.3 };
            lk.sun = Sun { direction: Vec3::new(0.45, 0.30, -0.72).normalize(), color: [1.0, 0.94, 0.82], intensity: 3.3 };
            lk.ambient = [0.40, 0.38, 0.44];
            lk.snow_line = 9000.0;
            lk.tree_line = 3000.0;
            lk.plants = [([0.40, 0.36, 0.18], [0.78, 0.72, 0.42]), ([0.55, 0.42, 0.18], [0.95, 0.82, 0.46]), ([0.14, 0.34, 0.08], [0.46, 0.70, 0.22]), ([0.14, 0.34, 0.08], [0.46, 0.70, 0.22]), ([0.55, 0.46, 0.25], [0.88, 0.78, 0.50])];
            lk.stone = [1.0, 0.90, 0.76];
            lk.plaster = [1.0, 0.96, 0.88];
            lk.terracotta = [0.42, 0.80, 0.86];
            lk.timber = [0.80, 0.58, 0.40];
            lk.frame = [0.42, 0.66, 0.84];
            lk.desert = true;
            lk.wild_trees = 0.0;
            lk.tufts = 0.008;
            lk.rock_slope = 1.15;
        }
        // the elves' continent: deep old forest of giant silver-barked trees, moss and fern, clear lakes, a soft
        // green-gold light
        "elunwyr" => {
            kinds[0] = ([0.30, 0.50, 0.18], [0.17, 0.34, 0.10], [0.46, 0.64, 0.26]);
            kinds[1] = ([0.36, 0.30, 0.20], [0.22, 0.18, 0.12], [0.50, 0.42, 0.30]);
            kinds[2] = ([0.56, 0.58, 0.56], [0.34, 0.37, 0.37], [0.74, 0.76, 0.74]);
            kinds[5] = ([0.22, 0.38, 0.16], [0.12, 0.24, 0.09], [0.34, 0.52, 0.22]);
            kinds[9] = ([0.78, 0.78, 0.74], [0.56, 0.57, 0.54], [0.90, 0.90, 0.86]);
            kinds[10] = ([0.58, 0.52, 0.40], [0.42, 0.37, 0.27], [0.72, 0.66, 0.52]);
            kinds[12] = ([0.24, 0.26, 0.12], [0.13, 0.16, 0.07], [0.38, 0.40, 0.18]);
            kinds[13] = ([0.36, 0.56, 0.22], [0.22, 0.40, 0.12], [0.52, 0.70, 0.30]);
            lk.leaf = [[0.26, 0.56, 0.20], [0.34, 0.62, 0.20], [0.22, 0.52, 0.26]];
            lk.leaf_dark = [0.05, 0.16, 0.10];
            lk.pine = [0.10, 0.28, 0.16];
            lk.trunk = [0.46, 0.45, 0.44];
            lk.water = [0.02, 0.12, 0.13];
            lk.absorb = [0.42, 0.10, 0.08];
            lk.sky = Sky { zenith: [0.07, 0.30, 0.76], horizon: [0.80, 0.90, 0.92], ground: [0.2, 0.3, 0.15], physical: false, stars: 0.0, clouds: 0.7, moon: 0.0 };
            lk.fog = Fog { color: [0.72, 0.86, 0.84], density: 0.00008, height_falloff: 0.0006, base_height: 0.0, max: 0.8, sun_glow: 0.35 };
            lk.sun = Sun { direction: Vec3::new(0.55, 0.35, -0.6).normalize(), color: [1.0, 0.95, 0.80], intensity: 3.0 };
            lk.ambient = [0.32, 0.40, 0.44];
            lk.plants = [([0.10, 0.26, 0.08], [0.48, 0.72, 0.26]), ([0.55, 0.42, 0.18], [0.95, 0.82, 0.46]), ([0.14, 0.32, 0.10], [0.46, 0.70, 0.24]), ([0.10, 0.26, 0.08], [0.48, 0.72, 0.26]), ([0.30, 0.38, 0.16], [0.70, 0.74, 0.40])];
            lk.stone = [1.0, 1.0, 1.02];
            lk.plaster = [0.97, 0.98, 1.0];
            lk.slate = [0.62, 0.86, 0.80];
            lk.timber = [0.78, 0.66, 0.50];
            lk.frame = [1.0, 0.84, 0.48];
            lk.elven = true;
            lk.wild_trees = 0.35;
        }
        // the island continent: jungle on volcanic hills, white beaches, turquoise lagoons over coral
        "kaelthos" => {
            kinds[0] = ([0.24, 0.50, 0.14], [0.12, 0.32, 0.07], [0.40, 0.66, 0.22]);
            kinds[1] = ([0.42, 0.28, 0.18], [0.26, 0.16, 0.10], [0.56, 0.40, 0.27]);
            kinds[2] = ([0.30, 0.29, 0.30], [0.16, 0.16, 0.18], [0.46, 0.45, 0.46]);
            kinds[4] = ([0.64, 0.62, 0.34], [0.46, 0.44, 0.22], [0.78, 0.76, 0.48]);
            kinds[5] = ([0.18, 0.40, 0.12], [0.09, 0.24, 0.06], [0.30, 0.54, 0.18]);
            kinds[9] = ([0.86, 0.82, 0.74], [0.64, 0.60, 0.54], [0.96, 0.93, 0.86]);
            kinds[10] = ([0.80, 0.70, 0.52], [0.62, 0.52, 0.37], [0.90, 0.82, 0.66]);
            kinds[11] = ([0.93, 0.89, 0.76], [0.80, 0.75, 0.62], [0.99, 0.97, 0.88]);
            kinds[3] = ([0.92, 0.46, 0.44], [0.62, 0.26, 0.34], [1.00, 0.70, 0.56]); // coral
            kinds[12] = ([0.22, 0.26, 0.10], [0.12, 0.15, 0.06], [0.34, 0.38, 0.16]);
            kinds[13] = ([0.30, 0.58, 0.18], [0.16, 0.38, 0.09], [0.48, 0.74, 0.26]);
            lk.leaf = [[0.16, 0.58, 0.18], [0.24, 0.66, 0.16], [0.12, 0.52, 0.26]];
            lk.leaf_dark = [0.03, 0.16, 0.08];
            lk.trunk = [0.32, 0.24, 0.17];
            lk.palm = [0.26, 0.58, 0.14];
            lk.water = [0.01, 0.30, 0.34];
            lk.absorb = [0.16, 0.035, 0.03];
            lk.sky = Sky { zenith: [0.03, 0.26, 0.78], horizon: [0.70, 0.88, 0.98], ground: [0.2, 0.3, 0.15], physical: false, stars: 0.0, clouds: 0.75, moon: 0.0 };
            lk.fog = Fog { color: [0.70, 0.86, 0.96], density: 0.000045, height_falloff: 0.0004, base_height: 0.0, max: 0.7, sun_glow: 0.25 };
            lk.sun = Sun { direction: Vec3::new(0.4, 0.3, -0.75).normalize(), color: [1.0, 0.96, 0.86], intensity: 3.4 };
            lk.ambient = [0.34, 0.40, 0.48];
            lk.plants = [([0.08, 0.28, 0.06], [0.44, 0.76, 0.22]), ([0.55, 0.42, 0.18], [0.95, 0.82, 0.46]), ([0.10, 0.32, 0.08], [0.44, 0.72, 0.22]), ([0.08, 0.30, 0.08], [0.46, 0.76, 0.24]), ([0.40, 0.42, 0.18], [0.80, 0.80, 0.44])];
            lk.plaster = [1.0, 0.98, 0.94];
            lk.terracotta = [1.0, 0.86, 0.62];
            lk.timber = [0.86, 0.70, 0.52];
            lk.frame = [0.40, 0.80, 0.78];
            lk.tropical = true;
            lk.wild_trees = 0.6;
        }
        // the northern continent: snow to the shore, black rock cliffs into the fjords, dark pines, a low sun
        "hrimgard" => {
            kinds[0] = ([0.36, 0.40, 0.30], [0.22, 0.26, 0.20], [0.50, 0.54, 0.42]);
            kinds[1] = ([0.32, 0.28, 0.24], [0.20, 0.17, 0.15], [0.44, 0.40, 0.35]);
            kinds[2] = ([0.30, 0.31, 0.34], [0.15, 0.16, 0.19], [0.46, 0.47, 0.50]);
            kinds[3] = ([0.90, 0.93, 0.98], [0.70, 0.78, 0.90], [1.00, 1.00, 1.00]);
            kinds[4] = ([0.56, 0.52, 0.40], [0.40, 0.37, 0.28], [0.70, 0.66, 0.52]);
            kinds[5] = ([0.32, 0.30, 0.26], [0.20, 0.19, 0.16], [0.44, 0.42, 0.36]);
            kinds[9] = ([0.48, 0.48, 0.50], [0.30, 0.30, 0.33], [0.62, 0.62, 0.64]);
            kinds[10] = ([0.60, 0.60, 0.62], [0.44, 0.44, 0.47], [0.80, 0.82, 0.86]);
            kinds[11] = ([0.34, 0.34, 0.36], [0.20, 0.20, 0.22], [0.48, 0.48, 0.50]);
            lk.pine = [0.07, 0.20, 0.14];
            lk.leaf = [[0.30, 0.42, 0.22], [0.34, 0.46, 0.22], [0.28, 0.40, 0.24]];
            lk.trunk = [0.24, 0.18, 0.14];
            lk.water = [0.02, 0.07, 0.10];
            lk.sky = Sky { zenith: [0.10, 0.22, 0.52], horizon: [0.86, 0.80, 0.78], ground: [0.6, 0.6, 0.65], physical: false, stars: 0.0, clouds: 0.55, moon: 0.0 };
            lk.fog = Fog { color: [0.78, 0.82, 0.90], density: 0.00006, height_falloff: 0.0004, base_height: 0.0, max: 0.72, sun_glow: 0.45 };
            lk.sun = Sun { direction: Vec3::new(0.6, 0.55, -0.3).normalize(), color: [1.0, 0.86, 0.70], intensity: 2.8 };
            lk.ambient = [0.36, 0.40, 0.52];
            lk.snow_line = -400.0;
            lk.tree_line = 900.0;
            lk.plants = [([0.30, 0.30, 0.22], [0.72, 0.70, 0.56]), ([0.55, 0.42, 0.18], [0.95, 0.82, 0.46]), ([0.16, 0.30, 0.08], [0.50, 0.68, 0.24]), ([0.30, 0.30, 0.22], [0.72, 0.70, 0.56]), ([0.46, 0.42, 0.30], [0.84, 0.80, 0.64])];
            lk.stone = [0.80, 0.82, 0.86];
            lk.plaster = [0.92, 0.97, 1.05];
            lk.slate = [0.62, 0.58, 0.54];
            lk.timber = [0.62, 0.46, 0.34];
            lk.frame = [0.90, 0.78, 0.50];
            lk.northern = true;
            lk.wild_trees = 0.5;
            lk.tufts = 0.25;
        }
        // the high steppe: golden grass to the horizon, wildflowers, a deep high-altitude sky, stones floating in it
        "aurelan" => {
            kinds[0] = ([0.54, 0.58, 0.28], [0.38, 0.42, 0.18], [0.68, 0.70, 0.38]);
            kinds[4] = ([0.76, 0.66, 0.38], [0.58, 0.48, 0.25], [0.88, 0.80, 0.52]);
            kinds[5] = ([0.46, 0.48, 0.28], [0.30, 0.32, 0.18], [0.60, 0.62, 0.38]);
            kinds[2] = ([0.54, 0.50, 0.56], [0.34, 0.31, 0.38], [0.70, 0.67, 0.72]);
            kinds[13] = ([0.50, 0.60, 0.30], [0.34, 0.44, 0.18], [0.64, 0.72, 0.40]);
            kinds[10] = ([0.66, 0.56, 0.40], [0.48, 0.40, 0.27], [0.80, 0.70, 0.54]);
            lk.leaf = [[0.40, 0.56, 0.18], [0.46, 0.60, 0.20], [0.36, 0.52, 0.20]];
            lk.water = [0.02, 0.12, 0.20];
            lk.sky = Sky { zenith: [0.02, 0.18, 0.72], horizon: [0.74, 0.86, 0.98], ground: [0.4, 0.4, 0.25], physical: false, stars: 0.0, clouds: 0.65, moon: 0.0 };
            lk.fog = Fog { color: [0.76, 0.86, 0.98], density: 0.00003, height_falloff: 0.0003, base_height: 0.0, max: 0.6, sun_glow: 0.3 };
            lk.sun = Sun { direction: Vec3::new(0.55, 0.25, -0.6).normalize(), color: [1.0, 0.95, 0.84], intensity: 3.3 };
            lk.ambient = [0.34, 0.38, 0.50];
            lk.snow_line = 4600.0;
            lk.tree_line = 3200.0;
            lk.plants = [([0.30, 0.34, 0.12], [0.74, 0.76, 0.40]), ([0.55, 0.42, 0.18], [0.95, 0.82, 0.46]), ([0.16, 0.30, 0.08], [0.50, 0.68, 0.24]), ([0.20, 0.32, 0.10], [0.60, 0.72, 0.30]), ([0.52, 0.44, 0.22], [0.94, 0.84, 0.54])];
            lk.stone = [0.86, 0.70, 0.52];
            lk.plaster = [0.98, 0.95, 0.88];
            lk.frame = [0.30, 0.52, 0.86];
            lk.timber = [0.70, 0.50, 0.34];
            lk.steppe = true;
            lk.wild_trees = 0.06;
        }
        _ => {}
    }
    // a full sunset: the sun on the horizon, a gold and rose sky, violet shade
    if sunset {
        lk.sky.zenith = [0.045, 0.10, 0.40];
        lk.sky.horizon = [1.10, 0.50, 0.24];
        lk.sky.clouds = 0.95;
        lk.fog = Fog { color: [0.86, 0.52, 0.44], density: 0.00009, height_falloff: 0.0010, base_height: 0.0, max: 0.72, sun_glow: 0.9 };
        lk.sun = Sun { direction: Vec3::new(0.90, -0.36, -0.19).normalize(), color: [1.0, 0.66, 0.38], intensity: 3.6 };
        lk.ambient = [0.46, 0.38, 0.52];
        lk.water = [0.012, 0.10, 0.13];
        // blue slate against the pink sky
        lk.slate = [0.95, 1.35, 2.1];
        // (the low gold light takes the blue out of green: cooler, paler greens to start from)
        lk.leaf = [[0.36, 0.50, 0.20], [0.42, 0.52, 0.22], [0.30, 0.46, 0.22]];
        for k in [0, 2, 3] {
            lk.plants[k] = ([0.30, 0.38, 0.19], [0.70, 0.76, 0.42]);
        }
        kinds[GRASS] = ([0.42, 0.48, 0.27], [0.30, 0.37, 0.19], [0.56, 0.60, 0.36]);
        kinds[MEADOW] = ([0.47, 0.52, 0.31], [0.34, 0.41, 0.22], [0.64, 0.66, 0.44]);
        kinds[ROCK] = ([0.62, 0.58, 0.58], [0.38, 0.34, 0.40], [0.82, 0.78, 0.74]);
    }
    // evening anywhere: the continent's own sky and haze warmed, a low gold sun, violet shade
    if evening && !sunset && name != "valdmere" {
        let to = |a: [f32; 3], b: [f32; 3], t: f32| [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t);
        lk.sky.zenith = to(lk.sky.zenith, [0.10, 0.18, 0.46], 0.75);
        lk.sky.horizon = to(lk.sky.horizon, [1.0, 0.70, 0.50], 0.85);
        lk.fog.color = to(lk.fog.color, [0.94, 0.72, 0.62], 0.80);
        lk.fog.sun_glow = lk.fog.sun_glow.max(0.5);
        lk.sun = Sun { direction: Vec3::new(0.75, 0.45, -0.24).normalize(), color: [1.0, 0.76, 0.52], intensity: lk.sun.intensity };
        lk.ambient = to(lk.ambient, [0.38, 0.33, 0.44], 0.75);
    }
    // wet rock: the region's rock darker, a touch greener
    let (rb, rd, rl) = kinds[ROCK];
    let wet = |c: [f32; 3]| [c[0] * 0.5, c[1] * 0.52, c[2] * 0.5];
    kinds.push((wet(rb), wet(rd), wet(rl)));
    lk.kinds = kinds;
    lk
}

/// A painted ground picture (seamless, n x n, sRGB RGBA) of one kind: flat colour in soft patches, then its marks.
fn painted(kind: usize, lk: &Look, n: usize) -> Vec<u8> {
    let (base, dark, lite) = lk.kinds[kind];
    let mut img = vec![[0f32; 3]; n * n];
    let pn = |x: f32, y: f32, cells: i64, k: u64| -> f32 {
        let (gx, gy) = (x * cells as f32, y * cells as f32);
        let (xi, yi) = (gx.floor() as i64, gy.floor() as i64);
        let (fx, fy) = (gx - xi as f32, gy - yi as f32);
        let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
        let h = |a: i64, b: i64| hash(a.rem_euclid(cells), b.rem_euclid(cells), k);
        let a = h(xi, yi) + (h(xi + 1, yi) - h(xi, yi)) * sx;
        let b = h(xi, yi + 1) + (h(xi + 1, yi + 1) - h(xi, yi + 1)) * sx;
        a + (b - a) * sy
    };
    let mix = |a: [f32; 3], b: [f32; 3], t: f32| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
    for j in 0..n {
        for i in 0..n {
            let (u, v) = (i as f32 / n as f32, j as f32 / n as f32);
            let patch = pn(u, v, 4, 3 + kind as u64) * 0.6 + pn(u, v, 9, 5 + kind as u64) * 0.4;
            let t = ((patch - 0.5) * 2.2).clamp(-1.0, 1.0);
            img[j * n + i] = if t < 0.0 { mix(base, dark, -t * 0.5) } else { mix(base, lite, t * 0.35) };
            // rows across the fields (along u): furrows and the crop's lines
            if kind == WHEAT || kind == CROP || kind == PLOWED {
                let rows = if kind == PLOWED { 64.0 } else { 40.0 };
                let r = (v * rows).fract();
                let furrow = if r < 0.35 { 0.72 } else if r < 0.5 { 0.86 } else { 1.0 + (r - 0.5) * 0.25 };
                let c = &mut img[j * n + i];
                for k in 0..3 {
                    c[k] *= furrow;
                }
            }
            if lk.desert && (kind == GRASS || kind == GOLDEN || kind == MEADOW) {
                // wind ripples in the sand
                let r = (v * 46.0 + (pn(u, v, 5, 91 + kind as u64) - 0.5) * 7.0 + (pn(u, v, 13, 97) - 0.5) * 1.5).fract();
                let shade = if r < 0.2 { 0.9 + r * 0.25 } else { 1.0 + (r - 0.2) * 0.05 };
                let c = &mut img[j * n + i];
                for k in 0..3 {
                    c[k] *= shade;
                }
            }
            if kind == COBBLE {
                // paving: worn stones of many shapes fitted together, each its own tone, lit along its upper edge, dark
                // gaps with a little moss
                let cells = 14i64;
                let (gx, gy) = (u * cells as f32, v * cells as f32);
                let (xi, yi) = (gx.floor() as i64, gy.floor() as i64);
                let (mut d1, mut d2, mut own, mut up) = (9.0f32, 9.0f32, 0.0f32, 0.0f32);
                for b in -2..=2 {
                    for a in -2..=2 {
                        let (cx, cy) = ((xi + a).rem_euclid(cells), (yi + b).rem_euclid(cells));
                        let (px, py) = ((xi + a) as f32 + 0.16 + 0.68 * hash(cx, cy, 91), (yi + b) as f32 + 0.16 + 0.68 * hash(cx, cy, 93));
                        let (dx, dy) = (gx - px, gy - py);
                        let d = (dx * dx + dy * dy).sqrt();
                        if d < d1 {
                            d2 = d1;
                            d1 = d;
                            own = hash(cx, cy, 95);
                            up = dy;
                        } else if d < d2 {
                            d2 = d;
                        }
                    }
                }
                let edge = d2 - d1;
                let c = &mut img[j * n + i];
                let warm = [1.0 + (own - 0.5) * 0.10, 1.0, 1.0 - (own - 0.5) * 0.14];
                for k in 0..3 {
                    c[k] *= (0.80 + own * 0.42) * warm[k] * (1.0 - (up * 0.16).clamp(-0.10, 0.12));
                }
                if edge < 0.16 {
                    *c = mix(*c, [dark[0] * 0.62, dark[1] * 0.66, dark[2] * 0.58], ((0.16 - edge) / 0.09).clamp(0.0, 1.0) * 0.9);
                }
            }
        }
    }
    let mut put = |x: f32, y: f32, c: [f32; 3], a: f32| {
        let (xi, yi) = ((x.round() as i64).rem_euclid(n as i64) as usize, (y.round() as i64).rem_euclid(n as i64) as usize);
        let p = &mut img[yi * n + xi];
        for k in 0..3 {
            p[k] += (c[k] - p[k]) * a;
        }
    };
    let mut seed = 0x51EDu64 + kind as u64 * 7919;
    let mut rnd = || { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); ((seed >> 33) as f32) / (1u64 << 31) as f32 };
    match kind {
        GRASS | GOLDEN | SCRUB | MEADOW | CROP | WHEAT => {
            for pass in 0..2 {
                for _ in 0..(n * n / if kind == WHEAT || kind == CROP { 120 } else { 30 }) {
                    let (x, y) = (rnd() * n as f32, rnd() * n as f32);
                    let len = 5.0 + rnd() * 9.0;
                    let lean = -0.5 + rnd() * 0.5;
                    let c = if pass == 0 { dark } else { [lite[0] * (0.85 + rnd() * 0.2), lite[1] * (0.9 + rnd() * 0.15), lite[2]] };
                    let steps = (len * 1.5) as usize;
                    for s in 0..steps {
                        let f = s as f32 / steps as f32;
                        put(x + lean * f * len + f * f * 2.0 * lean, y - f * len, c, 0.7 * (1.0 - f * 0.5));
                    }
                }
            }
            if kind == MEADOW {
                // flowers: small dabs of white, yellow and pale violet
                for _ in 0..(n * n / 900) {
                    let (x, y) = (rnd() * n as f32, rnd() * n as f32);
                    let c = [[0.95, 0.95, 0.92], [0.96, 0.84, 0.30], [0.74, 0.62, 0.86]][(rnd() * 3.0) as usize % 3];
                    for (dx, dy) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)] {
                        put(x + dx, y + dy, c, 0.9);
                    }
                }
            }
        }
        DIRT | TRACK | PEBBLES | PLOWED => {
            let count = if kind == PEBBLES { n * n / 60 } else { n * n / 260 };
            for _ in 0..count {
                let (x, y, r) = (rnd() * n as f32, rnd() * n as f32, if kind == PEBBLES { 1.5 + rnd() * 3.0 } else { 1.0 + rnd() * 2.5 });
                let c = [lite[0] * (0.8 + rnd() * 0.3), lite[1] * (0.8 + rnd() * 0.3), lite[2] * (0.8 + rnd() * 0.3)];
                for dy in -(r as i32) - 1..=(r as i32) + 1 {
                    for dx in -(r as i32) - 1..=(r as i32) + 1 {
                        let d = ((dx * dx + dy * dy) as f32).sqrt();
                        if d <= r {
                            let shade = if dy < 0 { 1.0 } else { 0.78 };
                            put(x + dx as f32, y + dy as f32, [c[0] * shade, c[1] * shade, c[2] * shade], 0.9);
                        }
                    }
                }
            }
            if kind == TRACK {
                // two wheel ruts along u
                for j in 0..n {
                    let v = j as f32 / n as f32;
                    for rut in [0.3f32, 0.7] {
                        let d = (v - rut).abs();
                        if d < 0.05 {
                            for i in 0..n {
                                let p = &mut img[j * n + i];
                                for k in 0..3 {
                                    p[k] *= 0.86 + d * 2.8;
                                }
                            }
                        }
                    }
                }
            }
        }
        ROCK => {
            for j in 0..n {
                for i in 0..n {
                    let (u, v) = (i as f32 / n as f32, j as f32 / n as f32);
                    let f = pn(u + pn(u, v, 3, 41) * 0.2, v, 6, 43);
                    let band = ((f * 5.0).floor() / 5.0 - 0.5) * 0.35;
                    let p = &mut img[j * n + i];
                    for k in 0..3 {
                        p[k] *= 1.0 + band;
                    }
                    // seams in the rock: soft, unbroken lines (a hard one-pixel line breaks into dots once it's filtered)
                    let seam = 1.0 - ((pn(u, v, 7, 47) - 0.5).abs() - 0.006).max(0.0) / 0.014;
                    if seam > 0.0 {
                        let a = seam.min(1.0) * 0.28;
                        for k in 0..3 {
                            p[k] = p[k] * (1.0 - a) + dark[k] * 0.75 * a;
                        }
                    }
                }
            }
        }
        LITTER => {
            for _ in 0..(n * n / 120) {
                let (x, y) = (rnd() * n as f32, rnd() * n as f32);
                let c = [[0.42, 0.30, 0.14], [0.30, 0.34, 0.14], [0.50, 0.40, 0.18]][(rnd() * 3.0) as usize % 3];
                for (dx, dy) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                    put(x + dx, y + dy, c, 0.8);
                }
            }
        }
        _ => {
            for _ in 0..(n * n / 400) {
                put(rnd() * n as f32, rnd() * n as f32, [1.0, 1.0, 1.0], 1.0);
            }
        }
    }
    img.iter().flat_map(|c| [(c[0].clamp(0.0, 1.0) * 255.0) as u8, (c[1].clamp(0.0, 1.0) * 255.0) as u8, (c[2].clamp(0.0, 1.0) * 255.0) as u8, 255]).collect()
}

// ------------------------------------------------------------------------------------------------ the ground's pages

struct Ground {
    land: std::sync::Arc<Land>,
    look: std::sync::Arc<Look>,
    half: f64,
    pages: u32,
    /// Each kind's picture at every size (halved each time), its width, how many metres it covers, its middle colour.
    pics: Vec<(Vec<Vec<[f32; 3]>>, usize, f32, [f32; 3])>,
}

/// A repeating picture between its texels, at (u, v) in repeats.
fn between(pic: &[[f32; 3]], n: usize, u: f64, v: f64) -> [f32; 3] {
    let (x, y) = (u.rem_euclid(1.0) * n as f64 - 0.5, v.rem_euclid(1.0) * n as f64 - 0.5);
    let (xi, yi) = (x.floor(), y.floor());
    let (fx, fy) = ((x - xi) as f32, (y - yi) as f32);
    let at = |a: i64, b: i64| pic[((yi as i64 + b).rem_euclid(n as i64) as usize) * n + (xi as i64 + a).rem_euclid(n as i64) as usize];
    let (a, b, c, d) = (at(0, 0), at(1, 0), at(0, 1), at(1, 1));
    [0, 1, 2].map(|k| (a[k] * (1.0 - fx) + b[k] * fx) * (1.0 - fy) + (c[k] * (1.0 - fx) + d[k] * fx) * fy)
}

impl Ground {
    /// Each kind's share at a point from the land alone (height, slope, damp and dry, the water's edge).
    fn base_weights(&self, x: f64, y: f64) -> [f32; KINDS] {
        let l = &self.land;
        // under the sea: pale sand, with coral on the reef shelf
        if let Some((sd, c)) = l.sea(x, y) {
            if sd < -3.0 {
                let mut w = [0f32; KINDS];
                let coral = if -sd < c.reef * FT { ((fbm(x / 14.0, y / 14.0, 427, 3) - 0.48) * 4.0).clamp(0.0, 1.0) } else { 0.0 };
                // coral takes the snow's colour slot (no region with a reef has snow)
                w[SNOW] = coral;
                w[PEBBLES] = 1.0 - coral;
                return w;
            }
            // the beach: sand up from the waterline, now wider, now narrower
            let wide = 12.0 + 20.0 * fbm(x / 90.0, y / 90.0, 433, 3) as f64 + (fbm(x / 4.0, y / 4.0, 439, 2) as f64 - 0.5) * 5.0;
            if sd < wide && l.height(x, y) < c.level * FT + 2.6 {
                let mut w = [0f32; KINDS];
                w[PEBBLES] = 1.0;
                return w;
            }
        }
        let e = l.height(x, y) + l.f.base * FT;
        let ew = e + (fbm(x / 700.0, y / 700.0, 61, 4) as f64 - 0.5) * 600.0;
        let d = 6.0;
        let slope = ((l.height(x + d, y) - l.height(x - d, y)).powi(2) + (l.height(x, y + d) - l.height(x, y - d)).powi(2)).sqrt() / (2.0 * d);
        // snow lies on the gentler slopes; the steep faces stay bare rock (the anime mountains' dark crags)
        let steep = ((slope - 0.9) / 0.4).clamp(0.0, 1.0);
        let snow = (((ew - self.look.snow_line) / 250.0).clamp(0.0, 1.0) * (1.0 - steep)) as f32;
        let rock = (((ew - (self.look.snow_line - 800.0)) / 600.0).clamp(0.0, 1.0).max(((slope - self.look.rock_slope) / 0.25).clamp(0.0, 1.0))) as f32 * (1.0 - snow);
        let dirt = ((fbm(x / 35.0, y / 35.0, 77, 4) - 0.66) * 5.0).clamp(0.0, 1.0) * (1.0 - rock) * (1.0 - snow);
        let mut rest = (1.0 - snow - rock - dirt).max(0.0);
        let mut w = [0f32; KINDS];
        // at the water: pebbles and wet ground
        if let Some(level) = l.water_level_near(x, y) {
            let above = l.height(x, y) - level;
            let peb = (1.0 - (above / 0.7).clamp(0.0, 1.0)) as f32 * rest;
            w[PEBBLES] = peb;
            rest -= peb;
        }
        let damp = fbm(x / 5200.0, y / 5200.0, 151, 4) + fbm(x / 900.0, y / 900.0, 157, 3) * 0.35 - (e / 3000.0) as f32;
        // (the jungle isles and the elves' woods stay green: only a little of them ever dries gold)
        let dry = ((0.25 - damp) * 4.0).clamp(0.0, 1.0) * if self.look.tropical || self.look.elven { 0.12 } else { 1.0 };
        let scrub = ((fbm(x / 260.0, y / 260.0, 163, 4) - 0.62) * 4.0).clamp(0.0, 1.0) * 0.7;
        // green round a waterfall's pool, even in the desert: the spray keeps it watered
        let mut green = 0.0f32;
        for &(c, r, level) in &l.pools {
            let d = ((x - c[0]).powi(2) + (y - c[1]).powi(2)).sqrt() + (fbm(x / 20.0, y / 20.0, 481, 3) as f64 - 0.5) * r * 0.9;
            // (only on the ground round the pool, not up on the cliff top above it)
            let low = 1.0 - ((l.height(x, y) - level - 6.0) / 6.0).clamp(0.0, 1.0);
            green = green.max(((1.0 - ((d - r * 1.05) / (r * 1.4)).clamp(0.0, 1.0)) * low) as f32);
        }
        if green > 0.0 {
            // (none at the cliff's foot: a cliff's face takes its colour from the ground right under it, so grass
            // there would run green all the way up the rock)
            let h0 = l.height(x, y);
            let rise = [(14.0, 0.0), (-14.0, 0.0), (0.0, 14.0), (0.0, -14.0), (10.0, 10.0), (-10.0, 10.0), (10.0, -10.0), (-10.0, -10.0)].iter().map(|(dx, dy)| l.height(x + dx, y + dy) - h0).fold(0.0f64, f64::max);
            green *= (1.0 - ((rise - 4.0) / 6.0).clamp(0.0, 1.0)) as f32;
        }
        let lush = ((fbm(x / 180.0, y / 180.0, 167, 3) - 0.55) * 4.0).clamp(0.0, 1.0) * (1.0 - dry);
        w[GRASS] = rest * (1.0 - dry) * (1.0 - scrub) * (1.0 - lush);
        w[MEADOW] = rest * (1.0 - scrub) * lush;
        w[GOLDEN] = rest * dry * (1.0 - scrub) * (1.0 - lush);
        w[SCRUB] = rest * scrub;
        w[DIRT] = dirt;
        w[ROCK] = rock;
        w[SNOW] = snow;
        if green > 0.0 {
            // (the rock stays rock)
            let g = green * (1.0 - rock);
            for v in w.iter_mut() {
                *v *= 1.0 - g;
            }
            w[OASIS] += g;
        }
        w
    }

    /// How dark and wet with a waterfall's spray the rock is here (0 to 1): beside and behind the fall, in streaks
    /// down the face, on the cliff only (`h`: the ground's height here), not the floor below it or the top.
    fn wet(&self, x: f64, y: f64, h: f64) -> f32 {
        let mut k = 0f32;
        for n in self.land.notches.iter().filter(|n| !n.lava) {
            let (rx, ry) = (x - n.lip[0], y - n.lip[1]);
            let along = -(rx * n.back[0] + ry * n.back[1]);
            let lat = rx * n.back[1] - ry * n.back[0];
            if along < -4.0 || along > 120.0 {
                continue;
            }
            let fall_hw = n.hw / 0.75;
            let streak = fbm(lat / 6.0, along / 80.0, 487, 3) as f64;
            let spread = fall_hw * (2.8 + along / 30.0) * (0.6 + 0.8 * streak);
            let near = (1.0 - ((lat.abs() - spread * 0.5) / (spread * 0.5)).clamp(0.0, 1.0)) as f32;
            let on_cliff = ((h - n.foot - 2.0) / 5.0).clamp(0.0, 1.0) * ((n.level + 1.0 - h) / 2.0).clamp(0.0, 1.0);
            k = k.max(near * on_cliff as f32);
        }
        k
    }

    /// The cover's kinds over the land's: fields, woods, roads (`fine`: at this exact point; else the cell's).
    fn cover(&self, x: f64, y: f64, w: &mut [f32; KINDS]) -> f32 {
        let Some(cov) = &self.land.cover else { return 0.0 };
        let Some(at) = cov.idx(x, y) else { return 0.0 };
        let mut angle = 0.0f32;
        let blend = |w: &mut [f32; KINDS], k: usize, a: f32| {
            for v in w.iter_mut() {
                *v *= 1.0 - a;
            }
            w[k] += a;
        };
        if cov.wood[at] > 0 {
            // (no leaves lie on a cliff: the rock shows)
            let lies = 0.82 * (1.0 - w[ROCK]);
            blend(w, LITTER, lies);
        }
        // inside a walled town: paving and packed earth; in a village's middle: worn earth
        let mut walled = false;
        for t in &self.land.towns {
            let d = ((x - t.at[0] * FT).powi(2) + (y - t.at[1] * FT).powi(2)).sqrt() / (t.radius * FT);
            if t.walls && d < 1.0 {
                walled = true;
                let pave = if self.look.northern { 0.0 } else if d < 0.12 { 1.0 } else { ((fbm(x / 14.0, y / 14.0, 173, 3) - 0.35) * 3.0).clamp(0.0, 1.0) };
                // (in the north, snow between the houses)
                blend(w, if self.look.northern { SNOW } else { TRACK }, 0.9 * (1.0 - pave));
                blend(w, COBBLE, 0.9 * pave);
            } else if !t.walls && d < 0.45 {
                blend(w, DIRT, (0.55 * (1.0 - d / 0.45)) as f32);
            }
        }
        if walled && self.land.terraces(x, y).is_some() {
            let l = &self.land;
            let (hx, hy) = (l.height(x + 3.0, y) - l.height(x - 3.0, y), l.height(x, y + 3.0) - l.height(x, y - 3.0));
            let slope = (hx * hx + hy * hy).sqrt() / 6.0;
            let green = ((fbm(x / 11.0, y / 11.0, 177, 3) - 0.46) * 5.0).clamp(0.0, 1.0);
            blend(w, if self.look.northern { SNOW } else { GRASS }, smooth(0.16, 0.34, slope) as f32 * 0.95);
            blend(w, ROCK, smooth(0.55, 0.85, slope) as f32 * (1.0 - green * 0.75));
        }
        if !walled && self.land.quay(x, y) {
            for (l, r) in self.land.rivers.iter().filter(|(_, r)| !r.lava) {
                let (d, s) = l.dist(x, y);
                let t = s / l.len().max(1.0);
                let hw = (r.width[0] + (r.width[1] - r.width[0]) * t) * FT / 2.0 * (0.9 + 0.2 * fbm(s / 300.0, 0.0, 61, 2) as f64);
                blend(w, COBBLE, (1.0 - smooth(hw + 9.0, hw + 9.8, d)) as f32);
            }
        }
        let fid = cov.field[at];
        // no fields up a cliff: the rock shows through where the ground is too steep to plough
        // and none inside a town's walls
        // nor under water (the river runs over the field's edge: its bed shows through)
        let drowned = fid > 0 && self.land.water_level_near(x, y).map(|l| self.land.height(x, y) < l + 0.6).unwrap_or(false);
        if fid > 0 && !walled && !drowned {
            let l = &self.land;
            let (hx, hy) = (l.height(x + 4.0, y) - l.height(x - 4.0, y), l.height(x, y + 4.0) - l.height(x, y - 4.0));
            let slope = (hx * hx + hy * hy).sqrt() / 8.0;
            let steep = ((slope - 0.35) / 0.25).clamp(0.0, 1.0) as f32;
            let edge = cov.field_edge[at] as f32 / 10.0;
            let inner = ((edge - 1.2) / 1.0).clamp(0.0, 1.0);
            let h = hash(fid as i64, 3, 97);
            let farm = self.land.farms.iter().find(|(sh, _)| sh.inside(x, y));
            let mix = farm.map(|(_, a)| a.kind.as_str()).unwrap_or("mixed");
            let k = match mix {
                "wheat" => if h < 0.6 { WHEAT } else if h < 0.85 { CROP } else { PLOWED },
                "green" => if h < 0.6 { CROP } else if h < 0.8 { MEADOW } else { WHEAT },
                "meadow" => if h < 0.7 { MEADOW } else { GRASS },
                _ => [WHEAT, CROP, PLOWED, MEADOW, WHEAT, CROP, GOLDEN][(h * 7.0) as usize % 7],
            };
            angle = farm.map(|(_, a)| a.angle as f32).unwrap_or(0.0) + if hash(fid as i64, 5, 99) < 0.3 { 90.0 } else { 0.0 };
            blend(w, k, inner * 0.97 * (1.0 - steep));
        }
        for l in &self.land.f.lairs {
            let d = ((x - l.at[0] * FT).powi(2) + (y - l.at[1] * FT).powi(2)).sqrt() / l.worn();
            if d < 1.0 {
                let worn = smooth(1.0, 0.45, d) as f32 * (0.55 + 0.9 * fbm(x / 7.0, y / 7.0, 179, 3)).min(1.0);
                blend(w, DIRT, worn * 0.9);
            }
        }
        let (d, rk) = cov.road_dist(x, y);
        let edge_d = d - 12.0;
        if edge_d < 1.5 {
            let road = &self.land.roads[rk.min(self.land.roads.len() - 1)].1;
            let k = if road.kind == "dirt" { TRACK } else { COBBLE };
            let a = (1.0 - ((edge_d + 0.6 + (fbm(x / 6.0, y / 6.0, 171, 3) as f64 - 0.5) * 0.6) / 1.6).clamp(0.0, 1.0)) as f32;
            blend(w, k, a);
            // the verges: worn earth along the road's edge
            let verge = (1.0 - ((edge_d - 0.4).abs() / 1.6).clamp(0.0, 1.0)) as f32 * 0.45;
            if k == TRACK || road.kind == "paved" {
                blend(w, DIRT, verge * (1.0 - a));
            }
            if rk < self.land.roads.len() {
                let (_, dir) = self.land.roads[rk].0.at(self.land.roads[rk].0.dist(x, y).1);
                angle = (dir[1].atan2(dir[0]) as f32).to_degrees();
            }
        }
        angle
    }

    fn far_colour(&self, x: f64, y: f64) -> [f32; 3] {
        let mut w = self.base_weights(x, y);
        self.cover(x, y, &mut w);
        let mut c = [0f32; 3];
        for k in 0..KINDS {
            for ch in 0..3 {
                c[ch] += self.pics[k].3[ch] * w[k];
            }
        }
        c
    }
}

impl hearth_render::vt::PageSource for Ground {
    fn pages(&self) -> u32 {
        self.pages
    }
    fn page(&self, mip: u32, px: u32, py: u32) -> Option<Vec<u8>> {
        use hearth_render::vt::PAGE;
        let n = (self.pages >> mip).max(1);
        if px >= n || py >= n {
            return None;
        }
        let size = 2.0 * self.half;
        let page_size = size / n as f64;
        let texel = (page_size / PAGE as f64) as f32;
        let (x0, y0) = (-self.half + px as f64 * page_size, -self.half + py as f64 * page_size);
        const GN: usize = 9;
        let grid: Vec<[f32; KINDS]> = (0..GN * GN).map(|k| self.base_weights(x0 + page_size * (k % GN) as f64 / (GN - 1) as f64, y0 + page_size * (k / GN) as f64 / (GN - 1) as f64)).collect();
        // near a waterfall: its wet rock worked out for every texel (finer than the grid can hold), from the slope
        // on a finer grid of its own
        const SN: usize = 33;
        let near_fall = self.land.notches.iter().any(|n| !n.lava && (x0 - 130.0..x0 + page_size + 130.0).contains(&n.lip[0]) && (y0 - 130.0..y0 + page_size + 130.0).contains(&n.lip[1]));
        let slopes: Vec<f64> = if near_fall {
            let l = &self.land;
            (0..SN * SN).map(|k| {
                let (x, y) = (x0 + page_size * (k % SN) as f64 / (SN - 1) as f64, y0 + page_size * (k / SN) as f64 / (SN - 1) as f64);
                l.height(x, y)
            }).collect()
        } else {
            Vec::new()
        };
        let mut out = vec![0u8; (PAGE * PAGE * 4) as usize];
        for ty in 0..PAGE {
            for tx in 0..PAGE {
                let (fx, fy) = ((tx as f64 + 0.5) / PAGE as f64, (ty as f64 + 0.5) / PAGE as f64);
                let (wx, wy) = (x0 + fx * page_size, y0 + fy * page_size);
                let (gx, gy) = (fx * (GN - 1) as f64, fy * (GN - 1) as f64);
                let (i0, j0) = ((gx as usize).min(GN - 2), (gy as usize).min(GN - 2));
                let (ax, ay) = ((gx - i0 as f64) as f32, (gy - j0 as f64) as f32);
                let mut w = [0f32; KINDS];
                for k in 0..KINDS {
                    w[k] = (grid[j0 * GN + i0][k] * (1.0 - ax) + grid[j0 * GN + i0 + 1][k] * ax) * (1.0 - ay) + (grid[(j0 + 1) * GN + i0][k] * (1.0 - ax) + grid[(j0 + 1) * GN + i0 + 1][k] * ax) * ay;
                }
                if near_fall {
                    let (sx, sy) = (fx * (SN - 1) as f64, fy * (SN - 1) as f64);
                    let (i0, j0) = ((sx as usize).min(SN - 2), (sy as usize).min(SN - 2));
                    let (ax, ay) = (sx - i0 as f64, sy - j0 as f64);
                    let sl = (slopes[j0 * SN + i0] * (1.0 - ax) + slopes[j0 * SN + i0 + 1] * ax) * (1.0 - ay) + (slopes[(j0 + 1) * SN + i0] * (1.0 - ax) + slopes[(j0 + 1) * SN + i0 + 1] * ax) * ay;
                    let k = if std::env::var("VT_WET").is_ok() { self.wet(wx, wy, sl) } else { 0.0 };
                    if k > 0.0 {
                        for v in w.iter_mut() {
                            *v *= 1.0 - k;
                        }
                        w[WET] += k;
                    }
                }
                let angle = self.cover(wx, wy, &mut w).to_radians();
                let (ca, sa) = (angle.cos() as f64, angle.sin() as f64);
                let patch = 0.88 + fbm(wx / 80.0, wy / 80.0, 141, 3) * 0.24;
                let mut c = [0f32; 3];
                for k in 0..KINDS {
                    if w[k] <= 1e-4 {
                        continue;
                    }
                    let (pic, pn, metres, avg) = &self.pics[k];
                    let p = if texel > metres / 5.0 {
                        *avg
                    } else {
                        // rows and ruts follow the field's or road's way; the rest lie as they are
                        let (ux, uy) = if matches!(k, WHEAT | CROP | PLOWED | TRACK | COBBLE) { (wx * ca + wy * sa, -wx * sa + wy * ca) } else { (wx, wy) };
// the size of the picture whose texels are as big as the page's: a picture finer than that broke
                        // up into a weave of dots
                        let size = (texel * *pn as f32 / metres).max(1.0).log2();
                        let level = (size.round() as usize).min(pic.len() - 1);
                        let (m, mn) = (&pic[level], (pn >> level).max(1));
                        let near = between(m, mn, ux / *metres as f64, -uy / *metres as f64);
                        // the same picture turned and larger, one or the other in drifting patches: no repeat to see
                        // (rows, ruts and cobbles keep their way)
                        let mut p = near;
                        if !matches!(k, WHEAT | CROP | PLOWED | TRACK | COBBLE) {
                            let (tx, ty) = ((ux * 0.788 + uy * 0.616) * 0.618, (uy * 0.788 - ux * 0.616) * 0.618);
                            let other = between(m, mn, tx / *metres as f64 + 0.37, -ty / *metres as f64 + 0.71);
                            let t = ((fbm(ux / (*metres as f64 * 0.9), uy / (*metres as f64 * 0.9), 311 + k as u64, 2) - 0.5) * 6.0 + 0.5).clamp(0.0, 1.0) as f32;
                            p = [0, 1, 2].map(|i| near[i] * (1.0 - t) + other[i] * t);
                        }
                        // far off only its middle colour is left, faded to so there's no line where it changes
                        let gone = ((size - 3.0) / 3.5).clamp(0.0, 1.0);
                        [0, 1, 2].map(|i| p[i] + (avg[i] - p[i]) * gone)
                    };
                    for ch in 0..3 {
                        c[ch] += p[ch] * w[k];
                    }
                }
                let o = ((ty * PAGE + tx) * 4) as usize;
                for ch in 0..3 {
                    out[o + ch] = (c[ch] * patch).round().clamp(0.0, 255.0) as u8;
                }
                out[o + 3] = 255;
            }
        }
        Some(out)
    }
}

// ------------------------------------------------------------------------------------------------ building

/// What stands on the ground and how high it is, for the views and for walking about (its own copies, so a thread
/// can grow the grass ahead of the player).
#[derive(Clone)]
struct Grower {
    land: std::sync::Arc<Land>,
    ground: std::sync::Arc<Ground>,
    lk: std::sync::Arc<Look>,
    occupied: std::sync::Arc<std::collections::HashSet<(i64, i64)>>,
    /// The ground as it's drawn: heights every `step` metres, `n` + 1 a side.
    heights: std::sync::Arc<Vec<f32>>,
    n: usize,
    step: f64,
    half: f64,
    /// The great bridges' decks: where each stands, how long and how wide.
    decks: std::sync::Arc<Vec<(Mat4, f32, f32)>>,
    /// Every fire burning in the open: where, how wide and how tall.
    fires: std::sync::Arc<Vec<(Vec3, f32, f32)>>,
    /// The front doors, and what's behind them.
    homes: std::sync::Arc<home::Homes>,
}

impl Grower {
    fn ground_at(&self, x: f64, y: f64) -> f32 {
        let (gx, gy) = ((x + self.half) / self.step, (y + self.half) / self.step);
        let (i, j) = (gx.floor().clamp(0.0, (self.n - 1) as f64) as usize, gy.floor().clamp(0.0, (self.n - 1) as f64) as usize);
        let (fx, fy) = ((gx - i as f64).clamp(0.0, 1.0) as f32, (gy - j as f64).clamp(0.0, 1.0) as f32);
        let c = |di: usize, dj: usize| self.heights[(j + dj) * (self.n + 1) + i + di];
        let (za, zb, zc, zd) = (c(0, 0), c(1, 0), c(0, 1), c(1, 1));
        if fx + fy <= 1.0 { za + (zb - za) * fx + (zc - za) * fy } else { zd + (zc - zd) * (1.0 - fx) + (zb - zd) * (1.0 - fy) }
    }

    /// Where feet stand: the ground as it's drawn, or a great bridge's deck.
    fn stand(&self, x: f64, y: f64) -> f32 {
        let mut z = self.ground_at(x, y);
        for (at, len, wide) in self.decks.iter() {
            let l = at.inverse().transform_point3(Vec3::new(x as f32, y as f32, at.w_axis.z));
            if l.x >= 0.0 && l.x <= *len && l.y.abs() < wide / 2.0 {
                z = z.max(at.transform_point3(Vec3::new(l.x, l.y, hearth_game::grand::hump(*len, l.x))).z);
            }
        }
        z
    }

    /// The tuft growing at a spot (its kind and place), if any, for an eye `d` metres off.
    fn tuft(&self, x: f64, y: f64, d: f32) -> Option<(usize, Mat4)> {
        let (land, ground, lk) = (&*self.land, &*self.ground, &*self.lk);
        let cov = land.cover.as_ref()?;
        // (how far over the water beside it, if there's any)
        // (by the ground as it's drawn: its squares can cut a steep shore lower than it is)
        let over = land.water_level_near(x, y).map(|l| land.height(x, y).min(self.stand(x, y) as f64 + Land::drop(x, y)) - l);
        if self.occupied.contains(&(((x / 2.0).floor()) as i64, ((y / 2.0).floor()) as i64)) || over.is_some_and(|o| o < 0.16) || land.lava_heat(x, y) > 0.12 {
            // (a bare strip of bank: no blades standing up through the water or its foam)
            return None;
        }
        let mut w = ground.base_weights(x, y);
        ground.cover(x, y, &mut w);
        let grass = w[GRASS] + w[MEADOW] + w[SCRUB] * 0.6;
        let (kind, amount, tall) = if w[WHEAT] > 0.5 { (1, w[WHEAT], 0.98) } else if w[CROP] > 0.5 { (2, w[CROP], 0.5) } else if w[GOLDEN] > grass.max(0.3) { (4, w[GOLDEN], 0.55) } else if w[MEADOW] > 0.45 && hash(x as i64, y as i64, 229) < 0.35 { (3, w[MEADOW], 0.5) } else { {
            // open grass: knee-high here, ankle-high there, with drifts of flowers in it
            let drift = fbm(x / 13.0, y / 13.0, 251, 3) + (fbm(x / 60.0, y / 60.0, 253, 2) - 0.5) * 0.5;
            let low = 0.22 + 0.40 * fbm(x / 22.0, y / 22.0, 257, 2);
            let bloom = !lk.desert && !lk.demon && grass > 0.45 && drift > 0.52 && hash((x * 2.0) as i64, (y * 2.0) as i64, 229) < ((drift - 0.52) * 6.0).min(0.75);
            (if bloom { 3 } else { 0 }, grass + w[LITTER] * 0.72, if bloom { low + 0.16 } else { low })
        } };
        // the desert's sand grows only a thin scatter of grass; fields and crops keep theirs
        let amount = if kind == 0 || kind == 4 || (lk.desert && kind == 3) { amount * lk.tufts } else { amount };
        // reed beds: tall and thick along a marsh's pools
        let marsh = land.marshes.iter().find(|(sh, _)| sh.sdist(x, y) > -200.0).map(|(_, m)| m.level * FT);
        let (kind, amount, tall) = match marsh {
            Some(l) if land.height(x, y) < l + 1.3 => {
                // thinner and shorter right at the water's edge, thick and tall a little way up the bank
                let up = ((land.height(x, y) - l - 0.5) / 0.6).clamp(0.0, 1.0) as f32;
                (if hash(x as i64, y as i64, 243) < 0.3 { 4 } else { 0 }, 0.35 + 0.5 * up, 0.7 + 0.9 * up + hash((x * 3.0) as i64, (y * 3.0) as i64, 247) * 0.9)
            }
            _ => (kind, amount, tall),
        };
        // down a bank to the water: thick short grass, and stands of reeds at its edge
        let (kind, amount, tall) = match over {
            Some(o) if o < 1.3 && marsh.is_none() && kind != 1 && !lk.desert => {
                if o < 0.55 && fbm(x / 7.0, y / 7.0, 263, 2) > 0.52 {
                    (if hash(x as i64, y as i64, 243) < 0.25 { 4 } else { 0 }, 0.9, 0.95 + hash((x * 3.0) as i64, (y * 3.0) as i64, 247) * 0.7)
                } else {
                    (kind, amount.max(0.55 + 0.3 * o as f32), tall * (0.6 + 0.3 * o as f32))
                }
            }
            _ => (kind, amount, tall),
        };
        // short and thin along a road's edge, full height a few feet off it
        let off = cov.road_dist(x, y).0 - 12.0;
        let (amount, tall) = if kind != 1 && off < 2.6 {
            if off < 0.22 {
                return None;
            }
            let k = ((off - 0.22) / 2.4).clamp(0.0, 1.0) as f32;
            (if amount > 0.3 { amount.max(0.5) } else { amount } * (0.45 + 0.55 * k), tall * (0.22 + 0.78 * k * k.sqrt()))
        } else {
            (amount, tall)
        };
        if hash((x * 7.0) as i64, (y * 7.0) as i64, 233) > amount * 1.15 {
            return None;
        }
        let sc = (0.75 + hash((x * 3.0) as i64, (y * 3.0) as i64, 239) * 0.6) * (1.0 + d / 110.0 * 0.6);
        // (a short one is narrow too: pressed flat, its three cards lay on the road's edge like a star)
        let width = if kind == 1 { 0.55 } else { 0.6 * (tall / 0.27).clamp(0.3, 1.0) } * sc;
        Some((kind, Mat4::from_scale_rotation_translation(Vec3::new(width, width, tall * sc), Quat::from_rotation_z(hash((x * 5.0) as i64, (y * 5.0) as i64, 241) * 6.28), Vec3::new(x as f32, y as f32, self.ground_at(x, y) - 0.05))))
    }
}

/// A country home's own paint: its shutters', and its window boxes' flowers'.
fn homely(seed: u64) -> ([f32; 3], [f32; 3]) {
    const SHUTTERS: [[f32; 3]; 7] = [[0.24, 0.42, 0.34], [0.22, 0.36, 0.56], [0.62, 0.24, 0.20], [0.80, 0.62, 0.28], [0.42, 0.30, 0.50], [0.30, 0.50, 0.52], [0.50, 0.33, 0.20]];
    const FLOWERS: [[f32; 3]; 5] = [[0.90, 0.32, 0.34], [0.95, 0.62, 0.78], [0.96, 0.78, 0.30], [0.62, 0.48, 0.88], [0.95, 0.52, 0.28]];
    (SHUTTERS[(hash(seed as i64, 1, 991) * 6.99) as usize].map(|v| v.powf(1.6)), FLOWERS[(hash(seed as i64, 2, 991) * 4.99) as usize].map(|v| v.powf(1.6)))
}

/// Everything built, one mesh per surface (each house, wall and tower moved into place and added in).
#[derive(Default)]
struct Built {
    parts: HashMap<Surface, MeshData>,
    /// Each surface's colour tint where it isn't white (shutters, awnings by the house).
    tinted: Vec<(Surface, [f32; 3], MeshData)>,
    /// The Blender buildings standing (`stock`).
    stood: Vec<stock::Stood>,
}

impl Built {
    fn add(&mut self, b: &Building, t: Mat4) {
        for (s, m) in &b.parts {
            let dst = self.parts.entry(*s).or_default();
            append(dst, m, t);
        }
    }
    fn add_tinted(&mut self, b: &Building, t: Mat4, shutter: [f32; 3], awning: [f32; 3]) {
        for (s, m) in &b.parts {
            match s {
                Surface::Shutter | Surface::Awning => {
                    let tint = if *s == Surface::Shutter { shutter } else { awning };
                    let mut mm = MeshData::default();
                    append(&mut mm, m, t);
                    self.tinted.push((*s, tint, mm));
                }
                _ => {
                    let dst = self.parts.entry(*s).or_default();
                    append(dst, m, t);
                }
            }
        }
    }
}

/// A temple in the way of the land.
fn own_temple(lk: &Look, seed: u64, size: f32) -> Building {
    use hearth_game::landmarks as l;
    if lk.steppe { l::standing_stones(seed, 10.0 * size) } else if lk.tropical { l::island_temple(seed, size) } else if lk.demon { l::demon_temple(seed, size) } else if lk.northern { l::stave_hall(seed, size) } else if lk.elven { l::elf_temple(seed, size) } else if lk.desert { l::domed_temple(seed, size) } else { l::temple(seed, size) }
}

fn append(dst: &mut MeshData, m: &MeshData, t: Mat4) {
    let base = dst.vertices.len() as u32;
    let nm = Mat4::from_quat(Quat::from_mat4(&t));
    for v in &m.vertices {
        let p = t.transform_point3(Vec3::from(v.pos));
        let n = nm.transform_vector3(Vec3::from(v.normal));
        dst.vertices.push(Vertex { pos: p.into(), normal: n.into(), uv: v.uv });
    }
    dst.indices.extend(m.indices.iter().map(|i| i + base));
}

// ------------------------------------------------------------------------------------------------ grass and crops

/// A tuft: three crossed upright cards 1 wide and 1 tall, lit as if facing up (so a field of them shades as one).
/// A street's paving as anime paints it: rows of rounded setts, each its own shade, a light upper edge, dark joints.
/// Repeats every picture (10.5 ft).
fn setts_picture(n: usize) -> Vec<u8> {
    const ROWS: i64 = 13;
    let rows = ROWS as f64;
    let mut px = vec![255u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let (u, v) = (x as f64 / n as f64, y as f64 / n as f64);
            // (joints wander a little)
            let wob = |k: u64| ((u * std::f64::consts::TAU * 3.0 + k as f64).sin() * (v * std::f64::consts::TAU * 4.0 + k as f64 * 1.7).cos()) * 0.0035;
            let (u, v) = (u + wob(1), v + wob(2));
            let row = (v * rows).floor();
            let fy = v * rows - row;
            let r = (row as i64).rem_euclid(ROWS);
            // seven to nine stones in a row, each row's own widths
            let count = 7 + (hash(r, 3, 821) * 2.99) as i64;
            let along = (u + hash(r, 5, 823) as f64).rem_euclid(1.0) * count as f64;
            let at = |i: i64| i as f64 + if i.rem_euclid(count) == 0 { 0.0 } else { (hash(i.rem_euclid(count), r, 827) as f64 - 0.5) * 0.36 };
            let mut i = along.floor() as i64;
            if along < at(i) {
                i -= 1;
            } else if along >= at(i + 1) {
                i += 1;
            }
            let (a, b) = (at(i), at(i + 1));
            // metres from the stone's edges, its corners rounded
            let (wide, tall) = ((b - a) / count as f64 * 3.2, 3.2 / rows);
            let (px_, py) = ((along - (a + b) / 2.0) / count as f64 * 3.2, (fy - 0.5) * tall);
            let round = 0.055;
            let (qx, qy) = (px_.abs() - (wide / 2.0 - 0.012 - round), py.abs() - (tall / 2.0 - 0.012 - round));
            let inside = -((qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - round);
            let id = i.rem_euclid(count);
            let shade = 0.84 + 0.26 * hash(id, r, 829);
            let warm = hash(id, r, 831) - 0.5;
            let grit = ((hash((x / 5) as i64, (y / 5) as i64, 833) - 0.5) * 0.025 + ((u * 40.0 + hash(id, r, 835) as f64 * 9.0).sin() * (v * 34.0).cos()) as f32 * 0.018) as f32;
            let mut c = [0.70 * shade + warm * 0.05, 0.665 * shade, 0.62 * shade - warm * 0.05];
            let d = inside as f32;
            if d < 0.024 {
                // the worn edge: lit on the upper side, shaded on the lower
                let k = (1.0 - d.max(0.0) / 0.024) * if py > 0.0 { -0.16 } else { 0.10 };
                c = c.map(|v| v * (1.0 + k));
            }
            let joint = smooth(-0.003, 0.004, inside) as f32;
            let dark = [0.33, 0.30, 0.27];
            let o = (y * n + x) * 4;
            for ch in 0..3 {
                px[o + ch] = ((dark[ch] + (c[ch] + grit - dark[ch]) * joint).clamp(0.0, 1.0) * 255.0) as u8;
            }
        }
    }
    px
}

pub(crate) fn tuft_mesh(n: [f32; 3]) -> MeshData {
    let mut m = MeshData::default();
    for k in 0..3 {
        let a = k as f32 / 3.0 * std::f32::consts::PI;
        let (dx, dy) = (a.cos() * 0.5, a.sin() * 0.5);
        // (a hair inside its picture: right at the edge the roots came round to the top, as a dark dash)
        let base = m.vertices.len() as u32;
        m.vertices.push(Vertex { pos: [-dx, -dy, 0.0], normal: n, uv: [0.012, 0.99] });
        m.vertices.push(Vertex { pos: [dx, dy, 0.0], normal: n, uv: [0.988, 0.99] });
        m.vertices.push(Vertex { pos: [dx * 1.15, dy * 1.15, 1.0], normal: n, uv: [0.988, 0.03] });
        m.vertices.push(Vertex { pos: [-dx * 1.15, -dy * 1.15, 1.0], normal: n, uv: [0.012, 0.03] });
        m.indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    m
}

// ------------------------------------------------------------------------------------------------ main

fn main() {
    // PLAY=1: walk it yourself, in a window. PLAY_TEST=folder: the same with nobody at the controls, for pictures.
    // (nothing here is ray traced: without it the graphics card needn't keep a second copy of every mesh)
    // SAFETY: nothing else is running yet.
    unsafe { std::env::set_var("HEARTH_NO_RAY_TRACING", "1") };
    if let Ok(dir) = std::env::var("PLAY_TEST") {
        play::test(std::path::Path::new(&dir));
    } else if std::env::var("PLAY").is_ok() {
        let settings = hearth_game::Settings { width: 1920, height: 1080, fullscreen: std::env::var("WINDOWED").is_err(), capture_mouse: true, sound: true, upscale: match std::env::var("UPSCALE").as_deref() { Ok("off") => hearth_render::Upscale::Off, Ok("fast") => hearth_render::Upscale::Performance, _ => hearth_render::Upscale::Quality }, ..Default::default() };
        if let Err(e) = hearth_game::run(hearth_game::Game::new("Neverdeep"), settings, |g, r, _| region(Some(r), Some(g))) {
            eprintln!("{e}");
            std::process::exit(1);
        }
    } else {
        region(None, None);
    }
}

/// A labyrinth's floor to walk in.
fn under(r: &mut Renderer, g: &mut hearth_game::Game, floor: labyrinth::Floor, trip: journey::Journey) {
    let t0 = std::time::Instant::now();
    let mut cover = journey::Cover::new(r, &trip.file);
    let here = trip.file.parent().unwrap_or(std::path::Path::new(".")).to_path_buf();
    let regions = if here.join("monsters.json").exists() { here.clone() } else { std::path::PathBuf::from(std::env::var("REGIONS").unwrap_or("all".into())) };
    let hero = std::env::var("HERO").expect("HERO: the hero's file");
    let c: hearth_game::creator::Character = serde_json::from_str(&std::fs::read_to_string(&hero).expect("the hero's file")).expect("the hero's file");
    let hero = hearth_game::creator::Hero::new(r, &c).expect("the hero");
    if let Some(c) = &mut cover {
        c.show(r, 0.2);
    }
    let mut places = Vec::new();
    for (k, s) in floor.spawns.iter().enumerate() {
        let mut n = 0;
        for (name, many) in &s.folk {
            for _ in 0..*many {
                let (a, d) = (people::rnd(k * 31 + n, 71) * std::f32::consts::TAU, people::rnd(k * 31 + n, 72).sqrt() * s.radius.max(1.0) * 0.7);
                n += 1;
                places.push((name.clone(), Vec3::from(s.at) + Vec3::new(a.cos() * d, a.sin() * d, 0.5), Vec3::from(s.at), a, s.radius));
            }
        }
    }
    let mut scene = floor.air();
    let dwellers = floor.people.clone();
    let below = below::Below::open(r, floor);
    let mut wants: Vec<monsters::Place> = places.into_iter().map(|(name, at, mid, yaw, radius)| {
        // (never in the rock: back to the middle of its place)
        let at = if below.room(at + Vec3::Z * 0.6) > 0.5 { at } else { mid + Vec3::Z * 0.5 };
        monsters::Place { range: (radius * 0.4).min(12.0), ..monsters::Place::new(&name, at.truncate().extend(below.stand(at)), yaw) }
    }).collect();
    let mut folk = people::People::default();
    let list = std::env::var("MONSTERS").map(std::path::PathBuf::from).unwrap_or_else(|_| [regions.join("monsters.json"), "monsters.json".into()].into_iter().find(|p| p.exists()).unwrap_or_default());
    let forms = monsters::forms(&list).map_err(|e| eprintln!("no monsters: {e}")).ok();
    // whoever lives, trades or shelters down here, and the monsters that have become people
    let strangers = forms.as_ref().map(|f| monsters::people_among(f, &monsters::folk_dir(&regions).map(|p| monsters::shaped(&p)).unwrap_or_default(), &mut wants)).unwrap_or_default();
    let wardrobe = std::env::var("PEOPLE").ok();
    if let Some(w) = wardrobe.as_ref().filter(|_| !dwellers.is_empty() || !strangers.is_empty()) {
        use hearth_game::folk::{People as P, Someone};
        let stem = trip.file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let continent = [("cinder", "Mordessa"), ("coral", "Kaelthos"), ("frozen", "Hrimgard"), ("rootdeep", "Elunwyr"), ("sunken", "Sahrun"), ("undersky", "Aurelan")].iter().find(|c| stem.starts_with(c.0)).map_or("Valdmere", |c| c.1);
        let land = hearth_game::folk::land(continent, &stem);
        let seed = stem.bytes().fold(7u64, |a, b| a.wrapping_mul(131).wrapping_add(b as u64)) % 1_000_003;
        let known: Vec<people::Known> = dwellers.iter().enumerate().map(|(k, d)| {
            let at = Vec3::from(d.at);
            let s = Someone::new(seed.wrapping_mul(977).wrapping_add(k as u64), &land, Some(d.trade.as_str()).filter(|t| !t.is_empty()));
            // (turned to whoever's beside them, or to the room)
            let to = dwellers.iter().enumerate().filter(|(j, _)| *j != k).map(|(_, o)| Vec3::from(o.at)).filter(|o| o.distance(at) < 6.0).min_by(|a, b| a.distance(at).total_cmp(&b.distance(at)));
            let yaw = to.map_or(people::rnd(k, 73) * 6.28, |o| (o.y - at.y).atan2(o.x - at.x));
            let people = match d.people.to_ascii_lowercase().as_str() { "elf" => P::Elf, "dwarf" => P::Dwarf, "beastfolk" => P::Beastfolk, "demon" => P::Demon, "human" => P::Human, _ => s.people };
            let role = if d.trade.contains("guard") || d.trade.contains("watch") { "guard" } else { "folk" };
            people::Known { at: at.truncate().extend(below.stand(at + Vec3::Z * 0.5)), yaw, name: s.name.clone(), trade: d.trade.clone(), says: Vec::new(), people, man: s.man, old: s.old, colors: Vec::new(), role: role.into(), cloak: k % 3 == 0, tall: 1.0 }
        }).collect();
        match people::People::gather(r, w, continent, &land, seed, &[], Vec::new(), Vec::new(), &[], &strangers, &known) {
            Ok(p) => folk = p,
            Err(e) => eprintln!("nobody lives down here: {e}"),
        }
        eprintln!("{} people down here ({:.0} s, {:.1} GB)", folk.count(), t0.elapsed().as_secs_f32(), rss());
    }
    if let Some(f) = &forms {
        let maker = wardrobe.and_then(|w| {
            let parts = [regions.join("folk"), regions.join("../folk"), std::path::PathBuf::from("folk")].into_iter().find(|p| p.join("weapons").is_dir())?;
            Some(monsters::Maker { wardrobe: w.into(), shaped: monsters::shaped(&parts), parts, motion: std::env::var("MOTION").unwrap_or("../motion".into()).into() })
        });
        match monsters::Horde::gather(r, f, [regions.join("monsters")].iter().find(|p| p.is_dir()).map(|p| p.as_path()), maker.as_ref(), std::mem::take(&mut wants)) {
            Ok(h) => folk.horde = h,
            Err(e) => eprintln!("no monsters: {e}"),
        }
    }
    eprintln!("{} monsters ({:.0} s, {:.1} GB)", folk.horde.count().0, t0.elapsed().as_secs_f32(), rss());
    if let Some(c) = &mut cover {
        c.show(r, 0.5);
    }
    let orb = below::orb(r);
    scene.objects.push(orb);
    let (at, yaw) = below.door(trip.came.as_deref());
    r.keep_no_copies();
    play::start_below(g, r, hero, folk, at, yaw, scene, below, trip);
    eprintln!("the floor's ready ({:.0} s, {:.1} GB); on the graphics card: {}", t0.elapsed().as_secs_f32(), rss(), r.holds());
}

/// Builds the region and draws its views, or with a `game` sets it up to be walked in.
fn region(mut given: Option<&mut Renderer>, mut game: Option<&mut hearth_game::Game>) {
    let args: Vec<String> = std::env::args().collect();
    // (the region's file, or any spot of the planet: `journey`)
    let trip = journey::Journey::open(args.get(1).expect("the region's file"));
    let path = trip.file.clone();
    let out = std::path::PathBuf::from(args.get(2).cloned().unwrap_or_else(|| "region".into()));
    std::fs::create_dir_all(&out).expect("the pictures' folder");
    let (w, ht) = std::env::var("SIZE").ok().and_then(|v| v.split_once('x').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))).unwrap_or((1920u32, 1080u32));
    if let Ok(floor) = labyrinth::Floor::read(&path) {
        return under(given.expect("a graphics card"), game.expect("a floor is played (its pictures: labyrinth_view)"), floor, trip);
    }
    let t0 = std::time::Instant::now();
    let mut cover = given.as_mut().filter(|_| game.is_some()).and_then(|r| journey::Cover::new(r, &path));
    // (what loading has finished with goes back to the PC as it goes, not all at the end)
    let loading = std::sync::Arc::new(());
    {
        let still = std::sync::Arc::downgrade(&loading);
        std::thread::spawn(move || while still.upgrade().is_some() {
            std::thread::sleep(std::time::Duration::from_millis(1500));
            hearth_render::give_back_memory();
        });
    }
    let mut land = load(&path);
    let half = land.f.half * FT;
    let lk = std::sync::Arc::new({
        let mut l = look(&land.f.look, &land.f.time);
        if land.f.wild_trees > 0.0 {
            l.wild_trees = land.f.wild_trees as f32;
        }
        l.lies_on(&land.f.ground);
        l
    });
    let wanted: Vec<String> = args.get(3).map(|s| s.split(',').map(String::from).collect()).unwrap_or_else(|| land.f.views.iter().map(|v| v.name.clone()).collect());
    land.cover = Some(make_cover(&land, half));
    eprintln!("cover drawn ({:.0} s)", t0.elapsed().as_secs_f32());
    let land = std::sync::Arc::new(land);
    // PROBE=x0,y0,x1,y1,n: the ground's height (feet) at n points along a line (feet), for placing things
    if let Ok(v) = std::env::var("PROBE") {
        let p: Vec<f64> = v.split(',').filter_map(|t| t.parse().ok()).collect();
        let n = p.get(4).copied().unwrap_or(10.0) as usize;
        for k in 0..=n {
            let f = k as f64 / n.max(1) as f64;
            let (x, y) = (p[0] + (p[2] - p[0]) * f, p[1] + (p[3] - p[1]) * f);
            eprintln!("({:.0}, {:.0}): {:.0} ft, heat {:.2}{}", x, y, land.height(x * FT, y * FT) / FT, land.lava_heat(x * FT, y * FT), land.water_level_near(x * FT, y * FT).map(|l| format!(" (water at {:.0})", l / FT)).unwrap_or_default());
        }
        return;
    }
    let gz = |x: f64, y: f64| -> f32 { (land.height(x, y) - Land::drop(x, y)) as f32 };

    // the ground's meshes: the detailed square at 8 m, the far land out to 190 miles at about 500 m round it. The
    // far grid's lines fall on the square's edge, and the square's edge band eases onto the far land's coarser
    // shape, so the two meet without a step.
    let far_step = half / (half / 500.0).round().max(1.0);
    let far_n = 1200usize;
    let far_half = far_step * far_n as f64 / 2.0;
    let far_z = |x: f64, y: f64| -> f32 {
        let (gx, gy) = (x / far_step, y / far_step);
        let (x0, y0) = (gx.floor(), gy.floor());
        let (fx, fy) = ((gx - x0) as f32, (gy - y0) as f32);
        let g = |i: f64, j: f64| gz(i * far_step, j * far_step) - 2.0;
        let (a, b, c, d) = (g(x0, y0), g(x0 + 1.0, y0), g(x0, y0 + 1.0), g(x0 + 1.0, y0 + 1.0));
        (a * (1.0 - fx) + b * fx) * (1.0 - fy) + (c * (1.0 - fx) + d * fx) * fy
    };
    let make = |half_m: f64, n: usize, hole: f64, sink: f32| -> MeshData {
        let step = 2.0 * half_m / n as f64;
        let hs: Vec<f32> = (0..(n + 1) * (n + 1)).map(|k| {
            let (i, j) = (k % (n + 1), k / (n + 1));
            let (x, y) = (-half_m + i as f64 * step, -half_m + j as f64 * step);
            let z = gz(x, y);
            if hole > 0.0 {
                return z;
            }
            let inn = half_m - x.abs().max(y.abs());
            let t = (1.0 - inn / 900.0).clamp(0.0, 1.0) as f32;
            if t <= 0.0 {
                return z;
            }
            let t = t * t * (3.0 - 2.0 * t);
            z + (far_z(x, y) - z) * t
        }).collect();
        let mut verts = Vec::with_capacity((n + 1) * (n + 1));
        for j in 0..=n {
            for i in 0..=n {
                let z = hs[j * (n + 1) + i];
                let zx = hs[j * (n + 1) + (i + 1).min(n)] - hs[j * (n + 1) + i.saturating_sub(1)];
                let zy = hs[(j + 1).min(n) * (n + 1) + i] - hs[j.saturating_sub(1) * (n + 1) + i];
                let nrm = Vec3::new(-zx / (2.0 * step) as f32, -zy / (2.0 * step) as f32, 1.0).normalize();
                verts.push(Vertex { pos: [(-half_m + i as f64 * step) as f32, (-half_m + j as f64 * step) as f32, z - sink], normal: nrm.into(), uv: [i as f32 / n as f32, 1.0 - j as f32 / n as f32] });
            }
        }
        let mut idx = Vec::new();
        for j in 0..n {
            for i in 0..n {
                let (x, y) = (-half_m + (i as f64 + 0.5) * step, -half_m + (j as f64 + 0.5) * step);
                // only a square wholly under the near ground is left out (else a crack opens along the region's edge)
                if hole > 0.0 && x.abs() + step * 0.5 <= hole + 1.0 && y.abs() + step * 0.5 <= hole + 1.0 {
                    continue;
                }
                let a = (j * (n + 1) + i) as u32;
                let (b, c) = (a + 1, a + (n + 1) as u32);
                idx.extend([a, b, c, b, c + 1, c]);
            }
        }
        // the detailed square hangs a skirt down its edge, so no gap shows where it meets the coarser far land
        if hole == 0.0 {
            let edge: Vec<usize> = (0..n).map(|i| i).chain((0..n).map(|j| j * (n + 1) + n)).chain((0..n).map(|i| n * (n + 1) + n - i)).chain((0..n).map(|j| (n - j) * (n + 1))).collect();
            let start = verts.len() as u32;
            for &k in &edge {
                let mut v = verts[k];
                v.pos[2] -= 400.0;
                verts.push(v);
            }
            let m = edge.len();
            for e in 0..m {
                let (a, b) = (edge[e] as u32, edge[(e + 1) % m] as u32);
                let (c, d) = (start + e as u32, start + ((e + 1) % m) as u32);
                idx.extend([a, c, b, b, c, d, a, b, c, b, d, c]);
            }
        }
        MeshData { vertices: verts, indices: idx, ..MeshData::default() }
    };
    let near_n = ((2.0 * half / 8.0) as usize).min(1400);
    let near_mesh = make(half, near_n, 0.0, 0.0);
    let near_step = 2.0 * half / near_n as f64;
    let near_h: Vec<f32> = near_mesh.vertices.iter().map(|v| v.pos[2]).collect();
    // the ground's height as the near mesh draws it (on its own two triangles a square), for setting things on it
    let mz = |x: f64, y: f64| -> f32 {
        let (gx, gy) = ((x + half) / near_step, (y + half) / near_step);
        let (i, j) = (gx.floor().clamp(0.0, (near_n - 1) as f64) as usize, gy.floor().clamp(0.0, (near_n - 1) as f64) as usize);
        let (fx, fy) = ((gx - i as f64).clamp(0.0, 1.0) as f32, (gy - j as f64).clamp(0.0, 1.0) as f32);
        let c = |di: usize, dj: usize| near_h[(j + dj) * (near_n + 1) + i + di];
        let (za, zb, zc, zd) = (c(0, 0), c(1, 0), c(0, 1), c(1, 1));
        if fx + fy <= 1.0 { za + (zb - za) * fx + (zc - za) * fy } else { zd + (zc - zd) * (1.0 - fx) + (zb - zd) * (1.0 - fy) }
    };
    let far_mesh = make(far_half, far_n, half, 2.0);
    // The near ground cut into tiles, so a view can swap the tiles round the eye for a finer patch (below).
    let tile_n = (near_n / 50).max(1);
    let tb = |k: usize| k * near_n / tile_n;
    let mut near_tiles: Vec<([usize; 4], MeshData)> = Vec::new();
    for tj in 0..tile_n {
        for ti in 0..tile_n {
            let (i0, i1, j0, j1) = (tb(ti), tb(ti + 1), tb(tj), tb(tj + 1));
            let w = i1 - i0 + 1;
            let mut verts = Vec::with_capacity(w * (j1 - j0 + 1));
            for j in j0..=j1 {
                for i in i0..=i1 {
                    verts.push(near_mesh.vertices[j * (near_n + 1) + i]);
                }
            }
            let mut idx = Vec::new();
            for j in 0..(j1 - j0) {
                for i in 0..(i1 - i0) {
                    let a = (j * w + i) as u32;
                    let (b, c) = (a + 1, a + w as u32);
                    idx.extend([a, b, c, b, c + 1, c]);
                }
            }
            near_tiles.push(([i0, i1, j0, j1], MeshData { vertices: verts, indices: idx, ..MeshData::default() }));
        }
    }
    // and its skirt, on its own
    let skirt_mesh = {
        let grid = near_n * near_n * 6;
        let mut map = std::collections::HashMap::new();
        let mut verts = Vec::new();
        let mut idx = Vec::new();
        for &k in &near_mesh.indices[grid..] {
            let e = *map.entry(k).or_insert_with(|| { verts.push(near_mesh.vertices[k as usize]); verts.len() as u32 - 1 });
            idx.push(e);
        }
        MeshData { vertices: verts, indices: idx, ..MeshData::default() }
    };
    eprintln!("ground built ({:.0} s)", t0.elapsed().as_secs_f32());

    let pics: Vec<(Vec<Vec<[f32; 3]>>, usize, f32, [f32; 3])> = (0..KINDS).map(|k| {
        let n = 512;
        let p = painted(k, &lk, n);
        let metres = match k { ROCK => 10.0, SNOW => 8.0, COBBLE => 4.0, TRACK => 4.5, WHEAT | CROP => 9.0, PLOWED => 7.0, _ => 6.0 };
        let mut avg = [0f32; 3];
        for c in p.chunks(4) {
            for ch in 0..3 {
                avg[ch] += c[ch] as f32;
            }
        }
        let mut sizes = vec![p.chunks(4).map(|c| [c[0] as f32, c[1] as f32, c[2] as f32]).collect::<Vec<_>>()];
        let mut m = n;
        while m > 4 {
            let big = sizes.last().unwrap();
            let h = m / 2;
            sizes.push((0..h * h).map(|i| { let (x, y) = (i % h * 2, i / h * 2); [0, 1, 2].map(|k| (big[y * m + x][k] + big[y * m + x + 1][k] + big[(y + 1) * m + x][k] + big[(y + 1) * m + x + 1][k]) * 0.25) }).collect());
            m = h;
        }
        (sizes, n, metres, avg.map(|v| v / (n * n) as f32))
    }).collect();
    let ground = std::sync::Arc::new(Ground { land: land.clone(), look: lk.clone(), half, pages: 2048, pics });
    let picture = |half_m: f64, n: usize| -> Vec<u8> {
        let mut px = Vec::with_capacity(n * n * 4);
        for j in 0..n {
            for i in 0..n {
                let (x, y) = (-half_m + (i as f64 + 0.5) / n as f64 * 2.0 * half_m, half_m - (j as f64 + 0.5) / n as f64 * 2.0 * half_m);
                let mut c = ground.far_colour(x, y);
                // the far land's own woods and fields (beyond the region, by rule)
                if x.abs() > half || y.abs() > half {
                    let wood = ((fbm(x / 4000.0, y / 4000.0, 181, 4) - 0.55) * 5.0).clamp(0.0, 0.8);
                    let fields = fbm(x / 600.0, y / 600.0, 187, 2);
                    let e = land.height(x, y) + land.f.base * FT;
                    if e < lk.tree_line {
                        c = [c[0] * (1.0 - wood) + 55.0 * wood, c[1] * (1.0 - wood) + 70.0 * wood, c[2] * (1.0 - wood) + 40.0 * wood];
                        let f = 0.9 + fields * 0.2;
                        c = [c[0] * f, c[1] * f, c[2] * f];
                    }
                }
                px.extend_from_slice(&[c[0].clamp(0.0, 255.0) as u8, c[1].clamp(0.0, 255.0) as u8, c[2].clamp(0.0, 255.0) as u8, 255]);
            }
        }
        px
    };
    let mut own;
    let mut r: &mut Renderer = match given {
        Some(r) => r,
        None => {
            own = Renderer::headless(w, ht).expect("a graphics card (or lavapipe)");
            &mut own
        }
    };
    let toon = |c: [f32; 3]| Material { color: [c[0], c[1], c[2], 1.0], roughness: 0.9, kind: MaterialKind::Toon, ink: false, ..Material::default() };
    let near_tex = r.add_texture(&picture(half, 2048), 2048, 2048).expect("near ground");
    let far_tex = r.add_texture(&picture(far_half, 2048), 2048, 2048).expect("far ground");
    eprintln!("ground pictures ({:.0} s)", t0.elapsed().as_secs_f32());
    if let Some(c) = &mut cover {
        c.show(r, 0.36);
    }
    r.set_virtual_texture(ground.clone(), hearth_render::vt::VtArea { min: glam::Vec2::splat(-half as f32), size: glam::Vec2::splat(2.0 * half as f32) });
    let shade = Some([0.62, 0.68, 0.86]);
    let mut near_mat = Material { texture: Some(near_tex), virtual_texture: true, shade, ..toon([1.0, 1.0, 1.0]) };
    // The banks of lava rivers and lakes glow with their heat (a picture of it over the near land, its light given
    // off by the ground itself, so both banks glow evenly and none hangs on where a lamp happens to stand)
    if land.rivers.iter().any(|(_, r)| r.lava) || land.lakes.iter().any(|(_, l)| l.lava) {
        let n = 2048usize;
        let mut px = Vec::with_capacity(n * n * 4);
        for j in 0..n {
            for i in 0..n {
                let (x, y) = (-half + (i as f64 + 0.5) / n as f64 * 2.0 * half, half - (j as f64 + 0.5) / n as f64 * 2.0 * half);
                let v = (land.lava_heat(x, y) * 255.0).round() as u8;
                px.extend_from_slice(&[v, v, v, 255]);
            }
        }
        near_mat.emissive_map = Some(r.add_texture(&px, n as u32, n as u32).expect("heat picture"));
        near_mat.emissive = [1.4, 0.46, 0.11];
        near_mat.shader = Some(r.heat_glow_shader().expect("the heat glow"));
    }
    let mut objs: Vec<Object> = near_tiles.iter().map(|(_, m)| Object { mesh: r.add_mesh(m).unwrap(), transform: Mat4::IDENTITY, material: near_mat.clone() }).collect();
    let n_near = objs.len() + 1;
    objs.push(Object { mesh: r.add_mesh(&skirt_mesh).unwrap(), transform: Mat4::IDENTITY, material: near_mat.clone() });
    objs.push(Object { mesh: r.add_mesh(&far_mesh).unwrap(), transform: Mat4::IDENTITY, material: Material { texture: Some(far_tex), shade, ..toon([1.0, 1.0, 1.0]) } });
    drop(near_tiles);
    let cov = land.cover.as_ref().unwrap();
    let on_road = |x: f64, y: f64, pad: f64| -> bool {
        let (d, k) = cov.road_dist(x, y);
        let _ = k;
        d - 12.0 < pad
    };

    // ---------------------------------------------------------------- the built things
    let mut built = Built::default();
    let mut fountains: Vec<(Vec3, f32)> = Vec::new();
    let mut occupied: std::collections::HashSet<(i64, i64)> = std::collections::HashSet::new();
    let claim = |occ: &mut std::collections::HashSet<(i64, i64)>, c: Vec3, rot: f32, w: f32, d: f32, test: bool| -> bool {
        // the footprint (front at y = 0, depth toward +y) in 2 m cells
        let (ca, sa) = (rot.cos(), rot.sin());
        let mut cells = Vec::new();
        let mut u = -w / 2.0;
        while u <= w / 2.0 {
            let mut v = 0.0;
            while v <= d {
                let (x, y) = (c.x + u * ca - v * sa, c.y + u * sa + v * ca);
                cells.push(((x / 2.0).floor() as i64, (y / 2.0).floor() as i64));
                v += 1.5;
            }
            u += 1.5;
        }
        if test && cells.iter().any(|k| occ.contains(k)) {
            return false;
        }
        occ.extend(cells);
        true
    };
    // castles first (they claim their ground)
    let (mut palace_stock, mut palaces) = (stock::Stock::default(), Vec::new());
    for c in &land.castles {
        let (x, y) = (c.at[0] * FT, c.at[1] * FT);
        let k = c.size.max(0.3) as f32;
        let rot = (c.facing as f32).to_radians();
        let z = gz(x, y);
        // (made in Blender: the biggest thing for miles, in the city's own stone)
        let one = if c.made.is_empty() { None } else { stock::shelf(&path).map(|d| stock::Stock::open(&d, &[&c.made])).filter(|s| !s.made.is_empty()) };
        let blender = one.is_some();
        if let Some(one) = one {
            let at = Mat4::from_translation(Vec3::new(x as f32, y as f32, z - 0.3)) * Mat4::from_rotation_z(rot) * Mat4::from_scale(Vec3::splat(k));
            let mut st = stock::Stood::new(0, at, [0.62, 0.20, 0.18], [0.62, 0.20, 0.18]);
            st.tints.0 = [[1.0; 3], [1.0; 3], [1.0; 3], [1.0; 3], [0.55, 0.16, 0.16], [0.62, 0.18, 0.16], [1.0; 3]];
            palaces.extend(palace_stock.join(one, vec![st]));
        }
        let keep = if blender { Building { parts: Vec::new() } } else if let Some(o) = hearth_game::grand::palaces::Order::named(&c.order) { hearth_game::grand::palaces::palace(o, c.seed + 1) } else if lk.steppe { hearth_game::landmarks::khan_court(c.seed + 1, k) } else if lk.northern { hearth_game::landmarks::jarls_hall(c.seed + 1, k) } else if lk.elven { hearth_game::landmarks::elf_palace(c.seed + 1, k) } else if lk.desert { hearth_game::landmarks::desert_palace(c.seed + 1, k) } else if lk.tropical { hearth_game::landmarks::island_fort(c.seed + 1, k) } else if lk.demon { hearth_game::landmarks::demon_castle(c.seed + 1, k) } else if c.grand { hearth_game::grand::grand_castle(c.seed + 1) } else { hearth_game::landmarks::castle(c.seed + 1, k) };
        built.add_tinted(&keep, Mat4::from_translation(Vec3::new(x as f32, y as f32, z - 0.3)) * Mat4::from_rotation_z(rot) * Mat4::from_scale(Vec3::splat(if c.grand { k } else { 1.0 })), if c.grand { [0.16, 0.36, 0.13] } else { [1.0; 3] }, [0.93, 0.90, 0.82]);
        let half_c = if c.grand { 92.0 } else { 80.0 } * k;
        let mut v = -half_c;
        while v < half_c {
            let mut u = -half_c;
            while u < half_c {
                occupied.insert((((x as f32 + u) / 2.0).floor() as i64, ((y as f32 + v) / 2.0).floor() as i64));
                u += 2.0;
            }
            v += 2.0;
        }
    }
    // the monsters' lairs
    let mut monsters: Vec<monsters::Place> = Vec::new();
    let mut walls = monsters::Walls::default();
    for l in &land.f.lairs {
        let Some(made) = l.made() else { continue };
        let (x, y) = (l.at[0] * FT, l.at[1] * FT);
        let turn = (l.facing as f32).to_radians();
        let at = Mat4::from_translation(Vec3::new(x as f32, y as f32, gz(x, y))) * Mat4::from_rotation_z(turn);
        for (s, m) in &made.building.parts {
            walls.add(m, at, &|x, y| gz(x as f64, y as f64));
            match made.tints.iter().find(|t| t.0 == *s) {
                Some((_, c)) => {
                    let mut mm = MeshData::default();
                    append(&mut mm, m, at);
                    built.tinted.push((*s, *c, mm));
                }
                None => append(built.parts.entry(*s).or_default(), m, at),
            }
        }
        let reach = (made.radius / 2.0).ceil() as i64 + 1;
        for i in -reach..=reach {
            for j in -reach..=reach {
                if i * i + j * j <= reach * reach {
                    occupied.insert((((x / 2.0).floor()) as i64 + i, ((y / 2.0).floor()) as i64 + j));
                }
            }
        }
        // its own: the biggest in the middle, the rest at the lair's places, the last of them wandering
        let mut own: Vec<&str> = l.folk.iter().flat_map(|(n, c)| std::iter::repeat_n(n.as_str(), *c as usize)).collect();
        own.reverse();
        let n = own.len();
        for (i, name) in own.into_iter().enumerate() {
            let k = i * 7 % made.spots.len();
            let (p, yaw) = made.spots[if made.spots.len().is_multiple_of(7) { i % made.spots.len() } else { k }];
            let again = (i / made.spots.len()) as f32;
            let p = at.transform_point3(p) + Vec3::new((i as f32 * 2.4).cos(), (i as f32 * 2.4).sin(), 0.0) * again * 1.8;
            let floor = p.z - at.w_axis.z > 0.1;
            monsters.push(monsters::Place { range: if floor || i * 3 < n { 0.0 } else { made.radius * 0.35 }, floor, ..monsters::Place::new(name, p, yaw + turn) });
        }
    }
    for w in &land.f.wilds {
        let mut i = 0;
        for (name, count) in &w.folk {
            for _ in 0..*count {
                // (somewhere dry within reach)
                for go in 0..12 {
                    let (a, d) = (hash(i, go, 311) as f64 * std::f64::consts::TAU, hash(i, go, 313).sqrt() as f64 * w.radius * FT);
                    let (x, y) = (w.at[0] * FT + a.cos() * d, w.at[1] * FT + a.sin() * d);
                    let z = gz(x, y);
                    if land.water_level_near(x, y).is_none_or(|l| land.height(x, y) > l + 0.4) {
                        monsters.push(monsters::Place { range: (w.radius * FT * 0.25).min(45.0) as f32, ..monsters::Place::new(name, Vec3::new(x as f32, y as f32, z), a as f32 * 3.0) });
                        break;
                    }
                }
                i += 1;
            }
        }
    }
    // a hill city's quay: its wall along the water, a rail and lamps on it, broken where a bridge lands
    let mut lamps: Vec<Vec3> = Vec::new();
    // the market squares, kept clear of houses, trees and grass
    for m in land.towns.iter().flat_map(|t| &t.markets) {
        let (w, d) = (m.size[0] * FT, m.size[1] * FT);
        claim(&mut occupied, Vec3::new((m.at[0] * FT) as f32, (m.at[1] * FT - d / 2.0) as f32, 0.0), 0.0, w as f32, d as f32, false);
    }
    for t in land.towns.iter().filter(|t| t.crown > 0.0) {
        for (l, river) in land.rivers.iter().filter(|(_, r)| !r.lava) {
            let len = l.len();
            let level = river.level * FT;
            let bank = |s: f64| -> [f64; 2] {
                let (p, dir) = l.at(s);
                let hw = (river.width[0] + (river.width[1] - river.width[0]) * s / len) * FT / 2.0 * (0.9 + 0.2 * fbm(s / 300.0, 0.0, 61, 2) as f64);
                // the side toward the town
                let n = [-dir[1], dir[0]];
                let side = ((t.at[0] * FT - p[0]) * n[0] + (t.at[1] * FT - p[1]) * n[1]).signum();
                // (out over the water's edge: its thickness covers the bank behind it)
                [p[0] + n[0] * side * (hw - 5.0), p[1] + n[1] * side * (hw - 5.0)]
            };
            let step = 14.0;
            let mut s = 0.0;
            let mut n = 0;
            while s + step < len {
                let (p, q) = (bank(s), bank(s + step));
                s += step;
                let mid = [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0];
                if !land.quay(mid[0], mid[1]) || cov.road_dist(mid[0], mid[1]).0 - 12.0 < 7.0 {
                    continue;
                }
                let z = (level + 3.6 - Land::drop(mid[0], mid[1])) as f32;
                // (the wall faces the right hand of someone walking along it: the water)
                let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
                let right = [dy, -dx];
                let to_town = [t.at[0] * FT - mid[0], t.at[1] * FT - mid[1]];
                let (a, b) = if right[0] * to_town[0] + right[1] * to_town[1] < 0.0 { (p, q) } else { (q, p) };
                built.add(&hearth_game::grand::arcade_wall(Vec3::new(a[0] as f32, a[1] as f32, z), Vec3::new(b[0] as f32, b[1] as f32, z), 6.5), Mat4::IDENTITY);
                n += 1;
                if n % 3 == 0 {
                    // a street lamp a little way in
                    let inw = (to_town[0] * to_town[0] + to_town[1] * to_town[1]).sqrt();
                    let c = [mid[0] + to_town[0] / inw * 7.5, mid[1] + to_town[1] / inw * 7.5];
                    let at = Vec3::new(c[0] as f32, c[1] as f32, mz(c[0], c[1]));
                    built.add(&hearth_game::grand::street_lamp(), Mat4::from_translation(at));
                    lamps.push(at + Vec3::Z * hearth_game::grand::STREET_LAMP);
                }
            }
        }
    }
    // no house stands in a waterfall's pool or its stream
    for &(c, r, _) in &land.pools {
        claim(&mut occupied, Vec3::new(c[0] as f32, (c[1] - r * 1.2) as f32, 0.0), 0.0, (r * 2.4) as f32, (r * 2.4) as f32, false);
    }
    for (pts, _) in &land.streams {
        for q in pts {
            claim(&mut occupied, Vec3::new(q[0] as f32, q[1] as f32 - 5.0, 0.0), 0.0, 10.0, 10.0, false);
        }
    }
    // a docking tower for airships by each great city, near its road, and a ship at the pier where a sea lane comes in
    let mut docks: Vec<voyage::Dock> = Vec::new();
    let mut vessels = if game.is_some() || std::env::var("VESSELS").is_ok() { stock::shelf(&path).map(|d| stock::Stock::open(&d, &["vessel"])).unwrap_or_default() } else { stock::Stock::default() };
    let vessel_rooms = vessels.take_rooms();
    let mut moored: Vec<stock::Stood> = Vec::new();
    {
        let of = |kind: &str| vessels.made.iter().position(|m| m.kind == kind);
        let stand = |k: usize, at: Mat4| { let mut s = stock::Stood::new(k, at, [0.20, 0.36, 0.42], [0.16, 0.34, 0.52]); s.tints.0[..4].fill([1.0; 3]); s.tints.0[6] = [1.0; 3]; s };
        let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let great = land.towns.iter().max_by(|a, b| a.radius.total_cmp(&b.radius)).filter(|_| colossus::ports().iter().any(|p| p.region == name));
        if let (Some(t), Some(tower), Some(craft)) = (great, of("airdock"), of("airship")) {
            let (c, rad) = ([t.at[0] * FT, t.at[1] * FT], t.radius * FT);
            let half = land.f.half * FT - 120.0;
            let spot = (0..1400).find_map(|k| {
                let (a, d) = (k as f64 * 2.399, rad * if t.walls { 1.10 } else { 0.85 } + 34.0 + 0.42 * k as f64);
                let (x, y) = (c[0] + a.cos() * d, c[1] + a.sin() * d);
                if x.abs().max(y.abs()) > half { return None }
                let road = land.roads.iter().filter(|(_, r, _)| r.kind != "street").map(|(l, r, _)| l.dist(x, y).0 - r.width * FT / 2.0).fold(f64::MAX, f64::min);
                if !(14.0..46.0).contains(&road) { return None }
                let mut z = (f32::MAX, f32::MIN);
                for i in 0..17 {
                    let (b, e) = (i as f64 * 2.399, 13.0 * (i as f64 / 16.0).sqrt());
                    let (px, py) = (x + b.cos() * e, y + b.sin() * e);
                    if land.water_level_near(px, py).is_some_and(|l| land.height(px, py) < l + 1.0) { return None }
                    let q = gz(px, py);
                    z = (z.0.min(q), z.1.max(q));
                }
                if z.1 - z.0 > 2.2 || land.castles.iter().any(|q| ((q.at[0] * FT - x).powi(2) + (q.at[1] * FT - y).powi(2)).sqrt() < 170.0 * q.size.max(0.3)) { return None }
                // (its door to the road)
                let (l, _, _) = land.roads.iter().filter(|(_, r, _)| r.kind != "street").min_by(|a, b| a.0.dist(x, y).0.total_cmp(&b.0.dist(x, y).0))?;
                let q = l.at(l.dist(x, y).1).0;
                let turn = ((q[1] - y).atan2(q[0] - x)) as f32 + std::f32::consts::FRAC_PI_2;
                Some(Mat4::from_translation(Vec3::new(x as f32, y as f32, z.0 - 0.1)) * Mat4::from_rotation_z(turn))
            });
            if let Some(at) = spot {
                claim(&mut occupied, at.transform_point3(Vec3::new(0.0, -15.0, 0.0)), 0.0, 30.0, 30.0, false);
                moored.push(stand(tower, at));
                let berth = at * Mat4::from_translation(vessels.made[tower].berth.unwrap_or(Vec3::new(0.0, -30.0, 50.0)));
                moored.push(stand(craft, berth));
                if let Some(p) = of("propeller") {
                    moored.extend(vessels.made[craft].propellers.iter().enumerate().map(|(k, h)| stand(p, berth * Mat4::from_translation(*h) * Mat4::from_rotation_y(k as f32))));
                }
                let d = at.transform_point3(vessels.made[tower].doors.first().copied().unwrap_or(Vec3::new(0.0, -8.0, 0.0)));
                let way = at.transform_vector3(Vec3::Y);
                docks.push(voyage::Dock { craft: voyage::Craft::Airship, at: Vec3::new(d.x, d.y, gz(d.x as f64, d.y as f64)), yaw: way.y.atan2(way.x) });
                eprintln!("the docking tower stands at {:.0},{:.0} ft; its door at {:.1},{:.1}", at.w_axis.x / FT as f32, at.w_axis.y / FT as f32, d.x / FT as f32, d.y / FT as f32);
            }
        }
        if let Some(ship) = of("ship") {
            let sea = land.coast.as_ref().map(|c| c.1.level).or(land.islands.first().map(|c| c.1.level)).unwrap_or(0.0) * FT;
            let pier = land.f.things.iter().filter(|t| t.kind == "pier").filter_map(|t| {
                let (x, y) = (t.at[0] * FT, t.at[1] * FT);
                let turn = (t.facing as f32).to_radians();
                let deep = |q: Vec3| { let p = Mat4::from_translation(Vec3::new(x as f32, y as f32, 0.0)) * Mat4::from_rotation_z(turn); let p = p.transform_point3(q); sea - land.height(p.x as f64, p.y as f64) };
                // (which side of it has the deeper water, alongside its far end)
                let side = [-1.0f32, 1.0].into_iter().max_by(|a, b| deep(Vec3::new(a * 9.0, 60.0, 0.0)).total_cmp(&deep(Vec3::new(b * 9.0, 60.0, 0.0))))?;
                Some((deep(Vec3::new(side * 9.0, 60.0, 0.0)), x, y, turn, side))
            }).max_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((_, x, y, turn, side)) = pier.filter(|_| !voyage::calls(voyage::Craft::Ship, &name, trip.place).is_empty()) {
                let at_sea = (sea - Land::drop(x, y)) as f32;
                let pier = Mat4::from_translation(Vec3::new(x as f32, y as f32, at_sea)) * Mat4::from_rotation_z(turn);
                // (her gangway side to the pier: bow to the shore on one side, out to sea on the other)
                // (as far off as brings the foot of her gangway to the pier's middle; laden, so a little lower in the water)
                let foot = vessels.made[ship].doors.first().copied().unwrap_or(Vec3::new(11.6, -4.4, 2.0));
                let at = pier * Mat4::from_translation(Vec3::new(side * (foot.x - 0.6), 46.0, 1.25 - foot.z)) * Mat4::from_rotation_z(if side < 0.0 { 0.0 } else { std::f32::consts::PI });
                moored.push(stand(ship, at));
                let d = pier.transform_point3(pier.inverse().transform_point3(at.transform_point3(foot)).with_z(1.2));
                let way = pier.transform_vector3(Vec3::X * side);
                docks.push(voyage::Dock { craft: voyage::Craft::Ship, at: d, yaw: way.y.atan2(way.x) });
                eprintln!("the ship lies at {:.1},{:.1} ft", d.x / FT as f32, d.y / FT as f32);
            }
        }
    }
    // the house kinds: 64 townhouses, made once and placed many times
    let specs: Vec<hearth_game::town::HouseSpec> = (0..64u64).map(|k| hearth_game::town::HouseSpec::random(k * 7919 + 13)).collect();
    let stilts = land.f.houses == "stilt";
    let houses: Vec<Building> = if land.f.houses == "dwarf" {
        specs.iter().enumerate().map(|(k, sp)| hearth_game::landmarks::dwarf_house(sp.width, sp.depth, k as u64 * 31 + 17)).collect()
    } else if stilts {
        specs.iter().enumerate().map(|(k, sp)| hearth_game::landmarks::stilt_hut(sp.width, sp.depth, k as u64 * 29 + 13)).collect()
    } else if lk.steppe {
        specs.iter().enumerate().map(|(k, sp)| hearth_game::landmarks::yurt((sp.width.min(sp.depth) / 2.3).clamp(2.6, 4.6), k as u64 * 13 + 9)).collect()
    } else if lk.northern {
        specs.iter().enumerate().map(|(k, sp)| hearth_game::landmarks::longhouse(sp.width, sp.depth, k as u64 * 11 + 1)).collect()
    } else if lk.elven {
        specs.iter().enumerate().map(|(k, sp)| hearth_game::landmarks::elf_house(sp.width, sp.depth, k as u64 * 17 + 3)).collect()
    } else if lk.desert {
        specs.iter().enumerate().map(|(k, sp)| hearth_game::landmarks::desert_house(sp.width, sp.depth, k as u64 * 13 + 5)).collect()
    } else if lk.tropical {
        specs.iter().enumerate().map(|(k, sp)| hearth_game::landmarks::island_house(sp.width, sp.depth, k as u64 * 19 + 7)).collect()
    } else if lk.demon {
        specs.iter().enumerate().map(|(k, sp)| hearth_game::landmarks::demon_house(sp.width, sp.depth, k as u64 * 23 + 11)).collect()
    } else {
        specs.iter().map(hearth_game::town::house).collect()
    };
    // the ones made in Blender, for the kinds this land's set has (BUILDINGS=folder; none: every building the engine's own)
    let shelf = stock::shelf(&path);
    let set = if land.f.houses == "dwarf" { "dwarf" } else if stilts { "stilt" } else if lk.steppe { "steppe" } else if lk.northern { "northern" } else if lk.elven { "elven" } else if lk.desert { "desert" } else if lk.tropical { "tropical" } else if lk.demon { "demon" } else { "homely" };
    let mut stock = shelf.as_ref().map(|d| stock::Stock::open(d, if set == "homely" { &["homely", "great"] } else { std::slice::from_ref(&set) })).unwrap_or_default();
    // (and the rooms behind their doors; the heartland's where a land has none of a kind)
    let mut rooms = stock.take_rooms();
    let great = stock.join(palace_stock, palaces);
    built.stood.extend(great);
    let propeller = vessels.made.iter().position(|m| m.kind == "propeller").map(|k| stock::Made { name: "propeller".into(), levels: vessels.made[k].levels.iter().take(1).map(|b| Building { parts: b.parts.iter().map(|(s, m)| (*s, m.clone())).collect() }).collect(), ..Default::default() });
    let hers: Vec<stock::Made> = vessels.made.iter().filter(|m| m.kind.starts_with("boat")).map(|m| stock::Made { kind: m.kind.clone(), levels: m.levels.iter().take(1).map(|b| Building { parts: b.parts.iter().map(|(s, m)| (*s, m.clone())).collect() }).collect(), ..Default::default() }).collect();
    let moored = stock.join(vessels, moored);
    built.stood.extend(moored);
    rooms.extend(vessel_rooms);
    if let Some(d) = shelf.as_ref().filter(|_| game.is_some() && set != "homely") {
        rooms.extend(stock::Stock::open(d, &["homely"]).take_rooms());
    }
    if let Some(d) = shelf.as_ref().filter(|_| game.is_some()) {
        rooms.extend(stock::Stock::open(d, &["colossus"]).take_rooms());
    }
    // a house for each plot size, by hash: the made one it takes
    let taken: Vec<Option<(usize, Mat4)>> = specs.iter().enumerate().map(|(k, sp)| stock.fit("house", sp.width, k * 7 + 3).map(|i| (i, stock.to_plot(i, sp.width, sp.depth)))).collect();
    let mut house_count = 0;
    let mut homes: Vec<usize> = vec![0; land.towns.len()];
    let mut posts: Vec<([f64; 2], f64)> = Vec::new();
    for t in &land.towns {
        let (cx, cy) = (t.at[0] * FT, t.at[1] * FT);
        let rad = t.radius * FT;
        let village = t.kind == "village";
        // the temple on the square (or at the village's middle); a hill city has its castle there
        if t.crown <= 0.0 {
            let size = if t.kind == "capital" { 1.6 } else if village { 0.8 } else { 1.1 };
            let (x, y) = (cx + 28.0 * size, cy + 6.0);
            let rot = (hash(t.seed as i64, 1, 3) * 4.0).floor() * std::f32::consts::FRAC_PI_2;
            if let Some(made) = stock.any("temple", t.seed as usize) {
                // (its doors to the square)
                let (rot, k) = (-std::f32::consts::FRAC_PI_2, (size as f32 / 1.1).clamp(0.72, 1.4));
                let m = &stock.made[made];
                let front = Vec3::new(x as f32, y as f32, gz(x, y) - 0.3);
                claim(&mut occupied, front, rot, m.wide * k + 3.0, m.deep * k + 2.0, false);
                let (shutter, awning) = homely(t.seed + 3);
                built.stood.push(stock::Stood::new(made, Mat4::from_translation(front) * Mat4::from_rotation_z(rot) * Mat4::from_scale(Vec3::splat(k)), shutter, awning));
            } else {
                let temple = own_temple(&lk, t.seed, size as f32);
                built.add(&temple, Mat4::from_translation(Vec3::new(x as f32, y as f32, gz(x, y) - 0.4)) * Mat4::from_rotation_z(rot));
            }
            claim(&mut occupied, Vec3::new(x as f32, y as f32 - 14.0, 0.0), 0.0, 30.0 * size as f32, 52.0 * size as f32, false);
            // the square itself stays open, with a fountain in it
            if !village {
                let f = if t.kind == "capital" { 1.4 } else { 1.0 };
                built.add(&hearth_game::landmarks::fountain(f), Mat4::from_translation(Vec3::new(cx as f32, cy as f32 - 8.0, gz(cx, cy - 8.0) - 0.2)));
                fountains.push((Vec3::new(cx as f32, cy as f32 - 8.0, gz(cx, cy - 8.0) - 0.2 + 0.75 * f), 4.9 * f));
            }
            claim(&mut occupied, Vec3::new(cx as f32, cy as f32 - 26.0, 0.0), 0.0, 44.0, 52.0, false);
        }
        if t.crown > 0.0 {
            // the castle's terrace held up by great stone arcades all round its front, and stretches of them on the
            // cliffs below
            for (edge, arcs) in [(0.330, vec![(-3.3f64, 0.25f64)]), (0.465, vec![(-2.75, -2.05), (-1.0, -0.35)]), (0.575, vec![(-1.95, -1.35)]), (0.685, vec![(-2.9, -2.4), (-0.95, -0.5)])] {
                for (from, to) in arcs {
                    let n = ((to - from) * edge * rad / 21.0).round().max(1.0) as usize;
                    let at = |k: usize| {
                        let a = from + (to - from) * k as f64 / n as f64;
                        let e = t.edge(edge, a) + 0.016;
                        let (p, top, foot) = (t.spot(e, a), t.spot(e - 0.045, a), t.spot(e + 0.035, a));
                        (Vec3::new((p[0] * FT) as f32, (p[1] * FT) as f32, gz(top[0] * FT, top[1] * FT) + 0.3), gz(foot[0] * FT, foot[1] * FT))
                    };
                    for k in 0..n {
                        let ((a, za), (c, zc)) = (at(k), at(k + 1));
                        let mid = (a + c) * 0.5;
                        // (a gap where a waterfall comes over)
                        if land.notches.iter().any(|n| ((n.lip[0] - mid.x as f64).powi(2) + (n.lip[1] - mid.y as f64).powi(2)).sqrt() < n.hw + 13.0) {
                            continue;
                        }
                        // (streets climb through in a gap)
                        if cov.road_dist(mid.x as f64, mid.y as f64).0 - 12.0 < 5.0 {
                            continue;
                        }
                        let h = a.z.min(c.z) - za.min(zc) + 2.0;
                        if h > 5.0 {
                            built.add(&hearth_game::grand::arcade_wall(a, c, h), Mat4::IDENTITY);
                        }
                    }
                }
            }
            // churches and guild halls standing over the roofs, each on its own terrace
            for (i, (rho, a, size)) in [(0.41, -2.35f64, 0.95), (0.52, -0.75, 1.0), (0.52, -2.9, 0.85), (0.63, -1.95, 1.1), (0.63, -0.2, 0.9), (0.74, -1.12, 1.0), (0.74, -2.65, 1.15), (0.86, -0.55, 1.2), (0.86, -2.15, 1.0), (0.63, 0.9, 0.9), (0.74, 2.1, 1.0)].iter().enumerate() {
                let p = t.spot(t.edge(*rho, *a) - 0.018, *a);
                let (x, y) = (p[0] * FT, p[1] * FT);
                let rot = (*a + std::f64::consts::FRAC_PI_2) as f32;
                let k = *size as f32;
                // (its long side along the terrace)
                let rot = rot + std::f32::consts::FRAC_PI_2;
                let stands = Mat4::from_translation(Vec3::new(x as f32, y as f32, gz(x, y) - 0.8)) * Mat4::from_rotation_z(rot);
                // (a great city's cathedral, guildhall and library, at nearly their full size)
                let great = match i { 3 => Some(("great-cathedral", 0.82)), 5 => Some(("great-library", 0.92)), 6 => Some(("great-guildhall", 0.95)), _ => None }.filter(|_| t.kind == "capital" && t.radius > 1300.0);
                if let Some((made, k)) = great.and_then(|(kind, k)| stock.any(kind, 0).map(|m| (m, k))) {
                    let (shutter, awning) = homely(t.seed + 40 + i as u64);
                    let (wide, deep) = (stock.made[made].wide * k, stock.made[made].deep * k);
                    // (its middle on the spot, along the terrace)
                    let mut st = stock::Stood::new(made, stands * Mat4::from_translation(Vec3::new(0.0, -deep / 2.0, 0.0)) * Mat4::from_scale(Vec3::splat(k)), shutter, awning);
                    st.tints.0[0] = [1.0; 3];
                    let front = st.at.w_axis.truncate();
                    built.stood.push(st);
                    claim(&mut occupied, front, rot, wide + 2.0, deep + 2.0, false);
                    continue;
                }
                if let Some(made) = stock.any(if i % 3 == 2 { "hall" } else { "temple" }, i).or_else(|| stock.any("temple", i)) {
                    let (shutter, awning) = homely(t.seed + 40 + i as u64);
                    built.stood.push(stock::Stood::new(made, stands * Mat4::from_scale(Vec3::splat(k * 15.0 / stock.made[made].wide)), shutter, awning));
                } else {
                    built.add(&own_temple(&lk, t.seed + 40 + i as u64, k * if lk.steppe { 0.8 } else { 1.0 }), stands);
                }
                claim(&mut occupied, Vec3::new(x as f32, y as f32, 0.0), rot, 14.0 * k, 32.0 * k, false);
            }
        }
        if t.crown > 0.0 {
            let top = [t.at[0] + t.lean[0], t.at[1] + t.lean[1]];
            if !land.castles.iter().any(|c| ((c.at[0] - top[0]).powi(2) + (c.at[1] - top[1]).powi(2)).sqrt() < t.radius * 0.3) {
                let (x, y) = (top[0] * FT, top[1] * FT);
                built.add(&own_temple(&lk, t.seed + 90, 2.4), Mat4::from_translation(Vec3::new(x as f32, y as f32, gz(x, y) - 0.6)));
                claim(&mut occupied, Vec3::new(x as f32, y as f32 - 40.0, 0.0), 0.0, 60.0, 90.0, false);
            }
        }
        if let Some([a0, a1]) = t.harbor {
            use hearth_game::grand::harbor as hb;
            let sea = land.coast.as_ref().map(|c| c.1.level).unwrap_or(0.0) * FT;
            let v = |p: [f64; 2], up: f64| Vec3::new(p[0] as f32, p[1] as f32, (sea + up - Land::drop(p[0], p[1])) as f32);
            let turn = |a: f64| (a as f32).to_radians();
            // the quay's wall round the basin, lamps along it, cranes, cargo waiting
            let n = ((a1 - a0).to_radians() * QUAY * t.radius * FT / 16.0).round().max(4.0) as usize;
            let at = |k: f64| a0 + (a1 - a0) * k / n as f64;
            for k in 0..n {
                built.add(&hearth_game::grand::arcade_wall(v(t.harbor_at(QUAY, at(k as f64)), 3.45), v(t.harbor_at(QUAY, at(k as f64 + 1.0)), 3.45), 8.5), Mat4::IDENTITY);
                let a = at(k as f64 + 0.5);
                if k % 3 == 1 {
                    let p = v(t.harbor_at(QUAY - 7.0 / (t.radius * FT), a), 3.4);
                    built.add(&hearth_game::grand::street_lamp(), Mat4::from_translation(p));
                    lamps.push(p + Vec3::Z * hearth_game::grand::STREET_LAMP);
                }
                if k % 7 == 3 {
                    // (its jib out over the water: a crane's -Y is outward)
                    let p = v(t.harbor_at(QUAY - 9.0 / (t.radius * FT), a), 3.4);
                    built.add(&hb::crane(t.seed + k as u64), Mat4::from_translation(p) * Mat4::from_rotation_z(turn(a) + std::f32::consts::FRAC_PI_2));
                }
            }
            // the sea walls: out from both ends, then round toward each other, a way in between
            let gap = 11.0;
            let mid = (a0 + a1) / 2.0 + (a1 - a0) * 0.12;
            for (from, to) in [(a0, mid - gap), (a1, mid + gap)] {
                let mut line = Vec::new();
                for k in 0..=12 {
                    line.push(t.harbor_at(QUAY + (MOLE - QUAY) * k as f64 / 12.0, from));
                }
                let m = ((to - from).abs() / 2.5).ceil() as usize;
                for k in 1..=m {
                    line.push(t.harbor_at(MOLE, from + (to - from) * k as f64 / m as f64));
                }
                for w in line.windows(2) {
                    // (the parapet on the seaward side)
                    let (p, q) = (w[0], w[1]);
                    let out = |a: [f64; 2], b: [f64; 2]| { let (mx, my) = ((a[0] + b[0]) / 2.0 - t.harbor_at(1.42, mid)[0], (a[1] + b[1]) / 2.0 - t.harbor_at(1.42, mid)[1]); let (dx, dy) = (b[0] - a[0], b[1] - a[1]); dy * mx - dx * my > 0.0 };
                    let (p, q) = if out(p, q) { (p, q) } else { (q, p) };
                    built.add(&hb::sea_wall(v(p, 3.9), v(q, 3.9), 8.5, 13.0, true), Mat4::IDENTITY);
                }
                let head = line[line.len() - 1];
                if from == a0 {
                    built.add(&hb::great_light(t.seed), Mat4::from_translation(v(head, 3.9)));
                    lamps.push(v(head, 3.9) + Vec3::Z * hb::GREAT_LIGHT);
                } else {
                    let tower = hearth_game::grand::palaces::in_the_way_of(hearth_game::grand::palaces::Way::Light, || hearth_game::grand::city_tower(t.seed + 5));
                    built.add(&tower, Mat4::from_translation(v(head, 1.5)));
                    lamps.push(v(head, 24.0));
                }
            }
            // jetties, a tall ship moored at each side of every one
            let jet = 5;
            for k in 0..jet {
                let a = a0 + (a1 - a0) * (k as f64 + 0.5) / jet as f64;
                let long = 96.0;
                let out = long / (t.radius * FT);
                let (p, q) = (t.harbor_at(QUAY - 0.002, a), t.harbor_at(QUAY + out, a));
                built.add(&hb::sea_wall(v(p, 3.3), v(q, 3.3), 6.5, 11.0, false), Mat4::IDENTITY);
                for (j, side) in [-1.0f64, 1.0].into_iter().enumerate() {
                    let seed = t.seed + (k * 2 + j) as u64;
                    let ship = 40.0 + (seed % 5) as f64 * 5.0;
                    let r = (a).to_radians();
                    let mid = t.harbor_at(QUAY + out * 0.56, a);
                    let off = 3.8 + ship * 0.125;
                    let c = [mid[0] - r.sin() * off * side, mid[1] + r.cos() * off * side];
                    let way = turn(a) + if (seed / 2) % 2 == 0 { 0.0 } else { std::f32::consts::PI };
                    built.add_tinted(&hb::tall_ship(seed, ship as f32, false), Mat4::from_translation(v(c, 0.0)) * Mat4::from_rotation_z(way), [0.55, 0.16, 0.14], [0.93, 0.90, 0.82]);
                }
            }
            // ships under sail, coming in and going out
            for (k, (rho, a, way)) in [(2.35, mid, 100.0f64), (2.9, mid - 16.0, -75.0), (3.5, mid + 14.0, 60.0), (2.7, mid + 30.0, 170.0), (4.4, mid - 6.0, 95.0)].into_iter().enumerate() {
                let sail = [[0.95, 0.92, 0.84], [0.80, 0.22, 0.18], [0.95, 0.92, 0.84], [0.22, 0.40, 0.62], [0.90, 0.72, 0.30]][(k + t.seed as usize) % 5];
                built.add_tinted(&hb::tall_ship(t.seed + 40 + k as u64, 48.0 + k as f32 * 3.0, true), Mat4::from_translation(v(t.harbor_at(rho, a), 0.0)) * Mat4::from_rotation_z(turn(a + way)), [0.55, 0.16, 0.14], sail);
            }
            // merchants' houses under the wall, their fronts to the water
            let mut s = a0 + 1.0;
            let mut k = 0u64;
            while s < a1 - 1.0 {
                k += 1;
                let i = (hash(k as i64, t.seed as i64, 31) * 63.0) as usize;
                let wd = specs[i].width as f64 + 1.0;
                let deg = (wd / (1.045 * t.radius * FT)).to_degrees();
                let a = s + deg / 2.0;
                let p = t.harbor_at(1.048, a);
                let rot = turn(a) + std::f32::consts::FRAC_PI_2;
                s += deg;
                if land.roads.iter().any(|(l, r, _)| r.name != "the Quay" && l.dist(p[0], p[1]).0 < r.width * FT / 2.0 + 9.0) || !claim(&mut occupied, Vec3::new(p[0] as f32, p[1] as f32, 0.0), rot, wd as f32, specs[i].depth + 0.5, true) {
                    continue;
                }
                let tr = Mat4::from_translation(v(p, 3.25)) * Mat4::from_rotation_z(rot);
                match taken[i] {
                    Some((made, fit)) => built.stood.push(stock::Stood::new(made, tr * fit, specs[i].shutter_tint, specs[i].awning_tint)),
                    None => built.add_tinted(&houses[i], tr, specs[i].shutter_tint, specs[i].awning_tint),
                }
            }
        }
        // houses along every road and street inside the town, both sides, fronts to the road
        for (l, road, _) in &land.roads {
            let hw = road.width * FT / 2.0;
            let len = l.len();
            for side in [-1.0f64, 1.0] {
                let mut s = 4.0;
                while s < len {
                    let (p, dir) = l.at(s);
                    let d = ((p[0] - cx).powi(2) + (p[1] - cy).powi(2)).sqrt();
                    if d > rad * if village { 1.0 } else { 0.97 } {
                        s += 8.0;
                        continue;
                    }
                    let k = (hash((s * 3.0) as i64, (side * 5.0) as i64 + t.seed as i64, 7) * 63.0) as usize;
                    let spec = &specs[k];
                    let gap = if village { 8.0 + hash(s as i64, 3, t.seed) as f64 * 14.0 } else if d < rad * 0.55 { 0.15 } else { 1.2 + hash(s as i64, 5, t.seed) as f64 * 3.0 };
                    // houses whose eaves stand out past their walls keep that much apart (terraced houses touch)
                    let eave = if lk.northern { 0.55 } else if lk.tropical || stilts { 0.9 } else if lk.demon { 0.55 } else { 0.0 };
                    let gap = gap + 2.0 * eave as f64;
                    let n = [-dir[1] * side, dir[0] * side];
                    let set = hw + 1.0 + if village { 3.0 } else { 0.0 };
                    let (x, y) = (p[0] + n[0] * set, p[1] + n[1] * set);
                    let rot = (n[1].atan2(n[0]) - std::f64::consts::FRAC_PI_2) as f32;
                    let wd = spec.width + 0.4 + 2.0 * eave;
                    // stay off other roads and the water, and out of each other's way
                    let back = (x + n[0] * spec.depth as f64 * 0.8, y + n[1] * spec.depth as f64 * 0.8);
                    // in a marsh, huts on stilts stand out over the shallows; other houses keep to dry ground
                    let wet_at = |x: f64, y: f64| match land.marsh_level(x, y) { Some(l) => land.height(x, y) < l + if stilts { -1.8 } else { 0.3 }, None => land.water_level_near(x, y).is_some() };
                    let wet = wet_at(back.0, back.1) || wet_at(x, y);
                    let on_other = { let (dd, kk) = cov.road_dist(back.0, back.1); dd - 12.0 < 1.5 && land.roads[kk.min(land.roads.len() - 1)].0.p != l.p };
                    // now and then an inn, a shop, a smithy or a hall instead of a house, on a plot of its own size
                    let roll = hash((s * 7.0) as i64, (side * 5.0) as i64 + t.seed as i64, 1481);
                    if roll < if village { 0.16 } else { 0.07 } && !wet && !on_other {
                        let which = hash((s * 7.0) as i64, side as i64, 1483);
                        let kind = if which < 0.24 { "inn" } else if which < 0.62 { "shop" } else if which < 0.84 { "smithy" } else { "hall" };
                        if let Some(made) = stock.any(kind, (which * 991.0) as usize) {
                            let (w, dp) = (stock.made[made].wide as f64, stock.made[made].deep as f64);
                            // (its middle, further along by half of what it's wider)
                            let (q, dir) = l.at(s + (w - spec.width as f64) / 2.0);
                            let n = [-dir[1] * side, dir[0] * side];
                            let (x, y) = (q[0] + n[0] * (set + 0.6), q[1] + n[1] * (set + 0.6));
                            let rot = (n[1].atan2(n[0]) - std::f64::consts::FRAC_PI_2) as f32;
                            let zs: Vec<f32> = [(0.0, 0.0), (-0.5, 0.0), (0.5, 0.0), (-0.5, 1.0), (0.5, 1.0)].iter().map(|(a, b): &(f64, f64)| gz(x + n[1] * a * w + n[0] * b * dp, y - n[0] * a * w + n[1] * b * dp)).collect();
                            let (low, high) = zs.iter().fold((f32::MAX, f32::MIN), |(a, b), z| (a.min(*z), b.max(*z)));
                            let back = cov.road_dist(x + n[0] * dp * 0.8, y + n[1] * dp * 0.8);
                            if s + w < len && high - low < 1.6 && back.0 - 12.0 > 1.5 && claim(&mut occupied, Vec3::new(x as f32, y as f32, 0.0), rot, w as f32 + 1.0, dp as f32 + 0.8, true) {
                                let (shutter, awning) = homely(t.seed + (s * 3.0) as u64);
                                built.stood.push(stock::Stood::new(made, Mat4::from_translation(Vec3::new(x as f32, y as f32, low - 0.1)) * Mat4::from_rotation_z(rot), shutter, awning));
                                s += w + gap;
                                continue;
                            }
                        }
                    }
                    let rows = if t.walls && d < rad * 0.9 { 2 } else { 1 };
                    for row in 0..rows {
                    let back_set = row as f64 * (spec.depth as f64 + 2.5);
                    let (x, y) = (x + n[0] * back_set, y + n[1] * back_set);
                    let front = Vec3::new(x as f32, y as f32, 0.0);
                    let back = (x + n[0] * spec.depth as f64 * 0.8, y + n[1] * spec.depth as f64 * 0.8);
                    let on_other = on_other || { let (dd, kk) = cov.road_dist(back.0, back.1); dd - 12.0 < 1.5 && land.roads[kk.min(land.roads.len() - 1)].0.p != l.p };
                    if !wet && !on_other && claim(&mut occupied, front, rot, wd, spec.depth + 0.5, true) {
                        let z = [(0.0f64, 0.0f64), (-0.5, 0.0), (0.5, 0.0), (0.0, 1.0)].iter().map(|(a, b)| {
                            let (u, v) = (*a * spec.width as f64, *b * spec.depth as f64);
                            let (ca, sa) = ((rot as f64).cos(), (rot as f64).sin());
                            gz(x + u * ca - v * sa, y + u * sa + v * ca)
                        });
                        let (z, high) = z.fold((f32::MAX, f32::MIN), |(a, b), z| (a.min(z), b.max(z)));
                        // (never half in a cliff)
                        if high - z > if t.crown > 0.0 { 3.2 } else { 50.0 } {
                            s += 4.0;
                            continue;
                        }
                        let tr = Mat4::from_translation(Vec3::new(x as f32, y as f32, z - 0.2)) * Mat4::from_rotation_z(rot);
                        let cottage = if village && hash(s as i64, 9, t.seed) < 0.6 { stock.any("cottage", (hash(s as i64, 11, t.seed) * 997.0) as usize) } else { None };
                        if let Some(made) = cottage {
                            let (shutter, awning) = homely(k as u64 * 31 + t.seed + (s / 40.0) as u64);
                            built.stood.push(stock::Stood::new(made, tr * Mat4::from_translation(Vec3::new(0.0, 0.5, 0.0)), shutter, awning));
                        } else if let Some((made, fit)) = taken[k] {
                            built.stood.push(stock::Stood::new(made, tr * fit, spec.shutter_tint, spec.awning_tint));
                        } else if village && (lk.northern || lk.steppe) {
                            built.add_tinted(&houses[k], tr, spec.shutter_tint, spec.awning_tint);
                        } else if village && (lk.tropical || stilts) {
                            built.add(&hearth_game::landmarks::stilt_hut(spec.width, spec.depth, k as u64 * 7 + t.seed), tr);
                        } else if village && !lk.desert && !lk.elven && hash(s as i64, 9, t.seed) < 0.5 {
                            let of = k as u64 * 31 + t.seed + (s / 40.0) as u64;
                            let (shutter, awning) = homely(of);
                            built.add_tinted(&hearth_game::landmarks::cottage(of), tr * Mat4::from_translation(Vec3::new(0.0, 4.0, 0.0)), shutter, awning);
                        } else {
                            built.add_tinted(&houses[k], tr, spec.shutter_tint, spec.awning_tint);
                        }
                        house_count += 1;
                        homes[land.towns.iter().position(|q| std::ptr::eq(q, t)).unwrap_or(0)] += 1;
                    }
                    }
                    s += spec.width as f64 + gap;
                }
            }
        }
        // the wall: a ring of runs between towers, broken where roads come through for the gates
        if t.walls {
            let n = ((std::f64::consts::TAU * rad) / 70.0).round().max(8.0) as usize;
            let ring: Vec<[f64; 2]> = (0..n).map(|i| {
                let a = i as f64 / n as f64 * std::f64::consts::TAU;
                let wob = 1.0 + (fbm(a * 2.0, 1.0, t.seed + 5, 2) as f64 - 0.5) * 0.08;
                [cx + a.cos() * rad * wob, cy + a.sin() * rad * wob]
            }).collect();
            // where the roads (not streets) cross the ring
            let mut gates: Vec<([f64; 2], f64)> = Vec::new();
            for (l, road, _) in &land.roads {
                if road.kind == "street" {
                    continue;
                }
                let len = l.len();
                let mut s = 0.0;
                let mut was_in = None;
                while s <= len {
                    let (p, dir) = l.at(s);
                    let inside = ((p[0] - cx).powi(2) + (p[1] - cy).powi(2)).sqrt() < rad;
                    if let Some(w) = was_in {
                        if w != inside {
                            gates.push((p, dir[1].atan2(dir[0])));
                        }
                    }
                    was_in = Some(inside);
                    s += 2.0;
                }
            }
            let near_gate = |p: [f64; 2]| gates.iter().any(|(g, _)| ((p[0] - g[0]).powi(2) + (p[1] - g[1]).powi(2)).sqrt() < 46.0);
            for i in 0..n {
                let (a, b) = (ring[i], ring[(i + 1) % n]);
                let mid = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
                let (za, zb) = (gz(a[0], a[1]), gz(b[0], b[1]));
                if !near_gate(mid) && !near_gate(a) && !near_gate(b) {
                    let pa = Vec3::new(a[0] as f32, a[1] as f32, 0.0);
                    let pb = Vec3::new(b[0] as f32, b[1] as f32, 0.0);
                    let run = if t.crown > 0.0 && !t.order.is_empty() { hearth_game::grand::city_wall(Vec3::ZERO, pb - pa, 12.5, i % 2 == 0) } else if lk.northern { hearth_game::landmarks::palisade_run(Vec3::ZERO, pb - pa, 6.5) } else if t.crown > 0.0 { hearth_game::grand::city_wall(Vec3::ZERO, pb - pa, 12.5, i % 2 == 0) } else { hearth_game::landmarks::wall_run(Vec3::ZERO, pb - pa, 11.0, -1.0) };
                    built.add(&run, Mat4::from_translation(pa + Vec3::Z * (za.min(zb))));
                }
                if !near_gate(a) {
                    let tower = if t.crown > 0.0 && !t.order.is_empty() {
                        hearth_game::grand::palaces::wall_tower(t.order(), t.seed + i as u64)
                    } else if lk.steppe {
                        let mut b = hearth_game::town::Builder::new();
                        let mut sd = (t.seed + i as u64) | 1;
                        hearth_game::landmarks::desert_tower(&mut b, Vec3::ZERO, 3.2, 12.0, &mut sd);
                        b.finish()
                    } else if lk.tropical {
                        let mut b = hearth_game::town::Builder::new();
                        let mut sd = (t.seed + i as u64) | 1;
                        hearth_game::landmarks::desert_tower(&mut b, Vec3::ZERO, 3.4, 13.0, &mut sd);
                        b.finish()
                    } else if lk.demon {
                        hearth_game::landmarks::demon_wall_tower(t.seed + i as u64, 11.0)
                    } else if lk.northern {
                        hearth_game::landmarks::timber_tower(t.seed + i as u64, 11.0)
                    } else if lk.desert {
                        let mut b = hearth_game::town::Builder::new();
                        let mut sd = (t.seed + i as u64) | 1;
                        hearth_game::landmarks::desert_tower(&mut b, Vec3::ZERO, 3.4, 15.0, &mut sd);
                        b.finish()
                    } else if t.crown > 0.0 {
                        hearth_game::grand::city_tower(t.seed + i as u64)
                    } else {
                        hearth_game::landmarks::wall_tower(t.seed + i as u64, 11.0)
                    };
                    built.add(&tower, Mat4::from_translation(Vec3::new(a[0] as f32, a[1] as f32, za)));
                }
            }
            posts.extend(gates.iter().map(|(g, a)| (*g, *a)));
            for (g, ang) in &gates {
                let z = gz(g[0], g[1]);
                // the gate's front faces out of town (its -Y), the road through it along Y
                let out = [g[0] - cx, g[1] - cy];
                let along = (*ang).sin() * out[1] + (*ang).cos() * out[0];
                let a = if along > 0.0 { *ang } else { *ang + std::f64::consts::PI };
                let rot = (a - std::f64::consts::FRAC_PI_2) as f32 + std::f32::consts::PI;
                let gate = if t.crown > 0.0 && !t.order.is_empty() { hearth_game::grand::palaces::gate(t.order(), t.seed + 77) } else if lk.demon { hearth_game::landmarks::demon_gate(t.seed + 77) } else if lk.steppe { hearth_game::landmarks::desert_gate(t.seed + 77) } else if lk.northern { hearth_game::landmarks::palisade_gate(t.seed + 77) } else if lk.desert || lk.tropical { hearth_game::landmarks::desert_gate(t.seed + 77) } else if t.crown > 0.0 { hearth_game::grand::great_gate(t.seed + 77) } else { hearth_game::town::city_gate(t.seed + 77) };
                built.add(&gate, Mat4::from_translation(Vec3::new(g[0] as f32, g[1] as f32, z - 0.4)) * Mat4::from_rotation_z(rot) * Mat4::from_translation(Vec3::new(0.0, -4.5, 0.0)));
            }
        }
    }
    // windmills, farms and temples standing alone
    for th in &land.f.things {
        let (x, y) = (th.at[0] * FT, th.at[1] * FT);
        let tr = Mat4::from_translation(Vec3::new(x as f32, y as f32, mz(x, y) - 0.3)) * Mat4::from_rotation_z((th.facing as f32).to_radians());
        if matches!(th.kind.as_str(), "boat" | "wreck" | "pier" | "lighthouse" | "iceberg") {
            let sea = land.coast.as_ref().map(|c| c.1.level).or(land.islands.first().map(|c| c.1.level)).unwrap_or(0.0) * FT;
            let at_sea = (sea - Land::drop(x, y)) as f32;
            let rot = Mat4::from_rotation_z((th.facing as f32).to_radians());
            match th.kind.as_str() {
                "boat" => built.add_tinted(&hearth_game::landmarks::boat(th.seed, 9.0 + (th.seed % 5) as f32 * 2.0), Mat4::from_translation(Vec3::new(x as f32, y as f32, at_sea - 0.15)) * rot, [1.0, 1.0, 1.0], if th.seed % 3 == 0 { [0.95, 0.93, 0.88] } else if th.seed % 3 == 1 { [0.85, 0.35, 0.28] } else { [0.30, 0.62, 0.70] }),
                "pier" => built.add(&hearth_game::landmarks::pier(70.0, 3.2), Mat4::from_translation(Vec3::new(x as f32, y as f32, at_sea + 1.2)) * rot),
                // a wreck: a boat heeled over and settled by the stern, its mast snapped
                "wreck" => built.add(&hearth_game::landmarks::wreck(th.seed, 26.0 + (th.seed % 4) as f32 * 4.0), Mat4::from_translation(Vec3::new(x as f32, y as f32, at_sea)) * rot),
                "iceberg" => {
                    let size = 14.0 + (th.seed % 7) as f32 * 4.0;
                    let ice = Building { parts: vec![(Surface::Plaster, hearth_game::landmarks::iceberg(th.seed, size))] };
                    built.add(&ice, Mat4::from_translation(Vec3::new(x as f32, y as f32, at_sea)) * rot);
                }
                "lighthouse" if stock.any("great-lighthouse", 0).is_some() => {
                    let made = stock.any("great-lighthouse", 0).unwrap_or(0);
                    built.stood.push(stock::Stood::new(made, Mat4::from_translation(Vec3::new(x as f32, y as f32, mz(x, y) - 0.3)) * rot * Mat4::from_scale(Vec3::splat(1.15)), [0.62, 0.20, 0.18], [0.62, 0.20, 0.18]));
                    claim(&mut occupied, Vec3::new(x as f32, y as f32 - 30.0, 0.0), 0.0, 60.0, 60.0, false);
                }
                _ => {
                    built.add_tinted(&hearth_game::landmarks::lighthouse(th.seed), Mat4::from_translation(Vec3::new(x as f32, y as f32, mz(x, y) - 0.3)) * rot, [1.0, 1.0, 1.0], [0.82, 0.18, 0.16]);
                    claim(&mut occupied, Vec3::new(x as f32, y as f32 - 30.0, 0.0), 0.0, 60.0, 60.0, false);
                }
            }
            continue;
        }
        // (one of the Blender ones, where this land has its kind)
        let kind = match th.kind.as_str() { "inn" => "inn", "watchtower" if !lk.steppe => "tower", "smithy" => "smithy", "shop" => "shop", "toll" => "gate", "temple" => "temple", "windmill" => "great-windmill", _ => "" };
        if let Some(made) = stock.any(kind, th.seed as usize) {
            let (shutter, awning) = homely(th.seed + 7);
            let back = if kind == "tower" { 6.0 - stock.made[made].deep / 2.0 } else if kind == "gate" { -stock.made[made].deep / 2.0 } else { 0.0 };
            let wide = if kind == "gate" { ((if th.wide > 0.0 { th.wide } else { 24.0 } * FT) as f32 / 7.6).clamp(0.95, 1.7) } else { 1.0 };
            built.stood.push(stock::Stood::new(made, tr * Mat4::from_translation(Vec3::new(0.0, back, 0.0)) * Mat4::from_scale(Vec3::new(wide, 1.0, 1.0)), shutter, awning));
        }
        let b = match th.kind.as_str() {
            _ if stock.any(kind, 0).is_some() => Building { parts: Vec::new() },
            "windmill" => hearth_game::landmarks::windmill(th.seed + 3),
            // (by the great roads: each land in its own way)
            "camp" => hearth_game::wayside::camp(th.seed + 3, 12.0 + (th.seed % 5) as f32, lk.steppe),
            "pavilion" if lk.steppe => hearth_game::landmarks::yurt(2.6, th.seed + 3),
            "pavilion" => hearth_game::wayside::pavilion(th.seed + 3),
            "wayside" if lk.steppe => hearth_game::landmarks::standing_stones(th.seed + 5, 3.4),
            "wayside" => hearth_game::wayside::shrine(th.seed + 3),
            "signpost" => hearth_game::wayside::signpost(th.seed + 3),
            "landing" => hearth_game::wayside::landing(th.seed + 3),
            "toll" if lk.desert => hearth_game::landmarks::desert_gate(th.seed + 3),
            "toll" if lk.demon => hearth_game::landmarks::demon_gate(th.seed + 3),
            "toll" if lk.northern => hearth_game::landmarks::palisade_gate(th.seed + 3),
            "toll" => hearth_game::wayside::toll_gate(th.seed + 3, (if th.wide > 0.0 { th.wide } else { 24.0 } * FT) as f32),
            "watchtower" if lk.northern => hearth_game::landmarks::timber_tower(th.seed + 3, 15.0),
            "watchtower" if lk.demon => hearth_game::landmarks::demon_wall_tower(th.seed + 3, 17.0),
            "watchtower" if lk.desert || lk.steppe || lk.tropical || lk.elven => {
                let mut b = hearth_game::town::Builder::new();
                let c = Vec3::new(0.0, 6.0, 0.0);
                if lk.elven { hearth_game::landmarks::elf_tower(&mut b, c, 2.8, 20.0) } else { hearth_game::landmarks::desert_tower(&mut b, c, 3.4, 16.0, &mut (th.seed | 1)) }
                b.finish()
            }
            "inn" if lk.desert => hearth_game::landmarks::desert_house(15.0, 13.0, th.seed + 7),
            "inn" if lk.northern => hearth_game::landmarks::longhouse(16.0, 9.0, th.seed + 7),
            "inn" if lk.steppe => hearth_game::landmarks::yurt(6.0, th.seed + 7),
            "inn" if lk.elven => hearth_game::landmarks::elf_house(14.0, 13.0, th.seed + 7),
            "inn" if lk.tropical => hearth_game::landmarks::island_house(14.0, 10.0, th.seed + 7),
            "inn" if lk.demon => hearth_game::landmarks::demon_house(13.0, 11.0, th.seed + 7),
            "inn" => hearth_game::wayside::inn(th.seed + 7),
            "spire" => hearth_game::landmarks::sun_spire(th.seed + 3),
            "ruins" => hearth_game::landmarks::sand_ruins(th.seed + 3, 1.0),
            "dark_spire" => hearth_game::landmarks::dark_spire(th.seed + 3),
            "hold_gate" => hearth_game::landmarks::dwarf_gate(th.seed + 3, 1.6),
            "mine" if th.leads().is_some() => hearth_game::wayside::labyrinth_gate(th.seed + 3, th.leads().unwrap_or_default()),
            "mine" => hearth_game::landmarks::mine_mouth(th.seed + 3),
            "temple" if lk.steppe => hearth_game::landmarks::standing_stones(th.seed + 5, 12.0),
            "temple" if lk.northern => hearth_game::landmarks::stave_hall(th.seed + 5, 1.0),
            "temple" if lk.elven => hearth_game::landmarks::elf_temple(th.seed + 5, 1.3),
            "temple" if lk.desert => hearth_game::landmarks::domed_temple(th.seed + 5, 0.8),
            "temple" if lk.tropical => hearth_game::landmarks::island_temple(th.seed + 5, 1.0),
            "temple" if lk.demon => hearth_game::landmarks::demon_temple(th.seed + 5, 1.0),
            "temple" => hearth_game::landmarks::temple(th.seed + 5, 1.0),
            _ if lk.desert => hearth_game::landmarks::desert_house(10.0, 11.0, th.seed + 7),
            _ if lk.northern => hearth_game::landmarks::longhouse(10.0, 8.0, th.seed + 7),
            _ if lk.steppe => hearth_game::landmarks::yurt(4.2, th.seed + 7),
            _ if lk.elven => hearth_game::landmarks::elf_house(10.0, 11.0, th.seed + 7),
            "watchtower" => hearth_game::wayside::watchtower(th.seed + 3),
            _ if lk.demon => hearth_game::landmarks::demon_house(8.5, 8.0, th.seed + 7),
            _ if lk.tropical => hearth_game::landmarks::island_house(9.0, 7.5, th.seed + 7),
            _ => hearth_game::landmarks::cottage(th.seed + 7),
        };
        let (shutter, awning) = homely(th.seed + 7);
        built.add_tinted(&b, tr, shutter, if matches!(th.kind.as_str(), "camp" | "pavilion" | "toll" | "wayside" | "watchtower" | "landing") { [0.62, 0.16, 0.16] } else { awning });
        let room = match th.kind.as_str() { "spire" => 150.0, "ruins" => 90.0, "dark_spire" => 60.0, "hold_gate" => 180.0, "mine" if th.leads().is_some() => 46.0, "mine" => 30.0, "camp" => 32.0, "inn" => 30.0, "watchtower" => 58.0, "toll" => 14.0, "pavilion" | "wayside" => 9.0, "signpost" => 2.0, _ => 24.0 };
        if th.leads().is_some() || matches!(th.kind.as_str(), "camp" | "inn" | "watchtower" | "toll" | "pavilion" | "wayside" | "signpost" | "landing") {
            // (its own ground, turned as it's turned)
            let turn = (th.facing as f32).to_radians();
            let back = if matches!(th.kind.as_str(), "toll" | "signpost") { room / 2.0 } else if th.kind == "watchtower" { 36.0 } else if th.kind == "mine" { 20.0 } else { 3.0 };
            claim(&mut occupied, Vec3::new(x as f32 + turn.sin() * back, y as f32 - turn.cos() * back, 0.0), turn, room, room, false);
        } else {
            claim(&mut occupied, Vec3::new(x as f32, y as f32 - if room > 30.0 { 0.0 } else { 10.0 }, 0.0), 0.0, room, room, false);
        }
        if th.kind == "farm" {
            // a barn beside the house
            let mut s = th.seed | 1;
            let _ = &mut s;
            if lk.steppe {
                built.add(&hearth_game::landmarks::yurt(3.4, th.seed + 101), tr * Mat4::from_translation(Vec3::new(14.0, 2.0, 0.0)));
            } else if lk.northern {
                built.add(&hearth_game::landmarks::longhouse(9.0, 7.0, th.seed + 101), tr * Mat4::from_translation(Vec3::new(18.0, 4.0, 0.0)));
            } else if lk.elven {
                built.add(&hearth_game::landmarks::elf_house(9.0, 9.0, th.seed + 101), tr * Mat4::from_translation(Vec3::new(16.0, 0.0, 0.0)));
            } else if lk.demon {
                built.add(&hearth_game::landmarks::demon_house(11.0, 8.0, th.seed + 101), tr * Mat4::from_translation(Vec3::new(16.0, 0.0, 0.0)));
            } else if lk.tropical {
                built.add(&hearth_game::landmarks::island_house(10.0, 8.0, th.seed + 101), tr * Mat4::from_translation(Vec3::new(16.0, 0.0, 0.0)));
            } else if lk.desert {
                built.add(&hearth_game::landmarks::desert_house(12.0, 9.0, th.seed + 101), tr * Mat4::from_translation(Vec3::new(16.0, 0.0, 0.0)));
            } else {
                built.add(&hearth_game::landmarks::cottage(th.seed + 101), tr * Mat4::from_translation(Vec3::new(16.0, 6.0, 0.0)) * Mat4::from_scale(Vec3::new(1.4, 1.5, 1.3)));
            }
            claim(&mut occupied, Vec3::new(x as f32 + 16.0, y as f32 - 4.0, 0.0), 0.0, 24.0, 24.0, false);
        }
    }
    // the floating stones: a shrine on some, their rock and grass drawn further on
    let mut float_rock = MeshData::default();
    let mut float_top = MeshData::default();
    for fl in &land.f.floating {
        let (x, y) = (fl.at[0] * FT, fl.at[1] * FT);
        let at = Mat4::from_translation(Vec3::new(x as f32, y as f32, gz(x, y) + (fl.height * FT) as f32)) * Mat4::from_rotation_z(fl.seed as f32 * 1.3);
        let (rock, top) = hearth_game::landmarks::floating_stone(fl.seed, (fl.size * FT) as f32);
        append(&mut float_rock, &rock, at);
        append(&mut float_top, &top, at);
        if fl.shrine {
            built.add(&hearth_game::landmarks::standing_stones(fl.seed + 3, ((fl.size * FT) as f32 * 0.16).min(14.0)), at * Mat4::from_translation(Vec3::new(0.0, 0.0, (fl.size * FT) as f32 * 0.04)));
        }
        if fl.temple {
            built.add(&hearth_game::landmarks::sky_temple(fl.seed + 5, ((fl.size * FT) as f32 * 0.3).min(100.0)), at * Mat4::from_translation(Vec3::new(0.0, 0.0, (fl.size * FT) as f32 * 0.03)));
        }
    }
    // bridges where the roads cross the rivers
    let mut bridges = 0;
    let mut decks: Vec<(Mat4, f32, f32)> = Vec::new();
    for (l, road, _) in &land.roads {
        for (rl, river) in &land.rivers {
            let len = l.len();
            let mut s = 0.0;
            let mut prev: Option<bool> = None;
            let mut enter = 0.0;
            while s <= len {
                let (p, _) = l.at(s);
                let (d, rs) = rl.dist(p[0], p[1]);
                let t = rs / rl.len().max(1.0);
                let hw = (river.width[0] + (river.width[1] - river.width[0]) * t) * FT / 2.0 * 1.1;
                let wet = d < hw;
                if prev == Some(false) && wet {
                    enter = s;
                }
                if prev == Some(true) && !wet {
                    let mid = (enter + s) / 2.0;
                    let (p, dir) = l.at(mid);
                    let span = (s - enter) + 16.0;
                    let level = river.level_at(rl, rl.dist(p[0], p[1]).1);
                    let z = (level - Land::drop(p[0], p[1])) as f32;
                    let rot = dir[1].atan2(dir[0]) as f32;
                    if land.towns.iter().any(|t| t.crown > 0.0 && ((p[0] - t.at[0] * FT).powi(2) + (p[1] - t.at[1] * FT).powi(2)).sqrt() < t.radius * FT * 1.8) {
                        // the hill city's own: a great bridge of round arches with lanterns, its deck as high as the banks
                        let (a, b) = (l.at(enter - 10.0).0, l.at(s + 10.0).0);
                        let len = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt() as f32;
                        // (tipped a hair, so it meets the road at both banks)
                        let (za, zb) = (mz(a[0], a[1]) + 0.05, mz(b[0], b[1]) + 0.05);
                        let deck = za.min(zb);
                        let wide = (road.width * FT) as f32 + 2.0;
                        let arches = (len / 21.0).round().max(3.0) as u32;
                        let at = Mat4::from_translation(Vec3::new(a[0] as f32, a[1] as f32, za)) * Mat4::from_rotation_z((b[1] - a[1]).atan2(b[0] - a[0]) as f32) * Mat4::from_rotation_y(-((zb - za) / len).atan());
                        built.add(&hearth_game::grand::great_bridge(len, wide, deck - z, arches), at);
                        lamps.extend(hearth_game::grand::great_bridge_lanterns(len, wide, arches).into_iter().map(|p| at.transform_point3(p)));
                        decks.push((at, len, wide));
                        bridges += 1;
                        prev = Some(wet);
                        s += 1.0;
                        continue;
                    }
                    built.add(&hearth_game::landmarks::stone_bridge(span as f32, (road.width * FT) as f32 + 1.2, 6.0), Mat4::from_translation(Vec3::new(p[0] as f32, p[1] as f32, z + 1.1)) * Mat4::from_rotation_z(rot));
                    bridges += 1;
                }
                prev = Some(wet);
                s += 1.0;
            }
        }
    }
    // A hill city's streets seen from a walker's height: their own sharp paving a hair over the ground's picture of
    // it, between kerb stones.
    let mut paving = MeshData::default();
    {
        let kerb = hearth_render::shapes::cube();
        let on_deck = |x: f64, y: f64| decks.iter().any(|(at, len, wide)| {
            let l = at.inverse().transform_point3(Vec3::new(x as f32, y as f32, at.w_axis.z));
            l.x > 1.3 && l.x < *len - 1.3 && l.y.abs() < wide / 2.0
        });
        for t in land.towns.iter().filter(|t| t.crown > 0.0) {
            for (rk, (l, road, _)) in land.roads.iter().enumerate() {
                if road.kind == "dirt" {
                    continue;
                }
                let hw = road.width * FT / 2.0;
                let lift = 0.03 + (rk % 5) as f32 * 0.008;
                let here = |s: f64| {
                    let (p, dir) = l.at(s);
                    let near = ((p[0] - t.at[0] * FT).powi(2) + (p[1] - t.at[1] * FT).powi(2)).sqrt() < t.radius * FT * 1.9;
                    let dry = land.water_level_near(p[0], p[1]).map(|w| land.height(p[0], p[1]) > w + 0.3).unwrap_or(true);
                    (near && dry && !on_deck(p[0], p[1])).then_some((p, dir))
                };
                const ACROSS: usize = 8;
                // where streets cross, or run into a square or a forecourt, one of them paves it: two pavings in the same
                // place flicker (the owner, Dec 24: the city road)
                let paved = |x: f64, y: f64, others: &[usize]| {
                    others.iter().any(|&k2| { let (l2, r2, _) = &land.roads[k2]; l2.dist(x, y).0 < r2.width * FT / 2.0 - 0.15 })
                        || land.towns.iter().flat_map(|t| &t.markets).any(|m| (x - m.at[0] * FT).abs() < m.size[0] * FT / 2.0 - 0.15 && (y - m.at[1] * FT).abs() < m.size[1] * FT / 2.0 - 0.15)
                        || land.castles.iter().filter(|c| c.grand).any(|c| {
                            let (dx, dy, k, a) = (x - c.at[0] * FT, y - c.at[1] * FT, c.size.max(0.3), c.facing.to_radians());
                            let (u, v) = ((dx * a.cos() + dy * a.sin()) / k, (dy * a.cos() - dx * a.sin()) / k);
                            let [(x0, x1), (y0, y1)] = hearth_game::grand::FORECOURT.map(|(a, b)| (a as f64, b as f64));
                            u > x0 + 0.15 && u < x1 - 0.15 && v > y0 + 0.15 && v < y1 - 0.15
                        })
                };
                let mut before = false;
                let mut s = 0.0;
                while s <= l.len() {
                    let Some((p, dir)) = here(s) else {
                        before = false;
                        s += 0.8;
                        continue;
                    };
                    let row = paving.vertices.len() as u32;
                    for k in 0..=ACROSS {
                        let o = (k as f64 / ACROSS as f64 * 2.0 - 1.0) * (hw + 0.02);
                        let (x, y) = (p[0] - dir[1] * o, p[1] + dir[0] * o);
                        paving.vertices.push(Vertex { pos: [x as f32, y as f32, mz(x, y).max(gz(x, y)) + lift], normal: [0.0, 0.0, 1.0], uv: [(o / 3.2) as f32, (s / 3.2) as f32] });
                    }
                    if before {
                        let n = ACROSS as u32 + 1;
                        let others: Vec<usize> = (0..rk).filter(|&k2| { let (l2, r2, _) = &land.roads[k2]; r2.kind != "dirt" && l2.dist(p[0], p[1]).0 < hw + r2.width * FT / 2.0 + 1.0 }).collect();
                        for k in 0..ACROSS as u32 {
                            // (left out only when all of it is on the other's paving, so no gap shows between them)
                            let corners = [row - n + k, row - n + k + 1, row + k, row + k + 1].map(|i| paving.vertices[i as usize].pos);
                            if corners.iter().all(|c| paved(c[0] as f64, c[1] as f64, &others)) {
                                continue;
                            }
                            let (a, b, c, d) = (row - n + k, row - n + k + 1, row + k, row + k + 1);
                            // (across is to the left of the way along: this order faces up)
                            paving.indices.extend([a, c, b, b, c, d]);
                        }
                    }
                    before = true;
                    s += 0.8;
                }
                let mut s = 0.6;
                let mut i = 0i64;
                while s < l.len() {
                    i += 1;
                    let long = 0.95 + 0.35 * hash(i, rk as i64, 811) as f64;
                    if let Some((p, dir)) = here(s) {
                        for side in [-1.0f64, 1.0] {
                            let o = side * (hw + 0.14);
                            let (x, y) = (p[0] - dir[1] * o, p[1] + dir[0] * o);
                            // broken where another street comes in
                            let open = land.towns.iter().flat_map(|t| &t.markets).any(|m| (x - m.at[0] * FT).abs() < m.size[0] * FT / 2.0 && (y - m.at[1] * FT).abs() < m.size[1] * FT / 2.0) || land.roads.iter().enumerate().any(|(k2, (l2, r2, _))| k2 != rk && l2.dist(x, y).0 < r2.width * FT / 2.0 + 0.3);
                            if open || on_deck(x, y) {
                                continue;
                            }
                            let (a, b) = ((x - dir[0] * long / 2.0, y - dir[1] * long / 2.0), (x + dir[0] * long / 2.0, y + dir[1] * long / 2.0));
                            let (za, zb) = (mz(a.0, a.1).max(gz(a.0, a.1)), mz(b.0, b.1).max(gz(b.0, b.1)));
                            let up = 0.02 + 0.03 * hash(i, (side as i64) * 7 + rk as i64, 813);
                            let m = Mat4::from_translation(Vec3::new(x as f32, y as f32, (za + zb) / 2.0 + up)) * Mat4::from_rotation_z(dir[1].atan2(dir[0]) as f32) * Mat4::from_rotation_y(-((zb - za) / long as f32).atan()) * Mat4::from_scale(Vec3::new(long as f32 - 0.03, 0.30, 0.24));
                            append(built.parts.entry(Surface::PaleStone).or_default(), &kerb, m);
                        }
                    }
                    s += long;
                }
            }
        }
        // a palace's forecourt: paved from its stair to the street, two fountains, lamps
        for c in land.castles.iter().filter(|c| c.grand) {
            use hearth_game::grand as g;
            let (cx, cy, k, a) = (c.at[0] * FT, c.at[1] * FT, c.size.max(0.3), c.facing.to_radians());
            let to = |x: f64, y: f64| (cx + (x * a.cos() - y * a.sin()) * k, cy + (x * a.sin() + y * a.cos()) * k);
            let stood = |p: Vec3| {
                let (x, y) = to(p.x as f64, p.y as f64);
                Vec3::new(x as f32, y as f32, mz(x, y).max(gz(x, y)))
            };
            let [(x0, x1), (y0, y1)] = g::FORECOURT.map(|(a, b)| (a as f64, b as f64));
            let (nx, ny) = (((x1 - x0) * k).ceil() as usize, ((y1 - y0) * k).ceil() as usize);
            let base = paving.vertices.len() as u32;
            for j in 0..=ny {
                for i in 0..=nx {
                    let (u, v) = (x0 + (x1 - x0) * i as f64 / nx as f64, y0 + (y1 - y0) * j as f64 / ny as f64);
                    let p = stood(Vec3::new(u as f32, v as f32, 0.0));
                    paving.vertices.push(Vertex { pos: [p.x, p.y, p.z + 0.022], normal: [0.0, 0.0, 1.0], uv: [(u * k / 3.2) as f32, (v * k / 3.2) as f32] });
                }
            }
            let row = nx as u32 + 1;
            for j in 0..ny as u32 {
                for i in 0..nx as u32 {
                    let (a, c) = (base + j * row + i, base + (j + 1) * row + i);
                    paving.indices.extend([a, a + 1, c, a + 1, c + 1, c]);
                }
            }
            for p in g::FORECOURT_FOUNTAINS {
                let at = stood(p);
                built.add(&g::grand_fountain(), Mat4::from_translation(at));
                fountains.extend(g::FOUNTAIN_WATER.map(|(z, r)| (at + Vec3::Z * z, r)));
            }
            for p in g::forecourt_lamps() {
                built.add(&g::street_lamp(), Mat4::from_translation(stood(p)));
                lamps.push(stood(p) + Vec3::Z * g::STREET_LAMP);
            }
        }
        eprintln!("streets paved: {} ({:.0} s, {:.1} GB)", paving.vertices.len(), t0.elapsed().as_secs_f32(), rss());
    }
    // The markets: a paved square either side of the street, rows of stalls back to back with lanes between, a well
    // one side and carts the other, strings of flags over it all.
    let mut goods = hearth_game::market::Goods::default();
    let mut stall_lights: Vec<Vec3> = Vec::new();
    // where people stand (and which way they face) and walk
    let mut standing: Vec<people::Stand> = Vec::new();
    let mut rounds: Vec<people::Round> = Vec::new();
    {
        use hearth_game::market as mk;
        const DYES: [[u8; 3]; 6] = [[196, 48, 56], [240, 196, 72], [52, 96, 176], [240, 234, 220], [78, 146, 92], [150, 84, 168]];
        const CLOTHS: [[f32; 3]; 6] = [[0.62, 0.16, 0.16], [0.60, 0.44, 0.13], [0.15, 0.29, 0.52], [0.18, 0.42, 0.25], [0.44, 0.20, 0.46], [0.66, 0.33, 0.13]];
        for m in land.towns.iter().flat_map(|t| &t.markets) {
            let (cx, cy, hw, hd) = (m.at[0] * FT, m.at[1] * FT, m.size[0] * FT / 2.0, m.size[1] * FT / 2.0);
            let street = land.roads.iter().filter(|(l, _, _)| l.dist(cx, cy).0 < 3.0).map(|(_, r, _)| r.width * FT / 2.0).fold(0.0, f64::max).max(2.5);
            // the paving
            let (nx, ny) = ((hw * 2.0).ceil() as usize, (hd * 2.0).ceil() as usize);
            let base = paving.vertices.len() as u32;
            for j in 0..=ny {
                for i in 0..=nx {
                    let (x, y) = (cx - hw + hw * 2.0 * i as f64 / nx as f64, cy - hd + hd * 2.0 * j as f64 / ny as f64);
                    paving.vertices.push(Vertex { pos: [x as f32, y as f32, mz(x, y).max(gz(x, y)) + 0.022], normal: [0.0, 0.0, 1.0], uv: [((x - cx) / 3.2) as f32, (y / 3.2) as f32] });
                }
            }
            for j in 0..ny as u32 {
                for i in 0..nx as u32 {
                    let a = base + j * (nx as u32 + 1) + i;
                    let c = a + nx as u32 + 1;
                    paving.indices.extend([a, a + 1, c, a + 1, c + 1, c]);
                }
            }
            let mut seed = 500u64;
            let mut place = |x: f64, y: f64, way: [f64; 2]| {
                seed += 1;
                let r = |k: u64| hash(seed as i64, k as i64, 877) as f64 - 0.5;
                let (x, y) = (cx + x + r(1) * 0.3, cy + y + r(2) * 0.3);
                // (a stall's front is its -Y)
                let turn = way[0].atan2(-way[1]) + r(3) * 0.09;
                let at = Mat4::from_translation(Vec3::new(x as f32, y as f32, mz(x, y).max(gz(x, y)) + 0.02)) * Mat4::from_rotation_z(turn as f32);
                let sells = mk::Sells::ALL[(seed as usize * 5 + (hash(seed as i64, 9, 881) * 3.0) as usize) % 8];
                let made = mk::stall(seed * 13, sells);
                let cloth = CLOTHS[(hash(seed as i64, 11, 883) * 5.99) as usize];
                built.add_tinted(&made.wood, at, cloth, cloth);
                made.goods.add_to(&mut goods, at);
                stall_lights.push(at.transform_point3(mk::LIGHT));
                // its seller, and at some a buyer or two
                let face = (way[1].atan2(way[0]) + r(3) * 0.09) as f32;
                standing.push(people::Stand { at: at.transform_point3(Vec3::new(r(21) as f32 * 1.2, 0.22, 0.0)), yaw: face, guard: false, floor: false });
                for (k, x) in [(22u64, -0.7f32), (23, 0.75)] {
                    if r(k) > 0.12 {
                        standing.push(people::Stand { at: at.transform_point3(Vec3::new(x + r(k + 5) as f32 * 0.4, -1.72, 0.0)), yaw: face + std::f32::consts::PI, guard: false, floor: false });
                    }
                }
                // something standing in the gap beside it
                let mut beside = mk::Goods::default();
                match (hash(seed as i64, 13, 887) * 6.0) as u32 {
                    0 => mk::barrel(&mut beside, Vec3::new(2.0, 0.1, 0.0), Some([206, 44, 38])),
                    1 => mk::sacks(&mut beside, Vec3::new(1.85, 0.0, 0.0)),
                    2 => mk::barrel(&mut beside, Vec3::new(2.0, 0.35, 0.0), None),
                    _ => {}
                }
                beside.add_to(&mut goods, at);
            };
            for side in [-1.0f64, 1.0] {
                for k in 0..5 {
                    let y = (k as f64 - 2.0) * hd * 2.0 / 5.3;
                    for (row, off, out) in [(0, 2.9, -1.0), (1, 5.2, 1.0), (2, 11.2, -1.0), (3, 13.5, 1.0)] {
                        // (a way through the first rows, in the middle)
                        if row < 2 && k == 2 || street + off + 1.5 > hw {
                            continue;
                        }
                        place(side * (street + off), y, [side * out, 0.0]);
                    }
                }
            }
            let ground = |x: f64, y: f64| Vec3::new((cx + x) as f32, (cy + y) as f32, mz(cx + x, cy + y).max(gz(cx + x, cy + y)) + 0.02);
            built.add(&hearth_game::landmarks::fountain(0.42), Mat4::from_translation(ground(-(hw - 4.4), 0.0)));
            for (x, y, turn) in [(hw - 4.6, -5.0, 0.7f32), (hw - 4.2, 5.5, 2.5), (-(hw - 3.6), 8.0, -2.2)] {
                let mut g = mk::Goods::default();
                mk::cart(&mut g);
                g.add_to(&mut goods, Mat4::from_translation(ground(x, y)) * Mat4::from_rotation_z(turn));
            }
            for (k, (x, y)) in [(hw - 2.0, 0.0), (hw - 3.0, 9.0), (-(hw - 1.6), -8.0), (-(hw - 5.0), -9.5)].into_iter().enumerate() {
                mk::crates(&mut goods, k as u64 + 3, ground(x, y));
                mk::barrel(&mut goods, ground(x - 1.0, y + 0.4), None);
                mk::sacks(&mut goods, ground(x + 0.2, y - 1.3));
            }
            // walks: round the stalls each side (both ways), and up and down the street through the gate
            for side in [-1.0f64, 1.0] {
                for (off, turned) in [(0.0, false), (0.75, true)] {
                    let (a, b, e) = (street + 1.25 + off * 0.2, street + 7.85 + off, hd - 1.15 + off * 0.3);
                    let mut p = vec![ground(side * a, -e), ground(side * a, e), ground(side * b, e), ground(side * b, -e)];
                    if turned {
                        p.reverse();
                    }
                    rounds.push(people::Round { line: p, people: 5, floor: false });
                }
            }
            rounds.push(people::Round { line: vec![ground(2.4, -hd - 34.0), ground(2.4, hd + 45.0), ground(-2.4, hd + 45.0), ground(-2.4, -hd - 34.0)], people: 9, floor: false });
            // poles along the street, flags across it and from pole to pole
            let mut poles = hearth_game::town::Builder::new();
            let tops: Vec<[Vec3; 2]> = [-0.96f64, -0.32, 0.32, 0.96]
                .iter()
                .map(|f| {
                    [-1.0f64, 1.0].map(|side| {
                        let p = ground(side * (street + 0.75), f * hd);
                        poles.cyl(Surface::Timber, p - Vec3::Z * 0.4, 0.075, 6.2, 10, true);
                        poles.cone(Surface::Gold, p + Vec3::Z * 5.8, 0.13, 0.34, 10);
                        p + Vec3::Z * 5.6
                    })
                })
                .collect();
            built.add(&poles.finish(), Mat4::IDENTITY);
            for (k, t) in tops.iter().enumerate() {
                mk::flags(&mut goods, t[0], t[1], &DYES);
                if let Some(n) = tops.get(k + 1) {
                    mk::flags(&mut goods, t[0], n[1], &DYES);
                    for side in 0..2 {
                        mk::flags(&mut goods, t[side], n[side], &DYES);
                    }
                }
                for (side, s) in [-1.0f64, 1.0].into_iter().enumerate() {
                    let far = ground(s * (street + 16.5), ([-0.96, -0.32, 0.32, 0.96][k]) * hd) + Vec3::Z * 4.6;
                    let mut pole = hearth_game::town::Builder::new();
                    pole.cyl(Surface::Timber, far - Vec3::Z * 5.0, 0.07, 5.2, 10, true);
                    built.add(&pole.finish(), Mat4::IDENTITY);
                    mk::flags(&mut goods, t[side], far, &DYES);
                }
            }
        }
        // a harbour's quay: cargo waiting by the ships, dockers and sailors about it
        for t in &land.towns {
            let Some([a0, a1]) = t.harbor else { continue };
            let m = 34;
            for k in 0..m {
                let a = a0 + 3.0 + (a1 - a0 - 6.0) * k as f64 / (m - 1) as f64;
                let r = |j: i64| hash(k as i64, j, t.seed + 7) as f64;
                let p = t.harbor_at(QUAY - (5.0 + 5.0 * r(1)) / (t.radius * FT), a);
                let at = Vec3::new(p[0] as f32, p[1] as f32, mz(p[0], p[1]).max(gz(p[0], p[1])) + 0.02);
                match (r(2) * 4.0) as u32 {
                    0 => mk::crates(&mut goods, k as u64 + t.seed, at),
                    1 => {
                        for j in 0..4 {
                            mk::barrel(&mut goods, at + Vec3::new((j % 2) as f32 * 0.8, (j / 2) as f32 * 0.8, 0.0), None);
                        }
                    }
                    2 => { mk::sacks(&mut goods, at); mk::crates(&mut goods, k as u64 + 90, at + Vec3::new(1.6, 0.6, 0.0)); }
                    _ => { let mut g = mk::Goods::default(); mk::cart(&mut g); g.add_to(&mut goods, Mat4::from_translation(at) * Mat4::from_rotation_z(r(3) as f32 * 6.0)); }
                }
                for j in 0..2 {
                    let q = [p[0] + 2.2 * (r(5 + j) - 0.5) * 2.0, p[1] + 1.9 + r(8 + j)];
                    standing.push(people::Stand { at: Vec3::new(q[0] as f32, q[1] as f32, mz(q[0], q[1]).max(gz(q[0], q[1])) + 0.03), yaw: (r(11 + j) * 6.28) as f32, guard: false, floor: false });
                }
            }
        }
        eprintln!("the market: {} stalls, {} triangles of goods in {} colours", stall_lights.len(), goods.0.values().map(|m| m.indices.len() / 3).sum::<usize>(), goods.0.len());
    }
    eprintln!("{house_count} houses, {bridges} bridges ({:.0} s, {:.1} GB)", t0.elapsed().as_secs_f32(), rss());
    if let Some(c) = &mut cover {
        c.show(r, 0.42);
    }
    if !paving.indices.is_empty() {
        let pic = r.add_texture(&setts_picture(1024), 1024, 1024).unwrap();
        let mesh = r.add_mesh(&paving).unwrap();
        // (the ground's own cobbles' colour round it)
        objs.push(Object { mesh, transform: Mat4::IDENTITY, material: Material { texture: Some(pic), no_shadow: true, lies_on: 0.0015, shade: Some([0.62, 0.60, 0.74]), ..toon([0.92, 0.90, 0.88]) } });
    }
    let tpics = hearth_game::town::Pictures::make(1024);
    let mut mats = HashMap::new();
    for (surf, rgba) in &tpics.pictures {
        let t = r.add_texture(rgba, tpics.size, tpics.size).expect("a picture");
        let tint = match surf { Surface::Stone => lk.stone, Surface::Plaster => lk.plaster, Surface::Terracotta => lk.terracotta, Surface::Slate => lk.slate, Surface::Timber | Surface::Door => lk.timber, Surface::Frame => lk.frame, _ => [1.0, 1.0, 1.0] };
        let tint = land.f.tints.get(&format!("{surf:?}")).copied().unwrap_or(tint);
        let mut m = Material { texture: Some(t), shade: Some([0.62, 0.64, 0.80]), roughness: if *surf == Surface::Glass { 0.3 } else { 0.9 }, ..toon(tint) };
        // what glows and shines on its own
        match surf {
            Surface::LitGlass => {
                m.emissive = if land.f.time == "day" { [0.35, 0.25, 0.12] } else { [1.25, 0.88, 0.44] };
                m.emissive_map = Some(t);
            }
            Surface::Gold => m.emissive = [0.16, 0.11, 0.04],
            _ => {}
        }
        mats.insert(*surf, m);
    }
    if game.is_some() {
        let mut n: Vec<(String, usize)> = built.parts.iter().map(|(k, m)| (format!("{k:?}"), m.indices.len() / 3)).chain(built.tinted.iter().map(|(k, _, m)| (format!("{k:?} tinted"), m.indices.len() / 3))).collect();
        n.sort_by_key(|k| std::cmp::Reverse(k.1));
        eprintln!("built: {:?} all {}", &n[..n.len().min(14)], n.iter().map(|k| k.1).sum::<usize>());
    }
    // the fires, out of the meshes; and the light of each, and of the Blender buildings' lanterns
    let fires = built.parts.get_mut(&Surface::LitGlass).map(hearth_game::town::take_fires).unwrap_or_default();
    lamps.extend(fires.iter().map(|f| f.0 + Vec3::Z * f.2 * 0.5));
    let mut fires = fires;
    fires.extend(built.stood.iter().flat_map(|s| stock.made[s.made].fires.iter().map(|f| {
        let k = s.at.transform_vector3(Vec3::Z).length();
        (s.at.transform_point3(f.0), f.1 * k, f.2 * k)
    })));
    eprintln!("open fires: {}", fires.len());
    let lanterns: Vec<Vec3> = built.stood.iter().flat_map(|s| stock.made[s.made].lamps.iter().map(|p| s.at.transform_point3(*p))).collect();
    let on_foot = |x: f64, y: f64| decks.iter().fold(mz(x, y), |z, (at, len, wide)| {
        let l = at.inverse().transform_point3(Vec3::new(x as f32, y as f32, at.w_axis.z));
        // (the rail stands a little out from the deck)
        if l.x >= -3.0 && l.x <= *len + 3.0 && l.y.abs() < wide / 2.0 + 1.5 { z.max(at.transform_point3(Vec3::new(l.x, l.y, hearth_game::grand::hump(*len, l.x))).z) } else { z }
    });
    let solids = game.is_some().then(|| {
        let mut solids = play::solids(&built, &mz, &on_foot);
        for (s, (v, t)) in play::solids(&stock.hard(&built.stood), &mz, &on_foot) {
            let (verts, tris) = solids.entry(s).or_default();
            let n = verts.len() as u32;
            verts.extend(v);
            tris.extend(t.into_iter().map(|t| t.map(|i| i + n)));
        }
        solids
    }).unwrap_or_default();
    let (mut city, mut count) = (Vec::new(), Default::default());
    for (surf, mesh) in &built.parts {
        if mesh.indices.is_empty() {
            continue;
        }
        let mut m = mats[surf].clone();
        if *surf == Surface::Awning {
            m.color = [0.62, 0.16, 0.16, 1.0];
        }
        if *surf == Surface::Glass && land.f.time == "sunset" {
            m.color = [1.0, 0.72, 0.38, 1.0];
            m.emissive = [1.5, 0.72, 0.22];
        }
        if *surf == Surface::Glass && lk.demon {
            // (fires behind every window in the dark land)
            m.color = [1.0, 0.46, 0.20, 1.0];
            m.emissive = [1.5, 0.46, 0.12];
        }
        if game.is_some() {
            play::blocks(&mut r, mesh, matches!(surf, Surface::Frame | Surface::Timber), m, &mut city, &mut count);
            continue;
        }
        objs.push(Object { mesh: r.add_mesh(mesh).unwrap(), transform: Mat4::IDENTITY, material: m });
    }
    // shutters and awnings by colour: merge those of one colour
    let mut by_tint: HashMap<(Surface, [u32; 3]), MeshData> = HashMap::new();
    for (s, tint, m) in &built.tinted {
        let key = (*s, tint.map(|v| (v * 1000.0) as u32));
        append(by_tint.entry(key).or_default(), m, Mat4::IDENTITY);
    }
    for ((s, tint), m) in &by_tint {
        let mut mat = mats[s].clone();
        mat.color = [tint[0] as f32 / 1000.0, tint[1] as f32 / 1000.0, tint[2] as f32 / 1000.0, 1.0];
        if game.is_some() {
            play::blocks(&mut r, m, false, mat, &mut city, &mut count);
            continue;
        }
        objs.push(Object { mesh: r.add_mesh(m).unwrap(), transform: Mat4::IDENTITY, material: mat });
    }
    if game.is_some() {
        eprintln!("the city in {} squares, triangles near to far {count:?} ({:.0} s)", city.len(), t0.elapsed().as_secs_f32());
    }

    for (c, m) in &goods.0 {
        let c = c.map(|v| (v as f32 / 255.0).powf(2.2));
        objs.push(Object { mesh: r.add_mesh(m).unwrap(), transform: Mat4::IDENTITY, material: Material { shade: Some([0.62, 0.56, 0.72]), ..toon(c) } });
    }
    if !float_rock.indices.is_empty() {
        // dark weathered rock (lit faces warm, shadowed ones a deep violet) under a rich green top
        objs.push(Object { mesh: r.add_mesh(&float_rock).unwrap(), transform: Mat4::IDENTITY, material: Material { shade: Some([0.30, 0.26, 0.46]), ..toon([0.34, 0.27, 0.30]) } });
        objs.push(Object { mesh: r.add_mesh(&float_top).unwrap(), transform: Mat4::IDENTITY, material: Material { shade: Some([0.40, 0.52, 0.70]), ..toon([0.20, 0.38, 0.10]) } });
    }

    // ---------------------------------------------------------------- trees, hedges
    // every tree's place, by rule: the woods (close together), along the fields' hedgerows, along the rivers, alone
    struct Tree {
        p: Vec3,
        size: f32,
        pine: bool,
        /// A date palm (the desert's).
        palm: bool,
        /// One of the elves' giant trees (tens of metres tall).
        giant: bool,
        k: usize,
        /// Dead and charred (bare branches) or red-leaved (the demon lands' blood-bark woods).
        dead: bool,
        blood: bool,
    }
    // a glade round each lair and hidden thing, and a way in through the trees
    let glades: Vec<([f64; 2], f64, f64)> = land.f.lairs.iter().filter_map(|l| l.made().map(|m| ([l.at[0] * FT, l.at[1] * FT], m.radius as f64, l.facing.to_radians()))).collect();
    let glade = |x: f64, y: f64| {
        glades.iter().any(|(c, r, turn)| {
            let (dx, dy) = (x - c[0], y - c[1]);
            let reach = r * 2.8 + 10.0;
            if dx.abs() > reach || dy.abs() > reach {
                return false;
            }
            // (its own way round: the way in comes from its south, a little to the west)
            let (sn, cs) = turn.sin_cos();
            let (u, v) = (dx * cs + dy * sn, -dx * sn + dy * cs);
            let along = -(u * 0.387 + v * 0.922);
            let off = (u * 0.922 - v * 0.387).abs();
            (dx * dx + dy * dy).sqrt() < r + 8.0 || along > 0.0 && along < reach && off < 9.0 + 0.16 * along
        })
    };
    let mut trees: Vec<Tree> = Vec::new();
    let mut hedges: Vec<Mat4> = Vec::new();
    let step = 7.0;
    let mut gy = -half + 4.0;
    while gy < half - 4.0 {
        let mut gx = -half + 4.0;
        while gx < half - 4.0 {
            let (jx, jy) = (hash(gx as i64, gy as i64, 3) as f64, hash(gx as i64, gy as i64, 5) as f64);
            let (x, y) = (gx + (jx - 0.5) * step, gy + (jy - 0.5) * step);
            gx += step;
            let Some(at) = cov.idx(x, y) else { continue };
            let e = land.height(x, y) + land.f.base * FT;
            if e > lk.tree_line + (fbm(x / 400.0, y / 400.0, 191, 3) as f64 - 0.5) * 300.0 {
                continue;
            }
            // in a marsh trees grow on the hummocks, and dead ones stand drowned in the shallows too
            let marsh_l = land.marsh_level(x, y);
            let wet = match marsh_l { Some(l) => land.height(x, y) < l - 1.0, None => land.water_level_near(x, y).is_some_and(|l| {
                // (a hill city's banks are planted right down to the water)
                let hill = land.towns.iter().any(|t| t.crown > 0.0 && t.polar(x / FT, y / FT).0 < 1.6);
                !hill || land.height(x, y) < l + 0.9
            }) };
            if wet || on_road(x, y, 2.5) {
                continue;
            }
            if occupied.contains(&(((x / 2.0).floor()) as i64, ((y / 2.0).floor()) as i64)) || glade(x, y) {
                continue;
            }
            // a clearing round each castle and palace
            if land.f.castles.iter().any(|c| ((x - c.at[0] * FT).powi(2) + (y - c.at[1] * FT).powi(2)).sqrt() < if c.grand { 80.0 } else { 95.0 } * c.size.max(0.5)) {
                continue;
            }
            let in_town = land.towns.iter().any(|t| ((x - t.at[0] * FT).powi(2) + (y - t.at[1] * FT).powi(2)).sqrt() < t.radius * FT * if t.crown > 0.0 { 1.5 } else if t.walls { 1.12 } else { 0.8 });
            if in_town {
                // and along the water under its walls, trees in loose groves
                if let Some(t) = land.towns.iter().find(|t| t.crown > 0.0) {
                    let (rho, _) = t.polar(x / FT, y / FT);
                    if rho > 1.035 {
                        let grove = fbm(x / 38.0, y / 38.0, 261, 2);
                        if grove > 0.47 && hash(x as i64, y as i64, 9) < 0.42 && !on_road(x, y, 14.0) {
                            trees.push(Tree { p: Vec3::new(x as f32, y as f32, mz(x, y) - 0.4), size: 6.0 + hash(x as i64, y as i64, 17) * 5.0, pine: hash(x as i64, y as i64, 19) < if lk.northern { 0.94 } else if lk.desert { 0.0 } else { 0.18 }, palm: lk.desert && hash(x as i64, y as i64, 19) < 0.85, giant: false, k: (hash(x as i64, y as i64, 13) * 997.0) as usize, dead: false, blood: false });
                        }
                        continue;
                    }
                }
                // a hill city's cliffs are green: trees and bushes crowd their feet and brows, and a few stand in yards
                if land.terraces(x, y).is_some_and(|t| t.1 > 0.9) && !on_road(x, y, 3.0) {
                    let (hx, hy) = (land.height(x + 7.0, y) - land.height(x - 7.0, y), land.height(x, y + 7.0) - land.height(x, y - 7.0));
                    let slope = (hx * hx + hy * hy).sqrt() / 14.0;
                    let p = if slope > 1.5 { 0.10 } else if slope > 0.3 { 0.62 } else { 0.10 };
                    if hash(x as i64, y as i64, 9) < p {
                        let size = if slope > 0.3 { 5.0 } else { 6.5 } + hash(x as i64, y as i64, 17) * 4.5;
                        trees.push(Tree { p: Vec3::new(x as f32, y as f32, mz(x, y) - 0.5), size, pine: hash(x as i64, y as i64, 19) < if lk.northern { 0.94 } else if lk.desert { 0.0 } else { 0.12 }, palm: lk.desert && hash(x as i64, y as i64, 19) < 0.85, giant: false, k: (hash(x as i64, y as i64, 13) * 997.0) as usize, dead: false, blood: false });
                    }
                    continue;
                }
                // the elves build among their giant trees: one stands here and there between the houses
                if lk.elven && hash(x as i64, y as i64, 9) < 0.006 && !on_road(x, y, 9.0) {
                    let room = (-3..=3).all(|i: i64| (-3..=3).all(|j: i64| !occupied.contains(&(((x / 2.0).floor()) as i64 + i, ((y / 2.0).floor()) as i64 + j))));
                    if room {
                        let size = 55.0 + hash(x as i64, y as i64, 17) * 30.0;
                        trees.push(Tree { p: Vec3::new(x as f32, y as f32, mz(x, y) - 0.3), size, pine: false, palm: false, giant: true, k: (hash(x as i64, y as i64, 13) * 997.0) as usize, dead: false, blood: false });
                    }
                }
                continue;
            }
            let wood = cov.wood[at];
            let field = cov.field[at];
            let mut p = 0.0f32;
            let mut pine = false;
            let mut palm = false;
            let mut giant = false;
            let (mut dead, mut blood) = (false, false);
            if wood > 0 {
                let a = &land.woods[wood as usize - 1].1;
                p = (a.density as f32).clamp(0.05, 1.0) * (0.75 + 0.5 * fbm(x / 120.0, y / 120.0, 193, 3));
                pine = a.kind == "pine" || (a.kind == "mixed" && fbm(x / 300.0, y / 300.0, 197, 3) > 0.55) || (e > lk.tree_line - 600.0 && a.kind != "dead");
                dead = a.kind == "dead" || (a.kind == "blood" && hash(x as i64, y as i64, 201) < 0.25);
                blood = a.kind == "blood" && !dead;
                if dead || blood {
                    pine = false;
                }
                if a.kind == "palm" {
                    palm = true;
                    pine = false;
                }
                if a.kind == "jungle" {
                    // jungle: broad trees packed close, palms among them, the odd great emergent
                    palm = hash(x as i64 * 5, y as i64 * 11, 257) < 0.22;
                    pine = false;
                    if !palm && hash(x as i64 * 3, y as i64 * 13, 263) < 0.04 {
                        giant = true;
                    }
                }
                if a.kind == "giant" {
                    // giants stand well apart, the ordinary wood growing thin beneath them
                    pine = false;
                    if hash(x as i64 * 7, y as i64 * 3, 251) < a.density as f32 * 0.035 {
                        giant = true;
                        p = 1.0;
                    } else {
                        p *= 0.22;
                    }
                }
            } else if field > 0 {
                let edge = cov.field_edge[at] as f32 / 10.0;
                if edge < 1.4 {
                    p = 0.09; // a hedgerow tree now and then
                    palm = lk.desert;
                }
            } else {
                // open ground: copses and lone trees
                p = (((fbm(x / 240.0, y / 240.0, 199, 4) - 0.6) * 1.8).clamp(0.0, 0.5) + 0.006) * lk.wild_trees;
                pine = lk.northern;
            }
            if let Some(l) = marsh_l {
                if !dead && land.height(x, y) < l + 0.3 {
                    p = 0.0;
                }
            }
            if hash(x as i64, y as i64, 9) < p {
                // nothing grows up a cliff face
                let (hx, hy) = (land.height(x + 3.0, y) - land.height(x - 3.0, y), land.height(x, y + 3.0) - land.height(x, y - 3.0));
                if (hx * hx + hy * hy).sqrt() / 6.0 > 1.1 {
                    continue;
                }
                let z = mz(x, y);
                let k = (hash(x as i64, y as i64, 13) * 997.0) as usize;
                let size = if giant && lk.tropical { 30.0 + hash(x as i64, y as i64, 17) * 14.0 } else if giant { 50.0 + hash(x as i64, y as i64, 17) * 40.0 } else if pine { 14.0 + hash(x as i64, y as i64, 17) * 10.0 } else if palm { 10.0 + hash(x as i64, y as i64, 17) * 9.0 } else { 9.0 + hash(x as i64, y as i64, 17) * 7.0 };
                trees.push(Tree { p: Vec3::new(x as f32, y as f32, z - 0.3), size, pine, palm, giant, k, dead, blood });
            }
        }
        gy += step;
    }
    // hedgerows: bushes along the fields' edges
    let hstep = 2.6;
    let mut gy = -half + 2.0;
    while gy < half - 2.0 {
        let mut gx = -half + 2.0;
        while gx < half - 2.0 {
            let (x, y) = (gx + (hash(gx as i64, gy as i64, 31) as f64 - 0.5) * 1.2, gy + (hash(gx as i64, gy as i64, 37) as f64 - 0.5) * 1.2);
            gx += hstep;
            let Some(at) = cov.idx(x, y) else { continue };
            if cov.field[at] == 0 || cov.field_edge[at] > 7 || on_road(x, y, 1.5) {
                continue;
            }
            if hash(x as i64 * 3, y as i64 * 7, 41) < 0.12 {
                continue; // a gap
            }
            if land.water_level_near(x, y).map(|l| land.height(x, y) < l + 0.3).unwrap_or(false) {
                continue; // not in the water
            }
            let s = 0.8 + hash(x as i64, y as i64, 43) * 0.6;
            hedges.push(Mat4::from_scale_rotation_translation(Vec3::new(s * 2.4, s * 2.4, s * 2.7), Quat::from_rotation_z(hash(x as i64, y as i64, 47) * 6.0), Vec3::new(x as f32, y as f32, mz(x, y) - 0.12)));
        }
        gy += hstep;
    }
    // trees on the bigger floating stones' tops
    for fl in &land.f.floating {
        let size = (fl.size * FT) as f32;
        if size < 70.0 {
            continue;
        }
        let (x, y) = (fl.at[0] * FT, fl.at[1] * FT);
        let z = gz(x, y) + (fl.height * FT) as f32;
        let n = ((size / 25.0) as u32).min(14);
        for i in 0..n {
            let a = hash(i as i64, fl.seed as i64, 271) * std::f32::consts::TAU;
            let d = size * 0.38 * hash(i as i64, fl.seed as i64, 277).sqrt();
            if (fl.shrine || fl.temple) && d < size * if fl.temple { 0.35 } else { 0.2 } {
                continue;
            }
            let k = (hash(i as i64, fl.seed as i64, 281) * 997.0) as usize;
            let pine = hash(i as i64, fl.seed as i64, 283) < 0.4;
            trees.push(Tree { p: Vec3::new(x as f32 + a.cos() * d, y as f32 + a.sin() * d, z + size * 0.03), size: if pine { 12.0 } else { 9.0 } + hash(i as i64, fl.seed as i64, 287) * 6.0, pine, palm: false, giant: false, k, dead: false, blood: false });
        }
    }
    // trees and bushes round the waterfalls' pools (palms in the desert), kept back from the cliff
    for (pi, &(c, r, level)) in land.pools.iter().enumerate() {
        for i in 0..40u32 {
            let hh = |s: u32| hash(pi as i64 * 211 + i as i64, s as i64, 523) as f64;
            let ang = hh(1) * std::f64::consts::TAU;
            let rr = r * (1.15 + 0.9 * hh(2));
            let (x, y) = (c[0] + ang.cos() * rr, c[1] + ang.sin() * rr);
            if land.height(x, y) > level + 4.0 || land.water_level_near(x, y).map(|l| land.height(x, y) < l + 0.3).unwrap_or(false) {
                continue;
            }
            // (nothing straight out in front of the fall, where it's seen from)
            let n = land.notches.iter().find(|n| ((n.landing[0] - c[0]).powi(2) + (n.landing[1] - c[1]).powi(2)).sqrt() < r * 1.5);
            if let Some(n) = n {
                let (rx, ry) = (x - n.lip[0], y - n.lip[1]);
                let lat = (rx * n.back[1] - ry * n.back[0]).abs();
                if lat < n.hw * 5.0 && i < 12 {
                    continue;
                }
            }
            if i < 12 {
                let k = (hh(3) * 997.0) as usize;
                trees.push(Tree { p: Vec3::new(x as f32, y as f32, mz(x, y) - 0.3), size: (if lk.desert { 10.0 } else { 9.0 } + hh(4) * 8.0) as f32, pine: false, palm: lk.desert, giant: false, k, dead: false, blood: false });
            } else {
                let s = (0.9 + hh(5) * 0.9) as f32;
                hedges.push(Mat4::from_scale_rotation_translation(Vec3::new(s * 2.7, s * 2.7, s * 2.5), Quat::from_rotation_z(hh(6) as f32 * 6.0), Vec3::new(x as f32, y as f32, mz(x, y) - 0.12)));
            }
        }
    }
    eprintln!("{} trees, {} hedge bushes ({:.0} s)", trees.len(), hedges.len(), t0.elapsed().as_secs_f32());
    if let Some(c) = &mut cover {
        c.show(r, 0.52);
    }
    // the elves' giant trees in their towns: ring platforms up the trunk, a stair winding up to the first, walkways
    // across to the neighbours
    if lk.elven {
        let mut up = Built::default();
        let giants: Vec<&Tree> = trees.iter().filter(|t| t.giant && land.towns.iter().any(|tw| ((t.p.x as f64 - tw.at[0] * FT).powi(2) + (t.p.y as f64 - tw.at[1] * FT).powi(2)).sqrt() < tw.radius * FT * 1.12)).collect();
        let r_at = |t: &Tree, z: f32| -> f32 { t.size * 0.035 * (1.0 - 0.3 * (z / (t.size * 0.42)).min(1.0)) };
        for (i, t) in giants.iter().enumerate() {
            let z1 = 8.0 + (t.k % 3) as f32;
            up.add(&hearth_game::landmarks::tree_platform(r_at(t, z1) + 0.6, 4.2, t.k as u64), Mat4::from_translation(t.p + Vec3::Z * z1));
            up.add(&hearth_game::landmarks::spiral_stair(r_at(t, 0.0) + 0.3, z1), Mat4::from_translation(t.p));
            if t.size > 62.0 {
                let z2 = z1 + 10.0;
                up.add(&hearth_game::landmarks::tree_platform(r_at(t, z2) + 0.6, 3.4, t.k as u64 + 7), Mat4::from_translation(t.p + Vec3::Z * z2));
            }
            for o in giants.iter().skip(i + 1) {
                let d = (o.p - t.p).truncate().length();
                if d > 18.0 && d < 75.0 {
                    let zo = 8.0 + (o.k % 3) as f32;
                    let dir = (o.p - t.p).truncate() / d;
                    let a = t.p + Vec3::Z * z1 + (dir * (r_at(t, z1) + 4.6)).extend(0.0);
                    let b = o.p + Vec3::Z * zo - (dir * (r_at(o, zo) + 4.6)).extend(0.0);
                    up.add(&hearth_game::landmarks::tree_bridge(b - a, 1.6), Mat4::from_translation(a));
                }
            }
        }
        eprintln!("{} giant trees in the towns", giants.len());
        for (surf, mesh) in &up.parts {
            if !mesh.indices.is_empty() {
                objs.push(Object { mesh: r.add_mesh(mesh).unwrap(), transform: Mat4::IDENTITY, material: mats[surf].clone() });
            }
        }
    }
    // far trees and the hedges: instanced simple crowns
    let crown = r.add_mesh(&hearth_game::landmarks::far_crown(5)).unwrap();
    let crown_b = r.add_mesh(&hearth_game::landmarks::far_crown(9)).unwrap();
    let (pine_crown, pine_trunk) = hearth_game::landmarks::pine(3, 1.0);
    let pine_c = r.add_mesh(&pine_crown).unwrap();
    let pine_t = r.add_mesh(&pine_trunk).unwrap();
    // far crowns: darker and bluer than the near trees' lit leaves, so the woods read as woods from far off
    let leaf_far = |c: [f32; 3]| Material { shade: Some([0.30, 0.42, 0.66]), ..toon([c[0] * 0.20, c[1] * 0.30, c[2] * 0.42]) };
    let mut broad_places: [Vec<Mat4>; 2] = [Vec::new(), Vec::new()];
    let mut pine_places = Vec::new();
    let mut dead_places = Vec::new();
    let mut blood_places = Vec::new();
    let mut palm_places: [Vec<Mat4>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    let mut giant_trunks: Vec<Mat4> = Vec::new();
    for t in &trees {
        if t.palm {
            palm_places[t.k % 3].push(Mat4::from_scale_rotation_translation(Vec3::splat(t.size), Quat::from_rotation_z(t.k as f32 * 2.3), t.p));
        } else if t.dead {
            dead_places.push(Mat4::from_scale_rotation_translation(Vec3::new(t.size * 1.6, t.size * 1.6, t.size * 1.5), Quat::from_rotation_z(t.k as f32), t.p));
        } else if t.blood {
            blood_places.push(Mat4::from_scale_rotation_translation(Vec3::new(t.size * 0.42, t.size * 0.42, t.size * 0.36), Quat::from_rotation_z(t.k as f32), t.p + Vec3::Z * t.size * 0.36));
        } else if t.pine {
            pine_places.push(Mat4::from_scale_rotation_translation(Vec3::splat(t.size), Quat::from_rotation_z(t.k as f32), t.p));
        } else {
            // the crown sits up on its trunk
            if t.giant {
                // a giant's crown rides high on a tall trunk, which shows from afar too
                broad_places[t.k % 2].push(Mat4::from_scale_rotation_translation(Vec3::new(t.size * 0.36, t.size * 0.36, t.size * 0.30), Quat::from_rotation_z(t.k as f32), t.p + Vec3::Z * t.size * 0.62));
                giant_trunks.push(Mat4::from_scale_rotation_translation(Vec3::new(t.size * 1.4, t.size * 1.4, t.size * 1.0), Quat::from_rotation_z(t.k as f32), t.p));
            } else {
                broad_places[t.k % 2].push(Mat4::from_scale_rotation_translation(Vec3::new(t.size * 0.42, t.size * 0.42, t.size * 0.36), Quat::from_rotation_z(t.k as f32), t.p + Vec3::Z * t.size * 0.36));
            }
        }
    }
    let mut instanced = Vec::new();
    let copies = if built.stood.is_empty() { Vec::new() } else { stock.show(&mut r, &built.stood, &mats) };
    if game.is_none() {
        instanced.extend(copies.iter().map(|c| c.drawn.clone()));
    }
    let mut insides = home::Homes::gather(&stock, &built.stood, rooms, &mats, copies);
    insides.propeller = propeller;
    let insides = std::sync::Arc::new(insides);
    // (played: whole trees only close by, lighter ones out to where the plain crowns begin)
    let near_reach = if game.is_some() { 80.0 } else { 520.0 };
    for (i, places) in broad_places.iter().enumerate() {
        if places.is_empty() {
            continue;
        }
        let set = r.add_instances(places).unwrap();
        instanced.push(Instanced { mesh: if i == 0 { crown } else { crown_b }, material: leaf_far(lk.leaf[i]), set, max_distance: 9000.0, min_distance: 520.0, crowd: None });
    }
    // conifers: whole ones with their boughs out to where the plain ones begin, four shapes; snow on the north's
    let far_pines = 260.0f32;
    if !pine_places.is_empty() {
        let set = r.add_instances(&pine_places).unwrap();
        instanced.push(Instanced { mesh: pine_c, material: leaf_far(lk.pine), set, max_distance: 9000.0, min_distance: far_pines, crowd: None });
        instanced.push(Instanced { mesh: pine_t, material: Material { shade: Some([0.62, 0.52, 0.48]), ..toon(lk.trunk) }, set, max_distance: 1500.0, min_distance: far_pines, crowd: None });
        let bough_tex = r.add_texture(&hearth_game::anime_trees::bough_picture(256), 256, 256).unwrap();
        for k in 0..4usize {
            let places: Vec<Mat4> = pine_places.iter().skip(k).step_by(4).map(|m| *m * Mat4::from_scale(Vec3::new(1.12, 1.12, 1.18))).collect();
            if places.is_empty() {
                continue;
            }
            let t = hearth_game::anime_trees::anime_pine(k as u64 * 19 + 3);
            let set = r.add_instances(&places).unwrap();
            let bough = |c: [f32; 3], shade: [f32; 3]| Material { texture: Some(bough_tex), alpha_cutoff: 0.5, double_sided: true, ink: false, shade: Some(shade), ..toon(c) };
            let c = lk.pine.map(|v| v * (0.92 + 0.09 * k as f32));
            let dark = [c[0] * 0.42, c[1] * 0.48, c[2] * 0.62];
            let tips = if lk.northern { [0.90, 0.94, 1.0] } else { [c[0] * 1.55 + 0.02, c[1] * 1.45 + 0.02, c[2] * 1.15] };
            for (m, material) in [
                (&t.bark, Material { ink: false, shade: Some([0.62, 0.52, 0.48]), ..toon(lk.trunk) }),
                (&t.core, Material { ink: false, shade: Some([0.55, 0.65, 0.85]), ..toon([dark[0] * 0.7, dark[1] * 0.7, dark[2] * 0.7]) }),
                (&t.boughs, bough(c, [0.30, 0.42, 0.62])),
                (&t.shadow_boughs, bough(dark, [0.6, 0.7, 0.85])),
                (&t.tips, bough(tips, if lk.northern { [0.62, 0.70, 0.88] } else { [0.34, 0.46, 0.60] })),
            ] {
                instanced.push(Instanced { mesh: r.add_mesh(m).unwrap(), material, set, max_distance: far_pines, min_distance: 0.0, crowd: None });
            }
        }
    }
    if !giant_trunks.is_empty() {
        let set = r.add_instances(&giant_trunks).unwrap();
        instanced.push(Instanced { mesh: pine_t, material: Material { shade: Some([0.62, 0.52, 0.48]), ..toon(lk.trunk) }, set, max_distance: 9000.0, min_distance: near_reach, crowd: None });
    }
    if !dead_places.is_empty() {
        let set = r.add_instances(&dead_places).unwrap();
        instanced.push(Instanced { mesh: pine_t, material: Material { shade: Some([0.55, 0.45, 0.45]), ..toon(lk.trunk) }, set, max_distance: 6000.0, min_distance: near_reach, crowd: None });
    }
    if !blood_places.is_empty() {
        let set = r.add_instances(&blood_places).unwrap();
        instanced.push(Instanced { mesh: crown, material: Material { shade: Some([0.35, 0.25, 0.45]), ..toon([lk.blood[0] * 0.55, lk.blood[1] * 0.5, lk.blood[2] * 0.6]) }, set, max_distance: 9000.0, min_distance: near_reach, crowd: None });
    }
    for (i, places) in palm_places.iter().enumerate() {
        if places.is_empty() {
            continue;
        }
        let (fronds, trunk) = hearth_game::landmarks::palm(i as u64 * 17 + 3, 1.0);
        let set = r.add_instances(places).unwrap();
        instanced.push(Instanced { mesh: r.add_mesh(&fronds).unwrap(), material: Material { shade: Some([0.30, 0.42, 0.62]), double_sided: true, ..toon(lk.palm) }, set, max_distance: 9000.0, min_distance: 0.0, crowd: None });
        instanced.push(Instanced { mesh: r.add_mesh(&trunk).unwrap(), material: Material { shade: Some([0.62, 0.52, 0.48]), ..toon(lk.trunk) }, set, max_distance: 3000.0, min_distance: 0.0, crowd: None });
    }
    // near broadleaf trees: the full anime trees (bark, dark cores, painted leaf clumps)
    let leaf_tex = r.add_texture(&hearth_game::anime_trees::leaf_picture(256), 256, 256).unwrap();
    let bark_tex = r.add_texture(&hearth_game::anime_trees::bark_picture(512), 512, 512).unwrap();
    // the hedges: leafy bushes (three kinds), plain mounds far off
    if !hedges.is_empty() {
        for k in 0..3usize {
            let places: Vec<Mat4> = hedges.iter().skip(k).step_by(3).copied().collect();
            if places.is_empty() {
                continue;
            }
            let set = r.add_instances(&places).unwrap();
            let b = hearth_game::anime_trees::flower_bush(k as u64 * 13 + 5, 1.0);
            let mut mound = hearth_game::landmarks::far_crown(9 + k as u64 * 4);
            for v in &mut mound.vertices {
                v.pos = [v.pos[0] * 0.44, v.pos[1] * 0.40, v.pos[2] * 0.31];
            }
            let leaf = |c: [f32; 3], shade: [f32; 3]| Material { texture: Some(leaf_tex), alpha_cutoff: 0.5, double_sided: true, ink: false, shade: Some(shade), ..toon(c) };
            let green = lk.leaf[k % lk.leaf.len()].map(|v| v * 0.86);
            for (m, material, from, to) in [
                (&b.core, Material { ink: false, shade: Some([0.55, 0.65, 0.85]), ..toon(lk.leaf_dark) }, 0.0, 240.0),
                (&b.leaves, leaf(green, [0.18, 0.32, 0.58]), 0.0, 240.0),
                (&b.shadow_leaves, leaf(lk.leaf_dark, [0.6, 0.7, 0.85]), 0.0, 240.0),
                (&mound, Material { ink: false, ..leaf_far(green) }, 240.0, 4000.0),
            ] {
                instanced.push(Instanced { mesh: r.add_mesh(m).unwrap(), material, set, max_distance: to, min_distance: from, crowd: None });
            }
        }
    }
    let variants: Vec<[hearth_render::MeshId; 5]> = (0..6u64).map(|k| {
        let t = hearth_game::anime_trees::anime_tree(k * 31 + 7, 1.0);
        if game.is_some() {
            eprintln!("a tree: {:?} triangles", [&t.bark, &t.cores, &t.leaves, &t.flecks, &t.shadow_leaves].map(|m| m.indices.len() / 3));
        }
        [r.add_mesh(&t.bark).unwrap(), r.add_mesh(&t.cores).unwrap(), r.add_mesh(&t.leaves).unwrap(), r.add_mesh(&t.flecks).unwrap(), r.add_mesh(&t.shadow_leaves).unwrap()]
    }).collect();
    if game.is_some() {
        for k in 0..6usize {
            let places: Vec<Mat4> = trees.iter().filter(|t| !(t.pine || t.palm || t.dead || t.blood) && t.k % 6 == k).map(|t| Mat4::from_scale_rotation_translation(Vec3::splat(t.size), Quat::from_rotation_z(t.k as f32 * 1.7), t.p)).collect();
            if places.is_empty() {
                continue;
            }
            let t = hearth_game::anime_trees::middle(&hearth_game::anime_trees::anime_tree(k as u64 * 31 + 7, 1.0));
            let set = r.add_instances(&places).unwrap();
            let leaf = |c: [f32; 3], shade: [f32; 3]| Material { texture: Some(leaf_tex), alpha_cutoff: 0.5, double_sided: true, shade: Some(shade), ..toon(c) };
            for (m, material) in [
                (&t.bark, Material { texture: Some(bark_tex), shade: Some([0.62, 0.52, 0.48]), ..toon(lk.trunk) }),
                (&t.cores, Material { shade: Some([0.55, 0.65, 0.85]), ..toon(lk.leaf_dark) }),
                (&t.leaves, leaf(lk.leaf[k % 3], [0.18, 0.32, 0.58])),
                (&t.shadow_leaves, leaf(lk.leaf_dark, [0.6, 0.7, 0.85])),
            ] {
                instanced.push(Instanced { mesh: r.add_mesh(m).unwrap(), material, set, max_distance: 520.0, min_distance: near_reach, crowd: None });
            }
        }
    }
    // the water: each river in short reaches, each lake, the sea
    let mut waters = Vec::new();
    for (l, river) in land.rivers.iter().filter(|(_, r)| !r.lava) {
        let len = l.len();
        let mut s = 0.0;
        while s < len {
            // (short reaches where it runs steep, each sloping with it)
            let steep = (river.level_at(l, s) - river.level_at(l, (s + 240.0).min(len))).abs();
            let s1 = (s + if steep > 0.4 { 60.0 } else { 240.0 }).min(len);
            let (a, _) = l.at(s);
            let (b, _) = l.at(s1);
            let t = s / len;
            let hw = (river.width[0] + (river.width[1] - river.width[0]) * t) * FT / 2.0 * 1.3 + 6.0;
            let (lo, hi) = ([a[0].min(b[0]) - hw, a[1].min(b[1]) - hw], [a[0].max(b[0]) + hw, a[1].max(b[1]) + hw]);
            let (_, dir) = l.at((s + s1) / 2.0);
            let c = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
            let (la, lb) = (river.level_at(l, s), river.level_at(l, s1));
            let run = [b[0] - a[0], b[1] - a[1]];
            let run2 = (run[0] * run[0] + run[1] * run[1]).max(1e-6);
            let tilt = [(lb - la) * run[0] / run2, (lb - la) * run[1] / run2];
            let here = la + (c[0] - a[0]) * tilt[0] + (c[1] - a[1]) * tilt[1];
            let quick = 0.6 + ((la - lb).abs() / run2.sqrt() * 60.0).min(1.8);
            waters.push(Water { center: Vec3::new(c[0] as f32, c[1] as f32, (here - Land::drop(c[0], c[1])) as f32), tilt: tilt.map(|v| v as f32), size: [(hi[0] - lo[0]) as f32, (hi[1] - lo[1]) as f32], color: lk.water, absorb: lk.absorb, flow: [(dir[0] * quick) as f32, (dir[1] * quick) as f32], ripples: 0.8, ripple_size: 1.6, reflections: 0.8, foam: 0.7, planar: true, ..Water::default() });
            s = s1;
        }
    }
    for (pts, _) in &land.streams {
        // the streams: a ribbon just over each one's bed, following it down
        let mut m = MeshData::default();
        let mut along = 0.0f64;
        for (i, q) in pts.iter().enumerate() {
            let nx = pts[(i + 1).min(pts.len() - 1)];
            let pv = pts[i.saturating_sub(1)];
            let (dx, dy) = (nx[0] - pv[0], nx[1] - pv[1]);
            let l = (dx * dx + dy * dy).sqrt().max(1e-6);
            let side = [-dy / l, dx / l];
            if i > 0 {
                along += ((q[0] - pv[0]).powi(2) + (q[1] - pv[1]).powi(2)).sqrt().min(8.0);
            }
            for a in 0..=4 {
                let f = (a as f64 / 4.0 - 0.5) * 2.0 * 3.4;
                let (x, y) = (q[0] + side[0] * f, q[1] + side[1] * f);
                m.vertices.push(Vertex { pos: [x as f32, y as f32, (q[2] + 0.35 - Land::drop(x, y)) as f32], normal: [0.0, 0.0, 1.0], uv: [along as f32, f as f32] });
            }
            if i > 0 {
                let (p0, p1) = (((i - 1) * 5) as u32, (i * 5) as u32);
                for a in 0..4u32 {
                    m.indices.extend([p0 + a, p1 + a, p1 + a + 1, p0 + a, p1 + a + 1, p0 + a + 1]);
                }
            }
        }
        let mat = r.stream_material(lk.water).expect("the stream look");
        objs.push(Object { mesh: r.add_mesh(&m).unwrap(), transform: Mat4::IDENTITY, material: mat });
    }
    for (c, r, level) in &land.pools {
        waters.push(Water { center: Vec3::new(c[0] as f32, c[1] as f32, (level - Land::drop(c[0], c[1])) as f32), size: [(*r * 7.0) as f32, (*r * 7.0) as f32], color: lk.water, absorb: lk.absorb, reflections: 0.8, ripples: 1.2, ripple_size: 0.5, foam: 0.9, ..Water::default() });
    }
    for (sh, lake) in land.lakes.iter().filter(|(_, l)| !l.lava) {
        let (lo, hi) = (sh.line.lo, sh.line.hi);
        let c = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
        waters.push(Water { center: Vec3::new(c[0] as f32, c[1] as f32, (lake.level * FT - Land::drop(c[0], c[1])) as f32), size: [(hi[0] - lo[0]) as f32 + 40.0, (hi[1] - lo[1]) as f32 + 40.0], color: lk.water, absorb: lk.absorb, reflections: 0.9, ripples: 0.6, foam: 0.9, planar: true, ..Water::default() });
    }
    for (sh, m) in &land.marshes {
        let (lo, hi) = (sh.line.lo, sh.line.hi);
        let c = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
        waters.push(Water { center: Vec3::new(c[0] as f32, c[1] as f32, (m.level * FT - Land::drop(c[0], c[1])) as f32), size: [(hi[0] - lo[0]) as f32 + 700.0, (hi[1] - lo[1]) as f32 + 700.0], color: [0.11, 0.12, 0.06], absorb: [0.30, 0.24, 0.34], reflections: 0.85, ripples: 0.3, ripple_size: 0.8, foam: 0.0, ..Water::default() });
    }
    for (c, r) in &fountains {
        waters.push(Water { center: *c, size: [r * 1.5, r * 1.5], color: [0.02, 0.10, 0.12], absorb: [0.6, 0.15, 0.1], reflections: 0.8, ripples: 1.2, ripple_size: 0.4, foam: 0.0, ..Water::default() });
    }
    if let Some(c) = land.coast.as_ref().map(|c| &c.1).or(land.islands.first().map(|c| &c.1)) {
        let (color, absorb) = if lk.tropical { (lk.water, lk.absorb) } else { ([0.01, 0.07, 0.14], [0.45, 0.08, 0.05]) };
        waters.push(Water { center: Vec3::new(0.0, 0.0, (c.level * FT) as f32), size: [400_000.0, 400_000.0], color, absorb, reflections: 0.9, foam: 0.9, ocean: Some(hearth_render::Ocean { height: 0.6, round: R_M as f32, ..Default::default() }), ..Water::default() });
    } else if land.f.lift_far.iter().flatten().any(|h| *h < -land.f.base - 30.0) {
        // a sea seen from the hills, off past the square
        waters.push(Water { center: Vec3::new(0.0, 0.0, (-land.f.base * FT) as f32), size: [600_000.0, 600_000.0], color: [0.01, 0.07, 0.14], absorb: [0.45, 0.08, 0.05], reflections: 0.9, foam: 0.0, ocean: Some(hearth_render::Ocean { height: 0.6, round: R_M as f32, ..Default::default() }), ..Water::default() });
    }

    // (a wide sheet lies along the planet's curve, as the land under it does)
    for w in waters.iter_mut().filter(|w| w.ocean.is_none()) {
        w.tilt = [w.tilt[0] - (w.center.x as f64 / R_M) as f32, w.tilt[1] - (w.center.y as f64 / R_M) as f32];
    }

    // lava: molten rock over the channels and lakes (the shared lava look: drifting crust plates, bright cracks), and
    // lamps along it so it lights the rock round it. The rivers' surface runs its uv along the flow, so it moves
    // downstream; the lakes only churn.
    let mut lights: Vec<hearth_render::PointLight> = lamps.iter().map(|p| hearth_render::PointLight { position: *p, color: [1.0, 0.66, 0.30], intensity: 26.0, range: 16.0, spot: None, shadows: false, size: 0.3, along: Vec3::ZERO, across: Vec3::ZERO }).collect();
    // (a lantern by a door: a soft pool of light at night, hardly any by day)
    let glow = if land.f.time == "day" { 0.8 } else { 5.0 };
    lights.extend(lanterns.iter().map(|p| hearth_render::PointLight { position: *p, color: [1.0, 0.64, 0.28], intensity: glow, range: 7.5, spot: None, shadows: false, size: 0.2, along: Vec3::ZERO, across: Vec3::ZERO }));
    lights.extend(stall_lights.iter().map(|p| hearth_render::PointLight { position: *p, color: [1.0, 0.62, 0.26], intensity: 5.0, range: 6.5, spot: None, shadows: false, size: 0.12, along: Vec3::ZERO, across: Vec3::ZERO }));
    {
        let mut rivers_m = MeshData::default();
        let mut lakes_m = MeshData::default();
        let add = |m: &mut MeshData, lo: [f64; 2], hi: [f64; 2], level: f64, inside: &dyn Fn(f64, f64) -> bool, uv: &dyn Fn(f64, f64) -> [f32; 2], lights: &mut Vec<hearth_render::PointLight>| {
            let cell = 6.0;
            let (nx, ny) = (((hi[0] - lo[0]) / cell).ceil() as usize + 1, ((hi[1] - lo[1]) / cell).ceil() as usize + 1);
            for j in 0..ny {
                for i in 0..nx {
                    let (x, y) = (lo[0] + i as f64 * cell, lo[1] + j as f64 * cell);
                    if !inside(x + cell / 2.0, y + cell / 2.0) || land.height(x + cell / 2.0, y + cell / 2.0) > level + 0.5 {
                        continue;
                    }
                    let base = m.vertices.len() as u32;
                    for (dx, dy) in [(0.0, 0.0), (cell, 0.0), (cell, cell), (0.0, cell)] {
                        let (px, py) = (x + dx, y + dy);
                        m.vertices.push(Vertex { pos: [px as f32, py as f32, (level - Land::drop(px, py)) as f32], normal: [0.0, 0.0, 1.0], uv: uv(px, py) });
                    }
                    m.indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
                    if (i % 22 == 0) && (j % 22 == 0) {
                        lights.push(hearth_render::PointLight { position: Vec3::new(x as f32, y as f32, (level - Land::drop(x, y)) as f32 + 12.0), color: [1.0, 0.42, 0.14], intensity: 220.0, range: 260.0, spot: None, shadows: false, size: 30.0, along: Vec3::ZERO, across: Vec3::ZERO });
                    }
                }
            }
        };
        // a lava river: a ribbon along its line, cross-section by cross-section, reaching well under the gorge's walls
        // so its edge is wherever the rock rises out of it (a smooth shore, not the cells' steps); uv is metres along
        // the flow and across it. Lamps sit along both banks, just above the lava, so the walls glow with its heat.
        for (l, river) in land.rivers.iter().filter(|(_, r)| r.lava) {
            let len = l.len();
            let across = 8usize;
            let mut s = 0.0;
            let mut row = 0usize;
            loop {
                let t = (s / len.max(1.0)).min(1.0);
                let hw = (river.width[0] + (river.width[1] - river.width[0]) * t) * FT / 2.0;
                let (p, dir) = l.at(s);
                let level = river.level_at(l, s);
                let left = [-dir[1], dir[0]];
                let base = rivers_m.vertices.len() as u32;
                for k in 0..=across {
                    let a = (k as f64 / across as f64 * 2.0 - 1.0) * hw * 1.45;
                    let (x, y) = (p[0] + left[0] * a, p[1] + left[1] * a);
                    rivers_m.vertices.push(Vertex { pos: [x as f32, y as f32, (level - Land::drop(x, y)) as f32], normal: [0.0, 0.0, 1.0], uv: [s as f32, a as f32] });
                }
                if row > 0 {
                    let prev = base - (across as u32 + 1);
                    for k in 0..across as u32 {
                        rivers_m.indices.extend([prev + k, base + k, base + k + 1, prev + k, base + k + 1, prev + k + 1]);
                    }
                }
                row += 1;
                if s >= len {
                    break;
                }
                s = (s + 4.0).min(len);
            }
        }
        for (sh, lake) in land.lakes.iter().filter(|(_, l)| l.lava) {
            add(&mut lakes_m, sh.line.lo, sh.line.hi, lake.level * FT, &|x, y| sh.sdist(x, y) > -6.0, &|x, y| [x as f32, y as f32], &mut lights);
        }
        let glow = lk.lava;
        if !rivers_m.indices.is_empty() {
            let m = r.lava_material(hearth_render::looks::Lava { glow, flow: 0.35, plate: 1.8, heat: 0.4 }).expect("the lava look");
            objs.push(Object { mesh: r.add_mesh(&rivers_m).unwrap(), transform: Mat4::IDENTITY, material: m });
        }
        if !lakes_m.indices.is_empty() {
            let m = r.lava_material(hearth_render::looks::Lava { glow, flow: 0.0, plate: 7.0, heat: 0.4 }).expect("the lava look");
            objs.push(Object { mesh: r.add_mesh(&lakes_m).unwrap(), transform: Mat4::IDENTITY, material: m });
        }
        eprintln!("{} lava lamps", lights.len());
    }

    // Falls, built in layers as a real tall fall looks, drawn in clean anime tones: its stream (or a lavafall's vent)
    // running through a notch in the rim, a broad core arcing out over the lip, looser strands in front that leave
    // the lip faster and so fall further out, parting from it and spreading as they drop; where it lands, white water
    // (or a bright spreading pool) and around it mist (or sparks and smoke); wet dark rock beside a waterfall.
    struct Mist {
        at: Vec3,
        radius: f32,
        height: f32,
        lava: bool,
        /// Out from the rock.
        out: Vec3,
        /// The lip, the fall's half width, how far out its water is at the lip and how far further out each metre
        /// down (for the spray falling with it).
        lip: Vec3,
        width: f32,
        lip_out: f32,
        lean: f32,
    }
    let mut mists: Vec<Mist> = Vec::new();
    // the waterfalls are real water: poured over the lip, falling, landing in their pool (or the lake or sea below)
    struct RealFall {
        fall: hearth_game::flow::Fall,
        pool: Option<hearth_game::flow::Pool>,
        /// Which of the scene's waters it lands in, and that water's own height.
        water: Option<usize>,
        rate: f32,
        size: f32,
        /// The rock round it: a fine grid of heights (corner, cell, cells across).
        rock: (Vec<f32>, [f32; 2], f32, usize),
    }
    let rock_at = |g: &(Vec<f32>, [f32; 2], f32, usize), x: f32, y: f32| -> f32 {
        let (u, v) = (((x - g.1[0]) / g.2).clamp(0.0, g.3 as f32 - 1.001), ((y - g.1[1]) / g.2).clamp(0.0, g.3 as f32 - 1.001));
        let (i, j) = (u as usize, v as usize);
        let (a, b) = (u - i as f32, v - j as f32);
        let q = |i: usize, j: usize| g.0[j * g.3 + i];
        (q(i, j) * (1.0 - a) + q(i + 1, j) * a) * (1.0 - b) + (q(i, j + 1) * (1.0 - a) + q(i + 1, j + 1) * a) * b
    };
    let mut real_falls: Vec<RealFall> = Vec::new();
    for (tall, sheet) in stock::falls(&stock, &built.stood) {
        let material = r.falls_material(hearth_render::looks::Falls { speed: 5.0, white: 0.55, height: tall }).expect("the falls look");
        objs.push(Object { mesh: r.add_mesh(&sheet).unwrap(), transform: Mat4::IDENTITY, material });
    }
    let decals: Vec<hearth_render::Decal> = Vec::new();
    for (k, fall) in land.f.falls.iter().enumerate() {
        let Some(n) = land.notches.iter().find(|n| n.fall == k) else { continue };
        let dir = [-n.back[0], -n.back[1]];
        let side = [-dir[1], dir[0]];
        let hw = fall.width * FT / 2.0;
        let foot = n.landing;
        // (a lavafall into a lava lake lands on the lava's surface, not the lake's bed under it)
        let lava_below = if fall.lava { land.lakes.iter().filter(|(_, l)| l.lava).find(|(sh, _)| sh.sdist(foot[0], foot[1]) > -8.0).map(|(_, l)| l.level * FT) } else { None };
        let below = lava_below.or(land.water_level_near(foot[0], foot[1])).unwrap_or(land.height(foot[0], foot[1]));
        let top = n.level - 0.3;
        let drop = (top - below).max(2.0);
        let ground_at = |x: f64, y: f64| -> f64 { (gz(x, y) as f64).max(mz(x, y) as f64) + Land::drop(x, y) };
        // a strand: from `back` metres up its stream, over the lip and down; `lat` across (start, end), `w` its half
        // width (start, end), `v0` how fast it leaves the lip (faster falls further out), `clear` how far it keeps off
        // the rock
        let mut sheet = MeshData::default();
        let add_strand = |m: &mut MeshData, kk: u32, back: f64, lat: (f64, f64), w: (f64, f64), v0: f64, clear: f64| -> [f64; 3] {
            let across = 6usize;
            let mut rows: Vec<(f64, [f64; 2], f64, f64)> = Vec::new(); // (uv down, centre, z, half width)
            // the stream above the lip, in its channel
            let mut u = back;
            while u > 0.0 {
                let c = [n.lip[0] - dir[0] * u, n.lip[1] - dir[1] * u];
                rows.push((-u, c, top - Land::drop(c[0], c[1]), w.0 * (0.85 + 0.15 * (1.0 - u / back.max(1.0)))));
                u -= 2.0;
            }
            // over the lip and down, row by row of drop
            let mut dz = 0.0f64;
            let mut out_max = 0.0f64;
            let mut path = 0.0f64;
            let mut prev: Option<[f64; 3]> = None;
            loop {
                let f = (dz / drop).clamp(0.0, 1.0);
                let tt = (2.0 * dz / 9.81).sqrt();
                let mut out = (v0 * tt).max(out_max);
                // each strand wanders a little from side to side and pinches and swells as it falls
                let ph = kk as f64 * 2.39 + k as f64;
                // (wandering far enough to cross its neighbours: strands part and rejoin on the way down)
                let l = lat.0 + (lat.1 - lat.0) * f.powf(0.8) + hw * 0.3 * f.sqrt() * ((dz * 0.019 + ph).sin() * 0.7 + (dz * 0.047 + ph * 2.3).sin() * 0.3);
                // a single sheet over the lip, narrowing to its own strand below it, then spreading as it frays
                let merge = 1.0 + 0.7 * (1.0 - (dz / 25.0).min(1.0));
                let ww = (w.0 + (w.1 - w.0) * f) * merge * (1.0 + 0.25 * f * (dz * 0.037 + ph * 1.7).sin());
                let z = top - dz;
                // keep off the rock: pushed out where the cliff leans out under it (its middle and both edges)
                let mut landed = false;
                for _ in 0..200 {
                    let c = [n.lip[0] + dir[0] * out + side[0] * l, n.lip[1] + dir[1] * out + side[1] * l];
                    let worst = [-1.0, 0.0, 1.0].iter().map(|e| ground_at(c[0] + side[0] * ww * e, c[1] + side[1] * ww * e)).fold(f64::MIN, f64::max);
                    if worst <= z - clear || dz < 0.5 {
                        break;
                    }
                    // near its foot it meets the ground there rather than sliding out over it
                    if f > 0.8 {
                        landed = true;
                        break;
                    }
                    out += 0.5;
                }
                out_max = out;
                let c = [n.lip[0] + dir[0] * out + side[0] * l, n.lip[1] + dir[1] * out + side[1] * l];
                let zz = z - Land::drop(c[0], c[1]);
                if let Some(p) = prev {
                    path += ((c[0] - p[0]).powi(2) + (c[1] - p[1]).powi(2) + (zz - p[2]).powi(2)).sqrt();
                }
                prev = Some([c[0], c[1], zz]);
                rows.push((path, c, zz, ww));
                if landed {
                    // it meets the rock's foot above the pool: from there it runs on down over the rock, close to it,
                    // to the water (not stopping short, which left a hole through the fall to the rock)
                    let mut o = out;
                    let mut cz = zz;
                    let mut cc = c;
                    let mut pth = path;
                    for _ in 0..80 {
                        o += 0.8;
                        let c2 = [n.lip[0] + dir[0] * o + side[0] * l, n.lip[1] + dir[1] * o + side[1] * l];
                        let g = ground_at(c2[0], c2[1]) + 0.5;
                        let z2 = (g - Land::drop(c2[0], c2[1])).min(cz - 0.05);
                        pth += ((c2[0] - cc[0]).powi(2) + (c2[1] - cc[1]).powi(2) + (z2 - cz).powi(2)).sqrt();
                        rows.push((pth, c2, z2, ww * 1.05));
                        cc = c2;
                        cz = z2;
                        if g <= below + 0.6 {
                            break;
                        }
                    }
                    let _ = (cc, cz, pth);
                }
                if landed {
                    // its end tapers to a point a little lower down, not a straight cut across
                    let (lp, lc, lz, lw) = *rows.last().unwrap();
                    for (j, shrink) in [0.6, 0.3, 0.06].iter().enumerate() {
                        let d = (j + 1) as f64 * 1.2;
                        let c2 = [lc[0] + dir[0] * 0.3 * d, lc[1] + dir[1] * 0.3 * d];
                        rows.push((lp + d, c2, lz - d * 0.5, lw * shrink));
                    }
                    break;
                }
                if dz >= drop {
                    // (into the pool: its end is hidden in the white water there)
                    break;
                }
                dz = (dz + if dz < 2.0 { 0.25 } else if dz < 10.0 { 1.0 } else { 3.0 }).min(drop);
            }
            let base = m.vertices.len() as u32;
            for (r, &(down, c, z, ww)) in rows.iter().enumerate() {
                for a in 0..=across {
                    let fa = a as f64 / across as f64 * 2.0 - 1.0;
                    let (x, y) = (c[0] + side[0] * fa * ww, c[1] + side[1] * fa * ww);
                    m.vertices.push(Vertex { pos: [x as f32, y as f32, z as f32], normal: [dir[0] as f32, dir[1] as f32, 0.4], uv: [down as f32, hearth_render::looks::falls_uv(fa as f32, kk)] });
                }
                if r > 0 {
                    let (p0, p1) = (base + ((r - 1) * (across + 1)) as u32, base + (r * (across + 1)) as u32);
                    for a in 0..across as u32 {
                        m.indices.extend([p0 + a, p1 + a, p1 + a + 1, p0 + a, p1 + a + 1, p0 + a + 1]);
                    }
                }
            }
            let last = rows.last().unwrap();
            [last.1[0], last.1[1], last.2]
        };
        let h = |i: u32, s: u32| hash(k as i64 * 31 + i as i64, s as i64, 777) as f64;
        if !fall.lava {
            let lip = Vec3::new(n.lip[0] as f32, n.lip[1] as f32, (top - Land::drop(n.lip[0], n.lip[1])) as f32);
            let foot_z = (below - Land::drop(foot[0], foot[1])) as f32;
            // its stream above, running to the lip in its channel
            let mut m = MeshData::default();
            let (len, cols) = (n.len.min(110.0), 6usize);
            let rows = (len / 2.0) as usize;
            for i in 0..=rows {
                let u = len * (1.0 - i as f64 / rows as f64);
                for a in 0..=cols {
                    let f = a as f64 / cols as f64 * 2.0 - 1.0;
                    let w = n.hw * 1.15;
                    let (x, y) = (n.lip[0] - dir[0] * u + side[0] * f * w, n.lip[1] - dir[1] * u + side[1] * f * w);
                    m.vertices.push(Vertex { pos: [x as f32, y as f32, (top - Land::drop(x, y)) as f32], normal: [0.0, 0.0, 1.0], uv: [(len - u) as f32, (f * 2.4) as f32] });
                }
                if i > 0 {
                    let (p0, p1) = (((i - 1) * (cols + 1)) as u32, (i * (cols + 1)) as u32);
                    for a in 0..cols as u32 {
                        m.indices.extend([p0 + a, p1 + a, p1 + a + 1, p0 + a, p1 + a + 1, p0 + a + 1]);
                    }
                }
            }
            let mat = r.stream_material(lk.water).expect("the stream look");
            objs.push(Object { mesh: r.add_mesh(&m).unwrap(), transform: Mat4::IDENTITY, material: mat });
            // the rock from behind the lip to well past where it lands
            let mid = [(n.lip[0] + foot[0]) / 2.0, (n.lip[1] + foot[1]) / 2.0];
            let reach = ((n.lip[0] - foot[0]).powi(2) + (n.lip[1] - foot[1]).powi(2)).sqrt() / 2.0 + hw * 3.0 + 45.0;
            let cells = ((reach * 2.0 / 0.8) as usize).min(420);
            let cell = reach * 2.0 / (cells - 1) as f64;
            let grid: Vec<f32> = (0..cells * cells).map(|k| { let (x, y) = (mid[0] - reach + (k % cells) as f64 * cell, mid[1] - reach + (k / cells) as f64 * cell); gz(x, y).max(mz(x, y)) }).collect();
            let rock = (grid, [(mid[0] - reach) as f32, (mid[1] - reach) as f32], cell as f32, cells);
            // what it lands in
            let pool = land.pools.iter().find(|q| ((q.0[0] - foot[0]).powi(2) + (q.0[1] - foot[1]).powi(2)).sqrt() < q.1 * 1.2);
            let water = waters.iter().enumerate().filter(|(_, w)| (w.center.z - foot_z).abs() < 3.0 && (w.center.x as f64 - foot[0]).abs() < w.size[0] as f64 / 2.0 && (w.center.y as f64 - foot[1]).abs() < w.size[1] as f64 / 2.0).min_by(|a, b| a.1.size[0].total_cmp(&b.1.size[0])).map(|(k, _)| k);
            let (middle, size) = pool.map(|q| ([q.0[0] as f32, q.0[1] as f32], q.1 as f32 * 7.0)).unwrap_or(([(foot[0] + dir[0] * hw) as f32, (foot[1] + dir[1] * hw) as f32], (hw * 9.0).max(90.0) as f32));
            let level = water.map(|k| waters[k].center.z).unwrap_or(foot_z);
            let mut sim = hearth_game::flow::Pool::new(middle.into(), size, if pool.is_some() { 224 } else { 128 }, |x, y| gz(x as f64, y as f64).max(mz(x as f64, y as f64)), level);
            if pool.is_none() {
                sim.beyond = Some(level);
            }
            // (about as much as its pool's stream carries away at the pool's own level)
            let rate = (hw * 2.0 * 0.24) as f32;
            let mut f = hearth_game::flow::Fall::new(lip, Vec3::new(dir[0] as f32, dir[1] as f32, 0.0), n.hw as f32 * 0.9, rate);
            // STILL=n: as after a storm, n times the water
            f.rate *= std::env::var("STILL").ok().and_then(|x| x.parse::<f32>().ok()).unwrap_or(1.0);
            f.wind = Vec3::new(dir[0] as f32 * 1.6 + side[0] as f32, dir[1] as f32 * 1.6 + side[1] as f32, 0.0);
            f.parcels = (hw as f32 * 170.0).clamp(1500.0, 4200.0);
            let mut real = RealFall { fall: f, pool: Some(sim), water, rate, size: (hw as f32 * 0.085).clamp(0.6, 1.9), rock };
            // already pouring when the scene opens
            for _ in 0..((2.0 * drop / 9.81).sqrt() * 40.0 * 2.0 + 500.0) as usize {
                let g = &real.rock;
                real.fall.step(1.0 / 40.0, &|x, y| rock_at(g, x, y), real.pool.as_mut());
            }
            eprintln!("fall {}: {:.0} ft, real water: {} parcels in the air, {:.0} gallons a second, its pool at {:+.1} ft", fall.name, drop / FT, real.fall.count(), rate * 264.2, real.pool.as_ref().and_then(|p| p.level()).map_or(0.0, |l| (l - level) / FT as f32));
            real_falls.push(real);
        }
        let landing = if !fall.lava {
            [foot[0], foot[1], below]
        } else if fall.lava {
            // a few thick ropes: they hang close to the rock, sag and draw together as they go down
            // (spread across the whole vent, overlapping: ropes merge and part again as they sag)
            let core = add_strand(&mut sheet, 0, 60.0, (0.0, 0.0), (hw * 0.6, hw * 0.85), 0.7, 1.2);
            for i in 1..=6u32 {
                let l0 = hw * (-0.85 + 1.7 * (i as f64 - 1.0) / 5.0) + hw * 0.12 * (h(i, 1) - 0.5);
                let w0 = hw * (0.18 + 0.14 * h(i, 2));
                add_strand(&mut sheet, i, 40.0, (l0, l0 * 1.15 + hw * 0.3 * (h(i, 4) - 0.5)), (w0, w0 * 1.7), 0.9 + 0.6 * h(i, 3), 1.6);
            }
            core
        } else {
            // a broad core, then strands in front leaving the lip faster: they part from it and spread as they fall
            // (every strand starts inside the notch, so it pours over the lip; a tall fall flares only a little: it
            // breaks up into veils and spray instead)
            // (a narrow core behind, and a dozen strands spread evenly over the notch's width in front of it)
            let core = add_strand(&mut sheet, 0, 70.0, (0.0, 0.0), (hw * 0.4, hw * 0.45), 1.8, 2.0);
            for i in 1..=12u32 {
                let e = (i as f64 - 0.5 + 0.6 * (h(i, 1) - 0.5)) / 12.0;
                let l0 = n.hw * 0.9 * (-1.0 + 2.0 * e);
                // (the outer ones thinner, straying further out as they fall: the fall's edge frays)
                let outer = (2.0 * e - 1.0).abs();
                let w0 = hw * (0.07 + 0.05 * h(i, 2)) * (1.0 - 0.4 * outer);
                add_strand(&mut sheet, i, 30.0, (l0, l0 * (1.5 + 0.6 * outer) + hw * 0.3 * (h(i, 4) - 0.5)), (w0, w0 * 1.5), 2.0 + 1.6 * h(i, 3), 2.0);
            }
            core
        };
        let mat = if fall.lava {
            r.lavafall_material(hearth_render::looks::Lava { glow: lk.lava, flow: 2.2, plate: 1.0, heat: 0.7 }, drop as f32).expect("the lavafall look")
        } else {
            r.falls_material(hearth_render::looks::Falls { speed: 9.0, white: 0.7, height: drop as f32 }).expect("the falls look")
        };
        eprintln!("fall {}: {:.0} ft from its lip at ({:.0}, {:.0}) to ({:.0}, {:.0}), {} triangles", fall.name, drop / FT, n.lip[0] / FT, n.lip[1] / FT, landing[0] / FT, landing[1] / FT, sheet.indices.len() / 3);
        if fall.lava {
            objs.push(Object { mesh: r.add_mesh(&sheet).unwrap(), transform: Mat4::IDENTITY, material: mat });
        }
        // a lavafall's vent: its channel full of lava up to the lip, and its glow lighting the notch's walls
        if fall.lava {
            let p = [n.lip[0] - dir[0] * 6.0, n.lip[1] - dir[1] * 6.0];
            lights.push(hearth_render::PointLight { position: Vec3::new(p[0] as f32, p[1] as f32, (top - Land::drop(p[0], p[1])) as f32 + 6.0), color: [1.0, 0.45, 0.15], intensity: 320.0, range: 140.0, spot: None, shadows: false, size: 20.0, along: Vec3::ZERO, across: Vec3::ZERO });
            let mut vent = MeshData::default();
            let (len, across) = (n.len.min(70.0), 6usize);
            let mut row = 0u32;
            let mut u = len;
            loop {
                let c = [n.lip[0] - dir[0] * u, n.lip[1] - dir[1] * u];
                for a in 0..=across {
                    let fa = a as f64 / across as f64 * 2.0 - 1.0;
                    let (x, y) = (c[0] + side[0] * fa * n.hw * 1.05, c[1] + side[1] * fa * n.hw * 1.05);
                    vent.vertices.push(Vertex { pos: [x as f32, y as f32, (top - Land::drop(x, y)) as f32], normal: [0.0, 0.0, 1.0], uv: [(len - u) as f32, (fa * n.hw) as f32] });
                }
                if row > 0 {
                    let (p0, p1) = ((row - 1) * (across as u32 + 1), row * (across as u32 + 1));
                    for a in 0..across as u32 {
                        vent.indices.extend([p0 + a, p1 + a, p1 + a + 1, p0 + a, p1 + a + 1, p0 + a + 1]);
                    }
                }
                row += 1;
                if u <= 0.0 {
                    break;
                }
                u = (u - 2.0).max(0.0);
            }
            let m = r.lava_material(hearth_render::looks::Lava { glow: lk.lava, flow: 1.2, plate: 0.5, heat: 0.95 }).expect("the lava look");
            objs.push(Object { mesh: r.add_mesh(&vent).unwrap(), transform: Mat4::IDENTITY, material: m });
        }
        // where it lands
        let radius = if fall.lava { hw * 2.2 } else { land.pools.iter().find(|p| ((p.0[0] - landing[0]).powi(2) + (p.0[1] - landing[1]).powi(2)).sqrt() < p.1).map(|p| p.1 * 0.95).unwrap_or(hw * 2.6) };
        let mut disc = MeshData::default();
        let (rings, spokes) = (14usize, 56usize);
        let zc = (below - Land::drop(landing[0], landing[1])) as f32 + if fall.lava { 0.12 } else { 0.18 };
        for i in 0..=rings {
            let rr = radius * (i as f64 / rings as f64).powf(1.3);
            for j in 0..=spokes {
                let ang = j as f64 / spokes as f64 * std::f64::consts::TAU;
                let (x, y) = (landing[0] + ang.cos() * rr, landing[1] + ang.sin() * rr);
                disc.vertices.push(Vertex { pos: [x as f32, y as f32, zc], normal: [0.0, 0.0, 1.0], uv: [rr as f32, (ang * radius) as f32] });
            }
        }
        for i in 0..rings as u32 {
            for j in 0..spokes as u32 {
                let a0 = i * (spokes as u32 + 1) + j;
                let a1 = a0 + spokes as u32 + 1;
                disc.indices.extend([a0, a1, a1 + 1, a0, a1 + 1, a0 + 1]);
            }
        }
        let sm = r.splash_material(if fall.lava { Some(lk.lava) } else { None }, radius as f32).expect("the splash look");
        if fall.lava {
            objs.push(Object { mesh: r.add_mesh(&disc).unwrap(), transform: Mat4::IDENTITY, material: sm });
        }
        if !fall.lava {
            // the rock beside and behind it dark and wet with its spray: a thin layer just in front of the face
            let reach = hw * 4.5;
            let (cols, mut rows) = (28usize, 0u32);
            let mut wet = MeshData::default();
            let mut zz = top - 1.0;
            loop {
                for a in 0..=cols {
                    let lat = (a as f64 / cols as f64 * 2.0 - 1.0) * reach;
                    let b = [n.lip[0] + side[0] * lat, n.lip[1] + side[1] * lat];
                    // the face at this height: back from in front of it until the rock rises above
                    let mut o = 60.0;
                    while o > -20.0 && ground_at(b[0] + dir[0] * o, b[1] + dir[1] * o) < zz {
                        o -= 0.25;
                    }
                    let o = o + 2.5;
                    let (x, y) = (b[0] + dir[0] * o, b[1] + dir[1] * o);
                    wet.vertices.push(Vertex { pos: [x as f32, y as f32, (zz - Land::drop(x, y)) as f32], normal: [dir[0] as f32, dir[1] as f32, 0.0], uv: [lat as f32, (top - zz) as f32] });
                }
                if rows > 0 {
                    let (p0, p1) = ((rows - 1) * (cols as u32 + 1), rows * (cols as u32 + 1));
                    for a in 0..cols as u32 {
                        wet.indices.extend([p0 + a, p1 + a, p1 + a + 1, p0 + a, p1 + a + 1, p0 + a + 1]);
                    }
                }
                rows += 1;
                if zz <= below + 1.0 {
                    break;
                }
                zz = (zz - 3.0).max(below + 1.0);
            }
            let m = r.wet_rock_material(reach as f32, (top - below) as f32).expect("the wet rock look");
            objs.push(Object { mesh: r.add_mesh(&wet).unwrap(), transform: Mat4::IDENTITY, material: m });
        }
        if fall.lava {
            mists.push(Mist { at: Vec3::new(landing[0] as f32, landing[1] as f32, zc), radius: radius as f32, height: drop as f32, lava: fall.lava, out: Vec3::new(dir[0] as f32, dir[1] as f32, 0.0), lip: Vec3::new(n.lip[0] as f32, n.lip[1] as f32, (top - Land::drop(n.lip[0], n.lip[1])) as f32), width: hw as f32, lip_out: 1.0, lean: (((landing[0] - n.lip[0]).powi(2) + (landing[1] - n.lip[1]).powi(2)).sqrt() / drop) as f32 });
        }
    }
    // boulders round the waterfalls' pools, a few in them
    if !land.pools.is_empty() {
        let mut rock = hearth_render::shapes::sphere(7, 12);
        for v in rock.vertices.iter_mut() {
            let p = Vec3::from(v.pos);
            let bump = 1.0 + (fbm(p.x as f64 * 1.7 + 3.0, p.y as f64 * 1.7 + p.z as f64, 471, 2) as f32 - 0.5) * 0.5;
            v.pos = (p * bump * Vec3::new(1.0, 1.0, 0.7)).to_array();
        }
        let rock_id = r.add_mesh(&rock).unwrap();
        for (pi, &(c, pr, level)) in land.pools.iter().enumerate() {
            let col = ground.far_colour(c[0] + pr * 3.0, c[1]);
            let col = if col[0] > 1.5 { [col[0] / 255.0, col[1] / 255.0, col[2] / 255.0] } else { col };
            let mat = Material { shade: Some([0.55, 0.55, 0.7]), ..toon([col[0] * 0.55, col[1] * 0.5, col[2] * 0.48]) };
            // (wet: darker, with a sheen)
            let wet_mat = Material { shade: Some([0.5, 0.52, 0.7]), roughness: 0.35, ..toon([col[0] * 0.3, col[1] * 0.28, col[2] * 0.27]) };
            for i in 0..16u32 {
                let hh = |s: u32| hash(pi as i64 * 101 + i as i64, s as i64, 991) as f64;
                let inside = i >= 12;
                let ang = hh(1) * std::f64::consts::TAU;
                let rr = if inside { pr * (0.25 + 0.4 * hh(2)) } else { pr * (0.92 + 0.35 * hh(2)) };
                let (x, y) = (c[0] + ang.cos() * rr, c[1] + ang.sin() * rr);
                let size = (if inside { 1.2 + 1.8 * hh(3) } else { 1.0 + 3.2 * hh(3) }) as f32;
                let z = if inside { (level - Land::drop(x, y)) as f32 - size * 0.45 } else { mz(x, y) - size * 0.3 };
                let t = Mat4::from_scale_rotation_translation(Vec3::new(size * (0.8 + 0.5 * hh(4) as f32), size, size * (0.7 + 0.3 * hh(5) as f32)), Quat::from_rotation_z(hh(6) as f32 * 6.3), Vec3::new(x as f32, y as f32, z));
                objs.push(Object { mesh: rock_id, transform: t, material: if inside || hh(7) < 0.6 { wet_mat.clone() } else { mat.clone() } });
            }
        }
    }

    // mist drifting up and away from where a waterfall lands, a fine white spray at its foot; sparks thrown up where
    // a lavafall lands, and smoke rising from it (moving with the scene's time)
    let mist_particles = |mists: &[Mist], t: f32| -> Vec<hearth_render::ParticleBatch> {
        let mut soft = Vec::new();
        let mut spray = Vec::new();
        let mut sparks = Vec::new();
        for (mi, m) in mists.iter().enumerate() {
            let hh = |i: u32, s: u32| hash(mi as i64 * 7919 + i as i64, s as i64, 313);
            if m.lava {
                for i in 0..220u32 {
                    // sparks: thrown up and out in short arcs, each living a second or two
                    let life = 1.2 + hh(i, 1) * 1.2;
                    let age = (t / life + hh(i, 2)).fract() * life;
                    let ang = hh(i, 3) * std::f32::consts::TAU;
                    let v = 4.0 + hh(i, 4) * 14.0;
                    let up = 8.0 + hh(i, 5) * 18.0;
                    let p = m.at + Vec3::new(ang.cos() * v * age, ang.sin() * v * age, up * age - 4.9 * age * age + 0.5);
                    if p.z < m.at.z {
                        continue;
                    }
                    let fade = 1.0 - age / life;
                    sparks.push(hearth_render::Particle { position: p, size: 0.6 + hh(i, 6) * 1.2, color: [9.0 * fade, 3.2 * fade, 0.6 * fade, 1.0], rotation: 0.0 });
                }
                for i in 0..40u32 {
                    // smoke rising slowly from the pool, dark and thin
                    let life = 14.0;
                    let age = (t / life + hh(i, 7)).fract() * life;
                    let ang = hh(i, 8) * std::f32::consts::TAU;
                    let rr = m.radius * (0.3 + hh(i, 9) * 0.9) + age * 1.5;
                    let p = m.at + Vec3::new(ang.cos() * rr, ang.sin() * rr, 3.0 + age * 4.0);
                    let a = 0.16 * (1.0 - age / life) * (age / 2.0).min(1.0);
                    soft.push(hearth_render::Particle { position: p, size: 10.0 + age * 2.5 + hh(i, 10) * 8.0, color: [0.22, 0.17, 0.16, a], rotation: hh(i, 11) * 6.0 });
                }
                continue;
            }
            // (the puffs are flat cards facing the eye, cut off hard where they pass behind the falling water or into
            // the rock: so each is kept out in front of the fall by more than its own half size, and above the ground)
            let side = Vec3::new(-m.out.y, m.out.x, 0.0);
            let place = |lat: f32, fwd: f32, up: f32, size: f32| m.at + side * lat + m.out * (size * 0.55 + 2.0 + fwd) + Vec3::Z * (up + size * 0.3);
            for i in 0..260u32 {
                // mist: big soft puffs billowing out from the foot and climbing, thickest low down
                let life = 9.0 + hh(i, 1) * 6.0;
                let age = (t / life + hh(i, 2)).fract() * life;
                let lat = (hh(i, 3) * 2.0 - 1.0) * m.radius * 1.2 * (1.0 + age * 0.05);
                let fwd = hh(i, 4) * m.radius * 0.6 + age * 1.4;
                let rise = hh(i, 5).powi(3) * m.height * 0.1 + age * 1.0;
                let size = m.radius * (0.3 + hh(i, 6) * 0.45) + age * 0.6;
                let p = place(lat, fwd, rise, size);
                let life_fade = (age / 1.5).min(1.0) * (1.0 - age / life);
                let a = (0.06 + 0.1 * (1.0 - (rise / (m.height * 0.2)).min(1.0))) * life_fade;
                soft.push(hearth_render::Particle { position: p, size, color: [0.9, 0.95, 1.0, a], rotation: hh(i, 7) * 6.0 });
            }
            for i in 0..150u32 {
                // the lower half of a tall fall turns to drifting spray: fine white veils falling with it and blown
                // a little out from it
                let life = 4.0 + hh(i, 30) * 3.0;
                let age = (t / life + hh(i, 31)).fract() * life;
                // (thickest along its edges, where the wind strips spray off it)
                let u = hh(i, 32) * 2.0 - 1.0;
                let lat = u.signum() * u.abs().sqrt() * m.width * 1.25;
                let down = m.height * (0.35 + 0.6 * hh(i, 33)) + age * 6.0;
                if down > m.height - 2.0 {
                    continue;
                }
                let size = 3.0 + hh(i, 34) * 5.0 + (down / m.height) * 5.0;
                let fwd = m.lip_out + down * m.lean + size * 0.55 + 1.5 + age * 0.8;
                let p = m.lip + side * lat + m.out * fwd - Vec3::Z * down;
                let a = 0.28 * (age / 0.8).min(1.0) * (1.0 - age / life) * (down / m.height).min(1.0);
                soft.push(hearth_render::Particle { position: p, size, color: [1.0, 1.0, 1.0, a], rotation: hh(i, 35) * 6.0 });
            }
            for i in 0..200u32 {
                // white water: thick bright billows rolling up and out where it lands, hiding its foot
                let life = 3.0 + hh(i, 20) * 2.5;
                let age = (t / life + hh(i, 21)).fract() * life;
                let lat = (hh(i, 22) * 2.0 - 1.0) * m.width * 1.4 * (1.0 + age * 0.15);
                let fwd = hh(i, 23) * m.width * 0.6 + age * 1.6;
                let rise = age * 2.4 + hh(i, 24).powi(2) * m.height * 0.05;
                let size = 9.0 + hh(i, 25) * 10.0 + age * 2.0;
                let p = place(lat, fwd, rise, size);
                let a = 0.4 * (age / 0.6).min(1.0) * (1.0 - age / life);
                soft.push(hearth_render::Particle { position: p, size: size * 0.75, color: [1.0, 1.0, 1.0, a], rotation: hh(i, 26) * 6.0 });
            }
            for i in 0..140u32 {
                // spray: small white drops leaping from the foot
                let life = 0.8 + hh(i, 8) * 0.8;
                let age = (t / life + hh(i, 9)).fract() * life;
                let ang = hh(i, 10) * std::f32::consts::TAU;
                let v = 3.0 + hh(i, 11) * 7.0;
                let up = 4.0 + hh(i, 12) * 9.0;
                let p = m.at + Vec3::new(ang.cos() * (m.radius * 0.25 + v * age), ang.sin() * (m.radius * 0.25 + v * age), up * age - 4.9 * age * age + 0.3);
                if p.z < m.at.z {
                    continue;
                }
                spray.push(hearth_render::Particle { position: p, size: 0.5 + hh(i, 13) * 1.2, color: [1.0, 1.0, 1.0, 0.7 * (1.0 - age / life)], rotation: 0.0 });
            }
        }
        vec![
            hearth_render::ParticleBatch { particles: soft, texture: None, glow: false },
            hearth_render::ParticleBatch { particles: spray, texture: None, glow: false },
            hearth_render::ParticleBatch { particles: sparks, texture: None, glow: true },
        ]
    };

    // the plants up close: one picture and material each
    let plant_mats: Vec<Material> = (0..5).map(|k| {
        let t = r.add_texture(&plants::picture(k, 512, lk.plants[k]), 512, 512).unwrap();
        Material { texture: Some(t), alpha_cutoff: 0.32, double_sided: true, no_shadow: true, ink: false, shade: Some([0.45, 0.55, 0.78]), ..toon([1.0, 1.0, 1.0]) }
    }).collect();

    // ---------------------------------------------------------------- the views
    let mut views: Vec<View> = land.f.views.clone();
    views.push(View { name: "map".into(), lair: String::new(), eye: [0.0, 0.0, 0.0], look: [0.0, 0.0, 0.0], ring: None, walk: Vec::new(), from: 0.0, fov: 0.0 });
    let grower = Grower { land: land.clone(), ground: ground.clone(), lk: lk.clone(), fires: std::sync::Arc::new(fires), homes: insides, occupied: std::sync::Arc::new(std::mem::take(&mut occupied)), heights: std::sync::Arc::new(near_h.clone()), n: near_n, step: near_step, half, decks: std::sync::Arc::new(decks.clone()) };
    let stand = |x: f64, y: f64| grower.stand(x, y);
    // `d` metres along a walk: where (on the ground), and which way (radians)
    let along = |walk: &[[f64; 2]], d: f64| -> (Vec3, f32) {
        let at = |d: f64| -> [f64; 2] {
            let mut left = d.max(0.0);
            for w in walk.windows(2) {
                let (a, b) = ([w[0][0] * FT, w[0][1] * FT], [w[1][0] * FT, w[1][1] * FT]);
                let n = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt().max(0.01);
                if left <= n {
                    return [a[0] + (b[0] - a[0]) * left / n, a[1] + (b[1] - a[1]) * left / n];
                }
                left -= n;
            }
            walk.last().map(|p| [p[0] * FT, p[1] * FT]).unwrap_or_default()
        };
        let (p, a, b) = (at(d), at((d - 0.8).max(0.0)), at(d + 0.8));
        (Vec3::new(p[0] as f32, p[1] as f32, stand(p[0], p[1])), (b[1] - a[1]).atan2(b[0] - a[0]) as f32)
    };
    // the game's camera: behind her and a little to her left, looking past her shoulder
    let behind = |p: Vec3, yaw: f32| -> (Vec3, Vec3) {
        let (ahead, left) = (Vec3::new(yaw.cos(), yaw.sin(), 0.0), Vec3::new(-yaw.sin(), yaw.cos(), 0.0));
        let mut eye = p - ahead * 3.9 + left * 0.6 + Vec3::Z * 1.85;
        eye.z = eye.z.max(stand(eye.x as f64, eye.y as f64) + 0.5);
        (eye, p + ahead * 7.0 + left * 0.5 + Vec3::Z * 1.75)
    };
    // their trunks, to bump into
    let mut trunks: play::Trunks = HashMap::new();
    if game.is_some() {
        for t in trees.iter().filter(|t| t.size > 2.0) {
            trunks.entry(play::square(t.p)).or_default().push((t.p, if t.palm { 0.22 } else { t.size * 0.036 }));
        }
    }
    // the trees near an eye, whole (bark, leaves, flecks); further off they're the instanced crowns
    let near_trees = {
        let (variants, lk) = (variants.clone(), lk.clone());
        move |eye: Vec3, out: &mut Vec<Object>| -> usize {
        let mut near = 0;
        for t in &trees {
            if t.pine || t.palm || t.p.distance(eye) > near_reach {
                continue;
            }
            let [bark, cores, leaves, flecks, dark] = variants[t.k % variants.len()];
            let tr = Mat4::from_scale_rotation_translation(Vec3::splat(t.size), Quat::from_rotation_z(t.k as f32 * 1.7), t.p);
            let lit = if t.blood { lk.blood } else { lk.leaf[t.k % 3] };
            let sh = Some([0.18, 0.32, 0.58]);
            out.push(Object { mesh: bark, transform: tr, material: Material { texture: Some(bark_tex), shade: Some([0.62, 0.52, 0.48]), ..toon(lk.trunk) } });
            if t.dead {
                near += 1;
                continue;
            }
            out.push(Object { mesh: cores, transform: tr, material: Material { shade: Some([0.55, 0.65, 0.85]), ..toon(lk.leaf_dark) } });
            out.push(Object { mesh: leaves, transform: tr, material: Material { texture: Some(leaf_tex), alpha_cutoff: 0.5, double_sided: true, shade: sh, ..toon(lit) } });
            out.push(Object { mesh: dark, transform: tr, material: Material { texture: Some(leaf_tex), alpha_cutoff: 0.5, double_sided: true, shade: Some([0.6, 0.7, 0.85]), ..toon(lk.leaf_dark) } });
            out.push(Object { mesh: flecks, transform: tr, material: Material { texture: Some(leaf_tex), alpha_cutoff: 0.5, double_sided: true, shade: sh, ..toon(if t.blood { [lk.blood[0] * 1.3, lk.blood[1] * 2.0, lk.blood[2] * 1.5] } else { [0.56, 0.70, 0.22] }) } });
            near += 1;
        }
        near
        }
    };
    let mut hero = std::env::var("HERO").ok().map(|p| {
        let c: hearth_game::creator::Character = serde_json::from_str(&std::fs::read_to_string(&p).expect("the hero's file")).expect("the hero's file");
        let h = hearth_game::creator::Hero::new(&mut r, &c).expect("the hero");
        eprintln!("{} is dressed ({:.0} s)", c.name, t0.elapsed().as_secs_f32());
        h
    });
    if let Some(c) = &mut cover {
        c.show(r, 0.6);
    }
    // Every town's people: counted from its homes, as many out as the hour has. A castle's household besides: a great
    // palace has some 420 living in it (the watch, the court, the kitchens and stables), a hold or a keep 90 to its size.
    let mut folk = people::People::default();
    let forms = {
        // (the list of forms: MONSTERS=file, or beside the regions, or the game's own place for it)
        let near = path.parent().unwrap_or(std::path::Path::new("."));
        let file = std::env::var("MONSTERS").map(std::path::PathBuf::from).ok().or_else(|| [near.join("monsters.json"), near.join("../../monsters.json")].into_iter().find(|p| p.exists()));
        file.ok_or("no list of monsters".to_string()).and_then(|f| monsters::forms(&f))
    };
    if let Ok(f) = std::env::var("PEOPLE") {
        let hour = match land.f.time.as_str() { "evening" => 19.0, "sunset" => 18.0, "night" => 23.0, "morning" => 8.0, _ => 13.0 };
        let on = |x: f64, y: f64| Vec3::new(x as f32, y as f32, stand(x, y) + 0.03);
        // the watch: two each side of every gate, a pair at each end of the great bridges
        for (g, a) in &posts {
            let (ax, ay) = (a.cos(), a.sin());
            for (along, side) in [(8.5, 4.6), (8.5, -4.6), (-8.5, 4.6), (-8.5, -4.6)] {
                let p = on(g[0] + ax * along - ay * side, g[1] + ay * along + ax * side);
                standing.push(people::Stand { at: p, yaw: ((ay * along) as f32).atan2((ax * along) as f32), guard: true, floor: false });
            }
        }
        for (at, len, wide) in &decks {
            for (x, way) in [(1.6f32, -1.0f32), (len - 1.6, 1.0)] {
                for side in [-1.0f32, 1.0] {
                    let p = at.transform_point3(Vec3::new(x, side * (wide / 2.0 - 1.2), 0.0));
                    let on_way = at.transform_vector3(Vec3::X * way);
                    standing.push(people::Stand { at: on(p.x as f64, p.y as f64), yaw: on_way.y.atan2(on_way.x), guard: true, floor: false });
                }
            }
        }
        // (LINEUP=x,y in feet: forty of the town's people standing in rows there, to look at)
        if let Some((x, y)) = std::env::var("LINEUP").ok().and_then(|v| v.split_once(',').and_then(|(a, b)| Some((a.parse::<f64>().ok()? * FT, b.parse::<f64>().ok()? * FT)))) {
            let rows = (0..40).map(|k| people::Stand { at: on(x + ((k % 10) as f64 - 4.5) * 0.95 + (k / 10 % 2) as f64 * 0.47, y + (k / 10) as f64 * 1.5), yaw: -std::f32::consts::FRAC_PI_2, guard: false, floor: false });
            standing.splice(0..0, rows);
        }
        // by the roads: round a camp's fire, before an inn's door, at a toll gate, on a tower's watch, at a trader's tent, at
        // a shrine, on a landing, out in a farm's yard
        for th in &land.f.things {
            let (rot, seed) = (th.facing.to_radians(), th.seed as i64);
            let mut put = |lx: f64, ly: f64, look: [f64; 2], guard: bool| {
                let turned = |v: [f64; 2]| [th.at[0] * FT + v[0] * rot.cos() - v[1] * rot.sin(), th.at[1] * FT + v[0] * rot.sin() + v[1] * rot.cos()];
                let (p, q) = (turned([lx, ly]), turned(look));
                standing.push(people::Stand { at: on(p[0], p[1]), yaw: ((q[1] - p[1]) as f32).atan2((q[0] - p[0]) as f32), guard, floor: false });
            };
            let r = |k: i64| hash(seed, k, 977) as f64;
            match th.kind.as_str() {
                "camp" => {
                    let deep = 12.0 + (th.seed % 5) as f64;
                    let n = 7 + th.seed as i64 % 5;
                    for k in 0..n {
                        let a = (k as f64 + r(k) * 0.6) / n as f64 * std::f64::consts::TAU;
                        let off = 2.9 + r(k + 40) * 0.9;
                        put(a.cos() * off, deep + a.sin() * off, [0.0, deep], false);
                    }
                    put(2.4, -0.5, [2.4, -9.0], true);
                }
                "inn" => {
                    // (a knot of guests before the door, one coming out)
                    let (cx, cy) = (3.4 + r(1) * 2.0, -4.6);
                    for k in 0..3 + th.seed as i64 % 3 {
                        let a = k as f64 * 1.35 + r(2);
                        put(cx + a.cos() * 0.85, cy + a.sin() * 0.85, [cx, cy], false);
                    }
                    put(-1.0, -3.0, [-3.0, -12.0], false);
                }
                "toll" => {
                    let w = th.wide.max(16.0) * FT / 2.0 - 0.7;
                    for (side, y) in [(-1.0, -4.2), (1.0, -4.2), (-1.0, 4.2), (1.0, 4.2)] {
                        put(side * w, y, [side * w, y * 6.0], true);
                    }
                }
                "watchtower" => {
                    for side in [-1.7, 1.7] {
                        put(side, -4.6, [side, -30.0], true);
                    }
                }
                "pavilion" => {
                    put(0.0, -3.6, [0.4, -9.0], false);
                    put(0.5, -5.2, [0.0, -3.6], false);
                    if r(1) < 0.6 {
                        put(-0.8, -5.3, [0.0, -3.6], false);
                    }
                }
                "wayside" if r(1) < 0.6 => put(0.1, -2.4, [0.0, 0.0], false),
                "landing" => {
                    put(-1.5, -5.0, [0.0, -5.5], false);
                    put(-0.2, -6.0, [-1.5, -5.0], false);
                }
                "house" if r(6) < 0.4 => {}
                "farm" | "house" => {
                    put(4.0 + r(1) * 5.0, -9.0 - r(2) * 4.0, [r(3) * 20.0, -30.0], false);
                    if r(4) < 0.5 {
                        put(-4.0 - r(5) * 4.0, -8.0, [0.0, 0.0], false);
                    }
                }
                _ => {}
            }
        }
        // the castles: the watch and the court on a palace's terraces, a pair of guards before any other's door
        for c in &land.castles {
            let (x, y) = (c.at[0] * FT, c.at[1] * FT);
            let k = c.size.max(0.3) as f32;
            let rot = (c.facing as f32).to_radians();
            let out = rot - std::f32::consts::FRAC_PI_2;
            if c.grand {
                let at = Mat4::from_translation(Vec3::new(x as f32, y as f32, gz(x, y) - 0.3)) * Mat4::from_rotation_z(rot) * Mat4::from_scale(Vec3::splat(k));
                let court = hearth_game::grand::grand_castle_folk();
                let step = Vec3::Z * 0.03;
                standing.extend(court.watch.iter().map(|p| people::Stand { at: at.transform_point3(*p) + step, yaw: out, guard: true, floor: p.z > 0.1 }));
                for (i, p) in court.groups.iter().enumerate() {
                    let n = 2 + (i * 7 + 1) % 3;
                    for j in 0..n {
                        let a = i as f32 * 1.7 + j as f32 / n as f32 * std::f32::consts::TAU;
                        let off = Vec3::new(a.cos(), a.sin(), 0.0) * (0.42 + 0.09 * n as f32);
                        standing.push(people::Stand { at: at.transform_point3(*p) + off + step, yaw: a + std::f32::consts::PI, guard: false, floor: p.z > 0.1 });
                    }
                }
                rounds.extend(court.walks.into_iter().map(|(l, n)| people::Round { floor: l.iter().any(|p| p.z > 0.1), line: l.into_iter().map(|p| at.transform_point3(p) + step).collect(), people: n }));
            } else {
                for side in [-3.2f64, 3.2] {
                    let (dx, dy) = ((out as f64).cos(), (out as f64).sin());
                    let d = 80.0 * k as f64 + 2.0;
                    standing.push(people::Stand { at: on(x + dx * d - dy * side, y + dy * d + dx * side), yaw: out, guard: true, floor: false });
                }
            }
        }
        let near = |p: Vec3, t: &Town| (((p.x as f64 - t.at[0] * FT).powi(2) + (p.y as f64 - t.at[1] * FT).powi(2)).sqrt() - t.radius * FT).max(0.0);
        let town_of = |p: Vec3| (0..land.towns.len()).min_by(|a, b| near(p, &land.towns[*a]).total_cmp(&near(p, &land.towns[*b]))).unwrap_or(0);
        let mut busy = vec![0usize; land.towns.len()];
        for s in standing.iter().filter(|_| !land.towns.is_empty()) {
            busy[town_of(s.at)] += 1;
        }
        for r in rounds.iter().filter(|_| !land.towns.is_empty()) {
            busy[town_of(r.line[0])] += r.people;
        }
        let mut household = vec![0usize; land.towns.len()];
        for c in land.castles.iter().filter(|_| !land.towns.is_empty()) {
            household[town_of(Vec3::new((c.at[0] * FT) as f32, (c.at[1] * FT) as f32, 0.0))] += if c.grand { 420 } else { (90.0 * c.size.max(0.5)) as usize };
        }
        let mut streets = Vec::new();
        let mut strollers = Vec::new();
        for (ti, t) in land.towns.iter().enumerate() {
            let living = (homes[ti] as f32 * people::IN_A_HOME) as usize + household[ti];
            let mut out = (living as f32 * people::out_of_doors(hour)) as usize;
            let before = streets.len();
            streets.extend(land.roads.iter().filter(|(_, r, _)| r.kind != "dirt" || t.crown <= 0.0).filter_map(|(l, r, _)| {
                // (the part in the town and a little way out of its gates)
                let mut line = Vec::new();
                let mut s = 0.0;
                while s <= l.len() {
                    let (p, _) = l.at(s);
                    let off = ((p[0] - t.at[0] * FT).powi(2) + (p[1] - t.at[1] * FT).powi(2)).sqrt();
                    if off < t.radius * FT + if t.walls { 130.0 } else { 20.0 } {
                        line.push(glam::Vec2::new(p[0] as f32, p[1] as f32));
                    } else if !line.is_empty() {
                        break;
                    }
                    s += 2.0;
                }
                (line.len() > 6).then(|| people::Street::new(line, (r.width * FT) as f32, ti))
            }));
            if streets.len() == before {
                out = busy[ti];
            }
            eprintln!("{}: {} homes, {living} people ({} of them the castle's); {} out at {hour:.0}:00, {} of them at market, at court and on watch", t.name, homes[ti], household[ti], out.max(busy[ti]), busy[ti]);
            strollers.push(out.saturating_sub(busy[ti]));
        }
        // travellers on the great roads between the towns: one to every 350 feet or so by day
        let before = streets.len();
        for (l, r, _) in land.roads.iter().filter(|(l, r, _)| r.kind != "dirt" && r.width >= 14.0 && l.len() > 300.0) {
            let mut line = Vec::new();
            let mut s = 0.0;
            while s <= l.len() + 5.0 {
                let (p, _) = l.at(s.min(l.len()));
                let town = land.towns.iter().any(|t| ((p[0] - t.at[0] * FT).powi(2) + (p[1] - t.at[1] * FT).powi(2)).sqrt() < t.radius * FT + if t.walls { 130.0 } else { 20.0 });
                if !town && s <= l.len() {
                    line.push(glam::Vec2::new(p[0] as f32, p[1] as f32));
                } else if line.len() > 40 {
                    streets.push(people::Street::new(std::mem::take(&mut line), (r.width * FT) as f32, land.towns.len()));
                } else {
                    line.clear();
                }
                s += 5.0;
            }
        }
        let miles: f32 = streets[before..].iter().map(|s| s.line.windows(2).map(|w| w[0].distance(w[1])).sum::<f32>()).sum();
        strollers.push((miles / 107.0 * (people::out_of_doors(hour) / people::out_of_doors(13.0)).min(1.0)).min(90.0) as usize);
        // (monsters that have grown into people are dressed with everyone else)
        let strangers = forms.as_ref().map(|f| monsters::people_among(f, &monsters::folk_dir(path.parent().unwrap_or(std::path::Path::new("."))).map(|p| monsters::shaped(&p)).unwrap_or_default(), &mut monsters)).unwrap_or_default();
        let known: Vec<people::Known> = land.f.known.iter().filter_map(|q| {
            let Some((at, yaw)) = q.place(&land) else {
                eprintln!("{}: nowhere called {:?}", q.name, q.by);
                return None;
            };
            use hearth_game::folk::People as P;
            let colors = q.colors.iter().filter_map(|(k, c)| {
                let slot = ["skin", "hair", "eyes", "cloth", "second", "bottom", "shoes", "horns"].iter().position(|s| s == k)?;
                let hex = u32::from_str_radix(c.trim_start_matches('#'), 16).ok()?;
                Some((slot as u8, [16, 8, 0].map(|s| (((hex >> s) & 255) as f32 / 255.0).powf(2.2))))
            }).collect();
            Some(people::Known { at: Vec3::new(at[0] as f32, at[1] as f32, stand(at[0], at[1])), yaw: yaw as f32, name: q.name.clone(), trade: q.trade.clone(), says: q.says.clone(), people: match q.people.as_str() { "elf" => P::Elf, "dwarf" => P::Dwarf, "beastfolk" => P::Beastfolk, "demon" => P::Demon, _ => P::Human }, man: q.man, old: q.old, colors, role: if q.role.is_empty() { "folk".into() } else { q.role.clone() }, cloak: q.cloak, tall: if q.tall > 0.0 { q.tall as f32 } else { 1.0 } })
        }).collect();
        match people::People::gather(&mut r, &f, &land.f.continent, &hearth_game::folk::land(&land.f.continent, &land.f.name), land.towns.first().map(|t| t.seed).unwrap_or(1), &standing, std::mem::take(&mut rounds), streets, &strollers, &strangers, &known) {
            Ok(p) => {
                eprintln!("{} people are out ({:.0} s, {:.1} GB)", p.count(), t0.elapsed().as_secs_f32(), rss());
                folk = p;
            }
            Err(e) => eprintln!("no townspeople: {e}"),
        }
    }
    if !monsters.is_empty() && std::env::var("MONSTERS").as_deref() != Ok("0") {
        // (monster people wear people's clothes: from the wardrobe's bodies and the folder of their own parts)
        let near = path.parent().unwrap_or(std::path::Path::new("."));
        let maker = std::env::var("PEOPLE").ok().and_then(|w| {
            let parts = [near.join("folk"), near.join("../folk"), std::path::PathBuf::from("folk")].into_iter().find(|p| p.join("weapons").is_dir())?;
            Some(monsters::Maker { wardrobe: w.into(), shaped: monsters::shaped(&parts), parts, motion: std::env::var("MOTION").unwrap_or("../motion".into()).into() })
        });
        match forms.clone().and_then(|f| monsters::Horde::gather(&mut r, &f, [path.parent().unwrap_or(std::path::Path::new(".")).join("monsters"), std::path::PathBuf::from(std::env::var("MONSTER_ART").unwrap_or_default())].iter().find(|p| p.is_dir()).map(|p| p.as_path()), maker.as_ref(), std::mem::take(&mut monsters))) {
            Ok(mut h) => {
                h.walls = std::mem::take(&mut walls);
                let (n, k) = h.count();
                eprintln!("{n} monsters of {k} forms ({:.0} s, {:.1} GB)", t0.elapsed().as_secs_f32(), rss());
                folk.horde = h;
            }
            Err(e) => eprintln!("no monsters: {e}"),
        }
    }
    for want in &wanted {
        // (playing, any place opens: at its gate or its quay when it has no such view)
        let gate = || views.iter().find(|v| game.is_some() && matches!(v.name.as_str(), "new-gate" | "new-quay")).or(views.first().filter(|_| game.is_some()));
        let Some(v) = views.iter().find(|v| &v.name == want).or_else(gate) else {
            eprintln!("no view called {want}");
            continue;
        };
        let (eye, target, fov, up) = if v.name == "map" {
            let hgt = half / (7.0f64).to_radians().tan();
            (Vec3::new(0.0, 0.0, hgt as f32), Vec3::new(0.0, 0.0, 0.0), 14.0f32, Vec3::Y)
        } else {
            let mut v = v.clone();
            if let Some(l) = land.f.lairs.iter().find(|l| !v.lair.is_empty() && l.name == v.lair) {
                let (s, c) = l.facing.to_radians().sin_cos();
                for p in [&mut v.eye, &mut v.look] {
                    (p[0], p[1]) = (l.at[0] + p[0] * c - p[1] * s, l.at[1] + p[0] * s + p[1] * c);
                }
            }
            if let Some((at, yaw)) = land.f.known.iter().find(|q| !v.lair.is_empty() && q.name == v.lair).and_then(|q| q.place(&land)) {
                let (s, c) = (yaw + std::f64::consts::FRAC_PI_2).sin_cos();
                for p in [&mut v.eye, &mut v.look] {
                    (p[0], p[1]) = (at[0] / FT + p[0] * c - p[1] * s, at[1] / FT + p[0] * s + p[1] * c);
                }
            }
            if let (Some([k, deg]), Some(t)) = (v.ring, land.towns.iter().find(|t| t.crown > 0.0)) {
                let (a, back) = (deg.rem_euclid(360.0).to_radians(), if v.look[0] < 0.0 { -1.0 } else { 1.0 });
                let on = |a: f64| t.spot(t.edge(0.3 + 0.62 * k / (t.rings as f64 + 0.6), a), a);
                let (e, f) = (on(a), on(a + 0.16 * back));
                v.eye = [e[0], e[1], v.eye[2]];
                v.look = [f[0], f[1], v.look[2]];
            }
            let (ex, ey) = (v.eye[0] * FT, v.eye[1] * FT);
            let (tx, ty) = (v.look[0] * FT, v.look[1] * FT);
            // heights are over the ground, or over the water where there is water
            let top = |x: f64, y: f64| { let g = gz(x, y); land.water_level_near(x, y).map(|w| g.max((w - Land::drop(x, y)) as f32)).unwrap_or(g) };
            let ez = top(ex, ey) + (v.eye[2] * FT) as f32;
            let tz = top(tx, ty) + (v.look[2] * FT) as f32;
            (Vec3::new(ex as f32, ey as f32, ez), Vec3::new(tx as f32, ty as f32, tz), if v.fov > 0.0 { v.fov as f32 } else { 55.0 }, Vec3::Z)
        };
        let (eye, target) = if v.walk.len() > 1 { let (p, yaw) = along(&v.walk, v.from * FT); behind(p, yaw) } else { (eye, target) };
        let mut scene_objs = objs.clone();
        if v.name == "map" {
            // straight down over the whole region: the ground's own picture (the streamed pages are for up close)
            for o in scene_objs.iter_mut().take(n_near) {
                o.material.virtual_texture = false;
            }
        } else if std::env::var("NO_FINE_SHORE").is_err() {
            // Round the eye the ground's 8 m squares are swapped for a patch four times finer along the shores: a
            // bank drawn in 8 m triangles meets the water in a run of straight edges with corners, and the foam
            // traced that. Away from the water the patch keeps the squares' own shape, so what stands on the ground
            // (set on it as the squares draw it) still stands on it.
            let (ti, tj) = (((eye.x as f64 + half) / (2.0 * half) * tile_n as f64).floor() as i64, ((eye.y as f64 + half) / (2.0 * half) * tile_n as f64).floor() as i64);
            let tl = tile_n as i64;
            let (a0, a1, b0, b1) = ((ti - 1).clamp(0, tl - 1), (ti + 1).clamp(0, tl - 1), (tj - 1).clamp(0, tl - 1), (tj + 1).clamp(0, tl - 1));
            if ti >= 0 && tj >= 0 && ti < tl && tj < tl {
                let mut keep = Vec::new();
                for (k, o) in scene_objs.drain(..).enumerate() {
                    let (x, y) = ((k % tile_n) as i64, (k / tile_n) as i64);
                    if k + 1 < n_near && x >= a0 && x <= a1 && y >= b0 && y <= b1 {
                        continue;
                    }
                    keep.push(o);
                }
                scene_objs = keep;
                let (i0, i1, j0, j1) = (tb(a0 as usize), tb(a1 as usize + 1), tb(b0 as usize), tb(b1 as usize + 1));
                let sub = 4usize;
                let (nx, ny) = ((i1 - i0) * sub, (j1 - j0) * sub);
                let fstep = near_step / sub as f64;
                let mut hs = vec![0f32; (nx + 1) * (ny + 1)];
                let mut bent = vec![false; (nx + 1) * (ny + 1)];
                for j in 0..=ny {
                    for i in 0..=nx {
                        let (x, y) = (-half + i0 as f64 * near_step + i as f64 * fstep, -half + j0 as f64 * near_step + j as f64 * fstep);
                        let coarse = mz(x, y);
                        let edge = (i.min(j).min(nx - i).min(ny - j) as f32 / sub as f32).clamp(0.0, 1.0);
                        let mut z = coarse;
                        if edge > 0.0 {
                            if let Some(l) = land.water_level_around(x, y, 60.0) {
                                let exact = gz(x, y);
                                let dz = (exact as f64 - (l - Land::drop(x, y))).abs();
                                let mut wgt = 1.0 - ((dz - 3.0) / 3.0).clamp(0.0, 1.0) as f32;
                                // a lava gorge's walls all the way up: in the low sun of a lava land their outline
                                // throws long shadows, and 8 m triangles drew them as a sawtooth across the flow
                                if wgt < 1.0 && land.lava_heat(x, y) > 0.004 {
                                    wgt = 1.0;
                                }
                                z = coarse + (exact - coarse) * wgt * edge;
                                bent[j * (nx + 1) + i] = wgt * edge > 0.0;
                            }
                        }
                        hs[j * (nx + 1) + i] = z;
                    }
                }
                let mut verts = Vec::with_capacity(hs.len());
                for j in 0..=ny {
                    for i in 0..=nx {
                        let h = |a: usize, b: usize| hs[b * (nx + 1) + a];
                        let zx = h((i + 1).min(nx), j) - h(i.saturating_sub(1), j);
                        let zy = h(i, (j + 1).min(ny)) - h(i, j.saturating_sub(1));
                        let nrm = Vec3::new(-zx / (2.0 * fstep) as f32, -zy / (2.0 * fstep) as f32, 1.0).normalize();
                        let (x, y) = (-half + i0 as f64 * near_step + i as f64 * fstep, -half + j0 as f64 * near_step + j as f64 * fstep);
                        verts.push(Vertex { pos: [x as f32, y as f32, h(i, j)], normal: nrm.into(), uv: [((x + half) / (2.0 * half)) as f32, 1.0 - ((y + half) / (2.0 * half)) as f32] });
                    }
                }
                // Only the 8 m squares where the ground was reshaped are cut finer; the rest keep their two
                // triangles. (A square left whole has every point on its edges at its own height, so it meets a
                // finer neighbour without a crack.)
                let mut idx = Vec::new();
                for cj in 0..(j1 - j0) {
                    for ci in 0..(i1 - i0) {
                        let any = (0..=sub).any(|dj| (0..=sub).any(|di| bent[(cj * sub + dj) * (nx + 1) + ci * sub + di]));
                        if any {
                            for j in cj * sub..(cj + 1) * sub {
                                for i in ci * sub..(ci + 1) * sub {
                                    let a = (j * (nx + 1) + i) as u32;
                                    let (b, c) = (a + 1, a + (nx + 1) as u32);
                                    idx.extend([a, b, c, b, c + 1, c]);
                                }
                            }
                        } else {
                            let a = (cj * sub * (nx + 1) + ci * sub) as u32;
                            let b = a + sub as u32;
                            let c = a + (sub * (nx + 1)) as u32;
                            idx.extend([a, b, c, b, c + sub as u32, c]);
                        }
                    }
                }
                if std::env::var("SHOW_COST").is_ok() {
                    eprintln!("fine ground: {} triangles (all cut finer: {})", idx.len() / 3, nx * ny * 2);
                }
                let fine = r.add_mesh(&MeshData { vertices: verts, indices: idx, ..MeshData::default() }).unwrap();
                scene_objs.insert(0, Object { mesh: fine, transform: Mat4::IDENTITY, material: near_mat.clone() });
            }
        }
        let near = if v.name == "map" || game.is_some() { 0 } else { near_trees(eye, &mut scene_objs) };
        let mut inst = instanced.clone();
        // grass, wheat, crops and flowers round the camera, by what the ground is at each spot
        if v.name != "map" {
            let mut sets: Vec<Vec<Mat4>> = vec![Vec::new(); 5];
            let fwd = Vec3::new(target.x - eye.x, target.y - eye.y, 0.0).normalize_or_zero();
            let ground_eye = gz(eye.x as f64, eye.y as f64);
            let reach = if eye.z - ground_eye > 40.0 || game.is_some() { 0.0 } else { 110.0f32 };
            let mut gy = -reach;
            while gy < reach {
                let mut gx = -reach;
                while gx < reach {
                    let d = (gx * gx + gy * gy).sqrt();
                    let step = if d < 30.0 { 0.42 } else if d < 60.0 { 0.7 } else { 1.1 };
                    let (px, py) = (eye.x + gx, eye.y + gy);
                    let jx = hash((px * 10.0) as i64, (py * 10.0) as i64, 211) - 0.5;
                    let jy = hash((px * 10.0) as i64, (py * 10.0) as i64, 223) - 0.5;
                    gx += step;
                    if d > reach || (gx * fwd.x + gy * fwd.y) < -d * 0.35 - 4.0 {
                        continue;
                    }
                    let (x, y) = ((px + jx * step) as f64, (py + jy * step) as f64);
                    if let Some((kind, at)) = grower.tuft(x, y, d) {
                        sets[kind].push(at);
                    }
                }
                gy += if gy.abs() < 30.0 { 0.42 } else if gy.abs() < 60.0 { 0.7 } else { 1.1 };
            }
            let total: usize = sets.iter().map(|s| s.len()).sum();
            eprintln!("{} plants up close", total);
            // drawn as one plain mesh per kind (each tuft moved into place), not as instanced copies
            // (leaning to a low sun, or the grass would lie in shade all evening)
            let tm = tuft_mesh((Vec3::Z - lk.sun.direction * 1.1).normalize().into());
            for (k, places) in sets.iter().enumerate() {
                if places.is_empty() {
                    continue;
                }
                let mut m = MeshData::default();
                for t in places {
                    append(&mut m, &tm, *t);
                }
                let id = r.add_mesh(&m).unwrap();
                scene_objs.push(Object { mesh: id, transform: Mat4::IDENTITY, material: plant_mats[k].clone() });
            }
        }
        if v.name == "map" {
            for i in inst.iter_mut() {
                i.min_distance = 0.0;
                i.max_distance = 0.0;
            }
        }
        let far_plane = if v.name == "map" { 200_000.0 } else { 400_000.0 };
        let scene = Scene {
            camera: Camera { eye, target, up, fov, near: if v.name == "map" { 100.0 } else { 0.3 }, far: far_plane, ..Camera::default() },
            sun: Some(lk.sun),
            ambient: lk.ambient,
            sky: Some(lk.sky),
            fog: if v.name == "map" { None } else { Some(lk.fog) },
            shadows: true,
            ray_tracing: false,
            exposure: 1.0,
            objects: scene_objs,
            lights: lights.clone(),
            instanced: inst,
            water: waters.clone(),
            decals: decals.clone(),
            particles: mist_particles(&mists, 0.0),
            post: Post { ink: 0.0, flat_tone: true, bloom: 0.08, bloom_threshold: 0.85, saturation: 1.06, contrast: 1.05, warmth: 0.05, vignette: if v.name == "map" { 0.0 } else { 0.08 }, ao: 0.6, smooth_edges: true, reflections: 0.0, bounce: 0.0, ..Post::default() },
            ..Scene::default()
        };
        let mut last = usize::MAX;
        let mut same = 0;
        for _ in 0..4000 {
            r.stream_virtual_texture(&scene.camera);
            let now = r.virtual_texture_pages().unwrap_or(0);
            same = if now == last && now > 1 { same + 1 } else { 0 };
            last = now;
            if same >= 20 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
        // the falls and their pools as they are this moment
        let flow_look = r.flow_material([lk.water[0] * 1.3 + 0.10, lk.water[1] * 1.3 + 0.24, lk.water[2] * 1.2 + 0.40]).expect("the flowing water look");
        let still_objs = scene.objects.len();
        let mut made: (Vec<hearth_render::MeshId>, Vec<hearth_render::TextureId>) = Default::default();
        let mut pour = |r: &mut Renderer, scene: &mut Scene, falls: &[RealFall]| {
            scene.objects.truncate(still_objs);
            made.0.drain(..).for_each(|m| r.remove_mesh(m));
            made.1.drain(..).for_each(|t| r.remove_texture(t));
            let mut puffs = Vec::new();
            for f in falls {
                // (more water, thicker strands)
                let m = f.fall.mesh(scene.camera.eye, f.size * (f.fall.rate / f.rate).powf(0.45));
                if !m.indices.is_empty() {
                    let id = r.add_mesh(&m).unwrap();
                    made.0.push(id);
                    scene.objects.push(Object { mesh: id, transform: Mat4::IDENTITY, material: flow_look.clone() });
                }
                puffs.extend(f.fall.mist(f.size * 5.5, [0.95, 0.98, 1.0], 0.045));
                if let (Some(k), Some(p)) = (f.water, &f.pool) {
                    let (normal, foam) = p.pictures();
                    let n = r.add_data_texture(&normal, p.n as u32, p.n as u32, hearth_render::DataKind::Normal).unwrap();
                    let w = r.add_data_texture(&foam, p.n as u32, p.n as u32, hearth_render::DataKind::Linear).unwrap();
                    made.1.extend([n, w]);
                    let size = p.cell * p.n as f32;
                    let water = &mut scene.water[k];
                    water.normal_map = Some(n);
                    water.foam_map = Some(w);
                    water.map_center = [p.corner.x + size / 2.0, p.corner.y + size / 2.0];
                    water.map_size = [size, size];
                    // a pool of its own stands as high as the water in it
                    if p.beyond.is_none() {
                        if let Some(l) = p.level() {
                            water.center.z = l;
                        }
                    }
                }
            }
            scene.particles.push(hearth_render::ParticleBatch { particles: puffs, ..Default::default() });
        };
        if let (Some(g), Some(h)) = (game.take(), hero.take()) {
            let mut scene = scene;
            pour(&mut r, &mut scene, &real_falls);
            let (at, yaw) = if v.walk.len() > 1 { along(&v.walk, v.from * FT) } else {
                // (BACK=metres: that much further off, for a run at it)
                let d = (target - eye).truncate().normalize_or_zero();
                let q = eye.truncate() - d * std::env::var("BACK").ok().and_then(|b| b.parse::<f32>().ok()).unwrap_or(0.0);
                (Vec3::new(q.x, q.y, on_foot(q.x as f64, q.y as f64)), d.y.atan2(d.x))
            };
            let was = rss();
            let gone = r.keep_no_copies();
            eprintln!("memory: {was:.1} GB; {:.1} GB of second copies let go: {:.1} GB", gone as f64 / 1e9, rss());
            eprintln!("on the graphics card: {}", r.holds());
            let herd = herd::Herd::gather(&mut r, &path.parent().unwrap_or(std::path::Path::new(".")).join("animals"));
            // (come over from the square before: on from there)
            let (at, yaw) = trip.from.as_ref().filter(|f| f.at[0].is_finite()).map_or((at, yaw), |f| { let (x, y) = (f.at[0] * FT, f.at[1] * FT); (Vec3::new(x as f32, y as f32, on_foot(x, y)), f.yaw) });
            // the mouths of the labyrinths here
            let doors: Vec<play::Door> = land.f.things.iter().filter_map(|t| { let (x, y) = (t.at[0] * FT, t.at[1] * FT); Some(play::Door { at: Vec3::new(x as f32, y as f32, on_foot(x, y)), name: t.name.clone(), to: t.leads()?.to_string() }) }).collect();
            let (at, yaw) = trip.came.as_ref().and_then(|c| doors.iter().find(|d| d.to == *c)).map_or((at, yaw), |d| { let q = d.at + (at - d.at).truncate().normalize_or(glam::Vec2::X).extend(0.0) * 7.0; (q.truncate().extend(on_foot(q.x as f64, q.y as f64)), (at - d.at).y.atan2((at - d.at).x)) });
            // the Fortress Colossus, where it's keeping: outside the biggest town, on open level ground
            let mut trip = trip;
            // (come by ship or airship: on the quay, or at the tower's foot)
            let came = std::env::var("DOCK").ok().and_then(|c| docks.iter().find(|d| d.craft.name() == c).copied());
            std::env::remove_var("DOCK");
            let (at, yaw) = came.map_or((at, yaw), |d| (d.at, d.yaw + std::f32::consts::PI));
            trip.docks = docks;
            trip.hour = match land.f.time.as_str() { "evening" => 19.0, "sunset" => 18.0, "night" => 23.0, "morning" => 8.0, _ => 13.0 };
            let here = trip.square.as_ref().map_or(path.file_stem().unwrap_or_default().to_string_lossy().into_owned(), |(s, _)| format!("{},{}", s.row, s.col));
            trip.boat = skiff::Skiff::gather(&mut r, &hers, &mats, here);
            trip.colossus = colossus::Colossus::gather(&mut r, &path, || {
                let t = land.towns.iter().max_by(|a, b| a.radius.total_cmp(&b.radius))?;
                let (c, rad) = ([t.at[0] * FT, t.at[1] * FT], t.radius * FT);
                let half = land.f.half * FT - 160.0;
                let level = |x: f64, y: f64, wide: f64| -> Option<f32> {
                    if x.abs().max(y.abs()) > half { return None }
                    let mut z = (f32::MAX, f32::MIN);
                    for i in 0..13 {
                        let (a, d) = (i as f64 * 2.399, wide * (i as f64 / 12.0).sqrt());
                        let (px, py) = (x + a.cos() * d, y + a.sin() * d);
                        if land.water_level_near(px, py).is_some_and(|l| land.height(px, py) < l + 1.0) || grower.occupied.contains(&((px / 2.0).floor() as i64, (py / 2.0).floor() as i64)) { return None }
                        let q = gz(px, py);
                        z = (z.0.min(q), z.1.max(q));
                    }
                    (z.1 - z.0 < 9.0).then_some((z.0 + z.1) / 2.0)
                };
                for k in 0..900 {
                    let (a, d) = (k as f64 * 2.399, rad * (1.18 + 1.6 * (k as f64 / 900.0)) + 60.0);
                    let (x, y) = (c[0] + a.cos() * d, c[1] + a.sin() * d);
                    let Some(z) = level(x, y, 42.0) else { continue };
                    for j in 0..12 {
                        let b = j as f64 * 0.524;
                        let q = |t: f64| (x + b.cos() * 330.0 * t, y + b.sin() * 330.0 * t);
                        if [0.33, 0.66, 1.0].iter().all(|t| level(q(*t).0, q(*t).1, 26.0).is_some()) {
                            let e = q(1.0);
                            return Some([Vec3::new(x as f32, y as f32, z), Vec3::new(e.0 as f32, e.1 as f32, gz(e.0, e.1))]);
                        }
                    }
                }
                None
            });
            play::start(g, h, herd, std::mem::take(&mut folk), at, yaw, scene, (solids, trunks), grower, Box::new(near_trees), city, plant_mats, trip, doors);
            return;
        }
        // CLIP=frames,fps[,dx,dy,dz]: a clip instead of a still: <out>/<view>/0000.png ..., the scene's time running
        // and the camera gliding dx, dy, dz feet over the clip (eye and target together)
        if let Ok(c) = std::env::var("CLIP") {
            let p: Vec<f64> = c.split(',').filter_map(|t| t.parse().ok()).collect();
            // (and, after those, how much further the target goes: CLIP=...,dx,dy,dz,tx,ty,tz; EVEN=1: at one speed)
            let turn = Vec3::new(p.get(5).copied().unwrap_or(0.0) as f32, p.get(6).copied().unwrap_or(0.0) as f32, p.get(7).copied().unwrap_or(0.0) as f32) * FT as f32;
            let even = std::env::var("EVEN").is_ok();
            let (frames, fps) = (p.first().copied().unwrap_or(72.0) as usize, p.get(1).copied().unwrap_or(24.0));
            let glide = Vec3::new(p.get(2).copied().unwrap_or(0.0) as f32, p.get(3).copied().unwrap_or(0.0) as f32, p.get(4).copied().unwrap_or(0.0) as f32) * FT as f32;
            // (AHEAD=0.2: instead, straight on by that much of the way to what's looked at, 50 to 260 ft, rising a little)
            let glide = std::env::var("AHEAD").ok().and_then(|a| a.parse::<f32>().ok()).map_or(glide, |a| { let way = target - eye; let far = (way.length() * a).clamp(50.0 * FT as f32, 260.0 * FT as f32); way.truncate().normalize_or_zero().extend(0.0) * far + Vec3::Z * far * 0.08 });
            let dir = out.join(&v.name);
            std::fs::create_dir_all(&dir).expect("the clip's folder");
            let mut scene = scene;
            // (LENS=degrees: up and down, for an upright film)
            if let Some(f) = std::env::var("LENS").ok().and_then(|f| f.parse().ok()) { scene.camera.fov = f }
            let mut gone = 0.0f64;
            let start = t0.elapsed().as_secs_f32();
            for k in 0..frames {
                let f = if frames > 1 { k as f32 / (frames - 1) as f32 } else { 0.0 };
                // eased in and out
                let e = if even { f } else { f * f * (3.0 - 2.0 * f) };
                scene.camera.eye = eye + glide * e;
                scene.camera.target = target + (glide + turn) * e;
                let mut hers = Vec::new();
                if let (Some(h), true) = (hero.as_mut(), v.walk.len() > 1) {
                    // RUN=seconds: she breaks into a run then
                    let run = std::env::var("RUN").ok().and_then(|x| x.parse::<f32>().ok()).unwrap_or(f32::MAX);
                    let (slow, fast) = h.speeds();
                    let speed = slow + (fast - slow) * ((k as f32 / fps as f32 - run) / 0.7).clamp(0.0, 1.0);
                    gone += if k == 0 { 0.0 } else { (speed / fps as f32) as f64 };
                    let d = v.from * FT + gone;
                    let (p, yaw) = along(&v.walk, d);
                    for _ in 0..if k == 0 { 45 } else { 1 } {
                        h.step(1.0 / fps as f32, speed, 0.0);
                    }
                    let (skinned, still) = h.parts(p, yaw);
                    scene.skinned = skinned;
                    hers = still;
                    (scene.camera.eye, scene.camera.target) = behind(p, yaw);
                }
                scene.time = k as f32 / fps as f32;
                scene.particles = mist_particles(&mists, scene.time);
                // STORM=n: a storm in the hills: the falls swell to n times over the first half and sink back
                let storm = std::env::var("STORM").ok().and_then(|x| x.parse::<f32>().ok()).unwrap_or(1.0);
                let swell = 1.0 + (storm - 1.0) * (f * std::f32::consts::PI).sin().powi(2);
                for w in real_falls.iter_mut() {
                    w.fall.rate = w.rate * swell;
                    for _ in 0..2 {
                        let g = &w.rock;
                        w.fall.step(0.5 / fps as f32, &|x, y| rock_at(g, x, y), w.pool.as_mut());
                        // POOL_SPEED=n: the pool's filling and draining sped up (a pool takes minutes to rise)
                        if let (Some(p), Some(quick)) = (w.pool.as_mut(), std::env::var("POOL_SPEED").ok().and_then(|x| x.parse::<f32>().ok())) {
                            let c = p.corner + glam::Vec2::splat(p.cell * p.n as f32 / 2.0);
                            let foam = p.foam.clone();
                            for _ in 0..4 {
                                let dt = 0.5 / fps as f32 * quick / 4.0;
                                for i in 0..12 {
                                    let a = i as f32 * 0.524;
                                    p.pour(c + glam::Vec2::new(a.cos(), a.sin()) * p.cell * 9.0, w.fall.rate * dt / 12.0, 0.0);
                                }
                                p.step(dt);
                            }
                            p.foam = foam;
                        }
                    }
                }
                folk.step(1.0 / fps as f32, None, scene.camera.eye, &|p| stand(p.x as f64, p.y as f64) + 0.02);
                if v.walk.len() < 2 {
                    scene.skinned.clear();
                }
                folk.draw(scene.camera.eye, scene.camera.target, &mut scene.skinned);
                folk.crowd(&mut r, scene.camera.eye, scene.camera.target, &mut scene.crowds);
                pour(&mut r, &mut scene, &real_falls);
                scene.objects.extend(hers);
                for _ in 0..6 {
                    r.stream_virtual_texture(&scene.camera);
                }
                if k == 0 {
                    let _ = r.render(&scene).expect("a frame");
                }
                let img = r.render(&scene).expect("a frame");
                image::save_buffer(dir.join(format!("{k:04}.png")), &img, w, ht, image::ColorType::Rgba8).expect("saving");
            }
            println!("saved {} frames in {} ({:.1} s a frame)", frames, dir.display(), (t0.elapsed().as_secs_f32() - start) / frames.max(1) as f32);
            continue;
        }
        let mut scene = scene;
        pour(&mut r, &mut scene, &real_falls);
        if let (Some(h), true) = (hero.as_mut(), v.walk.len() > 1) {
            let (p, yaw) = along(&v.walk, v.from * FT);
            for _ in 0..70 {
                h.step(1.0 / 30.0, h.speeds().0, 0.0);
            }
            let (skinned, still) = h.parts(p, yaw);
            scene.skinned = skinned;
            scene.objects.extend(still);
        }
        for _ in 0..50 {
            folk.step(1.0 / 30.0, None, eye, &|p| stand(p.x as f64, p.y as f64) + 0.02);
        }
        folk.dress(&mut r, 1000);
        folk.step(0.02, None, eye, &|p| stand(p.x as f64, p.y as f64) + 0.02);
        folk.draw(eye, target, &mut scene.skinned);
        folk.crowd(&mut r, eye, target, &mut scene.crowds);
        let img = r.render(&scene).expect("a frame");
        let f = out.join(format!("{}.png", v.name));
        image::save_buffer(&f, &img, w, ht, image::ColorType::Rgba8).expect("saving");
        println!("saved {} ({near} near trees, {} pages, {:.0} s)", f.display(), last, t0.elapsed().as_secs_f32());
    }
}
