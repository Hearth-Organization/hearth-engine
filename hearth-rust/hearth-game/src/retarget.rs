//! Motion made for one skeleton played on another: motion capture (BVH, such as Carnegie Mellon's free library) on a
//! humanoid character (a VRM from VRoid Studio or the character maker).
//!
//! Both skeletons are matched in a T-pose (the motion's reference frame, the character's rest pose). Each body part
//! then turns in the world as the motion's part turns from its own T-pose, so differences in bone layout and
//! proportions don't matter; the hips' travel is scaled by the difference in leg length.

use glam::{Quat, Vec3};
use hearth_assets::ModelFile;

/// A BVH motion file: a skeleton and its frames.
pub struct Bvh {
    pub names: Vec<String>,
    pub parents: Vec<Option<usize>>,
    pub offsets: Vec<Vec3>,
    /// Each joint's channels: (index into a frame's numbers, which channel).
    channels: Vec<Vec<(usize, Channel)>>,
    pub frames: Vec<Vec<f32>>,
    pub frame_time: f32,
}

#[derive(Clone, Copy, Debug)]
enum Channel {
    Xpos,
    Ypos,
    Zpos,
    Xrot,
    Yrot,
    Zrot,
}

impl Bvh {
    pub fn parse(text: &str) -> Result<Bvh, String> {
        let mut words = text.split_whitespace().peekable();
        let mut b = Bvh { names: Vec::new(), parents: Vec::new(), offsets: Vec::new(), channels: Vec::new(), frames: Vec::new(), frame_time: 1.0 / 30.0 };
        let mut stack: Vec<Option<usize>> = Vec::new();
        let mut count = 0usize;
        let mut last: Option<usize> = None;
        let mut in_end = false;
        let num = |w: Option<&str>| -> Result<f32, String> { w.ok_or("the file ended early")?.parse::<f32>().map_err(|e| e.to_string()) };
        while let Some(w) = words.next() {
            match w {
                "ROOT" | "JOINT" => {
                    let name = words.next().ok_or("a joint without a name")?.to_string();
                    b.names.push(name);
                    b.parents.push(stack.last().copied().flatten());
                    b.offsets.push(Vec3::ZERO);
                    b.channels.push(Vec::new());
                    last = Some(b.names.len() - 1);
                }
                "End" => {
                    words.next();
                    in_end = true;
                }
                "{" => stack.push(if in_end { None } else { last }),
                "}" => {
                    stack.pop();
                    in_end = false;
                }
                "OFFSET" => {
                    let o = Vec3::new(num(words.next())?, num(words.next())?, num(words.next())?);
                    if !in_end {
                        if let Some(j) = last {
                            b.offsets[j] = o;
                        }
                    }
                }
                "CHANNELS" => {
                    let n: usize = words.next().ok_or("CHANNELS without a count")?.parse().map_err(|_| "a bad channel count")?;
                    let j = last.ok_or("channels before a joint")?;
                    for _ in 0..n {
                        let c = match words.next().unwrap_or("") {
                            "Xposition" => Channel::Xpos,
                            "Yposition" => Channel::Ypos,
                            "Zposition" => Channel::Zpos,
                            "Xrotation" => Channel::Xrot,
                            "Yrotation" => Channel::Yrot,
                            "Zrotation" => Channel::Zrot,
                            other => return Err(format!("unknown channel {other}")),
                        };
                        b.channels[j].push((count, c));
                        count += 1;
                    }
                }
                "MOTION" => break,
                _ => {}
            }
        }
        // Frames: n  /  Frame Time: t  / numbers
        let mut frames = 0usize;
        while let Some(w) = words.next() {
            if w == "Frames:" {
                frames = words.next().and_then(|v| v.parse().ok()).unwrap_or(0);
            } else if w == "Time:" {
                b.frame_time = words.next().and_then(|v| v.parse().ok()).unwrap_or(1.0 / 30.0);
                break;
            }
        }
        let all: Vec<f32> = words.filter_map(|w| w.parse().ok()).collect();
        if count == 0 {
            return Err("no channels".into());
        }
        for f in 0..frames.min(all.len() / count) {
            b.frames.push(all[f * count..(f + 1) * count].to_vec());
        }
        if b.frames.is_empty() {
            return Err("no frames".into());
        }
        Ok(b)
    }

    pub fn duration(&self) -> f32 {
        self.frames.len() as f32 * self.frame_time
    }

    pub fn index(&self, name: &str) -> Option<usize> {
        self.names.iter().position(|n| n == name)
    }

    /// Every joint's turn and place in the world at one frame (whole frames; `pose_at` blends between them).
    fn pose_frame(&self, f: usize) -> (Vec<Quat>, Vec<Vec3>) {
        let data = &self.frames[f.min(self.frames.len() - 1)];
        let n = self.names.len();
        let (mut rot, mut pos) = (vec![Quat::IDENTITY; n], vec![Vec3::ZERO; n]);
        for j in 0..n {
            let mut local = Quat::IDENTITY;
            let mut moved = self.offsets[j];
            // rotations in the order listed, each about the joint's own turned axes
            for &(i, c) in &self.channels[j] {
                let v = data[i];
                match c {
                    Channel::Xpos => moved.x = v,
                    Channel::Ypos => moved.y = v,
                    Channel::Zpos => moved.z = v,
                    Channel::Xrot => local *= Quat::from_rotation_x(v.to_radians()),
                    Channel::Yrot => local *= Quat::from_rotation_y(v.to_radians()),
                    Channel::Zrot => local *= Quat::from_rotation_z(v.to_radians()),
                }
            }
            match self.parents[j] {
                Some(p) => {
                    rot[j] = rot[p] * local;
                    pos[j] = pos[p] + rot[p] * moved;
                }
                None => {
                    rot[j] = local;
                    pos[j] = moved;
                }
            }
        }
        (rot, pos)
    }

    /// The pose `t` seconds in, blended between frames.
    pub fn pose_at(&self, t: f32) -> (Vec<Quat>, Vec<Vec3>) {
        let x = (t / self.frame_time).max(0.0);
        let f = x.floor() as usize;
        let k = x - x.floor();
        let (r0, p0) = self.pose_frame(f);
        if f + 1 >= self.frames.len() || k < 1.0e-4 {
            return (r0, p0);
        }
        let (r1, p1) = self.pose_frame(f + 1);
        (r0.iter().zip(&r1).map(|(a, b)| a.slerp(*b, k)).collect(), p0.iter().zip(&p1).map(|(a, b)| a.lerp(*b, k)).collect())
    }
}

/// A motion that comes with the engine: a relaxed standing pose, 25 frames from the CMU motion capture database (in
/// CMU's joint names; see `assets/stances/README.md`). For trying a character's retargeting before the project has
/// motions of its own.
pub const STANDING_BVH: &str = include_str!("../assets/stances/stand.bvh");

/// A motion to play on a character, from a motion capture file or from a model's animation (Mixamo's FBX, a glTF
/// clip): its skeleton, its reference pose (BVH: the first frame, its T-pose; a model: its rest pose) and its frames.
pub struct Motion {
    pub names: Vec<String>,
    pub parents: Vec<Option<usize>>,
    ref_rot: Vec<Quat>,
    ref_pos: Vec<Vec3>,
    source: Source,
    pub duration: f32,
}

enum Source {
    Bvh(Bvh),
    Clip { nodes: Vec<(Vec3, Quat, Vec3)>, children: Vec<Vec<usize>>, roots: Vec<usize>, clip: hearth_assets::AnimationAsset },
}

impl Motion {
    pub fn from_bvh(bvh: Bvh) -> Motion {
        let (ref_rot, ref_pos) = bvh.pose_frame(0);
        Motion { names: bvh.names.clone(), parents: bvh.parents.clone(), ref_rot, ref_pos, duration: bvh.duration(), source: Source::Bvh(bvh) }
    }

    /// A model's animation (`clip`: its index in the file), its rest pose as the reference.
    pub fn from_clip(file: &ModelFile, clip: usize) -> Option<Motion> {
        let clip = file.animations.get(clip)?.clone();
        let parents = crate::vrm::parents(file);
        let nodes: Vec<(Vec3, Quat, Vec3)> = file.nodes.iter().map(|n| (n.translation, n.rotation, n.scale)).collect();
        let children: Vec<Vec<usize>> = file.nodes.iter().map(|n| n.children.clone()).collect();
        let mut m = Motion {
            names: file.nodes.iter().map(|n| n.name.clone()).collect(),
            parents,
            ref_rot: Vec::new(),
            ref_pos: Vec::new(),
            duration: clip.length,
            source: Source::Clip { nodes, children, roots: file.roots.clone(), clip },
        };
        let (r, p) = m.clip_pose(None);
        m.ref_rot = r;
        m.ref_pos = p;
        Some(m)
    }

    /// A joint by name; Mixamo's prefixes ("mixamorig:") are ignored.
    pub fn index(&self, name: &str) -> Option<usize> {
        self.names.iter().position(|n| n == name || n.rsplit(':').next() == Some(name))
    }

    fn clip_pose(&self, t: Option<f32>) -> (Vec<Quat>, Vec<Vec3>) {
        let Source::Clip { nodes, children, roots, clip } = &self.source else { return (Vec::new(), Vec::new()) };
        let mut local: Vec<(Vec3, Quat, Vec3)> = nodes.clone();
        if let Some(t) = t {
            for c in &clip.channels {
                let Some(l) = local.get_mut(c.node) else { continue };
                let v = hearth_assets::AnimationAsset::sample(c, t);
                match c.property {
                    hearth_assets::Property::Translation => l.0 = Vec3::new(v[0], v[1], v[2]),
                    hearth_assets::Property::Rotation => l.1 = Quat::from_xyzw(v[0], v[1], v[2], v[3]).normalize(),
                    hearth_assets::Property::Scale => l.2 = Vec3::new(v[0], v[1], v[2]),
                }
            }
        }
        let n = local.len();
        let (mut rot, mut pos) = (vec![Quat::IDENTITY; n], vec![Vec3::ZERO; n]);
        let mut todo: Vec<(usize, glam::Mat4)> = roots.iter().map(|&r| (r, glam::Mat4::IDENTITY)).collect();
        while let Some((i, parent)) = todo.pop() {
            let (tr, ro, sc) = local[i];
            let m = parent * glam::Mat4::from_scale_rotation_translation(sc, ro, tr);
            let (_, r, p) = m.to_scale_rotation_translation();
            rot[i] = r;
            pos[i] = p;
            todo.extend(children[i].iter().map(|&c| (c, m)));
        }
        (rot, pos)
    }

    /// Every joint's turn and place in the world `t` seconds in.
    pub fn pose_at(&self, t: f32) -> (Vec<Quat>, Vec<Vec3>) {
        match &self.source {
            Source::Bvh(b) => b.pose_at(t),
            Source::Clip { clip, .. } => self.clip_pose(Some(if clip.length > 0.0 { t.rem_euclid(clip.length) } else { 0.0 })),
        }
    }
}

/// Mixamo's joint names (without their "mixamorig:" prefix) for VRM's humanoid bones, fingers included.
pub const MIXAMO_TO_VRM: &[(&str, &str)] = &[
    ("Hips", "hips"),
    ("Spine", "spine"),
    ("Spine1", "chest"),
    ("Spine2", "upperChest"),
    ("Neck", "neck"),
    ("Head", "head"),
    ("LeftShoulder", "leftShoulder"),
    ("LeftArm", "leftUpperArm"),
    ("LeftForeArm", "leftLowerArm"),
    ("LeftHand", "leftHand"),
    ("RightShoulder", "rightShoulder"),
    ("RightArm", "rightUpperArm"),
    ("RightForeArm", "rightLowerArm"),
    ("RightHand", "rightHand"),
    ("LeftUpLeg", "leftUpperLeg"),
    ("LeftLeg", "leftLowerLeg"),
    ("LeftFoot", "leftFoot"),
    ("LeftToeBase", "leftToes"),
    ("RightUpLeg", "rightUpperLeg"),
    ("RightLeg", "rightLowerLeg"),
    ("RightFoot", "rightFoot"),
    ("RightToeBase", "rightToes"),
    ("LeftHandThumb1", "leftThumbMetacarpal"),
    ("LeftHandThumb2", "leftThumbProximal"),
    ("LeftHandThumb3", "leftThumbDistal"),
    ("LeftHandIndex1", "leftIndexProximal"),
    ("LeftHandIndex2", "leftIndexIntermediate"),
    ("LeftHandIndex3", "leftIndexDistal"),
    ("LeftHandMiddle1", "leftMiddleProximal"),
    ("LeftHandMiddle2", "leftMiddleIntermediate"),
    ("LeftHandMiddle3", "leftMiddleDistal"),
    ("LeftHandRing1", "leftRingProximal"),
    ("LeftHandRing2", "leftRingIntermediate"),
    ("LeftHandRing3", "leftRingDistal"),
    ("LeftHandPinky1", "leftLittleProximal"),
    ("LeftHandPinky2", "leftLittleIntermediate"),
    ("LeftHandPinky3", "leftLittleDistal"),
    ("RightHandThumb1", "rightThumbMetacarpal"),
    ("RightHandThumb2", "rightThumbProximal"),
    ("RightHandThumb3", "rightThumbDistal"),
    ("RightHandIndex1", "rightIndexProximal"),
    ("RightHandIndex2", "rightIndexIntermediate"),
    ("RightHandIndex3", "rightIndexDistal"),
    ("RightHandMiddle1", "rightMiddleProximal"),
    ("RightHandMiddle2", "rightMiddleIntermediate"),
    ("RightHandMiddle3", "rightMiddleDistal"),
    ("RightHandRing1", "rightRingProximal"),
    ("RightHandRing2", "rightRingIntermediate"),
    ("RightHandRing3", "rightRingDistal"),
    ("RightHandPinky1", "rightLittleProximal"),
    ("RightHandPinky2", "rightLittleIntermediate"),
    ("RightHandPinky3", "rightLittleDistal"),
];

/// Tripo's rig (its animated models) for VRM's humanoid bones.
pub const TRIPO_TO_VRM: &[(&str, &str)] = &[
    ("Hip", "hips"),
    ("Waist", "spine"),
    ("Spine01", "chest"),
    ("Spine02", "upperChest"),
    ("NeckTwist01", "neck"),
    ("Head", "head"),
    ("L_Clavicle", "leftShoulder"),
    ("L_Upperarm", "leftUpperArm"),
    ("L_Forearm", "leftLowerArm"),
    ("L_Hand", "leftHand"),
    ("R_Clavicle", "rightShoulder"),
    ("R_Upperarm", "rightUpperArm"),
    ("R_Forearm", "rightLowerArm"),
    ("R_Hand", "rightHand"),
    ("L_Thigh", "leftUpperLeg"),
    ("L_Calf", "leftLowerLeg"),
    ("L_Foot", "leftFoot"),
    ("L_ToeBase", "leftToes"),
    ("R_Thigh", "rightUpperLeg"),
    ("R_Calf", "rightLowerLeg"),
    ("R_Foot", "rightFoot"),
    ("R_ToeBase", "rightToes"),
];

/// The joint names that fit a motion's skeleton: Mixamo's, Tripo's or CMU's.
pub fn names_for(motion: &Motion) -> &'static [(&'static str, &'static str)] {
    let has = |n: &str| motion.index(n).is_some();
    if has("L_Upperarm") {
        TRIPO_TO_VRM
    } else if has("LeftForeArm") && has("Spine2") || motion.names.iter().any(|n| n.starts_with("mixamorig")) {
        MIXAMO_TO_VRM
    } else {
        CMU_TO_VRM
    }
}

/// CMU's (MotionBuilder-friendly) joint names for VRM's humanoid bones.
pub const CMU_TO_VRM: &[(&str, &str)] = &[
    ("Hips", "hips"),
    ("LowerBack", "spine"),
    ("Spine", "chest"),
    ("Spine1", "upperChest"),
    ("Neck", "neck"),
    ("Head", "head"),
    ("LeftShoulder", "leftShoulder"),
    ("LeftArm", "leftUpperArm"),
    ("LeftForeArm", "leftLowerArm"),
    ("LeftHand", "leftHand"),
    ("RightShoulder", "rightShoulder"),
    ("RightArm", "rightUpperArm"),
    ("RightForeArm", "rightLowerArm"),
    ("RightHand", "rightHand"),
    ("LeftUpLeg", "leftUpperLeg"),
    ("LeftLeg", "leftLowerLeg"),
    ("LeftFoot", "leftFoot"),
    ("LeftToeBase", "leftToes"),
    ("RightUpLeg", "rightUpperLeg"),
    ("RightLeg", "rightLowerLeg"),
    ("RightFoot", "rightFoot"),
    ("RightToeBase", "rightToes"),
];

struct Bone {
    /// -1 left arm, 1 right arm (upper arm, forearm, hand), 0 the rest: spread out from the body by `arm_spread`.
    arm: f32,
    src: usize,
    node: usize,
    /// The motion's T-pose turn of this part, and the turn that lines the character's part up with it first.
    src_ref: Quat,
    line_up: Quat,
    rest_world: Quat,
}

/// A motion fitted to one character.
pub struct Retarget {
    bones: Vec<Bone>,
    /// The motion's world turned to the character's (which way is left and up).
    align: Quat,
    hips_node: Option<usize>,
    src_hips: usize,
    src_hips_ref: Vec3,
    tgt_hips_rest: Vec3,
    scale: f32,
    /// The whole character turned round the model's up axis (which way it faces and walks).
    yaw: Quat,
    /// How far the arms are held out from the body (radians): anime builds and loose clothes are wider than the
    /// person who was recorded, and arms that hang as close as theirs sink into the body.
    pub arm_spread: f32,
    /// Rest rotations and every node's rest turn in the model.
    rest_world: Vec<Quat>,
    order: Vec<usize>,
    parent: Vec<Option<usize>>,
}

impl Retarget {
    /// `names`: the motion's joint name for each humanoid bone (`CMU_TO_VRM` for Carnegie Mellon's), matched in the
    /// motion's first frame (its T-pose) and the character's rest pose (`rest`: local rotations).
    pub fn new(bvh: &Motion, file: &ModelFile, rest: &[Quat], names: &[(&str, &str)]) -> Result<Retarget, String> {
        let parent = crate::vrm::parents(file);
        let world = crate::vrm::world_matrices(file, rest);
        let rest_world: Vec<Quat> = world.iter().map(|m| m.to_scale_rotation_translation().1).collect();
        let pos: Vec<Vec3> = world.iter().map(|m| m.w_axis.truncate()).collect();
        let node_of = |bone: &str| file.humanoid.iter().find(|(n, _)| n == bone).map(|&(_, i)| i);
        let (src_rot, src_pos) = (bvh.ref_rot.clone(), bvh.ref_pos.clone());
        let src_of = |bone: &str| names.iter().find(|(_, v)| *v == bone).and_then(|(s, _)| bvh.index(s));
        let src_hips = src_of("hips").ok_or("the motion has no hips")?;
        // which way is left and up in each: from the legs (left hip minus right hip), level
        let (sl, sr) = (src_of("leftUpperLeg").ok_or("the motion has no left upper leg")?, src_of("rightUpperLeg").ok_or("no right upper leg")?);
        let (tl, tr) = (node_of("leftUpperLeg").ok_or("the character has no leftUpperLeg")?, node_of("rightUpperLeg").ok_or("no rightUpperLeg")?);
        let flat = |v: Vec3| Vec3::new(v.x, 0.0, v.z).normalize_or(Vec3::X);
        let align = Quat::from_rotation_arc(flat(src_pos[sl] - src_pos[sr]), flat(pos[tl] - pos[tr]));
        let hips_node = node_of("hips");
        let tgt_hips_rest = hips_node.map(|h| pos[h]).unwrap_or(Vec3::ZERO);
        // leg length: hips to foot
        let src_leg = (src_pos[src_hips] - src_pos[src_of("leftFoot").unwrap_or(src_hips)]).length().max(1.0e-3);
        let tgt_leg = node_of("leftFoot").map(|f| (tgt_hips_rest - pos[f]).length()).unwrap_or(1.0).max(1.0e-3);
        let mut bones = Vec::new();
        for &(sname, vname) in names {
            let (Some(src), Some(node)) = (bvh.index(sname), node_of(vname)) else { continue };
            // the part's direction toward its next mapped child, in each T-pose
            let below = |c: usize| {
                let mut p = bvh.parents[c];
                for _ in 0..4 {
                    match p {
                        Some(q) if q == src => return true,
                        Some(q) => p = bvh.parents[q],
                        None => return false,
                    }
                }
                false
            };
            let next = names.iter().skip_while(|(s, _)| *s != sname).skip(1).find(|(s, _)| bvh.index(s).is_some_and(below));
            let line_up = match next.and_then(|(s, v)| Some((bvh.index(s)?, node_of(v)?))) {
                Some((sc, tc)) => {
                    let sd = align * (src_pos[sc] - src_pos[src]).normalize_or(Vec3::Y);
                    let td = (pos[tc] - pos[node]).normalize_or(Vec3::Y);
                    Quat::from_rotation_arc(td, sd)
                }
                // nothing below it in the map (a hand without fingers, the head, the toes): as its parent part is lined up
                None => {
                    let up = bvh.parents[src];
                    let mut found = Quat::IDENTITY;
                    let mut p = up;
                    for _ in 0..4 {
                        let Some(q) = p else { break };
                        if let Some(b) = bones.iter().find(|b: &&Bone| b.src == q) {
                            found = b.line_up;
                            break;
                        }
                        p = bvh.parents[q];
                    }
                    found
                }
            };
            let arm = if ["leftUpperArm", "leftLowerArm", "leftHand"].contains(&vname) {
                -1.0
            } else if ["rightUpperArm", "rightLowerArm", "rightHand"].contains(&vname) {
                1.0
            } else {
                0.0
            };
            bones.push(Bone { arm, src, node, src_ref: src_rot[src], line_up, rest_world: rest_world[node] });
        }
        // the nodes from the roots down, so parents are worked out first
        let mut order = Vec::new();
        let mut todo: Vec<usize> = file.roots.clone();
        while let Some(n) = todo.pop() {
            order.push(n);
            todo.extend(file.nodes[n].children.iter().rev().copied());
        }
        Ok(Retarget { bones, align, hips_node, src_hips, src_hips_ref: src_pos[src_hips], tgt_hips_rest, scale: tgt_leg / src_leg, yaw: Quat::IDENTITY, arm_spread: 0.2, rest_world, order, parent })
    }

    /// A direction in the motion's world as the character's model sees it (lined up, turned with `turn`).
    pub fn to_character(&self, v: Vec3) -> Vec3 {
        self.yaw * (self.align * v)
    }

    /// The character's leg length over the motion's (how far the hips travel for the motion's metre).
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// Turns the whole motion round the up axis (radians): which way the character faces and walks.
    pub fn turn(&mut self, yaw: f32) {
        self.yaw = Quat::from_rotation_y(yaw);
    }

    /// The character's pose `t` seconds into the motion: its local rotations in `locals` (starting from `rest`), and
    /// the hips' place in the model (for `vrm::world_matrices_moved`).
    pub fn pose(&self, bvh: &Motion, t: f32, rest: &[Quat], locals: &mut [Quat]) -> Option<(usize, Vec3)> {
        let (src_rot, src_pos) = bvh.pose_at(t);
        let mut want = vec![None; locals.len()];
        // which way the body faces (the hips' turn from the T-pose, level): the arms spread round it
        let body = self.bones.iter().find(|b| b.src == self.src_hips).map(|b| self.align * (src_rot[b.src] * b.src_ref.inverse()) * self.align.inverse()).unwrap_or(Quat::IDENTITY);
        let fwd = body * Vec3::Z;
        let fwd = Vec3::new(fwd.x, 0.0, fwd.z).normalize_or(Vec3::Z);
        for b in &self.bones {
            let turn = self.align * (src_rot[b.src] * b.src_ref.inverse()) * self.align.inverse();
            let mut w = turn * b.line_up * b.rest_world;
            if b.arm != 0.0 {
                // out from the body (the model faces +Z, its left is +X): a hanging left arm turns toward +X
                w = Quat::from_axis_angle(fwd, -b.arm * self.arm_spread) * w;
            }
            want[b.node] = Some(self.yaw * w);
        }
        let mut world = vec![Quat::IDENTITY; locals.len()];
        for &n in &self.order {
            let pw = self.parent[n].map(|p| world[p]).unwrap_or(Quat::IDENTITY);
            match want[n] {
                Some(w) => {
                    locals[n] = (pw.inverse() * w).normalize();
                    world[n] = w;
                }
                None => {
                    locals[n] = rest[n];
                    world[n] = pw * rest[n];
                }
            }
        }
        let _ = &self.rest_world;
        self.hips_node.map(|h| (h, self.yaw * (self.tgt_hips_rest + self.align * (src_pos[self.src_hips] - self.src_hips_ref) * self.scale)))
    }
}

/// Fingers gently curled, as a relaxed hand holds them (VRM's finger bones; the rest pose has them straight).
pub fn relax_hands(file: &ModelFile, rest: &[Quat], locals: &mut [Quat]) {
    let world = crate::vrm::world_matrices(file, rest);
    for (name, node) in &file.humanoid {
        let left = name.starts_with("left");
        let finger = ["Index", "Middle", "Ring", "Little"].iter().any(|f| name.contains(f));
        let thumb = name.contains("Thumb");
        if !(finger || thumb) {
            continue;
        }
        // (a hand at rest closes more toward the little finger, and most at the middle joints)
        let own = if name.contains("Index") { 0.62 } else if name.contains("Middle") { 0.92 } else if name.contains("Ring") { 1.16 } else { 1.38 };
        let amount = if thumb { 0.12 } else if name.ends_with("Proximal") { 0.24 * own } else if name.ends_with("Intermediate") { 0.34 * own } else { 0.20 * own };
        // curl toward the palm: round the model's front-to-back axis, down on either side
        let axis = Vec3::Z;
        let curl = Quat::from_axis_angle(axis, if left { -amount } else { amount });
        let rw = world[*node].to_scale_rotation_translation().1;
        locals[*node] = rest[*node] * (rw.inverse() * curl * rw);
    }
}
