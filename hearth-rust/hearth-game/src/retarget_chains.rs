//! Better retargeting (UE 5.8's IK Retargeter, our own way), on top of `retarget`'s turn-for-turn matching:
//!
//! - **Chains**: the motion's joints and the character's bones are matched chain by chain (spine, head, each arm,
//!   each leg, or any the game adds), saved as a `ChainMap` the editor shows and changes (`hearth-editor`'s
//!   retarget pane). Missing joints are said in plain words.
//! - **IK chains** (legs and arms): the hand or foot goes where the motion's did, measured along the chain and
//!   scaled by how much longer or shorter the character's chain is, and the limb bends to reach it. Characters with
//!   different proportions (long anime legs, short arms) keep the motion's foot placement and reach instead of just
//!   its joint angles.
//! - **Foot contacts**: while a foot is planted in the motion (low and still), the character's foot stays exactly
//!   where it was planted: no sliding.

use glam::{Quat, Vec3};
use hearth_assets::ModelFile;
use serde::{Deserialize, Serialize};

use crate::retarget::{Motion, Retarget};

/// One chain: the motion's joints and the character's humanoid bones, from the root end out.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Chain {
    pub name: String,
    pub source: Vec<String>,
    pub target: Vec<String>,
    /// The end goes where the motion's end went (scaled); the chain bends to reach it.
    pub ik: bool,
    /// Planted feet stay planted.
    pub contacts: bool,
}

/// How a motion's skeleton maps onto a character's, chain by chain. Saved with the character's import settings.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ChainMap {
    pub chains: Vec<Chain>,
}

/// The standard chains: (name, humanoid bones, ik, contacts).
const STANDARD: &[(&str, &[&str], bool, bool)] = &[
    ("Spine", &["hips", "spine", "chest", "upperChest"], false, false),
    ("Head", &["neck", "head"], false, false),
    ("Left arm", &["leftShoulder", "leftUpperArm", "leftLowerArm", "leftHand"], true, false),
    ("Right arm", &["rightShoulder", "rightUpperArm", "rightLowerArm", "rightHand"], true, false),
    ("Left leg", &["leftUpperLeg", "leftLowerLeg", "leftFoot", "leftToes"], true, true),
    ("Right leg", &["rightUpperLeg", "rightLowerLeg", "rightFoot", "rightToes"], true, true),
];

impl ChainMap {
    /// The standard chains from a name map (`retarget::CMU_TO_VRM` and the like), keeping only joints both sides
    /// have.
    pub fn standard(motion: &Motion, file: &ModelFile, names: &[(&str, &str)]) -> ChainMap {
        let has_target = |b: &str| file.humanoid.iter().any(|(n, _)| n == b);
        let chains = STANDARD
            .iter()
            .filter_map(|(name, bones, ik, contacts)| {
                let pairs: Vec<(String, String)> = bones.iter().filter_map(|b| names.iter().find(|(_, v)| v == b).filter(|(s, _)| motion.index(s).is_some() && has_target(b)).map(|(s, v)| (s.to_string(), v.to_string()))).collect();
                (!pairs.is_empty()).then(|| Chain { name: name.to_string(), source: pairs.iter().map(|p| p.0.clone()).collect(), target: pairs.iter().map(|p| p.1.clone()).collect(), ik: *ik, contacts: *contacts })
            })
            .collect();
        ChainMap { chains }
    }

    /// Joint-for-bone pairs for the turn-for-turn match (each chain's joints paired in order).
    pub fn pairs(&self) -> Vec<(String, String)> {
        self.chains.iter().flat_map(|c| c.source.iter().zip(&c.target).map(|(s, t)| (s.clone(), t.clone()))).collect()
    }

    /// What doesn't fit, in plain words (empty when everything does).
    pub fn check(&self, motion: &Motion, file: &ModelFile) -> Vec<String> {
        let mut out = Vec::new();
        for c in &self.chains {
            if c.source.len() != c.target.len() {
                out.push(format!("{}: {} of the motion's joints for {} of the character's bones; pair them one for one", c.name, c.source.len(), c.target.len()));
            }
            for s in &c.source {
                if motion.index(s).is_none() {
                    out.push(format!("{}: the motion has no joint called {s:?}", c.name));
                }
            }
            for t in &c.target {
                if !file.humanoid.iter().any(|(n, _)| n == t) {
                    out.push(format!("{}: the character has no {t:?} bone", c.name));
                }
            }
            if c.ik && c.target.len() < 3 {
                out.push(format!("{}: reaching needs three bones (upper, lower, end)", c.name));
            }
        }
        out
    }
}

/// When a joint is planted, frame by frame (`fps` a second): low (within `height` of its lowest) and slow (under
/// `speed` metres a second, in the motion's units scaled by `unit`).
pub fn contacts(motion: &Motion, joint: usize, fps: f32, height: f32, speed: f32, unit: f32) -> Vec<bool> {
    let n = ((motion.duration * fps).round() as usize).max(1);
    let at: Vec<Vec3> = (0..=n).map(|f| motion.pose_at(f as f32 / fps).1[joint] * unit).collect();
    let low = at.iter().map(|p| p.y).fold(f32::MAX, f32::min);
    (0..n)
        .map(|f| {
            let v = (at[f + 1] - at[f]).length() * fps;
            at[f].y <= low + height && v <= speed
        })
        .collect()
}

/// One IK chain on both sides: the motion's (upper, lower, end) joints and the character's nodes.
#[derive(Clone, Debug)]
struct IkChain {
    src: [usize; 3],
    tgt: [usize; 3],
    /// The character's chain length over the motion's.
    scale: f32,
    contacts: Option<Vec<bool>>,
}

/// A motion fitted to a character chain by chain (see the module).
pub struct ChainRetarget {
    pub base: Retarget,
    pub map: ChainMap,
    chains: Vec<IkChain>,
    /// Frames a second the contacts are found at.
    fps: f32,
}

impl ChainRetarget {
    pub fn new(motion: &Motion, file: &ModelFile, rest: &[Quat], map: ChainMap) -> Result<ChainRetarget, String> {
        if let Some(problem) = map.check(motion, file).into_iter().next() {
            return Err(problem);
        }
        let pairs = map.pairs();
        let refs: Vec<(&str, &str)> = pairs.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        let base = Retarget::new(motion, file, rest, &refs)?;
        let node_of = |b: &str| file.humanoid.iter().find(|(n, _)| n == b).map(|(_, i)| *i);
        let world = crate::vrm::world_matrices(file, rest);
        let at = |n: usize| world[n].w_axis.truncate();
        let (_, ref_pos) = motion.pose_at(0.0);
        let fps = 30.0;
        let mut chains = Vec::new();
        for c in map.chains.iter().filter(|c| c.ik) {
            // The limb: the last three of the chain that end at a hand or foot (skipping a shoulder before, toes after).
            let ends = |names: &[String]| -> Option<usize> { names.iter().position(|n| n.ends_with("Hand") || n.ends_with("Foot")) };
            let Some(e) = ends(&c.target).filter(|&e| e >= 2) else { continue };
            let tgt = [node_of(&c.target[e - 2]), node_of(&c.target[e - 1]), node_of(&c.target[e])];
            let src = [motion.index(&c.source[e - 2]), motion.index(&c.source[e - 1]), motion.index(&c.source[e])];
            let ([Some(t0), Some(t1), Some(t2)], [Some(s0), Some(s1), Some(s2)]) = (tgt, src) else { continue };
            let tl = at(t0).distance(at(t1)) + at(t1).distance(at(t2));
            let sl = ref_pos[s0].distance(ref_pos[s1]) + ref_pos[s1].distance(ref_pos[s2]);
            let scale = tl / sl.max(1e-6);
            let contacts = c.contacts.then(|| {
                // Planted: within 4 cm of its lowest and slower than 25 cm a second, in the character's metres.
                contacts(motion, s2, fps, 0.04 / scale, 0.25 / scale, 1.0)
            });
            chains.push(IkChain { src: [s0, s1, s2], tgt: [t0, t1, t2], scale, contacts });
        }
        Ok(ChainRetarget { base, map, chains, fps })
    }

    /// The character's pose `t` seconds in: local rotations in `locals`, the hips' place (as `Retarget::pose`).
    pub fn pose(&self, motion: &Motion, file: &ModelFile, t: f32, rest: &[Quat], locals: &mut [Quat]) -> Option<(usize, Vec3)> {
        let hips = self.base.pose(motion, t, rest, locals);
        let goals: Vec<Vec3> = self
            .chains
            .iter()
            .map(|c| {
                // Planted: where the foot was when it was put down.
                let f = ((t * self.fps).round() as usize).min(c.contacts.as_ref().map(|v| v.len().saturating_sub(1)).unwrap_or(0));
                let from = match &c.contacts {
                    Some(v) if v.get(f).copied().unwrap_or(false) => {
                        let mut a = f;
                        while a > 0 && v[a - 1] {
                            a -= 1;
                        }
                        a as f32 / self.fps
                    }
                    _ => t,
                };
                self.goal(motion, file, c, from, rest)
            })
            .collect();
        for (c, goal) in self.chains.iter().zip(goals) {
            reach(file, locals, hips, c.tgt, goal);
        }
        hips
    }

    /// Where a chain's end should be at `t`: the character's chain root plus the motion's root-to-end, scaled.
    fn goal(&self, motion: &Motion, file: &ModelFile, c: &IkChain, t: f32, rest: &[Quat]) -> Vec3 {
        let mut locals = rest.to_vec();
        let hips = self.base.pose(motion, t, rest, &mut locals);
        let world = crate::vrm::world_matrices_moved(file, &locals, hips);
        let (_, src) = motion.pose_at(t);
        world[c.tgt[0]].w_axis.truncate() + self.base.to_character(src[c.src[2]] - src[c.src[0]]) * c.scale
    }
}

/// Bends a limb (`tgt`: upper, lower, end nodes) so its end reaches `goal` (as near as it can), its middle joint
/// bending the way it did, the end keeping its turn in the world.
pub fn reach(file: &ModelFile, locals: &mut [Quat], hips: Option<(usize, Vec3)>, tgt: [usize; 3], goal: Vec3) {
    let parents = crate::vrm::parents(file);
    let world = crate::vrm::world_matrices_moved(file, locals, hips);
    let pos = |n: usize| world[n].w_axis.truncate();
    let rot = |m: &glam::Mat4| m.to_scale_rotation_translation().1;
    let [t0, t1, t2] = tgt;
    let (a, b) = (pos(t0).distance(pos(t1)), pos(t1).distance(pos(t2)));
    let root = pos(t0);
    let Some(dir) = (goal - root).try_normalize() else { return };
    let d = (goal - root).length().clamp((a - b).abs() + 1e-4, a + b - 1e-4);
    let side = (pos(t1) - root).reject_from(dir).try_normalize().unwrap_or_else(|| dir.any_orthonormal_vector());
    let cos = ((a * a + d * d - b * b) / (2.0 * a * d)).clamp(-1.0, 1.0);
    let mid = root + dir * (a * cos) + side * (a * (1.0 - cos * cos).max(0.0).sqrt());
    let end = root + dir * d;
    let end_world_rot = rot(&world[t2]);
    // The upper bone: turned so its child sits at `mid`.
    let parent_rot = |n: usize, world: &[glam::Mat4]| parents[n].map(|p| rot(&world[p])).unwrap_or(Quat::IDENTITY);
    let turn0 = Quat::from_rotation_arc((pos(t1) - root).normalize_or_zero(), (mid - root).normalize_or_zero());
    let new0 = turn0 * rot(&world[t0]);
    locals[t0] = (parent_rot(t0, &world).inverse() * new0).normalize();
    // The lower bone, from the new upper one.
    let world = crate::vrm::world_matrices_moved(file, locals, hips);
    let (p1, p2) = (world[t1].w_axis.truncate(), world[t2].w_axis.truncate());
    let turn1 = Quat::from_rotation_arc((p2 - p1).normalize_or_zero(), (end - p1).normalize_or_zero());
    let new1 = turn1 * rot(&world[t1]);
    locals[t1] = (parent_rot(t1, &world).inverse() * new1).normalize();
    // The end keeps its turn in the world.
    locals[t2] = (new1.inverse() * end_world_rot).normalize();
}
