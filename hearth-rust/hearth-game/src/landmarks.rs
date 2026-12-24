//! The big pieces of a region of Neverdeep's continents, made from parts like `town`'s houses (every surface its
//! own painted picture laid on by the metre): a castle of white stone towers under tall slate spires, town walls
//! with round towers, a temple with its bell tower, a windmill, a stone bridge, a farm cottage, an anime pine.
//! Each stands on z = 0 at its own middle; `rot` and placing are the caller's. Ours, made from parts: nothing copied
//! from any show.

use crate::town::{battlements, Builder, Building, Surface};
use glam::{Quat, Vec3};
use hearth_render::{MeshData, Vertex};

fn rnd(seed: &mut u64) -> f32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    (*seed % 100_000) as f32 / 100_000.0
}

/// A gable roof over a `w` (along x) by `d` (along y) block whose walls end at `z0`, ridge along x, overhanging
/// by `o`, rising `rise`; with its two gable ends in `gable` stone.
pub fn gable_roof(b: &mut Builder, c: Vec3, w: f32, d: f32, z0: f32, rise: f32, o: f32, roof: Surface, gable: Surface) {
    let half = d / 2.0 + o;
    let slope = (half * half + rise * rise).sqrt();
    let ang = rise.atan2(half);
    for side in [-1.0f32, 1.0] {
        let mid = c + Vec3::new(0.0, side * half / 2.0, z0 + rise / 2.0);
        let rot = Quat::from_rotation_x(-side * ang);
        b.boxr(roof, mid, Vec3::new(w + 2.0 * o, slope, 0.35), rot);
    }
    for end in [-1.0f32, 1.0] {
        let x = c.x + end * w / 2.0;
        let n = Vec3::new(end, 0.0, 0.0);
        let (p0, p1, p2) = (Vec3::new(x, c.y - d / 2.0, c.z + z0), Vec3::new(x, c.y + d / 2.0, c.z + z0), Vec3::new(x, c.y, c.z + z0 + rise * (d / 2.0) / half));
        if end > 0.0 { b.tri(gable, p0, p1, p2, n) } else { b.tri(gable, p1, p0, p2, n) }
    }
}

/// Windows in a row along a wall face: dark glass set in off-white frames, `n` of them, from `a` to `bb` (the wall
/// face's line at the sill's height), facing `out`.
fn window_row(b: &mut Builder, a: Vec3, bb: Vec3, out: Vec3, n: u32, w: f32, h: f32, arched: bool) {
    let dir = (bb - a).normalize();
    let len = (bb - a).length();
    let rot = Quat::from_rotation_z(dir.y.atan2(dir.x));
    for k in 0..n {
        let c = a + dir * (len * (k as f32 + 0.5) / n as f32) + out * 0.12 + Vec3::Z * (h / 2.0);
        b.boxr(Surface::Frame, c, Vec3::new(w + 0.3, 0.2, h + 0.3), rot);
        b.boxr(Surface::Glass, c + out * 0.06, Vec3::new(w, 0.2, h), rot);
        if arched {
            b.boxr(Surface::Frame, c + Vec3::Z * (h / 2.0 + 0.3), Vec3::new(w * 0.7, 0.22, 0.4), rot);
        }
    }
}

/// A round tower with a tall pointed slate spire (the castle's and the town walls' towers): walls, a ring of
/// battlements or a corbelled ring under the spire, slit windows up its height.
pub fn round_tower(b: &mut Builder, c: Vec3, r: f32, h: f32, spire: f32, windows: bool) {
    b.cyl(Surface::Stone, c, r, h, 20, false);
    // a projecting ring at the top (corbels), the spire's eaves
    b.cyl(Surface::Stone, c + Vec3::Z * (h - 0.6), r + 0.45, 0.9, 20, true);
    if spire > 0.0 {
        b.cone(Surface::Slate, c + Vec3::Z * (h + 0.3), r + 0.9, spire, 20);
        // the spire's finial
        b.cyl(Surface::Frame, c + Vec3::Z * (h + 0.3 + spire - 0.2), 0.12, 2.2, 6, true);
    } else {
        let segs = 12;
        for k in 0..segs {
            if k % 2 == 1 {
                continue;
            }
            let a = k as f32 / segs as f32 * std::f32::consts::TAU;
            let p = c + Vec3::new(a.cos(), a.sin(), 0.0) * (r + 0.2) + Vec3::Z * (h + 0.85);
            b.boxr(Surface::Stone, p, Vec3::new(0.7, r * 0.42, 1.1), Quat::from_rotation_z(a));
        }
    }
    if windows {
        let rows = ((h - 4.0) / 5.0).max(1.0) as u32;
        for row in 0..rows {
            for k in 0..4u32 {
                let a = (k as f32 + (row % 2) as f32 * 0.5) / 4.0 * std::f32::consts::TAU;
                let n = Vec3::new(a.cos(), a.sin(), 0.0);
                let p = c + n * (r + 0.05) + Vec3::Z * (4.0 + row as f32 * 5.0);
                let rot = Quat::from_rotation_z(a + std::f32::consts::FRAC_PI_2);
                b.boxr(Surface::Frame, p, Vec3::new(0.9, 0.25, 1.9), rot);
                b.boxr(Surface::Glass, p + n * 0.06, Vec3::new(0.6, 0.25, 1.6), rot);
            }
        }
    }
}

/// A square tower with a four-sided pyramid spire (a bell tower, a gatehouse).
fn square_tower(b: &mut Builder, c: Vec3, w: f32, h: f32, spire: f32) {
    b.boxa(Surface::Stone, c + Vec3::new(-w / 2.0, -w / 2.0, 0.0), c + Vec3::new(w / 2.0, w / 2.0, h));
    b.boxa(Surface::Stone, c + Vec3::new(-w / 2.0 - 0.3, -w / 2.0 - 0.3, h - 0.5), c + Vec3::new(w / 2.0 + 0.3, w / 2.0 + 0.3, h + 0.2));
    // a pyramid: a four-sided cone turned to sit square
    let m = b.mesh(Surface::Slate);
    let top = c + Vec3::Z * (h + 0.2 + spire);
    let hw = w / 2.0 + 0.6;
    let corners = [Vec3::new(-hw, -hw, 0.0), Vec3::new(hw, -hw, 0.0), Vec3::new(hw, hw, 0.0), Vec3::new(-hw, hw, 0.0)];
    for k in 0..4 {
        let (p, q) = (c + corners[k] + Vec3::Z * (h + 0.2), c + corners[(k + 1) % 4] + Vec3::Z * (h + 0.2));
        let n = (q - p).cross(top - p).normalize();
        let base = m.vertices.len() as u32;
        let along = (q - p).normalize();
        for v in [p, q, top] {
            m.vertices.push(Vertex { pos: v.into(), normal: n.into(), uv: [v.dot(along) / 1.2, -(v.z) / 1.2] });
        }
        m.indices.extend([base, base + 1, base + 2]);
    }
    // louvred openings for the bells
    for k in 0..4 {
        let a = k as f32 * std::f32::consts::FRAC_PI_2;
        let n = Vec3::new(a.cos(), a.sin(), 0.0);
        let p = c + n * (w / 2.0 + 0.05) + Vec3::Z * (h - 3.0);
        let rot = Quat::from_rotation_z(a + std::f32::consts::FRAC_PI_2);
        b.boxr(Surface::Timber, p, Vec3::new(w * 0.45, 0.25, 2.8), rot);
    }
}

/// A royal castle in the anime way: a white stone curtain wall with round corner towers under steep slate spires,
/// a gatehouse, and inside a palace block of pale stone with rows of tall windows, a steep slate roof, slender
/// towers at its corners and one great tower rising above the rest. `size` scales it (1: about 460 ft across).
pub fn castle(seed: u64, size: f32) -> Building {
    let mut s = seed | 1;
    let mut b = Builder::new();
    let k = size;
    let half = 70.0 * k; // the curtain wall's half width (metres)
    let wall_h = 13.0 * k;
    let t = 3.2 * k;
    // the curtain wall, a square with its corners cut by towers; a gap in the front (-Y) for the gatehouse
    let corners = [Vec3::new(-half, -half, 0.0), Vec3::new(half, -half, 0.0), Vec3::new(half, half, 0.0), Vec3::new(-half, half, 0.0)];
    for i in 0..4 {
        let (a, c) = (corners[i], corners[(i + 1) % 4]);
        let mut runs = vec![(a, c)];
        if i == 0 {
            // the front: leave room for the gatehouse
            runs = vec![(a, Vec3::new(-9.0 * k, -half, 0.0)), (Vec3::new(9.0 * k, -half, 0.0), c)];
        }
        for (p, q) in runs {
            let dir = (q - p).normalize();
            let len = (q - p).length();
            let rot = Quat::from_rotation_z(dir.y.atan2(dir.x));
            b.boxr(Surface::Stone, (p + q) * 0.5 + Vec3::Z * (wall_h / 2.0), Vec3::new(len, t, wall_h), rot);
            let out = Vec3::new(dir.y, -dir.x, 0.0);
            battlements(&mut b, p + out * (t / 2.0 - 0.3) + Vec3::Z * wall_h, q + out * (t / 2.0 - 0.3) + Vec3::Z * wall_h, 0.6);
        }
    }
    for (i, c) in corners.iter().enumerate() {
        let tall = 1.0 + rnd(&mut s) * 0.15;
        round_tower(&mut b, *c, 7.0 * k, (22.0 + i as f32 % 2.0 * 3.0) * k * tall, 15.0 * k, true);
    }
    // towers along the long walls
    for x in [-half * 0.5, half * 0.5] {
        round_tower(&mut b, Vec3::new(x, half, 0.0), 5.0 * k, 18.0 * k, 11.0 * k, true);
    }
    for y in [-half * 0.2, half * 0.45] {
        round_tower(&mut b, Vec3::new(-half, y, 0.0), 5.0 * k, 18.0 * k, 11.0 * k, true);
        round_tower(&mut b, Vec3::new(half, y, 0.0), 5.0 * k, 18.0 * k, 11.0 * k, true);
    }
    // the gatehouse: two round towers either side of a tall arch block
    b.boxa(Surface::Stone, Vec3::new(-9.0 * k, -half - 4.0 * k, 0.0), Vec3::new(-3.0 * k, -half + 6.0 * k, wall_h + 5.0 * k));
    b.boxa(Surface::Stone, Vec3::new(3.0 * k, -half - 4.0 * k, 0.0), Vec3::new(9.0 * k, -half + 6.0 * k, wall_h + 5.0 * k));
    b.boxa(Surface::Stone, Vec3::new(-3.0 * k, -half - 4.0 * k, 8.5 * k), Vec3::new(3.0 * k, -half + 6.0 * k, wall_h + 5.0 * k));
    b.boxa(Surface::Door, Vec3::new(-3.0 * k, -half + 1.0 * k, 0.0), Vec3::new(-2.0 * k, -half + 1.4 * k, 8.5 * k));
    for x in [-10.0 * k, 10.0 * k] {
        round_tower(&mut b, Vec3::new(x, -half - 3.0 * k, 0.0), 4.5 * k, wall_h + 9.0 * k, 10.0 * k, true);
    }
    battlements(&mut b, Vec3::new(-9.0 * k, -half - 4.0 * k, wall_h + 5.0 * k), Vec3::new(9.0 * k, -half - 4.0 * k, wall_h + 5.0 * k), 0.7);
    // the palace: a long block of pale stone across the back of the court, three storeys of tall windows
    let (pw, pd, ph) = (74.0 * k, 22.0 * k, 21.0 * k);
    let py = half * 0.35;
    b.boxa(Surface::Plaster, Vec3::new(-pw / 2.0, py - pd / 2.0, 0.0), Vec3::new(pw / 2.0, py + pd / 2.0, ph));
    b.boxa(Surface::Stone, Vec3::new(-pw / 2.0 - 0.4, py - pd / 2.0 - 0.4, 0.0), Vec3::new(pw / 2.0 + 0.4, py + pd / 2.0 + 0.4, 4.5 * k));
    b.boxa(Surface::Stone, Vec3::new(-pw / 2.0 - 0.5, py - pd / 2.0 - 0.5, ph - 0.8), Vec3::new(pw / 2.0 + 0.5, py + pd / 2.0 + 0.5, ph));
    for floor in 0..3 {
        let z = 5.5 * k + floor as f32 * 5.0 * k;
        window_row(&mut b, Vec3::new(-pw / 2.0 + 3.0, py - pd / 2.0, z), Vec3::new(pw / 2.0 - 3.0, py - pd / 2.0, z), -Vec3::Y, 14, 1.5 * k, 3.0 * k, floor == 0);
        window_row(&mut b, Vec3::new(pw / 2.0 - 3.0, py + pd / 2.0, z), Vec3::new(-pw / 2.0 + 3.0, py + pd / 2.0, z), Vec3::Y, 14, 1.5 * k, 3.0 * k, false);
    }
    gable_roof(&mut b, Vec3::new(0.0, py, 0.0), pw, pd, ph, 15.0 * k, 0.8, Surface::Slate, Surface::Plaster);
    // dormers along the roof
    for i in 0..7 {
        let x = -pw / 2.0 + pw * (i as f32 + 0.5) / 7.0;
        b.boxa(Surface::Plaster, Vec3::new(x - 1.4 * k, py - pd / 2.0 + 2.5 * k, ph), Vec3::new(x + 1.4 * k, py - pd / 2.0 + 5.0 * k, ph + 4.0 * k));
        b.boxa(Surface::Glass, Vec3::new(x - 0.8 * k, py - pd / 2.0 + 2.4 * k, ph + 0.6 * k), Vec3::new(x + 0.8 * k, py - pd / 2.0 + 2.6 * k, ph + 3.2 * k));
        b.cone(Surface::Slate, Vec3::new(x, py - pd / 2.0 + 3.7 * k, ph + 4.0 * k), 2.2 * k, 2.8 * k, 4);
    }
    // slender towers at the palace's corners and the great tower at its middle
    for (x, y) in [(-pw / 2.0, py - pd / 2.0), (pw / 2.0, py - pd / 2.0), (-pw / 2.0, py + pd / 2.0), (pw / 2.0, py + pd / 2.0)] {
        round_tower(&mut b, Vec3::new(x, y, 0.0), 4.2 * k, 34.0 * k, 18.0 * k, true);
    }
    round_tower(&mut b, Vec3::new(0.0, py + 2.0 * k, 0.0), 8.0 * k, 52.0 * k, 26.0 * k, true);
    for x in [-pw * 0.27, pw * 0.27] {
        round_tower(&mut b, Vec3::new(x, py - pd / 2.0 - 1.0, 0.0), 3.0 * k, 28.0 * k, 12.0 * k, true);
    }
    // a chapel wing and a hall in the court
    b.boxa(Surface::Stone, Vec3::new(-half + 8.0 * k, -half + 10.0 * k, 0.0), Vec3::new(-half + 30.0 * k, -half + 26.0 * k, 11.0 * k));
    gable_roof(&mut b, Vec3::new(-half + 19.0 * k, -half + 18.0 * k, 0.0), 22.0 * k, 16.0 * k, 11.0 * k, 9.0 * k, 0.6, Surface::Slate, Surface::Stone);
    b.boxa(Surface::Plaster, Vec3::new(half - 34.0 * k, -half + 10.0 * k, 0.0), Vec3::new(half - 8.0 * k, -half + 24.0 * k, 9.0 * k));
    gable_roof(&mut b, Vec3::new(half - 21.0 * k, -half + 17.0 * k, 0.0), 26.0 * k, 14.0 * k, 9.0 * k, 7.0 * k, 0.6, Surface::Terracotta, Surface::Plaster);
    b.finish()
}

/// One run of town wall from `a` to `c` (z = 0 at both ends; the caller levels it): stone, a walkway's
/// battlements on the outer side (`out` is the outside's side, +1 or -1 of the run's left).
pub fn wall_run(a: Vec3, c: Vec3, h: f32, out: f32) -> Building {
    let mut b = Builder::new();
    let dir = (c - a).normalize();
    let len = (c - a).length();
    let rot = Quat::from_rotation_z(dir.y.atan2(dir.x));
    let left = Vec3::new(-dir.y, dir.x, 0.0) * out;
    // the wall goes down below the ground at both ends a little (the ground isn't flat)
    b.boxr(Surface::Stone, (a + c) * 0.5 + Vec3::Z * (h / 2.0 - 2.0), Vec3::new(len + 0.4, 2.8, h + 4.0), rot);
    battlements(&mut b, a + left * 1.1 + Vec3::Z * h, c + left * 1.1 + Vec3::Z * h, 0.6);
    b.finish()
}

/// A wall tower: round, under a spire.
pub fn wall_tower(seed: u64, h: f32) -> Building {
    let mut s = seed | 1;
    let mut b = Builder::new();
    let r = 4.2 + rnd(&mut s) * 0.8;
    b.cyl(Surface::Stone, Vec3::new(0.0, 0.0, -3.0), r, 3.0, 18, false);
    round_tower(&mut b, Vec3::ZERO, r, h + 4.0 + rnd(&mut s) * 3.0, 8.0 + rnd(&mut s) * 4.0, true);
    b.finish()
}

/// A temple of the light with its bell tower: a stone nave under a steep slate roof, tall arched windows, a round
/// apse, the tower at the front (-Y) with a pyramid spire.
pub fn temple(seed: u64, size: f32) -> Building {
    let mut s = seed | 1;
    let mut b = Builder::new();
    let k = size;
    let (w, d, h) = (12.0 * k, 30.0 * k, 12.0 * k);
    b.boxa(Surface::Stone, Vec3::new(-w / 2.0, 0.0, -1.5), Vec3::new(w / 2.0, d, h));
    gable_roof(&mut b, Vec3::new(0.0, d / 2.0, 0.0), d, w, h, 8.0 * k, 0.7, Surface::Slate, Surface::Stone);
    // turn the roof: it was built along x; the nave runs along y, so build it again rotated
    let roof = b.parts.iter().position(|(sf, _)| *sf == Surface::Slate).unwrap();
    {
        let m = &mut b.parts[roof].1;
        for v in m.vertices.iter_mut() {
            let p = Vec3::from(v.pos) - Vec3::new(0.0, d / 2.0, 0.0);
            let q = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2) * p + Vec3::new(0.0, d / 2.0, 0.0);
            v.pos = q.into();
            v.normal = (Quat::from_rotation_z(std::f32::consts::FRAC_PI_2) * Vec3::from(v.normal)).into();
        }
    }
    // the gable triangles were added to Stone after the box: turn those too
    {
        let stone = b.parts.iter().position(|(sf, _)| *sf == Surface::Stone).unwrap();
        let m = &mut b.parts[stone].1;
        let n = m.vertices.len();
        for v in m.vertices[n - 6..].iter_mut() {
            let p = Vec3::from(v.pos) - Vec3::new(0.0, d / 2.0, 0.0);
            v.pos = (Quat::from_rotation_z(std::f32::consts::FRAC_PI_2) * p + Vec3::new(0.0, d / 2.0, 0.0)).into();
            v.normal = (Quat::from_rotation_z(std::f32::consts::FRAC_PI_2) * Vec3::from(v.normal)).into();
        }
    }
    for side in [-1.0f32, 1.0] {
        window_row(&mut b, Vec3::new(side * w / 2.0, 4.0 * k, 3.0 * k), Vec3::new(side * w / 2.0, d - 3.0 * k, 3.0 * k), Vec3::X * side, 5, 1.6 * k, 5.5 * k, true);
        // buttresses
        for i in 0..6 {
            let y = 2.0 * k + i as f32 * (d - 4.0 * k) / 5.0;
            b.boxa(Surface::Stone, Vec3::new(side * w / 2.0 - 0.8, y - 0.6, 0.0), Vec3::new(side * (w / 2.0 + 1.4), y + 0.6, h * 0.75));
        }
    }
    b.cyl(Surface::Stone, Vec3::new(0.0, d, 0.0), w * 0.45, h * 0.85, 16, false);
    b.cone(Surface::Slate, Vec3::new(0.0, d, h * 0.85), w * 0.5, 5.0 * k, 16);
    let th = 28.0 * k + rnd(&mut s) * 6.0;
    square_tower(&mut b, Vec3::new(0.0, -3.5 * k, 0.0), 8.0 * k, th, 14.0 * k);
    b.boxa(Surface::Door, Vec3::new(-1.4 * k, -7.6 * k, 0.0), Vec3::new(1.4 * k, -7.4 * k, 4.2 * k));
    b.finish()
}

/// A windmill: a tapering white tower, a dark wooden cap, four lattice sails.
pub fn windmill(seed: u64) -> Building {
    let mut s = seed | 1;
    let mut b = Builder::new();
    let h = 13.0 + rnd(&mut s) * 3.0;
    let steps = 6;
    for i in 0..steps {
        let f = i as f32 / steps as f32;
        let r = 4.2 - f * 1.4;
        b.cyl(Surface::Plaster, Vec3::new(0.0, 0.0, h * f), r, h / steps as f32 + 0.05, 16, i == steps - 1);
    }
    b.cyl(Surface::Stone, Vec3::new(0.0, 0.0, -1.0), 4.4, 2.0, 16, false);
    b.cone(Surface::Timber, Vec3::new(0.0, 0.0, h), 3.3, 3.2, 12);
    b.boxa(Surface::Door, Vec3::new(-0.7, -4.3, 0.0), Vec3::new(0.7, -4.0, 2.2));
    for z in [5.0f32, 9.0] {
        b.boxa(Surface::Frame, Vec3::new(-0.6, -3.9 + z * 0.1, z), Vec3::new(0.6, -3.6 + z * 0.1, z + 1.2));
    }
    // the sails turn on an axle out of the cap's front
    let hub = Vec3::new(0.0, -3.4, h + 1.2);
    b.boxa(Surface::Timber, hub + Vec3::new(-0.3, -0.6, -0.3), hub + Vec3::new(0.3, 1.2, 0.3));
    let turn = rnd(&mut s) * 1.5;
    for i in 0..4 {
        let a = turn + i as f32 * std::f32::consts::FRAC_PI_2;
        let dir = Vec3::new(a.cos(), 0.0, a.sin());
        let rot = Quat::from_rotation_y(-a);
        // the stock and the lattice
        b.boxr(Surface::Timber, hub + dir * 5.6 + Vec3::new(0.0, -0.7, 0.0), Vec3::new(11.0, 0.25, 0.3), rot);
        let side = Vec3::new(-dir.z, 0.0, dir.x);
        b.boxr(Surface::Frame, hub + dir * 6.5 + side * 0.9 + Vec3::new(0.0, -0.75, 0.0), Vec3::new(8.5, 0.12, 1.6), rot);
    }
    b.finish()
}

/// A stone bridge `len` long (along x) and `width` across, its deck `deck` above z = 0 at the middle: round
/// arches on piers, parapets, the deck sloping down at both ends to z = 0.
pub fn stone_bridge(len: f32, width: f32, deck: f32) -> Building {
    let mut b = Builder::new();
    let arches = ((len / 14.0).round() as i32).max(1);
    let span = len / arches as f32;
    let hw = width / 2.0;
    let ramp = deck * 3.5;
    // the deck over the arches
    b.boxa(Surface::Stone, Vec3::new(-len / 2.0, -hw, deck - 1.2), Vec3::new(len / 2.0, hw, deck));
    for k in 0..=arches {
        let x = -len / 2.0 + k as f32 * span;
        b.boxa(Surface::Stone, Vec3::new(x - 1.4, -hw, -6.0), Vec3::new(x + 1.4, hw, deck - 1.0));
        // cutwaters on the piers
        if k > 0 && k < arches {
            b.boxr(Surface::Stone, Vec3::new(x, -hw - 0.6, -1.0), Vec3::new(2.0, 2.0, 6.0), Quat::from_rotation_z(std::f32::consts::FRAC_PI_4));
            b.boxr(Surface::Stone, Vec3::new(x, hw + 0.6, -1.0), Vec3::new(2.0, 2.0, 6.0), Quat::from_rotation_z(std::f32::consts::FRAC_PI_4));
        }
    }
    // each arch's spandrels: stone filled in slices over a half circle
    let r = span / 2.0 - 1.4;
    let spring = (deck - 1.2 - r).max(0.5);
    for k in 0..arches {
        let mid = -len / 2.0 + (k as f32 + 0.5) * span;
        let slices = 10;
        for s in 0..slices {
            let x0 = -r + 2.0 * r * s as f32 / slices as f32;
            let x1 = -r + 2.0 * r * (s + 1) as f32 / slices as f32;
            let xm = (x0 + x1) / 2.0;
            let z = spring + (r * r - xm * xm).max(0.0).sqrt();
            if z < deck - 1.2 {
                b.boxa(Surface::Stone, Vec3::new(mid + x0, -hw, z), Vec3::new(mid + x1, hw, deck - 1.1));
            }
        }
    }
    // parapets
    for side in [-1.0f32, 1.0] {
        b.boxa(Surface::Stone, Vec3::new(-len / 2.0, side * hw - 0.35, deck), Vec3::new(len / 2.0, side * hw + 0.35, deck + 1.0));
    }
    // ramps down at both ends
    for end in [-1.0f32, 1.0] {
        let slope = (ramp * ramp + deck * deck).sqrt();
        let ang = (deck / ramp).atan();
        let c = Vec3::new(end * (len / 2.0 + ramp / 2.0), 0.0, deck / 2.0 - 0.5);
        b.boxr(Surface::Stone, c, Vec3::new(slope, width, 1.4), Quat::from_rotation_y(end * ang));
        for side in [-1.0f32, 1.0] {
            b.boxr(Surface::Stone, c + Vec3::new(0.0, side * hw, 0.9), Vec3::new(slope, 0.7, 1.0), Quat::from_rotation_y(end * ang));
        }
    }
    b.finish()
}

/// An anime pine: stacked drooping tiers on a thin trunk (`h` metres tall), for the pine woods and the far north.
pub fn pine(seed: u64, h: f32) -> (MeshData, MeshData) {
    let mut s = seed | 1;
    let mut crown = MeshData::default();
    let tiers = 5 + (rnd(&mut s) * 2.0) as u32;
    let segs = 9u32;
    for t in 0..tiers {
        let f = t as f32 / tiers as f32;
        let z0 = h * (0.18 + f * 0.70);
        let r = h * 0.26 * (1.0 - f * 0.8) * (0.9 + rnd(&mut s) * 0.2);
        let tip = z0 + h * 0.26;
        let base = crown.vertices.len() as u32;
        crown.vertices.push(Vertex { pos: [0.0, 0.0, tip], normal: [0.0, 0.0, 1.0], uv: [0.5, 0.0] });
        let twist = rnd(&mut s);
        for k in 0..=segs {
            let a = (k as f32 + twist) / segs as f32 * std::f32::consts::TAU;
            let rr = r * (0.85 + 0.3 * ((k * 7 + t) % 3) as f32 / 2.0);
            let p = Vec3::new(a.cos() * rr, a.sin() * rr, z0 - r * 0.25);
            let n = Vec3::new(a.cos(), a.sin(), 0.7).normalize();
            crown.vertices.push(Vertex { pos: p.into(), normal: n.into(), uv: [k as f32 / segs as f32, 1.0] });
        }
        for k in 0..segs {
            crown.indices.extend([base, base + 1 + k, base + 2 + k]);
        }
        // the tier's underside, darker by facing down
        let under = crown.vertices.len() as u32;
        crown.vertices.push(Vertex { pos: [0.0, 0.0, z0 - r * 0.05], normal: [0.0, 0.0, -1.0], uv: [0.5, 0.5] });
        for k in 0..=segs {
            let a = (k as f32 + twist) / segs as f32 * std::f32::consts::TAU;
            let rr = r * (0.85 + 0.3 * ((k * 7 + t) % 3) as f32 / 2.0);
            crown.vertices.push(Vertex { pos: [a.cos() * rr, a.sin() * rr, z0 - r * 0.25], normal: [0.0, 0.0, -1.0], uv: [0.5, 0.5] });
        }
        for k in 0..segs {
            crown.indices.extend([under, under + 2 + k, under + 1 + k]);
        }
    }
    let mut trunk = MeshData::default();
    let r = h * 0.025;
    for k in 0..=6u32 {
        let a = k as f32 / 6.0 * std::f32::consts::TAU;
        let n = [a.cos(), a.sin(), 0.0];
        trunk.vertices.push(Vertex { pos: [a.cos() * r, a.sin() * r, -0.5], normal: n, uv: [0.0, 0.0] });
        trunk.vertices.push(Vertex { pos: [a.cos() * r * 0.4, a.sin() * r * 0.4, h * 0.5], normal: n, uv: [0.0, 1.0] });
    }
    for k in 0..6u32 {
        let i = k * 2;
        trunk.indices.extend([i, i + 2, i + 3, i, i + 3, i + 1]);
    }
    (crown, trunk)
}

/// A far tree's simple crown (seen from hundreds of feet off): a lumpy ball, flattened a little, and its trunk.
pub fn far_crown(seed: u64) -> MeshData {
    let mut s = seed | 1;
    let mut m = MeshData::default();
    let (rings, segs) = (6u32, 10u32);
    let bumps: Vec<f32> = (0..(rings + 1) * (segs + 1)).map(|_| 0.85 + rnd(&mut s) * 0.3).collect();
    for i in 0..=rings {
        let th = i as f32 / rings as f32 * std::f32::consts::PI;
        for k in 0..=segs {
            let ph = k as f32 / segs as f32 * std::f32::consts::TAU;
            let n = Vec3::new(th.sin() * ph.cos(), th.sin() * ph.sin(), th.cos());
            let r = if k == segs { bumps[(i * (segs + 1)) as usize] } else { bumps[(i * (segs + 1) + k) as usize] };
            let p = Vec3::new(n.x * r, n.y * r, n.z * r * 0.85 + 0.85);
            m.vertices.push(Vertex { pos: p.into(), normal: n.into(), uv: [0.5, 0.5] });
        }
    }
    for i in 0..rings {
        for k in 0..segs {
            let a = i * (segs + 1) + k;
            let c = a + segs + 1;
            m.indices.extend([a, c, a + 1, a + 1, c, c + 1]);
        }
    }
    m
}

/// A country cottage as an anime village has them: a stone foot, whitewashed walls in a dark timber frame, a steep roof
/// with its ridge and bargeboards (some with a dormer or a cross gable), windows lit warm between painted shutters with
/// a box of flowers under them, a hooded door, a stone chimney, and what stands about a home: a stack of firewood, a
/// barrel, a bench, a lean-to. Fronts on -y, its middle at the origin.
pub fn cottage(seed: u64) -> Building {
    let mut s = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut b = Builder::new();
    let (w, d, h) = (8.4 + rnd(&mut s) * 3.4, 6.0 + rnd(&mut s) * 1.4, 3.2 + rnd(&mut s) * 0.5);
    let foot = 0.5 + rnd(&mut s) * 0.5;
    // (some have the whole wall of stone up to the sills, some brick)
    let base = if rnd(&mut s) < 0.75 { Surface::Stone } else { Surface::Brick };
    let (hw, hd) = (w / 2.0, d / 2.0);
    b.boxa(base, Vec3::new(-hw - 0.05, -hd - 0.05, -1.2), Vec3::new(hw + 0.05, hd + 0.05, foot));
    b.boxa(Surface::Plaster, Vec3::new(-hw, -hd, foot - 0.02), Vec3::new(hw, hd, h));
    let roof = match (rnd(&mut s) * 10.0) as u32 { 0..=5 => Surface::Terracotta, 6..=8 => Surface::Slate, _ => Surface::Timber };
    let (rise, over) = (d * (0.62 + rnd(&mut s) * 0.14), 0.55);
    gable_roof(&mut b, Vec3::ZERO, w, d, h, rise, over, roof, Surface::Plaster);
    // where the roof's upper face is, so far from the ridge
    let top = |y: f32| h + rise * (1.0 - y.abs() / (hd + over)) + 0.22;
    b.boxa(roof, Vec3::new(-hw - over, -0.18, h + rise + 0.02), Vec3::new(hw + over, 0.18, h + rise + 0.30));
    let t = Surface::Timber;
    let beam = |b: &mut Builder, p: Vec3, q: Vec3, thick: f32| {
        let v = q - p;
        b.boxr(t, (p + q) * 0.5, Vec3::new(thick, thick, v.length()), Quat::from_rotation_arc(Vec3::Z, v.normalize_or(Vec3::Z)));
    };
    // the frame: sills and heads along the walls, posts, a brace in each end bay
    let n = (w / 2.0).round() as i32;
    for side in [-1.0f32, 1.0] {
        let y = side * (hd + 0.02);
        for z in [foot + 0.08, h - 0.12] {
            b.boxa(t, Vec3::new(-hw - 0.08, y - 0.07, z - 0.12), Vec3::new(hw + 0.08, y + 0.07, z + 0.12));
        }
        for k in 0..=n {
            let x = -hw + w * k as f32 / n as f32;
            b.boxa(t, Vec3::new(x - 0.10, y - 0.06, foot), Vec3::new(x + 0.10, y + 0.06, h));
        }
        let bay = w / n as f32;
        for q in [-1.0f32, 1.0] {
            beam(&mut b, Vec3::new(q * (hw - 0.1), y, foot + 0.2), Vec3::new(q * (hw - bay + 0.1), y, h - 0.2), 0.12);
        }
        // the ends: a tie beam, a king post and struts up into the gable, bargeboards under the roof's edge
        let x = side * (hw + 0.02);
        for z in [foot + 0.08, h - 0.05] {
            b.boxa(t, Vec3::new(x - 0.07, -hd - 0.05, z - 0.12), Vec3::new(x + 0.07, hd + 0.05, z + 0.12));
        }
        for y in [-hd, 0.0, hd] {
            b.boxa(t, Vec3::new(x - 0.06, y - 0.10, foot), Vec3::new(x + 0.06, y + 0.10, h));
        }
        beam(&mut b, Vec3::new(x, 0.0, h), Vec3::new(x, 0.0, h + rise * 0.84), 0.17);
        for q in [-1.0f32, 1.0] {
            beam(&mut b, Vec3::new(x, q * hd * 0.56, h), Vec3::new(x, 0.0, h + rise * 0.44), 0.13);
            let e = side * (hw + over + 0.03);
            let foot = Vec3::new(e, q * (hd + over), h - 0.02);
            let head = Vec3::new(e, 0.0, h + rise);
            let v = head - foot;
            b.boxr(t, (foot + head) * 0.5, Vec3::new(0.10, 0.34, v.length()), Quat::from_rotation_x(-(v.y.atan2(v.z))));
        }
        // a small window in each gable, over the tie beam
        b.boxr(Surface::Frame, Vec3::new(x + side * 0.03, 0.62, h + 0.72), Vec3::new(0.12, 0.70, 0.90), Quat::IDENTITY);
        b.boxr(Surface::LitGlass, Vec3::new(x + side * 0.07, 0.62, h + 0.72), Vec3::new(0.12, 0.52, 0.72), Quat::IDENTITY);
    }
    // the front: a door in one bay, windows in the others
    let door = 1 + (rnd(&mut s) * (n - 2).max(1) as f32) as i32;
    let face = -hd - 0.04;
    let window = |b: &mut Builder, x: f32, y: f32, z: f32, ww: f32, hh: f32, out: f32, flowers: bool| {
        let near = |a: f32, c: f32| (y + out * a, y + out * c);
        let mut slab = |sf: Surface, x0: f32, x1: f32, (a, c): (f32, f32), z0: f32, z1: f32| b.boxa(sf, Vec3::new(x0, a.min(c), z0), Vec3::new(x1, a.max(c), z1));
        slab(Surface::Frame, x - ww / 2.0 - 0.09, x + ww / 2.0 + 0.09, near(-0.05, 0.07), z - 0.09, z + hh + 0.09);
        slab(Surface::LitGlass, x - ww / 2.0, x + ww / 2.0, near(-0.05, 0.10), z, z + hh);
        for q in [-1.0f32, 1.0] {
            let c = x + q * (ww / 2.0 + 0.28);
            slab(Surface::Shutter, c - 0.18, c + 0.18, near(-0.05, 0.12), z - 0.05, z + hh + 0.05);
        }
        if flowers {
            slab(Surface::Timber, x - ww / 2.0 - 0.05, x + ww / 2.0 + 0.05, near(0.05, 0.34), z - 0.34, z - 0.12);
            for k in 0..4 {
                let c = x + (k as f32 - 1.5) * ww * 0.27;
                slab(if k % 2 == 0 { Surface::Awning } else { Surface::Shutter }, c - 0.10, c + 0.10, near(0.09, 0.30), z - 0.14, z + 0.05 + (k % 3) as f32 * 0.03);
            }
        }
    };
    for k in 0..n {
        let x = -hw + w * (k as f32 + 0.5) / n as f32;
        if k == door {
            continue;
        }
        let sill = foot.max(0.75) + 0.35;
        window(&mut b, x, face, sill, 0.78, 1.10, -1.0, k % 2 == door % 2 || k + 1 == door || k == door + 1);
        if k % 2 == 0 {
            window(&mut b, x, hd + 0.04, sill, 0.74, 1.0, 1.0, false);
        }
    }
    let x = -hw + w * (door as f32 + 0.5) / n as f32;
    b.boxa(Surface::Frame, Vec3::new(x - 0.66, face - 0.10, 0.0), Vec3::new(x + 0.66, face + 0.06, 2.34));
    b.boxa(Surface::Door, Vec3::new(x - 0.52, face - 0.15, 0.0), Vec3::new(x + 0.52, face, 2.2));
    b.boxa(Surface::Iron, Vec3::new(x + 0.32, face - 0.19, 1.0), Vec3::new(x + 0.40, face - 0.14, 1.12));
    for (k, z) in [(0, -0.05f32), (1, -0.25)] {
        b.boxa(Surface::Stone, Vec3::new(x - 0.8, face - 0.55 - 0.4 * k as f32, -0.9), Vec3::new(x + 0.8, face, z + 0.12));
    }
    // the hood over it on its two brackets, a lantern beside it
    b.boxr(roof, Vec3::new(x, face - 0.55, 2.62), Vec3::new(1.9, 1.25, 0.11), Quat::from_rotation_x(0.38));
    for q in [-1.0f32, 1.0] {
        beam(&mut b, Vec3::new(x + q * 0.78, face, 1.95), Vec3::new(x + q * 0.78, face - 0.75, 2.45), 0.09);
    }
    b.boxa(Surface::LitGlass, Vec3::new(x + 0.86, face - 0.26, 1.72), Vec3::new(x + 1.02, face - 0.10, 1.96));
    b.boxa(Surface::Iron, Vec3::new(x + 0.83, face - 0.29, 1.96), Vec3::new(x + 1.05, face - 0.04, 2.02));
    // up in the roof: a dormer or two, or one cross gable, or nothing
    let up = rnd(&mut s);
    let gable = |b: &mut Builder, x: f32, ww: f32, wall: f32, tall: f32| {
        // from `wall` (its front, y) back into the roof
        let (z0, z1) = (h - 0.1, h + tall);
        b.boxa(Surface::Plaster, Vec3::new(x - ww / 2.0, wall, z0), Vec3::new(x + ww / 2.0, 0.0, z1));
        let r = ww * 0.62;
        let half = ww / 2.0 + 0.25;
        let ang = r.atan2(half);
        for q in [-1.0f32, 1.0] {
            b.boxr(roof, Vec3::new(x + q * half / 2.0, wall / 2.0 - 0.15, z1 + r / 2.0), Vec3::new((half * half + r * r).sqrt() + 0.08, -wall + 0.3, 0.16), Quat::from_rotation_y(q * ang));
        }
        let up = r * (ww / 2.0) / half;
        b.tri(Surface::Plaster, Vec3::new(x + ww / 2.0, wall, z1), Vec3::new(x - ww / 2.0, wall, z1), Vec3::new(x, wall, z1 + up), -Vec3::Y);
        for q in [-1.0f32, 1.0] {
            b.boxa(t, Vec3::new(x + q * ww / 2.0 - 0.07, wall - 0.05, z0), Vec3::new(x + q * ww / 2.0 + 0.07, wall + 0.05, z1));
        }
        b.boxa(t, Vec3::new(x - ww / 2.0 - 0.05, wall - 0.05, z1 - 0.08), Vec3::new(x + ww / 2.0 + 0.05, wall + 0.05, z1 + 0.06));
    };
    if up < 0.45 {
        let two = w > 10.0;
        for q in if two { vec![-0.25f32, 0.25] } else { vec![0.0] } {
            gable(&mut b, q * w, 1.5, -hd * 0.92, 2.05);
            window(&mut b, q * w, -hd * 0.92 - 0.01, h + 1.02, 0.62, 0.82, -1.0, false);
        }
    } else if up < 0.75 {
        let q = if door * 2 < n { 0.24 } else { -0.24 };
        gable(&mut b, q * w, 2.9, -hd - 0.42, 1.0);
        b.boxa(Surface::Plaster, Vec3::new(q * w - 1.45, -hd - 0.42, h - 0.12), Vec3::new(q * w + 1.45, -hd, h + 0.05));
        for e in [-1.25f32, 1.25] {
            beam(&mut b, Vec3::new(q * w + e, -hd, h - 0.75), Vec3::new(q * w + e, -hd - 0.40, h - 0.1), 0.13);
        }
        window(&mut b, q * w, -hd - 0.43, h + 0.30, 0.9, 0.95, -1.0, true);
    }
    // the chimney, up through the roof by one end or built onto it
    let end = if rnd(&mut s) < 0.5 { -1.0f32 } else { 1.0 };
    let stone = if base == Surface::Brick { Surface::Brick } else { Surface::Stone };
    if rnd(&mut s) < 0.5 {
        let x = end * (hw + 0.38);
        b.boxa(stone, Vec3::new(x - 0.42, -1.0, -1.0), Vec3::new(x + 0.42, 0.55, h * 0.75));
        b.boxa(stone, Vec3::new(x - 0.36, -0.72, h * 0.75), Vec3::new(x + 0.36, 0.28, h + rise + 0.95));
        b.boxa(stone, Vec3::new(x - 0.45, -0.82, h + rise + 0.75), Vec3::new(x + 0.45, 0.38, h + rise + 0.98));
        for k in 0..2 {
            b.cyl(Surface::Terracotta, Vec3::new(x, -0.45 + k as f32 * 0.46, h + rise + 0.95), 0.14, 0.42, 8, false);
        }
    } else {
        let (x, y) = (end * (hw - 1.5), hd * 0.35);
        b.boxa(stone, Vec3::new(x - 0.45, y - 0.4, h), Vec3::new(x + 0.45, y + 0.4, top(0.0) + 0.75));
        b.boxa(stone, Vec3::new(x - 0.54, y - 0.49, top(0.0) + 0.55), Vec3::new(x + 0.54, y + 0.49, top(0.0) + 0.78));
        b.cyl(Surface::Terracotta, Vec3::new(x, y, top(0.0) + 0.75), 0.16, 0.42, 8, false);
    }
    // a lean-to against the other end, open in front, the firewood stacked in it
    let side = -end;
    if rnd(&mut s) < 0.55 {
        let (x0, deep) = (side * hw, 2.3);
        let rot = Quat::from_rotation_y(side * 0.42);
        b.boxr(roof, Vec3::new(x0 + side * (deep / 2.0 + 0.1), 0.2, 2.25), Vec3::new(deep + 0.75, d * 0.72, 0.13), rot);
        for y in [-d * 0.28, d * 0.40] {
            b.boxa(t, Vec3::new(x0 + side * deep - 0.09, y - 0.09, -0.8), Vec3::new(x0 + side * deep + 0.09, y + 0.09, 1.85));
        }
        for row in 0..4 {
            for k in 0..5 {
                let y = -d * 0.14 + k as f32 * 0.29 + (row % 2) as f32 * 0.14;
                b.boxr(t, Vec3::new(x0 + side * 0.75, y, 0.14 + row as f32 * 0.25), Vec3::new(0.95, 0.23, 0.23), Quat::from_rotation_x(0.4 + k as f32));
            }
        }
    }
    // by the door: a bench under a window, a barrel at the corner
    if rnd(&mut s) < 0.6 {
        let x = -hw + w * ((if door > n / 2 { 0 } else { n - 1 }) as f32 + 0.5) / n as f32;
        b.boxa(t, Vec3::new(x - 0.75, face - 0.75, 0.40), Vec3::new(x + 0.75, face - 0.38, 0.48));
        for e in [-0.6f32, 0.6] {
            b.boxa(t, Vec3::new(x + e - 0.05, face - 0.70, -0.3), Vec3::new(x + e + 0.05, face - 0.43, 0.40));
        }
    }
    for k in 0..(rnd(&mut s) * 2.9) as i32 {
        b.cyl(t, Vec3::new(end * (hw - 0.35 - k as f32 * 0.72), face - 0.42, -0.2), 0.30, 1.05 - k as f32 * 0.12, 9, true);
    }
    b.finish()
}

/// A town fountain: a round stone basin with a broad rim, a pedestal and an upper bowl, a statue's column on top
/// (the water is the caller's: a disc at `fountain_water` height).
pub fn fountain(size: f32) -> Building {
    let mut b = Builder::new();
    let k = size;
    b.cyl(Surface::Stone, Vec3::new(0.0, 0.0, -0.5), 5.0 * k, 1.3 * k, 32, false);
    b.cyl(Surface::Stone, Vec3::new(0.0, 0.0, 0.7 * k), 5.3 * k, 0.25 * k, 32, false);
    b.cyl(Surface::Frame, Vec3::new(0.0, 0.0, 0.92 * k), 5.3 * k, 0.05, 32, true);
    b.cyl(Surface::Stone, Vec3::new(0.0, 0.0, 0.0), 1.1 * k, 2.6 * k, 16, false);
    b.cyl(Surface::Stone, Vec3::new(0.0, 0.0, 2.6 * k), 2.4 * k, 0.4 * k, 24, true);
    b.cyl(Surface::Stone, Vec3::new(0.0, 0.0, 3.0 * k), 0.55 * k, 2.2 * k, 12, false);
    b.cyl(Surface::Stone, Vec3::new(0.0, 0.0, 5.2 * k), 0.9 * k, 0.35 * k, 16, true);
    b.cone(Surface::Stone, Vec3::new(0.0, 0.0, 5.55 * k), 0.7 * k, 1.6 * k, 12);
    b.finish()
}

// ------------------------------------------------------------------------------------------------ town houses
// for the islands (Kaelthos) and the demon lands (Mordessa)

/// Another builder's parts turned by `rot` and moved by `off`, added into `b`.
fn merge_turned(b: &mut Builder, from: Builder, rot: Quat, off: Vec3) {
    for (sf, m) in from.finish().parts {
        let dst = b.mesh(sf);
        let base = dst.vertices.len() as u32;
        dst.vertices.extend(m.vertices.into_iter().map(|mut v| {
            v.pos = (rot * Vec3::from(v.pos) + off).into();
            v.normal = (rot * Vec3::from(v.normal)).into();
            v
        }));
        dst.indices.extend(m.indices.into_iter().map(|i| i + base));
    }
}

/// Tall louvred openings: dark glass between a pair of painted shutters folded back against the wall, from `a` to
/// `c` (the wall face at the sill's height), facing `out`.
fn shuttered_row(b: &mut Builder, a: Vec3, c: Vec3, out: Vec3, n: u32, w: f32, h: f32) {
    let dir = (c - a).normalize();
    let len = (c - a).length();
    let rot = Quat::from_rotation_z(dir.y.atan2(dir.x));
    for k in 0..n {
        let p = a + dir * (len * (k as f32 + 0.5) / n as f32) + out * 0.05 + Vec3::Z * (h / 2.0);
        b.boxr(Surface::Glass, p, Vec3::new(w, 0.14, h), rot);
        for side in [-1.0f32, 1.0] {
            b.boxr(Surface::Frame, p + dir * side * (w * 0.75 + 0.06) + out * 0.06, Vec3::new(w * 0.5, 0.08, h + 0.1), rot);
        }
        // a small sill and a head board
        b.boxr(Surface::Plaster, p - Vec3::Z * (h / 2.0 + 0.08) + out * 0.1, Vec3::new(w + 0.3, 0.24, 0.14), rot);
        b.boxr(Surface::Frame, p + Vec3::Z * (h / 2.0 + 0.12) + out * 0.08, Vec3::new(w + 0.4, 0.18, 0.2), rot);
    }
}

/// An island town house, `w` along the street (x) by `d` deep (+y), its front on y = 0: lime-washed walls on a
/// coral-stone footing, a shady veranda across the front on painted posts, tall shuttered openings, a steep thatch
/// hip roof with a wide overhang; taller ones carry a balcony over the veranda and some a lookout on the roof.
pub fn island_house(w: f32, d: f32, seed: u64) -> Building {
    let mut s = seed | 1;
    let mut b = Builder::new();
    let (w, d) = (w.clamp(6.0, 12.0), d.clamp(7.0, 12.0));
    let floors = 1 + (rnd(&mut s) * 1.8) as u32;
    let fh = 3.2;
    let lift = 0.7;
    let porch = 2.2;
    let h = lift + floors as f32 * fh;
    // the footing and the house behind its veranda
    b.boxa(Surface::Stone, Vec3::new(-w / 2.0, 0.0, -1.2), Vec3::new(w / 2.0, d, lift));
    b.boxa(Surface::Plaster, Vec3::new(-w / 2.0 + 0.1, porch, lift), Vec3::new(w / 2.0 - 0.1, d - 0.1, h));
    // the veranda's floor boards, its posts and rail, steps up in the middle
    b.boxa(Surface::Timber, Vec3::new(-w / 2.0, 0.0, lift - 0.05), Vec3::new(w / 2.0, porch, lift + 0.08));
    let posts = ((w / 2.4).round() as u32).max(2);
    for k in 0..=posts {
        let x = -w / 2.0 + 0.2 + k as f32 * (w - 0.4) / posts as f32;
        b.boxa(Surface::Frame, Vec3::new(x - 0.11, 0.1, lift), Vec3::new(x + 0.11, 0.32, lift + fh - 0.1));
    }
    for (x0, x1) in [(-w / 2.0 + 0.2, -0.9), (0.9, w / 2.0 - 0.2)] {
        b.boxa(Surface::Frame, Vec3::new(x0, 0.16, lift + 0.85), Vec3::new(x1, 0.26, lift + 0.95));
        b.boxa(Surface::Frame, Vec3::new(x0, 0.18, lift + 0.15), Vec3::new(x1, 0.24, lift + 0.25));
    }
    for k in 0..3 {
        let y = -0.35 * (k as f32 + 1.0);
        b.boxa(Surface::Stone, Vec3::new(-0.9, y, 0.0), Vec3::new(0.9, y + 0.36, lift - 0.24 * (k as f32 + 1.0) + 0.06));
    }
    // the door and the openings on each floor
    b.boxa(Surface::Door, Vec3::new(-0.6, porch - 0.08, lift), Vec3::new(0.6, porch + 0.02, lift + 2.3));
    b.boxa(Surface::Frame, Vec3::new(-0.8, porch - 0.1, lift + 2.3), Vec3::new(0.8, porch, lift + 2.5));
    let per = ((w - 2.0) / 2.6).floor().max(1.0) as u32;
    for f in 0..floors {
        let z = lift + f as f32 * fh + 0.8;
        if f == 0 {
            for side in [-1.0f32, 1.0] {
                let (x0, x1) = if side < 0.0 { (-w / 2.0 + 0.6, -1.0) } else { (1.0, w / 2.0 - 0.6) };
                shuttered_row(&mut b, Vec3::new(x0, porch - 0.02, z), Vec3::new(x1, porch - 0.02, z), -Vec3::Y, (per / 2).max(1), 0.9, 1.7);
            }
        } else {
            shuttered_row(&mut b, Vec3::new(-w / 2.0 + 0.6, porch - 0.02, z), Vec3::new(w / 2.0 - 0.6, porch - 0.02, z), -Vec3::Y, per, 0.9, 1.8);
        }
        for side in [-1.0f32, 1.0] {
            shuttered_row(&mut b, Vec3::new(side * (w / 2.0 - 0.08), porch + 1.0, z), Vec3::new(side * (w / 2.0 - 0.08), d - 1.0, z), Vec3::X * side, ((d - porch) / 3.2).max(1.0) as u32, 0.8, 1.6);
        }
    }
    if floors >= 2 {
        // the veranda's roof is the balcony's floor, with its own rail
        let z = lift + fh;
        b.boxa(Surface::Timber, Vec3::new(-w / 2.0, 0.0, z - 0.1), Vec3::new(w / 2.0, porch, z + 0.12));
        b.boxa(Surface::Frame, Vec3::new(-w / 2.0, 0.0, z + 0.9), Vec3::new(w / 2.0, 0.12, z + 1.0));
        let n = (w / 0.5) as u32;
        for k in 0..=n {
            let x = -w / 2.0 + 0.1 + k as f32 * (w - 0.2) / n as f32;
            b.boxa(Surface::Frame, Vec3::new(x - 0.04, 0.02, z + 0.12), Vec3::new(x + 0.04, 0.1, z + 0.9));
        }
        for x in [-w / 2.0 + 0.2, w / 2.0 - 0.2] {
            b.boxa(Surface::Frame, Vec3::new(x - 0.09, 0.1, z), Vec3::new(x + 0.09, 0.28, h - 0.1));
        }
    } else {
        // a lean-to thatch over the veranda
        let rise = 0.9;
        let slope = (porch * porch + rise * rise).sqrt() + 0.6;
        b.boxr(Surface::Terracotta, Vec3::new(0.0, porch / 2.0 - 0.2, lift + fh + rise / 2.0 - 0.05), Vec3::new(w + 0.6, slope, 0.3), Quat::from_rotation_x(rise.atan2(porch)));
    }
    // the steep thatch over the whole, wide enough to shade the front
    let rise = (w.min(d) * 0.55).clamp(2.6, 4.8);
    hip_roof(&mut b, Vec3::new(0.0, d / 2.0, 0.0), w, d, h, rise, 0.8, Surface::Terracotta);
    if floors >= 2 && rnd(&mut s) < 0.4 {
        // a small lookout on the ridge, open on four sides under its own little thatch
        let z = h + rise * 0.55;
        let c = Vec3::new(0.0, d / 2.0, 0.0);
        b.boxa(Surface::Timber, c + Vec3::new(-1.1, -1.1, z - 0.6), c + Vec3::new(1.1, 1.1, z));
        for (px, py) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            b.boxa(Surface::Frame, c + Vec3::new(px - 0.08, py - 0.08, z), c + Vec3::new(px + 0.08, py + 0.08, z + 1.8));
        }
        hip_roof(&mut b, c, 2.2, 2.2, z + 1.8, 1.3, 0.4, Surface::Terracotta);
    }
    b.finish()
}

/// A demon-land town house, `w` along the street (x) by `d` deep (+y), its front on y = 0: a dark basalt ground
/// floor, the upper storeys jettied out over the street in dark plaster, tall pointed windows in red frames, a
/// steep slate roof with a sharp gable to the street, iron spikes along the ridge and horned finials.
pub fn demon_house(w: f32, d: f32, seed: u64) -> Building {
    let mut s = seed | 1;
    let mut b = Builder::new();
    let (w, d) = (w.clamp(6.0, 12.0), d.clamp(7.0, 12.0));
    let floors = 2 + (rnd(&mut s) * 1.9) as u32;
    let fh = 3.3;
    let jet = 0.6;
    let h = floors as f32 * fh;
    // basalt ground floor, then the upper floors standing out over it
    b.boxa(Surface::Stone, Vec3::new(-w / 2.0, 0.0, -1.2), Vec3::new(w / 2.0, d, fh));
    b.boxa(Surface::Plaster, Vec3::new(-w / 2.0 - 0.15, -jet, fh), Vec3::new(w / 2.0 + 0.15, d, h));
    // the beams under the jetty and bands of dark timber at each floor
    let n = (w / 1.2) as u32;
    for k in 0..=n {
        let x = -w / 2.0 + 0.1 + k as f32 * (w - 0.2) / n as f32;
        b.boxa(Surface::Timber, Vec3::new(x - 0.12, -jet, fh - 0.3), Vec3::new(x + 0.12, 0.2, fh));
    }
    for f in 1..floors {
        let z = f as f32 * fh;
        b.boxa(Surface::Timber, Vec3::new(-w / 2.0 - 0.2, -jet - 0.06, z - 0.15), Vec3::new(w / 2.0 + 0.2, -jet + 0.02, z + 0.15));
    }
    // a pointed stone doorway with an iron-bound door, and a lamp of red glass beside it
    let dx = (rnd(&mut s) - 0.5) * (w - 3.0).max(0.0) * 0.6;
    b.boxa(Surface::Stone, Vec3::new(dx - 0.9, -0.2, 0.0), Vec3::new(dx + 0.9, 0.02, 2.6));
    for side in [-1.0f32, 1.0] {
        b.boxr(Surface::Stone, Vec3::new(dx + side * 0.35, -0.12, 2.85), Vec3::new(0.95, 0.28, 0.3), Quat::from_rotation_y(side * 0.75));
    }
    b.boxa(Surface::Door, Vec3::new(dx - 0.6, -0.26, 0.0), Vec3::new(dx + 0.6, -0.12, 2.3));
    b.boxa(Surface::Glass, Vec3::new(dx + 1.1, -0.5, 2.0), Vec3::new(dx + 1.4, -0.2, 2.5));
    // windows: narrow and pointed, red frames
    let per = ((w - 1.5) / 2.0).floor().max(1.0) as u32;
    for f in 0..floors {
        let (z, y) = if f == 0 { (1.0, -0.02) } else { (f as f32 * fh + 0.7, -jet - 0.02) };
        let m = if f == 0 { (per / 2).max(1) } else { per };
        let (x0, x1) = if f == 0 {
            if dx > 0.0 { (-w / 2.0 + 0.6, dx - 1.3) } else { (dx + 1.6, w / 2.0 - 0.6) }
        } else {
            (-w / 2.0 + 0.6, w / 2.0 - 0.6)
        };
        window_row(&mut b, Vec3::new(x0, y, z), Vec3::new(x1, y, z), -Vec3::Y, m, 0.7, if f == 0 { 1.4 } else { 1.9 }, true);
        if d > 8.0 && f > 0 {
            for side in [-1.0f32, 1.0] {
                window_row(&mut b, Vec3::new(side * (w / 2.0 + 0.17), 1.5, z), Vec3::new(side * (w / 2.0 + 0.17), d - 1.5, z), Vec3::X * side, 2, 0.6, 1.6, true);
            }
        }
    }
    // the steep main roof along the street and a sharp cross gable facing it
    let rise = d * 0.95;
    gable_roof(&mut b, Vec3::new(0.0, d / 2.0 - jet / 2.0, 0.0), w + 0.3, d + jet, h, rise, 0.35, Surface::Slate, Surface::Plaster);
    let gw = (w * 0.5).min(5.0);
    let mut cross = Builder::new();
    let glen = d * 0.55 + jet;
    gable_roof(&mut cross, Vec3::ZERO, glen, gw, 0.0, gw * 1.3, 0.3, Surface::Slate, Surface::Plaster);
    merge_turned(&mut b, cross, Quat::from_rotation_z(std::f32::consts::FRAC_PI_2), Vec3::new(0.0, -jet + glen / 2.0, h));
    // the cross gable's front wall up into its peak, with a round window
    b.tri(Surface::Plaster, Vec3::new(-gw / 2.0, -jet - 0.01, h), Vec3::new(gw / 2.0, -jet - 0.01, h), Vec3::new(0.0, -jet - 0.01, h + gw * 1.3), -Vec3::Y);
    b.boxr(Surface::Frame, Vec3::new(0.0, -jet - 0.03, h + gw * 0.45), Vec3::new(gw * 0.3, 0.1, gw * 0.3), Quat::from_rotation_y(std::f32::consts::FRAC_PI_4));
    b.boxr(Surface::Glass, Vec3::new(0.0, -jet - 0.08, h + gw * 0.45), Vec3::new(gw * 0.22, 0.1, gw * 0.22), Quat::from_rotation_y(std::f32::consts::FRAC_PI_4));
    // iron spikes along the ridge, a horned finial on each gable peak
    let spikes = (w / 1.4) as u32;
    for k in 0..=spikes {
        let x = -w / 2.0 + k as f32 * w / spikes as f32;
        b.cone(Surface::Door, Vec3::new(x, d / 2.0 - jet / 2.0, h + rise - 0.1), 0.12, 0.9, 5);
    }
    for top in [Vec3::new(0.0, -jet - 0.3, h + gw * 1.3), Vec3::new(-w / 2.0 - 0.2, d / 2.0 - jet / 2.0, h + rise), Vec3::new(w / 2.0 + 0.2, d / 2.0 - jet / 2.0, h + rise)] {
        for side in [-1.0f32, 1.0] {
            b.boxr(Surface::Door, top + Vec3::new(side * 0.35, 0.0, 0.5), Vec3::new(0.14, 0.14, 1.3), Quat::from_rotation_y(side * 0.45));
            b.boxr(Surface::Door, top + Vec3::new(side * 0.75, 0.0, 1.15), Vec3::new(0.1, 0.1, 0.6), Quat::from_rotation_y(-side * 0.25));
        }
    }
    // a tall chimney of basalt
    let cx = if dx > 0.0 { -w / 2.0 + 1.0 } else { w / 2.0 - 1.0 };
    b.boxa(Surface::Stone, Vec3::new(cx - 0.5, d - 2.0, h), Vec3::new(cx + 0.5, d - 1.0, h + rise * 0.9));
    b.finish()
}

/// An island temple, its front on y = 0, running back along +y: a coral-stone platform with wide steps, a white
/// colonnade all round a hall, two tiers of steep hipped roof over it all with a painted finial, and a slender open
/// bell tower beside the steps. `size` scales it (1: about 60 by 100 ft).
pub fn island_temple(seed: u64, size: f32) -> Building {
    let mut s = seed | 1;
    let mut b = Builder::new();
    let k = size;
    let (w, d) = (18.0 * k, 30.0 * k);
    let plat = 1.4 * k;
    let colh = 6.5 * k;
    b.boxa(Surface::Stone, Vec3::new(-w / 2.0 - 1.0, -1.0, -1.5), Vec3::new(w / 2.0 + 1.0, d + 1.0, plat));
    for i in 0..4 {
        let y = -1.0 - (i as f32 + 1.0) * 0.6;
        b.boxa(Surface::Stone, Vec3::new(-w * 0.3, y, -1.5), Vec3::new(w * 0.3, y + 0.62, plat - (i as f32 + 1.0) * plat / 4.5));
    }
    // the hall within, with its doors and shuttered openings
    let (hw, hd) = (w - 6.0 * k, d - 6.0 * k);
    b.boxa(Surface::Plaster, Vec3::new(-hw / 2.0, 3.0 * k, plat), Vec3::new(hw / 2.0, 3.0 * k + hd, plat + colh));
    b.boxa(Surface::Door, Vec3::new(-1.5 * k, 3.0 * k - 0.1, plat), Vec3::new(1.5 * k, 3.0 * k, plat + 4.0 * k));
    for side in [-1.0f32, 1.0] {
        shuttered_row(&mut b, Vec3::new(side * (hw / 2.0 + 0.02), 5.0 * k, plat + 1.6 * k), Vec3::new(side * (hw / 2.0 + 0.02), 3.0 * k + hd - 2.0 * k, plat + 1.6 * k), Vec3::X * side, 4, 1.2 * k, 2.8 * k);
    }
    // the colonnade
    let nx = 5;
    let ny = 8;
    for i in 0..=nx {
        for j in 0..=ny {
            if i != 0 && i != nx && j != 0 && j != ny {
                continue;
            }
            let p = Vec3::new(-w / 2.0 + i as f32 * w / nx as f32, j as f32 * d / ny as f32, plat);
            b.cyl(Surface::Plaster, p, 0.45 * k, colh, 10, false);
            b.boxa(Surface::Frame, p + Vec3::new(-0.7 * k, -0.7 * k, colh - 0.5 * k), p + Vec3::new(0.7 * k, 0.7 * k, colh));
            b.boxa(Surface::Stone, p + Vec3::new(-0.7 * k, -0.7 * k, 0.0), p + Vec3::new(0.7 * k, 0.7 * k, 0.4 * k));
        }
    }
    // a painted beam round the top of the colonnade
    let z = plat + colh;
    b.boxa(Surface::Frame, Vec3::new(-w / 2.0 - 0.5, -0.5, z), Vec3::new(w / 2.0 + 0.5, d + 0.5, z + 0.8 * k));
    // two tiers of roof, their ridges along y: build along x and turn
    let mut roof = Builder::new();
    hip_roof(&mut roof, Vec3::ZERO, d + 1.0, w + 1.0, 0.0, 5.0 * k, 1.6 * k, Surface::Terracotta);
    roof.boxa(Surface::Plaster, Vec3::new(-d * 0.32, -w * 0.28, 2.4 * k), Vec3::new(d * 0.32, w * 0.28, 5.6 * k));
    hip_roof(&mut roof, Vec3::ZERO, d * 0.64, w * 0.56, 5.6 * k, 6.0 * k, 1.2 * k, Surface::Terracotta);
    // the finials: a painted post at each end of the upper ridge
    let ridge = (d * 0.64 / 2.0 + 1.2 * k) - (w * 0.56 / 2.0 + 1.2 * k);
    for e in [-1.0f32, 1.0] {
        roof.boxa(Surface::Frame, Vec3::new(e * ridge - 0.3, -0.3, 11.0 * k), Vec3::new(e * ridge + 0.3, 0.3, 13.6 * k));
        roof.cone(Surface::Frame, Vec3::new(e * ridge, 0.0, 13.6 * k), 0.7, 1.4 * k, 8);
    }
    merge_turned(&mut b, roof, Quat::from_rotation_z(std::f32::consts::FRAC_PI_2), Vec3::new(0.0, d / 2.0, z + 0.8 * k));
    // the bell tower: four slim posts, a bell deck, a little hipped roof
    let bx = w / 2.0 + 5.0 * k * if rnd(&mut s) < 0.5 { 1.0 } else { -1.0 };
    let bc = Vec3::new(bx, 2.0 * k, 0.0);
    let th = 15.0 * k;
    b.boxa(Surface::Stone, bc + Vec3::new(-2.2 * k, -2.2 * k, -1.5), bc + Vec3::new(2.2 * k, 2.2 * k, 1.2 * k));
    for (px, py) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        b.boxa(Surface::Plaster, bc + Vec3::new(px * 1.6 * k - 0.35, py * 1.6 * k - 0.35, 1.2 * k), bc + Vec3::new(px * 1.6 * k + 0.35, py * 1.6 * k + 0.35, th));
    }
    for zz in [th * 0.45, th * 0.75] {
        b.boxa(Surface::Frame, bc + Vec3::new(-1.95 * k, -1.95 * k, zz), bc + Vec3::new(1.95 * k, 1.95 * k, zz + 0.4));
    }
    b.cyl(Surface::Door, bc + Vec3::Z * (th - 2.6 * k), 0.8 * k, 1.6 * k, 10, true);
    hip_roof(&mut b, bc, 3.6 * k, 3.6 * k, th, 3.2 * k, 0.6 * k, Surface::Terracotta);
    b.finish()
}

/// A demon-land temple, its front on y = 0, running back along +y: a tall nave of black basalt under a very steep
/// slate roof bristling with iron spikes, rows of thin pointed fins down its sides, a red rose window between two
/// sharp towers with horned spires at the front. `size` scales it (1: about 50 by 110 ft).
pub fn demon_temple(seed: u64, size: f32) -> Building {
    let mut s = seed | 1;
    let mut b = Builder::new();
    let k = size;
    let (w, d, h) = (14.0 * k, 32.0 * k, 15.0 * k);
    b.boxa(Surface::Stone, Vec3::new(-w / 2.0, 0.0, -1.5), Vec3::new(w / 2.0, d, h));
    let rise = 13.0 * k;
    let mut roof = Builder::new();
    gable_roof(&mut roof, Vec3::ZERO, d, w, 0.0, rise, 0.6, Surface::Slate, Surface::Stone);
    let n = (d / 2.2) as u32;
    for i in 0..=n {
        let x = -d / 2.0 + i as f32 * d / n as f32;
        roof.cone(Surface::Door, Vec3::new(x, 0.0, rise - 0.1), 0.18 * k, 1.8 * k, 5);
    }
    merge_turned(&mut b, roof, Quat::from_rotation_z(std::f32::consts::FRAC_PI_2), Vec3::new(0.0, d / 2.0, h));
    // the side fins, each ending in a spike, with tall pointed windows between
    for side in [-1.0f32, 1.0] {
        window_row(&mut b, Vec3::new(side * w / 2.0, 4.0 * k, 3.0 * k), Vec3::new(side * w / 2.0, d - 3.0 * k, 3.0 * k), Vec3::X * side, 6, 1.4 * k, 7.0 * k, true);
        for i in 0..7 {
            let y = 2.0 * k + i as f32 * (d - 4.0 * k) / 6.0;
            b.boxa(Surface::Stone, Vec3::new(side * w / 2.0 - 0.5, y - 0.45, 0.0), Vec3::new(side * (w / 2.0 + 2.2 * k), y + 0.45, h * 0.7));
            b.boxr(Surface::Stone, Vec3::new(side * (w / 2.0 + 1.0 * k), y, h * 0.7 + 2.0 * k), Vec3::new(2.4 * k, 0.9, 5.0 * k), Quat::from_rotation_y(-side * 0.35));
            b.cone(Surface::Door, Vec3::new(side * (w / 2.0 + 0.3 * k), y, h * 0.7 + 4.2 * k), 0.4 * k, 3.0 * k, 5);
        }
    }
    // the front: two towers, the doors, the rose window
    let th = 30.0 * k + rnd(&mut s) * 6.0 * k;
    for side in [-1.0f32, 1.0] {
        let c = Vec3::new(side * (w / 2.0 + 1.0 * k), 0.5 * k, 0.0);
        let tw = 6.0 * k;
        b.boxa(Surface::Stone, c + Vec3::new(-tw / 2.0, -tw / 2.0, -1.5), c + Vec3::new(tw / 2.0, tw / 2.0, th));
        window_row(&mut b, c + Vec3::new(-tw / 2.0 + 0.8, -tw / 2.0, th * 0.55), c + Vec3::new(tw / 2.0 - 0.8, -tw / 2.0, th * 0.55), -Vec3::Y, 1, 1.2 * k, 5.0 * k, true);
        b.cone(Surface::Slate, c + Vec3::Z * th, tw * 0.62, 16.0 * k, 4);
        // horns curving out from the spire's foot
        for hs in [-1.0f32, 1.0] {
            let at = c + Vec3::new(hs * tw * 0.5, 0.0, th + 1.0 * k);
            b.boxr(Surface::Door, at + Vec3::new(hs * 0.8 * k, 0.0, 1.4 * k), Vec3::new(0.5 * k, 0.5 * k, 3.4 * k), Quat::from_rotation_y(hs * 0.6));
            b.boxr(Surface::Door, at + Vec3::new(hs * 1.4 * k, 0.0, 3.6 * k), Vec3::new(0.35 * k, 0.35 * k, 2.0 * k), Quat::from_rotation_y(-hs * 0.2));
        }
    }
    b.boxa(Surface::Stone, Vec3::new(-3.0 * k, -0.6, 0.0), Vec3::new(3.0 * k, 0.02, 8.0 * k));
    for side in [-1.0f32, 1.0] {
        b.boxr(Surface::Stone, Vec3::new(side * 1.3 * k, -0.4, 8.8 * k), Vec3::new(3.6 * k, 0.6, 1.0 * k), Quat::from_rotation_y(side * 0.7));
    }
    b.boxa(Surface::Door, Vec3::new(-2.0 * k, -0.7, 0.0), Vec3::new(2.0 * k, -0.5, 6.8 * k));
    // the rose window: a red diamond in a stone ring, high on the front
    let rz = h + rise * 0.35;
    b.tri(Surface::Stone, Vec3::new(-w / 2.0, -0.02, h), Vec3::new(w / 2.0, -0.02, h), Vec3::new(0.0, -0.02, h + rise), -Vec3::Y);
    b.boxr(Surface::Frame, Vec3::new(0.0, -0.1, rz), Vec3::new(4.2 * k, 0.2, 4.2 * k), Quat::from_rotation_y(std::f32::consts::FRAC_PI_4));
    b.boxr(Surface::Glass, Vec3::new(0.0, -0.2, rz), Vec3::new(3.4 * k, 0.2, 3.4 * k), Quat::from_rotation_y(std::f32::consts::FRAC_PI_4));
    b.finish()
}

/// A finished building's parts turned by `rot` and moved by `off`, added into `b`.
fn merge_building(b: &mut Builder, from: &Building, rot: Quat, off: Vec3) {
    for (sf, m) in &from.parts {
        let dst = b.mesh(*sf);
        let base = dst.vertices.len() as u32;
        dst.vertices.extend(m.vertices.iter().map(|v| {
            let mut v = *v;
            v.pos = (rot * Vec3::from(v.pos) + off).into();
            v.normal = (rot * Vec3::from(v.normal)).into();
            v
        }));
        dst.indices.extend(m.indices.iter().map(|i| i + base));
    }
}

/// A flat-topped white bastion: a pointed (arrowhead) platform jutting out from a fort's corner, its tip at
/// `c + out * r`, with a parapet round its top and a small round sentry box on the point.
fn bastion(b: &mut Builder, c: Vec3, out: Vec3, r: f32, h: f32) {
    let side = Vec3::new(-out.y, out.x, 0.0);
    let pts = [c - side * r * 0.75, c + out * r * 0.5 - side * r * 0.75, c + out * r, c + out * r * 0.5 + side * r * 0.75, c + side * r * 0.75];
    // the body: boxes along the arrowhead's faces, plus its core
    b.boxa(Surface::Stone, c + Vec3::new(-r * 0.75, -r * 0.75, -1.5), c + Vec3::new(r * 0.75, r * 0.75, h));
    for i in 0..4 {
        let (p, q) = (pts[i], pts[i + 1]);
        let dir = (q - p).normalize();
        let len = (q - p).length();
        let rot = Quat::from_rotation_z(dir.y.atan2(dir.x));
        let inward = Vec3::new(dir.y, -dir.x, 0.0) * -1.0;
        b.boxr(Surface::Plaster, (p + q) * 0.5 + inward * (r * 0.3) + Vec3::Z * ((h - 1.5) / 2.0), Vec3::new(len + 0.6, r * 0.6, h + 1.5), rot);
        parapet(b, p + Vec3::Z * h, q + Vec3::Z * h, 1.1, false);
    }
    b.boxr(Surface::Plaster, c + out * (r * 0.62) + Vec3::Z * ((h - 1.5) / 2.0), Vec3::new(r * 0.9, r * 0.9, h + 1.5), Quat::from_rotation_z(out.y.atan2(out.x) + std::f32::consts::FRAC_PI_4));
    let tip = c + out * (r - 1.0);
    b.cyl(Surface::Plaster, tip + Vec3::Z * h, 1.1, 2.4, 10, false);
    b.cone(Surface::Frame, tip + Vec3::Z * (h + 2.4), 1.4, 1.6, 10);
    b.boxa(Surface::Glass, tip + Vec3::new(-0.3, -1.15, h + 1.0), tip + Vec3::new(0.3, 1.15, h + 1.8));
}

/// An island fortress, its gate on -Y: low thick white walls with pointed bastions at the corners, a gate with a
/// turquoise-roofed belfry, and in the court the governor's house (two storeys of arcades under a big hipped
/// roof), a tall white watchtower with a lantern, barracks and palms' room. `size` scales it (1: about 460 ft).
pub fn island_fort(seed: u64, size: f32) -> Building {
    let mut s = seed | 1;
    let mut b = Builder::new();
    let k = size;
    let half = 62.0 * k;
    let wall_h = 9.0 * k;
    let t = 4.0 * k;
    let corners = [Vec3::new(-half, -half, 0.0), Vec3::new(half, -half, 0.0), Vec3::new(half, half, 0.0), Vec3::new(-half, half, 0.0)];
    for i in 0..4 {
        let (a, c) = (corners[i], corners[(i + 1) % 4]);
        let runs = if i == 0 { vec![(a, Vec3::new(-7.0 * k, -half, 0.0)), (Vec3::new(7.0 * k, -half, 0.0), c)] } else { vec![(a, c)] };
        for (p, q) in runs {
            let dir = (q - p).normalize();
            let len = (q - p).length();
            let rot = Quat::from_rotation_z(dir.y.atan2(dir.x));
            b.boxr(Surface::Plaster, (p + q) * 0.5 + Vec3::Z * ((wall_h - 1.5) / 2.0), Vec3::new(len, t, wall_h + 1.5), rot);
            // a sloped stone foot (a glacis) along the outside
            let out = Vec3::new(dir.y, -dir.x, 0.0);
            b.boxr(Surface::Stone, (p + q) * 0.5 + out * (t * 0.5 + 0.6) + Vec3::Z * 0.8, Vec3::new(len, 2.6, 3.4), rot * Quat::from_rotation_x(0.5));
            parapet(&mut b, p + out * (t / 2.0 - 0.2) + Vec3::Z * wall_h, q + out * (t / 2.0 - 0.2) + Vec3::Z * wall_h, 1.0, false);
            b.boxr(Surface::Frame, (p + q) * 0.5 + out * (t / 2.0 + 0.05) + Vec3::Z * (wall_h - 0.6), Vec3::new(len, 0.2, 0.5), rot);
        }
    }
    for c in corners {
        let out = Vec3::new(c.x.signum(), c.y.signum(), 0.0).normalize();
        bastion(&mut b, c, out, 14.0 * k, wall_h + 0.5 * k);
    }
    // the gate: a block with a round arch, a belfry over it under a little hipped roof
    b.boxa(Surface::Plaster, Vec3::new(-8.0 * k, -half - 3.5 * k, -1.5), Vec3::new(8.0 * k, -half + 4.0 * k, wall_h + 4.0 * k));
    b.boxa(Surface::Door, Vec3::new(-2.6 * k, -half - 3.6 * k, 0.0), Vec3::new(2.6 * k, -half - 3.4 * k, 5.6 * k));
    b.cyl(Surface::Stone, Vec3::new(0.0, -half - 3.55 * k, 5.6 * k), 2.8 * k, 0.4, 12, false);
    parapet(&mut b, Vec3::new(-8.0 * k, -half - 3.5 * k, wall_h + 4.0 * k), Vec3::new(8.0 * k, -half - 3.5 * k, wall_h + 4.0 * k), 1.0, true);
    let bz = wall_h + 4.0 * k;
    for (px, py) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        b.boxa(Surface::Plaster, Vec3::new(px * 2.2 * k - 0.4, -half + py * 2.2 * k - 0.4, bz), Vec3::new(px * 2.2 * k + 0.4, -half + py * 2.2 * k + 0.4, bz + 5.0 * k));
    }
    b.cyl(Surface::Door, Vec3::new(0.0, -half, bz + 2.6 * k), 1.0 * k, 1.8 * k, 10, true);
    hip_roof(&mut b, Vec3::new(0.0, -half, 0.0), 5.4 * k, 5.4 * k, bz + 5.0 * k, 3.4 * k, 0.6 * k, Surface::Slate);
    // the governor's house across the back of the court
    let (gw, gd, fh) = (56.0 * k, 20.0 * k, 6.0 * k);
    let gy = half * 0.38;
    b.boxa(Surface::Stone, Vec3::new(-gw / 2.0 - 1.0, gy - gd / 2.0 - 4.0 * k, -1.5), Vec3::new(gw / 2.0 + 1.0, gy + gd / 2.0 + 1.0, 1.6 * k));
    b.boxa(Surface::Plaster, Vec3::new(-gw / 2.0, gy - gd / 2.0, 1.6 * k), Vec3::new(gw / 2.0, gy + gd / 2.0, 1.6 * k + 2.0 * fh));
    // two storeys of arcade across the front
    let n = 11;
    for f in 0..2 {
        let z = 1.6 * k + f as f32 * fh;
        let y = gy - gd / 2.0 - 4.0 * k;
        b.boxa(Surface::Timber, Vec3::new(-gw / 2.0, y, z + fh - 0.5), Vec3::new(gw / 2.0, gy - gd / 2.0, z + fh));
        for i in 0..=n {
            let x = -gw / 2.0 + 0.5 + i as f32 * (gw - 1.0) / n as f32;
            b.cyl(Surface::Plaster, Vec3::new(x, y + 0.6, z), 0.5 * k, fh - 0.5, 8, false);
        }
        b.boxa(Surface::Frame, Vec3::new(-gw / 2.0, y, z + fh), Vec3::new(gw / 2.0, y + 0.3, z + fh + 1.0));
        shuttered_row(&mut b, Vec3::new(-gw / 2.0 + 2.0, gy - gd / 2.0 - 0.02, z + 1.2 * k), Vec3::new(gw / 2.0 - 2.0, gy - gd / 2.0 - 0.02, z + 1.2 * k), -Vec3::Y, n as u32, 1.3 * k, 3.0 * k);
    }
    hip_roof(&mut b, Vec3::new(0.0, gy - 2.0 * k, 0.0), gw + 1.0, gd + 4.0 * k, 1.6 * k + 2.0 * fh, 9.0 * k, 1.4 * k, Surface::Terracotta);
    // the watchtower, white and tall, with a lantern
    let wx = if rnd(&mut s) < 0.5 { -half * 0.55 } else { half * 0.55 };
    let wc = Vec3::new(wx, -half * 0.25, 0.0);
    let wh = 34.0 * k;
    b.boxa(Surface::Plaster, wc + Vec3::new(-4.0 * k, -4.0 * k, -1.5), wc + Vec3::new(4.0 * k, 4.0 * k, wh));
    for z in [wh * 0.3, wh * 0.6] {
        b.boxa(Surface::Frame, wc + Vec3::new(-4.2 * k, -4.2 * k, z), wc + Vec3::new(4.2 * k, 4.2 * k, z + 0.6));
        b.boxa(Surface::Glass, wc + Vec3::new(-0.6 * k, -4.1 * k, z + 2.0 * k), wc + Vec3::new(0.6 * k, -3.9 * k, z + 4.0 * k));
    }
    parapet(&mut b, wc + Vec3::new(-4.0 * k, -4.0 * k, wh), wc + Vec3::new(4.0 * k, -4.0 * k, wh), 1.0, false);
    parapet(&mut b, wc + Vec3::new(4.0 * k, -4.0 * k, wh), wc + Vec3::new(4.0 * k, 4.0 * k, wh), 1.0, false);
    parapet(&mut b, wc + Vec3::new(4.0 * k, 4.0 * k, wh), wc + Vec3::new(-4.0 * k, 4.0 * k, wh), 1.0, false);
    parapet(&mut b, wc + Vec3::new(-4.0 * k, 4.0 * k, wh), wc + Vec3::new(-4.0 * k, -4.0 * k, wh), 1.0, false);
    b.cyl(Surface::Glass, wc + Vec3::Z * wh, 2.0 * k, 3.0 * k, 12, false);
    b.cone(Surface::Frame, wc + Vec3::Z * (wh + 3.0 * k), 2.6 * k, 2.6 * k, 12);
    // barracks along one side wall
    let bx = -wx.signum() * (half - t - 5.0 * k);
    b.boxa(Surface::Plaster, Vec3::new(bx - 5.0 * k, -half * 0.6, 0.0), Vec3::new(bx + 5.0 * k, half * 0.05, 5.0 * k));
    shuttered_row(&mut b, Vec3::new(bx + wx.signum() * 5.02 * k, -half * 0.55, 1.6 * k), Vec3::new(bx + wx.signum() * 5.02 * k, 0.0, 1.6 * k), Vec3::X * wx.signum(), 6, 1.0 * k, 2.0 * k);
    let mut roof = Builder::new();
    hip_roof(&mut roof, Vec3::ZERO, half * 0.65, 10.0 * k, 0.0, 3.4 * k, 0.8 * k, Surface::Terracotta);
    merge_turned(&mut b, roof, Quat::from_rotation_z(std::f32::consts::FRAC_PI_2), Vec3::new(bx, -half * 0.275, 5.0 * k));
    b.finish()
}

/// A square tower of black stone under a four-sided spire, with horns at its foot and a ring of spikes.
fn horned_tower(b: &mut Builder, c: Vec3, w: f32, h: f32, spire: f32) {
    b.boxa(Surface::Stone, c + Vec3::new(-w / 2.0, -w / 2.0, -1.5), c + Vec3::new(w / 2.0, w / 2.0, h));
    b.boxa(Surface::Stone, c + Vec3::new(-w / 2.0 - 0.5, -w / 2.0 - 0.5, h - 1.2), c + Vec3::new(w / 2.0 + 0.5, w / 2.0 + 0.5, h));
    for k in 0..4 {
        let a = k as f32 * std::f32::consts::FRAC_PI_2;
        let n = Vec3::new(a.cos(), a.sin(), 0.0);
        let rot = Quat::from_rotation_z(a + std::f32::consts::FRAC_PI_2);
        b.boxr(Surface::Glass, c + n * (w / 2.0 + 0.02) + Vec3::Z * (h * 0.7), Vec3::new(w * 0.18, 0.12, h * 0.18), rot);
        b.boxr(Surface::Frame, c + n * (w / 2.0 + 0.04) + Vec3::Z * (h * 0.7), Vec3::new(w * 0.26, 0.1, h * 0.22), rot);
        // a horn at each face, curving up and out
        let at = c + n * (w / 2.0) + Vec3::Z * h;
        b.boxr(Surface::Door, at + n * 0.6 + Vec3::Z * 1.0, Vec3::new(0.7, 0.7, 2.6), Quat::from_axis_angle(Vec3::new(-n.y, n.x, 0.0), 0.55));
        b.boxr(Surface::Door, at + n * 1.4 + Vec3::Z * 2.8, Vec3::new(0.45, 0.45, 1.8), Quat::from_axis_angle(Vec3::new(-n.y, n.x, 0.0), 0.15));
    }
    b.cone(Surface::Slate, c + Vec3::Z * h, w * 0.68, spire, 4);
    b.cone(Surface::Door, c + Vec3::Z * (h + spire - 0.2), 0.25, 2.5, 5);
}

/// The demon lords' castle, its gate on -Y: black walls with battlements and square horned towers, a gatehouse
/// like a fanged mouth, a spiked temple of a throne hall across the court and a great stepped keep behind it
/// rising to a crown of spikes. `size` scales it (1: about 460 ft).
pub fn demon_castle(seed: u64, size: f32) -> Building {
    let mut s = seed | 1;
    let mut b = Builder::new();
    let k = size;
    let half = 66.0 * k;
    let wall_h = 16.0 * k;
    let t = 3.6 * k;
    let corners = [Vec3::new(-half, -half, 0.0), Vec3::new(half, -half, 0.0), Vec3::new(half, half, 0.0), Vec3::new(-half, half, 0.0)];
    for i in 0..4 {
        let (a, c) = (corners[i], corners[(i + 1) % 4]);
        let runs = if i == 0 { vec![(a, Vec3::new(-9.0 * k, -half, 0.0)), (Vec3::new(9.0 * k, -half, 0.0), c)] } else { vec![(a, c)] };
        for (p, q) in runs {
            let dir = (q - p).normalize();
            let len = (q - p).length();
            let rot = Quat::from_rotation_z(dir.y.atan2(dir.x));
            b.boxr(Surface::Stone, (p + q) * 0.5 + Vec3::Z * ((wall_h - 1.5) / 2.0), Vec3::new(len, t, wall_h + 1.5), rot);
            let out = Vec3::new(dir.y, -dir.x, 0.0);
            battlements(&mut b, p + out * (t / 2.0 - 0.3) + Vec3::Z * wall_h, q + out * (t / 2.0 - 0.3) + Vec3::Z * wall_h, 0.6);
            // spikes along the outer face, under the battlements
            let n = (len / 4.0) as u32;
            for j in 0..n {
                let at = p + dir * (len * (j as f32 + 0.5) / n as f32) + out * (t / 2.0) + Vec3::Z * (wall_h - 2.0);
                b.boxr(Surface::Door, at + out * 0.7, Vec3::new(0.3, 1.8, 0.3), rot * Quat::from_rotation_x(-0.5));
            }
        }
    }
    for (i, c) in corners.iter().enumerate() {
        horned_tower(&mut b, *c, 12.0 * k, (30.0 + (i % 2) as f32 * 4.0) * k, 22.0 * k);
    }
    for x in [-half * 0.5, half * 0.5] {
        horned_tower(&mut b, Vec3::new(x, half, 0.0), 8.0 * k, 24.0 * k, 14.0 * k);
    }
    for y in [-half * 0.15, half * 0.45] {
        horned_tower(&mut b, Vec3::new(-half, y, 0.0), 8.0 * k, 24.0 * k, 14.0 * k);
        horned_tower(&mut b, Vec3::new(half, y, 0.0), 8.0 * k, 24.0 * k, 14.0 * k);
    }
    // the gatehouse: two towers and a pointed arch with stone fangs hanging in it
    for x in [-12.0 * k, 12.0 * k] {
        horned_tower(&mut b, Vec3::new(x, -half - 2.0 * k, 0.0), 9.0 * k, wall_h + 14.0 * k, 16.0 * k);
    }
    b.boxa(Surface::Stone, Vec3::new(-8.0 * k, -half - 4.0 * k, 11.0 * k), Vec3::new(8.0 * k, -half + 4.0 * k, wall_h + 6.0 * k));
    for side in [-1.0f32, 1.0] {
        b.boxr(Surface::Stone, Vec3::new(side * 2.6 * k, -half - 4.0 * k, 10.5 * k), Vec3::new(6.0 * k, 1.0, 1.4 * k), Quat::from_rotation_y(side * 0.65));
    }
    for j in 0..5 {
        let x = -4.0 * k + j as f32 * 2.0 * k;
        b.cone(Surface::Stone, Vec3::new(x, -half - 4.2 * k, 11.0 * k), 0.6 * k, -2.2 * k, 5);
    }
    b.boxa(Surface::Door, Vec3::new(-4.0 * k, -half + 1.0 * k, 0.0), Vec3::new(4.0 * k, -half + 1.4 * k, 10.0 * k));
    battlements(&mut b, Vec3::new(-8.0 * k, -half - 4.0 * k, wall_h + 6.0 * k), Vec3::new(8.0 * k, -half - 4.0 * k, wall_h + 6.0 * k), 0.7);
    // the throne hall: the spiked temple, larger, across the court
    let hall = demon_temple(seed + 3, 1.5 * k);
    merge_building(&mut b, &hall, Quat::IDENTITY, Vec3::new(0.0, -half * 0.45, 0.0));
    // the great keep behind it: three stepped stages and a crown of spikes
    let kc = Vec3::new(0.0, half * 0.55, 0.0);
    let mut w = 34.0 * k;
    let mut z = 0.0;
    for (stage, hh) in [26.0f32, 22.0, 20.0].iter().enumerate() {
        let h = hh * k;
        b.boxa(Surface::Stone, kc + Vec3::new(-w / 2.0, -w / 2.0, z - 1.5), kc + Vec3::new(w / 2.0, w / 2.0, z + h));
        battlements(&mut b, kc + Vec3::new(-w / 2.0, -w / 2.0, z + h), kc + Vec3::new(w / 2.0, -w / 2.0, z + h), 0.7);
        battlements(&mut b, kc + Vec3::new(w / 2.0, -w / 2.0, z + h), kc + Vec3::new(w / 2.0, w / 2.0, z + h), 0.7);
        battlements(&mut b, kc + Vec3::new(w / 2.0, w / 2.0, z + h), kc + Vec3::new(-w / 2.0, w / 2.0, z + h), 0.7);
        battlements(&mut b, kc + Vec3::new(-w / 2.0, w / 2.0, z + h), kc + Vec3::new(-w / 2.0, -w / 2.0, z + h), 0.7);
        window_row(&mut b, kc + Vec3::new(-w / 2.0 + 3.0, -w / 2.0, z + h * 0.35), kc + Vec3::new(w / 2.0 - 3.0, -w / 2.0, z + h * 0.35), -Vec3::Y, 3 + (2 - stage as u32), 1.6 * k, h * 0.4, true);
        for (cx, cy) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let c = kc + Vec3::new(cx * w / 2.0, cy * w / 2.0, z);
            b.boxa(Surface::Stone, c + Vec3::new(-2.0 * k, -2.0 * k, 0.0), c + Vec3::new(2.0 * k, 2.0 * k, h + 4.0 * k));
            b.cone(Surface::Slate, c + Vec3::Z * (h + 4.0 * k), 2.8 * k, 9.0 * k, 4);
        }
        z += h;
        w *= 0.68;
    }
    // the crown: a ring of tall black spikes round a last needle spire
    for j in 0..10 {
        let a = j as f32 / 10.0 * std::f32::consts::TAU;
        let p = kc + Vec3::new(a.cos(), a.sin(), 0.0) * (w * 0.5) + Vec3::Z * z;
        b.cone(Surface::Door, p, 0.7 * k, (6.0 + rnd(&mut s) * 5.0) * k, 5);
    }
    b.boxa(Surface::Stone, kc + Vec3::new(-w * 0.3, -w * 0.3, z), kc + Vec3::new(w * 0.3, w * 0.3, z + 8.0 * k));
    b.cone(Surface::Slate, kc + Vec3::Z * (z + 8.0 * k), w * 0.45, 26.0 * k, 4);
    b.finish()
}

/// The Sunspire: a colossal stepped tower of an empire the sand has buried, standing to about 720 ft. Its lower
/// storeys lie under the dunes (it starts 60 ft below z = 0); seven shrinking tiers, each with rows of dark
/// windows and a carved band, corners crumbled away here and there, a gilded dome and a needle on top.
pub fn sun_spire(seed: u64) -> Building {
    let mut s = seed | 1;
    let mut b = Builder::new();
    let mut w = 58.0f32;
    let mut z = -9.0f32;
    for tier in 0..7 {
        let h = 18.0 - tier as f32 * 1.2;
        b.boxa(Surface::Plaster, Vec3::new(-w / 2.0, -w / 2.0, z), Vec3::new(w / 2.0, w / 2.0, z + h));
        b.boxa(Surface::Frame, Vec3::new(-w / 2.0 - 0.4, -w / 2.0 - 0.4, z + h - 1.6), Vec3::new(w / 2.0 + 0.4, w / 2.0 + 0.4, z + h - 0.6));
        // rows of tall dark windows round each face
        for k in 0..4 {
            let a = k as f32 * std::f32::consts::FRAC_PI_2;
            let n = Vec3::new(a.cos(), a.sin(), 0.0);
            let along = Vec3::new(-n.y, n.x, 0.0);
            let m = ((w - 6.0) / 5.0) as i32;
            for i in 0..m {
                let t = (i as f32 + 0.5) / m as f32 - 0.5;
                let c = n * (w / 2.0 + 0.02) + along * (t * (w - 6.0)) + Vec3::Z * (z + h * 0.45);
                b.boxr(Surface::Glass, c, Vec3::new(1.6, 0.2, h * 0.45), Quat::from_rotation_z(a + std::f32::consts::FRAC_PI_2));
            }
            // a corner crumbled away: rubble blocks fallen on the tier below
            if rnd(&mut s) < 0.45 {
                let corner = n * (w / 2.0 - 2.0) + along * (w / 2.0 - 2.0);
                b.boxr(Surface::Stone, corner + Vec3::Z * (z - 0.5), Vec3::new(3.5, 3.0, 2.2), Quat::from_rotation_z(rnd(&mut s) * 3.0));
                b.boxr(Surface::Stone, corner + n * 2.5 + Vec3::Z * (z - 1.0), Vec3::new(2.4, 2.0, 1.6), Quat::from_rotation_z(rnd(&mut s) * 3.0));
            }
        }
        z += h;
        w *= 0.78;
    }
    // the crown: a drum, the gilded dome, a needle
    b.cyl(Surface::Plaster, Vec3::new(0.0, 0.0, z), w * 0.42, 5.0, 20, false);
    dome(&mut b, Surface::Frame, Vec3::new(0.0, 0.0, z + 5.0), w * 0.44, 1.0, 20);
    b.cone(Surface::Frame, Vec3::new(0.0, 0.0, z + 5.0 + w * 0.4), 0.8, 18.0, 8);
    // built at half size, then doubled: the blocks of its stones are giants' blocks too
    let mut out = b.finish();
    for (_, m) in out.parts.iter_mut() {
        for v in m.vertices.iter_mut() {
            v.pos = (Vec3::from(v.pos) * 2.0).into();
        }
    }
    out
}

/// Ruins of the buried empire, about `40 * size` m across, half drowned in sand (all of it starts below z = 0):
/// broken columns in rows, stumps of walls, a standing arch, fallen drums of columns, a dome sunk to its shoulders.
pub fn sand_ruins(seed: u64, size: f32) -> Building {
    let mut s = seed | 1;
    let mut b = Builder::new();
    let r = 40.0 * size;
    // a colonnade: two rows, many broken short
    let n = 8;
    for row in [-1.0f32, 1.0] {
        for i in 0..n {
            let x = -r * 0.6 + i as f32 * (r * 1.2) / (n - 1) as f32;
            let y = row * r * 0.18 - r * 0.25;
            let h = if rnd(&mut s) < 0.35 { 10.0 + rnd(&mut s) * 3.0 } else { 1.0 + rnd(&mut s) * 6.0 };
            b.cyl(Surface::Plaster, Vec3::new(x, y, -2.0), 0.9, h + 2.0, 12, true);
            if h > 9.0 {
                b.boxa(Surface::Frame, Vec3::new(x - 1.3, y - 1.3, h), Vec3::new(x + 1.3, y + 1.3, h + 0.9));
            }
        }
    }
    // a lintel still resting on two tall columns
    b.boxa(Surface::Plaster, Vec3::new(-r * 0.6 - 1.4, -r * 0.43 - 1.4, 11.5), Vec3::new(-r * 0.6 + r * 1.2 / 7.0 + 1.4, -r * 0.43 + 1.4, 13.0));
    b.cyl(Surface::Plaster, Vec3::new(-r * 0.6, -r * 0.43, -2.0), 0.9, 13.5, 12, true);
    b.cyl(Surface::Plaster, Vec3::new(-r * 0.6 + r * 1.2 / 7.0, -r * 0.43, -2.0), 0.9, 13.5, 12, true);
    // stumps of walls
    for _ in 0..6 {
        let c = Vec3::new((rnd(&mut s) - 0.5) * r * 1.6, r * 0.1 + rnd(&mut s) * r * 0.7, -2.0);
        let len = 6.0 + rnd(&mut s) * 14.0;
        let h = 1.5 + rnd(&mut s) * 6.0;
        let a = (rnd(&mut s) * 2.0).floor() * std::f32::consts::FRAC_PI_2;
        b.boxr(Surface::Plaster, c + Vec3::Z * (h / 2.0), Vec3::new(len, 1.4, h + 2.0), Quat::from_rotation_z(a));
        // a doorway's broken frame in some
        if rnd(&mut s) < 0.4 {
            b.boxr(Surface::Glass, c + Vec3::Z * (h * 0.4), Vec3::new(1.6, 1.5, h * 0.7), Quat::from_rotation_z(a));
        }
    }
    // a great arch standing alone
    let ac = Vec3::new(r * 0.45, r * 0.55, -2.0);
    for side in [-1.0f32, 1.0] {
        b.boxa(Surface::Plaster, ac + Vec3::new(side * 5.0 - 1.6, -1.6, 0.0), ac + Vec3::new(side * 5.0 + 1.6, 1.6, 16.0));
    }
    for k in 0..7 {
        let t = k as f32 / 6.0 * std::f32::consts::PI;
        let p = ac + Vec3::new(-t.cos() * 5.0, 0.0, 16.0 + t.sin() * 4.5);
        b.boxr(Surface::Plaster, p, Vec3::new(2.8, 3.2, 1.8), Quat::from_rotation_y(-(t - std::f32::consts::FRAC_PI_2)));
    }
    // fallen drums of columns lying in the sand
    for _ in 0..9 {
        let c = Vec3::new((rnd(&mut s) - 0.5) * r * 1.8, (rnd(&mut s) - 0.5) * r * 1.6, 0.3);
        b.boxr(Surface::Plaster, c, Vec3::new(1.7, 1.7, 2.5 + rnd(&mut s) * 2.0), Quat::from_rotation_z(rnd(&mut s) * 3.0) * Quat::from_rotation_x(std::f32::consts::FRAC_PI_2));
    }
    // a dome sunk to its shoulders
    dome(&mut b, Surface::Plaster, Vec3::new(-r * 0.5, r * 0.6, -1.0), 7.5, 1.0, 16);
    b.finish()
}

/// A dwarf's house, `w` along the street (x) by `d` deep (+y), its front on y = 0: thick walls of big squared
/// stones, a low steep slate roof, a round-headed door in a heavy stone frame, small deep windows with iron bars,
/// a broad chimney.
pub fn dwarf_house(w: f32, d: f32, seed: u64) -> Building {
    let mut s = seed | 1;
    let mut b = Builder::new();
    let (w, d) = (w.clamp(6.0, 10.0), d.clamp(7.0, 11.0));
    let h = 3.6 + rnd(&mut s) * 1.4;
    b.boxa(Surface::Stone, Vec3::new(-w / 2.0, 0.0, -1.2), Vec3::new(w / 2.0, d, h));
    b.boxa(Surface::Stone, Vec3::new(-w / 2.0 - 0.3, -0.3, -1.2), Vec3::new(w / 2.0 + 0.3, d + 0.3, 0.9));
    gable_roof(&mut b, Vec3::new(0.0, d / 2.0, 0.0), w + 0.2, d, h, d * 0.42, 0.5, Surface::Slate, Surface::Stone);
    // the door: round-headed, in a frame of big stones
    let dx = (rnd(&mut s) - 0.5) * (w - 3.0) * 0.5;
    b.boxa(Surface::Stone, Vec3::new(dx - 1.3, -0.35, 0.0), Vec3::new(dx + 1.3, 0.02, 2.7));
    b.boxa(Surface::Door, Vec3::new(dx - 0.8, -0.42, 0.0), Vec3::new(dx + 0.8, -0.3, 2.1));
    b.cyl(Surface::Door, Vec3::new(dx, -0.36, 2.1), 0.8, 0.0, 10, false);
    for k in 0..5 {
        let a = k as f32 / 4.0 * std::f32::consts::PI;
        b.boxr(Surface::Stone, Vec3::new(dx - a.cos() * 1.1, -0.38, 2.1 + a.sin() * 1.0), Vec3::new(0.55, 0.4, 0.45), Quat::from_rotation_y(-(a - std::f32::consts::FRAC_PI_2)));
    }
    // small deep windows with bars
    for side in [-1.0f32, 1.0] {
        let x = dx + side * (w * 0.3).max(1.8);
        if x.abs() > w / 2.0 - 0.8 {
            continue;
        }
        b.boxa(Surface::Glass, Vec3::new(x - 0.4, -0.05, 1.2), Vec3::new(x + 0.4, 0.05, 2.0));
        for i in 0..3 {
            let bx = x - 0.25 + i as f32 * 0.25;
            b.boxa(Surface::Door, Vec3::new(bx - 0.03, -0.12, 1.2), Vec3::new(bx + 0.03, -0.06, 2.0));
        }
        b.boxa(Surface::Stone, Vec3::new(x - 0.6, -0.25, 1.0), Vec3::new(x + 0.6, 0.0, 1.2));
    }
    // the broad chimney at one end
    let cx = if dx > 0.0 { -w / 2.0 + 0.9 } else { w / 2.0 - 0.9 };
    b.boxa(Surface::Stone, Vec3::new(cx - 0.8, d * 0.4, h - 1.0), Vec3::new(cx + 0.8, d * 0.6, h + d * 0.42 + 1.4));
    b.finish()
}

/// The great gate of a dwarf hold, its face on y = 0 looking -Y, its body running 50 m back into the mountain:
/// a carved stone front about 80 m wide and 55 m high with stepped sides, two colossal square pillars with carved
/// bands and crowns, a door 24 m tall of dark metal between them, a wide stair and two fire bowls before it.
/// `size` scales it.
pub fn dwarf_gate(seed: u64, size: f32) -> Building {
    let mut s = seed | 1;
    let _ = rnd(&mut s);
    let mut b = Builder::new();
    let k = size;
    let (w, h, depth) = (80.0 * k, 55.0 * k, 50.0 * k);
    // the front, in three steps back like a mountain's face cut square
    for (i, (fw, fh)) in [(w, h * 0.55), (w * 0.8, h * 0.8), (w * 0.55, h)].iter().enumerate() {
        let y0 = i as f32 * 3.0 * k;
        b.boxa(Surface::Stone, Vec3::new(-fw / 2.0, y0, -6.0), Vec3::new(fw / 2.0, depth, *fh));
        b.boxa(Surface::Frame, Vec3::new(-fw / 2.0 - 0.6, y0 - 0.6, fh - 2.0 * k), Vec3::new(fw / 2.0 + 0.6, y0 + 1.0, fh - 0.8 * k));
    }
    // the pillars
    for side in [-1.0f32, 1.0] {
        let c = Vec3::new(side * 17.0 * k, -3.0 * k, 0.0);
        let pw = 8.0 * k;
        b.boxa(Surface::Stone, c + Vec3::new(-pw / 2.0, -pw / 2.0, -6.0), c + Vec3::new(pw / 2.0, pw / 2.0, h * 0.82));
        for z in [h * 0.2, h * 0.42, h * 0.64] {
            b.boxa(Surface::Frame, c + Vec3::new(-pw / 2.0 - 0.5, -pw / 2.0 - 0.5, z), c + Vec3::new(pw / 2.0 + 0.5, pw / 2.0 + 0.5, z + 1.4 * k));
        }
        // the crown: a block, a stepped cap
        b.boxa(Surface::Stone, c + Vec3::new(-pw / 2.0 - 1.4, -pw / 2.0 - 1.4, h * 0.82), c + Vec3::new(pw / 2.0 + 1.4, pw / 2.0 + 1.4, h * 0.82 + 3.0 * k));
        b.boxa(Surface::Stone, c + Vec3::new(-pw / 2.0 + 0.6, -pw / 2.0 + 0.6, h * 0.82 + 3.0 * k), c + Vec3::new(pw / 2.0 - 0.6, pw / 2.0 - 0.6, h * 0.82 + 7.0 * k));
        // a fire bowl before each pillar
        let f = c + Vec3::new(0.0, -10.0 * k, 0.0);
        b.cyl(Surface::Stone, f, 1.2 * k, 3.0 * k, 10, true);
        b.cyl(Surface::Door, f + Vec3::Z * 3.0 * k, 2.2 * k, 1.0 * k, 12, true);
        b.cone(Surface::Glass, f + Vec3::Z * 4.0 * k, 1.6 * k, 2.6 * k, 8);
    }
    // the door, its frame and the great lintel
    b.boxa(Surface::Stone, Vec3::new(-11.0 * k, -2.0 * k, 0.0), Vec3::new(11.0 * k, 0.5, 30.0 * k));
    b.boxa(Surface::Door, Vec3::new(-8.0 * k, -2.3 * k, 0.0), Vec3::new(8.0 * k, -1.9 * k, 24.0 * k));
    b.boxa(Surface::Frame, Vec3::new(-0.3 * k, -2.5 * k, 0.0), Vec3::new(0.3 * k, -2.2 * k, 24.0 * k));
    for row in 0..4 {
        let z = 4.0 * k + row as f32 * 5.5 * k;
        b.boxa(Surface::Frame, Vec3::new(-8.0 * k, -2.45 * k, z), Vec3::new(8.0 * k, -2.25 * k, z + 0.5 * k));
    }
    b.boxa(Surface::Frame, Vec3::new(-13.0 * k, -3.0 * k, 30.0 * k), Vec3::new(13.0 * k, -1.0 * k, 33.0 * k));
    // the stair: wide steps down from the door
    for i in 0..10 {
        let y = -4.0 * k - i as f32 * 1.6 * k;
        b.boxa(Surface::Stone, Vec3::new(-14.0 * k - i as f32 * 0.8, y, -6.0), Vec3::new(14.0 * k + i as f32 * 0.8, y + 1.7 * k, -(i as f32) * 0.5 * k + 0.2));
    }
    b.finish()
}

/// A mine's mouth cut into a slope, facing -Y: a timber frame in a rough rock face, a dark opening, a cart track
/// running out on sleepers, a spoil heap and a lamp post.
pub fn mine_mouth(seed: u64) -> Building {
    let mut s = seed | 1;
    let mut b = Builder::new();
    b.boxa(Surface::Stone, Vec3::new(-7.0, 0.0, -4.0), Vec3::new(7.0, 10.0, 7.0));
    b.boxa(Surface::Glass, Vec3::new(-1.8, -0.05, 0.0), Vec3::new(1.8, 0.3, 3.4));
    for side in [-1.0f32, 1.0] {
        b.boxa(Surface::Timber, Vec3::new(side * 2.1 - 0.25, -0.4, 0.0), Vec3::new(side * 2.1 + 0.25, 0.1, 3.8));
    }
    b.boxa(Surface::Timber, Vec3::new(-2.6, -0.45, 3.6), Vec3::new(2.6, 0.1, 4.1));
    for i in 0..12 {
        let y = -0.8 - i as f32 * 1.0;
        b.boxa(Surface::Timber, Vec3::new(-0.9, y - 0.15, -0.2), Vec3::new(0.9, y + 0.15, 0.08));
    }
    for x in [-0.55f32, 0.55] {
        b.boxa(Surface::Door, Vec3::new(x - 0.05, -12.5, 0.08), Vec3::new(x + 0.05, 0.0, 0.16));
    }
    let hx = 4.0 + rnd(&mut s) * 2.0;
    b.boxr(Surface::Stone, Vec3::new(hx, -5.0, 0.0), Vec3::new(5.0, 4.0, 2.4), Quat::from_rotation_z(0.4) * Quat::from_rotation_x(0.2));
    b.boxa(Surface::Timber, Vec3::new(-3.2, -1.2, 0.0), Vec3::new(-3.0, -1.0, 2.8));
    b.boxa(Surface::Glass, Vec3::new(-3.35, -1.35, 2.8), Vec3::new(-2.85, -0.85, 3.3));
    b.finish()
}

/// A wrecked ship of `len` m at the waterline (z = 0), bow along +x: a boat's hull heeled hard over and sunk by the
/// stern, its mast snapped short, the broken top lying across the deck, ribs showing at a hole in its side.
pub fn wreck(seed: u64, len: f32) -> Building {
    let mut s = seed | 1;
    let ship = boat(seed, len);
    let heel = Quat::from_rotation_x(0.55 + rnd(&mut s) * 0.3) * Quat::from_rotation_y(-0.18);
    let mut b = Builder::new();
    // keep the hull and deck, cut the mast and sail away above a stump
    let mut keep = Building { parts: Vec::new() };
    for (sf, m) in &ship.parts {
        let mut mm = m.clone();
        if !matches!(sf, Surface::Timber | Surface::Door) {
            continue;
        }
        let tall = len * 0.28;
        let kept: Vec<u32> = mm.indices.chunks(3).filter(|t| t.iter().all(|&i| mm.vertices[i as usize].pos[2] < tall)).flatten().copied().collect();
        mm.indices = kept;
        keep.parts.push((*sf, mm));
    }
    merge_building(&mut b, &keep, heel, Vec3::new(0.0, 0.0, len * 0.02));
    // the broken top of the mast across the deck, and ribs at a hole
    b.boxr(Surface::Timber, Vec3::new(len * 0.1, len * 0.12, len * 0.05), Vec3::new(len * 0.6, 0.35, 0.35), Quat::from_rotation_z(0.5) * Quat::from_rotation_y(0.2));
    for i in 0..4 {
        let x = -len * 0.1 + i as f32 * len * 0.08;
        b.boxr(Surface::Door, heel * Vec3::new(x, len * 0.15, len * 0.02), Vec3::new(0.25, 0.25, len * 0.18), heel * Quat::from_rotation_x(0.4));
    }
    b.finish()
}

/// The sky temple of the steppe peoples, `r` m in radius, standing on a floating stone: a round stepped platform,
/// a ring of white columns under a painted beam, a rotunda with a gilded dome and a needle spire, four small
/// pavilions under curved hip roofs at the corners, prayer poles with long banners.
pub fn sky_temple(seed: u64, r: f32) -> Building {
    let mut s = seed | 1;
    let mut b = Builder::new();
    for (i, rr) in [r, r * 0.9, r * 0.8].iter().enumerate() {
        b.cyl(Surface::Stone, Vec3::new(0.0, 0.0, -1.0 + i as f32 * 0.8), *rr, 1.8, 32, true);
    }
    let z = 1.6;
    let cr = r * 0.62;
    let n = 16;
    for i in 0..n {
        let a = i as f32 / n as f32 * std::f32::consts::TAU;
        let p = Vec3::new(a.cos() * cr, a.sin() * cr, z);
        b.cyl(Surface::Plaster, p, r * 0.035 + 0.3, r * 0.22, 10, false);
    }
    b.cyl(Surface::Frame, Vec3::new(0.0, 0.0, z + r * 0.22), cr + 1.0, r * 0.04, 32, true);
    b.cyl(Surface::Plaster, Vec3::new(0.0, 0.0, z), cr * 0.55, r * 0.36, 24, true);
    round_windows(&mut b, Vec3::ZERO, cr * 0.55, z + r * 0.16, 8, 1.4, r * 0.1, 0.2);
    dome(&mut b, Surface::Frame, Vec3::new(0.0, 0.0, z + r * 0.36), cr * 0.58, 1.0, 24);
    b.cone(Surface::Frame, Vec3::new(0.0, 0.0, z + r * 0.36 + cr * 0.55), 0.6, r * 0.35, 8);
    for k in 0..4 {
        let a = k as f32 * std::f32::consts::FRAC_PI_2 + std::f32::consts::FRAC_PI_4;
        let c = Vec3::new(a.cos() * r * 0.78, a.sin() * r * 0.78, z);
        let w = r * 0.16;
        for (px, py) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            b.boxa(Surface::Plaster, c + Vec3::new(px * w - 0.3, py * w - 0.3, 0.0), c + Vec3::new(px * w + 0.3, py * w + 0.3, w * 1.4));
        }
        hip_roof(&mut b, c, w * 2.0, w * 2.0, w * 1.4, w * 1.1, w * 0.3, Surface::Terracotta);
        b.cone(Surface::Frame, c + Vec3::Z * (w * 2.5), 0.3, w * 0.8, 6);
    }
    // prayer poles round the edge with long banners
    for i in 0..10 {
        let a = (i as f32 + 0.5) / 10.0 * std::f32::consts::TAU;
        let p = Vec3::new(a.cos() * r * 0.95, a.sin() * r * 0.95, z);
        let h = r * 0.3 + rnd(&mut s) * r * 0.1;
        b.boxa(Surface::Timber, p + Vec3::new(-0.15, -0.15, 0.0), p + Vec3::new(0.15, 0.15, h));
        b.boxr(Surface::Awning, p + Vec3::new(0.0, 0.0, h - r * 0.08) + Vec3::new(-a.sin(), a.cos(), 0.0) * 1.0, Vec3::new(0.08, 2.0, r * 0.14), Quat::from_rotation_z(a));
    }
    b.finish()
}

/// A demon city's wall tower: square black stone under a four-sided spire, horned, with battlements.
pub fn demon_wall_tower(seed: u64, h: f32) -> Building {
    let mut s = seed | 1;
    let mut b = Builder::new();
    let w = 7.0 + rnd(&mut s) * 1.2;
    b.boxa(Surface::Stone, Vec3::new(-w / 2.0 - 0.6, -w / 2.0 - 0.6, -3.0), Vec3::new(w / 2.0 + 0.6, w / 2.0 + 0.6, 1.0));
    horned_tower(&mut b, Vec3::ZERO, w, h + 4.0 + rnd(&mut s) * 3.0, 9.0 + rnd(&mut s) * 4.0);
    b.finish()
}

/// A demon city's gate: two horned towers either side of a passage under a pointed arch with stone fangs hanging
/// in it, battlements over it. The road runs along y through the passage.
pub fn demon_gate(seed: u64) -> Building {
    let mut s = seed | 1;
    let mut b = Builder::new();
    let th = 19.0 + rnd(&mut s) * 3.0;
    for side in [-1.0f32, 1.0] {
        horned_tower(&mut b, Vec3::new(side * 8.6, 0.0, 0.0), 7.6, th, 11.0);
    }
    // the bridge over the passage
    b.boxa(Surface::Stone, Vec3::new(-4.9, -3.6, 8.2), Vec3::new(4.9, 3.6, 13.4));
    for y in [-3.6f32, 3.6] {
        battlements(&mut b, Vec3::new(-4.9, y, 13.4), Vec3::new(4.9, y, 13.4), 0.6);
        // the arch's pointed head
        for side in [-1.0f32, 1.0] {
            b.boxr(Surface::Stone, Vec3::new(side * 2.4, y, 7.6), Vec3::new(4.4, 7.0, 1.2), Quat::from_rotation_y(-side * 0.55));
        }
        // fangs hanging in the arch
        for j in 0..4 {
            let x = -2.7 + j as f32 * 1.8;
            b.cone(Surface::Stone, Vec3::new(x, y, 8.3), 0.45, -1.8 - (j % 2) as f32 * 0.6, 5);
        }
    }
    // spikes along the bridge's outer face
    for j in 0..5 {
        let x = -3.6 + j as f32 * 1.8;
        b.boxr(Surface::Door, Vec3::new(x, -4.3, 11.5), Vec3::new(0.3, 1.6, 0.3), Quat::from_rotation_x(0.5));
    }
    b.finish()
}

/// A demon lord's black tower standing alone, half drowned: a tall square horned tower under a steep spire, a
/// broken ring of black stones round its foot and a stair of blocks up to its door (on -Y).
pub fn dark_spire(seed: u64) -> Building {
    let mut s = seed | 1;
    let mut b = Builder::new();
    b.boxa(Surface::Stone, Vec3::new(-11.0, -11.0, -4.0), Vec3::new(11.0, 11.0, 2.0));
    horned_tower(&mut b, Vec3::ZERO, 15.0, 74.0, 34.0);
    // a balcony ring of battlements part way up
    battlements(&mut b, Vec3::new(-8.2, -8.2, 46.0), Vec3::new(8.2, -8.2, 46.0), 0.6);
    battlements(&mut b, Vec3::new(8.2, 8.2, 46.0), Vec3::new(-8.2, 8.2, 46.0), 0.6);
    b.boxa(Surface::Stone, Vec3::new(-8.2, -8.2, 45.0), Vec3::new(8.2, 8.2, 46.0));
    // the door and its stair
    b.boxa(Surface::Door, Vec3::new(-2.2, -7.62, 2.0), Vec3::new(2.2, -7.52, 9.0));
    for j in 0..4 {
        let y = -11.0 - j as f32 * 1.6;
        b.boxa(Surface::Stone, Vec3::new(-3.0, y - 1.6, -3.0), Vec3::new(3.0, y, 1.6 - j as f32 * 0.5));
    }
    // the broken ring: leaning black stones round it
    for j in 0..11 {
        let a = j as f32 / 11.0 * std::f32::consts::TAU + rnd(&mut s) * 0.2;
        if (a - 4.71).abs() < 0.35 {
            continue; // the way to the door
        }
        let r = 24.0 + rnd(&mut s) * 3.0;
        let h = 6.0 + rnd(&mut s) * 9.0;
        let p = Vec3::new(a.cos() * r, a.sin() * r, h / 2.0 - 2.0);
        b.boxr(Surface::Stone, p, Vec3::new(2.4, 2.0, h + 2.0), Quat::from_rotation_z(a) * Quat::from_rotation_x((rnd(&mut s) - 0.5) * 0.4));
        b.cone(Surface::Stone, p + Vec3::Z * (h / 2.0 + 1.0), 1.2, 2.5, 4);
    }
    b.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn whole(b: &Building) -> bool {
        !b.parts.is_empty() && b.parts.iter().all(|(_, m)| m.indices.len() % 3 == 0 && m.indices.iter().all(|&i| (i as usize) < m.vertices.len()))
    }

    #[test]
    fn landmarks_are_whole() {
        assert!(whole(&castle(3, 1.0)));
        assert!(whole(&temple(5, 1.0)));
        assert!(whole(&windmill(7)));
        assert!(whole(&stone_bridge(60.0, 7.0, 5.0)));
        assert!(whole(&wall_tower(9, 12.0)));
        assert!(whole(&wall_run(Vec3::ZERO, Vec3::new(40.0, 10.0, 0.0), 10.0, 1.0)));
        assert!(whole(&cottage(11)));
        assert!(whole(&fountain(1.0)));
        let (c, t) = pine(1, 14.0);
        assert!(!c.indices.is_empty() && !t.indices.is_empty());
        for k in 0..6 {
            assert!(whole(&desert_house(9.0, 10.0, k)));
        }
        assert!(whole(&domed_temple(13, 1.0)));
        assert!(whole(&desert_gate(15)));
        assert!(whole(&demon_gate(21)));
        assert!(whole(&dark_spire(25)));
        assert!(whole(&demon_wall_tower(23, 11.0)));
        assert!(whole(&desert_palace(17, 1.0)));
        let (f, t) = palm(1, 12.0);
        assert!(!f.indices.is_empty() && !t.indices.is_empty());
        for k in 0..4 {
            assert!(whole(&elf_house(9.0, 10.0, k)));
        }
        assert!(whole(&elf_temple(19, 1.0)));
        assert!(whole(&elf_palace(21, 1.0)));
        assert!(whole(&tree_platform(2.0, 4.0, 3)));
        assert!(whole(&spiral_stair(2.0, 12.0)));
        assert!(whole(&tree_bridge(Vec3::new(30.0, 10.0, 2.0), 1.6)));
        for k in 0..3 {
            assert!(whole(&stilt_hut(8.0, 7.0, k)));
        }
        assert!(whole(&boat(5, 10.0)));
        assert!(whole(&lighthouse(7)));
        assert!(whole(&pier(60.0, 3.0)));
        for k in 0..3 {
            assert!(whole(&longhouse(9.0, 8.0, k)));
        }
        for k in 0..6 {
            assert!(whole(&island_house(9.0, 10.0, k)));
            assert!(whole(&demon_house(9.0, 10.0, k)));
        }
        assert!(whole(&island_temple(3, 1.0)));
        assert!(whole(&demon_temple(5, 1.0)));
        assert!(whole(&island_fort(7, 1.0)));
        assert!(whole(&demon_castle(9, 1.0)));
        assert!(whole(&sun_spire(3)));
        assert!(whole(&sand_ruins(5, 1.0)));
        for k in 0..4 {
            assert!(whole(&dwarf_house(8.0, 10.0, k)));
        }
        assert!(whole(&dwarf_gate(3, 1.0)));
        assert!(whole(&mine_mouth(5)));
        assert!(whole(&wreck(7, 16.0)));
        assert!(whole(&sky_temple(5, 40.0)));
        assert!(whole(&stave_hall(3, 1.0)));
        assert!(whole(&jarls_hall(5, 1.0)));
        assert!(whole(&palisade_run(Vec3::ZERO, Vec3::new(30.0, 5.0, 0.0), 6.0)));
        assert!(whole(&timber_tower(7, 10.0)));
        assert!(!iceberg(3, 10.0).indices.is_empty());
        for k in 0..3 {
            assert!(whole(&yurt(3.5, k)));
        }
        assert!(whole(&khan_court(3, 1.0)));
        assert!(whole(&standing_stones(5, 12.0)));
        let (r, t) = floating_stone(7, 60.0);
        assert!(!r.indices.is_empty() && !t.indices.is_empty());
    }
}

// ------------------------------------------------------------------------------------------------ the desert's
// pieces (Sahrun): flat-roofed houses of lime-washed mud brick, domes, square towers, palms

/// A dome: a half sphere (or a little taller, `lift` > 1 for an onion-free pointed rise) of `r` on base centre `c`.
pub fn dome(b: &mut Builder, s: Surface, c: Vec3, r: f32, lift: f32, segs: u32) {
    let tile = s.tile();
    let rings = segs / 2;
    let m = b.mesh(s);
    let base = m.vertices.len() as u32;
    for j in 0..=rings {
        let t = j as f32 / rings as f32 * std::f32::consts::FRAC_PI_2;
        let (rr, z) = (t.cos() * r, t.sin() * r * lift);
        for k in 0..=segs {
            let a = k as f32 / segs as f32 * std::f32::consts::TAU;
            let n = Vec3::new(a.cos() * t.cos(), a.sin() * t.cos(), t.sin() / lift.max(0.1)).normalize();
            let p = c + Vec3::new(a.cos() * rr, a.sin() * rr, z);
            m.vertices.push(Vertex { pos: p.into(), normal: n.into(), uv: [k as f32 / segs as f32 * std::f32::consts::TAU * r / tile, -(j as f32 / rings as f32) * r * 1.6 / tile] });
        }
    }
    let row = segs + 1;
    for j in 0..rings {
        for k in 0..segs {
            let i = base + j * row + k;
            m.indices.extend([i, i + 1, i + row + 1, i, i + row + 1, i + row]);
        }
    }
}

/// A low wall of rounded merlons along a roof's edge (the desert's parapet, not a castle's battlements).
fn parapet(b: &mut Builder, a: Vec3, c: Vec3, h: f32, stepped: bool) {
    let dir = (c - a).normalize();
    let len = (c - a).length();
    let rot = Quat::from_rotation_z(dir.y.atan2(dir.x));
    b.boxr(Surface::Plaster, (a + c) * 0.5 + Vec3::Z * (h / 2.0), Vec3::new(len + 0.3, 0.3, h), rot);
    if stepped {
        let n = (len / 1.4).floor().max(1.0) as u32;
        for k in 0..n {
            let p = a + dir * (len * (k as f32 + 0.5) / n as f32) + Vec3::Z * (h + 0.3);
            b.boxr(Surface::Plaster, p, Vec3::new(0.6, 0.3, 0.6), rot);
        }
    }
}

/// Deep-set openings in a wall face: a dark recess with a pointed-arch head and a wooden grille now and then.
fn desert_windows(b: &mut Builder, a: Vec3, c: Vec3, out: Vec3, n: u32, w: f32, h: f32, s: &mut u64) {
    let dir = (c - a).normalize();
    let len = (c - a).length();
    let rot = Quat::from_rotation_z(dir.y.atan2(dir.x));
    for k in 0..n {
        let p = a + dir * (len * (k as f32 + 0.5) / n as f32) + out * 0.04 + Vec3::Z * (h / 2.0);
        b.boxr(Surface::Glass, p, Vec3::new(w, 0.14, h), rot);
        // the arch's head: two slanted pieces meeting at a point
        for side in [-1.0f32, 1.0] {
            let q = p + dir * (side * w * 0.25) + Vec3::Z * (h / 2.0 + w * 0.18);
            b.boxr(Surface::Glass, q, Vec3::new(w * 0.56, 0.14, w * 0.2), rot * Quat::from_rotation_y(side * 0.6));
        }
        if rnd(s) < 0.35 {
            b.boxr(Surface::Shutter, p + out * 0.1, Vec3::new(w + 0.25, 0.12, h * 0.55), rot);
        }
    }
}

/// A desert town house, `w` wide along the street (x) and `d` deep (+y), its front on y = 0: lime-washed walls on a
/// stone footing, a flat roof behind a parapet, deep arched openings, a carved door, now and then an upper storey
/// set back to leave a roof terrace, a cloth shade on poles, a small dome or a wind tower.
pub fn desert_house(w: f32, d: f32, seed: u64) -> Building {
    let mut s = seed | 1;
    let mut b = Builder::new();
    let floors = 1 + (rnd(&mut s) * 2.2) as u32;
    let fh = 3.3;
    let h = floors as f32 * fh + 0.4;
    b.boxa(Surface::Stone, Vec3::new(-w / 2.0, 0.0, -1.2), Vec3::new(w / 2.0, d, 0.5));
    b.boxa(Surface::Plaster, Vec3::new(-w / 2.0 + 0.05, 0.05, 0.5), Vec3::new(w / 2.0 - 0.05, d - 0.05, h));
    // the parapet round the roof
    let corners = [Vec3::new(-w / 2.0, 0.0, h), Vec3::new(w / 2.0, 0.0, h), Vec3::new(w / 2.0, d, h), Vec3::new(-w / 2.0, d, h)];
    let stepped = rnd(&mut s) < 0.5;
    for i in 0..4 {
        parapet(&mut b, corners[i], corners[(i + 1) % 4], 0.9, stepped && i == 0);
    }
    // a band of trim along the top
    b.boxa(Surface::Frame, Vec3::new(-w / 2.0 - 0.12, -0.12, h - 0.5), Vec3::new(w / 2.0 + 0.12, 0.05, h - 0.3));
    // openings: few and small below, more above
    let per = ((w - 2.0) / 2.6).floor().max(1.0) as u32;
    for f in 0..floors {
        let z = f as f32 * fh + if f == 0 { 1.4 } else { 0.9 };
        let n = if f == 0 { (per / 2).max(1) } else { per };
        desert_windows(&mut b, Vec3::new(-w / 2.0 + 1.0, -0.02, z), Vec3::new(w / 2.0 - 1.0, -0.02, z), -Vec3::Y, n, 0.8, 1.4 - if f == 0 { 0.2 } else { 0.0 }, &mut s);
        if d > 7.0 {
            for side in [-1.0f32, 1.0] {
                desert_windows(&mut b, Vec3::new(side * (w / 2.0 + 0.02), 1.5, z), Vec3::new(side * (w / 2.0 + 0.02), d - 1.5, z), Vec3::X * side, 1, 0.7, 1.2, &mut s);
            }
        }
    }
    // the door: carved wood in a pointed-arch frame of stone
    let dx = (rnd(&mut s) - 0.5) * (w - 3.0).max(0.0) * 0.6;
    b.boxa(Surface::Stone, Vec3::new(dx - 1.0, -0.18, 0.0), Vec3::new(dx + 1.0, 0.02, 2.9));
    b.boxa(Surface::Door, Vec3::new(dx - 0.65, -0.24, 0.0), Vec3::new(dx + 0.65, -0.1, 2.3));
    for side in [-1.0f32, 1.0] {
        b.boxr(Surface::Door, Vec3::new(dx + side * 0.3, -0.17, 2.45), Vec3::new(0.72, 0.12, 0.22), Quat::from_rotation_y(side * 0.55));
    }
    // beam ends out through the wall under each roof and floor, a band of glazed tile, brass on the door
    for f in 1..=floors {
        let z = f as f32 * fh - 0.25;
        let n = (w / 1.1) as i32;
        for k in 0..n {
            let x = -w / 2.0 + w * (k as f32 + 0.5) / n as f32;
            b.boxa(Surface::Timber, Vec3::new(x - 0.10, -0.42, z - 0.10), Vec3::new(x + 0.10, 0.1, z + 0.10));
        }
        for side in [-1.0f32, 1.0] {
            let n = (d / 1.4) as i32;
            for k in 0..n {
                let y = d * (k as f32 + 0.5) / n as f32;
                let x = side * (w / 2.0 + 0.16);
                b.boxa(Surface::Timber, Vec3::new(x - 0.2, y - 0.09, z - 0.09), Vec3::new(x + 0.2, y + 0.09, z + 0.09));
            }
        }
    }
    for (x, z) in [(-0.35f32, 0.6f32), (0.35, 0.6), (-0.35, 1.2), (0.35, 1.2), (-0.35, 1.8), (0.35, 1.8)] {
        b.boxa(Surface::Gold, Vec3::new(dx + x - 0.06, -0.27, z - 0.06), Vec3::new(dx + x + 0.06, -0.22, z + 0.06));
    }
    // a bay of latticed wood hung out over the street, where there's a floor for it
    let bay = if dx > 0.0 { -w * 0.24 } else { w * 0.24 };
    if floors >= 2 && rnd(&mut s) < 0.65 {
        let (bw, z) = (1.15, fh + 0.35);
        b.boxa(Surface::Timber, Vec3::new(bay - bw, -1.05, z), Vec3::new(bay + bw, 0.1, z + 0.85));
        b.boxa(Surface::LitGlass, Vec3::new(bay - bw + 0.1, -0.98, z + 0.85), Vec3::new(bay + bw - 0.1, 0.1, z + 1.95));
        for k in 0..=6 {
            let x = bay - bw + 2.0 * bw * k as f32 / 6.0;
            b.boxa(Surface::Timber, Vec3::new(x - 0.05, -1.07, z + 0.8), Vec3::new(x + 0.05, -0.95, z + 2.0));
        }
        for side in [-1.0f32, 1.0] {
            for y in [-0.68f32, -0.34] {
                b.boxa(Surface::Timber, Vec3::new(bay + side * bw - 0.06, y - 0.05, z + 0.8), Vec3::new(bay + side * bw + 0.06, y + 0.05, z + 2.0));
            }
            b.boxr(Surface::Timber, Vec3::new(bay + side * 0.8, -0.45, z - 0.38), Vec3::new(0.14, 0.14, 1.15), Quat::from_rotation_x(0.85));
        }
        b.boxa(Surface::Timber, Vec3::new(bay - bw, -1.05, z + 1.36), Vec3::new(bay + bw, -0.96, z + 1.44));
        b.boxa(Surface::Timber, Vec3::new(bay - bw - 0.12, -1.18, z + 1.95), Vec3::new(bay + bw + 0.12, 0.1, z + 2.10));
        b.boxa(Surface::Frame, Vec3::new(bay - bw - 0.14, -1.20, z + 2.10), Vec3::new(bay + bw + 0.14, 0.1, z + 2.20));
    } else if rnd(&mut s) < 0.7 {
        // or a striped shade on poles over a bench and big clay jars
        for (k, y) in [-2.3f32, -1.15].iter().enumerate() {
            b.boxr(Surface::Awning, Vec3::new(bay, y + 0.58, 2.42 + k as f32 * 0.22), Vec3::new(2.9, 1.2, 0.05), Quat::from_rotation_x(0.19));
        }
        for q in [-1.35f32, 1.35] {
            b.boxa(Surface::Timber, Vec3::new(bay + q - 0.06, -2.28, -0.6), Vec3::new(bay + q + 0.06, -2.16, 2.36));
        }
        b.boxa(Surface::Plaster, Vec3::new(bay - 1.2, -0.62, -0.4), Vec3::new(bay + 0.5, 0.1, 0.46));
    }
    for k in 0..(rnd(&mut s) * 4.0) as i32 {
        let x = dx + if dx > 0.0 { 1.0 } else { -1.0 } * (1.35 + k as f32 * 0.66);
        if x.abs() < w / 2.0 - 0.3 {
            let r = 0.26 - k as f32 * 0.03;
            b.cyl(Surface::Terracotta, Vec3::new(x, -0.45, -0.2), r * 0.8, 0.5, 9, false);
            b.cyl(Surface::Terracotta, Vec3::new(x, -0.45, 0.28), r * 1.15, 0.34, 9, true);
            b.cyl(Surface::Terracotta, Vec3::new(x, -0.45, 0.6), r * 0.6, 0.2, 9, true);
        }
    }
    let pick = rnd(&mut s);
    if floors >= 2 && pick < 0.35 && d > 7.0 {
        // an upper room set back, a roof terrace in front of it with a cloth shade
        let (w2, d2) = (w * 0.55, d * 0.5);
        b.boxa(Surface::Plaster, Vec3::new(-w / 2.0 + 0.4, d - d2, h), Vec3::new(-w / 2.0 + 0.4 + w2, d - 0.4, h + fh));
        desert_windows(&mut b, Vec3::new(-w / 2.0 + 1.0, d - d2 - 0.02, h + 0.9), Vec3::new(-w / 2.0 + w2 - 0.2, d - d2 - 0.02, h + 0.9), -Vec3::Y, 1, 0.8, 1.4, &mut s);
        b.boxa(Surface::Awning, Vec3::new(w / 2.0 - w * 0.4, 0.6, h + 2.4), Vec3::new(w / 2.0 - 0.5, d - d2 - 0.6, h + 2.5));
        for (px, py) in [(w / 2.0 - w * 0.4 + 0.2, 0.8), (w / 2.0 - 0.7, 0.8), (w / 2.0 - w * 0.4 + 0.2, d - d2 - 0.8), (w / 2.0 - 0.7, d - d2 - 0.8)] {
            b.boxa(Surface::Timber, Vec3::new(px - 0.08, py - 0.08, h), Vec3::new(px + 0.08, py + 0.08, h + 2.45));
        }
    } else if pick < 0.55 {
        // a small white dome over the main room
        let r = (w.min(d) * 0.22).min(2.6);
        b.cyl(Surface::Plaster, Vec3::new(0.0, d * 0.55, h), r * 1.05, 0.8, 16, false);
        dome(&mut b, Surface::Plaster, Vec3::new(0.0, d * 0.55, h + 0.8), r, 1.0, 16);
    } else if pick < 0.75 {
        // a wind tower catching the breeze, with slots in its top
        let (tx, ty) = (w / 2.0 - 1.3, d - 1.3);
        b.boxa(Surface::Plaster, Vec3::new(tx - 0.9, ty - 0.9, h), Vec3::new(tx + 0.9, ty + 0.9, h + 3.6));
        for side in [-1.0f32, 1.0] {
            b.boxa(Surface::Glass, Vec3::new(tx - 0.6, ty + side * 0.92 - 0.05, h + 2.2), Vec3::new(tx + 0.6, ty + side * 0.92 + 0.05, h + 3.3));
        }
        b.boxa(Surface::Plaster, Vec3::new(tx - 1.05, ty - 1.05, h + 3.6), Vec3::new(tx + 1.05, ty + 1.05, h + 3.85));
    } else {
        // a cloth shade over the street door
        b.boxa(Surface::Awning, Vec3::new(dx - 1.6, -1.6, 2.9), Vec3::new(dx + 1.6, 0.0, 3.0));
    }
    b.finish()
}

/// A square desert tower with a flat top behind stepped merlons and slit openings (gates, palace corners).
pub fn desert_tower(b: &mut Builder, c: Vec3, r: f32, h: f32, s: &mut u64) {
    b.boxa(Surface::Plaster, c + Vec3::new(-r, -r, -1.0), c + Vec3::new(r, r, h));
    // a slight batter: a wider footing
    b.boxa(Surface::Stone, c + Vec3::new(-r - 0.4, -r - 0.4, -1.0), c + Vec3::new(r + 0.4, r + 0.4, 1.4));
    b.boxa(Surface::Frame, c + Vec3::new(-r - 0.15, -r - 0.15, h - 1.6), c + Vec3::new(r + 0.15, r + 0.15, h - 1.3));
    let corners = [c + Vec3::new(-r, -r, h), c + Vec3::new(r, -r, h), c + Vec3::new(r, r, h), c + Vec3::new(-r, r, h)];
    for i in 0..4 {
        parapet(b, corners[i], corners[(i + 1) % 4], 0.8, true);
    }
    let floors = ((h - 4.0) / 5.0).floor().max(1.0) as u32;
    for f in 0..floors {
        let z = 3.5 + f as f32 * 5.0;
        for (a, cc, out) in [(corners[0], corners[1], -Vec3::Y), (corners[1], corners[2], Vec3::X), (corners[2], corners[3], Vec3::Y), (corners[3], corners[0], -Vec3::X)] {
            let (a, cc) = (Vec3::new(a.x, a.y, c.z + z) + out * 0.02, Vec3::new(cc.x, cc.y, c.z + z) + out * 0.02);
            desert_windows(b, a, cc, out, 1, 0.5, 1.6, s);
        }
    }
}

/// A domed hall (Sahrun's temples): a square hall, an eight-sided drum, a great dome with a finial, a slender
/// tower beside it with a balcony and a small dome of its own, an arched porch on the front (-y).
pub fn domed_temple(seed: u64, size: f32) -> Building {
    let mut s = seed | 1;
    let mut b = Builder::new();
    let k = size;
    let (w, h) = (24.0 * k, 11.0 * k);
    b.boxa(Surface::Stone, Vec3::new(-w / 2.0, 0.0, -1.5), Vec3::new(w / 2.0, w, 0.8));
    b.boxa(Surface::Plaster, Vec3::new(-w / 2.0 + 0.1, 0.1, 0.8), Vec3::new(w / 2.0 - 0.1, w - 0.1, h));
    let corners = [Vec3::new(-w / 2.0, 0.0, h), Vec3::new(w / 2.0, 0.0, h), Vec3::new(w / 2.0, w, h), Vec3::new(-w / 2.0, w, h)];
    for i in 0..4 {
        parapet(&mut b, corners[i], corners[(i + 1) % 4], 1.0, true);
    }
    for (a, c, out) in [(corners[0], corners[1], -Vec3::Y), (corners[1], corners[2], Vec3::X), (corners[2], corners[3], Vec3::Y), (corners[3], corners[0], -Vec3::X)] {
        let (a, c) = (Vec3::new(a.x, a.y, 3.0 * k) + out * 0.02, Vec3::new(c.x, c.y, 3.0 * k) + out * 0.02);
        desert_windows(&mut b, a, c, out, 4, 1.2 * k, 3.6 * k, &mut s);
    }
    // the drum and the great dome
    let mid = Vec3::new(0.0, w / 2.0, h);
    let r = w * 0.36;
    b.cyl(Surface::Plaster, mid, r * 1.02, 3.2 * k, 24, false);
    b.cyl(Surface::Frame, mid + Vec3::Z * (3.2 * k - 0.5), r * 1.06, 0.5, 24, false);
    for i in 0..12 {
        let a = i as f32 / 12.0 * std::f32::consts::TAU;
        let p = mid + Vec3::new(a.cos(), a.sin(), 0.0) * (r * 1.03) + Vec3::Z * (1.0 * k);
        b.boxr(Surface::Glass, p, Vec3::new(0.2, 0.8 * k, 1.4 * k), Quat::from_rotation_z(a));
    }
    dome(&mut b, Surface::Frame, mid + Vec3::Z * (3.2 * k), r, 1.12, 28);
    b.cyl(Surface::Frame, mid + Vec3::Z * (3.2 * k + r * 1.12 - 0.3), 0.35 * k, 2.4 * k, 8, true);
    dome(&mut b, Surface::Frame, mid + Vec3::Z * (3.2 * k + r * 1.12 + 2.1 * k), 0.55 * k, 1.3, 10);
    // small domes on the corners
    for (cx, cy) in [(-1.0f32, 0.0f32), (1.0, 0.0), (-1.0, 1.0), (1.0, 1.0)] {
        let p = Vec3::new(cx * (w / 2.0 - 2.6 * k), cy * w + (1.0 - cy * 2.0) * 2.6 * k, h);
        b.cyl(Surface::Plaster, p, 1.6 * k, 1.0 * k, 12, false);
        dome(&mut b, Surface::Frame, p + Vec3::Z * (1.0 * k), 1.6 * k, 1.1, 12);
    }
    // the porch: three arches under a flat roof
    let pd = 5.0 * k;
    b.boxa(Surface::Plaster, Vec3::new(-w * 0.32, -pd, h * 0.7), Vec3::new(w * 0.32, 0.0, h * 0.85));
    for i in 0..4 {
        let x = -w * 0.32 + i as f32 * (w * 0.64) / 3.0;
        b.boxa(Surface::Plaster, Vec3::new(x - 0.6, -pd, 0.0), Vec3::new(x + 0.6, -pd + 1.2, h * 0.7));
    }
    b.boxa(Surface::Door, Vec3::new(-1.6 * k, -0.15, 0.0), Vec3::new(1.6 * k, 0.05, 4.6 * k));
    // the slender tower
    let tp = Vec3::new(w / 2.0 + 3.0 * k, -2.0 * k, 0.0);
    let th = 34.0 * k + rnd(&mut s) * 4.0;
    b.boxa(Surface::Stone, tp + Vec3::new(-2.4 * k, -2.4 * k, -1.0), tp + Vec3::new(2.4 * k, 2.4 * k, 3.0));
    b.cyl(Surface::Plaster, tp, 1.8 * k, th, 16, false);
    b.cyl(Surface::Frame, tp + Vec3::Z * (th * 0.55), 1.9 * k, 0.5, 16, false);
    b.cyl(Surface::Plaster, tp + Vec3::Z * (th * 0.78), 2.6 * k, 0.6, 16, true);
    b.cyl(Surface::Plaster, tp + Vec3::Z * (th * 0.78 + 0.6), 2.6 * k, 0.9, 16, false);
    b.cyl(Surface::Plaster, tp + Vec3::Z * th, 1.5 * k, 3.0 * k, 12, false);
    dome(&mut b, Surface::Frame, tp + Vec3::Z * (th + 3.0 * k), 1.5 * k, 1.5, 12);
    b.finish()
}

/// A desert city's gate: two tall square towers flanking a pointed-arch passage under a bridge of wall, merlons on
/// top, a cloth banner. The road runs along y through the passage.
pub fn desert_gate(seed: u64) -> Building {
    let mut s = seed | 1;
    let mut b = Builder::new();
    let (tw, th) = (4.2, 17.0 + rnd(&mut s) * 3.0);
    for side in [-1.0f32, 1.0] {
        desert_tower(&mut b, Vec3::new(side * 8.2, 0.0, 0.0), tw, th, &mut s);
    }
    // the bridge over the passage
    b.boxa(Surface::Plaster, Vec3::new(-4.0, -3.4, 7.6), Vec3::new(4.0, 3.4, 12.5));
    for y in [-3.4f32, 3.4] {
        parapet(&mut b, Vec3::new(-4.0, y, 12.5), Vec3::new(4.0, y, 12.5), 0.8, true);
        // the arch's pointed head
        for side in [-1.0f32, 1.0] {
            b.boxr(Surface::Plaster, Vec3::new(side * 2.3, y, 6.9), Vec3::new(4.0, 6.8, 1.0), Quat::from_rotation_y(-side * 0.5));
        }
        b.boxa(Surface::Frame, Vec3::new(-4.1, y - 0.1, 7.5), Vec3::new(4.1, y + 0.1, 7.8));
    }
    // banners on the towers' fronts
    for side in [-1.0f32, 1.0] {
        b.boxa(Surface::Awning, Vec3::new(side * 8.2 - 1.0, -tw - 0.25, th - 9.0), Vec3::new(side * 8.2 + 1.0, -tw - 0.15, th - 3.0));
    }
    b.finish()
}

/// A desert palace on its rise (Sahrun's castles): a square of high lime-washed walls with square corner and middle
/// towers, a gate on the front (-y), the great hall's dome and its slender tower inside, flat-roofed wings round
/// a court.
pub fn desert_palace(seed: u64, size: f32) -> Building {
    let mut s = seed | 1;
    let mut b = Builder::new();
    let k = size;
    let half = 60.0 * k;
    let wall_h = 12.0 * k;
    let t = 2.6 * k;
    let corners = [Vec3::new(-half, -half, 0.0), Vec3::new(half, -half, 0.0), Vec3::new(half, half, 0.0), Vec3::new(-half, half, 0.0)];
    for i in 0..4 {
        let (a, c) = (corners[i], corners[(i + 1) % 4]);
        let runs = if i == 0 { vec![(a, Vec3::new(-8.0 * k, -half, 0.0)), (Vec3::new(8.0 * k, -half, 0.0), c)] } else { vec![(a, c)] };
        for (p, q) in runs {
            let dir = (q - p).normalize();
            let len = (q - p).length();
            let rot = Quat::from_rotation_z(dir.y.atan2(dir.x));
            b.boxr(Surface::Plaster, (p + q) * 0.5 + Vec3::Z * (wall_h / 2.0 - 0.5), Vec3::new(len, t, wall_h + 1.0), rot);
            b.boxr(Surface::Stone, (p + q) * 0.5 + Vec3::Z * 0.4, Vec3::new(len, t + 0.8, 2.6), rot);
            let out = Vec3::new(dir.y, -dir.x, 0.0);
            parapet(&mut b, p + out * (t / 2.0 - 0.2) + Vec3::Z * wall_h, q + out * (t / 2.0 - 0.2) + Vec3::Z * wall_h, 0.9, true);
        }
    }
    for c in corners {
        desert_tower(&mut b, c, 5.5 * k, 22.0 * k + rnd(&mut s) * 3.0, &mut s);
    }
    for i in 0..4 {
        let m = (corners[i] + corners[(i + 1) % 4]) * 0.5;
        if i == 0 {
            for side in [-1.0f32, 1.0] {
                desert_tower(&mut b, m + Vec3::X * (side * 11.0 * k), 4.6 * k, 19.0 * k, &mut s);
            }
            b.boxa(Surface::Plaster, m + Vec3::new(-7.0 * k, -t, 8.0 * k), m + Vec3::new(7.0 * k, t, 13.5 * k));
            b.boxa(Surface::Awning, m + Vec3::new(-2.0 * k, -t - 0.3, 9.0 * k), m + Vec3::new(2.0 * k, -t - 0.15, 13.0 * k));
        } else {
            desert_tower(&mut b, m, 4.2 * k, 17.0 * k, &mut s);
        }
    }
    // wings round the court, against the walls
    for i in 1..4 {
        let (a, c) = (corners[i], corners[(i + 1) % 4]);
        let dir = (c - a).normalize();
        let inward = Vec3::new(-dir.y, dir.x, 0.0);
        let len = (c - a).length() - 16.0 * k;
        let mid = (a + c) * 0.5 + inward * (9.0 * k);
        let rot = Quat::from_rotation_z(dir.y.atan2(dir.x));
        b.boxr(Surface::Plaster, mid + Vec3::Z * (4.5 * k), Vec3::new(len, 14.0 * k, 9.0 * k), rot);
        let (p, q) = (mid - dir * (len / 2.0) - inward * (7.0 * k) + Vec3::Z * (2.5 * k), mid + dir * (len / 2.0) - inward * (7.0 * k) + Vec3::Z * (2.5 * k));
        desert_windows(&mut b, p - inward * 0.02, q - inward * 0.02, -inward, (len / 7.0) as u32, 1.4 * k, 3.0 * k, &mut s);
        // an arcade in front of each wing
        let n = (len / (5.0 * k)) as u32;
        for j in 0..=n {
            let pp = mid - dir * (len / 2.0) + dir * (len * j as f32 / n as f32) - inward * (11.0 * k);
            b.boxr(Surface::Plaster, pp + Vec3::Z * (2.6 * k), Vec3::new(0.9 * k, 0.9 * k, 5.2 * k), rot);
        }
        b.boxr(Surface::Plaster, mid - inward * (9.5 * k) + Vec3::Z * (5.6 * k), Vec3::new(len, 4.0 * k, 0.8 * k), rot);
    }
    // the great hall at the back with its dome
    let hall = domed_temple(seed + 17, 1.5 * k);
    for (sf, m) in hall.parts {
        let mut m = m;
        for v in m.vertices.iter_mut() {
            v.pos[1] += half * 0.05;
        }
        let at = b.mesh(sf);
        let base = at.vertices.len() as u32;
        at.vertices.extend(m.vertices);
        at.indices.extend(m.indices.iter().map(|i| i + base));
    }
    // a pool down the court's middle with stone kerbs
    b.boxa(Surface::Stone, Vec3::new(-3.4 * k, -half + 14.0 * k, -0.2), Vec3::new(3.4 * k, -half * 0.05, 0.5));
    b.boxa(Surface::Glass, Vec3::new(-2.6 * k, -half + 14.8 * k, 0.45), Vec3::new(2.6 * k, -half * 0.05 - 0.8 * k, 0.55));
    b.finish()
}

/// A date palm, `h` tall: a ringed trunk leaning and curving a little, a crown of long arching fronds (each a
/// strip of leaflets, drooping at the tip) and a cluster of dates. Returns (fronds, trunk).
pub fn palm(seed: u64, h: f32) -> (MeshData, MeshData) {
    let mut s = seed | 1;
    let lean = Vec3::new(rnd(&mut s) - 0.5, rnd(&mut s) - 0.5, 0.0) * 0.35;
    let spine = |t: f32| -> Vec3 { Vec3::new(lean.x * h * t * t, lean.y * h * t * t, h * t) };
    let mut trunk = MeshData::default();
    let segs = 7u32;
    let rings = 12u32;
    for j in 0..=rings {
        let t = j as f32 / rings as f32;
        let c = spine(t);
        // the trunk's rings: every other ring a little fatter
        let r = h * 0.032 * (1.0 - t * 0.35) * if j % 2 == 0 { 1.08 } else { 0.94 };
        for k in 0..=segs {
            let a = k as f32 / segs as f32 * std::f32::consts::TAU;
            let n = Vec3::new(a.cos(), a.sin(), 0.0);
            trunk.vertices.push(Vertex { pos: (c + n * r - Vec3::Z * if j == 0 { 0.5 } else { 0.0 }).into(), normal: n.into(), uv: [k as f32 / segs as f32, t * 6.0] });
        }
    }
    let row = segs + 1;
    for j in 0..rings {
        for k in 0..segs {
            let i = j * row + k;
            trunk.indices.extend([i, i + 1, i + row + 1, i, i + row + 1, i + row]);
        }
    }
    let mut fronds = MeshData::default();
    let top = spine(1.0);
    let n_fronds = 13 + (rnd(&mut s) * 5.0) as u32;
    for f in 0..n_fronds {
        let az = f as f32 / n_fronds as f32 * std::f32::consts::TAU + rnd(&mut s) * 0.3;
        let up = 0.55 - rnd(&mut s) * 0.75 - if f % 3 == 0 { 0.35 } else { 0.0 };
        let len = h * (0.42 + rnd(&mut s) * 0.12);
        let dir = Vec3::new(az.cos(), az.sin(), 0.0);
        let side = Vec3::new(-az.sin(), az.cos(), 0.0);
        let steps = 7u32;
        let base = fronds.vertices.len() as u32;
        for j in 0..=steps {
            let t = j as f32 / steps as f32;
            // an arch: up first, then drooping at the tip
            let p = top + dir * (len * t) + Vec3::Z * (len * (up * t - 0.55 * t * t));
            let wid = len * 0.16 * (t * 4.0).min(1.0) * (1.0 - t * 0.75);
            let droop = Vec3::Z * (-wid * 0.45);
            let n = (Vec3::Z + dir * (1.1 * t - up) * 0.5).normalize();
            fronds.vertices.push(Vertex { pos: (p + side * wid + droop).into(), normal: n.into(), uv: [0.0, t] });
            fronds.vertices.push(Vertex { pos: p.into(), normal: n.into(), uv: [0.5, t] });
            fronds.vertices.push(Vertex { pos: (p - side * wid + droop).into(), normal: n.into(), uv: [1.0, t] });
        }
        for j in 0..steps {
            let i = base + j * 3;
            fronds.indices.extend([i, i + 3, i + 1, i + 1, i + 3, i + 4, i + 1, i + 4, i + 2, i + 2, i + 4, i + 5]);
        }
    }
    // a hanging cluster of dates under the crown
    let c = top - Vec3::Z * (h * 0.06) + Vec3::new(lean.y, -lean.x, 0.0).normalize_or_zero() * (h * 0.04);
    let base = fronds.vertices.len() as u32;
    fronds.vertices.push(Vertex { pos: (c - Vec3::Z * (h * 0.07)).into(), normal: [0.0, 0.0, -1.0], uv: [0.5, 1.0] });
    for k in 0..=6u32 {
        let a = k as f32 / 6.0 * std::f32::consts::TAU;
        let n = Vec3::new(a.cos(), a.sin(), 0.3).normalize();
        fronds.vertices.push(Vertex { pos: (c + Vec3::new(a.cos(), a.sin(), 0.0) * (h * 0.035)).into(), normal: n.into(), uv: [0.5, 0.5] });
    }
    for k in 0..6u32 {
        fronds.indices.extend([base, base + 2 + k, base + 1 + k]);
    }
    (fronds, trunk)
}

// ------------------------------------------------------------------------------------------------ the elves'
// pieces (Elunwyr): pale stone round houses under tall flared spires, halls ringed by slender towers, platforms
// and stairs round the giant trees, bridges between them

/// A tall pointed roof with flared eaves: a short wide skirt, then the steep spire. `c` is the top of the walls.
pub fn flared_spire(b: &mut Builder, c: Vec3, r: f32, h: f32, segs: u32) {
    // the skirt: a low wide cone, cut off where the spire starts
    let skirt_r = r * 1.32;
    let skirt_h = r * 0.42;
    b.cone(Surface::Slate, c, skirt_r, skirt_h * 2.0, segs);
    b.cone(Surface::Slate, c + Vec3::Z * (skirt_h * 0.55), r * 0.98, h, segs);
    // a gold band where the spire springs, a finial on top
    b.cyl(Surface::Frame, c + Vec3::Z * (skirt_h * 0.5), r * 1.0, 0.35, segs, false);
    b.cyl(Surface::Frame, c + Vec3::Z * (skirt_h * 0.55 + h - 0.2), 0.12 * r.max(1.0), 1.4 + r * 0.25, 6, true);
}

/// Tall narrow windows round a round wall (radius `r` centred on `c`), `n` of them, sills at `z`.
fn round_windows(b: &mut Builder, c: Vec3, r: f32, z: f32, n: u32, w: f32, h: f32, phase: f32) {
    for k in 0..n {
        let a = (k as f32 + phase) / n as f32 * std::f32::consts::TAU;
        let out = Vec3::new(a.cos(), a.sin(), 0.0);
        let p = c + out * (r + 0.06) + Vec3::Z * (z + h / 2.0);
        let rot = Quat::from_rotation_z(a + std::f32::consts::FRAC_PI_2);
        b.boxr(Surface::Frame, p, Vec3::new(w + 0.22, 0.16, h + 0.22), rot);
        b.boxr(Surface::Glass, p + out * 0.05, Vec3::new(w, 0.16, h), rot);
        b.boxr(Surface::Frame, p + Vec3::Z * (h / 2.0 + 0.25), Vec3::new(w * 0.55, 0.2, 0.5), rot);
    }
}

/// An elf house, fitting `w` along the street by `d` deep, its door on y = 0: a round house of pale stone under a
/// flared spire, tall windows, a carved door, now and then a slender turret or a second, smaller round wing.
pub fn elf_house(w: f32, d: f32, seed: u64) -> Building {
    let mut s = seed | 1;
    let mut b = Builder::new();
    let r = (w.min(d) / 2.0).clamp(2.6, 5.5);
    let c = Vec3::new(0.0, r, 0.0);
    let h = 4.2 + rnd(&mut s) * 3.4;
    b.cyl(Surface::Stone, c - Vec3::Z * 1.0, r + 0.3, 1.6, 20, false);
    b.cyl(Surface::Plaster, c + Vec3::Z * 0.6, r, h - 0.6, 20, false);
    b.cyl(Surface::Frame, c + Vec3::Z * (h - 0.35), r + 0.12, 0.35, 20, false);
    round_windows(&mut b, c, r, 1.3, 5 + (r as u32), 0.55, 1.9, 0.5);
    if h > 6.0 {
        round_windows(&mut b, c, r, 4.4, 5 + (r as u32), 0.45, 1.3, 0.0);
    }
    flared_spire(&mut b, c + Vec3::Z * h, r, r * (2.2 + rnd(&mut s) * 1.0), 20);
    // the door: arched, under a little hood
    b.boxa(Surface::Door, Vec3::new(-0.6, -0.12, 0.0), Vec3::new(0.6, 0.15, 2.4));
    b.boxa(Surface::Frame, Vec3::new(-0.85, -0.2, 2.4), Vec3::new(0.85, 0.2, 2.75));
    let pick = rnd(&mut s);
    if pick < 0.4 {
        // a slender turret at the side
        let tc = c + Vec3::new(r * 0.85, r * 0.45, 0.0);
        let tr = r * 0.32;
        b.cyl(Surface::Plaster, tc, tr, h + 3.0, 12, false);
        round_windows(&mut b, tc, tr, h + 0.6, 3, 0.35, 1.2, 0.2);
        b.cone(Surface::Slate, tc + Vec3::Z * (h + 3.0), tr * 1.35, tr * 4.0, 12);
    } else if pick < 0.7 && d > w * 0.9 {
        // a second, smaller round wing behind
        let wc = c + Vec3::new(-r * 0.55, r * 0.9, 0.0);
        let wr = r * 0.62;
        b.cyl(Surface::Plaster, wc, wr, h * 0.7, 16, false);
        round_windows(&mut b, wc, wr, 1.3, 4, 0.5, 1.6, 0.3);
        flared_spire(&mut b, wc + Vec3::Z * (h * 0.7), wr, wr * 2.0, 16);
    }
    b.finish()
}

/// A slender elf tower: a tall round shaft, a gallery ring near the top, a tall spire.
pub fn elf_tower(b: &mut Builder, c: Vec3, r: f32, h: f32) {
    b.cyl(Surface::Stone, c - Vec3::Z * 1.0, r * 1.2, 2.2, 16, false);
    b.cyl(Surface::Plaster, c + Vec3::Z * 1.2, r, h - 1.2, 16, false);
    let floors = (h / 7.0) as u32;
    for f in 0..floors {
        round_windows(b, c, r, 3.0 + f as f32 * 7.0, 4, 0.45 * r.min(2.0), 2.0, f as f32 * 0.5);
    }
    // the gallery: a ring floor with a low rail, on corbels
    b.cyl(Surface::Stone, c + Vec3::Z * (h - 4.0), r * 1.55, 0.45, 16, true);
    b.cyl(Surface::Frame, c + Vec3::Z * (h - 3.55), r * 1.55, 0.9, 16, false);
    b.cyl(Surface::Plaster, c + Vec3::Z * (h - 3.55), r * 0.85, 3.6, 16, false);
    flared_spire(b, c + Vec3::Z * h, r * 0.95, r * 4.2, 16);
}

/// The elves' hall of song (their temples): a round hall ringed by a colonnade under a great flared spire, four
/// slender towers round it, a porch of three arches on the front (-y).
pub fn elf_temple(seed: u64, size: f32) -> Building {
    let mut s = seed | 1;
    let mut b = Builder::new();
    let k = size;
    let r = 10.0 * k;
    let c = Vec3::new(0.0, r + 6.0 * k, 0.0);
    let h = 12.0 * k;
    b.cyl(Surface::Stone, c - Vec3::Z * 1.5, r + 4.5 * k, 2.1, 32, true);
    b.cyl(Surface::Plaster, c + Vec3::Z * 0.6, r, h - 0.6, 32, false);
    round_windows(&mut b, c, r, 2.5 * k, 10, 1.0 * k, 5.0 * k, 0.5);
    // the colonnade: columns round the wall, a ring of roof over them
    for i in 0..20 {
        let a = i as f32 / 20.0 * std::f32::consts::TAU;
        let p = c + Vec3::new(a.cos(), a.sin(), 0.0) * (r + 3.4 * k) + Vec3::Z * 0.6;
        b.cyl(Surface::Stone, p, 0.42 * k, 7.0 * k, 10, false);
    }
    b.cyl(Surface::Frame, c + Vec3::Z * (7.6 * k), r + 4.0 * k, 0.6 * k, 32, false);
    b.cone(Surface::Slate, c + Vec3::Z * (8.0 * k), r + 4.4 * k, 3.4 * k, 32);
    flared_spire(&mut b, c + Vec3::Z * h, r, r * 2.6, 32);
    for (i, a) in [0.785f32, 2.356, 3.927, 5.498].iter().enumerate() {
        let p = c + Vec3::new(a.cos(), a.sin(), 0.0) * (r + 8.5 * k);
        elf_tower(&mut b, p, 2.0 * k, (24.0 + i as f32 % 2.0 * 4.0) * k + rnd(&mut s) * 3.0);
    }
    // the porch
    b.boxa(Surface::Stone, Vec3::new(-6.0 * k, 0.0, -1.0), Vec3::new(6.0 * k, 6.5 * k, 0.6));
    for i in 0..4 {
        let x = -5.0 * k + i as f32 * 10.0 * k / 3.0;
        b.cyl(Surface::Stone, Vec3::new(x, 0.8 * k, 0.6), 0.5 * k, 6.0 * k, 10, false);
    }
    b.boxa(Surface::Plaster, Vec3::new(-6.0 * k, 0.0, 6.6 * k), Vec3::new(6.0 * k, 6.5 * k, 7.6 * k));
    gable_roof(&mut b, Vec3::new(0.0, 3.25 * k, 0.0), 12.0 * k, 6.5 * k, 7.6 * k, 4.0 * k, 0.4, Surface::Slate, Surface::Plaster);
    b.boxa(Surface::Door, Vec3::new(-1.8 * k, c.y - r - 0.2, 0.6), Vec3::new(1.8 * k, c.y - r + 0.3, 6.0 * k));
    b.finish()
}

/// The elves' palace (Elunwyr's castles): a ring of slender towers joined by a low white hall round a court, a
/// great central tower with galleries, a gate of two towers on the front (-y). Open, no curtain wall.
pub fn elf_palace(seed: u64, size: f32) -> Building {
    let mut s = seed | 1;
    let mut b = Builder::new();
    let k = size;
    let ring = 42.0 * k;
    let n = 8;
    let mut pts = Vec::new();
    for i in 0..n {
        let a = -std::f32::consts::FRAC_PI_2 + (i as f32 + 0.5) / n as f32 * std::f32::consts::TAU;
        pts.push(Vec3::new(a.cos(), a.sin(), 0.0) * ring);
    }
    for i in 0..n {
        let (p, q) = (pts[i], pts[(i + 1) % n]);
        // the hall between towers, its roof a long low gable
        if i == n - 1 {
            continue; // the front stays open between the gate towers
        }
        let mid = (p + q) * 0.5;
        let dir = (q - p).normalize();
        let len = (q - p).length() - 6.0 * k;
        let rot = Quat::from_rotation_z(dir.y.atan2(dir.x));
        b.boxr(Surface::Stone, mid + Vec3::Z * 0.2, Vec3::new(len, 9.0 * k, 2.4), rot);
        b.boxr(Surface::Plaster, mid + Vec3::Z * (4.4 * k), Vec3::new(len, 8.0 * k, 7.2 * k), rot);
        let out = Vec3::new(dir.y, -dir.x, 0.0);
        for side in [-1.0f32, 1.0] {
            let face = mid + out * (side * 4.05 * k);
            let (a, c) = (face - dir * (len / 2.0 - 2.0) + Vec3::Z * (2.0 * k), face + dir * (len / 2.0 - 2.0) + Vec3::Z * (2.0 * k));
            window_row(&mut b, a, c, out * side, (len / 5.0) as u32, 1.1 * k, 3.2 * k, true);
        }
        // the roof, along the hall
        let mut roof = Builder::new();
        gable_roof(&mut roof, Vec3::ZERO, len + 1.0, 8.0 * k, 8.0 * k, 4.5 * k, 0.6, Surface::Slate, Surface::Plaster);
        let tr = glam::Mat4::from_translation(mid) * glam::Mat4::from_quat(rot);
        for (sf, m) in roof.finish().parts {
            let at = b.mesh(sf);
            let base = at.vertices.len() as u32;
            at.vertices.extend(m.vertices.into_iter().map(|mut v| {
                v.pos = tr.transform_point3(Vec3::from(v.pos)).into();
                v.normal = tr.transform_vector3(Vec3::from(v.normal)).into();
                v
            }));
            at.indices.extend(m.indices.into_iter().map(|i| i + base));
        }
    }
    for (i, p) in pts.iter().enumerate() {
        let gate = i == n - 1 || i == 0;
        let h = if gate { 30.0 * k } else { 24.0 * k + rnd(&mut s) * 8.0 * k };
        elf_tower(&mut b, *p, if gate { 3.4 * k } else { 2.8 * k }, h);
    }
    // the great tower in the court
    elf_tower(&mut b, Vec3::new(0.0, 6.0 * k, 0.0), 7.0 * k, 58.0 * k);
    b.cyl(Surface::Stone, Vec3::new(0.0, 6.0 * k, 22.0 * k), 10.5 * k, 0.6, 24, true);
    b.cyl(Surface::Frame, Vec3::new(0.0, 6.0 * k, 22.6 * k), 10.5 * k, 1.0, 24, false);
    // a long pool from the gate to the great tower
    b.boxa(Surface::Stone, Vec3::new(-3.0 * k, -ring + 6.0 * k, -0.2), Vec3::new(3.0 * k, -2.0 * k, 0.45));
    b.boxa(Surface::Glass, Vec3::new(-2.3 * k, -ring + 6.7 * k, 0.4), Vec3::new(2.3 * k, -2.7 * k, 0.5));
    b.finish()
}

/// A ring platform round a giant tree's trunk (trunk radius `r` at its height), `wide` metres out, with a rail.
pub fn tree_platform(r: f32, wide: f32, seed: u64) -> Building {
    let mut s = seed | 1;
    let mut b = Builder::new();
    let segs = 18u32;
    let (r0, r1) = (r + 0.4, r + wide);
    for k in 0..segs {
        let a = (k as f32 + 0.5) / segs as f32 * std::f32::consts::TAU;
        let mid = Vec3::new(a.cos(), a.sin(), 0.0) * ((r0 + r1) / 2.0);
        let chord = std::f32::consts::TAU * r1 / segs as f32 + 0.3;
        b.boxr(Surface::Timber, mid, Vec3::new(r1 - r0, chord, 0.3), Quat::from_rotation_z(a));
        // a post and the rail
        let post = Vec3::new(a.cos(), a.sin(), 0.0) * (r1 - 0.15);
        b.boxr(Surface::Frame, post + Vec3::Z * 0.6, Vec3::new(0.14, 0.14, 1.2), Quat::from_rotation_z(a));
        let rail = Vec3::new(a.cos(), a.sin(), 0.0) * (r1 - 0.15) + Vec3::Z * 1.15;
        b.boxr(Surface::Frame, rail, Vec3::new(0.1, chord, 0.1), Quat::from_rotation_z(a));
        // brackets under the floor back to the trunk
        if k % 3 == 0 {
            let p = Vec3::new(a.cos(), a.sin(), 0.0) * ((r0 + r1) / 2.0) - Vec3::Z * 1.2;
            b.boxr(Surface::Timber, p, Vec3::new(r1 - r0, 0.25, 0.25), Quat::from_rotation_z(a) * Quat::from_rotation_y(-0.5));
        }
    }
    // a little round house on the platform now and then
    if rnd(&mut s) < 0.5 {
        let a = rnd(&mut s) * std::f32::consts::TAU;
        let c = Vec3::new(a.cos(), a.sin(), 0.0) * ((r0 + r1) / 2.0);
        let hr = ((r1 - r0) / 2.0 - 0.3).max(1.2);
        b.cyl(Surface::Plaster, c + Vec3::Z * 0.15, hr, 3.0, 12, false);
        round_windows(&mut b, c, hr, 1.0, 3, 0.4, 1.2, 0.0);
        flared_spire(&mut b, c + Vec3::Z * 3.15, hr, hr * 2.0, 12);
    }
    b.finish()
}

/// A stair winding up round a trunk (radius `r`) from the ground to `h`: steps on brackets, a rail.
pub fn spiral_stair(r: f32, h: f32) -> Building {
    let mut b = Builder::new();
    let rise = 0.32;
    let n = (h / rise) as u32;
    for k in 0..n {
        let a = k as f32 * 0.16;
        let z = k as f32 * rise;
        let out = Vec3::new(a.cos(), a.sin(), 0.0);
        b.boxr(Surface::Timber, out * (r + 0.9) + Vec3::Z * z, Vec3::new(1.6, 0.55, 0.12), Quat::from_rotation_z(a));
        if k % 2 == 0 {
            b.boxr(Surface::Frame, out * (r + 1.65) + Vec3::Z * (z + 0.5), Vec3::new(0.08, 0.08, 1.0), Quat::IDENTITY);
        }
    }
    b.finish()
}

/// A walkway between two trees: planks from (0, 0, 0) to `to`, `w` wide, rails on posts, sagging a little.
pub fn tree_bridge(to: Vec3, w: f32) -> Building {
    let mut b = Builder::new();
    let len = Vec3::new(to.x, to.y, 0.0).length();
    let dir = Vec3::new(to.x, to.y, 0.0) / len.max(0.01);
    let rot = Quat::from_rotation_z(dir.y.atan2(dir.x));
    let n = (len / 1.2).ceil().max(2.0) as u32;
    let side = Vec3::new(-dir.y, dir.x, 0.0);
    for k in 0..n {
        let t = (k as f32 + 0.5) / n as f32;
        let sag = 4.0 * t * (1.0 - t) * len * 0.03;
        let p = dir * (len * t) + Vec3::Z * (to.z * t - sag);
        b.boxr(Surface::Timber, p, Vec3::new(len / n as f32 * 0.92, w, 0.14), rot);
        for sd in [-1.0f32, 1.0] {
            b.boxr(Surface::Frame, p + side * (sd * w / 2.0) + Vec3::Z * 1.0, Vec3::new(len / n as f32 + 0.05, 0.08, 0.08), rot);
            if k % 2 == 0 {
                b.boxr(Surface::Frame, p + side * (sd * w / 2.0) + Vec3::Z * 0.5, Vec3::new(0.08, 0.08, 1.0), rot);
            }
        }
    }
    b.finish()
}

// ------------------------------------------------------------------------------------------------ the islands'
// pieces (Kaelthos): stilt huts under thatch, boats, a lighthouse, piers

/// A steep four-sided thatch roof (a hip roof) over a `w` by `d` box whose walls end at `z0`, overhanging `o`.
pub fn hip_roof(b: &mut Builder, c: Vec3, w: f32, d: f32, z0: f32, rise: f32, o: f32, s: Surface) {
    let (hw, hd) = (w / 2.0 + o, d / 2.0 + o);
    let ridge = (hw - hd).max(0.0);
    let top = c + Vec3::Z * (z0 + rise);
    let (r0, r1) = (top - Vec3::X * ridge, top + Vec3::X * ridge);
    let e = c + Vec3::Z * (z0 - o * 0.4);
    let (a, bb, cc, dd) = (e + Vec3::new(-hw, -hd, 0.0), e + Vec3::new(hw, -hd, 0.0), e + Vec3::new(hw, hd, 0.0), e + Vec3::new(-hw, hd, 0.0));
    let n = |p: Vec3, q: Vec3, r: Vec3| (q - p).cross(r - p).normalize();
    // front and back (trapezoids as two triangles each), the two ends
    b.tri(s, a, bb, r1, n(a, bb, r1));
    b.tri(s, a, r1, r0, n(a, r1, r0));
    b.tri(s, cc, dd, r0, n(cc, dd, r0));
    b.tri(s, cc, r0, r1, n(cc, r0, r1));
    b.tri(s, bb, cc, r1, n(bb, cc, r1));
    b.tri(s, dd, a, r0, n(dd, a, r0));
    // the thatch's thickness at the eaves
    b.boxa(s, e + Vec3::new(-hw, -hd, -0.25), e + Vec3::new(hw, -hd + 0.4, 0.05));
    b.boxa(s, e + Vec3::new(-hw, hd - 0.4, -0.25), e + Vec3::new(hw, hd, 0.05));
}

/// An island hut on stilts, `w` by `d`, its front (with steps) on y = 0: a floor on posts, plank walls, wide
/// openings, a deep thatch roof, a veranda across the front.
pub fn stilt_hut(w: f32, d: f32, seed: u64) -> Building {
    let mut s = seed | 1;
    let mut b = Builder::new();
    let (w, d) = (w.min(9.0), d.min(8.0));
    let lift = 1.6 + rnd(&mut s) * 1.0;
    let c = Vec3::new(0.0, d / 2.0 + 1.6, 0.0);
    // the posts
    for (px, py) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (0.0, -1.0), (0.0, 1.0)] {
        let p = c + Vec3::new(px * (w / 2.0 - 0.2), py * (d / 2.0 + 1.4 * (py < 0.0) as i32 as f32 - 0.2), 0.0);
        b.boxa(Surface::Timber, p + Vec3::new(-0.14, -0.14, -1.0), p + Vec3::new(0.14, 0.14, lift));
    }
    // the floor and the veranda
    b.boxa(Surface::Timber, c + Vec3::new(-w / 2.0, -d / 2.0 - 1.6, lift), c + Vec3::new(w / 2.0, d / 2.0, lift + 0.2));
    // the walls: planks, with wide openings and a door
    let h = 2.4;
    let z = lift + 0.2;
    b.boxa(Surface::Timber, c + Vec3::new(-w / 2.0 + 0.2, d / 2.0 - 0.3, z), c + Vec3::new(w / 2.0 - 0.2, d / 2.0 - 0.1, z + h));
    for side in [-1.0f32, 1.0] {
        b.boxa(Surface::Timber, c + Vec3::new(side * (w / 2.0 - 0.3) - 0.1, -d / 2.0, z), c + Vec3::new(side * (w / 2.0 - 0.3) + 0.1, d / 2.0 - 0.2, z + h));
        b.boxa(Surface::Glass, c + Vec3::new(side * (w / 2.0 - 0.18) - 0.05, -0.6, z + 0.9), c + Vec3::new(side * (w / 2.0 - 0.18) + 0.05, 0.6, z + 1.8));
    }
    b.boxa(Surface::Timber, c + Vec3::new(-w / 2.0 + 0.2, -d / 2.0, z), c + Vec3::new(-0.6, -d / 2.0 + 0.2, z + h));
    b.boxa(Surface::Timber, c + Vec3::new(0.6, -d / 2.0, z), c + Vec3::new(w / 2.0 - 0.2, -d / 2.0 + 0.2, z + h));
    b.boxa(Surface::Timber, c + Vec3::new(-0.6, -d / 2.0, z + 2.0), c + Vec3::new(0.6, -d / 2.0 + 0.2, z + h));
    b.boxa(Surface::Door, c + Vec3::new(-0.55, -d / 2.0 + 0.05, z), c + Vec3::new(0.55, -d / 2.0 + 0.15, z + 2.0));
    // the veranda's posts up to the thatch, its rail on them with uprights between, and the steps down
    let vy = -d / 2.0 - 1.55;
    for x in [-w / 2.0 + 0.12, -0.95, 0.95, w / 2.0 - 0.12] {
        b.boxa(Surface::Timber, c + Vec3::new(x - 0.09, vy - 0.09, z), c + Vec3::new(x + 0.09, vy + 0.09, z + h + 0.1));
    }
    for q in [-1.0f32, 1.0] {
        let (x0, x1) = if q < 0.0 { (-w / 2.0 + 0.1, -0.95) } else { (0.95, w / 2.0 - 0.1) };
        for up in [0.18f32, 0.90] {
            b.boxa(Surface::Frame, c + Vec3::new(x0, vy - 0.05, z + up), c + Vec3::new(x1, vy + 0.05, z + up + 0.09));
        }
        let n = ((x1 - x0) / 0.38) as i32;
        for k in 1..n {
            let x = x0 + (x1 - x0) * k as f32 / n as f32;
            b.boxa(Surface::Frame, c + Vec3::new(x - 0.03, vy - 0.03, z + 0.2), c + Vec3::new(x + 0.03, vy + 0.03, z + 0.92));
        }
        // the rail round the veranda's end, back to the wall
        let x = q * (w / 2.0 - 0.1);
        b.boxa(Surface::Frame, c + Vec3::new(x - 0.05, vy, z + 0.90), c + Vec3::new(x + 0.05, -d / 2.0, z + 0.99));
        // a window each side of the door, lit, its shutters painted, flowers under it
        let x = q * (0.6 + (w / 2.0 - 0.8) / 2.0);
        let face = -d / 2.0 - 0.02;
        b.boxa(Surface::Frame, c + Vec3::new(x - 0.52, face - 0.04, z + 0.72), c + Vec3::new(x + 0.52, face + 0.1, z + 1.78));
        b.boxa(Surface::LitGlass, c + Vec3::new(x - 0.42, face - 0.08, z + 0.82), c + Vec3::new(x + 0.42, face + 0.1, z + 1.68));
        for e in [-1.0f32, 1.0] {
            b.boxa(Surface::Shutter, c + Vec3::new(x + e * 0.74 - 0.19, face - 0.08, z + 0.74), c + Vec3::new(x + e * 0.74 + 0.19, face, z + 1.76));
        }
        // the stairs' sides
        let (a, e) = (c + Vec3::new(q * 0.74, -d / 2.0 - 1.6, lift + 0.05), c + Vec3::new(q * 0.74, -d / 2.0 - 1.6 - (lift / 0.3) * 0.32 - 0.2, -0.15));
        let v = e - a;
        b.boxr(Surface::Timber, (a + e) * 0.5, Vec3::new(0.10, 0.26, v.length()), Quat::from_rotation_arc(Vec3::Z, v.normalize()));
    }
    // a garland of flowers looped between the posts, a lantern hung by the steps
    let loops = [(-w / 2.0 + 0.12, -0.95f32), (-0.95, 0.95), (0.95, w / 2.0 - 0.12)];
    for (x0, x1) in loops {
        let n = ((x1 - x0) / 0.24) as i32;
        for k in 0..=n {
            let t = k as f32 / n as f32;
            let p = c + Vec3::new(x0 + (x1 - x0) * t, vy - 0.12, z + h - 0.10 - 0.42 * (1.0 - (2.0 * t - 1.0).powi(2)));
            b.boxr([Surface::Awning, Surface::Shutter, Surface::Plaster][k as usize % 3], p, Vec3::splat(0.17), Quat::from_rotation_z(k as f32) * Quat::from_rotation_x(0.6));
        }
    }
    b.boxa(Surface::LitGlass, c + Vec3::new(1.12, vy - 0.12, z + 1.55), c + Vec3::new(1.34, vy + 0.10, z + 1.88));
    b.boxa(Surface::Iron, c + Vec3::new(1.08, vy - 0.16, z + 1.88), c + Vec3::new(1.38, vy + 0.14, z + 1.95));
    let steps = (lift / 0.3) as u32;
    for k in 0..steps {
        let y = -d / 2.0 - 1.6 - (k as f32 + 1.0) * 0.32;
        b.boxa(Surface::Timber, c + Vec3::new(-0.7, y, lift - (k as f32 + 1.0) * 0.3), c + Vec3::new(0.7, y + 0.34, lift - (k as f32 + 1.0) * 0.3 + 0.1));
    }
    // the thatch, deep and steep, over the veranda too
    let mut roof = Builder::new();
    hip_roof(&mut roof, Vec3::ZERO, w, d + 1.6, 0.0, (w.min(d) * 0.75).max(2.6), 0.9, Surface::Terracotta);
    let at = c + Vec3::new(0.0, -0.8, z + h);
    for (sf, m) in roof.finish().parts {
        let dst = b.mesh(sf);
        let base = dst.vertices.len() as u32;
        dst.vertices.extend(m.vertices.into_iter().map(|mut v| { v.pos = (Vec3::from(v.pos) + at).into(); v }));
        dst.indices.extend(m.indices.into_iter().map(|i| i + base));
    }
    b.finish()
}

/// A sailing boat at the waterline (z = 0), bow along +x: a curved hull, a deck, a mast and a sail.
pub fn boat(seed: u64, len: f32) -> Building {
    let mut s = seed | 1;
    let mut b = Builder::new();
    let w = len * 0.32;
    let n = 8;
    for k in 0..n {
        let t0 = k as f32 / n as f32;
        let t1 = (k + 1) as f32 / n as f32;
        let half = |t: f32| w / 2.0 * (1.0 - (2.0 * t - 1.0).powi(4)).max(0.0).sqrt().max(0.06);
        let x0 = -len / 2.0 + t0 * len;
        let x1 = -len / 2.0 + t1 * len;
        let (h0, h1) = (half(t0), half(t1));
        // each side's plank: from the keel up to the gunwale
        for side in [-1.0f32, 1.0] {
            let (a, bb) = (Vec3::new(x0, side * h0, 0.6), Vec3::new(x1, side * h1, 0.6));
            let (c, d) = (Vec3::new(x1, side * h1 * 0.3, -0.7), Vec3::new(x0, side * h0 * 0.3, -0.7));
            let nrm = Vec3::new(0.0, side, -0.4).normalize();
            if side > 0.0 { b.tri(Surface::Timber, a, bb, c, nrm); b.tri(Surface::Timber, a, c, d, nrm); } else { b.tri(Surface::Timber, bb, a, d, nrm); b.tri(Surface::Timber, bb, d, c, nrm); }
        }
        b.boxa(Surface::Timber, Vec3::new(x0, -h0.min(h1) * 0.9, 0.35), Vec3::new(x1, h0.min(h1) * 0.9, 0.45));
    }
    // a painted band along the gunwale
    b.boxa(Surface::Frame, Vec3::new(-len * 0.42, -w * 0.47, 0.5), Vec3::new(len * 0.42, -w * 0.44, 0.7));
    b.boxa(Surface::Frame, Vec3::new(-len * 0.42, w * 0.44, 0.5), Vec3::new(len * 0.42, w * 0.47, 0.7));
    let mast = len * (0.9 + rnd(&mut s) * 0.3);
    b.cyl(Surface::Timber, Vec3::new(len * 0.05, 0.0, 0.4), 0.12 + len * 0.004, mast, 6, true);
    // the sail: a tall triangle with a boom
    b.boxa(Surface::Timber, Vec3::new(len * 0.05 - len * 0.45, -0.08, 1.6), Vec3::new(len * 0.05, 0.08, 1.75));
    b.tri(Surface::Awning, Vec3::new(len * 0.05, 0.0, 1.8), Vec3::new(len * 0.05 - len * 0.44, 0.0, 1.8), Vec3::new(len * 0.05, 0.0, mast), Vec3::Y);
    b.tri(Surface::Awning, Vec3::new(len * 0.05 - len * 0.44, 0.0, 1.8), Vec3::new(len * 0.05, 0.0, 1.8), Vec3::new(len * 0.05, 0.0, mast), -Vec3::Y);
    b.tri(Surface::Awning, Vec3::new(len * 0.07, 0.0, 1.0), Vec3::new(len * 0.07, 0.0, mast * 0.9), Vec3::new(len * 0.46, 0.0, 0.7), Vec3::Y);
    b.tri(Surface::Awning, Vec3::new(len * 0.07, 0.0, mast * 0.9), Vec3::new(len * 0.07, 0.0, 1.0), Vec3::new(len * 0.46, 0.0, 0.7), -Vec3::Y);
    b.finish()
}

/// A lighthouse on its rock: a tapering white tower banded in red, a gallery, the lantern room, a dome.
pub fn lighthouse(seed: u64) -> Building {
    let mut s = seed | 1;
    let mut b = Builder::new();
    let h = 24.0 + rnd(&mut s) * 6.0;
    b.cyl(Surface::Stone, Vec3::new(0.0, 0.0, -2.0), 6.0, 3.0, 20, true);
    let bands = 6;
    for k in 0..bands {
        let z0 = 1.0 + k as f32 * (h - 1.0) / bands as f32;
        let r = 3.4 - 1.2 * (k as f32 / bands as f32);
        let sf = if k % 2 == 0 { Surface::Plaster } else { Surface::Awning };
        b.cyl(sf, Vec3::new(0.0, 0.0, z0), r, (h - 1.0) / bands as f32, 18, false);
    }
    b.cyl(Surface::Stone, Vec3::new(0.0, 0.0, h), 3.0, 0.5, 18, true);
    b.cyl(Surface::Frame, Vec3::new(0.0, 0.0, h + 0.5), 3.0, 0.9, 18, false);
    b.cyl(Surface::Glass, Vec3::new(0.0, 0.0, h + 0.5), 1.6, 2.6, 12, false);
    dome(&mut b, Surface::Slate, Vec3::new(0.0, 0.0, h + 3.1), 1.8, 1.0, 12);
    b.boxa(Surface::Door, Vec3::new(-0.6, -3.45, 1.0), Vec3::new(0.6, -3.2, 3.2));
    b.finish()
}

/// A wooden pier from (0, 0) out along +y, `len` long, on piles, deck at z = 0 (just above the water).
pub fn pier(len: f32, w: f32) -> Building {
    let mut b = Builder::new();
    b.boxa(Surface::Timber, Vec3::new(-w / 2.0, 0.0, -0.25), Vec3::new(w / 2.0, len, 0.0));
    let n = (len / 4.0) as u32;
    for k in 0..=n {
        let y = k as f32 * len / n as f32;
        for side in [-1.0f32, 1.0] {
            b.boxa(Surface::Timber, Vec3::new(side * (w / 2.0 - 0.15) - 0.15, y - 0.15, -6.0), Vec3::new(side * (w / 2.0 - 0.15) + 0.15, y + 0.15, 0.9));
        }
    }
    b.finish()
}

// ------------------------------------------------------------------------------------------------ the north's
// pieces (Hrimgard): longhouses, a tiered stave hall, the jarl's hall, palisades and timber towers, icebergs

/// A northern longhouse, `w` along the street by `d` deep, its long side and door on y = 0: low timber walls on a
/// stone footing, a steep shingled roof sweeping down near the ground, crossed carved boards at the gable tops,
/// a smoke hole, a porch over the door.
pub fn longhouse(w: f32, d: f32, seed: u64) -> Building {
    let mut s = seed | 1;
    let mut b = Builder::new();
    let (w, d) = (w.max(6.0), d.clamp(6.0, 9.0));
    let h = 2.6 + rnd(&mut s) * 0.6;
    let c = Vec3::new(0.0, d / 2.0, 0.0);
    b.boxa(Surface::Stone, c + Vec3::new(-w / 2.0, -d / 2.0, -1.0), c + Vec3::new(w / 2.0, d / 2.0, 0.5));
    b.boxa(Surface::Timber, c + Vec3::new(-w / 2.0 + 0.1, -d / 2.0 + 0.1, 0.5), c + Vec3::new(w / 2.0 - 0.1, d / 2.0 - 0.1, h));
    // posts along the walls
    let n = (w / 2.4) as u32;
    for k in 0..=n {
        let x = -w / 2.0 + 0.2 + k as f32 * (w - 0.4) / n as f32;
        for y in [-d / 2.0 + 0.02, d / 2.0 - 0.02] {
            b.boxa(Surface::Door, c + Vec3::new(x - 0.14, y - 0.14, 0.4), c + Vec3::new(x + 0.14, y + 0.14, h));
        }
    }
    // small shuttered windows
    for k in 0..(n / 2).max(1) {
        let x = -w / 2.0 + w * (k as f32 + 0.75) / ((n / 2).max(1) as f32 + 0.5);
        if x.abs() < 1.6 {
            continue;
        }
        b.boxa(Surface::Frame, c + Vec3::new(x - 0.46, -d / 2.0 - 0.02, 1.09), c + Vec3::new(x + 0.46, -d / 2.0 + 0.1, 1.96));
        b.boxa(Surface::LitGlass, c + Vec3::new(x - 0.36, -d / 2.0 - 0.06, 1.19), c + Vec3::new(x + 0.36, -d / 2.0 + 0.1, 1.86));
        for q in [-1.0f32, 1.0] {
            b.boxa(Surface::Shutter, c + Vec3::new(x + q * 0.70 - 0.22, -d / 2.0 - 0.08, 1.10), c + Vec3::new(x + q * 0.70 + 0.22, -d / 2.0 + 0.02, 1.95));
        }
    }
    // the roof: steep, low eaves, wide overhang
    let rise = d * 0.85;
    // the roof lies under snow: its thatch and shingles show only at the eaves
    gable_roof(&mut b, c, w, d, h, rise, 0.45, Surface::Plaster, Surface::Timber);
    b.boxa(Surface::Slate, c + Vec3::new(-w / 2.0 - 0.45, -d / 2.0 - 0.5, h - 0.35), c + Vec3::new(w / 2.0 + 0.45, -d / 2.0 - 0.2, h - 0.05));
    b.boxa(Surface::Slate, c + Vec3::new(-w / 2.0 - 0.45, d / 2.0 + 0.2, h - 0.35), c + Vec3::new(w / 2.0 + 0.45, d / 2.0 + 0.5, h - 0.05));
    // crossed carved boards at each gable top
    // (the barge boards run up each slope and on past the ridge, crossing there like horns)
    let half = d / 2.0 + 0.45;
    let a = rise.atan2(half);
    for end in [-1.0f32, 1.0] {
        let top = c + Vec3::new(end * (w / 2.0 + 0.5), 0.0, h + rise + 0.3);
        for side in [-1.0f32, 1.0] {
            let dir = Vec3::new(0.0, -side * a.cos(), a.sin());
            b.boxr(Surface::Door, top - dir * 0.4, Vec3::new(0.2, 3.2, 0.28), Quat::from_rotation_x(-side * a));
        }
    }
    // each end: a heavy tie beam over the wall's head, posts, a king post and struts in the gable, a lit window under
    // the peak and one by the hearth, a round painted shield, the barge boards down both slopes
    for end in [-1.0f32, 1.0] {
        let x = c.x + end * (w / 2.0 + 0.02);
        let y0 = c.y;
        b.boxa(Surface::Door, Vec3::new(x - 0.13, y0 - d / 2.0 - 0.1, h - 0.16), Vec3::new(x + 0.13, y0 + d / 2.0 + 0.1, h + 0.18));
        for y in [-d / 2.0 + 0.05, -d / 6.0, d / 6.0, d / 2.0 - 0.05] {
            b.boxa(Surface::Door, Vec3::new(x - 0.12, y0 + y - 0.13, 0.4), Vec3::new(x + 0.10, y0 + y + 0.13, h));
        }
        b.boxa(Surface::Door, Vec3::new(x - 0.09, y0 - 0.13, h), Vec3::new(x + 0.09, y0 + 0.13, h + rise * 0.86));
        b.boxa(Surface::Door, Vec3::new(x - 0.08, y0 - d * 0.27, h + rise * 0.40), Vec3::new(x + 0.08, y0 + d * 0.27, h + rise * 0.40 + 0.22));
        for q in [-1.0f32, 1.0] {
            b.boxa(Surface::Frame, Vec3::new(x - 0.06, y0 + q * 0.62 - 0.36, h + 0.55), Vec3::new(x + 0.06, y0 + q * 0.62 + 0.36, h + 1.45));
            b.boxa(Surface::LitGlass, Vec3::new(x - 0.09, y0 + q * 0.62 - 0.27, h + 0.64), Vec3::new(x + 0.09, y0 + q * 0.62 + 0.27, h + 1.36));
            let (foot, head) = (Vec3::new(x + end * 0.46, y0 + q * half, h), Vec3::new(x + end * 0.46, y0, h + rise));
            let v = head - foot;
            b.boxr(Surface::Door, (foot + head) * 0.5, Vec3::new(0.12, 0.36, v.length()), Quat::from_rotation_x(-(v.y.atan2(v.z))));
        }
        for (r, sf, out) in [(0.52f32, Surface::Shutter, 0.10f32), (0.36, Surface::Frame, 0.14), (0.14, Surface::Iron, 0.20)] {
            for k in 0..3 {
                b.boxr(sf, Vec3::new(x + end * out, y0, 1.55), Vec3::new(0.05, r * 1.86, r * 0.99), Quat::from_rotation_x(k as f32 * std::f32::consts::FRAC_PI_3));
            }
        }
    }
    // a smoke hole's little roof on the ridge
    b.boxa(Surface::Plaster, c + Vec3::new(-0.7, -0.6, h + rise - 0.2), c + Vec3::new(0.7, 0.6, h + rise + 0.5));
    // the porch over the door
    b.boxa(Surface::Door, Vec3::new(-0.7, -0.15, 0.0), Vec3::new(0.7, 0.15, 2.2));
    let mut porch = Builder::new();
    gable_roof(&mut porch, Vec3::ZERO, 2.4, 2.2, 2.5, 1.4, 0.2, Surface::Plaster, Surface::Timber);
    for (sf, m) in porch.finish().parts {
        let dst = b.mesh(sf);
        let base = dst.vertices.len() as u32;
        // the porch's ridge runs out from the wall (along y): turn it a quarter round
        dst.vertices.extend(m.vertices.into_iter().map(|mut v| {
            let p = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2) * Vec3::from(v.pos) + Vec3::new(0.0, -1.0, 0.0);
            v.pos = p.into();
            v.normal = (Quat::from_rotation_z(std::f32::consts::FRAC_PI_2) * Vec3::from(v.normal)).into();
            v
        }));
        dst.indices.extend(m.indices.into_iter().map(|i| i + base));
    }
    for x in [-1.1f32, 1.1] {
        b.boxa(Surface::Door, Vec3::new(x - 0.1, -2.1, 0.0), Vec3::new(x + 0.1, -1.9, 2.5));
    }
    b.finish()
}

/// A square-tiered roof: `tiers` steep pyramids stacked and shrinking, each on a short wall.
fn tiered_roof(b: &mut Builder, c: Vec3, r: f32, tiers: u32) {
    let mut z = c.z;
    let mut rr = r;
    for t in 0..tiers {
        b.cone(Surface::Slate, Vec3::new(c.x, c.y, z), rr * 1.4, rr * 1.1, 4);
        z += rr * 0.75;
        rr *= 0.62;
        if t + 1 < tiers {
            b.boxa(Surface::Timber, Vec3::new(c.x - rr, c.y - rr, z - 0.2), Vec3::new(c.x + rr, c.y + rr, z + rr * 0.9));
            z += rr * 0.9;
        }
    }
    b.cyl(Surface::Frame, Vec3::new(c.x, c.y, z + rr * 0.6), 0.15, 2.4, 6, true);
}

/// The north's temple: a stave hall of dark timber under three tiers of steep shingled roofs, a covered walk
/// round its foot, carved crossed boards on the gables, a door on the front (-y).
pub fn stave_hall(seed: u64, size: f32) -> Building {
    let mut s = seed | 1;
    let mut b = Builder::new();
    let k = size;
    let r = 7.0 * k;
    let c = Vec3::new(0.0, r + 4.0 * k, 0.0);
    b.boxa(Surface::Stone, c + Vec3::new(-r - 3.0 * k, -r - 3.0 * k, -1.2), c + Vec3::new(r + 3.0 * k, r + 3.0 * k, 0.6));
    b.boxa(Surface::Timber, c + Vec3::new(-r, -r, 0.6), c + Vec3::new(r, r, 7.0 * k));
    // the covered walk round it: low walls, a lean-to roof
    b.boxa(Surface::Timber, c + Vec3::new(-r - 2.6 * k, -r - 2.6 * k, 0.6), c + Vec3::new(r + 2.6 * k, -r - 2.3 * k, 2.4 * k));
    b.cone(Surface::Slate, c + Vec3::Z * (2.4 * k), (r + 3.0 * k) * 1.414, 3.8 * k, 4);
    tiered_roof(&mut b, c + Vec3::Z * (7.0 * k), r, 3);
    for (i, a) in [0.0f32, 1.5708, 3.1416, 4.7124].iter().enumerate() {
        let out = Vec3::new(a.cos(), a.sin(), 0.0);
        let p = c + out * (r + 0.1) + Vec3::Z * (4.0 * k);
        b.boxr(Surface::Glass, p, Vec3::new(0.2, 1.0 * k, 1.6 * k), Quat::from_rotation_z(*a));
        // dragon-headed crossed boards over each face
        let top = c + out * (r * 1.25) + Vec3::Z * (9.0 * k);
        for side in [-1.0f32, 1.0] {
            b.boxr(Surface::Door, top + Vec3::Z * (0.4 * k), Vec3::new(0.25, 0.25, 2.4 * k), Quat::from_rotation_z(*a) * Quat::from_rotation_x(side * 0.55) * Quat::from_rotation_z(i as f32 * 0.0));
        }
    }
    b.boxa(Surface::Door, c + Vec3::new(-1.0 * k, -r - 2.9 * k, 0.6), c + Vec3::new(1.0 * k, -r - 2.5 * k, 3.4 * k));
    let _ = rnd(&mut s);
    b.finish()
}

/// A run of palisade from `a` to `c` (wall bottoms), `h` tall: sharpened logs side by side on a bank.
pub fn palisade_run(a: Vec3, c: Vec3, h: f32) -> Building {
    let mut b = Builder::new();
    let dir = (c - a).normalize();
    let len = (c - a).length();
    let rot = Quat::from_rotation_z(dir.y.atan2(dir.x));
    b.boxr(Surface::Stone, (a + c) * 0.5 + Vec3::Z * 0.2, Vec3::new(len, 2.6, 1.6), rot);
    let n = (len / 0.55).ceil() as u32;
    for k in 0..n {
        let p = a + dir * ((k as f32 + 0.5) * len / n as f32);
        let hh = h * (0.92 + ((k * 7) % 5) as f32 * 0.03);
        b.cyl(Surface::Timber, p, 0.27, hh, 6, false);
        b.cone(Surface::Timber, p + Vec3::Z * hh, 0.27, 0.6, 6);
    }
    // the walkway behind
    let inn = Vec3::new(-dir.y, dir.x, 0.0);
    b.boxr(Surface::Timber, (a + c) * 0.5 + inn * 1.0 + Vec3::Z * (h - 1.6), Vec3::new(len, 1.4, 0.2), rot);
    b.finish()
}

/// A square timber watchtower `h` tall on four legs, a walled platform and a steep little roof.
pub fn timber_tower(seed: u64, h: f32) -> Building {
    let mut s = seed | 1;
    let mut b = Builder::new();
    let r = 2.4;
    for (x, y) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        b.boxa(Surface::Timber, Vec3::new(x * r - 0.2, y * r - 0.2, -1.0), Vec3::new(x * r + 0.2, y * r + 0.2, h));
    }
    for z in [h * 0.33, h * 0.66] {
        b.boxa(Surface::Timber, Vec3::new(-r, -r, z), Vec3::new(r, r, z + 0.2));
    }
    b.boxa(Surface::Timber, Vec3::new(-r - 0.4, -r - 0.4, h - 2.6), Vec3::new(r + 0.4, r + 0.4, h - 1.4));
    b.boxa(Surface::Timber, Vec3::new(-r - 0.4, -r - 0.4, h - 2.8), Vec3::new(r + 0.4, r + 0.4, h - 2.6));
    b.cone(Surface::Slate, Vec3::new(0.0, 0.0, h), (r + 0.8) * 1.414, 3.0 + rnd(&mut s), 4);
    b.finish()
}

/// The jarl's hall (Hrimgard's castles): a great longhouse with a tall roof inside a ring of palisade with timber
/// towers, a gate on the front (-y), smaller halls and a stave hall round the yard.
pub fn jarls_hall(seed: u64, size: f32) -> Building {
    let mut s = seed | 1;
    let mut b = Builder::new();
    let k = size;
    let add = |b: &mut Builder, part: Building, at: glam::Mat4| {
        for (sf, m) in part.parts {
            let dst = b.mesh(sf);
            let base = dst.vertices.len() as u32;
            dst.vertices.extend(m.vertices.into_iter().map(|mut v| {
                v.pos = at.transform_point3(Vec3::from(v.pos)).into();
                v.normal = at.transform_vector3(Vec3::from(v.normal)).normalize().into();
                v
            }));
            dst.indices.extend(m.indices.into_iter().map(|i| i + base));
        }
    };
    // the great hall: a longhouse scaled up
    add(&mut b, longhouse(36.0, 9.0, seed), glam::Mat4::from_translation(Vec3::new(0.0, 8.0 * k, 0.0)) * glam::Mat4::from_scale(Vec3::new(1.15 * k, 1.5 * k, 1.9 * k)));
    // smaller halls along the sides
    for side in [-1.0f32, 1.0] {
        add(&mut b, longhouse(16.0, 7.0, seed + 3 + side as u64), glam::Mat4::from_translation(Vec3::new(side * 30.0 * k, -6.0 * k, 0.0)) * glam::Mat4::from_rotation_z(side * std::f32::consts::FRAC_PI_2));
    }
    add(&mut b, stave_hall(seed + 9, 0.7 * k), glam::Mat4::from_translation(Vec3::new(-22.0 * k, 26.0 * k, 0.0)));
    // the palisade ring, with towers and the gate
    let rad = 48.0 * k;
    let n = 16;
    for i in 0..n {
        let a0 = -std::f32::consts::FRAC_PI_2 + i as f32 / n as f32 * std::f32::consts::TAU;
        let a1 = a0 + std::f32::consts::TAU / n as f32;
        let (p, q) = (Vec3::new(a0.cos(), a0.sin(), 0.0) * rad, Vec3::new(a1.cos(), a1.sin(), 0.0) * rad);
        if i == 0 {
            // the gate: a gap between two towers
            let mid = (p + q) * 0.5;
            let dir = (q - p).normalize();
            add(&mut b, palisade_run(p, mid - dir * 3.5, 6.0), glam::Mat4::IDENTITY);
            add(&mut b, palisade_run(mid + dir * 3.5, q, 6.0), glam::Mat4::IDENTITY);
            for sd in [-1.0f32, 1.0] {
                add(&mut b, timber_tower(seed + 20 + i as u64, 11.0), glam::Mat4::from_translation(mid + dir * (sd * 5.8)));
            }
            b.boxa(Surface::Timber, mid + Vec3::new(-6.0, -1.0, 8.6), mid + Vec3::new(6.0, 1.0, 9.0));
            continue;
        }
        add(&mut b, palisade_run(p, q, 6.0), glam::Mat4::IDENTITY);
        if i % 4 == 0 {
            add(&mut b, timber_tower(seed + 30 + i as u64, 10.0 + rnd(&mut s) * 2.0), glam::Mat4::from_translation(p));
        }
    }
    b.finish()
}

/// An iceberg at the waterline (z = 0): a jagged white block, most of it under water.
pub fn iceberg(seed: u64, size: f32) -> MeshData {
    let mut s = seed | 1;
    let mut m = MeshData::default();
    let segs = 9u32;
    let rings = [(-0.9f32, 0.75f32), (0.0, 1.0), (0.35, 0.9), (0.7, 0.55), (0.95, 0.2)];
    let jag: Vec<f32> = (0..segs).map(|_| 0.7 + rnd(&mut s) * 0.5).collect();
    let tops: Vec<f32> = (0..segs).map(|_| 0.75 + rnd(&mut s) * 0.5).collect();
    for (j, (z, r)) in rings.iter().enumerate() {
        for k in 0..=segs {
            let kk = (k % segs) as usize;
            let a = k as f32 / segs as f32 * std::f32::consts::TAU;
            let rr = r * jag[kk] * size;
            let zz = if *z > 0.0 { z * size * 0.8 * tops[kk] } else { z * size * 0.8 };
            let n = Vec3::new(a.cos(), a.sin(), 0.3 + j as f32 * 0.2).normalize();
            m.vertices.push(Vertex { pos: [a.cos() * rr, a.sin() * rr, zz], normal: n.into(), uv: [k as f32 / segs as f32, j as f32 / 4.0] });
        }
    }
    let row = segs + 1;
    for j in 0..(rings.len() as u32 - 1) {
        for k in 0..segs {
            let i = j * row + k;
            m.indices.extend([i, i + 1, i + row + 1, i, i + row + 1, i + row]);
        }
    }
    let top = m.vertices.len() as u32;
    m.vertices.push(Vertex { pos: [0.0, 0.0, size * 0.85], normal: [0.0, 0.0, 1.0], uv: [0.5, 1.0] });
    let last = (rings.len() as u32 - 1) * row;
    for k in 0..segs {
        m.indices.extend([last + k, last + k + 1, top]);
    }
    m
}

/// A palisade town's gate: two timber towers either side of the road (along y), a walkway over it.
pub fn palisade_gate(seed: u64) -> Building {
    let mut b = Builder::new();
    for (i, sd) in [-1.0f32, 1.0].iter().enumerate() {
        for (sf, m) in timber_tower(seed + i as u64, 12.0).parts {
            let dst = b.mesh(sf);
            let base = dst.vertices.len() as u32;
            dst.vertices.extend(m.vertices.into_iter().map(|mut v| { v.pos[0] += sd * 6.0; v }));
            dst.indices.extend(m.indices.into_iter().map(|i| i + base));
        }
    }
    b.boxa(Surface::Timber, Vec3::new(-6.0, -1.2, 8.6), Vec3::new(6.0, 1.2, 9.0));
    b.boxa(Surface::Timber, Vec3::new(-6.0, -1.3, 9.0), Vec3::new(6.0, -1.1, 10.1));
    b.finish()
}

// ------------------------------------------------------------------------------------------------ the steppe's
// pieces (Aurelan): felt tents, the khan's court, standing stones, the floating stones

/// A round felt tent of radius `r`, its door on the front (-y) at y = -r from its middle (placed at (0, r)):
/// a low lattice wall under felt, a shallow cone roof, a crown ring, coloured bands, a painted door.
pub fn yurt(r: f32, seed: u64) -> Building {
    let mut s = seed | 1;
    let mut b = Builder::new();
    let c = Vec3::new(0.0, r, 0.0);
    let wall = 1.7 + r * 0.12;
    b.cyl(Surface::Stone, c - Vec3::Z * 0.6, r + 0.2, 0.75, 20, true);
    b.cyl(Surface::Plaster, c + Vec3::Z * 0.15, r, wall, 20, false);
    // bands round the felt
    b.cyl(Surface::Frame, c + Vec3::Z * (wall * 0.35), r + 0.04, 0.22, 20, false);
    b.cyl(Surface::Frame, c + Vec3::Z * (wall - 0.1), r + 0.06, 0.3, 20, false);
    b.cone(Surface::Plaster, c + Vec3::Z * (wall + 0.1), r + 0.25, r * 0.55, 20);
    // ropes down the roof
    for k in 0..8 {
        let a = k as f32 / 8.0 * std::f32::consts::TAU + 0.2;
        let p = c + Vec3::new(a.cos(), a.sin(), 0.0) * (r * 0.55) + Vec3::Z * (wall + 0.1 + r * 0.55 * 0.45);
        b.boxr(Surface::Frame, p, Vec3::new(r * 0.95, 0.1, 0.08), Quat::from_rotation_z(a) * Quat::from_rotation_y(-0.5));
    }
    b.cyl(Surface::Timber, c + Vec3::Z * (wall + r * 0.5), r * 0.16, 0.35, 10, true);
    // the door with its painted frame
    b.boxa(Surface::Awning, Vec3::new(-0.6, -0.08, 0.15), Vec3::new(0.6, 0.12, 1.75));
    b.boxa(Surface::Door, Vec3::new(-0.45, -0.14, 0.15), Vec3::new(0.45, 0.0, 1.6));
    if rnd(&mut s) < 0.35 {
        // a smoke pipe
        b.cyl(Surface::Timber, c + Vec3::new(r * 0.25, 0.0, wall + r * 0.3), 0.1, 1.4, 6, true);
    }
    b.finish()
}

/// The khan's court (Aurelan's castles): a square of rammed-earth walls with corner towers and a gate, the great
/// tent (a yurt eight times the size) in the middle, smaller tents and a ring of banner poles round it.
pub fn khan_court(seed: u64, size: f32) -> Building {
    let mut s = seed | 1;
    let mut b = Builder::new();
    let k = size;
    let add = |b: &mut Builder, part: Building, at: glam::Mat4| {
        for (sf, m) in part.parts {
            let dst = b.mesh(sf);
            let base = dst.vertices.len() as u32;
            dst.vertices.extend(m.vertices.into_iter().map(|mut v| {
                v.pos = at.transform_point3(Vec3::from(v.pos)).into();
                v.normal = at.transform_vector3(Vec3::from(v.normal)).normalize().into();
                v
            }));
            dst.indices.extend(m.indices.into_iter().map(|i| i + base));
        }
    };
    let half = 55.0 * k;
    let corners = [Vec3::new(-half, -half, 0.0), Vec3::new(half, -half, 0.0), Vec3::new(half, half, 0.0), Vec3::new(-half, half, 0.0)];
    for i in 0..4 {
        let (a, c) = (corners[i], corners[(i + 1) % 4]);
        let runs = if i == 0 { vec![(a, Vec3::new(-7.0, -half, 0.0)), (Vec3::new(7.0, -half, 0.0), c)] } else { vec![(a, c)] };
        for (p, q) in runs {
            let dir = (q - p).normalize();
            let len = (q - p).length();
            let rot = Quat::from_rotation_z(dir.y.atan2(dir.x));
            b.boxr(Surface::Stone, (p + q) * 0.5 + Vec3::Z * 2.5, Vec3::new(len, 2.4, 6.0), rot);
            battlements(&mut b, p + Vec3::Z * 5.5, q + Vec3::Z * 5.5, 0.6);
        }
    }
    for c in corners {
        b.boxa(Surface::Stone, c + Vec3::new(-3.5, -3.5, -1.0), c + Vec3::new(3.5, 3.5, 10.0));
        b.cone(Surface::Plaster, c + Vec3::Z * 10.0, 4.6, 3.2, 12);
    }
    for sd in [-1.0f32, 1.0] {
        let g = Vec3::new(sd * 10.5, -half, 0.0);
        b.boxa(Surface::Stone, g + Vec3::new(-3.5, -3.5, -1.0), g + Vec3::new(3.5, 3.5, 11.0));
        b.cone(Surface::Plaster, g + Vec3::Z * 11.0, 4.6, 3.6, 12);
        b.boxa(Surface::Awning, g + Vec3::new(-1.2, -3.7, 4.0), g + Vec3::new(1.2, -3.55, 9.5));
    }
    // the great tent
    add(&mut b, yurt(5.0, seed), glam::Mat4::from_translation(Vec3::new(0.0, 4.0 * k - 5.0 * 2.6 * k, 0.0)) * glam::Mat4::from_scale(Vec3::splat(2.6 * k)));
    // the smaller tents in a ring
    for i in 0..10 {
        let a = i as f32 / 10.0 * std::f32::consts::TAU + 0.3;
        if (a - 4.71).abs() < 0.5 {
            continue; // keep the way to the gate open
        }
        let p = Vec3::new(a.cos(), a.sin(), 0.0) * (36.0 * k);
        let rot = glam::Mat4::from_rotation_z(a + std::f32::consts::FRAC_PI_2);
        add(&mut b, yurt(3.0 + rnd(&mut s) * 1.2, seed + i as u64), glam::Mat4::from_translation(p) * rot * glam::Mat4::from_translation(Vec3::new(0.0, -3.5, 0.0)));
    }
    // banner poles round the great tent
    for i in 0..12 {
        let a = i as f32 / 12.0 * std::f32::consts::TAU;
        let p = Vec3::new(a.cos(), a.sin(), 0.0) * (22.0 * k) + Vec3::new(0.0, 4.0 * k, 0.0);
        b.cyl(Surface::Timber, p, 0.15, 9.0, 6, true);
        b.boxa(Surface::Awning, p + Vec3::new(0.1, -0.05, 6.0), p + Vec3::new(1.6, 0.05, 8.8));
    }
    b.finish()
}

/// A ring of standing stones round a tall carved pillar: the steppe's shrines.
pub fn standing_stones(seed: u64, r: f32) -> Building {
    let mut s = seed | 1;
    let mut b = Builder::new();
    let n = 9 + (rnd(&mut s) * 4.0) as u32;
    for k in 0..n {
        let a = k as f32 / n as f32 * std::f32::consts::TAU;
        let h = 3.5 + rnd(&mut s) * 2.5;
        let p = Vec3::new(a.cos(), a.sin(), 0.0) * r;
        b.boxr(Surface::Stone, p + Vec3::Z * (h / 2.0 - 0.5), Vec3::new(1.2, 0.8, h), Quat::from_rotation_z(a) * Quat::from_rotation_y((rnd(&mut s) - 0.5) * 0.12));
        if k % 3 == 0 {
            // a lintel across to the next stone
            let q = Vec3::new((a + 0.5 * std::f32::consts::TAU / n as f32).cos(), (a + 0.5 * std::f32::consts::TAU / n as f32).sin(), 0.0) * r;
            b.boxr(Surface::Stone, q + Vec3::Z * (h - 0.2), Vec3::new(0.9, std::f32::consts::TAU * r / n as f32 + 1.2, 0.7), Quat::from_rotation_z(a + std::f32::consts::FRAC_PI_2) * Quat::from_rotation_z(std::f32::consts::FRAC_PI_2));
        }
    }
    b.cyl(Surface::Stone, Vec3::new(0.0, 0.0, -0.5), 1.0, 11.0, 8, true);
    b.cone(Surface::Frame, Vec3::new(0.0, 0.0, 10.5), 1.2, 2.0, 8);
    for k in 0..4 {
        let a = k as f32 * 1.5708;
        b.boxr(Surface::Awning, Vec3::new(a.cos() * 1.6, a.sin() * 1.6, 7.5), Vec3::new(0.1, 1.2, 3.0), Quat::from_rotation_z(a));
    }
    b.finish()
}

/// A floating stone, `size` across: an upturned crag of rock tapering to a point below, a gently rounded grassy top,
/// boulders and a few rocks hanging under it. Returns (rock, grass top); its top's middle is at z = 0.
pub fn floating_stone(seed: u64, size: f32) -> (MeshData, MeshData) {
    let mut s = seed | 1;
    let mut rock = MeshData::default();
    let mut top = MeshData::default();
    // one crag: rings of jagged rock from the rim down to a point, each vertex pushed in or out on its own, and
    // the rings themselves leaning, so it reads as broken rock torn from the ground
    let crag = |rock: &mut MeshData, s: &mut u64, c: Vec3, size: f32, rim: &mut Vec<f32>| {
        let segs = 16u32;
        let rad: Vec<f32> = (0..segs).map(|_| 0.78 + rnd(s) * 0.36).collect();
        let rings: Vec<(f32, f32)> = vec![(0.0, 1.0), (-0.08, 0.97), (-0.22, 0.86), (-0.4, 0.7), (-0.58, 0.55), (-0.78, 0.38), (-0.98, 0.22), (-1.18, 0.1)];
        let lean = Vec3::new(rnd(s) - 0.5, rnd(s) - 0.5, 0.0) * size * 0.25;
        let base = rock.vertices.len() as u32;
        for (j, (z, r)) in rings.iter().enumerate() {
            let t = j as f32 / (rings.len() - 1) as f32;
            for k in 0..=segs {
                let kk = (k % segs) as usize;
                let a = k as f32 / segs as f32 * std::f32::consts::TAU;
                let jag = if j == 0 { 1.0 } else { 0.8 + rnd(s) * 0.4 };
                let jag = if k == segs { 1.0 } else { jag };
                let rr = r * rad[kk] * size * 0.5 * jag;
                let dz = if j == 0 { 0.0 } else { (rnd(s) - 0.5) * size * 0.06 };
                let p = c + Vec3::new(a.cos() * rr, a.sin() * rr, z * size * 0.9 - 0.4 + dz) + lean * t * t;
                let n = Vec3::new(a.cos(), a.sin(), -0.35 - t * 0.6).normalize();
                rock.vertices.push(Vertex { pos: p.into(), normal: n.into(), uv: [k as f32 / segs as f32 * 4.0, j as f32] });
            }
        }
        // close the seam: the last column copies the first
        let row = segs + 1;
        for j in 0..rings.len() as u32 {
            let first = rock.vertices[(base + j * row) as usize];
            rock.vertices[(base + j * row + segs) as usize].pos = first.pos;
        }
        for j in 0..(rings.len() as u32 - 1) {
            for k in 0..segs {
                let i = base + j * row + k;
                rock.indices.extend([i, i + row + 1, i + 1, i, i + row, i + row + 1]);
            }
        }
        let tip = rock.vertices.len() as u32;
        rock.vertices.push(Vertex { pos: (c + Vec3::new(0.0, 0.0, -1.32 * size * 0.9) + lean).into(), normal: [0.0, 0.0, -1.0], uv: [0.5, 9.0] });
        let last = base + (rings.len() as u32 - 1) * row;
        for k in 0..segs {
            rock.indices.extend([last + k, tip, last + k + 1]);
        }
        *rim = rad;
    };
    let mut rim = Vec::new();
    crag(&mut rock, &mut s, Vec3::ZERO, size, &mut rim);
    // a few smaller stones hanging below and beside it, held there by the same old magic
    let bits = 2 + (rnd(&mut s) * 3.0) as u32;
    for _ in 0..bits {
        let a = rnd(&mut s) * std::f32::consts::TAU;
        let d = size * (0.45 + rnd(&mut s) * 0.35);
        let c = Vec3::new(a.cos() * d, a.sin() * d, -size * (0.35 + rnd(&mut s) * 0.6));
        let mut r2 = Vec::new();
        let small = size * (0.08 + rnd(&mut s) * 0.12);
        crag(&mut rock, &mut s, c, small, &mut r2);
    }
    // the grassy top: a low dome over the rim, a little beyond it so the grass hangs over the edge
    let segs = rim.len() as u32;
    let mid = top.vertices.len() as u32;
    top.vertices.push(Vertex { pos: [0.0, 0.0, size * 0.05], normal: [0.0, 0.0, 1.0], uv: [0.5, 0.5] });
    for ring in 0..2u32 {
        let f = if ring == 0 { 0.6 } else { 1.03 };
        for k in 0..=segs {
            let kk = (k % segs) as usize;
            let a = k as f32 / segs as f32 * std::f32::consts::TAU;
            let rr = rim[kk] * size * 0.5 * f;
            let z = if ring == 0 { size * 0.035 } else { -0.3 };
            top.vertices.push(Vertex { pos: [a.cos() * rr, a.sin() * rr, z], normal: Vec3::new(a.cos() * 0.25 * f, a.sin() * 0.25 * f, 1.0).normalize().into(), uv: [0.5 + a.cos() * 0.5, 0.5 + a.sin() * 0.5] });
        }
    }
    let row = segs + 1;
    for k in 0..segs {
        top.indices.extend([mid, mid + 1 + k, mid + 2 + k]);
        let (i, o) = (mid + 1 + k, mid + 1 + row + k);
        top.indices.extend([i, o, o + 1, i, o + 1, i + 1]);
    }
    (rock, top)
}
