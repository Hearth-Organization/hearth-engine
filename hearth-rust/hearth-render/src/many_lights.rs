//! Many shadowed lamps (MegaLights-style, our own take): every lamp past the few with their own shadow maps can
//! cast a shadow from a shared atlas of small shadow pictures (a texture array, one layer per view). Each frame the
//! lamps that matter most to the camera (bright, near, in view) get layers, a lamp keeps its layers while it stays
//! chosen, and only a budget of views is drawn again a frame: new or moved lamps first, then the oldest in turn (so
//! things moving under a still lamp catch up within a few frames). A lamp whose view isn't drawn yet shines
//! unshadowed rather than with a stale or empty shadow. Noclip Protocol's ceilings of fluorescent panels and Iron
//! Horizon's yard lamps at night: hundreds of shadowed lamps, a handful of views drawn a frame.
//!
//! A spot or a panel (it shines one way) takes one view; a ball or tube lamp takes six (a cube).

use crate::{instancing, Camera, PointLight, Spot};
use glam::{Mat4, Vec3};
use std::collections::HashMap;

/// How many lamps beyond the first few can cast shadows, and how many of their views are drawn a frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum LampShadows {
    /// Only the first 4 spots and 2 lamps cast shadows (as before).
    #[default]
    Off,
    /// The i3/Intel laptop and handhelds: 24 small (128 px) views, 3 drawn a frame.
    Low,
    /// 64 views of 256 px, 8 drawn a frame.
    Medium,
    /// 128 views of 256 px, 16 drawn a frame.
    High,
    /// 256 views of 256 px, 32 drawn a frame (the RTX 5070).
    Max,
}

impl LampShadows {
    pub const ALL: [LampShadows; 5] = [LampShadows::Off, LampShadows::Low, LampShadows::Medium, LampShadows::High, LampShadows::Max];

    /// Views in the atlas (a spot or panel takes one, a ball or tube lamp six).
    pub fn layers(self) -> u32 {
        match self {
            LampShadows::Off => 0,
            LampShadows::Low => 24,
            LampShadows::Medium => 64,
            LampShadows::High => 128,
            LampShadows::Max => 256,
        }
    }

    /// Each view's size (pixels across).
    pub fn size(self) -> u32 {
        match self {
            LampShadows::Low => 128,
            _ => 256,
        }
    }

    /// Views drawn again each frame.
    pub fn per_frame(self) -> usize {
        match self {
            LampShadows::Off => 0,
            LampShadows::Low => 3,
            LampShadows::Medium => 8,
            LampShadows::High => 16,
            LampShadows::Max => 32,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            LampShadows::Off => "Off",
            LampShadows::Low => "Low",
            LampShadows::Medium => "Medium",
            LampShadows::High => "High",
            LampShadows::Max => "Max",
        }
    }
}

/// The most views drawn in one frame at any setting (each needs its own small buffer).
pub const MOST_PER_FRAME: usize = 32;

/// How many views a lamp's shadow takes: a spot or panel one, anything shining all round six.
pub fn faces(l: &PointLight) -> u32 {
    if l.spot.is_some() || is_panel(l) {
        1
    } else {
        6
    }
}

fn is_panel(l: &PointLight) -> bool {
    l.spot.is_none() && l.along.length_squared() > 1e-8 && l.across.length_squared() > 1e-8
}

/// A lamp's shadow views (one or six), each from the lamp out to its reach.
pub fn views(l: &PointLight) -> Vec<Mat4> {
    let far = l.range.max(0.1);
    if let Some(s) = l.spot {
        return vec![spot_view(l.position, s, far)];
    }
    if is_panel(l) {
        // a panel shines from its front (-(across × along)... the shader's `facing`), over a wide cone
        let facing = -l.along.cross(l.across).normalize_or(Vec3::Z);
        let up = if facing.z.abs() > 0.9 { Vec3::Y } else { Vec3::Z };
        let proj = glam::camera::rh::proj::directx::perspective(140.0f32.to_radians(), 1.0, 0.05, far);
        return vec![proj * glam::camera::rh::view::look_at_mat4(l.position + facing * 0.02, l.position + facing, up)];
    }
    let proj = glam::camera::rh::proj::directx::perspective(92.0f32.to_radians(), 1.0, 0.05, far);
    [(Vec3::X, Vec3::Z), (Vec3::NEG_X, Vec3::Z), (Vec3::Y, Vec3::Z), (Vec3::NEG_Y, Vec3::Z), (Vec3::Z, Vec3::Y), (Vec3::NEG_Z, Vec3::Y)]
        .into_iter()
        .map(|(d, up)| proj * glam::camera::rh::view::look_at_mat4(l.position, l.position + d, up))
        .collect()
}

fn spot_view(at: Vec3, s: Spot, far: f32) -> Mat4 {
    let d = s.direction.normalize_or(Vec3::NEG_Z);
    let up = if d.z.abs() > 0.9 { Vec3::Y } else { Vec3::Z };
    let fov = (s.outer.clamp(1.0, 89.0) * 2.0 + 4.0).min(170.0);
    glam::camera::rh::proj::directx::perspective(fov.to_radians(), 1.0, 0.05, far) * glam::camera::rh::view::look_at_mat4(at, at + d, up)
}

/// How much a lamp's shadow matters to the camera: bright, near and in view first (0: out of view or dark).
pub fn importance(l: &PointLight, camera: &Camera, aspect: f32) -> f32 {
    let planes = instancing::frustum_planes(camera.view_proj(aspect));
    let r = l.range.max(0.01);
    if !planes.iter().all(|p| p.truncate().dot(l.position) + p.w >= -r) {
        return 0.0;
    }
    let bright = (l.color[0] * 0.2126 + l.color[1] * 0.7152 + l.color[2] * 0.0722).max(0.0) * l.intensity.max(0.0);
    let gap = (l.position.distance(camera.eye) - r).max(0.0);
    bright * r / (1.0 + gap * gap)
}

/// Which lamps get atlas shadows this frame: wanting one (a spot, or `shadows` on), not among `skip` (those
/// with their own maps), most important first, as many as fit in `layers` views. Their places in the list.
pub fn choose(lights: &[PointLight], skip: &[usize], camera: &Camera, aspect: f32, layers: u32) -> Vec<usize> {
    let mut wanted: Vec<(usize, f32)> = lights
        .iter()
        .enumerate()
        .filter(|(k, l)| (l.spot.is_some() || l.shadows) && !skip.contains(k))
        .map(|(k, l)| (k, importance(l, camera, aspect)))
        .filter(|(_, s)| *s > 0.0)
        .collect();
    wanted.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut left = layers;
    let mut out = Vec::new();
    for (k, _) in wanted {
        let n = faces(&lights[k]);
        if n <= left {
            left -= n;
            out.push(k);
        }
        if left == 0 {
            break;
        }
    }
    out
}

/// A lamp's shadow as last drawn: what it looked like then (a move means drawing again) and its layers.
#[derive(Clone, Debug, PartialEq)]
struct Held {
    shape: [f32; 14],
    layers: Vec<u32>,
    /// The frame each layer was last drawn (None: not yet).
    drawn: Vec<Option<u64>>,
}

fn shape(l: &PointLight) -> [f32; 14] {
    let s = l.spot.unwrap_or(Spot { direction: Vec3::ZERO, inner: 0.0, outer: 0.0 });
    [l.position.x, l.position.y, l.position.z, l.range, s.direction.x, s.direction.y, s.direction.z, s.outer, l.along.x, l.along.y, l.along.z, l.across.x, l.across.y, l.across.z]
}

/// One view the shader reads: where it looks, its layer, whether it's drawn yet, its texel size, how many views the
/// lamp has (on the first).
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct AtlasView {
    pub view_proj: [[f32; 4]; 4],
    pub info: [f32; 4],
}

/// This frame's plan: per chosen lamp (its place in the scene's list) its first entry in `views`; the views to
/// draw (entry, layer, matrix).
#[derive(Debug, Default)]
pub struct Plan {
    pub first: HashMap<usize, u32>,
    pub views: Vec<AtlasView>,
    pub draw: Vec<(u32, Mat4)>,
}

/// The atlas's bookkeeping between frames (CPU side).
#[derive(Debug, Default)]
pub struct Atlas {
    held: HashMap<usize, Held>,
    frame: u64,
    layers: u32,
}

impl Atlas {
    /// Plans this frame: which lamps hold which layers, and which views to draw again (at most `per_frame`).
    pub fn plan(&mut self, lights: &[PointLight], chosen: &[usize], layers: u32, per_frame: usize, size: u32) -> Plan {
        self.frame += 1;
        if layers != self.layers {
            self.held.clear();
            self.layers = layers;
        }
        // lamps no longer chosen (or changed kind) give their layers back
        self.held.retain(|k, h| chosen.contains(k) && lights.get(*k).is_some_and(|l| faces(l) as usize == h.layers.len()));
        let mut used: Vec<bool> = vec![false; layers as usize];
        for h in self.held.values() {
            for &l in &h.layers {
                used[l as usize] = true;
            }
        }
        let mut free = (0..layers).filter(|l| !used[*l as usize]);
        for &k in chosen {
            let l = &lights[k];
            let now = shape(l);
            let n = faces(l) as usize;
            match self.held.get_mut(&k) {
                Some(h) if h.shape == now => {}
                Some(h) => {
                    // moved: drawn again
                    h.shape = now;
                    h.drawn.iter_mut().for_each(|d| *d = None);
                }
                None => {
                    let got: Vec<u32> = free.by_ref().take(n).collect();
                    if got.len() == n {
                        self.held.insert(k, Held { shape: now, layers: got, drawn: vec![None; n] });
                    }
                }
            }
        }
        // what to draw: never-drawn views first (most important lamp first, as chosen), then the oldest
        let mut todo: Vec<(usize, usize, u64)> = Vec::new();
        for (rank, &k) in chosen.iter().enumerate() {
            if let Some(h) = self.held.get(&k) {
                for (f, d) in h.drawn.iter().enumerate() {
                    todo.push((k, f, d.map(|x| x + 1).unwrap_or(0) * 100_000 + rank as u64));
                }
            }
        }
        todo.sort_by_key(|t| t.2);
        let mut plan = Plan::default();
        let mut mats: HashMap<usize, Vec<Mat4>> = HashMap::new();
        for &(k, f, _) in todo.iter().take(per_frame.min(MOST_PER_FRAME)) {
            let m = mats.entry(k).or_insert_with(|| views(&lights[k]))[f];
            let h = self.held.get_mut(&k).expect("listed above");
            plan.draw.push((h.layers[f], m));
            h.drawn[f] = Some(self.frame);
        }
        // the shader's list: each chosen lamp's views in a row
        for &k in chosen {
            let Some(h) = self.held.get(&k) else { continue };
            let ms = mats.entry(k).or_insert_with(|| views(&lights[k]));
            plan.first.insert(k, plan.views.len() as u32);
            for (f, &layer) in h.layers.iter().enumerate() {
                plan.views.push(AtlasView { view_proj: ms[f].to_cols_array_2d(), info: [layer as f32, if h.drawn[f].is_some() { 1.0 } else { 0.0 }, 1.0 / size.max(1) as f32, h.layers.len() as f32] });
            }
        }
        plan
    }

    /// Lamps holding layers now.
    pub fn held(&self) -> usize {
        self.held.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lamp(x: f32, y: f32, intensity: f32) -> PointLight {
        PointLight { position: Vec3::new(x, y, 3.0), color: [1.0; 3], intensity, range: 6.0, spot: None, shadows: true, size: 0.0, along: Vec3::ZERO, across: Vec3::ZERO }
    }

    fn panel(x: f32, y: f32) -> PointLight {
        PointLight { along: Vec3::new(0.6, 0.0, 0.0), across: Vec3::new(0.0, 0.3, 0.0), ..lamp(x, y, 5.0) }
    }

    fn cam() -> Camera {
        Camera { eye: Vec3::new(0.0, -10.0, 1.6), target: Vec3::new(0.0, 0.0, 1.6), ..Camera::default() }
    }

    #[test]
    fn panels_and_spots_take_one_view_lamps_six() {
        assert_eq!(faces(&panel(0.0, 0.0)), 1);
        assert_eq!(faces(&lamp(0.0, 0.0, 1.0)), 6);
        assert_eq!(views(&lamp(0.0, 0.0, 1.0)).len(), 6);
        // a ceiling panel facing down looks down
        let v = views(&panel(0.0, 0.0))[0];
        let below = v * Vec3::new(0.0, 0.0, 1.0).extend(1.0);
        assert!(below.w > 0.0 && (below.x / below.w).abs() < 0.1 && (below.y / below.w).abs() < 0.1, "the floor under it is in the middle of its view");
        let above = v * Vec3::new(0.0, 0.0, 5.0).extend(1.0);
        assert!(above.w <= 0.0, "nothing above it is in its view");
    }

    #[test]
    fn the_brightest_nearest_lamps_in_view_are_chosen_first() {
        let lights = vec![lamp(0.0, 40.0, 5.0), lamp(0.0, 0.0, 5.0), lamp(0.0, -60.0, 50.0), lamp(1.0, 0.0, 20.0), panel(2.0, 2.0)];
        let picked = choose(&lights, &[], &cam(), 1.5, 13);
        // the one behind the camera is left out; the bright near one first; the far one last (the panel fits)
        assert!(!picked.contains(&2));
        assert_eq!(picked[0], 3);
        assert!(picked.contains(&1) && picked.contains(&4));
        assert!(!picked.contains(&0), "13 views: two lamps (12) and the panel (1); the far lamp doesn't fit");
        // the ones with their own maps are skipped
        assert!(!choose(&lights, &[3], &cam(), 1.5, 64).contains(&3));
        assert!(choose(&lights, &[], &cam(), 1.5, 0).is_empty());
    }

    #[test]
    fn hundreds_of_panels_share_the_atlas_and_only_a_few_are_drawn_a_frame() {
        let lights: Vec<PointLight> = (0..300).map(|i| panel((i % 20) as f32 * 2.0 - 20.0, (i / 20) as f32 * 2.0)).collect();
        let s = LampShadows::Max;
        let chosen = choose(&lights, &[], &cam(), 1.5, s.layers());
        assert_eq!(chosen.len(), 256, "a view each, the atlas full");
        let mut atlas = Atlas::default();
        let p1 = atlas.plan(&lights, &chosen, s.layers(), s.per_frame(), s.size());
        assert_eq!(p1.draw.len(), 32, "only a frame's budget drawn");
        assert_eq!(p1.views.iter().filter(|v| v.info[1] > 0.5).count(), 32, "the rest shine unshadowed until drawn");
        // over 8 frames every view gets drawn once
        let mut p = p1;
        for _ in 0..7 {
            p = atlas.plan(&lights, &chosen, s.layers(), s.per_frame(), s.size());
        }
        assert!(p.views.iter().all(|v| v.info[1] > 0.5), "all drawn after 8 frames");
        // layers are all different
        let mut layers: Vec<u32> = p.views.iter().map(|v| v.info[0] as u32).collect();
        layers.sort();
        layers.dedup();
        assert_eq!(layers.len(), 256);
        // then the oldest are drawn again in turn (moving things under still lamps catch up)
        let again = atlas.plan(&lights, &chosen, s.layers(), s.per_frame(), s.size());
        assert_eq!(again.draw.len(), 32);
    }

    #[test]
    fn a_moved_lamp_is_drawn_again_first_and_keeps_its_layers() {
        let mut lights = vec![lamp(0.0, 0.0, 5.0), panel(2.0, 0.0), panel(-2.0, 0.0)];
        let chosen = choose(&lights, &[], &cam(), 1.5, 24);
        let mut atlas = Atlas::default();
        for _ in 0..4 {
            atlas.plan(&lights, &chosen, 24, 3, 128);
        }
        let before = atlas.plan(&lights, &chosen, 24, 3, 128);
        let first = before.first[&2];
        let layer = before.views[first as usize].info[0];
        lights[2].position.x += 0.5;
        let after = atlas.plan(&lights, &chosen, 24, 3, 128);
        assert_eq!(after.views[after.first[&2] as usize].info[0], layer, "same layer");
        assert_eq!(after.draw[0].0, layer as u32, "the moved panel is drawn first");
        // a lamp no longer chosen gives its layers back
        let fewer = atlas.plan(&lights, &[2], 24, 3, 128);
        assert_eq!(fewer.views.len(), 1);
        assert_eq!(atlas.held(), 1);
    }
}
