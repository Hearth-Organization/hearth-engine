//! Cutting closed meshes with planes. A mesh here is a list of triangles (corners anticlockwise seen from outside).
//! A cut keeps what's inside the plane and closes the opening with a cap: the cut's edges are joined into loops
//! and each loop is filled (ear clipping), so every piece stays closed.

use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

/// A triangle, anticlockwise seen from outside.
pub type Tri = [Vec3; 3];

/// Distances this close to a plane count as on it.
const ON: f32 = 1e-6;

/// A plane: points with `normal · p <= d` are inside (kept); `normal` points out.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Plane {
    pub normal: Vec3,
    pub d: f32,
}

impl Plane {
    /// The plane through `point` facing `normal` (out).
    pub fn new(normal: Vec3, point: Vec3) -> Plane {
        let n = normal.normalize_or_zero();
        Plane { normal: n, d: n.dot(point) }
    }

    /// How far outside (negative: inside).
    pub fn side(&self, p: Vec3) -> f32 {
        self.normal.dot(p) - self.d
    }
}

/// A triangle's area.
pub fn area(t: &Tri) -> f32 {
    (t[1] - t[0]).cross(t[2] - t[0]).length() * 0.5
}

/// Volume and centre of mass of a closed mesh (0 and the corners' average when it isn't closed or is flat).
pub fn volume_and_centre(tris: &[Tri]) -> (f32, Vec3) {
    let mut v = 0.0f32;
    let mut c = Vec3::ZERO;
    // From a point near the mesh, so big coordinates don't lose precision.
    let o = tris.first().map(|t| t[0]).unwrap_or_default();
    for t in tris {
        let (a, b, d) = (t[0] - o, t[1] - o, t[2] - o);
        let vol = a.dot(b.cross(d)) / 6.0;
        v += vol;
        c += vol * (a + b + d) / 4.0;
    }
    if v.abs() < 1e-12 {
        let n = (tris.len() * 3).max(1) as f32;
        return (0.0, tris.iter().flat_map(|t| t.iter()).copied().sum::<Vec3>() / n);
    }
    (v, o + c / v)
}

/// The corners, each once (for a convex hull).
pub fn corners(tris: &[Tri]) -> Vec<Vec3> {
    let mut out: Vec<Vec3> = Vec::new();
    for p in tris.iter().flat_map(|t| t.iter()) {
        if !out.iter().any(|q| (*q - *p).length_squared() < 1e-10) {
            out.push(*p);
        }
    }
    out
}

/// The smallest box holding every corner.
pub fn bounds(tris: &[Tri]) -> (Vec3, Vec3) {
    let mut lo = Vec3::splat(f32::MAX);
    let mut hi = Vec3::splat(f32::MIN);
    for p in tris.iter().flat_map(|t| t.iter()) {
        lo = lo.min(*p);
        hi = hi.max(*p);
    }
    if lo.x > hi.x {
        (Vec3::ZERO, Vec3::ZERO)
    } else {
        (lo, hi)
    }
}

/// A box's triangles (half sizes, centred on the origin).
pub fn box_mesh(half: Vec3) -> Vec<Tri> {
    let c = |x: f32, y: f32, z: f32| Vec3::new(x * half.x, y * half.y, z * half.z);
    // Each face as four corners anticlockwise from outside.
    let faces = [
        [c(1., -1., -1.), c(1., 1., -1.), c(1., 1., 1.), c(1., -1., 1.)],
        [c(-1., 1., -1.), c(-1., -1., -1.), c(-1., -1., 1.), c(-1., 1., 1.)],
        [c(1., 1., -1.), c(-1., 1., -1.), c(-1., 1., 1.), c(1., 1., 1.)],
        [c(-1., -1., -1.), c(1., -1., -1.), c(1., -1., 1.), c(-1., -1., 1.)],
        [c(-1., -1., 1.), c(1., -1., 1.), c(1., 1., 1.), c(-1., 1., 1.)],
        [c(-1., 1., -1.), c(1., 1., -1.), c(1., -1., -1.), c(-1., -1., -1.)],
    ];
    faces.iter().flat_map(|f| [[f[0], f[1], f[2]], [f[0], f[2], f[3]]]).collect()
}

/// Triangles from points and corner indices (a model's mesh).
pub fn from_indexed(points: &[Vec3], triangles: &[[u32; 3]]) -> Vec<Tri> {
    triangles
        .iter()
        .filter(|t| t.iter().all(|&i| (i as usize) < points.len()))
        .map(|t| [points[t[0] as usize], points[t[1] as usize], points[t[2] as usize]])
        .filter(|t| area(t) > 1e-12)
        .collect()
}

/// Cuts a closed mesh with a plane: what's inside, closed with a cap, and the cap's triangles on their own.
pub fn clip(tris: &[Tri], plane: &Plane) -> (Vec<Tri>, Vec<Tri>) {
    let mut kept = Vec::with_capacity(tris.len());
    let mut cut: Vec<(Vec3, Vec3)> = Vec::new();
    // Edges of faces lying in the plane and kept: the surface is already closed there, so no cap goes over them.
    let mut flat: Vec<(Vec3, Vec3)> = Vec::new();
    for t in tris {
        let s = [plane.side(t[0]), plane.side(t[1]), plane.side(t[2])];
        let s = s.map(|x| if x.abs() <= ON { 0.0 } else { x });
        if s.iter().all(|&x| x <= 0.0) {
            // Lying in the plane: kept only when it faces out (it's the outside there, not a cut).
            if s.iter().all(|&x| x == 0.0) && (t[1] - t[0]).cross(t[2] - t[0]).dot(plane.normal) < 0.0 {
                continue;
            }
            if s.iter().all(|&x| x == 0.0) {
                flat.extend([(t[0], t[1]), (t[1], t[2]), (t[2], t[0])]);
            }
            kept.push(*t);
            // An edge lying in the plane, with the rest of the triangle inside, borders the cap.
            for k in 0..3 {
                let (a, b) = (k, (k + 1) % 3);
                if s[a] == 0.0 && s[b] == 0.0 && s[(k + 2) % 3] < 0.0 {
                    cut.push((t[b], t[a]));
                }
            }
            continue;
        }
        if s.iter().all(|&x| x >= 0.0) {
            continue;
        }
        // Crossing: keep the inside part (a triangle or a four-sided piece).
        let mut poly: Vec<(Vec3, bool)> = Vec::with_capacity(4);
        for k in 0..3 {
            let (a, b) = (k, (k + 1) % 3);
            if s[a] <= 0.0 {
                poly.push((t[a], s[a] == 0.0));
            }
            if (s[a] < 0.0 && s[b] > 0.0) || (s[a] > 0.0 && s[b] < 0.0) {
                let f = s[a] / (s[a] - s[b]);
                poly.push((t[a] + (t[b] - t[a]) * f, true));
            }
        }
        for k in 1..poly.len().saturating_sub(1) {
            let tri = [poly[0].0, poly[k].0, poly[k + 1].0];
            if area(&tri) > 1e-14 {
                kept.push(tri);
            }
        }
        // The edge along the plane (walked backwards: the cap runs the other way round).
        let n = poly.len();
        for k in 0..n {
            let (a, b) = (poly[k], poly[(k + 1) % n]);
            if a.1 && b.1 && (a.0 - b.0).length_squared() > 1e-14 {
                cut.push((b.0, a.0));
            }
        }
    }
    if !flat.is_empty() {
        let near = |a: Vec3, b: Vec3| (a - b).length_squared() < 1e-9;
        cut.retain(|&(a, b)| !flat.iter().any(|&(c, d)| (near(a, c) && near(b, d)) || (near(a, d) && near(b, c))));
    }
    let cap = cap(&cut, plane);
    kept.extend(cap.iter().copied());
    (kept, cap)
}

/// Joins the cut's edges into loops and fills them.
fn cap(edges: &[(Vec3, Vec3)], plane: &Plane) -> Vec<Tri> {
    let mut used = vec![false; edges.len()];
    let near = |a: Vec3, b: Vec3| (a - b).length_squared() < 1e-9;
    let mut out = Vec::new();
    // The plane's own directions, so loops can be filled flat.
    let n = plane.normal;
    let u = if n.x.abs() < 0.9 { Vec3::X.cross(n).normalize() } else { Vec3::Y.cross(n).normalize() };
    let v = n.cross(u);
    for start in 0..edges.len() {
        if used[start] {
            continue;
        }
        used[start] = true;
        let mut ring = vec![edges[start].0];
        let mut end = edges[start].1;
        let mut closed = false;
        for _ in 0..edges.len() {
            if near(end, ring[0]) {
                closed = true;
                break;
            }
            let Some(next) = (0..edges.len()).find(|&k| !used[k] && near(edges[k].0, end)) else { break };
            used[next] = true;
            ring.push(edges[next].0);
            end = edges[next].1;
        }
        if !closed || ring.len() < 3 {
            continue;
        }
        let flat: Vec<Vec2> = ring.iter().map(|p| Vec2::new(p.dot(u), p.dot(v))).collect();
        // Seen from outside (along the normal) a cap runs anticlockwise; a loop the other way is a hole's edge,
        // left open (the outer cap covers it).
        if signed_area(&flat) <= 0.0 {
            continue;
        }
        for [a, b, c] in ear_clip(&flat) {
            out.push([ring[a], ring[b], ring[c]]);
        }
    }
    out
}

fn signed_area(p: &[Vec2]) -> f32 {
    let n = p.len();
    (0..n).map(|k| p[k].perp_dot(p[(k + 1) % n])).sum::<f32>() * 0.5
}

fn inside_tri(p: Vec2, a: Vec2, b: Vec2, c: Vec2) -> bool {
    let d1 = (b - a).perp_dot(p - a);
    let d2 = (c - b).perp_dot(p - b);
    let d3 = (a - c).perp_dot(p - c);
    d1 > 0.0 && d2 > 0.0 && d3 > 0.0
}

/// Fills an anticlockwise polygon with triangles (ear clipping).
pub fn ear_clip(poly: &[Vec2]) -> Vec<[usize; 3]> {
    let mut idx: Vec<usize> = (0..poly.len()).collect();
    let mut out = Vec::new();
    while idx.len() > 3 {
        let m = idx.len();
        let ear = (0..m).find(|&k| {
            let (a, b, c) = (idx[(k + m - 1) % m], idx[k], idx[(k + 1) % m]);
            let (pa, pb, pc) = (poly[a], poly[b], poly[c]);
            (pb - pa).perp_dot(pc - pb) > 1e-12 && !idx.iter().any(|&j| j != a && j != b && j != c && inside_tri(poly[j], pa, pb, pc))
        });
        match ear {
            Some(k) => {
                out.push([idx[(k + m - 1) % m], idx[k], idx[(k + 1) % m]]);
                idx.remove(k);
            }
            // Only straight runs left (or a broken loop): a fan finishes it.
            None => break,
        }
    }
    for k in 1..idx.len().saturating_sub(1) {
        out.push([idx[0], idx[k], idx[k + 1]]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cut_box_stays_closed() {
        let cube = box_mesh(Vec3::splat(1.0));
        let (v, c) = volume_and_centre(&cube);
        assert!((v - 8.0).abs() < 1e-4 && c.length() < 1e-5, "{v} {c}");
        // Cut on a slant: what's kept is closed (its volume matches the part of the cube under the plane).
        let p = Plane::new(Vec3::new(1.0, 1.0, 0.0), Vec3::ZERO);
        let (kept, cap) = clip(&cube, &p);
        let (v, c) = volume_and_centre(&kept);
        assert!((v - 4.0).abs() < 1e-3, "half the cube: {v}");
        assert!(c.x < 0.0 && c.y < 0.0, "{c}");
        let cap_area: f32 = cap.iter().map(area).sum();
        assert!((cap_area - 2.0 * 2.0f32.sqrt() * 2.0).abs() < 1e-3, "the cap is the diagonal section: {cap_area}");
        for t in &cap {
            let n = (t[1] - t[0]).cross(t[2] - t[0]).normalize();
            assert!(n.dot(p.normal) > 0.99, "caps face out of the piece");
        }
        // Cut along a face: nothing cut, all kept.
        let (kept, cap) = clip(&cube, &Plane::new(Vec3::X, Vec3::X));
        assert_eq!(kept.len(), 12);
        assert!(cap.is_empty());
        // Cut away entirely.
        let (kept, _) = clip(&cube, &Plane::new(Vec3::X, Vec3::new(-2.0, 0.0, 0.0)));
        assert!(kept.is_empty());
    }

    #[test]
    fn an_l_shaped_section_is_filled() {
        // An L-shaped prism (not convex) cut across: its cap is an L too.
        let l = [Vec2::new(0.0, 0.0), Vec2::new(2.0, 0.0), Vec2::new(2.0, 1.0), Vec2::new(1.0, 1.0), Vec2::new(1.0, 2.0), Vec2::new(0.0, 2.0)];
        let tris = ear_clip(&l);
        assert_eq!(tris.len(), 4);
        let a: f32 = tris.iter().map(|t| (l[t[1]] - l[t[0]]).perp_dot(l[t[2]] - l[t[0]]) * 0.5).sum();
        assert!((a - 3.0).abs() < 1e-5, "{a}");
    }
}
