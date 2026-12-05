//! Hair (AtomTressFX's job, simply): strands growing from a patch on an entity (a head, a pelt, grass in a field,
//! a mop), each a chain of points that falls, swings and blows in the wind (the same steps as cloth), keeping its
//! length and springing back towards how it grew, bumping off solid things. Drawn as thin ribbons that turn to
//! face the camera's way. Saved in levels as its settings; the strands are made when it's first seen or changed.

use glam::{Mat4, Vec3};
use hearth_render::{Material, MeshData, MeshId, Renderer, Vertex};
use hearth_world::{Entity, Time, World};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hair {
    /// How many strands.
    pub strands: u32,
    /// Points along each strand (more bend more smoothly).
    pub segments: u32,
    /// Metres long.
    pub length: f32,
    /// Grown over a patch this big (metres across, centred on the entity), along its +Z.
    pub patch: [f32; 2],
    /// Metres across a strand where it grows (it thins to nothing at the tip).
    pub width: f32,
    /// How much each strand springs back towards how it grew (0 = falls loose, 1 = stiff like bristles).
    pub stiffness: f32,
    /// Metres a second, each second.
    pub wind: Vec3,
    pub damping: f32,
    /// Linear colour.
    pub color: [f32; 4],
    pub seed: u32,
    /// The bone it grows on (a skinned character's head: the entity of that name among this one's children, moved
    /// by its animation); empty: the entity itself.
    pub bone: String,
}

impl Default for Hair {
    fn default() -> Hair {
        Hair { strands: 200, segments: 8, length: 0.3, patch: [0.2, 0.2], width: 0.01, stiffness: 0.15, wind: Vec3::ZERO, damping: 0.05, color: [0.25, 0.16, 0.08, 1.0], seed: 1, bone: String::new() }
    }
}

/// The strands as they are now (made by the system; not saved).
#[derive(Clone, Debug)]
pub struct HairState {
    made_from: Hair,
    /// Each strand's points in the world, root first; and where they were a step ago.
    pub strands: Vec<Vec<Vec3>>,
    before: Vec<Vec<Vec3>>,
    /// Each strand's root and grown shape on the entity (its own space).
    rest: Vec<Vec<Vec3>>,
    pub mesh: Option<MeshId>,
    dirty: bool,
}

fn next(seed: &mut u32) -> f32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
    (*seed >> 8) as f32 / (1u32 << 24) as f32
}

fn make(h: &Hair, world: Mat4) -> HairState {
    let n = h.strands.clamp(1, 20_000) as usize;
    let segs = h.segments.clamp(2, 32) as usize;
    let mut seed = h.seed.max(1).wrapping_mul(2_654_435_761).max(1);
    let mut rest = Vec::with_capacity(n);
    for _ in 0..n {
        let root = Vec3::new((next(&mut seed) - 0.5) * h.patch[0], (next(&mut seed) - 0.5) * h.patch[1], 0.0);
        // Growing out along +Z, leaning a little each its own way.
        let lean = Vec3::new(next(&mut seed) - 0.5, next(&mut seed) - 0.5, 2.5).normalize();
        let step = h.length.max(0.001) / segs as f32;
        rest.push((0..=segs).map(|k| root + lean * step * k as f32).collect::<Vec<Vec3>>());
    }
    let strands: Vec<Vec<Vec3>> = rest.iter().map(|s| s.iter().map(|p| world.transform_point3(*p)).collect()).collect();
    HairState { made_from: h.clone(), before: strands.clone(), strands, rest, mesh: None, dirty: true }
}

/// The entity named `name` among `e`'s children and theirs (a model's bones), nearest first.
pub fn named_below(w: &World, e: Entity, name: &str) -> Option<Entity> {
    let mut queue = std::collections::VecDeque::from([e]);
    while let Some(x) = queue.pop_front() {
        for &c in w.get::<hearth_world::Children>(x).map(|c| c.0.as_slice()).unwrap_or(&[]) {
            if w.get::<hearth_world::Name>(c).is_some_and(|n| n.0 == name) {
                return Some(c);
            }
            queue.push_back(c);
        }
    }
    None
}

/// The system (Game::new adds it to `update`): moves every strand on.
pub fn system(w: &mut World) {
    let dt = w.resource::<Time>().map(|t| t.delta).unwrap_or(0.0).min(1.0 / 20.0);
    let list: Vec<(Entity, Hair)> = w.query::<Hair>().map(|(e, h)| (e, h.clone())).collect();
    if list.is_empty() {
        return;
    }
    let solid = crate::cloth::solids(w);
    let gravity = Vec3::new(0.0, 0.0, -9.81);
    for (e, h) in list {
        // Grown on its bone when it has one (a skinned head turning takes the roots with it).
        let anchor = if h.bone.is_empty() { e } else { named_below(w, e, &h.bone).unwrap_or(e) };
        let world = crate::view::world_matrix(w, anchor);
        if w.get::<HairState>(e).is_none_or(|s| s.made_from != h) {
            let old = w.get::<HairState>(e).and_then(|s| s.mesh);
            let mut fresh = make(&h, world);
            fresh.mesh = old.filter(|_| w.get::<HairState>(e).is_some_and(|s| s.made_from.strands == h.strands && s.made_from.segments == h.segments));
            w.insert(e, fresh);
        }
        let Some(mut s) = w.remove::<HairState>(e) else { continue };
        if dt > 0.0 {
            let push = |p: Vec3| crate::cloth::region_push(w, p);
            let seg = h.length.max(0.001) / h.segments.clamp(2, 32) as f32;
            for (k, strand) in s.strands.iter_mut().enumerate() {
                let rest: Vec<Vec3> = s.rest[k].iter().map(|p| world.transform_point3(*p)).collect();
                // Move on (the root stays on the entity).
                for (i, p) in strand.iter_mut().enumerate().skip(1) {
                    let v = (*p - s.before[k][i]) * (1.0 - h.damping.clamp(0.0, 0.5));
                    s.before[k][i] = *p;
                    *p += v + (gravity + h.wind + push(*p)) * dt * dt;
                }
                strand[0] = rest[0];
                s.before[k][0] = rest[0];
                for _ in 0..4 {
                    // Back towards how it grew, then each link its length again, root outwards.
                    for (i, p) in strand.iter_mut().enumerate().skip(1) {
                        *p = p.lerp(rest[i], h.stiffness.clamp(0.0, 1.0) * 0.25);
                    }
                    for i in 1..strand.len() {
                        let d = strand[i] - strand[i - 1];
                        strand[i] = strand[i - 1] + d.normalize_or(Vec3::Z) * seg;
                    }
                }
                for p in strand.iter_mut().skip(1) {
                    for so in &solid {
                        *p = crate::cloth::push_out(*p, so);
                    }
                }
            }
        }
        s.dirty = true;
        w.insert(e, s);
    }
}

/// The strands as thin ribbons (the entity's own space), each turned to face `toward` (the camera's way), thinning
/// to the tip.
pub fn mesh_of(s: &HairState, width: f32, world: Mat4, toward: Vec3) -> MeshData {
    let into = world.inverse();
    let mut m = MeshData::default();
    let look = into.transform_vector3(toward).normalize_or(Vec3::Y);
    for strand in &s.strands {
        let base = m.vertices.len() as u32;
        let n = strand.len();
        for (i, p) in strand.iter().enumerate() {
            let p = into.transform_point3(*p);
            let along = if i + 1 < n { into.transform_point3(strand[i + 1]) - p } else { p - into.transform_point3(strand[i - 1]) };
            let side = along.cross(look).normalize_or(Vec3::X) * (width * 0.5 * (1.0 - i as f32 / n as f32));
            // TressFX's shading reads the strand's direction where other surfaces have their facing (the shine
            // runs along the strand, light wraps round it and comes through it).
            let normal = along.normalize_or(Vec3::Z).to_array();
            let v = i as f32 / (n - 1) as f32;
            m.vertices.push(Vertex { pos: (p - side).to_array(), normal, uv: [0.0, v] });
            m.vertices.push(Vertex { pos: (p + side).to_array(), normal, uv: [1.0, v] });
        }
        for i in 0..n as u32 - 1 {
            let (a, b, c, d) = (base + i * 2, base + i * 2 + 1, base + i * 2 + 2, base + i * 2 + 3);
            // Both sides.
            m.indices.extend([a, c, b, b, c, d, a, b, c, b, d, c]);
        }
    }
    m
}

/// Puts each head of hair's new shape on the graphics card (the window and the editor call this each frame).
pub fn upload(w: &mut World, renderer: &mut Renderer) -> Vec<String> {
    let mut notes = Vec::new();
    let toward = crate::cameras::final_camera(w).map(|c| (c.target - c.eye).normalize_or(Vec3::Y)).unwrap_or(Vec3::Y);
    let list: Vec<Entity> = w.query::<HairState>().filter(|(_, s)| s.dirty).map(|(e, _)| e).collect();
    for e in list {
        let world = crate::view::world_matrix(w, e);
        let (width, color) = w.get::<Hair>(e).map(|h| (h.width, h.color)).unwrap_or((0.01, [0.3, 0.2, 0.1, 1.0]));
        let Some(mut s) = w.remove::<HairState>(e) else { continue };
        let m = mesh_of(&s, width, world, toward);
        let ok = match s.mesh {
            Some(id) => renderer.update_mesh(id, &m.vertices).is_ok(),
            None => false,
        };
        if !ok {
            match renderer.add_mesh(&m) {
                Ok(id) => {
                    if let Some(old) = s.mesh.replace(id) {
                        renderer.remove_mesh(old);
                    }
                    w.insert(e, crate::Model { mesh: id, material: Material { color, roughness: 0.6, kind: hearth_render::MaterialKind::Hair, ..Material::default() } });
                }
                Err(err) => notes.push(format!("hair: {err}")),
            }
        }
        s.dirty = false;
        w.insert(e, s);
    }
    notes
}
