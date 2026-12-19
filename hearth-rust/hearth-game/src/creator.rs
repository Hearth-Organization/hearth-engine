//! The character creator, PlayHome and Honey Select 2 style: a base character (a VRM) on a turntable, and beside it
//! tabs of sliders (body, face), hair and colour choices, presets, a random button, and saving and loading
//! characters. Moving a slider rebuilds the model with the creator's tools (`hearth-charmaker`), so what's shown is
//! the real reshaped model the game will use. Every option stays adult (the tools' ranges see to that).
//!
//! Set up with `creator::open(world, base)`, then add `creator::system` to the update schedule and `creator::layer`
//! to the interface. The model is drawn through `MoreSkinned` and rebuilt through `RendererJobs`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use glam::{Mat4, Quat, Vec3};
use hearth_assets::ModelFile;
use hearth_charmaker::{colors, face, hair, shape};
use hearth_render::{Material, MaterialKind, MeshId, Renderer, SkinnedObject};
use hearth_world::{Transform, World};
use serde::{Deserialize, Serialize};

use crate::view::{MoreObjects, MoreSkinned, RendererJobs};

/// A made character, as saved (`characters/<name>.json`): the base it's built on and every choice made.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Character {
    pub name: String,
    /// The base model file (a VRM).
    pub base: String,
    /// Body sliders changed from the default ("height=1.050,bust=1.100").
    pub body: String,
    pub face: String,
    /// Hair: empty for the base's own, `file:<path>` for a hair part (another VRoid character's hair), or a hair
    /// maker preset.
    pub hair: String,
    /// A colour preset, or empty for the base's own colours.
    pub colors: String,
    /// Outfit: empty for the base's own, `file:<path>` for another VRoid character's whole outfit.
    #[serde(default)]
    pub outfit: String,
    /// Shoes and accessories taken off (their material names; clothing never comes off).
    #[serde(default)]
    pub hidden: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Body,
    Face,
    Hair,
    Colors,
    Outfit,
    Save,
}

/// What mod packs add to the creator (Skyrim-style: drop a pack in `mods/`, it shows up in the lists).
/// A pack: `mods/<pack>/creator/presets.json` (`{"body": {"Name": "spec"}, "face": {...}, "colors": {...}}`) and
/// base characters in `mods/<pack>/creator/bases/*.vrm`.
#[derive(Clone, Debug, Default)]
pub struct Packs {
    pub body: Vec<(String, String)>,
    pub face: Vec<(String, String)>,
    pub colors: Vec<(String, String)>,
    pub bases: Vec<PathBuf>,
    /// Hand-made hair to put on any base: VRoid characters whose hair is taken (`creator/hair/*.vrm`).
    pub hair: Vec<PathBuf>,
    /// Whole outfits to put on any base: VRoid characters whose clothes are taken (`creator/outfits/*.vrm`).
    pub outfits: Vec<PathBuf>,
    /// Packs that couldn't be read, and why.
    pub problems: Vec<String>,
}

#[derive(Deserialize, Default)]
struct PackPresets {
    #[serde(default)]
    body: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    face: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    colors: std::collections::BTreeMap<String, String>,
}

impl Packs {
    /// Reads every pack in a mods folder (missing folder: no packs).
    pub fn read(mods: &Path) -> Packs {
        let mut out = Packs::default();
        let mut packs: Vec<PathBuf> = std::fs::read_dir(mods).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
        packs.sort();
        for pack in packs {
            let dir = pack.join("creator");
            let name = pack.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let presets = dir.join("presets.json");
            if presets.exists() {
                match std::fs::read_to_string(&presets).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str::<PackPresets>(&t).map_err(|e| e.to_string())) {
                    Ok(p) => {
                        out.body.extend(p.body);
                        out.face.extend(p.face);
                        out.colors.extend(p.colors);
                    }
                    Err(e) => out.problems.push(format!("{name}: presets.json: {e}")),
                }
            }
            let mut bases: Vec<PathBuf> = std::fs::read_dir(dir.join("bases")).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("vrm"))).collect();
            bases.sort();
            out.bases.extend(bases);
            let mut hair: Vec<PathBuf> = std::fs::read_dir(dir.join("hair")).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("vrm"))).collect();
            hair.sort();
            out.hair.extend(hair);
            let mut outfits: Vec<PathBuf> = std::fs::read_dir(dir.join("outfits")).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("vrm"))).collect();
            outfits.sort();
            out.outfits.extend(outfits);
        }
        out
    }
}

/// The creator: a world resource.
pub struct Creator {
    pub base_path: PathBuf,
    /// The base the creator was opened with.
    pub first_base: PathBuf,
    base: ModelFile,
    pub name: String,
    pub body: shape::Body,
    pub face: face::Face,
    pub hair: String,
    pub colors: colors::Colors,
    /// The outfit (as in [`Character::outfit`]).
    pub outfit: String,
    /// Shoes and accessories taken off (material names).
    pub hidden: std::collections::BTreeSet<String>,
    pub tab: Tab,
    /// The turntable's angle (radians) and whether it turns by itself.
    pub spin: f32,
    pub spinning: bool,
    /// Looking at the face instead of the whole body.
    pub close_up: bool,
    /// Where characters are saved.
    pub folder: PathBuf,
    /// What the last save or load said.
    pub said: String,
    /// What mod packs add (presets, bases).
    pub packs: Packs,
    /// A card waiting to be made from the next picture (after a save).
    portrait: Option<PathBuf>,
    /// Hair donors loaded (kept so changing other sliders doesn't load them again).
    donors: HashMap<PathBuf, Arc<ModelFile>>,
    /// Frames drawn since the model was last rebuilt (a card waits for the new model to be on screen).
    shown: u32,
    /// Cards' portraits shown in the Save tab, kept with when the file last changed.
    thumbs: std::collections::HashMap<PathBuf, (std::time::SystemTime, egui::TextureHandle)>,
    dirty: bool,
    building: bool,
    built: Option<Built>,
    seed: u64,
}

/// The model as last built: its parts on the graphics card, each with its bones in the creator's pose.
struct Built {
    parts: Vec<(MeshId, Material, Vec<Mat4>)>,
    /// Parts that don't bend, each at its node's place.
    still: Vec<(MeshId, Material, Mat4)>,
    upright: Mat4,
    /// Everything it put on the graphics card (LODs included), freed when it's rebuilt.
    gpu: (Vec<MeshId>, Vec<hearth_render::TextureId>),
}

/// The creator's camera (moved for the close-up).
#[derive(Clone, Copy, Debug, Default)]
pub struct CreatorCamera;

impl Creator {
    pub fn new(base_path: &Path) -> Result<Creator, String> {
        let base = hearth_assets::load(base_path).map_err(|e| format!("the base character {}: {e}", base_path.display()))?;
        Ok(Creator::new_from(base, base_path))
    }

    /// A creator on a base already loaded.
    pub fn new_from(base: ModelFile, base_path: &Path) -> Creator {
        Creator {
            base_path: base_path.to_path_buf(),
            first_base: base_path.to_path_buf(),
            base,
            name: "New character".into(),
            body: shape::Body::default(),
            face: face::Face::default(),
            hair: String::new(),
            outfit: String::new(),
            colors: colors::Colors::default(),
            hidden: Default::default(),
            tab: Tab::Body,
            spin: 0.0,
            spinning: false,
            close_up: false,
            folder: PathBuf::from("characters"),
            said: String::new(),
            packs: Packs::read(Path::new("mods")),
            portrait: None,
            donors: HashMap::new(),
            shown: 0,
            thumbs: Default::default(),
            dirty: true,
            building: false,
            built: None,
            seed: 0x9e37_79b9_7f4a_7c15,
        }
    }

    /// The outfit pieces that may come off, as (label, material name): only shoes and accessories. Clothing never
    /// comes off (bases name their layers differently, and what's under a layer is often next to nothing):
    /// characters stay clothed.
    pub fn optional_pieces(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        let mut counts: std::collections::HashMap<&str, u32> = Default::default();
        for m in &self.base.materials {
            let l = m.name.to_ascii_lowercase();
            let kind = if l.contains("shoes") || l.contains("boots") {
                "Shoes"
            } else if l.contains("accessory") || l.contains("_acc_") {
                "Accessory"
            } else {
                continue;
            };
            let k = counts.entry(kind).or_insert(0);
            *k += 1;
            out.push((format!("{kind} {}", k), m.name.clone()));
        }
        // one piece of a kind needs no number
        for (label, _) in out.iter_mut() {
            let kind = label.rsplit_once(' ').map(|(a, _)| a.to_string()).unwrap_or_default();
            if counts.get(kind.as_str()) == Some(&1) {
                *label = kind;
            }
        }
        out
    }

    /// Builds on another base character (the choices stay).
    pub fn switch_base(&mut self, path: &Path) -> Result<(), String> {
        self.base = hearth_assets::load(path).map_err(|e| format!("{}: {e}", path.display()))?;
        self.base_path = path.to_path_buf();
        let can: Vec<String> = self.optional_pieces().into_iter().map(|(_, m)| m).collect();
        self.hidden.retain(|h| can.contains(h));
        self.dirty = true;
        Ok(())
    }

    /// Every base on offer: the one opened with, then the packs'.
    pub fn bases(&self, first: &Path) -> Vec<PathBuf> {
        let mut out = vec![first.to_path_buf()];
        out.extend(self.packs.bases.iter().filter(|p| p.as_path() != first).cloned());
        out
    }

    /// The choices as a saved character.
    pub fn character(&self) -> Character {
        Character { name: self.name.clone(), base: self.base_path.display().to_string(), body: self.body.to_spec(), face: self.face.to_spec(), hair: self.hair.clone(), colors: self.colors.to_spec(), outfit: self.outfit.clone(), hidden: self.hidden.iter().cloned().collect() }
    }

    /// Takes a saved character's choices (its base must be this creator's base).
    pub fn take(&mut self, c: &Character) {
        self.name = c.name.clone();
        self.body = shape::Body::from_spec(&c.body);
        self.face = face::Face::from_spec(&c.face);
        self.hair = c.hair.clone();
        self.outfit = c.outfit.clone();
        self.colors = colors::Colors::from_spec(&c.colors);
        // only pieces this base lets come off
        let can: Vec<String> = self.optional_pieces().into_iter().map(|(_, m)| m).collect();
        self.hidden = c.hidden.iter().filter(|h| can.contains(h)).cloned().collect();
        self.dirty = true;
    }

    pub fn save(&mut self) -> Result<PathBuf, String> {
        std::fs::create_dir_all(&self.folder).map_err(|e| e.to_string())?;
        let file = self.folder.join(format!("{}.json", file_name(&self.name)));
        let text = serde_json::to_string_pretty(&self.character()).map_err(|e| e.to_string())?;
        // written whole, then put in place, so a crash never leaves half a character
        let part = file.with_extension("json.part");
        std::fs::write(&part, text).map_err(|e| e.to_string())?;
        std::fs::rename(&part, &file).map_err(|e| e.to_string())?;
        // and a card: a portrait from the next picture, with the character inside it
        self.portrait = Some(file.with_extension("png"));
        Ok(file)
    }

    pub fn load(&mut self, file: &Path) -> Result<(), String> {
        let c: Character = if file.extension().is_some_and(|x| x.eq_ignore_ascii_case("png")) {
            read_card(&std::fs::read(file).map_err(|e| e.to_string())?).map_err(|e| format!("{}: {e}", file.display()))?
        } else {
            let text = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", file.display()))?
        };
        let base = PathBuf::from(&c.base);
        if !c.base.is_empty() && base != self.base_path && base.exists() {
            self.switch_base(&base)?;
        }
        self.take(&c);
        Ok(())
    }

    /// The characters saved in the folder (or dropped in: cards from others), by name: a card where there is one.
    pub fn saved(&self) -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = std::fs::read_dir(&self.folder).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json" || x == "png")).collect();
        out.sort();
        let cards: std::collections::HashSet<PathBuf> = out.iter().filter(|p| p.extension().is_some_and(|x| x == "png")).map(|p| p.with_extension("")).collect();
        out.retain(|p| p.extension().is_some_and(|x| x == "png") || !cards.contains(&p.with_extension("")));
        out
    }

    /// Every slider somewhere random in the middle of its range, a random hair and colours: Honey Select's dice.
    pub fn randomize(&mut self) {
        let mut next = || {
            self.seed ^= self.seed << 13;
            self.seed ^= self.seed >> 7;
            self.seed ^= self.seed << 17;
            (self.seed >> 11) as f32 / (1u64 << 53) as f32
        };
        let mut body = shape::Body::default();
        for (k, v) in body.sliders() {
            let (lo, hi) = shape::Body::range(k);
            let mid = *v;
            // within the middle half of the way to each end: random, not extreme
            *v = mid + (next() - 0.5) * (hi - lo) * 0.45;
            *v = v.clamp(lo, hi);
        }
        let mut f = face::Face::default();
        for (k, v) in f.sliders() {
            let (lo, hi) = face::Face::range(k);
            let mid = *v;
            *v = (mid + (next() - 0.5) * (hi - lo) * 0.4).clamp(lo, hi);
        }
        f.ear_point = if next() < 0.25 { 0.6 + next() * 0.6 } else { 0.0 };
        self.body = body;
        self.face = f;
        let pick = |list: &[&str], r: f32| list.get((r * list.len() as f32) as usize).map(|s| s.to_string()).unwrap_or_default();
        let (rh, rc) = (next(), next());
        let parts: Vec<String> = self.packs.hair.iter().map(|p| format!("file:{}", p.display())).collect();
        let parts_ref: Vec<&str> = parts.iter().map(String::as_str).collect();
        self.hair = if rh < 0.2 || parts_ref.is_empty() { String::new() } else { pick(&parts_ref, (rh - 0.2) / 0.8) };
        self.colors = if rc < 0.25 { colors::Colors::default() } else { colors::Colors::preset(&pick(colors::PRESETS, (rc - 0.25) / 0.75)) };
        self.dirty = true;
    }

    /// Back to the base as made.
    pub fn reset(&mut self) {
        self.body = shape::Body::default();
        self.face = face::Face::default();
        self.hair.clear();
        self.outfit.clear();
        self.colors = colors::Colors::default();
        self.hidden.clear();
        self.dirty = true;
    }

    /// Asks for the model to be rebuilt (after changing choices from code).
    pub fn mark_changed(&mut self) {
        self.dirty = true;
    }

    /// Whether a rebuilt model is waiting to be made (for tools that wait for it, like screenshots).
    pub fn busy(&self) -> bool {
        self.dirty || self.building
    }
}

/// The text chunk a card keeps its character in.
const CARD_KEY: &str = "hearth-character";

/// A character card: the portrait as a PNG, with the character (as JSON) in a text chunk.
pub fn card_bytes(rgba: &[u8], width: u32, height: u32, c: &Character) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, width, height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let json = serde_json::to_string(c).map_err(|e| e.to_string())?;
        enc.add_itxt_chunk(CARD_KEY.into(), json).map_err(|e| e.to_string())?;
        let mut w = enc.write_header().map_err(|e| e.to_string())?;
        w.write_image_data(rgba).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

/// The character in a card (a PNG made by `card_bytes`).
pub fn read_card(bytes: &[u8]) -> Result<Character, String> {
    let dec = png::Decoder::new(std::io::Cursor::new(bytes));
    let reader = dec.read_info().map_err(|e| e.to_string())?;
    let info = reader.info();
    for t in &info.utf8_text {
        if t.keyword == CARD_KEY {
            let text = t.get_text().map_err(|e| e.to_string())?;
            return serde_json::from_str(&text).map_err(|e| e.to_string());
        }
    }
    for t in &info.uncompressed_latin1_text {
        if t.keyword == CARD_KEY {
            return serde_json::from_str(&t.text).map_err(|e| e.to_string());
        }
    }
    Err("this picture isn't a character card".into())
}

/// The portrait: a 3:4 cut of the view beside the panel, scaled to 384x512.
fn portrait(rgba: &[u8], w: u32, h: u32) -> (Vec<u8>, u32, u32) {
    let panel = (w as f32 * 0.3).clamp(300.0, 420.0) + 32.0;
    let cut_h = h as f32;
    let cut_w = (cut_h * 0.75).min(w as f32 - panel);
    let cx = (panel + w as f32) * 0.5;
    let x0 = (cx - cut_w * 0.5).max(0.0);
    let (ow, oh) = (384u32, 512u32);
    let mut out = vec![0u8; (ow * oh * 4) as usize];
    for y in 0..oh {
        for x in 0..ow {
            let mut acc = [0u32; 4];
            for (ox, oy) in [(0.25f32, 0.25f32), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                let sx = (x0 + (x as f32 + ox) * cut_w / ow as f32) as u32;
                let sy = ((y as f32 + oy) * cut_h / oh as f32) as u32;
                let i = (sy.min(h - 1) * w + sx.min(w - 1)) as usize * 4;
                for k in 0..4 {
                    acc[k] += rgba[i + k] as u32;
                }
            }
            let o = ((y * ow + x) * 4) as usize;
            for k in 0..3 {
                out[o + k] = (acc[k] / 4) as u8;
            }
            out[o + 3] = 255;
        }
    }
    (out, ow, oh)
}

/// A card's portrait for the Save tab (loaded once, again when the file changes).
fn thumb(ctx: &egui::Context, cache: &mut std::collections::HashMap<PathBuf, (std::time::SystemTime, egui::TextureHandle)>, path: &Path) -> Option<egui::TextureHandle> {
    if !path.extension().is_some_and(|x| x == "png") {
        return None;
    }
    let changed = std::fs::metadata(path).and_then(|m| m.modified()).ok()?;
    if let Some((when, tex)) = cache.get(path) {
        if *when == changed {
            return Some(tex.clone());
        }
    }
    let img = image::open(path).ok()?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let tex = ctx.load_texture(path.display().to_string(), egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()), egui::TextureOptions::LINEAR);
    cache.insert(path.to_path_buf(), (changed, tex.clone()));
    Some(tex)
}

fn file_name(name: &str) -> String {
    let s: String = name.trim().chars().map(|c| if c.is_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
    let s = s.trim_matches('-').to_string();
    if s.is_empty() { "character".into() } else { s }
}

fn label(name: &str) -> String {
    let s = name.replace('_', " ");
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => s,
    }
}

/// Opens the creator on a base character: the creator, its camera, a sun and the anime look.
pub fn open(world: &mut World, base: &Path) -> Result<(), String> {
    let c = Creator::new(base)?;
    world.insert_resource(c);
    world.insert_resource(MoreSkinned::default());
    world.insert_resource(MoreObjects::default());
    if world.resource::<RendererJobs>().is_none() {
        world.insert_resource(RendererJobs::default());
    }
    if let Some(env) = world.resource_mut::<crate::Environment>() {
        env.ambient = [0.32, 0.34, 0.42];
        env.sky = Some(hearth_render::Sky { zenith: [0.16, 0.18, 0.28], horizon: [0.42, 0.40, 0.52], ground: [0.12, 0.12, 0.16], physical: false, stars: 0.0, clouds: 0.0, moon: 0.0 });
        env.fog = None;
        env.shadows = true;
        env.post = hearth_render::Post { ink: 2.2, flat_tone: true, bloom: 0.08, bloom_threshold: 0.8, light_wash: 0.0, saturation: 1.12, contrast: 1.08, ao: 0.0, reflections: 0.0, bounce: 0.0, smooth_edges: true, ..hearth_render::Post::default() };
    }
    // a sun shines along its own -z: tipped forward, it lights her front from above and a little to her right
    let sun = world.spawn_named("Creator sun", Transform { rotation: Quat::from_rotation_z(0.45) * Quat::from_rotation_x(0.8), ..Transform::default() });
    world.insert(sun, crate::SunLight { intensity: 3.0, ..crate::SunLight::default() });
    let cam = world.spawn_named("Creator camera", Transform::default());
    world.insert(cam, crate::View { fov: 30.0, near: 0.05, far: 200.0 });
    world.insert(cam, CreatorCamera);
    Ok(())
}

/// Each frame: turns the turntable, moves the camera, asks for a rebuild when something changed, and hands the
/// model to the renderer.
pub fn system(world: &mut World) {
    let dt = world.resource::<hearth_world::Time>().map(|t| t.delta).unwrap_or(1.0 / 60.0);
    let Some(c) = world.resource_mut::<Creator>() else { return };
    if c.spinning {
        c.spin = (c.spin + dt * 0.6) % std::f32::consts::TAU;
    }
    let (spin, close) = (c.spin, c.close_up);
    let rebuild = c.dirty && !c.building;
    if rebuild {
        c.dirty = false;
        c.building = true;
        let (base, body, fc, hr, cl) = (c.base.clone(), c.body.clone(), c.face.clone(), c.hair.clone(), c.colors.clone());
        let hidden = c.hidden.clone();
        // only the hair and outfit in use stay loaded (each donor is a whole character with its pictures)
        let want: Vec<PathBuf> = [&c.hair, &c.outfit].iter().filter_map(|x| x.strip_prefix("file:")).map(PathBuf::from).collect();
        c.donors.retain(|k, _| want.contains(k));
        for p in &want {
            if !c.donors.contains_key(p) {
                match hearth_assets::load(p) {
                    Ok(m) => {
                        c.donors.insert(p.clone(), Arc::new(m));
                    }
                    Err(e) => c.said = format!("Couldn't load {}: {e}", p.display()),
                }
            }
        }
        let donor: Option<Arc<ModelFile>> = c.hair.strip_prefix("file:").and_then(|p| c.donors.get(Path::new(p)).cloned());
        let outfit: Option<Arc<ModelFile>> = c.outfit.strip_prefix("file:").and_then(|p| c.donors.get(Path::new(p)).cloned());
        let (old, old_pictures) = c.built.as_ref().map(|b| b.gpu.clone()).unwrap_or_default();
        if let Some(jobs) = world.resource_mut::<RendererJobs>() {
            jobs.0.push(Box::new(move |w: &mut World, r: &mut Renderer| {
                let built = build(r, base, &body, &fc, &hr, &cl, &hidden, donor.as_deref(), outfit.as_deref());
                for m in old {
                    r.remove_mesh(m);
                }
                for t in old_pictures {
                    r.remove_texture(t);
                }
                if std::env::var_os("HEARTH_CREATOR_MEM").is_some() {
                    let rss = std::fs::read_to_string("/proc/self/status").unwrap_or_default().lines().find(|l| l.starts_with("VmRSS")).unwrap_or("").to_string();
                    eprintln!("creator rebuilt: {} | {rss}", r.holding());
                }
                if let Some(c) = w.resource_mut::<Creator>() {
                    c.built = Some(built);
                    c.building = false;
                    c.shown = 0;
                }
            }));
        }
    }
    // a card waiting: the next picture's portrait, with the character inside
    if let Some(c) = world.resource_mut::<Creator>() {
        if !c.busy() {
            c.shown = c.shown.saturating_add(1);
        }
    }
    let card = world.resource_mut::<Creator>().filter(|c| !c.busy() && c.shown >= 2).and_then(|c| c.portrait.take().map(|p| (p, c.character())));
    if let Some((path, character)) = card {
        if let Some(jobs) = world.resource_mut::<RendererJobs>() {
            jobs.0.push(Box::new(move |w: &mut World, r: &mut Renderer| {
                let t = r.picture();
                let (pw, ph) = (t.width(), t.height());
                let said = r
                    .read_rgba(t)
                    .and_then(|rgba| {
                        let (img, cw, ch) = portrait(&rgba, pw, ph);
                        card_bytes(&img, cw, ch, &character)
                    })
                    .and_then(|bytes| {
                        let part = path.with_extension("png.part");
                        std::fs::write(&part, bytes).and_then(|_| std::fs::rename(&part, &path)).map_err(|e| e.to_string())
                    })
                    .map(|_| format!("Saved {} and its card", character.name))
                    .unwrap_or_else(|e| format!("Saved, but the card couldn't be made: {e}"));
                if let Some(c) = w.resource_mut::<Creator>() {
                    c.said = said;
                }
            }));
        }
    }
    // the turntable: turned round the up axis, standing at the middle
    // VRMs stand facing along their own +z, which upright puts along +x here: a quarter turn faces the camera
    let turn = Mat4::from_rotation_z(spin + std::f32::consts::FRAC_PI_2);
    let drawn: Vec<SkinnedObject> = world
        .resource::<Creator>()
        .and_then(|c| c.built.as_ref())
        .map(|b| b.parts.iter().map(|(mesh, material, bones)| SkinnedObject { object: hearth_render::Object { mesh: *mesh, transform: turn * b.upright, material: *material }, bones: bones.clone() }).collect())
        .unwrap_or_default();
    let still: Vec<hearth_render::Object> = world
        .resource::<Creator>()
        .and_then(|c| c.built.as_ref())
        .map(|b| b.still.iter().map(|(mesh, material, at)| hearth_render::Object { mesh: *mesh, transform: turn * b.upright * *at, material: *material }).collect())
        .unwrap_or_default();
    if let Some(more) = world.resource_mut::<MoreSkinned>() {
        more.0 = drawn;
    }
    if let Some(more) = world.resource_mut::<MoreObjects>() {
        more.0 = still;
    }
    // the camera: the whole body, or the face close up (she faces -y, the camera looks along +y)
    // (aimed a little left of her, so she stands in the middle of the space beside the panel)
    let (eye, target) = if close { (Vec3::new(-0.12, -1.25, 1.45), Vec3::new(-0.12, 0.0, 1.42)) } else { (Vec3::new(-0.34, -3.7, 1.0), Vec3::new(-0.34, 0.0, 0.84)) };
    let d = (target - eye).normalize();
    let rotation = Quat::from_rotation_z((-d.x).atan2(d.y)) * Quat::from_rotation_x(d.z.asin());
    let cams: Vec<hearth_world::Entity> = world.query::<CreatorCamera>().map(|(e, _)| e).collect();
    for e in cams {
        if let Some(t) = world.get_mut::<Transform>(e) {
            t.translation = eye;
            t.rotation = rotation;
        }
    }
}

/// The base with every choice applied, put on the graphics card and stood in a relaxed pose.
#[allow(clippy::too_many_arguments)]
fn build(r: &mut Renderer, base: ModelFile, body: &shape::Body, fc: &face::Face, hr: &str, cl: &colors::Colors, hidden: &std::collections::BTreeSet<String>, donor: Option<&ModelFile>, outfit: Option<&ModelFile>) -> Built {
    let mut file = base;
    face::apply(&mut file, fc);
    if let Some(o) = outfit {
        // a whole outfit for a whole outfit: if it can't be put on, she keeps her own
        let before = file.clone();
        if let Err(e) = hearth_charmaker::outfits::transplant(&mut file, o) {
            eprintln!("creator: outfit: {e}");
            file = before;
        }
    }
    match donor {
        Some(d) => {
            if let Err(e) = hearth_charmaker::hair_parts::transplant(&mut file, d) {
                eprintln!("creator: hair part: {e}");
            }
        }
        None if !hr.is_empty() && !hr.starts_with("file:") => {
            hair::apply(&mut file, &hair::Style::preset(hr));
        }
        None => {}
    }
    colors::apply(&mut file, cl);
    let file = shape::reshape(&file, body);
    let (up, _notes) = crate::models::upload(r, file);
    let file = &up.file;
    let upright = up.settings.upright().matrix();
    // each drawn part's node, in the order flat_parts walks them
    let mut part_of = Vec::new();
    let mut walk: Vec<usize> = file.roots.clone();
    while let Some(n) = walk.pop() {
        if let Some(k) = file.nodes[n].mesh {
            for pi in 0..file.meshes[k].parts.len() {
                part_of.push((n, k, pi));
            }
        }
        walk.extend(file.nodes[n].children.iter().copied());
    }
    // the pose: standing (a moment of motion capture), the model's own constraints, the hair settled
    let rest: Vec<Quat> = file.nodes.iter().map(|n| n.rotation).collect();
    let mut locals = rest.clone();
    let mut moved = None;
    if let Ok(bvh) = crate::retarget::Bvh::parse(include_str!("../assets/stances/stand.bvh")) {
        let m = crate::retarget::Motion::from_bvh(bvh);
        if let Ok(mut fit) = crate::retarget::Retarget::new(&m, file, &rest, crate::retarget::names_for(&m)) {
            fit.turn(-std::f32::consts::FRAC_PI_2);
            moved = fit.pose(&m, 0.1, &rest, &mut locals);
            crate::retarget::relax_hands(file, &rest, &mut locals);
            for (b, n) in &file.humanoid {
                if b == "head" || b == "neck" {
                    locals[*n] = rest[*n];
                }
            }
        }
    }
    crate::vrm::apply_constraints(file, &rest, &mut locals, moved);
    let mut world = crate::vrm::world_matrices_moved(file, &locals, moved);
    let mut springs = crate::vrm::Springs::new(file, &locals);
    if !springs.is_empty() {
        for _ in 0..90 {
            world = springs.step_moved(file, &mut locals.clone(), moved, 1.0 / 30.0);
        }
    }
    let flat = up.flat_parts();
    let mut parts = Vec::new();
    let mut still = Vec::new();
    for (i, (m, _)) in flat.into_iter().enumerate() {
        let Some(&(node, k, pi)) = part_of.get(i) else { continue };
        let part_name = file.meshes[k].parts[pi].1.and_then(|x| file.materials.get(x)).map(|x| x.name.clone()).unwrap_or_default();
        if hidden.contains(&part_name) {
            r.remove_mesh(m.mesh);
            continue;
        }
        let mut mat = m.material;
        mat.kind = MaterialKind::Toon;
        mat.roughness = mat.roughness.max(0.35);
        mat.metallic = 0.0;
        // anime face shading on the face's skin
        let name = file.meshes[k].parts[pi].1.and_then(|x| file.materials.get(x)).map(|x| x.name.to_ascii_lowercase()).unwrap_or_default();
        if name.contains("face") && name.contains("skin") {
            let mut verts = file.meshes[k].shaped(pi, &[]);
            crate::vrm::face_normals(&mut verts, Vec3::Z);
            let _ = r.update_mesh(m.mesh, &verts);
        }
        match file.nodes[node].skin {
            Some(s) => parts.push((m.mesh, mat, crate::vrm::bones(file, s, &world))),
            None => still.push((m.mesh, mat, world[node])),
        }
    }
    Built { parts, still, upright, gpu: up.gpu_ids() }
}

/// The creator's screen: tabs of sliders and choices on the left, the turntable's buttons along the bottom.
pub fn layer(ui: &mut egui::Ui, world: &mut World) {
    let Some(c) = world.resource_mut::<Creator>() else { return };
    let ink = egui::Color32::from_rgb(236, 232, 246);
    let accent = egui::Color32::from_rgb(232, 120, 160);
    let panel = egui::Frame::new().fill(egui::Color32::from_rgba_unmultiplied(18, 16, 28, 228)).inner_margin(egui::Margin::same(14)).corner_radius(egui::CornerRadius::same(10));
    let screen = ui.max_rect();
    let width = (screen.width() * 0.3).clamp(300.0, 420.0);
    let area = egui::Rect::from_min_size(screen.min + egui::vec2(16.0, 16.0), egui::vec2(width, screen.height() - 32.0));
    let mut changed = false;
    ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
        panel.show(ui, |ui| {
            ui.set_min_size(area.size() - egui::vec2(28.0, 28.0));
            ui.visuals_mut().override_text_color = Some(ink);
            ui.label(egui::RichText::new("Character Creator").size(22.0).strong().color(accent));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label("Name");
                ui.text_edit_singleline(&mut c.name);
            });
            let bases = c.bases(&c.first_base.clone());
            if bases.len() > 1 {
                let now = c.base_path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                let mut pick = None;
                ui.horizontal(|ui| {
                    ui.label("Base");
                    egui::ComboBox::from_id_salt("creator base").selected_text(now).show_ui(ui, |ui| {
                        for b in &bases {
                            let name = b.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                            if ui.selectable_label(*b == c.base_path, name).clicked() {
                                pick = Some(b.clone());
                            }
                        }
                    });
                });
                if let Some(b) = pick {
                    if let Err(e) = c.switch_base(&b) {
                        c.said = e;
                    }
                }
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                for (t, name) in [(Tab::Body, "Body"), (Tab::Face, "Face"), (Tab::Hair, "Hair"), (Tab::Colors, "Colours"), (Tab::Outfit, "Outfit"), (Tab::Save, "Save")] {
                    let on = c.tab == t;
                    let text = egui::RichText::new(name).size(15.0).color(if on { accent } else { ink });
                    if ui.add(egui::Button::new(text).selected(on)).clicked() {
                        c.tab = t;
                    }
                }
            });
            ui.separator();
            egui::ScrollArea::vertical().auto_shrink([false, false]).max_height(area.height() - 170.0).show(ui, |ui| match c.tab {
                Tab::Body => {
                    ui.label(egui::RichText::new("Presets").strong());
                    ui.horizontal_wrapped(|ui| {
                        for p in shape::PRESETS {
                            if ui.button(label(p)).clicked() {
                                c.body = shape::Body::preset(p);
                                changed = true;
                            }
                        }
                        for (name, spec) in c.packs.body.clone() {
                            if ui.button(egui::RichText::new(name).italics()).clicked() {
                                c.body = shape::Body::from_spec(&spec);
                                changed = true;
                            }
                        }
                    });
                    ui.add_space(6.0);
                    for (group, names) in BODY_GROUPS {
                        ui.label(egui::RichText::new(*group).strong().color(accent));
                        for (k, v) in c.body.sliders() {
                            if names.contains(&k) {
                                let (lo, hi) = shape::Body::range(k);
                                changed |= slider(ui, &label(k), v, lo, hi);
                            }
                        }
                        ui.add_space(4.0);
                    }
                }
                Tab::Face => {
                    ui.label(egui::RichText::new("Presets").strong());
                    ui.horizontal_wrapped(|ui| {
                        for p in face::PRESETS {
                            if ui.button(label(p)).clicked() {
                                c.face = face::Face::preset(p);
                                changed = true;
                            }
                        }
                        for (name, spec) in c.packs.face.clone() {
                            if ui.button(egui::RichText::new(name).italics()).clicked() {
                                c.face = face::Face::from_spec(&spec);
                                changed = true;
                            }
                        }
                    });
                    ui.add_space(6.0);
                    for (group, names) in FACE_GROUPS {
                        ui.label(egui::RichText::new(*group).strong().color(accent));
                        for (k, v) in c.face.sliders() {
                            if names.contains(&k) {
                                let (lo, hi) = face::Face::range(k);
                                changed |= slider(ui, &label(k), v, lo, hi);
                            }
                        }
                        ui.add_space(4.0);
                    }
                }
                Tab::Hair => {
                    ui.label(egui::RichText::new("Hairstyle").strong());
                    ui.horizontal_wrapped(|ui| {
                        if ui.add(egui::Button::new("Her own").selected(c.hair.is_empty())).clicked() {
                            c.hair.clear();
                            changed = true;
                        }
                        for p in c.packs.hair.clone() {
                            let key = format!("file:{}", p.display());
                            let name = p.file_stem().map(|s| s.to_string_lossy().replace("AvatarSample_", "Style ")).unwrap_or_default();
                            if ui.add(egui::Button::new(name).selected(c.hair == key)).clicked() {
                                c.hair = key;
                                changed = true;
                            }
                        }
                    });
                    if c.packs.hair.is_empty() {
                        ui.label(egui::RichText::new("Add hair packs in mods/<pack>/creator/hair/").weak());
                    }
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new("Colour the hair in Colours.").weak());
                }
                Tab::Colors => {
                    ui.label(egui::RichText::new("Presets").strong());
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("As made").clicked() {
                            c.colors = colors::Colors::default();
                            changed = true;
                        }
                        for p in colors::PRESETS {
                            if ui.button(label(p)).clicked() {
                                c.colors = colors::Colors::preset(p);
                                changed = true;
                            }
                        }
                        for (name, spec) in c.packs.colors.clone() {
                            if ui.button(egui::RichText::new(name).italics()).clicked() {
                                c.colors = colors::Colors::from_spec(&spec);
                                changed = true;
                            }
                        }
                    });
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new("Each part").strong().color(accent));
                    for (k, v) in c.colors.slots() {
                        ui.horizontal(|ui| {
                            let mut on = v.is_some();
                            if ui.checkbox(&mut on, label(k)).changed() {
                                *v = if on { Some([0.8, 0.8, 0.8]) } else { None };
                                changed = true;
                            }
                            if let Some(rgb) = v.as_mut() {
                                if egui::color_picker::color_edit_button_rgb(ui, rgb).changed() {
                                    changed = true;
                                }
                            } else {
                                ui.label(egui::RichText::new("as made").weak());
                            }
                        });
                    }
                }
                Tab::Outfit => {
                    ui.label(egui::RichText::new("Outfit").strong());
                    ui.horizontal_wrapped(|ui| {
                        if ui.add(egui::Button::new("Her own").selected(c.outfit.is_empty())).clicked() {
                            c.outfit.clear();
                            changed = true;
                        }
                        for p in c.packs.outfits.clone() {
                            let key = format!("file:{}", p.display());
                            let name = p.file_stem().map(|s| s.to_string_lossy().replace("AvatarSample_", "Outfit ")).unwrap_or_default();
                            if ui.add(egui::Button::new(name).selected(c.outfit == key)).clicked() {
                                c.outfit = key;
                                changed = true;
                            }
                        }
                    });
                    if c.packs.outfits.is_empty() {
                        ui.label(egui::RichText::new("Add outfit packs in mods/<pack>/creator/outfits/").weak());
                    }
                    ui.add_space(8.0);
                    ui.label(egui::RichText::new("Shoes and accessories").strong());
                    let pieces = c.optional_pieces();
                    if pieces.is_empty() {
                        ui.label("This base has no pieces that come off.");
                    }
                    for (label_text, mat) in pieces {
                        let mut on = !c.hidden.contains(&mat);
                        if ui.checkbox(&mut on, label_text).changed() {
                            if on {
                                c.hidden.remove(&mat);
                            } else {
                                c.hidden.insert(mat);
                            }
                            changed = true;
                        }
                    }
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new("Clothing always stays on. Colour each piece in Colours.").weak());
                }
                Tab::Save => {
                    if ui.button("Save this character").clicked() {
                        c.said = match c.save() {
                            Ok(p) => format!("Saved to {}", p.display()),
                            Err(e) => format!("Couldn't save: {e}"),
                        };
                    }
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new("Saved characters").strong());
                    let saved = c.saved();
                    if saved.is_empty() {
                        ui.label("None yet.");
                    }
                    // cards as portraits (three to a row), click to load; characters without a card as buttons
                    let mut pick = None;
                    ui.horizontal_wrapped(|ui| {
                        for p in &saved {
                            let name = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                            match thumb(ui.ctx(), &mut c.thumbs, p) {
                                Some(tex) => {
                                    ui.vertical(|ui| {
                                        ui.set_width(100.0);
                                        let img = egui::Image::new((tex.id(), egui::vec2(96.0, 128.0))).corner_radius(6.0);
                                        if ui.add(egui::Button::image(img)).on_hover_text(format!("Load {name}")).clicked() {
                                            pick = Some((p.clone(), name.clone()));
                                        }
                                        ui.label(egui::RichText::new(&name).small());
                                    });
                                }
                                None => {
                                    if ui.button(format!("Load {name}")).clicked() {
                                        pick = Some((p.clone(), name.clone()));
                                    }
                                }
                            }
                        }
                    });
                    if let Some((p, name)) = pick {
                        c.said = match c.load(&p) {
                            Ok(()) => format!("Loaded {name}"),
                            Err(e) => format!("Couldn't load: {e}"),
                        };
                    }
                    if !c.said.is_empty() {
                        ui.add_space(6.0);
                        ui.label(c.said.clone());
                    }
                }
            });
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Random").clicked() {
                    c.randomize();
                }
                if ui.button("Reset").clicked() {
                    c.reset();
                }
                if c.busy() {
                    ui.label(egui::RichText::new("Building...").color(accent));
                }
            });
        });
    });
    // the turntable's buttons, bottom middle of the view
    let bar = egui::Rect::from_center_size(egui::pos2((area.right() + screen.right()) * 0.5, screen.bottom() - 40.0), egui::vec2(420.0, 44.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(bar), |ui| {
        panel.show(ui, |ui| {
            ui.visuals_mut().override_text_color = Some(ink);
            ui.horizontal(|ui| {
                if ui.button("Turn left").clicked() {
                    c.spin -= 0.5;
                }
                if ui.button(if c.spinning { "Stop" } else { "Spin" }).clicked() {
                    c.spinning = !c.spinning;
                }
                if ui.button("Turn right").clicked() {
                    c.spin += 0.5;
                }
                if ui.button(if c.close_up { "Whole body" } else { "Face" }).clicked() {
                    c.close_up = !c.close_up;
                }
            });
        });
    });
    if changed {
        c.dirty = true;
    }
}

const BODY_GROUPS: &[(&str, &[&str])] = &[
    ("Overall", &["height", "weight", "muscle", "head"]),
    ("Upper body", &["neck", "neck_width", "shoulders", "chest", "bust", "torso", "waist"]),
    ("Arms", &["arms", "upper_arms", "forearms", "arm_thickness", "upper_arm_size", "forearm_size", "hands"]),
    ("Lower body", &["hips", "legs", "thigh_length", "shin_length", "thighs", "calves", "feet"]),
];

const FACE_GROUPS: &[(&str, &[&str])] = &[
    ("Eyes", &["eye_size", "eye_width", "eye_spacing", "eye_height", "eye_tilt"]),
    ("Brows", &["brow_height", "brow_tilt", "brow_spacing"]),
    ("Nose", &["nose_height", "nose_size", "nose_length"]),
    ("Mouth", &["mouth_size", "mouth_width", "mouth_height"]),
    ("Face shape", &["face_width", "cheeks", "jaw_width", "chin_length", "chin_width", "chin_forward"]),
    ("Ears", &["ear_size", "ear_point"]),
];

/// A slider; true when it's let go after a change (or changed with the keyboard), so the model rebuilds once.
fn slider(ui: &mut egui::Ui, name: &str, v: &mut f32, lo: f32, hi: f32) -> bool {
    let r = ui.add(egui::Slider::new(v, lo..=hi).text(name).fixed_decimals(2));
    (r.changed() && !r.dragged()) || r.drag_stopped()
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_character_saves_and_loads_the_same() {
        let body = shape::Body { height: 1.05, bust: 1.1, ..shape::Body::default() };
        let f = face::Face { ear_point: 1.0, ..face::Face::default() };
        let c = Character { name: "Ayla".into(), base: "molly.vrm".into(), body: body.to_spec(), face: f.to_spec(), hair: "bob".into(), colors: colors::Colors::preset("silver").to_spec(), outfit: String::new(), hidden: Vec::new() };
        let text = serde_json::to_string(&c).unwrap();
        let back: Character = serde_json::from_str(&text).unwrap();
        assert_eq!(back, c);
        let b2 = shape::Body::from_spec(&back.body);
        assert!((b2.height - 1.05).abs() < 1e-3 && (b2.bust - 1.1).abs() < 1e-3);
        assert!((face::Face::from_spec(&back.face).ear_point - 1.0).abs() < 1e-3);
    }

    #[test]
    fn body_choices_stay_adult() {
        let b = shape::Body::from_spec("height=0.5,head=1.6");
        assert!(b.height >= 0.85 && b.head <= 1.1);
    }

    #[test]
    fn packs_add_presets_and_bases() {
        let dir = std::env::temp_dir().join(format!("hearth-creator-packs-{}", std::process::id()));
        let pack = dir.join("elves").join("creator");
        std::fs::create_dir_all(pack.join("bases")).unwrap();
        std::fs::write(pack.join("presets.json"), r#"{"body": {"Ranger": "slender,legs=1.1"}, "face": {"High elf": "elf,eye_tilt=0.2"}}"#).unwrap();
        std::fs::write(pack.join("bases").join("elf.vrm"), b"not read here").unwrap();
        std::fs::create_dir_all(dir.join("broken").join("creator")).unwrap();
        std::fs::write(dir.join("broken").join("creator").join("presets.json"), "{oops").unwrap();
        let p = Packs::read(&dir);
        assert_eq!(p.body, vec![("Ranger".to_string(), "slender,legs=1.1".to_string())]);
        assert_eq!(p.face.len(), 1);
        assert_eq!(p.bases.len(), 1);
        assert_eq!(p.problems.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_card_carries_its_character() {
        let c = Character { name: "Ayla".into(), base: "molly.vrm".into(), body: "height=1.050".into(), face: "ear_point=1.000".into(), hair: "bob".into(), colors: "silver".into(), outfit: String::new(), hidden: vec!["Shoes".into()] };
        let px = vec![200u8; 4 * 4 * 4];
        let bytes = card_bytes(&px, 4, 4, &c).unwrap();
        assert!(image::load_from_memory(&bytes).is_ok());
        assert_eq!(read_card(&bytes).unwrap(), c);
        assert!(read_card(&card_bytes(&px, 4, 4, &Character::default()).unwrap()).is_ok());
    }

    #[test]
    fn hair_and_outfit_parts_save_and_load() {
        let c = Character {
            name: "Ayla".into(),
            base: "mods/vroid-samples/creator/bases/molly.vrm".into(),
            hair: "file:mods/vroid-samples/creator/hair/AvatarSample_B.vrm".into(),
            outfit: "file:mods/vroid-samples/creator/outfits/AvatarSample_D.vrm".into(),
            colors: "hair=#d6d8e4".into(),
            hidden: vec!["N00_008_01_Shoes_01_CLOTH".into()],
            ..Default::default()
        };
        // in a save file
        let back: Character = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert_eq!(back, c);
        // on a card
        let px = vec![200u8; 4 * 4 * 4];
        assert_eq!(read_card(&card_bytes(&px, 4, 4, &c).unwrap()).unwrap(), c);
        // into the creator and out again
        let mut cr = Creator::new_from(ModelFile::default(), Path::new("molly.vrm"));
        cr.take(&c);
        let out = cr.character();
        assert_eq!((out.hair, out.outfit), (c.hair.clone(), c.outfit.clone()));
    }

    #[test]
    fn saves_from_before_outfits_still_load() {
        let old = r#"{"name":"Ayla","base":"molly.vrm","body":"","face":"","hair":"bob","colors":"silver"}"#;
        let c: Character = serde_json::from_str(old).unwrap();
        assert!(c.outfit.is_empty() && c.hidden.is_empty());
    }

    #[test]
    fn clothing_never_comes_off() {
        let mut base = ModelFile::default();
        for n in ["N00_002_03_Tops_01_CLOTH_01", "N00_010_01_Onepiece_00_CLOTH_01", "N00_008_01_Shoes_01_CLOTH", "N00_000_00_Body_00_SKIN"] {
            base.materials.push(hearth_assets::MaterialAsset { name: n.into(), ..Default::default() });
        }
        let mut c = Creator::new_from(base, Path::new("x.vrm"));
        let pieces: Vec<String> = c.optional_pieces().into_iter().map(|(_, m)| m).collect();
        assert_eq!(pieces, vec!["N00_008_01_Shoes_01_CLOTH".to_string()]);
        // a card asking for clothing off is ignored
        c.take(&Character { hidden: vec!["N00_002_03_Tops_01_CLOTH_01".into()], ..Default::default() });
        assert!(c.hidden.is_empty());
    }

    #[test]
    fn names_make_safe_file_names() {
        assert_eq!(file_name("Ayla the Elf!"), "ayla-the-elf");
        assert_eq!(file_name("../.."), "character");
    }
}
