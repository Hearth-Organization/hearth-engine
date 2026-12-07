//! Console and logs (HearthConsolePane), as approved: every message the editor and the game give, kept in a log
//! file for each run (so earlier runs can be looked through and sent), by where it came from (Editor, Game, Asset
//! processing, Build, Hub and setup) and how bad it is (errors, warnings, info), with the console's commands at the
//! bottom and the picked message on the right (copied for a chat; Claude's own help is greyed until Claude is in
//! the editor).

use std::io::Write;
use std::path::{Path, PathBuf};

use crate::look;
use crate::Editor;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Error,
    Warning,
    Info,
}

impl Level {
    pub fn word(self) -> &'static str {
        match self {
            Level::Error => "Error",
            Level::Warning => "Warning",
            Level::Info => "Info",
        }
    }

    fn colour(self) -> egui::Color32 {
        match self {
            Level::Error => look::BAD,
            Level::Warning => egui::Color32::from_rgb(0xF0, 0xC0, 0x6A),
            Level::Info => look::SOFT,
        }
    }

    fn from_word(w: &str) -> Level {
        match w {
            "Error" => Level::Error,
            "Warning" => Level::Warning,
            _ => Level::Info,
        }
    }
}

/// Where messages come from (the approved Sources list).
pub const SOURCES: [&str; 5] = ["Editor", "Game", "Asset processing", "Build", "Hub and setup"];

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// The clock time it was given (HH:MM:SS, this computer's time).
    pub time: String,
    pub level: Level,
    pub source: String,
    pub text: String,
}

/// How bad a message is, from its words (the editor's notes say what went wrong in plain words).
pub fn level_of(text: &str) -> Level {
    // "0 failed", "no errors": a count of none is good news (Dec 7: "tests: 1 passed, 0 failed" came up as
    // "Something went wrong").
    let mut t = text.to_lowercase();
    for none in ["0 failed", "0 errors", "0 error", "no errors", "nothing failed", "none failed"] {
        if let Some(i) = t.find(none) {
            let before_is_digit = t[..i].chars().last().is_some_and(|c| c.is_ascii_digit());
            if !before_is_digit {
                t.replace_range(i..i + none.len(), "");
            }
        }
    }
    let error = ["couldn't", "can't", "cannot", "failed", "error", "broken", "isn't a setting", "panicked", "crashed", "not saved", "wasn't saved", "didn't build", "the part stopped"];
    let warning = ["warning", "missing", "not found", "skipped", "slow", "isn't", "aren't", "no longer", "careful"];
    if error.iter().any(|w| t.contains(w)) {
        Level::Error
    } else if warning.iter().any(|w| t.contains(w)) {
        Level::Warning
    } else {
        Level::Info
    }
}

/// HH:MM:SS of a moment (seconds since 1970) moved by `offset` seconds (this computer's time zone).
pub fn clock(unix: i64, offset: i64) -> String {
    let s = (unix + offset).rem_euclid(86_400);
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

/// This computer's distance from UTC in seconds (asked once; UTC when it can't tell).
pub fn utc_offset() -> i64 {
    let out = std::process::Command::new("date").arg("+%z").output().ok();
    let text = out.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    parse_offset(&text).unwrap_or(0)
}

/// "+0530" → 19800, "-0600" → -21600.
pub fn parse_offset(t: &str) -> Option<i64> {
    let (sign, rest) = match t.as_bytes().first()? {
        b'+' => (1, &t[1..]),
        b'-' => (-1, &t[1..]),
        _ => return None,
    };
    if rest.len() != 4 || !rest.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let h: i64 = rest[..2].parse().ok()?;
    let m: i64 = rest[2..].parse().ok()?;
    Some(sign * (h * 3600 + m * 60))
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Where the logs are kept: `$XDG_STATE_HOME/hearth-engine/logs` (`HEARTH_LOG_DIR` wins).
pub fn logs_dir() -> PathBuf {
    if let Some(p) = std::env::var_os("HEARTH_LOG_DIR") {
        return PathBuf::from(p);
    }
    let state = std::env::var_os("XDG_STATE_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state"))).unwrap_or_else(|| PathBuf::from("."));
    state.join("hearth-engine").join("logs")
}

/// A line of a log file: time, level, source and text with tabs between (tabs and line breaks in the text kept as
/// \t and \n).
pub fn to_file_line(l: &Line) -> String {
    let text = l.text.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n");
    format!("{}\t{}\t{}\t{}", l.time, l.level.word(), l.source, text)
}

pub fn from_file_line(s: &str) -> Option<Line> {
    let mut parts = s.splitn(4, '\t');
    let (time, level, source, text) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some(o) => out.push(o),
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    Some(Line { time: time.to_string(), level: Level::from_word(level), source: source.to_string(), text: out })
}

/// This run's messages, also written to its own log file as they come (so they're there after a crash).
pub struct Log {
    pub lines: Vec<Line>,
    pub dir: PathBuf,
    /// This run's file (made with the first message; None when it couldn't be).
    pub file: Option<PathBuf>,
    pub started: i64,
    offset: i64,
    /// Why the file couldn't be written (said once).
    pub problem: Option<String>,
}

/// The most messages kept in memory (the file keeps every one).
pub const KEEP: usize = 5000;

impl Log {
    pub fn new(dir: &Path) -> Log {
        Log { lines: Vec::new(), dir: dir.to_path_buf(), file: None, started: now(), offset: utc_offset(), problem: None }
    }

    pub fn push(&mut self, source: &str, text: &str) {
        let line = Line { time: clock(now(), self.offset), level: level_of(text), source: source.to_string(), text: text.to_string() };
        if self.problem.is_none() {
            let file = self.file.clone().unwrap_or_else(|| self.dir.join(format!("editor-{}.log", self.started)));
            let wrote = std::fs::create_dir_all(&self.dir).and_then(|_| std::fs::OpenOptions::new().create(true).append(true).open(&file)).and_then(|mut f| writeln!(f, "{}", to_file_line(&line)));
            match wrote {
                Ok(()) => self.file = Some(file),
                Err(e) => self.problem = Some(format!("The log couldn't be saved in {} ({e}); this run's messages are only shown here.", self.dir.display())),
            }
        }
        self.lines.push(line);
        if self.lines.len() > KEEP {
            self.lines.drain(..self.lines.len() - KEEP);
        }
    }

    pub fn count(&self, level: Level) -> usize {
        self.lines.iter().filter(|l| l.level == level).count()
    }

    pub fn from_source(&self, source: &str) -> usize {
        self.lines.iter().filter(|l| l.source == source).count()
    }
}

/// An earlier run's log.
#[derive(Clone, Debug)]
pub struct Run {
    pub file: PathBuf,
    /// "Today 03:35", "Yesterday 22:10", "3 days ago 09:00".
    pub when: String,
    /// Where most of its messages came from.
    pub what: String,
    pub errors: usize,
}

/// The earlier runs' logs, newest first (not this run's).
pub fn earlier_runs(dir: &Path, this: Option<&Path>, offset: i64) -> Vec<Run> {
    let mut runs: Vec<(i64, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| Some(p.as_path()) != this)
        .filter_map(|p| {
            let stamp = p.file_name()?.to_str()?.strip_prefix("editor-")?.strip_suffix(".log")?.parse().ok()?;
            Some((stamp, p))
        })
        .collect();
    runs.sort_by_key(|r| std::cmp::Reverse(r.0));
    let today = (now() + offset).div_euclid(86_400);
    runs.into_iter()
        .take(20)
        .map(|(stamp, file)| {
            let lines = read_run(&file);
            let day = (stamp + offset).div_euclid(86_400);
            let when = match today - day {
                0 => "Today".to_string(),
                1 => "Yesterday".to_string(),
                n => format!("{n} days ago"),
            };
            let mut by: Vec<(&str, usize)> = SOURCES.iter().map(|s| (*s, lines.iter().filter(|l| l.source == *s).count())).collect();
            by.sort_by_key(|b| std::cmp::Reverse(b.1));
            let what = by.first().filter(|b| b.1 > 0).map(|b| b.0).unwrap_or("Editor").to_string();
            Run { when: format!("{when} {}", &clock(stamp, offset)[..5]), what, errors: lines.iter().filter(|l| l.level == Level::Error).count(), file }
        })
        .collect()
}

/// A log file's messages (lines it can't read are left out).
pub fn read_run(file: &Path) -> Vec<Line> {
    std::fs::read_to_string(file).unwrap_or_default().lines().filter_map(from_file_line).collect()
}

/// The words copied for a chat: the message and where it came from.
pub fn for_chat(l: &Line) -> String {
    format!("Hearth Engine {} ({}, {} at {}):\n{}", env!("CARGO_PKG_VERSION"), l.source, l.level.word().to_lowercase(), l.time, l.text)
}

/// The window's own state.
#[derive(Default)]
pub struct ConsolePane {
    /// None: every level.
    pub level: Option<Level>,
    /// None: everything.
    pub source: Option<String>,
    pub search: String,
    /// The picked message (its place in the list shown).
    pub picked: Option<usize>,
    pub command: String,
    /// An earlier run being looked through (its file and messages).
    pub viewing: Option<(Run, Vec<Line>)>,
    pub runs: Option<Vec<Run>>,
}

/// The messages that pass the filters.
pub fn shown<'a>(lines: &'a [Line], level: Option<Level>, source: Option<&str>, search: &str) -> Vec<&'a Line> {
    let words = search.to_lowercase();
    lines.iter().filter(|l| level.is_none_or(|v| l.level == v)).filter(|l| source.is_none_or(|s| l.source == s)).filter(|l| words.is_empty() || l.text.to_lowercase().contains(&words)).collect()
}

impl Editor {
    /// This computer's distance from UTC in seconds (for clock times).
    pub fn log_offset(&self) -> i64 {
        self.log.offset
    }

    pub(crate) fn console_window(&mut self, ui: &mut egui::Ui) {
        let Some(mut pane) = self.console_pane.take() else { return };
        let mut open = true;
        let offset = self.log.offset;
        if pane.runs.is_none() {
            pane.runs = Some(earlier_runs(&self.log.dir, self.log.file.as_deref(), offset));
        }
        let mut run_line: Option<String> = None;
        let mut ask_claude: Option<(String, String)> = None;
        let mut ask_latest = false;
        let bridge_up = self.bridge.is_some();
        // An earlier run looked through: taken out while the window is drawn, changed after.
        let viewing = pane.viewing.take();
        let mut new_view: Option<Option<(Run, Vec<Line>)>> = None;
        if crate::tabs::shown(ui.ctx(), "Console and logs") {
            crate::tabs::place(ui.ctx(), egui::Window::new("Console and logs").title_bar(false).default_size([1500.0, 860.0]).fade_in(false), "Console and logs").show(ui.ctx(), |ui| {
                crate::tabs::fill(ui);
                let lines: &[Line] = match &viewing {
                    Some((_, l)) => l,
                    None => &self.log.lines,
                };
                let picked_line = pane.picked.and_then(|k| shown(lines, pane.level, pane.source.as_deref(), &pane.search).get(k).map(|l| (*l).clone()));
                // The header.
                ui.horizontal(|ui| {
                    let _ = look::flame_tile(ui, 30.0);
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new("Console and logs").color(look::TEXT).strong());
                        ui.label(egui::RichText::new(format!("Saved to {}", self.log.dir.display())).color(look::DIM).small());
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(look::pill_button("Close")).clicked() {
                            open = false;
                        }
                        if ui.add(look::ember_button("Ask Claude about this error")).on_hover_text("Sends the newest error, with where it came from, to Claude").clicked() {
                            ask_latest = true;
                        }
                        if ui.add(look::pill_button("Open logs folder")).clicked() {
                            let _ = std::fs::create_dir_all(&self.log.dir);
                            if let Err(e) = std::process::Command::new("xdg-open").arg(&self.log.dir).spawn() {
                                ui.ctx().copy_text(self.log.dir.display().to_string());
                                run_line = Some(format!("Couldn't open the logs folder ({e}); its path is copied, paste it in Files."));
                            }
                        }
                        let _ = look::chip(ui, if bridge_up { "Claude's link is on" } else { "Claude's link is off" }, if bridge_up { look::GOOD_TEXT } else { look::FAINT });
                    });
                });
                ui.add_space(8.0);
                ui.horizontal_top(|ui| {
                    // Sources and earlier runs.
                    look::card().show(ui, |ui| ui.vertical(|ui| {
                        ui.set_width(220.0);
                        ui.set_min_height(720.0);
                        ui.label(egui::RichText::new("Sources").color(look::TEXT).strong());
                        let entry = |ui: &mut egui::Ui, name: &str, n: usize, on: bool| -> bool {
                            let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 30.0), egui::Sense::click());
                            if on {
                                ui.painter().rect_filled(r, egui::CornerRadius::same(8), look::PICKED);
                            } else if resp.hovered() {
                                ui.painter().rect_filled(r, egui::CornerRadius::same(8), look::CARD);
                            }
                            let c = if on { look::EMBER_TEXT } else { look::TEXT };
                            ui.painter().text(r.left_center() + egui::vec2(10.0, 0.0), egui::Align2::LEFT_CENTER, name, egui::FontId::proportional(13.5), c);
                            ui.painter().text(r.right_center() - egui::vec2(10.0, 0.0), egui::Align2::RIGHT_CENTER, n.to_string(), egui::FontId::proportional(13.0), if on { look::EMBER_TEXT } else { look::DIM });
                            resp.clicked()
                        };
                        if entry(ui, "Everything", lines.len(), pane.source.is_none()) {
                            pane.source = None;
                            pane.picked = None;
                        }
                        for s in SOURCES {
                            let n = lines.iter().filter(|l| l.source == s).count();
                            if entry(ui, s, n, pane.source.as_deref() == Some(s)) {
                                pane.source = Some(s.to_string());
                                pane.picked = None;
                            }
                        }
                        ui.separator();
                        ui.label(egui::RichText::new("Earlier runs").color(look::TEXT).strong());
                        let mut back = false;
                        let mut look_at: Option<Run> = None;
                        if viewing.is_some() && ui.add(look::pill_button("Back to this run")).clicked() {
                            back = true;
                        }
                        let runs = pane.runs.clone().unwrap_or_default();
                        if runs.is_empty() {
                            ui.label(egui::RichText::new("None yet: each time the editor runs, its log is kept here.").color(look::DIM).small());
                        }
                        for run in runs.iter().take(8) {
                            let on = viewing.as_ref().is_some_and(|(r, _)| r.file == run.file);
                            let resp = egui::Frame::new().fill(if on { look::PICKED } else { egui::Color32::TRANSPARENT }).corner_radius(egui::CornerRadius::same(8)).inner_margin(egui::Margin::symmetric(10, 6)).show(ui, |ui| {
                                ui.set_width(ui.available_width().max(1.0));
                                ui.label(egui::RichText::new(format!("{} · {}", run.when, run.what)).color(look::TEXT));
                                let (t, c) = match run.errors {
                                    0 => ("No errors".to_string(), look::DIM),
                                    1 => ("1 error".to_string(), look::EMBER),
                                    n => (format!("{n} errors"), look::EMBER),
                                };
                                ui.label(egui::RichText::new(t).color(c).small());
                            });
                            if resp.response.interact(egui::Sense::click()).on_hover_text("Look through this run's messages").clicked() {
                                look_at = Some(run.clone());
                            }
                        }
                        if back {
                            new_view = Some(None);
                            pane.picked = None;
                        }
                        if let Some(run) = look_at {
                            let l = read_run(&run.file);
                            new_view = Some(Some((run, l)));
                            pane.picked = None;
                        }
                    }));
                    // The messages.
                    let middle = (ui.available_width() - 390.0).max(420.0);
                    ui.vertical(|ui| {
                        ui.set_width(middle);
                        ui.horizontal(|ui| {
                            let pill = |ui: &mut egui::Ui, text: String, on: bool, colour: egui::Color32| -> bool {
                                let b = egui::Button::new(egui::RichText::new(text).color(if on { look::ON_EMBER } else { colour })).fill(if on { look::TEXT } else { egui::Color32::TRANSPARENT }).stroke(egui::Stroke::new(1.0, if on { look::TEXT } else { colour.gamma_multiply(0.5) })).corner_radius(egui::CornerRadius::same(14));
                                ui.add(b).clicked()
                            };
                            let errors = lines.iter().filter(|l| l.level == Level::Error).count();
                            let warnings = lines.iter().filter(|l| l.level == Level::Warning).count();
                            if pill(ui, "All".into(), pane.level.is_none(), look::TEXT) {
                                pane.level = None;
                                pane.picked = None;
                            }
                            if pill(ui, format!("Errors {errors}"), pane.level == Some(Level::Error), Level::Error.colour()) {
                                pane.level = Some(Level::Error);
                                pane.picked = None;
                            }
                            if pill(ui, format!("Warnings {warnings}"), pane.level == Some(Level::Warning), Level::Warning.colour()) {
                                pane.level = Some(Level::Warning);
                                pane.picked = None;
                            }
                            if pill(ui, "Info".into(), pane.level == Some(Level::Info), look::TEXT) {
                                pane.level = Some(Level::Info);
                                pane.picked = None;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.add(egui::TextEdit::singleline(&mut pane.search).hint_text("Filter messages").desired_width(280.0)).changed() {
                                    pane.picked = None;
                                }
                            });
                        });
                        ui.add_space(6.0);
                        let list = shown(lines, pane.level, pane.source.as_deref(), &pane.search);
                        look::card().show(ui, |ui| ui.vertical(|ui| {
                            ui.set_width(ui.available_width().max(1.0));
                            ui.set_min_height(640.0);
                            if list.is_empty() {
                                ui.label(egui::RichText::new(if lines.is_empty() { "No messages yet." } else { "No messages match: try All or clear the filter." }).color(look::DIM));
                            }
                            egui::ScrollArea::vertical().max_height(640.0).stick_to_bottom(true).show(ui, |ui| {
                                for (k, l) in list.iter().enumerate() {
                                    let on = pane.picked == Some(k);
                                    let resp = egui::Frame::new().fill(if on { look::PICKED } else { egui::Color32::TRANSPARENT }).corner_radius(egui::CornerRadius::same(6)).inner_margin(egui::Margin::symmetric(6, 2)).show(ui, |ui| {
                                        ui.set_width(ui.available_width().max(1.0));
                                        ui.horizontal(|ui| {
                                            ui.label(egui::RichText::new(&l.time).monospace().color(look::FAINT));
                                            ui.add_sized([64.0, 16.0], egui::Label::new(egui::RichText::new(l.level.word()).monospace().color(l.level.colour())));
                                            ui.add_sized([130.0, 16.0], egui::Label::new(egui::RichText::new(&l.source).monospace().color(look::DIM)).truncate());
                                            ui.add(egui::Label::new(egui::RichText::new(&l.text).monospace().color(look::TEXT)).truncate());
                                        });
                                    });
                                    if resp.response.interact(egui::Sense::click()).clicked() {
                                        pane.picked = Some(k);
                                    }
                                }
                            });
                        }));
                        ui.add_space(6.0);
                        // The console's commands (the same console as the game's ` key).
                        egui::Frame::new().fill(look::PANEL).stroke(egui::Stroke::new(1.0, look::LINE)).corner_radius(egui::CornerRadius::same(10)).inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(">").monospace().color(look::EMBER));
                                let r = ui.add(egui::TextEdit::singleline(&mut pane.command).hint_text("Console command, for example r_fullscreen 1 (help lists them)").font(egui::TextStyle::Monospace).frame(egui::Frame::NONE).desired_width(ui.available_width()));
                                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && !pane.command.trim().is_empty() {
                                    run_line = Some(std::mem::take(&mut pane.command));
                                    r.request_focus();
                                }
                            });
                        });
                    });
                    // The picked message.
                    look::card().show(ui, |ui| ui.vertical(|ui| {
                        ui.set_width(320.0);
                        ui.set_min_height(720.0);
                        match &picked_line {
                            None => {
                                ui.label(egui::RichText::new("Pick a message to see it here.").color(look::DIM));
                            }
                            Some(l) => {
                                ui.label(egui::RichText::new(l.level.word()).color(l.level.colour()).strong());
                                let title = l.text.split(['.', '\n', '(']).next().unwrap_or(&l.text).trim();
                                ui.label(look::heading(title, 15.0));
                                ui.label(egui::RichText::new(format!("{} · {}", l.source, l.time)).color(look::DIM));
                                egui::Frame::new().fill(look::BACK).corner_radius(egui::CornerRadius::same(8)).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
                                    ui.set_width(ui.available_width().max(1.0));
                                    ui.label(egui::RichText::new(&l.text).monospace().color(look::SOFT));
                                });
                                ui.add_space(8.0);
                                ui.label(egui::RichText::new("What Claude found").color(look::FAINT).strong());
                                ui.label(egui::RichText::new("Let Claude fix it sends this to Claude with where it came from (claude.ai opens; the message is on the clipboard too). Copy for chat only copies it.").color(look::FAINT));
                                ui.add_space(12.0);
                                let w = ui.available_width();
                                if ui.add(look::ember_button("Let Claude fix it").min_size(egui::vec2(w, 34.0))).clicked() {
                                    ask_claude = Some((format!("Fix this from the Hearth Engine editor's log: {title}"), for_chat(l)));
                                }
                                if ui.add(look::pill_button("Copy for chat").min_size(egui::vec2(w, 34.0))).clicked() {
                                    ui.ctx().copy_text(for_chat(l));
                                }
                            }
                        }
                    }));
                });
            });
        }
        pane.viewing = match new_view {
            Some(v) => v,
            None => viewing,
        };
        if ask_latest {
            match self.log.lines.iter().rev().find(|l| l.level == Level::Error) {
                Some(l) => {
                    let title = l.text.split(['.', '\n', '(']).next().unwrap_or(&l.text).trim().to_string();
                    ask_claude = Some((format!("Fix this from the Hearth Engine editor's log: {title}"), for_chat(l)));
                }
                None => self.note("There's no error in the log to ask about"),
            }
        }
        if let Some((title, details)) = ask_claude {
            self.let_claude_fix(ui.ctx(), &title, &details);
        }
        if let Some(line) = run_line {
            if line.starts_with("Couldn't open the logs folder") {
                self.note(line);
            } else {
                let answer = hearth_game::console::run(&mut self.game.world, line.trim());
                self.log.push("Editor", &format!("> {}", line.trim()));
                if !answer.is_empty() {
                    self.log.push("Game", &answer);
                }
            }
        }
        if open {
            self.console_pane = Some(pane);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_are_sorted_kept_and_read_back() {
        assert_eq!(level_of("Couldn't open the level (no such file)"), Level::Error);
        assert_eq!(level_of("the sky texture is missing"), Level::Warning);
        assert_eq!(level_of("tests: 1 passed, 0 failed"), Level::Info, "none failed is good news");
        assert_eq!(level_of("tests: 1 passed, 10 failed"), Level::Error);
        assert_eq!(level_of("part door didn't build: src/lib.rs:3:5: error"), Level::Error);
        assert_eq!(level_of("playing: physics runs"), Level::Info);
        assert_eq!(parse_offset("-0600"), Some(-21_600));
        assert_eq!(parse_offset("+0530"), Some(19_800));
        assert_eq!(parse_offset("junk"), None);
        assert_eq!(clock(3_600 * 15 + 61, -21_600), "09:01:01");
        let l = Line { time: "09:01:01".into(), level: Level::Warning, source: "Asset processing".into(), text: "two\tparts\nand a \\ slash".into() };
        assert_eq!(from_file_line(&to_file_line(&l)), Some(l));

        let dir = std::env::temp_dir().join(format!("hearth-logs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("editor-1000.log"), "03:31:00\tError\tHub and setup\tcouldn't\n03:31:01\tInfo\tHub and setup\tready\n").unwrap();
        let mut log = Log::new(&dir);
        log.push("Editor", "Couldn't save the level");
        log.push("Game", "playing");
        assert_eq!((log.count(Level::Error), log.from_source("Game")), (1, 1));
        let file = log.file.clone().expect("this run's log is written");
        assert_eq!(read_run(&file).len(), 2, "every message is in the file as it comes");
        let runs = earlier_runs(&dir, Some(&file), 0);
        assert_eq!(runs.len(), 1, "this run isn't an earlier one");
        assert_eq!((runs[0].errors, runs[0].what.as_str()), (1, "Hub and setup"));
        assert_eq!(shown(&log.lines, Some(Level::Error), None, "").len(), 1);
        assert_eq!(shown(&log.lines, None, Some("Game"), "PLAY").len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
