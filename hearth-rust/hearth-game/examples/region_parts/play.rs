//! Walking the region yourself: the hero, the camera behind her, solid walls and ground, and grass and trees that
//! follow her as she goes.

use crate::herd::Herd;
use crate::people::People;
use crate::{append, tuft_mesh, Built, Grower, Land, FT};
use glam::{Mat4, Quat, Vec2, Vec3};
use hearth_game::cameras::{Cameras, Orbit};
use hearth_game::creator::Hero;
use hearth_game::{Game, Input, MoreObjects, MoreSkinned, RendererJobs, View, Walker, WholeScene};
use hearth_physics::{layers, Body, Shape, ShapeKind};
use hearth_render::{Material, MeshData, MeshId, Object, Particle, ParticleBatch, Renderer, Scene, Vertex};
use hearth_world::{Entity, Time, Transform, World};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{channel, Receiver, Sender};

/// Half her height and her width, for bumping into things (metres).
const TALL: f32 = 0.82;
const WIDE: f32 = 0.24;
/// The grass's squares: how big (metres), and how many are grown out from her.
const PLOT: f32 = 20.0;
const PLOTS: i32 = 5;

pub type NearTrees = Box<dyn Fn(Vec3, &mut Vec<Object>) -> usize>;

/// What's solid, in squares: everything built in the region, up to a little over her head from whatever she could stand on
/// (nothing higher can be touched).
pub type Solids = HashMap<(i32, i32), (Vec<Vec3>, Vec<[u32; 3]>)>;
const SOLID: f32 = 48.0;
/// The trees' trunks by the same squares: where each stands and how thick.
pub type Trunks = HashMap<(i32, i32), Vec<(Vec3, f32)>>;

pub fn square(p: Vec3) -> (i32, i32) {
    ((p.x / SOLID).floor() as i32, (p.y / SOLID).floor() as i32)
}

pub fn solids(built: &Built, ground: &(dyn Fn(f64, f64) -> f32 + Sync), stand: &(dyn Fn(f64, f64) -> f32 + Sync)) -> Solids {
    let one = |m: &MeshData| {
        let mut out: Solids = HashMap::new();
        let mut seen: HashMap<(i32, i32, u32), u32> = HashMap::new();
        for k in m.indices.chunks_exact(3) {
            let p = [k[0], k[1], k[2]].map(|i| Vec3::from(m.vertices[i as usize].pos));
            let mid = (p[0] + p[1] + p[2]) / 3.0;
            // (from the ground, or from a bridge's deck high over the river's bed)
            let low = p[0].z.min(p[1].z).min(p[2].z);
            let high = p[0].z.max(p[1].z).max(p[2].z);
            let near = |g: f32| low <= g + 3.2 && high >= g - 1.0;
            if !near(ground(mid.x as f64, mid.y as f64)) && !near(stand(mid.x as f64, mid.y as f64)) {
                continue;
            }
            let s = ((mid.x / SOLID).floor() as i32, (mid.y / SOLID).floor() as i32);
            let (verts, tris) = out.entry(s).or_default();
            tris.push([0, 1, 2].map(|i| *seen.entry((s.0, s.1, k[i])).or_insert_with(|| {
                verts.push(p[i]);
                verts.len() as u32 - 1
            })));
        }
        out
    };
    let meshes: Vec<&MeshData> = built.parts.values().chain(built.tinted.iter().map(|(_, _, m)| m)).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).min(12);
    let made: Vec<Solids> = std::thread::scope(|sc| {
        let jobs: Vec<_> = (0..threads).map(|_| sc.spawn(|| { let mut mine = Vec::new(); while let Some(m) = meshes.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) { mine.push(one(m)) } mine })).collect();
        jobs.into_iter().flat_map(|j| j.join().expect("finding what's solid")).collect()
    });
    let mut all: Solids = HashMap::new();
    for one in made {
        for (s, (v, t)) in one {
            let (verts, tris) = all.entry(s).or_default();
            let n = verts.len() as u32;
            verts.extend(v);
            tris.extend(t.into_iter().map(|t| t.map(|i| i + n)));
        }
    }
    eprintln!("solid: {} triangles in {} squares", all.values().map(|s| s.1.len()).sum::<usize>(), all.len());
    all
}

/// The solid world round her: the ground and what's built, there where she is and gone behind her.
struct Footing {
    solids: Solids,
    trunks: Trunks,
    built: HashMap<(i32, i32), Entity>,
    ground: Option<(Vec3, Entity)>,
}

impl Footing {
    /// `all`: everything at once (at the start); else a square a frame.
    fn follow(&mut self, w: &mut World, at: Vec3, g: &Grower, all: bool) {
        const REACH: f32 = 330.0;
        if self.ground.is_none_or(|(c, _)| (c - at).truncate().abs().max_element() > REACH * 0.45) {
            let step = g.step as f32;
            let half = (REACH / step).ceil() as i64;
            let mid = |v: f32| ((v + g.half as f32) / step).round() as i64;
            let (ci, cj) = (mid(at.x).clamp(half, g.n as i64 - half), mid(at.y).clamp(half, g.n as i64 - half));
            let side = 2 * half + 1;
            let mut heights = Vec::with_capacity((side * side) as usize);
            for j in cj - half..=cj + half {
                for i in ci - half..=ci + half {
                    heights.push(g.heights[j as usize * (g.n + 1) + i as usize]);
                }
            }
            let c = Vec3::new(ci as f32 * step - g.half as f32, cj as f32 * step - g.half as f32, 0.0);
            let e = w.spawn_named("the ground", Transform { translation: c, ..Transform::default() });
            w.insert(e, Body::Fixed);
            w.insert(e, Shape::new(ShapeKind::Heights { columns: side as u32, rows: side as u32, heights, size: glam::Vec2::splat((side - 1) as f32 * step) }));
            // (the old piece goes once the new one's in)
            if let Some((_, old)) = self.ground.replace((at, e)) {
                w.despawn(old);
            }
        }
        let (cx, cy) = ((at.x / SOLID).floor() as i32, (at.y / SOLID).floor() as i32);
        let far = |s: &(i32, i32)| (s.0 - cx).abs().max((s.1 - cy).abs());
        let gone: Vec<_> = self.built.keys().copied().filter(|s| far(s) > 4).collect();
        for s in gone {
            if let Some(e) = self.built.remove(&s) {
                w.despawn(e);
            }
        }
        let mut near: Vec<(i32, i32)> = (-3..=3).flat_map(|j| (-3..=3).map(move |i| (cx + i, cy + j))).filter(|s| (self.solids.contains_key(s) || self.trunks.contains_key(s)) && !self.built.contains_key(s)).collect();
        near.sort_by_key(|s| (s.0 - cx).pow(2) + (s.1 - cy).pow(2));
        for s in near.into_iter().take(if all { 99 } else { 1 }) {
            let (mut vertices, mut triangles) = self.solids.get(&s).cloned().unwrap_or_default();
            for (at, r) in self.trunks.get(&s).into_iter().flatten() {
                let n = vertices.len() as u32;
                for k in 0..6u32 {
                    let a = k as f32 / 6.0 * std::f32::consts::TAU;
                    let side = Vec3::new(a.cos(), a.sin(), 0.0) * *r * 1.15;
                    vertices.extend([*at + side - Vec3::Z * 0.5, *at + side + Vec3::Z * 2.6]);
                    let (i, j) = (n + k * 2, n + (k + 1) % 6 * 2);
                    triangles.extend([[i, j, i + 1], [j, j + 1, i + 1]]);
                }
            }
            let e = w.spawn_named("built", Transform::default());
            w.insert(e, Body::Fixed);
            w.insert(e, Shape::new(ShapeKind::Mesh { vertices, triangles }));
            self.built.insert(s, e);
        }
    }
}

/// A square of the city, one surface of it, at four finenesses: far off, the parts too small to see are left out.
pub struct Block {
    lo: Vec3,
    hi: Vec3,
    meshes: [Option<MeshId>; LEVELS.len()],
    material: Material,
}

/// How far off (metres) each fineness starts, the smallest part it still draws (metres across: a pixel or two from
/// there), and the thinnest bar (for window frames and beams, which are long but thin).
const LEVELS: [(f32, f32, f32); 5] = [(0.0, 0.0, 0.0), (70.0, 0.14, 0.062), (200.0, 0.42, 0.13), (600.0, 1.2, 0.36), (1800.0, 3.2, 0.9)];

/// Everything built of one surface, cut into squares and thinned out for far off.
pub fn blocks(r: &mut Renderer, mesh: &MeshData, bars: bool, material: Material, out: &mut Vec<Block>, count: &mut [usize; LEVELS.len()]) {
    const SIDE: f32 = 110.0;
    let mut squares: HashMap<(i32, i32), Vec<[u32; 3]>> = HashMap::new();
    for k in mesh.indices.chunks_exact(3) {
        let p = Vec3::from(mesh.vertices[k[0] as usize].pos);
        squares.entry(((p.x / SIDE).floor() as i32, (p.y / SIDE).floor() as i32)).or_default().push([k[0], k[1], k[2]]);
    }
    let squares: Vec<Vec<[u32; 3]>> = squares.into_values().collect();
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let made: Vec<(Vec3, Vec3, Vec<MeshData>)> = std::thread::scope(|sc| {
        let jobs: Vec<_> = (0..threads).map(|t| { let squares = &squares; sc.spawn(move || squares.iter().skip(t).step_by(threads).map(|tris| thin(mesh, bars, tris)).collect::<Vec<_>>()) }).collect();
        jobs.into_iter().flat_map(|j| j.join().expect("cutting the city up")).collect()
    });
    for (lo, hi, levels) in made {
        let mut ids = [None; LEVELS.len()];
        for (k, m) in levels.iter().enumerate() {
            count[k] += m.indices.len() / 3;
            // (nothing left out since the finer one: the same mesh)
            ids[k] = if m.indices.is_empty() { None } else if k > 0 && m.indices.len() == levels[k - 1].indices.len() { ids[k - 1] } else { r.add_mesh(m).ok() };
        }
        out.push(Block { lo, hi, meshes: ids, material });
    }
}

/// One square's triangles, whole and without its smaller parts (a part: triangles joined by their corners).
fn thin(mesh: &MeshData, bars: bool, tris: &[[u32; 3]]) -> (Vec3, Vec3, Vec<MeshData>) {
    let mut place: HashMap<[i32; 3], u32> = HashMap::new();
    let mut group: Vec<u32> = Vec::new();
    fn root(g: &mut [u32], mut i: u32) -> u32 {
        while g[i as usize] != i {
            g[i as usize] = g[g[i as usize] as usize];
            i = g[i as usize];
        }
        i
    }
    let corner = |v: u32, place: &mut HashMap<[i32; 3], u32>, group: &mut Vec<u32>| -> u32 {
        let key = mesh.vertices[v as usize].pos.map(|c| (c * 500.0).round() as i32);
        *place.entry(key).or_insert_with(|| {
            group.push(group.len() as u32);
            group.len() as u32 - 1
        })
    };
    let mut first = Vec::with_capacity(tris.len());
    for t in tris {
        let c = t.map(|v| corner(v, &mut place, &mut group));
        let a = root(&mut group, c[0]);
        for k in [c[1], c[2]] {
            let b = root(&mut group, k);
            group[b as usize] = a;
        }
        first.push(c[0]);
    }
    // each part's box, and its triangles' area and how wide they are (weighed by area)
    let mut boxes: HashMap<u32, (Vec3, Vec3, f32, f32)> = HashMap::new();
    let whose: Vec<u32> = first.iter().map(|&c| root(&mut group, c)).collect();
    let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
    for (t, g) in tris.iter().zip(&whose) {
        let b = boxes.entry(*g).or_insert((Vec3::MAX, Vec3::MIN, 0.0, 0.0));
        let q = t.map(|v| Vec3::from(mesh.vertices[v as usize].pos));
        for p in q {
            (b.0, b.1) = (b.0.min(p), b.1.max(p));
            (lo, hi) = (lo.min(p), hi.max(p));
        }
        let area = (q[1] - q[0]).cross(q[2] - q[0]).length() / 2.0;
        let longest = q[0].distance(q[1]).max(q[1].distance(q[2])).max(q[2].distance(q[0]));
        b.2 += area;
        b.3 += area * 2.0 * area / longest.max(1e-6);
    }
    let levels = LEVELS
        .iter()
        .map(|&(_, least, thinnest)| {
            let mut m = MeshData::default();
            let mut seen: HashMap<u32, u32> = HashMap::new();
            for (t, g) in tris.iter().zip(&whose) {
                let (a, b, area, wide) = boxes[g];
                if (b - a).length() < least || (bars && wide / area.max(1e-9) < thinnest) {
                    continue;
                }
                for v in t {
                    let i = *seen.entry(*v).or_insert_with(|| {
                        m.vertices.push(mesh.vertices[*v as usize]);
                        m.vertices.len() as u32 - 1
                    });
                    m.indices.push(i);
                }
            }
            m
        })
        .collect();
    (lo, hi, levels)
}

/// Where she is: out in the country, or under the ground.
enum Place {
    Country(Box<Grower>),
    Under(Box<crate::below::Below>),
}

impl Place {
    /// What feet stand on under `q`.
    fn stand(&self, q: Vec3) -> f32 {
        match self {
            // (indoors the floor's her own feet's business)
            Place::Country(g) => { let z = g.stand(q.x as f64, q.y as f64); if crate::home::indoors(q.z, z) { q.z } else { z } }
            Place::Under(b) => b.stand(q),
        }
    }

    /// The top of the water there, if there's any.
    fn water(&self, q: Vec3) -> Option<f32> {
        let (x, y) = (q.x as f64, q.y as f64);
        match self {
            Place::Country(g) if crate::home::indoors(q.z, g.stand(x, y)) => None,
            Place::Country(g) => g.land.water_level_near(x, y).map(|l| (l - Land::drop(x, y)) as f32),
            Place::Under(b) => b.water(q),
        }
    }

    /// Whether the water there is the sea's.
    fn at_sea(&self, q: Vec3) -> bool {
        let Place::Country(g) = self else { return false };
        let (x, y) = (q.x as f64, q.y as f64);
        g.land.sea(x, y).is_some_and(|(sd, c)| sd < 40.0 && g.land.water_level_near(x, y).is_some_and(|l| (l - c.level * FT).abs() < 0.05))
    }

    fn molten(&self, q: Vec3) -> bool {
        match self {
            Place::Country(g) => !crate::home::indoors(q.z, g.stand(q.x as f64, q.y as f64)) && g.land.molten(q.x as f64, q.y as f64),
            Place::Under(b) => b.molten(q),
        }
    }

    fn country(&self) -> Option<&Grower> {
        match self {
            Place::Country(g) => Some(g),
            _ => None,
        }
    }
}

/// A square of grass, by its place in the grid and how finely it's grown (0 the finest).
type Plot = (i32, i32, u8);

struct Play {
    hero: Hero,
    folk: People,
    herd: Herd,
    ride: Ride,
    footing: Footing,
    trip: crate::journey::Journey,
    walker: Entity,
    /// What the camera looks at.
    seen: Entity,
    place: Place,
    doors: Vec<Door>,
    near_trees: NearTrees,
    city: Vec<Block>,
    /// Which way she faces, how fast she goes and where she's drawn (smoothed between physics' steps).
    yaw: f32,
    speed: f32,
    at: Vec3,
    /// The picture's things without the near trees, and where the eye was when they were last picked.
    things: usize,
    picked: Option<Vec3>,
    /// The grass on the graphics card, what's being grown, and the one growing it.
    plots: HashMap<(i32, i32), (u8, Vec<Object>)>,
    asked: HashSet<Plot>,
    ask: Sender<Plot>,
    grown: Receiver<(Plot, Vec<(usize, MeshData)>)>,
    mats: Vec<Material>,
    menu: bool,
    frames: u32,
    fight: Fight,
    swim: Swim,
    /// Her crowns, and what she's just found (and how long ago).
    purse: u32,
    found: (u32, f32),
    /// What people say; who she's talking to and since when.
    talk: crate::talk::Talk,
    with: (String, f32, usize),
    /// Every lamp out of doors (only the nearest burn), and how many copied things there are besides the buildings.
    lamps: Vec<hearth_render::PointLight>,
    copied: usize,
    /// The weather, out of doors.
    air: Option<crate::weather::Air>,
    sea: crate::sea::Sea,
    /// Indoors, the rooms she's in; and a door just opened (in or out).
    inside: Option<crate::home::Inside>,
    knock: Option<usize>,
    /// At the Colossus's helm, choosing where to.
    helm: bool,
    /// Asking about a passage; and what's round her aboard.
    /// Her name.
    called: String,
    /// How much breath she has for running and dodging (0 to 1), how long since she used any, and whether she's spent.
    vigor: (f32, f32, bool),
    /// What she's learned, whether it's to be kept yet, and since when; the level she just reached, and how long ago.
    life: (crate::hud::Life, bool, f32),
    rose: (u32, f32),
    /// The country from above; pictures of her face and what she holds, just taken; whether they have been.
    chart: crate::hud::Chart,
    photos: [Option<egui::ColorImage>; 2],
    posed: bool,
    /// Her moves' waits, what's come over her; what her weapon does best; and a torch's handle and head.
    kit: crate::arms::Kit,
    /// The bag's screen, and what she's holding and wearing out of it.
    pack: Pack,
    edge: crate::arms::Edge,
    torch: Option<[(MeshId, Material); 2]>,
    /// Whom she's talking to, and everything that's asked of anybody.
    talks: Option<Talks>,
    shouts: Shouts,
    quests: Vec<crate::quests::Quest>,
    booking: Option<crate::voyage::Craft>,
    outside: Option<crate::voyage::Outside>,
    /// Filmed by `takes`: which way she goes when she goes, whatever way the camera looks.
    heads: Option<f32>,
}

/// The bag: its screen (which filter, which thing, how far down), its pictures, and what's in her hands and on her back.
struct Pack {
    open: bool,
    filter: usize,
    on: usize,
    first: usize,
    compare: bool,
    /// About to drop this for good (asked once).
    sure: Option<usize>,
    says: (String, f32),
    did: crate::bag::Did,
    /// Designs that want a picture, those that have one, and pictures just taken.
    want: Vec<String>,
    had: HashSet<String>,
    fresh: Vec<(String, egui::ColorImage)>,
    camera: Option<Entity>,
    /// What's in each hand: its design and, once it's on the card, itself.
    hands: [(String, Option<hearth_game::gear::Held>); 2],
    /// The clothes she's drawn in, and those being cut (on a thread).
    wears: String,
    cutting: Option<(String, Receiver<Result<(hearth_assets::ModelFile, hearth_game::moves::Moves), String>>)>,
    /// What she had before, kept on the card till no frame still being drawn wants it (frames left).
    old: Vec<(u8, Result<hearth_game::gear::Held, Hero>)>,
    character: Option<hearth_game::creator::Character>,
    skins: Vec<String>,
    /// Swings that have hit (for the sixth), and things just picked up: which, and how long ago.
    hits: u32,
    got: Vec<(String, u8, f32)>,
}

impl Pack {
    fn new() -> Pack {
        let read = |k: &str| std::env::var(k).ok().and_then(|f| std::fs::read_to_string(f).ok());
        let character = read("HERO").and_then(|s| serde_json::from_str(&s).ok());
        let skins = read("PEOPLE").and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok()).and_then(|v| Some(v["kinds"].as_array()?.iter().find(|k| k["man"] == false)?["skins"].as_array()?.iter().filter_map(|s| s.as_str().map(str::to_string)).collect())).unwrap_or_default();
        Pack { open: false, filter: 0, on: 0, first: 0, compare: false, sure: None, says: (String::new(), 9.0), did: Default::default(), want: Vec::new(), had: HashSet::new(), fresh: Vec::new(), camera: None, hands: [("?".into(), None), (String::new(), None)], wears: ";own".into(), cutting: None, old: Vec::new(), character, skins, hits: 0, got: Vec::new() }
    }

    fn tell(&mut self, s: impl Into<String>) { self.says = (s.into(), 0.0) }
}

/// What her clothes are cut under: the names, and whether they go over her own coat. (She's never without: a shirt, trousers and shoes
/// where nothing's worn.)
fn cut_names(bag: &[crate::things::Thing]) -> (Vec<String>, bool) {
    use crate::things::{Spot, OWN};
    use hearth_game::gear::{cut_as, is_gown};
    let on = |s: Spot| bag.iter().find(|t| t.on && t.spot() == Some(s)).map(|t| t.design.clone());
    let mut names: Vec<String> = [Spot::Head, Spot::Hands, Spot::Back].into_iter().filter_map(on).flat_map(|d| cut_as(&d)).collect();
    let body = on(Spot::Body);
    if body.as_deref() == Some(OWN) { return (names, true) }
    let body = body.unwrap_or("linenshirt".into());
    let feet = on(Spot::Feet).unwrap_or("ankleboots".into());
    if !is_gown(&body) {
        let legs = on(Spot::Legs).unwrap_or("trousers".into());
        let numbered = |d: &str| d.ends_with(|c: char| c.is_ascii_digit());
        let high = hearth_charmaker::garments::item(&feet).is_some_and(|i| i.covers.contains(&"shin"));
        let skirt = legs.starts_with("skirts");
        for b in cut_as(&body) { names.push(if skirt && numbered(&b) && ["tunics", "shirt", "jackets", "wraps"].iter().any(|k| b.starts_with(k)) { b + "t" } else { b }) }
        names.push(if high && legs.starts_with("pants") { legs + "t" } else { legs });
    } else { names.push(body) }
    names.push(feet);
    (names, false)
}

/// What the monsters shout in a fight: how long till another may, how many have been, how many have fallen in it, since when nobody's been
/// fighting, and the one in the air (whose or where, the words, how long ago).
#[derive(Default)]
struct Shouts {
    wait: f32,
    n: usize,
    fallen: u32,
    calm: f32,
    now: Option<(Result<usize, Vec3>, String, f32)>,
}

/// A talk under way: with whom, what they've just said and how long ago, how many small things they've said, what she can say back,
/// which one's picked, and the camera on them.
struct Talks {
    who: hearth_game::folk::Someone,
    says: String,
    ago: f32,
    turn: usize,
    answers: Vec<(&'static str, String, Say)>,
    on: usize,
    /// A click on one, from the screen.
    clicked: bool,
    camera: Entity,
    sound: Option<(crate::talk::Take, Vec3)>,
    leaves: Option<f32>,
}

#[derive(Clone, Debug, PartialEq)]
enum Say { Work, Deep, Bye, Take(String), Not, Done(String) }

/// The camera back behind her, the pointer put away.
fn end_talk(w: &mut World, _: Entity) {
    let back = w.query::<Orbit>().next().map(|(e, _)| e);
    if let (Some(e), Some(c)) = (back, w.resource_mut::<Cameras>()) { c.blend_to(e, 0.45) }
    steady(w, false);
}

impl Play {
    fn busy(&self) -> bool { self.menu || self.talks.is_some() || self.pack.open }

    fn holds(&self) -> Option<&crate::things::Thing> { self.life.0.bag.iter().find(|t| t.on && t.spot() == Some(crate::things::Spot::Main)) }
    fn gift(&self) -> Option<crate::things::Gift> { self.holds().and_then(|t| t.gift()) }
    fn has_on(&self, id: &str) -> bool { self.life.0.bag.iter().any(|t| t.on && t.design == id) }
    fn sum(&self) -> crate::things::Sum { crate::things::sum(&self.life.0.bag, self.life.0.potions, self.life.0.torches) }

    /// Something for her bag.
    fn gain(&mut self, t: crate::things::Thing) {
        self.pack.got.push((t.name(), t.grade, 0.0));
        let same = self.life.0.bag.iter_mut().find(|o| o.is_food() && o.design == t.design);
        match same { Some(o) => o.n += t.n, None => self.life.0.bag.push(t) }
        self.life.1 = true;
    }

    fn cells(&self) -> Vec<crate::bag::Cell> { crate::bag::cells(&self.life.0.bag, self.life.0.potions, self.life.0.torches, self.pack.filter) }

    /// Puts on (or takes off) the `k`th thing in the bag. Why not, when it can't be.
    fn put_on(bag: &mut [crate::things::Thing], k: usize) -> Result<(), &'static str> {
        use crate::things::{Spot, OWN};
        let t = bag[k].clone();
        let Some(spot) = t.spot() else { return Err("That isn't something to wear") };
        if t.on { bag[k].on = false; return Ok(()) }
        let worn = |f: &dyn Fn(&crate::things::Thing) -> bool| bag.iter().any(|t| t.on && f(t));
        if matches!(spot, Spot::Legs | Spot::Feet) && worn(&|t| t.design == OWN) { return Err("Her coat's all one outfit: put something else on first") }
        if spot == Spot::Legs && worn(&|t| t.spot() == Some(Spot::Body) && hearth_game::gear::is_gown(&t.design)) { return Err("Not under a gown") }
        if spot == Spot::Off && worn(&|t| t.two_handed()) { return Err("That weapon takes both hands") }
        for o in bag.iter_mut() {
            let gone = o.spot() == Some(spot) || t.two_handed() && o.spot() == Some(Spot::Off) || t.design == OWN && matches!(o.spot(), Some(Spot::Legs | Spot::Feet)) || spot == Spot::Body && hearth_game::gear::is_gown(&t.design) && o.spot() == Some(Spot::Legs);
            if gone { o.on = false }
        }
        bag[k].on = true;
        Ok(())
    }

    /// Learns by doing; a level reached is shown.
    fn learn(&mut self, much: u32) {
        let was = self.life.0.level();
        self.life.0.learned += much;
        self.life.1 = true;
        if self.life.0.level() > was { self.rose = (self.life.0.level(), 0.0) }
    }

    fn quest(&self, id: &str) -> Option<&crate::quests::Quest> { self.quests.iter().find(|q| q.id == id) }

    /// Whether she's done all that was asked, and only the telling's left.
    fn finished(&self, q: &crate::quests::Quest) -> bool { self.life.0.quests.get(&q.id).is_some_and(|t| !t.done && t.count >= q.many) }

    /// Where a quest sends her: where the monsters are, or back to who asked.
    fn quest_at(&self, q: &crate::quests::Quest) -> Option<Vec3> {
        if self.finished(q) { return self.folk.whereabouts(&q.giver) }
        let g = self.place.country()?;
        self.folk.whereabouts(&q.giver)?;
        let at = g.land.f.lairs.iter().find(|l| !q.lair.is_empty() && l.name == q.lair).map_or(q.at, |l| l.at);
        Some(Vec3::new((at[0] * crate::FT) as f32, (at[1] * crate::FT) as f32, 0.0))
    }

    /// One's fallen: whatever quest it counts for.
    fn fell(&mut self, name: &str) {
        for q in &self.quests {
            if let Some(t) = self.life.0.quests.get_mut(&q.id).filter(|t| !t.done && t.count < q.many && q.counts(name)) {
                t.count += 1;
                self.life.1 = true;
            }
        }
    }

    /// What can be said to `who` first.
    fn answers(&self, who: &str) -> Vec<(&'static str, String, Say)> {
        let mut out: Vec<(&'static str, String, Say)> = self.quests.iter().filter(|q| q.giver == who && self.finished(q)).map(|q| ("check", "It's done".to_string(), Say::Done(q.id.clone()))).collect();
        out.push(("paper", "Any work for me?".into(), Say::Work));
        out.push(("book", "What do you know about the Neverdeep?".into(), Say::Deep));
        out.push(("leaf", "Goodbye".into(), Say::Bye));
        out
    }

    /// She says `it`; what comes of it.
    fn say(&mut self, it: Say) {
        let Some(mut t) = self.talks.take() else { return };
        let name = t.who.name.clone();
        let say = crate::quests::sayings();
        let mut tells = |t: &mut Talks, says: String, sound: Option<crate::talk::Take>| (t.says, t.ago, t.sound) = (says, 0.0, sound.map(|s| (s, Vec3::ZERO)));
        match it {
            Say::Work => {
                let mine: Vec<&crate::quests::Quest> = self.quests.iter().filter(|q| q.giver == name && !self.life.0.quests.get(&q.id).is_some_and(|t| t.done)).collect();
                if let Some(q) = mine.iter().find(|q| !self.life.0.quests.contains_key(&q.id)) {
                    tells(&mut t, q.asks.clone(), None);
                    t.answers = vec![("check", format!("I'll do it ({})", q.reward()), Say::Take(q.id.clone())), ("leaf", "Not now".into(), Say::Not)];
                    t.on = 0;
                } else if let Some(q) = mine.first() {
                    let says = if self.finished(q) { say.done.clone() } else { q.still.clone() };
                    tells(&mut t, says, None);
                } else {
                    // (somebody else here has some)
                    let other = self.quests.iter().find(|q| !self.life.0.quests.contains_key(&q.id) && self.folk.whereabouts(&q.giver).is_some());
                    let says = match other {
                        Some(q) => {
                            let to = self.folk.whereabouts(&q.giver).unwrap() - self.at;
                            let way = ["east", "north-east", "north", "north-west", "west", "south-west", "south", "south-east"][((to.y.atan2(to.x) / std::f32::consts::FRAC_PI_4).round() as i32).rem_euclid(8) as usize];
                            let feet = to.truncate().length() / crate::FT as f32;
                            let far = if feet < 150.0 { "just over there".into() } else if feet < 2600.0 { format!("about {} feet {way} of here", ((feet / 100.0).round() * 100.0) as i32) } else { format!("{:.1} miles {way} of here", feet / 5280.0) };
                            format!("{} {}, {far}.", say.other, q.giver)
                        }
                        None => say.nothing.clone(),
                    };
                    tells(&mut t, says, None);
                }
            }
            Say::Take(id) => {
                self.life.0.quests.insert(id.clone(), Default::default());
                self.life.0.follows = Some(id);
                self.life.1 = true;
                tells(&mut t, say.marked.clone(), None);
                (t.answers, t.on) = (self.answers(&name), 0);
            }
            Say::Not => {
                tells(&mut t, say.fair.clone(), None);
                (t.answers, t.on) = (self.answers(&name), 0);
            }
            Say::Done(id) => {
                if let Some(q) = self.quest(&id).cloned() {
                    self.life.0.quests.entry(id.clone()).or_default().done = true;
                    self.purse += q.crowns;
                    self.life.0.potions += q.potions;
                    self.life.0.torches += q.torches;
                    self.found = (q.crowns, 0.0);
                    self.learn(q.learn);
                    // (on to the next she's taken, if there is one)
                    if self.life.0.follows.as_ref() == Some(&id) {
                        self.life.0.follows = self.life.0.quests.iter().find(|(_, t)| !t.done).map(|(k, _)| k.clone());
                    }
                    tells(&mut t, q.thanks, None);
                }
                (t.answers, t.on) = (self.answers(&name), 0);
            }
            Say::Deep => tells(&mut t, crate::quests::of_the_deep(&name).into(), None),
            Say::Bye => {
                let (says, take) = self.talk.moment(&t.who, "farewell").unwrap_or((say.roads.clone(), None));
                tells(&mut t, says, take);
                (t.answers, t.leaves) = (Vec::new(), Some(1.7));
            }
        }
        // (their own voice for it, where it's been recorded)
        if t.sound.is_none() && t.ago == 0.0 {
            let heard = if t.says.starts_with(&say.other) { &say.other } else { &t.says };
            t.sound = self.talk.own(&t.who, heard).map(|s| (s, Vec3::ZERO));
        }
        self.talks = Some(t);
    }

    /// The shut chest she's at.
    fn chest(&self) -> Option<usize> {
        match &self.place { Place::Under(b) => b.chest(self.at), _ => None }
    }

    /// What the place she's in is called: the town, the castle, the labyrinth's floor, or the country.
    fn place_name(&self) -> String {
        let Some(g) = self.place.country() else { return self.trip.file.file_stem().map(|s| hearth_title(&s.to_string_lossy())).unwrap_or_default() };
        let (x, y) = (self.at.x as f64 / crate::FT, self.at.y as f64 / crate::FT);
        let far = |q: [f64; 2]| (q[0] - x).hypot(q[1] - y);
        let town = g.land.towns.iter().filter(|t| !t.name.is_empty() && far(t.at) < t.radius * 1.15).min_by(|a, b| (far(a.at) / a.radius).total_cmp(&(far(b.at) / b.radius)));
        if let Some(t) = town { return t.name.clone() }
        if let Some(c) = g.land.castles.iter().find(|c| !c.name.is_empty() && far(c.at) < 420.0 * c.size.max(0.5)) { return c.name.clone() }
        if let Some(t) = g.land.f.things.iter().filter(|t| !t.name.is_empty() && far(t.at) < 260.0).min_by(|a, b| far(a.at).total_cmp(&far(b.at))) { return hearth_title(&t.name) }
        hearth_title(&g.land.f.name)
    }

    /// The front door she's at (from the street, or from within), and what to say.
    fn front_door(&self) -> Option<(usize, String)> {
        match &self.inside {
            Some(i) if self.at_helm() || i.craft.is_some() => None,
            Some(i) => (i.out.distance(self.at) < 1.7).then(|| (i.door, if self.trip.colossus.as_ref().is_some_and(|c| c.voyage.is_some()) { "The hatch is sealed until the Colossus stops".into() } else { "E: go out".into() })),
            None if self.herd.ridden.is_none() && self.dock().is_some() => self.dock().map(|d| (d.craft.door(), match d.craft { crate::voyage::Craft::Ship => "E: ask about a passage by ship".into(), crate::voyage::Craft::Airship => "E: ask about a passage by airship".into() })),
            None if self.herd.ridden.is_none() && self.gate_step().is_some_and(|(p, _)| p.truncate().distance(self.at.truncate()) < 5.0) => Some((crate::colossus::GATE, "E: go up into the Fortress Colossus".into())),
            None => self.place.country().filter(|_| self.herd.ridden.is_none() && !self.swim.on)?.homes.at(self.at),
        }
    }

    /// The step before the Colossus's gate, and the way in.
    fn gate_step(&self) -> Option<(Vec3, f32)> {
        let c = self.trip.colossus.as_ref()?;
        Some(c.gate(&|q| self.place.stand(q)))
    }

    fn dock(&self) -> Option<&crate::voyage::Dock> {
        self.trip.docks.iter().find(|d| d.at.distance(self.at) < 4.0)
    }

    fn at_helm(&self) -> bool {
        self.inside.as_ref().filter(|i| i.craft.is_none()).and_then(|i| i.helm).is_some_and(|h| h.distance(self.at) < 2.4)
    }

    /// The way to somewhere else she's standing at: where it goes, and what to say.
    fn way(&self) -> Option<(String, String)> {
        if let Place::Under(b) = &self.place {
            let (to, down) = b.way(self.at).filter(|w| !w.1 || !w.0.is_empty())?;
            return Some((to.to_string(), if down { "E: go deeper".into() } else { "E: go back up".into() }));
        }
        self.doors.iter().find(|d| d.at.distance(self.at) < 9.0).map(|d| (d.to.clone(), format!("E: go down into {}", d.name)))
    }
}

/// A name fit for the screen: no dashes, a capital to begin with.
fn hearth_title(s: &str) -> String {
    let s = s.replace('-', " ");
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// Her on a horse: getting on and off is a leap from where she was to where she'll be.
#[derive(Default)]
struct Ride {
    /// How far into the saddle (0 to 1), and where she leapt from (or to).
    on: f32,
    from: (Vec3, f32),
    off: bool,
    /// The camera's distance before.
    was_far: f32,
}

/// How long getting on or off takes (seconds).
const MOUNTS: f32 = 0.62;
/// A horse's feet under the water's top as it swims.
const HORSE_FLOATS: f32 = 1.42;

/// Her in the water.
struct Swim {
    /// Over her chest in it: she swims; and how long yet since she sprang out.
    on: bool,
    leap: f32,
    /// The water's top where she is, and how far under it her feet were.
    top: Option<f32>,
    under: f32,
    stroke: f32,
    wake: hearth_game::wake::Wake,
    maps: Option<(hearth_render::TextureId, hearth_render::TextureId)>,
    pictures: (Vec<u8>, Vec<u8>),
    /// Drops in the air: where, going which way, since when, how big.
    drops: Vec<(Vec3, Vec3, f32, f32)>,
    batch: usize,
    seed: u64,
}

/// Her feet this far under the water's top as she floats (metres), and where she starts and stops swimming.
const FLOATS: f32 = 1.34;
const DEEP: f32 = 1.22;
const SHALLOW: f32 = 1.02;

impl Swim {
    /// Water thrown up at `at`: `n` drops, `up` metres a second and out to all sides, the way `way`.
    fn splash(&mut self, at: Vec3, n: usize, up: f32, out: f32, way: Vec3) {
        for _ in 0..n {
            self.seed += 1;
            let q = |s: u64| crate::people::rnd(self.seed as usize, 900 + s);
            let (a, r) = (q(1) * std::f32::consts::TAU, q(2).sqrt());
            let side = Vec3::new(a.cos(), a.sin(), 0.0);
            self.drops.push((at + side * r * 0.28, side * out * (0.35 + 0.65 * q(3)) + way * q(4) + Vec3::Z * up * (0.35 + 0.65 * q(5)), 0.0, 0.016 + 0.034 * q(6) * q(6)));
        }
    }

    fn step(&mut self, dt: f32) {
        self.leap = (self.leap - dt).max(0.0);
        let top = self.top;
        let mut fell = Vec::new();
        self.drops.retain_mut(|d| {
            d.2 += dt;
            d.1 = d.1 * (-dt * 0.6).exp() - Vec3::Z * 9.8 * dt;
            d.0 += d.1 * dt;
            let landed = top.is_some_and(|t| d.0.z < t && d.1.z < 0.0);
            if landed && d.3 > 0.026 {
                fell.push((d.0.truncate(), d.3));
            }
            !landed && d.2 < 2.0
        });
        // (the bigger drops make rings of their own where they land)
        for (at, size) in fell.into_iter().take(6) {
            self.wake.drop_in(at, 0.12, size * 9.0);
        }
        if !self.wake.still() {
            self.wake.step(dt);
        }
    }
}

/// Whose harm a number tells: a monster's (with what it takes worst, in gold), or hers.
#[derive(Clone, Copy, PartialEq)]
enum Told { Harm, Worst, Hers }

fn from_ground(at: Vec3) -> Vec3 { at + Vec3::Z * 0.15 }

/// Her part of a fight.
struct Fight {
    health: f32,
    /// Since she was last hit, and since she fell (seconds).
    hurt: f32,
    down: Option<f32>,
    /// Since she was last knocked right over.
    floored: f32,
    /// Knocked back (metres a second).
    push: Vec3,
    /// The moment held still as a blow lands (seconds left).
    hold: f32,
    /// Harm done, rising and fading: where, how much, since when, and whether it was done to her.
    numbers: Vec<(Vec3, f32, f32, Told)>,
    /// Sparks: where, going which way, since when, how big.
    sparks: Vec<(Vec3, Vec3, f32, f32)>,
    /// Where the blade has just been: near the guard, its point, since when.
    trail: Vec<(Vec3, Vec3, f32)>,
    trail_mesh: Option<MeshId>,
    /// The picture's own batch of sparks.
    batch: usize,
    start: Vec3,
    beaten: u32,
    /// What could be heard: when (seconds), and what (swing, hit, fell, bitten).
    heard: Vec<(f32, &'static str)>,
}

const WHOLE: f32 = 100.0;
const TRAIL: f32 = 0.22;
/// Each blow of the three: how far it reaches past her, how wide to either side (radians), what it does.
const BLOWS: [(f32, f32, f32); hearth_game::moves::BLOWS] = [(2.1, 1.45, 14.0), (2.2, 1.45, 16.0), (2.7, 1.1, 32.0)];

impl Fight {
    /// Sparks out all round along the ground, from a leap's landing.
    fn ring(&mut self, at: Vec3, reach: f32) {
        for k in 0..90 {
            let a = k as f32 / 90.0 * std::f32::consts::TAU;
            let way = Vec3::new(a.cos(), a.sin(), 0.0);
            let q = crate::people::rnd(k, 811);
            self.sparks.push((at + way * 0.5, way * reach * (2.2 + 1.2 * q) + Vec3::Z * (0.5 + 1.8 * crate::people::rnd(k, 812)), 0.0, 0.05 + 0.05 * q));
        }
        self.hold = 0.09;
    }

    /// The blade's path as a crescent: full width at the blade, drawn out to a point behind it.
    fn ribbon(&self) -> Option<MeshData> {
        if self.trail.len() < 3 {
            return None;
        }
        let mut m = MeshData::default();
        let n = self.trail.len();
        let get = |i: isize| self.trail[i.clamp(0, n as isize - 1) as usize];
        // (rounded between the frames it was seen in)
        let curve = |a: Vec3, b: Vec3, c: Vec3, d: Vec3, t: f32| 0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t + (3.0 * b - a - 3.0 * c + d) * t * t * t);
        const FINE: usize = 5;
        let rows = (n - 1) * FINE + 1;
        for r in 0..rows {
            let (i, t) = ((r / FINE).min(n - 2) as isize, if r == rows - 1 { 1.0 } else { (r % FINE) as f32 / FINE as f32 });
            let q = [get(i - 1), get(i), get(i + 1), get(i + 2)];
            let (guard, tip) = (curve(q[0].0, q[1].0, q[2].0, q[3].0, t), curve(q[0].1, q[1].1, q[2].1, q[3].1, t));
            let along = r as f32 / (rows - 1) as f32;
            let wide = along.powf(0.8) * 0.9;
            for p in [tip, tip.lerp(guard, wide)] {
                m.vertices.push(Vertex { pos: p.into(), normal: [0.0, 0.0, 1.0], uv: [along, 0.0] });
            }
            if r > 0 {
                let k = r as u32 * 2;
                m.indices.extend([k - 2, k - 1, k, k, k - 1, k + 1]);
            }
        }
        Some(m)
    }

    fn burst(&mut self, at: Vec3, from: Vec3, n: usize, fast: f32) {
        let out = (at - from).truncate().normalize_or_zero().extend(0.35);
        for k in 0..n {
            let q = |s: u64| crate::people::rnd(k + self.sparks.len(), 300 + s + self.beaten as u64) - 0.5;
            let v = (out * 0.8 + Vec3::new(q(1), q(2), q(3)) * 2.2) * fast * (0.5 + q(4).abs());
            self.sparks.push((at + Vec3::new(q(5), q(6), q(7)) * 0.2, v, 0.0, 0.035 + 0.05 * q(8).abs()));
        }
    }

    fn step(&mut self, dt: f32) {
        self.hurt += dt;
        self.floored += dt;
        self.push *= (-dt * 7.0).exp();
        for n in &mut self.numbers {
            n.2 += dt;
        }
        self.numbers.retain(|n| n.2 < 0.9);
        for s in &mut self.sparks {
            s.2 += dt;
            s.0 += s.1 * dt;
            s.1 = s.1 * (-dt * 3.5).exp() - Vec3::Z * 9.0 * dt;
        }
        self.sparks.retain(|s| s.2 < 0.45);
        for t in &mut self.trail {
            t.2 += dt;
        }
        self.trail.retain(|t| t.2 < TRAIL);
        // (out of a fight she mends by herself)
        if self.hurt > 6.0 && self.down.is_none() {
            self.health = (self.health + 7.0 * dt).min(WHOLE);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn start(g: &mut Game, hero: Hero, herd: Herd, folk: People, at: Vec3, yaw: f32, scene: Scene, (solids, trunks): (Solids, Trunks), grower: Grower, near_trees: NearTrees, city: Vec<Block>, mats: Vec<Material>, trip: crate::journey::Journey, doors: Vec<Door>) {
    let (mut herd, mut trip) = (herd, trip);
    if trip.from.as_ref().and_then(|f| f.rides) == Some(crate::skiff::MARK) {
        if let Some(b) = &mut trip.boat {
            b.lay(at.with_z(0.0), yaw);
            b.board(at, yaw);
            b.on = 1.0;
        }
    } else if let Some(coat) = trip.from.as_ref().and_then(|f| f.rides) {
        herd.her_own(at, yaw, coat);
    } else if trip.from.is_none() {
        herd.saddled(at, yaw, &grower);
    }
    let mut footing = Footing { solids, trunks, built: HashMap::new(), ground: None };
    footing.follow(&mut g.world, at, &grower, true);
    begin(g, hero, herd, folk, at, yaw, scene, footing, Place::Country(Box::new(grower)), near_trees, city, mats, trip, doors);
}

/// A way to somewhere else: where it is, what it's called, where it goes (a floor's name).
pub struct Door {
    pub at: Vec3,
    pub name: String,
    pub to: String,
}

/// On a labyrinth's floor.
#[allow(clippy::too_many_arguments)]
pub fn start_below(g: &mut Game, r: &mut Renderer, hero: Hero, folk: People, at: Vec3, yaw: f32, scene: Scene, below: crate::below::Below, trip: crate::journey::Journey) {
    let (mut scene, mut below) = (scene, below);
    let things = scene.objects.len();
    below.follow(&mut g.world, r, at, true);
    below.show(&mut scene, things, at);
    let footing = Footing { solids: HashMap::new(), trunks: HashMap::new(), built: HashMap::new(), ground: None };
    begin(g, hero, Herd::none(), folk, at, yaw, scene, footing, Place::Under(Box::new(below)), Box::new(|_, _| 0), Vec::new(), Vec::new(), trip, Vec::new());
    if let Some(p) = g.world.resource_mut::<Play>() {
        p.things = things;
    }
}

#[allow(clippy::too_many_arguments)]
fn begin(g: &mut Game, hero: Hero, herd: Herd, folk: People, at: Vec3, yaw: f32, scene: Scene, footing: Footing, place: Place, near_trees: NearTrees, city: Vec<Block>, mats: Vec<Material>, trip: crate::journey::Journey, doors: Vec<Door>) {
    let mut scene = scene;
    let mut folk = folk;
    folk.horde.fights = true;
    let mut hero = hero;
    let motion = std::path::PathBuf::from(std::env::var("MOTION").unwrap_or("../motion".into()));
    hero.learn(&[motion.join("ual1.glb"), motion.join("ual2.glb")]).expect("her moves");
    scene.particles.push(ParticleBatch { glow: true, ..Default::default() });
    let batch = scene.particles.len() - 1;
    scene.particles.push(ParticleBatch::default());
    let drops = scene.particles.len() - 1;
    let air = if let Place::Country(g) = &place { Some(crate::weather::Air::new(&g.land.f.continent, &mut scene)) } else { None };
    // (a region is small enough to stay where it is; moved, its ground and people would be left behind)
    g.world.insert_resource(hearth_game::FloatingOrigin { on: false, ..Default::default() });
    let w = &mut g.world;
    let on_horse = trip.from.as_ref().and_then(|f| f.rides).filter(|k| *k < crate::skiff::MARK);
    let health = trip.from.as_ref().map_or(WHOLE, |f| f.health.clamp(1.0, WHOLE));
    if let Some(i) = w.resource_mut::<Input>() {
        use hearth_game::input::{Control, PadButton};
        i.bind("whistle", Control::Key(winit::keyboard::KeyCode::KeyH));
        i.bind("whistle", Control::Pad(PadButton::Up));
        use winit::keyboard::KeyCode as Code;
        for (k, (key, pad)) in [(Code::Digit1, PadButton::West), (Code::Digit2, PadButton::North), (Code::Digit3, PadButton::East), (Code::Digit4, PadButton::South)].into_iter().enumerate() {
            i.bind(&format!("move {}", k + 1), Control::Key(key));
            i.bind(&format!("pad move {}", k + 1), Control::Pad(pad));
        }
        for (what, a, b, pad) in [("say left", Code::KeyA, Code::ArrowLeft, PadButton::Left), ("say right", Code::KeyD, Code::ArrowRight, PadButton::Right), ("bag", Code::KeyI, Code::KeyB, PadButton::Select)] {
            i.bind(what, Control::Key(a));
            i.bind(what, Control::Key(b));
            i.bind(what, Control::Pad(pad));
        }
        i.bind("compare", Control::Key(Code::KeyF));
        i.bind("compare", Control::Pad(PadButton::North));
        i.bind("drop", Control::Key(Code::KeyX));
        i.bind("drop", Control::Pad(PadButton::East));
        for (k, key) in [Code::Digit1, Code::Digit2, Code::Digit3, Code::Digit4, Code::Digit5, Code::Digit6, Code::Digit7].into_iter().enumerate() { i.bind(&format!("filter {}", k + 1), Control::Key(key)) }
        for (what, a, b, pad) in [("say up", Code::KeyW, Code::ArrowUp, PadButton::Up), ("say down", Code::KeyS, Code::ArrowDown, PadButton::Down)] {
            i.bind(what, Control::Key(a));
            i.bind(what, Control::Key(b));
            i.bind(what, Control::Pad(pad));
        }
        i.bind("moves", Control::Pad(PadButton::LeftBumper));
        i.bind("potion", Control::Key(Code::KeyQ));
        i.bind("potion", Control::Pad(PadButton::Down));
        i.bind("torch", Control::Key(Code::KeyT));
        i.bind("torch", Control::Pad(PadButton::Left));
    }
    let walker = w.spawn_named("hero", Transform { translation: at + Vec3::Z * (TALL + 0.1), ..Transform::default() });
    w.insert(walker, Body::Moved);
    // (a layer the camera sees through)
    w.insert(walker, Shape::new(ShapeKind::Capsule { half_height: TALL - WIDE, radius: WIDE }).on(layers::TRIGGER));
    w.insert(walker, Walker { step_height: 0.45, max_slope: 48.0, jump_speed: 6.2, ..Walker::default() });
    let seen = w.spawn_named("hero seen", Transform { translation: at, ..Transform::default() });
    let cam = w.spawn_named("camera", Transform::default());
    w.insert(cam, View { fov: scene.camera.fov, near: scene.camera.near.min(0.12), far: scene.camera.far });
    // (she looks along +x at yaw 0, the orbit north along +y)
    w.insert(cam, Orbit { target: "hero seen".into(), look_at: Vec3::Z * 1.42, distance: 3.9, min_distance: 1.6, max_distance: 9.0, yaw: yaw.to_degrees() - 90.0, pitch: 5.0, min_pitch: -32.0, max_pitch: 62.0, ..Orbit::default() });
    w.resource_mut::<Cameras>().expect("Game::new adds the cameras").cut_to(cam);
    let (ask, asked_of) = channel::<Plot>();
    let (give, grown) = channel();
    if let Place::Country(grower) = &place {
        let grower = grower.clone();
        let tuft = tuft_mesh((Vec3::Z - scene.sun.map(|s| s.direction).unwrap_or(Vec3::NEG_Z) * 1.1).normalize().into());
        std::thread::spawn(move || {
            while let Ok(p) = asked_of.recv() {
                if give.send((p, grow(&grower, &tuft, p))).is_err() {
                    return;
                }
            }
        });
    }
    let things = scene.objects.len();
    w.insert_resource(MoreObjects::default());
    w.insert_resource(MoreSkinned::default());
    if w.resource::<RendererJobs>().is_none() {
        w.insert_resource(RendererJobs::default());
    }
    // (come by the Colossus: still aboard)
    let knock = (std::env::var("ABOARD").as_deref() == Ok("1") && trip.colossus.is_some()).then_some(crate::colossus::GATE).or(trip.passage.as_ref().map(|q| q.craft.door()));
    std::env::remove_var("ABOARD");
    let (lamps, copied) = (if place.country().is_some() { scene.lights.clone() } else { Vec::new() }, scene.instanced.len());
    w.insert_resource(WholeScene(scene));
    let life = crate::hud::Life::read();
    let edge = std::env::var("HERO").ok().and_then(|f| std::fs::read_to_string(f).ok()).and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok()).and_then(|v| v["held"].as_str().map(|h| crate::arms::Edge::of(h.rsplit('/').nth(1).unwrap_or(h)))).unwrap_or(crate::arms::Edge::Cuts);
    let pack = Pack::new();
    let called = std::env::var("HERO").ok().and_then(|f| std::fs::read_to_string(f).ok()).and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok()).and_then(|v| v["name"].as_str().map(str::to_string)).filter(|n| !n.is_empty()).unwrap_or("Hero".into());
    // (her own crowns, unless she's only just come over from the square before with them)
    let purse = if trip.paid { trip.purse } else { life.crowns.unwrap_or(trip.purse) };
    let talk = {
        let stem = trip.file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let regions = std::path::PathBuf::from(std::env::var("REGIONS").unwrap_or("all".into()));
        let land = std::fs::read_to_string(&trip.file).ok().and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok()).and_then(|v| v["continent"].as_str().map(str::to_string)).unwrap_or_default();
        crate::talk::Talk::read(&regions.join("voices/lines.json"), &land, &stem)
    };
    w.insert_resource(Play { called, vigor: (1.0, 9.0, false), life: (life, false, 0.0), rose: (0, 99.0), chart: Default::default(), photos: [None, None], posed: false, kit: crate::arms::Kit::new(), pack, edge, torch: None, talks: None, shouts: Shouts::default(), quests: crate::quests::all(), booking: None, outside: None, heads: None, hero, folk, herd, ride: Ride { on: if on_horse.is_some() { 1.0 } else { 0.0 }, from: (at, yaw), ..Ride::default() }, footing, trip, walker, seen, place, doors, near_trees, city, yaw, speed: 0.0, at, things, picked: None, plots: HashMap::new(), asked: HashSet::new(), ask, grown, mats, menu: false, frames: 0, fight: Fight { health, hurt: 99.0, down: None, floored: 99.0, push: Vec3::ZERO, hold: 0.0, numbers: Vec::new(), sparks: Vec::new(), trail: Vec::new(), trail_mesh: None, batch, start: at, beaten: 0, heard: Vec::new() }, swim: Swim { on: false, leap: 0.0, top: None, under: 0.0, stroke: 0.0, wake: hearth_game::wake::Wake::new(24.0), maps: None, pictures: Default::default(), drops: Vec::new(), batch: drops, seed: 0 }, purse, found: (0, 99.0), talk, with: (String::new(), 0.0, 0), lamps, copied, air, sea: crate::sea::Sea::new(), inside: None, knock, helm: false });
    g.update.add("hero", system);
    g.add_ui("hints", hints);
}

/// Grows one square of grass, one mesh a kind.
fn grow(g: &Grower, tuft: &MeshData, (px, py, coarse): Plot) -> Vec<(usize, MeshData)> {
    let step = [0.42f32, 0.7, 1.1][coarse as usize];
    let far = [10.0f32, 45.0, 85.0][coarse as usize];
    let mut sets: Vec<MeshData> = vec![MeshData::default(); 5];
    let n = (PLOT / step).round() as i32;
    let step = PLOT / n as f32;
    for j in 0..n {
        for i in 0..n {
            let (x, y) = (px as f32 * PLOT + (i as f32 + 0.5) * step, py as f32 * PLOT + (j as f32 + 0.5) * step);
            let jx = crate::hash((x * 10.0) as i64, (y * 10.0) as i64, 211) - 0.5;
            let jy = crate::hash((x * 10.0) as i64, (y * 10.0) as i64, 223) - 0.5;
            if let Some((k, at)) = g.tuft((x + jx * step) as f64, (y + jy * step) as f64, far) {
                append(&mut sets[k], tuft, at);
            }
        }
    }
    sets.into_iter().enumerate().filter(|(_, m)| !m.indices.is_empty()).collect()
}

fn system(w: &mut World) {
    let Some(mut p) = w.remove_resource::<Play>() else { return };
    let dt = w.resource::<Time>().map(|t| t.delta).unwrap_or(0.0).max(1e-4);
    // (her boat's out of the way of the rest while it's moved, back at the end)
    let mut boat = p.trip.boat.take();
    let mut boats = boat.as_ref().is_some_and(|b| b.aboard);
    let (mut mx, mut my, sprint, slow, jump, menu) = w.resource::<Input>().map(|i| (i.axis("move_x"), i.axis("move_y"), i.held("sprint"), i.held("crouch") && !i.held("moves"), i.pressed("jump") && !i.held("moves"), i.pressed("menu"))).unwrap_or_default();
    let jump = jump && !boats;
    if menu && p.pack.open {
        p.pack.open = false;
        end_talk(w, p.seen);
    } else if menu && p.talks.is_some() {
        p.talks = None;
        end_talk(w, p.seen);
    } else if menu {
        p.menu = !p.menu;
        if let Some(c) = w.resource_mut::<hearth_game::ui::Pointer>() {
            c.free = p.menu;
        }
        // (the camera holds still while the menu is up)
        let cams: Vec<Entity> = w.query::<Orbit>().map(|(e, _)| e).collect();
        for c in cams {
            if let Some(o) = w.get_mut::<Orbit>(c) {
                o.turn = if p.menu { 0.0 } else { 1.0 };
            }
        }
    }
    // (a moment in, everything that was only needed for loading has gone: the PC gets that memory back)
    p.frames += 1;
    if p.frames == 120 {
        std::thread::spawn(|| {
            let was = crate::rss();
            hearth_render::give_back_memory();
            eprintln!("memory: {was:.1} GB, {:.1} GB after loading's leftovers went back", crate::rss());
        });
    }
    let (hit, dodge) = w.resource::<Input>().map(|i| (i.pressed("fire"), i.pressed("aim"))).unwrap_or_default();
    let (hit, dodge) = (hit && !boats, dodge && !boats && p.vigor.0 > 0.08);
    p.found.1 += dt;
    if let Some(t) = &mut p.fight.down {
        *t += dt;
        // up again where she began, whole
        if *t > 3.5 {
            (p.fight.down, p.fight.health, p.fight.hurt) = (None, WHOLE, 99.0);
            p.at = p.fight.start;
            p.hero.acting.as_mut().unwrap().rise();
            p.kit.clear();
            if let Some(t) = w.get_mut::<Transform>(p.walker) {
                t.translation = p.fight.start + Vec3::Z * (TALL + 0.1);
            }
        }
    }
    if p.busy() || p.fight.down.is_some() {
        (mx, my) = (0.0, 0.0);
    } else if hit {
        p.hero.acting.as_mut().unwrap().strike();
    }
    // a talk under way: what she says, by keys or by pointer
    if p.talks.is_some() {
        let (up, down, pick, next) = w.resource::<Input>().map(|i| (i.pressed("say up"), i.pressed("say down"), i.pressed("interact"), i.pressed("jump"))).unwrap_or_default();
        let (at, health) = (p.at, p.fight.hurt < 0.1);
        let t = p.talks.as_mut().unwrap();
        t.ago += dt;
        let n = t.answers.len();
        if n > 0 { t.on = (t.on + n + down as usize - (up && !down) as usize) % n }
        let said = ((pick && t.ago > 0.25 || std::mem::take(&mut t.clicked)) && n > 0).then(|| t.answers[t.on.min(n - 1)].2.clone());
        if let Some(l) = &mut t.leaves { *l -= dt }
        let over = health || t.leaves.is_some_and(|l| l <= 0.0 || next || pick && l < 1.4);
        let (name, camera) = (t.who.name.clone(), t.camera);
        let stands = p.folk.attend(&name, at, dt);
        if let Some((q, tall)) = stands {
            // beside her, looking at them: they're on the left of the picture, seen from the hips up
            let d = (at - q).truncate().normalize_or(Vec2::X);
            let eye = q + (Vec2::from_angle(0.40).rotate(d) * 2.65 * (tall / 1.68)).extend(tall * 0.80);
            let to = (q - eye).truncate().normalize_or(Vec2::X);
            let look = Vec2::from_angle(-0.150).rotate(to);
            let look = eye + look.extend(-0.02);
            if let Some(t) = w.get_mut::<Transform>(camera) { (t.translation, t.rotation) = (eye, hearth_game::cameras::look_rotation(eye, look)) }
            let want = (q - at).truncate();
            p.yaw = crate::people::turn_to(p.yaw, want.y.atan2(want.x), 1.0 - (-dt * 9.0).exp());
        }
        if over || stands.is_none_or(|(q, _)| q.distance(at) > 5.0) {
            p.talks = None;
            end_talk(w, p.seen);
        } else if let Some(it) = said {
            p.say(it);
        } else if next {
            // something else they have to say, or all of it at once
            let t = p.talks.as_mut().unwrap();
            if (t.ago * 62.0) < t.says.chars().count() as f32 { t.ago = 99.0 } else {
                t.turn += 1;
                let (says, take) = p.talk.line(&t.who, t.turn, false, false);
                (t.says, t.ago, t.sound) = (says, 0.0, take.map(|k| (k, Vec3::ZERO)));
            }
        }
        if let Some((take, _)) = p.talks.as_mut().and_then(|t| t.sound.take()) {
            let mouth = stands.map_or(at, |(q, tall)| q + Vec3::Z * tall * 0.9);
            hearth_audio::events::play_later(w, &format!("from:22:{:.3}:{}", take.pitch, take.file.display()), mouth);
        }
    }
    bag_open(&mut p, w, dt, boats);
    // her own moves, a potion, a torch
    let asked = w.resource::<Input>().and_then(|i| (1..=hearth_game::moves::SKILLS).find(|k| i.pressed(&format!("move {k}")) || i.held("moves") && i.pressed(&format!("pad move {k}")))).map(|k| k - 1);
    let (potion, torch) = w.resource::<Input>().map(|i| (i.pressed("potion"), i.pressed("torch"))).unwrap_or_default();
    let able = !p.busy() && p.fight.down.is_none();
    if let Some(k) = asked.filter(|_| able) {
        let s = &crate::arms::SKILL[k];
        let light = if p.gift() == Some(crate::things::Gift::Light) { 0.5 } else { 1.0 };
        if boats || p.herd.ridden.is_some() { p.kit.refuse("Not while riding or sailing") }
        else if p.swim.on { p.kit.refuse("Not in deep water") }
        else if p.kit.waits[k] > 0.0 { p.kit.refuse("Not ready yet") }
        else if p.vigor.0 < s.breath * light { p.kit.refuse("Too out of breath") }
        else if p.hero.acting.as_mut().unwrap().skill(k) {
            p.kit.waits[k] = s.wait;
            (p.vigor.0, p.vigor.1) = (p.vigor.0 - s.breath * light, 0.0);
            if my.abs() + mx.abs() > 0.05 {
                let turned = w.query::<Orbit>().next().map_or(0.0, |(_, o)| o.yaw.to_radians());
                let (sin, cos) = turned.sin_cos();
                p.yaw = (Vec3::new(-sin, cos, 0.0) * my + Vec3::new(cos, sin, 0.0) * mx).truncate().to_angle();
            }
            let t = w.resource::<Time>().map_or(0.0, |t| t.elapsed as f32);
            p.fight.heard.push((t, "great swing"));
        }
    }
    if potion && able {
        if p.life.0.potions == 0 { p.kit.refuse("No potions left") }
        else if p.fight.health >= WHOLE { p.kit.refuse("You're not hurt") }
        else { p.life.0.potions -= 1; p.life.1 = true; p.kit.drink() }
    }
    if torch && able {
        if p.swim.on { p.kit.refuse("It won't light in the water") }
        else { let p = &mut p; if p.kit.torch(&mut p.life.0.torches) { p.life.1 = true } else { p.kit.refuse("No torches left") } }
    }
    // getting on a horse and off it, and whistling for it
    let (use_it, whistle) = w.resource::<Input>().map(|i| (i.pressed("interact") && !i.held("moves"), i.pressed("whistle"))).unwrap_or_default();
    let mut put = None;
    if p.fight.down.is_some() && p.herd.ridden.is_some() {
        p.herd.leave();
        p.hero.riding = None;
        p.ride = Ride::default();
    } else if let Some(b) = boat.as_mut().filter(|b| b.aboard) {
        if p.fight.down.is_some() {
            (b.aboard, b.on, b.speed) = (false, 0.0, 0.0);
            p.hero.riding = None;
        } else if use_it && !p.busy() && b.on >= 1.0 && !b.leaving && b.speed.abs() < 2.0 {
            // out onto the quay or the shore, or over the side
            let (water, solid) = round(&p, w);
            let to = b.ashore(&crate::skiff::Round { water: &water, solid: &solid });
            (b.from, b.leaving) = ((to, p.yaw), true);
        }
    } else if let Some(b) = boat.as_mut().filter(|b| use_it && !p.busy() && p.inside.is_none() && p.booking.is_none() && p.herd.ridden.is_none() && b.near(p.at) && p.hero.acting.as_ref().unwrap().free()) {
        b.board(p.at, p.yaw);
        (p.speed, p.swim.on) = (0.0, false);
        boats = true;
    } else if let Some(k) = p.chest().filter(|_| use_it && !p.busy()) {
        if let Place::Under(b) = &mut p.place {
            let gold = b.unlock(k);
            p.purse += gold;
            p.found = (gold, 0.0);
            // (and something useful, more often than not)
            match crate::people::rnd(p.frames as usize, 31) { q if q < 0.40 => p.life.0.potions += 1, q if q < 0.70 => p.life.0.torches += 1, _ => {} }
            p.gain(crate::things::find(p.frames as u32 ^ 0x5EED, 0.45));
            p.life.1 = true;
        }
    } else if let Some(to) = (match &p.place { Place::Under(b) => b.ladder(p.at).map(|l| l.0), _ => None }).filter(|_| use_it && !p.busy()) {
        (p.at, p.speed) = (to, 0.0);
        put = Some(to);
    } else if use_it && !p.busy() && (match &mut p.place { Place::Under(b) => b.turn(p.at), _ => false }) {
        // (a way somewhere else on the floor stands open now)
    } else if use_it && !p.busy() && p.at_helm() {
        p.helm = !p.helm;
        steady(w, p.helm);
    } else if let Some((k, _)) = p.front_door().filter(|_| use_it && !p.busy() && p.knock.is_none() && (p.inside.is_none() || p.trip.colossus.as_ref().is_none_or(|c| c.voyage.is_none()))) {
        if let Some(c) = crate::voyage::Craft::ALL.into_iter().find(|c| c.door() == k) {
            p.booking = if p.booking.is_some() { None } else { Some(c) };
            let open = p.booking.is_some();
            steady(w, open);
        } else {
            p.knock = Some(k);
        }
    } else if let Some((to, _)) = p.way().filter(|_| use_it && !p.busy() && p.herd.ridden.is_none()) {
        p.trip.through(&to, p.fight.health, p.purse, [p.at.x as f64 / crate::FT, p.at.y as f64 / crate::FT]);
    } else if let Some(who) = p.folk.facing(p.at, p.yaw).cloned().filter(|_| use_it && !p.busy() && !p.swim.on && p.herd.ridden.is_none() && p.herd.mountable(p.at).is_none() && p.fight.hurt > 2.0) {
        // a talk
        let (says, take) = p.talk.line(&who, 0, p.fight.health < WHOLE * 0.35, false);
        let camera = w.query::<hearth_world::Name>().find(|(_, n)| n.0 == "talk camera").map(|(e, _)| e);
        let camera = match camera { Some(e) => e, None => w.spawn_named("talk camera", Transform::default()) };
        w.insert(camera, View { fov: 25.0, near: 0.10, far: 30_000.0 });
        if let Some(c) = w.resource_mut::<Cameras>() { c.blend_to(camera, 0.5) }
        steady(w, true);
        let answers = p.answers(&who.name);
        p.talks = Some(Talks { who, says, ago: 0.0, turn: 0, answers, on: 0, clicked: false, camera, sound: take.map(|k| (k, Vec3::ZERO)), leaves: None });
        p.speed = 0.0;
    } else if use_it && !p.busy() {
        if p.herd.ridden.is_none() && !p.swim.on && p.ride.on == 0.0 {
            if let Some(k) = p.herd.mountable(p.at).filter(|_| p.hero.acting.as_ref().unwrap().free()) {
                p.herd.mount(k);
                let c = p.herd.at(k).0;
                p.ride = Ride { on: 0.0, from: (p.at, p.yaw), off: false, was_far: 0.0 };
                (p.at, p.yaw, p.speed) = (c.at, c.yaw, 0.0);
                put = Some(c.at);
            }
        } else if p.herd.ridden.is_some() && !p.ride.off && p.ride.on >= 1.0 && !p.swim.on && p.speed < 6.0 {
            // down on its left side, or its right if there's no room
            let left = Vec3::new(-p.yaw.sin(), p.yaw.cos(), 0.0);
            let room = |s: f32| w.resource::<hearth_physics::Physics>().is_none_or(|f| f.ray(p.at + Vec3::Z * 0.9, left * s, 1.5, Some(p.walker)).is_none());
            let q = p.at + left * if room(1.0) || !room(-1.0) { 1.05 } else { -1.05 };
            let z = p.place.stand(q);
            p.ride.from = (q.truncate().extend(if (z - p.at.z).abs() < 1.2 { z } else { p.at.z }), p.yaw);
            p.ride.off = true;
        }
    }
    // her boat: bought or fetched to the quay; and under way
    let (ask_ahead, ask_left) = (my, -mx);
    let mut paid = 0;
    if let Some(b) = boat.as_mut().filter(|_| p.place.country().is_some() && p.inside.is_none()) {
        let (water, solid) = round(&p, w);
        let round = crate::skiff::Round { water: &water, solid: &solid };
        if std::mem::take(&mut b.wanted) {
            if let Some((at, yaw)) = p.dock().map(|d| (d.at, d.yaw + std::f32::consts::FRAC_PI_2)).and_then(|(at, yaw)| crate::skiff::Skiff::berth(at, yaw, &round)) {
                if !b.hers() { paid = crate::skiff::PRICE }
                b.lay(at, yaw);
            } else {
                eprintln!("no room for a boat at the quay");
            }
        }
        if b.at.is_some_and(|q| q.truncate().distance(p.at.truncate()) < 700.0) {
            b.step(dt, crate::skiff::Helm { ahead: ask_ahead, left: ask_left, fast: sprint }, p.sea.ocean.wind, &round);
        }
    }
    p.purse = p.purse.saturating_sub(paid);
    if let Some(b) = boat.as_mut().filter(|b| b.aboard) {
        (mx, my) = (0.0, 0.0);
        // over the world's edge that way there's another square, or nothing but ocean
        let half = p.place.country().map_or(crate::planet::HALF, |g| g.land.f.half) - 70.0;
        if let Some(at) = b.at.as_mut() {
            let (x, y) = (at.x as f64 / crate::FT, at.y as f64 / crate::FT);
            let on = std::env::var("PLAY").is_ok() && p.trip.goes_on(x + x.signum() * 30.0, y + y.signum() * 30.0, true);
            if x.abs().max(y.abs()) > half && !on {
                (at.x, at.y) = ((x.clamp(-half, half) * crate::FT) as f32, (y.clamp(-half, half) * crate::FT) as f32);
                b.speed = b.speed.min(0.4);
                b.edge = 0.0;
            }
        }
        b.on = (b.on + dt / crate::skiff::LEAP * if b.leaving { -1.0 } else { 1.0 }).min(1.0);
        if b.leaving && b.on <= 0.0 {
            (b.aboard, b.leaving, b.on) = (false, false, 0.0);
            b.keep();
            (p.at, p.yaw, p.speed) = (b.from.0, b.from.1, 0.0);
            put = Some(p.at);
            p.hero.riding = None;
            boats = false;
        }
        // the waves its bow throws, and spray at a good speed
        if let Some(at) = b.at {
            let way = Vec3::new(b.yaw.cos(), b.yaw.sin(), 0.0);
            let left = Vec3::new(-way.y, way.x, 0.0);
            p.swim.wake.follow(at.truncate());
            for (along, r) in [(2.3, 0.45), (0.8, 0.85), (-1.2, 0.85), (-2.8, 0.55)] {
                p.swim.wake.push((at + way * along).truncate(), r, (way * b.speed).truncate() * 0.8, dt);
            }
            p.swim.stroke = (p.swim.stroke + b.speed.abs() * dt / 1.6).fract();
            if b.speed > 2.0 && p.swim.stroke < b.speed * dt / 1.6 {
                for s in [-1.0, 1.0] {
                    p.swim.splash(at + way * 2.7 + left * s * 0.35 + Vec3::Z * 0.10, (b.speed * 3.0) as usize, 0.5 + b.speed * 0.28, 0.5, left * s * 0.9 + way * b.speed * 0.5);
                }
            }
        }
    }
    if whistle && !p.busy() && !boats {
        let back = w.query::<Orbit>().next().map(|(_, o)| o.yaw.to_radians()).map_or(Vec3::X, |a| Vec3::new(a.sin(), -a.cos(), 0.0));
        if let Some(g) = p.place.country() {
            p.herd.whistle(p.at, back, g);
        }
    }
    if p.herd.ridden.is_some() {
        p.ride.on += dt / MOUNTS * if p.ride.off { -1.0 } else { 1.0 };
        if p.ride.off && p.ride.on <= 0.0 {
            p.herd.leave();
            (p.at, p.yaw, p.speed) = (p.ride.from.0, p.ride.from.1, 0.0);
            put = Some(p.at);
            p.ride = Ride::default();
            p.hero.riding = None;
        }
        p.ride.on = p.ride.on.min(1.0);
    }
    if let Some(at) = put {
        if let Some(t) = w.get_mut::<Transform>(p.walker) {
            t.translation = at + Vec3::Z * (TALL + 0.05);
        }
    }
    let rides = p.herd.ridden.is_some();
    if let Some(b) = boat.as_mut() {
        let cams: Vec<Entity> = w.query::<Orbit>().map(|(e, _)| e).collect();
        for c in cams {
            if let Some(o) = w.get_mut::<Orbit>(c) {
                if boats && b.was_far == 0.0 {
                    b.was_far = o.distance;
                    (o.distance, o.max_distance) = (8.6, 16.0);
                } else if !boats && b.was_far > 0.0 {
                    (o.distance, o.max_distance) = (b.was_far.min(5.0), 9.0);
                    b.was_far = 0.0;
                }
                // (it comes round with the boat)
                if boats && !p.busy() { o.yaw += (b.turning * dt).to_degrees() }
            }
        }
    }
    // (a wave never rolls over the camera: it goes up ahead of one, and comes down slowly after)
    if let Some(b) = boat.as_mut() {
        let need = if boats {
            let (water, _) = round(&p, w);
            hearth_game::cameras::final_camera(w).map_or(0.0, |c| {
                let e = c.eye;
                let over = [Vec3::ZERO, Vec3::X * 2.5, Vec3::NEG_X * 2.5, Vec3::Y * 2.5, Vec3::NEG_Y * 2.5].iter().filter_map(|d| water(e.x + d.x, e.y + d.y)).map(|q| q.0).fold(f32::MIN, f32::max);
                (over + 1.1 - (e.z - b.lifted)).clamp(0.0, 7.0)
            })
        } else { 0.0 };
        b.lifted += (need - b.lifted) * (1.0 - (-dt * if need > b.lifted { 7.0 } else { 0.9 }).exp());
    }
    // where she sits in it, or partway there
    let sat = boat.as_ref().filter(|b| b.aboard).map(|b| {
        let k = b.on * b.on * (3.0 - 2.0 * b.on);
        let sits = b.bench() - Vec3::Z * (p.hero.hips_high() - 0.08);
        let round = (b.yaw - b.from.1 + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
        (b.from.0.lerp(sits, k) + Vec3::Z * (k * std::f32::consts::PI).sin() * 0.55, b.from.1 + round * k, k)
    });
    if let Some((at, yaw, k)) = sat {
        (p.at, p.yaw, p.speed) = (at, yaw, 0.0);
        p.hero.riding = Some(hearth_game::creator::Astride { on: k, lean: 0.06, reins: 0.0, bench: true });
        if let Some(t) = w.get_mut::<Transform>(p.walker) {
            t.translation = at + Vec3::Z * TALL;
        }
    }
    // (from the saddle everything's farther off)
    let cams: Vec<Entity> = w.query::<Orbit>().map(|(e, _)| e).collect();
    for c in cams {
        if let Some(o) = w.get_mut::<Orbit>(c) {
            if !rides && p.ride.was_far == 0.0 && put.is_some() && o.distance > 5.0 {
                o.distance = 3.9;
            }
            if rides && p.ride.was_far == 0.0 {
                p.ride.was_far = o.distance;
                o.distance = o.distance.max(6.2);
            }
        }
    }
    let act = p.hero.acting.as_mut().unwrap();
    // (she stands ready while anything's after her, and a while after)
    act.ready = p.folk.horde.bars().next().is_some() || p.fight.hurt < 4.0;
    let (striking, free, aiming) = (act.striking(), act.free(), act.aiming());
    // where she's asked to go, as the camera looks
    let cam_yaw = w.query::<Orbit>().next().map(|(_, o)| o.yaw.to_radians()).unwrap_or(0.0);
    let push = (mx * mx + my * my).sqrt().min(1.0);
    let ahead = Vec3::new(-cam_yaw.sin(), cam_yaw.cos(), 0.0);
    let right = Vec3::new(cam_yaw.cos(), cam_yaw.sin(), 0.0);
    let dir = (ahead * my + right * mx).normalize_or_zero();
    let dir = p.heads.map_or(dir, |a| Vec3::new(a.cos(), a.sin(), 0.0) * dir.length());
    let (walk, run) = p.hero.speeds();
    // (a stroke is slower than a stride)
    let (walk, run) = if p.swim.on { (0.9, 1.6) } else { (walk, run) };
    let [step, trot, gallop] = p.herd.ridden.map(|k| p.herd.at(k).1.speeds()).unwrap_or_default();
    // (a horse walks, trots or gallops)
    let (walk, run) = if !rides { (walk, run) } else if p.swim.on { (1.4, 1.9) } else { (step, trot * 1.15) };
    // (running flat out and dodging take breath; spent, she only runs till she has a third of it back)
    p.vigor.1 += dt;
    let all = p.sum();
    p.vigor.2 = p.vigor.0 <= 0.01 || p.vigor.2 && p.vigor.0 < 0.34;
    let sprint = sprint && (rides || !p.vigor.2);
    if sprint && !rides && !boats && push >= 0.55 && p.speed > 1.0 {
        (p.vigor.0, p.vigor.1) = ((p.vigor.0 - dt * 0.075).max(0.0), 0.0);
    } else if p.vigor.1 > 0.7 {
        p.vigor.0 = (p.vigor.0 + dt * 0.22 * p.kit.breath() * all.breath).min(1.0);
    }
    let top = if push < 0.05 {
        0.0
    } else if slow || push < 0.55 {
        walk
    } else if sprint {
        if rides && !p.swim.on { gallop } else { run * 1.55 }
    } else {
        run
    };
    let top = if rides { if p.ride.on < 1.0 || p.ride.off { 0.0 } else { top } } else if free { top * p.kit.pace() * all.pace } else { 0.0 };
    p.speed += (top - p.speed) * (1.0 - (-dt * match (rides, top > p.speed) { (false, true) => 7.0, (false, false) => 11.0, (true, true) => 1.7, (true, false) => 2.6 }).exp());
    let before = p.yaw;
    // striking, she turns to whichever monster is nearest
    let foe = if aiming && !rides { p.folk.horde.nearest(p.at, p.yaw, 4.2) } else { None };
    if push >= 0.05 && (free || aiming || rides) && !(rides && p.ride.on < 1.0) || foe.is_some() {
        let dir = foe.map(|f| (f - p.at).truncate().extend(0.0)).unwrap_or(dir);
        let want = dir.y.atan2(dir.x);
        let off = (want - p.yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
        if rides {
            // (at a gallop it takes a wide turn; standing it steps round)
            let quick = 3.0 / (1.0 + p.speed * 0.10) * dt;
            p.yaw += (off * (1.0 - (-dt * 6.0).exp())).clamp(-quick, quick);
            p.speed *= 1.0 - (off.abs() - 0.8).max(0.0) * 0.9 * dt;
        } else {
            p.yaw += off * (1.0 - (-dt * 10.0).exp());
        }
    }
    let turn = (p.yaw - before) / dt;
    let going = Vec3::new(p.yaw.cos(), p.yaw.sin(), 0.0) * p.speed;
    let going = if p.speed > 0.05 { p.folk.round(p.at, going) } else { going };
    // a dodge: a roll the way she's going, nothing touching her meanwhile
    if dodge && !rides && !p.busy() && p.fight.down.is_none() && p.hero.acting.as_mut().unwrap().dodge() {
        (p.vigor.0, p.vigor.1) = ((p.vigor.0 - 0.20).max(0.0), 0.0);
        if push >= 0.05 { p.yaw = dir.y.atan2(dir.x) }
    }
    // out of her own steps, it's her steps that carry her (held back from walking into what she's striking)
    let d = if rides { Vec3::ZERO } else { p.hero.acting.as_ref().unwrap().drive };
    // (a wall or a drop in front of its nose stops a horse)
    let blocked = rides && p.speed > 0.4 && w.resource::<hearth_physics::Physics>().is_some_and(|f| f.ray(p.at + Vec3::Z * 1.25, Vec3::new(p.yaw.cos(), p.yaw.sin(), 0.0), 1.45 + p.speed * 0.10, Some(p.walker)).is_some());
    if blocked { p.speed *= (-dt * 14.0).exp(); }
    let going = if blocked { going * 0.0 } else { going };
    let (ahead_of, left_of) = (Vec3::new(p.yaw.cos(), p.yaw.sin(), 0.0), Vec3::new(-p.yaw.sin(), p.yaw.cos(), 0.0));
    let held = if striking && p.folk.horde.touching(p.at, p.yaw) { 0.0 } else { 1.0 };
    let going = going + (ahead_of * d.z * if d.z > 0.0 { held } else { 1.0 } + left_of * d.x) * if p.fight.hold > 0.0 { 0.0 } else { 1.0 } + p.fight.push;
    let going = going + if p.fight.down.is_none() { ((p.folk.horde.push_out(p.at) + p.herd.push_out(p.at)) * 11.0).clamp_length_max(5.5) } else { Vec3::ZERO };
    // Water: she wades in, and swims where it's over her chest. (Molten rock stops her.)
    let next = p.at + going * 0.25;
    let hot = p.place.molten(next) && p.place.water(next).is_none_or(|l| l > p.place.stand(next) - 0.3);
    let feet_now = w.get::<Transform>(p.walker).map(|t| t.translation).unwrap_or(p.at) - Vec3::Z * TALL;
    let clock = w.resource::<Time>().map_or(0.0, |t| t.elapsed as f32);
    let top = if boats || p.place.molten(feet_now) { None } else { p.place.water(feet_now) };
    // (the sea lifts and lowers her)
    let top = top.map(|t| if p.place.at_sea(feet_now) { t + p.sea.rise(feet_now.x, feet_now.y, clock) } else { t });
    let under = top.map_or(-9.0, |t| t - feet_now.z);
    if std::env::var_os("SEA_SAYS").is_some() && p.frames % 60 == 0 {
        eprintln!("{:.0} {:.0}: feet {:.2}, ground {:.2}, water {:?}, sea {}, rise {:.2}, height {:.2}, open {:.2}", feet_now.x / FT as f32, feet_now.y / FT as f32, feet_now.z, p.place.stand(feet_now), p.place.water(feet_now), p.place.at_sea(feet_now), p.sea.rise(feet_now.x, feet_now.y, clock), p.sea.ocean.height, p.sea.ocean.open);
    }
    let fell = w.get::<Walker>(p.walker).map_or(0.0, |k| k.fall);
    let was_under = p.swim.under;
    let sw = &mut p.swim;
    sw.top = if boats { boat.as_ref().and_then(|b| b.at).map(|q| q.z) } else { top.filter(|_| under > -3.0) };
    sw.on = sw.leap <= 0.0 && under > if sw.on { SHALLOW } else { DEEP } + if rides { 0.05 } else { 0.0 };
    let on = sw.on;
    if let Some(t) = sw.top.filter(|_| !boats) {
        let here = p.at.truncate();
        sw.wake.follow(here);
        // in with a splash, the harder she falls
        if was_under < 0.12 && under >= 0.12 && fell < -2.2 {
            let hard = -fell;
            sw.wake.drop_in(here, 0.42, (hard * 0.55).min(4.5));
            sw.splash(here.extend(t), (hard * 14.0) as usize, hard * 0.62, hard * 0.34, Vec3::ZERO);
        }
        let speed = p.speed;
        let ahead_of = Vec3::new(p.yaw.cos(), p.yaw.sin(), 0.0);
        if on {
            sw.wake.push(here + ahead_of.truncate() * 0.35, 0.34, (ahead_of * speed).truncate(), dt);
            // each arm goes in ahead of her, one side then the other; her feet churn behind
            let now = p.hero.acting.as_ref().unwrap().stroke();
            let half = |v: f32| (v * 2.0) as i32;
            // (a horse's legs churn under it)
            let now = if rides { (sw.stroke + dt * 1.1).fract() } else { now };
            if speed > 0.6 && half(now) != half(sw.stroke) {
                let left = Vec3::new(-ahead_of.y, ahead_of.x, 0.0) * if half(now) == 0 { 0.34 } else { -0.34 };
                let hand = here.extend(t) + ahead_of * 0.95 + left;
                sw.wake.drop_in(hand.truncate(), 0.20, 1.0 + speed * 0.35);
                sw.splash(hand, 5 + (speed * 4.0) as usize, 1.1 + speed * 0.4, 0.7, ahead_of * 0.5);
                let kick = here.extend(t) - ahead_of * 0.75 - left * 0.4;
                sw.wake.drop_in(kick.truncate(), 0.24, 0.9 + speed * 0.5);
                sw.splash(kick, 4 + (speed * 7.0) as usize, 0.9 + speed * 0.75, 0.6, -ahead_of * 0.7);
            }
            // treading water: soft rings, now and then
            if speed <= 0.6 && half(now * 0.5) != half(sw.stroke * 0.5) || speed <= 0.6 && (sw.wake.still() || sw.seed == 0) {
                sw.seed += 1;
                sw.wake.drop_in(here, 0.30, 0.6);
            }
            sw.stroke = now;
        } else if under > 0.08 && under < DEEP + 0.2 && speed > 0.3 {
            // wading: a wake from her legs, drops at a run
            sw.wake.push(here, 0.24, (ahead_of * speed).truncate(), dt);
            sw.stroke = (sw.stroke + speed * dt / 1.1).fract();
            if (sw.stroke * 2.0) as i32 != ((sw.stroke - speed * dt / 1.1).rem_euclid(1.0) * 2.0) as i32 {
                sw.wake.drop_in(here + ahead_of.truncate() * 0.2, 0.16, 0.3 + speed * 0.22);
                sw.splash((here + ahead_of.truncate() * 0.2).extend(t), (speed * 5.0) as usize, 0.7 + speed * 0.5, 0.5 + speed * 0.15, ahead_of * speed * 0.35);
            }
        }
    }
    p.swim.under = under;
    p.swim.step(dt);
    p.hero.acting.as_mut().unwrap().swims = on && !rides;
    let bob = (w.resource::<Time>().map(|t| t.elapsed as f32).unwrap_or(0.0) * 1.7).sin() * 0.035;
    if let Some(k) = w.get_mut::<Walker>(p.walker) {
        k.wish = if hot || boats { Vec3::ZERO } else { going };
        if boats {
            (k.fall, k.gravity) = (0.0, 0.0);
        } else if on {
            // held up by the water: down in and up again as she falls into it, then floating
            let want = (top.unwrap_or(0.0) - if rides { HORSE_FLOATS } else { FLOATS } + bob - feet_now.z) * 5.0;
            k.gravity = 0.0;
            k.fall += (want.clamp(-2.2, 3.2) - k.fall) * (1.0 - (-dt * 7.0).exp());
            // springing up out of it, onto a bank or a quay
            if jump && !p.busy() {
                (k.fall, k.gravity) = (5.6, 20.0);
                p.swim.leap = 0.55;
                let at = p.at.truncate().extend(top.unwrap_or(p.at.z));
                p.swim.wake.drop_in(at.truncate(), 0.4, -1.6);
                p.swim.splash(at, 34, 2.6, 1.1, Vec3::ZERO);
            }
        } else {
            k.gravity = 20.0;
            k.jump |= jump && !p.busy();
        }
    }
    if let Place::Country(g) = &p.place {
        p.footing.follow(w, feet_now, g, false);
    }
    let mut feet = w.get::<Transform>(p.walker).map(|t| t.translation).unwrap_or(p.at) - Vec3::Z * TALL;
    let floor = if feet.z < p.at.z - 3.5 || p.place.country().is_some() { p.place.stand(if p.place.country().is_some() { feet } else { p.at }) } else { f32::MIN };
    // fallen through the world somehow: back on top of it
    if feet.z < floor - 4.0 {
        feet.z = floor + 0.2;
        if let Some(t) = w.get_mut::<Transform>(p.walker) {
            t.translation = feet + Vec3::Z * TALL;
        }
        if let Some(k) = w.get_mut::<Walker>(p.walker) {
            k.fall = 0.0;
        }
    }
    let was_grounded = w.get::<Walker>(p.walker).is_some_and(|k| k.grounded);
    let grounded = was_grounded;
    // drawn between physics' steps: carried on at the speed she's really going, eased to where she really is
    // over the square's edge: on into the one beside it
    let (fx, fy) = (feet.x as f64 / crate::FT, feet.y as f64 / crate::FT);
    if fx.abs().max(fy.abs()) > crate::planet::HALF - 55.0 && p.trip.goes_on(fx, fy, boats) && std::env::var("PLAY").is_ok() {
        // (well over, so it's the square beside she comes out in)
        let over = |v: f64| if v.abs() > crate::planet::HALF - 60.0 { v.signum() * (crate::planet::HALF + 95.0) } else { v };
        p.trip.go(over(fx), over(fy), p.yaw, if boats { Some(crate::skiff::MARK) } else { p.herd.mark() }, p.fight.health, p.purse);
    }
    let was = p.at;
    let ease = 1.0 - (-dt * 22.0).exp();
    p.at.x += (feet.x - p.at.x) * ease;
    p.at.y += (feet.y - p.at.y) * ease;
    p.at.z += (feet.z - p.at.z) * (1.0 - (-dt * if grounded { 16.0 } else { 40.0 }).exp());
    let moved = ((p.at - was).truncate().length() / dt).min(12.0);
    if let Some(s) = sat.filter(|_| boats) { p.at = s.0 }
    let on_foot = p.at;
    p.rose.1 += dt;
    p.life.2 += dt;
    if p.life.0.crowns != Some(p.purse) { (p.life.0.crowns, p.life.1) = (Some(p.purse), true) }
    // (only a real game is kept)
    if p.life.1 && p.life.2 > 3.0 && std::env::var("PLAY").is_ok() && std::env::var("PLAY_TEST").is_err() {
        p.life.0.keep();
        (p.life.1, p.life.2) = (false, 0.0);
    }
    if let Place::Country(g) = &p.place { if p.inside.is_none() { p.chart.follow(p.at, g) } }
    p.fight.step(dt);
    // what's come over her: a potion mends, fire and poison hurt
    if !p.busy() {
        let more = (p.kit.step(dt, p.swim.on) + if p.fight.down.is_none() { all.heals * dt } else { 0.0 }) * WHOLE;
        if p.fight.down.is_none() {
            p.fight.health = (p.fight.health + more).min(WHOLE);
            if p.fight.health <= 0.0 {
                p.fight.health = 0.0;
                p.fight.down = Some(0.0);
                p.hero.acting.as_mut().unwrap().fall();
            }
        }
    }
    {
        let up = if p.kit.lit && !boats && p.herd.ridden.is_none() && p.fight.down.is_none() && !p.hero.acting.as_ref().unwrap().striking() { 1.0 } else { 0.0 };
        p.hero.carries += (up - p.hero.carries) * (1.0 - (-dt * 9.0).exp());
    }
    p.fight.hold -= dt;
    let slow = if p.fight.hold > 0.0 { 0.06 } else { 1.0 };
    // on its back: she's where the saddle is, or partway there
    let (mut hero_at, mut hero_yaw) = (p.at, p.yaw);
    if rides {
        p.herd.steer(on_foot, p.yaw, moved, on, jump && grounded && !p.busy() && p.ride.on >= 1.0, grounded, p.place.country().expect("horses stay above"), dt);
        let (c, b) = p.herd.at(p.herd.ridden.unwrap());
        if let Some((seat, lean)) = c.saddle(b) {
            let k = p.ride.on;
            let k = k * k * (3.0 - 2.0 * k);
            let sits = seat - Vec3::Z * (p.hero.hips_high() - 0.09);
            hero_at = p.ride.from.0.lerp(sits, k) + Vec3::Z * (k * std::f32::consts::PI).sin() * 0.62;
            let round = (p.yaw - p.ride.from.1 + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
            hero_yaw = p.ride.from.1 + round * k;
            // (she keeps upright while it tips under her, and leans in at a gallop)
            let lean = lean * 0.45 + (p.speed / 10.5).min(1.0) * 0.16;
            let hands = if striking { 0.0 } else { 1.0 };
            let was = p.hero.riding.map_or(1.0, |r| r.reins);
            p.hero.riding = Some(hearth_game::creator::Astride { on: k, lean, reins: was + (hands - was) * (1.0 - (-dt * 12.0).exp()), bench: false });
        }
    }
    p.hero.step(dt * slow, if grounded || p.swim.on { moved } else { moved * 0.35 }, turn.clamp(-6.0, 6.0));
    // (turning round in a whirl, up in a leap)
    if !rides && !boats {
        let a = p.hero.acting.as_ref().unwrap();
        hero_yaw -= a.spin;
        hero_at.z += a.lift;
    }
    if let Some(t) = w.get_mut::<Transform>(p.seen) {
        // the camera looks past her shoulder
        t.translation = p.at + right * if p.heads.is_some() { 0.0 } else { 0.42 } + Vec3::Z * (0.85 * p.ride.on + boat.as_ref().map_or(0.0, |b| b.lifted));
    }
    if let Some((guard, tip)) = p.hero.blade(hero_at, hero_yaw) {
        if p.hero.acting.as_ref().unwrap().cutting() && slow > 0.5 {
            p.fight.trail.push((guard, tip, 0.0));
        }
    }
    let now = w.resource::<Time>().map(|t| t.elapsed as f32).unwrap_or(0.0);
    let landed = p.hero.acting.as_mut().unwrap().landed();
    let mut dying: Option<(String, Vec3)> = None;
    if let Some(k) = landed {
        p.fight.heard.push((now, if k == 2 { "great swing" } else { "swing" }));
        let own = k.checked_sub(hearth_game::moves::BLOWS);
        let (reach, half, harm) = own.map_or_else(|| BLOWS[k], |s| { let s = &crate::arms::SKILL[s]; (s.reach, s.half, s.harm) });
        let k = match own { Some(s) => if s >= 2 { 2 } else { 1 }, None => k };
        if own == Some(3) { p.fight.ring(from_ground(p.at), reach) }
        let harm = harm * (1.0 + 0.03 * (p.life.0.level() - 1) as f32) * all.harm;
        // (what's in her hand: how far it reaches, and what the great ones do)
        let (reach, gift) = ((reach + p.holds().map_or(-0.6, |t| t.reach())).max(1.2), p.gift());
        use crate::things::Gift;
        let harm = harm * if gift == Some(Gift::Cornered) { 1.0 + 0.5 * (1.0 - p.fight.health / WHOLE) } else { 1.0 };
        let harm = harm * if gift == Some(Gift::Keen) && p.pack.hits % 6 == 5 { 2.0 } else { 1.0 };
        let harm = harm * if p.has_on("charm-turnip") && crate::people::rnd(p.frames as usize, 61) < 0.05 { 10.0 } else { 1.0 };
        let from = p.at;
        // (from the saddle: to either side, and harder the faster she's going)
        let (reach, half, harm) = if rides { (reach + 0.9, 2.3, (harm * (1.0 + p.speed * 0.08)).round()) } else { (reach, half, harm) };
        let mut struck = p.folk.horde.strike(from, p.yaw, reach, half, harm, p.edge);
        struck.extend(p.herd.strike(from, p.yaw, reach, half, harm));
        if !struck.is_empty() {
            p.pack.hits += 1;
            if gift == Some(Gift::Bursts) && k == 2 && own.is_none() {
                p.fight.ring(from_ground(from + Vec3::new(p.yaw.cos(), p.yaw.sin(), 0.0) * 1.2), 3.2);
                struck.extend(p.folk.horde.strike(from, p.yaw, 3.4, std::f32::consts::PI, harm * 0.45, p.edge));
            }
            if gift == Some(Gift::Drinks) { p.fight.health = (p.fight.health + 1.6 * struck.len() as f32).min(WHOLE) }
            if gift == Some(Gift::Wind) && struck.iter().any(|b| b.fell) { p.vigor.0 = (p.vigor.0 + 0.4).min(1.0) }
        }
        for b in struck {
            p.fight.hold = if k == 2 || b.fell { 0.10 } else { 0.055 };
            p.fight.burst(b.at, from, if b.fell { 46 } else { 20 }, if k == 2 { 7.5 } else { 5.0 });
            p.fight.numbers.push((b.at, b.harm, 0.0, if b.worst { Told::Worst } else { Told::Harm }));
            p.fight.beaten += b.fell as u32;
            if b.fell {
                p.learn(crate::hud::teaches(b.stage));
                p.fell(&b.name);
                // (now and then it had something on it)
                let luck = crate::people::rnd(p.frames as usize + p.fight.beaten as usize * 31, 93);
                if luck < 0.22 { p.gain(crate::things::find(p.frames as u32 ^ (p.fight.beaten << 9), (b.stage as f32 / 16.0).min(1.0))) } else if luck < 0.32 { p.gain(crate::things::Thing::new("bread", 0)) }
                p.shouts.fallen += 1;
                // (some have a last word)
                if crate::people::rnd(p.frames as usize, 91) < 0.6 && p.shouts.now.as_ref().is_none_or(|s| s.2 > 1.0) { dying = Some((b.name.clone(), b.at)) }
            }
            p.fight.heard.push((now, if b.fell { "fell" } else if k == 2 { "great hit" } else { "hit" }));
        }
    }
    let mut bites = std::mem::take(&mut p.folk.horde.bites);
    bites.append(&mut p.herd.bites);
    for b in bites {
        if p.hero.acting.as_ref().unwrap().safe() || p.fight.down.is_some() || p.fight.hurt < 0.45 {
            continue;
        }
        let harm = (b.harm * crate::things::through(all.defense)).round().max(1.0);
        p.fight.health -= harm;
        p.fight.hurt = 0.0;
        p.fight.heard.push((now, "bitten"));
        // a flinch, or knocked right over by the great ones (never over and over)
        let hard = harm >= 17.0 && p.fight.floored > 9.0 && !rides;
        if rides { p.herd.startle(); }
        if hard { p.fight.floored = 0.0 }
        if hard || !striking && !rides { p.hero.acting.as_mut().unwrap().hit(hard); }
        let to = b.from - p.at;
        if hard { p.yaw = to.y.atan2(to.x) }
        p.fight.push = (p.at - b.from).truncate().normalize_or_zero().extend(0.0) * if hard { 0.0 } else { 2.2 };
        p.fight.numbers.push((p.at + Vec3::Z * 1.5, harm, 0.0, Told::Hers));
        // (one blow in three or so leaves something behind)
        if let Some(ill) = b.brings.filter(|_| crate::people::rnd(p.frames as usize, 77) < 0.36) { p.kit.struck(ill) }
        p.fight.burst(p.at + Vec3::Z * 1.1, b.from, 10, 3.5);
        if p.fight.health <= 0.0 {
            p.fight.health = 0.0;
            p.fight.down = Some(0.0);
            p.hero.acting.as_mut().unwrap().fall();
        }
    }
    // what they shout: a taunt as it begins, orders, a cry for help when few are left, a last word; and crowing over her
    p.shouts.wait -= dt;
    if let Some(s) = &mut p.shouts.now { s.2 += dt }
    p.shouts.now.take_if(|s| s.2 > 1.4 + s.1.len() as f32 * 0.055);
    let foes: Vec<(usize, String, Vec3)> = p.folk.horde.fighting(p.at, 24.0).into_iter().filter(|f| p.talk.speaks(f.1)).map(|(k, n, q)| (k, n.to_string(), q)).collect();
    p.shouts.calm = if foes.is_empty() { p.shouts.calm + dt } else { 0.0 };
    if p.shouts.calm > 6.0 { (p.shouts.fallen, p.shouts.wait) = (0, 0.0) }
    let roll = |s: u64| crate::people::rnd(p.frames as usize, 400 + s);
    let lost = p.fight.down.is_some_and(|t| t > 0.8 && t - dt <= 0.8);
    let shout = if let Some((name, at)) = dying.filter(|d| p.talk.speaks(&d.0)) {
        Some((name, "dying", 1usize, at, Err(at)))
    } else if let Some((k, name, at)) = foes.get((roll(1) * foes.len() as f32) as usize).filter(|_| lost || p.shouts.wait <= 0.0 && p.fight.down.is_none() && p.talks.is_none()).cloned() {
        let about = if lost { "win" } else if p.shouts.fallen >= 3 && foes.len() <= 2 { "help" } else if p.shouts.calm == 0.0 && p.shouts.fallen == 0 && p.shouts.now.is_none() && roll(2) < 0.7 || foes.len() < 2 { "taunt" } else { "order" };
        Some((name, about, k, at, Ok(k)))
    } else { None };
    if let Some((name, about, which, at, whose)) = shout {
        p.shouts.n += 1;
        if let Some((says, take)) = p.talk.shout(&name, about, which, p.shouts.n) {
            if std::env::var("PLAY_TEST").is_ok() { eprintln!("shout {now:.1}: {name}, {about}: {says} ({})", take.as_ref().map_or("no take".into(), |t| t.file.display().to_string())) }
            if let Some(t) = take { hearth_audio::events::play_later(w, &format!("from:34:{:.3}:{}", t.pitch, t.file.display()), at) }
            p.shouts.now = Some((whose, says, 0.0));
        }
        p.shouts.wait = 4.5 + 5.0 * crate::people::rnd(p.frames as usize, 403);
    }
    let (mut skinned, mut still) = p.hero.parts(hero_at, hero_yaw);
    // (her blade's put by while she sails)
    if boats {
        still.clear();
    }
    // (what's in her hands is drawn by itself, so it can be changed)
    // (filmed, everyone holds their own)
    if boats || p.heads.is_none() && (p.pack.hands[0].1.is_some() || !p.life.0.bag.iter().any(|t| t.on && t.design == crate::things::FIRST_BLADE)) {
        let mut held = p.hero.part_names().map(|(_, n)| n.starts_with("held_"));
        skinned.retain(|_| !held.next().unwrap_or(false));
    }
    if !boats {
        if let Some(h) = p.pack.hands[0].1.as_ref().filter(|_| p.heads.is_none()) { if let Some(at) = p.hero.in_hand(hero_at, hero_yaw, h.grip) { h.draw(at, &mut still) } }
    }
    if let Some(h) = &p.pack.hands[1].1 { if let Some(at) = p.hero.on_arm(hero_at, hero_yaw) { h.draw(at, &mut still) } }
    if let Some(b) = boat.as_ref().filter(|_| p.inside.is_none()) {
        b.draw(w.resource::<Time>().map(|t| t.elapsed as f32).unwrap_or(0.0), &mut still);
    }
    // the torch in her other hand
    let flame = p.hero.left_hand(hero_at, hero_yaw).filter(|_| p.kit.lit && !boats && p.fight.down.is_none()).map(|hand| {
        let lean = (Vec3::Z + Vec3::new(hero_yaw.cos(), hero_yaw.sin(), 0.0) * 0.22).normalize();
        let turn = Quat::from_rotation_arc(Vec3::Z, lean);
        let part = |along: f32, wide: f32, long: f32| Mat4::from_scale_rotation_translation(Vec3::new(wide, wide, long), turn, hand + lean * along);
        if let Some([wood, head]) = p.torch {
            still.push(Object { mesh: wood.0, transform: part(0.10, 0.034, 0.52), material: wood.1 });
            still.push(Object { mesh: head.0, transform: part(0.38, 0.072, 0.12), material: head.1 });
        }
        hand + lean * 0.42
    });
    let day = if p.inside.is_some() || p.place.country().is_none() { 0.0 } else { ((p.trip.hour - 5.5).min(20.0 - p.trip.hour) / 1.5).clamp(0.0, 1.0) };
    let shines = flame.map(|f| crate::arms::Kit::light(f, w.resource::<Time>().map_or(0.0, |t| t.elapsed as f32), day));
    let eye = hearth_game::cameras::final_camera(w).map(|c| (c.eye, c.target)).unwrap_or((p.at, p.at + right));
    {
        let place = &p.place;
        p.folk.step(dt, Some(p.at).filter(|_| p.fight.down.is_none() && p.inside.is_none()), eye.0, &|q| place.stand(q) + 0.03);
    }
    if let Place::Country(g) = &p.place {
        let afoot = Some(p.at).filter(|_| p.fight.down.is_none() && !p.busy() && p.inside.is_none());
        p.herd.step(dt, afoot, eye.0, g, w.resource::<hearth_physics::Physics>());
        for (at, hard) in p.herd.splashes.drain(..) {
            p.swim.splash(at, (hard * 12.0) as usize, 1.6 * hard, 0.6, Vec3::ZERO);
        }
        // (a film of a fight: no horses walking through it)
        if std::env::var("CLEAN").is_err() || std::env::var("RIDE").is_ok() { p.herd.draw(eye.0, eye.1, &mut skinned) }
    }
    p.folk.draw(eye.0, eye.1, &mut skinned);
    p.folk.horde.draw(eye.0, eye.1, &mut skinned);
    // the Colossus: pacing, waiting, or away over the world with her in it
    if p.helm && !p.at_helm() {
        p.helm = false;
        steady(w, false);
    }
    let mut came = None;
    if let (Some(c), Place::Country(g)) = (&mut p.trip.colossus, &p.place) {
        let ground = |q: Vec3| g.stand(q.x as f64, q.y as f64);
        c.step(dt, p.at, p.inside.is_some() || p.knock.is_some(), &ground);
        came = c.travel(dt);
        if p.inside.is_none() {
            c.draw(&mut skinned);
        }
    }
    // a passage over: ashore where it was going
    if p.trip.passage.as_ref().is_some_and(|q| q.arrived()) {
        let q = p.trip.passage.take().unwrap();
        std::env::set_var("DOCK", q.craft.name());
        let to = q.ashore();
        p.trip.through(&to, p.fight.health, p.purse, [0.0, 0.0]);
    }
    if p.booking.is_some() && (p.dock().is_none() || p.inside.is_some()) {
        p.booking = None;
        steady(w, false);
    }
    if let Some(to) = came {
        std::env::set_var("ABOARD", "1");
        p.trip.through(&to, p.fight.health, p.purse, [0.0, 0.0]);
    }
    // the grass round her
    let (cx, cy) = ((p.at.x / PLOT).floor() as i32, (p.at.y / PLOT).floor() as i32);
    let mut wanted: Vec<(i32, Plot)> = Vec::new();
    for j in -PLOTS..=PLOTS {
        for i in -PLOTS..=PLOTS {
            let r = i * i + j * j;
            if r > PLOTS * PLOTS + 1 {
                continue;
            }
            let coarse = if r <= 2 { 0 } else if r <= 9 { 1 } else { 2 };
            wanted.push((r, (cx + i, cy + j, coarse)));
        }
    }
    wanted.sort();
    for (_, plot) in wanted.iter().filter(|_| p.place.country().is_some()) {
        let have = p.plots.get(&(plot.0, plot.1)).map(|k| k.0);
        // (grown finer than it needs to be is fine until it's far off)
        if have.is_none_or(|h| h > plot.2) && p.asked.len() < 24 && p.asked.insert(*plot) {
            let _ = p.ask.send(*plot);
        }
    }
    let gone: Vec<(i32, i32)> = p.plots.keys().copied().filter(|k| (k.0 - cx).pow(2) + (k.1 - cy).pow(2) > (PLOTS + 2).pow(2)).collect();
    let mut drop_meshes: Vec<MeshId> = gone.iter().filter_map(|k| p.plots.remove(k)).flat_map(|(_, o)| o.into_iter().map(|o| o.mesh)).collect();
    let mut fresh = Vec::new();
    while fresh.len() < 2 {
        let Ok((plot, meshes)) = p.grown.try_recv() else { break };
        p.asked.remove(&plot);
        fresh.push((plot, meshes));
    }
    for (_, o) in p.plots.values() {
        still.extend(o.iter().cloned());
    }
    let mut motes = Vec::new();
    if let Some(i) = &p.inside {
        i.draw(w.resource::<Time>().map(|t| t.elapsed as f32).unwrap_or(0.0), &mut still);
        if let Some(c) = p.trip.colossus.as_mut().filter(|_| i.town) {
            let (pace, sea) = c.going();
            if let Some(o) = &mut c.outside {
                o.draw(dt, i.place, pace, sea, &mut still, &mut skinned, &mut motes);
            }
        }
    }
    let burning = w.resource::<Time>().map(|t| t.elapsed as f32).unwrap_or(0.0);
    if let (Some(air), Place::Country(_)) = (&mut p.air, &p.place) {
        if let Some(s) = w.resource_mut::<WholeScene>() {
            let place = &p.place;
            air.step(dt, eye.0, &mut s.0, &|q| place.stand(q), &|q| place.water(q));
            p.sea.step(dt, air.wind.length(), eye.0, place.country().filter(|_| p.inside.is_none()).map(|g| &*g.land));
            // (no rain under the water)
            if p.inside.is_none() && place.water(eye.0).is_some_and(|t| eye.0.z < t + if place.at_sea(eye.0) { p.sea.rise(eye.0.x, eye.0.y, burning) } else { 0.0 }) {
                s.0.lines.clear();
            }
            for q in s.0.water.iter_mut().filter(|q| q.ocean.is_some()) {
                q.ocean = Some(p.sea.ocean);
            }
            if let (Some(i), Some(o), Some(q)) = (p.inside.as_ref().filter(|i| i.craft.is_some()), &mut p.outside, &p.trip.passage) {
                s.0.objects.clear();
                s.0.instanced.clear();
                if p.at.z < i.place.w_axis.z - 0.4 {
                    air.dry(&mut s.0);
                }
                o.draw(dt, burning, i.place, q, &p.sea.ocean, &mut s.0, &mut still, &mut motes);
            } else if p.inside.is_some() {
                air.shut_out(&mut s.0, p.inside.as_ref().is_some_and(|i| i.great), p.inside.as_ref().is_some_and(|i| i.town));
                if let (Some(c), true) = (&p.trip.colossus, p.inside.as_ref().is_some_and(|i| i.town)) {
                    crate::deep::light(&mut s.0, c.going().1);
                }
            }
        }
    }
    if let Some(b) = w.resource_mut::<WholeScene>().and_then(|s| s.0.particles.get_mut(p.fight.batch)) {
        b.particles.clear();
        if let Place::Country(g) = &p.place {
            burn(p.inside.as_ref().map_or(&g.fires, |i| &i.fires), eye.0, burning, &mut b.particles);
        }
        if let Some(at) = flame { burn(&[(at, 0.075, 0.30)], eye.0, burning, &mut b.particles) }
        p.folk.horde.shots(&mut still, &mut b.particles);
        b.particles.extend(p.fight.sparks.iter().map(|(at, _, t, size)| {
            let k = 1.0 - t / 0.45;
            Particle { position: *at, size: size * (0.4 + k), color: [7.0 * k, 4.2 * k * k, 1.4 * k * k, k], rotation: 0.0 }
        }));
    }
    if let Some(b) = w.resource_mut::<WholeScene>().and_then(|s| s.0.particles.get_mut(p.swim.batch)) {
        b.particles.clear();
        b.particles.extend(p.swim.drops.iter().map(|(at, _, t, size)| Particle { position: *at, size: *size, color: [0.93, 0.96, 1.0, 0.92 * (1.0 - (t - 1.5).max(0.0) * 2.0)], rotation: 0.0 }));
        b.particles.append(&mut motes);
    }
    if let Some(jobs) = w.resource_mut::<RendererJobs>() {
        // (put with the place's own lights, whichever those are just now)
        jobs.0.push(Box::new(move |w: &mut World, _: &mut Renderer| {
            let Some(s) = w.resource_mut::<WholeScene>() else { return };
            s.0.lights.retain(|l| l.range != crate::arms::TORCH_REACH);
            s.0.lights.extend(shines);
        }));
    }
    if let Some(m) = w.resource_mut::<MoreSkinned>() {
        m.0 = skinned;
    }
    if let Some(m) = w.resource_mut::<MoreObjects>() {
        m.0 = still;
    }
    // the trees and lamps nearest her
    if p.place.country().is_some() && p.inside.is_none() && p.picked.is_none_or(|q| q.distance(p.at) > 8.0) {
        p.picked = Some(p.at);
        if let Some(s) = w.resource_mut::<WholeScene>() {
            s.0.objects.truncate(p.things);
            (p.near_trees)(p.at, &mut s.0.objects);
            for b in &p.city {
                let off = (p.at.clamp(b.lo, b.hi) - p.at).length();
                let k = LEVELS.iter().rposition(|l| off >= l.0).unwrap_or(0);
                if let Some(mesh) = b.meshes[k] {
                    s.0.objects.push(Object { mesh, transform: Mat4::IDENTITY, material: b.material });
                }
            }
            let at = p.at;
            // (the nearest couple of hundred lamps, and only the buildings that stand near enough for each fineness)
            let off = |l: &hearth_render::PointLight| (l.position - at).length() - l.range;
            s.0.lights = p.lamps.iter().filter(|l| off(l) < 240.0).cloned().collect();
            s.0.lights.sort_by(|a, b| off(a).total_cmp(&off(b)));
            s.0.lights.truncate(220);
            if let Place::Country(g) = &p.place {
                s.0.instanced.truncate(p.copied);
                s.0.instanced.extend(g.homes.copies.iter().filter(|c| c.near(at, 26.0)).map(|c| c.drawn.clone()));
            }
        }
    }
    if p.kits_out() {
        if let Some(jobs) = w.resource_mut::<RendererJobs>() { jobs.0.push(Box::new(kit_out)) }
    }
    if p.knock.is_some() || !p.posed && p.frames > 40 && !boats {
        if let Some(jobs) = w.resource_mut::<RendererJobs>() {
            jobs.0.push(Box::new(through_the_door));
        }
    }
    if matches!(p.place, Place::Under(_)) {
        // the floor round her: its pieces come and go, and her own light goes with her
        let t = w.resource::<Time>().map(|t| t.elapsed as f32).unwrap_or(0.0);
        if let Some(jobs) = w.resource_mut::<RendererJobs>() {
            jobs.0.push(Box::new(move |w: &mut World, r: &mut Renderer| {
                let (Some(mut p), Some(mut s)) = (w.remove_resource::<Play>(), w.remove_resource::<WholeScene>()) else { return };
                if let Place::Under(b) = &mut p.place {
                    b.follow(w, r, p.at, false);
                    if b.changed || p.picked.is_none_or(|q| q.distance(p.at) > 6.0) {
                        p.picked = Some(p.at);
                        b.show(&mut s.0, p.things, p.at);
                        s.0.lights.insert(0, crate::below::Below::carried(p.at, p.yaw, t));
                    }
                    let l = crate::below::Below::carried(p.at, p.yaw, t);
                    if let Some(o) = s.0.objects.first_mut() {
                        o.transform = Mat4::from_translation(l.position);
                    }
                    if let Some(first) = s.0.lights.first_mut() {
                        *first = l;
                    }
                }
                w.insert_resource(s);
                w.insert_resource(p);
            }));
        }
    }
    if let Some(jobs) = w.resource_mut::<RendererJobs>() {
        jobs.0.push(Box::new(move |w: &mut World, r: &mut Renderer| {
            let Some(p) = w.resource_mut::<Play>() else { return };
            // (from where the whole ones were gathered: from anywhere else, somebody at the edge would be in both or neither)
            let mut crowd = Default::default();
            p.folk.crowd(r, eye.0, eye.1, &mut crowd);
            if let Some(s) = w.resource_mut::<WholeScene>() {
                s.0.crowds = crowd;
            }
            let Some(p) = w.resource_mut::<Play>() else { return };
            p.sea.upload(r);
            // (the ship's own water keeps its own map)
            let aboard = p.outside.is_some();
            // the waves she makes, on whatever water she's in
            let sw = &mut p.swim;
            let stirred = !sw.wake.still();
            if stirred {
                if sw.maps.is_none() {
                    let n = hearth_game::wake::N as u32;
                    sw.maps = r.add_live_data_texture(n, n).ok().zip(r.add_live_data_texture(n, n).ok());
                }
                sw.wake.pictures(&mut sw.pictures.0, &mut sw.pictures.1);
                if let Some((tilt, foam)) = sw.maps {
                    let _ = r.update_video_texture(tilt, &sw.pictures.0);
                    let _ = r.update_video_texture(foam, &sw.pictures.1);
                }
            }
            let (maps, middle, wide) = (sw.maps.filter(|_| stirred), sw.wake.center(), sw.wake.size());
            if let Some(s) = w.resource_mut::<WholeScene>().filter(|_| !aboard) {
                for q in &mut s.0.water {
                    let near = (q.center.x - middle.x).abs() < (q.size[0] + wide) / 2.0 && (q.center.y - middle.y).abs() < (q.size[1] + wide) / 2.0;
                    let on = maps.filter(|_| near);
                    (q.normal_map, q.foam_map, q.map_center, q.map_size) = (on.map(|m| m.0), on.map(|m| m.1), middle.into(), [wide, wide]);
                }
            }
            let Some(p) = w.resource_mut::<Play>() else { return };
            // the blade's trail, made afresh each frame
            drop_meshes.extend(p.fight.trail_mesh.take());
            let trail = p.fight.ribbon().and_then(|m| r.add_mesh(&m).ok());
            p.fight.trail_mesh = trail;
            let fade = p.fight.trail.last().map_or(0.0, |t| 1.0 - t.2 / TRAIL);
            for ((x, y, coarse), meshes) in fresh {
                let made: Vec<Object> = meshes.into_iter().filter_map(|(k, m)| r.add_mesh(&m).ok().map(|id| Object { mesh: id, transform: Mat4::IDENTITY, material: p.mats[k] })).collect();
                if let Some((_, old)) = p.plots.insert((x, y), (coarse, made)) {
                    drop_meshes.extend(old.into_iter().map(|o| o.mesh));
                }
            }
            if let (Some(mesh), Some(m)) = (trail, w.resource_mut::<MoreObjects>()) {
                m.0.push(Object { mesh, transform: Mat4::IDENTITY, material: Material { color: [0.75, 0.9, 1.0, 0.72 * fade], roughness: 1.0, emissive: [1.5, 2.1, 3.0], double_sided: true, no_shadow: true, ink: false, ..Material::default() } });
            }
            // (the pictures' list still has the old ones for this frame: they go after the new list is made)
            if !drop_meshes.is_empty() {
                if let Some(m) = w.resource_mut::<MoreObjects>() {
                    m.0.retain(|o| !drop_meshes.contains(&o.mesh));
                }
                for m in drop_meshes {
                    r.remove_mesh(m);
                }
            }
        }));
    }
    p.trip.boat = boat;
    w.insert_resource(p);
}

/// The water round about (its top with the waves on it, and the ground beneath), and what's solid, for a boat.
#[allow(clippy::type_complexity)]
fn round<'a>(p: &'a Play, w: &'a World) -> (impl Fn(f32, f32) -> Option<(f32, f32)> + 'a, impl Fn(Vec3, Vec3, f32) -> Option<f32> + 'a) {
    let clock = w.resource::<Time>().map_or(0.0, |t| t.elapsed as f32);
    let walker = p.walker;
    let water = move |x: f32, y: f32| {
        let g = p.place.country()?.stand(x as f64, y as f64);
        let q = Vec3::new(x, y, g);
        let top = p.place.water(q)?;
        Some((if p.place.at_sea(q) { top + p.sea.rise(x, y, clock) } else { top }, g))
    };
    let solid = move |from: Vec3, way: Vec3, far: f32| w.resource::<hearth_physics::Physics>()?.ray(from, way, far, Some(walker)).map(|h| h.1);
    (water, solid)
}

/// The mouse let go for choosing something, the camera held still meanwhile (or both back as they were).
fn steady(w: &mut World, on: bool) {
    if let Some(c) = w.resource_mut::<hearth_game::ui::Pointer>() {
        c.free = on;
    }
    let cams: Vec<Entity> = w.query::<Orbit>().map(|(e, _)| e).collect();
    for c in cams {
        if let Some(o) = w.get_mut::<Orbit>(c) {
            o.turn = if on { 0.0 } else { 1.0 };
        }
    }
}

/// The boat's compass: its bow always up, a gold needle to the nearest harbour, and how far that is.
fn compass_shown(ctx: &egui::Context, w: &World) {
    let Some(p) = w.resource::<Play>() else { return };
    let Some((b, middle)) = p.trip.boat.as_ref().filter(|b| b.aboard).zip(p.trip.place) else { return };
    let paint = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("compass")));
    let mid = egui::pos2(ctx.content_rect().center().x, 84.0);
    let r = 52.0;
    let (gold, pale) = (egui::Color32::from_rgb(255, 214, 110), egui::Color32::from_rgb(255, 244, 220));
    paint.circle(mid, r + 9.0, egui::Color32::from_rgba_unmultiplied(12, 22, 40, 190), egui::Stroke::new(3.0, egui::Color32::from_rgb(206, 160, 76)));
    // (which way on the dial something lies, by its bearing in the world)
    let dial = |bearing: f32, out: f32| { let a = bearing - b.yaw; mid + egui::vec2(-a.sin(), -a.cos()) * out };
    for k in 0..16 {
        let a = k as f32 * std::f32::consts::TAU / 16.0;
        paint.line_segment([dial(a, r + 4.0), dial(a, r + if k % 4 == 0 { -5.0 } else { -1.0 })], egui::Stroke::new(1.6, pale.gamma_multiply(0.7)));
    }
    for (k, l) in ["E", "N", "W", "S"].iter().enumerate() {
        paint.text(dial(k as f32 * std::f32::consts::FRAC_PI_2, r - 17.0), egui::Align2::CENTER_CENTER, l, egui::FontId::proportional(19.0), if *l == "N" { egui::Color32::from_rgb(255, 120, 100) } else { pale });
    }
    // the bow
    paint.add(egui::Shape::convex_polygon(vec![mid + egui::vec2(0.0, -r - 17.0), mid + egui::vec2(6.0, -r - 6.0), mid + egui::vec2(-6.0, -r - 6.0)], pale, egui::Stroke::NONE));
    let Some((name, miles, way)) = b.harbor(middle) else { return };
    let tip = dial(way as f32, r - 3.0);
    let side = (tip - mid).normalized().rot90() * 5.0;
    paint.add(egui::Shape::convex_polygon(vec![tip, mid + side, mid - side], gold, egui::Stroke::NONE));
    paint.circle_filled(mid, 5.0, gold);
    let far = if miles < 10.0 { format!("{miles:.1}") } else if miles < 1000.0 { format!("{miles:.0}") } else { format!("{},{:03}", miles as u32 / 1000, miles as u32 % 1000) };
    let says = paint.layout_no_wrap(format!("{name}, {far} miles"), egui::FontId::proportional(19.0), gold);
    let at = egui::pos2(mid.x - says.size().x / 2.0, mid.y + r + 15.0);
    paint.rect_filled(egui::Rect::from_min_size(at, says.size()).expand2(egui::vec2(10.0, 3.0)), 7.0, egui::Color32::from_black_alpha(130));
    paint.galley(at, says, gold);
}

/// A passage by ship or airship: where they go from here, how far and how long. Aboard: how it's getting on.
fn passages_shown(ctx: &egui::Context, w: &mut World) {
    use crate::voyage::{self, Craft, Passage};
    let Some(p) = w.resource::<Play>() else { return };
    if let Some(q) = p.trip.passage.as_ref().filter(|_| p.inside.as_ref().is_some_and(|i| i.craft.is_some())) {
        let says = q.says();
        egui::Area::new(egui::Id::new("passage")).anchor(egui::Align2::CENTER_TOP, [0.0, 22.0]).show(ctx, |ui| {
            egui::Frame::new().fill(egui::Color32::from_black_alpha(120)).corner_radius(8.0).inner_margin(egui::Margin::symmetric(20, 8)).show(ui, |ui| {
                ui.add(egui::Label::new(egui::RichText::new(says).size(20.0).color(egui::Color32::from_rgb(255, 240, 210))).extend());
            });
        });
        return;
    }
    let Some(craft) = p.booking else { return };
    let here = p.trip.file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let calls = voyage::calls(craft, &here, p.trip.place);
    let (mut chosen, mut shut, mut boat) = (None, false, false);
    egui::Area::new(egui::Id::new("booking")).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
        egui::Frame::popup(ui.style()).inner_margin(26.0).show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.heading(if craft == Craft::Ship { "A passage by ship" } else { "A passage by airship" });
                ui.label(if craft == Craft::Ship { "An hour at sea is an hour. She sails on while you're away." } else { "An hour goes by for every minute aloft. She flies on while you're away." });
                ui.add_space(10.0);
                if calls.is_empty() {
                    ui.label("Nothing sails from here just now.");
                }
            });
            // a boat of her own, or hers fetched here
            if let Some(b) = p.trip.boat.as_ref().filter(|_| craft == Craft::Ship) {
                let near = p.dock().is_some_and(|d| b.at.is_some_and(|q| q.truncate().distance(d.at.truncate()) < 90.0));
                ui.vertical_centered(|ui| {
                    let (says, can) = if !b.hers() { (if p.purse < crate::skiff::PRICE { format!("A boat of your own: {} crowns (you have {})", crate::skiff::PRICE, p.purse) } else { format!("Buy a boat of your own: {} crowns", crate::skiff::PRICE) }, p.purse >= crate::skiff::PRICE) } else if near { ("Your boat lies here".to_string(), false) } else { ("Have your boat brought here".to_string(), true) };
                    boat = ui.add_enabled_ui(can, |ui| ui.add_sized([430.0, 34.0], egui::Button::new(says))).inner.clicked();
                });
                ui.add_space(10.0);
            }
            egui::ScrollArea::vertical().max_height(560.0).show(ui, |ui| {
                egui::Grid::new("passages").num_columns(4).spacing([26.0, 7.0]).show(ui, |ui| {
                    for c in &calls {
                        if ui.add_sized([270.0, 30.0], egui::Button::new(&c.name)).clicked() {
                            chosen = Some(c);
                        }
                        ui.label(if c.lane.is_empty() { &c.land } else { &c.lane });
                        ui.label(format!("{:.0} miles", c.miles));
                        ui.label(voyage::how_long(voyage::minutes(craft, c.miles)));
                        ui.end_row();
                    }
                });
            });
            ui.vertical_centered(|ui| {
                ui.add_space(8.0);
                shut = ui.add_sized([190.0, 30.0], egui::Button::new("Not today")).clicked();
            });
        });
    });
    if chosen.is_none() && !shut && !boat {
        return;
    }
    let passage = chosen.map(|c| Passage::book(craft, &here, c));
    if let Some(p) = w.resource_mut::<Play>() {
        p.booking = None;
        if let Some(b) = p.trip.boat.as_mut().filter(|_| boat) {
            b.wanted = true;
        }
        if passage.is_some() {
            p.trip.passage = passage;
            p.knock = Some(craft.door());
        }
    }
    steady(w, false);
}

/// The helm: every city of the world, how far it is and how long the walk. While it's under way, how it's getting on.
fn helm_shown(ctx: &egui::Context, w: &mut World) {
    passages_shown(ctx, w);
    let Some(p) = w.resource::<Play>().filter(|p| p.inside.is_some()) else { return };
    let Some(c) = &p.trip.colossus else { return };
    if let Some(v) = &c.voyage {
        let left = v.minutes_left();
        let says = format!("{} to {}: {:.0} of {:.0} miles, {} left", if v.under_the_sea() { "On the sea floor, walking" } else { "Walking" }, v.to.name, v.done, v.miles, if left < 1.0 { "less than a minute".into() } else { format!("{left:.0} minutes") });
        egui::Area::new(egui::Id::new("voyage")).anchor(egui::Align2::CENTER_TOP, [0.0, 22.0]).show(ctx, |ui| {
            egui::Frame::new().fill(egui::Color32::from_black_alpha(120)).corner_radius(8.0).inner_margin(egui::Margin::symmetric(20, 8)).show(ui, |ui| {
                ui.add(egui::Label::new(egui::RichText::new(says).size(20.0).color(egui::Color32::from_rgb(200, 235, 255))).extend());
            });
        });
        return;
    }
    if !p.helm {
        return;
    }
    let all = crate::colossus::ports();
    let mut rows: Vec<(crate::colossus::Port, f64, f64)> = all.iter().filter(|q| !c.is_here(q)).filter_map(|q| c.far(&all, q).map(|(m, t)| (q.clone(), m, t))).collect();
    rows.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut chosen = None;
    egui::Area::new(egui::Id::new("helm")).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
        egui::Frame::popup(ui.style()).inner_margin(26.0).show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.heading("Set a course");
                ui.label("The Colossus walks day and night. Six hours go by for every minute here.");
                ui.add_space(10.0);
            });
            egui::Grid::new("courses").num_columns(4).spacing([26.0, 7.0]).show(ui, |ui| {
                for (q, miles, minutes) in &rows {
                    if ui.add_sized([190.0, 30.0], egui::Button::new(&q.name)).clicked() {
                        chosen = Some(q.clone());
                    }
                    ui.label(&q.land);
                    ui.label(format!("{miles:.0} miles"));
                    ui.label(format!("{minutes:.0} min"));
                    ui.end_row();
                }
            });
        });
    });
    if let Some(to) = chosen {
        if let Some(p) = w.resource_mut::<Play>() {
            p.helm = false;
            if let Some(c) = &mut p.trip.colossus {
                c.set_course(to);
            }
        }
        steady(w, false);
    }
}

/// What she can do here: the key and what it does.
fn prompt(ctx: &egui::Context, says: &str) {
    let (rect, k) = (ctx.content_rect(), crate::hud::scale(ctx.content_rect()));
    let paint = ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::new("prompt")));
    crate::hud::keys(&paint, egui::pos2(rect.center().x, rect.bottom() - 122.0 * k), says, k, true);
}

/// The play screen: herself, what she holds, where she is, whom she's fighting.
fn play_shown(ctx: &egui::Context, w: &mut World) {
    use crate::hud::{self, Mark};
    let looks = w.query::<Orbit>().next().map_or(0.0, |(_, o)| (o.yaw + 90.0).to_radians());
    let pad = w.resource::<Input>().is_some_and(|i| i.gamepad);
    let Some(p) = w.resource_mut::<Play>() else { return };
    let photos = std::mem::take(&mut p.photos);
    let mut chart = std::mem::take(&mut p.chart);
    let (foes, great) = p.folk.horde.spots(p.at, 120.0);
    let great = great.map(|(name, left, level)| hud::Great { name: name.to_string(), left, level, worst: crate::arms::Edge::worst(name).says() });
    let mut marks: Vec<(Vec3, Mark)> = foes.into_iter().map(|q| (q, Mark::Foe)).collect();
    marks.extend(p.doors.iter().map(|d| (d.at, Mark::Labyrinth)));
    marks.extend(p.trip.docks.iter().filter(|d| d.craft == crate::voyage::Craft::Ship).map(|d| (d.at, Mark::Harbor)));
    // (those far away stay at the map's edge, but only what's worth going to: a mile at most)
    marks.retain(|(q, m)| *m == Mark::Foe || q.truncate().distance(p.at.truncate()) < 1600.0);
    let quest = p.life.0.follows.clone().and_then(|id| p.quest(&id).cloned());
    marks.extend(quest.as_ref().and_then(|q| p.quest_at(q)).map(|q| (q, Mark::Quest)));
    let quest = quest.map(|q| {
        let count = p.life.0.quests.get(&q.id).map_or(0, |t| t.count);
        let (what, far) = if p.finished(&q) { (format!("Go back to {}", q.giver), String::new()) } else { (q.what.clone(), format!("{count} / {}", q.many)) };
        (q.name.clone(), what, far, format!("Reward: {}", q.reward()))
    });
    marks.extend(p.trip.boat.as_ref().filter(|b| !b.aboard).and_then(|b| b.at).map(|q| (q, Mark::Boat)));
    marks.extend(p.herd.hers.filter(|k| Some(*k) != p.herd.ridden).map(|k| (p.herd.at(k).0.at, Mark::Horse)));
    let place = p.place_name();
    let shown = hud::Shown { name: &p.called, level: p.life.0.level(), grown: p.life.0.on_the_way(), health: p.fight.health / WHOLE, whole: WHOLE, vigor: p.vigor.0, place: &place, clock: hud::clock(p.trip.hour), crowns: p.purse, at: p.at, yaw: p.yaw, looks, marks, great, arm: "", upon: p.kit.upon(p.vigor.2), waits: std::array::from_fn(|k| (p.kit.waits[k], p.vigor.0 >= crate::arms::SKILL[k].breath)), pad, things: [p.life.0.potions, p.life.0.torches], no: Some(p.kit.no).filter(|n| n.1 < 1.6), quest };
    if p.inside.is_some() || p.place.country().is_none() {
        // (no country to see from indoors or under the ground)
        let mut none = hud::Chart::default();
        hud::show(ctx, &shown, photos, &mut none);
    } else {
        hud::show(ctx, &shown, photos, &mut chart);
    }
    p.chart = chart;
}

/// Things just picked up, down the left.
fn got_shown(ctx: &egui::Context, w: &World) {
    let Some(p) = w.resource::<Play>() else { return };
    let (rect, k) = (ctx.content_rect(), crate::hud::scale(ctx.content_rect()));
    let paint = ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::new("got")));
    for (n, (name, grade, ago)) in p.pack.got.iter().rev().take(5).enumerate() {
        let a = (ago / 0.2).min(1.0) * ((4.0 - ago) / 0.7).clamp(0.0, 1.0);
        let at = rect.left_center() + egui::vec2((68.0 - 30.0 * (1.0 - (ago / 0.2).min(1.0))) * k, (-60.0 + 40.0 * n as f32) * k);
        let r = crate::hud::text(&paint, at, egui::Align2::LEFT_CENTER, "+ ", crate::hud::strong(27.0 * k), crate::hud::GOLD.gamma_multiply(a));
        crate::hud::text(&paint, egui::pos2(r.right(), at.y), egui::Align2::LEFT_CENTER, name, crate::hud::strong(27.0 * k), crate::bag::grade_color(*grade).gamma_multiply(a));
    }
}

/// Crowns just come by.
fn found_shown(ctx: &egui::Context, w: &World) {
    let Some((gold, ago)) = w.resource::<Play>().map(|p| p.found).filter(|f| f.1 < 3.0) else { return };
    let (rect, k) = (ctx.content_rect(), crate::hud::scale(ctx.content_rect()));
    let paint = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("found")));
    crate::hud::text(&paint, rect.center() - egui::vec2(0.0, (170.0 + ago * 14.0) * k), egui::Align2::CENTER_CENTER, &format!("+{gold} crowns"), crate::hud::title(46.0 * k), crate::hud::GOLD.gamma_multiply(((3.0 - ago) / 0.8).clamp(0.0, 1.0)));
}

/// What somebody does, as it's said: their people when they aren't human, and their trade.
fn does(who: &hearth_game::folk::Someone) -> String {
    let s = format!("{} {}", if who.people == hearth_game::folk::People::Human { "" } else { who.people.name() }, who.trade).trim().to_string();
    hearth_title(&s)
}

/// The controls for the first moments, and the menu.
fn hints(ui: &mut egui::Ui, w: &mut World) {
    // (CLEAN=1: a film with nothing written on it)
    if std::env::var("CLEAN").is_ok() { return }
    let t = w.resource::<Time>().map(|t| t.elapsed as f32).unwrap_or(0.0);
    let menu = w.resource::<Play>().is_some_and(|p| p.menu);
    let ctx = ui.ctx().clone();
    // (its letters are there from the second frame on)
    if !crate::hud::letters(&ctx) {
        return;
    }
    if menu {
        egui::Area::new(egui::Id::new("menu")).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(&ctx, |ui| {
            egui::Frame::popup(ui.style()).inner_margin(28.0).show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.heading("Neverdeep");
                    ui.add_space(12.0);
                    if ui.add_sized([220.0, 40.0], egui::Button::new("Keep playing")).clicked() {
                        if let Some(p) = w.resource_mut::<Play>() {
                            p.menu = false;
                        }
                        if let Some(c) = w.resource_mut::<hearth_game::ui::Pointer>() {
                            c.free = false;
                        }
                        let cams: Vec<Entity> = w.query::<Orbit>().map(|(e, _)| e).collect();
                        for c in cams {
                            if let Some(o) = w.get_mut::<Orbit>(c) {
                                o.turn = 1.0;
                            }
                        }
                    }
                    ui.add_space(6.0);
                    if ui.add_sized([220.0, 40.0], egui::Button::new("Quit")).clicked() {
                        std::process::exit(0);
                    }
                });
            });
        });
        return;
    }
    if let Some((name, does, says, ago, answers, on)) = w.resource::<Play>().and_then(|p| p.talks.as_ref()).map(|t| (t.who.name.clone(), does(&t.who), t.says.clone(), t.ago, t.answers.iter().map(|a| (a.0, a.1.clone())).collect::<Vec<_>>(), t.on)) {
        let pad = w.resource::<Input>().is_some_and(|i| i.gamepad);
        let moved = ctx.input(|i| i.pointer.delta() != egui::Vec2::ZERO);
        let (over, clicked) = crate::hud::talking(&ctx, &name, &does, &says, ago, &answers, on, pad);
        if let Some(t) = w.resource_mut::<Play>().and_then(|p| p.talks.as_mut()) {
            // (the pointer picks only when it's moved, so the keys can too)
            if let Some(k) = over.filter(|_| moved || clicked) { t.on = k }
            t.clicked |= clicked;
        }
        found_shown(&ctx, w);
        return;
    }
    if w.resource::<Play>().is_some_and(|p| p.pack.open) {
        bag_shown(&ctx, w);
        return;
    }
    got_shown(&ctx, w);
    fight_shown(&ctx, w);
    helm_shown(&ctx, w);
    compass_shown(&ctx, w);
    // her purse, and what's just been found
    play_shown(&ctx, w);
    found_shown(&ctx, w);
    // a door to go through, a horse to get on, her boat
    let sails = w.resource::<Play>().and_then(|p| p.trip.boat.as_ref().filter(|b| b.aboard)).map(|b| if b.edge < 4.0 { "Nothing but open ocean that way: too far for a small boat" } else if b.bumped < 2.0 { "Too shallow, or something's in the way" } else if b.speed.abs() < 0.8 { "W: sail    Shift: all sail    A and D: steer    S: slow down, row back    E: get out" } else { "" }.to_string());
    if let Some(says) = w.resource::<Play>().and_then(|p| if p.fight.down.is_some() || p.herd.ridden.is_some() { None } else { sails.clone().or(p.trip.boat.as_ref().filter(|b| p.inside.is_none() && b.near(p.at)).map(|_| "E: sail your boat".to_string())).or(p.chest().map(|_| "E: open the chest".to_string()).or(p.at_helm().then(|| if p.helm { "E: leave the helm".to_string() } else { "E: take the helm".to_string() })).or(match &p.place { Place::Under(b) => b.says(p.at), _ => p.front_door().map(|d| d.1).or(p.way().map(|w| w.1)) }).or(p.herd.mountable(p.at).map(|_| "E: ride".into()))) }) {
        if says.is_empty() {
            return;
        }
        prompt(&ctx, &says);
        return;
    }
    // whoever she's looking at: their name and what they do
    if let Some(p) = w.resource_mut::<Play>() {
        // (a new talk starts from hello)
        let name = p.folk.facing(p.at, p.yaw).map(|w| w.name.clone()).unwrap_or_default();
        if name != p.with.0 {
            p.with = (name, t, 0);
        }
    }
    if let Some((p, who)) = w.resource::<Play>().and_then(|p| Some((p, p.folk.facing(p.at, p.yaw)?))) {
let turn = ((t - p.with.1) / 6.5).max(0.0) as usize;
        let (says, take) = p.talk.line(who, turn, p.fight.health < WHOLE * 0.35, false);
        // (heard once each, from their mouth)
        let say = take.filter(|_| p.with.2 != turn + 1).map(|k| format!("from:22:{:.3}:{}", k.pitch, k.file.display()));
        let mouth = p.at + Vec3::new(p.yaw.cos(), p.yaw.sin(), 0.0) * 1.3 + Vec3::Z * 1.5;
        let (name, does) = (who.name.clone(), does(who));
        let k = crate::hud::scale(ctx.content_rect());
        egui::Area::new(egui::Id::new("who")).anchor(egui::Align2::CENTER_BOTTOM, [0.0, -206.0 * k]).show(&ctx, |ui| {
            ui.set_max_width(760.0 * k);
            egui::Frame::new().fill(crate::hud::GLASS).stroke(egui::Stroke::new(1.5 * k, crate::hud::LINE.gamma_multiply(0.42))).corner_radius(6.0 * k).inner_margin(egui::Margin::symmetric((26.0 * k) as i8, (12.0 * k) as i8)).show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    use crate::hud::{plain, title, GOLD, INK};
                    ui.label(egui::RichText::new(name).font(title(28.0 * k)).color(INK));
                    ui.label(egui::RichText::new(does).font(plain(20.0 * k)).color(INK.gamma_multiply(0.75)));
                    ui.add_space(4.0 * k);
                    ui.label(egui::RichText::new(says).font(plain(25.0 * k)).color(egui::Color32::WHITE));
                    ui.label(egui::RichText::new("E  Talk").font(crate::hud::strong(21.0 * k)).color(GOLD));
                });
            });
        });
        if let Some(p) = w.resource_mut::<Play>() {
            p.with.2 = turn + 1;
        }
        if let Some(say) = say {
            hearth_audio::events::play_later(w, &say, mouth);
        }
    } else if let Some(name) = w.resource::<Play>().filter(|p| p.folk.horde.bars().next().is_none()).and_then(|p| p.folk.horde.facing(p.at, p.yaw)).map(str::to_string) {
        egui::Area::new(egui::Id::new("who")).anchor(egui::Align2::CENTER_BOTTOM, [0.0, -96.0]).show(&ctx, |ui| {
            egui::Frame::new().fill(egui::Color32::from_black_alpha(120)).corner_radius(8.0).inner_margin(egui::Margin::symmetric(22, 10)).show(ui, |ui| {
                ui.label(egui::RichText::new(name).size(26.0).color(egui::Color32::from_rgb(255, 200, 190)));
            });
        });
    }
    if t < 14.0 && std::env::var("FILM").is_err() {
        let fade = ((14.0 - t) / 2.0).clamp(0.0, 1.0);
        let (rect, k) = (ctx.content_rect(), crate::hud::scale(ctx.content_rect()));
        let paint = ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::new("controls"))).with_clip_rect(rect);
        let mut paint = paint;
        paint.set_opacity(fade);
        for (n, line) in ["WASD: run    Shift: sprint    C: walk    Space: jump    E: use, talk, ride    H: whistle for your horse", "Left click: strike    Right click: dodge    1 to 4: her moves    Q: potion    T: torch    I: bag    Esc: menu"].iter().enumerate() {
            crate::hud::keys(&paint, egui::pos2(rect.center().x, rect.top() + (208.0 + 62.0 * n as f32) * k), line, k * 0.86, true);
        }
    }
}

/// Where a place is on the screen (none behind the camera).
fn on_screen(c: &hearth_render::Camera, rect: egui::Rect, p: Vec3) -> Option<(egui::Pos2, f32)> {
    let ahead = (c.target - c.eye).normalize_or(Vec3::Y);
    let right = ahead.cross(c.up).normalize_or(Vec3::X);
    let up = right.cross(ahead);
    let d = p - c.eye;
    let far = d.dot(ahead);
    let k = rect.height() * 0.5 / (c.fov.to_radians() * 0.5).tan() / far.max(0.05);
    (far > 0.3).then(|| (rect.center() + egui::vec2(d.dot(right) * k, -d.dot(up) * k), far))
}

/// Her health, the monsters' over their heads, and the harm done.
fn fight_shown(ctx: &egui::Context, w: &World) {
    let (Some(p), Some(c)) = (w.resource::<Play>(), hearth_game::cameras::final_camera(w)) else { return };
    let rect = ctx.content_rect();
    let paint = ctx.layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::new("fight")));
    let shade = |a: f32| egui::Color32::from_black_alpha((a * 255.0) as u8);
    let text = |at: egui::Pos2, says: String, size: f32, color: egui::Color32, a: f32| {
        let font = crate::hud::title(size);
        for (x, y) in [(-1.5, 0.0), (1.5, 0.0), (0.0, -1.5), (0.0, 1.5)] {
            paint.text(at + egui::vec2(x, y), egui::Align2::CENTER_CENTER, &says, font.clone(), shade(0.65 * a));
        }
        paint.text(at, egui::Align2::CENTER_CENTER, &says, font, color.gamma_multiply(a));
    };
    // (a great foe's bar is over the screen's top instead, but still warns)
    let great = p.folk.horde.spots(p.at, 120.0).1.map(|g| g.0);
    for (at, left, name, coming) in p.folk.horde.bars() {
        let Some((q, far)) = on_screen(&c, rect, at) else { continue };
        if far > 34.0 {
            continue;
        }
        let size = egui::vec2(150.0, 9.0);
        let bar = egui::Rect::from_center_size(q, size);
        let shown = great != Some(name);
        if shown {
        paint.rect_filled(bar.expand(1.5), 6.0, egui::Color32::from_rgba_unmultiplied(255, 255, 255, 90));
        paint.rect_filled(bar, 5.0, egui::Color32::from_rgb(15, 18, 38));
        paint.rect_filled(egui::Rect::from_min_size(bar.min, egui::vec2(size.x * left, size.y)), 5.0, crate::hud::HEALTH);
        crate::hud::text(&paint, q - egui::vec2(0.0, 10.0), egui::Align2::CENTER_BOTTOM, name, crate::hud::strong(23.0), crate::hud::INK);
        }
        // its blow is on the way: time to dodge
        if coming {
            text(q - egui::vec2(0.0, 58.0), "!".into(), 52.0, egui::Color32::from_rgb(255, 96, 60), 1.0);
        }
    }
    // what one of them's shouting, over its head
    if let Some((whose, says, ago)) = &p.shouts.now {
        let at = whose.map_or_else(|q| q + Vec3::Z * 0.5, |k| p.folk.horde.mouth(k) + Vec3::Z * 0.55);
        if let Some((q, far)) = on_screen(&c, rect, at).filter(|q| q.1 < 40.0) {
            let a = (ago / 0.12).min(1.0);
            let k = crate::hud::scale(rect);
            let up = if far < 34.0 { 50.0 } else { 10.0 };
            let wide = says.len() as f32 * 5.6 * k;
            let x = q.x.clamp(rect.left() + wide + 20.0, (rect.right() - wide - 20.0).max(rect.left() + wide + 21.0));
            crate::hud::text(&paint, egui::pos2(x, (q.y - up * k).max(rect.top() + 215.0 * k)), egui::Align2::CENTER_BOTTOM, says, crate::hud::plain(27.0 * k), egui::Color32::from_rgb(255, 226, 190).gamma_multiply(a));
        }
    }
    for (at, harm, t, told) in &p.fight.numbers {
        let (hers, great) = (&(*told == Told::Hers), *told == Told::Worst);
        let Some((q, _)) = on_screen(&c, rect, *at + Vec3::Z * (0.25 + 0.5 * (1.0 - (-t * 5.0).exp()))) else { continue };
        let pop = 1.0 + 0.7 * (-t * 14.0).exp();
        let big = if *hers { 40.0 } else if great { 62.0 } else { 44.0 };
        text(q + egui::vec2((at.x * 37.0).sin() * 26.0, 0.0), format!("{harm:.0}"), big * pop, if *hers { egui::Color32::from_rgb(255, 90, 80) } else if great { egui::Color32::from_rgb(255, 210, 80) } else { egui::Color32::WHITE }, ((0.9 - t) / 0.3).clamp(0.0, 1.0));
    }
    if p.rose.1 < 4.0 {
        let a = (p.rose.1 / 0.3).min(1.0) * ((4.0 - p.rose.1) / 0.8).clamp(0.0, 1.0);
        let k = crate::hud::scale(rect);
        crate::hud::text(&paint, rect.center() - egui::vec2(0.0, 250.0 * k), egui::Align2::CENTER_CENTER, &format!("Level {}", p.rose.0), crate::hud::title(78.0 * k), crate::hud::GOLD.gamma_multiply(a));
        crate::hud::text(&paint, rect.center() - egui::vec2(0.0, 186.0 * k), egui::Align2::CENTER_CENTER, "Your blows land harder", crate::hud::plain(28.0 * k), crate::hud::INK.gamma_multiply(a));
    }
    if p.fight.hurt < 0.35 {
        paint.rect_stroke(rect, 0.0, egui::Stroke::new(26.0, egui::Color32::from_rgb(200, 30, 24).gamma_multiply(0.5 * (1.0 - p.fight.hurt / 0.35))), egui::StrokeKind::Inside);
    }
    if let Some(t) = p.fight.down {
        paint.rect_filled(rect, 0.0, shade((t / 2.5).min(1.0) * 0.8));
        text(rect.center(), "You fell".into(), 64.0, egui::Color32::from_rgb(255, 226, 206), (t / 0.8).min(1.0));
    }
}

/// The game with nobody at the controls: she runs over the bridge and through the gate, turns, jumps, runs at a
/// house; a picture every second and how long each frame took.
pub fn test(dir: &std::path::Path) {
    use hearth_game::input::Control;
    use winit::keyboard::KeyCode as K;
    std::fs::create_dir_all(dir).expect("the test's folder");
    // FILM=file.mp4: every other frame of the fight, the screen's writing on it, as a film (TALL=1: upright)
    let film = std::env::var("FILM").ok();
    let tall = std::env::var("TALL").is_ok();
    let (w, h) = if tall { (1080u32, 1920u32) } else { (1920u32, 1080u32) };
    let mut r = Renderer::headless(w, h).expect("a graphics card");
    let mut g = Game::new("Neverdeep");
    crate::region(Some(&mut r), Some(&mut g));
    let mut scene = Scene::default();
    if let Ok(list) = std::env::var("TAKES") { return takes(&list, tall, r, g, dir) }
    // SLOW=n: a film that much slower than life
    let slow = std::env::var("SLOW").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(1.0).max(1.0);
    let dt = 1.0 / 60.0 / (slow / 2.0).max(1.0);
    // SHOT=distance,pitch,side,spin,fov[,height]: the camera so far off, looking down so much, so many degrees round from
    // straight behind her (and going round so many a second), its lens, and how high it looks on her
    let shot: Option<Vec<f32>> = std::env::var("SHOT").ok().map(|s| s.split(',').filter_map(|n| n.trim().parse().ok()).collect::<Vec<f32>>()).filter(|v| v.len() > 4);
    let mut gone_round = 0.0f32;
    let mut took = Vec::new();
    let mut spent = [0f32; 4];
    let fight = std::env::var("FIGHT").is_ok();
    let mut dodged = 0;
    let (mut clear, mut turning) = (None, 0.0f32);
    let mut film = film.map(|file| {
        let size = format!("{w}x{h}");
        let mut c = std::process::Command::new("ffmpeg").args(["-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &size, "-r", "30", "-i", "-", "-c:v", "libx264", "-crf", "15", "-preset", "fast", "-pix_fmt", "yuv420p", &file]).stdin(std::process::Stdio::piped()).spawn().expect("ffmpeg");
        let into = c.stdin.take().unwrap();
        (hearth_game::ui::Shooter::new(&mut r), c, into, file)
    });
    let whole = 60 * std::env::var("SECONDS").ok().and_then(|v| v.parse::<i32>().ok()).unwrap_or(24);
    for k in 0..whole {
        let t = k as f32 * dt;
        if fight {
            // straight at the nearest monster, a blow every third of a second, a dodge now and then
            let to = g.world.resource::<Play>().and_then(|p| p.folk.horde.nearest(p.at, p.yaw, 60.0).or_else(|| p.folk.horde.nearest(p.at, p.yaw + 3.1, 60.0)).map(|q| (q - p.at).truncate()));
            let near = to.is_some_and(|d| d.length() < 3.0);
            let dodge = film.is_some() && k > dodged + 150 && g.world.resource::<Play>().is_some_and(|p| p.folk.horde.landing(p.at));
            if dodge { dodged = k }
            // the clearest side to film from: nothing between, across the fight, not swinging about
            if film.is_some() && k % 6 == 0 {
                let now = g.world.query::<Orbit>().next().map(|(_, o)| o.yaw).unwrap_or(0.0);
                let p = g.world.resource::<Play>().unwrap();
                let (at, toward) = (p.at, to.map(|d| d.y.atan2(d.x).to_degrees() - 90.0).unwrap_or(now));
                let turn = |a: f32, b: f32| ((a - b + 180.0).rem_euclid(360.0) - 180.0).abs();
                clear = (0..36).map(|i| i as f32 * 10.0).map(|yaw| {
                    let (a, far) = (yaw.to_radians(), if tall { 6.8f32 } else { 5.8 });
                    let eye = at + Vec3::new(a.sin(), -a.cos(), 0.0) * far * 0.97 + Vec3::Z * (1.42 + far * 0.22);
                    let side = if near { (turn(yaw, toward) - 65.0).abs() } else { turn(yaw, toward) };
                    (yaw, p.folk.horde.blocks(eye, at) * 3.2 + side / 90.0 * 0.55 + turn(yaw, now) / 180.0 * 0.9)
                }).min_by(|a, b| a.1.total_cmp(&b.1)).map(|a| a.0);
            }
            if let Some(d) = to {
                let cams: Vec<Entity> = g.world.query::<Orbit>().map(|(e, _)| e).collect();
                for c in cams {
                    let o = g.world.get_mut::<Orbit>(c).unwrap();
                    // (seen from one side, so both can be seen)
                    let side = if film.is_some() { 52.0 } else { 38.0 };
                    let want = d.y.atan2(d.x).to_degrees() - 90.0 + if near { side } else if film.is_some() { 18.0 } else { 0.0 };
                    let want = if film.is_some() { clear.unwrap_or(want) } else { want };
                    let off = (want - o.yaw + 180.0).rem_euclid(360.0) - 180.0;
                    turning += ((off * 0.05).clamp(-1.5, 1.5) - turning) * 0.10;
                    o.yaw += if film.is_some() { turning } else { off * 0.08 };
                    if film.is_some() {
                        (o.distance, o.pitch) = (if tall { 6.8 } else { 5.8 }, 13.0);
                    }
                }
            }
            let i = g.world.resource_mut::<Input>().unwrap();
            i.set(Control::Key(K::KeyW), t > 0.5 && !near);
            // (MOVES: her own moves in turn, one every two seconds and a half; a torch; a potion)
            let moves = std::env::var("MOVES").is_ok();
            let turn = k / 75 + std::env::var("MOVES").ok().and_then(|m| m.parse::<i32>().ok()).unwrap_or(0);
            i.set(Control::Mouse(winit::event::MouseButton::Left), near && !moves && k % 20 < 3);
            for (n, key) in [K::Digit1, K::Digit2, K::Digit3, K::Digit4].into_iter().enumerate() { i.set(Control::Key(key), moves && near && turn as usize % 4 == n && k % 75 < 3) }
            i.set(Control::Key(K::KeyT), moves && (30..33).contains(&k));
            i.set(Control::Key(K::KeyQ), moves && k % 150 < 3 && k > 200);
            i.set(Control::Mouse(winit::event::MouseButton::Right), dodge);
        } else if std::env::var("RIDE").is_ok() {
            // RIDE=1: up on the nearest horse, a walk, a trot, a gallop, a jump, a blow, and off again; the camera to one side
            let at = g.world.resource::<Play>().map(|p| p.yaw.to_degrees()).unwrap();
            let cams: Vec<Entity> = g.world.query::<Orbit>().map(|(e, _)| e).collect();
            let end = whole as f32 * dt;
            for c in cams {
                let o = g.world.get_mut::<Orbit>(c).unwrap();
                let side = std::env::var("SIDE").ok().and_then(|s| s.parse::<f32>().ok()).unwrap_or(62.0);
                if k == 0 { o.yaw = at - 90.0 + side }
                (o.turn, o.pitch) = (0.0, 6.0);
            }
            if k == 20 {
                let p = g.world.resource_mut::<Play>().unwrap();
                if let Some(h) = p.herd.hers {
                    let c = p.herd.at(h).0;
                    let q = c.at + Vec3::new(-c.yaw.sin(), c.yaw.cos(), 0.0) * 1.3;
                    p.at = q;
                    let e = p.walker;
                    g.world.get_mut::<Transform>(e).unwrap().translation = q + Vec3::Z * (TALL + 0.05);
                }
            }
            // (ahead the way the horse looks, whatever way the camera does)
            let (yaw, cam) = (at.to_radians(), g.world.query::<Orbit>().next().map(|(_, o)| o.yaw.to_radians()).unwrap());
            let way = Vec3::new(yaw.cos(), yaw.sin(), 0.0);
            let (f, s) = (way.dot(Vec3::new(-cam.sin(), cam.cos(), 0.0)), way.dot(Vec3::new(cam.cos(), cam.sin(), 0.0)));
            let go = t > 2.2 && t < end - 2.6;
            let i = g.world.resource_mut::<Input>().unwrap();
            i.set(Control::Key(K::KeyE), k == 60 || t > end - 1.6 && t < end - 1.5);
            for (key, on) in [(K::KeyW, f > 0.38), (K::KeyS, f < -0.38), (K::KeyD, s > 0.38), (K::KeyA, s < -0.38)] {
                i.set(Control::Key(key), go && on);
            }
            i.set(Control::Key(K::KeyC), t < 4.5);
            i.set(Control::Key(K::ShiftLeft), t > 7.0);
            i.set(Control::Key(K::Space), (10.0..10.1).contains(&t));
            i.set(Control::Mouse(winit::event::MouseButton::Left), (12.0..12.1).contains(&t) || (12.6..12.7).contains(&t));
        } else if std::env::var("BOAT").is_ok() {
            // BOAT=1 (2: run up on the shore, and out there; NEAR=metres to the camera): a boat brought to the quay, she gets in, sails, turns both ways, all sail, and gets out. SIDE=degrees: the camera
            let end = whole as f32 * dt;
            let p = g.world.resource_mut::<Play>().unwrap();
            let mut to = None;
            if k == 5 { to = p.trip.docks.iter().find(|d| d.craft == crate::voyage::Craft::Ship).map(|d| d.at) }
            if let Some(b) = p.trip.boat.as_mut() {
                b.wanted |= k == 50;
                if k == 60 || k % 120 == 0 { println!("{t:.1} s: boat at {:?}, {:.1} mph, she's in it: {}", b.at.map(|q| q / crate::FT as f32), b.speed * 2.237, b.aboard) }
            }
            if let Some(q) = to {
                p.at = q;
                let e = p.walker;
                g.world.get_mut::<Transform>(e).unwrap().translation = q + Vec3::Z * (TALL + 0.05);
            }
            if k == 65 {
                let p = g.world.resource::<Play>().unwrap();
                let q = p.trip.boat.as_ref().filter(|b| b.at.is_some()).map(|b| { let (water, solid) = round(p, &g.world); b.ashore(&crate::skiff::Round { water: &water, solid: &solid }) });
                if let Some(q) = q {
                    let p = g.world.resource_mut::<Play>().unwrap();
                    p.at = q;
                    let e = p.walker;
                    g.world.get_mut::<Transform>(e).unwrap().translation = q + Vec3::Z * (TALL + 0.05);
                }
            }
            if k == 70 {
                let yaw = g.world.resource::<Play>().unwrap().trip.boat.as_ref().map_or(0.0, |b| b.yaw.to_degrees());
                let side = std::env::var("SIDE").ok().and_then(|s| s.parse::<f32>().ok()).unwrap_or(35.0);
                let cams: Vec<Entity> = g.world.query::<Orbit>().map(|(e, _)| e).collect();
                for c in cams {
                    let o = g.world.get_mut::<Orbit>(c).unwrap();
                    (o.yaw, o.pitch) = (yaw - 90.0 + side, 13.0);
                }
            }
            if let Some(near) = std::env::var("NEAR").ok().and_then(|s| s.parse::<f32>().ok()).filter(|_| k == 200) {
                let cams: Vec<Entity> = g.world.query::<Orbit>().map(|(e, _)| e).collect();
                for c in cams {
                    g.world.get_mut::<Orbit>(c).unwrap().distance = near;
                }
            }
            let i = g.world.resource_mut::<Input>().unwrap();
            i.set(Control::Key(K::KeyE), (2.5..2.6).contains(&t) || (end - 2.2..end - 2.1).contains(&t));
            i.set(Control::Key(K::KeyW), t > 4.5 && t < end - 6.0);
            i.set(Control::Key(K::KeyS), t > end - 6.0 && t < end - 3.4);
            i.set(Control::Key(K::ShiftLeft), t > 9.0);
            let beach = std::env::var("BOAT").as_deref() == Ok("2");
            i.set(Control::Key(K::KeyA), (7.0..if beach { 10.6 } else { 9.5 }).contains(&t));
            i.set(Control::Key(K::KeyD), !beach && (13.0..17.0).contains(&t));
        } else if let Ok(spots) = std::env::var("INDOORS") {
            // INDOORS=x,y,z,yaw;...: stood at each of these places of the rooms she's in (their own metres; yaw 0 looks further in) for
            // three seconds. TO=city: the Colossus on its way there, AWAY=miles already.
            let spots: Vec<Vec<f32>> = spots.split(';').map(|s| s.split(',').filter_map(|n| n.trim().parse().ok()).collect()).collect();
            let i = k as usize / 180;
            let p = g.world.resource_mut::<Play>().unwrap();
            if let (Some(c), Ok(to)) = (p.trip.colossus.as_mut().filter(|c| c.voyage.is_none() && k == 0), std::env::var("TO")) {
                if let Some(q) = crate::colossus::ports().into_iter().find(|q| q.name == to) {
                    c.set_course(q);
                    if let Some(v) = &mut c.voyage {
                        v.done = std::env::var("AWAY").ok().and_then(|a| a.parse().ok()).unwrap_or(0.0);
                    }
                }
            }
            if let (Some(room), Some(v)) = (p.inside.as_ref().map(|i| i.place), spots.get(i).filter(|v| v.len() > 3 && k % 180 == 5)) {
                let at = room.transform_point3(Vec3::new(v[0], v[1], v[2] + 0.05));
                p.at = at;
                let e = p.walker;
                g.world.get_mut::<Transform>(e).unwrap().translation = at + Vec3::Z * TALL;
                let ahead = room.transform_vector3(Vec3::Y);
                let yaw = ahead.y.atan2(ahead.x).to_degrees() - 90.0 + v[3];
                let cams: Vec<Entity> = g.world.query::<Orbit>().map(|(e, _)| e).collect();
                for c in cams {
                    if let Some(o) = g.world.get_mut::<Orbit>(c) {
                        (o.yaw, o.pitch) = (yaw, v.get(4).copied().unwrap_or(6.0));
                    }
                }
            }
        } else if std::env::var("BAG").is_ok() {
            // BAG=1: a full bag; opened, a great sword taken up, then armour and a cloak put on, then shut and a walk
            if k == 30 {
                let p = g.world.resource_mut::<Play>().unwrap();
                use crate::things::make;
                for (n, (kind, grade)) in [("greatswords", 4), ("swords", 2), ("sabres", 1), ("axes", 2), ("maces", 0), ("hammers", 3), ("spears", 2), ("tridents", 2), ("glaives", 3), ("staffs", 3), ("daggers", 1), ("rapiers", 0), ("greataxes", 1), ("halberds", 1), ("shields", 2), ("shields", 0), ("cuirass", 3), ("helms", 1), ("tunics", 1), ("cloaks", 3), ("boots", 1), ("pants", 0), ("vambraces", 1), ("robes", 2)].into_iter().enumerate() { p.life.0.bag.push(make(kind, 40 + n as u32, grade)) }
                p.life.0.bag.extend([crate::things::Thing::new("ring-embers", 3), crate::things::Thing::new("charm-wolf", 2)]);
            }
            let put = |g: &mut Game, kinds: &[&str]| { let p = g.world.resource_mut::<Play>().unwrap(); for kind in kinds { if let Some(n) = p.life.0.bag.iter().position(|t| t.design.starts_with(kind)) { Play::put_on(&mut p.life.0.bag, n).expect("on") } } };
            if k == 420 { put(&mut g, &["cloaks", "ring", "charm"]) }
            if k == 1440 { let p = g.world.resource_mut::<Play>().unwrap(); p.life.0.bag.retain(|t| !t.design.starts_with("cloaks")); for n in ["cloaks12", "cloaks90"] { p.life.0.bag.push(crate::things::Thing::new(n, 3)) } }
            if k == 1450 { put(&mut g, &["cloaks12", "own-coat", "daggers"]) }
            if k == 720 { put(&mut g, &["cuirass", "pants", "boots", "swords", "shields", "vambraces"]) }
            let i = g.world.resource_mut::<Input>().unwrap();
            let at = |f: &[i32]| f.iter().any(|f| (*f..*f + 4).contains(&k));
            i.set(Control::Key(K::KeyI), at(&[120, 1200]));
            i.set(Control::Key(K::KeyD), at(&[200]));
            i.set(Control::Key(K::KeyE), at(&[330]));
            i.set(Control::Key(K::KeyF), at(&[560]));
            i.set(Control::Key(K::KeyS), at(&[600]));
            i.set(Control::Key(K::KeyW), k > 1320 && k < 1500);
            i.set(Control::Mouse(winit::event::MouseButton::Left), at(&[1560, 1590, 1620]));
        } else if let Ok(name) = std::env::var("TALK") {
            // TALK=name: put down in front of them; asks for work, takes it, leaves; then (the counting done for her) back with the news
            if k == 20 || k == 40 {
                let p = g.world.resource_mut::<Play>().unwrap();
                let at = p.folk.whereabouts(&name).unwrap_or_else(|| panic!("nobody called {name} here"));
                let to = at + Vec3::new(0.3, -1.9, 0.0);
                let z = p.place.stand(to.truncate().extend(at.z + 0.5)) + 0.1;
                p.at = to.truncate().extend(z);
                p.yaw = (at - p.at).truncate().to_angle();
                p.picked = None;
                let (e, at) = (p.walker, p.at);
                g.world.get_mut::<Transform>(e).unwrap().translation = at + Vec3::Z * TALL;
            }
            if k == 960 {
                let p = g.world.resource_mut::<Play>().unwrap();
                p.yaw = p.folk.whereabouts(&name).map_or(p.yaw, |q| (q - p.at).truncate().to_angle());
                for t in p.life.0.quests.values_mut() { t.count = 99 }
            }
            let cams: Vec<Entity> = g.world.query::<Orbit>().map(|(e, _)| e).collect();
            for c in cams { let o = g.world.get_mut::<Orbit>(c).unwrap(); (o.distance, o.pitch) = (4.2, 9.0) }
            let i = g.world.resource_mut::<Input>().unwrap();
            // (greeted, work asked for, taken; news told; something else said, the Neverdeep asked about, goodbye)
            i.set(Control::Key(K::KeyE), [150, 330, 600, 1080, 1260, 1620, 1860].iter().any(|f| (*f..*f + 4).contains(&k)));
            i.set(Control::Key(K::KeyS), [1560, 1800].iter().any(|f| (*f..*f + 4).contains(&k)));
            i.set(Control::Key(K::Space), (1440..1444).contains(&k));
            i.set(Control::Key(K::Escape), (780..784).contains(&k));
        } else if let Ok(spots) = std::env::var("SPOTS") {
            // SPOTS=x,y;x,y,yaw,z...: put down at each of these places (feet) for three seconds, the camera turning a hair a frame
            // (what flickers shows). GO=1: running ahead from there.
            let spots: Vec<(f64, f64, Option<f32>, Option<f32>)> = spots.split(';').filter_map(|s| { let v: Vec<f64> = s.split(',').filter_map(|n| n.trim().parse().ok()).collect(); Some((v.first()? * 0.3048, v.get(1)? * 0.3048, v.get(2).map(|y| *y as f32), v.get(3).map(|z| *z as f32 * 0.3048))) }).collect();
            let i = k as usize / 180;
            if k % 180 == 0 && i < spots.len() {
                let (x, y, _, z) = spots[i];
                let p = g.world.resource_mut::<Play>().unwrap();
                // (from high up over open country: from where she stood, a hilltop's ground is so far over her that she'd pass for indoors)
                let q = Vec3::new(x as f32, y as f32, z.unwrap_or(if p.place.country().is_some() { 9000.0 } else { p.at.z }));
                let z = p.place.stand(q).max(p.place.water(q).filter(|_| std::env::var("GO").is_ok()).map_or(f32::MIN, |l| l + 1.0)) + 0.1;
                p.at = Vec3::new(x as f32, y as f32, z);
                p.picked = None;
                let e = p.walker;
                g.world.get_mut::<Transform>(e).unwrap().translation = Vec3::new(x as f32, y as f32, z + TALL);
            }
            let cams: Vec<Entity> = g.world.query::<Orbit>().map(|(e, _)| e).collect();
            for c in cams {
                let o = g.world.get_mut::<Orbit>(c).unwrap();
                // (PITCH=degrees: looking down on her that much, or up past her when it's under 0)
                (o.distance, o.pitch) = (4.2, std::env::var("PITCH").ok().and_then(|p| p.parse().ok()).unwrap_or(9.0));
                if let Some(y) = spots.get(i).and_then(|s| s.2).filter(|_| k % 180 == 0) {
                    o.yaw = y;
                }
                o.yaw += 0.012;
            }
            let i = g.world.resource_mut::<Input>().unwrap();
            i.set(Control::Key(K::KeyW), std::env::var("GO").is_ok() && k % 180 > 20);
            // (TORCH=1: a torch lit)
            i.set(Control::Key(K::KeyT), std::env::var("TORCH").is_ok() && (30..33).contains(&k));
            // USE=seconds: E, then (a door, a chest)
            let use_at = std::env::var("USE").ok().and_then(|u| u.parse::<f32>().ok()).unwrap_or(-1.0) * 60.0;
            i.set(Control::Key(K::KeyE), k as f32 >= use_at && (k as f32) < use_at + 4.0 && use_at >= 0.0);
            i.set(Control::Key(K::ShiftLeft), std::env::var("GO").is_ok_and(|g| g == "2"));
        } else {
            let i = g.world.resource_mut::<Input>().unwrap();
            i.set(Control::Key(K::KeyW), t > 1.0);
            i.set(Control::Key(K::ShiftLeft), (3.0..11.0).contains(&t));
            i.set(Control::Key(K::Space), (5.0..5.1).contains(&t));
            if (14.0..15.0).contains(&t) {
                i.mouse_motion(-13.0, 0.0);
            }
        }
        if let Some(v) = &shot {
            gone_round += v[3] * dt;
            let p = g.world.resource::<Play>().unwrap();
            let toward = p.folk.horde.nearest(p.at, p.yaw, 90.0).or_else(|| p.folk.horde.nearest(p.at, p.yaw + 3.1, 90.0)).map(|q| (q - p.at).truncate()).filter(|_| fight).map_or(p.yaw, |d| d.to_angle());
            // (put down at SPOTS: from the way each one looks)
            let spot = std::env::var("SPOTS").ok().filter(|_| !fight).and_then(|s| s.split(';').nth(k as usize / 180).or(s.split(';').next_back()).and_then(|s| s.split(',').nth(2)?.trim().parse::<f32>().ok()));
            let want = spot.unwrap_or(toward.to_degrees() - 90.0) + v[2] + gone_round;
            let cams: Vec<Entity> = g.world.query::<Orbit>().map(|(e, _)| e).collect();
            for c in cams {
                let o = g.world.get_mut::<Orbit>(c).unwrap();
                let off = (want - o.yaw + 180.0).rem_euclid(360.0) - 180.0;
                o.yaw += if k < 3 { off } else { off * (dt * 1.6).min(1.0) };
                (o.distance, o.pitch, o.max_distance, o.turn) = (v[0], v[1], 60.0, 0.0);
                if let Some(z) = v.get(5) { o.look_at = Vec3::Z * *z }
                if let Some(s) = g.world.get_mut::<View>(c) { s.fov = v[4] }
            }
        }
        let start = std::time::Instant::now();
        g.tick(dt);
        if let Some((shooter, _, into, _)) = &mut film {
            use std::io::Write;
            if slow > 1.0 || k % 2 == 0 {
                let img = shooter.shoot(&mut g, &mut r, 1).expect("a frame");
                into.write_all(&img).expect("the film");
            } else {
                RendererJobs::run(&mut g.world, &mut r);
            }
            continue;
        }
        let a = start.elapsed().as_secs_f32();
        RendererJobs::run(&mut g.world, &mut r);
        let b = start.elapsed().as_secs_f32();
        let notes = hearth_game::extract(&g.world, &mut scene);
        let c = start.elapsed().as_secs_f32();
        r.draw_offscreen(&scene).expect("a frame");
        let d = start.elapsed().as_secs_f32();
        for (sum, v) in spent.iter_mut().zip([a, b - a, c - b, d - c]) {
            *sum += v * 1000.0 / 60.0;
        }
        took.push(start.elapsed().as_secs_f32() * 1000.0);
        if fight && k % 6 == 5 {
            let p = g.world.resource::<Play>().unwrap();
            if p.hero.acting.as_ref().is_some_and(|a| a.striking()) || !p.fight.numbers.is_empty() {
                let says = format!("{t:.1} s: health {:.0}, beaten {}, {} fighting", p.fight.health, p.fight.beaten, p.folk.horde.bars().count());
                println!("{says}");
                let img = r.render(&scene).expect("a frame");
                image::save_buffer(dir.join(format!("fight-{k:05}.png")), &img, w, h, image::ColorType::Rgba8).expect("saving");
            }
        }
        if k % 60 == 59 {
            let img = r.render(&scene).expect("a frame");
            let ms = took.iter().sum::<f32>() / took.len() as f32;
            let worst = took.iter().copied().fold(0.0, f32::max);
            took.clear();
            println!("   game {:.1}, to the card {:.1}, picture put together {:.1}, drawing {:.1} ms; {} things, {} bending, {} lights, {} triangles", spent[0], spent[1], spent[2], spent[3], scene.objects.len(), scene.skinned.len(), scene.lights.len(), r.last_triangles);
            spent = [0.0; 4];
            if k / 60 % 4 == 3 {
                for (who, mut t) in [("processor", r.cpu_times()), ("card", r.gpu_times())] {
                    t.sort_by(|a, b| b.1.total_cmp(&a.1));
                    println!("   {who}: {}", t.iter().take(9).map(|(n, ms)| format!("{n} {ms:.1}")).collect::<Vec<_>>().join(", "));
                }
            }
            let p = g.world.resource::<Play>().unwrap();
            println!("{t:.0} s: at {:.0}, {:.0} ft, up {:.2} ft over the ground, {:.1} mph, {ms:.1} ms a frame, worst {worst:.0} {notes:?}", p.at.x as f64 / FT, p.at.y as f64 / FT, (p.at.z - p.place.stand(p.at)) as f64 / FT, p.speed * 2.237);
            image::save_buffer(dir.join(format!("{:02}.png", k / 60)), &img, w, h, image::ColorType::Rgba8).expect("saving");
        }
    }
    if let Some((_, mut c, into, file)) = film {
        drop(into);
        c.wait().expect("ffmpeg");
        let p = g.world.resource::<Play>().unwrap();
        println!("filmed {file}: health {:.0}, beaten {}", p.fight.health, p.fight.beaten);
        std::fs::write(format!("{file}.heard"), p.fight.heard.iter().map(|(t, what)| format!("{t:.3} {what}\n")).collect::<String>()).expect("what was heard");
    }
}

/// One take of a film: who, where (feet), which way she faces, the camera and what she does.
#[derive(serde::Deserialize)]
struct Take {
    name: String,
    secs: f32,
    /// Someone else in her place from here on (a character's file).
    #[serde(default)]
    hero: String,
    at: [f64; 2],
    /// Which way she faces (degrees, 0 = east, 90 = north).
    yaw: f32,
    /// The camera: how far, looking down how much, round from straight behind her, its lens, how high it looks on her, and
    /// to her side; and where it ends (eased there) when it moves.
    cam: [f32; 6],
    #[serde(default)]
    to: Option<[f32; 6]>,
    /// The upright picture's own.
    #[serde(default)]
    tall: Option<[f32; 6]>,
    #[serde(default)]
    tall_to: Option<[f32; 6]>,
    /// 1: jogging, 2: flat out.
    #[serde(default)]
    go: u8,
    #[serde(default)]
    slow: f32,
    #[serde(default)]
    wind: [f32; 3],
    /// Keys, and when: ("1", 0.5), (" ", 1.0) (seconds of her own time).
    #[serde(default)]
    press: Vec<(char, f32)>,
}

/// TAKES=list.json: films each take in the list into `dir`, all in one land.
fn takes(list: &str, tall: bool, mut r: Renderer, mut g: Game, dir: &std::path::Path) {
    use hearth_game::input::Control;
    use std::io::Write;
    use winit::keyboard::KeyCode as K;
    let list: Vec<Take> = serde_json::from_str(&std::fs::read_to_string(list).expect("the takes")).expect("the takes");
    let (w, h) = if tall { (1080u32, 1920u32) } else { (1920u32, 1080u32) };
    let mut shooter = hearth_game::ui::Shooter::new(&mut r);
    for t in &list {
        if !t.hero.is_empty() {
            let c: hearth_game::creator::Character = serde_json::from_str(&std::fs::read_to_string(&t.hero).expect("the character")).expect("the character");
            let mut new = Hero::new(&mut r, &c).expect("the character");
            let p = g.world.resource_mut::<Play>().unwrap();
            let motion = std::path::PathBuf::from(std::env::var("MOTION").unwrap_or("../motion".into()));
            new.learn(&[motion.join("ual1.glb"), motion.join("ual2.glb")]).expect("her moves");
            p.hero = new;
        }
        let e = {
            let p = g.world.resource_mut::<Play>().unwrap();
            let q = Vec3::new((t.at[0] * crate::FT) as f32, (t.at[1] * crate::FT) as f32, 9000.0);
            let z = p.place.stand(q) + 0.1;
            (p.at, p.yaw, p.heads, p.speed, p.picked) = (q.truncate().extend(z), t.yaw.to_radians(), Some(t.yaw.to_radians()), 0.0, None);
            p.hero.breeze = Vec3::from(t.wind);
            (p.walker, q.truncate().extend(z + TALL))
        };
        g.world.get_mut::<Transform>(e.0).unwrap().translation = e.1;
        let file = dir.join(format!("{}{}.mp4", t.name, if tall { "-tall" } else { "" }));
        let mut c = std::process::Command::new("ffmpeg").args(["-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{w}x{h}"), "-r", "30", "-i", "-", "-c:v", "libx264", "-crf", "14", "-preset", "fast", "-pix_fmt", "yuv420p"]).arg(&file).stdin(std::process::Stdio::piped()).spawn().expect("ffmpeg");
        let mut into = c.stdin.take().unwrap();
        let slow = t.slow.max(1.0);
        let (dt, every) = if slow > 1.0 { (1.0 / 30.0 / slow, 1) } else { (1.0 / 60.0, 2) };
        let (from, to) = if tall { (t.tall.unwrap_or(t.cam), t.tall_to.or(t.to.filter(|_| t.tall.is_none()))) } else { (t.cam, t.to) };
        let whole = (t.secs * 30.0) as i32 * every;
        // (a moment first for the grass, the trees and her hair to settle)
        for k in -90..whole {
            let clock = k as f32 * dt;
            let u = (k.max(0) as f32 / whole as f32).clamp(0.0, 1.0);
            let u = u * u * (3.0 - 2.0 * u);
            let v: [f32; 6] = std::array::from_fn(|i| from[i] + to.map_or(0.0, |b| (b[i] - from[i]) * u));
            let cams: Vec<Entity> = g.world.query::<Orbit>().map(|(e, _)| e).collect();
            for c in cams {
                let o = g.world.get_mut::<Orbit>(c).unwrap();
                (o.distance, o.pitch, o.yaw, o.min_distance, o.max_distance, o.turn, o.min_pitch, o.keep_clear) = (v[0], v[1], t.yaw - 90.0 + v[2], 0.3, 80.0, 0.0, -60.0, false);
                let side = (o.yaw).to_radians();
                o.look_at = Vec3::new(side.cos() * v[5], side.sin() * v[5], v[4]);
                if let Some(s) = g.world.get_mut::<View>(c) { s.fov = v[3] }
            }
            let i = g.world.resource_mut::<Input>().unwrap();
            i.set(Control::Key(K::KeyW), t.go > 0 && k > -60);
            i.set(Control::Key(K::ShiftLeft), t.go > 1);
            for (key, at) in &t.press {
                let on = clock >= *at && clock < at + 0.06_f32.max(dt * 2.5);
                let key = match key { '1' => Control::Key(K::Digit1), '2' => Control::Key(K::Digit2), '3' => Control::Key(K::Digit3), '4' => Control::Key(K::Digit4), 'j' => Control::Key(K::Space), 't' => Control::Key(K::KeyT), _ => Control::Mouse(winit::event::MouseButton::Left) };
                i.set(key, on);
            }
            g.tick(if k < 0 { 1.0 / 60.0 } else { dt });
            if k >= 0 && k % every == 0 {
                into.write_all(&shooter.shoot(&mut g, &mut r, 1).expect("a frame")).expect("the film");
            } else {
                RendererJobs::run(&mut g.world, &mut r);
            }
        }
        drop(into);
        c.wait().expect("ffmpeg");
        println!("took {}", file.display());
    }
}

/// The open fires near the eye: tongues of light that swell, narrow and go out as they rise, and a spark now and then.
fn burn(fires: &[(Vec3, f32, f32)], eye: Vec3, time: f32, out: &mut Vec<Particle>) {
    let mut near: Vec<(f32, &(Vec3, f32, f32))> = fires.iter().map(|f| (f.0.distance(eye), f)).filter(|f| f.0 < 220.0).collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (away, (at, r, h)) in near.into_iter().take(36) {
        let own = at.x * 0.37 + at.y * 0.71;
        let n = if away < 45.0 { 26 } else { 12 };
        for k in 0..n {
            let seed = (own + k as f32 * 12.9898).sin() * 43758.547;
            let (a, q) = (seed.fract().abs(), (seed * 0.137).fract().abs());
            let life = time * (1.15 + 0.7 * q) + a * 7.0;
            let t = life.fract();
            // (each time round from another place in the bowl)
            let turn = (life.floor() * 2.4 + k as f32 * 1.9).rem_euclid(std::f32::consts::TAU);
            let from = r * 0.62 * q.sqrt() * (1.0 - t).powf(0.8);
            let sway = (time * 3.1 + own + t * 4.0).sin() * r * 0.22 * t;
            let p = *at + Vec3::new(turn.cos() * from + sway, turn.sin() * from + sway * 0.4, h * (0.08 + 0.95 * t * (0.55 + 0.45 * a)));
            let size = r * (1.25 * (1.0 - t).powf(0.75) + 0.10);
            let heat = (1.0 - t).powf(1.3) * (12.0 / n as f32).max(0.5);
            out.push(Particle { position: p, size, color: [2.6 * heat, (1.25 * (1.0 - t) + 0.22) * heat, 0.26 * (1.0 - t).powi(2) * heat, 0.8], rotation: 0.0 });
        }
        if away < 45.0 {
            for k in 0..3 {
                let life = time * 0.45 + own + k as f32 * 0.37;
                let t = life.fract();
                let a = life.floor() * 2.4 + k as f32;
                out.push(Particle { position: *at + Vec3::new(a.cos() * r * (0.3 + t) + (time * 2.0 + a).sin() * 0.1, a.sin() * r * (0.3 + t), h * (0.6 + 1.6 * t)), size: 0.03, color: [6.0 * (1.0 - t), 2.4 * (1.0 - t), 0.5 * (1.0 - t), 1.0 - t], rotation: 0.0 });
            }
        }
    }
}

/// Pictures of her face and of what's in her hand, for the screen.
fn pose(p: &mut Play, r: &mut Renderer, like: &Scene) {
    if p.torch.is_none() {
        let round = hearth_render::shapes::cylinder(14);
        if let (Ok(a), Ok(b)) = (r.add_mesh(&round), r.add_mesh(&round)) {
            let of = |c: [f32; 3]| Material { color: [c[0], c[1], c[2], 1.0], roughness: 0.9, ..Material::default() };
            p.torch = Some([(a, of([0.16, 0.085, 0.04])), (b, of([0.05, 0.035, 0.03]))]);
        }
    }
    let held: Vec<bool> = p.hero.part_names().map(|(_, n)| n.starts_with("held_")).collect();
    let (all, mut still) = p.hero.parts(Vec3::ZERO, 0.0);
    if let Some(h) = &p.pack.hands[0].1 { if let Some(at) = p.hero.in_hand(Vec3::ZERO, 0.0, h.grip) { h.draw(at, &mut still) } }
    let own = p.pack.hands[0].1.is_none();
    let of = |arm: bool| -> Vec<_> { all.iter().zip(&held).filter(|(_, h)| **h == arm).map(|(o, _)| o.clone()).collect() };
    let mut like = Scene { sun: like.sun, post: like.post, ..Scene::default() };
    // (lit from in front of her, whatever the hour)
    let tall = p.hero.hips_high() * 1.70;
    let (face, ahead) = p.hero.face(Vec3::ZERO, 0.0).unwrap_or((Vec3::new(0.03, 0.0, tall * 0.93), Vec3::X));
    // (from a little to one side of where she's looking, level with her eyes)
    let from = Quat::from_rotation_z(-0.36) * ahead.with_z(ahead.z * 0.5).normalize_or(Vec3::X);
    if let Some(s) = &mut like.sun { s.direction = -(Quat::from_rotation_z(0.75) * ahead.with_z(0.0).normalize_or(Vec3::X) + Vec3::Z * 0.7).normalize() }
    let cam = |eye: Vec3, target: Vec3, fov: f32| hearth_render::Camera { eye, target, fov, near: 0.05, far: 60.0, ..like.camera };
    p.photos[0] = crate::hud::photo(r, &like, of(false), Vec::new(), cam(face + from * 1.62, face, 15.5), [0.20, 0.21, 0.36], 256).map(|q| q.0);
    if let Some((guard, tip)) = p.hero.blade(Vec3::ZERO, 0.0) {
        let hilt = guard + (guard - tip) * 0.42;
        let (mid, along) = ((hilt + tip) * 0.5, (tip - hilt).normalize_or(Vec3::Z));
        // (the blade across the picture, a little up: seen from its side, the picture turned to it)
        let side = along.cross(Vec3::Z).normalize_or(Vec3::Y);
        let far = (tip - hilt).length() * 2.3;
        let mut c = cam(mid + side * far, mid, 28.0);
        c.up = (side.cross(along) * -1.0 + along * 0.32).normalize();
        p.photos[1] = crate::hud::photo(r, &like, if own { of(true) } else { Vec::new() }, still, c, [0.032, 0.040, 0.092], 512).map(|q| q.0);
    }
}

impl Play {
    /// Whether anything of hers wants changing on the graphics card.
    fn kits_out(&self) -> bool {
        let k = &self.pack;
        let hand = |s: crate::things::Spot| self.life.0.bag.iter().find(|t| t.on && t.spot() == Some(s)).map_or("", |t| t.design.as_str());
        hand(crate::things::Spot::Main) != k.hands[0].0 || hand(crate::things::Spot::Off) != k.hands[1].0 || !k.want.is_empty() || k.cutting.is_some() || !k.old.is_empty() || clothes_key(&self.life.0.bag) != k.wears
    }
}

fn clothes_key(bag: &[crate::things::Thing]) -> String {
    let (n, own) = cut_names(bag);
    n.join("+") + if own { ";own" } else { ";cut" }
}

/// Puts what she's chosen in her hands and on her, and takes the bag's pictures, one a frame.
fn kit_out(w: &mut World, r: &mut Renderer) {
    use crate::things::{Spot, FIRST_BLADE};
    use hearth_game::gear::Held;
    let Some(mut p) = w.remove_resource::<Play>() else { return };
    for (left, what) in std::mem::take(&mut p.pack.old) {
        if left > 0 { p.pack.old.push((left - 1, what)) } else { match what { Ok(h) => h.leave(r), Err(h) => h.leave(r) } }
    }
    let first = p.pack.character.as_ref().map(|c| c.held.clone()).unwrap_or_default();
    let spec = |d: &str| if d == FIRST_BLADE { first.clone() } else { d.to_string() };
    for (k, spot) in [Spot::Main, Spot::Off].into_iter().enumerate() {
        let want = p.life.0.bag.iter().find(|t| t.on && t.spot() == Some(spot)).cloned();
        let design = want.as_ref().map(|t| t.design.clone()).unwrap_or_default();
        if design == p.pack.hands[k].0 { continue }
        if let Some(old) = p.pack.hands[k].1.take() { p.pack.old.push((4, Ok(old))) }
        let new = if design.is_empty() || spec(&design).is_empty() { None } else { Held::new(r, &spec(&design)).map_err(|e| eprintln!("{design}: {e}")).ok() };
        if k == 0 {
            p.hero.reaches(new.as_ref().map_or(0.0, |h| h.top));
            p.edge = want.as_ref().map_or(crate::arms::Edge::Crushes, |t| t.edge());
            if let Some(a) = p.hero.acting.as_mut() { a.haste = want.as_ref().map_or(1.15, |t| t.quick()) }
            p.posed = false;
        }
        p.pack.hands[k] = (design, new);
    }
    // clothes: cut on a thread, then put on her all at once
    let key = clothes_key(&p.life.0.bag);
    if let Some((of, rx)) = &p.pack.cutting {
        match rx.try_recv() {
            Ok(Ok((file, moves))) => {
                let of = of.clone();
                if let Some(c) = p.pack.character.clone() {
                    match hearth_game::creator::Hero::from_fitted(r, file, &c) {
                        Ok(mut h) => {
                            let mut a = hearth_game::moves::Acting::new(moves);
                            a.haste = p.hero.acting.as_ref().map_or(1.0, |a| a.haste);
                            h.acting = Some(a);
                            (h.riding, h.carries) = (p.hero.riding, p.hero.carries);
                            h.reaches(p.pack.hands[0].1.as_ref().map_or(0.0, |h| h.top));
                            let old = std::mem::replace(&mut p.hero, h);
                            p.pack.old.push((4, Err(old)));
                            p.posed = false;
                        }
                        Err(e) => eprintln!("her clothes: {e}"),
                    }
                }
                (p.pack.wears, p.pack.cutting) = (of, None);
            }
            Ok(Err(e)) => { let of = of.clone(); eprintln!("her clothes: {e}"); p.pack.tell("That can't be put on"); (p.pack.wears, p.pack.cutting) = (of, None) }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => { eprintln!("her clothes: the cutting stopped"); (p.pack.wears, p.pack.cutting) = (of.clone(), None) }
            Err(_) => {}
        }
    } else if key != p.pack.wears {
        if let Some(c) = p.pack.character.clone() {
            let (names, own) = cut_names(&p.life.0.bag);
            let skins = p.pack.skins.clone();
            let (tx, rx) = channel();
            std::thread::spawn(move || {
                let t = std::time::Instant::now();
                let names: Vec<&str> = names.iter().map(|n| n.as_str()).collect();
                let motion = std::path::PathBuf::from(std::env::var("MOTION").unwrap_or("../motion".into()));
                let made = hearth_game::creator::Hero::fitted(&c, &names, own, &skins, false).and_then(|f| { let m = hearth_game::creator::Hero::moves_for(&f, &[motion.join("ual1.glb"), motion.join("ual2.glb")])?; Ok((f, m)) });
                eprintln!("cut {} in {:.1} s", names.join("+"), t.elapsed().as_secs_f32());
                let _ = tx.send(made);
            });
            p.pack.cutting = Some((key, rx));
        } else { p.pack.wears = key }
    }
    // a picture
    if let Some(d) = p.pack.want.pop() {
        if let (Ok(h), Some(s)) = (Held::new(r, &spec(&d)), w.resource::<WholeScene>()) {
            let shield = d.starts_with("shields");
            let mid = h.grip + Vec3::Y * (h.top + h.low) * 0.5;
            let long = h.top - h.low;
            // (a long one runs off the corners, as it's drawn: near enough to see what it is)
            let shown = if shield { long * 1.10 } else { (long * 0.86).min(1.10) };
            let mid = if shield || long < 1.3 { mid } else { h.grip + Vec3::Y * (h.top - shown * 0.62) };
            let mut like = Scene { sun: s.0.sun, ..Scene::default() };
            if let Some(s) = &mut like.sun { (s.direction, s.color, s.intensity) = (Vec3::new(0.35, -0.55, -0.75).normalize(), [1.0, 0.96, 0.90], 1.9) }
            let far = shown * 0.5 / (9.0f32).to_radians().tan();
            let up = if shield { Vec3::Y } else { Quat::from_rotation_z(0.68) * Vec3::Y };
            let cam = hearth_render::Camera { eye: mid + Vec3::new(0.0, 0.0, far), target: mid, up, fov: 18.0, near: 0.05, far: 60.0, ..s.0.camera };
            let mut still = Vec::new();
            h.draw(Mat4::IDENTITY, &mut still);
            if let Some(img) = crate::hud::cutout(r, &like, still, cam, 220) { p.pack.fresh.push((d.clone(), img)) }
            h.leave(r);
        }
    }
    w.insert_resource(p);
}

/// The bag's screen: opened and shut, moved about in, and what's asked of it done.
fn bag_open(p: &mut Play, w: &mut World, dt: f32, boats: bool) {
    use crate::bag::Cell;
    p.pack.says.1 += dt;
    p.pack.got.iter_mut().for_each(|g| g.2 += dt);
    p.pack.got.retain(|g| g.2 < 4.0);
    let i = |n: &str| w.resource::<Input>().is_some_and(|i| i.pressed(n));
    let (key, up, down, left, right, pick, compare, drop) = (i("bag"), i("say up"), i("say down"), i("say left"), i("say right"), i("interact"), i("compare"), i("drop"));
    let filter = (0..7).find(|k| i(&format!("filter {}", k + 1)));
    if key && (p.pack.open || !p.busy()) && p.fight.down.is_none() {
        if !p.pack.open && (boats || p.herd.ridden.is_some() || p.swim.on) { p.kit.refuse("Not just now: stand on your own feet first"); return }
        p.pack.open = !p.pack.open;
        if p.pack.open {
            let camera = match p.pack.camera { Some(c) => c, None => w.spawn_named("bag camera", Transform::default()) };
            p.pack.camera = Some(camera);
            w.insert(camera, View { fov: 34.0, near: 0.08, far: 30_000.0 });
            if let Some(c) = w.resource_mut::<Cameras>() { c.blend_to(camera, 0.35) }
            steady(w, true);
            (p.pack.sure, p.pack.did) = (None, Default::default());
        } else { end_talk(w, p.seen) }
        return;
    }
    if !p.pack.open { return }
    if p.fight.hurt < 0.1 || p.fight.down.is_some() { p.pack.open = false; end_talk(w, p.seen); return }
    // she stands on the left of the picture, seen from in front
    let ahead = Vec3::new(p.yaw.cos(), p.yaw.sin(), 0.0);
    let clear = w.resource::<hearth_physics::Physics>().and_then(|f| f.ray(p.at + Vec3::Z * 1.3, ahead, 4.9, Some(p.walker))).map_or(4.7, |h| (h.1 - 0.25).clamp(1.5, 4.7));
    let eye = p.at + ahead * clear + Vec3::Z * 1.60;
    let fov = 2.0 * (1.44 / clear).atan();
    let aside = (0.49 * 1.7778 * (fov * 0.5).tan()).atan();
    let look = (Quat::from_rotation_z(-aside) * -ahead).normalize();
    if let Some(c) = p.pack.camera {
        if let Some(t) = w.get_mut::<Transform>(c) { (t.translation, t.rotation) = (eye, hearth_game::cameras::look_rotation(eye, eye + look)) }
        if let Some(v) = w.get_mut::<View>(c) { v.fov = fov.to_degrees() }
    }
    // moved about in
    let did = std::mem::take(&mut p.pack.did);
    if let Some(f) = did.filter.or(filter) { (p.pack.filter, p.pack.on, p.pack.first, p.pack.sure) = (f, 0, 0, None) }
    let cells = p.cells();
    let was = p.pack.on;
    let n = cells.len();
    let mut on = p.pack.on as i32 + right as i32 - left as i32 + 6 * (down as i32 - up as i32);
    if let Some(o) = did.over.filter(|o| *o < n) { on = o as i32 }
    if on >= 0 && (on as usize) < n { p.pack.on = on as usize }
    p.pack.on = p.pack.on.min(n.saturating_sub(1));
    if p.pack.on != was { p.pack.sure = None }
    let rows = n.div_ceil(6);
    p.pack.first = (p.pack.first as i32 + did.wheel).clamp(0, rows.saturating_sub(5) as i32) as usize;
    if left || right || up || down { p.pack.first = p.pack.first.clamp((p.pack.on / 6).saturating_sub(4), p.pack.on / 6) }
    if compare { p.pack.compare = !p.pack.compare }
    if let Some(s) = did.off { if let Some(t) = p.life.0.bag.iter_mut().find(|t| t.on && t.spot() == Some(s)) { t.on = false; p.life.1 = true } }
    let Some(cell) = cells.get(p.pack.on).copied() else { return };
    if pick || did.clicked {
        match cell {
            Cell::Thing(k) if p.life.0.bag[k].is_food() => {
                if p.fight.health >= WHOLE { p.pack.tell("You're not hurt") } else {
                    p.kit.eat();
                    p.life.0.bag[k].n -= 1;
                    if p.life.0.bag[k].n == 0 { p.life.0.bag.remove(k); }
                    p.life.1 = true;
                    p.pack.tell("That's better");
                }
            }
            Cell::Thing(k) => match Play::put_on(&mut p.life.0.bag, k) { Ok(()) => p.life.1 = true, Err(why) => p.pack.tell(why) },
            Cell::Potions => if p.fight.health >= WHOLE { p.pack.tell("You're not hurt") } else { p.life.0.potions -= 1; p.life.1 = true; p.kit.drink() },
            Cell::Torches => if p.kit.torch(&mut p.life.0.torches) { p.life.1 = true },
        }
    }
    if drop {
        if let Cell::Thing(k) = cell {
            let t = &p.life.0.bag[k];
            if t.design == crate::things::OWN || t.design == crate::things::FIRST_BLADE { p.pack.tell("No. That one's yours") }
            else if (t.grade >= 2 || t.on) && p.pack.sure != Some(k) { p.pack.sure = Some(k); p.pack.tell("Press it again to leave it behind for good") }
            else {
                let left = t.name();
                if t.n > 1 { p.life.0.bag[k].n -= 1 } else { p.life.0.bag.remove(k); }
                (p.pack.sure, p.life.1) = (None, true);
                p.pack.tell(format!("Left behind: {left}"));
            }
        } else { p.pack.tell("Better to keep those") }
    }
    // (pictures it'll want)
    let shown: Vec<String> = p.life.0.bag.iter().filter(|t| matches!(t.spot(), Some(crate::things::Spot::Main | crate::things::Spot::Off))).map(|t| t.design.clone()).collect();
    for d in shown { if p.pack.had.insert(d.clone()) { p.pack.want.push(d) } }
}

/// Draws it, and notes what the pointer did.
fn bag_shown(ctx: &egui::Context, w: &mut World) {
    let pad = w.resource::<Input>().is_some_and(|i| i.gamepad);
    let Some(p) = w.resource_mut::<Play>() else { return };
    let id = egui::Id::new("neverdeep things");
    let mut kept = ctx.data(|m| m.get_temp::<crate::bag::Pictures>(id)).unwrap_or_default();
    for (d, i) in p.pack.fresh.drain(..) { kept.insert(d.clone(), ctx.load_texture(d, i, egui::TextureOptions::LINEAR)); }
    ctx.data_mut(|m| m.insert_temp(id, kept.clone()));
    let cells = p.cells();
    let now = p.sum();
    let then = match cells.get(p.pack.on) {
        Some(crate::bag::Cell::Thing(k)) if p.life.0.bag[*k].spot().is_some() && !p.life.0.bag[*k].on => { let mut b = p.life.0.bag.clone(); Play::put_on(&mut b, *k).ok().map(|_| crate::things::sum(&b, p.life.0.potions, p.life.0.torches)) }
        _ => None,
    };
    let says = if p.pack.says.1 < 2.6 { p.pack.says.0.clone() } else if p.pack.cutting.is_some() { "Getting changed\u{2026}".into() } else { String::new() };
    let d = crate::bag::Shown { bag: &p.life.0.bag, cells: &cells, filter: p.pack.filter, on: p.pack.on, first_row: p.pack.first, compare: p.pack.compare, now: &now, then, crowns: p.purse, counts: (p.life.0.potions, p.life.0.torches), says: &says, pad };
    let mut did = crate::bag::show(ctx, &d, &kept);
    // (the pointer picks only when it's moved, so the keys can too)
    let moved = ctx.input(|i| i.pointer.delta() != egui::Vec2::ZERO);
    if !moved && !did.clicked { did.over = None }
    p.pack.did = did;
}

/// In by the front door she's at, or out by it.
fn through_the_door(w: &mut World, r: &mut Renderer) {
    let Some(mut p) = w.remove_resource::<Play>() else { return };
    if !p.posed && p.frames > 40 && p.hero.acting.as_ref().is_some_and(|a| a.free()) {
        p.posed = true;
        if let Some(s) = w.resource::<WholeScene>() {
            pose(&mut p, r, &s.0);
        }
    }
    if let (Some(k), Some(homes)) = (p.knock.take(), p.place.country().map(|g| g.homes.clone())) {
        let cams: Vec<Entity> = w.query::<Orbit>().map(|(e, _)| e).collect();
        let was = cams.first().and_then(|c| w.get_mut::<Orbit>(*c)).map_or(3.9, |o| o.distance);
        let to = match p.inside.take() {
            Some(i) => {
                p.helm = false;
                let far = i.far;
                p.folk.go_home();
                let (at, yaw, old) = i.leave(w);
                if let Some(m) = w.resource_mut::<MoreObjects>() {
                    m.0.retain(|o| !old.contains(&o.mesh));
                }
                for m in old {
                    r.remove_mesh(m);
                }
                p.picked = None;
                Some((at, yaw, far))
            }
            None => (if let Some(c) = crate::voyage::Craft::ALL.into_iter().find(|c| c.door() == k) { homes.aboard(c, p.at) } else if k == crate::colossus::GATE {
                if let Some(c) = p.trip.colossus.as_mut().filter(|c| c.outside.is_none()) {
                    c.outside = crate::deep::Deep::new(r, &c.kept.clone());
                }
                p.gate_step().and_then(|(at, yaw)| homes.gate(at, yaw)) } else { homes.doors.get(k).cloned() }).and_then(|d| homes.enter(w, r, k, &d)).map(|(mut i, at, yaw)| {
                i.far = was;
                p.folk.invite(&i.folk, i.seed, p.at);
                if let Some(c) = i.craft {
                    p.outside = Some(crate::voyage::Outside::new(r, c, i.place, &i.hull));
                }
                p.inside = Some(i);
                (at, yaw, 2.9)
            }),
        };
        if let Some((at, yaw, far)) = to {
            (p.at, p.yaw, p.speed) = (at, yaw, 0.0);
            if let Some(t) = w.get_mut::<Transform>(p.walker) {
                t.translation = at + Vec3::Z * (TALL + 0.05);
            }
            if let Some(k) = w.get_mut::<Walker>(p.walker) {
                k.fall = 0.0;
            }
            if let Some(t) = w.get_mut::<Transform>(p.seen) {
                t.translation = at;
            }
            for c in cams {
                if let Some(o) = w.get_mut::<Orbit>(c) {
                    (o.yaw, o.pitch, o.distance) = (yaw.to_degrees() - 90.0, 9.0, far);
                }
            }
        }
    }
    w.insert_resource(p);
}
