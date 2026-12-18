//! Better retargeting: chains, IK for differing proportions and planted feet (`hearth_game::retarget_chains`).

use glam::{Quat, Vec3};
use hearth_game::retarget::{Bvh, Motion, CMU_TO_VRM};
use hearth_game::retarget_chains::{ChainMap, ChainRetarget};

/// A small motion-capture file in CMU's names (centimetres, y up, facing +z): a T-pose, then crouching with the
/// knees bent, the hips drifting side to side a little (the feet drift with them in the recording).
fn crouch_bvh() -> String {
    let mut s = String::from("HIERARCHY\nROOT Hips\n{\nOFFSET 0 0 0\nCHANNELS 6 Xposition Yposition Zposition Zrotation Xrotation Yrotation\n");
    let joint = |name: &str, off: [f32; 3], inner: &str| format!("JOINT {name}\n{{\nOFFSET {} {} {}\nCHANNELS 3 Zrotation Xrotation Yrotation\n{inner}}}\n", off[0], off[1], off[2]);
    let end = |off: [f32; 3]| format!("End Site\n{{\nOFFSET {} {} {}\n}}\n", off[0], off[1], off[2]);
    let arm = |side: &str, x: f32| joint(&format!("{side}Shoulder"), [4.0 * x, 10.0, 0.0], &joint(&format!("{side}Arm"), [14.0 * x, 0.0, 0.0], &joint(&format!("{side}ForeArm"), [28.0 * x, 0.0, 0.0], &joint(&format!("{side}Hand"), [24.0 * x, 0.0, 0.0], &end([8.0 * x, 0.0, 0.0])))));
    let leg = |side: &str, x: f32| joint(&format!("{side}UpLeg"), [9.0 * x, -5.0, 0.0], &joint(&format!("{side}Leg"), [0.0, -44.0, 0.0], &joint(&format!("{side}Foot"), [0.0, -42.0, 0.0], &joint(&format!("{side}ToeBase"), [0.0, -6.0, 12.0], &end([0.0, 0.0, 6.0])))));
    let head = joint("Neck", [0.0, 12.0, 0.0], &joint("Head", [0.0, 8.0, 0.0], &end([0.0, 15.0, 0.0])));
    let spine = joint("LowerBack", [0.0, 10.0, 0.0], &joint("Spine", [0.0, 15.0, 0.0], &joint("Spine1", [0.0, 15.0, 0.0], &format!("{head}{}{}", arm("Left", 1.0), arm("Right", -1.0)))));
    s += &spine;
    s += &leg("Left", 1.0);
    s += &leg("Right", -1.0);
    s += "}\n";
    // Joints in file order: Hips, LowerBack, Spine, Spine1, Neck, Head, LeftShoulder, LeftArm, LeftForeArm, LeftHand,
    // RightShoulder.., RightHand, LeftUpLeg, LeftLeg, LeftFoot, LeftToeBase, RightUpLeg.. RightToeBase (21 joints).
    let frames = 61;
    s += &format!("MOTION\nFrames: {frames}\nFrame Time: 0.0333333\n");
    for f in 0..frames {
        let mut v = Vec::new();
        let (crouch, drift) = if f == 0 { (0.0, 0.0) } else { (1.0, 3.0 * (f as f32 / 60.0 * std::f32::consts::TAU).sin()) };
        v.extend([drift, 97.0 - 15.6 * crouch, 0.0, 0.0, 0.0, 0.0]);
        for _ in 0..13 {
            v.extend([0.0, 0.0, 0.0]);
        }
        for _ in 0..2 {
            // up leg forward (x rotation), knee back, foot level
            v.extend([0.0, -35.0 * crouch, 0.0]);
            v.extend([0.0, 70.0 * crouch, 0.0]);
            v.extend([0.0, -35.0 * crouch, 0.0]);
            v.extend([0.0, 0.0, 0.0]);
        }
        s += &v.iter().map(|x| format!("{x:.4}")).collect::<Vec<_>>().join(" ");
        s += "\n";
    }
    s
}

fn girl() -> hearth_assets::ModelFile {
    let ch = hearth_charmaker::make(&hearth_charmaker::Settings::default());
    hearth_assets::from_bytes(&hearth_charmaker::vrm::save(&ch, "retarget test")).unwrap()
}

fn foot(file: &hearth_assets::ModelFile, r: &ChainRetarget, motion: &Motion, t: f32) -> (Vec3, Vec3) {
    let rest: Vec<Quat> = file.nodes.iter().map(|n| n.rotation).collect();
    let mut locals = rest.clone();
    let hips = r.pose(motion, file, t, &rest, &mut locals);
    let world = hearth_game::vrm::world_matrices_moved(file, &locals, hips);
    let node = |n: &str| file.humanoid.iter().find(|(k, _)| k == n).unwrap().1;
    (world[node("leftFoot")].w_axis.truncate(), world[node("leftUpperLeg")].w_axis.truncate())
}

#[test]
fn chains_are_made_checked_and_said_when_they_dont_fit() {
    let motion = Motion::from_bvh(Bvh::parse(&crouch_bvh()).unwrap());
    let file = girl();
    let map = ChainMap::standard(&motion, &file, CMU_TO_VRM);
    let names: Vec<&str> = map.chains.iter().map(|c| c.name.as_str()).collect();
    assert!(names.contains(&"Left leg") && names.contains(&"Right arm") && names.contains(&"Spine"), "{names:?}");
    assert!(map.check(&motion, &file).is_empty(), "{:?}", map.check(&motion, &file));
    let mut broken = map.clone();
    broken.chains[0].source[0] = "Pelvis".into();
    let problems = broken.check(&motion, &file);
    assert!(problems.iter().any(|p| p.contains("Pelvis")), "{problems:?}");
    let rest: Vec<Quat> = file.nodes.iter().map(|n| n.rotation).collect();
    assert!(ChainRetarget::new(&motion, &file, &rest, broken).is_err());
    // Saved and read back as it was.
    let text = serde_json::to_string(&map).unwrap();
    assert_eq!(serde_json::from_str::<ChainMap>(&text).unwrap(), map);
}

#[test]
fn feet_land_where_the_motions_did_scaled_to_her_legs_and_planted_feet_never_slide() {
    let motion = Motion::from_bvh(Bvh::parse(&crouch_bvh()).unwrap());
    let file = girl();
    let rest: Vec<Quat> = file.nodes.iter().map(|n| n.rotation).collect();
    let mut map = ChainMap::standard(&motion, &file, CMU_TO_VRM);
    for c in &mut map.chains {
        c.contacts = false;
    }
    let ik = ChainRetarget::new(&motion, &file, &rest, map.clone()).unwrap();
    // IK: her foot sits from her hip as the motion's did, scaled by her leg's length.
    let (_, src) = motion.pose_at(1.0);
    let (up, ft) = (motion.index("LeftUpLeg").unwrap(), motion.index("LeftFoot").unwrap());
    let (foot_at, hip_at) = foot(&file, &ik, &motion, 1.0);
    let rest_world = hearth_game::vrm::world_matrices(&file, &rest);
    let node = |n: &str| file.humanoid.iter().find(|(k, _)| k == n).unwrap().1;
    let p = |n: &str| rest_world[node(n)].w_axis.truncate();
    let her_leg = p("leftUpperLeg").distance(p("leftLowerLeg")) + p("leftLowerLeg").distance(p("leftFoot"));
    let (_, ref_pos) = motion.pose_at(0.0);
    let its_leg = ref_pos[up].distance(ref_pos[motion.index("LeftLeg").unwrap()]) + ref_pos[motion.index("LeftLeg").unwrap()].distance(ref_pos[ft]);
    let want = ik.base.to_character(src[ft] - src[up]) * (her_leg / its_leg);
    assert!(((foot_at - hip_at) - want).length() < 0.01, "the foot lands where the motion's did, scaled: {:?} vs {want:?}", foot_at - hip_at);

    // Without contacts the foot drifts with the hips; with them it stays planted.
    let spread = |r: &ChainRetarget| {
        let at: Vec<Vec3> = (2..58).map(|f| foot(&file, r, &motion, f as f32 / 30.0).0).collect();
        at.iter().map(|a| a.distance(at[0])).fold(0.0f32, f32::max)
    };
    let sliding = spread(&ik);
    let mut planted_map = map;
    for c in &mut planted_map.chains {
        c.contacts = c.name.ends_with("leg");
    }
    let planted = ChainRetarget::new(&motion, &file, &rest, planted_map).unwrap();
    let still = spread(&planted);
    assert!(sliding > 0.02, "the recorded feet drift: {sliding}");
    assert!(still < 0.005, "planted feet don't slide: {still}");
}
