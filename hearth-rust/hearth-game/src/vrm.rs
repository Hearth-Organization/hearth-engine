//! VRM characters (VRoid Studio and other VRM makers) brought to life: their pose from local bone rotations, the
//! swing of their hair and cloth (VRM 1.0 spring bones), and anime face shadows.
//!
//! Everything here works in the model's own space (glTF's, before it's stood upright and placed), so moving the body
//! inside the model (turning the hips, raising an arm) swings the hair, and placing the model in the world doesn't.

use glam::{Mat4, Quat, Vec3};
use hearth_assets::ModelFile;

/// Bones steered by others (VRM node constraints): run after the pose is set and before the springs. `rest`: the
/// nodes' rest rotations; `locals`: the pose, changed in place for the steered bones.
pub fn apply_constraints(file: &ModelFile, rest: &[Quat], locals: &mut [Quat], moved: Option<(usize, Vec3)>) {
    if file.constraints.is_empty() {
        return;
    }
    use hearth_assets::ConstraintKind;
    let parent = parents(file);
    let rest_world: Vec<Quat> = world_matrices(file, rest).iter().map(|m| m.to_scale_rotation_translation().1).collect();
    let world = world_matrices_moved(file, locals, moved);
    for c in &file.constraints {
        let (n, s) = (c.node, c.source);
        if n >= locals.len() || s >= locals.len() {
            continue;
        }
        let w = c.weight.clamp(0.0, 1.0);
        match c.kind {
            ConstraintKind::Rotation => {
                let delta = rest[s].inverse() * locals[s];
                locals[n] = rest[n] * Quat::IDENTITY.slerp(delta, w);
            }
            ConstraintKind::Roll(axis) => {
                let delta = rest[s].inverse() * locals[s];
                let to_dst = rest_world[n].inverse() * rest_world[s];
                let in_dst = to_dst * delta * to_dst.inverse();
                // only the twist round the axis: take away the swing that tips the axis
                let swing = Quat::from_rotation_arc(axis, (in_dst * axis).normalize_or(axis));
                let twist = swing.inverse() * in_dst;
                locals[n] = rest[n] * Quat::IDENTITY.slerp(twist, w);
            }
            ConstraintKind::Aim(axis) => {
                let pw = parent[n].map(|p| world[p]).unwrap_or(Mat4::IDENTITY);
                let (_, parent_turn, _) = pw.to_scale_rotation_translation();
                let here = pw.transform_point3(file.nodes[n].translation);
                let target = world[s].w_axis.truncate();
                let from = parent_turn * rest[n] * axis;
                let to = (target - here).normalize_or(from);
                let turned = Quat::from_rotation_arc(from.normalize_or(Vec3::X), to) * parent_turn * rest[n];
                let local = parent_turn.inverse() * turned;
                locals[n] = rest[n].slerp(local, w);
            }
        }
    }
}

/// Each node's parent (none for the roots).
pub fn parents(file: &ModelFile) -> Vec<Option<usize>> {
    let mut p = vec![None; file.nodes.len()];
    for (i, n) in file.nodes.iter().enumerate() {
        for &c in &n.children {
            if let Some(slot) = p.get_mut(c) {
                *slot = Some(i);
            }
        }
    }
    p
}

/// Every node's place in the model from local rotations (`locals`, one per node; translations and scales as made).
pub fn world_matrices(file: &ModelFile, locals: &[Quat]) -> Vec<Mat4> {
    world_matrices_moved(file, locals, None)
}

/// The same with one node moved to a place in the model (the hips, travelling with a motion).
pub fn world_matrices_moved(file: &ModelFile, locals: &[Quat], moved: Option<(usize, Vec3)>) -> Vec<Mat4> {
    let mut world = vec![Mat4::IDENTITY; file.nodes.len()];
    let mut todo: Vec<(usize, Mat4)> = file.roots.iter().map(|&n| (n, Mat4::IDENTITY)).collect();
    let mut guard = 0;
    while let Some((n, parent)) = todo.pop() {
        guard += 1;
        if guard > 100_000 {
            break;
        }
        let Some(node) = file.nodes.get(n) else { continue };
        let place = match moved {
            Some((at, p)) if at == n => parent.inverse().transform_point3(p),
            _ => node.translation,
        };
        let m = parent * Mat4::from_scale_rotation_translation(node.scale, locals[n], place);
        world[n] = m;
        todo.extend(node.children.iter().map(|&c| (c, m)));
    }
    world
}

/// The skinning matrices for a mesh node's skin from the nodes' places.
pub fn bones(file: &ModelFile, skin: usize, world: &[Mat4]) -> Vec<Mat4> {
    file.skins.get(skin).map(|s| s.joints.iter().zip(&s.inverse_bind).map(|(&j, ib)| world[j] * *ib).collect()).unwrap_or_default()
}

struct Joint {
    node: usize,
    parent: Option<usize>,
    /// The way to the next joint in this joint's own space, and how far it is.
    axis: Vec3,
    length: f32,
    rest: Quat,
    tip: Vec3,
    tip_before: Vec3,
    hit_radius: f32,
    stiffness: f32,
    gravity: Vec3,
    drag: f32,
    colliders: Vec<usize>,
    /// Hair (it catches the wind fully; clothes a little, the body not at all).
    catches_wind: f32,
}

/// The swinging hair and cloth of a VRM 1.0 model, stepped over time.
pub struct Springs {
    joints: Vec<Joint>,
    /// A breeze (model space, metres a second each second): `set_wind`.
    wind: Vec3,
}

impl Springs {
    /// From the model's spring chains, starting at rest in the pose `locals` gives.
    pub fn new(file: &ModelFile, locals: &[Quat]) -> Springs {
        let parent = parents(file);
        let world = world_matrices(file, locals);
        let mut joints = Vec::new();
        for chain in &file.springs {
            for pair in chain.joints.windows(2) {
                let (j, next) = (pair[0], pair[1]);
                let (Some(node), Some(child)) = (file.nodes.get(j.node), file.nodes.get(next.node)) else { continue };
                let _ = node;
                let axis = child.translation.normalize_or_zero();
                let tip = world[next.node].w_axis.truncate();
                let length = (tip - world[j.node].w_axis.truncate()).length();
                if axis == Vec3::ZERO || length <= 1.0e-6 {
                    continue;
                }
                joints.push(Joint {
                    node: j.node,
                    parent: parent[j.node],
                    axis,
                    length,
                    rest: locals[j.node],
                    tip,
                    tip_before: tip,
                    hit_radius: j.hit_radius,
                    stiffness: j.stiffness,
                    gravity: j.gravity_dir.normalize_or_zero() * j.gravity_power,
                    drag: j.drag.clamp(0.0, 1.0),
                    colliders: chain.colliders.clone(),
                    catches_wind: {
                        let n = file.nodes[j.node].name.to_ascii_lowercase();
                        if n.contains("hair") { 1.0 } else if n.contains("bust") || n.contains("butt") { 0.0 } else { 0.35 }
                    },
                });
            }
        }
        Springs { joints, wind: Vec3::ZERO }
    }

    /// A breeze on the hair (and a little on clothes), changed as often as wanted.
    pub fn set_wind(&mut self, wind: Vec3) {
        self.wind = wind;
    }

    /// Makes the hair livelier: its pull back to rest and its drag multiplied (below 1: swings more, for longer).
    pub fn loosen_hair(&mut self, stiffness: f32, drag: f32) {
        for j in self.joints.iter_mut().filter(|j| j.catches_wind >= 1.0) {
            j.stiffness *= stiffness;
            j.drag = (j.drag * drag).clamp(0.02, 1.0);
        }
    }

    /// How many swinging joints the model has.
    pub fn len(&self) -> usize {
        self.joints.len()
    }

    pub fn is_empty(&self) -> bool {
        self.joints.is_empty()
    }

    /// One step of `dt` seconds: the body's pose is in `locals` (the swinging joints' own rotations are replaced);
    /// returns the nodes' places with the swing in.
    pub fn step(&mut self, file: &ModelFile, locals: &mut [Quat], dt: f32) -> Vec<Mat4> {
        self.step_moved(file, locals, None, dt)
    }

    /// The same with one node moved (the hips travelling with a motion: `world_matrices_moved`).
    pub fn step_moved(&mut self, file: &ModelFile, locals: &mut [Quat], moved: Option<(usize, Vec3)>, dt: f32) -> Vec<Mat4> {
        for j in &self.joints {
            locals[j.node] = j.rest;
        }
        let mut world = world_matrices_moved(file, locals, moved);
        let dt = dt.clamp(0.0, 0.05);
        for j in &mut self.joints {
            let pw = j.parent.map(|p| world[p]).unwrap_or(Mat4::IDENTITY);
            let (_, parent_turn, _) = pw.to_scale_rotation_translation();
            let node = &file.nodes[j.node];
            let head = pw.transform_point3(node.translation);
            let rest_way = parent_turn * j.rest * j.axis;
            // keep going as it was, slowed by drag; pulled back toward rest; pulled by gravity
            let mut next = j.tip + (j.tip - j.tip_before) * (1.0 - j.drag) + rest_way * j.stiffness * dt + j.gravity * dt + self.wind * (j.catches_wind * dt);
            next = head + (next - head).normalize_or(rest_way) * j.length;
            // out of the colliders (balls and capsules on the body)
            for &c in &j.colliders {
                let Some(col) = file.spring_colliders.get(c) else { continue };
                let cw = world[col.node];
                let a = cw.transform_point3(col.offset);
                let centre = match col.tail {
                    Some(t) => {
                        let b = cw.transform_point3(t);
                        let ab = b - a;
                        let k = ((next - a).dot(ab) / ab.length_squared().max(1.0e-9)).clamp(0.0, 1.0);
                        a + ab * k
                    }
                    None => a,
                };
                let reach = col.radius + j.hit_radius;
                let away = next - centre;
                if away.length() < reach {
                    next = centre + away.normalize_or(rest_way) * reach;
                    next = head + (next - head).normalize_or(rest_way) * j.length;
                }
            }
            j.tip_before = j.tip;
            j.tip = next;
            // turn the joint so it points at its tip
            let to = (next - head).normalize_or(rest_way);
            let turned = Quat::from_rotation_arc(rest_way.normalize_or(Vec3::Y), to) * parent_turn * j.rest;
            let local = parent_turn.inverse() * turned;
            locals[j.node] = local;
            world[j.node] = pw * Mat4::from_scale_rotation_translation(node.scale, local, node.translation);
            // its children follow at once, so the next joint in the chain starts from here
            let mut todo: Vec<(usize, Mat4)> = node.children.iter().map(|&c| (c, world[j.node])).collect();
            while let Some((n, p)) = todo.pop() {
                let nd = &file.nodes[n];
                let m = p * Mat4::from_scale_rotation_translation(nd.scale, locals[n], nd.translation);
                world[n] = m;
                todo.extend(nd.children.iter().map(|&c| (c, m)));
            }
        }
        world
    }
}

/// Anime face shadows: a face's normals pointed out from a point behind its middle, so light and shadow fall on it in
/// the simple soft shapes an artist paints, not in blotches from every bump of the nose and cheeks. `front`: the way
/// the face looks, in the mesh's space (VRM 1.0: +Z).
pub fn face_normals(vertices: &mut [hearth_render::Vertex], front: Vec3) {
    if vertices.is_empty() {
        return;
    }
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for v in vertices.iter() {
        lo = lo.min(Vec3::from(v.pos));
        hi = hi.max(Vec3::from(v.pos));
    }
    let size = (hi - lo).max_element();
    let centre = (lo + hi) * 0.5 - front.normalize_or(Vec3::Z) * size * 0.9;
    for v in vertices.iter_mut() {
        let out = (Vec3::from(v.pos) - centre).normalize_or(front);
        let own = Vec3::from(v.normal);
        v.normal = (out * 0.85 + own * 0.15).normalize_or(out).into();
    }
}
