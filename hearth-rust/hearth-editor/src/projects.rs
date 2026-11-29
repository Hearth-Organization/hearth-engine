//! The Project Manager (ProjectManager): the projects the engine knows, each one's engine, gems and problems; new
//! projects; switching gems on and off safely (`hearth-project`: never in a way that stops a project opening).

use std::path::{Path, PathBuf};

use hearth_project::Home;

pub struct Projects {
    /// The `.o3de` folder (None: the one in the home folder).
    pub home_dir: Option<PathBuf>,
    home: Result<Home, String>,
    pub picked: Option<PathBuf>,
    pub message: String,
    pub new_name: String,
    pub new_folder: String,
}

/// What the window asks the editor to do.
pub enum Asked {
    Nothing,
    /// Work on this project's levels (its Levels folder).
    OpenLevels(PathBuf),
}

impl Projects {
    pub fn open(home_dir: Option<PathBuf>) -> Projects {
        let home = Home::load(home_dir.clone());
        let picked = home.as_ref().ok().and_then(|h| h.projects().into_iter().next());
        let folder = std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Projects")).unwrap_or_else(|| PathBuf::from("."));
        Projects { home_dir, home, picked, message: String::new(), new_name: "New game".into(), new_folder: folder.join("NewGame").to_string_lossy().into_owned() }
    }

    fn reload(&mut self) {
        self.home = Home::load(self.home_dir.clone());
    }

    /// Switches a gem on or off for the picked project, saying what happened.
    pub fn switch(&mut self, gem: &str, on: bool) {
        let (Ok(home), Some(p)) = (&self.home, &self.picked) else { return };
        let r = if on { hearth_project::enable(home, p, gem) } else { hearth_project::disable(home, p, gem) };
        self.message = r.unwrap_or_else(|e| e);
    }

    pub fn create(&mut self) {
        let Ok(home) = &mut self.home else { return };
        let Some(engine) = home.engines().into_iter().next() else {
            self.message = "No engine is registered yet: install Hearth Engine first.".into();
            return;
        };
        let folder = PathBuf::from(&self.new_folder);
        match hearth_project::create(home, &folder, self.new_name.trim(), &engine) {
            Ok(()) => {
                self.message = format!("Made {} at {}", self.new_name.trim(), folder.display());
                self.picked = Some(folder);
                self.reload();
            }
            Err(e) => self.message = e,
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) -> Asked {
        let mut asked = Asked::Nothing;
        let home = match &self.home {
            Ok(h) => h,
            Err(e) => {
                ui.colored_label(egui::Color32::from_rgb(230, 150, 80), e);
                return asked;
            }
        };
        let projects = home.projects();
        let mut pick = None;
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(250.0);
                ui.strong("Projects");
                if projects.is_empty() {
                    ui.weak("None yet: make one below.");
                }
                for p in &projects {
                    let on = self.picked.as_deref() == Some(p.as_path());
                    let r = ui.selectable_label(on, hearth_project::project_name(p));
                    ui.weak(p.display().to_string());
                    if r.clicked() {
                        pick = Some(p.clone());
                    }
                }
                ui.separator();
                ui.strong("A new project");
                ui.add(egui::TextEdit::singleline(&mut self.new_name).hint_text("Its name"));
                ui.add(egui::TextEdit::singleline(&mut self.new_folder).hint_text("Its folder"));
                if ui.button("Make it").clicked() {
                    self.create();
                }
            });
            ui.separator();
            ui.vertical(|ui| {
                ui.set_width(420.0);
                let Some(p) = self.picked.clone() else {
                    ui.weak("Pick a project.");
                    return;
                };
                if let Some(a) = self.details(ui, &p) {
                    asked = a;
                }
            });
        });
        if let Some(p) = pick {
            self.picked = Some(p);
            self.message.clear();
        }
        if !self.message.is_empty() {
            ui.separator();
            ui.label(&self.message);
        }
        asked
    }

    fn details(&mut self, ui: &mut egui::Ui, p: &Path) -> Option<Asked> {
        let Ok(home) = &self.home else { return None };
        ui.heading(hearth_project::project_name(p));
        ui.weak(p.display().to_string());
        match hearth_project::engine_for(home, p) {
            Ok(e) => {
                ui.label(format!("Engine: {}", e.display()));
            }
            Err(e) => {
                ui.colored_label(egui::Color32::from_rgb(230, 150, 80), e);
                return None;
            }
        }
        match hearth_project::check(home, p) {
            Ok(problems) if problems.is_empty() => {
                ui.colored_label(egui::Color32::from_rgb(110, 190, 120), "Everything it needs is here: it will open.");
            }
            Ok(problems) => {
                for pr in problems {
                    ui.colored_label(egui::Color32::from_rgb(230, 150, 80), pr);
                }
            }
            Err(e) => {
                ui.colored_label(egui::Color32::from_rgb(230, 150, 80), e);
            }
        }
        let mut asked = None;
        if ui.button("Work on its levels").clicked() {
            asked = Some(Asked::OpenLevels(p.join("Levels")));
        }
        ui.separator();
        ui.strong("Gems (engine parts)");
        let gems = hearth_project::gems_for(home, p).unwrap_or_default();
        let on = hearth_project::enabled(p).unwrap_or_default();
        let mut flip = None;
        egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
            for (name, g) in &gems {
                let mut is_on = on.contains(name);
                // On because a gem that's on needs it.
                let needed_by: Vec<&String> = on.iter().filter(|o| *o != name && hearth_project::needs_all(&gems, o).is_ok_and(|all| all.contains(name))).collect();
                let mut label = if g.needs.is_empty() { name.clone() } else { format!("{name}   (needs {})", g.needs.join(", ")) };
                if !is_on && !needed_by.is_empty() {
                    let mut shown = true;
                    label = format!("{label}   (on: {} needs it)", needed_by.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", "));
                    ui.add_enabled(false, egui::Checkbox::new(&mut shown, label));
                    continue;
                }
                if ui.checkbox(&mut is_on, label).changed() {
                    flip = Some((name.clone(), is_on));
                }
            }
        });
        if let Some((g, want)) = flip {
            self.switch(&g, want);
        }
        asked
    }
}
