//! Hearthborn's body drawn by Hearth Engine: `born BODY.born OUT_FOLDER [WxH] [skin picture size] [looks]`. Bodies and faces from the sliders alone.
use std::time::Instant;

use glam::{Mat4, Vec3, vec3};
use hearth_charmaker::born::{Body, SkinLook, paint_skin};
use hearth_charmaker::{human::to_world, portrait::{self, Sculpt}, studio};
use hearth_render::{Material, MaterialKind, MeshData, Object, Renderer};

fn main() {
    let arg = |k: usize| std::env::args().nth(k);
    let body = Body::read(&std::fs::read(arg(1).expect("a .born file")).expect("the file")).expect("a body");
    let out = arg(2).unwrap_or("born".into());
    let (w, h) = arg(3).and_then(|s| s.split_once('x').map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap()))).unwrap_or((700u32, 1300u32));
    std::fs::create_dir_all(&out).unwrap();
    println!("sliders: {}", body.moves.join(", "));
    let looks: Vec<(&str, Vec<(&str, f32)>)> = vec![
        ("hero", vec![("body:waist", -0.2), ("body:belly", -0.25), ("body:hips", 0.2), ("body:glutes", 0.3), ("body:bust", 0.25), ("body:shoulders", 0.1), ("bone:legs", 0.06), ("start:Maren", 1.0)]),
        ("slim", vec![("body:waist", -0.35), ("body:belly", -0.3), ("body:hips", -0.35), ("body:thighs", -0.35), ("body:arms", -0.1), ("body:glutes", -0.3), ("body:bust", -0.3), ("start:Isolde", 1.0)]),
        ("curvy", vec![("body:waist", -0.1), ("body:hips", 0.55), ("body:thighs", 0.4), ("body:glutes", 0.5), ("body:bust", 0.5), ("body:arms", 0.1), ("start:Rook", 1.0)]),
        ("fuller", vec![("body:waist", 1.0), ("body:belly", 1.1), ("body:hips", 0.8), ("body:thighs", 0.7), ("body:glutes", 0.6), ("body:bust", 0.6), ("body:ribs", 0.7), ("body:arms", 0.45), ("body:calves", 0.3), ("body:neck", 0.15), ("start:Sable", 1.0)]),
    ];
    let mut r = Renderer::headless(w, h).expect("a graphics card (or lavapipe)");
    let size: usize = arg(4).and_then(|s| s.parse().ok()).unwrap_or(1024);
    let only = arg(5).unwrap_or_default();
    let t = Instant::now();
    let tiles = body.tiles();
    // (the head's tiles twice as fine)
    let skins: Vec<Material> = tiles.iter().map(|(tile, tris)| Material { clear_coat: 0.14, ..portrait::skin_material(&mut r, &paint_skin(&body, *tile, tris, &SkinLook::default(), if tile.0 == 0 && tile.1 % 2 == 0 { size * 2 } else { size })).unwrap() }).collect();
    println!("skin painted on {} pictures in {:.1} s", tiles.len(), t.elapsed().as_secs_f32());
    let iris = r.add_texture(&portrait::iris_picture(1024, vec3(0.10, 0.20, 0.23), vec3(0.30, 0.20, 0.09)), 1024, 1024).unwrap();
    for (name, set) in looks.into_iter().filter(|l| only.is_empty() || only.split(',').any(|o| o == l.0)) {
        let mut s = body.shape();
        for (k, v) in &set {
            assert!(body.set(&mut s, k, *v), "{k}");
        }
        let t = Instant::now();
        let lift = body.floor(&s, &body.stand);
        let meshes: Vec<_> = (0..body.parts.len()).map(|p| body.mesh(p, &s, &body.stand)).collect();
        let ms = t.elapsed().as_secs_f32() * 1000.0;
        let feet = body.height(&s) / 12.0;
        println!("{name}: {:.0} ft {:.1} in, shaped and posed in {ms:.0} ms", feet.floor(), feet.fract() * 12.0);
        let mut scene = studio::scene(&mut r, vec3(0.0, 0.0, 1.0)).unwrap();
        let place = to_world() * Mat4::from_translation(Vec3::Y * lift);
        let mut face = Vec3::ZERO;
        for (k, (p, m)) in body.parts.iter().zip(&meshes).enumerate() {
            let mut put = |m: &MeshData, material: Material| scene.objects.push(Object { mesh: r.add_mesh(m).unwrap(), transform: place, material });
            if p.eye {
                let (at, radius, turn) = body.eye(k, &s, &body.stand);
                face += at * 0.5;
                let gaze = turn * vec3(at.x.signum() * 0.03 + 0.10, -0.02, 1.0);
                let e = portrait::eye(at, radius, gaze, &Sculpt::default());
                put(&e.ball, Material { texture: Some(iris), roughness: 0.45, kind: MaterialKind::Eye, color: [1.0; 4], ..Material::default() });
                put(&e.dome, Material { color: [0.0, 0.0, 0.0, 0.01], roughness: 0.13, kind: MaterialKind::Glass, clear_coat: 1.0, no_shadow: true, ..Material::default() });
                put(&e.film, Material { color: [0.0, 0.0, 0.0, 0.01], roughness: 0.42, kind: MaterialKind::Glass, clear_coat: 0.04, no_shadow: true, ..Material::default() });
            } else if k == 0 {
                for ((tile, tris), skin) in tiles.iter().zip(&skins) {
                    put(&Body::piece(m, *tile, tris), *skin);
                }
            } else {
                put(m, Material { color: [0.030, 0.033, 0.042, 1.0], roughness: 0.82, kind: MaterialKind::Cloth, scatter: [0.05, 0.05, 0.06], ..Material::default() });
            }
        }
        let hair = |root: [f32; 3], tip: [f32; 3], rough: f32| Material { color: [root[0], root[1], root[2], 1.0], scatter: tip, roughness: rough, kind: MaterialKind::Strands, clear_coat: 1.0, through: 0.5, double_sided: true, ..Material::default() };
        let face = place.transform_point3(face) - Vec3::Z * 0.025;
        for (view, eye, to, fov) in [("body", vec3(1.5, -5.4, 1.15), vec3(0.0, 0.0, 0.86), 19.5), ("face", face + vec3(0.42, -1.45, 0.02), face, 13.5), ("skin", face + vec3(0.30, -1.0, 0.03), face + vec3(0.012, 0.0, 0.0), 5.0)] {
            if view == "skin" && name != "hero" {
                continue;
            }
            scene.camera = studio::look(eye, to, fov);
            let worn = scene.objects.len();
            let seen = place.inverse().transform_point3(eye);
            // (how much of her one drawn pixel covers)
            let pixel = eye.distance(to) * (fov.to_radians() * 0.5).tan() / h as f32;
            for (sort, wide, look) in [("hair", 0.000_16f32, hair([0.040, 0.019, 0.011], [0.095, 0.044, 0.024], 0.36)), ("lash", 0.000_11, hair([0.010, 0.006, 0.005], [0.006, 0.004, 0.004], 0.7)), ("brow", 0.000_12, hair([0.075, 0.038, 0.025], [0.11, 0.055, 0.036], 0.6))] {
                let w = wide.max(pixel * 1.1);
                let m = body.strands(sort, &s, &body.stand, w, (w * 0.16).max(pixel), (wide / w).sqrt(), seen);
                scene.objects.push(Object { mesh: r.add_mesh(&m).unwrap(), transform: place, material: look });
            }
            let px = studio::shoot(&mut r, &scene, w, h, 2).unwrap();
            scene.objects.truncate(worn);
            image::save_buffer(format!("{out}/{name}-{view}.png"), &px, w, h, image::ColorType::Rgba8).unwrap();
        }
    }
}
