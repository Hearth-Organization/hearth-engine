//! Monster people on the same body as everyone else (the owner, Dec 24, 2026: the ones in human form "needs to be able to
//! equip armor ect and could use parts of the base animie body"): what makes one a monster (its head, horns, tail,
//! spines, claws) is a small model of its own, each piece riding one bone, so the body under it stays the base's and
//! every piece of armour, clothing and weapon made for people fits it too.
//!
//! The model (a .glb): each node is named for the bone it rides (`head`, `hips`, `leftHand`…, a VRM's names, anything
//! after a `.` or `_` left out), its points where they belong on the base standing in its rest pose, metres, y up,
//! facing +z. A node named `head…` takes the place of the base's own face and hair; `headAdd…` is ears or horns on the
//! base's own face. `headFace…` goes on the base's own face too, and `headOwn…` in place of it, but both are fitted to that
//! face (its box, `FACE_BOX`), so tusks sit at the mouth and ears where its ears are on any base. A part whose material is
//! called `Skin` has the base's own skin, whatever colour that's given; `Fine` is too small for an ink line. A head bigger than a person's says how much roomier its helmets are cut: `head_Orc.helm128` (1.28).

use crate::hair_parts::rest_world;
use glam::{Mat4, Quat, Vec3};
use hearth_assets::{MeshAsset, ModelFile, NodeAsset, SkinAsset};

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
        let n = out.len();
        let name = format!("Beast_{}", node.name);
        file.skins.push(SkinAsset { joints: vec![b], inverse_bind: vec![world[b].inverse()] });
        file.meshes.push(MeshAsset { name: name.clone(), parts: out, morphs: vec![Vec::new(); n] });
        file.nodes.push(NodeAsset { name, translation: Vec3::ZERO, rotation: Quat::IDENTITY, scale: Vec3::ONE, mesh: Some(file.meshes.len() - 1), skin: Some(file.skins.len() - 1), light: None, children: Vec::new() });
        file.roots.push(file.nodes.len() - 1);
        any = true;
    }
    if any { Ok(own_head) } else { Err("no parts in it".into()) }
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
    parts.nodes.iter().any(|n| n.name.split('.').skip(1).any(|w| w == "bones"))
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
        assert!(attach(&mut orc, &part(&["head_Skull", "hips_Tail"])).unwrap());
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
}
