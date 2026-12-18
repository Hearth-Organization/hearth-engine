//! Body sliders on a base model (a VRM from VRoid Studio or the creator's own bases), the way Skyrim's and Fallout
//! 4's creators reshape their bases: each humanoid bone gets a length and a thickness (width and depth), the
//! skeleton is rebuilt from them and every vertex moves with the bones it's weighted to, so the reshaped model still
//! bends, swings and animates as before. Face shapes, expressions and hair come along (hair grows with the head).

use glam::{Mat3, Mat4, Quat, Vec3};
use hearth_assets::ModelFile;

/// The body sliders: 1.0 is the base as made; 0.8 is 20% less, 1.2 is 20% more.
#[derive(Clone, Debug)]
pub struct Body {
    pub height: f32,
    pub head: f32,
    pub neck: f32,
    pub shoulders: f32,
    pub chest: f32,
    pub waist: f32,
    pub hips: f32,
    pub torso: f32,
    pub arms: f32,
    pub arm_thickness: f32,
    pub hands: f32,
    pub legs: f32,
    pub thighs: f32,
    pub calves: f32,
    pub feet: f32,
    /// Fallout's triangle: thin (below 1) to heavy (above 1), and muscle.
    pub weight: f32,
    pub muscle: f32,
}

impl Default for Body {
    fn default() -> Self {
        Body {
            height: 1.0,
            head: 1.0,
            neck: 1.0,
            shoulders: 1.0,
            chest: 1.0,
            waist: 1.0,
            hips: 1.0,
            torso: 1.0,
            arms: 1.0,
            arm_thickness: 1.0,
            hands: 1.0,
            legs: 1.0,
            thighs: 1.0,
            calves: 1.0,
            feet: 1.0,
            weight: 1.0,
            muscle: 1.0,
        }
    }
}

impl Body {
    /// Some starting points (the creator's presets).
    pub fn preset(name: &str) -> Body {
        let b = Body::default();
        match name {
            "tall" => Body { height: 1.1, legs: 1.08, neck: 1.05, head: 0.95, ..b },
            "petite" => Body { height: 0.9, head: 1.08, legs: 0.95, shoulders: 0.92, hips: 0.95, ..b },
            "athletic" => Body { height: 1.04, shoulders: 1.12, arm_thickness: 1.12, thighs: 1.1, calves: 1.1, waist: 0.95, muscle: 1.15, ..b },
            "curvy" => Body { hips: 1.18, thighs: 1.15, waist: 0.9, chest: 1.08, weight: 1.05, ..b },
            "heavy" => Body { weight: 1.3, waist: 1.25, chest: 1.1, hips: 1.12, thighs: 1.15, arm_thickness: 1.2, ..b },
            "young" => Body { height: 0.82, head: 1.15, legs: 0.9, torso: 0.95, shoulders: 0.88, hips: 0.9, ..b },
            _ => b,
        }
    }
}

/// A bone's change: how much longer along itself, and how much wider and deeper across it.
#[derive(Clone, Copy, Debug)]
struct Change {
    length: f32,
    width: f32,
    depth: f32,
}

impl Change {
    fn even(k: f32) -> Change {
        Change { length: k, width: k, depth: k }
    }
}

fn changes(b: &Body, bone: &str) -> Option<Change> {
    let thin = b.weight;
    let limb = |t: f32| t * thin.sqrt() * b.muscle.sqrt();
    let side = bone.strip_prefix("left").or_else(|| bone.strip_prefix("right"));
    Some(match (bone, side) {
        ("hips", _) => Change { length: b.torso, width: b.hips * thin.sqrt(), depth: b.hips.sqrt() * thin.sqrt() },
        ("spine", _) => Change { length: b.torso, width: b.waist * thin, depth: b.waist.sqrt() * thin },
        ("chest", _) => Change { length: b.torso, width: b.chest * thin.sqrt(), depth: b.chest * thin.sqrt() },
        ("upperChest", _) => Change { length: b.torso, width: b.chest.sqrt() * b.muscle.sqrt(), depth: b.chest.sqrt() },
        ("neck", _) => Change { length: b.neck, width: b.muscle.sqrt(), depth: b.muscle.sqrt() },
        ("head", _) => Change::even(b.head),
        (_, Some("Shoulder")) => Change { length: b.shoulders, width: b.muscle.sqrt(), depth: b.muscle.sqrt() },
        (_, Some("UpperArm")) | (_, Some("LowerArm")) => Change { length: b.arms, width: limb(b.arm_thickness), depth: limb(b.arm_thickness) },
        (_, Some("Hand")) => Change::even(b.hands),
        (_, Some("UpperLeg")) => Change { length: b.legs, width: limb(b.thighs), depth: limb(b.thighs) },
        (_, Some("LowerLeg")) => Change { length: b.legs, width: limb(b.calves), depth: limb(b.calves) },
        (_, Some("Foot")) | (_, Some("Toes")) => Change::even(b.feet),
        _ => return None,
    })
}

/// The base reshaped by the sliders. Feet stay on the ground (the model's lowest foot point keeps its height).
pub fn reshape(base: &ModelFile, body: &Body) -> ModelFile {
    let mut file = base.clone();
    let n = file.nodes.len();
    let parent = parents(&file);
    let rest: Vec<Quat> = file.nodes.iter().map(|n| n.rotation).collect();
    let world = world_of(&file, &rest);
    let place: Vec<Vec3> = world.iter().map(|m| m.w_axis.truncate()).collect();
    let turn: Vec<Quat> = world.iter().map(|m| m.to_scale_rotation_translation().1).collect();
    let bone_name: Vec<Option<&str>> = (0..n).map(|i| file.humanoid.iter().find(|(_, k)| *k == i).map(|(s, _)| s.as_str())).collect();
    // each node's stretch: its own for a humanoid bone, else its parent's (hair grows with the head, fingers with the hand)
    let order = top_down(&file);
    let mut stretch = vec![Mat3::IDENTITY; n];
    for &i in &order {
        let own = bone_name[i].and_then(|b| changes(body, b).map(|c| (b, c)));
        stretch[i] = match own {
            Some((name, c)) => {
                // along the bone: toward its first humanoid child (or the parent's way for a last bone)
                let child = file.nodes[i].children.iter().copied().find(|&k| bone_name[k].is_some());
                let way = match child {
                    Some(k) => (place[k] - place[i]).normalize_or(Vec3::Y),
                    None => parent[i].map(|p| (place[i] - place[p]).normalize_or(Vec3::Y)).unwrap_or(Vec3::Y),
                };
                let _ = name;
                let across = if way.x.abs() < 0.7 { Vec3::X } else { Vec3::Y };
                let p2 = way.cross(across).normalize_or(Vec3::Z);
                let p1 = p2.cross(way).normalize_or(Vec3::X);
                outer(way) * c.length + outer(p1) * c.width + outer(p2) * c.depth
            }
            None => parent[i].map(|p| stretch[p]).unwrap_or(Mat3::IDENTITY),
        };
    }
    // the new skeleton: each joint placed from its parent by the parent's stretch
    let mut moved = place.clone();
    for &i in &order {
        if let Some(p) = parent[i] {
            moved[i] = moved[p] + stretch[p] * (place[i] - place[p]);
        }
    }
    // keep the feet on the ground, then the height slider (from the ground up)
    let foot = file.humanoid.iter().filter(|(b, _)| b.ends_with("Foot") || b.ends_with("Toes")).map(|&(_, k)| k).collect::<Vec<_>>();
    let ground_was = foot.iter().map(|&k| place[k].y).fold(f32::MAX, f32::min);
    let ground_now = foot.iter().map(|&k| moved[k].y).fold(f32::MAX, f32::min);
    let lift = if foot.is_empty() { 0.0 } else { ground_was - ground_now };
    let ground = if foot.is_empty() { 0.0 } else { ground_was };
    let tall = |p: Vec3| {
        let p = p + Vec3::Y * lift;
        Vec3::new(p.x * body.height, ground + (p.y - ground) * body.height, p.z * body.height)
    };
    for p in moved.iter_mut() {
        *p = tall(*p);
    }
    let tall_m = Mat3::from_diagonal(Vec3::splat(body.height));
    // every skinned vertex (and its face shapes) moves with its bones
    let mut done = vec![false; file.meshes.len()];
    for node in &base.nodes {
        let (Some(mi), Some(si)) = (node.mesh, node.skin) else { continue };
        if done[mi] {
            continue;
        }
        done[mi] = true;
        let skin = &base.skins[si];
        let mesh = &mut file.meshes[mi];
        for (pi, (data, _)) in mesh.parts.iter_mut().enumerate() {
            let mut lin = Vec::with_capacity(data.vertices.len());
            for (vi, v) in data.vertices.iter_mut().enumerate() {
                let (Some(j), Some(w)) = (data.joints.get(vi), data.weights.get(vi)) else {
                    lin.push(Mat3::IDENTITY);
                    continue;
                };
                let p = Vec3::from(v.pos);
                let mut out = Vec3::ZERO;
                let mut m = Mat3::ZERO;
                let mut total = 0.0;
                for k in 0..4 {
                    let wk = w[k];
                    if wk <= 0.0 {
                        continue;
                    }
                    let Some(&bn) = skin.joints.get(j[k] as usize) else { continue };
                    out += (moved[bn] + tall_m * stretch[bn] * (p - place[bn])) * wk;
                    m += tall_m * stretch[bn] * wk;
                    total += wk;
                }
                if total > 0.0 {
                    out /= total;
                    m = m * (1.0 / total);
                    v.pos = out.into();
                    let nn = m.inverse().transpose() * Vec3::from(v.normal);
                    v.normal = nn.normalize_or(Vec3::Y).into();
                } else {
                    m = Mat3::IDENTITY;
                }
                lin.push(m);
            }
            if let Some(shapes) = mesh.morphs.get_mut(pi) {
                for t in shapes.iter_mut() {
                    for (d, m) in t.positions.iter_mut().zip(&lin) {
                        *d = (*m * Vec3::from(*d)).into();
                    }
                }
            }
        }
    }
    // the nodes' new places (turns unchanged) and the skins' bind matrices
    for i in 0..n {
        let local = match parent[i] {
            Some(p) => turn[p].inverse() * (moved[i] - moved[p]),
            None => moved[i],
        };
        file.nodes[i].translation = local;
    }
    for (si, skin) in file.skins.iter_mut().enumerate() {
        for (k, &j) in base.skins[si].joints.iter().enumerate() {
            skin.inverse_bind[k] = Mat4::from_rotation_translation(turn[j], moved[j]).inverse();
        }
    }
    // colliders grow with their bones
    for c in file.spring_colliders.iter_mut() {
        let k = (stretch[c.node].determinant().abs().cbrt()) * body.height;
        c.radius *= k;
    }
    file
}

fn outer(v: Vec3) -> Mat3 {
    Mat3::from_cols(v * v.x, v * v.y, v * v.z)
}

fn parents(file: &ModelFile) -> Vec<Option<usize>> {
    let mut p = vec![None; file.nodes.len()];
    for (i, n) in file.nodes.iter().enumerate() {
        for &c in &n.children {
            if let Some(s) = p.get_mut(c) {
                *s = Some(i);
            }
        }
    }
    p
}

fn top_down(file: &ModelFile) -> Vec<usize> {
    let mut order = Vec::new();
    let mut todo: Vec<usize> = file.roots.clone();
    while let Some(i) = todo.pop() {
        order.push(i);
        todo.extend(file.nodes[i].children.iter().copied());
    }
    order
}

fn world_of(file: &ModelFile, rot: &[Quat]) -> Vec<Mat4> {
    let mut world = vec![Mat4::IDENTITY; file.nodes.len()];
    let mut todo: Vec<(usize, Mat4)> = file.roots.iter().map(|&r| (r, Mat4::IDENTITY)).collect();
    while let Some((i, p)) = todo.pop() {
        let nd = &file.nodes[i];
        let m = p * Mat4::from_scale_rotation_translation(nd.scale, rot[i], nd.translation);
        world[i] = m;
        todo.extend(nd.children.iter().map(|&c| (c, m)));
    }
    world
}
