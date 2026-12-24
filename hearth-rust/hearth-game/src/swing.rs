//! Sword blows on a VRM character: three that follow on from each other (down across from the right, back across from
//! the left, over the head), each a few ways for the arms and the blade to point, eased from one to the next and laid
//! over whatever the legs are doing.
//!
//! The ways are in her own frame: +x her left, +y up, +z ahead.

use glam::{Mat3, Mat4, Quat, Vec3};
use hearth_assets::ModelFile;

/// One moment of a blow.
#[derive(Clone, Copy, Debug)]
struct Pose {
    /// Seconds into the blow.
    t: f32,
    /// Right upper arm, right forearm, the blade; left upper arm, left forearm.
    ways: [Vec3; 5],
    /// Turned to her left, and leaning forward (degrees).
    twist: f32,
    lean: f32,
}

const fn pose(t: f32, a: [f32; 3], b: [f32; 3], blade: [f32; 3], l: [f32; 3], m: [f32; 3], twist: f32, lean: f32) -> Pose {
    Pose { t, ways: [Vec3::from_array(a), Vec3::from_array(b), Vec3::from_array(blade), Vec3::from_array(l), Vec3::from_array(m)], twist, lean }
}

/// How long each blow is, when it can lead on to the next, and when it lands (seconds).
pub const BLOWS: usize = 3;
const LENGTH: [f32; BLOWS] = [0.52, 0.52, 0.72];
const NEXT: [f32; BLOWS] = [0.36, 0.36, 0.60];
const LANDS: [f32; BLOWS] = [0.19, 0.19, 0.29];
/// Easing back to how she stood, after the last.
const BACK: f32 = 0.28;

const POSES: [[Pose; 4]; BLOWS] = [
    [
        pose(0.12, [-0.70, 0.35, -0.55], [-0.10, 0.80, -0.45], [-0.30, 0.45, -0.85], [0.45, -0.60, 0.55], [-0.35, 0.10, 0.90], -38.0, -3.0),
        pose(0.19, [-0.30, -0.05, 0.95], [0.02, 0.05, 1.0], [-0.45, 0.45, 0.80], [0.70, -0.55, 0.15], [0.30, -0.10, 0.95], 4.0, 9.0),
        pose(0.27, [0.45, -0.50, 0.70], [0.85, -0.35, 0.35], [0.80, -0.50, -0.10], [0.75, -0.55, -0.35], [0.55, -0.45, 0.60], 36.0, 14.0),
        pose(0.40, [0.45, -0.58, 0.62], [0.88, -0.35, 0.22], [0.62, -0.50, -0.55], [0.75, -0.55, -0.35], [0.55, -0.45, 0.60], 40.0, 13.0),
    ],
    [
        pose(0.12, [0.50, -0.08, 0.78], [0.86, 0.28, 0.25], [0.45, 0.45, -0.75], [0.70, -0.60, -0.20], [0.40, -0.10, 0.85], 42.0, 4.0),
        pose(0.19, [-0.30, -0.10, 0.94], [-0.15, 0.02, 0.98], [0.55, 0.15, 0.80], [0.65, -0.65, 0.25], [0.15, -0.05, 0.95], 2.0, 9.0),
        pose(0.27, [-0.86, -0.15, 0.30], [-0.92, 0.05, -0.12], [-0.55, 0.05, -0.80], [0.50, -0.65, 0.50], [-0.45, 0.0, 0.88], -34.0, 8.0),
        pose(0.40, [-0.86, -0.20, 0.12], [-0.88, 0.08, -0.32], [-0.30, 0.12, -0.92], [0.50, -0.65, 0.50], [-0.45, 0.0, 0.88], -40.0, 7.0),
    ],
    [
        pose(0.20, [-0.32, 0.88, 0.10], [0.25, 0.62, -0.70], [0.05, -0.15, -1.0], [0.38, 0.85, 0.22], [-0.45, 0.45, -0.72], -8.0, -14.0),
        pose(0.28, [-0.20, 0.35, 0.90], [0.12, 0.30, 0.94], [0.02, 0.88, 0.45], [0.30, 0.30, 0.90], [-0.35, 0.20, 0.90], 3.0, 10.0),
        pose(0.35, [-0.16, -0.60, 0.78], [0.14, -0.48, 0.86], [0.04, -0.30, 0.95], [0.32, -0.60, 0.74], [-0.32, -0.45, 0.84], 6.0, 30.0),
        pose(0.54, [-0.16, -0.66, 0.72], [0.14, -0.54, 0.82], [0.04, -0.42, 0.90], [0.32, -0.66, 0.68], [-0.32, -0.50, 0.80], 6.0, 31.0),
    ],
];

fn between(a: &Pose, b: &Pose, k: f32) -> Pose {
    let mut p = *a;
    for (w, to) in p.ways.iter_mut().zip(b.ways) {
        // (round by the turn from one to the other, so a wide one keeps its reach)
        *w = Quat::IDENTITY.slerp(Quat::from_rotation_arc(w.normalize(), to.normalize()), k) * w.normalize();
    }
    p.twist += (b.twist - a.twist) * k;
    p.lean += (b.lean - a.lean) * k;
    p
}

/// Where a character is in her blows.
#[derive(Clone, Debug, Default)]
pub struct Swing {
    /// The blow under way and how far into it.
    now: Option<(usize, f32)>,
    /// Asked for while one was under way.
    again: bool,
    from: Option<Pose>,
    last: Option<Pose>,
    /// How much of the pose is the blow's.
    weight: f32,
    landed: Option<usize>,
}

impl Swing {
    /// Asks for a blow: the first, or the next after the one under way.
    pub fn ask(&mut self) {
        match self.now {
            None => self.begin(0),
            Some((_, t)) => self.again |= t > 0.10,
        }
    }

    fn begin(&mut self, k: usize) {
        self.from = self.last.filter(|_| self.weight > 0.3);
        self.now = Some((k, 0.0));
        self.again = false;
    }

    pub fn under_way(&self) -> bool {
        self.now.is_some()
    }

    /// Whether the blade is cutting just now (for its trail).
    pub fn cutting(&self) -> bool {
        self.now.is_some_and(|(k, t)| t > LANDS[k] - 0.06 && t < LANDS[k] + 0.09)
    }

    /// The blow that landed since this was last asked, once.
    pub fn landed(&mut self) -> Option<usize> {
        self.landed.take()
    }

    pub fn step(&mut self, dt: f32) {
        let Some((k, t)) = self.now else {
            self.weight = (self.weight - dt / BACK).max(0.0);
            return;
        };
        let to = t + dt;
        if t < LANDS[k] && to >= LANDS[k] {
            self.landed = Some(k);
        }
        self.weight = (self.weight + dt / 0.09).min(1.0);
        self.now = Some((k, to));
        let p = &POSES[k];
        let was = self.from;
        let i = p.iter().position(|q| to < q.t).unwrap_or(p.len());
        self.last = Some(if i == 0 {
            let k = smooth(to / p[0].t);
            was.map_or(p[0], |f| between(&f, &p[0], k))
        } else if i == p.len() {
            p[p.len() - 1]
        } else {
            let k = (to - p[i - 1].t) / (p[i].t - p[i - 1].t);
            // (into the blow it gathers speed, out of it it slows)
            between(&p[i - 1], &p[i], match i { 1 => k * k, 2 => k, _ => 1.0 - (1.0 - k) * (1.0 - k) })
        });
        if self.again && to >= NEXT[k] {
            self.begin((k + 1) % BLOWS);
        } else if to >= LENGTH[k] {
            self.now = None;
        }
    }

    /// Lays the blow over a pose (each node's own turn).
    pub fn lay(&self, file: &ModelFile, rest: &[Quat], l: &mut [Quat]) {
        let Some(p) = self.last.filter(|_| self.weight > 0.0) else { return };
        let k = smooth(self.weight);
        let bone = |name: &str| file.humanoid.iter().find(|(b, _)| b == name).map(|(_, n)| *n);
        let rest_world = crate::vrm::world_matrices(file, rest);
        let turn_of = |m: &Mat4| m.to_scale_rotation_translation().1;
        // the back: half the turn in the spine, half in the chest; the head stays on what she's fighting
        let head = bone("head").map(|n| (n, turn_of(&crate::vrm::world_matrices(file, l)[n])));
        for (name, share) in [("spine", 0.5), ("chest", 0.5)] {
            let Some(n) = bone(name) else { continue };
            let now = turn_of(&crate::vrm::world_matrices(file, l)[n]);
            let by = Quat::from_rotation_y((p.twist * share * k).to_radians()) * Quat::from_rotation_x((p.lean * share * k).to_radians());
            l[n] = (l[n] * now.inverse() * by * now).normalize();
        }
        for (from, to, way) in [("rightUpperArm", "rightLowerArm", 0), ("rightLowerArm", "rightHand", 1), ("leftUpperArm", "leftLowerArm", 3), ("leftLowerArm", "leftHand", 4)] {
            let (Some(a), Some(b)) = (bone(from), bone(to)) else { continue };
            let world = crate::vrm::world_matrices(file, l);
            let points = (world[b].w_axis - world[a].w_axis).truncate().normalize_or(Vec3::X);
            let now = turn_of(&world[a]);
            let by = Quat::IDENTITY.slerp(Quat::from_rotation_arc(points, p.ways[way].normalize()), k);
            l[a] = (l[a] * now.inverse() * by * now).normalize();
        }
        if let (Some(arm), Some(hand)) = (bone("rightLowerArm"), bone("rightHand")) {
            // the hand closed round the grip: the blade out of the thumb's side (+z at rest), the knuckles on along the arm
            let world = crate::vrm::world_matrices(file, l);
            let along = (world[hand].w_axis - world[arm].w_axis).truncate().normalize_or(Vec3::Z);
            let blade = p.ways[2].normalize();
            let knuckles = (along - blade * along.dot(blade)).normalize_or(blade.any_orthonormal_vector());
            let was = turn_of(&rest_world[hand]);
            let want = Quat::from_mat3(&Mat3::from_cols(-knuckles, blade.cross(-knuckles), blade)) * was;
            let now = turn_of(&world[hand]);
            let to = l[hand] * now.inverse() * want;
            l[hand] = l[hand].slerp(to.normalize(), k);
        }
        if let Some((n, was)) = head {
            let now = turn_of(&crate::vrm::world_matrices(file, l)[n]);
            l[n] = (l[n] * now.inverse() * now.slerp(was, 0.75)).normalize();
        }
    }
}

fn smooth(k: f32) -> f32 {
    let k = k.clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blows_follow_on_and_each_lands_once() {
        let mut s = Swing::default();
        s.ask();
        let (mut hits, mut t) = (Vec::new(), 0.0);
        while s.under_way() && t < 5.0 {
            s.step(1.0 / 60.0);
            if t < 0.8 {
                s.ask();
            }
            hits.extend(s.landed());
            t += 1.0 / 60.0;
        }
        assert_eq!(hits, vec![0, 1, 2], "after {t} s");
        // and let go, the pose fades out
        (0..30).for_each(|_| s.step(1.0 / 60.0));
        assert_eq!(s.weight, 0.0);
    }

    #[test]
    fn every_way_can_be_pointed() {
        for p in POSES.iter().flatten() {
            assert!(p.ways.iter().all(|w| w.length() > 0.8), "{p:?}");
            // (a blade straight along the arm leaves the hand no way to close round it)
            assert!(p.ways[2].normalize().dot(p.ways[1].normalize()).abs() < 0.995, "{p:?}");
        }
    }
}
