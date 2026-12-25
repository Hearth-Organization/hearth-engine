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
    /// The furthest it swings from how it hangs (radians): little at the roots, more at the tips.
    most: f32,
}

/// Soft body (the chest, the rear), as VTuber rigs and games do it: a weight on a spring. It lags when she starts to
/// move, swings past when she stops, and settles in a few smaller swings; it bounces up and down more than it sways, and
/// stretches a little as it goes, keeping its volume. Each one has its own rhythm, so two never move as one.
struct Soft {
    node: usize,
    parent: Option<usize>,
    /// The way to its tip in its own space, and how far.
    axis: Vec3,
    length: f32,
    rest: Quat,
    /// The weight: where it is and how fast it goes (none yet: at rest where she stands).
    at: Option<(Vec3, Vec3)>,
    /// Where it hung last step.
    hung: Vec3,
    /// Swings a second, and how quickly they die away (1: no swing at all).
    beat: f32,
    damping: f32,
    /// The furthest it goes, as a share of its length.
    most: f32,
}

impl Soft {
    /// `soft` 0 firm to 1 soft.
    fn new(node: usize, parent: Option<usize>, axis: Vec3, length: f32, rest: Quat, soft: f32, own: f32) -> Soft {
        // (a bigger one swings slower, as anything on a spring does)
        let size = (0.07 / length.max(0.01)).sqrt().clamp(0.8, 1.25);
        Soft { node, parent, axis, length, rest, at: None, hung: Vec3::ZERO, beat: (4.4 - 2.3 * soft) * size * own, damping: 0.40 - 0.22 * soft, most: 0.22 + 0.30 * soft }
    }

    /// Moves the weight on by `dt`, hung from `hang` now. Gives how far it is from there.
    fn step(&mut self, hang: Vec3, dt: f32) -> Vec3 {
        let (mut p, mut v) = self.at.unwrap_or((hang, Vec3::ZERO));
        // (put somewhere else at once, not moved there: it goes along)
        if self.at.is_none() || hang.distance(self.hung) > 0.5 {
            (p, v, self.hung) = (hang, Vec3::ZERO, hang);
        }
        if dt > 0.0 {
            // in small steps of time, so it swings the same at any frame rate
            let n = (dt * 240.0).ceil().max(1.0);
            let h = dt / n;
            let carried = (hang - self.hung) / dt;
            let w = std::f32::consts::TAU * self.beat;
            for k in 1..=n as u32 {
                let to = self.hung.lerp(hang, k as f32 / n);
                v += ((to - p) * w * w + (carried - v) * 2.0 * self.damping * w) * h;
                p += v * h;
                // near its limit it meets more and more resistance, and never passes it
                let off = p - to;
                let far = off.length() / (self.most * self.length);
                if far > 0.6 {
                    let held = 0.6 + 0.4 * ((far - 0.6) / 0.4).tanh();
                    p = to + off * (held / far);
                    let out = off.normalize_or_zero();
                    let past = (v - carried).dot(out).max(0.0);
                    v -= out * past * ((far - 0.6) * 0.5).min(0.5);
                }
            }
        }
        self.hung = hang;
        self.at = Some((p, v));
        p - hang
    }
}

/// The swinging hair and cloth of a VRM 1.0 model, stepped over time.
pub struct Springs {
    joints: Vec<Joint>,
    soft: Vec<Soft>,
    /// A breeze (model space, metres a second each second): `set_wind`.
    wind: Vec3,
    /// How long the last step was, in sixtieths of a second (none yet: 0).
    last: f32,
}

impl Springs {
    /// From the model's spring chains, starting at rest in the pose `locals` gives.
    pub fn new(file: &ModelFile, locals: &[Quat]) -> Springs {
        let parent = parents(file);
        let world = world_matrices(file, locals);
        let mut joints = Vec::new();
        let mut soft = Vec::new();
        for chain in &file.springs {
            // the chest and the rear: one weight each at the chain's tip, not a string of swinging joints
            if let (Some(first), Some(last)) = (chain.joints.first(), chain.joints.last()) {
                let body = file.nodes.get(first.node).is_some_and(|n| { let n = n.name.to_ascii_lowercase(); n.contains("bust") || n.contains("butt") });
                if body && first.node != last.node && last.node < world.len() {
                    let way = world[last.node].w_axis.truncate() - world[first.node].w_axis.truncate();
                    let axis = world[first.node].to_scale_rotation_translation().1.inverse() * way.normalize_or_zero();
                    if way.length() > 1.0e-4 {
                        // (`hearth_charmaker::jiggle` gives how soft it is as its stiffness: 3 firm, 0.4 soft)
                        let softness = ((3.0 - first.stiffness) / 2.6).clamp(0.0, 1.0);
                        let own = if soft.len() % 2 == 0 { 1.0 } else { 0.94 };
                        soft.push(Soft::new(first.node, parent[first.node], axis, way.length(), locals[first.node], softness, own));
                    }
                    continue;
                }
            }
            for (at, pair) in chain.joints.windows(2).enumerate() {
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
                    most: {
                        let down = at as f32 / (chain.joints.len() as f32 - 2.0).max(1.0);
                        if file.nodes[j.node].name.to_ascii_lowercase().contains("hair") { 0.45 + 0.50 * down } else { 1.35 }
                    },
                });
            }
        }
        Springs { joints, soft, wind: Vec3::ZERO, last: 0.0 }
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
        self.joints.len() + self.soft.len()
    }

    pub fn is_empty(&self) -> bool {
        self.joints.is_empty() && self.soft.is_empty()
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
        for s in &self.soft {
            locals[s.node] = s.rest;
        }
        let mut world = world_matrices_moved(file, locals, moved);
        let dt = dt.clamp(0.0, 0.05);
        for s in &mut self.soft {
            let pw = s.parent.map(|p| world[p]).unwrap_or(Mat4::IDENTITY);
            let parent_turn = pw.to_scale_rotation_translation().1;
            let node = &file.nodes[s.node];
            let head = pw.transform_point3(node.translation);
            let way = (parent_turn * s.rest * s.axis).normalize_or(Vec3::Z);
            let off = s.step(head + way * s.length, dt);
            // her own up, and across: it bounces freely, sways less, and goes in and out least
            let up = (parent_turn * Vec3::Y).reject_from_normalized(way).normalize_or(Vec3::Y);
            let across = way.cross(up);
            let (rise, sway, reach) = (off.dot(up), off.dot(across) * 0.65, off.dot(way) * 0.45);
            let to = way * (s.length + reach) + up * rise + across * sway;
            // half of it is a turn of the bone, half the whole of it moving: a turn alone looks hinged
            let swing = Quat::from_rotation_arc(way, to.normalize_or(way));
            let turned = Quat::IDENTITY.slerp(swing, 0.62) * parent_turn * s.rest;
            let slide = (up * rise + across * sway) * 0.38;
            // longer along the way it's going, thinner across: the same amount of her
            let long = 1.0 + (rise.abs() / s.length * 0.16 + reach / s.length * 0.5).clamp(-0.10, 0.12);
            let thin = 1.0 / long.sqrt();
            let shape = Mat4::from_quat(Quat::from_rotation_arc(Vec3::Y, way)) * Mat4::from_scale(Vec3::new(thin, long, thin)) * Mat4::from_quat(Quat::from_rotation_arc(Vec3::Y, way).inverse());
            let local = parent_turn.inverse() * turned;
            locals[s.node] = local;
            let placed = pw * Mat4::from_scale_rotation_translation(node.scale, local, node.translation);
            let m = Mat4::from_translation(head + slide) * shape * Mat4::from_translation(-head) * placed;
            let mut todo: Vec<(usize, Mat4)> = vec![(s.node, m)];
            while let Some((n, m)) = todo.pop() {
                world[n] = m;
                todo.extend(file.nodes[n].children.iter().map(|&c| { let nd = &file.nodes[c]; (c, m * Mat4::from_scale_rotation_translation(nd.scale, locals[c], nd.translation)) }));
            }
        }
        // where each one would point if nothing swung: how far it may go is measured from there
        let still: Vec<Vec3> = self.joints.iter().map(|j| (j.parent.map(|p| world[p].to_scale_rotation_translation().1).unwrap_or(Quat::IDENTITY) * j.rest * j.axis).normalize_or(Vec3::Y)).collect();
        // steps of a sixtieth of a second or less, so it swings the same at any frame rate
        let steps = (dt * 60.0 - 0.01).ceil().max(1.0);
        let h = dt / steps;
        let k = h * 60.0;
        for _ in 0..steps as u32 {
            let same = if self.last > 0.0 { k / self.last } else { 1.0 };
            self.last = k;
            for (j, &still) in self.joints.iter_mut().zip(&still) {
                let pw = j.parent.map(|p| world[p]).unwrap_or(Mat4::IDENTITY);
                let (_, parent_turn, _) = pw.to_scale_rotation_translation();
                let node = &file.nodes[j.node];
                let head = pw.transform_point3(node.translation);
                let rest_way = parent_turn * j.rest * j.axis;
                // keep going as it was, slowed by drag; pulled back toward rest; pulled by gravity
                let mut next = j.tip + (j.tip - j.tip_before) * same * (1.0 - j.drag).powf(k) + (rest_way * j.stiffness + j.gravity + self.wind * j.catches_wind) * h * k;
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
                // never flung over her head: past two thirds of what it may, it meets more and more resistance
                let (way, far) = ((next - head).normalize_or(rest_way), 0.66 * j.most);
                let bent = still.angle_between(way);
                if bent > far {
                    let to = far + (j.most - far) * ((bent - far) / (j.most - far)).tanh();
                    let axis = still.cross(way).normalize_or(still.any_orthonormal_vector());
                    let held = head + Quat::from_axis_angle(axis, to) * still * j.length;
                    // (and what was throwing it out goes)
                    j.tip += (held - next) * 0.5;
                    next = held;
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

#[cfg(test)]
mod soft_tests {
    use super::*;

    /// She rises 4 inches in a tenth of a second and stops: how far off its place it is, each step, for two seconds.
    fn hop(soft: f32, fps: f32) -> Vec<f32> {
        let mut s = Soft::new(0, None, Vec3::Z, 0.07, Quat::IDENTITY, soft, 1.0);
        s.step(Vec3::ZERO, 1.0 / fps);
        (1..=(2.0 * fps) as u32).map(|k| s.step(Vec3::Y * (k as f32 / fps / 0.1).min(1.0) * 0.1, 1.0 / fps).y).collect()
    }

    #[test]
    fn it_lags_swings_past_and_settles() {
        for soft in [0.0, 0.5, 1.0] {
            let y = hop(soft, 60.0);
            assert!(y[..6].iter().any(|y| *y < -0.004), "it hangs back as she rises: {:?}", &y[..6]);
            let past = y.iter().copied().fold(f32::MIN, f32::max);
            assert!(past > 0.002, "it swings past when she stops ({past}) at softness {soft}");
            assert!(y.iter().all(|y| y.abs() <= 0.07 * (0.22 + 0.30 * soft) + 1e-4), "never past its limit");
            assert!(y[100..].iter().all(|y| y.abs() < 0.002), "still in two seconds at softness {soft}: {:?}", &y[100..]);
        }
        let swings = |soft: f32| hop(soft, 60.0).windows(2).filter(|w| w[0].signum() != w[1].signum() && w[0].abs() > 1e-5).count();
        assert!(swings(1.0) >= 2, "{}", swings(1.0));
        let most = |soft: f32| hop(soft, 60.0).iter().map(|y| y.abs()).fold(0.0, f32::max);
        assert!(most(1.0) > most(0.0) * 1.4, "softer moves more");
    }

    #[test]
    fn it_moves_the_same_at_any_frame_rate() {
        let (slow, fast) = (hop(0.6, 30.0), hop(0.6, 120.0));
        for (k, y) in slow.iter().enumerate() {
            let same = fast[k * 4 + 3];
            assert!((y - same).abs() < 0.004, "at {:.2} s: {y} at 30, {same} at 120", (k + 1) as f32 / 30.0);
        }
    }

    #[test]
    fn standing_still_or_put_elsewhere_it_rests() {
        let mut s = Soft::new(0, None, Vec3::Z, 0.07, Quat::IDENTITY, 1.0, 1.0);
        assert_eq!(s.step(Vec3::ONE, 0.016), Vec3::ZERO);
        assert_eq!(s.step(Vec3::ONE * 9.0, 0.016), Vec3::ZERO);
    }
}
