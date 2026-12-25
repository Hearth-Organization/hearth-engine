//! Ships and airships: a passage booked at a quay or a docking tower, then lived aboard until it's over. A ship keeps to its
//! lane at 10 miles an hour, and an hour is an hour (the owner, Dec 24, 2026: "boats will need to take a long time"); an
//! airship makes 30, an hour going by every minute. Both have a crew, so they go on while the game's closed. What's round
//! them: the open sea streaming by, or the country a half a mile below, whichever the way there goes over.

use crate::colossus::{self, Port};
use glam::{Mat4, Vec3};
use hearth_render::{Fog, Material, MaterialKind, MeshData, MeshId, Object, Particle, Renderer, Scene, Vertex, Water};
use std::f32::consts::TAU;
use std::path::PathBuf;

/// How high over the middle of the region she left the craft is kept (metres; any higher, and the sky's directions go coarse).
pub const ALOFT: f32 = 1000.0;
/// The country's distance under an airship's deck.
const HIGH: f32 = 640.0;
/// One stretch of country, each way; how fast it goes by (metres a second: quicker than it would, or a crossing of a
/// thousand miles would see one wood).
const TILE: f32 = 5200.0;
const OVER: f32 = 46.0;
const SHIP_PACE: f32 = 5.2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Craft {
    Ship,
    Airship,
}

impl Craft {
    pub const ALL: [Craft; 2] = [Craft::Ship, Craft::Airship];
    pub fn name(self) -> &'static str {
        match self { Craft::Ship => "ship", Craft::Airship => "airship" }
    }
    /// The number that means the way aboard, not one of the houses' doors.
    pub fn door(self) -> usize {
        match self { Craft::Ship => usize::MAX - 1, Craft::Airship => usize::MAX - 2 }
    }
    /// Miles made in a minute of the clock on the wall.
    fn miles_a_minute(self) -> f64 {
        match self { Craft::Ship => 10.0 / 60.0, Craft::Airship => 30.0 }
    }
}

/// Where one can be had, in the square she's in: before it, and which way one goes aboard.
#[derive(Clone, Copy, Debug)]
pub struct Dock {
    pub craft: Craft,
    pub at: Vec3,
    pub yaw: f32,
}

/// Somewhere a passage can be booked to.
pub struct Call {
    pub name: String,
    pub land: String,
    /// A region's name, or a spot (`at:north,east`).
    pub to: String,
    pub miles: f64,
    /// The lane's name (ships).
    pub lane: String,
    over: Option<Port>,
}

/// On the way.
pub struct Passage {
    pub craft: Craft,
    pub to: String,
    pub region: String,
    pub miles: f64,
    /// Seconds since 1970, when it left.
    began: f64,
    /// For each two-hundredth of the way: the land it's over (planet.rs's number), or none, the sea.
    over: Vec<Option<usize>>,
}

fn now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

fn quick() -> f64 {
    // (VOYAGE=times as fast, for trying it)
    std::env::var("VOYAGE").ok().and_then(|q| q.parse::<f64>().ok()).unwrap_or(1.0)
}

fn kept() -> PathBuf {
    colossus::regions().join("passage.json")
}

fn roads() -> serde_json::Value {
    let dir = PathBuf::from(std::env::var("PLANET").unwrap_or("planet".into()));
    std::fs::read_to_string(dir.join("world/great-roads.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

/// Every harbour of the world and each city a sea lane puts in at: its name and place (degrees north and east).
pub fn harbors() -> Vec<(String, [f64; 2])> {
    let v = roads();
    let at = |p: &serde_json::Value| Some([p[0].as_f64()?, p[1].as_f64()?]);
    let mut out: Vec<(String, [f64; 2])> = v["harbors"].as_array().into_iter().flatten().filter_map(|h| Some((h["name"].as_str()?.to_string(), at(&h["water"]).or(at(&h["at"]))?))).collect();
    for r in v["roads"].as_array().into_iter().flatten().filter(|r| r["kind"] == "sea") {
        let Some(line) = r["points"].as_array() else { continue };
        for (p, who) in [(line.first(), "from"), (line.last(), "to")] {
            if let (Some(q), Some(name)) = (p.and_then(at), r[who].as_str()) {
                if !out.iter().any(|h| colossus::miles(h.1, q) < 12.0) {
                    out.push((name.to_string(), q));
                }
            }
        }
    }
    out
}

/// Which way one place lies from another over the round world (radians, 0 due east, a quarter turn north).
pub fn toward(a: [f64; 2], b: [f64; 2]) -> f64 {
    let (la, lb, d) = (a[0].to_radians(), b[0].to_radians(), (b[1] - a[1]).to_radians());
    (la.cos() * lb.sin() - la.sin() * lb.cos() * d.cos()).atan2(d.sin() * lb.cos())
}

/// Where a craft goes from here: an airship to every city, a ship along the lanes that touch this shore. Nearest first.
/// `place`: degrees north and east.
pub fn calls(craft: Craft, region: &str, place: Option<(f64, f64)>) -> Vec<Call> {
    let all = colossus::ports();
    let mut out: Vec<Call> = match craft {
        Craft::Airship => {
            let Some(here) = all.iter().find(|p| p.region == region) else { return Vec::new() };
            all.iter().filter(|p| p.region != region).map(|p| Call { name: p.name.clone(), land: p.land.clone(), to: p.region.clone(), miles: colossus::miles_between(here, p), lane: String::new(), over: Some(p.clone()) }).collect()
        }
        Craft::Ship => {
            let v = roads();
            let at = |p: &serde_json::Value| Some([p[0].as_f64()?, p[1].as_f64()?]);
            let here = place.map(|p| [p.0, p.1]).or(all.iter().find(|p| p.region == region).map(|p| p.at));
            let Some(here) = here else { return Vec::new() };
            let far = |a: [f64; 2], b: [f64; 2]| colossus::miles(a, b);
            v["roads"].as_array().into_iter().flatten().filter(|r| r["kind"] == "sea").filter_map(|r| {
                let line = r["points"].as_array()?;
                let ends = [(at(line.first()?)?, r["from"].as_str()?), (at(line.last()?)?, r["to"].as_str()?)];
                let k = (0..2).find(|k| far(ends[*k].0, here) < 9.0)?;
                let (end, city) = ends[1 - k];
                let p = all.iter().find(|p| p.name == city)?;
                // (it puts in at the city's own shore, or the harbor its road goes down to)
                let harbor = v["harbors"].as_array().into_iter().flatten().filter_map(|h| Some((far(at(&h["at"])?, end), h["name"].as_str()?, at(&h["at"])?))).min_by(|a, b| a.0.total_cmp(&b.0)).filter(|h| h.0 < 9.0);
                let (name, to) = match harbor { Some((_, h, q)) if far(p.at, end) > 9.0 => (format!("{h}, for {city}"), format!("at:{},{}", q[0], q[1])), _ => (city.to_string(), p.region.clone()) };
                Some(Call { name, land: p.land.clone(), to, miles: r["miles"].as_f64()?, lane: r["name"].as_str()?.to_string(), over: None })
            }).collect()
        }
    };
    out.sort_by(|a, b| a.miles.total_cmp(&b.miles));
    out
}

impl Passage {
    pub fn book(craft: Craft, region: &str, call: &Call) -> Passage {
        let over = call.over.as_ref().and_then(|to| Some(colossus::over(colossus::ports().iter().find(|p| p.region == region)?, to))).unwrap_or(vec![None; 200]);
        let p = Passage { craft, to: call.name.clone(), region: call.to.clone(), miles: call.miles, began: now(), over };
        p.keep();
        p
    }

    fn keep(&self) {
        let v = serde_json::json!({ "craft": self.craft.name(), "to": self.to, "region": self.region, "miles": self.miles, "began": self.began, "over": self.over });
        let new = kept().with_extension("json.new");
        if let Err(e) = std::fs::write(&new, v.to_string()).and_then(|()| std::fs::rename(&new, kept())) {
            eprintln!("the passage couldn't be kept: {e}");
        }
    }

    /// The one she was on when the game was closed.
    pub fn kept() -> Option<Passage> {
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(kept()).ok()?).ok()?;
        let craft = Craft::ALL.into_iter().find(|c| v["craft"] == c.name())?;
        Some(Passage { craft, to: v["to"].as_str()?.into(), region: v["region"].as_str()?.into(), miles: v["miles"].as_f64()?, began: v["began"].as_f64()?, over: v["over"].as_array()?.iter().map(|o| o.as_u64().map(|k| k as usize)).collect() })
    }

    pub fn done(&self) -> f64 {
        ((now() - self.began).max(0.0) / 60.0 * self.craft.miles_a_minute() * quick()).min(self.miles)
    }

    pub fn arrived(&self) -> bool {
        self.done() >= self.miles
    }

    /// Over: forgotten, and where she's come to.
    pub fn ashore(self) -> String {
        if let Err(e) = std::fs::remove_file(kept()) {
            eprintln!("the passage is still written down: {e}");
        }
        self.region
    }

    fn over(&self, miles: f64) -> Option<usize> {
        self.over.get(((miles / self.miles.max(1.0)) * self.over.len() as f64) as usize).or(self.over.last()).copied().flatten()
    }

    pub fn says(&self) -> String {
        let done = self.done();
        let how = match (self.craft, self.over(done)) { (Craft::Ship, _) => "Under sail", (_, None) => "Over the sea", _ => "Aloft" };
        format!("{how} to {}: {:.0} of {:.0} miles, {} left", self.to, done, self.miles, how_long((self.miles - done) / self.craft.miles_a_minute() / quick()))
    }
}

/// So many minutes, as one would say it.
pub fn how_long(minutes: f64) -> String {
    let one = |n: f64, what: &str| { let n = n.round().max(1.0); format!("{n:.0} {what}{}", if n == 1.0 { "" } else { "s" }) };
    if minutes < 1.0 { "less than a minute".into() } else if minutes < 100.0 { one(minutes, "minute") } else if minutes < 48.0 * 60.0 { one(minutes / 60.0, "hour") } else { one(minutes / 1440.0, "day") }
}

/// How long a passage would take (minutes of the clock on the wall).
pub fn minutes(craft: Craft, miles: f64) -> f64 {
    miles / craft.miles_a_minute()
}

fn dice(a: usize, b: i64) -> f32 {
    crate::hash(a as i64, b, 9341)
}

/// What the country looks like from up there, land by land: open ground, fields or bare patches (two), woods, heights.
const LOOKS: [[[f32; 3]; 5]; 7] = [
    [[0.30, 0.50, 0.14], [0.62, 0.52, 0.18], [0.40, 0.56, 0.18], [0.09, 0.26, 0.09], [0.44, 0.42, 0.38]], // Valdmere
    [[0.20, 0.12, 0.11], [0.30, 0.14, 0.10], [0.14, 0.09, 0.10], [0.30, 0.05, 0.08], [0.10, 0.08, 0.10]], // Mordessa
    [[0.74, 0.54, 0.28], [0.80, 0.62, 0.34], [0.66, 0.44, 0.22], [0.30, 0.38, 0.14], [0.58, 0.28, 0.16]], // Sahrun
    [[0.24, 0.46, 0.18], [0.34, 0.54, 0.24], [0.46, 0.40, 0.52], [0.06, 0.28, 0.17], [0.46, 0.48, 0.46]], // Elunwyr
    [[0.20, 0.50, 0.12], [0.34, 0.58, 0.16], [0.62, 0.56, 0.34], [0.05, 0.30, 0.10], [0.26, 0.24, 0.22]], // Kaelthos
    [[0.80, 0.86, 0.94], [0.70, 0.78, 0.90], [0.88, 0.92, 0.97], [0.10, 0.22, 0.20], [0.40, 0.42, 0.50]], // Hrimgard
    [[0.58, 0.54, 0.24], [0.66, 0.60, 0.30], [0.48, 0.50, 0.22], [0.22, 0.34, 0.14], [0.52, 0.46, 0.40]], // Aurelan
];

/// Smooth bumps that meet themselves again at a tile's far side, 0 to 1.
fn round_noise(u: f32, v: f32, waves: i32, seed: i64) -> f32 {
    let (x, y) = (u * waves as f32, v * waves as f32);
    let (i, j) = (x.floor() as i32, y.floor() as i32);
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let (a, b) = (ease(x - i as f32), ease(y - j as f32));
    let h = |i: i32, j: i32| crate::hash(i.rem_euclid(waves) as i64, j.rem_euclid(waves) as i64, 9400 + seed as u64);
    let mix = |p: f32, q: f32, t: f32| p + (q - p) * t;
    mix(mix(h(i, j), h(i + 1, j), a), mix(h(i, j + 1), h(i + 1, j + 1), a), b)
}

fn bumps(u: f32, v: f32, waves: i32, seed: i64) -> f32 {
    round_noise(u, v, waves, seed) * 0.55 + round_noise(u, v, waves * 2, seed + 1) * 0.28 + round_noise(u, v, waves * 4, seed + 2) * 0.17
}

/// The country's height (metres), and how near the river's middle a spot is (metres).
fn lie(u: f32, v: f32) -> (f32, f32) {
    let bend = 0.5 + 0.16 * (v * TAU).sin() + 0.05 * (v * TAU * 3.0 + 1.0).sin();
    let river = (u - bend).abs() * TILE;
    let hills = ((bumps(u, v, 5, 1) - 0.36).max(0.0) * 1.7).powi(2) * 260.0;
    (hills * (river / 420.0).clamp(0.05, 1.0) + bumps(u, v, 12, 9) * 14.0, river)
}

/// A tile's picture: fields hedged into patches, woods, bare heights, a river and the lanes between villages.
fn painted(look: &[[f32; 3]; 5], wide: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(wide * wide * 4);
    for j in 0..wide {
        for i in 0..wide {
            let (u, v) = (i as f32 / wide as f32, j as f32 / wide as f32);
            let (h, river) = lie(u, v);
            let (wu, wv) = (u + (bumps(u, v, 8, 21) - 0.5) * 0.03, v + (bumps(u, v, 8, 25) - 0.5) * 0.03);
            let fields = 26.0;
            let (fx, fy) = ((wu * fields).rem_euclid(1.0), (wv * fields).rem_euclid(1.0));
            let cell = ((wu * fields).floor().rem_euclid(fields) as i64, (wv * fields).floor().rem_euclid(fields) as i64);
            let kind = crate::hash(cell.0, cell.1, 9471);
            let farmed = bumps(u, v, 4, 31) > 0.50 && h < 60.0;
            let mut c = look[0];
            if farmed {
                c = if kind < 0.34 { look[1] } else if kind < 0.62 { look[2] } else { look[0] };
                let stripe = if ((if kind < 0.3 { fx } else { fy }) * 14.0).fract() < 0.5 { 0.94 } else { 1.04 };
                c = c.map(|k| k * stripe);
                if fx.min(fy) < 0.045 {
                    c = look[3];
                }
            }
            if bumps(u, v, 9, 41) > 0.56 + if farmed { 0.12 } else { 0.0 } {
                let blob = round_noise(u, v, 210, 51);
                c = look[3].map(|k| k * (0.75 + 0.6 * blob));
            }
            if h > 74.0 {
                c = look[4].map(|k| k * (0.85 + 0.3 * round_noise(u, v, 90, 61)));
            }
            if river < 26.0 + 10.0 * round_noise(u, v, 30, 71) {
                c = [0.06, 0.26, 0.38];
            } else if river < 46.0 {
                c = [0.62, 0.56, 0.40];
            }
            let shade = 0.90 + 0.2 * bumps(u, v, 32, 81);
            // (linear, to how pictures are kept)
            out.extend(c.map(|k| ((k * shade).clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8));
            out.push(255);
        }
    }
    out
}

/// One tile of country, its middle at the origin. `shore`: its far edge (+y) goes down into the sea.
fn country(shore: bool) -> MeshData {
    const N: u32 = 104;
    let mut m = MeshData::default();
    let high = |u: f32, v: f32| {
        let h = lie(u, v).0 + 4.0;
        if !shore {
            return h;
        }
        let edge = 0.62 + 0.20 * (bumps(u, 0.3, 5, 91) - 0.5) + 0.06 * (u * TAU * 2.0).sin();
        h * (1.0 - ((v - edge + 0.10) / 0.10).clamp(0.0, 1.0)) - 60.0 * ((v - edge) / 0.05).clamp(0.0, 1.0)
    };
    let e = 1.0 / N as f32;
    for j in 0..=N {
        for i in 0..=N {
            let (u, v) = (i as f32 * e, j as f32 * e);
            let n = Vec3::new(high(u - e, v) - high(u + e, v), high(u, v - e) - high(u, v + e), 2.0 * e * TILE).normalize();
            m.vertices.push(Vertex { pos: [(u - 0.5) * TILE, (v - 0.5) * TILE, high(u, v)], normal: n.into(), uv: [u, v] });
        }
    }
    for j in 0..N {
        for i in 0..N {
            let q = j * (N + 1) + i;
            m.indices.extend([q, q + 1, q + N + 1, q + 1, q + N + 2, q + N + 1]);
        }
    }
    m
}

/// Crowns of trees and the roofs of three villages, for a tile of country.
fn dressing() -> (MeshData, MeshData) {
    let (mut trees, mut roofs) = (MeshData::default(), MeshData::default());
    let mut cone = |m: &mut MeshData, at: Vec3, r: f32, tall: f32, sides: u32, turn: f32| {
        let first = m.vertices.len() as u32;
        for k in 0..sides {
            let a = turn + k as f32 / sides as f32 * TAU;
            let n = Vec3::new(a.cos(), a.sin(), r / tall).normalize();
            m.vertices.push(Vertex { pos: (at + Vec3::new(a.cos() * r, a.sin() * r, 0.0)).into(), normal: n.into(), uv: [0.5, 0.5] });
            m.vertices.push(Vertex { pos: (at + Vec3::new(a.cos() * r * 0.55, a.sin() * r * 0.55, tall * 0.72)).into(), normal: n.into(), uv: [0.5, 0.5] });
        }
        m.vertices.push(Vertex { pos: (at + Vec3::Z * tall).into(), normal: [0.0, 0.0, 1.0], uv: [0.5, 0.5] });
        let top = first + sides * 2;
        for k in 0..sides {
            let (a, b) = (first + k * 2, first + (k + 1) % sides * 2);
            m.indices.extend([a, b, a + 1, b, b + 1, a + 1, a + 1, b + 1, top]);
        }
    };
    let mut k = 0;
    while k < 5200 {
        let (u, v) = (dice(k, 1), dice(k, 2));
        let (h, river) = lie(u, v);
        if bumps(u, v, 9, 41) > 0.56 && h < 74.0 && river > 60.0 {
            let r = 9.0 + 9.0 * dice(k, 3);
            cone(&mut trees, Vec3::new((u - 0.5) * TILE, (v - 0.5) * TILE, h + 2.0), r, r * (1.0 + 0.5 * dice(k, 4)), 6, dice(k, 5) * TAU);
        }
        k += 1;
    }
    for t in 0..4usize {
        let v = 0.10 + 0.24 * t as f32 + 0.06 * dice(t, 11);
        let bend = 0.5 + 0.16 * (v * TAU).sin() + 0.05 * (v * TAU * 3.0 + 1.0).sin();
        let u = bend + if t % 2 == 0 { 0.045 } else { -0.045 };
        for i in 0..46usize {
            let (a, d) = (i as f32 * 2.399, 150.0 * (i as f32 / 46.0).sqrt() + 8.0);
            let (x, y) = ((u - 0.5) * TILE + a.cos() * d, (v - 0.5) * TILE + a.sin() * d);
            let (h, river) = lie(x / TILE + 0.5, y / TILE + 0.5);
            if river > 40.0 {
                let r = if i == 0 { 14.0 } else { 6.0 + 4.0 * dice(t * 60 + i, 12) };
                cone(&mut roofs, Vec3::new(x, y, h + 7.0), r, if i == 0 { 46.0 } else { r * 1.1 }, 4, dice(t * 60 + i, 13) * TAU);
            }
        }
    }
    (trees, roofs)
}

/// A heaped cloud, flat beneath: round heads run together (about 300 metres across).
fn cloud(k: usize) -> MeshData {
    let mut m = MeshData::default();
    let (n, rows) = (14u32, 8u32);
    for b in 0..15usize {
        let q = |i: i64| dice(k * 31 + b, 80 + i);
        let (a, d) = (b as f32 * 2.399, (b as f32 / 15.0).sqrt());
        let r = 62.0 * (1.15 - 0.62 * d) * (0.8 + 0.4 * q(1));
        let c = Vec3::new(a.cos() * d * 135.0, a.sin() * d * 80.0, r * 0.35 + 34.0 * (1.0 - d) * q(2));
        let first = m.vertices.len() as u32;
        for j in 0..=rows {
            for i in 0..=n {
                let (u, v) = (i as f32 / n as f32 * TAU, j as f32 / rows as f32 * std::f32::consts::PI);
                let way = Vec3::new(v.sin() * u.cos(), v.sin() * u.sin(), v.cos());
                let mut p = c + way * r;
                // (flat beneath, a little rounded)
                if p.z < 0.0 {
                    p.z *= 0.16;
                }
                m.vertices.push(Vertex { pos: p.into(), normal: way.into(), uv: [0.5, 0.5] });
            }
        }
        for j in 0..rows {
            for i in 0..n {
                let q = first + j * (n + 1) + i;
                m.indices.extend([q, q + n + 1, q + 1, q + 1, q + n + 1, q + n + 2]);
            }
        }
    }
    m
}

/// The craft's surroundings, drawn while she's aboard.
pub struct Outside {
    craft: Craft,
    gone: f64,
    clock: f32,
    /// Country (each land's picture), its shore, what stands on it.
    tiles: Option<(MeshId, MeshId, MeshId, MeshId, Vec<Material>)>,
    /// How far on (tiles), and the land under each from the first that's drawn.
    under: std::collections::VecDeque<Option<usize>>,
    first: i64,
    water: Water,
    /// How the swell has her: rolled, pitched (slopes) and lifted (metres).
    rides: Vec3,
    clouds: Vec<MeshId>,
}

impl Outside {
    /// `hull`: the ship's outline at the water (its own metres), where no water is.
    pub fn new(r: &mut Renderer, craft: Craft, place: Mat4, hull: &[Vec3]) -> Outside {
        let sea = Water { center: place.w_axis.truncate(), size: [400_000.0, 400_000.0], color: [0.01, 0.07, 0.14], absorb: [0.45, 0.08, 0.05], reflections: 0.9, ocean: Some(Default::default()), foam: 0.9, flow: [0.0, -SHIP_PACE], planar: false, ..Water::default() };
        let mut tiles = None;
        let mut water = sea;
        match craft {
            Craft::Ship => {
                const N: usize = 768;
                let wide = 150.0f32;
                let line: Vec<glam::Vec2> = hull.iter().map(|p| place.transform_point3(*p).truncate()).collect();
                let (lo, hi) = line.iter().fold((glam::Vec2::MAX, glam::Vec2::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
                let mid = if line.is_empty() { place.w_axis.truncate().truncate() } else { (lo + hi) * 0.5 };
                let inside = |p: glam::Vec2| {
                    let mut odd = false;
                    for (k, a) in line.iter().enumerate() {
                        let b = line[(k + 1) % line.len()];
                        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
                            odd = !odd;
                        }
                    }
                    odd
                };
                let half = (hi - lo) * 0.5;
                let mut map = Vec::with_capacity(N * N * 4);
                for j in 0..N {
                    for i in 0..N {
                        let p = mid + glam::Vec2::new((i as f32 + 0.5) / N as f32 - 0.5, (j as f32 + 0.5) / N as f32 - 0.5) * wide;
                        let q = p - mid;
                        // white along her sides from the bow back, and a widening wake astern
                        let side = (q.x.abs() - half.x * (1.0 - (q.y / half.y.max(1.0)).powi(4) * 0.9).clamp(0.1, 1.0)).max(0.0);
                        let back = half.y - q.y;
                        let trail = if back < 0.0 { 0.0 } else { (1.0 - side / (1.2 + back * 0.10)).max(0.0) * (0.95 - back / 190.0).max(0.0) };
                        let torn = crate::hash((p.x * 3.0) as i64, (p.y * 1.2) as i64, 9501) * 0.5 + 0.5;
                        let astern = if q.y < -half.y { (1.0 - q.x.abs() / (half.x + (-half.y - q.y) * 0.16)).max(0.0) * 0.55 } else { 0.0 };
                        map.extend([((trail * torn).max(astern * torn) * 255.0) as u8, 0, 0, if inside(p) { 0 } else { 255 }]);
                    }
                }
                water.foam_map = r.add_data_texture(&map, N as u32, N as u32, hearth_render::DataKind::Linear).ok();
                (water.map_center, water.map_size) = (mid.into(), [wide, wide]);
            }
            Craft::Airship => {
                water.center.z -= HIGH + 6.0;
                water.flow = [0.0, -OVER];
                water.ocean = None;
                (water.ripples, water.ripple_size) = (1.2, 26.0);
                let (trees, roofs) = dressing();
                let made = (|| Some((r.add_mesh(&country(false)).ok()?, r.add_mesh(&country(true)).ok()?, r.add_mesh(&trees).ok()?, r.add_mesh(&roofs).ok()?)))();
                if let Some((a, b, c, d)) = made {
                    let looks = LOOKS.iter().map(|l| {
                        let skin = r.add_texture(&painted(l, 1024), 1024, 1024).ok();
                        Material { color: [1.0; 4], texture: skin, kind: MaterialKind::Toon, roughness: 0.95, no_shadow: true, ..Default::default() }
                    }).collect();
                    tiles = Some((a, b, c, d, looks));
                }
            }
        }
        let clouds = if craft == Craft::Airship { (0..4).filter_map(|k| r.add_mesh(&cloud(k)).ok()).collect() } else { Vec::new() };
        Outside { clouds, craft, gone: 0.0, clock: 0.0, tiles, under: Default::default(), first: 0, water, rides: Vec3::ZERO }
    }

    pub fn draw(&mut self, dt: f32, clock: f32, place: Mat4, passage: &Passage, ocean: &hearth_render::Ocean, scene: &mut Scene, still: &mut Vec<Object>, motes: &mut Vec<Particle>) {
        self.clock += dt;
        scene.water.clear();
        let at = place.w_axis.truncate();
        if let Craft::Ship = self.craft {
            // She rides the swell: the sea under her length and beam lifts her, tips her bow and rolls her. (She's kept level, and
            // it's the sea and its horizon that move the other way.)
            let mid = glam::Vec2::from(self.water.map_center) - glam::Vec2::from(self.water.flow) * clock;
            let sea = hearth_render::Ocean { shore: None, open: 1.0, round: 0.0, ..*ocean };
            let top = |x: f32, y: f32| sea.at(mid.x + x, mid.y + y, clock, 1.0).0;
            let (bow, stern, port, right, here) = (top(0.0, 17.0), top(0.0, -17.0), top(-5.0, 0.0), top(5.0, 0.0), top(0.0, 0.0));
            let want = Vec3::new(((right - port) / 10.0 * 0.45).clamp(-0.11, 0.11), ((bow - stern) / 34.0 * 0.6).clamp(-0.09, 0.09), (bow + stern + port + right + here) / 5.0 * 0.75);
            self.rides += (want - self.rides) * (1.0 - (-dt * 1.6).exp());
            let mut water = self.water;
            water.ocean = Some(sea);
            water.center = Vec3::new(self.water.map_center[0], self.water.map_center[1], self.water.center.z - self.rides.z);
            water.tilt = [-self.rides.x, -self.rides.y];
            scene.water.push(water);
            // the bow throws up spray
            for k in 0..90usize {
                let q = |n: i64| dice(k, 20 + n);
                let life = (self.clock * (0.5 + 0.3 * q(1)) + q(2)).fract();
                let side = if k % 2 == 0 { 1.0 } else { -1.0 };
                let (map, out) = (Vec3::new(self.water.map_center[0], self.water.map_center[1], at.z), life * (1.5 + 3.5 * q(3)));
                let bow = 28.0 - life * 9.0 - q(4) * 3.0;
                let p = map + Vec3::new(side * (0.6 + (28.0 - bow) * 0.32 + out), bow, 0.3 + (life * (1.0 - life)) * 7.0 * q(5));
                motes.push(Particle { position: p, size: 0.10 + 0.22 * q(6), color: [0.95, 0.98, 1.0, 0.65 * (1.0 - life)], rotation: 0.0 });
            }
            // (the weather's own haze, over all the sea)
            let haze = scene.fog.unwrap_or(Fog { color: scene.sky.as_ref().map_or([0.7, 0.8, 0.9], |s| s.horizon), density: 0.0, height_falloff: 0.0, base_height: 0.0, max: 0.9, sun_glow: 0.2 });
            scene.fog = Some(Fog { density: haze.density.max(0.00016), height_falloff: 0.0, base_height: 0.0, ..haze });
            return;
        }
        self.gone += (OVER * dt) as f64;
        let on = (self.gone / TILE as f64).floor() as i64;
        const BEHIND: i64 = 2;
        const AHEAD: i64 = 4;
        // what comes up over the edge of the world ahead is what the passage has got to by now
        let miles = passage.done();
        if self.under.is_empty() {
            self.first = on - BEHIND;
        }
        while self.first < on - BEHIND {
            self.first += 1;
            self.under.pop_front();
        }
        while (self.under.len() as i64) < BEHIND + AHEAD + 1 {
            self.under.push_back(passage.over(miles));
        }
        let mut sea = false;
        if let Some((land, shore, trees, roofs, looks)) = &self.tiles {
            for (k, under) in self.under.iter().enumerate() {
                let Some(look) = under else { sea = true; continue };
                let (before, after) = (if k > 0 { self.under[k - 1] } else { *under }, self.under.get(k + 1).copied().unwrap_or(*under));
                let y = (self.first + k as i64) as f64 * TILE as f64 - self.gone;
                let mesh = if after.is_none() || before.is_none() { shore } else { land };
                let turned = after.is_some() && before.is_none();
                for x in -2..=2i32 {
                    let mut t = Mat4::from_translation(at + Vec3::new(x as f32 * TILE, y as f32, -HIGH));
                    if turned {
                        t *= Mat4::from_rotation_z(std::f32::consts::PI);
                    }
                    let m = looks[*look % looks.len()];
                    still.push(Object { mesh: *mesh, transform: t, material: m });
                    if mesh == land {
                        let toon = |c: [f32; 3]| Material { color: [c[0], c[1], c[2], 1.0], kind: MaterialKind::Toon, roughness: 0.95, no_shadow: true, ..Default::default() };
                        let l = &LOOKS[*look % LOOKS.len()];
                        still.push(Object { mesh: *trees, transform: t, material: toon(l[3].map(|k| k * 1.25)) });
                        still.push(Object { mesh: *roofs, transform: t, material: toon([[0.56, 0.18, 0.12], [0.30, 0.08, 0.10], [0.80, 0.70, 0.52], [0.16, 0.42, 0.38], [0.66, 0.50, 0.24], [0.26, 0.28, 0.36], [0.24, 0.40, 0.56]][*look % 7]) });
                    }
                }
            }
        }
        if sea || self.under.iter().any(|u| u.is_none()) {
            scene.water.push(self.water);
        }
        // clouds, below and beside and now and then right over the deck
        for k in 0..64usize {
            let q = |n: i64| dice(k, 40 + n);
            let long = 9000.0f64;
            let y = (q(1) as f64 * long - self.gone * (0.9 + 0.2 * q(6) as f64)).rem_euclid(long) as f32 - 3000.0;
            let x = (q(2) - 0.5) * 7000.0;
            let z = if k % 7 == 0 { 120.0 + 260.0 * q(3) } else { -130.0 - 300.0 * q(3) };
            // (never through the deck itself)
            if x.abs() < 260.0 && z > -200.0 {
                continue;
            }
            // (they swell up out of the haze and sink back into it)
            let ends = ((y + 3000.0) / 900.0).min((6000.0 - y) / 1200.0).clamp(0.0, 1.0);
            if let Some(m) = self.clouds.get(k % 4) {
                let size = (0.7 + 1.1 * q(4)) * ends * (2.0 - ends);
                if size > 0.02 {
                    still.push(Object { mesh: *m, transform: Mat4::from_translation(at + Vec3::new(x, y, z)) * Mat4::from_rotation_z(q(5) * TAU) * Mat4::from_scale(Vec3::splat(size)), material: Material { color: [0.96, 0.97, 1.0, 1.0], emissive: [0.10, 0.11, 0.14], kind: MaterialKind::Toon, roughness: 1.0, no_shadow: true, ..Default::default() } });
                }
            }
        }
        scene.fog = Some(Fog { color: scene.sky.as_ref().map_or([0.7, 0.8, 0.9], |s| s.horizon), density: 0.000045, height_falloff: 0.0, base_height: 0.0, max: 1.0, sun_glow: 0.15 });
    }
}
