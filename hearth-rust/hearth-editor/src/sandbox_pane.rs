//! The Sandbox tab: start a sandbox over the open level, see every change made in it, tick the ones to keep and
//! merge them into the level, keep the sandbox for later, or throw it away. While a sandbox is open, Save saves the
//! sandbox, never the level.

use std::path::{Path, PathBuf};

use hearth_game::FromModel;
use hearth_render::Renderer;

use crate::sandbox::{self, Change, Key, SandboxTag, SavedSandbox};
use crate::{look, Editor};

/// The tab's own state (what's typed).
#[derive(Clone, Debug, Default)]
pub struct SandboxPane {
    pub name: String,
    pub said: Option<Result<String, String>>,
}

impl Editor {
    fn tag_registered(&mut self) {
        if !self.registry.names().contains(&sandbox::TAG) {
            self.registry.add::<SandboxTag>(sandbox::TAG);
        }
    }

    /// Why a sandbox can't start now (None: it can).
    pub fn sandbox_blocked(&self) -> Option<&'static str> {
        if self.sandbox.is_some() {
            Some("A sandbox is open: merge, keep or throw it away first")
        } else if self.path.is_none() {
            Some("Save the level first: a sandbox is over a saved level")
        } else if self.unsaved {
            Some("Save the level first: a sandbox starts from the level as it's saved")
        } else if self.playing.is_some() {
            Some("Stop playing first")
        } else {
            None
        }
    }

    /// Starts a sandbox over the open level: every thing gets its tag, and the level as it is now is remembered.
    pub fn start_sandbox(&mut self, name: &str) -> Result<(), String> {
        if let Some(why) = self.sandbox_blocked() {
            return Err(why.into());
        }
        let level = self.path.clone().ok_or("save the level first")?;
        self.tag_registered();
        let w = &mut self.game.world;
        let mut next = w.query::<SandboxTag>().map(|(_, t)| t.0).max().unwrap_or(0) + 1;
        for e in w.entities() {
            if !w.has::<FromModel>(e) && !w.has::<SandboxTag>(e) {
                w.insert(e, SandboxTag(next));
                next += 1;
            }
        }
        let base = self.snapshot();
        self.stable = base.clone();
        let name = if name.trim().is_empty() { "Sandbox".to_string() } else { name.trim().to_string() };
        self.note(format!("Sandbox \"{name}\" started: changes from here don't touch {} until they're merged", level.display()));
        self.sandbox = Some(sandbox::Sandbox { name, level, base, ticked: Vec::new() });
        Ok(())
    }

    /// The changes made in the open sandbox.
    pub fn sandbox_changes(&self) -> Vec<Change> {
        self.sandbox.as_ref().map(|s| sandbox::changes(&s.base, &self.snapshot())).unwrap_or_default()
    }

    /// Merges the ticked changes into the level's file; the rest stay in the sandbox. Returns how many were merged.
    pub fn merge_sandbox(&mut self) -> Result<usize, String> {
        let now = self.snapshot();
        let sb = self.sandbox.as_mut().ok_or("no sandbox is open")?;
        if sb.ticked.is_empty() {
            return Err("tick the changes to merge first".into());
        }
        let (merged, given) = sandbox::merge(&sb.base, &now, &sb.ticked);
        hearth_save::save_whole(&sb.level, &sandbox::strip(&merged), false)?;
        let n = sb.ticked.len();
        sb.base = merged;
        sb.ticked.clear();
        let level = sb.level.clone();
        // What was made in the sandbox and merged is known by its tag from now on.
        let w = &mut self.game.world;
        for (index, tag) in given {
            if let Some(e) = w.entities().into_iter().find(|e| e.index as u64 == index) {
                w.insert(e, SandboxTag(tag));
            }
        }
        self.stable = self.snapshot();
        self.note(format!("merged {n} change{} into {}", if n == 1 { "" } else { "s" }, level.display()));
        Ok(n)
    }

    /// Keeps the open sandbox in its file (next to the level).
    pub fn save_sandbox(&mut self) -> Result<PathBuf, String> {
        let sb = self.sandbox.as_ref().ok_or("no sandbox is open")?;
        let saved = SavedSandbox { name: sb.name.clone(), base: sb.base.clone(), now: self.snapshot() };
        let file = saved.save(&sb.level)?;
        self.unsaved = false;
        Ok(file)
    }

    /// Leaves the sandbox: kept for later (`keep`) or thrown away; the level comes back as it is in its file.
    pub fn leave_sandbox(&mut self, keep: bool, renderer: &mut Renderer) -> Result<(), String> {
        let level = self.sandbox.as_ref().map(|s| s.level.clone()).ok_or("no sandbox is open")?;
        if keep {
            self.save_sandbox()?;
        }
        self.sandbox = None;
        self.open(&level, renderer)?;
        self.unsaved = false;
        Ok(())
    }

    /// Opens a kept sandbox over the open level.
    pub fn open_sandbox(&mut self, file: &Path, renderer: &mut Renderer) -> Result<(), String> {
        let level = self.path.clone().ok_or("open its level first")?;
        if self.sandbox.is_some() {
            return Err("a sandbox is open already".into());
        }
        let saved = SavedSandbox::load(file)?;
        self.tag_registered();
        self.restore(&saved.now, renderer)?;
        self.undo.clear();
        self.redo.clear();
        self.stable = self.snapshot();
        self.sandbox = Some(sandbox::Sandbox { name: saved.name, level, base: saved.base, ticked: Vec::new() });
        Ok(())
    }

    pub(crate) fn sandbox_box(&mut self, ui: &mut egui::Ui, renderer: &mut Renderer) {
        let Some(mut pane) = self.sandbox_pane.take() else { return };
        let mut close = false;
        enum Do {
            Start(String),
            Merge,
            Save,
            Leave(bool),
            Open(PathBuf),
        }
        let mut todo: Option<Do> = None;
        let changes = self.sandbox_changes();
        let blocked = self.sandbox_blocked();
        let kept = self.path.as_ref().map(|p| sandbox::list(p)).unwrap_or_default();
        if crate::tabs::shown(ui.ctx(), "Sandbox") {
            let sb = self.sandbox.as_mut();
            let open = sb.is_some();
            let mut sb = sb;
            crate::tabs::place(ui.ctx(), egui::Window::new("Sandbox").title_bar(false).default_size([1100.0, 760.0]).fade_in(false), "Sandbox").show(ui.ctx(), |ui| {
                crate::tabs::fill(ui);
                ui.horizontal(|ui| {
                    let _ = look::flame_tile(ui, 30.0);
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new("Sandbox").color(look::TEXT).strong());
                        ui.label(egui::RichText::new("Try changes without touching the level; merge the ones you like").color(look::DIM).small());
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(look::pill_button("Close")).clicked() {
                            close = true;
                        }
                    });
                });
                match &pane.said {
                    Some(Ok(s)) => {
                        let _ = look::chip(ui, s, look::GOOD);
                    }
                    Some(Err(e)) => {
                        ui.colored_label(look::BAD, e);
                    }
                    None => {}
                }
                ui.add_space(8.0);
                match sb.as_deref_mut() {
                    None => {
                        look::card().show(ui, |ui| {
                            ui.set_width(ui.available_width().max(1.0));
                            ui.label(look::heading("Start a sandbox", 15.0));
                            ui.horizontal(|ui| {
                                ui.add(egui::TextEdit::singleline(&mut pane.name).hint_text("What you're trying (a darker hall)").desired_width(360.0));
                                let start = ui.add_enabled(blocked.is_none(), look::ember_button("Start"));
                                let start = match blocked {
                                    Some(why) => start.on_disabled_hover_text(why),
                                    None => start,
                                };
                                if start.clicked() {
                                    todo = Some(Do::Start(pane.name.clone()));
                                }
                            });
                            if let Some(why) = blocked {
                                ui.label(egui::RichText::new(why).color(look::DIM));
                            }
                        });
                        ui.add_space(8.0);
                        look::card().show(ui, |ui| {
                            ui.set_width(ui.available_width().max(1.0));
                            ui.label(look::heading("Kept for later", 15.0));
                            if kept.is_empty() {
                                ui.label(egui::RichText::new("None for this level yet").color(look::DIM));
                            }
                            for f in &kept {
                                ui.horizontal(|ui| {
                                    ui.label(f.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default());
                                    if ui.add_enabled(open || blocked.is_none() || blocked == Some("Save the level first: a sandbox starts from the level as it's saved"), look::pill_button("Open")).clicked() {
                                        todo = Some(Do::Open(f.clone()));
                                    }
                                });
                            }
                        });
                    }
                    Some(sb) => {
                        egui::Frame::new().fill(look::PICKED).corner_radius(egui::CornerRadius::same(10)).inner_margin(egui::Margin::same(12)).show(ui, |ui| {
                            ui.set_width(ui.available_width().max(1.0));
                            ui.label(egui::RichText::new(format!("In the sandbox \"{}\": changes here don't touch {} until you merge them. Save keeps the sandbox.", sb.name, sb.level.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())).color(look::EMBER_TEXT));
                        });
                        ui.add_space(8.0);
                        look::card().show(ui, |ui| {
                            ui.set_width(ui.available_width().max(1.0));
                            ui.horizontal(|ui| {
                                ui.label(look::heading(format!("Changes ({})", changes.len()), 15.0));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.small_button("Tick none").clicked() {
                                        sb.ticked.clear();
                                    }
                                    if ui.small_button("Tick all").clicked() {
                                        sb.ticked = changes.iter().map(|c| c.key).collect();
                                    }
                                });
                            });
                            if changes.is_empty() {
                                ui.label(egui::RichText::new("Nothing changed yet: change the level and the changes show here").color(look::DIM));
                            }
                            egui::ScrollArea::vertical().id_salt("sandbox changes").max_height(420.0).show(ui, |ui| {
                                for c in &changes {
                                    let mut on = sb.ticked.contains(&c.key);
                                    let colour = match c.kind {
                                        sandbox::Kind::Added => look::GOOD,
                                        sandbox::Kind::Removed => look::BAD,
                                        sandbox::Kind::Changed(_) => look::TEXT,
                                    };
                                    if ui.checkbox(&mut on, egui::RichText::new(c.words()).color(colour)).changed() {
                                        if on {
                                            sb.ticked.push(c.key);
                                        } else {
                                            sb.ticked.retain(|k| *k != c.key);
                                        }
                                    }
                                }
                            });
                            sb.ticked.retain(|k: &Key| changes.iter().any(|c| c.key == *k));
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                if ui.add_enabled(!sb.ticked.is_empty(), look::ember_button("Merge the ticked into the level")).on_disabled_hover_text("Tick the changes to keep first").clicked() {
                                    todo = Some(Do::Merge);
                                }
                                if ui.add(look::pill_button("Save the sandbox")).clicked() {
                                    todo = Some(Do::Save);
                                }
                                if ui.add(look::pill_button("Keep it for later")).on_hover_text("Saved next to the level; the level comes back as it is").clicked() {
                                    todo = Some(Do::Leave(true));
                                }
                                if ui.add(look::pill_button("Throw it away")).on_hover_text("Every change not merged is gone; the level comes back as it is").clicked() {
                                    todo = Some(Do::Leave(false));
                                }
                            });
                        });
                    }
                }
            });
        }
        if let Some(d) = todo {
            pane.said = Some(match d {
                Do::Start(name) => self.start_sandbox(&name).map(|_| "Sandbox started: change away".to_string()),
                Do::Merge => self.merge_sandbox().map(|n| format!("Merged {n} into the level")),
                Do::Save => self.save_sandbox().map(|f| format!("Saved {}", f.display())),
                Do::Leave(keep) => self.leave_sandbox(keep, renderer).map(|_| if keep { "Kept for later; back to the level".to_string() } else { "Thrown away; back to the level".to_string() }),
                Do::Open(f) => self.open_sandbox(&f, renderer).map(|_| "Sandbox opened".to_string()),
            });
        }
        if !close {
            self.sandbox_pane = Some(pane);
        }
    }
}
