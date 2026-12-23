//! Walking and running on a VRM character, from a loop of recorded motion kept as the way each limb points in every
//! frame (assets/stances/strides.json): each bone is turned from where it points at rest to where the recording's
//! does, and the hips are set so the lower foot stands on the ground.

use glam::{Mat4, Quat, Vec3};
use hearth_assets::ModelFile;
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Deserialize)]
struct Move {
    fps: f32,
    speed: f32,
    seg: HashMap<String, Vec<[f32; 3]>>,
}

#[derive(Deserialize)]
struct Moves {
    moves: HashMap<String, Move>,
}

/// A bone that's aimed: its node, the way it points at rest (in the model), and its limb in the recording.
struct Aim {
    node: usize,
    rest: Vec3,
    limb: &'static str,
}

pub struct Strides {
    moves: Moves,
    aims: Vec<Aim>,
    /// The nodes from the roots down, each with its parent.
    order: Vec<(usize, Option<usize>)>,
    rest_world: Vec<Mat4>,
    hips: usize,
    feet: Vec<usize>,
    /// Her leg against the recorded walker's (3 ft of thigh and shin).
    scale: f32,
}

/// (the bone, the one it points to, its limb in the recording)
const BONES: [(&str, &str, &str); 12] = [
    ("spine", "chest", "spine"),
    ("neck", "head", "neck"),
    ("leftUpperLeg", "leftLowerLeg", "thigh.L"),
    ("leftLowerLeg", "leftFoot", "shin.L"),
    ("leftFoot", "leftToes", "foot.L"),
    ("rightUpperLeg", "rightLowerLeg", "thigh.R"),
    ("rightLowerLeg", "rightFoot", "shin.R"),
    ("rightFoot", "rightToes", "foot.R"),
    ("leftUpperArm", "leftLowerArm", "upperarm.L"),
    ("leftLowerArm", "leftHand", "forearm.L"),
    ("rightUpperArm", "rightLowerArm", "upperarm.R"),
    ("rightLowerArm", "rightHand", "forearm.R"),
];

/// The loops, their seams closed: a recorded stride never ends quite where it began, so what's left over is shared
/// out along the whole loop (none in the middle, half each way at the ends).
fn moves() -> Result<Moves, String> {
    let mut m: Moves = serde_json::from_str(include_str!("../assets/stances/strides.json")).map_err(|e| e.to_string())?;
    for s in m.moves.values_mut().flat_map(|v| v.seg.values_mut()) {
        let n = s.len();
        if n < 4 {
            continue;
        }
        let v = |i: usize| Vec3::from(s[i]);
        // where the next frame would have gone (the way it was moving, and the way it moves off again)
        let going = ((v(n - 1) - v(n - 2)) + (v(1) - v(0))) / 2.0;
        let left = v(n - 1) + going - v(0);
        for (i, d) in s.iter_mut().enumerate() {
            let k = i as f32 / (n - 1) as f32 - 0.5;
            *d = (Vec3::from(*d) - left * k).normalize_or(Vec3::NEG_Y).into();
        }
    }
    Ok(m)
}

impl Strides {
    pub fn new(file: &ModelFile, rest: &[Quat]) -> Result<Strides, String> {
        let moves = moves()?;
        let world = crate::vrm::world_matrices(file, rest);
        let bone = |name: &str| file.humanoid.iter().find(|(b, _)| b == name).map(|(_, n)| *n);
        let at = |n: usize| world[n].w_axis.truncate();
        let mut aims = Vec::new();
        for (from, to, limb) in BONES {
            if let (Some(a), Some(b)) = (bone(from), bone(to)) {
                let way = (at(b) - at(a)).normalize_or_zero();
                if way != Vec3::ZERO {
                    aims.push(Aim { node: a, rest: way, limb });
                }
            }
        }
        let hips = bone("hips").ok_or("the character has no hips bone")?;
        let feet: Vec<usize> = ["leftFoot", "leftToes", "rightFoot", "rightToes"].iter().filter_map(|b| bone(b)).collect();
        if feet.len() < 2 || aims.len() < 8 {
            return Err("the character's skeleton is missing limbs".into());
        }
        let leg = match (bone("leftUpperLeg"), bone("leftLowerLeg"), bone("leftFoot")) {
            (Some(a), Some(b), Some(c)) => at(a).distance(at(b)) + at(b).distance(at(c)),
            _ => 0.84,
        };
        let mut order = Vec::new();
        let mut todo: Vec<(usize, Option<usize>)> = file.roots.iter().map(|&n| (n, None)).collect();
        while let Some((n, p)) = todo.pop() {
            order.push((n, p));
            todo.extend(file.nodes[n].children.iter().map(|&c| (c, Some(n))));
        }
        Ok(Strides { moves, aims, order, rest_world: world, hips, feet, scale: leg / 0.88 })
    }

    /// How far one whole loop (two steps) carries her, metres.
    pub fn length(&self, run: bool) -> f32 {
        let m = &self.moves.moves[if run { "Run" } else { "Walk" }];
        m.speed * m.seg["spine"].len() as f32 / m.fps * self.scale
    }

    /// The natural speed of the loop (metres a second).
    pub fn speed(&self, run: bool) -> f32 {
        self.moves.moves[if run { "Run" } else { "Walk" }].speed * self.scale
    }

    /// The bones at `phase` (0 to 1 through the loop): each node's own turn, and where the hips go.
    pub fn pose(&self, file: &ModelFile, rest: &[Quat], run: bool, phase: f32) -> (Vec<Quat>, (usize, Vec3)) {
        let m = &self.moves.moves[if run { "Run" } else { "Walk" }];
        let frames = m.seg["spine"].len();
        let f = phase.rem_euclid(1.0) * frames as f32;
        let (i, k) = (f as usize % frames, f.fract());
        let limb = |name: &str| -> Option<Vec3> {
            let s = m.seg.get(name)?;
            let v = Vec3::from(s[i]).lerp(Vec3::from(s[(i + 1) % frames]), k);
            v.try_normalize()
        };
        let mut locals = rest.to_vec();
        let mut turn = vec![Quat::IDENTITY; file.nodes.len()];
        for &(n, parent) in &self.order {
            let from_parent = parent.map(|p| turn[p]).unwrap_or(Quat::IDENTITY);
            // (how a node is turned in the model from its rest: its parent's turn, unless it's aimed)
            turn[n] = match self.aims.iter().find(|a| a.node == n) {
                Some(a) => match limb(a.limb) {
                    Some(mut want) => {
                        // the arms held out a little: her hips and skirt are wider than the recorded walker's
                        if a.limb.starts_with("upperarm") {
                            want.x += if a.limb.ends_with('L') { 0.16 } else { -0.16 };
                        }
                        if a.limb == "spine" {
                            want = Vec3::Y.lerp(want.normalize(), 0.7);
                        }
                        Quat::from_rotation_arc(a.rest, want.normalize())
                    }
                    None => from_parent,
                },
                None => from_parent,
            };
            if turn[n] != from_parent {
                // local = parent's new world turn, undone, times this node's new world turn
                let rest_rot = |n: usize| self.rest_world[n].to_scale_rotation_translation().1;
                let up = parent.map(|p| turn[p] * rest_rot(p)).unwrap_or(Quat::IDENTITY);
                locals[n] = (up.inverse() * turn[n] * rest_rot(n)).normalize();
            }
        }
        // the head stays level, looking ahead
        if let Some(&(_, head)) = file.humanoid.iter().find(|(b, _)| b == "head") {
            let parent = self.order.iter().find(|(n, _)| *n == head).and_then(|(_, p)| *p);
            if let Some(p) = parent {
                let rest_rot = |n: usize| self.rest_world[n].to_scale_rotation_translation().1;
                locals[head] = ((turn[p] * rest_rot(p)).inverse() * rest_rot(head)).normalize();
            }
        }
        // the hips as high as stands the lower foot on the ground
        let world = crate::vrm::world_matrices(file, &locals);
        let over = self.feet.iter().map(|&n| world[n].w_axis.y - self.rest_world[n].w_axis.y).fold(f32::MAX, f32::min);
        (locals, (self.hips, self.rest_world[self.hips].w_axis.truncate() - Vec3::Y * over))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_loops_close_and_step_left_and_right() {
        let m = moves().unwrap();
        for (name, v) in &m.moves {
            let frames = v.seg["spine"].len();
            for (_, _, limb) in BONES {
                let s = &v.seg[limb];
                assert_eq!(s.len(), frames, "{name} {limb}");
                assert!(s.iter().all(|d| (Vec3::from(*d).length() - 1.0).abs() < 0.02), "{name} {limb}");
                // from the last frame back to the first is no bigger a jump than the motion makes inside the loop
                let turn = |a: usize, b: usize| Vec3::from(s[a]).angle_between(Vec3::from(s[b]));
                let most = (1..frames).map(|i| turn(i - 1, i)).fold(0.12, f32::max);
                let jump = turn(frames - 1, 0);
                assert!(jump <= most * 1.25, "{name} {limb} jumps {jump}, at most {most} inside");
            }
            // each leg swings ahead while the other is behind, some time in the loop
            let ahead = |i: usize| s_z(v, "thigh.L", i) - s_z(v, "thigh.R", i);
            assert!((0..frames).any(|i| ahead(i) > 0.4) && (0..frames).any(|i| ahead(i) < -0.4), "{name}");
        }
        fn s_z(v: &Move, limb: &str, i: usize) -> f32 {
            v.seg[limb][i][2]
        }
    }
}
