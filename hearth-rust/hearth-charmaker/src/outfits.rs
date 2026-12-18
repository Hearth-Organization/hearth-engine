//! Outfits: one VRoid character's whole outfit put on another in place of theirs. VRoid characters share a skeleton
//! (J_Bip_* bones), so the clothes bend with the base's own body bones; their swinging bones (skirts, ribbons, coat
//! tails: J_Sec_*) come across with their spring settings. Clothes are moved bone by bone onto the base's body, so a
//! taller or shorter base still fills them.
//!
//! An outfit always replaces the whole outfit: a character is never left without clothes (if the donor has none,
//! nothing changes).

use std::collections::HashMap;

use glam::{Mat4, Vec3};
use hearth_assets::{MeshAsset, ModelFile, NodeAsset, SkinAsset, SpringChain};

use crate::hair_parts::rest_world;

/// A piece of clothing (VRoid: "..._CLOTH ...", shoes and accessories included).
pub fn is_clothing(material: &str) -> bool {
    material.to_ascii_lowercase().contains("cloth")
}

/// A swinging bone that belongs to clothes, not hair or the body (bust).
fn is_clothing_bone(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.starts_with("j_sec") && !n.contains("hair") && !n.contains("bust")
}

fn parents(file: &ModelFile) -> Vec<Option<usize>> {
    let mut p = vec![None; file.nodes.len()];
    for (i, n) in file.nodes.iter().enumerate() {
        for &c in &n.children {
            if let Some(slot) = p.get_mut(c) {
                *slot = Some(i);
            }
        }
    }
    p
}

/// Whether the model has an outfit this can swap (any clothing part).
pub fn has_outfit(file: &ModelFile) -> bool {
    file.meshes.iter().flat_map(|m| m.parts.iter()).any(|(_, m)| m.and_then(|m| file.materials.get(m)).is_some_and(|m| is_clothing(&m.name)))
}

/// Puts the donor's outfit on the base in place of the base's own: gives how many pieces were moved.
pub fn transplant(base: &mut ModelFile, donor: &ModelFile) -> Result<usize, String> {
    // the donor's clothing: (mesh, part, the node that draws it)
    let mut pieces = Vec::new();
    for (ni, node) in donor.nodes.iter().enumerate() {
        let (Some(k), Some(_)) = (node.mesh, node.skin) else { continue };
        for (pi, (_, mat)) in donor.meshes[k].parts.iter().enumerate() {
            if mat.and_then(|m| donor.materials.get(m)).is_some_and(|m| is_clothing(&m.name)) {
                pieces.push((k, pi, ni));
            }
        }
    }
    if pieces.is_empty() {
        return Err("the donor has no outfit".into());
    }
    let base_world = rest_world(base);
    let donor_world = rest_world(donor);
    let donor_parent = parents(donor);
    let base_by_name: HashMap<String, usize> = base.nodes.iter().enumerate().map(|(i, n)| (n.name.clone(), i)).collect();

    // how far each donor bone has to move to sit on the base's body: a body bone onto the base's bone of the same
    // name, a swinging bone with the nearest body bone above it
    let mut shift = vec![Vec3::ZERO; donor.nodes.len()];
    let mut order: Vec<usize> = (0..donor.nodes.len()).collect();
    let depth = |i: usize| {
        let mut d = 0;
        let mut at = donor_parent[i];
        while let Some(p) = at {
            d += 1;
            at = donor_parent[p];
        }
        d
    };
    order.sort_by_key(|&i| depth(i));
    for &d in &order {
        let name = &donor.nodes[d].name;
        shift[d] = match base_by_name.get(name) {
            Some(&b) if !is_clothing_bone(name) => base_world[b].w_axis.truncate() - donor_world[d].w_axis.truncate(),
            _ => donor_parent[d].map(|p| shift[p]).unwrap_or(Vec3::ZERO),
        };
    }

    // the base's own outfit goes
    let cloth_mats: Vec<bool> = base.materials.iter().map(|m| is_clothing(&m.name)).collect();
    for mesh in base.meshes.iter_mut() {
        let keep: Vec<bool> = mesh.parts.iter().map(|(_, m)| !m.is_some_and(|m| cloth_mats.get(m).copied().unwrap_or(false))).collect();
        let mut k = keep.iter();
        mesh.parts.retain(|_| *k.next().unwrap());
        let mut k = keep.iter();
        if mesh.morphs.len() == keep.len() {
            mesh.morphs.retain(|_| *k.next().unwrap());
        }
    }

    // the clothes' own swinging bones come across, each where its donor bone was, moved with the body
    let mut moved: HashMap<usize, usize> = HashMap::new();
    let mut world_of_new: HashMap<usize, Mat4> = HashMap::new();
    for &d in order.iter().filter(|&&d| is_clothing_bone(&donor.nodes[d].name)) {
        let parent = match donor_parent[d] {
            Some(p) if moved.contains_key(&p) => moved[&p],
            Some(p) => match base_by_name.get(&donor.nodes[p].name) {
                Some(&b) => b,
                None => continue,
            },
            None => continue,
        };
        let parent_world = world_of_new.get(&parent).copied().unwrap_or(base_world.get(parent).copied().unwrap_or(Mat4::IDENTITY));
        let want = Mat4::from_translation(shift[d]) * donor_world[d];
        let (scale, rotation, translation) = (parent_world.inverse() * want).to_scale_rotation_translation();
        let src = &donor.nodes[d];
        base.nodes.push(NodeAsset { name: src.name.clone(), translation, rotation, scale, mesh: None, skin: None, light: None, children: Vec::new() });
        let n = base.nodes.len() - 1;
        base.nodes[parent].children.push(n);
        moved.insert(d, n);
        world_of_new.insert(n, want);
    }
    let world_now = rest_world(base);

    // the outfit's skin
    let mut joints: Vec<usize> = Vec::new();
    let mut joint_of: HashMap<usize, u8> = HashMap::new();
    let hips = base.humanoid.iter().find(|(b, _)| b == "hips").map(|(_, n)| *n).unwrap_or(0);
    let mut map_joint = |donor_node: usize, joints: &mut Vec<usize>| -> u8 {
        if let Some(&j) = joint_of.get(&donor_node) {
            return j;
        }
        // a bone the base doesn't have bends with the nearest one above it that it does
        let mut at = Some(donor_node);
        let mut base_node = hips;
        while let Some(d) = at {
            if let Some(&n) = moved.get(&d).or_else(|| base_by_name.get(&donor.nodes[d].name)) {
                base_node = n;
                break;
            }
            at = donor_parent[d];
        }
        let j = joints.iter().position(|&x| x == base_node).unwrap_or_else(|| {
            joints.push(base_node);
            joints.len() - 1
        }) as u8;
        joint_of.insert(donor_node, j);
        j
    };

    let mut image_of: HashMap<usize, usize> = HashMap::new();
    let mut material_of: HashMap<usize, usize> = HashMap::new();
    let mut new_parts = Vec::new();
    for &(k, pi, ni) in &pieces {
        let (data, mat) = &donor.meshes[k].parts[pi];
        let skin = &donor.skins[donor.nodes[ni].skin.unwrap_or(0)];
        let mut data = data.clone();
        crate::hair_parts::compact(&mut data);
        if data.joints.len() != data.vertices.len() || data.weights.len() != data.vertices.len() {
            continue;
        }
        for i in 0..data.vertices.len() {
            let (j, w) = (data.joints[i], data.weights[i]);
            let mut offset = Vec3::ZERO;
            let mut mapped = [0u8; 4];
            for c in 0..4 {
                let donor_node = skin.joints.get(j[c] as usize).copied().unwrap_or(0);
                offset += shift.get(donor_node).copied().unwrap_or(Vec3::ZERO) * w[c];
                mapped[c] = map_joint(donor_node, &mut joints);
            }
            let v = &mut data.vertices[i];
            v.pos = (Vec3::from(v.pos) + offset).into();
            data.joints[i] = mapped;
        }
        let new_mat = mat.map(|m| {
            *material_of.entry(m).or_insert_with(|| {
                let mut copy = donor.materials[m].clone();
                let mut img = |t: Option<usize>| {
                    t.map(|t| {
                        *image_of.entry(t).or_insert_with(|| {
                            base.images.push(donor.images[t].clone());
                            base.images.len() - 1
                        })
                    })
                };
                copy.texture = img(copy.texture);
                copy.normal_map = img(copy.normal_map);
                copy.metal_rough_map = img(copy.metal_rough_map);
                copy.emissive_map = img(copy.emissive_map);
                base.materials.push(copy);
                base.materials.len() - 1
            })
        });
        new_parts.push((data, new_mat));
    }
    if joints.len() > 255 {
        return Err(format!("the outfit bends with {} bones, more than 255", joints.len()));
    }
    let inverse_bind = joints.iter().map(|&n| world_now[n].inverse()).collect();
    base.skins.push(SkinAsset { joints, inverse_bind });
    let skin = base.skins.len() - 1;
    let count = new_parts.len();
    base.meshes.push(MeshAsset { name: "Outfit (part)".into(), parts: new_parts, morphs: vec![Vec::new(); count] });
    base.nodes.push(NodeAsset { name: "Outfit part".into(), translation: Vec3::ZERO, rotation: glam::Quat::IDENTITY, scale: Vec3::ONE, mesh: Some(base.meshes.len() - 1), skin: Some(skin), light: None, children: Vec::new() });
    base.roots.push(base.nodes.len() - 1);

    // the base's own clothes' swing chains go with its clothes; the donor's come across
    base.springs.retain(|c| !c.joints.iter().any(|j| base.nodes.get(j.node).is_some_and(|n| is_clothing_bone(&n.name))));
    let mut collider_of: HashMap<usize, usize> = HashMap::new();
    for chain in &donor.springs {
        if !chain.joints.iter().all(|j| moved.contains_key(&j.node)) {
            continue;
        }
        let mut joints = chain.joints.clone();
        for j in &mut joints {
            j.node = moved[&j.node];
        }
        let mut colliders = Vec::new();
        for &c in &chain.colliders {
            let Some(src) = donor.spring_colliders.get(c) else { continue };
            let Some(&node) = base_by_name.get(&donor.nodes[src.node].name) else { continue };
            let id = *collider_of.entry(c).or_insert_with(|| {
                let mut copy = *src;
                copy.node = node;
                base.spring_colliders.push(copy);
                base.spring_colliders.len() - 1
            });
            colliders.push(id);
        }
        base.springs.push(SpringChain { joints, colliders });
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clothing_is_known_by_name() {
        assert!(is_clothing("N00_010_01_Onepiece_00_CLOTH_01 (Instance)"));
        assert!(is_clothing("N00_008_01_Shoes_01_CLOTH (Instance)"));
        assert!(!is_clothing("N00_000_00_Body_00_SKIN (Instance)"));
        assert!(is_clothing_bone("J_Sec_L_SkirtSide0_01"));
        assert!(!is_clothing_bone("J_Sec_Hair1_01"));
        assert!(!is_clothing_bone("J_Sec_L_Bust1"));
        assert!(!is_clothing_bone("J_Bip_C_Hips"));
    }
}
