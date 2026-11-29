//! The Hub (Hearth's HubScreen): the start page. The project card with its picture, Play and Open editor; how much
//! memory is in use; the engine parts switched on; what went wrong last time; notices.

use std::path::{Path, PathBuf};

use crate::{crash, projects, Editor};

/// Hearth's colours (the Qt Hub's stylesheet).
pub mod colour {
    use egui::Color32;
    pub const BACK: Color32 = Color32::from_rgb(0x10, 0x0F, 0x0E);
    pub const CARD: Color32 = Color32::from_rgb(0x1D, 0x1A, 0x17);
    pub const LINE: Color32 = Color32::from_rgba_premultiplied(26, 26, 26, 26);
    pub const TEXT: Color32 = Color32::from_rgb(0xEC, 0xE6, 0xDE);
    pub const DIM: Color32 = Color32::from_rgb(0x9C, 0x93, 0x88);
    pub const FLAME: Color32 = Color32::from_rgb(0xF0, 0x8C, 0x3C);
    pub const GOOD: Color32 = Color32::from_rgb(0x6E, 0xBE, 0x78);
    pub const BAD: Color32 = Color32::from_rgb(0xFF, 0x9F, 0x8F);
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
    let s = std::fs::read_to_string("/proc/self/status").ok()?;
    let kb: u64 = s.lines().find(|l| l.starts_with("VmRSS:"))?.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb / 1024)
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
    let b = egui::Button::new(egui::RichText::new(text).color(if main { egui::Color32::from_rgb(0x1A, 0x10, 0x08) } else { colour::TEXT }).strong()).corner_radius(20.0).min_size(egui::vec2(0.0, 32.0));
    ui.add(if main { b.fill(colour::FLAME) } else { b.fill(egui::Color32::from_rgb(0x2A, 0x26, 0x22)) })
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
                let (r, _) = ui.allocate_exact_size(egui::vec2(28.0, 34.0), egui::Sense::hover());
                let c = r.center();
                let pts = |s: f32| vec![c + egui::vec2(0.0, -15.0) * s, c + egui::vec2(9.0, 0.0) * s, c + egui::vec2(8.0, 9.0) * s, c + egui::vec2(0.0, 15.0) * s, c + egui::vec2(-8.0, 9.0) * s, c + egui::vec2(-9.0, 0.0) * s];
                ui.painter().add(egui::Shape::convex_polygon(pts(1.0), colour::FLAME, egui::Stroke::NONE));
                ui.painter().add(egui::Shape::convex_polygon(pts(0.5).into_iter().map(|p| p + egui::vec2(0.0, 6.0)).collect(), egui::Color32::from_rgb(0xFF, 0xD0, 0x80), egui::Stroke::NONE));
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new("Hearth Engine").color(colour::TEXT).size(22.0).strong());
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
            let chip = if self.unsaved { "Changes not saved" } else if self.path.is_some() { "Saved" } else { "New level" };
            let chip_at = rect.left_bottom() + egui::vec2(16.0, -70.0);
            let galley = p.layout_no_wrap(chip.to_string(), egui::FontId::proportional(12.0), colour::TEXT);
            p.rect_filled(egui::Rect::from_min_size(chip_at - egui::vec2(8.0, 3.0), galley.size() + egui::vec2(16.0, 6.0)), 10.0, egui::Color32::from_rgba_unmultiplied(40, 36, 32, 220));
            p.galley(chip_at, galley, colour::TEXT);
            p.text(rect.left_bottom() + egui::vec2(16.0, -16.0), egui::Align2::LEFT_BOTTOM, name, egui::FontId::proportional(28.0), egui::Color32::WHITE);
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let line = match last {
                    Some(l) => format!("{} · {}", Path::new(l).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), self.folder.display()),
                    None => "No level opened yet".into(),
                };
                ui.label(egui::RichText::new(line).color(colour::DIM));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if pill(ui, "Open editor", true).clicked() {
                        self.show_hub = false;
                    }
                    if pill(ui, "Play", false).clicked() {
                        self.show_hub = false;
                        self.play();
                    }
                    if let Some(l) = last.filter(|_| self.path.is_none()) {
                        if pill(ui, "Open the last level", false).clicked() {
                            if let Err(e) = self.open(Path::new(l), renderer) {
                                self.note(e);
                            }
                        }
                    }
                });
            });
        });
    }

    fn hub_stats(&mut self, ui: &mut egui::Ui, project: Option<&Path>, width: f32) {
        let levels = std::fs::read_dir(&self.folder).map(|d| d.flatten().filter(|e| crate::files::Kind::of(&e.path()) == Some(crate::files::Kind::Level)).count()).unwrap_or(0);
        let (on, total) = self.parts_on(project);
        let w = (width - 20.0) / 3.0;
        ui.horizontal(|ui| {
            for (title, big, small) in [
                ("Editor memory", memory_mb().map(|m| format!("≈ {m} MB")).unwrap_or_else(|| "Not measured".into()), "open now".to_string()),
                ("Levels here", levels.to_string(), self.folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()),
                ("Parts switched on", format!("{on} of {total}"), "others ready to turn on".to_string()),
            ] {
                ui.allocate_ui_with_layout(egui::vec2(w, 90.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                    card(ui, |ui| {
                        ui.set_width(w - 30.0);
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
            let on = hearth_project::enabled(project).unwrap_or_default();
            let home = hearth_project::Home::load(self.projects_home.clone());
            let mut flip: Option<(&[&str], bool)> = None;
            for (name, about, gems, locked) in PARTS {
                let mut is_on = gems.iter().all(|g| on.iter().any(|o| o == g));
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(270.0);
                        ui.label(egui::RichText::new(*name).color(colour::TEXT));
                        ui.label(egui::RichText::new(if *locked { format!("{about} · always on") } else { about.to_string() }).color(colour::DIM).small());
                    });
                    let r = ui.add_enabled(!locked, egui::Checkbox::without_text(&mut is_on));
                    if r.changed() {
                        flip = Some((*gems, is_on));
                    }
                    if *locked {
                        r.on_disabled_hover_text(format!("{name} is always on: the project needs it."));
                    }
                });
            }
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
        });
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
