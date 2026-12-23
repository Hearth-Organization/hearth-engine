//! One of `hearth_game::grand`'s great buildings on its own in the evening light, from a few sides, to look at while
//! it's being built.
//!
//!     cargo run --release -p hearth-game --example grand_view -- bridge|gate|castle|arcade out-folder [view ...]
//!
//! SIZE=1280x720 sets the pictures' size.

use glam::{Mat4, Quat, Vec3};
use hearth_game::town::{Building, Pictures, Surface};
use hearth_game::grand;
use hearth_render::{Camera, Fog, Material, MaterialKind, Object, PointLight, Post, Renderer, Scene, Sky, Sun};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let what = args.get(1).cloned().unwrap_or_else(|| "castle".into());
    let out = std::path::PathBuf::from(args.get(2).cloned().unwrap_or_else(|| "grand-view".into()));
    let only: Vec<String> = args.iter().skip(3).cloned().collect();
    std::fs::create_dir_all(&out).expect("the pictures' folder");
    let (w, h) = std::env::var("SIZE").ok().and_then(|v| v.split_once('x').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))).unwrap_or((1920u32, 1080u32));
    // each building, how high its ground (or water) is, and where to look from: name, eye, target, field of view
    type Views = Vec<(&'static str, Vec3, Vec3, f32)>;
    let v = Vec3::new;
    let mut lamps: Vec<Vec3> = Vec::new();
    let mut tints: Vec<(Surface, [f32; 3])> = Vec::new();
    let (b, ground, views): (Building, f32, Views) = match what.as_str() {
        "bridge" => {
            lamps = grand::great_bridge_lanterns(130.0, 11.0, 6);
            (
                grand::great_bridge(130.0, 11.0, 12.0, 6),
                -12.0,
                vec![("three-quarter", v(-14.0, -44.0, 9.0), v(56.0, 4.0, -5.0), 48.0), ("arch", v(38.0, -30.0, -7.5), v(56.0, 0.0, -4.5), 50.0), ("deck", v(6.0, -1.5, 2.3), v(60.0, 0.8, 1.2), 60.0), ("side", v(65.0, -115.0, 2.0), v(65.0, 0.0, -4.0), 52.0)],
            )
        }
        "gate" => (grand::great_gate(3), 0.0, vec![("front", v(-20.0, -62.0, 11.0), v(0.0, 0.0, 22.0), 50.0), ("close", v(-4.0, -24.0, 2.0), v(1.0, 0.0, 11.5), 62.0), ("top", v(24.0, -42.0, 32.0), v(0.0, 2.0, 25.0), 48.0), ("back", v(26.0, 58.0, 14.0), v(0.0, 0.0, 21.0), 50.0)]),
        "ship" => (grand::harbor::tall_ship(3, 46.0, std::env::var("FURLED").is_err()), 0.0, vec![("front", v(50.0, -52.0, 14.0), v(0.0, 0.0, 15.0), 46.0), ("back", v(-52.0, -34.0, 10.0), v(0.0, 0.0, 14.0), 46.0)]),
        "crane" => (grand::harbor::crane(3), 0.0, vec![("front", v(16.0, -20.0, 5.0), v(0.0, -2.0, 7.0), 46.0)]),
        "light" => (grand::harbor::great_light(3), 0.0, vec![("front", v(50.0, -110.0, 12.0), v(0.0, 0.0, 38.0), 46.0)]),
        p if grand::palaces::Order::named(p).is_some() => (
            grand::palaces::palace(grand::palaces::Order::named(p).unwrap(), 5),
            0.0,
            vec![("front", v(-60.0, -235.0, 22.0), v(0.0, 0.0, 46.0), 38.0), ("below", v(-34.0, -112.0, 6.0), v(2.0, 0.0, 42.0), 60.0), ("right", v(190.0, -150.0, 90.0), v(0.0, 0.0, 40.0), 38.0)],
        ),
        // a monsters' lair: `lair:warcamp`
        l if l.strip_prefix("lair:").and_then(hearth_game::lairs::Kind::named).is_some() => {
            let made = hearth_game::lairs::lair(hearth_game::lairs::Kind::named(&l[5..]).unwrap(), 5, 1.0);
            let q = made.radius;
            tints = made.tints;
            (made.building, 0.0, vec![("front", v(-q * 1.1, -q * 2.7, q * 1.15), v(0.0, 0.0, 1.0), 40.0), ("near", v(-q * 0.15, -q * 1.5, 2.6), v(0.0, 0.0, 2.4), 60.0)])
        }
        // something hidden: `egg:lone-door`
        e if e.strip_prefix("egg:").is_some_and(|n| hearth_game::lairs::eggs::egg(n, 3).is_some()) => {
            let made = hearth_game::lairs::eggs::egg(&e[4..], 3).unwrap();
            let q = made.radius.max(3.0);
            let h = made.building.parts.iter().flat_map(|(_, m)| &m.vertices).map(|v| v.pos[2]).fold(0.0f32, f32::max);
            tints = made.tints;
            let far = (q * 2.1).max(h * 1.35);
            (made.building, 0.0, vec![("front", v(-far * 0.45, -far, h * 0.55 + 1.2), v(0.0, 0.0, h * 0.42), 46.0)])
        }
        "arcade" => (grand::arcade_wall(v(-45.0, 0.0, 14.0), v(20.0, 0.0, 14.0), 14.0), 0.0, vec![("front", v(-30.0, -40.0, 8.0), v(-8.0, 0.0, 7.0), 50.0), ("back", v(20.0, 40.0, 24.0), v(-8.0, 0.0, 7.0), 50.0)]),
        _ => (
            grand::grand_castle(5),
            0.0,
            vec![("front", v(-60.0, -235.0, 22.0), v(0.0, 0.0, 56.0), 42.0), ("below", v(-34.0, -112.0, 6.0), v(2.0, 0.0, 47.0), 60.0), ("right", v(190.0, -150.0, 70.0), v(0.0, 0.0, 46.0), 42.0), ("back", v(-150.0, 190.0, 90.0), v(0.0, 0.0, 44.0), 42.0), ("rose", v(-12.0, -78.0, 44.0), v(0.0, -10.0, 45.0), 46.0), ("top", v(-55.0, -75.0, 98.0), v(0.0, 10.0, 88.0), 42.0)],
        ),
    };
    let tris: usize = b.parts.iter().map(|(_, m)| m.indices.len() / 3).sum();
    for (s, m) in &b.parts {
        println!("{s:?}: {} triangles", m.indices.len() / 3);
    }
    println!("{what}: {tris} triangles in all");
    if only.iter().any(|v| v == "count") {
        return;
    }
    let mut r = Renderer::headless(w, h).expect("a graphics card (or lavapipe)");
    let mut objs = Vec::new();
    let pics = Pictures::make(1024);
    let toon = |c: [f32; 3]| Material { color: [c[0], c[1], c[2], 1.0], roughness: 0.9, kind: MaterialKind::Toon, shade: Some([0.62, 0.62, 0.82]), ..Material::default() };
    for (s, m) in &b.parts {
        let rgba = &pics.pictures.iter().find(|(k, _)| k == s).expect("its picture").1;
        let t = r.add_texture(rgba, pics.size, pics.size).expect("a picture");
        let mut mat = Material { texture: Some(t), ..toon(if let Some(t) = tints.iter().find(|t| t.0 == *s) { t.1 } else { match s { Surface::Slate => [0.95, 1.40, 2.25], Surface::Stone => [1.0, 0.95, 0.88], _ => [1.0; 3] } }) };
        if s.glows() {
            mat.emissive = [0.85, 0.62, 0.32];
            mat.emissive_map = Some(t);
        }
        if *s == Surface::Gold {
            mat.emissive = [0.16, 0.11, 0.04];
        }
        objs.push(Object { mesh: r.add_mesh(m).expect("a part"), transform: Mat4::IDENTITY, material: mat });
    }
    let plane = r.add_mesh(&hearth_render::shapes::plane(1.0)).expect("the ground");
    let floor = if what == "bridge" { [0.05, 0.22, 0.30] } else { [0.24, 0.42, 0.16] };
    objs.push(Object { mesh: plane, transform: Mat4::from_scale_rotation_translation(Vec3::new(3000.0, 3000.0, 1.0), Quat::IDENTITY, Vec3::Z * (ground - 0.02)), material: Material { ink: false, ..toon(floor) } });
    for (name, eye, target, fov) in views {
        if !only.is_empty() && !only.iter().any(|v| v == name) {
            continue;
        }
        let scene = Scene {
            camera: Camera { eye, target, fov, near: 0.3, far: 6000.0, ..Camera::default() },
            // the evening sun low on the left, as in the target picture
            sun: Some(Sun { direction: Vec3::new(0.62, 0.52, -0.42).normalize(), color: [1.0, 0.83, 0.62], intensity: 3.1 }),
            ambient: [0.36, 0.34, 0.43],
            sky: Some(Sky { zenith: [0.10, 0.28, 0.66], horizon: [1.0, 0.72, 0.58], ground: [0.3, 0.3, 0.25], physical: false, stars: 0.0, clouds: 0.6, moon: 0.0 }),
            fog: Some(Fog { color: [0.95, 0.76, 0.66], density: 0.00012, height_falloff: 0.004, base_height: 0.0, max: 0.4, sun_glow: 0.3 }),
            lights: lamps.iter().take(24).map(|p| PointLight { position: *p, color: [1.0, 0.72, 0.36], intensity: 5.0, range: 9.0, spot: None, shadows: false, size: 0.1, along: Vec3::ZERO, across: Vec3::ZERO }).collect(),
            shadows: true,
            ray_tracing: false,
            exposure: 1.0,
            objects: objs.clone(),
            post: Post { ink: 1.0, flat_tone: true, bloom: 0.12, bloom_threshold: 0.9, saturation: 1.12, contrast: 1.05, smooth_edges: true, ..Post::default() },
            ..Scene::default()
        };
        let img = r.render(&scene).expect("a frame");
        let f = out.join(format!("{}-{name}.png", what.replace(':', "-")));
        image::save_buffer(&f, &img, w, h, image::ColorType::Rgba8).expect("saving");
        println!("saved {}", f.display());
    }
}
