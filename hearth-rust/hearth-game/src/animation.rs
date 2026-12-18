//! Animation clips from model files, played on the model's own bone entities.

use hearth_assets::{AnimationAsset, Property};
use hearth_world::{Entity, GlobalTransform, Parent, Time, Transform, World};
use serde::{Deserialize, Serialize};

use crate::models::ModelNodes;

/// Sounds at moments of a model's clips (footsteps as each foot lands): played as the clip passes them. Saved in
/// levels, beside its Animator.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AnimEvents {
    pub events: Vec<AnimEvent>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AnimEvent {
    /// The clip (empty: the model's first).
    pub clip: String,
    /// Seconds into it.
    pub at: f32,
    /// The sound event to play (from the project's sound banks).
    pub sound: String,
}

/// Did the clip pass `at` going from `before` to `now` (forwards; round the end when it looped)?
pub fn passed(before: f32, now: f32, at: f32) -> bool {
    if now >= before {
        at > before && at <= now
    } else {
        at > before || at <= now
    }
}

/// Plays a clip on a model (put it on the model's top entity, the one with the file). Saved in levels.
///
/// Also: `crossfade` to another clip over some seconds; a blend space (`blend`: clips placed along a value, like
/// idle at 0, walk at 1.5 and run at 5 m/s, mixed by `blend.value`, kept in step); and root motion (the clip's
/// own walking moves the model, the feet staying planted).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Animator {
    /// The clip's name (empty: the file's first clip).
    pub clip: String,
    /// Seconds into the clip (with a blend space: how far through the cycle, 0 to 1).
    pub time: f32,
    /// 1 = normal speed, 2 = twice as fast, -1 = backwards.
    pub speed: f32,
    pub looping: bool,
    pub playing: bool,
    /// Clips mixed by a value instead of `clip` (None: just `clip`).
    pub blend: Option<BlendSpace>,
    /// The clip's movement of the skeleton's root moves the model instead (on the ground, across).
    pub root_motion: bool,
    /// A crossfade under way: the clip faded from, where it was, and how far through the fade (seconds of `fade`).
    #[serde(skip)]
    pub fading: Option<(String, f32)>,
    #[serde(skip)]
    pub fade: f32,
    #[serde(skip)]
    pub fade_t: f32,
}

/// Clips placed along a value (speed, turning), mixed by where `value` is between the two nearest.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BlendSpace {
    pub value: f32,
    /// (where along the value, clip name), in any order.
    pub clips: Vec<(f32, String)>,
}

impl Default for Animator {
    fn default() -> Animator {
        Animator { clip: String::new(), time: 0.0, speed: 1.0, looping: true, playing: true, blend: None, root_motion: false, fading: None, fade: 0.0, fade_t: 0.0 }
    }
}

/// Where each animated node is put: translation, turn and size (None: the clip doesn't say).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NodePose {
    pub t: Option<glam::Vec3>,
    pub r: Option<glam::Quat>,
    pub s: Option<glam::Vec3>,
}

pub type Pose = std::collections::HashMap<usize, NodePose>;

/// A clip's pose at a time.
pub fn sample_pose(clip: &AnimationAsset, time: f32) -> Pose {
    let mut out = Pose::new();
    for ch in &clip.channels {
        let v = AnimationAsset::sample(ch, time);
        let p = out.entry(ch.node).or_default();
        match ch.property {
            Property::Translation => p.t = Some(glam::Vec3::new(v[0], v[1], v[2])),
            Property::Rotation => p.r = Some(glam::Quat::from_array(v).normalize()),
            Property::Scale => p.s = Some(glam::Vec3::new(v[0], v[1], v[2])),
        }
    }
    out
}

/// Two poses mixed: `k` = 0 is all `a`, 1 all `b`. What only one says is kept.
pub fn mix(a: &Pose, b: &Pose, k: f32) -> Pose {
    let k = k.clamp(0.0, 1.0);
    let mut out = a.clone();
    for (node, pb) in b {
        let pa = out.entry(*node).or_default();
        pa.t = match (pa.t, pb.t) {
            (Some(x), Some(y)) => Some(x.lerp(y, k)),
            (x, y) => x.or(y),
        };
        pa.r = match (pa.r, pb.r) {
            (Some(x), Some(y)) => Some(x.slerp(y, k).normalize()),
            (x, y) => x.or(y),
        };
        pa.s = match (pa.s, pb.s) {
            (Some(x), Some(y)) => Some(x.lerp(y, k)),
            (x, y) => x.or(y),
        };
    }
    out
}

fn apply(w: &mut World, nodes: &ModelNodes, pose: &Pose) {
    for (node, p) in pose {
        let Some(Some(e)) = nodes.nodes.get(*node) else { continue };
        if let Some(t) = w.get_mut::<Transform>(*e) {
            if let Some(v) = p.t {
                t.translation = v;
            }
            if let Some(v) = p.r {
                t.rotation = v;
            }
            if let Some(v) = p.s {
                t.scale = v;
            }
        }
    }
}

fn find<'a>(nodes: &'a ModelNodes, name: &str) -> Option<&'a AnimationAsset> {
    if name.is_empty() {
        nodes.clips.first()
    } else {
        nodes.clips.iter().find(|c| c.name == name)
    }
}

/// The blend space's two nearest clips and the mix between them.
fn blend_pick<'a>(nodes: &'a ModelNodes, b: &BlendSpace) -> Option<(&'a AnimationAsset, &'a AnimationAsset, f32)> {
    let mut points: Vec<(f32, &AnimationAsset)> = b.clips.iter().filter_map(|(at, name)| Some((*at, find(nodes, name)?))).collect();
    points.sort_by(|x, y| x.0.total_cmp(&y.0));
    let first = *points.first()?;
    let last = *points.last()?;
    if b.value <= first.0 {
        return Some((first.1, first.1, 0.0));
    }
    if b.value >= last.0 {
        return Some((last.1, last.1, 0.0));
    }
    let i = points.partition_point(|p| p.0 <= b.value).max(1);
    let (lo, hi) = (points[i - 1], points[i]);
    Some((lo.1, hi.1, (b.value - lo.0) / (hi.0 - lo.0).max(1e-6)))
}

impl Animator {
    pub fn play(clip: &str) -> Animator {
        Animator { clip: clip.to_string(), ..Animator::default() }
    }

    /// Fades from what's playing to `clip` over `seconds` (it starts from its beginning).
    pub fn crossfade(&mut self, clip: &str, seconds: f32) {
        if seconds > 0.0 && self.blend.is_none() {
            self.fading = Some((self.clip.clone(), self.time));
            self.fade = seconds;
            self.fade_t = 0.0;
        }
        self.clip = clip.to_string();
        self.time = 0.0;
    }

    /// The system (Game::new adds it to `update`): moves clips on and sets the bones from them.
    pub fn system(w: &mut World) {
        let dt = w.resource::<Time>().map(|t| t.delta).unwrap_or(0.0);
        let models: Vec<_> = w.query::<Animator>().map(|(e, _)| e).collect();
        for e in models {
            // A ragdolled body is physics', not the animation's.
            if w.get::<crate::ragdoll::Ragdoll>(e).is_some_and(|r| r.active) {
                continue;
            }
            let Some(nodes) = w.get::<ModelNodes>(e).cloned() else { continue };
            let Some(a) = w.get_mut::<Animator>(e) else { continue };
            let before = a.time;
            let pose = if let Some(b) = a.blend.clone() {
                // A blend space: both clips kept at the same point of their cycle.
                let Some((lo, hi, k)) = blend_pick(&nodes, &b) else { continue };
                let length = (lo.length + (hi.length - lo.length) * k).max(1e-4);
                if a.playing {
                    a.time += dt * a.speed / length;
                }
                a.time = if a.looping { a.time.rem_euclid(1.0) } else { a.time.clamp(0.0, 1.0) };
                mix(&sample_pose(lo, a.time * lo.length), &sample_pose(hi, a.time * hi.length), k)
            } else {
                let Some(clip) = find(&nodes, &a.clip) else { continue };
                if a.playing {
                    a.time += dt * a.speed;
                }
                let length = clip.length.max(1e-4);
                if a.looping {
                    a.time = a.time.rem_euclid(length);
                } else if a.time >= length || a.time <= 0.0 {
                    a.time = a.time.clamp(0.0, length);
                }
                let mut pose = sample_pose(clip, a.time);
                // Fading in from the clip before: it keeps playing underneath until the fade is done.
                if let Some((from, from_t)) = a.fading.clone() {
                    a.fade_t += dt;
                    let k = (a.fade_t / a.fade.max(1e-4)).min(1.0);
                    match find(&nodes, &from) {
                        Some(old) if k < 1.0 => {
                            let ft = if a.looping { (from_t + dt * a.speed).rem_euclid(old.length.max(1e-4)) } else { (from_t + dt * a.speed).clamp(0.0, old.length) };
                            a.fading = Some((from, ft));
                            pose = mix(&sample_pose(old, ft), &pose, k * k * (3.0 - 2.0 * k));
                        }
                        _ => a.fading = None,
                    }
                }
                pose
            };
            let (time, root_motion, blend) = (a.time, a.root_motion, a.blend.is_some());
            let clip_name = a.clip.clone();
            let moving = a.playing && a.speed > 0.0 && time != before;
            // Its events (footsteps): the sounds the clip passed this frame.
            if moving && !blend {
                let first = nodes.clips.first().map(|c| c.name.clone()).unwrap_or_default();
                let sounds: Vec<String> = w.get::<AnimEvents>(e).map(|ev| ev.events.iter().filter(|x| (x.clip == clip_name || (x.clip.is_empty() && clip_name == first) || (clip_name.is_empty() && x.clip == first)) && passed(before, time, x.at)).map(|x| x.sound.clone()).collect()).unwrap_or_default();
                if !sounds.is_empty() {
                    let at = w.get::<GlobalTransform>(e).map(|g| g.0.transform_point3(glam::Vec3::ZERO)).unwrap_or_default();
                    for s in sounds {
                        hearth_audio::events::play_later(w, &s, at);
                    }
                }
            }
            let mut pose = pose;
            if root_motion && !blend {
                if let Some(clip) = find(&nodes, &clip_name) {
                    root_move(w, e, &nodes, clip, before, time, &mut pose);
                }
            }
            apply(w, &nodes, &pose);
        }
        ik_system(w);
        chain_and_look(w);
    }
}

/// Root motion: the root bone's movement across the ground since `before` moves the model, and is taken out of
/// the bone, so the character walks with its feet planted instead of sliding off its own spot.
fn root_move(w: &mut World, model: Entity, nodes: &ModelNodes, clip: &AnimationAsset, before: f32, now: f32, pose: &mut Pose) {
    let Some(&root) = crate::ragdoll::bones(w, model).first() else { return };
    let Some(node) = nodes.nodes.iter().position(|n| *n == Some(root)) else { return };
    let at = |t: f32| sample_pose(clip, t).get(&node).and_then(|p| p.t);
    let (Some(start), Some(here), Some(was)) = (at(0.0), at(now), at(before)) else { return };
    let len = clip.length.max(1e-4);
    // Wrapped round the loop: the rest of the last cycle, then the start of this one.
    let delta = if now < before { (at(len).unwrap_or(was) - was) + (here - start) } else { here - was };
    let parent = w.get::<Parent>(root).map(|p| p.0);
    let pw = parent.and_then(|p| w.get::<GlobalTransform>(p).map(|g| g.0)).unwrap_or(glam::Mat4::IDENTITY);
    let flat = |v: glam::Vec3| glam::Vec3::new(v.x, v.y, 0.0);
    let step = flat(pw.transform_vector3(delta));
    if !w.has::<Parent>(model) {
        if let Some(t) = w.get_mut::<Transform>(model) {
            t.translation += step;
        }
    }
    // The bone stays over the model's spot (its up and down, the bob of a walk, stays).
    let away = flat(pw.transform_vector3(here - start));
    if let Some(p) = pose.get_mut(&node) {
        p.t = Some(here - pw.inverse().transform_vector3(away));
    }
}

/// Two-bone IK (O3DE's EMotionFX IK): bends an arm or leg so its end reaches a point (a foot on a stair, a hand
/// on a door handle). On the model's top entity; applied after the animation each frame. `weight` mixes it in
/// (0 = the animation alone, 1 = fully reaching).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TwoBoneIk {
    /// The bones by name: the upper (thigh, upper arm) and the lower (shin, forearm).
    pub upper: String,
    pub lower: String,
    /// Where the end (foot, hand) is on the lower bone, in the lower bone's own space.
    pub end: glam::Vec3,
    /// Where it should reach, in the world.
    pub target: glam::Vec3,
    /// A point the knee or elbow points towards.
    pub pole: glam::Vec3,
    pub weight: f32,
}

impl Default for TwoBoneIk {
    fn default() -> TwoBoneIk {
        TwoBoneIk { upper: String::new(), lower: String::new(), end: glam::Vec3::Y, target: glam::Vec3::ZERO, pole: glam::Vec3::new(0.0, 1.0, 0.0), weight: 1.0 }
    }
}

/// Longer IK chains (FABRIK, like EMotionFX's IK for spines, tails, tentacles, cables): the bones from the root to
/// the tip bend together so the tip's end reaches a point; bones keep their length. On the model's top entity.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChainIk {
    /// The bones by name, root first.
    pub bones: Vec<String>,
    /// Where the end is on the last bone, in its own space.
    pub end: glam::Vec3,
    pub target: glam::Vec3,
    /// More bends closer for long chains (10 is plenty).
    pub rounds: u32,
    pub weight: f32,
}

impl Default for ChainIk {
    fn default() -> ChainIk {
        ChainIk { bones: Vec::new(), end: glam::Vec3::Y, target: glam::Vec3::ZERO, rounds: 10, weight: 1.0 }
    }
}

/// Look-at (EMotionFX's LookAt node): turns a bone (a head, eyes, a camera on a pole) so it faces a point, never
/// more than `limit` degrees from where the animation has it. Applied after the IK, so the head turns last.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LookAt {
    pub bone: String,
    /// The way the bone faces, in its own space.
    pub forward: glam::Vec3,
    pub target: glam::Vec3,
    /// Degrees it may turn at most.
    pub limit: f32,
    pub weight: f32,
}

impl Default for LookAt {
    fn default() -> LookAt {
        LookAt { bone: String::new(), forward: glam::Vec3::Y, target: glam::Vec3::ZERO, limit: 70.0, weight: 1.0 }
    }
}

/// Turns a bone by `turn` in the world (mixed in by `k`), keeping its place.
fn turn_bone(w: &mut World, bone: Entity, turn: glam::Quat, k: f32) {
    let g = |e: Entity| w.get::<GlobalTransform>(e).map(|g| g.0).unwrap_or(glam::Mat4::IDENTITY);
    let (_, r, _) = g(bone).to_scale_rotation_translation();
    let (_, rp, _) = w.get::<Parent>(bone).map(|p| g(p.0)).unwrap_or(glam::Mat4::IDENTITY).to_scale_rotation_translation();
    if let Some(t) = w.get_mut::<Transform>(bone) {
        t.rotation = t.rotation.slerp((rp.inverse() * turn * r).normalize(), k.clamp(0.0, 1.0));
    }
    w.update_transforms();
}

/// FABRIK: the joints moved so the last one reaches `target` from the fixed first one, lengths kept.
pub fn fabrik(joints: &mut [glam::Vec3], target: glam::Vec3, rounds: u32) {
    let n = joints.len();
    if n < 2 {
        return;
    }
    let lengths: Vec<f32> = joints.windows(2).map(|p| p[0].distance(p[1])).collect();
    let root = joints[0];
    let reach: f32 = lengths.iter().sum();
    if root.distance(target) >= reach {
        // Too far: straight out towards it.
        let dir = (target - root).normalize_or(glam::Vec3::Z);
        for i in 1..n {
            joints[i] = joints[i - 1] + dir * lengths[i - 1];
        }
        return;
    }
    for _ in 0..rounds.max(1) {
        joints[n - 1] = target;
        for i in (0..n - 1).rev() {
            let d = (joints[i] - joints[i + 1]).normalize_or(glam::Vec3::Z);
            joints[i] = joints[i + 1] + d * lengths[i];
        }
        joints[0] = root;
        for i in 0..n - 1 {
            let d = (joints[i + 1] - joints[i]).normalize_or(glam::Vec3::Z);
            joints[i + 1] = joints[i] + d * lengths[i];
        }
        if joints[n - 1].distance(target) < 1e-4 {
            break;
        }
    }
}

fn chain_and_look(w: &mut World) {
    let chains: Vec<(Entity, ChainIk)> = w.query::<ChainIk>().map(|(e, k)| (e, k.clone())).collect();
    let looks: Vec<(Entity, LookAt)> = w.query::<LookAt>().map(|(e, k)| (e, k.clone())).collect();
    if chains.is_empty() && looks.is_empty() {
        return;
    }
    let ragdolled = |w: &World, e: Entity| w.get::<crate::ragdoll::Ragdoll>(e).is_some_and(|r| r.active);
    w.update_transforms();
    for (model, ik) in chains {
        if ik.weight <= 0.0 || ragdolled(w, model) {
            continue;
        }
        let Some(bones) = ik.bones.iter().map(|n| named_bone(w, model, n)).collect::<Option<Vec<Entity>>>() else { continue };
        let Some(&last) = bones.last() else { continue };
        let g = |w: &World, e: Entity| w.get::<GlobalTransform>(e).map(|g| g.0).unwrap_or(glam::Mat4::IDENTITY);
        let mut joints: Vec<glam::Vec3> = bones.iter().map(|&b| g(w, b).w_axis.truncate()).collect();
        joints.push(g(w, last).transform_point3(ik.end));
        let mut wanted = joints.clone();
        fabrik(&mut wanted, ik.target, ik.rounds);
        // Each bone turned (root first) so the next joint is where FABRIK put it.
        for (i, &b) in bones.iter().enumerate() {
            let here = g(w, b).w_axis.truncate();
            let next = if i + 1 < bones.len() { g(w, bones[i + 1]).w_axis.truncate() } else { g(w, last).transform_point3(ik.end) };
            let (now, want) = ((next - here).normalize_or_zero(), (wanted[i + 1] - here).normalize_or_zero());
            if now == glam::Vec3::ZERO || want == glam::Vec3::ZERO {
                continue;
            }
            turn_bone(w, b, glam::Quat::from_rotation_arc(now, want), ik.weight);
        }
    }
    for (model, look) in looks {
        if look.weight <= 0.0 || ragdolled(w, model) {
            continue;
        }
        let Some(b) = named_bone(w, model, &look.bone) else { continue };
        let m = w.get::<GlobalTransform>(b).map(|g| g.0).unwrap_or(glam::Mat4::IDENTITY);
        let now = m.transform_vector3(look.forward).normalize_or_zero();
        let want = (look.target - m.w_axis.truncate()).normalize_or_zero();
        if now == glam::Vec3::ZERO || want == glam::Vec3::ZERO {
            continue;
        }
        let angle = now.angle_between(want);
        let mut q = glam::Quat::from_rotation_arc(now, want);
        let limit = look.limit.max(0.0).to_radians();
        if angle > limit {
            q = glam::Quat::IDENTITY.slerp(q, limit / angle);
        }
        turn_bone(w, b, q, look.weight);
    }
}

fn named_bone(w: &World, model: Entity, name: &str) -> Option<Entity> {
    crate::ragdoll::bones(w, model).into_iter().find(|&b| w.get::<hearth_world::Name>(b).is_some_and(|n| n.0 == name))
}

fn ik_system(w: &mut World) {
    let chains: Vec<(Entity, TwoBoneIk)> = w.query::<TwoBoneIk>().map(|(e, k)| (e, k.clone())).collect();
    if chains.is_empty() {
        return;
    }
    w.update_transforms();
    for (model, ik) in chains {
        if ik.weight <= 0.0 || w.get::<crate::ragdoll::Ragdoll>(model).is_some_and(|r| r.active) {
            continue;
        }
        let (Some(up), Some(low)) = (named_bone(w, model, &ik.upper), named_bone(w, model, &ik.lower)) else { continue };
        let g = |e: Entity| w.get::<GlobalTransform>(e).map(|g| g.0).unwrap_or(glam::Mat4::IDENTITY);
        let (mu, ml) = (g(up), g(low));
        let parent_up = w.get::<Parent>(up).map(|p| g(p.0)).unwrap_or(glam::Mat4::IDENTITY);
        let (a, b, c) = (mu.w_axis.truncate(), ml.w_axis.truncate(), ml.transform_point3(ik.end));
        let (lab, lbc) = (a.distance(b), b.distance(c));
        if lab < 1e-4 || lbc < 1e-4 {
            continue;
        }
        let to = ik.target - a;
        let d = to.length().clamp((lab - lbc).abs() + 1e-3, lab + lbc - 1e-3);
        let dir = to.normalize_or(glam::Vec3::Z);
        // The bend's side: towards the pole, else the way it bends now.
        let side = (ik.pole - a).reject_from_normalized(dir).try_normalize().or_else(|| (b - a).reject_from_normalized(dir).try_normalize()).unwrap_or_else(|| dir.any_orthonormal_vector());
        let cos_a = ((lab * lab + d * d - lbc * lbc) / (2.0 * lab * d)).clamp(-1.0, 1.0);
        let b2 = a + dir * lab * cos_a + side * lab * (1.0 - cos_a * cos_a).sqrt();
        let c2 = a + dir * d;
        let (_, ru, _) = mu.to_scale_rotation_translation();
        let (_, rl, _) = ml.to_scale_rotation_translation();
        let q1 = glam::Quat::from_rotation_arc((b - a).normalize(), (b2 - a).normalize());
        let c_moved = a + q1 * (c - a);
        let q2 = glam::Quat::from_rotation_arc((c_moved - b2).normalize_or(glam::Vec3::Z), (c2 - b2).normalize_or(glam::Vec3::Z));
        let (ru2, rl2) = (q1 * ru, q2 * q1 * rl);
        let (_, rp, _) = parent_up.to_scale_rotation_translation();
        let k = ik.weight.min(1.0);
        if let Some(t) = w.get_mut::<Transform>(up) {
            t.rotation = t.rotation.slerp((rp.inverse() * ru2).normalize(), k);
        }
        if let Some(t) = w.get_mut::<Transform>(low) {
            t.rotation = t.rotation.slerp((ru2.inverse() * rl2).normalize(), k);
        }
        w.update_transforms();
    }
}

/// Sets the model's nodes to where the clip has them at `time`.
pub fn pose(w: &mut World, nodes: &ModelNodes, clip: &AnimationAsset, time: f32) {
    apply(w, nodes, &sample_pose(clip, time));
}

/// Puts a pose (a mix of clips, say) on a model's nodes.
pub fn pose_mixed(w: &mut World, nodes: &ModelNodes, pose: &Pose) {
    apply(w, nodes, pose);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clip_events_play_as_the_clip_passes_them() {
        assert!(passed(0.4, 0.6, 0.5));
        assert!(!passed(0.5, 0.6, 0.5), "only once: not again from where it played");
        assert!(passed(2.3, 0.1, 2.35), "round the end of a looping clip");
        assert!(passed(2.3, 0.1, 0.05));
        assert!(!passed(2.3, 0.1, 1.0));
    }
}
