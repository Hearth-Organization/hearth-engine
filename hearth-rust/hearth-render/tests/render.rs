use glam::{Mat4, Vec3};
use hearth_render::{save_png, shapes, Camera, DataKind, Decal, DecalShape, Fog, GodRays, Material, Object, PointLight, Renderer, Scene, Sky, Spot, Sun};

fn pixel(img: &[u8], w: u32, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * w + x) * 4) as usize;
    [img[i], img[i + 1], img[i + 2], img[i + 3]]
}

fn bright(p: [u8; 4]) -> u32 {
    p[0] as u32 + p[1] as u32 + p[2] as u32
}

#[test]
fn a_lit_scene_renders_and_is_saved() {
    let (w, h) = (256, 192);
    let mut r = match Renderer::headless(w, h) {
        Ok(r) => r,
        Err(e) if std::env::var_os("HEARTH_NEED_GPU").is_none() => {
            eprintln!("skipped: {e}");
            return;
        }
        Err(e) => panic!("{e}"),
    };
    println!("drawing with {}", r.adapter_name);
    let ball = r.add_mesh(&shapes::sphere(32, 48)).unwrap();
    let floor = r.add_mesh(&shapes::plane(12.0)).unwrap();
    let block = r.add_mesh(&shapes::cube()).unwrap();
    let mut scene = Scene {
        camera: Camera { eye: Vec3::new(0.0, -5.0, 2.0), target: Vec3::new(0.0, 0.0, 0.6), ..Camera::default() },
        sun: Some(Sun { direction: Vec3::new(-0.4, 0.6, -1.0), color: [1.0, 0.95, 0.85], intensity: 3.0 }),
        ambient: [0.05, 0.05, 0.07],
        lights: vec![PointLight { position: Vec3::new(1.8, -1.0, 1.2), color: [1.0, 0.5, 0.2], intensity: 8.0, range: 6.0, spot: None, shadows: false, size: 0.0, along: Vec3::ZERO, across: Vec3::ZERO }],
        clear: [0.02, 0.02, 0.03, 1.0],
        ..Scene::default()
    };
    scene.objects.push(Object { mesh: floor, transform: Mat4::IDENTITY, material: Material { color: [0.5, 0.5, 0.5, 1.0], roughness: 0.9, ..Material::default() } });
    scene.objects.push(Object { mesh: ball, transform: Mat4::from_translation(Vec3::new(0.0, 0.0, 1.0)), material: Material { color: [0.8, 0.1, 0.1, 1.0], roughness: 0.35, ..Material::default() } });
    scene.objects.push(Object {
        mesh: block,
        transform: Mat4::from_translation(Vec3::new(-2.0, 0.5, 0.5)) * Mat4::from_rotation_z(0.6),
        material: Material { color: [0.9, 0.75, 0.3, 1.0], metallic: 1.0, roughness: 0.25, ..Material::default() },
    });
    let img = r.render(&scene).unwrap();
    assert_eq!(img.len(), (w * h * 4) as usize);
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/first-scene.png");
    save_png(&out, &img, w, h).unwrap();

    // The ball is in the middle and red; the top corner is the dark background.
    let ball_px = pixel(&img, w, w / 2, h / 2 - 10);
    let samples: Vec<String> = [(w / 2, h / 2 - 10), (w / 2, h / 4), (w / 2, 3 * h / 4), (w / 4, h / 2), (3 * w / 4, h / 2), (2, 2)]
        .iter()
        .map(|&(x, y)| format!("{x},{y}={:?}", pixel(&img, w, x, y)))
        .collect();
    assert!(ball_px[0] > ball_px[1] + 30 && ball_px[0] > 60, "the middle should be the red ball: {}", samples.join(" "));
    let sky = pixel(&img, w, 2, 2);
    // The background colour, linear (0.02, 0.02, 0.03), tone mapped and shown in sRGB: about (26, 26, 38).
    let shown = |x: f32| {
        let t = ((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14)).clamp(0.0, 1.0);
        let s = if t <= 0.0031308 { t * 12.92 } else { 1.055 * t.powf(1.0 / 2.4) - 0.055 };
        (s * 255.0).round() as i32
    };
    assert!((sky[0] as i32 - shown(0.02)).abs() <= 3 && (sky[2] as i32 - shown(0.03)).abs() <= 3, "the corner should be the background: {sky:?}");
    // Without the lights the ball goes dark.
    scene.sun = None;
    scene.lights.clear();
    let dark = r.render(&scene).unwrap();
    assert!(bright(pixel(&dark, w, w / 2, h / 2 - 10)) < bright(ball_px) / 2, "lights make the difference");
    save_png(&out.with_file_name("no-lights.png"), &dark, w, h).unwrap();
    // A thing using a mesh that isn't there is explained.
    scene.objects.push(Object { mesh: ball, transform: Mat4::IDENTITY, material: Material::default() });
    r.remove_mesh(ball);
    assert!(r.render(&scene).unwrap_err().contains("isn't on the graphics card"));
}

#[test]
fn bad_meshes_are_explained() {
    let Ok(mut r) = Renderer::headless(8, 8) else { return };
    let mut m = shapes::cube();
    m.indices.push(0);
    assert!(r.add_mesh(&m).unwrap_err().contains("whole triangles"));
    let mut m = shapes::cube();
    m.indices[0] = 999;
    assert!(r.add_mesh(&m).unwrap_err().contains("vertex 999"));
}

fn on_screen(scene: &Scene, w: u32, h: u32, p: Vec3) -> (u32, u32) {
    let c = scene.camera.view_proj(w as f32 / h as f32) * p.extend(1.0);
    let (x, y) = (c.x / c.w, c.y / c.w);
    (((x * 0.5 + 0.5) * w as f32) as u32, ((0.5 - y * 0.5) * h as f32) as u32)
}

#[test]
fn sky_shadows_textures_and_reflections() {
    let (w, h) = (320, 240);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    // A checker floor texture.
    let n = 64;
    let checker: Vec<u8> = (0..n * n).flat_map(|i| if ((i % n) / 8 + (i / n) / 8) % 2 == 0 { [200, 200, 200, 255] } else { [60, 60, 60, 255] }).collect();
    let tex = r.add_texture(&checker, n, n).unwrap();
    assert!(r.add_texture(&checker[..10], n, n).is_err());
    let mut floor = shapes::plane(12.0);
    for v in &mut floor.vertices {
        v.uv = [v.uv[0] * 6.0, v.uv[1] * 6.0];
    }
    let floor = r.add_mesh(&floor).unwrap();
    let ball = r.add_mesh(&shapes::sphere(32, 48)).unwrap();
    let block = r.add_mesh(&shapes::cube()).unwrap();
    let mut scene = Scene {
        camera: Camera { eye: Vec3::new(0.0, -6.0, 2.5), target: Vec3::new(0.0, 0.0, 0.5), ..Camera::default() },
        sun: Some(Sun { direction: Vec3::new(0.5, -0.8, -1.0), color: [1.0, 0.95, 0.85], intensity: 3.0 }),
        sky: Some(Sky::default()),
        ..Scene::default()
    };
    scene.objects.push(Object { mesh: floor, transform: Mat4::IDENTITY, material: Material { color: [1.0; 4], roughness: 0.9, texture: Some(tex), ..Material::default() } });
    scene.objects.push(Object { mesh: ball, transform: Mat4::from_translation(Vec3::new(0.0, 0.0, 1.0)), material: Material { color: [0.8, 0.1, 0.1, 1.0], roughness: 0.35, ..Material::default() } });
    let block_at = Vec3::new(-2.2, 0.3, 0.5);
    scene.objects.push(Object {
        mesh: block,
        transform: Mat4::from_translation(block_at) * Mat4::from_rotation_z(0.6),
        material: Material { color: [1.0, 0.78, 0.34, 1.0], metallic: 1.0, roughness: 0.3, ..Material::default() },
    });
    let lit = r.render(&scene).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    save_png(&dir.join("sky-shadows-textures.png"), &lit, w, h).unwrap();
    scene.shadows = false;
    let flat = r.render(&scene).unwrap();
    save_png(&dir.join("no-shadows.png"), &flat, w, h).unwrap();

    let sky = pixel(&lit, w, w / 2, 3);
    assert!(sky[2] > sky[0], "the sky at the top is blue: {sky:?}");
    // The ball's shadow falls toward the camera, on the floor.
    let (sx, sy) = on_screen(&scene, w, h, Vec3::new(0.5, -0.8, 0.0));
    let (a, b) = (bright(pixel(&lit, w, sx, sy)), bright(pixel(&flat, w, sx, sy)));
    assert!(a * 10 < b * 7, "the ball's shadow should darken the floor at {sx},{sy}: {a} with shadows, {b} without");
    // Gold reflects the sky, so it looks gold, not brown.
    let (gx, gy) = on_screen(&scene, w, h, block_at + Vec3::new(0.0, -0.5, 0.2));
    let g = pixel(&lit, w, gx, gy);
    assert!(g[0] > 90 && g[0] > g[2] + 30, "the gold block should look gold at {gx},{gy}: {g:?}");
    // The checker shows: light and dark squares on the floor.
    let (fx, fy) = on_screen(&scene, w, h, Vec3::new(-1.5, -2.5, 0.0));
    let row: Vec<u32> = (0..40).map(|d| bright(pixel(&flat, w, (fx + d).min(w - 1), fy))).collect();
    let (lo, hi) = (row.iter().min().unwrap(), row.iter().max().unwrap());
    assert!(hi - lo > 60, "the floor texture should show (brightness {lo} to {hi})");
}

#[test]
fn detail_models_draw_full_up_close_and_fewer_triangles_far_away() {
    let (w, h) = (256, 192);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    // A bumpy ball of about 20 000 triangles, built into detail levels.
    let ball = shapes::sphere(100, 100);
    let mesh = hearth_detail::Mesh {
        vertices: ball.vertices.iter().map(|v| {
            let bump = 1.0 + 0.04 * (v.pos[0] * 23.0).sin() * (v.pos[1] * 19.0).cos();
            hearth_detail::Vertex { pos: [v.pos[0] * bump, v.pos[1] * bump, v.pos[2] * bump], normal: v.normal, uv: v.uv }
        }).collect(),
        indices: ball.indices.clone(),
    };
    let detail = hearth_detail::build(&mesh).unwrap();
    let id = r.add_detail(detail).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    let mut scene = Scene {
        sun: Some(Sun { direction: Vec3::new(0.3, 0.6, -1.0), color: [1.0, 1.0, 1.0], intensity: 3.0 }),
        sky: Some(Sky::default()),
        ..Scene::default()
    };
    scene.details.push(hearth_render::DetailObject { detail: id, transform: Mat4::from_translation(Vec3::new(0.0, 0.0, 1.0)), material: Material { color: [0.7, 0.6, 0.5, 1.0], ..Material::default() }, max_pixels: 1.0 });
    let mut counts = Vec::new();
    for (name, dist) in [("detail-near", 2.5f32), ("detail-mid", 12.0), ("detail-far", 60.0)] {
        scene.camera = Camera { eye: Vec3::new(0.0, -dist, 1.0 + dist * 0.2), target: Vec3::new(0.0, 0.0, 1.0), ..Camera::default() };
        let img = r.render(&scene).unwrap();
        save_png(&dir.join(format!("{name}.png")), &img, w, h).unwrap();
        counts.push(r.last_triangles);
    }
    assert!(counts[0] > counts[1] && counts[1] > counts[2], "farther must mean fewer triangles: {counts:?}");
    // The ball's uv seam and poles stay (so textures never tear), which limits how simple it gets.
    assert!(counts[2] * 5 < counts[0], "far away should be a small part of the full model: {counts:?}");
}

#[test]
fn god_rays_shine_through_holes_in_the_roof() {
    let (w, h) = (320, 240);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    let floor = r.add_mesh(&shapes::plane(30.0)).unwrap();
    let block = r.add_mesh(&shapes::cube()).unwrap();
    let ball = r.add_mesh(&shapes::sphere(24, 32)).unwrap();
    // A dark hall: a roof with five square holes in a row, a back wall, a ball on the floor.
    let mut scene = Scene {
        camera: Camera { eye: Vec3::new(0.0, -8.0, 1.6), target: Vec3::new(0.0, 0.0, 1.9), ..Camera::default() },
        sun: Some(Sun { direction: Vec3::new(0.0, -0.35, -1.0), color: [1.0, 0.9, 0.75], intensity: 4.0 }),
        ambient: [0.015, 0.015, 0.02],
        clear: [0.0, 0.0, 0.0, 1.0],
        ..Scene::default()
    };
    let grey = Material { color: [0.45, 0.43, 0.4, 1.0], roughness: 0.9, ..Material::default() };
    let mut put = |mesh, at: Vec3, size: Vec3, m: &Material| scene.objects.push(Object { mesh, transform: Mat4::from_translation(at) * Mat4::from_scale(size), material: *m });
    put(floor, Vec3::ZERO, Vec3::ONE, &grey);
    put(block, Vec3::new(0.0, 6.2, 2.5), Vec3::new(30.0, 0.4, 5.0), &grey);
    put(block, Vec3::new(0.0, 6.25, 4.1), Vec3::new(30.0, 11.5, 0.2), &grey);
    put(block, Vec3::new(0.0, -6.25, 4.1), Vec3::new(30.0, 11.5, 0.2), &grey);
    for (a, b) in [(-15.0f32, -4.5f32), (-3.5, -2.5), (-1.5, -0.5), (0.5, 1.5), (2.5, 3.5), (4.5, 15.0)] {
        put(block, Vec3::new((a + b) / 2.0, 0.0, 4.1), Vec3::new(b - a, 1.0, 0.2), &grey);
    }
    put(ball, Vec3::new(0.0, -1.2, 0.6), Vec3::splat(0.6), &Material { color: [0.8, 0.15, 0.1, 1.0], roughness: 0.4, ..Material::default() });
    let plain = r.render(&scene).unwrap();
    scene.god_rays = Some(GodRays { density: 0.08, ..GodRays::default() });
    let rays = r.render(&scene).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    save_png(&dir.join("god-rays.png"), &rays, w, h).unwrap();
    save_png(&dir.join("no-god-rays.png"), &plain, w, h).unwrap();
    scene.god_rays = Some(GodRays { steps: 16, density: 0.08, ..GodRays::default() });
    let quick = r.render(&scene).unwrap();
    save_png(&dir.join("god-rays-16-steps.png"), &quick, w, h).unwrap();

    // Looking through the beam under the middle hole, the air glows; between the beams it doesn't.
    let gain = |img: &[u8], p: Vec3| {
        let (x, y) = on_screen(&scene, w, h, p);
        bright(pixel(img, w, x, y)) as i32 - bright(pixel(&plain, w, x, y)) as i32
    };
    let in_beam = gain(&rays, Vec3::new(0.0, 0.0, 2.5));
    let between = gain(&rays, Vec3::new(1.0, 0.0, 2.5));
    assert!(in_beam > 40, "the beam should light the air: {in_beam} brighter");
    assert!(in_beam > between * 2 + 20, "the beam should stand out from the dark between: {in_beam} in it, {between} between");
    let quick_beam = gain(&quick, Vec3::new(0.0, 0.0, 2.5));
    assert!(quick_beam > 30, "16 steps still show the beam: {quick_beam}");
}

#[test]
fn bloom_glows_and_grading_changes_the_look() {
    let (w, h) = (256, 160);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    let ball = r.add_mesh(&shapes::sphere(24, 32)).unwrap();
    let mut scene = Scene {
        camera: Camera { eye: Vec3::new(0.0, -6.0, 0.0), target: Vec3::ZERO, ..Camera::default() },
        ambient: [0.0; 3],
        ..Scene::default()
    };
    // A small, very bright glowing ball in the dark.
    scene.objects.push(Object { mesh: ball, transform: Mat4::from_scale(Vec3::splat(0.35)), material: Material { color: [0.0, 0.0, 0.0, 1.0], emissive: [12.0, 8.0, 3.0], ..Material::default() } });
    scene.post.bloom = 0.0;
    let plain = r.render(&scene).unwrap();
    scene.post.bloom = 0.6;
    let glow = r.render(&scene).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    save_png(&dir.join("bloom.png"), &glow, w, h).unwrap();
    save_png(&dir.join("no-bloom.png"), &plain, w, h).unwrap();
    // Beside the ball: dark without bloom, glowing with it. The ball itself stays bright.
    let beside = (w / 2 + 34, h / 2);
    let (a, b) = (bright(pixel(&plain, w, beside.0, beside.1)), bright(pixel(&glow, w, beside.0, beside.1)));
    assert!(a < 15 && b > a + 30, "bloom should glow around the ball: {a} without, {b} with");
    assert!(bright(pixel(&glow, w, w / 2, h / 2)) > 500);
    // Grey: no colour left. Vignette: darker corners.
    scene.post = hearth_render::Post { bloom: 0.0, saturation: 0.0, ..Default::default() };
    let grey = r.render(&scene).unwrap();
    let p = pixel(&grey, w, w / 2, h / 2 + 10);
    assert!((p[0] as i32 - p[2] as i32).abs() <= 3, "saturation 0 is grey: {p:?}");
    // Close to a big glowing ball, so it fills the picture to the corners.
    scene.camera.eye = Vec3::new(0.0, -5.0, 0.0);
    scene.objects[0].transform = Mat4::from_scale(Vec3::splat(4.6));
    scene.post = hearth_render::Post { bloom: 0.0, vignette: 1.0, ..Default::default() };
    let dark_corners = r.render(&scene).unwrap();
    scene.post.vignette = 0.0;
    let even = r.render(&scene).unwrap();
    save_png(&dir.join("vignette.png"), &dark_corners, w, h).unwrap();
    assert!(bright(pixel(&dark_corners, w, 4, 4)) + 30 < bright(pixel(&even, w, 4, 4)), "vignette darkens the corners");
}

#[test]
fn spot_lights_bumps_and_material_maps() {
    let (w, h) = (256, 192);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    let floor = r.add_mesh(&shapes::plane(10.0)).unwrap();
    let mut scene = Scene { camera: Camera { eye: Vec3::new(0.0, -0.01, 8.0), target: Vec3::ZERO, fov: 70.0, ..Camera::default() }, ambient: [0.0; 3], ..Scene::default() };
    scene.post.bloom = 0.0;
    let grey = Material { color: [0.6, 0.6, 0.6, 1.0], roughness: 0.9, ..Material::default() };
    scene.objects.push(Object { mesh: floor, transform: Mat4::IDENTITY, material: grey });
    // A spot pointing straight down from 3 metres, 20 degrees wide: a round patch, dark outside it.
    scene.lights.push(PointLight { position: Vec3::new(0.0, 0.0, 3.0), color: [1.0; 3], intensity: 30.0, range: 12.0, spot: Some(Spot { direction: Vec3::NEG_Z, inner: 15.0, outer: 20.0 }), shadows: false, size: 0.0, along: Vec3::ZERO, across: Vec3::ZERO });
    let spot = r.render(&scene).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    save_png(&dir.join("spot-light.png"), &spot, w, h).unwrap();
    let (cx, cy) = on_screen(&scene, w, h, Vec3::ZERO);
    let (ox, oy) = on_screen(&scene, w, h, Vec3::new(2.5, 0.0, 0.0));
    assert!(bright(pixel(&spot, w, cx, cy)) > 150, "under the spot is lit: {:?}", pixel(&spot, w, cx, cy));
    assert!(bright(pixel(&spot, w, ox, oy)) < 10, "outside its cone is dark: {:?}", pixel(&spot, w, ox, oy));
    // A block under the spot casts a shadow on the floor (spot lights cast shadows like the sun).
    let block = r.add_mesh(&shapes::cube()).unwrap();
    scene.lights[0].position = Vec3::new(-1.2, 0.0, 3.0);
    scene.lights[0].spot = Some(Spot { direction: Vec3::new(0.35, 0.0, -1.0), inner: 30.0, outer: 40.0 });
    scene.objects.push(Object { mesh: block, transform: Mat4::from_translation(Vec3::new(-0.3, 0.0, 1.0)) * Mat4::from_scale(Vec3::new(0.4, 0.4, 0.1)), material: grey });
    let shadowed = r.render(&scene).unwrap();
    scene.shadows = false;
    let unshadowed = r.render(&scene).unwrap();
    scene.shadows = true;
    save_png(&dir.join("spot-shadow.png"), &shadowed, w, h).unwrap();
    // The shadow falls where the light's ray past the block hits the floor: from (-1.2, 0, 3) through (-0.3, 0, 1).
    let hit = Vec3::new(-1.2, 0.0, 3.0) + (Vec3::new(-0.3, 0.0, 1.0) - Vec3::new(-1.2, 0.0, 3.0)) * 1.5;
    let (sx, sy) = on_screen(&scene, w, h, hit);
    let (a, b) = (bright(pixel(&shadowed, w, sx, sy)), bright(pixel(&unshadowed, w, sx, sy)));
    assert!(a * 2 < b, "the block's shadow should darken the floor at {sx},{sy}: {a} with shadows, {b} without");
    scene.objects.pop();

    // Bumps: stripes in a normal map, lit from the side, show as light and dark lines on a flat floor.
    let n = 64;
    let stripes: Vec<u8> = (0..n * n).flat_map(|i| if (i % n) / 4 % 2 == 0 { [200u8, 128, 200, 255] } else { [56, 128, 200, 255] }).collect();
    let bumps = r.add_data_texture(&stripes, n, n, DataKind::Normal).unwrap();
    scene.lights.clear();
    scene.sun = Some(Sun { direction: Vec3::new(-1.0, 0.0, -0.6), color: [1.0; 3], intensity: 3.0 });
    scene.shadows = false;
    scene.objects[0].material = Material { normal_map: Some(bumps), ..grey };
    let bumpy = r.render(&scene).unwrap();
    save_png(&dir.join("normal-map.png"), &bumpy, w, h).unwrap();
    let row: Vec<u32> = (0..60).map(|d| bright(pixel(&bumpy, w, w / 2 - 30 + d, h / 2))).collect();
    let (lo, hi) = (*row.iter().min().unwrap(), *row.iter().max().unwrap());
    assert!(hi > lo + 60, "the normal map's stripes should show as light and dark ({lo} to {hi})");
    scene.objects[0].material = grey;
    let flat = r.render(&scene).unwrap();
    let row: Vec<u32> = (0..60).map(|d| bright(pixel(&flat, w, w / 2 - 30 + d, h / 2))).collect();
    assert!(row.iter().max().unwrap() - row.iter().min().unwrap() < 20, "without the map it's even");

    // A glow map: only the white half glows.
    let half: Vec<u8> = (0..n * n).flat_map(|i| if (i % n) < n / 2 { [0u8, 0, 0, 255] } else { [255, 255, 255, 255] }).collect();
    let glow = r.add_texture(&half, n, n).unwrap();
    scene.sun = None;
    scene.objects[0].material = Material { color: [0.0, 0.0, 0.0, 1.0], emissive: [1.0, 0.5, 0.2], emissive_map: Some(glow), ..Material::default() };
    let glowing = r.render(&scene).unwrap();
    let (lx, ly) = on_screen(&scene, w, h, Vec3::new(-1.5, 0.0, 0.0));
    let (rx, ry) = on_screen(&scene, w, h, Vec3::new(1.5, 0.0, 0.0));
    assert!(bright(pixel(&glowing, w, rx, ry)) > bright(pixel(&glowing, w, lx, ly)) + 100, "the glow map's white half glows");
    // A rough-and-metal map: the blue (metal) side reflects the sky, so it looks different.
    let mr: Vec<u8> = (0..n * n).flat_map(|i| if (i % n) < n / 2 { [0u8, 255, 0, 255] } else { [0, 40, 255, 255] }).collect();
    let mr = r.add_data_texture(&mr, n, n, DataKind::Linear).unwrap();
    scene.sky = Some(Sky::default());
    scene.objects[0].material = Material { color: [0.9, 0.7, 0.3, 1.0], metallic: 1.0, roughness: 1.0, metal_rough_map: Some(mr), ..Material::default() };
    let mixed = r.render(&scene).unwrap();
    save_png(&dir.join("metal-rough-map.png"), &mixed, w, h).unwrap();
    assert_ne!(pixel(&mixed, w, lx, ly), pixel(&mixed, w, rx, ry));
}

#[test]
fn corners_darken_softly_and_edges_are_smooth() {
    let (w, h) = (256, 192);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    let floor = r.add_mesh(&shapes::plane(12.0)).unwrap();
    let block = r.add_mesh(&shapes::cube()).unwrap();
    // Only soft light from all round (a sky, no sun): where the block meets the floor should be darker with AO.
    let mut scene = Scene { camera: Camera { eye: Vec3::new(2.5, -4.0, 2.5), target: Vec3::new(0.0, 0.0, 0.3), ..Camera::default() }, sky: Some(Sky::default()), ..Scene::default() };
    scene.post.bloom = 0.0;
    let grey = Material { color: [0.7, 0.7, 0.7, 1.0], roughness: 1.0, ..Material::default() };
    scene.objects.push(Object { mesh: floor, transform: Mat4::IDENTITY, material: grey });
    scene.objects.push(Object { mesh: block, transform: Mat4::from_translation(Vec3::new(0.0, 0.0, 0.5)), material: grey });
    let with_ao = r.render(&scene).unwrap();
    scene.post.ao = 0.0;
    let without = r.render(&scene).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    save_png(&dir.join("ambient-occlusion.png"), &with_ao, w, h).unwrap();
    save_png(&dir.join("no-ambient-occlusion.png"), &without, w, h).unwrap();
    // On the floor just in front of the block's front face, and far out on open floor.
    let (cx, cy) = on_screen(&scene, w, h, Vec3::new(0.0, -0.56, 0.0));
    let (fx, fy) = on_screen(&scene, w, h, Vec3::new(-3.0, -2.5, 0.0));
    let (a, b) = (bright(pixel(&with_ao, w, cx, cy)), bright(pixel(&without, w, cx, cy)));
    assert!(a + 25 < b, "the floor right by the block should darken with AO: {a} with, {b} without");
    let (oa, ob) = (bright(pixel(&with_ao, w, fx, fy)) as i32, bright(pixel(&without, w, fx, fy)) as i32);
    assert!((oa - ob).abs() < 15, "open floor stays the same: {oa} with, {ob} without");

    // Edge smoothing: the block's outline has in-between shades with it, only two shades without.
    scene.post.ao = 1.0;
    // Total step size between neighbouring pixels: smoothing jagged edges makes it smaller.
    let steps = |img: &[u8]| -> u64 {
        (0..h).flat_map(|y| (1..w).map(move |x| (x, y))).map(|(x, y)| (bright(pixel(img, w, x, y)) as i64 - bright(pixel(img, w, x - 1, y)) as i64).unsigned_abs()).sum()
    };
    scene.post.smooth_edges = false;
    let jagged = r.render(&scene).unwrap();
    scene.post.smooth_edges = true;
    let smooth = r.render(&scene).unwrap();
    save_png(&dir.join("edges-jagged.png"), &jagged, w, h).unwrap();
    save_png(&dir.join("edges-smooth.png"), &smooth, w, h).unwrap();
    assert!(steps(&smooth) < steps(&jagged), "smoothing should soften the steps: {} smooth, {} jagged", steps(&smooth), steps(&jagged));
    assert_ne!(jagged, smooth, "edge smoothing changes the edges");
}

#[test]
fn temporal_smoothing_settles_jagged_edges_over_frames() {
    let (w, h) = (192, 128);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    let block = r.add_mesh(&shapes::cube()).unwrap();
    // A white block turned 20 degrees against black: its long edges are stair-steps without smoothing.
    let mut scene = Scene { camera: Camera { eye: Vec3::new(0.0, -6.0, 0.0), target: Vec3::ZERO, ..Camera::default() }, ambient: [0.0; 3], clear: [0.0, 0.0, 0.0, 1.0], ..Scene::default() };
    scene.post = hearth_render::Post { bloom: 0.0, smooth_edges: false, ao: 0.0, reflections: 0.0, bounce: 0.0, ..hearth_render::Post::default() };
    scene.objects.push(Object { mesh: block, transform: Mat4::from_rotation_y(0.35) * Mat4::from_scale(Vec3::new(2.5, 1.0, 1.2)), material: Material { color: [0.0, 0.0, 0.0, 1.0], emissive: [1.0, 1.0, 1.0], ..Material::default() } });
    let jagged = r.render(&scene).unwrap();
    scene.post.temporal = true;
    let mut settled = Vec::new();
    for _ in 0..16 {
        settled = r.render(&scene).unwrap();
    }
    save_png(&dir.join("taa-off.png"), &jagged, w, h).unwrap();
    save_png(&dir.join("taa-on.png"), &settled, w, h).unwrap();
    // With TAA the edge pixels take in-between shades (more pixels with a small change), like real coverage.
    let between = |img: &[u8]| (0..w * h).filter(|i| { let b = bright(pixel(img, w, i % w, i / w)); b > 40 && b < 600 }).count();
    assert!(between(&settled) > between(&jagged), "TAA gives the edges in-between shades: {} with, {} without", between(&settled), between(&jagged));
    // And the block stays where it was (blending lines frames up, it doesn't smear).
    let lit = |img: &[u8]| (0..w * h).filter(|i| bright(pixel(img, w, i % w, i / w)) > 300).count() as i64;
    assert!((lit(&settled) - lit(&jagged)).abs() < lit(&jagged) / 8, "the block keeps its size: {} with, {} without", lit(&settled), lit(&jagged));
    // The offsets cover the pixel evenly.
    let offs: Vec<(f32, f32)> = (0..8).map(hearth_render::halton_jitter).collect();
    assert!(offs.iter().all(|(x, y)| x.abs() <= 0.5 && y.abs() <= 0.5));
    assert!(offs.iter().filter(|(x, _)| *x < 0.0).count() >= 3 && offs.iter().filter(|(x, _)| *x > 0.0).count() >= 3);
}

#[test]
fn lamps_cast_shadows_all_round() {
    let (w, h) = (256, 192);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    let floor = r.add_mesh(&shapes::plane(12.0)).unwrap();
    let block = r.add_mesh(&shapes::cube()).unwrap();
    let mut scene = Scene { camera: Camera { eye: Vec3::new(0.0, -0.01, 9.0), target: Vec3::ZERO, ..Camera::default() }, ambient: [0.0; 3], ..Scene::default() };
    scene.post.bloom = 0.0;
    let grey = Material { color: [0.7, 0.7, 0.7, 1.0], roughness: 0.9, ..Material::default() };
    scene.objects.push(Object { mesh: floor, transform: Mat4::IDENTITY, material: grey });
    // Two blocks on either side of a bulb: shadows fall away from it both ways (two of its six views).
    for x in [-1.0f32, 1.0] {
        scene.objects.push(Object { mesh: block, transform: Mat4::from_translation(Vec3::new(x, 0.0, 1.0)) * Mat4::from_scale(Vec3::new(0.3, 0.6, 0.3)), material: grey });
    }
    scene.lights.push(PointLight { position: Vec3::new(0.0, 0.0, 2.0), color: [1.0; 3], intensity: 25.0, range: 15.0, spot: None, shadows: true, size: 0.0, along: Vec3::ZERO, across: Vec3::ZERO });
    let shadowed = r.render(&scene).unwrap();
    scene.lights[0].shadows = false;
    let plain = r.render(&scene).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    save_png(&dir.join("lamp-shadows.png"), &shadowed, w, h).unwrap();
    // From (0, 0, 2) past each block's middle (x = ±1, z = 1) to the floor at x = ±2.
    for x in [-2.0f32, 2.0] {
        let (sx, sy) = on_screen(&scene, w, h, Vec3::new(x, 0.0, 0.0));
        let (a, b) = (bright(pixel(&shadowed, w, sx, sy)), bright(pixel(&plain, w, sx, sy)));
        assert!(a * 2 < b, "the shadow at x {x}: {a} with shadows, {b} without");
    }
    // Under the bulb, nothing's in the way.
    let (cx, cy) = on_screen(&scene, w, h, Vec3::ZERO);
    assert!(bright(pixel(&shadowed, w, cx, cy)) + 10 >= bright(pixel(&plain, w, cx, cy)));
}

#[test]
fn the_physical_sky_is_blue_at_noon_orange_at_sunset_and_starry_at_night() {
    let (w, h) = (256, 160);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    let ground = r.add_mesh(&shapes::plane(400.0)).unwrap();
    let sky = Sky { physical: true, stars: 3.0, ..Sky::default() };
    // Looking along +Y, slightly up.
    let mut scene = Scene { camera: Camera { eye: Vec3::new(0.0, 0.0, 1.7), target: Vec3::new(0.0, 10.0, 3.0), fov: 75.0, ..Camera::default() }, sky: Some(sky), ..Scene::default() };
    scene.objects.push(Object { mesh: ground, transform: Mat4::IDENTITY, material: Material { color: [0.3, 0.3, 0.28, 1.0], roughness: 1.0, ..Material::default() } });
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    let sun = |to_sun: Vec3| Some(Sun { direction: -to_sun.normalize(), color: [1.0, 0.95, 0.9], intensity: 3.0 });
    scene.sun = sun(Vec3::new(0.2, 0.3, 1.0));
    let noon = r.render(&scene).unwrap();
    save_png(&dir.join("sky-noon.png"), &noon, w, h).unwrap();
    // Sunset straight ahead, just above the horizon.
    scene.sun = sun(Vec3::new(0.0, 1.0, 0.03));
    let sunset = r.render(&scene).unwrap();
    save_png(&dir.join("sky-sunset.png"), &sunset, w, h).unwrap();
    scene.sun = sun(Vec3::new(0.0, 1.0, -0.4));
    scene.sun.as_mut().unwrap().intensity = 0.0;
    let night = r.render(&scene).unwrap();
    save_png(&dir.join("sky-night.png"), &night, w, h).unwrap();
    let top = pixel(&noon, w, w / 2, 4);
    assert!(top[2] > top[0] + 30, "the noon sky is blue: {top:?}");
    // Low in the sunset sky, toward the sun: orange.
    let (sx, sy) = on_screen(&scene, w, h, Vec3::new(0.0, 1000.0, 1.7 + 60.0));
    let glow = pixel(&sunset, w, sx, sy);
    assert!(glow[0] > glow[2] + 30, "sunset is orange near the sun: {glow:?} at {sx},{sy}");
    // Night: dark, with a few bright stars.
    let rows: Vec<[u8; 4]> = (0..h / 3).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| pixel(&night, w, x, y)).collect();
    let dark = rows.iter().filter(|p| bright(**p) < 40).count();
    let stars = rows.iter().filter(|p| bright(**p) > 200).count();
    assert!(dark > rows.len() * 8 / 10, "night is dark ({dark} of {})", rows.len());
    assert!(stars >= 3, "with stars ({stars})");
    // The noon scene is lit by the sky's own blue, so the ground isn't black in shadow-free places either.
    let g = pixel(&noon, w, w / 2, h - 4);
    assert!(bright(g) > 60, "the ground is lit: {g:?}");
}

#[test]
fn decals_tint_and_paint_the_floor() {
    let (w, h) = (256, 192);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    let floor = r.add_mesh(&shapes::plane(10.0)).unwrap();
    let mut scene = Scene { camera: Camera { eye: Vec3::new(0.0, -0.01, 6.0), target: Vec3::ZERO, ..Camera::default() }, sky: Some(Sky::default()), ..Scene::default() };
    scene.post.bloom = 0.0;
    scene.objects.push(Object { mesh: floor, transform: Mat4::IDENTITY, material: Material { color: [0.75, 0.68, 0.45, 1.0], roughness: 0.9, ..Material::default() } });
    let plain = r.render(&scene).unwrap();
    // A blood splat painted on the left, a mould stain tinted on the right.
    let place = |x: f32| Mat4::from_translation(Vec3::new(x, 0.0, 0.0)) * Mat4::from_scale(Vec3::new(1.6, 1.6, 0.5));
    scene.decals.push(Decal { transform: place(-1.4), color: [0.25, 0.01, 0.01, 0.95], texture: None, shape: DecalShape::Splat, seed: 3.0, paint: true, shine: 0.0, max_angle: 180.0, bump: 0.0 });
    scene.decals.push(Decal { transform: place(1.4), color: [0.25, 0.3, 0.15, 0.9], texture: None, shape: DecalShape::Stain, seed: 1.0, paint: false, shine: 0.0, max_angle: 180.0, bump: 0.0 });
    let marked = r.render(&scene).unwrap();
    save_png(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/decals.png"), &marked, w, h).unwrap();
    let (bx, by) = on_screen(&scene, w, h, Vec3::new(-1.4, 0.0, 0.0));
    let blood = pixel(&marked, w, bx, by);
    let before = pixel(&plain, w, bx, by);
    assert!(blood[0] > blood[1] + 20 && bright(blood) + 100 < bright(before), "the splat's middle is dark red: {blood:?} (was {before:?})");
    // The stain darkens some of its patch (patchy), and nothing outside the decals changes.
    let (sx, sy) = on_screen(&scene, w, h, Vec3::new(1.4, 0.0, 0.0));
    let darker = (0..30).flat_map(|dy| (0..30).map(move |dx| (dx, dy))).filter(|&(dx, dy)| bright(pixel(&marked, w, sx - 15 + dx, sy - 15 + dy)) + 20 < bright(pixel(&plain, w, sx - 15 + dx, sy - 15 + dy))).count();
    assert!(darker > 60, "the stain darkens patches ({darker} of 900)");
    let (ox, oy) = on_screen(&scene, w, h, Vec3::new(0.0, 2.5, 0.0));
    assert_eq!(pixel(&marked, w, ox, oy), pixel(&plain, w, ox, oy), "outside the decals nothing changes");
    // Bumps: the same splat raised lights its edges on the sun's side and shades the other, so it's no longer the
    // same picture; flat, it's exactly as before.
    let flat = r.render(&scene).unwrap();
    assert_eq!(flat, marked, "bump 0 changes nothing");
    scene.decals[0].bump = 1.0;
    let raised = r.render(&scene).unwrap();
    save_png(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/decals-bump.png"), &raised, w, h).unwrap();
    let changed = (0..60).flat_map(|dy| (0..60).map(move |dx| (dx, dy))).filter(|&(dx, dy)| bright(pixel(&raised, w, bx - 30 + dx, by - 30 + dy)).abs_diff(bright(pixel(&marked, w, bx - 30 + dx, by - 30 + dy))) > 6).count();
    assert!(changed > 40, "the raised splat's edges catch and lose the light ({changed} of 3600 changed)");
    assert_eq!(pixel(&raised, w, ox, oy), pixel(&plain, w, ox, oy), "still nothing outside");
}

#[test]
fn shiny_floors_reflect_what_is_on_screen() {
    let (w, h) = (256, 192);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    let floor = r.add_mesh(&shapes::plane(20.0)).unwrap();
    let block = r.add_mesh(&shapes::cube()).unwrap();
    let mut scene = Scene { camera: Camera { eye: Vec3::new(0.0, -6.0, 1.2), target: Vec3::new(0.0, 0.0, 0.3), ..Camera::default() }, ambient: [0.05; 3], ..Scene::default() };
    scene.post.bloom = 0.0;
    scene.lights.push(PointLight { position: Vec3::new(0.0, -2.0, 3.0), color: [1.0; 3], intensity: 30.0, range: 20.0, spot: None, shadows: false, size: 0.0, along: Vec3::ZERO, across: Vec3::ZERO });
    // A dark, polished floor (like a wet one) and a glowing red block standing on it.
    scene.objects.push(Object { mesh: floor, transform: Mat4::IDENTITY, material: Material { color: [0.05, 0.05, 0.06, 1.0], metallic: 1.0, roughness: 0.05, ..Material::default() } });
    scene.objects.push(Object { mesh: block, transform: Mat4::from_translation(Vec3::new(0.0, 0.0, 0.75)) * Mat4::from_scale(Vec3::splat(1.5)), material: Material { color: [0.6, 0.05, 0.05, 1.0], emissive: [2.0, 0.1, 0.1], ..Material::default() } });
    let shiny = r.render(&scene).unwrap();
    scene.post.reflections = 0.0;
    let plain = r.render(&scene).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    save_png(&dir.join("reflections.png"), &shiny, w, h).unwrap();
    save_png(&dir.join("no-reflections.png"), &plain, w, h).unwrap();
    // On the floor in front of the block: its red reflection.
    let (x, y) = on_screen(&scene, w, h, Vec3::new(0.0, -1.3, 0.0));
    let (a, b) = (pixel(&shiny, w, x, y), pixel(&plain, w, x, y));
    assert!(a[0] as i32 > b[0] as i32 + 30 && a[0] > a[2] + 20, "the block reflects red in the floor at {x},{y}: {a:?} with, {b:?} without");
}

#[test]
fn light_bounces_off_a_red_wall_onto_the_floor() {
    let (w, h) = (256, 192);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    let floor = r.add_mesh(&shapes::plane(12.0)).unwrap();
    let block = r.add_mesh(&shapes::cube()).unwrap();
    let mut scene = Scene { camera: Camera { eye: Vec3::new(-3.0, -5.0, 3.0), target: Vec3::new(0.5, 0.0, 0.5), ..Camera::default() }, ambient: [0.01; 3], ..Scene::default() };
    scene.post.bloom = 0.0;
    scene.post.reflections = 0.0;
    scene.shadows = false;
    // A white floor and a big red wall, both brightly lit from the front.
    scene.objects.push(Object { mesh: floor, transform: Mat4::IDENTITY, material: Material { color: [0.8, 0.8, 0.8, 1.0], roughness: 1.0, ..Material::default() } });
    scene.objects.push(Object { mesh: block, transform: Mat4::from_translation(Vec3::new(1.5, 0.0, 1.0)) * Mat4::from_scale(Vec3::new(0.2, 4.0, 2.0)), material: Material { color: [0.9, 0.05, 0.05, 1.0], roughness: 1.0, ..Material::default() } });
    scene.sun = Some(Sun { direction: Vec3::new(1.0, 0.3, -0.5), color: [1.0; 3], intensity: 4.0 });
    let bounced = r.render(&scene).unwrap();
    scene.post.bounce = 0.0;
    let plain = r.render(&scene).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    save_png(&dir.join("bounce-light.png"), &bounced, w, h).unwrap();
    save_png(&dir.join("no-bounce-light.png"), &plain, w, h).unwrap();
    // The floor right by the wall turns reddish with bounced light; far from it, little changes.
    let red = |img: &[u8], p: Vec3| {
        let (x, y) = on_screen(&scene, w, h, p);
        let c = pixel(img, w, x, y);
        c[0] as i32 - c[2] as i32
    };
    let near = Vec3::new(1.1, 0.0, 0.0);
    let (a, b) = (red(&bounced, near), red(&plain, near));
    assert!(a > b + 8, "the floor by the red wall picks up red: {a} with bounce, {b} without");
}

#[test]
fn the_ray_tracing_shader_is_valid_and_the_renderer_says_whether_it_is_on() {
    // The build machines have no ray tracing hardware: check the shader with the shader compiler itself.
    let module = naga::front::wgsl::parse_str(hearth_render::rt::SHADER).expect("the ray tracing shader parses");
    let mut v = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::RAY_QUERY);
    v.validate(&module).expect("the ray tracing shader is valid");
    let Ok(r) = Renderer::headless(64, 64) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    println!("::notice::{} on {}", r.ray_tracing_note, r.adapter_name);
    assert!(r.ray_tracing_note.starts_with("ray tracing"));
}

#[test]
fn ray_traced_sun_shadows_match_the_shadow_maps() {
    let (w, h) = (480, 320);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    if !r.ray_tracing() {
        println!("no ray tracing here: {}", r.ray_tracing_note);
        return;
    }
    let floor = r.add_mesh(&shapes::plane(14.0)).unwrap();
    let ball = r.add_mesh(&shapes::sphere(32, 48)).unwrap();
    let post = r.add_mesh(&shapes::cube()).unwrap();
    let mut scene = Scene {
        camera: Camera { eye: Vec3::new(0.0, -7.0, 3.0), target: Vec3::new(0.0, 0.0, 0.4), ..Camera::default() },
        sun: Some(Sun { direction: Vec3::new(0.6, -0.5, -1.0), color: [1.0, 0.95, 0.85], intensity: 3.0 }),
        sky: Some(Sky::default()),
        ..Scene::default()
    };
    scene.objects.push(Object { mesh: floor, transform: Mat4::IDENTITY, material: Material { color: [0.85, 0.85, 0.82, 1.0], roughness: 0.9, ..Material::default() } });
    scene.objects.push(Object { mesh: ball, transform: Mat4::from_translation(Vec3::new(-1.2, 0.0, 1.0)), material: Material { color: [0.8, 0.15, 0.1, 1.0], roughness: 0.4, ..Material::default() } });
    // A thin pole: thin things are where traced shadows beat shadow maps.
    scene.objects.push(Object {
        mesh: post,
        transform: Mat4::from_translation(Vec3::new(1.5, 0.5, 1.25)) * Mat4::from_scale(Vec3::new(0.08, 0.08, 2.5)),
        material: Material { color: [0.2, 0.2, 0.22, 1.0], roughness: 0.6, ..Material::default() },
    });
    let traced = r.render(&scene).unwrap();
    scene.ray_tracing = false;
    let mapped = r.render(&scene).unwrap();
    scene.shadows = false;
    let none = r.render(&scene).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    save_png(&dir.join("ray-traced-shadows.png"), &traced, w, h).unwrap();
    save_png(&dir.join("shadow-map-shadows.png"), &mapped, w, h).unwrap();
    // Where the sun ray from the floor hits the ball, both kinds of shadow are dark.
    let to_sun = -Vec3::new(0.6, -0.5, -1.0).normalize();
    let spot = Vec3::new(-1.2, 0.0, 1.0) - to_sun * (1.0 / to_sun.z);
    let (sx, sy) = on_screen(&scene, w, h, Vec3::new(spot.x, spot.y, 0.0));
    let (t, m, n) = (bright(pixel(&traced, w, sx, sy)), bright(pixel(&mapped, w, sx, sy)), bright(pixel(&none, w, sx, sy)));
    // (The bright sky still lights the floor inside a shadow, a blue tint.)
    assert!(t * 10 < n * 8, "the traced shadow darkens the floor at {sx},{sy}: {t} traced, {n} without");
    assert!(m * 10 < n * 8, "the mapped shadow darkens the floor at {sx},{sy}: {m} mapped, {n} without");
    assert!(t.abs_diff(m) * 10 < n, "traced and mapped shadows are as dark as each other: {t} and {m}");
    // Away from everything, the floor is lit the same either way.
    let (lx, ly) = on_screen(&scene, w, h, Vec3::new(-2.5, -3.0, 0.0));
    let (t, n) = (bright(pixel(&traced, w, lx, ly)), bright(pixel(&none, w, lx, ly)));
    assert!(t * 10 > n * 9, "open floor stays lit with ray tracing at {lx},{ly}: {t} traced, {n} without");
}

#[test]
fn clouds_the_moon_and_height_fog() {
    let (w, h) = (256, 160);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    let ground = r.add_mesh(&shapes::plane(400.0)).unwrap();
    let sun = |to_sun: Vec3, i: f32| Some(Sun { direction: -to_sun.normalize(), color: [1.0, 0.95, 0.9], intensity: i });
    let mut scene = Scene { camera: Camera { eye: Vec3::new(0.0, 0.0, 1.7), target: Vec3::new(0.0, 10.0, 6.0), fov: 75.0, ..Camera::default() }, sky: Some(Sky { physical: true, ..Sky::default() }), ..Scene::default() };
    scene.objects.push(Object { mesh: ground, transform: Mat4::IDENTITY, material: Material { color: [0.3, 0.3, 0.28, 1.0], roughness: 1.0, ..Material::default() } });
    scene.sun = sun(Vec3::new(0.2, -0.3, 1.0), 3.0);
    // Clouds: the blue sky goes white-grey in places.
    let clear = r.render(&scene).unwrap();
    scene.sky.as_mut().unwrap().clouds = 0.7;
    let cloudy = r.render(&scene).unwrap();
    save_png(&dir.join("sky-clouds.png"), &cloudy, w, h).unwrap();
    let blueness = |img: &[u8]| (0..h / 3).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| pixel(img, w, x, y)).map(|p| p[2] as f32 - p[0] as f32).sum::<f32>() / (w * h / 3) as f32;
    assert!(blueness(&cloudy) < blueness(&clear) - 10.0, "clouds take blue out of the sky: {} to {}", blueness(&clear), blueness(&cloudy));
    // Drifting: later, a different picture.
    scene.time = 200.0;
    assert_ne!(r.render(&scene).unwrap(), cloudy, "they move with time");
    // The moon, opposite the sun, at night.
    scene.sky.as_mut().unwrap().clouds = 0.0;
    scene.sky.as_mut().unwrap().moon = 2.0;
    let to_moon = Vec3::new(0.0, 1.0, 0.45).normalize();
    scene.sun = sun(-to_moon, 0.0);
    let night = r.render(&scene).unwrap();
    save_png(&dir.join("sky-moon.png"), &night, w, h).unwrap();
    let (mx, my) = on_screen(&scene, w, h, scene.camera.eye + to_moon * 1000.0);
    assert!(bright(pixel(&night, w, mx, my)) > 150, "the moon is bright: {:?} at {mx},{my}", pixel(&night, w, mx, my));
    assert!(bright(pixel(&night, w, mx.saturating_sub(40), my)) < 60, "the sky around it is dark");
    // Height fog: red, thick low down. The far ground turns red; near it, less so.
    scene.sky = None;
    scene.sun = sun(Vec3::new(0.2, -0.3, 1.0), 3.0);
    scene.camera = Camera { eye: Vec3::new(0.0, 0.0, 1.7), target: Vec3::new(0.0, 10.0, 0.5), fov: 60.0, ..Camera::default() };
    scene.fog = Some(Fog { color: [1.0, 0.05, 0.05], density: 0.08, height_falloff: 0.3, base_height: 0.0, max: 1.0, sun_glow: 0.0 });
    let foggy = r.render(&scene).unwrap();
    save_png(&dir.join("fog.png"), &foggy, w, h).unwrap();
    let (fx, fy) = on_screen(&scene, w, h, Vec3::new(0.0, 60.0, 0.0));
    let (nx, ny) = on_screen(&scene, w, h, Vec3::new(0.0, 3.0, 0.0));
    let (far, near) = (pixel(&foggy, w, fx, fy), pixel(&foggy, w, nx, ny));
    assert!(far[0] as i32 > far[1] as i32 + 60, "far away is lost in the red fog: {far:?}");
    assert!((near[0] as i32 - near[1] as i32) < (far[0] as i32 - far[1] as i32), "nearer is clearer: {near:?} vs {far:?}");
}

/// How much the picture changes from pixel to pixel along a row (sharp stripes: a lot; blurred: little).
fn row_contrast(img: &[u8], w: u32, y: u32, from: u32, to: u32) -> u32 {
    (from..to).map(|x| bright(pixel(img, w, x, y)).abs_diff(bright(pixel(img, w, x + 1, y)))).sum()
}

#[test]
fn depth_of_field_motion_blur_and_the_eye_getting_used_to_the_dark() {
    let (w, h) = (256, 160);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    let block = r.add_mesh(&shapes::cube()).unwrap();
    let ball = r.add_mesh(&shapes::sphere(24, 32)).unwrap();
    let mut scene = Scene { camera: Camera { eye: Vec3::ZERO, target: Vec3::new(0.0, 1.0, 0.0), fov: 60.0, ..Camera::default() }, ambient: [0.0; 3], clear: [0.0, 0.0, 0.0, 1.0], ..Scene::default() };
    scene.post.bloom = 0.0;
    scene.post.smooth_edges = false;
    scene.post.ao = 0.0;
    scene.post.reflections = 0.0;
    scene.post.bounce = 0.0;
    // Far away: glowing white stripes a metre wide, 30 m off. Near: a glowing red ball, 3 m off, low down.
    for k in -12..=12 {
        if k % 2 == 0 {
            scene.objects.push(Object { mesh: block, transform: Mat4::from_scale_rotation_translation(Vec3::new(1.0, 0.2, 12.0), glam::Quat::IDENTITY, Vec3::new(k as f32, 30.0, 0.0)), material: Material { color: [0.0, 0.0, 0.0, 1.0], emissive: [1.5, 1.5, 1.5], ..Material::default() } });
        }
    }
    scene.objects.push(Object { mesh: ball, transform: Mat4::from_scale_rotation_translation(Vec3::splat(0.6), glam::Quat::IDENTITY, Vec3::new(0.6, 3.0, -0.9)), material: Material { color: [0.0, 0.0, 0.0, 1.0], emissive: [2.0, 0.2, 0.1], ..Material::default() } });
    let mid = h / 2;
    let sharp = r.render(&scene).unwrap();
    // Focused on the ball: the far stripes blur, the ball's edge stays sharp.
    scene.post.focus_distance = 3.0;
    scene.post.focus_range = 0.5;
    scene.post.focus_blur = 0.03;
    let focused = r.render(&scene).unwrap();
    save_png(&dir.join("depth-of-field.png"), &focused, w, h).unwrap();
    let (a, b) = (row_contrast(&sharp, w, mid - 20, 20, w - 20), row_contrast(&focused, w, mid - 20, 20, w - 20));
    assert!(b * 10 < a * 6, "the far stripes are blurred: {a} to {b}");
    let (bx, by) = on_screen(&scene, w, h, Vec3::new(0.6, 3.0, -0.9));
    let edge = |img: &[u8]| row_contrast(img, w, by, bx.saturating_sub(40), bx + 40);
    assert!(edge(&focused) * 10 > edge(&sharp) * 7, "the ball in focus keeps its edges: {} vs {}", edge(&sharp), edge(&focused));
    scene.post.focus_distance = 0.0;
    // Motion blur: the camera turns a little between two frames; the stripes smear sideways.
    scene.post.motion_blur = 1.0;
    let _ = r.render(&scene).unwrap();
    scene.camera.target = Vec3::new(0.05, 1.0, 0.0);
    let moving = r.render(&scene).unwrap();
    save_png(&dir.join("motion-blur.png"), &moving, w, h).unwrap();
    let still = row_contrast(&sharp, w, mid - 20, 20, w - 20);
    let smeared = row_contrast(&moving, w, mid - 20, 20, w - 20);
    assert!(smeared * 10 < still * 7, "turning smears the picture: {still} to {smeared}");
    // Standing still again: no smear.
    let settled = r.render(&scene).unwrap();
    assert!(row_contrast(&settled, w, mid - 20, 20, w - 20) * 10 > still * 9);
    scene.post.motion_blur = 0.0;
    // The eye: a dim room gets brighter as the eye gets used to it, a little at a time.
    scene.camera.target = Vec3::new(0.0, 1.0, 0.0);
    for o in &mut scene.objects {
        o.material.emissive = o.material.emissive.map(|c| c * 0.05);
    }
    let dim = r.render(&scene).unwrap();
    let total = |img: &[u8]| img.as_chunks::<4>().0.iter().map(|p| bright(*p) as u64).sum::<u64>();
    scene.post.eye_adaptation = true;
    scene.post.adapt_speed = 1.0;
    scene.post.adapt_max = 16.0;
    scene.time = 0.0;
    let first = r.render(&scene).unwrap();
    let mut later = first.clone();
    for k in 1..=10 {
        scene.time = k as f32 * 0.5;
        later = r.render(&scene).unwrap();
    }
    save_png(&dir.join("eye-adapted.png"), &later, w, h).unwrap();
    assert!(total(&later) > total(&dim) * 3 / 2, "used to the dark, it's brighter: {} to {}", total(&dim), total(&later));
    assert!(total(&first) >= total(&dim), "and never darker");
}

#[test]
fn the_built_in_shapes_are_closed_face_outward_and_fit_a_metre() {
    for (name, m) in [("cylinder", shapes::cylinder(24)), ("cone", shapes::cone(24)), ("capsule", shapes::capsule(24, 12)), ("torus", shapes::torus(32, 12, 0.25)), ("wedge", shapes::wedge()), ("cube", shapes::cube())] {
        assert!(!m.indices.is_empty() && m.indices.len().is_multiple_of(3), "{name}");
        assert!(m.indices.iter().all(|&i| (i as usize) < m.vertices.len()), "{name}: indices in range");
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        let mut volume = 0.0f32;
        let (mut outward, mut tris) = (0, 0);
        for t in m.indices.chunks(3) {
            let p = |i: u32| Vec3::from(m.vertices[i as usize].pos);
            let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
            for v in [a, b, c] {
                lo = lo.min(v);
                hi = hi.max(v);
            }
            // The signed volume of the closed shape (positive when every face points out).
            volume += a.dot(b.cross(c)) / 6.0;
            let face = (b - a).cross(c - a);
            let n = Vec3::from(m.vertices[t[0] as usize].normal) + Vec3::from(m.vertices[t[1] as usize].normal) + Vec3::from(m.vertices[t[2] as usize].normal);
            // (A pole's triangles have no area: they don't count either way.)
            if face.length() > 1e-9 {
                tris += 1;
                if face.dot(n) > 0.0 {
                    outward += 1;
                }
            }
        }
        assert!(outward * 100 >= tris * 95, "{name}: triangles wound the way their normals face ({outward} of {tris})");
        assert!(volume > 0.0, "{name}: closed and facing out (volume {volume})");
        assert!((hi - lo).max_element() <= 1.001 && (hi - lo).max_element() >= 0.99, "{name}: a metre across ({lo} to {hi})");
    }
    let grid = shapes::dev_grid(64);
    assert_eq!(grid.len(), 64 * 64 * 4);
    assert!(grid[0] < grid[(10 * 64 + 10) * 4], "the metre line is darker than the tile");
}

#[test]
fn see_through_things_show_what_is_behind_them_whatever_their_order() {
    let (w, h) = (96, 96);
    let mut r = match Renderer::headless(w, h) {
        Ok(r) => r,
        Err(e) if std::env::var_os("HEARTH_NEED_GPU").is_none() => {
            eprintln!("skipped: {e}");
            return;
        }
        Err(e) => panic!("{e}"),
    };
    let pane = r.add_mesh(&shapes::cube()).unwrap();
    // Two glowing glass panes, red near and blue far, one behind the other.
    let glass = |y: f32, glow: [f32; 3]| Object { mesh: pane, transform: Mat4::from_translation(Vec3::new(0.0, y, 0.0)) * Mat4::from_scale(Vec3::new(2.0, 0.05, 2.0)), material: Material { color: [0.0, 0.0, 0.0, 0.5], emissive: glow, roughness: 1.0, ..Material::default() } };
    let mut scene = Scene { camera: Camera { eye: Vec3::new(0.0, -5.0, 0.0), target: Vec3::ZERO, ..Camera::default() }, ambient: [0.0; 3], clear: [0.0, 0.0, 0.0, 1.0], ..Scene::default() };
    scene.post.bloom = 0.0;
    scene.objects = vec![glass(0.0, [2.0, 0.0, 0.0]), glass(2.0, [0.0, 0.0, 2.0])];
    let near_first = r.render(&scene).unwrap();
    scene.objects.reverse();
    let far_first = r.render(&scene).unwrap();
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/see-through.png");
    save_png(&out, &near_first, w, h).unwrap();
    let (a, b) = (pixel(&near_first, w, w / 2, h / 2), pixel(&far_first, w, w / 2, h / 2));
    assert!(a[0] > 60 && a[2] > 20, "the blue pane shows through the red one: {a:?}");
    assert!(a[0] > a[2], "the near pane is on top: {a:?}");
    for k in 0..3 {
        assert!((a[k] as i32 - b[k] as i32).abs() <= 2, "the same whichever is listed first: {a:?} {b:?}");
    }
}

#[test]
fn packed_occlusion_darkens_the_light_from_all_round() {
    let (w, h) = (96, 96);
    let mut r = match Renderer::headless(w, h) {
        Ok(r) => r,
        Err(e) if std::env::var_os("HEARTH_NEED_GPU").is_none() => {
            eprintln!("skipped: {e}");
            return;
        }
        Err(e) => panic!("{e}"),
    };
    let floor = r.add_mesh(&shapes::plane(4.0)).unwrap();
    // Occlusion (red) black on the left half, white on the right; fully rough (green), not metal (blue).
    let n = 64u32;
    let orm: Vec<u8> = (0..n * n).flat_map(|i| [if i % n < n / 2 { 0u8 } else { 255 }, 255, 0, 255]).collect();
    let map = r.add_data_texture(&orm, n, n, DataKind::Linear).unwrap();
    let mut scene = Scene { camera: Camera { eye: Vec3::new(0.0, -0.01, 4.0), target: Vec3::ZERO, ..Camera::default() }, ambient: [0.6, 0.6, 0.6], clear: [0.0, 0.0, 0.0, 1.0], shadows: false, ..Scene::default() };
    scene.post.ao = 0.0;
    scene.post.bloom = 0.0;
    scene.post.reflections = 0.0;
    scene.post.bounce = 0.0;
    let material = Material { color: [0.8, 0.8, 0.8, 1.0], metal_rough_map: Some(map), roughness: 1.0, ..Material::default() };
    scene.objects.push(Object { mesh: floor, transform: Mat4::IDENTITY, material });
    let plain = r.render(&scene).unwrap();
    scene.objects[0].material.occlusion_in_red = true;
    let occluded = r.render(&scene).unwrap();
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/occlusion-map.png");
    save_png(&out, &occluded, w, h).unwrap();
    // The plane's two halves: the same without the map's occlusion; dark where it's black with it.
    let (left, right) = ((w / 2 - 20, h / 2), (w / 2 + 20, h / 2));
    let (pl, pr) = (bright(pixel(&plain, w, left.0, left.1)), bright(pixel(&plain, w, right.0, right.1)));
    assert!(pl > 150 && (pl as i32 - pr as i32).abs() < 12, "lit evenly without it: {pl} {pr}");
    let (ol, or) = (bright(pixel(&occluded, w, left.0, left.1)), bright(pixel(&occluded, w, right.0, right.1)));
    let (ol, or) = (ol.min(or), ol.max(or));
    assert!(ol < 20, "the occluded half is dark: {ol}");
    assert!((or as i32 - pl as i32).abs() < 12, "the open half is as before: {or} vs {pl}");
}

#[test]
fn wet_decals_shine_and_floor_stains_stay_off_the_walls() {
    let (w, h) = (256, 192);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    let floor = r.add_mesh(&shapes::plane(20.0)).unwrap();
    let block = r.add_mesh(&shapes::cube()).unwrap();
    let mut scene = Scene { camera: Camera { eye: Vec3::new(0.0, -6.0, 1.2), target: Vec3::new(0.0, 0.0, 0.3), ..Camera::default() }, ambient: [0.05; 3], ..Scene::default() };
    scene.post.bloom = 0.0;
    scene.lights.push(PointLight { position: Vec3::new(0.0, -2.0, 3.0), color: [1.0; 3], intensity: 30.0, range: 20.0, spot: None, shadows: false, size: 0.0, along: Vec3::ZERO, across: Vec3::ZERO });
    // A dull, dry floor and a glowing red block on it.
    scene.objects.push(Object { mesh: floor, transform: Mat4::IDENTITY, material: Material { color: [0.05, 0.05, 0.06, 1.0], roughness: 0.95, ..Material::default() } });
    scene.objects.push(Object { mesh: block, transform: Mat4::from_translation(Vec3::new(0.0, 0.0, 0.75)) * Mat4::from_scale(Vec3::splat(1.5)), material: Material { color: [0.6, 0.05, 0.05, 1.0], emissive: [2.0, 0.1, 0.1], ..Material::default() } });
    // A puddle in front of the block whose box reaches up over the block's front face too.
    let puddle = |shine: f32, max_angle: f32| Decal { transform: Mat4::from_translation(Vec3::new(0.0, -1.0, 0.0)) * Mat4::from_scale(Vec3::new(2.4, 1.6, 2.0)), color: [0.3, 0.3, 0.3, 1.0], texture: None, shape: DecalShape::Blot, seed: 1.0, paint: false, shine, max_angle, bump: 0.0 };
    let dry = r.render(&scene).unwrap();
    scene.decals.push(puddle(0.0, 180.0));
    let everywhere = r.render(&scene).unwrap();
    scene.decals[0] = puddle(0.0, 60.0);
    let floor_only = r.render(&scene).unwrap();
    scene.decals[0] = puddle(1.0, 60.0);
    let wet = r.render(&scene).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    save_png(&dir.join("wet-decal.png"), &wet, w, h).unwrap();
    // The block's front face, low down, inside the decal's box.
    let (fx, fy) = on_screen(&scene, w, h, Vec3::new(0.0, -0.76, 0.3));
    let (d, e, f) = (pixel(&dry, w, fx, fy), pixel(&everywhere, w, fx, fy), pixel(&floor_only, w, fx, fy));
    assert!(bright(e) + 20 < bright(d), "a decal that paints everything darkens the block's face: {e:?} vs {d:?}");
    assert!((bright(f) as i32 - bright(d) as i32).abs() <= 4, "one kept to the floor leaves the face alone: {f:?} vs {d:?}");
    // On the floor in front of the block: the wet patch reflects it red; dry, it doesn't.
    let (x, y) = on_screen(&scene, w, h, Vec3::new(0.0, -1.3, 0.0));
    let (a, b) = (pixel(&wet, w, x, y), pixel(&floor_only, w, x, y));
    assert!(a[0] as i32 > b[0] as i32 + 20 && a[0] > a[2] + 15, "the wet floor reflects the block: {a:?} wet, {b:?} dry");
}

#[test]
fn a_thin_post_still_casts_a_shadow_near_the_camera_in_a_huge_place() {
    let (w, h) = (256, 192);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    // Two kilometres of ground (one shadow map pixel would be well over a metre) and a post a quarter of a metre
    // thick, the sun behind the camera's left so the post's shadow runs away across the ground.
    let floor = r.add_mesh(&shapes::plane(2000.0)).unwrap();
    let block = r.add_mesh(&shapes::cube()).unwrap();
    let mut scene = Scene {
        camera: Camera { eye: Vec3::new(-2.5, -1.0, 2.5), target: Vec3::new(0.0, 3.75, 0.0), ..Camera::default() },
        sun: Some(Sun { direction: Vec3::new(0.0, 0.5, -1.0), color: [1.0, 0.95, 0.9], intensity: 3.0 }),
        ambient: [0.05; 3],
        ..Scene::default()
    };
    scene.post.bloom = 0.0;
    scene.post.ao = 0.0;
    scene.post.reflections = 0.0;
    scene.post.bounce = 0.0;
    scene.ray_tracing = false;
    scene.objects.push(Object { mesh: floor, transform: Mat4::IDENTITY, material: Material { color: [0.7, 0.7, 0.7, 1.0], roughness: 0.9, ..Material::default() } });
    scene.objects.push(Object { mesh: block, transform: Mat4::from_translation(Vec3::new(0.0, 3.0, 1.5)) * Mat4::from_scale(Vec3::new(0.25, 0.25, 3.0)), material: Material::default() });
    let sharp = r.render(&scene).unwrap();
    scene.shadow_cascades = false;
    let one = r.render(&scene).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    save_png(&dir.join("near-shadow.png"), &sharp, w, h).unwrap();
    save_png(&dir.join("near-shadow-one-map.png"), &one, w, h).unwrap();
    // Halfway along the post's shadow, and a metre to its side (lit either way).
    let (sx, sy) = on_screen(&scene, w, h, Vec3::new(0.0, 3.75, 0.0));
    let (lx, ly) = on_screen(&scene, w, h, Vec3::new(1.0, 3.75, 0.0));
    let (shade, lit) = (bright(pixel(&sharp, w, sx, sy)), bright(pixel(&sharp, w, lx, ly)));
    assert!(lit > 150, "the ground is lit: {lit}");
    assert!(shade * 2 < lit, "the near shadow map catches the thin post's shadow: {shade} vs {lit}");
    let blurred = bright(pixel(&one, w, sx, sy));
    assert!(blurred > shade + 30, "one map for the whole place nearly loses it: {blurred} vs {shade}");
}

#[test]
fn a_big_lamp_shines_on_a_smooth_floor_as_a_soft_wide_patch() {
    let (w, h) = (256, 192);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    let floor = r.add_mesh(&shapes::plane(20.0)).unwrap();
    let mut scene = Scene { camera: Camera { eye: Vec3::new(0.0, -4.0, 1.5), target: Vec3::new(0.0, -1.0, 0.0), ..Camera::default() }, ambient: [0.0; 3], shadows: false, ..Scene::default() };
    scene.post.bloom = 0.0;
    scene.post.ao = 0.0;
    scene.post.reflections = 0.0;
    scene.post.bounce = 0.0;
    scene.objects.push(Object { mesh: floor, transform: Mat4::IDENTITY, material: Material { color: [0.05, 0.05, 0.05, 1.0], roughness: 0.12, ..Material::default() } });
    let lamp = |size: f32| PointLight { position: Vec3::new(0.0, 0.0, 1.0), color: [1.0; 3], intensity: 6.0, range: 12.0, spot: None, shadows: false, size, along: Vec3::ZERO, across: Vec3::ZERO };
    scene.lights = vec![lamp(0.0)];
    let point = r.render(&scene).unwrap();
    scene.lights = vec![lamp(1.0)];
    let big = r.render(&scene).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    save_png(&dir.join("area-light.png"), &big, w, h).unwrap();
    save_png(&dir.join("point-light.png"), &point, w, h).unwrap();
    // Where the floor mirrors the lamp toward the camera, and a hand's width to the side.
    let (cx, cy) = on_screen(&scene, w, h, Vec3::new(0.0, -1.6, 0.0));
    let (sx, sy) = on_screen(&scene, w, h, Vec3::new(0.15, -1.6, 0.0));
    let (pc, bc) = (bright(pixel(&point, w, cx, cy)), bright(pixel(&big, w, cx, cy)));
    let (ps, bs) = (bright(pixel(&point, w, sx, sy)), bright(pixel(&big, w, sx, sy)));
    assert!(pc > bc + 20, "a point lamp's shine is a sharp bright spot: {pc} vs {bc}");
    // Less peaked: the side is a bigger share of the middle with the big lamp.
    assert!((bs as f32 / bc.max(1) as f32) > (ps as f32 / pc.max(1) as f32) + 0.05, "a big lamp's spreads wider: {bs}/{bc} vs {ps}/{pc}");
}

#[test]
fn tubes_and_panels_light_along_their_length() {
    let (w, h) = (256, 192);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    let floor = r.add_mesh(&shapes::plane(20.0)).unwrap();
    // Looking straight down at a matte floor, a light 1 m above it.
    let mut scene = Scene { camera: Camera { eye: Vec3::new(0.0, -0.01, 6.0), target: Vec3::ZERO, ..Camera::default() }, ambient: [0.0; 3], shadows: false, ..Scene::default() };
    scene.post = hearth_render::Post { bloom: 0.0, ao: 0.0, reflections: 0.0, bounce: 0.0, ..hearth_render::Post::default() };
    scene.objects.push(Object { mesh: floor, transform: Mat4::IDENTITY, material: Material { color: [0.8, 0.8, 0.8, 1.0], roughness: 0.9, ..Material::default() } });
    let light = |along: Vec3, across: Vec3, z: f32| PointLight { position: Vec3::new(0.0, 0.0, z), color: [1.0; 3], intensity: 4.0, range: 12.0, spot: None, shadows: false, size: 0.0, along, across };
    scene.lights = vec![light(Vec3::ZERO, Vec3::ZERO, 1.0)];
    let ball = r.render(&scene).unwrap();
    scene.lights = vec![light(Vec3::new(1.5, 0.0, 0.0), Vec3::ZERO, 1.0)];
    let tube = r.render(&scene).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    save_png(&dir.join("tube-light.png"), &tube, w, h).unwrap();
    // 1.4 m out along the tube, against 1.4 m out across it: the tube lights its length, a bulb lights round.
    let view = scene.clone();
    let at = |img: &[u8], p: Vec3| { let (x, y) = on_screen(&view, w, h, p); bright(pixel(img, w, x, y)) };
    let (t_along, t_across) = (at(&tube, Vec3::new(1.4, 0.0, 0.0)), at(&tube, Vec3::new(0.0, 1.4, 0.0)));
    let (b_along, b_across) = (at(&ball, Vec3::new(1.4, 0.0, 0.0)), at(&ball, Vec3::new(0.0, 1.4, 0.0)));
    assert!(t_along > t_across + 20, "a tube lights along its length: {t_along} along, {t_across} across");
    assert!(b_along.abs_diff(b_across) < 12, "a bulb lights the same all round: {b_along}, {b_across}");
    // A panel facing down lights the floor below it; raised above a floor-level camera view it only lights its front.
    scene.lights = vec![light(Vec3::new(0.8, 0.0, 0.0), Vec3::new(0.0, 0.8, 0.0), 1.0)];
    let panel = r.render(&scene).unwrap();
    save_png(&dir.join("panel-light.png"), &panel, w, h).unwrap();
    assert!(at(&panel, Vec3::new(0.7, 0.7, 0.0)) > at(&ball, Vec3::new(0.7, 0.7, 0.0)), "a panel lights its whole square below it");
    // Turned to face up (across x along points down... the other way), the floor below is behind it: dark.
    scene.lights = vec![light(Vec3::new(0.0, 0.8, 0.0), Vec3::new(0.8, 0.0, 0.0), 1.0)];
    let backwards = r.render(&scene).unwrap();
    assert!(at(&backwards, Vec3::ZERO) + 30 < at(&panel, Vec3::ZERO), "a panel's back doesn't light: {} vs {}", at(&backwards, Vec3::ZERO), at(&panel, Vec3::ZERO));
}

#[test]
fn the_graphics_card_times_its_frame() {
    let mut r = match Renderer::headless(128, 96) {
        Ok(r) => r,
        Err(e) if std::env::var_os("HEARTH_NEED_GPU").is_none() => {
            eprintln!("skipped: {e}");
            return;
        }
        Err(e) => panic!("{e}"),
    };
    let floor = r.add_mesh(&shapes::plane(12.0)).unwrap();
    let mut scene = Scene { camera: Camera { eye: Vec3::new(0.0, -5.0, 2.0), target: Vec3::ZERO, ..Camera::default() }, ..Scene::default() };
    scene.objects.push(Object { mesh: floor, transform: Mat4::IDENTITY, material: Material::default() });
    if !r.gpu_timed() {
        println!("::notice title=GPU timings::{} can't time inside a frame: no timings (as it should be)", r.adapter_name);
        r.draw_offscreen(&scene).unwrap();
        assert!(r.gpu_times().is_empty());
        return;
    }
    // Read back a frame or two later, never waited for: a few frames bring them.
    for _ in 0..20 {
        r.draw_offscreen(&scene).unwrap();
        if !r.gpu_times().is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let t = r.gpu_times();
    println!("::notice title=GPU timings::{}: {t:?}", r.adapter_name);
    let names: Vec<&str> = t.iter().map(|p| p.0).collect();
    assert_eq!(names.first(), Some(&"shadows"), "{names:?}");
    assert_eq!(names.last(), Some(&"finishing (bloom, lens, colour)"));
    assert!(t.iter().all(|p| p.1 >= 0.0 && p.1 < 10_000.0), "{t:?}");
}

#[test]
fn wireframe_draws_the_edges_where_the_card_can() {
    let (w, h) = (160, 120);
    let Ok(mut r) = Renderer::headless(w, h) else { return };
    let block = r.add_mesh(&shapes::sphere(8, 12)).unwrap();
    let mut scene = Scene { camera: Camera { eye: Vec3::new(0.0, -4.0, 0.0), target: Vec3::ZERO, ..Camera::default() }, ambient: [0.6; 3], clear: [0.0, 0.0, 0.0, 1.0], ..Scene::default() };
    scene.objects.push(Object { mesh: block, transform: Mat4::IDENTITY, material: Material { color: [0.9, 0.9, 0.9, 1.0], ..Material::default() } });
    let solid = r.render(&scene).unwrap();
    scene.wireframe = true;
    let wire = r.render(&scene).unwrap();
    let lit = |img: &[u8]| img.chunks(4).filter(|p| bright([p[0], p[1], p[2], p[3]]) > 60).count();
    if r.can_wireframe() {
        save_png(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/wireframe.png"), &wire, w, h).unwrap();
        assert!(lit(&wire) < lit(&solid) * 3 / 4, "only the edges are drawn: {} of {}", lit(&wire), lit(&solid));
    } else {
        assert_eq!(lit(&wire), lit(&solid), "cards that can't draw wireframes draw as usual");
    }
}

#[test]
fn the_picture_is_copied_for_split_views_only_at_its_size() {
    let (w, h) = (96, 64);
    let Ok(mut r) = Renderer::headless(w, h) else { return };
    let scene = Scene { clear: [1.0, 0.0, 0.0, 1.0], ..Scene::default() };
    r.draw_offscreen(&scene).unwrap();
    let copy = r.picture_copy_target(w, h);
    assert!(r.copy_picture_to(&copy));
    assert_eq!(r.read_rgba(&copy).unwrap(), r.read_rgba(r.picture()).unwrap(), "the split view shows what was drawn");
    let wrong = r.picture_copy_target(w / 2, h);
    assert!(!r.copy_picture_to(&wrong), "a copy target of another size is left alone (no graphics error)");
}

#[test]
fn wear_yellows_dampens_and_fades_round_stains() {
    let (w, h) = (96, 96);
    let Ok(mut r) = Renderer::headless(w, h) else { return };
    let floor = r.add_mesh(&shapes::plane(10.0)).unwrap();
    let base = Material { color: [0.8, 0.3, 0.3, 1.0], roughness: 0.9, ..Material::default() };
    let mut draw = |m: Material, stain: bool| {
        let mut scene = Scene { camera: Camera { eye: Vec3::new(0.0, -0.01, 8.0), target: Vec3::ZERO, fov: 60.0, ..Camera::default() }, ambient: [0.9; 3], ..Scene::default() };
        scene.objects.push(Object { mesh: floor, transform: Mat4::IDENTITY, material: m });
        if stain {
            // An invisible stain in the middle: only the fading shows.
            scene.decals.push(Decal { transform: Mat4::from_scale(Vec3::splat(2.0)), color: [0.0, 0.0, 0.0, 0.0], texture: None, shape: DecalShape::Stain, seed: 1.0, paint: false, shine: 0.0, max_angle: 180.0, bump: 0.0 });
        }
        r.render(&scene).unwrap()
    };
    let mean = |img: &[u8], x0: usize, x1: usize| {
        let mut s = [0.0f32; 3];
        let mut n = 0.0;
        for y in x0..x1 {
            for x in x0..x1 {
                let k = (y * 96 + x) * 4;
                for c in 0..3 {
                    s[c] += img[k + c] as f32;
                }
                n += 1.0;
            }
        }
        s.map(|v| v / n)
    };
    let plain = draw(base, false);
    let yellow = draw(Material { yellowing: 1.0, ..base }, false);
    let (p, y) = (mean(&plain, 20, 76), mean(&yellow, 20, 76));
    assert!(y[2] < p[2] * 0.85 && y[0] > p[0] * 0.9, "yellowing takes blue out: {p:?} to {y:?}");
    let damp = draw(Material { damp: 0.6, ..base }, false);
    let d = mean(&damp, 20, 76);
    assert!(d[0] < p[0] - 3.0, "damp patches darken: {p:?} to {d:?}");
    let faded = draw(Material { fade_under_stains: true, ..base }, true);
    let kept = draw(base, true);
    let (f, k) = (mean(&faded, 42, 54), mean(&kept, 42, 54));
    let sat = |c: [f32; 3]| c[0] - c[2];
    assert!(sat(f) < sat(k) - 5.0, "paler round the stain: {k:?} to {f:?}");
    save_png(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/wear.png"), &damp, w, h).unwrap();
}

#[test]
fn gpu_particles_rise_fall_and_stop_on_the_ground_and_the_water() {
    use hearth_render::{GpuCollide, GpuEmitter};
    let (w, h) = (256, 192);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    // Looking along +Y from the side, level with the ground (z = 0), against black.
    let base = Scene { camera: Camera { eye: Vec3::new(0.0, -8.0, 0.0), target: Vec3::new(0.0, 0.0, 0.0), up: Vec3::Z, ..Camera::default() }, ambient: [1.0; 3], shadows: false, ..Scene::default() };
    let mut base = base;
    base.post = hearth_render::Post { bloom: 0.0, ao: 0.0, reflections: 0.0, bounce: 0.0, ..hearth_render::Post::default() };
    let run = |r: &mut Renderer, em: GpuEmitter, frames: u32| -> Vec<u8> {
        let mut scene = base.clone();
        let mut img = Vec::new();
        for f in 0..frames {
            scene.time = f as f32 / 30.0;
            scene.gpu_particles = vec![em];
            img = r.render(&scene).unwrap();
        }
        img
    };
    let white = |a: f32| [1.0, 1.0, 1.0, a];
    let at = |img: &[u8], p: Vec3| { let (x, y) = on_screen(&base, w, h, p); (-2..=2).flat_map(|dx| (-2..=2).map(move |dy| (dx, dy))).map(|(dx, dy)| bright(pixel(img, w, (x as i32 + dx).clamp(0, w as i32 - 1) as u32, (y as i32 + dy).clamp(0, h as i32 - 1) as u32))).max().unwrap_or(0) };
    let band = |img: &[u8], z0: f32, z1: f32| -> u32 {
        let (_, ya) = on_screen(&base, w, h, Vec3::new(0.0, 0.0, z1));
        let (_, yb) = on_screen(&base, w, h, Vec3::new(0.0, 0.0, z0));
        (ya.min(yb)..ya.max(yb)).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| bright(pixel(img, w, x, y))).sum()
    };
    // Steam rises: after two seconds the column is above the emitter, not below.
    let steam = GpuEmitter { id: 1, position: Vec3::new(0.0, 0.0, -1.5), direction: Vec3::Z, color_start: white(0.8), color_end: white(0.4), lit: false, soft: 0.0, wind: 0.0, collide: GpuCollide { screen: false, ..GpuCollide::default() }, ..GpuEmitter::steam() };
    let img = run(&mut r, steam, 60);
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    save_png(&dir.join("gpu-steam.png"), &img, w, h).unwrap();
    assert!(band(&img, -1.4, 1.0) > 2 * band(&img, -2.8, -1.6) + 1000, "steam rises: above {} below {}", band(&img, -1.4, 1.0), band(&img, -2.8, -1.6));
    // Spray thrown up falls back. With a ground plane at z = 0 none get below it; without, they fall through.
    let spray = |floor: Option<f32>| GpuEmitter { id: 2, position: Vec3::new(0.0, 0.0, 0.5), direction: Vec3::Z, speed: [2.0, 3.0], spread: 30.0, rate: 3000.0, lifetime: [3.0, 3.0], size: [0.12, 0.12], color_start: white(1.0), color_end: white(1.0), lit: false, soft: 0.0, wind: 0.0, drag: 0.0, collide: GpuCollide { screen: false, floor, water: None, bounce: 0.0, end_on_hit: false, end_on_water: false }, ..GpuEmitter::spray() };
    let through = run(&mut r, spray(None), 75);
    let stopped = run(&mut r, spray(Some(0.0)), 75);
    save_png(&dir.join("gpu-spray-floor.png"), &stopped, w, h).unwrap();
    let (below_through, below_stopped) = (band(&through, -3.0, -0.3), band(&stopped, -3.0, -0.3));
    assert!(below_through > 5000, "without a ground they fall through: {below_through}");
    assert!(below_stopped * 10 < below_through, "the ground stops them: {below_stopped} below vs {below_through} falling through");
    assert!(band(&stopped, -0.15, 0.2) > 3000, "they lie on the ground: {}", band(&stopped, -0.15, 0.2));
    // On water they end: nothing left lying on it.
    let water = GpuEmitter { collide: GpuCollide { screen: false, floor: None, water: Some(0.0), bounce: 0.0, end_on_hit: false, end_on_water: true }, ..spray(None) };
    let gone = run(&mut r, GpuEmitter { id: 3, ..water }, 75);
    assert!(band(&gone, -3.0, -0.3) * 10 < below_through, "the water takes them");
    assert!(band(&gone, -0.15, 0.2) < band(&stopped, -0.15, 0.2), "nothing piles up on the water: {} vs {} on the ground", band(&gone, -0.15, 0.2), band(&stopped, -0.15, 0.2));
    // Glowing sparks light up black; covering smoke at full alpha shows.
    let sparks = GpuEmitter { id: 4, position: Vec3::ZERO, collide: GpuCollide { screen: false, ..GpuCollide::default() }, ..GpuEmitter::sparks() };
    let lit = run(&mut r, sparks, 10);
    assert!(at(&lit, Vec3::new(0.0, 0.0, 0.6)) > 40 || band(&lit, 0.0, 2.0) > 2000, "sparks glow");
}

#[test]
fn gpu_particles_bounce_off_what_is_on_screen() {
    use hearth_render::{GpuCollide, GpuEmitter};
    let (w, h) = (256, 192);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    // A real floor (a mesh, no plane given): spray falling onto it stays on top, seen from above at an angle.
    let floor = r.add_mesh(&shapes::plane(20.0)).unwrap();
    let mut scene = Scene { camera: Camera { eye: Vec3::new(0.0, -6.0, 3.0), target: Vec3::ZERO, up: Vec3::Z, ..Camera::default() }, ambient: [0.05; 3], shadows: false, ..Scene::default() };
    scene.post = hearth_render::Post { bloom: 0.0, ao: 0.0, reflections: 0.0, bounce: 0.0, ..hearth_render::Post::default() };
    scene.objects.push(Object { mesh: floor, transform: Mat4::IDENTITY, material: Material { color: [0.05, 0.05, 0.05, 1.0], roughness: 1.0, ..Material::default() } });
    let em = GpuEmitter { id: 7, position: Vec3::new(0.0, 0.0, 1.5), direction: -Vec3::Z, speed: [0.5, 1.0], spread: 10.0, rate: 2000.0, lifetime: [4.0, 4.0], size: [0.08, 0.08], color_start: [1.0, 1.0, 1.0, 1.0], color_end: [1.0, 1.0, 1.0, 1.0], lit: false, soft: 0.0, wind: 0.0, drag: 0.0, collide: GpuCollide { screen: true, floor: None, water: None, bounce: 0.0, end_on_hit: false, end_on_water: false }, ..GpuEmitter::spray() };
    let mut img = Vec::new();
    for f in 0..60 {
        scene.time = f as f32 / 30.0;
        scene.gpu_particles = vec![em];
        img = r.render(&scene).unwrap();
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    save_png(&dir.join("gpu-spray-on-floor.png"), &img, w, h).unwrap();
    // Where they landed (straight below the emitter) is bright: they stayed on the floor, not hidden under it.
    let (x, y) = on_screen(&scene, w, h, Vec3::ZERO);
    let near: u32 = (-6..=6).flat_map(|dx| (-6..=6).map(move |dy| (dx, dy))).map(|(dx, dy)| bright(pixel(&img, w, (x as i32 + dx) as u32, (y as i32 + dy) as u32))).max().unwrap();
    assert!(near > 150, "they lie on the floor where they landed: {near}");
    // Removing the emitter lets its particles go.
    scene.gpu_particles.clear();
    let clear = r.render(&scene).unwrap();
    let after: u32 = (-6..=6).flat_map(|dx| (-6..=6).map(move |dy| (dx, dy))).map(|(dx, dy)| bright(pixel(&clear, w, (x as i32 + dx) as u32, (y as i32 + dy) as u32))).max().unwrap();
    assert!(after < 60, "an emitter left out is let go: {after}");
}

#[test]
fn game_compute_shaders_run_every_frame_and_their_result_is_a_texture() {
    use hearth_render::{compute, ComputeRun};
    let (w, h) = (128, 128);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    // A mistake in the game's shader is said, not a crash.
    let bad = r.add_compute("@compute @workgroup_size(8, 8) fn step(@builtin(global_invocation_id) id: vec3<u32>) { nope(); }", 64, 64);
    assert!(bad.as_ref().err().is_some_and(|e| e.contains("mistake")), "{bad:?}");
    assert!(r.add_compute("fn main() {}", 64, 64).is_err(), "no step: said");
    // Waves pushed by a moving "train", then a normal map from them, shown unlit on a floor seen from above.
    let (waves, waves_tex) = r.add_compute(compute::WAVES, 128, 128).unwrap();
    let (normals, normals_tex) = r.add_compute(compute::NORMALS, 128, 128).unwrap();
    let floor = r.add_mesh(&shapes::plane(10.0)).unwrap();
    let mut scene = Scene { camera: Camera { eye: Vec3::new(0.0, -0.01, 8.0), target: Vec3::ZERO, ..Camera::default() }, ambient: [0.0; 3], shadows: false, ..Scene::default() };
    scene.post = hearth_render::Post { bloom: 0.0, ao: 0.0, reflections: 0.0, bounce: 0.0, ..hearth_render::Post::default() };
    scene.objects.push(Object { mesh: floor, transform: Mat4::IDENTITY, material: Material { color: [1.0, 1.0, 1.0, 1.0], roughness: 1.0, emissive: [1.0, 1.0, 1.0], emissive_map: Some(normals_tex), ..Material::default() } });
    let spread = |img: &[u8]| -> u32 {
        let v: Vec<u32> = (16..112).step_by(4).flat_map(|y| (16..112).step_by(4).map(move |x| (x, y))).map(|(x, y)| bright(pixel(img, w, x, y))).collect();
        v.iter().max().unwrap() - v.iter().min().unwrap()
    };
    let mut still = Vec::new();
    let mut moved = Vec::new();
    for f in 0..80u32 {
        scene.time = f as f32 / 60.0;
        // nothing pushing for the first 20 frames: calm, one flat colour
        let push = if f < 20 { vec![0.3, 0.02, 0.0, 0.0] } else { vec![0.3, 0.02, 0.0, 1.0, 0.2 + 0.006 * f as f32, 0.5, 0.06, 0.4] };
        scene.compute = vec![ComputeRun { id: waves, params: push, input: None }, ComputeRun { id: normals, params: vec![40.0, 0.0], input: Some(waves_tex) }];
        let img = r.render(&scene).unwrap();
        if f == 19 {
            still = img;
        } else if f == 79 {
            moved = img;
        }
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    save_png(&dir.join("compute-wake.png"), &moved, w, h).unwrap();
    assert!(spread(&still) < 12, "calm water: flat ({})", spread(&still));
    assert!(spread(&moved) > 40, "a wake behind the pusher ({})", spread(&moved));
    // Let go: the texture goes too, and the scene still draws.
    r.remove_compute(waves);
    scene.compute.retain(|c| c.id != waves);
    r.render(&scene).unwrap();
}

#[test]
fn a_lost_graphics_device_comes_back_with_everything_on_it() {
    // Iron Horizon: a driver reset or a card that fell over comes back on the next frame, not a black screen.
    let (w, h) = (96, 72);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    let floor = r.add_mesh(&shapes::plane(10.0)).unwrap();
    let checker: Vec<u8> = (0..16 * 16).flat_map(|i| if (i / 16 + i % 16) % 2 == 0 { [230, 40, 40, 255] } else { [40, 40, 230, 255] }).collect();
    let tex = r.add_texture(&checker, 16, 16).unwrap();
    let mut scene = Scene { camera: Camera { eye: Vec3::new(0.0, -0.01, 6.0), target: Vec3::ZERO, ..Camera::default() }, ambient: [1.0; 3], shadows: false, ..Scene::default() };
    scene.post = hearth_render::Post { bloom: 0.0, ao: 0.0, reflections: 0.0, bounce: 0.0, ..hearth_render::Post::default() };
    scene.objects.push(Object { mesh: floor, transform: Mat4::IDENTITY, material: Material { color: [1.0; 4], roughness: 1.0, texture: Some(tex), ..Material::default() } });
    let before = r.render(&scene).unwrap();
    assert!(r.lost().is_none());
    r.simulate_device_loss();
    assert!(r.lost().is_some(), "the loss is seen");
    let after = r.render(&scene).expect("the next frame makes the device again");
    assert_eq!(r.recoveries, 1);
    assert!(r.lost().is_none(), "a new device: not lost");
    let diff: u64 = before.iter().zip(&after).map(|(a, b)| a.abs_diff(*b) as u64).sum::<u64>() / before.len() as u64;
    assert!(diff <= 2, "the same picture after: the floor and its texture were put back ({diff})");
    // New things get new ids (none taken by what was put back).
    let more = r.add_mesh(&shapes::cube()).unwrap();
    assert_ne!(more, floor);
    scene.objects.push(Object { mesh: more, transform: Mat4::from_translation(Vec3::new(0.0, 0.0, 0.5)), material: Material::default() });
    r.render(&scene).unwrap();
}

#[test]
fn water_shows_the_bottom_fading_with_depth_reflects_and_foams_in_the_shallows() {
    use hearth_render::Water;
    let (w, h) = (192, 144);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    let floor = r.add_mesh(&shapes::plane(30.0)).unwrap();
    let base = |depth: f32| {
        let mut scene = Scene { camera: Camera { eye: Vec3::new(0.0, -6.0, 5.0), target: Vec3::new(0.0, 0.0, 0.0), up: Vec3::Z, ..Camera::default() }, ambient: [0.3; 3], shadows: false, ..Scene::default() };
        scene.sun = Some(Sun { direction: Vec3::new(0.3, 0.5, -1.0).normalize(), color: [1.0, 1.0, 1.0], intensity: 2.0 });
        scene.post = hearth_render::Post { bloom: 0.0, ao: 0.0, reflections: 0.0, bounce: 0.0, ..hearth_render::Post::default() };
        scene.objects.push(Object { mesh: floor, transform: Mat4::from_translation(Vec3::new(0.0, 0.0, -depth)), material: Material { color: [0.8, 0.2, 0.1, 1.0], roughness: 1.0, ..Material::default() } });
        scene
    };
    let calm = Water { size: [30.0, 30.0], ripples: 0.0, caustics: 0.0, foam: 0.0, reflections: 0.0, refraction: 0.0, roughness: 0.3, ..Water::default() };
    let mid = |img: &[u8]| -> [u32; 3] {
        let (mut s, mut n) = ([0u32; 3], 0u32);
        for y in h / 2 - 8..h / 2 + 8 {
            for x in w / 2 - 8..w / 2 + 8 {
                let p = pixel(img, w, x, y);
                s = [s[0] + p[0] as u32, s[1] + p[1] as u32, s[2] + p[2] as u32];
                n += 1;
            }
        }
        [s[0] / n, s[1] / n, s[2] / n]
    };
    let dry = r.render(&base(1.0)).unwrap();
    let mut shallow = base(0.3);
    shallow.water = vec![calm];
    let mut deep = base(5.0);
    deep.water = vec![calm];
    let (dry_c, shallow_c, deep_c) = (mid(&dry), mid(&r.render(&shallow).unwrap()), mid(&r.render(&deep).unwrap()));
    let deep_img = r.render(&deep).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    save_png(&dir.join("water-deep.png"), &deep_img, w, h).unwrap();
    // Shallow: the red floor still shows; deep: the red is gone into the water's colour.
    assert!(shallow_c[0] > shallow_c[2], "in the shallows the red bottom shows: {shallow_c:?}");
    assert!(deep_c[0] + 30 < shallow_c[0], "deeper, the red fades: shallow {shallow_c:?} deep {deep_c:?}");
    assert!(dry_c[0] > shallow_c[0], "water takes some light even in the shallows: dry {dry_c:?} shallow {shallow_c:?}");
    // Reflections: a white wall standing behind the water shows in it.
    let wall = r.add_mesh(&shapes::cube()).unwrap();
    let mut mirror = base(5.0);
    mirror.objects.push(Object { mesh: wall, transform: Mat4::from_scale_rotation_translation(Vec3::new(20.0, 0.5, 6.0), glam::Quat::IDENTITY, Vec3::new(0.0, 8.0, 3.0)), material: Material { color: [1.0, 1.0, 1.0, 1.0], emissive: [3.0, 3.0, 3.0], ..Material::default() } });
    mirror.water = vec![Water { roughness: 0.02, ..calm }];
    let plain = r.render(&mirror).unwrap();
    mirror.water = vec![Water { roughness: 0.02, reflections: 1.0, ..calm }];
    let shiny = r.render(&mirror).unwrap();
    save_png(&dir.join("water-reflection.png"), &shiny, w, h).unwrap();
    let sum = |img: &[u8], y0: u32, y1: u32| -> u64 { (y0..y1).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| bright(pixel(img, w, x, y)) as u64).sum() };
    assert!(sum(&shiny, 0, h) > sum(&plain, 0, h) + 2000, "the wall is reflected in the water: {} vs {}", sum(&shiny, 0, h), sum(&plain, 0, h));
    // Planar: a glowing roof above and ahead (off screen: the camera looks down, so it's above the picture's top,
    // where tracing across the screen can't find it) shows in the water, as a level mirror shows what's above it.
    let mut behind = base(5.0);
    behind.camera = Camera { eye: Vec3::new(0.0, 0.0, 3.0), target: Vec3::new(0.0, 4.0, 0.0), up: Vec3::Z, ..Camera::default() };
    behind.objects.push(Object { mesh: wall, transform: Mat4::from_scale_rotation_translation(Vec3::new(24.0, 19.0, 0.3), glam::Quat::IDENTITY, Vec3::new(0.0, 10.5, 7.0)), material: Material { color: [1.0, 1.0, 1.0, 1.0], emissive: [3.0, 3.0, 3.0], ..Material::default() } });
    behind.water = vec![Water { roughness: 0.02, reflections: 1.0, ..calm }];
    let traced = r.render(&behind).unwrap();
    behind.water = vec![Water { roughness: 0.02, reflections: 1.0, planar: true, ..calm }];
    let planar = r.render(&behind).unwrap();
    save_png(&dir.join("water-planar.png"), &planar, w, h).unwrap();
    assert!(hearth_render::mirror_height(&behind) == Some(0.0));
    // turned away from the water, or with only a little of it far off: no second drawing of everything
    let mut away = behind.clone();
    let c = away.water[0].center;
    away.camera.eye = c + Vec3::new(away.water[0].size[0] + 30.0, 0.0, 3.0);
    away.camera.target = away.camera.eye + Vec3::X * 10.0;
    assert!(hearth_render::mirror_height(&away).is_none());
    away.camera.target = away.camera.eye - Vec3::X * 10.0;
    assert!(hearth_render::mirror_height(&away).is_some());
    away.water[0].size = [40.0, 40.0];
    away.camera.eye = c + Vec3::new(900.0, 0.0, 3.0);
    away.camera.target = c;
    assert!(hearth_render::mirror_height(&away).is_none());
    assert!(sum(&planar, h / 2, h) > sum(&traced, h / 2, h) + 2000, "the wall behind shows in the water only with planar reflections: {} vs {}", sum(&planar, h / 2, h), sum(&traced, h / 2, h));
    // Foam along the shore: a line where a sloping beach comes up through the surface (drawn by how far it is to
    // the water's edge, so a flat shallow floor with no edge in sight has none).
    let mut beach = base(0.0);
    beach.objects[0].transform = Mat4::from_rotation_x(0.12);
    beach.water = vec![Water { foam: 1.0, ..calm }];
    let foamy = r.render(&beach).unwrap();
    save_png(&dir.join("water-foam.png"), &foamy, w, h).unwrap();
    beach.water = vec![calm];
    let bare = r.render(&beach).unwrap();
    let whites = |img: &[u8]| -> u64 { (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| { let p = pixel(img, w, x, y); p[1] as u64 + p[2] as u64 }).sum() };
    assert!(whites(&foamy) > whites(&bare) + 2000, "foam along the shore: {} vs {}", whites(&foamy), whites(&bare));
}

#[test]
fn rain_darkens_snow_lies_on_what_faces_up_and_shelter_keeps_it_off() {
    use hearth_render::Weather;
    let (w, h) = (160, 120);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    let floor = r.add_mesh(&shapes::plane(20.0)).unwrap();
    let cube = r.add_mesh(&shapes::cube()).unwrap();
    let mut scene = Scene { camera: Camera { eye: Vec3::new(0.0, -7.0, 4.0), target: Vec3::new(0.0, 0.0, 0.5), up: Vec3::Z, ..Camera::default() }, ambient: [0.6; 3], shadows: false, ..Scene::default() };
    scene.sun = Some(Sun { direction: Vec3::new(0.2, 0.6, -1.0).normalize(), color: [1.0; 3], intensity: 1.5 });
    scene.post = hearth_render::Post { bloom: 0.0, ao: 0.0, reflections: 0.0, bounce: 0.0, ..hearth_render::Post::default() };
    let soil = Material { color: [0.45, 0.32, 0.2, 1.0], roughness: 0.9, ..Material::default() };
    scene.objects.push(Object { mesh: floor, transform: Mat4::IDENTITY, material: soil });
    // A tall block: its front faces the camera (a wall), its top faces up.
    scene.objects.push(Object { mesh: cube, transform: Mat4::from_scale_rotation_translation(Vec3::new(2.0, 2.0, 3.0), glam::Quat::IDENTITY, Vec3::new(-2.5, 1.0, 1.5)), material: soil });
    // A sheltered block (under a roof).
    scene.objects.push(Object { mesh: cube, transform: Mat4::from_translation(Vec3::new(2.5, 0.0, 0.5)), material: Material { sheltered: true, ..soil } });
    let view = scene.clone();
    let at = |img: &[u8], p: Vec3| { let (x, y) = on_screen(&view, w, h, p); pixel(img, w, x, y) };
    let ground = Vec3::new(0.0, -1.5, 0.0);
    let wall = Vec3::new(-2.5, 0.0, 1.5);
    let roofed = Vec3::new(2.5, -0.5, 0.5);
    let dry = r.render(&scene).unwrap();
    scene.weather = Weather { wetness: 1.0, ..Weather::default() };
    let wet = r.render(&scene).unwrap();
    scene.weather = Weather { snow: 1.0, ..Weather::default() };
    let snow = r.render(&scene).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    save_png(&dir.join("weather-snow.png"), &snow, w, h).unwrap();
    assert!(bright(at(&wet, ground)) + 15 < bright(at(&dry, ground)), "rain darkens the ground: {:?} vs {:?}", at(&wet, ground), at(&dry, ground));
    let (g, d) = (at(&snow, ground), at(&dry, ground));
    assert!(g[2] as i32 > d[2] as i32 + 60, "snow lies white on the ground: {g:?} vs {d:?}");
    let (sw, dw) = (at(&snow, wall), at(&dry, wall));
    assert!((sw[2] as i32 - dw[2] as i32) < (g[2] as i32 - d[2] as i32) / 2, "much less on a wall: {sw:?} vs {dw:?}");
    assert_eq!(at(&snow, roofed), at(&dry, roofed), "under a roof, no snow");
}

#[test]
fn many_copies_draw_like_separate_things_and_only_the_near_ones_when_asked() {
    use hearth_render::Instanced;
    let (w, h) = (160, 120);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    let cube = r.add_mesh(&shapes::cube()).unwrap();
    // A field of 40 x 40 "trees", some behind the camera.
    let places: Vec<Mat4> = (0..40).flat_map(|i| (0..40).map(move |j| Mat4::from_scale_rotation_translation(Vec3::new(0.4, 0.4, 1.2), glam::Quat::from_rotation_z((i * 7 + j) as f32 * 0.3), Vec3::new(i as f32 * 2.0 - 40.0, j as f32 * 2.0 - 20.0, 0.6)))).collect();
    let set = r.add_instances(&places).unwrap();
    let green = Material { color: [0.2, 0.7, 0.25, 1.0], roughness: 0.8, ..Material::default() };
    let mut scene = Scene { camera: Camera { eye: Vec3::new(0.0, -15.0, 6.0), target: Vec3::new(0.0, 10.0, 0.0), up: Vec3::Z, ..Camera::default() }, ambient: [0.5; 3], shadows: false, ..Scene::default() };
    scene.sun = Some(Sun { direction: Vec3::new(0.3, 0.4, -1.0).normalize(), color: [1.0; 3], intensity: 1.5 });
    scene.post = hearth_render::Post { bloom: 0.0, ao: 0.0, reflections: 0.0, bounce: 0.0, ..hearth_render::Post::default() };
    // The same field as separate things.
    scene.objects = places.iter().map(|m| Object { mesh: cube, transform: *m, material: green }).collect();
    let separate = r.render(&scene).unwrap();
    scene.objects.clear();
    scene.instanced = vec![Instanced { mesh: cube, material: green, set, max_distance: 0.0, min_distance: 0.0, crowd: None }];
    let copies = r.render(&scene).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    save_png(&dir.join("instanced-field.png"), &copies, w, h).unwrap();
    let diff: u64 = separate.iter().zip(&copies).map(|(a, b)| a.abs_diff(*b) as u64).sum::<u64>() / separate.len() as u64;
    assert!(diff <= 2, "copies look the same as separate things: {diff}");
    let greenish = |img: &[u8]| (0..w * h).filter(|k| { let p = &img[*k as usize * 4..]; p[1] as u32 > p[0] as u32 + 30 }).count();
    assert!(greenish(&copies) > 2000, "the field shows: {}", greenish(&copies));
    // Only the near ones: fewer show.
    scene.instanced[0].max_distance = 15.0;
    let near = r.render(&scene).unwrap();
    assert!(greenish(&near) * 3 < greenish(&copies) * 2, "far ones left out: {} vs {}", greenish(&near), greenish(&copies));
    // And a far, simple mesh for the rest: the field is whole again.
    let far = r.add_mesh(&shapes::cube()).unwrap();
    scene.instanced.push(Instanced { mesh: far, material: green, set, max_distance: 0.0, min_distance: 15.0, crowd: None });
    let both = r.render(&scene).unwrap();
    assert!(greenish(&both).abs_diff(greenish(&copies)) * 20 < greenish(&copies), "near and far together make the whole field");
    // Moved, removed.
    r.update_instances(set, &places[..10]).unwrap();
    r.render(&scene).unwrap();
    assert!(r.add_instances(&vec![Mat4::IDENTITY; hearth_render::instancing::MAX_COPIES + 1]).is_err(), "too many is said");
    r.remove_instances(set);
    assert!(r.render(&scene).is_err(), "a set that's gone is said");
}

#[test]
fn stones_stand_up_close_and_a_rock_grows_out_of_the_ground() {
    use hearth_render::Ground;
    let (w, h) = (160, 120);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    // Ballast: a height map of round stones (white high) on a striped colour picture.
    let n = 64u32;
    let heights: Vec<u8> = (0..n * n).flat_map(|k| { let (x, y) = ((k % n) as f32 % 16.0 - 8.0, (k / n) as f32 % 16.0 - 8.0); let v = ((1.0 - (x * x + y * y).sqrt() / 8.0).max(0.0) * 255.0) as u8; [v, v, v, 255] }).collect();
    let stripes: Vec<u8> = (0..n * n).flat_map(|k| if (k % n / 4).is_multiple_of(2) { [220, 220, 220, 255] } else { [40, 40, 40, 255] }).collect();
    let hm = r.add_data_texture(&heights, n, n, hearth_render::DataKind::Linear).unwrap();
    let pic = r.add_texture(&stripes, n, n).unwrap();
    let floor = r.add_mesh(&shapes::plane(4.0)).unwrap();
    // Looking low across it, close.
    let mut scene = Scene { camera: Camera { eye: Vec3::new(0.0, -2.5, 0.6), target: Vec3::new(0.0, 0.0, 0.0), up: Vec3::Z, ..Camera::default() }, ambient: [1.0; 3], shadows: false, ..Scene::default() };
    scene.post = hearth_render::Post { bloom: 0.0, ao: 0.0, reflections: 0.0, bounce: 0.0, ..hearth_render::Post::default() };
    let flat = Material { color: [1.0; 4], roughness: 1.0, texture: Some(pic), ..Material::default() };
    scene.objects = vec![Object { mesh: floor, transform: Mat4::IDENTITY, material: flat }];
    let plain = r.render(&scene).unwrap();
    scene.objects[0].material = Material { height_map: Some(hm), height_scale: 0.15, ..flat };
    let deep = r.render(&scene).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    save_png(&dir.join("relief-ballast.png"), &deep, w, h).unwrap();
    let diff: u64 = plain.iter().zip(&deep).map(|(a, b)| a.abs_diff(*b) as u64).sum::<u64>() / plain.len() as u64;
    assert!(diff > 4, "the picture moves with the stones' depth: {diff}");
    // Far away it fades to flat (no swimming in the distance).
    scene.camera = Camera { eye: Vec3::new(0.0, -60.0, 15.0), target: Vec3::ZERO, up: Vec3::Z, ..Camera::default() };
    scene.objects[0].material = flat;
    let far_plain = r.render(&scene).unwrap();
    scene.objects[0].material = Material { height_map: Some(hm), height_scale: 0.15, ..flat };
    assert_eq!(r.render(&scene).unwrap(), far_plain, "60 m away: flat");
    // A grey rock on green ground: its foot turns green, its top stays grey.
    let green: Vec<u8> = [30u8, 160, 40, 255].repeat(16);
    let ground_tex = r.add_texture(&green, 4, 4).unwrap();
    let rock = r.add_mesh(&shapes::cube()).unwrap();
    let mut scene = Scene { camera: Camera { eye: Vec3::new(0.0, -6.0, 1.5), target: Vec3::new(0.0, 0.0, 1.0), up: Vec3::Z, ..Camera::default() }, ambient: [1.0; 3], shadows: false, ..Scene::default() };
    scene.post = hearth_render::Post { bloom: 0.0, ao: 0.0, reflections: 0.0, bounce: 0.0, ..hearth_render::Post::default() };
    scene.ground = Some(Ground { color: ground_tex, height: None, min: [-50.0, -50.0], size: [100.0, 100.0], heights: [0.0, 10.0] });
    let grey = Material { color: [0.5, 0.5, 0.5, 1.0], roughness: 1.0, ground_blend: 0.8, ..Material::default() };
    scene.objects = vec![Object { mesh: rock, transform: Mat4::from_scale_rotation_translation(Vec3::new(2.0, 2.0, 3.0), glam::Quat::IDENTITY, Vec3::new(0.0, 0.0, 1.5)), material: grey }];
    let img = r.render(&scene).unwrap();
    save_png(&dir.join("rock-ground-blend.png"), &img, w, h).unwrap();
    let view = scene.clone();
    let at = |p: Vec3| { let (x, y) = on_screen(&view, w, h, p); pixel(&img, w, x, y) };
    let (foot, top) = (at(Vec3::new(0.0, -1.0, 0.1)), at(Vec3::new(0.0, -1.0, 2.5)));
    assert!(foot[1] as i32 > foot[0] as i32 + 40, "its foot takes the ground's green: {foot:?}");
    assert!((top[1] as i32 - top[0] as i32).abs() < 12, "its top stays grey: {top:?}");
}

#[test]
fn grass_sways_with_the_wind_and_under_water_everything_fades_into_it() {
    use hearth_render::Water;
    let (w, h) = (160, 120);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    let cube = r.add_mesh(&shapes::cube()).unwrap();
    // A tall thin stalk standing on its foot at (0, 0, 0), seen from the side against black.
    let stalk = Mat4::from_scale_rotation_translation(Vec3::new(0.1, 0.1, 2.0), glam::Quat::IDENTITY, Vec3::new(0.0, 0.0, 1.0));
    let mut scene = Scene { camera: Camera { eye: Vec3::new(0.0, -6.0, 1.0), target: Vec3::new(0.0, 0.0, 1.0), up: Vec3::Z, ..Camera::default() }, ambient: [1.0; 3], shadows: false, ..Scene::default() };
    scene.post = hearth_render::Post { bloom: 0.0, ao: 0.0, reflections: 0.0, bounce: 0.0, ..hearth_render::Post::default() };
    let grass = Material { color: [0.3, 0.9, 0.3, 1.0], roughness: 1.0, sway: 0.5, ..Material::default() };
    // Its foot is the object's own place, so give it one: a stalk object whose transform's place is its foot.
    scene.objects = vec![Object { mesh: cube, transform: Mat4::from_translation(Vec3::ZERO) * stalk, material: grass }];
    let still = r.render(&scene).unwrap();
    scene.wind = Vec3::new(4.0, 0.0, 0.0);
    let windy = r.render(&scene).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    save_png(&dir.join("grass-wind.png"), &windy, w, h).unwrap();
    // Where the green is along the top rows: further along +x with the wind.
    let mean_x = |img: &[u8], y0: u32, y1: u32| -> f32 {
        let (mut s, mut n) = (0.0, 0.0);
        for y in y0..y1 { for x in 0..w { let p = pixel(img, w, x, y); if p[1] > 80 && p[1] as i32 > p[0] as i32 + 30 { s += x as f32; n += 1.0; } } }
        if n > 0.0 { s / n } else { -1.0 }
    };
    let view = scene.clone();
    let (_, top_y) = on_screen(&view, w, h, Vec3::new(0.0, 0.0, 1.8));
    // (a cube has corners only at its foot and top, so a point just above the foot moves only a little)
    let (_, low_y) = on_screen(&view, w, h, Vec3::new(0.0, 0.0, 0.04));
    let (still_top, windy_top) = (mean_x(&still, top_y.saturating_sub(3), top_y + 3), mean_x(&windy, top_y.saturating_sub(3), top_y + 3));
    assert!(still_top > 0.0 && windy_top > still_top + 3.0, "the top bends with the wind: {still_top} -> {windy_top}");
    let (still_low, windy_low) = (mean_x(&still, low_y.saturating_sub(1), low_y + 1), mean_x(&windy, low_y.saturating_sub(1), low_y + 1));
    assert!((windy_low - still_low).abs() < 2.0, "its foot stays put: {still_low} -> {windy_low}");
    scene.objects[0].material.sway = 0.0;
    assert_eq!(r.render(&scene).unwrap(), still, "no sway: wind changes nothing");

    // Under the water: a near white block shows, a far one is lost in the water's colour.
    let floor = r.add_mesh(&shapes::plane(200.0)).unwrap();
    let white = Material { color: [1.0; 4], emissive: [2.0; 3], ..Material::default() };
    let mut sea = Scene { camera: Camera { eye: Vec3::new(0.0, 0.0, -3.0), target: Vec3::new(0.0, 10.0, -3.0), up: Vec3::Z, ..Camera::default() }, ambient: [0.5; 3], shadows: false, ..Scene::default() };
    sea.post = scene.post;
    sea.objects = vec![
        Object { mesh: floor, transform: Mat4::from_translation(Vec3::new(0.0, 0.0, -8.0)), material: Material { color: [0.6, 0.55, 0.4, 1.0], ..Material::default() } },
        Object { mesh: cube, transform: Mat4::from_translation(Vec3::new(-1.5, 3.0, -3.0)), material: white },
        Object { mesh: cube, transform: Mat4::from_translation(Vec3::new(1.5, 40.0, -3.0)) * Mat4::from_scale(Vec3::splat(8.0)), material: white },
    ];
    let dry = r.render(&sea).unwrap();
    sea.water = vec![Water { size: [400.0, 400.0], ..Water::default() }];
    let wet = r.render(&sea).unwrap();
    save_png(&dir.join("under-water.png"), &wet, w, h).unwrap();
    let v2 = sea.clone();
    let at = |img: &[u8], p: Vec3| { let (x, y) = on_screen(&v2, w, h, p); bright(pixel(img, w, x, y)) };
    let near = Vec3::new(-1.5, 2.5, -3.0);
    let far = Vec3::new(1.5, 36.0, -3.0);
    assert!(at(&wet, near) > 120, "the near block shows under water: {}", at(&wet, near));
    assert!(at(&wet, far) + 60 < at(&dry, far), "the far one fades into the water: {} vs {} dry", at(&wet, far), at(&dry, far));
}

#[test]
fn a_material_shader_changes_the_surface_and_a_broken_one_is_said() {
    let (w, h) = (96, 72);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    assert!(r.add_material_shader("fn main() {}").is_err(), "no hearth_surface: said");
    let bad = r.add_material_shader("fn hearth_surface(s: Surface) -> Surface { return nope; }");
    assert!(bad.as_ref().err().is_some_and(|e| e.contains("mistake")), "{bad:?}");
    // Lava: glowing orange in stripes along x.
    let lava = r.add_material_shader("fn hearth_surface(s: Surface) -> Surface {\n    var o = s;\n    let k = step(0.5, fract(s.world.x * 0.5));\n    o.emissive = vec3<f32>(4.0, 1.2, 0.1) * k;\n    o.albedo = vec3<f32>(0.05, 0.05, 0.05);\n    return o;\n}").unwrap();
    let floor = r.add_mesh(&shapes::plane(8.0)).unwrap();
    let mut scene = Scene { camera: Camera { eye: Vec3::new(0.0, -0.01, 6.0), target: Vec3::ZERO, ..Camera::default() }, ambient: [0.2; 3], shadows: false, ..Scene::default() };
    scene.post = hearth_render::Post { bloom: 0.0, ao: 0.0, reflections: 0.0, bounce: 0.0, ..hearth_render::Post::default() };
    scene.objects = vec![Object { mesh: floor, transform: Mat4::IDENTITY, material: Material { color: [0.5, 0.5, 0.5, 1.0], ..Material::default() } }];
    let plain = r.render(&scene).unwrap();
    scene.objects[0].material.shader = Some(lava);
    let hot = r.render(&scene).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    save_png(&dir.join("material-shader-lava.png"), &hot, w, h).unwrap();
    let row = h / 2;
    let reds: Vec<u8> = (0..w).map(|x| pixel(&hot, w, x, row)[0]).collect();
    let (lo, hi) = (*reds.iter().min().unwrap(), *reds.iter().max().unwrap());
    assert!(hi > 200 && lo < 60, "stripes of glowing lava across the floor: {lo}..{hi}");
    assert!((0..w).all(|x| { let p = pixel(&plain, w, x, row); p[0].abs_diff(p[2]) < 10 }), "without it, plain grey");
    // A lost device brings it back.
    r.simulate_device_loss();
    let again = r.render(&scene).unwrap();
    assert_eq!(again.len(), hot.len());
    assert!((0..w).map(|x| pixel(&again, w, x, row)[0]).max().unwrap() > 200, "the material shader came back");
}


#[test]
fn a_probe_shows_a_red_roof_off_screen_in_a_shiny_floor_and_lights_the_room_with_it() {
    use hearth_render::probes::Probe;
    let (w, h) = (160, 120);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    let floor = r.add_mesh(&shapes::plane(12.0)).unwrap();
    let cube = r.add_mesh(&shapes::cube()).unwrap();
    let mut scene = Scene { camera: Camera { eye: Vec3::new(0.0, 0.0, 1.6), target: Vec3::new(0.0, 4.0, 0.0), up: Vec3::Z, ..Camera::default() }, ambient: [0.02; 3], shadows: false, ..Scene::default() };
    scene.post = hearth_render::Post { bloom: 0.0, ao: 0.0, reflections: 0.0, bounce: 0.0, ..hearth_render::Post::default() };
    scene.objects.push(Object { mesh: floor, transform: Mat4::IDENTITY, material: Material { color: [0.9, 0.9, 0.9, 1.0], metallic: 1.0, roughness: 0.05, ..Material::default() } });
    // A glowing red roof above and ahead: never on screen (above the picture's top), but a shiny floor shows it, as
    // a level mirror shows what's above it (a wall behind the camera never could be: reflections off a floor go on
    // away from the eye).
    scene.objects.push(Object { mesh: cube, transform: Mat4::from_scale_rotation_translation(Vec3::new(24.0, 19.0, 0.3), glam::Quat::IDENTITY, Vec3::new(0.0, 10.5, 6.0)), material: Material { color: [1.0, 0.1, 0.05, 1.0], emissive: [4.0, 0.3, 0.1], ..Material::default() } });
    let without = r.render(&scene).unwrap();
    scene.probes = vec![Probe { position: Vec3::new(0.0, 1.0, 1.2), radius: 10.0, version: 0 }];
    let _first = r.render(&scene).unwrap(); // photographed this frame
    let with = r.render(&scene).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    save_png(&dir.join("probe-reflection.png"), &with, w, h).unwrap();
    let red = |img: &[u8]| -> u64 { (h / 2..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| { let p = pixel(img, w, x, y); (p[0] as i64 - p[2] as i64).max(0) as u64 }).sum() };
    assert!(red(&with) > red(&without) + 3000, "the floor reflects the red roof off screen: {} vs {}", red(&with), red(&without));
    // Moving it makes it look again; taking it away takes its light away.
    scene.probes.clear();
    let gone = r.render(&scene).unwrap();
    assert!(red(&gone) < red(&with), "no probe, no red");
}

#[test]
fn big_waves_move_the_water_surface_and_floating_things_can_ask_where_it_is() {
    use hearth_render::water::{wave_at, Water};
    // The height swings by about the waves' height and the slope matches the height's change.
    let (z0, s0) = wave_at(1.0, 12.0, [1.0, 0.0], 3.0, 2.0, 1.5);
    let (z1, _) = wave_at(1.0, 12.0, [1.0, 0.0], 3.01, 2.0, 1.5);
    assert!(((z1 - z0) / 0.01 - s0[0]).abs() < 0.05, "slope matches: {} vs {}", (z1 - z0) / 0.01, s0[0]);
    let highest = (0..200).map(|k| wave_at(1.0, 12.0, [1.0, 0.0], k as f32 * 0.37, 0.0, 0.0).0).fold(f32::MIN, f32::max);
    assert!(highest > 0.4 && highest <= 1.0001, "{highest}");
    let (w, h) = (160, 120);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    let mut scene = Scene { camera: Camera { eye: Vec3::new(0.0, -14.0, 2.0), target: Vec3::new(0.0, 0.0, 0.0), up: Vec3::Z, ..Camera::default() }, ambient: [0.3; 3], shadows: false, ..Scene::default() };
    scene.sun = Some(Sun { direction: Vec3::new(0.3, 0.5, -1.0).normalize(), color: [1.0; 3], intensity: 2.0 });
    scene.post = hearth_render::Post { bloom: 0.0, ao: 0.0, reflections: 0.0, bounce: 0.0, ..hearth_render::Post::default() };
    scene.water = vec![Water { size: [40.0, 40.0], ripples: 0.0, ..Water::default() }];
    let flat = r.render(&scene).unwrap();
    scene.water = vec![Water { size: [40.0, 40.0], ripples: 0.0, waves: 1.2, wave_length: 10.0, ..Water::default() }];
    let wavy = r.render(&scene).unwrap();
    save_png(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/water-waves.png"), &wavy, w, h).unwrap();
    let differ = flat.chunks(4).zip(wavy.chunks(4)).filter(|(a, b)| (a[0] as i32 - b[0] as i32).abs() + (a[2] as i32 - b[2] as i32).abs() > 12).count();
    assert!(differ > (w * h / 20) as usize, "the waves change the surface: {differ} pixels");
}

#[test]
fn a_thing_moving_on_its_own_is_smeared_and_the_still_ones_beside_it_are_not() {
    let (w, h) = (256, 160);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    let block = r.add_mesh(&shapes::cube()).unwrap();
    let mut scene = Scene { camera: Camera { eye: Vec3::ZERO, target: Vec3::new(0.0, 1.0, 0.0), fov: 60.0, ..Camera::default() }, ambient: [0.0; 3], ..Scene::default() };
    scene.post = hearth_render::Post { bloom: 0.0, smooth_edges: false, ao: 0.0, reflections: 0.0, bounce: 0.0, motion_blur: 1.0, ..hearth_render::Post::default() };
    // Two rows of glowing stripes: the top row is a single moving thing, the bottom row stands still.
    let stripes = |dx: f32, z: f32| -> Vec<Object> {
        (-6..=6).filter(|k| k % 2 == 0).map(|k| Object { mesh: block, transform: Mat4::from_scale_rotation_translation(Vec3::new(0.5, 0.2, 1.5), glam::Quat::IDENTITY, Vec3::new(k as f32 * 0.5 + dx, 10.0, z)), material: Material { color: [0.0, 0.0, 0.0, 1.0], emissive: [1.5; 3], ..Material::default() } }).collect()
    };
    let (top, bottom) = (h / 2 - 25, h / 2 + 25);
    scene.objects = [stripes(0.0, 1.5), stripes(0.0, -1.5)].concat();
    let _ = r.render(&scene).unwrap();
    let still = r.render(&scene).unwrap();
    // moved a stripe and a half since last frame: the smear spans more than a stripe and its gap
    scene.objects = [stripes(1.5, 1.5), stripes(0.0, -1.5)].concat();
    let moving = r.render(&scene).unwrap();
    save_png(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/motion-blur-objects.png"), &moving, w, h).unwrap();
    // the moving row's pixels say how far they moved; the still row's say nothing
    let vel = r.velocity_picture().expect("the velocity picture");
    let fastest = |y: u32| (10..w - 10).map(|x| vel[(y * w + x) as usize][0].abs()).fold(0.0f32, f32::max);
    println!("::notice title=per-object motion::top row moved {:.4}, bottom row {:.4} (picture widths)", fastest(top), fastest(bottom));
    assert!(fastest(top) > 0.005, "the moving stripes' pixels know they moved: {}", fastest(top));
    assert!(fastest(bottom) < 0.001, "the still ones' don't: {}", fastest(bottom));
    let (t0, t1) = (row_contrast(&still, w, top, 10, w - 10), row_contrast(&moving, w, top, 10, w - 10));
    let (b0, b1) = (row_contrast(&still, w, bottom, 10, w - 10), row_contrast(&moving, w, bottom, 10, w - 10));
    assert!(t1 * 10 < t0 * 8, "the moving stripes smear: {t0} to {t1}");
    assert!(b1 * 10 > b0 * 9, "the still ones beside them don't: {b0} to {b1}");
}

#[test]
fn skin_glows_red_past_the_shadows_edge_a_clear_coat_adds_a_sharp_shine_and_glass_reflects_at_a_glance() {
    use hearth_render::MaterialKind;
    let (w, h) = (128, 128);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    let ball = r.add_mesh(&shapes::sphere(32, 48)).unwrap();
    let mut scene = Scene { camera: Camera { eye: Vec3::new(0.0, -3.0, 0.0), target: Vec3::ZERO, ..Camera::default() }, ambient: [0.0; 3], shadows: false, ..Scene::default() };
    scene.post = hearth_render::Post { bloom: 0.0, ao: 0.0, reflections: 0.0, bounce: 0.0, ..hearth_render::Post::default() };
    // lit from the right: the left half is in shadow
    scene.sun = Some(Sun { direction: Vec3::new(-1.0, 0.0, 0.0), color: [1.0; 3], intensity: 3.0 });
    let with = |scene: &mut Scene, m: Material| {
        scene.objects = vec![Object { mesh: ball, transform: Mat4::IDENTITY, material: m }];
    };
    let pale = Material { color: [0.8, 0.65, 0.55, 1.0], roughness: 0.6, ..Material::default() };
    with(&mut scene, pale);
    let plain = r.render(&scene).unwrap();
    with(&mut scene, Material { kind: MaterialKind::Skin, ..pale });
    let skin = r.render(&scene).unwrap();
    save_png(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/material-skin.png"), &skin, w, h).unwrap();
    // just past the edge of the light (a little left of the middle): skin is lit, and reddish
    let p = |img: &[u8]| pixel(img, w, w / 2 - 6, h / 2);
    assert!(p(&skin)[0] as i32 > p(&plain)[0] as i32 + 8, "skin soaks the light past the edge: {:?} vs {:?}", p(&skin), p(&plain));
    assert!(p(&skin)[0] > p(&skin)[2], "and comes out reddened: {:?}", p(&skin));
    // a clear coat: a brighter, tighter shine on a rough ball
    let rough = Material { color: [0.2, 0.3, 0.6, 1.0], roughness: 0.9, ..Material::default() };
    with(&mut scene, rough);
    let dull = r.render(&scene).unwrap();
    with(&mut scene, Material { kind: MaterialKind::Enhanced, clear_coat: 1.0, ..rough });
    let coated = r.render(&scene).unwrap();
    let peak = |img: &[u8]| img.chunks(4).map(|c| bright([c[0], c[1], c[2], 255])).max().unwrap();
    assert!(peak(&coated) > peak(&dull) + 20, "the coat shines: {} vs {}", peak(&dull), peak(&coated));
    // the eye and hair draw without trouble
    with(&mut scene, Material { kind: MaterialKind::Eye, clear_coat: 1.0, ..pale });
    let _ = r.render(&scene).unwrap();
    with(&mut scene, Material { kind: MaterialKind::Hair, ..pale });
    let _ = r.render(&scene).unwrap();
    assert_eq!(MaterialKind::from_name("glass"), MaterialKind::Glass);
    assert_eq!(MaterialKind::from_name("nonsense"), MaterialKind::Standard);
}

#[test]
fn frames_are_shared_out_between_the_graphics_cards_and_look_the_same_on_each() {
    use hearth_render::afr::Afr;
    let Ok(mut afr) = Afr::new(96, 64) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    println!("::notice::graphics cards for AFR: {:?}", afr.names());
    let cube = afr.add_mesh(&shapes::cube()).unwrap();
    let mut scene = Scene { camera: Camera { eye: Vec3::new(0.0, -4.0, 1.0), target: Vec3::ZERO, ..Camera::default() }, ambient: [0.3; 3], ..Scene::default() };
    scene.post = hearth_render::Post { bloom: 0.0, smooth_edges: false, ao: 0.0, reflections: 0.0, bounce: 0.0, ..hearth_render::Post::default() };
    scene.objects.push(Object { mesh: cube, transform: Mat4::IDENTITY, material: Material { color: [0.8, 0.2, 0.1, 1.0], ..Material::default() } });
    let n = afr.cards.len();
    let mut drew = Vec::new();
    let mut pictures = Vec::new();
    for _ in 0..4 {
        let (img, k) = afr.render(&scene).unwrap();
        drew.push(k);
        pictures.push(img);
    }
    assert_eq!(drew, (0..4).map(|f| f % n).collect::<Vec<_>>(), "in turn");
    // the same scene looks the same whichever card drew it (within a little rounding)
    let diff: u64 = pictures[2].iter().zip(&pictures[3]).map(|(a, b)| (*a as i32 - *b as i32).unsigned_abs() as u64).sum();
    assert!(diff < (96 * 64 * 4 * 12) as u64, "{diff}");
}

#[test]
fn a_huge_ground_picture_streams_in_pages_sharp_near_the_camera() {
    use hearth_render::vt::{PageSource, VtArea, PAGE};
    // Every size of the ground its own colour (red the sharpest, then green, blue, yellow...), so the picture shows
    // which size each place got.
    struct Sizes;
    impl PageSource for Sizes {
        fn pages(&self) -> u32 {
            64
        }
        fn page(&self, mip: u32, _x: u32, _y: u32) -> Option<Vec<u8>> {
            let c = [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255], [255, 255, 0, 255], [255, 0, 255, 255], [0, 255, 255, 255], [128, 128, 128, 255]][mip.min(6) as usize];
            Some((0..PAGE * PAGE).flat_map(|_| c).collect())
        }
    }
    let (w, h) = (160, 120);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    r.set_virtual_texture(std::sync::Arc::new(Sizes), VtArea { min: glam::Vec2::splat(-512.0), size: glam::Vec2::splat(1024.0) });
    let ground = r.add_mesh(&shapes::plane(1000.0)).unwrap();
    let mut scene = Scene { camera: Camera { eye: Vec3::new(0.0, 0.0, 1.0), target: Vec3::new(0.0, 6.0, 0.0), up: Vec3::Z, far: 2000.0, ..Camera::default() }, ambient: [1.0; 3], shadows: false, ..Scene::default() };
    scene.post = hearth_render::Post { bloom: 0.0, ao: 0.0, reflections: 0.0, bounce: 0.0, ..hearth_render::Post::default() };
    scene.objects.push(Object { mesh: ground, transform: Mat4::IDENTITY, material: Material { color: [1.0; 4], roughness: 1.0, virtual_texture: true, ..Material::default() } });
    let mut img = Vec::new();
    for _ in 0..120 {
        img = r.render(&scene).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    save_png(&dir.join("virtual-texture.png"), &img, w, h).unwrap();
    assert!(r.virtual_texture_pages().unwrap() > 3, "pages came onto the card: {:?}", r.virtual_texture_pages());
    // Near the camera (the bottom of the picture): the sharp sizes (red or green), not the blurriest grey.
    let near = pixel(&img, w, w / 2, h - 6);
    assert!(near[0].max(near[1]) > 150 && near[2] < 120 && !(near[0].abs_diff(near[1]) < 20 && near[0] < 160), "sharp pages up close: {near:?}");
    // Far off (toward the horizon) it's a blurrier size than up close somewhere. (The size is picked by a pixel's
    // area, not its longest side, so ground seen at a low angle stays sharp further off: the change shows only
    // close under the horizon.)
    // (the camera looks a little down, so the horizon is well above the picture's middle: start from it)
    let top = (0..h).find(|&y| { let p = pixel(&img, w, w / 2, y); p[0] as u32 + p[1] as u32 + p[2] as u32 > 30 }).unwrap_or(h / 2);
    let far: Vec<[u8; 4]> = (top..top + 8).map(|y| pixel(&img, w, w / 2, y)).collect();
    assert!(far.iter().any(|p| *p != near), "a different size far off: near {near:?} far {far:?}");
    // Without it, the plain colour.
    r.clear_virtual_texture();
    let plain = r.render(&scene).unwrap();
    let p = pixel(&plain, w, w / 2, h - 6);
    assert!(p[0].abs_diff(p[2]) < 12, "plain grey-white without it: {p:?}");
}

#[test]
fn a_displaced_surface_really_moves_up_close_on_a_finer_mesh() {
    let (w, h) = (160, 120);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    // A height map that's low everywhere: displaced, the whole floor sinks by its depth (half a metre).
    let low = r.add_texture(&[0, 0, 0, 255], 1, 1).unwrap();
    let floor = r.add_mesh(&shapes::plane(4.0)).unwrap();
    let mut scene = Scene { camera: Camera { eye: Vec3::new(0.0, -3.0, 1.0), target: Vec3::ZERO, up: Vec3::Z, ..Camera::default() }, ambient: [0.6; 3], shadows: false, ..Scene::default() };
    scene.post = hearth_render::Post { bloom: 0.0, ao: 0.0, reflections: 0.0, bounce: 0.0, ..hearth_render::Post::default() };
    let mat = Material { color: [0.8, 0.8, 0.8, 1.0], height_map: Some(low), height_scale: 0.5, ..Material::default() };
    scene.objects.push(Object { mesh: floor, transform: Mat4::IDENTITY, material: mat });
    let lit = |img: &[u8]| (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).filter(|&(x, y)| pixel(img, w, x, y)[0] > 40).count();
    let flat = r.render(&scene).unwrap();
    assert_eq!(r.fine_meshes(), 0, "no finer mesh without displace");
    scene.objects[0].material.displace = true;
    let sunk = r.render(&scene).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    save_png(&dir.join("displaced.png"), &sunk, w, h).unwrap();
    assert_eq!(r.fine_meshes(), 1, "its finer mesh was made");
    assert!(lit(&sunk) * 100 < lit(&flat) * 97, "sunk half a metre, farther off, it covers less of the picture: {} vs {}", lit(&sunk), lit(&flat));
    // Far away it's drawn as it is (no finer mesh used; the same as without displace).
    scene.camera = Camera { eye: Vec3::new(0.0, -60.0, 20.0), target: Vec3::ZERO, up: Vec3::Z, ..Camera::default() };
    let far_on = r.render(&scene).unwrap();
    scene.objects[0].material.displace = false;
    let far_off = r.render(&scene).unwrap();
    assert_eq!(lit(&far_on), lit(&far_off), "far off, displacement waits for the camera to come close");
    // Subdividing: 16 triangles for each, and every corner still on the plane.
    let m = shapes::subdivide(&shapes::plane(4.0), 2);
    assert_eq!(m.indices.len(), shapes::plane(4.0).indices.len() * 16);
    assert!(m.vertices.iter().all(|v| v.pos[2].abs() < 1e-6));
}

#[test]
fn ray_traced_lamp_shadows_darken_what_a_wall_hides_from_a_lamp() {
    let (w, h) = (256, 192);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    if !r.ray_tracing() {
        println!("no ray tracing here: {}", r.ray_tracing_note);
        return;
    }
    let floor = r.add_mesh(&shapes::plane(12.0)).unwrap();
    let wall = r.add_mesh(&shapes::cube()).unwrap();
    let mut scene = Scene { camera: Camera { eye: Vec3::new(0.0, -8.0, 6.0), target: Vec3::ZERO, ..Camera::default() }, ambient: [0.02; 3], ..Scene::default() };
    scene.post = hearth_render::Post { bloom: 0.0, ao: 0.0, reflections: 0.0, bounce: 0.0, ..hearth_render::Post::default() };
    scene.objects.push(Object { mesh: floor, transform: Mat4::IDENTITY, material: Material { color: [0.8, 0.8, 0.8, 1.0], roughness: 0.9, ..Material::default() } });
    // a wall between the lamp (left) and the floor's right half
    scene.objects.push(Object { mesh: wall, transform: Mat4::from_scale_rotation_translation(Vec3::new(0.2, 6.0, 2.0), glam::Quat::IDENTITY, Vec3::new(0.0, 0.0, 1.0)), material: Material::default() });
    // a lamp that casts shadows (only those are traced)
    scene.lights.push(PointLight { position: Vec3::new(-2.5, 0.0, 1.0), color: [1.0; 3], intensity: 40.0, range: 20.0, spot: None, shadows: true, size: 0.0, along: Vec3::ZERO, across: Vec3::ZERO });
    let side = |img: &[u8]| -> u64 { (h / 2 - 10..h / 2 + 10).flat_map(|y| (w * 3 / 4..w * 3 / 4 + 20).map(move |x| (x, y))).map(|(x, y)| pixel(img, w, x, y)[0] as u64).sum() };
    scene.ray_tracing = false;
    scene.shadows = false;
    let open = r.render(&scene).unwrap();
    scene.ray_tracing = true;
    scene.shadows = true;
    let traced = r.render(&scene).unwrap();
    // with its shadows off, the rays leave it alone
    scene.lights[0].shadows = false;
    let unshadowed = r.render(&scene).unwrap();
    assert!(side(&unshadowed) * 10 >= side(&open) * 8, "a lamp with shadows off isn't shadowed by rays: {} vs {}", side(&unshadowed), side(&open));
    save_png(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/rt-lamp-shadow.png"), &traced, w, h).unwrap();
    println!("::notice title=ray traced lamp shadow::behind the wall {} without rays, {} with", side(&open), side(&traced));
    assert!(side(&traced) * 2 < side(&open), "the floor behind the wall is dark with rays: {} vs {}", side(&traced), side(&open));
}

#[test]
fn ray_traced_reflections_and_bounced_light_see_what_is_off_screen() {
    let (w, h) = (160, 120);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    if !r.ray_tracing() {
        println!("no ray tracing here: {}", r.ray_tracing_note);
        return;
    }
    let floor = r.add_mesh(&shapes::plane(12.0)).unwrap();
    let cube = r.add_mesh(&shapes::cube()).unwrap();
    let mut scene = Scene { camera: Camera { eye: Vec3::new(0.0, 0.0, 1.6), target: Vec3::new(0.0, 4.0, 0.0), up: Vec3::Z, ..Camera::default() }, ambient: [0.02; 3], shadows: false, ..Scene::default() };
    scene.post = hearth_render::Post { bloom: 0.0, ao: 0.0, reflections: 1.0, bounce: 0.0, ..hearth_render::Post::default() };
    scene.objects.push(Object { mesh: floor, transform: Mat4::IDENTITY, material: Material { color: [0.9, 0.9, 0.9, 1.0], metallic: 1.0, roughness: 0.05, ..Material::default() } });
    // A glowing red roof above and ahead, never on screen: the screen alone can't reflect it, the rays can.
    scene.objects.push(Object { mesh: cube, transform: Mat4::from_scale_rotation_translation(Vec3::new(24.0, 19.0, 0.3), glam::Quat::IDENTITY, Vec3::new(0.0, 10.5, 6.0)), material: Material { color: [1.0, 0.1, 0.05, 1.0], emissive: [4.0, 0.3, 0.1], ..Material::default() } });
    let red = |img: &[u8]| -> u64 { (h / 2..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| { let p = pixel(img, w, x, y); (p[0] as i64 - p[2] as i64).max(0) as u64 }).sum() };
    scene.ray_tracing = false;
    let screen_only = r.render(&scene).unwrap();
    scene.ray_tracing = true;
    let traced = r.render(&scene).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    save_png(&dir.join("rt-reflection.png"), &traced, w, h).unwrap();
    println!("::notice title=ray traced reflection::red in the floor {} screen only, {} traced", red(&screen_only), red(&traced));
    assert!(red(&traced) > red(&screen_only) + 3000, "the floor reflects the red roof off screen with rays: {} vs {}", red(&traced), red(&screen_only));
    // Reflections off: nothing traced into them (last frame's light isn't kept either).
    scene.post.reflections = 0.0;
    let off = r.render(&scene).unwrap();
    assert!(red(&off) * 10 < red(&traced) * 5, "reflections off take the red away: {} vs {}", red(&off), red(&traced));

    // Bounced light: a rough floor, the roof's glow lights it from off screen (only the rays see the roof).
    scene.objects[0].material = Material { color: [0.8, 0.8, 0.8, 1.0], roughness: 0.95, ..Material::default() };
    scene.post.bounce = 2.0;
    scene.post.bounce_reach = 12.0;
    scene.ray_tracing = false;
    let screen_bounce = r.render(&scene).unwrap();
    scene.ray_tracing = true;
    let traced_bounce = r.render(&scene).unwrap();
    save_png(&dir.join("rt-bounce.png"), &traced_bounce, w, h).unwrap();
    println!("::notice title=ray traced bounce::red on the floor {} screen only, {} traced", red(&screen_bounce), red(&traced_bounce));
    assert!(red(&traced_bounce) > red(&screen_bounce) + 1500, "the glow off screen lights the floor red with rays: {} vs {}", red(&traced_bounce), red(&screen_bounce));
}

#[test]
fn a_bending_character_is_bent_for_the_rays_as_its_bones_hold_it() {
    // Two points: one on bone 0 (still), one half on bone 1 (moved 2 up) and half on bone 0; a bone past the last
    // counts as the last, and weights that don't add up to one are made to.
    let mut m = shapes::cube();
    m.vertices.truncate(3);
    m.indices = vec![0, 1, 2];
    m.vertices[0].pos = [1.0, 0.0, 0.0];
    m.vertices[1].pos = [0.0, 1.0, 0.0];
    m.vertices[2].pos = [0.0, 0.0, 1.0];
    m.joints = vec![[0, 0, 0, 0], [0, 1, 0, 0], [9, 0, 0, 0]];
    m.weights = vec![[1.0, 0.0, 0.0, 0.0], [1.0, 1.0, 0.0, 0.0], [2.0, 0.0, 0.0, 0.0]];
    let bones = [Mat4::IDENTITY, Mat4::from_translation(Vec3::new(0.0, 0.0, 2.0))];
    let p = hearth_render::bend_points(&m, &bones);
    assert_eq!(p[0], [1.0, 0.0, 0.0], "on a still bone it stays");
    assert_eq!(p[1], [0.0, 1.0, 1.0], "half on the moved bone: half the way");
    assert_eq!(p[2], [0.0, 0.0, 3.0], "bone 9 of 2 is the last one; weight 2 counts as all of it");
}

/// The bumpy ball the detail tests draw (about 20 000 triangles), built into detail levels.
fn bumpy_ball_detail() -> hearth_detail::Detail {
    let ball = shapes::sphere(100, 100);
    let mesh = hearth_detail::Mesh {
        vertices: ball.vertices.iter().map(|v| {
            let bump = 1.0 + 0.04 * (v.pos[0] * 23.0).sin() * (v.pos[1] * 19.0).cos();
            hearth_detail::Vertex { pos: [v.pos[0] * bump, v.pos[1] * bump, v.pos[2] * bump], normal: v.normal, uv: v.uv }
        }).collect(),
        indices: ball.indices.clone(),
    };
    hearth_detail::build(&mesh).unwrap()
}

#[test]
fn detail_pieces_are_picked_on_the_graphics_card_like_the_processor_and_stream_from_a_paged_file() {
    let (w, h) = (256, 192);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    let detail = bumpy_ball_detail();
    let id = r.add_detail(detail.clone()).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    let look = Material { color: [0.7, 0.6, 0.5, 1.0], ..Material::default() };
    let mut scene = Scene { sun: Some(Sun { direction: Vec3::new(0.3, 0.6, -1.0), color: [1.0, 1.0, 1.0], intensity: 3.0 }), sky: Some(Sky::default()), ..Scene::default() };
    scene.details.push(hearth_render::DetailObject { detail: id, transform: Mat4::from_translation(Vec3::new(0.0, 0.0, 1.0)), material: look, max_pixels: 1.0 });
    scene.camera = Camera { eye: Vec3::new(0.0, -6.0, 2.2), target: Vec3::new(0.0, 0.0, 1.0), ..Camera::default() };

    // On the card: the compute pass picks exactly the pieces the processor's rule picks (the whole ball is in view).
    assert!(r.detail_on_gpu, "on by default");
    let on_card = r.render(&scene).unwrap();
    let drawn = r.detail_drawn(0).unwrap().expect("picked on the card");
    assert_eq!(drawn as u64, r.last_triangles, "the card's cut matches the processor's");
    assert!(drawn > 0);
    save_png(&dir.join("detail-gpu-cut.png"), &on_card, w, h).unwrap();
    // The fallback for weak cards draws the same picture.
    r.detail_on_gpu = false;
    let by_cpu = r.render(&scene).unwrap();
    assert!(r.detail_drawn(0).unwrap().is_none(), "picked by the processor now");
    assert_eq!(r.last_triangles, drawn as u64);
    save_png(&dir.join("detail-cpu-cut.png"), &by_cpu, w, h).unwrap();
    let differ = on_card.iter().zip(&by_cpu).filter(|(a, b)| a.abs_diff(**b) > 3).count();
    assert!(differ < on_card.len() / 100, "the card's picture matches the processor's ({differ} values differ)");
    // Looking away: the card culls every piece (nothing drawn), though the pieces for that distance are picked.
    r.detail_on_gpu = true;
    let mut away = scene.clone();
    away.camera = Camera { eye: Vec3::new(0.0, -6.0, 2.2), target: Vec3::new(0.0, -12.0, 2.2), ..Camera::default() };
    r.render(&away).unwrap();
    assert_eq!(r.detail_drawn(0).unwrap(), Some(0), "out of view: culled on the card");

    // Streamed from a paged file: the coarsest pieces at first, the finer pages coming in over the next frames.
    let path = std::env::temp_dir().join(format!("hearth-render-paged-{}.hdetail", std::process::id()));
    std::fs::write(&path, hearth_detail::pages::write(&detail, 16 * 1024)).unwrap();
    r.detail_pool_pages = 4096;
    let streamed = r.add_detail_file(&path).unwrap();
    let (start, total) = r.detail_pages(streamed).unwrap();
    assert!(start < total / 2, "only the coarsest pages at first ({start} of {total})");
    let mut near = scene.clone();
    near.details[0].detail = streamed;
    near.camera = Camera { eye: Vec3::new(0.0, -2.5, 1.5), target: Vec3::new(0.0, 0.0, 1.0), ..Camera::default() };
    let first = r.render(&near).unwrap();
    let first_tris = r.last_triangles;
    save_png(&dir.join("detail-streamed-start.png"), &first, w, h).unwrap();
    let mut still = 0;
    let mut last = r.detail_pages(streamed).unwrap().0;
    for _ in 0..600 {
        r.render(&near).unwrap();
        let now = r.detail_pages(streamed).unwrap().0;
        still = if now == last && !r.detail_streaming() { still + 1 } else { 0 };
        last = now;
        if still >= 5 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(still >= 5, "streaming settles");
    let settled = r.render(&near).unwrap();
    let settled_tris = r.last_triangles;
    save_png(&dir.join("detail-streamed-settled.png"), &settled, w, h).unwrap();
    assert!(r.take_detail_notes().is_empty());
    assert!(settled_tris > first_tris * 2, "finer once its pages are in: {first_tris} → {settled_tris}");
    // Settled, it draws what the whole model does from there.
    near.details[0].detail = id;
    r.render(&near).unwrap();
    assert_eq!(r.last_triangles, settled_tris, "the streamed model settles on the whole model's pieces");
    let _ = std::fs::remove_file(&path);
}

/// GPU particles drawn far to near (sorted on the card) and darker in the sun's shadow: smoke under a roof is darker
/// with shadows than without, and the sorted ones are all drawn.
#[test]
fn gpu_smoke_is_sorted_and_darkened_in_the_shade() {
    use hearth_render::{GpuCollide, GpuEmitter};
    let (w, h) = (320, 240);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    let floor = r.add_mesh(&shapes::plane(20.0)).unwrap();
    let block = r.add_mesh(&shapes::cube()).unwrap();
    let mut base = Scene {
        camera: Camera { eye: Vec3::new(0.0, -9.0, 1.8), target: Vec3::new(0.0, 0.0, 1.6), ..Camera::default() },
        sun: Some(Sun { direction: Vec3::new(0.1, 0.2, -1.0), color: [1.0, 0.95, 0.9], intensity: 3.0 }),
        ambient: [0.03; 3],
        ..Scene::default()
    };
    base.post = hearth_render::Post { bloom: 0.0, ao: 0.0, reflections: 0.0, bounce: 0.0, ..hearth_render::Post::default() };
    base.objects.push(Object { mesh: floor, transform: Mat4::IDENTITY, material: Material { color: [0.3, 0.3, 0.3, 1.0], roughness: 0.9, ..Material::default() } });
    // A roof high over the smoke: everything under it is in the sun's shadow.
    base.objects.push(Object { mesh: block, transform: Mat4::from_translation(Vec3::new(0.0, 0.0, 6.0)) * Mat4::from_scale(Vec3::new(8.0, 8.0, 0.2)), material: Material::default() });
    let smoke = |id: u64, shadowed: bool, sorted: bool| GpuEmitter {
        id,
        position: Vec3::new(0.0, 0.0, 0.3),
        color_start: [0.9, 0.9, 0.9, 0.7],
        color_end: [0.9, 0.9, 0.9, 0.0],
        lit: true,
        soft: 0.0,
        wind: 0.0,
        sorted,
        shadowed,
        collide: GpuCollide { screen: false, ..GpuCollide::default() },
        ..GpuEmitter::smoke()
    };
    let total = |img: &[u8]| img.as_chunks::<4>().0.iter().map(|p| p[0] as u64 + p[1] as u64 + p[2] as u64).sum::<u64>();
    let empty = {
        let mut scene = base.clone();
        scene.gpu_particles = Vec::new();
        r.render(&scene).unwrap()
    };
    let mut run = |em: GpuEmitter| -> Vec<u8> {
        let mut scene = base.clone();
        let mut img = Vec::new();
        for f in 0..90 {
            scene.time = f as f32 / 30.0;
            scene.gpu_particles = vec![em];
            img = r.render(&scene).unwrap();
        }
        img
    };
    let shaded = run(smoke(20, true, true));
    let unshaded = run(smoke(21, false, true));
    let unsorted = run(smoke(22, true, false));
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    save_png(&dir.join("gpu-smoke-sorted-shadowed.png"), &shaded, w, h).unwrap();
    save_png(&dir.join("gpu-smoke-unshadowed.png"), &unshaded, w, h).unwrap();
    let (e, s, u, n) = (total(&empty), total(&shaded), total(&unshaded), total(&unsorted));
    assert!(s > e + 20_000, "the sorted smoke is drawn: {s} vs nothing {e}");
    assert!(n > e + 20_000, "and the unsorted: {n}");
    assert!(s.saturating_sub(e) * 10 < u.saturating_sub(e) * 8, "in the roof's shadow it's darker: {} shaded vs {} not", s.saturating_sub(e), u.saturating_sub(e));
}

/// A thing marked to cast no shadow casts none, by shadow map or by traced rays (the rays used to take everything: an
/// anime character's lashes striped her cheeks on cards with ray tracing).
#[test]
fn a_thing_that_casts_no_shadow_casts_none_either_way() {
    let (w, h) = (320, 240);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    let floor = r.add_mesh(&shapes::plane(14.0)).unwrap();
    let ball = r.add_mesh(&shapes::sphere(24, 36)).unwrap();
    let mut scene = Scene {
        camera: Camera { eye: Vec3::new(0.0, -7.0, 3.0), target: Vec3::new(0.0, 0.0, 0.4), ..Camera::default() },
        sun: Some(Sun { direction: Vec3::new(0.6, -0.5, -1.0), color: [1.0; 3], intensity: 3.0 }),
        ..Scene::default()
    };
    scene.post.ao = 0.0;
    scene.post.bounce = 0.0;
    scene.post.reflections = 0.0;
    scene.objects.push(Object { mesh: floor, transform: Mat4::IDENTITY, material: Material { color: [0.8, 0.8, 0.8, 1.0], roughness: 1.0, ..Material::default() } });
    scene.objects.push(Object { mesh: ball, transform: Mat4::from_translation(Vec3::new(-1.2, 0.0, 1.0)), material: Material::default() });
    let to_sun = Vec3::new(-0.6, 0.5, 1.0);
    let spot = Vec3::new(-1.2, 0.0, 1.0) - to_sun;
    let (x, y) = on_screen(&scene, w, h, Vec3::new(spot.x, spot.y, 0.0));
    // (nine frames: the far shadow view is only drawn again every eighth when nothing in view has moved)
    let mut look = |scene: &Scene| (0..9).map(|_| r.render(scene).unwrap()).last().unwrap();
    for traced in [true, false] {
        scene.ray_tracing = traced;
        scene.objects[1].material.no_shadow = false;
        let dark = bright(pixel(&look(&scene), w, x, y));
        scene.objects[1].material.no_shadow = true;
        let lit = bright(pixel(&look(&scene), w, x, y));
        assert!(lit > dark * 2, "traced {traced}: {dark} in shadow, {lit} without");
    }
}
