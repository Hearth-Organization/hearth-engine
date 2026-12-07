//! The Live parts window: the project's Rust parts (hearth-game's parts.rs), how each is doing, and its code to
//! change right here: Save builds only that part, in seconds, and it takes over while the game plays. Claude does
//! the same through the editor's link (`part_write`, `parts`).

use hearth_game::parts::{self, LiveParts, Status};

use crate::look;
use crate::Editor;

#[derive(Default)]
pub struct PartsPane {
    /// The part being looked at, its code as typed, and its code as last saved.
    pub open: Option<String>,
    pub text: String,
    pub saved: String,
    pub new_name: String,
    pub problem: Option<String>,
    /// Rust being installed (Get Rust): what the installer said last.
    pub getting_rust: Option<std::sync::Arc<std::sync::Mutex<String>>>,
}

/// Installs Rust for the person (rustup, as rust-lang.org gives it) with no terminal, in the background.
fn get_rust() -> std::sync::Arc<std::sync::Mutex<String>> {
    let said = std::sync::Arc::new(std::sync::Mutex::new("Getting Rust (about 300 MB)…".to_string()));
    let out = said.clone();
    std::thread::spawn(move || {
        let r = std::process::Command::new("sh").args(["-c", "curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal"]).output();
        let words = match r {
            Ok(o) if o.status.success() => "Rust is installed: parts build now".to_string(),
            Ok(o) => format!("Rust didn't install: {}", String::from_utf8_lossy(&o.stderr).lines().last().unwrap_or("no reason given")),
            Err(e) => format!("Rust didn't install: {e}"),
        };
        if let Ok(mut s) = out.lock() {
            *s = words;
        }
    });
    said
}

impl Editor {
    pub(crate) fn parts_box(&mut self, ui: &mut egui::Ui) {
        let Some(mut pane) = self.live_parts.take() else { return };
        let mut open = true;
        let folder = self.folder.clone();
        parts::ensure(&mut self.game.world, &folder);
        let playing = self.is_playing();
        if crate::tabs::shown(ui.ctx(), "Live parts") {
            crate::tabs::place(ui.ctx(), egui::Window::new("Live parts").title_bar(false).default_size([820.0, 600.0]).fade_in(false), "Live parts").show(ui.ctx(), |ui| {
                crate::tabs::fill(ui);
                let Some(lp) = self.game.world.resource_mut::<LiveParts>() else { return };
                ui.horizontal(|ui| {
                    let _ = look::flame_tile(ui, 30.0);
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new("Live parts").strong().color(look::TEXT));
                        ui.label(egui::RichText::new("Rust game code built in seconds and swapped in while the game plays · no engine rebuild").small().color(look::DIM));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(look::pill_button("Close")).clicked() {
                            open = false;
                        }
                        let name_ok = parts::check_name(pane.new_name.trim()).is_ok();
                        let add = ui.add_enabled(name_ok, look::ember_button("New part")).on_disabled_hover_text("Type a name first: lowercase words with dashes, like door or lift-buttons");
                        if add.clicked() {
                            let name = pane.new_name.trim().to_string();
                            match lp.add(&name) {
                                Ok(()) => {
                                    pane.text = parts::STARTER.to_string();
                                    pane.saved = pane.text.clone();
                                    pane.open = Some(name);
                                    pane.new_name.clear();
                                    pane.problem = None;
                                }
                                Err(e) => pane.problem = Some(e),
                            }
                        }
                        ui.add(egui::TextEdit::singleline(&mut pane.new_name).hint_text("new part's name").desired_width(160.0));
                    });
                });
                ui.add_space(8.0);
                // No Rust here: the one thing that fixes it.
                if parts::cargo().is_none() {
                    look::card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let words = pane.getting_rust.as_ref().and_then(|s| s.lock().ok().map(|s| s.clone()));
                            ui.label(egui::RichText::new(words.clone().unwrap_or_else(|| "Rust isn't installed on this PC, so parts can't be built yet".into())).color(look::TEXT));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let busy = words.as_deref().is_some_and(|w| w.starts_with("Getting"));
                                let b = ui.add_enabled(!busy, look::ember_button(if words.is_some() && !busy { "Try again" } else { "Get Rust" }));
                                if b.on_disabled_hover_text("Rust is being installed").clicked() {
                                    pane.getting_rust = Some(get_rust());
                                }
                            });
                        });
                    });
                    ui.add_space(8.0);
                }
                if let Some(p) = &pane.problem {
                    ui.label(egui::RichText::new(p).color(look::BAD));
                    ui.add_space(4.0);
                }
                ui.columns(2, |cols| {
                    // The parts, as cards: name, how it's doing, Open.
                    look::card().show(&mut cols[0], |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(egui::RichText::new("Parts").strong().color(look::TEXT));
                        ui.label(egui::RichText::new(format!("in {}", lp.folder.display())).small().color(look::DIM));
                        ui.add_space(6.0);
                        if lp.parts.is_empty() {
                            ui.label(egui::RichText::new("No parts yet. Name one above and press New part, or ask Claude to write one.").color(look::SOFT));
                        }
                        let mut to_open = None;
                        let mut to_build = None;
                        for p in &lp.parts {
                            ui.horizontal(|ui| {
                                let (dot, words) = match &p.status {
                                    Status::Ready if playing => (look::GOOD_TEXT, "running".to_string()),
                                    Status::Ready => (look::GOOD_TEXT, "ready (runs while playing)".to_string()),
                                    Status::Building => (look::SOFT, "building…".to_string()),
                                    Status::DidNotBuild => (look::BAD, format!("didn't build ({} errors)", p.errors.len())),
                                    Status::Stopped(why) => (look::BAD, format!("stopped: {why}")),
                                };
                                ui.label(egui::RichText::new("●").color(dot));
                                let on = pane.open.as_deref() == Some(p.name.as_str());
                                if ui.selectable_label(on, egui::RichText::new(&p.name).strong()).clicked() {
                                    to_open = Some(p.name.clone());
                                }
                                ui.label(egui::RichText::new(words).small().color(look::DIM));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    let b = ui.add_enabled(p.status != Status::Building, look::pill_button("Build again"));
                                    if b.on_disabled_hover_text("It's building now").clicked() {
                                        to_build = Some(p.name.clone());
                                    }
                                });
                            });
                        }
                        if let Some(n) = to_build {
                            lp.build(&n);
                        }
                        if let Some(n) = to_open {
                            match std::fs::read_to_string(lp.code_file(&n)) {
                                Ok(t) => {
                                    pane.text = t.clone();
                                    pane.saved = t;
                                    pane.open = Some(n);
                                    pane.problem = None;
                                }
                                Err(e) => pane.problem = Some(format!("Couldn't open {n}'s code: {e}")),
                            }
                        }
                    });
                    // The open part's code, and its build's errors under it.
                    look::card().show(&mut cols[1], |ui| {
                        ui.set_width(ui.available_width());
                        let Some(name) = pane.open.clone() else {
                            ui.label(egui::RichText::new("Pick a part to see and change its code.").color(look::SOFT));
                            return;
                        };
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(format!("{name} · src/lib.rs")).strong().color(look::TEXT));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let changed = pane.text != pane.saved;
                                let save = ui.add_enabled(changed, look::ember_button("Save and build"));
                                if save.on_disabled_hover_text("Nothing changed since it was saved").clicked() {
                                    match lp.write(&name, &pane.text) {
                                        Ok(()) => {
                                            pane.saved = pane.text.clone();
                                            pane.problem = None;
                                        }
                                        Err(e) => pane.problem = Some(e),
                                    }
                                }
                                if ui.add_enabled(changed, look::pill_button("Undo changes")).on_disabled_hover_text("Nothing changed since it was saved").clicked() {
                                    pane.text = pane.saved.clone();
                                }
                            });
                        });
                        ui.add_space(4.0);
                        egui::ScrollArea::vertical().max_height((ui.available_height() - 110.0).max(160.0)).id_salt("part-code").show(ui, |ui| {
                            ui.add(egui::TextEdit::multiline(&mut pane.text).code_editor().desired_width(f32::INFINITY).desired_rows(18));
                        });
                        let errors = lp.parts.iter().find(|p| p.name == name).map(|p| p.errors.clone()).unwrap_or_default();
                        if !errors.is_empty() {
                            ui.add_space(4.0);
                            egui::ScrollArea::vertical().max_height(100.0).id_salt("part-errors").show(ui, |ui| {
                                for e in &errors {
                                    ui.label(egui::RichText::new(e).small().monospace().color(look::BAD));
                                }
                            });
                        }
                    });
                });
            });
        }
        if open {
            self.live_parts = Some(pane);
        }
    }
}
