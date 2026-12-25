//! Monster people on the same body as everyone else (the owner, Dec 24, 2026: the ones in human form "needs to be able to
//! equip armor ect and could use parts of the base animie body"): what makes one a monster (its head, horns, tail,
//! spines, claws) is a small model of its own, each piece riding one bone, so the body under it stays the base's and
//! every piece of armour, clothing and weapon made for people fits it too.
//!
//! The model (a .glb): each node is named for the bone it rides (`head`, `hips`, `leftHand`…, a VRM's names, anything
//! after a `.` or `_` left out), its points where they belong on the base standing in its rest pose, metres, y up,
//! facing +z. A node named `head…` takes the place of the base's own face and hair; `headAdd…` is ears or horns on the
//! base's own face. `headFace…` goes on the base's own face too, and `headOwn…` in place of it, but both are fitted to that
//! face (its box, `FACE_BOX`), so tusks sit at the mouth and ears where its ears are on any base. A node named `body…` is a monster's whole body in one piece, for one that isn't built like a person (the owner, Dec 24:
//! "They just need to share the human part not the entire body"): it bends smoothly with every bone it's near, and nothing of
//! the base's own body is left under it (as with `.bones`). A part whose material is
//! called `Skin` has the base's own skin, whatever colour that's given; `Fine` is too small for an ink line. A head bigger than a person's says how much roomier its helmets are cut: `head_Orc.helm128` (1.28).

use crate::hair_parts::rest_world;
use glam::{Mat4, Quat, Vec3};
use hearth_assets::{MeshAsset, ModelFile, NodeAsset, SkinAsset, SpringChain, SpringJoint};

/// Where the bones are on the body the parts were made on (a man, 5 ft 9 in, facing +z); on another they're moved to its
/// own bones, turned the way it faces and sized to it. The left side; the right is its mirror.
const MADE_ON: &[(&str, [f32; 3])] = &[
    ("hips", [0.0, 0.989, 0.004]), ("chest", [0.0, 1.181, -0.006]), ("upperChest", [0.0, 1.307, -0.007]), ("neck", [0.0, 1.466, 0.002]), ("head", [0.0, 1.572, 0.001]),
    ("UpperArm", [0.152, 1.434, 0.0]), ("LowerArm", [0.370, 1.434, 0.0]), ("Hand", [0.620, 1.434, 0.0]), ("UpperLeg", [0.089, 0.943, 0.005]), ("LowerLeg", [0.089, 0.575, 0.005]), ("Foot", [0.089, 0.133, 0.008]),
];

fn made_at(bone: &str) -> Option<Vec3> {
    let find = |n: &str| MADE_ON.iter().find(|(b, _)| *b == n).map(|(_, p)| Vec3::from(*p));
    find(bone).or_else(|| find(bone.strip_prefix("left")?)).or_else(|| find(bone.strip_prefix("right")?).map(|p| p * Vec3::new(-1.0, 1.0, 1.0)))
}

/// From the body the parts were made on to this one, for a piece riding `bone` (its node `b`).
fn moved(file: &ModelFile, world: &[Mat4], bone: &str, b: usize) -> Mat4 {
    let at = |n: &str| file.humanoid.iter().find(|(x, _)| x == n).map(|(_, i)| world[*i].w_axis.truncate());
    let Some(from) = made_at(bone) else { return Mat4::IDENTITY };
    // (its left arm is on its left: +x when it faces +z, as the parts do; an older VRM faces -z)
    let turn = if at("leftHand").is_some_and(|p| p.x < 0.0) { Quat::from_rotation_y(std::f32::consts::PI) } else { Quat::IDENTITY };
    let size = at("head").zip(at("leftFoot")).map_or(1.0, |(h, f)| ((h.y - f.y) / (1.572 - 0.133)).clamp(0.3, 3.0));
    // (a limb's piece is as long as this body's own limb, so bones and plates meet at the joints)
    let next = [("UpperArm", "LowerArm"), ("LowerArm", "Hand"), ("UpperLeg", "LowerLeg"), ("LowerLeg", "Foot")].iter().find_map(|(a, n)| bone.strip_suffix(a).map(|side| format!("{side}{n}")));
    let mut scale = Vec3::splat(size);
    if let Some((there, made)) = next.and_then(|n| Some((at(&n)?, made_at(&n)?))) {
        let long = (there.distance(world[b].w_axis.truncate()) / made.distance(from)).clamp(size * 0.5, size * 2.0);
        if bone.ends_with("Arm") { scale.x = long } else { scale.y = long }
    }
    Mat4::from_scale_rotation_translation(scale, turn, world[b].w_axis.truncate()) * Mat4::from_translation(-from)
}

/// The face the `headFace` parts were made on (its skin's box: the default woman's, on the body in `MADE_ON`).
const FACE_BOX: (Vec3, Vec3) = (Vec3::new(-0.122, 1.534, -0.034), Vec3::new(0.122, 1.795, 0.129));

fn is_face_skin(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.contains("face") && n.contains("skin")
}

/// From the face the parts were made on to this one's.
fn onto_face(file: &ModelFile, world: &[Mat4]) -> Option<Mat4> {
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for (d, m) in file.meshes.iter().flat_map(|m| &m.parts) {
        if m.and_then(|m| file.materials.get(m)).is_some_and(|m| is_face_skin(&m.name)) {
            for i in &d.indices {
                let p = Vec3::from(d.vertices[*i as usize].pos);
                (lo, hi) = (lo.min(p), hi.max(p));
            }
        }
    }
    if lo.x >= hi.x || lo.y >= hi.y || lo.z >= hi.z {
        return None;
    }
    let back = file.humanoid.iter().any(|(n, i)| n == "leftHand" && world[*i].w_axis.x < 0.0);
    let turn = if back { Quat::from_rotation_y(std::f32::consts::PI) } else { Quat::IDENTITY };
    let (a, b) = FACE_BOX;
    Some(Mat4::from_translation((lo + hi) * 0.5) * Mat4::from_quat(turn) * Mat4::from_scale((hi - lo) / (b - a)) * Mat4::from_translation(-(a + b) * 0.5))
}

/// A spot of plain skin on the face's picture (the middle of the forehead), and the picture.
fn plain_skin(file: &ModelFile) -> Option<(usize, [f32; 2])> {
    let mut best: Option<(f32, usize, [f32; 2])> = None;
    let parts = || file.meshes.iter().flat_map(|m| &m.parts).filter_map(|(d, m)| Some((d, file.materials.get((*m)?)?))).filter(|(_, m)| is_face_skin(&m.name));
    let (lo, hi) = parts().flat_map(|(d, _)| d.indices.iter().map(|i| d.vertices[*i as usize].pos[1])).fold((f32::MAX, f32::MIN), |(a, b), y| (a.min(y), b.max(y)));
    for (d, m) in parts() {
        let Some(t) = m.texture else { continue };
        for i in &d.indices {
            let v = &d.vertices[*i as usize];
            let off = v.pos[0].abs() + (v.pos[1] - (lo + (hi - lo) * 0.76)).abs();
            if best.is_none_or(|b| off < b.0) {
                best = Some((off, t, v.uv));
            }
        }
    }
    best.map(|(_, t, uv)| (t, uv))
}

/// A whole body's bones: from where to where each goes (on `MADE_ON`; the left side), and which it blends into.
const WHOLE: &[(&str, [f32; 3], [f32; 3], &[&str])] = &[
    ("hips", [0.0, 0.94, 0.0], [0.0, 1.10, 0.0], &["chest", "leftUpperLeg", "rightUpperLeg"]),
    ("chest", [0.0, 1.13, 0.0], [0.0, 1.25, 0.0], &["hips", "upperChest"]),
    ("upperChest", [0.0, 1.29, 0.0], [0.0, 1.43, 0.0], &["chest", "neck", "leftUpperArm", "rightUpperArm"]),
    ("neck", [0.0, 1.47, 0.0], [0.0, 1.55, 0.01], &["upperChest", "head"]),
    ("head", [0.0, 1.60, 0.02], [0.0, 1.80, 0.03], &["neck"]),
    ("leftUpperArm", [0.17, 1.434, 0.0], [0.36, 1.434, 0.0], &["upperChest", "leftLowerArm"]),
    ("leftLowerArm", [0.38, 1.434, 0.0], [0.60, 1.434, 0.0], &["leftUpperArm", "leftHand"]),
    ("leftHand", [0.635, 1.434, 0.0], [0.80, 1.434, 0.01], &["leftLowerArm"]),
    ("leftUpperLeg", [0.092, 0.90, 0.0], [0.090, 0.60, 0.005], &["hips", "leftLowerLeg"]),
    ("leftLowerLeg", [0.089, 0.55, 0.0], [0.089, 0.17, 0.0], &["leftUpperLeg", "leftFoot"]),
    ("leftFoot", [0.089, 0.10, 0.0], [0.092, 0.03, 0.16], &["leftLowerLeg"]),
];

/// How much a point of a whole body goes with each of `WHOLE`'s bones (named as on its own side): at most four.
fn bends_with(p: Vec3) -> Vec<(String, f32)> {
    let mut all: Vec<(String, f32, Vec<String>)> = Vec::new();
    let mirror = |n: &str| if let Some(r) = n.strip_prefix("left") { format!("right{r}") } else if let Some(r) = n.strip_prefix("right") { format!("left{r}") } else { n.to_string() };
    for (n, a, b, by) in WHOLE {
        for side in 0..if n.starts_with("left") { 2 } else { 1 } {
            let m = Vec3::new(if side == 1 { -1.0 } else { 1.0 }, 1.0, 1.0);
            let (a, b) = (Vec3::from(*a) * m, Vec3::from(*b) * m);
            let t = ((p - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
            let name = if side == 1 { mirror(n) } else { n.to_string() };
            all.push((name, p.distance(a.lerp(b, t)), by.iter().map(|x| if side == 1 { mirror(x) } else { x.to_string() }).collect()));
        }
    }
    let best = all.iter().min_by(|a, b| a.1.total_cmp(&b.1)).unwrap().clone();
    // (the thicker it is there, the wider it bends)
    // (and a shoulder widest of all: an arm goes right up over the head, and the skin of the back with it, bit by bit)
    let shoulder = best.0 == "upperChest" && p.x.abs() > 0.06 || best.0.ends_with("UpperArm") && p.x.abs() < 0.30;
    let soft = (0.045 + best.1 * 0.35) * if shoulder { 1.8 } else { 1.0 };
    let mut out: Vec<(String, f32)> = all.iter().filter(|b| b.0 == best.0 || best.2.contains(&b.0)).map(|b| (b.0.clone(), (-((b.1 - best.1) / soft).powi(2)).exp())).collect();
    out.sort_by(|a, b| b.1.total_cmp(&a.1));
    out.truncate(4);
    out.retain(|x| x.1 > 0.02);
    let sum: f32 = out.iter().map(|x| x.1).sum();
    out.iter_mut().for_each(|x| x.1 /= sum);
    out
}

/// The middle of the little loose piece each point belongs to (a rock, a spike, a tooth: under 9 inches across, in no way
/// joined to the rest), which goes with its bone as it is; none for a point of the body itself.
fn lumps(points: &[Vec3], indices: &[u32]) -> Vec<Option<Vec3>> {
    let mut up: Vec<usize> = (0..points.len()).collect();
    fn root(up: &mut [usize], mut i: usize) -> usize {
        while up[i] != i {
            up[i] = up[up[i]];
            i = up[i];
        }
        i
    }
    // (points doubled at a crease or a seam of the picture are one)
    let mut at: std::collections::HashMap<[i32; 3], usize> = Default::default();
    for (i, p) in points.iter().enumerate() {
        let j = *at.entry((*p * 20000.0).round().as_ivec3().to_array()).or_insert(i);
        let (a, b) = (root(&mut up, i), root(&mut up, j));
        up[a] = b;
    }
    for t in indices.chunks_exact(3) {
        for k in [t[1], t[2]] {
            let (a, b) = (root(&mut up, t[0] as usize), root(&mut up, k as usize));
            up[a] = b;
        }
    }
    let mut size: std::collections::HashMap<usize, (Vec3, Vec3)> = Default::default();
    let of: Vec<usize> = (0..points.len()).map(|i| root(&mut up, i)).collect();
    for (p, r) in points.iter().zip(&of) {
        let b = size.entry(*r).or_insert((*p, *p));
        *b = (b.0.min(*p), b.1.max(*p));
    }
    of.iter().map(|r| { let (a, b) = size[r]; ((b - a).max_element() < 0.23).then_some((a + b) * 0.5) }).collect()
}

/// Puts a whole body on: every point where it belongs on this base, bending with the bones it's near. Gives the bones.
fn whole_body(file: &ModelFile, world: &[Mat4], theirs: Mat4, data: &mut [(hearth_render::MeshData, Option<usize>)]) -> Result<Vec<usize>, String> {
    let mut names: Vec<String> = WHOLE.iter().flat_map(|b| if let Some(r) = b.0.strip_prefix("left") { vec![b.0.to_string(), format!("right{r}")] } else { vec![b.0.to_string()] }).collect();
    let on = |n: &str| file.humanoid.iter().find(|(b, _)| b == n).map(|b| b.1);
    // (a base without an upper chest bends at the chest)
    let node: Vec<usize> = names.iter().map(|n| on(n).or_else(|| (n == "upperChest" || n == "chest").then(|| on("chest").or(on("spine")))?).ok_or(format!("no bone called {n} for a whole body"))).collect::<Result<_, _>>()?;
    let place: Vec<Mat4> = names.iter().zip(&node).map(|(n, b)| moved(file, world, n, *b)).collect();
    names.shrink_to_fit();
    for (d, _) in data.iter_mut() {
        let points: Vec<Vec3> = d.vertices.iter().map(|v| theirs.transform_point3(Vec3::from(v.pos))).collect();
        let lump = lumps(&points, &d.indices);
        (d.joints, d.weights) = (Vec::with_capacity(d.vertices.len()), Vec::with_capacity(d.vertices.len()));
        for (v, lump) in d.vertices.iter_mut().zip(lump) {
            let (p, n) = (theirs.transform_point3(Vec3::from(v.pos)), theirs.transform_vector3(Vec3::from(v.normal)));
            let (mut at, mut out, mut j, mut w) = (Vec3::ZERO, Vec3::ZERO, [0u8; 4], [0.0f32; 4]);
            for (i, (bone, k)) in bends_with(lump.unwrap_or(p)).into_iter().enumerate() {
                let b = names.iter().position(|x| *x == bone).unwrap();
                at += place[b].transform_point3(p) * k;
                out += place[b].transform_vector3(n) * k;
                (j[i], w[i]) = (b as u8, k);
            }
            (v.pos, v.normal) = (at.into(), out.normalize_or_zero().into());
            d.joints.push(j);
            d.weights.push(w);
        }
    }
    Ok(node)
}

fn bone_of(name: &str) -> &str {
    name.split(['.', '_']).next().unwrap_or(name)
}

/// Puts the parts on (before the body is reshaped, so they grow with it). Gives whether they bring a head of their own;
/// `behead` then takes the base's off, once the clothes have been cut.
pub fn attach(file: &mut ModelFile, parts: &ModelFile) -> Result<bool, String> {
    let world = rest_world(file);
    let theirs = rest_world(parts);
    // (shaded like the base's own skin)
    let skin = file.materials.iter().find(|m| { let n = m.name.to_ascii_lowercase(); n.contains("body") && n.contains("skin") }).cloned();
    let plain = plain_skin(file);
    let images = file.images.len();
    file.images.extend(parts.images.iter().cloned());
    let mats = file.materials.len();
    for (i, m) in parts.materials.iter().enumerate() {
        let mut c = skin.clone().unwrap_or_else(|| m.clone());
        let shift = |t: Option<usize>| t.map(|t| t + images);
        c.name = format!("Beast_{i:02}");
        (c.texture, c.normal_map, c.metal_rough_map, c.emissive_map) = (shift(m.texture), None, None, shift(m.emissive_map));
        c.emissive = m.emissive;
        if m.name == "Skin" {
            if let Some((t, _)) = plain {
                c.name = format!("Beast_{i:02}_Skin");
                c.texture = Some(t);
            }
        }
        if let Some(t) = c.toon.as_mut().filter(|_| m.name == "Fine") {
            // (fangs, scales, painted marks: an ink line round them would be all there is to see)
            t.outline = false;
        }
        file.materials.push(c);
    }
    let onto = onto_face(file, &world);
    let mut own_head = false;
    let mut any = false;
    for (ni, node) in parts.nodes.iter().enumerate() {
        let Some(k) = node.mesh else { continue };
        let name = bone_of(&node.name);
        if name.starts_with("body") {
            let mut out: Vec<_> = parts.meshes[k].parts.iter().map(|(d, m)| (d.clone(), m.map(|m| m + mats))).collect();
            let joints = whole_body(file, &world, theirs[ni], &mut out)?;
            let n = out.len();
            let name = format!("Beast_{}", node.name);
            file.skins.push(SkinAsset { inverse_bind: joints.iter().map(|j| world[*j].inverse()).collect(), joints });
            file.meshes.push(MeshAsset { name: name.clone(), parts: out, morphs: vec![Vec::new(); n] });
            file.nodes.push(NodeAsset { name, translation: Vec3::ZERO, rotation: Quat::IDENTITY, scale: Vec3::ONE, mesh: Some(file.meshes.len() - 1), skin: Some(file.skins.len() - 1), light: None, children: Vec::new() });
            file.roots.push(file.nodes.len() - 1);
            any = true;
            continue;
        }
        own_head |= name == "head" || name == "headOwn";
        let bone = if name.starts_with("head") { "head" } else { name };
        let Some(b) = file.humanoid.iter().find(|(n, _)| n == bone).map(|(_, n)| *n) else { return Err(format!("no bone called {bone} (for {})", node.name)) };
        let fitted = if matches!(name, "headFace" | "headOwn") { onto } else { None };
        let place = fitted.unwrap_or_else(|| moved(file, &world, bone, b)) * theirs[ni];
        let mut out = Vec::new();
        for (data, mat) in &parts.meshes[k].parts {
            let mut d = data.clone();
            for v in &mut d.vertices {
                v.pos = place.transform_point3(Vec3::from(v.pos)).into();
                v.normal = place.transform_vector3(Vec3::from(v.normal)).normalize_or_zero().into();
                if let (Some((_, uv)), true) = (plain, mat.is_some_and(|m| parts.materials[m].name == "Skin")) {
                    v.uv = uv;
                }
            }
            d.joints = vec![[0; 4]; d.vertices.len()];
            d.weights = vec![[1.0, 0.0, 0.0, 0.0]; d.vertices.len()];
            out.push((d, mat.map(|m| m + mats)));
        }
        // (tails and wings bend on bones of their own)
        let mut joints = limber(file, &mut out, b, &node.name);
        if joints.is_empty() {
            joints.push(b);
        }
        let now = rest_world(file);
        let n = out.len();
        let name = format!("Beast_{}", node.name);
        file.skins.push(SkinAsset { inverse_bind: joints.iter().map(|j| now[*j].inverse()).collect(), joints });
        file.meshes.push(MeshAsset { name: name.clone(), parts: out, morphs: vec![Vec::new(); n] });
        file.nodes.push(NodeAsset { name, translation: Vec3::ZERO, rotation: Quat::IDENTITY, scale: Vec3::ONE, mesh: Some(file.meshes.len() - 1), skin: Some(file.skins.len() - 1), light: None, children: Vec::new() });
        file.roots.push(file.nodes.len() - 1);
        any = true;
    }
    if any { Ok(own_head) } else { Err("no parts in it".into()) }
}

/// The bones a tail (`hips_Tail`) or a pair of wings (`upperChest_Wings`) bends on, and its points weighted to them: one at
/// its root to wag or beat (`J_Tail`, `J_Wing_L`, `J_Wing_R`), then a chain that swings behind it. Gives the chain's bones.
fn limber(file: &mut ModelFile, parts: &mut [(hearth_render::MeshData, Option<usize>)], on: usize, name: &str) -> Vec<usize> {
    let what = name.split_once('_').map_or("", |(_, w)| w).split('.').next().unwrap_or("");
    let sides: &[(f32, &str)] = match what {
        "Tail" => &[(0.0, "J_Tail")],
        "Wings" => &[(1.0, "J_Wing_L"), (-1.0, "J_Wing_R")],
        _ => return Vec::new(),
    };
    let from = rest_world(file)[on].w_axis.truncate();
    let mut joints: Vec<usize> = Vec::new();
    for &(side, root_name) in sides {
        let mine = |p: Vec3| side == 0.0 || (p.x - from.x) * side >= 0.0;
        let pts: Vec<Vec3> = parts.iter().flat_map(|(d, _)| &d.vertices).map(|v| Vec3::from(v.pos)).filter(|p| mine(*p)).collect();
        // where it grows from: its points nearest the bone (a wing's nearest the middle of the back)
        let near = |p: Vec3| if side == 0.0 { p.distance(from) } else { (p.x - from.x).abs() };
        let first = pts.iter().map(|p| near(*p)).fold(f32::MAX, f32::min);
        let start: Vec<Vec3> = pts.iter().copied().filter(|p| near(*p) < first + 0.02).collect();
        let mean = |v: &[Vec3]| v.iter().copied().sum::<Vec3>() / v.len().max(1) as f32;
        let root = mean(&start);
        let long = pts.iter().map(|p| p.distance(root)).fold(0.0, f32::max);
        if long < 0.05 {
            continue;
        }
        let n = if side != 0.0 { 3 } else { ((long / 0.12).round() as usize).clamp(2, 8) };
        let grow = |t: f32| {
            let ring: Vec<Vec3> = pts.iter().copied().filter(|p| (p.distance(root) / long - t).abs() < 0.4 / n as f32).collect();
            if ring.is_empty() { None } else { Some(mean(&ring)) }
        };
        let world = rest_world(file);
        let mut parent = crate::extras::add_bone(file, on, root_name, root, &world);
        let slot = joints.len();
        let mut chain = Vec::new();
        for k in 0..=n {
            let at = if k == 0 { root } else { grow(k as f32 / n as f32).unwrap_or(root) };
            let world = rest_world(file);
            parent = crate::extras::add_bone(file, parent, &format!("J_Sec_{}_{k:02}", &root_name[2..]), at, &world);
            joints.push(parent);
            // (stiff where it's thick, looser to the end; a wing's bones hold it open)
            let loose = k as f32 / n as f32;
            let (stiffness, gravity_power, drag) = if side != 0.0 { (2.6 - loose, 0.0, 0.32) } else { (1.7 - 0.9 * loose, 0.04, 0.24) };
            chain.push(SpringJoint { node: parent, hit_radius: 0.03, stiffness, gravity_power, gravity_dir: Vec3::NEG_Y, drag });
        }
        file.springs.push(SpringChain { joints: chain, colliders: Vec::new() });
        for (d, _) in parts.iter_mut() {
            for (i, v) in d.vertices.iter().enumerate() {
                let p = Vec3::from(v.pos);
                if !mine(p) {
                    continue;
                }
                // each stretch goes with its own bone, shared half and half at the joints
                let t = (p.distance(root) / long * n as f32).clamp(0.0, n as f32);
                let k = (t as usize).min(n - 1);
                let f = t - k as f32;
                let (other, w) = if f < 0.5 { (k.saturating_sub(1), 0.5 + f) } else { ((k + 1).min(n - 1), 1.5 - f) };
                d.joints[i] = [(slot + k) as u8, (slot + other) as u8, 0, 0];
                d.weights[i] = [w, 1.0 - w, 0.0, 0.0];
            }
        }
    }
    joints
}

/// Bones and plates in place of a body (`.bones`) tucked in under what's worn over them, so a hip or a knee doesn't stick
/// out through trousers or a robe. Heads, tails, wings and whole bodies stay as they are. Gives how many points moved.
pub fn tuck_in(file: &mut ModelFile) -> usize {
    const CELL: f32 = 0.03;
    let worn: Vec<bool> = file.materials.iter().map(|m| {
        let n = m.name.to_ascii_lowercase();
        n.starts_with("cut_") || n.contains("cloth") && !n.contains("accessory")
    }).collect();
    let cell = |p: Vec3| (p / CELL).floor().as_ivec3().to_array();
    let mut cloth: std::collections::HashMap<[i32; 3], Vec<(Vec3, Vec3)>> = Default::default();
    for (d, _) in file.meshes.iter().flat_map(|m| &m.parts).filter(|(_, m)| m.is_some_and(|m| worn[m])) {
        let used = crate::drawn(d);
        for (v, _) in d.vertices.iter().zip(&used).filter(|(_, u)| **u) {
            let p = Vec3::from(v.pos);
            cloth.entry(cell(p)).or_default().push((p, Vec3::from(v.normal).normalize_or_zero()));
        }
    }
    let mut moved = 0;
    for mesh in file.meshes.iter_mut().filter(|m| m.name.strip_prefix("Beast_").is_some_and(|n| !n.starts_with("head") && !n.starts_with("body") && !n.contains("_Tail") && !n.contains("_Wings"))) {
        for (d, _) in &mut mesh.parts {
            for v in &mut d.vertices {
                let p = Vec3::from(v.pos);
                let c = cell(p);
                let mut near: Option<(f32, Vec3, Vec3)> = None;
                for i in 0..125 {
                    let at = [c[0] + i % 5 - 2, c[1] + i / 5 % 5 - 2, c[2] + i / 25 - 2];
                    for (q, n) in cloth.get(&at).into_iter().flatten() {
                        let far = p.distance_squared(*q);
                        if near.is_none_or(|b| far < b.0) {
                            near = Some((far, *q, *n));
                        }
                    }
                }
                let Some((_, q, n)) = near else { continue };
                let out = (p - q).dot(n);
                let aside = (p - q - n * out).length();
                if out > -0.006 && out < 0.055 && aside < 0.05 {
                    v.pos = (p - n * (out + 0.008)).into();
                    moved += 1;
                }
            }
        }
    }
    moved
}

/// How much bigger than a person's this head's helmets are.
pub fn helmet(parts: &ModelFile) -> f32 {
    parts.nodes.iter().find_map(|n| n.name.split_once(".helm")?.1.chars().take_while(char::is_ascii_digit).collect::<String>().parse::<f32>().ok()).map_or(1.0, |p| (p / 100.0).clamp(0.5, 3.0))
}

/// Cuts the helmets and hats (`is_hat`, by material name) that much roomier, out from the bottom of the skull.
pub fn roomier_hats(file: &mut ModelFile, by: f32, is_hat: &dyn Fn(&str) -> bool) -> usize {
    let Some(head) = file.humanoid.iter().find(|(b, _)| b == "head").map(|(_, n)| *n) else { return 0 };
    let from = rest_world(file)[head].w_axis.truncate();
    let hats: Vec<bool> = file.materials.iter().map(|m| is_hat(&m.name.to_ascii_lowercase())).collect();
    let mut done = 0;
    for (d, _) in file.meshes.iter_mut().flat_map(|m| &mut m.parts).filter(|(_, m)| m.is_some_and(|m| hats[m])) {
        for v in &mut d.vertices {
            v.pos = (from + (Vec3::from(v.pos) - from) * by).into();
        }
        done += 1;
    }
    done
}

/// Whether there's nothing under the clothes but the parts themselves (`head_Skull.bones`: a skeleton).
pub fn bare_bones(parts: &ModelFile) -> bool {
    parts.nodes.iter().any(|n| n.name.starts_with("body") || n.name.split('.').skip(1).any(|w| w == "bones"))
}

/// Takes the base's own face, eyes and hair off (a monster's head is in their place), and its whole body when it's `bones`.
pub fn behead(file: &mut ModelFile, bones: bool) -> usize {
    let own: Vec<bool> = file.materials.iter().map(|m| {
        let n = m.name.to_ascii_lowercase();
        !n.starts_with("beast_") && !n.starts_with("cut_") && (!n.contains("body") || bones) && (bones && n.contains("body") || n.contains("face") || n.contains("eye") || n.contains("hair") || n.contains("brow"))
    }).collect();
    take_out(file, &own)
}

/// Takes an outfit's cat, fox and rabbit ears off (a race has ears or horns of its own). Gives how many pieces went.
pub fn lose_costume_ears(file: &mut ModelFile) -> usize {
    let ears: Vec<bool> = file.materials.iter().map(|m| { let n = m.name.to_ascii_lowercase(); n.contains("accessory") && n.contains("ear") }).collect();
    take_out(file, &ears)
}

/// Takes the pieces with these materials out, whole (a piece left with no triangles upsets what's drawn after it).
fn take_out(file: &mut ModelFile, own: &[bool]) -> usize {
    let mut gone = 0;
    for mesh in &mut file.meshes {
        let keep: Vec<bool> = mesh.parts.iter().map(|(_, m)| !m.is_some_and(|m| own[m])).collect();
        gone += keep.iter().filter(|k| !**k).count();
        if mesh.morphs.len() == keep.len() {
            let mut k = keep.iter();
            mesh.morphs.retain(|_| *k.next().unwrap());
        }
        let mut k = keep.iter();
        mesh.parts.retain(|_| *k.next().unwrap());
    }
    gone
}

#[cfg(test)]
mod tests {
    use super::*;
    use hearth_assets::MaterialAsset;
    use hearth_render::{MeshData, Vertex};

    fn tri() -> MeshData {
        MeshData { vertices: (0..3).map(|i| Vertex { pos: [i as f32 * 0.1, 1.6, 0.1], normal: [0.0, 0.0, 1.0], ..Default::default() }).collect(), indices: vec![0, 1, 2], ..Default::default() }
    }

    fn named(name: &str) -> MaterialAsset {
        MaterialAsset { name: name.into(), ..Default::default() }
    }

    fn node(name: &str, mesh: Option<usize>, at: Vec3) -> NodeAsset {
        NodeAsset { name: name.into(), translation: at, rotation: Quat::IDENTITY, scale: Vec3::ONE, mesh, skin: None, light: None, children: Vec::new() }
    }

    /// A monster's head takes the place of the base's; its pieces ride the bones they're named for; ears on the base's own
    /// face leave the face on; a bone that isn't there is said.
    #[test]
    fn a_whole_body_bends_at_its_joints() {
        for (p, bone) in [([0.3, 1.4, 0.1], "leftUpperArm"), ([-0.5, 1.45, 0.0], "rightLowerArm"), ([0.0, 0.95, 0.35], "hips"), ([-0.1, 0.4, -0.1], "rightLowerLeg"), ([0.0, 1.7, 0.2], "head")] {
            let w = bends_with(Vec3::from(p));
            assert_eq!(w[0].0, bone, "{w:?}");
            assert!((w.iter().map(|x| x.1).sum::<f32>() - 1.0).abs() < 1e-4);
        }
        // (at the elbow it's half and half; a thigh never goes with the other leg)
        let w = bends_with(Vec3::new(0.37, 1.434, 0.05));
        assert!(w.len() == 2 && (w[0].1 - 0.5).abs() < 0.1, "{w:?}");
        assert!(!bends_with(Vec3::new(0.02, 0.7, 0.0)).iter().any(|x| x.0.starts_with("right")));
    }

    #[test]
    fn a_rock_goes_as_one_and_a_leg_bends() {
        let v = |x: f32, y: f32| Vec3::new(x, y, 0.0);
        let points = [v(0.05, 0.7), v(-0.05, 0.7), v(0.0, 0.75), v(0.1, 0.9), v(0.1, 0.5), v(0.1, 0.2)];
        let l = lumps(&points, &[0, 1, 2, 3, 4, 5]);
        assert!(l[0].is_some() && l[0] == l[1] && l[1] == l[2]);
        assert!(l[3].is_none() && l[5].is_none());
    }

    #[test]
    fn a_monsters_parts_ride_the_bases_bones() {
        let mut base = ModelFile { materials: vec![named("Body_00_SKIN"), named("Face_00_SKIN"), named("Hair_00_HAIR")], ..Default::default() };
        base.nodes = vec![node("Hips", None, Vec3::new(0.0, 0.9, 0.0)), node("Head", None, Vec3::new(0.0, 1.5, 0.0)), node("Mesh", Some(0), Vec3::ZERO)];
        base.roots = vec![0, 1, 2];
        base.humanoid = vec![("hips".into(), 0), ("head".into(), 1)];
        base.meshes = vec![MeshAsset { name: "Body".into(), parts: (0..3).map(|i| (tri(), Some(i))).collect(), morphs: vec![Vec::new(); 3] }];
        let part = |names: &[&str]| ModelFile {
            nodes: names.iter().map(|n| node(n, Some(0), Vec3::ZERO)).collect(),
            roots: (0..names.len()).collect(),
            materials: vec![named("Paint")],
            meshes: vec![MeshAsset { name: "P".into(), parts: vec![(tri(), Some(0))], morphs: vec![Vec::new()] }],
            ..Default::default()
        };
        let mut orc = base.clone();
        assert!(attach(&mut orc, &part(&["head_Skull", "hips_Belt"])).unwrap());
        assert_eq!((orc.skins[0].joints.clone(), orc.skins[1].joints.clone()), (vec![1], vec![0]));
        let mut bones = orc.clone();
        assert_eq!((behead(&mut orc, false), behead(&mut bones, true)), (2, 3));
        assert!(bare_bones(&part(&["head_Skull.helm105.bones"])) && !bare_bones(&part(&["head_Orc.helm124"])));
        assert_eq!((orc.meshes[0].parts.len(), orc.meshes[1].parts.len()), (1, 1), "its body and its own head stay");
        // its helmets are cut to its own head: a hat's points go out from the head bone, nothing else moves
        let mut hatted = base.clone();
        hatted.materials.push(named("Cut_helms3_Steel"));
        hatted.meshes[0].parts.push((tri(), Some(3)));
        assert_eq!((helmet(&part(&["head_Orc.helm150"])), helmet(&part(&["head_Orc"]))), (1.5, 1.0));
        assert_eq!(roomier_hats(&mut hatted, 1.5, &|n| n.contains("helms")), 1);
        let (hat, face) = (hatted.meshes[0].parts[3].0.vertices[0].pos, hatted.meshes[0].parts[1].0.vertices[0].pos);
        assert!((Vec3::from(hat) - Vec3::new(0.0, 1.65, 0.15)).length() < 1e-5 && face == [0.0, 1.6, 0.1], "{hat:?}");
        // an outfit's cat ears come off whole, nothing left behind
        let mut cat = base.clone();
        cat.materials[2].name = "N00_Accessory_CatEar_00_CLOTH".into();
        assert_eq!((lose_costume_ears(&mut cat), cat.meshes[0].parts.len(), cat.meshes[0].morphs.len()), (1, 2, 2));
        let mut elf = base.clone();
        assert!(!attach(&mut elf, &part(&["headAdd_Ears"])).unwrap(), "ears aren't a head");
        // ears made on the usual face go to this one's, and are its own skin
        let mut fairy = base.clone();
        fairy.meshes[0].parts[1].0 = {
            let mut d = tri();
            for (v, p) in d.vertices.iter_mut().zip([[-0.061, 1.4, 0.0], [0.061, 1.4, 0.1], [0.0, 1.6, 0.05]]) {
                (v.pos, v.uv) = (p, [p[1], 0.25]);
            }
            d
        };
        fairy.materials[1].texture = Some(7);
        let mut ears = part(&["headFace_Ears"]);
        ears.materials[0].name = "Skin".into();
        for v in &mut ears.meshes[0].parts[0].0.vertices {
            v.pos = [0.122, 1.795, 0.129];
        }
        assert!(!attach(&mut fairy, &ears).unwrap());
        let (d, m) = &fairy.meshes[1].parts[0];
        assert!((Vec3::from(d.vertices[0].pos) - Vec3::new(0.061, 1.6, 0.1)).length() < 1e-4, "{:?}", d.vertices[0].pos);
        assert_eq!((fairy.materials[m.unwrap()].texture, d.vertices[0].uv), (Some(7), [1.6, 0.25]), "its own skin");
        assert!(attach(&mut base, &part(&["leftWing"])).is_err());
    }

    /// A tail has bones of its own that swing, in a chain from one that wags; each point goes with the bones either side of
    /// it and stands where it was made. A knee under a robe goes in under it; one beside the robe stays.
    #[test]
    fn tails_bend_and_bones_stay_under_robes() {
        let mut base = ModelFile { materials: vec![named("Robe_CLOTH")], ..Default::default() };
        base.nodes = vec![node("Hips", None, made_at("hips").unwrap()), node("Robe", Some(0), Vec3::ZERO)];
        base.roots = vec![0, 1];
        base.humanoid = vec![("hips".into(), 0)];
        let robe = MeshData { vertices: [[0.0, 0.5, 0.10], [0.02, 0.5, 0.10], [0.0, 0.52, 0.10]].iter().map(|p| Vertex { pos: *p, normal: [0.0, 0.0, 1.0], ..Default::default() }).collect(), indices: vec![0, 1, 2], ..Default::default() };
        base.meshes = vec![MeshAsset { name: "Robe".into(), parts: vec![(robe, Some(0))], morphs: vec![Vec::new()] }];
        let long = MeshData { vertices: (0..61).map(|i| Vertex { pos: [0.0, 0.9, -(i as f32) * 0.01], normal: [0.0, 1.0, 0.0], ..Default::default() }).collect(), indices: (0..60).collect(), ..Default::default() };
        let knee = MeshData { vertices: [[0.0, 0.5, 0.12], [0.0, 0.5, 0.05], [0.3, 0.5, 0.12]].iter().map(|p| Vertex { pos: *p, normal: [0.0, 0.0, 1.0], ..Default::default() }).collect(), indices: vec![0, 1, 2], ..Default::default() };
        let mesh = |d: MeshData| MeshAsset { name: "P".into(), parts: vec![(d, Some(0))], morphs: vec![Vec::new()] };
        let parts = ModelFile { nodes: vec![node("hips_Tail", Some(0), Vec3::ZERO), node("hips_Knee.bones", Some(1), Vec3::ZERO)], roots: vec![0, 1], materials: vec![named("Paint")], meshes: vec![mesh(long), mesh(knee)], ..Default::default() };
        attach(&mut base, &parts).unwrap();
        let tail = &base.meshes[1].parts[0].0;
        assert_eq!((base.springs.len(), base.springs[0].joints.len(), base.skins[0].joints.len()), (1, 6, 6));
        assert!(base.nodes.iter().any(|n| n.name == "J_Tail"));
        assert!(tail.joints[0][0] == 0 && tail.joints[60][0] == 4 && tail.weights.iter().all(|w| (w[0] + w[1] - 1.0).abs() < 1e-5 && w[0] >= 0.5));
        let world = rest_world(&base);
        assert!(base.skins[0].joints.iter().zip(&base.skins[0].inverse_bind).all(|(j, b)| (world[*j] * *b).abs_diff_eq(Mat4::IDENTITY, 1e-4)));
        let was = base.meshes[2].parts[0].0.vertices.iter().map(|v| v.pos[2]).collect::<Vec<_>>();
        assert_eq!(tuck_in(&mut base), 1);
        let now = base.meshes[2].parts[0].0.vertices.iter().map(|v| v.pos[2]).collect::<Vec<_>>();
        assert!(now[0] < 0.10 && was[0] > 0.10 && now[1..] == was[1..], "{now:?}");
    }
}
