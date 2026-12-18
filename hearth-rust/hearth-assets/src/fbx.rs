//! FBX (and OBJ) models, through ufbx (MIT): Autodesk's format that Maya, 3ds Max, Mixamo and most stores export.
//! Read into the same [`ModelFile`] as glTF: converted on load to glTF's right-handed Y-up in metres, so hearth-game
//! puts it in a world the same way (its [`ModelFile::UP_FIX`]). Meshes are split by material, faces triangulated,
//! textures read from inside the file or from beside it, skeletons (up to four bones a corner, the strongest kept)
//! and every animation in the file, baked into keys on the bones.

use std::collections::HashMap;
use std::path::Path;

use glam::{Quat, Vec3};
use hearth_render::{MeshData, Vertex};

use crate::{AnimationAsset, Channel, Image, MaterialAsset, MeshAsset, ModelFile, NodeAsset, Property, SkinAsset};

/// The options every FBX and OBJ is read with: glTF's axes and metres, geometry transforms folded into the mesh,
/// normals made where the file has none.
fn options<'a>(format: ufbx::FileFormat) -> ufbx::LoadOpts<'a> {
    ufbx::LoadOpts {
        target_axes: ufbx::CoordinateAxes::right_handed_y_up(),
        target_unit_meters: 1.0,
        space_conversion: ufbx::SpaceConversion::ModifyGeometry,
        geometry_transform_handling: ufbx::GeometryTransformHandling::ModifyGeometry,
        generate_missing_normals: true,
        file_format: format,
        ..Default::default()
    }
}

fn format_of(ext: &str) -> ufbx::FileFormat {
    if ext.eq_ignore_ascii_case("obj") { ufbx::FileFormat::Obj } else { ufbx::FileFormat::Fbx }
}

/// Reads an .fbx or .obj file (its textures from inside it, or from its folder).
pub fn load(path: &Path) -> Result<ModelFile, String> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("fbx");
    let name = path.to_str().ok_or_else(|| format!("the path {} isn't readable text", path.display()))?;
    let scene = ufbx::load_file(name, options(format_of(ext))).map_err(|e| format!("{} ({})", e.description, e.info()))?;
    Ok(convert(&scene, path.parent()))
}

/// Reads an FBX or OBJ held in memory (`ext`: "fbx" or "obj"); textures only from inside it.
pub fn from_bytes(bytes: &[u8], ext: &str) -> Result<ModelFile, String> {
    let scene = ufbx::load_memory(bytes, options(format_of(ext))).map_err(|e| format!("{} ({})", e.description, e.info()))?;
    Ok(convert(&scene, None))
}

fn v3(v: ufbx::Vec3) -> [f32; 3] {
    [v.x as f32, v.y as f32, v.z as f32]
}

fn mat(m: &ufbx::Matrix) -> glam::Mat4 {
    glam::Mat4::from_cols_array(&[
        m.m00 as f32, m.m10 as f32, m.m20 as f32, 0.0, m.m01 as f32, m.m11 as f32, m.m21 as f32, 0.0, m.m02 as f32, m.m12 as f32, m.m22 as f32, 0.0, m.m03 as f32, m.m13 as f32, m.m23 as f32, 1.0,
    ])
}

/// A corner's four strongest bones and how much each moves it (adding up to 1), from ufbx's (bone, weight) list.
pub fn strongest_four(mut w: Vec<(u32, f32)>) -> ([u8; 4], [f32; 4]) {
    w.retain(|&(b, x)| x > 0.0 && b < 256);
    w.sort_by(|a, b| b.1.total_cmp(&a.1));
    w.truncate(4);
    let total: f32 = w.iter().map(|x| x.1).sum();
    let (mut j, mut k) = ([0u8; 4], [0.0f32; 4]);
    for (i, &(b, x)) in w.iter().enumerate() {
        j[i] = b as u8;
        k[i] = if total > 0.0 { x / total } else { 0.0 };
    }
    if total <= 0.0 {
        k[0] = 1.0;
    }
    (j, k)
}

fn decode(bytes: &[u8]) -> Option<Image> {
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    Some(Image { width: img.width(), height: img.height(), rgba: img.into_raw() })
}

/// A texture's picture: inside the file, at its full path, beside the file, or by its name in the file's folder.
fn picture(t: &ufbx::Texture, base: Option<&Path>, notes: &mut Vec<String>) -> Image {
    if !t.content.is_empty() {
        if let Some(i) = decode(&t.content) {
            return i;
        }
    }
    let mut tries: Vec<std::path::PathBuf> = Vec::new();
    for f in [&*t.absolute_filename, &*t.filename, &*t.relative_filename] {
        if f.is_empty() {
            continue;
        }
        let p = Path::new(f);
        if p.is_absolute() {
            tries.push(p.to_path_buf());
        }
        if let Some(b) = base {
            tries.push(b.join(f.replace('\\', "/")));
            if let Some(n) = Path::new(&f.replace('\\', "/")).file_name() {
                tries.push(b.join(n));
                tries.push(b.join("textures").join(n));
            }
        }
    }
    for p in &tries {
        if let Ok(bytes) = std::fs::read(p) {
            if let Some(i) = decode(&bytes) {
                return i;
            }
        }
    }
    notes.push(format!("the texture \"{}\" wasn't found next to the model; it's left blank", if t.filename.is_empty() { &*t.element.name } else { &*t.filename }));
    Image { rgba: vec![255; 4], width: 1, height: 1 }
}

fn convert(scene: &ufbx::Scene, base: Option<&Path>) -> ModelFile {
    let mut out = ModelFile::default();

    // Pictures, each once (by the texture's id).
    let mut image_of: HashMap<u32, usize> = HashMap::new();
    for t in &scene.textures {
        let img = picture(t, base, &mut out.notes);
        image_of.insert(t.element.element_id, out.images.len());
        out.images.push(img);
    }
    let tex = |m: &ufbx::MaterialMap| -> Option<usize> { m.texture.as_ref().and_then(|t| image_of.get(&t.element.element_id).copied()) };

    // Materials (ufbx fills the PBR maps from FBX's own, whichever program made it).
    let mut material_of: HashMap<u32, usize> = HashMap::new();
    for m in &scene.materials {
        let c = m.pbr.base_color.value_vec4;
        let f = if m.pbr.base_factor.has_value { m.pbr.base_factor.value_vec4.x as f32 } else { 1.0 };
        let alpha = if m.pbr.opacity.has_value { m.pbr.opacity.value_vec4.x as f32 } else { 1.0 };
        let e = m.pbr.emission_color.value_vec4;
        let ef = if m.pbr.emission_factor.has_value { m.pbr.emission_factor.value_vec4.x as f32 } else { 0.0 };
        material_of.insert(m.element.element_id, out.materials.len());
        out.materials.push(MaterialAsset {
            name: m.element.name.to_string(),
            color: [c.x as f32 * f, c.y as f32 * f, c.z as f32 * f, alpha.clamp(0.0, 1.0)],
            metallic: if m.pbr.metalness.has_value { (m.pbr.metalness.value_vec4.x as f32).clamp(0.0, 1.0) } else { 0.0 },
            roughness: if m.pbr.roughness.has_value { (m.pbr.roughness.value_vec4.x as f32).clamp(0.04, 1.0) } else { 0.6 },
            emissive: [e.x as f32 * ef, e.y as f32 * ef, e.z as f32 * ef],
            texture: tex(&m.pbr.base_color),
            normal_map: tex(&m.pbr.normal_map),
            metal_rough_map: None,
            emissive_map: tex(&m.pbr.emission_color),
            occlusion_in_red: false,
            ..MaterialAsset::default()
        });
    }

    // Meshes: one part per material, faces cut into triangles, a vertex per corner.
    let mut mesh_of: HashMap<u32, usize> = HashMap::new();
    let mut tri = Vec::new();
    for mesh in &scene.meshes {
        let mut asset = MeshAsset { name: mesh.element.name.to_string(), parts: Vec::new(), morphs: Vec::new() };
        let has_uv = mesh.vertex_uv.exists;
        let has_normal = mesh.vertex_normal.exists;
        let skin: Option<&ufbx::SkinDeformer> = mesh.skin_deformers.as_ref().first().map(|d| &**d);
        let mut add_part = |faces: &mut dyn Iterator<Item = ufbx::Face>, material: Option<usize>, asset: &mut MeshAsset| {
            let mut data = MeshData::default();
            for face in faces {
                let n = ufbx::triangulate_face_vec(&mut tri, mesh, face);
                for &ix in tri.iter().take(n as usize * 3) {
                    let i = ix as usize;
                    let uv = if has_uv { let u = mesh.vertex_uv[i]; [u.x as f32, 1.0 - u.y as f32] } else { [0.0, 0.0] };
                    let normal = if has_normal { v3(mesh.vertex_normal[i]) } else { [0.0, 1.0, 0.0] };
                    data.indices.push(data.vertices.len() as u32);
                    data.vertices.push(Vertex { pos: v3(mesh.vertex_position[i]), normal, uv });
                    if let Some(skin) = skin {
                        let vert = mesh.vertex_indices[i] as usize;
                        let list = skin.vertices.get(vert).map(|sv| (sv.weight_begin as usize..(sv.weight_begin + sv.num_weights) as usize).filter_map(|w| skin.weights.get(w)).map(|w| (w.cluster_index, w.weight as f32)).collect()).unwrap_or_default();
                        let (j, k) = strongest_four(list);
                        data.joints.push(j);
                        data.weights.push(k);
                    }
                }
            }
            if !data.indices.is_empty() {
                asset.parts.push((data, material));
            }
        };
        if mesh.material_parts.is_empty() || mesh.materials.is_empty() {
            let mut all = mesh.faces.iter().copied();
            add_part(&mut all, mesh.materials.as_ref().first().and_then(|m| material_of.get(&m.element.element_id).copied()), &mut asset);
        } else {
            for part in mesh.material_parts.iter() {
                let mat = mesh.materials.as_ref().get(part.index as usize).and_then(|m| material_of.get(&m.element.element_id).copied());
                let mut faces = part.face_indices.iter().map(|&f| mesh.faces[f as usize]);
                add_part(&mut faces, mat, &mut asset);
            }
        }
        mesh_of.insert(mesh.element.element_id, out.meshes.len());
        out.meshes.push(asset);
    }

    // The node tree.
    let mut node_of: HashMap<u32, usize> = HashMap::new();
    for (i, n) in scene.nodes.as_ref().iter().enumerate() {
        node_of.insert(n.element.element_id, i);
    }
    for n in &scene.nodes {
        let t = n.local_transform;
        out.nodes.push(NodeAsset {
            name: n.element.name.to_string(),
            translation: Vec3::new(t.translation.x as f32, t.translation.y as f32, t.translation.z as f32),
            rotation: Quat::from_xyzw(t.rotation.x as f32, t.rotation.y as f32, t.rotation.z as f32, t.rotation.w as f32).normalize(),
            scale: Vec3::new(t.scale.x as f32, t.scale.y as f32, t.scale.z as f32),
            mesh: n.mesh.as_ref().and_then(|m| mesh_of.get(&m.element.element_id).copied()),
            skin: None,
            light: None,
            children: n.children.as_ref().iter().filter_map(|c| node_of.get(&c.element.element_id).copied()).collect(),
        });
    }
    if let Some(&root) = node_of.get(&scene.root_node.element.element_id) {
        out.roots.push(root);
    }

    // Skeletons: each skinned mesh's bones (its clusters, in order: the corners' bone numbers) and their bind poses.
    let mut skin_of: HashMap<u32, usize> = HashMap::new();
    for mesh in &scene.meshes {
        let Some(d) = mesh.skin_deformers.as_ref().first() else { continue };
        let mut joints = Vec::new();
        let mut inverse_bind = Vec::new();
        for c in &d.clusters {
            match c.bone_node.as_ref().and_then(|b| node_of.get(&b.element.element_id)) {
                Some(&n) => {
                    joints.push(n);
                    inverse_bind.push(mat(&c.geometry_to_bone));
                }
                None => {
                    out.notes.push(format!("a bone of \"{}\" has no node; it's left still", mesh.element.name));
                    joints.push(*out.roots.first().unwrap_or(&0));
                    inverse_bind.push(glam::Mat4::IDENTITY);
                }
            }
        }
        if joints.len() > 256 {
            out.notes.push(format!("\"{}\" has {} bones; only the first 256 move it", mesh.element.name, joints.len()));
        }
        skin_of.insert(mesh.element.element_id, out.skins.len());
        out.skins.push(SkinAsset { joints, inverse_bind });
    }
    for (i, n) in scene.nodes.as_ref().iter().enumerate() {
        if let Some(m) = n.mesh.as_ref() {
            out.nodes[i].skin = skin_of.get(&m.element.element_id).copied();
        }
    }

    // Animations: every take in the file, baked into keys on the bones (seconds from its start).
    for stack in &scene.anim_stacks {
        let baked = match ufbx::bake_anim(scene, &stack.anim, ufbx::BakeOpts { trim_start_time: true, ..Default::default() }) {
            Ok(b) => b,
            Err(e) => {
                out.notes.push(format!("the animation \"{}\" couldn't be read ({})", stack.element.name, e.description));
                continue;
            }
        };
        let mut clip = AnimationAsset { name: stack.element.name.to_string(), length: baked.playback_duration.max(0.0) as f32, channels: Vec::new() };
        for bn in baked.nodes.iter() {
            let Some(&node) = node_of.get(&bn.element_id) else { continue };
            if !bn.constant_translation || bn.translation_keys.len() > 1 {
                clip.channels.push(Channel { node, property: Property::Translation, times: bn.translation_keys.iter().map(|k| k.time as f32).collect(), values: bn.translation_keys.iter().map(|k| [k.value.x as f32, k.value.y as f32, k.value.z as f32, 1.0]).collect(), step: false });
            }
            if !bn.constant_rotation || bn.rotation_keys.len() > 1 {
                clip.channels.push(Channel { node, property: Property::Rotation, times: bn.rotation_keys.iter().map(|k| k.time as f32).collect(), values: bn.rotation_keys.iter().map(|k| [k.value.x as f32, k.value.y as f32, k.value.z as f32, k.value.w as f32]).collect(), step: false });
            }
            if !bn.constant_scale || bn.scale_keys.len() > 1 {
                clip.channels.push(Channel { node, property: Property::Scale, times: bn.scale_keys.iter().map(|k| k.time as f32).collect(), values: bn.scale_keys.iter().map(|k| [k.value.x as f32, k.value.y as f32, k.value.z as f32, 1.0]).collect(), step: false });
            }
        }
        if !clip.channels.is_empty() {
            if clip.length <= 0.0 {
                clip.length = clip.channels.iter().flat_map(|c| c.times.last().copied()).fold(0.0, f32::max);
            }
            out.animations.push(clip);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A quad and a triangle with two materials, as an OBJ (the same path FBX takes after ufbx reads it).
    const OBJ: &str = "mtllib none.mtl\no Board\nv 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nv 0 0 1\nvt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\nvn 0 0 1\nusemtl Wood\nf 1/1/1 2/2/1 3/3/1 4/4/1\nusemtl Metal\nf 1/1/1 2/2/1 5/3/1\n";

    #[test]
    fn obj_and_fbx_models_come_in_as_meshes_split_by_material() {
        let m = from_bytes(OBJ.as_bytes(), "obj").expect("reads");
        assert_eq!(m.meshes.len(), 1);
        let parts = &m.meshes[0].parts;
        assert_eq!(parts.len(), 2, "one part per material");
        let tris: usize = parts.iter().map(|(d, _)| d.indices.len() / 3).sum();
        assert_eq!(tris, 3, "the quad is cut in two, plus the triangle");
        assert_eq!(m.materials.len(), 2);
        // uv's V is flipped to glTF's (top-left origin)
        assert!(parts[0].0.vertices.iter().any(|v| (v.uv[1] - 1.0).abs() < 1e-5));
        assert!(!m.roots.is_empty());
    }

    #[test]
    fn a_corner_keeps_its_four_strongest_bones() {
        let (j, w) = strongest_four(vec![(3, 0.1), (7, 0.4), (1, 0.05), (9, 0.3), (2, 0.15)]);
        assert_eq!(j, [7, 9, 2, 3]);
        assert!((w.iter().sum::<f32>() - 1.0).abs() < 1e-5, "they add up to 1: {w:?}");
        assert!(w[0] > w[1] && w[1] > w[2]);
        let (j, w) = strongest_four(vec![]);
        assert_eq!((j, w), ([0; 4], [1.0, 0.0, 0.0, 0.0]), "no bones: held by the first");
    }

    #[test]
    fn a_broken_fbx_says_why() {
        let e = from_bytes(b"not an fbx at all", "fbx").unwrap_err();
        assert!(!e.is_empty());
    }
}
