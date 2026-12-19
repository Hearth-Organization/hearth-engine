//! A garment Hearth Forge's AI made from words (a plain model: no bones, no body) put on her as a piece of her outfit:
//! placed over the part of her body it's for, sized to her, every point pushed out to just outside her skin, and given
//! the bones and weights of the nearest point of her body, so it moves with her. Its material is named for the piece
//! ("Forge_Tops_CLOTH"…), so the creator wears it as that piece of an outfit made of pieces.

use crate::hair_parts::rest_world;
use glam::{Mat4, Vec3};
use hearth_assets::{MaterialAsset, MeshAsset, ModelFile, NodeAsset};
use std::collections::HashMap;

/// The pieces a garment can be, and the part of her height each covers (0 her soles, 1 the top of her head).
fn span(piece: &str) -> (f32, f32) {
    match piece {
        "bottom" => (0.30, 0.56),
        "legs" => (0.02, 0.42),
        "feet" => (0.0, 0.07),
        "neck" => (0.80, 0.85),
        "head" => (0.86, 1.02),
        _ => (0.44, 0.83), // a top: from her hips to her shoulders
    }
}

fn material_name(piece: &str) -> &'static str {
    match piece {
        "bottom" => "Forge_Bottoms_CLOTH",
        "legs" => "Forge_Legwear_CLOTH",
        "feet" => "Forge_Shoes_CLOTH",
        "neck" => "Forge_Accessory_Neck_CLOTH",
        "head" => "Forge_Accessory_Hat_CLOTH",
        _ => "Forge_Tops_CLOTH",
    }
}

/// Her body's skin points (bind pose) with each one's outward facing, bones and weights (as node indices).
fn body(file: &ModelFile) -> Vec<(Vec3, Vec3, [usize; 4], [f32; 4])> {
    let mut out = Vec::new();
    for node in &file.nodes {
        let (Some(k), Some(s)) = (node.mesh, node.skin) else { continue };
        for (data, mat) in &file.meshes[k].parts {
            let name = mat.and_then(|m| file.materials.get(m)).map(|m| m.name.to_ascii_lowercase()).unwrap_or_default();
            if !(name.contains("body") && name.contains("skin")) || data.joints.len() != data.vertices.len() {
                continue;
            }
            let joints = &file.skins[s].joints;
            for (i, v) in data.vertices.iter().enumerate() {
                let j = data.joints[i].map(|x| joints.get(x as usize).copied().unwrap_or(0));
                out.push((Vec3::from(v.pos), Vec3::from(v.normal).normalize_or_zero(), j, data.weights[i]));
            }
        }
    }
    out
}

/// Puts `garment` on `file` as `piece` ("top", "bottom", "legs", "feet", "neck", "head"); her own clothing of that
/// piece goes. False when she has no body skin or the garment has nothing to draw.
pub fn wear(file: &mut ModelFile, garment: &ModelFile, piece: &str) -> bool {
    let skin = body(file);
    if skin.is_empty() {
        return false;
    }
    // the garment's points in its own space, its parts and materials
    let gw = rest_world(garment);
    let mut parts: Vec<(hearth_render::MeshData, Option<usize>)> = Vec::new();
    for (ni, node) in garment.nodes.iter().enumerate() {
        let Some(k) = node.mesh else { continue };
        for (data, mat) in &garment.meshes[k].parts {
            let mut d = data.clone();
            crate::hair_parts::compact(&mut d);
            for v in &mut d.vertices {
                v.pos = gw[ni].transform_point3(Vec3::from(v.pos)).into();
                v.normal = gw[ni].transform_vector3(Vec3::from(v.normal)).normalize_or_zero().into();
            }
            parts.push((d, *mat));
        }
    }
    let all: Vec<Vec3> = parts.iter().flat_map(|(d, _)| d.vertices.iter().map(|v| Vec3::from(v.pos))).collect();
    if all.is_empty() {
        return false;
    }
    let lo = all.iter().fold(Vec3::splat(f32::MAX), |a, p| a.min(*p));
    let hi = all.iter().fold(Vec3::splat(f32::MIN), |a, p| a.max(*p));
    // her body: its height, and the width and depth of the part the piece covers
    let (blo, bhi) = skin.iter().fold((f32::MAX, f32::MIN), |(a, b), (p, ..)| (a.min(p.y), b.max(p.y)));
    let h = (bhi - blo).max(0.1);
    let (s0, s1) = span(piece);
    let (y0, y1) = (blo + h * s0, blo + h * s1);
    let band: Vec<&(Vec3, Vec3, [usize; 4], [f32; 4])> = skin.iter().filter(|(p, ..)| p.y >= y0 && p.y <= y1).collect();
    if band.is_empty() {
        return false;
    }
    let blo3 = band.iter().fold(Vec3::splat(f32::MAX), |a, (p, ..)| a.min(*p));
    let bhi3 = band.iter().fold(Vec3::splat(f32::MIN), |a, (p, ..)| a.max(*p));
    let centre = Vec3::new((blo3.x + bhi3.x) / 2.0, y0, (blo3.z + bhi3.z) / 2.0);
    // the garment sized to her: its width and depth a little more than hers there, its height the piece's
    let size = (hi - lo).max(Vec3::splat(1e-4));
    let want = Vec3::new((bhi3.x - blo3.x) * 1.1, y1 - y0, (bhi3.z - blo3.z) * 1.15);
    let k = Vec3::new(want.x / size.x, want.y / size.y, want.z / size.z);
    let place = |p: Vec3| -> Vec3 { Vec3::new(centre.x + (p.x - (lo.x + hi.x) / 2.0) * k.x, centre.y + (p.y - lo.y) * k.y, centre.z + (p.z - (lo.z + hi.z) / 2.0) * k.z) };
    // a grid of her skin points (3 cm) for the nearest one
    let cell = 0.03f32;
    let key = |p: Vec3| ((p.x / cell).floor() as i32, (p.y / cell).floor() as i32, (p.z / cell).floor() as i32);
    let mut grid: HashMap<(i32, i32, i32), Vec<usize>> = HashMap::new();
    for (i, (p, ..)) in skin.iter().enumerate() {
        grid.entry(key(*p)).or_default().push(i);
    }
    let nearest = |p: Vec3| -> Option<usize> {
        let (kx, ky, kz) = key(p);
        for r in 1..=6 {
            let mut best: Option<(f32, usize)> = None;
            for dx in -r..=r {
                for dy in -r..=r {
                    for dz in -r..=r {
                        if let Some(list) = grid.get(&(kx + dx, ky + dy, kz + dz)) {
                            for &i in list {
                                let d = (skin[i].0 - p).length_squared();
                                if best.map(|b| d < b.0).unwrap_or(true) {
                                    best = Some((d, i));
                                }
                            }
                        }
                    }
                }
            }
            if let Some((_, i)) = best {
                return Some(i);
            }
        }
        None
    };
    // its bones: her body's, by node; the skin made for them
    let mut joints: Vec<usize> = Vec::new();
    let slot = |n: usize, joints: &mut Vec<usize>| -> u8 {
        let i = joints.iter().position(|&x| x == n).unwrap_or_else(|| {
            joints.push(n);
            joints.len() - 1
        });
        i.min(255) as u8
    };
    let gap = 0.008; // a third of an inch off her skin
    for (d, _) in parts.iter_mut() {
        d.joints = Vec::with_capacity(d.vertices.len());
        d.weights = Vec::with_capacity(d.vertices.len());
        for v in d.vertices.iter_mut() {
            let mut p = place(Vec3::from(v.pos));
            let (mut jj, mut ww) = ([0u8; 4], [1.0, 0.0, 0.0, 0.0]);
            if let Some(i) = nearest(p) {
                let (sp, sn, sj, sw) = skin[i];
                // pushed out to just outside her skin where it would be inside
                let out = (p - sp).dot(sn);
                if out < gap {
                    p += sn * (gap - out);
                }
                for c in 0..4 {
                    jj[c] = slot(sj[c], &mut joints);
                }
                ww = sw;
            }
            v.pos = p.into();
            d.joints.push(jj);
            d.weights.push(ww);
        }
    }
    if joints.len() > 255 {
        return false;
    }
    // her own clothing of this piece goes; the garment's materials are named for the piece
    let gone: Vec<bool> = file.materials.iter().map(|m| crate::outfits::is_clothing(&m.name) && crate::outfits::piece_of(&m.name) == piece).collect();
    for mesh in file.meshes.iter_mut() {
        let keep: Vec<bool> = mesh.parts.iter().map(|(_, m)| !m.is_some_and(|m| gone.get(m).copied().unwrap_or(false))).collect();
        let mut kk = keep.iter();
        mesh.parts.retain(|_| *kk.next().unwrap());
        let mut kk = keep.iter();
        if mesh.morphs.len() == keep.len() {
            mesh.morphs.retain(|_| *kk.next().unwrap());
        }
    }
    let image_base = file.images.len();
    file.images.extend(garment.images.iter().cloned());
    let mut mat_of: HashMap<usize, usize> = HashMap::new();
    for (_, mat) in parts.iter_mut() {
        let src = mat.and_then(|m| garment.materials.get(m)).cloned().unwrap_or_else(MaterialAsset::default);
        let key = mat.unwrap_or(usize::MAX);
        let id = *mat_of.entry(key).or_insert_with(|| {
            let mut c = src.clone();
            c.name = format!("{}_{}", material_name(piece), mat_of_len(&file.materials));
            let shift = |t: Option<usize>| t.map(|t| t + image_base);
            c.texture = shift(c.texture);
            c.normal_map = shift(c.normal_map);
            c.metal_rough_map = shift(c.metal_rough_map);
            c.emissive_map = shift(c.emissive_map);
            c.double_sided = true;
            file.materials.push(c);
            file.materials.len() - 1
        });
        *mat = Some(id);
    }
    let world = rest_world(file);
    let inverse_bind = joints.iter().map(|&n| world[n].inverse()).collect::<Vec<Mat4>>();
    file.skins.push(hearth_assets::SkinAsset { joints, inverse_bind });
    let skin_id = file.skins.len() - 1;
    let n = parts.len();
    file.meshes.push(MeshAsset { name: format!("Forge {piece}"), parts, morphs: vec![Vec::new(); n] });
    file.nodes.push(NodeAsset { name: format!("Forge {piece}"), translation: Vec3::ZERO, rotation: glam::Quat::IDENTITY, scale: Vec3::ONE, mesh: Some(file.meshes.len() - 1), skin: Some(skin_id), light: None, children: Vec::new() });
    file.roots.push(file.nodes.len() - 1);
    true
}

fn mat_of_len(m: &[MaterialAsset]) -> usize {
    m.len()
}

#[cfg(test)]
mod tests {
    #[test]
    fn each_piece_has_its_own_part_of_her() {
        for p in ["top", "bottom", "legs", "feet", "neck", "head"] {
            let (a, b) = super::span(p);
            assert!(a < b, "{p}");
            assert_eq!(crate::outfits::piece_of(super::material_name(p)), p, "{p}");
        }
    }
}
