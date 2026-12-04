//! Cloth (O3DE's NvCloth): sheets that hang, swing and blow (curtains, flags, tarps, hanging sheets in the
//! Backrooms). A grid of points joined to their neighbours, moved by gravity, wind and force regions, kept apart
//! from balls, capsules and boxes in the world, and pinned where it hangs from. Simulated each frame; the window
//! puts the new shape on the graphics card (`upload`).

use glam::{Mat4, Vec3};
use hearth_physics::{ForceKind, ForceRegion, Shape, ShapeKind};
use hearth_render::{Material, MeshData, MeshId, Renderer, Vertex};
use hearth_world::{Entity, Time, World};
use serde::{Deserialize, Serialize};

/// Where a cloth hangs from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Pin {
    /// The whole top edge (a curtain).
    TopEdge,
    /// The two top corners (a sheet on a line).
    TopCorners,
    /// The left edge (a flag on a pole).
    LeftEdge,
    /// Nothing: it falls (a tarp dropped on things).
    None,
}

/// A cloth, hanging in the entity's x-z plane (across x, down -z), from the entity's place. Saved in levels.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cloth {
    pub width: f32,
    pub height: f32,
    /// Points across and down (more is smoother and heavier).
    pub columns: u32,
    pub rows: u32,
    pub pin: Pin,
    /// Wind everywhere (metres a second, each second), on top of force regions.
    pub wind: Vec3,
    /// How much it slows (air): 0 none, 0.1 a lot.
    pub damping: f32,
    /// How firmly it keeps its shape (passes a frame).
    pub stiffness: u32,
    /// Linear colour.
    pub color: [f32; 4],
}

impl Default for Cloth {
    fn default() -> Cloth {
        Cloth { width: 2.0, height: 2.0, columns: 16, rows: 16, pin: Pin::TopEdge, wind: Vec3::ZERO, damping: 0.02, stiffness: 12, color: [0.6, 0.55, 0.45, 1.0] }
    }
}

/// The simulation (made from `Cloth` when it's first seen or changed).
#[derive(Clone, Debug)]
pub struct ClothState {
    made_from: Cloth,
    /// Where each point is, in the world, and was a step ago.
    pub points: Vec<Vec3>,
    before: Vec<Vec3>,
    /// The pinned points' places on the entity (its own space).
    pinned: Vec<(usize, Vec3)>,
    links: Vec<(usize, usize, f32)>,
    pub mesh: Option<MeshId>,
    dirty: bool,
}

fn grid(c: &Cloth) -> (usize, usize) {
    (c.columns.clamp(2, 128) as usize, c.rows.clamp(2, 128) as usize)
}

fn local_point(c: &Cloth, i: usize, j: usize) -> Vec3 {
    let (cols, rows) = grid(c);
    Vec3::new((i as f32 / (cols - 1) as f32 - 0.5) * c.width, 0.0, -(j as f32) / (rows - 1) as f32 * c.height)
}

fn make(c: &Cloth, world: Mat4) -> ClothState {
    let (cols, rows) = grid(c);
    let at = |i, j| j * cols + i;
    let points: Vec<Vec3> = (0..rows).flat_map(|j| (0..cols).map(move |i| (i, j))).map(|(i, j)| world.transform_point3(local_point(c, i, j))).collect();
    let mut links = Vec::new();
    let mut link = |a: usize, b: usize| links.push((a, b, points[a].distance(points[b])));
    for j in 0..rows {
        for i in 0..cols {
            if i + 1 < cols {
                link(at(i, j), at(i + 1, j));
            }
            if j + 1 < rows {
                link(at(i, j), at(i, j + 1));
            }
            // Across the squares, so it doesn't fold flat like a net.
            if i + 1 < cols && j + 1 < rows {
                link(at(i, j), at(i + 1, j + 1));
                link(at(i + 1, j), at(i, j + 1));
            }
        }
    }
    let pinned = (0..rows)
        .flat_map(|j| (0..cols).map(move |i| (i, j)))
        .filter(|&(i, j)| match c.pin {
            Pin::TopEdge => j == 0,
            Pin::TopCorners => j == 0 && (i == 0 || i == cols - 1),
            Pin::LeftEdge => i == 0,
            Pin::None => false,
        })
        .map(|(i, j)| (at(i, j), local_point(c, i, j)))
        .collect();
    ClothState { made_from: c.clone(), before: points.clone(), points, pinned, links, mesh: None, dirty: true }
}

/// A solid the cloth keeps out of: a ball, a capsule (a segment and radius), or a box (its world placing and half
/// sizes).
pub(crate) enum Solid {
    Ball(Vec3, f32),
    Capsule(Vec3, Vec3, f32),
    Box(Mat4, Vec3),
}

pub(crate) fn solids(w: &World) -> Vec<Solid> {
    let mut out = Vec::new();
    for (e, s) in w.query::<Shape>() {
        if s.sensor || w.has::<ClothState>(e) {
            continue;
        }
        let m = crate::view::world_matrix(w, e);
        let (scale, rot, at) = m.to_scale_rotation_translation();
        match &s.kind {
            ShapeKind::Ball { radius } => out.push(Solid::Ball(at, radius * scale.max_element())),
            ShapeKind::Capsule { half_height, radius } | ShapeKind::Cylinder { half_height, radius } => {
                let up = rot * Vec3::Z * half_height * scale.z;
                out.push(Solid::Capsule(at - up, at + up, radius * scale.x.max(scale.y)));
            }
            ShapeKind::Box { half } => out.push(Solid::Box(Mat4::from_rotation_translation(rot, at), *half * scale)),
            _ => {}
        }
    }
    out
}

pub(crate) fn push_out(p: Vec3, solid: &Solid) -> Vec3 {
    const SKIN: f32 = 0.02;
    match *solid {
        Solid::Ball(c, r) => {
            let d = p - c;
            let r = r + SKIN;
            if d.length_squared() < r * r {
                c + d.normalize_or(Vec3::Z) * r
            } else {
                p
            }
        }
        Solid::Capsule(a, b, r) => {
            let ab = b - a;
            let t = ((p - a).dot(ab) / ab.length_squared().max(1e-9)).clamp(0.0, 1.0);
            let c = a + ab * t;
            let d = p - c;
            let r = r + SKIN;
            if d.length_squared() < r * r {
                c + d.normalize_or(Vec3::Z) * r
            } else {
                p
            }
        }
        Solid::Box(m, half) => {
            let local = m.inverse().transform_point3(p);
            let h = half + Vec3::splat(SKIN);
            if local.abs().cmplt(h).all() {
                // Out through the nearest face.
                let gap = h - local.abs();
                let mut out = local;
                if gap.x <= gap.y && gap.x <= gap.z {
                    out.x = h.x * local.x.signum();
                } else if gap.y <= gap.z {
                    out.y = h.y * local.y.signum();
                } else {
                    out.z = h.z * local.z.signum();
                }
                m.transform_point3(out)
            } else {
                p
            }
        }
    }
}

/// Wind at a point from force regions (their boxes and balls).
pub(crate) fn region_push(w: &World, p: Vec3) -> Vec3 {
    let mut total = Vec3::ZERO;
    for (e, f) in w.query::<ForceRegion>() {
        let Some(s) = w.get::<Shape>(e) else { continue };
        let m = crate::view::world_matrix(w, e);
        let local = m.inverse().transform_point3(p);
        let inside = match &s.kind {
            ShapeKind::Box { half } => local.abs().cmple(*half).all(),
            ShapeKind::Ball { radius } => local.length() <= *radius,
            _ => false,
        };
        if !inside {
            continue;
        }
        let at = m.w_axis.truncate();
        total += match &f.kind {
            ForceKind::Wind { direction } => direction.normalize_or_zero() * f.strength,
            ForceKind::Local { direction } => m.transform_vector3(*direction).normalize_or_zero() * f.strength,
            ForceKind::Point => (p - at).normalize_or_zero() * f.strength,
            ForceKind::Drag => Vec3::ZERO,
        };
    }
    total
}

/// The `cloth` system (each frame): makes new cloths, then moves every point (in two half steps), keeps the links
/// their length, the pins in place and the points out of solids.
pub fn system(w: &mut World) {
    let dt = w.resource::<Time>().map(|t| t.delta).unwrap_or(0.0).min(1.0 / 20.0);
    let cloths: Vec<(Entity, Cloth)> = w.query::<Cloth>().map(|(e, c)| (e, c.clone())).collect();
    if cloths.is_empty() {
        return;
    }
    let solid = solids(w);
    let gravity = Vec3::new(0.0, 0.0, -9.81);
    for (e, c) in cloths {
        let world = crate::view::world_matrix(w, e);
        if w.get::<ClothState>(e).is_none_or(|s| s.made_from != c) {
            let old_mesh = w.get::<ClothState>(e).and_then(|s| s.mesh);
            let mut fresh = make(&c, world);
            // A different grid needs a new mesh; the same one keeps it.
            fresh.mesh = old_mesh.filter(|_| w.get::<ClothState>(e).is_some_and(|s| grid(&s.made_from) == grid(&c)));
            w.insert(e, fresh);
        }
        let Some(mut s) = w.remove::<ClothState>(e) else { continue };
        let pushes: Vec<Vec3> = s.points.iter().map(|p| region_push(w, *p)).collect();
        let h = dt / 2.0;
        for _ in 0..2 {
            if h <= 0.0 {
                break;
            }
            for (k, p) in s.points.iter_mut().enumerate() {
                let v = (*p - s.before[k]) * (1.0 - c.damping.clamp(0.0, 0.5));
                s.before[k] = *p;
                *p += v + (gravity + c.wind + pushes[k]) * h * h;
            }
            for _ in 0..c.stiffness.clamp(1, 64) {
                for &(a, b, rest) in &s.links {
                    let d = s.points[b] - s.points[a];
                    let len = d.length();
                    if len < 1e-6 {
                        continue;
                    }
                    let fix = d * (0.5 * (len - rest) / len);
                    s.points[a] += fix;
                    s.points[b] -= fix;
                }
                for &(k, local) in &s.pinned {
                    s.points[k] = world.transform_point3(local);
                }
            }
            for p in &mut s.points {
                for so in &solid {
                    *p = push_out(*p, so);
                }
            }
            for &(k, local) in &s.pinned {
                s.points[k] = world.transform_point3(local);
                s.before[k] = s.points[k];
            }
        }
        s.dirty = true;
        w.insert(e, s);
    }
}

/// The cloth's mesh: both sides (seen from either), corners in the entity's own space.
fn mesh_of(s: &ClothState, world: Mat4) -> MeshData {
    let (cols, rows) = grid(&s.made_from);
    let into = world.inverse();
    let at = |i: usize, j: usize| j * cols + i;
    let p = |k: usize| into.transform_point3(s.points[k]);
    let mut m = MeshData::default();
    for side in [1.0f32, -1.0] {
        for j in 0..rows {
            for i in 0..cols {
                let (l, r) = (p(at(i.saturating_sub(1), j)), p(at((i + 1).min(cols - 1), j)));
                let (u, d) = (p(at(i, j.saturating_sub(1))), p(at(i, (j + 1).min(rows - 1))));
                let n = (r - l).cross(u - d).normalize_or(Vec3::Y) * side;
                m.vertices.push(Vertex { pos: p(at(i, j)).to_array(), normal: n.to_array(), uv: [i as f32 / (cols - 1) as f32, j as f32 / (rows - 1) as f32] });
            }
        }
    }
    let back = (cols * rows) as u32;
    for j in 0..rows - 1 {
        for i in 0..cols - 1 {
            let (a, b, c, d) = (at(i, j) as u32, at(i + 1, j) as u32, at(i, j + 1) as u32, at(i + 1, j + 1) as u32);
            m.indices.extend([a, c, b, b, c, d]);
            m.indices.extend([back + a, back + b, back + c, back + b, back + d, back + c]);
        }
    }
    m
}

/// Puts each cloth's new shape on the graphics card (the window calls this after the game's frame).
pub fn upload(w: &mut World, renderer: &mut Renderer) -> Vec<String> {
    let mut notes = Vec::new();
    let list: Vec<Entity> = w.query::<ClothState>().filter(|(_, s)| s.dirty).map(|(e, _)| e).collect();
    for e in list {
        let world = crate::view::world_matrix(w, e);
        let color = w.get::<Cloth>(e).map(|c| c.color).unwrap_or([0.6, 0.6, 0.6, 1.0]);
        let Some(mut s) = w.remove::<ClothState>(e) else { continue };
        let m = mesh_of(&s, world);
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
                    w.insert(e, crate::Model { mesh: id, material: Material { color, roughness: 0.9, ..Material::default() } });
                }
                Err(err) => notes.push(format!("cloth: {err}")),
            }
        }
        s.dirty = false;
        w.insert(e, s);
    }
    notes
}
