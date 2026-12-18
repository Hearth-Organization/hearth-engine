//! Face sculpting and expression authoring (UE 5.8's MetaHuman face sculpt tools, our own way): brushes that shape
//! a face mesh by hand, and expressions (smile, blink, a sneer) made by sculpting them and kept as face shapes that
//! mix by strength.
//!
//! A sculpt is a layer of moves over the mesh as it was (`Sculpt::offsets`), so it can be saved, undone stroke by
//! stroke, mixed down or thrown away; the mesh itself is never lost. Brushes: Grab (pull the surface along with the
//! mouse), Inflate (swell along the surface's facing; negative to shrink), Smooth (even out bumps), Flatten (press
//! toward the average plane), Pinch (draw toward the brush's middle). Each has a radius, a strength and a soft edge,
//! and can mirror across the face's middle (x = 0) so both sides change together.
//!
//! Expressions: what's sculpted becomes a named face shape (`capture`), mirrored to the other side for left and right
//! pairs (`mirror`: "blinkLeft" from "blinkRight"), and mixed back by strength (`apply`), as glTF morph targets.

use glam::Vec3;
use hearth_assets::MorphTarget;
use hearth_render::MeshData;

/// A brush's kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Brush {
    Grab,
    Inflate,
    Smooth,
    Flatten,
    Pinch,
}

/// One stroke's settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    pub brush: Brush,
    /// Where on (or near) the surface, in the mesh's space.
    pub at: Vec3,
    /// How far it reaches (metres) and how hard (Grab: how far it pulls, as `pull`).
    pub radius: f32,
    pub strength: f32,
    /// For Grab: the move.
    pub pull: Vec3,
    /// Both sides of the face at once (mirrored across x = 0).
    pub mirror: bool,
}

/// A sculpt layer over one mesh part.
#[derive(Clone, Debug, PartialEq)]
pub struct Sculpt {
    pub base: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    /// Each vertex's move from `base`.
    pub offsets: Vec<Vec3>,
    /// Each vertex's neighbours (along the mesh's edges): for smoothing.
    neighbours: Vec<Vec<u32>>,
    /// Earlier strokes' offsets (undo), at most `UNDO` kept.
    undo: Vec<Vec<Vec3>>,
    redo: Vec<Vec<Vec3>>,
}

const UNDO: usize = 64;

/// How much of a brush reaches a point this far from its middle (1 at the middle, 0 at the edge, smooth between).
pub fn falloff(distance: f32, radius: f32) -> f32 {
    if radius <= 0.0 || distance >= radius {
        return 0.0;
    }
    let x = distance / radius;
    let k = 1.0 - x * x;
    k * k
}

impl Sculpt {
    pub fn new(mesh: &MeshData) -> Sculpt {
        let base: Vec<Vec3> = mesh.vertices.iter().map(|v| Vec3::from(v.pos)).collect();
        let normals = mesh.vertices.iter().map(|v| Vec3::from(v.normal)).collect();
        let mut neighbours = vec![Vec::new(); base.len()];
        for t in mesh.indices.as_chunks::<3>().0 {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                if !neighbours[a as usize].contains(&b) {
                    neighbours[a as usize].push(b);
                }
                if !neighbours[b as usize].contains(&a) {
                    neighbours[b as usize].push(a);
                }
            }
        }
        // Corners at the same place (seams) count as neighbours too, so a seam smooths with its other side.
        Sculpt { offsets: vec![Vec3::ZERO; base.len()], base, normals, neighbours, undo: Vec::new(), redo: Vec::new() }
    }

    /// Where each vertex is now.
    pub fn positions(&self) -> Vec<Vec3> {
        self.base.iter().zip(&self.offsets).map(|(b, o)| *b + *o).collect()
    }

    /// One stroke of a brush (undoable as one step).
    pub fn stroke(&mut self, s: &Stroke) {
        self.undo.push(self.offsets.clone());
        if self.undo.len() > UNDO {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.dab(s, s.at, s.pull);
        // Mirrored (unless it's on the middle line, where it's already its own mirror).
        if s.mirror && s.at.x.abs() > 1e-4 {
            let flip = |v: Vec3| Vec3::new(-v.x, v.y, v.z);
            self.dab(s, flip(s.at), flip(s.pull));
        }
    }

    fn dab(&mut self, s: &Stroke, at: Vec3, pull: Vec3) {
        let now = self.positions();
        let hit: Vec<(usize, f32)> = now.iter().enumerate().filter_map(|(i, p)| {
            let k = falloff(p.distance(at), s.radius);
            (k > 0.0).then_some((i, k))
        }).collect();
        if hit.is_empty() {
            return;
        }
        match s.brush {
            Brush::Grab => {
                for &(i, k) in &hit {
                    self.offsets[i] += pull * k * s.strength.clamp(0.0, 1.0);
                }
            }
            Brush::Inflate => {
                for &(i, k) in &hit {
                    self.offsets[i] += self.normals[i] * (k * s.strength * s.radius * 0.25);
                }
            }
            Brush::Smooth => {
                let moved: Vec<(usize, Vec3)> = hit
                    .iter()
                    .filter(|(i, _)| !self.neighbours[*i].is_empty())
                    .map(|&(i, k)| {
                        let n = &self.neighbours[i];
                        let avg = n.iter().map(|&j| now[j as usize]).sum::<Vec3>() / n.len() as f32;
                        (i, (avg - now[i]) * (k * s.strength.clamp(0.0, 1.0)))
                    })
                    .collect();
                for (i, d) in moved {
                    self.offsets[i] += d;
                }
            }
            Brush::Flatten => {
                let total: f32 = hit.iter().map(|h| h.1).sum();
                let centre = hit.iter().map(|&(i, k)| now[i] * k).sum::<Vec3>() / total;
                let normal = hit.iter().map(|&(i, k)| self.normals[i] * k).sum::<Vec3>().normalize_or(Vec3::Z);
                for &(i, k) in &hit {
                    let d = (now[i] - centre).dot(normal);
                    self.offsets[i] -= normal * d * (k * s.strength.clamp(0.0, 1.0));
                }
            }
            Brush::Pinch => {
                for &(i, k) in &hit {
                    let towards = (at - now[i]).reject_from(self.normals[i]);
                    self.offsets[i] += towards * (k * s.strength.clamp(0.0, 1.0) * 0.5);
                }
            }
        }
    }

    pub fn undo(&mut self) -> bool {
        match self.undo.pop() {
            Some(o) => {
                self.redo.push(std::mem::replace(&mut self.offsets, o));
                true
            }
            None => false,
        }
    }

    pub fn redo(&mut self) -> bool {
        match self.redo.pop() {
            Some(o) => {
                self.undo.push(std::mem::replace(&mut self.offsets, o));
                true
            }
            None => false,
        }
    }

    /// The sculpt as a face shape (each vertex's move; normals' change worked out from the moved surface).
    pub fn capture(&self, mesh: &MeshData) -> MorphTarget {
        let moved = self.positions();
        let before = normals_of(&self.base, &mesh.indices);
        let after = normals_of(&moved, &mesh.indices);
        MorphTarget { positions: self.offsets.iter().map(|o| o.to_array()).collect(), normals: after.iter().zip(&before).map(|(a, b)| (*a - *b).to_array()).collect() }
    }

    /// Starts again from the mesh as it was (offsets cleared; undoable).
    pub fn clear(&mut self) {
        self.undo.push(std::mem::replace(&mut self.offsets, vec![Vec3::ZERO; self.base.len()]));
        self.redo.clear();
    }

    /// The mesh with the sculpt in it, normals worked out again.
    pub fn mesh(&self, mesh: &MeshData) -> MeshData {
        let moved = self.positions();
        let normals = normals_of(&moved, &mesh.indices);
        let mut out = mesh.clone();
        for ((v, p), n) in out.vertices.iter_mut().zip(&moved).zip(&normals) {
            v.pos = p.to_array();
            v.normal = n.to_array();
        }
        out
    }
}

/// Each vertex's facing from its triangles (area-weighted).
pub fn normals_of(points: &[Vec3], indices: &[u32]) -> Vec<Vec3> {
    let mut n = vec![Vec3::ZERO; points.len()];
    for t in indices.as_chunks::<3>().0 {
        let (a, b, c) = (points[t[0] as usize], points[t[1] as usize], points[t[2] as usize]);
        let f = (b - a).cross(c - a);
        for &i in t {
            n[i as usize] += f;
        }
    }
    n.into_iter().map(|v| v.normalize_or(Vec3::Z)).collect()
}

/// Each vertex's mirror image across x = 0 (the nearest vertex to it, flipped; itself on the middle line).
pub fn mirror_map(points: &[Vec3]) -> Vec<usize> {
    // A grid of buckets so a face of tens of thousands of corners maps in a moment.
    let cell = {
        let (lo, hi) = points.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(a, b), p| (a.min(*p), b.max(*p)));
        ((hi - lo).max_element() / 64.0).max(1e-4)
    };
    let key = |p: Vec3| ((p.x / cell).floor() as i32, (p.y / cell).floor() as i32, (p.z / cell).floor() as i32);
    let mut grid: std::collections::HashMap<(i32, i32, i32), Vec<usize>> = std::collections::HashMap::new();
    for (i, p) in points.iter().enumerate() {
        grid.entry(key(*p)).or_default().push(i);
    }
    points
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let q = Vec3::new(-p.x, p.y, p.z);
            let (kx, ky, kz) = key(q);
            let mut best = (i, f32::MAX);
            for r in 0..4 {
                for dx in -r..=r {
                    for dy in -r..=r {
                        for dz in -r..=r {
                            for &j in grid.get(&(kx + dx, ky + dy, kz + dz)).map(|v| v.as_slice()).unwrap_or(&[]) {
                                let d = points[j].distance_squared(q);
                                if d < best.1 {
                                    best = (j, d);
                                }
                            }
                        }
                    }
                }
                if best.1 < f32::MAX {
                    break;
                }
            }
            best.0
        })
        .collect()
}

/// A face shape for the other side: each vertex takes its mirror's move, flipped across x.
pub fn mirror(shape: &MorphTarget, map: &[usize]) -> MorphTarget {
    let flip = |v: [f32; 3]| [-v[0], v[1], v[2]];
    let get = |list: &[[f32; 3]], j: usize| list.get(j).copied().unwrap_or([0.0; 3]);
    MorphTarget { positions: map.iter().map(|&j| flip(get(&shape.positions, j))).collect(), normals: map.iter().map(|&j| flip(get(&shape.normals, j))).collect() }
}

/// The mesh with face shapes mixed in by strength (as `MeshAsset::shaped` does when it's drawn).
pub fn apply(mesh: &MeshData, shapes: &[(&MorphTarget, f32)]) -> MeshData {
    let mut out = mesh.clone();
    for (shape, w) in shapes {
        for (v, d) in out.vertices.iter_mut().zip(&shape.positions) {
            for a in 0..3 {
                v.pos[a] += d[a] * *w;
            }
        }
    }
    let pts: Vec<Vec3> = out.vertices.iter().map(|v| Vec3::from(v.pos)).collect();
    for (v, n) in out.vertices.iter_mut().zip(normals_of(&pts, &out.indices)) {
        v.normal = n.to_array();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ball() -> MeshData {
        let mut m = hearth_render::shapes::sphere(24, 32);
        for v in &mut m.vertices {
            v.pos = (Vec3::from(v.pos).normalize() * 0.1).to_array();
        }
        m
    }

    #[test]
    fn brushes_shape_only_within_their_reach_mirror_and_undo() {
        let m = ball();
        let mut s = Sculpt::new(&m);
        let nose = Vec3::new(0.0, 0.0, 0.1);
        s.stroke(&Stroke { brush: Brush::Inflate, at: nose, radius: 0.04, strength: 1.0, pull: Vec3::ZERO, mirror: false });
        let p = s.positions();
        let (near, far) = (p.iter().enumerate().max_by(|a, b| a.1.z.total_cmp(&b.1.z)).unwrap().0, p.iter().enumerate().min_by(|a, b| a.1.z.total_cmp(&b.1.z)).unwrap().0);
        assert!(p[near].length() > 0.1 + 0.005, "swollen at the brush: {}", p[near].length());
        assert!((p[far].length() - 0.1).abs() < 1e-5, "untouched out of reach");
        // A grab on the left cheek, mirrored: the right cheek moves the mirrored way.
        let cheek = Vec3::new(0.07, 0.0, 0.07);
        s.stroke(&Stroke { brush: Brush::Grab, at: cheek, radius: 0.03, strength: 1.0, pull: Vec3::new(0.01, 0.01, 0.0), mirror: true });
        let o = &s.offsets;
        // The biggest move on each side (the ball's seam doubles some corners on one side, so not sums).
        let most = |side: f32| (0..o.len()).filter(|&i| s.base[i].x * side > 0.05 && s.base[i].z > 0.05).map(|i| o[i]).max_by(|a, b| a.length().total_cmp(&b.length())).unwrap_or(Vec3::ZERO);
        let (left, right) = (most(1.0), most(-1.0));
        assert!(left.x > 0.0 && right.x < 0.0 && (left.y - right.y).abs() < left.y.abs() * 0.2, "mirrored: {left:?} {right:?}");
        // Undo the grab, then the swelling; redo comes back.
        assert!(s.undo());
        assert!(s.offsets.iter().all(|o| o.x.abs() < 1e-6 || o.z > 0.0));
        assert!(s.undo());
        assert!(s.offsets.iter().all(|o| o.length() < 1e-9), "back to the mesh as it was");
        assert!(!s.undo(), "nothing more to undo");
        assert!(s.redo());
        assert!(s.positions()[near].length() > 0.105);
    }

    #[test]
    fn smoothing_evens_out_a_bump_and_flatten_presses_to_a_plane() {
        let m = ball();
        let mut s = Sculpt::new(&m);
        let at = Vec3::new(0.0, 0.1, 0.0);
        s.stroke(&Stroke { brush: Brush::Inflate, at, radius: 0.02, strength: 2.0, pull: Vec3::ZERO, mirror: false });
        let bump = |s: &Sculpt| s.positions().iter().map(|p| p.length()).fold(0.0f32, f32::max);
        let before = bump(&s);
        for _ in 0..10 {
            s.stroke(&Stroke { brush: Brush::Smooth, at, radius: 0.04, strength: 1.0, pull: Vec3::ZERO, mirror: false });
        }
        assert!(bump(&s) < before - 0.002, "smoothed down: {} from {before}", bump(&s));
        let mut f = Sculpt::new(&m);
        f.stroke(&Stroke { brush: Brush::Flatten, at: Vec3::new(0.0, 0.0, -0.1), radius: 0.05, strength: 1.0, pull: Vec3::ZERO, mirror: false });
        let spread: Vec<f32> = f.positions().iter().filter(|p| p.z < -0.095).map(|p| p.z).collect();
        let (lo, hi) = spread.iter().fold((f32::MAX, f32::MIN), |(a, b), z| (a.min(*z), b.max(*z)));
        assert!(hi - lo < 0.004, "the bottom pressed nearly flat: {lo}..{hi}");
    }

    #[test]
    fn an_expression_is_captured_mirrored_and_mixed_by_strength() {
        let m = ball();
        let mut s = Sculpt::new(&m);
        // "smileLeft": the left mouth corner pulled up and back.
        s.stroke(&Stroke { brush: Brush::Grab, at: Vec3::new(0.04, -0.03, 0.085), radius: 0.03, strength: 1.0, pull: Vec3::new(0.005, 0.012, -0.004), mirror: false });
        let left = s.capture(&m);
        let map = mirror_map(&s.base);
        let right = mirror(&left, &map);
        let moved = |t: &MorphTarget, side: f32| t.positions.iter().zip(&s.base).filter(|(_, b)| b.x * side > 0.01).map(|(d, _)| Vec3::from(*d).length()).sum::<f32>();
        assert!(moved(&left, 1.0) > 0.0 && moved(&left, -1.0) < 1e-6, "the left shape moves only the left");
        assert!((moved(&right, -1.0) - moved(&left, 1.0)).abs() < moved(&left, 1.0) * 0.05, "the mirrored one moves the right as much");
        // Half strength moves half as far.
        let half = apply(&m, &[(&left, 0.5)]);
        let full = apply(&m, &[(&left, 1.0)]);
        let i = left.positions.iter().enumerate().max_by(|a, b| Vec3::from(*a.1).length().total_cmp(&Vec3::from(*b.1).length())).unwrap().0;
        let (d_half, d_full) = (Vec3::from(half.vertices[i].pos) - s.base[i], Vec3::from(full.vertices[i].pos) - s.base[i]);
        assert!((d_half * 2.0 - d_full).length() < 1e-6);
        assert!(map.iter().enumerate().all(|(i, &j)| (s.base[j] - Vec3::new(-s.base[i].x, s.base[i].y, s.base[i].z)).length() < 0.01), "every corner finds its mirror");
    }
}
