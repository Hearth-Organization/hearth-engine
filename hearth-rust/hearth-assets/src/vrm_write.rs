//! A model written out as a VRM 1.0 file (a .glb with VRM's extensions): its nodes, meshes with their face shapes,
//! skins, materials (MToon's shade colour and outlines kept for anime ones), pictures (PNG), humanoid bones,
//! expressions, swinging bones and their colliders, and bone constraints. The character creator and Hearth Forge's
//! generators save characters with this ("Save as… .vrm"); `crate::load` reads it back the same.

use crate::{ConstraintKind, ModelFile};
use serde_json::{json, Value};

/// The file's bytes. `name` goes in its VRM meta (the character's name).
pub fn to_vrm(m: &ModelFile, name: &str) -> Result<Vec<u8>, String> {
    let mut w = Writer::default();
    // pictures, as PNG
    let mut image_of = Vec::new();
    for img in &m.images {
        let mut png = Vec::new();
        let buf = image::RgbaImage::from_raw(img.width, img.height, img.rgba.clone()).ok_or("a picture's size doesn't match its pixels")?;
        image::DynamicImage::ImageRgba8(buf).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).map_err(|e| e.to_string())?;
        let view = w.view(&png, None);
        w.images.push(json!({"bufferView": view, "mimeType": "image/png"}));
        w.textures.push(json!({"source": w.images.len() - 1, "sampler": 0}));
        image_of.push(w.textures.len() - 1);
    }
    let tex = |i: Option<usize>| i.and_then(|i| image_of.get(i).copied()).map(|t| json!({"index": t}));
    // materials
    let mut materials = Vec::new();
    for mat in &m.materials {
        let mut pbr = json!({"baseColorFactor": mat.color, "metallicFactor": mat.metallic, "roughnessFactor": mat.roughness});
        if let Some(t) = tex(mat.texture) {
            pbr["baseColorTexture"] = t;
        }
        if let Some(t) = tex(mat.metal_rough_map) {
            pbr["metallicRoughnessTexture"] = t;
        }
        let mut j = json!({"name": mat.name, "pbrMetallicRoughness": pbr, "emissiveFactor": mat.emissive, "doubleSided": mat.double_sided});
        if let Some(t) = tex(mat.normal_map) {
            j["normalTexture"] = t;
        }
        if let Some(t) = tex(mat.emissive_map) {
            j["emissiveTexture"] = t;
        }
        if mat.alpha_cutoff > 0.0 {
            j["alphaMode"] = json!("MASK");
            j["alphaCutoff"] = json!(mat.alpha_cutoff);
        } else if mat.color[3] < 0.999 {
            j["alphaMode"] = json!("BLEND");
        }
        if let Some(t) = &mat.toon {
            if t.unlit {
                j["extensions"] = json!({"KHR_materials_unlit": {}});
            } else {
                j["extensions"] = json!({"VRMC_materials_mtoon": {
                    "specVersion": "1.0",
                    "shadeColorFactor": t.shade,
                    "outlineWidthMode": if t.outline { "worldCoordinates" } else { "none" },
                    "outlineWidthFactor": if t.outline { 0.002 } else { 0.0 },
                }});
            }
        }
        materials.push(j);
    }
    // meshes: a primitive per part, its face shapes as morph targets
    let mut meshes = Vec::new();
    for mesh in &m.meshes {
        let mut prims = Vec::new();
        for (pi, (data, mat)) in mesh.parts.iter().enumerate() {
            if data.vertices.is_empty() || data.indices.is_empty() {
                continue;
            }
            let pos: Vec<[f32; 3]> = data.vertices.iter().map(|v| v.pos).collect();
            let (lo, hi) = bounds(&pos);
            let mut attrs = json!({
                "POSITION": w.accessor(&f32s(&pos), 5126, pos.len(), "VEC3", Some((lo.to_vec(), hi.to_vec())), Some(34962)),
                "NORMAL": w.accessor(&f32s(&data.vertices.iter().map(|v| v.normal).collect::<Vec<_>>()), 5126, pos.len(), "VEC3", None, Some(34962)),
                "TEXCOORD_0": w.accessor(&f32s2(&data.vertices.iter().map(|v| v.uv).collect::<Vec<_>>()), 5126, pos.len(), "VEC2", None, Some(34962)),
            });
            if data.joints.len() == pos.len() && data.weights.len() == pos.len() {
                let joints: Vec<u8> = data.joints.iter().flat_map(|j| j.iter().copied()).collect();
                attrs["JOINTS_0"] = json!(w.accessor(&joints, 5121, pos.len(), "VEC4", None, Some(34962)));
                let weights: Vec<[f32; 4]> = data.weights.clone();
                attrs["WEIGHTS_0"] = json!(w.accessor(&f32s4(&weights), 5126, pos.len(), "VEC4", None, Some(34962)));
            }
            let idx: Vec<u8> = data.indices.iter().flat_map(|i| i.to_le_bytes()).collect();
            let mut p = json!({"attributes": attrs, "indices": w.accessor(&idx, 5125, data.indices.len(), "SCALAR", None, Some(34963)), "mode": 4});
            if let Some(mi) = mat {
                p["material"] = json!(mi);
            }
            let morphs = mesh.morphs.get(pi).cloned().unwrap_or_default();
            if !morphs.is_empty() {
                let mut targets = Vec::new();
                for t in &morphs {
                    let dp: Vec<[f32; 3]> = (0..pos.len()).map(|i| t.positions.get(i).copied().unwrap_or([0.0; 3])).collect();
                    let (lo, hi) = bounds(&dp);
                    let mut tj = json!({"POSITION": w.accessor(&f32s(&dp), 5126, dp.len(), "VEC3", Some((lo.to_vec(), hi.to_vec())), Some(34962))});
                    if t.normals.len() == pos.len() {
                        tj["NORMAL"] = json!(w.accessor(&f32s(&t.normals), 5126, pos.len(), "VEC3", None, Some(34962)));
                    }
                    targets.push(tj);
                }
                p["targets"] = json!(targets);
            }
            prims.push(p);
        }
        meshes.push(json!({"name": mesh.name, "primitives": prims}));
    }
    // skins
    let mut skins = Vec::new();
    for s in &m.skins {
        let ib: Vec<f32> = s.inverse_bind.iter().flat_map(|x| x.to_cols_array()).collect();
        let a = w.accessor(&f32s1(&ib), 5126, s.inverse_bind.len(), "MAT4", None, None);
        skins.push(json!({"joints": s.joints, "inverseBindMatrices": a}));
    }
    // nodes, with their bone constraints
    let mut nodes = Vec::new();
    for n in &m.nodes {
        let mut j = json!({"name": n.name, "translation": n.translation.to_array(), "rotation": n.rotation.to_array(), "scale": n.scale.to_array()});
        if !n.children.is_empty() {
            j["children"] = json!(n.children);
        }
        if let Some(k) = n.mesh {
            j["mesh"] = json!(k);
        }
        if let Some(s) = n.skin {
            j["skin"] = json!(s);
        }
        nodes.push(j);
    }
    let axis = |v: glam::Vec3| -> &'static str {
        let a = v.abs();
        if a.x >= a.y && a.x >= a.z {
            if v.x >= 0.0 { "PositiveX" } else { "NegativeX" }
        } else if a.y >= a.z {
            if v.y >= 0.0 { "PositiveY" } else { "NegativeY" }
        } else if v.z >= 0.0 {
            "PositiveZ"
        } else {
            "NegativeZ"
        }
    };
    for c in &m.constraints {
        let con = match c.kind {
            ConstraintKind::Aim(ax) => json!({"aim": {"source": c.source, "aimAxis": axis(ax), "weight": c.weight}}),
            ConstraintKind::Roll(ax) => json!({"roll": {"source": c.source, "rollAxis": match axis(ax) { "PositiveX" | "NegativeX" => "X", "PositiveY" | "NegativeY" => "Y", _ => "Z" }, "weight": c.weight}}),
            ConstraintKind::Rotation => json!({"rotation": {"source": c.source, "weight": c.weight}}),
        };
        if let Some(n) = nodes.get_mut(c.node) {
            n["extensions"] = json!({"VRMC_node_constraint": {"specVersion": "1.0", "constraint": con}});
        }
    }
    // VRM: who it is, its humanoid bones, its expressions
    let node_of_mesh = |k: usize| m.nodes.iter().position(|n| n.mesh == Some(k));
    let presets = ["happy", "angry", "sad", "relaxed", "surprised", "aa", "ih", "ou", "ee", "oh", "blink", "blinkLeft", "blinkRight", "lookUp", "lookDown", "lookLeft", "lookRight", "neutral"];
    let mut preset = serde_json::Map::new();
    let mut custom = serde_json::Map::new();
    for e in &m.expressions {
        let binds: Vec<Value> = e.binds.iter().filter_map(|(k, shape, wt)| node_of_mesh(*k).map(|n| json!({"node": n, "index": shape, "weight": wt}))).collect();
        let ex = json!({"morphTargetBinds": binds, "isBinary": false});
        if presets.contains(&e.name.as_str()) {
            preset.insert(e.name.clone(), ex);
        } else {
            custom.insert(e.name.clone(), ex);
        }
    }
    let human: serde_json::Map<String, Value> = m.humanoid.iter().map(|(b, n)| (b.clone(), json!({"node": n}))).collect();
    let vrm = json!({
        "specVersion": "1.0",
        "meta": {"name": name, "version": "1", "authors": ["Hearth Forge"], "licenseUrl": "https://vrm.dev/licenses/1.0/", "avatarPermission": "onlyAuthor",
                 "allowExcessivelyViolentUsage": false, "allowExcessivelySexualUsage": false, "commercialUsage": "personalNonProfit", "allowPoliticalOrReligiousUsage": false,
                 "allowAntisocialOrHateUsage": false, "creditNotation": "required", "allowRedistribution": false, "modification": "prohibited"},
        "humanoid": {"humanBones": human},
        "expressions": {"preset": preset, "custom": custom},
    });
    // swinging bones and their colliders
    let mut colliders = Vec::new();
    for c in &m.spring_colliders {
        let shape = match c.tail {
            Some(t) => json!({"capsule": {"offset": c.offset.to_array(), "radius": c.radius, "tail": t.to_array()}}),
            None => json!({"sphere": {"offset": c.offset.to_array(), "radius": c.radius}}),
        };
        colliders.push(json!({"node": c.node, "shape": shape}));
    }
    let groups: Vec<Value> = (0..colliders.len()).map(|i| json!({"colliders": [i]})).collect();
    let springs: Vec<Value> = m
        .springs
        .iter()
        .map(|s| json!({"joints": s.joints.iter().map(|j| json!({"node": j.node, "hitRadius": j.hit_radius, "stiffness": j.stiffness, "gravityPower": j.gravity_power, "gravityDir": j.gravity_dir.to_array(), "dragForce": j.drag})).collect::<Vec<_>>(), "colliderGroups": s.colliders}))
        .collect();
    let mut root = json!({
        "asset": {"version": "2.0", "generator": "Hearth Engine"},
        "extensionsUsed": ["VRMC_vrm", "VRMC_springBone", "VRMC_materials_mtoon", "VRMC_node_constraint", "KHR_materials_unlit"],
        "scene": 0,
        "scenes": [{"nodes": m.roots}],
        "nodes": nodes,
        "meshes": meshes,
        "materials": materials,
        "skins": skins,
        "samplers": [{"magFilter": 9729, "minFilter": 9987, "wrapS": 10497, "wrapT": 10497}],
        "extensions": {"VRMC_vrm": vrm, "VRMC_springBone": {"specVersion": "1.0", "colliders": colliders, "colliderGroups": groups, "springs": springs}},
    });
    root["images"] = json!(w.images);
    root["textures"] = json!(w.textures);
    root["accessors"] = json!(w.accessors);
    root["bufferViews"] = json!(w.views);
    while !w.bin.len().is_multiple_of(4) {
        w.bin.push(0);
    }
    root["buffers"] = json!([{"byteLength": w.bin.len()}]);
    let mut text = serde_json::to_vec(&root).map_err(|e| e.to_string())?;
    while !text.len().is_multiple_of(4) {
        text.push(b' ');
    }
    let total = 12 + 8 + text.len() + 8 + w.bin.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(text.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F534Au32.to_le_bytes());
    out.extend_from_slice(&text);
    out.extend_from_slice(&(w.bin.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x004E4942u32.to_le_bytes());
    out.extend_from_slice(&w.bin);
    Ok(out)
}

#[derive(Default)]
struct Writer {
    bin: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
    images: Vec<Value>,
    textures: Vec<Value>,
}

impl Writer {
    fn view(&mut self, bytes: &[u8], target: Option<u32>) -> usize {
        while !self.bin.len().is_multiple_of(4) {
            self.bin.push(0);
        }
        let mut v = json!({"buffer": 0, "byteOffset": self.bin.len(), "byteLength": bytes.len()});
        if let Some(t) = target {
            v["target"] = json!(t);
        }
        self.bin.extend_from_slice(bytes);
        self.views.push(v);
        self.views.len() - 1
    }
    fn accessor(&mut self, bytes: &[u8], ctype: u32, count: usize, kind: &str, minmax: Option<(Vec<f32>, Vec<f32>)>, target: Option<u32>) -> usize {
        let view = self.view(bytes, target);
        let mut a = json!({"bufferView": view, "componentType": ctype, "count": count, "type": kind});
        if let Some((lo, hi)) = minmax {
            a["min"] = json!(lo);
            a["max"] = json!(hi);
        }
        self.accessors.push(a);
        self.accessors.len() - 1
    }
}

fn bounds(p: &[[f32; 3]]) -> ([f32; 3], [f32; 3]) {
    let mut lo = [f32::MAX; 3];
    let mut hi = [f32::MIN; 3];
    for v in p {
        for i in 0..3 {
            lo[i] = lo[i].min(v[i]);
            hi[i] = hi[i].max(v[i]);
        }
    }
    if p.is_empty() {
        return ([0.0; 3], [0.0; 3]);
    }
    (lo, hi)
}
fn f32s(v: &[[f32; 3]]) -> Vec<u8> {
    v.iter().flat_map(|p| p.iter().flat_map(|x| x.to_le_bytes())).collect()
}
fn f32s2(v: &[[f32; 2]]) -> Vec<u8> {
    v.iter().flat_map(|p| p.iter().flat_map(|x| x.to_le_bytes())).collect()
}
fn f32s4(v: &[[f32; 4]]) -> Vec<u8> {
    v.iter().flat_map(|p| p.iter().flat_map(|x| x.to_le_bytes())).collect()
}
fn f32s1(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_written_model_reads_back_the_same() {
        let src = crate::from_bytes(&crate::sample_skinned_gltf()).expect("the sample");
        let bytes = to_vrm(&src, "Test").expect("written");
        let back = crate::from_bytes(&bytes).expect("read back");
        assert_eq!(back.nodes.len(), src.nodes.len());
        assert_eq!(back.meshes.len(), src.meshes.len());
        assert_eq!(back.skins.len(), src.skins.len());
        for (a, b) in src.meshes.iter().zip(&back.meshes) {
            assert_eq!(a.parts.len(), b.parts.len());
            for ((da, _), (db, _)) in a.parts.iter().zip(&b.parts) {
                assert_eq!(da.vertices.len(), db.vertices.len());
                assert_eq!(da.indices, db.indices);
                assert_eq!(da.joints, db.joints);
                for (va, vb) in da.vertices.iter().zip(&db.vertices) {
                    for i in 0..3 {
                        assert!((va.pos[i] - vb.pos[i]).abs() < 1e-5);
                    }
                }
            }
        }
    }
}
