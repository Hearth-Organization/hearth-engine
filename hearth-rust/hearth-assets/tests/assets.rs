use glam::Vec3;
use hearth_assets::{from_bytes, sample_gltf, sample_skinned_gltf, AnimationAsset, LightAsset, Property};

#[test]
fn a_gltf_reads_with_its_tree_material_texture_and_light() {
    let m = from_bytes(&sample_gltf()).unwrap();
    assert_eq!(m.meshes.len(), 1);
    assert_eq!(m.triangles(), 2);
    let (part, material) = &m.meshes[0].parts[0];
    assert_eq!(*material, Some(0));
    // No normals in the file: worked out, facing up (+Z in the file).
    assert!(m.notes.iter().any(|n| n.contains("without normals")), "{:?}", m.notes);
    assert!(part.vertices.iter().all(|v| (Vec3::from(v.normal) - Vec3::Z).length() < 1e-5));
    assert_eq!(part.vertices[2].uv, [1.0, 0.0]);
    assert_eq!(m.materials[0].name, "Painted");
    assert!((m.materials[0].roughness - 0.7).abs() < 1e-6);
    assert_eq!(m.materials[0].texture, Some(0));
    let img = &m.images[0];
    assert_eq!((img.width, img.height), (8, 8));
    assert_eq!(&img.rgba[..4], &[230, 200, 60, 255]);
    assert_eq!(m.roots, vec![0, 2]);
    assert_eq!(m.nodes[0].children, vec![1]);
    assert_eq!(m.nodes[1].mesh, Some(0));
    assert_eq!(m.nodes[0].translation, Vec3::new(1.0, 0.0, 0.0));
    match m.nodes[2].light {
        Some(LightAsset::Lamp { color, range, .. }) => assert_eq!((color, range), ([1.0, 0.5, 0.25], 7.0)),
        other => panic!("the lamp should read as a lamp: {other:?}"),
    }
    // Rubbish is explained, not a crash.
    assert!(from_bytes(b"not a model").is_err());
}

#[test]
fn a_skinned_model_reads_with_its_bones_and_clip() {
    let m = from_bytes(&sample_skinned_gltf()).unwrap();
    assert_eq!(m.skins.len(), 1);
    assert_eq!(m.skins[0].joints, vec![1, 2]);
    assert!((m.skins[0].inverse_bind[1].w_axis.y + 1.0).abs() < 1e-6);
    assert_eq!(m.nodes[0].skin, Some(0));
    let (leg, _) = &m.meshes[0].parts[0];
    assert_eq!(leg.joints.len(), 6);
    assert_eq!(leg.joints[5], [1, 0, 0, 0]);
    assert_eq!(m.animations.len(), 1);
    let clip = &m.animations[0];
    assert_eq!(clip.name, "Bend");
    assert_eq!(clip.length, 1.0);
    let ch = &clip.channels[0];
    assert_eq!((ch.node, ch.property), (2, Property::Rotation));
    // Halfway: 45 degrees.
    let q = glam::Quat::from_array(AnimationAsset::sample(ch, 0.5));
    assert!((q.angle_between(glam::Quat::IDENTITY) - std::f32::consts::FRAC_PI_4).abs() < 1e-3);
    assert_eq!(AnimationAsset::sample(ch, 7.0), ch.values[1], "past the end it holds the last key");
}

/// An outfit with a tail and ears went past 256 bones, and its whole body was gone: each mesh gets just the bones it uses.
#[test]
fn a_mesh_that_uses_bones_past_the_256th_still_bends() {
    let mut bytes = Vec::new();
    for p in [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
        p.iter().for_each(|x| bytes.extend(x.to_le_bytes()));
    }
    for j in [[2u16, 0, 0, 0], [270, 0, 0, 0], [2, 270, 0, 0]] {
        j.iter().for_each(|x| bytes.extend(x.to_le_bytes()));
    }
    for w in [[1.0f32, 0.0, 0.0, 0.0], [1.0, 0.0, 0.0, 0.0], [0.5, 0.5, 0.0, 0.0]] {
        w.iter().for_each(|x| bytes.extend(x.to_le_bytes()));
    }
    // (base64, as a glTF holds its numbers)
    let letters = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let coded: String = bytes.chunks(3).flat_map(|c| [c[0] >> 2, (c[0] & 3) << 4 | c[1] >> 4, (c[1] & 15) << 2 | c[2] >> 6, c[2] & 63]).map(|k| letters[k as usize] as char).collect();
    let bones = 280;
    let nodes: Vec<String> = std::iter::once(r#"{"mesh":0,"skin":0}"#.to_string()).chain((0..bones).map(|k| format!(r#"{{"name":"b{k}"}}"#))).collect();
    let joints: Vec<String> = (1..=bones).map(|k| k.to_string()).collect();
    let all: Vec<String> = (0..=bones).map(|k| k.to_string()).collect();
    let text = format!(
        r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[{}]}}],"nodes":[{}],"skins":[{{"joints":[{}]}}],
        "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"JOINTS_0":1,"WEIGHTS_0":2}}}}]}}],
        "accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[1,1,0]}},
        {{"bufferView":1,"componentType":5123,"count":3,"type":"VEC4"}},{{"bufferView":2,"componentType":5126,"count":3,"type":"VEC4"}}],
        "bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":36}},{{"buffer":0,"byteOffset":36,"byteLength":24}},{{"buffer":0,"byteOffset":60,"byteLength":48}}],
        "buffers":[{{"byteLength":108,"uri":"data:application/octet-stream;base64,{}"}}]}}"#,
        all.join(","), nodes.join(","), joints.join(","), coded
    );
    let m = from_bytes(text.as_bytes()).unwrap();
    let (data, _) = &m.meshes[0].parts[0];
    let skin = &m.skins[m.nodes[0].skin.unwrap()];
    let bone = |v: usize, c: usize| m.nodes[skin.joints[data.joints[v][c] as usize]].name.as_str();
    assert_eq!((bone(0, 0), bone(1, 0), bone(2, 0), bone(2, 1)), ("b2", "b270", "b2", "b270"));
    assert_eq!(data.weights[2], [0.5, 0.5, 0.0, 0.0]);
    assert!(skin.joints.len() <= 256);
}
