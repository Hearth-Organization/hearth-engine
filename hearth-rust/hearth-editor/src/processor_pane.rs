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
    /// The last files built, newest first: (file, why it failed).
    recent: Vec<(String, Option<String>)>,
    summary: Option<Summary>,
    failures: Vec<(String, String)>,
    files: usize,
    runs: usize,
    /// When this run started, for how long is left.
    started: Option<Instant>,
    /// What each failed file holds up (the levels and prefabs that name it).
    needed: Vec<(String, Vec<String>)>,
}

pub struct ProcessorPane {
    pub folder: PathBuf,
    pub watch: bool,
    shared: Arc<Mutex<Shared>>,
    last: Instant,
}

impl ProcessorPane {
    /// Opens it on `folder` and starts building straight away.
    pub fn new(folder: &Path) -> ProcessorPane {
        let mut p = ProcessorPane { folder: folder.to_path_buf(), watch: false, shared: Arc::default(), last: Instant::now() };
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
        std::thread::spawn(move || {
            let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).saturating_sub(1).max(1);
            let mut p = Processor::for_project(&folder);
            if retry {
                p.retry_failed();
            }
            let summary = p.update(threads, &|pr: Progress| {
                if let Ok(mut s) = shared.lock() {
                    s.recent.insert(0, (pr.file.clone(), pr.error.clone()));
                    s.recent.truncate(40);
                    s.progress = Some(pr);
                }
            });
            if let Ok(mut s) = shared.lock() {
                if summary.is_some() || s.summary.is_none() {
                    s.summary = Some(summary.unwrap_or(Summary { kept: p.db.files.len(), ..Default::default() }));
                }
                s.failures = p.failures();
                s.needed = s.failures.iter().map(|(f, _)| (f.clone(), hearth_processor::needed_by(&folder, f))).collect();
                s.files = p.db.files.len();
                s.busy = false;
                s.runs += 1;
            }
        });
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
        if self.watch && !self.busy() && self.last.elapsed() > Duration::from_millis(1500) {
            self.start();
        }
        let s = self.shared.lock().map(|s| (s.busy, s.progress.clone(), s.recent.clone(), s.summary.clone(), s.failures.clone(), s.files, s.started, s.needed.clone())).ok();
        let Some((busy, progress, recent, summary, failures, files, started, needed)) = s else { return };
        ui.horizontal(|ui| {
            ui.label("Project:");
            ui.monospace(self.folder.display().to_string());
        });
        ui.weak(format!("Built for the game into {}", Path::new("Cache").join("linux").display()));
        ui.horizontal(|ui| {
            if ui.add_enabled(!busy, egui::Button::new("Process now")).clicked() {
                self.start();
            }
            ui.checkbox(&mut self.watch, "Keep watching (build files as they change)");
            if ui.add_enabled(!busy && !failures.is_empty(), egui::Button::new("Try the failed ones again")).on_hover_text("Even if they haven't changed (a file they need was put back)").clicked() {
                self.retry();
            }
        });
        ui.separator();
        match (&progress, busy) {
            (Some(p), true) => {
                ui.add(egui::ProgressBar::new(p.done as f32 / p.total.max(1) as f32).text(format!("{} of {}: {}", p.done, p.total, p.file)));
                if let Some(left) = started.and_then(|t| time_left(t.elapsed().as_secs_f32(), p.done, p.total)) {
                    ui.weak(left);
                }
            }
            (_, true) => {
                ui.add(egui::ProgressBar::new(0.0).text("Looking for changes…"));
            }
            _ => {
                ui.add(egui::ProgressBar::new(1.0).text(if failures.is_empty() { "Everything is built" } else { "Built, with some files that failed" }));
            }
        }
        if let Some(sum) = &summary {
            ui.label(format!(
                "{files} files: {} built this time, {} up to date, {} failed, {} removed",
                sum.built,
                sum.kept,
                failures.len(),
                sum.removed
            ));
        }
        if !failures.is_empty() {
            ui.add_space(4.0);
            ui.colored_label(egui::Color32::from_rgb(0xF0, 0x7A, 0x6A), format!("Failed ({}) — fix the file and it's built again:", failures.len()));
            egui::ScrollArea::vertical().id_salt("processor-failed").max_height(120.0).show(ui, |ui| {
                for (f, why) in &failures {
                    ui.horizontal_wrapped(|ui| {
                        ui.monospace(f);
                        ui.weak(why);
                    });
                    if let Some((_, by)) = needed.iter().find(|(n, _)| n == f).filter(|(_, by)| !by.is_empty()) {
                        ui.weak(format!("    needed by {}", by.join(", ")));
                    }
                }
            });
        }
        ui.add_space(4.0);
        ui.label("Last built:");
        egui::ScrollArea::vertical().id_salt("processor-recent").max_height(200.0).show(ui, |ui| {
            egui::Grid::new("processor-recent-grid").striped(true).num_columns(3).show(ui, |ui| {
                for (f, err) in recent.iter().take(20) {
                    match err {
                        None => ui.colored_label(egui::Color32::from_rgb(0x8C, 0xD8, 0x8C), "ok"),
                        Some(_) => ui.colored_label(egui::Color32::from_rgb(0xF0, 0x7A, 0x6A), "failed"),
                    };
                    ui.monospace(f);
                    ui.weak(match hearth_processor::Kind::of(f) {
                        Some(k) => k.label(),
                        None => "",
                    });
                    ui.end_row();
                }
            });
        });
        if busy || self.watch {
            ui.ctx().request_repaint_after(Duration::from_millis(200));
        }
    }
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
        let Some(pane) = self.processor.as_mut() else { return };
        let mut open = true;
        egui::Window::new("Asset Processor").open(&mut open).default_width(640.0).fade_in(false).show(ui.ctx(), |ui| pane.ui(ui));
        if !open {
            self.processor = None;
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn time_left_is_said_once_there_is_enough_to_tell() {
        assert_eq!(super::time_left(10.0, 10, 50), Some("about 40 seconds left".into()));
        assert_eq!(super::time_left(60.0, 10, 100), Some("about 9 minutes left".into()));
        assert_eq!(super::time_left(0.5, 10, 100), None);
        assert_eq!(super::time_left(10.0, 2, 100), None);
        assert_eq!(super::time_left(10.0, 100, 100), None);
    }
}
