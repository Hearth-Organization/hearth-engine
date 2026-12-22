//! Something held in her right hand: a weapon or item Hearth Forge made (a .glb), its grip in her hand and its blade
//! (or top) pointing forward from it, bending with her hand as she moves. And the fit check: where an outfit's cloth
//! goes inside her body (it would clip when she moves).

use crate::hair_parts::rest_world;
use glam::{Mat4, Quat, Vec3};
use hearth_assets::{MeshAsset, ModelFile, NodeAsset, SkinAsset};

/// Puts `item` in her right hand, its `grip` (in the item's own space, metres) in her palm. False when she has no
/// right hand bone or the item has nothing to draw.
pub fn hold(file: &mut ModelFile, item: &ModelFile, grip: Vec3) -> bool {
    let Some(hand) = file.humanoid.iter().find(|(b, _)| b == "rightHand").map(|(_, n)| *n) else { return false };
    let world = rest_world(file);
    let item_world = rest_world(item);
    // the palm: a little past the hand bone, toward the fingers
    let palm = world[hand].w_axis.truncate() + world[hand].x_axis.truncate().normalize_or_zero() * -0.045 + Vec3::new(0.0, -0.01, 0.0);
    // the item's up (+Y: a blade, a staff's top) points the way she faces (+Z in a VRM)
    let turn = Mat4::from_translation(palm) * Mat4::from_quat(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)) * Mat4::from_translation(-grip);
    let image_base = file.images.len();
    file.images.extend(item.images.iter().cloned());
    let mat_base = file.materials.len();
    for m in &item.materials {
        let mut c = m.clone();
        c.name = format!("Held_{}", c.name);
        let shift = |t: Option<usize>| t.map(|t| t + image_base);
        c.texture = shift(c.texture);
        c.normal_map = shift(c.normal_map);
        c.metal_rough_map = shift(c.metal_rough_map);
        c.emissive_map = shift(c.emissive_map);
        file.materials.push(c);
    }
    let mut parts = Vec::new();
    for (ni, node) in item.nodes.iter().enumerate() {
        let Some(k) = node.mesh else { continue };
        let m = turn * item_world[ni];
        for (data, mat) in &item.meshes[k].parts {
            let mut d = data.clone();
            for v in &mut d.vertices {
                v.pos = m.transform_point3(Vec3::from(v.pos)).into();
                v.normal = m.transform_vector3(Vec3::from(v.normal)).normalize_or_zero().into();
            }
            d.joints = vec![[0; 4]; d.vertices.len()];
            d.weights = vec![[1.0, 0.0, 0.0, 0.0]; d.vertices.len()];
            parts.push((d, mat.map(|x| x + mat_base)));
        }
    }
    if parts.is_empty() {
        return false;
    }
    file.skins.push(SkinAsset { joints: vec![hand], inverse_bind: vec![world[hand].inverse()] });
    let skin = file.skins.len() - 1;
    let n = parts.len();
    file.meshes.push(MeshAsset { name: "Held".into(), parts, morphs: vec![Vec::new(); n] });
    file.nodes.push(NodeAsset { name: "Held".into(), translation: Vec3::ZERO, rotation: Quat::IDENTITY, scale: Vec3::ONE, mesh: Some(file.meshes.len() - 1), skin: Some(skin), light: None, children: Vec::new() });
    file.roots.push(file.nodes.len() - 1);
    true
}

/// Where an outfit's cloth goes inside her body: (how many cloth points, how many inside, where: [(part, how many)]).
/// A cloth point is inside when the nearest point of her skin faces away from it by more than 12 mm (half an inch). The parts are by
/// height on her body: chest, waist, hips, thighs, knees, calves, feet.
pub fn fit(file: &ModelFile) -> (usize, usize, Vec<(&'static str, usize)>) {
    let world = rest_world(file);
    let mut skin: Vec<(Vec3, Vec3)> = Vec::new();
    let mut cloth: Vec<Vec3> = Vec::new();
    for (ni, node) in file.nodes.iter().enumerate() {
        let Some(k) = node.mesh else { continue };
        for (data, mat) in &file.meshes[k].parts {
            let name = mat.and_then(|m| file.materials.get(m)).map(|m| m.name.to_ascii_lowercase()).unwrap_or_default();
            let is_skin = name.contains("body") && name.contains("skin");
            let is_cloth = crate::outfits::is_clothing(&name) && !name.contains("shoe") && !name.contains("accessory");
            if !is_skin && !is_cloth {
                continue;
            }
            // skinned meshes are drawn by their bones: their points are in the bind pose (world space here)
            let m = if node.skin.is_some() { Mat4::IDENTITY } else { world[ni] };
            for v in &data.vertices {
                let p = m.transform_point3(Vec3::from(v.pos));
                if is_skin {
                    skin.push((p, m.transform_vector3(Vec3::from(v.normal)).normalize_or_zero()));
                } else {
                    cloth.push(p);
                }
            }
        }
    }
    if skin.is_empty() || cloth.is_empty() {
        return (cloth.len(), 0, Vec::new());
    }
    // a grid of skin points (3 cm cells) for the nearest one
    let cell = 0.03f32;
    let key = |p: Vec3| ((p.x / cell).floor() as i32, (p.y / cell).floor() as i32, (p.z / cell).floor() as i32);
    let mut grid: std::collections::HashMap<(i32, i32, i32), Vec<usize>> = std::collections::HashMap::new();
    for (i, (p, _)) in skin.iter().enumerate() {
        grid.entry(key(*p)).or_default().push(i);
    }
    let (lo, hi) = skin.iter().fold((f32::MAX, f32::MIN), |(a, b), (p, _)| (a.min(p.y), b.max(p.y)));
    let height = (hi - lo).max(0.1);
    let part = |y: f32| -> &'static str {
        let t = (y - lo) / height;
        match t {
            t if t < 0.06 => "feet",
            t if t < 0.22 => "calves",
            t if t < 0.32 => "knees",
            t if t < 0.45 => "thighs",
            t if t < 0.55 => "hips",
            t if t < 0.64 => "waist",
            _ => "chest",
        }
    };
    let mut inside = 0;
    let mut by: Vec<(&'static str, usize)> = Vec::new();
    for c in &cloth {
        let (kx, ky, kz) = key(*c);
        let mut best: Option<(f32, usize)> = None;
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if let Some(list) = grid.get(&(kx + dx, ky + dy, kz + dz)) {
                        for &i in list {
                            let d = (skin[i].0 - *c).length_squared();
                            if best.map(|b| d < b.0).unwrap_or(true) {
                                best = Some((d, i));
                            }
                        }
                    }
                }
            }
        }
        let Some((_, i)) = best else { continue };
        if (*c - skin[i].0).dot(skin[i].1) < -0.012 {
            inside += 1;
            let p = part(c.y);
            match by.iter_mut().find(|(n, _)| *n == p) {
                Some(e) => e.1 += 1,
                None => by.push((p, 1)),
            }
        }
    }
    by.sort_by_key(|x| std::cmp::Reverse(x.1));
    (cloth.len(), inside, by)
}
