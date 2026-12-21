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
        let rot = Quat::from_rotation_x(side * ang);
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

/// A farm cottage: whitewashed walls, a steep roof, one chimney (smaller than a townhouse).
pub fn cottage(seed: u64) -> Building {
    let mut s = seed | 1;
    let mut b = Builder::new();
    let (w, d, h) = (8.0 + rnd(&mut s) * 4.0, 6.0 + rnd(&mut s) * 1.5, 3.2 + rnd(&mut s) * 0.6);
    b.boxa(Surface::Stone, Vec3::new(-w / 2.0, -d / 2.0, -1.0), Vec3::new(w / 2.0, d / 2.0, 0.6));
    b.boxa(Surface::Plaster, Vec3::new(-w / 2.0 + 0.05, -d / 2.0 + 0.05, 0.6), Vec3::new(w / 2.0 - 0.05, d / 2.0 - 0.05, h));
    let roof = if rnd(&mut s) < 0.5 { Surface::Terracotta } else { Surface::Slate };
    gable_roof(&mut b, Vec3::ZERO, w, d, h, d * 0.55, 0.5, roof, Surface::Plaster);
    window_row(&mut b, Vec3::new(-w / 2.0 + 1.0, -d / 2.0, 1.0), Vec3::new(w / 2.0 - 1.0, -d / 2.0, 1.0), -Vec3::Y, 2, 0.9, 1.2, false);
    b.boxa(Surface::Door, Vec3::new(-0.5, -d / 2.0 - 0.1, 0.0), Vec3::new(0.5, -d / 2.0 + 0.1, 2.1));
    b.boxa(Surface::Brick, Vec3::new(w / 2.0 - 1.6, -0.5, h), Vec3::new(w / 2.0 - 0.8, 0.4, h + d * 0.55 + 0.8));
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
    }
}
