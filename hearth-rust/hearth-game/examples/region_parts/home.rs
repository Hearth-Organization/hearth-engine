//! Going indoors. Every Blender building has a door, and behind it rooms of its own (`<set>-room-..`, `-innroom-`,
//! `-templeroom-` ...): which plan, whether it's laid out the other way round, and what colour its walls, wood and cloth are
//! come from the house, so no two neighbours live alike and a house is always the same one. The rooms are made when the door
//! is opened, far under the house, and let go when she leaves.

use crate::stock::{Made, Stock, Stood};
use glam::{Mat4, Vec3};
use hearth_game::town::Surface;
use hearth_game::WholeScene;
use hearth_physics::{Body, Shape, ShapeKind};
use hearth_render::{Material, MeshData, Object, PointLight, Renderer, Vertex};
use hearth_world::{Entity, Transform, World};
use std::collections::HashMap;

/// How far under the ground the rooms are (metres): anything that deep is indoors.
const UNDER: f32 = 160.0;
/// The Colossus's town far deeper: nothing of the country above shows through its windows.
const DEEP: f32 = 2400.0;

/// Whether `z` is indoors, where the ground is at `ground`.
pub fn indoors(z: f32, ground: f32) -> bool {
    z < ground - UNDER * 0.6
}

#[derive(Clone)]
pub struct Doorway {
    pub at: Vec3,
    /// The building's own turn.
    turn: f32,
    room: usize,
    seed: u64,
    kind: String,
    tints: Tints,
}

/// A building's own colours, each times its surface's: walls, roof tiles, timber, door, shutters, awning, slates and thatch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tints(pub [[f32; 3]; 7]);

impl Tints {
    /// Its colours, by its number: most walls near white, a few boldly painted.
    pub fn of(seed: u64, shutter: [f32; 3], awning: [f32; 3]) -> Tints {
        let pick = |k: u64, of: &[[f32; 3]]| of[(crate::hash(seed as i64, k as i64, 1451) * of.len() as f32) as usize % of.len()];
        let wall = [[1.0, 1.0, 1.0], [1.02, 0.96, 0.84], [1.0, 0.88, 0.72], [0.88, 0.95, 1.0], [0.92, 1.0, 0.88], [1.04, 0.90, 0.86], [0.94, 0.92, 0.90], [1.02, 0.94, 0.68], [0.80, 0.88, 0.94], [1.0, 0.82, 0.76]];
        // (tiles: red, plum, orange, chestnut, blue slate, moss, golden)
        let roof = [[1.0, 1.0, 1.0], [1.0, 1.0, 1.0], [0.72, 0.62, 0.78], [1.22, 1.35, 0.95], [0.62, 0.86, 0.92], [0.46, 1.15, 2.2], [0.52, 1.30, 1.05], [1.30, 1.95, 1.35]];
        let slate = [[1.0, 1.0, 1.0], [0.78, 0.78, 0.84], [1.10, 1.02, 0.94], [0.86, 0.98, 0.90], [0.92, 0.86, 0.98]];
        let wood = [[1.0, 1.0, 1.0], [0.72, 0.68, 0.66], [1.35, 1.22, 1.08], [1.12, 0.88, 0.72], [0.90, 0.94, 1.0]];
        let door = [[1.0, 1.0, 1.0], [0.50, 0.86, 0.80], [1.0, 0.44, 0.38], [0.48, 0.64, 1.0], [0.62, 0.92, 0.48], [1.15, 0.92, 0.50], [0.62, 0.58, 0.60]];
        Tints([pick(1, &wall), pick(2, &roof), pick(3, &wood), pick(4, &door), shutter, awning, pick(5, &slate)])
    }

    /// Which of them paints a surface, if any does.
    pub fn slot(s: Surface) -> Option<usize> {
        match s {
            Surface::Plaster => Some(0),
            Surface::Terracotta => Some(1),
            Surface::Slate | Surface::Thatch => Some(6),
            Surface::Timber => Some(2),
            Surface::Door => Some(3),
            Surface::Shutter => Some(4),
            Surface::Awning => Some(5),
            _ => None,
        }
    }
}

/// The region's front doors and the rooms behind them.
#[derive(Default)]
pub struct Homes {
    pub doors: Vec<Doorway>,
    rooms: Vec<Made>,
    mats: HashMap<Surface, Material>,
    /// The buildings' outsides, to be drawn where any stand near enough.
    pub copies: Vec<crate::stock::Copies>,
    /// An airship's propeller.
    pub propeller: Option<Made>,
}

/// Where she is indoors.
pub struct Inside {
    pub door: usize,
    pub out: Vec3,
    /// The door itself, out in the street.
    way: Doorway,
    /// Where its helm stands, if it's somewhere that has one.
    pub helm: Option<Vec3>,
    /// Where its rooms stand, and whether they're the Colossus's.
    pub place: Mat4,
    pub town: bool,
    /// Aboard a ship or an airship, and its propellers: what they're made of, where each turns.
    pub craft: Option<crate::voyage::Craft>,
    blades: Vec<Object>,
    hubs: Vec<Vec3>,
    pub hull: Vec<Vec3>,
    /// A church or a hall, high and long.
    pub great: bool,
    objects: Vec<Object>,
    solid: Entity,
    lamps: usize,
    pub fires: Vec<(Vec3, f32, f32)>,
    pub far: f32,
    /// Who's at home: where they stand, which way they face, what they do.
    pub folk: Vec<(Vec3, f32, String)>,
    pub seed: u64,
}

/// A mesh the other way round, left for right.
pub fn flipped(m: &MeshData) -> MeshData {
    let vertices = m.vertices.iter().map(|v| Vertex { pos: [-v.pos[0], v.pos[1], v.pos[2]], normal: [-v.normal[0], v.normal[1], v.normal[2]], uv: v.uv }).collect();
    MeshData { vertices, indices: m.indices.chunks_exact(3).flat_map(|t| [t[0], t[2], t[1]]).collect(), ..Default::default() }
}

impl Homes {
    pub fn gather(stock: &Stock, stood: &[Stood], rooms: Vec<Made>, mats: &HashMap<Surface, Material>, copies: Vec<crate::stock::Copies>) -> Homes {
        let mut doors = Vec::new();
        for s in stood {
            let m = &stock.made[s.made];
            let Some(p) = m.doors.first().filter(|_| !matches!(m.kind.as_str(), "ship" | "airship" | "airdock")) else { continue };
            let want = match m.kind.as_str() { "house" | "cottage" => "room".to_string(), k => format!("{k}room") };
            // (its own land's rooms where there are any, else the heartland's)
            let set = m.name.split('-').next().unwrap_or_default();
            let of = |own: bool| rooms.iter().enumerate().filter(|(_, r)| r.kind == want && (r.name.starts_with(set) == own)).map(|q| q.0).collect::<Vec<_>>();
            let of = Some(of(true)).filter(|v| !v.is_empty()).unwrap_or_else(|| of(false));
            if of.is_empty() {
                continue;
            }
            let at = s.at.transform_point3(*p);
            let seed = s.seed;
            let ahead = s.at.transform_vector3(Vec3::Y);
            doors.push(Doorway { at, turn: ahead.y.atan2(ahead.x) - std::f32::consts::FRAC_PI_2, room: of[(crate::hash(seed as i64, 5, 1453) * of.len() as f32) as usize % of.len()], seed, kind: m.kind.clone(), tints: s.tints });
        }
        let first = doors.first().map(|d: &Doorway| { let a = d.turn - std::f32::consts::FRAC_PI_2; let p = (d.at + Vec3::new(a.cos(), a.sin(), 0.0) * 0.6) / 0.3048; format!("; one at {:.1},{:.1}", p.x, p.y) }).unwrap_or_default();
        eprintln!("{} front doors to go in by, {} kinds of rooms{first}", doors.len(), rooms.len());
        // (DOORS=1: where each kind's first few are, for looking at them)
        if std::env::var("DOORS").is_ok() {
            let mut told = HashMap::new();
            for d in &doors {
                let n = told.entry((d.kind.clone(), d.room)).or_insert(0);
                *n += 1;
                if *n == 1 {
                    let a = d.turn - std::f32::consts::FRAC_PI_2;
                    let p = (d.at + Vec3::new(a.cos(), a.sin(), 0.0) * 0.6) / 0.3048;
                    eprintln!("door: {} into {} at {:.1},{:.1} facing {:.0}", d.kind, rooms[d.room].name, p.x, p.y, a.to_degrees());
                }
            }
        }
        Homes { doors, rooms, mats: mats.clone(), copies, propeller: None }
    }

    /// The Colossus's gate, wherever it stands now (`yaw`: the way in).
    pub fn gate(&self, at: Vec3, yaw: f32) -> Option<Doorway> {
        let room = self.rooms.iter().position(|r| r.kind == "townroom")?;
        Some(Doorway { at, turn: yaw - std::f32::consts::FRAC_PI_2, room, seed: 400, kind: "colossus".into(), tints: Tints::of(400, [0.36, 0.48, 0.42], [0.62, 0.22, 0.20]) })
    }

    /// The way aboard a ship or an airship.
    pub fn aboard(&self, craft: crate::voyage::Craft, at: Vec3) -> Option<Doorway> {
        let room = self.rooms.iter().position(|r| r.kind == format!("{}room", craft.name()))?;
        let at = Vec3::new(0.0, 0.0, at.z.min(200.0));
        Some(Doorway { at, turn: 0.0, room, seed: 77, kind: craft.name().into(), tints: Tints::of(77, [0.20, 0.36, 0.42], [0.16, 0.34, 0.52]) })
    }

    /// The door she's at, and what to say.
    pub fn at(&self, p: Vec3) -> Option<(usize, String)> {
        let (k, d) = self.doors.iter().enumerate().map(|(k, d)| (k, d.at.truncate().distance(p.truncate()) + (d.at.z - p.z).abs() * 0.4)).min_by(|a, b| a.1.total_cmp(&b.1))?;
        let to = match self.doors[k].kind.as_str() { "inn" => "the inn", "shop" => "the shop", "smithy" => "the smithy", "temple" => "the temple", "hall" => "the hall", _ => "" };
        (d < 1.9).then(|| (k, if to.is_empty() { "E: go in".into() } else { format!("E: go into {to}") }))
    }

    /// Opens a door: the rooms made, lit and solid. Gives where she stands and which way she faces.
    pub fn enter(&self, w: &mut World, r: &mut Renderer, k: usize, d: &Doorway) -> Option<(Inside, Vec3, f32)> {
        let room = self.rooms.get(d.room)?;
        let town = d.kind == "colossus";
        let craft = crate::voyage::Craft::ALL.into_iter().find(|c| c.name() == d.kind);
        let flip = !town && craft.is_none() && crate::hash(d.seed as i64, 7, 1459) < 0.5;
        let sign = if flip { -1.0 } else { 1.0 };
        let place = Mat4::from_translation(d.at - Vec3::Z * if town { DEEP } else if craft.is_some() { -crate::voyage::ALOFT } else { UNDER }) * Mat4::from_rotation_z(d.turn);
        let set = |p: &Vec3| place.transform_point3(Vec3::new(p.x * sign, p.y, p.z));
        // (its walls inside another colour than out, its cloths its own)
        let tints = Tints::of(d.seed ^ 0x5bd1, d.tints.0[4], [[0.62, 0.20, 0.18], [0.22, 0.40, 0.52], [0.30, 0.46, 0.26], [0.70, 0.52, 0.20], [0.46, 0.28, 0.50], [0.76, 0.42, 0.24]][d.seed as usize % 6]);
        // (the elves' temple has its pools of the painted cloth's surface: water, never red)
        let tints = if room.name.starts_with("elven-temple") { Tints::of(d.seed ^ 0x5bd1, [0.16, 0.44, 0.50], [0.30, 0.46, 0.26]) } else { tints };
        let (mut objects, mut vertices, mut triangles) = (Vec::new(), Vec::new(), Vec::new());
        for (surf, m) in &room.levels[0].parts {
            let turned = if flip { Some(flipped(m)) } else { None };
            let m = turned.as_ref().unwrap_or(m);
            let mut material = *self.mats.get(surf)?;
            // (planks indoors are floors and tables: the household's wood, never the front door's paint)
            if let Some(slot) = Tints::slot(*surf).map(|k| if k == 3 { 2 } else { k }).filter(|k| !town || *k == 4 || *k == 5) {
                let t = tints.0[slot];
                material.color = if slot == 4 || slot == 5 { [t[0], t[1], t[2], 1.0] } else { [material.color[0] * t[0], material.color[1] * t[1], material.color[2] * t[2], 1.0] };
            }
            material.sheltered = craft.is_none();
            objects.push(Object { mesh: r.add_mesh(m).ok()?, transform: place, material });
            if !matches!(surf, Surface::Leaf | Surface::Bloom) {
                let n = vertices.len() as u32;
                vertices.extend(m.vertices.iter().map(|v| place.transform_point3(Vec3::from(v.pos))));
                triangles.extend(m.indices.chunks_exact(3).map(|t| [t[0] + n, t[1] + n, t[2] + n]));
            }
        }
        let hubs: Vec<Vec3> = room.propellers.iter().map(&set).collect();
        let blades = self.propeller.iter().filter(|_| !hubs.is_empty()).flat_map(|p| &p.levels[0].parts).filter_map(|(surf, m)| Some(Object { mesh: r.add_mesh(m).ok()?, transform: Mat4::IDENTITY, material: *self.mats.get(surf)? })).collect();
        let solid = w.spawn_named("indoors", Transform::default());
        w.insert(solid, Body::Fixed);
        w.insert(solid, Shape::new(ShapeKind::Mesh { vertices, triangles }));
        let fires: Vec<(Vec3, f32, f32)> = room.smoke.iter().map(|p| (set(p), 0.26, 0.72)).collect();
        let light = |position, intensity, range| PointLight { position, color: [1.0, 0.70, 0.38], intensity, range, spot: None, shadows: false, size: 0.3, along: Vec3::ZERO, across: Vec3::ZERO };
        let mut lights: Vec<PointLight> = fires.iter().map(|f| light(f.0 + Vec3::Z * 0.6, 4.5, 9.0)).collect();
        lights.extend(room.lamps.iter().map(|p| if town { light(set(p), 8.0, 13.0) } else { light(set(p), 5.5, 9.5) }));
        if town {
            // (its great lamps, out over the ground ahead)
            lights.extend([-9.0, 9.0].map(|x| PointLight { color: [1.0, 0.86, 0.62], ..light(set(&Vec3::new(x, 54.0, 14.0)), 420.0, 130.0) }));
        }
        let door = set(room.doors.first().unwrap_or(&Vec3::new(0.0, 0.9, 0.0)));
        // (a few steps in already, so the camera has room behind her)
        let start = door + place.transform_vector3(Vec3::Y) * 1.3;
        let lamps = lights.len();
        if let Some(s) = w.resource_mut::<WholeScene>() {
            lights.append(&mut s.0.lights);
            s.0.lights = lights;
        }
        // (yaw 0 faces the front door, 90 along +x; hers and theirs are measured from the world's +x)
        let folk = room.folk.iter().map(|(p, yaw, trade)| { let a = yaw.to_radians(); let way = place.transform_vector3(Vec3::new(a.sin() * sign, -a.cos(), 0.0)); (set(p), way.y.atan2(way.x), trade.clone()) }).collect();
        Some((Inside { place, town, craft, blades, hubs, hull: room.hull.clone(), great: matches!(room.kind.as_str(), "templeroom" | "hallroom"), door: k, out: door, way: d.clone(), helm: room.helm.map(|p| set(&p)), objects, solid, lamps, fires, far: 3.9, folk, seed: d.seed }, start, d.turn + std::f32::consts::FRAC_PI_2))
    }
}

impl Inside {
    /// The rooms, to be drawn.
    pub fn draw(&self, time: f32, out: &mut Vec<Object>) {
        out.extend(self.objects.iter().cloned());
        for (k, h) in self.hubs.iter().enumerate() {
            let spin = Mat4::from_translation(*h) * Mat4::from_rotation_y(time * 9.0 * if k % 2 == 0 { 1.0 } else { -1.0 } + k as f32);
            out.extend(self.blades.iter().map(|b| Object { transform: spin, ..b.clone() }));
        }
    }

    /// Out again: where she stands before the door, facing the street.
    pub fn leave(self, w: &mut World) -> (Vec3, f32, Vec<hearth_render::MeshId>) {
        w.despawn(self.solid);
        if let Some(s) = w.resource_mut::<WholeScene>() {
            s.0.lights.drain(..self.lamps.min(s.0.lights.len()));
        }
        let d = &self.way;
        let a = d.turn - std::f32::consts::FRAC_PI_2;
        (d.at + Vec3::new(a.cos(), a.sin(), 0.0) * 0.9, a, self.objects.into_iter().map(|o| o.mesh).collect())
    }
}
