//! The Audio controls window (the Audio Controls Editor): a project's sound banks (`*.bank.json`): the sound files
//! by the names events use, and the events (which sounds they pick from, how loud and at what pitch, through which
//! bus, heard how far). Problems are said as they're made (an event using a sound that isn't there, a file that's
//! gone); Try it plays an event; saved atomically, never over a bank that couldn't be read.

use std::path::Path;

use hearth_audio::{SoundBank, SoundEvent};
use kira::backend::cpal::CpalBackend;

use crate::Editor;

pub struct AudioPane {
    /// The bank open, relative to the project.
    pub file: String,
    pub bank: SoundBank,
    saved: SoundBank,
    /// The bank couldn't be read: it's shown, never saved over.
    pub broken: Option<String>,
    pub picked: Option<usize>,
    pub said: Vec<String>,
    pub new_name: String,
    /// The sound device, started the first time Try it is pressed.
    player: Option<Result<hearth_audio::Audio<CpalBackend>, String>>,
}

impl AudioPane {
    pub fn new(project: &Path) -> AudioPane {
        let mut p = AudioPane { file: String::new(), bank: SoundBank::default(), saved: SoundBank::default(), broken: None, picked: None, said: Vec::new(), new_name: "sounds".into(), player: None };
        if let Some(first) = banks(project).into_iter().next() {
            p.open(project, &first);
        }
        p
    }

    pub fn open(&mut self, project: &Path, file: &str) {
        self.file = file.to_string();
        self.picked = None;
        match SoundBank::read(&project.join(file)) {
            Ok(b) => {
                self.bank = b.clone();
                self.saved = b;
                self.broken = None;
            }
            Err(e) => {
                self.bank = SoundBank::default();
                self.saved = SoundBank::default();
                self.broken = Some(e);
            }
        }
    }

    pub fn unsaved(&self) -> bool {
        self.bank != self.saved
    }

    pub fn save(&mut self, project: &Path) -> Result<(), String> {
        if self.broken.is_some() {
            return Err("this bank couldn't be read, so it isn't saved over: fix the file or make a new bank".into());
        }
        let text = serde_json::to_string_pretty(&self.bank).map_err(|e| e.to_string())? + "\n";
        hearth_save::write_atomic(&project.join(&self.file), text.as_bytes())?;
        self.saved = self.bank.clone();
        Ok(())
    }
}

/// The project's sound banks, relative to it.
pub fn banks(project: &Path) -> Vec<String> {
    walk(project, &|n| n.ends_with(".bank.json"))
}

/// The project's sound files, relative to it.
pub fn sound_files(project: &Path) -> Vec<String> {
    walk(project, &|n| [".wav", ".ogg", ".mp3", ".flac"].iter().any(|x| n.to_lowercase().ends_with(x)))
}

fn walk(project: &Path, keep: &dyn Fn(&str) -> bool) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![project.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(list) = std::fs::read_dir(&d) else { continue };
        for e in list.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if p.is_dir() {
                if !name.starts_with('.') && !matches!(name.as_str(), "Cache" | "target" | "build" | "user") {
                    stack.push(p);
                }
            } else if keep(&name) {
                out.push(p.strip_prefix(project).unwrap_or(&p).to_string_lossy().replace('\\', "/"));
            }
        }
    }
    out.sort();
    out
}

/// What's wrong with a bank (its folder is where its files are from).
pub fn problems(bank: &SoundBank, folder: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for (name, file) in &bank.sounds {
        if !folder.join(file).is_file() {
            out.push(format!("the sound \"{name}\" is {file}, which isn't there"));
        }
    }
    for (k, ev) in bank.events.iter().enumerate() {
        if ev.name.trim().is_empty() {
            out.push(format!("event {} has no name", k + 1));
        } else if bank.events.iter().filter(|o| o.name == ev.name).count() > 1 && bank.events.iter().position(|o| o.name == ev.name) == Some(k) {
            out.push(format!("two events are called \"{}\"", ev.name));
        }
        if ev.sounds.is_empty() {
            out.push(format!("\"{}\" has no sounds to pick from", ev.name));
        }
        for s in &ev.sounds {
            if !bank.sounds.contains_key(s) {
                out.push(format!("\"{}\" uses \"{s}\", which isn't one of the bank's sounds", ev.name));
            }
        }
        if ev.volume[0] > ev.volume[1] || ev.pitch[0] > ev.pitch[1] {
            out.push(format!("\"{}\": a lowest is above its highest", ev.name));
        }
    }
    out
}

/// A sound's name from its file ("sounds/step_wood_1.ogg" → "step_wood_1").
pub fn name_for(file: &str) -> String {
    Path::new(file).file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

impl Editor {
    pub(crate) fn audio_box(&mut self, ui: &mut egui::Ui) {
        let Some(mut pane) = self.audio_controls.take() else { return };
        let project = crate::hub::project_of(&self.folder).unwrap_or_else(|| self.folder.clone());
        let mixer = self.game.world.resource::<hearth_audio::Mixer>().cloned().unwrap_or_default();
        let buses: Vec<String> = mixer.buses.iter().map(|b| b.name.clone()).collect();
        let mut open = true;
        if crate::tabs::shown(ui.ctx(), "Audio controls") {
            crate::tabs::place(ui.ctx(), egui::Window::new("Audio controls").open(&mut open).default_size([760.0, 520.0]).fade_in(false), "Audio controls").show(ui.ctx(), |ui| {
                crate::tabs::fill(ui);
                // The banks.
                ui.horizontal(|ui| {
                    let list = banks(&project);
                    egui::ComboBox::from_id_salt("audio bank").selected_text(if pane.file.is_empty() { "No bank".to_string() } else { pane.file.clone() }).width(260.0).show_ui(ui, |ui| {
                        for b in &list {
                            if ui.selectable_label(pane.file == *b, b).clicked() && pane.file != *b {
                                pane.open(&project, b);
                            }
                        }
                    });
                    ui.add(egui::TextEdit::singleline(&mut pane.new_name).desired_width(100.0));
                    if ui.button("New bank").clicked() {
                        let file = format!("sounds/{}.bank.json", pane.new_name.trim().replace(' ', "-"));
                        if project.join(&file).exists() {
                            pane.said.push(format!("{file} is already there"));
                        } else {
                            pane.file = file;
                            pane.bank = SoundBank::default();
                            pane.broken = None;
                            pane.picked = None;
                            // Made at once (empty), so it's in the list straight away.
                            let r = pane.save(&project).map(|_| format!("made {}", pane.file));
                            pane.said.push(r.unwrap_or_else(|e| e));
                        }
                    }
                    let can = !pane.file.is_empty() && pane.unsaved() && pane.broken.is_none();
                    if ui.add_enabled(can, egui::Button::new("Save")).clicked() {
                        let r = pane.save(&project).map(|_| format!("saved {}", pane.file));
                        pane.said.push(r.unwrap_or_else(|e| e));
                    }
                });
                if let Some(e) = &pane.broken {
                    ui.colored_label(egui::Color32::from_rgb(0xFF, 0x8F, 0x7F), format!("{e}. It's shown empty and won't be saved over."));
                }
                if pane.file.is_empty() {
                    ui.weak("No sound banks in the project yet: make one (it's kept in sounds/).");
                    return;
                }
                let folder = project.join(&pane.file).parent().map(Path::to_path_buf).unwrap_or_else(|| project.clone());
                ui.separator();
                ui.columns(2, |cols| {
                    // The sounds: name → file.
                    let ui = &mut cols[0];
                    ui.strong("Sounds");
                    let mut gone = None;
                    for (name, file) in &pane.bank.sounds {
                        ui.horizontal(|ui| {
                            ui.label(name);
                            ui.weak(file);
                            if ui.small_button("✕").clicked() {
                                gone = Some(name.clone());
                            }
                        });
                    }
                    if let Some(n) = gone {
                        pane.bank.sounds.remove(&n);
                    }
                    let files = sound_files(&folder);
                    egui::ComboBox::from_id_salt("audio add sound").selected_text("Add a sound file…").width(240.0).show_ui(ui, |ui| {
                        for f in &files {
                            if ui.selectable_label(false, f).clicked() {
                                pane.bank.sounds.insert(name_for(f), f.clone());
                            }
                        }
                    });
                    if files.is_empty() {
                        ui.weak("No sound files beside the bank yet (.wav, .ogg, .mp3, .flac).");
                    }
                    ui.separator();
                    ui.strong("Events");
                    for (k, ev) in pane.bank.events.iter().enumerate() {
                        if ui.selectable_label(pane.picked == Some(k), if ev.name.is_empty() { "(no name)" } else { &ev.name }).clicked() {
                            pane.picked = Some(k);
                        }
                    }
                    if ui.button("Add an event").clicked() {
                        pane.bank.events.push(SoundEvent { name: format!("event {}", pane.bank.events.len() + 1), ..SoundEvent::default() });
                        pane.picked = Some(pane.bank.events.len() - 1);
                    }
                    // The event picked.
                    let ui = &mut cols[1];
                    let names: Vec<String> = pane.bank.sounds.keys().cloned().collect();
                    let Some(k) = pane.picked.filter(|&k| k < pane.bank.events.len()) else {
                        ui.weak("Pick an event, or add one.");
                        return;
                    };
                    let ev = &mut pane.bank.events[k];
                    ui.add(egui::TextEdit::singleline(&mut ev.name).hint_text("its name: footstep on wood"));
                    ui.label("Picks one of:");
                    for n in &names {
                        let mut on = ev.sounds.contains(n);
                        if ui.checkbox(&mut on, n).changed() {
                            if on {
                                ev.sounds.push(n.clone());
                            } else {
                                ev.sounds.retain(|s| s != n);
                            }
                        }
                    }
                    ui.horizontal(|ui| {
                        ui.label("Loudness (dB)");
                        ui.add(egui::DragValue::new(&mut ev.volume[0]).range(-60.0..=12.0).speed(0.2));
                        ui.label("to");
                        ui.add(egui::DragValue::new(&mut ev.volume[1]).range(-60.0..=12.0).speed(0.2));
                    });
                    ui.horizontal(|ui| {
                        ui.label("Pitch");
                        ui.add(egui::DragValue::new(&mut ev.pitch[0]).range(0.25..=4.0).speed(0.01));
                        ui.label("to");
                        ui.add(egui::DragValue::new(&mut ev.pitch[1]).range(0.25..=4.0).speed(0.01));
                    });
                    egui::ComboBox::from_label("Bus").selected_text(ev.bus.clone()).show_ui(ui, |ui| {
                        for b in &buses {
                            ui.selectable_value(&mut ev.bus, b.clone(), b);
                        }
                    });
                    ui.add(egui::Slider::new(&mut ev.range, 1.0..=500.0).logarithmic(true).text("Heard out to (m)"));
                    let event = ev.clone();
                    ui.horizontal(|ui| {
                        if ui.button("Try it").clicked() {
                            let player = pane.player.get_or_insert_with(|| hearth_audio::Audio::<CpalBackend>::new(Default::default()));
                            let said = match player {
                                Ok(a) => {
                                    let mut notes = Vec::new();
                                    for (n, f) in &pane.bank.sounds {
                                        if event.sounds.contains(n) && !a.has(n) {
                                            if let Err(e) = a.load(n, &folder.join(f)) {
                                                notes.push(e);
                                            }
                                        }
                                    }
                                    a.add_event(event.clone());
                                    match a.play_event(&event.name, glam::Vec3::ZERO, &mixer) {
                                        Ok(s) => format!("played {s}"),
                                        Err(e) => notes.into_iter().chain([e]).collect::<Vec<_>>().join("; "),
                                    }
                                }
                                Err(e) => format!("no sound here: {e}"),
                            };
                            pane.said.push(said);
                        }
                        if ui.button("Take this event away").clicked() {
                            pane.bank.events.remove(k);
                            pane.picked = None;
                        }
                    });
                });
                ui.separator();
                for p in problems(&pane.bank, &folder) {
                    ui.colored_label(egui::Color32::from_rgb(0xF0, 0xC0, 0x6A), p);
                }
                for s in pane.said.iter().rev().take(3) {
                    ui.weak(s);
                }
            });
        }
        if open {
            self.audio_controls = Some(pane);
        } else if pane.unsaved() {
            self.note(format!("{} had changes that weren't saved", pane.file));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn banks_are_found_checked_and_saved_never_over_a_broken_one() {
        let dir = std::env::temp_dir().join(format!("hearth-audio-pane-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sounds")).unwrap();
        std::fs::write(dir.join("sounds/step_wood_1.ogg"), b"x").unwrap();
        std::fs::write(dir.join("sounds/house.bank.json"), r#"{"sounds": {"step_wood_1": "step_wood_1.ogg", "gone": "gone.wav"}, "events": [{"name": "footstep", "sounds": ["step_wood_1", "creak"]}]}"#).unwrap();
        std::fs::write(dir.join("sounds/broken.bank.json"), "{ nope").unwrap();
        assert_eq!(banks(&dir), vec!["sounds/broken.bank.json".to_string(), "sounds/house.bank.json".to_string()]);
        assert_eq!(sound_files(&dir), vec!["sounds/step_wood_1.ogg".to_string()]);
        assert_eq!(name_for("sounds/step_wood_1.ogg"), "step_wood_1");
        let mut pane = AudioPane::new(&dir);
        assert!(pane.broken.is_some(), "the first is the broken one");
        assert!(pane.save(&dir).is_err());
        assert_eq!(std::fs::read_to_string(dir.join("sounds/broken.bank.json")).unwrap(), "{ nope");
        pane.open(&dir, "sounds/house.bank.json");
        let p = problems(&pane.bank, &dir.join("sounds")).join(" | ");
        assert!(p.contains("gone.wav, which isn't there") && p.contains("uses \"creak\""), "{p}");
        pane.bank.events[0].sounds.retain(|s| s != "creak");
        pane.bank.sounds.remove("gone");
        assert!(problems(&pane.bank, &dir.join("sounds")).is_empty());
        assert!(pane.unsaved());
        pane.save(&dir).unwrap();
        assert_eq!(SoundBank::read(&dir.join("sounds/house.bank.json")).unwrap(), pane.bank);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
