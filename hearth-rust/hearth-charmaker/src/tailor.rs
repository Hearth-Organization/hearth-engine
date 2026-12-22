//! Tailoring: garments cut and sewn on a body, then left to hang. A garment starts as a sheet round the body (a shell
//! a little way off the skin, or a tube round a limb), with cloth lengths of its own (cut roomier than the body:
//! that's what makes folds), and is settled by a cloth simulation with the body, the layers under it and itself in
//! the way. The folds are then part of the mesh, so they cost nothing in the game.
//!
//! Metres, Y up, facing +Z (as `human`).

use std::collections::{HashMap, HashSet};

use glam::{Vec2, Vec3, vec2, vec3};
use hearth_render::{MeshData, Vertex};

pub type Weights = ([u8; 4], [f32; 4]);

// ---------- the space round a body ----------

/// How far every place is from a solid (negative inside), on a grid.
#[derive(Clone)]
pub struct Field {
    pub low: Vec3,
    pub cell: f32,
    pub dims: [usize; 3],
    pub d: Vec<f32>,
    pub band: f32,
}

fn point_triangle(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> (Vec3, Vec3) {
    // the nearest point and its share of each corner (Ericson)
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return (a, Vec3::X);
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return (b, Vec3::Y);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return (a + ab * v, vec3(1.0 - v, v, 0.0));
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return (c, Vec3::Z);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return (a + ac * w, vec3(1.0 - w, 0.0, w));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return (b + (c - b) * w, vec3(0.0, 1.0 - w, w));
    }
    let den = 1.0 / (va + vb + vc);
    let (v, w) = (vb * den, vc * den);
    (a + ab * v + ac * w, vec3(1.0 - v - w, v, w))
}

fn cores() -> usize {
    std::thread::available_parallelism().map(|x| x.get()).unwrap_or(4)
}

impl Field {
    /// Round a closed surface; exact within `band` of it.
    pub fn new(points: &[Vec3], tris: &[[u32; 3]], cell: f32, band: f32, room: f32) -> Field {
        let used = || tris.iter().flatten().map(|&i| points[i as usize]);
        let low = used().fold(Vec3::MAX, Vec3::min) - room;
        let high = used().fold(Vec3::MIN, Vec3::max) + room;
        let size = ((high - low) / cell).ceil();
        let dims = [size.x as usize + 1, size.y as usize + 1, size.z as usize + 1];
        let mut f = Field { low, cell, dims, d: vec![band; dims[0] * dims[1] * dims[2]], band };
        f.splat(points, tris, band);
        // inside or out: count the surfaces crossed along x
        let (nx, ny, nz) = (dims[0], dims[1], dims[2]);
        let mut hits: Vec<Vec<f32>> = vec![Vec::new(); ny * nz];
        for t in tris {
            let [a, b, c] = t.map(|i| (points[i as usize] - low) / cell);
            // a hair off the grid, so a ray never runs exactly along an edge
            let off = vec2(0.000_37, 0.000_71);
            let (pa, pb, pc) = (vec2(a.y, a.z) + off, vec2(b.y, b.z) + off, vec2(c.y, c.z) + off);
            let area = (pb - pa).perp_dot(pc - pa);
            if area.abs() < 1e-12 {
                continue;
            }
            let (lo, hi) = (pa.min(pb).min(pc).ceil().max(Vec2::ZERO), pa.max(pb).max(pc).floor());
            for y in lo.x as usize..=(hi.x.max(0.0) as usize).min(ny - 1) {
                for z in lo.y as usize..=(hi.y.max(0.0) as usize).min(nz - 1) {
                    let p = vec2(y as f32, z as f32);
                    let (u, v, w) = ((pb - p).perp_dot(pc - p) / area, (pc - p).perp_dot(pa - p) / area, (pa - p).perp_dot(pb - p) / area);
                    if u >= 0.0 && v >= 0.0 && w >= 0.0 {
                        hits[z * ny + y].push(a.x * u + b.x * v + c.x * w);
                    }
                }
            }
        }
        for z in 0..nz {
            for y in 0..ny {
                let l = &mut hits[z * ny + y];
                l.sort_by(f32::total_cmp);
                for pair in l.chunks(2) {
                    if let [a, b] = pair {
                        for x in a.ceil().max(0.0) as usize..=(b.floor().max(0.0) as usize).min(nx - 1) {
                            let i = f.index(x, y, z);
                            f.d[i] = -f.d[i];
                        }
                    }
                }
            }
        }
        f
    }

    fn index(&self, x: usize, y: usize, z: usize) -> usize {
        (z * self.dims[1] + y) * self.dims[0] + x
    }

    fn place(&self, x: usize, y: usize, z: usize) -> Vec3 {
        self.low + vec3(x as f32, y as f32, z as f32) * self.cell
    }

    /// Lowers every place's distance to that of the nearest triangle (unsigned, within `band`).
    fn splat(&mut self, points: &[Vec3], tris: &[[u32; 3]], band: f32) {
        let [nx, ny, nz] = self.dims;
        let (low, cell) = (self.low, self.cell);
        let per = nz.div_ceil(cores());
        std::thread::scope(|s| {
            for (k, slab) in self.d.chunks_mut(per * nx * ny).enumerate() {
                s.spawn(move || {
                    let z0 = k * per;
                    let depth = slab.len() / (nx * ny);
                    for t in tris {
                        let [a, b, c] = t.map(|i| points[i as usize]);
                        let lo = (a.min(b).min(c) - band - low) / cell;
                        let hi = (a.max(b).max(c) + band - low) / cell;
                        let (zl, zh) = (lo.z.ceil().max(z0 as f32) as usize, hi.z.floor().min((z0 + depth) as f32 - 1.0));
                        if zh < zl as f32 {
                            continue;
                        }
                        for z in zl..=zh as usize {
                            for y in lo.y.ceil().max(0.0) as usize..=(hi.y.floor().max(0.0) as usize).min(ny - 1) {
                                for x in lo.x.ceil().max(0.0) as usize..=(hi.x.floor().max(0.0) as usize).min(nx - 1) {
                                    let p = low + vec3(x as f32, y as f32, z as f32) * cell;
                                    let e = &mut slab[((z - z0) * ny + y) * nx + x];
                                    let q = point_triangle(p, a, b, c).0;
                                    let d2 = q.distance_squared(p);
                                    if d2 < *e * *e {
                                        *e = d2.sqrt();
                                    }
                                }
                            }
                        }
                    }
                });
            }
        });
    }

    pub fn at(&self, p: Vec3) -> f32 {
        let q = ((p - self.low) / self.cell).max(Vec3::ZERO);
        let (x, y, z) = ((q.x as usize).min(self.dims[0] - 2), (q.y as usize).min(self.dims[1] - 2), (q.z as usize).min(self.dims[2] - 2));
        let f = (q - vec3(x as f32, y as f32, z as f32)).min(Vec3::ONE);
        let i = self.index(x, y, z);
        let (sx, sy, sz) = (1, self.dims[0], self.dims[0] * self.dims[1]);
        let d = &self.d;
        let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let low = l(l(d[i], d[i + sx], f.x), l(d[i + sy], d[i + sy + sx], f.x), f.y);
        let j = i + sz;
        let high = l(l(d[j], d[j + sx], f.x), l(d[j + sy], d[j + sy + sx], f.x), f.y);
        l(low, high, f.z)
    }

    /// The way out from the solid.
    pub fn out(&self, p: Vec3) -> Vec3 {
        let e = self.cell * 0.75;
        vec3(self.at(p + Vec3::X * e) - self.at(p - Vec3::X * e), self.at(p + Vec3::Y * e) - self.at(p - Vec3::Y * e), self.at(p + Vec3::Z * e) - self.at(p - Vec3::Z * e)).normalize_or(Vec3::Y)
    }

    /// Onto the surface `off` metres from the solid.
    pub fn onto(&self, mut p: Vec3, off: f32) -> Vec3 {
        for _ in 0..6 {
            let d = self.at(p) - off;
            if d.abs() < 1e-5 {
                break;
            }
            p -= self.out(p) * d;
        }
        p
    }

    /// Along a line from `from` toward `way`: the last place it leaves the solid's `off` surface, within `reach`.
    pub fn leave(&self, from: Vec3, way: Vec3, reach: f32, off: f32) -> Vec3 {
        let steps = (reach / (self.cell * 0.5)) as usize;
        let mut last = from;
        for k in 0..=steps {
            let p = from + way * (reach * k as f32 / steps as f32);
            if self.at(p) < off {
                last = p;
            }
        }
        let (mut a, mut b) = (last, last + way * self.cell * 0.5);
        for _ in 0..14 {
            let m = (a + b) * 0.5;
            if self.at(m) < off { a = m } else { b = m }
        }
        (a + b) * 0.5
    }

    /// Adds a finished layer (a sheet `thick` metres either side) to what the next layer lies on; gaps it closes off
    /// from outside count as solid.
    pub fn wear(&mut self, points: &[Vec3], tris: &[[u32; 3]], thick: f32) {
        let mut s = Field { d: vec![self.band; self.d.len()], ..self.clone() };
        s.splat(points, tris, (thick + self.cell * 3.0).min(self.band));
        for (a, b) in self.d.iter_mut().zip(&s.d) {
            *a = a.min(b - thick);
        }
        self.close();
    }

    /// Places that can't be reached from outside become solid.
    fn close(&mut self) {
        let [nx, ny, nz] = self.dims;
        let mut open = vec![false; self.d.len()];
        let mut queue = vec![0usize];
        open[0] = true;
        let gap = self.cell * 0.25;
        while let Some(i) = queue.pop() {
            let (x, y, z) = (i % nx, i / nx % ny, i / nx / ny);
            let mut go = |j: usize| {
                if !open[j] && self.d[j] > gap {
                    open[j] = true;
                    queue.push(j);
                }
            };
            if x > 0 { go(i - 1) }
            if x + 1 < nx { go(i + 1) }
            if y > 0 { go(i - nx) }
            if y + 1 < ny { go(i + nx) }
            if z > 0 { go(i - nx * ny) }
            if z + 1 < nz { go(i + nx * ny) }
        }
        // how deep each shut place is: spread in from the open ones
        let mut depth: Vec<f32> = open.iter().zip(&self.d).map(|(o, d)| if *o { -*d } else { self.band }).collect();
        let c = self.cell;
        for _ in 0..2 {
            for i in 0..depth.len() {
                let (x, y, z) = (i % nx, i / nx % ny, i / nx / ny);
                let mut b = depth[i];
                if x > 0 { b = b.min(depth[i - 1] + c) }
                if y > 0 { b = b.min(depth[i - nx] + c) }
                if z > 0 { b = b.min(depth[i - nx * ny] + c) }
                depth[i] = b;
            }
            for i in (0..depth.len()).rev() {
                let (x, y, z) = (i % nx, i / nx % ny, i / nx / ny);
                let mut b = depth[i];
                if x + 1 < nx { b = b.min(depth[i + 1] + c) }
                if y + 1 < ny { b = b.min(depth[i + nx] + c) }
                if z + 1 < nz { b = b.min(depth[i + nx * ny] + c) }
                depth[i] = b;
            }
        }
        for i in 0..self.d.len() {
            if !open[i] && self.d[i] > -gap {
                self.d[i] = -depth[i].clamp(0.0, self.band);
            }
        }
    }

    /// Only the part of the solid where `side` is below zero (metres, about).
    pub fn cut(&self, side: impl Fn(Vec3) -> f32) -> Field {
        let mut f = self.clone();
        let [nx, ny, _] = self.dims;
        for (i, d) in f.d.iter_mut().enumerate() {
            *d = d.max(side(self.place(i % nx, i / nx % ny, i / nx / ny)));
        }
        f
    }

    /// More of the solid: wherever `side` is below zero (metres, about).
    pub fn fill(&mut self, side: impl Fn(Vec3) -> f32) {
        let [nx, ny, _] = self.dims;
        for i in 0..self.d.len() {
            self.d[i] = self.d[i].min(side(self.place(i % nx, i / nx % ny, i / nx / ny)));
        }
    }

    /// Another solid added to this one.
    pub fn add(&mut self, o: &Field) {
        let [nx, ny, _] = self.dims;
        for i in 0..self.d.len() {
            let p = self.low + vec3((i % nx) as f32, (i / nx % ny) as f32, (i / nx / ny) as f32) * self.cell;
            let q = (p - o.low) / o.cell;
            if q.min_element() > 0.0 && q.x < o.dims[0] as f32 - 1.0 && q.y < o.dims[1] as f32 - 1.0 && q.z < o.dims[2] as f32 - 1.0 {
                self.d[i] = self.d[i].min(o.at(p));
            }
        }
    }

    /// Hollows filled and small bumps smoothed (cloth spans them): blurred `times` times.
    pub fn eased(&self, times: usize) -> Field {
        let mut f = self.clone();
        let [nx, ny, nz] = self.dims;
        for _ in 0..times {
            for (step, len) in [(1, nx), (nx, ny), (nx * ny, nz)] {
                let old = f.d.clone();
                for (i, v) in f.d.iter_mut().enumerate() {
                    let k = i / step % len;
                    let a = if k > 0 { old[i - step] } else { old[i] };
                    let b = if k + 1 < len { old[i + step] } else { old[i] };
                    *v = (a + 2.0 * old[i] + b) * 0.25;
                }
            }
        }
        f
    }

    /// The surface `off` metres out, where `keep` is above zero, cut cleanly along `keep` = 0 (`keep` should grow
    /// about a metre a metre near there). Even triangles about a grid cell across.
    pub fn shell(&self, off: f32, keep: impl Fn(Vec3) -> f32) -> Sheet {
        let [nx, ny, nz] = self.dims;
        let mut ids: HashMap<usize, u32> = HashMap::new();
        let mut points: Vec<Vec3> = Vec::new();
        let val = |x: usize, y: usize, z: usize| self.d[self.index(x, y, z)] - off;
        for z in 0..nz - 1 {
            for y in 0..ny - 1 {
                for x in 0..nx - 1 {
                    let v: [f32; 8] = std::array::from_fn(|k| val(x + (k & 1), y + (k >> 1 & 1), z + (k >> 2)));
                    let inside = v.iter().filter(|a| **a < 0.0).count();
                    if inside == 0 || inside == 8 {
                        continue;
                    }
                    let (mut sum, mut n) = (Vec3::ZERO, 0.0);
                    for a in 0..8usize {
                        for bit in [1usize, 2, 4] {
                            let b = a | bit;
                            if a & bit == 0 && (v[a] < 0.0) != (v[b] < 0.0) {
                                let t = v[a] / (v[a] - v[b]);
                                let c = |k: usize| vec3((k & 1) as f32, (k >> 1 & 1) as f32, (k >> 2) as f32);
                                sum += c(a).lerp(c(b), t);
                                n += 1.0;
                            }
                        }
                    }
                    let p = self.place(x, y, z) + sum / n * self.cell;
                    if keep(p) < -self.cell * 3.0 {
                        continue;
                    }
                    ids.insert(self.index(x, y, z), points.len() as u32);
                    points.push(p);
                }
            }
        }
        let mut faces: Vec<[u32; 4]> = Vec::new();
        for z in 1..nz - 1 {
            for y in 1..ny - 1 {
                for x in 1..nx - 1 {
                    let here = val(x, y, z) < 0.0;
                    for (axis, (sa, sb)) in [((1, 0, 0), (nx, nx * ny)), ((0, 1, 0), (nx * ny, 1)), ((0, 0, 1), (1, nx))] {
                        let there = val(x + axis.0, y + axis.1, z + axis.2) < 0.0;
                        if here == there {
                            continue;
                        }
                        let i = self.index(x, y, z);
                        let q = [i, i - sa, i - sa - sb, i - sb].map(|k| ids.get(&k).copied());
                        if let [Some(a), Some(b), Some(c), Some(d)] = q {
                            faces.push(if here { [a, b, c, d] } else { [d, c, b, a] });
                        }
                    }
                }
            }
        }
        let mid = |f: &[u32; 4], p: &[Vec3]| f.iter().map(|&i| p[i as usize]).sum::<Vec3>() * 0.25;
        faces.retain(|f| keep(mid(f, &points)) > 0.0);
        let mut s = Sheet::from_quads(points, &faces);
        // the cut edge onto the line, then evened out along the surface
        let rim = s.rim_points();
        let slope = |p: Vec3| {
            let e = 0.002;
            vec3(keep(p + Vec3::X * e) - keep(p - Vec3::X * e), keep(p + Vec3::Y * e) - keep(p - Vec3::Y * e), keep(p + Vec3::Z * e) - keep(p - Vec3::Z * e)) / (2.0 * e)
        };
        let to_line = |mut p: Vec3| {
            for _ in 0..4 {
                let g = slope(p);
                let n = self.out(p);
                let g = g - n * g.dot(n);
                let l = g.length_squared();
                if l < 1e-4 {
                    break;
                }
                p -= g * (keep(p) / l).clamp(-self.cell, self.cell);
                p = self.onto(p, off);
            }
            p
        };
        for &i in &rim {
            s.points[i as usize] = to_line(s.points[i as usize]);
        }
        let near = s.neighbours();
        let on_rim: HashSet<u32> = rim.iter().copied().collect();
        for _ in 0..14 {
            let old = s.points.clone();
            for (i, l) in near.iter().enumerate() {
                let edge = on_rim.contains(&(i as u32));
                let (mut sum, mut n) = (Vec3::ZERO, 0.0);
                for &j in l {
                    if !edge || on_rim.contains(&j) {
                        sum += old[j as usize];
                        n += 1.0;
                    }
                }
                if n < 2.0 {
                    continue;
                }
                let p = old[i].lerp(sum / n, 0.5);
                s.points[i] = if edge { to_line(p) } else { self.onto(p, off) };
            }
        }
        s
    }
}

// ---------- sheets of cloth ----------

/// A piece of cloth: its shape now, and its place on the bolt (`flat`, metres: which way its threads run).
#[derive(Clone, Default)]
pub struct Sheet {
    pub points: Vec<Vec3>,
    pub tris: Vec<[u32; 3]>,
    pub flat: Vec<Vec2>,
}

impl Sheet {
    pub fn from_quads(points: Vec<Vec3>, quads: &[[u32; 4]]) -> Sheet {
        let mut map = vec![u32::MAX; points.len()];
        let mut s = Sheet::default();
        let mut id = |i: u32, s: &mut Sheet| {
            if map[i as usize] == u32::MAX {
                map[i as usize] = s.points.len() as u32;
                s.points.push(points[i as usize]);
            }
            map[i as usize]
        };
        for (k, q) in quads.iter().enumerate() {
            let [a, b, c, d] = q.map(|i| id(i, &mut s));
            let (p, r) = (points[q[0] as usize].distance(points[q[2] as usize]), points[q[1] as usize].distance(points[q[3] as usize]));
            // the shorter way across (every other way when they're the same, so the cloth has no grain of its own)
            if p < r * 0.98 || (p < r * 1.02 && k % 2 == 0) {
                s.tris.push([a, b, c]);
                s.tris.push([a, c, d]);
            } else {
                s.tris.push([a, b, d]);
                s.tris.push([b, c, d]);
            }
        }
        s.flat = vec![Vec2::ZERO; s.points.len()];
        s
    }

    /// A grid of cloth: `at(i, j)` places each point, `flat(i, j)` where it was on the bolt; `round` joins the last
    /// column to the first.
    pub fn grid(cols: usize, rows: usize, round: bool, at: impl Fn(usize, usize) -> Vec3, flat: impl Fn(usize, usize) -> Vec2) -> Sheet {
        let mut s = Sheet::default();
        for j in 0..rows {
            for i in 0..cols {
                s.points.push(at(i, j));
                s.flat.push(flat(i, j));
            }
        }
        let across = if round { cols } else { cols - 1 };
        for j in 0..rows - 1 {
            for i in 0..across {
                let n = (i + 1) % cols;
                let [a, b, c, d] = [j * cols + i, j * cols + n, (j + 1) * cols + n, (j + 1) * cols + i].map(|x| x as u32);
                if (i + j) % 2 == 0 {
                    s.tris.extend([[a, d, c], [a, c, b]]);
                } else {
                    s.tris.extend([[a, d, b], [d, c, b]]);
                }
            }
        }
        s
    }

    pub fn edges(&self) -> HashMap<(u32, u32), [u32; 2]> {
        // each edge and the corners across from it (u32::MAX: an open side)
        let mut e: HashMap<(u32, u32), [u32; 2]> = HashMap::with_capacity(self.tris.len() * 2);
        for t in &self.tris {
            for k in 0..3 {
                let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
                let s = e.entry((a.min(b), a.max(b))).or_insert([u32::MAX; 2]);
                if s[0] == u32::MAX { s[0] = c } else { s[1] = c }
            }
        }
        e
    }

    pub fn neighbours(&self) -> Vec<Vec<u32>> {
        let mut n = vec![Vec::new(); self.points.len()];
        for (a, b) in self.edges().into_keys() {
            n[a as usize].push(b);
            n[b as usize].push(a);
        }
        n
    }

    pub fn rim_points(&self) -> Vec<u32> {
        let mut r: Vec<u32> = self.edges().into_iter().filter(|(_, o)| o[1] == u32::MAX).flat_map(|((a, b), _)| [a, b]).collect();
        r.sort_unstable();
        r.dedup();
        r
    }

    /// The open edges as runs of points, each going round with the cloth on its left; longest first.
    pub fn rims(&self) -> Vec<Vec<u32>> {
        let mut next: HashMap<u32, u32> = HashMap::new();
        let all = self.edges();
        for t in &self.tris {
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                if all[&(a.min(b), a.max(b))][1] == u32::MAX {
                    next.insert(a, b);
                }
            }
        }
        let mut out = Vec::new();
        let mut starts: Vec<u32> = next.keys().copied().collect();
        starts.sort_unstable();
        for s in starts {
            if !next.contains_key(&s) {
                continue;
            }
            let mut run = vec![s];
            let mut at = s;
            while let Some(n) = next.remove(&at) {
                at = n;
                if at == s {
                    break;
                }
                run.push(at);
            }
            out.push(run);
        }
        out.sort_by_key(|r| std::cmp::Reverse(r.len()));
        out
    }

    pub fn normals(&self) -> Vec<Vec3> {
        let mut n = vec![Vec3::ZERO; self.points.len()];
        for t in &self.tris {
            let [a, b, c] = t.map(|i| self.points[i as usize]);
            let m = (b - a).cross(c - a);
            for &i in t {
                n[i as usize] += m;
            }
        }
        n.into_iter().map(|x| x.normalize_or(Vec3::Y)).collect()
    }

    /// Four times the triangles, rounded (Loop); open edges stay smooth curves.
    pub fn finer(&self) -> Sheet {
        let e = self.edges();
        let mut keys: Vec<_> = e.keys().copied().collect();
        keys.sort_unstable();
        let mut mid: HashMap<(u32, u32), u32> = HashMap::with_capacity(keys.len());
        let n = self.points.len();
        let mut s = Sheet { points: vec![Vec3::ZERO; n], tris: Vec::with_capacity(self.tris.len() * 4), flat: self.flat.clone() };
        let mut near: Vec<(Vec3, f32, Vec3, f32)> = vec![(Vec3::ZERO, 0.0, Vec3::ZERO, 0.0); n];
        let mut lay = vec![(Vec2::ZERO, Vec2::ZERO); n];
        for k in keys {
            let o = e[&k];
            let (a, b) = (self.points[k.0 as usize], self.points[k.1 as usize]);
            let open = o[1] == u32::MAX;
            mid.insert(k, s.points.len() as u32);
            s.points.push(if open { (a + b) * 0.5 } else { (a + b) * 0.375 + (self.points[o[0] as usize] + self.points[o[1] as usize]) * 0.125 });
            let (fa, fb) = (self.flat[k.0 as usize], self.flat[k.1 as usize]);
            // (the weave is rounded the same way as the shape, or silk's shine would show every triangle)
            s.flat.push(if open { (fa + fb) * 0.5 } else { (fa + fb) * 0.375 + (self.flat[o[0] as usize] + self.flat[o[1] as usize]) * 0.125 });
            for (v, w) in [(k.0, fb), (k.1, fa)] {
                let r = &mut lay[v as usize];
                r.0 += w;
                if open {
                    r.1 += w;
                }
            }
            for (v, w) in [(k.0, b), (k.1, a)] {
                let r = &mut near[v as usize];
                r.0 += w;
                r.1 += 1.0;
                if open {
                    r.2 += w;
                    r.3 += 1.0;
                }
            }
        }
        for (i, r) in near.iter().enumerate() {
            let (p, f, l) = (self.points[i], self.flat[i], lay[i]);
            if r.3 >= 2.0 {
                s.points[i] = p * 0.75 + r.2 / r.3 * 0.25;
                s.flat[i] = f * 0.75 + l.1 / r.3 * 0.25;
            } else if r.1 >= 3.0 {
                let b = if r.1 == 3.0 { 3.0 / 16.0 } else { 3.0 / (8.0 * r.1) };
                s.points[i] = p * (1.0 - r.1 * b) + r.0 * b;
                s.flat[i] = f * (1.0 - r.1 * b) + l.0 * b;
            } else {
                s.points[i] = p;
            }
        }
        for t in &self.tris {
            let m = |a: u32, b: u32| mid[&(a.min(b), a.max(b))];
            let (x, y, z) = (m(t[0], t[1]), m(t[1], t[2]), m(t[2], t[0]));
            s.tris.extend([[t[0], x, z], [x, t[1], y], [z, y, t[2]], [x, y, z]]);
        }
        s
    }

    /// Rounds off small lumps (`amount` 0..1, a few times), keeping its size.
    pub fn soften(&mut self, amount: f32, times: usize) {
        let near = self.neighbours();
        let rim: HashSet<u32> = self.rim_points().into_iter().collect();
        for k in 0..times * 2 {
            let a = if k % 2 == 0 { amount } else { -amount * 1.03 };
            let old = self.points.clone();
            for (i, l) in near.iter().enumerate() {
                let edge = rim.contains(&(i as u32));
                let (mut sum, mut n) = (Vec3::ZERO, 0.0);
                for &j in l {
                    if !edge || rim.contains(&j) {
                        sum += old[j as usize];
                        n += 1.0;
                    }
                }
                if n > 1.0 {
                    self.points[i] = old[i] + (sum / n - old[i]) * a;
                }
            }
        }
    }

    /// Lifted wherever it's closer than `gap` metres to what's under it.
    pub fn clear(&mut self, under: &Field, gap: f32) {
        for p in &mut self.points {
            for _ in 0..3 {
                let d = under.at(*p);
                if d < gap {
                    *p += under.out(*p) * (gap - d);
                }
            }
        }
    }

    /// Held `off(p)` metres from what's under it, where `hold(p)` (0..1) says so: a tight fit.
    pub fn fit(&mut self, under: &Field, off: f32, hold: impl Fn(Vec3) -> f32) {
        for p in &mut self.points {
            let w = hold(*p);
            if w > 0.0 {
                for _ in 0..3 {
                    *p += under.out(*p) * (off - under.at(*p)) * w;
                }
            }
        }
    }

    /// Lifted clear of what's under it like stiff leather: a lump pushes out a wide soft swell, not its own shape.
    pub fn clear_soft(&mut self, under: &Field, gap: f32, wide: usize) {
        let near = self.neighbours();
        for _ in 0..3 {
            let mut need: Vec<f32> = self.points.iter().map(|p| (gap - under.at(*p)).max(0.0)).collect();
            for _ in 0..wide {
                let old = need.clone();
                for (i, l) in near.iter().enumerate() {
                    let most = l.iter().map(|&j| old[j as usize]).fold(old[i], f32::max);
                    let mean = l.iter().map(|&j| old[j as usize]).sum::<f32>() / l.len().max(1) as f32;
                    need[i] = (most * 0.55 + mean * 0.45).max(old[i] * 0.98);
                }
            }
            for _ in 0..wide {
                let old = need.clone();
                for (i, l) in near.iter().enumerate() {
                    need[i] = old[i] * 0.5 + 0.5 * l.iter().map(|&j| old[j as usize]).sum::<f32>() / l.len().max(1) as f32;
                }
            }
            for (p, d) in self.points.iter_mut().zip(&need) {
                *p += under.out(*p) * *d;
            }
        }
    }

    /// Evens out which way the weave runs from triangle to triangle (silk shows the smallest kink in it).
    pub fn ease_weave(&mut self, times: usize) {
        let near = self.neighbours();
        let rim: HashSet<u32> = self.rim_points().into_iter().collect();
        for _ in 0..times {
            // how far each point's weave is from what its neighbours' and the shape would make it, spread out
            let old = self.flat.clone();
            let off: Vec<Vec2> = near
                .iter()
                .enumerate()
                .map(|(i, l)| if rim.contains(&(i as u32)) || l.is_empty() { Vec2::ZERO } else { l.iter().map(|&j| old[j as usize]).sum::<Vec2>() / l.len() as f32 - old[i] })
                .collect();
            for (f, o) in self.flat.iter_mut().zip(&off) {
                *f += *o * 0.5;
            }
        }
    }

    /// Lays the sheet flat, keeping every length as near as it can (so the weave isn't stretched): from `flat` as a
    /// first guess. `rest` is the shape the lengths are taken from.
    pub fn lay_flat(&mut self, rest: &[Vec3], passes: usize) {
        let mut l: Vec<(u32, u32, f32)> = self.edges().into_keys().map(|(a, b)| (a, b, rest[a as usize].distance(rest[b as usize]))).collect();
        l.sort_by_key(|x| (x.0, x.1));
        for k in 0..passes {
            let run = |&(a, b, r): &(u32, u32, f32), f: &mut Vec<Vec2>| {
                let d = f[b as usize] - f[a as usize];
                let len = d.length().max(1e-9);
                let m = d * (0.5 * (len - r) / len);
                f[a as usize] += m;
                f[b as usize] -= m;
            };
            if k % 2 == 0 { l.iter().for_each(|e| run(e, &mut self.flat)) } else { l.iter().rev().for_each(|e| run(e, &mut self.flat)) }
        }
    }

    /// How far each point is from the nearest open edge, along the cloth (metres).
    pub fn from_rim(&self, rim: &[u32], reach: f32) -> Vec<f32> {
        let near = self.neighbours();
        let mut d = vec![reach; self.points.len()];
        let mut heap = std::collections::BinaryHeap::new();
        let key = |x: f32| std::cmp::Reverse((x * 1e7) as u64);
        for &r in rim {
            d[r as usize] = 0.0;
            heap.push((key(0.0), r));
        }
        while let Some((k, i)) = heap.pop() {
            let here = d[i as usize];
            if key(here) != k {
                continue;
            }
            for &j in &near[i as usize] {
                let q = here + self.points[i as usize].distance(self.points[j as usize]);
                if q < d[j as usize] {
                    d[j as usize] = q;
                    heap.push((key(q), j));
                }
            }
        }
        d
    }

    /// Cut in two along `side` = 0 (points close to the line moved onto it), each half laid flat from `first`: where
    /// a tailor would put a seam, so the weave runs true on both sides of it.
    pub fn seamed(&self, side: impl Fn(Vec3) -> f32, first: impl Fn(Vec3, bool) -> Vec2, passes: usize) -> Sheet {
        let mut s = self.clone();
        let near = s.neighbours();
        let mut v: Vec<f32> = s.points.iter().map(|p| side(*p)).collect();
        for i in 0..s.points.len() {
            // the nearest crossing on this point's edges
            let cross = near[i].iter().filter(|&&j| v[i] * v[j as usize] < 0.0).map(|&j| (v[i] / (v[i] - v[j as usize]), j)).min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((t, j)) = cross.filter(|c| c.0 < 0.5) {
                s.points[i] = s.points[i].lerp(s.points[j as usize], t);
                v[i] = 0.0;
            }
        }
        let mut out = Sheet::default();
        for half in [false, true] {
            let mut map: HashMap<u32, u32> = HashMap::new();
            let mut part = Sheet::default();
            for t in &s.tris {
                let m: f32 = t.iter().map(|&i| v[i as usize]).sum();
                if (m > 0.0) != half {
                    continue;
                }
                let t = t.map(|i| {
                    *map.entry(i).or_insert_with(|| {
                        part.points.push(s.points[i as usize]);
                        part.flat.push(first(s.points[i as usize], half));
                        part.points.len() as u32 - 1
                    })
                });
                part.tris.push(t);
            }
            let rest = part.points.clone();
            part.lay_flat(&rest, passes);
            out.join(&part);
        }
        out
    }

    /// The facing at each point, shared between points that lie together (across a seam).
    pub fn shared_normals(&self) -> Vec<Vec3> {
        let n = self.normals();
        let key = |p: Vec3| ((p.x * 2e4).round() as i32, (p.y * 2e4).round() as i32, (p.z * 2e4).round() as i32);
        let mut sum: HashMap<(i32, i32, i32), Vec3> = HashMap::new();
        for (p, n) in self.points.iter().zip(&n) {
            *sum.entry(key(*p)).or_default() += *n;
        }
        self.points.iter().zip(&n).map(|(p, n)| sum[&key(*p)].normalize_or(*n)).collect()
    }

    /// Open edges that nearly meet (sewn ones, after hanging) brought exactly together.
    pub fn weld(&mut self, reach: f32) {
        let rim = self.rim_points();
        let near = self.neighbours();
        let old = self.points.clone();
        let cell = |p: Vec3| ((p.x / reach).floor() as i32, (p.y / reach).floor() as i32, (p.z / reach).floor() as i32);
        let mut grid: HashMap<(i32, i32, i32), Vec<u32>> = HashMap::new();
        for &i in &rim {
            grid.entry(cell(old[i as usize])).or_default().push(i);
        }
        for &i in &rim {
            let p = old[i as usize];
            let c = cell(p);
            let mut best: Option<(f32, u32)> = None;
            for x in -1..=1 {
                for y in -1..=1 {
                    for z in -1..=1 {
                        for &j in grid.get(&(c.0 + x, c.1 + y, c.2 + z)).into_iter().flatten() {
                            let d = old[j as usize].distance(p);
                            if j != i && d < reach && !near[i as usize].contains(&j) && best.is_none_or(|b| d < b.0) {
                                best = Some((d, j));
                            }
                        }
                    }
                }
            }
            if let Some((_, j)) = best {
                self.points[i as usize] = (p + old[j as usize]) * 0.5;
            }
        }
    }

    /// A sheet with two sides `t` metres apart and a rounded edge between them (leather, felt, a turned hem).
    pub fn thick(&self, t: f32) -> Sheet {
        let n = self.shared_normals();
        let count = self.points.len() as u32;
        // edges lying on another edge are seams, not open
        let key = |p: Vec3| ((p.x * 2e4).round() as i32, (p.y * 2e4).round() as i32, (p.z * 2e4).round() as i32);
        let mut twins: HashMap<(i32, i32, i32), u32> = HashMap::new();
        for p in &self.points {
            *twins.entry(key(*p)).or_default() += 1;
        }
        let twin = |i: u32| twins[&key(self.points[i as usize])] > 1;
        let mut s = self.clone();
        let inner = Sheet { points: self.points.iter().zip(&n).map(|(p, n)| *p - *n * t).collect(), tris: self.tris.iter().map(|t| [t[0], t[2], t[1]]).collect(), flat: self.flat.clone() };
        s.join(&inner);
        for r in self.rims() {
            let m = r.len();
            if m < 3 {
                continue;
            }
            let base = s.points.len() as u32;
            for k in 0..m {
                let i = r[k] as usize;
                let run = self.points[r[(k + 1) % m] as usize] - self.points[r[(k + m - 1) % m] as usize];
                let out = run.cross(n[i]).normalize_or(Vec3::ZERO);
                for (deep, push) in [(0.15, 0.32), (0.5, 0.5), (0.85, 0.32)] {
                    s.points.push(self.points[i] - n[i] * t * deep + out * t * push);
                    s.flat.push(self.flat[i]);
                }
            }
            for k in 0..m {
                let q = (k + 1) % m;
                if twin(r[k]) && twin(r[q]) {
                    continue;
                }
                let a = [r[k], base + k as u32 * 3, base + k as u32 * 3 + 1, base + k as u32 * 3 + 2, r[k] + count];
                let b = [r[q], base + q as u32 * 3, base + q as u32 * 3 + 1, base + q as u32 * 3 + 2, r[q] + count];
                for l in 0..4 {
                    s.tris.extend([[a[l], a[l + 1], b[l + 1]], [a[l], b[l + 1], b[l]]]);
                }
            }
        }
        s
    }

    /// Ready to draw: the pictures repeat every `tile` metres of cloth.
    pub fn mesh(&self, tile: Vec2) -> MeshData {
        let n = self.shared_normals();
        MeshData {
            vertices: (0..self.points.len()).map(|i| Vertex { pos: self.points[i].into(), normal: n[i].into(), uv: (self.flat[i] / tile).into() }).collect(),
            indices: self.tris.iter().flatten().copied().collect(),
            ..MeshData::default()
        }
    }

    /// The inside of the cloth: the same sheet `thick` metres in, facing the other way.
    pub fn lining(&self, thick: f32) -> Sheet {
        let n = self.normals();
        Sheet { points: self.points.iter().zip(&n).map(|(p, n)| *p - *n * thick).collect(), tris: self.tris.iter().map(|t| [t[0], t[2], t[1]]).collect(), flat: self.flat.clone() }
    }

    /// Points that lie together made one (its seams closed), for finding its real edges.
    pub fn joined(&self) -> Sheet {
        let key = |p: Vec3| ((p.x * 2e4).round() as i32, (p.y * 2e4).round() as i32, (p.z * 2e4).round() as i32);
        let mut ids: HashMap<(i32, i32, i32), u32> = HashMap::new();
        let mut s = Sheet::default();
        let map: Vec<u32> = self
            .points
            .iter()
            .zip(&self.flat)
            .map(|(p, f)| {
                *ids.entry(key(*p)).or_insert_with(|| {
                    s.points.push(*p);
                    s.flat.push(*f);
                    s.points.len() as u32 - 1
                })
            })
            .collect();
        s.tris = self.tris.iter().map(|t| t.map(|i| map[i as usize])).filter(|t| t[0] != t[1] && t[1] != t[2] && t[2] != t[0]).collect();
        s
    }

    /// Its outside made its inside.
    pub fn flip(mut self) -> Sheet {
        self.tris.iter_mut().for_each(|t| t.swap(1, 2));
        self
    }

    pub fn join(&mut self, o: &Sheet) {
        let base = self.points.len() as u32;
        self.points.extend(&o.points);
        self.flat.extend(&o.flat);
        self.tris.extend(o.tris.iter().map(|t| t.map(|i| i + base)));
    }
}

// ---------- letting it hang ----------

/// How a cloth behaves.
#[derive(Clone, Copy, Debug)]
pub struct Drape {
    /// Resistance to folding (0 silk .. 1 thick leather).
    pub stiff: f32,
    /// How much it gives along its threads (0 none; 0.05 a knit).
    pub give: f32,
    pub friction: f32,
    /// Its distance from what it lies on (half its thickness and the air under it).
    pub gap: f32,
    /// Folds kept this far apart from each other (0: not checked).
    pub own_gap: f32,
}

impl Default for Drape {
    fn default() -> Drape {
        Drape { stiff: 0.15, give: 0.0, friction: 0.35, gap: 0.0015, own_gap: 0.003 }
    }
}

/// A sheet being simulated.
pub struct Hang {
    pub sheet: Sheet,
    before: Vec<Vec3>,
    /// 0 held still, 1 free.
    pub free: Vec<f32>,
    links: Vec<(u32, u32, f32)>,
    /// Each fold line: its two ends, the corners either side, and where the corners' line crosses it when flat.
    bends: Vec<([u32; 4], f32, f32)>,
    /// Points sewn together (they pull to each other until they meet).
    pub sewn: Vec<(u32, u32)>,
    /// How far apart sewn points stay (one layer lying on another).
    pub sewn_gap: f32,
    /// Points drawn to a place, and how strongly (0..1 a step).
    pub drawn: Vec<(u32, Vec3, f32)>,
    pub drape: Drape,
    pub gravity: Vec3,
    pairs: Vec<(u32, u32)>,
    apart: HashSet<(u32, u32)>,
}

impl Hang {
    /// `length(a, b, now)` gives how long the cloth is between two neighbours (points a and b, `now` apart).
    pub fn new(sheet: Sheet, drape: Drape, length: impl Fn(u32, u32, f32) -> f32) -> Hang {
        let e = sheet.edges();
        let mut keys: Vec<_> = e.keys().copied().collect();
        keys.sort_unstable();
        let dist = |a: u32, b: u32| sheet.points[a as usize].distance(sheet.points[b as usize]);
        let links = keys.iter().map(|&(a, b)| (a, b, length(a, b, dist(a, b)))).collect();
        let bends = keys
            .iter()
            .filter(|k| e[k][1] != u32::MAX)
            .map(|&(a, b)| {
                let [c, d] = e[&(a, b)];
                // the two triangles opened out flat: a at 0, b along x, c above, d below
                let l = |p: u32, q: u32| length(p, q, dist(p, q)).max(1e-6);
                let ab = l(a, b);
                let place = |p: u32| {
                    let (x, y) = (l(a, p), l(b, p));
                    let u = (x * x - y * y + ab * ab) / (2.0 * ab);
                    (u, (x * x - u * u).max(1e-12).sqrt())
                };
                let ((cx, cy), (dx, dy)) = (place(c), place(d));
                let u = cy / (cy + dy);
                let t = (cx + (dx - cx) * u) / ab;
                ([a, b, c, d], t.clamp(-0.5, 1.5), u)
            })
            .collect();
        // near neighbours on the cloth never count as touching
        let near = sheet.neighbours();
        let mut apart = HashSet::new();
        if drape.own_gap > 0.0 {
            for (i, l) in near.iter().enumerate() {
                for &j in l {
                    apart.insert((i as u32, j));
                    for &k in &near[j as usize] {
                        apart.insert((i as u32, k));
                    }
                }
            }
        }
        Hang { before: sheet.points.clone(), free: vec![1.0; sheet.points.len()], links, bends, sewn: Vec::new(), sewn_gap: 0.0, drawn: Vec::new(), drape, gravity: vec3(0.0, -9.81, 0.0), pairs: Vec::new(), apart, sheet }
    }

    fn find_pairs(&mut self) {
        self.pairs.clear();
        let g = self.drape.own_gap;
        if g <= 0.0 {
            return;
        }
        let reach = g * 1.6;
        let cell = |p: Vec3| ((p.x / reach).floor() as i32, (p.y / reach).floor() as i32, (p.z / reach).floor() as i32);
        let mut grid: HashMap<(i32, i32, i32), Vec<u32>> = HashMap::with_capacity(self.sheet.points.len());
        for (i, p) in self.sheet.points.iter().enumerate() {
            grid.entry(cell(*p)).or_default().push(i as u32);
        }
        for (i, p) in self.sheet.points.iter().enumerate() {
            let c = cell(*p);
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        for &j in grid.get(&(c.0 + dx, c.1 + dy, c.2 + dz)).into_iter().flatten() {
                            if j as usize > i && self.sheet.points[j as usize].distance_squared(*p) < reach * reach && !self.apart.contains(&(i as u32, j)) {
                                self.pairs.push((i as u32, j));
                            }
                        }
                    }
                }
            }
        }
    }

    /// Moves on by `time` seconds in steps of 1/60, `small` smaller ones in each.
    pub fn run(&mut self, solid: &Field, time: f32, small: usize, slow: f32) {
        for &(a, b) in &self.sewn {
            self.apart.insert((a.min(b), a.max(b)));
        }
        let frames = (time * 60.0).round() as usize;
        let dt = 1.0 / 60.0 / small as f32;
        // stiffness as give per force (XPBD): folding resistance grows steeply with `stiff`
        let s = self.drape.stiff.clamp(0.0, 1.0);
        let bend = 0.002 + 0.9 * s * s;
        let give = self.drape.give;
        let keep = 1.0 - slow.clamp(0.0, 1.0) / small as f32;
        for f in 0..frames {
            if f % 2 == 0 {
                self.find_pairs();
            }
            for k in 0..small {
                let p = &mut self.sheet.points;
                for i in 0..p.len() {
                    if self.free[i] <= 0.0 {
                        self.before[i] = p[i];
                        continue;
                    }
                    let v = (p[i] - self.before[i]) * keep;
                    self.before[i] = p[i];
                    // never faster than most of a gap a small step, so nothing slips through a layer
                    p[i] += (v + self.gravity * dt * dt).clamp_length_max(0.004);
                }
                let link = |p: &mut Vec<Vec3>, free: &[f32], a: u32, b: u32, r: f32, k: f32| {
                    let (a, b) = (a as usize, b as usize);
                    let d = p[b] - p[a];
                    let len = d.length().max(1e-9);
                    let w = free[a] + free[b];
                    if w > 0.0 {
                        let m = d * (k * (len - r) / len / w);
                        p[a] += m * free[a];
                        p[b] -= m * free[b];
                    }
                };
                // folding: pulls each pair of triangles toward flat, in proportion to how far they're folded
                for &([a, b, c, d], t, u) in &self.bends {
                    let i = [a, b, c, d].map(|x| x as usize);
                    let w = [t - 1.0, -t, 1.0 - u, u];
                    let off = p[i[0]] * w[0] + p[i[1]] * w[1] + p[i[2]] * w[2] + p[i[3]] * w[3];
                    let sum: f32 = (0..4).map(|k| self.free[i[k]] * w[k] * w[k]).sum();
                    if sum > 0.0 {
                        let m = off * (bend / sum);
                        for k in 0..4 {
                            p[i[k]] -= m * (w[k] * self.free[i[k]]);
                        }
                    }
                }
                let mut stretch = |&(a, b, r): &(u32, u32, f32)| {
                    if give > 0.0 {
                        let len = p[a as usize].distance(p[b as usize]);
                        if len > r && len < r * (1.0 + give) {
                            return link(p, &self.free, a, b, r, 0.12);
                        }
                        if len >= r * (1.0 + give) {
                            return link(p, &self.free, a, b, r * (1.0 + give), 1.0);
                        }
                    }
                    // pushed together it gives way more easily than it stretches (it wrinkles finer than the mesh)
                    let k = if p[a as usize].distance_squared(p[b as usize]) < r * r { 0.35 } else { 1.0 };
                    link(p, &self.free, a, b, r, k)
                };
                if k % 2 == 0 { self.links.iter().for_each(&mut stretch) } else { self.links.iter().rev().for_each(&mut stretch) }
                for &(a, b) in &self.sewn {
                    link(p, &self.free, a, b, self.sewn_gap, 0.5);
                }
                for &(i, to, k) in &self.drawn {
                    let q = &mut p[i as usize];
                    *q = q.lerp(to, k);
                }
                let g = self.drape.own_gap;
                for &(a, b) in &self.pairs {
                    let d = p[b as usize] - p[a as usize];
                    let len = d.length().max(1e-9);
                    if len < g {
                        let m = d * (0.5 * (len - g) / len);
                        p[a as usize] += m * self.free[a as usize];
                        p[b as usize] -= m * self.free[b as usize];
                    }
                }
                let (before, free, drape) = (&self.before, &self.free, &self.drape);
                let per = p.len().div_ceil(cores()).max(1);
                let push = |base: usize, part: &mut [Vec3]| {
                    for (i, q) in part.iter_mut().enumerate() {
                        let i = i + base;
                        if free[i] <= 0.0 {
                            continue;
                        }
                        let d = solid.at(*q);
                        if d < drape.gap {
                            let n = solid.out(*q);
                            *q += n * (drape.gap - d).min(0.006);
                            let move_ = *q - before[i];
                            let slide = move_ - n * move_.dot(n);
                            *q -= slide * drape.friction;
                        }
                    }
                };
                if p.len() > 20_000 {
                    std::thread::scope(|s| {
                        for (k, part) in p.chunks_mut(per).enumerate() {
                            let push = &push;
                            s.spawn(move || push(k * per, part));
                        }
                    });
                } else {
                    push(0, p);
                }
            }
        }
    }

    /// The same cloth cut finer, its folds kept, ready to settle its small creases.
    pub fn finer(self, drape: Drape) -> Hang {
        let old = self.sheet.points.len();
        let rest: HashMap<(u32, u32), f32> = self.links.iter().map(|&(a, b, r)| ((a, b), r)).collect();
        let mut keys: Vec<(u32, u32)> = rest.keys().copied().collect();
        keys.sort_unstable();
        // the new points sit in the middles of the old edges, in the same order as `Sheet::finer`
        let ends: Vec<(u32, u32)> = keys;
        let sheet = self.sheet.finer();
        let half = |a: u32, b: u32, now: f32| -> f32 {
            let (lo, hi) = (a.min(b) as usize, a.max(b) as usize);
            if hi < old {
                return rest.get(&(lo as u32, hi as u32)).copied().unwrap_or(now);
            }
            let e = ends[hi - old];
            if lo < old {
                if e.0 as usize == lo || e.1 as usize == lo {
                    return rest[&e] * 0.5;
                }
                return now;
            }
            // two middles of one old triangle: half its third side
            let f = ends[lo - old];
            let third = if e.0 == f.0 { (e.1, f.1) } else if e.1 == f.1 { (e.0, f.0) } else if e.0 == f.1 { (e.1, f.0) } else { (e.0, f.1) };
            rest.get(&(third.0.min(third.1), third.0.max(third.1))).map(|r| r * 0.5).unwrap_or(now)
        };
        let held = self.free;
        let mut h = Hang::new(sheet, drape, half);
        for i in 0..h.free.len() {
            h.free[i] = if i < old { held[i] } else { let e = ends[i - old]; if held[e.0 as usize] <= 0.0 && held[e.1 as usize] <= 0.0 { 0.0 } else { 1.0 } };
        }
        h.gravity = self.gravity;
        h.sewn = self.sewn;
        h.sewn_gap = self.sewn_gap;
        h
    }
}

// ---------- the nearest place on a surface ----------

/// Triangles in a grid of boxes, to find the nearest quickly.
pub struct Near<'a> {
    pub points: &'a [Vec3],
    pub tris: &'a [[u32; 3]],
    cell: f32,
    grid: HashMap<(i32, i32, i32), Vec<u32>>,
}

impl<'a> Near<'a> {
    pub fn new(points: &'a [Vec3], tris: &'a [[u32; 3]], cell: f32) -> Near<'a> {
        let mut grid: HashMap<(i32, i32, i32), Vec<u32>> = HashMap::new();
        for (k, t) in tris.iter().enumerate() {
            let [a, b, c] = t.map(|i| points[i as usize]);
            let (lo, hi) = ((a.min(b).min(c) / cell).floor(), (a.max(b).max(c) / cell).floor());
            for x in lo.x as i32..=hi.x as i32 {
                for y in lo.y as i32..=hi.y as i32 {
                    for z in lo.z as i32..=hi.z as i32 {
                        grid.entry((x, y, z)).or_default().push(k as u32);
                    }
                }
            }
        }
        Near { points, tris, cell, grid }
    }

    /// The nearest triangle within `reach`: (which, the corners' shares, the place, how far).
    pub fn find(&self, p: Vec3, reach: f32) -> Option<(usize, Vec3, Vec3, f32)> {
        let c = (p / self.cell).floor();
        let most = (reach / self.cell).ceil() as i32;
        let mut best: Option<(usize, Vec3, Vec3, f32)> = None;
        for r in 0..=most {
            if best.is_some_and(|b| b.3 < (r - 1) as f32 * self.cell) {
                break;
            }
            for x in -r..=r {
                for y in -r..=r {
                    for z in -r..=r {
                        if x.abs().max(y.abs()).max(z.abs()) != r {
                            continue;
                        }
                        for &k in self.grid.get(&(c.x as i32 + x, c.y as i32 + y, c.z as i32 + z)).into_iter().flatten() {
                            let [a, b, d] = self.tris[k as usize].map(|i| self.points[i as usize]);
                            let (q, w) = point_triangle(p, a, b, d);
                            let far = q.distance(p);
                            if far <= reach && best.is_none_or(|b| far < b.3) {
                                best = Some((k as usize, w, q, far));
                            }
                        }
                    }
                }
            }
        }
        best
    }
}

/// Bone weights for a great many points: worked out on a grid `cell` metres wide round them and blended between, so
/// they change evenly over cloth and cost little.
pub fn weigh_evenly(points: &[Vec3], near: &Near, from: &[Weights], cell: f32) -> Vec<Weights> {
    let key = |p: Vec3| (p / cell).floor().as_ivec3();
    let mut index: HashMap<glam::IVec3, u32> = HashMap::new();
    let mut corners: Vec<Vec3> = Vec::new();
    for p in points {
        let k = key(*p);
        for i in 0..8 {
            let c = k + glam::ivec3(i & 1, i >> 1 & 1, i >> 2);
            index.entry(c).or_insert_with(|| {
                corners.push(c.as_vec3() * cell);
                corners.len() as u32 - 1
            });
        }
    }
    let w = weigh(&corners, near, from);
    points
        .iter()
        .map(|p| {
            let k = key(*p);
            let f = *p / cell - k.as_vec3();
            let mut l: Vec<(u8, f32)> = Vec::with_capacity(8);
            for i in 0..8 {
                let c = glam::ivec3(i & 1, i >> 1 & 1, i >> 2);
                let share = (0..3).map(|a| if c[a] == 1 { f[a] } else { 1.0 - f[a] }).product::<f32>();
                let (j, x) = w[index[&(k + c)] as usize];
                for q in 0..4 {
                    if x[q] > 0.0 {
                        match l.iter_mut().find(|a| a.0 == j[q]) {
                            Some(a) => a.1 += x[q] * share,
                            None => l.push((j[q], x[q] * share)),
                        }
                    }
                }
            }
            crate::human::best_four(l)
        })
        .collect()
}

/// Bone weights for `points`, taken from the nearest part of a weighted surface.
pub fn weigh(points: &[Vec3], near: &Near, from: &[Weights]) -> Vec<Weights> {
    let per = points.len().div_ceil(cores()).max(1);
    let mut out = vec![([0u8; 4], [0.0f32; 4]); points.len()];
    std::thread::scope(|s| {
        for (o, p) in out.chunks_mut(per).zip(points.chunks(per)) {
            s.spawn(move || {
                for (o, p) in o.iter_mut().zip(p) {
                    if let Some((t, w, _, _)) = near.find(*p, 0.4) {
                        let mut l: Vec<(u8, f32)> = Vec::new();
                        for (k, &v) in near.tris[t].iter().enumerate() {
                            let (j, x) = from[v as usize];
                            for i in 0..4 {
                                if x[i] > 0.0 {
                                    match l.iter_mut().find(|a| a.0 == j[i]) {
                                        Some(a) => a.1 += x[i] * w[k],
                                        None => l.push((j[i], x[i] * w[k])),
                                    }
                                }
                            }
                        }
                        *o = crate::human::best_four(l);
                    }
                }
            });
        }
    });
    out
}
