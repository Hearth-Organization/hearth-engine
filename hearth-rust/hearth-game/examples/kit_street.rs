//! One street of Varenhold from the town kit made in Hearth Forge: half-timbered houses on both sides of a cobbled
//! street climbing toward the clock tower hall, the castle keep and its towers on the hill behind, the gatehouse at the
//! street's foot. In the anime look (toon shading, ink, painted sky). For comparing against the owner's target picture.
//!
//!     cargo run --release --example kit_street -- kit-folder out-folder [shots]
//!
//! `kit-folder` holds `<piece>.glb` for house-blue-3, house-red-1, house-orange-2, house-red-3, clocktower-3,
//! gatehouse-2, tower-1, keep-3, wall-1 (any missing piece is left out).

use glam::{Mat4, Quat, Vec3};
use hearth_render::{Camera, Fog, Material, MaterialKind, MeshId, Object, Post, Renderer, Scene, Sky, Sun};
use std::path::Path;

struct Piece {
    parts: Vec<(MeshId, Material)>,
    /// Stands it up (Z-up), centred on its foot, scaled to its height; its front faces -Y.
    base: Mat4,
    size: Vec3,
}

fn load(r: &mut Renderer, path: &Path, height_ft: f32) -> Option<Piece> {
    let file = hearth_assets::load(path).ok()?;
    let mut tex = std::collections::HashMap::new();
    for m in &file.materials {
        if let Some(i) = m.texture {
            if let std::collections::hash_map::Entry::Vacant(e) = tex.entry(i) {
                let img = &file.images[i];
                e.insert(r.add_texture(&img.rgba, img.width, img.height).ok()?);
            }
        }
    }
    let up = Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2);
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for mesh in &file.meshes {
        for (part, _) in &mesh.parts {
            for v in &part.vertices {
                let p = up.transform_point3(Vec3::from(v.pos));
                lo = lo.min(p);
                hi = hi.max(p);
            }
        }
    }
    let s = height_ft * 0.3048 / (hi.z - lo.z).max(1e-3);
    let base = Mat4::from_scale(Vec3::splat(s)) * Mat4::from_translation(Vec3::new(-(lo.x + hi.x) / 2.0, -(lo.y + hi.y) / 2.0, -lo.z)) * up;
    let mut parts = Vec::new();
    for mesh in &file.meshes {
        for (part, mi) in &mesh.parts {
            let id = r.add_mesh(part).ok()?;
            let ma = mi.and_then(|i| file.materials.get(i));
            let material = Material {
                color: ma.map(|m| m.color).unwrap_or([1.0; 4]),
                roughness: 0.9,
                kind: MaterialKind::Toon,
                texture: ma.and_then(|m| m.texture).and_then(|i| tex.get(&i).copied()),
                shade: Some([0.62, 0.62, 0.80]),
                ..Material::default()
            };
            parts.push((id, material));
        }
    }
    Some(Piece { parts, base, size: (hi - lo) * s })
}

fn place(objs: &mut Vec<Object>, p: &Piece, at: Vec3, turn: f32, scale: f32) {
    let t = Mat4::from_scale_rotation_translation(Vec3::splat(scale), Quat::from_rotation_z(turn), at) * p.base;
    for (mesh, material) in &p.parts {
        objs.push(Object { mesh: *mesh, transform: t, material: material.clone() });
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let kit = std::path::PathBuf::from(args.get(1).expect("the kit folder"));
    let out = std::path::PathBuf::from(args.get(2).cloned().unwrap_or_else(|| "kit-street".into()));
    let shots: Vec<String> = args.get(3).map(|s| s.split(',').map(String::from).collect()).unwrap_or_else(|| vec!["street".into(), "high".into()]);
    std::fs::create_dir_all(&out).expect("the pictures' folder");
    let (w, h) = std::env::var("SIZE").ok().and_then(|v| v.split_once('x').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))).unwrap_or((1920u32, 1080u32));
    let mut r = Renderer::headless(w, h).expect("a graphics card (or lavapipe)");
    let get = |r: &mut Renderer, name: &str, ft: f32| { let p = load(r, &kit.join(format!("{name}.glb")), ft); if p.is_none() { eprintln!("left out: {name}"); } p };
    let houses: Vec<Piece> = [("house-blue-3", 32.0), ("house-red-1", 30.0), ("house-orange-2", 40.0), ("house-red-3", 30.0)]
        .iter().filter_map(|(n, ft)| get(&mut r, n, *ft)).collect();
    let clock = get(&mut r, "clocktower-3", 70.0);
    let gate = get(&mut r, "gatehouse-2", 60.0);
    let tower = get(&mut r, "tower-1", 70.0);
    let keep = get(&mut r, "keep-3", 120.0);
    let wall = get(&mut r, "wall-1", 40.0);

    let mut objs = Vec::new();
    let plane = r.add_mesh(&hearth_render::shapes::plane(1.0)).expect("a plane");
    let ground = |c: [f32; 3]| Material { color: [c[0], c[1], c[2], 1.0], roughness: 1.0, kind: MaterialKind::Toon, ink: false, ..Material::default() };
    // grass all round, the cobbled street (36 ft wide, 400 ft long), the square by the clock tower
    objs.push(Object { mesh: plane, transform: Mat4::from_scale_rotation_translation(Vec3::new(2000.0, 2000.0, 1.0), Quat::IDENTITY, Vec3::new(0.0, 300.0, -0.05)), material: ground([0.24, 0.50, 0.16]) });
    objs.push(Object { mesh: plane, transform: Mat4::from_scale_rotation_translation(Vec3::new(11.0, 125.0, 1.0), Quat::IDENTITY, Vec3::new(0.0, 60.0, 0.0)), material: ground([0.62, 0.57, 0.50]) });
    objs.push(Object { mesh: plane, transform: Mat4::from_scale_rotation_translation(Vec3::new(40.0, 30.0, 1.0), Quat::IDENTITY, Vec3::new(0.0, 130.0, 0.01)), material: ground([0.64, 0.59, 0.52]) });
    // the hill the castle stands on
    let hill = r.add_mesh(&hearth_render::shapes::sphere(48, 96)).expect("a hill");
    objs.push(Object { mesh: hill, transform: Mat4::from_scale_rotation_translation(Vec3::new(90.0, 70.0, 28.0), Quat::IDENTITY, Vec3::new(0.0, 215.0, 0.0)), material: ground([0.30, 0.55, 0.22]) });
    // houses down both sides, turned to face the street, each a little different in size
    if !houses.is_empty() {
        // each side packed tight: the next house starts where the last one's walls end (their props overlap a little)
        let mut k = 0usize;
        for side in [-1.0f32, 1.0] {
            let mut y = 4.0 + if side > 0.0 { 3.0 } else { 0.0 };
            while y < 116.0 {
                let p = &houses[(k * 7 + 3) % houses.len()];
                k += 1;
                let s = 0.92 + 0.16 * (((k * 37) % 11) as f32 / 10.0);
                let half = p.size.y * s * 0.36;
                y += half;
                let x = side * (5.8 + p.size.x * s * 0.42);
                // the model's front faces +X in Hearth after standing it up: turn it to the street
                place(&mut objs, p, Vec3::new(x, y, 0.0), if side < 0.0 { 0.0 } else { std::f32::consts::PI }, s);
                y += half + 0.3;
            }
        }
    }
    if let Some(c) = &clock {
        place(&mut objs, c, Vec3::new(0.0, 148.0, 0.0), 0.0, 1.0);
    }
    if let Some(g) = &gate {
        place(&mut objs, g, Vec3::new(0.0, -6.0, 0.0), 0.0, 1.0);
    }
    if let Some(k) = &keep {
        place(&mut objs, k, Vec3::new(0.0, 222.0, 20.0), 0.0, 1.0);
    }
    if let Some(t) = &tower {
        for (x, y, z) in [(-52.0f32, 196.0f32, 12.0f32), (52.0, 196.0, 12.0), (-70.0, 150.0, 0.0), (70.0, 150.0, 0.0)] {
            place(&mut objs, t, Vec3::new(x, y, z), 0.0, 1.0);
        }
    }
    if let Some(wl) = &wall {
        for side in [-1.0f32, 1.0] {
            for k in 0..3 {
                place(&mut objs, wl, Vec3::new(side * 34.0, 172.0 + k as f32 * wl.size.x * 0.95, 4.0 + k as f32 * 3.0), if side < 0.0 { std::f32::consts::FRAC_PI_2 } else { -std::f32::consts::FRAC_PI_2 }, 1.0);
            }
        }
    }
    for shot in &shots {
        let (eye, target) = match shot.as_str() {
            "high" => (Vec3::new(-70.0, -60.0, 70.0), Vec3::new(0.0, 120.0, 10.0)),
            "square" => (Vec3::new(-8.0, 100.0, 2.0), Vec3::new(4.0, 160.0, 18.0)),
            _ => (Vec3::new(-1.5, 4.0, 1.75), Vec3::new(1.0, 120.0, 14.0)),
        };
        let scene = Scene {
            camera: Camera { eye, target, fov: 55.0, near: 0.1, far: 5000.0, ..Camera::default() },
            sun: Some(Sun { direction: Vec3::new(-0.45, 0.55, -0.6), color: [1.0, 0.94, 0.84], intensity: 3.3 }),
            ambient: [0.32, 0.34, 0.44],
            sky: Some(Sky { zenith: [0.05, 0.34, 0.86], horizon: [0.76, 0.88, 1.0], ground: [0.2, 0.3, 0.15], physical: false, stars: 0.0, clouds: 0.75, moon: 0.0 }),
            fog: Some(Fog { color: [0.78, 0.88, 0.98], density: 0.0012, height_falloff: 0.01, base_height: 0.0, max: 0.35, sun_glow: 0.25 }),
            shadows: true,
            ray_tracing: false,
            exposure: 1.0,
            objects: objs.clone(),
            post: Post { ink: 1.6, flat_tone: true, bloom: 0.1, bloom_threshold: 0.8, saturation: 1.2, contrast: 1.06, smooth_edges: true, ..Post::default() },
            ..Scene::default()
        };
        let img = r.render(&scene).expect("a frame");
        let f = out.join(format!("{shot}.png"));
        image::save_buffer(&f, &img, w, h, image::ColorType::Rgba8).expect("saving");
        println!("saved {}", f.display());
    }
}
