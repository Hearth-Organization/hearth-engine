//! Extras made by the creator itself, not taken from a VRoid character: cat ears, a striped tail that swings, bat
//! wings, hair in two colours (split down the middle), stripes on an outfit's dark cloth, and fishnet thigh-highs.
//! Each is placed from the character's own body (her head, eyes, hips, chest and legs), so they fit any base and
//! follow the body sliders (they're added before the reshape).

use glam::{Mat4, Quat, Vec2, Vec3};
use hearth_assets::{Image, MaterialAsset, MeshAsset, ModelFile, NodeAsset, SkinAsset, SpringChain, SpringJoint, ToonAsset};
use hearth_render::{MeshData, Vertex};

use crate::hair_parts::rest_world;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Extras {
    pub ears: bool,
    pub tail: bool,
    pub wings: bool,
    /// The second hair colour (her right side), sRGB 0..1.
    pub hair2: Option<[f32; 3]>,
    /// White stripes on the outfit's dark cloth.
    pub stripes: bool,
    pub fishnets: bool,
    /// Two horns curving back from her temples (demons, dragonkin).
    pub horns: bool,
    /// Feathered wings in this colour (sRGB 0..1): layered feathers like a fallen angel's (black) or an angel's (white),
    /// in place of the bat wings.
    pub feathers: Option<[f32; 3]>,
}

impl Extras {
    /// As saved: "ears,tail,wings,stripes,fishnets,hair2=#eeeeee" (only what's on).
    pub fn to_spec(&self) -> String {
        let mut out: Vec<String> = Vec::new();
        for (on, name) in [(self.ears, "ears"), (self.tail, "tail"), (self.wings, "wings"), (self.stripes, "stripes"), (self.fishnets, "fishnets"), (self.horns, "horns")] {
            if on {
                out.push(name.into());
            }
        }
        for (key, col) in [("hair2", self.hair2), ("feathers", self.feathers)] {
            if let Some(c) = col {
                out.push(format!("{key}=#{:02x}{:02x}{:02x}", (c[0] * 255.0).round() as u8, (c[1] * 255.0).round() as u8, (c[2] * 255.0).round() as u8));
            }
        }
        out.join(",")
    }

    pub fn from_spec(spec: &str) -> Extras {
        let mut e = Extras::default();
        for part in spec.split(',').map(str::trim) {
            match part.split_once('=') {
                Some((key @ ("hair2" | "feathers"), hex)) => {
                    let hex = hex.trim_start_matches('#');
                    if let (6, Ok(n)) = (hex.len(), u32::from_str_radix(hex, 16)) {
                        let c = Some([((n >> 16) & 255) as f32 / 255.0, ((n >> 8) & 255) as f32 / 255.0, (n & 255) as f32 / 255.0]);
                        if key == "hair2" {
                            e.hair2 = c;
                        } else {
                            e.feathers = c;
                        }
                    }
                }
                _ => match part {
                    "ears" => e.ears = true,
                    "tail" => e.tail = true,
                    "wings" => e.wings = true,
                    "stripes" => e.stripes = true,
                    "fishnets" => e.fishnets = true,
                    "horns" => e.horns = true,
                    _ => {}
                },
            }
        }
        e
    }
}

fn humanoid(file: &ModelFile, bone: &str) -> Option<usize> {
    file.humanoid.iter().find(|(b, _)| b == bone).map(|(_, n)| *n)
}

fn name_of(file: &ModelFile, m: Option<usize>) -> String {
    m.and_then(|m| file.materials.get(m)).map(|m| m.name.to_ascii_lowercase()).unwrap_or_default()
}

/// Points of the parts whose material names contain all of `words`.
fn points(file: &ModelFile, words: &[&str]) -> Vec<Vec3> {
    let mut out = Vec::new();
    for mesh in &file.meshes {
        for (data, mat) in &mesh.parts {
            let n = name_of(file, *mat);
            if words.iter().all(|w| n.contains(w)) {
                let used = crate::drawn(data);
                out.extend(data.vertices.iter().zip(&used).filter(|(_, u)| **u).map(|(v, _)| Vec3::from(v.pos)));
            }
        }
    }
    out
}

/// A plain picture of one colour (or a made one).
fn picture(w: u32, h: u32, f: impl Fn(u32, u32) -> [u8; 4]) -> Image {
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            rgba.extend_from_slice(&f(x, y));
        }
    }
    Image { rgba, width: w, height: h }
}

fn add_material(file: &mut ModelFile, name: &str, img: Image, shade: [f32; 3], double: bool) -> usize {
    file.images.push(img);
    let tex = file.images.len() - 1;
    file.materials.push(MaterialAsset { name: name.into(), color: [1.0; 4], roughness: 0.6, texture: Some(tex), double_sided: double, toon: Some(ToonAsset { shade, outline: true, unlit: false }), ..MaterialAsset::default() });
    file.materials.len() - 1
}

/// A new bone under `parent`, placed at `at` (model space, no turn).
pub(crate) fn add_bone(file: &mut ModelFile, parent: usize, name: &str, at: Vec3, world: &[Mat4]) -> usize {
    let parent_world = world.get(parent).copied().unwrap_or(Mat4::IDENTITY);
    let (scale, rotation, translation) = (parent_world.inverse() * Mat4::from_translation(at)).to_scale_rotation_translation();
    file.nodes.push(NodeAsset { name: name.into(), translation, rotation, scale, mesh: None, skin: None, light: None, children: Vec::new() });
    let n = file.nodes.len() - 1;
    file.nodes[parent].children.push(n);
    n
}

/// A skinned mesh part drawn by a new node, bent by `joints` (bones placed at rest as now).
fn add_skinned(file: &mut ModelFile, name: &str, parts: Vec<(MeshData, Option<usize>)>, joints: Vec<usize>) {
    let world = rest_world(file);
    let inverse_bind = joints.iter().map(|&j| world[j].inverse()).collect();
    file.skins.push(SkinAsset { joints, inverse_bind });
    let skin = file.skins.len() - 1;
    let n = parts.len();
    file.meshes.push(MeshAsset { name: name.into(), parts, morphs: vec![Vec::new(); n] });
    file.nodes.push(NodeAsset { name: name.into(), translation: Vec3::ZERO, rotation: Quat::IDENTITY, scale: Vec3::ONE, mesh: Some(file.meshes.len() - 1), skin: Some(skin), light: None, children: Vec::new() });
    file.roots.push(file.nodes.len() - 1);
}

/// Flat triangles (each its own corners and facing), all on one joint.
fn flat(tris: &[[(Vec3, Vec2); 3]], joint: u8) -> MeshData {
    let mut d = MeshData::default();
    for t in tris {
        let n = (t[1].0 - t[0].0).cross(t[2].0 - t[0].0).normalize_or(Vec3::Z);
        for (p, uv) in t {
            d.vertices.push(Vertex { pos: (*p).into(), normal: n.into(), uv: (*uv).into() });
            d.joints.push([joint, 0, 0, 0]);
            d.weights.push([1.0, 0.0, 0.0, 0.0]);
            d.indices.push(d.vertices.len() as u32 - 1);
        }
    }
    d
}

/// Puts the extras on. Gives notes on what was added.
pub fn apply(file: &mut ModelFile, e: &Extras) -> Vec<String> {
    let mut said = Vec::new();
    if let Some(c) = e.hair2 {
        said.push(format!("{} hair triangles in the second colour", split_hair(file, c)));
    }
    if e.stripes {
        said.push(format!("stripes on {} cloth parts", stripes(file)));
    }
    if e.fishnets && fishnets(file) {
        said.push("fishnets".into());
    }
    if e.ears && ears(file) {
        said.push("cat ears".into());
    }
    if e.tail && tail(file) {
        said.push("tail".into());
    }
    if let Some(c) = e.feathers {
        if feathered_wings(file, c) {
            said.push("feathered wings".into());
        }
    } else if e.wings && wings(file) {
        said.push("wings".into());
    }
    if e.horns && horns(file) {
        said.push("horns".into());
    }
    said
}

/// Where her eyes are, and how far apart (her face's size).
fn eyes(file: &ModelFile) -> Option<(Vec3, Vec3, f32)> {
    let pts = points(file, &["iris"]);
    let (l, r): (Vec<Vec3>, Vec<Vec3>) = pts.iter().partition(|p| p.x > 0.0);
    if l.is_empty() || r.is_empty() {
        return None;
    }
    let avg = |v: &[Vec3]| v.iter().fold(Vec3::ZERO, |a, p| a + *p) / v.len() as f32;
    let (cl, cr) = (avg(&l), avg(&r));
    Some((cl, cr, (cl.x - cr.x).abs()))
}

/// Two-colour hair: the triangles on her right (−x) get a copy of their material with its picture repainted.
fn split_hair(file: &mut ModelFile, colour: [f32; 3]) -> usize {
    let mut moved = 0;
    let mut copies: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
    for mi in 0..file.meshes.len() {
        let mut new_parts = Vec::new();
        for pi in 0..file.meshes[mi].parts.len() {
            let mat = file.meshes[mi].parts[pi].1;
            let n = name_of(file, mat);
            if !n.contains("hair") || n.contains("catear") {
                continue;
            }
            let Some(m) = mat else { continue };
            let data = &file.meshes[mi].parts[pi].0;
            let (mut keep, mut other) = (Vec::new(), Vec::new());
            for tri in data.indices.chunks(3).filter(|t| t.len() == 3) {
                let c = tri.iter().map(|&i| Vec3::from(data.vertices[i as usize].pos)).fold(Vec3::ZERO, |a, p| a + p) / 3.0;
                if c.x < 0.0 { other.extend_from_slice(tri) } else { keep.extend_from_slice(tri) }
            }
            if other.is_empty() {
                continue;
            }
            moved += other.len() / 3;
            let copy = *copies.entry(m).or_insert_with(|| {
                let mut mat = file.materials[m].clone();
                mat.name = format!("{} (second colour)", mat.name);
                if let Some(t) = mat.texture {
                    let mut img = file.images[t].clone();
                    crate::colors::repaint(&mut img.rgba, colour, crate::colors::How::Tint);
                    file.images.push(img);
                    mat.texture = Some(file.images.len() - 1);
                }
                if let Some(toon) = mat.toon.as_mut() {
                    toon.shade = [0.72, 0.72, 0.8];
                }
                file.materials.push(mat);
                file.materials.len() - 1
            });
            let mut part = data.clone();
            part.indices = other;
            file.meshes[mi].parts[pi].0.indices = keep;
            new_parts.push((part, Some(copy)));
        }
        let added = new_parts.len();
        file.meshes[mi].parts.extend(new_parts);
        if !file.meshes[mi].morphs.is_empty() {
            file.meshes[mi].morphs.extend(std::iter::repeat_with(Vec::new).take(added));
        }
    }
    moved
}

/// White stripes (by the angle round her body) on the dark cloth of her outfit (not shoes or accessories).
fn stripes(file: &mut ModelFile) -> usize {
    let hips = humanoid(file, "hips").map(|n| rest_world(file)[n].w_axis.truncate()).unwrap_or(Vec3::new(0.0, 0.9, 0.0));
    let mut done = 0;
    for mi in 0..file.meshes.len() {
        for pi in 0..file.meshes[mi].parts.len() {
            let n = name_of(file, file.meshes[mi].parts[pi].1);
            if !n.contains("cloth") || n.contains("shoe") || n.contains("accessory") {
                continue;
            }
            let Some(tex) = file.meshes[mi].parts[pi].1.and_then(|m| file.materials[m].texture) else { continue };
            let data = file.meshes[mi].parts[pi].0.clone();
            let Some(img) = file.images.get_mut(tex) else { continue };
            let band = std::f32::consts::TAU / 44.0;
            crate::makeup::paint(img, &data, &move |p| {
                let a = (p.x - hips.x).atan2(p.z - hips.z) + std::f32::consts::PI;
                if ((a / band) as i32) % 2 == 0 { 1.0 } else { 0.0 }
            }, &|px, _| {
                // only dark cloth turns white (frills, trims and lace keep their colour), keeping its folds' shading
                let l = 0.2126 * px[0] + 0.7152 * px[1] + 0.0722 * px[2];
                if l > 0.06 {
                    return px;
                }
                let shade = (l / 0.03).clamp(0.55, 1.15);
                [0.78 * shade, 0.78 * shade, 0.82 * shade]
            });
            done += 1;
        }
    }
    done
}

/// Fishnet thigh-highs painted on the legs' skin: a diamond net from the ankles to the middle of the thighs, with a
/// lace band at the top.
fn fishnets(file: &mut ModelFile) -> bool {
    let world = rest_world(file);
    let at = |b: &str| humanoid(file, b).map(|n| world[n].w_axis.truncate());
    let (Some(ul), Some(ur), Some(ll), Some(lr), Some(fl)) = (at("leftUpperLeg"), at("rightUpperLeg"), at("leftLowerLeg"), at("rightLowerLeg"), at("leftFoot")) else { return false };
    let top = ul.y - (ul.y - ll.y) * 0.5;
    let bottom = fl.y;
    let legs = [(ul, ll), (ur, lr)];
    let mut any = false;
    for mi in 0..file.meshes.len() {
        for pi in 0..file.meshes[mi].parts.len() {
            let n = name_of(file, file.meshes[mi].parts[pi].1);
            if !(n.contains("body") && n.contains("skin")) {
                continue;
            }
            let Some(tex) = file.meshes[mi].parts[pi].1.and_then(|m| file.materials[m].texture) else { continue };
            let data = file.meshes[mi].parts[pi].0.clone();
            let Some(img) = file.images.get_mut(tex) else { continue };
            crate::makeup::paint(img, &data, &move |p| {
                if p.y > top || p.y < bottom {
                    return 0.0;
                }
                // which leg, and where round it
                let (u, l) = if (p.x - legs[0].0.x).abs() < (p.x - legs[1].0.x).abs() { legs[0] } else { legs[1] };
                let k = ((u.y - p.y) / (u.y - l.y).max(0.01)).clamp(0.0, 1.0);
                let centre = u.lerp(l, k.min(1.0));
                let round = (p.x - centre.x).atan2(p.z - centre.z) * 0.055;
                // the lace band
                if p.y > top - 0.03 {
                    return 1.0;
                }
                let cell = 0.014;
                let f = |v: f32| {
                    let t = (v / cell).fract().abs();
                    t.min(1.0 - t)
                };
                if f(p.y + round) < 0.1 || f(p.y - round) < 0.1 { 1.0 } else { 0.0 }
            }, &|px, _| [px[0] * 0.08, px[1] * 0.08, px[2] * 0.09]);
            any = true;
        }
    }
    any
}

/// Cat ears on her head: black fur outside, pale pink inside, tilted out a little; bent with the head.
/// Two horns from her temples, curving up and back, ridged and darker toward their tips.
fn horns(file: &mut ModelFile) -> bool {
    let (Some(head), Some((cl, cr, gap))) = (humanoid(file, "head"), eyes(file)) else { return false };
    let hair_top = points(file, &["hair"]).iter().map(|p| p.y).fold(f32::MIN, f32::max);
    let top_y = if hair_top > cl.y { hair_top } else { cl.y + gap * 2.2 };
    let horn = add_material(file, "Horn_Dark", picture(4, 4, |_, _| [38, 30, 34, 255]), [0.55, 0.5, 0.55], true);
    let mut tris = Vec::new();
    let sides = 8;
    let rings = 9;
    for side in [1.0f32, -1.0] {
        let eye = if side > 0.0 { cl } else { cr };
        let base = Vec3::new(eye.x * 1.3, top_y - gap * 0.55, eye.z - gap * 0.55);
        let at = |t: f32| base + Vec3::new(side * 0.35 * t, 1.1 * t - 0.25 * t * t, -0.9 * t * t) * gap * 1.7;
        let radius = |t: f32| gap * 0.2 * (1.0 - t).max(0.04);
        let mut ring_pts: Vec<Vec<Vec3>> = Vec::new();
        for k in 0..=rings {
            let t = k as f32 / rings as f32;
            let c = at(t);
            let d = (at((t + 0.02).min(1.0)) - at((t - 0.02).max(0.0))).normalize_or_zero();
            let u = d.cross(Vec3::X).normalize_or_zero();
            let u = if u.length_squared() < 0.5 { d.cross(Vec3::Z).normalize_or_zero() } else { u };
            let v = d.cross(u);
            // ridges: every other ring a touch wider
            let r = radius(t) * if k % 2 == 0 { 1.0 } else { 1.08 };
            ring_pts.push((0..sides).map(|i| {
                let a = std::f32::consts::TAU * i as f32 / sides as f32;
                c + (u * a.cos() + v * a.sin()) * r
            }).collect());
        }
        let z = Vec2::ZERO;
        for k in 0..rings {
            for i in 0..sides {
                let j = (i + 1) % sides;
                let (a, b, c2, d2) = (ring_pts[k][i], ring_pts[k][j], ring_pts[k + 1][j], ring_pts[k + 1][i]);
                if side > 0.0 {
                    tris.push([(a, z), (b, z), (c2, z)]);
                    tris.push([(a, z), (c2, z), (d2, z)]);
                } else {
                    tris.push([(a, z), (c2, z), (b, z)]);
                    tris.push([(a, z), (d2, z), (c2, z)]);
                }
            }
        }
    }
    add_skinned(file, "Horns", vec![(flat(&tris, 0), Some(horn))], vec![head]);
    true
}

fn ears(file: &mut ModelFile) -> bool {
    let (Some(head), Some((cl, cr, gap))) = (humanoid(file, "head"), eyes(file)) else { return false };
    let hair_top = points(file, &["hair"]).iter().map(|p| p.y).fold(f32::MIN, f32::max);
    let top_y = if hair_top > cl.y { hair_top } else { cl.y + gap * 2.2 };
    let outer = add_material(file, "CatEar_Outer_HAIR", picture(4, 4, |_, _| [22, 20, 26, 255]), [0.6, 0.55, 0.7], true);
    let inner = add_material(file, "CatEar_Inner", picture(4, 4, |_, _| [235, 205, 215, 255]), [0.8, 0.6, 0.66], true);
    let (mut o, mut i) = (Vec::new(), Vec::new());
    for side in [1.0f32, -1.0] {
        let eye = if side > 0.0 { cl } else { cr };
        let base = Vec3::new(eye.x * 1.55, top_y - gap * 0.32, eye.z - gap * 1.15);
        let h = gap * 1.05;
        let w = gap * 0.5;
        let d = gap * 0.2;
        let out = Vec3::new(side * 0.35, 1.0, 0.05).normalize();
        let across = Vec3::new(1.0, -side * 0.35, 0.0).normalize();
        let tip = base + out * h;
        let (fl, fr) = (base - across * w + Vec3::Z * d, base + across * w + Vec3::Z * d);
        let (bl, br) = (base - across * w - Vec3::Z * d, base + across * w - Vec3::Z * d);
        let inset = |p: Vec3| p.lerp(tip, 0.18) + Vec3::Z * d * 0.4;
        let z = Vec2::ZERO;
        // front: a pink middle inside a black rim
        i.push([(inset(fl), z), (inset(fr), z), (inset(tip.lerp(base, 0.12)), z)]);
        o.push([(fl, z), (fr, z), (tip, z)]);
        // back and sides
        o.push([(br, z), (bl, z), (tip, z)]);
        o.push([(bl, z), (fl, z), (tip, z)]);
        o.push([(fr, z), (br, z), (tip, z)]);
    }
    add_skinned(file, "Cat ears", vec![(flat(&o, 0), Some(outer)), (flat(&i, 0), Some(inner))], vec![head]);
    true
}

/// A tail: a chain of swinging bones from just above her rear, down and out with a curl, a furry tube round them
/// striped black and white.
fn tail(file: &mut ModelFile) -> bool {
    let Some(hips) = humanoid(file, "hips") else { return false };
    let world = rest_world(file);
    let h = world[hips].w_axis.truncate();
    let skin = points(file, &["body", "skin"]);
    let back = skin.iter().filter(|p| p.x.abs() < 0.05 && (p.y - h.y).abs() < 0.08).map(|p| p.z).fold(f32::MAX, f32::min);
    if back == f32::MAX {
        return false;
    }
    let root = Vec3::new(0.0, h.y - 0.05, back + 0.015);
    let n = 12usize;
    let length = 0.8f32;
    // its shape at rest: out and down, then curling up at the end
    let at = |t: f32| root + Vec3::new(0.0, -0.32 * (t * 2.2).sin() * t.min(0.7) + 0.22 * (t - 0.6).max(0.0).powi(2) * 4.0, -length * t * 0.75);
    let mut bones = Vec::new();
    let mut parent = hips;
    for k in 0..=n {
        let b = add_bone(file, parent, &format!("J_Sec_Tail_{k:02}"), at(k as f32 / n as f32), &rest_world(file));
        bones.push(b);
        parent = b;
    }
    let joints: Vec<SpringJoint> = bones.iter().map(|&node| SpringJoint { node, hit_radius: 0.03, stiffness: 0.9, gravity_power: 0.12, gravity_dir: Vec3::NEG_Y, drag: 0.25 }).collect();
    file.springs.push(SpringChain { joints, colliders: Vec::new() });
    // the tube: rings along the bones, fur tufted at the tip
    let mat = add_material(file, "Tail_FUR", picture(16, 256, |x, y| {
        let band = (y / 26) % 2 == 0;
        let fuzz = ((x * 7 + y * 13) % 11) as u8;
        if band { [230 - fuzz, 228 - fuzz, 232 - fuzz, 255] } else { [24 + fuzz, 22 + fuzz, 28 + fuzz, 255] }
    }), [0.62, 0.6, 0.7], false);
    let mut d = MeshData::default();
    let around = 12usize;
    let rings = n * 3;
    for r in 0..=rings {
        let t = r as f32 / rings as f32;
        let c = at(t);
        let ahead = (at((t + 0.01).min(1.0)) - at((t - 0.01).max(0.0))).normalize_or(Vec3::NEG_Z);
        let side = ahead.cross(Vec3::X).normalize_or(Vec3::Y);
        let up = ahead.cross(side).normalize_or(Vec3::X);
        let radius = 0.034 * (1.0 - 0.25 * t) + 0.012 * ((t - 0.85).max(0.0) / 0.15) - 0.03 * ((t - 0.97).max(0.0) / 0.03);
        let bone = ((t * n as f32).round() as usize).min(n);
        let next = (bone + 1).min(n);
        let frac = (t * n as f32 - bone as f32).clamp(0.0, 1.0);
        for a in 0..=around {
            let ang = a as f32 / around as f32 * std::f32::consts::TAU;
            let dir = side * ang.cos() + up * ang.sin();
            d.vertices.push(Vertex { pos: (c + dir * radius.max(0.004)).into(), normal: dir.into(), uv: [a as f32 / around as f32, t] });
            d.joints.push([bone as u8, next as u8, 0, 0]);
            d.weights.push([1.0 - frac * 0.5, frac * 0.5, 0.0, 0.0]);
        }
    }
    let stride = (around + 1) as u32;
    for r in 0..rings as u32 {
        for a in 0..around as u32 {
            let (p, q) = (r * stride + a, (r + 1) * stride + a);
            d.indices.extend_from_slice(&[p, q, p + 1, p + 1, q, q + 1]);
        }
    }
    add_skinned(file, "Tail", vec![(d, Some(mat))], bones);
    true
}

/// Bat wings on her upper back: a dark membrane between three long fingers, scalloped between them, on one bone each
/// (the creator flaps them slowly).
fn wings(file: &mut ModelFile) -> bool {
    let Some(chest) = humanoid(file, "upperChest").or_else(|| humanoid(file, "chest")) else { return false };
    let world = rest_world(file);
    let c = world[chest].w_axis.truncate();
    let skin = points(file, &["body", "skin"]);
    let back = skin.iter().filter(|p| p.x.abs() < 0.06 && (p.y - c.y).abs() < 0.06).map(|p| p.z).fold(f32::MAX, f32::min);
    let back = if back == f32::MAX { c.z - 0.1 } else { back };
    // the membrane picture: dark, with darker veins along the fingers, lighter towards the edge
    let mat = add_material(file, "Wing_MEMBRANE", picture(128, 128, |x, y| {
        let u = x as f32 / 127.0;
        let v = y as f32 / 127.0;
        let edge = (u + v) * 0.5;
        let vein = [0.0f32, 0.5, 1.0].iter().any(|&k| (v - k * u).abs() < 0.018);
        let base = 18.0 + 22.0 * edge;
        if vein { [10, 8, 14, 255] } else { [base as u8, (base * 0.9) as u8, (base * 1.15) as u8, 255] }
    }), [0.55, 0.5, 0.65], true);
    let mut parts = Vec::new();
    let mut joints = Vec::new();
    for side in [1.0f32, -1.0] {
        let root = Vec3::new(side * 0.06, c.y + 0.03, back - 0.01);
        let bone = add_bone(file, chest, if side > 0.0 { "J_Wing_L" } else { "J_Wing_R" }, root, &world);
        joints.push(bone);
        let j = (joints.len() - 1) as u8;
        let s = |x: f32, y: f32, z: f32| root + Vec3::new(side * x, y, -z);
        let elbow = s(0.26, 0.2, 0.1);
        let tips = [s(0.62, 0.36, 0.16), s(0.7, 0.02, 0.17), s(0.52, -0.28, 0.14), s(0.16, -0.2, 0.06)];
        let uv_of = |p: Vec3| Vec2::new(((p - root).x * side / 0.75).clamp(0.0, 1.0), (((p - root).y + 0.32) / 0.7).clamp(0.0, 1.0));
        let mut tris = Vec::new();
        // the arm's leading edge: root, elbow, first tip
        let mut outline = vec![root, elbow, tips[0]];
        // scallops between tips (each edge bows in toward the elbow)
        for w in tips.windows(2) {
            for k in 1..6 {
                let t = k as f32 / 6.0;
                let straight = w[0].lerp(w[1], t);
                let sag = (t * std::f32::consts::PI).sin() * 0.28;
                outline.push(straight.lerp(elbow, sag));
            }
            outline.push(w[1]);
        }
        // back to the root along the last edge, bowed
        for k in 1..5 {
            let t = k as f32 / 5.0;
            outline.push(tips[3].lerp(root, t).lerp(elbow, (t * std::f32::consts::PI).sin() * 0.15));
        }
        for w in outline.windows(2).skip(1) {
            tris.push([(elbow, uv_of(elbow)), (w[0], uv_of(w[0])), (w[1], uv_of(w[1]))]);
        }
        tris.push([(root, uv_of(root)), (elbow, uv_of(elbow)), (*outline.last().unwrap(), uv_of(*outline.last().unwrap()))]);
        // the finger bones: thin dark ridges
        parts.push((flat(&tris, j), Some(mat)));
    }
    add_skinned(file, "Wings", parts, joints);
    true
}

/// Feathered wings: rows of tapered feathers fanned from each wing's arm (long primaries from the wrist, secondaries
/// along the forearm, tertials by the body, two rows of short coverts over their roots), each feather its own shape
/// with a shaft and barbs painted on, so it reads as feathers from the front, the back and the side.
fn feathered_wings(file: &mut ModelFile, colour: [f32; 3]) -> bool {
    let Some(chest) = humanoid(file, "upperChest").or_else(|| humanoid(file, "chest")) else { return false };
    let world = rest_world(file);
    let c = world[chest].w_axis.truncate();
    let skin = points(file, &["body", "skin"]);
    let back = skin.iter().filter(|p| p.x.abs() < 0.06 && (p.y - c.y).abs() < 0.06).map(|p| p.z).fold(f32::MAX, f32::min);
    let back = if back == f32::MAX { c.z - 0.1 } else { back };
    let lum = colour[0] * 0.3 + colour[1] * 0.59 + colour[2] * 0.11;
    let to8 = |x: f32| (x.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8;
    let lin = |x: f32| x.powf(2.2);
    let base = [lin(colour[0]), lin(colour[1]), lin(colour[2])];
    // the feather picture: across (u) and along (v); a pale shaft, barbs slanting out from it, lighter at the edges
    let mat = add_material(file, "Wing_FEATHER", picture(64, 128, |x, y| {
        let u = x as f32 / 63.0;
        let v = y as f32 / 127.0;
        let off = (u - 0.5).abs();
        let shaft = off < 0.035;
        let barb = ((off * 4.0 - v * 9.0).rem_euclid(1.0)) < 0.12;
        // dark feathers keep a sheen towards their edges (so a black wing still shows each feather)
        let edge = if lum < 0.3 { 1.0 + off * 2.4 } else { 0.8 + off * 0.5 };
        let k = if shaft { if lum < 0.4 { 2.6 } else { 0.82 } } else { edge * if barb { 0.93 } else { 1.0 } };
        // dark colours are lifted in their own (sRGB) terms, so the sheen shows; light ones shade in linear
        if lum < 0.3 {
            let lift = |x: f32| ((x * k + (k - 1.0) * 0.05).clamp(0.0, 1.0) * 255.0) as u8;
            return [lift(colour[0]), lift(colour[1]), lift(colour[2]), 255];
        }
        [to8(base[0] * k), to8(base[1] * k), to8(base[2] * k), 255]
    }), if lum < 0.3 { [0.6, 0.55, 0.75] } else { [0.78, 0.76, 0.9] }, true);
    let mut parts = Vec::new();
    let mut joints = Vec::new();
    for side in [1.0f32, -1.0] {
        let root = Vec3::new(side * 0.06, c.y + 0.03, back - 0.01);
        let bone = add_bone(file, chest, if side > 0.0 { "J_Wing_L" } else { "J_Wing_R" }, root, &world);
        joints.push(bone);
        let j = (joints.len() - 1) as u8;
        let s = |x: f32, y: f32, z: f32| root + Vec3::new(side * x, y, -z);
        let elbow = s(0.25, 0.19, 0.09);
        let wrist = s(0.55, 0.3, 0.15);
        let mut tris: Vec<[(Vec3, Vec2); 3]> = Vec::new();
        // one feather: from `at`, `len` long, at angle `deg` in the wing (0 straight out, -90 straight down), `wide`
        // across, pushed back `behind` so rows overlap without fighting
        let mut feather = |at: Vec3, deg: f32, len: f32, wide: f32, behind: f32| {
            let a = deg.to_radians();
            let dir = Vec3::new(side * a.cos(), a.sin(), -0.12).normalize();
            let across = dir.cross(Vec3::Z).normalize_or(Vec3::X);
            let at = at + Vec3::new(0.0, 0.0, -behind);
            const N: usize = 7;
            let mut left = Vec::new();
            let mut right = Vec::new();
            for k in 0..=N {
                let t = k as f32 / N as f32;
                // narrow at the quill, full by a fifth of the way, a rounded point at the tip; a slight curl back
                let w = wide * (t * 5.0).min(1.0) * (1.0 - t * t).max(0.0).sqrt().max(if k == N { 0.0 } else { 0.08 });
                let p = at + dir * (len * t) + Vec3::new(0.0, 0.0, -0.02 * t * t);
                left.push((p - across * w * 0.5, Vec2::new(0.0, t)));
                right.push((p + across * w * 0.5, Vec2::new(1.0, t)));
            }
            for k in 0..N {
                tris.push([left[k], right[k], right[k + 1]]);
                tris.push([left[k], right[k + 1], left[k + 1]]);
            }
        };
        // primaries: fanned from the wrist, longest at the leading edge
        for i in 0..12 {
            let f = i as f32 / 11.0;
            let at = wrist.lerp(elbow, f * 0.25);
            feather(at, 22.0 - f * 78.0, 0.52 - f * 0.13, 0.11, 0.03 + f * 0.0015);
        }
        // secondaries: along the forearm, hanging down and out
        for i in 0..12 {
            let f = i as f32 / 11.0;
            let at = wrist.lerp(elbow, 0.2 + f * 0.8);
            feather(at, -62.0 - f * 18.0, 0.37 - f * 0.03, 0.12, 0.022 + f * 0.0015);
        }
        // tertials: by the body
        for i in 0..6 {
            let f = i as f32 / 5.0;
            let at = elbow.lerp(root, f * 0.85);
            feather(at, -84.0 - f * 10.0, 0.3 - f * 0.07, 0.11, 0.016 + f * 0.0015);
        }
        // coverts: two rows of short feathers over the roots (the wing's arm reads as a soft, full edge)
        for row in 0..3 {
            let n = 14;
            for i in 0..n {
                let f = i as f32 / (n - 1) as f32;
                let along = if f < 0.5 { root.lerp(elbow, f * 2.0) } else { elbow.lerp(wrist, (f - 0.5) * 2.0) };
                let down = Vec3::new(0.0, -0.035 * row as f32, 0.0);
                feather(along + down, -70.0 + f * 40.0, 0.17 - row as f32 * 0.04, 0.09, 0.008 - row as f32 * 0.003);
            }
        }
        parts.push((flat(&tris, j), Some(mat)));
    }
    add_skinned(file, "Wings", parts, joints);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extras_save_and_load() {
        let e = Extras { ears: true, tail: true, wings: true, hair2: Some([0.9, 0.9, 0.95]), stripes: true, fishnets: true, horns: true, feathers: Some([0.1, 0.1, 0.12]) };
        let back = Extras::from_spec(&e.to_spec());
        assert_eq!(back.to_spec(), e.to_spec());
        assert!(back.ears && back.tail && back.wings && back.stripes && back.fishnets);
        assert!(back.feathers.is_some());
        assert_eq!(Extras::from_spec(""), Extras::default());
    }
}
