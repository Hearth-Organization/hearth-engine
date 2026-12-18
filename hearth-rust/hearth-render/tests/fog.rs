//! Volumetric fog (Scene::volumetric): the air lit by the sun through its shadow, a lamp glowing in the mist and a
//! box of mist. Pictures in target/renders: fog-volumetric-before.png (height fog), fog-volumetric-after.png,
//! fog-lamp-before.png, fog-lamp-after.png.

use glam::{Mat4, Vec3};
use hearth_render::{save_png, shapes, Camera, Fog, FogQuality, FogVolume, Material, Object, PointLight, Renderer, Scene, Sun, VolumetricFog};

fn lum(img: &[u8], w: u32, x: u32, y: u32) -> u32 {
    let i = ((y * w + x) * 4) as usize;
    img[i] as u32 + img[i + 1] as u32 + img[i + 2] as u32
}

fn area(img: &[u8], w: u32, x0: u32, y0: u32, x1: u32, y1: u32) -> f32 {
    let mut t = 0u64;
    for y in y0..y1 {
        for x in x0..x1 {
            t += lum(img, w, x, y) as u64;
        }
    }
    t as f32 / ((x1 - x0) * (y1 - y0)) as f32
}

fn headless(w: u32, h: u32) -> Option<Renderer> {
    match Renderer::headless(w, h) {
        Ok(r) => Some(r),
        Err(e) => {
            assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics: {e}");
            None
        }
    }
}

#[test]
fn the_sun_lights_the_air_except_in_shadow() {
    let (w, h) = (256, 160);
    let Some(mut r) = headless(w, h) else { return };
    let cube = r.add_mesh(&shapes::cube()).unwrap();
    // The sun high overhead; a wide roof over the right half of the view shades the air under it.
    let mut scene = Scene { camera: Camera { eye: Vec3::new(0.0, -6.0, 3.0), target: Vec3::new(0.0, 10.0, 3.0), ..Camera::default() }, sun: Some(Sun { direction: Vec3::new(0.15, 0.1, -1.0), color: [1.0, 0.95, 0.85], intensity: 4.0 }), ambient: [0.01; 3], clear: [0.0, 0.0, 0.0, 1.0], ..Scene::default() };
    scene.post.bloom = 0.0;
    scene.post.ao = 0.0;
    scene.fog = Some(Fog { color: [0.8, 0.8, 0.8], density: 0.04, height_falloff: 0.0, base_height: 0.0, max: 1.0, sun_glow: 0.0 });
    scene.objects.push(Object { mesh: cube, transform: Mat4::from_translation(Vec3::new(60.0, 55.0, 8.5)) * Mat4::from_scale(Vec3::new(120.0, 130.0, 1.0)), material: Material { color: [0.3, 0.3, 0.3, 1.0], ..Material::default() } });
    // a black backdrop far off, so every pixel looks through the air at something
    scene.objects.push(Object { mesh: cube, transform: Mat4::from_translation(Vec3::new(0.0, 75.0, 0.0)) * Mat4::from_scale(Vec3::new(400.0, 1.0, 100.0)), material: Material { color: [0.0, 0.0, 0.0, 1.0], roughness: 1.0, ..Material::default() } });
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    let before = r.render(&scene).unwrap();
    save_png(&dir.join("fog-volumetric-before.png"), &before, w, h).unwrap();
    scene.volumetric = VolumetricFog { quality: FogQuality::High, distance: 80.0, forward: 0.3, ..VolumetricFog::default() };
    let after = r.render(&scene).unwrap();
    save_png(&dir.join("fog-volumetric-after.png"), &after, w, h).unwrap();
    // looking level: the air on the right is under the roof, on the left in the sun
    let shaded = area(&after, w, w * 3 / 4, h / 2 - 12, w - 4, h / 2 + 12);
    let lit = area(&after, w, 4, h / 2 - 12, w / 4, h / 2 + 12);
    let (shaded_b, lit_b) = (area(&before, w, w * 3 / 4, h / 2 - 12, w - 4, h / 2 + 12), area(&before, w, 4, h / 2 - 12, w / 4, h / 2 + 12));
    println!("air under the roof {shaded_b:.1} -> {shaded:.1}, in the sun {lit_b:.1} -> {lit:.1}");
    assert!(lit > shaded * 1.3 + 4.0, "the sunlit air is brighter than the shaded air: {lit:.1} vs {shaded:.1}");
    // the laptop's grid works too
    scene.volumetric.quality = FogQuality::Low;
    let low = r.render(&scene).unwrap();
    let (lit_low, shaded_low) = (area(&low, w, 4, h / 2 - 12, w / 4, h / 2 + 12), area(&low, w, w * 3 / 4, h / 2 - 12, w - 4, h / 2 + 12));
    assert!(lit_low > shaded_low, "Low: {lit_low:.1} vs {shaded_low:.1}");
}

#[test]
fn a_lamp_glows_in_the_mist_and_a_fog_box_is_misty_inside() {
    let (w, h) = (256, 160);
    let Some(mut r) = headless(w, h) else { return };
    let cube = r.add_mesh(&shapes::cube()).unwrap();
    let mut scene = Scene { camera: Camera { eye: Vec3::new(0.0, -8.0, 1.5), target: Vec3::new(0.0, 0.0, 1.5), ..Camera::default() }, ambient: [0.02; 3], clear: [0.0, 0.0, 0.0, 1.0], ..Scene::default() };
    scene.post.bloom = 0.0;
    scene.post.ao = 0.0;
    // a dark back wall
    scene.objects.push(Object { mesh: cube, transform: Mat4::from_translation(Vec3::new(0.0, 6.0, 2.0)) * Mat4::from_scale(Vec3::new(30.0, 0.2, 10.0)), material: Material { color: [0.05, 0.05, 0.05, 1.0], ..Material::default() } });
    scene.lights.push(PointLight { position: Vec3::new(-2.0, 0.0, 1.5), color: [1.0, 0.8, 0.5], intensity: 6.0, range: 4.0, spot: None, shadows: false, size: 0.0, along: Vec3::ZERO, across: Vec3::ZERO });
    scene.fog = Some(Fog { color: [0.7, 0.7, 0.75], density: 0.03, height_falloff: 0.0, base_height: 0.0, max: 1.0, sun_glow: 0.0 });
    scene.fog_volumes.push(FogVolume { center: [0.5, 0.0, 1.5], half_size: [1.0, 1.0, 1.0], density: 0.6, color: [0.6, 0.9, 1.0], soft: 0.3 });
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    let before = r.render(&scene).unwrap();
    save_png(&dir.join("fog-lamp-before.png"), &before, w, h).unwrap();
    scene.volumetric = VolumetricFog { quality: FogQuality::Medium, distance: 40.0, ..VolumetricFog::default() };
    let after = r.render(&scene).unwrap();
    save_png(&dir.join("fog-lamp-after.png"), &after, w, h).unwrap();
    let at = |p: Vec3| {
        let c = scene.camera.view_proj(w as f32 / h as f32) * p.extend(1.0);
        (((c.x / c.w * 0.5 + 0.5) * w as f32) as u32, ((0.5 - c.y / c.w * 0.5) * h as f32) as u32)
    };
    let (lx, ly) = at(Vec3::new(-2.0, 0.0, 1.5));
    let glow = area(&after, w, lx - 3, ly + 8, lx + 3, ly + 14);
    // air out of the lamp's reach, and the same distance from the lamp as the box but outside it
    let (dx, dy) = at(Vec3::new(4.0, 0.0, 2.8));
    let dark = area(&after, w, dx - 4, dy - 4, dx + 4, dy + 4);
    let (bx, by) = at(Vec3::new(0.5, 0.0, 1.5));
    let boxed = area(&after, w, bx - 4, by - 4, bx + 4, by + 4);
    let (ox, oy) = at(Vec3::new(-4.5, 0.0, 1.5));
    let open = area(&after, w, ox - 4, oy - 4, ox + 4, oy + 4);
    println!("lamp glow {glow:.1}, unlit air {dark:.1}; in the box {boxed:.1}, open air as near the lamp {open:.1}");
    assert!(glow > dark + 20.0, "the lamp lights the mist round it: {glow:.1} vs {dark:.1}");
    assert!(boxed > open * 1.5 + 4.0, "the fog box is mistier than the air: {boxed:.1} vs {open:.1}");
}
