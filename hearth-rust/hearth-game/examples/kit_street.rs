//! One street of Varenhold from the town kit made in Hearth Forge: half-timbered houses on both sides of a cobbled
//! street climbing toward the clock tower hall, the castle keep and its towers on the hill behind, the gatehouse at the
//! street's foot. In the anime look (toon shading, ink, painted sky). For comparing against the owner's target picture.
//!
//!     cargo run --release --example kit_street -- kit-folder out-folder [shots]
//!
//! `kit-folder` holds `<piece>.glb` for house-blue-3, house-red-1, house-orange-2, house-red-3, clocktower-3,
//! gatehouse-2, tower-1, keep-3, wall-1 (any missing piece is left out).

use glam::{Mat4, Quat, Vec3};
use hearth_render::{Camera, Fog, Material, MaterialKind, MeshData, MeshId, Object, Post, Renderer, Scene, Sky, Sun, Vertex};
use std::path::Path;

fn rng(seed: &mut u64) -> f32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    (*seed % 100_000) as f32 / 100_000.0
}

/// An anime tree's crown: a few big rounded clumps with scalloped edges, lit as one round mass (every point faces
/// out from the crown's middle), so the toon shading paints it in two or three big flat tones with a hard edge, the
/// way anime backgrounds draw trees.
fn anime_crown(seed: &mut u64, clumps: usize) -> MeshData {
    let mut m = MeshData::default();
    let (rows, cols) = (10usize, 16usize);
    for c in 0..clumps {
        let a = rng(seed) * std::f32::consts::TAU;
        let up = if c == 0 { 0.15 } else { -0.15 + rng(seed) * 0.55 };
        let out = if c == 0 { 0.0 } else { 0.42 + rng(seed) * 0.12 };
        let centre = Vec3::new(a.cos() * out, a.sin() * out, up);
        let r = if c == 0 { 0.72 } else { 0.42 + rng(seed) * 0.16 };
        let phase = rng(seed) * 10.0;
        let base = m.vertices.len() as u32;
        for i in 0..=rows {
            let th = i as f32 / rows as f32 * std::f32::consts::PI;
            for j in 0..=cols {
                let ph = j as f32 / cols as f32 * std::f32::consts::TAU;
                let d = Vec3::new(th.sin() * ph.cos(), th.sin() * ph.sin(), th.cos());
                // scallops: little bulges round the clump, like painted leaf masses
                let bump = 1.0 + 0.09 * ((ph * 5.0 + phase).sin() * (th * 4.0 + phase).sin()).max(0.0);
                let p = centre + d * r * bump * Vec3::new(1.0, 1.0, 0.85);
                let n = (p * Vec3::new(1.0, 1.0, 1.25) + Vec3::Z * 0.15).normalize();
                m.vertices.push(Vertex { pos: p.into(), normal: n.into(), uv: [j as f32 / cols as f32, i as f32 / rows as f32] });
            }
        }
        for i in 0..rows as u32 {
            for j in 0..cols as u32 {
                let a = base + i * (cols as u32 + 1) + j;
                let b = a + cols as u32 + 1;
                m.indices.extend_from_slice(&[a, b, a + 1, a + 1, b, b + 1]);
            }
        }
    }
    m
}

/// A painted leaf-clump brush stamp: a scalloped blob with a ragged edge, cut out by its alpha (the brush strokes an
/// anime background painter dabs round a tree's clumps).
fn brush_picture(n: usize) -> Vec<u8> {
    let mut v = Vec::with_capacity(n * n * 4);
    for y in 0..n {
        for x in 0..n {
            let (u, w) = (x as f32 / n as f32 * 2.0 - 1.0, y as f32 / n as f32 * 2.0 - 1.0);
            let a = w.atan2(u);
            let r = (u * u + w * w).sqrt();
            // five or six rounded lobes, a leafy ragged rim
            let edge = 0.72 + 0.16 * (a * 5.0).cos().abs() + 0.05 * (a * 23.0).sin();
            let inside = r < edge;
            let k = (0.92 + 0.08 * (1.0 - r)) * 255.0;
            v.extend_from_slice(&[k as u8, k as u8, k as u8, if inside { 255 } else { 0 }]);
        }
    }
    v
}

/// The brush strokes round an anime crown: cards set over the clumps' surfaces, facing out, every corner lit as the
/// crown's one round mass (its facing taken from the crown's middle, the "transferred normals" of anime foliage).
fn crown_strokes(seed: &mut u64, count: usize) -> MeshData {
    let mut m = MeshData::default();
    for _ in 0..count {
        let th = (rng(seed) * 2.0 - 1.0).acos() * 0.9;
        let ph = rng(seed) * std::f32::consts::TAU;
        let d = Vec3::new(th.sin() * ph.cos(), th.sin() * ph.sin(), th.cos() * 0.85 - 0.05);
        let centre = d * (0.80 + rng(seed) * 0.18);
        let size = 0.22 + rng(seed) * 0.16;
        let n = (centre * Vec3::new(1.0, 1.0, 1.25) + Vec3::Z * 0.15).normalize();
        let t1 = n.cross(Vec3::Z).normalize_or(Vec3::X);
        let t2 = n.cross(t1);
        let spin = rng(seed) * std::f32::consts::TAU;
        let (a, b) = (t1 * spin.cos() + t2 * spin.sin(), t2 * spin.cos() - t1 * spin.sin());
        let base = m.vertices.len() as u32;
        for (du, dv, uu, vv) in [(-1.0f32, -1.0f32, 0.0, 1.0), (1.0, -1.0, 1.0, 1.0), (-1.0, 1.0, 0.0, 0.0), (1.0, 1.0, 1.0, 0.0)] {
            let p = centre + (a * du + b * dv) * size + n * 0.04;
            m.vertices.push(Vertex { pos: p.into(), normal: n.into(), uv: [uu, vv] });
        }
        m.indices.extend_from_slice(&[base, base + 1, base + 2, base + 1, base + 3, base + 2]);
    }
    m
}

/// A painted picture made per pixel (RGBA).
fn picture(n: usize, f: impl Fn(f32, f32) -> [f32; 3]) -> Vec<u8> {
    let mut v = Vec::with_capacity(n * n * 4);
    for y in 0..n {
        for x in 0..n {
            let c = f(x as f32 / n as f32, y as f32 / n as f32);
            v.extend_from_slice(&[(c[0].clamp(0.0, 1.0) * 255.0) as u8, (c[1].clamp(0.0, 1.0) * 255.0) as u8, (c[2].clamp(0.0, 1.0) * 255.0) as u8, 255]);
        }
    }
    v
}

/// Cobbles for streets and squares.
fn cobble_picture(n: usize) -> Vec<u8> {
    picture(n, |u, v| {
        let (gu, gv) = (u * 8.0, v * 8.0);
        let (fu, fv) = (gu.fract() - 0.5, gv.fract() - 0.5);
        let d = (fu * fu + fv * fv).sqrt();
        let k = 0.70 + 0.12 * ((gu.floor() * 3.1 + gv.floor() * 7.7).sin()) - if d > 0.42 { 0.2 } else { 0.0 };
        [k, k * 0.96, k * 0.9]
    })
}

/// Brick paving in running bond, worn reddish-grey (the anime town street reference).
fn brick_picture(n: usize) -> Vec<u8> {
    picture(n, |u, v| {
        let rows = 16.0;
        let r = (v * rows).floor();
        let off = if r as i32 % 2 == 0 { 0.0 } else { 0.5 };
        let bu = (u * 8.0 + off).fract();
        let bv = (v * rows).fract();
        let id = ((u * 8.0 + off).floor() * 17.3 + r * 7.1).sin() * 0.5 + 0.5;
        if bu < 0.04 || bv < 0.08 {
            return [0.36, 0.33, 0.32];
        }
        let k = 0.52 + 0.1 * id;
        [k * 1.06, k * 0.88, k * 0.84]
    })
}

/// Adds `part`, moved by `t`, to `m`.
fn append(m: &mut MeshData, part: &MeshData, t: Mat4) {
    let base = m.vertices.len() as u32;
    let nt = t.inverse().transpose();
    for v in &part.vertices {
        m.vertices.push(Vertex { pos: t.transform_point3(Vec3::from(v.pos)).into(), normal: nt.transform_vector3(Vec3::from(v.normal)).normalize_or_zero().into(), uv: v.uv });
    }
    m.indices.extend(part.indices.iter().map(|i| i + base));
}

/// A bunch of flowers or leaves: little round blobs heaped in a mound about a metre across (one colour a mesh).
fn bunch(seed: &mut u64, blobs: usize, spread: Vec3, size: f32) -> MeshData {
    let ball = hearth_render::shapes::sphere(5, 8);
    let mut m = MeshData::default();
    for _ in 0..blobs {
        let p = Vec3::new((rng(seed) - 0.5) * spread.x, (rng(seed) - 0.5) * spread.y, rng(seed) * spread.z);
        let r = size * (0.6 + rng(seed) * 0.6);
        append(&mut m, &ball, Mat4::from_scale_rotation_translation(Vec3::splat(r), Quat::IDENTITY, p));
    }
    m
}

/// Wisteria: drooping cones of blossom hanging from a line a metre and a half long.
fn wisteria(seed: &mut u64) -> MeshData {
    let cone = hearth_render::shapes::cone(8);
    let mut m = MeshData::default();
    for k in 0..9 {
        let x = (k as f32 / 8.0 - 0.5) * 1.6 + (rng(seed) - 0.5) * 0.1;
        let len = 0.5 + rng(seed) * 0.7;
        // the cone stands on z 0..1 with its point up: turn it over so it hangs
        append(&mut m, &cone, Mat4::from_scale_rotation_translation(Vec3::new(0.14, 0.14, len), Quat::from_rotation_x(std::f32::consts::PI), Vec3::new(x, (rng(seed) - 0.5) * 0.2, 0.0)));
    }
    m
}

struct Piece {
    parts: Vec<(MeshId, Material)>,
    /// Stands it up (Z-up), centred on its foot, scaled to its height; its front faces -Y.
    base: Mat4,
    size: Vec3,
}

fn load(r: &mut Renderer, path: &Path, height_ft: f32, turn: f32) -> Option<Piece> {
    let file = hearth_assets::load(path).ok()?;
    let mut tex = std::collections::HashMap::new();
    let mut bumps = std::collections::HashMap::new();
    for m in &file.materials {
        if let Some(i) = m.texture {
            if let std::collections::hash_map::Entry::Vacant(e) = tex.entry(i) {
                let img = &file.images[i];
                e.insert(r.add_texture(&img.rgba, img.width, img.height).ok()?);
            }
        }
        // the model's bump map: the fine relief of timber, plaster and tiles
        if let Some(i) = m.normal_map {
            if let std::collections::hash_map::Entry::Vacant(e) = bumps.entry(i) {
                let img = &file.images[i];
                e.insert(r.add_data_texture(&img.rgba, img.width, img.height, hearth_render::DataKind::Normal).ok()?);
            }
        }
    }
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
    let s = height_ft * 0.3048 / (hi.z - lo.z).max(1e-3);
    // turned so its front faces +X like the first kit's pieces (a picture's front can come out along another axis)
    let base = Mat4::from_rotation_z(turn) * Mat4::from_scale(Vec3::splat(s)) * Mat4::from_translation(Vec3::new(-(lo.x + hi.x) / 2.0, -(lo.y + hi.y) / 2.0, -lo.z)) * up;
    let ext = (hi - lo) * s;
    let ext = Vec3::new((ext.x * turn.cos()).abs() + (ext.y * turn.sin()).abs(), (ext.x * turn.sin()).abs() + (ext.y * turn.cos()).abs(), ext.z);
    let mut parts = Vec::new();
    for mesh in &file.meshes {
        for (part, mi) in &mesh.parts {
            let id = r.add_mesh(part).ok()?;
            let ma = mi.and_then(|i| file.materials.get(i));
            let material = Material {
                color: ma.map(|m| m.color).unwrap_or([1.0; 4]),
                roughness: 0.9,
                kind: MaterialKind::Toon,
                texture: ma.and_then(|m| m.texture).and_then(|i| tex.get(&i).copied()),
                normal_map: ma.and_then(|m| m.normal_map).and_then(|i| bumps.get(&i).copied()),
                normal_strength: 0.8,
                painted_detail: std::env::var("DETAIL").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0),
                shade: Some([0.62, 0.62, 0.80]),
                // anime backgrounds are painted without outlines (only characters are inked)
                ink: false,
                ..Material::default()
            };
            parts.push((id, material));
        }
    }
    Some(Piece { parts, base, size: ext })
}

fn place(objs: &mut Vec<Object>, p: &Piece, at: Vec3, turn: f32, scale: f32) {
    let t = Mat4::from_scale_rotation_translation(Vec3::splat(scale), Quat::from_rotation_z(turn), at) * p.base;
    for (mesh, material) in &p.parts {
        objs.push(Object { mesh: *mesh, transform: t, material: material.clone() });
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let kit = std::path::PathBuf::from(args.get(1).expect("the kit folder"));
    let out = std::path::PathBuf::from(args.get(2).cloned().unwrap_or_else(|| "kit-street".into()));
    let shots: Vec<String> = args.get(3).map(|s| s.split(',').map(String::from).collect()).unwrap_or_else(|| vec!["street".into(), "high".into()]);
    std::fs::create_dir_all(&out).expect("the pictures' folder");
    let (w, ht) = std::env::var("SIZE").ok().and_then(|v| v.split_once('x').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))).unwrap_or((1920u32, 1080u32));
    let mut r = Renderer::headless(w, ht).expect("a graphics card (or lavapipe)");
    let turn_of = |name: &str| -> f32 { std::env::var("TURN").ok().and_then(|v| v.parse::<f32>().ok()).filter(|_| !name.starts_with("house-")).unwrap_or(if name.starts_with("house-") { 0.0f32 } else { 90.0f32 }).to_radians() };
    let get = |r: &mut Renderer, name: &str, ft: f32| { let p = load(r, &kit.join(format!("{name}.glb")), ft, turn_of(name)); if p.is_none() { eprintln!("left out: {name}"); } p };
    // every house-like piece in the folder (the second kit: townhouses, rowhouses, corner houses), heights in feet
    let heights = [("townhouse-timber-1", 42.0), ("townhouse-timber-2", 38.0), ("townhouse-plaster-3", 36.0), ("townhouse-stone-3", 40.0), ("rowhouse-1", 38.0), ("corner-turret-2", 50.0), ("townhouse-stone-2", 40.0),
        ("house-blue-3", 32.0), ("house-red-1", 30.0), ("house-orange-2", 40.0), ("house-red-3", 30.0)];
    let use_old = std::env::var("OLD_KIT").is_ok();
    let houses: Vec<Piece> = heights.iter().filter(|(n, _)| use_old == n.starts_with("house-")).filter_map(|(n, ft)| if kit.join(format!("{n}.glb")).exists() { get(&mut r, n, *ft) } else { None }).collect();
    let clock = get(&mut r, "clocktower-3", 70.0);
    let gate = get(&mut r, "city-gate-3", 75.0).or_else(|| get(&mut r, "gatehouse-2", 60.0));
    let tower = get(&mut r, "tower-1", 70.0);
    let keep = get(&mut r, "keep-3", 120.0);
    let wall = get(&mut r, "wall-1", 40.0);

    let mut objs = Vec::new();
    let mut seed = 0x5eedu64;
    let toon = |c: [f32; 3]| Material { color: [c[0], c[1], c[2], 1.0], roughness: 0.9, kind: MaterialKind::Toon, ink: false, ..Material::default() };
    let ground = |c: [f32; 3]| Material { ink: false, ..toon(c) };
    // the street climbs toward the castle: flat by the gate, then about 1 in 11
    let h = |y: f32| (y - 20.0).max(0.0) * 0.09;
    // the street bends gently, so it runs out of sight between the houses
    let mid = |y: f32| 7.0 * ((y - 30.0).max(0.0) / 70.0).powi(2).min(1.6);
    let plane = r.add_mesh(&hearth_render::shapes::plane(1.0)).expect("a plane");
    let cobble_tex = r.add_texture(&brick_picture(256), 256, 256).expect("bricks");
    let cobbles = Material { texture: Some(cobble_tex), uv_scale: 3.0, ..ground([0.95, 0.92, 0.90]) };
    let paving = {
        // big worn paving slabs, grey-beige with dark joints
        let n = 512usize;
        let mut v = Vec::with_capacity(n * n * 4);
        for y in 0..n {
            for x in 0..n {
                let (u, w) = (x as f32 / n as f32, y as f32 / n as f32);
                let r = (w * 3.0).floor();
                let off = if r as i32 % 2 == 0 { 0.0 } else { 0.33 };
                let cu = (u * 2.0 + off).fract();
                let cv = (w * 3.0).fract();
                let id = (((u * 2.0 + off).floor() * 12.9898 + r * 78.233).sin() * 43758.5453).fract();
                let k = if cu < 0.02 || cv < 0.03 { 0.55 } else { 0.78 + id * 0.12 + (((u * 37.0).sin() * (w * 41.0).cos()) * 0.02) };
                v.extend_from_slice(&[(k * 0.86 * 255.0) as u8, (k * 0.84 * 255.0) as u8, (k * 0.80 * 255.0) as u8, 255]);
            }
        }
        r.add_texture(&v, n as u32, n as u32).expect("paving")
    };
    let walk = Material { texture: Some(paving), uv_scale: 2.0, ..ground([1.0, 1.0, 1.0]) };
    let cube0 = r.add_mesh(&hearth_render::shapes::cube()).expect("a cube");
    objs.push(Object { mesh: plane, transform: Mat4::from_scale_rotation_translation(Vec3::new(2000.0, 2000.0, 1.0), Quat::IDENTITY, Vec3::new(0.0, 300.0, -0.05)), material: ground([0.26, 0.52, 0.18]) });
    // the street in short pieces that follow the slope
    let slope = 0.09f32.atan();
    let mut y = -12.0f32;
    while y < 150.0 {
        let tilt = if y + 2.0 > 20.0 { slope } else { 0.0 };
        objs.push(Object { mesh: plane, transform: Mat4::from_scale_rotation_translation(Vec3::new(8.0, 4.4, 1.0), Quat::from_rotation_x(tilt), Vec3::new(mid(y + 2.0), y + 2.0, h(y + 2.0) + 0.02)), material: cobbles.clone() });
        // raised sidewalks with a curb either side
        for side in [-1.0f32, 1.0] {
            objs.push(Object { mesh: cube0, transform: Mat4::from_scale_rotation_translation(Vec3::new(2.0, 4.45, 0.3), Quat::from_rotation_x(tilt), Vec3::new(mid(y + 2.0) + side * 5.0, y + 2.0, h(y + 2.0))), material: walk.clone() });
        }
        y += 4.0;
    }
    // the square by the clock tower, and the castle hill
    objs.push(Object { mesh: plane, transform: Mat4::from_scale_rotation_translation(Vec3::new(44.0, 32.0, 1.0), Quat::IDENTITY, Vec3::new(0.0, 145.0, h(145.0) + 0.03)), material: cobbles.clone() });
    let hill = r.add_mesh(&hearth_render::shapes::sphere(48, 96)).expect("a hill");
    objs.push(Object { mesh: hill, transform: Mat4::from_scale_rotation_translation(Vec3::new(110.0, 80.0, 46.0), Quat::IDENTITY, Vec3::new(0.0, 225.0, h(150.0) - 6.0)), material: ground([0.28, 0.54, 0.20]) });
    // terraces either side, stepping up behind the street's houses
    for side in [-1.0f32, 1.0] {
        objs.push(Object { mesh: hill, transform: Mat4::from_scale_rotation_translation(Vec3::new(30.0, 120.0, 9.0), Quat::IDENTITY, Vec3::new(side * 44.0, 75.0, h(75.0) - 2.0)), material: ground([0.28, 0.54, 0.20]) });
    }
    // houses down both sides, packed tight, turned to face the street; a second row higher up behind
    let mut fronts: Vec<(f32, f32, f32)> = Vec::new(); // (side, y, front's x) for the dressing
    if std::env::var("TOWN").is_ok() {
        // houses built from real parts (hearth_game::town): sharp at any distance
        use hearth_game::town::{house, HouseSpec, Pictures, Surface};
        let pics = Pictures::make(1024);
        let mut mats = std::collections::HashMap::new();
        for (surf, rgba) in &pics.pictures {
            let t = r.add_texture(rgba, pics.size, pics.size).expect("a picture");
            let glass = *surf == Surface::Glass;
            mats.insert(*surf, Material { texture: Some(t), shade: Some([0.62, 0.64, 0.80]), roughness: if glass { 0.3 } else { 0.9 }, ..toon([1.0, 1.0, 1.0]) });
        }
        let mut k = 0u64;
        for (row, (inset, lift)) in [(0.0f32, 0.0f32), (16.0, 5.5)].iter().enumerate() {
            for side in [-1.0f32, 1.0] {
                let mut y = 2.0 + if side > 0.0 { 2.5 } else { 0.0 } + row as f32 * 4.0;
                while y < 128.0 {
                    k += 1;
                    let spec = HouseSpec::random(k * 7919 + row as u64);
                    let bld = house(&spec);
                    let yc = y + spec.width / 2.0;
                    let at = Vec3::new(mid(yc) + side * (5.95 + inset), yc, h(yc) + lift);
                    // the front faces -Y in the house's own frame: turn it to face the street
                    let turn = Quat::from_rotation_z(if side < 0.0 { std::f32::consts::FRAC_PI_2 } else { -std::f32::consts::FRAC_PI_2 });
                    let t = Mat4::from_rotation_translation(turn, at);
                    for (surf, mesh) in &bld.parts {
                        let id = r.add_mesh(mesh).expect("a house part");
                        let mut m = mats[surf].clone();
                        let tint = match surf {
                            Surface::Plaster => Some(spec.plaster_tint),
                            Surface::Shutter => Some(spec.shutter_tint),
                            Surface::Awning => Some(spec.awning_tint),
                            _ => None,
                        };
                        if let Some(c) = tint {
                            m.color = [c[0], c[1], c[2], 1.0];
                        }
                        objs.push(Object { mesh: id, transform: t, material: m });
                    }
                    if row == 0 {
                        fronts.push((side, yc, mid(yc) + side * 5.95));
                    }
                    y += spec.width + 0.05;
                }
            }
        }
        // the city gate at the foot of the street (hearth_game::town::city_gate)
        if std::env::var("GATE").is_ok() {
            let g = hearth_game::town::city_gate(std::env::var("GATE").ok().and_then(|v| v.parse().ok()).unwrap_or(1));
            let t = Mat4::from_translation(Vec3::new(mid(-6.0), -14.0, 0.0));
            for (surf, mesh) in &g.parts {
                let id = r.add_mesh(mesh).expect("a gate part");
                let mut m = mats[surf].clone();
                if *surf == Surface::Awning {
                    m.color = [0.22, 0.30, 0.62, 1.0];
                }
                objs.push(Object { mesh: id, transform: t, material: m });
            }
        }
    } else if !houses.is_empty() {
        let mut k = 0usize;
        for (row, (inset, lift)) in [(0.0f32, 0.0f32), (15.0, 5.5)].iter().enumerate() {
            for side in [-1.0f32, 1.0] {
                let mut y = 4.0 + if side > 0.0 { 3.0 } else { 0.0 } + row as f32 * 5.0;
                while y < 128.0 {
                    let p = &houses[(k * 7 + 3) % houses.len()];
                    k += 1;
                    let s = 0.95 + 0.2 * (((k * 37) % 11) as f32 / 10.0) + row as f32 * 0.1;
                    let half = p.size.y * s * 0.36;
                    y += half;
                    let x = mid(y) + side * (5.8 + inset + p.size.x * s * 0.42);
                    place(&mut objs, p, Vec3::new(x, y, h(y) + lift), if side < 0.0 { 0.0 } else { std::f32::consts::PI }, s);
                    if row == 0 {
                        fronts.push((side, y, mid(y) + side * (5.8 + p.size.x * s * 0.42 - p.size.x * s * 0.5)));
                    }
                    y += half + 0.3;
                }
            }
        }
    }
    // flowers: planters at the doors, boxes under the windows, wisteria from the eaves
    let colours = [[0.86, 0.20, 0.22], [0.92, 0.46, 0.66], [0.62, 0.44, 0.86], [0.96, 0.95, 0.92], [0.96, 0.78, 0.30]];
    let blooms: Vec<MeshId> = (0..colours.len()).map(|_| r.add_mesh(&bunch(&mut seed, 26, Vec3::new(1.1, 0.5, 0.5), 0.13)).unwrap()).collect();
    let leaves = r.add_mesh(&bunch(&mut seed, 22, Vec3::new(1.2, 0.6, 0.45), 0.17)).unwrap();
    let wist = r.add_mesh(&wisteria(&mut seed)).unwrap();
    let pot = r.add_mesh(&hearth_render::shapes::cylinder(12)).unwrap();
    let cube = r.add_mesh(&hearth_render::shapes::cube()).unwrap();
    let leaf_mat = toon([0.20, 0.50, 0.16]);
    let leaf_pic = r.add_texture(&hearth_game::anime_trees::leaf_picture(256), 256, 256).unwrap();
    let flower_pic = r.add_texture(&hearth_game::anime_trees::flower_picture(128), 128, 128).unwrap();
    let bushes: Vec<[MeshId; 4]> = (0..4u64).map(|k| {
        let b = hearth_game::anime_trees::flower_bush(k * 13 + 5, 1.6);
        [r.add_mesh(&b.core).unwrap(), r.add_mesh(&b.leaves).unwrap(), r.add_mesh(&b.shadow_leaves).unwrap(), r.add_mesh(&b.flowers).unwrap()]
    }).collect();
    for (i, &(side, y, fx)) in fronts.iter().enumerate() {
        let z = h(y);
        let turn = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
        let c = colours[i % colours.len()];
        // two planters on the street side
        if i % 2 == 1 {
            // a barrel or two by the door
            for (k, dy) in [-2.4f32, -1.6].iter().enumerate().take(1 + i % 2) {
                let at = Vec3::new(fx - side * 0.7, y + dy, z);
                objs.push(Object { mesh: pot, transform: Mat4::from_scale_rotation_translation(Vec3::new(0.4, 0.4, 0.95), Quat::IDENTITY, at), material: toon([0.46, 0.32, 0.22]) });
                let _ = k;
            }
            continue;
        }
        for dy in [-2.2f32] {
            // a long wooden planter against the wall, planted with a painted flower bush
            let at = Vec3::new(fx - side * 0.5, y + dy, z);
            // the box: a dark inside, three planks a side with small gaps, corner posts and a top rim
            let bx = |objs: &mut Vec<Object>, size: Vec3, c: Vec3, col: [f32; 3]| {
                objs.push(Object { mesh: cube, transform: Mat4::from_scale_rotation_translation(size, Quat::IDENTITY, at + c), material: Material { shade: Some([0.55, 0.55, 0.7]), ..toon(col) } });
            };
            let woods = [[0.36, 0.23, 0.14], [0.31, 0.20, 0.12], [0.40, 0.27, 0.16], [0.33, 0.22, 0.15]];
            let (hw, hl) = (0.25f32, 0.75f32);
            bx(&mut objs, Vec3::new(hw * 2.0 - 0.06, hl * 2.0 - 0.06, 0.44), Vec3::Z * 0.24, [0.10, 0.07, 0.05]);
            for k in 0..3 {
                let zc = 0.10 + k as f32 * 0.15;
                let w = |n: usize| woods[(n + k + i) % woods.len()];
                bx(&mut objs, Vec3::new(0.035, hl * 2.0, 0.135), Vec3::new(hw, 0.0, zc), w(0));
                bx(&mut objs, Vec3::new(0.035, hl * 2.0, 0.135), Vec3::new(-hw, 0.0, zc), w(1));
                bx(&mut objs, Vec3::new(hw * 2.0, 0.035, 0.135), Vec3::new(0.0, hl, zc), w(2));
                bx(&mut objs, Vec3::new(hw * 2.0, 0.035, 0.135), Vec3::new(0.0, -hl, zc), w(3));
            }
            for (sx, sy) in [(1.0f32, 1.0f32), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
                bx(&mut objs, Vec3::new(0.08, 0.08, 0.56), Vec3::new(sx * hw, sy * hl, 0.26), [0.22, 0.14, 0.09]);
            }
            bx(&mut objs, Vec3::new(0.07, hl * 2.0 + 0.1, 0.04), Vec3::new(hw, 0.0, 0.54), [0.42, 0.29, 0.18]);
            bx(&mut objs, Vec3::new(0.07, hl * 2.0 + 0.1, 0.04), Vec3::new(-hw, 0.0, 0.54), [0.42, 0.29, 0.18]);
            bx(&mut objs, Vec3::new(hw * 2.0 + 0.1, 0.07, 0.04), Vec3::new(0.0, hl, 0.54), [0.42, 0.29, 0.18]);
            bx(&mut objs, Vec3::new(hw * 2.0 + 0.1, 0.07, 0.04), Vec3::new(0.0, -hl, 0.54), [0.42, 0.29, 0.18]);
            bx(&mut objs, Vec3::new(hw * 2.0 - 0.04, hl * 2.0 - 0.04, 0.03), Vec3::Z * 0.50, [0.13, 0.09, 0.06]);
            let [core, lv, dark, fl] = bushes[i % bushes.len()];
            let t = Mat4::from_scale_rotation_translation(Vec3::new(1.05, 1.15, 1.05), turn, at + Vec3::Z * 0.36);
            objs.push(Object { mesh: core, transform: t, material: Material { shade: Some([0.55, 0.65, 0.85]), ..toon([0.06, 0.15, 0.09]) } });
            objs.push(Object { mesh: dark, transform: t, material: Material { texture: Some(leaf_pic), alpha_cutoff: 0.5, double_sided: true, shade: Some([0.6, 0.7, 0.85]), ..toon([0.08, 0.19, 0.11]) } });
            objs.push(Object { mesh: lv, transform: t, material: Material { texture: Some(leaf_pic), alpha_cutoff: 0.5, double_sided: true, shade: Some([0.18, 0.32, 0.58]), ..toon([0.34, 0.54, 0.16]) } });
            objs.push(Object { mesh: fl, transform: t, material: Material { texture: Some(flower_pic), alpha_cutoff: 0.5, double_sided: true, shade: Some([0.55, 0.55, 0.75]), ..toon(c) } });
        }
        // window boxes on the upper floor
        for (dy, dz) in [(0.0f32, 0.0f32); 0] {
            let at = Vec3::new(fx - side * 0.25, y + dy, z + dz);
            objs.push(Object { mesh: cube, transform: Mat4::from_scale_rotation_translation(Vec3::new(0.35, 1.2, 0.3), Quat::IDENTITY, at), material: toon([0.40, 0.26, 0.18]) });
            objs.push(Object { mesh: leaves, transform: Mat4::from_scale_rotation_translation(Vec3::new(0.5, 1.0, 0.6), turn, at + Vec3::Z * 0.1), material: leaf_mat.clone() });
            objs.push(Object { mesh: blooms[(i + 2) % blooms.len()], transform: Mat4::from_scale_rotation_translation(Vec3::new(0.5, 1.0, 0.6), turn, at + Vec3::Z * 0.2), material: toon(colours[(i + 1) % colours.len()]) });
        }
        if false {
            objs.push(Object { mesh: wist, transform: Mat4::from_scale_rotation_translation(Vec3::splat(1.3), turn, Vec3::new(fx - side * 0.4, y, z + 6.2)), material: toon([0.62, 0.48, 0.90]) });
        }
    }
    // lanterns on posts along the street, glowing warm
    for side in [-1.0f32, 1.0] {
        let mut y = 6.0;
        while y < 140.0 {
            let at = Vec3::new(mid(y) + side * 5.2, y, h(y));
            objs.push(Object { mesh: cube, transform: Mat4::from_scale_rotation_translation(Vec3::new(0.14, 0.14, 3.2), Quat::IDENTITY, at + Vec3::Z * 1.6), material: toon([0.16, 0.14, 0.16]) });
            objs.push(Object { mesh: cube, transform: Mat4::from_scale_rotation_translation(Vec3::new(0.38, 0.38, 0.5), Quat::IDENTITY, at + Vec3::Z * 3.4), material: Material { emissive: [3.0, 2.0, 0.8], ..toon([1.0, 0.85, 0.45]) } });
            y += 16.0;
        }
    }
    // bunting across the street: little coloured flags hanging from a sagging line
    let mut flag = MeshData::default();
    for (a, b, c) in [(Vec3::new(-0.25, 0.0, 0.0), Vec3::new(0.25, 0.0, 0.0), Vec3::new(0.0, 0.0, -0.55))] {
        for (p, uv) in [(a, [0.0, 0.0]), (b, [1.0, 0.0]), (c, [0.5, 1.0])] {
            flag.vertices.push(Vertex { pos: p.into(), normal: [0.0, -1.0, 0.0], uv });
        }
        flag.indices.extend_from_slice(&[0, 1, 2]);
    }
    let flag = r.add_mesh(&flag).unwrap();
    let flag_colours = [[0.92, 0.30, 0.36], [0.98, 0.82, 0.30], [0.30, 0.66, 0.86], [0.40, 0.76, 0.42], [0.96, 0.96, 0.96]];
    for (n, yb) in [0.0f32; 0].iter().enumerate() {
        let z0 = h(*yb) + 7.5;
        for k in 0..18 {
            let t = k as f32 / 17.0;
            let x = (t - 0.5) * 11.0;
            let sag = 1.2 * (1.0 - (2.0 * t - 1.0).powi(2));
            objs.push(Object { mesh: flag, transform: Mat4::from_translation(Vec3::new(x, *yb, z0 - sag)), material: Material { double_sided: true, ink: false, ..toon(flag_colours[(k + n) % flag_colours.len()]) } });
        }
    }
    // anime trees round the square and on the castle hill
    let brush = r.add_texture(&brush_picture(128), 128, 128).unwrap();
    let crowns: Vec<(MeshId, MeshId)> = (0..4).map(|_| (r.add_mesh(&anime_crown(&mut seed, 11)).unwrap(), r.add_mesh(&crown_strokes(&mut seed, 140)).unwrap())).collect();
    let trunk = r.add_mesh(&hearth_render::shapes::cylinder(10)).unwrap();
    // anime trees (hearth_game::anime_trees): ragged clusters, dark cores, warm lit tops, highlight flecks, branches
    let leaf_tex = {
        let mut pic = hearth_game::anime_trees::leaf_picture(256);
        if std::env::var("LEAFSOLID").is_ok() {
            for c in pic.chunks_mut(4) {
                c[3] = 255;
            }
        }
        r.add_texture(&pic, 256, 256).unwrap()
    };
    let variants: Vec<[MeshId; 5]> = (0..6u64).map(|k| {
        let t = hearth_game::anime_trees::anime_tree(k * 31 + 7, 1.0);
        [r.add_mesh(&t.bark).unwrap(), r.add_mesh(&t.cores).unwrap(), r.add_mesh(&t.leaves).unwrap(), r.add_mesh(&t.flecks).unwrap(), r.add_mesh(&t.shadow_leaves).unwrap()]
    }).collect();
    let _ = (&crowns, brush, trunk);
    let tree = |objs: &mut Vec<Object>, at: Vec3, size: f32, k: usize| {
        let [bark, cores, leaves, flecks, dark] = variants[k % variants.len()];
        let t = Mat4::from_scale_rotation_translation(Vec3::splat(size), Quat::from_rotation_z(k as f32 * 1.7), at);
        let shade = Some([0.18, 0.32, 0.58]);
        let lit = [[0.40, 0.58, 0.14], [0.45, 0.60, 0.16], [0.36, 0.54, 0.15]][k % 3];
        objs.push(Object { mesh: bark, transform: t, material: Material { shade: Some([0.5, 0.5, 0.65]), ..toon([0.30, 0.22, 0.17]) } });
        objs.push(Object { mesh: cores, transform: t, material: Material { shade: Some([0.55, 0.65, 0.85]), ..toon([0.06, 0.15, 0.10]) } });
        objs.push(Object { mesh: leaves, transform: t, material: Material { texture: Some(leaf_tex), alpha_cutoff: 0.5, double_sided: true, shade, ..toon(lit) } });
        objs.push(Object { mesh: dark, transform: t, material: Material { texture: Some(leaf_tex), alpha_cutoff: 0.5, double_sided: true, shade: Some([0.6, 0.7, 0.85]), ..toon([0.07, 0.17, 0.11]) } });
        objs.push(Object { mesh: flecks, transform: t, material: Material { texture: Some(leaf_tex), alpha_cutoff: 0.5, double_sided: true, shade, ..toon([0.56, 0.70, 0.22]) } });
    };
    for (n, &(side, y, fx)) in fronts.iter().enumerate() {
        if n % 4 == 2 {
            tree(&mut objs, Vec3::new(fx - side * 1.0, y + 3.0, h(y)), 8.5, n);
        }
    }
    for (k, (x, y, s)) in [(-18.0f32, 140.0f32, 7.0f32), (18.0, 138.0, 8.0), (-30.0, 180.0, 9.0), (30.0, 185.0, 10.0), (-45.0, 205.0, 9.0), (45.0, 210.0, 11.0), (-20.0, 196.0, 7.0), (22.0, 200.0, 8.0), (-40.0, 30.0, 8.0), (42.0, 60.0, 9.0), (-38.0, 95.0, 8.0), (40.0, 110.0, 9.0)].iter().enumerate() {
        tree(&mut objs, Vec3::new(*x, *y, h(y.min(150.0)) + if *y > 160.0 { (*y - 160.0) * 0.45 } else { 0.0 }), *s, k);
    }
    if let Some(c) = &clock {
        place(&mut objs, c, Vec3::new(0.0, 158.0, h(150.0)), 0.0, 1.0);
    }
    if let Some(g) = &gate {
        place(&mut objs, g, Vec3::new(0.0, -8.0, 0.0), 0.0, 1.0);
    }
    if let Some(k) = &keep {
        place(&mut objs, k, Vec3::new(0.0, 228.0, h(150.0) + 28.0), 0.0, 1.0);
    }
    if let Some(t) = &tower {
        for (x, y, z) in [(-46.0f32, 214.0f32, 22.0f32), (46.0, 214.0, 22.0), (-26.0, 245.0, 30.0), (26.0, 245.0, 30.0)] {
            place(&mut objs, t, Vec3::new(x, y, h(150.0) + z), 0.0, 1.0);
        }
    }
    if let Some(wl) = &wall {
        for side in [-1.0f32, 1.0] {
            for k in 0..2 {
                place(&mut objs, wl, Vec3::new(side * (14.0 + k as f32 * wl.size.x * 0.9), 200.0, h(150.0) + 14.0), 0.0, 1.0);
            }
        }
    }
    for shot in &shots {
        let (eye, target) = match shot.as_str() {
            "high" => (Vec3::new(-70.0, -60.0, 70.0), Vec3::new(0.0, 120.0, 10.0)),
            "gate" => (Vec3::new(6.0, 30.0, 3.0), Vec3::new(0.0, -10.0, 9.0)),
            "gatewide" => (Vec3::new(-26.0, -60.0, 6.0), Vec3::new(0.0, -10.0, 9.0)),
            "close" => (Vec3::new(0.5, 10.0, 1.7), Vec3::new(-8.0, 22.0, 4.5)),
            "tree" => (Vec3::new(3.0, 4.0, 2.0), Vec3::new(-4.0, 13.0, 6.0)),
            "dapple" => (Vec3::new(1.5, 30.0, 4.5), Vec3::new(-6.0, 37.0, 0.5)),
            "flowers" => (Vec3::new(-2.0, 16.0, 1.9), Vec3::new(-6.2, 20.5, 0.6)),
            "roofs" => (Vec3::new(14.0, 0.0, 30.0), Vec3::new(-6.0, 30.0, 8.0)),
            "square" => (Vec3::new(-8.0, 112.0, h(112.0) + 1.8), Vec3::new(4.0, 170.0, h(150.0) + 18.0)),
            _ => (Vec3::new(-1.5, 6.0, 1.75), Vec3::new(0.5, 120.0, h(120.0) + 10.0)),
        };
        let scene = Scene {
            camera: Camera { eye, target, fov: 55.0, near: 0.1, far: 5000.0, ..Camera::default() },
            // a warm late-afternoon sun, low over the left
            sun: Some(Sun { direction: Vec3::new(0.55, 0.35, -0.62), color: [1.0, 0.95, 0.88], intensity: 3.2 }),
            ambient: [0.30, 0.32, 0.46],
            sky: Some(Sky { zenith: [0.06, 0.28, 0.80], horizon: [0.78, 0.86, 0.96], ground: [0.2, 0.3, 0.15], physical: false, stars: 0.0, clouds: 0.8, moon: 0.0 }),
            fog: if std::env::var("NOFOG").is_ok() { None } else { Some(Fog { color: [0.80, 0.86, 0.94], density: 0.0018, height_falloff: 0.01, base_height: 0.0, max: 0.45, sun_glow: 0.2 }) },
            shadows: true,
            ray_tracing: false,
            exposure: 1.0,
            objects: objs.clone(),
            post: Post { ink: 0.0, flat_tone: true, bloom: 0.08, bloom_threshold: 0.85, saturation: 1.05, contrast: 1.05, warmth: 0.06, light_wash: 0.15, light_wash_from: 300.0, vignette: 0.08, ao: std::env::var("AO").ok().and_then(|v| v.parse().ok()).unwrap_or(0.7), smooth_edges: std::env::var("NOFXAA").is_err(), reflections: std::env::var("REFL").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0), bounce: std::env::var("BOUNCE").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0), ..Post::default() },
            ..Scene::default()
        };
        let img = r.render(&scene).expect("a frame");
        let f = out.join(format!("{shot}.png"));
        image::save_buffer(&f, &img, w, ht, image::ColorType::Rgba8).expect("saving");
        println!("saved {}", f.display());
    }
}
