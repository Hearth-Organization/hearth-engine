use glam::Vec3;
use hearth_assets::{from_bytes, sample_gltf, LightAsset};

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
