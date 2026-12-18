//! The Settings screen (HearthSettingsPane), as approved: pages down the left (Performance, Editor, Viewport and
//! play, Controls and keys, Claude, Logs, Engine parts, Updates, About), the page in the middle, and the Engine and
//! Claude cards on the right. Saved as they change (only what changed is written, never over a file that couldn't
//! be read: `settings`).

use std::path::Path;

use crate::look;
use crate::settings::EditorSettings;
use crate::Editor;

pub const PAGES: [&str; 9] = ["Performance", "Editor", "Viewport and play", "Controls and keys", "Claude", "Logs", "Engine parts", "Updates", "About"];

/// This computer, for "This laptop": (processor, cores, graphics, memory in GB).
pub fn this_computer(graphics: &str) -> (String, usize, String, f32) {
    let cpu = std::fs::read_to_string("/proc/cpuinfo").ok().and_then(|t| t.lines().find(|l| l.starts_with("model name")).and_then(|l| l.split(':').nth(1)).map(|s| s.trim().to_string())).unwrap_or_else(|| "This computer".into());
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
    let mem = std::fs::read_to_string("/proc/meminfo").ok().and_then(|t| t.lines().find(|l| l.starts_with("MemTotal:")).and_then(|l| l.split_whitespace().nth(1)).and_then(|v| v.parse::<f32>().ok())).map(|kb| kb / 1_048_576.0).unwrap_or(0.0);
    (cpu, cores, graphics.to_string(), mem)
}

/// Free memory in MB (Linux), or None.
pub fn free_mb() -> Option<u64> {
    let t = std::fs::read_to_string("/proc/meminfo").ok()?;
    let kb: u64 = t.lines().find(|l| l.starts_with("MemAvailable:"))?.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb / 1024)
}

/// The settings' row: a name with what it does under it, and its control on the right.
fn row(ui: &mut egui::Ui, name: &str, about: &str, control: &mut dyn FnMut(&mut egui::Ui) -> bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.set_min_height(44.0);
        ui.vertical(|ui| {
            ui.label(egui::RichText::new(name).color(look::TEXT));
            if !about.is_empty() {
                ui.label(egui::RichText::new(about).color(look::DIM).small());
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| changed = control(ui));
    });
    ui.separator();
    changed
}

/// A choice of a few, side by side (the render scale's 50% 75% 100%).
fn segmented(ui: &mut egui::Ui, value: &mut u32, choices: &[(u32, &str)]) -> bool {
    let mut changed = false;
    egui::Frame::new().fill(look::CARD).corner_radius(egui::CornerRadius::same(14)).inner_margin(egui::Margin::same(3)).show(ui, |ui| {
        // Laid out from the right in a settings row, so the choices go in backwards to read left to right.
        let backwards = ui.layout().main_dir() == egui::Direction::RightToLeft;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let order: Vec<&(u32, &str)> = if backwards { choices.iter().rev().collect() } else { choices.iter().collect() };
            for (v, label) in order {
                let on = *value == *v;
                let b = egui::Button::new(egui::RichText::new(*label).color(if on { look::ON_EMBER } else { look::SOFT })).fill(if on { look::TEXT } else { egui::Color32::TRANSPARENT }).corner_radius(egui::CornerRadius::same(12));
                if ui.add(b).clicked() && !on {
                    *value = *v;
                    changed = true;
                }
            }
        });
    });
    changed
}

impl Editor {
    pub(crate) fn settings_screen(&mut self, ui: &mut egui::Ui, renderer: &mut hearth_render::Renderer) {
        if !self.show_settings {
            return;
        }
        let mut close = false;
        let mut done = false;
        // Choosing a command's new keys: the next keys pressed (not passed on to anything else).
        if let Some(c) = self.key_capture {
            if let Some(got) = crate::keys::pressed(ui) {
                if let Some(k) = got {
                    if let Some(said) = crate::keys::give(c, &k, &mut self.settings.values.keys) {
                        self.note(said);
                    }
                    done = true;
                }
                self.key_capture = None;
                ui.input_mut(|i| i.events.clear());
            }
        }
        let mut go_to: Option<String> = None;
        let graphics = renderer.adapter_name.clone();
        let project = crate::hub::project_of(&self.folder);
        let kind = crate::material_pane::this_computer();
        if crate::tabs::shown(ui.ctx(), "Settings") {
            crate::tabs::place(ui.ctx(), egui::Window::new("Settings").title_bar(false).default_size([1580.0, 880.0]).fade_in(false), "Settings").show(ui.ctx(), |ui| {
                crate::tabs::fill(ui);
                ui.set_min_size(egui::vec2(1100.0, 640.0));
                let h = ui.available_height().min(ui.ctx().content_rect().height() - 130.0).max(420.0);
                ui.horizontal(|ui| {
                    let _ = look::flame_tile(ui, 30.0);
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new("Settings").color(look::TEXT).strong());
                        ui.label(egui::RichText::new(format!("Hearth Engine {} · saved as you change them", hearth_game::VERSION)).color(look::DIM).small());
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(look::pill_button("Close")).clicked() {
                            close = true;
                        }
                    });
                });
                ui.add_space(8.0);
                ui.horizontal_top(|ui| {
                    // The pages.
                    look::card().show(ui, |ui| ui.vertical(|ui| {
                        ui.set_width(210.0);
                        ui.set_min_height(h - 28.0);
                        for (k, p) in PAGES.iter().enumerate() {
                            let on = self.settings_page == k;
                            let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 32.0), egui::Sense::click());
                            if on {
                                ui.painter().rect_filled(r, egui::CornerRadius::same(8), look::PICKED);
                            } else if resp.hovered() {
                                ui.painter().rect_filled(r, egui::CornerRadius::same(8), look::CARD);
                            }
                            ui.painter().text(r.left_center() + egui::vec2(10.0, 0.0), egui::Align2::LEFT_CENTER, *p, egui::FontId::proportional(13.5), if on { look::EMBER_TEXT } else { look::TEXT });
                            if resp.clicked() {
                                self.settings_page = k;
                            }
                        }
                    }));
                    // The page.
                    let middle = (ui.available_width() - 310.0).max(420.0);
                    ui.vertical(|ui| {
                        ui.set_width(middle);
                        egui::ScrollArea::vertical().auto_shrink([false, false]).max_height(h).show(ui, |ui| {
                            let s = &mut self.settings.values;
                            match self.settings_page {
                                0 => {
                                    look::card().show(ui, |ui| ui.vertical(|ui| {
                                        ui.set_width(ui.available_width().max(1.0));
                                        let (cpu, cores, gpu, mem) = this_computer(&graphics);
                                        ui.label(look::heading(format!("This {kind}"), 15.0));
                                        ui.label(egui::RichText::new(format!("{cpu} · {cores} cores · {gpu} · {mem:.1} GB memory")).color(look::DIM));
                                        ui.add_space(6.0);
                                        ui.columns(3, |cols| {
                                            for (k, (key, name, about)) in [("battery", "Battery", "30 fps cap, the view at half size, 2 build jobs"), ("balanced", "Balanced", if kind == "laptop" { "Picked for this laptop" } else { "Picked for this computer" }), ("full", "Full power", "Plugged in, nothing else open")].into_iter().enumerate() {
                                                let on = s.power == key;
                                                let frame = egui::Frame::new().fill(if on { look::PICKED } else { look::CARD }).stroke(egui::Stroke::new(if on { 1.5 } else { 1.0 }, if on { look::EMBER } else { egui::Color32::from_rgb(0x2C, 0x28, 0x24) })).corner_radius(egui::CornerRadius::same(12)).inner_margin(egui::Margin::same(14));
                                                let r = frame.show(&mut cols[k], |ui| {
                                                    ui.set_width(ui.available_width().max(1.0));
                                                    ui.label(egui::RichText::new(name).color(look::TEXT).strong());
                                                    ui.label(egui::RichText::new(about).color(look::DIM).small());
                                                });
                                                if r.response.interact(egui::Sense::click()).clicked() && !on {
                                                    s.use_preset(key);
                                                    done = true;
                                                }
                                            }
                                        });
                                    }));
                                    ui.add_space(10.0);
                                    look::card().show(ui, |ui| ui.vertical(|ui| {
                                        ui.set_width(ui.available_width().max(1.0));
                                        ui.label(look::heading("Memory safety", 15.0));
                                        done |= row(ui, &format!("Never let builds freeze the {kind}"), "Builds slow down instead of using all memory", &mut |ui| crate::package_pane::toggle(ui, &mut s.never_freeze).changed());
                                        let auto = s.jobs(std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4), free_mb());
                                        done |= row(ui, "Build jobs at once", "Automatic: about one per 900 MB free", &mut |ui| {
                                            let r = ui.add(egui::DragValue::new(&mut s.build_jobs).range(0..=64).custom_formatter(|v, _| if v == 0.0 { format!("Auto · {auto}") } else { format!("{v:.0}") }));
                                            r.changed()
                                        });
                                        row(ui, "Wait for builds before opening the editor", "The Rust editor builds no engine parts, so there's nothing to wait for", &mut |ui| {
                                            let mut off = false;
                                            ui.add_enabled_ui(false, |ui| crate::package_pane::toggle(ui, &mut off));
                                            false
                                        });
                                        row(ui, "Build in the cloud", "Packaging runs here; GitHub's paid machines need the owner's go-ahead", &mut |ui| {
                                            let mut off = false;
                                            ui.add_enabled_ui(false, |ui| crate::package_pane::toggle(ui, &mut off));
                                            false
                                        });
                                    }));
                                    ui.add_space(10.0);
                                    look::card().show(ui, |ui| ui.vertical(|ui| {
                                        ui.set_width(ui.available_width().max(1.0));
                                        ui.label(look::heading("Viewport", 15.0));
                                        done |= row(ui, "Render scale in the editor", "Lower is smoother on built-in graphics", &mut |ui| segmented(ui, &mut s.render_scale, &[(50, "50%"), (75, "75%"), (100, "100%")]));
                                        done |= row(ui, "Pause the viewport when the editor isn't in front", "Saves power while you're in another window", &mut |ui| crate::package_pane::toggle(ui, &mut s.pause_unfocused).changed());
                                        done |= row(ui, "Pause asset processing while a game runs", "So playing stays smooth", &mut |ui| crate::package_pane::toggle(ui, &mut s.pause_processing_while_playing).changed());
                                        done |= row(ui, "Most frames a second", "0: as many as the screen shows", &mut |ui| ui.add(egui::DragValue::new(&mut s.fps_cap).range(0..=360).suffix(" fps")).changed());
                                    }));
                                }
                                1 => {
                                    look::card().show(ui, |ui| ui.vertical(|ui| {
                                        ui.set_width(ui.available_width().max(1.0));
                                        ui.label(look::heading("Editor", 15.0));
                                        done |= row(ui, "Text and control size", "", &mut |ui| crate::finished(&ui.add(egui::Slider::new(&mut s.ui_scale, 0.75..=2.0).step_by(0.05))));
                                        done |= row(ui, "Open the last level when the editor starts", "", &mut |ui| crate::package_pane::toggle(ui, &mut s.open_last_level).changed());
                                        ui.add_space(4.0);
                                        ui.label(egui::RichText::new("Recent levels").color(look::TEXT));
                                        if s.recent.is_empty() {
                                            ui.weak("None yet.");
                                        }
                                        for p in s.recent.clone() {
                                            if ui.add(egui::Button::new(egui::RichText::new(&p).color(look::SOFT)).frame(false)).on_hover_text("Open it").clicked() {
                                                go_to = Some(p);
                                            }
                                        }
                                        ui.horizontal(|ui| {
                                            if !s.recent.is_empty() && ui.add(look::pill_button("Clear the list")).clicked() {
                                                s.recent.clear();
                                                done = true;
                                            }
                                            if ui.add(look::pill_button("Put every setting back to how it started")).clicked() {
                                                *s = EditorSettings { recent: s.recent.clone(), welcomed: s.welcomed, ..EditorSettings::default() };
                                                done = true;
                                            }
                                        });
                                    }));
                                }
                                2 => {
                                    look::card().show(ui, |ui| ui.vertical(|ui| {
                                        ui.set_width(ui.available_width().max(1.0));
                                        ui.label(look::heading("Moving around the view", 15.0));
                                        done |= row(ui, "Flying speed", "metres a second", &mut |ui| crate::finished(&ui.add(egui::Slider::new(&mut s.fly_speed, 0.5..=40.0))));
                                        done |= row(ui, "With Shift held", "metres a second", &mut |ui| crate::finished(&ui.add(egui::Slider::new(&mut s.fast_speed, 1.0..=120.0))));
                                        done |= row(ui, "Turning speed", "", &mut |ui| crate::finished(&ui.add(egui::Slider::new(&mut s.look_speed, 0.05..=1.0))));
                                        done |= row(ui, "Wait for the screen (vsync)", "No tearing, less power", &mut |ui| crate::package_pane::toggle(ui, &mut s.vsync).changed());
                                        ui.add_space(4.0);
                                        ui.label(egui::RichText::new("Playing: F11 full screen with the playtest keys (F8 pause, F9 screenshot, F10 free camera), Ctrl G in the view, Ctrl F11 a standalone window.").color(look::DIM));
                                    }));
                                    ui.add_space(12.0);
                                    look::card().show(ui, |ui| ui.vertical(|ui| {
                                        ui.set_width(ui.available_width().max(1.0));
                                        ui.label(look::heading("Graphics in the view", 15.0));
                                        ui.label(egui::RichText::new("For every level in the editor. Turning one off only makes the view lighter: the level and the finished game keep their own.").color(look::DIM).small());
                                        done |= row(ui, "Ray tracing", "Sharp sun shadows through the real shapes, where the graphics card has it", &mut |ui| crate::package_pane::toggle(ui, &mut s.view_ray_tracing).changed());
                                        done |= row(ui, "A sharper shadow near the camera", "In big places", &mut |ui| crate::package_pane::toggle(ui, &mut s.view_sharp_shadows).changed());
                                        done |= row(ui, "Particles", "Sparks, dust and smoke", &mut |ui| crate::package_pane::toggle(ui, &mut s.view_particles).changed());
                                        done |= row(ui, "The air", "God rays and fog", &mut |ui| crate::package_pane::toggle(ui, &mut s.view_air).changed());
                                        done |= row(ui, "Detail picked by the graphics card", "Nanite-style models chosen piece by piece on the card; off: by the processor, for weak cards", &mut |ui| crate::package_pane::toggle(ui, &mut s.view_detail_on_gpu).changed());
                                    }));
                                    ui.add_space(12.0);
                                    look::card().show(ui, |ui| ui.vertical(|ui| {
                                        ui.set_width(ui.available_width().max(1.0));
                                        ui.label(look::heading("Sound", 15.0));
                                        done |= row(ui, "Sound while a level plays in the editor", "The level's own mixer still decides the rest", &mut |ui| crate::package_pane::toggle(ui, &mut s.play_sound).changed());
                                        let on = s.play_sound;
                                        done |= row(ui, "Volume", if on { "On top of the level's mixer" } else { "Sound while playing is off" }, &mut |ui| {
                                            ui.add_enabled_ui(on, |ui| {
                                                ui.set_width(220.0);
                                                let r = look::track(ui, &mut s.sound_volume, -40.0..=6.0);
                                                ui.label(egui::RichText::new(format!("{:+.0} dB", s.sound_volume)).monospace().color(look::SOFT));
                                                // Saved when the drag ends (or a click or key moves it), not every frame of a drag.
                                                r.drag_stopped() || (r.changed() && !r.dragged())
                                            })
                                            .inner
                                        });
                                    }));
                                }
                                3 => {
                                    look::card().show(ui, |ui| ui.vertical(|ui| {
                                        ui.set_width(ui.available_width().max(1.0));
                                        ui.label(look::heading("Controls and keys", 15.0));
                                        ui.label(egui::RichText::new("Change: press the new keys (Escape stops). Keys another command had move here and that one is left without.").color(look::DIM).small());
                                        let capture = &mut self.key_capture;
                                        let mut give_none: Option<crate::palette::Command> = None;
                                        let mut back: Option<crate::palette::Command> = None;
                                        for (c, name, menu, _) in crate::palette::COMMANDS.iter().filter(|c| !c.3.is_empty() || s.keys.contains_key(&format!("{:?}", c.0))) {
                                            let now = crate::keys::of(*c, &s.keys);
                                            let changed = s.keys.contains_key(&format!("{c:?}"));
                                            row(ui, name, menu, &mut |ui| {
                                                if changed && ui.add(look::pill_button("Usual")).on_hover_text(format!("Back to {}", crate::keys::usual(*c))).clicked() {
                                                    back = Some(*c);
                                                }
                                                if !now.is_empty() && ui.add(look::pill_button("None")).on_hover_text("Take its keys off").clicked() {
                                                    give_none = Some(*c);
                                                }
                                                let choosing = *capture == Some(*c);
                                                if ui.add(look::pill_button(if choosing { "Press the keys…" } else { "Change" })).clicked() {
                                                    *capture = if choosing { None } else { Some(*c) };
                                                }
                                                let shown = if now.is_empty() { "none".to_string() } else { now.clone() };
                                                ui.label(egui::RichText::new(shown).monospace().color(if changed { look::EMBER_TEXT } else { look::SOFT }));
                                                false
                                            });
                                        }
                                        if let Some(c) = back {
                                            s.keys.remove(&format!("{c:?}"));
                                            done = true;
                                        }
                                        if let Some(c) = give_none {
                                            s.keys.insert(format!("{c:?}"), String::new());
                                            done = true;
                                        }
                                        ui.add_space(4.0);
                                        egui::ComboBox::from_id_salt("give a key").selected_text("Give another command keys…").width(320.0).show_ui(ui, |ui| {
                                            for (c, name, ..) in crate::palette::COMMANDS.iter().filter(|c| c.3.is_empty() && !s.keys.contains_key(&format!("{:?}", c.0))) {
                                                if ui.selectable_label(false, *name).clicked() {
                                                    *capture = Some(*c);
                                                }
                                            }
                                        });
                                        for (k, what) in [("Right-drag", "Look around the view"), ("W A S D, Q E", "Fly while right-dragging (Shift: faster)"), ("Alt+click", "Pick a grey box's face"), ("Ctrl K", "Search or run a command")] {
                                            row(ui, what, "", &mut |ui| {
                                                ui.label(egui::RichText::new(k).monospace().color(look::SOFT));
                                                false
                                            });
                                        }
                                    }));
                                }
                                4 => {
                                    look::card().show(ui, |ui| ui.vertical(|ui| {
                                        ui.set_width(ui.available_width().max(1.0));
                                        ui.label(look::heading("Claude", 15.0));
                                        let (words, colour) = match &self.bridge {
                                            Some(b) => (format!("Claude's link is running for this project (port {}): Claude can open levels, place and move things, Play and Stop, use the console and take pictures of the view.", b.port), look::GOOD_TEXT),
                                            None if self.folder.join("project.json").is_file() => ("Claude's link isn't running (see the notes for why).".to_string(), look::BAD),
                                            None => ("Claude's link starts when a project is open.".to_string(), look::DIM),
                                        };
                                        ui.label(egui::RichText::new(words).color(colour));
                                        if ui.add(look::pill_button("Open the Claude panel")).clicked() {
                                            self.claude = Some(crate::claude_pane::ClaudePane::default());
                                        }
                                    }));
                                }
                                5 => {
                                    look::card().show(ui, |ui| ui.vertical(|ui| {
                                        ui.set_width(ui.available_width().max(1.0));
                                        let dir = crate::crash::default_dir();
                                        ui.label(look::heading("Logs", 15.0));
                                        ui.label(egui::RichText::new(format!("Crash reports are kept in {}", dir.display())).color(look::DIM));
                                        if ui.add(look::pill_button("Open the logs folder")).clicked() {
                                            let _ = std::fs::create_dir_all(&dir);
                                            if let Err(e) = std::process::Command::new("xdg-open").arg(&dir).spawn() {
                                                ui.ctx().copy_text(dir.display().to_string());
                                                self.note(format!("Couldn't open the logs folder ({e}); its path is copied, paste it in Files."));
                                            }
                                        }
                                        let mut reports: Vec<_> = std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
                                        reports.sort();
                                        reports.reverse();
                                        if reports.is_empty() {
                                            ui.weak("No crash reports: nothing has crashed.");
                                        }
                                        for r in reports.iter().take(12) {
                                            ui.label(egui::RichText::new(r).monospace().color(look::SOFT));
                                        }
                                    }));
                                }
                                6 => {
                                    look::card().show(ui, |ui| ui.vertical(|ui| {
                                        ui.set_width(ui.available_width().max(1.0));
                                        ui.label(look::heading("Engine parts", 15.0));
                                        match &project {
                                            Some(p) => self.parts_grid(ui, p, 2),
                                            None => {
                                                ui.weak("Open a project to choose its parts.");
                                            }
                                        }
                                    }));
                                }
                                7 => {
                                    look::card().show(ui, |ui| ui.vertical(|ui| {
                                        ui.set_width(ui.available_width().max(1.0));
                                        ui.label(look::heading("Updates", 15.0));
                                        self.updates_line(ui);
                                    }));
                                }
                                _ => {
                                    look::card().show(ui, |ui| ui.vertical(|ui| {
                                        ui.set_width(ui.available_width().max(1.0));
                                        ui.label(look::heading("About Hearth Engine", 15.0));
                                        ui.label(egui::RichText::new(format!("Hearth Engine {}, all in Rust (Apache 2.0 or MIT). Geist and Geist Mono (SIL Open Font License).", hearth_game::VERSION)).color(look::SOFT));
                                        if ui.add(look::pill_button("More about it")).clicked() {
                                            self.show_about = true;
                                        }
                                    }));
                                }
                            }
                            if let Some(p) = &self.settings.problem {
                                ui.colored_label(look::BAD, p);
                            }
                            ui.weak(format!("Kept in {}", self.settings.path.display()));
                        });
                    });
                    // The Engine and Claude cards.
                    ui.vertical(|ui| {
                        look::card().show(ui, |ui| ui.vertical(|ui| {
                            ui.set_width(240.0);
                            ui.label(look::heading("Engine", 14.0));
                            let pair = |ui: &mut egui::Ui, a: &str, b: &str, mono: bool| {
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new(a).color(look::DIM));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        let t = egui::RichText::new(b).color(look::TEXT);
                                        // Long paths are cut short (the whole one shows on hover).
                                        ui.add(egui::Label::new(if mono { t.monospace() } else { t }).truncate()).on_hover_text(b);
                                    });
                                });
                            };
                            pair(ui, "Version", hearth_game::VERSION, false);
                            let at = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.display().to_string())).unwrap_or_default();
                            pair(ui, "Installed in", &at, true);
                            pair(ui, "Built", &option_env!("GITHUB_RUN_NUMBER").map(|n| format!("GitHub · build {n}")).unwrap_or_else(|| "on this computer".into()), false);
                            self.updates_line(ui);
                        }));
                        ui.add_space(10.0);
                        look::card().show(ui, |ui| ui.vertical(|ui| {
                            ui.set_width(240.0);
                            ui.set_min_height((h - 250.0).max(160.0));
                            ui.label(look::heading("Claude", 14.0));
                            for what in ["Can read logs", "Can build and play", "Can edit levels", "Ask before big builds"] {
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new(what).color(look::FAINT));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        let mut off = false;
                                        let _ = ui.add_enabled_ui(false, |ui| crate::package_pane::toggle(ui, &mut off)).response.on_hover_text("Not yet: Claude's link does all of these for now; choosing them comes later");
                                    });
                                });
                            }
                        }));
                    });
                });
            });
        }
        if done {
            self.save_settings();
        }
        if close {
            self.show_settings = false;
        }
        if let Some(p) = go_to {
            if let Err(e) = self.open(Path::new(&p), renderer) {
                self.note(e);
            }
        }
    }

    /// Updates: Check for updates (the newest Hearth Engine release on GitHub), and what it found.
    pub(crate) fn updates_line(&mut self, ui: &mut egui::Ui) {
        let found = self.update_check.as_ref().and_then(|c| c.lock().ok().and_then(|r| r.clone()));
        let checking = self.update_check.is_some() && found.is_none();
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Updates").color(look::DIM));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| match &found {
                Some(Ok(v)) if v.trim_start_matches('v') == hearth_game::VERSION => {
                    ui.label(egui::RichText::new("Up to date").color(look::GOOD_TEXT));
                }
                Some(Ok(v)) => {
                    ui.label(egui::RichText::new(format!("{v} is out")).color(look::EMBER_TEXT));
                }
                Some(Err(_)) => {
                    ui.label(egui::RichText::new("Couldn't check").color(look::BAD));
                }
                None if checking => {
                    ui.spinner();
                }
                None => {
                    ui.label(egui::RichText::new("Not checked").color(look::DIM));
                }
            });
        });
        if let Some(Err(e)) = &found {
            ui.label(egui::RichText::new(e).color(look::DIM).small());
        }
        let button = ui.add_enabled(!checking, look::pill_button("Check for updates").min_size(egui::vec2(ui.available_width(), 32.0)));
        if button.clicked() {
            let cell = std::sync::Arc::new(std::sync::Mutex::new(None));
            let c = cell.clone();
            std::thread::spawn(move || {
                let r = latest_release();
                if let Ok(mut c) = c.lock() {
                    *c = Some(r);
                }
            });
            self.update_check = Some(cell);
        }
        if checking {
            ui.ctx().request_repaint();
        }
    }
}

/// The newest Hearth Engine release's name on GitHub (through curl, as Hearth OS does).
pub fn latest_release() -> Result<String, String> {
    let out = std::process::Command::new("curl").args(["-sS", "-m", "20", "-H", "Accept: application/vnd.github+json", "https://api.github.com/repos/Hearth-Organization/hearth-engine/releases/latest"]).output().map_err(|e| format!("curl: {e}"))?;
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|_| "GitHub didn't answer".to_string())?;
    v["tag_name"].as_str().map(str::to_string).ok_or_else(|| v["message"].as_str().map(|m| format!("GitHub said: {m}")).unwrap_or_else(|| "no release found".into()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn this_computer_is_described() {
        let (cpu, cores, gpu, _mem) = super::this_computer("llvmpipe");
        assert!(!cpu.is_empty() && cores >= 1 && gpu == "llvmpipe");
        assert_eq!(super::PAGES.len(), 9);
    }
}
