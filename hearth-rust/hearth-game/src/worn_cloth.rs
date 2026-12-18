//! Cloth worn on characters (UE's Chaos Cloth on skeletal meshes, our own way): capes, skirts and coats that hang
//! from a character's bones, swing as it moves and never pass through its body.
//!
//! The garment is a grid of points made round the character at rest. Its top is pinned to bones (shoulders, hips,
//! chest) and follows them; the rest falls, swings and blows (Verlet steps, links kept their length), is pushed
//! out of capsules on the character's bones (legs, arms, body), and may stray from where it would hang if it were
//! stiff on its bone only so far (further toward the hem): NvCloth's "motion constraints", which keep it from ever
//! tangling or flying off however fast the character turns. Saved in levels (`WornCloth`); the laptop gets a
//! coarser grid and fewer passes (`ClothQuality`).

use glam::{Mat4, Vec3};
use hearth_assets::ModelFile;
use hearth_render::{Material, MeshData, MeshId, Renderer, Vertex};
use hearth_world::{Entity, Time, Transform, World};
use serde::{Deserialize, Serialize};

use crate::ModelNodes;

/// What's worn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Garment {
    /// Hangs from the shoulders down the back.
    Cape,
    /// A ring round the hips, flaring out as it falls.
    Skirt,
    /// From the chest down past the hips, open at the front.
    Coat,
}

/// How fine the cloth is (Settings › Graphics): the laptop gets the coarse one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ClothQuality {
    /// Stiff: it moves with its bones and doesn't swing (no simulation at all).
    Off,
    #[default]
    Low,
    High,
}

impl ClothQuality {
    /// (points across, points down, passes a step).
    pub fn grid(self) -> (u32, u32, u32) {
        match self {
            ClothQuality::Off => (8, 4, 0),
            ClothQuality::Low => (12, 8, 6),
            ClothQuality::High => (24, 16, 12),
        }
    }
}

/// A capsule on the character's body the cloth keeps out of: from one bone (node) to the next, this thick.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoneCapsule {
    pub from: usize,
    pub to: usize,
    pub radius: f32,
}

/// A garment on a character (on the entity with its `ModelNodes`). Saved in levels.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WornCloth {
    pub garment: Garment,
    pub quality: ClothQuality,
    /// How far it falls from where it hangs (metres).
    pub length: f32,
    /// How far out from the body it sits at the top, and how much wider at the hem (metres).
    pub offset: f32,
    pub flare: f32,
    /// The bones the top hangs from (nodes of the model file), in order across: a cape's left and right shoulder
    /// and its chest; a skirt's hips; a coat's chest and hips.
    pub anchors: Vec<usize>,
    /// A left and a right bone (legs, shoulders): which way the character faces (none: toward -y).
    pub left_right: Option<(usize, usize)>,
    pub colliders: Vec<BoneCapsule>,
    /// How far (metres) the hem may stray from where it would hang if stiff on its bone (the top strays not at all).
    pub max_swing: f32,
    pub damping: f32,
    pub wind: Vec3,
    pub color: [f32; 4],
}

impl Default for WornCloth {
    fn default() -> WornCloth {
        WornCloth { garment: Garment::Cape, quality: ClothQuality::Low, length: 1.0, offset: 0.12, flare: 0.1, anchors: Vec::new(), left_right: None, colliders: Vec::new(), max_swing: 0.6, damping: 0.03, wind: Vec3::ZERO, color: [0.55, 0.08, 0.1, 1.0] }
    }
}

/// The node of a humanoid bone (VRM's names: "hips", "leftUpperLeg", ...).
pub fn humanoid_node(file: &ModelFile, name: &str) -> Option<usize> {
    file.humanoid.iter().find(|(n, _)| n == name).map(|(_, i)| *i)
}

impl WornCloth {
    /// A garment for a humanoid (VRM, the character maker's, or any model with `humanoid` bones), sized from its
    /// skeleton: its anchors, and capsules on its body, legs and arms. Says in plain words what's missing.
    pub fn for_humanoid(file: &ModelFile, garment: Garment) -> Result<WornCloth, String> {
        let need = |n: &str| humanoid_node(file, n).ok_or_else(|| format!("the model has no {n} bone (a garment needs a humanoid skeleton)"));
        let rest = rest_globals(file);
        let at = |n: usize| rest[n].w_axis.truncate();
        let hips = need("hips")?;
        let chest = humanoid_node(file, "upperChest").or_else(|| humanoid_node(file, "chest")).or_else(|| humanoid_node(file, "spine")).ok_or("the model has no chest or spine bone")?;
        let (ll, rl) = (need("leftUpperLeg")?, need("rightUpperLeg")?);
        let hip_width = at(ll).distance(at(rl)).max(0.05);
        let tall = rest.iter().map(|m| m.w_axis.y).fold(0.0f32, f32::max).max(0.5);
        let mut colliders = Vec::new();
        let mut capsule = |a: &str, b: &str, r: f32| {
            if let (Some(x), Some(y)) = (humanoid_node(file, a), humanoid_node(file, b)) {
                colliders.push(BoneCapsule { from: x, to: y, radius: r * tall });
            }
        };
        capsule("hips", "spine", 0.085);
        capsule("spine", "chest", 0.085);
        capsule("chest", "neck", 0.08);
        for side in ["left", "right"] {
            capsule(&format!("{side}UpperLeg"), &format!("{side}LowerLeg"), 0.055);
            capsule(&format!("{side}LowerLeg"), &format!("{side}Foot"), 0.042);
            capsule(&format!("{side}UpperArm"), &format!("{side}LowerArm"), 0.035);
            capsule(&format!("{side}LowerArm"), &format!("{side}Hand"), 0.03);
        }
        let mut left_right = Some((ll, rl));
        let (anchors, length, offset, flare) = match garment {
            Garment::Cape => {
                let l = humanoid_node(file, "leftUpperArm").or_else(|| humanoid_node(file, "leftShoulder")).ok_or("the model has no left shoulder")?;
                let r = humanoid_node(file, "rightUpperArm").or_else(|| humanoid_node(file, "rightShoulder")).ok_or("the model has no right shoulder")?;
                left_right = Some((l, r));
                (vec![l, r, chest], (at(l).y - 0.05 * tall).max(0.3), 0.11 * tall, 0.15 * tall)
            }
            Garment::Skirt => (vec![hips], 0.28 * tall, hip_width * 0.5 + 0.075 * tall, 0.12 * tall),
            Garment::Coat => (vec![chest, hips], (at(chest).y - at(hips).y) + 0.32 * tall, 0.105 * tall, 0.08 * tall),
        };
        Ok(WornCloth { garment, length, offset, flare, anchors, left_right, colliders, max_swing: length * 0.75, ..WornCloth::default() })
    }
}

/// The simulation of a worn garment, in the world (made from `WornCloth` when it's first seen or changed).
#[derive(Clone, Debug)]
pub struct WornState {
    made_from: WornCloth,
    pub cols: usize,
    pub rows: usize,
    /// Round the body (the last column links back to the first).
    pub wrap: bool,
    pub points: Vec<Vec3>,
    before: Vec<Vec3>,
    /// Each point's bone (a node) and where it sits on it.
    homes: Vec<(usize, Vec3)>,
    /// How far each point may stray from its home (0: pinned).
    reach: Vec<f32>,
    links: Vec<(usize, usize, f32)>,
    /// The entity it's drawn on, and its mesh.
    pub holder: Option<Entity>,
    pub mesh: Option<MeshId>,
    dirty: bool,
}

impl WornState {
    /// The garment round a character whose bones (nodes) are at `bone(node)` in the world, at rest.
    pub fn new(c: &WornCloth, bone: &dyn Fn(usize) -> Option<Mat4>) -> Result<WornState, String> {
        let (cols, rows, _) = c.quality.grid();
        let (cols, rows) = (cols as usize, rows as usize);
        let get = |n: usize| bone(n).ok_or_else(|| format!("the garment hangs from bone {n}, which the character doesn't have"));
        let first = *c.anchors.first().ok_or("a garment needs at least one bone to hang from")?;
        let base = get(first)?;
        // The character's up and front: the world's up; its front square to its left-to-right (a model's front
        // is -y when nothing says).
        let up = Vec3::Z;
        let front = match c.left_right {
            Some((l, r)) => up.cross((get(r)?.w_axis - get(l)?.w_axis).truncate().reject_from(up).try_normalize().unwrap_or(-Vec3::X)),
            None => -Vec3::Y,
        };
        let side = front.cross(up).normalize();
        let mut points = Vec::with_capacity(cols * rows);
        let mut homes = Vec::with_capacity(cols * rows);
        let wrap = c.garment == Garment::Skirt;
        for j in 0..rows {
            let down = j as f32 / (rows - 1) as f32;
            for i in 0..cols {
                let across = i as f32 / (cols - 1) as f32;
                let (p, home) = match c.garment {
                    Garment::Cape => {
                        let (l, r) = (get(c.anchors[0])?.w_axis.truncate(), get(*c.anchors.get(1).unwrap_or(&first))?.w_axis.truncate());
                        let mid = (l + r) * 0.5;
                        let half = (r - l).length() * 0.5 + c.flare * down;
                        let top = mid - front * c.offset;
                        let p = top + side * ((across - 0.5) * 2.0 * half) - up * (c.length * down) - front * (c.flare * 0.3 * down);
                        (p, *c.anchors.get(2).unwrap_or(&first))
                    }
                    Garment::Skirt | Garment::Coat => {
                        // Round the body; a coat leaves the front open (a quarter turn either side of it).
                        let open = if c.garment == Garment::Coat { 0.18 } else { 0.0 };
                        let turn = if c.garment == Garment::Coat { open + across * (1.0 - 2.0 * open) } else { across * (cols as f32 - 1.0) / cols as f32 };
                        let a = turn * std::f32::consts::TAU;
                        let out = front * a.cos() + side * a.sin();
                        let centre = base.w_axis.truncate();
                        let p = centre + out * (c.offset + c.flare * down) - up * (c.length * down);
                        let bone = if c.garment == Garment::Coat && c.anchors.len() > 1 && down > 0.35 { c.anchors[1] } else { first };
                        (p, bone)
                    }
                };
                let local = get(home)?.inverse().transform_point3(p);
                points.push(p);
                homes.push((home, local));
            }
        }
        let at = |i: usize, j: usize| j * cols + i;
        let mut links = Vec::new();
        let mut link = |a: usize, b: usize| links.push((a, b, points[a].distance(points[b])));
        for j in 0..rows {
            for i in 0..cols {
                let next = if i + 1 < cols { Some(i + 1) } else if wrap { Some(0) } else { None };
                if let Some(n) = next {
                    link(at(i, j), at(n, j));
                }
                if j + 1 < rows {
                    link(at(i, j), at(i, j + 1));
                    if let Some(n) = next {
                        link(at(i, j), at(n, j + 1));
                        link(at(n, j), at(i, j + 1));
                    }
                }
                // Bending: two along, so it doesn't crumple like paper.
                if j + 2 < rows {
                    link(at(i, j), at(i, j + 2));
                }
            }
        }
        let reach = (0..rows).flat_map(|j| std::iter::repeat_n(c.max_swing * (j as f32 / (rows - 1) as f32).powf(1.3), cols)).collect();
        Ok(WornState { made_from: c.clone(), cols, rows, wrap, before: points.clone(), points, homes, reach, links, holder: None, mesh: None, dirty: true })
    }

    /// Where each point would hang if stiff on its bone.
    pub fn homes(&self, bone: &dyn Fn(usize) -> Option<Mat4>) -> Vec<Vec3> {
        self.homes.iter().map(|(n, local)| bone(*n).map(|m| m.transform_point3(*local)).unwrap_or(Vec3::ZERO)).collect()
    }

    /// One step: falls and swings (two half steps), keeps its links, its top on its bones, its hem near where it
    /// would hang, and every point out of the body's capsules.
    pub fn step(&mut self, c: &WornCloth, bone: &dyn Fn(usize) -> Option<Mat4>, dt: f32) {
        let homes = self.homes(bone);
        let capsules: Vec<(Vec3, Vec3, f32)> = c.colliders.iter().filter_map(|k| Some((bone(k.from)?.w_axis.truncate(), bone(k.to)?.w_axis.truncate(), k.radius))).collect();
        let (_, _, passes) = c.quality.grid();
        if passes == 0 || dt <= 0.0 {
            // Off: stiff on its bones.
            self.before = homes.clone();
            self.points = homes;
            self.dirty = true;
            return;
        }
        let gravity = Vec3::new(0.0, 0.0, -9.81);
        let h = dt.min(1.0 / 20.0) / 2.0;
        for _ in 0..2 {
            for (k, p) in self.points.iter_mut().enumerate() {
                let v = (*p - self.before[k]) * (1.0 - c.damping.clamp(0.0, 0.5));
                self.before[k] = *p;
                *p += v + (gravity + c.wind) * h * h;
            }
            for _ in 0..passes {
                for &(a, b, rest) in &self.links {
                    let d = self.points[b] - self.points[a];
                    let len = d.length();
                    if len < 1e-6 {
                        continue;
                    }
                    let (wa, wb) = (if self.reach[a] > 0.0 { 1.0 } else { 0.0 }, if self.reach[b] > 0.0 { 1.0 } else { 0.0 });
                    if wa + wb == 0.0 {
                        continue;
                    }
                    let fix = d * ((len - rest) / len / (wa + wb));
                    self.points[a] += fix * wa;
                    self.points[b] -= fix * wb;
                }
                self.constrain(&homes, &capsules);
            }
        }
        self.dirty = true;
    }

    fn constrain(&mut self, homes: &[Vec3], capsules: &[(Vec3, Vec3, f32)]) {
        for (k, p) in self.points.iter_mut().enumerate() {
            let reach = self.reach[k];
            if reach <= 0.0 {
                *p = homes[k];
                self.before[k] = *p;
                continue;
            }
            let off = *p - homes[k];
            if off.length() > reach {
                *p = homes[k] + off.normalize() * reach;
            }
            // Twice round: one capsule's push can't leave it inside another (between the legs).
            for _ in 0..2 {
                for &(a, b, r) in capsules {
                    *p = out_of_capsule(*p, a, b, r);
                }
            }
        }
    }

    /// Its mesh (both sides), corners in `into`'s space.
    pub fn mesh(&self, into: Mat4) -> MeshData {
        let (cols, rows) = (self.cols, self.rows);
        let at = |i: usize, j: usize| j * cols + i;
        let p = |k: usize| into.transform_point3(self.points[k]);
        let mut m = MeshData::default();
        for side in [1.0f32, -1.0] {
            for j in 0..rows {
                for i in 0..cols {
                    let l = if i > 0 { at(i - 1, j) } else if self.wrap { at(cols - 1, j) } else { at(i, j) };
                    let r = if i + 1 < cols { at(i + 1, j) } else if self.wrap { at(0, j) } else { at(i, j) };
                    let (u, d) = (at(i, j.saturating_sub(1)), at(i, (j + 1).min(rows - 1)));
                    let n = (p(r) - p(l)).cross(p(u) - p(d)).normalize_or(Vec3::Y) * side;
                    m.vertices.push(Vertex { pos: p(at(i, j)).to_array(), normal: n.to_array(), uv: [i as f32 / (cols - 1) as f32, j as f32 / (rows - 1) as f32] });
                }
            }
        }
        let back = (cols * rows) as u32;
        let across = if self.wrap { cols } else { cols - 1 };
        for j in 0..rows - 1 {
            for i in 0..across {
                let n = (i + 1) % cols;
                let (a, b, c, d) = (at(i, j) as u32, at(n, j) as u32, at(i, j + 1) as u32, at(n, j + 1) as u32);
                m.indices.extend([a, c, b, b, c, d]);
                m.indices.extend([back + a, back + b, back + c, back + b, back + d, back + c]);
            }
        }
        m
    }
}

/// A point pushed out of a capsule (a segment `a`-`b` and its radius), with a little room.
pub fn out_of_capsule(p: Vec3, a: Vec3, b: Vec3, r: f32) -> Vec3 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared().max(1e-9)).clamp(0.0, 1.0);
    let c = a + ab * t;
    let d = p - c;
    let r = r + 0.01;
    if d.length_squared() < r * r {
        c + d.normalize_or(Vec3::Y) * r
    } else {
        p
    }
}

/// How far inside the capsules a point is (0 when it's outside them all): for tests.
pub fn depth_inside(p: Vec3, capsules: &[(Vec3, Vec3, f32)]) -> f32 {
    capsules
        .iter()
        .map(|&(a, b, r)| {
            let ab = b - a;
            let t = ((p - a).dot(ab) / ab.length_squared().max(1e-9)).clamp(0.0, 1.0);
            (r - p.distance(a + ab * t)).max(0.0)
        })
        .fold(0.0, f32::max)
}

/// Every node's place in a model file at rest (glTF's own space: y up), for sizing garments.
pub fn rest_globals(file: &ModelFile) -> Vec<Mat4> {
    let mut out = vec![Mat4::IDENTITY; file.nodes.len()];
    let mut todo: Vec<(usize, Mat4, u32)> = file.roots.iter().map(|&n| (n, Mat4::IDENTITY, 0)).collect();
    while let Some((n, parent, depth)) = todo.pop() {
        let Some(node) = file.nodes.get(n) else { continue };
        if depth > 128 {
            continue;
        }
        out[n] = parent * Mat4::from_scale_rotation_translation(node.scale, node.rotation, node.translation);
        todo.extend(node.children.iter().map(|&c| (c, out[n], depth + 1)));
    }
    out
}

/// Each of a character's nodes' place in the world now (None: it has no such node).
fn bone_places(w: &World, e: Entity) -> Option<Vec<Option<Mat4>>> {
    let nodes = w.get::<ModelNodes>(e)?;
    Some(nodes.nodes.iter().map(|n| n.map(|n| crate::view::world_matrix(w, n))).collect())
}

/// The `worn cloth` system (each frame): makes new garments, then moves every one with its character.
pub fn system(w: &mut World) {
    let list: Vec<(Entity, WornCloth)> = w.query::<WornCloth>().map(|(e, c)| (e, c.clone())).collect();
    if list.is_empty() {
        return;
    }
    w.update_transforms();
    let dt = w.resource::<Time>().map(|t| t.delta).unwrap_or(0.0);
    for (e, c) in list {
        let Some(mats) = bone_places(w, e) else { continue };
        let bone = |n: usize| mats.get(n).copied().flatten();
        if w.get::<WornState>(e).is_none_or(|s| s.made_from != c) {
            let old = w.remove::<WornState>(e);
            match WornState::new(&c, &bone) {
                Ok(mut s) => {
                    s.holder = old.as_ref().and_then(|o| o.holder);
                    w.insert(e, s);
                }
                Err(_) => continue,
            }
        }
        let Some(mut s) = w.remove::<WornState>(e) else { continue };
        s.step(&c, &bone, dt);
        w.insert(e, s);
    }
}

/// Puts each garment's new shape on the graphics card (after the game's frame): drawn on a holder entity at the
/// world's origin, made with the garment and taken away with its character.
pub fn upload(w: &mut World, renderer: &mut Renderer) -> Vec<String> {
    let mut notes = Vec::new();
    let list: Vec<Entity> = w.query::<WornState>().filter(|(_, s)| s.dirty).map(|(e, _)| e).collect();
    for e in list {
        let color = w.get::<WornCloth>(e).map(|c| c.color).unwrap_or([0.6, 0.6, 0.6, 1.0]);
        let Some(mut s) = w.remove::<WornState>(e) else { continue };
        let holder = match s.holder.filter(|h| w.is_alive(*h)) {
            Some(h) => h,
            None => {
                let h = w.spawn_named("Worn cloth", Transform::default());
                w.insert(h, crate::FromModel);
                s.holder = Some(h);
                s.mesh = None;
                h
            }
        };
        let m = s.mesh(Mat4::IDENTITY);
        let ok = s.mesh.is_some_and(|id| renderer.update_mesh(id, &m.vertices).is_ok());
        if !ok {
            match renderer.add_mesh(&m) {
                Ok(id) => {
                    if let Some(old) = s.mesh.replace(id) {
                        renderer.remove_mesh(old);
                    }
                    w.insert(holder, crate::Model { mesh: id, material: Material { color, roughness: 0.85, ..Material::default() } });
                }
                Err(err) => notes.push(format!("worn cloth: {err}")),
            }
        }
        s.dirty = false;
        w.insert(e, s);
    }
    // Garments whose character is gone go too.
    let holders: Vec<Entity> = w.query::<crate::FromModel>().map(|(e, _)| e).filter(|e| w.get::<hearth_world::Name>(*e).is_some_and(|n| n.0 == "Worn cloth")).collect();
    let worn: Vec<Entity> = w.query::<WornState>().filter_map(|(_, s)| s.holder).collect();
    for h in holders {
        if !worn.contains(&h) {
            w.despawn(h);
        }
    }
    notes
}
