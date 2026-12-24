//! Hearth's anime character maker: a character made from settings (height, proportions, colours), as a skinned
//! mesh on a VRM humanoid skeleton, saved as a VRM 1.0 file so it goes through the same path as VRoid Studio's.
//!
//! The body is a set of smooth shapes on the skeleton (rounded cones for the limbs and neck, ellipsoids for the
//! head, chest, waist and hips), blended into one surface (a signed distance field with smooth unions), turned into a
//! mesh (surface nets) and weighted to the bones each shape belongs to. Everything is in metres, Y up, facing +Z,
//! in a T-pose (VRM 1.0's rest pose).

use glam::{Vec3, Vec4};

mod fit;
pub mod vrm;
pub mod shape;
pub mod face;
pub mod garments;
pub mod weapons;
pub mod sculpt;
pub mod colors;
pub mod hair;
pub mod hair_parts;
pub mod hairdo;
pub mod outfits;
pub mod makeup;
pub mod jiggle;
pub mod extras;
pub mod held;
pub mod wear;
pub mod fabric;
pub mod human;
pub mod wardrobe;
pub mod tailor;
pub mod studio;
pub mod strands;
pub mod born;
pub mod beast;
pub mod portrait;
pub mod refine;

/// What the character looks like. All sizes in metres; the "factor" settings scale around 1.0.
#[derive(Clone, Debug)]
pub struct Settings {
    pub name: String,
    pub height: f32,
    /// How many heads tall (anime teens about 6.5, adults 7 to 7.5; smaller is younger and cuter).
    pub heads: f32,
    pub shoulders: f32,
    pub chest: f32,
    pub bust: f32,
    pub waist: f32,
    pub hips: f32,
    /// Leg length as a share of the height (anime: long legs, about 0.52 from the hip joint).
    pub legs: f32,
    pub arms: f32,
    pub limbs: f32,
    pub skin: [f32; 3],
    pub skin_shade: [f32; 3],
    pub top: [f32; 3],
    pub bottom: [f32; 3],
    pub shoes: [f32; 3],
    /// Surface detail: the grid size in metres (smaller is finer and slower).
    pub detail: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            name: "Hearth character".into(),
            height: 1.58,
            heads: 6.6,
            shoulders: 1.0,
            chest: 1.0,
            bust: 0.5,
            waist: 1.0,
            hips: 1.0,
            legs: 0.52,
            arms: 1.0,
            limbs: 1.0,
            skin: [1.0, 0.87, 0.80],
            skin_shade: [0.96, 0.70, 0.66],
            top: [0.92, 0.92, 0.95],
            bottom: [0.16, 0.17, 0.24],
            shoes: [0.32, 0.20, 0.16],
            detail: 0.006,
        }
    }
}

/// A bone of the VRM humanoid skeleton: its VRM name, node name, parent and place (in the T-pose).
#[derive(Clone, Debug)]
pub struct Bone {
    pub vrm: &'static str,
    pub node: String,
    pub parent: Option<usize>,
    pub at: Vec3,
}

pub struct Skeleton {
    pub bones: Vec<Bone>,
}

impl Skeleton {
    pub fn index(&self, vrm: &str) -> usize {
        self.bones.iter().position(|b| b.vrm == vrm).unwrap_or_else(|| panic!("no bone {vrm}"))
    }

    pub fn at(&self, vrm: &str) -> Vec3 {
        self.bones[self.index(vrm)].at
    }
}

/// The skeleton for these settings.
pub fn skeleton(s: &Settings) -> Skeleton {
    let h = s.height;
    let head = h / s.heads;
    let chin = h - head;
    let hip_joint = h * s.legs;
    let hips = hip_joint + 0.03 * h;
    let neck = chin - 0.045 * h;
    let shoulder_y = neck - 0.012 * h;
    let shoulder_x = 0.105 * h * s.shoulders;
    let upper_arm = 0.175 * h * s.arms;
    let fore_arm = 0.15 * h * s.arms;
    let leg_x = 0.055 * h * s.hips;
    let knee = hip_joint * 0.52;
    let ankle = 0.045 * h;
    let mut bones = Vec::new();
    let add = |vrm: &'static str, node: &str, parent: Option<&str>, at: Vec3, bones: &mut Vec<Bone>| {
        let parent = parent.map(|p| bones.iter().position(|b: &Bone| b.vrm == p).expect("parent first"));
        bones.push(Bone { vrm, node: node.to_string(), parent, at });
    };
    add("hips", "J_Bip_C_Hips", None, Vec3::new(0.0, hips, 0.0), &mut bones);
    add("spine", "J_Bip_C_Spine", Some("hips"), Vec3::new(0.0, hips + 0.055 * h, 0.0), &mut bones);
    add("chest", "J_Bip_C_Chest", Some("spine"), Vec3::new(0.0, hips + 0.115 * h, 0.0), &mut bones);
    add("upperChest", "J_Bip_C_UpperChest", Some("chest"), Vec3::new(0.0, hips + 0.165 * h, 0.0), &mut bones);
    add("neck", "J_Bip_C_Neck", Some("upperChest"), Vec3::new(0.0, neck, -0.01), &mut bones);
    add("head", "J_Bip_C_Head", Some("neck"), Vec3::new(0.0, chin + 0.01 * h, 0.0), &mut bones);
    for (side, sx, l) in [("left", 1.0f32, "L"), ("right", -1.0, "R")] {
        let n = |part: &str| format!("J_Bip_{l}_{part}");
        let v = |part: &str| -> &'static str { Box::leak(format!("{side}{part}").into_boxed_str()) };
        add(v("Shoulder"), &n("Shoulder"), Some("upperChest"), Vec3::new(sx * 0.02 * h, shoulder_y, -0.01), &mut bones);
        add(v("UpperArm"), &n("UpperArm"), Some(v("Shoulder")), Vec3::new(sx * shoulder_x, shoulder_y, -0.01), &mut bones);
        add(v("LowerArm"), &n("LowerArm"), Some(v("UpperArm")), Vec3::new(sx * (shoulder_x + upper_arm), shoulder_y, -0.01), &mut bones);
        add(v("Hand"), &n("Hand"), Some(v("LowerArm")), Vec3::new(sx * (shoulder_x + upper_arm + fore_arm), shoulder_y, -0.01), &mut bones);
        add(v("UpperLeg"), &n("UpperLeg"), Some("hips"), Vec3::new(sx * leg_x, hip_joint, 0.0), &mut bones);
        add(v("LowerLeg"), &n("LowerLeg"), Some(v("UpperLeg")), Vec3::new(sx * leg_x * 0.92, knee, 0.005), &mut bones);
        add(v("Foot"), &n("Foot"), Some(v("LowerLeg")), Vec3::new(sx * leg_x * 0.9, ankle, -0.01), &mut bones);
        add(v("Toes"), &n("ToeBase"), Some(v("Foot")), Vec3::new(sx * leg_x * 0.9, 0.012, 0.11 * h / 1.58), &mut bones);
    }
    Skeleton { bones }
}

/// One smooth shape of the body, belonging to a bone (for skinning) and a region (for colour).
#[derive(Clone, Copy, Debug)]
enum Shape {
    /// From a (radius ra) to b (radius rb).
    Cone { a: Vec3, b: Vec3, ra: f32, rb: f32 },
    Ellipsoid { c: Vec3, r: Vec3 },
}

#[derive(Clone, Copy, Debug)]
struct Part {
    shape: Shape,
    bone: usize,
    /// How softly it blends into what's already there.
    blend: f32,
}

fn sd_round_cone(p: Vec3, a: Vec3, b: Vec3, r1: f32, r2: f32) -> f32 {
    // Inigo Quilez's exact round cone
    let ba = b - a;
    let l2 = ba.dot(ba);
    let rr = r1 - r2;
    let a2 = l2 - rr * rr;
    let il2 = 1.0 / l2.max(1.0e-12);
    let pa = p - a;
    let y = pa.dot(ba);
    let z = y - l2;
    let xv = pa * l2 - ba * y;
    let x2 = xv.dot(xv);
    let y2 = y * y * l2;
    let z2 = z * z * l2;
    let k = rr.signum() * rr * rr * x2;
    if z.signum() * a2 * z2 > k {
        return (x2 + z2).sqrt() * il2 - r2;
    }
    if y.signum() * a2 * y2 < k {
        return (x2 + y2).sqrt() * il2 - r1;
    }
    ((x2 * a2 * il2).sqrt() + y * rr) * il2 - r1
}

fn sd_ellipsoid(p: Vec3, r: Vec3) -> f32 {
    let k0 = (p / r).length();
    let k1 = (p / (r * r)).length();
    if k1 < 1.0e-9 {
        return -r.min_element();
    }
    k0 * (k0 - 1.0) / k1
}

fn smin(a: f32, b: f32, k: f32) -> f32 {
    if k <= 0.0 {
        return a.min(b);
    }
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

impl Part {
    fn dist(&self, p: Vec3) -> f32 {
        match self.shape {
            Shape::Cone { a, b, ra, rb } => sd_round_cone(p, a, b, ra, rb),
            Shape::Ellipsoid { c, r } => sd_ellipsoid(p - c, r),
        }
    }
}

/// The body's shapes for these settings.
fn body_parts(s: &Settings, sk: &Skeleton) -> Vec<Part> {
    let h = s.height;
    let head = h / s.heads;
    let l = s.limbs;
    let b = |n: &str| sk.index(n);
    let at = |n: &str| sk.at(n);
    let mut parts = Vec::new();
    let mut put = |shape: Shape, bone: usize, blend: f32| parts.push(Part { shape, bone, blend });
    // the torso: hips, waist, chest, and the shoulders' slope
    let hips = at("hips");
    put(Shape::Ellipsoid { c: hips + Vec3::new(0.0, -0.025 * h, -0.004), r: Vec3::new(0.086 * h * s.hips, 0.058 * h, 0.058 * h) }, b("hips"), 0.0);
    put(Shape::Ellipsoid { c: at("spine") + Vec3::new(0.0, 0.006 * h, 0.0), r: Vec3::new(0.068 * h * s.waist, 0.06 * h, 0.05 * h) }, b("spine"), 0.05);
    put(Shape::Ellipsoid { c: at("chest") + Vec3::new(0.0, 0.02 * h, 0.0), r: Vec3::new(0.084 * h * s.chest, 0.068 * h, 0.056 * h) }, b("chest"), 0.05);
    put(Shape::Ellipsoid { c: at("upperChest") + Vec3::new(0.0, 0.004 * h, -0.006), r: Vec3::new(0.09 * h * s.shoulders, 0.04 * h, 0.05 * h) }, b("upperChest"), 0.04);
    if s.bust > 0.01 {
        for sx in [1.0f32, -1.0] {
            let r = 0.034 * h * s.bust.sqrt();
            put(Shape::Ellipsoid { c: at("chest") + Vec3::new(sx * 0.04 * h, 0.018 * h, 0.03 * h), r: Vec3::new(r, r * 0.92, r * 0.85) }, b("chest"), 0.04);
        }
    }
    // neck and head (a big rounded skull and a small, narrow jaw: anime proportions)
    put(Shape::Cone { a: at("neck"), b: at("head") + Vec3::new(0.0, 0.03 * h, 0.0), ra: 0.024 * h, rb: 0.02 * h }, b("neck"), 0.03);
    let chin = h - head;
    put(Shape::Ellipsoid { c: Vec3::new(0.0, chin + head * 0.58, -0.01), r: Vec3::new(head * 0.47, head * 0.45, head * 0.47) }, b("head"), 0.03);
    put(Shape::Ellipsoid { c: Vec3::new(0.0, chin + head * 0.3, head * 0.1), r: Vec3::new(head * 0.3, head * 0.27, head * 0.28) }, b("head"), 0.07);
    for (side, sx) in [("left", 1.0f32), ("right", -1.0)] {
        let n = |p: &str| format!("{side}{p}");
        // shoulder to upper arm, the arm, the forearm, a simple hand
        put(Shape::Cone { a: at(&n("Shoulder")) + Vec3::new(0.0, 0.004 * h, 0.0), b: at(&n("UpperArm")), ra: 0.028 * h, rb: 0.026 * h * l }, b(&n("Shoulder")), 0.035);
        put(Shape::Cone { a: at(&n("UpperArm")), b: at(&n("LowerArm")), ra: 0.026 * h * l, rb: 0.019 * h * l }, b(&n("UpperArm")), 0.02);
        put(Shape::Cone { a: at(&n("LowerArm")), b: at(&n("Hand")), ra: 0.018 * h * l, rb: 0.013 * h * l }, b(&n("LowerArm")), 0.015);
        let hand = at(&n("Hand"));
        put(Shape::Ellipsoid { c: hand + Vec3::new(sx * 0.04 * h, 0.0, 0.002), r: Vec3::new(0.042 * h, 0.011 * h, 0.03 * h) }, b(&n("Hand")), 0.012);
        put(Shape::Cone { a: hand + Vec3::new(sx * 0.012 * h, -0.002, 0.018 * h), b: hand + Vec3::new(sx * 0.035 * h, -0.004, 0.04 * h), ra: 0.008 * h, rb: 0.006 * h }, b(&n("Hand")), 0.008);
        // thigh (full), calf (with its curve), foot
        let (hip, knee, ankle) = (at(&n("UpperLeg")), at(&n("LowerLeg")), at(&n("Foot")));
        put(Shape::Cone { a: hip + Vec3::new(0.0, 0.01 * h, 0.0), b: knee, ra: 0.047 * h * l * s.hips.sqrt(), rb: 0.031 * h * l }, b(&n("UpperLeg")), 0.035);
        put(Shape::Cone { a: knee, b: ankle, ra: 0.03 * h * l, rb: 0.018 * h * l }, b(&n("LowerLeg")), 0.015);
        put(Shape::Ellipsoid { c: knee.lerp(ankle, 0.3) + Vec3::new(0.0, 0.0, -0.006 * h), r: Vec3::new(0.031 * h * l, 0.08 * h, 0.033 * h * l) }, b(&n("LowerLeg")), 0.03);
        let toe = at(&n("Toes"));
        put(Shape::Cone { a: ankle + Vec3::new(0.0, -0.004 * h, -0.025), b: toe + Vec3::new(0.0, 0.012, 0.035), ra: 0.024 * h, rb: 0.019 * h }, b(&n("Foot")), 0.015);
    }
    parts
}

/// The whole body's distance (negative inside), and which part is nearest.
fn body_dist(parts: &[Part], p: Vec3) -> f32 {
    let mut d = f32::MAX;
    for part in parts {
        let pd = part.dist(p);
        d = if d == f32::MAX { pd } else { smin(d, pd, part.blend) };
    }
    d
}

/// A made mesh: positions, normals, triangles, and for each vertex four bones and their weights.
#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub indices: Vec<u32>,
    pub joints: Vec<[u8; 4]>,
    pub weights: Vec<Vec4>,
}

/// Which colour a body triangle gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Region {
    Skin,
    Top,
    Bottom,
    Shoes,
}

/// A made character: its skeleton and its mesh, split by colour region.
pub struct Character {
    pub settings: Settings,
    pub skeleton: Skeleton,
    pub parts: Vec<(Region, Mesh)>,
}

/// Makes the character.
pub fn make(s: &Settings) -> Character {
    let sk = skeleton(s);
    let parts = body_parts(s, &sk);
    let (positions, indices) = surface_nets(&parts, s);
    // normals from the field's slope; bones from the nearest shapes, blended
    let e = s.detail * 0.5;
    let mut normals = Vec::with_capacity(positions.len());
    let mut joints = Vec::with_capacity(positions.len());
    let mut weights = Vec::with_capacity(positions.len());
    for &p in &positions {
        let g = Vec3::new(
            body_dist(&parts, p + Vec3::X * e) - body_dist(&parts, p - Vec3::X * e),
            body_dist(&parts, p + Vec3::Y * e) - body_dist(&parts, p - Vec3::Y * e),
            body_dist(&parts, p + Vec3::Z * e) - body_dist(&parts, p - Vec3::Z * e),
        );
        normals.push(g.normalize_or(Vec3::Y));
        let (j, w) = skin_weights(&parts, &sk, p);
        joints.push(j);
        weights.push(w);
    }
    // colour regions by bone and height
    let region_of = |v: usize| -> Region {
        let bone = sk.bones[joints[v][0] as usize].vrm;
        let p = positions[v];
        let hip_joint = sk.at("leftUpperLeg").y;
        let knee = sk.at("leftLowerLeg").y;
        match bone {
            "spine" | "chest" | "upperChest" => Region::Top,
            "leftShoulder" | "rightShoulder" if p.y < sk.at("neck").y - 0.01 => Region::Top,
            "leftUpperArm" | "rightUpperArm" if (p.x.abs() - sk.at("leftUpperArm").x) < 0.06 * s.height => Region::Top,
            "hips" => {
                if p.y > hips_top(&sk, s) { Region::Top } else { Region::Bottom }
            }
            "leftUpperLeg" | "rightUpperLeg" if p.y > knee + (hip_joint - knee) * 0.72 => Region::Bottom,
            "leftFoot" | "rightFoot" | "leftToes" | "rightToes" => Region::Shoes,
            "leftLowerLeg" | "rightLowerLeg" if p.y < sk.at("leftFoot").y + 0.05 * s.height => Region::Shoes,
            _ => Region::Skin,
        }
    };
    let mut by_region: Vec<(Region, Vec<u32>)> = Vec::new();
    for tri in indices.chunks(3) {
        let r = region_of(tri[0] as usize);
        match by_region.iter_mut().find(|(x, _)| *x == r) {
            Some((_, v)) => v.extend_from_slice(tri),
            None => by_region.push((r, tri.to_vec())),
        }
    }
    let mut out = Vec::new();
    for (region, tris) in by_region {
        let mut map = std::collections::HashMap::new();
        let mut m = Mesh::default();
        for &i in &tris {
            let k = *map.entry(i).or_insert_with(|| {
                let i = i as usize;
                m.positions.push(positions[i]);
                m.normals.push(normals[i]);
                m.joints.push(joints[i]);
                m.weights.push(weights[i]);
                (m.positions.len() - 1) as u32
            });
            m.indices.push(k);
        }
        out.push((region, m));
    }
    Character { settings: s.clone(), skeleton: sk, parts: out }
}

fn hips_top(sk: &Skeleton, s: &Settings) -> f32 {
    sk.at("hips").y - 0.005 * s.height
}

/// The four bones a point bends with: the nearest shapes' bones, nearer ones counting much more.
fn skin_weights(parts: &[Part], sk: &Skeleton, p: Vec3) -> ([u8; 4], Vec4) {
    let mut per_bone = vec![0.0f32; sk.bones.len()];
    let ds: Vec<f32> = parts.iter().map(|q| q.dist(p)).collect();
    let dmin = ds.iter().cloned().fold(f32::MAX, f32::min);
    for (q, d) in parts.iter().zip(&ds) {
        let w = (-(d - dmin) / 0.012).exp();
        if w > 1.0e-3 {
            per_bone[q.bone] += w;
        }
    }
    let mut order: Vec<usize> = (0..per_bone.len()).collect();
    order.sort_by(|a, b| per_bone[*b].partial_cmp(&per_bone[*a]).unwrap());
    let mut j = [0u8; 4];
    let mut w = [0.0f32; 4];
    for k in 0..4 {
        j[k] = order[k] as u8;
        w[k] = per_bone[order[k]];
    }
    let sum: f32 = w.iter().sum();
    let w = if sum > 0.0 { Vec4::from(w) / sum } else { Vec4::new(1.0, 0.0, 0.0, 0.0) };
    (j, w)
}

/// The surface where the distance is zero, as a mesh (naive surface nets: one vertex per cell the surface crosses,
/// at the mean of its crossings, then pulled onto the surface; a quad for every grid edge it crosses).
fn surface_nets(parts: &[Part], s: &Settings) -> (Vec<Vec3>, Vec<u32>) {
    let step = s.detail.max(0.002);
    let lo = Vec3::new(-0.8 * s.height * 0.62, -0.02, -0.16 * s.height);
    let hi = Vec3::new(0.8 * s.height * 0.62, s.height + 0.03, 0.17 * s.height);
    let n = ((hi - lo) / step).ceil().as_uvec3() + glam::UVec3::ONE;
    let (nx, ny, nz) = (n.x as usize, n.y as usize, n.z as usize);
    let idx = |x: usize, y: usize, z: usize| (z * ny + y) * nx + x;
    let pos = |x: usize, y: usize, z: usize| lo + Vec3::new(x as f32, y as f32, z as f32) * step;
    // the field, skipping space far from every shape's bounds cheaply: each row's points one by one
    let mut field = vec![0.0f32; nx * ny * nz];
    for z in 0..nz {
        for y in 0..ny {
            for x in 0..nx {
                field[idx(x, y, z)] = body_dist(parts, pos(x, y, z));
            }
        }
    }
    nets(&field, [nx, ny, nz], lo, step, &|p| body_dist(parts, p), 2)
}

/// Which of a part's vertices its triangles use. A merged VRoid mesh gives every part the whole mesh's vertex list,
/// so measuring a part (an eye, the face's skin) must look only at the vertices it draws.
pub fn drawn(data: &hearth_render::MeshData) -> Vec<bool> {
    let mut used = vec![false; data.vertices.len()];
    for &i in &data.indices {
        if let Some(u) = used.get_mut(i as usize) {
            *u = true;
        }
    }
    used
}

/// The surface where a field of distances is zero, as a mesh (naive surface nets: one vertex per cell the surface
/// crosses, at the mean of its crossings, then pulled `refine` steps along `dist`'s slope onto the surface; a quad
/// for every grid edge it crosses, facing the positive side). `field` holds `dims` points, x fastest, from `lo`,
/// `step` apart; negative is inside. Used for characters' bodies and for terrain's tunnels, caves and overhangs.
pub fn nets(field: &[f32], dims: [usize; 3], lo: Vec3, step: f32, dist: &dyn Fn(Vec3) -> f32, refine: u32) -> (Vec<Vec3>, Vec<u32>) {
    let [nx, ny, nz] = dims;
    if nx < 2 || ny < 2 || nz < 2 || field.len() != nx * ny * nz {
        return (Vec::new(), Vec::new());
    }
    let idx = |x: usize, y: usize, z: usize| (z * ny + y) * nx + x;
    let pos = |x: usize, y: usize, z: usize| lo + Vec3::new(x as f32, y as f32, z as f32) * step;
    let mut cell_vertex = vec![u32::MAX; nx * ny * nz];
    let mut positions = Vec::new();
    let corners = [(0, 0, 0), (1, 0, 0), (0, 1, 0), (1, 1, 0), (0, 0, 1), (1, 0, 1), (0, 1, 1), (1, 1, 1)];
    let edges = [(0, 1), (2, 3), (4, 5), (6, 7), (0, 2), (1, 3), (4, 6), (5, 7), (0, 4), (1, 5), (2, 6), (3, 7)];
    for z in 0..nz - 1 {
        for y in 0..ny - 1 {
            for x in 0..nx - 1 {
                let v: Vec<f32> = corners.iter().map(|&(a, b, c)| field[idx(x + a, y + b, z + c)]).collect();
                let inside = v.iter().filter(|d| **d < 0.0).count();
                if inside == 0 || inside == 8 {
                    continue;
                }
                let mut sum = Vec3::ZERO;
                let mut count = 0.0;
                for &(a, b) in &edges {
                    if (v[a] < 0.0) != (v[b] < 0.0) {
                        let t = v[a] / (v[a] - v[b]);
                        let pa = Vec3::new(corners[a].0 as f32, corners[a].1 as f32, corners[a].2 as f32);
                        let pb = Vec3::new(corners[b].0 as f32, corners[b].1 as f32, corners[b].2 as f32);
                        sum += pa.lerp(pb, t);
                        count += 1.0;
                    }
                }
                let mut p = pos(x, y, z) + sum / count * step;
                // onto the surface: a couple of steps along the slope
                for _ in 0..refine {
                    let d = dist(p);
                    let e = step * 0.25;
                    let g = Vec3::new(
                        dist(p + Vec3::X * e) - dist(p - Vec3::X * e),
                        dist(p + Vec3::Y * e) - dist(p - Vec3::Y * e),
                        dist(p + Vec3::Z * e) - dist(p - Vec3::Z * e),
                    ) / (2.0 * e);
                    let gl = g.length_squared();
                    if gl > 1.0e-8 {
                        p -= g * (d / gl);
                    }
                }
                cell_vertex[idx(x, y, z)] = positions.len() as u32;
                positions.push(p);
            }
        }
    }
    // a quad for each grid edge the surface crosses, from the four cells round it, facing out
    let mut indices = Vec::new();
    for z in 1..nz - 1 {
        for y in 1..ny - 1 {
            for x in 1..nx - 1 {
                let d0 = field[idx(x, y, z)];
                for axis in 0..3 {
                    let (dx, dy, dz) = [(1, 0, 0), (0, 1, 0), (0, 0, 1)][axis];
                    if x + dx >= nx || y + dy >= ny || z + dz >= nz {
                        continue;
                    }
                    let d1 = field[idx(x + dx, y + dy, z + dz)];
                    if (d0 < 0.0) == (d1 < 0.0) {
                        continue;
                    }
                    // the four cells sharing this edge
                    let cells: [(usize, usize, usize); 4] = match axis {
                        0 => [(x, y - 1, z - 1), (x, y, z - 1), (x, y, z), (x, y - 1, z)],
                        1 => [(x - 1, y, z - 1), (x - 1, y, z), (x, y, z), (x, y, z - 1)],
                        _ => [(x - 1, y - 1, z), (x, y - 1, z), (x, y, z), (x - 1, y, z)],
                    };
                    let q: Vec<u32> = cells.iter().map(|&(a, b, c)| cell_vertex[idx(a, b, c)]).collect();
                    if q.contains(&u32::MAX) {
                        continue;
                    }
                    let flip = d0 < 0.0;
                    let (a, b, c, d) = if flip { (q[0], q[1], q[2], q[3]) } else { (q[0], q[3], q[2], q[1]) };
                    indices.extend_from_slice(&[a, b, c, a, c, d]);
                }
            }
        }
    }
    (positions, indices)
}
