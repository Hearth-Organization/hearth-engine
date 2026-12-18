//! Destruction in the game (hearth-fracture on entities, Rapier for the pieces): give a thing a `Destructible` and
//! it breaks when it takes damage (`Damage`, from an explosion, a hit, a script). Its pieces come from the editor
//! (a `.hfracture` file baked in the Destruction tab) or are made the moment it breaks, crowded round the hit. What's
//! still joined falls as one body (convex hulls, never meshes), what's anchored to the ground stays standing, and
//! the hit throws pieces away from it. Small loose pieces are debris: once they've rested a while they shrink away,
//! and there are never more than the most allowed (the oldest go first), so a long fight stays light.

use std::collections::HashMap;
use std::path::PathBuf;

use glam::{Mat4, Vec3};
use hearth_fracture::{box_mesh, from_indexed, Collection, Graph, Tri};
use hearth_physics::{Body, Shape, ShapeKind, StartVelocity};
use hearth_render::{Material, MeshData, MeshId, Renderer, Vertex};
use hearth_world::{Entity, Name, Time, Transform, World};
use serde::{Deserialize, Serialize};

/// A thing that breaks. Saved in levels.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Destructible {
    /// Pieces baked in the editor (a `.hfracture` file, from the level's folder). Empty: it's broken when first
    /// hit, round the hit.
    pub file: String,
    /// The editor's set-up for baking (the graph of steps).
    pub graph: Option<Graph>,
    /// Broken while playing: how many pieces, and the seed (the same hit breaks it the same way).
    pub pieces: u32,
    pub seed: u64,
    /// Damage it takes to break a square metre of the faces between pieces.
    pub strength: f32,
    /// Pieces this close to its bottom stay put (built into the ground); below 0, nothing does.
    pub anchor_bottom: f32,
    /// The colour of the broken faces and pieces.
    pub color: [f32; 4],
    /// Seconds a small loose piece stays once it's come to rest.
    pub debris_seconds: f32,
    /// Pieces smaller than this (cubic metres) are debris.
    pub debris_volume: f32,
}

impl Default for Destructible {
    fn default() -> Destructible {
        Destructible { file: String::new(), graph: None, pieces: 24, seed: 1, strength: 400.0, anchor_bottom: 0.05, color: [0.62, 0.6, 0.57, 1.0], debris_seconds: 8.0, debris_volume: 0.08 }
    }
}

/// A piece (or pieces still joined) of something broken. Not saved.
#[derive(Clone, Debug, PartialEq)]
pub struct Chunk {
    /// The thing it broke from.
    pub root: Entity,
    pub parts: Vec<usize>,
    /// Its centre in the thing's own space at the time it broke (the chunk's own origin).
    pub origin: Vec3,
}

/// A small loose piece, tidied away once it has rested.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Debris {
    pub age: f32,
    pub resting: f32,
    pub last: Vec3,
    /// Seconds into shrinking away (0: not yet).
    pub shrinking: f32,
}

/// One blast or blow: everything breakable in `radius` takes up to `amount` (less further off).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blast {
    pub at: Vec3,
    pub radius: f32,
    pub amount: f32,
}

/// Damage this frame (a resource: explosions, weapons and scripts add to it).
#[derive(Clone, Debug, Default)]
pub struct Damage(pub Vec<Blast>);

/// Settings for every broken thing (a resource).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DestructionSettings {
    /// The most loose debris pieces at once (the i3 laptop: 60; the 5070: 400).
    pub most_debris: usize,
    /// How hard a blast throws pieces (metres a second at its middle).
    pub throw: f32,
}

impl Default for DestructionSettings {
    fn default() -> DestructionSettings {
        DestructionSettings { most_debris: 200, throw: 6.0 }
    }
}

struct BrokenThing {
    collection: Collection,
    /// Where it stood when it broke (no scale: the pieces are made at its size).
    frame: Mat4,
    look: Destructible,
}

/// Every broken thing (a resource), and what went wrong.
#[derive(Default)]
pub struct Broken {
    things: HashMap<Entity, BrokenThing>,
    meshes: HashMap<Entity, MeshId>,
    pub notes: Vec<String>,
}

impl Broken {
    /// How many pieces a broken thing has, and how many groups they're in now.
    pub fn pieces(&self, root: Entity) -> Option<(usize, usize)> {
        self.things.get(&root).map(|t| (t.collection.parts.len(), t.collection.clusters().len()))
    }
}

/// The mesh a thing breaks from, in its own space at its size: its box shape, a cube, or its grey box.
pub fn own_mesh(w: &World, e: Entity) -> Vec<Tri> {
    let scale = w.get::<Transform>(e).map(|t| t.scale).unwrap_or(Vec3::ONE);
    if let Some(ShapeKind::Box { half }) = w.get::<Shape>(e).map(|s| &s.kind) {
        return box_mesh(*half * scale);
    }
    if let Some(b) = w.get::<crate::WhiteBox>(e) {
        let m = b.mesh();
        let points: Vec<Vec3> = m.vertices.iter().map(|v| Vec3::from(v.pos) * scale).collect();
        let tris: Vec<[u32; 3]> = m.indices.as_chunks::<3>().0.to_vec();
        return from_indexed(&points, &tris);
    }
    if w.get::<crate::Primitive>(e).is_some_and(|p| p.shape == crate::BasicShape::Cube) {
        return box_mesh(scale * 0.5);
    }
    Vec::new()
}

fn frame_of(w: &World, e: Entity) -> Mat4 {
    let (_, r, t) = crate::view::world_matrix(w, e).to_scale_rotation_translation();
    Mat4::from_rotation_translation(r, t)
}

fn spawn_chunk(w: &mut World, root: Entity, thing: &BrokenThing, parts: Vec<usize>, at: Mat4, fixed: bool, velocity: Vec3) -> Entity {
    let (origin, volume) = thing.collection.centre_of(&parts);
    let (_, r, t) = at.to_scale_rotation_translation();
    let name = w.get::<Name>(root).map(|n| format!("{} piece", n.0)).unwrap_or_else(|| "Broken piece".into());
    let e = w.spawn_named(&name, Transform { translation: t, rotation: r, scale: Vec3::ONE });
    w.insert(e, crate::FromModel);
    w.insert(e, if fixed { Body::Fixed } else { Body::Dynamic });
    w.insert(e, Shape::new(ShapeKind::Hulls { hulls: thing.collection.hulls(&parts, origin) }).on(hearth_physics::layers::PROP));
    if !fixed {
        w.insert(e, StartVelocity { linear: velocity, angular: Vec3::new(velocity.y, -velocity.x, 0.0) * 0.6 });
        if volume < thing.look.debris_volume {
            w.insert(e, Debris { last: t, ..Debris::default() });
        }
    }
    w.insert(e, Chunk { root, parts, origin });
    e
}

/// Breaks a whole thing: its pieces (from its file, or made round `hit`), one chunk holding them all for now.
fn break_whole(w: &mut World, e: Entity, d: &Destructible, local_hit: Vec3, folder: &std::path::Path) -> Result<BrokenThing, String> {
    let mesh = own_mesh(w, e);
    let collection = if !d.file.is_empty() {
        Collection::load(&folder.join(&d.file))?
    } else {
        if mesh.is_empty() {
            return Err("it has no box shape, cube or grey box to break (give it one, or bake its pieces in the Destruction tab)".into());
        }
        let bottom = mesh.iter().flat_map(|t| t.iter()).map(|p| p.z).fold(f32::MAX, f32::min);
        let anchor = if d.anchor_bottom < 0.0 { f32::MIN } else { bottom + d.anchor_bottom };
        hearth_fracture::runtime(&mesh, local_hit, d.pieces as usize, d.seed, d.strength, anchor)
    };
    if collection.parts.is_empty() {
        return Err("it broke into nothing (its mesh isn't closed)".into());
    }
    Ok(BrokenThing { collection, frame: frame_of(w, e), look: d.clone() })
}

/// The `destruction` system (Game::new adds it after scripts): blasts break things and split their pieces, and
/// debris is tidied away.
pub fn system(w: &mut World) {
    let dt = w.resource::<Time>().map(|t| t.delta).unwrap_or(0.0);
    let settings = w.resource::<DestructionSettings>().copied().unwrap_or_default();
    let blasts = w.resource_mut::<Damage>().map(|d| std::mem::take(&mut d.0)).unwrap_or_default();
    let mut broken = w.remove_resource::<Broken>().unwrap_or_default();
    let folder: PathBuf = w.resource::<crate::scripting::Scripts>().map(|s| s.folder.clone()).unwrap_or_default();
    for blast in blasts {
        // Whole things in reach break first (one chunk with every piece; the blast then splits it).
        let whole: Vec<(Entity, Destructible)> = w.query::<Destructible>().filter(|(e, _)| !broken.things.contains_key(e)).map(|(e, d)| (e, d.clone())).collect();
        for (e, d) in whole {
            let frame = frame_of(w, e);
            let local = frame.inverse().transform_point3(blast.at);
            let mesh = own_mesh(w, e);
            let (lo, hi) = if mesh.is_empty() { (Vec3::splat(-0.5), Vec3::splat(0.5)) } else { hearth_fracture::geom::bounds(&mesh) };
            if (local.clamp(lo, hi) - local).length() > blast.radius {
                continue;
            }
            match break_whole(w, e, &d, local, &folder) {
                Ok(thing) => {
                    w.remove::<Body>(e);
                    w.insert(e, crate::Hidden);
                    let all: Vec<usize> = (0..thing.collection.parts.len()).collect();
                    let (c, _) = thing.collection.centre_of(&all);
                    let anchored = thing.collection.anchored(&all);
                    spawn_chunk(w, e, &thing, all, thing.frame * Mat4::from_translation(c), anchored, Vec3::ZERO);
                    broken.things.insert(e, thing);
                }
                Err(why) => {
                    let name = w.get::<Name>(e).map(|n| n.0.clone()).unwrap_or_else(|| "something".into());
                    broken.notes.push(format!("{name} can't break: {why}"));
                    // Not tried again on every hit.
                    w.remove::<Destructible>(e);
                }
            }
        }
        // Each chunk in reach: its bonds take the blast; when its pieces part, it becomes one chunk per group.
        let chunks: Vec<(Entity, Chunk)> = w.query::<Chunk>().map(|(e, c)| (e, c.clone())).collect();
        for (ce, chunk) in chunks {
            let Some(thing) = broken.things.get_mut(&chunk.root) else { continue };
            let at = w.get::<Transform>(ce).map(|t| t.matrix()).unwrap_or(Mat4::IDENTITY);
            let local = at.inverse().transform_point3(blast.at) + chunk.origin;
            if thing.collection.damage_among(&chunk.parts, local, blast.radius, blast.amount) == 0 {
                continue;
            }
            let groups: Vec<Vec<usize>> = thing.collection.clusters().into_iter().filter(|g| chunk.parts.contains(&g[0])).collect();
            if groups.len() < 2 {
                continue;
            }
            let was_fixed = w.get::<Body>(ce) == Some(&Body::Fixed);
            w.despawn(ce);
            let thing = &broken.things[&chunk.root];
            for g in groups {
                let (c, _) = thing.collection.centre_of(&g);
                let place = at * Mat4::from_translation(c - chunk.origin);
                let centre = place.transform_point3(Vec3::ZERO);
                let away = (centre - blast.at).normalize_or_zero();
                let near = (1.0 - (centre - blast.at).length() / blast.radius.max(1e-3)).clamp(0.0, 1.0);
                let fixed = was_fixed && thing.collection.anchored(&g);
                spawn_chunk(w, chunk.root, thing, g, place, fixed, (away + Vec3::Z * 0.3) * settings.throw * near);
            }
        }
    }
    // Debris: rests, then shrinks away; too many and the oldest go first.
    let mut loose: Vec<(Entity, f32)> = w.query::<Debris>().map(|(e, d)| (e, d.age)).collect();
    if loose.len() > settings.most_debris {
        loose.sort_by(|a, b| b.1.total_cmp(&a.1));
        for (e, _) in loose.iter().take(loose.len() - settings.most_debris) {
            if let Some(d) = w.get_mut::<Debris>(*e) {
                d.shrinking = d.shrinking.max(1e-3);
            }
        }
    }
    let mut gone = Vec::new();
    let rest_for: HashMap<Entity, f32> = w.query::<Chunk>().filter_map(|(e, c)| broken.things.get(&c.root).map(|t| (e, t.look.debris_seconds))).collect();
    for (e, _) in loose {
        let Some(pos) = w.get::<Transform>(e).map(|t| t.translation) else { continue };
        let wait = rest_for.get(&e).copied().unwrap_or(8.0);
        let Some(d) = w.get_mut::<Debris>(e) else { continue };
        d.age += dt;
        if (pos - d.last).length() < 0.002 {
            d.resting += dt;
        } else {
            d.resting = 0.0;
        }
        d.last = pos;
        if d.resting > wait && d.shrinking == 0.0 {
            d.shrinking = 1e-3;
        }
        if d.shrinking > 0.0 {
            d.shrinking += dt;
            let k = (1.0 - d.shrinking / 0.5).max(0.0);
            if k <= 0.0 {
                gone.push(e);
            } else if let Some(t) = w.get_mut::<Transform>(e) {
                t.scale = Vec3::splat(k);
            }
        }
    }
    for e in gone {
        w.despawn(e);
    }
    if broken.notes.len() > 100 {
        let extra = broken.notes.len() - 100;
        broken.notes.drain(..extra);
    }
    w.insert_resource(broken);
}

/// Draws the chunks: each gets its mesh once (made from its pieces' faces); a chunk that's gone gives its mesh back.
pub fn build(w: &mut World, renderer: &mut Renderer) -> Vec<String> {
    let mut notes = Vec::new();
    let Some(mut broken) = w.remove_resource::<Broken>() else { return notes };
    let gone: Vec<Entity> = broken.meshes.keys().copied().filter(|e| !w.is_alive(*e) || !w.has::<Chunk>(*e)).collect();
    for e in gone {
        if let Some(id) = broken.meshes.remove(&e) {
            renderer.remove_mesh(id);
        }
    }
    let new: Vec<(Entity, Chunk)> = w.query::<Chunk>().filter(|(e, _)| !broken.meshes.contains_key(e)).map(|(e, c)| (e, c.clone())).collect();
    for (e, c) in new {
        let Some(thing) = broken.things.get(&c.root) else { continue };
        let (pos, nor, tri) = thing.collection.surface(&c.parts, c.origin);
        let mut m = MeshData::default();
        for (p, n) in pos.iter().zip(&nor) {
            let a = n.abs();
            let uv = if a.z >= a.x && a.z >= a.y { [p.x, p.y] } else if a.x >= a.y { [p.y, p.z] } else { [p.x, p.z] };
            m.vertices.push(Vertex { pos: (*p).into(), normal: (*n).into(), uv });
        }
        m.indices = tri.iter().flatten().copied().collect();
        match renderer.add_mesh(&m) {
            Ok(id) => {
                broken.meshes.insert(e, id);
                w.insert(e, crate::Model { mesh: id, material: Material { color: thing.look.color, roughness: 0.85, ..Material::default() } });
            }
            Err(err) => notes.push(format!("a broken piece couldn't be drawn: {err}")),
        }
    }
    w.insert_resource(broken);
    notes
}

/// A blast (for scripts, weapons and the console): everything breakable within `radius` of `at` takes damage.
pub fn blast(w: &mut World, at: Vec3, radius: f32, amount: f32) {
    match w.resource_mut::<Damage>() {
        Some(d) => d.0.push(Blast { at, radius, amount }),
        None => w.insert_resource(Damage(vec![Blast { at, radius, amount }])),
    }
}
