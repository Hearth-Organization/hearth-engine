//! A small Control Rig (UE's Control Rig with Full Body IK and 5.8's Control Rig Physics, our own way): a list of
//! steps run on a character's pose after its animation each frame, in order, on its bones' places:
//!
//! - `Reach`: a bone (hand, foot, hips, head) should be at a place: gathered, then solved together by `FullBody`.
//! - `FullBody`: the whole body moves to reach every gathered place at once (`solve_full_body`): the hips shift
//!   and the spine bends to let a hand reach further, the hips drop when the feet must be lower, knees and elbows
//!   keep bending the way they did.
//! - `LookAt`: a bone turns to face a place, at most so far.
//! - `Physics`: a chain of bones (a tail, a ponytail, an antenna, a hanging charm) swings on its own, springing back
//!   toward the animated pose, inside the rig (Control Rig Physics).
//! - `Offset`: a bone moved by a game value (a hit reaction, breathing).
//!
//! Places come from game values (`RigValue::Value`, set in `ControlRig::values` by the game or a script), from other
//! bones, or are fixed. Saved in levels. The full-body solver is our own position-based method in the spirit of
//! FABRIK (Aristidou and Lasenby, "FABRIK: a fast, iterative solver for the inverse kinematics problem", 2011, and
//! its multi-end-effector form).

use std::collections::HashMap;

use glam::{Mat4, Quat, Vec3};
use hearth_world::{Entity, GlobalTransform, Parent, Time, Transform, World};
use serde::{Deserialize, Serialize};

use crate::ModelNodes;

/// Where a place comes from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum RigValue {
    /// A fixed place in the world.
    Fixed(Vec3),
    /// A value the game sets (`ControlRig::values`); the bone stays where it is until it's set.
    Value(String),
    /// Where a bone is (by its name in the rig), plus an offset in the world.
    Bone(String, Vec3),
}

/// One step of a rig.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum RigStep {
    /// Gather: `bone` should be at `at`, this much (0..1).
    Reach { bone: String, at: RigValue, weight: f32 },
    /// Solve every gathered reach together. `hips`: how freely the hips move (0 pinned, 1 free).
    FullBody { iterations: u32, hips: f32 },
    /// Turn `bone` so its `forward` (its own space) faces `at`, at most `limit` degrees.
    LookAt { bone: String, at: RigValue, forward: Vec3, limit: f32 },
    /// The chain of bones from `from` down to `to` swings on its own: `stiffness` pulls it back to the animated pose
    /// (0 loose, 1 rigid), `damping` slows it, `gravity` (m/s²) pulls it down.
    Physics { from: String, to: String, stiffness: f32, damping: f32, gravity: f32 },
    /// Moves `bone` by a game value (a place in the world, added).
    Offset { bone: String, by: RigValue },
}

/// A rig on a character (on the entity with its `ModelNodes`). Saved in levels.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ControlRig {
    /// The rig's bones: a name for each and the model file's node.
    pub bones: Vec<(String, usize)>,
    pub steps: Vec<RigStep>,
    /// Values the game sets each frame (where the hand should go...).
    pub values: HashMap<String, Vec3>,
    /// 0 turns the rig off (the animation as it is), 1 full.
    pub weight: f32,
    /// What went wrong (a bone it doesn't have): said, not crashed.
    #[serde(skip)]
    pub notes: Vec<String>,
}

/// The humanoid bones a rig uses, by their VRM names.
pub const HUMANOID: [&str; 22] = [
    "hips", "spine", "chest", "upperChest", "neck", "head", "leftShoulder", "leftUpperArm", "leftLowerArm", "leftHand", "rightShoulder", "rightUpperArm", "rightLowerArm", "rightHand", "leftUpperLeg", "leftLowerLeg", "leftFoot", "rightUpperLeg", "rightLowerLeg", "rightFoot", "leftToes", "rightToes",
];

impl ControlRig {
    /// A rig over a humanoid's bones (VRM names), with no steps yet.
    pub fn for_humanoid(file: &hearth_assets::ModelFile) -> ControlRig {
        let bones = HUMANOID.iter().filter_map(|n| file.humanoid.iter().find(|(k, _)| k == n).map(|(k, i)| (k.clone(), *i))).collect();
        ControlRig { bones, weight: 1.0, ..ControlRig::default() }
    }

    /// Adds a bone that isn't a humanoid one (a tail, a ponytail) by its node.
    pub fn with_bone(mut self, name: &str, node: usize) -> ControlRig {
        self.bones.push((name.to_string(), node));
        self
    }
}

/// A body as places: each joint's place and its parent (an earlier joint; None for the root), and its length.
#[derive(Clone, Debug)]
pub struct Body {
    pub names: Vec<String>,
    pub parent: Vec<Option<usize>>,
    pub at: Vec<Vec3>,
    lengths: Vec<f32>,
}

impl Body {
    /// From places and parents (parents before children); lengths are kept from these places.
    pub fn new(names: Vec<String>, parent: Vec<Option<usize>>, at: Vec<Vec3>) -> Body {
        let lengths = (0..at.len()).map(|j| parent[j].map(|p| at[j].distance(at[p])).unwrap_or(0.0)).collect();
        Body { names, parent, at, lengths }
    }

    pub fn index(&self, name: &str) -> Option<usize> {
        self.names.iter().position(|n| n == name)
    }

    pub fn length(&self, j: usize) -> f32 {
        self.lengths[j]
    }

    fn path(&self, mut j: usize) -> Vec<usize> {
        let mut out = vec![j];
        while let Some(p) = self.parent[j] {
            out.push(p);
            j = p;
        }
        out.reverse();
        out
    }

    fn children(&self, j: usize) -> impl Iterator<Item = usize> + '_ {
        (0..self.at.len()).filter(move |&k| self.parent[k] == Some(j))
    }
}

/// A place a joint should be at, how much.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Effector {
    pub joint: usize,
    pub target: Vec3,
    pub weight: f32,
}

/// Moves the whole body so each effector's joint reaches its target (as near as the body allows), keeping every
/// bone its length:
/// 1. the hips shift (as much as `hips` allows, 0 pinned to 1 free) to bring each limb within reach of its target,
///    the legs always kept able to reach their feet's targets;
/// 2. the upper body leans toward a hand still out of reach (at most 70 degrees);
/// 3. each limb (upper, lower, end) reaches exactly, its knee or elbow bending the way it bent (or, straight, the
///    way knees and elbows bend).
pub fn solve_full_body(body: &mut Body, effectors: &[Effector], iterations: u32, hips: f32) {
    if effectors.is_empty() || body.at.is_empty() {
        return;
    }
    let root = (0..body.at.len()).find(|&j| body.parent[j].is_none()).unwrap_or(0);
    let front = body_front(body);
    let legs: Vec<bool> = effectors.iter().map(|e| {
        let n = body.names[e.joint].to_lowercase();
        n.contains("foot") || n.contains("leg") || n.contains("toe")
    }).collect();
    let limb = |e: usize| -> Option<(usize, usize)> {
        let mid = body.parent[e]?;
        let top = body.parent[mid]?;
        (top != root || body.parent[top].is_some() || body.names[e].to_lowercase().contains("foot")).then_some((top, mid))
    };
    let limbs: Vec<Option<(usize, usize)>> = effectors.iter().map(|e| limb(e.joint)).collect();
    // 1. The hips.
    let mut delta = Vec3::ZERO;
    for _ in 0..iterations.max(1) {
        let mut push = Vec3::ZERO;
        for ((e, l), &leg) in effectors.iter().zip(&limbs).zip(&legs) {
            let w = e.weight.clamp(0.0, 1.0);
            if e.joint == root {
                push += (e.target - (body.at[root] + delta)) * w * hips.clamp(0.0, 1.0) * 0.5;
                continue;
            }
            let Some((top, mid)) = *l else { continue };
            let reach = (body.lengths[mid] + body.lengths[e.joint]) * 0.995;
            let from = body.at[top] + delta;
            let over = from.distance(e.target) - reach;
            if over > 0.0 {
                let k = if leg { 1.0 } else { hips.clamp(0.0, 1.0) };
                push += (e.target - from).normalize_or_zero() * over * w * k * 0.5;
            }
        }
        if push.length() < 1e-5 {
            break;
        }
        delta += push;
    }
    for p in &mut body.at {
        *p += delta;
    }
    // 2. Lean toward a hand still out of reach: the upper body turns about its lowest joint above the hips.
    for ((e, l), &leg) in effectors.iter().zip(&limbs).zip(&legs) {
        let Some((top, mid)) = *l else { continue };
        if leg {
            continue;
        }
        let reach = (body.lengths[mid] + body.lengths[e.joint]) * 0.995;
        if body.at[top].distance(e.target) <= reach {
            continue;
        }
        let path = body.path(top);
        let Some(&pivot) = path.get(1).filter(|&&j| j != top) else { continue };
        let from = (body.at[top] - body.at[pivot]).try_normalize();
        let to = (e.target - body.at[pivot]).try_normalize();
        let (Some(from), Some(to)) = (from, to) else { continue };
        let full = Quat::from_rotation_arc(from, to);
        let (axis, angle) = full.to_axis_angle();
        let angle = angle.min(70f32.to_radians());
        // The least lean that brings it within reach (or all that's allowed).
        let mut lo = 0.0;
        let mut hi = 1.0;
        let reached = |k: f32| {
            let q = Quat::from_axis_angle(axis, angle * k);
            (body.at[pivot] + q * (body.at[top] - body.at[pivot])).distance(e.target) <= reach
        };
        if !reached(1.0) {
            lo = 1.0;
        } else {
            for _ in 0..20 {
                let m = (lo + hi) * 0.5;
                if reached(m) {
                    hi = m;
                } else {
                    lo = m;
                }
            }
            lo = hi;
        }
        let q = Quat::from_axis_angle(axis, angle * lo);
        let centre = body.at[pivot];
        turn_below(body, pivot, centre, q);
    }
    // 3. Each limb reaches.
    for ((e, l), &leg) in effectors.iter().zip(&limbs).zip(&legs) {
        let Some((top, mid)) = *l else { continue };
        let w = e.weight.clamp(0.0, 1.0);
        let target = body.at[e.joint].lerp(e.target, w);
        let (a, b) = (body.lengths[mid], body.lengths[e.joint]);
        let t = body.at[top];
        let to = target - t;
        let d = to.length().clamp((a - b).abs() + 1e-4, a + b - 1e-4);
        let Some(dir) = to.try_normalize() else { continue };
        // The bend's side: as it was, or (straight) knees forward, elbows back and down.
        let side = (body.at[mid] - t).reject_from(dir);
        let side = if side.length() > 1e-3 { side.normalize() } else if leg { front.reject_from(dir).normalize_or(front) } else { (-front - Vec3::Z).reject_from(dir).normalize_or(-front) };
        let cos = ((a * a + d * d - b * b) / (2.0 * a * d)).clamp(-1.0, 1.0);
        let new_mid = t + dir * (a * cos) + side * (a * (1.0 - cos * cos).max(0.0).sqrt());
        let new_end = t + dir * d;
        let (old_mid, old_end) = (body.at[mid], body.at[e.joint]);
        body.at[mid] = new_mid;
        // What hangs from the end (fingers, toes) comes along.
        let by = new_end - old_end;
        shift_below(body, e.joint, by);
        // Other children of the middle joint (rare) follow it.
        for k in body.children(mid).filter(|&k| k != e.joint).collect::<Vec<_>>() {
            shift_below(body, k, new_mid - old_mid);
        }
    }
}

/// Which way the body faces: square to its left-to-right (legs or arms), or -y.
fn body_front(body: &Body) -> Vec3 {
    for (l, r) in [("leftUpperLeg", "rightUpperLeg"), ("leftUpperArm", "rightUpperArm")] {
        if let (Some(l), Some(r)) = (body.index(l), body.index(r)) {
            if let Some(right) = (body.at[r] - body.at[l]).reject_from(Vec3::Z).try_normalize() {
                return Vec3::Z.cross(right);
            }
        }
    }
    -Vec3::Y
}

fn turn_below(body: &mut Body, j: usize, centre: Vec3, q: Quat) {
    body.at[j] = centre + q * (body.at[j] - centre);
    for k in body.children(j).collect::<Vec<_>>() {
        turn_below(body, k, centre, q);
    }
}

fn shift_below(body: &mut Body, j: usize, by: Vec3) {
    if by == Vec3::ZERO {
        return;
    }
    body.at[j] += by;
    let kids: Vec<usize> = body.children(j).collect();
    for k in kids {
        shift_below(body, k, by);
    }
}

/// A chain swinging on its own (Control Rig Physics), kept between frames.
#[derive(Clone, Debug, Default)]
pub struct ChainSim {
    pub now: Vec<Vec3>,
    before: Vec<Vec3>,
}

impl ChainSim {
    /// One step: `animated` is where the chain's joints are in the animation (the first is held there); the rest
    /// fall, swing and spring back toward it, each kept its length from the one above.
    pub fn step(&mut self, animated: &[Vec3], lengths: &[f32], stiffness: f32, damping: f32, gravity: f32, dt: f32) {
        if self.now.len() != animated.len() {
            self.now = animated.to_vec();
            self.before = animated.to_vec();
        }
        let dt = dt.min(1.0 / 20.0);
        for k in 0..self.now.len() {
            if k == 0 {
                self.now[0] = animated[0];
                self.before[0] = animated[0];
                continue;
            }
            let v = (self.now[k] - self.before[k]) * (1.0 - damping.clamp(0.0, 1.0));
            self.before[k] = self.now[k];
            self.now[k] += v + Vec3::new(0.0, 0.0, -gravity) * dt * dt;
            self.now[k] = self.now[k].lerp(animated[k], stiffness.clamp(0.0, 1.0));
            let dir = (self.now[k] - self.now[k - 1]).try_normalize().unwrap_or(Vec3::NEG_Z);
            self.now[k] = self.now[k - 1] + dir * lengths[k];
        }
    }
}

/// The rig's state on a character between frames (its physics chains).
#[derive(Clone, Debug, Default)]
pub struct RigState {
    pub chains: HashMap<String, ChainSim>,
    /// Each bone's pose before the rig last frame and what the rig set: a bone nothing else moved since goes back to
    /// its pose before the rig, so the rig always starts from the animation, never from its own last answer.
    before: Vec<(Entity, Transform, Transform)>,
}

/// Each step's bones as places, solved; gives the new places and what went wrong.
pub fn run_steps(rig: &ControlRig, body: &mut Body, state: &mut RigState, dt: f32) -> Vec<String> {
    let mut notes = Vec::new();
    let mut gathered: Vec<Effector> = Vec::new();
    let place = |v: &RigValue, body: &Body| -> Option<Vec3> {
        match v {
            RigValue::Fixed(p) => Some(*p),
            RigValue::Value(name) => rig.values.get(name).copied(),
            RigValue::Bone(name, off) => body.index(name).map(|j| body.at[j] + *off),
        }
    };
    for step in &rig.steps {
        match step {
            RigStep::Reach { bone, at, weight } => match (body.index(bone), place(at, body)) {
                (Some(j), Some(p)) => gathered.push(Effector { joint: j, target: p, weight: *weight }),
                (None, _) => notes.push(format!("the rig reaches with {bone:?}, which this character doesn't have")),
                _ => {}
            },
            RigStep::FullBody { iterations, hips } => {
                solve_full_body(body, &gathered, *iterations, *hips);
                gathered.clear();
            }
            RigStep::Offset { bone, by } => match (body.index(bone), place(by, body)) {
                (Some(j), Some(p)) => shift_below(body, j, p),
                (None, _) => notes.push(format!("the rig moves {bone:?}, which this character doesn't have")),
                _ => {}
            },
            RigStep::LookAt { .. } => {}
            RigStep::Physics { from, to, stiffness, damping, gravity } => {
                let (Some(a), Some(b)) = (body.index(from), body.index(to)) else {
                    notes.push(format!("the rig's swinging chain {from:?} to {to:?} isn't in this character"));
                    continue;
                };
                let path = body.path(b);
                let Some(k0) = path.iter().position(|&j| j == a) else {
                    notes.push(format!("{to:?} doesn't hang from {from:?}"));
                    continue;
                };
                let chain = &path[k0..];
                let animated: Vec<Vec3> = chain.iter().map(|&j| body.at[j]).collect();
                let lengths: Vec<f32> = chain.iter().map(|&j| body.lengths[j]).collect();
                let sim = state.chains.entry(format!("{from}>{to}")).or_default();
                sim.step(&animated, &lengths, *stiffness, *damping, *gravity, dt);
                for (k, &j) in chain.iter().enumerate().skip(1) {
                    let by = sim.now[k] - body.at[j];
                    shift_below(body, j, by);
                }
            }
        }
    }
    if !gathered.is_empty() {
        // Reaches with no FullBody after them: solved at the end.
        solve_full_body(body, &gathered, 8, 0.5);
    }
    notes
}

/// The `control rigs` system (each frame, after the animation): reads the bones' places, runs each rig's steps and
/// turns the bones to the new places.
pub fn system(w: &mut World) {
    let list: Vec<(Entity, ControlRig)> = w.query::<ControlRig>().map(|(e, r)| (e, r.clone())).collect();
    if list.is_empty() {
        return;
    }
    let dt = w.resource::<Time>().map(|t| t.delta).unwrap_or(0.0);
    for (e, _) in &list {
        if let Some(state) = w.get::<RigState>(*e) {
            let back: Vec<(Entity, Transform)> = state.before.iter().filter(|(b, _, set)| w.get::<Transform>(*b) == Some(set)).map(|(b, base, _)| (*b, *base)).collect();
            for (b, base) in back {
                if let Some(t) = w.get_mut::<Transform>(b) {
                    *t = base;
                }
            }
        }
    }
    w.update_transforms();
    for (e, rig) in list {
        if rig.weight <= 0.0 {
            continue;
        }
        let Some(entities) = w.get::<ModelNodes>(e).map(|n| rig.bones.iter().map(|(_, node)| n.nodes.get(*node).copied().flatten()).collect::<Vec<_>>()) else { continue };
        let mut names = Vec::new();
        let mut ents = Vec::new();
        for ((name, _), ent) in rig.bones.iter().zip(&entities) {
            if let Some(ent) = ent {
                names.push(name.clone());
                ents.push(*ent);
            }
        }
        // Parents within the rig (the nearest rig bone up the tree), parents first.
        let mut parent: Vec<Option<usize>> = ents
            .iter()
            .map(|&x| {
                let mut up = w.get::<Parent>(x).map(|p| p.0);
                let mut depth = 0;
                while let Some(u) = up {
                    if let Some(i) = ents.iter().position(|&y| y == u) {
                        return Some(i);
                    }
                    up = w.get::<Parent>(u).map(|p| p.0);
                    depth += 1;
                    if depth > 64 {
                        break;
                    }
                }
                None
            })
            .collect();
        let order = parents_first(&parent);
        let names: Vec<String> = order.iter().map(|&i| names[i].clone()).collect();
        let ents: Vec<Entity> = order.iter().map(|&i| ents[i]).collect();
        let remap: HashMap<usize, usize> = order.iter().enumerate().map(|(new, &old)| (old, new)).collect();
        parent = order.iter().map(|&i| parent[i].map(|p| remap[&p])).collect();
        let world: Vec<Mat4> = ents.iter().map(|&x| crate::view::world_matrix(w, x)).collect();
        let at: Vec<Vec3> = world.iter().map(|m| m.w_axis.truncate()).collect();
        let mut body = Body::new(names, parent, at.clone());
        let mut state = w.remove::<RigState>(e).unwrap_or_default();
        let notes = run_steps(&rig, &mut body, &mut state, dt);
        w.insert(e, state);
        if let Some(r) = w.get_mut::<ControlRig>(e) {
            r.notes = notes;
        }
        let k = rig.weight.clamp(0.0, 1.0);
        let wanted: Vec<Vec3> = at.iter().zip(&body.at).map(|(a, b)| a.lerp(*b, k)).collect();
        let base: Vec<Transform> = ents.iter().map(|&x| w.get::<Transform>(x).copied().unwrap_or_default()).collect();
        pose_to(w, &ents, &body, &world, &wanted);
        // Then the heads and eyes turn to look (on the posed bones).
        for step in &rig.steps {
            let RigStep::LookAt { bone, at, forward, limit } = step else { continue };
            let Some(j) = body.index(bone) else {
                if let Some(r) = w.get_mut::<ControlRig>(e) {
                    r.notes.push(format!("the rig turns {bone:?} to look, which this character doesn't have"));
                }
                continue;
            };
            let target = match at {
                RigValue::Fixed(p) => Some(*p),
                RigValue::Value(name) => rig.values.get(name).copied(),
                RigValue::Bone(name, off) => body.index(name).map(|b| body.at[b] + *off),
            };
            if let Some(target) = target {
                look_at(w, ents[j], target, *forward, *limit * k);
            }
        }
        let before = ents.iter().zip(base).map(|(&x, b)| (x, b, w.get::<Transform>(x).copied().unwrap_or_default())).collect();
        if let Some(st) = w.get_mut::<RigState>(e) {
            st.before = before;
        }
    }
}

/// Turns a bone so its `forward` (its own space) faces `target`, at most `limit` degrees from how it was.
pub fn look_at(w: &mut World, bone: Entity, target: Vec3, forward: Vec3, limit: f32) {
    let m = crate::view::world_matrix(w, bone);
    let parent = w.get::<Parent>(bone).and_then(|p| w.get::<GlobalTransform>(p.0)).map(|g| g.0).unwrap_or(Mat4::IDENTITY);
    let (_, rot, at) = m.to_scale_rotation_translation();
    let (Some(now), Some(want)) = ((rot * forward).try_normalize(), (target - at).try_normalize()) else { return };
    let full = Quat::from_rotation_arc(now, want);
    let (axis, angle) = full.to_axis_angle();
    let turn = Quat::from_axis_angle(axis, angle.min(limit.max(0.0).to_radians()));
    let (_, parent_rot, _) = parent.to_scale_rotation_translation();
    if let Some(t) = w.get_mut::<Transform>(bone) {
        t.rotation = (parent_rot.inverse() * turn * rot).normalize();
    }
    w.update_transforms();
}

/// The turn taking the frame of two directions (`a1`, `a2`) onto the frame of two others (`b1`, `b2`), the first of
/// each pair exactly.
fn frame_turn(a1: Vec3, a2: Vec3, b1: Vec3, b2: Vec3) -> Option<Quat> {
    let frame = |u: Vec3, v: Vec3| -> Option<glam::Mat3> {
        let s = v.reject_from(u).try_normalize()?;
        Some(glam::Mat3::from_cols(u, s, u.cross(s)))
    };
    let (fa, fb) = (frame(a1, a2)?, frame(b1, b2)?);
    Some(Quat::from_mat3(&(fb * fa.transpose())).normalize())
}

fn parents_first(parent: &[Option<usize>]) -> Vec<usize> {
    let mut out = Vec::with_capacity(parent.len());
    let mut done = vec![false; parent.len()];
    while out.len() < parent.len() {
        let before = out.len();
        for i in 0..parent.len() {
            if !done[i] && parent[i].is_none_or(|p| done[p]) {
                done[i] = true;
                out.push(i);
            }
        }
        if out.len() == before {
            // A loop (shouldn't happen): the rest as they are.
            out.extend((0..parent.len()).filter(|&i| !done[i]));
            break;
        }
    }
    out
}

/// Turns (and for the root, moves) the bones so their joints land on `wanted`: each bone, parents first, turned
/// the shortest way to point at where its first child should be.
fn pose_to(w: &mut World, ents: &[Entity], body: &Body, world: &[Mat4], wanted: &[Vec3]) {
    let mut now: Vec<Mat4> = world.to_vec();
    for j in 0..ents.len() {
        let parent_world = match body.parent[j] {
            Some(p) => now[p],
            None => w.get::<Parent>(ents[j]).and_then(|p| w.get::<GlobalTransform>(p.0)).map(|g| g.0).unwrap_or(Mat4::IDENTITY),
        };
        let Some(t) = w.get::<Transform>(ents[j]).copied() else { continue };
        let mut local = t;
        if body.parent[j].is_none() {
            local.translation = parent_world.inverse().transform_point3(wanted[j]);
        }
        let mut mine = parent_world * local.matrix();
        let kids: Vec<usize> = body.children(j).take(2).collect();
        if let Some(&c) = kids.first() {
            // Where the children would be with this bone as it is, and where they should be: the turn that takes
            // the one onto the other (with two children, both directions, so a chest keeps its shoulders' twist).
            let base = mine.w_axis.truncate();
            let now_dir = |k: usize| ((mine * (world[j].inverse() * world[k])).w_axis.truncate() - base).try_normalize();
            let want_dir = |k: usize| (wanted[k] - base).try_normalize();
            let turn = match (now_dir(c), want_dir(c), kids.get(1).and_then(|&k| Some((now_dir(k)?, want_dir(k)?)))) {
                (Some(f1), Some(t1), Some((f2, t2))) => frame_turn(f1, f2, t1, t2).unwrap_or_else(|| Quat::from_rotation_arc(f1, t1)),
                (Some(f1), Some(t1), None) => Quat::from_rotation_arc(f1, t1),
                _ => Quat::IDENTITY,
            };
            {
                let (_, parent_rot, _) = parent_world.to_scale_rotation_translation();
                let (_, my_rot, _) = mine.to_scale_rotation_translation();
                local.rotation = (parent_rot.inverse() * turn * my_rot).normalize();
                mine = parent_world * local.matrix();
            }
        }
        if let Some(tr) = w.get_mut::<Transform>(ents[j]) {
            *tr = local;
        }
        now[j] = mine;
    }
    w.update_transforms();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stick figure 1.7 m tall facing -y: hips, spine, chest, head; arms out to the sides; legs down.
    fn figure() -> Body {
        let j = [
            ("hips", None, Vec3::new(0.0, 0.0, 1.0)),
            ("spine", Some(0), Vec3::new(0.0, 0.0, 1.2)),
            ("chest", Some(1), Vec3::new(0.0, 0.0, 1.4)),
            ("head", Some(2), Vec3::new(0.0, 0.0, 1.65)),
            ("leftUpperArm", Some(2), Vec3::new(0.18, 0.0, 1.42)),
            ("leftLowerArm", Some(4), Vec3::new(0.45, 0.0, 1.42)),
            ("leftHand", Some(5), Vec3::new(0.7, 0.0, 1.42)),
            ("rightUpperArm", Some(2), Vec3::new(-0.18, 0.0, 1.42)),
            ("rightLowerArm", Some(7), Vec3::new(-0.45, 0.0, 1.42)),
            ("rightHand", Some(8), Vec3::new(-0.7, 0.0, 1.42)),
            ("leftUpperLeg", Some(0), Vec3::new(0.1, 0.0, 0.95)),
            ("leftLowerLeg", Some(10), Vec3::new(0.1, -0.03, 0.5)),
            ("leftFoot", Some(11), Vec3::new(0.1, 0.0, 0.07)),
            ("rightUpperLeg", Some(0), Vec3::new(-0.1, 0.0, 0.95)),
            ("rightLowerLeg", Some(13), Vec3::new(-0.1, -0.03, 0.5)),
            ("rightFoot", Some(14), Vec3::new(-0.1, 0.0, 0.07)),
        ];
        Body::new(j.iter().map(|x| x.0.to_string()).collect(), j.iter().map(|x| x.1).collect(), j.iter().map(|x| x.2).collect())
    }

    fn lengths_kept(a: &Body) -> bool {
        (0..a.at.len()).all(|j| a.parent[j].is_none_or(|p| (a.at[j].distance(a.at[p]) - a.length(j)).abs() < 1e-3))
    }

    #[test]
    fn the_whole_body_leans_to_reach_further_than_an_arm_can_and_keeps_its_feet() {
        let mut b = figure();
        let (lh, lf, rf, chest) = (b.index("leftHand").unwrap(), b.index("leftFoot").unwrap(), b.index("rightFoot").unwrap(), b.index("chest").unwrap());
        let feet = [b.at[lf], b.at[rf]];
        // Out to the left and low: further than the arm reaches from where the shoulder is.
        let target = Vec3::new(0.9, -0.2, 0.95);
        let arm_reach = b.length(lh) + b.length(b.parent[lh].unwrap());
        let shoulder = b.at[b.parent[b.parent[lh].unwrap()].unwrap()];
        assert!(shoulder.distance(target) > arm_reach + 0.1, "out of the arm's reach alone");
        let chest_before = b.at[chest];
        let eff = [Effector { joint: lh, target, weight: 1.0 }, Effector { joint: lf, target: feet[0], weight: 1.0 }, Effector { joint: rf, target: feet[1], weight: 1.0 }];
        solve_full_body(&mut b, &eff, 16, 0.8);
        assert!(lengths_kept(&b), "every bone keeps its length");
        assert!(b.at[lh].distance(target) < 0.03, "the hand reaches: {}", b.at[lh].distance(target));
        assert!(b.at[lf].distance(feet[0]) < 0.03 && b.at[rf].distance(feet[1]) < 0.03, "the feet stay planted");
        assert!(b.at[chest].x > chest_before.x + 0.05, "the body leans toward the reach: {:?}", b.at[chest]);
    }

    #[test]
    fn the_hips_drop_to_crouch_when_the_feet_go_down_and_the_knees_bend_forward() {
        let mut b = figure();
        let (lf, rf, hips, lk) = (b.index("leftFoot").unwrap(), b.index("rightFoot").unwrap(), b.index("hips").unwrap(), b.index("leftLowerLeg").unwrap());
        // The ground under the feet raised 0.3 m (a step up for both): the hips must come down relative to them.
        let eff = [Effector { joint: lf, target: b.at[lf] + Vec3::Z * 0.3, weight: 1.0 }, Effector { joint: rf, target: b.at[rf] + Vec3::Z * 0.3, weight: 1.0 }];
        let hips_before = b.at[hips];
        solve_full_body(&mut b, &eff, 16, 0.3);
        assert!(lengths_kept(&b));
        assert!(b.at[lf].distance(eff[0].target) < 0.03, "{:?}", b.at[lf]);
        assert!(b.at[hips].z < hips_before.z + 0.3 - 0.05, "the hips crouch rather than rise the full step");
        assert!(b.at[lk].y < b.at[lf].y.min(b.at[b.parent[lk].unwrap()].y) + 0.01, "the knee bends forward (toward -y), as it did: {:?}", b.at[lk]);
        // Nothing gathered: nothing moves.
        let mut c = figure();
        solve_full_body(&mut c, &[], 8, 1.0);
        assert_eq!(c.at, figure().at);
    }

    #[test]
    fn a_tail_swings_behind_when_the_body_moves_and_springs_back() {
        let mut sim = ChainSim::default();
        let rest: Vec<Vec3> = (0..5).map(|k| Vec3::new(0.0, 0.2 * k as f32, 1.0)).collect();
        let lengths = [0.0, 0.2, 0.2, 0.2, 0.2];
        sim.step(&rest, &lengths, 0.1, 0.1, 9.81, 1.0 / 60.0);
        // The body darts 1 m to +x over a quarter second: the tail's tip lags behind (less +x than its root).
        for k in 1..=15 {
            let moved: Vec<Vec3> = rest.iter().map(|p| *p + Vec3::X * (k as f32 / 15.0)).collect();
            sim.step(&moved, &lengths, 0.1, 0.1, 9.81, 1.0 / 60.0);
        }
        assert!(sim.now[4].x < sim.now[0].x - 0.05, "the tip lags: {:?}", sim.now[4]);
        for k in 1..5 {
            assert!((sim.now[k].distance(sim.now[k - 1]) - 0.2).abs() < 1e-4, "links keep their length");
        }
        // Then held still a while: back near the animated pose (gravity sags it a little).
        let still: Vec<Vec3> = rest.iter().map(|p| *p + Vec3::X).collect();
        for _ in 0..240 {
            sim.step(&still, &lengths, 0.1, 0.1, 9.81, 1.0 / 60.0);
        }
        assert!(sim.now[4].distance(still[4]) < 0.15, "springs back: {:?}", sim.now[4]);
    }

    #[test]
    fn rig_steps_read_values_and_say_what_is_missing() {
        let mut b = figure();
        let rig = ControlRig {
            steps: vec![
                RigStep::Reach { bone: "rightHand".into(), at: RigValue::Value("grab".into()), weight: 1.0 },
                RigStep::Reach { bone: "tail".into(), at: RigValue::Fixed(Vec3::ZERO), weight: 1.0 },
                RigStep::FullBody { iterations: 12, hips: 0.5 },
            ],
            values: [("grab".to_string(), Vec3::new(-0.5, -0.4, 1.3))].into(),
            weight: 1.0,
            ..ControlRig::default()
        };
        let notes = run_steps(&rig, &mut b, &mut RigState::default(), 1.0 / 60.0);
        assert!(notes.iter().any(|n| n.contains("tail")), "{notes:?}");
        assert!(b.at[b.index("rightHand").unwrap()].distance(Vec3::new(-0.5, -0.4, 1.3)) < 0.03);
    }
}
