//! The console: settings ("variables") and commands typed while the game runs (` opens it). A world resource.
//!
//! Settings and keys bound to commands (`bind F5 quicksave`) are remembered in a file once a game calls
//! `remember_in` (O3DE's archived console variables and key bindings): only what the person changed is written,
//! a setting put back to its default is taken out, the file is written whole or not at all with a backup, and a
//! file that can't be read is never written over (the console says so).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value as Json};

use hearth_world::World;

pub type Command = fn(&mut World, &[&str]) -> String;

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Number(f32),
    Switch(bool),
    Text(String),
}

impl std::fmt::Display for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Value::Number(n) => write!(f, "{n}"),
            Value::Switch(b) => write!(f, "{}", if *b { "1" } else { "0" }),
            Value::Text(t) => write!(f, "{t}"),
        }
    }
}

#[derive(Clone)]
pub struct Console {
    vars: BTreeMap<String, (Value, String)>,
    defaults: BTreeMap<String, Value>,
    commands: BTreeMap<String, (Command, String)>,
    /// Keys bound to console lines, by key name ("F5" → "quicksave").
    binds: BTreeMap<String, String>,
    /// Where settings and keys are remembered (None: not remembered).
    file: Option<PathBuf>,
    /// The remembered file couldn't be read: nothing is written over it.
    file_problem: Option<String>,
    /// Remembered settings for names the game hasn't added yet (applied when it does).
    waiting: BTreeMap<String, String>,
    /// What was typed and answered, newest last.
    pub history: Vec<String>,
    pub open: bool,
    pub typing: String,
}

impl Default for Console {
    fn default() -> Console {
        let mut c = Console { vars: BTreeMap::new(), defaults: BTreeMap::new(), commands: BTreeMap::new(), binds: BTreeMap::new(), file: None, file_problem: None, waiting: BTreeMap::new(), history: Vec::new(), open: false, typing: String::new() };
        c.command("help", "lists every setting and command", |w, _| {
            let Some(c) = w.resource::<Console>() else { return String::new() };
            let mut out = String::from("Settings:");
            for (name, (v, help)) in &c.vars {
                out.push_str(&format!("\n  {name} = {v}   ({help})"));
            }
            out.push_str("\nCommands:");
            for (name, (_, help)) in &c.commands {
                out.push_str(&format!("\n  {name}   ({help})"));
            }
            out
        });
        crate::automation::add_commands(&mut c);
        c.var("physics_view", Value::Switch(false), "draw every physics shape");
        c.var("world_view", Value::Switch(false), "list the world's things and show one's settings while playing");
        c.command("bind", "bind KEY LINE: pressing the key runs the line (bind F5 quicksave); bind KEY shows it", |w, words| {
            let Some((&key, line)) = words.split_first() else { return "bind needs a key, then what it runs (bind F5 quicksave)".into() };
            let Some(code) = crate::input::key_named(key) else { return format!("\"{key}\" isn't a key name (letters, digits, F1 to F12, Space, Up, Numpad1, ...)") };
            let name = crate::input::key_name(code);
            let Some(c) = w.resource_mut::<Console>() else { return String::new() };
            if line.is_empty() {
                return match c.binds.get(&name) {
                    Some(l) => format!("{name} runs: {l}"),
                    None => format!("{name} isn't bound"),
                };
            }
            let line = line.join(" ");
            c.binds.insert(name.clone(), line.clone());
            let saved = c.remember(&json!({ "keys": { name.clone(): line.clone() } }));
            format!("{name} runs: {line}{saved}")
        });
        c.command("unbind", "unbind KEY: the key no longer runs anything", |w, words| {
            let Some(code) = words.first().and_then(|k| crate::input::key_named(k)) else { return "unbind needs a key name (unbind F5)".into() };
            let name = crate::input::key_name(code);
            let Some(c) = w.resource_mut::<Console>() else { return String::new() };
            if c.binds.remove(&name).is_none() {
                return format!("{name} wasn't bound");
            }
            let saved = c.remember(&json!({ "keys": { name.clone(): Json::Null } }));
            format!("{name} is free{saved}")
        });
        c.command("binds", "lists the keys bound to console lines", |w, _| {
            let Some(c) = w.resource::<Console>() else { return String::new() };
            if c.binds.is_empty() {
                return "No keys are bound (bind F5 quicksave)".into();
            }
            c.binds.iter().map(|(k, l)| format!("{k}: {l}")).collect::<Vec<_>>().join("\n")
        });
        c.command("anim_value", "anim_value THING NAME VALUE: sets a value a thing's animation graph tests (a number, or on / off)", crate::anim_graph::console_value);
        c
    }
}

impl Console {
    /// Adds a setting (games read it with `number`, `switch` or `text`).
    pub fn var(&mut self, name: &str, default: Value, help: &str) {
        if self.vars.contains_key(name) {
            return;
        }
        self.defaults.insert(name.to_string(), default.clone());
        self.vars.insert(name.to_string(), (default, help.to_string()));
        // A remembered value for it from the file.
        if let Some(raw) = self.waiting.remove(name) {
            if let Err(e) = self.apply(name, &raw) {
                self.history.push(format!("Your remembered {name} couldn't be used ({e}); it's back to {}", self.vars[name].0));
            }
        }
    }

    /// The setting's default (what it is when nobody changed it).
    pub fn default_of(&self, name: &str) -> Option<&Value> {
        self.defaults.get(name)
    }

    /// The key bound to run a line, if any.
    pub fn bound(&self, key: &str) -> Option<&str> {
        crate::input::key_named(key).and_then(|k| self.binds.get(&crate::input::key_name(k))).map(String::as_str)
    }

    /// Every bound key and its line.
    pub fn binds(&self) -> &BTreeMap<String, String> {
        &self.binds
    }

    /// Why the remembered file isn't being written (it couldn't be read), if so.
    pub fn file_problem(&self) -> Option<&str> {
        self.file_problem.as_deref()
    }

    /// Writes one change into the remembered file (merged with what's there). Gives back a note for the answer
    /// when it couldn't be saved.
    fn remember(&mut self, changes: &Json) -> String {
        let Some(path) = self.file.clone() else { return String::new() };
        if let Some(p) = &self.file_problem {
            return format!(" (not remembered: {p})");
        }
        match hearth_save::save_changes(&path, changes) {
            Ok(_) => String::new(),
            Err(e) => format!(" (not remembered: {e})"),
        }
    }

    /// Remembers settings and bound keys in `path` from now on, and puts back what it remembered. A file that
    /// can't be read (nor its backup) is left alone and nothing is written over it; the reason is given back.
    pub fn remember_in(&mut self, path: &Path) -> Result<(), String> {
        self.file = Some(path.to_path_buf());
        self.file_problem = None;
        let v = match hearth_save::load(path) {
            hearth_save::Loaded::Missing => return Ok(()),
            hearth_save::Loaded::Good(v) | hearth_save::Loaded::FromBackup(v) => v,
            hearth_save::Loaded::Broken(why) => {
                let msg = format!("{why}; your console settings and keys weren't loaded, and nothing will be saved over the file");
                self.file_problem = Some(msg.clone());
                self.history.push(msg.clone());
                return Err(msg);
            }
        };
        let settings = v.get("settings").and_then(Json::as_object).cloned().unwrap_or_default();
        for (name, raw) in settings {
            let raw = match raw {
                Json::String(s) => s,
                other => other.to_string(),
            };
            if self.vars.contains_key(&name) {
                if let Err(e) = self.apply(&name, &raw) {
                    self.history.push(format!("Your remembered {name} couldn't be used ({e}); it's left as it was"));
                }
            } else {
                self.waiting.insert(name, raw);
            }
        }
        let keys: Map<String, Json> = v.get("keys").and_then(Json::as_object).cloned().unwrap_or_default();
        for (key, line) in keys {
            match (crate::input::key_named(&key), line.as_str()) {
                (Some(k), Some(l)) => {
                    self.binds.insert(crate::input::key_name(k), l.to_string());
                }
                _ => self.history.push(format!("A remembered key, \"{key}\", couldn't be used; it's left in the file")),
            }
        }
        Ok(())
    }

    pub fn command(&mut self, name: &str, help: &str, f: Command) {
        self.commands.insert(name.to_string(), (f, help.to_string()));
    }

    pub fn get(&self, name: &str) -> Option<&Value> {
        self.vars.get(name).map(|(v, _)| v)
    }

    pub fn number(&self, name: &str) -> Option<f32> {
        match self.get(name)? {
            Value::Number(n) => Some(*n),
            Value::Switch(b) => Some(*b as i32 as f32),
            Value::Text(_) => None,
        }
    }

    pub fn switch(&self, name: &str) -> bool {
        matches!(self.get(name), Some(Value::Switch(true))) || self.number(name).is_some_and(|n| n != 0.0)
    }

    pub fn text(&self, name: &str) -> Option<String> {
        self.get(name).map(|v| v.to_string())
    }

    /// Changes a setting from typed text without remembering it (the debug overlay's switches).
    pub fn change(&mut self, name: &str, raw: &str) -> Result<Value, String> {
        self.apply(name, raw)
    }

    /// Changes a setting from typed text, without remembering it.
    fn apply(&mut self, name: &str, raw: &str) -> Result<Value, String> {
        let Some((v, _)) = self.vars.get_mut(name) else { return Err(format!("there's no setting called {name} (type help)")) };
        *v = match v {
            Value::Number(_) => Value::Number(raw.parse::<f32>().ok().filter(|n| n.is_finite()).ok_or_else(|| format!("{name} needs a number, not \"{raw}\""))?),
            Value::Switch(_) => Value::Switch(match raw {
                "1" | "on" | "true" | "yes" => true,
                "0" | "off" | "false" | "no" => false,
                _ => return Err(format!("{name} is on or off (1 or 0), not \"{raw}\"")),
            }),
            Value::Text(_) => Value::Text(raw.to_string()),
        };
        Ok(v.clone())
    }

    /// Changes a setting from typed text (and remembers it, when the console remembers).
    pub fn set(&mut self, name: &str, raw: &str) -> Result<String, String> {
        let v = self.apply(name, raw)?;
        // Remembered while it differs from its default; taken out of the file when put back.
        let value = if self.defaults.get(name) == Some(&v) { Json::Null } else { Json::String(v.to_string()) };
        let saved = self.remember(&json!({ "settings": { name: value } }));
        Ok(format!("{name} = {v}{saved}"))
    }
}

/// Runs a typed line: `name` shows a setting, `name value` sets it, anything else is a command with its words.
pub fn run(w: &mut World, line: &str) -> String {
    let words: Vec<&str> = line.split_whitespace().collect();
    let Some(&first) = words.first() else { return String::new() };
    let Some(c) = w.resource_mut::<Console>() else { return "no console".into() };
    c.history.push(format!("> {line}"));
    let answer = if let Some(f) = c.commands.get(first).map(|(f, _)| *f) {
        f(w, &words[1..])
    } else {
        let c = w.resource_mut::<Console>().expect("checked above");
        match (c.get(first).cloned(), words.get(1)) {
            (Some(v), None) => format!("{first} = {v}"),
            (Some(_), Some(_)) => c.set(first, &words[1..].join(" ")).unwrap_or_else(|e| e),
            (None, _) => format!("\"{first}\" isn't a setting or a command (type help)"),
        }
    };
    if let Some(c) = w.resource_mut::<Console>() {
        if !answer.is_empty() {
            c.history.push(answer.clone());
        }
        let n = c.history.len();
        if n > 500 {
            c.history.drain(..n - 500);
        }
    }
    answer
}

/// Runs the lines bound to keys pressed this frame (the `key binds` system). Not while the console is open, so
/// typing in it doesn't fire them.
pub fn binds_system(w: &mut World) {
    let Some(c) = w.resource::<Console>() else { return };
    if c.open || c.binds.is_empty() {
        return;
    }
    let Some(input) = w.resource::<crate::Input>() else { return };
    let lines: Vec<String> = c.binds.iter().filter(|(k, _)| crate::input::key_named(k).is_some_and(|code| input.just_pressed(crate::Control::Key(code)))).map(|(_, l)| l.clone()).collect();
    for line in lines {
        run(w, &line);
    }
}

/// The console's window (Game::new adds it as an interface layer; ` opens and closes it).
pub fn layer(ui: &mut egui::Ui, w: &mut World) {
    let toggle = ui.input(|i| i.key_pressed(egui::Key::Backtick));
    let Some(c) = w.resource_mut::<Console>() else { return };
    if toggle {
        c.open = !c.open;
    }
    if !c.open {
        return;
    }
    let mut go = None;
    egui::Window::new("Console").default_size([640.0, 320.0]).show(ui.ctx(), |ui| {
        egui::ScrollArea::vertical().stick_to_bottom(true).max_height(240.0).show(ui, |ui| {
            for line in &c.history {
                ui.monospace(line);
            }
        });
        let r = ui.add(egui::TextEdit::singleline(&mut c.typing).desired_width(f32::INFINITY).font(egui::TextStyle::Monospace));
        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            go = Some(std::mem::take(&mut c.typing));
            r.request_focus();
        }
    });
    if let Some(line) = go {
        run(w, line.trim_matches('`'));
    }
}
