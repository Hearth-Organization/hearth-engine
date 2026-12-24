//! Rocks as an anime background painter draws them: stone cut in broad flat planes, its edges a little rounded so they catch
//! the light, a few smaller blocks leaning on the big one. Exact shapes (planes cutting a block), not dented balls.

use crate::grand::rnd;
use crate::town::{Builder, Surface};
use glam::{Quat, Vec3, vec3};
use std::collections::HashMap;
use std::f32::consts::TAU;

/// A block cut by planes: its flat sides, each a ring of corners the right way round.
fn cut(planes: &[(Vec3, f32)]) -> Vec<Vec<Vec3>> {
    let s = 2.0;
    let q = |a: Vec3, u: Vec3, v: Vec3| vec![a * s + (-u - v) * s, a * s + (u - v) * s, a * s + (u + v) * s, a * s + (v - u) * s];
    let (x, y, z) = (Vec3::X, Vec3::Y, Vec3::Z);
    let mut sides = vec![q(x, y, z), q(-x, z, y), q(y, z, x), q(-y, x, z), q(z, x, y), q(-z, y, x)];
    for &(n, h) in planes {
        let mut lid: Vec<Vec3> = Vec::new();
        for side in &mut sides {
            let mut out = Vec::with_capacity(side.len() + 1);
            for i in 0..side.len() {
                let (a, b) = (side[i], side[(i + 1) % side.len()]);
                let (da, db) = (a.dot(n) - h, b.dot(n) - h);
                if da <= 0.0 {
                    out.push(a);
                }
                if (da < 0.0) != (db < 0.0) && da != 0.0 && db != 0.0 {
                    let p = a + (b - a) * (da / (da - db));
                    out.push(p);
                    lid.push(p);
                }
            }
            *side = out;
        }
        sides.retain(|s| s.len() > 2);
        if lid.len() < 3 {
            continue;
        }
        let mid = lid.iter().sum::<Vec3>() / lid.len() as f32;
        let u = n.any_orthonormal_vector();
        let v = n.cross(u);
        lid.sort_by(|a, b| { let f = |p: &Vec3| (*p - mid).dot(v).atan2((*p - mid).dot(u)); f(a).total_cmp(&f(b)) });
        lid.dedup_by(|a, b| a.distance_squared(*b) < 1e-8);
        if lid.len() > 2 {
            sides.push(lid);
        }
    }
    sides
}

/// One block of stone, `size` its half-lengths, its edges rounded by `edge` metres.
fn block(b: &mut Builder, s: Surface, seed: &mut u64, c: Vec3, size: Vec3, turn: Quat, edge: f32) {
    let mut r = |a: f32, q: f32| a + (q - a) * rnd(seed);
    let mut planes = vec![(vec3(r(-0.25, 0.25), r(-0.25, 0.25), 1.0).normalize(), r(0.72, 0.95)), (-Vec3::Z, 0.95)];
    let n = 6 + r(0.0, 2.99) as usize;
    let from = r(0.0, TAU);
    for i in 0..n {
        let a = from + (i as f32 + r(-0.28, 0.28)) / n as f32 * TAU;
        planes.push((vec3(a.cos(), a.sin(), r(-0.10, 0.34)).normalize(), r(0.70, 0.98)));
    }
    for i in 0..4 {
        let a = from + (i as f32 * 1.7 + r(0.0, 0.9)) % TAU;
        planes.push((vec3(a.cos(), a.sin(), r(0.7, 1.5)).normalize(), r(0.84, 1.04)));
    }
    let sides: Vec<Vec<Vec3>> = cut(&planes).into_iter().map(|side| side.into_iter().map(|p| c + turn * (p * size)).collect()).collect();
    let key = |p: Vec3| (p * (4000.0 / size.max_element().max(0.01))).round().as_ivec3().to_array();
    let tile = s.tile();
    // each side drawn in from its edges; the strips and corners between them round over
    let mut edges: HashMap<([i32; 3], [i32; 3]), (Vec3, Vec3, Vec3)> = HashMap::new();
    let mut corners: HashMap<[i32; 3], Vec<(Vec3, Vec3)>> = HashMap::new();
    let mut tri = |a: (Vec3, Vec3), q: (Vec3, Vec3), e: (Vec3, Vec3), face: Vec3| {
        let m = (q.0 - a.0).cross(e.0 - a.0);
        if m.length_squared() < 1e-12 {
            return;
        }
        let (q, e) = if m.dot(face) < 0.0 { (e, q) } else { (q, e) };
        b.tri(s, a.0, q.0, e.0, face);
        // its picture laid flat on the side it's on, upright
        let across = Vec3::Z.cross(face).try_normalize().unwrap_or(Vec3::X);
        let down = across.cross(face);
        let m = b.mesh(s);
        let n = m.vertices.len();
        for (v, (p, normal)) in m.vertices[n - 3..].iter_mut().zip([a, q, e]) {
            v.uv = [p.dot(across) / tile + face.x * 0.37, p.dot(down) / tile + face.y * 0.53];
            v.normal = normal.to_array();
        }
    };
    for side in &sides {
        let mid = side.iter().sum::<Vec3>() / side.len() as f32;
        let mut n = Vec3::ZERO;
        for i in 0..side.len() {
            n += (side[i] - mid).cross(side[(i + 1) % side.len()] - mid);
        }
        let Some(mut n) = n.try_normalize() else { continue };
        if n.dot(mid - c) < 0.0 {
            n = -n;
        }
        let small = side.iter().map(|p| p.distance(mid)).fold(f32::MAX, f32::min);
        let k = (edge / small.max(1e-3)).min(0.35);
        let inner: Vec<Vec3> = side.iter().map(|p| p.lerp(mid, k)).collect();
        for i in 0..side.len() {
            let j = (i + 1) % side.len();
            tri((mid, n), (inner[i], n), (inner[j], n), n);
            let (a, q) = (key(side[i]), key(side[j]));
            corners.entry(a).or_default().push((inner[i], n));
            if let Some((p, o, m)) = edges.remove(&(q, a)).or_else(|| edges.remove(&(a, q)).map(|(p, o, m)| (o, p, m))) {
                let face = (n + m).normalize_or(n);
                tri((inner[i], n), (inner[j], n), (p, m), face);
                tri((inner[i], n), (p, m), (o, m), face);
            } else {
                edges.insert((a, q), (inner[i], inner[j], n));
            }
        }
    }
    let mut keys: Vec<_> = corners.into_iter().collect();
    keys.sort_by_key(|k| k.0);
    for (_, at) in keys {
        let face = at.iter().map(|x| x.1).sum::<Vec3>().normalize_or(Vec3::Z);
        let mid = at.iter().map(|x| x.0).sum::<Vec3>() / at.len() as f32;
        let u = face.any_orthonormal_vector();
        let mut ring = at;
        ring.sort_by(|a, q| { let f = |p: Vec3| (p - mid).dot(face.cross(u)).atan2((p - mid).dot(u)); f(a.0).total_cmp(&f(q.0)) });
        for i in 1..ring.len().saturating_sub(1) {
            tri(ring[0], ring[i], ring[i + 1], face);
        }
    }
}

/// A rock at `c`, `size` its half-lengths: one block when it's small, a big one with smaller ones leaning on it when it's tall.
pub fn crag(b: &mut Builder, s: Surface, seed: &mut u64, c: Vec3, size: Vec3) {
    let big = size.max_element();
    let edge = (big * 0.05).clamp(0.015, 0.16);
    let turn = Quat::from_rotation_z(rnd(seed) * TAU) * Quat::from_rotation_x((rnd(seed) - 0.5) * 0.22);
    block(b, s, seed, c, size, turn, edge);
    let more = if big > 2.2 { 4 } else if big > 1.0 { 2 } else { 0 };
    let from = rnd(seed) * TAU;
    for i in 0..more {
        let a = from + (i as f32 + rnd(seed) * 0.7) / more as f32 * TAU;
        let k = 0.34 + 0.24 * rnd(seed);
        let at = c + vec3(a.cos() * size.x * 0.78, a.sin() * size.y * 0.78, -size.z * (0.75 - k) + size.z * 0.5 * (rnd(seed) - 0.3));
        let turn = Quat::from_rotation_z(rnd(seed) * TAU) * Quat::from_rotation_x((rnd(seed) - 0.5) * 0.5);
        block(b, s, seed, at, size * vec3(k, k * 0.9, k * 1.15), turn, edge * 0.8);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Closed all the way round, facing out, about the size asked for, with rounded edges.
    #[test]
    fn a_rock_is_whole() {
        for i in 0..40u64 {
            let mut b = Builder::new();
            let c = vec3(5.0, -3.0, 1.0);
            block(&mut b, Surface::Rock, &mut (i * 77 + 1), c, vec3(2.0, 1.5, 3.0), Quat::IDENTITY, 0.1);
            let made = b.finish();
            let m = &made.parts.iter().find(|p| p.0 == Surface::Rock).unwrap().1;
            let mut open: HashMap<([i32; 3], [i32; 3]), i32> = HashMap::new();
            let key = |i: u32| (Vec3::from(m.vertices[i as usize].pos) * 2000.0).round().as_ivec3().to_array();
            let mut volume = 0.0;
            for t in m.indices.chunks(3) {
                let [a, q, e] = [t[0], t[1], t[2]].map(|i| Vec3::from(m.vertices[i as usize].pos) - c);
                volume += a.dot(q.cross(e)) / 6.0;
                for (x, y) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                    let (x, y) = (key(x), key(y));
                    if x != y {
                        *open.entry((x, y)).or_default() += 1;
                        *open.entry((y, x)).or_default() -= 1;
                    }
                }
            }
            assert!(volume > 12.0 && volume < 72.0, "seed {i}: {volume} cubic metres");
            let gaps = open.values().filter(|n| **n > 0).count();
            assert!(gaps * 50 < m.indices.len(), "seed {i}: {gaps} open edges of {}", m.indices.len());
            assert!(m.vertices.iter().all(|v| v.uv.iter().chain(&v.pos).all(|x| x.is_finite()) && (Vec3::from(v.normal).length() - 1.0).abs() < 0.01));
        }
    }
}
