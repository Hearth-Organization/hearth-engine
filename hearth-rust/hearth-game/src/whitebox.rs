//! Grey-box modelling (WhiteBox): a shape made of flat faces that the editor pushes, pulls and extrudes, for
//! blocking out rooms and corridors. Saved in levels as its points and faces; drawn and made solid like any wall.

use glam::Vec3;
use hearth_physics::{Body, Shape, ShapeKind};
use hearth_render::{Material, MeshData, MeshId, Renderer, Vertex};
use hearth_world::{Entity, Transform, World};
use serde::{Deserialize, Serialize};

use crate::models::FromModel;
use crate::Model;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WhiteBox {
    pub points: Vec<[f32; 3]>,
    /// Each face's corners, anticlockwise seen from outside.
    pub faces: Vec<Vec<u32>>,
    pub color: [f32; 4],
    /// Walls you can't walk through.
    pub solid: bool,
}

impl Default for WhiteBox {
    fn default() -> WhiteBox {
        WhiteBox::cube(Vec3::ONE)
    }
}

impl WhiteBox {
    /// A box this size, sitting on the ground (its bottom at the entity).
    pub fn cube(size: Vec3) -> WhiteBox {
        let h = size * 0.5;
        let p = |x: f32, y: f32, z: f32| [x * h.x, y * h.y, (z + 1.0) * h.z];
        let points = vec![p(-1., -1., -1.), p(1., -1., -1.), p(1., 1., -1.), p(-1., 1., -1.), p(-1., -1., 1.), p(1., -1., 1.), p(1., 1., 1.), p(-1., 1., 1.)];
        let faces = vec![vec![0, 3, 2, 1], vec![4, 5, 6, 7], vec![0, 1, 5, 4], vec![2, 3, 7, 6], vec![1, 2, 6, 5], vec![3, 0, 4, 7]];
        WhiteBox { points, faces, color: [0.75, 0.75, 0.72, 1.0], solid: true }
    }

    fn point(&self, i: u32) -> Vec3 {
        Vec3::from(self.points[i as usize])
    }

    /// Which way a face looks (Newell's method: right for any flat face).
    pub fn normal(&self, face: usize) -> Vec3 {
        let f = &self.faces[face];
        let mut n = Vec3::ZERO;
        for k in 0..f.len() {
            let (a, b) = (self.point(f[k]), self.point(f[(k + 1) % f.len()]));
            n += Vec3::new((a.y - b.y) * (a.z + b.z), (a.z - b.z) * (a.x + b.x), (a.x - b.x) * (a.y + b.y));
        }
        n.normalize_or_zero()
    }

    pub fn center(&self, face: usize) -> Vec3 {
        let f = &self.faces[face];
        f.iter().map(|&i| self.point(i)).sum::<Vec3>() / f.len().max(1) as f32
    }

    /// Moves a face along the way it looks (the faces around it stretch).
    pub fn push(&mut self, face: usize, by: f32) {
        if face >= self.faces.len() {
            return;
        }
        let d = self.normal(face) * by;
        for &i in &self.faces[face].clone() {
            let p = self.point(i) + d;
            self.points[i as usize] = p.into();
        }
    }

    /// Pulls a face out (or in) and puts new faces around it, like pulling a room out of a wall. Returns the new
    /// side faces.
    pub fn extrude(&mut self, face: usize, by: f32) -> Vec<usize> {
        if face >= self.faces.len() {
            return Vec::new();
        }
        let d = self.normal(face) * by;
        let ring = self.faces[face].clone();
        let new: Vec<u32> = ring
            .iter()
            .map(|&i| {
                self.points.push((self.point(i) + d).into());
                (self.points.len() - 1) as u32
            })
            .collect();
        let mut sides = Vec::new();
        for k in 0..ring.len() {
            let n = (k + 1) % ring.len();
            self.faces.push(vec![ring[k], ring[n], new[n], new[k]]);
            sides.push(self.faces.len() - 1);
        }
        self.faces[face] = new;
        sides
    }

    /// Makes a face smaller (or bigger) around its middle, keeping it flat.
    pub fn scale_face(&mut self, face: usize, by: f32) {
        if face >= self.faces.len() {
            return;
        }
        let c = self.center(face);
        for &i in &self.faces[face].clone() {
            let p = c + (self.point(i) - c) * by;
            self.points[i as usize] = p.into();
        }
    }

    /// Triangles to draw: each face flat, with a box-projected pattern (one tile a metre).
    pub fn mesh(&self) -> MeshData {
        let mut m = MeshData::default();
        for (fi, f) in self.faces.iter().enumerate() {
            if f.len() < 3 {
                continue;
            }
            let n = self.normal(fi);
            let a = n.abs();
            let uv = |p: Vec3| if a.z >= a.x && a.z >= a.y { [p.x, p.y] } else if a.x >= a.y { [p.y, p.z] } else { [p.x, p.z] };
            let base = m.vertices.len() as u32;
            for &i in f {
                let p = self.point(i);
                m.vertices.push(Vertex { pos: p.into(), normal: n.into(), uv: uv(p) });
            }
            for k in 1..f.len() as u32 - 1 {
                m.indices.extend([base, base + k, base + k + 1]);
            }
        }
        m
    }

    /// The face a ray (in the shape's own space) hits first, and how far along.
    pub fn ray(&self, from: Vec3, dir: Vec3) -> Option<(usize, f32)> {
        let mut best: Option<(usize, f32)> = None;
        for (fi, f) in self.faces.iter().enumerate() {
            for k in 1..f.len().saturating_sub(1) {
                if let Some(t) = tri(from, dir, self.point(f[0]), self.point(f[k]), self.point(f[k + 1])) {
                    if best.is_none_or(|(_, b)| t < b) {
                        best = Some((fi, t));
                    }
                }
            }
        }
        best
    }

    /// The size of the whole shape (lowest and highest corners).
    pub fn bounds(&self) -> (Vec3, Vec3) {
        self.points.iter().map(|p| Vec3::from(*p)).fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(lo, hi), p| (lo.min(p), hi.max(p)))
    }
}

fn tri(o: Vec3, d: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Option<f32> {
    let (e1, e2) = (b - a, c - a);
    let p = d.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-8 {
        return None;
    }
    let s = o - a;
    let u = s.dot(p) / det;
    let q = s.cross(e1);
    let v = d.dot(q) / det;
    let t = e2.dot(q) / det;
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && t > 0.0).then_some(t)
}

/// What a grey box was last built from (so it's only rebuilt when it changes).
#[derive(Clone, Debug, PartialEq)]
pub struct BuiltWhiteBox(pub WhiteBox, pub MeshId);

/// The solid part of a grey box (physics bodies can't have parents, so it sits on its own).
#[derive(Clone, Copy, Debug)]
pub struct WhiteBoxSolid(pub Entity);

/// Draws and makes solid every grey box that changed.
pub fn build(world: &mut World, renderer: &mut Renderer) -> Vec<String> {
    let mut notes = Vec::new();
    let boxes: Vec<(Entity, WhiteBox)> = world.query::<WhiteBox>().map(|(e, b)| (e, b.clone())).collect();
    for (e, b) in boxes {
        let at = world.get::<Transform>(e).copied().unwrap_or_default();
        let solids: Vec<Entity> = world.query::<WhiteBoxSolid>().filter(|(_, s)| s.0 == e).map(|(x, _)| x).collect();
        // Its solid part follows it when it's moved.
        for &s in &solids {
            if let Some(t) = world.get_mut::<Transform>(s) {
                *t = at;
            }
        }
        if world.get::<BuiltWhiteBox>(e).is_some_and(|built| built.0 == b) {
            continue;
        }
        if let Some(old) = world.get::<BuiltWhiteBox>(e).map(|x| x.1) {
            renderer.remove_mesh(old);
        }
        for s in solids {
            world.despawn(s);
        }
        let mesh = b.mesh();
        let id = match renderer.add_mesh(&mesh) {
            Ok(id) => id,
            Err(err) => {
                notes.push(format!("grey box: {err}"));
                continue;
            }
        };
        world.insert(e, BuiltWhiteBox(b.clone(), id));
        world.insert(e, Model { mesh: id, material: Material { color: b.color, roughness: 0.85, ..Material::default() } });
        if b.solid && !world.has::<Body>(e) {
            let solid = world.spawn_named("Grey box solid", at);
            world.insert(solid, FromModel);
            world.insert(solid, WhiteBoxSolid(e));
            world.insert(solid, Body::Fixed);
            let vertices = mesh.vertices.iter().map(|v| Vec3::from(v.pos)).collect();
            let triangles = mesh.indices.as_chunks::<3>().0.to_vec();
            world.insert(solid, Shape::new(ShapeKind::Mesh { vertices, triangles }));
        }
    }
    // A grey box that's gone takes its solid part with it.
    let orphans: Vec<Entity> = world.query::<WhiteBoxSolid>().filter(|(_, s)| !world.has::<WhiteBox>(s.0)).map(|(x, _)| x).collect();
    for o in orphans {
        world.despawn(o);
    }
    notes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_is_pushed_extruded_and_hit() {
        let mut b = WhiteBox::cube(Vec3::new(2.0, 2.0, 2.0));
        assert_eq!(b.faces.len(), 6);
        assert!((b.normal(1) - Vec3::Z).length() < 1e-5, "face 1 is the top");
        assert!((b.normal(2) + Vec3::Y).length() < 1e-5, "face 2 looks to -y");
        assert_eq!(b.bounds(), (Vec3::new(-1.0, -1.0, 0.0), Vec3::new(1.0, 1.0, 2.0)));
        b.push(1, 1.0);
        assert_eq!(b.bounds().1.z, 3.0, "the top went up a metre");
        let sides = b.extrude(4, 2.0);
        assert_eq!(sides.len(), 4);
        assert_eq!(b.faces.len(), 10);
        assert_eq!(b.bounds().1.x, 3.0, "pulled two metres out to +x");
        for f in 0..b.faces.len() {
            let n = b.normal(f);
            let out = b.center(f) - Vec3::new(0.0, 0.0, 1.5);
            assert!(n.length() > 0.99, "face {f} has a direction");
            // Every face looks away from the middle of the original box (for this simple shape).
            assert!(n.dot(out) > 0.0 || f >= 6, "face {f} faces out");
        }
        let (face, t) = b.ray(Vec3::new(10.0, 0.0, 1.0), -Vec3::X).unwrap();
        assert_eq!(face, 4, "the pulled-out end is hit first");
        assert!((t - 7.0).abs() < 1e-4);
        let m = b.mesh();
        assert_eq!(m.indices.len(), 10 * 6);
        b.scale_face(4, 0.5);
        assert!(b.bounds().1.x == 3.0);
        let roundtrip: WhiteBox = serde_json::from_value(serde_json::to_value(&b).unwrap()).unwrap();
        assert_eq!(roundtrip, b);
    }
}
