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
    /// Makeup worn ("blush=#ff8fa8:0.50,lips=#c8283c:0.80"; empty for none).
    #[serde(default)]
    pub makeup: String,
    /// Extras the creator makes ("ears,tail,wings,stripes,fishnets,hair2=#eeeeee"; empty for none).
    #[serde(default)]
    pub extras: String,
    /// Shoes and accessories taken off (their material names; clothing never comes off).
    #[serde(default)]
    pub hidden: Vec<String>,
    /// What she holds (`file:<path>@x,y,z`: a model and its grip; empty for nothing).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub held: String,
    /// A monster's own parts on this body (a .glb: its head, horns, tail, each riding a bone; `hearth_charmaker::beast`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub beast: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tab {
    Race,
    Body,
    Face,
    Hair,
    Colors,
    Outfit,
    /// The cards (saved characters).
    Save,
    /// The mod packs and base characters.
    Mods,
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
    /// Races to be: monster people's parts to put on any base (`creator/folk/*.glb`; `bestiary::kin::RACES`).
    pub folk: Vec<PathBuf>,
    /// Packs that couldn't be read, and why.
    pub problems: Vec<String>,
    /// Every pack's name (its folder in `mods/`).
    pub names: Vec<String>,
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
            out.names.push(name.clone());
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
            out.folk.extend(std::fs::read_dir(dir.join("folk")).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("glb"))));
            // whole outfits (.vrm) and outfits made in Hearth Forge from pieces of several (.json recipes)
            let mut outfits: Vec<PathBuf> = std::fs::read_dir(dir.join("outfits")).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("vrm") || x.eq_ignore_ascii_case("json"))).collect();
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
    /// The race's own parts (as in [`Character::beast`]); empty for a human.
    pub beast: String,
    pub makeup: hearth_charmaker::makeup::Makeup,
    pub extras: hearth_charmaker::extras::Extras,
    /// Shoes and accessories taken off (material names).
    pub hidden: std::collections::BTreeSet<String>,
    pub tab: Tab,
    /// The turntable's angle (radians) and whether it turns by itself.
    pub spin: f32,
    pub spinning: bool,
    /// Where the turntable is gliding to (the turn buttons): `spin` eases there.
    pub spin_to: f32,
    /// A little bounce on her toes (metres; 0 stands still): shows the body physics.
    pub bounce: f32,
    /// Clay: every material plain light grey, no pictures (Hearth Forge's Clay view).
    pub clay: bool,
    /// Physics off: hair, clothes and body hold their shape (the springs stay at rest).
    pub still: bool,
    /// Anime or realistic (rebuilds and changes the scene's finishing).
    pub look: Look,
    look_shown: Option<Look>,
    /// Her pictures on the graphics card, kept from one change to the next.
    pictures: crate::models::KeptPictures,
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
    /// How close the camera is: 0 the whole body, 1 the face; it eases to `zoom_to`.
    pub zoom: f32,
    pub zoom_to: f32,
    /// No panels (for screenshots of the character alone: the thumbs tool).
    pub hide_ui: bool,
    /// The character in the middle of the picture (Hearth Forge's pictures of characters and outfits).
    pub centred: bool,
    /// Something in her right hand (Hearth Forge's Weapons & items, "In a hand"): `file:<item.glb>@x,y,z`, its grip
    /// in the item's own space; empty for nothing.
    pub held: String,
    /// The open sub-tab of each tab.
    sub: HashMap<Tab, usize>,
    /// Show only one pack's hairstyles and outfits.
    pack_filter: Option<String>,
    /// Undo and redo steps, and the choices as last stepped (names left out).
    undo: Vec<Character>,
    redo: Vec<Character>,
    last: Option<Character>,
    stepping: bool,
    renaming: bool,
    renamed_once: bool,
    fonts_set: bool,
    said_shown: String,
    said_at: f64,
}

/// The model as last built: its parts on the graphics card, each with its bones in the creator's pose.
/// Where the first base's head sits, which the camera's places below were set for (metres).
const HEAD_AT: f32 = 1.36;

struct Built {
    parts: Vec<(MeshId, Material, Vec<Mat4>)>,
    /// Their materials' names, in small letters.
    names: Vec<String>,
    /// Which of them are too small to see from across a room (lashes, brows, the eyes' lines and shine, the mouth).
    small: Vec<bool>,
    /// Their simpler versions for far off, finest first.
    simpler: Vec<Vec<MeshId>>,
    /// Parts that don't bend, each at its node's place.
    still: Vec<(MeshId, Material, Mat4)>,
    upright: Mat4,
    /// Everything it put on the graphics card (LODs included), freed when it's rebuilt.
    gpu: (Vec<MeshId>, Vec<hearth_render::TextureId>),
    /// What keeps her alive on the turntable: breathing, a little sway, and the hair, clothes and body swinging.
    live: Option<Live>,
    /// How high her head sits (metres), so the camera fits any height.
    head: f32,
}

/// The model's bones and springs, moved every frame (pictures left out: only the bones are needed).
struct Live {
    file: ModelFile,
    rest: Vec<Quat>,
    pose: Vec<Quat>,
    moved: Option<(usize, Vec3)>,
    springs: crate::vrm::Springs,
    /// Each entry of `Built::parts`: its skin; each of `Built::still`: its node.
    skins: Vec<usize>,
    still_nodes: Vec<usize>,
    hips: Option<usize>,
    chest: Option<usize>,
    /// Bat wings' bones (left, right): flapped slowly.
    wings: Vec<(usize, f32)>,
    /// A race's tail, where it grows from: wagged slowly.
    tail: Option<usize>,
    spine: Option<usize>,
    time: f32,
    /// The turn last frame: a jump too big to be a real movement settles the springs afresh, so nothing whips.
    last_spin: Option<f32>,
}

impl Live {
    /// Wings and tail alive before the springs carry on from them: wings open and fold slowly with a lift at the open, and
    /// draw in at a run; a tail wags from side to side, quicker on the move, and trails behind a turn.
    fn stir(&self, l: &mut [Quat], speed: f32, turn: f32) {
        let t = self.time;
        let fast = (speed / 5.0).clamp(0.0, 1.0);
        for &(n, side) in &self.wings {
            let beat = (t * 1.3).sin();
            l[n] *= Quat::from_rotation_y(side * (0.28 * beat * (1.0 - 0.6 * fast) - 0.1 + 0.35 * fast)) * Quat::from_rotation_z(side * 0.08 * beat);
        }
        if let Some(n) = self.tail {
            // (two waves out of step, so it never looks like a clock)
            let wag = 0.20 * (t * 1.6).sin() + 0.09 * (t * 2.7 + 0.6).sin() + fast * 0.16 * (t * 7.0).sin();
            let lift = 0.06 * (t * 0.9 + 1.0).sin() + 0.22 * fast;
            l[n] *= Quat::from_rotation_y(wag - (turn * 0.16).clamp(-0.5, 0.5)) * Quat::from_rotation_x(lift);
        }
    }
}

/// How characters are drawn: anime (cel shading, painted shadows, ink lines: Genshin Impact's way) or realistic
/// (light soaking into skin, strand highlights on hair, reflections: The First Descendant's way).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Look {
    #[default]
    Anime,
    Realistic,
    /// Anime faces and skin, with realistic hair and clothes (Wuthering Waves, Honkai Star Rail).
    Mix,
}

impl Look {
    /// The scene's finishing for this look (lines, tone, glow, shading from all round).
    pub fn post(self) -> hearth_render::Post {
        match self {
            Look::Anime => hearth_render::Post { ink: 2.2, flat_tone: true, bloom: 0.06, bloom_threshold: 0.85, light_wash: 0.0, saturation: 1.12, contrast: 1.08, warmth: 0.02, ao: 0.0, reflections: 0.0, bounce: 0.0, smooth_edges: true, ..hearth_render::Post::default() },
            Look::Mix => hearth_render::Post { ink: 2.0, flat_tone: false, bloom: 0.12, bloom_threshold: 0.85, light_wash: 0.0, saturation: 1.08, contrast: 1.08, warmth: 0.04, vignette: 0.15, ao: 0.6, reflections: 0.0, bounce: 0.0, smooth_edges: true, ..hearth_render::Post::default() },
            Look::Realistic => hearth_render::Post { ink: 0.0, flat_tone: false, bloom: 0.14, bloom_threshold: 0.9, light_wash: 0.0, saturation: 1.02, contrast: 1.1, warmth: 0.02, vignette: 0.25, ao: 1.0, reflections: 0.0, bounce: 0.0, smooth_edges: true, ..hearth_render::Post::default() },
        }
    }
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
            beast: String::new(),
            outfit: String::new(),
            makeup: Default::default(),
            extras: Default::default(),
            colors: colors::Colors::default(),
            hidden: Default::default(),
            tab: Tab::Body,
            spin: 0.0,
            spinning: false,
            spin_to: 0.0,
            bounce: 0.0,
            clay: false,
            still: false,
            look: Look::Anime,
            look_shown: None,
            pictures: Default::default(),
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
            zoom: 0.0,
            zoom_to: 0.0,
            hide_ui: false,
            centred: false,
            held: String::new(),
            sub: HashMap::new(),
            pack_filter: None,
            undo: Vec::new(),
            redo: Vec::new(),
            last: None,
            stepping: false,
            renaming: false,
            renamed_once: false,
            fonts_set: false,
            said_shown: String::new(),
            said_at: 0.0,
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
        Character { beast: self.beast.clone(), name: self.name.clone(), base: self.base_path.display().to_string(), body: self.body.to_spec(), face: self.face.to_spec(), hair: self.hair.clone(), colors: self.colors.to_spec(), outfit: self.outfit.clone(), makeup: self.makeup.to_spec(), extras: self.extras.to_spec(), hidden: self.hidden.iter().cloned().collect(), held: self.held.clone() }
    }

    /// Takes a saved character's choices (its base must be this creator's base).
    pub fn take(&mut self, c: &Character) {
        self.name = c.name.clone();
        self.body = shape::Body::from_spec(&c.body);
        self.face = face::Face::from_spec(&c.face);
        self.hair = c.hair.clone();
        self.outfit = c.outfit.clone();
        self.makeup = hearth_charmaker::makeup::Makeup::from_spec(&c.makeup);
        self.extras = hearth_charmaker::extras::Extras::from_spec(&c.extras);
        self.held = c.held.clone();
        self.beast = c.beast.clone();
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
        self.beast.clear();
        self.outfit.clear();
        self.makeup = Default::default();
        self.extras = Default::default();
        self.colors = colors::Colors::default();
        self.hidden.clear();
        self.dirty = true;
    }

    /// Opens a sub-tab of the open tab (0 is the first).
    pub fn open_sub(&mut self, i: usize) {
        self.sub.insert(self.tab, i);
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
        env.sky = Some(hearth_render::Sky { zenith: [0.050, 0.055, 0.105], horizon: [0.150, 0.130, 0.225], ground: [0.030, 0.030, 0.045], physical: false, stars: 0.0, clouds: 0.0, moon: 0.0 });
        env.fog = None;
        env.shadows = true;
        env.post = hearth_render::Post { ink: 2.2, flat_tone: true, bloom: 0.08, bloom_threshold: 0.8, light_wash: 0.0, saturation: 1.12, contrast: 1.08, ao: 0.0, reflections: 0.0, bounce: 0.0, smooth_edges: true, ..hearth_render::Post::default() };
    }
    // a sun shines along its own -z: tipped forward, it lights her front from above and a little to her right
    let sun = world.spawn_named("Creator sun", Transform { rotation: Quat::from_rotation_z(0.45) * Quat::from_rotation_x(0.8), ..Transform::default() });
    world.insert(sun, crate::SunLight { intensity: 2.9, color: [1.0, 0.975, 0.95], ..crate::SunLight::default() });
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
        c.spin_to = c.spin;
    } else {
        c.spin += (c.spin_to - c.spin) * (dt * 5.0).min(1.0);
    }
    if c.close_up {
        // asked for from code (screenshots): straight to the face
        c.close_up = false;
        c.zoom_to = 1.0;
        c.zoom = 1.0;
    }
    c.zoom += (c.zoom_to - c.zoom) * (dt * 8.0).min(1.0);
    let (spin, zoom) = (c.spin, c.zoom);
    if c.look_shown != Some(c.look) {
        let look = c.look;
        if c.look_shown.is_some() {
            c.dirty = true;
        }
        c.look_shown = Some(look);
        if let Some(env) = world.resource_mut::<crate::Environment>() {
            env.post = look.post();
            env.ambient = match look {
                Look::Realistic => [0.42, 0.42, 0.48],
                Look::Mix => [0.38, 0.38, 0.46],
                Look::Anime => [0.32, 0.34, 0.42],
            };
        }
    }
    let Some(c) = world.resource_mut::<Creator>() else { return };
    let rebuild = c.dirty && !c.building;
    if rebuild {
        c.dirty = false;
        c.building = true;
        let (base, body, fc, hr, cl) = (c.base.clone(), c.body.clone(), c.face.clone(), c.hair.clone(), c.colors.clone());
        let hidden = c.hidden.clone();
        let makeup = c.makeup;
        let extras = c.extras.clone();
        let look = c.look;
        let clay = c.clay;
        // only the hair and outfit in use stay loaded (each donor is a whole character with its pictures)
        let mut want: Vec<PathBuf> = c.hair.strip_prefix("file:").map(PathBuf::from).into_iter().collect();
        want.extend(outfit_parts(&c.outfit).into_iter().map(|(_, p)| p));
        want.extend(held_parts(&c.held).map(|(p, _)| p));
        want.extend((!c.beast.is_empty()).then(|| PathBuf::from(&c.beast)));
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
        let outfit: Vec<(String, Arc<ModelFile>)> = outfit_parts(&c.outfit).into_iter().filter_map(|(k, p)| c.donors.get(&p).cloned().map(|m| (k, m))).collect();
        let held: Option<(Arc<ModelFile>, glam::Vec3)> = held_parts(&c.held).and_then(|(p, g)| c.donors.get(&p).cloned().map(|m| (m, g)));
        let beast: Option<Arc<ModelFile>> = c.donors.get(Path::new(&c.beast)).cloned();
        let old = c.built.as_ref().map(|b| b.gpu.0.clone()).unwrap_or_default();
        let mut pictures = std::mem::take(&mut c.pictures);
        if let Some(jobs) = world.resource_mut::<RendererJobs>() {
            jobs.0.push(Box::new(move |w: &mut World, r: &mut Renderer| {
                let built = build(r, base, &body, &fc, &hr, &cl, &makeup, &extras, &hidden, donor.as_deref(), &outfit, held, beast.as_deref(), look, clay, &mut pictures);
                for m in old {
                    r.remove_mesh(m);
                }
                if std::env::var_os("HEARTH_CREATOR_MEM").is_some() {
                    let rss = std::fs::read_to_string("/proc/self/status").unwrap_or_default().lines().find(|l| l.starts_with("VmRSS")).unwrap_or("").to_string();
                    eprintln!("creator rebuilt: {} | {rss}", r.holding());
                }
                if let Some(c) = w.resource_mut::<Creator>() {
                    c.built = Some(built);
                    c.pictures = pictures;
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
    // alive: breathing, a slow sway, and the turntable's turn made inside her (round her hips), so turning swings
    // her hair, clothes and body; the springs move every frame
    let bounce = world.resource::<Creator>().map(|c| c.bounce).unwrap_or(0.0);
    let still = world.resource::<Creator>().is_some_and(|c| c.still);
    if let Some(b) = world.resource_mut::<Creator>().and_then(|c| c.built.as_mut()) {
        if let Some(live) = b.live.as_mut() {
            live.time += dt;
            let t = live.time;
            // a soft, changing breeze from the front left
            let gust = 0.6 + 0.4 * (t * 0.7).sin() * (t * 1.9 + 1.0).sin();
            live.springs.set_wind(Vec3::new(0.35 * (t * 0.4).sin(), 0.05, -0.6) * gust * 0.18);
            let mut l = live.pose.clone();
            if let Some(n) = live.chest {
                l[n] *= Quat::from_rotation_x(0.022 * (t * 1.5).sin());
            }
            if let Some(n) = live.spine {
                l[n] *= Quat::from_rotation_z(0.012 * (t * 0.55).sin());
            }
            if let Some(n) = live.hips {
                l[n] = Quat::from_rotation_y(spin) * l[n];
            }
            live.stir(&mut l, 0.0, 0.0);
            crate::vrm::apply_constraints(&live.file, &live.rest, &mut l, live.moved);
            if still || live.last_spin.is_none_or(|last| (spin - last).abs() > 0.25) {
                live.springs = crate::vrm::Springs::new(&live.file, &l);
                for _ in 0..45 {
                    live.springs.step_moved(&live.file, &mut l.clone(), live.moved, 1.0 / 30.0);
                }
            }
            live.last_spin = Some(spin);
            // bouncing on her toes: two hops, then she stands and everything settles
            let moved = live.moved.map(|(n, at)| (n, at + Vec3::Y * bounce * if t % 2.222 < 1.111 { (t * std::f32::consts::PI * 1.8).sin().abs() } else { 0.0 }));
            let bones_now = live.springs.step_moved(&live.file, &mut l, moved, dt);
            if std::env::var_os("HEARTH_JIGGLE_DEBUG").is_some() {
                let angle = |name: &str| live.file.nodes.iter().position(|n| n.name == name).map(|n| (l[n].angle_between(live.pose[n])).to_degrees()).unwrap_or(-1.0);
                eprintln!("jiggle t={t:.2} bust {:.1} rear {:.1} hair {:.1}", angle("J_Sec_L_Bust1"), angle("J_Sec_L_Butt"), angle("J_Sec_Hair1_01"));
            }
            for (part, &s) in b.parts.iter_mut().zip(&live.skins) {
                part.2 = crate::vrm::bones(&live.file, s, &bones_now);
            }
            for (part, &n) in b.still.iter_mut().zip(&live.still_nodes) {
                part.2 = bones_now[n];
            }
        }
    }
    // the turntable: she turns herself (above); VRMs stand facing along their own +z, which upright puts along +x
    // here: a quarter turn faces the camera
    let turn = Mat4::from_rotation_z(std::f32::consts::FRAC_PI_2);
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
    // her middle sits in the middle of the space right of the panel (a third of the way from the centre to the
    // right edge, on a 16:9 screen); the close-up eases in from the whole body
    let centred = world.resource::<Creator>().map(|c| c.centred).unwrap_or(false);
    let (fx, nx) = if centred { (0.0, 0.0) } else { (-0.56, -0.19) };
    // a portrait (Hearth Forge's pictures, taller than wide) stands closer, so she fills it
    let (far_eye, far_target) = if centred { (Vec3::new(0.0, -3.05, 0.95), Vec3::new(0.0, 0.0, 0.86)) } else { (Vec3::new(fx, -3.7, 1.0), Vec3::new(fx, 0.0, 0.84)) };
    let (near_eye, near_target) = (Vec3::new(nx, -1.25, 1.45), Vec3::new(nx, 0.0, 1.42));
    // (a tall build: stand back and look higher, so the top of her hair stays in the picture)
    let head = world.resource::<Creator>().and_then(|c| c.built.as_ref()).map_or(HEAD_AT, |b| b.head);
    let tall = (head / HEAD_AT).max(1.0);
    let (far_eye, far_target) = (far_eye * Vec3::new(1.0, tall, tall), far_target * Vec3::new(1.0, 1.0, tall));
    let (near_eye, near_target) = (near_eye + Vec3::Z * (head - HEAD_AT), near_target + Vec3::Z * (head - HEAD_AT));
    let t = zoom * zoom * (3.0 - 2.0 * zoom);
    let (eye, target) = (far_eye.lerp(near_eye, t), far_target.lerp(near_target, t));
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

/// An outfit Hearth Forge made (a pack's `outfits/<name>.json`): its outfit spec (pieces from several outfits), its
/// cloth colours ("top=#111111,bottom=…") and extras ("stripes"). None for a file that isn't one.
pub fn outfit_recipe(p: &Path) -> Option<(String, String, String)> {
    if !p.extension().is_some_and(|x| x.eq_ignore_ascii_case("json")) {
        return None;
    }
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok()?;
    let get = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let outfit = get("outfit");
    // a recipe names its pieces by file; one that names none isn't an outfit
    (!outfit_parts(&outfit).is_empty()).then(|| (outfit, get("colors"), get("extras")))
}

/// An outfit's files: `file:A` (one whole outfit), or pieces from several, `file:A|top=file:B|feet=file:C` (the
/// first gives every piece the others don't): [("all", A), ("top", B), ("feet", C)].
pub fn outfit_parts(spec: &str) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    for (i, part) in spec.split('|').map(str::trim).filter(|p| !p.is_empty()).enumerate() {
        let (piece, file) = match part.split_once('=') {
            Some((k, v)) if i > 0 && !k.contains(':') => (k.trim().to_ascii_lowercase(), v.trim()),
            _ => ("all".to_string(), part),
        };
        if let Some(p) = file.strip_prefix("file:") {
            out.push((piece, PathBuf::from(p)));
        }
    }
    out
}

/// The base with every choice applied, put on the graphics card and stood in a relaxed pose.
#[allow(clippy::too_many_arguments)]
impl Creator {
    /// The fit check (Hearth Forge's Clothing): where her outfit's cloth goes inside her body, as JSON
    /// {"cloth": points, "inside": points, "where": [[part, points]...]}.
    pub fn fit_report(&self) -> Result<serde_json::Value, String> {
        let donor = match self.hair.strip_prefix("file:") {
            Some(p) => Some(hearth_assets::load(Path::new(p)).map_err(|e| format!("{p}: {e}"))?),
            None => None,
        };
        let mut outfits = Vec::new();
        for (k, p) in outfit_parts(&self.outfit) {
            outfits.push((k, Arc::new(hearth_assets::load(&p).map_err(|e| format!("{}: {e}", p.display()))?)));
        }
        let file = assemble(self.base.clone(), &self.body, &self.face, &self.hair, &self.colors, &self.makeup, &self.extras, donor.as_ref(), &outfits, None, self.beast_parts()?.as_ref());
        let (cloth, inside, by) = hearth_charmaker::held::fit(&file);
        Ok(serde_json::json!({"cloth": cloth, "inside": inside, "where": by}))
    }

    fn beast_parts(&self) -> Result<Option<ModelFile>, String> {
        if self.beast.is_empty() {
            return Ok(None);
        }
        hearth_assets::load(Path::new(&self.beast)).map(Some).map_err(|e| format!("{}: {e}", self.beast))
    }

    /// Whether the base is a woman's body.
    pub fn woman(&self) -> bool {
        self.base.nodes.iter().any(|n| n.name.contains("Bust1"))
    }

    /// Becomes this race (its parts' file; None: human): its own head or horns, its build and its skin. Everything can
    /// still be changed after.
    pub fn become_race(&mut self, parts: Option<&Path>) {
        self.beast = parts.map(|p| p.display().to_string()).unwrap_or_default();
        match parts.and_then(crate::bestiary::kin::race) {
            Some(r) => {
                self.body = shape::Body::from_spec(if self.woman() { r.woman } else { r.man });
                let col = |c: u32| (c != 0).then(|| [16, 8, 0].map(|s| ((c >> s) & 255) as f32 / 255.0));
                (self.colors.skin, self.colors.hair, self.colors.eyes, self.colors.brows) = (col(r.skin), col(r.hair), col(r.eyes), None);
            }
            None => {
                self.body = shape::Body::default();
                (self.colors.skin, self.colors.hair, self.colors.eyes, self.colors.brows) = (None, None, None, None);
            }
        }
        self.dirty = true;
    }

    /// The character as made now, written out as a .vrm (VRM 1.0): Hearth Forge's "Save as… .vrm". Its hair and
    /// outfit parts are loaded from their files.
    pub fn export(&self, out: &Path) -> Result<(), String> {
        let donor = match self.hair.strip_prefix("file:") {
            Some(p) => Some(hearth_assets::load(Path::new(p)).map_err(|e| format!("{p}: {e}"))?),
            None => None,
        };
        let mut outfits = Vec::new();
        for (k, p) in outfit_parts(&self.outfit) {
            let m = hearth_assets::load(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            outfits.push((k, Arc::new(m)));
        }
        let held = match held_parts(&self.held) {
            Some((p, g)) => Some((hearth_assets::load(&p).map_err(|e| format!("{}: {e}", p.display()))?, g)),
            None => None,
        };
        let file = assemble(self.base.clone(), &self.body, &self.face, &self.hair, &self.colors, &self.makeup, &self.extras, donor.as_ref(), &outfits, held.as_ref().map(|(m, g)| (m, *g)), self.beast_parts()?.as_ref());
        let name = if self.name.trim().is_empty() { "Character".to_string() } else { self.name.clone() };
        let bytes = hearth_assets::vrm_write::to_vrm(&file, &name)?;
        let part = out.with_extension("vrm.part");
        std::fs::write(&part, bytes).map_err(|e| e.to_string())?;
        std::fs::rename(&part, out).map_err(|e| e.to_string())
    }
}

/// The character as a model file: the base with every choice applied (face, outfit or its pieces, hair, colours,
/// makeup, extras, the body's swing, skin under clothes hidden, the body reshaped). `build` puts this on the
/// graphics card; `export` writes it out as a .vrm.
pub fn assemble(base: ModelFile, body: &shape::Body, fc: &face::Face, hr: &str, cl: &colors::Colors, makeup: &hearth_charmaker::makeup::Makeup, extras: &hearth_charmaker::extras::Extras, donor: Option<&ModelFile>, outfits: &[(String, Arc<ModelFile>)], held: Option<(&ModelFile, glam::Vec3)>, beast: Option<&ModelFile>) -> ModelFile {
    let mut file = base;
    face::apply(&mut file, fc);
    if outfits.len() > 1 {
        // an outfit of pieces from several (Hearth Forge's Clothing): if it can't be put on, she keeps her own
        let before = file.clone();
        let pieces: Vec<(&str, &ModelFile)> = outfits.iter().map(|(k, m)| (k.as_str(), m.as_ref())).collect();
        if let Err(e) = hearth_charmaker::outfits::transplant_pieces(&mut file, &pieces) {
            eprintln!("creator: outfit pieces: {e}");
            file = before;
        }
    } else if let Some(o) = outfits.first().map(|(_, m)| m.as_ref()) {
        // a whole outfit for a whole outfit: if it can't be put on, she keeps her own
        let before = file.clone();
        let done = if hearth_charmaker::outfits::is_vroid_outfit(o) {
            hearth_charmaker::outfits::transplant(&mut file, o)
        } else {
            // another maker's character: everything but its body, face and hair is the costume (its cat ears too)
            let keep = |mesh: &str, mat: &str| {
                let (m, t) = (mesh.to_ascii_lowercase(), mat.to_ascii_lowercase());
                let body = ["porcelain", "eye", "makeup", "smile", "body", "falling silk", "face"].iter().any(|w| m.contains(w));
                let ears = m.contains("ear") && !m.contains("eye");
                (ears || !body) && (ears || !(t.contains("skin") || t.contains("paint") || t.contains("hair")))
            };
            hearth_charmaker::outfits::transplant_costume(&mut file, o, &keep)
        };
        if let Err(e) = done {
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
    // (a race has ears or horns of its own: an outfit's cat and rabbit ears stay off)
    if beast.is_some() {
        hearth_charmaker::beast::lose_costume_ears(&mut file);
    }
    // (a race's own head, horns, tail: before the colours, so they keep their own)
    let own_head = beast.is_some_and(|b| hearth_charmaker::beast::attach(&mut file, b).unwrap_or_else(|e| {
        eprintln!("creator: race: {e}");
        false
    }));
    colors::apply(&mut file, cl);
    hearth_charmaker::makeup::apply(&mut file, makeup);
    hearth_charmaker::extras::apply(&mut file, extras);
    hearth_charmaker::jiggle::add(&mut file, body.bust_soft, body.butt_soft);
    // (anatomy painted into the skin while the body is whole and in the base's own shape: the painting is then the same
    // whatever the sliders and clothes, and only made once)
    hearth_charmaker::refine::paint_anatomy(&mut file, 2048, 1.0);
    hearth_charmaker::outfits::hide_covered_skin(&mut file);
    if let Some((item, grip)) = held {
        hearth_charmaker::held::hold(&mut file, item, grip);
    }
    if let Some(b) = beast.filter(|_| own_head) {
        let bones = hearth_charmaker::beast::bare_bones(b);
        hearth_charmaker::beast::behead(&mut file, bones);
        if bones {
            hearth_charmaker::beast::tuck_in(&mut file);
        }
    }
    shape::reshape(&file, body)
}

/// A held item's file and grip from `file:<path>@x,y,z` (Creator::held).
pub fn held_parts(spec: &str) -> Option<(PathBuf, glam::Vec3)> {
    let rest = spec.strip_prefix("file:")?;
    let (path, grip) = rest.rsplit_once('@').unwrap_or((rest, "0,0,0"));
    let g: Vec<f32> = grip.split(',').filter_map(|x| x.trim().parse().ok()).collect();
    Some((PathBuf::from(path), glam::Vec3::new(g.first().copied().unwrap_or(0.0), g.get(1).copied().unwrap_or(0.0), g.get(2).copied().unwrap_or(0.0))))
}

fn build(r: &mut Renderer, base: ModelFile, body: &shape::Body, fc: &face::Face, hr: &str, cl: &colors::Colors, makeup: &hearth_charmaker::makeup::Makeup, extras: &hearth_charmaker::extras::Extras, hidden: &std::collections::BTreeSet<String>, donor: Option<&ModelFile>, outfits: &[(String, Arc<ModelFile>)], held: Option<(Arc<ModelFile>, glam::Vec3)>, beast: Option<&ModelFile>, look: Look, clay: bool, pictures: &mut crate::models::KeptPictures) -> Built {
    let mut file = assemble(base, body, fc, hr, cl, makeup, extras, donor, outfits, held.as_ref().map(|(m, g)| (m.as_ref(), *g)), beast);
    hearth_charmaker::outfits::tuck_feet(&mut file, &|name| !hidden.contains(name));
    // finer than the base: limbs and clothes rounded
    hearth_charmaker::refine::round_out(&mut file, 2);
    if clay {
        claymate(&mut file);
    }
    stand(r, file, hidden, look, pictures)
}

/// A finished character's model onto the graphics card, standing, ready to be moved and drawn.
fn stand(r: &mut Renderer, file: ModelFile, hidden: &std::collections::BTreeSet<String>, look: Look, pictures: &mut crate::models::KeptPictures) -> Built {
    let (up, _notes, unused) = crate::models::upload_close(r, file, pictures);
    for t in unused {
        r.remove_texture(t);
    }
    stood(r, up, hidden, look)
}

fn stood(r: &mut Renderer, up: crate::models::Uploaded, hidden: &std::collections::BTreeSet<String>, look: Look) -> Built {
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
    // the hair freer than VRoid makes it (it swings further and keeps swinging)
    springs.loosen_hair(0.45, 0.55);
    if !springs.is_empty() {
        for _ in 0..90 {
            world = springs.step_moved(file, &mut locals.clone(), moved, 1.0 / 30.0);
        }
    }
    let flat = up.flat_parts();
    let mut skins = Vec::new();
    let mut small = Vec::new();
    let mut simpler = Vec::new();
    let mut names = Vec::new();
    let mut still_nodes = Vec::new();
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
        let name = file.meshes[k].parts[pi].1.and_then(|x| file.materials.get(x)).map(|x| x.name.to_ascii_lowercase()).unwrap_or_default();
        let is = |w: &str| name.contains(w);
        let face_part = is("skin") || is("face") || is("eye") || is("brow") || is("mouth") || is("lash");
        let look_here = match look {
            Look::Mix if face_part => Look::Anime,
            other => other,
        };
        match look_here {
            Look::Mix => {
                mat.shade = None;
                if is("hair") {
                    mat.kind = MaterialKind::Hair;
                    mat.roughness = 0.32;
                    mat.metallic = 0.0;
                } else {
                    mat.kind = MaterialKind::Enhanced;
                    mat.roughness = 0.55;
                    mat.clear_coat = 0.08;
                }
            }
            Look::Anime => {
                mat.kind = MaterialKind::Toon;
                mat.roughness = mat.roughness.max(0.35);
                mat.metallic = 0.0;
                // anime hair's shine band
                mat.clear_coat = if is("hair") { 1.0 } else { 0.0 };
                // Genshin-style painted shadows: warm and rosy on skin, deeper on hair, cool on clothes
                mat.shade = Some(if is("skin") || is("face") && !is("eye") {
                    [1.0, 0.76, 0.74]
                } else if is("hair") {
                    [0.66, 0.56, 0.66]
                } else if is("eye") || is("brow") || is("mouth") {
                    [0.85, 0.82, 0.9]
                } else {
                    [0.7, 0.68, 0.8]
                });
                if is("skin") {
                    mat.through = 1.0;
                    mat.shade = Some([0.90, 0.70, 0.70]);
                }
                // (lashes, brows and eyes lie a hair off the face: their shadows ran down the cheeks in streaks)
                mat.no_shadow |= face_part && !is("body");
            }
            Look::Realistic => {
                mat.ink = false;
                mat.shade = None;
                if is("skin") {
                    mat.kind = MaterialKind::Skin;
                    mat.roughness = 0.48;
                    mat.metallic = 0.0;
                    mat.scatter = [0.95, 0.32, 0.22];
                } else if is("hair") {
                    mat.kind = MaterialKind::Hair;
                    mat.roughness = 0.38;
                    mat.metallic = 0.0;
                } else if is("iris") || is("eyewhite") || is("highlight") {
                    mat.kind = MaterialKind::Eye;
                    mat.roughness = 0.1;
                    mat.clear_coat = 0.8;
                } else {
                    mat.kind = MaterialKind::Enhanced;
                    mat.roughness = 0.62;
                    mat.clear_coat = 0.05;
                }
            }
        }
        // anime face shading on the face's skin
        if look != Look::Realistic && name.contains("face") && name.contains("skin") {
            let mut verts = file.meshes[k].shaped(pi, &[]);
            crate::vrm::face_normals(&mut verts, Vec3::Z);
            let _ = r.update_mesh(m.mesh, &verts);
        }
        match file.nodes[node].skin {
            Some(s) => {
                skins.push(s);
                simpler.push(up.simpler(k, pi).to_vec());
                small.push(["lash", "brow", "eyeline", "highlight", "mouth"].iter().any(|w| name.contains(w)));
                names.push(name.clone());
                parts.push((m.mesh, mat, crate::vrm::bones(file, s, &world)));
            }
            None => {
                still_nodes.push(node);
                still.push((m.mesh, mat, world[node]));
            }
        }
    }
    let bone = |name: &str| file.humanoid.iter().find(|(b, _)| b == name).map(|(_, n)| *n);
    let wings: Vec<(usize, f32)> = [("J_Wing_L", 1.0f32), ("J_Wing_R", -1.0)].iter().filter_map(|(n, s)| file.nodes.iter().position(|x| x.name == *n).map(|i| (i, *s))).collect();
    let tail = file.nodes.iter().position(|x| x.name == "J_Tail");
    let head = up.file.humanoid.iter().find(|(b, _)| b == "head").map(|&(_, n)| crate::vrm::world_matrices(&up.file, &rest)[n].w_axis.y).unwrap_or(HEAD_AT);
    let (hips, chest, spine) = (bone("hips"), bone("upperChest").or(bone("chest")), bone("spine"));
    let gpu = up.gpu_ids();
    // (only the bones and springs are needed from here: the pictures and shapes are on the graphics card)
    let mut light = up.file;
    light.images.clear();
    light.meshes.clear();
    let live = Live { wings, tail, hips, chest, spine, file: light, rest, pose: locals, moved, springs, skins, still_nodes, time: 0.0, last_spin: None };
    Built { parts, names, small, simpler, still, upright, gpu, live: Some(live), head }
}

/// Which of a person's colours each kind of part is worn in, by its material's name in small letters (VRoid's names):
/// skin, hair, eyes, the main cloth, the second, the bottoms', the shoes'.
pub mod slot {
    pub const SKIN: u8 = 0;
    pub const HAIR: u8 = 1;
    pub const EYES: u8 = 2;
    pub const CLOTH: u8 = 3;
    pub const SECOND: u8 = 4;
    pub const BOTTOM: u8 = 5;
    pub const SHOES: u8 = 6;
    pub const HORNS: u8 = 7;
}

pub fn slot_of(name: &str) -> Option<(u8, hearth_render::DyeHow)> {
    use hearth_render::DyeHow::*;
    let is = |w: &str| name.contains(w);
    Some(if is("iris") {
        (slot::EYES, Tint)
    } else if is("eyewhite") || is("highlight") || is("eyeline") || is("lash") || is("mouth") {
        return None;
    } else if is("horn") {
        (slot::HORNS, Tint)
    } else if is("hair") || is("brow") || is("extra_ear") || is("tail") && !is("tailcoat") {
        (slot::HAIR, Tint)
    } else if is("skin") {
        (slot::SKIN, Ratio)
    } else if is("shoe") {
        (slot::SHOES, Cloth)
    } else if is("bottom") {
        (slot::BOTTOM, Cloth)
    } else if is("tops") || is("onepiece") || is("dress") {
        // (an outfit's cloths by number: a coat and what's under it in two colours)
        let n = name.split("cloth_").nth(1).and_then(|t| t.get(..2)).and_then(|t| t.parse::<u32>().ok()).unwrap_or(1);
        (if is("onepiece") == (n % 2 == 1) { slot::CLOTH } else { slot::SECOND }, Cloth)
    } else {
        return None;
    })
}

/// How each of a model's materials (by name, small letters) takes a person's colours: its own colour now, and whose.
pub fn dyes_of(file: &ModelFile) -> std::collections::HashMap<String, hearth_render::Dye> {
    let mut seen: std::collections::HashMap<(usize, u8), [f32; 3]> = Default::default();
    let mut out = std::collections::HashMap::new();
    for m in &file.materials {
        let name = m.name.to_ascii_lowercase();
        let (Some((slot, how)), Some(t)) = (slot_of(&name), m.texture) else { continue };
        let Some(img) = file.images.get(t) else { continue };
        let from = *seen.entry((t, how as u8)).or_insert_with(|| own_color(img, how));
        out.insert(name, hearth_render::Dye { how, from, to: hearth_render::DyeTo::Person(slot) });
    }
    out
}

/// How much of a cloth's colour stays when it's dyed: white linen, gold thread, leather (as shader.wgsl `dyed`).
pub fn cloth_keeps(c: [f32; 3]) -> f32 {
    let smooth = |a: f32, b: f32, x: f32| {
        let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let l = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    let (hi, lo) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
    let sat = (hi - lo) / hi.max(1e-3);
    let white = smooth(0.42, 0.62, l) * (1.0 - smooth(0.25, 0.45, sat));
    let g = c[1] / c[0].max(1e-3);
    let gold = if c[2] <= c[1] { smooth(0.5, 0.65, sat) * smooth(0.28, 0.36, g) * (1.0 - smooth(0.8, 0.88, g)) * smooth(0.05, 0.12, l) } else { 0.0 };
    white.max(gold)
}

/// A picture's own colour (linear): skin's in the light, cloth's without what stays undyed.
fn own_color(img: &hearth_assets::Image, how: hearth_render::DyeHow) -> [f32; 3] {
    let lin = |v: u8| (v as f32 / 255.0).powf(2.2);
    let mut px: Vec<([f32; 3], f32)> = img.rgba.chunks_exact(4).step_by(7).filter(|p| p[3] > 128).map(|p| ([lin(p[0]), lin(p[1]), lin(p[2])], 1.0)).collect();
    match how {
        hearth_render::DyeHow::Ratio => {
            px.sort_by(|a, b| (a.0[0] + a.0[1] * 3.0).total_cmp(&(b.0[0] + b.0[1] * 3.0)));
            px.drain(..px.len() * 2 / 3);
        }
        hearth_render::DyeHow::Cloth => px.iter_mut().for_each(|(c, w)| *w = 1.0 - cloth_keeps(*c)),
        _ => {}
    }
    let whole: f32 = px.iter().map(|p| p.1).sum::<f32>();
    if whole < 1.0 {
        return [0.5; 3];
    }
    [0, 1, 2].map(|k| px.iter().map(|(c, w)| c[k] * w).sum::<f32>() / whole)
}

/// The faces of people made from one base: every person's own, from one model's.
pub struct Faces {
    file: ModelFile,
    /// (mesh, part) of each face part, and its material's name in small letters.
    parts: Vec<(usize, usize, String)>,
}

impl Faces {
    pub fn new(file: &ModelFile) -> Faces {
        let mut f = file.clone();
        f.images.clear();
        let name = |m: Option<usize>| m.and_then(|m| f.materials.get(m)).map(|m| m.name.to_ascii_lowercase()).unwrap_or_default();
        let mut parts = Vec::new();
        for (k, m) in f.meshes.iter().enumerate() {
            for (p, (_, mat)) in m.parts.iter().enumerate() {
                let n = name(*mat);
                if is_face(&n) {
                    parts.push((k, p, n));
                }
            }
        }
        for (k, m) in f.meshes.iter_mut().enumerate() {
            m.morphs.iter_mut().for_each(Vec::clear);
            if !parts.iter().any(|q| q.0 == k) {
                m.parts.clear();
                m.morphs.clear();
            }
        }
        Faces { file: f, parts }
    }

    /// Each face part's corners with this face, by its material's name.
    pub fn shape(&self, f: &face::Face) -> Vec<(&str, Vec<hearth_render::Vertex>)> {
        let mut file = self.file.clone();
        face::apply(&mut file, f);
        self.parts
            .iter()
            .map(|(k, p, name)| {
                let mut v = std::mem::take(&mut file.meshes[*k].parts[*p].0.vertices);
                if name.contains("skin") {
                    crate::vrm::face_normals(&mut v, Vec3::Z);
                }
                (name.as_str(), v)
            })
            .collect()
    }

    /// The meshes of a face, to be shaped (`shape`) with `Renderer::update_mesh`.
    pub fn meshes(&self, r: &mut Renderer) -> Result<Vec<(String, MeshId)>, String> {
        self.parts.iter().map(|(k, p, name)| Ok((name.clone(), r.add_mesh(&self.file.meshes[*k].parts[*p].0)?))).collect()
    }
}

/// Whether a part (by its material's name in small letters) is one of the face's.
pub fn is_face(name: &str) -> bool {
    !name.contains("hair") && ["face", "eye", "brow", "mouth", "iris", "lash", "highlight"].iter().any(|w| name.contains(w))
}

/// A look worn by a crowd (`Hero::for_crowds`).
pub struct CrowdLook {
    /// Clip 0 stands, clip 1 walks (the same rows in each): one for each skeleton its parts use.
    pub moves: Vec<hearth_render::BakedFrames>,
    /// Which of the character's skins each is for.
    pub skins: Vec<usize>,
    pub parts: Vec<CrowdPart>,
    pub upright: Mat4,
    /// The walk's speed (metres a second) and how far one loop goes.
    pub walk: f32,
    pub length: f32,
}

pub struct CrowdPart {
    pub mesh: MeshId,
    /// Simpler versions, finest first.
    pub simpler: Vec<MeshId>,
    pub material: Material,
    /// Too small to see from across a room.
    pub small: bool,
    /// Which of `CrowdLook::moves` bends it.
    pub moves: usize,
    /// Its material's name, in small letters.
    pub name: String,
}

/// A character from the creator out in the game: dressed and drawn as the creator draws her, standing, walking or
/// running, her hair, clothes and body swinging as she goes.
/// Riding: how far into the saddle (0 to 1: mounting), how far the back under her tips forward (radians), and how much
/// her hands are on the reins (0: they do what they were doing).
#[derive(Clone, Copy, Debug, Default)]
pub struct Astride {
    pub on: f32,
    pub lean: f32,
    pub reins: f32,
    /// Sat on a bench instead, one hand on a tiller to her left.
    pub bench: bool,
}

pub struct Hero {
    built: Built,
    strides: crate::stride::Strides,
    /// How far through the walk's loop (0 to 1), and how much of the pose is the walk (0 standing).
    phase: f32,
    going: f32,
    /// How much of the walk is a run.
    running: f32,
    settled: bool,
    /// Her moves from animation files (`learn`), how far the blade reaches past her hand (metres; 0: nothing held), and where her hand was drawn.
    pub acting: Option<crate::moves::Acting>,
    /// On something's back.
    pub riding: Option<Astride>,
    blade: f32,
    hand: Option<(usize, Vec3, Mat4)>,
    /// Where her hips were drawn (in the model), once she's moved.
    hips_at: Option<Vec3>,
    /// And her chest.
    chest_at: Option<Vec3>,
    /// And her head, with how it's turned from rest.
    head_at: Option<(Vec3, Quat)>,
    /// She has an animal's body from the hips down: she fights sitting up, not crouched over legs she hasn't got.
    pub sits_up: bool,
    /// How much they shamble (0 to 1): bent over, head to one side, arms reaching, as the dead walk.
    pub shambles: f32,
    /// What they fight with from far off, how much they're aiming it (0 to 1), and how far drawn it is (0 to 1).
    pub shoots: Option<Shoots>,
    pub aims: f32,
    pub drawn: f32,
    /// Too thick at the shoulder to fold an arm behind the head: its blows come from the side.
    pub bulky: bool,
    /// How much she holds her left hand up before her, as with a torch (0 to 1), and where that hand was drawn.
    pub carries: f32,
    /// Wind on her hair and clothes on top of the usual breeze: (from her right to her left, up, ahead), as she faces.
    pub breeze: Vec3,
    left: Option<(usize, Vec3, Mat4)>,
    /// Her left elbow as it was drawn.
    elbow: Option<Mat4>,
}

/// Fighting from far off: a bow held in the right hand and drawn with the left, or a staff raised to cast.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shoots {
    Bow,
    Staff,
}

/// Turns the bone `n` of a pose so that `along` (in its own rest, model space) points `to`; how much: `k`.
fn point(file: &ModelFile, l: &mut [Quat], n: usize, child: usize, to: Vec3, k: f32) {
    let w = crate::vrm::world_matrices(file, l);
    let (rot, now) = (w[n].to_scale_rotation_translation().1, (w[child].w_axis - w[n].w_axis).truncate().normalize_or_zero());
    if now == Vec3::ZERO {
        return;
    }
    let turn = Quat::IDENTITY.slerp(Quat::from_rotation_arc(now, to.normalize()), k);
    // (world = parent * local: the parent's own turning, out of the bone's)
    let parent = rot * l[n].inverse();
    l[n] = (parent.inverse() * turn * rot).normalize();
}

/// Keeps thick arms out from the head: no higher than two thirds of the way up, and never across the body behind it.
fn keep_arms_out(file: &ModelFile, rest: &[Quat], l: &mut [Quat]) {
    let bone = |n: &str| file.humanoid.iter().find(|(b, _)| b == n).map(|(_, i)| *i);
    let r = crate::vrm::world_matrices(file, rest);
    let Some(ahead) = bone("leftHand").map(|i| if r[i].w_axis.x < 0.0 { -1.0 } else { 1.0 }) else { return };
    for side in ["left", "right"] {
        let (Some(a), Some(f)) = (bone(&format!("{side}UpperArm")), bone(&format!("{side}LowerArm"))) else { continue };
        let w = crate::vrm::world_matrices(file, l);
        let d = (w[f].w_axis - w[a].w_axis).truncate().normalize_or_zero();
        let out = (r[f].w_axis.x - r[a].w_axis.x).signum();
        // (up, out from the body, and ahead of it)
        let (up, aside, on) = (d.y, d.x * out, d.z * ahead);
        let raised = ((up + 0.1) / 0.5).clamp(0.0, 1.0);
        let to = Vec3::new(aside.max(-0.15 + 0.55 * raised), up.min(0.55), on.max(-0.45));
        let to = Vec3::new(to.x * out, to.y, to.z * ahead).normalize_or(d);
        if to.dot(d) < 0.9999 {
            point(file, l, a, f, to, 1.0);
        }
        // (an arm turned round its own length wrings the shoulder like a towel: most of that turn is left to the elbow)
        let w = crate::vrm::world_matrices(file, l);
        let turn = |m: &Mat4| m.to_scale_rotation_translation().1;
        let (now, fore) = (turn(&w[a]), turn(&w[f]));
        let parent = now * l[a].inverse();
        let body = parent * (turn(&r[a]) * rest[a].inverse()).inverse();
        let (was, is) = ((r[f].w_axis - r[a].w_axis).truncate().normalize_or_zero(), (w[f].w_axis - w[a].w_axis).truncate().normalize_or_zero());
        let plain = Quat::from_rotation_arc(body * was, is) * body * turn(&r[a]);
        let new = plain.slerp(now, 0.3);
        l[a] = (parent.inverse() * new).normalize();
        l[f] = (new.inverse() * fore).normalize();
    }
}

/// The left hand held up before her with a light in it.
fn carry(file: &ModelFile, rest: &[Quat], l: &mut [Quat], k: f32, t: f32) {
    let bone = |n: &str| file.humanoid.iter().find(|(b, _)| b == n).map(|(_, i)| *i);
    let (Some(a), Some(f), Some(h)) = (bone("leftUpperArm"), bone("leftLowerArm"), bone("leftHand")) else { return };
    let left = if crate::vrm::world_matrices(file, rest)[h].w_axis.x < 0.0 { -1.0 } else { 1.0 };
    let v = |side: f32, up: f32, on: f32| Vec3::new(side * left, up, on * left);
    point(file, l, a, f, v(0.62, -0.62 + 0.02 * (t * 1.7).sin(), 0.48), k);
    point(file, l, f, h, v(0.22, 0.72, 0.66), k);
}

/// The pose of somebody aiming, laid over what they're doing otherwise.
fn aim(file: &ModelFile, rest: &[Quat], l: &mut [Quat], how: Shoots, k: f32, drawn: f32) {
    let bone = |n: &str| file.humanoid.iter().find(|(b, _)| b == n).map(|(_, i)| *i);
    let (Some(ra), Some(rf), Some(rh), Some(la), Some(lf), Some(lh)) = (bone("rightUpperArm"), bone("rightLowerArm"), bone("rightHand"), bone("leftUpperArm"), bone("leftLowerArm"), bone("leftHand")) else { return };
    let r = crate::vrm::world_matrices(file, rest);
    // (which way they face, and which side their left arm is)
    let left = if r[lh].w_axis.x < 0.0 { -1.0 } else { 1.0 };
    let ahead = left;
    let v = |side: f32, up: f32, on: f32| Vec3::new(side * left, up, on * ahead);
    let turn = |l: &mut [Quat], n: Option<usize>, a: f32| if let Some(n) = n { l[n] = Quat::from_rotation_y(a * k * left * ahead) * l[n] };
    if how == Shoots::Bow {
        // side on: the bow arm's shoulder to the front, the head back round to look along the arrow
        turn(l, bone("chest").or(bone("spine")), 0.75);
        point(file, l, ra, rf, v(-0.10, 0.02, 1.0), k);
        point(file, l, rf, rh, v(0.02, 0.03, 1.0), k);
        point(file, l, la, lf, v(0.35, -0.12, 0.9).lerp(v(0.95, 0.12, -0.35), drawn), k);
        point(file, l, lf, lh, v(-0.45, 0.15, 0.85).lerp(v(-0.80, 0.05, 0.62), drawn), k);
    } else {
        turn(l, bone("chest").or(bone("spine")), 0.30 * drawn);
        point(file, l, ra, rf, v(-0.45, -0.75, 0.45).lerp(v(-0.12, 0.30, 0.95), drawn), k);
        point(file, l, rf, rh, v(-0.05, 0.05, 1.0).lerp(v(0.0, 0.40, 0.9), drawn), k);
        point(file, l, la, lf, v(0.40, -0.85, 0.2).lerp(v(0.55, -0.25, 0.75), drawn), k * drawn);
        point(file, l, lf, lh, v(0.0, 0.1, 1.0), k * drawn);
    }
    // the face to whom they're shooting at
    if let Some(h) = bone("head") {
        let w = crate::vrm::world_matrices(file, l);
        let parent = w[h].to_scale_rotation_translation().1 * l[h].inverse();
        let want = (parent.inverse() * r[h].to_scale_rotation_translation().1).normalize();
        l[h] = l[h].slerp(want, 0.85 * k);
    }
    // what's held stands upright: its top (ahead of the hand at rest) up, the arm's own way ahead
    let out = Vec3::new(r[rh].w_axis.x.signum(), 0.0, 0.0);
    let from = glam::Mat3::from_cols(out, Vec3::Z * ahead, out.cross(Vec3::Z * ahead));
    let (fore, up) = (v(0.0, 0.0, 1.0), Vec3::Y);
    let to = glam::Mat3::from_cols(fore, up, fore.cross(up));
    let want = Quat::from_mat3(&(to * from.transpose())) * r[rh].to_scale_rotation_translation().1;
    let w = crate::vrm::world_matrices(file, l);
    let parent = w[rh].to_scale_rotation_translation().1 * l[rh].inverse();
    l[rh] = l[rh].slerp((parent.inverse() * want).normalize(), k);
}

impl Hero {
    /// `c`'s paths are read as they are (`file:/…/hair.vrm`, `file:/…/outfit.vrm`).
    pub fn new(r: &mut Renderer, c: &Character) -> Result<Hero, String> {
        let mut h = Hero::from_model(r, Hero::dressed(c, true)?, c)?;
        if let Some((p, grip)) = held_parts(&c.held) {
            let item = hearth_assets::load(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            let top = item.meshes.iter().flat_map(|m| &m.parts).flat_map(|(d, _)| &d.vertices).map(|v| v.pos[1]).fold(0.0, f32::max);
            h.blade = top - grip.y;
        }
        Ok(h)
    }

    /// The character made and dressed, before anything goes on the graphics card (so many can be made at once, on
    /// threads). `fine`: limbs and clothes rounded for close up; without, a person in a crowd.
    pub fn dressed(c: &Character, fine: bool) -> Result<ModelFile, String> {
        let read = |p: &Path| hearth_assets::load(p).map_err(|e| format!("{}: {e}", p.display()));
        let base = read(Path::new(&c.base))?;
        // (`front:`, `back:`: only the fringe, or only what's behind)
        if let Some((front, p)) = c.hair.strip_prefix("front:").map(|p| (true, p)).or_else(|| c.hair.strip_prefix("back:").map(|p| (false, p))) {
            let mut donor = read(Path::new(p))?;
            hearth_charmaker::hair_parts::half(&mut donor, front);
            return Ok(assemble(base, &shape::Body::from_spec(&c.body), &face::Face::default(), &c.hair, &colors::Colors::default(), &Default::default(), &Default::default(), Some(&donor), &[], None, None));
        }
        let donor = match c.hair.strip_prefix("mix:").and_then(|p| p.split_once('|')) {
            // one's fringe with another's hair behind
            Some((front, back)) => Some(hearth_charmaker::hair_parts::mix(read(Path::new(front))?, read(Path::new(back))?)?),
            None => c.hair.strip_prefix("file:").map(|p| read(Path::new(p))).transpose()?,
        };
        let mut outfits = Vec::new();
        for (piece, p) in outfit_parts(&c.outfit) {
            outfits.push((piece, Arc::new(read(&p)?)));
        }
        let held = held_parts(&c.held).map(|(p, grip)| read(&p).map(|m| (m, grip))).transpose()?;
        let beast = (!c.beast.is_empty()).then(|| read(Path::new(&c.beast))).transpose()?;
        let mut file = assemble(base, &shape::Body::from_spec(&c.body), &face::Face::from_spec(&c.face), &c.hair, &colors::Colors::from_spec(&c.colors), &hearth_charmaker::makeup::Makeup::from_spec(&c.makeup), &hearth_charmaker::extras::Extras::from_spec(&c.extras), donor.as_ref(), &outfits, held.as_ref().map(|(m, g)| (m, *g)), beast.as_ref());
        hearth_charmaker::outfits::tuck_feet(&mut file, &|name| !c.hidden.contains(&name.to_string()));
        hearth_charmaker::refine::round_out(&mut file, if fine { 2 } else { 0 });
        Ok(file)
    }

    /// The character with the whole cut wardrobe on instead of an outfit (`hearth_charmaker::garments`: every garment a
    /// part of its own, `names` or all of them), for people who each wear some of it. `c.outfit`: `skin:<file>|<file>`,
    /// characters on the same body with the skin this one's own clothes hid.
    pub fn with_wardrobe(c: &Character, man: bool, names: &[&str]) -> Result<ModelFile, String> {
        let read = |p: &Path| hearth_assets::load(p).map_err(|e| format!("{}: {e}", p.display()));
        let mut file = read(Path::new(&c.base))?;
        if let Some(h) = c.hair.strip_prefix("file:") {
            hearth_charmaker::hair_parts::transplant(&mut file, &read(Path::new(h))?)?;
        }
        for p in c.outfit.strip_prefix("skin:").into_iter().flat_map(|l| l.split('|')) {
            let donor = read(Path::new(p))?;
            hearth_charmaker::garments::whole_skin(&mut file, &donor);
            hearth_charmaker::garments::skin_picture(&mut file, &donor);
        }
        hearth_charmaker::extras::apply(&mut file, &hearth_charmaker::extras::Extras::from_spec(&c.extras));
        let (own_head, bones, helm) = if c.beast.is_empty() { (false, false, 1.0) } else {
            let parts = read(Path::new(&c.beast))?;
            (hearth_charmaker::beast::attach(&mut file, &parts).map_err(|e| format!("{}: {e}", c.beast))?, hearth_charmaker::beast::bare_bones(&parts), hearth_charmaker::beast::helmet(&parts))
        };
        let mut file = shape::reshape(&file, &shape::Body::from_spec(&c.body));
        // (a monster with a whole body of its own may wear nothing of ours: what it has on is part of it)
        // (no names at all means the whole wardrobe: with it all on at once a beetle knight was a heap of hats)
        let nothing = names.is_empty() && bones;
        if hearth_charmaker::garments::put_on(&mut file, man, if nothing { &["nothing"] } else { names }).is_empty() && !nothing {
            return Err("no clothes could be cut for this body".into());
        }
        if helm != 1.0 {
            let on_head = |n: &str| n.strip_prefix("cut_").and_then(|r| hearth_charmaker::garments::item(r.split('_').next().unwrap_or(""))).is_some_and(|i| i.slot == hearth_charmaker::garments::Slot::Head);
            hearth_charmaker::beast::roomier_hats(&mut file, helm, &on_head);
        }
        if own_head {
            hearth_charmaker::beast::behead(&mut file, bones);
        }
        if bones {
            hearth_charmaker::beast::tuck_in(&mut file);
        }
        Ok(file)
    }

    /// The turn that stands her up and faces her -y, where the crowd's copies are placed.
    pub fn upright(&self) -> Mat4 {
        self.built.upright
    }

    /// Where her hips' middle is just now, standing as `upright` stands her (metres).
    /// The turn about her hips that would set her back upright.
    pub fn unbow(&self) -> Quat {
        let (Some(a), Some(b)) = (self.hips_at, self.chest_at) else { return Quat::IDENTITY };
        let back = self.built.upright.transform_vector3(b - a).normalize_or(Vec3::Z);
        Quat::from_rotation_arc(back, Vec3::Z)
    }

    pub fn hips(&self) -> Vec3 {
        if let Some(at) = self.hips_at {
            return self.built.upright.transform_point3(at);
        }
        let Some(live) = self.built.live.as_ref() else { return Vec3::Z };
        let Some((_, n)) = live.file.humanoid.iter().find(|(b, _)| b == "hips") else { return Vec3::Z };
        self.built.upright.transform_point3(crate::vrm::world_matrices_moved(&live.file, &live.pose, live.moved)[*n].w_axis.truncate())
    }

    /// How tall a finished character stands (metres), to the top of its head bone and a head over it.
    pub fn stands(file: &ModelFile) -> f32 {
        let world = hearth_charmaker::hair_parts::rest_world(file);
        let at = |b: &str| file.humanoid.iter().find(|(n, _)| n == b).map(|(_, n)| world[*n].w_axis.y);
        at("head").map_or(1.7, |h| h + (h - at("neck").unwrap_or(h - 0.1)).max(0.08) * 1.9)
    }

    pub fn from_model(r: &mut Renderer, file: ModelFile, c: &Character) -> Result<Hero, String> {
        let built = stand(r, file, &c.hidden.iter().cloned().collect(), Look::Anime, &mut Default::default());
        Hero::of(built)
    }

    /// For a wardrobe many people share: pictures the same as another's are used again (`shared`), and every part that
    /// can be worn in another colour is ready to be dyed one of a person's own (`dyes_of`).
    pub fn for_wardrobe(r: &mut Renderer, file: ModelFile, shared: &mut crate::models::KeptPictures) -> Result<Hero, String> {
        let dyes = dyes_of(&file);
        let mut mine = shared.clone();
        let (up, _notes, _others) = crate::models::upload_close(r, file, &mut mine);
        shared.extend(mine);
        let mut built = stood(r, up, &Default::default(), Look::Anime);
        for ((_, material, _), name) in built.parts.iter_mut().zip(&built.names) {
            material.dye = dyes.get(name).copied();
        }
        Hero::of(built)
    }

    /// Her parts in someone's own colours, size and face: `size` across and up (1 as made), `wear` which parts to draw
    /// (by their materials' names in small letters) and in what mesh, if another than her own.
    pub fn parts_worn(&self, at: Vec3, yaw: f32, far: f32, size: [f32; 2], colors: &[[f32; 3]; hearth_render::crowd::COLORS], wear: &dyn Fn(usize, &str) -> Option<MeshId>) -> Vec<SkinnedObject> {
        let place = Mat4::from_translation(at) * Mat4::from_rotation_z(yaw + std::f32::consts::FRAC_PI_2) * Mat4::from_scale(Vec3::new(size[0], size[0], size[1])) * self.built.upright;
        let mut out = Vec::new();
        for (k, (_, material, bones)) in self.built.parts.iter().enumerate() {
            if far >= 14.0 && self.built.small[k] {
                continue;
            }
            let Some(mesh) = wear(k, &self.built.names[k]) else { continue };
            let mut material = *material;
            if let Some(hearth_render::Dye { to, .. }) = material.dye.as_mut() {
                if let hearth_render::DyeTo::Person(slot) = *to {
                    *to = hearth_render::DyeTo::Color(colors[slot as usize]);
                }
            }
            out.push(SkinnedObject { object: hearth_render::Object { mesh, transform: place, material }, bones: bones.clone() });
        }
        out
    }

    /// Each bending part's mesh and material name (small letters).
    pub fn part_names(&self) -> impl Iterator<Item = (MeshId, &str)> {
        self.built.parts.iter().zip(&self.built.names).map(|((m, _, _), n)| (*m, n.as_str()))
    }

    fn of(built: Built) -> Result<Hero, String> {
        let live = built.live.as_ref().ok_or("the character has no bones")?;
        let strides = crate::stride::Strides::new(&live.file, &live.rest)?;
        let world = crate::vrm::world_matrices(&live.file, &live.rest);
        let hand = live.file.humanoid.iter().find(|(b, _)| b == "rightHand").map(|&(_, n)| (n, world[n].w_axis.truncate(), Mat4::IDENTITY));
        let left = live.file.humanoid.iter().find(|(b, _)| b == "leftHand").map(|&(_, n)| (n, world[n].w_axis.truncate(), Mat4::IDENTITY));
        Ok(Hero { built, strides, phase: 0.0, going: 0.0, running: 0.0, settled: false, acting: None, riding: None, blade: 0.0, hand, hips_at: None, chest_at: None, head_at: None, sits_up: false, shambles: 0.0, shoots: None, aims: 0.0, drawn: 0.0, bulky: false, carries: 0.0, breeze: Vec3::ZERO, left, elbow: None })
    }

    /// Someone else who looks the same, moving on their own (one more person in a crowd: nothing new on the
    /// graphics card). `begin`: how far into the breathing and the walk's loop they start (0 to 1).
    pub fn twin(&self, begin: f32) -> Result<Hero, String> {
        let live = self.built.live.as_ref().ok_or("the character has no bones")?;
        let file = live.file.clone();
        let copy = Live { springs: crate::vrm::Springs::new(&live.file, &live.pose), rest: live.rest.clone(), pose: live.pose.clone(), moved: live.moved, skins: live.skins.clone(), still_nodes: live.still_nodes.clone(), hips: live.hips, chest: live.chest, spine: live.spine, wings: live.wings.clone(), tail: live.tail, time: begin * 40.0, last_spin: None, file };
        let mut h = Hero::of(Built { parts: self.built.parts.clone(), names: self.built.names.clone(), small: self.built.small.clone(), simpler: self.built.simpler.clone(), still: self.built.still.clone(), upright: self.built.upright, gpu: Default::default(), live: Some(copy), head: self.built.head })?;
        h.phase = begin;
        h.acting = self.acting.as_ref().map(|a| crate::moves::Acting::sharing(a.moves()));
        h.blade = self.blade;
        h.shambles = self.shambles;
        h.shoots = self.shoots;
        h.bulky = self.bulky;
        Ok(h)
    }

    /// The same with only some of her parts (`keep`, by number): what one person wears out of a whole wardrobe.
    pub fn twin_wearing(&self, begin: f32, keep: &dyn Fn(usize) -> bool) -> Result<Hero, String> {
        let live = self.built.live.as_ref().ok_or("the character has no bones")?;
        let of = |n: usize| (0..n).filter(|k| keep(*k)).collect::<Vec<_>>();
        let mine = of(self.built.parts.len());
        let file = live.file.clone();
        let copy = Live { springs: crate::vrm::Springs::new(&live.file, &live.pose), rest: live.rest.clone(), pose: live.pose.clone(), moved: live.moved, skins: mine.iter().map(|k| live.skins[*k]).collect(), still_nodes: live.still_nodes.clone(), hips: live.hips, chest: live.chest, spine: live.spine, wings: live.wings.clone(), tail: live.tail, time: begin * 40.0, last_spin: None, file };
        let b = &self.built;
        let mut h = Hero::of(Built { parts: mine.iter().map(|k| b.parts[*k].clone()).collect(), names: mine.iter().map(|k| b.names[*k].clone()).collect(), small: mine.iter().map(|k| b.small[*k]).collect(), simpler: mine.iter().map(|k| b.simpler[*k].clone()).collect(), still: b.still.clone(), upright: b.upright, gpu: Default::default(), live: Some(copy), head: b.head })?;
        h.phase = begin;
        Ok(h)
    }

    /// This look as a crowd wears it: its walk and its way of standing recorded bone by bone, so the graphics card can
    /// play them on any number of people by itself.
    pub fn for_crowds(&self) -> Result<CrowdLook, String> {
        let mut h = self.twin(0.0)?;
        let skins = h.built.live.as_ref().map(|l| l.skins.clone()).ok_or("the character has no bones")?;
        let (walk, _) = h.speeds();
        let length = h.strides.length(false);
        let mut different = skins.clone();
        different.sort_unstable();
        different.dedup();
        let one = |s: usize| skins.iter().position(|x| *x == s).unwrap_or(0);
        let record = |h: &mut Hero, frames: usize, dt: f32, speed: f32| -> Vec<Vec<Vec<Mat4>>> {
            let mut out = vec![Vec::with_capacity(frames); different.len()];
            for _ in 0..frames {
                for (o, s) in out.iter_mut().zip(&different) {
                    o.push(h.built.parts[one(*s)].2.clone());
                }
                h.step(dt, speed, 0.0);
            }
            out
        };
        // standing: a whole breath
        let fps = hearth_render::crowd::BAKE_FPS;
        for _ in 0..60 {
            h.step(1.0 / 30.0, 0.0, 0.0);
        }
        let breath = (std::f32::consts::TAU / 1.5 * fps).round() as usize;
        let still = record(&mut h, breath, 1.0 / fps, 0.0);
        // walking: a whole loop, after a few to get the hair and clothes swinging
        let steps = (length / walk * fps).round().max(2.0) as usize;
        let dt = length / walk / steps as f32;
        h.phase = 0.0;
        for _ in 0..steps * 4 {
            h.step(dt, walk, 0.0);
        }
        let going = record(&mut h, steps, dt, walk);
        let mut moves = Vec::new();
        for ((s, a), b) in different.iter().zip(still).zip(going) {
            let mut f = hearth_render::BakedFrames::new(a[0].len());
            f.push_clip("stand", a)?;
            f.push_clip("walk", b)?;
            moves.push((*s, f));
        }
        let parts = h
            .built
            .parts
            .iter()
            .enumerate()
            .map(|(i, (mesh, material, _))| CrowdPart { mesh: *mesh, simpler: h.built.simpler[i].clone(), material: *material, small: h.built.small[i], moves: different.iter().position(|s| *s == skins[i]).unwrap_or(0), name: h.built.names[i].clone() })
            .collect();
        Ok(CrowdLook { skins: moves.iter().map(|m| m.0).collect(), moves: moves.into_iter().map(|(_, f)| f).collect(), parts, upright: self.built.upright, walk, length })
    }

    /// Takes over from a crowd's copy: `phase` through the walk's loop, walking or standing.
    pub fn take_over(&mut self, phase: f32, walking: bool) {
        self.phase = phase;
        self.going = if walking { 1.0 } else { 0.0 };
        self.running = 0.0;
        self.settled = false;
    }

    /// How far through the walk's loop (0 to 1).
    pub fn phase(&self) -> f32 {
        self.phase
    }

    /// How fast she goes at an easy walk, and at a run (metres a second).
    /// How high her hips are as she stands (metres).
    pub fn hips_high(&self) -> f32 {
        self.built.live.as_ref().and_then(|l| l.hips.map(|h| self.built.upright.transform_point3(crate::vrm::world_matrices(&l.file, &l.rest)[h].w_axis.truncate()).z)).unwrap_or(0.9)
    }

    pub fn speeds(&self) -> (f32, f32) {
        self.acting.as_ref().map(|a| a.speeds()).unwrap_or((self.strides.speed(false), self.strides.speed(true)))
    }

    /// Moves her on by `dt` seconds, going ahead at `speed` (metres a second) and turning at `turn` (radians a
    /// second, + left): her steps match the ground she covers.
    pub fn step(&mut self, dt: f32, speed: f32, turn: f32) {
        let Some(live) = self.built.live.as_mut() else { return };
        live.time += dt;
        let t = live.time;
        let (walk, run) = (self.strides.speed(false), self.strides.speed(true));
        let ease = |now: f32, want: f32, rate: f32| now + (want - now) * (1.0 - (-rate * dt).exp());
        self.running = ease(self.running, ((speed - walk * 1.35) / (run - walk * 1.35)).clamp(0.0, 1.0), 7.0);
        self.going = ease(self.going, (speed / (walk * 0.5)).clamp(0.0, 1.0), 9.0);
        let length = self.strides.length(false) * (1.0 - self.running) + self.strides.length(true) * self.running;
        self.phase = (self.phase + speed * dt / length.max(0.1)).rem_euclid(1.0);
        // standing: breathing and a slow sway
        let mut l = live.pose.clone();
        if let Some(n) = live.chest {
            l[n] *= Quat::from_rotation_x(0.022 * (t * 1.5).sin());
        }
        if let Some(n) = live.spine {
            l[n] *= Quat::from_rotation_z(0.012 * (t * 0.55).sin());
        }
        let mut moved = live.moved;
        // (the standing pose was recorded facing a quarter turn from the way the walk goes)
        let quarter = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        if let Some(n) = live.hips {
            l[n] = quarter * l[n];
        }
        moved = moved.map(|(n, at)| (n, quarter * at));
        if self.going > 0.002 {
            let (mut w, at) = self.strides.pose(&live.file, &live.rest, false, self.phase);
            let mut place = at.1;
            if self.running > 0.002 {
                let (r, to) = self.strides.pose(&live.file, &live.rest, true, self.phase);
                for (a, b) in w.iter_mut().zip(&r) {
                    *a = a.slerp(*b, self.running);
                }
                place = place.lerp(to.1, self.running);
            }
            crate::retarget::relax_hands(&live.file, &live.rest, &mut w);
            for (a, b) in l.iter_mut().zip(&w) {
                *a = a.slerp(*b, self.going);
            }
            let from = moved.map(|m| m.1).unwrap_or(place);
            moved = Some((at.0, from.lerp(place, self.going)));
        }
        if let Some(a) = &mut self.acting {
            let (pose, at) = a.step(dt, if self.riding.is_some() { 0.0 } else { speed });
            // (what the moves don't have, hair and skirts, keeps its own)
            let stood = std::mem::replace(&mut l, pose);
            moved = Some((a.hips(), at));
            if self.sits_up {
                for (bone, how) in [("hips", 0.85), ("spine", 0.6), ("chest", 0.6), ("upperChest", 0.5), ("neck", 0.6), ("head", 0.6)] {
                    if let Some((_, n)) = live.file.humanoid.iter().find(|(b, _)| b == bone) {
                        l[*n] = l[*n].slerp(stood[*n], how);
                    }
                }
            }
        }
        if let Some(a) = self.riding {
            let mut up = l.clone();
            if a.bench { crate::steed::sit(&live.file, &live.rest, &mut up, a.lean) } else { crate::steed::seat(&live.file, &live.rest, &mut up, a.lean, a.reins) }
            l.iter_mut().zip(&up).for_each(|(x, y)| *x = x.slerp(*y, a.on));
            if let (Some(h), Some((_, at))) = (live.hips, &mut moved) {
                *at = at.lerp(crate::vrm::world_matrices(&live.file, &live.rest)[h].w_axis.truncate(), a.on);
            }
        }
        if self.shambles > 0.0 {
            let k = self.shambles;
            let bone = |n: &str| live.file.humanoid.iter().find(|(b, _)| b == n).map(|(_, i)| *i);
            // (which way it faces: its left arm is on +x when that's +z)
            let ahead = bone("leftHand").map_or(1.0, |i| if crate::vrm::world_matrices(&live.file, &live.rest)[i].w_axis.x < 0.0 { -1.0 } else { 1.0 });
            let (slow, sway) = ((t * 1.1).sin(), (t * 0.63 + 1.7).sin());
            for (n, over, side) in [("spine", 0.24, 0.05 * sway), ("chest", 0.16, 0.04 * sway), ("neck", -0.06, 0.12), ("head", 0.04, 0.26 + 0.08 * slow)] {
                if let Some(i) = bone(n) {
                    l[i] = Quat::from_rotation_x(over * k * ahead) * Quat::from_rotation_z(side * k) * l[i];
                }
            }
            for (n, up) in [("leftUpperArm", 0.95 + 0.10 * slow), ("rightUpperArm", 0.42 + 0.08 * sway)] {
                if let Some(i) = bone(n) {
                    l[i] = Quat::from_rotation_x(-up * k * ahead) * l[i];
                }
            }
        }
        if self.bulky {
            keep_arms_out(&live.file, &live.rest, &mut l);
        }
        if let Some(how) = self.shoots.filter(|_| self.aims > 0.01) {
            aim(&live.file, &live.rest, &mut l, how, self.aims, self.drawn);
        }
        if self.carries > 0.01 {
            carry(&live.file, &live.rest, &mut l, self.carries, t);
        }
        live.stir(&mut l, speed, turn);
        // leaning into a turn
        if let Some(n) = live.hips {
            l[n] = Quat::from_rotation_z((turn * speed * 0.02).clamp(-0.14, 0.14)) * l[n];
        }
        crate::vrm::apply_constraints(&live.file, &live.rest, &mut l, moved);
        // the air she moves through, and a breeze
        let gust = 0.6 + 0.4 * (t * 0.7).sin() * (t * 1.9 + 1.0).sin();
        live.springs.set_wind(Vec3::new(0.35 * (t * 0.4).sin() - turn * 0.08, 0.02, -0.5 * gust - speed * 0.35) * 0.18 + self.breeze * (0.75 + 0.25 * (t * 3.1).sin() + 0.18 * (t * 7.7 + 1.3).sin()));
        if !self.settled {
            self.settled = true;
            for _ in 0..60 {
                live.springs.step_moved(&live.file, &mut l.clone(), moved, 1.0 / 30.0);
            }
        }
        let now = live.springs.step_moved(&live.file, &mut l, moved, dt);
        self.chest_at = live.chest.map(|n| now[n].w_axis.truncate());
        self.head_at = live.file.humanoid.iter().find(|(b, _)| b == "head").map(|(_, n)| (now[*n].w_axis.truncate(), (now[*n] * crate::vrm::world_matrices(&live.file, &live.rest)[*n].inverse()).to_scale_rotation_translation().1));
        self.hips_at = live.hips.map(|n| now[n].w_axis.truncate());
        self.elbow = live.file.humanoid.iter().find(|(b, _)| b == "leftLowerArm").map(|(_, n)| now[*n]);
        if let Some((n, _, to)) = &mut self.left {
            *to = now[*n];
        }
        if let Some((n, _, to)) = &mut self.hand {
            *to = now[*n] * crate::vrm::world_matrices(&live.file, &live.rest)[*n].inverse();
        }
        // (parts bending on the same bones: worked out once)
        let mut had: Vec<(usize, usize)> = Vec::new();
        for k in 0..self.built.parts.len() {
            let s = live.skins[k];
            if let Some((_, from)) = had.iter().find(|h| h.0 == s).copied() {
                let (a, b) = self.built.parts.split_at_mut(k);
                b[0].2.clone_from(&a[from].2);
            } else {
                self.built.parts[k].2 = crate::vrm::bones(&live.file, s, &now);
                had.push((s, k));
            }
        }
        for (part, &n) in self.built.still.iter_mut().zip(&live.still_nodes) {
            part.2 = now[n];
        }
    }

    /// Learns to move from these animation files (`moves`): from then on every pose is theirs.
    pub fn learn(&mut self, files: &[impl AsRef<Path>]) -> Result<(), String> {
        let live = self.built.live.as_ref().ok_or("the character has no bones")?;
        let palm = self.hand.map(|h| h.1).unwrap_or(Vec3::ZERO);
        let moves = crate::moves::Moves::load(files, &live.file, &live.rest, palm + Vec3::Z * self.blade.max(0.6))?;
        self.acting = Some(crate::moves::Acting::new(moves));
        Ok(())
    }

    /// The same moves worked out for a model that isn't on the graphics card yet (on any thread).
    pub fn moves_for(file: &ModelFile, files: &[impl AsRef<Path>]) -> Result<crate::moves::Moves, String> {
        let rest: Vec<Quat> = file.nodes.iter().map(|n| n.rotation).collect();
        let hand = file.humanoid.iter().find(|(b, _)| b == "rightHand").map(|(_, n)| crate::vrm::world_matrices(file, &rest)[*n].w_axis.truncate()).unwrap_or(Vec3::ZERO);
        crate::moves::Moves::load(files, file, &rest, hand + Vec3::Z * 0.75)
    }

    /// The blade she holds, from near the guard to its point, as she stands at `at` facing `yaw`.
    pub fn blade(&self, at: Vec3, yaw: f32) -> Option<(Vec3, Vec3)> {
        let (_, palm, to) = self.hand.filter(|_| self.blade > 0.1)?;
        let m = Mat4::from_translation(at) * Mat4::from_rotation_z(yaw + std::f32::consts::FRAC_PI_2) * self.built.upright * to;
        Some((m.transform_point3(palm + Vec3::Z * self.blade * 0.3), m.transform_point3(palm + Vec3::Z * self.blade)))
    }

    /// Where her left hand is, standing there.
    pub fn left_hand(&self, at: Vec3, yaw: f32) -> Option<Vec3> {
        let to = self.left?.2;
        Some((Mat4::from_translation(at) * Mat4::from_rotation_z(yaw + std::f32::consts::FRAC_PI_2) * self.built.upright).transform_point3(to.w_axis.truncate()))
    }

    /// From the model's space to the world's, standing there.
    pub fn standing(&self, at: Vec3, yaw: f32) -> Mat4 {
        Mat4::from_translation(at) * Mat4::from_rotation_z(yaw + std::f32::consts::FRAC_PI_2) * self.built.upright
    }

    /// Her right hand at rest and as it is now (in the model).
    pub fn right_hand(&self) -> Option<(Mat4, Mat4)> {
        let (n, _, to) = self.hand?;
        let live = self.built.live.as_ref()?;
        let rest = crate::vrm::world_matrices(&live.file, &live.rest)[n];
        Some((rest, to * rest))
    }

    /// Her left elbow and wrist at rest, and the elbow as it is now.
    pub fn left_forearm(&self) -> Option<(Mat4, Mat4, Mat4)> {
        let live = self.built.live.as_ref()?;
        let bone = |b: &str| live.file.humanoid.iter().find(|(n, _)| n == b).map(|(_, n)| *n);
        let rest = crate::vrm::world_matrices(&live.file, &live.rest);
        Some((rest[bone("leftLowerArm")?], rest[bone("leftHand")?], self.elbow?))
    }

    /// How far a blade held now reaches past her hand (metres).
    pub fn reaches(&mut self, blade: f32) { self.blade = blade }

    pub fn each_part(&mut self, mut change: impl FnMut(&str, &mut Material)) {
        for ((_, m, _), n) in self.built.parts.iter_mut().zip(&self.built.names) { change(n, m) }
    }

    /// Off the graphics card.
    pub fn leave(self, r: &mut Renderer) {
        for m in &self.built.gpu.0 { r.remove_mesh(*m) }
        for t in &self.built.gpu.1 { r.remove_texture(*t) }
    }

    /// Where the middle of her face is, standing there, and which way it looks.
    pub fn face(&self, at: Vec3, yaw: f32) -> Option<(Vec3, Vec3)> {
        let (head, turned) = self.head_at?;
        let live = self.built.live.as_ref()?;
        let left = live.file.humanoid.iter().find(|(b, _)| b == "leftHand").map(|(_, n)| crate::vrm::world_matrices(&live.file, &live.rest)[*n].w_axis.x).unwrap_or(1.0);
        let m = Mat4::from_translation(at) * Mat4::from_rotation_z(yaw + std::f32::consts::FRAC_PI_2) * self.built.upright;
        let ahead = m.transform_vector3(turned * Vec3::new(0.0, 0.0, if left < 0.0 { -1.0 } else { 1.0 })).normalize_or(Vec3::X);
        Some((m.transform_point3(head + turned * Vec3::Y * 0.075), ahead))
    }

    /// Her parts to draw, standing at `at` (her feet) and facing `yaw` (radians; 0 along +x).
    pub fn parts(&self, at: Vec3, yaw: f32) -> (Vec<SkinnedObject>, Vec<hearth_render::Object>) {
        self.parts_from(at, yaw, 0.0)
    }

    /// The same as seen from `far` metres: past 14 the parts too small to see are left out.
    pub fn parts_from(&self, at: Vec3, yaw: f32, far: f32) -> (Vec<SkinnedObject>, Vec<hearth_render::Object>) {
        // (stood upright she faces -y: a quarter turn puts her along +x)
        let place = Mat4::from_translation(at) * Mat4::from_rotation_z(yaw + std::f32::consts::FRAC_PI_2) * self.built.upright;
        (
            self.built.parts.iter().zip(&self.built.small).filter(|(_, small)| far < 14.0 || !**small).map(|((mesh, material, bones), _)| SkinnedObject { object: hearth_render::Object { mesh: *mesh, transform: place, material: *material }, bones: bones.clone() }).collect(),
            self.built.still.iter().map(|(mesh, material, to)| hearth_render::Object { mesh: *mesh, transform: place * *to, material: *material }).collect(),
        )
    }
}

/// The creator's screen: tabs of sliders and choices on the left, the turntable's buttons along the bottom.
#[path = "creator_look.rs"]
mod look;
pub use look::{layer, picture_path, redo_step, undo_step};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_character_saves_and_loads_the_same() {
        let body = shape::Body { height: 1.05, bust: 1.1, ..shape::Body::default() };
        let f = face::Face { ear_point: 1.0, ..face::Face::default() };
        let c = Character { name: "Ayla".into(), base: "molly.vrm".into(), body: body.to_spec(), face: f.to_spec(), hair: "bob".into(), colors: colors::Colors::preset("silver").to_spec(), outfit: String::new(), makeup: String::new(), extras: String::new(), hidden: Vec::new(), held: String::new(), ..Default::default() };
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
        let c = Character { name: "Ayla".into(), base: "molly.vrm".into(), body: "height=1.050".into(), face: "ear_point=1.000".into(), hair: "bob".into(), colors: "silver".into(), outfit: String::new(), makeup: String::new(), extras: String::new(), hidden: vec!["Shoes".into()], held: String::new(), ..Default::default() };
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
    fn outfit_pieces_are_read_from_the_outfit() {
        assert_eq!(outfit_parts("file:a.vrm"), vec![("all".to_string(), PathBuf::from("a.vrm"))]);
        assert_eq!(
            outfit_parts("file:a.vrm|top=file:b.vrm|Feet=file:c.vrm"),
            vec![("all".to_string(), PathBuf::from("a.vrm")), ("top".to_string(), PathBuf::from("b.vrm")), ("feet".to_string(), PathBuf::from("c.vrm"))]
        );
        assert!(outfit_parts("").is_empty());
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

/// Clay: every material a plain light grey with no pictures (its shape alone), keeping what's see-through cut out.
pub fn claymate(file: &mut ModelFile) {
    for m in &mut file.materials {
        let a = m.color[3];
        m.color = [0.62, 0.6, 0.58, a];
        m.texture = None;
        m.emissive = [0.0; 3];
        m.emissive_map = None;
        m.metallic = 0.0;
        m.roughness = 0.8;
        if let Some(t) = m.toon.as_mut() {
            t.shade = [0.42, 0.4, 0.4];
        }
    }
}
