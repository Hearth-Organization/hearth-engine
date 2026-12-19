//! Heavy models, measured: nine copies of a 1.2-million-triangle rock (a still model, like a statue or a prop made
//! in Hearth Forge) seen from close up to far away, drawn whole ("before") or the way Hearth Engine draws heavy
//! models now ("after": big still parts the Nanite-style way, bending parts with their LODs). For each distance it
//! prints the triangles drawn and the time a frame took, and saves a picture.
//!
//!     cargo run --release --example heavy -- after shots-after
//!     HEARTH_DETAIL=off cargo run --release --example heavy -- before shots-before

use glam::{Quat, Vec3};
use hearth_assets::{MaterialAsset, MeshAsset, ModelFile, NodeAsset};
use hearth_game::{models, Game, SunLight, View};
use hearth_world::Transform;
use hearth_render::shapes;

/// A lumpy rock of about 1.2 million triangles (a ball pushed in and out by a few waves).
fn rock() -> hearth_render::MeshData {
    let mut m = shapes::sphere(600, 1000);
    for v in &mut m.vertices {
        let p = Vec3::from(v.pos);
        let bump = 1.0 + 0.12 * (p.x * 7.0).sin() * (p.y * 5.0).cos() + 0.05 * (p.z * 23.0 + p.x * 11.0).sin() + 0.02 * (p.y * 61.0).sin() * (p.z * 47.0).cos();
        v.pos = (p * bump * Vec3::new(1.0, 0.8, 1.1)).to_array();
    }
    // normals again from the triangles
    let mut n = vec![Vec3::ZERO; m.vertices.len()];
    for t in m.indices.chunks(3) {
        let (a, b, c) = (Vec3::from(m.vertices[t[0] as usize].pos), Vec3::from(m.vertices[t[1] as usize].pos), Vec3::from(m.vertices[t[2] as usize].pos));
        let f = (b - a).cross(c - a);
        for &i in t {
            n[i as usize] += f;
        }
    }
    for (v, n) in m.vertices.iter_mut().zip(n) {
        v.normal = n.normalize_or_zero().to_array();
    }
    m
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mode = args.get(1).cloned().unwrap_or_else(|| "after".into());
    let out = std::path::PathBuf::from(args.get(2).cloned().unwrap_or_else(|| format!("heavy-{mode}")));
    std::fs::create_dir_all(&out).expect("the pictures' folder");
    let (w, h) = (960u32, 540u32);
    let mut r = hearth_render::Renderer::headless(w, h).expect("a graphics card (or lavapipe)");
    let mut game = Game::new("heavy");
    let t = std::time::Instant::now();
    let mesh = rock();
    let tris = mesh.indices.len() / 3;
    let file = ModelFile {
        meshes: vec![MeshAsset { name: "Rock".into(), parts: vec![(mesh, Some(0))], morphs: vec![] }],
        materials: vec![MaterialAsset { color: [0.55, 0.5, 0.45, 1.0], roughness: 0.85, ..MaterialAsset::default() }],
        nodes: vec![NodeAsset { name: "Rock".into(), translation: Vec3::ZERO, rotation: Quat::IDENTITY, scale: Vec3::ONE, mesh: Some(0), skin: None, light: None, children: vec![] }],
        roots: vec![0],
        ..ModelFile::default()
    };
    let (mut model, notes) = models::upload(&mut r, file);
    model.settings.lods = mode != "before";
    println!("{mode}: one rock of {tris} triangles, ready in {:.1} s {notes:?}", t.elapsed().as_secs_f32());
    for x in -1..=1 {
        for y in -1..=1 {
            let e = game.world.spawn_named("Rock", Transform::at(Vec3::new(x as f32 * 3.0, y as f32 * 3.0, 1.0)));
            models::instantiate(&mut game.world, &model, e).expect("placing a rock");
        }
    }
    let sun = game.world.spawn_named("Sun", Transform { rotation: Quat::from_rotation_x(-0.6) * Quat::from_rotation_z(0.5), ..Transform::default() });
    game.world.insert(sun, SunLight { intensity: 4.0, ..SunLight::default() });
    let cam = game.world.spawn_named("Camera", Transform::default());
    game.world.insert(cam, View::default());
    let mut shooter = hearth_game::ui::Shooter::new(&mut r);
    println!("{:>9} {:>14} {:>10}", "distance", "triangles", "ms/frame");
    for d in [4.0f32, 12.0, 40.0, 120.0] {
        if let Some(tr) = game.world.get_mut::<Transform>(cam) {
            // the camera looks along +Y (Z up); tipped down at the rocks
            *tr = Transform { translation: Vec3::new(0.0, -d, 1.0 + d * 0.35), rotation: Quat::from_rotation_x(-(0.35f32).atan()), ..Transform::default() };
        }
        // settle (pages streaming in, shadows) then time
        let _ = shooter.shoot(&mut game, &mut r, 6);
        let t = std::time::Instant::now();
        let frames = 8;
        let rgba = shooter.shoot(&mut game, &mut r, frames).expect("frames");
        let ms = t.elapsed().as_secs_f32() * 1000.0 / frames as f32;
        println!("{d:>8}m {:>14} {ms:>10.1}", r.last_triangles);
        image::save_buffer(out.join(format!("{d:03}m.png")), &rgba, w, h, image::ColorType::Rgba8).expect("saving");
    }
}
