//! Animated crowds: hundreds or thousands of the same character, each walking, idling or cheering on its own, for
//! about the cost of one set of copies (the anime RPG's towns, Noclip Protocol's hordes, Iron Horizon's platforms).
//!
//! Every clip a crowd plays is baked ahead of time into a picture of numbers (`BakedFrames`): a row for each frame
//! (`BAKE_FPS` a second), three texels for each bone (the rows of its matrix, from the mesh at rest to the pose).
//! The copies are an ordinary instanced set (`Renderer::add_instances`) whose places carry, in their spare corners,
//! which clip to play, how fast and from when (`crowd_place`); the vertex shader reads the two frames either side
//! of the copy's moment and mixes them (shader.wgsl `baked_skin`). No bones are sent per copy, so a crowd that
//! stands still costs nothing on the processor, and one that moves only sends its places.
//!
//! Far away a copy is an impostor (`impostor_place`): a flat card turned to the camera showing one cell of a
//! picture of the character drawn from several sides (made by `hearth-game::crowd::bake_impostors`).
//!
//! The technique is the well-known "vertex animation / animation texture" one (GPU Gems 3, ch. 2, "Animated Crowd
//! Rendering", NVIDIA, 2007); our own code.

use glam::{Mat4, Vec4};

/// Frames a second the clips are baked at (and played back at, mixing two frames for in-between moments).
pub const BAKE_FPS: f32 = 30.0;
/// The most bones a baked skeleton can have (three texels a bone in a picture up to 8192 wide).
pub const MAX_BAKED_BONES: usize = 2730;
/// The fastest a copy can play its clip (its speed shares a number with the clip's length in frames).
pub const MAX_SPEED: f32 = 3.99;

/// A crowd's baked animation on the graphics card (`Renderer::add_baked_animation`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BakedAnimId(pub(crate) u32);

/// What an instanced set of copies is: a crowd playing baked clips, or far impostor cards.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrowdDraw {
    Baked(BakedAnimId),
    Impostor,
}

/// Crowds whose places are new every frame, sent to the card all together: people in hundreds of different clothes cost
/// one upload and a draw for each kind of garment, not a cull and a buffer each (as `Instanced` does, which is for
/// forests that stay). Give only those in view.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Crowds {
    /// Everyone's places (`crowd_place`, `of_person`), those of one draw side by side.
    pub places: Vec<Mat4>,
    pub draws: Vec<CrowdOf>,
}

/// One mesh drawn at `count` of the places from `first` on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CrowdOf {
    pub mesh: crate::MeshId,
    pub material: crate::Material,
    pub first: u32,
    pub count: u32,
    pub moves: CrowdDraw,
    /// Far off: no shadows, nor in mirrors.
    pub far: bool,
}

/// One baked clip: where its frames start (a row each) and how many.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BakedClip {
    pub name: String,
    pub first: u32,
    pub frames: u32,
}

/// Every clip of a crowd's character, baked: for each frame, each bone's matrix (from the mesh at rest to the pose,
/// seen from the mesh), frame after frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BakedFrames {
    pub bones: usize,
    pub clips: Vec<BakedClip>,
    /// `rows() * bones` matrices: row r's bones are `matrices[r * bones..(r + 1) * bones]`.
    pub matrices: Vec<Mat4>,
    /// Each person's own colours, `COLORS` for each one after the other (linear), for materials dyed by them
    /// (`DyeTo::Person`); a copy says who it is with `of_person`.
    pub colors: Vec<[f32; 3]>,
}

/// How many colours each person of a crowd has.
pub const COLORS: usize = 8;

/// This copy's place, worn by person `k` (whose colours are `BakedFrames::colors[k * COLORS..]`).
pub fn of_person(mut place: Mat4, k: usize) -> Mat4 {
    place.w_axis.w = (k + 2) as f32;
    place
}

impl BakedFrames {
    pub fn new(bones: usize) -> BakedFrames {
        BakedFrames { bones, clips: Vec::new(), matrices: Vec::new(), colors: Vec::new() }
    }

    /// Adds a clip's frames (each a matrix per bone); gives its number.
    pub fn push_clip(&mut self, name: &str, frames: Vec<Vec<Mat4>>) -> Result<usize, String> {
        if frames.is_empty() {
            return Err(format!("the clip {name:?} has no frames to bake"));
        }
        if let Some(f) = frames.iter().find(|f| f.len() != self.bones) {
            return Err(format!("the clip {name:?} has a frame with {} bones; the skeleton has {}", f.len(), self.bones));
        }
        let first = self.rows();
        self.clips.push(BakedClip { name: name.to_string(), first, frames: frames.len() as u32 });
        self.matrices.extend(frames.into_iter().flatten());
        Ok(self.clips.len() - 1)
    }

    /// The clip with this name.
    pub fn clip(&self, name: &str) -> Option<&BakedClip> {
        self.clips.iter().find(|c| c.name.eq_ignore_ascii_case(name))
    }

    /// Rows (frames of every clip together).
    pub fn rows(&self) -> u32 {
        self.matrices.len().checked_div(self.bones).unwrap_or(0) as u32
    }

    /// Rows the people's colours take under them.
    pub fn color_rows(&self) -> u32 {
        (self.colors.len() as u32).div_ceil((self.bones as u32 * 3).max(1))
    }

    /// Whether it fits a picture this card can hold (`max` texels a side), in plain words if not.
    pub fn check(&self, max: u32) -> Result<(), String> {
        if self.bones > MAX_BAKED_BONES || (self.bones * 3) as u32 > max {
            return Err(format!("a crowd's skeleton can have at most {} bones here; this one has {}", (max / 3).min(MAX_BAKED_BONES as u32), self.bones));
        }
        if self.rows() + self.color_rows() > max {
            return Err(format!("{} baked frames is more than fit ({max}); bake fewer clips or at a lower rate", self.rows()));
        }
        if self.bones > 0 && !self.matrices.len().is_multiple_of(self.bones) {
            return Err("the baked frames don't line up with the skeleton's bones".into());
        }
        Ok(())
    }

    /// The picture's texels, row after row (width `bones * 3`): each bone's matrix as its three top rows.
    pub fn texels(&self) -> (Vec<[f32; 4]>, u32, u32) {
        if self.bones == 0 || self.matrices.is_empty() {
            return (vec![[0.0; 4]], 1, 1);
        }
        let mut out = Vec::with_capacity(self.matrices.len() * 3);
        for m in &self.matrices {
            for r in 0..3 {
                out.push(m.row(r).to_array());
            }
        }
        out.extend(self.colors.iter().map(|c| [c[0], c[1], c[2], 1.0]));
        let rows = self.rows() + self.color_rows();
        out.resize(rows as usize * self.bones * 3, [0.0; 4]);
        (out, (self.bones * 3) as u32, rows)
    }

    /// What the card does for a copy (shader.wgsl `baked_skin`), on the processor: the clip's bones at `time`
    /// seconds for a copy playing at `speed` from `start` (the two frames either side mixed). For tests and for
    /// a full character taking over from its crowd copy without a jump.
    pub fn sample(&self, clip: &BakedClip, time: f32, speed: f32, start: f32) -> Vec<Mat4> {
        let (a, b, k) = frame_at(clip.frames, time, speed, start);
        (0..self.bones)
            .map(|bone| {
                let ma = self.matrices[(clip.first + a) as usize * self.bones + bone];
                let mb = self.matrices[(clip.first + b) as usize * self.bones + bone];
                mix(ma, mb, k)
            })
            .collect()
    }
}

/// The two frames either side of a copy's moment and how far between them: as the shader works it out.
pub fn frame_at(frames: u32, time: f32, speed: f32, start: f32) -> (u32, u32, f32) {
    let frames = frames.max(1);
    let n = frames as f32;
    let f = (time * speed.clamp(0.0, MAX_SPEED) + start) * BAKE_FPS;
    let fm = f - (f / n).floor() * n;
    let a = (fm.floor() as u32) % frames;
    (a, (a + 1) % frames, fm - fm.floor())
}

fn mix(a: Mat4, b: Mat4, k: f32) -> Mat4 {
    Mat4::from_cols(a.x_axis * (1.0 - k) + b.x_axis * k, a.y_axis * (1.0 - k) + b.y_axis * k, a.z_axis * (1.0 - k) + b.z_axis * k, a.w_axis * (1.0 - k) + b.w_axis * k)
}

/// A crowd copy's place: where it stands (`place`, an ordinary transform), and in its spare corners which clip,
/// how fast (0 holds the pose at `start`; up to `MAX_SPEED`) and from when (seconds into the clip at time 0).
pub fn crowd_place(place: Mat4, clip: &BakedClip, speed: f32, start: f32) -> Mat4 {
    let mut m = plain(place);
    m.x_axis.w = clip.first as f32;
    m.y_axis.w = clip.frames.max(1) as f32 + speed.clamp(0.0, MAX_SPEED) / 4.0;
    m.z_axis.w = start;
    m
}

/// A far impostor card's place, showing cell `cell` of an atlas `cols` across and `rows` down.
pub fn impostor_place(place: Mat4, cell: u32, cols: u32, rows: u32) -> Mat4 {
    let mut m = plain(place);
    m.x_axis.w = cell as f32;
    m.y_axis.w = cols.max(1) as f32;
    m.z_axis.w = rows.max(1) as f32;
    m
}

/// What a crowd copy's place says: (clip's first row, frames, speed, start), as the card reads it.
pub fn read_place(m: Mat4) -> (u32, u32, f32, f32) {
    let frames = (m.y_axis.w + 0.001).floor();
    ((m.x_axis.w + 0.5) as u32, frames as u32, (m.y_axis.w - frames).clamp(0.0, 1.0) * 4.0, m.z_axis.w)
}

/// A place with its spare corners cleared (what the card draws it at).
pub fn plain(m: Mat4) -> Mat4 {
    Mat4::from_cols(m.x_axis.truncate().extend(0.0), m.y_axis.truncate().extend(0.0), m.z_axis.truncate().extend(0.0), Vec4::new(m.w_axis.x, m.w_axis.y, m.w_axis.z, 1.0))
}

/// The baked picture on the card (rgba32float, read texel by texel).
pub(crate) fn upload(device: &wgpu::Device, queue: &wgpu::Queue, frames: &BakedFrames) -> wgpu::TextureView {
    let (texels, width, height) = frames.texels();
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("crowd: baked animation"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba32Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo { texture: &texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        bytemuck::cast_slice(&texels),
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width * 16), rows_per_image: Some(height) },
        wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
    );
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{Quat, Vec3};

    fn two_bone_clip() -> BakedFrames {
        let mut b = BakedFrames::new(2);
        let frames: Vec<Vec<Mat4>> = (0..30).map(|f| vec![Mat4::IDENTITY, Mat4::from_rotation_z(f as f32 / 30.0 * std::f32::consts::TAU)]).collect();
        b.push_clip("Spin", frames).unwrap();
        b.push_clip("Hold", vec![vec![Mat4::from_translation(Vec3::X), Mat4::IDENTITY]]).unwrap();
        b
    }

    #[test]
    fn clips_are_baked_row_after_row_and_read_back_between_frames() {
        let b = two_bone_clip();
        assert_eq!(b.rows(), 31);
        assert_eq!(b.clip("hold").unwrap().first, 30);
        let (tex, w, h) = b.texels();
        assert_eq!((w, h, tex.len()), (6, 31, 6 * 31));
        // Bone 1 of frame 0 is the identity: its top row is (1, 0, 0, 0).
        assert_eq!(tex[3], [1.0, 0.0, 0.0, 0.0]);
        let spin = b.clip("Spin").unwrap().clone();
        // A quarter of a second in at speed 1: frame 7.5, half way between 7 and 8.
        let (a, n, k) = frame_at(spin.frames, 0.25, 1.0, 0.0);
        assert_eq!((a, n), (7, 8));
        assert!((k - 0.5).abs() < 1e-4);
        // Looping: a whole second later it's back at the same frame.
        assert_eq!(frame_at(spin.frames, 1.25, 1.0, 0.0).0, 7);
        // Played twice as fast and started a quarter of a second in: frame 22.5.
        assert_eq!(frame_at(spin.frames, 0.25, 2.0, 0.25).0, 22);
        let bones = b.sample(&spin, 0.25, 0.0, 0.25);
        let turned = bones[1].transform_vector3(Vec3::X);
        assert!(turned.angle_between(Quat::from_rotation_z(7.5 / 30.0 * std::f32::consts::TAU) * Vec3::X) < 0.02, "{turned:?}");
    }

    #[test]
    fn a_copy_carries_its_clip_in_its_spare_corners_and_is_drawn_where_it_stands() {
        let b = two_bone_clip();
        let spin = b.clip("Spin").unwrap();
        let at = Mat4::from_scale_rotation_translation(Vec3::splat(1.5), Quat::from_rotation_z(0.7), Vec3::new(3.0, -2.0, 0.5));
        let m = crowd_place(at, spin, 1.25, 0.4);
        assert_eq!(read_place(m), (0, 30, 1.25, 0.4));
        assert!(plain(m).abs_diff_eq(at, 1e-6), "the card draws it where it stands");
        // The cull reads only the corners' xyz: the middle and size are unchanged.
        assert!((m.transform_point3(Vec3::ZERO) - Vec3::new(3.0, -2.0, 0.5)).length() < 1e-6);
        let imp = impostor_place(at, 13, 8, 4);
        assert_eq!((imp.x_axis.w, imp.y_axis.w, imp.z_axis.w), (13.0, 8.0, 4.0));
        assert!(b.check(8192).is_ok());
        assert!(BakedFrames::new(3000).check(8192).is_err());
        let mut bad = BakedFrames::new(2);
        assert!(bad.push_clip("Broken", vec![vec![Mat4::IDENTITY]]).unwrap_err().contains("1 bones"));
    }
}
