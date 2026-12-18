//! The anime look test: one character in a small field (clumped grass, round trees, hills, a painted sky), drawn
//! with the toon material, ink lines and flat tone, and the same shot in the standard look for comparison.
//!
//! cargo run --release -p hearth-game --example anime_look -- <model.glb> <out folder> [shot]
//! shots: front (default), side, low, evening

use glam::{Mat4, Quat, Vec3};
use hearth_render::{shapes, Camera, Fog, Material, MaterialKind, Object, Post, Renderer, Scene, Sky, Sun};

fn rng(seed: &mut u64) -> f32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    (*seed % 100_000) as f32 / 100_000.0
}

fn toon(color: [f32; 3], rough: f32) -> Material {
    Material { color: [color[0], color[1], color[2], 1.0], roughness: rough, kind: MaterialKind::Toon, ..Material::default() }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let model = args.get(1).cloned().unwrap_or_default();
    let out = std::path::PathBuf::from(args.get(2).cloned().unwrap_or_else(|| "anime-out".into()));
    let shot = args.get(3).cloned().unwrap_or_else(|| "front".into());
    let (w, h) = (1280u32, 720u32);
    std::fs::create_dir_all(&out).unwrap();
    let mut r = Renderer::headless(w, h).expect("a graphics card (or lavapipe)");
    println!("drawing with {}", r.adapter_name);

    let sphere = r.add_mesh(&shapes::sphere(24, 36)).unwrap();
    let cone = r.add_mesh(&shapes::cone(7)).unwrap();
    let cyl = r.add_mesh(&shapes::cylinder(10)).unwrap();
    let ground = r.add_mesh(&shapes::subdivide(&shapes::plane(400.0), 3)).unwrap();

    let mut objs: Vec<(Object, bool)> = Vec::new(); // (object, keep its own material in the standard look)
    let mut put = |mesh, t: Mat4, m: Material| objs.push((Object { mesh, transform: t, material: m }, false));

    // The ground and rolling hills behind.
    put(ground, Mat4::IDENTITY, toon([0.20, 0.42, 0.10], 0.95));
    let mut seed = 0x9e3779b97f4a7c15u64;
    for k in 0..7 {
        let a = -1.1 + k as f32 * 0.36;
        let d = 70.0 + rng(&mut seed) * 50.0;
        let p = Vec3::new(a.sin() * d, a.cos() * d, -6.0);
        let s = Vec3::new(28.0 + rng(&mut seed) * 20.0, 24.0 + rng(&mut seed) * 14.0, 9.0 + rng(&mut seed) * 8.0);
        put(sphere, Mat4::from_scale_rotation_translation(s, Quat::IDENTITY, p), toon([0.22, 0.45, 0.12], 0.95));
    }
    // Round trees: a trunk and a clump of leaf balls.
    let tree_at = [(-9.0, 14.0, 1.0), (-14.0, 24.0, 1.3), (11.0, 19.0, 1.1), (18.0, 34.0, 1.4), (-24.0, 40.0, 1.5), (6.0, 46.0, 1.2), (30.0, 22.0, 1.0)];
    for &(x, y, s) in &tree_at {
        put(cyl, Mat4::from_scale_rotation_translation(Vec3::new(0.35 * s, 0.35 * s, 3.2 * s), Quat::IDENTITY, Vec3::new(x, y, 1.6 * s)), toon([0.36, 0.22, 0.12], 0.9));
        for b in 0..5 {
            let ang = b as f32 * 1.3 + rng(&mut seed);
            let off = if b == 0 { Vec3::ZERO } else { Vec3::new(ang.cos() * 1.3, ang.sin() * 1.3, -0.4 + rng(&mut seed) * 0.9) * s };
            let rad = (1.6 + rng(&mut seed) * 0.6) * s;
            let shade = 0.85 + rng(&mut seed) * 0.25;
            put(sphere, Mat4::from_scale_rotation_translation(Vec3::splat(rad), Quat::IDENTITY, Vec3::new(x, y, 4.2 * s) + off), toon([0.16 * shade, 0.40 * shade, 0.10 * shade], 0.9));
        }
    }
    // Bushes.
    for _ in 0..22 {
        let a = rng(&mut seed) * 6.283;
        let d = 6.0 + rng(&mut seed) * 30.0;
        let p = Vec3::new(a.cos() * d, a.sin().abs() * d + 3.0, 0.2);
        for b in 0..3 {
            let s = 0.5 + rng(&mut seed) * 0.5;
            put(sphere, Mat4::from_scale_rotation_translation(Vec3::new(s * 1.2, s, s * 0.8), Quat::IDENTITY, p + Vec3::new(b as f32 * 0.6 - 0.6, rng(&mut seed) * 0.5, 0.1)), toon([0.14, 0.36, 0.09], 0.9));
        }
    }
    // Grass clumps (three blades each) and flowers.
    for _ in 0..900 {
        let x = -14.0 + rng(&mut seed) * 28.0;
        let y = -4.0 + rng(&mut seed) * 22.0;
        if x.abs() < 0.8 && y.abs() < 0.8 {
            continue;
        }
        let g = 0.85 + rng(&mut seed) * 0.35;
        for b in 0..3 {
            let lean = Quat::from_rotation_y((b as f32 - 1.0) * 0.35) * Quat::from_rotation_x(rng(&mut seed) * 0.3 - 0.15);
            let hgt = 0.25 + rng(&mut seed) * 0.25;
            put(cone, Mat4::from_scale_rotation_translation(Vec3::new(0.05, 0.05, hgt), lean, Vec3::new(x + b as f32 * 0.05, y, hgt * 0.5)), toon([0.22 * g, 0.50 * g, 0.12 * g], 0.9));
        }
        if rng(&mut seed) < 0.12 {
            let c = if rng(&mut seed) < 0.5 { [0.95, 0.92, 0.85] } else { [0.95, 0.75, 0.15] };
            put(sphere, Mat4::from_scale_rotation_translation(Vec3::splat(0.07), Quat::IDENTITY, Vec3::new(x + 0.1, y + 0.1, 0.42)), toon(c, 0.8));
        }
    }

    // The character, standing in the middle, 5 ft 5 in tall, facing the camera.
    let file = hearth_assets::load(std::path::Path::new(&model)).expect("the character model");
    let (up, notes) = hearth_game::models::upload(&mut r, file);
    for n in notes {
        println!("model: {n}");
    }
    let parts = up.flat_parts();
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    // its size from every mesh in its node tree, placed as drawn
    let mut todo: Vec<(usize, Mat4)> = up.file.roots.iter().map(|&n| (n, up.settings.upright().matrix())).collect();
    while let Some((n, parent)) = todo.pop() {
        let Some(node) = up.file.nodes.get(n) else { continue };
        let m = parent * Mat4::from_scale_rotation_translation(node.scale, node.rotation, node.translation);
        if let Some(mesh) = node.mesh.and_then(|k| up.file.meshes.get(k)) {
            for (data, _) in &mesh.parts {
                for v in &data.vertices {
                    let p = m.transform_point3(Vec3::from(v.pos));
                    lo = lo.min(p);
                    hi = hi.max(p);
                }
            }
        }
        todo.extend(node.children.iter().map(|&c| (c, m)));
    }
    let tall = (hi.z - lo.z).max(0.01);
    let scale = 1.65 / tall;
    let place = Mat4::from_translation(Vec3::new(0.0, 0.0, -lo.z * scale)) * Mat4::from_scale(Vec3::splat(scale)) * Mat4::from_translation(Vec3::new(-(lo.x + hi.x) * 0.5, -(lo.y + hi.y) * 0.5, 0.0));
    let place = Mat4::from_rotation_z(std::f32::consts::FRAC_PI_2 * -1.0 + 0.3) * place;
    println!("model: {} parts, {:.2} tall as made, scaled {:.3}", parts.len(), tall, scale);
    for (m, t) in parts {
        let mut mat = m.material;
        mat.kind = MaterialKind::Toon;
        mat.roughness = mat.roughness.max(0.35);
        mat.metallic = 0.0;
        objs.push((Object { mesh: m.mesh, transform: place * t, material: mat }, true));
    }

    let (eye, target, sun_dir, sun_col, sun_k, zen, hor) = match shot.as_str() {
        "side" => (Vec3::new(-3.4, -2.2, 1.4), Vec3::new(0.0, 0.5, 1.0), Vec3::new(0.5, 0.4, -0.55), [1.0, 0.96, 0.88], 3.2, [0.10, 0.30, 0.85], [0.62, 0.80, 1.0]),
        "low" => (Vec3::new(0.6, -2.6, 0.35), Vec3::new(0.0, 0.0, 1.25), Vec3::new(-0.5, 0.6, -0.6), [1.0, 0.96, 0.88], 3.2, [0.08, 0.26, 0.85], [0.60, 0.80, 1.0]),
        "evening" => (Vec3::new(1.4, -3.6, 1.3), Vec3::new(0.0, 0.0, 1.0), Vec3::new(-0.8, 0.5, -0.18), [1.0, 0.62, 0.32], 2.8, [0.22, 0.20, 0.55], [1.0, 0.60, 0.38]),
        _ => (Vec3::new(1.2, -3.8, 1.35), Vec3::new(0.0, 0.0, 1.0), Vec3::new(-0.45, 0.55, -0.6), [1.0, 0.96, 0.88], 3.2, [0.10, 0.30, 0.85], [0.62, 0.80, 1.0]),
    };
    let base = Scene {
        camera: Camera { eye, target, fov: 42.0, far: 2000.0, ..Camera::default() },
        sun: Some(Sun { direction: sun_dir, color: sun_col, intensity: sun_k }),
        ambient: [0.25, 0.30, 0.40],
        sky: Some(Sky { zenith: zen, horizon: hor, ground: [0.2, 0.3, 0.15], physical: false, stars: 0.0, clouds: 0.6, moon: 0.0, ..Sky::default() }),
        fog: Some(Fog { color: [hor[0] * 0.9, hor[1] * 0.9, hor[2]], density: 0.006, height_falloff: 0.05, base_height: 0.0, max: 0.6, sun_glow: 0.2, ..Fog::default() }),
        shadows: true,
        exposure: 1.0,
        ..Scene::default()
    };

    // The anime look.
    let mut anime = base.clone();
    anime.objects = objs.iter().map(|(o, _)| o.clone()).collect();
    anime.post = Post { ink: 2.2, flat_tone: true, bloom: 0.04, saturation: 1.08, ao: 0.0, reflections: 0.0, bounce: 0.0, smooth_edges: true, ..Post::default() };
    let img = r.render(&anime).unwrap();
    hearth_render::save_png(&out.join(format!("anime-{shot}.png")), &img, w, h).unwrap();

    // The same shot in the standard look.
    let mut plain = base.clone();
    plain.objects = objs
        .iter()
        .map(|(o, _)| {
            let mut o = o.clone();
            o.material.kind = MaterialKind::Standard;
            o
        })
        .collect();
    plain.post = Post::default();
    let img = r.render(&plain).unwrap();
    hearth_render::save_png(&out.join(format!("standard-{shot}.png")), &img, w, h).unwrap();
    println!("saved {}", out.display());
}
