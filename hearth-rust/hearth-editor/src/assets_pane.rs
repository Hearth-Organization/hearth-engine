//! Assets (HearthAssetBrowser), as approved: the project's files by folder (All assets, each folder with its
//! materials, textures, models, sounds and prefabs, Recently changed, Problems), found by search or kind (All,
//! Materials, Textures, Models, Sounds, Prefabs), as tiles or a list; the chosen one's picture, where it is, what uses
//! it, whether it's processed, its textures or size and when it changed, what uses it; Open in material editor (or
//! the right thing for its kind) and Show in level. Import and New asset at the top.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::files::{self, Kind};
use crate::look;
use crate::Editor;

/// The kinds the approved pills show, in order (None: All).
pub const PILLS: [(Option<Kind>, &str); 6] = [(None, "All"), (Some(Kind::Material), "Materials"), (Some(Kind::Picture), "Textures"), (Some(Kind::Model), "Models"), (Some(Kind::Sound), "Sounds"), (Some(Kind::Prefab), "Prefabs")];

/// A week: what counts as recently changed.
const RECENT: Duration = Duration::from_secs(7 * 24 * 3600);

/// One file the game uses.
#[derive(Clone, Debug)]
pub struct Asset {
    pub file: files::File,
    pub modified: Option<SystemTime>,
    /// Why it isn't usable (the Asset Processor's error, or a material that can't be read).
    pub problem: Option<String>,
    /// Built by the Asset Processor (None: not looked at yet).
    pub processed: Option<bool>,
}

impl Asset {
    /// Its first folder ("" for the project's own folder).
    pub fn folder(&self) -> &str {
        self.file.name.split_once('/').map(|(f, _)| f).unwrap_or("")
    }

    pub fn stem(&self) -> String {
        let n = self.file.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        for end in [".material.json", ".prefab.json"] {
            if let Some(s) = n.strip_suffix(end) {
                return s.to_string();
            }
        }
        n.rsplit_once('.').map(|(s, _)| s.to_string()).unwrap_or(n)
    }
}

/// Which list is shown on the left.
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    All,
    Folder(String),
    Recent,
    Problems,
}

pub struct AssetsPane {
    pub root: PathBuf,
    pub project: String,
    pub assets: Vec<Asset>,
    /// For each file, the levels, prefabs and materials that name it (indexes into `assets`).
    pub users: HashMap<PathBuf, Vec<usize>>,
    pub place: Place,
    pub kind: Option<Kind>,
    pub search: String,
    pub list: bool,
    pub picked: Option<PathBuf>,
    thumbs: HashMap<PathBuf, Option<egui::TextureHandle>>,
    /// What a picture's size is (read from its header once).
    sizes: HashMap<PathBuf, Option<(u32, u32)>>,
}

/// What the window asked the editor to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Asked {
    Nothing,
    Close,
    Import,
    NewMaterial,
    NewLevel,
    NewPrefab,
    Open(PathBuf, Kind),
    ShowInLevel(PathBuf),
    MaterialFrom(PathBuf),
}

/// The folder `p` is in, with `.` and `..` worked out (without touching the disk).
fn clean(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// Every string in a JSON value.
fn strings<'a>(v: &'a serde_json::Value, out: &mut Vec<&'a str>) {
    match v {
        serde_json::Value::String(s) => out.push(s),
        serde_json::Value::Array(a) => a.iter().for_each(|x| strings(x, out)),
        serde_json::Value::Object(o) => o.values().for_each(|x| strings(x, out)),
        _ => {}
    }
}

/// The files under `root`, with what uses each one, the Asset Processor's results and the materials that can't be
/// read.
pub fn scan(root: &Path) -> (Vec<Asset>, HashMap<PathBuf, Vec<usize>>) {
    let db = hearth_processor::Processor::for_project(root).db;
    let mut assets: Vec<Asset> = files::scan(root)
        .into_iter()
        .map(|f| {
            let modified = std::fs::metadata(&f.path).and_then(|m| m.modified()).ok();
            let record = db.files.get(&f.name);
            let mut problem = record.and_then(|r| r.error.clone());
            if f.kind == Kind::Material && problem.is_none() {
                if let Err(e) = hearth_game::materials::MaterialFile::load(&f.path) {
                    problem = Some(e);
                }
            }
            let processed = record.map(|r| r.error.is_none());
            Asset { file: f, modified, problem, processed }
        })
        .collect();
    assets.sort_by_cached_key(|a| a.file.name.to_lowercase());
    let by_path: HashMap<PathBuf, usize> = assets.iter().enumerate().map(|(k, a)| (clean(&a.file.path), k)).collect();
    let mut users: HashMap<PathBuf, Vec<usize>> = HashMap::new();
    for (k, a) in assets.iter().enumerate() {
        if !matches!(a.file.kind, Kind::Level | Kind::Prefab | Kind::Material) || a.file.bytes > 64 * 1024 * 1024 {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&a.file.path) else { continue };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { continue };
        let mut found = Vec::new();
        strings(&v, &mut found);
        let here = a.file.path.parent().unwrap_or(root);
        let mut named: HashSet<usize> = HashSet::new();
        for s in found {
            if s.len() > 400 || !s.contains('.') {
                continue;
            }
            for p in [here.join(s), root.join(s), PathBuf::from(s)] {
                if let Some(&used) = by_path.get(&clean(&p)) {
                    if used != k {
                        named.insert(used);
                    }
                }
            }
        }
        for used in named {
            users.entry(assets[used].file.path.clone()).or_default().push(k);
        }
    }
    (assets, users)
}

/// "2 days ago", "3 hours ago", "just now".
pub fn ago(t: Option<SystemTime>, now: SystemTime) -> String {
    let Some(t) = t else { return "Not known".into() };
    let s = now.duration_since(t).unwrap_or_default().as_secs();
    let (n, unit) = match s {
        0..60 => return "Just now".into(),
        60..3600 => (s / 60, "minute"),
        3600..86_400 => (s / 3600, "hour"),
        _ => (s / 86_400, "day"),
    };
    format!("{n} {unit}{} ago", if n == 1 { "" } else { "s" })
}

/// "Used in 3 prefabs", "2 levels and 1 prefab", "Nothing yet".
pub fn used_in(assets: &[Asset], users: &[usize]) -> String {
    let mut counts: BTreeMap<u8, (usize, &str, &str)> = BTreeMap::new();
    for &u in users {
        let (order, one, many) = match assets[u].file.kind {
            Kind::Level => (0, "level", "levels"),
            Kind::Prefab => (1, "prefab", "prefabs"),
            _ => (2, "material", "materials"),
        };
        counts.entry(order).or_insert((0, one, many)).0 += 1;
    }
    let parts: Vec<String> = counts.values().map(|(n, one, many)| format!("{n} {}", if *n == 1 { one } else { many })).collect();
    match parts.as_slice() {
        [] => "Nothing yet".into(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

impl AssetsPane {
    pub fn new(folder: &Path) -> AssetsPane {
        let root = crate::hub::project_of(folder).unwrap_or_else(|| folder.to_path_buf());
        let project = std::fs::read_to_string(root.join("project.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
            .and_then(|v| v["project_name"].as_str().map(str::to_string))
            .unwrap_or_else(|| root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "The project".into()));
        let mut p = AssetsPane { root, project, assets: Vec::new(), users: HashMap::new(), place: Place::All, kind: None, search: String::new(), list: false, picked: None, thumbs: HashMap::new(), sizes: HashMap::new() };
        p.rescan();
        p
    }

    pub fn rescan(&mut self) {
        let (assets, users) = scan(&self.root);
        self.assets = assets;
        self.users = users;
        if self.picked.as_ref().is_none_or(|p| !self.assets.iter().any(|a| &a.file.path == p)) {
            self.picked = self.shown().first().map(|a| a.file.path.clone());
        }
        self.thumbs.clear();
    }

    /// The folders on the left, with how many files each has.
    pub fn folders(&self) -> Vec<(String, usize)> {
        let mut out: BTreeMap<String, usize> = BTreeMap::new();
        for a in &self.assets {
            *out.entry(a.folder().to_string()).or_default() += 1;
        }
        out.into_iter().collect()
    }

    fn in_place(&self, a: &Asset, now: SystemTime) -> bool {
        match &self.place {
            Place::All => true,
            Place::Folder(f) => a.folder() == f,
            Place::Recent => a.modified.is_some_and(|m| now.duration_since(m).unwrap_or_default() < RECENT),
            Place::Problems => a.problem.is_some(),
        }
    }

    /// What's shown: in the place on the left, of the kind picked, matching the search.
    pub fn shown(&self) -> Vec<&Asset> {
        let now = SystemTime::now();
        let words: Vec<String> = self.search.split_whitespace().map(str::to_lowercase).collect();
        self.assets.iter().filter(|a| self.in_place(a, now) && self.kind.is_none_or(|k| a.file.kind == k) && words.iter().all(|w| a.file.name.to_lowercase().contains(w))).collect()
    }

    pub fn count(&self, place: &Place, kind: Option<Kind>) -> usize {
        let now = SystemTime::now();
        let p = AssetsPane { place: place.clone(), kind, search: String::new(), ..self.shallow() };
        self.assets.iter().filter(|a| p.in_place(a, now) && kind.is_none_or(|k| a.file.kind == k)).count()
    }

    fn shallow(&self) -> AssetsPane {
        AssetsPane { root: PathBuf::new(), project: String::new(), assets: Vec::new(), users: HashMap::new(), place: Place::All, kind: None, search: String::new(), list: false, picked: None, thumbs: HashMap::new(), sizes: HashMap::new() }
    }

    fn picture_size(&mut self, path: &Path) -> Option<(u32, u32)> {
        *self.sizes.entry(path.to_path_buf()).or_insert_with(|| image::image_dimensions(path).ok())
    }

    /// (textures, the biggest one's size) of a material.
    pub fn textures_of(&mut self, material: &Path) -> (usize, Option<u32>) {
        let Ok(m) = hearth_game::materials::MaterialFile::load(material) else { return (0, None) };
        let here = material.parent().unwrap_or(Path::new(".")).to_path_buf();
        let names: Vec<String> = [m.texture, m.normal_map, m.metal_rough_map, m.emissive_map].into_iter().flatten().collect();
        let biggest = names.iter().filter_map(|n| self.picture_size(&here.join(n))).map(|(w, h)| w.max(h)).max();
        (names.len(), biggest)
    }

    fn thumb(&mut self, ctx: &egui::Context, a: &Asset, budget: &mut usize) -> Option<egui::TextureId> {
        let path = match a.file.kind {
            Kind::Picture => a.file.path.clone(),
            Kind::Material => {
                let m = hearth_game::materials::MaterialFile::load(&a.file.path).ok()?;
                a.file.path.parent()?.join(m.texture?)
            }
            _ => return None,
        };
        if !self.thumbs.contains_key(&a.file.path) {
            if *budget == 0 {
                return None;
            }
            *budget -= 1;
            let t = files::thumbnail(&path, 160).map(|img| ctx.load_texture(a.file.name.clone(), img, egui::TextureOptions::LINEAR));
            self.thumbs.insert(a.file.path.clone(), t);
        }
        self.thumbs.get(&a.file.path).and_then(|t| t.as_ref().map(|t| t.id()))
    }
}

/// A material's colour (sRGB) for its tile, or None.
fn material_colour(path: &Path) -> Option<egui::Color32> {
    let m = hearth_game::materials::MaterialFile::load(path).ok()?;
    let c = |v: f32| (v.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8;
    Some(egui::Color32::from_rgb(c(m.color[0]), c(m.color[1]), c(m.color[2])))
}

fn kind_word(k: Kind) -> &'static str {
    match k {
        Kind::Level => "Level",
        Kind::Prefab => "Prefab",
        Kind::Material => "Material",
        Kind::Model => "Model",
        Kind::Picture => "Texture",
        Kind::Sound => "Sound",
        Kind::Script => "Script",
    }
}

fn kind_icon(k: Kind) -> look::Icon {
    match k {
        Kind::Level => look::Icon::Ground,
        Kind::Prefab => look::Icon::Solid,
        Kind::Material => look::Icon::Sparkle,
        Kind::Model => look::Icon::Shape,
        Kind::Picture => look::Icon::Camera,
        Kind::Sound => look::Icon::Sound,
        Kind::Script => look::Icon::Empty,
    }
}

/// The picture of a file: its thumbnail, a material's colour, or its kind's icon.
fn preview(ui: &egui::Ui, r: egui::Rect, a: &Asset, thumb: Option<egui::TextureId>, round: u8) {
    let p = ui.painter();
    match (thumb, a.file.kind) {
        (Some(id), _) => {
            p.rect_filled(r, egui::CornerRadius::same(round), look::RAISED);
            egui::Image::new(egui::load::SizedTexture::new(id, r.size())).corner_radius(round).paint_at(ui, r);
        }
        (None, Kind::Material) => {
            let c = material_colour(&a.file.path).unwrap_or(look::RAISED);
            p.rect_filled(r, egui::CornerRadius::same(round), c);
        }
        (None, k) => {
            p.rect_filled(r, egui::CornerRadius::same(round), egui::Color32::from_rgb(0x22, 0x1E, 0x1B));
            look::icon(p, r.center(), (r.height() * 0.3).min(40.0), kind_icon(k), look::DIM);
        }
    }
}

fn chip_on(ui: &egui::Ui, at: egui::Pos2, text: &str) {
    let g = ui.painter().layout_no_wrap(text.to_string(), egui::FontId::proportional(10.0), look::TEXT);
    let r = egui::Rect::from_min_size(at, g.size() + egui::vec2(12.0, 5.0));
    ui.painter().rect_filled(r, egui::CornerRadius::same(7), egui::Color32::from_rgba_unmultiplied(0x10, 0x0E, 0x0C, 220));
    ui.painter().galley(r.min + egui::vec2(6.0, 2.5), g, look::TEXT);
}

fn side_row(ui: &mut egui::Ui, text: &str, n: usize, on: bool, indent: f32, colour: egui::Color32) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 30.0), egui::Sense::click());
    if on {
        ui.painter().rect_filled(r, egui::CornerRadius::same(6), look::PICKED);
    } else if resp.hovered() {
        ui.painter().rect_filled(r, egui::CornerRadius::same(6), look::RAISED);
    }
    let c = if on { look::EMBER_TEXT } else { colour };
    ui.painter().text(r.left_center() + egui::vec2(10.0 + indent, 0.0), egui::Align2::LEFT_CENTER, text, egui::FontId::proportional(13.0), c);
    ui.painter().text(r.right_center() - egui::vec2(10.0, 0.0), egui::Align2::RIGHT_CENTER, n.to_string(), egui::FontId::proportional(12.5), if on { look::EMBER_TEXT } else { look::DIM });
    resp
}

fn stat(ui: &mut egui::Ui, w: f32, label: &str, value: &str, colour: egui::Color32) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(w, 48.0), egui::Sense::hover());
    ui.painter().rect_filled(r, egui::CornerRadius::same(8), look::CARD);
    ui.painter().text(r.left_top() + egui::vec2(10.0, 9.0), egui::Align2::LEFT_TOP, label, egui::FontId::proportional(11.0), look::DIM);
    ui.painter().text(r.left_top() + egui::vec2(10.0, 25.0), egui::Align2::LEFT_TOP, value, egui::FontId::new(13.0, egui::FontFamily::Name("Geist Medium".into())), colour);
}

impl AssetsPane {
    /// The window; what it asks for.
    pub fn ui(&mut self, ui: &mut egui::Ui, selected_level_has: &dyn Fn(&Path) -> bool, has_selection: bool) -> Asked {
        let mut asked = Asked::Nothing;
        let now = SystemTime::now();
        // The top: the flame, Assets and the project, search, Import, New asset.
        ui.horizontal(|ui| {
            look::flame_tile(ui, 30.0);
            ui.vertical(|ui| {
                ui.label(egui::RichText::new("Assets").strong().color(look::TEXT));
                ui.label(egui::RichText::new(format!("{} · {} items", self.project, self.assets.len())).small().color(look::DIM));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(look::pill_button("Close")).clicked() {
                    asked = Asked::Close;
                }
                let new = ui.add(look::ember_button("New asset"));
                egui::Popup::menu(&new).show(|ui| {
                    if ui.button("Material").on_hover_text("A new material in materials/, opened in the material editor").clicked() {
                        asked = Asked::NewMaterial;
                    }
                    if ui.button("Level").clicked() {
                        asked = Asked::NewLevel;
                    }
                    if ui.add_enabled(has_selection, egui::Button::new("Prefab from the chosen thing")).on_disabled_hover_text("Choose something in the level first").clicked() {
                        asked = Asked::NewPrefab;
                    }
                });
                if ui.add(look::pill_button("Import")).on_hover_text("Bring in models, pictures and sounds").clicked() {
                    asked = Asked::Import;
                }
                let search = ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Search assets").desired_width(310.0).margin(egui::Margin { left: 30, right: 8, top: 6, bottom: 6 }));
                look::icon(ui.painter(), search.rect.left_center() + egui::vec2(15.0, 0.0), 13.0, look::Icon::Search, look::DIM);
            });
        });
        ui.add_space(10.0);
        let h = ui.available_height().min(ui.ctx().content_rect().height() - 130.0).max(300.0);
        let total_w = ui.available_width();
        let side_w = 232.0;
        let detail_w = 300.0;
        let middle_w = (total_w - side_w - detail_w - 24.0).max(240.0);
        let mut budget = 4;
        ui.horizontal_top(|ui| {
            // Folders.
            look::card().show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(side_w - 26.0);
                    ui.set_min_height(h - 26.0);
                    ui.label(egui::RichText::new("Folders").strong().color(look::TEXT));
                    ui.add_space(6.0);
                    if side_row(ui, "All assets", self.assets.len(), self.place == Place::All, 0.0, look::TEXT).clicked() {
                        self.place = Place::All;
                        self.kind = None;
                    }
                    for (folder, n) in self.folders() {
                        let place = Place::Folder(folder.clone());
                        let on = self.place == place;
                        let name = if folder.is_empty() { "The project's folder".to_string() } else { folder.clone() };
                        if side_row(ui, &name, n, on && self.kind.is_none(), 0.0, look::TEXT).clicked() {
                            self.place = place.clone();
                            self.kind = None;
                        }
                        if on {
                            for (kind, word) in PILLS.iter().skip(1) {
                                let c = self.count(&place, *kind);
                                if side_row(ui, word, c, self.kind == *kind, 14.0, look::SOFT).clicked() {
                                    self.kind = *kind;
                                }
                            }
                        }
                    }
                    ui.add_space(4.0);
                    ui.separator();
                    ui.add_space(4.0);
                    let recent = self.count(&Place::Recent, None);
                    if side_row(ui, "Recently changed", recent, self.place == Place::Recent, 0.0, look::TEXT).on_hover_text("Changed in the last week").clicked() {
                        self.place = Place::Recent;
                        self.kind = None;
                    }
                    let problems = self.count(&Place::Problems, None);
                    let colour = if problems > 0 { look::EMBER_TEXT } else { look::TEXT };
                    if side_row(ui, "Problems", problems, self.place == Place::Problems, 0.0, colour).on_hover_text("Files the Asset Processor couldn't build, and materials that can't be read").clicked() {
                        self.place = Place::Problems;
                        self.kind = None;
                    }
                });
            });
            // The kinds, grid or list, and the files.
            ui.vertical(|ui| {
                ui.set_width(middle_w);
                ui.horizontal(|ui| {
                    for (kind, word) in PILLS {
                        let on = self.kind == kind;
                        let b = egui::Button::new(egui::RichText::new(word).color(if on { look::ON_EMBER } else { look::TEXT })).fill(if on { look::TEXT } else { look::PANEL }).stroke(egui::Stroke::new(1.0, look::LINE)).corner_radius(egui::CornerRadius::same(14)).min_size(egui::vec2(0.0, 30.0));
                        if ui.add(b).clicked() {
                            self.kind = kind;
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        for (list, tip) in [(true, "As a list"), (false, "As tiles")] {
                            let (r, resp) = ui.allocate_exact_size(egui::vec2(34.0, 30.0), egui::Sense::click());
                            let on = self.list == list;
                            if on {
                                ui.painter().rect_filled(r, egui::CornerRadius::same(6), look::RAISED);
                            }
                            let c = if on { look::TEXT } else { look::DIM };
                            if list {
                                for k in 0..3 {
                                    let y = r.center().y - 4.0 + k as f32 * 4.0;
                                    ui.painter().line_segment([egui::pos2(r.center().x - 5.0, y), egui::pos2(r.center().x + 5.0, y)], egui::Stroke::new(1.4, c));
                                }
                            } else {
                                for (dx, dy) in [(-3.0, -3.0), (3.0, -3.0), (-3.0, 3.0), (3.0, 3.0)] {
                                    ui.painter().rect_filled(egui::Rect::from_center_size(r.center() + egui::vec2(dx, dy), egui::vec2(4.5, 4.5)), 1.0, c);
                                }
                            }
                            if resp.on_hover_text(tip).clicked() {
                                self.list = list;
                            }
                        }
                    });
                });
                ui.add_space(8.0);
                let shown: Vec<Asset> = self.shown().into_iter().cloned().collect();
                egui::Frame::new().fill(look::PANEL).stroke(egui::Stroke::new(1.0, look::LINE)).corner_radius(egui::CornerRadius::same(10)).inner_margin(egui::Margin::same(14)).show(ui, |ui| {
                    ui.set_width(middle_w - 28.0);
                    ui.set_min_height(h - 68.0);
                    if shown.is_empty() {
                        ui.add_space(30.0);
                        ui.vertical_centered(|ui| {
                            let words = match (&self.place, self.search.is_empty()) {
                                (_, false) => "Nothing matches the search.",
                                (Place::Problems, _) => "No problems: everything can be used.",
                                (Place::Recent, _) => "Nothing changed in the last week.",
                                _ => "Nothing here yet: Import brings in models, pictures and sounds.",
                            };
                            ui.label(egui::RichText::new(words).color(look::DIM));
                        });
                        return;
                    }
                    egui::ScrollArea::vertical().max_height(h - 96.0).show(ui, |ui| {
                        if self.list {
                            for a in &shown {
                                let on = self.picked.as_ref() == Some(&a.file.path);
                                let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 34.0), egui::Sense::click());
                                if on {
                                    ui.painter().rect_filled(r, egui::CornerRadius::same(6), look::PICKED);
                                } else if resp.hovered() {
                                    ui.painter().rect_filled(r, egui::CornerRadius::same(6), look::RAISED);
                                }
                                let t = self.thumb(ui.ctx(), a, &mut budget);
                                preview(ui, egui::Rect::from_min_size(r.min + egui::vec2(6.0, 5.0), egui::vec2(24.0, 24.0)), a, t, 4);
                                ui.painter().text(r.min + egui::vec2(40.0, 17.0), egui::Align2::LEFT_CENTER, &a.file.name, egui::FontId::proportional(13.0), if a.problem.is_some() { look::BAD } else { look::TEXT });
                                ui.painter().text(r.right_center() - egui::vec2(10.0, 0.0), egui::Align2::RIGHT_CENTER, format!("{} · {}", kind_word(a.file.kind), files::size(a.file.bytes)), egui::FontId::proportional(12.0), look::DIM);
                                if resp.clicked() {
                                    self.picked = Some(a.file.path.clone());
                                }
                                if resp.double_clicked() {
                                    asked = Asked::Open(a.file.path.clone(), a.file.kind);
                                }
                            }
                        } else {
                            let tile = egui::vec2(128.0, 164.0);
                            let per_row = ((ui.available_width() + 10.0) / (tile.x + 10.0)).floor().max(1.0) as usize;
                            for row in shown.chunks(per_row) {
                                ui.horizontal(|ui| {
                                    for a in row {
                                        let on = self.picked.as_ref() == Some(&a.file.path);
                                        let (r, resp) = ui.allocate_exact_size(tile, egui::Sense::click());
                                        ui.painter().rect_filled(r, egui::CornerRadius::same(10), if resp.hovered() { look::RAISED } else { look::CARD });
                                        ui.painter().rect_stroke(r, egui::CornerRadius::same(10), egui::Stroke::new(if on { 2.0 } else { 1.0 }, if on { look::EMBER } else { look::LINE }), egui::StrokeKind::Inside);
                                        let pic = egui::Rect::from_min_size(r.min + egui::vec2(6.0, 6.0), egui::vec2(tile.x - 12.0, 104.0));
                                        let t = self.thumb(ui.ctx(), a, &mut budget);
                                        preview(ui, pic, a, t, 7);
                                        chip_on(ui, pic.left_bottom() + egui::vec2(6.0, -22.0), kind_word(a.file.kind));
                                        let name = ui.painter().layout(a.stem(), egui::FontId::proportional(12.5), if a.problem.is_some() { look::BAD } else { look::TEXT }, tile.x - 16.0);
                                        ui.painter().galley(egui::pos2(r.left() + 8.0, pic.bottom() + 7.0), name, look::TEXT);
                                        let meta = match a.file.kind {
                                            Kind::Picture => self.picture_size(&a.file.path).map(|(w, h)| format!("{w} × {h}")).unwrap_or_else(|| files::size(a.file.bytes)),
                                            _ => files::size(a.file.bytes),
                                        };
                                        ui.painter().text(egui::pos2(r.left() + 8.0, r.bottom() - 10.0), egui::Align2::LEFT_BOTTOM, meta, egui::FontId::proportional(11.0), look::DIM);
                                        let resp = resp.on_hover_text(&a.file.name);
                                        if resp.clicked() {
                                            self.picked = Some(a.file.path.clone());
                                        }
                                        if resp.double_clicked() {
                                            asked = Asked::Open(a.file.path.clone(), a.file.kind);
                                        }
                                    }
                                });
                                ui.add_space(6.0);
                            }
                        }
                    });
                });
            });
            // The chosen one.
            look::card().show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(detail_w - 26.0);
                    ui.set_min_height(h - 26.0);
                    let Some(a) = self.picked.clone().and_then(|p| self.assets.iter().find(|a| a.file.path == p).cloned()) else {
                        ui.label(egui::RichText::new("Choose a file to see it here.").color(look::DIM));
                        return;
                    };
                    let (pic, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 170.0), egui::Sense::hover());
                    let t = self.thumb(ui.ctx(), &a, &mut budget);
                    preview(ui, pic, &a, t, 10);
                    chip_on(ui, pic.min + egui::vec2(10.0, 10.0), &kind_word(a.file.kind).to_uppercase());
                    ui.add_space(10.0);
                    ui.label(egui::RichText::new(a.stem()).size(17.0).strong().color(look::TEXT));
                    let folder = a.file.name.rsplit_once('/').map(|(f, _)| f.to_string()).unwrap_or_else(|| "The project's folder".into());
                    let what = match a.file.kind {
                        Kind::Material => "StandardPBR".to_string(),
                        _ => a.file.path.extension().map(|e| e.to_string_lossy().to_uppercase()).unwrap_or_default(),
                    };
                    ui.label(egui::RichText::new(format!("{folder} · {what}")).small().color(look::DIM));
                    ui.add_space(10.0);
                    let w = (ui.available_width() - 8.0) / 2.0;
                    let users = self.users.get(&a.file.path).cloned().unwrap_or_default();
                    let (status, colour) = match (&a.problem, a.processed) {
                        (Some(_), _) => ("Has a problem".to_string(), look::BAD),
                        (None, Some(true)) => ("Processed".to_string(), look::GOOD_TEXT),
                        (None, _) => ("Not processed yet".to_string(), look::SOFT),
                    };
                    let third = match a.file.kind {
                        Kind::Material => {
                            let (n, px) = self.textures_of(&a.file.path);
                            ("Textures", match px { Some(px) => format!("{n} · {px} px"), None => n.to_string() })
                        }
                        Kind::Picture => ("Size", self.picture_size(&a.file.path).map(|(w, h)| format!("{w} × {h} px")).unwrap_or_else(|| "Can't be read".into())),
                        _ => ("File size", files::size(a.file.bytes)),
                    };
                    ui.horizontal(|ui| {
                        stat(ui, w, "Used in", &used_in(&self.assets, &users), look::TEXT);
                        stat(ui, w, "Status", &status, colour);
                    });
                    ui.horizontal(|ui| {
                        stat(ui, w, third.0, &third.1, look::TEXT);
                        stat(ui, w, "Changed", &ago(a.modified, now), look::TEXT);
                    });
                    if let Some(p) = &a.problem {
                        ui.add_space(6.0);
                        ui.label(egui::RichText::new(p).small().color(look::BAD));
                    }
                    ui.add_space(10.0);
                    ui.label(egui::RichText::new("Used by").strong().color(look::TEXT));
                    ui.add_space(4.0);
                    if users.is_empty() {
                        ui.label(egui::RichText::new("Nothing uses it yet.").color(look::DIM));
                    }
                    let mut go = None;
                    egui::ScrollArea::vertical().id_salt("used by").max_height((ui.available_height() - 100.0).max(60.0)).show(ui, |ui| {
                        for &u in &users {
                            let user = &self.assets[u];
                            let r = ui.add(egui::Button::new(egui::RichText::new(user.stem()).color(look::SOFT)).frame(false).min_size(egui::vec2(ui.available_width(), 28.0))).on_hover_text(format!("{} (click to see it here)", user.file.name));
                            if r.clicked() {
                                go = Some(user.file.path.clone());
                            }
                        }
                    });
                    if go.is_some() {
                        self.picked = go;
                    }
                    // The buttons, at the bottom.
                    ui.add_space((ui.available_height() - 84.0).max(8.0));
                    let open_words = match a.file.kind {
                        Kind::Material => "Open in material editor",
                        Kind::Prefab => "Open the prefab",
                        Kind::Model => "Add it to the level",
                        Kind::Level => "Open the level",
                        Kind::Sound => "Open in Audio and mixing",
                        Kind::Script => "Open in Scripts",
                        Kind::Picture => "Make a material from it",
                    };
                    let full = egui::vec2(ui.available_width(), 34.0);
                    if ui.add(look::ember_button(open_words).min_size(full)).clicked() {
                        asked = if a.file.kind == Kind::Picture { Asked::MaterialFrom(a.file.path.clone()) } else { Asked::Open(a.file.path.clone(), a.file.kind) };
                    }
                    let in_level = selected_level_has(&a.file.path);
                    let b = ui.add_enabled(in_level, look::pill_button("Show in level").min_size(full));
                    let b = b.on_disabled_hover_text("The open level doesn't use it");
                    if b.clicked() {
                        asked = Asked::ShowInLevel(a.file.path.clone());
                    }
                });
            });
        });
        asked
    }
}

impl Editor {
    /// The first thing in the open level that names this file (by its name from the level's folder or its path).
    pub fn thing_using(&self, file: &Path) -> Option<hearth_world::Entity> {
        let want = clean(file);
        let level = self.snapshot();
        let entities = level["entities"].as_array()?;
        let things: Vec<hearth_world::Entity> = self.game.world.query::<hearth_world::Name>().map(|(e, _)| e).collect();
        for (k, ent) in entities.iter().enumerate() {
            let mut found = Vec::new();
            strings(ent, &mut found);
            if found.iter().any(|s| s.contains('.') && (clean(&self.folder.join(s)) == want || clean(Path::new(s)) == want)) {
                let name = ent["components"]["Name"].as_str().unwrap_or_default();
                return things.iter().copied().find(|e| self.game.world.get::<hearth_world::Name>(*e).is_some_and(|n| n.0 == name)).or_else(|| things.get(k).copied());
            }
        }
        None
    }

    pub fn assets_box(&mut self, ui: &mut egui::Ui, renderer: &mut hearth_render::Renderer) {
        let Some(mut pane) = self.assets.take() else { return };
        let has_selection = self.selected.is_some();
        let mut asked = Asked::Nothing;
        {
            let me: &Editor = self;
            let check = |p: &Path| me.thing_using(p).is_some();
            if crate::tabs::shown(ui.ctx(), "Assets") {
                crate::tabs::place(ui.ctx(), egui::Window::new("Assets").title_bar(false).default_size([1580.0, 880.0]).fade_in(false), "Assets").show(ui.ctx(), |ui| {
                    crate::tabs::fill(ui);
                    ui.set_min_size(egui::vec2(1100.0, 640.0));
                    asked = pane.ui(ui, &check, has_selection);
                });
            }
        }
        let mut keep = true;
        match asked {
            Asked::Nothing => {}
            Asked::Close => keep = false,
            Asked::Import => self.import = Some(crate::import_pane::ImportPane::default()),
            Asked::NewLevel => self.run(crate::palette::Command::NewLevel, renderer),
            Asked::NewPrefab => self.run(crate::palette::Command::SavePrefab, renderer),
            Asked::NewMaterial => match new_material(&pane.root, None) {
                Ok(p) => {
                    pane.rescan();
                    pane.picked = Some(p.clone());
                    self.open_material(&p);
                }
                Err(e) => self.note(e),
            },
            Asked::MaterialFrom(picture) => match new_material(&pane.root, Some(&picture)) {
                Ok(p) => {
                    pane.rescan();
                    pane.picked = Some(p.clone());
                    self.open_material(&p);
                }
                Err(e) => self.note(e),
            },
            Asked::Open(p, kind) => {
                let name = p.to_string_lossy().into_owned();
                let done = match kind {
                    Kind::Material => {
                        self.open_material(&p);
                        Ok(())
                    }
                    Kind::Prefab => self.edit_prefab(&p, renderer),
                    Kind::Model => self.add_model(&name, renderer).map(|_| ()),
                    Kind::Level => {
                        self.after_saving(crate::level_dialogs::Then::Open(p.clone()), renderer);
                        Ok(())
                    }
                    Kind::Sound => {
                        self.run(crate::palette::Command::AudioMixing, renderer);
                        Ok(())
                    }
                    Kind::Script => {
                        self.run(crate::palette::Command::Scripts, renderer);
                        Ok(())
                    }
                    Kind::Picture => Ok(()),
                };
                if let Err(e) = done {
                    self.note(e);
                }
            }
            Asked::ShowInLevel(p) => {
                if let Some(e) = self.thing_using(&p) {
                    self.selected = Some(e);
                    self.focus_selection(renderer);
                }
            }
        }
        if keep {
            self.assets = Some(pane);
        }
    }

    fn open_material(&mut self, p: &Path) {
        let mut m = crate::material_pane::MaterialPane::new(p.parent().unwrap_or(&self.folder));
        m.load(p);
        self.materials = Some(m);
    }
}

/// A new material in the project's materials/ folder (from a picture: that picture as its colour). Never over
/// another file.
pub fn new_material(root: &Path, picture: Option<&Path>) -> Result<PathBuf, String> {
    let dir = root.join("materials");
    std::fs::create_dir_all(&dir).map_err(|e| format!("can't make materials/: {e}"))?;
    let base = picture.and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "new material".into());
    let mut n = 1;
    let path = loop {
        let name = if n == 1 { format!("{base}.material.json") } else { format!("{base} {n}.material.json") };
        let p = dir.join(name);
        if !p.exists() {
            break p;
        }
        n += 1;
        if n > 999 {
            return Err("too many materials with that name".into());
        }
    };
    let mut m = hearth_game::materials::MaterialFile::default();
    if let Some(pic) = picture {
        m.texture = Some(relative(&dir, pic));
    }
    m.save(&path)?;
    Ok(path)
}

/// `to` from `from` ("../textures/wall.png").
fn relative(from: &Path, to: &Path) -> String {
    let (from, to) = (clean(from), clean(to));
    let common = from.components().zip(to.components()).take_while(|(a, b)| a == b).count();
    let ups = from.components().count() - common;
    let mut out: Vec<String> = std::iter::repeat_n("..".to_string(), ups).collect();
    out.extend(to.components().skip(common).map(|c| c.as_os_str().to_string_lossy().into_owned()));
    out.join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assets_know_their_folders_users_problems_and_kinds() {
        let dir = std::env::temp_dir().join(format!("hearth-assets-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for d in ["Level0/textures", "Level0/materials", "Level0/prefabs", "Player", "Cache/linux"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        std::fs::write(dir.join("project.json"), r#"{"project_name": "Noclip Protocol"}"#).unwrap();
        image::RgbaImage::new(64, 32).save(dir.join("Level0/textures/wall.png")).unwrap();
        std::fs::write(dir.join("Level0/materials/wallpaper.material.json"), r#"{"color": [0.8, 0.7, 0.3, 1.0], "texture": "../textures/wall.png"}"#).unwrap();
        std::fs::write(dir.join("Level0/materials/broken.material.json"), "{ nope").unwrap();
        std::fs::write(dir.join("Level0/prefabs/wall.prefab.json"), r#"{"entities": [{"components": {"Name": "L0_Wall", "MaterialRef": {"file": "../materials/wallpaper.material.json"}}}]}"#).unwrap();
        std::fs::write(dir.join("Level0/level0.json"), r#"{"entities": [{"components": {"Name": "Wall", "PrefabRef": "prefabs/wall.prefab.json"}}]}"#).unwrap();
        std::fs::write(dir.join("Player/step.ogg"), b"ogg").unwrap();
        std::fs::write(dir.join("Cache/linux/built.png"), b"x").unwrap();
        let p = AssetsPane::new(&dir.join("Level0"));
        assert_eq!(p.project, "Noclip Protocol");
        assert_eq!(p.root, dir);
        let names: Vec<&str> = p.assets.iter().map(|a| a.file.name.as_str()).collect();
        assert!(!names.iter().any(|n| n.starts_with("Cache/") || n.ends_with("project.json")), "the cache and settings aren't assets: {names:?}");
        assert_eq!(p.folders(), vec![("Level0".to_string(), 5), ("Player".to_string(), 1)]);
        let wallpaper = dir.join("Level0/materials/wallpaper.material.json");
        let users = &p.users[&wallpaper];
        assert_eq!(used_in(&p.assets, users), "1 prefab", "the prefab names it from its own folder");
        assert_eq!(used_in(&p.assets, &p.users[&dir.join("Level0/textures/wall.png")]), "1 material");
        assert_eq!(used_in(&p.assets, &p.users[&dir.join("Level0/prefabs/wall.prefab.json")]), "1 level");
        assert_eq!(p.count(&Place::Problems, None), 1, "the broken material");
        assert_eq!(p.count(&Place::Folder("Level0".into()), Some(Kind::Material)), 2);
        assert_eq!(p.count(&Place::Recent, None), 6);
        let mut q = AssetsPane::new(&dir);
        q.search = "wall".into();
        q.kind = Some(Kind::Picture);
        assert_eq!(q.shown().len(), 1);
        assert_eq!(q.textures_of(&wallpaper), (1, Some(64)));
        // A material from a picture names it from materials/, and never overwrites one.
        let m = new_material(&dir, Some(&dir.join("Level0/textures/wall.png"))).unwrap();
        assert_eq!(hearth_game::materials::MaterialFile::load(&m).unwrap().texture.as_deref(), Some("../Level0/textures/wall.png"));
        let again = new_material(&dir, Some(&dir.join("Level0/textures/wall.png"))).unwrap();
        assert_ne!(m, again);
        assert_eq!(ago(Some(SystemTime::now() - Duration::from_secs(2 * 86_400 + 5)), SystemTime::now()), "2 days ago");
        assert_eq!(ago(Some(SystemTime::now()), SystemTime::now()), "Just now");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
