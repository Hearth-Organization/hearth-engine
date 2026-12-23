//! The anime look test: one character in a small field (clumped grass, round trees, hills, a painted sky), drawn
//! with the toon material, ink lines and flat tone, and the same shot in the standard look for comparison.
//!
//! cargo run --release -p hearth-game --example anime_look -- <model.glb> <out folder> [shot]
//! shots: front (default), side, low, evening

use glam::{Mat4, Quat, Vec3};
use hearth_render::{shapes, Camera, Fog, Material, MaterialKind, MeshData, Object, Post, Renderer, Scene, Sky, Sun, Vertex};

fn rng(seed: &mut u64) -> f32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    (*seed % 100_000) as f32 / 100_000.0
}

fn toon(color: [f32; 3], rough: f32) -> Material {
    Material { color: [color[0], color[1], color[2], 1.0], roughness: rough, kind: MaterialKind::Toon, ..Material::default() }
}

fn toon_bg(color: [f32; 3]) -> Material {
    Material { ink: false, ..toon(color, 0.95) }
}

fn hash(x: i32, y: i32, k: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(374761393) ^ (y as u32).wrapping_mul(668265263) ^ k.wrapping_mul(2246822519);
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    ((h ^ (h >> 16)) & 0xffff) as f32 / 65535.0
}

/// Smooth noise that repeats every `period` cells.
fn noise(x: f32, y: f32, period: i32, k: u32) -> f32 {
    let (xi, yi) = (x.floor() as i32, y.floor() as i32);
    let (fx, fy) = (x - x.floor(), y - y.floor());
    let (ux, uy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let w = |a: i32| a.rem_euclid(period);
    let a = hash(w(xi), w(yi), k);
    let b = hash(w(xi + 1), w(yi), k);
    let c = hash(w(xi), w(yi + 1), k);
    let d = hash(w(xi + 1), w(yi + 1), k);
    (a + (b - a) * ux) + ((c + (d - c) * ux) - (a + (b - a) * ux)) * uy
}

/// The painted ground: patches of two greens with short brush strokes, repeating.
fn ground_picture(n: usize) -> Vec<u8> {
    let mut px = vec![0u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let (u, v) = (x as f32 / n as f32, y as f32 / n as f32);
            let patch = noise(u * 6.0, v * 6.0, 6, 1) * 0.6 + noise(u * 14.0, v * 14.0, 14, 2) * 0.4;
            let stroke = noise(u * 90.0, v * 22.0, 90, 3);
            let mut c: [f32; 3] = if patch > 0.52 { [0.86, 0.95, 0.62] } else { [0.74, 0.88, 0.52] };
            if stroke > 0.72 {
                c = [c[0] * 0.82, c[1] * 0.86, c[2] * 0.8];
            }
            if stroke < 0.16 {
                c = [c[0] * 1.07, c[1] * 1.05, c[2] * 1.08];
            }
            let i = (y * n + x) * 4;
            for k in 0..3 {
                px[i + k] = (c[k].min(1.0) * 255.0) as u8;
            }
            px[i + 3] = 255;
        }
    }
    px
}

/// A clump of painted leaves: overlapping leaf shapes, lighter tips, darker gaps; see-through round the edge.
fn leaf_picture(n: usize) -> Vec<u8> {
    let mut px = vec![0u8; n * n * 4];
    let mut seed = 77u64;
    let leaves: Vec<(f32, f32, f32, f32)> = (0..46)
        .map(|_| {
            let a = rng(&mut seed) * std::f32::consts::TAU;
            let r = rng(&mut seed).sqrt() * 0.36;
            (0.5 + a.cos() * r, 0.5 + a.sin() * r, 0.07 + rng(&mut seed) * 0.05, rng(&mut seed) * std::f32::consts::TAU)
        })
        .collect();
    for y in 0..n {
        for x in 0..n {
            let (u, v) = (x as f32 / n as f32, y as f32 / n as f32);
            let mut best: Option<(f32, usize)> = None;
            for (k, &(cx, cy, r, ang)) in leaves.iter().enumerate() {
                let (dx, dy) = (u - cx, v - cy);
                let (ca, sa) = (ang.cos(), ang.sin());
                let (lx, ly) = ((dx * ca + dy * sa) / r, (-dx * sa + dy * ca) / (r * 0.55));
                let d = lx * lx + ly * ly;
                if d < 1.0 {
                    best = Some((d, k));
                }
            }
            let i = (y * n + x) * 4;
            if let Some((d, k)) = best {
                let tip = if v < leaves[k].1 - leaves[k].2 * 0.2 { 1.0 } else { 0.0 };
                let edge = if d > 0.78 { 0.78 } else { 1.0 };
                let g = (0.82 + 0.18 * tip) * edge;
                let c = [0.70 * g, 0.92 * g, 0.62 * g];
                for j in 0..3 {
                    px[i + j] = (c[j] * 255.0) as u8;
                }
                px[i + 3] = 255;
            }
        }
    }
    px
}

/// A tree's crown: leaf cards over a ball, every card's light worked out from the ball's shape (so the crown shades
/// as one soft mass, as painted trees do), in one mesh.
fn crown(seed: &mut u64, radius: f32, cards: usize) -> MeshData {
    crown_leafy(seed, radius, cards, 1.0)
}

/// The same with smaller leaf clumps (`leaf` times the size), for crowns seen close.
fn crown_leafy(seed: &mut u64, radius: f32, cards: usize, leaf: f32) -> MeshData {
    let mut m = MeshData::default();
    for _ in 0..cards {
        let z = rng(seed) * 2.0 - 1.0;
        let a = rng(seed) * std::f32::consts::TAU;
        let dir = Vec3::new((1.0 - z * z).sqrt() * a.cos(), (1.0 - z * z).sqrt() * a.sin(), z * 0.8);
        let centre = dir * radius * (0.65 + rng(seed) * 0.35);
        let side = dir.cross(Vec3::Z).try_normalize().unwrap_or(Vec3::X).lerp(Vec3::new(rng(seed) - 0.5, rng(seed) - 0.5, 0.0), 0.3).normalize();
        let up = side.cross(dir).normalize();
        let s = radius * (0.55 + rng(seed) * 0.25) * leaf;
        let base = m.vertices.len() as u32;
        for (cu, cv) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let p = centre + side * cu * s + up * cv * s;
            let normal = (p * 0.8 + dir * radius * 0.6).normalize();
            m.vertices.push(Vertex { pos: p.into(), normal: normal.into(), uv: [cu * 0.5 + 0.5, 0.5 - cv * 0.5] });
        }
        m.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    m
}

/// Painted pale bricks with thin mortar (a gate pillar's wall), one picture a few rows high.
fn brick_picture(n: usize, base: [f32; 3], mortar: [f32; 3], rows: usize) -> Vec<u8> {
    let mut px = vec![0u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let (u, v) = (x as f32 / n as f32, y as f32 / n as f32);
            let row = (v * rows as f32).floor();
            let shift = if row as i32 % 2 == 0 { 0.0 } else { 0.5 };
            let bu = u * (rows as f32 / 2.0) + shift;
            let fu = bu - bu.floor();
            let fv = v * rows as f32 - row;
            let line = fu < 0.025 || fu > 0.975 || fv < 0.05 || fv > 0.95;
            let tint = 0.94 + 0.06 * hash(bu.floor() as i32, row as i32, 9);
            let c = if line { mortar } else { [base[0] * tint, base[1] * tint, base[2] * tint] };
            let i = (y * n + x) * 4;
            for k in 0..3 {
                px[i + k] = (c[k].clamp(0.0, 1.0) * 255.0) as u8;
            }
            px[i + 3] = 255;
        }
    }
    px
}

/// Weathered grey boards standing side by side, with dark gaps.
fn wood_picture(n: usize) -> Vec<u8> {
    let mut px = vec![0u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let (u, v) = (x as f32 / n as f32, y as f32 / n as f32);
            let board = (u * 5.0).floor();
            let fu = u * 5.0 - board;
            let grain = noise(u * 5.0 * 3.0, v * 40.0, 40, 11 + board as u32);
            let t = 0.9 + 0.1 * hash(board as i32, 0, 4) + (grain - 0.5) * 0.08;
            let mut c = [0.50 * t, 0.52 * t, 0.53 * t];
            if fu < 0.04 || fu > 0.96 {
                c = [0.22, 0.23, 0.25];
            }
            let i = (y * n + x) * 4;
            for k in 0..3 {
                px[i + k] = (c[k].clamp(0.0, 1.0) * 255.0) as u8;
            }
            px[i + 3] = 255;
        }
    }
    px
}

/// A manor's front: red-brown brick with cream-framed tall windows, two across and two up.
fn facade_picture(n: usize) -> Vec<u8> {
    let mut px = brick_picture(n, [0.62, 0.40, 0.34], [0.55, 0.36, 0.31], 24);
    for y in 0..n {
        for x in 0..n {
            let (u, v) = (x as f32 / n as f32, y as f32 / n as f32);
            let (cu, cv) = ((u * 2.0).fract(), (v * 2.0).fract());
            let inside = cu > 0.3 && cu < 0.7 && cv > 0.2 && cv < 0.85;
            let frame = cu > 0.26 && cu < 0.74 && cv > 0.16 && cv < 0.89;
            let c = if inside {
                if (cu - 0.5).abs() < 0.015 || (cv - 0.5).abs() < 0.015 { [0.92, 0.9, 0.84] } else { [0.30, 0.36, 0.44] }
            } else if frame {
                [0.92, 0.9, 0.84]
            } else {
                continue;
            };
            let i = (y * n + x) * 4;
            for k in 0..3 {
                px[i + k] = (c[k] * 255.0) as u8;
            }
        }
    }
    px
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let model = args.get(1).cloned().unwrap_or_default();
    let out = std::path::PathBuf::from(args.get(2).cloned().unwrap_or_else(|| "anime-out".into()));
    let shot = args.get(3).cloned().unwrap_or_else(|| "front".into());
    // expressions to show (VRM: happy, angry, sad, surprised, relaxed, blink, aa...), "name" or "name:strength", comma-separated
    let expr = args.get(4).cloned().unwrap_or_default();
    let studio = ["stand", "bust", "legs"].contains(&shot.as_str());
    let court = shot == "courtyard" || shot == "face" || shot.starts_with("clip");
    let (w, h) = if shot == "clipv" { (720u32, 1280u32) } else { (1280u32, 720u32) };
    // SIZE=WxH for big stills (e.g. 1800x2700 for a tall, sharp picture of one character)
    let (w, h) = std::env::var("SIZE").ok().and_then(|v| v.split_once('x').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))).unwrap_or((w, h));
    std::fs::create_dir_all(&out).unwrap();
    let mut r = Renderer::headless(w, h).expect("a graphics card (or lavapipe)");
    println!("drawing with {}", r.adapter_name);

    let sphere = r.add_mesh(&shapes::sphere(24, 36)).unwrap();
    let cone = r.add_mesh(&shapes::cone(7)).unwrap();
    let cyl = r.add_mesh(&shapes::cylinder(10)).unwrap();
    let ground = r.add_mesh(&shapes::subdivide(&shapes::plane(400.0), 3)).unwrap();
    let ground_tex = r.add_texture(&ground_picture(512), 512, 512).unwrap();
    let leaf_tex = r.add_texture(&leaf_picture(256), 256, 256).unwrap();
    let painted = |c: [f32; 3]| Material { texture: Some(ground_tex), uv_scale: 9.0, ..toon_bg(c) };
    let leaves = |c: [f32; 3]| Material { texture: Some(leaf_tex), alpha_cutoff: 0.5, double_sided: true, ..toon_bg(c) };

    let mut objs: Vec<(Object, bool)> = Vec::new(); // (object, part of the character)
    let mut put = |mesh, t: Mat4, m: Material| objs.push((Object { mesh, transform: t, material: m }, false));

    let mut seed = 0x9e3779b97f4a7c15u64;
    if court {
        // A courtyard by a gate: a cream brick pillar and wall, a weathered wooden gate, a tree behind the wall,
        // a manor with a dome far off, trees in front of it.
        let cube = r.add_mesh(&shapes::cube()).unwrap();
        let brick = r.add_texture(&brick_picture(512, [0.95, 0.93, 0.86], [0.80, 0.79, 0.74], 8), 512, 512).unwrap();
        let wood = r.add_texture(&wood_picture(512), 512, 512).unwrap();
        let facade = r.add_texture(&facade_picture(512), 512, 512).unwrap();
        let bricks = |c: [f32; 3]| Material { texture: Some(brick), uv_scale: 1.6, ..toon_bg(c) };
        let boxed = |p: Vec3, size: Vec3, turn: f32| Mat4::from_scale_rotation_translation(size, Quat::from_rotation_z(turn), p);
        put(ground, Mat4::IDENTITY, painted([0.30, 0.50, 0.20]));
        // the pillar and its cap
        put(cube, boxed(Vec3::new(-1.7, 3.4, 2.0), Vec3::new(1.2, 1.2, 4.0), 0.0), bricks([1.0, 1.0, 1.0]));
        put(cube, boxed(Vec3::new(-1.7, 3.4, 4.1), Vec3::new(1.45, 1.45, 0.25), 0.0), bricks([1.0, 1.0, 1.0]));
        // the wall running back to the right from it
        let wall_turn = 1.05f32;
        let dir = Vec3::new(wall_turn.cos(), wall_turn.sin(), 0.0);
        put(cube, boxed(Vec3::new(-1.7, 3.4, 0.0) + dir * 6.0 + Vec3::Z * 1.6, Vec3::new(12.0, 0.5, 3.2), wall_turn), bricks([1.0, 1.0, 1.0]));
        put(cube, boxed(Vec3::new(-1.7, 3.4, 0.0) + dir * 6.0 + Vec3::Z * 3.25, Vec3::new(12.0, 0.65, 0.12), wall_turn), bricks([0.95, 0.95, 0.95]));
        // the gate, left of the pillar
        put(cube, boxed(Vec3::new(-4.2, 3.7, 1.7), Vec3::new(3.6, 0.14, 3.4), -0.12), Material { texture: Some(wood), uv_scale: 3.0, ..toon_bg([1.0, 1.0, 1.0]) });
        put(cube, boxed(Vec3::new(-4.2, 3.62, 1.2), Vec3::new(3.6, 0.1, 0.16), -0.12), toon_bg([0.28, 0.29, 0.31]));
        put(cube, boxed(Vec3::new(-4.2, 3.62, 2.6), Vec3::new(3.6, 0.1, 0.16), -0.12), toon_bg([0.28, 0.29, 0.31]));
        // a tree behind the wall
        put(cyl, Mat4::from_scale_rotation_translation(Vec3::new(0.3, 0.3, 4.0), Quat::IDENTITY, Vec3::new(-0.6, 6.6, 2.0)), toon_bg([0.30, 0.20, 0.13]));
        for (off, rad) in [(Vec3::new(0.0, 0.0, 0.0), 2.4), (Vec3::new(1.5, 0.6, -0.8), 1.8), (Vec3::new(-1.2, 0.8, -0.6), 1.7), (Vec3::new(0.4, -0.4, 1.4), 1.6)] {
            let mesh = r.add_mesh(&crown_leafy(&mut seed, rad, 320, 0.45)).unwrap();
            put(mesh, Mat4::from_translation(Vec3::new(-0.6, 6.6, 5.2) + off), leaves([0.38, 0.72, 0.42]));
        }
        // the manor far off on the right, its roof, a dome behind and a spire
        let manor = Vec3::new(16.0, 34.0, 0.0);
        put(cube, boxed(manor + Vec3::new(0.0, 0.0, 5.0), Vec3::new(26.0, 8.0, 10.0), -0.08), Material { texture: Some(facade), uv_scale: 5.0, ..toon_bg([1.0, 1.0, 1.0]) });
        put(cube, boxed(manor + Vec3::new(0.0, 0.0, 10.8), Vec3::new(26.4, 8.4, 1.6), -0.08), toon_bg([0.42, 0.50, 0.58]));
        for k in 0..6 {
            put(cone, Mat4::from_scale_rotation_translation(Vec3::new(1.0, 1.0, 1.2), Quat::IDENTITY, manor + Vec3::new(-11.0 + k as f32 * 4.4, -4.0, 12.0)), toon_bg([0.42, 0.50, 0.58]));
        }
        put(sphere, Mat4::from_scale_rotation_translation(Vec3::new(12.0, 12.0, 9.0), Quat::IDENTITY, Vec3::new(4.0, 52.0, 4.0)), toon_bg([0.36, 0.52, 0.56]));
        put(cone, Mat4::from_scale_rotation_translation(Vec3::new(0.9, 0.9, 9.0), Quat::IDENTITY, manor + Vec3::new(9.0, 2.0, 15.0)), toon_bg([0.62, 0.64, 0.66]));
        put(cyl, Mat4::from_scale_rotation_translation(Vec3::new(1.6, 1.6, 6.0), Quat::IDENTITY, manor + Vec3::new(9.0, 2.0, 11.0)), toon_bg([0.80, 0.78, 0.72]));
        for k in 0..7 {
            let p = Vec3::new(5.0 + k as f32 * 3.4, 22.0 + rng(&mut seed) * 4.0, 2.2 + rng(&mut seed) * 1.5);
            let rad = 2.4 + rng(&mut seed);
            let mesh = r.add_mesh(&crown(&mut seed, rad, 60)).unwrap();
            put(mesh, Mat4::from_translation(p), leaves([0.28, 0.62, 0.48]));
        }
    } else {
    // The ground and rolling hills behind, painted.
    put(ground, Mat4::IDENTITY, painted([0.30, 0.50, 0.20]));
    let mut seed = 0x9e3779b97f4a7c15u64;
    for k in 0..7 {
        let a = -1.1 + k as f32 * 0.36;
        let d = 70.0 + rng(&mut seed) * 50.0;
        let p = Vec3::new(a.sin() * d, a.cos() * d, -6.0);
        let s = Vec3::new(28.0 + rng(&mut seed) * 20.0, 24.0 + rng(&mut seed) * 14.0, 9.0 + rng(&mut seed) * 8.0);
        put(sphere, Mat4::from_scale_rotation_translation(s, Quat::IDENTITY, p), painted([0.32, 0.52, 0.24]));
    }
    // Trees: a trunk and a crown of painted leaf clumps.
    let tree_at = [(-9.0, 14.0, 1.0), (-14.0, 24.0, 1.3), (11.0, 19.0, 1.1), (18.0, 34.0, 1.4), (-24.0, 40.0, 1.5), (6.0, 46.0, 1.2), (30.0, 22.0, 1.0)];
    for &(x, y, s) in &tree_at {
        put(cyl, Mat4::from_scale_rotation_translation(Vec3::new(0.3 * s, 0.3 * s, 3.4 * s), Quat::IDENTITY, Vec3::new(x, y, 1.7 * s)), toon_bg([0.30, 0.20, 0.13]));
        for b in 0..3 {
            let ang = b as f32 * 2.1 + rng(&mut seed);
            let off = if b == 0 { Vec3::ZERO } else { Vec3::new(ang.cos() * 1.4, ang.sin() * 1.4, -0.6 + rng(&mut seed) * 0.6) * s };
            let mesh = r.add_mesh(&crown(&mut seed, (2.2 - b as f32 * 0.3) * s, 70)).unwrap();
            let shade = 0.9 + rng(&mut seed) * 0.2;
            put(mesh, Mat4::from_translation(Vec3::new(x, y, 4.6 * s) + off), leaves([0.46 * shade, 0.80 * shade, 0.36 * shade]));
        }
    }
    // Bushes: small crowns.
    for _ in 0..16 {
        let a = rng(&mut seed) * std::f32::consts::TAU;
        let d = 7.0 + rng(&mut seed) * 28.0;
        let p = Vec3::new(a.cos() * d, a.sin().abs() * d + 4.0, 0.5);
        let rad = 0.9 + rng(&mut seed) * 0.4;
        let mesh = r.add_mesh(&crown(&mut seed, rad, 26)).unwrap();
        put(mesh, Mat4::from_translation(p) * Mat4::from_scale(Vec3::new(1.4, 1.0, 0.75)), leaves([0.40, 0.74, 0.32]));
    }
    // A few grass tufts and flowers near by.
    for _ in 0..140 {
        let x = -10.0 + rng(&mut seed) * 20.0;
        let y = -3.0 + rng(&mut seed) * 14.0;
        if x.abs() < 0.9 && y.abs() < 0.9 {
            continue;
        }
        let g = 0.9 + rng(&mut seed) * 0.2;
        for b in 0..3 {
            let lean = Quat::from_rotation_y((b as f32 - 1.0) * 0.4) * Quat::from_rotation_x(rng(&mut seed) * 0.3 - 0.15);
            let hgt = 0.16 + rng(&mut seed) * 0.14;
            put(cone, Mat4::from_scale_rotation_translation(Vec3::new(0.04, 0.04, hgt), lean, Vec3::new(x + b as f32 * 0.04, y, hgt * 0.5)), toon_bg([0.30 * g, 0.60 * g, 0.20 * g]));
        }
        if rng(&mut seed) < 0.18 {
            let c = if rng(&mut seed) < 0.5 { [0.97, 0.95, 0.9] } else { [0.98, 0.8, 0.3] };
            put(sphere, Mat4::from_scale_rotation_translation(Vec3::splat(0.05), Quat::IDENTITY, Vec3::new(x + 0.1, y + 0.1, 0.24)), toon_bg(c));
        }
    }

    }

    // The character, standing in the middle, 5 ft 5 in tall, facing the camera.
    let file = hearth_assets::load(std::path::Path::new(&model)).expect("the character model");
    // the creator: face sculpting (FACE=preset), colours (COLORS=preset), then body sliders (SHAPE=preset)
    let mut file = file;
    if let Ok(p) = std::env::var("FACE") {
        println!("face sculpted: {}", hearth_charmaker::face::apply(&mut file, &hearth_charmaker::face::Face::from_spec(&p)));
    }
    if let Ok(p) = std::env::var("HAIR") {
        println!("hair: {} locks", hearth_charmaker::hair::apply(&mut file, &hearth_charmaker::hair::Style::preset(&p)));
    }
    if let Ok(p) = std::env::var("COLORS") {
        hearth_charmaker::colors::apply(&mut file, &hearth_charmaker::colors::Colors::preset(&p));
    }
    // (FINE=0: the base's own flat skin and boxy limbs, to compare)
    let fine = std::env::var("FINE").map(|v| v != "0").unwrap_or(true);
    if fine {
        let size = std::env::var("SKIN").ok().and_then(|v| v.parse().ok()).unwrap_or(4096);
        println!("anatomy painted: {}", hearth_charmaker::refine::paint_anatomy(&mut file, size, 1.0));
    }
    let mut file = match std::env::var("SHAPE") {
        Ok(p) => hearth_charmaker::shape::reshape(&file, &hearth_charmaker::shape::Body::from_spec(&p)),
        Err(_) => file,
    };
    if fine {
        hearth_charmaker::refine::round_out(&mut file, 2);
    }
    let (up, notes) = hearth_game::models::upload(&mut r, file);
    for n in notes {
        println!("model: {n}");
    }
    let parts = up.flat_parts();
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    // its size from every mesh in its node tree, placed as drawn
    let mut todo: Vec<(usize, Mat4)> = up.file.roots.iter().map(|&n| (n, up.settings.upright().matrix())).collect();
    while let Some((n, parent)) = todo.pop() {
        let Some(node) = up.file.nodes.get(n) else { continue };
        let m = parent * Mat4::from_scale_rotation_translation(node.scale, node.rotation, node.translation);
        if let Some(mesh) = node.mesh.and_then(|k| up.file.meshes.get(k)) {
            for (data, _) in &mesh.parts {
                for v in &data.vertices {
                    let p = m.transform_point3(Vec3::from(v.pos));
                    lo = lo.min(p);
                    hi = hi.max(p);
                }
            }
        }
        todo.extend(node.children.iter().map(|&c| (c, m)));
    }
    let tall = (hi.z - lo.z).max(0.01);
    let scale = if model.ends_with(".vrm") { 1.0 } else { 1.65 / tall };
    let place = Mat4::from_translation(Vec3::new(0.0, 0.0, -lo.z * scale)) * Mat4::from_scale(Vec3::splat(scale)) * Mat4::from_translation(Vec3::new(-(lo.x + hi.x) * 0.5, -(lo.y + hi.y) * 0.5, 0.0));
    let stand = if court { Vec3::new(1.0, 0.4, 0.0) } else { Vec3::ZERO };
    let place = Mat4::from_translation(stand) * Mat4::from_rotation_z(if model.ends_with(".vrm") { 0.3 } else { -std::f32::consts::FRAC_PI_2 + 0.3 } + std::env::var("TURN").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0).to_radians()) * place;
    println!("model: {} parts, {:.2} tall as made, scaled {:.3}", parts.len(), tall, scale);
    // A relaxed standing pose instead of the T-pose: the upper arms turned down (in the world, round the model's
    // front-to-back axis), by bone name (VRoid's and Mixamo's).
    let file = &up.file;
    let mut world = vec![Mat4::IDENTITY; file.nodes.len()];
    let mut locals: Vec<Quat> = file.nodes.iter().map(|n| n.rotation).collect();
    let mut todo: Vec<(usize, Mat4, bool)> = file.roots.iter().map(|&n| (n, Mat4::IDENTITY, false)).collect();
    while let Some((n, parent, turned)) = todo.pop() {
        let node = &file.nodes[n];
        let mut rot = node.rotation;
        let lower = |name: &str| name.to_ascii_lowercase();
        let name = lower(&node.name);
        // the arm and the bones beside it that carry the sleeve (VRoid's J_Aim/J_Sec ..._TopsUpperArm), once each
        let left = name.contains("l_upperarm") || name.contains("l_topsupperarm") || name.ends_with("leftarm");
        let right = name.contains("r_upperarm") || name.contains("r_topsupperarm") || name.ends_with("rightarm");
        let down = if turned { None } else if left { Some(-1.2f32) } else if right { Some(1.2f32) } else { None };
        if let Some(a) = down {
            let (_, parent_rot, _) = parent.to_scale_rotation_translation();
            rot = parent_rot.inverse() * Quat::from_rotation_z(a) * parent_rot * rot;
        }
        locals[n] = rot;
        let m = parent * Mat4::from_scale_rotation_translation(node.scale, rot, node.translation);
        world[n] = m;
        let now_turned = turned || down.is_some();
        todo.extend(node.children.iter().map(|&c| (c, m, now_turned)));
    }
    // each drawn part's node, in the order flat_parts walks them
    let mut part_node = Vec::new();
    let mut part_of = Vec::new();
    let mut walk: Vec<usize> = file.roots.clone();
    while let Some(n) = walk.pop() {
        if let Some(k) = file.nodes[n].mesh {
            for pi in 0..file.meshes[k].parts.len() {
                part_node.push(n);
                part_of.push((k, pi));
            }
        }
        walk.extend(file.nodes[n].children.iter().copied());
    }
    // the hair and cloth swing (VRM spring bones), settled for a moment so they hang
    // the still pose: a natural stance from a motion (MOTION, at MOTION_START seconds) through the retargeter and the
    // model's own constraints (sleeves follow the arms); without one, the arms turned down
    let still_rest: Vec<Quat> = file.nodes.iter().map(|n| n.rotation).collect();
    let mut still_moved = None;
    let still_motion = std::env::var("MOTION").ok().and_then(|p| {
        if p.to_ascii_lowercase().ends_with(".bvh") {
            hearth_game::retarget::Bvh::parse(&std::fs::read_to_string(&p).ok()?).ok().map(hearth_game::retarget::Motion::from_bvh)
        } else {
            hearth_game::retarget::Motion::from_clip(&hearth_assets::load(std::path::Path::new(&p)).ok()?, 0)
        }
    });
    if let Some(m) = &still_motion {
        match hearth_game::retarget::Retarget::new(m, file, &still_rest, hearth_game::retarget::names_for(m)) {
          Err(e) => println!("motion: can't fit it: {e}"),
          Ok(mut fit) => {
            fit.turn(std::env::var("MOTION_TURN").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0).to_radians());
            let t: f32 = std::env::var("MOTION_START").ok().and_then(|v| v.parse().ok()).unwrap_or(0.5);
            let mut p = still_rest.clone();
            still_moved = fit.pose(m, t, &still_rest, &mut p);
            hearth_game::retarget::relax_hands(file, &still_rest, &mut p);
            // the head level and looking ahead (a portrait), the body as recorded
            for (b, n) in &file.humanoid {
                if b == "head" || b == "neck" {
                    p[*n] = still_rest[*n];
                }
            }
            locals = p;
          }
        }
    }
    hearth_game::vrm::apply_constraints(file, &still_rest, &mut locals, still_moved);
    world = hearth_game::vrm::world_matrices_moved(file, &locals, still_moved);
    let mut springs = hearth_game::vrm::Springs::new(file, &locals);
    if !springs.is_empty() {
        println!("model: {} swinging joints", springs.len());
        for _ in 0..90 {
            world = springs.step_moved(file, &mut locals.clone(), still_moved, 1.0 / 30.0);
        }
    }
    // anime face shadows on the face's skin
    let face_part: Vec<bool> = part_of
        .iter()
        .map(|&(k, pi)| {
            let name = file.meshes[k].parts[pi].1.and_then(|m| file.materials.get(m)).map(|m| m.name.to_ascii_lowercase()).unwrap_or_default();
            name.contains("face") && name.contains("skin")
        })
        .collect();
    // anime hair gets its shine band
    let hair_part: Vec<bool> = part_of
        .iter()
        .map(|&(k, pi)| file.meshes[k].parts[pi].1.and_then(|m| file.materials.get(m)).map(|m| m.name.to_ascii_lowercase().contains("hair")).unwrap_or(false))
        .collect();
    let set_face = |r: &mut Renderer, model_mesh: hearth_render::MeshId, k: usize, pi: usize, weights: &[(usize, f32)], face: bool| {
        let mut verts = file.meshes[k].shaped(pi, weights);
        if face {
            hearth_game::vrm::face_normals(&mut verts, Vec3::Z);
        }
        r.update_mesh(model_mesh, &verts).unwrap();
    };
    for (i, &face) in face_part.iter().enumerate() {
        if face && model.ends_with(".vrm") {
            let (k, pi) = part_of[i];
            set_face(&mut r, parts[i].0.mesh, k, pi, &[], true);
        }
    }
    let upright = up.settings.upright().matrix();
    // the expression: face shapes mixed into the parts that have them
    let wanted: Vec<(String, f32)> = expr
        .split(',')
        .filter(|e| !e.is_empty())
        .map(|e| match e.split_once(':') {
            Some((n, w)) => (n.to_string(), w.parse().unwrap_or(1.0)),
            None => (e.to_string(), 1.0),
        })
        .collect();
    if !wanted.is_empty() {
        let names: Vec<&str> = file.expressions.iter().map(|e| e.name.as_str()).collect();
        println!("expressions in the model: {}", names.join(", "));
        let w: Vec<(&str, f32)> = wanted.iter().map(|(n, s)| (n.as_str(), *s)).collect();
        for (mesh, part, weights) in file.expression_weights(&w) {
            if let Some(i) = part_of.iter().position(|&p| p == (mesh, part)) {
                set_face(&mut r, parts[i].0.mesh, mesh, part, &weights, face_part[i] && model.ends_with(".vrm"));
            }
        }
    }
    let mut skinned = Vec::new();
    let mut skinned_info = Vec::new(); // (skin, part index)
    let part_meshes: Vec<hearth_render::MeshId> = parts.iter().map(|(m, _)| m.mesh).collect();
    for (i, (m, t)) in parts.into_iter().enumerate() {
        let mut mat = m.material;
        // a VRM brings its own anime materials; anything else is made toon here
        if mat.kind != MaterialKind::Toon {
            mat.kind = MaterialKind::Toon;
        }
        mat.roughness = mat.roughness.max(0.35);
        mat.metallic = 0.0;
        if fine {
            let (k, pi) = part_of[i];
            let name = file.meshes[k].parts[pi].1.and_then(|m| file.materials.get(m)).map(|m| m.name.to_ascii_lowercase()).unwrap_or_default();
            if name.contains("skin") {
                mat.through = 1.0;
                mat.shade = Some([0.90, 0.70, 0.70]);
            }
            // (lashes, brows and eyes lie a hair off the face: their shadows ran down the cheeks in streaks)
            mat.no_shadow |= ["lash", "brow", "line", "iris", "highlight", "white", "mouth", "face"].iter().any(|w| name.contains(w));
        }
        mat.clear_coat = if hair_part.get(i).copied().unwrap_or(false) && std::env::var("SHINE").map(|v| v != "0").unwrap_or(true) { 1.0 } else { 0.0 };
        let skin = part_node.get(i).and_then(|&n| file.nodes[n].skin).and_then(|k| file.skins.get(k));
        match skin {
            Some(skin) => {
                let bones = skin.joints.iter().zip(&skin.inverse_bind).map(|(&j, ib)| world[j] * *ib).collect();
                skinned.push(hearth_render::SkinnedObject { object: Object { mesh: m.mesh, transform: place * upright, material: mat }, bones });
                skinned_info.push((file.nodes[part_node[i]].skin.unwrap_or(0), i));
            }
            None => objs.push((Object { mesh: m.mesh, transform: place * t, material: mat }, true)),
        }
    }

    let (eye, target, sun_dir, sun_col, sun_k, zen, hor) = match shot.as_str() {
        "stand" => (Vec3::new(1.5, -6.6, 1.25), Vec3::new(0.0, 0.0, 0.93), Vec3::new(-0.42, 0.62, -0.62), [1.0, 0.97, 0.92], 3.0, [0.10, 0.12, 0.20], [0.42, 0.44, 0.56]),
        "bust" => (Vec3::new(0.55, -2.3, 1.55), Vec3::new(0.0, 0.0, 1.42), Vec3::new(-0.42, 0.62, -0.62), [1.0, 0.97, 0.92], 3.0, [0.10, 0.12, 0.20], [0.42, 0.44, 0.56]),
        "legs" => (Vec3::new(0.8, -2.8, 0.75), Vec3::new(0.0, 0.0, 0.48), Vec3::new(-0.42, 0.62, -0.62), [1.0, 0.97, 0.92], 3.0, [0.10, 0.12, 0.20], [0.42, 0.44, 0.56]),
        "side" => (Vec3::new(-3.4, -2.2, 1.4), Vec3::new(0.0, 0.5, 1.0), Vec3::new(0.5, 0.4, -0.55), [1.0, 0.96, 0.88], 3.2, [0.04, 0.38, 0.85], [0.72, 0.92, 1.0]),
        "low" => (Vec3::new(0.6, -2.6, 0.35), Vec3::new(0.0, 0.0, 1.25), Vec3::new(-0.5, 0.6, -0.6), [1.0, 0.96, 0.88], 3.2, [0.04, 0.38, 0.85], [0.72, 0.92, 1.0]),
        "evening" => (Vec3::new(1.4, -3.6, 1.3), Vec3::new(0.0, 0.0, 1.0), Vec3::new(-0.8, 0.5, -0.18), [1.0, 0.62, 0.32], 2.8, [0.22, 0.20, 0.55], [1.0, 0.60, 0.38]),
        "clip" => (Vec3::new(1.75, -1.55, 1.4), Vec3::new(0.95, 0.42, 1.22), Vec3::new(0.35, 0.45, -0.75), [1.0, 0.97, 0.9], 3.2, [0.03, 0.42, 0.78], [0.78, 0.95, 1.0]),
        "clipv" => (Vec3::new(1.6, -2.1, 1.25), Vec3::new(0.97, 0.42, 1.0), Vec3::new(0.35, 0.45, -0.75), [1.0, 0.97, 0.9], 3.2, [0.03, 0.42, 0.78], [0.78, 0.95, 1.0]),
        "face" => (Vec3::new(1.35, -0.55, 1.5), Vec3::new(0.97, 0.42, 1.45), Vec3::new(0.35, 0.45, -0.75), [1.0, 0.97, 0.9], 3.2, [0.03, 0.42, 0.78], [0.78, 0.95, 1.0]),
        "courtyard" => (Vec3::new(1.9, -2.2, 0.75), Vec3::new(0.4, 2.5, 1.95), Vec3::new(0.35, 0.45, -0.75), [1.0, 0.97, 0.9], 3.2, [0.03, 0.42, 0.78], [0.78, 0.95, 1.0]),
        _ => (Vec3::new(1.2, -3.8, 1.35), Vec3::new(0.0, 0.0, 1.0), Vec3::new(-0.45, 0.55, -0.6), [1.0, 0.96, 0.88], 3.2, [0.04, 0.38, 0.85], [0.72, 0.92, 1.0]),
    };
    let base = Scene {
        camera: Camera { eye, target, fov: if let Some(f) = std::env::var("FOV").ok().and_then(|v| v.parse::<f32>().ok()) { f } else if shot == "stand" { 17.0 } else if shot == "bust" { 20.0 } else if shot == "legs" { 22.0 } else if shot == "courtyard" { 48.0 } else if shot == "face" { 30.0 } else if shot == "clip" { 36.0 } else if shot == "clipv" { 52.0 } else { 42.0 }, far: 2000.0, ..Camera::default() },
        sun: Some(Sun { direction: sun_dir, color: sun_col, intensity: sun_k }),
        ambient: [0.25, 0.30, 0.40],
        sky: Some(Sky { zenith: zen, horizon: hor, ground: [0.2, 0.3, 0.15], physical: false, stars: 0.0, clouds: if studio { 0.0 } else { 0.6 }, moon: 0.0 }),
        fog: Some(Fog { color: [hor[0] * 0.9, hor[1] * 0.9, hor[2]], density: 0.006, height_falloff: 0.05, base_height: 0.0, max: 0.6, sun_glow: 0.2 }),
        shadows: true,
        exposure: 1.0,
        ..Scene::default()
    };

    if studio {
        // (a plain gray room: just the figure)
        objs.retain(|o| o.1);
        let floor = r.add_mesh(&shapes::plane(60.0)).unwrap();
        objs.push((Object { mesh: floor, transform: Mat4::IDENTITY, material: toon_bg([0.20, 0.21, 0.27]) }, false));
    }
    // The anime look.
    let mut anime = base.clone();
    anime.objects = objs.iter().map(|(o, _)| o.clone()).collect();
    anime.skinned = skinned.clone();
    anime.post = Post { ink: 2.2, flat_tone: true, bloom: 0.08, bloom_threshold: 0.8, light_wash: 0.3, light_wash_from: 20.0, saturation: 1.12, contrast: 1.08, ao: 0.0, reflections: 0.0, bounce: 0.0, smooth_edges: true, ..Post::default() };
    if studio {
        anime.post.light_wash = 0.0;
        anime.post.bloom = 0.04;
        anime.fog = None;
    }
    if shot.starts_with("clip") {
        // Six seconds: she turns side to side so her hair and skirt swing, blinks, talks, then smiles.
        let fps = 30u32;
        let frames = (fps as f32 * std::env::var("CLIP_SECONDS").ok().and_then(|v| v.parse().ok()).unwrap_or(6.0f32)) as u32;
        let tmp = out.join(format!(".{shot}.part.mp4"));
        let mut ff = std::process::Command::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{w}x{h}"), "-r", &fps.to_string(), "-i", "-"])
            .args(["-c:v", "libx264", "-preset", "veryfast", "-crf", "18", "-pix_fmt", "yuv420p", "-f", "mp4"])
            .arg(&tmp)
            .stdin(std::process::Stdio::piped())
            .spawn()
            .expect("ffmpeg");
        let hips = file.nodes.iter().position(|n| n.name.to_ascii_lowercase().ends_with("hips"));
        let spine = file.nodes.iter().position(|n| n.name.to_ascii_lowercase().ends_with("_c_spine") || n.name.eq_ignore_ascii_case("spine"));
        let head = file.nodes.iter().position(|n| n.name.to_ascii_lowercase().ends_with("_c_head") || n.name.eq_ignore_ascii_case("head"));
        let blink_at = [0.9f32, 2.6, 4.3, 5.5];
        // a motion (motion capture, BVH) to play on her: MOTION=file, MOTION_START=seconds in
        let rest: Vec<Quat> = file.nodes.iter().map(|n| n.rotation).collect();
        // a .bvh (motion capture) or any model with an animation (Mixamo's .fbx, a .glb)
        let motion = std::env::var("MOTION").ok().map(|p| {
            if p.to_ascii_lowercase().ends_with(".bvh") {
                hearth_game::retarget::Motion::from_bvh(hearth_game::retarget::Bvh::parse(&std::fs::read_to_string(&p).expect("the motion file")).expect("a BVH motion"))
            } else {
                let m = hearth_assets::load(std::path::Path::new(&p)).expect("the motion's model");
                hearth_game::retarget::Motion::from_clip(&m, 0).expect("the model has an animation")
            }
        });
        let start: f32 = std::env::var("MOTION_START").ok().and_then(|v| v.parse().ok()).unwrap_or(0.5);
        let yaw: f32 = std::env::var("MOTION_TURN").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0);
        let fit = motion.as_ref().map(|b| {
            let mut f = hearth_game::retarget::Retarget::new(b, file, &rest, hearth_game::retarget::names_for(b)).expect("the motion fits");
            f.turn(yaw.to_radians());
            f
        });
        let posed = |t: f32| -> (Vec<Quat>, Option<(usize, Vec3)>) {
            match (&motion, &fit) {
                (Some(b), Some(fit)) => {
                    let mut p = rest.clone();
                    let moved = fit.pose(b, start + t, &rest, &mut p);
                    hearth_game::retarget::relax_hands(file, &rest, &mut p);
                    hearth_game::vrm::apply_constraints(file, &rest, &mut p, moved);
                    (p, moved)
                }
                _ => {
                    let mut p = locals.clone();
                    hearth_game::vrm::apply_constraints(file, &rest, &mut p, None);
                    (p, None)
                }
            }
        };
        let (first, first_moved) = posed(0.0);
        let mut springs = hearth_game::vrm::Springs::new(file, &first);
        for _ in 0..90 {
            springs.step_moved(file, &mut first.clone(), first_moved, 1.0 / 30.0);
        }
        let cam_off = anime.camera.eye - anime.camera.target;
        let cam_target0 = anime.camera.target;
        let hips_node = file.humanoid.iter().find(|(n, _)| n == "hips").map(|&(_, i)| i);
        use std::io::Write;
        let stdin = ff.stdin.as_mut().unwrap();
        for f in 0..frames {
            let t = f as f32 / fps as f32;
            let (mut pose, moved) = posed(t);
            if motion.is_none() {
                let sway = (t * std::f32::consts::TAU / 2.4).sin();
                if let Some(n) = hips {
                    pose[n] = locals[n] * Quat::from_rotation_y(0.42 * sway);
                }
                if let Some(n) = spine {
                    pose[n] = locals[n] * Quat::from_rotation_y(0.12 * (t * std::f32::consts::TAU / 2.4 - 0.6).sin());
                }
                if let Some(n) = head {
                    pose[n] = locals[n] * Quat::from_rotation_y(-0.25 * sway) * Quat::from_rotation_x(0.06 * (t * 2.1).sin());
                }
            }
            let world = springs.step_moved(file, &mut pose, moved, 1.0 / fps as f32);
            // the camera follows her (the hips, level)
            if motion.is_some() {
                if let Some(h) = hips_node {
                    let at = (place * upright).transform_point3(world[h].w_axis.truncate());
                    anime.camera.target = Vec3::new(at.x, at.y, cam_target0.z);
                    anime.camera.eye = anime.camera.target + cam_off;
                }
            }
            for (k, (skin, _)) in skinned_info.iter().enumerate() {
                anime.skinned[k].bones = hearth_game::vrm::bones(file, *skin, &world);
            }
            // the face: blinks, talking (1.4 to 3.2 s), then a smile
            let blink = blink_at.iter().map(|&b| (1.0 - ((t - b).abs() / 0.09)).clamp(0.0, 1.0)).fold(0.0f32, f32::max);
            let talk = if (1.4..3.2).contains(&t) { ((t * 11.0).sin().abs() * 0.75) * (1.0 - ((t - 2.3).abs() / 0.9).clamp(0.0, 1.0)).sqrt() } else { 0.0 };
            let smile = ((t - 3.6) / 0.5).clamp(0.0, 1.0);
            let mut want: Vec<(&str, f32)> = vec![("aa", talk), ("happy", smile)];
            if smile < 0.5 {
                want.push(("blink", blink));
            }
            for (mesh, part, weights) in file.expression_weights(&want) {
                if let Some(i) = part_of.iter().position(|&p| p == (mesh, part)) {
                    set_face(&mut r, part_meshes[i], mesh, part, &weights, face_part[i] && model.ends_with(".vrm"));
                }
            }
            anime.time = t;
            let img = r.render(&anime).unwrap();
            stdin.write_all(&img).unwrap();
            if f % 30 == 0 {
                println!("frame {f} of {frames}");
            }
        }
        drop(ff.stdin.take());
        assert!(ff.wait().unwrap().success(), "ffmpeg failed");
        std::fs::rename(&tmp, out.join(format!("{shot}.mp4"))).unwrap();
        println!("saved {}", out.join(format!("{shot}.mp4")).display());
        return;
    }
    let img = r.render(&anime).unwrap();
    hearth_render::save_png(&out.join(format!("anime-{shot}.png")), &img, w, h).unwrap();

    // The same shot in the standard look.
    let mut plain = base.clone();
    plain.objects = objs
        .iter()
        .map(|(o, _)| {
            let mut o = o.clone();
            o.material.kind = MaterialKind::Standard;
            o
        })
        .collect();
    plain.skinned = skinned
        .iter()
        .map(|k| {
            let mut k = k.clone();
            k.object.material.kind = MaterialKind::Standard;
            k
        })
        .collect();
    plain.post = Post::default();
    let img = r.render(&plain).unwrap();
    hearth_render::save_png(&out.join(format!("standard-{shot}.png")), &img, w, h).unwrap();
    println!("saved {}", out.display());
}
