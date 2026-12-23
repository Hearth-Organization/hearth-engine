//! A light stand-in for a character seen from far off: all its parts as one small bending mesh, each triangle one flat
//! colour taken from the character's own pictures. One draw, a few thousand triangles, for hundreds of people at once.

use glam::Vec3;
use hearth_assets::{Image, ModelFile};
use hearth_render::{BakedFrames, DyeHow, DyeTo, MeshData, Vertex};
use std::collections::HashMap;

pub struct Figure {
    pub mesh: MeshData,
    /// Its colours, a dot for each triangle.
    pub picture: Image,
    /// Which bone each of its own is: (skin, joint) in the character's file.
    pub bones: Vec<(usize, usize)>,
}

fn linear(v: u8) -> f32 {
    (v as f32 / 255.0).powf(2.2)
}

/// Makes one from a finished character (in its resting shape): corners closer than `cell` metres become one. `skip`:
/// parts to leave out, by their material's name in small letters (lashes and such).
/// Parts that can be dyed keep only their light and dark, and their dots' alpha says which of the wearer's colours they
/// take (`hearth_render::DyeHow::Figure`).
pub fn figure(file: &ModelFile, cell: f32, skip: &dyn Fn(&str) -> bool) -> Option<Figure> {
    let f = figures(file, cell, 1, &|n| (!skip(n)).then_some(0))?;
    Some(Figure { mesh: f.meshes.into_iter().next()?, picture: f.picture, bones: f.bones })
}

/// Many at once from one file (each garment of a wardrobe its own), sharing one picture and one set of bones.
pub struct Figures {
    pub meshes: Vec<MeshData>,
    pub picture: Image,
    pub bones: Vec<(usize, usize)>,
}

/// `group`: which of the `many` figures a part belongs to, by its material's name in small letters.
pub fn figures(file: &ModelFile, cell: f32, many: usize, group: &dyn Fn(&str) -> Option<usize>) -> Option<Figures> {
    let dyes = crate::creator::dyes_of(file);
    #[derive(Default)]
    struct Spot {
        pos: Vec3,
        normal: Vec3,
        n: f32,
        joints: [u8; 4],
        weights: [f32; 4],
    }
    let mut spots: Vec<Spot> = Vec::new();
    let mut by_cell: HashMap<([i32; 3], [i8; 3], usize, usize), usize> = HashMap::new();
    let mut bones: Vec<(usize, usize)> = Vec::new();
    let mut bone_of: HashMap<(usize, usize), u8> = HashMap::new();
    let mut tris: Vec<([usize; 3], [f32; 3], u8, usize)> = Vec::new();
    let mut had: std::collections::HashSet<[usize; 3]> = Default::default();
    for node in &file.nodes {
        let (Some(k), Some(skin)) = (node.mesh, node.skin) else { continue };
        let Some(mesh) = file.meshes.get(k) else { continue };
        for (data, mat) in &mesh.parts {
            let Some(m) = mat.and_then(|m| file.materials.get(m)) else { continue };
            let Some(mine) = group(&m.name.to_ascii_lowercase()).filter(|_| data.joints.len() == data.vertices.len()) else { continue };
            let picture = m.texture.and_then(|t| file.images.get(t)).filter(|i| i.width > 0 && i.height > 0);
            // (colour, and how solid)
            let look = |u: f32, v: f32| -> [f32; 4] {
                match picture {
                    Some(i) => {
                        let (x, y) = ((u.rem_euclid(1.0) * i.width as f32) as u32, (v.rem_euclid(1.0) * i.height as f32) as u32);
                        let o = ((y.min(i.height - 1) * i.width + x.min(i.width - 1)) * 4) as usize;
                        [linear(i.rgba[o]), linear(i.rgba[o + 1]), linear(i.rgba[o + 2]), i.rgba[o + 3] as f32 / 255.0]
                    }
                    None => [1.0; 4],
                }
            };
            let mut spot_of: Vec<Option<usize>> = vec![None; data.vertices.len()];
            for t in data.indices.chunks_exact(3) {
                let v = [t[0], t[1], t[2]].map(|i| &data.vertices[i as usize]);
                let mut c = [0.0f32; 4];
                for w in [[0.34, 0.33, 0.33], [0.6, 0.2, 0.2], [0.2, 0.6, 0.2], [0.2, 0.2, 0.6]] {
                    let uv = |a: usize| v[0].uv[a] * w[0] + v[1].uv[a] * w[1] + v[2].uv[a] * w[2];
                    let l = look(uv(0), uv(1));
                    for a in 0..4 {
                        c[a] += l[a] / 4.0;
                    }
                }
                if c[3] < 0.5 {
                    continue;
                }
                let s = [t[0], t[1], t[2]].map(|i| {
                    let i = i as usize;
                    *spot_of[i].get_or_insert_with(|| {
                        let p = Vec3::from(data.vertices[i].pos);
                        let n = Vec3::from(data.vertices[i].normal);
                        // (the two sides of a sleeve or a skirt stay apart)
                        let key = ((p / cell).round().as_ivec3().to_array(), n.to_array().map(|x| x.round() as i8), skin, mine);
                        let at = *by_cell.entry(key).or_insert_with(|| {
                            let mut joints = [0u8; 4];
                            let mut weights = [0.0f32; 4];
                            let mut order = [0usize, 1, 2, 3];
                            order.sort_by(|a, b| data.weights[i][*b].total_cmp(&data.weights[i][*a]));
                            for (slot, &o) in order.iter().take(2).enumerate() {
                                let w = data.weights[i][o];
                                let bone = (skin, data.joints[i][o] as usize);
                                let b = match bone_of.get(&bone) {
                                    Some(b) => Some(*b),
                                    None if bones.len() < 255 && (w > 0.05 || slot == 0) => {
                                        bones.push(bone);
                                        bone_of.insert(bone, (bones.len() - 1) as u8);
                                        Some((bones.len() - 1) as u8)
                                    }
                                    None => None,
                                };
                                if let Some(b) = b {
                                    (joints[slot], weights[slot]) = (b, w.max(1e-3));
                                }
                            }
                            let whole: f32 = weights.iter().sum::<f32>().max(1e-3);
                            spots.push(Spot { joints, weights: weights.map(|w| w / whole), ..Default::default() });
                            spots.len() - 1
                        });
                        spots[at].pos += p;
                        spots[at].normal += n;
                        spots[at].n += 1.0;
                        at
                    })
                });
                if s[0] == s[1] || s[1] == s[2] || s[0] == s[2] {
                    continue;
                }
                let mut same = s;
                same.sort_unstable();
                if had.insert(same) {
                    let c = [c[0] * m.color[0], c[1] * m.color[1], c[2] * m.color[2]];
                    let luma = |c: [f32; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
                    tris.push(match dyes.get(&m.name.to_ascii_lowercase()) {
                        Some(d) if d.how != DyeHow::Cloth || crate::creator::cloth_keeps(c) < 0.5 => {
                            let slot = if let DyeTo::Person(k) = d.to { k + 1 } else { 0 };
                            let light = if d.how == DyeHow::Ratio { [0, 1, 2].map(|k| c[k] / d.from[k].max(1e-3)) } else { [(luma(c) / luma(d.from).max(1e-3)).clamp(0.12, 2.4); 3] };
                            (s, light.map(|l| l / 2.5), slot, mine)
                        }
                        _ => (s, c, 0, mine),
                    });
                }
            }
        }
    }
    if tris.is_empty() || bones.is_empty() {
        return None;
    }
    let width = if tris.len() > 16_000 { 512u32 } else { 64 };
    let height = (tris.len() as u32).div_ceil(width).next_power_of_two().max(1);
    let mut rgba = vec![255u8; (width * height * 4) as usize];
    let mut meshes = vec![MeshData::default(); many];
    for (k, (s, c, slot, mine)) in tris.iter().enumerate() {
        rgba[k * 4 + 3] = 255 - 16 * slot;
        for a in 0..3 {
            rgba[k * 4 + a] = (c[a].clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0).round() as u8;
        }
        let uv = [(k as u32 % width) as f32 / width as f32 + 0.5 / width as f32, (k as u32 / width) as f32 / height as f32 + 0.5 / height as f32];
        let mesh = &mut meshes[*mine];
        for i in s {
            let p = &spots[*i];
            mesh.indices.push(mesh.vertices.len() as u32);
            mesh.vertices.push(Vertex { pos: (p.pos / p.n).into(), normal: p.normal.normalize_or(Vec3::Y).into(), uv });
            mesh.joints.push(p.joints);
            mesh.weights.push(p.weights);
        }
    }
    Some(Figures { meshes, picture: Image { rgba, width, height }, bones })
}

impl Figures {
    /// The character's recorded moves (`skins`: which skin each of `moves` is for) for this figure's own bones.
    pub fn moves(&self, skins: &[usize], moves: &[BakedFrames]) -> Result<BakedFrames, String> {
        let first = moves.first().ok_or("no moves were recorded")?;
        let mut out = BakedFrames::new(self.bones.len());
        for clip in &first.clips {
            let frames = (0..clip.frames)
                .map(|f| {
                    self.bones
                        .iter()
                        .map(|(skin, joint)| {
                            let m = skins.iter().position(|s| s == skin).and_then(|k| moves.get(k))?;
                            m.matrices.get((clip.first + f) as usize * m.bones + joint).copied()
                        })
                        .collect::<Option<Vec<_>>>()
                        .ok_or_else(|| "the figure has a bone the moves don't".to_string())
                })
                .collect::<Result<Vec<_>, _>>()?;
            out.push_clip(&clip.name, frames)?;
        }
        Ok(out)
    }
}

impl Figure {
    pub fn moves(&self, skins: &[usize], moves: &[BakedFrames]) -> Result<BakedFrames, String> {
        Figures { meshes: Vec::new(), picture: Image { rgba: Vec::new(), width: 0, height: 0 }, bones: self.bones.clone() }.moves(skins, moves)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Mat4;
    use hearth_assets::{MaterialAsset, MeshAsset, NodeAsset, SkinAsset};

    #[test]
    fn a_figure_keeps_shape_colour_and_bones() {
        // a fine sheet 1 m square on two bones, red on the left and green on the right
        let n = 40u32;
        let mut d = MeshData::default();
        for j in 0..=n {
            for i in 0..=n {
                let (x, y) = (i as f32 / n as f32, j as f32 / n as f32);
                d.vertices.push(Vertex { pos: [x, y, 0.0], normal: [0.0, 0.0, 1.0], uv: [x, y] });
                d.joints.push([if x < 0.5 { 3 } else { 7 }, 0, 0, 0]);
                d.weights.push([1.0, 0.0, 0.0, 0.0]);
            }
        }
        for j in 0..n {
            for i in 0..n {
                let a = j * (n + 1) + i;
                d.indices.extend([a, a + 1, a + n + 1, a + 1, a + n + 2, a + n + 1]);
            }
        }
        let file = ModelFile {
            images: vec![Image { rgba: vec![255, 0, 0, 255, 0, 255, 0, 255], width: 2, height: 1 }],
            materials: vec![MaterialAsset { name: "Cloth".into(), color: [1.0; 4], texture: Some(0), ..Default::default() }],
            meshes: vec![MeshAsset { name: "m".into(), parts: vec![(d, Some(0))], morphs: vec![] }],
            nodes: vec![NodeAsset { name: String::new(), translation: Vec3::ZERO, rotation: glam::Quat::IDENTITY, scale: Vec3::ONE, light: None, mesh: Some(0), skin: Some(0), children: vec![] }],
            skins: vec![SkinAsset { joints: (0..8).collect(), inverse_bind: vec![Mat4::IDENTITY; 8] }],
            ..Default::default()
        };
        let f = figure(&file, 0.1, &|_| false).unwrap();
        let tris = f.mesh.indices.len() / 3;
        assert!(tris > 80 && tris < 400, "{tris}");
        assert_eq!(f.bones.len(), 2);
        let size = f.mesh.vertices.iter().fold((Vec3::MAX, Vec3::MIN), |(a, b), v| (a.min(v.pos.into()), b.max(v.pos.into())));
        assert!((size.1 - size.0).x > 0.93 && (size.1 - size.0).y > 0.93, "{size:?}");
        for t in f.mesh.vertices.chunks_exact(3) {
            let x = (t[0].pos[0] + t[1].pos[0] + t[2].pos[0]) / 3.0;
            let at = ((t[0].uv[1] * f.picture.height as f32) as u32 * f.picture.width + (t[0].uv[0] * f.picture.width as f32) as u32) as usize * 4;
            if (x - 0.5).abs() > 0.12 {
                assert_eq!(f.picture.rgba[at] > 200, x < 0.5, "at {x}");
            }
        }
        // the moves pick out its own bones
        let mut b = BakedFrames::new(8);
        b.push_clip("walk", vec![(0..8).map(|k| Mat4::from_translation(Vec3::X * k as f32)).collect()]).unwrap();
        let m = f.moves(&[0], &[b]).unwrap();
        let mut got: Vec<f32> = m.matrices.iter().map(|m| m.w_axis.x).collect();
        got.sort_by(f32::total_cmp);
        assert_eq!(got, [3.0, 7.0]);
        // left out by name
        assert!(figure(&file, 0.1, &|n| n == "cloth").is_none());
    }
}
