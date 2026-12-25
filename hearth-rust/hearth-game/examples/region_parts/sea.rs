//! The sea round a country: as high as the wind raises it, lying down in its shallows and breaking on its beaches, and how high it
//! stands under whatever floats on it. (Drawn by hearth-render's `Ocean`; the sums are the same.)

use crate::Land;
use glam::Vec3;
use hearth_render::{Ocean, Renderer, TextureId};

/// The shore's map: this many cells a side, each so wide (metres).
const N: usize = 160;
const CELL: f32 = 6.0;
/// Rows of it made each frame.
const ROWS: usize = 3;

/// How deep it is and how far off the shore, round about a spot.
struct Shore {
    corner: [f32; 2],
    cells: Vec<(f32, f32)>,
}

impl Shore {
    fn at(&self, x: f32, y: f32) -> Option<(f32, f32)> {
        let (u, v) = ((x - self.corner[0]) / CELL - 0.5, (y - self.corner[1]) / CELL - 0.5);
        if u < 0.0 || v < 0.0 || u >= (N - 1) as f32 || v >= (N - 1) as f32 {
            return None;
        }
        let (i, j, a, b) = (u as usize, v as usize, u.fract(), v.fract());
        let q = |i: usize, j: usize| self.cells[j * N + i];
        let mix = |f: fn((f32, f32)) -> f32| (f(q(i, j)) * (1.0 - a) + f(q(i + 1, j)) * a) * (1.0 - b) + (f(q(i, j + 1)) * (1.0 - a) + f(q(i + 1, j + 1)) * a) * b;
        Some((mix(|c| c.0), mix(|c| c.1)))
    }
}

pub struct Sea {
    pub ocean: Ocean,
    settled: bool,
    shore: Option<Shore>,
    making: Option<Shore>,
    fresh: bool,
    map: Option<TextureId>,
}

impl Sea {
    pub fn new() -> Sea {
        Sea { ocean: Ocean { height: 0.6, round: crate::R_M as f32, ..Default::default() }, settled: false, shore: None, making: None, fresh: false, map: None }
    }

    /// The waves the wind has raised by now, and the shore near the eye.
    pub fn step(&mut self, dt: f32, wind: f32, eye: Vec3, land: Option<&Land>) {
        // (a few seconds' gusts don't raise a sea, and it's a while lying down again)
        let want = (0.34 + 0.022 * wind * wind).min(5.6);
        if !self.settled {
            self.ocean.height = want;
            self.settled = true;
        }
        let slow = if want > self.ocean.height { 45.0 } else { 90.0 };
        self.ocean.height += (want - self.ocean.height) * (dt / slow).min(1.0);
        let Some(land) = land else { return };
        if self.making.is_none() {
            let mid = (N as f32 * CELL) * 0.5;
            let off = self.shore.as_ref().map_or(f32::MAX, |s| (s.corner[0] + mid - eye.x).abs().max((s.corner[1] + mid - eye.y).abs()));
            if off > mid * 0.3 && land.sea_there(eye.x as f64, eye.y as f64).is_some() {
                let snap = |v: f32| ((v - mid) / CELL).floor() * CELL;
                self.making = Some(Shore { corner: [snap(eye.x), snap(eye.y)], cells: Vec::with_capacity(N * N) });
            }
        }
        if let Some(m) = &mut self.making {
            let rows = if self.shore.is_none() { ROWS * 6 } else { ROWS };
            for _ in 0..(rows * N).min(N * N - m.cells.len()) {
                let (i, j) = (m.cells.len() % N, m.cells.len() / N);
                let (x, y) = (m.corner[0] + (i as f32 + 0.5) * CELL, m.corner[1] + (j as f32 + 0.5) * CELL);
                m.cells.push(land.sea_there(x as f64, y as f64).unwrap_or((100.0, 1000.0)));
            }
            if m.cells.len() == N * N {
                self.shore = self.making.take();
                self.fresh = true;
            }
        }
        let open = self.open(eye.x, eye.y);
        self.ocean.open = open;
    }

    fn open(&self, x: f32, y: f32) -> f32 {
        let (deep, off) = self.shore.as_ref().and_then(|s| s.at(x, y)).unwrap_or((100.0, 1000.0));
        self.ocean.open_over(deep, off)
    }

    /// How much higher (or lower) than its level the sea stands at a spot just now.
    pub fn rise(&self, x: f32, y: f32, t: f32) -> f32 {
        self.ocean.at(x, y, t, self.open(x, y)).0
    }

    /// Its map on the graphics card, when there's a new one.
    pub fn upload(&mut self, r: &mut Renderer) {
        if !std::mem::take(&mut self.fresh) {
            return;
        }
        let Some(s) = &self.shore else { return };
        if self.map.is_none() {
            self.map = r.add_live_data_texture(N as u32, N as u32).ok();
        }
        let Some(map) = self.map else { return };
        let byte = |v: f32, most: f32| (v / most * 255.0).clamp(0.0, 255.0) as u8;
        let rgba: Vec<u8> = s.cells.iter().flat_map(|(d, o)| [byte(*d, 25.5), byte(*o, 255.0), 0, 255]).collect();
        let _ = r.update_video_texture(map, &rgba);
        let wide = N as f32 * CELL;
        (self.ocean.shore, self.ocean.shore_center, self.ocean.shore_size) = (Some(map), [s.corner[0] + wide * 0.5, s.corner[1] + wide * 0.5], [wide, wide]);
    }
}
