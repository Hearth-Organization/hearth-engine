//! Models from files into the world: each node becomes an entity (with its name, place and parent), meshes
//! become Models, glTF lights become Lamps and Suns. A model file goes onto the graphics card once, however
//! many times it's placed.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use hearth_assets::{LightAsset, ModelFile};
use hearth_render::{Material, Renderer};
use hearth_world::{Entity, Transform, World};
use serde::{Deserialize, Serialize};

use crate::{Lamp, Model, SunLight};

/// How a model file is brought in (SceneAPI's per-file import settings), kept next to it as `<file>.import.json`
/// so every level and every copy brings it in the same way.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ImportSettings {
    /// Size (a model made in centimetres: 0.01).
    pub scale: f32,
    /// The file is already Z-up (made for Hearth or O3DE) instead of glTF's Y-up.
    pub z_up: bool,
    /// Turned round the up axis (degrees), so its front faces Hearth's front.
    pub turn: f32,
    /// Brings in the file's lights (lamps and suns).
    pub lights: bool,
    /// Draws fewer-triangle copies far away (LODs, made on import).
    pub lods: bool,
    /// How motions fit this character, chain by chain (the editor's Retargeting tab; None: the standard chains).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retarget: Option<crate::retarget_chains::ChainMap>,
}

impl Default for ImportSettings {
    fn default() -> ImportSettings {
        ImportSettings { scale: 1.0, z_up: false, turn: 0.0, lights: true, lods: true, retarget: None }
    }
}

impl ImportSettings {
    /// Where a model file's settings are kept.
    pub fn file_for(model: &Path) -> PathBuf {
        let mut name = model.as_os_str().to_owned();
        name.push(".import.json");
        PathBuf::from(name)
    }

    /// A model file's settings (the usual ones when it has none). A broken settings file is a note, and the usual
    /// ones are used for now; the file is left as it is.
    pub fn for_model(model: &Path) -> (ImportSettings, Option<String>) {
        let file = ImportSettings::file_for(model);
        match hearth_save::load(&file) {
            hearth_save::Loaded::Good(v) | hearth_save::Loaded::FromBackup(v) => match serde_json::from_value(v) {
                Ok(s) => (s, None),
                Err(e) => (ImportSettings::default(), Some(format!("{}: the import settings are broken ({e}); the usual ones are used", file.display()))),
            },
            hearth_save::Loaded::Missing => (ImportSettings::default(), None),
            hearth_save::Loaded::Broken(why) => (ImportSettings::default(), Some(why)),
        }
    }

    /// Keeps them next to the model file (written safely, the old one kept as a backup).
    pub fn save_for(&self, model: &Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        hearth_save::write_atomic(&ImportSettings::file_for(model), text.as_bytes())
    }

    /// The turn and size the model's insides are placed with (under its top entity).
    pub fn upright(&self) -> Transform {
        let up = if self.z_up { glam::Quat::IDENTITY } else { ModelFile::UP_FIX };
        Transform { rotation: glam::Quat::from_rotation_z(self.turn.to_radians()) * up, scale: glam::Vec3::splat(if self.scale > 0.0 { self.scale } else { 1.0 }), ..Transform::default() }
    }
}

/// "Put this model file here": saved in levels; the model's insides are made when the level loads.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModelRef {
    /// The file, from the level's folder (or a full path).
    pub file: String,
}

/// A basic shape (for blocking out levels and placeholders), saved in levels with its colour.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Primitive {
    pub shape: BasicShape,
    /// Linear colour and alpha.
    pub color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    #[serde(default)]
    pub emissive: [f32; 3],
}

impl Primitive {
    pub fn new(shape: BasicShape) -> Primitive {
        Primitive { shape, color: [0.7, 0.7, 0.7, 1.0], metallic: 0.0, roughness: 0.6, emissive: [0.0; 3] }
    }

    pub fn material(&self) -> Material {
        Material { color: self.color, metallic: self.metallic, roughness: self.roughness, emissive: self.emissive, ..Material::default() }
    }
}

/// 1 metre across, centred (the plane is flat, facing up).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BasicShape {
    Cube,
    Sphere,
    Plane,
    Cylinder,
    Cone,
    /// 1 high and half as wide (a body's shape).
    Capsule,
    Torus,
    /// A ramp, rising toward -Y.
    Wedge,
}

impl BasicShape {
    /// Every shape, in the order the editor lists them.
    pub const ALL: [BasicShape; 8] = [BasicShape::Cube, BasicShape::Sphere, BasicShape::Plane, BasicShape::Cylinder, BasicShape::Cone, BasicShape::Capsule, BasicShape::Torus, BasicShape::Wedge];
}

/// Which model file an entity's insides were last made from (so they're made once, and again if it changes).
#[derive(Clone, Debug, PartialEq)]
pub struct Built(pub String);

/// A skinned mesh's bones (entities made from the model file) and each one's inverse bind matrix.
#[derive(Clone, Debug)]
pub struct Skinned {
    pub bones: Vec<Entity>,
    pub inverse_bind: Vec<glam::Mat4>,
}

/// On a model's top entity: the entity made for each of the file's nodes, and the file's animation clips.
#[derive(Clone, Debug)]
pub struct ModelNodes {
    pub nodes: Vec<Option<Entity>>,
    pub clips: std::sync::Arc<Vec<hearth_assets::AnimationAsset>>,
}

/// On the entities made from a model file (they come from the file, so levels don't save them).
#[derive(Clone, Copy, Debug, Default)]
pub struct FromModel;

/// A model file on the graphics card, ready to place.
#[derive(Clone, Debug)]
pub struct Uploaded {
    pub file: ModelFile,
    parts: Vec<Vec<Model>>,
    /// Each part's LODs (fewer triangles, for far away) and how big the part is (metres across).
    lods: Vec<Vec<(Vec<hearth_render::MeshId>, f32)>>,
    clips: std::sync::Arc<Vec<hearth_assets::AnimationAsset>>,
    /// Each part drawn the Nanite-style way instead (a big still mesh: `DETAIL_FROM`), lined up with `parts`.
    details: Vec<Vec<Option<hearth_render::DetailId>>>,
    /// How it's brought in (from the file's `.import.json`).
    pub settings: ImportSettings,
    /// Every picture it put on the graphics card.
    pictures: Vec<hearth_render::TextureId>,
}

impl Uploaded {
    /// Everything this model put on the graphics card (meshes, their LODs, pictures), to take it off again when the
    /// model is thrown away (a character creator rebuilding its model).
    pub fn gpu_ids(&self) -> (Vec<hearth_render::MeshId>, Vec<hearth_render::TextureId>) {
        let mut meshes = Vec::new();
        let mut pictures = self.pictures.clone();
        for m in self.parts.iter().flatten() {
            meshes.push(m.mesh);
            pictures.extend([m.material.texture, m.material.normal_map, m.material.metal_rough_map, m.material.emissive_map, m.material.height_map, m.material.occlusion_map].into_iter().flatten());
        }
        for (lods, _) in self.lods.iter().flatten() {
            meshes.extend(lods.iter().copied());
        }
        meshes.sort_by_key(|m| format!("{m:?}"));
        meshes.dedup();
        pictures.sort_by_key(|t| format!("{t:?}"));
        pictures.dedup();
        (meshes, pictures)
    }

    /// A part's simpler versions, finest first (for whoever draws the parts themselves).
    pub fn simpler(&self, mesh: usize, part: usize) -> &[hearth_render::MeshId] {
        self.lods.get(mesh).and_then(|l| l.get(part)).map(|(l, _)| l.as_slice()).unwrap_or_default()
    }

    /// Every mesh part with its place inside the model (its node tree walked from the roots, upright as imported):
    /// for drawing it as copies (plants).
    pub fn flat_parts(&self) -> Vec<(Model, glam::Mat4)> {
        self.parts_with_nodes().into_iter().map(|(m, at, _)| (m, at)).collect()
    }

    /// `flat_parts` with the node each part hangs on (its `skin` says which skeleton bends it: crowds).
    pub fn parts_with_nodes(&self) -> Vec<(Model, glam::Mat4, usize)> {
        let mut out = Vec::new();
        let base = self.settings.upright().matrix();
        let mut todo: Vec<(usize, glam::Mat4, u32)> = self.file.roots.iter().map(|&n| (n, base, 0)).collect();
        while let Some((n, parent, depth)) = todo.pop() {
            let Some(node) = self.file.nodes.get(n) else { continue };
            if depth > 64 {
                continue;
            }
            let m = parent * glam::Mat4::from_scale_rotation_translation(node.scale, node.rotation, node.translation);
            if let Some(parts) = node.mesh.and_then(|k| self.parts.get(k)) {
                for p in parts {
                    out.push((*p, m, n));
                }
            }
            todo.extend(node.children.iter().map(|&c| (c, m, depth + 1)));
        }
        out
    }
}

/// Which pictures a model's materials use, and as what (0 colour, 1 normal map, 2 rough-and-metal map).
fn pictures_used(file: &ModelFile) -> Vec<(usize, u8)> {
    let mut out: Vec<(usize, u8)> = Vec::new();
    for m in &file.materials {
        for (i, kind) in [(m.texture, 0u8), (m.normal_map, 1), (m.metal_rough_map, 2), (m.emissive_map, 0)] {
            if let Some(i) = i.filter(|&i| i < file.images.len()) {
                if !out.contains(&(i, kind)) {
                    out.push((i, kind));
                }
            }
        }
    }
    out
}

fn data_kind(kind: u8) -> Option<hearth_render::DataKind> {
    match kind {
        1 => Some(hearth_render::DataKind::Normal),
        2 => Some(hearth_render::DataKind::Linear),
        _ => None,
    }
}

/// A model's pieces once they're on the graphics card: its pictures and, for each mesh part, the mesh, its LODs
/// and its size.
type PartIds = Vec<Vec<Result<(hearth_render::MeshId, Vec<hearth_render::MeshId>, f32), String>>>;

/// A still (not bending) part with at least this many triangles is drawn the Nanite-style way (hearth-detail): only
/// the detail the camera can see, from any distance, without popping. Bending parts keep their LODs.
pub const DETAIL_FROM: usize = 100_000;

/// The part made into a detail model when it's worth it (built once: kept by its contents in the cache folder,
/// `~/.cache/hearth-engine/detail`, so the next load reads it).
fn detail_for(data: &hearth_render::MeshData) -> Option<Result<hearth_detail::Detail, String>> {
    // HEARTH_DETAIL=off: drawn whole (for comparing)
    if data.indices.len() / 3 < DETAIL_FROM || !data.joints.is_empty() || std::env::var("HEARTH_DETAIL").is_ok_and(|v| v == "off") {
        return None;
    }
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for v in &data.vertices {
        for x in v.pos.iter().chain(&v.normal).chain(&v.uv) {
            x.to_bits().hash(&mut h);
        }
    }
    data.indices.hash(&mut h);
    let dir = std::env::var_os("XDG_CACHE_HOME").map(std::path::PathBuf::from).or_else(|| std::env::var_os("HOME").map(|x| std::path::PathBuf::from(x).join(".cache"))).map(|d| d.join("hearth-engine").join("detail"));
    let file = dir.as_ref().map(|d| d.join(format!("{:016x}.hdetail", h.finish())));
    if let Some(d) = file.as_ref().and_then(|f| std::fs::read(f).ok()).and_then(|b| hearth_detail::format::read(&b).ok()) {
        return Some(Ok(d));
    }
    let mesh = hearth_detail::Mesh { vertices: data.vertices.iter().map(|v| hearth_detail::Vertex { pos: v.pos, normal: v.normal, uv: v.uv }).collect(), indices: data.indices.clone() };
    let built = hearth_detail::build(&mesh);
    if let (Ok(d), Some(f), Some(dir)) = (&built, &file, &dir) {
        // kept for next time (a part file first, so a stopped write is never read)
        if std::fs::create_dir_all(dir).is_ok() {
            let part = f.with_extension("part");
            if std::fs::write(&part, hearth_detail::format::write(d)).is_ok() {
                let _ = std::fs::rename(&part, f);
            }
        }
    }
    Some(built)
}

/// Puts a model's meshes and textures on the graphics card.
pub fn upload(renderer: &mut Renderer, file: ModelFile) -> (Uploaded, Vec<String>) {
    upload_with(renderer, file, true, send_picture)
}

/// Pictures already on the graphics card, by what's in them and what they're for.
pub type KeptPictures = HashMap<(u64, u8), hearth_render::TextureId>;

/// The same for a model only ever seen close up and made again often (the character creator's): no simpler copies for
/// far away, and a picture that's already on the card (`kept`) is used again, not sent again. `kept` becomes the ones
/// this model uses; those it no longer does are given back, to be let go.
pub fn upload_close(renderer: &mut Renderer, file: ModelFile, kept: &mut KeptPictures) -> (Uploaded, Vec<String>, Vec<hearth_render::TextureId>) {
    let had = std::mem::take(kept);
    let (up, notes) = upload_with(renderer, file, false, |renderer, img, kind| {
        let id = (contents(&img.rgba) ^ (u64::from(img.width) << 32 | u64::from(img.height)), kind);
        if let Some(t) = kept.get(&id).or_else(|| had.get(&id)).copied() {
            kept.insert(id, t);
            return Ok(t);
        }
        let t = send_picture(renderer, img, kind)?;
        kept.insert(id, t);
        Ok(t)
    });
    let old = had.into_iter().filter(|(k, _)| !kept.contains_key(k)).map(|(_, t)| t).collect();
    (up, notes, old)
}

/// A number for what's in a picture (the same pixels: the same number).
fn contents(rgba: &[u8]) -> u64 {
    let mut h = 0x9e37_79b9_7f4a_7c15u64 ^ rgba.len() as u64;
    for c in rgba.as_chunks::<8>().0 {
        h = (h ^ u64::from_le_bytes(*c)).wrapping_mul(0xff51_afd7_ed55_8ccd).rotate_left(29);
    }
    h ^ (h >> 32)
}

fn send_picture(renderer: &mut Renderer, img: &hearth_assets::Image, kind: u8) -> Result<hearth_render::TextureId, String> {
    match data_kind(kind) {
        Some(d) => renderer.add_data_texture(&img.rgba, img.width, img.height, d),
        None => renderer.add_texture(&img.rgba, img.width, img.height),
    }
}

fn upload_with(renderer: &mut Renderer, file: ModelFile, far: bool, mut picture: impl FnMut(&mut Renderer, &hearth_assets::Image, u8) -> Result<hearth_render::TextureId, String>) -> (Uploaded, Vec<String>) {
    let mut pictures = HashMap::new();
    for (i, kind) in pictures_used(&file) {
        pictures.insert((i, kind), picture(renderer, &file.images[i], kind));
    }
    let mut parts: PartIds = Vec::new();
    let mut details: Details = Vec::new();
    for m in &file.meshes {
        let mut list = Vec::new();
        let mut dl = Vec::new();
        for (data, _) in &m.parts {
            dl.push(far.then(|| detail_for(data)).flatten().map(|r| r.and_then(|d| renderer.add_detail(d))));
            let r: Result<(hearth_render::MeshId, Vec<hearth_render::MeshId>, f32), String> = renderer.add_mesh(data).map(|id| {
                // Its LODs, made now (skinned meshes keep their bones' weights).
                let made: Vec<hearth_render::MeshId> = if far { hearth_assets::lod::lods(data).iter().filter_map(|l| renderer.add_mesh(l).ok()).collect() } else { Vec::new() };
                (id, made, size_of_mesh(data))
            });
            list.push(r);
        }
        parts.push(list);
        details.push(dl);
    }
    assemble(file, pictures, parts, details)
}

/// Each part's detail model, if it has one (or why it couldn't be made).
type Details = Vec<Vec<Option<Result<hearth_render::DetailId, String>>>>;

/// A model read and put on the graphics card on another thread (fast geometry streaming): its LODs made there too.
/// `finish` files it on the window's thread, which is quick.
pub struct Prepared {
    file: ModelFile,
    pictures: HashMap<(usize, u8), Result<hearth_render::ReadyTexture, String>>,
    parts: Vec<Vec<Result<ReadyPart, String>>>,
    details: Vec<Vec<Option<Result<hearth_detail::Detail, String>>>>,
}

/// A mesh part made ready off the window's thread: its full detail, its LODs and its size.
type ReadyPart = (hearth_render::ReadyMesh, Vec<hearth_render::ReadyMesh>, f32);

impl Prepared {
    /// Triangles in its full-detail meshes.
    pub fn triangles(&self) -> usize {
        self.parts.iter().flatten().filter_map(|p| p.as_ref().ok()).map(|(m, _, _)| m.triangles()).sum()
    }
}

/// Does the slow part of `upload` (LODs, buffers, pictures and their mipmaps) on whatever thread calls it.
pub fn prepare(uploader: &hearth_render::Uploader, file: ModelFile) -> Prepared {
    let mut pictures = HashMap::new();
    for (i, kind) in pictures_used(&file) {
        let img = &file.images[i];
        pictures.insert((i, kind), uploader.texture(&img.rgba, img.width, img.height, data_kind(kind)));
    }
    let mut parts = Vec::new();
    let mut details = Vec::new();
    for m in &file.meshes {
        let mut list = Vec::new();
        details.push(m.parts.iter().map(|(data, _)| detail_for(data)).collect());
        for (data, _) in &m.parts {
            let r: Result<ReadyPart, String> = uploader.mesh(data).map(|full| {
                let lods: Vec<hearth_render::ReadyMesh> = hearth_assets::lod::lods(data).iter().filter_map(|l| uploader.mesh(l).ok()).collect();
                (full, lods, size_of_mesh(data))
            });
            list.push(r);
        }
        parts.push(list);
    }
    Prepared { file, pictures, parts, details }
}

/// Files a prepared model under the renderer's ids (no reading, no mipmaps, no LODs made here).
pub fn finish(renderer: &mut Renderer, prepared: Prepared) -> (Uploaded, Vec<String>) {
    let Prepared { file, pictures, parts, details } = prepared;
    let details: Details = details.into_iter().map(|l| l.into_iter().map(|d| d.map(|r| r.and_then(|d| renderer.add_detail(d)))).collect()).collect();
    let mut ids: HashMap<(usize, u8), Result<hearth_render::TextureId, String>> = HashMap::new();
    for (k, r) in pictures {
        ids.insert(k, r.and_then(|t| renderer.add_ready_texture(t)));
    }
    let mut meshes: PartIds = Vec::new();
    for list in parts {
        let mut out = Vec::new();
        for p in list {
            let r: Result<(hearth_render::MeshId, Vec<hearth_render::MeshId>, f32), String> = match p {
                Ok((full, lods, size)) => renderer.add_ready_mesh(full).map(|id| (id, lods.into_iter().filter_map(|l| renderer.add_ready_mesh(l).ok()).collect(), size)),
                Err(e) => Err(e),
            };
            out.push(r);
        }
        meshes.push(out);
    }
    assemble(file, ids, meshes, details)
}

/// The model's materials and parts from what went on the graphics card.
fn assemble(file: ModelFile, pictures: HashMap<(usize, u8), Result<hearth_render::TextureId, String>>, ids: PartIds, details: Details) -> (Uploaded, Vec<String>) {
    let all_pictures: Vec<hearth_render::TextureId> = pictures.values().filter_map(|r| r.as_ref().ok().copied()).collect();
    let mut notes = file.notes.clone();
    let mut told: Vec<usize> = Vec::new();
    let mut texture = |i: Option<usize>, kind: u8, notes: &mut Vec<String>| -> Option<hearth_render::TextureId> {
        let i = i?;
        match pictures.get(&(i, kind))? {
            Ok(t) => Some(*t),
            Err(e) => {
                if !told.contains(&i) {
                    told.push(i);
                    notes.push(format!("image {i} wouldn't load: {e}"));
                }
                None
            }
        }
    };
    let mut materials: Vec<Material> = Vec::new();
    for m in &file.materials {
        materials.push(Material {
            color: m.color,
            metallic: m.metallic,
            roughness: m.roughness,
            emissive: m.emissive,
            texture: texture(m.texture, 0, &mut notes),
            normal_map: texture(m.normal_map, 1, &mut notes),
            metal_rough_map: texture(m.metal_rough_map, 2, &mut notes),
            emissive_map: texture(m.emissive_map, 0, &mut notes),
            occlusion_in_red: m.occlusion_in_red,
            alpha_cutoff: m.alpha_cutoff,
            double_sided: m.double_sided,
            // a VRM's anime material: toon shading, its shadow colour, ink where it has an outline
            kind: if m.toon.is_some() { hearth_render::MaterialKind::Toon } else { hearth_render::MaterialKind::Standard },
            shade: m.toon.as_ref().map(|t| t.shade),
            ink: m.toon.as_ref().is_none_or(|t| t.outline),
            ..Material::default()
        });
    }
    let mut parts = Vec::new();
    let mut lods = Vec::new();
    let mut detailed = Vec::new();
    let mut details = details.into_iter();
    for (m, made) in file.meshes.iter().zip(ids) {
        let mut list = Vec::new();
        let mut list_lods = Vec::new();
        let mut list_details = Vec::new();
        let mut dl = details.next().unwrap_or_default().into_iter();
        for (k, ((_, material), r)) in m.parts.iter().zip(made).enumerate() {
            let d = dl.next().flatten();
            match r {
                Ok((id, part_lods, size)) => {
                    list.push(Model { mesh: id, material: material.and_then(|i| materials.get(i).copied()).unwrap_or_default() });
                    list_lods.push((part_lods, size));
                    list_details.push(match d {
                        Some(Ok(id)) => Some(id),
                        Some(Err(e)) => {
                            notes.push(format!("mesh \"{}\" part {k} is drawn whole (its detail model couldn't be made: {e})", m.name));
                            None
                        }
                        None => None,
                    });
                }
                Err(e) => notes.push(format!("mesh \"{}\" part {k} wouldn't load: {e}", m.name)),
            }
        }
        parts.push(list);
        lods.push(list_lods);
        detailed.push(list_details);
    }
    let clips = std::sync::Arc::new(file.animations.clone());
    (Uploaded { file, parts, lods, clips, details: detailed, settings: ImportSettings::default(), pictures: all_pictures }, notes)
}

/// How big a mesh is: the longest side of its box (metres, before its entity's size).
fn size_of_mesh(data: &hearth_render::MeshData) -> f32 {
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for v in &data.vertices {
        for a in 0..3 {
            lo[a] = lo[a].min(v.pos[a]);
            hi[a] = hi[a].max(v.pos[a]);
        }
    }
    (0..3).map(|a| hi[a] - lo[a]).fold(0.0f32, f32::max).max(0.0)
}

/// A part's fewer-triangle copies for far away: the first past `SWITCH_AT[0]` times its size from the camera, the
/// next past `SWITCH_AT[1]` (hearth-assets' LODs, made on import).
#[derive(Clone, Debug, PartialEq)]
pub struct Lods {
    pub meshes: Vec<hearth_render::MeshId>,
    /// Metres across (before the entity's size).
    pub size: f32,
}

impl Lods {
    /// The mesh to draw `distance` metres away at this entity size (the full one when near).
    pub fn pick(&self, full: hearth_render::MeshId, distance: f32, scale: f32) -> hearth_render::MeshId {
        let size = (self.size * scale).max(1e-3);
        let mut mesh = full;
        for (k, m) in self.meshes.iter().enumerate() {
            if distance > hearth_assets::lod::SWITCH_AT.get(k).copied().unwrap_or(f32::MAX) * size {
                mesh = *m;
            }
        }
        mesh
    }
}

/// Makes the model's entities under `under` (marked FromModel). glTF is Y-up; an "Upright" entity turns it Z-up.
pub fn instantiate(world: &mut World, model: &Uploaded, under: Entity) -> Result<Vec<String>, String> {
    let mut notes = Vec::new();
    let upright = world.spawn_named("Upright", model.settings.upright());
    world.insert(upright, FromModel);
    world.set_parent(upright, Some(under))?;
    let mut made: Vec<Option<Entity>> = vec![None; model.file.nodes.len()];
    let mut skinned: Vec<(Entity, usize)> = Vec::new();
    let mut todo: Vec<(usize, Entity, u32)> = model.file.roots.iter().map(|&n| (n, upright, 0)).collect();
    while let Some((n, parent, depth)) = todo.pop() {
        let Some(node) = model.file.nodes.get(n) else { continue };
        if depth > 64 {
            notes.push("the model's node tree is too deep (or loops); the rest is left out".into());
            continue;
        }
        let label = if node.name.is_empty() { format!("Node {n}") } else { node.name.clone() };
        let e = world.spawn_named(&label, Transform { translation: node.translation, rotation: node.rotation, scale: node.scale });
        world.insert(e, FromModel);
        made[n] = Some(e);
        world.set_parent(e, Some(parent))?;
        if let Some(parts) = node.mesh.and_then(|m| model.parts.get(m)) {
            for (k, part) in parts.iter().enumerate() {
                let holder = if k == 0 {
                    e
                } else {
                    let extra = world.spawn_named(&format!("{label} part {k}"), Transform::default());
                    world.insert(extra, FromModel);
                    world.set_parent(extra, Some(e))?;
                    extra
                };
                // a big still part: the Nanite-style way (only what the camera can see); otherwise the mesh and its LODs
                if let Some(d) = node.mesh.and_then(|m| model.details.get(m)).and_then(|l| l.get(k).copied().flatten()).filter(|_| node.skin.is_none()) {
                    world.insert(holder, crate::Detailed { detail: d, material: part.material, max_pixels: 1.0 });
                    continue;
                }
                world.insert(holder, *part);
                if let Some((meshes, size)) = node.mesh.and_then(|m| model.lods.get(m)).and_then(|l| l.get(k)).filter(|l| model.settings.lods && !l.0.is_empty()) {
                    world.insert(holder, Lods { meshes: meshes.clone(), size: *size });
                }
                if let Some(s) = node.skin {
                    skinned.push((holder, s));
                }
            }
        }
        match node.light.filter(|_| model.settings.lights) {
            Some(LightAsset::Sun { color, intensity }) => world.insert(e, SunLight { color, intensity }),
            Some(LightAsset::Lamp { color, intensity, range, cone }) => world.insert(e, Lamp { color, intensity, range, cone, shadows: false, size: 0.0, length: 0.0, width: 0.0 }),
            None => {}
        }
        todo.extend(node.children.iter().map(|&c| (c, e, depth + 1)));
    }
    // Skinned meshes find their bones (now that every node has its entity).
    for (holder, s) in skinned {
        let Some(skin) = model.file.skins.get(s) else { continue };
        let bones: Vec<Entity> = skin.joints.iter().filter_map(|&j| made.get(j).copied().flatten()).collect();
        if bones.len() != skin.joints.len() {
            notes.push("a skinned mesh's bones aren't all in the model; it's drawn without bending".into());
            continue;
        }
        world.insert(holder, Skinned { bones, inverse_bind: skin.inverse_bind.clone() });
    }
    world.insert(under, ModelNodes { nodes: made, clips: model.clips.clone() });
    Ok(notes)
}

/// What bringing a model in again did.
#[derive(Clone, Debug, PartialEq)]
pub enum Reimport {
    /// Read whole and checked: every copy is made again from it on the next `resolve`.
    Swapped,
    /// The asset processor is still building: it's brought in when it's done (`resolve` tries each frame).
    Waiting,
    /// The new file couldn't be read (half written, broken): the copies keep the old one, and this says why.
    Kept(String),
}

/// Files waiting for the asset processor to finish before they're brought in again (a world resource).
#[derive(Clone, Debug, Default)]
pub struct WaitingReimports(pub Vec<String>);

/// Whether the project's assets are still being built (the asset processor's "building" marker), and which.
pub fn assets_building(folder: &Path) -> Option<hearth_save::building::Building> {
    hearth_save::building::read(&hearth_save::building::cache_of(folder))
}

/// Brings a model file in again (after it or its import settings changed), safely (Iron Horizon: the game never
/// loads half-rebuilt assets): while the asset processor is building it waits; then the new file is read whole and
/// checked before anything changes, and only then is every copy made again from it. A file that can't be read
/// (half written by another program, broken) leaves the copies as they were.
pub fn reimport(world: &mut World, folder: &Path, file: &str) -> Reimport {
    if assets_building(folder).is_some() {
        let mut w = world.remove_resource::<WaitingReimports>().unwrap_or_default();
        if !w.0.iter().any(|f| f == file) {
            w.0.push(file.to_string());
        }
        world.insert_resource(w);
        return Reimport::Waiting;
    }
    let path = if Path::new(file).is_absolute() { PathBuf::from(file) } else { folder.join(file) };
    // Read first: the old model stays on the card until the new one is known to be good.
    let read = if path.exists() { Some(hearth_assets::load(&path)) } else { None };
    if let Some(Err(e)) = &read {
        return Reimport::Kept(format!("{file} didn't change: the new file can't be read ({e}), so the old one is kept"));
    }
    if world.resource::<ModelCache>().is_none() {
        world.insert_resource(ModelCache::default());
    }
    if let Some(c) = world.resource_mut::<ModelCache>() {
        c.forget(&path);
        if let Some(Ok(m)) = read {
            let key = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
            c.read.insert(key, Ok(Background::Read(Box::new(m))));
        }
    }
    let copies: Vec<Entity> = world.query::<ModelRef>().filter(|(_, r)| r.file == file).map(|(e, _)| e).collect();
    for e in copies {
        world.remove::<Built>(e);
    }
    Reimport::Swapped
}

/// Brings in what was waiting for the asset processor, once it's done (`resolve` calls this). Notes say what was
/// kept and why.
pub fn waiting_reimports(world: &mut World, folder: &Path) -> Vec<String> {
    let waiting = world.resource::<WaitingReimports>().map(|w| w.0.clone()).unwrap_or_default();
    if waiting.is_empty() || assets_building(folder).is_some() {
        return Vec::new();
    }
    world.insert_resource(WaitingReimports::default());
    let mut notes = Vec::new();
    for f in waiting {
        if let Reimport::Kept(why) = reimport(world, folder, &f) {
            notes.push(why);
        }
    }
    notes
}

/// A basic shape's mesh (1 metre across, centred).
pub fn basic_mesh(shape: BasicShape) -> hearth_render::MeshData {
    match shape {
        BasicShape::Cube => hearth_render::shapes::cube(),
        BasicShape::Sphere => {
            let mut s = hearth_render::shapes::sphere(24, 32);
            for v in &mut s.vertices {
                v.pos = v.pos.map(|c| c * 0.5);
            }
            s
        }
        BasicShape::Plane => hearth_render::shapes::plane(1.0),
        BasicShape::Cylinder => hearth_render::shapes::cylinder(32),
        BasicShape::Cone => hearth_render::shapes::cone(32),
        BasicShape::Capsule => hearth_render::shapes::capsule(24, 16),
        BasicShape::Torus => hearth_render::shapes::torus(40, 16, 0.25),
        BasicShape::Wedge => hearth_render::shapes::wedge(),
    }
}

/// Model files already on the graphics card, by file (a world resource: `Game::new` adds it).
#[derive(Default)]
pub struct ModelCache {
    loaded: HashMap<PathBuf, Uploaded>,
    /// Files being read in the background (preload), and finished ones waiting to go on the graphics card.
    reading: HashMap<PathBuf, std::sync::mpsc::Receiver<Result<Background, String>>>,
    read: HashMap<PathBuf, Result<Background, String>>,
    basic: HashMap<BasicShape, hearth_render::MeshId>,
    /// Puts preloaded models on the graphics card on their reading thread too (the window gives it one).
    uploader: Option<hearth_render::Uploader>,
}

/// What a background read made: the file, or the file already on the graphics card.
enum Background {
    Read(Box<ModelFile>),
    Prepared(Box<Prepared>),
}

impl ModelCache {
    /// A basic shape's mesh, uploaded the first time.
    pub fn basic(&mut self, renderer: &mut Renderer, shape: BasicShape) -> Result<hearth_render::MeshId, String> {
        if let Some(&m) = self.basic.get(&shape) {
            return Ok(m);
        }
        let data = basic_mesh(shape);
        let m = renderer.add_mesh(&data)?;
        self.basic.insert(shape, m);
        Ok(m)
    }

    /// The model file, read and uploaded the first time it's asked for.
    pub fn get(&mut self, renderer: &mut Renderer, path: &Path) -> Result<(&Uploaded, Vec<String>), String> {
        let key = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        let mut notes = Vec::new();
        if !self.loaded.contains_key(&key) {
            // Read in the background already? Use it (waiting if it's still going).
            if let Some(rx) = self.reading.remove(&key) {
                let r = rx.recv().map_err(|_| format!("reading {} stopped", path.display()))?;
                self.read.insert(key.clone(), r);
            }
            let (mut up, n) = match self.read.remove(&key) {
                Some(r) => match r? {
                    Background::Read(file) => upload(renderer, *file),
                    Background::Prepared(p) => finish(renderer, *p),
                },
                None => upload(renderer, hearth_assets::load(path)?),
            };
            notes = n;
            let (settings, problem) = ImportSettings::for_model(path);
            up.settings = settings;
            notes.extend(problem);
            // Clips made in the editor (`<model>.clips.json`), baked on after the file's own.
            match crate::made_clips::load(path) {
                Ok(made) if !made.clips.is_empty() => {
                    let (all, n) = crate::made_clips::with_made(&up.clips, &made);
                    up.clips = std::sync::Arc::new(all);
                    notes.extend(n);
                }
                Ok(_) => {}
                Err(e) => notes.push(e),
            }
            self.loaded.insert(key.clone(), up);
        }
        Ok((&self.loaded[&key], notes))
    }

    pub fn len(&self) -> usize {
        self.loaded.len()
    }

    /// A loaded model's clips changed (the editor made or changed one): what's placed from it next gets them.
    pub fn set_clips(&mut self, path: &Path, clips: std::sync::Arc<Vec<hearth_assets::AnimationAsset>>) {
        let key = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        if let Some(up) = self.loaded.get_mut(&key) {
            up.clips = clips;
        }
    }

    /// Forgets a file (its import settings changed, or the file did): it's read again the next time it's asked
    /// for. Copies in the world are made again when their `Built` is taken off.
    pub fn forget(&mut self, path: &Path) {
        let key = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        self.loaded.remove(&key);
        self.read.remove(&key);
    }

    /// Starts reading a model file in the background (so a big level doesn't stop the game while it reads).
    /// `get` uses it when it's done (or waits for it).
    pub fn preload(&mut self, path: &Path) {
        let key = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        if self.loaded.contains_key(&key) || self.reading.contains_key(&key) || self.read.contains_key(&key) {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let p = path.to_path_buf();
        let uploader = self.uploader.clone();
        let _ = std::thread::Builder::new().name("model streaming".into()).spawn(move || {
            let r = hearth_assets::load(&p).map(|file| match &uploader {
                Some(u) => Background::Prepared(Box::new(prepare(u, file))),
                None => Background::Read(Box::new(file)),
            });
            let _ = tx.send(r);
        });
        self.reading.insert(key, rx);
    }

    /// Gives the cache the renderer's uploader (again after a lost graphics device came back), so preloaded models
    /// go on the graphics card on their own thread. The window does this each frame; it's quick.
    pub fn keep_uploader(&mut self, renderer: &Renderer) {
        if self.uploader.as_ref().is_none_or(|u| u.generation() != renderer.generation()) {
            self.uploader = Some(renderer.uploader());
        }
    }

    /// Is a preloaded model put on the graphics card on its reading thread (the window gave an uploader)?
    pub fn streams_to_the_card(&self) -> bool {
        self.uploader.is_some()
    }

    /// Picks up background reads that have finished. Gives back how many are still reading.
    pub fn poll(&mut self) -> usize {
        let done: Vec<PathBuf> = self.reading.iter().filter_map(|(k, rx)| rx.try_recv().ok().map(|r| (k.clone(), r))).map(|(k, r)| {
            self.read.insert(k.clone(), r);
            k
        }).collect();
        for k in done {
            self.reading.remove(&k);
        }
        self.reading.len()
    }

    /// Is the file read (or uploaded) and ready to place without waiting?
    pub fn ready(&mut self, path: &Path) -> bool {
        self.poll();
        let key = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        self.loaded.contains_key(&key) || self.read.contains_key(&key)
    }

    pub fn is_empty(&self) -> bool {
        self.loaded.is_empty()
    }
}

/// Reads a model file (.gltf or .glb) and puts it into the world at `at`. Gives back the model's top entity
/// (which carries a ModelRef, so a level saves it).
pub fn load_model(world: &mut World, renderer: &mut Renderer, path: &Path, at: Transform) -> Result<(Entity, Vec<String>), String> {
    let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Model").to_string();
    let mut cache = world.remove_resource::<ModelCache>().unwrap_or_default();
    let result = cache.get(renderer, path).map(|(m, notes)| (m.clone(), notes));
    world.insert_resource(cache);
    let (model, mut notes) = result?;
    let root = world.spawn_named(&name, at);
    let file = path.to_string_lossy().into_owned();
    world.insert(root, ModelRef { file: file.clone() });
    world.insert(root, Built(file));
    notes.append(&mut instantiate(world, &model, root)?);
    Ok((root, notes))
}

/// Puts a model that's already read into the world (uploading it again; prefer `load_model`, which shares).
pub fn spawn_model(world: &mut World, renderer: &mut Renderer, file: &ModelFile, name: &str, at: Transform) -> Result<(Entity, Vec<String>), String> {
    let (model, mut notes) = upload(renderer, file.clone());
    let root = world.spawn_named(name, at);
    notes.append(&mut instantiate(world, &model, root)?);
    Ok((root, notes))
}

/// Makes what entities only name: a Primitive's mesh, a ModelRef's insides (from its file, relative paths from
/// `folder`). Run after loading a level, and whenever these may have changed (the editor does it every frame:
/// it's quick when nothing changed). A model file that won't load is a note, once.
pub fn resolve(world: &mut World, renderer: &mut Renderer, folder: &Path) -> Vec<String> {
    crate::view::RendererJobs::run(world, renderer);
    let mut notes = waiting_reimports(world, folder);
    notes.extend(crate::prefabs::build(world, folder));
    notes.extend(crate::pcg::build(world));
    notes.extend(crate::foliage::resolve(world, renderer, folder));
    let mut cache = world.remove_resource::<ModelCache>().unwrap_or_default();
    let prims: Vec<(Entity, Primitive)> = world.query::<Primitive>().map(|(e, p)| (e, *p)).collect();
    for (e, p) in prims {
        match cache.basic(renderer, p.shape) {
            Ok(mesh) => {
                // A thing using a material file gets its material from there (materials::apply).
                let from_file = world.has::<crate::materials::UseMaterial>(e);
                let material = match (from_file, world.get::<Model>(e)) {
                    (true, Some(m)) => m.material,
                    _ => p.material(),
                };
                let want = Model { mesh, material };
                if world.get::<Model>(e).is_none_or(|m| m.mesh != want.mesh || m.material != want.material) {
                    world.insert(e, want);
                }
            }
            Err(err) => notes.push(err),
        }
    }
    let refs: Vec<(Entity, String)> = world.query::<ModelRef>().map(|(e, r)| (e, r.file.clone())).collect();
    for (e, file) in refs {
        if world.get::<Built>(e).is_some_and(|b| b.0 == file) {
            continue;
        }
        // Made from another file before: take those insides away.
        let old: Vec<Entity> = world.get::<hearth_world::Children>(e).map(|c| c.0.clone()).unwrap_or_default();
        for c in old {
            if world.has::<FromModel>(c) {
                world.despawn(c);
            }
        }
        world.insert(e, Built(file.clone()));
        let path = if Path::new(&file).is_absolute() { PathBuf::from(&file) } else { folder.join(&file) };
        match cache.get(renderer, &path) {
            Ok((model, mut n)) => {
                notes.append(&mut n);
                let model = model.clone();
                if let Err(err) = instantiate(world, &model, e) {
                    notes.push(format!("{file}: {err}"));
                }
            }
            Err(err) => notes.push(err),
        }
    }
    world.insert_resource(cache);
    notes.append(&mut crate::terrain::build(world, renderer, folder));
    notes.append(&mut crate::trees::build(world, renderer));
    notes.append(&mut crate::whitebox::build(world, renderer));
    notes.append(&mut crate::fx::build(world, renderer));
    notes.append(&mut crate::destruction::build(world, renderer));
    notes.append(&mut crate::materials::apply(world, renderer, folder));
    notes
}
