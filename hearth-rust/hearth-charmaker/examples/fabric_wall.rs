//! Test cloths: each fabric draped over a ball on a stand, drawn up close in the studio.
//! `fabric_wall OUT_FOLDER [name,name...] [WxH]`; FLAT=1 saves each fabric's pictures too.
use std::time::Instant;

use glam::{Vec3, vec2, vec3};
use hearth_charmaker::{fabric::*, human::to_world, studio, tailor::*};
use hearth_render::{Material, Object, Renderer, shapes};

fn main() {
    let arg = |k: usize| std::env::args().nth(k);
    let out = arg(1).unwrap_or("wall".into());
    let want: Vec<String> = arg(2).map(|s| s.split(',').map(str::to_string).collect()).unwrap_or_default();
    let (w, h) = arg(3).and_then(|s| s.split_once('x').map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap()))).unwrap_or((900u32, 900u32));
    std::fs::create_dir_all(&out).unwrap();
    let black = [0.0; 3];
    let all: Vec<(&str, Fabric, f32, [f32; 3], f32, f32)> = vec![
        ("linen", linen(), 0.0, [0.05; 3], 0.35, 0.12),
        ("wool", wool(vec3(0.022, 0.085, 0.095), vec3(0.016, 0.055, 0.07)), 0.0, [0.02, 0.04, 0.04], 0.0, 0.3),
        ("satin", satin(512, vec3(0.115, 0.006, 0.014), vec3(0.07, 0.004, 0.012), 0.40), 0.9, black, 0.05, 0.12),
        ("knit", knit(512, 8, 0, 0.0032, Yarn { warp: vec3(0.33, 0.28, 0.23), weft: vec3(0.24, 0.2, 0.17), full: 1.0, uneven: 0.6, twist: 1.0, rough: 0.9 }), 0.0, [0.07; 3], 0.0, 0.25),
        ("leather", leather(512, 0.04, 0.0012, vec3(0.13, 0.052, 0.022), 0.6, 0.46), 0.0, black, 0.0, 0.75),
        ("lace", lace(1024, vec3(0.62, 0.58, 0.50)), 0.0, [0.04; 3], 0.5, 0.08),
    ];
    let mut r = Renderer::headless(w, h).expect("a graphics card (or lavapipe)");
    // a ball on a stand
    let ball = Sheet::grid(64, 33, true, |i, j| { let (a, b) = (i as f32 / 64.0 * std::f32::consts::TAU, j as f32 / 32.0 * std::f32::consts::PI); vec3(b.sin() * a.cos(), b.cos(), b.sin() * a.sin()) * 0.11 + Vec3::Y * 1.0 }, |_, _| vec2(0.0, 0.0));
    let solid = Field::new(&ball.points, &ball.tris, 0.005, 0.03, 0.30);
    for (name, f, silky, fuzz, through, stiff) in all {
        if !want.is_empty() && !want.iter().any(|x| x == name) {
            continue;
        }
        let t = Instant::now();
        let n = 64;
        let size = 0.54;
        let at = |i: usize| (i as f32 / (n - 1) as f32 - 0.5) * size;
        let turn = |x: f32, z: f32| vec3(x * 0.8 - z * 0.6, 1.125, x * 0.6 + z * 0.8);
        let sheet = Sheet::grid(n, n, false, |i, j| turn(at(i), -at(j)) , |i, j| vec2(at(i), at(j)));
        let drape = Drape { stiff, own_gap: 0.004, friction: 0.4, ..Drape::default() };
        let mut hang = Hang::new(sheet, drape, |_, _, d| d);
        hang.run(&solid, 1.6, 10, 0.03);
        let mut hang = hang.finer(Drape { own_gap: 0.0025, ..drape });
        hang.run(&solid, 0.5, 10, 0.08);
        let mut done = hang.sheet;
        done.soften(0.5, 10);
        done.ease_weave(12);
        let done = done.finer().finer();
        println!("{name}: {} triangles, {:.1} s", done.tris.len(), t.elapsed().as_secs_f32());
        let mut scene = studio::scene(&mut r, vec3(0.0, 0.0, 0.98)).unwrap();
        let mat = studio::cloth_material(&mut r, &f, silky, fuzz, through).unwrap();
        let mesh = r.add_mesh(&done.mesh(f.tile)).unwrap();
        scene.objects.push(Object { mesh, transform: to_world(), material: mat });
        let ball_mesh = r.add_mesh(&shapes::sphere(48, 64)).unwrap();
        scene.objects.push(Object { mesh: ball_mesh, transform: glam::Mat4::from_translation(vec3(0.0, 0.0, 1.0)) * glam::Mat4::from_scale(Vec3::splat(0.1092)), material: Material { color: [0.55, 0.33, 0.25, 1.0], roughness: 0.6, ..Material::default() } });
        for (k, eye, to, fov) in [("whole", vec3(0.0, -0.95, 1.12), vec3(0.0, 0.0, 0.93), 28.0), ("close", vec3(-0.10, -0.55, 1.10), vec3(-0.03, -0.09, 0.98), 15.0)] {
            scene.camera = studio::look(eye, to, fov);
            let t = Instant::now();
            let px = studio::shoot(&mut r, &scene, w, h, 2).unwrap();
            image::save_buffer(format!("{out}/{name}-{k}.png"), &px, w, h, image::ColorType::Rgba8).unwrap();
            println!("  drawn in {:.1} s", t.elapsed().as_secs_f32());
        }
    }
}
