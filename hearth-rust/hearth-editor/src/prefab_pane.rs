//! Prefab editing (HearthPrefabPane): open a prefab on its own, change what's in it, save it, and go back to the
//! level, where every copy follows the file. A copy's own changes (overrides) are listed and can be put back.

use std::path::{Path, PathBuf};

use hearth_game::{FromModel, Prefab};
use hearth_world::{Entity, Name, Parent};
use serde_json::Value;

use crate::Editor;

/// The level waiting while a prefab is open.
pub struct PrefabEditing {
    pub file: PathBuf,
    level: Value,
    path: Option<PathBuf>,
    folder: PathBuf,
    unsaved_level: bool,
    undo: Vec<Value>,
    redo: Vec<Value>,
    /// The prefab has changes that aren't in its file yet.
    pub unsaved: bool,
    /// The prefab file as it was opened (what "Changed here" is measured against).
    pub saved: Value,
    /// Flicker once: the lamps' own brightness, and when they come back.
    pub flicker: Option<(std::time::Instant, Vec<(Entity, f32)>)>,
    /// Show around it: the camera goes round the prefab (since when).
    pub around: Option<std::time::Instant>,
}

/// Every setting in a prefab file by "Thing › Component › setting" (for what changed while editing it).
pub fn settings_of(prefab: &Value) -> std::collections::BTreeMap<String, Value> {
    fn walk(prefix: &str, v: &Value, out: &mut std::collections::BTreeMap<String, Value>) {
        match v {
            Value::Object(o) => {
                for (k, x) in o {
                    walk(&if prefix.is_empty() { k.clone() } else { format!("{prefix} › {k}") }, x, out);
                }
            }
            _ => {
                out.insert(prefix.to_string(), v.clone());
            }
        }
    }
    let mut out = std::collections::BTreeMap::new();
    for item in prefab["entities"].as_array().into_iter().flatten() {
        let name = item["components"]["Name"].as_str().map(str::to_string).unwrap_or_else(|| format!("#{}", item["id"]));
        for (comp, v) in item["components"].as_object().into_iter().flatten() {
            if comp == "Name" || comp == "Transform" && name.is_empty() {
                continue;
            }
            walk(&format!("{name} › {comp}"), v, &mut out);
        }
    }
    out
}

/// What changed between two versions of a prefab: (setting, was, now), in words.
pub fn changed(before: &Value, now: &Value) -> Vec<(String, String, String)> {
    let (a, b) = (settings_of(before), settings_of(now));
    let show = |v: Option<&Value>| match v {
        None => "none".to_string(),
        Some(Value::Number(n)) => n.as_f64().map(|f| if (f - f.round()).abs() < 1e-6 { format!("{f:.0}") } else { format!("{f:.2}") }).unwrap_or_default(),
        Some(Value::String(s)) => s.clone(),
        Some(v) => v.to_string(),
    };
    let mut keys: Vec<&String> = a.keys().chain(b.keys()).collect();
    keys.sort();
    keys.dedup();
    keys.into_iter().filter(|k| a.get(*k) != b.get(*k)).map(|k| (k.clone(), show(a.get(k)), show(b.get(k)))).collect()
}

/// How many copies of a prefab a level holds (from the level as saved).
pub fn copies_in(level: &Value, file: &Path) -> usize {
    let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    level["entities"].as_array().into_iter().flatten().filter(|e| e["components"]["Prefab"]["file"].as_str().is_some_and(|f| f.ends_with(&name))).count()
}

/// A colour in words ("Warm white", "Red").
pub fn colour_words(c: [f32; 3]) -> &'static str {
    let (r, g, b) = (c[0], c[1], c[2]);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    if max - min < 0.12 {
        return if max > 0.7 { "White" } else if max > 0.3 { "Grey" } else { "Dark" };
    }
    if r >= g && g >= b && b > 0.5 {
        "Warm white"
    } else if b > r && b > g && r > 0.6 {
        "Cool white"
    } else if r > g && r > b {
        if g > 0.5 { "Yellow" } else { "Red" }
    } else if g > r && g > b {
        "Green"
    } else {
        "Blue"
    }
}

impl Editor {
    /// Opens a prefab file on its own (the level waits).
    pub fn edit_prefab(&mut self, file: &Path, renderer: &mut hearth_render::Renderer) -> Result<(), String> {
        if self.playing.is_some() {
            return Err("stop playing first".into());
        }
        if self.prefab_edit.is_some() {
            return Err("a prefab is open already: go back to the level first".into());
        }
        let file = if file.is_absolute() { file.to_path_buf() } else { self.folder.join(file) };
        let prefab = match hearth_save::load(&file) {
            hearth_save::Loaded::Good(v) | hearth_save::Loaded::FromBackup(v) => v,
            hearth_save::Loaded::Missing => return Err(format!("there's no prefab at {}", file.display())),
            hearth_save::Loaded::Broken(why) => return Err(why),
        };
        let waiting = PrefabEditing {
            file: file.clone(),
            level: self.snapshot(),
            path: self.path.clone(),
            folder: self.folder.clone(),
            unsaved_level: self.unsaved,
            undo: std::mem::take(&mut self.undo),
            redo: std::mem::take(&mut self.redo),
            unsaved: false,
            saved: prefab.clone(),
            flicker: None,
            around: None,
        };
        self.folder = file.parent().map(Path::to_path_buf).unwrap_or_else(|| self.folder.clone());
        self.selected = None;
        if let Err(e) = self.restore(&prefab, renderer) {
            // Put the level straight back.
            self.folder = waiting.folder.clone();
            let _ = self.restore(&waiting.level, renderer);
            self.undo = waiting.undo;
            self.redo = waiting.redo;
            return Err(e);
        }
        self.selected = self.prefab_root();
        self.stable = self.snapshot();
        self.prefab_edit = Some(waiting);
        self.note(format!("editing the prefab {} (only what's in it shows)", file.display()));
        Ok(())
    }

    /// The prefab's top thing (a prefab has one).
    fn prefab_root(&self) -> Option<Entity> {
        let w = &self.game.world;
        let roots: Vec<Entity> = w.query::<Name>().map(|(e, _)| e).filter(|&e| !w.has::<Parent>(e) && !w.has::<FromModel>(e)).collect();
        (roots.len() == 1).then(|| roots[0])
    }

    /// Writes the open prefab back to its file.
    pub fn save_open_prefab(&mut self) -> Result<(), String> {
        let Some(pe) = &self.prefab_edit else { return Err("no prefab is open".into()) };
        let file = pe.file.clone();
        let Some(root) = self.prefab_root() else {
            return Err("a prefab has one top thing: put everything under one (drag them onto it in the list)".into());
        };
        hearth_game::prefabs::save(&self.game.world, root, &file)?;
        let now = match hearth_save::load(&file) {
            hearth_save::Loaded::Good(v) | hearth_save::Loaded::FromBackup(v) => Some(v),
            _ => None,
        };
        if let Some(pe) = &mut self.prefab_edit {
            pe.unsaved = false;
            if let Some(v) = now {
                pe.saved = v;
            }
        }
        self.note(format!("saved the prefab {}", file.display()));
        Ok(())
    }

    /// Back to the level (its copies of the prefab made again from the file).
    pub fn leave_prefab(&mut self, renderer: &mut hearth_render::Renderer) -> Result<(), String> {
        let Some(pe) = self.prefab_edit.take() else { return Ok(()) };
        if pe.unsaved {
            self.note(format!("the changes to {} weren't saved", pe.file.display()));
        }
        self.folder = pe.folder.clone();
        self.selected = None;
        self.restore(&pe.level, renderer)?;
        self.path = pe.path;
        self.unsaved = pe.unsaved_level;
        self.undo = pe.undo;
        self.redo = pe.redo;
        self.stable = self.snapshot();
        let name = pe.file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let copies = self.game.world.query::<Prefab>().filter(|(_, p)| p.file.ends_with(&name)).count();
        self.note(format!("back to the level: {copies} copies of {name} follow the file"));
        Ok(())
    }

    /// The prefab screen, as approved: where it is (the level and the prefab), how many copies follow it, Back to
    /// the level and Save to all; what's in it; the view with only the prefab (Flicker once, Show around it); the
    /// picked part in short, what changed here and what saving does.
    pub(crate) fn prefab_screen(&mut self, ui: &mut egui::Ui, renderer: &mut hearth_render::Renderer) {
        use crate::look;
        let Some(pe) = &self.prefab_edit else { return };
        let green = egui::Color32::from_rgb(0x8F, 0xE3, 0xA6);
        let file = pe.file.clone();
        let name = file.file_stem().map(|n| n.to_string_lossy().trim_end_matches(".prefab").to_string()).unwrap_or_default();
        let level = pe.path.as_ref().and_then(|p| p.file_stem()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "The level".into());
        let copies = copies_in(&pe.level, &file);
        let saved = pe.saved.clone();
        let flickers = self.game.world.query::<hearth_game::view::Flicker>().next().is_some();
        let now_value = self.prefab_root().map(|_| hearth_game::levels::registry().save_where(&self.game.world, |e| !self.game.world.has::<FromModel>(e)));
        let changes = now_value.as_ref().map(|v| changed(&saved, v)).unwrap_or_default();
        let mut save = false;
        let mut back = false;
        let mut flicker = false;
        let mut around = false;
        egui::Panel::top("prefab header").frame(egui::Frame::new().fill(look::BACK).inner_margin(egui::Margin::symmetric(16, 10))).show(ui, |ui| {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::hover());
                ui.painter().rect_filled(r, egui::CornerRadius::same(9), green);
                for (dx, dy) in [(-4.0, -4.0), (4.0, -4.0), (-4.0, 4.0), (4.0, 4.0)] {
                    ui.painter().rect_filled(egui::Rect::from_center_size(r.center() + egui::vec2(dx, dy), egui::vec2(6.0, 6.0)), egui::CornerRadius::same(1), egui::Color32::from_rgb(0x0E, 0x1A, 0x12));
                }
                ui.add_space(6.0);
                ui.label(egui::RichText::new(&level).color(look::DIM));
                ui.label(egui::RichText::new("/").color(look::FAINT));
                ui.label(egui::RichText::new(&name).color(look::TEXT).strong());
                let _ = look::chip(ui, &format!("Editing a prefab · used {copies} time{} in {level}", if copies == 1 { "" } else { "s" }), green);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = if copies == 0 { "Save the prefab".to_string() } else { format!("Save to all {copies}") };
                    let b = egui::Button::new(egui::RichText::new(label).color(egui::Color32::from_rgb(0x0E, 0x1A, 0x12)).strong()).fill(green).corner_radius(egui::CornerRadius::same(20)).min_size(egui::vec2(0.0, 32.0));
                    if ui.add_enabled(!changes.is_empty(), b).on_disabled_hover_text("Nothing changed yet").clicked() {
                        save = true;
                    }
                    if ui.add(look::pill_button("Back to the level")).clicked() {
                        back = true;
                    }
                });
            });
        });
        let side = egui::Frame::new().fill(look::BACK).inner_margin(egui::Margin::same(10));
        egui::Panel::left("prefab parts").resizable(true).default_size(250.0).frame(side).show(ui, |ui| {
            look::card().show(ui, |ui| ui.vertical(|ui| {
                ui.set_min_height(ui.available_height());
                ui.label(egui::RichText::new("In this prefab").color(look::TEXT).strong());
                ui.add_space(4.0);
                let w = &self.game.world;
                let roots: Vec<Entity> = w.query::<Name>().map(|(e, _)| e).filter(|&e| !w.has::<Parent>(e) && !w.has::<FromModel>(e)).collect();
                for e in roots {
                    self.tree_row(ui, e, 0);
                }
            }));
        });
        egui::Panel::right("prefab part").resizable(true).default_size(310.0).frame(side).show(ui, |ui| {
            look::card().show(ui, |ui| ui.vertical(|ui| {
                ui.set_min_height(ui.available_height());
                egui::ScrollArea::vertical().show(ui, |ui| {
                    match self.selected {
                        Some(e) => {
                            let w = &self.game.world;
                            ui.label(look::heading(w.get::<Name>(e).map(|n| n.0.clone()).unwrap_or_else(|| "This part".into()), 16.0));
                            let pair = |ui: &mut egui::Ui, a: &str, b: String, swatch: Option<egui::Color32>| {
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new(a).color(look::SOFT));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        ui.label(egui::RichText::new(b).color(look::TEXT));
                                        if let Some(c) = swatch {
                                            let (r, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
                                            ui.painter().rect_filled(r, egui::CornerRadius::same(3), c);
                                        }
                                    });
                                });
                            };
                            if let Some(l) = w.get::<hearth_game::Lamp>(e) {
                                pair(ui, "Light", format!("{} · {:.0} m", if l.cone.is_some() { "Spot" } else { "Point" }, l.range), None);
                                let c = l.color;
                                let to8 = |v: f32| (hearth_texture::mips::linear_to_srgb(v.clamp(0.0, 1.0)) * 255.0) as u8;
                                pair(ui, "Color", colour_words(c).into(), Some(egui::Color32::from_rgb(to8(c[0]), to8(c[1]), to8(c[2]))));
                                if let Some(f) = w.get::<hearth_game::view::Flicker>(e) {
                                    pair(ui, "Flicker", format!("Random, crackle {:.0}%", f.depth * 100.0), None);
                                }
                            }
                            if let Some(em) = w.get::<hearth_audio::Emitter>(e) {
                                pair(ui, "Sound", em.sound.clone(), None);
                                pair(ui, "Volume", crate::mixer_pane::percent(em.volume), None);
                            }
                            if let Some(m) = w.get::<hearth_game::ModelRef>(e) {
                                pair(ui, "Model", m.file.clone(), None);
                            }
                            ui.separator();
                        }
                        None => {
                            ui.label(egui::RichText::new("Pick a part of the prefab (in the list or the view).").color(look::DIM));
                        }
                    }
                    ui.label(egui::RichText::new("Changed here").color(look::TEXT).strong());
                    if changes.is_empty() {
                        ui.label(egui::RichText::new("Nothing yet.").color(look::DIM));
                    }
                    for (what, was, now) in changes.iter().take(12) {
                        egui::Frame::new().fill(look::RAISED).corner_radius(egui::CornerRadius::same(8)).inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
                            ui.set_width(ui.available_width().max(1.0));
                            ui.horizontal(|ui| {
                                ui.add(egui::Label::new(egui::RichText::new(what).color(look::TEXT)).truncate());
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(egui::RichText::new(format!("{was} → {now}")).monospace().color(look::SOFT));
                                });
                            });
                        });
                    }
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new(format!("Saving changes all {copies} {name} in {level}. Things you changed one by one in the level keep their own values.")).color(look::DIM));
                    ui.add_space(10.0);
                    egui::CollapsingHeader::new(egui::RichText::new("Change it").color(look::TEXT)).default_open(true).show(ui, |ui| self.inspector(ui));
                });
            }));
        });
        egui::CentralPanel::default().frame(egui::Frame::new().fill(look::BACK).inner_margin(egui::Margin::symmetric(0, 10))).show(ui, |ui| {
            egui::Frame::new().stroke(egui::Stroke::new(1.5, egui::Color32::from_rgb(0x3E, 0x6B, 0x4C))).corner_radius(egui::CornerRadius::same(14)).inner_margin(egui::Margin::same(2)).show(ui, |ui| {
                let top = ui.max_rect();
                self.viewport(ui, renderer);
                let p = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, ui.scope_id().with("prefab notes")));
                let g = p.layout_no_wrap("Everything else in the level is hidden while you edit".into(), egui::FontId::proportional(12.5), look::TEXT);
                let back_r = egui::Rect::from_min_size(top.min + egui::vec2(16.0, 16.0), g.size() + egui::vec2(20.0, 10.0));
                p.rect_filled(back_r, egui::CornerRadius::same(12), egui::Color32::from_rgba_unmultiplied(0x12, 0x10, 0x0E, 220));
                p.galley(back_r.min + egui::vec2(10.0, 5.0), g, look::TEXT);
            });
            // Flicker once and Show around it, bottom right of the view.
            let r = ui.max_rect();
            egui::Area::new(ui.scope_id().with("prefab view buttons")).fixed_pos(r.right_bottom() - egui::vec2(250.0, 50.0)).order(egui::Order::Foreground).fade_in(false).show(ui.ctx(), |ui| {
                ui.horizontal(|ui| {
                    if ui.add_enabled(flickers, look::pill_button("Flicker once")).on_disabled_hover_text("Nothing in it flickers").clicked() {
                        flicker = true;
                    }
                    if ui.add(look::pill_button("Show around it")).on_hover_text("The camera goes once round it").clicked() {
                        around = true;
                    }
                });
            });
        });
        // Flicker once: the flickering lamps dip for a moment, then come back exactly as they were.
        if flicker {
            let lamps: Vec<(Entity, f32)> = self.game.world.query::<hearth_game::view::Flicker>().filter_map(|(e, _)| self.game.world.get::<hearth_game::Lamp>(e).map(|l| (e, l.intensity))).collect();
            for (e, i) in &lamps {
                if let Some(l) = self.game.world.get_mut::<hearth_game::Lamp>(*e) {
                    l.intensity = i * 0.12;
                }
            }
            if let Some(pe) = &mut self.prefab_edit {
                pe.flicker = Some((std::time::Instant::now(), lamps));
            }
        }
        let done: Option<Vec<(Entity, f32)>> = self.prefab_edit.as_mut().and_then(|pe| match &pe.flicker {
            Some((t, _)) if t.elapsed().as_millis() > 160 => pe.flicker.take().map(|f| f.1),
            _ => None,
        });
        if let Some(lamps) = done {
            for (e, i) in lamps {
                if let Some(l) = self.game.world.get_mut::<hearth_game::Lamp>(e) {
                    l.intensity = i;
                }
            }
        } else if self.prefab_edit.as_ref().is_some_and(|pe| pe.flicker.is_some()) {
            ui.ctx().request_repaint();
        }
        // Show around it: once round the prefab in four seconds.
        if around {
            if let Some(pe) = &mut self.prefab_edit {
                pe.around = Some(std::time::Instant::now());
            }
        }
        if let Some(t) = self.prefab_edit.as_ref().and_then(|pe| pe.around) {
            let k = t.elapsed().as_secs_f32() / 4.0;
            if k >= 1.0 {
                if let Some(pe) = &mut self.prefab_edit {
                    pe.around = None;
                }
            } else {
                let centre = self.prefab_root().and_then(|r| self.game.world.get::<hearth_world::GlobalTransform>(r).map(|g| g.0.w_axis.truncate())).unwrap_or(glam::Vec3::ZERO);
                let reach = (self.camera.eye - centre).truncate().length().max(2.0);
                let a = k * std::f32::consts::TAU;
                self.camera.eye = centre + glam::Vec3::new(a.sin() * reach, -a.cos() * reach, (self.camera.eye.z - centre.z).max(0.5));
                let look = (centre - self.camera.eye).normalize_or(glam::Vec3::Y);
                self.camera.yaw = (-look.x).atan2(look.y).to_degrees();
                self.camera.pitch = look.z.clamp(-1.0, 1.0).asin().to_degrees();
                ui.ctx().request_repaint();
            }
        }
        if save {
            if let Err(e) = self.save_open_prefab() {
                self.note(e);
            }
        }
        if back {
            if let Err(e) = self.leave_prefab(renderer) {
                self.note(e);
            }
        }
    }

    /// The inspector's part for a copy of a prefab: its file, its own changes (each can be put back), Edit.
    pub(crate) fn prefab_section(&mut self, ui: &mut egui::Ui, e: Entity) -> bool {
        let Some(p) = self.game.world.get::<Prefab>(e).cloned() else { return false };
        let mut changed = false;
        egui::CollapsingHeader::new("Prefab").default_open(true).show(ui, |ui| {
            ui.label(format!("A copy of {}", p.file));
            if p.overrides.is_empty() {
                ui.weak("It's just like the file.");
            } else {
                ui.label("This copy's own changes:");
                for key in p.overrides.keys() {
                    ui.horizontal(|ui| {
                        ui.label(key);
                        if ui.small_button("Put back").on_hover_text("Like the file again").clicked() {
                            if let Some(x) = self.game.world.get_mut::<Prefab>(e) {
                                x.overrides.remove(key);
                            }
                            changed = true;
                        }
                    });
                }
                if ui.button("Make these the file's").on_hover_text("Every copy gets these changes (the prefab file is saved)").clicked() {
                    let folder = self.folder.clone();
                    match hearth_game::prefabs::apply_to_file(&mut self.game.world, e, &folder) {
                        Ok(done) => self.notes.push(format!("{} now has: {}", p.file, done.join(", "))),
                        Err(err) => self.notes.push(err),
                    }
                    changed = true;
                }
            }
            if ui.button("Edit the prefab").on_hover_text("Open it on its own; every copy follows what you save").clicked() {
                self.wants_prefab_edit = Some(p.file.clone());
            }
        });
        changed
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    #[test]
    fn what_changed_in_a_prefab_is_said_in_words() {
        let before = json!({"entities": [{"id": 1, "components": {"Name": "Hum sound", "Emitter": {"sound": "hum", "volume": -14.0}}}, {"id": 2, "components": {"Name": "Bulb", "Lamp": {"range": 7.0}}}]});
        let after = json!({"entities": [{"id": 5, "components": {"Name": "Hum sound", "Emitter": {"sound": "hum", "volume": -20.0}}}, {"id": 6, "components": {"Name": "Bulb", "Lamp": {"range": 7.0}}}]});
        assert_eq!(super::changed(&before, &after), vec![("Hum sound › Emitter › volume".to_string(), "-14".to_string(), "-20".to_string())]);
        assert!(super::changed(&before, &before).is_empty());
        let level = json!({"entities": [{"components": {"Prefab": {"file": "props/L0_LightFlicker.prefab.json"}}}, {"components": {"Prefab": {"file": "L0_LightFlicker.prefab.json"}}}, {"components": {"Name": "Wall"}}]});
        assert_eq!(super::copies_in(&level, std::path::Path::new("/p/props/L0_LightFlicker.prefab.json")), 2);
        assert_eq!(super::colour_words([1.0, 0.9, 0.7]), "Warm white");
        assert_eq!(super::colour_words([1.0, 0.1, 0.1]), "Red");
    }
}
