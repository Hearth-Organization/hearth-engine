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
    // finer parts (Honey Select-style): each multiplies the broader slider above it
    pub upper_arms: f32,
    pub forearms: f32,
    pub upper_arm_size: f32,
    pub forearm_size: f32,
    pub thigh_length: f32,
    pub shin_length: f32,
    pub neck_width: f32,
    pub bust: f32,
    /// How soft the chest and the rear are when she moves (0 firm, 1 soft): the body physics.
    pub bust_soft: f32,
    pub butt_soft: f32,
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
            upper_arms: 1.0,
            forearms: 1.0,
            upper_arm_size: 1.0,
            forearm_size: 1.0,
            thigh_length: 1.0,
            shin_length: 1.0,
            neck_width: 1.0,
            bust: 1.0,
            bust_soft: 0.5,
            butt_soft: 0.5,
        }
    }
}

/// The presets by name, in the creator's order.
pub const PRESETS: &[&str] = &["hero", "tall", "petite", "slender", "athletic", "warrior", "curvy", "heavy"];

impl Body {
    /// Some starting points (the creator's presets).
    pub fn preset(name: &str) -> Body {
        let b = Body::default();
        match name {
            // (a grown-up lead: seven and a half heads tall, long legs, a small head, shoulders that carry armour)
            "hero" => Body { height: 1.08, head: 0.9, neck: 1.05, legs: 1.12, shoulders: 1.07, waist: 0.94, hips: 1.05, thighs: 1.06, calves: 1.04, muscle: 1.06, ..b },
            "tall" => Body { height: 1.1, legs: 1.08, neck: 1.05, head: 0.95, ..b },
            "petite" => Body { height: 0.93, shoulders: 0.94, arm_thickness: 0.94, weight: 0.95, ..b },
            "warrior" => Body { height: 1.05, shoulders: 1.16, muscle: 1.3, upper_arm_size: 1.12, forearm_size: 1.08, neck_width: 1.12, thighs: 1.12, waist: 0.97, ..b },
            "slender" => Body { height: 1.04, weight: 0.86, legs: 1.05, neck: 1.05, waist: 0.92, ..b },
            "athletic" => Body { height: 1.04, shoulders: 1.12, arm_thickness: 1.12, thighs: 1.1, calves: 1.1, waist: 0.95, muscle: 1.15, ..b },
            "curvy" => Body { hips: 1.18, thighs: 1.15, waist: 0.9, chest: 1.08, weight: 1.05, ..b },
            "heavy" => Body { weight: 1.3, waist: 1.25, chest: 1.1, hips: 1.12, thighs: 1.15, arm_thickness: 1.2, ..b },
            _ => b,
        }
    }

    /// Every slider by name (the creator's screen, saving and loading all use this list).
    pub fn sliders(&mut self) -> [(&'static str, &mut f32); 27] {
        [("height", &mut self.height), ("head", &mut self.head), ("neck", &mut self.neck), ("shoulders", &mut self.shoulders), ("chest", &mut self.chest), ("waist", &mut self.waist), ("hips", &mut self.hips), ("torso", &mut self.torso), ("arms", &mut self.arms), ("arm_thickness", &mut self.arm_thickness), ("hands", &mut self.hands), ("legs", &mut self.legs), ("thighs", &mut self.thighs), ("calves", &mut self.calves), ("feet", &mut self.feet), ("weight", &mut self.weight), ("muscle", &mut self.muscle), ("upper_arms", &mut self.upper_arms), ("forearms", &mut self.forearms), ("upper_arm_size", &mut self.upper_arm_size), ("forearm_size", &mut self.forearm_size), ("thigh_length", &mut self.thigh_length), ("shin_length", &mut self.shin_length), ("neck_width", &mut self.neck_width), ("bust", &mut self.bust), ("bust_soft", &mut self.bust_soft), ("butt_soft", &mut self.butt_soft)]
    }

    /// The range a slider may take (kept to adult proportions: height never under 0.85, head never over 1.1).
    pub fn range(name: &str) -> (f32, f32) {
        match name {
            "height" => (0.85, 1.2),
            "head" => (0.9, 1.1),
            "weight" => (0.75, 1.5),
            "muscle" => (0.75, 1.5),
            "bust_soft" | "butt_soft" => (0.0, 1.0),
            "bust" => (0.6, 2.0),
            _ => (0.6, 1.5),
        }
    }

    /// The sliders as the creator saves them: only those changed from the default, "height=1.05,bust=1.1".
    pub fn to_spec(&self) -> String {
        let mut me = self.clone();
        let mut d = Body::default();
        let base: Vec<f32> = d.sliders().iter().map(|(_, v)| **v).collect();
        me.sliders().iter().zip(base).filter(|((_, v), b)| (**v - b).abs() > 1e-4).map(|((k, v), _)| format!("{k}={:.3}", **v)).collect::<Vec<_>>().join(",")
    }

    /// A preset and any slider changes, as the creator saves them: "athletic,bust=1.1,legs=1.05".
    pub fn from_spec(spec: &str) -> Body {
        let mut parts = spec.split(',').map(str::trim).filter(|p| !p.is_empty());
        let mut b = match parts.clone().next() {
            Some(first) if !first.contains('=') => {
                parts.next();
                Body::preset(first)
            }
            _ => Body::default(),
        };
        for p in parts {
            let Some((k, v)) = p.split_once('=') else { continue };
            let Ok(v) = v.trim().parse::<f32>() else { continue };
            let k = k.trim();
            let (lo, hi) = Body::range(k);
            if let Some((_, slot)) = b.sliders().into_iter().find(|(n, _)| *n == k) {
                *slot = v.clamp(lo, hi);
            }
        }
        // never smaller than an adult: height and head stay in range together
        b.height = b.height.max(0.85);
        b.head = b.head.min(1.1);
        b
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
        ("neck", _) => Change { length: b.neck, width: b.muscle.sqrt() * b.neck_width, depth: b.muscle.sqrt() * b.neck_width },
        ("head", _) => Change::even(b.head),
        (_, Some("Shoulder")) => Change { length: b.shoulders, width: b.muscle.sqrt(), depth: b.muscle.sqrt() },
        (_, Some("UpperArm")) => Change { length: b.arms * b.upper_arms, width: limb(b.arm_thickness * b.upper_arm_size), depth: limb(b.arm_thickness * b.upper_arm_size) },
        (_, Some("LowerArm")) => Change { length: b.arms * b.forearms, width: limb(b.arm_thickness * b.forearm_size), depth: limb(b.arm_thickness * b.forearm_size) },
        (_, Some("Hand")) => Change::even(b.hands),
        (_, Some("UpperLeg")) => Change { length: b.legs * b.thigh_length, width: limb(b.thighs), depth: limb(b.thighs) },
        (_, Some("LowerLeg")) => Change { length: b.legs * b.shin_length, width: limb(b.calves), depth: limb(b.calves) },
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
        // humanoid bones by their part; VRoid's chest-swing bones (J_Sec_*_Bust1) by name, the first of each chain
        let node_name = file.nodes[i].name.to_ascii_lowercase();
        let bust_root = node_name.contains("bust") && !parent[i].is_some_and(|p| file.nodes[p].name.to_ascii_lowercase().contains("bust"));
        let own = bone_name[i].and_then(|b| changes(body, b).map(|c| (b, c))).or(if bust_root { Some(("bust", Change::even(body.bust))) } else { None });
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
                    m *= 1.0 / total;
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

pub(crate) fn world_of(file: &ModelFile, rot: &[Quat]) -> Vec<Mat4> {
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
