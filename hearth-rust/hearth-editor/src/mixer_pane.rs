//! Audio and mixing (HearthAudioPane), as approved: every sound in the level and how loud it plays. The mixer: the
//! master and each bus with its fader (saved with the level) and how busy it is; the sounds (each Emitter's sound
//! and each sound event from the project's banks): where they play from, their bus, how loud, and whether they're
//! playing, waiting, or silent (asked to play but never heard); the picked sound's waveform, length, where it plays
//! from, 3D or not, and why it can't be heard. While the level plays in the view the editor plays its sound too.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use hearth_audio::{Emitter, Mixer, SoundBank};

use crate::look;
use crate::Editor;

/// A row in Sounds.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// The library names it plays (an event's few, or an Emitter's one).
    pub sounds: Vec<String>,
    /// "step_carpet_1 to 4", "level0_hum".
    pub name: String,
    /// "Footsteps" (an event), "Player, loops", "49 lights, loops".
    pub from: String,
    pub bus: String,
    /// Decibels.
    pub volume: f32,
    /// Heard to (metres).
    pub range: f32,
    pub event: bool,
    pub entities: Vec<hearth_world::Entity>,
}

/// "step_carpet_1", "step_carpet_4" → "step_carpet_1 to 4".
pub fn short_names(sounds: &[String]) -> String {
    match sounds {
        [] => String::new(),
        [one] => one.clone(),
        [first, .., last] => {
            let common = first.chars().zip(last.chars()).take_while(|(a, b)| a == b).count();
            let tail = &last[last.char_indices().nth(common).map(|(i, _)| i).unwrap_or(last.len())..];
            if common > 0 && !tail.is_empty() {
                format!("{first} to {tail}")
            } else {
                format!("{first} and {} more", sounds.len() - 1)
            }
        }
    }
}

/// Decibels as a share of full loudness ("55%").
pub fn percent(db: f32) -> String {
    format!("{:.0}%", 10f32.powf(db / 20.0) * 100.0)
}

/// The level's sounds: each Emitter sound (grouped) and each event in the project's banks.
pub fn rows(w: &hearth_world::World, banks: &[(PathBuf, SoundBank)]) -> Vec<Row> {
    let mut out: Vec<Row> = Vec::new();
    for (e, em) in w.query::<Emitter>() {
        match out.iter_mut().find(|r| !r.event && r.sounds == [em.sound.clone()] && r.bus == em.bus) {
            Some(r) => r.entities.push(e),
            None => out.push(Row { sounds: vec![em.sound.clone()], name: em.sound.clone(), from: String::new(), bus: em.bus.clone(), volume: em.volume, range: em.range, event: false, entities: vec![e] }),
        }
    }
    for r in out.iter_mut() {
        let looping = r.entities.iter().any(|e| w.get::<Emitter>(*e).is_some_and(|em| em.looping));
        let who = match r.entities.as_slice() {
            [one] => w.get::<hearth_world::Name>(*one).map(|n| n.0.clone()).unwrap_or_else(|| "1 thing".into()),
            many => format!("{} things", many.len()),
        };
        r.from = if looping { format!("{who}, loops") } else { who };
    }
    for (_, bank) in banks {
        for ev in &bank.events {
            out.push(Row { sounds: ev.sounds.clone(), name: short_names(&ev.sounds), from: ev.name.clone(), bus: ev.bus.clone(), volume: (ev.volume[0] + ev.volume[1]) / 2.0, range: ev.range, event: true, entities: Vec::new() });
        }
    }
    out
}

/// What's playing, waiting or silent, and its colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Playing,
    Waiting,
    Silent,
}

pub fn state_of(row: &Row, stats: &std::collections::BTreeMap<String, hearth_audio::SoundStat>, playing: bool) -> State {
    let (asked, heard) = row.sounds.iter().filter_map(|s| stats.get(s)).fold((0, 0), |(a, h), s| (a + s.asked, h + s.heard));
    if asked > 0 && heard == 0 {
        State::Silent
    } else if playing {
        State::Playing
    } else {
        State::Waiting
    }
}

/// Why a sound can't be heard, from the mixer and its own settings.
pub fn why_silent(row: &Row, mixer: &Mixer) -> String {
    let bus = mixer.buses.iter().find(|b| b.name == row.bus);
    if bus.is_some_and(|b| b.muted) {
        format!("Its bus ({}) is muted.", row.bus)
    } else if mixer.master + bus.map(|b| b.volume).unwrap_or(0.0) <= hearth_audio::SILENT_DB {
        format!("Its bus ({}) is turned right down.", row.bus)
    } else if row.volume <= hearth_audio::SILENT_DB {
        "Its own volume is turned right down.".into()
    } else {
        format!("The listener was further than its range ({:.0} m) each time, or the sound is loaded but nothing comes out.", row.range)
    }
}

/// A sound file's length (seconds) and its shape (the loudest point in each of `n` slices, 0 to 1).
pub fn waveform(path: &Path, n: usize) -> Result<(f32, Vec<f32>), String> {
    let data = kira::sound::static_sound::StaticSoundData::from_file(path).map_err(|e| format!("can't read {}: {e}", path.display()))?;
    let frames = &data.frames;
    let len = frames.len() as f32 / data.sample_rate.max(1) as f32;
    let per = (frames.len() / n.max(1)).max(1);
    let peaks = frames.chunks(per).take(n).map(|c| c.iter().map(|f| f.left.abs().max(f.right.abs())).fold(0.0, f32::max).min(1.0)).collect();
    Ok((len, peaks))
}

#[derive(Default)]
pub struct MixerPane {
    pub picked: Option<String>,
    /// Waveforms already read, by sound name: (length, peaks) or why not.
    pub shapes: HashMap<String, Result<(f32, Vec<f32>), String>>,
    pub said: Option<String>,
}

impl Editor {
    /// The level's sound while it plays in the view (started on Play, stopped on Stop).
    pub(crate) fn sound_frame(&mut self, dt: f32) {
        // Settings › Viewport and play › Sound while playing.
        if self.playing.is_none() || !self.settings.values.play_sound {
            self.sound = None;
            self.sound_volume_set = None;
            return;
        }
        if self.sound.is_none() {
            let project = crate::hub::project_of(&self.folder).unwrap_or_else(|| self.folder.clone());
            let made = hearth_audio::Audio::<kira::backend::cpal::CpalBackend>::new(Default::default()).map(|mut a| {
                let notes = a.load_project_banks(&project);
                (a, notes)
            });
            match made {
                Ok((a, notes)) => {
                    self.note_all(notes);
                    self.sound = Some(Ok(a));
                }
                Err(e) => self.sound = Some(Err(e)),
            }
        }
        if let Some(Ok(a)) = &mut self.sound {
            let volume = self.settings.values.sound_volume;
            if self.sound_volume_set != Some(volume) {
                a.set_volume(volume);
                self.sound_volume_set = Some(volume);
            }
            let mut problems = a.play_queued(&mut self.game.world);
            problems.extend(a.update(&self.game.world, Some(&self.game.physics), dt));
            self.note_all(problems);
        }
    }

    pub(crate) fn mixer_box(&mut self, ui: &mut egui::Ui) {
        let Some(mut pane) = self.mixer_pane.take() else { return };
        // "Let Claude look into it": the picked sound and what's known about it, sent once the window is drawn
        let mut look_into: Option<(String, String)> = None;
        let project = crate::hub::project_of(&self.folder).unwrap_or_else(|| self.folder.clone());
        let banks: Vec<(PathBuf, SoundBank)> = hearth_audio::project_banks(&project).into_iter().filter_map(|p| SoundBank::read(&p).ok().map(|b| (p, b))).collect();
        let list = rows(&self.game.world, &banks);
        let mut mixer = self.game.world.resource::<Mixer>().cloned().unwrap_or_default();
        let before = mixer.clone();
        let (stats, busy, playing_now, sound_state): (std::collections::BTreeMap<String, hearth_audio::SoundStat>, HashMap<String, usize>, Vec<bool>, String) = match &self.sound {
            Some(Ok(a)) => {
                let busy = mixer.buses.iter().map(|b| (b.name.clone(), a.busy(&b.name))).collect();
                let now = list.iter().map(|r| r.entities.iter().any(|e| a.is_playing(*e)) || (r.event && a.busy(&r.bus) > 0)).collect();
                (a.stats.clone(), busy, now, format!("Listening in the view, {} playing", a.playing() + a.one_shots()))
            }
            Some(Err(e)) => (Default::default(), HashMap::new(), vec![false; list.len()], format!("No sound here: {e}")),
            None if !self.settings.values.play_sound => (Default::default(), HashMap::new(), vec![false; list.len()], "Sound while playing is off in Settings › Viewport and play".into()),
            None => (Default::default(), HashMap::new(), vec![false; list.len()], "Not playing: Play to listen".into()),
        };
        let listening = matches!(&self.sound, Some(Ok(_)));
        let level = self.path.as_ref().and_then(|p| p.file_stem()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "this level".into());
        if pane.picked.is_none() {
            pane.picked = list.iter().enumerate().find(|(k, r)| state_of(r, &stats, playing_now[*k]) == State::Silent).or(list.iter().enumerate().next()).map(|(_, r)| r.name.clone());
        }
        let picked = pane.picked.clone().and_then(|n| list.iter().position(|r| r.name == n));
        // The picked sound's shape (read once).
        if let Some(k) = picked {
            let name = list[k].sounds.first().cloned().unwrap_or_default();
            if let std::collections::hash_map::Entry::Vacant(slot) = pane.shapes.entry(name.clone()) {
                let file = banks.iter().find_map(|(p, b)| b.sounds.get(&name).map(|f| p.parent().unwrap_or(Path::new(".")).join(f)));
                slot.insert(match file {
                    Some(f) => waveform(&f, 120),
                    None => Err(format!("\"{name}\" isn't in a sound bank, so its file isn't known")),
                });
            }
        }
        let mut close = false;
        let mut add = false;
        if crate::tabs::shown(ui.ctx(), "Audio") {
            crate::tabs::place(ui.ctx(), egui::Window::new("Audio").title_bar(false).default_size([1500.0, 860.0]).fade_in(false), "Audio").show(ui.ctx(), |ui| {
                crate::tabs::fill(ui);
                ui.horizontal(|ui| {
                    let _ = look::flame_tile(ui, 30.0);
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new("Audio").color(look::TEXT).strong());
                        ui.label(egui::RichText::new(format!("Every sound in {level} and how loud it plays")).color(look::DIM).small());
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(look::pill_button("Close")).clicked() {
                            close = true;
                        }
                        if ui.add(look::ember_button("Add sound")).on_hover_text("Bring sound files into the project and its sound bank").clicked() {
                            add = true;
                        }
                        let _ = look::chip(ui, &sound_state, if listening { look::GOOD_TEXT } else { look::DIM });
                    });
                });
                ui.add_space(8.0);
                // The mixer.
                look::card().show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width().max(1.0));
                        ui.label(look::heading("Mixer", 16.0));
                        ui.horizontal(|ui| {
                            let all: usize = busy.values().sum();
                            let strip = |ui: &mut egui::Ui, name: &str, db: &mut f32, muted: Option<&mut bool>, busy: usize| {
                                ui.vertical(|ui| {
                                    ui.set_width(110.0);
                                    let (r, _) = ui.allocate_exact_size(egui::vec2(46.0, 180.0), egui::Sense::hover());
                                    let p = ui.painter();
                                    p.rect_filled(r, egui::CornerRadius::same(12), egui::Color32::from_rgb(0x12, 0x10, 0x0E));
                                    let level = (busy as f32 / 4.0).min(1.0);
                                    if level > 0.0 {
                                        let mut fill = r;
                                        fill.set_top(r.bottom() - r.height() * level);
                                        p.rect_filled(fill, egui::CornerRadius::same(12), look::EMBER);
                                    }
                                    let at = r.bottom() - r.height() * ((*db + 60.0) / 66.0).clamp(0.0, 1.0);
                                    p.rect_filled(egui::Rect::from_center_size(egui::pos2(r.center().x, at), egui::vec2(54.0, 8.0)), egui::CornerRadius::same(4), look::TEXT);
                                    ui.spacing_mut().slider_width = 110.0;
                                    let changed = ui.add(egui::Slider::new(db, -60.0..=6.0).fixed_decimals(0).suffix(" dB")).on_hover_text(format!("{busy} sound{} playing through it", if busy == 1 { "" } else { "s" })).changed();
                                    ui.label(egui::RichText::new(name).color(look::TEXT));
                                    if let Some(m) = muted {
                                        ui.checkbox(m, "Muted");
                                    }
                                    changed
                                })
                                .inner
                            };
                            strip(ui, "Master", &mut mixer.master, None, all);
                            for b in mixer.buses.iter_mut() {
                                let n = busy.get(&b.name).copied().unwrap_or(0);
                                let name = b.name.clone();
                                strip(ui, &name, &mut b.volume, Some(&mut b.muted), n);
                            }
                        });
                    });
                });
                ui.add_space(10.0);
                ui.horizontal_top(|ui| {
                    let wide = (ui.available_width() - 370.0).max(480.0);
                    look::card().show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(wide);
                            ui.set_min_height(420.0);
                            ui.label(look::heading("Sounds", 16.0));
                            if list.is_empty() {
                                ui.label(egui::RichText::new("No sounds yet: give a thing an Emitter, or make sound events with Audio controls (or Add sound).").color(look::DIM));
                            }
                            egui::ScrollArea::vertical().max_height(400.0).show(ui, |ui| {
                                for (k, r) in list.iter().enumerate() {
                                    let st = state_of(r, &stats, playing_now[k]);
                                    let (words, colour) = match st {
                                        State::Playing => ("Playing", look::GOOD_TEXT),
                                        State::Waiting => ("Waiting", look::DIM),
                                        State::Silent => ("Silent", egui::Color32::from_rgb(0xFF, 0xB3, 0x8F)),
                                    };
                                    let fill = if picked == Some(k) { look::PICKED } else if st == State::Silent { egui::Color32::from_rgba_unmultiplied(255, 122, 102, 20) } else { egui::Color32::TRANSPARENT };
                                    let resp = egui::Frame::new().fill(fill).corner_radius(egui::CornerRadius::same(10)).inner_margin(egui::Margin::symmetric(10, 6)).show(ui, |ui| {
                                        ui.set_width(ui.available_width().max(1.0));
                                        ui.horizontal(|ui| {
                                            let (c, _) = ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::hover());
                                            ui.painter().circle_filled(c.center(), 15.0, look::RAISED);
                                            let t = c.center();
                                            ui.painter().add(egui::Shape::convex_polygon(vec![t + egui::vec2(-3.0, -5.0), t + egui::vec2(5.0, 0.0), t + egui::vec2(-3.0, 5.0)], look::TEXT, egui::Stroke::NONE));
                                            ui.vertical(|ui| {
                                                ui.set_width((ui.available_width() - 290.0).max(120.0));
                                                ui.label(egui::RichText::new(&r.name).color(look::TEXT));
                                                ui.label(egui::RichText::new(&r.from).color(look::DIM).small());
                                            });
                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                ui.add_sized([110.0, 18.0], egui::Label::new(egui::RichText::new(words).color(colour)));
                                                ui.add_sized([60.0, 18.0], egui::Label::new(egui::RichText::new(percent(r.volume)).monospace().color(look::TEXT)));
                                                ui.add_sized([90.0, 18.0], egui::Label::new(egui::RichText::new(&r.bus).color(look::SOFT)));
                                            });
                                        });
                                    });
                                    if resp.response.interact(egui::Sense::click()).clicked() {
                                        pane.picked = Some(r.name.clone());
                                    }
                                }
                            });
                        });
                    });
                    look::card().show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(320.0);
                            ui.set_min_height(420.0);
                            let Some(k) = picked else {
                                ui.label(egui::RichText::new("Pick a sound to see it here.").color(look::DIM));
                                return;
                            };
                            let r = &list[k];
                            ui.label(look::heading(&r.name, 16.0));
                            let name = r.sounds.first().cloned().unwrap_or_default();
                            let (rect, _) = ui.allocate_exact_size(egui::vec2(320.0, 70.0), egui::Sense::hover());
                            ui.painter().rect_filled(rect, egui::CornerRadius::same(10), look::RAISED);
                            let mut length = None;
                            match pane.shapes.get(&name) {
                                Some(Ok((len, peaks))) => {
                                    length = Some(*len);
                                    let step = rect.width() / peaks.len().max(1) as f32;
                                    for (i, pk) in peaks.iter().enumerate() {
                                        let x = rect.left() + (i as f32 + 0.5) * step;
                                        let h = (pk * rect.height() * 0.9).max(1.0);
                                        ui.painter().line_segment([egui::pos2(x, rect.center().y - h / 2.0), egui::pos2(x, rect.center().y + h / 2.0)], egui::Stroke::new(1.0, look::SOFT));
                                    }
                                }
                                Some(Err(e)) => {
                                    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "No waveform", egui::FontId::proportional(12.0), look::DIM);
                                    ui.label(egui::RichText::new(e).color(look::DIM).small());
                                }
                                None => {}
                            }
                            let pair = |ui: &mut egui::Ui, a: &str, b: String| {
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new(a).color(look::SOFT));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        ui.label(egui::RichText::new(b).color(look::TEXT));
                                    });
                                });
                            };
                            pair(ui, "Length", length.map(|l| format!("{l:.2} s")).unwrap_or_else(|| "not known".into()));
                            pair(ui, "Plays from", r.from.clone());
                            pair(ui, "3D position", if r.range > 0.0 { format!("On, heard to {:.0} m", r.range) } else { "Off".into() });
                            let (asked, heard) = r.sounds.iter().filter_map(|s| stats.get(s)).fold((0, 0), |(a, h), s| (a + s.asked, h + s.heard));
                            if asked > 0 {
                                let silent = heard == 0;
                                egui::Frame::new().fill(if silent { egui::Color32::from_rgba_unmultiplied(255, 122, 102, 26) } else { look::RAISED }).corner_radius(egui::CornerRadius::same(10)).inner_margin(egui::Margin::symmetric(12, 10)).show(ui, |ui| {
                                    ui.set_width(ui.available_width().max(1.0));
                                    let mut words = format!("Asked to play {asked} time{}, heard {heard} time{}.", if asked == 1 { "" } else { "s" }, if heard == 1 { "" } else { "s" });
                                    if silent {
                                        words.push(' ');
                                        words.push_str(&why_silent(r, &mixer));
                                    }
                                    ui.label(egui::RichText::new(words).color(if silent { egui::Color32::from_rgb(0xFF, 0xD9, 0xCC) } else { look::SOFT }));
                                });
                            } else if !listening {
                                ui.label(egui::RichText::new("Play the level to hear how it does.").color(look::DIM));
                            }
                            ui.add_space((ui.available_height() - 44.0).clamp(8.0, 300.0));
                            let w = ui.available_width();
                            if ui.add(look::ember_button("Let Claude look into it").min_size(egui::vec2(w, 34.0))).on_hover_text("Sends this sound, its bus and what's known about it to Claude").clicked() {
                                let (asked, heard) = r.sounds.iter().filter_map(|s| stats.get(s)).fold((0, 0), |(a, h), s| (a + s.asked, h + s.heard));
                                let mut details = format!(
                                    "The sound \"{}\" ({}) plays from {} through the {} bus at {:.0} dB, {}. Asked to play {asked} times, heard {heard} times.",
                                    r.name,
                                    r.sounds.join(", "),
                                    r.from,
                                    r.bus,
                                    r.volume,
                                    if r.range > 0.0 { format!("heard to {:.0} m", r.range) } else { "not placed in 3D".into() }
                                );
                                if asked > 0 && heard == 0 {
                                    details.push(' ');
                                    details.push_str(&why_silent(r, &mixer));
                                }
                                look_into = Some((format!("Sound: {} can't be heard as it should", r.name), details));
                            }
                        });
                    });
                });
                if let Some(s) = &pane.said {
                    ui.label(egui::RichText::new(s).color(look::DIM).small());
                }
            });
        }
        if mixer != before {
            self.game.world.insert_resource(mixer);
            self.unsaved = true;
        }
        if add {
            pane.said = Some(match crate::import_pane::pick_files() {
                Ok(files) if files.is_empty() => "No files picked.".into(),
                Ok(files) => match add_sounds(&project, &files) {
                    Ok(names) => format!("Added {} to the project's sound bank (as events of the same names).", names.join(", ")),
                    Err(e) => format!("Couldn't add them: {e}"),
                },
                Err(e) => e,
            });
        }
        if let Some((title, details)) = look_into {
            self.let_claude_fix(ui.ctx(), &title, &details);
        }
        if !close {
            self.mixer_pane = Some(pane);
        }
    }
}

/// Copies sound files into the project's `sounds` folder and adds each to its first sound bank (made if there's
/// none), with an event of the same name. Never over a file or a bank that's there and can't be read. Gives the names.
pub fn add_sounds(project: &Path, files: &[PathBuf]) -> Result<Vec<String>, String> {
    let bank_path = hearth_audio::project_banks(project).into_iter().next().unwrap_or_else(|| project.join("sounds").join("sounds.bank.json"));
    let mut bank = if bank_path.is_file() { SoundBank::read(&bank_path)? } else { SoundBank::default() };
    let dir = bank_path.parent().unwrap_or(project).to_path_buf();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut names = Vec::new();
    for f in files {
        let ext = f.extension().and_then(|x| x.to_str()).map(str::to_lowercase).unwrap_or_default();
        if !matches!(ext.as_str(), "wav" | "ogg" | "mp3" | "flac") {
            return Err(format!("{} isn't a sound file (WAV, OGG, MP3 or FLAC)", f.display()));
        }
        let file_name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let to = crate::import_pane::free_name(&dir, &file_name);
        std::fs::copy(f, &to).map_err(|e| format!("couldn't copy {} ({e})", f.display()))?;
        let mut name = to.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        while bank.sounds.contains_key(&name) {
            name.push('_');
        }
        bank.sounds.insert(name.clone(), to.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
        bank.events.push(hearth_audio::SoundEvent { name: name.clone(), sounds: vec![name.clone()], ..Default::default() });
        names.push(name);
    }
    hearth_save::write_atomic(&bank_path, serde_json::to_string_pretty(&bank).map_err(|e| e.to_string())?.as_bytes())?;
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sounds_are_listed_with_where_they_play_and_why_they_cant_be_heard() {
        assert_eq!(short_names(&["step_carpet_1".into(), "step_carpet_2".into(), "step_carpet_4".into()]), "step_carpet_1 to 4");
        assert_eq!(short_names(&["hum".into()]), "hum");
        assert_eq!(percent(0.0), "100%");
        assert_eq!(percent(-6.0206), "50%");
        let mut w = hearth_world::World::new();
        for k in 0..3 {
            let e = w.spawn_named(&format!("Light {k}"), hearth_world::Transform::default());
            w.insert(e, Emitter { sound: "level0_hum".into(), bus: "ambience".into(), volume: -20.0, ..Emitter::default() });
        }
        let bank = SoundBank { sounds: Default::default(), events: vec![hearth_audio::SoundEvent { name: "Footsteps".into(), sounds: vec!["step_carpet_1".into(), "step_carpet_4".into()], bus: "effects".into(), ..Default::default() }] };
        let list = rows(&w, &[(PathBuf::from("x.bank.json"), bank)]);
        assert_eq!(list.len(), 2);
        assert_eq!((list[0].name.as_str(), list[0].from.as_str()), ("level0_hum", "3 things, loops"));
        assert_eq!((list[1].name.as_str(), list[1].from.as_str()), ("step_carpet_1 to 4", "Footsteps"));
        let mut stats = std::collections::BTreeMap::new();
        stats.insert("step_carpet_1".to_string(), hearth_audio::SoundStat { asked: 19, heard: 0 });
        assert_eq!(state_of(&list[1], &stats, false), State::Silent);
        assert_eq!(state_of(&list[0], &stats, true), State::Playing);
        let mut mixer = Mixer::default();
        mixer.bus_mut("effects").muted = true;
        assert_eq!(why_silent(&list[1], &mixer), "Its bus (effects) is muted.");

        let dir = std::env::temp_dir().join(format!("hearth-add-sounds-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("zap.wav"), b"RIFF").unwrap();
        let project = dir.join("project");
        std::fs::create_dir_all(&project).unwrap();
        assert_eq!(add_sounds(&project, &[dir.join("zap.wav")]).unwrap(), vec!["zap".to_string()]);
        let bank = SoundBank::read(&project.join("sounds/sounds.bank.json")).unwrap();
        assert_eq!(bank.sounds.get("zap").map(String::as_str), Some("zap.wav"));
        assert!(project.join("sounds/zap.wav").is_file());
        assert!(add_sounds(&project, &[dir.join("notes.txt")]).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
