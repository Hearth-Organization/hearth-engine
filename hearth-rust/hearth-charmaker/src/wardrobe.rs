//! A full outfit cut, sewn and hung on a body, layer by layer: an adventurer's linen blouse with lace, a woollen tunic
//! with a skirt, a satin cape and sash, leather belts, bracers and boots, knitted leggings. Every measure is taken
//! from the body, so it fits whoever wears it.

use glam::{Vec2, Vec3, vec2, vec3};
use hearth_render::{MeshData, Vertex};

use crate::human::Human;
use crate::strands::{along, smooth};
use crate::tailor::{Drape, Field, Hang, Near, Sheet, Weights};

/// What a piece is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cloth {
    Linen,
    Wool,
    Satin,
    Knit,
    Leather,
    DarkLeather,
    Sole,
    LaceEdge,
    Trim,
    Brass,
    Thread,
}

/// One finished piece. Its `mesh`'s picture coordinates are metres of cloth (divide by the fabric's tile).
pub struct Piece {
    pub name: &'static str,
    pub cloth: Cloth,
    pub mesh: MeshData,
}

/// How deep the lace edging's picture is (metres).
pub const EDGING: f32 = 0.046;

/// How finely the skirt is cut: points across and down.
const SKIRT: (usize, usize) = (200, 60);

/// Where the body is, for the tailor.
pub struct Measures {
    pub neck: Vec3,
    pub shoulder: Vec3,
    pub elbow: Vec3,
    pub wrist: Vec3,
    pub waist: f32,
    pub hip: f32,
    pub knee: Vec3,
    pub ankle: Vec3,
}

impl Measures {
    pub fn of(h: &Human) -> Measures {
        let b = |n: &str| h.bones[h.bone(n)].clone();
        Measures {
            neck: b("neck01").head,
            shoulder: b("upperarm01.L").head,
            elbow: b("lowerarm01.L").head,
            wrist: b("wrist.L").head,
            waist: b("spine04").tail.y + 0.02,
            hip: b("upperleg01.L").head.y,
            knee: b("lowerleg01.L").head,
            ankle: b("foot.L").head,
        }
    }
}

impl Measures {
    /// The line between arm and trunk: how far out it lies at each height.
    pub fn gap(&self, y: f32) -> f32 {
        let (inner, low) = (self.shoulder.x - 0.036, self.wrist.x - 0.074);
        let t = ((self.shoulder.y - 0.06 - y) / (self.shoulder.y - 0.06 - self.wrist.y)).clamp(0.0, 1.25);
        if y > self.shoulder.y - 0.06 { self.shoulder.x + 0.016 } else { inner + 0.016 + (low - inner - 0.016) * t.powf(0.8) }
    }
}

/// How each piece moves with the body: the skirt and cape swing from the hips and shoulders as one, everything else
/// goes with the nearest part of the body, arms and trunk kept apart.
pub fn rig(h: &Human, pieces: &[Piece]) -> Vec<Vec<Weights>> {
    let m = Measures::of(h);
    let body = h.quads(|g, _| g == "body");
    let all = body.triangles();
    let out = |t: &[u32; 3], more: f32| t.iter().all(|&i| { let p = body.points[i as usize]; (p.x.abs() - m.gap(p.y)) * more.signum() > -0.012 });
    let arms: Vec<[u32; 3]> = all.iter().copied().filter(|t| out(t, 1.0)).collect();
    let trunk: Vec<[u32; 3]> = all.iter().copied().filter(|t| out(t, -1.0)).collect();
    let near = [Near::new(&body.points, &trunk, 0.02), Near::new(&body.points, &arms, 0.02)];
    let bone = |n: &str| h.bone(n) as u8;
    let (root, chest, left, right) = (bone("root"), bone("spine01"), bone("upperleg01.L"), bone("upperleg01.R"));
    pieces
        .iter()
        .map(|p| {
            let points: Vec<Vec3> = p.mesh.vertices.iter().map(|v| Vec3::from(v.pos)).collect();
            match p.name {
                "skirt" | "skirt trim" => points
                    .iter()
                    .map(|q| {
                        let t = 0.95 * smooth(m.hip + 0.07, m.hip - 0.24, q.y);
                        let l = smooth(-0.085, 0.085, q.x);
                        ([root, left, right, 0], [1.0 - t, t * l, t * (1.0 - l), 0.0])
                    })
                    .collect(),
                "cape" | "cape trim" => {
                    // held to the shoulders at the top, hanging free of them below
                    let held = crate::tailor::weigh_evenly(&points, &near[0], &body.weights, 0.012);
                    points
                        .iter()
                        .zip(held)
                        .map(|(q, (j, w))| {
                            let t = smooth(m.neck.y - 0.12, m.hip - 0.25, q.y);
                            let own = smooth(m.neck.y - 0.44, m.neck.y - 0.24, q.y);
                            // (over the skirt it goes with the skirt)
                            let leg = 0.85 * smooth(m.hip + 0.07, m.hip - 0.24, q.y);
                            let one = smooth(-0.085, 0.085, q.x);
                            let mut l = vec![(chest, (1.0 - t) * (1.0 - own)), (root, t * (1.0 - own) * (1.0 - leg)), (left, t * leg * one), (right, t * leg * (1.0 - one))];
                            for k in 0..4 {
                                match l.iter_mut().find(|a| a.0 == j[k]) {
                                    Some(a) => a.1 += w[k] * own,
                                    None => l.push((j[k], w[k] * own)),
                                }
                            }
                            crate::human::best_four(l)
                        })
                        .collect()
                }
                _ => {
                    let side: Vec<bool> = points.iter().map(|q| q.x.abs() > m.gap(q.y)).collect();
                    let a = crate::tailor::weigh_evenly(&points, &near[0], &body.weights, 0.012);
                    let b = crate::tailor::weigh_evenly(&points, &near[1], &body.weights, 0.012);
                    side.iter().zip(a.into_iter().zip(b)).map(|(s, (a, b))| if *s && b.1[0] > 0.0 { b } else { a }).collect()
                }
            }
        })
        .collect()
}

fn mirror(p: Vec3, side: f32) -> Vec3 {
    vec3(p.x * side, p.y, p.z)
}

/// Cloth wound round a line of places, from ring to ring: `off(t, a)` metres off the solid, `t` along the line
/// (0..1), `a` round it (0..1, starting behind). The first and last columns meet.
fn round(solid: &Field, path: &[Vec3], back: Vec3, cols: usize, rows: usize, off: impl Fn(f32, f32) -> f32) -> Sheet {
    let ring = |j: usize| {
        let t = j as f32 / (rows - 1) as f32;
        let c = along(path, t);
        let run = (along(path, (t + 0.02).min(1.0)) - along(path, (t - 0.02).max(0.0))).normalize();
        let b = (back - run * back.dot(run)).normalize();
        (c, b, b.cross(run), t)
    };
    let rings: Vec<_> = (0..rows).map(ring).collect();
    let long: Vec<f32> = rings.iter().scan((0.0, rings[0].0), |s, r| { s.0 += r.0.distance(s.1); s.1 = r.0; Some(s.0) }).collect();
    let mut s = Sheet::grid(
        cols + 1,
        rows,
        false,
        |i, j| {
            let (c, b, l, t) = rings[j];
            let a = (i % cols) as f32 / cols as f32;
            let q = a * std::f32::consts::TAU;
            let way = b * q.cos() + l * q.sin();
            solid.leave(c, way, 0.22, 0.0) + way * off(t, a)
        },
        |_, _| Vec2::ZERO,
    );
    // on the bolt: as wide as the widest ring, straight along
    let wide = (0..rows).map(|j| (0..cols).map(|i| s.points[j * (cols + 1) + i].distance(s.points[j * (cols + 1) + i + 1])).sum::<f32>()).fold(0.0, f32::max);
    for j in 0..rows {
        for i in 0..=cols {
            s.flat[j * (cols + 1) + i] = vec2(i as f32 / cols as f32 * wide, long[j]);
        }
    }
    s
}

/// The seam of a wound sheet: each row's first and last point.
fn seam(cols: usize, rows: usize) -> Vec<(u32, u32)> {
    (0..rows).map(|j| ((j * (cols + 1)) as u32, (j * (cols + 1) + cols) as u32)).collect()
}

/// Small stitches along a line, sunk a little into what they hold.
pub fn stitches(line: &[(Vec3, Vec3)], pitch: f32, long: f32, thick: f32) -> MeshData {
    let mut m = MeshData::default();
    let total: f32 = line.windows(2).map(|w| w[0].0.distance(w[1].0)).sum();
    let (mut far, mut next) = (0.0, pitch * 0.5);
    for w in line.windows(2) {
        let d = w[0].0.distance(w[1].0);
        while next < far + d && next < total - pitch * 0.4 {
            let t = (next - far) / d.max(1e-9);
            let (p, n) = (w[0].0.lerp(w[1].0, t), w[0].1.lerp(w[1].1, t).normalize_or(Vec3::Y));
            let run = (w[1].0 - w[0].0).normalize_or(Vec3::X);
            bead(&mut m, p + n * thick * 0.12, run, n, vec3(long, thick, thick) * 0.5);
            next += pitch;
        }
        far += d;
    }
    m
}

/// A rounded bead (a stitch, a rivet's head): half its size along `run`, up `n` and across.
pub fn bead(m: &mut MeshData, at: Vec3, run: Vec3, n: Vec3, half: Vec3) {
    let side = run.cross(n).normalize_or(Vec3::Z);
    let base = m.vertices.len() as u32;
    let (rings, spokes) = (5u32, 8u32);
    for i in 0..=rings {
        let a = i as f32 / rings as f32 * std::f32::consts::PI;
        for j in 0..spokes {
            let b = j as f32 / spokes as f32 * std::f32::consts::TAU;
            let q = vec3(-a.cos(), a.sin() * b.cos(), a.sin() * b.sin());
            let e = q / half;
            m.vertices.push(Vertex {
                pos: (at + run * q.x * half.x + n * q.y * half.y + side * q.z * half.z).into(),
                normal: (run * e.x + n * e.y + side * e.z).normalize_or(n).into(),
                uv: [j as f32 / spokes as f32 * 0.004, i as f32 * 0.001],
            });
        }
    }
    for i in 0..rings {
        for j in 0..spokes {
            let k = (j + 1) % spokes;
            let [a, b, c, d] = [i * spokes + j, i * spokes + k, (i + 1) * spokes + k, (i + 1) * spokes + j].map(|x| x + base);
            m.indices.extend([a, b, c, a, c, d]);
        }
    }
}

/// A rod bent along a line (buckles, rings): `r` metres thick through half; `closed` joins its ends.
pub fn rod(line: &[Vec3], r: f32, closed: bool, up: Vec3) -> MeshData {
    let mut m = MeshData::default();
    let (n, k) = (line.len(), 10usize);
    for i in 0..n {
        let (a, b) = if closed { (line[(i + n - 1) % n], line[(i + 1) % n]) } else { (line[i.saturating_sub(1)], line[(i + 1).min(n - 1)]) };
        let run = (b - a).normalize_or(Vec3::X);
        let u = (up - run * up.dot(run)).normalize_or(Vec3::Y);
        let s = run.cross(u);
        for j in 0..k {
            let q = j as f32 / k as f32 * std::f32::consts::TAU;
            let o = u * q.cos() + s * q.sin();
            m.vertices.push(Vertex { pos: (line[i] + o * r).into(), normal: o.into(), uv: [j as f32 * 0.001, i as f32 * 0.002] });
        }
    }
    for i in 0..if closed { n } else { n - 1 } {
        for j in 0..k {
            let (q, l) = ((i + 1) % n, (j + 1) % k);
            let [a, b, c, d] = [i * k + j, i * k + l, q * k + l, q * k + j].map(|x| x as u32);
            m.indices.extend([a, b, c, a, c, d]);
        }
    }
    if !closed {
        for (at, i) in [(0usize, 0usize), (n - 1, (n - 1) * k)] {
            let end = m.vertices.len() as u32;
            let out = if at == 0 { line[0] - line[1] } else { line[n - 1] - line[n - 2] }.normalize_or(Vec3::X);
            m.vertices.push(Vertex { pos: (line[at] + out * r * 0.5).into(), normal: out.into(), uv: [0.0; 2] });
            for j in 0..k {
                let (a, b) = ((i + j) as u32, (i + (j + 1) % k) as u32);
                m.indices.extend(if at == 0 { [end, b, a] } else { [end, a, b] });
            }
        }
    }
    m
}

pub fn merge(m: &mut MeshData, o: MeshData) {
    let base = m.vertices.len() as u32;
    m.vertices.extend(o.vertices);
    m.indices.extend(o.indices.iter().map(|i| i + base));
}

/// The lines `inside` metres in from a sheet's open edges, with the sheet's facing along them.
fn beside_rims(s: &Sheet, inside: f32, longest: usize) -> Vec<Vec<(Vec3, Vec3)>> {
    let s = &s.joined();
    let n = s.normals();
    let near = Near::new(&s.points, &s.tris, 0.01);
    s.rims()
        .into_iter()
        .take(longest)
        .map(|r| {
            let m = r.len();
            let mut l: Vec<(Vec3, Vec3)> = (0..m)
                .filter_map(|k| {
                    let i = r[k] as usize;
                    let run = s.points[r[(k + 1) % m] as usize] - s.points[r[(k + m - 1) % m] as usize];
                    let q = s.points[i] - run.cross(n[i]).normalize_or(Vec3::ZERO) * inside;
                    near.find(q, 0.02).map(|h| {
                        let t = s.tris[h.0];
                        (h.2, (n[t[0] as usize] * h.1.x + n[t[1] as usize] * h.1.y + n[t[2] as usize] * h.1.z).normalize_or(n[i]))
                    })
                })
                .collect();
            if let Some(f) = l.first().copied() {
                l.push(f);
            }
            // evened out
            for _ in 0..16 {
                let old = l.clone();
                for k in 1..l.len().saturating_sub(1) {
                    l[k].0 = (old[k - 1].0 + old[k].0 * 2.0 + old[k + 1].0) * 0.25;
                }
            }
            l
        })
        .collect()
}

/// A ribbon `wide` metres across laid along a line (each place and its facing), a hair above it. u runs along.
fn ribbon(line: &[(Vec3, Vec3)], wide: f32, lift: f32) -> Sheet {
    let mut long = 0.0;
    let mut s = Sheet::default();
    let n = line.len();
    let k = 6;
    for i in 0..n {
        if i > 0 {
            long += line[i].0.distance(line[i - 1].0);
        }
        let run = (line[(i + 1).min(n - 1)].0 - line[i.saturating_sub(1)].0).normalize_or(Vec3::X);
        let side = line[i].1.cross(run).normalize_or(Vec3::Y);
        for j in 0..=k {
            let v = j as f32 / k as f32;
            // its edges tuck down onto the cloth
            let up = lift * (1.0 - (2.0 * v - 1.0).powi(6) * 0.8);
            s.points.push(line[i].0 + side * (v - 0.5) * wide + line[i].1 * up);
            s.flat.push(vec2(long, v * wide));
        }
    }
    for i in 0..n - 1 {
        for j in 0..k {
            let [a, b, c, d] = [i * (k + 1) + j, i * (k + 1) + j + 1, (i + 1) * (k + 1) + j + 1, (i + 1) * (k + 1) + j].map(|x| x as u32);
            s.tris.extend([[a, d, c], [a, c, b]]);
        }
    }
    s
}

/// A ruffle of lace: gathered along a line, standing out from it the way `fall(i)` points, `deep` metres, with
/// `waves` folds. u runs along the lace (its real length, folds included), v from band to edge.
fn ruffle(line: &[(Vec3, Vec3)], fall: impl Fn(usize) -> Vec3, deep: f32, waves: f32, swing: f32, seed: f32) -> Sheet {
    let n = line.len();
    let k = 12;
    let mut s = Sheet::default();
    let at = |i: usize, v: f32| {
        let t = i as f32 / (n - 1) as f32;
        let (p, o) = line[i];
        let w = t * waves * std::f32::consts::TAU + (t * 17.0 + seed).sin() * 0.9 + (t * 41.0 + seed * 2.0).sin() * 0.35;
        let run = (line[(i + 1).min(n - 1)].0 - line[i.saturating_sub(1)].0).normalize_or(Vec3::X);
        let f = fall(i);
        let grow = v.powf(0.75);
        p + f * deep * v * (1.0 - 0.08 * grow) + o * (0.002 + swing * grow * (1.0 + w.sin())) + run * (2.0 * w).sin() * swing * 0.55 * grow
    };
    let mut long = 0.0;
    for i in 0..n {
        if i > 0 {
            long += at(i, 0.7).distance(at(i - 1, 0.7));
        }
        for j in 0..=k {
            let v = j as f32 / k as f32;
            s.points.push(at(i, v));
            // (the edging's picture is made 46 mm deep: scaled to this one)
            s.flat.push(vec2(long, v * deep) * (EDGING / deep));
        }
    }
    for i in 0..n - 1 {
        for j in 0..k {
            let [a, b, c, d] = [i * (k + 1) + j, i * (k + 1) + j + 1, (i + 1) * (k + 1) + j + 1, (i + 1) * (k + 1) + j].map(|x| x as u32);
            s.tris.extend([[a, d, c], [a, c, b]]);
        }
    }
    s
}

/// A closed curve cut into even steps.
fn even(line: &[(Vec3, Vec3)], step: f32) -> Vec<(Vec3, Vec3)> {
    let mut out = vec![line[0]];
    let mut left = step;
    for w in line.windows(2) {
        let d = w[0].0.distance(w[1].0);
        let mut at = 0.0;
        while d - at > left {
            at += left;
            let t = at / d;
            out.push((w[0].0.lerp(w[1].0, t), w[0].1.lerp(w[1].1, t).normalize_or(w[0].1)));
            left = step;
        }
        left -= d - at;
    }
    out.push(line[line.len() - 1]);
    out
}

/// A braid sewn flat along a sheet's edge, following the cloth itself: each path runs over the sheet's points from the
/// edge inward; the braid is `wide` metres across and lies `lift` above the cloth. u runs along the edge.
fn band(s: &Sheet, n: &[Vec3], paths: &[Vec<usize>], wide: f32, lift: f32) -> Sheet {
    const K: usize = 10;
    let mut out = Sheet::default();
    let mut long = 0.0;
    let mut last: Option<Vec3> = None;
    for path in paths {
        let far: Vec<f32> = path.iter().scan((0.0, s.points[path[0]]), |a, &i| { a.0 += a.1.distance(s.points[i]); a.1 = s.points[i]; Some(a.0) }).collect();
        let pts: Vec<Vec3> = path.iter().map(|&i| s.points[i]).collect();
        let ns: Vec<Vec3> = path.iter().map(|&i| n[i]).collect();
        let at = |d: f32| {
            let k = far.iter().rposition(|f| *f <= d).unwrap_or(0).min(far.len() - 2);
            let t = (k as f32 + ((d - far[k]) / (far[k + 1] - far[k]).max(1e-6)).clamp(0.0, 1.0)) / (far.len() - 1) as f32;
            (along(&pts, t), along(&ns, t).normalize_or(ns[k]))
        };
        let mid = at(wide * 0.5).0;
        if let Some(l) = last {
            long += mid.distance(l);
        }
        last = Some(mid);
        for j in 0..=K {
            let v = j as f32 / K as f32;
            let (p, n) = at(v * wide);
            // (its own two edges are turned down onto the cloth)
            out.points.push(p + n * lift * (1.0 - (2.0 * v - 1.0).powi(8) * 0.9));
            out.flat.push(vec2(long, v * wide));
        }
    }
    for i in 0..paths.len().saturating_sub(1) {
        for j in 0..K {
            let [a, b, c, d] = [i * (K + 1) + j, i * (K + 1) + j + 1, (i + 1) * (K + 1) + j + 1, (i + 1) * (K + 1) + j].map(|x| x as u32);
            out.tris.extend([[a, d, c], [a, c, b]]);
        }
    }
    // facing the same way as the cloth
    if let Some(t) = out.tris.first() {
        let [a, b, c] = t.map(|i| out.points[i as usize]);
        if (b - a).cross(c - a).dot(n[paths[0][0]]) < 0.0 {
            out = out.flip();
        }
    }
    out
}

/// The picture along a closed edging stretched a hair, so it meets itself.
fn closed_pattern(s: &mut Sheet, tile: f32) {
    let long = s.flat.iter().map(|f| f.x).fold(0.0, f32::max);
    let k = (long / tile).round().max(1.0) * tile / long.max(1e-6);
    s.flat.iter_mut().for_each(|f| f.x *= k);
}

/// Keeps a finished sheet by name, so a slow one is only made once (the maker's cache; `|_, f| f()` for none).
pub type Keep<'a> = &'a mut dyn FnMut(&str, &mut dyn FnMut() -> Sheet) -> Sheet;

/// Cuts and hangs the whole outfit on `solid` (the body), which comes back wearing it.
pub fn adventurer(h: &Human, solid: &mut Field, keep: Keep) -> Vec<Piece> {
    let m = Measures::of(h);
    let mut out: Vec<Piece> = Vec::new();
    let mut put = |name: &'static str, cloth: Cloth, mesh: MeshData| out.push(Piece { name, cloth, mesh });
    let metre = Vec2::ONE;
    let arm_x = m.shoulder.x - 0.004;
    let body = solid.clone();
    // the line between arm and trunk: how far out it lies at each height
    let gap = |y: f32| m.gap(y);

    // ---- knitted leggings, waist to ankle
    let easy = body.eased(1);
    let legs = keep("legs", &mut || {
        let s = easy.shell(0.0030, |p| (m.hip + 0.06 - p.y).min(p.y - m.ankle.y + 0.01).min(0.21 - p.x.abs()));
        // a seam down the inside and outside of each leg
        let mid = |p: Vec3| {
            let t = ((m.knee.y - p.y) / (m.knee.y - m.ankle.y)).clamp(-1.0, 1.0);
            if t > 0.0 { m.knee.z + (m.ankle.z - m.knee.z) * t } else { m.knee.z + 0.03 * t }
        };
        s.seamed(|p| p.z - mid(p), |p, front| vec2(p.x * if front { 1.0 } else { -1.0 }, -p.y), 60).finer()
    });
    solid.wear(&legs.points, &legs.tris, 0.0012);
    // (what the skirt covers isn't made)
    let mut seen = legs.clone();
    let hem = m.waist - 0.38;
    seen.tris.retain(|t| t.iter().any(|&i| legs.points[i as usize].y < hem + 0.012));
    put("leggings", Cloth::Knit, seen.mesh(metre));

    // ---- tall leather boots
    let foot = body.eased(7);
    let top = m.knee.y - 0.075;
    let boots = keep("boots", &mut || {
        let s = foot.shell(0.0085, |p| (top + 0.02 * smooth(0.0, 0.08, p.z - m.knee.z + 0.04) - p.y).min(p.y - 0.010));
        let line = |p: Vec3| {
            let x = p.x.abs();
            let shaft = m.ankle.x + (m.knee.x - m.ankle.x) * ((p.y - m.ankle.y) / (m.knee.y - m.ankle.y)).clamp(0.0, 1.0);
            // (toes turn out a little)
            x - shaft - (p.z - m.ankle.z).max(0.0) * 0.10
        };
        let mut s = s.seamed(line, |p, outer| vec2(p.z * if outer { -1.0 } else { 1.0 }, -p.y), 60);
        // creases across the ankle and the ball of the foot, as worn boots have
        let n = s.shared_normals();
        for (p, n) in s.points.iter_mut().zip(&n) {
            let up = (p.y - m.ankle.y - 0.035) / 0.075;
            let fold = (-up * up).exp();
            let w = (p.y * 330.0 + (p.x * 60.0).sin() * 1.2 + (p.z * 48.0).sin() * 1.5).sin();
            let ball = (-((p.z - m.ankle.z - 0.105) / 0.020).powi(2)).exp() * smooth(0.02, 0.05, p.y);
            let w2 = (p.z * 520.0 + (p.x * 90.0).sin()).sin();
            *p += *n * (w * 0.0022 * fold + w2 * 0.0009 * ball);
        }
        s.finer()
    });
    let boot_edges = beside_rims(&boots, 0.005, 4);
    put("boots", Cloth::DarkLeather, boots.thick(0.0025).mesh(metre));
    let soles = keep("soles", &mut || {
        let mut s = foot.shell(0.0125, |p| 0.021 - p.y);
        for p in &mut s.points {
            p.y = p.y.max(-0.014);
        }
        s.seamed(|p| p.y - 0.004, |p, _| vec2(p.x, p.z), 0)
    });
    solid.wear(&boots.points, &boots.tris, 0.002);
    put("soles", Cloth::Sole, soles.thick(0.003).mesh(metre));
    let mut sewing = MeshData::default();
    for l in &boot_edges {
        if l.iter().all(|p| p.0.y > top - 0.05) {
            merge(&mut sewing, stitches(l, 0.0042, 0.0030, 0.0010));
        }
    }

    // ---- the linen blouse: body, then sleeves gathered at shoulder and wrist
    let trunk = solid.cut(|p| p.x.abs() - gap(p.y));
    let smooth_trunk = trunk.eased(5);
    let high = m.neck.y + 0.028;
    let shirt = keep("shirt", &mut || {
        let s = smooth_trunk.shell(0.0050, |p| {
            let neck = vec2(p.x, p.z - 0.012).length();
            (p.y - m.waist).min(arm_x + 0.012 - p.x.abs()).min(high + 0.016 * smooth(0.04, -0.04, p.z) - p.y).min(if p.y > m.neck.y { 0.085 - neck } else { 1.0 })
        });
        s.seamed(|p| p.z - 0.005 - 0.02 * smooth(1.38, 1.44, p.y), |p, front| vec2(p.x * if front { 1.0 } else { -1.0 }, -p.y), 60).finer()
    });
    let mut shirt = shirt;
    // everything under the leather is drawn in to a natural waist
    let held = move |p: Vec3| smooth(m.waist - 0.07, m.waist - 0.03, p.y) * smooth(m.waist + 0.150, m.waist + 0.095, p.y);
    let slim = trunk.eased(2);
    shirt.fit(&slim, 0.0018, held);
    shirt.soften(0.5, 2);
    solid.wear(&shirt.points, &shirt.tris, 0.0012);
    let throat: Vec<Vec<(Vec3, Vec3)>> = vec![(0..=300)
        .map(|i| {
            let a = (i as f32 / 300.0 + 0.5) * std::f32::consts::TAU;
            let way = vec3(a.sin(), 0.0, a.cos());
            let y = high + 0.016 * smooth(0.04, -0.04, 0.045 * a.cos() + 0.005) - 0.004;
            (smooth_trunk.leave(vec3(0.0, y, 0.012), way, 0.12, 0.0062), way)
        })
        .collect()];
    put("shirt", Cloth::Linen, shirt.thick(0.0012).mesh(metre));

    // a satin waistcoat over it, seen in the tunic's V
    let under = solid.cut(|p| p.x.abs() - gap(p.y)).eased(6);
    let vest = {
        let solid = &*solid;
        keep("vest", &mut || {
            let mut s = under.shell(0.0030, |p| {
                let neck = vec2(p.x, (p.z - 0.005) * 1.05).length() - 0.060 - (p.z * 0.25).max(0.0);
                (p.y - m.waist).min(m.neck.y + 0.03 - 0.055 * smooth(0.02, 0.05, p.z) - p.y).min(if p.y > m.neck.y - 0.075 { 0.078 - p.x.abs() } else { 1.0 }).min(arm_x - 0.016 - p.x.abs()).min(if p.y > m.neck.y - 0.09 { neck } else { 1.0 })
            });
            for _ in 0..3 {
                s.clear(solid, 0.0030);
                s.soften(0.5, 8);
            }
            s.seamed(|p| p.z - 0.005 - 0.02 * smooth(1.38, 1.44, p.y), |p, front| vec2(p.x * if front { 1.0 } else { -1.0 }, -p.y), 60).finer()
        })
    };
    let mut vest = vest;
    vest.fit(&solid.cut(|p| p.x.abs() - gap(p.y)).eased(1), 0.0015, held);
    solid.wear(&vest.points, &vest.tris, 0.0010);
    put("vest", Cloth::Satin, vest.thick(0.0012).mesh(metre));

    // the tunic's body: wool over the blouse, cut to a deep V, no sleeves
    let over = solid.cut(|p| p.x.abs() - gap(p.y)).eased(26);
    let deep_v = m.neck.y - 0.195;
    let bodice = {
        let solid = &*solid;
        keep("bodice", &mut || {
        let mut s = over.shell(0.0048, |p| {
            let front = if p.z > 0.0 { p.x.abs() - 0.010 - (p.y - deep_v).max(0.0) * 0.36 } else { 1.0 };
            let v = front.max(deep_v - p.y);
            let neck = vec2(p.x, (p.z - 0.005) * 1.05).length() - 0.072;
            let arm = arm_x + 0.012 - 0.012 * smooth(1.40, 1.30, p.y) - p.x.abs();
            (p.y - m.waist + 0.01).min(arm).min(v).min(if p.y > m.neck.y - 0.06 { neck } else { 1.0 })
        });
        for _ in 0..3 {
            s.clear_soft(solid, 0.0036, 6);
            s.soften(0.5, 16);
        }
        s.clear(solid, 0.0030);
        s.seamed(|p| p.z - 0.005 - 0.02 * smooth(1.38, 1.44, p.y), |p, front| vec2(p.x * if front { 1.0 } else { -1.0 }, -p.y), 60).finer()
        })
    };
    let mut bodice = bodice;
    let slim = solid.cut(|p| p.x.abs() - gap(p.y)).eased(1);
    // the leather's top edge: higher in front
    let rise = |p: Vec3| smooth(0.0, 1.0, (vec3(p.x, 0.0, p.z).normalize_or(Vec3::Z).z - 0.35) / 0.65);
    let top_edge = |p: Vec3| m.waist + 0.085 + 0.028 * rise(p);
    bodice.fit(&slim, 0.0026, |p| smooth(top_edge(p) + 0.075, top_edge(p) - 0.012, p.y));
    bodice.soften(0.5, 30);
    // the wool is gathered in by the leather: folds spring from its top edge and die away over the ribs
    for p in &mut bodice.points {
        let up = p.y - top_edge(*p);
        if up > -0.01 && up < 0.16 {
            let q = p.x.atan2(p.z);
            let w = q * 17.0 + 1.7 * (q * 3.0 + 0.8).sin() + 0.9 * (q * 7.0).sin();
            // each fold its own height
            let tall = 0.055 + 0.050 * (0.5 + 0.5 * (q * 5.3 + 2.0 * (q * 2.0).cos()).sin());
            let ridge = (0.5 + 0.5 * (w + up * 9.0 * (q * 4.0).sin()).sin()).powf(1.6);
            let amp = 0.0062 * smooth(-0.004, 0.022, up) * smooth(tall, tall * 0.15, up) + 0.0028 * smooth(-0.004, 0.022, up) * smooth(0.11, 0.02, up);
            *p += slim.out(*p) * amp * (0.25 + ridge);
        }
    }
    for _ in 0..2 {
        bodice.clear(solid, 0.0034);
        bodice.soften(0.4, 1);
    }
    bodice.clear(solid, 0.0030);
    let bodice_edges = beside_rims(&bodice, 0.0095, 4);
    for l in &bodice_edges {
        put("trim", Cloth::Trim, ribbon(&even(l, 0.004), 0.017, 0.0014).mesh(metre));
    }
    put("bodice", Cloth::Wool, bodice.thick(0.0022).mesh(metre));

    
    // the trunk as dressed so far, without the arms
    let mut core = solid.cut(|p| p.x.abs() - gap(p.y));
    core.wear(&bodice.points, &bodice.tris, 0.0008);
    solid.wear(&bodice.points, &bodice.tris, 0.0008);
    let bare_core = core.clone();
    // sleeves
    for (name, side) in [("sleeve left", 1.0f32), ("sleeve right", -1.0)] {
        let path = [vec3(arm_x - 0.018, m.shoulder.y - 0.034, m.shoulder.z), vec3(arm_x + 0.018, m.shoulder.y - 0.052, m.shoulder.z), m.shoulder.lerp(m.elbow, 0.36), m.shoulder.lerp(m.elbow, 0.72), m.elbow, m.elbow.lerp(m.wrist, 0.35), m.elbow.lerp(m.wrist, 0.7), m.wrist + (m.elbow - m.wrist) * 0.02].map(|p| mirror(p, side));
        let arm = body.cut(|p| if p.y > m.shoulder.y - 0.06 { arm_x - 0.045 } else { gap(p.y) } - p.x * side);
        let s = keep(name, &mut || {
            let (cols, rows) = (72, 104);
            let s = round(&arm, &path, vec3(-side, 0.0, -0.4), cols, rows, |t, _| 0.0035 + 0.026 * smooth(0.08, 0.27, t) * (1.0 - smooth(0.60, 0.72, t)));
            let drape = Drape { stiff: 0.13, own_gap: 0.0035, friction: 0.45, gap: 0.0022, ..Drape::default() };
            let across = cols as u32 + 1;
            // a little longer than the arm: it blouses over the cuff
            let mut hang = Hang::new(s, drape, |a, b, d| if a / across != b / across && a / across < rows as u32 * 7 / 10 { d * 1.12 } else { d });
            for i in 0..hang.free.len() {
                let j = i / (cols + 1);
                // (held under the bracer)
                if j < 8 || j >= rows * 73 / 100 {
                    hang.free[i] = 0.0;
                }
            }
            hang.sewn = seam(cols, rows);
            hang.run(solid, 1.0, 8, 0.05);
            let mut hang = hang.finer(Drape { own_gap: 0.0020, ..drape });
            hang.run(solid, 0.35, 8, 0.10);
            let mut s = hang.sheet;
            s.weld(0.004);
            s.soften(0.4, 4);
            s.weld(0.004);
            s.finer()
        });
        solid.wear(&s.points, &s.tris, 0.0010);
        put("sleeve", Cloth::Linen, s.mesh(metre));

        // a lace cuff falling over the hand
        let hand = (m.wrist - m.elbow).normalize();
        let (hand, wrist) = (mirror(hand, side), mirror(m.wrist, side));
        let b = hand.cross(Vec3::X).normalize();
        let l = b.cross(hand);
        let cuff: Vec<(Vec3, Vec3)> = (0..=260)
            .map(|i| {
                let a = i as f32 / 260.0 * std::f32::consts::TAU;
                let way = b * a.cos() + l * a.sin();
                (arm.leave(wrist - hand * 0.006, way, 0.09, 0.0040), way)
            })
            .collect();
        let mut lace = ruffle(&cuff, |_| hand, 0.046, 11.0, 0.0050, side * 2.0);
        closed_pattern(&mut lace, EDGING * 1.5);
        put("cuff", Cloth::LaceEdge, lace.mesh(metre));

        // a leather bracer over the sleeve's lower half
        let (from, to) = (mirror(m.elbow.lerp(m.wrist, 0.36), side), mirror(m.elbow.lerp(m.wrist, 0.92), side));
        let (cols, rows) = (96, 44);
        let bare = arm.clone();
        let s = round(&bare, &[from, from.lerp(to, 0.5), to], vec3(-side, 0.0, 0.2), cols, rows, |t, a| {
            let edge = (t.min(1.0 - t) * 30.0).min(1.0);
            0.0088 + 0.0016 * edge + 0.0026 * (1.0 - smooth(0.0, 0.12, t)) + 0.0018 * smooth(0.90, 1.0, t) + 0.0003 * (a * 40.0).sin()
        });
        solid.wear(&s.points, &s.tris, 0.002);
        let s = s.finer();
        for l in beside_rims(&s, 0.0045, 1) {
            merge(&mut sewing, stitches(&l, 0.0042, 0.0030, 0.0010));
        }
        // two straps with small buckles
        let mut brass = MeshData::default();
        for t in [0.24f32, 0.76] {
            let c = from.lerp(to, t);
            let run = (to - from).normalize();
            strap(&bare, c, run, vec3(0.0, 0.0, 1.0), 0.0115, 0.013, &mut |n, c, m| put(n, c, m), &mut brass, &mut sewing);
        }
        put("buckles", Cloth::Brass, brass);
        put("bracer", Cloth::Leather, s.thick(0.0028).mesh(metre));
    }

    // a lace edge round the collar and down the V
    for l in &throat {
        let l = even(l, 0.0035);
        let c = vec3(0.0, m.neck.y, 0.01);
        let mut lace = ruffle(&l, |i| {
            let (p, n) = l[i];
            let run = l[(i + 1).min(l.len() - 1)].0 - l[i.saturating_sub(1)].0;
            let _ = (run, n);
            // stands up and leans out a little
            (Vec3::Y + vec3(p.x - c.x, 0.0, p.z - c.z).normalize_or(Vec3::Z) * 0.30).normalize()
        }, 0.021, 26.0, 0.0024, 1.0);
        closed_pattern(&mut lace, EDGING * 1.5);
        solid.wear(&lace.points, &lace.tris, 0.002);
        put("collar", Cloth::LaceEdge, lace.mesh(metre));
    }

    // a satin cravat wound round the collar, in soft uneven folds
    {
        let under = core.eased(2);
        let (cols, rows) = (220, 90);
        let (lo, hi) = (m.neck.y - 0.030, high - 0.015);
        let mut s = round(&under, &[vec3(0.0, hi, 0.014), vec3(0.0, (lo + hi) * 0.5, 0.010), vec3(0.0, lo, 0.006)], vec3(0.0, 0.0, -1.0), cols, rows, |t, a| {
            let q = a * std::f32::consts::TAU;
            // loose silk: a few soft folds that slant, sag in front, run into each other and die out
            let sag = 0.5 + 0.5 * q.cos().mul_add(-1.0, 0.0);
            let lean = 0.42 * (q + 0.6).sin() + 0.30 * (q * 2.0 + 1.1).sin() + 0.13 * (q * 5.0 + 0.4).sin();
            let one = |rate: f32, shift: f32, by: f32| {
                let w = t * rate + lean * by - sag * 0.55 * by + shift;
                let f = (w - w.floor()) * 2.0 - 1.0;
                (1.0 - f * f).powf(1.4)
            };
            let mix = 0.5 + 0.5 * (q * 1.5 + t * 4.0 + 0.7).sin();
            let fold = one(2.7, 0.15, 1.0) * (0.35 + 0.65 * mix) + one(4.3, 0.5, -0.8) * (0.55 - 0.45 * mix);
            let ends = smooth(0.0, 0.12, t) * smooth(1.0, 0.86, t);
            0.0022 + 0.0068 * fold * (0.30 + 0.70 * ends)
        });
        // (it's wound round the neck: at the sides its lower folds go down inside the wool, not out over the shoulders)
        for p in &mut s.points {
            let out = (p.x.abs() - 0.070).max(0.0);
            p.x -= p.x.signum() * out * 0.92;
            p.y -= out * 0.35;
        }
        s.soften(0.5, 6);
        s.weld(0.003);
        let s = s.finer();
        core.wear(&s.points, &s.tris, 0.001);
        solid.wear(&s.points, &s.tris, 0.001);
        put("cravat", Cloth::Satin, s.mesh(metre));
    }

    // a fall of lace at the throat, three tiers in the tunic's V, each hanging out from under the one above
    {
        let front = core.eased(1);
        for (k, (y, wide)) in [(m.neck.y - 0.128, 0.020), (m.neck.y - 0.098, 0.025), (m.neck.y - 0.066, 0.029), (m.neck.y - 0.032, 0.031)].into_iter().enumerate() {
            let l: Vec<(Vec3, Vec3)> = (0..=90)
                .map(|i| {
                    let x = (i as f32 / 90.0 * 2.0 - 1.0) * wide;
                    let p = front.leave(vec3(x, y + 0.006 * (x / wide).powi(2), 0.0), Vec3::Z, 0.2, 0.0040 + 0.0050 * k as f32);
                    let n = front.out(p);
                    (p, vec3(n.x + x * 6.0, n.y * 0.3, n.z).normalize())
                })
                .collect();
            let lace = ruffle(&l, |i| vec3((i as f32 / 90.0 - 0.5) * 0.36, -1.0, 0.10).normalize(), EDGING, 3.6, 0.0070, k as f32 * 1.7);
            put("jabot", Cloth::LaceEdge, lace.mesh(metre));
        }
    }

    // ---- the skirt of the tunic: hung from the waist, its front edges lapped
    let skirt = {
        let (solid, core) = (&core, &core);
        keep("skirt", &mut || {
            let (cols, rows) = SKIRT;
            let long = 0.40;
            let start = m.waist - 0.010;
            let place = |i: usize, j: usize| {
                let u = i as f32 / (cols - 1) as f32;
                // from the left of the front opening, round the back, to its right
                let a = -0.24 + (std::f32::consts::TAU + 0.32) * u;
                let lap = 0.007 * smooth(0.93, 0.955, u);
                let way = vec3(a.sin(), 0.0, a.cos());
                let t = j as f32 / (rows - 1) as f32;
                let y = start - long * t * 0.93;
                let waist = core.leave(vec3(0.0, start - 0.05 * t.min(0.3), 0.0), way, 0.3, 0.0055);
                let hip = core.leave(vec3(0.0, m.hip, 0.0), way, 0.3, 0.012);
                let r = vec2(waist.x, waist.z).length();
                let q = vec2(hip.x, hip.z).length();
                let wide = r + (q - r) * smooth(0.0, 0.42, t) + 0.105 * smooth(0.15, 1.0, t) + 0.040 * t.powf(0.8) * smooth(0.10, 0.30, t) * (u * 11.0 * std::f32::consts::TAU + 0.6 + 1.1 * (u * 17.0).sin()).sin();
                let wide = wide + lap * smooth(0.04, 0.16, t);
                vec3(way.x * wide, y, way.z * wide)
            };
            // cut in a ring, so it falls in folds: longer round the hem than the body it hangs on
            let s = Sheet::grid(cols, rows, false, place, |i, j| {
                let (u, t) = (i as f32 / (cols - 1) as f32 - 0.5, j as f32 / (rows - 1) as f32);
                let r = 0.42 + long * t;
                let a = u * 2.2;
                vec2(a.sin() * r, a.cos() * r)
            });
            let drape = Drape { stiff: 0.24, own_gap: 0.0045, friction: 0.3, gap: 0.0025, ..Drape::default() };
            let c = cols as u32;
            let mut hang = Hang::new(s, drape, |a, b, d| {
                let t = ((a / c + b / c) as f32 * 0.5 / (rows - 1) as f32).powf(0.9);
                if a / c == b / c { d * (1.0 + 0.32 * t) } else { d }
            });
            for i in 0..cols * 7 {
                hang.free[i] = 0.0;
            }
            // sewn shut in front down to half its length
            hang.sewn = (2..rows - 1).map(|j| ((j * cols + cols - 1) as u32, (j * cols + 10) as u32)).collect();
            hang.sewn_gap = 0.005;
            hang.run(solid, 1.5, 9, 0.04);
            let mut hang = hang.finer(Drape { own_gap: 0.003, ..drape });
            hang.run(solid, 0.35, 8, 0.10);
            let mut s = hang.sheet;
            s.soften(0.4, 5);
            s.finer()
        })
    };
    solid.wear(&skirt.points, &skirt.tris, 0.0018);
    core.wear(&skirt.points, &skirt.tris, 0.0018);
    {
        // the braid round the hem and down the front edge, on the cloth's own rows (the first points of a sheet cut
        // finer are the ones it was cut from)
        let n = skirt.normals();
        let (cols, rows) = SKIRT;
        let hem: Vec<Vec<usize>> = (0..cols).map(|i| (0..8).map(|k| (rows - 1 - k) * cols + i).collect()).collect();
        put("skirt trim", Cloth::Trim, band(&skirt, &n, &hem, 0.022, 0.0016).mesh(metre));
        // (over the seam in front: from one side of it to the other)
        let down: Vec<Vec<usize>> = (1..rows).map(|j| (0..5).rev().map(|k| j * cols + cols - 1 - k).chain((1..6).map(|k| j * cols + 10 + k)).collect()).collect();
        let mut mid: Vec<Vec3> = down.iter().map(|l| (skirt.points[l[4]] + skirt.points[l[5]]) * 0.5).collect();
        for _ in 0..12 {
            let old = mid.clone();
            for k in 1..mid.len() - 1 {
                mid[k] = (old[k - 1] + old[k] * 2.0 + old[k + 1]) * 0.25;
            }
        }
        let mut braid = Sheet::default();
        let mut face = Vec::new();
        for c in &mid {
            for k in 0..9 {
                let x = c.x + (k as f32 / 8.0 - 0.5) * 0.0245;
                braid.points.push(solid.leave(vec3(x, c.y, c.z - 0.05), Vec3::Z, 0.2, 0.0020));
                braid.flat.push(Vec2::ZERO);
                face.push(Vec3::Z);
            }
        }
        for _ in 0..6 {
            let old = braid.points.clone();
            for j in 1..mid.len() - 1 {
                for k in 0..9 {
                    braid.points[j * 9 + k] = (old[(j - 1) * 9 + k] + old[j * 9 + k] * 2.0 + old[(j + 1) * 9 + k]) * 0.25;
                }
            }
        }
        let own: Vec<Vec<usize>> = (0..mid.len()).map(|j| (0..9).map(|k| j * 9 + k).collect()).collect();
        let mut braid = band(&braid, &face, &own, 0.024, 0.0014);
        braid.clear(solid, 0.0012);
        put("skirt trim", Cloth::Trim, braid.mesh(metre));
    }
    put("skirt", Cloth::Wool, skirt.thick(0.0022).mesh(metre));

    // ---- a leather waist and a belt over it
    let middle = bare_core.eased(4);
    let corset = {
        let (cols, rows) = (260, 34);
        let (lo, hi) = (m.waist - 0.034, m.waist + 0.085);
        let mut s = round(&middle, &[vec3(0.0, hi, 0.0), vec3(0.0, (lo + hi) * 0.5, 0.0), vec3(0.0, lo, 0.0)], vec3(0.0, 0.0, -1.0), cols, rows, |_, _| 0.0042);
        for p in &mut s.points {
            // one clean curve along the top, rising to a soft point in front; the lower edge answers it
            let front = rise(*p);
            let t = (p.y - lo) / (hi - lo);
            p.y += front * 0.028 * smooth(0.45, 1.0, t) - front * 0.014 * smooth(0.45, 0.0, t);
        }
        let taut = middle.eased(10);
        for _ in 0..3 {
            s.fit(&taut, 0.0040, |_| 0.7);
            s.soften(0.5, 6);
        }
        // (clear of the wool it holds in)
        // ... and over the top of the skirt, its top edge standing a little open
        for _ in 0..2 {
            s.clear_soft(&core, 0.0046, 16);
            s.soften(0.5, 6);
        }
        s.clear_soft(&core, 0.0040, 16);
        for p in &mut s.points {
            let lip = smooth(top_edge(*p) - 0.022, top_edge(*p), p.y) * 0.0035 + smooth(lo + 0.018, lo - 0.010, p.y) * 0.0020;
            *p += middle.out(*p) * lip;
        }
        s.weld(0.003);
        s.finer()
    };
    for l in beside_rims(&corset, 0.0050, 2) {
        merge(&mut sewing, stitches(&l, 0.0044, 0.0031, 0.0011));
    }
    solid.wear(&corset.points, &corset.tris, 0.002);
    put("waist", Cloth::Leather, corset.thick(0.0032).mesh(metre));
    let mut brass = MeshData::default();
    {
        let mut round_waist = bare_core.clone();
        // (solid behind the leather, where it stands off the wool)
        let n = corset.shared_normals();
        for k in (0..4).rev() {
            let p: Vec<Vec3> = corset.points.iter().zip(&n).map(|(p, n)| *p - *n * 0.0065 * k as f32).collect();
            round_waist.wear(&p, &corset.tris, 0.002);
        }
        let round_waist = round_waist.eased(1);
        strap(&round_waist, vec3(0.0, m.waist + 0.020, 0.0), vec3(0.03, -1.0, 0.0).normalize(), vec3(0.10, 0.0, 1.0), 0.0060, 0.027, &mut |n, c, m| put(n, c, m), &mut brass, &mut sewing);
    }
    // boots: a strap at the ankle and one under the knee
    for side in [1.0f32, -1.0] {
        let leg = solid.cut(|p| -p.x * side).eased(3);
        for (y, wide) in [(m.ankle.y + 0.052, 0.018), (top - 0.034, 0.020)] {
            let t = (y - m.ankle.y) / (m.knee.y - m.ankle.y);
            let c = m.ankle.lerp(m.knee, t);
            let c = mirror(vec3(c.x, y, c.z - 0.004), side);
            strap(&leg, c, vec3(0.0, -1.0, 0.12).normalize(), vec3(side, 0.0, 0.35), 0.0030, wide, &mut |n, c, m| put(n, c, m), &mut brass, &mut sewing);
        }
    }

    // ---- the cape: satin, held at the shoulders, falling behind
    let cape = {
        let solid = &*solid;
        keep("cape", &mut || {
            let (cols, rows) = (150, 130);
            let long = 0.92;
            let place = |i: usize, j: usize| {
                let u = i as f32 / (cols - 1) as f32 * 2.0 - 1.0;
                let t = j as f32 / (rows - 1) as f32;
                // its top edge lies across the back from one shoulder's front to the other's
                let x = u * 0.150;
                let front = smooth(0.62, 1.0, u.abs());
                let z = -0.060 + 0.112 * front;
                let y = m.neck.y - 0.040 - 0.030 * front;
                let up = solid.leave(vec3(x, y - 0.05, z), Vec3::Y, 0.16, 0.0045);
                let gather = (u * 6.0 * std::f32::consts::PI + 0.5 * (u * 5.0).sin()).cos();
                // straight back and down from there
                let out = 0.005 + 0.010 * gather.max(0.0) * (1.0 - front);
                let start = up + vec3(0.0, out, 0.0);
                let wide = 1.0 + 0.62 * t;
                let back = -0.085 * smooth(0.0, 0.12, t) - 0.10 * t - (z + 0.060) * smooth(0.0, 0.25, t);
                vec3(start.x * wide, start.y - long * (t - 0.03 * smooth(0.0, 0.1, t)), start.z + back + (0.014 + 0.040 * t) * gather * smooth(0.0, 0.05, t))
            };
            let mut s = Sheet::grid(cols, rows, false, place, |_, _| Vec2::ZERO);
            for j in 0..rows {
                // laid out as long as it is along each row, folds and all
                let mut far = 0.0;
                let row: Vec<f32> = (0..cols).map(|i| { if i > 0 { far += s.points[j * cols + i].distance(s.points[j * cols + i - 1]); } far }).collect();
                for i in 0..cols {
                    s.flat[j * cols + i] = vec2(row[i] - far * 0.5, long * j as f32 / (rows - 1) as f32);
                }
            }
            let drape = Drape { stiff: 0.42, own_gap: 0.0045, friction: 0.22, gap: 0.0025, ..Drape::default() };
            let mut hang = Hang::new(s, drape, |_, _, d| d);
            for i in 0..cols {
                hang.free[i] = 0.0;
            }
            hang.run(solid, 2.4, 10, 0.03);
            let mut hang = hang.finer(Drape { own_gap: 0.003, ..drape });
            hang.run(solid, 0.4, 8, 0.10);
            let mut s = hang.sheet;
            s.soften(0.5, 30);
            s.ease_weave(24);
            s.finer().flip()
        })
    };
    let mut cape = cape;
    // (over the shoulders it lies on wool, braid and seams, thicker than the solid knows)
    let over = |p: Vec3| 0.0050 + 0.0042 * smooth(m.neck.y - 0.125, m.neck.y - 0.085, p.y) * smooth(-0.085, -0.055, p.z);
    for k in 0..4 {
        // out past everything on her back and shoulders, seen from her middle (never caught between two layers)
        for p in &mut cape.points {
            if p.y > m.waist - 0.42 {
                let c = vec3(p.x * 0.75, p.y - 0.05 * smooth(m.neck.y - 0.25, m.neck.y - 0.10, p.y), m.neck.z + 0.01);
                let d = p.distance(c);
                let q = solid.leave(c, (*p - c) / d.max(1e-6), 0.35, over(*p));
                if q.distance(c) > d {
                    *p = p.lerp(q, smooth(m.waist - 0.42, m.waist - 0.16, p.y));
                }
            }
        }
        cape.clear_soft(solid, 0.0034, 4);
        if k < 3 {
            cape.soften(0.5, 10);
        }
    }
    solid.wear(&cape.points, &cape.tris, 0.0010);
    {
        // its top edge gathered into a braid from shoulder to shoulder
        let mut line: Vec<(Vec3, Vec3)> = (0..=160)
            .map(|i| {
                let u = 1.0 - i as f32 / 80.0;
                let front = smooth(0.62, 1.0, u.abs());
                let p = solid.leave(vec3(u * 0.150, m.neck.y - 0.090 - 0.030 * front, -0.060 + 0.112 * front), Vec3::Y, 0.16, 0.001);
                (p, (solid.out(p) + vec3(0.0, 0.3, -0.35 * (1.0 - front))).normalize())
            })
            .collect();
        for _ in 0..70 {
            let old = line.clone();
            for k in 1..line.len() - 1 {
                line[k] = ((old[k - 1].0 + old[k].0 * 2.0 + old[k + 1].0) * 0.25, (old[k - 1].1 + old[k].1 * 2.0 + old[k + 1].1).normalize());
            }
        }
        put("cape trim", Cloth::Trim, ribbon(&line, 0.022, 0.0035).mesh(metre));
    }
    put("cape", Cloth::Satin, cape.thick(0.0012).mesh(metre));
    // brooches where it's held
    for side in [1.0f32, -1.0] {
        let at = vec3(side * 0.128, m.neck.y - 0.03, 0.045);
        let on = solid.leave(vec3(at.x, at.y - 0.05, at.z - 0.03), vec3(0.0, 0.55, 0.83), 0.2, 0.002);
        let n = vec3(side * 0.15, 0.60, 0.78).normalize();
        let a = n.cross(Vec3::X).normalize();
        let b = a.cross(n);
        for (r, thick) in [(0.0150, 0.0022), (0.0098, 0.0014)] {
            let ring: Vec<Vec3> = (0..40).map(|i| { let q = i as f32 / 40.0 * std::f32::consts::TAU; on + (a * q.cos() + b * q.sin()) * r }).collect();
            merge(&mut brass, rod(&ring, thick, true, n));
        }
        bead(&mut brass, on, a, n, vec3(0.0085, 0.0045, 0.0085));
    }
    put("buckles", Cloth::Brass, brass);
    put("stitches", Cloth::Thread, sewing);
    out
}

/// A leather strap round something, with a buckle where `front` points and its end tucked past it. `run` is the way
/// the limb goes, `off` its height off the solid, `wide` metres across.
#[allow(clippy::too_many_arguments)]
fn strap(solid: &Field, at: Vec3, run: Vec3, front: Vec3, off: f32, wide: f32, put: &mut dyn FnMut(&'static str, Cloth, MeshData), brass: &mut MeshData, sewing: &mut MeshData) {
    let cols = 150;
    let rows = 9;
    let back = -front;
    let s = round(solid, &[at - run * wide * 0.5, at, at + run * wide * 0.5], back, cols, rows, |_, _| off);
    // straightened across (a strap doesn't follow every bump)
    let mut s = s;
    for i in 0..=cols {
        let mut l: Vec<Vec3> = (0..rows).map(|j| s.points[j * (cols + 1) + i]).collect();
        let (a, b) = (l[0], l[rows - 1]);
        let mid = l[rows / 2];
        for (j, p) in l.iter_mut().enumerate() {
            let t = j as f32 / (rows - 1) as f32;
            *p = a.lerp(b, t) + (mid - (a + b) * 0.5) * (1.0 - (2.0 * t - 1.0).powi(2)) * 0.6;
        }
        for (j, p) in l.into_iter().enumerate() {
            s.points[j * (cols + 1) + i] = p;
        }
    }
    s.clear(solid, off);
    let s = s.finer();
    for l in beside_rims(&s, wide * 0.13, 1) {
        merge(sewing, stitches(&l, 0.0040, 0.0028, 0.0009));
    }
    // where the buckle sits
    let n = s.shared_normals();
    let f = (front - run * front.dot(run)).normalize();
    let i = (0..s.points.len()).max_by(|&a, &b| {
        let q = |i: usize| (s.points[i] - at).normalize_or(f).dot(f) - ((s.points[i] - at).dot(run) / wide).abs() * 0.5;
        q(a).total_cmp(&q(b))
    });
    if let Some(i) = i {
        let (c, up) = (s.points[i], n[i]);
        let c = c - run * (c - at).dot(run) + up * 0.0008;
        let side = up.cross(run).normalize();
        let r = (wide * 0.075).max(0.0011);
        let (hx, hy) = (wide * 0.44, wide * 0.62);
        // the frame: a rounded square, bowed to lie on the strap
        let frame: Vec<Vec3> = (0..56)
            .map(|k| {
                let q = k as f32 / 56.0 * std::f32::consts::TAU;
                let e = |v: f32| v.signum() * v.abs().powf(0.45);
                let (x, y) = (e(q.cos()) * hx, e(q.sin()) * hy);
                c + side * x + run * y + up * (r * 1.1 - x * x * 1.2)
            })
            .collect();
        merge(brass, rod(&frame, r, true, up));
        // the bar and the tongue
        merge(brass, rod(&[c - run * hy + up * r * 0.8, c + up * r * 0.9, c + run * hy + up * r * 0.8], r * 0.8, false, up));
        merge(brass, rod(&[c + up * r * 1.6, c + side * hx * 0.5 + up * r * 2.6, c + side * hx * 1.12 + up * r * 2.4], r * 0.62, false, up));
        // the loop that holds the strap's end
        let k = c + side * hx * 2.5;
        let keeper: Vec<Vec3> = [(-0.56f32, -0.4f32), (-0.56, 1.0), (0.56, 1.0), (0.56, -0.4)].iter().map(|(y, u)| k + run * wide * *y + up * r * 1.9 * *u).collect();
        let keeper: Vec<Vec3> = (0..=30).map(|q| { let t = q as f32 / 30.0 * 3.0; let i = (t as usize).min(2); keeper[i].lerp(keeper[i + 1], t - i as f32) }).collect();
        merge(brass, rod(&keeper, r * 0.8, false, side));
    }
    put("strap", Cloth::DarkLeather, s.thick(0.0024).mesh(Vec2::ONE));
}
