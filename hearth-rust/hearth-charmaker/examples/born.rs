//! Hearthborn's body drawn by Hearth Engine: `born BODY.born OUT_FOLDER [WxH] [skin picture size] [looks]`. Bodies and faces from the sliders alone.
use std::time::Instant;

use glam::{Mat4, Vec3, vec3};
use hearth_charmaker::born::{Body, SkinLook, paint_skin};
use hearth_charmaker::{human::to_world, portrait::{self, Sculpt}, studio};
use hearth_render::{Material, MaterialKind, MeshData, Object, Renderer, Sun};

fn main() {
    let arg = |k: usize| std::env::args().nth(k);
    let body = Body::read(&std::fs::read(arg(1).expect("a .born file")).expect("the file")).expect("a body");
    let out = arg(2).unwrap_or("born".into());
    let (w, h) = arg(3).and_then(|s| s.split_once('x').map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap()))).unwrap_or((700u32, 1300u32));
    std::fs::create_dir_all(&out).unwrap();
    println!("sliders: {}", body.moves.join(", "));
    // name, sliders, hairstyle, hair (root, tip), eyes (outer, inner), skin depth
    type Look = (&'static str, Vec<(&'static str, f32)>, &'static str, [[f32; 3]; 2], [[f32; 3]; 2], f32);
    let looks: Vec<Look> = vec![
        ("maren", vec![("body:waist", -0.45), ("body:belly", -0.35), ("body:hips", 0.05), ("body:glutes", 0.35), ("body:bust", 0.15), ("body:thighs", -0.3), ("body:calves", -0.1), ("body:arms", -0.22), ("body:neck", -0.15), ("bone:legs", 0.13), ("start:Maren", 1.0), ("style:Model", 1.0)], "hair:long", [[0.040, 0.019, 0.011], [0.095, 0.044, 0.024]], [[0.10, 0.20, 0.23], [0.30, 0.20, 0.09]], 0.22),
        ("isolde", vec![("body:waist", -0.45), ("body:belly", -0.35), ("body:hips", -0.25), ("body:thighs", -0.4), ("body:bust", -0.25), ("body:calves", -0.12), ("body:arms", -0.25), ("body:neck", -0.15), ("bone:legs", 0.17), ("start:Isolde", 1.0), ("style:Model", 1.0)], "hair:bob", [[0.010, 0.009, 0.010], [0.022, 0.019, 0.020]], [[0.10, 0.055, 0.025], [0.17, 0.09, 0.035]], 0.32),
        ("rook", vec![("body:shoulders", 0.12), ("body:arms", -0.05), ("body:waist", -0.35), ("body:belly", -0.35), ("body:glutes", 0.3), ("body:thighs", -0.12), ("body:neck", -0.1), ("bone:legs", 0.14), ("start:Rook", 1.0), ("style:Model", 1.0)], "hair:short", [[0.30, 0.19, 0.095], [0.48, 0.34, 0.19]], [[0.17, 0.23, 0.27], [0.32, 0.36, 0.36]], 0.08),
        ("sable", vec![("body:waist", -0.42), ("body:belly", -0.35), ("body:hips", 0.3), ("body:thighs", -0.05), ("body:glutes", 0.6), ("body:bust", 0.35), ("body:arms", -0.18), ("body:neck", -0.15), ("bone:legs", 0.13), ("start:Sable", 1.0), ("style:Model", 1.0)], "hair:wavy", [[0.010, 0.007, 0.006], [0.030, 0.017, 0.012]], [[0.055, 0.028, 0.013], [0.10, 0.05, 0.02]], 0.82),
        ("wren", vec![("body:waist", 0.25), ("body:belly", 0.15), ("body:hips", 0.65), ("body:thighs", 0.35), ("body:glutes", 0.6), ("body:bust", 0.6), ("body:arms", 0.1), ("bone:legs", 0.11), ("start:Wren", 1.0), ("style:Model", 1.0)], "hair:mid", [[0.16, 0.040, 0.012], [0.30, 0.095, 0.030]], [[0.09, 0.17, 0.06], [0.25, 0.19, 0.06]], 0.02),
        ("tamsin", vec![("body:waist", -0.4), ("body:belly", -0.32), ("body:hips", 0.1), ("body:thighs", -0.25), ("body:glutes", 0.35), ("body:bust", 0.05), ("body:arms", -0.2), ("body:neck", -0.15), ("bone:legs", 0.1), ("start:Tamsin", 1.0), ("style:Model", 1.0)], "hair:wavy", [[0.028, 0.013, 0.008], [0.075, 0.034, 0.018]], [[0.12, 0.10, 0.04], [0.26, 0.16, 0.05]], 0.55),
    ];
    let man = body.moves.iter().any(|m| m == "start:Corin");
    let looks: Vec<Look> = if !man { looks } else {
        let fit = |start: &'static str, more: &[(&'static str, f32)]| [more, &[(start, 1.0), ("style:Model", 1.0)]].concat();
        vec![
            ("corin", fit("start:Corin", &[("body:shoulders", 0.65), ("body:arms", 0.2), ("body:waist", -0.35), ("body:belly", -0.3), ("body:thighs", -0.05), ("bone:legs", 0.09)]), "hair:short", [[0.030, 0.016, 0.010], [0.070, 0.035, 0.020]], [[0.10, 0.17, 0.20], [0.26, 0.19, 0.09]], 0.26),
            ("dain", fit("start:Dain", &[("body:shoulders", 0.85), ("body:arms", 0.4), ("body:ribs", 0.3), ("body:waist", -0.2), ("body:belly", -0.25), ("bone:legs", 0.1)]), "hair:long", [[0.24, 0.145, 0.070], [0.42, 0.28, 0.15]], [[0.15, 0.21, 0.26], [0.30, 0.33, 0.33]], 0.12),
            ("varek", fit("start:Varek", &[("body:shoulders", 0.55), ("body:arms", 0.1), ("body:waist", -0.4), ("body:belly", -0.35), ("bone:legs", 0.11)]), "hair:crop", [[0.009, 0.007, 0.006], [0.018, 0.014, 0.012]], [[0.05, 0.026, 0.012], [0.095, 0.05, 0.02]], 0.86),
            ("oskar", fit("start:Oskar", &[("body:shoulders", 0.8), ("body:arms", 0.5), ("body:ribs", 0.4), ("body:waist", 0.15), ("body:neck", 0.2), ("body:thighs", 0.2), ("bone:legs", 0.07)]), "hair:side", [[0.13, 0.042, 0.016], [0.25, 0.09, 0.035]], [[0.09, 0.16, 0.07], [0.24, 0.19, 0.07]], 0.06),
            ("teo", fit("start:Teo", &[("body:shoulders", 0.45), ("body:waist", -0.4), ("body:belly", -0.35), ("body:arms", -0.05), ("bone:legs", 0.1)]), "hair:mid", [[0.011, 0.009, 0.009], [0.024, 0.020, 0.020]], [[0.09, 0.05, 0.022], [0.16, 0.085, 0.034]], 0.36),
            ("bram", fit("start:Bram", &[("body:shoulders", 0.75), ("body:arms", 0.35), ("body:waist", -0.25), ("body:belly", -0.25), ("body:thighs", 0.1), ("bone:legs", 0.05)]), "hair:mid", [[0.045, 0.024, 0.014], [0.11, 0.058, 0.032]], [[0.12, 0.10, 0.04], [0.24, 0.15, 0.05]], 0.52),
        ]
    };
    let mut r = Renderer::headless(w, h).expect("a graphics card (or lavapipe)");
    let size: usize = arg(4).and_then(|s| s.parse().ok()).unwrap_or(1024);
    // (a big picture of one place: `VIEW=face`, and the head's own skin size, so it all fits in memory)
    let view_only = std::env::var("VIEW").unwrap_or_default();
    let head: usize = std::env::var("HEAD").ok().and_then(|x| x.parse().ok()).unwrap_or(size * 2);
    let over: u32 = std::env::var("OVER").ok().and_then(|x| x.parse().ok()).unwrap_or(2);
    let only = arg(5).unwrap_or_default();
    let tiles = body.tiles();
    for (name, mut set, mut style, [root, tip], eyes, depth) in looks.into_iter().filter(|l| only.is_empty() || only.split(',').any(|o| o == l.0)) {
        // (to compare: `STYLE=style:Beauty` another face shape, `HAIR=hair:long` another hairstyle)
        if let Ok(x) = std::env::var("STYLE") {
            set.last_mut().unwrap().0 = Box::leak(x.into_boxed_str());
        }
        if let Ok(x) = std::env::var("HAIR") {
            style = Box::leak(x.into_boxed_str());
        }
        // (and any slider: `SET="start:Maren=0,face:Jaw=-0.1"`)
        for x in std::env::var("SET").unwrap_or_default().split(',').filter(|x| !x.is_empty()) {
            let (k, v) = x.split_once('=').expect("SET=slider=amount");
            set.push((Box::leak(k.to_string().into_boxed_str()), v.parse().expect("an amount")));
        }
        let look = SkinLook { brows: Vec3::from(root), ..SkinLook::shade(depth) };
        let look = if man { SkinLook { blush: 0.16, liner: 0.0, shadow: 0.06, lip_color: 0.42, moles: 0.6, stubble: 1.0, ..look } } else { look };
        let t = Instant::now();
        // (the head's tiles twice as fine)
        let skins: Vec<Material> = tiles.iter().map(|(tile, tris)| Material { clear_coat: 0.14, ..portrait::skin_material(&mut r, &paint_skin(&body, *tile, tris, &look, if tile.0 == 0 && tile.1 % 2 == 0 { head } else { size })).unwrap() }).collect();
        println!("skin painted on {} pictures in {:.1} s", tiles.len(), t.elapsed().as_secs_f32());
        let iris = r.add_texture(&portrait::iris_picture(1024, Vec3::from(eyes[0]), Vec3::from(eyes[1])), 1024, 1024).unwrap();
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
        // a beauty light: one key high to the side that casts the hair's shadow, soft fill, a clear rim, a darker room
        scene.sun = Some(Sun { direction: vec3(0.30, 0.80, -0.52).normalize(), color: [1.0, 0.95, 0.89], intensity: 2.6 });
        for (l, k) in scene.lights.iter_mut().zip([1.35f32, 0.85, 0.22, 0.9, 0.7]) {
            l.intensity *= k;
        }
        for o in &mut scene.objects {
            o.material.color = [0.028, 0.029, 0.036, 1.0];
        }
        let place = to_world() * Mat4::from_translation(Vec3::Y * lift);
        let mut face = Vec3::ZERO;
        for (k, (p, m)) in body.parts.iter().zip(&meshes).enumerate() {
            let mut put = |m: &MeshData, material: Material| scene.objects.push(Object { mesh: r.add_mesh(m).unwrap(), transform: place, material });
            if p.eye {
                face += body.eye(k, &s, &body.stand).0 * 0.5;
            } else if k == 0 {
                for ((tile, tris), skin) in tiles.iter().zip(&skins) {
                    put(&Body::piece(m, *tile, tris), *skin);
                }
            } else {
                put(m, Material { color: [0.030, 0.033, 0.042, 1.0], roughness: 0.82, kind: MaterialKind::Cloth, scatter: [0.05, 0.05, 0.06], ..Material::default() });
            }
        }
        let lash = if man { 0.5 } else { 1.0 };
        let hair = |root: [f32; 3], tip: [f32; 3], rough: f32| Material { color: [root[0], root[1], root[2], 1.0], scatter: tip, roughness: rough, kind: MaterialKind::Strands, clear_coat: 1.0, through: 0.5, double_sided: true, ..Material::default() };
        let face = place.transform_point3(face) - Vec3::Z * 0.025;
        for (view, eye, to, fov) in [("body", vec3(1.5, -5.4, 1.15), vec3(0.0, 0.0, 0.86), 19.5), ("face", face + vec3(0.36, -1.62, 0.03), face - Vec3::Z * 0.004, 12.6), ("front", face + vec3(0.0, -1.75, 0.0), face - Vec3::Z * 0.004, 11.4), ("skin", face + vec3(0.30, -1.0, 0.03), face + vec3(0.012, 0.0, 0.0), 5.0)] {
            if !view_only.is_empty() && !view_only.split(',').any(|x| x == view) || view_only.is_empty() && (view == "skin" || view == "front") && name != "maren" && name != "corin" {
                continue;
            }
            scene.camera = studio::look(eye, to, fov);
            let worn = scene.objects.len();
            let seen = place.inverse().transform_point3(eye);
            for k in (0..body.parts.len()).filter(|k| body.parts[*k].eye) {
                let (at, radius, turn) = body.eye(k, &s, &body.stand);
                let to = turn.inverse() * (seen - at).normalize();
                let gaze = turn * vec3((to.x * 0.86).clamp(-0.45, 0.45) + at.x.signum() * 0.02, to.y.clamp(-0.2, 0.2), to.z.max(0.4));
                let e = portrait::eye(at, radius, gaze, &Sculpt::default());
                for (m, material) in [
                    (&e.ball, Material { texture: Some(iris), roughness: 0.45, kind: MaterialKind::Eye, color: [0.72, 0.71, 0.70, 1.0], ..Material::default() }),
                    (&e.dome, Material { color: [0.0, 0.0, 0.0, 0.01], roughness: 0.12, kind: MaterialKind::Glass, clear_coat: 0.6, no_shadow: true, ..Material::default() }),
                    (&e.film, Material { color: [0.0, 0.0, 0.0, 0.01], roughness: 0.42, kind: MaterialKind::Glass, clear_coat: 0.04, no_shadow: true, ..Material::default() }),
                ] {
                    scene.objects.push(Object { mesh: r.add_mesh(m).unwrap(), transform: place, material });
                }
            }
            // (how much of her one drawn pixel covers)
            let pixel = eye.distance(to) * (fov.to_radians() * 0.5).tan() / (h * over.max(2) / 2) as f32;
            for (sort, wide, look) in [(style, 0.000_16f32, hair(root, tip, 0.21)), ("lash", 0.000_10 * lash, hair([0.010 / lash, 0.006 / lash, 0.005 / lash], [0.006, 0.004, 0.004], 0.7)), ("brow", 0.000_085, hair(root.map(|x| x * 1.1), tip, 0.6))] {
                let w = wide.max(pixel * 1.1);
                let m = body.strands(sort, &s, &body.stand, w, (w * 0.16).max(pixel), (wide / w).sqrt(), seen);
                scene.objects.push(Object { mesh: r.add_mesh(&m).unwrap(), transform: place, material: look });
            }
            let px = studio::shoot(&mut r, &scene, w, h, over).unwrap();
            scene.objects.truncate(worn);
            image::save_buffer(format!("{out}/{name}-{view}.png"), &px, w, h, image::ColorType::Rgba8).unwrap();
        }
    }
}
