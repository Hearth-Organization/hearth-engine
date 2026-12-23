//! Models made from pictures (Hearth Forge's), in the game's own look: `made_view out.png model.glb ...`, a row for each,
//! turned four ways. SIZE=2400x700 (one row's size); TRIS=30000: thinned to that many first, as the game would hold them.

use glam::{Mat4, Vec3, vec3};
use hearth_render::{Camera, Material, MaterialKind, Object, Post, Renderer, Scene, Sky, Sun, shapes};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let num = |k: &str, d: f32| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    let (w, h) = std::env::var("SIZE").ok().and_then(|v| v.split_once('x').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))).unwrap_or((2400u32, 700u32));
    let turns = [0.0f32, 40.0, 110.0, 200.0];
    let mut r = Renderer::headless(w, h).expect("a graphics card (or lavapipe)");
    let mut all = image::RgbaImage::new(w, h * (a.len() - 2) as u32);
    for (row, path) in a[2..].iter().enumerate() {
        let file = match hearth_assets::load(std::path::Path::new(path)) {
            Ok(f) => f,
            Err(e) => { eprintln!("{path}: {e}"); continue }
        };
        let rest: Vec<_> = file.nodes.iter().map(|n| n.rotation).collect();
        let world = hearth_game::vrm::world_matrices(&file, &rest);
        // y up, looking along +z: to z up, looking along -y
        let up = Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2);
        let mut parts = Vec::new();
        let (mut lo, mut hi, mut before, mut after) = (Vec3::MAX, Vec3::MIN, 0, 0);
        for (n, node) in file.nodes.iter().enumerate() {
            let Some(mesh) = node.mesh.and_then(|m| file.meshes.get(m)) else { continue };
            for (part, material) in &mesh.parts {
                let tris = part.indices.len() / 3;
                before += tris;
                let share = num("TRIS", 30000.0) / tris.max(1) as f32;
                let part = if share < 0.95 { hearth_assets::lod::simplify(part, share).unwrap_or_else(|| part.clone()) } else { part.clone() };
                after += part.indices.len() / 3;
                for v in &part.vertices {
                    let p = (up * world[n]).transform_point3(v.pos.into());
                    lo = lo.min(p);
                    hi = hi.max(p);
                }
                let m = material.and_then(|m| file.materials.get(m));
                let texture = m.and_then(|m| m.texture).and_then(|t| file.images.get(t)).and_then(|i| r.add_texture(&i.rgba, i.width, i.height).ok());
                parts.push((r.add_mesh(&part).unwrap(), up * world[n], texture, m.map(|m| m.color).unwrap_or([1.0; 4])));
            }
        }
        println!("{path}: {before} triangles, {after} drawn, {:?}", hi - lo);
        let size = (hi - lo).max_element().max(1e-3);
        let mut scene = Scene { post: Post { ink: 1.0, flat_tone: true, bloom: 0.08, bloom_threshold: 0.9, saturation: 1.10, contrast: 1.05, ao: 0.4, smooth_edges: true, reflections: 0.0, bounce: 0.0, ..Post::default() }, shadows: true, ..Default::default() };
        for (k, t) in turns.iter().enumerate() {
            let at = Mat4::from_translation(vec3((k as f32 - 1.5) * 1.30, 0.0, 0.0)) * Mat4::from_rotation_z(t.to_radians()) * Mat4::from_scale(Vec3::splat(1.0 / size)) * Mat4::from_translation(-vec3((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0, lo.z));
            for (mesh, place, texture, color) in &parts {
                scene.objects.push(Object { mesh: *mesh, transform: at * *place, material: Material { color: *color, texture: *texture, kind: MaterialKind::Toon, roughness: 0.9, double_sided: true, shade: Some([0.60, 0.58, 0.76]), ..Default::default() } });
            }
        }
        let floor = r.add_mesh(&shapes::cube()).unwrap();
        scene.objects.push(Object { mesh: floor, transform: Mat4::from_scale_rotation_translation(vec3(90.0, 90.0, 0.1), Default::default(), vec3(0.0, 0.0, -0.05)), material: Material { color: [0.50, 0.56, 0.55, 1.0], kind: MaterialKind::Toon, roughness: 0.9, ink: false, shade: Some([0.75, 0.72, 0.84]), ..Default::default() } });
        let fov: f32 = 20.0;
        let dist = (5.3 / 2.0 * h as f32 / w as f32).max(0.60) * 1.05 / (fov.to_radians() / 2.0).tan();
        let look = vec3(0.0, 0.0, 0.42);
        scene.camera = Camera { eye: look + vec3(0.0, -0.975, 0.22) * dist, target: look, fov, ..Default::default() };
        scene.sun = Some(Sun { direction: vec3(0.45, 0.75, -0.62).normalize(), color: [1.0, 0.96, 0.90], intensity: 1.6 });
        scene.sky = Some(Sky { zenith: [0.30, 0.42, 0.62], horizon: [0.62, 0.70, 0.78], ground: [0.30, 0.32, 0.28], physical: false, stars: 0.0, clouds: 0.0, moon: 0.0 });
        scene.ambient = [0.34, 0.34, 0.40];
        for _ in 0..3 {
            let _ = r.render(&scene);
        }
        let img = image::RgbaImage::from_raw(w, h, r.render(&scene).expect("a picture")).unwrap();
        image::imageops::replace(&mut all, &img, 0, (row as u32 * h) as i64);
    }
    image::DynamicImage::ImageRgba8(all).to_rgb8().save(&a[1]).expect("saving");
}
