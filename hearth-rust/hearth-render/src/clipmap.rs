//! The sun's shadow over big worlds as a clipmap (our own take on clipmap shadows, the idea behind virtual shadow
//! maps' clipmap levels; see BORROWED.md): rings of shadow maps round the camera, each twice as wide as the one
//! before and the same size in pixels, so shadows are sharp up close and still there kilometres off. Each ring is
//! moved in whole pixels (no shimmer) and drawn again only every few frames (the wide rings less often), or at once
//! when the camera has gone far enough into its edge or the sun has moved; between, the view it was drawn with is
//! kept, so the shadow always lines up with its picture. Iron Horizon's continent; the whole-place map stays as the
//! fallback past the last ring.

use glam::{Mat4, Vec2, Vec3};

/// How many rings and how sharp.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum SunClipmap {
    /// The whole-place map and the near (and middle) cascades as before.
    #[default]
    Off,
    /// The i3/Intel laptop: 4 rings of 1024 pixels, the first 10 m round (80 m in all).
    Low,
    /// 6 rings of 2048 pixels, the first 8 m round (256 m in all).
    High,
    /// 8 rings of 2048 pixels, the first 8 m round (1 km in all): Iron Horizon's long views.
    Max,
}

/// The most rings.
pub const MAX_LEVELS: usize = 8;

impl SunClipmap {
    pub const ALL: [SunClipmap; 4] = [SunClipmap::Off, SunClipmap::Low, SunClipmap::High, SunClipmap::Max];

    pub fn levels(self) -> usize {
        match self {
            SunClipmap::Off => 0,
            SunClipmap::Low => 4,
            SunClipmap::High => 6,
            SunClipmap::Max => 8,
        }
    }

    pub fn size(self) -> u32 {
        match self {
            SunClipmap::Low => 1024,
            _ => 2048,
        }
    }

    /// The first ring's reach (metres from its middle to its side).
    pub fn first(self) -> f32 {
        match self {
            SunClipmap::Low => 10.0,
            _ => 8.0,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            SunClipmap::Off => "Off",
            SunClipmap::Low => "Low",
            SunClipmap::High => "High",
            SunClipmap::Max => "Max",
        }
    }
}

/// How deep each ring's box is (metres along the sun): what's that far toward the sun can still cast into it.
pub const DEPTH: f32 = 2000.0;

/// Ring `k`'s view: a box `r` metres round, centred a little ahead of the camera, looking along the sun, moved in
/// whole pixels of a `size`-pixel map.
pub fn ring_view(sun_dir: Vec3, centre: Vec3, r: f32, size: u32) -> Mat4 {
    let d = sun_dir.normalize_or(Vec3::NEG_Z);
    let up = if d.z.abs() > 0.99 { Vec3::Y } else { Vec3::Z };
    let back = DEPTH * 0.5;
    let view = glam::camera::rh::view::look_at_mat4(centre - d * back, centre, up);
    let m = glam::camera::rh::proj::directx::orthographic(-r, r, -r, r, 0.0, DEPTH) * view;
    // the world's origin on a whole pixel: the same world point lands on the same pixel however the box moves
    let o = m * glam::Vec4::new(0.0, 0.0, 0.0, 1.0);
    let half = size as f32 * 0.5;
    let texels = Vec2::new(o.x, o.y) * half;
    let snap = (texels.round() - texels) / half;
    Mat4::from_translation(Vec3::new(snap.x, snap.y, 0.0)) * m
}

/// The rings as drawn: each one's view, where its middle was, when and with what sun.
#[derive(Debug, Default)]
pub struct Clipmap {
    kept: Vec<Option<(Mat4, Vec3, u64, Vec3)>>,
    frame: u64,
    setting: SunClipmap,
}

impl Clipmap {
    /// This frame's rings: every ring's view for the shader, and the rings to draw again (ring, view).
    pub fn plan(&mut self, s: SunClipmap, sun_dir: Vec3, eye: Vec3, forward: Vec3) -> (Vec<Mat4>, Vec<(usize, Mat4)>) {
        self.frame += 1;
        if s != self.setting {
            self.kept = vec![None; s.levels()];
            self.setting = s;
        }
        let mut views = Vec::with_capacity(s.levels());
        let mut draw = Vec::new();
        let frame = self.frame;
        for (k, kept) in self.kept.iter_mut().enumerate() {
            let r = s.first() * (1u32 << k) as f32;
            let centre = eye + forward.normalize_or(Vec3::Y) * r * 0.3;
            let fresh = match *kept {
                None => true,
                Some((_, at, when, sun)) => {
                    // every 2^k frames (the first ring each frame), at once when the camera nears the edge or the sun moved
                    let period = 1u64 << k.min(5);
                    frame - when >= period || at.distance(centre) > r * 0.25 || sun.angle_between(sun_dir) > 0.002
                }
            };
            if fresh {
                let m = ring_view(sun_dir, centre, r, s.size());
                *kept = Some((m, centre, frame, sun_dir));
                draw.push((k, m));
            }
            views.push(kept.expect("set above").0);
        }
        (views, draw)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rings_double_and_cover_the_camera() {
        let mut c = Clipmap::default();
        let sun = Vec3::new(-0.3, 0.4, -1.0);
        let eye = Vec3::new(1000.0, -2500.0, 40.0);
        let (views, draw) = c.plan(SunClipmap::High, sun, eye, Vec3::Y);
        assert_eq!(views.len(), 6);
        assert_eq!(draw.len(), 6, "the first frame draws every ring");
        for (k, m) in views.iter().enumerate() {
            let p = *m * eye.extend(1.0);
            assert!(p.x.abs() < 0.5 && p.y.abs() < 0.5 && (0.0..=1.0).contains(&p.z), "ring {k} holds the camera: {p}");
            // a point at the ring's reach is at its edge
            let r = 8.0 * (1 << k) as f32;
            let side = sun.normalize().cross(Vec3::Z).normalize();
            let far = *m * (eye + Vec3::Y * r * 0.3 + side * r * 0.9).extend(1.0);
            assert!(far.x.abs().max(far.y.abs()) > 0.8 && far.x.abs().max(far.y.abs()) < 1.0, "ring {k}'s edge: {far}");
        }
    }

    #[test]
    fn wide_rings_are_drawn_less_often_and_at_once_when_needed() {
        let mut c = Clipmap::default();
        let sun = Vec3::new(-0.3, 0.4, -1.0);
        let mut eye = Vec3::ZERO;
        c.plan(SunClipmap::High, sun, eye, Vec3::Y);
        let mut drawn = [0usize; 6];
        for _ in 0..32 {
            eye += Vec3::new(0.01, 0.0, 0.0);
            for (k, _) in c.plan(SunClipmap::High, sun, eye, Vec3::Y).1 {
                drawn[k] += 1;
            }
        }
        assert_eq!(drawn[0], 32, "the first ring every frame");
        assert!(drawn[5] <= 2, "the widest ring rarely: {drawn:?}");
        assert!(drawn.windows(2).all(|w| w[0] >= w[1]), "{drawn:?}");
        // the sun moving redraws every ring
        let (_, all) = c.plan(SunClipmap::High, Vec3::new(-0.2, 0.4, -1.0), eye, Vec3::Y);
        assert_eq!(all.len(), 6);
        // a jump of the camera redraws the rings it left behind, not the widest
        let (_, jumped) = c.plan(SunClipmap::High, Vec3::new(-0.2, 0.4, -1.0), eye + Vec3::new(30.0, 0.0, 0.0), Vec3::Y);
        let rings: Vec<usize> = jumped.iter().map(|d| d.0).collect();
        assert!(rings.contains(&0) && rings.contains(&3) && !rings.contains(&5), "{rings:?}");
    }

    #[test]
    fn a_still_point_stays_on_the_same_pixel_as_the_ring_moves() {
        let sun = Vec3::new(-0.3, 0.4, -1.0);
        let p = Vec3::new(3.3, 7.1, 0.0);
        let size = 2048;
        let a = ring_view(sun, Vec3::new(0.0, 0.0, 0.0), 16.0, size) * p.extend(1.0);
        let b = ring_view(sun, Vec3::new(0.37, 0.11, 0.0), 16.0, size) * p.extend(1.0);
        let px = |v: glam::Vec4| Vec2::new(v.x, v.y) * size as f32 * 0.5;
        let shift = px(b) - px(a);
        assert!((shift - shift.round()).length() < 1e-2, "moved in whole pixels: {shift}");
    }
}
