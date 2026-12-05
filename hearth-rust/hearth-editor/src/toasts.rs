//! The little cards at the top right (the approved crash and notices screen): a build that failed (Open build log),
//! memory getting low (and what the editor does about it), and something that went wrong (Open the log). They go by
//! themselves after a while, or when clicked.

use std::time::{Duration, Instant};

use crate::look;
use crate::Editor;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Something failed (ember).
    Bad,
    /// Something to keep an eye on (amber).
    Careful,
    /// Something went well (green).
    Good,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    OpenBuildLog,
    OpenLog,
}

#[derive(Clone, Debug)]
pub struct Toast {
    pub title: String,
    pub text: String,
    pub kind: Kind,
    pub made: Instant,
    pub action: Option<(&'static str, Action)>,
    /// "Let Claude fix it" (sends the card's problem to Claude).
    pub claude: bool,
}

/// How long a card stays.
pub const STAYS: Duration = Duration::from_secs(45);
/// Below this much free memory, it says so (once, until there's plenty again).
pub const LOW_MB: u64 = 1536;
pub const PLENTY_MB: u64 = 2048;

/// "just now", "2 min ago".
pub fn ago(secs: u64) -> String {
    if secs < 60 {
        "just now".into()
    } else {
        format!("{} min ago", secs / 60)
    }
}

/// The memory card's words: how much is left and what the editor does about it.
pub fn memory_words(free_mb: u64, never_freeze: bool) -> String {
    let gb = free_mb as f32 / 1024.0;
    if never_freeze {
        format!("{gb:.1} GB left. Builds start fewer jobs at once so the computer doesn't freeze.")
    } else {
        format!("{gb:.1} GB left. Turn on Never let builds freeze the computer (Settings › Performance) so builds start fewer jobs at once.")
    }
}

#[derive(Default)]
pub struct Watch {
    pub memory_low: bool,
    pub build_failed: bool,
    pub checked: Option<Instant>,
}

impl Editor {
    pub fn toast(&mut self, toast: Toast) {
        if self.toasts.iter().any(|t| t.title == toast.title && t.text == toast.text) {
            return;
        }
        self.toasts.push(toast);
        let n = self.toasts.len();
        if n > 3 {
            self.toasts.drain(..n - 3);
        }
    }

    /// Looks for a failed build and low memory (memory every 5 seconds).
    pub(crate) fn watch_for_toasts(&mut self) {
        let built = self.hub_build.lock().map(|b| b.clone()).unwrap_or_default();
        match (&built.stopped, built.running) {
            (Some(_), false) if !self.watch.build_failed => {
                self.watch.build_failed = true;
                let line = built.line();
                self.toast(Toast { title: "Build failed".into(), text: line, kind: Kind::Bad, made: Instant::now(), action: Some(("Open build log", Action::OpenBuildLog)), claude: true });
            }
            (_, true) => self.watch.build_failed = false,
            _ => {}
        }
        if self.watch.checked.is_none_or(|c| c.elapsed() > Duration::from_secs(5)) {
            self.watch.checked = Some(Instant::now());
            if let Some(free) = crate::settings_pane::free_mb() {
                if free < LOW_MB && !self.watch.memory_low {
                    self.watch.memory_low = true;
                    let text = memory_words(free, self.settings.values.never_freeze);
                    self.toast(Toast { title: "Memory is getting low".into(), text, kind: Kind::Careful, made: Instant::now(), action: None, claude: false });
                } else if free > PLENTY_MB {
                    self.watch.memory_low = false;
                }
            }
        }
    }

    pub(crate) fn toasts_area(&mut self, ui: &mut egui::Ui) {
        self.toasts.retain(|t| t.made.elapsed() < STAYS);
        if self.toasts.is_empty() {
            return;
        }
        ui.ctx().request_repaint_after(Duration::from_secs(1));
        let mut gone: Option<usize> = None;
        let mut act: Option<Action> = None;
        let mut fix: Option<(String, String)> = None;
        egui::Area::new(ui.scope_id().with("toasts")).anchor(egui::Align2::RIGHT_TOP, egui::vec2(-16.0, 72.0)).order(egui::Order::Foreground).fade_in(false).show(ui.ctx(), |ui| {
            ui.set_width(420.0);
            for (k, t) in self.toasts.iter().enumerate().rev() {
                let (edge, title) = match t.kind {
                    Kind::Bad => (look::EMBER.gamma_multiply(0.6), look::EMBER_TEXT),
                    Kind::Careful => (egui::Color32::from_rgb(0x8A, 0x6E, 0x3A), egui::Color32::from_rgb(0xF0, 0xC0, 0x6A)),
                    Kind::Good => (look::GOOD.gamma_multiply(0.5), look::GOOD_TEXT),
                };
                let r = egui::Frame::new().fill(look::PANEL).stroke(egui::Stroke::new(1.0, edge)).corner_radius(egui::CornerRadius::same(12)).inner_margin(egui::Margin::same(16)).show(ui, |ui| {
                    ui.set_width(388.0);
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(&t.title).color(title).strong());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(egui::RichText::new(ago(t.made.elapsed().as_secs())).color(look::DIM).small());
                        });
                    });
                    ui.label(egui::RichText::new(&t.text).color(look::SOFT));
                    if t.claude || t.action.is_some() {
                        ui.horizontal(|ui| {
                            if t.claude {
                                if ui.add(look::ember_button("Let Claude fix it")).clicked() {
                                    fix = Some((t.title.clone(), t.text.clone()));
                                    gone = Some(k);
                                }
                            }
                            if let Some((words, a)) = t.action {
                                if ui.add(look::pill_button(words)).clicked() {
                                    act = Some(a);
                                    gone = Some(k);
                                }
                            }
                        });
                    }
                });
                if r.response.interact(egui::Sense::click()).on_hover_text("Click to put it away").clicked() {
                    gone = Some(k);
                }
                ui.add_space(10.0);
            }
        });
        if let Some(k) = gone {
            self.toasts.remove(k);
        }
        if let Some((title, text)) = fix {
            self.let_claude_fix(ui.ctx(), &title, &text);
        }
        match act {
            Some(Action::OpenBuildLog) => (self.show_profiler, self.show_order, self.show_build_tab) = (false, false, true),
            Some(Action::OpenLog) => self.console_pane = Some(crate::console_pane::ConsolePane { level: Some(crate::console_pane::Level::Error), ..Default::default() }),
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_cards_say_how_long_ago_and_what_memory_does() {
        assert_eq!(super::ago(10), "just now");
        assert_eq!(super::ago(130), "2 min ago");
        assert!(super::memory_words(1126, true).starts_with("1.1 GB left. Builds start fewer jobs"));
        assert!(super::memory_words(1126, false).contains("Settings › Performance"));
    }
}
