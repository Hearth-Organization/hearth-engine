//! Monster people on the same body as everyone else (the owner, Dec 24, 2026: the ones in human form "needs to be able to
//! equip armor ect and could use parts of the base animie body"): what makes one a monster (its head, horns, tail,
//! spines, claws) is a small model of its own, each piece riding one bone, so the body under it stays the base's and
//! every piece of armour, clothing and weapon made for people fits it too.
//!
//! The model (a .glb): each node is named for the bone it rides (`head`, `hips`, `leftHand`…, a VRM's names, anything
//! after a `.` or `_` left out), its points where they belong on the base standing in its rest pose, metres, y up,
//! facing +z. A node named `head…` takes the place of the base's own face and hair; `headAdd…` is ears or horns on the
//! base's own face. A head bigger than a person's says how much roomier its helmets are cut: `head_Orc.helm128` (1.28).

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
    Mat4::from_scale_rotation_translation(Vec3::splat(size), turn, world[b].w_axis.truncate()) * Mat4::from_translation(-from)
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
    let images = file.images.len();
    file.images.extend(parts.images.iter().cloned());
    let mats = file.materials.len();
    for (i, m) in parts.materials.iter().enumerate() {
        let mut c = skin.clone().unwrap_or_else(|| m.clone());
        let shift = |t: Option<usize>| t.map(|t| t + images);
        c.name = format!("Beast_{i:02}");
        (c.texture, c.normal_map, c.metal_rough_map, c.emissive_map) = (shift(m.texture), None, None, shift(m.emissive_map));
        c.emissive = m.emissive;
        file.materials.push(c);
    }
    let mut own_head = false;
    let mut any = false;
    for (ni, node) in parts.nodes.iter().enumerate() {
        let Some(k) = node.mesh else { continue };
        let name = bone_of(&node.name);
        own_head |= name == "head";
        let bone = if name == "headAdd" { "head" } else { name };
        let Some(b) = file.humanoid.iter().find(|(n, _)| n == bone).map(|(_, n)| *n) else { return Err(format!("no bone called {bone} (for {})", node.name)) };
        let place = moved(file, &world, bone, b) * theirs[ni];
        let mut out = Vec::new();
        for (data, mat) in &parts.meshes[k].parts {
            let mut d = data.clone();
            for v in &mut d.vertices {
                v.pos = place.transform_point3(Vec3::from(v.pos)).into();
                v.normal = place.transform_vector3(Vec3::from(v.normal)).normalize_or_zero().into();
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
        let mut elf = base.clone();
        assert!(!attach(&mut elf, &part(&["headAdd_Ears"])).unwrap(), "ears aren't a head");
        assert!(attach(&mut base, &part(&["leftWing"])).is_err());
    }
}
