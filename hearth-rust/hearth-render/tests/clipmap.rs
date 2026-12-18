//! The sun's clipmap (Scene::sun_clipmap) in a big place: a field of thin poles seen from above, the ground 1.2 km
//! across. With the whole-place map (and the near cascade) the poles' shadows past the near ring smear away; with the
//! clipmap's rings they stay sharp. Pictures in target/renders: sun-clipmap-before.png, sun-clipmap-after-low.png,
//! sun-clipmap-after-high.png.

use glam::{Mat4, Vec3};
use hearth_render::{save_png, shapes, Camera, Material, Object, Renderer, Scene, SunClipmap, Sun};

#[test]
fn far_shadows_stay_sharp_with_the_clipmap() {
    let (w, h) = (480, 480);
    let mut r = match Renderer::headless(w, h) {
        Ok(r) => r,
        Err(e) => {
            assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics: {e}");
            return;
        }
    };
    let ground = r.add_mesh(&shapes::plane(1200.0)).unwrap();
    let pole = r.add_mesh(&shapes::cube()).unwrap();
    let mut scene = Scene {
        camera: Camera { eye: Vec3::new(0.0, 60.0, 80.0), target: Vec3::new(0.0, 60.0, 0.0), up: Vec3::Y, fov: 60.0, near: 0.5, far: 3000.0 },
        sun: Some(Sun { direction: Vec3::new(0.7, 0.2, -0.7), color: [1.0, 0.97, 0.9], intensity: 3.0 }),
        ambient: [0.15; 3],
        ..Scene::default()
    };
    // shadow maps, not rays (the build machines' software card traces rays, which needs no clipmap)
    scene.ray_tracing = false;
    scene.post.bloom = 0.0;
    scene.post.ao = 0.0;
    scene.post.reflections = 0.0;
    scene.post.bounce = 0.0;
    scene.objects.push(Object { mesh: ground, transform: Mat4::IDENTITY, material: Material { color: [0.7, 0.65, 0.55, 1.0], roughness: 1.0, ..Material::default() } });
    for i in -5..=5 {
        for j in -5..=5 {
            let at = Vec3::new(i as f32 * 8.0, 60.0 + j as f32 * 8.0, 3.0);
            scene.objects.push(Object { mesh: pole, transform: Mat4::from_translation(at) * Mat4::from_scale(Vec3::new(0.3, 0.3, 6.0)), material: Material { color: [0.5, 0.5, 0.5, 1.0], ..Material::default() } });
        }
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    let lum = |img: &[u8], i: usize| img[i * 4] as u32 + img[i * 4 + 1] as u32 + img[i * 4 + 2] as u32;
    // dark pixels away from the middle (past the near cascade's reach): sharp shadows make many, smeared ones few
    let dark = |img: &[u8]| {
        let mut floor: Vec<u32> = (0..(w * h) as usize).map(|i| lum(img, i)).collect();
        floor.sort_unstable();
        let lit = floor[floor.len() * 3 / 4];
        (0..(w * h) as usize)
            .filter(|&i| {
                let (x, y) = ((i as u32 % w) as f32 - w as f32 / 2.0, (i as u32 / w) as f32 - h as f32 / 2.0);
                (x * x + y * y).sqrt() > w as f32 * 0.3 && lum(img, i) * 2 < lit
            })
            .count()
    };
    let before = r.render(&scene).unwrap();
    save_png(&dir.join("sun-clipmap-before.png"), &before, w, h).unwrap();
    let mut counts = vec![dark(&before)];
    for s in [SunClipmap::Low, SunClipmap::High] {
        scene.sun_clipmap = s;
        let mut img = Vec::new();
        for _ in 0..3 {
            img = r.render(&scene).unwrap();
        }
        save_png(&dir.join(format!("sun-clipmap-after-{}.png", s.name().to_lowercase())), &img, w, h).unwrap();
        counts.push(dark(&img));
    }
    println!("dark pixels away from the middle: off {}, low {}, high {}", counts[0], counts[1], counts[2]);
    assert!(counts[2] > counts[0] * 3 / 2 + 50, "High: the far poles' shadows are there and sharp ({} vs {})", counts[2], counts[0]);
    assert!(counts[1] > counts[0], "Low: sharper than the whole-place map ({} vs {})", counts[1], counts[0]);
    // the camera moving a little keeps the shadows where they are (rings move in whole pixels, kept views)
    scene.camera.eye.x += 0.37;
    scene.camera.target.x += 0.37;
    let moved = r.render(&scene).unwrap();
    assert!(dark(&moved).abs_diff(counts[2]) < counts[2] / 5 + 50, "steady while moving");
}
