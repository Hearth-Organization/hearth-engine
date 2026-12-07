//! Voice Studio (HearthVoiceStudio), as approved: the project's voices (designed from a description on the Hearth
//! server), its lines by scene (Foundation intro, PA announcements, Player radio, Level 0 whispers) with who says
//! them, how, the words and whether they're made; the chosen line's recording, mood (calm, urgent, whisper, over
//! radio), speed and room, its subtitles and lip sync, where it's used; Generate again, Keep 3 takes and pick the
//! best, Generate changed lines, New voice. The lines live in `<project>/Voice/voice_lines.json`, made by the Hearth
//! helper on the owner's Hearth server (the same file and server as the helper's `voice_lines`); every edit is
//! written atomically with a backup, keeping what else is in the file, and never over a file that couldn't be read.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use crate::look;
use crate::Editor;

pub const MOODS: [&str; 4] = ["Calm", "Urgent", "Whisper", "Over radio"];
pub const ROOMS: [&str; 5] = ["Dry", "Small room", "Briefing room", "Hall", "Cavern"];
pub const SCENES: [&str; 4] = ["Foundation intro", "PA announcements", "Player radio", "Level 0 whispers"];

/// What the helper and the Hearth server said, and the work under way (shared with the thread asking).
pub struct Shared {
    pub checked: bool,
    /// Answering, with its graphics card's name (or what's wrong).
    pub server: Result<String, String>,
    /// The server's voices: (name, how it was made).
    pub voices: Vec<(String, String)>,
    pub busy: Option<String>,
    pub said: Option<String>,
    /// The lines file changed (read it again).
    pub reload: bool,
}

pub struct VoicePane {
    pub root: PathBuf,
    pub project: String,
    pub file: PathBuf,
    pub data: Value,
    /// Why the file couldn't be read (nothing is written while it's set).
    pub problem: Option<String>,
    pub scene: usize,
    pub line: Option<usize>,
    pub shared: Arc<Mutex<Shared>>,
    pub new_voice: (String, String),
    shapes: std::collections::HashMap<PathBuf, Result<(f32, Vec<f32>), String>>,
    player: Option<Result<kira::AudioManager<kira::backend::cpal::CpalBackend>, String>>,
}

impl Default for Shared {
    fn default() -> Shared {
        Shared { checked: false, server: Err("Asking the Hearth server…".into()), voices: Vec::new(), busy: None, said: None, reload: false }
    }
}

/// The digest the helper keeps of what a line was made from (so a changed line is known).
pub fn digest(line: &Value) -> String {
    let s = |k: &str| line[k].as_str().unwrap_or("").to_string();
    let speed = line["speed"].as_f64().or_else(|| line["speed"].as_str().and_then(|t| t.parse().ok())).unwrap_or(1.0);
    let room = line["room"].as_i64().or_else(|| line["room"].as_f64().map(|f| f as i64)).unwrap_or(0);
    let key = format!("{}|{}|{}|{speed:.2}|{room}", s("text"), s("voice"), s("mood"));
    sha1_smol::Sha1::from(key.as_bytes()).digest().to_string()[..12].to_string()
}

/// "Made 3.2 s", "Changed", "Not made yet".
pub fn state(line: &Value, folder: &Path) -> (String, bool) {
    let made = &line["made"];
    let file = made["file"].as_str().map(|f| folder.join(f));
    match (made["hash"].as_str(), file) {
        (Some(h), Some(f)) if f.is_file() && h == digest(line) => (format!("Made {:.1} s", made["seconds"].as_f64().unwrap_or(0.0)), false),
        (Some(_), Some(f)) if f.is_file() => ("Changed".into(), true),
        _ => ("Not made yet".into(), true),
    }
}

/// The helper's local address and key (from `~/.config/hearth-engine/agent.json`, which only this user can read).
fn helper_address() -> Result<(u64, String), String> {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let base = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".config"));
    let text = std::fs::read_to_string(base.join("hearth-engine/agent.json")).map_err(|_| "the Hearth helper isn't running".to_string())?;
    let v: Value = serde_json::from_str(&text).map_err(|_| "the Hearth helper's address can't be read".to_string())?;
    Ok((v["port"].as_u64().unwrap_or(47830), v["token"].as_str().unwrap_or("").to_string()))
}

/// Asks the Hearth helper to do something for the project (it reaches the Hearth server).
pub fn ask_helper(op: &str, project: &Path, args: &Value, seconds: u64) -> Result<Value, String> {
    let (port, token) = helper_address()?;
    // The key goes in a file only this user can read, not on the command line.
    let headers = std::env::temp_dir().join(format!("hearth-editor-helper-{}.txt", std::process::id()));
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new().create(true).write(true).truncate(true).mode(0o600).open(&headers).map_err(|e| e.to_string())?;
        writeln!(f, "X-Hearth-Token: {token}\nX-Hearth-Project: {}\nContent-Type: application/json", project.display()).map_err(|e| e.to_string())?;
    }
    let body = args.to_string();
    let out = std::process::Command::new("curl")
        .args(["-sS", "-m", &seconds.to_string(), "-X", "POST", "-H", &format!("@{}", headers.display()), "--data-binary", &body, &format!("http://127.0.0.1:{port}/{op}")])
        .output();
    let _ = std::fs::remove_file(&headers);
    let out = out.map_err(|e| format!("curl: {e}"))?;
    if !out.status.success() {
        return Err("the Hearth helper isn't answering".into());
    }
    let v: Value = serde_json::from_slice(&out.stdout).map_err(|_| "the Hearth helper's answer can't be read".to_string())?;
    match v["error"].as_str() {
        Some(e) => Err(e.to_string()),
        None => Ok(v),
    }
}

impl VoicePane {
    pub fn new(folder: &Path) -> VoicePane {
        let root = crate::hub::project_of(folder).unwrap_or_else(|| folder.to_path_buf());
        let project = std::fs::read_to_string(root.join("project.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| v["project_name"].as_str().map(str::to_string)).unwrap_or_else(|| "The project".into());
        let file = root.join("Voice").join("voice_lines.json");
        let mut p = VoicePane { root, project, file, data: json!({}), problem: None, scene: 0, line: None, shared: Default::default(), new_voice: (String::new(), String::new()), shapes: Default::default(), player: None };
        p.read();
        p
    }

    /// Reads the lines file (the backup when it's broken; nothing is written while neither can be read).
    pub fn read(&mut self) {
        match hearth_save::load(&self.file) {
            hearth_save::Loaded::Good(v) | hearth_save::Loaded::FromBackup(v) => {
                self.data = v;
                self.problem = None;
            }
            hearth_save::Loaded::Missing => {
                self.data = json!({});
                self.problem = None;
            }
            hearth_save::Loaded::Broken(why) => self.problem = Some(why),
        }
        if !self.data["scenes"].as_array().is_some_and(|a| !a.is_empty()) {
            self.data["scenes"] = json!(SCENES.iter().map(|n| json!({"name": n, "lines": []})).collect::<Vec<_>>());
        }
        self.shapes.clear();
    }

    /// Writes the file as it is now (atomically, the old one kept as the backup).
    pub fn write(&mut self) -> Result<(), String> {
        if let Some(p) = &self.problem {
            return Err(format!("the lines file can't be read, so it's left as it is: {p}"));
        }
        let text = serde_json::to_string_pretty(&self.data).map_err(|e| e.to_string())? + "\n";
        hearth_save::write_atomic(&self.file, text.as_bytes())
    }

    pub fn scenes(&self) -> Vec<String> {
        self.data["scenes"].as_array().map(|a| a.iter().map(|s| s["name"].as_str().unwrap_or("").to_string()).collect()).unwrap_or_default()
    }

    pub fn lines(&self, scene: usize) -> Vec<Value> {
        self.data["scenes"][scene]["lines"].as_array().cloned().unwrap_or_default()
    }

    pub fn all_lines(&self) -> usize {
        (0..self.scenes().len()).map(|s| self.lines(s).len()).sum()
    }

    /// Every line not made from what it says now, by scene: (scene, ids).
    pub fn changed(&self) -> Vec<(String, Vec<Value>)> {
        let folder = self.file.parent().unwrap_or(Path::new(".")).to_path_buf();
        self.scenes().into_iter().enumerate().filter_map(|(k, name)| {
            let lines: Vec<Value> = self.lines(k).into_iter().filter(|l| state(l, &folder).1 && !l["text"].as_str().unwrap_or("").trim().is_empty()).collect();
            (!lines.is_empty()).then_some((name, lines))
        }).collect()
    }

    fn set(&mut self, scene: usize, line: usize, key: &str, v: Value) {
        if let Some(l) = self.data["scenes"][scene]["lines"].get_mut(line) {
            l[key] = v;
        }
    }

    /// Adds a line to the scene: the next number, said by the last line's voice.
    pub fn add_line(&mut self, scene: usize) -> usize {
        let lines = self.lines(scene);
        let id = lines.iter().filter_map(|l| l["id"].as_i64().or_else(|| l["id"].as_str().and_then(|s| s.parse().ok()))).max().unwrap_or(0) + 1;
        let last = lines.last().cloned().unwrap_or(json!({}));
        let line = json!({"id": id, "who": last["who"].as_str().unwrap_or("Someone"), "voice": last["voice"].as_str().unwrap_or(""), "text": "", "mood": "Calm", "speed": 1.0, "room": 0, "usedIn": ""});
        if let Some(a) = self.data["scenes"][scene]["lines"].as_array_mut() {
            a.push(line);
            a.len() - 1
        } else {
            self.data["scenes"][scene]["lines"] = json!([line]);
            0
        }
    }

    /// Asks the server what it has (in the background).
    pub fn check(&self) {
        let shared = self.shared.clone();
        let root = self.root.clone();
        std::thread::spawn(move || {
            let answer = ask_helper("voice_status", &root, &json!({}), 40);
            let mut s = shared.lock().unwrap_or_else(|e| e.into_inner());
            s.checked = true;
            match answer {
                Ok(v) => {
                    let health = &v["health"];
                    let gpu = health["gpu"].as_str().or(health["device"].as_str()).unwrap_or("").to_string();
                    s.server = if v["health_code"].as_u64() == Some(200) { Ok(gpu) } else if v["server"].as_str().unwrap_or("").is_empty() { Err("Voice Studio has no Hearth server set".into()) } else { Err(format!("the Hearth server isn't answering at {}", v["server"].as_str().unwrap_or(""))) };
                    s.voices = v["voices"].as_array().map(|a| a.iter().map(|x| (x["name"].as_str().or(x.as_str()).unwrap_or("").to_string(), x["kind"].as_str().or(x["how"].as_str()).unwrap_or("designed").to_string())).filter(|(n, _)| !n.is_empty()).collect()).unwrap_or_default();
                }
                Err(e) => s.server = Err(e),
            }
        });
    }

    /// Makes lines on the server (in the background); `takes` > 1 keeps each take beside the line to pick from.
    pub fn generate(&self, batches: Vec<(String, Vec<Value>)>, remake: bool, takes: u32) {
        let shared = self.shared.clone();
        let root = self.root.clone();
        let folder = self.file.parent().unwrap_or(Path::new(".")).to_path_buf();
        let n: usize = batches.iter().map(|(_, l)| l.len()).sum();
        if let Ok(mut s) = shared.lock() {
            s.busy = Some(if takes > 1 { format!("Making {takes} takes…") } else { format!("Making {n} line{}…", if n == 1 { "" } else { "s" }) });
            s.said = None;
        }
        std::thread::spawn(move || {
            let mut made = 0;
            let mut failed: Vec<String> = Vec::new();
            for take in 1..=takes.max(1) {
                for (scene, lines) in &batches {
                    match ask_helper("voice_lines", &root, &json!({"scene": scene, "lines": lines, "remake": remake || take > 1}), 900) {
                        Ok(v) => {
                            made += v["made"].as_array().map(|a| a.len()).unwrap_or(0);
                            failed.extend(v["failed"].as_array().into_iter().flatten().map(|f| f["error"].as_str().unwrap_or("").chars().take(120).collect::<String>()));
                            // A take kept beside the line (line.take2.wav).
                            if takes > 1 {
                                let data: Value = std::fs::read_to_string(folder.join("voice_lines.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({}));
                                for l in lines {
                                    let file = data["scenes"].as_array().into_iter().flatten().filter(|s| s["name"].as_str() == Some(scene)).flat_map(|s| s["lines"].as_array().cloned().unwrap_or_default()).find(|x| x["id"] == l["id"]).and_then(|x| x["made"]["file"].as_str().map(str::to_string));
                                    if let Some(f) = file {
                                        let from = folder.join(&f);
                                        let _ = std::fs::copy(&from, from.with_extension(format!("take{take}.wav")));
                                    }
                                }
                            }
                        }
                        Err(e) => failed.push(e),
                    }
                }
            }
            let mut s = shared.lock().unwrap_or_else(|e| e.into_inner());
            s.busy = None;
            s.reload = true;
            s.said = Some(if failed.is_empty() { format!("Made {made} line{}.", if made == 1 { "" } else { "s" }) } else { format!("{made} made; {} couldn't be: {}", failed.len(), failed[0]) });
        });
    }

    fn shape(&mut self, path: &Path) -> Option<(f32, Vec<f32>)> {
        self.shapes.entry(path.to_path_buf()).or_insert_with(|| crate::mixer_pane::waveform(path, 160)).as_ref().ok().cloned()
    }

    fn play(&mut self, path: &Path) -> Result<(), String> {
        let m = self.player.get_or_insert_with(|| kira::AudioManager::<kira::backend::cpal::CpalBackend>::new(Default::default()).map_err(|_| "there's no sound device here".to_string()));
        let m = m.as_mut().map_err(|e| e.clone())?;
        let data = kira::sound::static_sound::StaticSoundData::from_file(path).map_err(|e| format!("can't read {}: {e}", path.display()))?;
        m.play(data).map(|_| ()).map_err(|e| format!("it wouldn't play: {e:?}"))
    }
}

fn tile(ui: &mut egui::Ui, initial: &str, name: &str, how: &str, on: bool) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 52.0), egui::Sense::click());
    ui.painter().rect_filled(r, egui::CornerRadius::same(10), if on { look::TEXT } else if resp.hovered() { look::RAISED } else { look::CARD });
    let c = r.left_center() + egui::vec2(24.0, 0.0);
    ui.painter().circle_filled(c, 15.0, if on { look::EMBER } else { look::RAISED });
    ui.painter().text(c, egui::Align2::CENTER_CENTER, initial, egui::FontId::new(13.0, egui::FontFamily::Name("Geist Medium".into())), if on { look::ON_EMBER } else { look::TEXT });
    ui.painter().text(r.left_center() + egui::vec2(48.0, -8.0), egui::Align2::LEFT_CENTER, name, egui::FontId::proportional(13.0), if on { look::ON_EMBER } else { look::TEXT });
    ui.painter().text(r.left_center() + egui::vec2(48.0, 9.0), egui::Align2::LEFT_CENTER, how, egui::FontId::proportional(11.0), look::DIM);
    resp
}

impl Editor {
    pub(crate) fn voice_box(&mut self, ui: &mut egui::Ui) {
        let Some(mut pane) = self.voice.take() else { return };
        let mut close = false;
        if crate::tabs::shown(ui.ctx(), "Voice Studio") {
            crate::tabs::place(ui.ctx(), egui::Window::new("Voice Studio").title_bar(false).default_size([1580.0, 880.0]).fade_in(false), "Voice Studio").show(ui.ctx(), |ui| {
                crate::tabs::fill(ui);
                ui.set_min_size(egui::vec2(1100.0, 640.0));
                close = voice_ui(&mut pane, ui);
            });
        }
        if let Some(n) = pane.shared.lock().ok().and_then(|mut s| s.said.take()) {
            self.note(format!("Voice Studio: {n}"));
        }
        if !close {
            self.voice = Some(pane);
        }
    }
}

/// The window; true when it's closed.
fn voice_ui(pane: &mut VoicePane, ui: &mut egui::Ui) -> bool {
    let mut close = false;
    if !pane.shared.lock().map(|s| s.checked).unwrap_or(true) {
        if let Ok(mut s) = pane.shared.lock() {
            s.checked = true;
        }
        pane.check();
    }
    let reload = pane.shared.lock().map(|mut s| std::mem::take(&mut s.reload)).unwrap_or(false);
    if reload {
        pane.read();
    }
    let (server, voices, busy) = pane.shared.lock().map(|s| (s.server.clone(), s.voices.clone(), s.busy.clone())).unwrap_or((Err("".into()), Vec::new(), None));
    if busy.is_some() {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
    }
    let folder = pane.file.parent().unwrap_or(Path::new(".")).to_path_buf();
    let changed = pane.changed();
    let n_changed: usize = changed.iter().map(|(_, l)| l.len()).sum();
    let mut dirty = false;
    // The top: the microphone, Voice Studio and the project; the server; New voice; Generate changed lines.
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::hover());
        ui.painter().rect_filled(r, egui::CornerRadius::same(9), look::EMBER);
        let c = r.center();
        ui.painter().rect_filled(egui::Rect::from_center_size(c - egui::vec2(0.0, 3.0), egui::vec2(6.0, 10.0)), egui::CornerRadius::same(3), look::ON_EMBER);
        ui.painter().line_segment([c + egui::vec2(0.0, 4.0), c + egui::vec2(0.0, 8.0)], egui::Stroke::new(1.6, look::ON_EMBER));
        ui.vertical(|ui| {
            ui.label(egui::RichText::new("Voice Studio").strong().color(look::TEXT));
            ui.label(egui::RichText::new(format!("{} · {} lines, {} voices", pane.project, pane.all_lines(), voices.len())).small().color(look::DIM));
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add(look::pill_button("Close")).clicked() {
                close = true;
            }
            let can = server.is_ok() && busy.is_none() && n_changed > 0;
            let why = if busy.is_some() { "Already making lines" } else if server.is_err() { "The Hearth server isn't answering" } else { "Every line is made from what it says now" };
            if ui.add_enabled(can, look::ember_button(&format!("Generate changed lines ({n_changed})"))).on_disabled_hover_text(why).clicked() {
                pane.generate(changed.clone(), false, 1);
            }
            let nv = ui.add_enabled(server.is_ok(), look::pill_button("New voice")).on_disabled_hover_text("Voices are made on the Hearth server, which isn't answering");
            egui::Popup::menu(&nv).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                ui.set_width(300.0);
                ui.label("Its name");
                ui.text_edit_singleline(&mut pane.new_voice.0);
                ui.label("What it sounds like");
                ui.add(egui::TextEdit::multiline(&mut pane.new_voice.1).hint_text("a tired older man, low, careful, slight Norwegian accent").desired_rows(3));
                let ready = !pane.new_voice.0.trim().is_empty() && !pane.new_voice.1.trim().is_empty();
                if ui.add_enabled(ready, look::ember_button("Design it")).clicked() {
                    let (name, description) = pane.new_voice.clone();
                    let shared = pane.shared.clone();
                    let root = pane.root.clone();
                    if let Ok(mut s) = shared.lock() {
                        s.busy = Some(format!("Designing {name}…"));
                    }
                    std::thread::spawn(move || {
                        let answer = ask_helper("voice_design", &root, &json!({"name": name, "description": description}), 320);
                        let mut s = shared.lock().unwrap_or_else(|e| e.into_inner());
                        s.busy = None;
                        s.checked = false;
                        s.said = Some(match answer {
                            Ok(v) if v["ok"].as_bool() == Some(true) => format!("{name} is ready."),
                            Ok(v) => format!("{name} couldn't be made: {}", v["answer"]),
                            Err(e) => format!("{name} couldn't be made: {e}"),
                        });
                    });
                    pane.new_voice = (String::new(), String::new());
                    ui.close();
                }
            });
            // The server's state.
            let (words, colour, dot) = match &server {
                Ok(gpu) if gpu.is_empty() => ("Voice Studio on your Hearth server".to_string(), look::GOOD_TEXT, look::GOOD),
                Ok(gpu) => (format!("Voice Studio on your Hearth server · {gpu}"), look::GOOD_TEXT, look::GOOD),
                Err(e) => (format!("{e}: try again"), look::BAD, look::BAD),
            };
            let words = busy.clone().unwrap_or(words);
            let g = ui.painter().layout_no_wrap(words, egui::FontId::proportional(12.5), colour);
            let (r, resp) = ui.allocate_exact_size(g.size() + egui::vec2(36.0, 14.0), egui::Sense::click());
            ui.painter().rect_filled(r, egui::CornerRadius::same(14), egui::Color32::from_rgb(0x1A, 0x24, 0x1A));
            ui.painter().circle_filled(r.left_center() + egui::vec2(14.0, 0.0), 3.5, dot);
            ui.painter().galley(r.min + egui::vec2(26.0, 7.0), g, colour);
            if resp.on_hover_text("Ask the Hearth server again").clicked() {
                if let Ok(mut s) = pane.shared.lock() {
                    s.checked = false;
                    s.server = Err("Asking the Hearth server…".into());
                }
            }
        });
    });
    if let Some(p) = &pane.problem {
        ui.label(egui::RichText::new(format!("The lines file can't be read, so nothing is changed in it: {p}")).color(look::BAD));
    }
    ui.add_space(8.0);
    let h = ui.available_height().min(ui.ctx().content_rect().height() - 130.0).max(420.0);
    let side_w = 252.0;
    let right_w = 326.0;
    let middle_w = (ui.available_width() - side_w - right_w - 24.0).max(360.0);
    let scenes = pane.scenes();
    pane.scene = pane.scene.min(scenes.len().saturating_sub(1));
    let lines = pane.lines(pane.scene);
    if pane.line.is_some_and(|l| l >= lines.len()) {
        pane.line = None;
    }
    let editable = busy.is_none() && pane.problem.is_none();
    let mut play: Option<PathBuf> = None;
    let mut regenerate: Option<(u32, Value)> = None;
    ui.horizontal_top(|ui| {
        // Voices.
        look::card().show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width(side_w - 26.0);
                ui.set_min_height(h - 26.0);
                ui.label(egui::RichText::new("Voices").strong().color(look::TEXT));
                ui.add_space(6.0);
                let chosen_voice = pane.line.and_then(|l| lines.get(l)).and_then(|l| l["voice"].as_str().map(str::to_string));
                for (name, how) in &voices {
                    let initial = name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
                    let on = chosen_voice.as_deref() == Some(name.as_str());
                    let r = tile(ui, &initial, name, how, on).on_hover_text("Give the chosen line this voice");
                    if r.clicked() && editable {
                        if let Some(l) = pane.line {
                            pane.set(pane.scene, l, "voice", json!(name));
                            dirty = true;
                        }
                    }
                    ui.add_space(4.0);
                }
                if voices.is_empty() {
                    ui.label(egui::RichText::new(if server.is_ok() { "No voices yet: New voice designs one." } else { "The voices are on the Hearth server." }).color(look::DIM));
                }
                ui.add_space(6.0);
                ui.separator();
                ui.label(egui::RichText::new("Voices are designed from a description, or cloned from a recording you have the rights to.").small().color(look::DIM));
            });
        });
        // Lines.
        ui.vertical(|ui| {
            ui.set_width(middle_w);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Lines").strong().color(look::TEXT));
                for (k, name) in scenes.iter().enumerate() {
                    let on = k == pane.scene;
                    let b = egui::Button::new(egui::RichText::new(name).color(if on { look::ON_EMBER } else { look::TEXT })).fill(if on { look::TEXT } else { look::PANEL }).stroke(egui::Stroke::new(1.0, look::LINE)).corner_radius(egui::CornerRadius::same(14)).min_size(egui::vec2(0.0, 30.0));
                    if ui.add(b).clicked() {
                        pane.scene = k;
                        pane.line = None;
                    }
                }
            });
            ui.add_space(8.0);
            egui::Frame::new().fill(look::PANEL).stroke(egui::Stroke::new(1.0, look::LINE)).corner_radius(egui::CornerRadius::same(12)).inner_margin(egui::Margin::same(12)).show(ui, |ui| {
                ui.set_width(middle_w - 24.0);
                ui.set_min_height(h - 74.0);
                egui::ScrollArea::vertical().id_salt("voice lines").max_height(h - 120.0).show(ui, |ui| {
                    for (k, l) in lines.iter().enumerate() {
                        let on = pane.line == Some(k);
                        let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 58.0), egui::Sense::click());
                        if on {
                            ui.painter().rect_filled(r, egui::CornerRadius::same(8), look::PICKED);
                        } else if resp.hovered() {
                            ui.painter().rect_filled(r, egui::CornerRadius::same(8), look::RAISED);
                        }
                        let made = l["made"]["file"].as_str().map(|f| folder.join(f)).filter(|f| f.is_file());
                        let pc = r.left_center() + egui::vec2(24.0, 0.0);
                        let pr = ui.interact(egui::Rect::from_center_size(pc, egui::vec2(30.0, 30.0)), ui.scope_id().with(("play line", k)), if made.is_some() { egui::Sense::click() } else { egui::Sense::hover() });
                        ui.painter().circle_filled(pc, 15.0, look::RAISED);
                        ui.painter().add(egui::Shape::convex_polygon(vec![pc + egui::vec2(-3.5, -5.5), pc + egui::vec2(6.0, 0.0), pc + egui::vec2(-3.5, 5.5)], if made.is_some() { look::TEXT } else { look::FAINT }, egui::Stroke::NONE));
                        let pr = if made.is_some() { pr.on_hover_text("Play it") } else { pr.on_hover_text("Not made yet: Generate makes it") };
                        if pr.clicked() {
                            play = made.clone();
                        }
                        ui.painter().text(r.left_center() + egui::vec2(52.0, -8.0), egui::Align2::LEFT_CENTER, l["who"].as_str().unwrap_or("Someone"), egui::FontId::new(13.0, egui::FontFamily::Name("Geist Medium".into())), look::TEXT);
                        ui.painter().text(r.left_center() + egui::vec2(52.0, 9.0), egui::Align2::LEFT_CENTER, l["mood"].as_str().unwrap_or("Calm"), egui::FontId::proportional(11.0), look::DIM);
                        let (st, todo) = state(l, &folder);
                        ui.painter().text(r.right_center() - egui::vec2(14.0, 0.0), egui::Align2::RIGHT_CENTER, &st, egui::FontId::proportional(12.5), if todo { look::EMBER_TEXT } else { look::GOOD_TEXT });
                        let text = ui.painter().layout(l["text"].as_str().unwrap_or("").to_string(), egui::FontId::proportional(13.0), look::TEXT, (r.width() - 330.0).max(120.0));
                        ui.painter().galley(egui::pos2(r.left() + 190.0, r.center().y - text.size().y / 2.0), text, look::TEXT);
                        if resp.clicked() {
                            pane.line = Some(k);
                        }
                    }
                    ui.add_space(8.0);
                    if ui.add_enabled(editable, look::pill_button("Add a line")).on_disabled_hover_text("Wait for the lines being made").clicked() {
                        pane.line = Some(pane.add_line(pane.scene));
                        dirty = true;
                    }
                });
            });
        });
        // The chosen line.
        look::card().show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width(right_w - 26.0);
                ui.set_min_height(h - 26.0);
                let Some(k) = pane.line else {
                    ui.label(egui::RichText::new("Choose a line to hear it and change how it's said.").color(look::DIM));
                    return;
                };
                let scene = pane.scene;
                let l = lines[k].clone();
                let id = l["id"].as_i64().map(|i| i.to_string()).or_else(|| l["id"].as_str().map(str::to_string)).unwrap_or_default();
                ui.label(egui::RichText::new(format!("{}, line {id}", l["who"].as_str().unwrap_or("Someone"))).size(16.0).strong().color(look::TEXT));
                ui.add_space(6.0);
                // Its recording.
                let made = l["made"]["file"].as_str().map(|f| folder.join(f)).filter(|f| f.is_file());
                let (wr, wresp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 64.0), egui::Sense::click());
                ui.painter().rect_filled(wr, egui::CornerRadius::same(8), look::CARD);
                match made.as_ref().and_then(|f| pane.shape(f)) {
                    Some((_, peaks)) => {
                        let step = wr.width() / peaks.len().max(1) as f32;
                        for (i, p) in peaks.iter().enumerate() {
                            let x = wr.left() + step * (i as f32 + 0.5);
                            let hh = (p * (wr.height() - 12.0) / 2.0).max(1.0);
                            ui.painter().line_segment([egui::pos2(x, wr.center().y - hh), egui::pos2(x, wr.center().y + hh)], egui::Stroke::new(1.0, look::SOFT));
                        }
                    }
                    None => {
                        ui.painter().text(wr.center(), egui::Align2::CENTER_CENTER, if made.is_some() { "Can't be read" } else { "Not made yet" }, egui::FontId::proportional(12.0), look::DIM);
                    }
                }
                if wresp.on_hover_text("Play it").clicked() {
                    play = made.clone();
                }
                ui.add_space(8.0);
                // What it says.
                let mut text = l["text"].as_str().unwrap_or("").to_string();
                if ui.add_enabled(editable, egui::TextEdit::multiline(&mut text).desired_rows(2).desired_width(f32::INFINITY).hint_text("What they say")).changed() {
                    pane.set(scene, k, "text", json!(text));
                    dirty = true;
                }
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    for m in MOODS {
                        let on = l["mood"].as_str().unwrap_or("Calm") == m;
                        let b = egui::Button::new(egui::RichText::new(m).color(if on { look::ON_EMBER } else { look::TEXT })).fill(if on { look::TEXT } else { look::PANEL }).stroke(egui::Stroke::new(1.0, look::LINE)).corner_radius(egui::CornerRadius::same(13));
                        if ui.add_enabled(editable, b).clicked() {
                            pane.set(scene, k, "mood", json!(m));
                            dirty = true;
                        }
                    }
                });
                ui.add_space(6.0);
                let mut speed = l["speed"].as_f64().unwrap_or(1.0) as f32;
                let mut room = l["room"].as_i64().unwrap_or(0) as f32;
                let w = ui.available_width();
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Speed").color(look::SOFT));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(egui::RichText::new(format!("{speed:.2}×")).monospace().color(look::TEXT)));
                });
                ui.spacing_mut().slider_width = w;
                let s = ui.add_enabled(editable, egui::Slider::new(&mut speed, 0.6..=1.4).show_value(false).trailing_fill(true));
                if s.drag_stopped() || (s.changed() && !s.dragged()) {
                    pane.set(scene, k, "speed", json!((speed * 100.0).round() / 100.0));
                    dirty = true;
                }
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Room").color(look::SOFT));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(egui::RichText::new(ROOMS[(room as usize).min(4)]).monospace().color(look::TEXT)));
                });
                let s = ui.add_enabled(editable, egui::Slider::new(&mut room, 0.0..=4.0).step_by(1.0).show_value(false).trailing_fill(true));
                if s.drag_stopped() || (s.changed() && !s.dragged()) {
                    pane.set(scene, k, "room", json!(room as i64));
                    dirty = true;
                }
                ui.add_space(6.0);
                let subtitles = l["made"]["subtitles"].as_str().map(|f| folder.join(f)).is_some_and(|f| f.is_file());
                let lipsync = l["made"]["lipsync"].as_str().is_some_and(|s| !s.is_empty());
                for (what, value, good) in [("Subtitles", if subtitles { "Made" } else { "Not made" }, subtitles), ("Lip sync", if lipsync { "Made" } else { "Not made" }, lipsync), ("Used in", l["usedIn"].as_str().filter(|s| !s.is_empty()).unwrap_or("Nowhere yet"), true)] {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(what).color(look::DIM));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(egui::RichText::new(value).color(if what == "Used in" { look::TEXT } else if good { look::GOOD_TEXT } else { look::SOFT })));
                    });
                }
                // Takes kept beside it: pick the best.
                if let Some(f) = &made {
                    let takes: Vec<PathBuf> = (1..=3).map(|t| f.with_extension(format!("take{t}.wav"))).filter(|p| p.is_file()).collect();
                    if !takes.is_empty() {
                        ui.add_space(6.0);
                        ui.label(egui::RichText::new("Takes").strong().color(look::TEXT));
                        for (t, p) in takes.iter().enumerate() {
                            ui.horizontal(|ui| {
                                if ui.button(format!("Play take {}", t + 1)).clicked() {
                                    play = Some(p.clone());
                                }
                                if ui.add_enabled(editable, egui::Button::new("Use this one")).clicked() {
                                    if let Err(e) = std::fs::copy(p, f) {
                                        if let Ok(mut s) = pane.shared.lock() {
                                            s.said = Some(format!("couldn't use take {}: {e}", t + 1));
                                        }
                                    }
                                    pane.shapes.clear();
                                }
                            });
                        }
                    }
                }
                ui.add_space((ui.available_height() - 84.0).max(8.0));
                let full = egui::vec2(ui.available_width(), 34.0);
                let can = server.is_ok() && editable && !l["text"].as_str().unwrap_or("").trim().is_empty();
                let why = if !editable { "Wait for the lines being made" } else if server.is_err() { "The Hearth server isn't answering" } else { "Write what they say first" };
                if ui.add_enabled(can, look::ember_button("Generate again").min_size(full)).on_disabled_hover_text(why).clicked() {
                    regenerate = Some((1, l.clone()));
                }
                if ui.add_enabled(can, look::pill_button("Keep 3 takes, pick the best").min_size(full)).on_disabled_hover_text(why).clicked() {
                    regenerate = Some((3, l.clone()));
                }
            });
        });
    });
    if dirty {
        if let Err(e) = pane.write() {
            if let Ok(mut s) = pane.shared.lock() {
                s.said = Some(e);
            }
        }
    }
    if let Some((takes, line)) = regenerate {
        let scene = scenes.get(pane.scene).cloned().unwrap_or_default();
        pane.generate(vec![(scene, vec![line])], true, takes);
    }
    if let Some(f) = play {
        if let Err(e) = pane.play(&f) {
            if let Ok(mut s) = pane.shared.lock() {
                s.said = Some(e);
            }
        }
    }
    close
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_kept_and_changed_ones_found() {
        let dir = std::env::temp_dir().join(format!("hearth-voice-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Voice/foundation-intro")).unwrap();
        std::fs::write(dir.join("project.json"), r#"{"project_name": "Noclip Protocol"}"#).unwrap();
        let line = json!({"id": 3, "who": "Director Halvorsen", "voice": "halvorsen", "text": "We call it Level 0.", "mood": "Calm", "speed": 0.95, "room": 2, "usedIn": "Terminal, intro"});
        let mut made = line.clone();
        made["made"] = json!({"hash": digest(&line), "file": "foundation-intro/3.wav", "seconds": 3.2, "subtitles": "foundation-intro/3.srt", "lipsync": ""});
        std::fs::write(dir.join("Voice/foundation-intro/3.wav"), b"RIFF").unwrap();
        std::fs::write(dir.join("Voice/voice_lines.json"), json!({"scenes": [{"name": "Foundation intro", "lines": [made]}], "kept": "yes"}).to_string()).unwrap();
        let mut p = VoicePane::new(&dir);
        assert_eq!(p.project, "Noclip Protocol");
        assert_eq!(p.all_lines(), 1);
        assert_eq!(state(&p.lines(0)[0], &dir.join("Voice")), ("Made 3.2 s".to_string(), false));
        assert!(p.changed().is_empty());
        p.set(0, 0, "text", json!("We call it Level 0. Yellow rooms."));
        assert_eq!(state(&p.lines(0)[0], &dir.join("Voice")).0, "Changed");
        assert_eq!(p.changed()[0].1.len(), 1);
        let k = p.add_line(0);
        assert_eq!(p.lines(0)[k]["id"], 4);
        p.write().unwrap();
        let back: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("Voice/voice_lines.json")).unwrap()).unwrap();
        assert_eq!(back["kept"], "yes", "what else is in the file is kept");
        // A broken file is never written over.
        std::fs::write(dir.join("Voice/voice_lines.json"), "{ nope").unwrap();
        std::fs::remove_file(dir.join("Voice/voice_lines.json.bak")).ok();
        let mut q = VoicePane::new(&dir);
        assert!(q.problem.is_some() || q.all_lines() > 0);
        if q.problem.is_some() {
            assert!(q.write().is_err());
            assert_eq!(std::fs::read_to_string(dir.join("Voice/voice_lines.json")).unwrap(), "{ nope");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
