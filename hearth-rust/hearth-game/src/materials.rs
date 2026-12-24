//! Materials as files (`name.material.json`): a colour, how metal and how rough, a glow, and pictures (colour,
//! bumps, rough/metal, glow). Things use one with `UseMaterial`; change the file and everything using it changes.
//! The editor's material editor makes and changes them.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use hearth_render::{DataKind, Material, Renderer, TextureId};
use hearth_world::{Entity, World};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MaterialFile {
    /// Linear colour and alpha.
    pub color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub emissive: [f32; 3],
    /// Pictures, from the material file's folder: colour, bumps (a normal map), rough (green) and metal (blue), glow.
    pub texture: Option<String>,
    pub normal_map: Option<String>,
    pub metal_rough_map: Option<String>,
    pub emissive_map: Option<String>,
    /// The rough-and-metal map's red holds ambient occlusion (packed occlusion-rough-metal pictures).
    pub occlusion_in_red: bool,
    /// How deep the bumps look (1 as drawn).
    pub normal_strength: f32,
    /// The pictures repeat every this many metres, laid on in the world (0: the model's own coordinates).
    pub texture_scale: f32,
    /// Wear: yellowed with age and damp patches (0 to 1), and paler round stains.
    pub yellowing: f32,
    pub damp: f32,
    pub fade_under_stains: bool,
    /// Damp rises this high from the floor (metres; 0: anywhere), its patches' edges this soft.
    pub damp_height: f32,
    pub damp_softness: f32,
    /// Under cover (indoors, under a roof): the weather (rain, snow, dirt) doesn't reach it.
    pub sheltered: bool,
    /// Casts no shadow (grass, small ground cover).
    pub no_shadow: bool,
    /// Close-up depth: a height map picture (white high), how deep (metres); and how far up it blends into the ground.
    pub height_map: Option<String>,
    pub height_scale: f32,
    pub ground_blend: f32,
    /// Sways in the wind (grass 0.02).
    pub sway: f32,
    /// Its own shader: a WGSL file with `fn hearth_surface(s: Surface) -> Surface` (empty: the built-in one).
    pub shader: String,
    /// Made on the Material canvas: its blocks and wires (kept so the canvas opens it again).
    pub canvas: Option<serde_json::Value>,
    /// Atom's material types: "standard", "enhanced", "skin", "eye", "hair" or "glass"; the clear coat; skin's
    /// scattered colour; an occlusion picture of its own.
    pub kind: String,
    pub clear_coat: f32,
    pub scatter: [f32; 3],
    pub occlusion_map: Option<String>,
    /// Its colour from the level's virtual texture (a huge ground picture streamed in pages).
    pub virtual_texture: bool,
    /// The height map really moves the surface up close (a finer mesh), not only looks deep.
    pub displace: bool,
    /// Cut out where the colour's alpha is under this (leaves, needles, grass cards). 0: off.
    pub alpha_cutoff: f32,
    /// Both sides drawn (leaves, cards).
    pub double_sided: bool,
    /// Dims with the nearest flickering lamp within `flicker_reach` metres (the Material canvas's Flicker with nearby
    /// light): 0 steady, 1 just as much as the lamp.
    pub flicker_follow: f32,
    pub flicker_reach: f32,
}

impl Default for MaterialFile {
    fn default() -> MaterialFile {
        MaterialFile { color: [0.8, 0.8, 0.8, 1.0], metallic: 0.0, roughness: 0.5, emissive: [0.0; 3], texture: None, normal_map: None, metal_rough_map: None, emissive_map: None, occlusion_in_red: false, normal_strength: 1.0, texture_scale: 0.0, yellowing: 0.0, damp: 0.0, fade_under_stains: false, damp_height: 0.0, damp_softness: 0.12, sheltered: false, no_shadow: false, height_map: None, height_scale: 0.05, ground_blend: 0.0, sway: 0.0, shader: String::new(), canvas: None, kind: "standard".into(), clear_coat: 0.0, scatter: [0.9, 0.3, 0.2], occlusion_map: None, virtual_texture: false, displace: false, alpha_cutoff: 0.0, double_sided: false, flicker_follow: 0.0, flicker_reach: 4.0 }
    }
}

impl MaterialFile {
    pub fn load(path: &Path) -> Result<MaterialFile, String> {
        match hearth_save::load(path) {
            hearth_save::Loaded::Good(v) | hearth_save::Loaded::FromBackup(v) => serde_json::from_value(v).map_err(|e| format!("{}: {e}", path.display())),
            hearth_save::Loaded::Missing => Err(format!("there's no material at {}", path.display())),
            hearth_save::Loaded::Broken(why) => Err(why),
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        hearth_save::write_atomic(path, text.as_bytes())
    }
}

/// "Use this material file" (saved in levels).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UseMaterial {
    pub file: String,
}

/// The default material library (Atom's default materials): ready-made looks for blocking out and dressing a
/// level, as (file name, material).
pub fn library() -> Vec<(&'static str, MaterialFile)> {
    let m = |color: [f32; 4], metallic: f32, roughness: f32| MaterialFile { color, metallic, roughness, ..MaterialFile::default() };
    vec![
        ("concrete", m([0.42, 0.41, 0.39, 1.0], 0.0, 0.9)),
        ("brick", m([0.45, 0.18, 0.12, 1.0], 0.0, 0.85)),
        ("plaster", m([0.8, 0.78, 0.74, 1.0], 0.0, 0.8)),
        ("wood", m([0.42, 0.27, 0.15, 1.0], 0.0, 0.65)),
        ("varnished-wood", m([0.38, 0.22, 0.11, 1.0], 0.0, 0.3)),
        ("steel", m([0.56, 0.57, 0.58, 1.0], 1.0, 0.35)),
        ("brushed-metal", m([0.6, 0.6, 0.6, 1.0], 1.0, 0.55)),
        ("rusty-metal", m([0.38, 0.2, 0.1, 1.0], 0.6, 0.85)),
        ("gold", m([1.0, 0.77, 0.34, 1.0], 1.0, 0.25)),
        ("copper", m([0.95, 0.64, 0.54, 1.0], 1.0, 0.3)),
        ("plastic", m([0.8, 0.8, 0.8, 1.0], 0.0, 0.35)),
        ("rubber", m([0.05, 0.05, 0.05, 1.0], 0.0, 0.95)),
        ("glass", m([0.85, 0.92, 0.95, 0.25], 0.0, 0.05)),
        ("water", m([0.1, 0.25, 0.3, 0.6], 0.0, 0.02)),
        ("fabric", m([0.35, 0.3, 0.45, 1.0], 0.0, 1.0)),
        ("carpet-yellow", m([0.62, 0.55, 0.28, 1.0], 0.0, 1.0)),
        ("wallpaper-yellow", m([0.78, 0.71, 0.42, 1.0], 0.0, 0.85)),
        ("ceiling-tile", m([0.75, 0.74, 0.7, 1.0], 0.0, 0.95)),
        ("fluorescent-panel", MaterialFile { color: [1.0, 1.0, 0.97, 1.0], roughness: 0.4, emissive: [4.0, 4.0, 3.8], ..MaterialFile::default() }),
        ("dev-grey", m([0.5, 0.5, 0.5, 1.0], 0.0, 0.7)),
    ]
}

/// Writes the library into a project (`materials/<name>.material.json`), leaving any file already there alone (a
/// changed one is the project's own). Gives the files written.
pub fn write_library(folder: &Path) -> Result<Vec<PathBuf>, String> {
    let dir = folder.join("materials");
    std::fs::create_dir_all(&dir).map_err(|e| format!("can't make {}: {e}", dir.display()))?;
    let mut written = Vec::new();
    for (name, m) in library() {
        let path = dir.join(format!("{name}.material.json"));
        if path.exists() {
            continue;
        }
        m.save(&path)?;
        written.push(path);
    }
    Ok(written)
}

/// Material files and pictures already loaded (each loaded again when its file changes).
#[derive(Default)]
pub struct MaterialCache {
    files: HashMap<PathBuf, (Option<SystemTime>, Result<Material, String>)>,
    pictures: HashMap<(PathBuf, u8), Option<TextureId>>,
    /// Material shaders (WGSL files) already made, by file.
    shaders: HashMap<PathBuf, Option<hearth_render::MaterialShaderId>>,
    /// A material being edited, used in the level instead of its file until it's saved (the material editor's
    /// "Live in the level"): the file, and what it is now.
    pub live: Option<(PathBuf, MaterialFile)>,
    live_built: Option<(PathBuf, MaterialFile, Material)>,
    /// Each file's Flicker with nearby light: (how much, metres).
    follow: HashMap<PathBuf, (f32, f32)>,
}

fn modified(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

fn picture(renderer: &mut Renderer, cache: &mut HashMap<(PathBuf, u8), Option<TextureId>>, path: PathBuf, kind: u8, notes: &mut Vec<String>) -> Option<TextureId> {
    if let Some(t) = cache.get(&(path.clone(), kind)) {
        return *t;
    }
    let t = match image::open(&path) {
        Ok(img) => {
            let rgba = img.to_rgba8();
            let (w, h) = rgba.dimensions();
            let r = match kind {
                1 => renderer.add_data_texture(&rgba, w, h, DataKind::Normal),
                2 => renderer.add_data_texture(&rgba, w, h, DataKind::Linear),
                _ => renderer.add_texture(&rgba, w, h),
            };
            r.map_err(|e| notes.push(format!("{}: {e}", path.display()))).ok()
        }
        Err(e) => {
            notes.push(format!("can't read the picture {}: {e}", path.display()));
            None
        }
    };
    cache.insert((path, kind), t);
    t
}

impl MaterialCache {
    /// The material a material file makes, its pictures (named from `dir`) loaded once.
    pub fn build(&mut self, renderer: &mut Renderer, dir: &Path, f: &MaterialFile, notes: &mut Vec<String>) -> Material {
        let shader = if f.shader.trim().is_empty() {
            None
        } else {
            let path = dir.join(f.shader.trim());
            if !self.shaders.contains_key(&path) {
                let made = std::fs::read_to_string(&path).map_err(|e| format!("can't read the shader {}: {e}", path.display())).and_then(|code| renderer.add_material_shader(&code));
                let id = made.map_err(|e| notes.push(format!("{}: {e} (the built-in shader is used)", f.shader))).ok();
                self.shaders.insert(path.clone(), id);
            }
            self.shaders.get(&path).copied().flatten()
        };
        let mut pic = |p: &Option<String>, kind: u8| p.as_ref().filter(|s| !s.is_empty()).and_then(|s| picture(renderer, &mut self.pictures, dir.join(s), kind, notes));
        Material {
            lies_on: 0.0,
            color: f.color,
            metallic: f.metallic,
            roughness: f.roughness,
            emissive: f.emissive,
            texture: pic(&f.texture, 0),
            normal_map: pic(&f.normal_map, 1),
            metal_rough_map: pic(&f.metal_rough_map, 2),
            emissive_map: pic(&f.emissive_map, 0),
            occlusion_in_red: f.occlusion_in_red,
            uv_scale: f.texture_scale,
            normal_strength: f.normal_strength,
            yellowing: f.yellowing,
            damp: f.damp,
            fade_under_stains: f.fade_under_stains,
            damp_height: f.damp_height,
            damp_softness: f.damp_softness,
            sheltered: f.sheltered,
            no_shadow: f.no_shadow,
            height_map: pic(&f.height_map, 2),
            height_scale: f.height_scale,
            ground_blend: f.ground_blend,
            sway: f.sway,
            shader,
            kind: hearth_render::MaterialKind::from_name(&f.kind),
            clear_coat: f.clear_coat,
            scatter: f.scatter,
            occlusion_map: pic(&f.occlusion_map, 2),
            virtual_texture: f.virtual_texture,
            displace: f.displace,
            alpha_cutoff: f.alpha_cutoff,
            double_sided: f.double_sided,
            ink: true,
            painted_detail: 0.0,
            shade: None,
            through: 0.0,
            dye: None,
        }
    }

    /// A baked layered material on the graphics card: its pictures and the rest of its material.
    pub fn upload(&mut self, renderer: &mut Renderer, dir: &Path, b: &crate::layered::Baked, notes: &mut Vec<String>) -> Result<Material, String> {
        let color = renderer.add_texture(&b.color, b.size, b.size)?;
        let metal_rough = renderer.add_data_texture(&b.metal_rough, b.size, b.size, DataKind::Linear)?;
        let mut m = self.build(renderer, dir, &b.file, notes);
        m.texture = Some(color);
        m.metal_rough_map = Some(metal_rough);
        Ok(m)
    }

    /// The material a file makes (its pictures loaded), from the cache when the file hasn't changed.
    pub fn get(&mut self, renderer: &mut Renderer, path: &Path, notes: &mut Vec<String>) -> Result<Material, String> {
        // Being edited: what it is now, not what's saved.
        if let Some((p, f)) = self.live.clone() {
            if p == path {
                if let Some((bp, bf, m)) = &self.live_built {
                    if *bp == p && *bf == f {
                        return Ok(*m);
                    }
                }
                let m = self.build(renderer, path.parent().unwrap_or(Path::new(".")), &f, notes);
                self.follow.insert(p.clone(), (f.flicker_follow, f.flicker_reach));
                self.live_built = Some((p, f, m));
                return Ok(m);
            }
        }
        let when = modified(path);
        if let Some((w, m)) = self.files.get(path) {
            if *w == when {
                return m.clone();
            }
        }
        // A layered material: its slabs worked out into pictures once, then drawn like any material.
        if path.to_string_lossy().ends_with(".layered.json") {
            let dir = path.parent().unwrap_or(Path::new("."));
            let made = crate::layered::LayeredMaterial::load(path).and_then(|l| l.bake(dir, notes)).and_then(|b| self.upload(renderer, dir, &b, notes));
            self.files.insert(path.to_path_buf(), (when, made.clone()));
            return made;
        }
        let made = MaterialFile::load(path).map(|f| {
            self.follow.insert(path.to_path_buf(), (f.flicker_follow, f.flicker_reach));
            self.build(renderer, path.parent().unwrap_or(Path::new(".")), &f, notes)
        });
        self.files.insert(path.to_path_buf(), (when, made.clone()));
        made
    }
}

/// Gives everything with `UseMaterial` its file's material (part of `resolve`).
pub fn apply(world: &mut World, renderer: &mut Renderer, folder: &Path) -> Vec<String> {
    let mut notes = Vec::new();
    let mut cache = world.remove_resource::<MaterialCache>().unwrap_or_default();
    let users: Vec<(Entity, String)> = world.query::<UseMaterial>().map(|(e, u)| (e, u.file.clone())).collect();
    for (e, file) in users {
        let path = if Path::new(&file).is_absolute() { PathBuf::from(&file) } else { folder.join(&file) };
        let Ok(m) = cache.get(renderer, &path, &mut notes) else { continue };
        if let Some(model) = world.get_mut::<crate::Model>(e) {
            if model.material != m {
                model.material = m;
            }
        }
        // Flicker with nearby light: the drawn copy dims with the nearest flickering lamp (view.rs)
        match cache.follow.get(&path).copied().filter(|(amount, _)| *amount > 0.0) {
            Some((amount, reach)) => {
                let want = crate::view::FollowFlicker { amount, reach };
                if world.get::<crate::view::FollowFlicker>(e) != Some(&want) {
                    world.insert(e, want);
                }
            }
            None => {
                if world.has::<crate::view::FollowFlicker>(e) {
                    world.remove::<crate::view::FollowFlicker>(e);
                }
            }
        }
    }
    // Particles' pictures, from the same pictures already loaded.
    let wanting: Vec<(Entity, String)> = world
        .query::<crate::ParticleEmitter>()
        .filter(|(e, em)| world.get::<crate::ParticlePicture>(*e).map(|p| p.file.as_str()) != Some(em.picture.as_str()))
        .map(|(e, em)| (e, em.picture.clone()))
        .collect();
    for (e, file) in wanting {
        let texture = if file.is_empty() {
            None
        } else {
            let path = if Path::new(&file).is_absolute() { PathBuf::from(&file) } else { folder.join(&file) };
            picture(renderer, &mut cache.pictures, path, 0, &mut notes)
        };
        world.insert(e, crate::ParticlePicture { file, texture });
    }
    world.insert_resource(cache);
    // A note once per problem, not every frame.
    notes.sort();
    notes.dedup();
    notes
}

/// A ball lit from the top left, drawn on the processor: the material editor's preview (size × size, RGBA).
pub fn preview(m: &MaterialFile, size: usize) -> Vec<u8> {
    let mut px = vec![0u8; size * size * 4];
    let light = glam::Vec3::new(-0.5, 0.6, 0.65).normalize();
    let view = glam::Vec3::Z;
    let half = (light + view).normalize();
    let base = glam::Vec3::new(m.color[0], m.color[1], m.color[2]) * glam::Vec3::ONE.lerp(glam::Vec3::new(1.0, 0.84, 0.52), m.yellowing.clamp(0.0, 1.0) * 0.85);
    let rough = m.roughness.clamp(0.04, 1.0);
    let shine = 2.0 / (rough * rough).max(1e-3) - 2.0;
    for y in 0..size {
        for x in 0..size {
            let i = (y * size + x) * 4;
            let u = (x as f32 + 0.5) / size as f32 * 2.0 - 1.0;
            let v = 1.0 - (y as f32 + 0.5) / size as f32 * 2.0;
            let rr = u * u + v * v;
            // The backdrop: a soft check, so see-through and shine show.
            let check = if ((x / (size / 8).max(1)) + (y / (size / 8).max(1))).is_multiple_of(2) { 0.22 } else { 0.16 };
            let mut c = glam::Vec3::splat(check);
            if rr <= 1.0 {
                let n = glam::Vec3::new(u, v, (1.0 - rr).sqrt());
                let diffuse = n.dot(light).max(0.0);
                let spec_strength = 0.04 + 0.96 * m.metallic;
                let spec = n.dot(half).max(0.0).powf(shine) * (shine + 8.0) / 8.0 * spec_strength;
                let ambient = 0.12;
                let body = base * (1.0 - m.metallic) * (diffuse + ambient);
                let tint = base.lerp(glam::Vec3::ONE, 1.0 - m.metallic);
                // What it reflects: a bright sky above, a dark ground below (blurred by roughness), strongest at the
                // edges for non-metals (Fresnel), everywhere for metals.
                let refl = 2.0 * n.dot(view) * n - view;
                let up = (refl.y * 0.5 + 0.5).clamp(0.0, 1.0);
                let sharp = 1.0 - rough;
                let up = 0.5 + (up - 0.5) * (0.35 + 0.65 * sharp);
                let env = glam::Vec3::new(0.12, 0.1, 0.09).lerp(glam::Vec3::new(0.85, 0.88, 0.95), up);
                let fresnel = 0.04 + 0.96 * (1.0 - n.dot(view).max(0.0)).powi(5);
                let reflect = env * tint * (m.metallic + (1.0 - m.metallic) * fresnel) * (0.4 + 0.6 * sharp);
                let lit = body + tint * spec + reflect + glam::Vec3::from(m.emissive);
                let a = m.color[3];
                c = c * (1.0 - a) + lit * a;
            }
            // To the screen's colours (gamma).
            let g = c.clamp(glam::Vec3::ZERO, glam::Vec3::ONE).powf(1.0 / 2.2);
            px[i] = (g.x * 255.0) as u8;
            px[i + 1] = (g.y * 255.0) as u8;
            px[i + 2] = (g.z * 255.0) as u8;
            px[i + 3] = 255;
        }
    }
    px
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn material_files_round_trip_and_preview() {
        let d = std::env::temp_dir().join(format!("hearth-mat-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let m = MaterialFile { color: [0.7, 0.1, 0.1, 1.0], metallic: 1.0, roughness: 0.2, texture: Some("rust.png".into()), ..Default::default() };
        m.save(&d.join("red.material.json")).unwrap();
        assert_eq!(MaterialFile::load(&d.join("red.material.json")).unwrap(), m);
        let p = preview(&m, 64);
        assert_eq!(p.len(), 64 * 64 * 4);
        // The shiny spot (towards the light) is brighter than the dark side.
        let at = |x: usize, y: usize| p[(y * 64 + x) * 4] as u32 + p[(y * 64 + x) * 4 + 1] as u32;
        assert!(at(24, 22) > at(46, 46), "{} {}", at(24, 22), at(46, 46));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
