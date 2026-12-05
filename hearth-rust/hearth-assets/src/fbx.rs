//! FBX (and OBJ) models, through ufbx (MIT): Autodesk's format that Maya, 3ds Max, Mixamo and most stores export.
//! Read into the same [`ModelFile`] as glTF: converted on load to glTF's right-handed Y-up in metres, so hearth-game
//! puts it in a world the same way (its [`ModelFile::UP_FIX`]). Meshes are split by material, faces triangulated,
//! textures read from inside the file or from beside it. Skins and animations aren't read from FBX yet: the model
//! comes in posed as it was saved, and says so in its notes.

use std::collections::HashMap;
use std::path::Path;

use glam::{Quat, Vec3};
use hearth_render::{MeshData, Vertex};

use crate::{Image, MaterialAsset, MeshAsset, ModelFile, NodeAsset};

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
        });
    }

    // Meshes: one part per material, faces cut into triangles, a vertex per corner.
    let mut mesh_of: HashMap<u32, usize> = HashMap::new();
    let mut tri = Vec::new();
    for mesh in &scene.meshes {
        let mut asset = MeshAsset { name: mesh.element.name.to_string(), parts: Vec::new() };
        let has_uv = mesh.vertex_uv.exists;
        let has_normal = mesh.vertex_normal.exists;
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

    if !scene.skin_deformers.as_ref().is_empty() {
        out.notes.push("this FBX has a skeleton; FBX skins and animations aren't read yet, so it comes in posed as saved (export it as glTF to animate it)".into());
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
    fn a_broken_fbx_says_why() {
        let e = from_bytes(b"not an fbx at all", "fbx").unwrap_err();
        assert!(!e.is_empty());
    }
}
