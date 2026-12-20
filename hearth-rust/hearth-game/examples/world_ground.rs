//! Standing on Neverdeep's world: a spot of a continent at real 1 to 1 scale, built from the world map's export
//! (height.png, ground.png, view.txt from world_map.py EXPORT=folder) with the small detail the map can't hold added
//! by rules: rolling ground, grass, anime trees where the map has woods, and a few of the town's houses and the
//! castle gate for the map's place. The land around runs out to the horizon, bending with the planet (Earth-sized).
//!
//! `world_ground <land folder> <pictures folder> [shots]`; PLACE=lon,lat picks the spot (default Greywatch, on the
//! Crown Spine's southern slopes). Shots: stand, look, high.

use glam::{Mat4, Quat, Vec3};
use hearth_render::{Camera, Fog, Material, MaterialKind, MeshData, MeshId, Object, Post, Renderer, Scene, Sky, Sun, Vertex};

const R_M: f64 = 6_371_000.0;
const M_PER_DEG: f64 = 111_320.0;

struct Land {
    lon0: f64,
    lon1: f64,
    lat0: f64,
    lat1: f64,
    h: image::ImageBuffer<image::Luma<u16>, Vec<u16>>,
    g: image::RgbaImage,
}

impl Land {
    fn uv(&self, lon: f64, lat: f64) -> (f32, f32) {
        (((lon - self.lon0) / (self.lon1 - self.lon0)) as f32, ((self.lat1 - lat) / (self.lat1 - self.lat0)) as f32)
    }
    fn bilinear<F: Fn(u32, u32) -> [f32; 4]>(w: u32, h: u32, u: f32, v: f32, p: F) -> [f32; 4] {
        let x = (u * (w - 1) as f32).clamp(0.0, (w - 1) as f32);
        let y = (v * (h - 1) as f32).clamp(0.0, (h - 1) as f32);
        let (x0, y0) = (x.floor() as u32, y.floor() as u32);
        let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let (a, b, c, d) = (p(x0, y0), p(x1, y0), p(x0, y1), p(x1, y1));
        std::array::from_fn(|i| (a[i] + (b[i] - a[i]) * fx) * (1.0 - fy) + (c[i] + (d[i] - c[i]) * fx) * fy)
    }
    /// The map's height in metres above the sea (the shore at 0; the map's peaks are about 16,000 ft).
    fn height(&self, lon: f64, lat: f64) -> f32 {
        let (u, v) = self.uv(lon, lat);
        let (w, h) = self.h.dimensions();
        let raw = Self::bilinear(w, h, u, v, |x, y| [self.h.get_pixel(x, y).0[0] as f32 / 65535.0, 0.0, 0.0, 0.0])[0];
        if raw >= 0.25 { (raw - 0.25) / 0.75 * 5000.0 } else { (raw - 0.25) * 400.0 }
    }
    /// The map's painted ground colour (linear).
    fn colour(&self, lon: f64, lat: f64) -> [f32; 3] {
        let (u, v) = self.uv(lon, lat);
        let (w, h) = self.g.dimensions();
        let c = Self::bilinear(w, h, u, v, |x, y| {
            let p = self.g.get_pixel(x, y).0;
            [p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0, 1.0]
        });
        [c[0].powf(2.2), c[1].powf(2.2), c[2].powf(2.2)]
    }
}

/// Smooth noise from a fixed table (the same hills every time), 0 to 1.
fn hash(x: i64, y: i64, k: u64) -> f32 {
    let mut h = (x as u64).wrapping_mul(0x9E3779B97F4A7C15) ^ (y as u64).wrapping_mul(0xC2B2AE3D27D4EB4F) ^ k.wrapping_mul(0x165667B19E3779F9);
    h ^= h >> 31;
    h = h.wrapping_mul(0xBF58476D1CE4E5B9);
    h ^= h >> 29;
    (h & 0xFFFFFF) as f32 / 16777215.0
}
fn vnoise(x: f64, y: f64, k: u64) -> f32 {
    let (xi, yi) = (x.floor() as i64, y.floor() as i64);
    let (fx, fy) = ((x - xi as f64) as f32, (y - yi as f64) as f32);
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let a = hash(xi, yi, k) + (hash(xi + 1, yi, k) - hash(xi, yi, k)) * sx;
    let b = hash(xi, yi + 1, k) + (hash(xi + 1, yi + 1, k) - hash(xi, yi + 1, k)) * sx;
    a + (b - a) * sy
}
fn fbm(x: f64, y: f64, k: u64, oct: u32) -> f32 {
    let (mut s, mut a, mut f, mut t) = (0.0, 1.0, 1.0, 0.0);
    for o in 0..oct {
        s += vnoise(x * f, y * f, k + o as u64) * a;
        t += a;
        a *= 0.5;
        f *= 2.03;
    }
    s / t
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let folder = std::path::PathBuf::from(args.get(1).expect("the land folder"));
    let out = std::path::PathBuf::from(args.get(2).cloned().unwrap_or_else(|| "world-ground".into()));
    let shots: Vec<String> = args.get(3).map(|s| s.split(',').map(String::from).collect()).unwrap_or_else(|| vec!["stand".into()]);
    std::fs::create_dir_all(&out).expect("the pictures' folder");
    let (w, ht) = std::env::var("SIZE").ok().and_then(|v| v.split_once('x').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))).unwrap_or((1920u32, 1080u32));
    let view: Vec<f64> = std::fs::read_to_string(folder.join("view.txt")).expect("view.txt").split_whitespace().filter_map(|t| t.parse().ok()).collect();
    let land = Land {
        lon0: view[0],
        lon1: view[1],
        lat0: view[2],
        lat1: view[3],
        h: image::open(folder.join("height.png")).expect("height.png").into_luma16(),
        g: image::open(folder.join("ground.png")).expect("ground.png").into_rgba8(),
    };
    let (clon, clat): (f64, f64) = std::env::var("PLACE").ok().and_then(|v| v.split_once(',').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))).unwrap_or((-14.0, 55.2));
    let coslat = clat.to_radians().cos();
    // a local frame at the spot: x east, y north, metres; the planet bends away (drop = d² / 2R)
    let lonlat = |x: f64, y: f64| (clon + x / (M_PER_DEG * coslat), clat + y / M_PER_DEG);
    let base = land.height(clon, clat) as f64;
    let detail = |x: f64, y: f64| -> f32 {
        // rolling ground the map is too coarse to hold: hills a few hundred feet, bumps a few feet
        (fbm(x / 1800.0, y / 1800.0, 11, 5) - 0.5) * 90.0 + (fbm(x / 90.0, y / 90.0, 23, 3) - 0.5) * 3.0
    };
    // mountains the map only holds as broad swells: ridges and peaks raised in proportion to the height there
    let peaks = |x: f64, y: f64, h: f64| -> f64 {
        let amp = (h / 4200.0).clamp(0.0, 1.0).powf(1.5) * 2400.0;
        if amp <= 0.0 {
            return 0.0;
        }
        let ridge = |s: f64, k: u64| { let n = fbm(x / s, y / s, k, 4) as f64; let r = 1.0 - (2.0 * n - 1.0).abs(); r * r };
        (ridge(9000.0, 101) * 0.7 + ridge(2600.0, 131) * 0.3 - 0.35) * amp
    };
    let ground_z = |x: f64, y: f64, fine: bool| -> f32 {
        let (lo, la) = lonlat(x, y);
        let hm = land.height(lo, la) as f64;
        let h = hm + peaks(x, y, hm) - base - peaks(0.0, 0.0, base);
        let drop = (x * x + y * y) / (2.0 * R_M);
        (h - drop) as f32 + if fine { detail(x, y) } else { 0.0 }
    };

    // the near ground: 10 km across at 20 m; the far land: 600 km across at 1.2 km, its middle cut out
    let make = |half: f64, n: usize, hole: f64, fine: bool| -> MeshData {
        let mut verts = Vec::with_capacity((n + 1) * (n + 1));
        let step = 2.0 * half / n as f64;
        for j in 0..=n {
            for i in 0..=n {
                let (x, y) = (-half + i as f64 * step, -half + j as f64 * step);
                let z = ground_z(x, y, fine);
                let zx = ground_z(x + step * 0.5, y, fine) - ground_z(x - step * 0.5, y, fine);
                let zy = ground_z(x, y + step * 0.5, fine) - ground_z(x, y - step * 0.5, fine);
                let nrm = Vec3::new(-zx / step as f32, -zy / step as f32, 1.0).normalize();
                verts.push(Vertex { pos: [x as f32, y as f32, z - if fine { 0.0 } else { 3.0 }], normal: nrm.into(), uv: [i as f32 / n as f32, 1.0 - j as f32 / n as f32] });
            }
        }
        let mut idx = Vec::new();
        for j in 0..n {
            for i in 0..n {
                let (x, y) = (-half + (i as f64 + 0.5) * step, -half + (j as f64 + 0.5) * step);
                if hole > 0.0 && x.abs() < hole && y.abs() < hole {
                    continue;
                }
                let a = (j * (n + 1) + i) as u32;
                let (b, c) = (a + 1, a + (n + 1) as u32);
                idx.extend([a, b, c, b, c + 1, c]);
            }
        }
        MeshData { vertices: verts, indices: idx, ..MeshData::default() }
    };
    let near_half = 5000.0;
    let far_half = 300_000.0;
    let near_mesh = make(near_half, 500, 0.0, true);
    let far_mesh = make(far_half, 500, near_half - 1300.0, false);

    // their ground pictures: the map's colour, with grass and soil worked in close up
    let picture = |half: f64, n: usize, fine: bool| -> Vec<u8> {
        let mut px = Vec::with_capacity(n * n * 4);
        for j in 0..n {
            for i in 0..n {
                let (x, y) = (-half + (i as f64 + 0.5) / n as f64 * 2.0 * half, half - (j as f64 + 0.5) / n as f64 * 2.0 * half);
                let (lo, la) = lonlat(x, y);
                let map = land.colour(lo, la);
                let hm = land.height(lo, la) as f64;
                let elev = hm + peaks(x, y, hm);
                // the ground's own colours by height (meadow, high pasture, bare rock, snow), tinted by the map
                let t = |a: [f32; 3], b: [f32; 3], f: f32| -> [f32; 3] { let f = f.clamp(0.0, 1.0); [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f, a[2] + (b[2] - a[2]) * f] };
                let meadow = [0.16, 0.34, 0.06];
                let pasture = [0.24, 0.32, 0.10];
                let rock = [0.22, 0.20, 0.19];
                let snow = [0.80, 0.84, 0.90];
                let wob = (fbm(x / 700.0, y / 700.0, 61, 4) as f64 - 0.5) * 700.0;
                let e = (elev + wob) as f32;
                let mut c = t(meadow, pasture, (e - 1500.0) / 1200.0);
                c = t(c, rock, (e - 2900.0) / 700.0);
                c = t(c, snow, (e - 3900.0) / 300.0);
                if hm < 2.0 {
                    c = map; // the sea and its shore keep the map's colours
                } else {
                    c = t(c, map, 0.25);
                }
                if fine {
                    // grass in patches of lighter and darker green, worn soil here and there
                    let pat = fbm(x / 60.0, y / 60.0, 41, 4);
                    let fleck = vnoise(x / 3.0, y / 3.0, 57);
                    let lift = 0.82 + pat * 0.36 + (fleck - 0.5) * 0.08;
                    c = [c[0] * lift, c[1] * lift * 1.02, c[2] * lift * 0.95];
                    let soil = ((fbm(x / 140.0, y / 140.0, 77, 3) - 0.68) * 6.0).clamp(0.0, 1.0);
                    c = [c[0] + (0.20 - c[0]) * soil * 0.5, c[1] + (0.14 - c[1]) * soil * 0.5, c[2] + (0.08 - c[2]) * soil * 0.5];
                }
                for k in 0..3 {
                    px.push((c[k].clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8);
                }
                px.push(255);
            }
        }
        px
    };
    let mut r = Renderer::headless(w, ht).expect("a graphics card (or lavapipe)");
    let toon = |c: [f32; 3]| Material { color: [c[0], c[1], c[2], 1.0], roughness: 0.9, kind: MaterialKind::Toon, ink: false, ..Material::default() };
    let near_tex = r.add_texture(&picture(near_half, 2048, true), 2048, 2048).expect("near ground");
    let far_tex = r.add_texture(&picture(far_half, 2048, false), 2048, 2048).expect("far ground");
    let mut objs = vec![
        Object { mesh: r.add_mesh(&near_mesh).unwrap(), transform: Mat4::IDENTITY, material: Material { texture: Some(near_tex), shade: Some([0.62, 0.68, 0.86]), ..toon([1.0, 1.0, 1.0]) } },
        Object { mesh: r.add_mesh(&far_mesh).unwrap(), transform: Mat4::IDENTITY, material: Material { texture: Some(far_tex), shade: Some([0.70, 0.74, 0.90]), ..toon([1.0, 1.0, 1.0]) } },
    ];

    // anime trees where the map's ground is wooded (dark green), in clumps, thinning to single trees at the edges
    let leaf_tex = r.add_texture(&hearth_game::anime_trees::leaf_picture(256), 256, 256).unwrap();
    let variants: Vec<[MeshId; 5]> = (0..6u64).map(|k| {
        let t = hearth_game::anime_trees::anime_tree(k * 31 + 7, 1.0);
        [r.add_mesh(&t.bark).unwrap(), r.add_mesh(&t.cores).unwrap(), r.add_mesh(&t.leaves).unwrap(), r.add_mesh(&t.flecks).unwrap(), r.add_mesh(&t.shadow_leaves).unwrap()]
    }).collect();
    let mut trees = 0;
    let cell = 16.0;
    let reach: f64 = std::env::var("TREES_M").ok().and_then(|v| v.parse().ok()).unwrap_or(1300.0);
    let mut gy = -reach;
    while gy < reach {
        let mut gx = -reach;
        while gx < reach {
            let (jx, jy) = (hash(gx as i64, gy as i64, 3) as f64, hash(gx as i64, gy as i64, 5) as f64);
            let (x, y) = (gx + jx * cell, gy + jy * cell);
            gx += cell;
            if x.abs() < 90.0 && (-40.0..160.0).contains(&y) {
                continue; // the castle and its road
            }
            let (lo, la) = lonlat(x, y);
            // woods in clumps on the lower slopes, thinning out toward the tree line
            let hm = land.height(lo, la) as f64;
            let elev = (hm + peaks(x, y, hm)) as f32;
            let below_line = ((3300.0 - elev) / 500.0).clamp(0.0, 1.0);
            let clumps = fbm(x / 220.0, y / 220.0, 91, 4);
            let p = ((clumps - 0.42) * 2.4).clamp(0.0, 0.75) * below_line;
            if hash(x as i64, y as i64, 9) > p {
                continue;
            }
            let z = ground_z(x, y, true);
            let k = (hash(x as i64, y as i64, 13) * 997.0) as usize;
            let size = 7.0 + hash(x as i64, y as i64, 17) * 6.0;
            let [bark, cores, leaves, flecks, dark] = variants[k % variants.len()];
            let t = Mat4::from_scale_rotation_translation(Vec3::splat(size), Quat::from_rotation_z(k as f32 * 1.7), Vec3::new(x as f32, y as f32, z - 0.3));
            let shade = Some([0.18, 0.32, 0.58]);
            let lit = [[0.40, 0.58, 0.14], [0.45, 0.60, 0.16], [0.36, 0.54, 0.15]][k % 3];
            objs.push(Object { mesh: bark, transform: t, material: Material { shade: Some([0.5, 0.5, 0.65]), ..toon([0.30, 0.22, 0.17]) } });
            objs.push(Object { mesh: cores, transform: t, material: Material { shade: Some([0.55, 0.65, 0.85]), ..toon([0.06, 0.15, 0.10]) } });
            objs.push(Object { mesh: leaves, transform: t, material: Material { texture: Some(leaf_tex), alpha_cutoff: 0.5, double_sided: true, shade, ..toon(lit) } });
            objs.push(Object { mesh: dark, transform: t, material: Material { texture: Some(leaf_tex), alpha_cutoff: 0.5, double_sided: true, shade: Some([0.6, 0.7, 0.85]), ..toon([0.07, 0.17, 0.11]) } });
            objs.push(Object { mesh: flecks, transform: t, material: Material { texture: Some(leaf_tex), alpha_cutoff: 0.5, double_sided: true, shade, ..toon([0.56, 0.70, 0.22]) } });
            trees += 1;
        }
        gy += cell;
    }
    eprintln!("{trees} trees");

    // the place itself: its gate and wall (hearth_game::town::city_gate) and houses inside, on the ground's height
    {
        use hearth_game::town::{city_gate, house, HouseSpec, Pictures, Surface};
        let pics = Pictures::make(1024);
        let mut mats = std::collections::HashMap::new();
        for (surf, rgba) in &pics.pictures {
            let t = r.add_texture(rgba, pics.size, pics.size).expect("a picture");
            mats.insert(*surf, Material { texture: Some(t), shade: Some([0.62, 0.64, 0.80]), roughness: if *surf == Surface::Glass { 0.3 } else { 0.9 }, ..toon([1.0, 1.0, 1.0]) });
        }
        let z0 = ground_z(0.0, 0.0, true);
        let g = city_gate(7);
        for (surf, mesh) in &g.parts {
            let id = r.add_mesh(mesh).unwrap();
            let mut m = mats[surf].clone();
            if *surf == Surface::Awning {
                m.color = [0.62, 0.16, 0.16, 1.0];
            }
            objs.push(Object { mesh: id, transform: Mat4::from_translation(Vec3::new(0.0, 0.0, z0 - 0.5)), material: m });
        }
        let mut k = 0u64;
        for row in 0..3 {
            for side in [-1.0f32, 1.0] {
                for n in 0..5 {
                    k += 1;
                    let spec = HouseSpec::random(k * 7919 + 3);
                    let b = house(&spec);
                    let (x, y) = (side * (12.0 + row as f32 * 16.0), 20.0 + n as f32 * (spec.width + 2.5) + row as f32 * 3.0);
                    let z = ground_z(x as f64, y as f64, true);
                    let t = Mat4::from_translation(Vec3::new(x, y, z - 0.3)) * Mat4::from_rotation_z(if side < 0.0 { -std::f32::consts::FRAC_PI_2 } else { std::f32::consts::FRAC_PI_2 });
                    for (surf, mesh) in &b.parts {
                        let id = r.add_mesh(mesh).unwrap();
                        objs.push(Object { mesh: id, transform: t, material: mats[surf].clone() });
                    }
                }
            }
        }
    }

    for shot in &shots {
        let z0 = ground_z(0.0, -120.0, true);
        let (eye, target) = match shot.as_str() {
            // on the road below the gate, looking up at it and the mountains behind
            "stand" => (Vec3::new(8.0, -120.0, z0 + 1.7), Vec3::new(0.0, 200.0, ground_z(0.0, 200.0, true) + 40.0)),
            // up the valley toward the Crown Spine's peaks
            "peaks" => (Vec3::new(-150.0, -400.0, ground_z(-150.0, -400.0, true) + 1.7), Vec3::new(2000.0, 40_000.0, ground_z(2000.0, 40_000.0, false) + 1200.0)),
            // turned round: down over the foothills toward the lowlands
            "look" => (Vec3::new(-20.0, -60.0, ground_z(-20.0, -60.0, true) + 1.7), Vec3::new(-1200.0, -6000.0, ground_z(-1200.0, -6000.0, true) - 200.0)),
            // from a bird's height
            _ => (Vec3::new(-600.0, -2500.0, z0 + 900.0), Vec3::new(0.0, 30_000.0, ground_z(0.0, 30_000.0, false) + 600.0)),
        };
        let scene = Scene {
            camera: Camera { eye, target, fov: 60.0, near: 0.2, far: 400_000.0, ..Camera::default() },
            sun: Some(Sun { direction: Vec3::new(0.5, 0.35, -0.55).normalize(), color: [1.0, 0.95, 0.88], intensity: 3.0 }),
            ambient: [0.32, 0.36, 0.48],
            sky: Some(Sky { zenith: [0.06, 0.28, 0.80], horizon: [0.78, 0.86, 0.96], ground: [0.2, 0.3, 0.15], physical: false, stars: 0.0, clouds: 0.8, moon: 0.0 }),
            fog: Some(Fog { color: [0.78, 0.86, 0.96], density: 0.000035, height_falloff: 0.00025, base_height: 0.0, max: 0.75, sun_glow: 0.2 }),
            shadows: true,
            ray_tracing: false,
            exposure: 1.0,
            objects: objs.clone(),
            post: Post { ink: 0.0, flat_tone: true, bloom: 0.08, bloom_threshold: 0.85, saturation: 1.05, contrast: 1.05, warmth: 0.05, vignette: 0.08, ao: 0.6, smooth_edges: true, reflections: 0.0, bounce: 0.0, ..Post::default() },
            ..Scene::default()
        };
        let img = r.render(&scene).expect("a frame");
        let f = out.join(format!("{shot}.png"));
        image::save_buffer(&f, &img, w, ht, image::ColorType::Rgba8).expect("saving");
        println!("saved {}", f.display());
    }
}
