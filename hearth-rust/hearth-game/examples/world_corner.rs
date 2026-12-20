//! A corner of Neverdeep's continent in the anime look: the land around the capital cut from the continent map
//! (heights, painted ground, water, trees and the road, made by the map tools in hearth-workspace
//! anime-game/research/2026-12-19-continent-map/corner.py), the capital as a cluster of houses, a painted sky.
//!
//! cargo run --release -p hearth-game --example world_corner -- <corner folder> <out folder> [shot...]
//! shots: high (the whole corner from above the capital), town (over the rooftops toward the lakes), ground (a
//! walker's eye on the road), lakes (low over the water toward the mountains). SIZE=WxH for big stills.

use glam::{Mat4, Quat, Vec3};
use hearth_render::{shapes, Camera, Instanced, Fog, Material, MaterialKind, MeshData, Object, Post, Renderer, Scene, Sky, Sun, Vertex};
use std::path::{Path, PathBuf};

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

#[allow(dead_code)]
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
#[allow(dead_code)]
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
#[allow(dead_code)]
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
#[allow(dead_code)]
fn crown(seed: &mut u64, radius: f32, cards: usize) -> MeshData {
    crown_leafy(seed, radius, cards, 1.0)
}

/// The same with smaller leaf clumps (`leaf` times the size), for crowns seen close.
#[allow(dead_code)]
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

/// An anime pine: three stacked tiers, each a cone with a soft round shading, slightly drooping edges.
fn anime_pine() -> MeshData {
    let mut m = MeshData::default();
    let sides = 14usize;
    for (k, (z0, z1, r)) in [(0.0f32, 0.55f32, 0.62f32), (0.35, 0.82, 0.46), (0.62, 1.05, 0.3)].iter().enumerate() {
        let base = m.vertices.len() as u32;
        let tip = Vec3::new(0.0, 0.0, *z1);
        m.vertices.push(Vertex { pos: tip.into(), normal: [0.0, 0.0, 1.0], uv: [0.5, 0.0] });
        for j in 0..=sides {
            let ph = j as f32 / sides as f32 * std::f32::consts::TAU + k as f32 * 0.4;
            let droop = if j % 2 == 0 { 0.0 } else { 0.05 };
            let p = Vec3::new(ph.cos() * r, ph.sin() * r, *z0 - droop);
            let n = Vec3::new(ph.cos(), ph.sin(), 0.9).normalize();
            m.vertices.push(Vertex { pos: p.into(), normal: n.into(), uv: [j as f32 / sides as f32, 1.0] });
        }
        for j in 0..sides as u32 {
            m.indices.extend_from_slice(&[base, base + 1 + j, base + 2 + j]);
        }
    }
    m
}

fn read_f32(p: &Path) -> Vec<f32> {
    std::fs::read(p).expect("a corner file").chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect()
}

/// The land as one mesh: a grid of the heights, its facing from the neighbours, the ground picture's place.
fn land_mesh(h: &[f32], g: usize, size: f32) -> MeshData {
    let step = size / (g - 1) as f32;
    let at = |i: usize, j: usize| h[i.min(g - 1) * g + j.min(g - 1)];
    let mut m = MeshData::default();
    for i in 0..g {
        for j in 0..g {
            let x = j as f32 * step - size / 2.0;
            let y = size / 2.0 - i as f32 * step; // rows run south, y is north
            let dx = (at(i, j + 1) - at(i, j.saturating_sub(1))) / (2.0 * step);
            let dy = (at(i.saturating_sub(1), j) - at(i + 1, j)) / (2.0 * step);
            let n = Vec3::new(-dx, -dy, 1.0).normalize();
            m.vertices.push(Vertex { pos: [x, y, at(i, j)], normal: n.into(), uv: [j as f32 / (g - 1) as f32, i as f32 / (g - 1) as f32] });
        }
    }
    for i in 0..g - 1 {
        for j in 0..g - 1 {
            let a = (i * g + j) as u32;
            let (b, c, d) = (a + 1, a + g as u32, a + g as u32 + 1);
            m.indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
    m
}

/// The water (lakes and rivers) as one smooth sheet over the water's cells: lakes flat at their level, rivers a
/// little under their banks, following the land down.
fn water_mesh(h: &[f32], level: &[f32], water: &[u8], g: usize, size: f32) -> MeshData {
    let step = size / (g - 1) as f32;
    let mut m = MeshData::default();
    let z_at = |i: usize, j: usize| if level[i * g + j] > 0.0 { level[i * g + j] } else { h[i * g + j] + 1.6 };
    let mut index = vec![u32::MAX; g * g];
    let wet = |i: usize, j: usize| water[i * g + j] == 1;
    for i in 0..g - 1 {
        for j in 0..g - 1 {
            if !(wet(i, j) || wet(i + 1, j) || wet(i, j + 1) || wet(i + 1, j + 1)) {
                continue;
            }
            let mut corner = [0u32; 4];
            for (k, (di, dj)) in [(0, 0), (0, 1), (1, 0), (1, 1)].iter().enumerate() {
                let (a, b) = (i + di, j + dj);
                if index[a * g + b] == u32::MAX {
                    index[a * g + b] = m.vertices.len() as u32;
                    // a dry corner takes the water's level from its wet neighbours, so the sheet meets the bank
                    let z = if wet(a, b) { z_at(a, b) } else { [(i, j), (i + 1, j), (i, j + 1), (i + 1, j + 1)].iter().filter(|&&(x, y)| wet(x, y)).map(|&(x, y)| z_at(x, y)).fold(f32::MIN, f32::max) };
                    m.vertices.push(Vertex { pos: [b as f32 * step - size / 2.0, size / 2.0 - a as f32 * step, z], normal: [0.0, 0.0, 1.0], uv: [0.0, 0.0] });
                }
                corner[k] = index[a * g + b];
            }
            m.indices.extend_from_slice(&[corner[0], corner[2], corner[1], corner[1], corner[2], corner[3]]);
        }
    }
    m
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir = PathBuf::from(args.get(1).cloned().unwrap_or_else(|| "corner".into()));
    let out = PathBuf::from(args.get(2).cloned().unwrap_or_else(|| "corner-out".into()));
    let shots: Vec<String> = if args.len() > 3 { args[3..].to_vec() } else { vec!["high".into(), "town".into(), "ground".into(), "lakes".into()] };
    std::fs::create_dir_all(&out).unwrap();
    let info: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.join("corner.json")).unwrap()).unwrap();
    let g = info["grid"].as_u64().unwrap() as usize;
    let size = info["size_m"].as_f64().unwrap() as f32;
    let h = read_f32(&dir.join("heights.f32"));
    let level = read_f32(&dir.join("water_level.f32"));
    let water = std::fs::read(dir.join("water.u8")).unwrap();
    let trees = std::fs::read(dir.join("trees.u8")).unwrap();
    let step = size / (g - 1) as f32;
    let ground_at = |x: f32, y: f32| {
        let j = ((x + size / 2.0) / step).clamp(0.0, (g - 1) as f32);
        let i = ((size / 2.0 - y) / step).clamp(0.0, (g - 1) as f32);
        let (i0, j0) = (i.floor() as usize, j.floor() as usize);
        let (i1, j1) = ((i0 + 1).min(g - 1), (j0 + 1).min(g - 1));
        let (fi, fj) = (i - i0 as f32, j - j0 as f32);
        let a = h[i0 * g + j0] * (1.0 - fj) + h[i0 * g + j1] * fj;
        let b = h[i1 * g + j0] * (1.0 - fj) + h[i1 * g + j1] * fj;
        a * (1.0 - fi) + b * fi
    };
    let cap_i = info["capital"]["i"].as_f64().unwrap() as f32;
    let cap_j = info["capital"]["j"].as_f64().unwrap() as f32;
    let cap = Vec3::new(cap_j * step - size / 2.0, size / 2.0 - cap_i * step, 0.0);
    let cap = Vec3::new(cap.x, cap.y, ground_at(cap.x, cap.y));

    let (w, hgt) = std::env::var("SIZE").ok().and_then(|v| v.split_once('x').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))).unwrap_or((1920u32, 1080u32));
    let mut r = Renderer::headless(w, hgt).expect("a graphics card (or lavapipe)");
    println!("drawing with {}", r.adapter_name);

    let ground_img = image::open(dir.join("ground.png")).expect("ground.png").to_rgba8();
    let ground_tex = r.add_texture(ground_img.as_raw(), ground_img.width(), ground_img.height()).unwrap();
        let land = r.add_mesh(&land_mesh(&h, g, size)).unwrap();
    let wmesh = r.add_mesh(&water_mesh(&h, &level, &water, g, size)).unwrap();
    let sea = r.add_mesh(&shapes::subdivide(&shapes::plane(size * 4.0), 2)).unwrap();
    let cone = r.add_mesh(&shapes::cone(8)).unwrap();
    let cyl = r.add_mesh(&shapes::cylinder(8)).unwrap();
    let cube = r.add_mesh(&shapes::cube()).unwrap();
    let mut objs: Vec<Object> = Vec::new();
    objs.push(Object { mesh: land, transform: Mat4::IDENTITY, material: Material { texture: Some(ground_tex), ..toon_bg([1.0, 1.0, 1.0]) } });
    objs.push(Object { mesh: wmesh, transform: Mat4::IDENTITY, material: Material { roughness: 0.2, ..toon_bg([0.36, 0.62, 0.86]) } });
    // the land beyond the corner: a far green plain under it, which the haze hides
    let low = h.iter().cloned().fold(f32::MAX, f32::min);
    objs.push(Object { mesh: sea, transform: Mat4::from_translation(Vec3::new(0.0, 0.0, low - 15.0)), material: toon_bg([0.30, 0.50, 0.26]) });

    // trees: a few crown shapes, set many times where the map says the land is wooded
    let mut seed = 0x51ed27u64;
    let crowns: Vec<_> = (0..6).map(|k| r.add_mesh(&anime_crown(&mut seed, 4 + k % 3)).unwrap()).collect();
    let pine_mesh = r.add_mesh(&anime_pine()).unwrap();
    let mut planted = 0usize;
    let mut pine_at: Vec<Mat4> = Vec::new();
    let mut trunk_at: Vec<Mat4> = Vec::new();
    let mut crown_at: Vec<Vec<Mat4>> = vec![Vec::new(); crowns.len() * 2];
    for i in 0..g {
        for j in 0..g {
            let d = trees[i * g + j] as f32 / 255.0;
            if d <= 0.0 {
                continue;
            }
            // about one tree per 300 sq ft of forest at full density, thinned with distance from the capital (far
            // trees are the painted ground's job)
            let x0 = j as f32 * step - size / 2.0;
            let y0 = size / 2.0 - i as f32 * step;
            let far = Vec3::new(x0 - cap.x, y0 - cap.y, 0.0).length();
            let per_cell = (d * 6.0 * (1.0 - (far / 5200.0).clamp(0.0, 0.85))) as usize;
            for k in 0..per_cell {
                let x = x0 + (hash(i as i32, j as i32, k as u32 * 2) - 0.5) * step;
                let y = y0 + (hash(i as i32, j as i32, k as u32 * 2 + 1) - 0.5) * step;
                let z = ground_at(x, y);
                let s = 4.0 + hash(j as i32, i as i32, k as u32) * 5.0;
                let pine = z > 1150.0 || hash(i as i32, j as i32, 99 + k as u32) < 0.25;
                if pine {
                    pine_at.push(Mat4::from_scale_rotation_translation(Vec3::new(s * 1.1, s * 1.1, s * 3.0), Quat::from_rotation_z(s), Vec3::new(x, y, z + s * 0.35)));
                } else {
                    trunk_at.push(Mat4::from_scale_rotation_translation(Vec3::new(0.35, 0.35, s * 0.9), Quat::IDENTITY, Vec3::new(x, y, z + s * 0.45)));
                    let shade = hash(i as i32 + 7, j as i32, k as u32);
                    let set = ((i + j + k) % crowns.len()) * 2 + (shade > 0.5) as usize;
                    crown_at[set].push(Mat4::from_scale_rotation_translation(Vec3::splat(s * 0.85), Quat::from_rotation_z(shade * 6.28), Vec3::new(x, y, z + s * 1.3)));
                }
                planted += 1;
            }
        }
    }
    // the capital: a walled town of houses with steep roofs around a keep
    let mut houses = 0;
    for k in 0..340 {
        let a = hash(k, 1, 3) * std::f32::consts::TAU;
        let d = 18.0 + hash(k, 2, 5).sqrt() * 230.0;
        let p = cap + Vec3::new(a.cos() * d, a.sin() * d, 0.0);
        let z = ground_at(p.x, p.y);
        // not in the river
        let (wi, wj) = (((size / 2.0 - p.y) / step).round() as usize, ((p.x + size / 2.0) / step).round() as usize);
        if water.get(wi.min(g - 1) * g + wj.min(g - 1)).copied().unwrap_or(0) != 0 {
            continue;
        }
        let turn = (a + if hash(k, 3, 1) < 0.5 { 0.0 } else { 1.57 }).round();
        let (wx, wy, wz) = (7.0 + hash(k, 4, 2) * 6.0, 6.0 + hash(k, 5, 2) * 4.0, 5.0 + hash(k, 6, 2) * 4.0);
        let walls = [[0.95, 0.92, 0.84], [0.92, 0.86, 0.74], [0.85, 0.82, 0.78]][(k % 3) as usize];
        let roof = [[0.70, 0.28, 0.22], [0.30, 0.38, 0.55], [0.48, 0.32, 0.22]][(k as usize / 3) % 3];
        objs.push(Object { mesh: cube, transform: Mat4::from_scale_rotation_translation(Vec3::new(wx, wy, wz), Quat::from_rotation_z(turn), Vec3::new(p.x, p.y, z + wz / 2.0 - 0.5)), material: toon(walls, 0.9) });
        objs.push(Object { mesh: cone, transform: Mat4::from_scale_rotation_translation(Vec3::new(wx * 0.75, wy * 0.75, wz * 0.75), Quat::from_rotation_z(turn + 0.785), Vec3::new(p.x, p.y, z + wz + wz * 0.3)), material: toon(roof, 0.8) });
        houses += 1;
    }
    // the keep and its towers, and the town wall
    let keep_z = ground_at(cap.x, cap.y);
    objs.push(Object { mesh: cube, transform: Mat4::from_scale_rotation_translation(Vec3::new(26.0, 26.0, 34.0), Quat::IDENTITY, Vec3::new(cap.x, cap.y, keep_z + 16.0)), material: toon([0.90, 0.88, 0.82], 0.9) });
    for (dx, dy) in [(-15.0, -15.0), (15.0, -15.0), (-15.0, 15.0), (15.0, 15.0)] {
        objs.push(Object { mesh: cyl, transform: Mat4::from_scale_rotation_translation(Vec3::new(5.0, 5.0, 46.0), Quat::IDENTITY, Vec3::new(cap.x + dx, cap.y + dy, keep_z + 22.0)), material: toon([0.92, 0.90, 0.84], 0.9) });
        objs.push(Object { mesh: cone, transform: Mat4::from_scale_rotation_translation(Vec3::new(6.0, 6.0, 14.0), Quat::IDENTITY, Vec3::new(cap.x + dx, cap.y + dy, keep_z + 52.0)), material: toon([0.30, 0.38, 0.62], 0.7) });
    }
    for k in 0..72 {
        let a = k as f32 / 72.0 * std::f32::consts::TAU;
        let p = cap + Vec3::new(a.cos() * 262.0, a.sin() * 262.0, 0.0);
        let z = ground_at(p.x, p.y);
        objs.push(Object { mesh: cube, transform: Mat4::from_scale_rotation_translation(Vec3::new(24.0, 3.0, 9.0), Quat::from_rotation_z(a + 1.5708), Vec3::new(p.x, p.y, z + 3.5)), material: toon([0.86, 0.84, 0.78], 0.95) });
    }
    // the trees go to the card once, as sets of copies (only the ones in view are drawn)
    let mut instanced: Vec<Instanced> = Vec::new();
    let pine_set = r.add_instances(&pine_at).unwrap();
    instanced.push(Instanced { mesh: pine_mesh, material: Material { shade: Some([0.30, 0.42, 0.58]), ..toon([0.06, 0.30, 0.20], 0.9) }, set: pine_set, max_distance: 0.0, min_distance: 0.0, crowd: None });
    let trunk_set = r.add_instances(&trunk_at).unwrap();
    instanced.push(Instanced { mesh: cyl, material: toon_bg([0.30, 0.20, 0.13]), set: trunk_set, max_distance: 2500.0, min_distance: 0.0, crowd: None });
    for (k, places) in crown_at.iter().enumerate() {
        if places.is_empty() {
            continue;
        }
        let set = r.add_instances(places).unwrap();
        // rich anime greens, a cool painted shadow side, and ink round the crowns
        let c = if k % 2 == 0 { [0.10, 0.40, 0.12] } else { [0.17, 0.48, 0.10] };
        instanced.push(Instanced { mesh: crowns[k / 2], material: Material { shade: Some([0.30, 0.42, 0.58]), ..toon(c, 0.9) }, set, max_distance: 0.0, min_distance: 0.0, crowd: None });
    }
    println!("{} trees, {} houses, {} objects", planted, houses, objs.len());

    for shot in &shots {
        let (eye, target) = match shot.as_str() {
            "high" => (cap + Vec3::new(1200.0, 1500.0, 700.0), cap + Vec3::new(-900.0, -1500.0, -100.0)),
            "town" => (cap + Vec3::new(420.0, -520.0, 160.0), cap + Vec3::new(0.0, 0.0, 10.0)),
            "ground" => (cap + Vec3::new(330.0, 120.0, 0.0), cap + Vec3::new(0.0, 0.0, 25.0)),
            _ => (cap + Vec3::new(-1500.0, -500.0, 0.0), cap + Vec3::new(-3200.0, -2600.0, 200.0)),
        };
        let eye = Vec3::new(eye.x, eye.y, eye.z.max(ground_at(eye.x, eye.y) + if shot == "ground" { 2.0 } else { 40.0 }));
        let scene = Scene {
            camera: Camera { eye, target, fov: 50.0, near: 0.5, far: 30000.0, ..Camera::default() },
            sun: Some(Sun { direction: Vec3::new(-0.62, 0.45, -0.38), color: [1.0, 0.96, 0.88], intensity: 3.2 }),
            ambient: [0.25, 0.30, 0.40],
            sky: Some(Sky { zenith: [0.04, 0.38, 0.85], horizon: [0.72, 0.92, 1.0], ground: [0.2, 0.3, 0.15], physical: false, stars: 0.0, clouds: 0.6, moon: 0.0 }),
            fog: Some(Fog { color: [0.70, 0.86, 0.96], density: 0.00010, height_falloff: 0.0015, base_height: low, max: 0.45, sun_glow: 0.2 }),
            shadows: true,
            exposure: 1.0,
            objects: objs.clone(),
            instanced: instanced.clone(),
            post: Post { ink: 2.0, flat_tone: true, bloom: 0.08, bloom_threshold: 0.8, light_wash: 0.1, light_wash_from: 20.0, saturation: 1.22, contrast: 1.1, ao: 0.0, reflections: 0.0, bounce: 0.0, smooth_edges: true, ..Post::default() },
            ..Scene::default()
        };
        let img = r.render(&scene).unwrap();
        let file = out.join(format!("{shot}.png"));
        image::save_buffer(&file, &img, w, hgt, image::ColorType::Rgba8).unwrap();
        println!("saved {}", file.display());
    }
}
