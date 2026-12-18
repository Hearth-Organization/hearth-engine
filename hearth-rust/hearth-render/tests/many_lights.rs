//! Many shadowed lamps (Scene::lamp_shadows): a Backrooms-style ceiling of a hundred panels, pillars under some,
//! each pillar casting a shadow from its own panel. Pictures in target/renders: many-lamps-before.png (Off: only
//! the first two lamps' shadows) and many-lamps-after-*.png (each setting).

use glam::{Mat4, Vec3};
use hearth_render::{save_png, shapes, Camera, LampShadows, Material, Object, PointLight, Renderer, Scene};

fn bright(img: &[u8], w: u32, x: u32, y: u32) -> u32 {
    let i = ((y * w + x) * 4) as usize;
    img[i] as u32 + img[i + 1] as u32 + img[i + 2] as u32
}

fn on_screen(scene: &Scene, w: u32, h: u32, p: Vec3) -> (u32, u32) {
    let c = scene.camera.view_proj(w as f32 / h as f32) * p.extend(1.0);
    let (x, y) = (c.x / c.w, c.y / c.w);
    (((x * 0.5 + 0.5) * w as f32) as u32, ((0.5 - y * 0.5) * h as f32) as u32)
}

#[test]
fn a_ceiling_of_a_hundred_panels_casts_a_hundred_shadows() {
    let (w, h) = (320, 240);
    let mut r = match Renderer::headless(w, h) {
        Ok(r) => r,
        Err(e) => {
            assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics: {e}");
            return;
        }
    };
    let floor = r.add_mesh(&shapes::plane(60.0)).unwrap();
    let block = r.add_mesh(&shapes::cube()).unwrap();
    let mut scene = Scene { camera: Camera { eye: Vec3::new(0.0, -0.01, 26.0), target: Vec3::ZERO, ..Camera::default() }, ambient: [0.0; 3], clear: [0.0, 0.0, 0.0, 1.0], ..Scene::default() };
    scene.post.bloom = 0.0;
    scene.post.ao = 0.0;
    scene.post.bounce = 0.0;
    scene.post.reflections = 0.0;
    scene.objects.push(Object { mesh: floor, transform: Mat4::IDENTITY, material: Material { color: [0.75, 0.7, 0.45, 1.0], roughness: 0.9, ..Material::default() } });
    let mut pillars = Vec::new();
    for j in 0..10 {
        for i in 0..10 {
            let at = Vec3::new(i as f32 * 3.0 - 13.5, j as f32 * 3.0 - 13.5, 3.0);
            // ceiling panels shining down (along × across points up, so they face down)
            scene.lights.push(PointLight { position: at, color: [1.0, 0.97, 0.85], intensity: 12.0, range: 5.0, spot: None, shadows: true, size: 0.0, along: Vec3::new(0.6, 0.0, 0.0), across: Vec3::new(0.0, 0.3, 0.0) });
            // a pillar beside every other panel (away from the first two lamps, which have their own maps)
            if (i + j) % 2 == 0 && j > 0 {
                let p = Vec3::new(at.x + 0.7, at.y, 0.9); // standing on the floor, 1.8 m tall
                scene.objects.push(Object { mesh: block, transform: Mat4::from_translation(p) * Mat4::from_scale(Vec3::new(0.25, 0.25, 1.8)), material: Material { color: [0.6, 0.6, 0.6, 1.0], roughness: 0.8, ..Material::default() } });
                pillars.push(at);
            }
        }
    }
    assert!(scene.lights.len() > 64, "past the first 64 lamps too (the clustered ones)");
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    // Before: only the first spots and lamps cast shadows.
    let before = r.render(&scene).unwrap();
    save_png(&dir.join("many-lamps-before.png"), &before, w, h).unwrap();
    assert_eq!(r.atlas_lamps(), 0);
    // After: each setting, given enough frames to draw every view.
    for s in [LampShadows::Low, LampShadows::High] {
        scene.lamp_shadows = s;
        let mut img = Vec::new();
        for _ in 0..(s.layers() as usize).div_ceil(s.per_frame()) + 1 {
            img = r.render(&scene).unwrap();
        }
        save_png(&dir.join(format!("many-lamps-after-{}.png", s.name().to_lowercase())), &img, w, h).unwrap();
        let held = r.atlas_lamps();
        assert!(held > 0 && held <= s.layers() as usize, "{}: {held} lamps in the atlas", s.name());
        // Past each pillar, away from its panel, the floor is in shadow (darker than without), for the lamps that
        // got views: with High every panel in view has one.
        let mut darker = 0;
        let mut checked = 0;
        for at in &pillars {
            let spot = Vec3::new(at.x + 1.35, at.y, 0.0);
            let (x, y) = on_screen(&scene, w, h, spot);
            if x >= w || y >= h {
                continue;
            }
            checked += 1;
            if bright(&img, w, x, y) * 10 < bright(&before, w, x, y) * 9 {
                darker += 1;
            }
        }
        println!("{}: {held} lamps shadowed, {darker} of {checked} pillars' shadows seen", s.name());
        if s == LampShadows::High {
            assert!(held >= 90, "High: every panel in view gets a view ({held})");
            assert!(darker * 10 >= checked * 8, "High: the pillars cast shadows ({darker} of {checked})");
        } else {
            assert!(darker > 0, "Low: the most important lamps' pillars cast shadows");
        }
    }
    // Off again: back to how it was.
    scene.lamp_shadows = LampShadows::Off;
    let off = r.render(&scene).unwrap();
    assert_eq!(r.atlas_lamps(), 0);
    let diff: u64 = off.iter().zip(&before).map(|(a, b)| (*a as i64 - *b as i64).unsigned_abs()).sum();
    assert!(diff < (w * h) as u64, "off looks as it did: {diff}");
}
