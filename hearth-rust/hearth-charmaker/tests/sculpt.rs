//! Sculpting a made character's face and authoring an expression on it, drawn before and after.

use glam::Vec3;
use hearth_charmaker::sculpt::{apply, mirror, mirror_map, Brush, Sculpt, Stroke};
use hearth_charmaker::{make, Region, Settings};
use hearth_render::{Camera, Material, MeshData, Object, Renderer, Scene, Sun, Vertex};

#[test]
fn a_face_is_sculpted_and_given_a_smile_then_drawn() {
    let ch = make(&Settings::default());
    let (_, skin) = ch.parts.iter().find(|(r, _)| *r == Region::Skin).expect("a skin part");
    let mesh = MeshData {
        vertices: skin.positions.iter().zip(&skin.normals).map(|(p, n)| Vertex { pos: p.to_array(), normal: n.to_array(), uv: [0.0; 2] }).collect(),
        indices: skin.indices.clone(),
        ..MeshData::default()
    };
    let head = ch.skeleton.at("head");
    // The nose: the furthest-forward point of the face (the character faces +z).
    let nose = skin.positions.iter().filter(|p| p.y > head.y + 0.02 && p.y < head.y + 0.12 && p.x.abs() < 0.02).copied().max_by(|a, b| a.z.total_cmp(&b.z)).expect("a face");
    let mut s = Sculpt::new(&mesh);
    s.stroke(&Stroke { brush: Brush::Inflate, at: nose, radius: 0.025, strength: 1.5, pull: Vec3::ZERO, mirror: false });
    s.stroke(&Stroke { brush: Brush::Grab, at: nose + Vec3::new(0.0, 0.0, -0.005), radius: 0.02, strength: 1.0, pull: Vec3::new(0.0, -0.004, 0.012), mirror: false });
    let sculpted = s.mesh(&mesh);
    let moved = sculpted.vertices.iter().zip(&mesh.vertices).filter(|(a, b)| Vec3::from(a.pos).distance(Vec3::from(b.pos)) > 1e-4).count();
    assert!(moved > 10 && moved < mesh.vertices.len() / 10, "only the nose changed: {moved} corners");
    // A smile: the left mouth corner pulled up and back, mirrored to the right as its own shape.
    let mouth = nose + Vec3::new(0.022, -0.035, -0.012);
    let mut smile = Sculpt::new(&sculpted);
    smile.stroke(&Stroke { brush: Brush::Grab, at: mouth, radius: 0.018, strength: 1.0, pull: Vec3::new(0.004, 0.008, -0.004), mirror: false });
    let left = smile.capture(&sculpted);
    let right = mirror(&left, &mirror_map(&smile.base));
    let smiling = apply(&sculpted, &[(&left, 1.0), (&right, 1.0)]);
    // Drawn: before, sculpted, smiling, side by side (looking at the face).
    let (w, h) = (200, 240);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    let mut strip = vec![0u8; (w * 3 * h * 4) as usize];
    for (k, m) in [&mesh, &sculpted, &smiling].into_iter().enumerate() {
        let id = r.add_mesh(m).unwrap();
        let mut scene = Scene { camera: Camera { eye: head + Vec3::new(0.18, 0.06, 0.38), target: head + Vec3::new(0.0, 0.07, 0.0), up: Vec3::Y, fov: 30.0, near: 0.01, far: 10.0 }, ambient: [0.4, 0.38, 0.4], clear: [0.5, 0.62, 0.8, 1.0], shadows: false, ..Scene::default() };
        scene.sun = Some(Sun { direction: Vec3::new(-0.3, -0.4, -1.0).normalize(), color: [1.0, 0.96, 0.9], intensity: 2.2 });
        scene.objects.push(Object { mesh: id, transform: glam::Mat4::IDENTITY, material: Material { color: [0.95, 0.8, 0.72, 1.0], roughness: 0.6, ..Material::default() } });
        let p = r.render(&scene).unwrap();
        for y in 0..h {
            let row = (y * w * 4) as usize;
            let to = ((y * w * 3 + k as u32 * w) * 4) as usize;
            strip[to..to + (w * 4) as usize].copy_from_slice(&p[row..row + (w * 4) as usize]);
        }
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    hearth_render::save_png(&dir.join("face-sculpt.png"), &strip, w * 3, h).unwrap();
}
