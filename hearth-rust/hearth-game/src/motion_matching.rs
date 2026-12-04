//! Motion matching (O3DE's MotionMatching gem): instead of a hand-made graph of when to play which clip, every
//! moment of every clip is described by how the body moves there (its speed now and where it will be shortly), and
//! a few times a second the moment that best matches what the game wants (the way the player pushes the stick) is
//! picked and blended to. Walk, run, stop and turn clips then join up by themselves.
//!
//! Put `MotionMatching` on a model with an `Animator`, and set `want` each frame (metres a second, in the world).
//! The skeleton's root bone's movement in each clip is what's matched.

use glam::{Mat4, Vec3};
use hearth_world::{Entity, GlobalTransform, Parent, Time, World};
use serde::{Deserialize, Serialize};

use crate::animation::sample_pose;
use crate::models::ModelNodes;
use crate::Animator;

/// The seconds ahead the matching looks.
const AHEAD: [f32; 2] = [0.2, 0.4];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MotionMatching {
    /// The clips it picks from (empty: all the model's clips).
    pub clips: Vec<String>,
    /// How the game wants the body to move now (metres a second, in the world).
    pub want: Vec3,
    /// Seconds between searches.
    pub every: f32,
    /// Seconds to blend into a new pick.
    pub blend: f32,
    #[serde(skip)]
    pub since: f32,
}

impl Default for MotionMatching {
    fn default() -> MotionMatching {
        MotionMatching { clips: Vec::new(), want: Vec3::ZERO, every: 0.1, blend: 0.2, since: f32::MAX }
    }
}

/// One moment of one clip, described.
#[derive(Clone, Debug, PartialEq)]
pub struct Moment {
    pub clip: String,
    pub time: f32,
    /// The root's speed there (world, across the ground), and where it is after each of `AHEAD`, from there.
    pub velocity: Vec3,
    pub ahead: [Vec3; 2],
}

/// Every moment of a model's clips (made once per model).
#[derive(Clone, Debug, Default)]
pub struct Moments(pub Vec<Moment>);

fn flat(v: Vec3) -> Vec3 {
    Vec3::new(v.x, v.y, 0.0)
}

fn describe(w: &World, model: Entity, nodes: &ModelNodes, wanted: &[String]) -> Vec<Moment> {
    let Some(&root) = crate::ragdoll::bones(w, model).first() else { return Vec::new() };
    let Some(node) = nodes.nodes.iter().position(|n| *n == Some(root)) else { return Vec::new() };
    let pw = w.get::<Parent>(root).and_then(|p| w.get::<GlobalTransform>(p.0)).map(|g| g.0).unwrap_or(Mat4::IDENTITY);
    let mut out = Vec::new();
    for clip in nodes.clips.iter().filter(|c| wanted.is_empty() || wanted.contains(&c.name)) {
        let len = clip.length.max(1e-3);
        // Where the root is at a time, looping (a cycle's travel added for each lap).
        let at = |t: f32| -> Vec3 {
            let p = |x: f32| sample_pose(clip, x).get(&node).and_then(|n| n.t).unwrap_or(Vec3::ZERO);
            let laps = (t / len).floor();
            let lap = p(len) - p(0.0);
            flat(pw.transform_vector3(p(t - laps * len) + lap * laps))
        };
        let step = 1.0 / 30.0;
        let mut t = 0.0;
        while t < len {
            let v = (at(t + 0.05) - at(t)) / 0.05;
            let ahead = AHEAD.map(|a| at(t + a) - at(t));
            out.push(Moment { clip: clip.name.clone(), time: t, velocity: v, ahead });
            t += step;
        }
    }
    out
}

fn cost(m: &Moment, want: Vec3) -> f32 {
    let w = flat(want);
    (m.velocity - w).length_squared() + AHEAD.iter().zip(&m.ahead).map(|(a, p)| (*p - w * *a).length_squared() * 4.0).sum::<f32>()
}

/// The moment that best matches moving at `want`.
pub fn best(moments: &[Moment], want: Vec3) -> Option<&Moment> {
    moments.iter().min_by(|a, b| cost(a, want).total_cmp(&cost(b, want)))
}

/// The `motion matching` system (each frame, before the animation): searches every `every` seconds and blends to
/// the best moment when it's a different clip or a different part of this one.
pub fn system(w: &mut World) {
    let dt = w.resource::<Time>().map(|t| t.delta).unwrap_or(0.0);
    let models: Vec<Entity> = w.query::<MotionMatching>().map(|(e, _)| e).collect();
    for e in models {
        let Some(nodes) = w.get::<ModelNodes>(e).cloned() else { continue };
        let Some(mm) = w.get_mut::<MotionMatching>(e) else { continue };
        mm.since += dt;
        if mm.since < mm.every {
            continue;
        }
        mm.since = 0.0;
        let (want, blend, wanted) = (mm.want, mm.blend, mm.clips.clone());
        if w.get::<Moments>(e).is_none_or(|m| m.0.is_empty()) {
            w.update_transforms();
            let m = describe(w, e, &nodes, &wanted);
            w.insert(e, Moments(m));
        }
        let Some(pick) = w.get::<Moments>(e).and_then(|m| best(&m.0, want)).cloned() else { continue };
        let Some(a) = w.get_mut::<Animator>(e) else { continue };
        let near = a.clip == pick.clip && (a.time - pick.time).abs() < 0.2;
        if !near && a.clip != pick.clip {
            a.crossfade(&pick.clip, blend);
            a.time = pick.time;
        } else if !near {
            // The same clip, another part of it (a turn's other foot): jump there.
            a.time = pick.time;
        }
    }
}
