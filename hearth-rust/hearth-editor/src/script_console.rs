//! The script console (HearthScriptConsole), as approved: Hearth Script in the editor (the Rust editor's in place
//! of Python), to look at and change the open level a line at a time: `things()`, `find("light")`,
//! `where("Bulb")`, `count("lights")`, `move_to`, `move_by`, `turn_to`, `hide`, `show`, `destroy`,
//! `light("Bulb", 2)`, `volume("Hum", -20)`, `console("play hum")` and `say`. Each line and what came of it is kept
//! in the list; Saved scripts (the project's `scripts/console`) run again with a click; what Claude may do is shown,
//! greyed until Claude is in the editor. Changes can be undone like any other.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use glam::Vec3;
use hearth_script::{Engine, Value};
use hearth_world::{Entity, Name, Transform, World};

use crate::look;
use crate::Editor;

/// What a line asked the editor to do (done after it runs, as one change to undo).
#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    Move(String, Vec3, bool),
    Turn(String, f32),
    Hide(String, bool),
    Destroy(String),
    Light(String, f32),
    Volume(String, f32),
    Console(String),
}

#[derive(Default)]
struct Shared {
    places: Vec<(String, Vec3)>,
    kinds: Vec<(String, &'static str)>,
    cmds: Vec<Cmd>,
}

/// A line run: who ran it, when, the line, and what came of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub who: String,
    pub time: String,
    pub code: String,
    pub out: String,
    pub failed: bool,
}

fn text(a: &[Value], k: usize, what: &str) -> Result<String, String> {
    match a.get(k) {
        Some(Value::Text(t)) => Ok(t.to_string()),
        Some(v) => Err(format!("{what} needs a name in quotes, not {}", v.kind())),
        None => Err(format!("{what} needs a name")),
    }
}

fn num(a: &[Value], k: usize, what: &str) -> Result<f64, String> {
    a.get(k).and_then(Value::as_num).ok_or_else(|| format!("{what} needs a number as its value {}", k + 1))
}

/// What a thing is, for `count`.
fn kind_of(w: &World, e: Entity) -> &'static str {
    if w.has::<hearth_game::Lamp>(e) {
        "lights"
    } else if w.has::<hearth_audio::Emitter>(e) {
        "sounds"
    } else if w.has::<hearth_game::ModelRef>(e) || w.has::<hearth_game::Primitive>(e) {
        "models"
    } else if w.has::<hearth_physics::Body>(e) {
        "solids"
    } else {
        "other"
    }
}

/// Runs a line against a world (read only): what it said and the commands it asked for.
pub fn run(w: &World, line: &str) -> Result<(String, Vec<Cmd>), String> {
    let shared = Rc::new(RefCell::new(Shared::default()));
    {
        let mut s = shared.borrow_mut();
        for (e, n) in w.query::<Name>() {
            let at = w.get::<hearth_world::GlobalTransform>(e).map(|g| g.0.w_axis.truncate()).or_else(|| w.get::<Transform>(e).map(|t| t.translation)).unwrap_or(Vec3::ZERO);
            s.places.push((n.0.clone(), at));
            s.kinds.push((n.0.clone(), kind_of(w, e)));
        }
    }
    let mut engine = Engine::new("console");
    engine.step_limit = 2_000_000;
    let s = shared.clone();
    engine.register("things", move |_| Ok(Value::list(s.borrow().places.iter().map(|(n, _)| Value::text(n)).collect())));
    let s = shared.clone();
    engine.register("find", move |a| {
        let word = text(a, 0, "find")?.to_lowercase();
        Ok(Value::list(s.borrow().places.iter().filter(|(n, _)| n.to_lowercase().contains(&word)).map(|(n, _)| Value::text(n)).collect()))
    });
    let s = shared.clone();
    engine.register("where", move |a| {
        let name = text(a, 0, "where")?;
        Ok(s.borrow().places.iter().find(|(n, _)| *n == name).map(|(_, p)| Value::record(vec![("x", Value::Num(p.x as f64)), ("y", Value::Num(p.y as f64)), ("z", Value::Num(p.z as f64))])).unwrap_or(Value::Nil))
    });
    let s = shared.clone();
    engine.register("count", move |a| {
        let kind = text(a, 0, "count")?;
        if !["lights", "sounds", "models", "solids", "things"].contains(&kind.as_str()) {
            return Err(format!("count lights, sounds, models, solids or things, not \"{kind}\""));
        }
        Ok(Value::Num(s.borrow().kinds.iter().filter(|(_, k)| kind == "things" || *k == kind).count() as f64))
    });
    for (fname, relative) in [("move_to", false), ("move_by", true)] {
        let s = shared.clone();
        engine.register(fname, move |a| {
            let v = Vec3::new(num(a, 1, fname)? as f32, num(a, 2, fname)? as f32, num(a, 3, fname)? as f32);
            s.borrow_mut().cmds.push(Cmd::Move(text(a, 0, fname)?, v, relative));
            Ok(Value::Nil)
        });
    }
    let s = shared.clone();
    engine.register("turn_to", move |a| {
        s.borrow_mut().cmds.push(Cmd::Turn(text(a, 0, "turn_to")?, num(a, 1, "turn_to")? as f32));
        Ok(Value::Nil)
    });
    for (fname, hide) in [("hide", true), ("show", false)] {
        let s = shared.clone();
        engine.register(fname, move |a| {
            s.borrow_mut().cmds.push(Cmd::Hide(text(a, 0, fname)?, hide));
            Ok(Value::Nil)
        });
    }
    let s = shared.clone();
    engine.register("destroy", move |a| {
        s.borrow_mut().cmds.push(Cmd::Destroy(text(a, 0, "destroy")?));
        Ok(Value::Nil)
    });
    let s = shared.clone();
    engine.register("light", move |a| {
        s.borrow_mut().cmds.push(Cmd::Light(text(a, 0, "light")?, num(a, 1, "light")? as f32));
        Ok(Value::Nil)
    });
    let s = shared.clone();
    engine.register("volume", move |a| {
        s.borrow_mut().cmds.push(Cmd::Volume(text(a, 0, "volume")?, num(a, 1, "volume")? as f32));
        Ok(Value::Nil)
    });
    let s = shared.clone();
    engine.register("console", move |a| {
        s.borrow_mut().cmds.push(Cmd::Console(text(a, 0, "console")?));
        Ok(Value::Nil)
    });
    // A sum or a call gives its value; anything else runs as lines.
    let as_value = format!("let result__ = ({})\n", line.replace('\n', " "));
    let value = if !line.contains('\n') && engine.load(&as_value).is_ok() {
        engine.get("result__")
    } else {
        engine.load(line).map_err(|e| e.to_string())?;
        None
    };
    let mut out = engine.take_output();
    if let Some(v) = value.filter(|v| !matches!(v, Value::Nil)) {
        out.push(v.to_string());
    }
    let cmds = std::mem::take(&mut shared.borrow_mut().cmds);
    Ok((out.join("\n"), cmds))
}

/// Where a project's saved console scripts are.
pub fn saved_folder(project: &Path) -> PathBuf {
    project.join("scripts").join("console")
}

/// The saved scripts: (name, file, times used).
pub fn saved(project: &Path) -> Vec<(String, PathBuf, u32)> {
    let uses: std::collections::BTreeMap<String, u32> = std::fs::read(saved_folder(project).join("uses.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let mut out: Vec<(String, PathBuf, u32)> = std::fs::read_dir(saved_folder(project))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "hs"))
        .map(|p| {
            let name = p.file_stem().map(|n| n.to_string_lossy().replace('-', " ")).unwrap_or_default();
            let n = uses.get(&name).copied().unwrap_or(0);
            let mut name = name;
            if let Some(f) = name.get_mut(0..1) {
                f.make_ascii_uppercase();
            }
            (name, p, n)
        })
        .collect();
    out.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.cmp(&b.0)));
    out
}

/// Counts a use of a saved script.
pub fn used(project: &Path, file: &Path) {
    let path = saved_folder(project).join("uses.json");
    let mut uses: std::collections::BTreeMap<String, u32> = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let name = file.file_stem().map(|n| n.to_string_lossy().replace('-', " ")).unwrap_or_default();
    *uses.entry(name).or_insert(0) += 1;
    if let Ok(t) = serde_json::to_string_pretty(&uses) {
        let _ = hearth_save::write_atomic(&path, t.as_bytes());
    }
}

/// Saves a line or a few as a script named by its words.
pub fn save_script(project: &Path, name: &str, code: &str) -> Result<PathBuf, String> {
    let file: String = name.trim().chars().map(|c| if c.is_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
    let file = file.trim_matches('-').to_string();
    if file.is_empty() {
        return Err("give it a name".into());
    }
    std::fs::create_dir_all(saved_folder(project)).map_err(|e| e.to_string())?;
    let path = crate::import_pane::free_name(&saved_folder(project), &format!("{file}.hs"));
    hearth_save::write_atomic(&path, code.as_bytes())?;
    Ok(path)
}

#[derive(Default)]
pub struct ScriptConsole {
    pub entries: Vec<Entry>,
    pub input: String,
    pub naming: Option<String>,
    pub said: Option<String>,
}

impl Editor {
    /// Runs a line in the console: done as one change (Undo puts it back).
    pub fn run_console_line(&mut self, line: &str) -> Entry {
        let time = crate::console_pane::clock(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0), self.log_offset())[..5].to_string();
        let (out, failed) = match run(&self.game.world, line) {
            Ok((out, cmds)) => {
                let mut said = vec![out];
                let mut touched = false;
                for c in cmds {
                    match self.do_cmd(&c) {
                        Ok(Some(s)) => said.push(s),
                        Ok(None) => touched = true,
                        Err(e) => said.push(e),
                    }
                }
                if touched {
                    self.game.world.update_transforms();
                    self.changed();
                }
                (said.into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n"), false)
            }
            Err(e) => (e, true),
        };
        Entry { who: "You".into(), time, code: line.to_string(), out, failed }
    }

    fn named(&self, name: &str) -> Result<Entity, String> {
        self.game.world.query::<Name>().find(|(_, n)| n.0 == name).map(|(e, _)| e).ok_or_else(|| format!("there's nothing called \"{name}\""))
    }

    fn do_cmd(&mut self, c: &Cmd) -> Result<Option<String>, String> {
        match c {
            Cmd::Move(n, v, relative) => {
                let e = self.named(n)?;
                let t = self.game.world.get_mut::<Transform>(e).ok_or("it has no place")?;
                t.translation = if *relative { t.translation + *v } else { *v };
            }
            Cmd::Turn(n, deg) => {
                let e = self.named(n)?;
                let t = self.game.world.get_mut::<Transform>(e).ok_or("it has no place")?;
                t.rotation = glam::Quat::from_rotation_z(deg.to_radians());
            }
            Cmd::Hide(n, hide) => {
                let e = self.named(n)?;
                if *hide {
                    self.game.world.insert(e, hearth_game::Hidden);
                } else {
                    self.game.world.remove::<hearth_game::Hidden>(e);
                }
            }
            Cmd::Destroy(n) => {
                let e = self.named(n)?;
                self.game.world.despawn(e);
            }
            Cmd::Light(n, k) => {
                let e = self.named(n)?;
                self.game.world.get_mut::<hearth_game::Lamp>(e).ok_or_else(|| format!("{n} isn't a light"))?.intensity = k.max(0.0);
            }
            Cmd::Volume(n, db) => {
                let e = self.named(n)?;
                self.game.world.get_mut::<hearth_audio::Emitter>(e).ok_or_else(|| format!("{n} has no sound"))?.volume = db.clamp(-80.0, 24.0);
            }
            Cmd::Console(line) => {
                return Ok(Some(hearth_game::console::run(&mut self.game.world, line)));
            }
        }
        Ok(None)
    }

    pub(crate) fn script_console_box(&mut self, ui: &mut egui::Ui) {
        let Some(mut pane) = self.script_console.take() else { return };
        let project = crate::hub::project_of(&self.folder).unwrap_or_else(|| self.folder.clone());
        let scripts = saved(&project);
        let mut close = false;
        let mut run_now: Option<(String, Option<PathBuf>)> = None;
        // Ctrl Enter: what was typed goes to the Claude panel (opened with it, to send)
        let mut for_claude: Option<String> = None;
        let mut save_as: Option<String> = None;
        if crate::tabs::shown(ui.ctx(), "Script console") {
            crate::tabs::place(ui.ctx(), egui::Window::new("Script console").title_bar(false).default_size([1500.0, 860.0]).fade_in(false), "Script console").show(ui.ctx(), |ui| {
                crate::tabs::fill(ui);
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::hover());
                    ui.painter().rect_filled(r, egui::CornerRadius::same(9), look::EMBER);
                    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, ">_", egui::FontId::monospace(13.0), look::ON_EMBER);
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new("Script console").color(look::TEXT).strong());
                        ui.label(egui::RichText::new("Hearth Script in the editor · what Claude uses to drive it").color(look::DIM).small());
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(look::pill_button("Close")).clicked() {
                            close = true;
                        }
                        let _ = ui.add_enabled(false, look::pill_button("Pause Claude")).on_disabled_hover_text("Claude works through the Claude panel; nothing of Claude's runs here to pause");
                        let _ = look::chip(ui, "Claude: through the Claude panel", look::FAINT);
                    });
                });
                ui.add_space(8.0);
                ui.horizontal_top(|ui| {
                    let wide = (ui.available_width() - 300.0).max(480.0);
                    ui.vertical(|ui| {
                        ui.set_width(wide);
                        look::card().show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.set_width(ui.available_width().max(1.0));
                                ui.set_min_height(690.0);
                                if pane.entries.is_empty() {
                                    ui.label(egui::RichText::new("Try things(), count(\"lights\"), where(\"Sun\"), move_by(\"Sun\", 0, 0, 2) or light(\"Bulb\", 2). Enter runs a line; Undo puts its changes back.").color(look::DIM));
                                }
                                egui::ScrollArea::vertical().max_height(680.0).stick_to_bottom(true).show(ui, |ui| {
                                    for e in &pane.entries {
                                        egui::Frame::new().fill(look::CARD).corner_radius(egui::CornerRadius::same(10)).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
                                            ui.set_width(ui.available_width().max(1.0));
                                            ui.horizontal(|ui| {
                                                ui.label(egui::RichText::new(&e.who).color(look::DIM).small());
                                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                    ui.label(egui::RichText::new(&e.time).color(look::FAINT).small());
                                                });
                                            });
                                            ui.label(egui::RichText::new(&e.code).monospace().color(look::TEXT));
                                            if !e.out.is_empty() {
                                                ui.label(egui::RichText::new(&e.out).monospace().color(if e.failed { look::BAD } else { look::GOOD_TEXT }));
                                            }
                                        });
                                        ui.add_space(6.0);
                                    }
                                });
                            });
                        });
                        ui.add_space(8.0);
                        egui::Frame::new().fill(look::PANEL).stroke(egui::Stroke::new(1.0, look::LINE)).corner_radius(egui::CornerRadius::same(10)).inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(">>>").monospace().color(look::EMBER));
                                let r = ui.add(egui::TextEdit::singleline(&mut pane.input).hint_text("Type Hearth Script, or describe what you want and press Ctrl Enter for Claude").font(egui::TextStyle::Monospace).frame(egui::Frame::NONE).desired_width(ui.available_width() - 70.0));
                                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && !pane.input.trim().is_empty() {
                                    if ui.input(|i| i.modifiers.command) {
                                        for_claude = Some(std::mem::take(&mut pane.input));
                                        pane.said = Some("In the Claude panel: press Send".into());
                                    } else {
                                        run_now = Some((std::mem::take(&mut pane.input), None));
                                    }
                                    r.request_focus();
                                }
                                if ui.add_enabled(!pane.input.trim().is_empty(), look::pill_button("Save")).on_hover_text("Keep it in Saved scripts").clicked() {
                                    pane.naming = Some(String::new());
                                }
                            });
                        });
                        if let Some(name) = &mut pane.naming {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("Its name").color(look::SOFT));
                                ui.add(egui::TextEdit::singleline(name).hint_text("Turn the lights down").desired_width(260.0));
                                if ui.add_enabled(!name.trim().is_empty(), look::pill_button("Save")).clicked() {
                                    save_as = Some(name.clone());
                                }
                                if ui.add(look::pill_button("Cancel")).clicked() {
                                    save_as = Some(String::new());
                                }
                            });
                        }
                        if let Some(s) = &pane.said {
                            ui.label(egui::RichText::new(s).color(look::DIM).small());
                        }
                    });
                    ui.vertical(|ui| {
                        ui.set_width(280.0);
                        look::card().show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.set_width(ui.available_width().max(1.0));
                                ui.label(egui::RichText::new("Saved scripts").color(look::TEXT).strong());
                                if scripts.is_empty() {
                                    ui.label(egui::RichText::new("None yet: Save keeps a line here.").color(look::DIM).small());
                                }
                                for (name, file, n) in &scripts {
                                    let resp = egui::Frame::new().corner_radius(egui::CornerRadius::same(8)).inner_margin(egui::Margin::symmetric(10, 6)).show(ui, |ui| {
                                        ui.set_width(ui.available_width().max(1.0));
                                        ui.label(egui::RichText::new(name).color(look::TEXT));
                                        ui.label(egui::RichText::new(format!("Used {n} time{}", if *n == 1 { "" } else { "s" })).color(look::DIM).small());
                                    });
                                    if resp.response.interact(egui::Sense::click()).on_hover_text("Run it").clicked() {
                                        match std::fs::read_to_string(file) {
                                            Ok(code) => run_now = Some((code, Some(file.clone()))),
                                            Err(e) => pane.said = Some(format!("Couldn't read {}: {e}", file.display())),
                                        }
                                    }
                                }
                            });
                        });
                        ui.add_space(10.0);
                        look::card().show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.set_width(ui.available_width().max(1.0));
                                ui.set_min_height(420.0);
                                ui.label(egui::RichText::new("Claude may").color(look::TEXT).strong());
                                for (what, how) in [("Read the level", "Always"), ("Change and save it", "Always"), ("Delete things", "Asks first"), ("Build the game", "Asks first")] {
                                    ui.horizontal(|ui| {
                                        ui.label(egui::RichText::new(what).color(look::FAINT));
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            ui.label(egui::RichText::new(how).color(look::FAINT)).on_hover_text("What Claude may do here (Hearth Settings › Claude)");
                                        });
                                    });
                                }
                            });
                        });
                    });
                });
            });
        }
        if let Some((code, file)) = run_now {
            let e = self.run_console_line(&code);
            if let Some(f) = file {
                used(&project, &f);
            }
            self.log.push("Editor", &format!("script: {}", e.code.lines().next().unwrap_or("")));
            pane.entries.push(e);
        }
        if let Some(name) = save_as {
            pane.naming = None;
            if !name.trim().is_empty() {
                pane.said = Some(match save_script(&project, &name, &pane.input) {
                    Ok(p) => format!("Saved {}", p.display()),
                    Err(e) => format!("Couldn't save it: {e}"),
                });
            }
        }
        if let Some(text) = for_claude {
            let claude = self.claude.get_or_insert_with(crate::claude_pane::ClaudePane::default);
            claude.text = format!("In the script console: {text}");
        }
        if !close {
            self.script_console = Some(pane);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_looks_at_the_level_and_asks_for_changes() {
        let mut w = World::new();
        let bulb = w.spawn_named("Bulb", Transform::at(Vec3::new(1.0, 2.0, 3.0)));
        w.insert(bulb, hearth_game::Lamp { color: [1.0; 3], intensity: 3.0, range: 7.0, cone: None, shadows: false, size: 0.0, length: 0.0, width: 0.0 });
        w.spawn_named("Wall", Transform::default());
        w.update_transforms();
        assert_eq!(run(&w, "count(\"lights\")").unwrap().0, "1");
        assert_eq!(run(&w, "where(\"Bulb\").z").unwrap().0, "3");
        let (out, cmds) = run(&w, "say(\"dimming\")\nlight(\"Bulb\", 0.5)").unwrap();
        assert_eq!(out, "dimming");
        assert_eq!(cmds, vec![Cmd::Light("Bulb".into(), 0.5)]);
        assert!(run(&w, "count(\"ghosts\")").is_err());
        let dir = std::env::temp_dir().join(format!("hearth-console-scripts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let f = save_script(&dir, "Dim the bulb", "light(\"Bulb\", 0.5)").unwrap();
        used(&dir, &f);
        used(&dir, &f);
        assert_eq!(saved(&dir), vec![("Dim the bulb".to_string(), f, 2)]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
