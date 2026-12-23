//! Models from files: glTF 2.0 (.gltf and .glb, what Blender, Tripo3D and most tools export), read into
//! meshes, materials, textures, the node tree and lights, ready for hearth-game to put into a world. FBX and OBJ
//! come in the same way through ufbx ([`fbx`]).
//!
//! glTF is Y-up and Hearth is Z-up: [`ModelFile::UP_FIX`] turns one into the other (hearth-game does this).

pub mod dna;
pub mod fbx;
pub mod lod;
pub mod vrm_write;

use std::path::Path;

use glam::{Quat, Vec3};
use hearth_render::{MeshData, Vertex};

#[derive(Clone, Debug, Default)]
pub struct Image {
    /// RGBA, 8 bits a channel, sRGB colour.
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug)]
pub struct MaterialAsset {
    pub name: String,
    /// Linear colour and alpha.
    pub color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub emissive: [f32; 3],
    /// An index into `images`.
    pub texture: Option<usize>,
    pub normal_map: Option<usize>,
    /// Green: how rough; blue: how metal.
    pub metal_rough_map: Option<usize>,
    pub emissive_map: Option<usize>,
    /// The occlusion picture is the rough-and-metal one (its red: glTF's packed occlusion-rough-metal).
    pub occlusion_in_red: bool,
    /// Cut out where the colour's alpha is under this (glTF's mask mode; 0: off).
    pub alpha_cutoff: f32,
    /// Both sides drawn.
    pub double_sided: bool,
    /// Anime (toon) shading, from a VRM model's MToon material (VRoid Studio and other VRM makers).
    pub toon: Option<ToonAsset>,
}

/// A VRM model's anime material (MToon): the colour its shadow side is painted, and whether it gets an outline.
#[derive(Clone, Debug, PartialEq)]
pub struct ToonAsset {
    /// The shadow side's colour (linear), times the colour picture.
    pub shade: [f32; 3],
    /// Drawn with ink outlines (MToon's outline width above zero).
    pub outline: bool,
    /// Not lit at all (eye highlights, some face parts): shown as painted.
    pub unlit: bool,
}

impl Default for MaterialAsset {
    fn default() -> MaterialAsset {
        MaterialAsset { name: String::new(), color: [0.8, 0.8, 0.8, 1.0], metallic: 0.0, roughness: 0.5, emissive: [0.0; 3], texture: None, normal_map: None, metal_rough_map: None, emissive_map: None, occlusion_in_red: false, alpha_cutoff: 0.0, double_sided: false, toon: None }
    }
}

/// A mesh: one or more parts, each with its own material.
#[derive(Clone, Debug, Default)]
pub struct MeshAsset {
    pub name: String,
    pub parts: Vec<(MeshData, Option<usize>)>,
    /// Each part's face shapes (glTF morph targets, VRM's blend shapes): how far each vertex moves for each shape
    /// at full strength. Empty when the part has none.
    pub morphs: Vec<Vec<MorphTarget>>,
}

/// One face shape (a smile, a blink): each vertex's move and its normal's change at full strength.
#[derive(Clone, Debug, Default)]
pub struct MorphTarget {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
}

/// A chain of swinging bones (a VRM spring: a lock of hair, a skirt panel, a sleeve): each joint swings toward the
/// next, pulled back to its rest pose by `stiffness`, down by gravity, slowed by drag, kept out of the colliders.
#[derive(Clone, Debug, Default)]
pub struct SpringChain {
    pub joints: Vec<SpringJoint>,
    /// Indices into `ModelFile::spring_colliders`.
    pub colliders: Vec<usize>,
}

#[derive(Clone, Copy, Debug)]
pub struct SpringJoint {
    pub node: usize,
    /// How big the swinging tip is, for colliding (metres).
    pub hit_radius: f32,
    pub stiffness: f32,
    pub gravity_power: f32,
    pub gravity_dir: Vec3,
    /// 0 swings freely, 1 stops at once.
    pub drag: f32,
}

/// A ball or capsule on a bone that swinging bones can't pass into (the head, the chest, the legs).
#[derive(Clone, Copy, Debug)]
pub struct SpringCollider {
    pub node: usize,
    pub offset: Vec3,
    pub radius: f32,
    /// A capsule's other end (in the bone's space); none: a ball.
    pub tail: Option<Vec3>,
}

/// A bone steered by another (VRM 1.0's node constraints: VRoid's sleeves and twist bones follow the arm this way).
#[derive(Clone, Copy, Debug)]
pub struct NodeConstraint {
    pub node: usize,
    pub source: usize,
    pub kind: ConstraintKind,
    pub weight: f32,
}

#[derive(Clone, Copy, Debug)]
pub enum ConstraintKind {
    /// Points this axis (in its own space) at the source.
    Aim(Vec3),
    /// Copies the source's twist round this axis.
    Roll(Vec3),
    /// Copies the source's whole turn.
    Rotation,
}

/// A named expression (VRM's "happy", "blink", "aa"...): face shapes to mix in, as (mesh, shape, strength 0..1).
#[derive(Clone, Debug, Default)]
pub struct Expression {
    pub name: String,
    pub binds: Vec<(usize, usize, f32)>,
}

impl MeshAsset {
    /// A part's vertices with its face shapes mixed in (`weights`: shape index and strength 0..1).
    pub fn shaped(&self, part: usize, weights: &[(usize, f32)]) -> Vec<Vertex> {
        let Some((data, _)) = self.parts.get(part) else { return Vec::new() };
        let mut out = data.vertices.clone();
        let Some(shapes) = self.morphs.get(part) else { return out };
        for &(k, w) in weights {
            let Some(t) = shapes.get(k) else { continue };
            if w == 0.0 {
                continue;
            }
            for (v, d) in out.iter_mut().zip(&t.positions) {
                for a in 0..3 {
                    v.pos[a] += d[a] * w;
                }
            }
            for (v, d) in out.iter_mut().zip(&t.normals) {
                for a in 0..3 {
                    v.normal[a] += d[a] * w;
                }
            }
        }
        if shapes.iter().any(|t| !t.normals.is_empty()) {
            for v in &mut out {
                let n = Vec3::from(v.normal).normalize_or(Vec3::Z);
                v.normal = n.into();
            }
        }
        out
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LightAsset {
    Sun { color: [f32; 3], intensity: f32 },
    /// `cone`: a spot's inner and outer angles (degrees from the middle).
    Lamp { color: [f32; 3], intensity: f32, range: f32, cone: Option<[f32; 2]> },
}

/// The most bones that can move one mesh (each point says which by one byte).
const BONES: usize = 256;

/// For each mesh that names a bone past the 256th: the bones its points really use. A character's body, face and hair
/// share one long list (an outfit with a tail and ears went past 256, and its whole body was gone), but each uses only
/// some of it. If one uses more even so, those that move it most.
fn short_bone_lists(doc: &gltf::Document, buffers: &[gltf::buffer::Data]) -> std::collections::BTreeMap<usize, Vec<u16>> {
    let mut out = std::collections::BTreeMap::new();
    for mesh in doc.meshes() {
        let mut pull: std::collections::BTreeMap<u16, f32> = Default::default();
        let mut past = false;
        for prim in mesh.primitives() {
            let reader = prim.reader(|b| buffers.get(b.index()).map(|d| &d.0[..]));
            if let (Some(j), Some(w)) = (reader.read_joints(0), reader.read_weights(0)) {
                for (j, w) in j.into_u16().zip(w.into_f32()) {
                    past |= j.iter().any(|b| *b as usize >= BONES);
                    for (b, w) in j.into_iter().zip(w).filter(|(_, w)| *w > 0.0) {
                        *pull.entry(b).or_default() += w;
                    }
                }
            }
        }
        if past {
            let mut most: Vec<(u16, f32)> = pull.into_iter().collect();
            most.sort_by(|a, b| b.1.total_cmp(&a.1));
            let mut list: Vec<u16> = most.into_iter().take(BONES).map(|x| x.0).collect();
            list.sort_unstable();
            out.insert(mesh.index(), list);
        }
    }
    out
}

/// A skeleton: which nodes are its bones, and each bone's inverse bind matrix (from the bone to the mesh at rest).
#[derive(Clone, Debug, Default)]
pub struct SkinAsset {
    pub joints: Vec<usize>,
    pub inverse_bind: Vec<glam::Mat4>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Property {
    Translation,
    Rotation,
    Scale,
}

/// One node's part of a clip: keys over time.
#[derive(Clone, Debug)]
pub struct Channel {
    pub node: usize,
    pub property: Property,
    /// Seconds.
    pub times: Vec<f32>,
    /// xyz (and w for turns, as a quaternion).
    pub values: Vec<[f32; 4]>,
    /// Jumps from key to key instead of blending.
    pub step: bool,
}

/// An animation clip (walk, run, attack...).
#[derive(Clone, Debug, Default)]
pub struct AnimationAsset {
    pub name: String,
    /// Seconds.
    pub length: f32,
    pub channels: Vec<Channel>,
}

impl AnimationAsset {
    /// Where the channel is at `time` (blended between keys).
    pub fn sample(c: &Channel, time: f32) -> [f32; 4] {
        let n = c.times.len().min(c.values.len());
        if n == 0 {
            return [0.0, 0.0, 0.0, 1.0];
        }
        if n == 1 || time <= c.times[0] {
            return c.values[0];
        }
        if time >= c.times[n - 1] {
            return c.values[n - 1];
        }
        let k = c.times[..n].partition_point(|&t| t <= time).max(1) - 1;
        let (t0, t1) = (c.times[k], c.times[k + 1]);
        let f = if c.step || t1 <= t0 { 0.0 } else { (time - t0) / (t1 - t0) };
        let (a, b) = (c.values[k], c.values[k + 1]);
        if c.property == Property::Rotation {
            let q = glam::Quat::from_array(a).slerp(glam::Quat::from_array(b), f);
            return q.to_array();
        }
        [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f, a[2] + (b[2] - a[2]) * f, 1.0]
    }
}

#[derive(Clone, Debug)]
pub struct NodeAsset {
    pub name: String,
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
    pub mesh: Option<usize>,
    /// The skeleton its mesh bends with.
    pub skin: Option<usize>,
    pub light: Option<LightAsset>,
    pub children: Vec<usize>,
}

#[derive(Clone, Debug, Default)]
pub struct ModelFile {
    pub meshes: Vec<MeshAsset>,
    pub materials: Vec<MaterialAsset>,
    pub images: Vec<Image>,
    pub nodes: Vec<NodeAsset>,
    pub skins: Vec<SkinAsset>,
    pub animations: Vec<AnimationAsset>,
    /// The nodes at the top of the scene.
    pub roots: Vec<usize>,
    /// Named expressions (from a VRM: happy, angry, sad, surprised, blink, the mouth's aa/ih/ou/ee/oh...).
    pub expressions: Vec<Expression>,
    /// Swinging hair and cloth (VRM 1.0's spring bones), and what they collide with.
    pub springs: Vec<SpringChain>,
    /// Which node is which body part (VRM's humanoid bones: "hips", "spine", "leftUpperArm", ...).
    pub humanoid: Vec<(String, usize)>,
    /// Bones steered by others (VRM node constraints).
    pub constraints: Vec<NodeConstraint>,
    pub spring_colliders: Vec<SpringCollider>,
    /// What was skipped or fixed while reading (lines and points, missing normals...).
    pub notes: Vec<String>,
}

/// For each mesh part a face shape moves: (mesh, part, [(shape, strength)]).
pub type ExpressionWeights = Vec<(usize, usize, Vec<(usize, f32)>)>;

impl ModelFile {
    /// The face shapes to mix into each mesh part for these expressions at these strengths (0..1): (mesh, part,
    /// [(shape, strength)]) for every part that changes.
    pub fn expression_weights(&self, wanted: &[(&str, f32)]) -> ExpressionWeights {
        let mut by_mesh: std::collections::BTreeMap<usize, Vec<(usize, f32)>> = Default::default();
        for &(name, strength) in wanted {
            let Some(e) = self.expressions.iter().find(|e| e.name.eq_ignore_ascii_case(name)) else { continue };
            for &(mesh, shape, w) in &e.binds {
                by_mesh.entry(mesh).or_default().push((shape, w * strength));
            }
        }
        let mut out = Vec::new();
        for (mesh, weights) in by_mesh {
            let Some(m) = self.meshes.get(mesh) else { continue };
            for part in 0..m.parts.len() {
                if m.morphs.get(part).is_some_and(|s| !s.is_empty()) {
                    out.push((mesh, part, weights.clone()));
                }
            }
        }
        out
    }

    /// Turns glTF's Y-up into Hearth's Z-up (a model's front, glTF's +Z, faces Hearth's -Y: toward an unturned camera).
    pub const UP_FIX: Quat = Quat::from_xyzw(std::f32::consts::FRAC_1_SQRT_2, 0.0, 0.0, std::f32::consts::FRAC_1_SQRT_2);

    pub fn triangles(&self) -> usize {
        self.meshes.iter().flat_map(|m| &m.parts).map(|(d, _)| d.indices.len() / 3).sum()
    }
}

/// Reads a .gltf (with its files next to it) or a .glb.
pub fn load(path: &Path) -> Result<ModelFile, String> {
    // on disk, or in one of the game's .pak files (hearth-vfs: copied out with the files beside it, once)
    let real = hearth_vfs::local(path, None).map_err(|e| format!("can't read the model {}: {e}", path.display()))?;
    let path = real.as_path();
    // FBX and OBJ through ufbx (fbx.rs); glTF and GLB below.
    if path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("fbx") || e.eq_ignore_ascii_case("obj")) {
        return fbx::load(path).map_err(|e| format!("can't read the model {}: {e}", path.display()));
    }
    let bytes = std::fs::read(path).map_err(|e| format!("can't read the model {}: {e}", path.display()))?;
    let base = path.parent().unwrap_or(Path::new("."));
    import(&bytes, Some(base)).map_err(|e| format!("can't read the model {}: {e}", path.display()))
}

/// Reads a .glb, or a .gltf whose files are all inside it.
pub fn from_bytes(bytes: &[u8]) -> Result<ModelFile, String> {
    import(bytes, None).map_err(|e| format!("can't read the model: {e}"))
}

fn import(bytes: &[u8], base: Option<&Path>) -> Result<ModelFile, gltf::Error> {
    let gltf::Gltf { document, blob } = gltf::Gltf::from_slice(bytes)?;
    let buffers = gltf::import_buffers(&document, base, blob)?;
    let mut notes = Vec::new();
    let mut images = Vec::new();
    for (i, img) in document.images().enumerate() {
        // Pictures inside the file always load; pictures in other files only when we know the folder.
        let outside = matches!(img.source(), gltf::image::Source::Uri { uri, .. } if !uri.starts_with("data:"));
        if outside && base.is_none() {
            notes.push(format!("image {i} is in another file, which wasn't given; it's left blank"));
            images.push(None);
            continue;
        }
        match gltf::image::Data::from_source(img.source(), Some(base.unwrap_or(Path::new("."))), &buffers) {
            Ok(d) => images.push(Some(d)),
            Err(e) => {
                notes.push(format!("image {i} wouldn't load ({e}); it's left blank"));
                images.push(None);
            }
        }
    }
    let mut out = read(&document, &buffers, &images);
    notes.append(&mut out.notes);
    out.notes = notes;
    Ok(out)
}

fn to_rgba(img: &gltf::image::Data) -> Result<Image, String> {
    use gltf::image::Format as F;
    let n = (img.width * img.height) as usize;
    let p = &img.pixels;
    let bytes_per = match img.format {
        F::R8 => 1,
        F::R8G8 => 2,
        F::R8G8B8 => 3,
        F::R8G8B8A8 => 4,
        F::R16 => 2,
        F::R16G16 => 4,
        F::R16G16B16 => 6,
        F::R16G16B16A16 => 8,
        F::R32G32B32FLOAT => 12,
        F::R32G32B32A32FLOAT => 16,
    };
    if p.len() < n * bytes_per {
        return Err("an image is shorter than its size says".into());
    }
    let mut out = Vec::with_capacity(n * 4);
    for i in 0..n {
        let px = &p[i * bytes_per..(i + 1) * bytes_per];
        // 16-bit: take the high byte; float: clamp to 0..1.
        let f = |k: usize| f32::from_le_bytes([px[k * 4], px[k * 4 + 1], px[k * 4 + 2], px[k * 4 + 3]]);
        let px4: [u8; 4] = match img.format {
            F::R8 => [px[0], px[0], px[0], 255],
            F::R8G8 => [px[0], px[0], px[0], px[1]],
            F::R8G8B8 => [px[0], px[1], px[2], 255],
            F::R8G8B8A8 => [px[0], px[1], px[2], px[3]],
            F::R16 => [px[1], px[1], px[1], 255],
            F::R16G16 => [px[1], px[1], px[1], px[3]],
            F::R16G16B16 => [px[1], px[3], px[5], 255],
            F::R16G16B16A16 => [px[1], px[3], px[5], px[7]],
            F::R32G32B32FLOAT => [f(0), f(1), f(2), 1.0].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8),
            F::R32G32B32A32FLOAT => [f(0), f(1), f(2), f(3)].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8),
        };
        out.extend_from_slice(&px4);
    }
    Ok(Image { rgba: out, width: img.width, height: img.height })
}

/// Normals from the triangles (smooth where they share corners), for models that came without them.
fn make_normals(vertices: &mut [Vertex], indices: &[u32]) {
    let mut sum = vec![Vec3::ZERO; vertices.len()];
    for &[a, b, c] in indices.as_chunks::<3>().0 {
        let (pa, pb, pc) = (Vec3::from(vertices[a as usize].pos), Vec3::from(vertices[b as usize].pos), Vec3::from(vertices[c as usize].pos));
        let n = (pb - pa).cross(pc - pa);
        for i in [a, b, c] {
            sum[i as usize] += n;
        }
    }
    for (v, n) in vertices.iter_mut().zip(sum) {
        v.normal = n.normalize_or(Vec3::Z).to_array();
    }
}

/// A material's anime settings: VRM 1.0's MToon extension on the material, or VRM 0.x's list.
fn toon_of(m: &gltf::Material, vrm0: &[gltf::json::Value]) -> Option<ToonAsset> {
    let num = |v: Option<&gltf::json::Value>| v.and_then(|x| x.as_f64()).map(|x| x as f32);
    let rgb = |v: Option<&gltf::json::Value>| -> Option<[f32; 3]> {
        let a = v?.as_array()?;
        Some([a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32, a.get(2)?.as_f64()? as f32])
    };
    if let Some(e) = m.extension_value("VRMC_materials_mtoon") {
        let shade = rgb(e.get("shadeColorFactor")).unwrap_or([1.0; 3]);
        let width = num(e.get("outlineWidthFactor")).unwrap_or(0.0);
        let mode = e.get("outlineWidthMode").and_then(|v| v.as_str()).unwrap_or("none");
        return Some(ToonAsset { shade, outline: width > 0.0 && mode != "none", unlit: false });
    }
    let p = m.index().and_then(|i| vrm0.get(i))?;
    let shader = p.get("shader").and_then(|v| v.as_str()).unwrap_or("");
    if shader == "VRM/MToon" {
        let vec = p.get("vectorProperties");
        let shade = rgb(vec.and_then(|v| v.get("_ShadeColor"))).unwrap_or([1.0; 3]);
        let width = num(p.get("floatProperties").and_then(|f| f.get("_OutlineWidth"))).unwrap_or(0.0);
        let mode = num(p.get("floatProperties").and_then(|f| f.get("_OutlineWidthMode"))).unwrap_or(0.0);
        return Some(ToonAsset { shade, outline: width > 0.0 && mode > 0.5, unlit: false });
    }
    if shader.starts_with("VRM/Unlit") || m.unlit() {
        return Some(ToonAsset { shade: [1.0; 3], outline: false, unlit: true });
    }
    None
}

/// A VRM's expressions: VRM 1.0's (VRMC_vrm: preset and custom, face shapes by node) or VRM 0.x's (blend shape
/// groups, by mesh, strengths out of 100).
fn expressions_of(doc: &gltf::Document) -> Vec<Expression> {
    let mut out = Vec::new();
    let Some(ext) = doc.as_json().extensions.as_ref().map(|e| &e.others) else { return out };
    let mesh_of_node: Vec<Option<usize>> = doc.nodes().map(|n| n.mesh().map(|m| m.index())).collect();
    if let Some(exprs) = ext.get("VRMC_vrm").and_then(|v| v.get("expressions")) {
        for group in ["preset", "custom"] {
            let Some(map) = exprs.get(group).and_then(|v| v.as_object()) else { continue };
            for (name, e) in map {
                let mut binds = Vec::new();
                for b in e.get("morphTargetBinds").and_then(|v| v.as_array()).into_iter().flatten() {
                    let node = b.get("node").and_then(|v| v.as_u64()).map(|v| v as usize);
                    let index = b.get("index").and_then(|v| v.as_u64()).map(|v| v as usize);
                    let weight = b.get("weight").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
                    if let (Some(Some(mesh)), Some(index)) = (node.and_then(|n| mesh_of_node.get(n).copied()), index) {
                        binds.push((mesh, index, weight));
                    }
                }
                out.push(Expression { name: name.clone(), binds });
            }
        }
    } else if let Some(groups) = ext.get("VRM").and_then(|v| v.get("blendShapeMaster")).and_then(|v| v.get("blendShapeGroups")).and_then(|v| v.as_array()) {
        for g in groups {
            let preset = g.get("presetName").and_then(|v| v.as_str()).unwrap_or("");
            let name = if preset.is_empty() || preset == "unknown" { g.get("name").and_then(|v| v.as_str()).unwrap_or("") } else { preset };
            // VRM 0.x's preset names: a, i, u, e, o for the mouth and joy/sorrow/fun for the moods
            let name = match name {
                "a" => "aa",
                "i" => "ih",
                "u" => "ou",
                "e" => "ee",
                "o" => "oh",
                "joy" => "happy",
                "sorrow" => "sad",
                "fun" => "relaxed",
                "blink_l" => "blinkLeft",
                "blink_r" => "blinkRight",
                n => n,
            };
            let binds = g
                .get("binds")
                .and_then(|v| v.as_array())
                .into_iter()
                .flatten()
                .filter_map(|b| Some((b.get("mesh")?.as_u64()? as usize, b.get("index")?.as_u64()? as usize, b.get("weight").and_then(|v| v.as_f64()).unwrap_or(100.0) as f32 / 100.0)))
                .collect();
            out.push(Expression { name: name.to_string(), binds });
        }
    }
    out
}

/// VRM 1.0's spring bones (VRMC_springBone): chains and colliders, collider groups flattened into each chain.
fn springs_of(doc: &gltf::Document) -> (Vec<SpringChain>, Vec<SpringCollider>) {
    let (mut chains, mut colliders) = (Vec::new(), Vec::new());
    let Some(sb) = doc.as_json().extensions.as_ref().and_then(|e| e.others.get("VRMC_springBone")) else { return springs_of_vrm0(doc) };
    let v3 = |v: Option<&gltf::json::Value>, d: Vec3| -> Vec3 {
        v.and_then(|a| a.as_array()).and_then(|a| Some(Vec3::new(a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32, a.get(2)?.as_f64()? as f32))).unwrap_or(d)
    };
    let num = |v: Option<&gltf::json::Value>, d: f32| v.and_then(|x| x.as_f64()).map(|x| x as f32).unwrap_or(d);
    for c in sb.get("colliders").and_then(|v| v.as_array()).into_iter().flatten() {
        let node = c.get("node").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
        let shape = c.get("shape");
        if let Some(b) = shape.and_then(|s| s.get("sphere")) {
            colliders.push(SpringCollider { node, offset: v3(b.get("offset"), Vec3::ZERO), radius: num(b.get("radius"), 0.0), tail: None });
        } else if let Some(b) = shape.and_then(|s| s.get("capsule")) {
            colliders.push(SpringCollider { node, offset: v3(b.get("offset"), Vec3::ZERO), radius: num(b.get("radius"), 0.0), tail: Some(v3(b.get("tail"), Vec3::ZERO)) });
        }
    }
    let groups: Vec<Vec<usize>> = sb
        .get("colliderGroups")
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
        .map(|g| g.get("colliders").and_then(|v| v.as_array()).into_iter().flatten().filter_map(|i| i.as_u64().map(|i| i as usize)).collect())
        .collect();
    for s in sb.get("springs").and_then(|v| v.as_array()).into_iter().flatten() {
        let joints = s
            .get("joints")
            .and_then(|v| v.as_array())
            .into_iter()
            .flatten()
            .filter_map(|j| {
                Some(SpringJoint {
                    node: j.get("node")?.as_u64()? as usize,
                    hit_radius: num(j.get("hitRadius"), 0.0),
                    stiffness: num(j.get("stiffness"), 1.0),
                    gravity_power: num(j.get("gravityPower"), 0.0),
                    gravity_dir: v3(j.get("gravityDir"), Vec3::NEG_Y),
                    drag: num(j.get("dragForce"), 0.5),
                })
            })
            .collect();
        let colliders = s.get("colliderGroups").and_then(|v| v.as_array()).into_iter().flatten().filter_map(|g| groups.get(g.as_u64()? as usize)).flatten().copied().collect();
        chains.push(SpringChain { joints, colliders });
    }
    (chains, colliders)
}

/// VRM 0.x's swing (secondaryAnimation): groups of root bones whose whole branches swing with one setting, and
/// collider groups of spheres on a node. Its numbers are Unity's (left-handed), so z turns around.
fn springs_of_vrm0(doc: &gltf::Document) -> (Vec<SpringChain>, Vec<SpringCollider>) {
    let (mut chains, mut colliders) = (Vec::new(), Vec::new());
    let Some(sa) = doc.as_json().extensions.as_ref().and_then(|e| e.others.get("VRM")).and_then(|v| v.get("secondaryAnimation")) else { return (chains, colliders) };
    let num = |v: Option<&gltf::json::Value>, d: f32| v.and_then(|x| x.as_f64()).map(|x| x as f32).unwrap_or(d);
    let v3 = |v: Option<&gltf::json::Value>, d: Vec3| -> Vec3 {
        match v {
            Some(o) => Vec3::new(num(o.get("x"), d.x), num(o.get("y"), d.y), -num(o.get("z"), -d.z)),
            None => d,
        }
    };
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for g in sa.get("colliderGroups").and_then(|v| v.as_array()).into_iter().flatten() {
        let node = g.get("node").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
        let mut ids = Vec::new();
        for c in g.get("colliders").and_then(|v| v.as_array()).into_iter().flatten() {
            ids.push(colliders.len());
            colliders.push(SpringCollider { node, offset: v3(c.get("offset"), Vec3::ZERO), radius: num(c.get("radius"), 0.0), tail: None });
        }
        groups.push(ids);
    }
    let children: Vec<Vec<usize>> = doc.nodes().map(|n| n.children().map(|c| c.index()).collect()).collect();
    for g in sa.get("boneGroups").and_then(|v| v.as_array()).into_iter().flatten() {
        let joint = |node: usize| SpringJoint {
            node,
            hit_radius: num(g.get("hitRadius"), 0.02),
            stiffness: num(g.get("stiffiness").or_else(|| g.get("stiffness")), 1.0),
            gravity_power: num(g.get("gravityPower"), 0.0),
            gravity_dir: v3(g.get("gravityDir"), Vec3::NEG_Y),
            drag: num(g.get("dragForce"), 0.4),
        };
        let hits: Vec<usize> = g.get("colliderGroups").and_then(|v| v.as_array()).into_iter().flatten().filter_map(|i| groups.get(i.as_u64()? as usize)).flatten().copied().collect();
        // each root's branches: one chain down the first child, a new chain at every other child
        let mut starts: Vec<usize> = g.get("bones").and_then(|v| v.as_array()).into_iter().flatten().filter_map(|b| b.as_u64().map(|b| b as usize)).filter(|&b| b < children.len()).collect();
        while let Some(start) = starts.pop() {
            let mut joints = vec![joint(start)];
            let mut at = start;
            while let Some(&first) = children[at].first() {
                starts.extend(children[at].iter().skip(1).copied());
                joints.push(joint(first));
                at = first;
            }
            if joints.len() > 1 {
                chains.push(SpringChain { joints, colliders: hits.clone() });
            }
        }
    }
    (chains, colliders)
}

/// A VRM's humanoid bones: VRM 1.0's map ("hips": {"node": 3}) or VRM 0.x's list ({"bone": "hips", "node": 3}).
fn humanoid_of(doc: &gltf::Document) -> Vec<(String, usize)> {
    let Some(ext) = doc.as_json().extensions.as_ref().map(|e| &e.others) else { return Vec::new() };
    if let Some(map) = ext.get("VRMC_vrm").and_then(|v| v.get("humanoid")).and_then(|v| v.get("humanBones")).and_then(|v| v.as_object()) {
        return map.iter().filter_map(|(k, v)| Some((k.clone(), v.get("node")?.as_u64()? as usize))).collect();
    }
    if let Some(list) = ext.get("VRM").and_then(|v| v.get("humanoid")).and_then(|v| v.get("humanBones")).and_then(|v| v.as_array()) {
        return list.iter().filter_map(|b| Some((b.get("bone")?.as_str()?.to_string(), b.get("node")?.as_u64()? as usize))).collect();
    }
    Vec::new()
}

/// VRM 1.0's node constraints (VRMC_node_constraint on each node).
fn constraints_of(doc: &gltf::Document) -> Vec<NodeConstraint> {
    let mut out = Vec::new();
    let axis = |a: &str| match a {
        "PositiveX" | "X" => Vec3::X,
        "NegativeX" => Vec3::NEG_X,
        "PositiveY" | "Y" => Vec3::Y,
        "NegativeY" => Vec3::NEG_Y,
        "PositiveZ" | "Z" => Vec3::Z,
        "NegativeZ" => Vec3::NEG_Z,
        _ => Vec3::X,
    };
    for (i, n) in doc.as_json().nodes.iter().enumerate() {
        let Some(c) = n.extensions.as_ref().and_then(|e| e.others.get("VRMC_node_constraint")).and_then(|v| v.get("constraint")) else { continue };
        let pick = |k: &str| c.get(k);
        let (kind, v) = if let Some(v) = pick("aim") {
            (ConstraintKind::Aim(axis(v.get("aimAxis").and_then(|a| a.as_str()).unwrap_or("PositiveX"))), v)
        } else if let Some(v) = pick("roll") {
            (ConstraintKind::Roll(axis(v.get("rollAxis").and_then(|a| a.as_str()).unwrap_or("X"))), v)
        } else if let Some(v) = pick("rotation") {
            (ConstraintKind::Rotation, v)
        } else {
            continue;
        };
        let Some(source) = v.get("source").and_then(|s| s.as_u64()) else { continue };
        let weight = v.get("weight").and_then(|w| w.as_f64()).unwrap_or(1.0) as f32;
        out.push(NodeConstraint { node: i, source: source as usize, kind, weight });
    }
    out
}

fn read(doc: &gltf::Document, buffers: &[gltf::buffer::Data], images: &[Option<gltf::image::Data>]) -> ModelFile {
    let mut out = ModelFile::default();
    for (i, img) in images.iter().enumerate() {
        let Some(img) = img else {
            out.images.push(Image { rgba: vec![255; 4], width: 1, height: 1 });
            continue;
        };
        match to_rgba(img) {
            Ok(m) => out.images.push(m),
            Err(e) => {
                out.notes.push(format!("image {i}: {e}; it's left blank"));
                out.images.push(Image { rgba: vec![255; 4], width: 1, height: 1 });
            }
        }
    }
    // VRM 0.x keeps its anime materials in one list at the top of the file, by material index.
    let vrm0: Vec<gltf::json::Value> = doc
        .as_json()
        .extensions
        .as_ref()
        .and_then(|e| e.others.get("VRM"))
        .and_then(|v| v.get("materialProperties"))
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    for m in doc.materials() {
        let pbr = m.pbr_metallic_roughness();
        let toon = toon_of(&m, &vrm0);
        out.materials.push(MaterialAsset {
            name: m.name().unwrap_or("").to_string(),
            color: pbr.base_color_factor(),
            metallic: pbr.metallic_factor(),
            roughness: pbr.roughness_factor(),
            emissive: m.emissive_factor(),
            texture: pbr.base_color_texture().map(|t| t.texture().source().index()).filter(|&i| i < out.images.len()),
            normal_map: m.normal_texture().map(|t| t.texture().source().index()).filter(|&i| i < out.images.len()),
            metal_rough_map: pbr.metallic_roughness_texture().map(|t| t.texture().source().index()).filter(|&i| i < out.images.len()),
            emissive_map: m.emissive_texture().map(|t| t.texture().source().index()).filter(|&i| i < out.images.len()),
            occlusion_in_red: m.occlusion_texture().map(|t| t.texture().source().index()).is_some_and(|o| Some(o) == pbr.metallic_roughness_texture().map(|t| t.texture().source().index())),
            alpha_cutoff: match m.alpha_mode() {
                gltf::material::AlphaMode::Mask => m.alpha_cutoff().unwrap_or(0.5).max(0.01),
                // see-through parts (VRoid's eyelashes, hair tips, eye highlights): cut out at half
                gltf::material::AlphaMode::Blend if toon.is_some() => 0.5,
                _ => 0.0,
            },
            double_sided: m.double_sided(),
            toon,
        });
    }
    let short = short_bone_lists(doc, buffers);
    for mesh in doc.meshes() {
        let name = mesh.name().unwrap_or("").to_string();
        let mut asset = MeshAsset { name: name.clone(), parts: Vec::new(), morphs: Vec::new() };
        for (k, prim) in mesh.primitives().enumerate() {
            if prim.mode() != gltf::mesh::Mode::Triangles {
                out.notes.push(format!("mesh \"{name}\" part {k}: only triangles are drawn ({:?} skipped)", prim.mode()));
                continue;
            }
            let reader = prim.reader(|b| buffers.get(b.index()).map(|d| &d.0[..]));
            let Some(positions) = reader.read_positions() else {
                out.notes.push(format!("mesh \"{name}\" part {k} has no positions; skipped"));
                continue;
            };
            let mut vertices: Vec<Vertex> = positions.map(|p| Vertex { pos: p, normal: [0.0, 0.0, 1.0], uv: [0.0, 0.0] }).collect();
            let has_normals = match reader.read_normals() {
                Some(ns) => {
                    for (v, n) in vertices.iter_mut().zip(ns) {
                        v.normal = n;
                    }
                    true
                }
                None => false,
            };
            if let Some(uvs) = reader.read_tex_coords(0) {
                for (v, uv) in vertices.iter_mut().zip(uvs.into_f32()) {
                    v.uv = uv;
                }
            }
            let indices: Vec<u32> = match reader.read_indices() {
                Some(i) => i.into_u32().collect(),
                None => (0..vertices.len() as u32).collect(),
            };
            let count = vertices.len() as u32;
            if indices.len() < 3 || indices.iter().any(|&i| i >= count) {
                out.notes.push(format!("mesh \"{name}\" part {k} has broken triangles; skipped"));
                continue;
            }
            let indices: Vec<u32> = indices[..indices.len() / 3 * 3].to_vec();
            let mut joints: Vec<[u8; 4]> = Vec::new();
            let mut weights: Vec<[f32; 4]> = Vec::new();
            if let (Some(j), Some(w)) = (reader.read_joints(0), reader.read_weights(0)) {
                let j: Vec<[u16; 4]> = j.into_u16().collect();
                weights = w.into_f32().collect();
                if let Some(list) = short.get(&mesh.index()) {
                    // (its own list of bones: each point's bones by their place in it, one left out weighing nothing)
                    let place: std::collections::HashMap<u16, u8> = list.iter().enumerate().map(|(n, b)| (*b, n as u8)).collect();
                    joints = j.iter().zip(&mut weights).map(|(b, w)| {
                        let at = [0, 1, 2, 3].map(|i| place.get(&b[i]).copied().unwrap_or_else(|| { w[i] = 0.0; 0 }));
                        let sum: f32 = w.iter().sum();
                        if sum > 0.0 {
                            *w = w.map(|x| x / sum);
                        } else {
                            w[0] = 1.0;
                        }
                        at
                    }).collect();
                } else {
                    joints = j.iter().map(|b| b.map(|x| x as u8)).collect();
                }
                {
                    if joints.len() != vertices.len() || weights.len() != vertices.len() {
                        joints.clear();
                        weights.clear();
                    }
                }
            }
            if !has_normals {
                make_normals(&mut vertices, &indices);
                out.notes.push(format!("mesh \"{name}\" part {k} came without normals; they were worked out"));
            }
            let shapes: Vec<MorphTarget> = reader
                .read_morph_targets()
                .map(|(p, n, _)| MorphTarget { positions: p.map(|p| p.collect()).unwrap_or_default(), normals: n.map(|n| n.collect()).unwrap_or_default() })
                .collect();
            asset.morphs.push(shapes);
            asset.parts.push((MeshData { vertices, indices, joints, weights }, prim.material().index()));
        }
        out.meshes.push(asset);
    }
    out.expressions = expressions_of(doc);
    (out.springs, out.spring_colliders) = springs_of(doc);
    out.humanoid = humanoid_of(doc);
    out.constraints = constraints_of(doc);
    for node in doc.nodes() {
        let (t, r, s) = node.transform().decomposed();
        let light = node.light().map(|l| {
            use gltf::khr_lights_punctual::Kind;
            // glTF lights are in real units (lux, candela); these are rough matches for Hearth's renderer.
            match l.kind() {
                Kind::Directional => LightAsset::Sun { color: l.color(), intensity: (l.intensity() / 300.0).clamp(0.1, 10.0) },
                Kind::Point => LightAsset::Lamp { color: l.color(), intensity: (l.intensity() / 50.0).max(0.01), range: l.range().unwrap_or(10.0), cone: None },
                Kind::Spot { inner_cone_angle, outer_cone_angle } => {
                    LightAsset::Lamp { color: l.color(), intensity: (l.intensity() / 50.0).max(0.01), range: l.range().unwrap_or(10.0), cone: Some([inner_cone_angle.to_degrees(), outer_cone_angle.to_degrees()]) }
                }
            }
        });
        out.nodes.push(NodeAsset {
            name: node.name().unwrap_or("").to_string(),
            translation: Vec3::from(t),
            rotation: Quat::from_array(r),
            scale: Vec3::from(s),
            mesh: node.mesh().map(|m| m.index()),
            skin: node.skin().map(|s| s.index()),
            light,
            children: node.children().map(|c| c.index()).collect(),
        });
    }
    for skin in doc.skins() {
        let joints: Vec<usize> = skin.joints().map(|j| j.index()).collect();
        let reader = skin.reader(|b| buffers.get(b.index()).map(|d| &d.0[..]));
        let mut inverse_bind: Vec<glam::Mat4> = reader.read_inverse_bind_matrices().map(|m| m.map(|c| glam::Mat4::from_cols_array_2d(&c)).collect()).unwrap_or_default();
        inverse_bind.resize(joints.len(), glam::Mat4::IDENTITY);
        out.skins.push(SkinAsset { joints, inverse_bind });
    }
    // meshes with a list of bones of their own: a skin of just those
    for (mesh, list) in &short {
        for n in 0..out.nodes.len() {
            if out.nodes[n].mesh != Some(*mesh) {
                continue;
            }
            let Some(whole) = out.nodes[n].skin.and_then(|s| out.skins.get(s)) else { continue };
            let pick: Vec<usize> = list.iter().map(|b| *b as usize).filter(|b| *b < whole.joints.len()).collect();
            if pick.len() == list.len() {
                let own = SkinAsset { joints: pick.iter().map(|b| whole.joints[*b]).collect(), inverse_bind: pick.iter().map(|b| whole.inverse_bind[*b]).collect() };
                out.skins.push(own);
                out.nodes[n].skin = Some(out.skins.len() - 1);
            }
        }
    }
    for (a, anim) in doc.animations().enumerate() {
        let mut clip = AnimationAsset { name: anim.name().map(str::to_string).unwrap_or_else(|| format!("Clip {a}")), ..AnimationAsset::default() };
        for ch in anim.channels() {
            use gltf::animation::util::ReadOutputs;
            let reader = ch.reader(|b| buffers.get(b.index()).map(|d| &d.0[..]));
            let Some(times) = reader.read_inputs().map(|t| t.collect::<Vec<f32>>()) else { continue };
            let (property, mut values): (Property, Vec<[f32; 4]>) = match reader.read_outputs() {
                Some(ReadOutputs::Translations(t)) => (Property::Translation, t.map(|v| [v[0], v[1], v[2], 1.0]).collect()),
                Some(ReadOutputs::Rotations(r)) => (Property::Rotation, r.into_f32().collect()),
                Some(ReadOutputs::Scales(s)) => (Property::Scale, s.map(|v| [v[0], v[1], v[2], 1.0]).collect()),
                _ => {
                    out.notes.push(format!("clip \"{}\": face shapes (morph targets) aren't animated yet", clip.name));
                    continue;
                }
            };
            let interp = ch.sampler().interpolation();
            if interp == gltf::animation::Interpolation::CubicSpline {
                // Keys come as (in, value, out): keep the values.
                values = values.chunks(3).filter_map(|c| c.get(1).copied()).collect();
            }
            clip.length = clip.length.max(times.last().copied().unwrap_or(0.0));
            clip.channels.push(Channel { node: ch.target().node().index(), property, times, values, step: interp == gltf::animation::Interpolation::Step });
        }
        out.animations.push(clip);
    }
    let scene = doc.default_scene().or_else(|| doc.scenes().next());
    out.roots = match scene {
        Some(s) => s.nodes().map(|n| n.index()).collect(),
        None => {
            // No scene: every node that isn't someone's child.
            let mut child = vec![false; out.nodes.len()];
            for n in &out.nodes {
                for &c in &n.children {
                    child[c] = true;
                }
            }
            (0..out.nodes.len()).filter(|&i| !child[i]).collect()
        }
    };
    // VRM 0.x faces the other way from VRM 1.0: turned around here, so everything after sees one standard
    if doc.as_json().extensions.as_ref().is_some_and(|e| e.others.contains_key("VRM") && !e.others.contains_key("VRMC_vrm")) {
        turn_around(&mut out);
        out.notes.push("VRM 0.x: turned around to face like VRM 1.0".into());
    }
    out
}

/// Turns a whole model half around the up axis, keeping every bone's own space consistent: each node, vertex, bind
/// matrix, key and swing setting is mirrored through the half turn (x and z change sign), so the model reads as the
/// same model, standing the other way.
fn turn_around(out: &mut ModelFile) {
    let flip = |v: [f32; 3]| [-v[0], v[1], -v[2]];
    let half = glam::Mat4::from_scale(Vec3::new(-1.0, 1.0, -1.0));
    for n in &mut out.nodes {
        n.translation = Vec3::new(-n.translation.x, n.translation.y, -n.translation.z);
        n.rotation = Quat::from_xyzw(-n.rotation.x, n.rotation.y, -n.rotation.z, n.rotation.w);
    }
    for m in &mut out.meshes {
        for (part, _) in &mut m.parts {
            for v in &mut part.vertices {
                v.pos = flip(v.pos);
                v.normal = flip(v.normal);
            }
        }
        for shapes in &mut m.morphs {
            for t in shapes {
                t.positions.iter_mut().for_each(|p| *p = flip(*p));
                t.normals.iter_mut().for_each(|p| *p = flip(*p));
            }
        }
    }
    for s in &mut out.skins {
        for ib in &mut s.inverse_bind {
            *ib = half * *ib * half;
        }
    }
    for a in &mut out.animations {
        for c in &mut a.channels {
            match c.property {
                Property::Translation | Property::Rotation => c.values.iter_mut().for_each(|v| {
                    v[0] = -v[0];
                    v[2] = -v[2];
                }),
                Property::Scale => {}
            }
        }
    }
    for c in &mut out.spring_colliders {
        c.offset = Vec3::new(-c.offset.x, c.offset.y, -c.offset.z);
        c.tail = c.tail.map(|t| Vec3::new(-t.x, t.y, -t.z));
    }
    for chain in &mut out.springs {
        for j in &mut chain.joints {
            j.gravity_dir = Vec3::new(-j.gravity_dir.x, j.gravity_dir.y, -j.gravity_dir.z);
        }
    }
}

fn b64(data: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::new();
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for k in 0..4 {
            if k <= c.len() {
                s.push(T[(n >> (18 - 6 * k) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

fn png_bytes(rgba: &[u8], w: u32, h: u32) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut e = png::Encoder::new(&mut out, w, h);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().unwrap().write_image_data(rgba).unwrap();
    }
    out
}

/// A small glTF made in code, for tests and as a stand-in: a checker-textured square (without normals) on a
/// child node, its parent moved 1 along X, and an orange lamp.
pub fn sample_gltf() -> Vec<u8> {
    let pos: [[f32; 3]; 4] = [[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]];
    let uv: [[f32; 2]; 4] = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
    let idx: [u16; 6] = [0, 1, 2, 0, 2, 3];
    let mut buf = Vec::new();
    for p in pos {
        for v in p {
            buf.extend_from_slice(&v.to_le_bytes());
        }
    }
    for t in uv {
        for v in t {
            buf.extend_from_slice(&v.to_le_bytes());
        }
    }
    for i in idx {
        buf.extend_from_slice(&i.to_le_bytes());
    }
    buf.extend_from_slice(&[0, 0]);
    let n = 8;
    let checker: Vec<u8> = (0..n * n).flat_map(|i| if ((i % n) / 2 + (i / n) / 2) % 2 == 0 { [230, 200, 60, 255] } else { [40, 60, 160, 255] }).collect();
    let png = png_bytes(&checker, n as u32, n as u32);
    format!(
        r#"{{
  "asset": {{"version": "2.0"}},
  "extensionsUsed": ["KHR_lights_punctual"],
  "extensions": {{"KHR_lights_punctual": {{"lights": [{{"type": "point", "color": [1.0, 0.5, 0.25], "intensity": 100.0, "range": 7.0}}]}}}},
  "scene": 0,
  "scenes": [{{"nodes": [0, 2]}}],
  "nodes": [
    {{"name": "Parent", "translation": [1.0, 0.0, 0.0], "children": [1]}},
    {{"name": "Sign", "translation": [0.0, 2.0, 0.0], "mesh": 0}},
    {{"name": "Lamp", "translation": [0.0, 3.0, 1.0], "extensions": {{"KHR_lights_punctual": {{"light": 0}}}}}}
  ],
  "meshes": [{{"name": "Square", "primitives": [{{"attributes": {{"POSITION": 0, "TEXCOORD_0": 1}}, "indices": 2, "material": 0}}]}}],
  "materials": [{{"name": "Painted", "pbrMetallicRoughness": {{"baseColorFactor": [1.0, 1.0, 1.0, 1.0], "metallicFactor": 0.0, "roughnessFactor": 0.7, "baseColorTexture": {{"index": 0}}}}}}],
  "textures": [{{"source": 0}}],
  "images": [{{"uri": "data:image/png;base64,{png}"}}],
  "buffers": [{{"byteLength": {len}, "uri": "data:application/octet-stream;base64,{data}"}}],
  "bufferViews": [
    {{"buffer": 0, "byteOffset": 0, "byteLength": 48}},
    {{"buffer": 0, "byteOffset": 48, "byteLength": 32}},
    {{"buffer": 0, "byteOffset": 80, "byteLength": 12}}
  ],
  "accessors": [
    {{"bufferView": 0, "componentType": 5126, "count": 4, "type": "VEC3", "min": [-1.0, -1.0, 0.0], "max": [1.0, 1.0, 0.0]}},
    {{"bufferView": 1, "componentType": 5126, "count": 4, "type": "VEC2"}},
    {{"bufferView": 2, "componentType": 5123, "count": 6, "type": "SCALAR"}}
  ]
}}"#,
        png = b64(&png),
        len = buf.len(),
        data = b64(&buf)
    )
    .into_bytes()
}


/// A small animated model made in code, for tests and as a stand-in: a two-bone leg (Hip, Knee) that bends 90
/// degrees at the knee over one second (the clip "Bend").
pub fn sample_skinned_gltf() -> Vec<u8> {
    let pos: [[f32; 3]; 6] = [[-0.2, 0.0, 0.0], [0.2, 0.0, 0.0], [-0.2, 1.0, 0.0], [0.2, 1.0, 0.0], [-0.2, 2.0, 0.0], [0.2, 2.0, 0.0]];
    let mut buf: Vec<u8> = Vec::new();
    let f = |buf: &mut Vec<u8>, v: f32| buf.extend_from_slice(&v.to_le_bytes());
    for p in pos {
        for v in p {
            f(&mut buf, v);
        }
    }
    for _ in 0..6 {
        for v in [0.0, 0.0, 1.0] {
            f(&mut buf, v);
        }
    }
    // Bones: the bottom four follow the hip, the top two the knee.
    for k in 0..6 {
        buf.extend_from_slice(&[if k >= 4 { 1 } else { 0 }, 0, 0, 0]);
    }
    for _ in 0..6 {
        for v in [1.0, 0.0, 0.0, 0.0] {
            f(&mut buf, v);
        }
    }
    for i in [0u16, 1, 3, 0, 3, 2, 2, 3, 5, 2, 5, 4] {
        buf.extend_from_slice(&i.to_le_bytes());
    }
    // Inverse bind matrices: the hip at the origin, the knee 1 up.
    for m in [glam::Mat4::IDENTITY, glam::Mat4::from_translation(glam::Vec3::new(0.0, -1.0, 0.0))] {
        for v in m.to_cols_array() {
            f(&mut buf, v);
        }
    }
    for t in [0.0, 1.0] {
        f(&mut buf, t);
    }
    let h = std::f32::consts::FRAC_1_SQRT_2;
    for q in [[0.0, 0.0, 0.0, 1.0], [0.0, 0.0, h, h]] {
        for v in q {
            f(&mut buf, v);
        }
    }
    assert_eq!(buf.len(), 456);
    format!(
        r#"{{
  "asset": {{"version": "2.0"}},
  "scene": 0,
  "scenes": [{{"nodes": [0, 1]}}],
  "nodes": [
    {{"name": "Leg", "mesh": 0, "skin": 0}},
    {{"name": "Hip", "children": [2]}},
    {{"name": "Knee", "translation": [0.0, 1.0, 0.0]}}
  ],
  "meshes": [{{"name": "Leg", "primitives": [{{"attributes": {{"POSITION": 0, "NORMAL": 1, "JOINTS_0": 2, "WEIGHTS_0": 3}}, "indices": 4}}]}}],
  "skins": [{{"joints": [1, 2], "inverseBindMatrices": 5}}],
  "animations": [{{"name": "Bend", "channels": [{{"sampler": 0, "target": {{"node": 2, "path": "rotation"}}}}], "samplers": [{{"input": 6, "output": 7, "interpolation": "LINEAR"}}]}}],
  "buffers": [{{"byteLength": 456, "uri": "data:application/octet-stream;base64,{data}"}}],
  "bufferViews": [
    {{"buffer": 0, "byteOffset": 0, "byteLength": 72}},
    {{"buffer": 0, "byteOffset": 72, "byteLength": 72}},
    {{"buffer": 0, "byteOffset": 144, "byteLength": 24}},
    {{"buffer": 0, "byteOffset": 168, "byteLength": 96}},
    {{"buffer": 0, "byteOffset": 264, "byteLength": 24}},
    {{"buffer": 0, "byteOffset": 288, "byteLength": 128}},
    {{"buffer": 0, "byteOffset": 416, "byteLength": 8}},
    {{"buffer": 0, "byteOffset": 424, "byteLength": 32}}
  ],
  "accessors": [
    {{"bufferView": 0, "componentType": 5126, "count": 6, "type": "VEC3", "min": [-0.2, 0.0, 0.0], "max": [0.2, 2.0, 0.0]}},
    {{"bufferView": 1, "componentType": 5126, "count": 6, "type": "VEC3"}},
    {{"bufferView": 2, "componentType": 5121, "count": 6, "type": "VEC4"}},
    {{"bufferView": 3, "componentType": 5126, "count": 6, "type": "VEC4"}},
    {{"bufferView": 4, "componentType": 5123, "count": 12, "type": "SCALAR"}},
    {{"bufferView": 5, "componentType": 5126, "count": 2, "type": "MAT4"}},
    {{"bufferView": 6, "componentType": 5126, "count": 2, "type": "SCALAR", "min": [0.0], "max": [1.0]}},
    {{"bufferView": 7, "componentType": 5126, "count": 2, "type": "VEC4"}}
  ]
}}"#,
        data = b64(&buf)
    )
    .into_bytes()
}
