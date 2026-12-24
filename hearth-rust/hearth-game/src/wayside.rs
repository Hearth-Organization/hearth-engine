//! What stands along a great road (Neverdeep): camps of tents round a fire, inns with a sign and a stable, toll gates over
//! the road, lone watchtowers, wayside shrines, signposts, ferry landings. Each fronts on -y like the houses in
//! `landmarks`, its foot at z = 0 (footings go down a little for sloping ground).

use crate::landmarks::{cottage, gable_roof};
use crate::town::{Builder, Building, Surface};
use glam::{Mat4, Quat, Vec3};
use hearth_render::Vertex;

fn rnd(seed: &mut u64) -> f32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    (*seed % 100_000) as f32 / 100_000.0
}

fn start(seed: u64) -> u64 {
    seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1
}

/// `m` moved into place and added in.
fn join(b: &mut Builder, m: &Building, t: Mat4) {
    for (s, part) in &m.parts {
        let dst = b.mesh(*s);
        let base = dst.vertices.len() as u32;
        dst.vertices.extend(part.vertices.iter().map(|v| Vertex { pos: t.transform_point3(v.pos.into()).into(), normal: t.transform_vector3(v.normal.into()).normalize_or_zero().into(), uv: v.uv }));
        dst.indices.extend(part.indices.iter().map(|i| i + base));
    }
}

/// A living fire.
fn flame(b: &mut Builder, c: Vec3, r: f32, h: f32) {
    b.fire(c, r, h);
}

fn put(b: &mut Builder, m: &Building, at: Vec3, turn: f32) {
    join(b, m, Mat4::from_translation(at) * Mat4::from_rotation_z(turn));
}

/// Both sides of a sheet of cloth.
fn cloth(b: &mut Builder, s: Surface, p: [Vec3; 4]) {
    let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or(Vec3::Z);
    b.tri(s, p[0], p[1], p[2], n);
    b.tri(s, p[0], p[2], p[3], n);
    b.tri(s, p[2], p[1], p[0], -n);
    b.tri(s, p[3], p[2], p[0], -n);
}

/// A pole from one point to another.
fn pole(b: &mut Builder, s: Surface, a: Vec3, c: Vec3, thick: f32) {
    let d = c - a;
    b.boxr(s, (a + c) * 0.5, Vec3::new(thick, thick, d.length()), Quat::from_rotation_arc(Vec3::Z, d.normalize_or(Vec3::Z)));
}

/// A ridge tent, its open end on -y: two sloping sheets over a ridge pole, one flap thrown back, guy ropes to pegs.
pub fn tent(seed: u64) -> Building {
    let mut s = start(seed);
    let mut b = Builder::new();
    let (w, d, h) = (1.35 + rnd(&mut s) * 0.4, 3.0 + rnd(&mut s) * 0.9, 1.9 + rnd(&mut s) * 0.35);
    let side = if rnd(&mut s) < 0.4 { Surface::Awning } else { Surface::Plaster };
    let (f, r) = (Vec3::new(0.0, 0.0, h), Vec3::new(0.0, d, h * 0.94));
    // (the cloth sags a little between the poles)
    let mid = Vec3::new(0.0, d * 0.5, h * 0.90);
    for q in [-1.0f32, 1.0] {
        let foot = |y: f32| Vec3::new(q * w, y, 0.04);
        cloth(&mut b, side, [f, mid, foot(d * 0.5), foot(0.0)]);
        cloth(&mut b, side, [mid, r, foot(d), foot(d * 0.5)]);
        for y in [-0.6f32, d * 0.5, d + 0.6] {
            pole(&mut b, Surface::Frame, Vec3::new(q * (w + 0.75), y, 0.0), Vec3::new(q * w * 0.45, y.clamp(0.0, d), h * 0.55), 0.025);
        }
    }
    cloth(&mut b, side, [r, r, Vec3::new(w, d, 0.04), Vec3::new(-w, d, 0.04)]);
    // one flap back, the other hanging
    cloth(&mut b, side, [f, f, Vec3::new(w * 1.05, -0.55, 0.04), Vec3::new(w, 0.0, 0.04)]);
    cloth(&mut b, side, [f, f, Vec3::new(-w * 0.35, -0.12, 0.04), Vec3::new(-w, 0.0, 0.04)]);
    pole(&mut b, Surface::Timber, Vec3::new(0.0, 0.0, -0.2), f + Vec3::Z * 0.25, 0.07);
    pole(&mut b, Surface::Timber, Vec3::new(0.0, d, -0.2), r + Vec3::Z * 0.2, 0.07);
    // a bedroll inside
    b.boxa(Surface::Shutter, Vec3::new(-0.95, 0.5, 0.0), Vec3::new(-0.25, 2.3, 0.14));
    b.finish()
}

/// A round tent with a peaked roof and a pennant: a captain's, a trader's.
pub fn pavilion(seed: u64) -> Building {
    let mut s = start(seed);
    let mut b = Builder::new();
    let (r, wall) = (2.3 + rnd(&mut s) * 0.7, 1.8);
    let c = Vec3::new(0.0, r, 0.0);
    let n = 14;
    let at = |k: u32, r: f32, z: f32| { let a = (k as f32 + 0.5) / n as f32 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2; c + Vec3::new(a.cos() * r, a.sin() * r, z) };
    for k in 0..n {
        // (the way in is left open)
        let cloth_of = if k % 2 == 0 { Surface::Awning } else { Surface::Plaster };
        if k != n - 1 {
            cloth(&mut b, cloth_of, [at(k, r, wall), at(k + 1, r, wall), at(k + 1, r + 0.12, 0.0), at(k, r + 0.12, 0.0)]);
        }
        cloth(&mut b, cloth_of, [at(k, r * 0.42, wall + r * 0.62), at(k + 1, r * 0.42, wall + r * 0.62), at(k + 1, r + 0.25, wall - 0.1), at(k, r + 0.25, wall - 0.1)]);
        cloth(&mut b, cloth_of, [at(k, 0.05, wall + r * 1.25), at(k + 1, 0.05, wall + r * 1.25), at(k + 1, r * 0.42, wall + r * 0.62), at(k, r * 0.42, wall + r * 0.62)]);
        // the scalloped edge
        cloth(&mut b, if k % 2 == 0 { Surface::Plaster } else { Surface::Awning }, [at(k, r + 0.25, wall - 0.1), at(k + 1, r + 0.25, wall - 0.1), (at(k, r + 0.27, wall - 0.42) + at(k + 1, r + 0.27, wall - 0.42)) * 0.5, (at(k, r + 0.27, wall - 0.42) + at(k + 1, r + 0.27, wall - 0.42)) * 0.5]);
    }
    let top = c + Vec3::Z * (wall + r * 1.25 + 0.9);
    pole(&mut b, Surface::Timber, c, top, 0.08);
    cloth(&mut b, Surface::Awning, [top, top - Vec3::Z * 0.45, top + Vec3::new(1.0, 0.15, -0.28), top + Vec3::new(1.0, 0.15, -0.28)]);
    b.finish()
}

/// A covered wagon, its pole forward along -y.
pub fn wagon(seed: u64) -> Building {
    let mut s = start(seed);
    let mut b = Builder::new();
    let (w, l, z) = (0.95, 3.2 + rnd(&mut s) * 0.5, 0.85);
    b.boxa(Surface::Timber, Vec3::new(-w, 0.0, z), Vec3::new(w, l, z + 0.12));
    for q in [-1.0f32, 1.0] {
        b.boxr(Surface::Timber, Vec3::new(q * (w + 0.05), l * 0.5, z + 0.38), Vec3::new(0.07, l, 0.6), Quat::from_rotation_y(q * 0.14));
        for y in [0.55, l - 0.6] {
            // a wheel: a rim of short pieces and eight spokes
            let r = if y < 1.0 { 0.50 } else { 0.60 };
            let hub = Vec3::new(q * (w + 0.22), y, r);
            for k in 0..14 {
                let a = k as f32 / 14.0 * std::f32::consts::TAU;
                b.boxr(Surface::Timber, hub + Vec3::new(0.0, a.cos(), a.sin()) * r, Vec3::new(0.09, r * 0.47, 0.08), Quat::from_rotation_x(a + std::f32::consts::FRAC_PI_2));
            }
            for k in 0..4 {
                b.boxr(Surface::Timber, hub, Vec3::new(0.05, 0.06, r * 1.95), Quat::from_rotation_x(k as f32 * 0.785));
            }
            b.boxa(Surface::Iron, hub - Vec3::splat(0.09), hub + Vec3::splat(0.09));
        }
    }
    b.boxa(Surface::Timber, Vec3::new(-0.06, -1.9, z - 0.18), Vec3::new(0.06, 0.3, z - 0.06));
    // the canvas over its hoops
    let hoop = |k: usize, y: f32| { let a = k as f32 / 8.0 * std::f32::consts::PI; Vec3::new(-(a.cos()) * (w + 0.12), y, z + 0.62 + a.sin() * 1.15) };
    let ys = [-0.15, l * 0.33, l * 0.67, l + 0.15];
    for q in 0..3 {
        for k in 0..8 {
            cloth(&mut b, Surface::Plaster, [hoop(k, ys[q]), hoop(k + 1, ys[q]), hoop(k + 1, ys[q + 1]), hoop(k, ys[q + 1])]);
        }
    }
    b.finish()
}

/// A camp fire: a ring of stones, logs leaning together, the flame, a pot over it.
pub fn campfire(seed: u64) -> Building {
    let mut s = start(seed);
    let mut b = Builder::new();
    for k in 0..11 {
        let a = k as f32 / 11.0 * std::f32::consts::TAU;
        b.boxr(Surface::Rock, Vec3::new(a.cos() * 0.75, a.sin() * 0.75, 0.09), Vec3::new(0.30, 0.24, 0.26 + rnd(&mut s) * 0.1), Quat::from_rotation_z(a + rnd(&mut s)));
    }
    for k in 0..5 {
        let a = k as f32 / 5.0 * std::f32::consts::TAU + 0.3;
        pole(&mut b, Surface::Timber, Vec3::new(a.cos() * 0.48, a.sin() * 0.48, 0.04), Vec3::new(0.0, 0.0, 0.52), 0.10);
    }
    for (x, y, r, h) in [(0.0, 0.0, 0.24, 0.95), (0.15, 0.08, 0.15, 0.62), (-0.13, 0.10, 0.14, 0.55), (0.02, -0.15, 0.15, 0.66)] {
        flame(&mut b, Vec3::new(x, y, 0.16), r, h);
    }
    for k in 0..3 {
        let a = k as f32 / 3.0 * std::f32::consts::TAU;
        pole(&mut b, Surface::Iron, Vec3::new(a.cos() * 0.85, a.sin() * 0.85, 0.0), Vec3::new(0.0, 0.0, 1.85), 0.035);
    }
    pole(&mut b, Surface::Iron, Vec3::new(0.0, 0.0, 1.35), Vec3::new(0.0, 0.0, 1.85), 0.02);
    b.cyl(Surface::Iron, Vec3::new(0.0, 0.0, 1.05), 0.22, 0.30, 10, true);
    b.finish()
}

/// A camp by the road: tents in a ring round the fire (the ring open toward -y), wagons, logs to sit on, a rack of drying
/// things, crates. About `r` metres out from its middle, which is at (0, `r`).
pub fn camp(seed: u64, r: f32, felt: bool) -> Building {
    let mut s = start(seed);
    let mut b = Builder::new();
    let c = Vec3::new(0.0, r, 0.0);
    put(&mut b, &campfire(seed + 1), c, 0.0);
    let n = (r * 0.62) as u32 + 2;
    for k in 0..n {
        // (from one side of the way in round to the other)
        let a = -std::f32::consts::FRAC_PI_2 + 0.75 + (k as f32 + 0.5 + (rnd(&mut s) - 0.5) * 0.3) / n as f32 * (std::f32::consts::TAU - 1.5);
        let out = Vec3::new(a.cos(), a.sin(), 0.0);
        let at = c + out * (r * (0.60 + 0.14 * rnd(&mut s)));
        // its open end to the fire
        let turn = a - std::f32::consts::FRAC_PI_2;
        let what = rnd(&mut s);
        let m = if felt { crate::landmarks::yurt(1.9 + what * 0.7, seed + k as u64) } else if k == n / 2 { pavilion(seed + 5) } else if what < 0.18 { wagon(seed + k as u64) } else { tent(seed * 3 + k as u64) };
        put(&mut b, &m, at, turn);
    }
    for k in 0..4 {
        let a = 0.5 + k as f32 * 1.57 + rnd(&mut s) * 0.4;
        let p = c + Vec3::new(a.cos(), a.sin(), 0.0) * 2.1;
        b.boxr(Surface::Timber, p + Vec3::Z * 0.2, Vec3::new(0.38, 1.7, 0.36), Quat::from_rotation_z(a));
    }
    // crates and a barrel by the way in, a line of washing
    for k in 0..4 {
        let p = Vec3::new(r * 0.55 + rnd(&mut s) * 1.4, r * 0.28 + k as f32 * 0.9, 0.0);
        b.boxr(Surface::Timber, p + Vec3::Z * 0.32, Vec3::splat(0.62 + rnd(&mut s) * 0.16), Quat::from_rotation_z(rnd(&mut s) * 1.5));
    }
    let (p, q) = (Vec3::new(-r * 0.62, r * 0.30, 0.0), Vec3::new(-r * 0.38, r * 0.62, 0.0));
    for e in [p, q] {
        pole(&mut b, Surface::Timber, e - Vec3::Z * 0.2, e + Vec3::Z * 1.9, 0.07);
    }
    pole(&mut b, Surface::Frame, p + Vec3::Z * 1.8, q + Vec3::Z * 1.8, 0.02);
    for k in 0..4 {
        let (a, e) = (p.lerp(q, 0.12 + k as f32 * 0.21), p.lerp(q, 0.12 + k as f32 * 0.21 + 0.15));
        let drop = 0.6 + rnd(&mut s) * 0.5;
        cloth(&mut b, [Surface::Awning, Surface::Plaster, Surface::Shutter, Surface::Plaster][k], [a + Vec3::Z * 1.79, e + Vec3::Z * 1.79, e + Vec3::Z * (1.79 - drop), a + Vec3::Z * (1.79 - drop)]);
    }
    b.finish()
}

/// A post with a lantern on an arm.
fn lantern(b: &mut Builder, p: Vec3, way: Vec3) {
    pole(b, Surface::Timber, p - Vec3::Z * 0.4, p + Vec3::Z * 2.8, 0.13);
    pole(b, Surface::Timber, p + Vec3::Z * 2.65, p + Vec3::Z * 2.65 + way * 0.65, 0.08);
    let c = p + way * 0.58 + Vec3::Z * 2.18;
    b.boxa(Surface::LitGlass, c - Vec3::new(0.11, 0.11, 0.15), c + Vec3::new(0.11, 0.11, 0.15));
    b.boxa(Surface::Iron, c + Vec3::new(-0.15, -0.15, 0.15), c + Vec3::new(0.15, 0.15, 0.21));
    b.boxa(Surface::Iron, c - Vec3::new(0.14, 0.14, 0.20), c + Vec3::new(0.14, 0.14, -0.15));
}

/// A window lit from inside with its frame, on a wall facing -y at `y`.
fn window(b: &mut Builder, x: f32, y: f32, z: f32, w: f32, h: f32) {
    b.boxa(Surface::Frame, Vec3::new(x - w / 2.0 - 0.1, y - 0.07, z - 0.1), Vec3::new(x + w / 2.0 + 0.1, y + 0.02, z + h + 0.1));
    b.boxa(Surface::LitGlass, Vec3::new(x - w / 2.0, y - 0.10, z), Vec3::new(x + w / 2.0, y, z + h));
    b.boxa(Surface::Shutter, Vec3::new(x - w / 2.0 - 0.52, y - 0.10, z - 0.04), Vec3::new(x - w / 2.0 - 0.12, y, z + h + 0.04));
    b.boxa(Surface::Shutter, Vec3::new(x + w / 2.0 + 0.12, y - 0.10, z - 0.04), Vec3::new(x + w / 2.0 + 0.52, y, z + h + 0.04));
}

/// An inn: a stone ground floor, a jettied half-timbered floor over it, a steep roof with dormers and two chimneys, a
/// stable wing with its open bays, a porch, benches, and a sign swinging on a post by the road.
pub fn inn(seed: u64) -> Building {
    let mut s = start(seed);
    let mut b = Builder::new();
    let (w, d) = (13.0 + rnd(&mut s) * 2.0, 8.5);
    let (h0, h1) = (3.1, 5.9);
    b.boxa(Surface::Stone, Vec3::new(-w / 2.0, 0.0, -1.2), Vec3::new(w / 2.0, d, h0));
    let j = 0.45;
    b.boxa(Surface::Plaster, Vec3::new(-w / 2.0 - 0.1, -j, h0), Vec3::new(w / 2.0 + 0.1, d + j, h1));
    // the frame: beams along, posts, braces
    for (y, out) in [(-j - 0.06, -1.0f32), (d + j + 0.06, 1.0)] {
        for z in [h0 + 0.1, h1 - 0.12] {
            b.boxa(Surface::Timber, Vec3::new(-w / 2.0 - 0.2, y - 0.06, z - 0.14), Vec3::new(w / 2.0 + 0.2, y + 0.06, z + 0.14));
        }
        let n = 7;
        for k in 0..=n {
            let x = -w / 2.0 + w * k as f32 / n as f32;
            b.boxa(Surface::Timber, Vec3::new(x - 0.11, y - 0.05, h0), Vec3::new(x + 0.11, y + 0.05, h1));
            if k < n && (k == 0 || k == n - 1) {
                pole(&mut b, Surface::Timber, Vec3::new(x + 0.1, y, h0 + 0.2), Vec3::new(x + w / n as f32 - 0.1, y, h1 - 0.2), 0.14);
            }
        }
        let _ = out;
    }
    gable_roof(&mut b, Vec3::new(0.0, d / 2.0, 0.0), w + 0.2, d + j * 2.0, h1, 5.2, 0.7, Surface::Terracotta, Surface::Plaster);
    for q in [-1.0f32, 1.0] {
        let x = q * w * 0.36;
        b.boxa(Surface::Stone, Vec3::new(x - 0.5, d * 0.60, h1 + 1.0), Vec3::new(x + 0.5, d * 0.60 + 1.0, h1 + 6.4));
        b.boxa(Surface::Stone, Vec3::new(x - 0.62, d * 0.60 - 0.12, h1 + 6.0), Vec3::new(x + 0.62, d * 0.60 + 1.12, h1 + 6.3));
    }
    for k in 0..6 {
        let x = -w / 2.0 + w * (k as f32 + 0.5) / 6.0;
        window(&mut b, x, -j - 0.02, h0 + 0.85, 0.85, 1.15);
        if (1..5).contains(&k) && k != 2 {
            window(&mut b, x, -0.02, 1.0, 1.0, 1.25);
        }
    }
    // the door under its porch
    let x = -w / 2.0 + w * 2.5 / 6.0;
    b.boxa(Surface::Frame, Vec3::new(x - 0.85, -0.10, 0.0), Vec3::new(x + 0.85, 0.02, 2.5));
    b.boxa(Surface::Door, Vec3::new(x - 0.68, -0.15, 0.0), Vec3::new(x + 0.68, 0.0, 2.32));
    for q in [-1.0f32, 1.0] {
        pole(&mut b, Surface::Timber, Vec3::new(x + q * 1.35, -1.9, -0.4), Vec3::new(x + q * 1.35, -1.9, 2.75), 0.17);
    }
    b.boxr(Surface::Terracotta, Vec3::new(x, -1.05, 2.95), Vec3::new(3.6, 2.5, 0.12), Quat::from_rotation_x(0.22));
    b.boxa(Surface::Stone, Vec3::new(x - 1.5, -2.1, -0.6), Vec3::new(x + 1.5, 0.0, 0.05));
    // benches and barrels along the front
    for q in [w * 0.16, w * 0.36] {
        b.boxa(Surface::Timber, Vec3::new(q - 0.9, -1.0, 0.42), Vec3::new(q + 0.9, -0.6, 0.5));
        for e in [-0.75f32, 0.75] {
            b.boxa(Surface::Timber, Vec3::new(q + e - 0.05, -0.95, 0.0), Vec3::new(q + e + 0.05, -0.65, 0.42));
        }
    }
    for k in 0..3 {
        b.cyl(Surface::Timber, Vec3::new(-w * 0.44 + k as f32 * 0.75, -0.55, 0.0), 0.32, 0.95, 10, true);
    }
    // the stable: a low wing back from the front, open to the yard
    let (sx, sw, sd) = (w / 2.0 + 0.2, 8.0, 5.0);
    b.boxa(Surface::Timber, Vec3::new(sx, d - 0.2, -0.8), Vec3::new(sx + sw, d, 2.8));
    b.boxa(Surface::Timber, Vec3::new(sx + sw - 0.15, d - sd, -0.8), Vec3::new(sx + sw, d, 2.8));
    for k in 0..4 {
        let x = sx + 0.15 + (sw - 0.3) * k as f32 / 3.0;
        b.boxa(Surface::Timber, Vec3::new(x - 0.12, d - sd - 0.12, -0.8), Vec3::new(x + 0.12, d - sd + 0.12, 2.8));
        if k > 0 && k < 3 {
            b.boxa(Surface::Timber, Vec3::new(x - 0.05, d - sd, 0.0), Vec3::new(x + 0.05, d, 1.4));
        }
    }
    gable_roof(&mut b, Vec3::new(sx + sw / 2.0, d - sd / 2.0, 0.0), sw, sd, 2.8, 2.1, 0.5, Surface::Terracotta, Surface::Timber);
    b.boxa(Surface::Timber, Vec3::new(sx + 0.8, d - sd - 1.4, 0.0), Vec3::new(sx + 3.0, d - sd - 0.8, 0.55));
    // the sign on its post by the road, and a lantern each side of the way in
    let p = Vec3::new(-w * 0.5 - 1.2, -4.2, 0.0);
    pole(&mut b, Surface::Timber, p - Vec3::Z * 0.6, p + Vec3::Z * 4.3, 0.20);
    pole(&mut b, Surface::Timber, p + Vec3::Z * 4.0, p + Vec3::new(1.7, 0.0, 4.0), 0.13);
    pole(&mut b, Surface::Timber, p + Vec3::Z * 3.2, p + Vec3::new(0.85, 0.0, 3.95), 0.09);
    for x in [0.55f32, 1.45] {
        pole(&mut b, Surface::Iron, p + Vec3::new(x, 0.0, 3.62), p + Vec3::new(x, 0.0, 3.95), 0.03);
    }
    b.boxa(Surface::Frame, p + Vec3::new(0.38, -0.05, 2.62), p + Vec3::new(1.62, 0.05, 3.64));
    b.boxa(Surface::Shutter, p + Vec3::new(0.46, -0.08, 2.70), p + Vec3::new(1.54, 0.08, 3.56));
    b.cyl(Surface::Gold, p + Vec3::new(1.0, -0.10, 2.98), 0.02, 0.02, 6, true);
    b.boxr(Surface::Gold, p + Vec3::new(1.0, 0.0, 3.13), Vec3::new(0.48, 0.22, 0.48), Quat::from_rotation_y(0.785));
    lantern(&mut b, Vec3::new(x - 2.4, -3.2, 0.0), Vec3::X);
    lantern(&mut b, Vec3::new(x + 2.4, -3.2, 0.0), -Vec3::X);
    b.finish()
}

/// A toll gate over a road that runs along y through (0, 0): two square stone towers, an arch between them with a room over
/// the way, its bar up, and the keeper's booth beside it. `wide`: the road (metres).
pub fn toll_gate(seed: u64, wide: f32) -> Building {
    let mut s = start(seed);
    let mut b = Builder::new();
    let (half, t, h) = (wide / 2.0 + 0.8, 3.4, 8.2 + rnd(&mut s));
    for q in [-1.0f32, 1.0] {
        let (x0, x1) = if q < 0.0 { (-half - t, -half) } else { (half, half + t) };
        b.boxa(Surface::Stone, Vec3::new(x0, -t / 2.0, -1.5), Vec3::new(x1, t / 2.0, h));
        b.boxa(Surface::PaleStone, Vec3::new(x0 - 0.18, -t / 2.0 - 0.18, -1.5), Vec3::new(x1 + 0.18, t / 2.0 + 0.18, 0.7));
        b.boxa(Surface::PaleStone, Vec3::new(x0 - 0.15, -t / 2.0 - 0.15, h - 0.35), Vec3::new(x1 + 0.15, t / 2.0 + 0.15, h));
        let c = Vec3::new((x0 + x1) / 2.0, 0.0, h);
        b.cone(Surface::Slate, c, t * 0.88, 4.2, 4);
        pole(&mut b, Surface::Iron, c + Vec3::Z * 4.0, c + Vec3::Z * 5.6, 0.05);
        cloth(&mut b, Surface::Awning, [c + Vec3::Z * 5.5, c + Vec3::Z * 4.9, c + Vec3::new(1.3, 0.2, 5.1), c + Vec3::new(1.3, 0.2, 5.3)]);
        for y in [-t / 2.0, t / 2.0] {
            let out = y.signum();
            b.boxa(Surface::LitGlass, Vec3::new(c.x - 0.3, y - 0.05, 4.6), Vec3::new(c.x + 0.3, y + 0.05, 5.9));
            // a banner down each face
            b.boxa(Surface::Awning, Vec3::new(c.x - 0.55, y + out * 0.10 - 0.02, 1.9), Vec3::new(c.x + 0.55, y + out * 0.10 + 0.02, 4.2));
        }
    }
    // the arch, in wedges, and the room over it
    let (spring, r) = (3.6, half);
    let n = 12;
    for k in 0..n {
        let a = (k as f32 + 0.5) / n as f32 * std::f32::consts::PI;
        let rise = 0.62;
        let c = Vec3::new(a.cos() * (r + 0.05), 0.0, spring + a.sin() * r * rise);
        b.boxr(Surface::PaleStone, c, Vec3::new(0.62, t - 0.5, r * std::f32::consts::PI / n as f32 * 0.92), Quat::from_rotation_y(-a * 0.92 - 0.12));
        // (filled up to the room's floor)
        let (z0, z1) = (c.z, spring + r * rise + 0.5);
        if z1 > z0 + 0.2 {
            let w = r * std::f32::consts::PI / n as f32 * a.sin().max(0.35);
            b.boxa(Surface::Stone, Vec3::new(c.x - w * 0.6, -t / 2.0 + 0.35, z0), Vec3::new(c.x + w * 0.6, t / 2.0 - 0.35, z1));
        }
    }
    let z = spring + r * 0.62 + 0.4;
    let top = z + 2.5;
    b.boxa(Surface::Plaster, Vec3::new(-half, -t / 2.0 + 0.1, z), Vec3::new(half, t / 2.0 - 0.1, top));
    for y in [-t / 2.0 + 0.06, t / 2.0 - 0.06] {
        for zz in [z + 0.08, top - 0.1] {
            b.boxa(Surface::Timber, Vec3::new(-half, y - 0.09, zz - 0.13), Vec3::new(half, y + 0.09, zz + 0.13));
        }
        for k in 0..=5 {
            let x = -half + 2.0 * half * k as f32 / 5.0;
            b.boxa(Surface::Timber, Vec3::new(x - 0.1, y - 0.08, z), Vec3::new(x + 0.1, y + 0.08, top));
        }
        for k in [1, 3] {
            let x = -half + 2.0 * half * (k as f32 + 0.5) / 5.0;
            b.boxa(Surface::LitGlass, Vec3::new(x - 0.4, y - 0.11, z + 0.75), Vec3::new(x + 0.4, y + 0.11, z + 1.8));
        }
    }
    gable_roof(&mut b, Vec3::new(0.0, 0.0, 0.0), 2.0 * half + 0.6, t, top, 2.3, 0.35, Surface::Slate, Surface::Plaster);
    // the bar, up, on its post, a stone hung on its short end
    let p = Vec3::new(-half + 0.35, -t / 2.0 - 1.4, 0.0);
    pole(&mut b, Surface::Timber, p - Vec3::Z * 0.6, p + Vec3::Z * 1.25, 0.26);
    let lift = Vec3::new(0.34, 0.0, 0.94).normalize();
    for k in 0..6 {
        let a = p + Vec3::Z * 1.15 + lift * (k as f32 * (wide * 0.92 / 6.0));
        pole(&mut b, if k % 2 == 0 { Surface::Frame } else { Surface::Shutter }, a, a + lift * (wide * 0.92 / 6.0), 0.15);
    }
    b.boxr(Surface::Rock, p + Vec3::Z * 0.9 - lift * 0.75, Vec3::splat(0.5), Quat::from_rotation_y(0.4));
    // the booth, and lanterns either side of the way
    let c = Vec3::new(half + 1.7, -t / 2.0 - 2.4, 0.0);
    b.boxa(Surface::Timber, c + Vec3::new(-1.0, -1.0, -0.6), c + Vec3::new(1.0, 1.0, 2.3));
    b.boxa(Surface::LitGlass, c + Vec3::new(-1.06, -0.55, 1.0), c + Vec3::new(-0.98, 0.55, 1.85));
    b.boxa(Surface::Timber, c + Vec3::new(-1.45, -0.7, 0.88), c + Vec3::new(-0.98, 0.7, 0.97));
    b.cone(Surface::Slate, c + Vec3::Z * 2.3, 1.75, 1.3, 4);
    lantern(&mut b, Vec3::new(-half - 0.6, t / 2.0 + 1.3, 0.0), Vec3::X);
    lantern(&mut b, Vec3::new(half + 0.6, t / 2.0 + 1.3, 0.0), -Vec3::X);
    b.finish()
}

/// A lone watchtower: a stone shaft with arrow slits and a stair to its door, a timber gallery hung out round the top, a
/// peaked roof with the beacon's fire basket on it, a low wall round its yard and a hut.
pub fn watchtower(seed: u64) -> Building {
    let mut s = start(seed);
    let mut b = Builder::new();
    let c = Vec3::new(0.0, 7.0, 0.0);
    let (r, h) = (2.9 + rnd(&mut s) * 0.4, 13.5 + rnd(&mut s) * 3.0);
    b.cyl(Surface::PaleStone, c - Vec3::Z * 1.5, r + 0.55, 2.6, 16, true);
    for k in 0..5 {
        let f = k as f32 / 5.0;
        b.cyl(Surface::Stone, c + Vec3::Z * (1.0 + (h - 1.0) * f), r + 0.18 - 0.30 * f, (h - 1.0) / 5.0 + 0.02, 16, false);
    }
    for z in [h * 0.36, h * 0.68] {
        b.cyl(Surface::PaleStone, c + Vec3::Z * z, r + 0.16, 0.28, 16, true);
    }
    for (k, z) in [(0, 4.6f32), (1, 6.4), (2, 8.6), (3, 10.6), (4, 5.4), (5, 9.4)] {
        let a = k as f32 * 1.18 - 1.57;
        let out = Vec3::new(a.cos(), a.sin(), 0.0);
        b.boxr(Surface::LitGlass, c + out * (r + 0.05) + Vec3::Z * z, Vec3::new(0.26, 0.22, 1.1), Quat::from_rotation_z(a));
    }
    // the gallery on its brackets
    let (g, gh) = (r + 1.35, 2.5);
    b.cyl(Surface::Timber, c + Vec3::Z * h, g, 0.3, 12, true);
    b.cyl(Surface::Timber, c + Vec3::Z * (h + 0.3), g, 1.05, 12, false);
    for k in 0..12 {
        let a = k as f32 / 12.0 * std::f32::consts::TAU;
        let out = Vec3::new(a.cos(), a.sin(), 0.0);
        pole(&mut b, Surface::Timber, c + out * (g - 0.1) + Vec3::Z * h, c + out * (g - 0.1) + Vec3::Z * (h + gh), 0.17);
        pole(&mut b, Surface::Timber, c + out * (r - 0.1) + Vec3::Z * (h - 1.6), c + out * (g - 0.15) + Vec3::Z * h, 0.16);
    }
    b.cyl(Surface::Plaster, c + Vec3::Z * (h + 0.3), r - 0.7, gh, 12, false);
    b.cone(Surface::Slate, c + Vec3::Z * (h + gh), g + 0.6, 4.4, 12);
    let top = c + Vec3::Z * (h + gh + 4.2);
    pole(&mut b, Surface::Iron, top, top + Vec3::Z * 1.0, 0.10);
    b.cone(Surface::LitGlass, top + Vec3::Z * 1.15, 0.40, 1.2, 8);
    b.cyl(Surface::Iron, top + Vec3::Z * 0.95, 0.48, 0.28, 8, false);
    b.boxa(Surface::Banner, c + Vec3::new(-0.75, -r - 0.42, h * 0.40), c + Vec3::new(0.75, -r - 0.36, h * 0.40 + 4.0));
    // the stair up to its door
    let door = 2.4;
    for k in 0..8 {
        let z = door * (k as f32 + 1.0) / 8.0;
        b.boxa(Surface::PaleStone, Vec3::new(-0.85, c.y - r - 0.5 - (8 - k) as f32 * 0.34, -0.8), Vec3::new(0.85, c.y - r - 0.5 - (7 - k) as f32 * 0.34, z));
    }
    b.boxa(Surface::PaleStone, Vec3::new(-0.95, c.y - r - 0.55, -0.8), Vec3::new(0.95, c.y - r + 0.4, door));
    b.boxa(Surface::Door, Vec3::new(-0.6, c.y - r - 0.30, door), Vec3::new(0.6, c.y - r + 0.1, door + 2.0));
    // the yard's wall, open in front, and the watch's hut
    let n = 22;
    for k in 0..n {
        let a = -std::f32::consts::FRAC_PI_2 + (k as f32 + 0.5) / n as f32 * std::f32::consts::TAU;
        if !(2..n - 2).contains(&k) {
            continue;
        }
        let q = c + Vec3::new(a.cos(), a.sin(), 0.0) * 10.5;
        b.boxr(Surface::Stone, q + Vec3::Z * 0.1, Vec3::new(0.7, 10.5 * std::f32::consts::TAU / n as f32 + 0.15, 2.5), Quat::from_rotation_z(a));
    }
    put(&mut b, &cottage(seed + 3), c + Vec3::new(-5.8, 2.6, 0.0), 1.3);
    b.finish()
}

/// A wayside shrine: three steps, a stone niche under a little roof with a lamp burning in it, offerings, prayer ribbons on
/// a line to a post.
pub fn shrine(seed: u64) -> Building {
    let mut s = start(seed);
    let mut b = Builder::new();
    for k in 0..3 {
        let f = k as f32 * 0.38;
        b.boxa(Surface::PaleStone, Vec3::new(-1.9 + f, f, -0.7), Vec3::new(1.9 - f, 3.6 - f, 0.2 + k as f32 * 0.2));
    }
    let z = 0.6;
    b.boxa(Surface::Stone, Vec3::new(-0.95, 1.5, z), Vec3::new(0.95, 2.5, z + 2.3));
    b.boxa(Surface::PaleStone, Vec3::new(-1.05, 1.35, z), Vec3::new(-0.68, 1.8, z + 2.4));
    b.boxa(Surface::PaleStone, Vec3::new(0.68, 1.35, z), Vec3::new(1.05, 1.8, z + 2.4));
    b.boxa(Surface::PaleStone, Vec3::new(-0.7, 1.15, z), Vec3::new(0.7, 1.7, z + 0.7));
    gable_roof(&mut b, Vec3::new(0.0, 1.9, 0.0), 2.4, 1.7, z + 2.3, 1.1, 0.3, Surface::Slate, Surface::Stone);
    // who's honoured: a robed figure, a gold ring behind its head
    b.cone(Surface::PaleStone, Vec3::new(0.0, 1.42, z + 0.7), 0.32, 1.15, 10);
    b.cyl(Surface::PaleStone, Vec3::new(0.0, 1.42, z + 1.5), 0.13, 0.26, 8, true);
    for k in 0..12 {
        let a = k as f32 / 12.0 * std::f32::consts::TAU;
        b.boxr(Surface::Gold, Vec3::new(a.cos() * 0.33, 1.48, z + 1.63 + a.sin() * 0.33), Vec3::new(0.18, 0.05, 0.05), Quat::from_rotation_y(-a - std::f32::consts::FRAC_PI_2));
    }
    for q in [-0.42f32, 0.42] {
        b.cyl(Surface::Frame, Vec3::new(q, 1.28, z + 0.7), 0.05, 0.22, 6, true);
        b.cone(Surface::LitGlass, Vec3::new(q, 1.28, z + 0.92), 0.05, 0.16, 6);
    }
    for k in 0..7 {
        let p = Vec3::new(-0.8 + rnd(&mut s) * 1.6, 0.85 + rnd(&mut s) * 0.25, z);
        b.cyl([Surface::Gold, Surface::Terracotta, Surface::Awning][k % 3], p, 0.05 + rnd(&mut s) * 0.05, 0.08 + rnd(&mut s) * 0.12, 7, true);
    }
    let (p, q) = (Vec3::new(1.2, 1.9, z + 2.45), Vec3::new(4.0, 0.6, 2.7));
    pole(&mut b, Surface::Timber, Vec3::new(4.0, 0.6, -0.5), q + Vec3::Z * 0.2, 0.10);
    let sag = |t: f32| p.lerp(q, t) - Vec3::Z * 0.45 * (1.0 - (2.0 * t - 1.0).powi(2));
    for k in 0..9 {
        let (a, e) = (sag(k as f32 / 9.0), sag((k + 1) as f32 / 9.0));
        pole(&mut b, Surface::Frame, a, e, 0.02);
        let m = a.lerp(e, 0.3);
        let along = (e - a) * 0.4;
        cloth(&mut b, [Surface::Awning, Surface::Shutter, Surface::Plaster][k % 3], [m, m + along, m + along - Vec3::Z * 0.36, m - Vec3::Z * 0.36]);
    }
    b.finish()
}

/// A signpost: a post on a cairn with arms pointing up and down the road (along x) and off to the side, a lantern on top.
pub fn signpost(seed: u64) -> Building {
    let mut s = start(seed);
    let mut b = Builder::new();
    for k in 0..9 {
        let a = k as f32 * 0.7;
        b.boxr(Surface::Rock, Vec3::new(a.cos() * 0.36, a.sin() * 0.36, 0.08 + (k % 3) as f32 * 0.12), Vec3::new(0.36, 0.30, 0.28), Quat::from_rotation_z(a * 1.7));
    }
    pole(&mut b, Surface::Timber, Vec3::Z * -0.4, Vec3::Z * 3.3, 0.16);
    let arms = 2 + (rnd(&mut s) * 2.4) as usize;
    for k in 0..arms {
        let a = [0.0f32, std::f32::consts::PI, 1.35, -1.9][k] + (rnd(&mut s) - 0.5) * 0.35;
        let z = 2.85 - k as f32 * 0.42;
        let turn = Quat::from_rotation_z(a);
        let dir = turn * Vec3::X;
        b.boxr(Surface::Frame, Vec3::Z * z + dir * 0.62, Vec3::new(1.15, 0.06, 0.28), turn);
        // the arm's point
        let (up, tip) = (Vec3::Z * 0.14, Vec3::Z * z + dir * 1.42);
        let e = Vec3::Z * z + dir * 1.19;
        cloth(&mut b, Surface::Frame, [e + up, e - up, tip, tip]);
    }
    b.boxa(Surface::LitGlass, Vec3::new(-0.11, -0.11, 3.3), Vec3::new(0.11, 0.11, 3.6));
    b.cone(Surface::Iron, Vec3::Z * 3.6, 0.22, 0.24, 4);
    b.finish()
}

/// A ferry landing: a hut with a bell on a post, coils of rope, and the ferry itself, a railed raft, drawn up ready on its
/// slip toward -y.
pub fn landing(seed: u64) -> Building {
    let mut b = Builder::new();
    put(&mut b, &cottage(seed), Vec3::new(5.5, 6.0, 0.0), 0.3);
    b.boxa(Surface::Timber, Vec3::new(-3.6, -3.0, -0.5), Vec3::new(1.6, 5.0, 0.08));
    let z = 0.45;
    b.boxa(Surface::Timber, Vec3::new(-3.2, -4.6, z - 0.35), Vec3::new(1.2, 3.0, z));
    for x in [-3.1f32, 1.1] {
        for k in 0..5 {
            let y = -4.4 + k as f32 * 1.8;
            pole(&mut b, Surface::Timber, Vec3::new(x, y, z), Vec3::new(x, y, z + 1.0), 0.10);
        }
        b.boxa(Surface::Timber, Vec3::new(x - 0.06, -4.5, z + 0.92), Vec3::new(x + 0.06, 2.9, z + 1.02));
    }
    let p = Vec3::new(3.0, -1.0, 0.0);
    pole(&mut b, Surface::Timber, p - Vec3::Z * 0.5, p + Vec3::Z * 3.2, 0.16);
    pole(&mut b, Surface::Timber, p + Vec3::Z * 3.0, p + Vec3::new(-0.7, 0.0, 3.0), 0.10);
    b.cone(Surface::Gold, p + Vec3::new(-0.6, 0.0, 2.45), 0.20, 0.45, 10);
    for k in 0..3 {
        b.cyl(Surface::Frame, Vec3::new(2.4, 1.0 + k as f32 * 0.85, 0.0), 0.32, 0.22, 10, true);
    }
    lantern(&mut b, Vec3::new(-4.1, 1.0, 0.0), Vec3::X);
    b.finish()
}

/// The mouth of a great labyrinth: a front of old cut stone in a crag, stepped at the top; a deep arch in four receding
/// orders with a pair of doors three times a man's height standing ajar on the dark, runes burning over it; hooded
/// guardians leaning on their swords either side; a paved way in between fire bowls, broken columns and fallen stones.
/// Each labyrinth's has its own dress (`to`, its first floor's file): barrow stones, coral and shell, ice, sky stones,
/// ember cracks, sand and scrolls, roots. Fronts on -y; the doors stand 8 m back from there.
pub fn labyrinth_gate(seed: u64, to: &str) -> Building {
    let mut s = start(seed);
    let mut b = Builder::new();
    let is = |n: &str| to.starts_with(n);
    let (cut, trim) = if is("coral") || is("undersky") || is("rootdeep") { (Surface::PaleStone, Surface::Stone) } else { (Surface::Stone, Surface::PaleStone) };
    let (r, spring, back) = (3.4f32, 5.4f32, 8.0f32);
    // the front: two great piers, the wall over the arch filled down to its curve, the top in steps
    for q in [-1.0f32, 1.0] {
        let (x0, x1) = if q < 0.0 { (-10.0, -r) } else { (r, 10.0) };
        b.boxa(cut, Vec3::new(x0, 1.6, -4.0), Vec3::new(x1, back + 2.0, 11.4));
        // a buttress at the corner, set off in three stages
        for (k, h) in [(0, 9.0f32), (1, 6.4), (2, 3.4)] {
            let out = 0.7 + k as f32 * 0.55;
            b.boxa(trim, Vec3::new(q * 9.2 - 1.2 - k as f32 * 0.15, 1.6 - out, -4.0), Vec3::new(q * 9.2 + 1.2 + k as f32 * 0.15, 1.8, h));
        }
    }
    for k in 0..16 {
        let (a, c) = (-r + 2.0 * r * k as f32 / 16.0, -r + 2.0 * r * (k + 1) as f32 / 16.0);
        let m = a.abs().min(c.abs());
        b.boxa(cut, Vec3::new(a, 1.6, spring + (r * r - m * m).max(0.0).sqrt() - 0.05), Vec3::new(c, back + 2.0, 11.4));
    }
    for (z, h, x) in [(11.4f32, 0.7f32, 10.5f32), (12.1, 1.5, 8.0), (13.6, 0.5, 8.5), (14.1, 1.4, 5.2), (15.5, 0.5, 5.7)] {
        b.boxa(if h < 1.0 { trim } else { cut }, Vec3::new(-x, 1.6 - if h < 1.0 { 0.45 } else { 0.0 }, z), Vec3::new(x, back + 2.0, z + h));
    }
    // the arch's orders, each stone cut to its place, standing on columns
    for o in 0..4 {
        let (ro, y) = (r + 0.18 + o as f32 * 0.52, 2.6 - o as f32 * 0.72);
        let n = 15 + o * 2;
        for k in 0..n {
            let a = std::f32::consts::PI * (k as f32 + 0.5) / n as f32;
            let long = std::f32::consts::PI * ro / n as f32 * 0.95;
            let c = Vec3::new(a.cos() * ro, y, spring + a.sin() * ro);
            b.boxr(if (k + o) % 2 == 0 { trim } else { cut }, c, Vec3::new(if k == n / 2 { 0.85 } else { 0.56 }, 0.9, long), Quat::from_rotation_y(-a));
        }
        for q in [-1.0f32, 1.0] {
            let c = Vec3::new(q * ro, y, 0.0);
            b.cyl(trim, c - Vec3::Z * 1.5, 0.27, spring + 1.4, 10, false);
            b.boxa(trim, c + Vec3::new(-0.38, -0.38, -1.5), c + Vec3::new(0.38, 0.38, 0.45));
            b.boxa(trim, c + Vec3::new(-0.40, -0.40, spring - 0.42), c + Vec3::new(0.40, 0.40, spring - 0.02));
        }
    }
    // the runes burning on the band over it, and the seal: a gold ring round an eye of light
    for k in 0..13 {
        let x = (k as f32 - 6.0) * 1.12;
        for _ in 0..3 {
            let turn = [0.0f32, 0.8, -0.8, 1.57][(rnd(&mut s) * 3.99) as usize];
            b.boxr(Surface::LitGlass, Vec3::new(x + (rnd(&mut s) - 0.5) * 0.34, 1.56, 12.85 + (rnd(&mut s) - 0.5) * 0.45), Vec3::new(0.09, 0.12, 0.62), Quat::from_rotation_y(turn));
        }
    }
    let eye = Vec3::new(0.0, 1.3, 14.9);
    for k in 0..20 {
        let a = k as f32 / 20.0 * std::f32::consts::TAU;
        b.boxr(Surface::Gold, eye + Vec3::new(a.cos(), 0.0, a.sin()) * 1.15, Vec3::new(0.20, 0.36, 0.40), Quat::from_rotation_y(-a));
        if k % 5 == 0 {
            b.boxr(Surface::Gold, eye + Vec3::new(a.cos(), 0.0, a.sin()) * 1.62, Vec3::new(0.62, 0.28, 0.20), Quat::from_rotation_y(-a));
        }
    }
    for k in 0..4 {
        b.boxr(Surface::LitGlass, eye, Vec3::new(1.10, 0.24, 0.46), Quat::from_rotation_y(k as f32 * std::f32::consts::FRAC_PI_4));
    }
    // inside the arch: a floor, the doors standing ajar on the dark
    b.boxa(Surface::Stone, Vec3::new(-r, -1.0, -4.0), Vec3::new(r, back, 0.06));
    b.boxa(Surface::Iron, Vec3::new(-r, back - 0.05, 0.0), Vec3::new(r, back + 0.2, spring + r));
    for q in [-1.0f32, 1.0] {
        let hinge = Vec3::new(q * r, back - 0.5, 0.0);
        let turn = Quat::from_rotation_z(-q * 0.42);
        let leaf = |x: f32, y: f32, z: f32| hinge + turn * Vec3::new(-q * x, y, 0.0) + Vec3::Z * z;
        let cols = 7;
        for k in 0..cols {
            let x = (k as f32 + 0.5) / cols as f32 * r;
            let top = spring + (r * r - (r - x).powi(2)).max(0.0).sqrt() - 0.1;
            b.boxr(Surface::Door, leaf(x, 0.0, top / 2.0), Vec3::new(r / cols as f32 - 0.03, 0.30, top), turn);
        }
        for z in [0.8f32, 2.6, 4.4, 6.0] {
            b.boxr(Surface::Iron, leaf(r * 0.47, -0.18, z), Vec3::new(r * 0.86, 0.09, 0.26), turn);
            for k in 0..4 {
                b.boxr(Surface::Gold, leaf(r * (0.14 + 0.22 * k as f32), -0.25, z), Vec3::splat(0.13), turn);
            }
        }
        for k in 0..10 {
            let a = k as f32 / 10.0 * std::f32::consts::TAU;
            b.boxr(Surface::Gold, leaf(r * 0.80 + a.cos() * 0.34, -0.32, 1.75 + a.sin() * 0.34), Vec3::new(0.13, 0.11, 0.24), turn * Quat::from_rotation_y(-a));
        }
    }
    // a guardian each side: a hooded figure in long robes, both hands on the hilt of a sword stood point down
    for q in [-1.0f32, 1.0] {
        let c = Vec3::new(q * 7.0, -1.0, 0.0);
        let g = trim;
        b.boxa(cut, c + Vec3::new(-1.55, -1.5, -3.0), c + Vec3::new(1.55, 1.5, 1.0));
        b.boxa(trim, c + Vec3::new(-1.7, -1.65, 1.0), c + Vec3::new(1.7, 1.65, 1.25));
        let at = c + Vec3::Z * 1.25;
        // (the robe: rings narrowing to the belt, folds standing out of them)
        for (z, h, rr) in [(0.0f32, 1.3f32, 1.22f32), (1.3, 1.3, 1.06), (2.6, 1.0, 0.92)] {
            b.cyl(g, at + Vec3::Z * z, rr, h + 0.02, 14, true);
        }
        for k in 0..12 {
            let a = k as f32 / 12.0 * std::f32::consts::TAU;
            pole(&mut b, g, at + Vec3::new(a.cos() * 1.24, a.sin() * 1.24, 0.0), at + Vec3::new(a.cos() * 0.86, a.sin() * 0.86, 3.6), 0.24);
        }
        b.cyl(g, at + Vec3::Z * 3.6, 0.80, 1.7, 12, true);
        b.boxr(g, at + Vec3::Z * 4.95, Vec3::new(2.5, 1.15, 0.75), Quat::IDENTITY);
        for e in [-1.0f32, 1.0] {
            let sh = at + Vec3::new(e * 1.15, 0.0, 4.9);
            let elbow = at + Vec3::new(e * 1.25, -0.65, 3.75);
            pole(&mut b, g, sh, elbow, 0.62);
            pole(&mut b, g, elbow, at + Vec3::new(e * 0.12, -1.45, 3.65), 0.46);
        }
        // the hood, deep and empty but for two sparks
        b.cyl(g, at + Vec3::Z * 5.3, 0.62, 0.75, 12, true);
        b.cone(g, at + Vec3::Z * 6.05, 0.70, 0.95, 12);
        b.boxa(Surface::Iron, at + Vec3::new(-0.36, -0.68, 5.38), at + Vec3::new(0.36, -0.40, 6.08));
        for e in [-0.15f32, 0.15] {
            b.boxr(Surface::LitGlass, at + Vec3::new(e, -0.70, 5.82), Vec3::new(0.12, 0.05, 0.07), Quat::IDENTITY);
        }
        // the sword
        let w = at + Vec3::new(0.0, -1.62, 0.0);
        b.boxr(cut, w + Vec3::Z * 1.65, Vec3::new(0.46, 0.16, 3.3), Quat::IDENTITY);
        b.boxr(trim, w + Vec3::Z * 1.65, Vec3::new(0.14, 0.24, 3.2), Quat::IDENTITY);
        b.boxr(Surface::Gold, w + Vec3::Z * 3.38, Vec3::new(1.5, 0.28, 0.24), Quat::IDENTITY);
        b.boxr(Surface::Gold, w + Vec3::Z * 4.15, Vec3::splat(0.34), Quat::from_rotation_z(0.78));
        pole(&mut b, Surface::Door, w + Vec3::Z * 3.4, w + Vec3::Z * 4.1, 0.2);
    }
    // the way in: worn flags, a fire bowl on a stem at each side, twice
    for k in 0..15 {
        for j in 0..5 {
            if rnd(&mut s) < 0.10 {
                continue;
            }
            let c = Vec3::new((j as f32 - 2.0) * 1.12 + (rnd(&mut s) - 0.5) * 0.08, 1.0 - k as f32 * 1.02, 0.0);
            b.boxr(if rnd(&mut s) < 0.5 { cut } else { trim }, c, Vec3::new(1.05, 0.95, 0.10 + rnd(&mut s) * 0.06), Quat::from_rotation_z((rnd(&mut s) - 0.5) * 0.06));
        }
    }
    for (x, y) in [(3.9f32, -4.6f32), (-3.9, -4.6), (3.9, -10.6), (-3.9, -10.6)] {
        let c = Vec3::new(x, y, 0.0);
        b.boxa(trim, c + Vec3::new(-0.5, -0.5, -1.0), c + Vec3::new(0.5, 0.5, 0.4));
        b.cyl(cut, c + Vec3::Z * 0.4, 0.26, 1.0, 10, false);
        b.cyl(Surface::Iron, c + Vec3::Z * 1.4, 0.62, 0.30, 12, true);
        for (fx, fy, fr, fh) in [(0.0f32, 0.0f32, 0.36f32, 1.25f32), (0.20, 0.08, 0.2, 0.8), (-0.18, 0.12, 0.2, 0.72), (0.02, -0.2, 0.2, 0.85)] {
            flame(&mut b, c + Vec3::new(fx, fy, 1.66), fr, fh);
        }
    }
    // old columns along it, some fallen
    for (k, (x, y)) in [(6.4f32, -7.4f32), (-6.4, -7.4), (6.4, -13.0), (-6.4, -13.0)].into_iter().enumerate() {
        let c = Vec3::new(x, y, 0.0);
        let tall = if k == 1 { 5.8 } else { 1.6 + rnd(&mut s) * 3.6 };
        b.boxa(trim, c + Vec3::new(-0.8, -0.8, -1.2), c + Vec3::new(0.8, 0.8, 0.35));
        b.cyl(cut, c + Vec3::Z * 0.35, 0.56, tall, 14, true);
        if tall < 4.0 {
            for j in 0..2 {
                let a = rnd(&mut s) * 6.28;
                let l = 1.2 + rnd(&mut s);
                let p = c + Vec3::new((1.9 + j as f32 * 0.9) * if x > 0.0 { 1.0 } else { -1.0 }, (rnd(&mut s) - 0.5) * 3.0, 0.42);
                for i in 0..3 {
                    b.boxr(cut, p, Vec3::new(0.62, l, 1.02), Quat::from_rotation_z(a) * Quat::from_rotation_y(i as f32 * std::f32::consts::FRAC_PI_3));
                }
            }
        } else {
            b.boxa(trim, c + Vec3::new(-0.8, -0.8, 0.35 + tall), c + Vec3::new(0.8, 0.8, 0.8 + tall));
        }
    }
    // the crag it's cut into
    for (x, y, z, w, h) in [(0.0f32, 21.0f32, 4.0f32, 7.5f32, 12.0f32), (-13.5, 9.0, 2.0, 5.2, 8.5), (13.5, 9.5, 2.5, 5.4, 9.5), (-17.5, 5.0, 0.0, 3.4, 4.5), (18.0, 5.5, 0.0, 3.2, 4.0), (-9.5, 17.5, 5.0, 5.0, 10.5), (10.0, 18.0, 4.0, 5.2, 11.5)] {
        crate::crag::crag(&mut b, Surface::Rock, &mut s, Vec3::new(x, y, z), Vec3::new(w, w * 0.95, h));
    }
    // each labyrinth's own
    if is("frozen") {
        // ice hung from every ledge, spears of it out of the ground
        for k in 0..34 {
            let x = -9.8 + 19.6 * k as f32 / 33.0;
            let l = 0.5 + rnd(&mut s) * 1.7;
            let z = if x.abs() < 8.3 && k % 3 == 0 { 13.6 } else { 11.4 };
            for (k, thick) in [0.24f32, 0.16, 0.08].into_iter().enumerate() {
                let p = Vec3::new(x, 1.35, z - l * k as f32 * 0.31);
                pole(&mut b, Surface::Plaster, p, p - Vec3::Z * l * 0.36, thick);
            }
        }
        for k in 0..12 {
            let q = if k % 2 == 0 { 1.0f32 } else { -1.0 };
            let p = Vec3::new(q * (8.6 + rnd(&mut s) * 5.0), -2.0 - rnd(&mut s) * 7.0, -0.6);
            let h = 1.6 + rnd(&mut s) * 3.4;
            b.cone(Surface::Plaster, p, 0.35 + h * 0.10, h, 5);
        }
    } else if is("coral") {
        // branching coral, grown up the piers and out of the ground
        for k in 0..14 {
            let q = if k % 2 == 0 { 1.0f32 } else { -1.0 };
            let foot = Vec3::new(q * (8.2 + rnd(&mut s) * 4.5), 0.4 - rnd(&mut s) * 7.5, -0.3);
            let sf = [Surface::Terracotta, Surface::Awning, Surface::Frame][k % 3];
            let tall = 1.2 + rnd(&mut s) * 2.2;
            let head = foot + Vec3::new((rnd(&mut s) - 0.5) * 0.8, 0.0, tall);
            pole(&mut b, sf, foot, head, 0.30);
            for i in 0..5 {
                let a = i as f32 * 1.4 + rnd(&mut s);
                let from = foot.lerp(head, 0.35 + 0.15 * i as f32);
                let to = from + Vec3::new(a.cos() * 0.7, a.sin() * 0.5, 0.75 + rnd(&mut s) * 0.5);
                pole(&mut b, sf, from, to, 0.17);
                b.cone(sf, to, 0.12, 0.3, 6);
            }
        }
    } else if is("undersky") {
        // stones that hang in a ring over it, and don't come down
        for k in 0..11 {
            let a = k as f32 / 11.0 * std::f32::consts::TAU;
            let p = Vec3::new(a.cos() * 9.0, 6.0 + a.sin() * 6.0, 21.0 + (a * 2.0).sin() * 1.3);
            let t = 0.9 + rnd(&mut s) * 0.9;
            crate::crag::crag(&mut b, Surface::Rock, &mut s, p, Vec3::new(t, t * 0.8, t * 0.9));
            b.boxr(Surface::LitGlass, p - Vec3::Z * (t + 0.15), Vec3::new(0.25, 0.25, 0.5), Quat::from_rotation_z(a));
        }
    } else if is("rootdeep") {
        // roots come over the top and down its face
        for k in 0..9 {
            let x = -9.5 + 19.0 * k as f32 / 8.0;
            let mut p = Vec3::new(x, 7.0, 16.5);
            for i in 0..9 {
                let t = i as f32 / 8.0;
                let q = Vec3::new(x + (t * 5.0 + k as f32).sin() * 0.8, 1.1 - t * 2.2, 15.5 * (1.0 - t) - 0.5);
                if q.x.abs() > r + 0.4 || q.z > spring + r + 0.6 {
                    pole(&mut b, Surface::Timber, p, q, 0.62 - t * 0.24);
                }
                p = q;
            }
        }
    } else if is("cinder") {
        // cracks with the fire showing through
        for k in 0..16 {
            let q = if k % 2 == 0 { 1.0f32 } else { -1.0 };
            let mut p = Vec3::new(q * (4.8 + rnd(&mut s) * 4.2), 1.5, 1.0 + rnd(&mut s) * 8.0);
            for _ in 0..4 {
                let e = p + Vec3::new((rnd(&mut s) - 0.5) * 1.3, 0.0, 0.5 + rnd(&mut s) * 0.6);
                pole(&mut b, Surface::LitGlass, p, e, 0.10);
                p = e;
            }
        }
    } else {
        // the barrow's standing stones
        for k in 0..8 {
            let q = if k % 2 == 0 { 1.0f32 } else { -1.0 };
            let p = Vec3::new(q * (10.5 + (k / 2) as f32 * 0.8), -3.5 - (k / 2) as f32 * 3.6, 1.0);
            let tall = 2.0 + rnd(&mut s) * 1.1;
            crate::crag::crag(&mut b, Surface::Rock, &mut s, p, Vec3::new(0.75, 0.55, tall));
        }
    }
    b.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_by_the_road_is_whole_and_the_right_size() {
        for seed in [3u64, 77, 912] {
            for (name, m, most) in [("tent", tent(seed), 6.0f32), ("pavilion", pavilion(seed), 8.0), ("wagon", wagon(seed), 6.0), ("camp", camp(seed, 13.0, false), 30.0), ("inn", inn(seed), 26.0), ("toll", toll_gate(seed, 7.3), 20.0), ("watchtower", watchtower(seed), 32.0), ("shrine", shrine(seed), 8.0), ("signpost", signpost(seed), 5.0), ("landing", landing(seed), 20.0), ("labyrinth gate", labyrinth_gate(seed, "frozen-halls-floor-1"), 34.0)] {
                assert!(!m.parts.is_empty(), "{name}");
                for (s, p) in &m.parts {
                    assert!(p.indices.iter().all(|i| (*i as usize) < p.vertices.len()), "{name} {s:?}");
                    assert!(p.vertices.iter().all(|v| v.pos.iter().all(|c| c.is_finite() && c.abs() < most) && v.pos[2] > if name == "labyrinth gate" { -14.0 } else { -2.0 }), "{name} {s:?}: a corner out of place");
                }
            }
        }
    }

    #[test]
    fn the_toll_gate_lets_a_wagon_through() {
        let m = toll_gate(5, 7.3);
        // nothing in the way of the road up to ten feet, but the bar at one side
        for (s, p) in &m.parts {
            for v in &p.vertices {
                assert!(!(v.pos[0].abs() < 2.4 && v.pos[2] < 3.1 && v.pos[1].abs() < 1.6), "{s:?} at {:?}", v.pos);
            }
        }
    }
}
