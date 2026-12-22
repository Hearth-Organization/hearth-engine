//! Hearthborn's body drawn by Hearth Engine: `born BODY.born OUT_FOLDER [WxH]`. Bodies and faces from the sliders alone.
use std::time::Instant;

use glam::{Mat4, Vec3, vec3};
use hearth_charmaker::{born::Body, human::to_world, studio};
use hearth_render::{Material, Object, Renderer};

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
    for (name, set) in looks {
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
        for (p, m) in body.parts.iter().zip(meshes) {
            let (color, rough) = match p.name.as_str() {
                "body" => ([0.66, 0.42, 0.32, 1.0], 0.5),
                n if n.starts_with("eye") => ([0.75, 0.72, 0.70, 1.0], 0.12),
                _ => ([0.035, 0.038, 0.045, 1.0], 0.85),
            };
            if p.name.starts_with("eye") {
                face += m.vertices.iter().map(|v| Vec3::from(v.pos)).sum::<Vec3>() / m.vertices.len() as f32 * 0.5;
            }
            let mesh = r.add_mesh(&m).unwrap();
            scene.objects.push(Object { mesh, transform: place, material: Material { color, roughness: rough, ..Material::default() } });
        }
        let face = place.transform_point3(face) - Vec3::Z * 0.025;
        for (view, eye, to, fov) in [("body", vec3(1.5, -5.4, 1.15), vec3(0.0, 0.0, 0.86), 19.5), ("face", face + vec3(0.42, -1.45, 0.02), face, 13.5)] {
            scene.camera = studio::look(eye, to, fov);
            let px = studio::shoot(&mut r, &scene, w, h, 2).unwrap();
            image::save_buffer(format!("{out}/{name}-{view}.png"), &px, w, h, image::ColorType::Rgba8).unwrap();
        }
    }
}
