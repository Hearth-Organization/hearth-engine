//! The Package window (HearthPackagePane): makes the finished game from the project, the way `hearth-pack` does:
//! an AppImage and SHA256SUMS.txt for the Hearth Store, a folder for a Steam depot, or a .tar.gz to try on another
//! computer. The game is the project's files with the launcher, starting at the level picked. The version is typed
//! by the owner: the window never fills one in.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use hearth_pack::{make, Package, Target};

use crate::Editor;

/// What the packaging thread hands back: None while it's busy, then the files made or what went wrong.
type Made = Arc<Mutex<Option<Result<Vec<PathBuf>, String>>>>;

pub struct PackagePane {
    pub display: String,
    /// Typed by the owner; nothing is made without it.
    pub version: String,
    pub target: Target,
    /// The level the game starts in, relative to the project.
    pub level: String,
    pub out: String,
    pub icon: String,
    /// Running on its own thread: None while it's busy, then what it made or what went wrong.
    result: Option<Made>,
    pub last: Option<Result<Vec<PathBuf>, String>>,
}

impl PackagePane {
    pub fn new(project: &Path) -> PackagePane {
        // The project settings first (Project settings window), then the folder's name and the first level found.
        let s = hearth_project::settings(project).ok();
        let pick = |f: fn(&hearth_project::ProjectSettings) -> &String| s.as_ref().map(f).filter(|v| !v.trim().is_empty()).cloned();
        let display = pick(|s| &s.display_name).or_else(|| pick(|s| &s.name)).or_else(|| project.file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_else(|| "My Game".into());
        let level = pick(|s| &s.first_level).filter(|l| project.join(l).is_file()).or_else(|| level_files(project).into_iter().next()).unwrap_or_default();
        let icon = pick(|s| &s.icon).map(|i| project.join(i).to_string_lossy().into_owned()).unwrap_or_default();
        let out = project.parent().unwrap_or(project).join(format!("{}-packages", hearth_pack::slug(&display)));
        PackagePane { display, version: String::new(), target: Target::Test, level, out: out.to_string_lossy().into_owned(), icon, result: None, last: None }
    }

    pub fn busy(&self) -> bool {
        self.result.is_some()
    }

    /// Starts making the package on its own thread.
    pub fn start(&mut self, project: &Path, launcher: PathBuf) {
        if self.busy() {
            return;
        }
        let cell = Arc::new(Mutex::new(None));
        self.result = Some(cell.clone());
        let (project, p) = (project.to_path_buf(), self.package());
        let level = self.level.clone();
        std::thread::spawn(move || {
            let made = export(&project, &level, &p.display, &launcher, &p.export).and_then(|_| make(&p));
            if let Ok(mut c) = cell.lock() {
                *c = Some(made);
            }
        });
    }

    /// Picks up the result once the thread is done.
    pub fn poll(&mut self) {
        let done = self.result.as_ref().and_then(|c| c.lock().ok().and_then(|mut c| c.take()));
        if let Some(r) = done {
            self.result = None;
            self.last = Some(r);
        }
    }

    fn package(&self) -> Package {
        let out = PathBuf::from(&self.out);
        Package {
            export: out.join("export"),
            target: self.target,
            name: hearth_pack::slug(&self.display),
            display: self.display.trim().to_string(),
            version: self.version.trim().to_string(),
            out,
            icon: (!self.icon.trim().is_empty()).then(|| PathBuf::from(self.icon.trim())),
            leave_out_editor: true,
            extras: Vec::new(),
            appimagetool: None,
        }
    }

    /// What stops it being made, in plain words (None when it's ready).
    pub fn problem(&self, project: &Path) -> Option<String> {
        if self.display.trim().is_empty() {
            return Some("Give the game a name.".into());
        }
        if self.version.trim().is_empty() {
            return Some("Type the version (you pick it).".into());
        }
        if self.level.is_empty() || !project.join(&self.level).is_file() {
            return Some("Pick the level the game starts in.".into());
        }
        let out = PathBuf::from(&self.out);
        if self.out.trim().is_empty() || out.starts_with(project) {
            return Some("Pick an output folder outside the project.".into());
        }
        None
    }
}

/// The project's level files (not prefabs or the editor's own files), relative to it.
pub fn level_files(project: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![project.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(list) = std::fs::read_dir(&d) else { continue };
        for e in list.flatten() {
            let p = e.path();
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if p.is_dir() {
                if !name.starts_with('.') && !SKIPPED.contains(&name.as_str()) {
                    stack.push(p);
                }
            } else if !name.starts_with('.') && name.ends_with(".json") && !name.ends_with(".prefab.json") && !name.contains(".uicanvas") && looks_like_level(&p) {
                if let Ok(rel) = p.strip_prefix(project) {
                    out.push(rel.to_string_lossy().into_owned());
                }
            }
        }
    }
    out.sort();
    out
}

const SKIPPED: [&str; 5] = ["Cache", "target", "build", "user", "node_modules"];

fn looks_like_level(p: &Path) -> bool {
    std::fs::read_to_string(p).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()).is_some_and(|v| v.get("entities").is_some())
}

/// Puts the game together in `to`: the project's files under `game/`, the launcher under `bin/`, and
/// `<name>.GameLauncher` that starts it at `level`. Old contents of `to` are replaced.
pub fn export(project: &Path, level: &str, display: &str, launcher: &Path, to: &Path) -> Result<(), String> {
    if !launcher.is_file() {
        return Err(format!("the game launcher isn't at {} (it comes with the editor)", launcher.display()));
    }
    let _ = std::fs::remove_dir_all(to);
    copy_project(project, &to.join("game")).map_err(|e| format!("can't copy the project: {e}"))?;
    std::fs::create_dir_all(to.join("bin")).map_err(|e| format!("can't make the bin folder: {e}"))?;
    std::fs::copy(launcher, to.join("bin/hearth-launcher")).map_err(|e| format!("can't copy the launcher: {e}"))?;
    let start = to.join(format!("{}.GameLauncher", hearth_pack::slug(display)));
    let quoted = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"").replace('$', "\\$").replace('`', "\\`");
    std::fs::write(&start, format!("#!/bin/sh\ncd \"$(dirname \"$0\")\"\nexec ./bin/hearth-launcher \"game/{}\" --title \"{}\" \"$@\"\n", quoted(level), quoted(display)))
        .map_err(|e| format!("can't write the launcher script: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for f in [start, to.join("bin/hearth-launcher")] {
            let _ = std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755));
        }
    }
    Ok(())
}

fn copy_project(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)?.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || SKIPPED.contains(&name.as_str()) {
            continue;
        }
        if p.is_dir() {
            copy_project(&p, &to.join(&name))?;
        } else {
            std::fs::copy(&p, to.join(&name))?;
        }
    }
    Ok(())
}

/// The launcher beside the editor.
pub fn launcher() -> PathBuf {
    std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("hearth-launcher"))).unwrap_or_else(|| PathBuf::from("hearth-launcher"))
}

impl Editor {
    pub(crate) fn package_box(&mut self, ui: &mut egui::Ui) {
        let Some(mut pane) = self.package.take() else { return };
        pane.poll();
        let mut open = true;
        let folder = self.folder.clone();
        egui::Window::new("Package the game").open(&mut open).default_width(520.0).fade_in(false).show(ui.ctx(), |ui| {
            egui::Grid::new(ui.scope_id().with("package")).num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                ui.label("Name");
                ui.text_edit_singleline(&mut pane.display);
                ui.end_row();
                ui.label("Version");
                ui.add(egui::TextEdit::singleline(&mut pane.version).hint_text("you pick it"));
                ui.end_row();
                ui.label("For");
                ui.horizontal(|ui| {
                    ui.radio_value(&mut pane.target, Target::HearthOs, "Hearth Store (AppImage)");
                    ui.radio_value(&mut pane.target, Target::Steam, "Steam depot");
                    ui.radio_value(&mut pane.target, Target::Test, "Try on another computer");
                });
                ui.end_row();
                ui.label("Starts in");
                let levels = level_files(&folder);
                egui::ComboBox::from_id_salt("package level").selected_text(if pane.level.is_empty() { "Pick a level".to_string() } else { pane.level.clone() }).width(320.0).show_ui(ui, |ui| {
                    for l in &levels {
                        ui.selectable_value(&mut pane.level, l.clone(), l);
                    }
                });
                ui.end_row();
                ui.label("Picture");
                ui.add(egui::TextEdit::singleline(&mut pane.icon).hint_text("a .png (optional)"));
                ui.end_row();
                ui.label("Put it in");
                ui.text_edit_singleline(&mut pane.out);
                ui.end_row();
            });
            ui.separator();
            let problem = pane.problem(&folder);
            if let Some(p) = &problem {
                ui.weak(p);
            }
            ui.horizontal(|ui| {
                if ui.add_enabled(problem.is_none() && !pane.busy(), egui::Button::new("Make the package")).clicked() {
                    pane.last = None;
                    pane.start(&folder, launcher());
                }
                if pane.busy() {
                    ui.spinner();
                    ui.label("Making it…");
                    ui.ctx().request_repaint();
                }
            });
            match &pane.last {
                Some(Ok(files)) => {
                    ui.colored_label(egui::Color32::from_rgb(0x6E, 0xBE, 0x78), "Made:");
                    for f in files {
                        ui.monospace(f.display().to_string());
                    }
                    if pane.target == Target::HearthOs {
                        ui.weak("Upload the AppImage and SHA256SUMS.txt to a release; the Hearth Store checks one against the other.");
                    }
                }
                Some(Err(e)) => {
                    ui.colored_label(egui::Color32::from_rgb(0xFF, 0x8F, 0x7F), e);
                }
                None => {}
            }
        });
        if open || pane.busy() {
            self.package = Some(pane);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_package_window_makes_a_game_to_try_from_the_project() {
        let root = std::env::temp_dir().join(format!("hearth-package-pane-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let project = root.join("Pools");
        std::fs::create_dir_all(project.join("levels")).unwrap();
        std::fs::create_dir_all(project.join("Cache/linux")).unwrap();
        std::fs::write(project.join("levels/first.json"), r#"{"entities": []}"#).unwrap();
        std::fs::write(project.join("door.prefab.json"), r#"{"entities": []}"#).unwrap();
        std::fs::write(project.join("project.json"), r#"{"name": "Pools"}"#).unwrap();
        std::fs::write(project.join("Cache/linux/built.bin"), b"x").unwrap();
        let launcher = root.join("hearth-launcher");
        std::fs::write(&launcher, b"#!/bin/sh\n").unwrap();

        assert_eq!(level_files(&project), vec![Path::new("levels").join("first.json").to_string_lossy().into_owned()]);
        let mut pane = PackagePane::new(&project);
        assert_eq!(pane.display, "Pools");
        assert!(pane.version.is_empty(), "the version is never filled in for the owner");
        assert!(pane.problem(&project).unwrap().contains("version"));
        pane.version = "0.1".into();
        assert_eq!(pane.problem(&project), None);
        pane.out = project.join("out").to_string_lossy().into_owned();
        assert!(pane.problem(&project).is_some(), "not inside the project");
        pane.out = root.join("packages").to_string_lossy().into_owned();

        pane.start(&project, launcher.clone());
        let t = std::time::Instant::now();
        while pane.busy() && t.elapsed().as_secs() < 30 {
            std::thread::sleep(std::time::Duration::from_millis(20));
            pane.poll();
        }
        let files = pane.last.clone().unwrap().unwrap();
        assert!(files[0].to_string_lossy().ends_with("pools-0.1-test.tar.gz"), "{files:?}");
        let export = root.join("packages/export");
        assert!(export.join("game/levels/first.json").is_file());
        assert!(!export.join("game/Cache").exists(), "what can be built again stays out");
        let script = std::fs::read_to_string(export.join("pools.GameLauncher")).unwrap();
        assert!(script.contains("game/levels/first.json") && script.contains("--title \"Pools\""), "{script}");

        // No launcher: said plainly.
        let mut pane = PackagePane { version: "0.1".into(), out: root.join("again").to_string_lossy().into_owned(), ..PackagePane::new(&project) };
        pane.start(&project, root.join("missing"));
        while pane.busy() {
            std::thread::sleep(std::time::Duration::from_millis(20));
            pane.poll();
        }
        assert!(pane.last.unwrap().unwrap_err().contains("launcher"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
