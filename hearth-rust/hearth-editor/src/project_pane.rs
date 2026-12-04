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
        let Some(mut pane) = self.project_settings.take() else { return };
        let mut open = true;
        let folder = self.folder.clone();
        egui::Window::new("Project settings").open(&mut open).default_width(480.0).fade_in(false).show(ui.ctx(), |ui| {
            ui.add_enabled_ui(!pane.broken, |ui| {
                egui::Grid::new(ui.scope_id().with("project settings")).num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                    ui.label("Project name");
                    ui.text_edit_singleline(&mut pane.settings.name);
                    ui.end_row();
                    ui.label("Name people see");
                    ui.add(egui::TextEdit::singleline(&mut pane.settings.display_name).hint_text(pane.settings.name.clone()));
                    ui.end_row();
                    ui.label("Picture");
                    let pictures = picture_files(&folder);
                    egui::ComboBox::from_id_salt("project picture").selected_text(if pane.settings.icon.is_empty() { "None".to_string() } else { pane.settings.icon.clone() }).width(300.0).show_ui(ui, |ui| {
                        ui.selectable_value(&mut pane.settings.icon, String::new(), "None");
                        for p in &pictures {
                            ui.selectable_value(&mut pane.settings.icon, p.clone(), p);
                        }
                    });
                    ui.end_row();
                    ui.label("First level");
                    let levels = crate::package_pane::level_files(&folder);
                    egui::ComboBox::from_id_salt("project first level").selected_text(if pane.settings.first_level.is_empty() { "Pick a level".to_string() } else { pane.settings.first_level.clone() }).width(300.0).show_ui(ui, |ui| {
                        for l in &levels {
                            ui.selectable_value(&mut pane.settings.first_level, l.clone(), l);
                        }
                    });
                    ui.end_row();
                });
                if !pane.settings.icon.is_empty() && !folder.join(&pane.settings.icon).is_file() {
                    ui.weak("The picture isn't in the project any more.");
                }
                ui.horizontal(|ui| {
                    if ui.add_enabled(pane.settings != pane.saved, egui::Button::new("Save")).clicked() {
                        pane.save(&folder);
                    }
                    if ui.add_enabled(pane.settings != pane.saved, egui::Button::new("Put back")).clicked() {
                        pane.settings = pane.saved.clone();
                        pane.said = None;
                    }
                });
            });
            match &pane.said {
                Some(Ok(t)) => {
                    ui.colored_label(egui::Color32::from_rgb(0x6E, 0xBE, 0x78), t);
                }
                Some(Err(e)) => {
                    ui.colored_label(egui::Color32::from_rgb(0xFF, 0x8F, 0x7F), e);
                }
                None => {}
            }
        });
        if open {
            self.project_settings = Some(pane);
        }
    }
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
        pane.save(&dir);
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
        let _ = std::fs::remove_dir_all(&dir);
    }
}
