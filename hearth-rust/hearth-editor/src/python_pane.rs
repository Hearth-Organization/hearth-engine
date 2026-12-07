//! Python in the editor (EditorPythonBindings, ScriptAutomation): Tools › Python scripts lists the project's
//! `scripts/*.py` (and the folder's own) and runs one against the open editor through its link (`hearth_editor.py`,
//! written next to the session), on its own thread so the editor keeps answering it. What it prints comes back as a
//! note.

use std::path::{Path, PathBuf};
use std::thread::JoinHandle;

use crate::Editor;

#[derive(Default)]
pub struct PythonPane {
    pub scripts: Vec<PathBuf>,
    /// Scripts running now.
    pub running: Vec<(String, JoinHandle<Result<String, String>>)>,
}

/// The project's Python scripts: `scripts/*.py`, then the folder's own.
pub fn scripts_in(folder: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for dir in [folder.join("scripts"), folder.to_path_buf()] {
        let mut here: Vec<PathBuf> = std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "py")).collect();
        here.sort();
        out.extend(here);
    }
    out
}

impl Editor {
    pub(crate) fn python_box(&mut self, ui: &mut egui::Ui) {
        let Some(mut pane) = self.python.take() else { return };
        let mut finished: Vec<(String, Result<String, String>)> = Vec::new();
        let mut keep = Vec::new();
        for (name, h) in pane.running.drain(..) {
            if h.is_finished() {
                finished.push((name, h.join().unwrap_or_else(|_| Err("the script's thread fell over".into()))));
            } else {
                keep.push((name, h));
            }
        }
        pane.running = keep;
        for (name, r) in finished {
            match r {
                Ok(said) if said.trim().is_empty() => self.notes.push(format!("{name} ran")),
                Ok(said) => self.notes.push(format!("{name}: {}", said.trim())),
                Err(why) => self.notes.push(why),
            }
        }
        let mut open = true;
        let mut run = None;
        let mut rescan = false;
        let have_bridge = self.bridge.is_some();
        if crate::tabs::shown(ui.ctx(), "Python scripts") {
            crate::tabs::place(ui.ctx(), egui::Window::new("Python scripts").open(&mut open).default_size([360.0, 300.0]).fade_in(false), "Python scripts").show(ui.ctx(), |ui| {
                crate::tabs::fill(ui);
                if !have_bridge {
                    ui.colored_label(crate::look::BAD, "The editor's link isn't on (no project.json in this folder), so scripts can't reach it.");
                }
                if pane.scripts.is_empty() {
                    ui.label("No scripts yet. Put .py files in scripts/; they drive the editor with:");
                    ui.code("from hearth_editor import Editor\ned = Editor()\nprint(ed.level())");
                }
                for s in &pane.scripts {
                    ui.horizontal(|ui| {
                        let busy = pane.running.iter().any(|(n, _)| Path::new(n) == s.as_path());
                        if ui.add_enabled(have_bridge && !busy, egui::Button::new(if busy { "Running…" } else { "Run" })).clicked() {
                            run = Some(s.clone());
                        }
                        ui.label(s.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
                    });
                }
                if ui.button("Look again").clicked() {
                    rescan = true;
                }
            });
        }
        if rescan {
            pane.scripts = scripts_in(&self.folder);
        }
        if let Some(s) = run {
            let project = self.folder.clone();
            let script = s.clone();
            pane.running.push((s.to_string_lossy().into_owned(), std::thread::spawn(move || crate::bridge::run_python(&project, &script))));
        }
        if open || !pane.running.is_empty() {
            self.python = Some(pane);
        }
    }
}
