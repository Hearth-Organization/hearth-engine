//! Sculpted shapes: a skull, a spine. Tapering tubes (x, y, z, radius through points) blended into one surface where
//! they meet, and cut where a part is a hollow (an eye socket, a nostril), meshed as one piece. Tubes drawn one by one
//! show every join as a seam and every end as a cut-off pipe; blended, a jaw grows out of the skull and a tooth out
//! of the jaw.

use glam::Vec3;
use hearth_render::{MeshData, Vertex};
use serde::Deserialize;

/// One part: a tube through `points` (x, y, z, radius), squashed across `flat_axis` by `flat` (0 round, 0.6 a blade);
/// `blend` how far (metres) it melts into what it meets; `cut` makes it a hollow taken out of the rest.
#[derive(Deserialize, Clone)]
pub struct Part {
    pub points: Vec<[f32; 4]>,
    #[serde(default)]
    pub flat: f32,
    #[serde(default)]
    pub flat_axis: Option<[f32; 3]>,
    #[serde(default = "blend_default")]
    pub blend: f32,
    #[serde(default)]
    pub cut: bool,
}

fn blend_default() -> f32 {
    0.4
}

/// A whole sculpted thing: its parts, its colour, how fine its surface is (metres between samples).
#[derive(Deserialize, Clone)]
pub struct Sculpt {
    #[serde(default)]
    pub what: String,
    pub parts: Vec<Part>,
    #[serde(default = "colour_default")]
    pub color: [f32; 3],
    #[serde(default = "step_default")]
    pub step: f32,
}

fn colour_default() -> [f32; 3] {
    [0.86, 0.8, 0.66]
}

fn step_default() -> f32 {
    0.12
}

/// Distance from `p` to a tube segment a→b whose radius runs ra→rb (a round cone, near enough).
fn tube(p: Vec3, a: Vec3, b: Vec3, ra: f32, rb: f32) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
    (p - (a + ab * t)).length() - (ra + (rb - ra) * t)
}

fn smin(a: f32, b: f32, k: f32) -> f32 {
    if k <= 0.0 {
        return a.min(b);
    }
    let h = (0.5 + 0.5 * (b - a) / k).clamp(0.0, 1.0);
    b + (a - b) * h - k * h * (1.0 - h)
}

impl Part {
    fn dist(&self, p: Vec3) -> f32 {
        // squashed across its axis: the point stretched that way before measuring
        let (ax, s) = match (self.flat > 0.0, self.flat_axis) {
            (true, Some(a)) => (Vec3::from(a).normalize_or_zero(), 1.0 / (1.0 - self.flat.min(0.9))),
            (true, None) => (Vec3::Z, 1.0 / (1.0 - self.flat.min(0.9))),
            _ => (Vec3::ZERO, 1.0),
        };
        let c = Vec3::new(self.points[0][0], self.points[0][1], self.points[0][2]);
        let warp = |q: Vec3| if s != 1.0 { q + ax * (q - c).dot(ax) * (s - 1.0) } else { q };
        let q = warp(p);
        let mut d = f32::MAX;
        for w in self.points.windows(2) {
            let (a, b) = (warp(Vec3::new(w[0][0], w[0][1], w[0][2])), warp(Vec3::new(w[1][0], w[1][1], w[1][2])));
            d = d.min(tube(q, a, b, w[0][3], w[1][3]));
        }
        if self.points.len() == 1 {
            let a = warp(Vec3::new(self.points[0][0], self.points[0][1], self.points[0][2]));
            d = (q - a).length() - self.points[0][3];
        }
        // the stretch makes distances across the axis too long: scaled back, roughly
        d / s.sqrt()
    }

    fn bounds(&self) -> (Vec3, Vec3) {
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for p in &self.points {
            let c = Vec3::new(p[0], p[1], p[2]);
            lo = lo.min(c - Vec3::splat(p[3]));
            hi = hi.max(c + Vec3::splat(p[3]));
        }
        let m = Vec3::splat(self.blend * 2.0 + 0.3);
        (lo - m, hi + m)
    }
}

/// The sculpt's distance at a point, worked out from its parts (as the field was built: solids melted, hollows cut).
fn dist_at(parts: &[(Part, Vec3, Vec3)], p: Vec3) -> f32 {
    let mut f = 1.0e3f32;
    for cut_pass in [false, true] {
        for (part, a, b) in parts.iter().filter(|(q, _, _)| q.cut == cut_pass) {
            if p.x < a.x || p.y < a.y || p.z < a.z || p.x > b.x || p.y > b.y || p.z > b.z {
                continue;
            }
            let d = part.dist(p);
            f = if cut_pass { -smin(-f, d, part.blend) } else { smin(f, d, part.blend) };
        }
    }
    f
}

/// A part's points made into a smooth curve (Catmull-Rom, four steps a span), radii eased the same way: straight
/// tubes between the given points bent at each one like a drinking straw.
fn smoothed(p: &Part) -> Part {
    if p.points.len() < 3 {
        return p.clone();
    }
    let pts: Vec<glam::Vec4> = p.points.iter().map(|q| glam::Vec4::from(*q)).collect();
    let n = pts.len();
    let mut out = Vec::new();
    for i in 0..n - 1 {
        let (p0, p1, p2, p3) = (pts[i.saturating_sub(1)], pts[i], pts[i + 1], pts[(i + 2).min(n - 1)]);
        for k in 0..4 {
            let t = k as f32 / 4.0;
            let (t2, t3) = (t * t, t * t * t);
            let v = 0.5 * (2.0 * p1 + (p2 - p0) * t + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2 + (3.0 * p1 - p0 - 3.0 * p2 + p3) * t3);
            out.push([v.x, v.y, v.z, v.w.max(0.01)]);
        }
    }
    out.push(p.points[n - 1]);
    Part { points: out, ..p.clone() }
}

/// The sculpt as one mesh: positions, normals from the field's slope, a picture laid on from the side each face
/// mostly looks (u, v in metres / 7).
pub fn build(sc: &Sculpt) -> MeshData {
    let sc = &Sculpt { parts: sc.parts.iter().map(smoothed).collect(), ..sc.clone() };
    let step = sc.step.max(0.04);
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for p in &sc.parts {
        let (a, b) = p.bounds();
        lo = lo.min(a);
        hi = hi.max(b);
    }
    if lo.x > hi.x {
        return MeshData::default();
    }
    let n = ((hi - lo) / step).ceil().as_uvec3() + glam::UVec3::ONE;
    let (nx, ny, nz) = (n.x as usize, n.y as usize, n.z as usize);
    if nx * ny * nz > 40_000_000 {
        eprintln!("{}: too big to sculpt at {step} m", sc.what);
        return MeshData::default();
    }
    let idx = |x: usize, y: usize, z: usize| (z * ny + y) * nx + x;
    let pos = |x: usize, y: usize, z: usize| lo + Vec3::new(x as f32, y as f32, z as f32) * step;
    let far = 1.0e3f32;
    let mut field = vec![far; nx * ny * nz];
    // the solid parts melted together, each over its own box only; then the hollows taken out
    for cut_pass in [false, true] {
        for part in sc.parts.iter().filter(|p| p.cut == cut_pass && !p.points.is_empty()) {
            let (a, b) = part.bounds();
            let i0 = ((a - lo) / step).floor().max(Vec3::ZERO).as_uvec3();
            let i1 = (((b - lo) / step).ceil().as_uvec3()).min(n - glam::UVec3::ONE);
            for z in i0.z as usize..=i1.z as usize {
                for y in i0.y as usize..=i1.y as usize {
                    for x in i0.x as usize..=i1.x as usize {
                        let d = part.dist(pos(x, y, z));
                        let f = &mut field[idx(x, y, z)];
                        *f = if cut_pass { -smin(-*f, d, part.blend) } else { smin(*f, d, part.blend) };
                    }
                }
            }
        }
    }
    // surface nets: one vertex per cell the surface crosses, at the mean of its edge crossings
    let corners = [(0, 0, 0), (1, 0, 0), (0, 1, 0), (1, 1, 0), (0, 0, 1), (1, 0, 1), (0, 1, 1), (1, 1, 1)];
    let edges = [(0, 1), (2, 3), (4, 5), (6, 7), (0, 2), (1, 3), (4, 6), (5, 7), (0, 4), (1, 5), (2, 6), (3, 7)];
    let mut cell_vertex = vec![u32::MAX; nx * ny * nz];
    let mut positions: Vec<Vec3> = Vec::new();
    for z in 0..nz - 1 {
        for y in 0..ny - 1 {
            for x in 0..nx - 1 {
                let mut v = [0.0f32; 8];
                let mut inside = 0;
                for (c, &(a, b, cc)) in corners.iter().enumerate() {
                    v[c] = field[idx(x + a, y + b, z + cc)];
                    if v[c] < 0.0 {
                        inside += 1;
                    }
                }
                if inside == 0 || inside == 8 {
                    continue;
                }
                let (mut sum, mut count) = (Vec3::ZERO, 0.0);
                for &(a, b) in &edges {
                    if (v[a] < 0.0) != (v[b] < 0.0) {
                        let t = v[a] / (v[a] - v[b]);
                        let pa = Vec3::new(corners[a].0 as f32, corners[a].1 as f32, corners[a].2 as f32);
                        let pb = Vec3::new(corners[b].0 as f32, corners[b].1 as f32, corners[b].2 as f32);
                        sum += pa.lerp(pb, t);
                        count += 1.0;
                    }
                }
                cell_vertex[idx(x, y, z)] = positions.len() as u32;
                positions.push(pos(x, y, z) + sum / count * step);
            }
        }
    }
    let mut indices: Vec<u32> = Vec::new();
    for z in 1..nz - 1 {
        for y in 1..ny - 1 {
            for x in 1..nx - 1 {
                let here = field[idx(x, y, z)] < 0.0;
                // the edges going +x, +y, +z from this point: a quad of the four cells round each that the surface crosses
                for axis in 0..3 {
                    let (dx, dy, dz) = [(1, 0, 0), (0, 1, 0), (0, 0, 1)][axis];
                    if x + dx >= nx || y + dy >= ny || z + dz >= nz {
                        continue;
                    }
                    let there = field[idx(x + dx, y + dy, z + dz)] < 0.0;
                    if here == there {
                        continue;
                    }
                    let cells: [(usize, usize, usize); 4] = match axis {
                        0 => [(x, y - 1, z - 1), (x, y, z - 1), (x, y, z), (x, y - 1, z)],
                        1 => [(x - 1, y, z - 1), (x - 1, y, z), (x, y, z), (x, y, z - 1)],
                        _ => [(x - 1, y - 1, z), (x, y - 1, z), (x, y, z), (x - 1, y, z)],
                    };
                    let q: Vec<u32> = cells.iter().map(|&(a, b, c)| cell_vertex[idx(a, b, c)]).collect();
                    if q.iter().any(|&i| i == u32::MAX) {
                        continue;
                    }
                    // facing out of the solid
                    let flip = if axis == 1 { here } else { !here };
                    if flip {
                        indices.extend_from_slice(&[q[0], q[1], q[2], q[0], q[2], q[3]]);
                    } else {
                        indices.extend_from_slice(&[q[0], q[2], q[1], q[0], q[3], q[2]]);
                    }
                }
            }
        }
    }
    // each point pulled onto the true surface, and its normal from the true slope (the grid's own slope is flat
    // within each cell, and drew every cell as a terrace)
    let boxed: Vec<(Part, Vec3, Vec3)> = sc.parts.iter().filter(|p| !p.points.is_empty()).map(|p| {
        let (a, b) = p.bounds();
        (p.clone(), a, b)
    }).collect();
    let sample = |p: Vec3| dist_at(&boxed, p);
    let e = step * 0.25;
    let slope = |p: Vec3| Vec3::new(sample(p + Vec3::X * e) - sample(p - Vec3::X * e), sample(p + Vec3::Y * e) - sample(p - Vec3::Y * e), sample(p + Vec3::Z * e) - sample(p - Vec3::Z * e)) / (2.0 * e);
    let vertices: Vec<Vertex> = positions
        .iter()
        .map(|&p0| {
            let mut p = p0;
            for _ in 0..2 {
                let g = slope(p);
                let gl = g.length_squared();
                if gl > 1.0e-6 {
                    let d = sample(p);
                    let mv = g * (d / gl);
                    if mv.length() < step {
                        p -= mv;
                    }
                }
            }
            let nrm = slope(p).normalize_or(Vec3::Z);
            let a = nrm.abs();
            let uv = if a.z >= a.x && a.z >= a.y { [p.x / 3.0, p.y / 3.0] } else if a.x >= a.y { [p.y / 3.0, p.z / 3.0] } else { [p.x / 3.0, p.z / 3.0] };
            Vertex { pos: p.to_array(), normal: nrm.to_array(), uv }
        })
        .collect();
    // every triangle turned to face the way its corners' normals point (the quads' winding is easy to get backwards
    // on one axis, and a two-sided material then shades half the cells from behind: stripes along the grid)
    let mut indices = indices;
    for t in indices.chunks_mut(3) {
        let (a, b, c) = (vertices_pos(&vertices, t[0]), vertices_pos(&vertices, t[1]), vertices_pos(&vertices, t[2]));
        let face = (b - a).cross(c - a);
        let n: Vec3 = [t[0], t[1], t[2]].iter().map(|&i| Vec3::from(vertices[i as usize].normal)).sum();
        if face.dot(n) < 0.0 {
            t.swap(1, 2);
        }
    }
    MeshData { vertices, indices, ..MeshData::default() }
}

fn vertices_pos(v: &[Vertex], i: u32) -> Vec3 {
    Vec3::from(v[i as usize].pos)
}
