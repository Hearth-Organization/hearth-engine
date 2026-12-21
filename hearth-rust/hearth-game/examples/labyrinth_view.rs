//! Draws a labyrinth floor laid out by hand in a file (halls, rooms, carved blocks and chasms, torches, views; Neverdeep's
//! `data/labyrinths/*.json`): the halls and rooms are dug out of solid rock with `terrain_cuts::GroundCuts` (the same
//! digging as craters and tunnels, solid for physics), lit only by torches, seen from the third-person camera.
//!
//! cargo run --release -p hearth-game --example labyrinth_view -- floor.json out-folder [view,view...]

use glam::{Mat4, Vec3};
use hearth_game::terrain_cuts::{CutEdit, GroundCuts};
use hearth_render::{Camera, Fog, Material, MaterialKind, MeshData, Object, PointLight, Post, Renderer, Scene, Vertex};
use serde::Deserialize;

#[derive(Deserialize)]
struct Hall {
    from: [f32; 3],
    to: [f32; 3],
    radius: f32,
    floor: f32,
}
#[derive(Deserialize)]
struct Room {
    at: [f32; 3],
    radius: f32,
}
#[derive(Deserialize)]
struct Block {
    min: [f32; 3],
    max: [f32; 3],
    /// Rock put back (a bridge, a level floor, a pillar) instead of dug out.
    #[serde(default)]
    fill: bool,
}
#[derive(Deserialize)]
struct View {
    eye: [f32; 3],
    look: [f32; 3],
}
#[derive(Deserialize)]
struct Floor {
    name: String,
    cell: f32,
    halls: Vec<Hall>,
    rooms: Vec<Room>,
    /// Carved boxes after the halls and rooms, in order: halls with flat walls, chasms, and rock put back.
    #[serde(default)]
    blocks: Vec<Block>,
    torches: Vec<[f32; 3]>,
    /// Glows without a flame (x, y, z, red, green, blue): light from deep in a chasm, crystals, magma.
    #[serde(default)]
    glows: Vec<[f32; 6]>,
    views: std::collections::BTreeMap<String, View>,
}

fn hash(x: i64, y: i64, k: u64) -> f32 {
    let mut h = (x as u64).wrapping_mul(0x9E3779B97F4A7C15) ^ (y as u64).wrapping_mul(0xC2B2AE3D27D4EB4F) ^ k.wrapping_mul(0x165667B19E3779F9);
    h ^= h >> 31;
    h = h.wrapping_mul(0xD6E8FEB86659FD93);
    h ^= h >> 32;
    (h & 0xFFFFFF) as f32 / 0xFFFFFF as f32
}

/// A seamless stone picture: blocks of rock in a few greys, dark cracks between, grit.
fn stone(n: usize, base: [f32; 3], cells: i64, k: u64) -> Vec<u8> {
    let mut out = vec![0u8; n * n * 4];
    for j in 0..n {
        for i in 0..n {
            let (u, v) = (i as f32 / n as f32 * cells as f32, j as f32 / n as f32 * cells as f32);
            // nearest and second-nearest cell points (wrapping): flat stones and the cracks between them
            let (mut d1, mut d2, mut id) = (9.0f32, 9.0f32, 0.0);
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let (cx, cy) = (u.floor() as i64 + dx, v.floor() as i64 + dy);
                    let (wx, wy) = (cx.rem_euclid(cells), cy.rem_euclid(cells));
                    let p = (cx as f32 + hash(wx, wy, k), cy as f32 + hash(wx, wy, k + 1));
                    let d = ((p.0 - u).powi(2) + (p.1 - v).powi(2)).sqrt();
                    if d < d1 {
                        d2 = d1;
                        d1 = d;
                        id = hash(wx, wy, k + 2);
                    } else if d < d2 {
                        d2 = d;
                    }
                }
            }
            let crack = ((d2 - d1) / 0.06).clamp(0.0, 1.0);
            let grit = hash(i as i64, j as i64, k + 9) * 0.12;
            let shade = (0.78 + id * 0.34 + grit) * (0.35 + 0.65 * crack);
            for c in 0..3 {
                out[(j * n + i) * 4 + c] = ((base[c] * shade).clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8;
            }
            out[(j * n + i) * 4 + 3] = 255;
        }
    }
    out
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let floor: Floor = serde_json::from_str(&std::fs::read_to_string(&args[1]).expect("the floor file")).expect("a floor");
    let out = std::path::PathBuf::from(args.get(2).cloned().unwrap_or_else(|| "labyrinth".into()));
    std::fs::create_dir_all(&out).expect("the pictures' folder");
    let shots: Vec<String> = args.get(3).map(|s| s.split(',').map(String::from).collect()).unwrap_or_else(|| floor.views.keys().cloned().collect());

    // the rock: solid everywhere below the ground above (z 0), the halls and rooms dug out of it
    let mut cuts = GroundCuts::new(floor.cell);
    for h in &floor.halls {
        cuts.cut(CutEdit::Tunnel { from: h.from, to: h.to, radius: h.radius, floor: h.floor });
    }
    for r in &floor.rooms {
        cuts.cut(CutEdit::Dig { at: r.at, radius: r.radius });
    }
    for b in &floor.blocks {
        cuts.cut(if b.fill { CutEdit::FillBox { min: b.min, max: b.max } } else { CutEdit::DigBox { min: b.min, max: b.max } });
    }
    let ground = |_x: f32, _y: f32| 0.0f32;
    if let Ok(v) = std::env::var("PROBE") {
        // what's at a place: air (positive) or rock (negative), from the top down
        let p: Vec<f32> = v.split(',').filter_map(|t| t.parse().ok()).collect();
        for z in (0..30).map(|k| p[2] - k as f32 * 4.0) {
            eprintln!("({}, {}, {z}): {:.1}", p[0], p[1], cuts.field_at(&ground, Vec3::new(p[0], p[1], z)));
        }
        return;
    }
    let t0 = std::time::Instant::now();
    let s = cuts.surface(&ground, 20.0).expect("the floor fits (fewer than 16 million voxels)");
    eprintln!("{}: {} triangles in {:.1?}", floor.name, s.indices.len() / 3, t0.elapsed());

    // walls, roof and floor in stone; only what's underground
    let mut nrm = vec![Vec3::ZERO; s.positions.len()];
    for t in s.indices.chunks(3) {
        let (a, b, c) = (s.positions[t[0] as usize], s.positions[t[1] as usize], s.positions[t[2] as usize]);
        let f = (b - a).cross(c - a);
        for &k in t {
            nrm[k as usize] += f;
        }
    }
    let verts: Vec<Vertex> = s.positions.iter().zip(&nrm).map(|(p, n)| {
        let n = n.normalize_or_zero();
        // the picture laid on by the way the surface faces (no stretching on walls)
        let uv = if n.z.abs() > 0.7 { [p.x / 3.0, p.y / 3.0] } else if n.x.abs() > n.y.abs() { [p.y / 3.0, p.z / 3.0] } else { [p.x / 3.0, p.z / 3.0] };
        Vertex { pos: p.to_array(), normal: n.to_array(), uv }
    }).collect();
    let mut walls: Vec<u32> = Vec::new();
    for t in s.indices.chunks(3) {
        let m = (s.positions[t[0] as usize] + s.positions[t[1] as usize] + s.positions[t[2] as usize]) / 3.0;
        if m.z > -1.0 {
            continue; // the ground above: not seen from down here
        }
        // (one stone for floors and walls for now: a split by facing left a jagged edge between them)
        walls.extend_from_slice(t);
    }

    let (w, h) = (1920u32, 1080u32);
    let mut r = Renderer::headless(w, h).expect("a graphics card (or lavapipe)");
    let toon = |c: [f32; 3]| Material { color: [c[0], c[1], c[2], 1.0], roughness: 0.9, kind: MaterialKind::Toon, ink: false, ..Material::default() };
    let wall_tex = r.add_texture(&stone(512, [0.42, 0.40, 0.44], 6, 3), 512, 512).expect("stone");
    let flame = r.add_mesh(&ball(0.18)).unwrap();
    let mut objs = vec![
        Object { mesh: r.add_mesh(&MeshData { vertices: verts, indices: walls, ..MeshData::default() }).unwrap(), transform: Mat4::IDENTITY, material: Material { texture: Some(wall_tex), shade: Some([0.30, 0.26, 0.40]), ..toon([1.0, 1.0, 1.0]) } },
    ];
    // torches: a flame on the wall and its warm, flickering-coloured light
    let mut lights = Vec::new();
    for (k, t) in floor.torches.iter().enumerate() {
        // a torch hangs just off the wall: nudged out of the rock into the air if the file put it in the wall
        let mut p = Vec3::from(*t);
        for _ in 0..60 {
            let f = cuts.field_at(&ground, p);
            if f >= 0.5 {
                break;
            }
            let e = 0.05;
            let g = Vec3::new(
                cuts.field_at(&ground, p + Vec3::X * e) - cuts.field_at(&ground, p - Vec3::X * e),
                cuts.field_at(&ground, p + Vec3::Y * e) - cuts.field_at(&ground, p - Vec3::Y * e),
                cuts.field_at(&ground, p + Vec3::Z * e) - cuts.field_at(&ground, p - Vec3::Z * e),
            );
            p += g.normalize_or_zero() * 0.1;
        }
        objs.push(Object { mesh: flame, transform: Mat4::from_translation(p), material: Material { emissive: [6.0, 2.6, 0.7], ..toon([1.0, 0.6, 0.2]) } });
        let warm = 0.9 + hash(k as i64, 0, 5) * 0.2;
        lights.push(PointLight { position: p, color: [1.0, 0.62 * warm, 0.30], intensity: 22.0, range: 26.0, spot: None, shadows: false, size: 0.2, along: Vec3::ZERO, across: Vec3::ZERO });
    }

    let glow_ball = r.add_mesh(&ball(1.2)).unwrap();
    for g in &floor.glows {
        objs.push(Object { mesh: glow_ball, transform: Mat4::from_translation(Vec3::new(g[0], g[1], g[2])), material: Material { emissive: [g[3] * 8.0, g[4] * 8.0, g[5] * 8.0], ..toon([g[3], g[4], g[5]]) } });
        lights.push(PointLight { position: Vec3::new(g[0], g[1], g[2]), color: [g[3], g[4], g[5]], intensity: 400.0, range: 120.0, spot: None, shadows: false, size: 2.0, along: Vec3::ZERO, across: Vec3::ZERO });
    }
    for shot in &shots {
        let Some(v) = floor.views.get(shot) else { eprintln!("no view {shot}"); continue };
        // the camera stands at a person's shoulder over the floor below where the view says (third person)
        let mut eye = Vec3::from(v.eye);
        if cuts.field_at(&ground, eye) <= 0.0 {
            eprintln!("view {shot}: its eye is inside the rock; put it inside a hall or room");
            continue;
        }
        let mut z = eye.z;
        while cuts.field_at(&ground, Vec3::new(eye.x, eye.y, z)) > 0.0 && z > eye.z - 40.0 {
            z -= 0.1;
        }
        eye.z = z + 2.3;
        let scene = Scene {
            camera: Camera { eye, target: Vec3::from(v.look), fov: 62.0, near: 0.1, far: 2000.0, ..Camera::default() },
            sun: None,
            ambient: [0.05, 0.05, 0.09],
            lights: lights.clone(),
            objects: objs.clone(),
            clear: [0.0, 0.0, 0.0, 1.0],
            shadows: false,
            fog: Some(Fog { color: [0.04, 0.03, 0.05], density: 0.005, height_falloff: 0.0, base_height: 0.0, max: 0.85, sun_glow: 0.0 }),
            post: Post { ink: 0.0, flat_tone: true, bloom: 0.35, bloom_threshold: 0.8, saturation: 1.05, contrast: 1.08, warmth: 0.08, vignette: 0.25, ao: 0.8, smooth_edges: true, reflections: 0.0, bounce: 0.0, ..Post::default() },
            ..Scene::default()
        };
        let img = r.render(&scene).expect("a frame");
        let f = out.join(format!("{shot}.png"));
        image::save_buffer(&f, &img, w, h, image::ColorType::Rgba8).expect("saving");
        println!("saved {}", f.display());
    }
}

/// A small round flame.
fn ball(radius: f32) -> MeshData {
    let (rings, segs) = (8u32, 12u32);
    let mut vertices = Vec::new();
    for i in 0..=rings {
        let a = std::f32::consts::PI * i as f32 / rings as f32;
        for j in 0..=segs {
            let b = std::f32::consts::TAU * j as f32 / segs as f32;
            let n = Vec3::new(a.sin() * b.cos(), a.sin() * b.sin(), a.cos());
            vertices.push(Vertex { pos: (n * radius * Vec3::new(1.0, 1.0, 1.6)).to_array(), normal: n.to_array(), uv: [j as f32 / segs as f32, i as f32 / rings as f32] });
        }
    }
    let mut indices = Vec::new();
    for i in 0..rings {
        for j in 0..segs {
            let a = i * (segs + 1) + j;
            let c = a + segs + 1;
            indices.extend([a, c, a + 1, a + 1, c, c + 1]);
        }
    }
    MeshData { vertices, indices, ..MeshData::default() }
}
