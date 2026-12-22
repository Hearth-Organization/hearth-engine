//! Hearthborn's bodies: a detailed body whose sliders each move one place by a known size, starting faces, and a
//! skeleton to stand and bend it. Read from a `.born` file (baked by hearth-workspace's body generator from Blender
//! Studio's CC0 bodies and Google's GNM Body, Apache 2.0). Metres, Y up, facing +Z.

use glam::{Mat4, Quat, Vec3};
use hearth_render::{MeshData, Vertex};
use serde_json::Value;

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
    pub brow: f32,
}

pub struct Body {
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
        if r.take(8)? != b"HBORN1\0\0" {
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
            let part = Part { name: p["name"].as_str().unwrap_or("").into(), rest: r.points(np)?, tris: threes(&r.list(nt * 3, u32::from_le_bytes)?), bones: fours(&r.list(np * 4, |b: [u8; 1]| b[0])?), weights: fours(&r.list(np * 4, u16::from_le_bytes)?), moves: Vec::new() };
            if part.tris.iter().flatten().any(|i| *i as usize >= np) || part.bones.iter().flatten().any(|b| *b as usize >= nb) {
                return Err("the body file points outside itself".into());
            }
            parts.push(part);
        }
        let skin = parts.first().ok_or("the body file has no skin")?.rest.len();
        let q = r.list(skin * 5, |b: [u8; 1]| f32::from(b[0]) / 255.0)?;
        let paint = q.chunks_exact(5).map(|c| Paint { red: c[0], lip: c[1], face: c[2], thin: c[3], brow: c[4] }).collect();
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
        Ok(Body { parts, paint, moves, bones, parents, joints, joint_moves, stand })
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

    /// A part ready to draw; each point's picture coordinates are the resting body's own (x, y), so nothing slides.
    pub fn mesh(&self, part: usize, s: &Shape, turns: &[Quat]) -> MeshData {
        let v = self.points(part, s, turns);
        let p = &self.parts[part];
        let mut n = vec![Vec3::ZERO; v.len()];
        for t in &p.tris {
            let [a, b, c] = t.map(|i| v[i as usize]);
            let f = (b - a).cross(c - a);
            for i in t {
                n[*i as usize] += f;
            }
        }
        MeshData { vertices: v.iter().zip(&n).zip(&p.rest).map(|((v, n), r)| Vertex { pos: v.to_array(), normal: n.normalize_or(Vec3::Z).to_array(), uv: [r.x, r.y] }).collect(), indices: p.tris.iter().flatten().copied().collect(), ..MeshData::default() }
    }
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
        let mut b = b"HBORN1\0\0".to_vec();
        b.extend((h.len() as u32).to_le_bytes());
        b.extend(h);
        let f = |b: &mut Vec<u8>, v: &[f32]| v.iter().for_each(|x| b.extend(x.to_le_bytes()));
        f(&mut b, &[0.0, 1.0, 0.0, 0.0, 0.5, 0.0]); // joints
        f(&mut b, &[0.0; 6]); // the waist moves no joint
        f(&mut b, &[0.0, 0.1, 0.0, 0.0, 0.1, 0.0]); // longer legs lift both
        f(&mut b, &[0.0; 6]); // at ease: straight
        f(&mut b, &[0.0, 0.0, 0.0, 0.1, 1.0, 0.0, 0.0, 1.2, 0.0, -0.1, 1.0, 0.0]);
        [0u32, 1, 2, 0, 2, 3].iter().for_each(|i| b.extend(i.to_le_bytes()));
        for bone in [1u8, 0, 0, 0] {
            b.extend([bone, 0, 0, 0]);
        }
        for _ in 0..4 {
            [65535u16, 0, 0, 0].iter().for_each(|w| b.extend(w.to_le_bytes()));
        }
        b.extend([0u8; 20]);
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
