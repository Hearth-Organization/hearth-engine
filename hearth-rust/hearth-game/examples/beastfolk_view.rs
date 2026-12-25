//! Monster people in the wardrobe everyone else wears, side by side, to see that it fits them.
//!
//!     cargo run --release -p hearth-game --example beastfolk_view -- people.json out.png
//!
//! people.json: [{"base": vrm, "beast": glb, "man": true, "body": spec, "hair": "file:…", "skin": "#7bb234", "eyes", "hair_color", "wear": ["shirt1+trousers2+boots3", …]}…]
//! (each `wear` is that one standing in the row once). SIZE=1920x1080; TURN=0.28; WALK=1.

use glam::{Mat4, vec3};
use hearth_game::creator::{Character, Hero, slot};
use hearth_render::{Camera, Material, MaterialKind, Object, Renderer, Scene, Sky, Sun, shapes};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let people: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(&a[1]).expect("people.json")).expect("a list of people");
    let (w, h) = std::env::var("SIZE").ok().and_then(|v| v.split_once('x').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))).unwrap_or((1920u32, 1080u32));
    let num = |k: &str, d: f32| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    let mut r = Renderer::headless(w, h).expect("a graphics card (or lavapipe)");
    let linear = |s: &str| { let v = u32::from_str_radix(s.trim_start_matches('#'), 16).unwrap_or(0x808080); [16, 8, 0].map(|k| (((v >> k) & 255) as f32 / 255.0).powf(2.2)) };
    let cloths = [("#5a4632", "#b8a888", "#3e4a3a"), ("#6a2f2c", "#c8b090", "#33333c"), ("#3a5470", "#d8c8a0", "#463a30"), ("#4e5a34", "#c0a878", "#3a3230")];
    let mut scene = Scene::default();
    let gap = num("GAP", 1.05);
    let all: usize = people.iter().map(|p| p["wear"].as_array().map_or(1, |w| w.len())).sum();
    let mut at = 0;
    for p in &people {
        let get = |k: &str| p[k].as_str().unwrap_or("").to_string();
        let sets: Vec<Vec<String>> = p["wear"].as_array().into_iter().flatten().map(|s| s.as_str().unwrap_or("").split('+').filter(|x| !x.is_empty()).map(str::to_string).collect()).collect();
        let man = p["man"].as_bool().unwrap_or(true);
        let c = Character { base: get("base"), body: get("body"), beast: get("beast"), hair: get("hair"), outfit: get("skins"), ..Default::default() };
        let names: Vec<&str> = sets.iter().flatten().map(|s| s.as_str()).collect();
        let file = match Hero::with_wardrobe(&c, man, &names) {
            Ok(f) => f,
            Err(e) => { eprintln!("{}: {e}", get("name")); at += sets.len(); continue }
        };
        let mut hero = Hero::for_wardrobe(&mut r, file, &mut Default::default()).expect("a person");
        let walk = std::env::var("WALK").is_ok();
        for _ in 0..if walk { 40 } else { 2 } {
            hero.step(1.0 / 30.0, if walk { 1.3 } else { 0.0 }, 0.0);
        }
        let own: Vec<_> = hero.part_names().map(|(m, _)| m).collect();
        for (i, set) in sets.iter().enumerate() {
            let (m, s, b) = cloths[(at + i) % cloths.len()];
            let mut colors = [[0.5; 3]; 8];
            for (k, v) in [(slot::SKIN, get("skin")), (slot::HAIR, get("hair_color")), (slot::EYES, get("eyes")), (slot::CLOTH, m.into()), (slot::SECOND, s.into()), (slot::BOTTOM, b.into()), (slot::SHOES, "#4a3020".into())] {
                colors[k as usize] = linear(&v);
            }
            let covers: Vec<&str> = set.iter().filter_map(|n| hearth_charmaker::garments::item(n)).flat_map(|it| it.covers).collect();
            let x = (at as f32 - (all as f32 - 1.0) / 2.0) * gap;
            scene.skinned.extend(hero.parts_worn(vec3(x, 0.0, 0.0), -std::f32::consts::FRAC_PI_2 + num("TURN", 0.28), 0.0, [1.0, 1.0], &colors, &|k, name| {
                let on = if let Some(rest) = name.strip_prefix("cut_") { set.iter().any(|s| s == rest.split('_').next().unwrap_or("")) } else if let Some((_, z)) = name.split_once("_zone_") { !covers.contains(&z) } else { true };
                on.then(|| own[k])
            }));
            at += 1;
        }
    }
    let floor = r.add_mesh(&shapes::cube()).unwrap();
    scene.objects.push(Object { mesh: floor, transform: Mat4::from_scale_rotation_translation(vec3(40.0, 40.0, 0.1), Default::default(), vec3(0.0, 0.0, -0.05)), material: Material { color: [0.42, 0.40, 0.48, 1.0], kind: MaterialKind::Toon, roughness: 0.9, ink: false, shade: Some([0.7, 0.66, 0.8]), ..Default::default() } });
    let (tz, tall) = (num("MID", 1.0), num("TALL", 2.3));
    let fov: f32 = 24.0;
    let need = (tall / 2.0f32).max(all as f32 * gap / 2.0 * h as f32 / w as f32) * 1.02;
    scene.camera = Camera { eye: vec3(0.0, -need / (fov.to_radians() / 2.0).tan(), tz + 0.12), target: vec3(0.0, 0.0, tz), fov, ..Default::default() };
    scene.sun = Some(Sun { direction: vec3(0.45, 0.75, -0.62).normalize(), color: [1.0, 0.95, 0.88], intensity: 1.5 });
    scene.sky = Some(Sky { zenith: [0.30, 0.32, 0.42], horizon: [0.52, 0.50, 0.58], ground: [0.30, 0.28, 0.32], physical: false, stars: 0.0, clouds: 0.0, moon: 0.0 });
    scene.ambient = [0.26, 0.26, 0.32];
    let mut img = r.render(&scene).expect("a picture");
    for _ in 0..3 {
        img = r.render(&scene).unwrap_or(img);
    }
    image::save_buffer(&a[2], &img, w, h, image::ColorType::Rgba8).expect("saving");
}
