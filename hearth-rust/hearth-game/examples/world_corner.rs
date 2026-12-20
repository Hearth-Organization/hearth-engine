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

// ---------------------------------------------------------------- anime towns
// The towns of these shows (Overlord's fortress cities, Jobless Reincarnation's painted villages and stone cities,
// So I'm a Spider's kingdoms): European-style half-timbered houses (cream plaster, dark beams, windows with white
// frames, steep gable roofs in orange, red, blue and teal, chimneys, upper floors jutting out), cobbled streets from
// the gates to a square with a fountain, fortress cities ringed by more than one wall of white stone with round
// towers under pointed slate spires, and a white castle of tall towers and very steep blue roofs. Ours, made from
// parts: nothing copied from any show.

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

/// One bay of a half-timbered wall (2.5 m wide, one 3 m storey): plaster, the dark frame, a brace, a window.
fn timber_picture(n: usize) -> Vec<u8> {
    picture(n, |u, v| {
        let plaster = [0.96, 0.92, 0.82];
        let beam = [0.30, 0.20, 0.14];
        let b = 0.045;
        if u < b || u > 1.0 - b || v < b * 1.2 || v > 1.0 - b * 1.2 || (v - 0.55).abs() < b * 0.5 {
            return beam;
        }
        // a window: white frame, blue-grey glass, a cross
        let (wu, wv) = ((u - 0.5) / 0.22, (v - 0.36) / 0.2);
        if wu.abs() < 1.0 && wv.abs() < 1.0 {
            if wu.abs() > 0.82 || wv.abs() > 0.8 || wu.abs() < 0.08 || wv.abs() < 0.08 {
                return [0.97, 0.96, 0.93];
            }
            return [0.38 + v * 0.2, 0.52 + v * 0.15, 0.64];
        }
        // a flower box under it
        if (u - 0.5).abs() < 0.25 && (v - 0.6).abs() < 0.035 {
            return if ((u * 40.0).sin() > 0.3) { [0.86, 0.30, 0.36] } else { [0.30, 0.58, 0.26] };
        }
        // braces in the lower half
        let d = ((u - (v - 0.55) / 0.45 * 0.9)).abs();
        if v > 0.6 && d < b * 0.7 && (u < 0.24 || u > 0.76) {
            return beam;
        }
        let speck = ((u * 91.0).sin() * (v * 73.0).sin()) * 0.015;
        [plaster[0] + speck, plaster[1] + speck, plaster[2] + speck]
    })
}

/// Roof tiles in rows (greyish white: the material's colour tints it).
fn tile_picture(n: usize) -> Vec<u8> {
    picture(n, |u, v| {
        let row = (v * 8.0).fract();
        let col = (u * 6.0 + if ((v * 8.0) as i32) % 2 == 0 { 0.0 } else { 0.5 }).fract();
        let k = 0.78 + 0.22 * row.powf(0.6) - if row > 0.9 { 0.25 } else { 0.0 } - if col < 0.05 { 0.12 } else { 0.0 };
        [k, k, k]
    })
}

/// Pale stone blocks (walls, towers, the castle).
fn stone_picture(n: usize) -> Vec<u8> {
    picture(n, |u, v| {
        let rows = 6.0;
        let r = (v * rows) as i32;
        let off = if r % 2 == 0 { 0.0 } else { 0.5 };
        let cu = (u * 3.0 + off).fract();
        let cv = (v * rows).fract();
        let mortar = cu < 0.03 || cv < 0.06;
        let shade = 0.93 + 0.05 * (((u * 3.0 + off).floor() * 12.9 + r as f32 * 78.2).sin());
        if mortar { [0.72, 0.70, 0.66] } else { [shade, shade * 0.98, shade * 0.93] }
    })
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

/// A box with its sides' pictures laid by the metre (`tile_w` across, `tile_h` up), no top or bottom.
fn walls_box(w: f32, d: f32, z0: f32, z1: f32, tile_w: f32, tile_h: f32) -> MeshData {
    let mut m = MeshData::default();
    let (x, y) = (w / 2.0, d / 2.0);
    let sides = [([-x, -y], [x, -y], [0.0, -1.0]), ([x, -y], [x, y], [1.0, 0.0]), ([x, y], [-x, y], [0.0, 1.0]), ([-x, y], [-x, -y], [-1.0, 0.0])];
    for (a, b, n) in sides {
        let len = ((b[0] - a[0]) as f32).hypot(b[1] - a[1]);
        let base = m.vertices.len() as u32;
        for (p, uu) in [(a, 0.0), (b, len / tile_w)] {
            for (z, vv) in [(z0, (z1 - z0) / tile_h), (z1, 0.0)] {
                m.vertices.push(Vertex { pos: [p[0], p[1], z], normal: [n[0], n[1], 0.0], uv: [uu, vv] });
            }
        }
        m.indices.extend_from_slice(&[base, base + 2, base + 1, base + 1, base + 2, base + 3]);
    }
    m
}

/// A gable roof over a w x d house (ridge along x), eaves at z0, overhanging by `o`; and its two gable triangles.
fn gable(w: f32, d: f32, z0: f32, rise: f32, o: f32) -> (MeshData, MeshData) {
    let mut roof = MeshData::default();
    let (x, y) = (w / 2.0 + o, d / 2.0 + o);
    let slope = (rise * rise + y * y).sqrt();
    for side in [-1.0f32, 1.0] {
        let n = Vec3::new(0.0, side * rise, y).normalize();
        let base = roof.vertices.len() as u32;
        for (px, uu) in [(-x, 0.0), (x, 2.0 * x / 2.0)] {
            for (py, pz, vv) in [(side * y, z0 - o * rise / y, slope / 2.0), (0.0, z0 + rise, 0.0)] {
                roof.vertices.push(Vertex { pos: [px, py, pz], normal: n.into(), uv: [uu, vv] });
            }
        }
        if side < 0.0 {
            roof.indices.extend_from_slice(&[base, base + 2, base + 1, base + 1, base + 2, base + 3]);
        } else {
            roof.indices.extend_from_slice(&[base, base + 1, base + 2, base + 1, base + 3, base + 2]);
        }
    }
    let mut ends = MeshData::default();
    for side in [-1.0f32, 1.0] {
        let base = ends.vertices.len() as u32;
        let px = side * w / 2.0;
        for (py, pz, uu, vv) in [(-d / 2.0, z0, 0.0, 1.0), (d / 2.0, z0, d / 2.5, 1.0), (0.0, z0 + rise * (d / 2.0) / y, d / 5.0, 1.0 - rise / 3.0)] {
            ends.vertices.push(Vertex { pos: [px, py, pz], normal: [side, 0.0, 0.0], uv: [uu, vv] });
        }
        if side > 0.0 {
            ends.indices.extend_from_slice(&[base, base + 1, base + 2]);
        } else {
            ends.indices.extend_from_slice(&[base, base + 2, base + 1]);
        }
    }
    (roof, ends)
}

/// A round tower's wall (stone, laid by the metre).
fn tower_mesh(r: f32, h: f32) -> MeshData {
    let mut m = MeshData::default();
    let sides = 16;
    let around = std::f32::consts::TAU * r;
    for i in 0..=sides {
        let a = i as f32 / sides as f32 * std::f32::consts::TAU;
        let (c, s) = (a.cos(), a.sin());
        for (z, vv) in [(0.0, h / 4.0), (h, 0.0)] {
            m.vertices.push(Vertex { pos: [c * r, s * r, z], normal: [c, s, 0.0], uv: [i as f32 / sides as f32 * around / 4.0, vv] });
        }
    }
    for i in 0..sides as u32 {
        let a = i * 2;
        m.indices.extend_from_slice(&[a, a + 2, a + 1, a + 1, a + 2, a + 3]);
    }
    m
}

/// A pointed spire (tiles laid along it), a little wider than the tower it caps.
fn spire_mesh(r: f32, h: f32) -> MeshData {
    let mut m = MeshData::default();
    let sides = 16;
    for i in 0..=sides {
        let a = i as f32 / sides as f32 * std::f32::consts::TAU;
        let (c, s) = (a.cos(), a.sin());
        let n = Vec3::new(c * h, s * h, r).normalize();
        m.vertices.push(Vertex { pos: [c * r, s * r, 0.0], normal: n.into(), uv: [i as f32 / sides as f32 * 4.0, h / 3.0] });
        m.vertices.push(Vertex { pos: [0.0, 0.0, h], normal: n.into(), uv: [i as f32 / sides as f32 * 4.0, 0.0] });
    }
    for i in 0..sides as u32 {
        let a = i * 2;
        m.indices.extend_from_slice(&[a, a + 2, a + 1]);
    }
    m
}

struct TownKit {
    timber: hearth_render::TextureId,
    tiles: hearth_render::TextureId,
    stone: hearth_render::TextureId,
    cobble: hearth_render::TextureId,
    cube: hearth_render::MeshId,
}

/// A fortress city round `centre`: three rings of white walls with round towers and spired gatehouses, cobbled
/// streets from the gates to a fountain square, half-timbered houses along the streets, a castle in the middle.
/// `ground` gives the land's height, `wet` says where water is (no house there).
fn fortress_city(r: &mut Renderer, kit: &TownKit, centre: Vec3, radius: f32, gates: &[f32], ground: &dyn Fn(f32, f32) -> f32, wet: &dyn Fn(f32, f32) -> bool, seed: &mut u64) -> Vec<Object> {
    let mut objs = Vec::new();
    let roofs = [[0.86, 0.40, 0.24], [0.80, 0.26, 0.22], [0.32, 0.46, 0.72], [0.26, 0.56, 0.58], [0.58, 0.36, 0.26]];
    let wall_mat = |c: [f32; 3]| Material { texture: Some(kit.timber), ..toon(c, 0.9) };
    let stone = Material { texture: Some(kit.stone), ..toon([1.0, 0.99, 0.96], 0.9) };
    let slate = |c: [f32; 3]| Material { texture: Some(kit.tiles), shade: Some([0.5, 0.55, 0.75]), ..toon(c, 0.8) };
    let at = |x: f32, y: f32| Vec3::new(x, y, ground(x, y));
    // streets: from each gate to the middle, and two ring streets inside the walls
    let rings = [radius * 0.38, radius * 0.68, radius];
    let street_w = 9.0;
    let near_street = |p: Vec3| -> Option<(f32, Vec3)> {
        // the nearest street and the way it runs there
        let d = p - centre;
        let dist = d.truncate().length();
        let ang = d.y.atan2(d.x);
        let mut best: Option<(f32, Vec3)> = None;
        for &g in gates {
            let diff = ((ang - g + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI).abs();
            let off = (diff.sin() * dist).abs();
            if diff < 1.2 && best.map_or(true, |b| off < b.0) {
                best = Some((off, Vec3::new(g.cos(), g.sin(), 0.0)));
            }
        }
        for &rr in &rings[..2] {
            let off = (dist - (rr - 30.0)).abs();
            if best.map_or(true, |b| off < b.0) {
                best = Some((off, Vec3::new(-ang.sin(), ang.cos(), 0.0)));
            }
        }
        best
    };
    // cobbled streets, laid in short pieces that follow the ground
    let cobble_mesh = r.add_mesh(&shapes::subdivide(&shapes::plane(1.0), 0)).unwrap();
    let cobble = Material { texture: Some(kit.cobble), uv_scale: 0.25, ..toon_bg([0.92, 0.88, 0.80]) };
    for &g in gates {
        let dir = Vec3::new(g.cos(), g.sin(), 0.0);
        let mut t = 26.0;
        while t < radius + 20.0 {
            let p = centre + dir * t;
            objs.push(Object { mesh: cobble_mesh, transform: Mat4::from_scale_rotation_translation(Vec3::new(10.0, street_w, 1.0), Quat::from_rotation_z(g), Vec3::new(p.x, p.y, ground(p.x, p.y) + 0.25)), material: cobble.clone() });
            t += 8.0;
        }
    }
    for &rr in &rings[..2] {
        let n = (std::f32::consts::TAU * (rr - 30.0) / 8.0) as usize;
        for k in 0..n {
            let a = k as f32 / n as f32 * std::f32::consts::TAU;
            let p = centre + Vec3::new(a.cos(), a.sin(), 0.0) * (rr - 30.0);
            objs.push(Object { mesh: cobble_mesh, transform: Mat4::from_scale_rotation_translation(Vec3::new(10.0, street_w, 1.0), Quat::from_rotation_z(a + 1.5708), Vec3::new(p.x, p.y, ground(p.x, p.y) + 0.25)), material: cobble.clone() });
        }
    }
    // the square with its fountain, on the main street halfway out
    let sq = centre + Vec3::new(gates[0].cos(), gates[0].sin(), 0.0) * rings[0] * 1.2;
    let sqz = ground(sq.x, sq.y);
    objs.push(Object { mesh: cobble_mesh, transform: Mat4::from_scale_rotation_translation(Vec3::new(46.0, 46.0, 1.0), Quat::IDENTITY, Vec3::new(sq.x, sq.y, sqz + 0.3)), material: cobble.clone() });
    let basin = r.add_mesh(&tower_mesh(5.0, 1.0)).unwrap();
    objs.push(Object { mesh: basin, transform: Mat4::from_translation(Vec3::new(sq.x, sq.y, sqz)), material: stone.clone() });
    objs.push(Object { mesh: kit.cube, transform: Mat4::from_scale_rotation_translation(Vec3::new(9.6, 9.6, 0.2), Quat::IDENTITY, Vec3::new(sq.x, sq.y, sqz + 0.8)), material: toon_bg([0.40, 0.70, 0.92]) });
    let pillar = r.add_mesh(&tower_mesh(0.7, 3.2)).unwrap();
    objs.push(Object { mesh: pillar, transform: Mat4::from_translation(Vec3::new(sq.x, sq.y, sqz)), material: stone.clone() });
    // the walls: stone with battlements, a round tower every so often, spired gatehouses where streets meet them
    let tower = r.add_mesh(&tower_mesh(1.0, 1.0)).unwrap();
    let spire = r.add_mesh(&spire_mesh(1.0, 1.0)).unwrap();
    for (ri, &rr) in rings.iter().enumerate() {
        let wall_h = 9.0 + ri as f32 * 3.0;
        let segs = (std::f32::consts::TAU * rr / 12.0) as usize;
        for k in 0..segs {
            let a = (k as f32 + 0.5) / segs as f32 * std::f32::consts::TAU;
            if gates.iter().any(|&g| ((a - g + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI).abs() < 10.0 / rr) {
                continue; // the gateway
            }
            let p = at(centre.x + a.cos() * rr, centre.y + a.sin() * rr);
            let len = std::f32::consts::TAU * rr / segs as f32 + 0.6;
            objs.push(Object { mesh: kit.cube, transform: Mat4::from_scale_rotation_translation(Vec3::new(len, 3.4, wall_h + 4.0), Quat::from_rotation_z(a + 1.5708), p + Vec3::Z * (wall_h / 2.0 - 2.0)), material: stone.clone() });
            // battlements: a merlon every other piece
            for m in 0..3 {
                let t = (m as f32 - 1.0) / 3.0 * len;
                let q = p + Vec3::new(-a.sin(), a.cos(), 0.0) * t + Vec3::new(a.cos(), a.sin(), 0.0) * 1.3;
                objs.push(Object { mesh: kit.cube, transform: Mat4::from_scale_rotation_translation(Vec3::new(1.6, 0.9, 1.6), Quat::from_rotation_z(a + 1.5708), q + Vec3::Z * (wall_h + 0.8)), material: stone.clone() });
            }
        }
        let towers = (std::f32::consts::TAU * rr / 70.0).max(6.0) as usize;
        for k in 0..towers {
            let a = k as f32 / towers as f32 * std::f32::consts::TAU;
            let p = at(centre.x + a.cos() * rr, centre.y + a.sin() * rr);
            let (tr, th) = (4.5 + ri as f32 * 0.8, wall_h + 8.0);
            objs.push(Object { mesh: tower, transform: Mat4::from_scale_rotation_translation(Vec3::new(tr, tr, th + 4.0), Quat::IDENTITY, p - Vec3::Z * 4.0), material: stone.clone() });
            objs.push(Object { mesh: spire, transform: Mat4::from_scale_rotation_translation(Vec3::new(tr * 1.18, tr * 1.18, tr * 2.6), Quat::IDENTITY, p + Vec3::Z * th), material: slate([0.30, 0.42, 0.70]) });
        }
        for &g in gates {
            for side in [-1.0f32, 1.0] {
                let a = g + side * 13.0 / rr;
                let p = at(centre.x + a.cos() * rr, centre.y + a.sin() * rr);
                let (tr, th) = (6.0 + ri as f32, wall_h + 14.0);
                objs.push(Object { mesh: tower, transform: Mat4::from_scale_rotation_translation(Vec3::new(tr, tr, th + 4.0), Quat::IDENTITY, p - Vec3::Z * 4.0), material: stone.clone() });
                objs.push(Object { mesh: spire, transform: Mat4::from_scale_rotation_translation(Vec3::new(tr * 1.18, tr * 1.18, tr * 3.0), Quat::IDENTITY, p + Vec3::Z * th), material: slate([0.30, 0.42, 0.70]) });
            }
        }
    }
    // the castle: a curtain of white stone, a keep, tall towers with very steep blue spires, a hall with a steep roof
    let cz = ground(centre.x, centre.y);
    let keep = Vec3::new(centre.x, centre.y, cz);
    for (dx, dy, tr, th) in [(0.0f32, 0.0f32, 11.0f32, 58.0f32), (-24.0, -18.0, 6.0, 46.0), (24.0, -18.0, 6.0, 46.0), (-24.0, 20.0, 6.5, 50.0), (24.0, 20.0, 6.5, 50.0), (0.0, 30.0, 5.0, 64.0), (-10.0, -30.0, 4.5, 38.0), (12.0, -32.0, 4.5, 36.0)] {
        let p = keep + Vec3::new(dx, dy, 0.0);
        objs.push(Object { mesh: tower, transform: Mat4::from_scale_rotation_translation(Vec3::new(tr, tr, th + 6.0), Quat::IDENTITY, p - Vec3::Z * 6.0), material: stone.clone() });
        objs.push(Object { mesh: spire, transform: Mat4::from_scale_rotation_translation(Vec3::new(tr * 1.2, tr * 1.2, tr * 3.4), Quat::IDENTITY, p + Vec3::Z * th), material: slate([0.24, 0.36, 0.72]) });
    }
    let hall = (r.add_mesh(&walls_box(44.0, 22.0, -6.0, 26.0, 4.0, 4.0)).unwrap(), gable(44.0, 22.0, 26.0, 18.0, 1.5));
    let (hroof, hends) = (r.add_mesh(&hall.1 .0).unwrap(), r.add_mesh(&hall.1 .1).unwrap());
    objs.push(Object { mesh: hall.0, transform: Mat4::from_translation(keep + Vec3::new(0.0, 4.0, 0.0)), material: stone.clone() });
    objs.push(Object { mesh: hroof, transform: Mat4::from_translation(keep + Vec3::new(0.0, 4.0, 0.0)), material: slate([0.24, 0.36, 0.72]) });
    objs.push(Object { mesh: hends, transform: Mat4::from_translation(keep + Vec3::new(0.0, 4.0, 0.0)), material: stone.clone() });
    // the houses: rows along the streets, each turned to face its street, two or three storeys with the upper floor
    // jutting out, a steep gable roof and a chimney
    let mut placed: Vec<Vec3> = Vec::new();
    let mut tries = 0;
    while placed.len() < 900 && tries < 30000 {
        tries += 1;
        let a = rng(seed) * std::f32::consts::TAU;
        let dist = 70.0 + rng(seed).sqrt() * (radius - 80.0);
        let p = centre + Vec3::new(a.cos(), a.sin(), 0.0) * dist;
        if wet(p.x, p.y) || (p - sq).truncate().length() < 34.0 || rings.iter().any(|&rr| ((p - centre).truncate().length() - rr).abs() < 10.0) {
            continue;
        }
        let Some((off, run)) = near_street(p) else { continue };
        if off < street_w / 2.0 + 5.0 || off > 34.0 {
            continue;
        }
        if placed.iter().any(|q| (*q - p).truncate().length() < 10.5) {
            continue;
        }
        placed.push(p);
        let z = ground(p.x, p.y);
        let turn = run.y.atan2(run.x);
        let (w, d) = (7.5 + rng(seed) * 5.0, 7.5 + rng(seed) * 3.0);
        let floors = if dist < radius * 0.5 { 3 } else { 2 + (rng(seed) < 0.4) as i32 };
        let wall_h = 3.0 * floors as f32;
        let tint = [[1.0, 0.98, 0.94], [0.98, 0.94, 0.86], [1.0, 0.92, 0.88], [0.94, 0.96, 1.0]][(rng(seed) * 4.0) as usize % 4];
        let place = Mat4::from_rotation_translation(Quat::from_rotation_z(turn), Vec3::new(p.x, p.y, z));
        let lower = r.add_mesh(&walls_box(w, d, -2.0, 3.0, 2.5, 3.0)).unwrap();
        let upper = r.add_mesh(&walls_box(w + 0.8, d + 0.8, 3.0, wall_h, 2.5, 3.0)).unwrap();
        let rise = d * (0.75 + rng(seed) * 0.35);
        let (roof, ends) = gable(w + 0.8, d + 0.8, wall_h, rise, 0.7);
        let (roof, ends) = (r.add_mesh(&roof).unwrap(), r.add_mesh(&ends).unwrap());
        let rc = roofs[(rng(seed) * roofs.len() as f32) as usize % roofs.len()];
        objs.push(Object { mesh: lower, transform: place, material: wall_mat(tint) });
        objs.push(Object { mesh: upper, transform: place, material: wall_mat(tint) });
        objs.push(Object { mesh: roof, transform: place, material: Material { texture: Some(kit.tiles), shade: Some([0.62, 0.55, 0.70]), ..toon(rc, 0.8) } });
        objs.push(Object { mesh: ends, transform: place, material: wall_mat(tint) });
        let chim = place * Mat4::from_translation(Vec3::new(w * 0.25, d * 0.18, wall_h + rise * 0.55));
        objs.push(Object { mesh: kit.cube, transform: chim * Mat4::from_scale(Vec3::new(1.1, 1.1, rise * 0.9)), material: stone.clone() });
    }
    objs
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
    let strokes: Vec<_> = (0..crowns.len()).map(|_| r.add_mesh(&crown_strokes(&mut seed, 46)).unwrap()).collect();
    let brush = r.add_texture(&brush_picture(128), 128, 128).unwrap();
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
    // the capital: a fortress city with three rings of walls, its gates toward the roads
    let kit = TownKit {
        timber: r.add_texture(&timber_picture(256), 256, 256).unwrap(),
        tiles: r.add_texture(&tile_picture(128), 128, 128).unwrap(),
        stone: r.add_texture(&stone_picture(256), 256, 256).unwrap(),
        cobble: r.add_texture(&cobble_picture(256), 256, 256).unwrap(),
        cube,
    };
    let wet = |x: f32, y: f32| {
        let (wi, wj) = (((size / 2.0 - y) / step).round() as usize, ((x + size / 2.0) / step).round() as usize);
        water.get(wi.min(g - 1) * g + wj.min(g - 1)).copied().unwrap_or(0) != 0
    };
    let mut tseed = 0xc17eu64;
    let city = fortress_city(&mut r, &kit, cap, 262.0, &[0.35, 1.95, 3.5, 4.9], &ground_at, &wet, &mut tseed);
    let houses = city.len();
    objs.extend(city);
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
        // the brush-stroke edge, near trees only (far off, the clumps alone read as painted masses)
        instanced.push(Instanced { mesh: strokes[k / 2], material: Material { texture: Some(brush), alpha_cutoff: 0.5, double_sided: true, ink: false, shade: Some([0.30, 0.42, 0.58]), ..toon(c, 0.9) }, set, max_distance: 900.0, min_distance: 0.0, crowd: None });
    }
    println!("{} trees, {} town parts, {} objects", planted, houses, objs.len());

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
            shadows: std::env::var("NOSHADOW").is_err(),
            // one noisy ray per pixel speckles a still frame; the shadow maps give clean painted shadow shapes
            ray_tracing: false,
            sun_clipmap: if std::env::var("CLIP").is_ok() { hearth_render::SunClipmap::Max } else { hearth_render::SunClipmap::Off },
            exposure: 1.0,
            objects: objs.clone(),
            instanced: instanced.clone(),
            post: Post { ink: std::env::var("INK").ok().and_then(|v| v.parse().ok()).unwrap_or(2.0), flat_tone: true, bloom: 0.08, bloom_threshold: 0.8, light_wash: 0.1, light_wash_from: 20.0, saturation: 1.22, contrast: 1.1, ao: 0.0, reflections: 0.0, bounce: 0.0, smooth_edges: true, ..Post::default() },
            ..Scene::default()
        };
        let img = r.render(&scene).unwrap();
        let file = out.join(format!("{shot}.png"));
        image::save_buffer(&file, &img, w, hgt, image::ColorType::Rgba8).unwrap();
        println!("saved {}", file.display());
    }
}
