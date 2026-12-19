//! Mesh to rigged character (UE 5.8's mesh to MetaHuman body, our own way): any standing humanoid model without a
//! skeleton (Tripo3D or Hearth Forge models, a sculpt) gets the engine's humanoid skeleton (VRM bone names) placed
//! inside it and its skin weights painted, so it walks in crowds, wears cloth, takes retargeted motion and full-body
//! IK like a character made in the character maker.
//!
//! The model should stand upright (glTF's y up, facing +z) in a T- or A-pose. The body is read in slices from the
//! feet up: where the legs join (the crotch), where the arms leave the body, the neck (the narrowest place above the
//! shoulders), the hands and feet (the furthest points out and down). Each vertex is then bound to the nearest bones
//! on its own side, more to the nearer.
//!
//! Clothing that hides where the legs meet (a long skirt, dress or coat) closes the gap between the legs right down
//! near the floor, which would put the hips at its hem. That's noticed (`legs_hidden`), and the hips and the tops of
//! the legs are then placed by the character maker's skeleton proportions instead (said in the rigged model's notes).

use glam::{Mat4, Vec3};
use hearth_assets::{MeshAsset, ModelFile, NodeAsset, SkinAsset};

/// Where the joints went (glTF space, metres), by VRM name: for checking and drawing.
pub type Joints = Vec<(&'static str, Vec3)>;

/// The humanoid's bones: (name, parent).
const BONES: [(&str, Option<&str>); 20] = [
    ("hips", None),
    ("spine", Some("hips")),
    ("chest", Some("spine")),
    ("upperChest", Some("chest")),
    ("neck", Some("upperChest")),
    ("head", Some("neck")),
    ("leftUpperArm", Some("upperChest")),
    ("leftLowerArm", Some("leftUpperArm")),
    ("leftHand", Some("leftLowerArm")),
    ("rightUpperArm", Some("upperChest")),
    ("rightLowerArm", Some("rightUpperArm")),
    ("rightHand", Some("rightLowerArm")),
    ("leftUpperLeg", Some("hips")),
    ("leftLowerLeg", Some("leftUpperLeg")),
    ("leftFoot", Some("leftLowerLeg")),
    ("leftToes", Some("leftFoot")),
    ("rightUpperLeg", Some("hips")),
    ("rightLowerLeg", Some("rightUpperLeg")),
    ("rightFoot", Some("rightLowerLeg")),
    ("rightToes", Some("rightFoot")),
];

/// Every node's place in the model at rest (glTF's space).
fn rest_globals(file: &ModelFile) -> Vec<Mat4> {
    let rest: Vec<glam::Quat> = file.nodes.iter().map(|n| n.rotation).collect();
    crate::vrm::world_matrices(file, &rest)
}

/// Every vertex of the model in the model's space (glTF's).
fn all_points(file: &ModelFile) -> Vec<Vec3> {
    let globals = rest_globals(file);
    let mut out = Vec::new();
    for (n, node) in file.nodes.iter().enumerate() {
        let Some(mesh) = node.mesh.and_then(|m| file.meshes.get(m)) else { continue };
        for (part, _) in &mesh.parts {
            out.extend(part.vertices.iter().map(|v| globals[n].transform_point3(Vec3::from(v.pos))));
        }
    }
    out
}

/// Finds the joints of a standing humanoid from its points. Says in plain words why when it can't.
pub fn find_joints(points: &[Vec3]) -> Result<Joints, String> {
    if points.len() < 50 {
        return Err("the model has too few corners to find a body in (at least 50)".into());
    }
    let (lo, hi) = points.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(a, b), p| (a.min(*p), b.max(*p)));
    let h = hi.y - lo.y;
    if h <= 0.0 || (hi.x - lo.x) > h * 2.5 {
        return Err("the model doesn't stand upright (it's wider than it is tall); turn it to stand on its feet".into());
    }
    let mut xs: Vec<f32> = points.iter().map(|p| p.x).collect();
    xs.sort_by(f32::total_cmp);
    let cx = xs[xs.len() / 2];
    let band = h / 40.0;
    let slice = |t: f32| -> Vec<Vec3> { points.iter().filter(|p| (p.y - (lo.y + t * h)).abs() <= band).copied().collect() };
    let hidden = legs_hidden(points);
    // The character maker's skeleton, as shares of its height: where the hips and the tops of the legs go when
    // clothing hides them.
    let maker = hearth_charmaker::Settings::default();
    let sk = hearth_charmaker::skeleton(&maker);
    let share = |b: &str| sk.at(b).y / maker.height;
    let (hips_share, leg_top_share, leg_x_share) = (share("hips"), share("leftUpperLeg"), sk.at("leftUpperLeg").x.abs() / maker.height);
    // The crotch: going up from the shins, the first slice with body right in the middle.
    let mut crotch = 0.47;
    for k in 10..60 {
        let t = k as f32 / 100.0;
        let s = slice(t);
        if s.len() > 3 && s.iter().any(|p| (p.x - cx).abs() < h * 0.012) {
            crotch = t;
            break;
        }
    }
    // Thighs that touch (full anime or muscular builds) fill the middle below the real crotch: never lower than
    // people are built (the legs at least 47% of the height). Hidden by clothing: by the proportions.
    let crotch = if hidden { leg_top_share - 0.02 } else { crotch.max(0.47) };
    let torso_half = |t: f32| {
        // the middle run of the slice: from the centre out to the first gap wider than a twentieth of the height
        let mut d: Vec<f32> = slice(t).iter().map(|p| (p.x - cx).abs()).collect();
        d.sort_by(f32::total_cmp);
        let mut edge = 0.0;
        for x in d {
            if x - edge > h * 0.05 {
                break;
            }
            edge = x;
        }
        edge
    };
    let chest_t = crotch + (1.0 - crotch) * 0.3;
    let mut neck_t = crotch + (1.0 - crotch) * 0.62;
    let mut narrow = f32::MAX;
    for k in 0..30 {
        let t = crotch + (1.0 - crotch) * (0.55 + 0.012 * k as f32);
        let w = torso_half(t);
        if w > 0.0 && w < narrow {
            narrow = w;
            neck_t = t;
        }
    }
    let shoulder_t = neck_t - (1.0 - crotch) * 0.06;
    let torso_w = torso_half(chest_t).max(h * 0.06);
    let zs: Vec<f32> = slice(chest_t).iter().filter(|p| (p.x - cx).abs() <= torso_w).map(|p| p.z).collect();
    let cz = if zs.is_empty() { (lo.z + hi.z) * 0.5 } else { zs.iter().sum::<f32>() / zs.len() as f32 };
    let at = |t: f32| lo.y + t * h;
    let side = |s: f32| move |p: &&Vec3| (p.x - cx) * s > 0.0;
    let mut joints: Joints = Vec::new();
    let hips = Vec3::new(cx, at(if hidden { hips_share } else { crotch + 0.04 }), cz);
    joints.push(("hips", hips));
    let sh_y = at(shoulder_t);
    joints.push(("spine", hips.lerp(Vec3::new(cx, sh_y, cz), 0.3)));
    joints.push(("chest", hips.lerp(Vec3::new(cx, sh_y, cz), 0.6)));
    joints.push(("upperChest", hips.lerp(Vec3::new(cx, sh_y, cz), 0.85)));
    let neck = Vec3::new(cx, at(neck_t), cz);
    joints.push(("neck", neck));
    joints.push(("head", neck.lerp(Vec3::new(cx, hi.y, cz), 0.3)));
    for (name, s) in [("left", 1.0f32), ("right", -1.0)] {
        // The arm: from the shoulder to the furthest point out on this side above the crotch.
        let upper: Vec<Vec3> = points.iter().filter(side(s)).filter(|p| p.y > at(crotch + (1.0 - crotch) * 0.25)).copied().collect();
        let tip = upper.iter().copied().max_by(|a, b| ((a.x - cx) * s).total_cmp(&((b.x - cx) * s))).unwrap_or(Vec3::new(cx + s * h * 0.4, sh_y, cz));
        let root_x = cx + s * (torso_w * 0.85 + h * 0.01);
        let near_root: Vec<&Vec3> = upper.iter().filter(|p| ((p.x - root_x) * s) > 0.0 && ((p.x - root_x) * s) < h * 0.05).collect();
        let root_y = if near_root.is_empty() { sh_y } else { near_root.iter().map(|p| p.y).sum::<f32>() / near_root.len() as f32 };
        let shoulder = Vec3::new(root_x, root_y.max(sh_y - h * 0.05).min(sh_y + h * 0.03), cz);
        let wrist = shoulder.lerp(tip, 0.8);
        joints.push(leak(name, "UpperArm", shoulder));
        joints.push(leak(name, "LowerArm", shoulder.lerp(wrist, 0.5)));
        joints.push(leak(name, "Hand", wrist));
        // The leg: the leg's middle just below the crotch, the ankle above the lowest points on this side.
        let thigh: Vec<Vec3> = slice(crotch - 0.05).into_iter().filter(|p| (p.x - cx) * s > 0.0).collect();
        // (under a skirt the slice is the skirt's: the legs go where the proportions put them)
        let lx = if hidden { cx + s * h * leg_x_share } else if thigh.is_empty() { cx + s * h * 0.06 } else { thigh.iter().map(|p| p.x).sum::<f32>() / thigh.len() as f32 };
        let ankle_pts: Vec<Vec3> = slice(0.05).into_iter().filter(|p| (p.x - cx) * s > 0.0).collect();
        let (ax, az) = if ankle_pts.is_empty() { (lx, cz) } else { (ankle_pts.iter().map(|p| p.x).sum::<f32>() / ankle_pts.len() as f32, ankle_pts.iter().map(|p| p.z).sum::<f32>() / ankle_pts.len() as f32) };
        let upper_leg = Vec3::new(lx, at(if hidden { leg_top_share } else { crotch + 0.02 }), cz);
        let ankle = Vec3::new(ax, at(0.045), az);
        let toe = points.iter().filter(side(s)).filter(|p| p.y < at(0.06)).map(|p| p.z).fold(f32::MIN, f32::max);
        joints.push(leak(name, "UpperLeg", upper_leg));
        joints.push(leak(name, "LowerLeg", upper_leg.lerp(ankle, 0.5) + Vec3::Z * h * 0.01));
        joints.push(leak(name, "Foot", ankle));
        joints.push(leak(name, "Toes", Vec3::new(ax, at(0.015), if toe > az { az + (toe - az) * 0.7 } else { az + h * 0.06 })));
    }
    Ok(joints)
}

/// Whether clothing hides where the legs meet: the middle between the legs is filled (body right in the middle,
/// front or back) from low down (below a third of the height, where people's legs are always apart) all the way up
/// to where the crotch can be. A long skirt, dress or coat does that; bare legs, trousers and touching thighs don't.
pub fn legs_hidden(points: &[Vec3]) -> bool {
    if points.len() < 50 {
        return false;
    }
    let (lo, hi) = points.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(a, b), p| (a.min(*p), b.max(*p)));
    let h = hi.y - lo.y;
    if h <= 0.0 {
        return false;
    }
    let mut xs: Vec<f32> = points.iter().map(|p| p.x).collect();
    xs.sort_by(f32::total_cmp);
    let cx = xs[xs.len() / 2];
    let band = h / 40.0;
    let filled = |t: f32| {
        let y = lo.y + t * h;
        points.iter().any(|p| (p.y - y).abs() <= band && (p.x - cx).abs() < h * 0.012)
    };
    let Some(first) = (10..60).map(|k| k as f32 / 100.0).find(|t| filled(*t)) else { return false };
    if first >= 0.33 {
        return false;
    }
    // filled most of the way up from there to 45% (a thing between the feet alone doesn't count)
    let steps: Vec<f32> = (0..=20).map(|k| first + (0.45 - first) * k as f32 / 20.0).collect();
    steps.iter().filter(|t| filled(**t)).count() * 5 >= steps.len() * 4
}

/// The static name for a side and part ("left" + "Hand" is "leftHand").
fn leak(side: &str, part: &str, p: Vec3) -> (&'static str, Vec3) {
    let name = BONES.iter().map(|b| b.0).find(|n| n.len() == side.len() + part.len() && n.starts_with(side) && n.ends_with(part)).unwrap_or("hips");
    (name, p)
}

/// The model with the humanoid skeleton put in and every mesh part skinned to it: one "Body" node holding all
/// the parts (placed as they were), the bones as new nodes, a skin, and the `humanoid` map. Gives the joints too.
pub fn auto_rig(file: &ModelFile) -> Result<(ModelFile, Joints), String> {
    if !file.skins.is_empty() {
        return Err("the model already has a skeleton; use it as it is".into());
    }
    let points = all_points(file);
    let joints = find_joints(&points)?;
    let pos = |n: &str| joints.iter().find(|(k, _)| *k == n).map(|(_, p)| *p);
    let globals = rest_globals(file);
    let mut out = ModelFile { materials: file.materials.clone(), images: file.images.clone(), ..ModelFile::default() };
    // One mesh with every part, moved to where it was in the model.
    let mut body = MeshAsset { name: "Body".into(), parts: Vec::new(), morphs: Vec::new() };
    for (n, node) in file.nodes.iter().enumerate() {
        let Some(mesh) = node.mesh.and_then(|m| file.meshes.get(m)) else { continue };
        let normal = globals[n].inverse().transpose();
        for (part, material) in &mesh.parts {
            let mut p = part.clone();
            for v in &mut p.vertices {
                v.pos = globals[n].transform_point3(Vec3::from(v.pos)).to_array();
                v.normal = normal.transform_vector3(Vec3::from(v.normal)).normalize_or(Vec3::Y).to_array();
            }
            body.parts.push((p, *material));
            body.morphs.push(Vec::new());
        }
    }
    // The bones: node 0 is the body, then the skeleton in `BONES` order (parents first).
    out.nodes.push(NodeAsset { name: "Body".into(), translation: Vec3::ZERO, rotation: glam::Quat::IDENTITY, scale: Vec3::ONE, mesh: Some(0), skin: Some(0), light: None, children: Vec::new() });
    out.roots.push(0);
    let names: Vec<&str> = BONES.iter().map(|b| b.0).filter(|n| pos(n).is_some()).collect();
    let index = |n: &str| names.iter().position(|k| *k == n).map(|i| i + 1);
    for n in &names {
        let parent = BONES.iter().find(|b| b.0 == *n).and_then(|b| b.1);
        let here = pos(n).unwrap_or(Vec3::ZERO);
        let from = parent.and_then(pos).unwrap_or(Vec3::ZERO);
        out.nodes.push(NodeAsset { name: n.to_string(), translation: here - from, rotation: glam::Quat::IDENTITY, scale: Vec3::ONE, mesh: None, skin: None, light: None, children: Vec::new() });
    }
    for n in &names {
        let me = index(n).unwrap_or(0);
        match BONES.iter().find(|b| b.0 == *n).and_then(|b| b.1).and_then(index) {
            Some(p) => out.nodes[p].children.push(me),
            None => out.roots.push(me),
        }
        out.humanoid.push((n.to_string(), me));
    }
    let joints_nodes: Vec<usize> = (1..=names.len()).collect();
    let inverse_bind = names.iter().map(|n| Mat4::from_translation(pos(n).unwrap_or(Vec3::ZERO)).inverse()).collect();
    out.skins.push(SkinAsset { joints: joints_nodes, inverse_bind });
    // Weights: each bone a segment to its (first) child, or on out for an end (hand, head, foot).
    let segs: Vec<(Vec3, Vec3, f32)> = names
        .iter()
        .map(|n| {
            let a = pos(n).unwrap_or(Vec3::ZERO);
            let child = BONES.iter().find(|b| b.1 == Some(*n)).and_then(|b| pos(b.0));
            let b = child.unwrap_or_else(|| a + if n.contains("Hand") { (a - pos(&n.replace("Hand", "LowerArm")).unwrap_or(a)) * 0.6 } else if *n == "head" { Vec3::Y * 0.18 } else { Vec3::Z * 0.08 });
            let side = if n.starts_with("left") { 1.0 } else if n.starts_with("right") { -1.0 } else { 0.0 };
            (a, b, side)
        })
        .collect();
    let cx = pos("hips").map(|p| p.x).unwrap_or(0.0);
    let height = points.iter().map(|p| p.y).fold(f32::MIN, f32::max) - points.iter().map(|p| p.y).fold(f32::MAX, f32::min);
    for (part, _) in &mut body.parts {
        part.joints = Vec::with_capacity(part.vertices.len());
        part.weights = Vec::with_capacity(part.vertices.len());
        for v in &part.vertices {
            let p = Vec3::from(v.pos);
            let mine = (p.x - cx) / height.max(1e-3);
            let mut near: Vec<(usize, f32)> = segs
                .iter()
                .enumerate()
                .filter(|(_, s)| s.2 == 0.0 || s.2 * mine > -0.01)
                .map(|(k, &(a, b, _))| {
                    let ab = b - a;
                    let t = ((p - a).dot(ab) / ab.length_squared().max(1e-9)).clamp(0.0, 1.0);
                    (k, p.distance(a + ab * t))
                })
                .collect();
            near.sort_by(|a, b| a.1.total_cmp(&b.1));
            near.truncate(3);
            let w: Vec<f32> = near.iter().map(|(_, d)| 1.0 / (d / (height * 0.02) + 0.05).powi(4)).collect();
            let total: f32 = w.iter().sum::<f32>().max(1e-9);
            let mut j = [0u8; 4];
            let mut ww = [0.0f32; 4];
            for (k, ((bone, _), wk)) in near.iter().zip(&w).enumerate() {
                j[k] = *bone as u8;
                ww[k] = wk / total;
            }
            part.joints.push(j);
            part.weights.push(ww);
        }
    }
    out.meshes.push(body);
    out.notes.push(format!("rigged automatically: {} bones placed by the body's shape", names.len()));
    if legs_hidden(&points) {
        out.notes.push("clothing hides where the legs meet (a long skirt, dress or coat), so the hips and the tops of the legs were placed by usual proportions: check them, or rig the body before dressing it".into());
    }
    Ok((out, joints))
}
