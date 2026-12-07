//! The Project settings window (HearthProjectPane): the project's name, the name people see, its picture and the
//! level the game starts in, kept in project.json (everything else in it is left as it is; a broken one is never
//! saved over). The Package window starts from these.

use std::path::Path;

use hearth_project::{set_settings, settings, ProjectSettings};

use crate::Editor;

pub struct ProjectPane {
    pub settings: ProjectSettings,
    /// What was read, to tell when there's something to save.
    pub saved: ProjectSettings,
    /// Why it can't be read or saved, or what happened.
    pub said: Option<Result<String, String>>,
    pub broken: bool,
}

impl ProjectPane {
    pub fn new(project: &Path) -> ProjectPane {
        // No project.json yet: nothing to lose, so Save makes one (named after the folder).
        if !project.join("project.json").exists() {
            let name = project.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let s = ProjectSettings { name, ..ProjectSettings::default() };
            return ProjectPane { settings: s, saved: ProjectSettings::default(), said: Some(Ok("No project.json yet: Save makes one".into())), broken: false };
        }
        match settings(project) {
            Ok(s) => ProjectPane { settings: s.clone(), saved: s, said: None, broken: false },
            Err(e) => ProjectPane { settings: ProjectSettings::default(), saved: ProjectSettings::default(), said: Some(Err(format!("{e}. Fix it (or put its .bak back) and open this again: nothing will be saved over it"))), broken: true },
        }
    }

    pub fn save(&mut self, project: &Path) {
        if self.broken {
            return;
        }
        self.said = Some(match set_settings(project, &self.settings) {
            Ok(true) => {
                self.saved = self.settings.clone();
                Ok("Saved.".into())
            }
            Ok(false) => Ok("Nothing had changed.".into()),
            Err(e) => Err(e),
        });
    }
}

/// The pictures in a project, relative to it.
pub fn picture_files(project: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![project.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(list) = std::fs::read_dir(&d) else { continue };
        for e in list.flatten() {
            let p = e.path();
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if p.is_dir() {
                if !name.starts_with('.') && !matches!(name.as_str(), "Cache" | "target" | "build" | "user") {
                    stack.push(p);
                }
            } else if matches!(p.extension().and_then(|x| x.to_str()).map(str::to_lowercase).as_deref(), Some("png" | "jpg" | "jpeg")) {
                if let Ok(rel) = p.strip_prefix(project) {
                    out.push(rel.to_string_lossy().into_owned());
                }
            }
        }
    }
    out.sort();
    out
}

impl Editor {
    pub(crate) fn project_box(&mut self, ui: &mut egui::Ui) {
        use crate::look;
        let Some(mut pane) = self.project_settings.take() else { return };
        let mut open = true;
        let mut close = false;
        let folder = self.folder.clone();
        let project = crate::hub::project_of(&folder).unwrap_or_else(|| folder.clone());
        if crate::tabs::shown(ui.ctx(), "Project settings") {
            crate::tabs::place(ui.ctx(), egui::Window::new("Project settings").open(&mut open).title_bar(false).default_size([1100.0, 600.0]).fade_in(false), "Project settings").show(ui.ctx(), |ui| {
                crate::tabs::fill(ui);
                // The header (as approved): the flame and the project; what's not saved, and Save.
                ui.horizontal(|ui| {
                    look::flame_tile(ui, 30.0);
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new("Project settings").color(look::TEXT).strong());
                        ui.label(egui::RichText::new(pane.saved.name.clone()).color(look::DIM).small());
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Close").clicked() {
                            close = true;
                        }
                        let changes = changed_count(&pane.settings, &pane.saved);
                        if ui.add_enabled(changes > 0 && !pane.broken, look::ember_button("Save")).clicked() {
                            pane.save(&project);
                        }
                        if changes > 0 {
                            look::chip(ui, &format!("{changes} changed · not saved"), egui::Color32::from_rgb(0xF0, 0xC0, 0x6A));
                        }
                        if let Some(Ok(t)) = &pane.said {
                            look::chip(ui, t, look::GOOD_TEXT);
                        }
                    });
                });
                // What went wrong, under the header and wrapped (it never pushes the window off the screen).
                if let Some(Err(e)) = &pane.said {
                    ui.add(egui::Label::new(egui::RichText::new(e).color(look::BAD)).wrap());
                }
                ui.add_space(8.0);
                ui.horizontal_top(|ui| {
                    // The game.
                    look::card().show(ui, |ui| ui.vertical(|ui| {
                        ui.set_width(380.0);
                        ui.set_min_height(480.0);
                        ui.label(look::heading("The game", 15.0));
                        ui.add_space(4.0);
                        ui.add_enabled_ui(!pane.broken, |ui| {
                            let row = |ui: &mut egui::Ui, label: &str, right: &mut dyn FnMut(&mut egui::Ui)| {
                                ui.horizontal(|ui| {
                                    ui.set_min_height(34.0);
                                    ui.label(egui::RichText::new(label).color(look::TEXT));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| right(ui));
                                });
                                ui.separator();
                            };
                            let st = &mut pane.settings;
                            row(ui, "Name", &mut |ui| {
                                ui.add(egui::TextEdit::singleline(&mut st.name).desired_width(200.0));
                            });
                            row(ui, "Name people see", &mut |ui| {
                                let hint = st.name.clone();
                                ui.add(egui::TextEdit::singleline(&mut st.display_name).hint_text(hint).desired_width(200.0));
                            });
                            row(ui, "Engine", &mut |ui| {
                                ui.label(egui::RichText::new(format!("Hearth Engine {}", env!("CARGO_PKG_VERSION"))).color(look::SOFT));
                            });
                            let levels = crate::package_pane::level_files(&folder);
                            row(ui, "First level", &mut |ui| {
                                egui::ComboBox::from_id_salt("project first level").selected_text(if st.first_level.is_empty() { "Pick a level".to_string() } else { st.first_level.clone() }).width(200.0).show_ui(ui, |ui| {
                                    for l in &levels {
                                        ui.selectable_value(&mut st.first_level, l.clone(), l);
                                    }
                                });
                            });
                            row(ui, "Players", &mut |ui| {
                                ui.add(egui::TextEdit::singleline(&mut st.players).hint_text("1 to 4, co-op").desired_width(200.0));
                            });
                            let pictures = picture_files(&folder);
                            row(ui, "Icon", &mut |ui| {
                                egui::ComboBox::from_id_salt("project picture").selected_text(if st.icon.is_empty() { "None".to_string() } else { st.icon.clone() }).width(160.0).show_ui(ui, |ui| {
                                    ui.selectable_value(&mut st.icon, String::new(), "None");
                                    for p in &pictures {
                                        ui.selectable_value(&mut st.icon, p.clone(), p);
                                    }
                                });
                                if let Some(t) = (!st.icon.is_empty()).then(|| hearth_game::canvas::picture(ui.ctx(), &folder.join(&st.icon))).flatten() {
                                    ui.add(egui::Image::new(egui::load::SizedTexture::new(t.id(), egui::vec2(26.0, 26.0))).corner_radius(egui::CornerRadius::same(6)));
                                }
                            });
                            row(ui, "Code and game repo", &mut |ui| {
                                ui.add(egui::TextEdit::singleline(&mut st.repo).hint_text("Hearth-Organization/…").font(egui::TextStyle::Monospace).desired_width(220.0));
                            });
                            if !st.icon.is_empty() && !folder.join(&st.icon).is_file() {
                                ui.weak("The picture isn't in the project any more.");
                            }
                        });
                    }));
                    // The engine parts.
                    look::card().show(ui, |ui| ui.vertical(|ui| {
                        ui.set_min_height(480.0);
                        ui.set_width(ui.available_width());
                        let on = hearth_project::enabled(&project).unwrap_or_default();
                        let total = crate::hub::PARTS.len();
                        let count = crate::hub::PARTS.iter().filter(|(_, _, gems, _)| gems.iter().all(|g| on.iter().any(|o| o == g))).count();
                        ui.horizontal(|ui| {
                            ui.label(look::heading("Engine parts", 15.0));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(egui::RichText::new(format!("{count} of {total} on · fewer parts, less memory")).color(look::DIM).small()));
                        });
                        ui.add_space(4.0);
                        self.parts_grid(ui, &project, 3);
                    }));
                });
            });
        }
        if open && !close {
            self.project_settings = Some(pane);
        }
    }
}

/// How many of the settings differ from what's saved.
pub fn changed_count(now: &ProjectSettings, saved: &ProjectSettings) -> usize {
    [now.name != saved.name, now.display_name != saved.display_name, now.icon != saved.icon, now.first_level != saved.first_level, now.players != saved.players, now.repo != saved.repo].iter().filter(|c| **c).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_project_settings_window_saves_and_refuses_a_broken_file() {
        let dir = std::env::temp_dir().join(format!("hearth-project-pane-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("art")).unwrap();
        std::fs::write(dir.join("project.json"), r#"{"project_name": "Pools", "gem_names": ["Atom"]}"#).unwrap();
        std::fs::write(dir.join("art/icon.png"), b"x").unwrap();
        assert_eq!(picture_files(&dir), vec![Path::new("art").join("icon.png").to_string_lossy().into_owned()]);
        let mut pane = ProjectPane::new(&dir);
        assert_eq!(pane.settings.name, "Pools");
        pane.settings.display_name = "The Pools".into();
        pane.settings.players = "1 to 4, co-op".into();
        assert_eq!(changed_count(&pane.settings, &pane.saved), 2);
        pane.save(&dir);
        assert_eq!(changed_count(&pane.settings, &pane.saved), 0);
        assert_eq!(hearth_project::settings(&dir).unwrap().players, "1 to 4, co-op");
        assert!(matches!(pane.said, Some(Ok(_))));
        assert_eq!(hearth_project::settings(&dir).unwrap().display_name, "The Pools");
        // The Package window starts from them.
        assert_eq!(crate::package_pane::PackagePane::new(&dir).display, "The Pools");
        std::fs::write(dir.join("project.json"), "{ nope").unwrap();
        let mut pane = ProjectPane::new(&dir);
        assert!(pane.broken && matches!(pane.said, Some(Err(_))));
        pane.settings.name = "X".into();
        pane.save(&dir);
        assert_eq!(std::fs::read_to_string(dir.join("project.json")).unwrap(), "{ nope");
        // No project.json yet (Dec 7: the window was a wall of red): it's named after its folder, and Save makes one.
        std::fs::remove_file(dir.join("project.json")).unwrap();
        let mut pane = ProjectPane::new(&dir);
        assert!(!pane.broken, "a missing file isn't a broken one");
        assert_eq!(pane.settings.name, dir.file_name().unwrap().to_string_lossy());
        pane.save(&dir);
        assert!(matches!(pane.said, Some(Ok(_))), "{:?}", pane.said);
        assert_eq!(hearth_project::settings(&dir).unwrap().name, pane.settings.name);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
