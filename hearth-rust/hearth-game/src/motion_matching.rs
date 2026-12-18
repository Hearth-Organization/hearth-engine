//! Motion matching (O3DE's MotionMatching gem, UE's Motion Matching): instead of a hand-made graph of when to play
//! which clip, every moment of every clip is described by how the body moves there, and a few times a second the
//! moment that best matches what the game wants is picked and blended to. Walk, run, stop, turn and strafe clips
//! then join up by themselves.
//!
//! Each moment is described by (all in the model's own space):
//! - where the skeleton's root will be 0.2, 0.4 and 0.8 seconds on, and which way it will face then (the trajectory);
//! - the root's speed now;
//! - the feet: where they are and how fast they move (so a pick carries on the stride the body is in).
//!
//! What the game wants becomes a trajectory too: from how the body moves now toward `want` (and `facing`), along a
//! critically damped spring (`predict`). Each kind of number is scaled by how much it varies across the clips and
//! by its weight (`FeatureWeights`), and the nearest moment is found in a k-d tree (`KdTree`) instead of trying
//! every one. The moment playing now is kept unless another is better by `switch_bias`.
//!
//! The method follows the public motion matching talks and articles (Simon Clavet, "Motion Matching and The Road
//! to Next-Gen Animation", GDC 2016; Daniel Holden, "Learned Motion Matching", SIGGRAPH 2020, and his "Spring-It-On"
//! article for the trajectory); our own code.
//!
//! Put `MotionMatching` on a model with an `Animator`, and set `want` each frame (metres a second, in the world).

use std::sync::Arc;

use glam::{Mat4, Quat, Vec3};
use hearth_world::{Entity, GlobalTransform, Name, Parent, Time, Transform, World};
use serde::{Deserialize, Serialize};

use crate::animation::{sample_pose, Pose};
use crate::models::ModelNodes;
use crate::Animator;

/// The seconds ahead the matching looks.
pub const HORIZONS: [f32; 3] = [0.2, 0.4, 0.8];

/// How much each kind of number counts when moments are compared.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FeatureWeights {
    pub trajectory: f32,
    pub facing: f32,
    pub velocity: f32,
    pub feet: f32,
    pub feet_velocity: f32,
}

impl Default for FeatureWeights {
    fn default() -> FeatureWeights {
        FeatureWeights { trajectory: 1.0, facing: 1.5, velocity: 1.0, feet: 0.75, feet_velocity: 0.5 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MotionMatching {
    /// The clips it picks from (empty: all the model's clips).
    pub clips: Vec<String>,
    /// How the game wants the body to move now (metres a second, in the world).
    pub want: Vec3,
    /// Which way the game wants it to face (in the world); None: the way it moves (strafing sets this).
    pub facing: Option<Vec3>,
    /// The feet's bones by name (empty: found by their names, "foot" or "ankle").
    pub feet: Vec<String>,
    pub weights: FeatureWeights,
    /// Seconds for the body's speed to get half way to what's wanted (the trajectory's spring).
    pub halflife: f32,
    /// How much better (in matching distance) another moment must be to leave the one playing.
    pub switch_bias: f32,
    /// Seconds between searches.
    pub every: f32,
    /// Seconds to blend into a new pick.
    pub blend: f32,
    #[serde(skip)]
    pub since: f32,
    /// Where the body is predicted to be at each of `HORIZONS` (in the world, from where the model is): drawn by
    /// the debug view.
    #[serde(skip)]
    pub predicted: [Vec3; 3],
    /// The body the game steers (model space): its speed and facing, easing toward what's wanted every frame
    /// whatever is playing; the search asks for the moment that moves like it.
    #[serde(skip)]
    pub sim_velocity: Vec3,
    #[serde(skip)]
    pub sim_facing: Vec3,
}

impl Default for MotionMatching {
    fn default() -> MotionMatching {
        MotionMatching { clips: Vec::new(), want: Vec3::ZERO, facing: None, feet: Vec::new(), weights: FeatureWeights::default(), halflife: 0.1, switch_bias: 0.15, every: 0.1, blend: 0.2, since: f32::MAX, predicted: [Vec3::ZERO; 3], sim_velocity: Vec3::ZERO, sim_facing: Vec3::ZERO }
    }
}

/// One moment of one clip, described (in the model's own space).
#[derive(Clone, Debug, PartialEq)]
pub struct Moment {
    pub clip: String,
    pub time: f32,
    /// The root's speed there (across the ground).
    pub velocity: Vec3,
    /// Where the root is after each of `HORIZONS`, from there, and which way it faces then (flat, unit).
    pub ahead: [Vec3; 3],
    pub facing_ahead: [Vec3; 3],
    /// Each foot's place (from the root, across the ground) and speed.
    pub feet: Vec<Vec3>,
    pub feet_velocity: Vec<Vec3>,
}

/// Every moment of a model's clips (made once per model).
#[derive(Clone, Debug, Default)]
pub struct Moments(pub Vec<Moment>);

/// The moments' numbers, scaled and searchable (made with `Moments`).
#[derive(Clone, Debug)]
pub struct MotionDatabase(pub Arc<MotionDb>);

fn flat(v: Vec3) -> Vec3 {
    Vec3::new(v.x, v.y, 0.0)
}

fn flat_dir(v: Vec3) -> Vec3 {
    flat(v).try_normalize().unwrap_or(-Vec3::Y)
}

/// The numbers a moment is matched by, before scaling, and which kind each is.
pub fn features(m: &Moment) -> (Vec<f32>, Vec<Kind>) {
    let mut f = Vec::new();
    let mut k = Vec::new();
    for p in m.ahead {
        f.extend([p.x, p.y]);
        k.extend([Kind::Trajectory; 2]);
    }
    for d in m.facing_ahead {
        f.extend([d.x, d.y]);
        k.extend([Kind::Facing; 2]);
    }
    f.extend([m.velocity.x, m.velocity.y]);
    k.extend([Kind::Velocity; 2]);
    for p in &m.feet {
        f.extend(p.to_array());
        k.extend([Kind::Feet; 3]);
    }
    for v in &m.feet_velocity {
        f.extend(v.to_array());
        k.extend([Kind::FeetVelocity; 3]);
    }
    (f, k)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Trajectory,
    Facing,
    Velocity,
    Feet,
    FeetVelocity,
}

impl Kind {
    fn weight(self, w: &FeatureWeights) -> f32 {
        match self {
            Kind::Trajectory => w.trajectory,
            Kind::Facing => w.facing,
            Kind::Velocity => w.velocity,
            Kind::Feet => w.feet,
            Kind::FeetVelocity => w.feet_velocity,
        }
    }
}

/// The moments as scaled numbers in a k-d tree.
#[derive(Clone, Debug)]
pub struct MotionDb {
    pub moments: Vec<Moment>,
    pub dims: usize,
    mean: Vec<f32>,
    scale: Vec<f32>,
    data: Vec<f32>,
    tree: KdTree,
}

impl MotionDb {
    /// Scales each kind of number by how much it varies across all the moments (so metres and metres a second
    /// count alike), times its weight.
    pub fn new(moments: Vec<Moment>, weights: &FeatureWeights) -> MotionDb {
        let raw: Vec<Vec<f32>> = moments.iter().map(|m| features(m).0).collect();
        let kinds = moments.first().map(|m| features(m).1).unwrap_or_default();
        let dims = kinds.len();
        let n = raw.len().max(1) as f32;
        let mut mean = vec![0.0; dims];
        for r in &raw {
            for (m, v) in mean.iter_mut().zip(r) {
                *m += v / n;
            }
        }
        // One spread per kind (the average of its numbers' spreads): a direction's x and y scale alike.
        let mut scale = vec![1.0; dims];
        for kind in [Kind::Trajectory, Kind::Facing, Kind::Velocity, Kind::Feet, Kind::FeetVelocity] {
            let idx: Vec<usize> = (0..dims).filter(|&d| kinds[d] == kind).collect();
            if idx.is_empty() {
                continue;
            }
            let spread = idx.iter().map(|&d| (raw.iter().map(|r| (r[d] - mean[d]).powi(2)).sum::<f32>() / n).sqrt()).sum::<f32>() / idx.len() as f32;
            // Facings are unit directions already: counted as they are, or a set of clips that hardly turn would
            // make the slightest turn outweigh everything else.
            let spread = if kind == Kind::Facing { 1.0 } else { spread };
            let s = kind.weight(weights) / spread.max(1e-3);
            for d in idx {
                scale[d] = s;
            }
        }
        let mut data = Vec::with_capacity(raw.len() * dims);
        for r in &raw {
            data.extend(r.iter().enumerate().map(|(d, v)| (v - mean[d]) * scale[d]));
        }
        let tree = KdTree::build(&data, dims);
        MotionDb { moments, dims, mean, scale, data, tree }
    }

    /// Raw numbers scaled like the moments'.
    pub fn scaled(&self, raw: &[f32]) -> Vec<f32> {
        raw.iter().enumerate().take(self.dims).map(|(d, v)| (v - self.mean[d]) * self.scale[d]).collect()
    }

    /// The nearest moment to `raw` (unscaled numbers, as `features` gives), and its squared distance.
    pub fn nearest(&self, raw: &[f32]) -> Option<(usize, f32)> {
        if raw.len() != self.dims {
            return None;
        }
        self.tree.nearest(&self.data, &self.scaled(raw))
    }

    /// The squared distance from `raw` to moment `i`.
    pub fn distance(&self, raw: &[f32], i: usize) -> f32 {
        let q = self.scaled(raw);
        self.data[i * self.dims..(i + 1) * self.dims].iter().zip(&q).map(|(a, b)| (a - b) * (a - b)).sum()
    }

    /// The moment nearest `time` in `clip`.
    pub fn moment_at(&self, clip: &str, time: f32) -> Option<usize> {
        self.moments.iter().enumerate().filter(|(_, m)| m.clip == clip).min_by(|a, b| (a.1.time - time).abs().total_cmp(&(b.1.time - time).abs())).map(|(i, _)| i)
    }
}

/// A k-d tree: points split in half along their widest number, again and again, so the nearest to a query is
/// found by looking only where it could be.
#[derive(Clone, Debug, Default)]
pub struct KdTree {
    dims: usize,
    nodes: Vec<KdNode>,
    order: Vec<u32>,
}

#[derive(Clone, Copy, Debug)]
enum KdNode {
    Leaf { start: u32, end: u32 },
    Split { dim: u32, value: f32, left: u32, right: u32 },
}

const LEAF: usize = 8;

impl KdTree {
    /// A tree over `data` (points of `dims` numbers each, one after another).
    pub fn build(data: &[f32], dims: usize) -> KdTree {
        let n = if dims == 0 { 0 } else { data.len() / dims };
        let mut t = KdTree { dims, nodes: Vec::new(), order: (0..n as u32).collect() };
        if n > 0 {
            t.split(data, 0, n);
        }
        t
    }

    fn split(&mut self, data: &[f32], start: usize, end: usize) -> u32 {
        let at = |i: u32, d: usize| data[i as usize * self.dims + d];
        let me = self.nodes.len() as u32;
        if end - start <= LEAF {
            self.nodes.push(KdNode::Leaf { start: start as u32, end: end as u32 });
            return me;
        }
        let mut dim = 0;
        let mut widest = -1.0;
        for d in 0..self.dims {
            let (lo, hi) = self.order[start..end].iter().fold((f32::MAX, f32::MIN), |(lo, hi), &i| (lo.min(at(i, d)), hi.max(at(i, d))));
            if hi - lo > widest {
                widest = hi - lo;
                dim = d;
            }
        }
        if widest <= 0.0 {
            self.nodes.push(KdNode::Leaf { start: start as u32, end: end as u32 });
            return me;
        }
        let mid = (start + end) / 2;
        let dims = self.dims;
        self.order[start..end].select_nth_unstable_by(mid - start, |&a, &b| data[a as usize * dims + dim].total_cmp(&data[b as usize * dims + dim]));
        let value = data[self.order[mid] as usize * dims + dim];
        self.nodes.push(KdNode::Split { dim: dim as u32, value, left: 0, right: 0 });
        let left = self.split(data, start, mid);
        let right = self.split(data, mid, end);
        self.nodes[me as usize] = KdNode::Split { dim: dim as u32, value, left, right };
        me
    }

    /// The nearest point to `q` and its squared distance.
    pub fn nearest(&self, data: &[f32], q: &[f32]) -> Option<(usize, f32)> {
        if self.nodes.is_empty() || q.len() != self.dims {
            return None;
        }
        let mut best = (usize::MAX, f32::MAX);
        self.visit(0, data, q, &mut best);
        (best.0 != usize::MAX).then_some(best)
    }

    fn visit(&self, node: u32, data: &[f32], q: &[f32], best: &mut (usize, f32)) {
        match self.nodes[node as usize] {
            KdNode::Leaf { start, end } => {
                for &i in &self.order[start as usize..end as usize] {
                    let p = &data[i as usize * self.dims..(i as usize + 1) * self.dims];
                    let mut d = 0.0;
                    for (a, b) in p.iter().zip(q) {
                        d += (a - b) * (a - b);
                        if d >= best.1 {
                            break;
                        }
                    }
                    if d < best.1 {
                        *best = (i as usize, d);
                    }
                }
            }
            KdNode::Split { dim, value, left, right } => {
                let diff = q[dim as usize] - value;
                let (near, far) = if diff < 0.0 { (left, right) } else { (right, left) };
                self.visit(near, data, q, best);
                if diff * diff < best.1 {
                    self.visit(far, data, q, best);
                }
            }
        }
    }
}

/// Where a body moving at `velocity` and facing `facing` will be (from here) and face after each of `HORIZONS`,
/// easing toward moving at `want` and facing `want_facing` along critically damped springs that get half way in
/// `halflife` seconds.
pub fn predict(velocity: Vec3, facing: Vec3, want: Vec3, want_facing: Vec3, halflife: f32) -> ([Vec3; 3], [Vec3; 3]) {
    let k = std::f32::consts::LN_2 / halflife.max(0.01);
    let (v0, w) = (flat(velocity), flat(want));
    let from = flat_dir(facing);
    let to = flat_dir(want_facing);
    let turn = from.y.atan2(from.x);
    let mut aim = to.y.atan2(to.x) - turn;
    aim = (aim + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
    let pos = HORIZONS.map(|t| {
        // velocity w + (v0 - w) e^-kt, integrated
        w * t + (v0 - w) * ((1.0 - (-k * t).exp()) / k)
    });
    let face = HORIZONS.map(|t| {
        let a = turn + aim * (1.0 - (-k * t).exp());
        Vec3::new(a.cos(), a.sin(), 0.0)
    });
    (pos, face)
}

/// The best moment for moving at `want` by trajectory alone (no database): kept for simple uses.
pub fn best(moments: &[Moment], want: Vec3) -> Option<&Moment> {
    let cost = |m: &Moment| {
        let w = flat(want);
        (m.velocity - w).length_squared() + HORIZONS.iter().zip(&m.ahead).map(|(a, p)| (*p - w * *a).length_squared() * 4.0).sum::<f32>()
    };
    moments.iter().min_by(|a, b| cost(a).total_cmp(&cost(b)))
}

/// The local transform a node has in a pose (or as it stands, for what the clip doesn't move).
fn local(w: &World, e: Entity, pose_of: Option<&crate::animation::NodePose>) -> Mat4 {
    let t = w.get::<Transform>(e).copied().unwrap_or_default();
    match pose_of {
        Some(p) => Mat4::from_scale_rotation_translation(p.s.unwrap_or(t.scale), p.r.unwrap_or(t.rotation), p.t.unwrap_or(t.translation)),
        None => t.matrix(),
    }
}

/// A node's place in the model's own space in a pose (up its parents to the model).
fn in_model(w: &World, model: Entity, nodes: &ModelNodes, e: Entity, pose: &Pose) -> Mat4 {
    let mut m = Mat4::IDENTITY;
    let mut at = Some(e);
    let mut depth = 0;
    while let Some(x) = at {
        if x == model || depth > 128 {
            break;
        }
        let idx = nodes.nodes.iter().position(|n| *n == Some(x));
        m = local(w, x, idx.and_then(|i| pose.get(&i))) * m;
        at = w.get::<Parent>(x).map(|p| p.0);
        depth += 1;
    }
    m
}

/// The feet's bones: by name if given, else those named like feet (or ankles).
fn find_feet(w: &World, nodes: &ModelNodes, names: &[String]) -> Vec<Entity> {
    let all: Vec<(Entity, String)> = nodes.nodes.iter().flatten().filter_map(|&e| w.get::<Name>(e).map(|n| (e, n.0.clone()))).collect();
    if !names.is_empty() {
        return names.iter().filter_map(|n| all.iter().find(|(_, m)| m == n).map(|(e, _)| *e)).collect();
    }
    all.into_iter().filter(|(_, n)| {
        let l = n.to_lowercase();
        (l.contains("foot") || l.contains("ankle")) && !l.contains("toe")
    }).map(|(e, _)| e).take(2).collect()
}

fn describe(w: &World, model: Entity, nodes: &ModelNodes, wanted: &[String], feet_names: &[String]) -> Vec<Moment> {
    let Some(&root) = crate::ragdoll::bones(w, model).first() else { return Vec::new() };
    let feet = find_feet(w, nodes, feet_names);
    let mut out = Vec::new();
    for clip in nodes.clips.iter().filter(|c| wanted.is_empty() || wanted.contains(&c.name)) {
        let len = clip.length.max(1e-3);
        let poses: std::cell::RefCell<std::collections::HashMap<u32, Pose>> = Default::default();
        let pose_at = |x: f32| {
            let key = (x * 1000.0).round() as u32;
            poses.borrow_mut().entry(key).or_insert_with(|| sample_pose(clip, x)).clone()
        };
        let root_at = |x: f32| in_model(w, model, nodes, root, &pose_at(x));
        let (start, end) = (root_at(0.0).w_axis.truncate(), root_at(len).w_axis.truncate());
        // Facing: the root's turn from how it stands (in the model), applied to the model's front (-y).
        let rest_turn = Quat::from_mat4(&in_model(w, model, nodes, root, &Pose::new())).normalize();
        // Where the root is at a time, looping (a cycle's travel added for each lap).
        let place = |t: f32| -> Vec3 {
            let laps = (t / len).floor();
            flat(root_at(t - laps * len).w_axis.truncate() + (end - start) * laps)
        };
        let facing = |t: f32| -> Vec3 {
            let laps = (t / len).floor();
            let r = Quat::from_mat4(&root_at(t - laps * len)).normalize();
            flat_dir((r * rest_turn.inverse()) * -Vec3::Y)
        };
        let foot = |t: f32, f: Entity| -> Vec3 {
            let laps = (t / len).floor();
            let x = t - laps * len;
            let pose = pose_at(x);
            let r = in_model(w, model, nodes, root, &pose).w_axis.truncate();
            let p = in_model(w, model, nodes, f, &pose).w_axis.truncate();
            Vec3::new(p.x - r.x, p.y - r.y, p.z)
        };
        let step = 1.0 / 30.0;
        let mut t = 0.0;
        while t < len {
            let now = place(t);
            let velocity = (place(t + 0.05) - now) / 0.05;
            let ahead = HORIZONS.map(|a| place(t + a) - now);
            let facing_ahead = HORIZONS.map(|a| facing(t + a));
            let feet_now: Vec<Vec3> = feet.iter().map(|&f| foot(t, f)).collect();
            let feet_velocity = feet.iter().zip(&feet_now).map(|(&f, p)| (foot(t + 0.05, f) + (place(t + 0.05) - now) - *p) / 0.05).collect();
            out.push(Moment { clip: clip.name.clone(), time: t, velocity, ahead, facing_ahead, feet: feet_now, feet_velocity });
            t += step;
        }
    }
    out
}

/// The `motion matching` system (each frame, before the animation): every `every` seconds predicts where the
/// game wants the body to go, finds the nearest moment, and blends to it when it's a different clip or a different
/// part of this one (and better than carrying on by `switch_bias`).
pub fn system(w: &mut World) {
    let dt = w.resource::<Time>().map(|t| t.delta).unwrap_or(0.0);
    let models: Vec<Entity> = w.query::<MotionMatching>().map(|(e, _)| e).collect();
    for e in models {
        let Some(nodes) = w.get::<ModelNodes>(e).cloned() else { continue };
        // From the world into the model's own space.
        let model = w.get::<GlobalTransform>(e).map(|g| g.0).unwrap_or(Mat4::IDENTITY);
        let into = model.inverse();
        let Some(mm) = w.get_mut::<MotionMatching>(e) else { continue };
        // The steered body eases toward what's wanted (critically damped, `halflife`).
        let want = flat(into.transform_vector3(mm.want));
        let want_facing = mm.facing.map(|f| flat(into.transform_vector3(f))).filter(|f| f.length() > 1e-3).or_else(|| (want.length() > 0.05).then_some(want));
        let ease = 1.0 - (-std::f32::consts::LN_2 / mm.halflife.max(0.01) * dt).exp();
        mm.sim_velocity += (want - mm.sim_velocity) * ease;
        let facing_now = flat_dir(if mm.sim_facing.length() > 1e-3 { mm.sim_facing } else { -Vec3::Y });
        mm.sim_facing = match want_facing {
            Some(f) => {
                let (from, to) = (facing_now.y.atan2(facing_now.x), flat_dir(f).y.atan2(flat_dir(f).x));
                let turn = (to - from + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
                let a = from + turn * ease;
                Vec3::new(a.cos(), a.sin(), 0.0)
            }
            None => facing_now,
        };
        mm.since += dt;
        if mm.since < mm.every {
            continue;
        }
        mm.since = 0.0;
        let mm = mm.clone();
        if w.get::<Moments>(e).is_none_or(|m| m.0.is_empty()) {
            w.update_transforms();
            let m = describe(w, e, &nodes, &mm.clips, &mm.feet);
            w.insert(e, MotionDatabase(Arc::new(MotionDb::new(m.clone(), &mm.weights))));
            w.insert(e, Moments(m));
        }
        let Some(db) = w.get::<MotionDatabase>(e).map(|d| d.0.clone()) else { continue };
        if db.moments.is_empty() {
            continue;
        }
        // The steered body now, and where it's going.
        let Some(a) = w.get::<Animator>(e) else { continue };
        let current = db.moment_at(&a.clip, a.time);
        let (velocity, facing_now) = (mm.sim_velocity, flat_dir(if mm.sim_facing.length() > 1e-3 { mm.sim_facing } else { -Vec3::Y }));
        let want_facing = want_facing.unwrap_or(facing_now);
        let (pos, face) = predict(velocity, facing_now, want, want_facing, mm.halflife);
        let query = Moment {
            clip: String::new(),
            time: 0.0,
            velocity,
            ahead: pos,
            facing_ahead: face,
            feet: current.map(|i| db.moments[i].feet.clone()).unwrap_or_else(|| db.moments[0].feet.clone()),
            feet_velocity: current.map(|i| db.moments[i].feet_velocity.clone()).unwrap_or_else(|| db.moments[0].feet_velocity.clone()),
        };
        let raw = features(&query).0;
        if let Some(m) = w.get_mut::<MotionMatching>(e) {
            m.predicted = pos.map(|p| model.transform_vector3(p));
        }
        let Some((pick, d)) = db.nearest(&raw) else { continue };
        // Carry on unless the pick is clearly better than the moment just after this one.
        if let Some(c) = current {
            let next = db.moment_at(&db.moments[c].clip, db.moments[c].time + mm.every).unwrap_or(c);
            if db.distance(&raw, next) <= d + mm.switch_bias {
                continue;
            }
        }
        let pick = db.moments[pick].clone();
        let Some(a) = w.get_mut::<Animator>(e) else { continue };
        let near = a.clip == pick.clip && (a.time - pick.time).abs() < 0.2;
        if !near && a.clip != pick.clip {
            a.crossfade(&pick.clip, mm.blend);
            a.time = pick.time;
        } else if !near {
            // The same clip, another part of it (a turn's other foot): jump there.
            a.time = pick.time;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rng(seed: &mut u64) -> f32 {
        *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((*seed >> 33) as f32) / (1u64 << 31) as f32 - 0.5
    }

    #[test]
    fn the_kd_tree_finds_the_same_nearest_as_trying_every_one() {
        let dims = 24;
        let mut s = 7u64;
        let data: Vec<f32> = (0..2000 * dims).map(|_| rng(&mut s)).collect();
        let tree = KdTree::build(&data, dims);
        for _ in 0..100 {
            let q: Vec<f32> = (0..dims).map(|_| rng(&mut s)).collect();
            let brute = (0..2000).map(|i| (i, data[i * dims..(i + 1) * dims].iter().zip(&q).map(|(a, b)| (a - b) * (a - b)).sum::<f32>())).min_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
            let (i, d) = tree.nearest(&data, &q).unwrap();
            assert_eq!(i, brute.0);
            assert!((d - brute.1).abs() < 1e-4);
        }
        assert!(KdTree::build(&[], 3).nearest(&[], &[0.0; 3]).is_none());
    }

    #[test]
    fn the_trajectory_eases_toward_what_is_wanted_and_turns_to_face_it() {
        let (pos, face) = predict(Vec3::ZERO, -Vec3::Y, Vec3::new(2.0, 0.0, 0.0), Vec3::X, 0.25);
        assert!(pos[0].x > 0.0 && pos[1].x > pos[0].x && pos[2].x > pos[1].x, "{pos:?}");
        assert!(pos[2].x < 2.0 * 0.8, "it has to get up to speed first: {}", pos[2].x);
        assert!(pos.iter().all(|p| p.y.abs() < 1e-5));
        // Facing turns from -y toward +x: a quarter turn, most of the way by 0.8 s.
        assert!(face[0].x > 0.0 && face[2].x > face[0].x && face[2].angle_between(Vec3::X) < 0.25, "{face:?}");
        // Already moving that way: straight on at that speed.
        let (pos, face) = predict(Vec3::new(2.0, 0.0, 0.0), Vec3::X, Vec3::new(2.0, 0.0, 0.0), Vec3::X, 0.25);
        assert!((pos[2].x - 1.6).abs() < 1e-4 && face[2].angle_between(Vec3::X) < 1e-4);
    }

    #[test]
    fn the_pose_keeps_a_stride_going_when_the_trajectories_tie() {
        // Two walks with the same root motion; their feet move opposite ways. Playing the second, a search picks
        // the second again (its feet match), never jumping across to the first.
        let walk = |clip: &str, sign: f32, t: f32| Moment {
            clip: clip.into(),
            time: t,
            velocity: Vec3::new(0.0, -1.5, 0.0),
            ahead: HORIZONS.map(|h| Vec3::new(0.0, -1.5 * h, 0.0)),
            facing_ahead: [-Vec3::Y; 3],
            feet: vec![Vec3::new(0.1, sign * 0.3 * (t * std::f32::consts::TAU).sin(), 0.1)],
            feet_velocity: vec![Vec3::new(0.0, sign * 1.9 * (t * std::f32::consts::TAU).cos(), 0.0)],
        };
        let moments: Vec<Moment> = (0..30).map(|k| walk("A", 1.0, k as f32 / 30.0)).chain((0..30).map(|k| walk("B", -1.0, k as f32 / 30.0))).collect();
        let db = MotionDb::new(moments, &FeatureWeights::default());
        for k in [3, 11, 19, 26] {
            let now = db.moments[30 + k].clone();
            let (i, _) = db.nearest(&features(&now).0).unwrap();
            assert_eq!(db.moments[i].clip, "B", "frame {k}");
        }
        assert_eq!(db.moment_at("B", 0.51), Some(30 + 15));
    }
}
