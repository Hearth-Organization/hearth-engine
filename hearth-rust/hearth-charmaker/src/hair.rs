//! The hair maker: anime hair made of locks. Each lock is a tapered ribbon (wide at the root, pointed at the tip,
//! curved across like a drawn lock) that grows from the scalp, flows round the head and falls with gravity.
//! Hairstyles are groups of locks (bangs, sides, back, a ponytail, twin tails) with settings, and the hair gets a
//! painted picture: a root-to-tip colour and the shine ring anime hair has.
//!
//! Made hair replaces the base model's own hair and is weighted to the head, so it moves with it.

use glam::{Mat4, Quat, Vec3};
use hearth_assets::{Image, MaterialAsset, ModelFile, SpringChain, SpringJoint, ToonAsset};
use hearth_render::{MeshData, Vertex};

/// A group of locks.
#[derive(Clone, Debug)]
pub struct Group {
    /// Where the roots are: round the head (degrees, 0 the front, 90 the model's left) and up it (0 the top, 90 the
    /// ear line).
    pub around: (f32, f32),
    pub up: (f32, f32),
    pub count: usize,
    /// Length (metres) and its spread.
    pub length: f32,
    pub length_jitter: f32,
    /// Width at the root (metres).
    pub width: f32,
    /// Which way the locks first go: out from the head, then this much toward the front (+) or back (-).
    pub lean: f32,
    /// How quickly they fall (0 floats, 1 hangs straight).
    pub fall: f32,
    /// How far they flare out from the head as they fall.
    pub flare: f32,
    /// A gentle curl (turns over the length) and the tip's flick (+ outward).
    pub curl: f32,
    pub flick: f32,
    /// Gathered toward a point first (a ponytail's tie), in the head's space; none: free.
    pub gather: Option<Vec3>,
}

/// A hairstyle and its colours.
#[derive(Clone, Debug)]
pub struct Style {
    pub name: String,
    pub groups: Vec<Group>,
    pub root: [f32; 3],
    pub tip: [f32; 3],
    pub shine: f32,
}

impl Group {
    fn new(around: (f32, f32), up: (f32, f32), count: usize, length: f32, width: f32) -> Group {
        Group { around, up, count, length, length_jitter: 0.12, width, lean: 0.0, fall: 0.6, flare: 0.15, curl: 0.0, flick: 0.0, gather: None }
    }
}

/// The presets by name, in the creator's order.
pub const PRESETS: &[&str] = &["long", "bob", "ponytail", "twintails", "short"];

impl Style {
    /// The hairstyle presets.
    pub fn preset(name: &str) -> Style {
        // the scalp cover every style has (the crown, under the rest)
        let crown = Group { fall: 0.5, flare: 0.03, ..Group::new((-180.0, 180.0), (16.0, 55.0), 26, 0.14, 0.11) };
        let bangs = |len: f32| Group { lean: 1.0, fall: 0.75, flare: 0.02, curl: 0.05, ..Group::new((-62.0, 62.0), (10.0, 30.0), 11, len * 0.72, 0.065) };
        let sides = |len: f32| Group { fall: 0.9, flare: 0.03, ..Group::new((62.0, 112.0), (28.0, 70.0), 6, len, 0.065) };
        let sides_r = |len: f32| Group { fall: 0.9, flare: 0.03, ..Group::new((-112.0, -62.0), (28.0, 70.0), 6, len, 0.065) };
        let back = |len: f32| Group { lean: -0.4, fall: 0.9, flare: 0.05, ..Group::new((112.0, 248.0), (20.0, 80.0), 26, len, 0.085) };
        let brown = ([0.30, 0.18, 0.12], [0.52, 0.34, 0.22]);
        let (root, tip) = brown;
        let mut s = Style { name: name.into(), groups: vec![crown], root, tip, shine: 0.6 };
        match name {
            "bob" => {
                s.groups.extend([bangs(0.13), sides(0.15), sides_r(0.15), Group { flick: -0.4, ..back(0.17) }]);
                s.root = [0.05, 0.05, 0.08];
                s.tip = [0.14, 0.12, 0.2];
            }
            "ponytail" => {
                s.groups.extend([bangs(0.12), sides(0.2), sides_r(0.2)]);
                s.groups.push(Group { gather: Some(Vec3::new(0.0, 0.06, -0.11)), fall: 0.95, flare: 0.015, curl: 0.08, ..Group::new((120.0, 240.0), (10.0, 80.0), 16, 0.48, 0.06) });
                s.root = [0.55, 0.12, 0.10];
                s.tip = [0.85, 0.35, 0.25];
            }
            "twintails" => {
                s.groups.extend([bangs(0.12), sides(0.14), sides_r(0.14)]);
                s.groups.push(Group { gather: Some(Vec3::new(0.085, 0.07, -0.05)), fall: 0.95, flare: 0.015, curl: 0.08, ..Group::new((45.0, 175.0), (10.0, 75.0), 12, 0.5, 0.06) });
                s.groups.push(Group { gather: Some(Vec3::new(-0.085, 0.07, -0.05)), fall: 0.95, flare: 0.015, curl: -0.08, ..Group::new((-175.0, -45.0), (10.0, 75.0), 12, 0.5, 0.06) });
                s.root = [0.25, 0.55, 0.75];
                s.tip = [0.55, 0.85, 0.95];
            }
            "short" => {
                s.groups.extend([Group { flick: 0.3, ..bangs(0.1) }, Group { flick: 0.4, ..sides(0.09) }, Group { flick: 0.4, ..sides_r(0.09) }, Group { flick: 0.5, fall: 0.6, ..back(0.11) }]);
                s.root = [0.85, 0.72, 0.45];
                s.tip = [0.98, 0.90, 0.65];
            }
            _ => {
                // long and straight
                s.groups.extend([bangs(0.14), sides(0.42), sides_r(0.42), back(0.52)]);
            }
        }
        s
    }
}

fn hash(i: u32, k: u32) -> f32 {
    let mut h = i.wrapping_mul(0x9e3779b1) ^ k.wrapping_mul(0x85ebca6b);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b3c6d);
    h ^= h >> 12;
    (h & 0xffff) as f32 / 65535.0
}

/// The head in the model's space: its middle and size (an ellipsoid round the face's skin and the scalp).
struct Head {
    centre: Vec3,
    radii: Vec3,
}

impl Head {
    fn surface(&self, around_deg: f32, up_deg: f32) -> (Vec3, Vec3) {
        let a = around_deg.to_radians();
        let u = up_deg.to_radians();
        // 0 around is the front (+Z), 90 the model's left (+X); 0 up is the top
        let dir = Vec3::new(u.sin() * a.sin(), u.cos(), u.sin() * a.cos());
        let p = self.centre + dir * self.radii;
        let n = (dir / self.radii).normalize();
        (p, n)
    }

    /// Pushed out of the head (plus a gap).
    fn outside(&self, p: Vec3, gap: f32) -> Vec3 {
        let r = self.radii + Vec3::splat(gap);
        let q = (p - self.centre) / r;
        let l = q.length();
        if l < 1.0 {
            self.centre + q / l.max(1.0e-4) * r
        } else {
            p
        }
    }
}

fn find_head(file: &ModelFile) -> Option<(Head, usize)> {
    let head_node = file.humanoid.iter().find(|(b, _)| b == "head").map(|&(_, n)| n)?;
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    let mut any = false;
    for mesh in &file.meshes {
        for (data, mat) in &mesh.parts {
            let name = mat.and_then(|m| file.materials.get(m)).map(|m| m.name.to_ascii_lowercase()).unwrap_or_default();
            if !(name.contains("face") && name.contains("skin")) {
                continue;
            }
            let used = crate::drawn(data);
            for v in data.vertices.iter().zip(&used).filter(|(_, u)| **u).map(|(v, _)| v) {
                lo = lo.min(Vec3::from(v.pos));
                hi = hi.max(Vec3::from(v.pos));
                any = true;
            }
        }
    }
    if !any {
        return None;
    }
    let size = hi - lo;
    // the face's skin covers the face and the front of the skull; the skull's back is about as deep as it is wide
    let radii = Vec3::new(size.x * 0.47, size.y * 0.5, size.x * 0.5);
    let centre = Vec3::new((lo.x + hi.x) * 0.5, lo.y + size.y * 0.55, hi.z - radii.z * 1.02);
    Some((Head { centre, radii }, head_node))
}

/// One lock's path from its root: it starts along the scalp, away from the crown (the whorl at the top of the
/// head, a little back), slides over the head and falls once it's past it.
fn grow(head: &Head, g: &Group, root: Vec3, normal: Vec3, len: f32, seed: u32, layer_gap: f32) -> Vec<Vec3> {
    let steps = 16;
    let step = len / steps as f32;
    let mut pts = vec![root];
    let crown = head.centre + Vec3::new(0.0, head.radii.y * 0.95, -head.radii.z * 0.3);
    let tangent = |p: Vec3, d: Vec3| {
        let n = ((p - head.centre) / (head.radii * head.radii)).normalize_or(Vec3::Y);
        (d - n * d.dot(n)).normalize_or(Vec3::NEG_Y)
    };
    let away = (root - crown).normalize_or(Vec3::NEG_Y);
    let mut dir = tangent(root, away + Vec3::Z * g.lean * 0.5);
    let _ = normal;
    let mut p = root;
    let mut tied = false;
    for i in 1..=steps {
        let t = i as f32 / steps as f32;
        let flat = Vec3::new(p.x - head.centre.x, 0.0, p.z - head.centre.z).normalize_or(Vec3::ZERO);
        let pull = match g.gather {
            // to the tie first, then down from it
            Some(tie) => {
                let tie = head.centre + tie;
                if !tied && (p - tie).length() > 0.02 && t < 0.55 {
                    (tie - p).normalize_or(dir) * 3.0
                } else {
                    tied = true;
                    // below the tie: a bundle, each lock held near the tail's line (a little looser lower down)
                    let to_line = Vec3::new(tie.x - p.x, 0.0, tie.z - p.z);
                    let room = 0.018 + 0.03 * t;
                    let hold = if to_line.length() > room { to_line.normalize_or(Vec3::ZERO) * 1.5 } else { Vec3::ZERO };
                    Vec3::NEG_Y + hold + (p - tie).normalize_or(Vec3::ZERO) * g.flare
                }
            }
            None => Vec3::NEG_Y + flat * g.flare,
        };
        let turn = if g.gather.is_some() { 0.6 } else { (g.fall * 0.22).min(1.0) };
        dir = dir.lerp(pull.normalize_or(Vec3::NEG_Y), turn).normalize_or(dir);
        if g.curl != 0.0 {
            dir = Quat::from_axis_angle(Vec3::Y, g.curl * 0.2 * (1.0 + hash(seed, 9) * 0.5)) * dir;
        }
        if t > 0.75 && g.flick != 0.0 {
            dir = (dir + flat * g.flick * 0.3).normalize_or(dir);
        }
        let mut next = p + dir * step;
        // slide over the head instead of going into it
        let slid = head.outside(next, layer_gap + 0.003 * t);
        if slid != next {
            next = slid;
            dir = (next - p).normalize_or(dir);
        }
        p = next;
        pts.push(p);
    }
    pts
}

/// A lock's ribbon: tapered, curved across (a crescent), facing out from the head.
/// `bones`: the lock's own bones (root and middle) in the hair's skin, else it moves with the head (`head_joint`).
fn ribbon(head: &Head, path: &[Vec3], width: f32, out: &mut MeshData, head_joint: u8, bones: Option<(u8, u8)>) {
    let n = path.len();
    let across = 5; // vertices across the lock
    let base = out.vertices.len() as u32;
    for (i, &p) in path.iter().enumerate() {
        let t = i as f32 / (n - 1) as f32;
        let along = if i + 1 < n { path[i + 1] - p } else { p - path[i - 1] }.normalize_or(Vec3::NEG_Y);
        let outward = (p - head.centre).normalize_or(Vec3::Z);
        let side = along.cross(outward).normalize_or(Vec3::X);
        let face = side.cross(along).normalize_or(outward);
        // full and round most of the way (an anime lock is a clump, not a spike), narrowing to a point at the end
        let end = ((t - 0.62) / 0.38).clamp(0.0, 1.0);
        let w = width * 1.3 * (0.8 + 0.2 * (t * 4.0).min(1.0)) * (1.0 - end * end * (3.0 - 2.0 * end)).powf(0.6).max(0.02);
        for k in 0..across {
            let s = k as f32 / (across - 1) as f32 * 2.0 - 1.0;
            // curved across: the edges sit back toward the head
            let q = p + side * s * w * 0.5 - face * (s * s) * w * 0.18;
            let nrm = (face * 0.85 + side * s * 0.5).normalize_or(face);
            out.vertices.push(Vertex { pos: q.into(), normal: nrm.into(), uv: [k as f32 / (across - 1) as f32, t] });
            match bones {
                // the first half bends from the root bone into the middle one; the rest goes with the middle one
                Some((b0, b1)) => {
                    let m = (t * 2.0).min(1.0);
                    out.joints.push([b0, b1, 0, 0]);
                    out.weights.push([1.0 - m, m, 0.0, 0.0]);
                }
                None => {
                    out.joints.push([head_joint, 0, 0, 0]);
                    out.weights.push([1.0, 0.0, 0.0, 0.0]);
                }
            }
        }
    }
    for i in 0..n as u32 - 1 {
        for k in 0..across as u32 - 1 {
            let a = base + i * across as u32 + k;
            let b = a + 1;
            let c = a + across as u32;
            let d = c + 1;
            out.indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
}

/// The cap: the head's ellipsoid a hair's breadth out, over the top and the back and down the sides (clear of the
/// face and ears), its picture's root colour.
fn cap(head: &Head, out: &mut MeshData, head_joint: u8) {
    let (rings, segs) = (14u32, 36u32);
    let base = out.vertices.len() as u32;
    let mut keep = Vec::new();
    for i in 0..=rings {
        let up = i as f32 / rings as f32 * 115.0;
        for j in 0..=segs {
            let around = j as f32 / segs as f32 * 360.0 - 180.0;
            // how far down it may come here: high over the face, lower at the sides, lowest at the back
            let a = around.abs();
            let limit = if a < 55.0 { 34.0 } else if a < 115.0 { 34.0 + (a - 55.0) / 60.0 * 46.0 } else { 80.0 + (a - 115.0) / 65.0 * 35.0 };
            let (p, n) = head.surface(around, up);
            let p = head.centre + (p - head.centre) * 1.012;
            out.vertices.push(Vertex { pos: p.into(), normal: n.into(), uv: [j as f32 / segs as f32, 0.04] });
            out.joints.push([head_joint, 0, 0, 0]);
            out.weights.push([1.0, 0.0, 0.0, 0.0]);
            keep.push(up <= limit);
        }
    }
    let row = segs + 1;
    for i in 0..rings {
        for j in 0..segs {
            let a = i * row + j;
            let (b, c, d) = (a + 1, a + row, a + row + 1);
            if keep[a as usize] && keep[b as usize] && keep[c as usize] && keep[d as usize] {
                out.indices.extend_from_slice(&[base + a, base + c, base + b, base + b, base + c, base + d]);
            }
        }
    }
}

/// The hair's picture: root colour to tip colour down the lock, darker strand lines, and the shine ring.
fn picture(s: &Style) -> Image {
    let (w, h) = (64u32, 256u32);
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    let srgb = |l: f32| {
        let l = l.clamp(0.0, 1.0);
        ((if l <= 0.0031308 { l * 12.92 } else { 1.055 * l.powf(1.0 / 2.4) - 0.055 }) * 255.0 + 0.5) as u8
    };
    for y in 0..h {
        let t = y as f32 / (h - 1) as f32;
        for x in 0..w {
            let u = x as f32 / (w - 1) as f32;
            let mut c = [0.0f32; 3];
            for k in 0..3 {
                c[k] = s.root[k] + (s.tip[k] - s.root[k]) * t.powf(0.8);
            }
            // strand lines along the lock
            let strand = 0.92 + 0.08 * ((u * 9.0 * std::f32::consts::PI).sin() * 0.5 + 0.5);
            // the shine ring: a bright band a fifth of the way down, shaped like a row of brush strokes
            let wave = 0.012 * (u * 3.0 * std::f32::consts::TAU).sin();
            let band = (1.0 - ((t - 0.2 - wave).abs() / 0.035).min(1.0)) * s.shine;
            for ck in c.iter_mut().take(3) {
                let v = *ck * strand;
                *ck = v + (1.0 - v) * band * 0.75;
            }
            let i = ((y * w + x) * 4) as usize;
            rgba[i] = srgb(c[0]);
            rgba[i + 1] = srgb(c[1]);
            rgba[i + 2] = srgb(c[2]);
            rgba[i + 3] = 255;
        }
    }
    Image { rgba, width: w, height: h }
}

/// Puts the hairstyle on the model in place of its own hair. Returns how many locks were made (0: no head found).
pub fn apply(file: &mut ModelFile, s: &Style) -> usize {
    let Some((head, head_node)) = find_head(file) else { return 0 };
    // the skin that bends the head, and the head's place in it
    let Some((skin_i, head_joint)) = file.skins.iter().enumerate().find_map(|(i, sk)| sk.joints.iter().position(|&j| j == head_node).map(|k| (i, k as u8))) else { return 0 };
    // the base's own hair goes
    let hair_mats: Vec<bool> = file.materials.iter().map(|m| m.name.to_ascii_lowercase().contains("hair")).collect();
    for mesh in file.meshes.iter_mut() {
        let keep: Vec<bool> = mesh.parts.iter().map(|(_, m)| !m.is_some_and(|m| hair_mats.get(m).copied().unwrap_or(false))).collect();
        let mut k = keep.iter();
        mesh.parts.retain(|_| *k.next().unwrap());
        let mut k = keep.iter();
        if mesh.morphs.len() == keep.len() {
            mesh.morphs.retain(|_| *k.next().unwrap());
        }
    }
    // the hair's own skin: the head first (as the base's skin binds it), then each swinging lock's bones
    let head_bind = file.skins[skin_i].inverse_bind[head_joint as usize];
    let head_world = head_bind.inverse();
    let mut hair_joints: Vec<usize> = vec![head_node];
    let mut hair_binds: Vec<Mat4> = vec![head_bind];
    let mut chains: Vec<SpringChain> = Vec::new();
    let colliders: Vec<usize> = (0..file.spring_colliders.len()).collect();
    let hair_head: u8 = 0;
    // the locks
    let mut data = MeshData::default();
    let mut locks = 0;
    for (gi, g) in s.groups.iter().enumerate() {
        for i in 0..g.count {
            let seed = (gi as u32) * 1000 + i as u32;
            let fa = (i as f32 + 0.5) / g.count as f32;
            let around = g.around.0 + (g.around.1 - g.around.0) * (fa + (hash(seed, 1) - 0.5) / g.count as f32);
            let up = g.up.0 + (g.up.1 - g.up.0) * hash(seed, 2);
            let (root, normal) = head.surface(around, up);
            let root = head.centre + (root - head.centre) * 0.97;
            let len = g.length * (1.0 + (hash(seed, 3) - 0.5) * 2.0 * g.length_jitter);
            // later groups lie over earlier ones
            let gap = 0.004 + gi as f32 * 0.0025 + hash(seed, 4) * 0.003;
            let path = grow(&head, g, root, normal, len, seed, gap);
            // locks past the crown swing: three bones (root, middle, tip), while the skin has room (256 bones)
            // (the bangs hold their shape, as anime bangs do: they'd hang into the eyes)
            let bones = if gi > 0 && g.lean < 0.5 && len > 0.07 && hair_joints.len() + 3 <= 255 {
                let at = [path[0], path[path.len() / 2], path[path.len() - 1]];
                let mut parent_world = head_world;
                let mut parent_node = head_node;
                let mut ids = [0u8; 3];
                for (k, &p) in at.iter().enumerate() {
                    let local = parent_world.inverse().transform_point3(p);
                    file.nodes.push(hearth_assets::NodeAsset { name: format!("Hair lock {locks} {k}"), translation: local, rotation: Quat::IDENTITY, scale: Vec3::ONE, mesh: None, skin: None, light: None, children: Vec::new() });
                    let n = file.nodes.len() - 1;
                    file.nodes[parent_node].children.push(n);
                    let world = parent_world * Mat4::from_translation(local);
                    ids[k] = hair_joints.len() as u8;
                    hair_joints.push(n);
                    hair_binds.push(world.inverse());
                    parent_world = world;
                    parent_node = n;
                }
                let n0 = hair_joints[ids[0] as usize];
                let springy = |node: usize, stiffness: f32| SpringJoint { node, hit_radius: (g.width * 0.25).max(0.01), stiffness, gravity_power: 0.08, gravity_dir: Vec3::NEG_Y, drag: 0.45 };
                chains.push(SpringChain { joints: vec![springy(n0, 1.8), springy(n0 + 1, 1.3), springy(n0 + 2, 1.0)], colliders: colliders.clone() });
                Some((ids[0], ids[1]))
            } else {
                None
            };
            ribbon(&head, &path, g.width * (0.85 + hash(seed, 5) * 0.3), &mut data, hair_head, bones);
            locks += 1;
        }
    }
    // the scalp cap under the locks: the head's top and back in the hair's colour, so no skin shows between them
    cap(&head, &mut data, hair_head);
    // its picture and anime material
    file.images.push(picture(s));
    let tex = file.images.len() - 1;
    let shade = [s.root[0] * 0.62, s.root[1] * 0.6, s.root[2] * 0.75];
    file.materials.push(MaterialAsset {
        name: format!("Hair_{}_HAIR", s.name),
        color: [1.0, 1.0, 1.0, 1.0],
        roughness: 0.5,
        texture: Some(tex),
        double_sided: true,
        toon: Some(ToonAsset { shade, outline: true, unlit: false }),
        ..MaterialAsset::default()
    });
    let mat = file.materials.len() - 1;
    file.meshes.push(hearth_assets::MeshAsset { name: format!("Hair {}", s.name), parts: vec![(data, Some(mat))], morphs: vec![Vec::new()] });
    let mesh = file.meshes.len() - 1;
    file.nodes.push(hearth_assets::NodeAsset {
        name: "Hair".into(),
        translation: Vec3::ZERO,
        rotation: Quat::IDENTITY,
        scale: Vec3::ONE,
        mesh: Some(mesh),
        skin: Some(file.skins.len()),
        light: None,
        children: Vec::new(),
    });
    file.roots.push(file.nodes.len() - 1);
    file.skins.push(hearth_assets::SkinAsset { joints: hair_joints, inverse_bind: hair_binds });
    file.springs.extend(chains);
    locks
}
