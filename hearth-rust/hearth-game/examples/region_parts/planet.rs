//! The whole planet, a square at a time: turns any spot of Neverdeep's world into a region file, so she can walk out
//! of a region built by hand and on across the continent. Everything here follows from the world's plan (Neverdeep
//! `data/world`: the great roads, what stands along them, the wilderness bands, the landmarks) and the world map's own
//! land and heights (`heights.bin`, from Neverdeep's `tools/planet_heights.py`).
//!
//! The planet is cut into squares 31,680 feet (6 miles) wide: 2,073 rows from pole to pole, each going round in as many
//! squares as come nearest to 6 miles there. A row's squares share out what's left over, so a square's real width is
//! up to 0.02% off (more only right by the poles), and x runs to 15,840 at its edges all the same. Squares of one row
//! line up edge to edge; rows start their counting at 180 west and don't line up with each other, like bricks.
//!
//! Whatever crosses an edge meets the neighbour's, because nothing is worked out from the square: each road, river,
//! ridge, wood and shore is a thing of the planet's own (found from latitude and longitude and the plan), and the
//! square only shows the part of it that lies inside.

use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// A square's width, and half of it (feet).
pub const SIDE: f64 = 31_680.0;
pub const HALF: f64 = 15_840.0;
/// How far past its edges a square's lines run.
const OVER: f64 = 17_300.0;
pub const ROWS: i32 = 2073;
const DLAT: f64 = 180.0 / ROWS as f64;
pub const FT_DEG: f64 = SIDE / DLAT;
const MILE: f64 = 5280.0;
const R_FT: f64 = FT_DEG * 180.0 / std::f64::consts::PI;
const TAU: f64 = std::f64::consts::TAU;
/// How much rain has to come together (in squares' worth) before there's a river to see.
const RIVER: f32 = 1.5;
const LANDS: [&str; 7] = ["valdmere", "mordessa", "sahrun", "elunwyr", "kaelthos", "hrimgard", "aurelan"];
const VALDMERE: u8 = 0;
const MORDESSA: u8 = 1;
const SAHRUN: u8 = 2;
const ELUNWYR: u8 = 3;
const KAELTHOS: u8 = 4;
const HRIMGARD: u8 = 5;
const AURELAN: u8 = 6;

/// Latitude and longitude (degrees).
type At = [f64; 2];
/// Feet east and north.
type Ft = [f64; 2];

/// One 6 mile square of the planet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Square {
    /// Whose land it is, or the nearest (0 Valdmere, 1 Mordessa, 2 Sahrun, 3 Elunwyr, 4 Kaelthos, 5 Hrimgard, 6 Aurelan).
    pub continent: u8,
    /// From the south pole up.
    pub row: i32,
    /// From 180 west, eastward.
    pub col: i32,
}

// ------------------------------------------------------------------------------------------------ numbers

fn mix(a: u64, b: u64) -> u64 {
    let mut h = a.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ b.wrapping_add(0xC2B2_AE3D_27D4_EB4F).wrapping_mul(0x1656_67B1_9E37_79F9);
    h ^= h >> 31;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^ (h >> 29)
}
/// The k-th fixed random number (0 to 1) of a thing.
fn rnd(key: u64, k: u64) -> f64 {
    (mix(key, k) >> 11) as f64 / (1u64 << 53) as f64
}
fn word(s: &str) -> u64 {
    s.bytes().fold(7u64, |a, b| a.wrapping_mul(31).wrapping_add(b as u64))
}
fn smooth(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}
fn wrap(d: f64) -> f64 {
    (d + 540.0).rem_euclid(360.0) - 180.0
}
fn tenth(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}
/// Feet from one spot to another (as measured at the first).
fn off(p: At, q: At) -> Ft {
    [wrap(q[1] - p[1]) * p[0].to_radians().cos() * FT_DEG, (q[0] - p[0]) * FT_DEG]
}
fn step(p: At, d: Ft) -> At {
    [p[0] + d[1] / FT_DEG, wrap(p[1] + d[0] / FT_DEG / p[0].to_radians().cos().max(0.01))]
}
fn far(p: At, q: At) -> f64 {
    let d = off(p, q);
    d[0].hypot(d[1])
}
fn unit(v: Ft) -> Ft {
    let l = v[0].hypot(v[1]).max(1e-9);
    [v[0] / l, v[1] / l]
}
/// Nearest point of a stretch to (0, 0): how far, and how far along (0 to 1).
fn near_origin(a: Ft, b: Ft) -> (f64, f64) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l = dx * dx + dy * dy;
    let t = if l > 0.0 { (-(a[0] * dx + a[1] * dy) / l).clamp(0.0, 1.0) } else { 0.0 };
    ((a[0] + dx * t).hypot(a[1] + dy * t), t)
}
/// How far from a line of spots, which stretch of it and how far along that.
fn off_line(p: At, line: &[At]) -> (f64, usize, f64) {
    let c = p[0].to_radians().cos();
    let o = |q: At| [wrap(q[1] - p[1]) * c * FT_DEG, (q[0] - p[0]) * FT_DEG];
    let mut best = (f64::MAX, 0, 0.0);
    let Some(first) = line.first() else { return best };
    let mut a = o(*first);
    for (k, q) in line.iter().enumerate().skip(1) {
        let b = o(*q);
        let (d, t) = near_origin(a, b);
        if d < best.0 {
            best = (d, k - 1, t);
        }
        a = b;
    }
    best
}
/// Feet inside a closed outline (less than 0: outside).
fn inside_by(x: f64, y: f64, ring: &[Ft]) -> f64 {
    let (mut c, mut d) = (false, f64::MAX);
    for k in 0..ring.len() {
        let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
        if (a[1] > y) != (b[1] > y) && x < a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) {
            c = !c;
        }
        d = d.min(near_origin([a[0] - x, a[1] - y], [b[0] - x, b[1] - y]).0);
    }
    if c { d } else { -d }
}
/// The same for an outline of spots.
fn inside_ring(p: At, ring: &[At]) -> f64 {
    let c = p[0].to_radians().cos();
    let r: Vec<Ft> = ring.iter().map(|q| [wrap(q[1] - p[1]) * c * FT_DEG, (q[0] - p[0]) * FT_DEG]).collect();
    inside_by(0.0, 0.0, &r)
}
/// Whether a spot is in an outline many degrees across.
fn in_area(p: At, ring: &[At]) -> bool {
    let mut c = false;
    for k in 0..ring.len() {
        let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
        if (a[0] > p[0]) != (b[0] > p[0]) && p[1] < a[1] + (p[0] - a[0]) / (b[0] - a[0]) * (b[1] - a[1]) {
            c = !c;
        }
    }
    c
}

/// Smooth noise fixed to the planet (0 to 1): `size` feet from bump to bump, finer each octave.
fn noise(p: At, size: f64, seed: u64, octaves: u32) -> f64 {
    let (la, lo) = (p[0].to_radians(), p[1].to_radians());
    let v = [la.cos() * lo.cos() * R_FT, la.cos() * lo.sin() * R_FT, la.sin() * R_FT];
    let (mut sum, mut amp, mut total, mut f) = (0.0, 1.0, 0.0, 1.0 / size);
    for o in 0..octaves {
        let q = v.map(|c| c * f + 1000.5);
        let i = q.map(|c| c.floor());
        let t = [0, 1, 2].map(|k| { let t = q[k] - i[k]; t * t * (3.0 - 2.0 * t) });
        let at = |a: i64, b: i64, c: i64| {
            let h = mix(mix((i[0] as i64 + a) as u64, (i[1] as i64 + b) as u64), ((i[2] as i64 + c) as u64) ^ (seed + o as u64) << 40);
            (h >> 11) as f64 / (1u64 << 53) as f64
        };
        let row = |b: i64, c: i64| lerp(at(0, b, c), at(1, b, c), t[0]);
        sum += lerp(lerp(row(0, 0), row(1, 0), t[1]), lerp(row(0, 1), row(1, 1), t[1]), t[2]) * amp;
        total += amp;
        amp *= 0.5;
        f *= 2.03;
    }
    sum / total
}
/// The same along a line.
fn noise1(x: f64, seed: u64) -> f64 {
    let i = x.floor();
    lerp(rnd(seed, i as i64 as u64), rnd(seed, (i as i64 + 1) as u64), smooth(0.0, 1.0, x - i))
}

/// A line with the points it can do without taken out (never more than `tol` feet off).
fn fewer(line: &[At], tol: f64) -> Vec<At> {
    if line.len() < 3 {
        return line.to_vec();
    }
    let (a, b) = (line[0], line[line.len() - 1]);
    let (mut worst, mut at) = (0.0, 0);
    for (k, q) in line.iter().enumerate().skip(1).take(line.len() - 2) {
        let d = near_origin(off(*q, a), off(*q, b)).0;
        if d > worst {
            (worst, at) = (d, k);
        }
    }
    if worst <= tol {
        return vec![a, b];
    }
    let mut l = fewer(&line[..=at], tol);
    l.pop();
    l.extend(fewer(&line[at..], tol));
    l
}

// ------------------------------------------------------------------------------------------------ the plan

/// Where a band of wilderness lies.
#[derive(Default, Clone)]
struct Where {
    lat: Option<[f64; 2]>,
    height: Option<[f64; 2]>,
    sea: Option<[f64; 2]>,
    river: Option<f64>,
    /// Numbers in `Planet::areas`.
    areas: Vec<usize>,
    any: Vec<Where>,
}

struct Prey {
    family: String,
    track: String,
    levels: [f64; 2],
    per: f64,
}

/// A band of wilderness, and what the squares in it are made with.
struct Band {
    name: String,
    land: u8,
    holds: Where,
    rain: f32,
    hills: [f64; 2],
    spacing: f64,
    monsters: Vec<Prey>,
    /// What may stand there, and one to how many square miles.
    marks: Vec<(String, f64)>,
    /// How much of it is wood (0 to 1), the wood's kind and how close its trees stand.
    wood: f64,
    kind: &'static str,
    /// Another kind that takes over in patches.
    also: &'static str,
    close: f64,
    lone: f64,
    rolling: f64,
    marsh: bool,
    /// What its ground is: kind, colour, share.
    ground: Vec<(String, String, f64)>,
    /// Sand seas: how much of it, feet from trough to crest, feet between crests.
    dunes: Option<[f64; 3]>,
    /// Lakes and pools to a square.
    lakes: f64,
    /// How many of its ridges are flat-topped mesas (0 to 1).
    mesas: f64,
    sharp: f64,
}

struct Way {
    name: String,
    kind: String,
    /// The mile and the spot of each point (longitudes run on past 180).
    line: Vec<(f64, At)>,
    miles: f64,
    /// A little of the region's own road before the first point and after the last.
    into: [Option<At>; 2],
    seed: u64,
}

/// What stands on a great road.
struct Stop {
    name: String,
    kind: String,
    road: usize,
    mile: f64,
    at: At,
    /// Which way the road runs there.
    way: Ft,
    people: f64,
    about: String,
    dwarf: bool,
    stilt: bool,
    /// Feet from its middle to its last houses.
    r: f64,
    /// Feet to the end of its fields.
    fields: f64,
    seed: u64,
}

struct Mark {
    name: String,
    kind: String,
    at: At,
    tall: f64,
    across: f64,
    seed: u64,
}

/// A river of a region built by hand, where it crosses the region's edge.
struct Join {
    hand: usize,
    /// The edge, and a little inside it.
    at: At,
    inside: At,
    /// Outward.
    dir: Ft,
    width: f64,
    level: f64,
    lava: bool,
    /// It comes in here (else it leaves).
    enters: bool,
    /// The square outside it goes on in.
    cell: usize,
}

/// A region built by hand.
struct Hand {
    file: String,
    square: Square,
    mid: At,
    base: f64,
    text: Value,
    coast: Vec<Vec<Ft>>,
    woods: Vec<(Vec<Ft>, String, f64)>,
    farms: Vec<(Vec<Ft>, String, f64, f64)>,
    marshes: Vec<Vec<Ft>>,
    dunes: Vec<Vec<Ft>>,
}

struct Form {
    name: String,
    stage: f64,
    size: f64,
}

pub struct Planet {
    /// Where each row's squares start in the lists below, and how many it has.
    start: Vec<usize>,
    cols: Vec<i32>,
    heights: Vec<i16>,
    hw: usize,
    hh: usize,
    coast: Vec<u64>,
    cw: usize,
    ch: usize,
    whose: Vec<u8>,
    tw: usize,
    th: usize,
    /// Every square: the ground's height in its middle (feet; 0 at sea), its band (255: sea), how many squares to the
    /// sea, which neighbour its water runs to (0: none), how much water, and the water's height.
    high: Vec<i16>,
    band: Vec<u8>,
    sea: Vec<u8>,
    down: Vec<u8>,
    flow: Vec<f32>,
    water: Vec<i16>,
    /// The map's own rivers and the named bridges: where in its square a river has to pass.
    passes: HashMap<usize, At>,
    areas: Vec<(String, Vec<At>, [f64; 4])>,
    lava: Vec<Vec<At>>,
    bands: Vec<Band>,
    sounds: Vec<(Vec<At>, Vec<f64>, [f64; 4])>,
    roads: Vec<Way>,
    /// Which roads pass a square, and at which miles.
    by_road: HashMap<usize, Vec<(usize, f64)>>,
    stops: Vec<Stop>,
    by_stop: HashMap<usize, Vec<usize>>,
    marks: Vec<Mark>,
    by_mark: HashMap<usize, Vec<usize>>,
    hands: Vec<Hand>,
    by_hand: HashMap<usize, usize>,
    /// Squares near a region built by hand.
    near_hand: HashMap<usize, usize>,
    joins: Vec<Join>,
    forms: HashMap<(String, String), Vec<Form>>,
}

fn list<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v[k].as_array().map(|a| a.as_slice()).unwrap_or(&[])
}
fn text(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or("").to_string()
}
fn num(v: &Value, k: &str) -> f64 {
    v[k].as_f64().unwrap_or(0.0)
}
fn pair(v: &Value) -> [f64; 2] {
    [v[0].as_f64().unwrap_or(0.0), v[1].as_f64().unwrap_or(0.0)]
}
fn pairs(v: &Value) -> Vec<[f64; 2]> {
    v.as_array().map(|a| a.iter().map(pair).collect()).unwrap_or_default()
}
/// South, north, west, east.
fn bounds(l: &[At]) -> [f64; 4] {
    l.iter().fold([f64::MAX, f64::MIN, f64::MAX, f64::MIN], |b, q| [b[0].min(q[0]), b[1].max(q[0]), b[2].min(q[1]), b[3].max(q[1])])
}

fn place(v: &Value, areas: &[(String, Vec<At>, [f64; 4])]) -> Where {
    let two = |k: &str| v.get(k).map(pair);
    Where {
        lat: two("lat"),
        height: two("height_ft"),
        sea: two("sea_miles"),
        river: v.get("river_miles").and_then(|r| r.as_f64()),
        areas: list(v, "areas").iter().filter_map(|a| a.as_str()).flat_map(|a| areas.iter().enumerate().filter(move |(_, b)| b.0 == a).map(|(k, _)| k)).collect(),
        any: list(v, "any").iter().map(|w| place(w, areas)).collect(),
    }
}

fn a_band(v: &Value, areas: &[(String, Vec<At>, [f64; 4])]) -> Band {
    let land = LANDS.iter().position(|l| *l == text(v, "continent")).unwrap_or(0) as u8;
    let name = text(v, "band");
    let (mut pine, mut all, mut most) = (0.0, 0.0, ("broadleaf", 0.0));
    let mut kinds: HashMap<&'static str, f64> = HashMap::new();
    for t in list(v, "trees") {
        let (k, n) = (text(t, "kind"), num(t, "per_acre"));
        let has = |l: &[&str]| l.iter().any(|w| k.contains(w));
        all += n;
        let kind = if has(&["charred", "dead", "drowned", "stone tree"]) { "dead" } else if has(&["blood", "bone", "thornbrake", "thorn"]) && land == MORDESSA { "blood" } else if has(&["silverwood", "elder oak", "skyroot"]) { "giant" } else if has(&["palm", "tamarisk", "acacia"]) { "palm" } else if land == KAELTHOS { "jungle" } else if has(&["pine", "fir", "spruce", "larch", "juniper"]) { "pine" } else { "broadleaf" };
        if kind == "pine" {
            pine += n;
        }
        // (a few giants make a wood of giants)
        *kinds.entry(kind).or_default() += if kind == "giant" { n * 8.0 } else { n };
    }
    for (k, n) in ["broadleaf", "pine", "palm", "jungle", "giant", "dead", "blood"].iter().filter_map(|k| kinds.get(k).map(|n| (*k, *n))) {
        if n > most.1 {
            most = (k, n);
        }
    }
    let kind = if (most.0 == "pine" || most.0 == "broadleaf") && pine > all * 0.25 && pine < all * 0.75 { "mixed" } else { most.0 };
    let also = match (kind, land) { ("broadleaf", KAELTHOS) => "palm", ("broadleaf", ELUNWYR) => "giant", ("broadleaf", _) => "mixed", ("mixed", _) | ("giant", _) => "broadleaf", ("pine", HRIMGARD) => "pine", ("pine", _) => "mixed", ("dead", _) => "blood", ("blood", _) => "dead", ("jungle", _) => "palm", (k, _) => k };
    let hills = pair(&v["hills"]["height_ft"]);
    let rivers = num(v, "rivers per 100 sq mi");
    let marsh = hills[1] <= 18.0 && rivers >= 40.0;
    Band {
        land,
        holds: place(&v["where"], areas),
        rain: (rivers / 16.0).clamp(0.02, 1.5) as f32,
        hills,
        spacing: num(&v["hills"], "spacing_ft"),
        monsters: list(v, "monsters").iter().map(|m| Prey { family: text(m, "family"), track: text(m, "track"), levels: pair(&m["levels"]), per: num(m, "per_sq_mi") }).collect(),
        marks: list(v, "landmarks").iter().map(|m| (text(m, "what"), num(m, "one_per_sq_mi").max(1.0))).collect(),
        wood: (all / 100.0f64).min(1.0).powf(0.8) * 0.62,
        also,
        kind,
        close: 0.45 + 0.4 * (all / 90.0f64).min(1.0),
        lone: ((all / 30.0f64).sqrt() * 1.1).clamp(0.01, 1.3),
        rolling: (hills[0] * 0.5 + 15.0).clamp(8.0, 80.0),
        marsh,
        ground: list(v, "ground").iter().map(|g| (text(g, "kind").to_string(), text(g, "color").to_string(), num(g, "share"))).collect(),
        dunes: match name.as_str() { "the Great Erg" => Some([0.82, 210.0, 1150.0]), "the Glass Desert" => Some([0.42, 70.0, 800.0]), "the mist shore" => Some([0.40, 60.0, 650.0]), _ => None },
        lakes: match land { SAHRUN => 0.0, AURELAN => 0.14, HRIMGARD | ELUNWYR => 0.30, MORDESSA => 0.06, KAELTHOS => 0.16, _ => 0.20 } + if name.contains("fens") || name.contains("mistwoods") { 0.25 } else { 0.0 },
        mesas: match land { SAHRUN if hills[1] >= 500.0 => 1.0, AURELAN if name.contains("rim") => 0.6, AURELAN if hills[1] < 1000.0 => 0.14, _ => 0.0 },
        sharp: if hills[1] >= 2000.0 { 1.0 } else if hills[1] >= 1000.0 { 0.75 } else { 0.35 },
        name,
    }
}

// ------------------------------------------------------------------------------------------------ the squares

impl Planet {
    fn cols_of(row: i32) -> i32 {
        ((2 * ROWS) as f64 * ((row as f64 + 0.5) * DLAT - 90.0).to_radians().cos()).round().max(1.0) as i32
    }
    fn cell_at(&self, p: At) -> usize {
        let row = (((p[0] + 90.0) / DLAT).floor() as i32).clamp(0, ROWS - 1);
        let n = self.cols[row as usize];
        self.start[row as usize] + (((wrap(p[1]) + 180.0) / 360.0 * n as f64).floor() as i32).rem_euclid(n) as usize
    }
    fn row_col(&self, cell: usize) -> (i32, i32) {
        let row = self.start.partition_point(|s| *s <= cell) - 1;
        (row as i32, (cell - self.start[row]) as i32)
    }
    fn mid(&self, cell: usize) -> At {
        let (row, col) = self.row_col(cell);
        [(row as f64 + 0.5) * DLAT - 90.0, (col as f64 + 0.5) * 360.0 / self.cols[row as usize] as f64 - 180.0]
    }
    fn cell(&self, s: Square) -> usize {
        self.start[s.row as usize] + s.col as usize
    }

    /// The square a spot is in.
    pub fn square_at(&self, lat: f64, lon: f64) -> Square {
        let (row, col) = self.row_col(self.cell_at([lat, lon]));
        Square { continent: self.whose(self.mid(self.start[row as usize] + col as usize)), row, col }
    }
    /// A square's middle: latitude and longitude.
    pub fn middle(&self, s: Square) -> (f64, f64) {
        let m = self.mid(self.cell(s));
        (m[0], m[1])
    }
    /// The square so many over to the east and the north (north first, then along that row).
    pub fn next(&self, s: Square, east: i32, north: i32) -> Square {
        let m = self.mid(self.cell(s));
        let row = (s.row + north).clamp(0, ROWS - 1);
        let n = self.cols[row as usize];
        let col = if north == 0 { s.col } else { ((m[1] + 180.0) / 360.0 * n as f64).floor() as i32 };
        let col = (col + east).rem_euclid(n);
        let m = self.mid(self.start[row as usize] + col as usize);
        Square { continent: self.whose(m), row, col }
    }
    /// The latitude and longitude of a spot (feet) in a square.
    pub fn spot(&self, s: Square, x: f64, y: f64) -> (f64, f64) {
        let m = self.mid(self.cell(s));
        (m[0] + y / FT_DEG, wrap(m[1] + x / SIDE * 360.0 / self.cols[s.row as usize] as f64))
    }
    /// Where a latitude and longitude is in a square (feet from its middle; it may lie outside).
    pub fn feet(&self, s: Square, lat: f64, lon: f64) -> (f64, f64) {
        let m = self.mid(self.cell(s));
        (wrap(lon - m[1]) * self.cols[s.row as usize] as f64 / 360.0 * SIDE, (lat - m[0]) * FT_DEG)
    }
    /// Walking off a square's edge: the square she's in now, and where in it.
    pub fn over_edge(&self, s: Square, x: f64, y: f64) -> (Square, f64, f64) {
        let (la, lo) = self.spot(s, x, y);
        let n = self.square_at(la, lo);
        let (x, y) = self.feet(n, la, lo);
        (n, x, y)
    }
    /// The file of the region built by hand that a square is, if it's one.
    pub fn by_hand(&self, s: Square) -> Option<&str> {
        self.by_hand.get(&self.cell(s)).map(|h| self.hands[*h].file.as_str())
    }
    /// The square a region built by hand stands on (each on the square nearest its place).
    pub fn hand_square(&self, name: &str) -> Option<Square> {
        self.hands.iter().find(|h| h.file == name || h.file.trim_end_matches(".json") == name || h.file.split_once('-').is_some_and(|f| f.1.trim_end_matches(".json") == name)).map(|h| h.square)
    }
    /// Whether any of a square is land.
    pub fn is_land(&self, s: Square) -> bool {
        self.band[self.cell(s)] != 255
    }

    /// The squares beside one: east, west, then those above and below that share a good stretch of edge with it.
    fn beside(&self, cell: usize) -> ([usize; 14], usize) {
        let (row, col) = self.row_col(cell);
        self.beside_at(row, col)
    }
    fn beside_at(&self, row: i32, col: i32) -> ([usize; 14], usize) {
        let n = self.cols[row as usize];
        let s = self.start[row as usize];
        let mut out = [0; 14];
        out[0] = s + (col + 1).rem_euclid(n) as usize;
        out[1] = s + (col - 1).rem_euclid(n) as usize;
        let mut k = 2;
        for r in [row + 1, row - 1] {
            if !(0..ROWS).contains(&r) {
                continue;
            }
            let m = self.cols[r as usize];
            let (a, b) = (col as f64 / n as f64, (col + 1) as f64 / n as f64);
            let least = 0.12 / n.max(m) as f64;
            for c in (a * m as f64).floor() as i32..=((b * m as f64).floor() as i32).min(m - 1) {
                let share = b.min((c + 1) as f64 / m as f64) - a.max(c as f64 / m as f64);
                if share >= least && k < 14 {
                    out[k] = self.start[r as usize] + c as usize;
                    k += 1;
                }
            }
        }
        (out, k)
    }
    /// Where a square's water runs to.
    fn runs_to(&self, cell: usize) -> Option<usize> {
        let d = self.down[cell];
        if d == 0 || d > 14 { None } else { Some(self.beside(cell).0[d as usize - 1]) }
    }
    /// Every square within so many feet of a spot.
    fn cells_near(&self, p: At, reach: f64) -> Vec<usize> {
        let mut out = Vec::new();
        let (a, b) = (((p[0] - reach / FT_DEG + 90.0) / DLAT).floor() as i32, ((p[0] + reach / FT_DEG + 90.0) / DLAT).floor() as i32);
        for row in a.max(0)..=b.min(ROWS - 1) {
            let n = self.cols[row as usize];
            let c = ((wrap(p[1]) + 180.0) / 360.0 * n as f64).floor() as i32;
            let w = ((reach / SIDE).ceil() as i32).min(n / 2);
            for k in -w..=w {
                out.push(self.start[row as usize] + (c + k).rem_euclid(n) as usize);
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }
}

// ------------------------------------------------------------------------------------------------ the map's land

impl Planet {
    fn whose(&self, p: At) -> u8 {
        let x = ((wrap(p[1]) + 180.0) / 360.0 * self.tw as f64) as usize;
        let y = ((90.0 - p[0]) / 180.0 * self.th as f64) as usize;
        self.whose[y.min(self.th - 1) * self.tw + x.min(self.tw - 1)]
    }
    /// The map's height at a spot (feet; 0 at sea).
    fn map_height(&self, p: At) -> f64 {
        let (x, y) = ((wrap(p[1]) + 180.0) / 360.0 * self.hw as f64 - 0.5, ((90.0 - p[0]) / 180.0 * self.hh as f64 - 0.5).clamp(0.0, self.hh as f64 - 1.001));
        let (i, j) = (x.floor(), y.floor());
        let at = |a: i64, b: usize| self.heights[(j as usize + b) * self.hw + (i as i64 + a).rem_euclid(self.hw as i64) as usize].max(0) as f64;
        lerp(lerp(at(0, 0), at(1, 0), x - i), lerp(at(0, 1), at(1, 1), x - i), y - j)
    }
    /// How much of the map is land round a spot (0 to 1), softly.
    fn drawn(&self, p: At) -> f64 {
        let (x, y) = ((wrap(p[1]) + 180.0) / 360.0 * self.cw as f64 - 0.5, (90.0 - p[0]) / 180.0 * self.ch as f64 - 0.5);
        let (i, j) = (x.floor(), y.floor());
        let w = |t: f64| [(1.0 - t).powi(3) / 6.0, (3.0 * t.powi(3) - 6.0 * t * t + 4.0) / 6.0, (-3.0 * t.powi(3) + 3.0 * t * t + 3.0 * t + 1.0) / 6.0, t.powi(3) / 6.0];
        let (wx, wy) = (w(x - i), w(y - j));
        let mut sum = 0.0;
        for (b, wb) in wy.iter().enumerate() {
            let row = (j as i64 + b as i64 - 1).clamp(0, self.ch as i64 - 1) as usize * self.cw;
            for (a, wa) in wx.iter().enumerate() {
                let at = row + (i as i64 + a as i64 - 1).rem_euclid(self.cw as i64) as usize;
                if self.coast[at / 64] >> (at % 64) & 1 == 1 {
                    sum += wa * wb;
                }
            }
        }
        sum
    }
    /// About how many feet a spot is from the sea's edge (less than 0: at sea; never more than 7,000 or so): the map's
    /// coast with bays and points of its own, and the long arms of the sea that run up to the harbor cities.
    fn shore(&self, p: At) -> f64 {
        let d = self.drawn(p);
        let mut l = (d - 0.5) * 14_000.0;
        if d > 0.002 && d < 0.998 {
            l += (noise(p, 15_000.0, 301, 3) - 0.5) * 6400.0 + (noise(p, 4300.0, 307, 3) - 0.5) * 2600.0;
        }
        for (line, wide, b) in &self.sounds {
            if p[0] < b[0] - 0.4 || p[0] > b[1] + 0.4 || p[1] < b[2] - 0.8 || p[1] > b[3] + 0.8 {
                continue;
            }
            // (winding, not a canal)
            let (d, k, t) = off_line(step(p, [(noise(p, 60_000.0, 315, 2) - 0.5) * 46_000.0 * smooth(20_000.0, 90_000.0, far(p, line[0])), (noise(p, 60_000.0, 317, 2) - 0.5) * 46_000.0 * smooth(20_000.0, 90_000.0, far(p, line[0]))]), line);
            let w = lerp(wide[k], wide[k + 1], t);
            if d < w * 1.4 + 9000.0 {
                l = l.min(d - w * (0.72 + 0.56 * noise(p, 26_000.0, 311, 3)) + (noise(p, 6500.0, 313, 3) - 0.5) * 5200.0);
            }
        }
        l
    }
    /// The region built by hand near a spot, where the spot is in it, and how far outside it that is (feet).
    fn hand_near(&self, p: At) -> Option<(&Hand, Ft, f64)> {
        if self.near_hand.is_empty() {
            return None;
        }
        let h = &self.hands[*self.near_hand.get(&self.cell_at(p))?];
        let n = self.cols[h.square.row as usize] as f64;
        let q = [wrap(p[1] - h.mid[1]) * n / 360.0 * SIDE, (p[0] - h.mid[0]) * FT_DEG];
        let out = (q[0].abs() - HALF).max(0.0).hypot((q[1].abs() - HALF).max(0.0));
        Some((h, q, out))
    }
    /// A shore's distance eased to a region built by hand: at its edge, its own.
    fn meet_hand(&self, p: At, l: f64) -> f64 {
        let Some((h, q, out)) = self.hand_near(p) else { return l };
        if out > 16_000.0 {
            return l;
        }
        let c = [q[0].clamp(-HALF, HALF), q[1].clamp(-HALF, HALF)];
        let own = if h.coast.is_empty() { 7000.0 } else { h.coast.iter().map(|r| inside_by(c[0], c[1], r)).fold(f64::MIN, f64::max).clamp(-7000.0, 7000.0) };
        let t = smooth(0.0, 15_000.0, out);
        let rough = if h.coast.is_empty() { 0.0 } else { 4.0 * t * (1.0 - t) * ((noise(p, 8000.0, 321, 3) - 0.5) * 7000.0) };
        lerp(own, l.clamp(-7000.0, 7000.0), t) + rough
    }
    /// The even height of the land (feet above the sea): the map's, smooth from square to square.
    pub fn lift(&self, lat: f64, lon: f64) -> f64 {
        self.soft([lat, lon], |c| self.high[c] as f64)
    }
    /// Something each square has, eased smoothly from one to the next.
    fn soft(&self, p: At, of: impl Fn(usize) -> f64) -> f64 {
        let w = |t: f64| [0.5 * (1.0 - t) * (1.0 - t), 0.5 + t - t * t, 0.5 * t * t];
        let v = (p[0] + 90.0) / DLAT;
        let r = v.floor();
        let mut sum = 0.0;
        for (b, wb) in w(v - r).iter().enumerate() {
            let row = (r as i32 + b as i32 - 1).clamp(0, ROWS - 1) as usize;
            let n = self.cols[row];
            let u = (wrap(p[1]) + 180.0) / 360.0 * n as f64;
            let c = u.floor();
            for (a, wa) in w(u - c).iter().enumerate() {
                sum += wa * wb * of(self.start[row] + (c as i32 + a as i32 - 1).rem_euclid(n) as usize);
            }
        }
        sum
    }

    fn holds(&self, w: &Where, p: At, high: f64, sea: f64, river: f64) -> bool {
        if !w.any.is_empty() {
            return w.any.iter().any(|w| self.holds(w, p, high, sea, river));
        }
        let within = |r: &Option<[f64; 2]>, v: f64| r.is_none_or(|r| v >= r[0] && v <= r[1]);
        within(&w.lat, p[0]) && within(&w.height, high) && within(&w.sea, sea)
            && (w.areas.is_empty() && w.river.is_none()
                || w.river.is_some_and(|r| river <= r)
                || w.areas.iter().any(|a| {
                    let (_, ring, b) = &self.areas[*a];
                    p[0] >= b[0] && p[0] <= b[1] && p[1] >= b[2] && p[1] <= b[3] && in_area(p, ring)
                }))
    }
    /// The band of wilderness at a spot.
    fn band_at(&self, p: At, high: f64, sea: f64, river: f64) -> u8 {
        let land = self.whose(p);
        self.bands.iter().position(|b| b.land == land && self.holds(&b.holds, p, high, sea, river)).unwrap_or(0) as u8
    }
    /// The band of a square; the sea's is its nearest land's shore.
    fn band_of(&self, cell: usize) -> &Band {
        let b = self.band[cell];
        &self.bands[if b == 255 { self.band_at(self.mid(cell), 0.0, 0.0, 999.0) } else { b } as usize]
    }
}

// ------------------------------------------------------------------------------------------------ opening it

fn wide_for(flow: f32) -> f64 {
    (30.0 * (flow as f64).max(0.05).powf(0.42)).min(900.0)
}
fn flow_for(wide: f64) -> f32 {
    (wide / 30.0).powf(1.0 / 0.42) as f32
}

impl Planet {
    /// Reads the world's folder (`data/world`, with `monsters.json` beside it) and `heights.bin`, and works out where
    /// all its water runs. A few seconds.
    pub fn open(dir: &Path, heights: &Path) -> Result<Planet, String> {
        let read = |p: &Path| std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display())).and_then(|s| serde_json::from_str::<Value>(&s).map_err(|e| format!("{}: {e}", p.display())));
        let (plan, places, wilds, marks) = (read(&dir.join("great-roads.json"))?, read(&dir.join("road-places.json"))?, read(&dir.join("wilds.json"))?, read(&dir.join("landmarks.json"))?);
        let monsters = read(&dir.parent().unwrap_or(dir).join("monsters.json"))?;

        // the map's land and heights
        let bin = std::fs::read(heights).map_err(|e| format!("{}: {e}", heights.display()))?;
        let mut at = 8;
        let short = || format!("{}: cut short", heights.display());
        if bin.get(..8) != Some(b"NDPLNT1\0") {
            return Err(format!("{}: not a height map (make it with neverdeep/tools/planet_heights.py)", heights.display()));
        }
        fn u32_at(b: &[u8], at: &mut usize) -> Option<usize> {
            let v = b.get(*at..*at + 4)?;
            *at += 4;
            Some(u32::from_le_bytes([v[0], v[1], v[2], v[3]]) as usize)
        }
        fn u16_at(b: &[u8], at: &mut usize) -> Option<usize> {
            let v = b.get(*at..*at + 2)?;
            *at += 2;
            Some(u16::from_le_bytes([v[0], v[1]]) as usize)
        }
        let (hw, hh) = (u32_at(&bin, &mut at).ok_or_else(short)?, u32_at(&bin, &mut at).ok_or_else(short)?);
        let highs: Vec<i16> = bin.get(at..at + hw * hh * 2).ok_or_else(short)?.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
        at += hw * hh * 2;
        let (cw, ch) = (u32_at(&bin, &mut at).ok_or_else(short)?, u32_at(&bin, &mut at).ok_or_else(short)?);
        let mut coast = vec![0u64; (cw * ch).div_ceil(64)];
        for j in 0..ch {
            let n = u16_at(&bin, &mut at).ok_or_else(short)?;
            let mut turns = Vec::with_capacity(n + 1);
            for _ in 0..n {
                turns.push(u16_at(&bin, &mut at).ok_or_else(short)?);
            }
            turns.push(cw);
            for r in turns.chunks_exact(2) {
                for k in j * cw + r[0]..j * cw + r[1].min(cw) {
                    coast[k / 64] |= 1 << (k % 64);
                }
            }
        }
        let (tw, th) = (u32_at(&bin, &mut at).ok_or_else(short)?, u32_at(&bin, &mut at).ok_or_else(short)?);
        let whose = bin.get(at..at + tw * th).ok_or_else(short)?.to_vec();
        at += tw * th;
        let n = u32_at(&bin, &mut at).ok_or_else(short)?;
        let tail: Value = serde_json::from_slice(bin.get(at..at + n).ok_or_else(short)?).map_err(|e| e.to_string())?;
        drop(bin);

        let mut areas: Vec<(String, Vec<At>, [f64; 4])> = tail["areas"].as_object().into_iter().flatten().map(|(k, v)| (k.clone(), pairs(v), bounds(&pairs(v)))).collect();
        for (k, name) in [("lava_lakes", "LAVA_LAKES"), ("lava_fields", "LAVA_FIELDS")] {
            areas.extend(list(&tail, k).iter().map(|v| (name.to_string(), pairs(v), bounds(&pairs(v)))));
        }
        let mut start = Vec::with_capacity(ROWS as usize);
        let cols: Vec<i32> = (0..ROWS).map(Planet::cols_of).collect();
        let mut total = 0;
        for c in &cols {
            start.push(total);
            total += *c as usize;
        }
        let bands = list(&wilds, "bands").iter().map(|b| a_band(b, &areas)).collect();
        let mut forms: HashMap<(String, String), Vec<Form>> = HashMap::new();
        for f in list(&monsters, "forms") {
            forms.entry((text(f, "family"), text(f, "track"))).or_default().push(Form { name: text(f, "name"), stage: num(f, "stage"), size: num(f, "size_ft") });
        }
        let mut pl = Planet {
            start, cols, heights: highs, hw, hh, coast, cw, ch, whose, tw, th, areas, bands, forms,
            high: vec![0; total], band: vec![255; total], sea: vec![0; total], down: vec![0; total], flow: vec![0.0; total], water: vec![0; total],
            passes: HashMap::new(), lava: list(&tail, "lava").iter().map(pairs).collect(), sounds: Vec::new(), roads: Vec::new(), by_road: HashMap::new(), stops: Vec::new(), by_stop: HashMap::new(),
            marks: Vec::new(), by_mark: HashMap::new(), hands: Vec::new(), by_hand: HashMap::new(), near_hand: HashMap::new(), joins: Vec::new(),
        };
        pl.read_hands(dir)?;
        for s in list(&plan, "sounds") {
            let line = pairs(&s["points"]);
            let (full, narrow) = (num(s, "width_miles") * MILE / 2.0, num(s, "width_at_harbor_miles") * MILE / 2.0);
            let mut gone = 0.0;
            let wide = (0..line.len()).map(|k| {
                gone += if k > 0 { far(line[k - 1], line[k]) } else { 0.0 };
                lerp(narrow, full, smooth(0.0, 45.0 * MILE, gone))
            }).collect();
            pl.sounds.push((line.clone(), wide, bounds(&line)));
        }
        pl.lay_roads(&plan);
        pl.set_stops(&plan, &places);
        for m in list(&marks, "landmarks") {
            let at = pair(&m["at"]);
            let cell = pl.cell_at(at);
            pl.by_mark.entry(cell).or_default().push(pl.marks.len());
            pl.marks.push(Mark { name: text(m, "name"), kind: text(m, "kind"), at, tall: num(&m["size"], "height_ft"), across: num(&m["size"], "across_ft"), seed: word(&text(m, "id")) });
        }
        pl.run_water(list(&tail, "rivers").iter().map(pairs).collect());
        Ok(pl)
    }

    fn read_hands(&mut self, dir: &Path) -> Result<(), String> {
        let folder = dir.join("regions");
        let mut files: Vec<_> = std::fs::read_dir(&folder).map_err(|e| format!("{}: {e}", folder.display()))?.flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
        files.sort();
        for f in files {
            let v: Value = std::fs::read_to_string(&f).map_err(|e| e.to_string()).and_then(|s| serde_json::from_str(&s).map_err(|e| e.to_string())).map_err(|e| format!("{}: {e}", f.display()))?;
            let place = pair(&v["place"]);
            let square = self.square_at(place[1], place[0]);
            let cell = self.cell(square);
            let mid = self.mid(cell);
            let k = self.hands.len();
            self.by_hand.insert(cell, k);
            for c in self.cells_near(mid, SIDE * 1.6) {
                self.near_hand.insert(c, k);
            }
            let mut rings: Vec<Vec<Ft>> = Vec::new();
            if v["coast"].is_object() {
                rings.push(pairs(&v["coast"]["outline"]));
                rings.extend(list(&v, "islands").iter().map(|i| pairs(&i["outline"])));
            }
            let outlines = |k: &str| list(&v, k).iter().map(|a| pairs(&a["outline"])).collect::<Vec<_>>();
            let hand = Hand {
                file: f.file_name().unwrap_or_default().to_string_lossy().into(),
                square,
                mid,
                base: num(&v, "base"),
                coast: rings,
                woods: list(&v, "woods").iter().map(|a| (pairs(&a["outline"]), text(a, "kind"), num(a, "density"))).collect(),
                farms: list(&v, "farmland").iter().map(|a| (pairs(&a["outline"]), text(a, "kind"), num(a, "density"), num(a, "angle"))).collect(),
                marshes: outlines("marshes"),
                dunes: outlines("dunes"),
                text: v,
            };
            // its rivers where they cross its edge
            for r in list(&hand.text, "rivers") {
                let line = pairs(&r["points"]);
                let wide = pair(&r["width"]);
                for (enters, l, w) in [(true, line.clone(), wide[0]), (false, line.iter().rev().copied().collect(), wide[1])] {
                    let Some((at, inside)) = crossing(&l) else { continue };
                    let dir = unit([at[0] - inside[0], at[1] - inside[1]]);
                    let to = |q: Ft| self.spot(square, q[0], q[1]);
                    let out = to([at[0] + dir[0] * 3500.0, at[1] + dir[1] * 3500.0]);
                    let (a, i) = (to(at), to([at[0] - dir[0] * 1500.0, at[1] - dir[1] * 1500.0]));
                    self.joins.push(Join { hand: k, at: [a.0, a.1], inside: [i.0, i.1], dir, width: w, level: num(r, "level"), lava: r["lava"].as_bool().unwrap_or(false), enters, cell: self.cell_at([out.0, out.1]) });
                }
            }
            self.hands.push(hand);
        }
        Ok(())
    }

    /// The great roads: each from the region road it goes on from, round the regions' corners, along its points.
    fn lay_roads(&mut self, plan: &Value) {
        let city = |n: &str| list(plan, "cities").iter().find(|c| text(c, "name") == n);
        let mut roads: Vec<(Way, [Option<String>; 2])> = Vec::new();
        for r in list(plan, "roads").iter().filter(|r| text(r, "kind") != "sea") {
            let pts = pairs(&r["points"]);
            let mut line: Vec<(f64, At)> = Vec::new();
            let mut gone = 0.0;
            for (k, p) in pts.iter().enumerate() {
                if k > 0 {
                    // (measured on the ball, as the plan's miles are)
                    let q = pts[k - 1];
                    let (a, b, d) = (q[0].to_radians(), p[0].to_radians(), wrap(p[1] - q[1]).to_radians());
                    let h = ((b - a) / 2.0).sin().powi(2) + a.cos() * b.cos() * (d / 2.0).sin().powi(2);
                    gone += 2.0 * 3959.0 * h.sqrt().min(1.0).asin();
                }
                let lon = line.last().map(|l| l.1[1] + wrap(p[1] - l.1[1])).unwrap_or(p[1]);
                line.push((gone, [p[0], lon]));
            }
            let mut into = [None, None];
            for (end, key, who) in [(0, "from_region_road", "from"), (1, "to_region_road", "to")] {
                let Some(hand) = r.get(key).and_then(|q| Some((q, city(&text(r, who))?))).and_then(|(q, c)| Some((q, self.hands.iter().find(|h| h.file == text(c, "region"))?))) else { continue };
                let (q, h) = hand;
                let feet = pair(&q["feet"]);
                if end == 1 {
                    line.iter_mut().for_each(|p| p.0 = gone - p.0);
                    line.reverse();
                }
                let (pre, new) = self.leave(h, feet, &text(q, "road"), &line);
                into[end] = pre;
                line = new;
                if end == 1 {
                    line.iter_mut().for_each(|p| p.0 = gone - p.0);
                    line.reverse();
                }
            }
            let name = text(r, "name");
            let joins = ["joins_at_start", "joins_at_end"].map(|k| r.get(k).and_then(|j| j.as_str()).map(String::from));
            roads.push((Way { kind: text(r, "kind"), line, miles: gone, into, seed: word(&name), name }, joins));
        }
        // a branch starts on the road it leaves, wherever that one's bends have taken it
        for _ in 0..2 {
            for k in 0..roads.len() {
                for end in 0..2 {
                    let Some(j) = roads[k].1[end].as_ref().and_then(|n| roads.iter().position(|r| r.0.name == *n)) else { continue };
                    let own = if end == 0 { roads[k].0.line[0].1 } else { roads[k].0.line[roads[k].0.line.len() - 1].1 };
                    let l: Vec<At> = roads[j].0.line.iter().map(|p| p.1).collect();
                    let (_, s, t) = off_line(own, &l);
                    let mile = lerp(roads[j].0.line[s].0, roads[j].0.line[s + 1].0, t);
                    let p = roads[j].0.point(mile);
                    let w = &mut roads[k].0;
                    let n = w.line.len();
                    let q = if end == 0 { &mut w.line[0].1 } else { &mut w.line[n - 1].1 };
                    *q = [p[0], q[1] + wrap(p[1] - q[1])];
                }
            }
        }
        self.roads = roads.into_iter().map(|r| r.0).collect();
        for (k, r) in self.roads.iter().enumerate() {
            let n = (r.miles * 2.0) as usize;
            for i in 0..=n + 1 {
                let m = (i as f64 / 2.0).min(r.miles);
                self.by_road.entry(self.cell_at(r.point(m))).or_default().push((k, m));
            }
        }
    }

    /// How a great road leaves a region: from where the region's own road crosses the edge (or straight out from where
    /// it stops), a little way on, round the region's corners if it has to, then along its own points.
    fn leave(&self, h: &Hand, feet: Ft, road: &str, line: &[(f64, At)]) -> (Option<At>, Vec<(f64, At)>) {
        let to = |q: Ft| { let p = self.spot(h.square, q[0], q[1]); [p.0, p.1] };
        let back = |p: At| { let f = self.feet(h.square, p[0], p[1]); [f.0, f.1] };
        let onward = back(line.iter().find(|p| p.0 > 12.0).unwrap_or(&line[line.len() - 1]).1);
        let own = list(&h.text, "roads").iter().find(|r| text(r, "name") == road).map(|r| pairs(&r["points"]));
        let mut at = feet;
        let mut dir = unit([onward[0] - feet[0], onward[1] - feet[1]]);
        let mut pre = None;
        if let Some((a, i)) = own.iter().flat_map(|l| [l.clone(), l.iter().rev().copied().collect()]).filter_map(|l| crossing(&l)).min_by(|a, b| (a.0[0] - feet[0]).hypot(a.0[1] - feet[1]).total_cmp(&(b.0[0] - feet[0]).hypot(b.0[1] - feet[1]))).filter(|(a, _)| (a[0] - feet[0]).hypot(a[1] - feet[1]) < 1200.0) {
            dir = unit([a[0] - i[0], a[1] - i[1]]);
            at = a;
            pre = Some(to([a[0] - dir[0] * 1450.0, a[1] - dir[1] * 1450.0]));
        } else {
            // it stops inside: on from the edge, straight ahead of it
            let t = (0..2).map(|k| if dir[k] > 0.0 { (HALF - at[k]) / dir[k] } else { (-HALF - at[k]) / dir[k].min(-1e-9) }).fold(f64::MAX, f64::min).max(0.0);
            at = [(at[0] + dir[0] * t).clamp(-HALF, HALF), (at[1] + dir[1] * t).clamp(-HALF, HALF)];
        }
        // (straight enough out not to run along the edge)
        let edge = if HALF - at[0].abs() < HALF - at[1].abs() { [at[0].signum(), 0.0] } else { [0.0, at[1].signum()] };
        let out = unit([dir[0] + edge[0] * 0.35, dir[1] + edge[1] * 0.35]);
        let mut feet = vec![at, [at[0] + out[0] * 3200.0, at[1] + out[1] * 3200.0]];
        let rest: Vec<(f64, Ft)> = line.iter().map(|p| (p.0, back(p.1))).skip_while(|(m, q)| *m < 1.6 || q[0].abs().max(q[1].abs()) < HALF + 6000.0).collect();
        let goal = rest.first().map(|r| r.1).unwrap_or(onward);
        for _ in 0..3 {
            let a = feet[feet.len() - 1];
            let hits = (1..60).any(|k| { let t = k as f64 / 60.0; lerp(a[0], goal[0], t).abs().max(lerp(a[1], goal[1], t).abs()) < HALF + 1800.0 });
            if !hits {
                break;
            }
            let c = HALF + 5200.0;
            let corner = [[c, c], [c, -c], [-c, c], [-c, -c]].into_iter().filter(|q| feet.iter().all(|f| (f[0] - q[0]).hypot(f[1] - q[1]) > 100.0)).min_by(|p, q| {
                let cost = |p: &Ft| (p[0] - a[0]).hypot(p[1] - a[1]) + (p[0] - goal[0]).hypot(p[1] - goal[1]) + if (1..30).any(|k| { let t = k as f64 / 30.0; lerp(a[0], p[0], t).abs().max(lerp(a[1], p[1], t).abs()) < HALF + 1000.0 }) { 1e6 } else { 0.0 };
                cost(p).total_cmp(&cost(q))
            });
            feet.extend(corner);
        }
        // the miles are the plan's own, so what stands along the road keeps its mile
        let end = rest.first().map(|r| r.0).unwrap_or(line[line.len() - 1].0);
        let mut gone = vec![0.0];
        for k in 1..=feet.len() {
            let b = if k < feet.len() { feet[k] } else { goal };
            gone.push(gone[k - 1] + (b[0] - feet[k - 1][0]).hypot(b[1] - feet[k - 1][1]));
        }
        let all = gone[feet.len()].max(1.0);
        let near = line[0].1[1];
        let mut new: Vec<(f64, At)> = feet.iter().zip(&gone).map(|(q, g)| (g / all * end, { let p = to(*q); [p[0], near + wrap(p[1] - near)] })).collect();
        let skip = line.len() - rest.len();
        new.extend(line[skip..].iter().copied());
        (pre, new)
    }
}

/// Where a line of a region's comes to its edge, walking from its start inward: the crossing, and the spot before it.
fn crossing(l: &[Ft]) -> Option<(Ft, Ft)> {
    let out = |q: &Ft| q[0].abs().max(q[1].abs()) - HALF;
    if l.len() < 2 || out(&l[0]) < 0.0 {
        return None;
    }
    let k = l.iter().position(|q| out(q) < 0.0)?;
    let (mut a, mut b) = (l[k - 1], l[k]);
    let inner = b;
    for _ in 0..40 {
        let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
        if out(&m) > 0.0 { a = m } else { b = m }
    }
    Some((a, inner))
}

impl Way {
    fn wide(&self) -> f64 {
        match self.kind.as_str() { "paved" => 26.0, "sand" => 20.0, "ice" => 18.0, _ => 14.0 }
    }
    /// The spot at a mile of the plan's straight legs.
    fn leg(&self, m: f64) -> At {
        let k = self.line.partition_point(|p| p.0 <= m).clamp(1, self.line.len() - 1);
        let ((a, p), (b, q)) = (self.line[k - 1], self.line[k]);
        let t = ((m - a) / (b - a).max(1e-9)).clamp(0.0, 1.0);
        [lerp(p[0], q[0], t), lerp(p[1], q[1], t)]
    }
    /// The road itself at a mile: the legs with their corners rounded, wandering gently from side to side.
    fn point(&self, m: f64) -> At {
        let m = m.clamp(0.0, self.miles);
        let end = m.min(self.miles - m);
        let w = (end * 0.6).min(1.6);
        let mut p = [0.0; 2];
        for (k, s) in [(-1.0, 1.0), (-0.6, 2.0), (-0.25, 3.0), (0.25, 3.0), (0.6, 2.0), (1.0, 1.0)] {
            let q = self.leg(m + k * w);
            p = [p[0] + q[0] * s / 12.0, p[1] + q[1] * s / 12.0];
        }
        let d = unit(off(self.leg(m - 1.0), self.leg(m + 1.0)));
        let calm = smooth(0.3, 4.0, end);
        let side = calm * ((noise1(m / 5.6, self.seed) - 0.5) * 6200.0 + (noise1(m / 1.9, self.seed + 1) - 0.5) * 2300.0 + (noise1(m / 0.7, self.seed + 2) - 0.5) * 460.0);
        let q = step(p, [-d[1] * side, d[0] * side]);
        [q[0], wrap(q[1])]
    }
    /// Which way it runs there.
    fn way(&self, m: f64) -> Ft {
        unit(off(self.point(m - 0.04), self.point(m + 0.04)))
    }
}

// ------------------------------------------------------------------------------------------------ what stands along the roads

impl Planet {
    /// Every place on the great roads: the ones written by hand, the great cities not built yet, the harbors, and the
    /// rows' places (each found from its row's rule and named from its people's names).
    fn set_stops(&mut self, plan: &Value, places: &Value) {
        let of_road: HashMap<String, usize> = self.roads.iter().enumerate().map(|(k, r)| (r.name.clone(), k)).collect();
        let mut used: HashSet<String> = HashSet::new();
        for p in list(places, "places") {
            used.insert(text(p, "name").to_lowercase());
        }
        for h in &self.hands {
            for k in ["towns", "castles", "rivers", "lakes", "woods", "lairs", "eggs", "things", "hills"] {
                used.extend(list(&h.text, k).iter().map(|v| text(v, "name").to_lowercase()));
            }
        }
        let mut stops = Vec::new();
        for p in list(places, "places") {
            let Some(road) = of_road.get(&text(p, "road")) else { continue };
            stops.extend(self.a_stop(text(p, "name"), &text(p, "kind"), *road, num(p, "mile"), num(p, "people"), text(p, "about"), &text(p, "look"), word(&text(p, "id"))));
        }
        let ends = |name: &str| list(plan, "roads").iter().filter(|r| text(r, "kind") != "sea").find_map(|r| {
            let k = *of_road.get(&text(r, "name"))?;
            if text(r, "from") == name && r.get("joins_at_start").is_none() { Some((k, 0.0)) } else if text(r, "to") == name && r.get("joins_at_end").is_none() { Some((k, self.roads[k].miles)) } else { None }
        });
        for (key, kind) in [("cities", "city"), ("harbors", "harbor")] {
            for c in list(plan, key) {
                if c["built"].as_bool() == Some(true) {
                    continue;
                }
                let name = text(c, "name");
                let Some((road, mile)) = ends(&name) else { continue };
                let at = self.roads[road].point(mile);
                if kind == "harbor" && (stops.iter().any(|s: &Stop| far(s.at, at) < 3.0 * MILE) || self.hand_near(at).is_some_and(|h| h.2 < 6000.0)) {
                    continue;
                }
                stops.extend(self.a_stop(name.clone(), kind, road, mile, num(c, "people"), text(c, "line"), "", word(&name)));
            }
        }
        for r in list(places, "rows") {
            let Some(road) = of_road.get(&text(r, "road")) else { continue };
            let names = &places["names"][text(r, "names_from")];
            let id = word(&text(r, "id"));
            let kinds: Vec<(String, f64)> = r["kinds"].as_object().into_iter().flatten().map(|(k, v)| (k.clone(), v.as_f64().unwrap_or(0.0))).collect();
            let mut bare = false;
            for i in 0..num(r, "count") as u64 {
                let key = mix(id, i);
                let mile = (num(r, "from_mile") + i as f64 * num(r, "every_miles") + (rnd(key, 1) - 0.5) * 6.0).clamp(2.0, self.roads[*road].miles - 2.0);
                let fits: Vec<&(String, f64)> = kinds.iter().filter(|k| !bare || !matches!(k.0.as_str(), "shrine" | "ruin")).collect();
                let mut pick = rnd(key, 2) * fits.iter().map(|k| k.1).sum::<f64>();
                let Some(kind) = fits.iter().find(|k| { pick -= k.1; pick <= 0.0 }).or(fits.last()).map(|k| k.0.clone()) else { continue };
                bare = matches!(kind.as_str(), "shrine" | "ruin");
                let w = |k: &str| list(names, k).iter().filter_map(|v| v.as_str()).collect::<Vec<_>>();
                let (first, last) = match kind.as_str() { "inn" => (w("inn_first"), w("inn_last")), "village" => (w("first"), w("village")), "town" => (w("first"), w("town")), _ => (w("first"), Vec::new()) };
                if first.is_empty() {
                    continue;
                }
                let own = match kind.as_str() { "shrine" => "Shrine", "watchtower" => "Watch", "ruin" => "Ruin", "camp" => "Camp", "market" => "Market", "monastery" => "Abbey", _ => "Fort" };
                let name = (0..200u64).map(|t| {
                    let a = first[(rnd(key, 3) * first.len() as f64) as usize % first.len()];
                    let a = if t == 0 { a } else { first[((rnd(key, 3) * first.len() as f64) as usize + t as usize) % first.len()] };
                    let b = if last.is_empty() { "" } else { last[((rnd(key, 4) * last.len() as f64) as usize + t as usize / first.len()) % last.len()] };
                    match kind.as_str() { "village" | "town" => format!("{a}{b}"), "inn" => format!("the {a} {b}"), _ => format!("the {a} {own}") }
                }).find(|n| !used.contains(&n.to_lowercase())).unwrap_or_else(|| format!("the {own}"));
                used.insert(name.to_lowercase());
                let people = match kind.as_str() { "town" => 1400.0 + 6000.0 * rnd(key, 5).powi(2), "village" => 110.0 + 600.0 * rnd(key, 5), "market" => 160.0, "fort" => 90.0, "monastery" => 60.0, _ => 10.0 };
                let look = if text(r, "names_from") == "dwarf" { "dwarf" } else if text(r, "names_from") == "lizardfolk" { "stilts" } else { "" };
                stops.extend(self.a_stop(name, &kind, *road, mile, people, String::new(), look, key));
            }
        }
        for (k, s) in stops.iter().enumerate() {
            self.by_stop.entry(self.cell_at(s.at)).or_default().push(k);
        }
        self.stops = stops;
    }

    #[allow(clippy::too_many_arguments)]
    fn a_stop(&self, name: String, kind: &str, road: usize, mile: f64, people: f64, about: String, look: &str, seed: u64) -> Option<Stop> {
        let way = &self.roads[road];
        let r = match kind { "city" => 1900.0, "town" => (760.0 + 8.5 * people.max(1.0).sqrt()).min(1800.0), "harbor" => 760.0, "village" => (250.0 + 14.0 * people.max(1.0).sqrt()).min(760.0), "market" => 380.0, "monastery" => 330.0, "fort" => 420.0, "watchtower" | "ruin" | "toll" => 200.0, "bridge" | "ferry" => 0.0, _ => 160.0 };
        // a town stands whole in one square: a little further along the road if it has to
        let mut mile = mile;
        if r > 0.0 {
            let fits = |m: f64| {
                let p = way.point(m);
                let f = self.feet(self.square_at(p[0], p[1]), p[0], p[1]);
                f.0.abs().max(f.1.abs()) + r + 260.0 < HALF
            };
            if let Some(m) = (0..60).map(|k| mile + if k % 2 == 0 { 1.0 } else { -1.0 } * ((k + 1) / 2) as f64 * 0.06).find(|m| (0.0..=way.miles).contains(m) && fits(*m)) {
                mile = m;
            }
        }
        let at = way.point(mile);
        if self.hand_near(at).is_some_and(|h| h.2 < r + 600.0) {
            return None;
        }
        let n = people.max(1.0).sqrt();
        let land = self.whose(at) as usize;
        let fields = [1.0, 0.6, 0.42, 0.7, 0.6, 0.0, 0.0][land.min(6)] * match kind { "city" => 11_000.0, "town" => (5400.0 + 36.0 * n).min(9000.0), "village" => 2900.0 + 75.0 * n, "harbor" => 3600.0, "market" => 2800.0, "monastery" => 2100.0, "inn" => 1500.0, "toll" => 1300.0, _ => 0.0 };
        // (what the place mostly is comes first: "elven halls...; dwarf stone houses toward the end" is the elves')
        let dwarf = (look.contains("dwarf") || look.contains("Khazrun")) && look.find("elven").is_none_or(|e| look.find("dwarf").is_some_and(|d| d < e));
        Some(Stop { way: way.way(mile), name, kind: kind.into(), road, mile, at, people, about, dwarf, stilt: look.contains("stilt"), r, fields, seed: seed % 1_000_000_007 })
    }

    // -------------------------------------------------------------------------------------------- the water

    /// Works out every square's land, height, band and running water: from the sea up, each square's water going to the
    /// lowest of its neighbours that has a way down, along the map's own rivers where it drew them.
    fn run_water(&mut self, rivers: Vec<Vec<At>>) {
        let total = self.band.len();
        // land and sea
        let mut land = vec![false; total];
        for row in 0..ROWS {
            for col in 0..self.cols[row as usize] {
                let p = [(row as f64 + 0.5) * DLAT - 90.0, (col as f64 + 0.5) * 360.0 / self.cols[row as usize] as f64 - 180.0];
                let cell = self.start[row as usize] + col as usize;
                land[cell] = self.meet_hand(p, self.shore(p)) > 0.0;
            }
        }
        for c in self.by_hand.keys() {
            land[*c] = true;
        }
        // how many squares from the sea
        let from = |pl: &Planet, first: Vec<usize>, ok: &dyn Fn(usize) -> bool, most: u8| {
            let mut far = vec![255u8; total];
            let mut now = first;
            now.iter().for_each(|c| far[*c] = 0);
            for d in 1..=most {
                let mut next = Vec::new();
                for c in now {
                    let (b, n) = pl.beside(c);
                    for q in &b[..n] {
                        if far[*q] == 255 && ok(*q) {
                            far[*q] = d;
                            next.push(*q);
                        }
                    }
                }
                now = next;
            }
            far
        };
        let shores: Vec<usize> = (0..total).filter(|c| !land[*c]).filter(|c| { let (b, n) = self.beside(*c); b[..n].iter().any(|q| land[*q]) }).collect();
        let sea = from(self, shores, &|c| land[c], 250);
        // the map's rivers, square by square, from their springs to the sea; a bridge's place pulls its river to it
        let mut rivers = rivers;
        for s in self.stops.iter().filter(|s| s.kind == "bridge" || s.kind == "ferry") {
            let best = |ls: &[Vec<At>]| ls.iter().enumerate().map(|(k, l)| { let (d, s, _) = off_line(s.at, l); (d, k, s) }).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap_or((f64::MAX, 0, 0));
            let (r, l) = (best(&rivers), best(&self.lava));
            if l.0.min(r.0) > 14.0 * MILE {
                self.passes.insert(self.cell_at(s.at), s.at);
            } else if l.0 < r.0 {
                self.lava[l.1].insert(l.2 + 1, s.at);
            } else {
                rivers[r.1].insert(r.2 + 1, s.at);
            }
        }
        let bridged: HashSet<usize> = self.passes.keys().copied().collect();
        let mut forced: HashMap<usize, usize> = HashMap::new();
        let mut drawn: HashSet<usize> = HashSet::new();
        for l in &rivers {
            let mut last: Option<usize> = None;
            for w in l.windows(2) {
                let n = (far(w[0], w[1]) / 1500.0).ceil() as usize;
                for k in 0..n {
                    let t = k as f64 / n as f64;
                    let p = [lerp(w[0][0], w[1][0], t), lerp(w[0][1], w[1][1], t)];
                    let c = self.cell_at(p);
                    if last == Some(c) {
                        // (pass by the middle of its way through the square)
                        if !self.stops_at(c) && far(p, self.mid(c)) < self.passes.get(&c).map(|q| far(*q, self.mid(c))).unwrap_or(f64::MAX) {
                            self.passes.insert(c, p);
                        }
                        continue;
                    }
                    if !land[c] || self.near_hand.get(&c).is_some() {
                        last = None;
                        continue;
                    }
                    if drawn.insert(c) {
                        self.passes.entry(c).or_insert(p);
                        if let Some(b) = last {
                            let (q, n) = self.beside(b);
                            if q[..n].contains(&c) {
                                forced.entry(b).or_insert(c);
                            }
                        }
                    } else if let Some(b) = last.filter(|b| forced.get(&c) != Some(b)) {
                        forced.entry(b).or_insert(c);
                    }
                    last = Some(c);
                }
            }
        }
        for s in self.stops.iter().filter(|s| s.kind == "bridge" || s.kind == "ferry") {
            self.passes.insert(self.cell_at(s.at), s.at);
        }
        // heights: the map's, held down near the sea and round the regions built by hand
        let mut high = vec![0f32; total];
        for c in 0..total {
            if land[c] {
                let p = self.mid(c);
                let h = self.map_height(p).max(30.0);
                let s = sea[c].min(60) as f64;
                let steep = if self.whose(p) == AURELAN { 2600.0 } else { 260.0 };
                high[c] = h.min(35.0 + steep * s.powf(1.35)) as f32;
            }
        }
        for h in &self.hands {
            for c in self.cells_near(h.mid, SIDE * 9.0) {
                if land[c] {
                    let d = far(h.mid, self.mid(c)) / SIDE;
                    high[c] = lerp(h.base, high[c] as f64, smooth(1.7, 8.5, d)) as f32;
                }
            }
        }
        // bands
        let near_river = if self.bands.iter().any(|b| b.holds.river.is_some()) { from(self, drawn.iter().copied().collect(), &|c| land[c], 6) } else { vec![255; total] };
        for c in 0..total {
            if land[c] {
                self.band[c] = self.band_at(self.mid(c), high[c] as f64, sea[c] as f64 * 6.0, near_river[c] as f64 * 6.0);
            }
        }
        // from the sea up
        let mut order: Vec<u32> = Vec::with_capacity(total / 3);
        let mut wait: Vec<Vec<u32>> = vec![Vec::new(); 20_001];
        let mut down = vec![0u8; total];
        let key = |h: f32| (h as usize).min(20_000);
        for j in self.joins.iter().filter(|j| j.enters && !j.lava && land[j.cell]) {
            // (closed until the rest has found its way to the sea: what leaves a region must never come round to it again)
            down[j.cell] = 255;
        }
        for c in self.by_hand.keys() {
            down[*c] = 254;
        }
        for c in 0..total {
            if land[c] && sea[c] == 1 && down[c] == 0 && !forced.contains_key(&c) {
                let (b, n) = self.beside(c);
                if let Some(k) = b[..n].iter().position(|q| !land[*q]) {
                    down[c] = k as u8 + 1;
                    wait[key(high[c])].push(c as u32);
                }
            }
        }
        for held in [true, false] {
            if !held {
                // (whatever a broken river line cut off finds its own way)
                for c in 0..total {
                    if land[c] && down[c] == 0 {
                        let (b, n) = self.beside(c);
                        if let Some(k) = b[..n].iter().position(|q| !land[*q] || (down[*q] != 0 && down[*q] != 254)) {
                            down[c] = k as u8 + 1;
                            wait[key(high[c])].push(c as u32);
                        }
                    }
                }
            }
            for k in 0..wait.len() {
                while let Some(c) = wait[k].pop() {
                    order.push(c);
                    let (b, n) = self.beside(c as usize);
                    for q in &b[..n] {
                        if !land[*q] || down[*q] != 0 || (held && forced.get(q).is_some_and(|f| *f != c as usize)) {
                            continue;
                        }
                        let (e, m) = self.beside(*q);
                        if let Some(i) = e[..m].iter().position(|x| *x == c as usize) {
                            down[*q] = i as u8 + 1;
                            wait[key(high[*q]).max(k)].push(*q as u32);
                        }
                    }
                }
            }
        }
        self.down = down;
        let mut on: HashSet<usize> = HashSet::new();
        for j in self.joins.iter().filter(|j| !j.enters && !j.lava) {
            let mut c = j.cell;
            while on.insert(c) {
                match self.runs_to(c) { Some(d) if land[d] => c = d, _ => break }
            }
        }
        // the water that comes into a region: the land behind its square, away from the region
        for k in 0..self.joins.len() {
            let j = &self.joins[k];
            if !j.enters || j.lava {
                continue;
            }
            let (b, n) = self.beside(j.cell);
            let up = b[..n].iter().copied().filter(|q| land[*q] && !on.contains(q) && self.down[*q] != 254 && self.down[*q] != 255).max_by(|p, q| {
                let on = |c: usize| { let d = unit(off(j.at, self.mid(c))); d[0] * j.dir[0] + d[1] * j.dir[1] };
                on(*p).total_cmp(&on(*q))
            });
            if let Some(q) = up {
                let (b, n) = self.beside(q);
                let cell = j.cell;
                if let Some(i) = b[..n].iter().position(|x| *x == cell) {
                    self.down[q] = i as u8 + 1;
                }
            }
        }
        // a named bridge stands over a river, not at its spring: some land above it drains to it
        for first in &bridged {
            let mut c = *first;
            for _ in 0..4 {
                let (b, n) = self.beside(c);
                if let Some(up) = b[..n].iter().copied().find(|q| land[*q] && self.runs_to(*q) == Some(c)) {
                    c = up;
                    continue;
                }
                let (mut below, mut d) = (HashSet::new(), c);
                while below.insert(d) {
                    match self.runs_to(d) { Some(e) if land[e] => d = e, _ => break }
                }
                let on = self.runs_to(c).map(|d| off(self.mid(d), self.mid(c))).unwrap_or([1.0, 0.0]);
                let free = b[..n].iter().copied().filter(|q| land[*q] && !below.contains(q) && self.down[*q] < 15 && !self.near_hand.contains_key(q) && !drawn.contains(q));
                let Some(q) = free.max_by(|p, q| { let k = |x: usize| { let d = unit(off(self.mid(c), self.mid(x))); d[0] * on[0] + d[1] * on[1] }; k(*p).total_cmp(&k(*q)) }) else { break };
                let (b, n) = self.beside(q);
                let Some(i) = b[..n].iter().position(|x| *x == c) else { break };
                self.down[q] = i as u8 + 1;
                c = q;
            }
        }
        // rain runs together on its way down, and cuts its valleys
        for c in 0..total {
            if land[c] {
                self.flow[c] = self.bands[self.band[c] as usize].rain + if drawn.contains(&c) { 12.0 } else if bridged.contains(&c) { 7.0 } else { 0.0 };
            }
        }
        for j in self.joins.iter().filter(|j| !j.lava) {
            self.flow[j.cell] += if j.enters { 1.0 } else { flow_for(j.width) };
        }
        self.high = high.iter().map(|h| *h as i16).collect();
        let mut water: Vec<f32> = high.clone();
        for c in 0..total {
            if land[c] {
                let m = self.mid(c);
                water[c] = water[c].min(self.lift(m[0], m[1]) as f32).max(2.0);
            }
        }
        for c in order.iter().rev() {
            let c = *c as usize;
            if let Some(d) = self.runs_to(c) {
                if land[d] {
                    self.flow[d] += self.flow[c];
                    water[d] = water[d].min((water[c] - 0.5).max(1.0));
                }
            }
        }
        for j in self.joins.iter().filter(|j| j.enters && !j.lava) {
            // (the greatest brought down to its width there, the least springs as they were)
            let (most, all) = (flow_for(j.width).max(RIVER * 1.2), self.flow[j.cell]);
            let ease = (most / RIVER).ln() / (all / RIVER).ln().max(1e-6);
            let mut up = vec![j.cell];
            while let Some(c) = up.pop().filter(|_| all > most) {
                if self.flow[c] > RIVER {
                    self.flow[c] = RIVER * (self.flow[c] / RIVER).powf(ease);
                }
                let (b, n) = self.beside(c);
                up.extend(b[..n].iter().copied().filter(|q| land[*q] && self.runs_to(*q) == Some(c)));
            }
        }
        for first in &bridged {
            let mut c = *first;
            for k in 0..5 {
                self.flow[c] = self.flow[c].max(7.0 * (1.0 - k as f32 / 5.5));
                let (b, n) = self.beside(c);
                let Some(up) = b[..n].iter().copied().filter(|q| land[*q] && self.runs_to(*q) == Some(c)).max_by(|p, q| self.flow[*p].total_cmp(&self.flow[*q]).then(p.cmp(q))) else { break };
                c = up;
            }
        }
        // and no less: a river too small for it has springs enough on the way
        for j in self.joins.iter().filter(|j| j.enters && !j.lava) {
            let need = flow_for(j.width);
            let mut c = j.cell;
            for k in 0..14 {
                self.flow[c] = self.flow[c].max(need * (1.0 - k as f32 / 14.0).powi(2));
                let (b, n) = self.beside(c);
                let Some(up) = b[..n].iter().copied().filter(|q| land[*q] && self.runs_to(*q) == Some(c)).max_by(|p, q| self.flow[*p].total_cmp(&self.flow[*q]).then(p.cmp(q))) else { break };
                c = up;
            }
        }
        for c in 0..total {
            if land[c] && self.flow[c] >= RIVER && !self.near_hand.contains_key(&c) {
                self.high[c] = self.high[c].min(water[c] as i16 + 14);
            }
        }
        self.water = water.iter().map(|w| *w as i16).collect();
        for c in 0..total {
            if !land[c] {
                self.water[c] = 0;
            }
        }
        self.sea = sea;
    }
    fn stops_at(&self, cell: usize) -> bool {
        self.by_stop.get(&cell).is_some_and(|s| s.iter().any(|k| matches!(self.stops[*k].kind.as_str(), "bridge" | "ferry")))
    }
}

// ------------------------------------------------------------------------------------------------ round one square

/// A stretch of river from one square's meeting place to the next.
struct Reach {
    id: (u8, usize),
    /// The stretch it runs on into, if it's that one's main water.
    next: Option<(u8, usize)>,
    line: Vec<At>,
    wide: [f64; 2],
    /// The water's height at its two ends (feet above the sea).
    high: [f64; 2],
    lava: bool,
    name: u64,
    b: [f64; 4],
}

struct Lake {
    at: At,
    ring: Vec<At>,
    /// Feet across, about.
    r: f64,
    high: f64,
    lava: bool,
    name: String,
}

struct Track {
    name: String,
    line: Vec<At>,
    wide: f64,
}

struct Rise {
    line: Vec<At>,
    high: f64,
    wide: f64,
    sharp: f64,
    mesa: bool,
    name: String,
}

struct Field {
    ring: Vec<At>,
    kind: &'static str,
    size: f64,
    angle: f64,
    name: String,
}

/// Everything of the planet's near one square.
struct Near<'a> {
    pl: &'a Planet,
    square: Square,
    /// Each great road near: which, its spots, and their miles.
    roads: Vec<(usize, Vec<At>, Vec<f64>)>,
    /// (numbers in `Planet::stops`)
    stops: Vec<usize>,
    marks: Vec<usize>,
    reaches: Vec<Reach>,
    lakes: Vec<Lake>,
    fields: Vec<Field>,
    tracks: Vec<Track>,
    rises: Vec<Rise>,
}

/// A grid of fixed spots over the planet, `size` feet apart, each moved about in its own cell: those within `reach`
/// feet of a spot, each with its own number.
fn scattered(p: At, size: f64, salt: u64, reach: f64) -> Vec<(At, u64)> {
    let high = size / FT_DEG;
    let mut out = Vec::new();
    let (a, b) = (((p[0] + 90.0 - reach / FT_DEG) / high).floor() as i64 - 1, ((p[0] + 90.0 + reach / FT_DEG) / high).floor() as i64 + 1);
    for j in a..=b {
        let la = (j as f64 + 0.5) * high - 90.0;
        if la.abs() > 89.9 {
            continue;
        }
        let n = (360.0 * la.to_radians().cos() * FT_DEG / size).round().max(1.0) as i64;
        let i = ((wrap(p[1]) + 180.0) / 360.0 * n as f64).floor() as i64;
        let w = (reach / size).ceil() as i64 + 1;
        for k in i - w..=i + w {
            let key = mix(mix(j as u64, k.rem_euclid(n) as u64), salt);
            let q = [(j as f64 + 0.12 + 0.76 * rnd(key, 1)) * high - 90.0, wrap((k as f64 + 0.12 + 0.76 * rnd(key, 2)) * 360.0 / n as f64 - 180.0)];
            if far(p, q) < reach {
                out.push((q, key));
            }
        }
    }
    out
}

/// A line's middle stretches smoothed into a curve through its spots.
fn curve(a: At, b: At, ta: Ft, tb: Ft, n: usize) -> Vec<At> {
    let d = off(a, b);
    // (never so hard a bend that it loops)
    let ease = |t: Ft| { let k = (d[0].hypot(d[1]) * 0.85 / t[0].hypot(t[1]).max(1.0)).min(1.0); [t[0] * k, t[1] * k] };
    let (ta, tb) = (ease(ta), ease(tb));
    (0..=n).map(|k| {
        let t = k as f64 / n as f64;
        let (t2, t3) = (t * t, t * t * t);
        let (h1, h2, h3) = (t3 - 2.0 * t2 + t, -2.0 * t3 + 3.0 * t2, t3 - t2);
        step(a, [h1 * ta[0] + h2 * d[0] + h3 * tb[0], h1 * ta[1] + h2 * d[1] + h3 * tb[1]])
    }).collect()
}

impl<'a> Near<'a> {
    fn new(pl: &'a Planet, square: Square) -> Near<'a> {
        let mid = pl.mid(pl.cell(square));
        let mut n = Near { pl, square, roads: Vec::new(), stops: Vec::new(), marks: Vec::new(), reaches: Vec::new(), lakes: Vec::new(), fields: Vec::new(), tracks: Vec::new(), rises: Vec::new() };
        let wide = pl.cells_near(mid, SIDE * 3.6);
        n.find_roads(&wide);
        n.stops = wide.iter().flat_map(|c| pl.by_stop.get(c).into_iter().flatten().copied()).collect();
        n.stops.sort_unstable();
        n.marks = wide.iter().flat_map(|c| pl.by_mark.get(c).into_iter().flatten().copied()).collect();
        n.marks.sort_unstable();
        n.find_rivers(&wide, mid);
        n.find_lakes(mid);
        n.find_fields();
        n
    }

    fn find_roads(&mut self, cells: &[usize]) {
        let mut miles: HashMap<usize, Vec<f64>> = HashMap::new();
        for c in cells {
            for (r, m) in self.pl.by_road.get(c).into_iter().flatten() {
                miles.entry(*r).or_default().push(*m);
            }
        }
        let mut all: Vec<_> = miles.into_iter().collect();
        all.sort_by_key(|a| a.0);
        for (r, mut m) in all {
            let way = &self.pl.roads[r];
            m.sort_by(f64::total_cmp);
            let mut k = 0;
            while k < m.len() {
                let mut e = k;
                while e + 1 < m.len() && m[e + 1] - m[e] < 4.0 {
                    e += 1;
                }
                // (in blocks of 2 miles of its own, so every square draws it with the same points)
                let (a, b) = ((m[k] / 2.0).floor() as i64, (m[e] / 2.0).floor() as i64);
                let (mut line, mut at): (Vec<At>, Vec<f64>) = (Vec::new(), Vec::new());
                for block in a..=b {
                    let ms: Vec<f64> = (0..=16).map(|i| (block as f64 * 2.0 + i as f64 * 0.125).min(way.miles)).collect();
                    let pts: Vec<At> = ms.iter().map(|m| way.point(*m)).collect();
                    for q in fewer(&pts, 7.0) {
                        if line.last() != Some(&q) {
                            at.push(ms[pts.iter().position(|p| *p == q).unwrap_or(0)]);
                            line.push(q);
                        }
                    }
                }
                if at[0] <= 0.0 {
                    if let Some(q) = way.into[0] {
                        line.insert(0, q);
                        at.insert(0, 0.0);
                    }
                }
                if at[at.len() - 1] >= way.miles {
                    if let Some(q) = way.into[1] {
                        line.push(q);
                        at.push(way.miles);
                    }
                }
                if line.len() > 1 {
                    self.roads.push((r, line, at));
                }
                k = e + 1;
            }
        }
    }

    /// The nearest great road: how far its middle is, which one, and which way it runs there.
    fn road(&self, p: At) -> (f64, usize, Ft) {
        let mut best = (f64::MAX, 0, [1.0, 0.0]);
        for (r, line, _) in &self.roads {
            let (d, k, _) = off_line(p, line);
            if d < best.0 {
                best = (d, *r, unit(off(line[k], line[k + 1])));
            }
        }
        best
    }
    /// The nearest place on the roads, by how far a spot is from its last houses.
    fn stop(&self, p: At) -> (f64, Option<&Stop>) {
        self.stops.iter().map(|k| &self.pl.stops[*k]).map(|s| (far(p, s.at) - s.r, Some(s))).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap_or((f64::MAX, None))
    }
    fn mark(&self, p: At) -> f64 {
        self.marks.iter().map(|k| &self.pl.marks[*k]).map(|m| far(p, m.at) - (m.across / 2.0).clamp(200.0, 3500.0)).fold(f64::MAX, f64::min)
    }
    /// The shore, with firm ground under the roads and the towns.
    fn land(&self, p: At) -> f64 {
        let mut l = self.pl.shore(p);
        if l < 5000.0 {
            l = l.max(2600.0 - self.road(p).0);
            for k in &self.stops {
                let s = &self.pl.stops[*k];
                l = l.max(s.r * 1.4 + 900.0 - far(p, s.at));
            }
            for k in &self.marks {
                let m = &self.pl.marks[*k];
                l = l.max((m.across / 2.0).min(3000.0) + 500.0 - far(p, m.at));
            }
        }
        self.pl.meet_hand(p, l)
    }
    /// How far outside the nearest region built by hand (feet).
    fn hand(&self, p: At) -> f64 {
        self.pl.hand_near(p).map(|h| h.2).unwrap_or(f64::MAX)
    }
    /// How far from the nearest river's bank, looking no further than `most`.
    fn river(&self, p: At, most: f64) -> f64 {
        self.reaches.iter().filter(|r| r.near(p, most)).map(|r| { let (d, k, t) = off_line(p, &r.line); d - r.wide_at((k as f64 + t) / (r.line.len() - 1) as f64) / 2.0 }).fold(most, f64::min)
    }
    fn lake(&self, p: At, most: f64) -> f64 {
        self.lakes.iter().filter(|l| far(p, l.at) < l.r * 1.8 + most).map(|l| -inside_ring(p, &l.ring)).fold(most, f64::min)
    }
    /// Whether a spot is dry, with so much room round it, off the great roads and clear of the steep hills.
    fn room(&self, p: At, r: f64) -> bool {
        self.dry(p, r) && self.road(p).0 > r + 30.0 && self.level(p, r) && self.tracks.iter().all(|t| off_line(p, &t.line).0 > r + t.wide / 2.0 + 8.0)
    }
    fn dry(&self, p: At, r: f64) -> bool {
        self.land(p) > r + 60.0 && self.river(p, r + 60.0) >= r + 40.0 && self.lake(p, r + 60.0) >= r + 40.0 && self.hand(p) > r + 200.0
    }
    fn level(&self, p: At, r: f64) -> bool {
        self.rises.iter().all(|h| h.high < 200.0 || (h.sharp == 0.0 && !h.mesa && h.high < 500.0) || off_line(p, &h.line).0 > r + h.wide * if h.high > 600.0 { 0.8 } else { 0.5 })
    }

    // -------------------------------------------------------------------------------------------- rivers

    /// Where the rivers of a square meet: a spot of its own, off the roads, or where the map's river or a named bridge is.
    fn meeting(&self, cell: usize) -> At {
        if let Some(p) = self.pl.passes.get(&cell) {
            if self.pl.stops_at(cell) {
                // (so that after the rivers' own wandering it lands on the bridge)
                let mut q = *p;
                for _ in 0..4 {
                    let w = self.wander(q);
                    let miss = off(w, *p);
                    q = step(q, miss);
                }
                return q;
            }
            return *p;
        }
        if let Some(j) = self.pl.joins.iter().find(|j| j.cell == cell && !j.lava) {
            return step(j.at, [j.dir[0] * 11_500.0, j.dir[1] * 11_500.0]);
        }
        let m = self.pl.mid(cell);
        let key = mix(cell as u64, 77);
        let mut p = step(m, [(rnd(key, 1) - 0.5) * SIDE * 0.5, (rnd(key, 2) - 0.5) * SIDE * 0.5]);
        for _ in 0..2 {
            let (d, r, way) = self.road(p);
            if d < 5500.0 && r < self.pl.roads.len() {
                // away from the road, toward the side of it that has more of the square
                let n = [-way[1], way[0]];
                let to = off(p, m);
                let near = self.roads.iter().filter(|q| q.0 == r).map(|q| off_line(m, &q.1)).min_by(|a, b| a.0.total_cmp(&b.0));
                let side = if near.is_some_and(|q| q.0 < 300.0) { if rnd(key, 3) < 0.5 { 1.0 } else { -1.0 } } else if to[0] * n[0] + to[1] * n[1] > 0.0 { 1.0 } else { -1.0 };
                p = step(p, [n[0] * side * (6000.0 - d), n[1] * side * (6000.0 - d)]);
            }
        }
        // (never out of its own square)
        let (row, col) = self.pl.row_col(cell);
        let s = Square { continent: 0, row, col };
        let f = self.pl.feet(s, p[0], p[1]);
        let c = self.pl.spot(s, f.0.clamp(-12_500.0, 12_500.0), f.1.clamp(-12_500.0, 12_500.0));
        [c.0, c.1]
    }
    /// The rivers' wandering: every spot moved a little, smoothly, so that rivers wind and still meet.
    fn wander(&self, p: At) -> At {
        let calm = smooth(0.0, 9000.0, self.hand(p)) * (0.35 + 0.65 * smooth(1200.0, 8000.0, self.road(p).0));
        let mut d = [0.0; 2];
        for (k, v) in d.iter_mut().enumerate() {
            let s = 401 + k as u64 * 10;
            *v = calm * ((noise(p, 13_000.0, s, 1) - 0.5) * 8200.0 + (noise(p, 4600.0, s + 3, 1) - 0.5) * 3700.0 + (noise(p, 1900.0, s + 5, 1) - 0.5) * 900.0);
        }
        step(p, d)
    }
    /// The river that brings a square most of its water.
    fn main_of(&self, cell: usize) -> Option<usize> {
        let (b, n) = self.pl.beside(cell);
        b[..n].iter().copied().filter(|q| self.pl.flow[*q] >= RIVER && self.pl.runs_to(*q) == Some(cell)).max_by(|a, b| self.pl.flow[*a].total_cmp(&self.pl.flow[*b]).then(a.cmp(b)))
    }
    /// Which river it is: the square its main water reaches the sea or a greater river in.
    fn stem(&self, cell: usize) -> u64 {
        let mut c = cell;
        for _ in 0..600 {
            match self.pl.runs_to(c) {
                Some(d) if self.pl.band[d] != 255 && self.main_of(d) == Some(c) => c = d,
                _ => break,
            }
        }
        mix(c as u64, 991)
    }

    fn find_rivers(&mut self, cells: &[usize], mid: At) {
        let pl = self.pl;
        let joins: Vec<usize> = (0..pl.joins.len()).filter(|k| far(mid, pl.joins[*k].at) < SIDE * 3.2).collect();
        let shown = |c: usize| pl.band[c] != 255 && !pl.by_hand.contains_key(&c) && (pl.flow[c] >= RIVER || pl.joins.iter().any(|j| j.cell == c && !j.lava));
        let mut spots: HashMap<usize, At> = HashMap::new();
        let mut reaches = Vec::new();
        let mut meet = |n: &Near, c: usize| *spots.entry(c).or_insert_with(|| n.meeting(c));
        let half = |v: Ft, k: f64| [v[0] * k, v[1] * k];
        for c in cells.iter().copied().filter(|c| shown(*c)) {
            let a = meet(self, c);
            let up = self.main_of(c);
            let enters = pl.joins.iter().find(|j| j.cell == c && j.enters && !j.lava);
            let start = if up.is_none() && !pl.joins.iter().any(|j| j.cell == c && !j.enters && !j.lava) { 9.0 } else { wide_for(pl.flow[c]) };
            let down = pl.runs_to(c);
            // which way it's going as it passes each meeting place
            let going = |n: &Near, meet: &mut dyn FnMut(&Near, usize) -> At, q: usize, to: Option<At>| -> Ft {
                let here = meet(n, q);
                let on = to.or_else(|| n.pl.runs_to(q).map(|d| meet(n, d)));
                let from = n.main_of(q).map(|u| meet(n, u));
                match (from, on) { (Some(f), Some(t)) => half(off(f, t), 0.5), (None, Some(t)) => off(here, t), (Some(f), None) => off(f, here), _ => [0.0, 0.0] }
            };
            let (mut line, end, last, next) = if let Some(j) = enters.filter(|_| down.is_none()) {
                let t = half(j.dir, -7000.0);
                let ta = going(self, &mut meet, c, Some(j.at));
                (curve(a, j.at, ta, t, 40), j.width, pl.hands[j.hand].base + j.level, None)
            } else if let Some(d) = down {
                let b = meet(self, d);
                let main = self.main_of(d) == Some(c);
                let ta = going(self, &mut meet, c, None);
                let tb = if pl.band[d] == 255 { off(a, b) } else { let g = going(self, &mut meet, d, None); if main { g } else { let o = off(a, b); [o[0] * 0.7 + g[0] * 0.3, o[1] * 0.7 + g[1] * 0.3] } };
                let end = if main { wide_for(pl.flow[d]) } else { wide_for(pl.flow[c]) };
                (curve(a, b, ta, tb, 48), end, pl.water[d] as f64, (main && shown(d)).then_some((0, d)))
            } else {
                continue;
            };
            line.iter_mut().for_each(|p| *p = self.wander(*p));
            if down.is_some_and(|d| pl.band[d] == 255) {
                // out into the sea, however far off the shore is
                let mut p = line[line.len() - 1];
                for _ in 0..40 {
                    let l = self.land(p);
                    if l < -1800.0 {
                        break;
                    }
                    let g = [self.land(step(p, [700.0, 0.0])) - l, self.land(step(p, [0.0, 700.0])) - l];
                    let on = off(line[line.len() - 2], p);
                    let v = if g[0].hypot(g[1]) > 1.0 { unit(g) } else { unit([-on[0], -on[1]]) };
                    p = step(p, [-v[0] * 800.0, -v[1] * 800.0]);
                    line.push(p);
                }
                if let Some(k) = line.iter().position(|p| self.land(*p) < -1500.0) {
                    line.truncate(k + 1);
                }
            }
            // (round a region built by hand, never through it)
            if enters.is_none() || down.is_some() {
                for p in line.iter_mut() {
                    if let Some((h, q, _)) = pl.hand_near(*p) {
                        // (by a square with its corners well rounded, so it doesn't turn like a wall)
                        let m = (q[0].powi(4) + q[1].powi(4)).powf(0.25).max(1.0);
                        if m < HALF * 1.55 {
                            let k = lerp(HALF * 1.28, HALF * 1.55, m / (HALF * 1.55)) / m;
                            let to = pl.spot(h.square, q[0] * k, q[1] * k);
                            *p = [to.0, to.1];
                        }
                    }
                }
            }
            let mut line = fewer(&self.round_towns(line, end.max(start)), 22.0);
            if let Some(j) = enters.filter(|_| down.is_none()) {
                line.push(j.inside);
            }
            if line.len() > 1 {
                // (on the lava fields what runs isn't water)
                let molten = |c: usize| pl.band_of(c).name.contains("lava") && !pl.near_hand.contains_key(&c);
                let lava = molten(c);
                let wide = if lava { [start.min(170.0), end.min(170.0)] } else { [start, end] };
                let next = next.filter(|n| molten(n.1) == lava);
                reaches.push(Reach { id: (0, c), next, b: bounds(&line), line, wide, high: [pl.water[c] as f64, last], lava, name: self.stem(c) });
            }
        }
        // rivers leaving a region built by hand, and lava on both sides of one
        for k in joins {
            let j = &pl.joins[k];
            if j.lava {
                let mut line = vec![j.at];
                let mut p = j.at;
                let mut turn = j.dir[1].atan2(j.dir[0]);
                let key = mix(k as u64, 5);
                for i in 0..34 {
                    p = step(p, [turn.cos() * 1000.0, turn.sin() * 1000.0]);
                    // (it ends short of a road or a river)
                    if i > 1 && (self.road(p).0 < 1500.0 || reaches.iter().any(|r: &Reach| r.near(p, 900.0) && off_line(p, &r.line).0 < 900.0)) {
                        break;
                    }
                    line.push(p);
                    turn = j.dir[1].atan2(j.dir[0]) + (noise1(i as f64 / 5.0, key) - 0.5) * if i < 2 { 0.1 } else { 1.7 };
                }
                let mut line = fewer(&self.round_towns(line, j.width), 22.0);
                line.insert(0, j.inside);
                let high = pl.hands[j.hand].base + j.level;
                reaches.push(Reach { id: (1, k), next: None, b: bounds(&line), line, wide: [j.width, j.width * if j.enters { 0.3 } else { 0.6 }], high: [high, high], lava: true, name: mix(j.hand as u64, 17) });
            } else if !j.enters && shown(j.cell) {
                let b = meet(self, j.cell);
                let on = pl.runs_to(j.cell).map(|d| meet(self, d)).unwrap_or(b);
                let mut line = curve(j.at, b, half(j.dir, 9000.0), half(off(j.at, on), 0.5), 40);
                line.iter_mut().skip(1).for_each(|p| *p = self.wander(*p));
                let mut line = fewer(&self.round_towns(line, j.width), 22.0);
                line.insert(0, j.inside);
                reaches.push(Reach { id: (2, k), next: Some((0, j.cell)), b: bounds(&line), line, wide: [j.width, wide_for(pl.flow[j.cell])], high: [pl.hands[j.hand].base + j.level, pl.water[j.cell] as f64], lava: false, name: self.stem(j.cell) });
            }
        }
        // the map's own lava flows
        for (k, l) in pl.lava.iter().enumerate() {
            let mut last = None;
            for (s, w) in l.windows(2).enumerate() {
                let long = far(w[0], w[1]);
                let n = (long / 24_000.0).ceil().max(1.0) as usize;
                for i in 0..n {
                    let at = |t: f64| [lerp(w[0][0], w[1][0], t), lerp(w[0][1], w[1][1], t)];
                    let (a, b) = (at(i as f64 / n as f64), at((i + 1) as f64 / n as f64));
                    if far(mid, a).min(far(mid, b)) > SIDE * 3.6 {
                        last = None;
                        continue;
                    }
                    let mut line: Vec<At> = (0..=20).map(|t| self.wander([lerp(a[0], b[0], t as f64 / 20.0), lerp(a[1], b[1], t as f64 / 20.0)])).collect();
                    line = fewer(&self.round_towns(line, 150.0), 22.0);
                    let id = (3, k * 100_000 + s * 1000 + i);
                    if let Some(q) = last {
                        let r: &mut Reach = &mut reaches[q];
                        r.next = Some(id);
                    }
                    last = Some(reaches.len());
                    let m = pl.lift(a[0], a[1]);
                    reaches.push(Reach { id, next: None, b: bounds(&line), line, wide: [150.0, 150.0], high: [m, pl.lift(b[0], b[1])], lava: true, name: mix(k as u64, 23) });
                }
            }
        }
        self.reaches = reaches;
        // becks: little streams running in from the hills to either side
        let mut becks = Vec::new();
        for (n, r) in self.reaches.iter().enumerate() {
            if r.id.0 != 0 || r.lava || far(mid, r.line[0]) > SIDE * 1.9 {
                continue;
            }
            let key = mix(r.id.1 as u64, 1301);
            let wet = pl.bands[pl.band[r.id.1] as usize].rain as f64;
            for b in 0..3u64 {
                if rnd(key, b * 9) > wet * 0.62 {
                    continue;
                }
                let k = ((0.12 + 0.76 * rnd(key, b * 9 + 1)) * (r.line.len() - 1) as f64) as usize;
                let on = unit(off(r.line[k], r.line[(k + 1).min(r.line.len() - 1)]));
                let side = if rnd(key, b * 9 + 2) < 0.5 { 1.0 } else { -1.0 };
                // up from the river, a little back the way it came
                let turn = (on[0] * side - on[1] * 0.45).atan2(-on[1] * side - on[0] * 0.45);
                let long = 3500.0 + 8500.0 * rnd(key, b * 9 + 3);
                let mut p = r.line[k];
                let mut line = vec![p];
                let mut gone = 0.0;
                while gone < long {
                    let bend = turn + (noise1(gone / 1500.0, mix(key, b)) - 0.5) * 2.3;
                    p = step(p, [bend.cos() * 420.0, bend.sin() * 420.0]);
                    gone += 420.0;
                    let clear = self.reaches.iter().enumerate().all(|(m, q)| (m == n || q.id == r.next.unwrap_or(r.id)) && gone < 1800.0 || !q.near(p, 1300.0) || off_line(p, &q.line).0 > 1300.0)
                        && becks.iter().all(|q: &Reach| !q.near(p, 700.0) || off_line(p, &q.line).0 > 700.0);
                    if !clear || self.road(p).0 < 500.0 || self.stop(p).0 < 350.0 || self.land(p) < 900.0 || self.hand(p) < 1200.0 {
                        break;
                    }
                    line.push(p);
                }
                if gone < 1700.0 || line.len() < 4 {
                    continue;
                }
                line.reverse();
                let line = fewer(&line, 18.0);
                let t = k as f64 / (r.line.len() - 1) as f64;
                let high = lerp(r.high[0], r.high[1], t);
                becks.push(Reach { id: (4, r.id.1 * 3 + b as usize), next: None, b: bounds(&line), line, wide: [5.0, 9.0 + 9.0 * rnd(key, b * 9 + 4)], high: [high + 60.0, high], lava: false, name: mix(key, b + 70) });
            }
        }
        self.reaches.extend(becks);
    }
    /// A river's way bent round the towns it would run through.
    fn round_towns(&self, mut line: Vec<At>, wide: f64) -> Vec<At> {
        for k in &self.stops {
            let s = &self.pl.stops[*k];
            if s.r < 1.0 {
                continue;
            }
            let r = s.r * 1.06 + wide * 0.5 + 170.0;
            for p in line.iter_mut() {
                let d = off(s.at, *p);
                let l = d[0].hypot(d[1]).max(1.0);
                if l < r * 2.0 {
                    let to = r + l * 0.5;
                    *p = step(s.at, [d[0] / l * to, d[1] / l * to]);
                }
            }
        }
        line
    }

    // -------------------------------------------------------------------------------------------- lakes and fields

    fn find_lakes(&mut self, mid: At) {
        let mut lakes = Vec::new();
        for c in self.pl.cells_near(mid, SIDE * 1.7) {
            if self.pl.band[c] == 255 || self.pl.by_hand.contains_key(&c) {
                continue;
            }
            let b = self.pl.band_of(c);
            let key = mix(c as u64, 4001);
            if rnd(key, 1) > b.lakes {
                continue;
            }
            let river = self.reaches.iter().find(|r| r.id == (0, c));
            let (at, way, high) = match river {
                Some(r) => (r.line[0], unit(off(r.line[0], r.line[1])), r.high[0]),
                None => { let m = self.pl.mid(c); let a = rnd(key, 6) * TAU; let p = step(m, [(rnd(key, 2) - 0.5) * 20_000.0, (rnd(key, 3) - 0.5) * 20_000.0]); (p, [a.cos(), a.sin()], self.pl.lift(p[0], p[1]) - 10.0) }
            };
            let r = if river.is_some() { 700.0 + 2300.0 * rnd(key, 4).powi(2) } else { 350.0 + 1100.0 * rnd(key, 4).powi(2) };
            let ring = blob(at, r, way, 1.25 + 0.6 * rnd(key, 5), key);
            let ok = self.road(at).0 > r * 1.75 + 400.0 && self.stop(at).0 > r * 1.75 + 400.0 && self.mark(at) > r * 1.8 && self.hand(at) > r * 1.8 + 600.0 && ring.iter().all(|p| self.land(*p) > 700.0)
                && (river.is_some() || self.river(at, r * 1.8 + 400.0) >= r * 1.8 + 400.0);
            if ok {
                lakes.push(Lake { at, ring, r, high, lava: false, name: water_name(b.land, key, if r > 900.0 { "lake" } else { "pond" }) });
            }
        }
        // the lakes of the landmarks
        for k in &self.marks {
            let m = &self.pl.marks[*k];
            let r = match m.kind.as_str() { "lake" | "lagoon" => (m.across / 2.0).clamp(700.0, 5000.0), "oasis" => 500.0, "crater" | "sinkhole" => (m.across * 0.2).clamp(250.0, 2200.0), "volcano" | "lava falls" => (m.across * 0.05).clamp(250.0, 900.0), _ => continue };
            if self.river(m.at, r * 1.4) >= r * 1.4 && self.land(m.at) > r * 1.5 {
                let lava = matches!(m.kind.as_str(), "volcano" | "lava falls");
                lakes.push(Lake { at: m.at, ring: blob(m.at, r, [1.0, 0.0], 1.1, m.seed), r, high: self.pl.lift(m.at[0], m.at[1]) - 10.0, lava, name: if m.kind == "lake" || m.kind == "lagoon" { m.name.clone() } else { format!("the water of {}", m.name) } });
            }
        }
        self.lakes = lakes;
    }

    /// The fields round each town and village, in a few pieces split along its road and lanes, and the lanes out to its
    /// farms.
    fn find_fields(&mut self) {
        let (mut fields, mut tracks) = (Vec::new(), Vec::new());
        for k in &self.stops {
            let s = &self.pl.stops[*k];
            let key = mix(s.seed, 31);
            let land = self.pl.whose(s.at);
            let along = s.way[1].atan2(s.way[0]);
            let big = matches!(s.kind.as_str(), "city" | "town" | "village" | "harbor");
            // the lanes: one across the road through the middle, one side of it going on to the farms; now and then another
            let mut cuts = vec![along, along + TAU / 2.0];
            if big || s.kind == "market" {
                let lanes = if s.r > 700.0 { 4 } else { 2 + (rnd(key, 1) < 0.4) as usize };
                for i in 0..lanes {
                    let side = if i % 2 == 0 { 1.0 } else { -1.0 };
                    let mut turn = along + side * (TAU / 4.0 + (rnd(key, 10 + i as u64) - 0.5) * 0.7 + if i > 1 { 0.6 * side } else { 0.0 });
                    let first = turn;
                    let mut p = if i > 1 { step(s.at, [s.way[0] * s.r * 0.45 * side, s.way[1] * s.r * 0.45 * side]) } else { s.at };
                    let long = if i % 2 == 0 || s.r > 700.0 { s.r + (s.fields - s.r).max(900.0) * (0.45 + 0.4 * rnd(key, 20 + i as u64)) } else { s.r * 0.85 };
                    let mut line = vec![p];
                    let mut gone = 0.0;
                    while gone < long {
                        turn += (noise1(gone / 1100.0, mix(key, i as u64 + 40)) - 0.5) * if gone < s.r { 0.12 } else { 0.42 } + (first - turn) * 0.06;
                        p = step(p, [turn.cos() * 260.0, turn.sin() * 260.0]);
                        gone += 260.0;
                        if !self.dry(p, 60.0) || (gone > s.r && self.road(p).0 < 450.0) || self.stop(p).0 < 0.0 && far(p, s.at) > s.r {
                            break;
                        }
                        line.push(p);
                    }
                    if line.len() > 2 {
                        if gone > s.r * 1.5 {
                            cuts.push(first);
                        }
                        let short = s.name.trim_start_matches("the ");
                        let name = match i { 0 => format!("{short} Lane"), 1 => format!("{short} Back Lane"), 2 => format!("{short} Mill Lane"), _ => format!("{short} Green Lane") };
                        tracks.push(Track { name, line: fewer(&line, 9.0), wide: if s.r > 700.0 { 14.0 } else { 12.0 } });
                    }
                }
            }
            if s.fields < 100.0 {
                continue;
            }
            for c in cuts.iter_mut() {
                *c = c.rem_euclid(TAU);
            }
            cuts.sort_by(f64::total_cmp);
            // out to a ragged edge, longer along the road
            let edge = |a: f64| s.fields * (0.62 + 0.75 * noise1(a.rem_euclid(TAU) / TAU * 11.0, mix(key, 61)) * 0.9) * (0.84 + 0.3 * (a - along).cos().abs());
            let edge = |a: f64| { let t = a.rem_euclid(TAU) / TAU; lerp(edge(a), edge(0.0), smooth(0.92, 1.0, t)) };
            let ways = match (land, s.kind.as_str()) { (SAHRUN, _) => ["green", "mixed", "wheat", "green"], (_, "monastery" | "inn") => ["green", "vines", "mixed", "green"], (ELUNWYR, _) => ["meadow", "green", "meadow", "wheat"], (KAELTHOS, _) => ["green", "green", "mixed", "green"], (MORDESSA, _) => ["wheat", "mixed", "wheat", "mixed"], _ if s.at[0] < 11.0 => ["vines", "wheat", "mixed", "green"], _ => ["mixed", "wheat", "green", "mixed"] };
            for (i, a) in cuts.iter().enumerate() {
                let b = if i + 1 < cuts.len() { cuts[i + 1] } else { cuts[0] + TAU };
                if b - a < 0.35 {
                    continue;
                }
                let n = ((b - a) / 0.21).ceil() as usize;
                let inner = s.r * if s.r > 700.0 { 1.02 } else { 0.62 };
                let mut ring: Vec<At> = (0..=n).map(|k| { let t = a + (b - a) * k as f64 / n as f64; let r = edge(t).max(inner + 200.0); step(s.at, [t.cos() * r, t.sin() * r]) }).collect();
                ring.extend((0..=3).rev().map(|k| { let t = a + (b - a) * k as f64 / 3.0; step(s.at, [t.cos() * inner, t.sin() * inner]) }));
                let h = mix(key, i as u64 + 80);
                let size = if land == SAHRUN { 300.0 } else { 380.0 + 260.0 * rnd(h, 1) };
                let m = (a + b) / 2.0;
                let side = ["East", "North", "West", "South"][(((m + TAU / 8.0).rem_euclid(TAU)) / (TAU / 4.0)) as usize % 4];
                fields.push(Field { ring, kind: ways[(rnd(h, 2) * 4.0) as usize % 4], size: if ways[(rnd(h, 2) * 4.0) as usize % 4] == "vines" { 260.0 } else { size }, angle: (along.to_degrees() + (rnd(h, 3) - 0.5) * 50.0).round(), name: format!("the {side} Fields of {}", s.name) });
            }
        }
        self.fields = fields;
        self.tracks = tracks;
    }
}

impl Reach {
    fn wide_at(&self, t: f64) -> f64 {
        lerp(self.wide[0], self.wide[1], t)
    }
    fn near(&self, p: At, reach: f64) -> bool {
        let pad = (reach + self.wide[0].max(self.wide[1])) / FT_DEG;
        let side = pad / p[0].to_radians().cos().max(0.02);
        p[0] > self.b[0] - pad && p[0] < self.b[1] + pad && (p[1] > self.b[2] - side && p[1] < self.b[3] + side || self.b[3] - self.b[2] > 180.0)
    }
}

/// A lake's outline: rounded, longer one way, with coves.
fn blob(at: At, r: f64, way: Ft, long: f64, key: u64) -> Vec<At> {
    (0..16).map(|k| {
        let a = k as f64 / 16.0 * TAU;
        let n = 0.76 + 0.5 * noise(step(at, [a.cos() * r, a.sin() * r]), r * 1.1, key % 100_000, 2);
        let (u, v) = (a.cos() * r * n * long, a.sin() * r * n / long.sqrt());
        step(at, [u * way[0] - v * way[1], u * way[1] + v * way[0]])
    }).collect()
}

// ------------------------------------------------------------------------------------------------ hills and ridges

struct Knoll {
    at: At,
    high: f64,
    r: f64,
    name: String,
}

impl Near<'_> {
    /// Which way the high ground runs at a spot (radians): along the slopes of the land, swinging slowly.
    fn grain(&self, p: At) -> f64 {
        let own = noise(p, 170_000.0, 501, 2) * TAU * 1.6;
        let d = SIDE * 0.9;
        let h = |x: f64, y: f64| { let q = step(p, [x, y]); self.pl.lift(q[0], q[1]) };
        let g = [h(d, 0.0) - h(-d, 0.0), h(0.0, d) - h(0.0, -d)];
        let steep = (g[0].hypot(g[1]) / 900.0).min(2.0);
        let level = g[1].atan2(g[0]) + TAU / 4.0;
        // (a line has no front or back: halves of a turn are the same)
        let (x, y) = ((2.0 * own).cos() * 0.6 + (2.0 * level).cos() * steep, (2.0 * own).sin() * 0.6 + (2.0 * level).sin() * steep);
        y.atan2(x) / 2.0
    }

    fn find_ridges(&mut self) {
        let mid = self.pl.mid(self.pl.cell(self.square));
        let mut rises: Vec<Rise> = Vec::new();
        for (at, key) in scattered(mid, 13_500.0, 601, HALF + 34_000.0) {
            let b = self.pl.band_of(self.pl.cell_at(at));
            if b.hills[1] < 60.0 || self.pl.shore(at) < 0.0 || rnd(key, 3) > if b.dunes.is_some() { 0.07 } else if b.hills[1] >= 1500.0 { 0.95 } else { 0.42 } {
                continue;
            }
            let high = lerp(b.hills[0], b.hills[1], rnd(key, 4));
            let mesa = rnd(key, 8) < b.mesas;
            let high = if mesa { high.max(220.0) } else { high };
            let wide = if b.hills[1] < 500.0 && !mesa { high * 9.0 + 2600.0 } else if mesa { (high * 3.0 + 900.0).clamp(1500.0, 4200.0) } else { (high * 2.4 + 700.0).clamp(2400.0, 8200.0) };
            let n = 4 + (rnd(key, 5) * 6.0) as usize;
            let mut line = vec![at];
            for way in [0.0, TAU / 2.0] {
                let mut p = at;
                let mut turn = self.grain(at) + way + (rnd(key, 6) - 0.5) * 0.7;
                let mut half = Vec::new();
                for i in 0..n {
                    let g = self.grain(p) + way;
                    let d = (g - turn + TAU / 4.0).rem_euclid(TAU / 2.0) - TAU / 4.0;
                    turn += d * 0.3 + (noise1(i as f64 / 1.6, mix(key, 7 + (way > 1.0) as u64)) - 0.5) * 0.95;
                    p = step(p, [turn.cos() * 1900.0, turn.sin() * 1900.0]);
                    half.push(p);
                }
                if way == 0.0 {
                    half.reverse();
                    half.extend(line);
                    line = half;
                } else {
                    line.extend(half);
                }
            }
            // broken where a road, a river, a town or the sea needs the room: that's a pass, a gap, a headland
            let name = high_name(b.land, key, mesa, b.hills[1] < 500.0);
            let mut run: Vec<At> = Vec::new();
            let mut low: f64 = f64::MAX;
            for i in 0..=line.len() {
                let ok = line.get(i).copied().filter(|p| {
                    // (a road climbs over a low green down, never over a crag)
                    let soft = b.hills[1] < 500.0 && !mesa;
                    let bank = wide * if soft { 0.38 } else { 0.5 } + 200.0;
                    (soft || self.road(*p).0 > wide * 0.8 + 500.0) && self.river(*p, bank) >= bank && self.stop(*p).0 > wide * if soft { 0.6 } else { 0.95 } + 500.0 && self.mark(*p) > wide * 0.8
                        && self.land(*p) > wide * 0.3 && self.lake(*p, wide * 0.7) >= wide * 0.7 && self.hand(*p) > wide * 1.3 + 600.0
                });
                if let Some(p) = ok {
                    low = low.min(self.road(p).0 / wide);
                    run.push(p);
                    continue;
                }
                if run.len() > 2 {
                    // (a shorter one stands lower)
                    let k = (run.len() as f64 / 7.0).min(1.0).sqrt() * if b.hills[1] < 500.0 && !mesa { 1.0 } else { smooth(0.4, 2.2, low).max(0.45) };
                    rises.push(Rise { line: fewer(&std::mem::take(&mut run), 170.0), high: high * k, wide: wide * (0.6 + 0.4 * k), sharp: if mesa { 0.75 } else if b.hills[1] < 500.0 { 0.0 } else { b.sharp }, mesa, name: name.clone() });
                }
                run.clear();
                low = f64::MAX;
            }
        }
        // the ridges of the regions built by hand go on outside them
        for h in &self.pl.hands {
            if far(mid, h.mid) > SIDE * 2.2 {
                continue;
            }
            for r in list(&h.text, "ridges") {
                let l = pairs(&r["points"]);
                if text(r, "name").ends_with("(far)") || !l.iter().any(|q| q[0].abs().max(q[1].abs()) > HALF - 200.0) {
                    continue;
                }
                let on = |a: Ft, b: Ft| { let d = unit([b[0] - a[0], b[1] - a[1]]); [b[0] + d[0] * 7000.0, b[1] + d[1] * 7000.0] };
                let mut l2 = l.clone();
                if l[l.len() - 1][0].abs().max(l[l.len() - 1][1].abs()) > HALF && l.len() > 1 {
                    l2.push(on(l[l.len() - 2], l[l.len() - 1]));
                }
                if l[0][0].abs().max(l[0][1].abs()) > HALF && l.len() > 1 {
                    l2.insert(0, on(l[1], l[0]));
                }
                let line = l2.iter().map(|q| { let p = self.pl.spot(h.square, q[0], q[1]); [p.0, p.1] }).collect();
                rises.push(Rise { line, high: num(r, "height"), wide: num(r, "width"), sharp: num(r, "sharp"), mesa: r["mesa"].as_bool().unwrap_or(false), name: text(r, "name") });
            }
        }
        // the landmarks that are hills, rims and rocks
        for k in &self.marks {
            let m = &self.pl.marks[*k];
            let r = (m.across / 2.0).clamp(300.0, 9000.0);
            let round = |r: f64, from: f64, to: f64| (0..=12).map(|i| { let a = lerp(from, to, i as f64 / 12.0); step(m.at, [a.cos() * r, a.sin() * r]) }).collect::<Vec<At>>();
            let turn = rnd(m.seed, 1) * TAU;
            let mut add = |line: Vec<At>, high: f64, wide: f64, sharp: f64, mesa: bool| rises.push(Rise { line, high, wide, sharp, mesa, name: m.name.clone() });
            match m.kind.as_str() {
                "crater" | "sinkhole" => add(round(r.min(6000.0), turn, turn + TAU * 0.86), (m.tall.abs()).clamp(120.0, 1400.0).min(r * 0.5), r.min(6000.0) * 0.45, 0.7, false),
                "volcano" => add(round((r * 0.35).max(900.0), turn, turn + TAU * 0.86), m.tall.clamp(900.0, 9000.0) * 0.6, r.max(2500.0), 0.7, false),
                "peak" | "storm peak" => add(vec![step(m.at, [turn.cos() * r * 0.3, turn.sin() * r * 0.3]), m.at, step(m.at, [-turn.cos() * r * 0.3, -turn.sin() * r * 0.3])], m.tall.clamp(900.0, 12_000.0), r.max(2500.0), 1.0, false),
                "mesa" | "badlands" | "rock formation" | "natural bridge" | "natural arch" | "rock arch" => add(vec![step(m.at, [turn.cos() * r * 0.5, turn.sin() * r * 0.5]), m.at, step(m.at, [-turn.cos() * r * 0.4, -turn.sin() * r * 0.6])], m.tall.clamp(150.0, 1500.0), (r * 0.5).max(500.0), 0.9, true),
                "canyon" => for s in [1.0, -1.0] {
                    let n = [-turn.sin() * s, turn.cos() * s];
                    add((-3..=3).map(|i| step(m.at, [turn.cos() * i as f64 * r * 0.33 + n[0] * 3600.0, turn.sin() * i as f64 * r * 0.33 + n[1] * 3600.0])).collect(), 700.0, 3000.0, 0.9, true);
                },
                _ => {}
            }
        }
        self.rises = rises;
    }

    fn knolls(&self) -> Vec<Knoll> {
        let mid = self.pl.mid(self.pl.cell(self.square));
        let mut out = Vec::new();
        for (at, key) in scattered(mid, 6600.0, 701, HALF * 1.45 + 2500.0) {
            let b = self.pl.band_of(self.pl.cell_at(at));
            if rnd(key, 7) > (1700.0 / b.spacing.max(1000.0)).clamp(0.2, 0.6) || b.hills[1] < 20.0 {
                continue;
            }
            let mut high = lerp(b.hills[0].min(200.0), b.hills[1].min(520.0), rnd(key, 4).powi(2));
            let r = (high * 8.0 + 1000.0).clamp(1100.0, 4200.0) * (0.7 + 0.6 * rnd(key, 5));
            let road = self.road(at).0;
            high *= smooth(r * 0.2, r * 1.5, road);
            if high < 14.0 || self.stop(at).0 < r * 1.5 || self.river(at, r * 1.1) < r * 1.1 || self.lake(at, r * 1.3) < r * 1.3 || self.land(at) < r * 0.9 || self.hand(at) < r * 2.6 || self.mark(at) < r {
                continue;
            }
            out.push(Knoll { at, high, r, name: String::new() });
        }
        for h in &self.pl.hands {
            if far(mid, h.mid) < SIDE * 2.0 {
                for k in list(&h.text, "hills") {
                    let q = pair(&k["at"]);
                    if q[0].abs().max(q[1].abs()) + num(k, "radius") * 2.0 > HALF {
                        let p = self.pl.spot(h.square, q[0], q[1]);
                        out.push(Knoll { at: [p.0, p.1], high: num(k, "height"), r: num(k, "radius"), name: text(k, "name") });
                    }
                }
            }
        }
        for k in &self.marks {
            let m = &self.pl.marks[*k];
            if matches!(m.kind.as_str(), "hill" | "barrow" | "hill figure" | "giant tree") {
                out.push(Knoll { at: m.at, high: if m.kind == "giant tree" { 60.0 } else { m.tall.clamp(60.0, 700.0) }, r: (m.across * 0.4).clamp(400.0, 4000.0), name: m.name.clone() });
            }
        }
        out
    }
}

// ------------------------------------------------------------------------------------------------ outlines

/// The outlines of where `f` is more than 0 on a grid of lines (feet): closed, counter-clockwise, holes sewn in; every
/// point found on a grid line itself, so squares sharing a line share its points. Pieces and holes narrower than
/// `least` are left out; points within the edges are thinned by `tol` feet (`loose` well outside).
fn outlines(xs: &[f64], ys: &[f64], f: &dyn Fn(f64, f64) -> f64, least: f64, tol: f64, loose: f64) -> Vec<Vec<Ft>> {
    let (nx, ny) = (xs.len(), ys.len());
    let v: Vec<f64> = ys.iter().flat_map(|y| xs.iter().map(move |x| (*x, *y))).map(|(x, y)| f(x, y)).collect();
    // (a ring of nothing round it all closes every outline along the outside)
    let at = |i: i64, j: i64| if i < 0 || j < 0 || i >= nx as i64 || j >= ny as i64 { -1.0 } else { v[j as usize * nx + i as usize] };
    type Edge = (i64, i64, bool);
    let mut next: HashMap<Edge, Edge> = HashMap::new();
    for j in -1..ny as i64 {
        for i in -1..nx as i64 {
            let c = [at(i, j) > 0.0, at(i + 1, j) > 0.0, at(i + 1, j + 1) > 0.0, at(i, j + 1) > 0.0];
            let n = c.iter().filter(|b| **b).count();
            if n == 0 || n == 4 {
                continue;
            }
            let e: [Edge; 4] = [(i, j, true), (i + 1, j, false), (i, j + 1, true), (i, j, false)];
            // walking round the cell: where the inside ends a piece of outline starts, and it ends where the inside begins
            let (mut starts, mut ends) = (Vec::new(), Vec::new());
            for k in 0..4 {
                match (c[k], c[(k + 1) % 4]) {
                    (true, false) => starts.push(k),
                    (false, true) => ends.push(k),
                    _ => {}
                }
            }
            if starts.len() == 1 {
                next.insert(e[starts[0]], e[ends[0]]);
            } else {
                let mid = at(i, j) + at(i + 1, j) + at(i + 1, j + 1) + at(i, j + 1) > 0.0;
                for s in &starts {
                    // joined through the middle, or each corner on its own
                    let to = if mid { (s + 1) % 4 } else { (s + 3) % 4 };
                    next.insert(e[*s], e[to]);
                }
            }
        }
    }
    let spot = |(i, j, flat): Edge| -> Ft {
        let (a, b) = ((i, j), if flat { (i + 1, j) } else { (i, j + 1) });
        let inn = |p: (i64, i64)| p.0 >= 0 && p.1 >= 0 && p.0 < nx as i64 && p.1 < ny as i64;
        if !inn(a) || !inn(b) {
            let q = if inn(a) { a } else { b };
            return [xs[q.0 as usize], ys[q.1 as usize]];
        }
        let (mut p, mut q) = ([xs[a.0 as usize], ys[a.1 as usize]], [xs[b.0 as usize], ys[b.1 as usize]]);
        if at(a.0, a.1) > 0.0 {
            std::mem::swap(&mut p, &mut q);
        }
        for _ in 0..13 {
            let m = [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0];
            if f(m[0], m[1]) > 0.0 { q = m } else { p = m }
        }
        [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0]
    };
    let mut firsts: Vec<Edge> = next.keys().copied().collect();
    firsts.sort_unstable();
    let mut seen: HashSet<Edge> = HashSet::new();
    let (mut outer, mut holes) = (Vec::new(), Vec::new());
    for s in firsts {
        if seen.contains(&s) {
            continue;
        }
        let mut ring = Vec::new();
        let mut e = s;
        while seen.insert(e) {
            ring.push(spot(e));
            match next.get(&e) { Some(n) => e = *n, None => break }
        }
        ring.dedup_by(|a, b| (a[0] - b[0]).abs() + (a[1] - b[1]).abs() < 0.5);
        if ring.len() < 3 {
            continue;
        }
        let area = area(&ring);
        if area.abs() < least * least {
            continue;
        }
        let ring = thin(&ring, tol, loose);
        if ring.len() > 2 {
            if area > 0.0 { outer.push(ring) } else { holes.push(ring) }
        }
    }
    // each hole sewn to the outline round it, there and back along one line
    for h in holes {
        let Some(o) = outer.iter_mut().filter(|o| inside_by(h[0][0], h[0][1], o) > 0.0).min_by(|a, b| area(a).total_cmp(&area(b))) else { continue };
        let mut best = (f64::MAX, 0, 0);
        for (a, p) in o.iter().enumerate() {
            for (b, q) in h.iter().enumerate() {
                let d = (p[0] - q[0]).hypot(p[1] - q[1]);
                if d < best.0 {
                    best = (d, a, b);
                }
            }
        }
        let mut sew: Vec<Ft> = (0..=h.len()).map(|k| h[(best.2 + k) % h.len()]).collect();
        sew.push(o[best.1]);
        let tail = o.split_off(best.1 + 1);
        o.extend(sew);
        o.extend(tail);
    }
    outer.sort_by(|a, b| area(b).total_cmp(&area(a)));
    outer
}
fn area(r: &[Ft]) -> f64 {
    (0..r.len()).map(|k| { let (a, b) = (r[k], r[(k + 1) % r.len()]); a[0] * b[1] - b[0] * a[1] }).sum::<f64>() / 2.0
}
/// An outline with the points it can do without taken out, but never one on the square's own edge.
fn thin(r: &[Ft], tol: f64, loose: f64) -> Vec<Ft> {
    let held = |p: &Ft| (p[0].abs() - HALF).abs() < 0.01 || (p[1].abs() - HALF).abs() < 0.01;
    let mut keep: Vec<usize> = (0..r.len()).filter(|k| held(&r[*k])).collect();
    if keep.len() < 2 {
        let a = keep.first().copied().unwrap_or(0);
        let b = (0..r.len()).max_by(|p, q| (r[*p][0] - r[a][0]).hypot(r[*p][1] - r[a][1]).total_cmp(&(r[*q][0] - r[a][0]).hypot(r[*q][1] - r[a][1]))).unwrap_or(0);
        keep = vec![a.min(b), a.max(b)];
    }
    fn part(l: &[Ft], tol: f64, loose: f64, out: &mut Vec<Ft>) {
        let (a, b) = (l[0], l[l.len() - 1]);
        let mut worst = (0.0, 0);
        for (k, p) in l.iter().enumerate().skip(1).take(l.len().saturating_sub(2)) {
            let t = if p[0].abs().max(p[1].abs()) > 21_000.0 { loose } else { tol };
            let d = near_origin([a[0] - p[0], a[1] - p[1]], [b[0] - p[0], b[1] - p[1]]).0 / t;
            if d > worst.0 {
                worst = (d, k);
            }
        }
        if worst.0 > 1.0 {
            part(&l[..=worst.1], tol, loose, out);
            part(&l[worst.1..], tol, loose, out);
        } else {
            out.push(a);
        }
    }
    let mut out = Vec::new();
    for k in 0..keep.len() {
        let (a, b) = (keep[k], keep[(k + 1) % keep.len()]);
        let l: Vec<Ft> = if b > a { r[a..=b].to_vec() } else { r[a..].iter().chain(&r[..=b]).copied().collect() };
        if l.len() > 1 {
            part(&l, tol, loose, &mut out);
        }
    }
    out
}

/// The parts of a line inside the square with its margin.
fn clip(line: &[Ft], most: f64) -> Vec<Vec<(Ft, f64)>> {
    let mut out: Vec<Vec<(Ft, f64)>> = Vec::new();
    let mut now: Vec<(Ft, f64)> = Vec::new();
    for k in 1..line.len() {
        let (a, b) = (line[k - 1], line[k]);
        let (mut t0, mut t1) = (0.0f64, 1.0f64);
        for i in 0..2 {
            let d = b[i] - a[i];
            if d.abs() < 1e-9 {
                if a[i].abs() > most {
                    t1 = -1.0;
                }
                continue;
            }
            let (p, q) = ((-most - a[i]) / d, (most - a[i]) / d);
            t0 = t0.max(p.min(q));
            t1 = t1.min(p.max(q));
        }
        if t0 >= t1 {
            if now.len() > 1 {
                out.push(std::mem::take(&mut now));
            }
            now.clear();
            continue;
        }
        let at = |t: f64| ([lerp(a[0], b[0], t), lerp(a[1], b[1], t)], (k - 1) as f64 + t);
        if now.is_empty() {
            now.push(at(t0));
        }
        now.push(at(t1));
        if t1 < 1.0 {
            out.push(std::mem::take(&mut now));
        }
    }
    if now.len() > 1 {
        out.push(now);
    }
    out
}

// ------------------------------------------------------------------------------------------------ names

fn pick<'a>(l: &[&'a str], key: u64, k: u64) -> &'a str {
    l[(rnd(key, k) * l.len() as f64) as usize % l.len()]
}
fn water_name(land: u8, key: u64, what: &str) -> String {
    let (a, b): (&[&str], &[&str]) = match land {
        MORDESSA => (&["Soot", "Gall", "Black", "Cinder", "Rust", "Bone", "Ash", "Widow", "Tallow", "Dirge"], &["water", "run", "bleed", "wash", "drain", "gutter"]),
        SAHRUN => (&["Az", "Khe", "Tar", "Sel", "Nam", "Wad", "Ires", "Hal", "Zem", "Ome"], &["ara", "eq", "un", "iss", "uta", "ameh", "ir"]),
        ELUNWYR => (&["Lir", "Sael", "Ael", "Mith", "Cele", "Nim", "Thal", "Ere", "Isil", "Fae"], &["ien", "wen", "indel", "ora", "eth", "luin", "aris"]),
        KAELTHOS => (&["Mano", "Kai", "Lua", "Wai", "Hele", "Ora", "Tama", "Pua", "Nalu", "Koa"], &["loa", "wai", "nui", "kea", "lani", "hina"]),
        HRIMGARD => (&["Frost", "Skar", "Grim", "Is", "Ulf", "Hvit", "Stein", "Myr", "Kald", "Bjorn"], &["elv", "bekk", "run", "flod", "a", "strom"]),
        AURELAN => (&["Khar", "Tal", "Ong", "Sel", "Ulan", "Bai", "Tuul", "Ider", "Zav", "Oron"], &["gol", "khan", "ge", "uur", "tai", "ma"]),
        _ => (&["Alder", "Wend", "Ash", "Otter", "Marl", "Tarn", "Heron", "Swale", "Brindle", "Lathe", "Willow", "Pike", "Cress", "Tillet"], &["brook", "water", "burn", "bourne", "ford", "wash", "le", "ey"]),
    };
    let n = format!("{}{}", pick(a, key, 201), pick(b, key, 202));
    match what { "lake" => format!("{n} Mere"), "pond" => format!("{n} Pool"), _ => format!("the {n}") }
}
fn high_name(land: u8, key: u64, mesa: bool, low: bool) -> String {
    let a: &[&str] = match land {
        MORDESSA => &["Fang", "Cinder", "Gallows", "Black", "Broken", "Howling", "Ember", "Thorn"],
        SAHRUN => &["Red", "Copper", "Lion", "Burnt", "Amber", "Vulture", "Sunstruck", "Jackal"],
        ELUNWYR => &["Silver", "Moon", "Star", "Hart", "Whisper", "Pearl", "Rune", "Hammer"],
        KAELTHOS => &["Smoke", "Parrot", "Green", "Thunder", "Turtle", "Rain", "Lava", "Cloud"],
        HRIMGARD => &["Wolf", "Ice", "Raven", "Giant", "White", "Storm", "Iron", "Bear"],
        AURELAN => &["Eagle", "Wind", "Horse", "Gold", "Sky", "Hawk", "Banner", "Saddle"],
        _ => &["Raven", "Shepherd", "Crown", "Bracken", "Stag", "Gorse", "Barley", "Kestrel", "Long", "Fox"],
    };
    let b: &[&str] = if mesa { &["Tables", "Steps", "Benches", "Bluffs"] } else if low { &["Downs", "Wolds", "Rise", "Hills", "Bank", "Hump"] } else { &["Fells", "Ridge", "Heights", "Crags", "Teeth", "Edge"] };
    format!("the {} {}", pick(a, key, 211), pick(b, key, 212))
}

// ------------------------------------------------------------------------------------------------ the region file

/// What a square's file is gathered in.
#[derive(Default)]
struct Sheet {
    towns: Vec<Value>,
    castles: Vec<Value>,
    things: Vec<Value>,
    lairs: Vec<Value>,
    eggs: Vec<Value>,
    wilds: Vec<Value>,
    known: Vec<Value>,
    stacks: Vec<Value>,
    floating: Vec<Value>,
    /// What's been set down already: where, and how much room it takes.
    taken: Vec<(At, f64)>,
}

impl Sheet {
    fn free(&self, p: At, r: f64) -> bool {
        self.taken.iter().all(|(q, s)| far(p, *q) > r + s)
    }
}

/// Degrees to turn a front that looks south so that it looks this way.
fn facing(v: Ft) -> f64 {
    v[0].atan2(-v[1]).to_degrees().round()
}
fn article(s: &str) -> String {
    if s.starts_with("the ") || s.starts_with("a ") || s.chars().next().is_some_and(|c| c.is_uppercase()) { s.into() } else { format!("the {s}") }
}

impl Near<'_> {
    fn feet(&self, p: At) -> Ft {
        let f = self.pl.feet(self.square, p[0], p[1]);
        [f.0, f.1]
    }
    fn at(&self, x: f64, y: f64) -> At {
        let p = self.pl.spot(self.square, x, y);
        [p.0, p.1]
    }
    fn json(&self, p: At) -> Value {
        let f = self.feet(p);
        json!([tenth(f[0]), tenth(f[1])])
    }
    /// Whether a spot is in this square, so much inside its edges.
    fn mine(&self, p: At, pad: f64) -> bool {
        let f = self.feet(p);
        f[0].abs().max(f[1].abs()) < HALF - pad
    }
    /// The nearest spot round one with room for something, tried in growing rings; none if there's nothing near.
    fn settle(&self, s: &Sheet, p: At, r: f64, most: f64) -> Option<At> {
        let turn = rnd((p[0] * 1e6) as i64 as u64, 9) * TAU;
        (0..64).map(|k| { let d = most * (k as f64 / 64.0).sqrt(); let a = turn + k as f64 * 2.399; step(p, [a.cos() * d, a.sin() * d]) }).find(|q| self.mine(*q, r + 60.0) && self.room(*q, r) && s.free(*q, r + 20.0) && self.stop(*q).0 > r + 40.0)
    }
    /// A spot beside a road, `out` feet from its middle: the clearest near a mile, either side.
    fn beside(&self, s: &Sheet, st: &Stop, r: f64, out: f64, key: u64) -> Option<(At, f64)> {
        let way = &self.pl.roads[st.road];
        let first = if rnd(key, 1) < 0.5 { 1.0 } else { -1.0 };
        (0..24).find_map(|k| {
            let m = st.mile + (k / 2) as f64 * 0.05 * if k % 4 < 2 { 1.0 } else { -1.0 };
            let side = if k % 2 == 0 { first } else { -first };
            let d = way.way(m);
            let q = step(way.point(m), [-d[1] * side * out, d[0] * side * out]);
            (self.mine(q, 40.0) && self.dry(q, r) && self.level(q, r) && s.free(q, r) && self.road(q).0 > out * 0.8 && self.tracks.iter().all(|t| off_line(q, &t.line).0 > r)).then(|| (q, facing([d[1] * side, -d[0] * side])))
        })
    }

    fn thing(&self, s: &mut Sheet, name: &str, kind: &str, p: At, turn: f64, r: f64, seed: u64) {
        let at = self.json(p);
        s.things.push(json!({"name": name, "at": at, "kind": kind, "facing": turn, "seed": seed % 1000}));
        s.taken.push((p, r));
    }

    /// Builds one place of the great roads out of what a region can hold.
    fn build(&self, s: &mut Sheet, st: &Stop) {
        let key = mix(st.seed, 701);
        let f = self.feet(st.at);
        let inside = f[0].abs().max(f[1].abs()) < HALF + st.r;
        if !inside {
            return;
        }
        let at = self.json(st.at);
        let land = self.pl.whose(st.at);
        let seed = st.seed % 9973;
        let side = |s: &mut Sheet, me: &Near, name: &str, kind: &str, r: f64, out: f64, k: u64| {
            if let Some((p, turn)) = me.beside(s, st, r, out, mix(key, k)) {
                me.thing(s, name, kind, p, turn, r, seed + k);
            }
        };
        let town = |s: &mut Sheet, kind: &str, walls: bool, rings: u32| s.towns.push(json!({"name": st.name, "at": at, "kind": kind, "radius": st.r.round(), "walls": walls, "rings": rings, "seed": seed, "people": st.people, "about": st.about}));
        match st.kind.as_str() {
            "city" => {
                town(s, "capital", true, 5);
                side(s, self, &format!("{} temple", st.name), "temple", 70.0, st.r * 0.55, 1);
            }
            "town" => town(s, "town", true, if st.r > 1350.0 { 4 } else { 3 }),
            "harbor" => {
                town(s, "town", false, 1);
                self.quay(s, st);
            }
            "village" | "market" => {
                town(s, "village", false, 0);
                if land == VALDMERE && rnd(key, 9) < 0.55 {
                    if let Some(p) = self.settle(s, step(st.at, [st.way[1] * st.r * 1.5, -st.way[0] * st.r * 1.5]), 60.0, 1500.0) {
                        self.thing(s, &format!("{} Mill", st.name), "windmill", p, (rnd(key, 8) * 360.0).round(), 60.0, seed);
                    }
                }
            }
            "inn" => {
                side(s, self, &st.name, "inn", 50.0, 72.0, 1);
                side(s, self, "cottage", "house", 35.0, 95.0, 3);
            }
            "toll" => {
                // the gate stands over the road itself, square to it, wherever near its mile the ground is dry and level
                let way = &self.pl.roads[st.road];
                if let Some(m) = (0..16).map(|k| st.mile + (k / 2) as f64 * 0.04 * if k % 2 == 0 { 1.0 } else { -1.0 }).find(|m| { let p = way.point(*m); self.mine(p, 60.0) && self.dry(p, 40.0) && self.level(p, 40.0) }) {
                    let d = way.way(m);
                    let at = self.json(way.point(m));
                    s.things.push(json!({"name": st.name, "at": at, "kind": "toll", "facing": facing(d), "seed": seed, "wide": way.wide()}));
                    s.taken.push((way.point(m), 45.0));
                }
                side(s, self, "the toll keeper's", "house", 35.0, 85.0, 2);
                side(s, self, "cottage", "house", 35.0, 95.0, 3);
            }
            "monastery" => {
                side(s, self, &st.name, "temple", 80.0, 230.0, 1);
                side(s, self, "guest house", "farm", 55.0, 110.0, 2);
                side(s, self, "cells", "house", 35.0, 140.0, 3);
            }
            // (a few keep a temple; most are a niche and a lamp by the way)
            "shrine" if st.people >= 12.0 => side(s, self, &st.name, "temple", 60.0, 120.0, 1),
            "shrine" => side(s, self, &st.name, "wayside", 16.0, 36.0, 1),
            "ruin" => side(s, self, &st.name, "ruins", 150.0, 330.0, 1),
            "camp" => {
                side(s, self, &st.name, "camp", 62.0, 88.0, 1);
                if st.people > 60.0 {
                    side(s, self, "tents", "camp", 62.0, 190.0, 2);
                }
            }
            "watchtower" => side(s, self, &st.name, "watchtower", 48.0, 92.0, 1),
            "fort" => {
                let size = 0.62;
                let r = 250.0 * size + 40.0;
                if let Some((p, turn)) = self.beside(s, st, r, r + 130.0, key) {
                    let at = self.json(p);
                    s.castles.push(json!({"name": st.name, "at": at, "size": size, "facing": turn, "seed": seed, "about": st.about}));
                    s.taken.push((p, r));
                }
            }
            "bridge" | "ferry" => {
                // the bridge is where the road meets the river; its keepers live on both banks
                side(s, self, &st.name, if st.kind == "ferry" { "landing" } else { "house" }, 35.0, 80.0, 1);
                side(s, self, "the keeper's", "house", 35.0, 85.0, 2);
                if st.people > 60.0 {
                    side(s, self, "farm", "farm", 55.0, 100.0, 3);
                }
            }
            "labyrinth-mouth" => side(s, self, &st.name, "mine", 60.0, 260.0, 1),
            _ => side(s, self, &st.name, "house", 35.0, 80.0, 1),
        }
        // a market has traders' tents along the road, and every stop a signpost
        if st.kind == "market" {
            for k in 0..6 {
                side(s, self, "a trader's tent", "pavilion", 14.0, 34.0 + (k % 2) as f64 * 8.0, 20 + k);
            }
        }
        if st.kind != "city" {
            side(s, self, "signpost", "signpost", 6.0, self.pl.roads[st.road].wide() / 2.0 + 9.0, 31);
        }
        // farms: at the lanes' ends and here and there along them
        if st.fields > 100.0 && st.r > 300.0 {
            for t in self.tracks.iter().filter(|t| far(t.line[0], st.at) < st.r) {
                let n = t.line.len();
                let long = far(t.line[n - 1], st.at);
                if long < st.r * 1.6 {
                    continue;
                }
                for k in 0..4u64 {
                    let h = mix(key, word(&t.name) ^ (k + 90));
                    if k > 0 && rnd(h, 1) < 0.35 {
                        continue;
                    }
                    let i = if k == 0 { n - 1 } else { 1 + (rnd(h, 2) * (n - 2) as f64) as usize };
                    let d = unit(off(t.line[i.max(1) - 1], t.line[i.max(1)]));
                    let q = if k == 0 { step(t.line[i], [d[0] * 110.0, d[1] * 110.0]) } else { let e = if rnd(h, 3) < 0.5 { 95.0 } else { -95.0 }; step(t.line[i], [-d[1] * e, d[0] * e]) };
                    if self.mine(q, 40.0) && self.room(q, 45.0) && s.free(q, 60.0) && self.stop(q).0 > 60.0 {
                        let to = off(q, t.line[i]);
                        self.thing(s, "farm", "farm", q, facing(to), 60.0, h);
                    }
                }
            }
        }
    }

    /// A pier and boats where a harbor's road comes down to the water.
    fn quay(&self, s: &mut Sheet, st: &Stop) {
        let mut p = st.at;
        for _ in 0..60 {
            let l = self.land(p);
            if l < 0.0 {
                break;
            }
            let g = unit([self.land(step(p, [300.0, 0.0])) - l, self.land(step(p, [0.0, 300.0])) - l]);
            p = step(p, [-g[0] * 260.0, -g[1] * 260.0]);
        }
        if self.land(p) > 0.0 || !self.mine(p, 200.0) {
            return;
        }
        let l = self.land(p);
        let g = unit([self.land(step(p, [300.0, 0.0])) - l, self.land(step(p, [0.0, 300.0])) - l]);
        let turn = facing(g);
        self.thing(s, "pier", "pier", p, turn, 60.0, st.seed);
        for k in 0..5u64 {
            let h = mix(st.seed, k + 800);
            let q = step(p, [-g[0] * (150.0 + 500.0 * rnd(h, 1)) - g[1] * (rnd(h, 2) - 0.5) * 1400.0, -g[1] * (150.0 + 500.0 * rnd(h, 1)) + g[0] * (rnd(h, 2) - 0.5) * 1400.0]);
            if self.land(q) < -60.0 && self.mine(q, 60.0) {
                self.thing(s, "boat", "boat", q, (rnd(h, 3) * 360.0).round(), 40.0, h);
            }
        }
    }

    /// A great landmark, as near as what a region can hold comes to it.
    fn landmark(&self, s: &mut Sheet, m: &Mark) {
        if !self.mine(m.at, 0.0) {
            return;
        }
        let egg = |s: &mut Sheet, me: &Near, kind: &str, size: f64| {
            if let Some(p) = me.settle(s, m.at, 90.0, 2500.0) {
                let at = me.json(p);
                s.eggs.push(json!({"name": m.name, "kind": format!("egg:{kind}"), "at": at, "size": size, "facing": 0.0, "seed": 1, "folk": []}));
                s.taken.push((p, 100.0));
            }
        };
        let put = |s: &mut Sheet, me: &Near, kind: &str, r: f64| {
            if let Some(p) = me.settle(s, m.at, r, 3500.0) {
                me.thing(s, &m.name, kind, p, 0.0, r, m.seed);
            }
        };
        match m.kind.as_str() {
            "ruin" | "sunken city" => {
                for k in 0..if m.across > 1500.0 { 5 } else { 2 } {
                    let a = rnd(m.seed, 30 + k) * TAU;
                    let d = (m.across * 0.3).min(2500.0) * (k as f64 / 5.0).sqrt();
                    if let Some(p) = self.settle(s, step(m.at, [a.cos() * d, a.sin() * d]), 150.0, 1600.0) {
                        self.thing(s, &m.name, "ruins", p, (a * 57.0).round(), 160.0, m.seed + k);
                    }
                }
            }
            "statue" => egg(s, self, "twin-kings", 0.6),
            "titan's bones" | "bones" => egg(s, self, "fallen-one", 0.6),
            "standing stones" => put(s, self, if self.pl.whose(m.at) == AURELAN { "temple" } else { "ruins" }, 150.0),
            "cave" | "crystal cave" | "sea caves" | "crevasse" => put(s, self, "mine", 60.0),
            "hot springs" => egg(s, self, "hot-spring", 0.1),
            "fallen star" | "fallen stars" => egg(s, self, "star-marble", 0.05),
            "barrow" => egg(s, self, "mausoleum", 0.86),
            "wreck" | "wrecks" => egg(s, self, "great-slab", 0.1),
            "wonder" => egg(s, self, "arena", 0.8),
            "giant tree" => egg(s, self, "lone-door", 0.05),
            "floating rocks" => for k in 0..9u64 {
                let h = mix(m.seed, k + 60);
                let (a, d) = (rnd(h, 1) * TAU, (m.across / 2.0).min(5000.0) * rnd(h, 2).sqrt());
                let p = step(m.at, [a.cos() * d, a.sin() * d]);
                if self.mine(p, 200.0) {
                    let at = self.json(p);
                    s.floating.push(json!({"name": m.name, "at": at, "size": (160.0 + 520.0 * rnd(h, 3).powi(2)).round(), "height": (m.tall.clamp(300.0, 2500.0) * (0.35 + 0.65 * rnd(h, 4))).round(), "shrine": k == 0, "seed": h % 1000}));
                }
            },
            "rock tower" | "rock towers" | "sea stacks" | "iceberg" | "ice formation" => for k in 0..if m.kind == "rock tower" { 1 } else { 7 } {
                let h = mix(m.seed, k + 90);
                let (a, d) = (rnd(h, 1) * TAU, if k == 0 { 0.0 } else { (m.across / 2.0).min(3000.0) * (0.3 + 0.7 * rnd(h, 2)) });
                let p = step(m.at, [a.cos() * d, a.sin() * d]);
                let tall = m.tall.clamp(100.0, 1200.0) * if k == 0 { 1.0 } else { 0.3 + 0.5 * rnd(h, 3) };
                if self.mine(p, 100.0) && self.road(p).0 > 500.0 {
                    let at = self.json(p);
                    s.stacks.push(json!({"name": m.name, "at": at, "radius": (tall * 0.16).clamp(45.0, 260.0).round(), "height": tall.round()}));
                    s.taken.push((p, 300.0));
                }
            },
            _ => {}
        }
    }

    /// The band's monsters: so many of a kind, right for the land and its levels, the biggest last.
    fn folk(&self, prey: &Prey, key: u64, many: f64) -> Vec<Value> {
        let Some(forms) = self.pl.forms.get(&(prey.family.clone(), prey.track.clone())) else { return Vec::new() };
        // (a form grows up every five levels)
        let level = lerp(prey.levels[0], prey.levels[1], rnd(key, 1) * 0.75);
        let stage = (level / 5.0).floor() + 1.0;
        let mut out: Vec<(&Form, u64)> = Vec::new();
        for (k, n) in [(0.0, 0.55), (1.0, 0.32), (2.0, 0.13)] {
            let n = (many * n * (0.75 + 0.5 * rnd(key, 2 + k as u64))).round() as u64;
            if let Some(f) = forms.iter().filter(|f| f.stage == stage + k && (f.stage - 1.0) * 5.0 <= prey.levels[1]).min_by_key(|f| mix(key, word(&f.name))) {
                if n > 0 {
                    out.push((f, n));
                }
            }
        }
        if out.is_empty() {
            out.extend(forms.last().map(|f| (f, 2)));
        }
        out.sort_by(|a, b| a.0.size.total_cmp(&b.0.size));
        out.iter().map(|(f, n)| json!([f.name, if f.size > 12.0 { (*n).min(2) } else { *n }])).collect()
    }
}

/// The lair a kind of monster lives in, and what it's called.
fn den(p: &Prey, key: u64, shore: bool) -> (&'static str, String) {
    let kind = match (p.family.as_str(), p.track.as_str()) {
        ("goblin-kin", "Hob") => "warcamp",
        ("goblin-kin", "Tunnels") => "diggings",
        ("goblin-kin", "Infernal" | "Hex") => "pit",
        ("goblin-kin", _) => "stockade",
        ("monster-folk", "Orc" | "Giantkin") => "warcamp",
        ("monster-folk", "Lizard") => "reeds",
        ("monster-folk", "Sky") => "den",
        ("monster-folk", _) => "ruin",
        ("beasts", "Ratkin" | "Plague") => "warren",
        ("beasts", _) => "den",
        ("crawlers", "Weaver" | "Hunter") => "web",
        ("crawlers", "Colony") | ("insects", _) => "hive",
        ("crawlers", _) => "den",
        ("undead", _) => "graves",
        ("ooze", _) => "pool",
        ("plants", _) => "grove",
        ("sea", "Swamp") => "reeds",
        ("sea", _) if shore => "wreck",
        ("sea", _) => "pool",
        ("reptiles", "Wyrm" | "Flame" | "Dragonblood") => "hoard",
        ("reptiles", _) => "den",
        ("oddities", "Dark" | "Gaze") => "pit",
        _ => "ruin",
    };
    let (a, b): (&[&str], &[&str]) = match kind {
        "stockade" => (&["Crookstick", "Rustnail", "Snaggle", "Mudboot", "Pilfer", "Bent Spoon", "Onion-Eye"], &["Stockade", "Hold", "Palisade", "Camp"]),
        "warcamp" => (&["Blacktusk", "Redhand", "Splitshield", "Boarskull", "Ironbelly", "Longaxe", "Three-Drum"], &["Warcamp", "Fires", "Muster", "Banner"]),
        "diggings" => (&["Lampblack", "Pickaxe", "Candle-End", "Deepscratch", "Crumbling"], &["Diggings", "Shafts", "Workings"]),
        "pit" => (&["Sulphur", "Whispering", "Bottomless", "Smoking", "Unlucky"], &["Pit", "Mouth", "Stair"]),
        "reeds" => (&["Croaking", "Mudfin", "Scale", "Heron", "Sunken"], &["Reeds", "Huts", "Shallows"]),
        "warren" => (&["Gnawed", "Rattail", "Thousand-Hole", "Crust"], &["Warren", "Burrows", "Runs"]),
        "web" => (&["Gray Lace", "Hanging", "Silent", "Eight-Eye", "Widow's"], &["Webs", "Curtain", "Hollow"]),
        "hive" => (&["Humming", "Amber", "Papery", "Clacking", "Busy"], &["Hive", "Mound", "Combs"]),
        "graves" => (&["Forgotten", "Open", "Restless", "Leaning", "Candle"], &["Graves", "Barrows", "Rest", "Yard"]),
        "pool" => (&["Quivering", "Glass", "Slick", "Bubbling", "Green"], &["Pools", "Puddles", "Sink"]),
        "grove" => (&["Whispering", "Hungry", "Tangled", "Nodding", "Creeping"], &["Grove", "Ring", "Glade"]),
        "wreck" => (&["Barnacle", "Salted", "Gull's", "Last Tide", "Broken Mast"], &["Wreck", "Berth", "Bones"]),
        "hoard" => (&["Smoldering", "Gilded", "Scorched", "Coiled"], &["Hoard", "Bed", "Perch"]),
        "ruin" => (&["Fallen", "Humming", "Shut", "Star-Marked", "Leaning", "Nameless"], &["Halls", "Stones", "Pillars", "Court"]),
        _ => (&["Longtooth", "Gray Paw", "Bone-Strewn", "Moonlit", "Bramble", "High", "Musky"], &["Den", "Hollow", "Dens", "Lair"]),
    };
    (kind, format!("the {} {}", pick(a, key, 31), pick(b, key, 32)))
}

/// A band's small landmark as something a region can hold: an egg, or a thing standing alone.
fn small(what: &str) -> (&'static str, bool, f64) {
    let has = |l: &[&str]| l.iter().any(|w| what.contains(w));
    if has(&["chapel", "shrine", "temple", "altar"]) { ("temple", true, 70.0) }
    else if has(&["mine", "cave", "vent", "crack", "dwarf door", "gorge"]) { ("mine", true, 60.0) }
    else if has(&["windmill"]) { ("windmill", true, 60.0) }
    else if has(&["hut", "tent", "camp", "fold", "kiln", "chimney", "boat house", "platform", "hermitage", "villa", "village"]) { ("house", true, 40.0) }
    else if has(&["broch", "fort", "tower", "theater", "arch", "hall", "terrace", "gate", "stair", "arena", "colonnade"]) { ("ruins", true, 160.0) }
    else if has(&["cart", "coach"]) { ("cabbages", false, 0.035) }
    else if has(&["door"]) { ("lone-door", false, 0.023) }
    else if has(&["tomb", "mound", "barrow", "cairn"]) { ("mausoleum", false, 0.5) }
    else if has(&["spring", "hot pool", "well", "fountain", "pool"]) { ("hot-spring", false, 0.1) }
    else if has(&["knight", "army", "battlefield", "armor", "skeleton", "bones", "graveyard"]) { ("sword-field", false, 0.12) }
    else if has(&["statue", "king", "head", "face", "rider", "god", "giant", "idol"]) { ("guardian", false, 0.05) }
    else if has(&["star", "glass", "splinter", "crater"]) { ("star-marble", false, 0.023) }
    else if has(&["scarecrow", "mittens", "flag", "ribbons", "climber", "coat"]) { ("red-scarf", false, 0.03) }
    else if has(&["waypost", "milestone", "pin", "post", "bell", "pole", "lamp", "lantern"]) { ("owl-post", false, 0.014) }
    else if has(&["wall", "weir"]) { ("kicked-wall", false, 0.05) }
    else { ("great-slab", false, 0.03) }
}

impl Planet {
    /// A square's region file. The same every time; a region built by hand comes back as it was written.
    pub fn region(&self, square: Square) -> Value {
        let cell = self.cell(square);
        if let Some(h) = self.by_hand.get(&cell) {
            return self.hands[*h].text.clone();
        }
        let mut n = Near::new(self, square);
        n.find_ridges();
        n.write()
    }
}

impl Near<'_> {
    fn write(&self) -> Value {
        let pl = self.pl;
        let cell = pl.cell(self.square);
        let mid = pl.mid(cell);
        let sea_only = pl.band[cell] == 255;
        let band = pl.band_of(cell);
        let land = band.land;
        let look = LANDS[land as usize];
        let boxed = |ring: &[Ft], most: f64| {
            let b = ring.iter().fold([f64::MAX, f64::MIN, f64::MAX, f64::MIN], |b, q| [b[0].min(q[0]), b[1].max(q[0]), b[2].min(q[1]), b[3].max(q[1])]);
            b[0] < most && b[1] > -most && b[2] < most && b[3] > -most
        };
        let feet = |l: &[At]| -> Vec<Ft> { l.iter().map(|p| self.feet(*p)).collect() };
        let round = |l: &[Ft]| -> Vec<Value> { l.iter().map(|q| json!([tenth(q[0]), tenth(q[1])])).collect() };

        // the coast: fine in the square, coarser out to forty miles
        let even = |step: f64, most: f64| { let k = (most / step) as i64; (-k..=k).map(|i| i as f64 * step).collect::<Vec<f64>>() };
        let mut xs = even(660.0, 17_820.0);
        for d in [19_800.0, 23_000.0, 28_000.0, 36_000.0, 48_000.0, 66_000.0, 92_000.0, 130_000.0, 210_000.0] {
            xs.insert(0, -d);
            xs.push(d);
        }
        let shores = outlines(&xs, &xs, &|x, y| { let p = self.at(x, y); if x.abs().max(y.abs()) > 30_000.0 { pl.meet_hand(p, pl.shore(p)) } else { self.land(p) } }, 700.0, 45.0, 2600.0);
        let near_sea = (0..xs.len()).any(|i| (0..xs.len()).any(|j| xs[i].abs().max(xs[j].abs()) < 50_000.0 && { let p = self.at(xs[i], xs[j]); pl.drawn(p) < 0.6 || pl.sounds.iter().any(|s| p[0] > s.2[0] - 0.4 && p[0] < s.2[1] + 0.4 && p[1] > s.2[2] - 0.8 && p[1] < s.2[3] + 0.8) || !pl.near_hand.is_empty() && pl.hand_near(p).is_some_and(|h| !h.0.coast.is_empty()) }));
        // (a coast only far off isn't worth the water, unless something of it comes within ten miles)
        let own_edge = |r: &Vec<Ft>| r.iter().any(|q| q[0].abs().max(q[1].abs()) < 52_000.0);
        let has_sea = sea_only || near_sea && (shores.iter().any(own_edge) || shores.is_empty());

        let lift_mid = pl.lift(mid[0], mid[1]).max(0.0);
        let base = if has_sea { lift_mid.min(45.0).max(30.0) } else { lift_mid }.round();
        let level = if has_sea { -base + 9.0 } else { -(band.rolling * 0.3).clamp(5.0, 15.0).round() };
        let rise = |high: f64| (high + 1.0 - base - level).round();

        // rivers: the stretches of each one's main water joined end to end, then what of it lies in the square
        let mut rivers = Vec::new();
        let mut river_lines: Vec<(Vec<Ft>, f64)> = Vec::new();
        let by_id: HashMap<(u8, usize), usize> = self.reaches.iter().enumerate().map(|(k, r)| (r.id, k)).collect();
        let fed: HashSet<usize> = self.reaches.iter().filter_map(|r| r.next.and_then(|n| by_id.get(&n).copied())).collect();
        for k in (0..self.reaches.len()).filter(|k| !fed.contains(k)) {
            let (mut line, mut wide, mut high): (Vec<Ft>, Vec<f64>, Vec<f64>) = (Vec::new(), Vec::new(), Vec::new());
            let mut at = Some(k);
            let mut steps = 0;
            while let Some(i) = at {
                let r = &self.reaches[i];
                let l = r.line.len() - 1;
                for (j, p) in r.line.iter().enumerate() {
                    if j == 0 && !line.is_empty() {
                        continue;
                    }
                    let t = j as f64 / l as f64;
                    line.push(self.feet(*p));
                    wide.push(r.wide_at(t));
                    high.push(lerp(r.high[0], r.high[1], t));
                }
                at = r.next.and_then(|n| by_id.get(&n).copied());
                steps += 1;
                if steps > 60 {
                    break;
                }
            }
            let r = &self.reaches[k];
            for part in clip(&line, OVER) {
                let of = |v: &[f64], t: f64| { let i = (t.floor() as usize).min(v.len() - 1); lerp(v[i], v[(i + 1).min(v.len() - 1)], t - t.floor()) };
                let w = [of(&wide, part[0].1), of(&wide, part[part.len() - 1].1)];
                let pts: Vec<Ft> = part.iter().map(|q| q.0).collect();
                river_lines.push((pts.clone(), w[0].max(w[1])));
                let name = if r.lava { format!("the {} Flow", pick(&["Red", "Slow", "Ember", "Molten", "Burning"], r.name, 3)) } else if r.id.0 == 4 { format!("{} Beck", pick(&["Fern", "Little", "Stony", "Mill", "Clear", "Crooked", "Otter", "Cold", "Moss", "Heron"], r.name, 3)) } else { water_name(land, r.name, "river") };
                rivers.push(json!({"name": name, "points": round(&pts), "width": [w[0].round(), w[1].round()], "level": level, "depth": if r.lava { 14.0 } else { (w[1] / 18.0).clamp(1.5, 22.0).round() }, "plain": if r.lava { 0.0 } else { (30.0 + w[1] * 0.45).min(220.0).round() }, "lava": r.lava, "rise": part.iter().map(|q| rise(of(&high, q.1))).collect::<Vec<f64>>()}));
            }
        }
        rivers.sort_by(|a, b| b["width"][1].as_f64().unwrap_or(0.0).total_cmp(&a["width"][1].as_f64().unwrap_or(0.0)));

        let mut lakes: Vec<Value> = Vec::new();
        for l in &self.lakes {
            let f = feet(&l.ring);
            if boxed(&f, OVER) {
                lakes.push(json!({"name": l.name, "outline": round(&f), "level": level, "depth": (l.r / 90.0).clamp(6.0, 40.0).round(), "lava": l.lava, "rise": rise(l.high)}));
            }
        }

        // roads: the great ones, broken where they'd run into the sea, then the lanes
        let mut roads = Vec::new();
        let mut road_lines: Vec<(Vec<Ft>, String)> = Vec::new();
        let mut landings: Vec<(At, Ft)> = Vec::new();
        for (r, line, _) in &self.roads {
            let way = &pl.roads[*r];
            let mut run: Vec<At> = Vec::new();
            let mut runs = Vec::new();
            let near = |p: At| self.feet(p).iter().all(|v| v.abs() < OVER * 1.5);
            for k in 0..line.len() {
                let wet = near(line[k]) && self.hand(line[k]) < 16_000.0 && self.land(line[k]) < 40.0;
                if !wet {
                    run.push(line[k]);
                } else if !run.is_empty() {
                    landings.push((run[run.len() - 1], unit(off(run[run.len() - 1], line[k]))));
                    runs.push(std::mem::take(&mut run));
                }
                if wet && k + 1 < line.len() && self.land(line[k + 1]) >= 40.0 {
                    landings.push((line[k + 1], unit(off(line[k + 1], line[k]))));
                }
            }
            runs.push(run);
            for run in runs.iter().filter(|r| r.len() > 1) {
                for part in clip(&feet(run), OVER) {
                    let pts: Vec<Ft> = part.iter().map(|q| q.0).collect();
                    road_lines.push((pts.clone(), way.name.clone()));
                    roads.push(json!({"name": way.name, "points": round(&pts), "width": way.wide(), "kind": if way.kind == "paved" { "paved" } else { "dirt" }}));
                }
            }
        }
        for t in &self.tracks {
            for part in clip(&feet(&t.line), OVER) {
                let pts: Vec<Ft> = part.iter().map(|q| q.0).collect();
                roads.push(json!({"name": t.name, "points": round(&pts), "width": t.wide, "kind": "dirt"}));
            }
        }

        // (the lower ones only where they stand in the square or just past it)
        let ridges: Vec<Value> = self.rises.iter().filter(|r| { let f = feet(&r.line); boxed(&f, HALF + r.wide * 1.3 + if r.high > 1200.0 { 14_000.0 } else { 1500.0 }) }).map(|r| json!({"name": r.name, "points": round(&feet(&r.line)), "height": r.high.round(), "width": r.wide.round(), "sharp": r.sharp, "mesa": r.mesa})).chain(self.horizon(mid, base)).collect();
        let knolls = self.knolls();
        let hills: Vec<Value> = knolls.iter().map(|k| json!({"name": k.name, "at": self.json(k.at), "height": k.high.round(), "radius": k.r.round()})).collect();

        // the ground's covers, each where its own noise says, kept off what it can't grow on
        let grid = even(990.0, 17_820.0);
        let bands: Vec<usize> = { let mut b: Vec<usize> = pl.cells_near(mid, SIDE * 1.4).into_iter().map(|c| pl.bands.iter().position(|b| std::ptr::eq(b, pl.band_of(c))).unwrap_or(0)).collect(); b.sort_unstable(); b.dedup(); b };
        let share = |p: At, b: usize| pl.soft(p, |c| std::ptr::eq(pl.band_of(c), &pl.bands[b]) as u8 as f64);
        // (one band's own ground: where it has more of the land than any other, its edge ragged)
        let holds = |p: At, b: usize| if bands.len() < 2 { 9000.0 } else {
            let own = share(p, b) + (noise(p, 7000.0, 811 + b as u64, 3) - 0.5) * 0.5;
            let most = bands.iter().filter(|c| **c != b).map(|c| share(p, *c) + (noise(p, 7000.0, 811 + *c as u64, 3) - 0.5) * 0.5).fold(f64::MIN, f64::max);
            (own - most) * 12_000.0
        };
        let from_hand = |p: At, own: f64, rings: &dyn Fn(&Hand) -> Vec<&Vec<Ft>>, reach: f64| {
            // at the edge of a region built by hand, what it has there
            let Some((h, q, out)) = pl.hand_near(p) else { return own };
            if out > reach {
                return own;
            }
            let c = [q[0].clamp(-HALF, HALF), q[1].clamp(-HALF, HALF)];
            let there = rings(h).into_iter().map(|r| inside_by(c[0], c[1], r)).fold(-4000.0, f64::max).clamp(-4000.0, 4000.0);
            lerp(there, own.clamp(-4000.0, 4000.0), smooth(0.0, reach, out))
        };
        let fields: Vec<(Vec<Ft>, &Field)> = self.fields.iter().map(|f| (feet(&f.ring), f)).filter(|f| boxed(&f.0, OVER + 900.0)).collect();
        let mut marshes = Vec::new();
        let mut marsh_rings: Vec<Vec<Ft>> = Vec::new();
        if bands.iter().any(|b| pl.bands[*b].marsh) {
            for r in outlines(&grid, &grid, &|x, y| {
                let p = self.at(x, y);
                let own = (noise(p, 11_000.0, 821, 3) - 0.40) * 16_000.0;
                let m = bands.iter().filter(|b| pl.bands[**b].marsh).map(|b| holds(p, *b)).fold(f64::MIN, f64::max);
                from_hand(p, own.min(m), &|h| h.marshes.iter().collect(), 9000.0).min(self.road(p).0 - 420.0).min(self.stop(p).0 - 250.0).min(self.land(p) - 500.0).min(self.river(p, 700.0) - 250.0)
            }, 1500.0, 150.0, 900.0) {
                marshes.push(json!({"name": band.name.trim_start_matches("the "), "outline": round(&r), "level": level, "pools": 0.45, "size": 340.0, "rise": rise(pl.lift(mid[0], mid[1]) - 12.0)}));
                marsh_rings.push(r);
            }
        }
        let mut dunes = Vec::new();
        for b in bands.iter().filter(|b| pl.bands[**b].dunes.is_some()) {
            let [much, high, spacing] = pl.bands[*b].dunes.unwrap_or_default();
            for r in outlines(&grid, &grid, &|x, y| {
                let p = self.at(x, y);
                let own = ((noise(p, 14_000.0, 831, 3) - 0.5 + (much - 0.5) * 0.46) * 16_000.0).min(holds(p, *b));
                from_hand(p, own, &|h| h.dunes.iter().collect(), 9000.0).min(self.road(p).0 - 500.0).min(self.stop(p).0 - 900.0).min(self.land(p) - 700.0).min(self.river(p, 1500.0) - 700.0)
            }, 2500.0, 170.0, 900.0) {
                dunes.push(json!({"name": pl.bands[*b].name, "outline": round(&r), "height": high, "spacing": spacing, "angle": 20.0}));
            }
        }
        // pools of molten rock on the lava fields
        let areas: Vec<(&Vec<At>, bool)> = pl.areas.iter().filter(|a| a.0.starts_with("LAVA") && mid[0] > a.2[0] - 0.3 && mid[0] < a.2[1] + 0.3 && mid[1] > a.2[2] - 0.4 && mid[1] < a.2[3] + 0.4).map(|a| (&a.1, a.0 == "LAVA_LAKES")).collect();
        if !areas.is_empty() {
            let fine = even(660.0, 17_820.0);
            for r in outlines(&fine, &fine, &|x, y| {
                let p = self.at(x, y);
                // (ragged at the area's edge, over a few miles)
                let q = step(p, [(noise(p, 30_000.0, 841, 2) - 0.5) * 40_000.0, (noise(p, 30_000.0, 843, 2) - 0.5) * 40_000.0]);
                let much = areas.iter().map(|(r, lake)| (inside_ring(q, r) / 9000.0).clamp(-1.0, 1.0) * 0.5 + 0.5 - if *lake { 0.0 } else { 0.35 }).fold(0.0, f64::max);
                ((noise(p, 4700.0, 851, 3) - 0.83 + 0.15 * much) * 12_000.0).min(self.road(p).0 - 900.0).min(self.stop(p).0 - 900.0).min(self.land(p) - 900.0).min(self.river(p, 900.0) - 400.0).min(self.hand(p) - 2500.0)
            }, 600.0, 60.0, 900.0) {
                lakes.push(json!({"name": "a molten pool", "outline": round(&r), "level": level, "depth": 14.0, "lava": true, "rise": rise(pl.lift(mid[0], mid[1]) - 10.0)}));
            }
        }
        let mut woods = Vec::new();
        for b in &bands {
            let w = &pl.bands[*b];
            if w.wood < 0.03 {
                continue;
            }
            for (kind, other) in [(w.kind, 1.0), (w.also, -1.0)].into_iter().take(if w.also == w.kind { 1 } else { 2 }) {
            // (in nine pieces that overlap a little: region_view tries every point against each outline whose box it's in)
            for r in (0..9).flat_map(|t| outlines(&grid[t % 3 * 12..(t % 3 * 12 + 14).min(grid.len())], &grid[t / 3 * 12..(t / 3 * 12 + 14).min(grid.len())], &|x, y| {
                let p = self.at(x, y);
                let n = noise(p, 8200.0, 861, 4) * 0.62 + noise(p, 46_000.0, 867, 2) * 0.38;
                // (the land along a great road is more cleared than not)
                let open = 0.07 * (1.0 - smooth(1200.0, 7000.0, self.road(p).0));
                let mut own = ((n - 0.5 - open + (w.wood - 0.5) * 0.34) * 20_000.0).min(holds(p, *b));
                if land == SAHRUN && w.name.contains("river") {
                    // (green keeps to the water)
                    own = own.max(1500.0 * noise(p, 5200.0, 879, 2) - 150.0 - self.river(p, 2500.0)).min(holds(p, *b));
                }
                if w.also != w.kind {
                    own = own.min(other * (0.60 - noise(p, 12_000.0, 877, 3)) * 20_000.0);
                }
                // (round a region built by hand its own woods come first, below)
                let mut v = own.min((self.hand(p) - 3200.0) * 0.8 + (noise(p, 5000.0, 873, 2) - 0.5) * 4000.0);
                v = v.min(self.stop(p).0 - 180.0).min(self.land(p) - 260.0);
                for (ring, _) in &fields {
                    if v > 0.0 {
                        v = v.min(-inside_by(x, y, ring) - 40.0);
                    }
                }
                v
            }, 600.0, 130.0, 900.0)) {
                woods.push(json!({"name": if kind == "jungle" { "the jungle" } else { "the wood" }, "outline": round(&r), "kind": kind, "density": (w.close * 100.0).round() / 100.0}));
            }
            }
        }
        for h in pl.hands.iter().filter(|h| far(mid, h.mid) < SIDE * 1.6) {
            for (ring, kind, close) in &h.woods {
                for r in outlines(&grid, &grid, &|x, y| {
                    let p = self.at(x, y);
                    let q = pl.feet(h.square, p[0], p[1]);
                    let out = (q.0.abs() - HALF).max(0.0).hypot((q.1.abs() - HALF).max(0.0));
                    let v = inside_by(q.0.clamp(-HALF, HALF), q.1.clamp(-HALF, HALF), ring).min(3000.0) - out * (0.05 + 0.75 * noise(p, 5600.0, 875, 2));
                    v.min(self.land(p) - 200.0)
                }, 900.0, 130.0, 900.0) {
                    woods.push(json!({"name": "the wood", "outline": round(&r), "kind": kind, "density": close}));
                }
            }
        }
        woods.sort_by_key(|w| std::cmp::Reverse(w["outline"].as_array().map(|a| a.len()).unwrap_or(0)));
        woods.truncate(240);
        let mut farmland: Vec<Value> = fields.iter().filter(|f| boxed(&f.0, OVER)).map(|(r, f)| json!({"name": f.name, "outline": round(r), "kind": f.kind, "density": f.size.round(), "angle": f.angle})).collect();
        // the fields of a region built by hand run on a little over its edge
        for h in pl.hands.iter().filter(|h| far(mid, h.mid) < SIDE * 1.6) {
            for (ring, kind, size, angle) in &h.farms {
                for r in outlines(&grid, &grid, &|x, y| {
                    let p = self.at(x, y);
                    let q = pl.feet(h.square, p[0], p[1]);
                    let out = (q.0.abs() - HALF).max(0.0).hypot((q.1.abs() - HALF).max(0.0));
                    let v = inside_by(q.0.clamp(-HALF, HALF), q.1.clamp(-HALF, HALF), ring).min(2600.0) - out * (0.1 + 1.5 * noise(p, 5200.0, 871, 2));
                    v.min(self.land(p) - 200.0)
                }, 900.0, 120.0, 900.0) {
                    farmland.push(json!({"name": "fields", "outline": round(&r), "kind": kind, "density": size, "angle": angle}));
                }
            }
        }
        farmland.truncate(13);

        // what stands in it
        let mut s = Sheet::default();
        for k in &self.stops {
            self.build(&mut s, &pl.stops[*k]);
        }
        for k in &self.marks {
            self.landmark(&mut s, &pl.marks[*k]);
        }
        for (p, d) in landings {
            // (the road goes on by ferry)
            if self.mine(p, 150.0) {
                let q = step(p, [d[0] * 330.0, d[1] * 330.0]);
                self.thing(&mut s, "the ferry's pier", "pier", q, facing([-d[0], -d[1]]), 60.0, 1);
                self.thing(&mut s, "the ferry", "boat", step(q, [d[0] * 200.0 + d[1] * 70.0, d[1] * 200.0 - d[0] * 70.0]), facing(d), 50.0, 7);
            }
        }
        self.marks_and_monsters(&mut s, mid, has_sea);
        self.travellers(&mut s, land);
        if has_sea {
            // rocks standing out of the sea, ice in the north
            for (p, key) in scattered(mid, 4200.0, 881, HALF * 1.45) {
                let l = self.land(p);
                if !self.mine(p, 150.0) || !(-3800.0..-350.0).contains(&l) || rnd(key, 3) > match land { KAELTHOS | ELUNWYR => 0.22, HRIMGARD => 0.4, _ => 0.10 } || self.hand(p) < 500.0 {
                    continue;
                }
                let at = self.json(p);
                if land == HRIMGARD {
                    s.things.push(json!({"name": "iceberg", "at": at, "kind": "iceberg", "facing": 0.0, "seed": key % 1000}));
                } else {
                    let tall = 50.0 + 130.0 * rnd(key, 4).powi(2);
                    s.stacks.push(json!({"name": "", "at": at, "radius": (tall * (0.35 + 0.3 * rnd(key, 5))).round(), "height": tall.round()}));
                }
            }
        }
        if land == AURELAN {
            for (p, key) in scattered(mid, 26_000.0, 891, HALF * 1.45) {
                if self.mine(p, 300.0) && rnd(key, 3) < 0.55 && self.stop(p).0 > 600.0 && !sea_only {
                    let at = self.json(p);
                    s.floating.push(json!({"name": "a sky stone", "at": at, "size": (120.0 + 420.0 * rnd(key, 4).powi(3)).round(), "height": (240.0 + 900.0 * rnd(key, 5)).round(), "shrine": rnd(key, 6) < 0.25, "seed": key % 1000}));
                }
            }
        }
        let first = self.stops.iter().map(|k| &pl.stops[*k]).filter(|t| self.mine(t.at, 0.0)).max_by(|a, b| a.r.total_cmp(&b.r));
        let views = self.views(&s, first, &road_lines, &knolls);

        let near_name = self.stops.iter().map(|k| &pl.stops[*k]).min_by(|a, b| far(mid, a.at).total_cmp(&far(mid, b.at)));
        let mark = self.marks.iter().map(|k| &pl.marks[*k]).find(|m| self.mine(m.at, 0.0));
        let name = match (first, mark, near_name) {
            (_, Some(m), _) => format!("{}, {}", m.name, band.name),
            (Some(t), _, _) => format!("{} on {}", t.name, pl.roads[t.road].name),
            _ if sea_only => "open sea".into(),
            (_, _, Some(t)) if far(mid, t.at) < SIDE * 3.0 => {
                let d = off(t.at, mid);
                let way = ["east", "northeast", "north", "northwest", "west", "southwest", "south", "southeast"][((d[1].atan2(d[0]) / TAU * 8.0).round() as i64).rem_euclid(8) as usize];
                format!("{}, {:.0} miles {way} of {}", band.name, far(mid, t.at) / MILE, t.name)
            }
            _ => band.name.clone(),
        };
        // the land's own even height over the square, and out to the horizon, over the middle's
        let grid_of = |n: i32, most: f64| -> Vec<Vec<f64>> { (0..n).map(|j| (0..n).map(|i| { let p = self.at(-most + 2.0 * most * i as f64 / (n - 1) as f64, -most + 2.0 * most * j as f64 / (n - 1) as f64); tenth(pl.lift(p[0].clamp(-89.9, 89.9), p[1]) - base) }).collect()).collect() };
        let mut out = json!({
            "name": name, "continent": format!("{}{}", look[..1].to_uppercase(), &look[1..]), "look": look, "band": band.name,
            "place": [(mid[1] * 1e5).round() / 1e5, (mid[0] * 1e5).round() / 1e5], "square": [self.square.row, self.square.col],
            "half": HALF, "base": base, "rolling": band.rolling.round(), "time": "day", "wild_trees": if land == SAHRUN { 0.0 } else { (band.lone * 100.0).round() / 100.0 },
            "ridges": ridges, "hills": hills, "rivers": rivers, "lakes": lakes, "woods": woods, "farmland": farmland, "roads": roads,
            "towns": s.towns, "castles": s.castles, "things": s.things, "lairs": s.lairs, "eggs": s.eggs, "wilds": s.wilds, "known": s.known,
            "dunes": dunes, "floating": s.floating, "stacks": s.stacks, "marshes": marshes, "falls": [],
            "houses": if self.stops.iter().any(|k| pl.stops[*k].dwarf && self.mine(pl.stops[*k].at, 0.0)) { "dwarf" } else if self.stops.iter().any(|k| pl.stops[*k].stilt && self.mine(pl.stops[*k].at, 0.0)) { "stilt" } else { "" },
            "ground": band.ground, "lift": grid_of(17, HALF), "lift_far": grid_of(41, 1_000_000.0), "views": views
        });
        // each place's walls their own wash of colour, from its land's
        let washes: &[[f64; 3]] = match land {
            SAHRUN => &[[1.0, 0.82, 0.56], [1.0, 0.74, 0.55], [1.0, 0.95, 0.84], [0.98, 0.80, 0.62], [1.0, 0.88, 0.64]],
            KAELTHOS => &[[1.0, 0.70, 0.64], [1.0, 0.90, 0.72], [0.74, 0.93, 0.90], [1.0, 0.82, 0.58]],
            VALDMERE => &[[1.0, 0.99, 0.95], [1.0, 0.92, 0.76], [1.0, 0.88, 0.80], [0.95, 0.95, 0.86], [1.0, 0.99, 0.95]],
            _ => &[],
        };
        if let Some(st) = self.stops.first().map(|k| &pl.stops[*k]).filter(|_| !washes.is_empty()) {
            out["tints"] = json!({"Plaster": washes[(st.seed % washes.len() as u64) as usize]});
        }
        if has_sea {
            let sea = |r: &[Ft], name: &str| json!({"name": name, "outline": round(r), "level": -base, "depth": if land == HRIMGARD { 400 } else { 180 }, "reef": if land == KAELTHOS { 700 } else { 0 }, "shore": match land { HRIMGARD => 300, AURELAN => 250, _ => 700 }});
            // (nothing but water: the land is somewhere over the horizon)
            let none = vec![[400_000.0, 0.0], [401_000.0, 0.0], [400_500.0, 800.0]];
            out["coast"] = sea(shores.first().unwrap_or(&none), "the shore");
            out["islands"] = shores.iter().skip(1).filter(|r| r.len() > 3).take(14).map(|r| sea(r, "")).collect();
        }
        out
    }

    /// The far mountains round a square, for its horizon.
    fn horizon(&self, mid: At, base: f64) -> Vec<Value> {
        let mut out = Vec::new();
        for (ring, r) in [82_000.0f64, 150_000.0].iter().enumerate() {
            let n = 24;
            let high: Vec<f64> = (0..n).map(|k| { let a = k as f64 / n as f64 * TAU; let p = step(mid, [a.cos() * r, a.sin() * r]); let c = self.pl.cell_at(p); if self.pl.band[c] == 255 { 0.0 } else { let b = self.pl.band_of(c); (self.pl.high[c] as f64 - base).max(0.0) + if b.hills[1] > 1000.0 { b.hills[1] * 0.6 } else { 0.0 } } }).collect();
            let ok = |k: usize| high[k % n] > if ring == 0 { 1300.0 } else { 2000.0 };
            let Some(gap) = (0..n).find(|k| !ok(*k)).or(Some(0)) else { continue };
            let mut run: Vec<usize> = Vec::new();
            for i in gap..=gap + n {
                if ok(i) && run.len() < 9 && i < gap + n {
                    run.push(i);
                    continue;
                }
                if run.len() > 1 {
                    let pts: Vec<Value> = run.iter().map(|k| { let a = *k as f64 / n as f64 * TAU; let r = r * (0.9 + 0.25 * rnd(*k as u64 + 77 * ring as u64, self.square.row as u64 / 8)); json!([(a.cos() * r).round(), (a.sin() * r).round()]) }).collect();
                    let h = run.iter().map(|k| high[k % n]).sum::<f64>() / run.len() as f64;
                    out.push(json!({"name": "mountains (far)", "points": pts, "height": h.min(11_000.0).round(), "width": if ring == 0 { 24_000 } else { 40_000 }, "sharp": 0.9, "far": true}));
                }
                run.clear();
                if ok(i) {
                    run.push(i);
                }
            }
        }
        out
    }

    /// The band's small landmarks, its monsters' lairs, and those out in the open.
    fn marks_and_monsters(&self, s: &mut Sheet, mid: At, shore: bool) {
        let mut kinds: HashSet<String> = HashSet::new();
        for (p, key) in scattered(mid, 7400.0, 901, HALF * 1.45) {
            let b = self.pl.band_of(self.pl.cell_at(p));
            if !self.mine(p, 200.0) || self.pl.band[self.pl.cell_at(p)] == 255 {
                continue;
            }
            // (each kind one to so many square miles; a cell here is about two)
            let mut dice = rnd(key, 3);
            let Some((what, _)) = b.marks.iter().find(|m| { dice -= 1.96 * 1.6 / m.1; dice < 0.0 }) else { continue };
            let (kind, thing, size) = small(what);
            if !kinds.insert(what.clone()) {
                continue;
            }
            let r = if thing { size } else { 90.0 };
            let Some(q) = self.settle(s, p, r, 1500.0) else { continue };
            if thing {
                self.thing(s, &article(what), kind, q, (rnd(key, 4) * 360.0).round(), r, key);
            } else if s.eggs.len() < 8 {
                let at = self.json(q);
                s.eggs.push(json!({"name": article(what), "kind": format!("egg:{kind}"), "at": at, "size": size, "facing": (rnd(key, 4) * 360.0).round(), "seed": 1 + key % 7, "folk": []}));
                s.taken.push((q, 90.0));
            }
        }
        let choose = |b: &Band, key: u64| -> Option<usize> {
            let mut d = rnd(key, 11) * b.monsters.iter().map(|m| m.per).sum::<f64>();
            (0..b.monsters.len()).find(|k| { d -= b.monsters[*k].per; d <= 0.0 })
        };
        for (p, key) in scattered(mid, 15_500.0, 911, HALF * 1.45) {
            if self.pl.band[self.pl.cell_at(p)] == 255 || s.lairs.len() >= 5 || rnd(key, 3) > 0.62 {
                continue;
            }
            let b = self.pl.band_of(self.pl.cell_at(p));
            let Some(k) = choose(b, key) else { continue };
            let r = 260.0;
            let Some(q) = self.settle(s, p, r, 3000.0).filter(|q| self.stop(*q).0 > 1800.0 && self.road(*q).0 > 1100.0) else { continue };
            let (kind, name) = den(&b.monsters[k], key, shore && self.land(q) < 1500.0);
            if s.lairs.iter().any(|l| l["name"] == name) {
                continue;
            }
            let at = self.json(q);
            s.lairs.push(json!({"name": name, "kind": kind, "at": at, "size": (90.0 + 30.0 * rnd(key, 5)).round() / 100.0, "facing": (rnd(key, 6) * 360.0).round(), "seed": key % 99_991, "folk": self.folk(&b.monsters[k], key, 12.0)}));
            s.taken.push((q, 500.0));
        }
        for (p, key) in scattered(mid, 9800.0, 921, HALF * 1.45) {
            let c = self.pl.cell_at(p);
            let b = self.pl.band_of(c);
            let all: f64 = b.monsters.iter().map(|m| m.per).sum();
            if self.pl.band[c] == 255 || s.wilds.len() >= 8 || !self.mine(p, 1000.0) || rnd(key, 3) > (all * 3.4 * 1.8).clamp(0.25, 0.8) {
                continue;
            }
            if self.road(p).0 < 1900.0 || self.stop(p).0 < 2000.0 || !self.dry(p, 300.0) {
                continue;
            }
            let Some(k) = choose(b, key) else { continue };
            let at = self.json(p);
            s.wilds.push(json!({"at": at, "radius": (900.0f64).min(self.road(p).0 - 900.0).round(), "folk": self.folk(&b.monsters[k], key, 7.0)}));
        }
    }

    /// Now and then somebody worth a word, by something at the roadside.
    fn travellers(&self, s: &mut Sheet, land: u8) {
        for k in &self.stops {
            let st = &self.pl.stops[*k];
            let key = mix(st.seed, 1501);
            if !self.mine(st.at, 1200.0) || s.known.len() > 1 || rnd(key, 1) > 0.45 {
                continue;
            }
            let way = &self.pl.roads[st.road];
            let m = st.mile + (st.r + 260.0) / MILE * if rnd(key, 2) < 0.5 { 1.0 } else { -1.0 };
            let d = way.way(m);
            let Some(q) = [90.0, -90.0].iter().map(|e| step(way.point(m), [-d[1] * e, d[0] * e])).find(|q| self.mine(*q, 100.0) && self.dry(*q, 40.0) && s.free(*q, 50.0) && self.tracks.iter().all(|t| off_line(*q, &t.line).0 > 45.0)) else { continue };
            let (kind, trade, says): (&str, &str, [&str; 2]) = [
                ("cabbages", "carter", ["Mind the wheel. It has opinions about hills.", "I only stopped to tie a boot. That was Tuesday."]),
                ("noodle-cart", "cook", ["One bowl is a meal. Two is a decision.", "The secret is the broth. The other secret is I forgot the first one."]),
                ("leaf-stop", "waiting", ["It always comes. I've never said what.", "You can share the umbrella. It's not raining, but you can share it."]),
                ("training-post", "sword teacher", ["Again. No, the other again.", "The post has never once hit back, and still it's winning."]),
                ("owl-post", "minds the owls", ["Letters go out at dusk. So do the mice.", "This one's for somebody who hasn't been born yet. The owl says it knows the way."]),
            ][(rnd(key, 3) * 5.0) as usize % 5];
            let size = match kind { "owl-post" => 0.014, "leaf-stop" => 0.05, _ => 0.035 };
            let what = match kind { "cabbages" => "a stopped cart", "noodle-cart" => "a noodle cart", "leaf-stop" => "a roadside stop", "training-post" => "a training post", _ => "an owl post" };
            let spot = format!("{what} by {}", st.name);
            let at = self.json(q);
            s.eggs.push(json!({"name": spot, "kind": format!("egg:{kind}"), "at": at, "size": size, "facing": 0.0, "seed": 1, "folk": []}));
            s.taken.push((q, 60.0));
            let who = ["Wat", "Isolde", "Perrin", "Maud", "Corin", "Bess", "Odo", "Tilda", "Rafe", "Senna", "Hob", "Lark"];
            let last = match land { MORDESSA => ["Cinder", "of the Ash", "Halfhorn"], SAHRUN => ["of the Wells", "Sandwalker", "Three-Camels"], ELUNWYR => ["Leafstep", "of the Lamps", "Fernhand"], KAELTHOS => ["Saltfoot", "of the Reefs", "Driftwood"], HRIMGARD => ["Snowbeard", "of the Sledges", "Cold-Hands"], AURELAN => ["Windward", "of the Herds", "Long-Rider"], _ => ["Longroad", "of the Lanes", "Milestone"] };
            let mut words: Vec<String> = says.iter().map(|w| w.to_string()).collect();
            if !st.about.is_empty() {
                words.push(format!("{}? {}", st.name, st.about));
            }
            let hues = ["#6a4a8a", "#3a6a5a", "#8a5a2c", "#a03a34", "#3c5a8a", "#c09030", "#5a6a3a"];
            s.known.push(json!({"name": format!("{} {}", pick(&who, key, 5), pick(&last, key, 6)), "trade": trade, "by": spot, "off": [4.0, -8.0], "turn": 0.0, "says": words, "people": match land { MORDESSA => "demon", ELUNWYR => if st.dwarf { "dwarf" } else { "elf" }, KAELTHOS => "beastfolk", _ => "human" }, "man": rnd(key, 7) < 0.5, "old": rnd(key, 8) < 0.25, "role": "folk", "cloak": rnd(key, 9) < 0.5, "tall": 0.0, "colors": {"cloth": pick(&hues, key, 10), "second": pick(&hues, key, 11)}}));
        }
    }

    /// The looks a square is seen by: along its road toward its town, over it all, and where she walks from.
    fn views(&self, s: &Sheet, first: Option<&Stop>, roads: &[(Vec<Ft>, String)], knolls: &[Knoll]) -> Vec<Value> {
        let two = |p: Ft| json!([p[0].round(), p[1].round()]);
        let mut out = Vec::new();
        // a stretch of the road to walk: coming up to the town if there's one, else the middle of the longest
        let long = |l: &[Ft]| l.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum::<f64>();
        let along = |l: &[Ft], d: f64| {
            let mut d = d.max(0.0);
            for w in l.windows(2) {
                let n = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
                if d <= n {
                    return [lerp(w[0][0], w[1][0], d / n.max(1e-9)), lerp(w[0][1], w[1][1], d / n.max(1e-9))];
                }
                d -= n;
            }
            l[l.len() - 1]
        };
        let town = first.map(|t| (self.feet(t.at), t.r));
        let mut walk: Vec<Ft> = Vec::new();
        let best = roads.iter().filter(|r| town.is_none_or(|t| r.0.iter().any(|q| (q[0] - t.0[0]).hypot(q[1] - t.0[1]) < t.1.max(500.0)))).max_by(|a, b| long(&a.0).total_cmp(&long(&b.0))).or(roads.first());
        if let Some((l, _)) = best {
            let all = long(l);
            let ok = |d: f64| {
                let p = along(l, d);
                let q = self.at(p[0], p[1]);
                p[0].abs().max(p[1].abs()) < HALF - 700.0 && self.river(q, 200.0) > 60.0 && town.is_none_or(|t| (p[0] - t.0[0]).hypot(p[1] - t.0[1]) > t.1 + 60.0)
            };
            let goal = town.map(|t| t.0).unwrap_or([0.0, 0.0]);
            let want = town.map(|t| t.1 + 900.0).unwrap_or(0.0);
            let start = (0..(all / 100.0) as usize).map(|k| k as f64 * 100.0).filter(|d| (0..8).all(|k| ok(d + k as f64 * 100.0))).min_by(|a, b| {
                let cost = |d: f64| { let p = along(l, d); ((p[0] - goal[0]).hypot(p[1] - goal[1]) - want).abs() };
                cost(*a).total_cmp(&cost(*b))
            });
            if let Some(d) = start {
                walk = (0..=6).map(|k| along(l, d + k as f64 * 115.0)).collect();
                if (walk[6][0] - goal[0]).hypot(walk[6][1] - goal[1]) > (walk[0][0] - goal[0]).hypot(walk[0][1] - goal[1]) {
                    walk.reverse();
                }
            }
        }
        if walk.is_empty() {
            // open ground: the first dry level stretch out from the middle
            for k in 0..900 {
                let (a, d) = (k as f64 * 2.399, 480.0 * (k as f64).sqrt());
                let p = [a.cos() * d, a.sin() * d];
                if d < HALF - 900.0 && [0.0, 200.0, 400.0].iter().all(|x| self.room(self.at(p[0] + x, p[1]), 60.0)) {
                    walk = vec![p, [p[0] + 200.0, p[1]], [p[0] + 400.0, p[1]]];
                    break;
                }
            }
        }
        if walk.is_empty() {
            walk = vec![[0.0, 0.0], [300.0, 0.0]];
        }
        let a = walk[0];
        let look = town.map(|t| t.0).unwrap_or(walk[walk.len() - 1]);
        let d = unit([look[0] - a[0], look[1] - a[1]]);
        // the vista: the nearest hilltop that looks over the town, or high over the road
        let hill = knolls.iter().map(|k| (self.feet(k.at), k)).filter(|(p, k)| p[0].abs().max(p[1].abs()) < HALF - 1000.0 && k.high > 60.0).min_by(|p, q| { let c = |p: Ft| ((p[0] - look[0]).hypot(p[1] - look[1]) - 4500.0).abs(); c(p.0).total_cmp(&c(q.0)) }).map(|(p, _)| p);
        match hill {
            Some(h) => out.push(json!({"name": "vista", "eye": [h[0].round(), h[1].round(), 30], "look": [look[0].round(), look[1].round(), 40], "fov": 58})),
            None => out.push(json!({"name": "vista", "eye": [(a[0] - d[0] * 500.0 - d[1] * 90.0).round(), (a[1] - d[1] * 500.0 + d[0] * 90.0).round(), 70], "look": [(a[0] + d[0] * 2500.0).round(), (a[1] + d[1] * 2500.0).round(), 30], "fov": 60})),
        }
        out.push(json!({"name": "walk", "eye": [0, 0, 0], "look": [0, 0, 0], "fov": 58, "walk": walk.iter().map(|p| two(*p)).collect::<Vec<_>>(), "from": 40}));
        out.push(json!({"name": "road", "eye": [(a[0] - d[0] * 30.0).round(), (a[1] - d[1] * 30.0).round(), 9], "look": [(a[0] + d[0] * 600.0).round(), (a[1] + d[1] * 600.0).round(), 24], "fov": 62}));
        out.push(json!({"name": "over", "eye": [(look[0] - 6500.0).round(), (look[1] - 9500.0).round(), 3200], "look": [look[0].round(), look[1].round(), 0], "fov": 54}));
        for (k, l) in s.lairs.iter().enumerate() {
            out.push(json!({"name": format!("lair-{}", k + 1), "lair": l["name"], "eye": [-39, -136, 34], "look": [0, 6, 5], "fov": 46}));
        }
        for (k, l) in s.known.iter().enumerate() {
            out.push(json!({"name": format!("known-{}", k + 1), "lair": l["name"], "eye": [-2.5, -11, 5.4], "look": [0, 0, 3.6], "fov": 40}));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;
    use std::path::PathBuf;
    use std::sync::OnceLock;

    /// The world's folder and height map: PLANET_WORLD and PLANET_HEIGHTS, or beside the engine.
    fn planet() -> &'static Planet {
        static PLANET: OnceLock<Planet> = OnceLock::new();
        PLANET.get_or_init(open)
    }
    fn open() -> Planet {
        let near = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../neverdeep");
        let world = std::env::var("PLANET_WORLD").map(PathBuf::from).unwrap_or(near.join("data/world"));
        let heights = std::env::var("PLANET_HEIGHTS").map(PathBuf::from).unwrap_or(near.join("heights.bin"));
        Planet::open(&world, &heights).expect("the world (PLANET_WORLD, PLANET_HEIGHTS say where)")
    }
    /// Some land squares, always the same: half anywhere, half where a road's places are.
    fn some(n: usize, salt: u64) -> Vec<Square> {
        let pl = planet();
        let total = pl.band.len() as f64;
        let mut out = Vec::new();
        let mut k = 0;
        while out.len() < n {
            k += 1;
            let c = if k % 2 == 0 { (rnd(salt, k) * total) as usize } else { pl.cell_at(pl.stops[(rnd(salt, k) * pl.stops.len() as f64) as usize].at) };
            let m = pl.mid(c);
            let s = pl.square_at(m[0], m[1]);
            if pl.is_land(s) && pl.by_hand(s).is_none() {
                out.push(s);
            }
        }
        out
    }
    /// Where a file's lines cross one of its edges (feet along it), with what each is.
    fn crossings(v: &Value, side: usize, at: f64) -> Vec<(&'static str, f64)> {
        let mut out = Vec::new();
        let mut line = |what: &'static str, l: &[Ft]| {
            for w in l.windows(2) {
                let (a, b) = (w[0], w[1]);
                if (a[side] > at) != (b[side] > at) {
                    let q = lerp(a[1 - side], b[1 - side], (at - a[side]) / (b[side] - a[side]));
                    if q.abs() < HALF {
                        out.push((what, q));
                    }
                }
            }
        };
        for r in list(v, "roads") {
            line("road", &pairs(&r["points"]));
        }
        for r in list(v, "rivers") {
            line(if r["lava"] == true { "lava" } else { "river" }, &pairs(&r["points"]));
        }
        for c in std::iter::once(&v["coast"]).chain(list(v, "islands")).filter(|c| c.is_object()) {
            let mut l = pairs(&c["outline"]);
            l.extend(l.first().copied());
            line("coast", &l);
        }
        out
    }
    /// What crosses the shared edge of two squares on one side and not on the other: how many, of how many.
    fn unmet(a: Square, b: Square, va: &Value, vb: &Value, east: bool, says: &mut Vec<String>) -> usize {
        let pl = planet();
        let side = if east { 0 } else { 1 };
        let (one, two) = (crossings(va, side, HALF), crossings(vb, side, -HALF));
        let to = |s: Square, t: Square, q: f64, edge: f64| if east { q } else { let p = pl.spot(s, q, edge); pl.feet(t, p.0, p.1).0 };
        let two: Vec<(&str, f64)> = two.into_iter().map(|(w, q)| (w, to(b, a, q, -HALF))).collect();
        let reach = |q: f64| { let o = to(a, b, q, HALF); q.abs() < HALF - 40.0 && o.abs() < HALF - 40.0 };
        let count = one.iter().filter(|q| reach(q.1)).count();
        for (from, other, who) in [(&one, &two, a), (&two, &one, b)] {
            for (what, q) in from.iter().filter(|q| reach(q.1)) {
                if other.iter().any(|(w, o)| w == what && (o - q).abs() < 10.0) {
                    continue;
                }
                // (a point of land or water too thin for the other's grid)
                if *what == "coast" && from.iter().any(|(w, o)| w == what && o != q && (o - q).abs() < 700.0) {
                    continue;
                }
                // (where a region's own road stops short of its edge)
                let p = pl.spot(a, if east { HALF } else { *q }, if east { *q } else { HALF });
                if *what == "road" && pl.roads.iter().any(|w| (0..2).any(|e| w.into[e].is_none() && far([p.0, p.1], w.point(e as f64 * w.miles)) < 30.0)) {
                    continue;
                }
                says.push(format!("{what} at {q:.0} of {who:?}, {} edge", if east { "east" } else { "north" }));
            }
        }
        count
    }

    #[test]
    fn neighbours_meet() {
        let pl = planet();
        let (mut met, mut pairs, mut says) = (0, 0, Vec::new());
        let mut squares = some(150, 11);
        // the coasts too, and the edges of every region built by hand
        squares.extend((0..).map(|k| (rnd(13, k) * pl.band.len() as f64) as usize).filter(|c| pl.sea[*c] == 1 || pl.sea[*c] == 0).take(60).map(|c| { let m = pl.mid(c); pl.square_at(m[0], m[1]) }));
        for h in &pl.hands {
            squares.extend([h.square, pl.next(h.square, -1, 0), pl.next(h.square, 0, -1)]);
        }
        for s in squares {
            let v = pl.region(s);
            let e = pl.next(s, 1, 0);
            met += unmet(s, e, &v, &pl.region(e), true, &mut says);
            pairs += 1;
            for k in [0, 1] {
                let n = pl.next(s, k, 1);
                met += unmet(s, n, &v, &pl.region(n), false, &mut says);
                pairs += 1;
            }
        }
        eprintln!("{pairs} pairs of neighbours, {met} crossings");
        assert!(pairs >= 200 && met > 200);
        assert!(says.is_empty(), "{} don't meet:\n{}", says.len(), says[..says.len().min(40)].join("\n"));
    }

    #[test]
    fn the_same_every_time() {
        let other = open();
        for s in some(25, 17) {
            assert_eq!(planet().region(s).to_string(), other.region(s).to_string());
        }
    }

    // the fields region_view reads, as it reads them
    #[derive(Deserialize)]
    struct Line {
        points: Vec<Ft>,
    }
    #[derive(Deserialize)]
    struct River {
        points: Vec<Ft>,
        width: [f64; 2],
        level: f64,
        depth: f64,
        plain: f64,
        #[allow(dead_code)]
        lava: bool,
        rise: Vec<f64>,
    }
    #[derive(Deserialize)]
    struct Ring {
        outline: Vec<Ft>,
    }
    #[derive(Deserialize)]
    struct Cover {
        outline: Vec<Ft>,
        kind: String,
        density: f64,
    }
    #[derive(Deserialize)]
    struct Road {
        points: Vec<Ft>,
        width: f64,
        kind: String,
    }
    #[derive(Deserialize)]
    struct Town {
        name: String,
        at: Ft,
        kind: String,
        radius: f64,
        #[allow(dead_code)]
        walls: bool,
        #[allow(dead_code)]
        rings: u32,
        #[allow(dead_code)]
        seed: u64,
    }
    #[derive(Deserialize)]
    struct Thing {
        name: String,
        at: Ft,
        #[serde(default)]
        kind: String,
        #[allow(dead_code)]
        facing: f64,
        #[allow(dead_code)]
        seed: u64,
        #[serde(default)]
        folk: Vec<(String, u32)>,
        #[serde(default)]
        size: f64,
    }
    #[derive(Deserialize)]
    struct Wild {
        #[allow(dead_code)]
        at: Ft,
        radius: f64,
        folk: Vec<(String, u32)>,
    }
    #[derive(Deserialize)]
    struct View {
        name: String,
        #[allow(dead_code)]
        eye: [f64; 3],
        #[allow(dead_code)]
        look: [f64; 3],
        fov: f64,
        #[serde(default)]
        walk: Vec<Ft>,
    }
    #[derive(Deserialize)]
    struct Known {
        by: String,
        says: Vec<String>,
        #[allow(dead_code)]
        off: Ft,
    }
    #[derive(Deserialize)]
    struct Region {
        name: String,
        look: String,
        place: [f64; 2],
        half: f64,
        base: f64,
        rolling: f64,
        ridges: Vec<Line>,
        rivers: Vec<River>,
        lakes: Vec<Ring>,
        coast: Option<Ring>,
        #[serde(default)]
        islands: Vec<Ring>,
        woods: Vec<Cover>,
        farmland: Vec<Cover>,
        roads: Vec<Road>,
        towns: Vec<Town>,
        castles: Vec<Thing>,
        things: Vec<Thing>,
        lairs: Vec<Thing>,
        eggs: Vec<Thing>,
        wilds: Vec<Wild>,
        known: Vec<Known>,
        views: Vec<View>,
        lift: Vec<Vec<f64>>,
    }

    fn off_points(p: Ft, l: &[Ft]) -> f64 {
        l.windows(2).map(|w| near_origin([w[0][0] - p[0], w[0][1] - p[1]], [w[1][0] - p[0], w[1][1] - p[1]]).0).fold(f64::MAX, f64::min)
    }

    #[test]
    fn a_region_file_with_nothing_in_the_water() {
        let mut wrong = Vec::new();
        let (mut towns, mut things, mut lairs, mut bridges, mut most) = (0, 0, 0, 0, (0, 0));
        for s in some(300, 19) {
            let r: Region = serde_json::from_value(planet().region(s)).unwrap_or_else(|e| panic!("{s:?}: {e}"));
            assert!(!r.name.is_empty() && r.half == HALF && r.base >= 0.0 && r.rolling > 0.0 && LANDS.contains(&r.look.as_str()) && r.place[1].abs() < 90.0 && r.lift.len() == 17);
            assert!(r.ridges.iter().all(|l| l.points.len() > 1) && r.farmland.len() < 14 && r.woods.len() < 250 && r.roads.len() < 200);
            assert!(r.woods.iter().chain(&r.farmland).all(|c| c.outline.len() > 2 && c.density > 0.0 && !c.kind.is_empty()));
            let mut wet = |what: &str, p: Ft, room: f64, road: bool| {
                let dry = r.rivers.iter().all(|v| off_points(p, &v.points) > v.width[0].max(v.width[1]) / 2.0 + room)
                    && r.lakes.iter().all(|l| inside_by(p[0], p[1], &l.outline) < -room)
                    && r.coast.iter().chain(&r.islands).map(|c| inside_by(p[0], p[1], &c.outline)).reduce(f64::max).is_none_or(|d| d > room);
                if !dry {
                    wrong.push(format!("{what} in the water at {p:?} of {s:?} ({})", r.name));
                }
                if road && r.roads.iter().any(|l| off_points(p, &l.points) < l.width / 2.0 + 12.0) {
                    wrong.push(format!("{what} on a road at {p:?} of {s:?} ({})", r.name));
                }
            };
            for t in &r.towns {
                wet(&t.name, t.at, t.radius * 0.95, false);
                assert!(!t.kind.is_empty());
                towns += 1;
            }
            for t in &r.castles {
                wet(&t.name, t.at, 90.0 * t.size, true);
            }
            for t in r.things.iter().filter(|t| !matches!(t.kind.as_str(), "boat" | "pier" | "iceberg" | "wreck")) {
                wet(&t.name, t.at, 20.0, true);
                things += 1;
            }
            for t in r.lairs.iter().chain(&r.eggs) {
                wet(&t.name, t.at, 20.0, true);
                assert!(t.size > 0.0 && t.at[0].abs() < HALF && t.at[1].abs() < HALF);
            }
            for l in &r.lairs {
                lairs += 1;
                assert!(!l.folk.is_empty(), "{} is empty", l.name);
            }
            let real = |f: &[(String, u32)]| f.iter().all(|(n, c)| *c > 0 && planet().forms.values().flatten().any(|m| m.name == *n));
            assert!(r.wilds.iter().all(|w| w.radius > 100.0 && real(&w.folk)) && r.lairs.iter().all(|l| real(&l.folk)));
            assert!(r.known.iter().all(|k| !k.says.is_empty() && r.eggs.iter().any(|e| e.name == k.by)));
            assert!(r.rivers.iter().all(|v| v.points.len() == v.rise.len() && v.depth > 0.0 && v.plain >= 0.0 && v.level < 60.0));
            assert!(r.roads.iter().all(|v| v.points.len() > 1 && !v.kind.is_empty()));
            let walk = r.views.iter().find(|v| v.name == "walk").expect("somewhere to start");
            assert!(walk.walk.len() > 1 && walk.fov > 0.0 && r.views.iter().any(|v| v.name == "vista"));
            for p in &walk.walk {
                wet("the walk", *p, 10.0, false);
            }
            // (how often a great road crosses the same square's water)
            let mut over = 0;
            for l in r.roads.iter().filter(|l| l.kind == "paved" || l.width > 14.5) {
                for v in &r.rivers {
                    for a in l.points.windows(2) {
                        for b in v.points.windows(2) {
                            let side = |p: Ft, q: Ft, c: Ft| (q[0] - p[0]) * (c[1] - p[1]) - (q[1] - p[1]) * (c[0] - p[0]) > 0.0;
                            over += (side(a[0], a[1], b[0]) != side(a[0], a[1], b[1]) && side(b[0], b[1], a[0]) != side(b[0], b[1], a[1])) as usize;
                        }
                    }
                }
            }
            bridges += over;
            most = most.max((over, s.row * 10_000 + s.col));
        }
        eprintln!("{towns} towns, {things} things, {lairs} lairs, {bridges} bridges, the most in one square {most:?}");
        assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong[..wrong.len().min(40)].join("\n"));
    }

    #[test]
    fn regions_built_by_hand_keep_their_squares() {
        let pl = planet();
        assert_eq!(pl.by_hand.len(), 18);
        for h in &pl.hands {
            assert_eq!(pl.by_hand(h.square), Some(h.file.as_str()));
            assert_eq!(pl.hand_square(&h.file), Some(h.square));
            assert_eq!(pl.region(h.square), h.text);
            let place = pair(&h.text["place"]);
            let f = pl.feet(h.square, place[1], place[0]);
            assert!(f.0.abs() <= HALF && f.1.abs() <= HALF);
            // and every great road that starts there goes on from its edge
            let (la, lo) = pl.spot(h.square, HALF + 10.0, 0.0);
            assert_eq!(pl.square_at(la, lo), pl.next(h.square, 1, 0));
        }
    }

    #[test]
    fn squares_tile_the_planet() {
        let pl = planet();
        for k in 0..2000u64 {
            let (la, lo) = (rnd(23, k) * 176.0 - 88.0, rnd(29, k) * 360.0 - 180.0);
            let s = pl.square_at(la, lo);
            let f = pl.feet(s, la, lo);
            assert!(f.0.abs() <= HALF + 0.01 && f.1.abs() <= HALF + 0.01, "{s:?} {f:?}");
            let p = pl.spot(s, f.0, f.1);
            assert!((p.0 - la).abs() < 1e-9 && wrap(p.1 - lo).abs() < 1e-9);
            assert_eq!(pl.next(pl.next(s, 3, 0), -3, 0), s);
            let (n, x, y) = pl.over_edge(s, HALF + 5.0, 100.0);
            assert!(n == pl.next(s, 1, 0) && (x + HALF - 5.0).abs() < 0.01 && (y - 100.0).abs() < 0.01);
        }
    }

    #[test]
    fn the_plans_bridges_and_places_are_there() {
        let pl = planet();
        let (mut all, mut missing) = (0, Vec::new());
        for st in pl.stops.iter().filter(|s| s.kind == "bridge") {
            let v = pl.region(pl.square_at(st.at[0], st.at[1]));
            let f = pl.feet(pl.square_at(st.at[0], st.at[1]), st.at[0], st.at[1]);
            all += 1;
            let road = list(&v, "roads").iter().filter(|r| r["name"] == pl.roads[st.road].name.as_str()).flat_map(|r| pairs(&r["points"]).windows(2).map(|w| [w[0], w[1]]).collect::<Vec<_>>()).collect::<Vec<_>>();
            let over = list(&v, "rivers").iter().any(|r| pairs(&r["points"]).windows(2).any(|b| road.iter().any(|a| {
                let side = |p: Ft, q: Ft, c: Ft| (q[0] - p[0]) * (c[1] - p[1]) - (q[1] - p[1]) * (c[0] - p[0]) > 0.0;
                side(a[0], a[1], b[0]) != side(a[0], a[1], b[1]) && side(b[0], b[1], a[0]) != side(b[0], b[1], a[1]) && (a[0][0] - f.0).hypot(a[0][1] - f.1) < 5000.0
            })));
            if !over {
                missing.push(format!("{} ({:.3}, {:.3})", st.name, st.at[0], st.at[1]));
            }
        }
        eprintln!("{} places on the roads; {all} named bridges, {} without a river: {}", pl.stops.len(), missing.len(), missing.join(", "));
        assert!(pl.stops.len() > 2850 && missing.len() * 8 <= all);
        // every town, village and fort stands in the file of its square
        for k in 0..150u64 {
            let st = &pl.stops[(rnd(41, k) * pl.stops.len() as f64) as usize];
            let v = pl.region(pl.square_at(st.at[0], st.at[1]));
            let has = |l: &str| list(&v, l).iter().any(|t| t["name"] == st.name.as_str());
            if matches!(st.kind.as_str(), "city" | "town" | "village" | "harbor" | "market") {
                assert!(has("towns"), "{} isn't in its square", st.name);
            } else if !has("castles") && !has("things") {
                eprintln!("no room for {} ({}) at {:.3}, {:.3}", st.name, st.kind, st.at[0], st.at[1]);
            }
        }
    }

    #[test]
    fn quick_enough() {
        let all = some(60, 31);
        let t = std::time::Instant::now();
        let mut worst = 0.0f64;
        for s in &all {
            let one = std::time::Instant::now();
            planet().region(*s);
            worst = worst.max(one.elapsed().as_secs_f64());
        }
        eprintln!("{:.3} s a square, {worst:.3} s the slowest", t.elapsed().as_secs_f64() / all.len() as f64);
        assert!(worst < 2.0);
    }
}
