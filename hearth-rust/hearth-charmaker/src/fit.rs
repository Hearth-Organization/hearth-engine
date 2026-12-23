//! Fitting an outfit to a body it wasn't cut for. Every VRoid body is the same mesh, painted by the same layout, so each
//! spot on one is known on the other: clothes go out (or in) by the difference there. All the layers over a spot go
//! together, so they keep their order.

use glam::Vec3;
use hearth_assets::ModelFile;
use hearth_render::MeshData;
use std::collections::HashMap;

/// The points of the body's skin: (mesh, part, point).
fn body_points(file: &ModelFile) -> Vec<(usize, usize, usize)> {
    let mut out = Vec::new();
    for (mi, mesh) in file.meshes.iter().enumerate() {
        for (pi, (data, mat)) in mesh.parts.iter().enumerate() {
            let name = mat.and_then(|m| file.materials.get(m)).map(|m| m.name.to_ascii_lowercase()).unwrap_or_default();
            if name.contains("body") && name.contains("skin") {
                out.extend(crate::drawn(data).iter().enumerate().filter(|(_, used)| **used).map(|(vi, _)| (mi, pi, vi)));
            }
        }
    }
    out
}

/// Half the body's thickness under each spot, up to 1.2 inches.
fn depths(body: &[(Vec3, Vec3)]) -> Vec<f32> {
    const MOST: f32 = 0.03;
    const CELL: f32 = 2.0 * MOST;
    let key = |p: Vec3| (p / CELL).floor().as_ivec3();
    let mut grid: HashMap<glam::IVec3, Vec<(Vec3, Vec3)>> = HashMap::new();
    for (p, n) in body {
        grid.entry(key(*p)).or_default().push((*p, *n));
    }
    body.iter()
        .map(|(p, n)| {
            let c = key(*p);
            (0..27)
                .filter_map(|k| grid.get(&(c + glam::ivec3(k % 3 - 1, k / 3 % 3 - 1, k / 9 - 1))))
                .flatten()
                .filter_map(|(q, m)| {
                    let down = (*p - *q).dot(*n);
                    (down > 0.002 && n.dot(*m) < -0.3 && (*q - *p + *n * down).length() < 0.01).then_some(down * 0.5)
                })
                .fold(MOST, f32::min)
        })
        .collect()
}

/// How a body differs from the one an outfit was cut for.
pub struct BodyFit {
    /// where the outfit's own body is (its bones already on the new body's), and how far the new body is from there
    moves: Vec<(Vec3, Vec3)>,
    /// the new body: where, and the outward way
    body: Vec<(Vec3, Vec3)>,
    /// how deep under each of those spots cloth still belongs to that side (a finger or wrist is thin: past its
    /// middle, it's the far side of the glove or sleeve)
    deep: Vec<f32>,
}

impl BodyFit {
    /// `shift`: how far each of the donor's nodes moves to sit on the base's body.
    pub fn between(base: &ModelFile, donor: &ModelFile, shift: &[Vec3]) -> Self {
        let key = |uv: [f32; 2]| ((uv[0] * 4096.0).round() as i32, (uv[1] * 4096.0).round() as i32);
        let mut there: HashMap<(i32, i32), Vec3> = HashMap::new();
        for (mi, pi, vi) in body_points(donor) {
            let data = &donor.meshes[mi].parts[pi].0;
            let Some(skin) = donor.nodes.iter().find(|n| n.mesh == Some(mi)).and_then(|n| n.skin).and_then(|s| donor.skins.get(s)) else { continue };
            let (Some(j), Some(w)) = (data.joints.get(vi), data.weights.get(vi)) else { continue };
            let by: Vec3 = (0..4).map(|c| skin.joints.get(j[c] as usize).and_then(|n| shift.get(*n)).copied().unwrap_or(Vec3::ZERO) * w[c]).sum();
            there.insert(key(data.vertices[vi].uv), Vec3::from(data.vertices[vi].pos) + by);
        }
        let mut fit = Self { moves: Vec::new(), body: Vec::new(), deep: Vec::new() };
        for (mi, pi, vi) in body_points(base) {
            let v = &base.meshes[mi].parts[pi].0.vertices[vi];
            let p = Vec3::from(v.pos);
            let (a, b) = key(v.uv);
            let was = (0..9).filter_map(|k| there.get(&(a + k % 3 - 1, b + k / 3 - 1))).min_by(|x, y| x.distance_squared(p).total_cmp(&y.distance_squared(p)));
            // (some outfits come without the body under them: `ease_out` sees to those)
            if let Some(was) = was.filter(|was| was.distance(p) < 0.08) {
                fit.moves.push((*was, p - *was));
            }
            fit.body.push((p, Vec3::from(v.normal).normalize_or_zero()));
        }
        fit.deep = depths(&fit.body);
        fit
    }

    /// How far cloth at `p` moves: as the body near it does, less and less away from it (a wide skirt's hem).
    pub fn at(&self, p: Vec3) -> Vec3 {
        let near = self.moves.iter().map(|(q, _)| q.distance_squared(p)).fold(f32::MAX, f32::min).sqrt();
        if near > 0.2 {
            return Vec3::ZERO;
        }
        let wide = 0.022 + near * 0.6;
        let reach = (near + wide * 2.5).powi(2);
        let (mut sum, mut all) = (Vec3::ZERO, 0.0);
        for (q, by) in &self.moves {
            let d = q.distance_squared(p);
            if d < reach {
                let w = (-(d - near * near) / (2.0 * wide * wide)).exp();
                sum += *by * w;
                all += w;
            }
        }
        sum / all.max(1e-6) * (1.0 - ((near - 0.06) / 0.14).clamp(0.0, 1.0))
    }

    /// Cloth the new body still comes through (where the outfit's own body isn't known, or it's a sharp curve) goes out
    /// past it, and all the cloth near there with it.
    pub fn ease_out(&self, cloth: &mut [&mut MeshData]) {
        // (each time leaves the cloth a little short, being evened out: a few times gets there)
        for _ in 0..3 {
            self.ease_out_once(cloth);
        }
    }

    fn ease_out_once(&self, cloth: &mut [&mut MeshData]) {
        const CELL: f32 = 0.03;
        let key = |p: Vec3| (p / CELL).floor().as_ivec3();
        let around = |c: glam::IVec3| (0..27).map(move |k| c + glam::ivec3(k % 3 - 1, k / 3 % 3 - 1, k / 9 - 1));
        let mut grid: HashMap<glam::IVec3, Vec<Vec3>> = HashMap::new();
        for v in cloth.iter().flat_map(|d| &d.vertices) {
            grid.entry(key(v.pos.into())).or_default().push(v.pos.into());
        }
        let mut out: HashMap<glam::IVec3, Vec<(Vec3, Vec3)>> = HashMap::new();
        for ((p, n), deep) in self.body.iter().zip(&self.deep) {
            let need = around(key(*p))
                .filter_map(|c| grid.get(&c))
                .flatten()
                .filter_map(|q| {
                    let up = (*q - *p).dot(*n);
                    (up > -deep && up < 0.003 && (*q - *p - *n * up).length() < 0.008).then_some(0.003 - up)
                })
                .fold(0.0, f32::max);
            out.entry(key(*p)).or_default().push((*p, *n * need));
        }
        for v in cloth.iter_mut().flat_map(|d| &mut d.vertices) {
            let p = Vec3::from(v.pos);
            let (mut sum, mut all) = (Vec3::ZERO, 0.0);
            for (q, by) in around(key(p)).filter_map(|c| out.get(&c)).flatten() {
                let w = (-q.distance_squared(p) / (2.0 * 0.01 * 0.01)).exp();
                sum += *by * w;
                all += w;
            }
            if all > 1e-4 {
                v.pos = (p + sum / all).into();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hearth_assets::{MaterialAsset, MeshAsset, NodeAsset, SkinAsset};

    /// A flat sheet, 8 inches square, `z(x, y)` deep.
    fn sheet(z: impl Fn(f32, f32) -> f32) -> MeshData {
        let n = 20u32;
        let mut d = MeshData::default();
        for j in 0..=n {
            for i in 0..=n {
                let (u, v) = (i as f32 / n as f32, j as f32 / n as f32);
                let (x, y) = (u * 0.2, v * 0.2);
                d.vertices.push(hearth_render::Vertex { pos: [x, y, z(x, y)], normal: [0.0, 0.0, 1.0], uv: [u, v] });
                d.joints.push([0; 4]);
                d.weights.push([1.0, 0.0, 0.0, 0.0]);
                if i < n && j < n {
                    let a = j * (n + 1) + i;
                    d.indices.extend([a, a + 1, a + n + 2, a, a + n + 2, a + n + 1]);
                }
            }
        }
        d
    }

    fn body(data: MeshData) -> ModelFile {
        ModelFile {
            meshes: vec![MeshAsset { name: "Body".into(), parts: vec![(data, Some(0))], morphs: vec![] }],
            materials: vec![MaterialAsset { name: "Body_00_SKIN".into(), ..Default::default() }],
            nodes: vec![NodeAsset { name: "Body".into(), translation: Vec3::ZERO, rotation: glam::Quat::IDENTITY, scale: Vec3::ONE, mesh: Some(0), skin: Some(0), light: None, children: vec![] }],
            skins: vec![SkinAsset { joints: vec![0], inverse_bind: vec![glam::Mat4::IDENTITY] }],
            ..Default::default()
        }
    }

    fn curve(x: f32, y: f32) -> f32 {
        0.03 * (-((x - 0.1).powi(2) + (y - 0.1).powi(2)) / (2.0 * 0.04 * 0.04)).exp()
    }

    /// Clothes cut for a flat chest let a fuller one through (a hoodie with a hole in its front, slits in a kimono).
    #[test]
    fn clothes_go_round_a_fuller_body_in_their_order() {
        let new = body(sheet(curve));
        for (own, what) in [(body(sheet(|_, _| 0.0)), "its own body known"), (ModelFile::default(), "its own body left out")] {
            let fit = BodyFit::between(&new, &own, &[Vec3::ZERO]);
            let (mut under, mut over) = (sheet(|_, _| 0.004), sheet(|_, _| 0.008));
            for v in under.vertices.iter_mut().chain(&mut over.vertices) {
                v.pos = (Vec3::from(v.pos) + fit.at(v.pos.into())).into();
            }
            fit.ease_out(&mut [&mut under, &mut over]);
            for (u, o) in under.vertices.iter().zip(&over.vertices) {
                let skin = curve(u.pos[0], u.pos[1]);
                assert!(u.pos[2] > skin, "{what}: skin comes through at {:?} (skin {skin})", u.pos);
                assert!(o.pos[2] > u.pos[2], "{what}: the under-layer comes through at {:?}", o.pos);
            }
        }
    }

    /// A sleeve's far side was taken for cloth stuck in a thin wrist and pushed out: cuffs flared and gloves crumpled.
    #[test]
    fn a_sleeve_round_a_thin_wrist_keeps_its_shape() {
        let tube = |radius: f32| {
            let mut d = MeshData::default();
            for j in 0..=12u32 {
                for i in 0..24u32 {
                    let a = std::f32::consts::TAU * i as f32 / 24.0;
                    let n = [a.cos(), 0.0, a.sin()];
                    d.vertices.push(hearth_render::Vertex { pos: [n[0] * radius, j as f32 * 0.008, n[2] * radius], normal: n, uv: [i as f32 / 24.0, j as f32 / 12.0] });
                    if j < 12 {
                        let (p, q) = (j * 24 + i, j * 24 + (i + 1) % 24);
                        d.indices.extend([p, q, q + 24, p, q + 24, p + 24]);
                    }
                }
            }
            d
        };
        let fit = BodyFit::between(&body(tube(0.01)), &ModelFile::default(), &[Vec3::ZERO]);
        let mut sleeve = tube(0.0135);
        let was = sleeve.clone();
        fit.ease_out(&mut [&mut sleeve]);
        for (a, b) in sleeve.vertices.iter().zip(&was.vertices) {
            assert!(Vec3::from(a.pos).distance(b.pos.into()) < 0.002, "the sleeve moved from {:?} to {:?}", b.pos, a.pos);
        }
    }
}
