//! A continent of Neverdeep's world in the engine: the land from the world map (its height and painted ground,
//! exported by hearth-workspace `anime-game/notes/world-map/world_map.py` with EXPORT=folder) built as terrain and
//! flown over. Units are kilometres; mountains are raised EXAG times (default 12) so they read from high up.
//!
//! `world_view <land folder> <pictures folder> [shots]`, shots: over, spine, coast, top (comma separated).
//!
//! PLANET=1 wraps the land round a ball the size of the Earth (radius 6,371 km; the whole world's export, or any
//! part of it), so the horizon curves and the sea goes all the way round. Shots then: space, orbit, high, low.

use glam::Vec3;
use hearth_render::{Camera, Fog, Material, MaterialKind, MeshData, Object, Post, Renderer, Scene, Sky, Sun, Vertex};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let land = std::path::PathBuf::from(args.get(1).expect("the land folder"));
    let out = std::path::PathBuf::from(args.get(2).cloned().unwrap_or_else(|| "world-view".into()));
    let shots: Vec<String> = args.get(3).map(|s| s.split(',').map(String::from).collect()).unwrap_or_else(|| vec!["over".into()]);
    std::fs::create_dir_all(&out).expect("the pictures' folder");
    let (w, ht) = std::env::var("SIZE").ok().and_then(|v| v.split_once('x').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))).unwrap_or((1920u32, 1080u32));
    let exag: f32 = std::env::var("EXAG").ok().and_then(|v| v.parse().ok()).unwrap_or(12.0);
    let cells: usize = std::env::var("CELLS").ok().and_then(|v| v.parse().ok()).unwrap_or(1400);

    // the map's view: longitude and latitude edges, pixels per degree across and down
    let view = std::fs::read_to_string(land.join("view.txt")).expect("view.txt");
    let v: Vec<f32> = view.split_whitespace().filter_map(|t| t.parse().ok()).collect();
    let (lon0, lon1, lat0, lat1, _ppd, _ppdy) = (v[0], v[1], v[2], v[3], v[4], v[5]);
    const KM_PER_DEG: f32 = 111.32;
    let width_km = (lon1 - lon0) * KM_PER_DEG;
    let height_km = (lat1 - lat0) * KM_PER_DEG;

    let hpic = image::open(land.join("height.png")).expect("height.png").into_luma16();
    let (hw, hh) = hpic.dimensions();
    let ground = image::open(land.join("ground.png")).expect("ground.png").into_rgba8();
    let (gw, gh) = ground.dimensions();

    // the land as one grid: `cells` across, as many down as keep its shape
    let nx = cells;
    let ny = ((cells as f32) * height_km / width_km).round() as usize;
    let sample = |u: f32, v: f32| -> f32 {
        let x = (u * (hw - 1) as f32).clamp(0.0, (hw - 1) as f32);
        let y = (v * (hh - 1) as f32).clamp(0.0, (hh - 1) as f32);
        let (x0, y0) = (x.floor() as u32, y.floor() as u32);
        let (x1, y1) = ((x0 + 1).min(hw - 1), (y0 + 1).min(hh - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let p = |x: u32, y: u32| hpic.get_pixel(x, y).0[0] as f32 / 65535.0;
        let a = p(x0, y0) + (p(x1, y0) - p(x0, y0)) * fx;
        let b = p(x0, y1) + (p(x1, y1) - p(x0, y1)) * fx;
        a + (b - a) * fy
    };
    // height in km: the shore at 0, peaks about 5 km (raised EXAG times); the sea floor flattened to the water
    let z_of = |v: f32| -> f32 { if v >= 0.25 { (v - 0.25) / 0.75 * 5.0 * exag } else { 0.0 } };
    let planet = std::env::var("PLANET").is_ok();
    const R_KM: f32 = 6371.0;
    // a point on the ball from longitude, latitude (degrees) and height above the sea (km)
    let ball = |lon: f32, lat: f32, up: f32| -> Vec3 {
        let (lo, la) = (lon.to_radians(), lat.to_radians());
        Vec3::new(la.cos() * lo.cos(), la.cos() * lo.sin(), la.sin()) * (R_KM + up)
    };
    let mut verts = Vec::with_capacity((nx + 1) * (ny + 1));
    for j in 0..=ny {
        for i in 0..=nx {
            let (u, vv) = (i as f32 / nx as f32, j as f32 / ny as f32);
            let z = z_of(sample(u, vv));
            let d = 1.0 / nx as f32;
            let zx = z_of(sample((u + d).min(1.0), vv)) - z_of(sample((u - d).max(0.0), vv));
            let zy = z_of(sample(u, (vv + d).min(1.0))) - z_of(sample(u, (vv - d).max(0.0)));
            let step = 2.0 * width_km / nx as f32;
            let n = Vec3::new(-zx / step, zy / step, 1.0).normalize();
            if planet {
                let (lon, lat) = (lon0 + u * (lon1 - lon0), lat1 - vv * (lat1 - lat0));
                let p = ball(lon, lat, z);
                // the slope turned onto the ball: east, north and up at this point
                let up = p.normalize();
                let east = Vec3::Z.cross(up).normalize_or(Vec3::X);
                let north = up.cross(east);
                let nb = (east * n.x + north * n.y + up * n.z).normalize();
                verts.push(Vertex { pos: p.into(), normal: nb.into(), uv: [u, vv] });
            } else {
                verts.push(Vertex { pos: [u * width_km, (1.0 - vv) * height_km, z], normal: n.into(), uv: [u, vv] });
            }
        }
    }
    let mut idx = Vec::with_capacity(nx * ny * 6);
    for j in 0..ny {
        for i in 0..nx {
            let a = (j * (nx + 1) + i) as u32;
            let b = a + 1;
            let c = a + (nx + 1) as u32;
            let d = c + 1;
            idx.extend([a, c, b, b, c, d]);
        }
    }
    let mesh = MeshData { vertices: verts, indices: idx, ..MeshData::default() };

    let mut r = Renderer::headless(w, ht).expect("a graphics card (or lavapipe)");
    let land_mesh = r.add_mesh(&mesh).expect("the land");
    let tex = r.add_texture(ground.as_raw(), gw, gh).expect("the ground picture");
    let material = Material { texture: Some(tex), kind: MaterialKind::Toon, ink: false, roughness: 1.0, shade: Some([0.80, 0.82, 0.92]), color: [1.0, 1.0, 1.0, 1.0], ..Material::default() };
    let objs = vec![Object { mesh: land_mesh, transform: glam::Mat4::IDENTITY, material }];

    // places by longitude and latitude, in km on this land
    let at = |lon: f32, lat: f32, up: f32| if planet { ball(lon, lat, up) } else { Vec3::new((lon - lon0) * KM_PER_DEG, (lat - lat0) * KM_PER_DEG, up) };
    for shot in &shots {
        let (eye, target, fov) = match shot.as_str() {
            // the whole planet from far out, Valdmere facing
            "space" => (ball(-12.0, 22.0, 26000.0), Vec3::ZERO, 32.0),
            // from orbit over the Strait of Kings, the curve of the world across the view
            "orbit" => (ball(-6.0, -18.0, 3200.0), ball(-14.0, 40.0, 0.0), 55.0),
            // high over the Crownwater, the horizon curving away toward Mordessa
            "high" => (ball(-8.0, 30.0, 900.0), ball(-60.0, 36.0, 0.0), 60.0),
            // low over the Golden Fields toward the Crown Spine
            "low" => (ball(-16.0, 16.0, 40.0), ball(-28.0, 50.0, 0.0), 60.0),
            // from over the southern sea, looking north across the whole continent
            "over" => (at(-14.0, -30.0, 2600.0), at(-12.0, 34.0, 0.0), 50.0),
            // along the Crown Spine toward the Crownwater
            "spine" => (at(-62.0, 30.0, 520.0), at(-20.0, 48.0, 60.0), 55.0),
            // low over the Stormcoast toward the Southern Arm
            "coast" => (at(-30.0, -8.0, 260.0), at(6.0, 4.0, 40.0), 55.0),
            // straight down
            _ => (at((lon0 + lon1) / 2.0, (lat0 + lat1) / 2.0 - 0.1, 14000.0), at((lon0 + lon1) / 2.0, (lat0 + lat1) / 2.0, 0.0), 50.0),
        };
        // on the planet, the whole ball is turned so the spot under the camera is on top: the sky, the fog and the
        // sun then work as they do on flat land
        let (eye, target, turn, up) = if planet {
            let q = glam::Quat::from_rotation_arc(eye.normalize(), Vec3::Z);
            // north stays up on the screen
            let n = eye.normalize();
            let north = (Vec3::Z - n * n.z).normalize_or(Vec3::Y);
            let up = if (target - eye).normalize().dot(-n) > 0.95 { q * north } else { Vec3::Z };
            (q * eye, q * target, glam::Mat4::from_quat(q), up)
        } else {
            (eye, target, glam::Mat4::IDENTITY, Vec3::Z)
        };
        let alt = if planet { eye.length() - R_KM } else { eye.z };
        let objects: Vec<Object> = objs.iter().map(|o| Object { transform: turn * o.transform, ..o.clone() }).collect();
        let in_space = planet && alt > 1500.0;
        let scene = Scene {
            camera: Camera { eye, target, fov, near: if planet { (alt * 0.02).clamp(0.5, 500.0) } else { 5.0 }, far: if planet { 80000.0 } else { 40000.0 }, up, ..Camera::default() },
            sun: Some(Sun { direction: Vec3::new(0.45, 0.30, -0.55).normalize(), color: [1.0, 0.96, 0.9], intensity: 2.6 }),
            ambient: [0.36, 0.40, 0.52],
            sky: Some(if in_space {
                Sky { zenith: [0.0, 0.0, 0.01], horizon: [0.01, 0.015, 0.04], ground: [0.0, 0.0, 0.01], physical: false, stars: 1.0, clouds: 0.0, moon: 0.0 }
            } else {
                Sky { zenith: [0.05, 0.24, 0.72], horizon: [0.72, 0.84, 0.96], ground: [0.2, 0.3, 0.4], physical: false, stars: 0.0, clouds: 0.6, moon: 0.0 }
            }),
            fog: if in_space { None } else { Some(Fog { color: [0.74, 0.84, 0.96], density: 0.00004, height_falloff: 0.0004, base_height: if planet { R_KM } else { 0.0 }, max: 0.35, sun_glow: 0.15 }) },
            shadows: true,
            ray_tracing: false,
            exposure: 1.0,
            objects,
            post: Post { ink: 0.0, flat_tone: true, bloom: 0.05, bloom_threshold: 0.9, saturation: 1.05, contrast: 1.04, warmth: 0.04, vignette: 0.08, ao: 0.0, smooth_edges: true, reflections: 0.0, bounce: 0.0, ..Post::default() },
            ..Scene::default()
        };
        let img = r.render(&scene).expect("a frame");
        let f = out.join(format!("{shot}.png"));
        image::save_buffer(&f, &img, w, ht, image::ColorType::Rgba8).expect("saving");
        println!("saved {}", f.display());
    }
}
