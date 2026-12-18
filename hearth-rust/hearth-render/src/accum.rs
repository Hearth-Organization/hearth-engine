//! Movie-quality pictures by accumulation (the movie render's depth of field, motion blur and both shapes): each
//! finished picture is the average of several drawn through slightly different cameras, like a real lens and
//! shutter (our own, from the classic accumulation-buffer idea: Haeberli and Akeley, "The Accumulation Buffer",
//! SIGGRAPH 1990). Depth of field: the camera moved across the lens's opening, always looking at the same point on
//! the focus plane, so what's at the focus distance stays put and what's nearer or further smears into a true lens
//! blur (no halos, the edges of things in front blurred over what's behind). Both shapes from one render: an
//! open-gate square picture holding the landscape (16:9) and vertical (9:16) frames as its middle strips.

use crate::Camera;
use glam::{Vec2, Vec3};

/// The lens for accumulated depth of field.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct MovieLens {
    /// The focal length (mm) and f-number: the lens's opening is focal length ÷ f-number across (35 mm at f/2
    /// is 17.5 mm). 0 f-number: everything sharp.
    pub focal_mm: f32,
    pub f_stop: f32,
    /// What's this far away (metres) is sharp.
    pub focus_distance: f32,
    /// How many pictures make one (more: smoother blur, slower): 1 is an ordinary picture.
    pub samples: u32,
    /// How long the shutter is open, as a share of a frame's time (0.5 is the film look; 0 none): motion blur.
    pub shutter: f32,
}

impl Default for MovieLens {
    fn default() -> MovieLens {
        MovieLens { focal_mm: 35.0, f_stop: 0.0, focus_distance: 5.0, samples: 1, shutter: 0.0 }
    }
}

impl MovieLens {
    /// The lens opening's radius (metres); 0 when everything is sharp.
    pub fn aperture(&self) -> f32 {
        if self.f_stop <= 0.0 || self.focal_mm <= 0.0 {
            0.0
        } else {
            self.focal_mm * 0.001 / self.f_stop / 2.0
        }
    }
}

/// Sample `i` of `n` spread evenly over a disc of radius 1 (a golden-angle spiral).
pub fn disc_sample(i: u32, n: u32) -> Vec2 {
    let n = n.max(1);
    if n == 1 {
        return Vec2::ZERO;
    }
    let r = ((i as f32 + 0.5) / n as f32).sqrt();
    let a = i as f32 * 2.399_963;
    Vec2::new(a.cos(), a.sin()) * r
}

/// The camera moved to `offset` (on a disc of radius 1) across a lens opening of `aperture` metres, still looking at
/// the same point `focus` metres ahead: that plane stays sharp.
pub fn lens_camera(c: &Camera, offset: Vec2, aperture: f32, focus: f32) -> Camera {
    let fwd = (c.target - c.eye).normalize_or(Vec3::Y);
    let right = fwd.cross(c.up).normalize_or(Vec3::X);
    let up = right.cross(fwd);
    let focus_point = c.eye + fwd * focus.max(c.near * 2.0);
    let eye = c.eye + (right * offset.x + up * offset.y) * aperture;
    Camera { eye, target: focus_point, up: c.up, ..*c }
}

/// Averages pictures (sRGB) in linear light, so bright things blur as they would through a lens.
pub struct Accumulator {
    sum: Vec<f32>,
    count: u32,
    lut: [f32; 256],
}

fn to_linear(v: f32) -> f32 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn to_srgb(v: f32) -> f32 {
    if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

impl Accumulator {
    pub fn new(pixels: usize) -> Accumulator {
        let mut lut = [0.0; 256];
        for (i, l) in lut.iter_mut().enumerate() {
            *l = to_linear(i as f32 / 255.0);
        }
        Accumulator { sum: vec![0.0; pixels * 4], count: 0, lut }
    }

    /// Adds a picture (RGBA, sRGB colours, the size given at the start).
    pub fn add(&mut self, rgba: &[u8]) {
        for (s, &v) in self.sum.iter_mut().zip(rgba) {
            *s += self.lut[v as usize];
        }
        self.count += 1;
    }

    /// The average so far (RGBA, sRGB colours); alpha is the average too.
    pub fn finish(&self) -> Vec<u8> {
        let k = 1.0 / self.count.max(1) as f32;
        self.sum.iter().map(|s| (to_srgb((s * k).clamp(0.0, 1.0)) * 255.0).round() as u8).collect()
    }

    pub fn count(&self) -> u32 {
        self.count
    }
}

/// The open-gate square for a landscape frame of `width` by `height` (wider than tall) seen with vertical field of
/// view `fov` (degrees): its side and its vertical field of view. The landscape frame is its middle rows, the
/// vertical (9:16 when the landscape is 16:9) frame its middle columns, both at full sharpness.
pub fn open_gate(width: u32, height: u32, fov: f32) -> (u32, f32) {
    let side = width.max(height);
    let k = side as f32 / height.min(width).max(1) as f32;
    let half = (fov.to_radians() * 0.5).tan() * k;
    (side, (2.0 * half.atan()).to_degrees())
}

/// Cuts a `cw` by `ch` part out of an RGBA picture `w` wide, from (`x`, `y`).
pub fn crop(rgba: &[u8], w: u32, x: u32, y: u32, cw: u32, ch: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((cw * ch * 4) as usize);
    for row in y..y + ch {
        let from = ((row * w + x) * 4) as usize;
        out.extend_from_slice(&rgba[from..from + (cw * 4) as usize]);
    }
    out
}

/// The landscape and vertical frames out of an open-gate square picture of side `side` (landscape `width` by
/// `height`; the vertical frame is `height` by `width`).
pub fn both_shapes(square: &[u8], side: u32, width: u32, height: u32) -> (Vec<u8>, Vec<u8>) {
    let (w, h) = (width.min(side), height.min(side));
    let land = crop(square, side, (side - w) / 2, (side - h) / 2, w, h);
    let vert = crop(square, side, (side - h) / 2, (side - w) / 2, h, w);
    (land, vert)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lens_keeps_the_focus_plane_still_and_moves_the_rest() {
        let c = Camera { eye: Vec3::new(0.0, -10.0, 1.0), target: Vec3::new(0.0, 0.0, 1.0), ..Camera::default() };
        let lens = MovieLens { focal_mm: 50.0, f_stop: 1.4, focus_distance: 10.0, samples: 16, shutter: 0.0 };
        assert!((lens.aperture() - 0.01786).abs() < 1e-4);
        let at = |cam: &Camera, p: Vec3| {
            let q = cam.view_proj(1.5) * p.extend(1.0);
            Vec2::new(q.x / q.w, q.y / q.w)
        };
        let focus = Vec3::new(0.3, 0.0, 1.2);
        let near = Vec3::new(0.3, -7.0, 1.2);
        let mut moved_focus: f32 = 0.0;
        let mut moved_near: f32 = 0.0;
        for i in 0..16 {
            let lc = lens_camera(&c, disc_sample(i, 16), lens.aperture() * 10.0, lens.focus_distance);
            moved_focus = moved_focus.max((at(&lc, focus) - at(&c, focus)).length());
            moved_near = moved_near.max((at(&lc, near) - at(&c, near)).length());
        }
        assert!(moved_focus < 0.01, "in focus stays put: {moved_focus}");
        assert!(moved_near > 0.05, "nearer things blur: {moved_near}");
        assert_eq!(MovieLens::default().aperture(), 0.0, "f-number 0: all sharp");
    }

    #[test]
    fn disc_samples_fill_the_disc_evenly() {
        let s: Vec<Vec2> = (0..64).map(|i| disc_sample(i, 64)).collect();
        assert!(s.iter().all(|p| p.length() <= 1.0));
        let mean = s.iter().copied().sum::<Vec2>() / 64.0;
        assert!(mean.length() < 0.08, "centred: {mean}");
        assert!(s.iter().filter(|p| p.length() < std::f32::consts::FRAC_1_SQRT_2).count().abs_diff(32) <= 2, "half inside half the area");
        assert_eq!(disc_sample(0, 1), Vec2::ZERO);
    }

    #[test]
    fn averaging_is_in_linear_light() {
        let mut a = Accumulator::new(1);
        a.add(&[255, 0, 128, 255]);
        a.add(&[0, 0, 128, 255]);
        let out = a.finish();
        // half of white in linear light is about 188 in sRGB, not 128
        assert!((186..=190).contains(&out[0]), "{out:?}");
        assert_eq!(out[1], 0);
        assert!((127..=129).contains(&out[2]));
        assert_eq!(a.count(), 2);
    }

    #[test]
    fn one_square_holds_both_shapes() {
        let (side, fov) = open_gate(1920, 1080, 40.0);
        assert_eq!(side, 1920);
        // the landscape strip is 1080 of 1920 rows: its own field of view is the shot's
        let strip = 2.0 * ((fov.to_radians() * 0.5).tan() * 1080.0 / 1920.0).atan();
        assert!((strip.to_degrees() - 40.0).abs() < 1e-3);
        // a square with each pixel numbered by where it is
        let side = 8;
        let sq: Vec<u8> = (0..side * side).flat_map(|i| [(i % side) as u8, (i / side) as u8, 0, 255]).collect();
        let (land, vert) = both_shapes(&sq, side, 8, 4);
        assert_eq!(land.len(), 8 * 4 * 4);
        assert_eq!(vert.len(), 4 * 8 * 4);
        assert_eq!(&land[0..2], &[0, 2], "landscape: the middle rows");
        assert_eq!(&vert[0..2], &[2, 0], "vertical: the middle columns");
    }
}
