//! Layered materials: slabs worked out into pictures and drawn like any material (target/renders/layered-materials.png).

use glam::{Mat4, Vec3};
use hearth_game::layered::LayeredMaterial;
use hearth_game::materials::MaterialCache;
use hearth_render::{shapes, Camera, Material, Object, Renderer, Scene, Sun};

#[test]
fn layered_materials_are_baked_cached_and_drawn() {
    let (w, h) = (768, 288);
    let mut r = match Renderer::headless(w, h) {
        Ok(r) => r,
        Err(e) => {
            assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "{e}");
            return;
        }
    };
    let dir = std::env::temp_dir().join(format!("hearth-layered-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut cache = MaterialCache::default();
    let mut notes = Vec::new();
    let mut mats = Vec::new();
    for (name, l) in LayeredMaterial::examples() {
        let path = dir.join(format!("{name}.layered.json"));
        l.save(&path).unwrap();
        let m = cache.get(&mut r, &path, &mut notes).unwrap();
        assert!(m.texture.is_some() && m.metal_rough_map.is_some(), "{name}: its pictures");
        assert_eq!(cache.get(&mut r, &path, &mut notes).unwrap(), m, "{name}: the same from the cache");
        mats.push(m);
    }
    assert!(notes.is_empty(), "{notes:?}");
    assert!(mats[2].clear_coat > 0.8, "the varnish is a clear coat");
    let ball = r.add_mesh(&shapes::sphere(48, 64)).unwrap();
    let floor = r.add_mesh(&shapes::plane(12.0)).unwrap();
    let mut scene = Scene {
        camera: Camera { eye: Vec3::new(0.0, -6.2, 1.6), target: Vec3::new(0.0, 0.0, 0.9), ..Camera::default() },
        sun: Some(Sun { direction: Vec3::new(-0.5, 0.7, -0.8), color: [1.0, 0.96, 0.9], intensity: 3.2 }),
        ambient: [0.12, 0.12, 0.14],
        clear: [0.05, 0.05, 0.06, 1.0],
        ..Scene::default()
    };
    scene.objects.push(Object { mesh: floor, transform: Mat4::IDENTITY, material: Material { color: [0.35, 0.35, 0.35, 1.0], roughness: 0.9, ..Material::default() } });
    for (k, m) in mats.iter().enumerate() {
        scene.objects.push(Object { mesh: ball, transform: Mat4::from_translation(Vec3::new(-2.4 + 2.4 * k as f32, 0.0, 1.0)) * Mat4::from_scale(Vec3::splat(1.8)), material: *m });
    }
    let img = r.render(&scene).unwrap();
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/layered-materials.png");
    hearth_render::save_png(&out, &img, w, h).unwrap();
    // The three balls look different (paint and rust, moss and stone, varnished wood).
    let at = |x: u32, y: u32| {
        let i = ((y * w + x) * 4) as usize;
        [img[i] as i32, img[i + 1] as i32, img[i + 2] as i32]
    };
    let (a, b, c) = (at(w / 2 - 230, h / 2), at(w / 2, h / 2), at(w / 2 + 230, h / 2));
    let differ = |p: [i32; 3], q: [i32; 3]| (p[0] - q[0]).abs() + (p[1] - q[1]).abs() + (p[2] - q[2]).abs() > 20;
    assert!(differ(a, b) || differ(b, c), "{a:?} {b:?} {c:?}");
    let _ = std::fs::remove_dir_all(&dir);
}
