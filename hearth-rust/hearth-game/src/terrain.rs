//! Terrain: hills and valleys from noise or from a heightmap picture, with heights painted by hand on top, built in
//! chunks that draw and collide like any floor. Saved in levels as its settings (and the painted heights); the
//! chunks are made when the level loads (and again when the settings change).

use std::path::Path;
use std::sync::Arc;

use glam::{Vec2, Vec3};
use hearth_physics::{Body, Shape, ShapeKind};
use hearth_render::{DataKind, Material, MeshData, Renderer, Vertex};
use hearth_world::{Children, Entity, Transform, World};
use serde::{Deserialize, Serialize};

use crate::models::FromModel;
use crate::Model;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Terrain {
    /// Across, in metres (it's square, centred on the entity).
    pub size: f32,
    /// Metres between points (smaller is finer and heavier).
    pub spacing: f32,
    /// The highest hills (metres).
    pub height: f32,
    /// How wide the hills are (metres).
    pub hill_size: f32,
    /// Smaller bumps on top of the hills (0 = smooth, 1 = rough).
    pub roughness: f32,
    pub seed: u32,
    /// Linear colour of the ground, and of steep slopes (rock).
    pub color: [f32; 4],
    pub slope_color: [f32; 4],
    /// Ground steeper than this (degrees) is drawn as rock (`slope_color`); 90 = never.
    pub rock_slope: f32,
    /// A greyscale picture of the heights (black low, white `height` metres up; 16-bit PNGs keep fine steps),
    /// from the project folder, stretched over the whole terrain. Empty: hills from noise.
    pub heightmap: String,
    /// Heights painted by hand (metres added at each point of the grid, row by row; `paint` makes it). Empty: none.
    pub raised: Vec<f32>,
    /// Ground painted by hand (mud, a path, sand): the kinds there are.
    pub layers: Vec<TerrainLayer>,
    /// Which kind each square of the grid is, row by row (0: the ground's own, k: `layers[k - 1]`; `paint_layer`
    /// makes it). Empty: none painted.
    pub painted: Vec<u8>,
    /// Pictures of the ground's own kind and of rock (files in the project folder), each repeated every
    /// `picture_size` metres. With any picture (here or on a layer), the ground is streamed as a virtual texture:
    /// sharp up close however big the terrain. Empty: their colours.
    pub ground_picture: String,
    pub rock_picture: String,
    pub picture_size: f32,
    /// Tunnels, caves, cuttings and overhangs cut into the ground (`terrain_cuts`), in order. The ground there is
    /// made of voxels instead of heights, inside `cut_box`.
    pub cuts: Vec<crate::terrain_cuts::CutEdit>,
    /// Metres between the voxels of the cut part (smaller is smoother and heavier).
    pub cut_cell: f32,
    /// The box the cut part fills (relative to the terrain's middle: low x y z, high x y z), made by `cut`.
    pub cut_box: Option<[f32; 6]>,
}

/// A kind of ground painted on a terrain.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TerrainLayer {
    pub name: String,
    /// Linear colour.
    pub color: [f32; 4],
    pub roughness: f32,
    /// A picture of it (grass, gravel; a file in the project folder) repeated every `picture_size` metres. Empty:
    /// its colour.
    pub picture: String,
    pub picture_size: f32,
}

impl Default for TerrainLayer {
    fn default() -> TerrainLayer {
        TerrainLayer { name: "Mud".into(), color: [0.12, 0.08, 0.05, 1.0], roughness: 0.6, picture: String::new(), picture_size: 2.0 }
    }
}

impl TerrainLayer {
    /// A few to start from.
    pub fn presets() -> Vec<TerrainLayer> {
        vec![
            TerrainLayer::default(),
            TerrainLayer { name: "Path".into(), color: [0.32, 0.26, 0.18, 1.0], roughness: 0.9, ..TerrainLayer::default() },
            TerrainLayer { name: "Sand".into(), color: [0.55, 0.48, 0.32, 1.0], roughness: 0.95, ..TerrainLayer::default() },
            TerrainLayer { name: "Gravel".into(), color: [0.22, 0.22, 0.22, 1.0], roughness: 0.9, ..TerrainLayer::default() },
        ]
    }
}

/// A heightmap picture, read (0 low to 1 high).
#[derive(Clone, Debug, PartialEq)]
pub struct HeightPicture {
    pub width: u32,
    pub height: u32,
    pub values: Vec<f32>,
}

impl HeightPicture {
    pub fn load(path: &Path) -> Result<HeightPicture, String> {
        let img = image::open(path).map_err(|e| format!("can't read the heightmap {}: {e}", path.display()))?.into_luma16();
        let (width, height) = img.dimensions();
        Ok(HeightPicture { width, height, values: img.pixels().map(|p| p.0[0] as f32 / 65535.0).collect() })
    }

    /// The height (0 to 1) at u, v across the picture (0 to 1; v = 0 is the picture's top, the terrain's far, +y
    /// side), smoothly between pixels.
    pub fn at(&self, u: f32, v: f32) -> f32 {
        if self.width == 0 || self.height == 0 {
            return 0.0;
        }
        let x = (u.clamp(0.0, 1.0) * (self.width - 1) as f32).max(0.0);
        let y = (v.clamp(0.0, 1.0) * (self.height - 1) as f32).max(0.0);
        let (x0, y0) = (x.floor() as u32, y.floor() as u32);
        let (x1, y1) = ((x0 + 1).min(self.width - 1), (y0 + 1).min(self.height - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let p = |x: u32, y: u32| self.values[(y * self.width + x) as usize];
        let top = p(x0, y0) + (p(x1, y0) - p(x0, y0)) * fx;
        let bottom = p(x0, y1) + (p(x1, y1) - p(x0, y1)) * fx;
        top + (bottom - top) * fy
    }
}

/// A kind of ground's picture for the streamed ground: its texels (sRGB), size, and their average (for blurry pages).
#[derive(Clone, Debug)]
pub struct KindPicture {
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub average: [u8; 4],
    /// Metres it covers before repeating.
    pub size: f32,
}

impl KindPicture {
    pub fn load(path: &Path, size: f32) -> Result<KindPicture, String> {
        let img = image::open(path).map_err(|e| format!("can't read the ground picture {}: {e}", path.display()))?.into_rgba8();
        let (width, height) = img.dimensions();
        Ok(KindPicture::from_rgba(img.into_raw(), width, height, size))
    }

    pub fn from_rgba(rgba: Vec<u8>, width: u32, height: u32, size: f32) -> KindPicture {
        let n = (width * height).max(1) as u64;
        let mut sum = [0u64; 4];
        for p in rgba.chunks(4) {
            for c in 0..4 {
                sum[c] += p[c] as u64;
            }
        }
        KindPicture { average: sum.map(|v| (v / n) as u8), rgba, width: width.max(1), height: height.max(1), size: size.max(0.01) }
    }

    /// Its colour at a ground point (repeating), or its average when a texel of the page covers more than two of
    /// its pixels (far pages: no shimmer).
    fn at(&self, x: f32, y: f32, texel: f32) -> [u8; 4] {
        let per = self.size / self.width as f32;
        if texel > per * 2.0 {
            return self.average;
        }
        let u = (x / self.size).rem_euclid(1.0);
        let v = 1.0 - (y / self.size).rem_euclid(1.0);
        let px = ((u * self.width as f32) as u32).min(self.width - 1);
        let py = ((v * self.height as f32) as u32).min(self.height - 1);
        let k = ((py * self.width + px) * 4) as usize;
        [self.rgba[k], self.rgba[k + 1], self.rgba[k + 2], self.rgba[k + 3]]
    }
}

fn linear_to_srgb(c: f32) -> u8 {
    let c = c.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    (s * 255.0).round() as u8
}

/// The terrain's ground for the renderer's virtual texture: each page made when it's first wanted, every kind's
/// picture (or colour) blended where kinds meet and rock on steep ground, as the blended ground picture does.
pub struct TerrainPages {
    pub terrain: Terrain,
    pub heights: Option<Arc<HeightPicture>>,
    /// [the ground's own, rock, each layer]: a picture, or None for its colour.
    pub kinds: Vec<Option<Arc<KindPicture>>>,
    pub pages: u32,
}

impl TerrainPages {
    /// Pages across for a terrain (about 4 cm a texel at the sharpest, at most 1,024 pages).
    pub fn pages_for(size: f32) -> u32 {
        ((size / (hearth_render::vt::PAGE as f32 * 0.04)).ceil() as u32).clamp(1, 1024).next_power_of_two()
    }

    fn colour(&self, k: usize) -> [f32; 4] {
        match k {
            0 => self.terrain.color,
            1 => self.terrain.slope_color,
            l => self.terrain.layers.get(l - 2).map(|x| x.color).unwrap_or(self.terrain.color),
        }
    }
}

impl hearth_render::vt::PageSource for TerrainPages {
    fn pages(&self) -> u32 {
        self.pages
    }

    fn page(&self, mip: u32, x: u32, y: u32) -> Option<Vec<u8>> {
        use hearth_render::vt::PAGE;
        let n = (self.pages >> mip).max(1);
        if x >= n || y >= n {
            return None;
        }
        let half = self.terrain.size * 0.5;
        let page_size = self.terrain.size / n as f32;
        let texel = page_size / PAGE as f32;
        // the kinds' blend on a coarse grid over the page (9 x 9), smoothly between
        const G: usize = 9;
        let x0 = -half + x as f32 * page_size;
        // page row 0 is the ground's far (+y) side within the page, as the page table's v runs
        let y0 = -half + y as f32 * page_size;
        let mut grid: Vec<Vec<f32>> = Vec::with_capacity(G * G);
        for j in 0..G {
            for i in 0..G {
                let (gx, gy) = (x0 + page_size * i as f32 / (G - 1) as f32, y0 + page_size * j as f32 / (G - 1) as f32);
                grid.push(self.terrain.blend_at(self.heights.as_deref(), gx, gy));
            }
        }
        let kinds = grid[0].len();
        let flat: Vec<[u8; 4]> = (0..kinds).map(|k| self.colour(k)).map(|c| [linear_to_srgb(c[0]), linear_to_srgb(c[1]), linear_to_srgb(c[2]), 255]).collect();
        let mut out = vec![0u8; (PAGE * PAGE * 4) as usize];
        for ty in 0..PAGE {
            for tx in 0..PAGE {
                let (fx, fy) = ((tx as f32 + 0.5) / PAGE as f32, (ty as f32 + 0.5) / PAGE as f32);
                let (wx, wy) = (x0 + fx * page_size, y0 + fy * page_size);
                let (gx, gy) = (fx * (G - 1) as f32, fy * (G - 1) as f32);
                let (i0, j0) = ((gx as usize).min(G - 2), (gy as usize).min(G - 2));
                let (ax, ay) = (gx - i0 as f32, gy - j0 as f32);
                let mut c = [0f32; 4];
                let mut total = 0.0;
                for (k, flat_k) in flat.iter().enumerate() {
                    let w00 = grid[j0 * G + i0].get(k).copied().unwrap_or(0.0);
                    let w10 = grid[j0 * G + i0 + 1].get(k).copied().unwrap_or(0.0);
                    let w01 = grid[(j0 + 1) * G + i0].get(k).copied().unwrap_or(0.0);
                    let w11 = grid[(j0 + 1) * G + i0 + 1].get(k).copied().unwrap_or(0.0);
                    let w = (w00 * (1.0 - ax) + w10 * ax) * (1.0 - ay) + (w01 * (1.0 - ax) + w11 * ax) * ay;
                    if w <= 1e-4 {
                        continue;
                    }
                    let p = match self.kinds.get(k).and_then(|p| p.as_ref()) {
                        Some(pic) => pic.at(wx, wy, texel),
                        None => *flat_k,
                    };
                    for ch in 0..3 {
                        c[ch] += p[ch] as f32 * w;
                    }
                    total += w;
                }
                let o = ((ty * PAGE + tx) * 4) as usize;
                for ch in 0..3 {
                    out[o + ch] = (c[ch] / total.max(1e-4)).round().clamp(0.0, 255.0) as u8;
                }
                out[o + 3] = 255;
            }
        }
        Some(out)
    }
}

/// A terrain's heightmap, as last read (made by `build`; not saved).
#[derive(Clone, Debug)]
pub struct TerrainPicture {
    pub file: String,
    pub picture: Option<Arc<HeightPicture>>,
}

impl Default for Terrain {
    fn default() -> Terrain {
        Terrain { size: 128.0, spacing: 1.0, height: 12.0, hill_size: 40.0, roughness: 0.5, seed: 1, color: [0.18, 0.26, 0.1, 1.0], slope_color: [0.3, 0.28, 0.25, 1.0], rock_slope: 35.0, heightmap: String::new(), raised: Vec::new(), layers: Vec::new(), painted: Vec::new(), ground_picture: String::new(), rock_picture: String::new(), picture_size: 2.0, cuts: Vec::new(), cut_cell: 1.0, cut_box: None }
    }
}

fn hash(seed: u32, x: i32, y: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8DA6_B343) ^ (y as u32).wrapping_mul(0xD816_3841) ^ seed.wrapping_mul(0xCB1A_B31F);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    (h & 0xFF_FFFF) as f32 / 0xFF_FFFF as f32
}

/// Smooth noise from 0 to 1.
fn noise(seed: u32, p: Vec2) -> f32 {
    let i = p.floor();
    let f = p - i;
    let u = f * f * (Vec2::splat(3.0) - 2.0 * f);
    let (x, y) = (i.x as i32, i.y as i32);
    let a = hash(seed, x, y);
    let b = hash(seed, x + 1, y);
    let c = hash(seed, x, y + 1);
    let d = hash(seed, x + 1, y + 1);
    a + (b - a) * u.x + (c - a) * u.y + (a - b - c + d) * u.x * u.y
}

impl Terrain {
    /// Points a side of the grid, less one.
    pub(crate) fn cells(&self) -> usize {
        ((self.size / self.spacing.max(0.05)).round() as usize).max(1)
    }

    /// The ground's height at a place (relative to the entity, x and y from its middle), with no heightmap.
    pub fn height_at(&self, x: f32, y: f32) -> f32 {
        self.ground_at(None, x, y)
    }

    /// The ground's height at a place: the heightmap (or noise without one), plus what's painted. Inside the part
    /// cut into voxels (tunnels, caves) the height grid drops below it, and the voxels' own mesh is the ground.
    pub fn ground_at(&self, picture: Option<&HeightPicture>, x: f32, y: f32) -> f32 {
        if let Some(floor) = self.cut_floor_at(x, y) {
            return floor;
        }
        self.ground_raw(picture, x, y)
    }

    /// The ground's height from the heights alone (no cuts).
    pub fn ground_raw(&self, picture: Option<&HeightPicture>, x: f32, y: f32) -> f32 {
        let base = match picture {
            Some(p) => p.at(x / self.size + 0.5, 0.5 - y / self.size) * self.height,
            None => self.noise_at(x, y),
        };
        base + self.raised_at(x, y)
    }

    /// What's painted at a place, smoothly between the grid's points.
    fn raised_at(&self, x: f32, y: f32) -> f32 {
        let n = self.cells();
        if self.raised.len() != (n + 1) * (n + 1) {
            return 0.0;
        }
        let step = self.size / n as f32;
        let gx = ((x + self.size * 0.5) / step).clamp(0.0, n as f32);
        let gy = ((y + self.size * 0.5) / step).clamp(0.0, n as f32);
        let (i0, j0) = (gx.floor() as usize, gy.floor() as usize);
        let (i1, j1) = ((i0 + 1).min(n), (j0 + 1).min(n));
        let (fx, fy) = (gx - i0 as f32, gy - j0 as f32);
        let r = |i: usize, j: usize| self.raised[j * (n + 1) + i];
        let a = r(i0, j0) + (r(i1, j0) - r(i0, j0)) * fx;
        let b = r(i0, j1) + (r(i1, j1) - r(i0, j1)) * fx;
        a + (b - a) * fy
    }

    /// Where a ray first meets the ground (`origin` relative to the terrain's middle, along `dir`), within `far`
    /// metres and inside the terrain's square; None when it misses (for the editor's paint brush).
    pub fn hit(&self, picture: Option<&HeightPicture>, origin: Vec3, dir: Vec3, far: f32) -> Option<Vec3> {
        let dir = dir.normalize_or_zero();
        if dir == Vec3::ZERO {
            return None;
        }
        let step = (self.spacing * 0.5).clamp(0.1, 2.0);
        let half = self.size * 0.5;
        let above = |p: Vec3| p.z - self.ground_at(picture, p.x, p.y);
        let inside = |p: Vec3| p.x.abs() <= half && p.y.abs() <= half;
        let mut prev = above(origin);
        let mut t = 0.0;
        while t < far {
            t += step;
            let p = origin + dir * t;
            let d = above(p);
            if prev > 0.0 && d <= 0.0 && inside(p) {
                // Narrowed down between the last two steps.
                let (mut a, mut b) = (t - step, t);
                for _ in 0..16 {
                    let m = (a + b) * 0.5;
                    if above(origin + dir * m) > 0.0 {
                        a = m;
                    } else {
                        b = m;
                    }
                }
                return Some(origin + dir * b);
            }
            prev = d;
        }
        None
    }

    /// Paints a kind of ground (`layer`: 0 the ground's own, k `layers[k - 1]`) on every square of the grid whose
    /// middle is within `radius` of a place.
    pub fn paint_layer(&mut self, x: f32, y: f32, radius: f32, layer: u8) {
        let n = self.cells();
        if self.painted.len() != n * n {
            self.painted = vec![0; n * n];
        }
        let step = self.size / n as f32;
        let half = self.size * 0.5;
        let layer = layer.min(self.layers.len() as u8);
        for j in 0..n {
            for i in 0..n {
                let mid = Vec2::new(-half + (i as f32 + 0.5) * step, -half + (j as f32 + 0.5) * step);
                if mid.distance(Vec2::new(x, y)) <= radius.max(step * 0.5) {
                    self.painted[j * n + i] = layer;
                }
            }
        }
        if self.painted.iter().all(|&l| l == 0) {
            self.painted.clear();
        }
    }

    /// The kind of ground painted at a place (0: the ground's own).
    pub fn layer_at(&self, x: f32, y: f32) -> u8 {
        let n = self.cells();
        if self.painted.len() != n * n {
            return 0;
        }
        let step = self.size / n as f32;
        let i = ((x + self.size * 0.5) / step).floor();
        let j = ((y + self.size * 0.5) / step).floor();
        if i < 0.0 || j < 0.0 || i >= n as f32 || j >= n as f32 {
            return 0;
        }
        let l = self.painted[j as usize * n + i as usize];
        if (l as usize) <= self.layers.len() { l } else { 0 }
    }

    /// Paints heights by hand: raises the ground (lowers it, with a negative `amount`) by up to `amount` metres
    /// around a place, fading to nothing at `radius`.
    pub fn paint(&mut self, x: f32, y: f32, radius: f32, amount: f32) {
        let n = self.cells();
        if self.raised.len() != (n + 1) * (n + 1) {
            self.raised = vec![0.0; (n + 1) * (n + 1)];
        }
        let step = self.size / n as f32;
        let half = self.size * 0.5;
        let radius = radius.max(1e-3);
        for j in 0..=n {
            for i in 0..=n {
                let d = Vec2::new(-half + i as f32 * step - x, -half + j as f32 * step - y).length();
                if d < radius {
                    let t = 1.0 - d / radius;
                    self.raised[j * (n + 1) + i] += amount * t * t * (3.0 - 2.0 * t);
                }
            }
        }
    }

    fn noise_at(&self, x: f32, y: f32) -> f32 {
        let mut p = Vec2::new(x, y) / self.hill_size.max(0.1);
        let mut amp = 1.0;
        let mut total = 0.0;
        let mut norm = 0.0;
        for octave in 0..6 {
            total += noise(self.seed.wrapping_add(octave * 7919), p) * amp;
            norm += amp;
            amp *= 0.5 * self.roughness.clamp(0.0, 1.0) + 0.15;
            p *= 2.03;
        }
        (total / norm) * self.height
    }

    /// The ground as a grid of heights for physics: the same points the meshes are made of.
    pub fn heights(&self) -> ShapeKind {
        self.heights_with(None)
    }

    pub fn heights_with(&self, picture: Option<&HeightPicture>) -> ShapeKind {
        let n = self.cells();
        let half = self.size * 0.5;
        let step = self.size / n as f32;
        let mut heights = Vec::with_capacity((n + 1) * (n + 1));
        for j in 0..=n {
            for i in 0..=n {
                heights.push(self.ground_at(picture, -half + i as f32 * step, -half + j as f32 * step));
            }
        }
        ShapeKind::Heights { columns: n as u32 + 1, rows: n as u32 + 1, heights, size: Vec2::splat(self.size) }
    }

    /// The meshes, a chunk at a time (`chunk` points a side): each mesh's vertices are relative to the entity.
    pub fn chunks(&self, chunk: usize) -> Vec<MeshData> {
        self.chunks_with(None, chunk)
    }

    pub fn chunks_with(&self, picture: Option<&HeightPicture>, chunk: usize) -> Vec<MeshData> {
        self.chunks_at(picture, chunk, 1, 0.0)
    }

    /// The same chunks with every `stride`th point only (fewer triangles, for far away: huge terrains' distant
    /// detail), with a `skirt` (metres) hanging down round each chunk's edge so the joins to finer neighbours never
    /// show a gap. Where the ground is cut into voxels (tunnels, caves) the squares that drop under them are left out
    /// (the voxels' own mesh is drawn there), and the normals are the ground's own (never tilted by the drop, which
    /// showed as a bright line round the cut).
    pub fn chunks_at(&self, picture: Option<&HeightPicture>, chunk: usize, stride: usize, skirt: f32) -> Vec<MeshData> {
        let stride = stride.max(1);
        let ground = |x: f32, y: f32| self.ground_at(picture, x, y);
        let raw = |x: f32, y: f32| self.ground_raw(picture, x, y);
        let n = self.cells();
        let half = self.size * 0.5;
        let step = self.size / n as f32;
        let mut out = Vec::new();
        let mut cy = 0;
        while cy < n {
            let mut cx = 0;
            while cx < n {
                let (w, h) = ((n - cx).min(chunk), (n - cy).min(chunk));
                // the points used: every stride-th, and always the last (so chunks meet edge to edge)
                let along = |len: usize| -> Vec<usize> {
                    let mut v: Vec<usize> = (0..=len).step_by(stride).collect();
                    if v.last() != Some(&len) {
                        v.push(len);
                    }
                    v
                };
                let (xs, ys) = (along(w), along(h));
                let e = step * 0.5;
                let mut m = MeshData::default();
                let mut dropped = Vec::with_capacity(xs.len() * ys.len());
                for &j in &ys {
                    for &i in &xs {
                        let (x, y) = (-half + (cx + i) as f32 * step, -half + (cy + j) as f32 * step);
                        let z = ground(x, y);
                        let normal = Vec3::new(raw(x - e, y) - raw(x + e, y), raw(x, y - e) - raw(x, y + e), 2.0 * e).normalize();
                        m.vertices.push(Vertex { pos: [x, y, z], normal: normal.to_array(), uv: [x / 4.0, y / 4.0] });
                        dropped.push(self.cut_box.is_some() && self.cut_floor_at(x, y).is_some());
                    }
                }
                let cols = xs.len();
                for j in 0..ys.len() - 1 {
                    for i in 0..cols - 1 {
                        let a = (j * cols + i) as u32;
                        let b = a + 1;
                        let c = a + cols as u32;
                        let d = c + 1;
                        if [a, b, c, d].iter().any(|&k| dropped[k as usize]) {
                            continue;
                        }
                        m.indices.extend([a, b, d, a, d, c]);
                    }
                }
                if skirt > 0.0 {
                    // the edge's points, round the chunk, each with a copy hanging below it
                    let mut ring: Vec<u32> = Vec::new();
                    ring.extend((0..cols).map(|i| i as u32));
                    ring.extend((1..ys.len()).map(|j| (j * cols + cols - 1) as u32));
                    ring.extend((0..cols - 1).rev().map(|i| ((ys.len() - 1) * cols + i) as u32));
                    ring.extend((1..ys.len() - 1).rev().map(|j| (j * cols) as u32));
                    ring.push(0);
                    let mut below = Vec::with_capacity(ring.len());
                    for &k in &ring {
                        let mut v = m.vertices[k as usize];
                        v.pos[2] -= skirt;
                        m.vertices.push(v);
                        below.push(m.vertices.len() as u32 - 1);
                    }
                    for t in 0..ring.len() - 1 {
                        let (a, b, c, d) = (ring[t], ring[t + 1], below[t], below[t + 1]);
                        // both sides (seen from inside or out)
                        m.indices.extend([a, c, b, b, c, d, a, b, c, b, d, c]);
                    }
                }
                out.push(m);
                cx += chunk;
            }
            cy += chunk;
        }
        out
    }

    /// How much of each kind of ground is at a place, blended across one square's width at the edges (so a path
    /// fades into the grass instead of stopping on the grid's lines): [the ground's own, rock, each painted layer],
    /// adding up to 1. Rock fades in over a few degrees around `rock_slope`; painted ground wins over rock.
    pub fn blend_at(&self, picture: Option<&HeightPicture>, x: f32, y: f32) -> Vec<f32> {
        let mut w = vec![0.0f32; 2 + self.layers.len()];
        let n = self.cells();
        let step = self.size / n as f32;
        // Painted kinds: the four nearest squares' kinds, weighted by how close their middles are.
        let fx = (x + self.size * 0.5) / step - 0.5;
        let fy = (y + self.size * 0.5) / step - 0.5;
        let (i0, j0) = (fx.floor(), fy.floor());
        let (tx, ty) = (fx - i0, fy - j0);
        let mut own = 0.0;
        for (di, dj, k) in [(0.0, 0.0, (1.0 - tx) * (1.0 - ty)), (1.0, 0.0, tx * (1.0 - ty)), (0.0, 1.0, (1.0 - tx) * ty), (1.0, 1.0, tx * ty)] {
            let cx = -self.size * 0.5 + (i0 + di + 0.5) * step;
            let cy = -self.size * 0.5 + (j0 + dj + 0.5) * step;
            let l = self.layer_at(cx, cy) as usize;
            if l == 0 { own += k } else { w[1 + l] += k }
        }
        // The rest is the ground's own, or rock where it's steep.
        if self.rock_slope < 90.0 {
            let e = step * 0.5;
            // the ground's own slope (not the drop under a cut part, which made a band of rock round it)
            let g = |x: f32, y: f32| self.ground_raw(picture, x, y);
            let nz = Vec3::new(g(x - e, y) - g(x + e, y), g(x, y - e) - g(x, y + e), 2.0 * e).normalize().z;
            let steep = self.rock_slope.clamp(0.0, 90.0).to_radians().cos();
            let rock = ((steep - nz) / 0.06 + 0.5).clamp(0.0, 1.0);
            w[1] = own * rock;
            w[0] = own * (1.0 - rock);
        } else {
            w[0] = own;
        }
        w
    }

    /// The ground's picture, blended between its kinds (`per_square` pixels a grid square, at most 2048 a side):
    /// its colour (sRGB, RGBA) and its roughness (green, for the rough-and-metal map), with the side's size.
    pub fn ground_picture(&self, picture: Option<&HeightPicture>, per_square: usize) -> (Vec<u8>, Vec<u8>, u32) {
        let side = (self.cells() * per_square.max(1)).clamp(1, 2048);
        let mut colour = Vec::with_capacity(side * side * 4);
        let mut rough = Vec::with_capacity(side * side * 4);
        let kinds: Vec<([f32; 4], f32)> = [(self.color, 0.95), (self.slope_color, 0.95)].into_iter().chain(self.layers.iter().map(|l| (l.color, l.roughness))).collect();
        let srgb = |c: f32| (if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }).clamp(0.0, 1.0);
        for r in 0..side {
            // Row 0 is the far (+y) edge, matching the chunks' uv (see `ground_uv`).
            let y = self.size * 0.5 - (r as f32 + 0.5) / side as f32 * self.size;
            for c in 0..side {
                let x = -self.size * 0.5 + (c as f32 + 0.5) / side as f32 * self.size;
                let w = self.blend_at(picture, x, y);
                let (mut col, mut ro) = ([0.0f32; 3], 0.0f32);
                for (k, &(kc, kr)) in kinds.iter().enumerate() {
                    let f = w.get(k).copied().unwrap_or(0.0);
                    for (a, b) in col.iter_mut().zip(kc) {
                        *a += b * f;
                    }
                    ro += kr * f;
                }
                colour.extend(col.map(|v| (srgb(v) * 255.0).round() as u8));
                colour.push(255);
                rough.extend([0, (ro.clamp(0.0, 1.0) * 255.0).round() as u8, 0, 255]);
            }
        }
        (colour, rough, side as u32)
    }

    /// Where a place on the terrain is in its ground picture (0..1 across, top-left first).
    pub fn ground_uv(&self, x: f32, y: f32) -> [f32; 2] {
        [x / self.size + 0.5, 0.5 - y / self.size]
    }

    /// The chunks split into ground and rock (triangles steeper than `rock_slope`): (ground, rock) for each chunk,
    /// either of which can be empty. Painted ground counts as ground here (see `kind_chunks`).
    pub fn layered_chunks(&self, picture: Option<&HeightPicture>, chunk: usize) -> Vec<(MeshData, MeshData)> {
        self.kind_chunks_with(picture, chunk, false)
            .into_iter()
            .map(|mut kinds| {
                let rock = std::mem::take(&mut kinds[1]);
                let mut ground = std::mem::take(&mut kinds[0]);
                for k in kinds.into_iter().skip(2) {
                    ground.indices.extend(k.indices);
                }
                (ground, rock)
            })
            .collect()
    }

    /// Each chunk split by what its ground is: [the ground's own, rock, then each painted layer], any of which can
    /// be empty. Painted ground wins over rock (a path up a steep bank stays a path).
    pub fn kind_chunks(&self, picture: Option<&HeightPicture>, chunk: usize) -> Vec<Vec<MeshData>> {
        self.kind_chunks_with(picture, chunk, true)
    }

    fn kind_chunks_with(&self, picture: Option<&HeightPicture>, chunk: usize, painted: bool) -> Vec<Vec<MeshData>> {
        let steep = self.rock_slope.clamp(0.0, 90.0).to_radians().cos();
        self.chunks_with(picture, chunk)
            .into_iter()
            .map(|m| {
                let mut kinds: Vec<MeshData> = (0..2 + self.layers.len()).map(|_| MeshData { vertices: m.vertices.clone(), ..MeshData::default() }).collect();
                for t in m.indices.chunks(3) {
                    let p = |i: u32| Vec3::from(m.vertices[i as usize].pos);
                    let n = (p(t[1]) - p(t[0])).cross(p(t[2]) - p(t[0])).normalize_or_zero();
                    let mid = (p(t[0]) + p(t[1]) + p(t[2])) / 3.0;
                    let layer = if painted { self.layer_at(mid.x, mid.y) as usize } else { 0 };
                    let k = if layer > 0 {
                        1 + layer
                    } else if self.rock_slope < 90.0 && n.z.abs() < steep {
                        1
                    } else {
                        0
                    };
                    kinds[k].indices.extend_from_slice(t);
                }
                kinds
            })
            .collect()
    }
}

/// A terrain's ground picture and roughness on the graphics card (let go when it's made again).
#[derive(Clone, Copy, Debug)]
pub struct GroundPictures(pub hearth_render::TextureId, pub hearth_render::TextureId);

/// What a terrain was last built from (so it's rebuilt when its settings change).
#[derive(Clone, Debug, PartialEq)]
pub struct BuiltTerrain(pub Terrain);

/// Builds (or rebuilds) every terrain's chunks: drawn, and solid to physics. `resolve` calls this (heightmaps
/// from `folder`).
pub fn build(world: &mut World, renderer: &mut Renderer, folder: &Path) -> Vec<String> {
    let mut notes = Vec::new();
    let terrains: Vec<(Entity, Terrain)> = world.query::<Terrain>().map(|(e, t)| (e, t.clone())).collect();
    for (e, t) in terrains {
        if world.get::<BuiltTerrain>(e).is_some_and(|b| b.0 == t) {
            continue;
        }
        // The heightmap, read again only when its file name changes.
        if world.get::<TerrainPicture>(e).is_none_or(|p| p.file != t.heightmap) {
            let picture = if t.heightmap.is_empty() {
                None
            } else {
                let path = if Path::new(&t.heightmap).is_absolute() { Path::new(&t.heightmap).to_path_buf() } else { folder.join(&t.heightmap) };
                HeightPicture::load(&path).map_err(|e| notes.push(e)).ok().map(Arc::new)
            };
            world.insert(e, TerrainPicture { file: t.heightmap.clone(), picture });
        }
        let picture = world.get::<TerrainPicture>(e).and_then(|p| p.picture.clone());
        let old: Vec<Entity> = world.get::<Children>(e).map(|c| c.0.clone()).unwrap_or_default();
        for c in old {
            if world.has::<FromModel>(c) {
                world.despawn(c);
            }
        }
        let old_ground: Vec<Entity> = world.query::<TerrainGround>().filter(|(_, g)| g.0 == e).map(|(x, _)| x).collect();
        for x in old_ground {
            world.despawn(x);
        }
        world.insert(e, BuiltTerrain(t.clone()));
        let at = world.get::<Transform>(e).copied().unwrap_or_default();
        // Drawn: one mesh a chunk, wearing the ground's blended picture (kinds fading into each other at their edges,
        // rock fading in on steep ground). If the picture can't be made, each kind as its own mesh, as before.
        let (colour, rough, side) = t.ground_picture(picture.as_deref(), 4);
        if let Some(old) = world.get::<GroundPictures>(e).copied() {
            renderer.remove_texture(old.0);
            renderer.remove_texture(old.1);
        }
        let pictures = renderer.add_texture(&colour, side, side).and_then(|c| renderer.add_data_texture(&rough, side, side, DataKind::Linear).map(|r| (c, r)));
        // Pictures of the kinds of ground: streamed as the renderer's virtual texture (sharp up close however big).
        let streamed = {
            let file = |f: &str| if Path::new(f).is_absolute() { Path::new(f).to_path_buf() } else { folder.join(f) };
            let mut load = |f: &str, size: f32| -> Option<Arc<KindPicture>> {
                if f.is_empty() {
                    return None;
                }
                KindPicture::load(&file(f), size).map_err(|e| notes.push(e)).ok().map(Arc::new)
            };
            let mut kinds = vec![load(&t.ground_picture, t.picture_size), load(&t.rock_picture, t.picture_size)];
            for l in &t.layers {
                kinds.push(load(&l.picture, l.picture_size));
            }
            if kinds.iter().any(|k| k.is_some()) {
                let src = TerrainPages { terrain: t.clone(), heights: picture.clone(), kinds, pages: TerrainPages::pages_for(t.size) };
                let half = t.size * 0.5;
                renderer.set_virtual_texture(Arc::new(src), hearth_render::vt::VtArea { min: glam::Vec2::new(at.translation.x - half, at.translation.y - half), size: glam::Vec2::splat(t.size) });
                true
            } else {
                false
            }
        };
        let mut cut_ground: Option<Material> = None;
        if let Ok((tex, rough_map)) = pictures {
            world.insert(e, GroundPictures(tex, rough_map));
            // The cut part's ground wears the same picture, so the two meet without a seam.
            cut_ground = Some(Material { color: [1.0; 4], roughness: 1.0, texture: Some(tex), metal_rough_map: Some(rough_map), virtual_texture: streamed, ..Material::default() });
            // Far away, each chunk with fewer points (every 2nd, then every 4th, with skirts): huge terrains' distance.
            // (64 points a side; more on very fine terrains so the count of chunks, each a draw, stays about 1,000)
            let chunk = (t.cells() / 32).max(64);
            let coarse: Vec<Vec<MeshData>> = [2usize, 4].iter().map(|&st| t.chunks_at(picture.as_deref(), chunk, st, t.height.max(1.0) * 0.05 + t.spacing)).collect();
            let chunk_size = chunk as f32 * t.size / t.cells().max(1) as f32;
            for (k, mut mesh) in t.chunks_with(picture.as_deref(), chunk).into_iter().enumerate() {
                if mesh.indices.is_empty() {
                    // all of it under a cut part (drawn by the voxels)
                    continue;
                }
                // each chunk's entity sits at its middle (so far-away copies are picked by the chunk's own distance)
                let (lo, hi) = mesh.vertices.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(lo, hi), v| (lo.min(Vec3::from(v.pos)), hi.max(Vec3::from(v.pos))));
                let mid = Vec3::new((lo.x + hi.x) * 0.5, (lo.y + hi.y) * 0.5, 0.0);
                let place = |mesh: &mut MeshData| {
                    for v in &mut mesh.vertices {
                        v.uv = t.ground_uv(v.pos[0], v.pos[1]);
                        v.pos = (Vec3::from(v.pos) - mid).to_array();
                    }
                };
                place(&mut mesh);
                let mesh_id = match renderer.add_mesh(&mesh) {
                    Ok(m) => m,
                    Err(err) => {
                        notes.push(format!("terrain chunk {k}: {err}"));
                        continue;
                    }
                };
                let c = world.spawn_named(&format!("Terrain chunk {k}"), Transform::at(mid));
                world.insert(c, FromModel);
                world.insert(c, Model { mesh: mesh_id, material: Material { color: [1.0; 4], roughness: 1.0, texture: Some(tex), metal_rough_map: Some(rough_map), virtual_texture: streamed, ..Material::default() } });
                let far: Vec<hearth_render::MeshId> = coarse
                    .iter()
                    .filter_map(|level| level.get(k).cloned())
                    .filter_map(|mut m| {
                        place(&mut m);
                        renderer.add_mesh(&m).ok()
                    })
                    .collect();
                if far.len() == 2 {
                    // a finer terrain than 2,048 points a side steps down sooner (as the points get closer, a chunk
                    // would otherwise keep every one of them out to 12 chunks: miles); at 4,096, every point within
                    // about 1.1 miles, every 2nd to 2.8, every 4th past
                    let finer = (2048.0 / t.cells().max(1) as f32).min(1.0);
                    world.insert(c, crate::models::Lods { meshes: far, size: chunk_size * finer * finer });
                }
                let _ = world.set_parent(c, Some(e));
            }
        } else {
            for (k, kinds) in t.kind_chunks(picture.as_deref(), 64).into_iter().enumerate() {
                for (which, mesh) in kinds.into_iter().enumerate() {
                    if mesh.indices.is_empty() {
                        continue;
                    }
                    let (name, color, roughness) = match which {
                        0 => ("Terrain chunk".to_string(), t.color, 0.95),
                        1 => ("Terrain rock".to_string(), t.slope_color, 0.95),
                        l => t.layers.get(l - 2).map(|x| (format!("Terrain {}", x.name), x.color, x.roughness)).unwrap_or(("Terrain chunk".into(), t.color, 0.95)),
                    };
                    let mesh_id = match renderer.add_mesh(&mesh) {
                        Ok(m) => m,
                        Err(err) => {
                            notes.push(format!("terrain chunk {k}: {err}"));
                            continue;
                        }
                    };
                    let c = world.spawn_named(&format!("{name} {k}"), Transform::default());
                    world.insert(c, FromModel);
                    world.insert(c, Model { mesh: mesh_id, material: Material { color, roughness, ..Material::default() } });
                    let _ = world.set_parent(c, Some(e));
                }
            }
        }
        // The part cut into voxels: its own meshes (ground and rock) and its own solid mesh.
        notes.extend(crate::terrain_cuts::build(world, renderer, e, &t, picture.as_deref(), at, cut_ground));
        // Solid ground: one grid of heights (physics bodies can't have parents, so it sits on its own, where the
        // terrain is). The same points as the drawn chunks.
        let solid = world.spawn_named("Terrain ground", Transform { translation: at.translation, rotation: at.rotation, scale: at.scale });
        world.insert(solid, FromModel);
        world.insert(solid, TerrainGround(e));
        world.insert(solid, Body::Fixed);
        world.insert(solid, Shape::new(t.heights_with(picture.as_deref())));
    }
    // Ground pieces whose terrain went away go too.
    let orphans: Vec<Entity> = world.query::<TerrainGround>().filter(|(_, g)| !world.is_alive(g.0) || !world.has::<Terrain>(g.0) || world.get::<BuiltTerrain>(g.0).is_none_or(|b| world.get::<Terrain>(g.0) != Some(&b.0))).map(|(e, _)| e).collect();
    for o in orphans {
        world.despawn(o);
    }
    notes
}

/// On a terrain's solid ground pieces: which terrain they belong to.
#[derive(Clone, Copy, Debug)]
pub struct TerrainGround(pub Entity);
