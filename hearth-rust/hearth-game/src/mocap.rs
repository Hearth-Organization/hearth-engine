//! Markerless motion capture from a webcam: a body tracker's landmarks (MediaPipe Pose's 33 points, or any tracker
//! giving the same joints) turned into a humanoid's bone turns, and face landmarks into face shapes (blinks, the
//! mouth open, a smile). The tracking itself runs in a tracker app or helper (XR Animator, MediaPipe) that sends
//! landmarks here or VMC to `vmc::LiveLink`; this is the solving half, the same for any source.
//!
//! Landmarks are in glTF's space: y up, the person facing +z, their left toward +x (`from_mediapipe` turns
//! MediaPipe's world landmarks round: its y is down and z away from the camera).

use glam::{Quat, Vec3};
use hearth_assets::ModelFile;

/// MediaPipe Pose's landmark numbers for the joints used here.
pub mod mp {
    pub const NOSE: usize = 0;
    pub const LEFT_SHOULDER: usize = 11;
    pub const RIGHT_SHOULDER: usize = 12;
    pub const LEFT_ELBOW: usize = 13;
    pub const RIGHT_ELBOW: usize = 14;
    pub const LEFT_WRIST: usize = 15;
    pub const RIGHT_WRIST: usize = 16;
    pub const LEFT_HIP: usize = 23;
    pub const RIGHT_HIP: usize = 24;
    pub const LEFT_KNEE: usize = 25;
    pub const RIGHT_KNEE: usize = 26;
    pub const LEFT_ANKLE: usize = 27;
    pub const RIGHT_ANKLE: usize = 28;
}

/// MediaPipe's world landmarks (metres; y down, z away from the camera) in glTF's space.
pub fn from_mediapipe(points: &[[f32; 3]]) -> Vec<Vec3> {
    points.iter().map(|p| Vec3::new(p[0], -p[1], -p[2])).collect()
}

/// Which landmarks aim which bone: (bone, from landmark, to landmark).
const AIMS: [(&str, usize, usize); 8] = [
    ("leftUpperArm", mp::LEFT_SHOULDER, mp::LEFT_ELBOW),
    ("leftLowerArm", mp::LEFT_ELBOW, mp::LEFT_WRIST),
    ("rightUpperArm", mp::RIGHT_SHOULDER, mp::RIGHT_ELBOW),
    ("rightLowerArm", mp::RIGHT_ELBOW, mp::RIGHT_WRIST),
    ("leftUpperLeg", mp::LEFT_HIP, mp::LEFT_KNEE),
    ("leftLowerLeg", mp::LEFT_KNEE, mp::LEFT_ANKLE),
    ("rightUpperLeg", mp::RIGHT_HIP, mp::RIGHT_KNEE),
    ("rightLowerLeg", mp::RIGHT_KNEE, mp::RIGHT_ANKLE),
];

/// The character's bones turned to match the landmarks: its local turns (starting from `rest`), the body turned to
/// face where the shoulders and hips face, the spine leaning as the person does, each limb aimed along its
/// landmarks. Landmarks it needs but doesn't have leave those bones at rest.
pub fn solve_body(file: &ModelFile, rest: &[Quat], lm: &[Vec3]) -> Vec<Quat> {
    let mut locals = rest.to_vec();
    let node = |n: &str| file.humanoid.iter().find(|(k, _)| k == n).map(|(_, i)| *i);
    let parents = crate::vrm::parents(file);
    let get = |i: usize| lm.get(i).copied().filter(|p| p.is_finite());
    // The whole body's turn: the hips' left-to-right and the trunk's up.
    if let (Some(hips), Some(lh), Some(rh), Some(ls), Some(rs)) = (node("hips"), get(mp::LEFT_HIP), get(mp::RIGHT_HIP), get(mp::LEFT_SHOULDER), get(mp::RIGHT_SHOULDER)) {
        let across = (lh - rh).normalize_or(Vec3::X);
        let up = ((ls + rs) * 0.5 - (lh + rh) * 0.5).normalize_or(Vec3::Y);
        let frame = |x: Vec3, y: Vec3| {
            let z = x.cross(y).normalize_or(Vec3::Z);
            Quat::from_mat3(&glam::Mat3::from_cols(x, z.cross(x).normalize_or(Vec3::Y), z))
        };
        let world = crate::vrm::world_matrices(file, rest);
        let rest_rot = world[hips].to_scale_rotation_translation().1;
        let turn = frame(across, up) * frame(Vec3::X, Vec3::Y).inverse();
        let parent_rot = parents[hips].map(|p| world[p].to_scale_rotation_translation().1).unwrap_or(Quat::IDENTITY);
        locals[hips] = (parent_rot.inverse() * turn * rest_rot).normalize();
    }
    // Each limb aimed, parents first (the order of `AIMS`).
    for (bone, a, b) in AIMS {
        let (Some(n), Some(pa), Some(pb)) = (node(bone), get(a), get(b)) else { continue };
        let child = file.nodes[n].children.first().copied();
        let Some(c) = child else { continue };
        let world = crate::vrm::world_matrices(file, &locals);
        let here = world[n].w_axis.truncate();
        let now = (world[c].w_axis.truncate() - here).normalize_or(Vec3::NEG_Y);
        let want = (pb - pa).normalize_or(now);
        let turn = Quat::from_rotation_arc(now, want);
        let my_rot = world[n].to_scale_rotation_translation().1;
        let parent_rot = parents[n].map(|p| world[p].to_scale_rotation_translation().1).unwrap_or(Quat::IDENTITY);
        locals[n] = (parent_rot.inverse() * turn * my_rot).normalize();
    }
    locals
}

/// Face landmarks the face shapes are read from (any face tracker's points for these places).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FaceLandmarks {
    pub left_eye: [Vec3; 4],
    pub right_eye: [Vec3; 4],
    /// Each eye: top, bottom, inner corner, outer corner. The mouth: top, bottom, left corner, right corner.
    pub mouth: [Vec3; 4],
}

/// Face shapes from face landmarks, by VRM's names: "blinkLeft", "blinkRight" (how closed each eye is), "aa" (the
/// mouth open), "happy" (its corners raised above its middle).
pub fn solve_face(f: &FaceLandmarks) -> Vec<(String, f32)> {
    let open = |e: &[Vec3; 4]| e[0].distance(e[1]) / e[2].distance(e[3]).max(1e-5);
    let blink = |e: &[Vec3; 4]| 1.0 - ((open(e) - 0.08) / (0.28 - 0.08)).clamp(0.0, 1.0);
    let m = &f.mouth;
    let width = m[2].distance(m[3]).max(1e-5);
    let aa = ((m[0].distance(m[1]) / width - 0.05) / 0.5).clamp(0.0, 1.0);
    let middle = (m[0].y + m[1].y) * 0.5;
    let corners = (m[2].y + m[3].y) * 0.5;
    let happy = ((corners - middle) / width * 4.0).clamp(0.0, 1.0);
    vec![("blinkLeft".into(), blink(&f.left_eye)), ("blinkRight".into(), blink(&f.right_eye)), ("aa".into(), aa), ("happy".into(), happy)]
}
