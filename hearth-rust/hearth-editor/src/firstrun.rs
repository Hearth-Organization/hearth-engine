//! First-run setup, as approved: six steps down the left (Welcome, Engine and folders, Your laptop, Voice Studio,
//! Claude and logs, Ready), the step on the right, Back, Skip setup and Next. Your laptop checks what this computer has
//! (processor, graphics, memory, free disk) and picks how hard the engine pushes (Light, Balanced, Full power: the
//! same presets as Settings › Performance), so the engine never asks more of it than it can give.

use std::path::{Path, PathBuf};

use crate::look;
use crate::Editor;

pub const STEPS: [&str; 6] = ["Welcome", "Engine and folders", "Your laptop", "Voice Studio", "Claude and logs", "Ready"];

/// Swap in GB (Linux).
pub fn swap_gb() -> f32 {
    std::fs::read_to_string("/proc/meminfo").ok().and_then(|t| t.lines().find(|l| l.starts_with("SwapTotal:")).and_then(|l| l.split_whitespace().nth(1)).and_then(|v| v.parse::<f32>().ok())).map(|kb| kb / 1_048_576.0).unwrap_or(0.0)
}

/// Free disk where `at` is, in GB, and the place it's on (from `df`).
pub fn free_disk(at: &Path) -> Option<(f32, String)> {
    let out = std::process::Command::new("df").arg("-Pk").arg(at).output().ok()?;
    parse_df(&String::from_utf8_lossy(&out.stdout))
}

/// `df -Pk`'s second line: (free GB, mounted on).
pub fn parse_df(text: &str) -> Option<(f32, String)> {
    let line = text.lines().nth(1)?;
    let cols: Vec<&str> = line.split_whitespace().collect();
    let free: f32 = cols.get(3)?.parse().ok()?;
    Some((free / 1_048_576.0, cols.get(5).map(|s| s.to_string()).unwrap_or_default()))
}

/// The preset picked for this computer: Light under 12 GB or 4 cores; Full power with 24 GB, 8 cores and a graphics
/// card of its own; Balanced otherwise.
pub fn picked_for(memory_gb: f32, cores: usize, graphics: &str) -> &'static str {
    let g = graphics.to_lowercase();
    let own_card = ["nvidia", "geforce", "rtx", "radeon rx", "arc a"].iter().any(|w| g.contains(w));
    if memory_gb < 12.0 || cores <= 4 {
        "battery"
    } else if memory_gb >= 24.0 && cores >= 8 && own_card {
        "full"
    } else {
        "balanced"
    }
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"))
}

impl Editor {
    pub(crate) fn setup_box(&mut self, ui: &mut egui::Ui, renderer: &hearth_render::Renderer) {
        if !self.show_welcome || self.crash_report.is_some() {
            return;
        }
        let mut finish = false;
        let mut changed = false;
        let step = self.setup_step.min(STEPS.len() - 1);
        // Setting up stands on its own page (as approved): the editor behind it is covered.
        let page = ui.ctx().content_rect();
        ui.ctx().layer_painter(egui::LayerId::background()).rect_filled(page, 0.0, egui::Color32::from_rgb(0x0E, 0x0D, 0x0C));
        egui::Window::new("Setting up Hearth Engine").title_bar(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO).frame(egui::Frame::new()).fade_in(false).show(ui.ctx(), |ui| {
            ui.horizontal_top(|ui| {
                // The steps.
                look::card().show(ui, |ui| ui.vertical(|ui| {
                    ui.set_width(240.0);
                    ui.set_min_height(570.0);
                    ui.horizontal(|ui| {
                        let _ = look::flame_tile(ui, 30.0);
                        ui.label(look::heading(format!("Hearth Engine {}", env!("CARGO_PKG_VERSION")), 15.0));
                    });
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new(format!("Setting up, step {} of {}", step + 1, STEPS.len())).color(look::DIM));
                    ui.add_space(6.0);
                    for (k, name) in STEPS.iter().enumerate() {
                        let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 42.0), egui::Sense::click());
                        let p = ui.painter();
                        if k == step {
                            p.rect_filled(r, egui::CornerRadius::same(8), look::PICKED);
                        }
                        let c = r.left_center() + egui::vec2(22.0, 0.0);
                        if k < step {
                            p.circle_filled(c, 11.0, look::EMBER);
                            p.line_segment([c + egui::vec2(-4.5, 0.5), c + egui::vec2(-1.5, 3.5)], egui::Stroke::new(1.6, look::ON_EMBER));
                            p.line_segment([c + egui::vec2(-1.5, 3.5), c + egui::vec2(4.5, -3.0)], egui::Stroke::new(1.6, look::ON_EMBER));
                        } else {
                            p.circle_stroke(c, 11.0, egui::Stroke::new(1.0, if k == step { look::EMBER_TEXT } else { look::LINE }));
                            p.text(c, egui::Align2::CENTER_CENTER, (k + 1).to_string(), egui::FontId::proportional(11.0), if k == step { look::EMBER_TEXT } else { look::DIM });
                        }
                        let colour = if k == step { look::EMBER_TEXT } else if k < step { look::TEXT } else { look::DIM };
                        p.text(r.left_center() + egui::vec2(44.0, 0.0), egui::Align2::LEFT_CENTER, *name, egui::FontId::proportional(14.0), colour);
                        if resp.clicked() && k < step {
                            self.setup_step = k;
                        }
                    }
                }));
                // The step.
                look::card().show(ui, |ui| ui.vertical(|ui| {
                    ui.set_width(700.0);
                    ui.set_min_height(570.0);
                    let top = ui.cursor().top();
                    match step {
                        0 => {
                            ui.label(look::heading("Welcome", 26.0));
                            ui.label(egui::RichText::new("Hearth Engine makes the Hearth games: levels, models, scripts, sound and the finished game. A few things to start with:").color(look::DIM));
                            ui.add_space(8.0);
                            for line in [
                                "Right-drag in the view to look around; W A S D flies while you hold it (Shift is faster).",
                                "Click a thing to pick it. 1, 2 and 3 move, turn and size it with the handles.",
                                "Add puts in shapes, lights, terrain, particles, models and prefabs.",
                                "Ctrl K finds any command, file or setting by typing a few letters.",
                                "Ctrl G plays the level in the view; F11 plays it full screen. Stop puts everything back.",
                                "Ctrl Z undoes. Ctrl S saves; changes are backed up every two minutes until then.",
                            ] {
                                look::card().fill(look::CARD).show(ui, |ui| {
                                    ui.set_width(ui.available_width().max(1.0));
                                    ui.label(egui::RichText::new(line).color(look::SOFT));
                                });
                                ui.add_space(4.0);
                            }
                        }
                        1 => {
                            ui.label(look::heading("Engine and folders", 26.0));
                            ui.label(egui::RichText::new("Where the engine is and where it keeps things. Nothing is kept anywhere else.").color(look::DIM));
                            ui.add_space(8.0);
                            let engine = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)).unwrap_or_default();
                            let projects = crate::hub::project_of(&self.folder).and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_else(|| self.folder.clone());
                            for (what, about, at) in [
                                ("The engine", "The editor, the game launcher and the tools", engine),
                                ("Your projects", "Where the open project is", projects),
                                ("Settings", "The editor's own settings (saved as you change them)", self.settings.path.parent().map(Path::to_path_buf).unwrap_or_default()),
                                ("Logs", "Each run's messages (Console and logs)", self.log.dir.clone()),
                                ("Backups", "Levels with changes not saved yet, every two minutes", self.backup_dir.clone()),
                                ("Crash reports", "Kept here; sent only when you press Send", crate::crash::default_dir()),
                            ] {
                                ui.horizontal(|ui| {
                                    ui.set_min_height(46.0);
                                    ui.vertical(|ui| {
                                        ui.label(egui::RichText::new(what).color(look::TEXT));
                                        ui.label(egui::RichText::new(about).color(look::DIM).small());
                                    });
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui.add(look::pill_button("Open")).on_hover_text(at.display().to_string()).clicked() {
                                            let _ = std::fs::create_dir_all(&at);
                                            if crate::open_link(&at.to_string_lossy()).is_err() {
                                                ui.ctx().copy_text(at.display().to_string());
                                            }
                                        }
                                        ui.add(egui::Label::new(egui::RichText::new(at.display().to_string()).monospace().color(look::SOFT)).truncate());
                                    });
                                });
                                ui.separator();
                            }
                        }
                        2 => {
                            let (cpu, cores, gpu, mem) = crate::settings_pane::this_computer(&renderer.adapter_name);
                            ui.label(look::heading("Your laptop", 26.0));
                            ui.label(egui::RichText::new("We checked what this computer has, so the engine never asks more of it than it can give.").color(look::DIM));
                            ui.add_space(8.0);
                            let tile = |ui: &mut egui::Ui, label: &str, big: &str, small: &str| {
                                egui::Frame::new().fill(look::CARD).stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(0x2C, 0x28, 0x24))).corner_radius(egui::CornerRadius::same(10)).inner_margin(egui::Margin::same(12)).show(ui, |ui| {
                                    ui.set_width(ui.available_width().max(1.0));
                                    ui.label(egui::RichText::new(label).color(look::DIM).small());
                                    ui.add(egui::Label::new(egui::RichText::new(big).color(look::TEXT).strong().size(16.0)).truncate());
                                    ui.label(egui::RichText::new(small).color(look::DIM).small());
                                });
                            };
                            ui.columns(3, |c| {
                                tile(&mut c[0], "Processor", &cpu, &format!("{cores} cores"));
                                tile(&mut c[1], "Graphics", &gpu, &renderer.ray_tracing_note);
                                tile(&mut c[2], "Memory", &format!("{mem:.1} GB"), &format!("+ {:.0} GB swap", swap_gb()));
                            });
                            ui.add_space(6.0);
                            let (free, on) = free_disk(&home()).unwrap_or((0.0, "couldn't tell".into()));
                            tile(ui, "Free disk", &format!("{free:.0} GB"), &on);
                            ui.add_space(12.0);
                            ui.label(egui::RichText::new("How hard should the engine push?").color(look::TEXT).strong());
                            ui.add_space(4.0);
                            let picked = picked_for(mem, cores, &gpu);
                            let s = &mut self.settings.values;
                            ui.columns(3, |cols| {
                                for (k, (key, name, about)) in [("battery", "Light", "Viewport at 50% scale, 30 frames a second, 2 build jobs, asset processing paused while you play."), ("balanced", "Balanced", "Full viewport, build jobs by free memory, asset processing paused while you play."), ("full", "Full power", "For a PC with its own graphics card: everything on, a build job per core.")].into_iter().enumerate() {
                                    let on = s.power == key;
                                    let r = egui::Frame::new().fill(if on { look::PICKED } else { look::CARD }).stroke(egui::Stroke::new(1.0, if on { look::EMBER } else { egui::Color32::from_rgb(0x2C, 0x28, 0x24) })).corner_radius(egui::CornerRadius::same(10)).inner_margin(egui::Margin::same(14)).show(&mut cols[k], |ui| {
                                        ui.set_width(ui.available_width().max(1.0));
                                        ui.set_min_height(96.0);
                                        // Left-aligned, not stretched to the card's width (as approved).
                                        ui.with_layout(egui::Layout::top_down(egui::Align::LEFT), |ui| {
                                            ui.horizontal(|ui| {
                                                ui.label(egui::RichText::new(name).color(look::TEXT).strong());
                                                if key == picked {
                                                    let _ = look::chip(ui, "Picked for you", look::EMBER_TEXT);
                                                }
                                            });
                                            ui.label(egui::RichText::new(about).color(look::DIM));
                                        });
                                    });
                                    if r.response.interact(egui::Sense::click()).clicked() && !on {
                                        s.use_preset(key);
                                        changed = true;
                                    }
                                }
                            });
                            ui.add_space(6.0);
                            let jobs = s.jobs(cores, crate::settings_pane::free_mb());
                            let each = crate::settings_pane::free_mb().map(|f| f as f32 / 1024.0 / jobs.max(1) as f32).unwrap_or(0.0);
                            ui.horizontal(|ui| {
                                ui.set_min_height(48.0);
                                ui.vertical(|ui| {
                                    ui.label(egui::RichText::new("Limit build memory").color(look::TEXT));
                                    ui.label(egui::RichText::new("Keeps builds from filling the memory, so the computer never freezes.").color(look::DIM).small());
                                });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    changed |= crate::package_pane::toggle(ui, &mut s.never_freeze).changed();
                                    ui.label(egui::RichText::new(format!("{jobs} jobs · {each:.1} GB each")).monospace().color(look::EMBER_TEXT));
                                });
                            });
                            ui.separator();
                            ui.horizontal(|ui| {
                                ui.set_min_height(48.0);
                                ui.vertical(|ui| {
                                    ui.label(egui::RichText::new("Pause asset processing while a game runs").color(look::TEXT));
                                    ui.label(egui::RichText::new("So playing on this computer stays smooth.").color(look::DIM).small());
                                });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    changed |= crate::package_pane::toggle(ui, &mut s.pause_processing_while_playing).changed();
                                });
                            });
                        }
                        3 => {
                            ui.label(look::heading("Voice Studio", 26.0));
                            ui.label(egui::RichText::new("Voice Studio makes a game's voice lines (designed voices, subtitles and lip sync) on your Hearth server, through the Hearth Engine helper. Nothing to set up here: open it from Voice Studio in the editor's menus, and it says what it needs if the server can't be reached.").color(look::DIM));
                        }
                        4 => {
                            ui.label(look::heading("Claude and logs", 26.0));
                            ui.label(egui::RichText::new("Every run's messages are kept in Logs (Console and logs shows them, with earlier runs). Crash reports stay on this computer and are sent only when you press Send on the crash screen.").color(look::DIM));
                            ui.add_space(8.0);
                            for what in ["Claude can read the logs", "Claude can build and play", "Claude can edit levels", "Ask before big builds"] {
                                ui.horizontal(|ui| {
                                    ui.set_min_height(40.0);
                                    ui.label(egui::RichText::new(what).color(look::FAINT));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        let mut off = false;
                                        let _ = ui.add_enabled_ui(false, |ui| crate::package_pane::toggle(ui, &mut off)).response.on_hover_text("Not yet: Claude's link does all of these for now; choosing them comes later");
                                    });
                                });
                            }
                            ui.label(egui::RichText::new("Claude works through the Claude panel (View › Claude); choosing what it may do comes later.").color(look::FAINT).small());
                        }
                        _ => {
                            ui.label(look::heading("Ready", 26.0));
                            let preset = match self.settings.values.power.as_str() {
                                "battery" => "Light",
                                "full" => "Full power",
                                _ => "Balanced",
                            };
                            ui.label(egui::RichText::new(format!("The engine is set to {preset}. Everything here can be changed in Settings (Edit › Settings), and this setup shown again from View › Show the welcome again.")).color(look::DIM));
                        }
                    }
                    // Back, Skip setup and Next along the bottom.
                    let used = ui.cursor().top() - top;
                    ui.add_space((510.0 - used).max(12.0));
                    ui.horizontal(|ui| {
                        if step > 0 && ui.add(look::pill_button("Back")).clicked() {
                            self.setup_step = step - 1;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if step + 1 < STEPS.len() {
                                if ui.add(look::ember_button(&format!("Next: {}", STEPS[step + 1]))).clicked() {
                                    self.setup_step = step + 1;
                                }
                                if ui.add(look::pill_button("Skip setup")).clicked() {
                                    finish = true;
                                }
                            } else if ui.add(look::ember_button("Start")).clicked() {
                                finish = true;
                            }
                        });
                    });
                }));
            });
        });
        if changed {
            self.save_settings();
        }
        if finish {
            self.show_welcome = false;
            self.setup_step = 0;
            if !self.settings.values.welcomed {
                self.settings.values.welcomed = true;
                self.save_settings();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_computer_is_read_and_a_preset_picked_for_it() {
        let df = "Filesystem     1024-blocks      Used Available Capacity Mounted on\n/dev/nvme0n1p3   488245288 293000000 190840000      61% /var/home\n";
        let (free, on) = parse_df(df).unwrap();
        assert!((free - 182.0).abs() < 1.0 && on == "/var/home", "{free} {on}");
        assert_eq!(picked_for(7.6, 8, "Intel(R) UHD Graphics"), "battery");
        assert_eq!(picked_for(16.0, 8, "Intel(R) Iris Xe"), "balanced");
        assert_eq!(picked_for(32.0, 16, "NVIDIA GeForce RTX 4070"), "full");
        assert_eq!(STEPS.len(), 6);
    }
}
