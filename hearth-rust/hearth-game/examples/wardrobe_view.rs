//! The cut wardrobe (`hearth_charmaker::garments`) on a body, a row of people in it, to look at while it's being made.
//!
//!     cargo run --release -p hearth-game --example wardrobe_view -- base.vrm out.png w|m "shirt+trousers+boots" "gown+shoes" ...
//!
//! SIZE=1920x1080; BACK=1 from behind; NEAR=1 only their upper halves; HAIR=donor.vrm.

use glam::{Mat4, vec3};
use hearth_game::creator::{Character, Hero, slot};
use hearth_render::{Camera, Material, MaterialKind, Object, Renderer, Scene, Sky, Sun, shapes};

/// `-- weapons out.png swords1 axes3 ...`: weapons standing in a row.
fn rack(a: &[String]) {
    let (w, h) = std::env::var("SIZE").ok().and_then(|v| v.split_once('x').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))).unwrap_or((1920u32, 1080u32));
    let mut r = Renderer::headless(w, h).expect("a graphics card (or lavapipe)");
    let mut scene = Scene::default();
    let hex = |h: u32| [16, 8, 0].map(|s| (((h >> s) & 255) as f32 / 255.0).powf(2.2));
    let gap: f32 = std::env::var("GAP").ok().and_then(|v| v.parse().ok()).unwrap_or(0.26);
    let n = a.len();
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for (i, name) in a.iter().enumerate() {
        let file = hearth_charmaker::garments::model(&hearth_charmaker::weapons::weapon(name, std::env::var("SHEATHED").is_ok()), name);
        let x = (i as f32 - (n as f32 - 1.0) / 2.0) * gap;
        let turn = Mat4::from_translation(vec3(x, 0.0, 0.0)) * Mat4::from_rotation_z(0.45) * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2);
        let dyes = hearth_game::creator::dyes_of(&file);
        for (d, m) in &file.meshes[0].parts {
            let m = &file.materials[m.unwrap()];
            d.vertices.iter().for_each(|v| { lo = lo.min(v.pos[1]); hi = hi.max(v.pos[1]); });
            let img = &file.images[m.texture.unwrap()];
            let t = r.add_texture(&img.rgba, img.width, img.height).unwrap();
            let dye = dyes.get(&m.name.to_ascii_lowercase()).map(|d| hearth_render::Dye { to: hearth_render::DyeTo::Color(if let hearth_render::DyeTo::Person(k) = d.to { hex([0, 0, 0, 0xd8c8a0, [0x2f5288u32, 0x9a2f2a, 0x3a6a48, 0x5a3a7a][i % 4], 0, 0x5a3820, 0][k as usize]) } else { [0.5; 3] }), ..*d });
            let mesh = r.add_mesh(d).unwrap();
            scene.objects.push(Object { mesh, transform: turn, material: Material { color: [1.0; 4], texture: Some(t), emissive: m.emissive, emissive_map: m.emissive_map.map(|_| t), kind: MaterialKind::Toon, roughness: 1.0, double_sided: true, shade: m.toon.as_ref().map(|t| t.shade), dye, ..Default::default() } });
        }
    }
    let mid = (lo + hi) / 2.0;
    let fov: f32 = 20.0;
    let need = ((hi - lo) / 2.0).max(n as f32 * gap / 2.0 * h as f32 / w as f32) * 1.06;
    scene.camera = Camera { eye: vec3(0.0, -need / (fov.to_radians() / 2.0).tan(), mid), target: vec3(0.0, 0.0, mid), fov, ..Default::default() };
    scene.sun = Some(Sun { direction: vec3(0.45, 0.75, -0.62).normalize(), color: [1.0, 0.95, 0.88], intensity: 1.7 });
    scene.sky = Some(Sky { zenith: [0.30, 0.32, 0.42], horizon: [0.52, 0.50, 0.58], ground: [0.30, 0.28, 0.32], physical: false, stars: 0.0, clouds: 0.0, moon: 0.0 });
    scene.ambient = [0.30, 0.30, 0.36];
    for _ in 0..3 {
        let _ = r.render(&scene);
    }
    let img = r.render(&scene).expect("a picture");
    image::save_buffer(&a_out(), &img, w, h, image::ColorType::Rgba8).expect("saving");
}

fn a_out() -> String {
    std::env::args().nth(2).unwrap()
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a[1] == "weapons" {
        return rack(&a[3..]);
    }
    let man = a[3] == "m";
    let sets: Vec<Vec<&str>> = a[4..].iter().map(|s| s.split('+').collect()).collect();
    let body = if man { "height=0.98,head=0.900,neck=1.060,neck_width=1.10,legs=1.080,shoulders=1.150,chest=1.05,waist=1.040,hips=0.920,bust=0.6,muscle=1.1" } else { "height=1.04,head=0.900,neck=1.050,legs=1.100,shoulders=1.060,waist=0.950,bust=0.95" };
    let c = Character { base: a[1].clone(), body: body.into(), outfit: std::env::var("SKIN").map(|h| format!("skin:{h}")).unwrap_or_default(), hair: std::env::var("HAIR").map(|h| format!("file:{h}")).unwrap_or_default(), ..Default::default() };
    let names: Vec<&str> = sets.iter().flatten().copied().collect();
    let t = std::time::Instant::now();
    let file = Hero::with_wardrobe(&c, man, &names).expect("the wardrobe");
    println!("cut in {:.1} s", t.elapsed().as_secs_f32());
    for m in &file.meshes {
        for (d, mat) in &m.parts {
            let n = mat.map(|m| file.materials[m].name.clone()).unwrap_or_default();
            if n.starts_with("Cut_") || n.contains("SKIN") {
                println!("{n}: {} triangles", d.indices.len() / 3);
            }
        }
    }
    let (w, h) = std::env::var("SIZE").ok().and_then(|v| v.split_once('x').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))).unwrap_or((1920u32, 1080u32));
    let mut r = Renderer::headless(w, h).expect("a graphics card (or lavapipe)");
    let mut hero = Hero::for_wardrobe(&mut r, file, &mut Default::default()).expect("a person");
    let walk = std::env::var("WALK").is_ok();
    for _ in 0..if walk { 40 } else { 2 } {
        hero.step(1.0 / 30.0, if walk { 1.3 } else { 0.0 }, 0.0);
    }
    let hex = |h: u32| [16, 8, 0].map(|s| (((h >> s) & 255) as f32 / 255.0).powf(2.2));
    let cloths = [(0x3a5a8au32, 0xd8c8a0u32, 0x4a3a2cu32), (0x8a3a34, 0x3a4048, 0x2c2a30), (0x5a7048, 0xe0d0b0, 0x5a4a3a), (0xb08a48, 0x6a2c38, 0x3a4250), (0x6a5078, 0xc8b0d0, 0x30382c), (0x4a7078, 0xd89060, 0x4a3a2c), (0xa86a50, 0x40505a, 0x5a4a3a), (0x3a4048, 0xa03a3a, 0x2c2a30)];
    let mut scene = Scene::default();
    let back = std::env::var("BACK").is_ok();
    let near = std::env::var("NEAR").is_ok();
    let gap = 0.92;
    for (i, set) in sets.iter().enumerate() {
        let (m, s, b) = cloths[i % cloths.len()];
        let mut colors = [[0.5; 3]; 8];
        for (k, v) in [(slot::SKIN, 0xf4d0b4), (slot::HAIR, [0x4a3020u32, 0xb88048, 0x2a1e1a, 0xa84a28][i % 4]), (slot::EYES, 0x4a7a4e), (slot::CLOTH, m), (slot::SECOND, s), (slot::BOTTOM, b), (slot::SHOES, 0x5a3820), (slot::HORNS, 0x222222)] {
            colors[k as usize] = hex(v);
        }
        let covers: Vec<&str> = set.iter().filter_map(|n| hearth_charmaker::garments::item(n)).flat_map(|it| it.covers).collect();
        let own: Vec<_> = hero.part_names().map(|(m, _)| m).collect();
        let x = (i as f32 - (sets.len() as f32 - 1.0) / 2.0) * gap;
        let yaw = if back { std::f32::consts::FRAC_PI_2 } else { -std::f32::consts::FRAC_PI_2 } + 0.28;
        scene.skinned.extend(hero.parts_worn(vec3(x, 0.0, 0.0), yaw, 0.0, [1.0, 1.0], &colors, &|k, name| {
            let on = if let Some(rest) = name.strip_prefix("cut_") { set.contains(&rest.split('_').next().unwrap_or("")) } else if let Some((_, z)) = name.split_once("_zone_") { !covers.contains(&z) } else if name.contains("hair") && (covers.contains(&"hair") || std::env::var("BALD").is_ok()) { false } else { true };
            on.then(|| own[k])
        }));
    }
    let floor = r.add_mesh(&shapes::cube()).unwrap();
    scene.objects.push(Object { mesh: floor, transform: Mat4::from_scale_rotation_translation(vec3(40.0, 40.0, 0.1), Default::default(), vec3(0.0, 0.0, -0.05)), material: Material { color: [0.42, 0.40, 0.48, 1.0], kind: MaterialKind::Toon, roughness: 0.9, ink: false, shade: Some([0.7, 0.66, 0.8]), ..Default::default() } });
    let wide = if std::env::var("FEET").is_ok() { 0.7 } else { sets.len() as f32 * gap };
    let feet = std::env::var("FEET").is_ok();
    let (tz, tall) = if feet { (0.16, 0.42) } else if near { (1.38, 0.95) } else { (0.93, 2.1) };
    let fov: f32 = 24.0;
    let need = (tall / 2.0f32).max(wide / 2.0 * h as f32 / w as f32) * 1.02;
    let dist = need / (fov.to_radians() / 2.0).tan();
    scene.camera = Camera { eye: vec3(0.0, -dist, tz + 0.12), target: vec3(0.0, 0.0, tz), fov, ..Default::default() };
    scene.sun = Some(Sun { direction: vec3(0.45, 0.75, -0.62).normalize(), color: [1.0, 0.95, 0.88], intensity: 1.5 });
    scene.sky = Some(Sky { zenith: [0.30, 0.32, 0.42], horizon: [0.52, 0.50, 0.58], ground: [0.30, 0.28, 0.32], physical: false, stars: 0.0, clouds: 0.0, moon: 0.0 });
    scene.ambient = [0.26, 0.26, 0.32];
    let img = r.render(&scene).expect("a picture");
    let img = { for _ in 0..3 { let _ = r.render(&scene); } r.render(&scene).unwrap_or(img) };
    image::save_buffer(&a[2], &img, w, h, image::ColorType::Rgba8).expect("saving");
}
