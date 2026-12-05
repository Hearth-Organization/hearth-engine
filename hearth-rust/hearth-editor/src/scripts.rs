//! The script editor and console (LuaIDE, HearthScriptConsole): the level folder's Hearth Script files, edited with
//! colours, checked as you type (the mistake's line marked, with how to fix it), saved safely, and run with an
//! event to see what they say.

use std::path::{Path, PathBuf};

const KEYWORDS: &[&str] = &["let", "keep", "fn", "return", "if", "else", "while", "for", "in", "when", "and", "or", "not", "true", "false", "nil", "break", "continue"];

pub struct Scripts {
    pub folder: PathBuf,
    pub open: Option<PathBuf>,
    pub text: String,
    saved_text: String,
    /// The mistake in the text as it is (line, message).
    pub mistake: Option<(u32, String)>,
    /// What's typed in the console: an event and its values ("picked_up Gym key").
    pub console: String,
    pub output: Vec<String>,
    pub new_name: String,
    /// A line to send to the level that's open (every script on its things hears it), picked up by the editor.
    pub to_level: Option<String>,
    /// Finding where a name is used: what's typed, and what was found (file, line, the line's text).
    pub find: String,
    pub found: Option<Vec<(PathBuf, u32, String)>>,
    /// The line to show after opening a file from what was found.
    pub at_line: Option<u32>,
    /// The debugger: stop points by script file (as the level's things name it, "door.hs"), and a run that reached
    /// one, being stepped through (the game waits meanwhile).
    pub stops: std::collections::BTreeMap<String, std::collections::BTreeSet<u32>>,
    pub paused: Option<hearth_game::scripting::ScriptPaused>,
}

/// Every line of the folder's scripts where `name` is used as a whole word (never inside a longer name; in strings
/// too, since events are named there): (file, line from 1, the line).
pub fn uses(folder: &Path, name: &str) -> Vec<(PathBuf, u32, String)> {
    let name = name.trim();
    if name.is_empty() {
        return Vec::new();
    }
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let mut out = Vec::new();
    for f in list(folder) {
        let Ok(text) = std::fs::read_to_string(&f) else { continue };
        for (k, line) in text.lines().enumerate() {
            let found = line.match_indices(name).any(|(i, _)| {
                let before = line[..i].chars().next_back();
                let after = line[i + name.len()..].chars().next();
                !before.is_some_and(word) && !after.is_some_and(word)
            });
            if found {
                out.push((f.clone(), k as u32 + 1, line.trim().to_string()));
            }
        }
    }
    out
}

/// An event and its values from a console line ("picked_up Gym key": one text value unless all are numbers).
pub fn parse_line(line: &str) -> Option<(String, Vec<hearth_script::Value>)> {
    let mut words = line.split_whitespace();
    let event = words.next()?.to_string();
    let rest: Vec<&str> = words.collect();
    let values = if !rest.is_empty() && rest.iter().all(|w| w.parse::<f64>().is_ok()) {
        rest.iter().map(|w| hearth_script::Value::Num(w.parse().unwrap_or(0.0))).collect()
    } else if rest.is_empty() {
        Vec::new()
    } else {
        vec![hearth_script::Value::text(&rest.join(" "))]
    };
    Some((event, values))
}

/// Sends an event to every script in a level's world (loading them first if they aren't yet), and gives what they
/// said and what went wrong.
pub fn send_to_level(world: &mut hearth_world::World, folder: &Path, line: &str) -> Vec<String> {
    let Some((event, values)) = parse_line(line) else { return vec!["type an event first".into()] };
    if world.resource::<hearth_game::scripting::Scripts>().is_none() {
        let mut s = hearth_game::scripting::Scripts::default();
        s.folder = folder.to_path_buf();
        world.insert_resource(s);
    }
    // Loaded (and started) as the game would; then the event.
    hearth_game::scripting::system(world);
    let mut out = Vec::new();
    if let Some(mut s) = world.remove_resource::<hearth_game::scripting::Scripts>() {
        out.append(&mut s.notes);
        s.send(world, &event, &values);
        out.append(&mut s.notes);
        world.insert_resource(s);
    }
    // What the scripts asked for (moving, hiding...) happens now.
    hearth_game::scripting::system(world);
    if let Some(s) = world.resource_mut::<hearth_game::scripting::Scripts>() {
        out.append(&mut s.notes);
    }
    if out.is_empty() {
        out.push(format!("sent {event} to the level (nothing said anything)"));
    }
    out
}

/// Script files: .hs (and the older .hscript).
pub fn is_script(p: &Path) -> bool {
    matches!(p.extension().and_then(|e| e.to_str()), Some("hs") | Some("hscript"))
}

pub fn list(folder: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| is_script(p)).collect();
    for sub in ["scripts", "Scripts"] {
        out.extend(std::fs::read_dir(folder.join(sub)).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| is_script(p)));
    }
    out.sort();
    out
}

/// The mistake in a script, if any (its line, and the message with the hint).
pub fn check(src: &str) -> Option<(u32, String)> {
    hearth_script::parser::parse(src).err().map(|e| (e.at.line, match &e.hint {
        Some(h) => format!("line {}: {} ({h})", e.at.line, e.message),
        None => format!("line {}: {}", e.at.line, e.message),
    }))
}

/// Loads the script and fires an event with values (numbers where they look like numbers); what it says comes back.
pub fn run(name: &str, src: &str, line: &str) -> Vec<String> {
    let mut engine = hearth_script::Engine::new(name);
    let mut out = Vec::new();
    let loaded = engine.load(src);
    out.extend(engine.take_output());
    if let Err(e) = loaded {
        out.push(e.to_string());
        return out;
    }
    let mut words = line.split_whitespace();
    if let Some(event) = words.next() {
        let rest: Vec<&str> = words.collect();
        // One text value unless they're all numbers ("picked_up Gym key" is one value).
        let values: Vec<hearth_script::Value> = if !rest.is_empty() && rest.iter().all(|w| w.parse::<f64>().is_ok()) {
            rest.iter().map(|w| hearth_script::Value::Num(w.parse().unwrap_or(0.0))).collect()
        } else if rest.is_empty() {
            Vec::new()
        } else {
            vec![hearth_script::Value::text(&rest.join(" "))]
        };
        if !engine.listens(event) {
            out.push(format!("nothing in {name} listens for {event}"));
        }
        let fired = engine.fire(event, &values);
        out.extend(engine.take_output());
        if let Err(e) = fired {
            out.push(e.to_string());
        }
    }
    if out.is_empty() {
        out.push("(it ran and said nothing)".into());
    }
    out
}

/// Colours for the code: keywords, text in quotes, numbers, comments; the line with the mistake underlined.
pub fn colour(src: &str, mistake_line: Option<u32>, font: egui::FontId) -> egui::text::LayoutJob {
    colour_at(src, mistake_line, None, font)
}

/// The same, with the line the debugger stopped on lit up.
pub fn colour_at(src: &str, mistake_line: Option<u32>, current_line: Option<u32>, font: egui::FontId) -> egui::text::LayoutJob {
    use egui::{text::TextFormat, Color32};
    let plain = TextFormat { font_id: font.clone(), color: Color32::from_rgb(0xEC, 0xE6, 0xDE), ..Default::default() };
    let with = |c: Color32| TextFormat { color: c, ..plain.clone() };
    let mut job = egui::text::LayoutJob::default();
    for (ln, line) in src.split_inclusive('\n').enumerate() {
        let bad = mistake_line == Some(ln as u32 + 1);
        let here = current_line == Some(ln as u32 + 1);
        let fmt = |f: TextFormat| {
            let f = if here { TextFormat { background: Color32::from_rgba_unmultiplied(0xF0, 0x8C, 0x3C, 0x50), ..f } } else { f };
            if bad { TextFormat { underline: egui::Stroke::new(1.5, Color32::from_rgb(0xFF, 0x7A, 0x60)), ..f } } else { f }
        };
        let chars: Vec<char> = line.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            let c = chars[i];
            let start = i;
            let f = if c == '/' && chars.get(i + 1) == Some(&'/') {
                i = chars.len();
                with(Color32::from_rgb(0x8A, 0x82, 0x78))
            } else if c == '"' {
                i += 1;
                while i < chars.len() && chars[i] != '"' {
                    i += 1;
                }
                i = (i + 1).min(chars.len());
                with(Color32::from_rgb(0xA8, 0xD8, 0x8C))
            } else if c.is_ascii_digit() {
                while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                    i += 1;
                }
                with(Color32::from_rgb(0xE8, 0xB8, 0x6A))
            } else if c.is_alphabetic() || c == '_' {
                while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                    i += 1;
                }
                let w: String = chars[start..i].iter().collect();
                if KEYWORDS.contains(&w.as_str()) {
                    with(Color32::from_rgb(0xF0, 0x8C, 0x3C))
                } else if chars.get(i) == Some(&'(') {
                    with(Color32::from_rgb(0x8C, 0xC4, 0xF0))
                } else {
                    plain.clone()
                }
            } else {
                i += 1;
                plain.clone()
            };
            job.append(&chars[start..i].iter().collect::<String>(), 0.0, fmt(f));
        }
    }
    job
}

impl Scripts {
    pub fn new(folder: &Path) -> Scripts {
        let mut s = Scripts { folder: folder.to_path_buf(), open: None, text: String::new(), saved_text: String::new(), mistake: None, console: String::new(), output: Vec::new(), new_name: "door.hs".into(), to_level: None, find: String::new(), found: None, at_line: None, stops: Default::default(), paused: None };
        if let Some(first) = list(folder).into_iter().next() {
            s.open_file(&first);
        }
        s
    }

    pub fn unsaved(&self) -> bool {
        self.text != self.saved_text
    }

    /// The open script's name as the level's things name it (relative to the folder).
    pub fn open_name(&self) -> Option<String> {
        let p = self.open.as_ref()?;
        Some(p.strip_prefix(&self.folder).unwrap_or(p).to_string_lossy().replace('\\', "/"))
    }

    /// A stop point on (or off) a line of the open script.
    pub fn toggle_stop(&mut self, line: u32) {
        let Some(name) = self.open_name() else { return };
        let set = self.stops.entry(name.clone()).or_default();
        if !set.remove(&line) {
            set.insert(line);
        }
        if set.is_empty() {
            self.stops.remove(&name);
        }
    }

    /// The stop points as the game reads them.
    pub fn stops_for_game(&self) -> hearth_game::scripting::ScriptStops {
        hearth_game::scripting::ScriptStops(self.stops.iter().map(|(f, l)| (f.clone(), l.iter().copied().collect())).collect())
    }

    /// The debugger's buttons and what's in reach, while a run is stopped. True when the game may go on.
    fn debug_ui(&mut self, ui: &mut egui::Ui) -> bool {
        let Some(p) = &mut self.paused else { return true };
        let stops: std::collections::BTreeSet<u32> = self.stops.get(&p.file).cloned().unwrap_or_default();
        let mut go_on = false;
        egui::Frame::group(ui.style()).fill(egui::Color32::from_rgb(0x2A, 0x22, 0x1C)).show(ui, |ui| {
            match p.trace.current() {
                Some(step) => ui.strong(format!("Stopped in {} at line {} (the game waits)", p.file, step.line)),
                None => ui.strong(format!("{} ran to the end", p.file)),
            };
            ui.horizontal(|ui| {
                let more = !p.trace.finished();
                if ui.add_enabled(more, egui::Button::new("Step")).on_hover_text("The next line, into what this line calls").clicked() {
                    p.trace.step();
                }
                if ui.add_enabled(more, egui::Button::new("Step over")).on_hover_text("The next line here, past what this line calls").clicked() {
                    p.trace.step_over();
                }
                if ui.add_enabled(more, egui::Button::new("Step out")).on_hover_text("Back to what called this").clicked() {
                    p.trace.step_out();
                }
                if ui.add_enabled(p.trace.at > 0, egui::Button::new("Back")).on_hover_text("The line before").clicked() {
                    p.trace.back();
                }
                if ui.button("Continue").on_hover_text("On to the next stop point, or let the game go on").clicked() {
                    p.trace.continue_to(&stops);
                    if p.trace.finished() {
                        go_on = true;
                    }
                }
            });
            if p.trace.cut_short {
                ui.weak(format!("Only the first {} lines it ran were kept.", hearth_script::debug::MAX_STEPS));
            }
            if let Some(step) = p.trace.current() {
                if step.values.is_empty() {
                    ui.weak("Nothing in reach here yet.");
                }
                egui::ScrollArea::vertical().id_salt("debug values").max_height(140.0).show(ui, |ui| {
                    egui::Grid::new("debug values grid").striped(true).show(ui, |ui| {
                        for (n, v) in &step.values {
                            ui.label(egui::RichText::new(n).monospace());
                            ui.label(egui::RichText::new(v).monospace());
                            ui.end_row();
                        }
                    });
                });
            }
        });
        if go_on || self.paused.as_ref().is_some_and(|p| p.trace.finished() && p.trace.steps.is_empty()) {
            self.paused = None;
            return true;
        }
        false
    }

    pub fn open_file(&mut self, p: &Path) {
        match std::fs::read_to_string(p) {
            Ok(t) => {
                self.text = t.clone();
                self.saved_text = t;
                self.open = Some(p.to_path_buf());
                self.mistake = check(&self.text);
                self.output.clear();
            }
            Err(e) => self.output.push(format!("can't open {}: {e}", p.display())),
        }
    }

    pub fn save(&mut self) -> Result<(), String> {
        let Some(p) = &self.open else { return Err("no script is open".into()) };
        hearth_save::write_atomic(p, self.text.as_bytes())?;
        self.saved_text = self.text.clone();
        Ok(())
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        let files = list(&self.folder);
        let mut pick = None;
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(170.0);
                ui.strong("Scripts");
                if files.is_empty() {
                    ui.weak("None here yet.");
                }
                for f in &files {
                    let name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    if ui.selectable_label(self.open.as_deref() == Some(f.as_path()), name).clicked() {
                        pick = Some(f.clone());
                        self.at_line = None;
                    }
                }
                ui.separator();
                ui.add(egui::TextEdit::singleline(&mut self.new_name).desired_width(160.0));
                ui.separator();
                ui.strong("Where is it used?");
                let r = ui.add(egui::TextEdit::singleline(&mut self.find).hint_text("a name: picked_up, door_open").desired_width(160.0));
                if ui.button("Find").clicked() || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) {
                    self.found = Some(uses(&self.folder, &self.find));
                }
                if let Some(found) = &self.found {
                    if found.is_empty() {
                        ui.weak("Not used in any script here.");
                    }
                    egui::ScrollArea::vertical().id_salt("found uses").max_height(180.0).show(ui, |ui| {
                        for (f, line, text) in found {
                            let file = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                            if ui.selectable_label(false, format!("{file}:{line}")).on_hover_text(text).clicked() {
                                pick = Some(f.clone());
                                self.at_line = Some(*line);
                            }
                        }
                    });
                }
                ui.separator();
                if ui.button("New script").clicked() {
                    let name = if self.new_name.ends_with(".hs") { self.new_name.clone() } else { format!("{}.hs", self.new_name) };
                    let p = self.folder.join(&name);
                    if p.exists() {
                        self.output.push(format!("{name} is already there"));
                    } else {
                        let start = "// What happens in the game.\nwhen level_started() {\n    say(\"hello\")\n}\n";
                        match hearth_save::write_atomic(&p, start.as_bytes()) {
                            Ok(()) => pick = Some(p),
                            Err(e) => self.output.push(e),
                        }
                    }
                }
            });
            ui.separator();
            ui.vertical(|ui| {
                let Some(p) = self.open.clone() else {
                    ui.weak("Pick or make a script.");
                    return;
                };
                ui.horizontal(|ui| {
                    ui.strong(p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
                    if let Some(l) = self.at_line {
                        ui.colored_label(egui::Color32::from_rgb(0xF0, 0x8C, 0x3C), format!("line {l}"));
                    }
                    if self.unsaved() {
                        ui.weak("(not saved)");
                    }
                    if ui.add_enabled(self.unsaved(), egui::Button::new("Save")).clicked() {
                        if let Err(e) = self.save() {
                            self.output.push(e);
                        }
                    }
                });
                // The debugger: a run stopped in this script shows its line; the game waits until Continue.
                if self.paused.is_some() {
                    self.debug_ui(ui);
                }
                let name = self.open_name().unwrap_or_default();
                let current = self.paused.as_ref().filter(|q| q.file == name).and_then(|q| q.trace.current()).map(|st| st.line);
                let mistake = self.mistake.clone();
                let font = egui::FontId::monospace(13.0);
                let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, wrap: f32| {
                    let mut job = colour_at(text.as_str(), mistake.as_ref().map(|m| m.0), current, font.clone());
                    job.wrap.max_width = wrap;
                    ui.painter().layout_job(job)
                };
                let lines = self.text.lines().count().max(1) as u32;
                let my_stops = self.stops.get(&name).cloned().unwrap_or_default();
                let row = ui.painter().layout_no_wrap("0".into(), font.clone(), egui::Color32::WHITE).size().y;
                let mut toggle = None;
                let edit = egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        // Stop points: click a line's number (a dot marks one; the game stops there while it plays).
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            ui.add_space(2.0);
                            for l in 1..=lines {
                                let on = my_stops.contains(&l);
                                let txt = egui::RichText::new(format!("{} {l:>3}", if on { "●" } else { " " })).monospace().size(13.0).color(if on { egui::Color32::from_rgb(0xFF, 0x6A, 0x50) } else if current == Some(l) { egui::Color32::from_rgb(0xF0, 0x8C, 0x3C) } else { egui::Color32::from_gray(0x70) });
                                let r = ui.add_sized([46.0, row], egui::Label::new(txt).sense(egui::Sense::click())).on_hover_text(if on { "Take the stop point away" } else { "Stop here while the game plays" });
                                if r.clicked() {
                                    toggle = Some(l);
                                }
                            }
                        });
                        ui.add(egui::TextEdit::multiline(&mut self.text).code_editor().desired_rows(16).desired_width(f32::INFINITY).layouter(&mut layouter))
                    })
                    .inner
                });
                if let Some(l) = toggle {
                    self.toggle_stop(l);
                }
                if edit.inner.changed() {
                    self.mistake = check(&self.text);
                }
                match &self.mistake {
                    Some((_, m)) => ui.colored_label(egui::Color32::from_rgb(0xFF, 0x9F, 0x8F), m),
                    None => ui.colored_label(egui::Color32::from_rgb(0x6E, 0xBE, 0x78), "No mistakes found."),
                };
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label("Try it:");
                    let r = ui.add(egui::TextEdit::singleline(&mut self.console).hint_text("an event and its value: picked_up Gym key").desired_width(320.0));
                    let go = ui.button("Run").clicked() || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
                    if go {
                        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        self.output.push(format!("> {}", self.console));
                        let said = run(&name, &self.text, &self.console);
                        self.output.extend(said);
                    }
                    if ui.button("Send to the level").on_hover_text("Every script on the open level's things hears it, and does what it does there").clicked() {
                        self.output.push(format!("> (level) {}", self.console));
                        self.to_level = Some(self.console.clone());
                    }
                });
                egui::ScrollArea::vertical().id_salt("script output").max_height(120.0).stick_to_bottom(true).show(ui, |ui| {
                    for l in self.output.iter().rev().take(200).rev() {
                        ui.label(egui::RichText::new(l).monospace());
                    }
                });
            });
        });
        if let Some(p) = pick {
            if self.unsaved() {
                if let Err(e) = self.save() {
                    self.output.push(e);
                    return;
                }
            }
            self.open_file(&p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_are_checked_and_run() {
        let ok = "when picked_up(item) {\n    if item == \"Gym key\" { say(\"the gym door clicks\") }\n}\n";
        assert!(check(ok).is_none());
        let (line, m) = check("when picked_up(item) {\n    if item == {\n}\n").expect("a mistake");
        assert!(line >= 2, "{line}: {m}");
        let out = run("door.hs", ok, "picked_up Gym key");
        assert_eq!(out, ["the gym door clicks"]);
        let out = run("door.hs", ok, "opened 3");
        assert!(out[0].contains("nothing in door.hs listens for opened"), "{out:?}");
        let job = colour(ok, Some(2), egui::FontId::monospace(12.0));
        assert!(job.sections.len() > 10);
        assert_eq!(job.text, ok);
    }

    #[test]
    fn a_name_is_found_where_it_is_used_as_a_whole_word() {
        let dir = std::env::temp_dir().join(format!("hearth-script-uses-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("door.hs"), "when picked_up(item) {\n    say(\"picked_up_twice\")\n}\nwhen opened() { picked_up_count = 1 }\n").unwrap();
        std::fs::write(dir.join("gym.hs"), "when level_started() {\n    send(\"picked_up\", \"Gym key\")\n}\n").unwrap();
        let found = uses(&dir, "picked_up");
        let lines: Vec<(String, u32)> = found.iter().map(|(f, l, _)| (f.file_name().unwrap().to_string_lossy().into_owned(), *l)).collect();
        assert_eq!(lines, vec![("door.hs".to_string(), 1), ("gym.hs".to_string(), 2)], "not inside picked_up_twice or picked_up_count");
        assert!(uses(&dir, "  ").is_empty());
        assert!(uses(&dir, "nothing_here").is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod debugger_tests {
    use hearth_game::scripting::{Script, ScriptPaused, ScriptStops, Scripts as GameScripts};

    /// The Lua editor's debugger (LuaIDE): a stop point set in the Scripts window stops the playing game's script
    /// there, and the window steps through what it did.
    #[test]
    #[allow(clippy::field_reassign_with_default)]
    fn a_stop_point_in_the_scripts_window_stops_the_game_there() {
        let dir = std::env::temp_dir().join(format!("hearth-debugger-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("door.hs"), "let opened = 0\nwhen tick(dt) {\n    opened += 1\n    say(opened)\n}\n").unwrap();
        let mut sc = super::Scripts::new(&dir);
        assert_eq!(sc.open_name().as_deref(), Some("door.hs"));
        sc.toggle_stop(3);
        sc.toggle_stop(4);
        sc.toggle_stop(4);
        assert_eq!(sc.stops_for_game(), ScriptStops([("door.hs".to_string(), vec![3])].into_iter().collect()));
        let job = super::colour_at(&sc.text, None, Some(3), egui::FontId::monospace(12.0));
        assert!(job.sections.iter().any(|s| s.format.background != egui::Color32::TRANSPARENT), "the stopped line is lit");
        // The game: the door's script stops at line 3 and waits.
        let mut w = hearth_world::World::new();
        let door = w.spawn_named("Door", hearth_world::Transform::default());
        w.insert(door, Script { file: "door.hs".into() });
        let mut gs = GameScripts::default();
        gs.folder = dir.clone();
        w.insert_resource(gs);
        w.insert_resource(sc.stops_for_game());
        w.insert_resource(hearth_world::Time { delta: 0.016, elapsed: 0.0, frame: 1 });
        hearth_game::scripting::system(&mut w);
        let p = w.resource::<ScriptPaused>().cloned().expect("stopped at line 3");
        assert_eq!(p.file, "door.hs");
        assert_eq!(p.trace.current().map(|s| s.line), Some(3));
        assert!(p.trace.current().unwrap().values.iter().any(|(n, v)| n == "opened" && v == "0"), "{:?}", p.trace.current());
        // While it waits, scripts don't run.
        hearth_game::scripting::system(&mut w);
        assert_eq!(w.resource::<ScriptPaused>().map(|p| p.trace.steps.len()), Some(p.trace.steps.len()));
        // Continue (no more stop points this run) lets it go on.
        let mut t = w.remove_resource::<ScriptPaused>().unwrap().trace;
        t.continue_to(&[3].into_iter().collect());
        assert!(t.finished());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod level_tests {
    #[test]
    fn a_console_line_reaches_the_scripts_in_the_open_level() {
        let dir = std::env::temp_dir().join(format!("hearth-console-level-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("door.hs"), "when opened(by) { say(by) }\n").unwrap();
        let mut w = hearth_world::World::new();
        let door = w.spawn_named("Door", hearth_world::Transform::default());
        w.insert(door, hearth_game::scripting::Script { file: "door.hs".into() });
        let said = super::send_to_level(&mut w, &dir, "opened the janitor");
        assert!(said.iter().any(|l| l.contains("the janitor")), "{said:?}");
        assert_eq!(super::parse_line("score 3 4").map(|(e, v)| (e, v.len())), Some(("score".to_string(), 2)));
        assert!(super::parse_line("   ").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
