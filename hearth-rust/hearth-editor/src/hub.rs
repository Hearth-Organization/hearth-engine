//! The Hub (Hearth's HubScreen): the start page. The project card with its picture, Play and Open editor; how much
//! memory is in use; the engine parts switched on; what went wrong last time; notices.

use std::path::{Path, PathBuf};

use crate::{crash, projects, Editor};

/// Hearth's colours (the Qt Hub's stylesheet).
/// The Hub's colours: Hearth's look (`crate::look`).
pub mod colour {
    use egui::Color32;
    pub const BACK: Color32 = crate::look::BACK;
    pub const CARD: Color32 = crate::look::PANEL;
    pub const LINE: Color32 = Color32::from_rgb(0x26, 0x22, 0x1F);
    pub const TEXT: Color32 = crate::look::TEXT;
    pub const DIM: Color32 = crate::look::DIM;
    pub const FLAME: Color32 = crate::look::EMBER;
    pub const GOOD: Color32 = crate::look::GOOD;
    pub const BAD: Color32 = crate::look::BAD;
}

/// The parts the Hub lists, in the Hub's order, with the gems each switches (the same list as the helper's).
pub const PARTS: &[(&str, &str, &[&str], bool)] = &[
    ("Atom renderer", "Lighting, fog, bloom, color grading", &["Atom"], true),
    ("PhysX", "Player movement and collisions", &["PhysX5"], false),
    ("MiniAudio", "Hum, crackles, footsteps", &["MiniAudio"], false),
    ("Prefabs and spawning", "The endless level's tile pieces", &["PrefabBuilder"], true),
    ("Multiplayer", "Co-op squads", &["Multiplayer"], false),
    ("UI (LyShine)", "Built-in menu system", &["LyShine"], false),
    ("Terrain", "Outdoor landscapes", &["Terrain"], false),
    ("Vegetation", "Grass and trees", &["Vegetation"], false),
    ("Script Canvas", "Visual scripting", &["ScriptCanvas"], false),
    ("Cloth", "Cloth simulation", &["NvCloth"], false),
    ("Profiler", "Frame timings for the Profiler window", &["Profiler"], false),
];

/// This program's memory in MB (Linux), or None.
pub fn memory_mb() -> Option<u64> {
    memory_of("self")
}

/// A running program's memory in MB (Linux: its pid, or "self"), or None.
pub fn memory_of(pid: &str) -> Option<u64> {
    let s = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    let kb: u64 = s.lines().find(|l| l.starts_with("VmRSS:"))?.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb / 1024)
}

/// The Hub's Build: the steps that make the project ready to play on its own, each checked.
pub const BUILD_STEPS: [&str; 4] = ["Reading the project", "Checking every level and prefab", "Building its files (the Asset Processor)", "Finding the game launcher"];

/// How a Build went: steps done, and what stopped it (which step, why).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BuildState {
    pub done: usize,
    pub running: bool,
    pub stopped: Option<(usize, String)>,
    /// What it said as it went, not yet in Console and logs (the editor takes them, under Build).
    pub said: Vec<String>,
}

impl BuildState {
    /// "Build OK · 4/4 steps", "Building · 2/4 steps", "Build stopped at step 3 · …".
    pub fn line(&self) -> String {
        let n = BUILD_STEPS.len();
        match &self.stopped {
            Some((k, why)) => format!("Build stopped at step {} of {n} ({}): {why}", k + 1, BUILD_STEPS[*k].to_lowercase()),
            None if self.running => format!("Building · {}/{n} steps · {}", self.done, BUILD_STEPS.get(self.done).copied().unwrap_or("")),
            None if self.done == n => format!("Build OK · {n}/{n} steps"),
            None => "Not built yet".into(),
        }
    }
}

/// Runs the Build steps for a project (on the caller's thread), telling `state` as it goes.
pub fn build_project(project: &Path, state: &std::sync::Mutex<BuildState>) {
    let set = |f: &dyn Fn(&mut BuildState)| {
        if let Ok(mut s) = state.lock() {
            f(&mut s);
        }
    };
    set(&|s| *s = BuildState { running: true, ..BuildState::default() });
    let steps: [&dyn Fn() -> Result<(), String>; 4] = [
        &|| hearth_project::settings(project).map(|_| ()).or_else(|e| if project.join("project.json").exists() { Err(e) } else { Ok(()) }),
        &|| {
            let broken: Vec<String> = hearth_game::serialize::check_folder(project).into_iter().filter(|r| !r.ok()).map(|r| r.line()).collect();
            if broken.is_empty() { Ok(()) } else { Err(format!("{} broken: {}", broken.len(), broken.join("; "))) }
        },
        &|| {
            let mut p = hearth_processor::Processor::for_project(project);
            let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).saturating_sub(1).max(1);
            p.update(threads, &|_| {});
            let failed = p.failures();
            if failed.is_empty() { Ok(()) } else { Err(format!("{} files failed: {}", failed.len(), failed.iter().map(|f| f.0.as_str()).collect::<Vec<_>>().join(", "))) }
        },
        &|| if crate::package_pane::launcher().is_file() { Ok(()) } else { Err("the game launcher isn't next to the editor".into()) },
    ];
    let n = steps.len();
    for (k, step) in steps.iter().enumerate() {
        set(&|s| s.said.push(format!("Step {} of {n}: {}", k + 1, BUILD_STEPS[k])));
        if let Err(why) = step() {
            set(&|s| {
                s.running = false;
                s.stopped = Some((k, why.clone()));
                s.said.push(format!("error: build stopped at step {} of {n} ({}): {why}", k + 1, BUILD_STEPS[k].to_lowercase()));
            });
            return;
        }
        set(&|s| s.done = k + 1);
    }
    set(&|s| {
        s.running = false;
        s.said.push(format!("Build OK · {n}/{n} steps"));
    });
}

/// Memory still free on this machine in MB (Linux), or None.
pub fn free_mb() -> Option<u64> {
    let s = std::fs::read_to_string("/proc/meminfo").ok()?;
    let kb: u64 = s.lines().find(|l| l.starts_with("MemAvailable:"))?.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb / 1024)
}

/// "just now", "5 min ago", "today", "yesterday", "3 days ago" (the Hub's words).
pub fn ago(secs: u64) -> String {
    match secs {
        s if s < 60 => "just now".into(),
        s if s < 3600 => format!("{} min ago", s / 60),
        s if s < 86_400 => "today".into(),
        s if s < 2 * 86_400 => "yesterday".into(),
        s => format!("{} days ago", s / 86_400),
    }
}

fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::new().fill(colour::CARD).stroke(egui::Stroke::new(1.0, colour::LINE)).corner_radius(14.0).inner_margin(14.0).show(ui, add).inner
}

fn pill(ui: &mut egui::Ui, text: &str, main: bool) -> egui::Response {
    ui.add(if main { crate::look::ember_button(text) } else { crate::look::pill_button(text) })
}

/// The project a folder belongs to (the folder itself, or one above it with a project.json).
pub fn project_of(folder: &Path) -> Option<PathBuf> {
    folder.ancestors().find(|a| a.join("project.json").is_file()).map(Path::to_path_buf)
}

impl Editor {
    /// The Hub, filling the window.
    pub(crate) fn hub(&mut self, ui: &mut egui::Ui, renderer: &mut hearth_render::Renderer) {
        let project = project_of(&self.folder);
        let name = project.as_deref().map(hearth_project::project_name).unwrap_or_else(|| "No project yet".into());
        let last = self.settings.values.recent.first().cloned();
        egui::Frame::new().fill(colour::BACK).inner_margin(16.0).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            // The header.
            ui.horizontal(|ui| {
                // The flame.
                crate::look::flame_tile(ui, 40.0);
                ui.vertical(|ui| {
                    ui.label(crate::look::heading("Hearth Engine", 22.0));
                    ui.label(egui::RichText::new(format!("{} · all in Rust (Apache 2.0 or MIT)", env!("CARGO_PKG_VERSION"))).color(colour::DIM).small());
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let new = pill(ui, "New project", true).clicked();
                    let open = pill(ui, "Open project", false).clicked();
                    if new || open {
                        self.projects = Some(projects::Projects::open(self.projects_home.clone()));
                    }
                });
            });
            ui.add_space(10.0);
            let parts_w = 380.0;
            ui.horizontal_top(|ui| {
                let left_w = (ui.available_width() - parts_w - 12.0).max(320.0);
                ui.vertical(|ui| {
                    ui.set_width(left_w);
                    self.hub_project_card(ui, renderer, &name, last.as_deref(), left_w);
                    ui.add_space(10.0);
                    self.hub_stats(ui, project.as_deref(), left_w);
                    ui.add_space(10.0);
                    self.hub_crash_card(ui);
                    self.hub_notices(ui);
                });
                ui.add_space(12.0);
                ui.vertical(|ui| {
                    ui.set_width(parts_w);
                    self.hub_parts(ui, project.as_deref());
                });
            });
        });
    }

    fn hub_project_card(&mut self, ui: &mut egui::Ui, renderer: &mut hearth_render::Renderer, name: &str, last: Option<&str>, width: f32) {
        card(ui, |ui| {
            // The cover: the level as the game draws it, with the project's name on it.
            let size = egui::vec2(width - 28.0, 230.0);
            let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
            let p = ui.painter_at(rect);
            p.rect_filled(rect, 12.0, colour::BACK);
            self.wanted_view = [(size.x * ui.ctx().pixels_per_point()) as u32, (size.y * ui.ctx().pixels_per_point()) as u32];
            if let Some((id, _)) = self.view_texture {
                p.image(id, rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
                p.rect_filled(egui::Rect::from_min_max(rect.left_bottom() - egui::vec2(0.0, 90.0), rect.right_bottom()), 0.0, egui::Color32::from_black_alpha(110));
            }
            // The build's state on the cover (as the approved Hub: "Build OK · 4/4 steps"), green when it's good.
            let built = self.hub_build.lock().map(|b| b.clone()).unwrap_or_default();
            let (chip, chip_colour) = match (&built.stopped, built.running, built.done == BUILD_STEPS.len()) {
                (Some(_), _, _) => (format!("Build stopped at step {}", built.stopped.as_ref().map(|s| s.0 + 1).unwrap_or(0)), colour::BAD),
                (None, true, _) => (format!("Building · {}/{} steps", built.done, BUILD_STEPS.len()), colour::DIM),
                (None, false, true) => (built.line(), crate::look::GOOD_TEXT),
                _ => ("Not built yet".to_string(), colour::DIM),
            };
            let chip_at = rect.left_bottom() + egui::vec2(20.0, -78.0);
            let galley = p.layout_no_wrap(chip, egui::FontId::proportional(11.0), chip_colour);
            p.rect_filled(egui::Rect::from_min_size(chip_at - egui::vec2(9.0, 4.0), galley.size() + egui::vec2(18.0, 8.0)), 12.0, egui::Color32::from_rgba_unmultiplied(chip_colour.r(), chip_colour.g(), chip_colour.b(), 34));
            p.galley(chip_at, galley, chip_colour);
            p.text(rect.left_bottom() + egui::vec2(20.0, -20.0), egui::Align2::LEFT_BOTTOM, name, egui::FontId::new(30.0, egui::FontFamily::Name("Geist Medium".into())), egui::Color32::from_rgb(0xFF, 0xF4, 0xE6));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let saved = if self.unsaved { " · changes not saved" } else { "" };
                let line = match last {
                    Some(l) => format!("{} · last opened{saved}", Path::new(l).file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()),
                    None => "No level opened yet".into(),
                };
                ui.label(egui::RichText::new(line).color(colour::DIM));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // Open editor: with the last level when none is open (as approved: one button, not two).
                    if pill(ui, "Open editor", true).on_hover_text(if self.path.is_none() && last.is_some() { "Opens the last level in the editor" } else { "Back to the level in the editor" }).clicked() {
                        if let Some(l) = last.filter(|_| self.path.is_none()) {
                            if let Err(e) = self.open(Path::new(l), renderer) {
                                self.note(e);
                            }
                        }
                        self.show_hub = false;
                    }
                    if pill(ui, "Play standalone", false).on_hover_text("The saved level in the game launcher, as the finished game runs").clicked() {
                        match self.path.clone() {
                            Some(level) => match std::process::Command::new(crate::package_pane::launcher()).arg(&level).arg("--windowed").spawn() {
                                Ok(child) => self.standalone = Some(child),
                                Err(e) => self.note(format!("couldn't start the game launcher: {e}")),
                            },
                            None => self.note("Save the level first: the game launcher plays the saved one."),
                        }
                    }
                    let busy = self.hub_build.lock().map(|b| b.running).unwrap_or(false);
                    if ui.add_enabled(!busy, crate::look::pill_button("Build")).on_hover_text("Checks the project, its levels and prefabs, builds its files and finds the launcher").clicked() {
                        let (state, project) = (self.hub_build.clone(), project_of(&self.folder).unwrap_or_else(|| self.folder.clone()));
                        std::thread::spawn(move || build_project(&project, &state));
                    }
                });
            });
        });
    }

    fn hub_stats(&mut self, ui: &mut egui::Ui, project: Option<&Path>, width: f32) {
        let (on, total) = self.parts_on(project);
        let w = (width - 20.0) / 3.0;
        // The standalone game's memory, measured while it runs (the last measure is kept after it closes).
        if let Some(child) = &mut self.standalone {
            match child.try_wait() {
                Ok(None) => {
                    if let Some(m) = memory_of(&child.id().to_string()) {
                        self.game_mb = Some(m);
                    }
                    ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
                }
                _ => self.standalone = None,
            }
        }
        let built = self.hub_build.lock().map(|b| b.clone()).unwrap_or_default();
        if built.stopped.is_some() {
            // Why it stopped, in full (the cover's chip only says where).
            ui.label(egui::RichText::new(built.line()).color(colour::BAD));
        }
        if built.running {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
        }
        ui.horizontal(|ui| {
            for (title, big, small) in [
                ("Game memory", self.game_mb.map(|m| format!("≈ {m} MB")).unwrap_or_else(|| "Not measured".into()), if self.game_mb.is_some() { "standalone launcher".to_string() } else { "Play standalone to measure it".to_string() }),
                ("Editor memory", memory_mb().map(|m| format!("≈ {m} MB")).unwrap_or_else(|| "Not measured".into()), "open now".to_string()),
                ("Parts switched on", format!("{on} of {total}"), "others ready to turn on".to_string()),
            ] {
                ui.allocate_ui_with_layout(egui::vec2(w, 90.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                    card(ui, |ui| {
                        ui.set_width((w - 30.0).max(1.0));
                        ui.set_height(62.0);
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(egui::RichText::new(title).color(colour::DIM).small());
                        ui.label(egui::RichText::new(big).color(colour::TEXT).size(24.0).strong());
                        ui.label(egui::RichText::new(small).color(colour::DIM).small());
                    });
                });
            }
        });
    }

    fn parts_on(&self, project: Option<&Path>) -> (usize, usize) {
        let on = project.and_then(|p| hearth_project::enabled(p).ok()).unwrap_or_default();
        (PARTS.iter().filter(|(_, _, gems, _)| gems.iter().all(|g| on.iter().any(|o| o == g))).count(), PARTS.len())
    }

    fn hub_parts(&mut self, ui: &mut egui::Ui, project: Option<&Path>) {
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Engine parts").color(colour::TEXT).size(15.0).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(egui::RichText::new("changes need a rebuild").color(colour::DIM).small());
                });
            });
            ui.add_space(4.0);
            let Some(project) = project else {
                ui.label(egui::RichText::new("Open or make a project to choose its parts.").color(colour::DIM));
                return;
            };
            self.parts_grid(ui, project, 1);
        });
    }

    /// The engine parts as rows (name, what it's for, its switch), in `columns` columns: the Hub's card and the
    /// Project settings screen. Switching one on or off changes the project at once (safely: hearth-project).
    pub(crate) fn parts_grid(&mut self, ui: &mut egui::Ui, project: &Path, columns: usize) {
        let on = hearth_project::enabled(project).unwrap_or_default();
        let home = hearth_project::Home::load(self.projects_home.clone());
        let mut flip: Option<(&[&str], bool)> = None;
        // Never narrower than a part's name and switch need (a window's first frame can be narrow).
        let w = ((ui.available_width() - (columns - 1) as f32 * 8.0) / columns as f32).max(200.0);
        egui::Grid::new(ui.scope_id().with(("parts", columns))).num_columns(columns).spacing([8.0, 8.0]).show(ui, |ui| {
            for (k, (name, about, gems, locked)) in PARTS.iter().enumerate() {
                // A part the project always needs shows as on (it is), greyed so it can't be turned off.
                let mut is_on = *locked || gems.iter().all(|g| on.iter().any(|o| o == g));
                egui::Frame::new().fill(crate::look::CARD).corner_radius(egui::CornerRadius::same(10)).inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
                    ui.set_width(w - 24.0);
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(w - 70.0);
                            ui.spacing_mut().item_spacing.y = 1.0;
                            ui.label(egui::RichText::new(*name).color(colour::TEXT));
                            ui.label(egui::RichText::new(if *locked { format!("{about} · always on") } else { about.to_string() }).color(colour::DIM).small());
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let r = ui.add_enabled_ui(!locked, |ui| crate::package_pane::toggle(ui, &mut is_on)).inner;
                            if r.changed() {
                                flip = Some((*gems, is_on));
                            }
                            if *locked {
                                r.on_hover_text(format!("{name} is always on: the project needs it."));
                            }
                        });
                    });
                });
                if (k + 1) % columns == 0 {
                    ui.end_row();
                }
            }
        });
        if let (Some((gems, want)), Ok(home)) = (flip, &home) {
            for g in gems {
                let r = if want { hearth_project::enable(home, project, g) } else { hearth_project::disable(home, project, g) };
                match r {
                    Ok(m) => self.note(m),
                    Err(e) => self.note(e),
                }
            }
        }
        if let Err(e) = &home {
            ui.colored_label(colour::BAD, e);
        }
    }

    fn hub_crash_card(&mut self, ui: &mut egui::Ui) {
        let Some((path, text)) = self.crash_report.clone() else { return };
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(" ! ").color(colour::BAD).strong().background_color(egui::Color32::from_rgba_unmultiplied(232, 80, 59, 41)));
                ui.label(egui::RichText::new("The editor closed unexpectedly").color(colour::TEXT).size(15.0).strong());
            });
            let what = text.lines().find_map(|l| l.strip_prefix("What happened: ")).unwrap_or("(see the report)");
            ui.label(egui::RichText::new(what).color(colour::DIM));
            ui.label(egui::RichText::new("Your last save is safe.").color(colour::DIM));
            egui::CollapsingHeader::new("What the log says").show(ui, |ui| {
                egui::ScrollArea::vertical().max_height(160.0).show(ui, |ui| {
                    ui.label(egui::RichText::new(&text).monospace().size(11.0).color(colour::DIM));
                });
            });
            ui.horizontal(|ui| {
                if pill(ui, "Copy the report", false).clicked() {
                    ui.ctx().copy_text(text.clone());
                }
                if pill(ui, "Just reopen", true).clicked() {
                    crash::mark_seen(&path);
                    self.crash_report = None;
                }
            });
        });
        ui.add_space(10.0);
    }

    fn hub_notices(&mut self, ui: &mut egui::Ui) {
        if let Some(free) = free_mb().filter(|f| *f < 2048) {
            card(ui, |ui| {
                ui.label(egui::RichText::new("Memory is getting low").color(colour::TEXT).strong());
                ui.label(egui::RichText::new(format!("{:.1} GB left. Close something before playing.", free as f32 / 1024.0)).color(colour::DIM));
            });
        }
    }
}

#[cfg(test)]
mod build_tests {
    use super::*;

    #[test]
    fn the_hub_build_checks_each_step_and_says_where_it_stopped() {
        let dir = std::env::temp_dir().join(format!("hearth-hub-build-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Levels")).unwrap();
        std::fs::write(dir.join("project.json"), r#"{"project_name": "Pools"}"#).unwrap();
        std::fs::write(dir.join("Levels/first.json"), r#"{"format": 1, "entities": []}"#).unwrap();
        let state = std::sync::Mutex::new(BuildState::default());
        build_project(&dir, &state);
        let s = state.lock().unwrap().clone();
        // In tests the launcher isn't beside the test program: it stops at the last step, saying so.
        assert!(s.done >= 3, "{s:?}");
        assert!(!s.running);
        // What it said as it went (Console and logs, under Build): each step, and how it ended.
        assert!(s.said.first().is_some_and(|l| l.starts_with("Step 1 of 4")), "{:?}", s.said);
        assert!(s.said.last().is_some_and(|l| l.starts_with("Build OK") || l.contains("stopped at step 4")), "{:?}", s.said);
        if s.stopped.is_none() {
            assert_eq!(s.line(), "Build OK · 4/4 steps");
        } else {
            assert!(s.line().contains("step 4 of 4"), "{}", s.line());
        }
        std::fs::write(dir.join("project.json"), "{ broken").unwrap();
        build_project(&dir, &state);
        assert!(state.lock().unwrap().line().contains("step 1 of 4"));
        assert_eq!(BuildState::default().line(), "Not built yet");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hubs_words_for_when() {
        assert_eq!(ago(5), "just now");
        assert_eq!(ago(600), "10 min ago");
        assert_eq!(ago(4000), "today");
        assert_eq!(ago(90_000), "yesterday");
        assert_eq!(ago(3 * 86_400), "3 days ago");
    }

    #[test]
    fn the_project_is_found_above_the_level_folder() {
        let d = std::env::temp_dir().join(format!("hearth-hub-{}", std::process::id()));
        std::fs::create_dir_all(d.join("Levels/Backrooms")).unwrap();
        std::fs::write(d.join("project.json"), "{}").unwrap();
        assert_eq!(project_of(&d.join("Levels/Backrooms")), Some(d.clone()));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
