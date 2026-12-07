//! Import (HearthImportPane), as approved: files dropped on the window or picked with Add more files, each looked at
//! (a texture's size, a model's meshes, materials, rig and animations, a sound's rate and length) and said to be
//! Ready, Check scale (a model far too big or small) or Won't import (with why); where they go in the project; and
//! the options: the scale for models that need it, materials made from textures (colour, normal and roughness by
//! their names), a prefab for each model, compressing textures, the largest texture size, and converting a file in
//! a format it can't use (DDS) to PNG. Import copies them in (never over a file that's there) and the Asset
//! Processor builds them.

use std::path::{Path, PathBuf};

use hearth_import::{check, Limits, Report};

use crate::look;
use crate::Editor;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Texture,
    Model,
    Sound,
    Other,
}

impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Kind::Texture => "Texture",
            Kind::Model => "Model",
            Kind::Sound => "Sound",
            Kind::Other => "File",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Ready,
    /// A model that looks far too big or small: the scale that would fix it.
    CheckScale(f32),
    /// Can't be used as it is, and why.
    WontImport(String),
    /// Can be used once converted to PNG (Convert ... to PNG).
    Convert,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Incoming {
    pub from: PathBuf,
    pub name: String,
    pub kind: Kind,
    /// "2048² · makes a carpet material", "1 mesh · 2 materials", "48 kHz · 2 min".
    pub about: String,
    pub state: State,
    /// A texture's size (for the thumbnail and the material).
    pub size: Option<(u32, u32)>,
}

/// A texture name's base and what it's for: ("carpet_damp_01", "colour"), ("hatch", "normal").
pub fn texture_slot(stem: &str) -> (String, &'static str) {
    let lower = stem.to_lowercase();
    for (ends, slot) in [
        (&["_n", "_normal", "_nrm", "_norm"][..], "normal"),
        (&["_r", "_rough", "_roughness", "_orm", "_mr", "_metalrough"][..], "rough"),
        (&["_e", "_emissive", "_glow"][..], "glow"),
        (&["_basecolor", "_albedo", "_diffuse", "_color", "_colour", "_c", "_d"][..], "colour"),
    ] {
        for e in ends {
            if lower.ends_with(e) {
                return (stem[..stem.len() - e.len()].to_string(), slot);
            }
        }
    }
    (stem.to_string(), "colour")
}

/// Materials from textures: each base name with a colour texture gets one, with its normal and roughness maps.
pub fn materials_for(textures: &[String]) -> Vec<(String, hearth_game::materials::MaterialFile)> {
    let mut out: Vec<(String, hearth_game::materials::MaterialFile)> = Vec::new();
    for t in textures {
        let stem = Path::new(t).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let (base, slot) = texture_slot(&stem);
        let k = match out.iter().position(|(b, _)| *b == base) {
            Some(k) => k,
            None => {
                out.push((base.clone(), hearth_game::materials::MaterialFile { color: [1.0; 4], ..Default::default() }));
                out.len() - 1
            }
        };
        let m = &mut out[k].1;
        match slot {
            "normal" => m.normal_map = Some(t.clone()),
            "rough" => {
                m.metal_rough_map = Some(t.clone());
                m.occlusion_in_red = stem.to_lowercase().ends_with("_orm");
            }
            "glow" => {
                m.emissive_map = Some(t.clone());
                m.emissive = [1.0; 3];
            }
            _ => m.texture = Some(t.clone()),
        }
    }
    out.retain(|(_, m)| m.texture.is_some());
    out
}

/// A WAV file's rate and length: (samples a second, seconds).
pub fn wav_info(bytes: &[u8]) -> Option<(u32, f32)> {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let mut at = 12;
    let (mut rate, mut bytes_per_sec, mut data) = (0u32, 0u32, 0u32);
    while at + 8 <= bytes.len() {
        let id = &bytes[at..at + 4];
        let len = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().ok()?);
        if id == b"fmt " && at + 20 <= bytes.len() {
            rate = u32::from_le_bytes(bytes[at + 12..at + 16].try_into().ok()?);
            bytes_per_sec = u32::from_le_bytes(bytes[at + 16..at + 20].try_into().ok()?);
        } else if id == b"data" {
            data = len;
            break;
        }
        at += 8 + len as usize + (len as usize & 1);
    }
    (rate > 0 && bytes_per_sec > 0).then(|| (rate, data as f32 / bytes_per_sec as f32))
}

/// "2 min", "40 s".
fn length(seconds: f32) -> String {
    if seconds >= 90.0 {
        format!("{:.0} min", seconds / 60.0)
    } else {
        format!("{seconds:.0} s")
    }
}

/// A DDS picture made into a PNG (its top size), for files the engine can't take as DDS.
pub fn dds_to_png(path: &Path) -> Result<Vec<u8>, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("can't read {}: {e}", path.display()))?;
    let d = hearth_processor::dds::read(&bytes)?;
    let bc = match (&d.fourcc, d.dxgi) {
        (b"DXT1", _) => hearth_texture::Bc::Bc1,
        (b"DXT5", _) | (b"DXT3", _) => hearth_texture::Bc::Bc3,
        (b"ATI1", _) | (b"BC4U", _) => hearth_texture::Bc::Bc4,
        (b"ATI2", _) | (b"BC5U", _) => hearth_texture::Bc::Bc5,
        (_, Some(98 | 99)) => hearth_texture::Bc::Bc7,
        (_, Some(71 | 72)) => hearth_texture::Bc::Bc1,
        (_, Some(77 | 78)) => hearth_texture::Bc::Bc3,
        (_, Some(83)) => hearth_texture::Bc::Bc5,
        _ => return Err(format!("its kind ({}) can't be read", String::from_utf8_lossy(&d.fourcc))),
    };
    let (w, h) = (d.width as usize, d.height as usize);
    let rgba = hearth_texture::decompress(d.data, w, h, bc)?;
    let img = image::RgbaImage::from_raw(w as u32, h as u32, rgba).ok_or("the picture came out the wrong size")?;
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

/// Looks at a file to bring in: what it is, a line about it, and whether it can be used.
pub fn look_at(path: &Path, dest: &str, materials: bool) -> Incoming {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = path.extension().and_then(|x| x.to_str()).map(str::to_lowercase).unwrap_or_default();
    let stem = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut inc = Incoming { from: path.to_path_buf(), name, kind: Kind::Other, about: String::new(), state: State::Ready, size: None };
    match ext.as_str() {
        "png" | "jpg" | "jpeg" => {
            inc.kind = Kind::Texture;
            match image::image_dimensions(path) {
                Ok((w, h)) => {
                    inc.size = Some((w, h));
                    let size = if w == h { format!("{w}²") } else { format!("{w}×{h}") };
                    let (base, slot) = texture_slot(&stem);
                    inc.about = if materials && slot == "colour" { format!("{size} · makes a {} material", base.replace('_', " ")) } else { format!("{size} · goes to {dest}") };
                }
                Err(e) => {
                    inc.about = "can't be read".into();
                    inc.state = State::WontImport(format!("not a picture it can read ({e})"));
                }
            }
        }
        "dds" => {
            inc.kind = Kind::Texture;
            inc.about = "format not supported (convert to PNG)".into();
            inc.state = match dds_to_png(path) {
                Ok(_) => State::Convert,
                Err(e) => State::WontImport(e),
            };
        }
        "glb" | "gltf" | "fbx" | "obj" => {
            inc.kind = Kind::Model;
            match hearth_assets::load(path) {
                Ok(m) => {
                    let meshes = m.meshes.len();
                    inc.about = if !m.skins.is_empty() || !m.animations.is_empty() {
                        format!("{}{} animation{}", if m.skins.is_empty() { String::new() } else { "rig + ".into() }, m.animations.len(), if m.animations.len() == 1 { "" } else { "s" })
                    } else {
                        format!("{meshes} mesh{} · {} material{}", if meshes == 1 { "" } else { "es" }, m.materials.len(), if m.materials.len() == 1 { "" } else { "s" })
                    };
                    if let Ok(r) = check_file(path) {
                        let biggest = r.size.iter().copied().fold(0.0f32, f32::max);
                        if biggest > 60.0 {
                            inc.state = State::CheckScale(0.01);
                            inc.about.push_str(&format!(" · {biggest:.0} m across: looks 100× too big"));
                        } else if biggest > 0.0 && biggest < 0.03 {
                            inc.state = State::CheckScale(100.0);
                            inc.about.push_str(" · looks 100× too small");
                        }
                    }
                }
                Err(e) => {
                    inc.about = "can't be read".into();
                    inc.state = State::WontImport(e);
                }
            }
        }
        "blend" | "dae" | "3ds" => {
            inc.kind = Kind::Model;
            inc.about = format!("{} isn't read here", ext.to_uppercase());
            inc.state = State::WontImport("export it as .glb (glTF) or .fbx from the program it came from".into());
        }
        "wav" => {
            inc.kind = Kind::Sound;
            match std::fs::read(path).ok().and_then(|b| wav_info(&b)) {
                Some((rate, secs)) => inc.about = format!("{} kHz · {}", rate / 1000, length(secs)),
                None => {
                    inc.about = "can't be read".into();
                    inc.state = State::WontImport("not a WAV file it can read".into());
                }
            }
        }
        "ogg" | "mp3" | "flac" => {
            inc.kind = Kind::Sound;
            inc.about = ext.to_uppercase();
        }
        _ => {
            inc.about = format!("goes to {dest} as it is");
        }
    }
    inc
}

/// How files are brought in.
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    /// Where in the project (relative).
    pub dest: String,
    /// The scale for models that need it (Check scale).
    pub scale: f32,
    pub materials: bool,
    pub prefabs: bool,
    pub compress: bool,
    /// The largest texture size kept on this computer.
    pub max_size: u32,
    /// Convert files it can't use (DDS) to PNG.
    pub convert: bool,
}

impl Default for Options {
    fn default() -> Options {
        Options { dest: "Assets/".into(), scale: 0.01, materials: true, prefabs: true, compress: true, max_size: 1024, convert: true }
    }
}

/// A free name in a folder: the name, else "name (2).ext" and so on (never over a file that's there).
pub fn free_name(folder: &Path, name: &str) -> PathBuf {
    let first = folder.join(name);
    if !first.exists() {
        return first;
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) => (s.to_string(), format!(".{e}")),
        None => (name.to_string(), String::new()),
    };
    (2..).map(|k| folder.join(format!("{stem} ({k}){ext}"))).find(|p| !p.exists()).unwrap_or(first)
}

/// Brings the files in: copied into the project (a glTF with the files it names), a texture's settings, a model's
/// scale and prefab, materials from textures. Gives what it did, in words.
pub fn import(project: &Path, files: &[Incoming], o: &Options) -> Result<Vec<String>, String> {
    let dest = project.join(o.dest.trim().trim_start_matches('/'));
    std::fs::create_dir_all(&dest).map_err(|e| format!("couldn't make {} ({e})", dest.display()))?;
    let mut said = Vec::new();
    let mut textures = Vec::new();
    for f in files {
        match &f.state {
            State::WontImport(_) => continue,
            State::Convert if !o.convert => continue,
            _ => {}
        }
        let (to, bytes) = if f.state == State::Convert {
            let name = format!("{}.png", Path::new(&f.name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default());
            (free_name(&dest, &name), dds_to_png(&f.from)?)
        } else {
            (free_name(&dest, &f.name), std::fs::read(&f.from).map_err(|e| format!("couldn't read {} ({e})", f.from.display()))?)
        };
        hearth_save::write_atomic(&to, &bytes)?;
        let short = to.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        // A glTF's own files (its buffers and pictures) come too.
        if f.from.extension().is_some_and(|x| x.eq_ignore_ascii_case("gltf")) {
            if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) {
                for list in ["buffers", "images"] {
                    for item in v[list].as_array().into_iter().flatten() {
                        if let Some(uri) = item["uri"].as_str().filter(|u| !u.starts_with("data:")) {
                            let from = f.from.parent().unwrap_or(Path::new(".")).join(uri);
                            let to = dest.join(uri);
                            if !to.exists() {
                                if let Some(dir) = to.parent() {
                                    let _ = std::fs::create_dir_all(dir);
                                }
                                std::fs::copy(&from, &to).map_err(|e| format!("couldn't copy {uri}, which {} needs ({e})", f.name))?;
                            }
                        }
                    }
                }
            }
        }
        match f.kind {
            Kind::Texture => {
                let settings = hearth_processor::TextureSettings { compress: o.compress, max_size: o.max_size };
                if settings != hearth_processor::TextureSettings::default() {
                    let mut p = to.as_os_str().to_owned();
                    p.push(".import.json");
                    hearth_save::write_atomic(Path::new(&p), serde_json::to_string_pretty(&settings).map_err(|e| e.to_string())?.as_bytes())?;
                }
                textures.push(short.clone());
            }
            Kind::Model => {
                if let State::CheckScale(_) = f.state {
                    let s = hearth_game::ImportSettings { scale: o.scale, ..Default::default() };
                    s.save_for(&to)?;
                    said.push(format!("{short} is brought in at {}×", o.scale));
                }
                if o.prefabs {
                    let mut w = hearth_world::World::new();
                    let stem = to.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    let e = w.spawn_named(&stem, hearth_world::Transform::default());
                    w.insert(e, hearth_game::ModelRef { file: short.clone() });
                    let prefab = free_name(&dest, &format!("{stem}.prefab.json"));
                    hearth_game::prefabs::save(&w, e, &prefab)?;
                }
            }
            _ => {}
        }
        said.push(format!("brought in {short}"));
    }
    if o.materials {
        for (base, m) in materials_for(&textures) {
            let path = free_name(&dest, &format!("{base}.material.json"));
            m.save(&path)?;
            said.push(format!("made the {} material", base.replace('_', " ")));
        }
    }
    Ok(said)
}

/// Picks files with the desktop's own file picker (zenity or kdialog), or says why it can't.
pub fn pick_files() -> Result<Vec<PathBuf>, String> {
    let tries: [(&str, &[&str]); 2] = [("zenity", &["--file-selection", "--multiple", "--separator=\n", "--title=Add files to import"]), ("kdialog", &["--getopenfilename", ".", "--multiple", "--separate-output"])];
    for (program, args) in tries {
        if let Ok(out) = std::process::Command::new(program).args(args).output() {
            let text = String::from_utf8_lossy(&out.stdout);
            return Ok(text.lines().map(str::trim).filter(|l| !l.is_empty()).map(PathBuf::from).collect());
        }
    }
    Err("there's no file picker on this computer (zenity or kdialog): drop the files on the window instead".into())
}

#[derive(Default)]
pub struct ImportPane {
    pub files: Vec<Incoming>,
    pub options: Options,
    /// A path typed in (when there's no file picker).
    pub typed: String,
    pub said: Vec<String>,
    pub thumbs: std::collections::HashMap<PathBuf, egui::TextureHandle>,
}

impl ImportPane {
    pub fn add(&mut self, paths: Vec<PathBuf>) {
        for p in paths {
            if p.is_dir() {
                let mut inside: Vec<PathBuf> = std::fs::read_dir(&p).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
                inside.sort();
                self.add(inside);
            } else if !self.files.iter().any(|f| f.from == p) {
                self.files.push(look_at(&p, &self.options.dest, self.options.materials));
            }
        }
    }
}

/// Checks a model file as the Import window does.
pub fn check_file(path: &Path) -> Result<Report, String> {
    let gltf = path.extension().is_some_and(|x| x.eq_ignore_ascii_case("gltf"));
    let mesh = if gltf {
        // glTF with its files beside it: read as the game reads it, every part joined into one mesh to check.
        let file = hearth_assets::load(path)?;
        let mut m = hearth_detail::Mesh { vertices: Vec::new(), indices: Vec::new() };
        for (part, _) in file.meshes.iter().flat_map(|mesh| mesh.parts.iter()) {
            let base = m.vertices.len() as u32;
            m.vertices.extend(part.vertices.iter().map(|v| hearth_detail::Vertex { pos: v.pos, normal: v.normal, uv: v.uv }));
            m.indices.extend(part.indices.iter().map(|i| i + base));
        }
        m
    } else {
        hearth_detail::load::load(path).map_err(|e| format!("{}: {e}", path.display()))?
    };
    Ok(check(&mesh, &Limits::default()))
}

/// The model files in a project (glTF, GLB, OBJ), relative to it.
pub fn model_files(folder: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![folder.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(list) = std::fs::read_dir(&d) else { continue };
        for e in list.flatten() {
            let p = e.path();
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if p.is_dir() {
                if !name.starts_with('.') && !matches!(name.as_str(), "Cache" | "target") {
                    stack.push(p);
                }
            } else if matches!(p.extension().and_then(|x| x.to_str()).map(str::to_lowercase).as_deref(), Some("gltf" | "glb" | "obj" | "fbx")) {
                if let Ok(rel) = p.strip_prefix(folder) {
                    out.push(rel.to_string_lossy().into_owned());
                }
            }
        }
    }
    out.sort();
    out
}

impl Editor {
    pub(crate) fn import_box(&mut self, ui: &mut egui::Ui, _renderer: &mut hearth_render::Renderer) {
        let Some(mut pane) = self.import.take() else { return };
        let project = crate::hub::project_of(&self.folder).unwrap_or_else(|| self.folder.clone());
        if pane.options.dest == "Assets/" {
            let level = self.path.as_ref().and_then(|p| p.file_stem()).map(|n| n.to_string_lossy().into_owned());
            if let Some(l) = level {
                pane.options.dest = format!("Assets/{l}/");
            }
        }
        // Files dropped on the window.
        let dropped: Vec<PathBuf> = ui.ctx().input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect());
        if !dropped.is_empty() {
            pane.add(dropped);
        }
        let mut close = false;
        let mut go = false;
        let mut pick = false;
        let ready = pane.files.iter().filter(|f| f.state == State::Ready).count();
        let check = pane.files.iter().filter(|f| matches!(f.state, State::CheckScale(_))).count();
        let wont = pane.files.iter().filter(|f| matches!(f.state, State::WontImport(_)) || (f.state == State::Convert && !pane.options.convert)).count();
        let importable = pane.files.len() - wont;
        let scale_for = pane.files.iter().find(|f| matches!(f.state, State::CheckScale(_))).cloned();
        let converts: Vec<String> = pane.files.iter().filter(|f| f.state == State::Convert).map(|f| Path::new(&f.name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()).collect();
        // Thumbnails of the textures (a few a frame).
        let mut loaded = 0;
        for f in pane.files.iter().filter(|f| f.kind == Kind::Texture && f.state != State::Convert) {
            if loaded < 3 && !pane.thumbs.contains_key(&f.from) {
                loaded += 1;
                if let Some(img) = crate::files::thumbnail(&f.from, 48) {
                    let t = ui.ctx().load_texture(f.name.clone(), img, egui::TextureOptions::LINEAR);
                    pane.thumbs.insert(f.from.clone(), t);
                }
            }
        }
        if crate::tabs::shown(ui.ctx(), "Import") {
            crate::tabs::place(ui.ctx(), egui::Window::new("Import").title_bar(false).default_size([1500.0, 860.0]).fade_in(false), "Import").show(ui.ctx(), |ui| {
                crate::tabs::fill(ui);
                ui.horizontal(|ui| {
                    let _ = look::flame_tile(ui, 30.0);
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new("Import").color(look::TEXT).strong());
                        let n = pane.files.len();
                        ui.label(egui::RichText::new(if n == 0 { "Bring files into the project".to_string() } else { format!("{n} file{} to bring in", if n == 1 { "" } else { "s" }) }).color(look::DIM).small());
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(look::pill_button("Add more files")).clicked() {
                            pick = true;
                        }
                    });
                });
                ui.add_space(8.0);
                ui.horizontal_top(|ui| {
                    let wide = (ui.available_width() - 480.0).max(480.0);
                    look::card().show(ui, |ui| ui.vertical(|ui| {
                        ui.set_width(wide);
                        ui.set_min_height(760.0);
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("Files").color(look::TEXT).strong());
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let mut words = format!("{ready} ready");
                                if check > 0 {
                                    words.push_str(&format!(" · {check} to check"));
                                }
                                if wont > 0 {
                                    words.push_str(&format!(" · {wont} won't import"));
                                }
                                ui.label(egui::RichText::new(words).color(look::DIM));
                            });
                        });
                        // Where to drop.
                        let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 46.0), egui::Sense::click());
                        let p = ui.painter();
                        let hovering = ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
                        p.rect_filled(r, egui::CornerRadius::same(10), if hovering { look::PICKED } else { egui::Color32::TRANSPARENT });
                        for side in [[r.left_top(), r.right_top()], [r.right_top(), r.right_bottom()], [r.right_bottom(), r.left_bottom()], [r.left_bottom(), r.left_top()]] {
                            p.add(egui::Shape::dashed_line(&side, egui::Stroke::new(1.0, look::EMBER.gamma_multiply(0.6)), 4.0, 3.0));
                        }
                        p.text(r.center(), egui::Align2::CENTER_CENTER, "Drop files or folders here", egui::FontId::proportional(14.0), look::DIM);
                        if resp.on_hover_text("Or click to pick them").clicked() {
                            pick = true;
                        }
                        ui.add_space(8.0);
                        if pane.files.is_empty() {
                            ui.label(egui::RichText::new("Pictures (PNG, JPEG, DDS), models (glTF, GLB) and sounds (WAV, OGG, MP3, FLAC).").color(look::DIM));
                        }
                        egui::ScrollArea::vertical().max_height(620.0).show(ui, |ui| {
                            for f in &pane.files {
                                ui.horizontal(|ui| {
                                    ui.set_min_height(56.0);
                                    let (r, _) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::hover());
                                    match pane.thumbs.get(&f.from) {
                                        Some(t) => {
                                            ui.painter().image(t.id(), r, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
                                        }
                                        None => {
                                            let c = match f.kind {
                                                Kind::Model => egui::Color32::from_rgb(0x3A, 0x40, 0x48),
                                                Kind::Sound => egui::Color32::from_rgb(0x3A, 0x30, 0x28),
                                                _ => egui::Color32::from_rgb(0x48, 0x48, 0x48),
                                            };
                                            ui.painter().rect_filled(r, egui::CornerRadius::same(6), c);
                                        }
                                    }
                                    ui.vertical(|ui| {
                                        ui.label(egui::RichText::new(&f.name).monospace().color(look::TEXT));
                                        ui.label(egui::RichText::new(format!("{} · {}", f.kind.word(), f.about)).color(look::DIM).small());
                                    });
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        let (words, c) = match &f.state {
                                            State::Ready => ("Ready".to_string(), look::GOOD_TEXT),
                                            State::CheckScale(_) => ("Check scale".to_string(), egui::Color32::from_rgb(0xF0, 0xC0, 0x6A)),
                                            State::Convert if pane.options.convert => ("Converts to PNG".to_string(), egui::Color32::from_rgb(0xF0, 0xC0, 0x6A)),
                                            State::Convert | State::WontImport(_) => ("Won't import".to_string(), look::BAD),
                                        };
                                        let chip = look::chip(ui, &words, c);
                                        if let State::WontImport(why) = &f.state {
                                            let _ = chip.on_hover_text(why);
                                        }
                                    });
                                });
                            }
                        });
                    }));
                    look::card().show(ui, |ui| ui.vertical(|ui| {
                        ui.set_width(440.0);
                        ui.set_min_height(760.0);
                        ui.label(egui::RichText::new("Where they go").color(look::TEXT).strong());
                        ui.add(egui::TextEdit::singleline(&mut pane.options.dest).font(egui::TextStyle::Monospace).desired_width(ui.available_width()));
                        ui.add_space(8.0);
                        ui.label(egui::RichText::new("Options").color(look::TEXT).strong());
                        let row = |ui: &mut egui::Ui, name: &str, about: &str, control: &mut dyn FnMut(&mut egui::Ui)| {
                            ui.separator();
                            ui.horizontal(|ui| {
                                ui.set_min_height(40.0);
                                ui.vertical(|ui| {
                                    ui.label(egui::RichText::new(name).color(look::TEXT));
                                    if !about.is_empty() {
                                        ui.label(egui::RichText::new(about).color(look::DIM).small());
                                    }
                                });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| control(ui));
                            });
                        };
                        match &scale_for {
                            Some(f) => {
                                let about = format!("{} {}", f.name, if matches!(f.state, State::CheckScale(s) if s > 1.0) { "looks 100× too small" } else { "looks 100× too big" });
                                if let State::CheckScale(s) = f.state {
                                    if (pane.options.scale - 0.01).abs() < 1e-6 && s > 1.0 {
                                        pane.options.scale = s;
                                    }
                                }
                                row(ui, "Scale", &about, &mut |ui| {
                                    ui.add(egui::DragValue::new(&mut pane.options.scale).range(0.0001..=1000.0).speed(0.001).suffix(" ×"));
                                });
                            }
                            None => row(ui, "Scale", "No model needs it", &mut |ui| {
                                ui.add_enabled_ui(false, |ui| ui.label(egui::RichText::new("1 ×").monospace()));
                            }),
                        }
                        row(ui, "Make materials from textures", "Finds base colour, normal and roughness", &mut |ui| {
                            let _ = crate::package_pane::toggle(ui, &mut pane.options.materials);
                        });
                        row(ui, "Make prefabs for models", "", &mut |ui| {
                            let _ = crate::package_pane::toggle(ui, &mut pane.options.prefabs);
                        });
                        row(ui, "Compress textures", "Smaller, a little softer", &mut |ui| {
                            let _ = crate::package_pane::toggle(ui, &mut pane.options.compress);
                        });
                        row(ui, "Max texture size on laptop", "", &mut |ui| {
                            egui::ComboBox::from_id_salt(ui.scope_id().with("max size")).selected_text(if pane.options.max_size == 0 { "Full".to_string() } else { pane.options.max_size.to_string() }).width(90.0).show_ui(ui, |ui| {
                                for v in [512u32, 1024, 2048, 4096, 0] {
                                    ui.selectable_value(&mut pane.options.max_size, v, if v == 0 { "Full".to_string() } else { v.to_string() });
                                }
                            });
                        });
                        if !converts.is_empty() {
                            let name = if converts.len() == 1 { format!("Convert {} to PNG", converts[0]) } else { format!("Convert {} files to PNG", converts.len()) };
                            row(ui, &name, "Fixes a file the engine can't take", &mut |ui| {
                                let _ = crate::package_pane::toggle(ui, &mut pane.options.convert);
                            });
                        }
                        for s in pane.said.iter().rev().take(4) {
                            ui.label(egui::RichText::new(s).color(look::DIM).small());
                        }
                        ui.add_space((ui.available_height() - 60.0).clamp(12.0, 400.0));
                        ui.horizontal(|ui| {
                            if ui.add(look::pill_button("Cancel")).clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let words = format!("Import {importable} file{}", if importable == 1 { "" } else { "s" });
                                if ui.add_enabled(importable > 0, look::ember_button(&words)).on_disabled_hover_text("Add files first (or nothing here can be brought in)").clicked() {
                                    go = true;
                                }
                            });
                        });
                    }));
                });
            });
        }
        if pick {
            match pick_files() {
                Ok(paths) => pane.add(paths),
                Err(e) => pane.said.push(e),
            }
        }
        if go {
            match import(&project, &pane.files, &pane.options) {
                Ok(said) => {
                    for s in &said {
                        self.log.push("Editor", s);
                    }
                    self.note(format!("imported {importable} file{} into {}", if importable == 1 { "" } else { "s" }, pane.options.dest));
                    self.files = None;
                    self.processor = Some(crate::processor_pane::ProcessorPane::with_jobs(&project, self.build_jobs()));
                    close = true;
                }
                Err(e) => pane.said.push(format!("Couldn't import: {e}")),
            }
        }
        if !close {
            self.import = Some(pane);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_import_window_finds_and_checks_model_files() {
        let dir = std::env::temp_dir().join(format!("hearth-import-pane-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("models")).unwrap();
        std::fs::create_dir_all(dir.join("Cache")).unwrap();
        std::fs::write(dir.join("models/square.gltf"), hearth_assets::sample_gltf()).unwrap();
        std::fs::write(dir.join("Cache/built.glb"), b"x").unwrap();
        std::fs::write(dir.join("notes.txt"), b"x").unwrap();
        assert_eq!(super::model_files(&dir), vec![std::path::Path::new("models").join("square.gltf").to_string_lossy().into_owned()]);
        let r = super::check_file(&dir.join("models/square.gltf")).unwrap();
        assert!(r.triangles > 0);
        assert!(super::check_file(&dir.join("models/none.glb")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn files_are_looked_at_and_brought_in_with_materials_and_prefabs() {
        use super::*;
        let src = std::env::temp_dir().join(format!("hearth-import-in-{}", std::process::id()));
        let project = std::env::temp_dir().join(format!("hearth-import-project-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&src);
        let _ = std::fs::remove_dir_all(&project);
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&project).unwrap();
        image::RgbaImage::from_pixel(32, 32, image::Rgba([120, 90, 60, 255])).save(src.join("carpet_damp_01.png")).unwrap();
        image::RgbaImage::from_pixel(32, 32, image::Rgba([128, 128, 255, 255])).save(src.join("carpet_damp_01_n.png")).unwrap();
        std::fs::write(src.join("hatch_metal.glb"), hearth_assets::sample_gltf()).unwrap();
        std::fs::write(src.join("entity_smiler.fbx"), b"Kaydara FBX Binary").unwrap();
        // A second of 48 kHz 16-bit mono.
        let mut wav = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&48_000u32.to_le_bytes());
        wav.extend_from_slice(&96_000u32.to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&96_000u32.to_le_bytes());
        wav.extend(std::iter::repeat_n(0u8, 96_000));
        std::fs::write(src.join("hum_loop.wav"), &wav).unwrap();
        assert_eq!(wav_info(&wav), Some((48_000, 1.0)));
        assert_eq!(texture_slot("carpet_damp_01_n"), ("carpet_damp_01".to_string(), "normal"));

        let mut pane = ImportPane::default();
        pane.add(vec![src.clone()]);
        assert_eq!(pane.files.len(), 5);
        let by = |n: &str| pane.files.iter().find(|f| f.name == n).unwrap().clone();
        assert_eq!(by("carpet_damp_01.png").about, "32² · makes a carpet damp 01 material");
        assert!(matches!(by("entity_smiler.fbx").state, State::WontImport(_)), "a broken FBX says it can't be read");
        assert_eq!(by("hum_loop.wav").about, "48 kHz · 1 s");
        assert_eq!(by("hatch_metal.glb").kind, Kind::Model);
        let o = Options { dest: "Assets/Level0/".into(), compress: false, ..Options::default() };
        let said = import(&project, &pane.files, &o).unwrap();
        let dest = project.join("Assets/Level0");
        assert!(dest.join("carpet_damp_01.png").is_file() && dest.join("hum_loop.wav").is_file());
        assert!(!dest.join("entity_smiler.fbx").exists(), "what won't import isn't copied");
        assert!(dest.join("hatch_metal.prefab.json").is_file(), "a prefab for the model");
        let m = hearth_game::materials::MaterialFile::load(&dest.join("carpet_damp_01.material.json")).unwrap();
        assert_eq!((m.texture.as_deref(), m.normal_map.as_deref()), (Some("carpet_damp_01.png"), Some("carpet_damp_01_n.png")));
        let settings = hearth_processor::TextureSettings::for_file(&dest.join("carpet_damp_01.png"));
        assert_eq!((settings.compress, settings.max_size), (false, 1024));
        assert!(said.iter().any(|s| s == "made the carpet damp 01 material"), "{said:?}");
        // Again: nothing is written over.
        import(&project, &pane.files, &o).unwrap();
        assert!(dest.join("carpet_damp_01 (2).png").is_file());
        let _ = std::fs::remove_dir_all(&src);
        let _ = std::fs::remove_dir_all(&project);
    }
}
