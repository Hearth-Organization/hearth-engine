//! Claude in the editor (HearthClaudePane): the conversation with Claude about this project, whether Claude is
//! connected (the bridge running, and Claude using it in the last 10 minutes), what Claude did lately, what Claude can
//! do here, and "Describe a change…". A message goes in `<project>/user/ClaudeBridge/chat/` and to Claude (Ask Claude:
//! the report in ~/O3DE/HearthEngine/claude-requests/, the message on the clipboard and claude.ai opened with it);
//! Claude answers by leaving a `{"from": "claude", "text", "chips"}` file there, and works the editor through the
//! bridge (bridge.rs: open levels, place and move things, Play, the console, pictures of the view).
//!
//! Also here: the editor's side of each bridge request (`Editor::bridge_op`).

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use glam::Vec3;
use hearth_render::Renderer;
use hearth_world::{Name, Transform};
use serde_json::{json, Value};

use crate::{bridge, look, Editor};

/// The line hearth-link reads a result from (the C++ editor's Python prints it the same way).
pub const MARK: &str = "HEARTH_LINK ";

/// One message of the conversation.
#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    pub from_owner: bool,
    pub text: String,
    pub chips: Vec<String>,
}

/// The conversation from the chat folder (oldest first, the last 30).
pub fn read_chat(folder: &Path) -> Vec<Message> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder.join("chat")).map(|d| d.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect()).unwrap_or_default();
    files.sort();
    let start = files.len().saturating_sub(30);
    files[start..]
        .iter()
        .filter_map(|p| serde_json::from_str::<Value>(&std::fs::read_to_string(p).ok()?).ok())
        .map(|v| Message {
            from_owner: v["from"].as_str() != Some("claude"),
            text: v["text"].as_str().unwrap_or("").to_string(),
            chips: v["chips"].as_array().map(|a| a.iter().filter_map(|c| c.as_str().map(str::to_string)).collect()).unwrap_or_default(),
        })
        .filter(|m| !m.text.is_empty())
        .collect()
}

fn age(path: &Path) -> Option<Duration> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok().and_then(|t| SystemTime::now().duration_since(t).ok())
}

/// "connected" (the bridge running and Claude used it in the last 10 minutes), "ready" (running), or not.
pub fn status(folder: &Path) -> (&'static str, egui::Color32) {
    let up = age(&folder.join("heartbeat.json")).is_some_and(|a| a < Duration::from_secs(15));
    let recent = age(&folder.join("activity.jsonl")).is_some_and(|a| a < Duration::from_secs(600));
    match (up, recent) {
        (true, true) => ("● connected", egui::Color32::from_rgb(0xA6, 0xDD, 0x97)),
        (true, false) => ("● ready", egui::Color32::from_rgb(0xF0, 0xD1, 0x7A)),
        _ => ("not connected", egui::Color32::from_rgb(0x8D, 0x85, 0x7B)),
    }
}

/// The last three things Claude did ("14:02  placed Door").
pub fn lately(folder: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(folder.join("activity.jsonl")).unwrap_or_default();
    text.lines()
        .rev()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .take(3)
        .map(|v| {
            let secs = v["time"].as_f64().unwrap_or(0.0) as i64;
            let local = secs - local_offset();
            format!("{:02}:{:02}  {}", (local / 3600).rem_euclid(24), (local / 60).rem_euclid(60), v["what"].as_str().unwrap_or(""))
        })
        .collect()
}

/// Seconds west of UTC ($TZ_OFFSET for tests; otherwise from `date`, 0 when unknown).
fn local_offset() -> i64 {
    if let Ok(v) = std::env::var("TZ_OFFSET") {
        return v.parse().unwrap_or(0);
    }
    std::process::Command::new("date").arg("+%z").output().ok().and_then(|o| String::from_utf8(o.stdout).ok()).and_then(|s| {
        let s = s.trim();
        let sign = if s.starts_with('-') { 1 } else { -1 };
        let n: i64 = s.trim_start_matches(['+', '-']).parse().ok()?;
        Some(sign * ((n / 100) * 3600 + (n % 100) * 60))
    }).unwrap_or(0)
}

/// Hands a problem or a change to Claude: the full report in ~/O3DE/HearthEngine/claude-requests/<time>.md, a short
/// message about it back (for the clipboard), and claude.ai opened with it filled in (the C++ editor's AskClaude).
pub fn ask_claude(title: &str, details: &str, project: &Path) -> Result<(PathBuf, String), String> {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("O3DE/HearthEngine");
    let requests = home.join("claude-requests");
    std::fs::create_dir_all(&requests).map_err(|e| format!("can't make {}: {e}", requests.display()))?;
    let stamp = chrono_stamp();
    let path = requests.join(format!("{stamp}.md"));
    let report = format!("# {title}\n\n- Time: {stamp}\n- Hearth Engine (Rust): {}\n- Project: {}\n\n```\n{details}\n```\n", hearth_game::VERSION, project.display());
    std::fs::write(&path, report).map_err(|e| format!("can't write {}: {e}", path.display()))?;
    let message = format!("{title}. The report is in {}. Please read it, do it, and leave a note in {} when it's done.", path.display(), home.join("claude-results").display());
    let url = format!("https://claude.ai/new?q={}", percent(&message));
    crate::open_link(&url).map_err(|e| format!("couldn't open claude.ai ({e}); the message is on the clipboard"))?;
    Ok((path, message))
}

fn chrono_stamp() -> String {
    let secs = bridge::now() as i64 - local_offset();
    let days = secs.div_euclid(86_400);
    let (y, m, d) = civil(days);
    let t = secs.rem_euclid(86_400);
    format!("{y:04}-{m:02}-{d:02}_{:02}-{:02}-{:02}", t / 3600, t / 60 % 60, t % 60)
}

/// Days since 1970 to a date (Howard Hinnant's).
fn civil(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + if m <= 2 { 1 } else { 0 }, m, d)
}

/// A web address's part, escaped.
pub fn percent(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// The Claude panel.
pub struct ClaudePane {
    pub text: String,
    pub said: Option<String>,
    shown: Vec<Message>,
    checked: std::time::Instant,
}

impl Default for ClaudePane {
    fn default() -> ClaudePane {
        ClaudePane { text: String::new(), said: None, shown: Vec::new(), checked: std::time::Instant::now() - Duration::from_secs(10) }
    }
}

impl ClaudePane {
    /// Writes the owner's message into the chat folder and hands it to Claude.
    pub fn send(&mut self, project: &Path) -> Result<String, String> {
        let text = self.text.trim().to_string();
        if text.is_empty() {
            return Err("Type what you'd like changed first".into());
        }
        let folder = bridge::folder_for(project);
        let chat = folder.join("chat");
        std::fs::create_dir_all(&chat).map_err(|e| e.to_string())?;
        let name = format!("{}-owner.json", chrono_stamp());
        std::fs::write(chat.join(name), json!({"from": "owner", "text": text, "time": bridge::now()}).to_string()).map_err(|e| e.to_string())?;
        self.text.clear();
        let how = format!("Reply by writing {{\"from\": \"claude\", \"text\": \"...\", \"chips\": [...]}} to {} (any new .json file). The editor's bridge is in {} (session.json: port and token; `hearth-link` uses it).", chat.display(), folder.display());
        let (_, message) = ask_claude(&format!("Change request from the Hearth Engine editor: {text}"), &how, project)?;
        Ok(message)
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, project: &Path) -> Option<String> {
        let folder = bridge::folder_for(project);
        if self.checked.elapsed() > Duration::from_secs(2) {
            self.checked = std::time::Instant::now();
            self.shown = read_chat(&folder);
        }
        let mut copy = None;
        ui.horizontal(|ui| {
            ui.heading("Claude");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (words, colour) = status(&folder);
                ui.label(egui::RichText::new(words).small().color(colour));
            });
        });
        egui::ScrollArea::vertical().max_height(ui.available_height() - 190.0).stick_to_bottom(true).show(ui, |ui| {
            if self.shown.is_empty() {
                ui.label(egui::RichText::new("Nothing yet. Describe a change below and Claude takes it from there.").color(look::DIM));
            }
            for m in &self.shown {
                let (fill, ink) = if m.from_owner { (look::EMBER, egui::Color32::from_rgb(0x1A, 0x0F, 0x08)) } else { (egui::Color32::from_white_alpha(13), egui::Color32::from_rgb(0xEC, 0xE6, 0xDE)) };
                ui.with_layout(egui::Layout::top_down(if m.from_owner { egui::Align::Max } else { egui::Align::Min }), |ui| {
                    egui::Frame::new().fill(fill).corner_radius(egui::CornerRadius::same(12)).inner_margin(egui::Margin::symmetric(12, 9)).show(ui, |ui| {
                        ui.set_max_width(ui.available_width() * 0.85);
                        ui.label(egui::RichText::new(&m.text).color(ink));
                    });
                    if !m.chips.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            for c in &m.chips {
                                look::chip(ui, c, look::SOFT);
                            }
                        });
                    }
                });
                ui.add_space(6.0);
            }
        });
        let lately = lately(&folder);
        if !lately.is_empty() {
            ui.label(egui::RichText::new(format!("Lately: {}", lately.join("  ·  "))).small().color(look::DIM));
        }
        let up = status(&folder).0 != "not connected";
        egui::Frame::new().fill(egui::Color32::from_white_alpha(8)).corner_radius(egui::CornerRadius::same(12)).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
            ui.label(egui::RichText::new("Claude can").color(look::DIM));
            ui.add_enabled_ui(up, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for a in ["Edit scene", "Run and drive the game", "Screenshots", "Rebuild", "Restart editor", "Read crash reports"] {
                        look::chip(ui, a, look::EMBER);
                    }
                });
            })
            .response
            .on_disabled_hover_text("The editor's link for Claude isn't running (see Settings › Claude)");
            if ui
                .small_button("Copy the set-up for any AI app (MCP)")
                .on_hover_text("hearth-mcp: Claude Desktop, Claude Code or any app that speaks MCP can drive this editor and the engine helper, with this game's token and Settings › Claude's switches")
                .clicked()
            {
                copy = Some(mcp_setup(&crate::hub::project_of(project).unwrap_or_else(|| project.to_path_buf())));
                self.said = Some("The MCP set-up is on the clipboard: paste it into your AI app's MCP servers".into());
            }
        });
        let r = ui.add(egui::TextEdit::singleline(&mut self.text).hint_text("Describe a change…").desired_width(f32::INFINITY).min_size(egui::vec2(0.0, 40.0)));
        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            match self.send(project) {
                Ok(m) => {
                    self.said = Some("Sent to Claude (claude.ai opened; the message is on the clipboard too)".into());
                    self.shown = read_chat(&folder);
                    copy = Some(m);
                }
                Err(e) => self.said = Some(e),
            }
        }
        if let Some(s) = &self.said {
            ui.label(egui::RichText::new(s).small().color(look::DIM));
        }
        copy
    }
}

/// What an AI app needs to drive this game's engine over MCP (its MCP servers entry for `hearth-mcp`).
pub fn mcp_setup(project: &Path) -> String {
    let v = json!({ "mcpServers": { "hearth-engine": { "command": "hearth-mcp", "args": ["--project", project.display().to_string()] } } });
    serde_json::to_string_pretty(&v).unwrap_or_default()
}

fn info(ed: &Editor, e: hearth_world::Entity) -> Value {
    let name = ed.game.world.get::<Name>(e).map(|n| n.0.clone()).unwrap_or_default();
    let p = ed.game.world.get::<Transform>(e).map(|t| t.translation);
    json!({"id": format!("{e:?}"), "name": name, "position": p.map(|p| [p.x as f64, p.y as f64, p.z as f64])})
}

fn named(ed: &Editor, name: &str) -> Vec<hearth_world::Entity> {
    ed.game.world.query::<Name>().filter(|(_, n)| n.0 == name).map(|(e, _)| e).collect()
}

fn ok(v: Value) -> Value {
    json!({"ok": true, "output": format!("{MARK}{v}")})
}

fn no(why: impl Into<String>) -> Value {
    json!({"ok": false, "error": why.into()})
}

/// A level file by name ("Level0"): the project's level files whose name (without .json/.level) matches.
pub fn find_level(folder: &Path, name: &str) -> Option<PathBuf> {
    let direct = Path::new(name);
    if direct.is_absolute() && direct.is_file() {
        return Some(direct.to_path_buf());
    }
    let mut stack = vec![folder.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).ok()?.flatten() {
            let p = e.path();
            let n = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if p.is_dir() {
                if !n.starts_with('.') && !matches!(n.as_str(), "user" | "Cache" | "target" | "build") {
                    stack.push(p);
                }
            } else if matches!(p.extension().and_then(|x| x.to_str()), Some("json" | "level")) && p.file_stem().is_some_and(|s| s == name) && n != "project.json" {
                return Some(p);
            }
        }
    }
    None
}

impl Editor {
    /// Does one bridge request in the editor (bridge.rs hands it here from the frame).
    pub fn bridge_op(&mut self, req: &Value, renderer: &mut Renderer) -> Value {
        let op = req["op"].as_str().unwrap_or("");
        let name = req["name"].as_str().unwrap_or("").to_string();
        let at = || Vec3::new(req["x"].as_f64().unwrap_or(0.0) as f32, req["y"].as_f64().unwrap_or(0.0) as f32, req["z"].as_f64().unwrap_or(0.0) as f32);
        let reply = match op {
            "level" => ok(json!({"name": self.path.as_ref().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(), "playing": self.is_playing()})),
            "open_level" => match find_level(&self.folder, &name) {
                Some(p) => match self.open(&p, renderer) {
                    Ok(()) => ok(json!({"name": name})),
                    Err(e) => no(e),
                },
                None => no(format!("there's no level called {name} in this project")),
            },
            "save_level" => match self.path.clone() {
                Some(p) => self.save(&p).map(|_| ok(json!(true))).unwrap_or_else(no),
                None => no("this level hasn't been saved yet: it needs a name first (File › Save as)"),
            },
            "play" => {
                if !self.is_playing() {
                    self.play();
                }
                ok(json!(true))
            }
            "stop" => {
                if self.is_playing() {
                    self.stop(renderer);
                }
                ok(json!(true))
            }
            "open_tool" => {
                let key: String = name.chars().filter(|c| c.is_alphanumeric()).collect();
                match crate::keys::command_named(&key) {
                    Some(c) if self.can(c) => {
                        self.run(c, renderer);
                        ok(json!(true))
                    }
                    Some(c) => no(self.why_not(c).unwrap_or("it can't be opened right now").to_string()),
                    None => no(format!("the editor has no tool called {name}")),
                }
            }
            // While playing: what's changed in this thing stays when Play stops
            "keep" => match (self.playing.is_some(), named(self, &name).first().copied()) {
                (false, _) => no("keep is for things changed while playing (press Play first)"),
                (true, None) => no(format!("there's nothing called {name}")),
                (true, Some(e)) => {
                    self.keep_after_play.insert(e.index as u64);
                    ok(json!(true))
                }
            },
            // Live parts: Claude writes a part's Rust code (it builds on its own and takes over while playing), then
            // asks `parts` how its build went and what it said.
            "parts" => {
                let folder = self.folder.clone();
                hearth_game::parts::ensure(&mut self.game.world, &folder);
                match self.game.world.resource_mut::<hearth_game::parts::LiveParts>() {
                    Some(lp) => ok(lp.report()),
                    None => no("live parts aren't ready"),
                }
            }
            "part_write" => {
                let folder = self.folder.clone();
                hearth_game::parts::ensure(&mut self.game.world, &folder);
                let code = req["code"].as_str().unwrap_or("");
                match self.game.world.resource_mut::<hearth_game::parts::LiveParts>() {
                    _ if code.trim().is_empty() => no("part_write needs the part's code (all of src/lib.rs) in \"code\""),
                    Some(lp) => lp.write(&name, code).map(|_| ok(json!({"name": name, "status": "building", "file": lp.code_file(&name)}))).unwrap_or_else(no),
                    None => no("live parts aren't ready"),
                }
            }
            // Let Claude drive: hold controls (actions, keys, "mouse left", "pad south") for some seconds, and look.
            "drive" => {
                let held: Vec<String> = req["hold"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
                let seconds = req["seconds"].as_f64().unwrap_or(0.5) as f32;
                if !self.claude_drives {
                    no("Let Claude drive is off (Play menu › Let Claude drive): the person turns it on")
                } else if !self.is_playing() {
                    no("drive is for while playing (press Play first)")
                } else {
                    let input = self.game.input_mut();
                    let unknown: Vec<&String> = held.iter().filter(|n| hearth_game::input::control_named(input, n).is_none()).collect();
                    if !unknown.is_empty() {
                        no(format!("the game has no action or key called {}", unknown.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")))
                    } else {
                        for n in &held {
                            if let Some(c) = hearth_game::input::control_named(input, n) {
                                self.driven.hold(c, seconds);
                            }
                        }
                        if let Some(look) = req["look"].as_array() {
                            let (dx, dy) = (look.first().and_then(|v| v.as_f64()).unwrap_or(0.0) as f32, look.get(1).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32);
                            self.game.input_mut().mouse_motion(dx, dy);
                        }
                        ok(json!({"holding": self.driven.holding().iter().map(|(c, s)| format!("{c:?} {s:.1} s")).collect::<Vec<_>>()}))
                    }
                }
            }
            "selection" => ok(json!(self.selected.map(|e| vec![info(self, e)]).unwrap_or_default())),
            "find" => ok(json!(named(self, &name).into_iter().map(|e| info(self, e)).collect::<Vec<_>>())),
            "select" => {
                let found = named(self, &name);
                self.selected = found.first().copied();
                ok(json!(found.len()))
            }
            "place" => {
                if name.trim().is_empty() {
                    no("a new thing needs a name")
                } else {
                    let e = self.add_empty(renderer);
                    self.rename(e, &name);
                    if let Some(t) = self.game.world.get_mut::<Transform>(e) {
                        t.translation = at();
                    }
                    self.changed();
                    ok(info(self, e))
                }
            }
            "move" => {
                let found = named(self, &name);
                for &e in &found {
                    if let Some(t) = self.game.world.get_mut::<Transform>(e) {
                        t.translation = at();
                    }
                }
                if !found.is_empty() {
                    self.changed();
                }
                ok(json!(found.len()))
            }
            "console" => {
                let line = req["command"].as_str().unwrap_or("");
                json!({"ok": true, "output": hearth_game::console::run(&mut self.game.world, line)})
            }
            "screenshot" => {
                let path = PathBuf::from(req["path"].as_str().unwrap_or(""));
                if path.extension().is_none_or(|x| x != "png") {
                    no("give a full path ending .png")
                } else {
                    match renderer.render(&self.scene).and_then(|img| hearth_render::save_png(&path, &img, renderer.width, renderer.height)) {
                        Ok(()) => json!({"ok": true, "output": path.display().to_string()}),
                        Err(e) => no(e),
                    }
                }
            }
            "" => no("no op in the request"),
            other => no(format!("the Rust editor doesn't do {other} (it does level, open_level, save_level, play, stop, open_tool, selection, find, select, place, move, console, screenshot)")),
        };
        if reply["ok"] == true {
            let what = match op {
                "place" | "move" | "select" | "find" | "open_level" | "open_tool" | "keep" | "part_write" => format!("{op} {name}"),
                o => o.replace('_', " "),
            };
            if let Some(b) = &self.bridge {
                bridge::activity(&b.folder, &what);
            }
        }
        reply
    }
}

impl Editor {
    /// "Let Claude fix it": the problem goes to Claude (ask_claude), the message on the clipboard, a note of it.
    pub fn let_claude_fix(&mut self, ctx: &egui::Context, title: &str, details: &str) {
        match ask_claude(title, details, &self.folder.clone()) {
            Ok((path, message)) => {
                ctx.copy_text(message);
                self.note(format!("Sent to Claude: {title} (claude.ai opened; the report is {})", path.display()));
            }
            Err(e) => self.note(format!("Couldn't hand it to Claude: {e}")),
        }
    }

    /// The Claude panel as its own window (View › Claude). While the editor's right-hand panel is drawn it holds the
    /// Claude panel under the Inspector, as approved, and this draws nothing.
    pub(crate) fn claude_box(&mut self, ui: &mut egui::Ui) {
        if self.claude_docked {
            return;
        }
        let Some(mut pane) = self.claude.take() else { return };
        let mut open = true;
        let folder = self.folder.clone();
        let mut copy = None;
        if crate::tabs::shown(ui.ctx(), "Claude") {
            crate::tabs::place(ui.ctx(), egui::Window::new("Claude").open(&mut open).default_size([420.0, 640.0]).anchor(egui::Align2::RIGHT_TOP, [-12.0, 48.0]).fade_in(false), "Claude").show(ui.ctx(), |ui| {
                copy = pane.ui(ui, &folder);
            });
        }
        if let Some(m) = copy {
            ui.ctx().copy_text(m);
        }
        if open {
            self.claude = Some(pane);
        }
    }

    /// The bridge for this project: started when the project opens (and again if it changes), its heartbeat, and
    /// the requests that came in, done here in the frame.
    pub(crate) fn bridge_frame(&mut self, renderer: &mut Renderer) {
        if self.bridge_for.as_deref() != Some(self.folder.as_path()) {
            self.bridge_for = Some(self.folder.clone());
            self.bridge = None;
            match bridge::Bridge::start(&self.folder) {
                Ok(b) => self.bridge = Some(b),
                Err(e) => self.note(format!("Claude's link to the editor didn't start ({e}); everything else works")),
            }
        }
        let Some(b) = self.bridge.as_mut() else { return };
        b.beat();
        let waiting = b.take();
        for (req, back) in waiting {
            let reply = self.bridge_op(&req, renderer);
            let _ = back.send(reply);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mcp_set_up_names_hearth_mcp_and_this_game() {
        let v: Value = serde_json::from_str(&mcp_setup(Path::new("/home/me/Projects/Noclip"))).unwrap();
        assert_eq!(v["mcpServers"]["hearth-engine"]["command"], "hearth-mcp");
        assert_eq!(v["mcpServers"]["hearth-engine"]["args"], json!(["--project", "/home/me/Projects/Noclip"]));
    }

    #[test]
    fn the_chat_reads_both_sides_in_order() {
        let dir = std::env::temp_dir().join(format!("hearth-claude-chat-{}", std::process::id()));
        let chat = dir.join("chat");
        std::fs::create_dir_all(&chat).unwrap();
        std::fs::write(chat.join("20261205-010000-000-owner.json"), r#"{"from":"owner","text":"Make the hallway darker"}"#).unwrap();
        std::fs::write(chat.join("20261205-010100-000-claude.json"), r#"{"from":"claude","text":"Dimmed the four lamps to 40%","chips":["Edit scene","Screenshots"]}"#).unwrap();
        std::fs::write(chat.join("broken.json"), "{not json").unwrap();
        let m = read_chat(&dir);
        assert_eq!(m.len(), 2, "the broken file is skipped");
        assert!(m[0].from_owner && !m[1].from_owner);
        assert_eq!(m[1].chips, ["Edit scene", "Screenshots"]);
        assert_eq!(status(&dir).0, "not connected");
        std::fs::write(dir.join("heartbeat.json"), "{}").unwrap();
        assert_eq!(status(&dir).0, "● ready");
        bridge::activity(&dir, "placed Door");
        assert_eq!(status(&dir).0, "● connected");
        assert!(lately(&dir)[0].ends_with("placed Door"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn addresses_and_dates_are_written_right() {
        assert_eq!(percent("Fix it: a/b?"), "Fix%20it%3A%20a%2Fb%3F");
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(20_792), (2026, 12, 5));
    }

    #[test]
    fn levels_are_found_by_name() {
        let dir = std::env::temp_dir().join(format!("hearth-claude-levels-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Levels/Hallway")).unwrap();
        std::fs::write(dir.join("project.json"), "{}").unwrap();
        std::fs::write(dir.join("Levels/Hallway/Hallway.json"), "{}").unwrap();
        assert_eq!(find_level(&dir, "Hallway"), Some(dir.join("Levels/Hallway/Hallway.json")));
        assert_eq!(find_level(&dir, "project"), None, "the project file isn't a level");
        assert_eq!(find_level(&dir, "Nowhere"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
