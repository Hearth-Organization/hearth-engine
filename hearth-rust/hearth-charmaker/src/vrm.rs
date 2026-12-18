//! Saving a made character as a VRM 1.0 file (glTF binary with the VRM extensions): its skeleton as nodes, its mesh
//! parts skinned to it, anime (MToon) materials, the humanoid bone map and the file's details (author, licence).

use crate::{Character, Region};
use glam::Vec3;
use serde_json::{json, Value};

struct Buffer {
    bytes: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
}

impl Buffer {
    fn align(&mut self) {
        while !self.bytes.len().is_multiple_of(4) {
            self.bytes.push(0);
        }
    }

    fn add(&mut self, data: &[u8], target: Option<u32>, accessor: Value) -> usize {
        self.align();
        let offset = self.bytes.len();
        self.bytes.extend_from_slice(data);
        let mut view = json!({ "buffer": 0, "byteOffset": offset, "byteLength": data.len() });
        if let Some(t) = target {
            view["target"] = json!(t);
        }
        self.views.push(view);
        let mut acc = accessor;
        acc["bufferView"] = json!(self.views.len() - 1);
        self.accessors.push(acc);
        self.accessors.len() - 1
    }

    fn vec3s(&mut self, v: &[Vec3], bounds: bool) -> usize {
        let data: Vec<u8> = v.iter().flat_map(|p| p.to_array()).flat_map(|f| f.to_le_bytes()).collect();
        let mut acc = json!({ "componentType": 5126, "count": v.len(), "type": "VEC3" });
        if bounds {
            let lo = v.iter().fold(Vec3::splat(f32::MAX), |a, b| a.min(*b));
            let hi = v.iter().fold(Vec3::splat(f32::MIN), |a, b| a.max(*b));
            acc["min"] = json!(lo.to_array());
            acc["max"] = json!(hi.to_array());
        }
        self.add(&data, Some(34962), acc)
    }
}

fn colour(c: [f32; 3]) -> [f32; 4] {
    [c[0], c[1], c[2], 1.0]
}

/// The character as a VRM 1.0 file's bytes. `author`: who made it (written in the file's details).
pub fn save(ch: &Character, author: &str) -> Vec<u8> {
    let s = &ch.settings;
    let mut buf = Buffer { bytes: Vec::new(), views: Vec::new(), accessors: Vec::new() };
    // nodes: the skeleton (each bone placed from its parent), then the body
    let mut nodes: Vec<Value> = Vec::new();
    for b in &ch.skeleton.bones {
        let local = match b.parent {
            Some(p) => b.at - ch.skeleton.bones[p].at,
            None => b.at,
        };
        nodes.push(json!({ "name": b.node, "translation": local.to_array(), "children": [] }));
    }
    for (i, b) in ch.skeleton.bones.iter().enumerate() {
        if let Some(p) = b.parent {
            nodes[p]["children"].as_array_mut().unwrap().push(json!(i));
        }
    }
    for n in nodes.iter_mut() {
        if n["children"].as_array().is_some_and(|c| c.is_empty()) {
            n.as_object_mut().unwrap().remove("children");
        }
    }
    // the skin: every bone, inverse bind = minus its place (no turns in the T-pose)
    let ibm: Vec<u8> = ch
        .skeleton
        .bones
        .iter()
        .flat_map(|b| glam::Mat4::from_translation(-b.at).to_cols_array())
        .flat_map(|f| f.to_le_bytes())
        .collect();
    let ibm_acc = buf.add(&ibm, None, json!({ "componentType": 5126, "count": ch.skeleton.bones.len(), "type": "MAT4" }));
    // materials, one per region
    let mut materials = Vec::new();
    let mut primitives = Vec::new();
    for (region, m) in &ch.parts {
        let (name, base, shade) = match region {
            Region::Skin => ("Skin", s.skin, s.skin_shade),
            Region::Top => ("Top", s.top, [s.top[0] * 0.78, s.top[1] * 0.8, s.top[2] * 0.92]),
            Region::Bottom => ("Bottom", s.bottom, [s.bottom[0] * 0.7, s.bottom[1] * 0.7, s.bottom[2] * 0.8]),
            Region::Shoes => ("Shoes", s.shoes, [s.shoes[0] * 0.65, s.shoes[1] * 0.65, s.shoes[2] * 0.7]),
        };
        materials.push(json!({
            "name": name,
            "pbrMetallicRoughness": { "baseColorFactor": colour(base), "metallicFactor": 0.0, "roughnessFactor": 0.9 },
            "extensions": { "VRMC_materials_mtoon": {
                "specVersion": "1.0",
                "shadeColorFactor": shade,
                "shadingToonyFactor": 0.95,
                "outlineWidthMode": "worldCoordinates",
                "outlineWidthFactor": 0.0015,
                "outlineColorFactor": [0.12, 0.07, 0.07],
            }}
        }));
        let pos = buf.vec3s(&m.positions, true);
        let nor = buf.vec3s(&m.normals, false);
        let uv: Vec<u8> = vec![0u8; m.positions.len() * 8];
        let uv = buf.add(&uv, Some(34962), json!({ "componentType": 5126, "count": m.positions.len(), "type": "VEC2" }));
        let joints: Vec<u8> = m.joints.iter().flat_map(|j| *j).collect();
        let joints = buf.add(&joints, Some(34962), json!({ "componentType": 5121, "count": m.positions.len(), "type": "VEC4" }));
        let weights: Vec<u8> = m.weights.iter().flat_map(|w| w.to_array()).flat_map(|f| f.to_le_bytes()).collect();
        let weights = buf.add(&weights, Some(34962), json!({ "componentType": 5126, "count": m.positions.len(), "type": "VEC4" }));
        let idx: Vec<u8> = m.indices.iter().flat_map(|i| i.to_le_bytes()).collect();
        let idx = buf.add(&idx, Some(34963), json!({ "componentType": 5125, "count": m.indices.len(), "type": "SCALAR" }));
        primitives.push(json!({
            "attributes": { "POSITION": pos, "NORMAL": nor, "TEXCOORD_0": uv, "JOINTS_0": joints, "WEIGHTS_0": weights },
            "indices": idx,
            "material": materials.len() - 1,
        }));
    }
    let body = nodes.len();
    nodes.push(json!({ "name": "Body", "mesh": 0, "skin": 0 }));
    let human: serde_json::Map<String, Value> = ch.skeleton.bones.iter().enumerate().map(|(i, b)| (b.vrm.to_string(), json!({ "node": i }))).collect();
    buf.align();
    let doc = json!({
        "asset": { "version": "2.0", "generator": "Hearth character maker" },
        "extensionsUsed": ["VRMC_vrm", "VRMC_materials_mtoon"],
        "scene": 0,
        "scenes": [{ "nodes": [0, body] }],
        "nodes": nodes,
        "meshes": [{ "name": "Body", "primitives": primitives }],
        "skins": [{ "joints": (0..ch.skeleton.bones.len()).collect::<Vec<_>>(), "inverseBindMatrices": ibm_acc, "skeleton": 0 }],
        "materials": materials,
        "accessors": buf.accessors,
        "bufferViews": buf.views,
        "buffers": [{ "byteLength": buf.bytes.len() }],
        "extensions": { "VRMC_vrm": {
            "specVersion": "1.0",
            "meta": {
                "name": s.name,
                "version": "1",
                "authors": [author],
                "licenseUrl": "https://vrm.dev/licenses/1.0/",
                "avatarPermission": "onlyAuthor",
                "commercialUsage": "personalNonProfit",
                "allowRedistribution": false,
                "modification": "prohibited",
            },
            "humanoid": { "humanBones": human },
        }},
    });
    let mut text = serde_json::to_vec(&doc).unwrap();
    while !text.len().is_multiple_of(4) {
        text.push(b' ');
    }
    let total = 12 + 8 + text.len() + 8 + buf.bytes.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(text.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&text);
    out.extend_from_slice(&(buf.bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&buf.bytes);
    out
}
