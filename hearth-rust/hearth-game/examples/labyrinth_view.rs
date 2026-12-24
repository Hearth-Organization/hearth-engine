//! Draws a labyrinth floor laid out by hand in a file (halls, rooms, carved blocks and chasms, torches, views; Neverdeep's
//! `data/labyrinths/*.json`): the halls and rooms are dug out of solid rock with `terrain_cuts::GroundCuts` (the same
//! digging as craters and tunnels, solid for physics), lit only by torches, seen from the third-person camera.
//!
//! cargo run --release -p hearth-game --example labyrinth_view -- floor.json out-folder [view,view...]

use glam::{Mat4, Vec2, Vec3};
use hearth_game::terrain_cuts::{noise3, CutEdit, GroundCuts};
use hearth_render::{Camera, Fog, Material, MaterialKind, MeshData, Object, PointLight, Post, Renderer, Scene, Vertex};
use serde::Deserialize;

#[path = "labyrinth_parts/kit.rs"]
mod kit;
#[path = "labyrinth_parts/sculpt.rs"]
mod sculpt;

#[derive(Deserialize, Clone)]
struct Hall {
    from: [f32; 3],
    to: [f32; 3],
    radius: f32,
    floor: f32,
    /// Built of carved stone (a vaulted roof, a masonry tunnel), not natural rock.
    #[serde(default)]
    carved: bool,
}
#[derive(Deserialize, Clone)]
struct Room {
    at: [f32; 3],
    radius: f32,
    /// A natural cavern with rough walls (0.1..0.4) instead of a smooth round room.
    #[serde(default)]
    rough: f32,
}
/// A stalagmite (up from the floor) or stalactite (`down`, hanging from the roof): rock piled ball on ball.
#[derive(Deserialize, Clone)]
struct Spire {
    at: [f32; 3],
    height: f32,
    radius: f32,
    #[serde(default)]
    down: bool,
}
/// A rope-and-plank bridge from end to end (it sags in the middle).
#[derive(Deserialize, Clone)]
struct Bridge {
    from: [f32; 3],
    to: [f32; 3],
    width: f32,
    /// A strand of silk instead of planks and ropes: a pale ribbon `width` wide that gives off a faint light.
    #[serde(default)]
    silk: bool,
}
/// A cluster of glowing crystals, growing up (or `down` from a roof).
#[derive(Deserialize, Clone)]
struct Crystals {
    at: [f32; 3],
    count: u32,
    size: f32,
    color: [f32; 3],
    #[serde(default)]
    down: bool,
}
/// Still water: its middle (the surface's height) and size.
#[derive(Deserialize, Clone)]
struct Pool {
    center: [f32; 3],
    size: [f32; 2],
    /// The water's own colour where it's deep (a glowing pool's tint); dark green-blue by default.
    #[serde(default)]
    color: Option<[f32; 3]>,
    /// Which way and how fast it flows (metres a second), for an underground river.
    #[serde(default)]
    flow: Option<[f32; 2]>,
}
/// A box of mist (a chasm's smoke, a cavern's haze), lit by the lamps in it.
#[derive(Deserialize, Clone)]
struct Mist {
    center: [f32; 3],
    half: [f32; 3],
    density: f32,
    color: [f32; 3],
}
#[derive(Deserialize, Clone)]
struct Block {
    min: [f32; 3],
    max: [f32; 3],
    /// Rock put back (a bridge, a level floor, a pillar) instead of dug out.
    #[serde(default)]
    fill: bool,
    /// A natural rift (a chasm, a sunken pool) with broken walls this many metres deep, in rock not carved stone.
    #[serde(default)]
    rough: f32,
    /// What it is ("a tomb", "the Old Mine: its floor"): rock put back under a cave's floor is natural ground.
    #[serde(default)]
    what: String,
    /// Built stone whatever its size (a great mausoleum, a temple), or never (natural rock put back): unset, small
    /// filled blocks count as built.
    #[serde(default)]
    built: Option<bool>,
}
/// A natural tunnel winding through points (a burrow, a side cave): rough balls dug along the way.
#[derive(Deserialize, Clone)]
struct Burrow {
    points: Vec<[f32; 3]>,
    radius: f32,
    #[serde(default)]
    rough: f32,
}
/// A ladder down a rock wall: from `top`, going down `depth` metres, set against the wall found toward `toward`.
#[derive(Deserialize, Clone)]
struct Ladder {
    top: [f32; 3],
    depth: f32,
    toward: [f32; 2],
}
#[derive(Deserialize, Clone)]
struct Stair {
    from: [f32; 3],
    to: [f32; 3],
    width: f32,
    height: f32,
}
/// A carved stone doorway: two pillars and a round arch of blocks, standing on the floor below `at`, facing along
/// `facing` (the way you walk through it).
#[derive(Deserialize, Clone)]
struct Arch {
    at: [f32; 3],
    facing: [f32; 2],
    width: f32,
    height: f32,
}
/// A rope hanging from an anchor (an iron spike) straight down `length` metres.
#[derive(Deserialize, Clone)]
struct Rope {
    top: [f32; 3],
    length: f32,
}
/// Glowing molten rock (the bottom of a chasm): its middle and size.
#[derive(Deserialize, Clone)]
struct Lava {
    center: [f32; 3],
    size: [f32; 2],
}
/// A carved round column standing on the floor below `at`: plinth, moulded base, fluted shaft, capital. Its height
/// runs to the roof when 0. `broken` (0..1) keeps only that share of the shaft, snapped off, its drums lying beside.
#[derive(Deserialize, Clone)]
struct Pillar {
    at: [f32; 3],
    radius: f32,
    #[serde(default)]
    height: f32,
    #[serde(default)]
    broken: f32,
    /// Which way a broken column's drums fell (x, y).
    #[serde(default)]
    fall: Option<[f32; 2]>,
}
/// Water falling from a hole in the roof: from `top` down to `bottom` (the water or floor it lands in), this wide.
#[derive(Deserialize, Clone)]
struct Falls {
    top: [f32; 3],
    bottom: f32,
    width: f32,
    /// Molten rock pouring instead of water: its glow (red, green, blue).
    #[serde(default)]
    glow: Option<[f32; 3]>,
}
/// A rolling stone door (a great millstone that rolls across a tunnel to seal it), standing on the floor below `at`,
/// its flat faces toward `facing` (the way along the tunnel).
#[derive(Deserialize, Clone)]
struct DoorStone {
    at: [f32; 3],
    facing: [f32; 2],
    radius: f32,
}
/// A market stall standing on the floor below `at`, its counter toward `facing`: four posts, a counter with goods on
/// it, a sloping cloth awning in `color`, crates and a barrel beside it.
#[derive(Deserialize, Clone)]
struct Stall {
    at: [f32; 3],
    facing: [f32; 2],
    width: f32,
    color: [f32; 3],
    /// What it sells (fruit, greens, bread, pots, cloth, fish); unset: one of them by its place in the list.
    #[serde(default)]
    goods: Option<String>,
}
/// Paved ground: the floor inside this box (x, y low and high) laid with cobbles.
#[derive(Deserialize, Clone)]
struct Paving {
    min: [f32; 2],
    max: [f32; 2],
}
/// A string of paper lanterns hung between two points, sagging, `count` lanterns along it.
#[derive(Deserialize, Clone)]
struct Garland {
    from: [f32; 3],
    to: [f32; 3],
    count: u32,
    #[serde(default)]
    color: Option<[f32; 3]>,
}
#[derive(Deserialize, Clone)]
struct View {
    eye: [f32; 3],
    look: [f32; 3],
    /// The light the player carries: "torch" (warm, flickering, in hand) or "magic" (a cool orb floating ahead).
    #[serde(default)]
    carry: Option<String>,
    /// Keep the eye where it's given (on a bridge, over a drop) instead of standing it on the rock below.
    #[serde(default)]
    float: bool,
}
/// One camera move for a video: from one framing to another over `frames` frames (eased at both ends).
#[derive(Deserialize, Clone)]
struct Move {
    name: String,
    eye: [f32; 3],
    look: [f32; 3],
    to_eye: [f32; 3],
    to_look: [f32; 3],
    frames: usize,
    #[serde(default)]
    float: bool,
    #[serde(default)]
    carry: Option<String>,
    #[serde(default)]
    fov: Option<f32>,
}
/// Monsters round a place: names and how many of each.
#[derive(Deserialize, Clone)]
pub struct Spawn {
    pub at: [f32; 3],
    #[serde(default)]
    pub radius: f32,
    pub folk: Vec<(String, u32)>,
}
#[derive(Deserialize, Clone)]
pub struct Dweller {
    pub at: [f32; 3],
    #[serde(default)]
    pub trade: String,
    #[serde(default)]
    pub people: String,
}
/// A way in or down: where, which way it faces (degrees, 0 east), and where it goes.
#[derive(Deserialize, Clone)]
struct Way {
    at: [f32; 3],
    #[serde(default)]
    facing: f32,
    #[serde(default, alias = "from")]
    to: String,
    #[serde(default)]
    what: String,
    /// Shut till this is done somewhere else on the floor.
    #[serde(default)]
    opened_by: Option<Opener>,
}
#[derive(Deserialize, Clone)]
struct Opener {
    #[serde(default)]
    what: String,
    at: [f32; 3],
}
#[derive(Deserialize, Clone)]
pub struct Floor {
    pub name: String,
    pub cell: f32,
    /// Who lives there: monsters by place, people by trade; what's hidden; the ways in and down.
    #[serde(default)]
    pub spawns: Vec<Spawn>,
    #[serde(default)]
    pub people: Vec<Dweller>,
    #[serde(default)]
    pub chests: Vec<[f32; 3]>,
    #[serde(default)]
    way_in: Vec<Way>,
    #[serde(default)]
    ways_down: Vec<Way>,
    /// Town houses built on the floor (plaster, timber, tiled roofs, lit windows).
    #[serde(default)]
    houses: Vec<kit::House>,
    #[serde(default)]
    paving: Vec<Paving>,
    /// Carved halls dressed: tiled floors, trim, pilasters and niches, columns, a dais with an altar and statue.
    #[serde(default)]
    dress: Vec<kit::Dress>,
    /// Great roots and trunks drawn as wood over their rock.
    #[serde(default)]
    trunks: Vec<kit::Trunk>,
    /// Sculpted things (a skull, a spine): tubes blended into one surface, hollows cut out, in bone.
    #[serde(default)]
    sculpts: Vec<sculpt::Sculpt>,
    /// Plants and pebbles over the floor.
    #[serde(default)]
    cover: Vec<kit::Cover>,
    /// Wooden stairs winding round a trunk or up a shaft.
    #[serde(default)]
    helices: Vec<kit::Helix>,
    halls: Vec<Hall>,
    rooms: Vec<Room>,
    /// Carved boxes after the halls and rooms, in order: halls with flat walls, chasms, and rock put back.
    #[serde(default)]
    blocks: Vec<Block>,
    torches: Vec<[f32; 3]>,
    /// Glows without a flame (x, y, z, red, green, blue): light from deep in a chasm, crystals, magma.
    #[serde(default)]
    glows: Vec<Vec<f32>>,
    /// Boulders and rubble (x, y, z, radius): rock added after everything is dug.
    #[serde(default)]
    rocks: Vec<Vec<f32>>,   // [x, y, z, radius] or [x, y, z, radius, rough]
    #[serde(default)]
    spires: Vec<Spire>,
    #[serde(default)]
    bridges: Vec<Bridge>,
    #[serde(default)]
    crystals: Vec<Crystals>,
    #[serde(default)]
    pools: Vec<Pool>,
    #[serde(default)]
    mist: Vec<Mist>,
    #[serde(default)]
    lava: Vec<Lava>,
    #[serde(default)]
    burrows: Vec<Burrow>,
    #[serde(default)]
    ladders: Vec<Ladder>,
    #[serde(default)]
    ropes: Vec<Rope>,
    /// Torches lying where they were dropped or thrown (x, y, z above the floor: they fall to it).
    #[serde(default)]
    dropped: Vec<[f32; 3]>,
    #[serde(default)]
    arches: Vec<Arch>,
    /// What's left of earlier adventurers (x, y, z above the floor): bones, a skull, a rusted blade, a shield.
    #[serde(default)]
    remains: Vec<[f32; 3]>,
    /// Stone coffins (x, y, z above the floor, turn in degrees): a carved box with its lid, some lids pushed aside.
    #[serde(default)]
    coffins: Vec<[f32; 4]>,
    /// Iron fire bowls on legs (x, y, z above the floor; red, green, blue of the fire).
    #[serde(default)]
    braziers: Vec<[f32; 6]>,
    /// Giant glowing mushrooms (x, y, z above the floor, height, cap radius, red, green, blue of the glow).
    #[serde(default)]
    mushrooms: Vec<[f32; 8]>,
    /// Glowing lichen on the walls and roof seen from a point (x, y, z, how far to look, how many patches, red, green, blue).
    #[serde(default)]
    lichen: Vec<[f32; 8]>,
    /// Glowing roots hanging from the roof above a point (x, y, z, spread, how many, red, green, blue, and optionally
    /// the longest root in metres: 17 unless given).
    #[serde(default)]
    roots: Vec<Vec<f32>>,
    /// The floor's faint all-round light (red, green, blue); unset is the usual near-black.
    #[serde(default)]
    ambient: Option<[f32; 3]>,
    /// Light given back by the rock (0 = none, 1 = normal): each lamp and glow's light that meets the walls and roof
    /// is sent on as soft, wide light from where it landed, so the rock's shape reads round the glows; nothing in the
    /// air shines, only the rock is lit.
    #[serde(default)]
    bounce: f32,
    /// The natural rock's colour, multiplied into its picture (red, green, blue); unset keeps the grey-brown stone.
    #[serde(default)]
    rock_tint: Option<[f32; 3]>,
    /// Lamps light the haze (unset: yes). Off for a floor lit mostly by broad glows (molten rock): the brightest
    /// lamps are the ones that light the haze, and each broad glow hung in it as a pale ball.
    #[serde(default)]
    fog_lamps: Option<bool>,
    /// The natural rock's pattern: unset for the usual plates and cracks, "basalt" for flat dark plates split by deep
    /// cracks (the fire floors).
    #[serde(default)]
    rock_style: Option<String>,
    /// Carved stone's colour (walls, floors, columns, arches), multiplied into its picture; unset keeps it as is.
    #[serde(default)]
    stone_tint: Option<[f32; 3]>,
    /// How big carved stone's blocks and flags are (1 = as on the upper floors; 2 = twice the size, for vast halls).
    #[serde(default)]
    stone_scale: Option<f32>,
    /// The air's haze (red, green, blue, thickness per metre); unset is the usual dark haze (0.005), which hides
    /// anything past a few hundred feet. A vast cavern sets it thinner so its far side shows.
    #[serde(default)]
    haze: Option<[f32; 4]>,
    #[serde(default)]
    pillars: Vec<Pillar>,
    /// Old glyphs carved round each whole column glow this colour (red, green, blue), lighting the vault above.
    #[serde(default)]
    rune_glow: Option<[f32; 3]>,
    #[serde(default)]
    falls: Vec<Falls>,
    #[serde(default)]
    door_stones: Vec<DoorStone>,
    #[serde(default)]
    stalls: Vec<Stall>,
    #[serde(default)]
    garlands: Vec<Garland>,
    /// Carved stairs: from `from` (the top step's floor) down to `to` (the bottom step's floor), this wide and high.
    #[serde(default)]
    stairs: Vec<Stair>,
    views: std::collections::BTreeMap<String, View>,
}

fn hash(x: i64, y: i64, k: u64) -> f32 {
    let mut h = (x as u64).wrapping_mul(0x9E3779B97F4A7C15) ^ (y as u64).wrapping_mul(0xC2B2AE3D27D4EB4F) ^ k.wrapping_mul(0x165667B19E3779F9);
    h ^= h >> 31;
    h = h.wrapping_mul(0xD6E8FEB86659FD93);
    h ^= h >> 32;
    (h & 0xFFFFFF) as f32 / 0xFFFFFF as f32
}

/// A seamless stone picture: blocks of rock in a few greys, dark cracks between, grit.
fn stone(n: usize, base: [f32; 3], cells: i64, k: u64) -> Vec<u8> {
    let mut out = vec![0u8; n * n * 4];
    for j in 0..n {
        for i in 0..n {
            let (u, v) = (i as f32 / n as f32 * cells as f32, j as f32 / n as f32 * cells as f32);
            // nearest and second-nearest cell points (wrapping): flat stones and the cracks between them
            let (mut d1, mut d2, mut id) = (9.0f32, 9.0f32, 0.0);
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let (cx, cy) = (u.floor() as i64 + dx, v.floor() as i64 + dy);
                    let (wx, wy) = (cx.rem_euclid(cells), cy.rem_euclid(cells));
                    let p = (cx as f32 + hash(wx, wy, k), cy as f32 + hash(wx, wy, k + 1));
                    let d = ((p.0 - u).powi(2) + (p.1 - v).powi(2)).sqrt();
                    if d < d1 {
                        d2 = d1;
                        d1 = d;
                        id = hash(wx, wy, k + 2);
                    } else if d < d2 {
                        d2 = d;
                    }
                }
            }
            let crack = ((d2 - d1) / 0.06).clamp(0.0, 1.0);
            let grit = hash(i as i64, j as i64, k + 9) * 0.12;
            let shade = (0.78 + id * 0.34 + grit) * (0.35 + 0.65 * crack);
            for c in 0..3 {
                out[(j * n + i) * 4 + c] = ((base[c] * shade).clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8;
            }
            out[(j * n + i) * 4 + 3] = 255;
        }
    }
    out
}

/// Something painted or worked out once, however many tiles ask for it.
fn once<T: Clone + Send + 'static>(key: &str, make: impl FnOnce() -> T) -> T {
    static KEPT: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, Box<dyn std::any::Any + Send>>>> = std::sync::OnceLock::new();
    let kept = KEPT.get_or_init(Default::default);
    if let Some(v) = kept.lock().unwrap().get(key).and_then(|b| b.downcast_ref::<T>()) {
        return v.clone();
    }
    let v = make();
    kept.lock().unwrap().insert(key.into(), Box::new(v.clone()));
    v
}

/// What only the graphics card can make, made before any tile is.
#[derive(Clone)]
pub struct Fixed {
    rock_shader: hearth_render::MaterialShaderId,
    lava: Material,
}

impl Fixed {
    pub fn new(r: &mut Renderer, floor: &Floor) -> Fixed {
        let (_, _, mean) = match floor.rock_style.as_deref() {
            Some("basalt") => once("basalt", || kit::rock_paint_basalt(1024)),
            Some("fine") => once("fine", || kit::rock_paint_fine(1024)),
            _ => once("rock paint", || kit::rock_paint(1024)),
        };
        Fixed { rock_shader: r.add_material_shader(&kit::rock_shader(mean)).expect("the rock's shader"), lava: r.lava_material(hearth_render::looks::Lava { glow: [9.0, 2.6, 0.5], flow: 0.15, plate: 1.4, heat: 0.4 }).expect("the lava look") }
    }
}

type Picture = (std::sync::Arc<Vec<u8>>, u32, u32, Option<hearth_render::DataKind>);

/// Stands in for the graphics card while a tile's made on another thread: keeps the meshes and pictures it's given.
struct Draft {
    fixed: Fixed,
    meshes: Vec<MeshData>,
    pictures: Vec<Picture>,
}

impl Draft {
    fn add_mesh(&mut self, m: &MeshData) -> Result<hearth_render::MeshId, String> {
        self.meshes.push(m.clone());
        Ok(hearth_render::MeshId::stand_in(self.meshes.len() as u32 - 1))
    }
    fn add_texture(&mut self, rgba: &[u8], w: u32, h: u32) -> Result<hearth_render::TextureId, String> {
        self.pictures.push((std::sync::Arc::new(rgba.to_vec()), w, h, None));
        Ok(hearth_render::TextureId::stand_in(self.pictures.len() as u32 - 1))
    }
    fn add_data_texture(&mut self, rgba: &[u8], w: u32, h: u32, kind: hearth_render::DataKind) -> Result<hearth_render::TextureId, String> {
        self.pictures.push((std::sync::Arc::new(rgba.to_vec()), w, h, Some(kind)));
        Ok(hearth_render::TextureId::stand_in(self.pictures.len() as u32 - 1))
    }
}

/// The rooms of a house you can walk into: their middle, what's in them, their lamps.
pub type Rooms = (Vec3, Vec<Object>, Vec<PointLight>);

/// A piece of a floor (or the whole of one), made, before it's on the graphics card.
pub struct Made {
    objects: Vec<Object>,
    pub lights: Vec<PointLight>,
    rooms: Vec<Rooms>,
    /// The rock's own surface, to walk on and bump into.
    pub rock: (Vec<Vec3>, Vec<[u32; 3]>),
    meshes: Vec<MeshData>,
    pictures: Vec<Picture>,
}

/// The same on the graphics card.
pub struct Placed {
    pub objects: Vec<Object>,
    pub lights: Vec<PointLight>,
    pub rooms: Vec<Rooms>,
    pub meshes: Vec<hearth_render::MeshId>,
}

/// Pictures already on the graphics card, by what's in them.
pub type Pictures = std::collections::HashMap<u64, hearth_render::TextureId>;

impl Made {
    pub fn place(self, r: &mut Renderer, known: &mut Pictures) -> Placed {
        use std::hash::{Hash, Hasher};
        let meshes: Vec<hearth_render::MeshId> = self.meshes.iter().map(|m| r.add_mesh(m).expect("a piece of the floor")).collect();
        let pictures: Vec<hearth_render::TextureId> = self.pictures.iter().map(|(p, w, h, kind)| {
            let mut key = std::collections::hash_map::DefaultHasher::new();
            (p.as_slice(), w, h, kind.is_some()).hash(&mut key);
            *known.entry(key.finish()).or_insert_with(|| match kind { Some(k) => r.add_data_texture(p, *w, *h, *k), None => r.add_texture(p, *w, *h) }.expect("a picture"))
        }).collect();
        let real = |o: Object| -> Object {
            let mut o = o;
            if let Some(k) = o.mesh.stands_in() {
                o.mesh = meshes[k as usize];
            }
            let m = &mut o.material;
            for t in [&mut m.texture, &mut m.normal_map, &mut m.metal_rough_map, &mut m.emissive_map, &mut m.height_map, &mut m.occlusion_map] {
                if let Some(k) = t.and_then(|t| t.stands_in()) {
                    *t = Some(pictures[k as usize]);
                }
            }
            o
        };
        Placed { objects: self.objects.into_iter().map(real).collect(), lights: self.lights, rooms: self.rooms.into_iter().map(|(c, o, l)| (c, o.into_iter().map(real).collect(), l)).collect(), meshes }
    }
}

impl Floor {
    pub fn read(path: &std::path::Path) -> Result<Floor, String> {
        serde_json::from_str(&std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Its lowest and highest digging (metres).
    pub fn depths(&self) -> (f32, f32) {
        let mut z = (f32::MAX, f32::MIN);
        let mut add = |lo: f32, hi: f32| z = (z.0.min(lo), z.1.max(hi));
        self.halls.iter().for_each(|h| add(h.from[2].min(h.to[2]) - h.radius, h.from[2].max(h.to[2]) + h.radius));
        self.rooms.iter().for_each(|r| add(r.at[2] - r.radius * (1.0 + r.rough), r.at[2] + r.radius * (1.0 + r.rough)));
        self.blocks.iter().filter(|b| !b.fill).for_each(|b| add(b.min[2] - b.rough, b.max[2] + b.rough));
        self.burrows.iter().for_each(|b| b.points.iter().for_each(|p| add(p[2] - b.radius * 1.4, p[2] + b.radius * 1.4)));
        self.stairs.iter().for_each(|s| add(s.from[2].min(s.to[2]), s.from[2].max(s.to[2]) + s.height));
        (z.0, z.1.min(-1.0))
    }

    /// What stands in the square `b` (x, y low; high), and the digging that shapes it. (Something belongs to the square its
    /// middle is in.)
    pub fn piece(&self, b: [f32; 4]) -> Floor {
        let on = |x: f32, y: f32| x >= b[0] && x < b[2] && y >= b[1] && y < b[3];
        let at = |p: &[f32]| on(p[0], p[1]);
        let over = |lo: [f32; 2], hi: [f32; 2], pad: f32| lo[0] - pad < b[2] && hi[0] + pad > b[0] && lo[1] - pad < b[3] && hi[1] + pad > b[1];
        let span = |a: &[f32; 3], c: &[f32; 3], pad: f32| over([a[0].min(c[0]), a[1].min(c[1])], [a[0].max(c[0]), a[1].max(c[1])], pad);
        let mid = |a: &[f32; 3], c: &[f32; 3]| on((a[0] + c[0]) / 2.0, (a[1] + c[1]) / 2.0);
        let mut f = self.clone();
        f.halls.retain(|h| span(&h.from, &h.to, h.radius + 3.0));
        f.rooms.clear();
        f.burrows.clear();
        f.rocks.clear();
        f.spires.clear();
        f.blocks.retain(|k| span(&k.min, &k.max, 3.0));
        f.stairs.retain(|k| span(&k.from, &k.to, k.width + 3.0));
        f.paving.retain(|p| over(p.min, p.max, 1.0));
        f.houses.retain(|h| at(&h.at));
        f.dress.retain(|d| mid(&d.min, &d.max));
        f.trunks.retain(|t| t.points.first().is_some_and(|p| at(p)));
        f.sculpts.retain(|t| t.parts.first().and_then(|p| p.points.first()).is_some_and(|p| at(p)));
        f.cover.retain(|c| at(&c.center));
        f.helices.retain(|h| at(&h.center));
        f.torches.retain(|t| at(t));
        f.glows.retain(|t| at(t));
        f.bridges.retain(|k| mid(&k.from, &k.to));
        f.crystals.retain(|c| at(&c.at));
        f.pools.clear();
        f.mist.clear();
        f.lava.retain(|l| at(&l.center));
        f.ladders.retain(|l| at(&l.top));
        f.ropes.retain(|l| at(&l.top));
        f.dropped.retain(|l| at(l));
        f.arches.retain(|l| at(&l.at));
        f.remains.retain(|l| at(l));
        f.coffins.retain(|l| at(l));
        f.braziers.retain(|l| at(l));
        f.mushrooms.retain(|l| at(l));
        f.lichen.retain(|l| at(l));
        f.roots.retain(|l| at(l));
        f.pillars.retain(|l| at(&l.at));
        f.falls.retain(|l| at(&l.top));
        f.door_stones.retain(|l| at(&l.at));
        f.stalls.retain(|l| at(&l.at));
        f.garlands.retain(|k| mid(&k.from, &k.to));
        f.views.clear();
        f
    }

    /// Its still and running water: middle (the surface's height) and size.
    pub fn pools_at(&self) -> impl Iterator<Item = (Vec3, Vec2)> + '_ {
        self.pools.iter().map(|p| (p.center.into(), p.size.into()))
    }
    pub fn lava_at(&self) -> impl Iterator<Item = (Vec3, Vec2)> + '_ {
        self.lava.iter().map(|p| (p.center.into(), p.size.into()))
    }
    /// Every way in and down: where, where to, whether it goes down, which way it faces (radians).
    pub fn ways(&self) -> impl Iterator<Item = (Vec3, &str, bool, f32)> + '_ {
        self.way_in.iter().map(|w| (w, false)).chain(self.ways_down.iter().map(|w| (w, true))).map(|(w, down)| (Vec3::from(w.at), w.to.as_str(), down, w.facing.to_radians()))
    }
    /// The ways down that are shut: which, what opens it, and where that is.
    pub fn locks(&self) -> impl Iterator<Item = (Vec3, &str, Vec3)> + '_ {
        self.ways_down.iter().filter_map(|w| w.opened_by.as_ref().map(|o| (Vec3::from(w.at), o.what.as_str(), Vec3::from(o.at))))
    }
    /// What the way down at a spot is called.
    pub fn called(&self, at: Vec3) -> &str {
        self.ways_down.iter().find(|w| Vec3::from(w.at) == at).map_or("", |w| w.what.as_str())
    }
    /// What can be stood on or walked into that isn't the rock itself: the rope bridges' decks and the columns.
    pub fn standing(&self) -> MeshData {
        let mut m = MeshData::default();
        for b in &self.bridges {
            let (a, c) = (Vec3::from(b.from), Vec3::from(b.to));
            let len = a.distance(c);
            let side = (c - a).cross(Vec3::Z).normalize_or(Vec3::X);
            let at = |t: f32| a + (c - a) * t - Vec3::Z * len * 0.06 * (std::f32::consts::PI * t).sin();
            let n = ((len / 1.5) as usize).max(4);
            for k in 0..n {
                let (p, q) = (at(k as f32 / n as f32), at((k + 1) as f32 / n as f32));
                add_box(&mut m, (p + q) * 0.5 - Vec3::Z * 0.06, (q - p) * 0.52, side * b.width * 0.5, Vec3::Z * 0.10);
            }
        }
        for p in &self.pillars {
            let (tall, r) = (if p.height > 0.0 { p.height } else { 40.0 } * if p.broken > 0.0 { p.broken } else { 1.0 }, p.radius);
            let c = Vec3::from(p.at) + Vec3::Z * (tall * 0.5 - 2.0);
            // (two boxes crossed: near enough to round to slide along)
            for t in [0.0f32, std::f32::consts::FRAC_PI_4] {
                let x = Vec3::new(t.cos(), t.sin(), 0.0) * r * 0.93;
                add_box(&mut m, c, x, Vec3::new(-x.y, x.x, 0.0), Vec3::Z * (tall * 0.5 + 2.0));
            }
        }
        m
    }
    /// Each ladder: its top (in the open, beside the wall it hangs on), how far down it goes, and which way the wall is.
    pub fn climbs(&self) -> impl Iterator<Item = (Vec3, f32, Vec2)> + '_ {
        self.ladders.iter().map(|l| (Vec3::from(l.top), l.depth, Vec2::from(l.toward).normalize_or_zero()))
    }
    /// Somewhere to stand when no way in is marked.
    pub fn first_view(&self) -> (Vec3, f32) {
        self.views.values().next().map(|v| { let (e, l) = (Vec3::from(v.eye), Vec3::from(v.look)); (e, (l.y - e.y).atan2(l.x - e.x)) }).unwrap_or_default()
    }

    /// The air of the place with nothing in it: its dark, haze, mist and water.
    pub fn air(&self) -> Scene {
        Scene {
            camera: Camera { fov: 62.0, near: 0.1, far: 2000.0, ..Camera::default() },
            sun: None,
            ambient: self.ambient.unwrap_or([0.05, 0.05, 0.09]),
            clear: [0.0, 0.0, 0.0, 1.0],
            shadows: false,
            fog: Some({ let h = self.haze.unwrap_or([0.04, 0.03, 0.05, 0.005]); Fog { color: [h[0], h[1], h[2]], density: h[3], height_falloff: 0.0, base_height: 0.0, max: 0.85, sun_glow: 0.0 } }),
            volumetric: hearth_render::VolumetricFog { quality: if std::env::var("NO_VOL").is_ok() { hearth_render::FogQuality::Off } else { hearth_render::FogQuality::Medium }, distance: 160.0, forward: 0.6, brightness: 1.4, lamps: std::env::var("NO_FOG_LAMPS").is_err() && self.fog_lamps.unwrap_or(true) },
            fog_volumes: self.mist.iter().map(|m| hearth_render::FogVolume { center: m.center, half_size: m.half, density: m.density, color: m.color, soft: m.half[0].min(m.half[1]).min(m.half[2]) * 0.7 }).collect(),
            // cave water: still and clear, a mirror for the roof and the lamps, soft ripples, foam only at the edges
            water: self
                .pools
                .iter()
                .map(|p| hearth_render::Water {
                    center: Vec3::from(p.center),
                    size: p.size,
                    color: p.color.unwrap_or([0.01, 0.05, 0.07]),
                    absorb: [0.5, 0.12, 0.08],
                    flow: p.flow.unwrap_or([0.0, 0.0]),
                    ripples: if p.flow.is_some() { 0.8 } else { 0.35 },
                    ripple_size: 1.2,
                    roughness: 0.05,
                    caustics: 0.35,
                    planar: true,
                    foam: 0.35,
                    ..Default::default()
                })
                .collect(),
            post: Post { ink: std::env::var("INK").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0), flat_tone: true, bloom: 0.35, bloom_threshold: 0.8, saturation: 1.05, contrast: 1.08, warmth: 0.08, vignette: 0.25, ao: if std::env::var("NO_AO").is_ok() { 0.0 } else { 0.8 }, smooth_edges: std::env::var("NO_FXAA").is_err(), reflections: 0.0, bounce: 0.0, ..Post::default() },
            ..Scene::default()
        }
    }
}

/// A small bright ball of light to carry.
pub fn orb(r: &mut Renderer) -> Object {
    let mesh = r.add_mesh(&ball(0.055)).expect("a ball");
    Object { mesh, transform: Mat4::IDENTITY, material: Material { color: [0.8, 0.9, 1.0, 1.0], emissive: [1.7, 2.3, 3.2], kind: MaterialKind::Toon, ink: false, no_shadow: true, ..Material::default() } }
}

/// The rock with everything dug out of it (solid everywhere below z 0).
pub fn dig(floor: &Floor) -> GroundCuts {
    // the rock: solid everywhere below the ground above (z 0), the halls and rooms dug out of it
    let mut cuts = GroundCuts::new(floor.cell);
    for h in &floor.halls {
        cuts.cut(CutEdit::Tunnel { from: h.from, to: h.to, radius: h.radius, floor: h.floor });
    }
    for r in &floor.rooms {
        cuts.cut(if r.rough > 0.0 { CutEdit::Cave { at: r.at, radius: r.radius, rough: r.rough } } else { CutEdit::Dig { at: r.at, radius: r.radius } });
    }
    for b in &floor.blocks {
        cuts.cut(if b.fill { CutEdit::FillBox { min: b.min, max: b.max } } else if b.rough > 0.0 { CutEdit::Rift { min: b.min, max: b.max, rough: b.rough } } else { CutEdit::DigBox { min: b.min, max: b.max } });
    }
    for st in &floor.stairs {
        // one carved box per step, each a little lower: flat treads, a stepped ceiling
        let (a, c) = (Vec3::from(st.from), Vec3::from(st.to));
        let run = Vec2::new(c.x - a.x, c.y - a.y);
        let n = (run.length() / 0.9).ceil().max(1.0) as usize;
        let dir = run.normalize_or_zero();
        let side = Vec2::new(-dir.y, dir.x);
        for k in 0..n {
            let t0 = k as f32 / n as f32;
            let t1 = (k + 1) as f32 / n as f32;
            let p0 = Vec2::new(a.x, a.y) + run * t0;
            let p1 = Vec2::new(a.x, a.y) + run * t1;
            let floor_z = a.z + (c.z - a.z) * t0;
            let corners = [p0 + side * st.width * 0.5, p0 - side * st.width * 0.5, p1 + side * st.width * 0.5, p1 - side * st.width * 0.5];
            let lo = corners.iter().fold(Vec2::splat(f32::MAX), |m, p| m.min(*p));
            let hi = corners.iter().fold(Vec2::splat(f32::MIN), |m, p| m.max(*p));
            cuts.cut(CutEdit::DigBox { min: [lo.x, lo.y, floor_z], max: [hi.x, hi.y, floor_z + st.height] });
        }
    }
    for b in &floor.burrows {
        for w in b.points.windows(2) {
            let (a, c) = (Vec3::from(w[0]), Vec3::from(w[1]));
            let n = (a.distance(c) / (b.radius * 0.6)).ceil().max(1.0) as usize;
            for k in 0..n {
                let p = a + (c - a) * (k as f32 / n as f32);
                cuts.cut(if b.rough > 0.0 { CutEdit::Cave { at: p.to_array(), radius: b.radius, rough: b.rough } } else { CutEdit::Dig { at: p.to_array(), radius: b.radius } });
            }
        }
        if let Some(l) = b.points.last() {
            cuts.cut(CutEdit::Cave { at: *l, radius: b.radius, rough: b.rough });
        }
    }
    for r in &floor.rocks {
        cuts.cut(CutEdit::Boulder { at: [r[0], r[1], r[2]], radius: r[3], rough: r.get(4).copied().unwrap_or(0.35) });
    }
    for sp in &floor.spires {
        // balls getting smaller toward the tip, close enough to merge into one tapering tooth (spaced by the
        // base's size they showed as a string of beads near the tip), leaning a little as it goes
        let lean = Vec3::new(hash(sp.at[0] as i64, sp.at[1] as i64, 3) - 0.5, hash(sp.at[1] as i64, sp.at[0] as i64, 5) - 0.5, 0.0) * sp.radius * 0.5;
        let mut h = 0.0f32;
        let mut k = 0i64;
        while h <= sp.height {
            let t = h / sp.height.max(0.01);
            let r = sp.radius * (1.0 - t * 0.88);
            let wob = Vec3::new(hash(k, 1, 3) - 0.5, hash(k, 2, 3) - 0.5, 0.0) * r * 0.25;
            let c = Vec3::from(sp.at) + Vec3::Z * (if sp.down { -1.0 } else { 1.0 }) * h + lean * t * t + wob;
            cuts.cut(CutEdit::Boulder { at: c.to_array(), radius: r, rough: 0.2 });
            h += (r * 0.45).max(0.25);
            k += 1;
        }
    }
    cuts
}

/// Makes a floor, or the piece of it in `whole` (x, y, z low; x, y, z high); only what's rock in `keep` (x, y low; high) is
/// kept, so pieces beside each other don't overlap.
pub fn build(floor: &Floor, cuts: &GroundCuts, whole: Option<[f32; 6]>, keep: Option<[f32; 4]>, fixed: &Fixed) -> Made {
    let ground = |_x: f32, _y: f32| 0.0f32;
    let mut draft = Draft { fixed: fixed.clone(), meshes: Vec::new(), pictures: Vec::new() };
    let r = &mut draft;
    let t0 = std::time::Instant::now();
    let Some((s, field)) = cuts.surface_within(&ground, 20.0, whole) else {
        assert!(keep.is_some(), "the floor fits (fewer than 16 million voxels)");
        return Made { objects: Vec::new(), lights: Vec::new(), rooms: Vec::new(), rock: Default::default(), meshes: Vec::new(), pictures: Vec::new() };
    };
    eprintln!("{}: {} triangles in {:.1?}", floor.name, s.indices.len() / 3, t0.elapsed());
    if let Ok(map) = std::env::var("MAP") {
        // a plan from above: every floor you can stand on (surface facing up with rock under it), its height per
        // half-metre square, the highest where floors lie over each other; rock left empty (NaN). Writes <MAP>.f32 (rows
        // from the south, little-endian) and <MAP>.json (where it lies).
        let res = 0.5f32;
        let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
        for p in &s.positions {
            if p.z < -0.3 {
                lo = lo.min(Vec2::new(p.x, p.y));
                hi = hi.max(Vec2::new(p.x, p.y));
            }
        }
        let (nx, ny) = (((hi.x - lo.x) / res).ceil() as usize + 1, ((hi.y - lo.y) / res).ceil() as usize + 1);
        let mut grid = vec![f32::NAN; nx * ny];
        for t in s.indices.chunks(3) {
            let (a, b, c) = (s.positions[t[0] as usize], s.positions[t[1] as usize], s.positions[t[2] as usize]);
            let n = (b - a).cross(c - a).normalize_or_zero();
            let m = (a + b + c) / 3.0;
            if n.z.abs() < 0.55 || m.z > -0.3 {
                continue;
            }
            if !(cuts.field_at(&ground, m + Vec3::Z * 0.4) > 0.0 && cuts.field_at(&ground, m - Vec3::Z * 0.4) <= 0.0) {
                continue;
            }
            let to = |p: Vec3| Vec2::new((p.x - lo.x) / res, (p.y - lo.y) / res);
            let (pa, pb, pc) = (to(a), to(b), to(c));
            let (x0, x1) = (pa.x.min(pb.x).min(pc.x).floor().max(0.0) as usize, (pa.x.max(pb.x).max(pc.x).ceil() as usize).min(nx - 1));
            let (y0, y1) = (pa.y.min(pb.y).min(pc.y).floor().max(0.0) as usize, (pa.y.max(pb.y).max(pc.y).ceil() as usize).min(ny - 1));
            let area = (pb - pa).perp_dot(pc - pa);
            if area.abs() < 1e-6 {
                continue;
            }
            for y in y0..=y1 {
                for x in x0..=x1 {
                    let q = Vec2::new(x as f32, y as f32);
                    let (w0, w1) = ((pc - pb).perp_dot(q - pb) / area, (pa - pc).perp_dot(q - pc) / area);
                    let w2 = 1.0 - w0 - w1;
                    if w0 < -0.02 || w1 < -0.02 || w2 < -0.02 {
                        continue;
                    }
                    let z = a.z * w0 + b.z * w1 + c.z * w2;
                    let g = &mut grid[y * nx + x];
                    if g.is_nan() || z > *g {
                        *g = z;
                    }
                }
            }
        }
        let bytes: Vec<u8> = grid.iter().flat_map(|v| v.to_le_bytes()).collect();
        std::fs::write(format!("{map}.f32"), bytes).expect("the map");
        std::fs::write(format!("{map}.json"), format!("{{\"nx\": {nx}, \"ny\": {ny}, \"x0\": {}, \"y0\": {}, \"res\": {res}}}", lo.x, lo.y)).expect("the map's place");
        eprintln!("map {nx}x{ny} written to {map}.f32");
        std::process::exit(0);
    }

    // walls, roof and floor in stone; only what's underground
    let mut nrm = vec![Vec3::ZERO; s.positions.len()];
    for t in s.indices.chunks(3) {
        let (a, b, c) = (s.positions[t[0] as usize], s.positions[t[1] as usize], s.positions[t[2] as usize]);
        let f = (b - a).cross(c - a);
        for &k in t {
            nrm[k as usize] += f;
        }
    }
    // how open each point is (light from all round, baked), for the rock's shader in the first picture coordinate
    let t_open = std::time::Instant::now();
    let open = kit::openness(&field, &s.positions, &nrm);
    eprintln!("openness baked in {:.1?}", t_open.elapsed());
    let verts: Vec<Vertex> = s.positions.iter().zip(&nrm).zip(&open).map(|((p, n), o)| {
        let n = n.normalize_or_zero();
        Vertex { pos: p.to_array(), normal: n.to_array(), uv: [*o, 0.0] }
    }).collect();
    let paved = |m: Vec3| floor.paving.iter().any(|pv| m.x > pv.min[0] && m.x < pv.max[0] && m.y > pv.min[1] && m.y < pv.max[1]);
    let mut paving_idx: Vec<u32> = Vec::new();
    let mut rock: Vec<u32> = Vec::new();
    let (mut walls, mut flags, mut natural, mut loose): (Vec<u32>, Vec<u32>, Vec<u32>, Vec<u32>) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for t in s.indices.chunks(3) {
        let m = (s.positions[t[0] as usize] + s.positions[t[1] as usize] + s.positions[t[2] as usize]) / 3.0;
        if m.z > -1.0 || keep.is_some_and(|k| m.x < k[0] || m.x >= k[2] || m.y < k[1] || m.y >= k[3]) {
            continue; // the ground above: not seen from down here (or another tile's)
        }
        rock.extend_from_slice(t);
        // carved stone inside the dug boxes (halls), natural rock everywhere else
        // (and the faces of small built blocks: tombs, plinths, walls, a guardian's body, in dressed stone, not the
        // natural rock's plates and cracks, which made them look like crumpled paper)
        let built = |b: &&Block| b.fill && b.rough == 0.0 && b.built.unwrap_or(!b.what.ends_with("its floor") && !b.what.ends_with("'s floor") && (b.max[0] - b.min[0]).max(b.max[1] - b.min[1]) < 30.0) && (0..3).all(|i| m[i] > b.min[i] - 0.3 && m[i] < b.max[i] + 0.3);
        let carved = floor.blocks.iter().any(|b| (!b.fill && b.rough == 0.0 && (0..3).all(|i| m[i] > b.min[i] - 0.6 && m[i] < b.max[i] + 0.6)) || built(&b))
            || floor.halls.iter().any(|h| {
                let (a, c) = (Vec3::from(h.from), Vec3::from(h.to));
                let t = ((m - a).dot(c - a) / (c - a).length_squared().max(1e-4)).clamp(0.0, 1.0);
                h.carved && (a + (c - a) * t).distance(m) < h.radius + 0.8
            })
            || floor.stairs.iter().any(|st| {
                let (a, c) = (Vec3::from(st.from), Vec3::from(st.to));
                let ab = Vec2::new(c.x - a.x, c.y - a.y);
                let t = ((Vec2::new(m.x - a.x, m.y - a.y)).dot(ab) / ab.length_squared().max(1e-4)).clamp(0.0, 1.0);
                let on = Vec2::new(a.x, a.y) + ab * t;
                on.distance(Vec2::new(m.x, m.y)) < st.width * 0.5 + 0.7 && m.z > a.z.min(c.z) - 1.0 && m.z < a.z.max(c.z) + st.height + 1.0
            });
        let up = (nrm[t[0] as usize] + nrm[t[1] as usize] + nrm[t[2] as usize]).normalize_or_zero().z;
        if up > 0.8 && paved(m) { paving_idx.extend_from_slice(t) } else if carved && up > 0.8 { flags.extend_from_slice(t) } else if carved { walls.extend_from_slice(t) } else if up > 0.8 { loose.extend_from_slice(t) } else { natural.extend_from_slice(t) }
    }

    let toon = |c: [f32; 3]| Material { color: [c[0], c[1], c[2], 1.0], roughness: 0.9, kind: MaterialKind::Toon, ink: false, ..Material::default() };
    let wall_tex = r.add_texture(&once("ashlar(512)", || self::ashlar(512)), 512, 512).expect("carved stone");
    let flag_tex = r.add_texture(&once("stone(512, [0.36, 0.33, 0.31], 5, 7)", || self::stone(512, [0.36, 0.33, 0.31], 5, 7)), 512, 512).expect("flagstone");
    let rock_tex = r.add_texture(&once("rock(512)", || self::rock(512)), 512, 512).expect("rock");
    let gravel_tex = r.add_texture(&once("gravel(512)", || self::gravel(512)), 512, 512).expect("gravel");
    let flame = r.add_mesh(&ball(0.11)).unwrap();
    let tongues = r.add_mesh(&fire_tongues()).unwrap();
    let shade = Some([0.30, 0.26, 0.40]);
    let mut objs = Vec::new();
    let tint = floor.rock_tint.unwrap_or([1.0, 1.0, 1.0]);
    let stone = floor.stone_tint.unwrap_or([1.0, 1.0, 1.0]);
    let block_scale = floor.stone_scale.unwrap_or(1.0);
    let _ = (rock_tex, gravel_tex);
    for (idx, tex, c) in [(walls, wall_tex, stone), (flags, flag_tex, stone)] {
        if !idx.is_empty() {
            let uv_scale = 3.0 * block_scale;
            objs.push(Object { mesh: r.add_mesh(&MeshData { vertices: verts.clone(), indices: idx, ..MeshData::default() }).unwrap(), transform: Mat4::IDENTITY, material: Material { texture: Some(tex), shade, uv_scale, ink: false, ..toon(c) } });
        }
    }
    // natural rock, walls and floor: painted plates and cracks from three sides, light from all round baked in
    let (rock_col, rock_nm, rock_mean) = match floor.rock_style.as_deref() { Some("basalt") => once("basalt", || kit::rock_paint_basalt(1024)), Some("fine") => once("fine", || kit::rock_paint_fine(1024)), _ => once("rock paint", || kit::rock_paint(1024)) };
    if let Ok(file) = std::env::var("ROCK_DUMP") {
        // the rock's picture and its bumps side by side, to judge them without a render
        let mut both = vec![0u8; 2048 * 1024 * 4];
        for y in 0..1024 {
            both[y * 2048 * 4..y * 2048 * 4 + 4096].copy_from_slice(&rock_col[y * 4096..y * 4096 + 4096]);
            both[y * 2048 * 4 + 4096..(y + 1) * 2048 * 4].copy_from_slice(&rock_nm[y * 4096..y * 4096 + 4096]);
        }
        image::save_buffer(&file, &both, 2048, 1024, image::ColorType::Rgba8).expect("saving");
        std::process::exit(0);
    }
    let rock_paint = r.add_texture(&rock_col, 1024, 1024).expect("painted rock");
    let rock_bumps = r.add_data_texture(&rock_nm, 1024, 1024, hearth_render::DataKind::Normal).expect("rock's bumps");
    let _ = rock_mean;
    let rock_shader = r.fixed.rock_shader;
    let rock_mat = Material { emissive_map: Some(rock_paint), normal_map: Some(rock_bumps), normal_strength: 0.0, shader: Some(rock_shader), shade, ink: false, ..toon(tint) };
    // OLD_ROCK=1: the plain striped rock from before (to compare the frame cost)
    let old_rock = std::env::var("OLD_ROCK").is_ok();
    for (idx, old_tex) in [(natural, rock_tex), (loose, gravel_tex)] {
        if !idx.is_empty() {
            let mat = if old_rock { Material { texture: Some(old_tex), shade, uv_scale: 3.0, ..toon(tint) } } else { rock_mat };
            objs.push(Object { mesh: r.add_mesh(&MeshData { vertices: verts.clone(), indices: idx, ..MeshData::default() }).unwrap(), transform: Mat4::IDENTITY, material: mat });
        }
    }
    if !paving_idx.is_empty() {
        let (cob, cob_nm) = once("cobbles", || kit::cobbles(512));
        let cob_tex = r.add_texture(&cob, 512, 512).expect("cobbles");
        let cob_bumps = r.add_data_texture(&cob_nm, 512, 512, hearth_render::DataKind::Normal).expect("cobbles' bumps");
        objs.push(Object { mesh: r.add_mesh(&MeshData { vertices: verts.clone(), indices: paving_idx, ..MeshData::default() }).unwrap(), transform: Mat4::IDENTITY, material: Material { texture: Some(cob_tex), normal_map: Some(cob_bumps), normal_strength: 1.0, uv_scale: 3.4, shade, ink: false, ..toon(stone) } });
    }
    // rope bridges: planks on a sagging line, posts at each end, hand ropes
    let wood = toon([0.42, 0.28, 0.17]);
    let rope = toon([0.62, 0.52, 0.36]);
    for b in &floor.bridges {
        let (a, c) = (Vec3::from(b.from), Vec3::from(b.to));
        let along = (c - a).normalize_or_zero();
        let side = along.cross(Vec3::Z).normalize_or_zero();
        let len = a.distance(c);
        let sag = len * 0.06;
        let at = |t: f32| a + (c - a) * t - Vec3::Z * sag * (std::f32::consts::PI * t).sin();
        if b.silk {
            // a flat ribbon along the sag, thickest in the middle, a little twisted
            let mut strand = MeshData::default();
            let n = ((len / 0.5) as usize).max(4);
            for k in 0..n {
                let (t0, t1) = (k as f32 / n as f32, (k + 1) as f32 / n as f32);
                let (p0, p1) = (at(t0), at(t1));
                let tm = (t0 + t1) * 0.5;
                let w = b.width * 0.5 * (0.6 + 0.4 * (std::f32::consts::PI * tm).sin());
                let twist = (tm * 5.0 + a.x * 0.1).sin() * 0.35;
                add_box(&mut strand, (p0 + p1) * 0.5, (p1 - p0) * 0.5, (side * twist.cos() + Vec3::Z * twist.sin()) * w, Vec3::Z * 0.04);
            }
            objs.push(Object { mesh: r.add_mesh(&strand).unwrap(), transform: Mat4::IDENTITY, material: Material { emissive: [0.32, 0.28, 0.42], ..toon([0.9, 0.88, 0.98]) } });
            continue;
        }
        let mut planks = MeshData::default();
        let steps = (len / 0.34) as usize;
        for k in 0..=steps {
            let t = k as f32 / steps as f32;
            let p = at(t);
            let tilt = (hash(k as i64, 9, 1) - 0.5) * 0.06;
            add_box(&mut planks, p, along * 0.13, side * (b.width * 0.5 * (0.92 + hash(k as i64, 4, 2) * 0.08)), Vec3::Z * 0.035 + along * tilt);
        }
        for e in [0.0f32, 1.0] {
            for sgn in [-1.0f32, 1.0] {
                let base = at(e) + side * sgn * b.width * 0.55;
                add_box(&mut planks, base + Vec3::Z * 0.65, Vec3::X * 0.1, Vec3::Y * 0.1, Vec3::Z * 0.7);
            }
        }
        objs.push(Object { mesh: r.add_mesh(&planks).unwrap(), transform: Mat4::IDENTITY, material: wood.clone() });
        let mut ropes = MeshData::default();
        for sgn in [-1.0f32, 1.0] {
            for hgt in [1.0f32, 0.05] {
                let n = 40;
                for k in 0..n {
                    let (t0, t1) = (k as f32 / n as f32, (k + 1) as f32 / n as f32);
                    let lift = |t: f32| Vec3::Z * hgt * (1.0 - 0.15 * (std::f32::consts::PI * t).sin());
                    let p0 = at(t0) + side * sgn * b.width * 0.55 + lift(t0);
                    let p1 = at(t1) + side * sgn * b.width * 0.55 + lift(t1);
                    let mid = (p0 + p1) * 0.5;
                    let d = (p1 - p0) * 0.5;
                    add_box(&mut ropes, mid, d, side * 0.025, Vec3::Z * 0.025);
                }
            }
        }
        objs.push(Object { mesh: r.add_mesh(&ropes).unwrap(), transform: Mat4::IDENTITY, material: rope.clone() });
    }
    // molten rock: a glowing sheet, brightest in its cracks
    // (the engine's shared lava look: drifting crust plates and hot cracks; uv is the world's x and y in metres, so
    // neighbouring sheets join up seamlessly, and it creeps along x)
    if !floor.lava.is_empty() {
        let lava_m = r.fixed.lava.clone();
        for l in &floor.lava {
            let c = Vec3::from(l.center);
            let (hx, hy) = (l.size[0] * 0.5, l.size[1] * 0.5);
            let v = |x: f32, y: f32| Vertex { pos: [c.x + x, c.y + y, c.z], normal: [0.0, 0.0, 1.0], uv: [c.x + x, c.y + y] };
            let m = MeshData { vertices: vec![v(-hx, -hy), v(hx, -hy), v(hx, hy), v(-hx, hy)], indices: vec![0, 1, 2, 0, 2, 3], ..MeshData::default() };
            objs.push(Object { mesh: r.add_mesh(&m).unwrap(), transform: Mat4::IDENTITY, material: lava_m.clone() });
        }
    }
    // ladders down rock walls: two rails and rungs, each step set against the wall where it really is
    let mut ladder_m = MeshData::default();
    for l in &floor.ladders {
        let dir = Vec3::new(l.toward[0], l.toward[1], 0.0).normalize_or_zero();
        let side = dir.cross(Vec3::Z);
        let wall_at = |z: f32| -> Vec3 {
            let start = Vec3::new(l.top[0], l.top[1], z);
            let mut d = 0.0;
            while d < 20.0 && cuts.field_at(&ground, start + dir * d) > 0.0 {
                d += 0.1;
            }
            start + dir * (d - 0.35)
        };
        let steps = (l.depth / 0.4) as usize;
        let pts: Vec<Vec3> = (0..=steps).map(|k| wall_at(l.top[2] - k as f32 * 0.4)).collect();
        for k in 0..steps {
            for sgn in [-1.0f32, 1.0] {
                let (a, c) = (pts[k] + side * sgn * 0.28, pts[k + 1] + side * sgn * 0.28);
                add_box(&mut ladder_m, (a + c) * 0.5, (c - a) * 0.5, side * 0.03, dir * 0.03);
            }
            add_box(&mut ladder_m, pts[k], side * 0.28, dir * 0.025, Vec3::Z * 0.025);
        }
    }
    for rp in &floor.ropes {
        let top = Vec3::from(rp.top);
        add_box(&mut ladder_m, top + Vec3::Z * 0.1, Vec3::X * 0.06, Vec3::Y * 0.06, Vec3::Z * 0.15);
        let n = (rp.length / 0.5) as usize;
        for k in 0..n {
            let sway = |t: f32| Vec3::new((t * 3.1).sin(), (t * 2.3).cos() - 1.0, 0.0) * 0.08 * t;
            let (t0, t1) = (k as f32 / n as f32, (k + 1) as f32 / n as f32);
            let (a, c) = (top - Vec3::Z * rp.length * t0 + sway(t0), top - Vec3::Z * rp.length * t1 + sway(t1));
            add_box(&mut ladder_m, (a + c) * 0.5, (c - a) * 0.5, Vec3::X * 0.03, Vec3::Y * 0.03);
            if k % 4 == 3 {
                add_box(&mut ladder_m, c, Vec3::X * 0.06, Vec3::Y * 0.06, Vec3::Z * 0.06); // a knot to climb by
            }
        }
    }
    if !ladder_m.indices.is_empty() {
        objs.push(Object { mesh: r.add_mesh(&ladder_m).unwrap(), transform: Mat4::IDENTITY, material: toon([0.40, 0.28, 0.17]) });
    }
    // glowing crystal clusters, each with its own light
    let mut crystal_lights = Vec::new();
    for (ci, c) in floor.crystals.iter().enumerate() {
        let mut m = MeshData::default();
        for k in 0..c.count {
            let h = |j: u64| hash(ci as i64, k as i64, j);
            let lean = Vec3::new(h(1) - 0.5, h(2) - 0.5, 0.0) * 1.1;
            let dir = (Vec3::Z * if c.down { -1.0 } else { 1.0 } + lean).normalize();
            let base = Vec3::from(c.at) + Vec3::new(h(3) - 0.5, h(4) - 0.5, 0.0) * c.size * 1.6;
            add_shard(&mut m, base, dir, c.size * (0.5 + h(5)), c.size * 0.16 * (0.7 + h(6) * 0.6));
        }
        objs.push(Object { mesh: r.add_mesh(&m).unwrap(), transform: Mat4::IDENTITY, material: Material { emissive: [c.color[0] * 2.5, c.color[1] * 2.5, c.color[2] * 2.5], roughness: 0.2, ..toon([c.color[0] * 0.6 + 0.3, c.color[1] * 0.6 + 0.3, c.color[2] * 0.6 + 0.3]) } });
        crystal_lights.push(PointLight { position: Vec3::from(c.at) + Vec3::Z * if c.down { -c.size } else { c.size }, color: c.color, intensity: 7.0 * c.size, range: 14.0 * c.size.max(1.0), spot: None, shadows: false, size: c.size, along: Vec3::ZERO, across: Vec3::ZERO });
    }
    // torches: a flame on the wall and its warm, flickering-coloured light
    let mut lights = crystal_lights;
    // molten rock lights what's round it: soft lamps a little over each sheet, one every 16 m or so (the sheet itself
    // is what glows, so nothing floats)
    let mut lava_glow: Vec<(Vec3, [f32; 3], f32)> = Vec::new();
    for l in &floor.lava {
        // a wide lake lights its roof from below, however high: one broad soft lamp over its middle
        let area = l.size[0] * l.size[1];
        if area > 1500.0 {
            let up = Vec3::new(l.center[0], l.center[1], l.center[2] + 5.0);
            lights.push(PointLight { position: up, color: [1.0, 0.45, 0.16], intensity: area * 0.25, range: l.size[0].max(l.size[1]) * 1.1, spot: None, shadows: false, size: 40.0, along: Vec3::ZERO, across: Vec3::ZERO });
            lava_glow.push((up, [1.0, 0.45, 0.16], area * 0.01));
        }
        let (nx, ny) = ((l.size[0] / 16.0).ceil().max(1.0) as i32, (l.size[1] / 16.0).ceil().max(1.0) as i32);
        for i in 0..nx {
            for j in 0..ny {
                let at = Vec3::new(l.center[0] - l.size[0] * 0.5 + (i as f32 + 0.5) * l.size[0] / nx as f32, l.center[1] - l.size[1] * 0.5 + (j as f32 + 0.5) * l.size[1] / ny as f32, l.center[2] + 2.5);
                let col = [1.0, 0.42, 0.12];
                lights.push(PointLight { position: at, color: col, intensity: 28.0, range: 45.0, spot: None, shadows: false, size: 10.0, along: Vec3::ZERO, across: Vec3::ZERO });
                lava_glow.push((at, col, 120.0));
            }
        }
    }
    let (mut holders, mut handles, mut post_stones) = (MeshData::default(), MeshData::default(), MeshData::default());
    for (k, t) in floor.torches.iter().enumerate() {
        // a torch hangs just off the wall: nudged out of the rock into the air if the file put it in the wall
        let mut p = Vec3::from(*t);
        for _ in 0..60 {
            let f = cuts.field_at(&ground, p);
            if f >= 0.5 {
                break;
            }
            let e = 0.05;
            let g = Vec3::new(
                cuts.field_at(&ground, p + Vec3::X * e) - cuts.field_at(&ground, p - Vec3::X * e),
                cuts.field_at(&ground, p + Vec3::Y * e) - cuts.field_at(&ground, p - Vec3::Y * e),
                cuts.field_at(&ground, p + Vec3::Z * e) - cuts.field_at(&ground, p - Vec3::Z * e),
            );
            p += g.normalize_or_zero() * 0.1;
        }
        // the nearest wall, looked for level all round: a torch near one hangs on it, one out on an open floor stands
        // on a post (never a flame floating in the air)
        let mut wall: Option<(f32, Vec3)> = None;
        for i in 0..24 {
            let a = i as f32 / 24.0 * std::f32::consts::TAU;
            let dir = Vec3::new(a.cos(), a.sin(), 0.0);
            let mut d = 0.0;
            while d < 3.6 && cuts.field_at(&ground, p + dir * d) > 0.0 {
                d += 0.05;
            }
            if d < 3.6 && wall.is_none_or(|w| d < w.0) {
                wall = Some((d, dir));
            }
        }
        // out from the rock to where the light sits, clear of the iron plate so the plate isn't burnt white
        let mut lit = p;
        if let Some((d, dir)) = wall {
            p += dir * (d - 0.5);
            let (out, side) = (-dir, dir.cross(Vec3::Z));
            add_box(&mut holders, p - out * 0.48 - Vec3::Z * 0.42, out * 0.03, side * 0.07, Vec3::Z * 0.17);
            add_box(&mut holders, p - out * 0.25 - Vec3::Z * 0.42, out * 0.23, side * 0.025, Vec3::Z * 0.025);
            add_box(&mut handles, p - Vec3::Z * 0.32 - out * 0.04, side * 0.035, out * 0.035 - Vec3::Z * 0.01, Vec3::Z * 0.26 + out * 0.04);
            lit = p + out * 0.45 + Vec3::Z * 0.25;
        } else {
            let mut foot = p;
            while cuts.field_at(&ground, foot) > 0.0 && foot.z > p.z - 30.0 {
                foot.z -= 0.05;
            }
            if foot.z > p.z - 30.0 {
                p.z = foot.z + 2.15;
                bone(&mut handles, foot - Vec3::Z * 0.2, p - Vec3::Z * 0.1, 0.055, false);
                // stones heaped round its foot, and an iron collar under the flame
                for i in 0..9 {
                    let (h1, h2) = (hash(k as i64, i, 61), hash(k as i64, i, 62));
                    let a = i as f32 * 0.7 + h1 * 0.5;
                    let c = foot + Vec3::new(a.cos(), a.sin(), 0.0) * (0.13 + h2 * 0.14) + Vec3::Z * (0.05 + 0.08 * (1.0 - h2));
                    let turn = glam::Quat::from_euler(glam::EulerRot::XYZ, h1 * 3.0, h2 * 3.0, a);
                    let sz = Vec3::new(0.13, 0.1, 0.075) * (0.7 + h1 * 0.6);
                    let stone = ball(1.0);
                    let from = post_stones.vertices.len() as u32;
                    post_stones.vertices.extend(stone.vertices.iter().map(|v| Vertex { pos: (c + turn * (Vec3::from(v.pos) * sz)).to_array(), normal: (turn * (Vec3::from(v.normal) / sz)).normalize().to_array(), ..*v }));
                    post_stones.indices.extend(stone.indices.iter().map(|i| i + from));
                }
                add_box(&mut holders, p - Vec3::Z * 0.14, Vec3::X * 0.09, Vec3::Y * 0.09, Vec3::Z * 0.05);
                lit = p + Vec3::Z * 0.3;
            }
        }
        // the fire: warm tongues round a pale hot core
        let turn = glam::Quat::from_rotation_z(k as f32 * 1.7);
        let base = p - Vec3::Z * 0.1;
        objs.push(Object { mesh: tongues, transform: Mat4::from_scale_rotation_translation(Vec3::new(0.42, 0.42, 0.62), turn, base), material: Material { emissive: [2.4, 1.05, 0.28], ..toon([1.0, 0.6, 0.2]) } });
        objs.push(Object { mesh: tongues, transform: Mat4::from_scale_rotation_translation(Vec3::new(0.22, 0.22, 0.38), turn, base + Vec3::Z * 0.01), material: Material { emissive: [4.0, 3.2, 1.9], ..toon([1.0, 0.95, 0.8]) } });
        let warm = 0.9 + hash(k as i64, 0, 5) * 0.2;
        lights.push(PointLight { position: lit, color: [1.0, 0.62 * warm, 0.30], intensity: 22.0, range: 26.0, spot: None, shadows: false, size: 0.35, along: Vec3::ZERO, across: Vec3::ZERO });
    }

    let glow_ball = r.add_mesh(&ball(0.45)).unwrap();
    if !post_stones.indices.is_empty() {
        objs.push(Object { mesh: r.add_mesh(&post_stones).unwrap(), transform: Mat4::IDENTITY, material: toon([0.27, 0.25, 0.23]) });
    }
    if !holders.indices.is_empty() {
        objs.push(Object { mesh: r.add_mesh(&holders).unwrap(), transform: Mat4::IDENTITY, material: Material { metallic: 0.15, roughness: 0.85, ..toon([0.13, 0.12, 0.12]) } });
        objs.push(Object { mesh: r.add_mesh(&handles).unwrap(), transform: Mat4::IDENTITY, material: toon([0.30, 0.20, 0.12]) });
    }
    // doorways: pillars and an arch of carved blocks with a keystone
    let mut arch_m = MeshData::default();
    for ar in &floor.arches {
        let mut base = Vec3::from(ar.at);
        while cuts.field_at(&ground, base) > 0.0 && base.z > ar.at[2] - 20.0 {
            base.z -= 0.05;
        }
        let f = Vec3::new(ar.facing[0], ar.facing[1], 0.0).normalize_or_zero();
        let side = f.cross(Vec3::Z);
        let (hw, post) = (ar.width * 0.5, ar.height - ar.width * 0.5);
        for sgn in [-1.0f32, 1.0] {
            let c = base + side * sgn * (hw + 0.35);
            add_box(&mut arch_m, c + Vec3::Z * 0.15, side * 0.5, f * 0.5, Vec3::Z * 0.15); // plinth
            add_box(&mut arch_m, c + Vec3::Z * post * 0.5, side * 0.35, f * 0.4, Vec3::Z * post * 0.5);
            add_box(&mut arch_m, c + Vec3::Z * (post - 0.1), side * 0.45, f * 0.48, Vec3::Z * 0.12); // capital
        }
        let n = 11;
        for k in 0..n {
            let a0 = std::f32::consts::PI * (k as f32 + 0.5) / n as f32;
            let r = hw + 0.35;
            let c = base + Vec3::Z * post + side * (a0.cos() * r) + Vec3::Z * (a0.sin() * r);
            let tangent = side * -a0.sin() + Vec3::Z * a0.cos();
            let out = side * a0.cos() + Vec3::Z * a0.sin();
            let big = if k == n / 2 { 1.35 } else { 1.0 };
            add_box(&mut arch_m, c, tangent * (r * std::f32::consts::PI / n as f32 * 0.47), f * 0.42 * big, out * 0.35 * big);
        }
    }
    for (k, cf) in floor.coffins.iter().enumerate() {
        let mut p = Vec3::new(cf[0], cf[1], cf[2]);
        while cuts.field_at(&ground, p) > 0.0 && p.z > cf[2] - 20.0 {
            p.z -= 0.05;
        }
        let q = glam::Quat::from_rotation_z(cf[3].to_radians());
        let (ax, ay) = (q * Vec3::X, q * Vec3::Y);
        let p = p - Vec3::Z * 0.15; // sunk a little into the floor
        add_box(&mut arch_m, p + Vec3::Z * 0.12, ax * 1.2, ay * 0.55, Vec3::Z * 0.12); // footing
        add_box(&mut arch_m, p + Vec3::Z * 0.55, ax * 1.1, ay * 0.48, Vec3::Z * 0.33); // the chest
        // the lid: on, or shoved half off by whatever came out
        let open = hash(k as i64, 3, 9) > 0.6;
        let lid_at = p + Vec3::Z * 0.94 + if open { ax * 0.5 + ay * 0.35 } else { Vec3::ZERO };
        let lq = if open { glam::Quat::from_rotation_z(0.35) } else { glam::Quat::IDENTITY };
        add_box(&mut arch_m, lid_at, lq * ax * 1.16, lq * ay * 0.54, Vec3::Z * 0.07);
        add_box(&mut arch_m, lid_at + Vec3::Z * 0.1, lq * ax * 0.9, lq * ay * 0.3, Vec3::Z * 0.04);
    }
    if !arch_m.indices.is_empty() {
        objs.push(Object { mesh: r.add_mesh(&arch_m).unwrap(), transform: Mat4::IDENTITY, material: Material { texture: Some(wall_tex), uv_scale: 1.2, shade, ..toon([1.0, 0.97, 0.94]) } });
    }
    // remains of earlier adventurers: a few bones, a skull, a rusted blade, a dented shield
    let (mut bone_m, mut iron_m, mut wood_m) = (MeshData::default(), MeshData::default(), MeshData::default());
    for (k, rm) in floor.remains.iter().enumerate() {
        let mut p = Vec3::from(*rm);
        while cuts.field_at(&ground, p) > 0.0 && p.z > rm[2] - 20.0 {
            p.z -= 0.05;
        }
        let h = |j: u64| hash(k as i64, j as i64, 61);
        // a whole skeleton lying where it fell, sprawled a little differently each time
        let yaw = h(1) * std::f32::consts::TAU;
        let fwd = Vec3::new(yaw.cos(), yaw.sin(), 0.0); // from the hips toward the head
        let side = fwd.cross(Vec3::Z);
        let up = Vec3::Z * 0.06;
        let hips = p + up;
        let chest = hips + fwd * 0.45 + side * (h(2) - 0.5) * 0.1;
        let head = chest + fwd * 0.3 + side * (h(3) - 0.5) * 0.15 + Vec3::Z * 0.04;
        // spine: a row of small vertebrae
        for v in 0..9 {
            let t = v as f32 / 8.0;
            let c = hips.lerp(chest, t) + Vec3::Z * 0.015;
            add_box(&mut bone_m, c, fwd * 0.022, side * 0.03, Vec3::Z * 0.02);
        }
        // ribs: curved bars both sides of the upper spine, flattened as they fell
        for r in 0..6 {
            let at = hips.lerp(chest, 0.45 + r as f32 * 0.1);
            for sgn in [-1.0f32, 1.0] {
                let mut prev = at;
                for sgi in 1..=5 {
                    let a = sgi as f32 / 5.0 * 2.2;
                    let reach = 0.16 - r as f32 * 0.008;
                    let q = at + side * sgn * a.sin() * reach - fwd * (0.04 * sgi as f32 / 5.0) + Vec3::Z * (0.03 * (1.0 - a.cos()).min(1.0) * 0.5);
                    bone(&mut bone_m, prev, q, 0.009, false);
                    prev = q;
                }
            }
        }
        // pelvis and skull
        add_box(&mut bone_m, hips, fwd * 0.06, side * 0.14, Vec3::Z * 0.04);
        let ball_m = ball(0.1);
        let base = bone_m.vertices.len() as u32;
        let skull_turn = glam::Quat::from_rotation_z(yaw);
        bone_m.vertices.extend(ball_m.vertices.iter().map(|v| Vertex { pos: (skull_turn * (Vec3::from(v.pos) * Vec3::new(1.15, 0.95, 0.62)) + head + Vec3::Z * 0.05).to_array(), ..*v }));
        bone_m.indices.extend(ball_m.indices.iter().map(|i| i + base));
        add_box(&mut bone_m, head + fwd * -0.02 - Vec3::Z * 0.0 + side * 0.0 - fwd * 0.08, side * 0.055, fwd * 0.03, Vec3::Z * 0.02); // jaw
        // arms and legs, each two bones bent at the joint
        let limb = |m: &mut MeshData, root: Vec3, ang: f32, bend: f32, l1: f32, l2: f32, r: f32| {
            let d1 = glam::Quat::from_rotation_z(ang) * fwd;
            let j = root + d1 * l1;
            let d2 = glam::Quat::from_rotation_z(ang + bend) * fwd;
            bone(m, root, j, r, true);
            bone(m, j, j + d2 * l2, r * 0.85, true);
        };
        for sgn in [-1.0f32, 1.0] {
            let shoulder = chest + side * sgn * 0.18;
            limb(&mut bone_m, shoulder, sgn * (1.4 + h(10 + (sgn > 0.0) as u64) * 1.3) + std::f32::consts::PI * 0.0, sgn * (h(12) - 0.3) * 1.6, 0.3, 0.27, 0.017);
            let hip = hips + side * sgn * 0.1;
            limb(&mut bone_m, hip, std::f32::consts::PI + sgn * (0.15 + h(14 + (sgn > 0.0) as u64) * 0.5), sgn * (h(16) - 0.5) * 0.9, 0.44, 0.4, 0.022);
        }
        // a rusted blade with its cross-guard and grip, lying across the bones
        let a = h(50) * std::f32::consts::TAU;
        let along = Vec3::new(a.cos(), a.sin(), 0.0);
        let across = along.cross(Vec3::Z);
        let blade = p + across * 0.4 + Vec3::Z * 0.03;
        add_box(&mut iron_m, blade, along * 0.42, across * 0.035, Vec3::Z * 0.008);
        add_box(&mut iron_m, blade - along * 0.43, across * 0.12, along * 0.015, Vec3::Z * 0.015);
        add_box(&mut wood_m, blade - along * 0.53, along * 0.09, across * 0.018, Vec3::Z * 0.018);
        // a round shield, leaning flat on the ground
        if k % 2 == 0 {
            let sh = p - across * 0.5 + Vec3::Z * 0.03;
            let disc = ball(0.32);
            let base = wood_m.vertices.len() as u32;
            wood_m.vertices.extend(disc.vertices.iter().map(|v| Vertex { pos: (Vec3::from(v.pos) * Vec3::new(1.0, 1.0, 0.09) + sh).to_array(), ..*v }));
            wood_m.indices.extend(disc.indices.iter().map(|i| i + base));
            add_box(&mut iron_m, sh + Vec3::Z * 0.04, Vec3::X * 0.06, Vec3::Y * 0.06, Vec3::Z * 0.03);
        }
    }
    for (m, mat) in [(bone_m, toon([0.82, 0.78, 0.66])), (iron_m, Material { metallic: 0.5, ..toon([0.36, 0.24, 0.17]) }), (wood_m, toon([0.34, 0.22, 0.13]))] {
        if !m.indices.is_empty() {
            objs.push(Object { mesh: r.add_mesh(&m).unwrap(), transform: Mat4::IDENTITY, material: mat });
        }
    }
    // dropped torches: the stick lying on the floor, still burning at one end
    let mut sticks = MeshData::default();
    for (k, d) in floor.dropped.iter().enumerate() {
        let mut p = Vec3::from(*d);
        while cuts.field_at(&ground, p) > 0.0 && p.z > d[2] - 20.0 {
            p.z -= 0.05;
        }
        let a = hash(k as i64, 7, 1) * std::f32::consts::TAU;
        let along = Vec3::new(a.cos(), a.sin(), 0.15).normalize();
        let c = p + Vec3::Z * 0.06;
        add_box(&mut sticks, c, along * 0.33, along.cross(Vec3::Z).normalize() * 0.035, Vec3::Z * 0.035);
        let fire = c + along * 0.36 + Vec3::Z * 0.12;
        objs.push(Object { mesh: flame, transform: Mat4::from_scale_rotation_translation(Vec3::splat(0.8), glam::Quat::IDENTITY, fire), material: Material { emissive: [6.0, 2.6, 0.7], ..toon([1.0, 0.6, 0.2]) } });
        lights.push(PointLight { position: fire + Vec3::Z * 0.2, color: [1.0, 0.58, 0.26], intensity: 14.0, range: 14.0, spot: None, shadows: false, size: 0.15, along: Vec3::ZERO, across: Vec3::ZERO });
    }
    if !sticks.indices.is_empty() {
        objs.push(Object { mesh: r.add_mesh(&sticks).unwrap(), transform: Mat4::IDENTITY, material: toon([0.30, 0.20, 0.12]) });
    }
    let mut iron = MeshData::default();
    for br in &floor.braziers {
        let mut p = Vec3::new(br[0], br[1], br[2]);
        while cuts.field_at(&ground, p) > 0.0 && p.z > br[2] - 20.0 {
            p.z -= 0.05;
        }
        for k in 0..3 {
            let a = k as f32 / 3.0 * std::f32::consts::TAU;
            let foot = p + Vec3::new(a.cos(), a.sin(), 0.0) * 0.4;
            let top = p + Vec3::new(a.cos(), a.sin(), 0.0) * 0.25 + Vec3::Z * 0.95;
            bone(&mut iron, foot, top, 0.03, false);
        }
        add_box(&mut iron, p + Vec3::Z * 1.02, Vec3::X * 0.42, Vec3::Y * 0.42, Vec3::Z * 0.1);
        let fire = p + Vec3::Z * 1.3;
        // the fire: coloured tongues round a pale hot core
        objs.push(Object { mesh: tongues, transform: Mat4::from_translation(p + Vec3::Z * 1.1), material: Material { emissive: [br[3] * 2.2, br[4] * 2.2, br[5] * 2.2], ..toon([br[3], br[4], br[5]]) } });
        objs.push(Object { mesh: tongues, transform: Mat4::from_scale_rotation_translation(Vec3::new(0.5, 0.5, 0.6), glam::Quat::from_rotation_z(0.4), p + Vec3::Z * 1.12), material: Material { emissive: [br[3] * 3.0 + 2.0, br[4] * 3.0 + 2.0, br[5] * 3.0 + 2.0], ..toon([1.0, 1.0, 1.0]) } });
        lights.push(PointLight { position: fire + Vec3::Z * 0.3, color: [br[3], br[4], br[5]], intensity: 45.0, range: 30.0, spot: None, shadows: false, size: 0.4, along: Vec3::ZERO, across: Vec3::ZERO });
    }
    // carved columns: square plinth, a round moulded base, a fluted shaft, a capital and its slab
    let mut col_m = MeshData::default();
    let mut rune_m = MeshData::default();
    let mut rune_lights: Vec<(Vec3, [f32; 3], f32)> = Vec::new();
    for (k, pl) in floor.pillars.iter().enumerate() {
        let mut p = Vec3::from(pl.at);
        while cuts.field_at(&ground, p) > 0.0 && p.z > pl.at[2] - 40.0 {
            p.z -= 0.05;
        }
        let mut full = pl.height;
        if full <= 0.0 {
            let mut q = Vec3::from(pl.at);
            while cuts.field_at(&ground, q) > 0.0 && q.z < pl.at[2] + 80.0 {
                q.z += 0.1;
            }
            full = q.z - p.z + 0.9; // its capital well into the roof: a capital ending at the roof left a dark seam
        }
        let r = pl.radius;
        let keep = if pl.broken > 0.0 { pl.broken.clamp(0.08, 1.0) } else { 1.0 };
        add_box(&mut col_m, p + Vec3::Z * r * 0.35, Vec3::X * r * 1.45, Vec3::Y * r * 1.45, Vec3::Z * r * 0.35);
        // the profile up the column: (height, radius); the shaft swells a little (entasis), base and capital flare
        let base_h = r * 0.7;
        let cap_h = r * 1.1;
        let shaft_top = (full - cap_h - r * 0.4).max(base_h + 1.0);
        let cut = p.z + base_h + (full - base_h) * keep;
        let sides = 40usize;
        let mut rows = Vec::new();
        let steps = 48;
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let h = base_h + (full - base_h) * t;
            if p.z + h > cut + 0.01 {
                break;
            }
            let rad = if h < base_h + r * 0.5 {
                r * (1.0 + 0.25 * (1.0 - (h - base_h) / (r * 0.5)).clamp(0.0, 1.0))
            } else if h > shaft_top {
                r * (1.0 + 0.45 * ((h - shaft_top) / cap_h).clamp(0.0, 1.0).powf(1.6))
            } else {
                r * (1.0 + 0.04 * (std::f32::consts::PI * (h - base_h) / (shaft_top - base_h)).sin())
            };
            let fluted = h > base_h + r * 0.5 && h < shaft_top;
            let row: Vec<Vec3> = (0..sides).map(|j| {
                let a = j as f32 / sides as f32 * std::f32::consts::TAU;
                let flute = if fluted { 1.0 - 0.05 * (a * 20.0).cos().max(0.0).powf(0.6) } else { 1.0 };
                p + Vec3::new(a.cos(), a.sin(), 0.0) * rad * flute + Vec3::Z * h
            }).collect();
            rows.push((row, p + Vec3::Z * h));
        }
        if rows.len() >= 2 {
            lathe_grid(&mut col_m, &rows, false);
        }
        if keep >= 1.0 {
            // the slab the roof rests on
            add_box(&mut col_m, p + Vec3::Z * (full - r * 0.2), Vec3::X * r * 1.6, Vec3::Y * r * 1.6, Vec3::Z * r * 0.2);
            if let Some(rc) = floor.rune_glow {
                // a band of glowing glyphs cut round the shaft, between two thin rings, and its light
                let band = p.z + full * 0.62;
                let rr = r * 1.045;
                for ring_z in [band - 1.1, band + 1.1] {
                    for q in 0..48 {
                        let a = q as f32 / 48.0 * std::f32::consts::TAU;
                        let rad = Vec3::new(a.cos(), a.sin(), 0.0);
                        add_box(&mut rune_m, Vec3::new(p.x, p.y, ring_z) + rad * rr, rad.cross(Vec3::Z) * (rr * std::f32::consts::TAU / 96.0 + 0.01), rad * 0.02, Vec3::Z * 0.04);
                    }
                }
                for g in 0..18 {
                    let a0 = g as f32 / 18.0 * std::f32::consts::TAU;
                    for st in 0..3 {
                        let hh = |q: u64| hash(k as i64 * 100 + g as i64, st as i64 * 10 + q as i64, 57);
                        let a = a0 + (hh(1) - 0.5) * 0.18;
                        let rad = Vec3::new(a.cos(), a.sin(), 0.0);
                        let tan = rad.cross(Vec3::Z);
                        let ang = (hh(2) * 4.0).floor() * std::f32::consts::FRAC_PI_4;
                        let dir = tan * ang.cos() + Vec3::Z * ang.sin();
                        let c = Vec3::new(p.x, p.y, band + (hh(3) - 0.5) * 1.2) + rad * rr;
                        add_box(&mut rune_m, c, dir * (0.12 + hh(4) * 0.22), rad * 0.02, dir.cross(rad).normalize_or(Vec3::Z) * 0.035);
                    }
                }
                for q in 0..3 {
                    let a = q as f32 * 2.094 + k as f32;
                    let at = Vec3::new(p.x + a.cos() * (r + 2.2), p.y + a.sin() * (r + 2.2), band);
                    lights.push(PointLight { position: at, color: rc, intensity: 5.0, range: 24.0, spot: None, shadows: false, size: 3.0, along: Vec3::ZERO, across: Vec3::ZERO });
                }
                rune_lights.push((Vec3::new(p.x, p.y, band), rc, r * 5.0));
            }
        } else {
            // a jagged snapped top, and the drums that fell, lying round the foot
            let top_c = rows.last().map(|r| r.1).unwrap_or(p);
            for j in 0..7 {
                let a = j as f32 / 7.0 * std::f32::consts::TAU + hash(k as i64, j, 41);
                let tip = top_c + Vec3::new(a.cos(), a.sin(), 0.0) * r * 0.6 + Vec3::Z * r * (0.2 + hash(k as i64, j, 42) * 0.7);
                add_shard(&mut col_m, top_c + Vec3::new(a.cos(), a.sin(), 0.0) * r * 0.55, (tip - top_c).normalize(), r * (0.3 + hash(k as i64, j, 43) * 0.5), r * 0.35);
            }
            let fallen = ((1.0 - keep) * full / (r * 2.2)).ceil().min(5.0) as i64;
            // they fell away from the hall's middle line when one is given (`fall`), else any way
            let lay = match pl.fall {
                Some(f) => f[1].atan2(f[0]) + (hash(k as i64, 5, 44) - 0.5) * 0.9,
                None => hash(k as i64, 5, 44) * std::f32::consts::TAU,
            };
            let dir = Vec3::new(lay.cos(), lay.sin(), 0.0);
            for j in 0..fallen {
                let mut c = p + dir * (r * 3.0 + j as f32 * r * 2.4) + dir.cross(Vec3::Z) * (hash(k as i64, j, 45) - 0.5) * r * 2.0;
                c.z = pl.at[2];
                while cuts.field_at(&ground, c) > 0.0 && c.z > pl.at[2] - 40.0 {
                    c.z -= 0.05;
                }
                let turn = glam::Quat::from_rotation_z(lay + (hash(k as i64, j, 46) - 0.5) * 0.8);
                let len = r * (1.6 + hash(k as i64, j, 47) * 0.8);
                let mut drum = Vec::new();
                for i in 0..=1 {
                    let x = (i as f32 - 0.5) * len;
                    let row: Vec<Vec3> = (0..sides).map(|q| {
                        let a = q as f32 / sides as f32 * std::f32::consts::TAU;
                        c + turn * Vec3::new(x, a.cos() * r, a.sin() * r + r * 0.85)
                    }).collect();
                    drum.push((row, c + turn * Vec3::new(x, 0.0, r * 0.85)));
                }
                lathe_grid(&mut col_m, &drum, false);
                for i in 0..2 {
                    let x = (i as f32 - 0.5) * len;
                    add_box(&mut col_m, c + turn * Vec3::new(x, 0.0, r * 0.85), turn * Vec3::X * 0.02, turn * Vec3::Y * r * 0.98, Vec3::Z * r * 0.98);
                }
            }
        }
    }
    if !rune_m.indices.is_empty() {
        let rc = floor.rune_glow.unwrap_or([0.5, 0.8, 1.0]);
        objs.push(Object { mesh: r.add_mesh(&rune_m).unwrap(), transform: Mat4::IDENTITY, material: Material { emissive: [rc[0] * 2.4, rc[1] * 2.4, rc[2] * 2.4], ..toon(rc) } });
    }
    if !col_m.indices.is_empty() {
        objs.push(Object { mesh: r.add_mesh(&col_m).unwrap(), transform: Mat4::IDENTITY, material: Material { texture: Some(wall_tex), uv_scale: 2.4 * floor.stone_scale.unwrap_or(1.0), shade, ..toon(floor.stone_tint.unwrap_or([1.0, 1.0, 1.0])) } });
    }
    let timber_tex = r.add_texture(&once("kit::timber(512)", || kit::timber(512)), 512, 512).expect("timber");
    let stripes: Vec<u8> = (0..256 * 256).flat_map(|i| { let u = (i % 256) as f32 / 256.0; let w = if (u * 8.0).fract() < 0.5 { 255u8 } else { 150u8 }; [w, w, w, 255] }).collect();
    let stripe_tex = r.add_texture(&stripes, 256, 256).expect("awning stripes");
    // market stalls: posts, a counter, goods, a cloth awning; crates and a barrel beside
    let mut stall_wood = MeshData::default();
    let mut awnings: Vec<(MeshData, [f32; 3])> = Vec::new();
    let mut goods_parts: Vec<(MeshData, [f32; 3])> = Vec::new();
    for (k, st) in floor.stalls.iter().enumerate() {
        let mut p = Vec3::from(st.at);
        while cuts.field_at(&ground, p) > 0.0 && p.z > st.at[2] - 20.0 {
            p.z -= 0.05;
        }
        let fwd = Vec3::new(st.facing[0], st.facing[1], 0.0).normalize_or(Vec3::X);
        let side = fwd.cross(Vec3::Z);
        let (hw, depth) = (st.width * 0.5, 1.3);
        let h = |j: u64| hash(k as i64, j as i64, 88);
        // posts: taller at the back so the awning slopes toward the street
        for (sx, sy, ht) in [(-1.0, 0.0, 2.3), (1.0, 0.0, 2.3), (-1.0, -1.0, 2.8), (1.0, -1.0, 2.8)] {
            let base = p + side * sx * hw + fwd * (sy * depth + depth * 0.5);
            add_box(&mut stall_wood, base + Vec3::Z * ht * 0.5, Vec3::X * 0.06, Vec3::Y * 0.06, Vec3::Z * ht * 0.5);
        }
        // the counter: a plank top on a front board
        let front = p + fwd * depth * 0.5;
        add_box(&mut stall_wood, front + Vec3::Z * 0.9, side * hw, fwd * 0.35, Vec3::Z * 0.04);
        add_box(&mut stall_wood, front + fwd * 0.3 + Vec3::Z * 0.45, side * hw, fwd * 0.03, Vec3::Z * 0.45);
        // goods on the counter, laid out by what the stall sells
        let kind = st.goods.clone().unwrap_or_else(|| kit::GOODS[k % kit::GOODS.len()].to_string());
        goods_parts.extend(kit::goods(&kind, front, side, fwd, hw, k as i64, &|m, c, a, b, h| add_box(m, c, a, b, h), &ball));
        // the awning: a cloth sloping from the back posts' tops over the front posts', a little past them
        let mut aw = MeshData::default();
        let back = p + fwd * (-depth + depth * 0.5) + Vec3::Z * 2.85;
        let fr = p + fwd * (depth * 0.5 + 0.35) + Vec3::Z * 2.15;
        let mid = (back + fr) * 0.5;
        let along = (fr - back) * 0.5;
        let up = along.cross(side).normalize_or(Vec3::Z) * 0.02;
        add_box(&mut aw, mid, side * (hw + 0.2), along, up);
        // a scalloped edge hanging at the front
        for q in 0..((st.width * 2.0) as i32) {
            let t = (q as f32 + 0.5) / (st.width * 2.0) - 0.5;
            add_box(&mut aw, fr + side * t * 2.0 * (hw + 0.2) - Vec3::Z * 0.12, side * 0.22, fwd * 0.01, Vec3::Z * 0.12);
        }
        awnings.push((aw, st.color));
        // crates and a barrel beside the stall
        for c in 0..2 {
            let cp = p + side * (hw + 0.55 + c as f32 * 0.1) + fwd * (c as f32 - 0.5) * 0.7;
            let sz = 0.3 + h(90 + c) * 0.1;
            add_box(&mut stall_wood, cp + Vec3::Z * sz, side * sz, fwd * sz, Vec3::Z * sz);
        }
        let bp = p - side * (hw + 0.5);
        let rows: Vec<(Vec<Vec3>, Vec3)> = (0..=6).map(|i| {
            let t = i as f32 / 6.0;
            let rr = 0.32 * (1.0 + 0.12 * (std::f32::consts::PI * t).sin());
            let c = bp + Vec3::Z * 0.9 * t;
            ((0..16).map(|j| { let a = j as f32 / 16.0 * std::f32::consts::TAU; c + Vec3::new(a.cos(), a.sin(), 0.0) * rr }).collect(), c)
        }).collect();
        lathe_grid(&mut stall_wood, &rows, false);
        add_box(&mut stall_wood, bp + Vec3::Z * 0.9, Vec3::X * 0.3, Vec3::Y * 0.3, Vec3::Z * 0.015);
    }
    if !stall_wood.indices.is_empty() {
        objs.push(Object { mesh: r.add_mesh(&stall_wood).unwrap(), transform: Mat4::IDENTITY, material: Material { texture: Some(timber_tex), uv_scale: 1.4, ..toon([1.1, 1.0, 0.95]) } });
    }
    for (aw, col) in awnings {
        objs.push(Object { mesh: r.add_mesh(&aw).unwrap(), transform: Mat4::IDENTITY, material: Material { texture: Some(stripe_tex), ..toon([col[0] * 1.25, col[1] * 1.25, col[2] * 1.25]) } });
    }
    for (m, col) in goods_parts {
        if !m.indices.is_empty() {
            objs.push(Object { mesh: r.add_mesh(&m).unwrap(), transform: Mat4::IDENTITY, material: Material { roughness: 0.6, ..toon(col) } });
        }
    }
    // great roots and trunks: furrowed bark over their rock
    if !floor.trunks.is_empty() || !floor.sculpts.is_empty() {
        let (bark_c, bark_n) = once("bark", || kit::bark(512));
        if let Ok(file) = std::env::var("BARK_DUMP") {
            // the bark picture alone, twice over each way, to judge how it tiles
            let mut big = vec![0u8; 1024 * 1024 * 4];
            for y in 0..1024 {
                for x in 0..1024 {
                    let (s, d) = (((y % 512) * 512 + x % 512) * 4, (y * 1024 + x) * 4);
                    big[d..d + 4].copy_from_slice(&bark_c[s..s + 4]);
                }
            }
            image::save_buffer(&file, &big, 1024, 1024, image::ColorType::Rgba8).expect("saving");
            std::process::exit(0);
        }
        let bark_tex = r.add_texture(&bark_c, 512, 512).expect("bark");
        let (bone_c, bone_n) = once("bone", || kit::bone_paint(512));
        let bone_tex = r.add_texture(&bone_c, 512, 512).expect("bone");
        let bone_nm = r.add_data_texture(&bone_n, 512, 512, hearth_render::DataKind::Normal).expect("bone's pits");
        let bark_nm = r.add_data_texture(&bark_n, 512, 512, hearth_render::DataKind::Normal).expect("bark's bumps");
        for (k, t) in floor.trunks.iter().enumerate() {
            let mut m = MeshData::default();
            kit::build_trunk(t, &mut m, k as i64);
            if !m.indices.is_empty() {
                let material = if t.smooth {
                    Material { texture: Some(bone_tex), normal_map: Some(bone_nm), normal_strength: 0.35, shade, ink: false, ..toon(t.bark) }
                } else {
                    Material { texture: Some(bark_tex), normal_map: Some(bark_nm), normal_strength: 1.2, shade, ink: false, ..toon([t.bark[0] * 2.0, t.bark[1] * 2.0, t.bark[2] * 2.0]) }
                };
                objs.push(Object { mesh: r.add_mesh(&m).unwrap(), transform: Mat4::IDENTITY, material });
            }
        }
        for sc in &floor.sculpts {
            let t0 = std::time::Instant::now();
            let m = sculpt::build(sc);
            eprintln!("{}: sculpted, {} triangles in {:.1?}", sc.what, m.indices.len() / 3, t0.elapsed());
            if !m.indices.is_empty() {
                let plain = std::env::var("SCULPT_PLAIN").is_ok();
                let material = if plain { Material { shade, ink: false, double_sided: true, ..toon(sc.color) } } else { Material { texture: Some(bone_tex), normal_map: Some(bone_nm), normal_strength: 0.12, shade, ink: false, double_sided: true, ..toon(sc.color) } };
                objs.push(Object { mesh: r.add_mesh(&m).unwrap(), transform: Mat4::IDENTITY, material });
            }
        }
    }
    // wooden stairs winding round
    if !floor.helices.is_empty() {
        let (mut wood, mut rope_m, mut lamps) = (MeshData::default(), MeshData::default(), Vec::new());
        for hx in &floor.helices {
            kit::build_helix(hx, &mut wood, &mut rope_m, &mut lamps, &|m, c, a, b, h| add_box(m, c, a, b, h));
        }
        objs.push(Object { mesh: r.add_mesh(&wood).unwrap(), transform: Mat4::IDENTITY, material: Material { texture: Some(timber_tex), uv_scale: 1.4, ..toon([1.0, 0.95, 0.9]) } });
        objs.push(Object { mesh: r.add_mesh(&rope_m).unwrap(), transform: Mat4::IDENTITY, material: toon([0.62, 0.52, 0.36]) });
        for p in lamps {
            objs.push(Object { mesh: flame, transform: Mat4::from_scale_rotation_translation(Vec3::splat(1.4), glam::Quat::IDENTITY, p), material: Material { emissive: [3.0, 1.8, 0.7], ..toon([1.0, 0.7, 0.4]) } });
            lights.push(PointLight { position: p, color: [1.0, 0.68, 0.34], intensity: 9.0, range: 14.0, spot: None, shadows: false, size: 0.2, along: Vec3::ZERO, across: Vec3::ZERO });
        }
    }
    // plants and pebbles over the floor
    if !floor.cover.is_empty() {
        let pools: Vec<([f32; 3], [f32; 2])> = floor.pools.iter().map(|p| (p.center, p.size)).collect();
        let floor_at = |x: f32, y: f32, from: f32| -> Option<f32> {
            let mut z = from;
            if field.at(Vec3::new(x, y, z)) <= 0.0 {
                return None;
            }
            while field.at(Vec3::new(x, y, z)) > 0.0 && z > from - 24.0 {
                z -= 0.08;
            }
            if z <= from - 24.0 {
                return None;
            }
            if pools.iter().any(|(c, sz)| (x - c[0]).abs() < sz[0] * 0.5 && (y - c[1]).abs() < sz[1] * 0.5 && c[2] > z + 0.05) {
                return None;
            }
            Some(z)
        };
        let mut parts = kit::CoverParts::default();
        for (k, c) in floor.cover.iter().enumerate() {
            let from = c.center[2] + 6.0;
            kit::build_cover(c, &|x, y| floor_at(x, y, from), &mut parts, &|m, cc, a, b, h| add_box(m, cc, a, b, h), &ball, k as i64 + 1);
        }
        for (m, col) in &parts.leaves {
            objs.push(Object { mesh: r.add_mesh(m).unwrap(), transform: Mat4::IDENTITY, material: Material { double_sided: true, ink: false, ..toon(*col) } });
        }
        for (m, col) in &parts.glowing {
            objs.push(Object { mesh: r.add_mesh(m).unwrap(), transform: Mat4::IDENTITY, material: Material { double_sided: true, ink: false, emissive: [col[0] * 0.45, col[1] * 0.45, col[2] * 0.45], ..toon(*col) } });
        }
        if !parts.stones.indices.is_empty() {
            objs.push(Object { mesh: r.add_mesh(&parts.stones).unwrap(), transform: Mat4::IDENTITY, material: Material { ink: false, ..toon([tint[0] * 0.7, tint[1] * 0.7, tint[2] * 0.7]) } });
        }
    }
    // dressed halls: marble, gold and cloth
    if !floor.dress.is_empty() {
        let mut parts = kit::DressParts::default();
        for d in &floor.dress {
            kit::build_dress(d, &mut parts, &|m, c, a, b, h| add_box(m, c, a, b, h), &ball);
        }
        let hall_style = floor.dress[0].style.as_str();
        let (pale, pale_vein, dark, dark_vein) = if hall_style == "hall" { ([0.78, 0.7, 0.58], [0.5, 0.4, 0.3], [0.42, 0.33, 0.26], [0.7, 0.6, 0.5]) } else { ([0.86, 0.83, 0.78], [0.6, 0.56, 0.52], [0.6, 0.46, 0.38], [0.82, 0.7, 0.6]) };
        let stone_tex = r.add_texture(&once(&format!("marble {} {:?} {:?} {}", 512, pale, pale_vein, 9101), || kit::marble(512, pale, pale_vein, 9101)), 512, 512).expect("marble");
        let light_tex = r.add_texture(&once(&format!("marble {} {:?} {:?} {}", 256, pale, pale_vein, 9103), || kit::marble(256, pale, pale_vein, 9103)), 256, 256).expect("tiles");
        let dark_tex = r.add_texture(&once(&format!("marble {} {:?} {:?} {}", 256, dark, dark_vein, 9105), || kit::marble(256, dark, dark_vein, 9105)), 256, 256).expect("dark tiles");
        let metal_c = if hall_style == "hall" { [0.62, 0.42, 0.24] } else { [0.95, 0.72, 0.3] };
        let carpet_tex = r.add_texture(&once("kit::carpet(256)", || kit::carpet(256)), 256, 256).expect("carpet");
        let mut put = |m: &MeshData, mat: Material| {
            if !m.indices.is_empty() {
                objs.push(Object { mesh: r.add_mesh(m).unwrap(), transform: Mat4::IDENTITY, material: mat });
            }
        };
        put(&parts.stone, Material { texture: Some(stone_tex), uv_scale: 2.0, ..toon([1.0, 1.0, 1.0]) });
        put(&parts.statues, Material { texture: Some(stone_tex), uv_scale: 2.0, ..toon([0.66, 0.64, 0.62]) });
        put(&parts.light_tiles, Material { texture: Some(light_tex), roughness: 0.25, ink: false, ..toon([1.0, 1.0, 1.0]) });
        put(&parts.dark_tiles, Material { texture: Some(dark_tex), roughness: 0.25, ink: false, ..toon([1.0, 1.0, 1.0]) });
        put(&parts.metal, Material { roughness: 0.25, clear_coat: 0.0, ..toon(metal_c) });
        let carpet_c = if hall_style == "hall" { [0.16, 0.24, 0.5] } else { [0.55, 0.08, 0.1] };
        let _ = carpet_c;
        put(&parts.carpet, Material { texture: Some(carpet_tex), ..toon([1.25, 1.25, 1.25]) });
        put(&parts.carpet_edge, toon(metal_c));
        put(&parts.shadow, toon([0.04, 0.04, 0.05]));
        for (m, c) in &parts.cloth {
            put(m, toon(*c));
        }
        for (p, c, s) in &parts.flames {
            objs.push(Object { mesh: tongues, transform: Mat4::from_scale_rotation_translation(Vec3::splat(0.8 * s.sqrt()), glam::Quat::IDENTITY, *p), material: Material { emissive: [c[0] * 2.2, c[1] * 2.2, c[2] * 2.2], ..toon(*c) } });
            objs.push(Object { mesh: tongues, transform: Mat4::from_scale_rotation_translation(Vec3::new(0.45, 0.45, 0.55) * s.sqrt(), glam::Quat::from_rotation_z(0.4), *p + Vec3::Z * 0.03), material: Material { emissive: [c[0] * 3.0 + 2.0, c[1] * 3.0 + 2.0, c[2] * 3.0 + 2.0], ..toon([1.0, 1.0, 1.0]) } });
            lights.push(PointLight { position: *p + Vec3::Z * 0.4, color: *c, intensity: 10.0 * s, range: 11.0 + 4.0 * s, spot: None, shadows: false, size: 0.3, along: Vec3::ZERO, across: Vec3::ZERO });
        }
        for (p, c, s, reach) in &parts.glows {
            lights.push(PointLight { position: *p, color: *c, intensity: *s, range: *reach, spot: None, shadows: false, size: 1.0, along: Vec3::ZERO, across: Vec3::ZERO });
        }
        for (p, dir, c, s, reach) in &parts.keys {
            lights.push(PointLight { position: *p, color: *c, intensity: *s, range: *reach, spot: Some(hearth_render::Spot { direction: *dir, inner: 12.0, outer: 26.0 }), shadows: true, size: 0.6, along: Vec3::ZERO, across: Vec3::ZERO });
        }
    }
    // the rooms of houses you can walk into: (middle, objects, lamps), added to a view near enough
    let mut interior_sets: Vec<(Vec3, Vec<Object>, Vec<PointLight>)> = Vec::new();
    // town houses: plaster in a timber frame, tiled roofs, shutters, lit windows, a lamp by each door
    if !floor.houses.is_empty() {
        let mut parts = kit::HouseParts::default();
        for hs in &floor.houses {
            let mut p = Vec3::from(hs.at) + Vec3::Z * 0.5;
            while cuts.field_at(&ground, p) > 0.0 && p.z > hs.at[2] - 20.0 {
                p.z -= 0.05;
            }
            kit::build_house(hs, p.z, &mut parts, &|m, c, a, b, h| add_box(m, c, a, b, h), &ball);
        }
        if std::env::var("CHECK_ROOMS").is_ok() {
            // every house's rooms checked: nothing in front of a door, a window or a ladder
            let mut bad = 0;
            for (k, (rooms, _, _)) in parts.interiors.iter().enumerate() {
                for line in rooms.blocked() {
                    println!("house {k} ({}): {line}", rooms.rooms.first().map(|r| r.name).unwrap_or("?"));
                    bad += 1;
                }
            }
            println!("{} houses with rooms, {bad} things in the way", parts.interiors.len());
            std::process::exit(0);
        }
        let plaster_tex = r.add_texture(&once("kit::plaster(512)", || kit::plaster(512)), 512, 512).expect("plaster");
        let tile_tex = r.add_texture(&once("kit::tiles(512)", || kit::tiles(512)), 512, 512).expect("roof tiles");
        let mut put = |m: &MeshData, mat: Material| {
            if !m.indices.is_empty() {
                objs.push(Object { mesh: r.add_mesh(m).unwrap(), transform: Mat4::IDENTITY, material: mat });
            }
        };
        for (m, c) in &parts.plaster {
            put(m, Material { texture: Some(plaster_tex), uv_scale: 2.5, painted_detail: 0.5, damp: 0.45, damp_height: 1.6, damp_softness: 0.3, ..toon(*c) });
        }
        put(&parts.timber, Material { texture: Some(timber_tex), uv_scale: 1.6, ..toon([0.55, 0.48, 0.45]) });
        put(&parts.stone, Material { texture: Some(wall_tex), uv_scale: 1.6, ..toon([0.95, 0.92, 0.88]) });
        for (m, c) in &parts.roofs {
            put(m, Material { texture: Some(tile_tex), ..toon(*c) });
        }
        for (m, c) in &parts.painted {
            put(m, Material { texture: Some(timber_tex), uv_scale: 1.2, ..toon([c[0] * 2.2, c[1] * 2.2, c[2] * 2.2]) });
        }
        put(&parts.windows, Material { emissive: [0.85, 0.5, 0.22], ..toon([0.9, 0.7, 0.45]) });
        put(&parts.dark_windows, Material { roughness: 0.2, ..toon([0.08, 0.1, 0.14]) });
        for (m, c) in parts.flowers.iter().chain(&parts.props) {
            put(m, toon(*c));
        }
        for (at, c, i) in parts.lights {
            lights.push(PointLight { position: at, color: c, intensity: i * 4.0, range: 9.0, spot: None, shadows: false, size: 0.4, along: Vec3::ZERO, across: Vec3::ZERO });
        }
        // houses you can walk into: glass in the windows, and their rooms
        put(&parts.glass, Material { color: [0.75, 0.82, 0.85, 0.22], roughness: 0.05, kind: MaterialKind::Glass, ..Material::default() });
        // their rooms: kept apart, and drawn only for a view near enough to see into them (a game loads the rooms of
        // the houses near the player)
        for (rooms, out_c, in_c) in &parts.interiors {
            let mut set: Vec<Object> = Vec::new();
            let mut set_lights: Vec<PointLight> = Vec::new();
            // the outer walls always (they're the house's outside)
            if !rooms.outer_walls.indices.is_empty() {
                objs.push(Object { mesh: r.add_mesh(&rooms.outer_walls).unwrap(), transform: Mat4::IDENTITY, material: Material { texture: Some(plaster_tex), uv_scale: 2.5, painted_detail: 0.5, damp: 0.45, damp_height: 1.6, damp_softness: 0.3, ..toon(*out_c) } });
            }
            let mut put_room = |m: &MeshData, mat: Material| {
                if !m.indices.is_empty() {
                    set.push(Object { mesh: r.add_mesh(m).unwrap(), transform: Mat4::IDENTITY, material: mat });
                }
            };
            // plain lime-washed walls inside: no grain or specks on them
            put_room(&rooms.inner_walls, toon(*in_c));
            put_room(&rooms.floors, Material { texture: Some(timber_tex), uv_scale: 1.1, ..toon([0.72, 0.58, 0.46]) });
            put_room(&rooms.timber, Material { texture: Some(timber_tex), uv_scale: 0.0, ..toon([0.5, 0.42, 0.38]) });
            put_room(&rooms.furniture, Material { texture: Some(timber_tex), uv_scale: 0.0, ..toon([0.68, 0.52, 0.4]) });
            put_room(&rooms.stone, Material { texture: Some(wall_tex), uv_scale: 1.2, ..toon([0.8, 0.76, 0.72]) });
            put_room(&rooms.iron, toon([0.12, 0.11, 0.11]));
            put_room(&rooms.door_iron, toon([0.12, 0.11, 0.11]));
            put_room(&rooms.flames, Material { emissive: [2.4, 1.3, 0.45], ..toon([1.0, 0.8, 0.4]) });
            for (m, c) in &rooms.things {
                put_room(m, toon(*c));
            }
            for &(at, c, i, reach) in &rooms.lights {
                set_lights.push(PointLight { position: at, color: c, intensity: i, range: reach, spot: None, shadows: false, size: 0.3, along: Vec3::ZERO, across: Vec3::ZERO });
            }
            let tris: usize = [&rooms.outer_walls, &rooms.inner_walls, &rooms.floors, &rooms.timber, &rooms.furniture, &rooms.stone, &rooms.iron, &rooms.door_iron, &rooms.flames].iter().map(|m| m.indices.len() / 3).sum::<usize>() + rooms.things.iter().map(|(m, _)| m.indices.len() / 3).sum::<usize>();
            let centre = rooms.rooms.iter().fold(Vec3::ZERO, |a, rm| a + (rm.min + rm.max) * 0.5) / rooms.rooms.len().max(1) as f32;
            if std::env::var("ROOMS").is_ok() {
                eprintln!("rooms of an open house at {:?}: {} triangles, {} lamps", centre.to_array(), tris, rooms.lights.len());
                for room in &rooms.rooms {
                    eprintln!("room: {} from {:?} to {:?}", room.name, room.min.to_array(), room.max.to_array());
                }
            }
            interior_sets.push((centre, set, set_lights));
        }
    }
    // strings of paper lanterns: a sagging cord, lanterns hanging from it, each a small warm light
    let (mut cord_m, mut lantern_m) = (MeshData::default(), MeshData::default());
    let mut lantern_col = [1.0, 0.62, 0.3];
    for g in &floor.garlands {
        let (a, c) = (Vec3::from(g.from), Vec3::from(g.to));
        let sag = a.distance(c) * 0.08;
        let at = |t: f32| a + (c - a) * t - Vec3::Z * sag * (std::f32::consts::PI * t).sin();
        let n = 40;
        for k in 0..n {
            let (p0, p1) = (at(k as f32 / n as f32), at((k + 1) as f32 / n as f32));
            let d = (p1 - p0) * 0.5;
            add_box(&mut cord_m, p0 + d, d, d.cross(Vec3::Z).normalize_or(Vec3::X) * 0.012, Vec3::Z * 0.012);
        }
        let col = g.color.unwrap_or([1.0, 0.62, 0.3]);
        lantern_col = col;
        for j in 0..g.count {
            let t = (j as f32 + 0.5) / g.count as f32;
            let hang = at(t) - Vec3::Z * 0.35;
            add_box(&mut cord_m, hang + Vec3::Z * 0.17, Vec3::X * 0.01, Vec3::Y * 0.01, Vec3::Z * 0.17);
            let rows: Vec<(Vec<Vec3>, Vec3)> = (0..=8).map(|i| {
                let tt = i as f32 / 8.0;
                let rr = 0.2 * (std::f32::consts::PI * (0.08 + tt * 0.84)).sin();
                let cc = hang - Vec3::Z * 0.55 * tt;
                ((0..12).map(|q| { let ang = q as f32 / 12.0 * std::f32::consts::TAU; cc + Vec3::new(ang.cos(), ang.sin(), 0.0) * rr }).collect(), cc)
            }).collect();
            lathe_grid(&mut lantern_m, &rows, false);
            lights.push(PointLight { position: hang - Vec3::Z * 0.28, color: col, intensity: 1.6, range: 7.0, spot: None, shadows: false, size: 0.4, along: Vec3::ZERO, across: Vec3::ZERO });
        }
    }
    if !lantern_m.indices.is_empty() {
        objs.push(Object { mesh: r.add_mesh(&cord_m).unwrap(), transform: Mat4::IDENTITY, material: toon([0.25, 0.18, 0.12]) });
        let c = lantern_col;
        objs.push(Object { mesh: r.add_mesh(&lantern_m).unwrap(), transform: Mat4::IDENTITY, material: Material { emissive: [c[0] * 2.2, c[1] * 2.2, c[2] * 2.2], ..toon(c) } });
    }
    // rolling stone doors: a thick disc with a bevelled rim and a hole through its middle (for the bar that turns it)
    let mut door_m = MeshData::default();
    for ds in &floor.door_stones {
        let mut p = Vec3::from(ds.at);
        while cuts.field_at(&ground, p) > 0.0 && p.z > ds.at[2] - 30.0 {
            p.z -= 0.05;
        }
        let axis = Vec3::new(ds.facing[0], ds.facing[1], 0.0).normalize_or(Vec3::X);
        let side = axis.cross(Vec3::Z);
        let c = p + Vec3::Z * ds.radius;
        let th = ds.radius * 0.32;
        let sides = 48usize;
        // the profile across the disc's thickness: (offset along the axis, radius)
        let prof = [(-0.5, 0.18), (-0.5, 0.9), (-0.42, 1.0), (0.42, 1.0), (0.5, 0.9), (0.5, 0.18)];
        let rows: Vec<(Vec<Vec3>, Vec3)> = prof.iter().map(|&(t, rr)| {
            let cc = c + axis * th * t;
            ((0..sides).map(|j| {
                let a = j as f32 / sides as f32 * std::f32::consts::TAU;
                let wob = 1.0 + 0.015 * (a * 7.0).sin();
                cc + (side * a.cos() + Vec3::Z * a.sin()) * ds.radius * rr * wob
            }).collect(), cc)
        }).collect();
        lathe_grid(&mut door_m, &rows, false);
        // the hole's lining
        let hole: Vec<(Vec<Vec3>, Vec3)> = [-0.5f32, 0.5].iter().map(|&t| {
            let cc = c + axis * th * t;
            ((0..sides).map(|j| {
                let a = j as f32 / sides as f32 * std::f32::consts::TAU;
                cc + (side * a.cos() + Vec3::Z * a.sin()) * ds.radius * 0.18
            }).collect(), cc)
        }).collect();
        lathe_grid(&mut door_m, &hole, true);
    }
    if !door_m.indices.is_empty() {
        objs.push(Object { mesh: r.add_mesh(&door_m).unwrap(), transform: Mat4::IDENTITY, material: Material { texture: Some(rock_tex), uv_scale: 2.0, shade, ..toon(floor.stone_tint.unwrap_or([1.0, 1.0, 1.0])) } });
    }
    // falling water: many thin streaks from the hole in the roof to the water, foam where it lands
    for (k, f) in floor.falls.iter().enumerate() {
        // molten falls: hot streaks among darker cooling ones (crust), so it reads as pouring rock, not a lit sheet
        let (mut fall_m, mut foam_m, mut crust_m) = (MeshData::default(), MeshData::default(), MeshData::default());
        let top = Vec3::from(f.top);
        let drop = top.z - f.bottom;
        let n = (f.width * 18.0) as i64;
        for j in 0..n {
            let h = |q: u64| hash(k as i64 * 1000 + j, q as i64, 51);
            let x = (h(1) - 0.5) * f.width;
            let y = (h(2) - 0.5) * f.width * 0.35;
            let start = top + Vec3::new(x, y, -h(3) * 1.5);
            // the curtain spreads as it falls; each streak breaks into pieces
            let pieces = 8 + (h(4) * 8.0) as i64;
            let mut z = 0.0;
            for q in 0..pieces {
                let len = drop / pieces as f32 * (0.5 + h(10 + q as u64) * 0.45);
                let t = (z + len * 0.5) / drop;
                let spread = 1.0 + t * 0.5;
                let c = Vec3::new(top.x + (start.x - top.x) * spread, top.y + (start.y - top.y) * spread, start.z - z - len * 0.5);
                let into = if f.glow.is_some() && hash(k as i64 * 1000 + j, q as i64, 53) < 0.45 { &mut crust_m } else { &mut fall_m };
                let wide = if f.glow.is_some() { 0.08 + h(5) * h(20 + q as u64) * 0.35 } else { 0.03 + h(5) * h(20 + q as u64) * 0.22 };
                add_box(into, c, Vec3::Z * len * 0.5, Vec3::X * wide, Vec3::Y * if f.glow.is_some() { 0.08 } else { 0.03 });
                z += drop / pieces as f32;
            }
        }
        let lit = f.glow.unwrap_or([0.55, 0.75, 0.9]);
        lights.push(PointLight { position: Vec3::new(top.x, top.y, f.bottom + 2.5), color: lit, intensity: if f.glow.is_some() { 30.0 } else { 6.0 }, range: if f.glow.is_some() { 40.0 } else { 22.0 }, spot: None, shadows: false, size: f.width, along: Vec3::ZERO, across: Vec3::ZERO });
        for j in 0..40 {
            let h = |q: u64| hash(k as i64 * 1000 + j, q as i64, 52);
            let a = h(1) * std::f32::consts::TAU;
            let d = h(2).sqrt() * f.width * 0.9;
            let at = Vec3::new(top.x + a.cos() * d, top.y + a.sin() * d * 0.6, f.bottom + 0.05);
            let b = ball(0.4 + h(3) * 0.7);
            let base = foam_m.vertices.len() as u32;
            foam_m.vertices.extend(b.vertices.iter().map(|v| Vertex { pos: (Vec3::from(v.pos) * Vec3::new(1.0, 1.0, 0.25) + at).to_array(), ..*v }));
            foam_m.indices.extend(b.indices.iter().map(|i| i + base));
        }
        if !fall_m.indices.is_empty() {
            let (stream, splash) = match f.glow {
                Some(g) => (Material { emissive: [g[0] * 4.0, g[1] * 4.0, g[2] * 4.0], ..toon(g) }, Material { emissive: [g[0] * 2.5, g[1] * 2.5, g[2] * 2.5], ..toon(g) }),
                None => (Material { emissive: [0.18, 0.26, 0.32], ..toon([0.70, 0.82, 0.92]) }, Material { emissive: [0.20, 0.26, 0.30], ..toon([0.85, 0.92, 0.98]) }),
            };
            objs.push(Object { mesh: r.add_mesh(&fall_m).unwrap(), transform: Mat4::IDENTITY, material: stream });
            if let (Some(g), false) = (f.glow, crust_m.indices.is_empty()) {
                objs.push(Object { mesh: r.add_mesh(&crust_m).unwrap(), transform: Mat4::IDENTITY, material: Material { emissive: [g[0] * 0.5, g[1] * 0.3, g[2] * 0.2], ..toon([0.16, 0.07, 0.04]) } });
            }
            objs.push(Object { mesh: r.add_mesh(&foam_m).unwrap(), transform: Mat4::IDENTITY, material: splash });
        }
    }
    let mut stalks = MeshData::default();
    let (mut capcols, mut capmesh, mut gillmesh): (Vec<[f32; 3]>, Vec<MeshData>, Vec<MeshData>) = (Vec::new(), Vec::new(), Vec::new());
    let mut spots = MeshData::default();
    let mut shrooms: Vec<(Vec3, f32, f32, [f32; 3], u32)> = Vec::new();
    // what glows without being a lamp of its own (caps, root tangles): where, its colour, how much light it gives
    let mut glowing: Vec<(Vec3, [f32; 3], f32)> = rune_lights.clone();
    glowing.extend(lava_glow.iter().copied());
    for (k, mu) in floor.mushrooms.iter().enumerate() {
        let col = [mu[5], mu[6], mu[7]];
        shrooms.push((Vec3::new(mu[0], mu[1], mu[2]), mu[3], mu[4], col, k as u32 * 7 + 1));
        // a little cluster of small ones around each big one's foot
        let n = 2 + (hash(k as i64, 5, 33) * 4.0) as u32;
        for j in 0..n {
            let a = hash(k as i64, j as i64, 34) * 6.283;
            let d = mu[4] * 0.25 + 0.6 + hash(k as i64, j as i64, 35) * 1.6;
            let h = 0.35 + hash(k as i64, j as i64, 36) * 0.9;
            shrooms.push((Vec3::new(mu[0] + a.cos() * d, mu[1] + a.sin() * d, mu[2]), h, 0.22 + h * 0.3, col, k as u32 * 7 + 2 + j));
        }
    }
    for &(foot, hgt, cap, col, seed) in &shrooms {
        let sd = seed as i64;
        let mut p = foot;
        while cuts.field_at(&ground, p) > 0.0 && p.z > foot.z - 30.0 {
            p.z -= 0.05;
        }
        p.z -= 0.15;
        let lean = Vec3::new(hash(sd, 1, 71) - 0.5, hash(sd, 2, 71) - 0.5, 0.0) * hgt * 0.35;
        let stem = cap * 0.14 + 0.04;
        // the stalk's centre line: rises, leans, and bows a little
        let centre = |t: f32| p + Vec3::Z * hgt * t + lean * (t * t);
        let top = centre(1.0);
        let tilt = (centre(1.0) - centre(0.9)).normalize();
        let (segs, rows) = (22usize, 18usize);
        // stalk: a bulb at the foot, slim waist, a slight frill (ring) under the cap
        let mut grid_rows = Vec::new();
        for i in 0..=rows {
            let t = i as f32 / rows as f32;
            let c = centre(t);
            let r = stem * (1.0 + 1.1 * (1.0 - t).powi(7) - 0.12 * t + 0.35 * (-((t - 0.86) / 0.035).powi(2)).exp());
            let fwd = (centre((t + 0.02).min(1.0)) - centre((t - 0.02).max(0.0))).normalize();
            let side = fwd.cross(Vec3::X).normalize_or(Vec3::Y);
            let up = fwd.cross(side);
            let mut row = Vec::new();
            for j in 0..segs {
                let a = j as f32 / segs as f32 * 6.283;
                let w = 1.0 + 0.04 * (a * 3.0 + t * 9.0 + seed as f32).sin();
                row.push(c + (side * a.cos() + up * a.sin()) * r * w);
            }
            grid_rows.push((row, c));
        }
        lathe_grid(&mut stalks, &grid_rows, false);
        // the cap: a broad dome that curls down at a wavy rim
        let ci = match capcols.iter().position(|c| *c == col) {
            Some(i) => i,
            None => {
                capcols.push(col);
                capmesh.push(MeshData::default());
                gillmesh.push(MeshData::default());
                capcols.len() - 1
            }
        };
        let side = tilt.cross(Vec3::X).normalize_or(Vec3::Y);
        let up2 = tilt.cross(side);
        let dome = cap * (0.42 + hash(sd, 3, 72) * 0.25);
        let flat = |r: f32, a: f32, z: f32| top + (side * a.cos() + up2 * a.sin()) * r + tilt * z;
        let cseg = 40usize;
        let mut cap_rows = Vec::new();
        for i in 0..=14 {
            let u = i as f32 / 14.0;
            let mut row = Vec::new();
            for j in 0..cseg {
                let a = j as f32 / cseg as f32 * 6.283;
                let wav = 1.0 + 0.05 * (a * 5.0 + seed as f32).sin() * u.powi(3) + 0.03 * (a * 11.0).sin() * u.powi(4);
                let r = cap * (u * 1.02).min(1.0) * wav;
                let z = dome * (1.0 - u.powf(2.3)) - cap * 0.16 * ((u - 0.8) / 0.2).clamp(0.0, 1.0).powi(2);
                row.push(flat(r, a, z));
            }
            cap_rows.push((row, top));
        }
        lathe_grid(&mut capmesh[ci], &cap_rows, false);
        // the gills underneath: radial ridges from the rim in to the stalk, glowing
        let mut gill_rows = Vec::new();
        for i in 0..=10 {
            let u = 1.0 - i as f32 / 10.0;
            let mut row = Vec::new();
            for j in 0..(cseg * 3) {
                let a = j as f32 / (cseg * 3) as f32 * 6.283;
                let wav = 1.0 + 0.05 * (a * 5.0 + seed as f32).sin() * u.powi(3);
                let r = (stem + (cap * 0.97 - stem) * u) * wav;
                let ridge = (a * 60.0).sin().abs().powf(0.5) * cap * 0.07 * (u * (1.0 - u) * 4.0).min(1.0);
                let z = -cap * 0.15 * u.powi(2) + dome * 0.12 * (1.0 - u) - ridge;
                row.push(flat(r, a, z));
            }
            gill_rows.push((row, top));
        }
        lathe_grid(&mut gillmesh[ci], &gill_rows, true);
        // pale spots on the big caps
        if hgt > 1.4 {
            let n = 6 + (hash(sd, 4, 73) * 8.0) as u32;
            for j in 0..n {
                let u = 0.15 + hash(sd, j as i64, 74) * 0.65;
                let a = hash(sd, j as i64, 75) * 6.283;
                let z = dome * (1.0 - u.powf(2.3));
                let at = flat(cap * u, a, z + cap * 0.005);
                let sr = cap * (0.05 + hash(sd, j as i64, 76) * 0.06);
                let b = ball(sr);
                let base = spots.vertices.len() as u32;
                spots.vertices.extend(b.vertices.iter().map(|v| Vertex { pos: (Vec3::from(v.pos) * Vec3::new(1.0, 1.0, 0.35) + at).to_array(), ..*v }));
                spots.indices.extend(b.indices.iter().map(|i| i + base));
            }
        }
        if hgt > 1.4 {
            // a glowing cap lights up and out as much as down: its whole lit area counts
            glowing.push((top + tilt * dome * 0.5, col, cap * cap * 2.2));
        }
        if hgt > 3.0 {
            // three lamps round the stalk under the cap's rim, not one on the stalk itself (that burned a white
            // patch into the stalk right next to it)
            for q in 0..3 {
                let a = q as f32 * 2.094 + seed as f32;
                let at = top - tilt * (cap * 0.5 + 0.6) + (side * a.cos() + up2 * a.sin()) * cap * 0.65;
                lights.push(PointLight { position: at, color: col, intensity: 3.5 * cap / 3.0, range: 6.0 * cap + 4.0, spot: None, shadows: false, size: cap * 0.3, along: Vec3::ZERO, across: Vec3::ZERO });
            }
        }
    }
    // drifting glowing spores in the air above each grove, and glowing moss patches on the ground
    let (mut spore, mut moss) = (MeshData::default(), MeshData::default());
    for (k, mu) in floor.mushrooms.iter().enumerate() {
        let sd = k as i64;
        for j in 0..(14 + (mu[3] * 4.0) as i64) {
            let a = hash(sd, j, 81) * 6.283;
            let d = hash(sd, j, 82) * (mu[4] * 2.5 + 2.0);
            let at = Vec3::new(mu[0] + a.cos() * d, mu[1] + a.sin() * d, mu[2] + 0.5 + hash(sd, j, 83) * mu[3] * 1.3);
            if cuts.field_at(&ground, at) > 0.0 {
                continue;
            }
            let b = ball(0.05 + hash(sd, j, 84) * 0.06);
            let base = spore.vertices.len() as u32;
            spore.vertices.extend(b.vertices.iter().map(|v| Vertex { pos: (Vec3::from(v.pos) + at).to_array(), ..*v }));
            spore.indices.extend(b.indices.iter().map(|i| i + base));
        }
        for j in 0..0 {
            let a = hash(sd, j, 85) * 6.283;
            let d = hash(sd, j, 86) * (mu[4] + 1.5);
            let mut at = Vec3::new(mu[0] + a.cos() * d, mu[1] + a.sin() * d, mu[2]);
            while cuts.field_at(&ground, at) > 0.0 && at.z > mu[2] - 30.0 {
                at.z -= 0.05;
            }
            let rr = 0.6 + hash(sd, j, 87) * 1.4;
            let b = ball(rr);
            let base = moss.vertices.len() as u32;
            moss.vertices.extend(b.vertices.iter().map(|v| Vertex { pos: (Vec3::from(v.pos) * Vec3::new(1.0, 0.8, 0.05) + at).to_array(), ..*v }));
            moss.indices.extend(b.indices.iter().map(|i| i + base));
        }
    }
    // lichen: look out from each point in many directions; where the ray meets rock, a soft glowing patch on it
    let grad = |p: Vec3| {
        let e = 0.15;
        Vec3::new(
            cuts.field_at(&ground, p + Vec3::X * e) - cuts.field_at(&ground, p - Vec3::X * e),
            cuts.field_at(&ground, p + Vec3::Y * e) - cuts.field_at(&ground, p - Vec3::Y * e),
            cuts.field_at(&ground, p + Vec3::Z * e) - cuts.field_at(&ground, p - Vec3::Z * e),
        )
        .normalize_or(Vec3::Z)
    };
    let mut lich: Vec<(MeshData, [f32; 3])> = Vec::new();
    for (k, l) in floor.lichen.iter().enumerate() {
        let (from, reach, n, col) = (Vec3::new(l[0], l[1], l[2]), l[3], l[4] as i64, [l[5], l[6], l[7]]);
        let mut m = MeshData::default();
        for j in 0..n {
            let sd = k as i64 * 1000 + j;
            let z = hash(sd, 1, 91) * 0.7 - 0.35;
            let a = hash(sd, 2, 91) * 6.283;
            let dir = Vec3::new(a.cos() * (1.0 - z * z).max(0.0).sqrt(), a.sin() * (1.0 - z * z).max(0.0).sqrt(), z);
            let mut t = 0.5;
            while t < reach && cuts.field_at(&ground, from + dir * t) <= 0.0 {
                t += 0.4;
            }
            if t >= reach {
                continue;
            }
            let hit = from + dir * (t - 0.25);
            let nrm = -grad(hit);
            let side = nrm.cross(Vec3::Z).normalize_or(Vec3::X);
            let up = nrm.cross(side);
            // a patch is a sheet laid over the rock itself, with ragged gaps: glowing growth that follows the stone
            let size = 1.5 + hash(sd, 3, 91) * 3.0;
            let g = 30i32;
            let mut pts = vec![None; ((g + 1) * (g + 1)) as usize];
            for iu in 0..=g {
                for iv in 0..=g {
                    let (u, v) = (iu as f32 / g as f32 * 2.0 - 1.0, iv as f32 / g as f32 * 2.0 - 1.0);
                    let mut q = hit + (side * u + up * v) * size + nrm * 1.5;
                    let mut steps = 0;
                    while cuts.field_at(&ground, q) <= 0.0 && steps < 60 {
                        q -= nrm * 0.06;
                        steps += 1;
                    }
                    if steps < 60 {
                        pts[(iu * (g + 1) + iv) as usize] = Some((q + nrm * 0.03, u, v));
                    }
                }
            }
            for iu in 0..g {
                for iv in 0..g {
                    let ids = [iu * (g + 1) + iv, (iu + 1) * (g + 1) + iv, (iu + 1) * (g + 1) + iv + 1, iu * (g + 1) + iv + 1];
                    let quad: Vec<_> = ids.iter().filter_map(|&i| pts[i as usize]).collect();
                    if quad.len() < 4 {
                        continue;
                    }
                    let (u, v) = (quad[0].1, quad[0].2);
                    let wob = noise3(Vec3::new(u * 2.6, v * 2.6, sd as f32 * 0.37)) * 0.6 + noise3(Vec3::new(u * 9.0, v * 9.0, sd as f32 * 0.71)) * 0.35;
                    if u * u + v * v + wob > 0.7 {
                        continue;
                    }
                    let base = m.vertices.len() as u32;
                    for &(q, uu, vv) in &quad {
                        m.vertices.push(Vertex { pos: q.to_array(), normal: nrm.to_array(), uv: [uu, vv] });
                    }
                    m.indices.extend([base, base + 1, base + 2, base, base + 2, base + 3, base, base + 2, base + 1, base, base + 3, base + 2]);
                }
            }
            if j % 2 == 0 {
                lights.push(PointLight { position: hit + nrm * 0.8, color: col, intensity: 5.0 * size, range: 5.0 + size * 3.0, spot: None, shadows: false, size: size * 0.5, along: Vec3::ZERO, across: Vec3::ZERO });
            }
        }
        lich.push((m, col));
    }
    for (m, col) in lich {
        if !m.indices.is_empty() {
            objs.push(Object { mesh: r.add_mesh(&m).unwrap(), transform: Mat4::IDENTITY, material: Material { emissive: [col[0] * 0.7, col[1] * 0.7, col[2] * 0.7], ..toon(col) } });
        }
    }
    // roots: find the roof above, hang thin round strands down that wander a little and fork into rootlets; their
    // lower ends glow, brightest at the tips; each tangle lights what's round it with one soft lamp among the strands
    let (mut rootm, mut glowm, mut tips) = (MeshData::default(), MeshData::default(), MeshData::default());
    let mut root_col = [0.0f32; 3];
    for (k, rt) in floor.roots.iter().enumerate() {
        let col = [rt[5], rt[6], rt[7]];
        root_col = col;
        let (mut tip_sum, mut tip_n) = (Vec3::ZERO, 0.0f32);
        for j in 0..rt[4] as i64 {
            let sd = k as i64 * 1000 + j;
            let a = hash(sd, 1, 95) * 6.283;
            let d = hash(sd, 2, 95).sqrt() * rt[3];
            let mut top = Vec3::new(rt[0] + a.cos() * d, rt[1] + a.sin() * d, rt[2]);
            // the root's place must be in the open (air is positive); climb to the roof above it
            if cuts.field_at(&ground, top) <= 0.0 {
                continue;
            }
            while cuts.field_at(&ground, top) > 0.0 && top.z < rt[2] + 60.0 {
                top.z += 0.3;
            }
            if top.z >= rt[2] + 60.0 {
                continue;
            }
            top.z += 0.3;
            // never down into the floor: at most most of the way to the ground (or water) below
            let mut gap = 0.0;
            while cuts.field_at(&ground, top - Vec3::Z * (gap + 0.6)) > 0.0 && gap < 60.0 {
                gap += 0.3;
            }
            let longest = rt.get(8).copied().unwrap_or(17.0);
            let len = (longest * (0.18 + hash(sd, 3, 95).powf(0.7) * 0.82)).min(gap * (0.45 + hash(sd, 5, 95) * 0.4));
            if len < 0.8 {
                continue;
            }
            let ph = hash(sd, 6, 95) * 6.283;
            let wander = 0.25 + hash(sd, 7, 95) * 0.5;
            let curve = |t: f32| top - Vec3::Z * len * t + Vec3::new((t * 3.4 + ph).sin() - ph.sin(), (t * 2.7 + ph * 1.3).cos() - (ph * 1.3).cos(), 0.0) * wander * t.sqrt();
            let thick = 0.05 + hash(sd, 8, 95) * 0.04;
            let tip = strand(&mut rootm, &mut glowm, &curve, thick, 0.012, 0.72);
            bead(&mut tips, tip, thick * 1.1);
            tip_sum += tip;
            tip_n += 1.0;
            // rootlets: one to three forks off the middle, out and down
            for f in 0..(1 + (hash(sd, 9, 95) * 3.0) as i64) {
                let ft = 0.25 + hash(sd, 10 + f, 95) * 0.45;
                let from = curve(ft);
                let fa = hash(sd, 20 + f, 95) * 6.283;
                let out = Vec3::new(fa.cos(), fa.sin(), 0.0);
                let flen = len * (0.15 + hash(sd, 30 + f, 95) * 0.25);
                let fc = |t: f32| from + out * flen * 0.35 * t.sqrt() - Vec3::Z * flen * t;
                let ftip = strand(&mut rootm, &mut glowm, &fc, thick * 0.55, 0.008, 0.6);
                bead(&mut tips, ftip, thick * 0.7);
            }
        }
        if tip_n > 0.0 {
            let mid = tip_sum / tip_n + Vec3::Z * 1.2;
            glowing.push((mid, col, tip_n * 0.5));
            lights.push(PointLight { position: mid, color: col, intensity: 0.8 * tip_n.sqrt() * rt[3], range: rt[3] * 2.5 + 10.0, spot: None, shadows: false, size: rt[3], along: Vec3::ZERO, across: Vec3::ZERO });
        }
    }
    if !tips.indices.is_empty() {
        let col = root_col;
        objs.push(Object { mesh: r.add_mesh(&rootm).unwrap(), transform: Mat4::IDENTITY, material: Material { emissive: [col[0] * 0.02, col[1] * 0.02, col[2] * 0.02], ..toon([0.20, 0.15, 0.11]) } });
        objs.push(Object { mesh: r.add_mesh(&glowm).unwrap(), transform: Mat4::IDENTITY, material: Material { emissive: [col[0] * 0.55, col[1] * 0.55, col[2] * 0.55], ..toon([col[0] * 0.5, col[1] * 0.5, col[2] * 0.45]) } });
        objs.push(Object { mesh: r.add_mesh(&tips).unwrap(), transform: Mat4::IDENTITY, material: Material { emissive: [col[0] * 2.2, col[1] * 2.2, col[2] * 2.2], ..toon(col) } });
    }
    if !spore.indices.is_empty() {
        objs.push(Object { mesh: r.add_mesh(&spore).unwrap(), transform: Mat4::IDENTITY, material: Material { emissive: [2.0, 2.4, 1.8], ..toon([0.9, 1.0, 0.8]) } });
        let _ = &moss;
    }
    if !stalks.indices.is_empty() {
        objs.push(Object { mesh: r.add_mesh(&stalks).unwrap(), transform: Mat4::IDENTITY, material: Material { emissive: [0.03, 0.04, 0.05], ..toon([0.62, 0.61, 0.58]) } });
        if !spots.indices.is_empty() { objs.push(Object { mesh: r.add_mesh(&spots).unwrap(), transform: Mat4::IDENTITY, material: Material { emissive: [0.6, 0.65, 0.6], ..toon([0.95, 0.95, 0.9]) } }); }
        for ((caps, gills), col) in capmesh.iter().zip(&gillmesh).zip(&capcols) {
            let deep = [col[0] * 0.45 + 0.06, col[1] * 0.45 + 0.05, col[2] * 0.45 + 0.10];
            objs.push(Object { mesh: r.add_mesh(caps).unwrap(), transform: Mat4::IDENTITY, material: Material { emissive: [col[0] * 0.28, col[1] * 0.28, col[2] * 0.28], ..toon(deep) } });
            objs.push(Object { mesh: r.add_mesh(gills).unwrap(), transform: Mat4::IDENTITY, material: Material { emissive: [col[0] * 0.42, col[1] * 0.42, col[2] * 0.42], ..toon(*col) } });
        }
    }
    if !iron.indices.is_empty() {
        objs.push(Object { mesh: r.add_mesh(&iron).unwrap(), transform: Mat4::IDENTITY, material: Material { metallic: 0.6, ..toon([0.14, 0.13, 0.13]) } });
    }
    for g in &floor.glows {
        // an optional 9th value 0: a light with no glowing ball drawn (light off molten rock, off a far fire)
        if g.get(8).copied().unwrap_or(1.0) != 0.0 {
        objs.push(Object { mesh: glow_ball, transform: Mat4::from_translation(Vec3::new(g[0], g[1], g[2])), material: Material { emissive: { let k = 1.4 / g[3].max(g[4]).max(g[5]).max(0.05); [g[3] * k, g[4] * k, g[5] * k] }, ..toon([g[3], g[4], g[5]]) } });
        }
        // optional 7th and 8th values: how bright and how far (a shaft of daylight lights a whole pit)
        let (intensity, range) = (g.get(6).copied().unwrap_or(400.0), g.get(7).copied().unwrap_or(120.0));
        lights.push(PointLight { position: Vec3::new(g[0], g[1], g[2]), color: [g[3], g[4], g[5]], intensity, range, spot: None, shadows: false, size: 2.0, along: Vec3::ZERO, across: Vec3::ZERO });
    }
    // light given back by the rock: from every lamp, rays out all round; where each meets rock, its share of the
    // light (less the further it went) is collected in 10 m cells; each cell becomes one soft wide lamp set back from
    // the rock toward where the light came from. No object goes with these lamps, so nothing glows in the air.
    if floor.bounce > 0.0 {
        let fib = |k: usize, n: usize| {
            let z = 1.0 - 2.0 * (k as f32 + 0.5) / n as f32;
            let a = k as f32 * 2.399_963;
            let r = (1.0 - z * z).max(0.0).sqrt();
            Vec3::new(a.cos() * r, a.sin() * r, z)
        };
        let rays = 96usize;
        let mut cells: std::collections::HashMap<(i32, i32, i32), (Vec3, Vec3, f32, f32)> = std::collections::HashMap::new();
        // the glowing things, and the lamps that aren't standing in for one (torches, braziers, crystals, glows)
        let mut sources: Vec<(Vec3, [f32; 3], f32)> = glowing.clone();
        let lamp_only = glowing.is_empty();
        if lamp_only {
            sources.extend(lights.iter().map(|l| (l.position, l.color, l.intensity)));
        }
        for (pos, color, strength) in sources {
            // what it sends along one ray, as the rock hands back about a third of it (scaled by `bounce`)
            let l = PointLight { position: pos, color, intensity: strength, range: 0.0, spot: None, shadows: false, size: 0.0, along: Vec3::ZERO, across: Vec3::ZERO };
            let power = l.intensity * 0.35 * 8.0;
            for k in 0..rays {
                let dir = fib(k, rays);
                let mut t = 0.6;
                while t < 80.0 && cuts.field_at(&ground, l.position + dir * t) > 0.0 {
                    t += 0.5;
                }
                if t >= 80.0 || t < 1.2 {
                    continue;
                }
                let hit = l.position + dir * t;
                let w = power / rays as f32 / (1.0 + (t / 40.0).powi(2));
                let back = (t * 0.45).min(7.0);
                let at = hit - dir * back;
                // a lamp set further back must be brighter to light the rock it stands for as much
                let w = w * (back / 3.0).powi(2).clamp(0.3, 6.0);
                let key = ((at.x / 10.0).floor() as i32, (at.y / 10.0).floor() as i32, (at.z / 10.0).floor() as i32);
                let e = cells.entry(key).or_insert((Vec3::ZERO, Vec3::ZERO, 0.0, 0.0));
                e.0 += at * w;
                e.1 += Vec3::from(l.color) * w;
                e.2 += w;
                e.3 += back * w;
            }
        }
        let mut given: Vec<(Vec3, Vec3, f32, f32)> = cells.into_values().filter(|c| c.2 > 0.0).map(|(p, c, w, b)| (p / w, c / w, w, b / w)).collect();
        given.sort_by(|a, b| b.2.total_cmp(&a.2));
        given.truncate(600);
        eprintln!("light given back by the rock: {} soft lamps", given.len());
        if std::env::var("BOUNCE_DEBUG").is_ok() {
            for (p, _, w, _) in &given {
                eprintln!("vpl {:.1} {:.1} {:.1} {:.2}", p.x, p.y, p.z, w * floor.bounce);
            }
        }
        for (p, c, w, back) in given {
            // evened out (as a painter would): far, faintly lit rock comes up more than rock near the glow
            let i = (4.0 * (w * floor.bounce).sqrt()).min(40.0);
            // as big as it stands back from the rock: it stands for a lit patch of rock, not a point
            lights.push(PointLight { position: p, color: c.to_array(), intensity: i, range: 16.0 + i.sqrt() * 2.0, spot: None, shadows: false, size: back * 2.0, along: Vec3::ZERO, across: Vec3::ZERO });
        }
    }
    let rock = (s.positions.clone(), rock.chunks_exact(3).map(|t| [t[0], t[1], t[2]]).collect());
    Made { objects: objs, lights, rooms: interior_sets, rock, meshes: draft.meshes, pictures: draft.pictures }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let floor: Floor = serde_json::from_str(&std::fs::read_to_string(&args[1]).expect("the floor file")).expect("a floor");
    let out = std::path::PathBuf::from(args.get(2).cloned().unwrap_or_else(|| "labyrinth".into()));
    std::fs::create_dir_all(&out).expect("the pictures' folder");
    // `fly=<moves.json>` renders camera moves frame by frame (<out>/<move>/0000.png ...) instead of still views
    let moves: Vec<Move> = match args.get(3).and_then(|a| a.strip_prefix("fly=")) {
        Some(path) => serde_json::from_str(&std::fs::read_to_string(path).expect("the moves file")).expect("a list of moves"),
        None => Vec::new(),
    };
    let shots: Vec<String> = if !moves.is_empty() {
        Vec::new()
    } else {
        args.get(3).map(|s| s.split(',').map(String::from).collect()).unwrap_or_else(|| floor.views.keys().cloned().collect())
    };

    let cuts = dig(&floor);
    let ground = |_x: f32, _y: f32| 0.0f32;
    if let Ok(v) = std::env::var("PROBE") {
        // what's at a place: air (positive) or rock (negative), from the top down
        let p: Vec<f32> = v.split(',').filter_map(|t| t.parse().ok()).collect();
        for z in (0..30).map(|k| p[2] - k as f32 * 4.0) {
            eprintln!("({}, {}, {z}): {:.1}", p[0], p[1], cuts.field_at(&ground, Vec3::new(p[0], p[1], z)));
        }
        return;
    }
    if let Ok(v) = std::env::var("NEEDLE_CHECK") {
        // thin columns of rock standing in the open: NEEDLE_CHECK=z1,z2,... (heights), one line each "x y z"
        for z in v.split(',').filter_map(|t| t.parse::<f32>().ok()) {
            for [x, y] in cuts.needles(&ground, z, 1.0) {
                println!("{x} {y} {z}");
            }
        }
        return;
    }
    if let Ok(v) = std::env::var("ROOF_CHECK") {
        // where the floor's caves break through to the sky: open places 1 m under the ground, as one line each "x y"
        let step: f32 = v.parse().unwrap_or(4.0);
        for [x, y] in cuts.breaks_through(&ground, 1.0, step) {
            println!("{x} {y}");
        }
        return;
    }
    // WITHIN=x0,y0,z0,x1,y1,z1 builds only that box of the floor (for a picture inside a cavern too big to build)
    let within: Option<[f32; 6]> = std::env::var("WITHIN").ok().and_then(|v| { let p: Vec<f32> = v.split(',').filter_map(|t| t.parse().ok()).collect(); (p.len() == 6).then(|| [p[0], p[1], p[2], p[3], p[4], p[5]]) });
    // SIZE=1080x1920 for a vertical picture
    let (w, h) = std::env::var("SIZE")
        .ok()
        .and_then(|s| s.split_once('x').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?))))
        .unwrap_or((1920u32, 1080u32));
    let mut r = Renderer::headless(w, h).expect("a graphics card (or lavapipe)");
    let fixed = Fixed::new(&mut r, &floor);
    let placed = build(&floor, &cuts, within, None, &fixed).place(&mut r, &mut Pictures::new());
    let (objs, lights, interior_sets) = (placed.objects, placed.lights, placed.rooms);
    let toon = |c: [f32; 3]| Material { color: [c[0], c[1], c[2], 1.0], roughness: 0.9, kind: MaterialKind::Toon, ink: false, ..Material::default() };
    let flame = r.add_mesh(&ball(0.11)).unwrap();
    eprintln!("{} lamps", lights.len());
    // the camera stands at a person's shoulder over the floor below where it's put (third person), unless it floats
    let stand = |e: [f32; 3], float: bool| -> Option<Vec3> {
        let mut eye = Vec3::from(e);
        if cuts.field_at(&ground, eye) <= 0.0 {
            return None;
        }
        if !float {
            let mut z = eye.z;
            while cuts.field_at(&ground, Vec3::new(eye.x, eye.y, z)) > 0.0 && z > eye.z - 40.0 {
                z -= 0.1;
            }
            eye.z = z + 2.3;
        }
        Some(eye)
    };
    // every picture to make: (file, eye, look, carry, field of view)
    let mut jobs: Vec<(std::path::PathBuf, Vec3, Vec3, Option<String>, f32)> = Vec::new();
    for shot in &shots {
        let Some(v) = floor.views.get(shot) else { eprintln!("no view {shot}"); continue };
        let Some(eye) = stand(v.eye, v.float) else {
            eprintln!("view {shot}: its eye is inside the rock; put it inside a hall or room");
            continue;
        };
        jobs.push((out.join(format!("{shot}.png")), eye, Vec3::from(v.look), v.carry.clone(), 62.0));
    }
    for m in &moves {
        let (Some(a), Some(b)) = (stand(m.eye, m.float), stand(m.to_eye, m.float)) else {
            eprintln!("move {}: an eye is inside the rock", m.name);
            continue;
        };
        let dir = out.join(&m.name);
        std::fs::create_dir_all(&dir).expect("the move's folder");
        for i in 0..m.frames {
            let t = if m.frames > 1 { i as f32 / (m.frames - 1) as f32 } else { 0.0 };
            // half linear, half smoothstep: keeps moving through the cut but settles at the ends
            let e = 0.5 * t + 0.5 * t * t * (3.0 - 2.0 * t);
            let look = Vec3::from(m.look).lerp(Vec3::from(m.to_look), e);
            jobs.push((dir.join(format!("{i:04}.png")), a.lerp(b, e), look, m.carry.clone(), m.fov.unwrap_or(62.0)));
        }
    }
    for (file, eye, look, carry, fov) in &jobs {
        let (eye, look) = (*eye, *look);
        // the player's own light, where the camera's character would hold it
        let mut lights_here = lights.clone();
        let mut objs_here = objs.clone();
        let fwd = (look - eye).normalize_or_zero();
        let right = fwd.cross(Vec3::Z).normalize_or_zero();
        match carry.as_deref() {
            Some("torch") => {
                let p = eye + right * 0.75 + fwd * 1.9 - Vec3::Z * 0.75;
                lights_here.push(PointLight { position: p, color: [1.0, 0.6, 0.28], intensity: 16.0, range: 16.0, spot: None, shadows: false, size: 0.15, along: Vec3::ZERO, across: Vec3::ZERO });
                objs_here.push(Object { mesh: flame, transform: Mat4::from_scale_rotation_translation(Vec3::splat(0.7), glam::Quat::IDENTITY, p), material: Material { emissive: [6.0, 2.6, 0.7], ..toon([1.0, 0.6, 0.2]) } });
            }
            Some("magic") => {
                let p = eye - right * 0.8 + fwd * 2.2 + Vec3::Z * 0.4;
                lights_here.push(PointLight { position: p, color: [0.55, 0.75, 1.0], intensity: 30.0, range: 26.0, spot: None, shadows: false, size: 0.3, along: Vec3::ZERO, across: Vec3::ZERO });
                objs_here.push(Object { mesh: flame, transform: Mat4::from_scale_rotation_translation(Vec3::splat(1.0), glam::Quat::IDENTITY, p), material: Material { emissive: [3.0, 5.0, 8.0], ..toon([0.7, 0.85, 1.0]) } });
            }
            _ => {}
        }
        // the rooms of houses within about 30 m (100 ft)
        let mut near_rooms = 0;
        for (centre, set, set_lights) in &interior_sets {
            if centre.distance(eye) < 30.0 {
                objs_here.extend(set.iter().cloned());
                lights_here.extend(set_lights.iter().cloned());
                near_rooms += 1;
            }
        }
        if !interior_sets.is_empty() {
            eprintln!("houses with rooms: {} in all, {} near enough to load", interior_sets.len(), near_rooms);
        }
        // the lamps that reach the camera's surroundings first (the renderer lights every pixel with the first few
        // and lists the rest by where they reach): nearest by how far their reach falls short of the camera
        lights_here.sort_by(|a, b| (a.position.distance(eye) - a.range).total_cmp(&(b.position.distance(eye) - b.range)));
        if std::env::var("DEBUG_ID").is_ok() {
            // each object drawn flat in a colour that says which it is (index = r + 8 g + 64 b, each in eighths)
            for (k, o) in objs_here.iter_mut().enumerate() {
                let (r, g, b) = ((k % 8) as f32 / 7.0, ((k / 8) % 8) as f32 / 7.0, ((k / 64) % 8) as f32 / 7.0);
                o.material = Material { emissive: [r * 4.0, g * 4.0, b * 4.0], ..toon([0.0, 0.0, 0.0]) };
            }
            eprintln!("objects: {}", objs_here.len());
        }
        let scene = Scene { camera: Camera { eye, target: look, fov: *fov, near: 0.1, far: 2000.0, ..Camera::default() }, lights: lights_here, objects: objs_here, ..floor.air() };
        let t_frame = std::time::Instant::now();
        let img = r.render(&scene).expect("a frame");
        // a second frame of the same view: its time is the drawing alone (the first also sets things up)
        let t1 = t_frame.elapsed();
        let t_again = std::time::Instant::now();
        if std::env::var("TIME_FRAME").is_ok() {
            let _ = r.render(&scene).expect("a frame");
            eprintln!("frame: first {:.1?}, again {:.1?}", t1, t_again.elapsed());
        }
        image::save_buffer(file, &img, w, h, image::ColorType::Rgba8).expect("saving");
        println!("saved {}", file.display());
    }
}

/// A small round flame.
/// Rings of points around a centre line, joined into a smooth surface (closed around each ring), normals facing away
/// from each ring's centre (or toward it when `inward`; flipped for the underside of a cap).
fn lathe_grid(m: &mut MeshData, rows: &[(Vec<Vec3>, Vec3)], inward: bool) {
    let n = rows[0].0.len();
    let base = m.vertices.len() as u32;
    for (i, (row, c)) in rows.iter().enumerate() {
        for j in 0..n {
            let along = rows[(i + 1).min(rows.len() - 1)].0[j] - rows[i.saturating_sub(1)].0[j];
            let around = row[(j + 1) % n] - row[(j + n - 1) % n];
            let mut nrm = around.cross(along).normalize_or(Vec3::Z);
            let out = (row[j] - *c).normalize_or(Vec3::Z);
            if inward {
                if nrm.z > 0.0 {
                    nrm = -nrm;
                }
            } else if nrm.dot(out) < 0.0 {
                nrm = -nrm;
            }
            m.vertices.push(Vertex { pos: row[j].to_array(), normal: nrm.to_array(), uv: [j as f32 / n as f32, i as f32 / rows.len() as f32] });
        }
    }
    for i in 0..rows.len() as u32 - 1 {
        for j in 0..n as u32 {
            let (a, b) = (base + i * n as u32 + j, base + i * n as u32 + (j + 1) % n as u32);
            let (c, d) = (a + n as u32, b + n as u32);
            m.indices.extend([a, b, d, a, d, c, a, d, b, a, c, d]);
        }
    }
}

fn ball(radius: f32) -> MeshData {
    let (rings, segs) = (8u32, 12u32);
    let mut vertices = Vec::new();
    for i in 0..=rings {
        let a = std::f32::consts::PI * i as f32 / rings as f32;
        for j in 0..=segs {
            let b = std::f32::consts::TAU * j as f32 / segs as f32;
            let n = Vec3::new(a.sin() * b.cos(), a.sin() * b.sin(), a.cos());
            vertices.push(Vertex { pos: (n * radius * Vec3::new(1.0, 1.0, 1.6)).to_array(), normal: n.to_array(), uv: [j as f32 / segs as f32, i as f32 / rings as f32] });
        }
    }
    let mut indices = Vec::new();
    for i in 0..rings {
        for j in 0..segs {
            let a = i * (segs + 1) + j;
            let c = a + segs + 1;
            indices.extend([a, c, a + 1, a + 1, c, c + 1]);
        }
    }
    MeshData { vertices, indices, ..MeshData::default() }
}

/// A box round `c` with half-extents along three axes (any directions), flat-shaded, added to a mesh.
fn add_box(m: &mut MeshData, c: Vec3, a: Vec3, b: Vec3, h: Vec3) {
    let faces = [(a, b, h), (-a, h, b), (b, h, a), (-b, a, h), (h, a, b), (-h, b, a)];
    for (n, u, v) in faces {
        let base = m.vertices.len() as u32;
        let nn = n.normalize_or_zero();
        for (su, sv) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let p = c + n + u * su + v * sv;
            m.vertices.push(Vertex { pos: p.to_array(), normal: nn.to_array(), uv: [(su + 1.0) * 0.5, (sv + 1.0) * 0.5] });
        }
        // wind the face to point along n
        let (p0, p1, p2) = (c + n - u - v, c + n + u - v, c + n + u + v);
        if (p1 - p0).cross(p2 - p0).dot(n) >= 0.0 {
            m.indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        } else {
            m.indices.extend([base, base + 2, base + 1, base, base + 3, base + 2]);
        }
    }
}

/// A crystal: a six-sided shard from `base` along `dir`, pointed at the tip, flat-shaded.
fn add_shard(m: &mut MeshData, base: Vec3, dir: Vec3, len: f32, r: f32) {
    let side = dir.any_orthonormal_vector();
    let up = dir.cross(side);
    let ring = |t: f32, rr: f32| -> Vec<Vec3> { (0..6).map(|k| { let a = k as f32 / 6.0 * std::f32::consts::TAU; base + dir * t + (side * a.cos() + up * a.sin()) * rr }).collect() };
    let (bot, top) = (ring(0.0, r * 0.8), ring(len * 0.78, r));
    let tip = base + dir * len;
    let mut tri = |a: Vec3, b: Vec3, c: Vec3| {
        let n = (b - a).cross(c - a).normalize_or_zero();
        let i = m.vertices.len() as u32;
        for p in [a, b, c] {
            m.vertices.push(Vertex { pos: p.to_array(), normal: n.to_array(), uv: [0.5, 0.5] });
        }
        m.indices.extend([i, i + 1, i + 2]);
    };
    for k in 0..6 {
        let j = (k + 1) % 6;
        tri(bot[k], bot[j], top[j]);
        tri(bot[k], top[j], top[k]);
        tri(top[k], top[j], tip);
    }
}

/// Seamless periodic value noise on a grid `cells` across, 0..1.
fn pnoise(u: f32, v: f32, cells: i64, k: u64) -> f32 {
    let (gx, gy) = (u * cells as f32, v * cells as f32);
    let (xi, yi) = (gx.floor() as i64, gy.floor() as i64);
    let (fx, fy) = (gx - xi as f32, gy - yi as f32);
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let h = |a: i64, b: i64| hash(a.rem_euclid(cells), b.rem_euclid(cells), k);
    let a = h(xi, yi) + (h(xi + 1, yi) - h(xi, yi)) * sx;
    let b = h(xi, yi + 1) + (h(xi + 1, yi + 1) - h(xi, yi + 1)) * sx;
    a + (b - a) * sy
}

fn put(out: &mut [u8], i: usize, c: [f32; 3]) {
    for k in 0..3 {
        out[i * 4 + k] = (c[k].clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8;
    }
    out[i * 4 + 3] = 255;
}

/// Natural cave rock: layered strata running across (v is height on walls), broken by cracks, with grit.
fn rock(n: usize) -> Vec<u8> {
    let mut out = vec![0u8; n * n * 4];
    for j in 0..n {
        for i in 0..n {
            let (u, v) = (i as f32 / n as f32, j as f32 / n as f32);
            let warp = pnoise(u, v, 4, 11) * 0.08;
            let band = ((v + warp) * 9.0).fract();
            let layer = (((v + warp) * 9.0).floor() as i64).rem_euclid(9);
            let tone = 0.75 + hash(layer, 0, 21) * 0.4;
            let edge = 1.0 - (1.0 - (band - 0.5).abs() * 2.0).powf(10.0) * 0.45; // dark seams between layers
            let mottle = 0.8 + pnoise(u, v, 8, 13) * 0.3 + pnoise(u, v, 32, 17) * 0.15;
            // a few fine fractures across the layers (thin, short, not contour lines)
            let f = pnoise(u, v, 10, 19);
            let crack = if pnoise(u, v, 3, 29) > 0.62 { 0.6 + 0.4 * ((f - 0.5).abs() * 60.0).clamp(0.0, 1.0) } else { 1.0 };
            let grit = 0.92 + hash(i as i64, j as i64, 23) * 0.16;
            let warm = hash(layer, 1, 25) * 0.08;
            let k = tone * edge * mottle * crack * grit;
            put(&mut out, j * n + i, [0.33 * k + warm, 0.30 * k + warm * 0.6, 0.30 * k]);
        }
    }
    out
}

/// Carved stone: courses of squared blocks with staggered joints, each block its own shade, worn edges.
fn ashlar(n: usize) -> Vec<u8> {
    let mut out = vec![0u8; n * n * 4];
    let (rows, cols) = (4.0f32, 2.0f32);
    for j in 0..n {
        for i in 0..n {
            let (u, v) = (i as f32 / n as f32, j as f32 / n as f32);
            let row = (v * rows).floor();
            let uu = u * cols + if row as i64 % 2 == 1 { 0.5 } else { 0.0 };
            let col = uu.floor();
            let (fu, fv) = (uu.fract(), (v * rows).fract());
            let joint = fu.min(1.0 - fu).min((fv.min(1.0 - fv)) * cols / rows * 2.0);
            let mortar = (joint / 0.025).clamp(0.0, 1.0);
            let bevel = 1.0 + (1.0 - (joint / 0.06).clamp(0.0, 1.0)) * 0.12 * if fv < 0.5 { 1.0 } else { -1.0 };
            let block = 0.8 + hash(col as i64 % (cols as i64), row as i64, 31) * 0.3;
            let wear = 0.85 + pnoise(u, v, 16, 33) * 0.2 + hash(i as i64, j as i64, 35) * 0.08;
            let k = block * wear * bevel * (0.35 + 0.65 * mortar);
            put(&mut out, j * n + i, [0.44 * k, 0.41 * k, 0.40 * k]);
        }
    }
    out
}

/// Loose ground: grit and pebbles on dark earth.
fn gravel(n: usize) -> Vec<u8> {
    let mut out = vec![0u8; n * n * 4];
    for j in 0..n {
        for i in 0..n {
            let (u, v) = (i as f32 / n as f32, j as f32 / n as f32);
            let base = 0.75 + pnoise(u, v, 6, 41) * 0.3 + pnoise(u, v, 24, 43) * 0.15;
            // pebbles: bright rounded spots from a few cells
            let peb = pnoise(u, v, 48, 45);
            let pebble = if peb > 0.72 { 1.25 } else if peb < 0.2 { 0.75 } else { 1.0 };
            let grit = 0.9 + hash(i as i64, j as i64, 47) * 0.2;
            let k = base * pebble * grit;
            put(&mut out, j * n + i, [0.30 * k, 0.27 * k, 0.24 * k]);
        }
    }
    out
}

/// A bone between two points: a slim shaft, with rounded knobs at the ends when `knobs`.
fn bone(m: &mut MeshData, a: Vec3, b: Vec3, r: f32, knobs: bool) {
    let d = (b - a) * 0.5;
    let side = d.cross(Vec3::Z).normalize_or(Vec3::X) * r;
    let up = d.normalize_or_zero().cross(side).normalize_or(Vec3::Z) * r;
    add_box(m, (a + b) * 0.5, d, side, up);
    if knobs {
        for e in [a, b] {
            let k = ball(r * 1.9);
            let base = m.vertices.len() as u32;
            m.vertices.extend(k.vertices.iter().map(|v| Vertex { pos: (Vec3::from(v.pos) * Vec3::new(1.0, 1.0, 0.6) + e).to_array(), ..*v }));
            m.indices.extend(k.indices.iter().map(|i| i + base));
        }
    }
}

/// A round strand along `curve` (t from 0 at the top to 1 at the tip), thinning from `r0` to `r1`; past `glow_from`
/// it goes into the second mesh (the glowing part). Returns the tip.
fn strand(bark: &mut MeshData, glow: &mut MeshData, curve: &dyn Fn(f32) -> Vec3, r0: f32, r1: f32, glow_from: f32) -> Vec3 {
    let (rows, sides) = (16usize, 7usize);
    let ring = |t: f32| -> (Vec<Vec3>, Vec3) {
        let c = curve(t);
        let fwd = (curve((t + 0.02).min(1.0)) - curve((t - 0.02).max(0.0))).normalize_or(-Vec3::Z);
        let side = fwd.cross(Vec3::X).normalize_or(Vec3::Y);
        let up = fwd.cross(side);
        let r = r0 + (r1 - r0) * t.powf(0.8);
        ((0..sides).map(|j| {
            let a = j as f32 / sides as f32 * 6.283;
            c + (side * a.cos() + up * a.sin()) * r
        }).collect(), c)
    };
    let split = ((glow_from * rows as f32) as usize).clamp(1, rows - 1);
    let upper: Vec<_> = (0..=split).map(|i| ring(i as f32 / rows as f32)).collect();
    let lower: Vec<_> = (split..=rows).map(|i| ring(i as f32 / rows as f32)).collect();
    lathe_grid(bark, &upper, false);
    lathe_grid(glow, &lower, false);
    curve(1.0)
}

/// A small glowing drop hanging at a strand's tip.
fn bead(m: &mut MeshData, at: Vec3, r: f32) {
    let b = ball(r);
    let base = m.vertices.len() as u32;
    m.vertices.extend(b.vertices.iter().map(|v| Vertex { pos: (Vec3::from(v.pos) * Vec3::new(1.0, 1.0, 1.7) + at - Vec3::Z * r * 0.6).to_array(), ..*v }));
    m.indices.extend(b.indices.iter().map(|i| i + base));
}

/// A fire in a bowl: a tall middle tongue and a ring of smaller ones leaning out and curling up, each a soft
/// teardrop with a pointed tip.
fn fire_tongues() -> MeshData {
    let mut m = MeshData::default();
    let tongue = |m: &mut MeshData, base: Vec3, lean: Vec3, len: f32, r: f32| {
        let rows: Vec<(Vec<Vec3>, Vec3)> = (0..=14).map(|i| {
            let t = i as f32 / 14.0;
            // leaning out at the foot, curling back up toward the tip
            let c = base + lean * len * (t * (1.0 - t) * 1.6) + Vec3::Z * len * t;
            let w = r * (std::f32::consts::PI * t.powf(0.45)).sin().max(0.0) * (1.0 - t).powf(0.35);
            ((0..12).map(|j| {
                let a = j as f32 / 12.0 * std::f32::consts::TAU;
                c + Vec3::new(a.cos(), a.sin(), 0.0) * w.max(0.002)
            }).collect(), c)
        }).collect();
        lathe_grid(m, &rows, false);
    };
    tongue(&mut m, Vec3::ZERO, Vec3::ZERO, 1.0, 0.24);
    for k in 0..7 {
        let a = k as f32 / 7.0 * std::f32::consts::TAU;
        let out = Vec3::new(a.cos(), a.sin(), 0.0);
        tongue(&mut m, out * 0.16, out * (0.3 + hash(k, 1, 77) * 0.3), 0.4 + hash(k, 2, 77) * 0.35, 0.13 + hash(k, 3, 77) * 0.05);
    }
    m
}
