//! A town-kit piece made in Hearth Forge, seen in the anime look: the model with toon shading and ink, on a patch of
//! ground under the painted sky, from a few sides. For checking a kit piece before it goes into a town.
//!
//!     cargo run --release --example kit_view -- model.glb out-folder [height_ft]

use glam::{Mat4, Quat, Vec3};
use hearth_render::{Camera, Fog, Material, MaterialKind, Object, Post, Renderer, Scene, Sky, Sun};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = std::path::PathBuf::from(args.get(1).expect("a model file"));
    let out = std::path::PathBuf::from(args.get(2).cloned().unwrap_or_else(|| "kit-view".into()));
    let height_m = args.get(3).and_then(|v| v.parse::<f32>().ok()).unwrap_or(30.0) * 0.3048;
    std::fs::create_dir_all(&out).expect("the pictures' folder");
    let (w, h) = std::env::var("SIZE").ok().and_then(|v| v.split_once('x').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))).unwrap_or((1920u32, 1080u32));
    let mut r = Renderer::headless(w, h).expect("a graphics card (or lavapipe)");
    let file = hearth_assets::load(&path).expect("the model");
    // its pictures on the card
    let mut tex = std::collections::HashMap::new();
    for m in &file.materials {
        if let Some(i) = m.texture {
            if let std::collections::hash_map::Entry::Vacant(e) = tex.entry(i) {
                let img = &file.images[i];
                e.insert(r.add_texture(&img.rgba, img.width, img.height).expect("a picture"));
            }
        }
    }
    // glTF is Y-up: stand it up (Z-up), find its size and sit it on the ground, scaled to the height asked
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
    let s = height_m / (hi.z - lo.z).max(1e-3);
    let place = Mat4::from_scale(Vec3::splat(s)) * Mat4::from_translation(Vec3::new(-(lo.x + hi.x) / 2.0, -(lo.y + hi.y) / 2.0, -lo.z)) * up;
    let size = (hi - lo) * s;
    let mut objs = Vec::new();
    for mesh in &file.meshes {
        for (part, mi) in &mesh.parts {
            let id = r.add_mesh(part).expect("a mesh");
            let ma = mi.and_then(|i| file.materials.get(i));
            let color = ma.map(|m| m.color).unwrap_or([1.0; 4]);
            let material = Material {
                color,
                roughness: 0.9,
                kind: MaterialKind::Toon,
                texture: ma.and_then(|m| m.texture).and_then(|i| tex.get(&i).copied()),
                shade: Some([0.62, 0.62, 0.80]),
                ..Material::default()
            };
            objs.push(Object { mesh: id, transform: place, material });
        }
    }
    // the ground: a cobbled square and grass round it
    let plane = r.add_mesh(&hearth_render::shapes::plane(1.0)).expect("the ground");
    let span = size.x.max(size.y) * 4.0;
    objs.push(Object { mesh: plane, transform: Mat4::from_scale(Vec3::new(span * 3.0, span * 3.0, 1.0)), material: Material { color: [0.36, 0.62, 0.24, 1.0], roughness: 1.0, kind: MaterialKind::Toon, ink: false, ..Material::default() } });
    objs.push(Object { mesh: plane, transform: Mat4::from_scale_rotation_translation(Vec3::new(span, span, 1.0), Quat::IDENTITY, Vec3::Z * 0.02), material: Material { color: [0.78, 0.74, 0.66, 1.0], roughness: 1.0, kind: MaterialKind::Toon, ink: false, ..Material::default() } });
    let reach = size.length() * 1.15;
    for (name, ang, lift) in [("front", -0.6f32, 0.45f32), ("side", 0.9, 0.35), ("back", 2.6, 0.4), ("low", -0.2, 0.08)] {
        let eye = Vec3::new(ang.sin() * reach, -ang.cos() * reach, size.z * 0.4 + reach * lift);
        let scene = Scene {
            camera: Camera { eye, target: Vec3::new(0.0, 0.0, size.z * 0.42), fov: 45.0, near: 0.1, far: 5000.0, ..Camera::default() },
            sun: Some(Sun { direction: Vec3::new(-0.55, 0.5, -0.65), color: [1.0, 0.95, 0.86], intensity: 3.2 }),
            ambient: [0.3, 0.33, 0.42],
            sky: Some(Sky { zenith: [0.06, 0.36, 0.86], horizon: [0.72, 0.88, 1.0], ground: [0.2, 0.3, 0.15], physical: false, stars: 0.0, clouds: 0.6, moon: 0.0 }),
            fog: Some(Fog { color: [0.75, 0.87, 0.97], density: 0.0008, height_falloff: 0.01, base_height: 0.0, max: 0.4, sun_glow: 0.2 }),
            shadows: true,
            ray_tracing: false,
            exposure: 1.0,
            objects: objs.clone(),
            post: Post { ink: 1.6, flat_tone: true, bloom: 0.08, bloom_threshold: 0.8, saturation: 1.15, contrast: 1.06, smooth_edges: true, ..Post::default() },
            ..Scene::default()
        };
        let img = r.render(&scene).expect("a frame");
        let f = out.join(format!("{name}.png"));
        image::save_buffer(&f, &img, w, h, image::ColorType::Rgba8).expect("saving");
        println!("saved {}", f.display());
    }
}
