//! The Asset Processor window (O3DE's AssetProcessor app): builds the project's files for the game in the
//! background, with a progress bar, what was built and what failed and why. "Keep watching" builds whatever changes.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use hearth_processor::{Processor, Progress, Summary};

use crate::Editor;

#[derive(Default)]
struct Shared {
    busy: bool,
    progress: Option<Progress>,
    summary: Option<Summary>,
    failures: Vec<(String, String)>,
    files: usize,
    runs: usize,
    /// When this run started, for how long is left.
    started: Option<Instant>,
    /// What each failed file holds up (the levels and prefabs that name it).
    needed: Vec<(String, Vec<String>)>,
    /// This run's files, in order, and what's become of each (None: not finished).
    queue: Vec<(String, hearth_processor::Kind)>,
    finished: std::collections::HashMap<String, Option<String>>,
    /// Being built right now.
    working: Vec<String>,
    /// Built and fine before this run (not in it).
    ok_before: usize,
    /// How many times in a row each failing file has failed.
    tries: std::collections::BTreeMap<String, u32>,
}

/// The queue's filter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Show {
    #[default]
    All,
    Working,
    Waiting,
    Failed,
}

pub struct ProcessorPane {
    pub folder: PathBuf,
    /// "Let Claude fix it" pressed: what goes to Claude (the editor sends it after drawing).
    pub claude_ask: Option<(String, String)>,
    pub watch: bool,
    /// Paused: files being built finish, nothing more starts until it's carried on.
    pub paused: Arc<std::sync::atomic::AtomicBool>,
    shared: Arc<Mutex<Shared>>,
    last: Instant,
    /// Files built at once (Settings › Performance › Build jobs at once; 0: one fewer than the cores).
    pub jobs: usize,
    pub show: Show,
    /// The failed file shown on the right.
    pub picked: Option<String>,
    /// Builds keep to the free memory (Settings › Performance › Never let builds freeze the computer).
    pub never_freeze: bool,
}

impl ProcessorPane {
    /// Opens it on `folder` and starts building straight away.
    pub fn new(folder: &Path) -> ProcessorPane {
        ProcessorPane::with_jobs(folder, 0)
    }

    /// Opens it building `jobs` files at once (0: one fewer than the cores).
    pub fn with_jobs(folder: &Path, jobs: usize) -> ProcessorPane {
        let mut p = ProcessorPane { folder: folder.to_path_buf(), watch: false, paused: Arc::default(), shared: Arc::default(), last: Instant::now(), jobs, show: Show::All, picked: None, never_freeze: true, claude_ask: None };
        p.start();
        p
    }

    pub fn busy(&self) -> bool {
        self.shared.lock().map(|s| s.busy).unwrap_or(false)
    }

    /// How many times it has finished.
    pub fn runs(&self) -> usize {
        self.shared.lock().map(|s| s.runs).unwrap_or(0)
    }

    pub fn failures(&self) -> Vec<(String, String)> {
        self.shared.lock().map(|s| s.failures.clone()).unwrap_or_default()
    }

    /// How many times in a row a file has failed.
    pub fn tries(&self, file: &str) -> u32 {
        self.shared.lock().ok().and_then(|s| s.tries.get(file).copied()).unwrap_or(0)
    }

    /// Builds what changed, on its own thread.
    pub fn start(&mut self) {
        self.start_with(false);
    }

    /// Tries the failed files again (even unchanged), then builds what changed.
    pub fn retry(&mut self) {
        self.start_with(true);
    }

    fn start_with(&mut self, retry: bool) {
        {
            let Ok(mut s) = self.shared.lock() else { return };
            if s.busy {
                return;
            }
            s.busy = true;
            s.progress = None;
            s.started = Some(Instant::now());
        }
        self.last = Instant::now();
        let shared = self.shared.clone();
        let folder = self.folder.clone();
        let paused = self.paused.clone();
        let jobs = self.jobs;
        std::thread::spawn(move || {
            let threads = if jobs > 0 { jobs } else { std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).saturating_sub(1).max(1) };
            let mut p = Processor::for_project(&folder);
            p.pause = paused;
            if retry {
                p.retry_failed();
            }
            let plan = p.scan();
            if let Ok(mut s) = shared.lock() {
                s.queue = plan.build.clone();
                s.finished.clear();
                s.working.clear();
                s.ok_before = p.db.files.iter().filter(|(k, r)| r.error.is_none() && !plan.build.iter().any(|(b, _)| b == *k)).count();
            }
            let summary = if plan.is_empty() {
                if plan.kept > 0 {
                    let _ = p.save();
                }
                None
            } else {
                Some(p.run_watched(
                    &plan,
                    threads,
                    &|f: &str| {
                        if let Ok(mut s) = shared.lock() {
                            s.working.push(f.to_string());
                        }
                    },
                    &|pr: Progress| {
                        if let Ok(mut s) = shared.lock() {
                            s.working.retain(|w| *w != pr.file);
                            s.finished.insert(pr.file.clone(), pr.error.clone());
                            s.progress = Some(pr);
                        }
                    },
                ))
            };
            if let Ok(mut s) = shared.lock() {
                if summary.is_some() || s.summary.is_none() {
                    s.summary = Some(summary.unwrap_or(Summary { kept: p.db.files.len(), ..Default::default() }));
                }
                s.failures = p.failures();
                s.needed = s.failures.iter().map(|(f, _)| (f.clone(), hearth_processor::needed_by(&folder, f))).collect();
                s.tries = p.db.tries.clone();
                s.files = p.db.files.len();
                s.working.clear();
                s.busy = false;
                s.runs += 1;
            }
        });
    }

    fn ui(&mut self, ui: &mut egui::Ui) -> Option<String> {
        use crate::look;
        let mut open_log: Option<String> = None;
        let is_paused = self.paused.load(std::sync::atomic::Ordering::SeqCst);
        if self.watch && !is_paused && !self.busy() && self.last.elapsed() > Duration::from_millis(1500) {
            self.start();
        }
        let Ok(s) = self.shared.lock().map(|s| (s.busy, s.queue.clone(), s.finished.clone(), s.working.clone(), s.failures.clone(), s.needed.clone(), s.tries.clone(), s.started, s.ok_before, s.files, s.progress.clone())) else { return None };
        let (busy, queue, finished, working, failures, needed, tries, started, ok_before, files, progress) = s;
        let jobs = if self.jobs > 0 { self.jobs } else { std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).saturating_sub(1).max(1) };
        // The header.
        ui.horizontal(|ui| {
            let _ = look::flame_tile(ui, 30.0);
            ui.vertical(|ui| {
                ui.label(egui::RichText::new("Asset processing").color(look::TEXT).strong());
                ui.label(egui::RichText::new("Turns your files into game-ready assets in the background").color(look::DIM).small());
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add_enabled(!busy && !is_paused, look::ember_button("Process changed files now")).on_disabled_hover_text(if is_paused { "Paused: Carry on first" } else { "It's working on them" }).clicked() {
                    self.start();
                }
                if is_paused {
                    if ui.add(look::pill_button("Carry on")).clicked() {
                        self.paused.store(false, std::sync::atomic::Ordering::SeqCst);
                        self.start();
                    }
                } else if ui.add(look::pill_button("Pause")).on_hover_text("Files being built finish; the rest wait until you carry on").clicked() {
                    self.paused.store(true, std::sync::atomic::Ordering::SeqCst);
                }
                let (words, dot) = if is_paused {
                    ("Paused".to_string(), egui::Color32::from_rgb(0xF0, 0xC0, 0x6A))
                } else if busy && queue.is_empty() {
                    ("Looking for changes".to_string(), look::DIM)
                } else if busy {
                    (format!("Working · {jobs} at a time"), look::EMBER)
                } else {
                    ("Up to date".to_string(), look::GOOD)
                };
                egui::Frame::new().fill(look::RAISED).corner_radius(egui::CornerRadius::same(14)).inner_margin(egui::Margin::symmetric(10, 5)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                        ui.painter().circle_filled(r.center(), 3.5, dot);
                        ui.label(egui::RichText::new(words).color(look::SOFT).small());
                    });
                });
            });
        });
        ui.add_space(8.0);
        // Done, left to do, failed, memory.
        let ok_now = ok_before + finished.values().filter(|e| e.is_none()).count();
        let done = if busy { ok_now } else { files.saturating_sub(failures.len()) };
        let left = queue.len().saturating_sub(finished.len());
        let failed_now = if busy { failures.iter().filter(|(f, _)| !queue.iter().any(|(q, _)| q == f)).count() + finished.values().filter(|e| e.is_some()).count() } else { failures.len() };
        let mem = memory_used();
        ui.columns(4, |c| {
            let tile = |ui: &mut egui::Ui, label: &str, big: String, big_colour: egui::Color32, small: String, small_colour: egui::Color32| {
                look::card().show(ui, |ui| ui.vertical(|ui| {
                    ui.set_width(ui.available_width().max(1.0));
                    ui.label(egui::RichText::new(label).color(look::DIM).small());
                    ui.label(egui::RichText::new(big).color(big_colour).size(20.0).strong());
                    ui.label(egui::RichText::new(if small.is_empty() { " ".to_string() } else { small }).color(small_colour).small());
                }));
            };
            tile(&mut c[0], "Done", thousands(done), look::TEXT, String::new(), look::DIM);
            let when = progress.as_ref().and_then(|p| started.and_then(|t| time_left(t.elapsed().as_secs_f32(), p.done, p.total))).map(|t| t.trim_end_matches(" left").to_string()).unwrap_or_default();
            tile(&mut c[1], "Left to do", thousands(left), look::TEXT, when, look::DIM);
            tile(&mut c[2], "Failed", thousands(failed_now), if failed_now > 0 { look::EMBER_TEXT } else { look::TEXT }, String::new(), look::DIM);
            let (gb, note, colour) = match mem {
                Some((used, free)) if self.never_freeze && free > crate::toasts::LOW_MB => (format!("{:.1} GB", used as f32 / 1024.0), "kept under the safe limit".to_string(), look::GOOD_TEXT),
                Some((used, free)) if free <= crate::toasts::LOW_MB => (format!("{:.1} GB", used as f32 / 1024.0), format!("{:.1} GB free: builds start fewer at once", free as f32 / 1024.0), egui::Color32::from_rgb(0xF0, 0xC0, 0x6A)),
                Some((used, _)) => (format!("{:.1} GB", used as f32 / 1024.0), "no limit (Settings › Performance)".to_string(), look::DIM),
                None => ("can't tell".to_string(), String::new(), look::DIM),
            };
            tile(&mut c[3], "Memory used", gb, look::TEXT, note, colour);
        });
        ui.add_space(8.0);
        let picked = self.picked.clone().filter(|p| failures.iter().any(|(f, _)| f == p)).or_else(|| failures.first().map(|(f, _)| f.clone()));
        ui.horizontal_top(|ui| {
            // The queue.
            let wide = (ui.available_width() - 330.0).max(400.0);
            look::card().show(ui, |ui| ui.vertical(|ui| {
                ui.set_width(wide);
                ui.set_min_height(560.0);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Queue").color(look::TEXT).strong());
                    for (show, words) in [(Show::All, "All"), (Show::Working, "Working"), (Show::Waiting, "Waiting"), (Show::Failed, "Failed")] {
                        let on = self.show == show;
                        let colour = if show == Show::Failed { look::EMBER_TEXT } else { look::TEXT };
                        let b = egui::Button::new(egui::RichText::new(words).color(if on { look::ON_EMBER } else { colour })).fill(if on { look::TEXT } else { egui::Color32::TRANSPARENT }).stroke(egui::Stroke::new(1.0, if on { look::TEXT } else { colour.gamma_multiply(0.4) })).corner_radius(egui::CornerRadius::same(14));
                        if ui.add(b).clicked() {
                            self.show = show;
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let _ = crate::package_pane::toggle(ui, &mut self.watch).on_hover_text("Builds files as they change (it looks every second or two)");
                        ui.label(egui::RichText::new("Keep watching").color(look::DIM).small());
                    });
                });
                ui.add_space(6.0);
                // Each file: what it is, its name, a bar, what's happening to it.
                let mut rows: Vec<(String, &'static str, f32, &'static str, egui::Color32)> = Vec::new();
                for (f, kind) in &queue {
                    let (state, colour, bar) = match finished.get(f) {
                        Some(None) => ("Done", look::GOOD_TEXT, 1.0),
                        Some(Some(_)) => ("Failed", look::BAD, 1.0),
                        None if working.contains(f) => ("Working", look::EMBER_TEXT, 0.5),
                        None => ("Waiting", look::DIM, 0.0),
                    };
                    rows.push((f.clone(), kind.label(), bar, state, colour));
                }
                for (f, _) in &failures {
                    if !queue.iter().any(|(q, _)| q == f) {
                        rows.push((f.clone(), hearth_processor::Kind::of(f).map(|k| k.label()).unwrap_or("file"), 1.0, "Failed", look::BAD));
                    }
                }
                let shown: Vec<_> = rows.iter().filter(|r| match self.show {
                    Show::All => true,
                    Show::Working => r.3 == "Working",
                    Show::Waiting => r.3 == "Waiting",
                    Show::Failed => r.3 == "Failed",
                }).collect();
                if shown.is_empty() {
                    ui.label(egui::RichText::new(match self.show {
                        Show::All if busy => "Looking for files that changed…",
                        Show::All => "Nothing to do: every file is built. Change one and press Process changed files now (or Keep watching).",
                        Show::Working => "Nothing is being built right now.",
                        Show::Waiting => "Nothing is waiting.",
                        Show::Failed => "Nothing failed.",
                    }).color(look::DIM));
                }
                egui::ScrollArea::vertical().id_salt("processor-queue").max_height(520.0).show(ui, |ui| {
                    for (f, kind, bar, state, colour) in shown.iter().take(400) {
                        let resp = ui.horizontal(|ui| {
                            ui.set_min_height(30.0);
                            egui::Frame::new().fill(look::RAISED).corner_radius(egui::CornerRadius::same(8)).inner_margin(egui::Margin::symmetric(8, 2)).show(ui, |ui| {
                                ui.set_width(70.0);
                                ui.label(egui::RichText::new(*kind).color(look::DIM).monospace().size(10.5));
                            });
                            let bar_w = (ui.available_width() - 90.0).max(60.0);
                            ui.vertical(|ui| {
                                ui.set_width(bar_w);
                                ui.add(egui::Label::new(egui::RichText::new(f.as_str()).color(look::TEXT)).truncate());
                                let (r, _) = ui.allocate_exact_size(egui::vec2(bar_w, 3.0), egui::Sense::hover());
                                ui.painter().rect_filled(r, egui::CornerRadius::same(2), look::LINE);
                                if *bar > 0.0 {
                                    let mut done_r = r;
                                    done_r.set_width(r.width() * bar);
                                    ui.painter().rect_filled(done_r, egui::CornerRadius::same(2), *colour);
                                }
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(egui::RichText::new(*state).color(*colour));
                            });
                        });
                        if *state == "Failed" && resp.response.interact(egui::Sense::click()).on_hover_text("Show why").clicked() {
                            self.picked = Some(f.clone());
                        }
                    }
                });
            }));
            // The failed file.
            look::card().show(ui, |ui| ui.vertical(|ui| {
                ui.set_width(300.0);
                ui.set_min_height(560.0);
                match picked.as_ref().and_then(|p| failures.iter().find(|(f, _)| f == p)) {
                    None => {
                        ui.label(egui::RichText::new("Nothing failed").color(look::GOOD_TEXT).strong());
                        ui.label(egui::RichText::new("A file that can't be built shows here, with why and what needs it.").color(look::DIM));
                    }
                    Some((f, why)) => {
                        ui.label(egui::RichText::new(format!("{} failed", failures.len())).color(look::EMBER_TEXT).strong());
                        let name = Path::new(f).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| f.clone());
                        ui.label(look::heading(name, 15.0));
                        let builder = hearth_processor::Kind::of(f).map(|k| k.label().to_lowercase()).unwrap_or_else(|| "file".into());
                        ui.label(egui::RichText::new(format!("The {builder} builder stopped on this file: {why}. Everything else keeps processing.")).color(look::SOFT));
                        ui.add_space(6.0);
                        let pair = |ui: &mut egui::Ui, a: &str, b: String| {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(a).color(look::DIM));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.add(egui::Label::new(egui::RichText::new(b).color(look::TEXT)).truncate());
                                });
                            });
                        };
                        let n = tries.get(f).copied().unwrap_or(1);
                        pair(ui, "Tried", if n == 1 { "once".into() } else { format!("{n} times") });
                        let by = needed.iter().find(|(x, _)| x == f).map(|(_, b)| b.clone()).unwrap_or_default();
                        pair(ui, "Needed by", if by.is_empty() { "nothing in the project names it".into() } else { by.join(", ") });
                        ui.add_space((ui.available_height() - 130.0).clamp(12.0, 380.0));
                        let w = ui.available_width();
                        if ui.add(look::ember_button("Let Claude fix it").min_size(egui::vec2(w, 34.0))).clicked() {
                            self.claude_ask = Some((format!("A Hearth Engine asset won't build: {f}"), format!("The {builder} builder stopped on {f}: {why}\nNeeded by: {}", if by.is_empty() { "nothing in the project names it".to_string() } else { by.join(", ") })));
                        }
                        if ui.add(look::pill_button("Open its log").min_size(egui::vec2(w, 34.0))).clicked() {
                            open_log = Some(f.clone());
                        }
                        if ui.add_enabled(!busy, look::pill_button("Try again").min_size(egui::vec2(w, 34.0))).on_disabled_hover_text("It's working; try when it's done").clicked() {
                            self.retry();
                        }
                    }
                }
            }));
        });
        if busy || self.watch {
            ui.ctx().request_repaint_after(Duration::from_millis(200));
        }
        open_log
    }
}

/// 6386 → "6,386".
pub fn thousands(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (k, c) in s.chars().enumerate() {
        if k > 0 && (s.len() - k).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// The memory the editor and its builders use, and what's free (MB; from /proc, None elsewhere).
pub fn memory_used() -> Option<(u64, u64)> {
    let kb = |text: &str, key: &str| text.lines().find(|l| l.starts_with(key)).and_then(|l| l.split_whitespace().nth(1)).and_then(|v| v.parse::<u64>().ok());
    let used = kb(&std::fs::read_to_string("/proc/self/status").ok()?, "VmRSS:")?;
    Some((used / 1024, crate::settings_pane::free_mb()?))
}

/// The memory the editor and its builders use, against the computer's (from /proc; None elsewhere).
pub fn memory_line() -> Option<String> {
    let kb = |text: &str, key: &str| text.lines().find(|l| l.starts_with(key)).and_then(|l| l.split_whitespace().nth(1)).and_then(|v| v.parse::<f64>().ok());
    let used = kb(&std::fs::read_to_string("/proc/self/status").ok()?, "VmRSS:")?;
    let total = kb(&std::fs::read_to_string("/proc/meminfo").ok()?, "MemTotal:")?;
    Some(format!("Memory used by the editor and its builders: {:.1} GB of {:.1} GB ({:.0}%)", used / 1048576.0, total / 1048576.0, used / total * 100.0))
}

/// How long is left, in words, from how long the first `done` of `total` took ("about 40 seconds left"); None
/// until there's enough to tell.
pub fn time_left(elapsed: f32, done: usize, total: usize) -> Option<String> {
    if done < 3 || elapsed < 1.0 || done >= total {
        return None;
    }
    let left = elapsed / done as f32 * (total - done) as f32;
    Some(if left < 60.0 { format!("about {:.0} seconds left", left.max(1.0)) } else { format!("about {:.0} minutes left", (left / 60.0).ceil()) })
}

impl Editor {
    pub(crate) fn processor_box(&mut self, ui: &mut egui::Ui) {
        let never_freeze = self.settings.values.never_freeze;
        let Some(pane) = self.processor.as_mut() else { return };
        pane.never_freeze = never_freeze;
        let mut close = false;
        let mut open_log = None;
        if crate::tabs::shown(ui.ctx(), "Asset processing") {
            crate::tabs::place(ui.ctx(), egui::Window::new("Asset processing").title_bar(false).default_size([1500.0, 860.0]).fade_in(false), "Asset processing").show(ui.ctx(), |ui| {
                crate::tabs::fill(ui);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    if ui.add(crate::look::pill_button("Close")).clicked() {
                        close = true;
                    }
                    ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| open_log = pane.ui(ui));
                });
            });
        }
        // Each finished run's failures go in the log (Console and logs, Asset processing).
        let n = pane.runs();
        if self.processor_logged != n {
            self.processor_logged = n;
            let failed = pane.failures();
            for (f, why) in &failed {
                self.log.push("Asset processing", &format!("{f} couldn't be built: {why}"));
            }
            if n > 0 {
                self.log.push("Asset processing", &if failed.is_empty() { "Finished: every file is built".to_string() } else { format!("warning: finished with {} file{} not built", failed.len(), if failed.len() == 1 { "" } else { "s" }) });
            }
        }
        if let Some((title, details)) = pane.claude_ask.take() {
            self.let_claude_fix(ui.ctx(), &title, &details);
        }
        if let Some(f) = open_log {
            self.console_pane = Some(crate::console_pane::ConsolePane { source: Some("Asset processing".into()), search: f, ..Default::default() });
        }
        if close {
            self.processor = None;
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn big_numbers_are_grouped() {
        assert_eq!((super::thousands(6386), super::thousands(41), super::thousands(1_204_000)), ("6,386".to_string(), "41".to_string(), "1,204,000".to_string()));
    }

    #[test]
    fn time_left_is_said_once_there_is_enough_to_tell() {
        assert_eq!(super::time_left(10.0, 10, 50), Some("about 40 seconds left".into()));
        assert_eq!(super::time_left(60.0, 10, 100), Some("about 9 minutes left".into()));
        assert_eq!(super::time_left(0.5, 10, 100), None);
        assert_eq!(super::time_left(10.0, 2, 100), None);
        assert_eq!(super::time_left(10.0, 100, 100), None);
    }
}
