//! The light probe grid (Scene::gi): a closed room under a bright sky. Without the grid the room is lit by the sky
//! (as if it had no roof); with it, by what really reaches inside: dark, except where a lamp lights a red wall and the
//! red bounces onto the floor. Pictures in target/renders: gi-before.png, gi-after.png, gi-lamp-before.png,
//! gi-lamp-after.png.

use glam::{Mat4, Vec3};
use hearth_render::{save_png, shapes, Camera, GiVolume, Material, Object, PointLight, Renderer, Scene, Sky, Sun};

fn px(img: &[u8], w: u32, x: u32, y: u32) -> [u32; 3] {
    let i = ((y * w + x) * 4) as usize;
    [img[i] as u32, img[i + 1] as u32, img[i + 2] as u32]
}

fn on_screen(scene: &Scene, w: u32, h: u32, p: Vec3) -> (u32, u32) {
    let c = scene.camera.view_proj(w as f32 / h as f32) * p.extend(1.0);
    let (x, y) = (c.x / c.w, c.y / c.w);
    (((x * 0.5 + 0.5) * w as f32) as u32, ((0.5 - y * 0.5) * h as f32) as u32)
}

#[test]
fn the_probe_grid_lights_a_closed_room_by_what_reaches_inside() {
    let (w, h) = (256, 160);
    let mut r = match Renderer::headless(w, h) {
        Ok(r) => r,
        Err(e) => {
            assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics: {e}");
            return;
        }
    };
    let cube = r.add_mesh(&shapes::cube()).unwrap();
    let mut scene = Scene {
        camera: Camera { eye: Vec3::new(2.5, -3.5, 1.8), target: Vec3::new(-2.5, 1.0, 0.8), ..Camera::default() },
        sun: Some(Sun { direction: Vec3::new(-0.3, 0.4, -1.0), color: [1.0, 0.95, 0.9], intensity: 3.0 }),
        sky: Some(Sky::default()),
        ..Scene::default()
    };
    scene.post.bloom = 0.0;
    scene.post.ao = 0.0;
    scene.post.bounce = 0.0;
    scene.post.reflections = 0.0;
    let grey = Material { color: [0.6, 0.6, 0.6, 1.0], roughness: 0.9, ..Material::default() };
    let red = Material { color: [0.9, 0.08, 0.05, 1.0], roughness: 0.9, ..Material::default() };
    let slab = |at: Vec3, size: Vec3| Mat4::from_translation(at) * Mat4::from_scale(size);
    // an 8 x 8 x 3 m room, closed all round, its right wall red
    scene.objects.push(Object { mesh: cube, transform: slab(Vec3::new(0.0, 0.0, -0.1), Vec3::new(8.4, 8.4, 0.2)), material: grey });
    scene.objects.push(Object { mesh: cube, transform: slab(Vec3::new(0.0, 0.0, 3.1), Vec3::new(8.4, 8.4, 0.2)), material: grey });
    scene.objects.push(Object { mesh: cube, transform: slab(Vec3::new(-4.1, 0.0, 1.5), Vec3::new(0.2, 8.4, 3.4)), material: grey });
    scene.objects.push(Object { mesh: cube, transform: slab(Vec3::new(4.1, 0.0, 1.5), Vec3::new(0.2, 8.4, 3.4)), material: red });
    scene.objects.push(Object { mesh: cube, transform: slab(Vec3::new(0.0, -4.1, 1.5), Vec3::new(8.4, 0.2, 3.4)), material: grey });
    scene.objects.push(Object { mesh: cube, transform: slab(Vec3::new(0.0, 4.1, 1.5), Vec3::new(8.4, 0.2, 3.4)), material: grey });
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    let floor_spot = Vec3::new(-1.0, 1.0, 0.0);
    let (fx, fy) = on_screen(&scene, w, h, floor_spot);
    let lum = |p: [u32; 3]| p[0] + p[1] + p[2];
    // Before: the sky lights the inside of a closed room.
    let before = r.render(&scene).unwrap();
    save_png(&dir.join("gi-before.png"), &before, w, h).unwrap();
    assert_eq!(r.gi_probes_ready(), 0);
    // After: the grid sees the room is closed.
    scene.gi = GiVolume::High;
    // the near probes come round again and again, each time with the light the grid holds (fewer bounces lost)
    let mut after = Vec::new();
    for _ in 0..90 {
        after = r.render(&scene).unwrap();
    }
    save_png(&dir.join("gi-after.png"), &after, w, h).unwrap();
    assert!(r.gi_probes_ready() >= 200, "{} probes photographed", r.gi_probes_ready());
    let (b, a) = (lum(px(&before, w, fx, fy)), lum(px(&after, w, fx, fy)));
    assert!(a * 10 < b * 8, "the closed room's floor is darker lit by what's inside ({a}) than by the sky ({b})");
    // A lamp by the red wall: the wall across the room (out of the lamp's reach) turns red with the bounce (no
    // screen-space bounce: SSGI off).
    scene.lights.push(PointLight { position: Vec3::new(3.0, 0.0, 1.5), color: [1.0, 1.0, 1.0], intensity: 60.0, range: 6.0, spot: None, shadows: false, size: 0.0, along: Vec3::ZERO, across: Vec3::ZERO });
    scene.gi = GiVolume::Off;
    let lamp_before = r.render(&scene).unwrap();
    save_png(&dir.join("gi-lamp-before.png"), &lamp_before, w, h).unwrap();
    scene.gi = GiVolume::High;
    let mut lamp_after = Vec::new();
    for _ in 0..90 {
        lamp_after = r.render(&scene).unwrap();
    }
    save_png(&dir.join("gi-lamp-after.png"), &lamp_after, w, h).unwrap();
    let redness = |p: [u32; 3]| p[0] as f32 / (p[1] + p[2] + 1) as f32;
    let (wx, wy) = on_screen(&scene, w, h, Vec3::new(-3.95, 0.5, 1.5));
    let (rb, ra) = (redness(px(&lamp_before, w, wx, wy)), redness(px(&lamp_after, w, wx, wy)));
    assert!(ra > rb * 1.15, "red bounces onto the far wall: {ra:.2} with the grid, {rb:.2} without");
    // The laptop's setting works too, and Off turns it back.
    scene.gi = GiVolume::Low;
    for _ in 0..4 {
        r.render(&scene).unwrap();
    }
    assert!(r.gi_probes_ready() >= 4);
    scene.gi = GiVolume::Off;
    r.render(&scene).unwrap();
    assert_eq!(r.gi_probes_ready(), 0);
}
