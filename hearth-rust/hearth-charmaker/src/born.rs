//! Hearthborn's bodies: a detailed body whose sliders each move one place by a known size, starting faces, and a
//! skeleton to stand and bend it. Read from a `.born` file (baked by hearth-workspace's body generator from Blender
//! Studio's CC0 bodies and Google's GNM Body, Apache 2.0). Metres, Y up, facing +Z.

use glam::{Mat4, Quat, Vec2, Vec3};
use hearth_render::{MeshData, Vertex};
use serde_json::Value;

use crate::portrait::Skin;
use crate::strands::smooth;

const INCH: f32 = 0.0254;

/// How a move changes one part: which points, and how far each goes at an amount of 1.
struct Move {
    points: Vec<u32>,
    by: Vec<[i16; 3]>,
    scale: f32,
}

/// One surface of the body: its skin, a piece of its underwear, an eye.
pub struct Part {
    pub name: String,
    pub rest: Vec<Vec3>,
    pub tris: Vec<[u32; 3]>,
    /// Its place in the painted pictures: whole numbers are the tile, the rest the place in it (up is up).
    pub uv: Vec<Vec2>,
    /// The first point at the same place (the unwrap's seams split points; they shade as one).
    same: Vec<u32>,
    pub eye: bool,
    bones: Vec<[u8; 4]>,
    weights: Vec<[u16; 4]>,
    moves: Vec<Move>,
}

/// What each point of the skin is, for painting it (0 to 1 each).
#[derive(Clone, Copy, Debug, Default)]
pub struct Paint {
    pub red: f32,
    pub lip: f32,
    pub face: f32,
    pub thin: f32,
    /// Under the brows (up to 0.5) and the scalp (over it).
    pub brow: f32,
    /// How open to the light it is: near 0 deep in a nostril.
    pub open: f32,
    /// How near the upper lash line (1 on it, fading over the lid): eyeliner and eye shadow.
    pub lid: f32,
}

/// Hairs of one sort, each a line of points from its root out.
pub struct Hairs {
    pub name: String,
    pub steps: usize,
    roots: Vec<u32>,
    points: Vec<Vec3>,
}

pub struct Body {
    pub hairs: Vec<Hairs>,
    head: usize,
    pub parts: Vec<Part>,
    pub paint: Vec<Paint>,
    pub moves: Vec<String>,
    pub bones: Vec<String>,
    parents: Vec<Option<usize>>,
    joints: Vec<Vec3>,
    joint_moves: Vec<Vec<Vec3>>,
    /// How it stands at ease: each bone's turn.
    pub stand: Vec<Quat>,
}

/// A body's settings: how much of each move, in the move's own units (see [`Body::set`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Shape(pub Vec<f32>);

struct Reader<'a>(&'a [u8], usize);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self.1.checked_add(n).filter(|e| *e <= self.0.len()).ok_or("the body file is cut short")?;
        let s = &self.0[self.1..end];
        self.1 = end;
        Ok(s)
    }
    /// `n` little-endian values of `N` bytes each, then on to the next 4-byte step.
    fn list<const N: usize, T>(&mut self, n: usize, f: impl Fn([u8; N]) -> T) -> Result<Vec<T>, String> {
        let s = self.take(n.checked_mul(N).ok_or("the body file has an impossible size")?)?;
        let out = s.chunks_exact(N).map(|c| f(c.try_into().unwrap())).collect();
        self.1 = self.1.next_multiple_of(4).min(self.0.len());
        Ok(out)
    }
    fn points(&mut self, n: usize) -> Result<Vec<Vec3>, String> {
        let v = self.list(n * 3, f32::from_le_bytes)?;
        Ok(v.chunks_exact(3).map(Vec3::from_slice).collect())
    }
}

fn threes<T: Copy>(v: &[T]) -> Vec<[T; 3]> {
    v.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect()
}
fn fours<T: Copy>(v: &[T]) -> Vec<[T; 4]> {
    v.chunks_exact(4).map(|c| [c[0], c[1], c[2], c[3]]).collect()
}

impl Body {
    pub fn read(bytes: &[u8]) -> Result<Body, String> {
        let mut r = Reader(bytes, 0);
        if r.take(8)? != b"HBORN4\0\0" {
            return Err("this isn't a Hearthborn body file".into());
        }
        let n = r.list(1, u32::from_le_bytes)?[0] as usize;
        let h: Value = serde_json::from_slice(r.take(n)?).map_err(|e| format!("the body file's list can't be read: {e}"))?;
        let texts = |k: &str| -> Result<Vec<String>, String> { Ok(h[k].as_array().ok_or(format!("the body file has no {k}"))?.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()) };
        let (moves, bones) = (texts("fields")?, texts("bones")?);
        let parents: Vec<Option<usize>> = h["parents"].as_array().ok_or("the body file has no parents")?.iter().enumerate().map(|(k, p)| p.as_i64().filter(|p| *p >= 0 && (*p as usize) < k).map(|p| p as usize)).collect();
        let nb = bones.len();
        if parents.len() != nb || nb > 256 {
            return Err("the body file's skeleton doesn't add up".into());
        }
        let joints = r.points(nb)?;
        let joint_moves = r.points(nb * moves.len())?.chunks_exact(nb).map(<[Vec3]>::to_vec).collect();
        let stand = r.points(nb)?.into_iter().map(Quat::from_scaled_axis).collect();
        let mut parts = Vec::new();
        for p in h["parts"].as_array().ok_or("the body file has no parts")? {
            let count = |k: &str| p[k].as_u64().map(|x| x as usize).ok_or(format!("a part of the body has no {k}"));
            let (np, nt) = (count("points")?, count("tris")?);
            let part = Part { name: p["name"].as_str().unwrap_or("").into(), rest: r.points(np)?, tris: threes(&r.list(nt * 3, u32::from_le_bytes)?), uv: r.list(np * 2, f32::from_le_bytes)?.chunks_exact(2).map(Vec2::from_slice).collect(), same: r.list(np, u32::from_le_bytes)?, eye: p["eye"].as_bool().unwrap_or(false), bones: fours(&r.list(np * 4, |b: [u8; 1]| b[0])?), weights: fours(&r.list(np * 4, u16::from_le_bytes)?), moves: Vec::new() };
            if part.tris.iter().flatten().chain(&part.same).any(|i| *i as usize >= np) || part.bones.iter().flatten().any(|b| *b as usize >= nb) {
                return Err("the body file points outside itself".into());
            }
            parts.push(part);
        }
        let skin = parts.first().ok_or("the body file has no skin")?.rest.len();
        let q = r.list(skin * 7, |b: [u8; 1]| f32::from(b[0]) / 255.0)?;
        let paint = q.chunks_exact(7).map(|c| Paint { red: c[0], lip: c[1], face: c[2], thin: c[3], brow: c[4], open: c[5], lid: c[6] }).collect();
        for row in h["moves"].as_array().ok_or("the body file has no moves")? {
            for (k, part) in parts.iter_mut().enumerate() {
                let n = row[k]["n"].as_u64().ok_or("a move has no size")? as usize;
                let m = Move { points: r.list(n, u32::from_le_bytes)?, by: threes(&r.list(n * 3, i16::from_le_bytes)?), scale: row[k]["scale"].as_f64().unwrap_or(0.0) as f32 };
                if m.points.iter().any(|i| *i as usize >= part.rest.len()) {
                    return Err("a move points outside the body".into());
                }
                part.moves.push(m);
            }
        }
        if parts.iter().any(|p| p.moves.len() != moves.len()) {
            return Err("the body file is missing moves".into());
        }
        let mut hairs = Vec::new();
        for k in h["hairs"].as_array().into_iter().flatten() {
            let count = |x: &str| k[x].as_u64().map(|x| x as usize).ok_or(format!("the hairs have no {x}"));
            let (n, steps) = (count("n")?, count("steps")?);
            let at = Vec3::from_array([0, 1, 2].map(|i| k["at"][i].as_f64().unwrap_or(0.0) as f32));
            let scale = k["scale"].as_f64().unwrap_or(0.0) as f32;
            let roots = r.list(n, u32::from_le_bytes)?;
            if steps < 2 || roots.iter().any(|i| *i as usize >= skin) {
                return Err("a hair grows from outside the body".into());
            }
            let points = r.list(n.checked_mul(steps * 3).ok_or("too many hairs")?, i16::from_le_bytes)?.chunks_exact(3).map(|c| at + Vec3::new(f32::from(c[0]), f32::from(c[1]), f32::from(c[2])) * scale).collect();
            hairs.push(Hairs { name: k["name"].as_str().unwrap_or("").into(), steps, roots, points });
        }
        let head = bones.iter().position(|b| b == "head").unwrap_or(0);
        Ok(Body { hairs, head, parts, paint, moves, bones, parents, joints, joint_moves, stand })
    }

    pub fn shape(&self) -> Shape {
        Shape(vec![0.0; self.moves.len()])
    }

    /// Sets a slider. Body sizes (`body:waist`) and face sizes (`face:Jaw`) are inches outward; bone lengths
    /// (`bone:legs`) a share of their own length; `start:Maren` how much of that face, 0 to 1. False if there's no such
    /// slider.
    pub fn set(&self, s: &mut Shape, name: &str, amount: f32) -> bool {
        let Some(k) = self.moves.iter().position(|m| m == name) else { return false };
        s.0[k] = amount * match name.split(':').next() { Some("body") => 2.0, Some("bone") => 10.0, Some("face") => 10.0, _ => 1.0 };
        true
    }

    /// Each bone's place, resting to posed, with the skeleton grown to this shape.
    pub fn bones_at(&self, s: &Shape, turns: &[Quat]) -> Vec<Mat4> {
        let mut out: Vec<Mat4> = Vec::with_capacity(self.joints.len());
        for k in 0..self.joints.len() {
            let mut j = self.joints[k];
            for (a, m) in s.0.iter().zip(&self.joint_moves) {
                j += m[k] * *a;
            }
            let q = turns.get(k).copied().unwrap_or(Quat::IDENTITY);
            let own = Mat4::from_translation(j) * Mat4::from_quat(q) * Mat4::from_translation(-j);
            out.push(match self.parents[k] { Some(p) => out[p] * own, None => own });
        }
        out
    }

    /// One part's points in this shape and pose.
    pub fn points(&self, part: usize, s: &Shape, turns: &[Quat]) -> Vec<Vec3> {
        let p = &self.parts[part];
        let mut v = p.rest.clone();
        for (a, m) in s.0.iter().zip(&p.moves) {
            if *a != 0.0 {
                let k = m.scale * *a;
                for (i, b) in m.points.iter().zip(&m.by) {
                    v[*i as usize] += Vec3::new(f32::from(b[0]), f32::from(b[1]), f32::from(b[2])) * k;
                }
            }
        }
        if turns.is_empty() {
            return v;
        }
        let bones = self.bones_at(s, turns);
        for (k, x) in v.iter_mut().enumerate() {
            let mut out = Vec3::ZERO;
            for (b, w) in p.bones[k].iter().zip(p.weights[k]) {
                if w > 0 {
                    out += bones[*b as usize].transform_point3(*x) * (f32::from(w) / 65535.0);
                }
            }
            *x = out;
        }
        v
    }

    /// How far to lift the posed body so its feet are on the floor.
    pub fn floor(&self, s: &Shape, turns: &[Quat]) -> f32 {
        -self.points(0, s, turns).iter().map(|p| p.y).fold(f32::MAX, f32::min)
    }

    /// Height in inches, standing straight.
    pub fn height(&self, s: &Shape) -> f32 {
        let (lo, hi) = self.points(0, s, &[]).iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.y), b.max(p.y)));
        (hi - lo) / INCH
    }

    /// A part ready to draw, whole.
    pub fn mesh(&self, part: usize, s: &Shape, turns: &[Quat]) -> MeshData {
        let v = self.points(part, s, turns);
        let p = &self.parts[part];
        let mut n = vec![Vec3::ZERO; v.len()];
        for t in &p.tris {
            let [a, b, c] = t.map(|i| v[i as usize]);
            let f = (b - a).cross(c - a);
            for i in t {
                n[p.same[*i as usize] as usize] += f;
            }
        }
        for k in 0..n.len() {
            n[k] = n[p.same[k] as usize];
        }
        MeshData { vertices: v.iter().zip(&n).zip(&p.uv).map(|((v, n), t)| Vertex { pos: v.to_array(), normal: n.normalize_or(Vec3::Z).to_array(), uv: t.to_array() }).collect(), indices: p.tris.iter().flatten().copied().collect(), ..MeshData::default() }
    }
}

impl Body {
    /// The pictures the skin's unwrap is spread over, and each one's triangles.
    pub fn tiles(&self) -> Vec<((i32, i32), Vec<[u32; 3]>)> {
        let p = &self.parts[0];
        let mut out: std::collections::BTreeMap<(i32, i32), Vec<[u32; 3]>> = Default::default();
        for t in &p.tris {
            let c = t.iter().map(|i| p.uv[*i as usize]).sum::<Vec2>() / 3.0;
            out.entry((c.x.floor() as i32, c.y.floor() as i32)).or_default().push(*t);
        }
        out.into_iter().collect()
    }

    /// One tile's piece of the whole skin (`mesh(0, ..)`), its picture coordinates from the picture's top left.
    pub fn piece(whole: &MeshData, tile: (i32, i32), tris: &[[u32; 3]]) -> MeshData {
        let mut new = std::collections::HashMap::new();
        let mut m = MeshData::default();
        for i in tris.iter().flatten() {
            let k = *new.entry(*i).or_insert_with(|| {
                let mut v = whole.vertices[*i as usize];
                v.uv = [v.uv[0] - tile.0 as f32, 1.0 - (v.uv[1] - tile.1 as f32)];
                m.vertices.push(v);
                m.vertices.len() as u32 - 1
            });
            m.indices.push(k);
        }
        m
    }

    /// Where an eye sits in this shape and pose: its middle, its radius, and how the head turns.
    pub fn eye(&self, part: usize, s: &Shape, turns: &[Quat]) -> (Vec3, f32, Quat) {
        let v = self.points(part, s, turns);
        let c = v.iter().sum::<Vec3>() / v.len() as f32;
        let mut far: Vec<f32> = v.iter().map(|p| p.distance(c)).collect();
        far.sort_by(f32::total_cmp);
        let q = self.bones_at(s, turns)[self.head].to_scale_rotation_translation().1;
        (c, far[far.len() / 2], q)
    }

    /// Hairs of one sort as ribbons, following the skin they grow from, turned to face `eye` (in the body's own
    /// space) so none is ever seen edge on. `width` in metres at the root, `tip` at the end; `share` of them drawn (far off: fewer and
    /// wider, so hairs thinner than a pixel don't sparkle).
    pub fn strands(&self, sort: &str, s: &Shape, turns: &[Quat], width: f32, tip: f32, share: f32, eye: Vec3) -> MeshData {
        let mut m = MeshData::default();
        let Some(h) = self.hairs.iter().find(|h| h.name == sort) else { return m };
        let shaped = self.points(0, s, &[]);
        let head = self.bones_at(s, turns)[self.head];
        // (long hair is held off the shoulders and chest of this shape: its nearest skin, found by half-inch boxes)
        let skin = if sort.starts_with("hair") { self.mesh(0, s, turns).vertices } else { Vec::new() };
        let low = head.transform_point3(self.joints[self.head]).y + 0.02;
        let cell = |p: Vec3| (p / 0.0127).floor().as_ivec3();
        let mut near: std::collections::HashMap<glam::IVec3, Vec<u32>> = Default::default();
        for (i, v) in skin.iter().enumerate().filter(|(_, v)| v.pos[1] < low) {
            near.entry(cell(Vec3::from(v.pos))).or_default().push(i as u32);
        }
        let clear = |p: Vec3| -> Vec3 {
            if p.y > low || near.is_empty() {
                return p;
            }
            let c = cell(p);
            let mut best = (0.03f32, None);
            for k in 0..27 {
                for i in near.get(&(c + glam::ivec3(k % 3 - 1, k / 3 % 3 - 1, k / 9 - 1))).into_iter().flatten() {
                    let d = p.distance(Vec3::from(skin[*i as usize].pos));
                    if d < best.0 {
                        best = (d, Some(*i as usize));
                    }
                }
            }
            let Some(i) = best.1 else { return p };
            let (q, n) = (Vec3::from(skin[i].pos), Vec3::from(skin[i].normal));
            p + n * (0.005 - (p - q).dot(n)).max(0.0)
        };
        let middle = {
            let eyes: Vec<Vec3> = self.parts.iter().filter(|p| p.eye).map(|p| p.rest.iter().sum::<Vec3>() / p.rest.len() as f32).collect();
            head.transform_point3(eyes.iter().sum::<Vec3>() / eyes.len().max(1) as f32 + Vec3::new(0.0, 0.0, -0.08))
        };
        // how deep each hair lies under the others: the outermost hair each way round the head, at each height
        let place = |p: Vec3| {
            let d = p - middle;
            let (a, y) = ((d.x.atan2(d.z) / std::f32::consts::TAU + 0.5) * 72.0, (d.y + 0.6) / 0.022);
            ((a as i32).rem_euclid(72), y as i32, Vec2::new(d.x, d.z).length().max(d.length() * (d.y > 0.04) as u32 as f32))
        };
        let mut outer: std::collections::HashMap<(i32, i32), f32> = Default::default();
        if sort.starts_with("hair") {
            for line in h.points.chunks_exact(h.steps).step_by(3) {
                for p in line {
                    let (a, y, r) = place(head.transform_point3(*p));
                    let e = outer.entry((a, y)).or_insert(0.0);
                    *e = e.max(r);
                }
            }
        }
        for (k, line) in h.points.chunks_exact(h.steps).enumerate() {
            let id = (k as f32 * 0.618_034).fract();
            if id > share {
                continue;
            }
            let root = h.roots[k] as usize;
            let shift = shaped[root] - self.parts[0].rest[root];
            let pts: Vec<Vec3> = line.iter().map(|p| clear(head.transform_point3(*p + shift))).collect();
            let deep = if outer.is_empty() {
                0.0
            } else {
                let under: f32 = pts.iter().map(|p| { let (a, y, r) = place(*p); (outer.get(&(a, y)).map_or(0.0, |o| o - r - 0.004) / 0.022).clamp(0.0, 1.0) }).sum();
                (under / pts.len() as f32 * 1.3).min(1.0)
            };
            let base = m.vertices.len() as u32;
            for (i, p) in pts.iter().enumerate() {
                let t = i as f32 / (h.steps - 1) as f32;
                let run = (pts[(i + 1).min(h.steps - 1)] - pts[i.saturating_sub(1)]).normalize_or(Vec3::Y);
                let out = (*p - middle).normalize_or(Vec3::Z);
                let side = run.cross(eye - *p).normalize_or(Vec3::X) * (width + (tip - width) * t * t) * 0.5;
                let face = (out - run * out.dot(run) * 0.6).normalize_or(out);
                // (the engine's strand numbering: its own number, then how far along it)
                m.vertices.extend([-1.0, 1.0].map(|w| Vertex { pos: (*p + side * w).to_array(), normal: face.to_array(), uv: [(deep * 15.0).round() + (k as f32 * 0.754_877).fract().clamp(0.002, 0.998), t] }));
            }
            for i in 0..h.steps as u32 - 1 {
                let [a, b, c, d] = [0, 1, 2, 3].map(|q| base + i * 2 + q);
                m.indices.extend([a, b, c, b, d, c]);
            }
        }
        m
    }
}

/// How the skin is coloured (linear colours).
#[derive(Clone, Debug)]
pub struct SkinLook {
    pub tone: Vec3,
    /// The second, warmer tone it drifts to in broad patches.
    pub warm: Vec3,
    pub blood: Vec3,
    pub lips: Vec3,
    pub lip_color: f32,
    pub freckles: f32,
    pub moles: f32,
    /// Make-up, 0 to 1 each: colour on the cheeks, a line along the lashes, shade over the lids.
    pub blush: f32,
    pub liner: f32,
    pub shadow: f32,
    /// A shaved beard's shade and dots, 0 to 1.
    pub stubble: f32,
    /// The hair's colour, showing through under the brows.
    pub brows: Vec3,
}

impl SkinLook {
    /// A skin from fairest (0) to deepest (1), its flush and lips to match.
    pub fn shade(depth: f32) -> SkinLook {
        let steps = [Vec3::new(0.74, 0.50, 0.40), Vec3::new(0.64, 0.40, 0.295), Vec3::new(0.50, 0.285, 0.185), Vec3::new(0.30, 0.150, 0.088), Vec3::new(0.135, 0.062, 0.036)];
        let at = depth.clamp(0.0, 1.0) * 4.0;
        let k = (at as usize).min(3);
        let tone = steps[k].lerp(steps[k + 1], at - k as f32);
        let deep = smooth(0.45, 1.0, depth);
        SkinLook { tone, warm: tone * Vec3::new(0.88, 0.80, 0.76), blood: tone * Vec3::new(0.84, 0.48, 0.48), lips: (tone * Vec3::new(0.74, 0.40, 0.43)).lerp(tone * Vec3::new(0.80, 0.52, 0.56), deep), freckles: 0.35 * (1.0 - deep), ..SkinLook::default() }
    }
}

impl Default for SkinLook {
    fn default() -> SkinLook {
        SkinLook { tone: Vec3::new(0.66, 0.415, 0.31), warm: Vec3::new(0.58, 0.335, 0.24), blood: Vec3::new(0.54, 0.19, 0.15), lips: Vec3::new(0.42, 0.125, 0.11), lip_color: 0.74, freckles: 0.35, moles: 0.35, blush: 0.32, liner: 0.85, shadow: 0.45, stubble: 0.0, brows: Vec3::new(0.05, 0.028, 0.018) }
    }
}

fn dice(x: i32, y: i32, z: i32, id: u32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x8da6_b343) ^ (y as u32).wrapping_mul(0xd816_3841) ^ (z as u32).wrapping_mul(0xcb1a_b31f) ^ id.wrapping_mul(0x9e37_79b9);
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    h ^ (h >> 15)
}

/// Smooth noise through space, 0 to 1.
fn cloud(p: Vec3, id: u32) -> f32 {
    let f = p.floor();
    let t = p - f;
    let t = t * t * (Vec3::splat(3.0) - 2.0 * t);
    let [x, y, z] = f.to_array().map(|v| v as i32);
    let at = |a: i32, b: i32, c: i32| dice(x + a, y + b, z + c, id) as f32 / u32::MAX as f32;
    let row = |b: i32, c: i32| at(0, b, c) + (at(1, b, c) - at(0, b, c)) * t.x;
    let flat = |c: i32| row(0, c) + (row(1, c) - row(0, c)) * t.y;
    flat(0) + (flat(1) - flat(0)) * t.z
}

fn clouds(p: Vec3, id: u32) -> f32 {
    (cloud(p, id) + cloud(p * 2.03, id + 1) * 0.55 + cloud(p * 4.1, id + 2) * 0.3) / 1.85
}

/// Spots strewn through space: how far the nearest is (in cells), and its own number 0 to 1.
fn spots(p: Vec3, id: u32) -> (f32, f32) {
    let f = p.floor();
    let mut best = (9.0f32, 0.0);
    for k in 0..27 {
        let c = f + Vec3::new((k % 3) as f32 - 1.0, (k / 3 % 3) as f32 - 1.0, (k / 9) as f32 - 1.0);
        let [x, y, z] = c.to_array().map(|v| v as i32);
        let u = |q: u32| dice(x, y, z, id + q) as f32 / u32::MAX as f32;
        let d = p.distance(c + Vec3::new(u(1), u(2), u(3)));
        if d < best.0 {
            best = (d, u(4));
        }
    }
    best
}

/// Paints one tile of the skin, `n` pixels a side, by where each pixel is on the resting body: no seam between tiles,
/// and as fine as `n` is large (4096 is about 260 pixels to the inch).
pub fn paint_skin(body: &Body, tile: (i32, i32), tris: &[[u32; 3]], look: &SkinLook, n: usize) -> Skin {
    let p = &body.parts[0];
    let mut on: Vec<(u32, [f32; 2])> = vec![(u32::MAX, [0.0; 2]); n * n];
    let (mut real, mut flat) = (0.0f32, 1e-12f32);
    for (k, t) in tris.iter().enumerate() {
        let [a, b, c] = t.map(|i| { let u = p.uv[i as usize]; Vec2::new(u.x - tile.0 as f32, 1.0 - (u.y - tile.1 as f32)) * n as f32 - 0.5 });
        let area = (b - a).perp_dot(c - a);
        let q = t.map(|i| p.rest[i as usize]);
        real += (q[1] - q[0]).cross(q[2] - q[0]).length();
        flat += area.abs() / (n * n) as f32;
        if area.abs() < 1e-9 {
            continue;
        }
        let (lo, hi) = (a.min(b).min(c).max(Vec2::ZERO), a.max(b).max(c).min(Vec2::splat(n as f32 - 1.0)));
        for y in lo.y.floor() as usize..=hi.y.ceil() as usize {
            for x in lo.x.floor() as usize..=hi.x.ceil() as usize {
                let d = Vec2::new(x as f32, y as f32) - a;
                let (u, v) = (d.perp_dot(c - a) / area, (b - a).perp_dot(d) / area);
                if u >= -0.02 && v >= -0.02 && u + v <= 1.02 && x < n && y < n {
                    on[y * n + x] = (k as u32, [u, v]);
                }
            }
        }
    }
    // a margin round every piece, so a far-off, blurred look never picks up the empty paper
    for _ in 0..(n / 256).max(3) {
        let old = on.clone();
        for y in 1..n - 1 {
            for x in 1..n - 1 {
                if old[y * n + x].0 == u32::MAX {
                    if let Some(k) = [y * n + x - 1, y * n + x + 1, (y - 1) * n + x, (y + 1) * n + x].into_iter().find(|k| old[*k].0 != u32::MAX) {
                        on[y * n + x] = old[k];
                    }
                }
            }
        }
    }
    let cover = (real / flat).sqrt();
    let step = cover / n as f32;
    // the face's own places, on the resting body: the eyes' middle, how far out they are
    let eye_x = body.parts.iter().filter(|p| p.eye).map(|p| (p.rest.iter().map(|q| q.x).sum::<f32>() / p.rest.len() as f32).abs()).fold(0.032, |_, x| x);
    let ear_z = body.parts.iter().filter(|p| p.eye).map(|p| p.rest.iter().map(|q| q.z).sum::<f32>() / p.rest.len() as f32).fold(0.11, |_, z| z) - 0.085;
    let eyes = body.parts.iter().filter(|p| p.eye).map(|p| p.rest[0].y).fold(1.5, |_, y| y);
    let pixel = |(k, [u, v]): (u32, [f32; 2])| -> (Vec3, f32, f32, f32, f32) {
        let t = tris[k as usize];
        let w = [1.0 - u - v, u, v];
        let mut at = Vec3::ZERO;
        let mut m = Paint::default();
        for (i, w) in t.iter().zip(w) {
            let q = body.paint[*i as usize];
            at += p.rest[*i as usize] * w;
            m = Paint { red: m.red + q.red * w, lip: m.lip + q.lip * w, face: m.face + q.face * w, thin: m.thin + q.thin * w, brow: m.brow + q.brow * w, open: m.open + q.open * w, lid: m.lid + q.lid * w };
        }
        let lip = smooth(0.25, 0.8, m.lip);
        let mut c = look.tone.lerp(look.warm, 0.22 + 0.45 * smooth(0.25, 0.75, clouds(at * 7.0, 11)));
        c = c.lerp(look.blood.lerp(look.tone, 0.45), 0.24 * smooth(0.50, 0.72, clouds(at * 60.0, 21)));
        c = c.lerp(look.tone * Vec3::new(1.05, 1.16, 1.24), 0.16 * smooth(0.48, 0.75, clouds(at * 30.0, 31)));
        c = c.lerp(look.blood, m.red * (0.24 + 0.26 * smooth(0.3, 0.7, clouds(at * 40.0, 41))));
        // freckles on the face, gathered where the sun falls, and a few moles anywhere
        let (d, id) = spots(at * 330.0, 51);
        c = c.lerp(look.tone * Vec3::new(0.60, 0.42, 0.34), look.freckles * m.face * (1.0 - lip) * smooth(0.55, 0.62, id) * (1.0 - smooth(0.05, 0.28, d)) * smooth(0.42, 0.62, clouds(at * 35.0, 61)) * smooth(-0.075, -0.045, at.y - eyes));
        let (d, id) = spots(at * 16.0, 71);
        c = c.lerp(Vec3::new(0.14, 0.055, 0.035), look.moles * smooth(0.72, 0.73, id) * (1.0 - smooth(0.012, 0.024, d)) * (1.0 - lip));
        // (up to a half: under the brows; above it: the scalp, darker for the hair it's full of)
        c = c.lerp(look.brows, smooth(0.0, 0.4, m.brow) * 0.20 + smooth(0.55, 1.0, m.brow) * 0.38);
        // blood nearer the surface: cheeks, the tip of the nose, a breath of it on the chin
        let side = Vec3::new(at.x.abs(), at.y - eyes, 0.0);
        let glow = |x: f32, y: f32, w: f32, h: f32| (-((side.x - x) / w).powi(2) - ((side.y - y) / h).powi(2)).exp();
        let flush = (glow(eye_x * 1.38, -0.036, 0.017, 0.012) + 0.55 * glow(0.0, -0.044, 0.013, 0.009) + 0.35 * glow(0.0, -0.112, 0.014, 0.010)) * m.face * (1.0 - lip);
        c = c.lerp(look.tone * Vec3::new(0.98, 0.56, 0.54), look.blush * 0.62 * flush);
        // stubble: jaw, chin and lip, up the side of the jaw to the ear, thin on the cheeks
        if look.stubble > 0.0 {
            let y = at.y - eyes;
            let top = -0.052 + 0.030 * smooth(0.030, 0.062, side.x) - 0.014 * (glow(0.034, -0.055, 0.016, 0.02));
            let grows = smooth(top + 0.010, top - 0.008, y) * smooth(-0.165, -0.125, y) * smooth(-0.002, 0.022, at.z - ear_z) * m.face * (1.0 - smooth(0.05, 0.4, m.lip)) * (1.0 - 0.6 * glow(0.0, -0.045, 0.008, 0.012));
            let (d, _) = spots(at * 1150.0, 131);
            let dot = 1.0 - smooth(0.12, 0.42, d);
            c = c.lerp(look.brows.lerp(look.tone, 0.35), look.stubble * grows * (0.38 + 0.62 * dot) * (0.7 + 0.5 * clouds(at * 70.0, 141)));
        }
        // the lids: shade over them, a dark line at the lashes
        c = c.lerp(look.tone * Vec3::new(0.52, 0.33, 0.30), look.shadow * smooth(0.10, 0.62, m.lid) * 0.75);
        c = c.lerp(Vec3::new(0.018, 0.011, 0.010), look.liner * smooth(0.70, 0.90, m.lid));
        // lips: finely lined up and down, and wetter
        let lines = cloud(at * Vec3::new(1500.0, 260.0, 500.0), 81);
        // (deeper toward the edge and the line where they meet, a little paler in the middle)
        let full = smooth(0.55, 1.0, m.lip);
        c = c.lerp(look.lips * (0.84 + 0.30 * lines) * (0.74 + 0.34 * full), lip * look.lip_color);
        c *= Vec3::new(0.16, 0.045, 0.035).lerp(Vec3::ONE, smooth(0.05, 0.55, m.open));
        let height = lip * 0.000_10 * lines + (1.0 - lip) * (0.000_035 * clouds(at * 420.0, 91) + 0.000_05 * clouds(at * 160.0, 95));
        let rough = (0.53 + 0.12 * smooth(0.35, 0.65, clouds(at * 22.0, 101)) + 0.06 * (cloud(at * 900.0, 111) - 0.5)) * (1.0 - 0.28 * full) - 0.05 * m.face;
        let rough = rough + (0.92 - rough) * (1.0 - smooth(0.30, 0.75, m.open));
        (c, height, rough, m.thin, 1.0 - lip * 0.85)
    };
    let (mut color, mut normal, mut orm) = (vec![255u8; n * n * 4], vec![128u8; n * n * 4], vec![255u8; n * n * 4]);
    let srgb = |x: f32| (if x <= 0.003_130_8 { x * 12.92 } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 } * 255.0 + 0.5) as u8;
    let rows = n.div_ceil(std::thread::available_parallelism().map_or(2, |x| x.get()));
    std::thread::scope(|go| {
        for (job, ((color, normal), orm)) in color.chunks_mut(rows * n * 4).zip(normal.chunks_mut(rows * n * 4)).zip(orm.chunks_mut(rows * n * 4)).enumerate() {
            let (on, pixel) = (&on, &pixel);
            go.spawn(move || {
                let row = |y: usize| -> Vec<Option<(Vec3, f32, f32, f32, f32)>> { on[y * n..(y + 1) * n].iter().map(|k| (k.0 != u32::MAX).then(|| pixel(*k))).collect() };
                let first = job * rows;
                let mut above = (first > 0).then(|| row(first - 1));
                let mut here = row(first);
                for y in first..(first + rows).min(n) {
                    let below = (y + 1 < n).then(|| row(y + 1));
                    for x in 0..n {
                        let i = ((y - first) * n + x) * 4;
                        let Some((c, h, rough, thin, grain)) = here[x] else {
                            color[i..i + 3].copy_from_slice(&look.tone.to_array().map(srgb));
                            normal[i + 2] = 255;
                            orm[i..i + 3].copy_from_slice(&[0, 110, 255]);
                            continue;
                        };
                        let side = |r: Option<&Vec<Option<(Vec3, f32, f32, f32, f32)>>>, x: Option<usize>| r.and_then(|r| r[x?]).map_or(h, |q| q.1);
                        let dx = side(Some(&here), (x + 1 < n).then_some(x + 1)) - side(Some(&here), x.checked_sub(1));
                        let dy = side(below.as_ref(), Some(x)) - side(above.as_ref(), Some(x));
                        let nn = Vec3::new(-dx / (2.0 * step), dy / (2.0 * step), 1.0).normalize().to_array();
                        let c = c.clamp(Vec3::ZERO, Vec3::ONE).to_array();
                        for k in 0..3 {
                            color[i + k] = srgb(c[k]);
                            normal[i + k] = ((nn[k] * 0.5 + 0.5) * 255.0 + 0.5) as u8;
                        }
                        orm[i..i + 3].copy_from_slice(&[thin, rough, grain].map(|v| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8));
                    }
                    if let Some(b) = below {
                        above = Some(std::mem::replace(&mut here, b));
                    }
                }
            });
        }
    });
    Skin { n, color, normal, orm, cover }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tiny body: two bones, four points, one body slider and one bone slider.
    fn tiny() -> Vec<u8> {
        let mut h = serde_json::to_vec(&serde_json::json!({"fields": ["body:waist", "bone:legs"], "bones": ["hips", "leg"], "parents": [-1, 0], "parts": [{"name": "body", "points": 4, "tris": 2}], "moves": [[{"n": 1, "scale": 0.0127 / 32767.0}], [{"n": 2, "scale": 0.1 / 32767.0}]]})).unwrap();
        while h.len() % 4 != 0 {
            h.push(b' ');
        }
        let mut b = b"HBORN4\0\0".to_vec();
        b.extend((h.len() as u32).to_le_bytes());
        b.extend(h);
        let f = |b: &mut Vec<u8>, v: &[f32]| v.iter().for_each(|x| b.extend(x.to_le_bytes()));
        f(&mut b, &[0.0, 1.0, 0.0, 0.0, 0.5, 0.0]); // joints
        f(&mut b, &[0.0; 6]); // the waist moves no joint
        f(&mut b, &[0.0, 0.1, 0.0, 0.0, 0.1, 0.0]); // longer legs lift both
        f(&mut b, &[0.0; 6]); // at ease: straight
        f(&mut b, &[0.0, 0.0, 0.0, 0.1, 1.0, 0.0, 0.0, 1.2, 0.0, -0.1, 1.0, 0.0]);
        [0u32, 1, 2, 0, 2, 3].iter().for_each(|i| b.extend(i.to_le_bytes()));
        f(&mut b, &[0.5, 0.1, 0.9, 0.5, 0.5, 0.9, 0.1, 0.5]); // the unwrap: a diamond in the first picture
        [0u32, 1, 2, 3].iter().for_each(|i| b.extend(i.to_le_bytes()));
        for bone in [1u8, 0, 0, 0] {
            b.extend([bone, 0, 0, 0]);
        }
        for _ in 0..4 {
            [65535u16, 0, 0, 0].iter().for_each(|w| b.extend(w.to_le_bytes()));
        }
        b.extend([0u8, 0, 0, 0, 0, 255, 0].repeat(4));
        b.extend(1u32.to_le_bytes());
        [32767i16, 0, 0].iter().for_each(|x| b.extend(x.to_le_bytes()));
        b.extend([0u8; 2]);
        [1u32, 2].iter().for_each(|i| b.extend(i.to_le_bytes()));
        [0i16, 32767, 0, 0, 32767, 0].iter().for_each(|x| b.extend(x.to_le_bytes()));
        b
    }

    #[test]
    fn a_slider_moves_its_own_place_by_inches_and_nothing_else() {
        let body = Body::read(&tiny()).unwrap();
        let mut s = body.shape();
        assert!(body.set(&mut s, "body:waist", 1.0));
        assert!(!body.set(&mut s, "body:tail", 1.0));
        let v = body.points(0, &s, &[]);
        assert!((v[1].x - 0.1 - INCH).abs() < 1e-5, "{}", v[1].x);
        assert_eq!(v[2], body.parts[0].rest[2]);
        assert_eq!(v[3], body.parts[0].rest[3]);
    }

    #[test]
    fn a_turned_bone_swings_from_its_own_joint_wherever_the_slider_put_it() {
        let body = Body::read(&tiny()).unwrap();
        let mut s = body.shape();
        body.set(&mut s, "bone:legs", 0.1);
        let v = body.points(0, &s, &[Quat::IDENTITY, Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)]);
        // the foot hangs 0.6 below the leg's joint, now at 0.6: a quarter turn about x swings it to z -0.6
        assert!((v[0] - Vec3::new(0.0, 0.6, -0.6)).length() < 1e-5, "{}", v[0]);
        assert!((v[2].y - 1.3).abs() < 1e-5);
    }

    #[test]
    fn a_cut_short_or_wrong_file_says_so() {
        let b = tiny();
        assert!(Body::read(b"nonsense").is_err());
        for n in (0..b.len()).step_by(7) {
            assert!(Body::read(&b[..n]).is_err(), "{n}");
        }
    }

    #[test]
    fn painted_skin_fills_its_tile_and_measures_itself() {
        let body = Body::read(&tiny()).unwrap();
        let tiles = body.tiles();
        assert_eq!((tiles.len(), tiles[0].0, tiles[0].1.len()), (1, (0, 0), 2));
        let s = paint_skin(&body, tiles[0].0, &tiles[0].1, &SkinLook::default(), 64);
        // 0.12 square metres of body on 0.32 of the picture
        assert!((s.cover - (0.12f32 / 0.32).sqrt()).abs() < 1e-3, "{}", s.cover);
        let red = |x: usize, y: usize| i32::from(s.color[(y * 64 + x) * 4]) - i32::from(s.color[(y * 64 + x) * 4 + 2]);
        assert!(red(32, 32) > 30 && red(32, 12) > 30);
        assert!(s.normal.chunks(4).all(|c| c[2] > 128));
        let m = Body::piece(&body.mesh(0, &body.shape(), &[]), tiles[0].0, &tiles[0].1);
        assert_eq!((m.vertices.len(), m.indices.len()), (4, 6));
        assert!((m.vertices[0].uv[1] - 0.9).abs() < 1e-6, "the picture's top is up");
    }

    /// The real file, when it's here (it isn't kept in this repo): `BORN=/path/woman.born cargo test`.
    #[test]
    fn the_real_body_keeps_its_promises() {
        let Ok(path) = std::env::var("BORN") else { return };
        let body = Body::read(&std::fs::read(path).unwrap()).unwrap();
        let rest = body.points(0, &body.shape(), &[]);
        let h = body.height(&body.shape());
        for name in body.moves.iter().filter(|m| m.starts_with("body:")) {
            let mut s = body.shape();
            body.set(&mut s, name, 0.5);
            let far = body.points(0, &s, &[]).iter().zip(&rest).map(|(a, b)| a.distance(*b)).fold(0.0, f32::max) / INCH;
            assert!(far > 0.4 && far < 3.0, "{name} moved {far} in");
            assert!((body.height(&s) - h).abs() < 0.4, "{name} changed the height");
        }
        let mut s = body.shape();
        body.set(&mut s, "bone:legs", 0.06);
        assert!(body.height(&s) > h + 1.0);
    }
}
