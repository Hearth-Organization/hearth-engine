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
        if let Some(pe) = &mut self.prefab_edit {
            pe.unsaved = false;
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

    /// The bar over the view while a prefab is open.
    pub(crate) fn prefab_bar(&mut self, ui: &mut egui::Ui, renderer: &mut hearth_render::Renderer) {
        let Some(pe) = &self.prefab_edit else { return };
        let name = pe.file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let unsaved = pe.unsaved;
        let mut save = false;
        let mut back = false;
        egui::Frame::new().fill(egui::Color32::from_rgb(0x3A, 0x26, 0x14)).inner_margin(6.0).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(format!("Editing the prefab {name}{}", if unsaved { " (not saved)" } else { "" })).strong().color(egui::Color32::from_rgb(0xFF, 0xD0, 0x90)));
                ui.weak("Only what's in it shows. Every copy in the level follows it once it's saved.");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    back = ui.button("Back to the level").clicked();
                    save = ui.add_enabled(unsaved, egui::Button::new("Save the prefab")).clicked();
                });
            });
        });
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
