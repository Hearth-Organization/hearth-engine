//! The console: settings ("variables") and commands typed while the game runs (` opens it). A world resource.

use std::collections::BTreeMap;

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
    commands: BTreeMap<String, (Command, String)>,
    /// What was typed and answered, newest last.
    pub history: Vec<String>,
    pub open: bool,
    pub typing: String,
}

impl Default for Console {
    fn default() -> Console {
        let mut c = Console { vars: BTreeMap::new(), commands: BTreeMap::new(), history: Vec::new(), open: false, typing: String::new() };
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
        c.var("physics_view", Value::Switch(false), "draw every physics shape");
        c
    }
}

impl Console {
    /// Adds a setting (games read it with `number`, `switch` or `text`).
    pub fn var(&mut self, name: &str, default: Value, help: &str) {
        self.vars.entry(name.to_string()).or_insert((default, help.to_string()));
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

    pub fn set(&mut self, name: &str, raw: &str) -> Result<String, String> {
        let Some((v, _)) = self.vars.get_mut(name) else { return Err(format!("there's no setting called {name} (type help)")) };
        *v = match v {
            Value::Number(_) => Value::Number(raw.parse().map_err(|_| format!("{name} needs a number, not \"{raw}\""))?),
            Value::Switch(_) => Value::Switch(match raw {
                "1" | "on" | "true" | "yes" => true,
                "0" | "off" | "false" | "no" => false,
                _ => return Err(format!("{name} is on or off (1 or 0), not \"{raw}\"")),
            }),
            Value::Text(_) => Value::Text(raw.to_string()),
        };
        Ok(format!("{name} = {v}"))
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
