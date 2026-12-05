//! The crash screen, as approved: "The editor closed unexpectedly", when and what it was doing; that the work is safe
//! (the level's backup, and how long before the crash it was made); what happened in plain words; What the log says
//! (the report, which can be sent or copied); Just reopen (opens the backup, or the level) and Let Claude fix it and
//! reopen (greyed until Claude is in the editor).

use std::path::Path;

use crate::backup;
use crate::console_pane;
use crate::look;
use crate::Editor;

/// What a report says: (when it was written, seconds since 1970; what it was doing; what happened).
pub fn read_report(path: &Path, text: &str) -> (Option<u64>, Option<String>, Option<String>) {
    let when = path.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_prefix("crash-")).and_then(|n| n.split('-').next()).and_then(|n| n.parse().ok());
    let line = |key: &str| text.lines().find_map(|l| l.strip_prefix(key)).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    (when, line("Doing:"), line("What happened:"))
}

impl Editor {
    pub(crate) fn crash_screen(&mut self, ui: &mut egui::Ui, renderer: &mut hearth_render::Renderer) {
        let Some((path, text)) = self.crash_report.clone() else { return };
        let (when, doing, what) = read_report(&path, &text);
        let saved = backup::latest(&self.backup_dir);
        let mut close = false;
        let mut reopen = false;
        let mut fix = false;
        egui::Window::new("The editor closed unexpectedly").title_bar(false).resizable(false).anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 60.0)).fade_in(false).frame(egui::Frame::new().fill(look::PANEL).stroke(egui::Stroke::new(1.0, look::EMBER.gamma_multiply(0.45))).corner_radius(egui::CornerRadius::same(16)).inner_margin(egui::Margin::same(24))).show(ui.ctx(), |ui| {
            ui.set_width(520.0);
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(egui::vec2(40.0, 40.0), egui::Sense::hover());
                ui.painter().rect_filled(r, egui::CornerRadius::same(10), egui::Color32::from_rgb(0x4A, 0x22, 0x1C));
                ui.painter().circle_stroke(r.center(), 9.0, egui::Stroke::new(1.8, look::BAD));
                ui.painter().line_segment([r.center() + egui::vec2(0.0, -5.0), r.center() + egui::vec2(0.0, 1.5)], egui::Stroke::new(1.8, look::BAD));
                ui.painter().circle_filled(r.center() + egui::vec2(0.0, 4.5), 1.2, look::BAD);
                ui.vertical(|ui| {
                    ui.label(look::heading("The editor closed unexpectedly", 18.0));
                    let at = when.map(|w| console_pane::clock(w as i64, self.log_offset())[..5].to_string()).unwrap_or_default();
                    let mut line = at;
                    if let Some(d) = &doing {
                        line = if line.is_empty() { format!("while {d}") } else { format!("{line} · while {d}") };
                    }
                    ui.label(egui::RichText::new(line).color(look::DIM));
                });
            });
            ui.add_space(12.0);
            // Is the work safe?
            let (fill, words, colour) = match (&saved, when) {
                (Some(b), Some(w)) if b.made <= w + 5 => {
                    let name = b.level.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "The level".into());
                    (egui::Color32::from_rgb(0x1F, 0x2A, 0x1C), format!("Your work is safe: {name} was backed up {} before. Just reopen opens the backup.", backup::how_long(w.saturating_sub(b.made))), look::GOOD_TEXT)
                }
                (Some(b), _) => {
                    let name = b.level.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "The level".into());
                    (egui::Color32::from_rgb(0x1F, 0x2A, 0x1C), format!("{name} has a backup of changes that weren't saved. Just reopen opens it."), look::GOOD_TEXT)
                }
                (None, _) => (look::CARD, "There were no changes waiting to be saved (levels with changes are backed up every two minutes).".to_string(), look::SOFT),
            };
            egui::Frame::new().fill(fill).corner_radius(egui::CornerRadius::same(10)).inner_margin(egui::Margin::symmetric(12, 10)).show(ui, |ui| {
                ui.set_width(ui.available_width().max(1.0));
                ui.label(egui::RichText::new(words).color(colour));
            });
            ui.add_space(10.0);
            ui.label(egui::RichText::new(what.clone().map(|w| format!("What happened: {w}.")).unwrap_or_else(|| "It stopped without a message from Rust (a graphics driver or another library); the report has what was known.".into())).color(look::SOFT));
            ui.add_space(8.0);
            egui::Frame::new().fill(look::BACK).corner_radius(egui::CornerRadius::same(8)).inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
                ui.set_width(ui.available_width().max(1.0));
                egui::CollapsingHeader::new(egui::RichText::new("What the log says").color(look::SOFT)).default_open(false).show(ui, |ui| {
                    ui.weak(path.display().to_string());
                    egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                        ui.add(egui::Label::new(egui::RichText::new(&text).monospace().size(11.0)).wrap());
                    });
                    ui.add(egui::TextEdit::multiline(&mut self.crash_note).hint_text("What were you doing? (sent with it)").desired_rows(2).desired_width(f32::INFINITY));
                    let sent = self.crash_sent.as_ref().and_then(|s| s.lock().ok().and_then(|r| r.clone()));
                    let sending = self.crash_sent.is_some() && sent.is_none();
                    ui.horizontal(|ui| {
                        if ui.add_enabled(!sending && !matches!(sent, Some(Ok(_))), look::pill_button("Send the report")).on_hover_text("To Hearth's log service, kept 14 days under a code").clicked() {
                            let cell = std::sync::Arc::new(std::sync::Mutex::new(None));
                            let (c, p, note) = (cell.clone(), path.clone(), self.crash_note.clone());
                            std::thread::spawn(move || {
                                let r = crate::crash::send(&p, &note);
                                if let Ok(mut c) = c.lock() {
                                    *c = Some(r);
                                }
                            });
                            self.crash_sent = Some(cell);
                        }
                        if ui.add(look::pill_button("Copy the report")).clicked() {
                            ui.ctx().copy_text(text.clone());
                        }
                    });
                    match &sent {
                        Some(Ok(code)) => {
                            ui.colored_label(look::GOOD_TEXT, format!("Sent. Its code is {code}"));
                        }
                        Some(Err(e)) => {
                            ui.colored_label(look::BAD, format!("{e} (Send the report tries again)"));
                        }
                        None if sending => {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label("Sending…");
                            });
                            ui.ctx().request_repaint();
                        }
                        None => {}
                    }
                });
            });
            ui.add_space(14.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(look::ember_button("Let Claude fix it and reopen")).clicked() {
                    fix = true;
                    reopen = saved.is_some();
                    close = true;
                }
                if ui.add(look::pill_button("Just reopen")).on_hover_text(if saved.is_some() { "Opens the backup (Save puts it over the level)" } else { "Carries on" }).clicked() {
                    reopen = saved.is_some();
                    close = true;
                }
            });
        });
        if reopen {
            if let Some(b) = saved {
                if let Err(e) = self.open_backup(&b, renderer) {
                    self.note(format!("Couldn't open the backup: {e}"));
                }
            }
        }
        if fix {
            self.let_claude_fix(ui.ctx(), "The Hearth Engine editor (Rust) closed unexpectedly", &format!("Crash report: {}\n\n{text}", path.display()));
        }
        if close {
            crate::crash::mark_seen(&path);
            self.crash_report = None;
            self.crash_sent = None;
            self.crash_note.clear();
        }
    }

    /// Opens a backup as the level it's of, with its changes waiting to be saved (nothing is written over the level
    /// until Save). It's read from a hidden copy next to the level, so the level's models and scripts are found.
    pub fn open_backup(&mut self, b: &backup::Backup, renderer: &mut hearth_render::Renderer) -> Result<(), String> {
        let folder = b.level.parent().ok_or("the level's folder isn't known")?;
        let copy = folder.join(".restored-level.json");
        let bytes = std::fs::read(&b.file).map_err(|e| format!("couldn't read {} ({e})", b.file.display()))?;
        hearth_save::write_atomic(&copy, &bytes)?;
        let opened = self.open(&copy, renderer);
        let _ = std::fs::remove_file(&copy);
        let _ = std::fs::remove_file(copy.with_extension("json.bak"));
        opened?;
        self.settings.values.recent.retain(|p| !p.ends_with(".restored-level.json"));
        self.remember_level(&b.level);
        self.path = Some(b.level.clone());
        self.unsaved = true;
        self.note(format!("opened the backup of {} (Save puts it over the level)", b.level.display()));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_report_says_when_what_and_what_it_was_doing() {
        let text = "Hearth Engine editor 1.1 stopped unexpectedly.\n\nWhat happened: a light was too small\nWhere: x.rs:1\nThread: main\nGraphics: test\nDoing: entering Play\n";
        let (when, doing, what) = super::read_report(std::path::Path::new("/tmp/crash-1733300000-123.txt"), text);
        assert_eq!(when, Some(1_733_300_000));
        assert_eq!(doing.as_deref(), Some("entering Play"));
        assert_eq!(what.as_deref(), Some("a light was too small"));
    }
}
