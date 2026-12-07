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
    /// Leave out editor-only programs and debug files (on by default).
    pub leave_out_editor: bool,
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
        PackagePane { display, version: String::new(), target: Target::Test, level, out: out.to_string_lossy().into_owned(), icon, leave_out_editor: true, result: None, last: None }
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
            leave_out_editor: self.leave_out_editor,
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

/// The checks before packaging, as (all right, what it says): every level and prefab opens, every file is built.
pub fn checks(project: &Path) -> Vec<(bool, String)> {
    let reports = hearth_game::serialize::check_folder(project);
    let broken = reports.iter().filter(|r| !r.ok()).count();
    let mut out = vec![if broken == 0 {
        (true, format!("All {} levels and prefabs open without errors", reports.len()))
    } else {
        (false, format!("{broken} of {} levels and prefabs don't open (Build › Check every level and prefab file)", reports.len()))
    }];
    let failed = hearth_processor::Processor::for_project(project).failures();
    out.push(if failed.is_empty() {
        (true, "Every file is built for the game (or will be, when it's packaged)".into())
    } else {
        (false, format!("{} file{} failed to build: {}", failed.len(), if failed.len() == 1 { "" } else { "s" }, failed.iter().map(|f| f.0.as_str()).collect::<Vec<_>>().join(", ")))
    });
    out
}

/// About how big the package will be: the project's files (not what can be built again), in words.
pub fn size_words(project: &Path) -> String {
    let mb = project_mb(project);
    if mb >= 1024.0 { format!("about {:.1} GB", mb / 1024.0) } else { format!("about {:.0} MB", mb.max(1.0)) }
}

/// GitHub's 32-core Linux machine, dollars a minute (docs.github.com, Actions runner pricing, Dec 2026).
pub const GITHUB_32_CORE_PER_MINUTE: f64 = 0.082;

/// About how long packaging takes on GitHub's 32-core machine (minutes) and what it costs (dollars): setting up and
/// the launcher, then the project's files.
pub fn github_estimate(mb: f64) -> (u32, f64) {
    let minutes = (6.0 + mb.max(0.0) / 200.0).ceil() as u32;
    (minutes, minutes as f64 * GITHUB_32_CORE_PER_MINUTE)
}

/// "about $1", "about 49¢".
pub fn cost_words(dollars: f64) -> String {
    // Close to a dollar or more: in whole dollars (98¢ reads "about $1").
    if dollars >= 0.95 {
        format!("about ${:.0}", dollars)
    } else {
        format!("about {:.0}¢", (dollars * 100.0).max(1.0))
    }
}

/// The project's files in MB (what goes in the package: editor-only folders left out).
pub fn project_mb(project: &Path) -> f64 {
    fn walk(d: &Path, total: &mut u64) {
        let Ok(list) = std::fs::read_dir(d) else { return };
        for e in list.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if p.is_dir() {
                if !name.starts_with('.') && !SKIPPED.contains(&name.as_str()) {
                    walk(&p, total);
                }
            } else if let Ok(m) = e.metadata() {
                *total += m.len();
            }
        }
    }
    let mut total = 0;
    walk(project, &mut total);
    total as f64 / 1_048_576.0
}

/// The newest package made in a folder (its name and when), or None.
pub fn last_package(out: &Path) -> Option<String> {
    let newest = std::fs::read_dir(out).ok()?.flatten().filter(|e| e.file_name() != "export").filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.file_name().to_string_lossy().into_owned()))).max()?;
    let ago = newest.0.elapsed().map(|d| d.as_secs()).unwrap_or(0);
    let when = match ago {
        a if a < 120 => "just now".to_string(),
        a if a < 7200 => format!("{} minutes ago", a / 60),
        a if a < 172_800 => format!("{} hours ago", a / 3600),
        a => format!("{} days ago", a / 86_400),
    };
    Some(format!("{} · {when}", newest.1))
}

impl Editor {
    pub(crate) fn package_box(&mut self, ui: &mut egui::Ui) {
        use crate::look;
        let Some(mut pane) = self.package.take() else { return };
        pane.poll();
        let mut open = true;
        let mut close = false;
        let folder = self.folder.clone();
        let project = crate::hub::project_of(&folder).unwrap_or_else(|| folder.clone());
        let project_name = hearth_project::project_name(&project);
        if crate::tabs::shown(ui.ctx(), "Package the game") {
            crate::tabs::place(ui.ctx(), egui::Window::new("Package the game").open(&mut open).title_bar(false).default_size([1100.0, 640.0]).fade_in(false), "Package the game").show(ui.ctx(), |ui| {
                crate::tabs::fill(ui);
                // The header: the flame, what it is, and Package.
                let problem = pane.problem(&folder);
                ui.horizontal(|ui| {
                    look::flame_tile(ui, 30.0);
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new("Package the game").color(look::TEXT).strong());
                        ui.label(egui::RichText::new(format!("{project_name} · make a build people can play")).color(look::DIM).small());
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Close").clicked() {
                            close = true;
                        }
                        let go = ui.add_enabled(problem.is_none() && !pane.busy(), look::ember_button(if pane.busy() { "Packaging…" } else { "Package" }));
                        let go = match &problem {
                            Some(p) => go.on_disabled_hover_text(p.as_str()),
                            None => go,
                        };
                        if go.clicked() {
                            pane.last = None;
                            pane.start(&folder, launcher());
                        }
                        if pane.busy() {
                            ui.spinner();
                            ui.ctx().request_repaint();
                        }
                    });
                });
                ui.add_space(8.0);
                ui.horizontal_top(|ui| {
                    let side = 300.0;
                    ui.vertical(|ui| {
                        ui.set_width(look::beside(ui.available_width(), side, ui.spacing().item_spacing.x).max(420.0));
                        // Where it's for.
                        look::card().show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(look::heading("Where it's for", 15.0));
                            ui.add_space(6.0);
                            ui.columns(3, |cols| {
                                for (k, (t, name, about)) in [(Target::HearthOs, "Hearth OS", "Hearth Store app, updates included"), (Target::Steam, "Steam (Linux)", "Steam Deck and desktops"), (Target::Test, "Test build", "A folder to try on another device")].into_iter().enumerate() {
                                    let on = pane.target == t;
                                    let frame = egui::Frame::new().fill(if on { look::PICKED } else { look::CARD }).stroke(egui::Stroke::new(if on { 1.5 } else { 1.0 }, if on { look::EMBER } else { egui::Color32::from_rgb(0x2C, 0x28, 0x24) })).corner_radius(egui::CornerRadius::same(12)).inner_margin(egui::Margin::same(14));
                                    let r = frame.show(&mut cols[k], |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.label(egui::RichText::new(name).color(look::TEXT).strong());
                                        ui.label(egui::RichText::new(about).color(look::DIM).small());
                                    });
                                    if r.response.interact(egui::Sense::click()).clicked() {
                                        pane.target = t;
                                    }
                                }
                            });
                        });
                        ui.add_space(10.0);
                        // What goes in.
                        look::card().show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(look::heading("What goes in", 15.0));
                            ui.add_space(4.0);
                            let levels = level_files(&project);
                            let row = |ui: &mut egui::Ui, label: &str, right: &mut dyn FnMut(&mut egui::Ui)| {
                                ui.horizontal(|ui| {
                                    ui.set_min_height(34.0);
                                    ui.label(egui::RichText::new(label).color(look::TEXT));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| right(ui));
                                });
                                ui.separator();
                            };
                            let names = levels.iter().map(|l| Path::new(l).file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()).collect::<Vec<_>>().join(", ");
                            row(ui, "Levels", &mut |ui| {
                                ui.label(egui::RichText::new(if names.is_empty() { "None yet".to_string() } else { names.clone() }).color(look::SOFT));
                            });
                            row(ui, "Starts in", &mut |ui| {
                                egui::ComboBox::from_id_salt("package level").selected_text(if pane.level.is_empty() { "Pick a level".to_string() } else { pane.level.clone() }).width(220.0).show_ui(ui, |ui| {
                                    for l in &levels {
                                        ui.selectable_value(&mut pane.level, l.clone(), l);
                                    }
                                });
                            });
                            row(ui, "Name", &mut |ui| {
                                ui.add(egui::TextEdit::singleline(&mut pane.display).desired_width(220.0));
                            });
                            row(ui, "Version", &mut |ui| {
                                ui.add(egui::TextEdit::singleline(&mut pane.version).hint_text("Ask Dragongamer9").desired_width(160.0));
                            });
                            row(ui, "Picture", &mut |ui| {
                                ui.add(egui::TextEdit::singleline(&mut pane.icon).hint_text("a .png (optional)").desired_width(220.0));
                            });
                            row(ui, "Put it in", &mut |ui| {
                                ui.add(egui::TextEdit::singleline(&mut pane.out).desired_width(320.0));
                            });
                            row(ui, "Leave out editor-only files", &mut |ui| {
                                toggle(ui, &mut pane.leave_out_editor);
                            });
                            row(ui, "Build on GitHub (32-core)", &mut |ui| {
                                let mut off = false;
                                ui.add_enabled_ui(false, |ui| toggle(ui, &mut off)).response.on_hover_text("Packaged here on this computer; GitHub's paid build machines are only used with the owner's go-ahead");
                            });
                        });
                        ui.add_space(10.0);
                        // Checks before packaging.
                        look::card().show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(look::heading("Checks before packaging", 15.0));
                            ui.add_space(4.0);
                            // Checked again every few seconds (reading every level isn't free).
                            let kept = ui.ctx().memory_mut(|m| m.data.get_temp::<(std::time::Instant, Vec<(bool, String)>)>(egui::Id::unique("package checks")));
                            let found = match kept.filter(|(t, _)| t.elapsed().as_secs() < 10) {
                                Some((_, c)) => c,
                                None => {
                                    let c = checks(&project);
                                    ui.ctx().memory_mut(|m| m.data.insert_temp(egui::Id::unique("package checks"), (std::time::Instant::now(), c.clone())));
                                    c
                                }
                            };
                            for (ok, what) in &found {
                                ui.label(egui::RichText::new(format!("{}  {what}", if *ok { "Yes" } else { "Look" })).color(if *ok { look::TEXT } else { egui::Color32::from_rgb(0xF0, 0xC0, 0x6A) }));
                            }
                            if let Some(p) = &problem {
                                ui.label(egui::RichText::new(p).color(look::DIM));
                            }
                            match &pane.last {
                                Some(Ok(files)) => {
                                    ui.colored_label(look::GOOD_TEXT, "Made:");
                                    for f in files {
                                        ui.monospace(f.display().to_string());
                                    }
                                    if pane.target == Target::HearthOs {
                                        ui.weak("Upload the AppImage and SHA256SUMS.txt to a release; the Hearth Store checks one against the other.");
                                    }
                                }
                                Some(Err(e)) => {
                                    ui.colored_label(look::BAD, e);
                                }
                                None => {}
                            }
                        });
                    });
                    // The estimate, and the last package.
                    look::card().show(ui, |ui| ui.vertical(|ui| {
                        ui.set_width(side);
                        ui.label(look::heading("Estimate", 14.0));
                        let pair = |ui: &mut egui::Ui, a: &str, b: &str| {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(a).color(look::DIM));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(egui::RichText::new(b).color(look::TEXT)));
                            });
                        };
                        let mb = ui.ctx().memory_mut(|m| m.data.get_temp::<f64>(egui::Id::unique(("package mb", &project)))).unwrap_or_else(|| {
                            let mb = project_mb(&project);
                            ui.ctx().memory_mut(|m| m.data.insert_temp(egui::Id::unique(("package mb", &project)), mb));
                            mb
                        });
                        let size = if mb >= 1024.0 { format!("about {:.1} GB", mb / 1024.0) } else { format!("about {:.0} MB", mb.max(1.0)) };
                        pair(ui, "Download size", &size);
                        // As approved: what it would take on GitHub's 32-core machine (packaging runs here today, for
                        // nothing; the paid machine needs the owner's go-ahead).
                        let (minutes, dollars) = github_estimate(mb);
                        pair(ui, "Time on GitHub", &format!("about {minutes} min"));
                        pair(ui, "Cost", &cost_words(dollars));
                        ui.label(egui::RichText::new(format!("If built on GitHub's 32-core machine (${GITHUB_32_CORE_PER_MINUTE} a minute). Made on this computer it costs nothing.")).small().color(look::DIM));
                        ui.separator();
                        ui.label(look::heading("Last package", 14.0));
                        ui.label(egui::RichText::new(last_package(Path::new(&pane.out)).unwrap_or_else(|| "None yet".into())).color(look::DIM));
                    }));
                });
            });
        }
        // Its title bar is hidden (as approved): Close is its own button. Still packaging: it stays.
        if pane.busy() || (open && !close) {
            self.package = Some(pane);
        }
    }
}

/// A switch like the approved screens' (ember when on).
pub fn toggle(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let (r, mut resp) = ui.allocate_exact_size(egui::vec2(32.0, 18.0), egui::Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool(resp.id, *on);
    let fill = if *on { crate::look::EMBER } else { egui::Color32::from_rgb(0x3A, 0x35, 0x30) };
    ui.painter().rect_filled(r, egui::CornerRadius::same(9), fill);
    let x = egui::lerp((r.left() + 9.0)..=(r.right() - 9.0), t);
    ui.painter().circle_filled(egui::pos2(x, r.center().y), 6.5, if *on { crate::look::ON_EMBER } else { egui::Color32::from_rgb(0x8D, 0x85, 0x7B) });
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_github_estimate_reads_like_the_approved_one() {
        // About 1.1 GB: about 12 minutes, about $1 (as the approved Package screen).
        let (m, d) = github_estimate(1126.0);
        assert_eq!(m, 12);
        assert_eq!(cost_words(d), "about $1");
        assert_eq!(cost_words(0.49), "about 49¢");
        assert_eq!(github_estimate(0.0).0, 6, "setting up takes a few minutes even for a tiny game");
    }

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
