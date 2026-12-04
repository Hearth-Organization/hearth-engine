//! The Project Manager (ProjectManager): the projects the engine knows, each one's engine, gems and problems; new
//! projects; switching gems on and off safely (`hearth-project`: never in a way that stops a project opening).

use std::collections::HashMap;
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
    /// Asked once before a project comes off the list.
    pub removing: Option<PathBuf>,
    /// Each project's picture (project settings), read once.
    pictures: HashMap<PathBuf, Option<egui::TextureHandle>>,
}

/// What the window asks the editor to do.
pub enum Asked {
    Nothing,
    /// Work on this project's levels (its Levels folder).
    OpenLevels(PathBuf),
    /// Build this project's files for the game (the Asset Processor on it).
    Build(PathBuf),
}

impl Projects {
    pub fn open(home_dir: Option<PathBuf>) -> Projects {
        let home = Home::load(home_dir.clone());
        let picked = home.as_ref().ok().and_then(|h| h.projects().into_iter().next());
        let folder = std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Projects")).unwrap_or_else(|| PathBuf::from("."));
        Projects { home_dir, home, picked, message: String::new(), new_name: "New game".into(), new_folder: folder.join("NewGame").to_string_lossy().into_owned(), removing: None, pictures: HashMap::new() }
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

    /// Takes the project off the list (its folder stays), saying what happened.
    pub fn remove(&mut self, project: &Path) {
        let Ok(home) = &mut self.home else { return };
        self.message = match home.unregister(project) {
            Ok(true) => format!("{} is off the list. Its folder is still at {}.", hearth_project::project_name(project), project.display()),
            Ok(false) => "It wasn't on the list.".into(),
            Err(e) => e,
        };
        if self.picked.as_deref() == Some(project) {
            self.picked = home.projects().into_iter().next();
        }
        self.removing = None;
    }

    /// A project's picture, as set in its project settings.
    fn picture(&mut self, ctx: &egui::Context, p: &Path) -> Option<egui::TextureId> {
        self.pictures
            .entry(p.to_path_buf())
            .or_insert_with(|| {
                let icon = hearth_project::settings(p).ok().map(|s| s.icon).filter(|i| !i.is_empty())?;
                let img = crate::files::thumbnail(&p.join(icon), 64)?;
                Some(ctx.load_texture(format!("project {}", p.display()), img, egui::TextureOptions::LINEAR))
            })
            .as_ref()
            .map(|t| t.id())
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
                    let picture = self.picture(ui.ctx(), p);
                    let r = ui
                        .horizontal(|ui| {
                            match picture {
                                Some(t) => ui.add(egui::Image::new(egui::load::SizedTexture::new(t, egui::vec2(32.0, 32.0)))),
                                None => ui.add_sized([32.0, 32.0], egui::Label::new(egui::RichText::new("🔥").size(20.0))),
                            };
                            ui.vertical(|ui| {
                                let r = ui.selectable_label(on, hearth_project::project_name(p));
                                ui.weak(p.display().to_string());
                                r
                            })
                            .inner
                        })
                        .inner;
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
        // 1: asked to take it off, 2: yes, 3: no (done after the gems, which read the list).
        let mut removing = 0;
        ui.horizontal(|ui| {
            if ui.button("Work on its levels").clicked() {
                asked = Some(Asked::OpenLevels(p.join("Levels")));
            }
            if ui.button("Build its files").on_hover_text("Builds the project's models, pictures and sounds for the game (the Asset Processor)").clicked() {
                asked = Some(Asked::Build(p.to_path_buf()));
            }
            if ui.button("Take off the list").on_hover_text("Its folder and files stay where they are").clicked() {
                removing = 1;
            }
        });
        if self.removing.as_deref() == Some(p) {
            ui.horizontal(|ui| {
                ui.label("Take it off the list? Its folder stays.");
                if ui.button("Yes, take it off").clicked() {
                    removing = 2;
                }
                if ui.button("No").clicked() {
                    removing = 3;
                }
            });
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
        match removing {
            1 => self.removing = Some(p.to_path_buf()),
            2 => self.remove(p),
            3 => self.removing = None,
            _ => {}
        }
        asked
    }
}
