//! Body physics (Honey Select-style "soft body"): the chest and the rear move with her. VRoid characters have chest
//! bones (J_Sec_L_Bust1/2, J_Sec_R_Bust1/2) that the body is already weighted to: they get a spring. VRoid has no
//! rear bones, so two are added under the hips (J_Sec_L_Butt, J_Sec_R_Butt, each with a tip), and the skin and any
//! clothes there are weighted to them, softly fading out round each one, then they get springs too.
//! `soft` 0 is firm (stiff springs), 1 soft.

use std::collections::HashMap;

use glam::{Mat4, Vec3};
use hearth_assets::{ModelFile, NodeAsset, SpringChain, SpringJoint};

use crate::hair_parts::rest_world;

fn node_named(file: &ModelFile, name: &str) -> Option<usize> {
    file.nodes.iter().position(|n| n.name == name)
}

fn humanoid(file: &ModelFile, bone: &str) -> Option<usize> {
    file.humanoid.iter().find(|(b, _)| b == bone).map(|(_, n)| *n)
}

fn spring(node: usize, soft: f32, radius: f32) -> SpringJoint {
    // soft: weaker pull back to rest and less drag (it carries on moving), a touch of weight
    let soft = soft.clamp(0.0, 1.0);
    SpringJoint { node, hit_radius: radius, stiffness: 3.0 - soft * 2.6, gravity_power: 0.01 + soft * 0.02, gravity_dir: Vec3::NEG_Y, drag: 0.45 - soft * 0.36 }
}

fn smooth(x: f32) -> f32 {
    let t = x.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Adds the body physics. Gives what it did, for notes.
pub fn add(file: &mut ModelFile, bust_soft: f32, butt_soft: f32) -> Vec<String> {
    let mut said = Vec::new();
    // the chest: VRoid's bust bones, each chain from Bust1 down
    for side in ["L", "R"] {
        let Some(b1) = node_named(file, &format!("J_Sec_{side}_Bust1")) else { continue };
        let mut chain = vec![b1];
        let mut at = b1;
        while let Some(&c) = file.nodes[at].children.first() {
            chain.push(c);
            at = c;
        }
        if chain.len() < 2 {
            continue;
        }
        // its own spring settings replace any the model came with
        file.springs.retain(|s| !s.joints.iter().any(|j| chain.contains(&j.node)));
        file.springs.push(SpringChain { joints: chain.iter().map(|&n| spring(n, bust_soft, 0.02)).collect(), colliders: Vec::new() });
        said.push(format!("chest {side}"));
    }
    said.extend(clothes_follow_chest(file));
    if node_named(file, "J_Sec_L_Butt").is_none() {
        said.extend(add_rear(file, butt_soft));
    }
    said
}

/// Clothes from another character (an outfit part) are often bound to the chest bone alone, so the bust slider and
/// the chest physics would leave them behind. Each clothing vertex takes the bust weighting of the nearest point of
/// the body under it, so clothes fit and move with any chest.
fn clothes_follow_chest(file: &mut ModelFile) -> Vec<String> {
    let bust_nodes: Vec<usize> = (0..file.nodes.len()).filter(|&i| file.nodes[i].name.to_ascii_lowercase().contains("bust")).collect();
    if bust_nodes.is_empty() {
        return Vec::new();
    }
    // the body: each skin point with its bust weights (nodes), in a grid of 1.2-inch cells
    let cell = 0.03f32;
    let key = |p: Vec3| ((p.x / cell).floor() as i32, (p.y / cell).floor() as i32, (p.z / cell).floor() as i32);
    let mut grid: HashMap<(i32, i32, i32), Vec<(Vec3, Vec<(usize, f32)>)>> = HashMap::new();
    let mut body_skin = None;
    for node in &file.nodes {
        let (Some(k), Some(s)) = (node.mesh, node.skin) else { continue };
        for (data, mat) in &file.meshes[k].parts {
            let name = mat.and_then(|m| file.materials.get(m)).map(|m| m.name.to_ascii_lowercase()).unwrap_or_default();
            if !(name.contains("body") && name.contains("skin")) || data.joints.len() != data.vertices.len() {
                continue;
            }
            body_skin = Some(s);
            let joints = &file.skins[s].joints;
            let used = crate::drawn(data);
            for (i, v) in data.vertices.iter().enumerate().filter(|(i, _)| used[*i]) {
                let p = Vec3::from(v.pos);
                let busts: Vec<(usize, f32)> = (0..4).filter_map(|c| {
                    let n = *joints.get(data.joints[i][c] as usize)?;
                    (bust_nodes.contains(&n) && data.weights[i][c] > 0.0).then_some((n, data.weights[i][c]))
                }).collect();
                grid.entry(key(p)).or_default().push((p, busts));
            }
        }
    }
    let Some(body_skin) = body_skin else { return Vec::new() };
    let world = rest_world(file);
    let mut fitted = 0usize;
    for s in 0..file.skins.len() {
        if s == body_skin {
            continue;
        }
        let meshes: Vec<usize> = file.nodes.iter().filter(|n| n.skin == Some(s)).filter_map(|n| n.mesh).collect();
        for k in meshes {
            for pi in 0..file.meshes[k].parts.len() {
                let is_cloth = file.meshes[k].parts[pi].1.and_then(|m| file.materials.get(m)).is_some_and(|m| m.name.to_ascii_lowercase().contains("cloth"));
                if !is_cloth {
                    continue;
                }
                let n_verts = file.meshes[k].parts[pi].0.vertices.len();
                if file.meshes[k].parts[pi].0.joints.len() != n_verts || file.meshes[k].parts[pi].0.weights.len() != n_verts {
                    continue;
                }
                for i in 0..n_verts {
                    let p = Vec3::from(file.meshes[k].parts[pi].0.vertices[i].pos);
                    // the nearest body point within 3 inches
                    let (cx, cy, cz) = key(p);
                    let mut best: Option<(f32, &Vec<(usize, f32)>)> = None;
                    for dx in -2..=2 {
                        for dy in -2..=2 {
                            for dz in -2..=2 {
                                let Some(list) = grid.get(&(cx + dx, cy + dy, cz + dz)) else { continue };
                                for (q, busts) in list {
                                    let d = (*q - p).length_squared();
                                    if d < 0.075 * 0.075 && best.is_none_or(|(b, _)| d < b) {
                                        best = Some((d, busts));
                                    }
                                }
                            }
                        }
                    }
                    let Some((_, busts)) = best else { continue };
                    if busts.is_empty() {
                        continue;
                    }
                    let busts = busts.clone();
                    for (node, w) in busts {
                        // the bone into this skin if it isn't there yet
                        let j = match file.skins[s].joints.iter().position(|&x| x == node) {
                            Some(j) => j,
                            None => {
                                if file.skins[s].joints.len() >= 255 {
                                    continue;
                                }
                                file.skins[s].joints.push(node);
                                file.skins[s].inverse_bind.push(world[node].inverse());
                                file.skins[s].joints.len() - 1
                            }
                        } as u8;
                        let data = &mut file.meshes[k].parts[pi].0;
                        let (js, ws) = (&mut data.joints[i], &mut data.weights[i]);
                        if js.contains(&j) {
                            continue;
                        }
                        for x in ws.iter_mut() {
                            *x *= 1.0 - w;
                        }
                        let slot = (0..4).min_by(|&a, &b| ws[a].total_cmp(&ws[b])).unwrap_or(3);
                        js[slot] = j;
                        ws[slot] = w;
                        let sum: f32 = ws.iter().sum();
                        if sum > 0.0 {
                            for x in ws.iter_mut() {
                                *x /= sum;
                            }
                        }
                        fitted += 1;
                    }
                }
            }
        }
    }
    if fitted > 0 { vec![format!("{fitted} clothing points follow the chest")] } else { Vec::new() }
}

/// The rear: two new bones under the hips, the body weighted to them, and their springs.
fn add_rear(file: &mut ModelFile, soft: f32) -> Vec<String> {
    let (Some(hips), Some(leg_l), Some(leg_r)) = (humanoid(file, "hips"), humanoid(file, "leftUpperLeg"), humanoid(file, "rightUpperLeg")) else { return Vec::new() };
    let world = rest_world(file);
    let at = |n: usize| world[n].w_axis.truncate();
    let hips_at = at(hips);
    let legs_y = (at(leg_l).y + at(leg_r).y) * 0.5;
    // the skin's back surface behind each hip joint (the furthest back skin there): where the cheek is
    let mut skin_pts: Vec<Vec3> = Vec::new();
    for (k, mesh) in file.meshes.iter().enumerate() {
        let skinned = file.nodes.iter().any(|n| n.mesh == Some(k) && n.skin.is_some());
        if !skinned {
            continue;
        }
        for (data, mat) in &mesh.parts {
            let name = mat.and_then(|m| file.materials.get(m)).map(|m| m.name.to_ascii_lowercase()).unwrap_or_default();
            if !(name.contains("body") && name.contains("skin")) {
                continue;
            }
            let used = crate::drawn(data);
            skin_pts.extend(data.vertices.iter().zip(&used).filter(|(_, u)| **u).map(|(v, _)| Vec3::from(v.pos)));
        }
    }
    if skin_pts.is_empty() {
        return Vec::new();
    }
    let height = (hips_at.y - legs_y).abs().max(0.05);
    let mut added = Vec::new();
    let mut centres = Vec::new();
    for (side, leg) in [("L", leg_l), ("R", leg_r)] {
        let x = at(leg).x;
        let y = legs_y - height * 0.6;
        // furthest back skin near this spot (the body faces +z)
        let back = skin_pts.iter().filter(|p| (p.x - x).abs() < height * 0.8 && (p.y - y).abs() < height * 0.8).map(|p| p.z).fold(f32::MAX, f32::min);
        if back == f32::MAX || back > hips_at.z {
            continue;
        }
        let surface = Vec3::new(x * 0.95, y, back);
        let head = surface + Vec3::new(0.0, 0.0, height * 1.1);
        // the bone inside, its tip at the surface: it turns, so the surface moves
        let parent_world = world[hips];
        let local = parent_world.inverse() * Mat4::from_translation(head);
        let (scale, rotation, translation) = local.to_scale_rotation_translation();
        file.nodes.push(NodeAsset { name: format!("J_Sec_{side}_Butt"), translation, rotation, scale, mesh: None, skin: None, light: None, children: Vec::new() });
        let bone = file.nodes.len() - 1;
        file.nodes[hips].children.push(bone);
        let tip_local = (Mat4::from_translation(head)).inverse() * Mat4::from_translation(surface);
        let (s2, r2, t2) = tip_local.to_scale_rotation_translation();
        file.nodes.push(NodeAsset { name: format!("J_Sec_{side}_Butt_end"), translation: t2, rotation: r2, scale: s2, mesh: None, skin: None, light: None, children: Vec::new() });
        let tip = file.nodes.len() - 1;
        file.nodes[bone].children.push(tip);
        file.springs.push(SpringChain { joints: vec![spring(bone, soft, 0.03), spring(tip, soft, 0.03)], colliders: Vec::new() });
        centres.push((bone, surface, head));
        added.push(format!("rear {side}"));
    }
    if centres.is_empty() {
        return added;
    }
    // weight the skin and clothes round each cheek to its bone, in every skin that bends with the hips
    let world = rest_world(file);
    let radius = height * 1.25;
    let skins_with_hips: Vec<usize> = (0..file.skins.len()).filter(|&s| file.skins[s].joints.contains(&hips)).collect();
    for s in skins_with_hips {
        let mut slot: HashMap<usize, u8> = HashMap::new();
        for &(bone, _, _) in &centres {
            if file.skins[s].joints.len() >= 255 {
                break;
            }
            file.skins[s].joints.push(bone);
            file.skins[s].inverse_bind.push(world[bone].inverse());
            slot.insert(bone, (file.skins[s].joints.len() - 1) as u8);
        }
        let meshes: Vec<usize> = file.nodes.iter().filter(|n| n.skin == Some(s)).filter_map(|n| n.mesh).collect();
        for k in meshes {
            for (data, _) in file.meshes[k].parts.iter_mut() {
                if data.joints.len() != data.vertices.len() || data.weights.len() != data.vertices.len() {
                    continue;
                }
                for i in 0..data.vertices.len() {
                    let p = Vec3::from(data.vertices[i].pos);
                    if p.z > hips_at.z {
                        continue; // the front stays as it is
                    }
                    for &(bone, surface, _) in &centres {
                        let Some(&j) = slot.get(&bone) else { continue };
                        // an oval round the cheek: wider than tall, fading towards the hips and the thigh
                        let d = ((p - surface) * Vec3::new(1.0, 1.15, 0.8)).length() / radius;
                        let w = smooth(1.0 - d) * 0.85;
                        if w <= 0.01 {
                            continue;
                        }
                        let (js, ws) = (&mut data.joints[i], &mut data.weights[i]);
                        for x in ws.iter_mut() {
                            *x *= 1.0 - w;
                        }
                        // into the slot already this bone's, else the lightest
                        let k = js.iter().position(|&x| x == j).unwrap_or_else(|| (0..4).min_by(|&a, &b| ws[a].total_cmp(&ws[b])).unwrap_or(3));
                        if js[k] != j {
                            ws[k] = 0.0;
                            js[k] = j;
                        }
                        ws[k] += w;
                        let sum: f32 = ws.iter().sum();
                        if sum > 0.0 {
                            for x in ws.iter_mut() {
                                *x /= sum;
                            }
                        }
                    }
                }
            }
        }
    }
    added
}
