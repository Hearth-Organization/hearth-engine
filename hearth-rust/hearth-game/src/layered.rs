//! Layered materials (Substrate's idea of slabs, our own build): a material made of whole materials stacked and
//! mixed. Each slab is a material of its own (any of the seven kinds: its colour, how metal and rough, its pictures);
//! the first is the base, and each one after goes on top: everywhere (a coat of paint `cover`ing it, a clear varnish
//! that becomes the clear coat), where a picture says, in patches (noise: rust, moss, dirt), or along the surface
//! (dirt rising from the bottom of a wall's pictures). It's worked out once, into pictures, when it's loaded or
//! changed, so drawing it costs no more than one material: the laptop's cheap path (`size` sets the pictures' size:
//! 128 on Low up to 1024 on High).
//!
//! A `name.layered.json` file; things use it like any material file (`UseMaterial`).

use std::path::Path;

use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

use crate::materials::MaterialFile;

/// Where a slab goes on what's under it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "where")]
pub enum Mix {
    /// Everywhere, covering this much (0 to 1). A see-through slab (`clear`) becomes the clear coat instead.
    Coat { cover: f32, clear: bool },
    /// Where a picture (from the file's folder) is white.
    Picture { file: String, invert: bool },
    /// In patches: `scale` patches across the picture, how much of it they cover (0 to 1), how soft their edges.
    Patches { scale: f32, amount: f32, softness: f32, seed: u32 },
    /// Along the picture: from none at `from` to all at `to` (0 to 1 along v: the bottom of a wall's pictures is 1).
    Along { from: f32, to: f32 },
}

/// A slab: a material and where it goes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Slab {
    pub name: String,
    pub material: MaterialFile,
    pub mix: Mix,
}

/// A layered material (a `.layered.json` file).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LayeredMaterial {
    pub slabs: Vec<Slab>,
    /// The pictures' size (128 to 2048).
    pub size: u32,
}

impl Default for LayeredMaterial {
    fn default() -> LayeredMaterial {
        LayeredMaterial { slabs: Vec::new(), size: 256 }
    }
}

/// What a layered material works out to: its pictures and the material file around them.
#[derive(Clone, Debug, PartialEq)]
pub struct Baked {
    pub size: u32,
    /// Colour (sRGB) and alpha.
    pub color: Vec<u8>,
    /// Occlusion (red, 255), rough (green), metal (blue): glTF's layout.
    pub metal_rough: Vec<u8>,
    /// The rest (its kind, the clear coat, glow, the base's bumps), with colour, metal and rough at 1 (the pictures
    /// carry them).
    pub file: MaterialFile,
    /// How much of the picture each slab shows (0 to 1), for the editor.
    pub shares: Vec<f32>,
}

fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8da6_b343) ^ (y as u32).wrapping_mul(0xd816_3841) ^ seed.wrapping_mul(0xcb1a_b31f);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    (h & 0xffff) as f32 / 65535.0
}

/// Smooth value noise that wraps every `period` cells (so the pictures tile).
fn noise(p: Vec2, period: i32, seed: u32) -> f32 {
    let i = p.floor();
    let f = p - i;
    let s = f * f * (Vec2::splat(3.0) - 2.0 * f);
    let (x0, y0) = ((i.x as i32).rem_euclid(period), (i.y as i32).rem_euclid(period));
    let (x1, y1) = ((x0 + 1) % period, (y0 + 1) % period);
    let a = hash(x0, y0, seed);
    let b = hash(x1, y0, seed);
    let c = hash(x0, y1, seed);
    let d = hash(x1, y1, seed);
    let top = a + (b - a) * s.x;
    let bottom = c + (d - c) * s.x;
    top + (bottom - top) * s.y
}

/// Patchy noise (three octaves), tiling, 0 to 1 and spread fairly evenly between.
fn patches(uv: Vec2, scale: f32, seed: u32) -> f32 {
    let base = scale.round().max(1.0) as i32;
    let mut v = 0.0;
    let mut amp = 0.5;
    let mut total = 0.0;
    for o in 0..3 {
        let period = base << o;
        v += noise(uv * period as f32, period, seed.wrapping_add(o as u32 * 101)) * amp;
        total += amp;
        amp *= 0.5;
    }
    // Spread out (layered noise bunches round the middle), so `amount` is near the share it covers.
    ((v / total - 0.5) * 2.5 + 0.5).clamp(0.0, 1.0)
}

fn srgb_to_linear(c: u8) -> f32 {
    let c = c as f32 / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(c: f32) -> u8 {
    let c = c.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    (s * 255.0 + 0.5) as u8
}

/// A picture read for sampling (wrapping), or none.
struct Pic {
    w: u32,
    h: u32,
    px: Vec<u8>,
}

impl Pic {
    fn open(dir: &Path, file: &Option<String>, notes: &mut Vec<String>) -> Option<Pic> {
        let f = file.as_ref().filter(|s| !s.trim().is_empty())?;
        match image::open(dir.join(f)) {
            Ok(img) => {
                let rgba = img.to_rgba8();
                Some(Pic { w: rgba.width(), h: rgba.height(), px: rgba.into_raw() })
            }
            Err(e) => {
                notes.push(format!("can't read the picture {f}: {e}"));
                None
            }
        }
    }

    fn at(&self, uv: Vec2) -> [u8; 4] {
        let x = ((uv.x.rem_euclid(1.0) * self.w as f32) as u32).min(self.w - 1);
        let y = ((uv.y.rem_euclid(1.0) * self.h as f32) as u32).min(self.h - 1);
        let i = ((y * self.w + x) * 4) as usize;
        [self.px[i], self.px[i + 1], self.px[i + 2], self.px[i + 3]]
    }
}

/// One slab's surface at a point: linear colour, alpha, rough, metal.
fn slab_at(m: &MaterialFile, color: &Option<Pic>, mr: &Option<Pic>, uv: Vec2) -> (Vec3, f32, f32, f32) {
    let mut c = Vec3::new(m.color[0], m.color[1], m.color[2]);
    let mut a = m.color[3];
    if let Some(p) = color {
        let t = p.at(uv);
        c *= Vec3::new(srgb_to_linear(t[0]), srgb_to_linear(t[1]), srgb_to_linear(t[2]));
        a *= t[3] as f32 / 255.0;
    }
    let (mut rough, mut metal) = (m.roughness, m.metallic);
    if let Some(p) = mr {
        let t = p.at(uv);
        rough *= t[1] as f32 / 255.0;
        metal *= t[2] as f32 / 255.0;
    }
    (c, a, rough.clamp(0.0, 1.0), metal.clamp(0.0, 1.0))
}

impl LayeredMaterial {
    pub fn load(path: &Path) -> Result<LayeredMaterial, String> {
        match hearth_save::load(path) {
            hearth_save::Loaded::Good(v) | hearth_save::Loaded::FromBackup(v) => serde_json::from_value(v).map_err(|e| format!("{}: {e}", path.display())),
            hearth_save::Loaded::Missing => Err(format!("there's no layered material at {}", path.display())),
            hearth_save::Loaded::Broken(why) => Err(why),
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let v = serde_json::to_value(self).map_err(|e| e.to_string())?;
        hearth_save::save_whole(path, &v, false)
    }

    /// How much a slab covers at `uv` (0 to 1), from its mix.
    fn amount(mix: &Mix, uv: Vec2, mask: &Option<Pic>) -> f32 {
        match mix {
            Mix::Coat { cover, clear } => {
                if *clear {
                    0.0
                } else {
                    cover.clamp(0.0, 1.0)
                }
            }
            Mix::Picture { invert, .. } => {
                let v = mask.as_ref().map(|p| p.at(uv)[0] as f32 / 255.0).unwrap_or(0.0);
                if *invert {
                    1.0 - v
                } else {
                    v
                }
            }
            Mix::Patches { scale, amount, softness, seed } => {
                let n = patches(uv, *scale, *seed);
                let edge = 1.0 - amount.clamp(0.0, 1.0);
                let soft = softness.clamp(0.001, 1.0) * 0.5;
                ((n - edge + soft) / (2.0 * soft)).clamp(0.0, 1.0)
            }
            Mix::Along { from, to } => {
                let span = to - from;
                if span.abs() < 1e-5 {
                    if uv.y >= *to {
                        1.0
                    } else {
                        0.0
                    }
                } else {
                    ((uv.y - from) / span).clamp(0.0, 1.0)
                }
            }
        }
    }

    /// Works the slabs out into pictures. `dir`: where its pictures are named from.
    pub fn bake(&self, dir: &Path, notes: &mut Vec<String>) -> Result<Baked, String> {
        let Some(base) = self.slabs.first() else { return Err("a layered material needs at least one slab (its base)".into()) };
        let size = self.size.clamp(16, 2048);
        let pics: Vec<(Option<Pic>, Option<Pic>, Option<Pic>)> = self
            .slabs
            .iter()
            .map(|s| {
                let mask = match &s.mix {
                    Mix::Picture { file, .. } => Pic::open(dir, &Some(file.clone()), notes),
                    _ => None,
                };
                (Pic::open(dir, &s.material.texture, notes), Pic::open(dir, &s.material.metal_rough_map, notes), mask)
            })
            .collect();
        let n = (size * size) as usize;
        let mut color = vec![0u8; n * 4];
        let mut metal_rough = vec![0u8; n * 4];
        let mut shares = vec![0.0f32; self.slabs.len()];
        for y in 0..size {
            for x in 0..size {
                let uv = Vec2::new((x as f32 + 0.5) / size as f32, (y as f32 + 0.5) / size as f32);
                let (mut c, mut a, mut rough, mut metal) = slab_at(&base.material, &pics[0].0, &pics[0].1, uv);
                let mut seen = vec![1.0f32; self.slabs.len()];
                for (k, s) in self.slabs.iter().enumerate().skip(1) {
                    let t = LayeredMaterial::amount(&s.mix, uv, &pics[k].2);
                    if t <= 0.0 {
                        seen[k] = 0.0;
                        continue;
                    }
                    let (sc, sa, sr, sm) = slab_at(&s.material, &pics[k].0, &pics[k].1, uv);
                    let t = t * sa;
                    c = c.lerp(sc, t);
                    a = a + (1.0 - a) * t;
                    rough += (sr - rough) * t;
                    metal += (sm - metal) * t;
                    // What's under shows less.
                    for v in seen.iter_mut().take(k) {
                        *v *= 1.0 - t;
                    }
                    seen[k] = t;
                }
                for (k, v) in seen.iter().enumerate() {
                    shares[k] += v;
                }
                let i = ((y * size + x) * 4) as usize;
                color[i..i + 4].copy_from_slice(&[linear_to_srgb(c.x), linear_to_srgb(c.y), linear_to_srgb(c.z), (a.clamp(0.0, 1.0) * 255.0 + 0.5) as u8]);
                metal_rough[i..i + 4].copy_from_slice(&[255, (rough * 255.0 + 0.5) as u8, (metal * 255.0 + 0.5) as u8, 255]);
            }
        }
        for s in &mut shares {
            *s /= n as f32;
        }
        // The rest: the base's kind and bumps; a clear slab is the clear coat; glow from the slabs as they show.
        let mut file = base.material.clone();
        file.color = [1.0, 1.0, 1.0, 1.0];
        file.metallic = 1.0;
        file.roughness = 1.0;
        file.texture = None;
        file.metal_rough_map = None;
        file.occlusion_in_red = false;
        let mut glow = Vec3::ZERO;
        for (k, s) in self.slabs.iter().enumerate() {
            glow += Vec3::from(s.material.emissive) * shares[k];
            if let Mix::Coat { cover, clear: true } = s.mix {
                file.clear_coat = file.clear_coat.max(cover.clamp(0.0, 1.0));
            }
        }
        file.emissive = glow.to_array();
        Ok(Baked { size, color, metal_rough, file, shares })
    }

    /// Ready-made layered materials: painted metal worn to rust, mossy stone, varnished wood.
    pub fn examples() -> Vec<(&'static str, LayeredMaterial)> {
        let mat = |color: [f32; 4], metallic: f32, roughness: f32| MaterialFile { color, metallic, roughness, ..MaterialFile::default() };
        vec![
            (
                "rusty-paint",
                LayeredMaterial {
                    slabs: vec![
                        Slab { name: "Steel".into(), material: mat([0.56, 0.57, 0.58, 1.0], 1.0, 0.35), mix: Mix::Coat { cover: 1.0, clear: false } },
                        Slab { name: "Green paint".into(), material: mat([0.08, 0.28, 0.16, 1.0], 0.0, 0.55), mix: Mix::Patches { scale: 3.0, amount: 0.8, softness: 0.08, seed: 7 } },
                        Slab { name: "Rust".into(), material: mat([0.35, 0.12, 0.04, 1.0], 0.0, 0.9), mix: Mix::Patches { scale: 5.0, amount: 0.22, softness: 0.15, seed: 21 } },
                    ],
                    size: 256,
                },
            ),
            (
                "mossy-stone",
                LayeredMaterial {
                    slabs: vec![
                        Slab { name: "Stone".into(), material: mat([0.42, 0.41, 0.39, 1.0], 0.0, 0.85), mix: Mix::Coat { cover: 1.0, clear: false } },
                        Slab { name: "Moss".into(), material: mat([0.12, 0.25, 0.06, 1.0], 0.0, 0.95), mix: Mix::Patches { scale: 4.0, amount: 0.35, softness: 0.25, seed: 3 } },
                        Slab { name: "Dirt".into(), material: mat([0.2, 0.15, 0.1, 1.0], 0.0, 1.0), mix: Mix::Along { from: 0.7, to: 1.0 } },
                    ],
                    size: 256,
                },
            ),
            (
                "varnished-wood",
                LayeredMaterial {
                    slabs: vec![
                        Slab { name: "Wood".into(), material: mat([0.45, 0.26, 0.12, 1.0], 0.0, 0.7), mix: Mix::Coat { cover: 1.0, clear: false } },
                        Slab { name: "Varnish".into(), material: mat([1.0, 1.0, 1.0, 0.0], 0.0, 0.1), mix: Mix::Coat { cover: 0.9, clear: true } },
                    ],
                    size: 128,
                },
            ),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slabs_cover_where_their_mix_says() {
        let (_, rusty) = LayeredMaterial::examples().remove(0);
        let mut notes = Vec::new();
        let b = rusty.bake(Path::new("."), &mut notes).unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(b.color.len(), (256 * 256 * 4) as usize);
        // The paint covers most, rust some, the steel shows a little.
        assert!(b.shares[1] > 0.4 && b.shares[2] > 0.05 && b.shares[2] < 0.5, "{:?}", b.shares);
        assert!((b.shares.iter().sum::<f32>() - 1.0).abs() < 0.02, "every point is one of them: {:?}", b.shares);
        // Where it's rust, it's rough and not metal; where it's steel, metal.
        let px = |k: usize| [b.metal_rough[k * 4 + 1], b.metal_rough[k * 4 + 2]];
        let all: Vec<[u8; 2]> = (0..256 * 256).map(px).collect();
        assert!(all.iter().any(|p| p[1] > 200), "bare steel somewhere");
        assert!(all.iter().any(|p| p[0] > 200 && p[1] < 30), "rust somewhere");
        assert_eq!((b.file.metallic, b.file.roughness, b.file.color), (1.0, 1.0, [1.0; 4]), "the pictures carry them");
    }

    #[test]
    fn a_clear_slab_is_the_clear_coat_and_patches_tile() {
        let (_, wood) = LayeredMaterial::examples().remove(2);
        let b = wood.bake(Path::new("."), &mut Vec::new()).unwrap();
        assert!((b.file.clear_coat - 0.9).abs() < 1e-6);
        assert!(b.shares[0] > 0.99, "the varnish is see-through: the wood shows everywhere");
        // Patches wrap round: the left edge matches the right.
        for y in 0..16 {
            let v = y as f32 / 16.0;
            let a = patches(Vec2::new(0.0, v), 4.0, 9);
            let b = patches(Vec2::new(1.0, v), 4.0, 9);
            assert!((a - b).abs() < 1e-4, "{a} {b}");
        }
        assert!(LayeredMaterial::default().bake(Path::new("."), &mut Vec::new()).unwrap_err().contains("at least one slab"));
        let json = serde_json::to_string(&LayeredMaterial::examples()[1].1).unwrap();
        assert_eq!(serde_json::from_str::<LayeredMaterial>(&json).unwrap(), LayeredMaterial::examples()[1].1);
    }
}
