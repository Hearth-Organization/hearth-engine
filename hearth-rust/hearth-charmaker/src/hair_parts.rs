//! Hair parts: hand-made hair moved from one VRoid character onto another. Every VRoid character has the same
//! skeleton (J_Bip_* bones), its hair as its own parts with its own swing bones (J_Sec_Hair*) and spring settings, so
//! the hair of a donor (a VRoid preset character, or one the player made) can be put on any base: its meshes, its
//! bones (placed on the base's head), its pictures and anime materials, and its swing.

use std::collections::HashMap;

use glam::{Mat4, Vec3};
use hearth_assets::{MeshAsset, ModelFile, NodeAsset, SkinAsset, SpringChain};

fn is_hair_material(name: &str) -> bool {
    name.to_ascii_lowercase().contains("hair")
}

/// Whether a node is one of the hair's own bones (VRoid: J_Sec_Hair…, and anything under them).
fn is_hair_bone(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.contains("hair") && (n.starts_with("j_sec") || n.contains("_hair"))
}

/// Each node's place at rest, from the roots down.
pub fn rest_world(file: &ModelFile) -> Vec<Mat4> {
    let mut world = vec![Mat4::IDENTITY; file.nodes.len()];
    let mut todo: Vec<(usize, Mat4)> = file.roots.iter().map(|&r| (r, Mat4::IDENTITY)).collect();
    while let Some((n, parent)) = todo.pop() {
        let node = &file.nodes[n];
        let w = parent * Mat4::from_scale_rotation_translation(node.scale, node.rotation, node.translation);
        world[n] = w;
        todo.extend(node.children.iter().map(|&c| (c, w)));
    }
    world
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

fn head_of(file: &ModelFile) -> Option<usize> {
    file.humanoid.iter().find(|(b, _)| b == "head").map(|(_, n)| *n).or_else(|| file.nodes.iter().position(|n| n.name.to_ascii_lowercase().contains("head")))
}

/// The skull in the head bone's own space: the box around the skin that only the head bends (not hair, eyes or
/// mouth insides), so hair made for one head can be fitted to another.
pub fn head_box(file: &ModelFile, head: usize, world: &[Mat4]) -> Option<(Vec3, Vec3)> {
    let to_head = world[head].inverse();
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    let mut any = false;
    for node in &file.nodes {
        let (Some(k), Some(s)) = (node.mesh, node.skin) else { continue };
        let Some(skin) = file.skins.get(s) else { continue };
        let Some(hj) = skin.joints.iter().position(|&j| j == head) else { continue };
        for (data, mat) in &file.meshes[k].parts {
            let name = mat.and_then(|m| file.materials.get(m)).map(|m| m.name.to_ascii_lowercase()).unwrap_or_default();
            if !(name.contains("skin") || name.contains("face")) || name.contains("hair") {
                continue;
            }
            let mut used = vec![false; data.vertices.len()];
            for &i in &data.indices {
                if let Some(u) = used.get_mut(i as usize) {
                    *u = true;
                }
            }
            for (i, v) in data.vertices.iter().enumerate() {
                let (Some(j), Some(w)) = (data.joints.get(i), data.weights.get(i)) else { continue };
                if !used[i] || j[0] as usize != hj || w[0] < 0.9 {
                    continue;
                }
                let p = to_head.transform_point3(Vec3::from(v.pos));
                lo = lo.min(p);
                hi = hi.max(p);
                any = true;
            }
        }
    }
    any.then_some((lo, hi))
}

/// Keeps only the vertices a part draws (VRoid's merged meshes give every part the whole mesh's vertex list).
pub fn compact(data: &mut hearth_render::MeshData) {
    let n = data.vertices.len();
    let mut new_index = vec![u32::MAX; n];
    let mut keep = Vec::new();
    for i in data.indices.iter_mut() {
        let old = *i as usize;
        if old >= n {
            continue;
        }
        if new_index[old] == u32::MAX {
            new_index[old] = keep.len() as u32;
            keep.push(old);
        }
        *i = new_index[old];
    }
    fn pick<T: Copy>(v: &mut Vec<T>, keep: &[usize], n: usize) {
        if v.len() == n {
            *v = keep.iter().map(|&k| v[k]).collect();
        }
    }
    pick(&mut data.vertices, &keep, n);
    pick(&mut data.joints, &keep, n);
    pick(&mut data.weights, &keep, n);
}

/// A picture's average colour where it's painted (sRGB 0..1) and how colourful it is (0 gray .. 1 full).
fn average(img: &hearth_assets::Image) -> Option<([f32; 3], f32)> {
    let (mut sum, mut n) = ([0.0f32; 3], 0.0f32);
    for p in img.rgba.chunks(4).step_by(7).filter(|p| p[3] > 128) {
        for k in 0..3 {
            sum[k] += p[k] as f32 / 255.0;
        }
        n += 1.0;
    }
    if n < 1.0 {
        return None;
    }
    let avg = sum.map(|s| s / n);
    let (hi, lo) = (avg[0].max(avg[1]).max(avg[2]), avg[0].min(avg[1]).min(avg[2]));
    Some((avg, if hi > 0.0 { (hi - lo) / hi } else { 0.0 }))
}

/// Some VRoid hair has a layer with a plain gray picture (its underside) that reads as an odd gray-green: it's
/// tinted to the rest of the hair's colour.
fn match_gray_layers(file: &mut ModelFile, mats: &[usize]) {
    let pics: Vec<usize> = mats.iter().filter_map(|&m| file.materials.get(m).and_then(|m| m.texture)).collect();
    let stats: Vec<(usize, [f32; 3], f32)> = pics.iter().filter_map(|&t| file.images.get(t).and_then(average).map(|(a, s)| (t, a, s))).collect();
    let Some(&(_, main, main_sat)) = stats.iter().max_by(|a, b| a.2.total_cmp(&b.2)) else { return };
    if main_sat < 0.15 {
        return; // gray or white hair: nothing stands out
    }
    for &(t, _, sat) in &stats {
        if sat < 0.08 {
            if let Some(img) = file.images.get_mut(t) {
                crate::colors::repaint(&mut img.rgba, main, crate::colors::How::Tint);
            }
        }
    }
}

/// Takes the base's own hair off (its hair parts; its hair bones stay, they move nothing).
pub fn remove_hair(file: &mut ModelFile) {
    let hair_mats: Vec<bool> = file.materials.iter().map(|m| is_hair_material(&m.name)).collect();
    for mesh in file.meshes.iter_mut() {
        let keep: Vec<bool> = mesh.parts.iter().map(|(_, m)| !m.is_some_and(|m| hair_mats.get(m).copied().unwrap_or(false))).collect();
        let mut k = keep.iter();
        mesh.parts.retain(|_| *k.next().unwrap());
        let mut k = keep.iter();
        if mesh.morphs.len() == keep.len() {
            mesh.morphs.retain(|_| *k.next().unwrap());
        }
    }
}

/// Keeps only a character's hair in front (the fringe and the locks framing the face), or only what's behind: whole
/// locks, by which side of the head they hang on. The painted scalp counts as behind.
pub fn half(file: &mut ModelFile, front: bool) {
    let Some(head) = head_of(file) else { return };
    let world = rest_world(file);
    let to_head = world[head].inverse();
    let middle = head_box(file, head, &world).map(|(lo, hi)| (lo + hi) * 0.5).unwrap_or(Vec3::ZERO);
    let materials: Vec<String> = file.materials.iter().map(|m| m.name.to_ascii_lowercase()).collect();
    for mesh in &mut file.meshes {
        for (data, mat) in &mut mesh.parts {
            let Some(name) = mat.and_then(|m| materials.get(m)).filter(|n| is_hair_material(n)) else { continue };
            if name.contains("hairback") {
                if front {
                    data.indices.clear();
                }
                continue;
            }
            // locks: corners joined by triangles, or standing at the same spot
            let n = data.vertices.len();
            let mut up: Vec<u32> = (0..n as u32).collect();
            fn root(up: &mut [u32], mut i: u32) -> u32 {
                while up[i as usize] != i {
                    up[i as usize] = up[up[i as usize] as usize];
                    i = up[i as usize];
                }
                i
            }
            let mut at: HashMap<[i32; 3], u32> = HashMap::new();
            for t in data.indices.chunks_exact(3) {
                for &i in t {
                    let p = data.vertices[i as usize].pos.map(|x| (x * 20_000.0).round() as i32);
                    let same = *at.entry(p).or_insert(i);
                    let (a, b, c) = (root(&mut up, i), root(&mut up, same), root(&mut up, t[0]));
                    up[a as usize] = c;
                    up[b as usize] = c;
                }
            }
            let mut sum: HashMap<u32, (Vec3, f32)> = HashMap::new();
            for &i in &data.indices {
                let k = root(&mut up, i);
                let e = sum.entry(k).or_insert((Vec3::ZERO, 0.0));
                e.0 += to_head.transform_point3(Vec3::from(data.vertices[i as usize].pos));
                e.1 += 1.0;
            }
            let ahead: HashMap<u32, bool> = sum.into_iter().map(|(k, (p, n))| (k, (p / n).z > middle.z + 0.012)).collect();
            let kept: Vec<u32> = data.indices.chunks_exact(3).filter(|t| ahead.get(&root(&mut up, t[0])) == Some(&front)).flatten().copied().collect();
            data.indices = kept;
        }
    }
    for mesh in &mut file.meshes {
        let keep: Vec<bool> = mesh.parts.iter().map(|(d, m)| !d.indices.is_empty() || !m.and_then(|m| materials.get(m)).is_some_and(|n| is_hair_material(n))).collect();
        if mesh.morphs.len() == keep.len() {
            let mut k = keep.iter();
            mesh.morphs.retain(|_| *k.next().unwrap());
        }
        let mut k = keep.iter();
        mesh.parts.retain(|_| *k.next().unwrap());
    }
}

/// A new head of hair from two hand-made ones: `front`'s fringe with `back`'s hair behind. Gives back `back`'s
/// character wearing it, to take the hair from (`transplant`).
pub fn mix(mut front: ModelFile, mut back: ModelFile) -> Result<ModelFile, String> {
    half(&mut front, true);
    half(&mut back, false);
    for m in front.materials.iter_mut().filter(|m| is_hair_material(&m.name)) {
        m.name = format!("Front_{}", m.name);
    }
    add(&mut back, &front, false)?;
    Ok(back)
}

/// Puts the donor's hair on the base in place of the base's own: gives how many hair parts were moved.
pub fn transplant(base: &mut ModelFile, donor: &ModelFile) -> Result<usize, String> {
    add(base, donor, true)
}

fn add(base: &mut ModelFile, donor: &ModelFile, instead: bool) -> Result<usize, String> {
    let base_head = head_of(base).ok_or("the base has no head bone")?;
    let donor_head = head_of(donor).ok_or("the donor has no head bone")?;
    let base_world = rest_world(base);
    let donor_world = rest_world(donor);
    // from the donor's head to the base's: the hair sits on the base's head as it sat on the donor's, grown or shrunk
    // to the base's skull (a sample's short hair would hide inside a bigger head)
    let fit = match (head_box(base, base_head, &base_world), head_box(donor, donor_head, &donor_world)) {
        (Some((bl, bh)), Some((dl, dh))) => {
            let (bs, ds) = (bh - bl, dh - dl);
            let scale = (bs / ds.max(Vec3::splat(1e-4))).clamp(Vec3::splat(0.6), Vec3::splat(1.8));
            // the skull's centre lines up too
            let (bc, dc) = ((bl + bh) * 0.5, (dl + dh) * 0.5);
            Mat4::from_translation(bc) * Mat4::from_scale(scale) * Mat4::from_translation(-dc)
        }
        _ => Mat4::IDENTITY,
    };
    let to_base = base_world[base_head] * fit * donor_world[donor_head].inverse();
    let donor_parent = parents(donor);

    // the donor's hair parts: (mesh, part, the node that draws it)
    let mut parts = Vec::new();
    for (ni, node) in donor.nodes.iter().enumerate() {
        let Some(k) = node.mesh else { continue };
        for (pi, (_, mat)) in donor.meshes[k].parts.iter().enumerate() {
            if mat.and_then(|m| donor.materials.get(m)).is_some_and(|m| is_hair_material(&m.name)) {
                parts.push((k, pi, ni));
            }
        }
    }
    if parts.is_empty() {
        return Err("the donor has no hair parts".into());
    }
    if instead {
        remove_hair(base);
    }

    // the donor's hair bones come across, under the base's head (or the bone matching their parent by name)
    let base_by_name: HashMap<String, usize> = base.nodes.iter().enumerate().map(|(i, n)| (n.name.clone(), i)).collect();
    let mut moved: HashMap<usize, usize> = HashMap::new();
    let mut order: Vec<usize> = (0..donor.nodes.len()).filter(|&i| is_hair_bone(&donor.nodes[i].name)).collect();
    // parents before children
    order.sort_by_key(|&i| {
        let mut depth = 0;
        let mut at = donor_parent[i];
        while let Some(p) = at {
            depth += 1;
            at = donor_parent[p];
        }
        depth
    });
    for &d in &order {
        let src = &donor.nodes[d];
        let parent = match donor_parent[d] {
            Some(p) if moved.contains_key(&p) => moved[&p],
            Some(p) => base_by_name.get(&donor.nodes[p].name).copied().unwrap_or(base_head),
            None => base_head,
        };
        base.nodes.push(NodeAsset { name: src.name.clone(), translation: src.translation, rotation: src.rotation, scale: src.scale, mesh: None, skin: None, light: None, children: Vec::new() });
        let n = base.nodes.len() - 1;
        base.nodes[parent].children.push(n);
        moved.insert(d, n);
    }
    // each moved bone where its donor bone was, carried onto the base's head (positions fitted, turns kept)
    let turn = to_base.to_scale_rotation_translation().1;
    let mut placed: HashMap<usize, Mat4> = HashMap::new();
    let mut base_world_now = rest_world(base);
    for &d in &order {
        let n = moved[&d];
        let (_, r, t) = donor_world[d].to_scale_rotation_translation();
        let want = Mat4::from_rotation_translation(turn * r, to_base.transform_point3(t));
        let parent = donor_parent[d].and_then(|p| moved.get(&p)).and_then(|p| placed.get(p).copied()).unwrap_or_else(|| {
            let p = base.nodes.iter().position(|x| x.children.contains(&n)).unwrap_or(base_head);
            base_world_now[p]
        });
        let (sc, rot, tr) = (parent.inverse() * want).to_scale_rotation_translation();
        let node = &mut base.nodes[n];
        (node.scale, node.rotation, node.translation) = (sc, rot, tr);
        placed.insert(n, want);
        base_world_now[n] = want;
    }
    let world_now = rest_world(base);

    // the hair's skin: every bone the hair parts bend with, as the base's nodes
    let mut joints: Vec<usize> = Vec::new();
    let mut joint_of: HashMap<usize, u8> = HashMap::new();
    let mut map_joint = |donor_node: usize, joints: &mut Vec<usize>| -> u8 {
        if let Some(&j) = joint_of.get(&donor_node) {
            return j;
        }
        let base_node = moved.get(&donor_node).copied().or_else(|| base_by_name.get(&donor.nodes[donor_node].name).copied()).unwrap_or(base_head);
        let j = match joints.iter().position(|&x| x == base_node) {
            Some(j) => j as u8,
            None => {
                joints.push(base_node);
                (joints.len() - 1) as u8
            }
        };
        joint_of.insert(donor_node, j);
        j
    };

    // pictures and materials the hair uses, copied once each
    let mut image_of: HashMap<usize, usize> = HashMap::new();
    let mut material_of: HashMap<usize, usize> = HashMap::new();
    let mut copy_image = |i: usize, base: &mut ModelFile| -> usize {
        *image_of.entry(i).or_insert_with(|| {
            base.images.push(donor.images[i].clone());
            base.images.len() - 1
        })
    };

    let mut new_parts = Vec::new();
    for &(k, pi, ni) in &parts {
        let (data, mat) = &donor.meshes[k].parts[pi];
        let mut data = data.clone();
        compact(&mut data);
        let skin = donor.nodes[ni].skin.and_then(|s| donor.skins.get(s));
        for (v, j) in data.vertices.iter_mut().zip(data.joints.iter_mut()) {
            v.pos = to_base.transform_point3(Vec3::from(v.pos)).into();
            v.normal = to_base.transform_vector3(Vec3::from(v.normal)).normalize_or_zero().into();
            if let Some(skin) = skin {
                for jj in j.iter_mut() {
                    let donor_node = skin.joints.get(*jj as usize).copied().unwrap_or(donor_head);
                    *jj = map_joint(donor_node, &mut joints);
                }
            }
        }
        if skin.is_none() || data.joints.len() != data.vertices.len() {
            // a part that doesn't bend: all of it on the head
            let h = map_joint(donor_head, &mut joints);
            data.joints = vec![[h, 0, 0, 0]; data.vertices.len()];
            data.weights = vec![[1.0, 0.0, 0.0, 0.0]; data.vertices.len()];
        }
        let new_mat = mat.map(|m| {
            *material_of.entry(m).or_insert_with(|| {
                let mut copy = donor.materials[m].clone();
                copy.texture = copy.texture.map(|t| copy_image(t, base));
                copy.normal_map = copy.normal_map.map(|t| copy_image(t, base));
                copy.metal_rough_map = copy.metal_rough_map.map(|t| copy_image(t, base));
                copy.emissive_map = copy.emissive_map.map(|t| copy_image(t, base));
                base.materials.push(copy);
                base.materials.len() - 1
            })
        });
        new_parts.push((data, new_mat));
    }
    match_gray_layers(base, &material_of.values().copied().collect::<Vec<_>>());
    if joints.len() > 255 {
        return Err(format!("the hair bends with {} bones, more than 255", joints.len()));
    }
    let inverse_bind = joints.iter().map(|&n| world_now[n].inverse()).collect();
    base.skins.push(SkinAsset { joints, inverse_bind });
    let skin = base.skins.len() - 1;
    let count = new_parts.len();
    let morphs = vec![Vec::new(); count];
    base.meshes.push(MeshAsset { name: "Hair (part)".into(), parts: new_parts, morphs });
    base.nodes.push(NodeAsset { name: "Hair part".into(), translation: Vec3::ZERO, rotation: glam::Quat::IDENTITY, scale: Vec3::ONE, mesh: Some(base.meshes.len() - 1), skin: Some(skin), light: None, children: Vec::new() });
    base.roots.push(base.nodes.len() - 1);

    // the donor's swing: its chains of hair bones, and the colliders they hit (on the base's matching bones)
    let mut collider_of: HashMap<usize, usize> = HashMap::new();
    for chain in donor.springs.iter() {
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
    fn hair_bones_are_known_by_name() {
        assert!(is_hair_bone("J_Sec_Hair1_01"));
        assert!(is_hair_bone("J_Sec_Hair3_04_end"));
        assert!(!is_hair_bone("J_Bip_C_Head"));
        assert!(!is_hair_bone("J_Sec_L_Bust1"));
        assert!(is_hair_material("N00_000_Hair_00_HAIR_01 (Instance)"));
    }
}
