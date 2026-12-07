//! Script Canvas (visual scripting with node graphs): boxes joined by wires instead of stacks. Each "When" box
//! starts a line of boxes; a box's wire says what happens next; an "If" box has a wire for yes and one for no, a
//! "Repeat" box one for each time round and one for after. A graph becomes script blocks (and so Hearth Script)
//! by following its wires, and is saved as `name.graph.json` beside the `.hs` the game runs. Mistakes (a wire going
//! round in a circle, a box nothing leads to) are said in plain words.

use serde::{Deserialize, Serialize};

use crate::blocks::{Block, Blocks, Stack};
use crate::look;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "node")]
pub enum NodeKind {
    /// Where a line starts: the game's event and what it hands over ("touched", "other"); only when what it hands
    /// over is `only` ("Player"), when that's set; `on` is the thing the script goes on (the trigger).
    When {
        event: String,
        with: String,
        #[serde(default)]
        only: String,
        #[serde(default)]
        on: String,
    },
    Say { what: String },
    Set { name: String, to: String },
    Change { name: String, by: String },
    /// Two ways on: `next` when the test is true, `otherwise` when it isn't.
    If { test: String },
    /// `next` each time round, `otherwise` after.
    Repeat { times: String },
    /// Anything the game offers: push("Crate", 0, 5, 0), unlock("Gym door").
    Do { action: String, args: String },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub id: u32,
    pub kind: NodeKind,
    /// Where it sits on the canvas.
    pub at: [f32; 2],
    /// The box this one leads to (for If: when yes; for Repeat: each time round).
    pub next: Option<u32>,
    /// If: when no. Repeat: after.
    pub otherwise: Option<u32>,
    /// Its name on the canvas ("Has the keycard?"); empty: what it does.
    #[serde(default)]
    pub title: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Graph {
    pub nodes: Vec<Node>,
}

impl Graph {
    pub fn add(&mut self, kind: NodeKind, at: [f32; 2]) -> u32 {
        let id = self.nodes.iter().map(|n| n.id + 1).max().unwrap_or(1);
        self.nodes.push(Node { id, kind, at, next: None, otherwise: None, title: String::new() });
        id
    }

    pub fn node(&self, id: u32) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }

    pub fn node_mut(&mut self, id: u32) -> Option<&mut Node> {
        self.nodes.iter_mut().find(|n| n.id == id)
    }

    /// Joins `from` to `to` (on its second way out when `second`). A When box can't be led into.
    pub fn wire(&mut self, from: u32, to: u32, second: bool) -> Result<(), String> {
        if matches!(self.node(to).map(|n| &n.kind), Some(NodeKind::When { .. })) {
            return Err("a When box starts a line; nothing leads into it".into());
        }
        if from == to {
            return Err("a box can't lead to itself".into());
        }
        let n = self.node_mut(from).ok_or("there's no such box")?;
        if second {
            n.otherwise = Some(to);
        } else {
            n.next = Some(to);
        }
        Ok(())
    }

    /// Takes a box away, and every wire to it.
    pub fn remove(&mut self, id: u32) {
        self.nodes.retain(|n| n.id != id);
        for n in &mut self.nodes {
            if n.next == Some(id) {
                n.next = None;
            }
            if n.otherwise == Some(id) {
                n.otherwise = None;
            }
        }
    }

    /// The blocks along a line of wires from `start`; `before` is the boxes already on the way here (a wire back to
    /// one of them is a circle).
    fn line(&self, start: Option<u32>, before: &[u32], seen: &mut Vec<u32>, problems: &mut Vec<String>, trace: bool) -> Vec<Block> {
        let mut out = Vec::new();
        let mut path = before.to_vec();
        let mut at = start;
        while let Some(id) = at {
            if path.contains(&id) {
                problems.push(format!("the wires go round in a circle back to box {id}; the circle is cut there"));
                break;
            }
            let Some(n) = self.node(id) else { break };
            path.push(id);
            if !seen.contains(&id) {
                seen.push(id);
            }
            // The Script Canvas lights up the block that just ran.
            if trace {
                out.push(Block::Do { action: "ran".into(), args: id.to_string() });
            }
            match &n.kind {
                NodeKind::When { .. } => {
                    problems.push(format!("box {id} is a When in the middle of a line"));
                    at = None;
                }
                NodeKind::Say { what } => {
                    out.push(Block::Say { what: what.clone() });
                    at = n.next;
                }
                NodeKind::Set { name, to } => {
                    out.push(Block::Set { name: name.clone(), to: to.clone() });
                    at = n.next;
                }
                NodeKind::Change { name, by } => {
                    out.push(Block::Change { name: name.clone(), by: by.clone() });
                    at = n.next;
                }
                NodeKind::Do { action, args } => {
                    out.push(Block::Do { action: action.clone(), args: args.clone() });
                    at = n.next;
                }
                NodeKind::If { test } => {
                    let then = self.line(n.next, &path, seen, problems, trace);
                    let otherwise = self.line(n.otherwise, &path, seen, problems, trace);
                    out.push(Block::If { test: test.clone(), then, otherwise });
                    // Both ways end the line (what follows is on each way's own wires).
                    at = None;
                }
                NodeKind::Repeat { times } => {
                    let body = self.line(n.next, &path, seen, problems, trace);
                    out.push(Block::Repeat { times: times.clone(), body });
                    at = n.otherwise;
                }
            }
        }
        out
    }

    /// The graph as script blocks (one stack for each When, in order down the canvas), and what's wrong with it.
    pub fn blocks(&self) -> (Blocks, Vec<String>) {
        self.blocks_traced(false)
    }

    /// The same, with `ran(id)` before each block when `trace` (the game tells the Script Canvas what ran).
    pub fn blocks_traced(&self, trace: bool) -> (Blocks, Vec<String>) {
        let mut problems = Vec::new();
        let mut seen = Vec::new();
        let mut whens: Vec<&Node> = self.nodes.iter().filter(|n| matches!(n.kind, NodeKind::When { .. })).collect();
        whens.sort_by(|a, b| a.at[1].total_cmp(&b.at[1]).then(a.id.cmp(&b.id)));
        let mut stacks = Vec::new();
        for w in whens {
            let NodeKind::When { event, with, only, .. } = &w.kind else { continue };
            seen.push(w.id);
            let mut blocks = self.line(w.next, &[w.id], &mut seen, &mut problems, trace);
            if trace {
                blocks.insert(0, Block::Do { action: "ran".into(), args: w.id.to_string() });
            }
            // Only for one of them ("the player"): the line runs when it's them.
            if !only.is_empty() && !with.is_empty() {
                blocks = vec![Block::If { test: format!("{with} == \"{only}\""), then: blocks, otherwise: Vec::new() }];
            }
            stacks.push(Stack { when: event.clone(), with: with.clone(), blocks });
        }
        let mut lost: Vec<u32> = self.nodes.iter().map(|n| n.id).filter(|id| !seen.contains(id)).collect();
        lost.sort();
        if !lost.is_empty() {
            let list = lost.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(", ");
            problems.push(if lost.len() == 1 { format!("nothing leads to box {list}: it never runs") } else { format!("nothing leads to boxes {list}: they never run") });
        }
        problems.dedup();
        (Blocks { stacks }, problems)
    }

    /// The graph as Hearth Script.
    pub fn script(&self) -> String {
        self.blocks().0.script()
    }

    /// The graph as Hearth Script for the game, telling which block ran (`ran`, a game function).
    pub fn script_traced(&self) -> String {
        self.blocks_traced(true).0.script()
    }
}



/// A block in the Blocks list: its kind ("When", "Do", "Check"), name, and the box it makes (with its title).
pub struct Template {
    pub group: &'static str,
    pub name: &'static str,
    pub title: &'static str,
    pub kind: fn() -> NodeKind,
}

/// The Blocks list (as approved: When, then Do), and the rest found by searching.
pub fn templates() -> Vec<Template> {
    vec![
        Template { group: "When", name: "Player enters an area", title: "When the player enters", kind: || NodeKind::When { event: "touched".into(), with: "who".into(), only: "Player".into(), on: String::new() } },
        Template { group: "When", name: "A light dies", title: "When a light dies", kind: || NodeKind::When { event: "light_died".into(), with: "light".into(), only: String::new(), on: String::new() } },
        Template { group: "When", name: "An entity sees the player", title: "When something sees the player", kind: || NodeKind::When { event: "sees_player".into(), with: "who".into(), only: String::new(), on: String::new() } },
        Template { group: "Do", name: "Play a sound or line", title: "Play a sound", kind: || NodeKind::Do { action: "play".into(), args: "\"door_heavy_open\"".into() } },
        Template { group: "Do", name: "Open, close, move", title: "Open the door", kind: || NodeKind::Do { action: "open".into(), args: "\"Exit door\", \"door_heavy_open\", 1.5".into() } },
        Template { group: "Do", name: "Send to another level", title: "Send to another level", kind: || NodeKind::Do { action: "go_to".into(), args: "\"Level 1\"".into() } },
        Template { group: "Do", name: "Shift the rooms", title: "Shift the rooms", kind: || NodeKind::Do { action: "shift_rooms".into(), args: String::new() } },
        // Found by searching.
        Template { group: "Check", name: "Has an item?", title: "Has the keycard?", kind: || NodeKind::If { test: "has(\"Level 2 keycard\")".into() } },
        Template { group: "Check", name: "If (any test)", title: "", kind: || NodeKind::If { test: "found > 2".into() } },
        Template { group: "Do", name: "Say a line", title: "Say a line", kind: || NodeKind::Say { what: "Reyes: Locked. There has to be a card somewhere.".into() } },
        Template { group: "Do", name: "Close the door", title: "Close the door", kind: || NodeKind::Do { action: "close".into(), args: "\"Exit door\", \"door_heavy_close\", 1.5".into() } },
        Template { group: "Do", name: "Move something", title: "Move it", kind: || NodeKind::Do { action: "move_by".into(), args: "\"Crate\", 0, 0, 1".into() } },
        Template { group: "Do", name: "Give an item", title: "Give the keycard", kind: || NodeKind::Do { action: "give".into(), args: "\"Level 2 keycard\"".into() } },
        Template { group: "Do", name: "Repeat", title: "", kind: || NodeKind::Repeat { times: "3".into() } },
        Template { group: "Do", name: "Set a name", title: "", kind: || NodeKind::Set { name: "found".into(), to: "0".into() } },
        Template { group: "Do", name: "Change a name", title: "", kind: || NodeKind::Change { name: "found".into(), by: "1".into() } },
        Template { group: "Do", name: "Anything the game does", title: "", kind: || NodeKind::Do { action: "push".into(), args: "\"Crate\", 0, 5, 0".into() } },
        Template { group: "When", name: "When the level starts", title: "When the level starts", kind: || NodeKind::When { event: "start".into(), with: String::new(), only: String::new(), on: String::new() } },
    ]
}

/// A box's name on the canvas: its title, or what it does.
pub fn title_of(n: &Node) -> String {
    if !n.title.is_empty() {
        return n.title.clone();
    }
    match &n.kind {
        NodeKind::When { event, .. } => format!("When {}", event.replace('_', " ")),
        NodeKind::Say { .. } => "Say".into(),
        NodeKind::Set { .. } => "Set".into(),
        NodeKind::Change { .. } => "Change".into(),
        NodeKind::If { test } => format!("{test}?"),
        NodeKind::Repeat { times } => format!("Repeat {times} times"),
        NodeKind::Do { action, .. } => action.replace('_', " "),
    }
}

/// What a box shows under its name, wrapped to its width (about 31 letters a row); true for the Who row.
pub fn rows_of(n: &Node) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    for l in lines_of(n) {
        let who = l.starts_with("Who:");
        let mut row = String::new();
        for word in l.split(' ') {
            if !row.is_empty() && row.chars().count() + 1 + word.chars().count() > 31 {
                out.push((std::mem::take(&mut row), who));
            }
            if !row.is_empty() {
                row.push(' ');
            }
            row.push_str(word);
        }
        out.push((row, who));
    }
    out
}

/// What a box shows under its name, in words: "Trigger: ExitDoorZone", "Play: door_heavy_open · 1.5 s".
pub fn lines_of(n: &Node) -> Vec<String> {
    let unquote = |s: &str| s.trim().trim_matches('"').to_string();
    let parts = |a: &str| a.split(',').map(unquote).collect::<Vec<_>>();
    match &n.kind {
        NodeKind::When { on, only, with, .. } => {
            let mut v = vec![format!("Trigger: {}", if on.is_empty() { "not on anything yet" } else { on })];
            if !only.is_empty() {
                v.push(format!("Who: {}", only.to_lowercase()));
            } else if !with.is_empty() {
                v.push(format!("Hands over: {with}"));
            }
            v
        }
        NodeKind::Say { what } => vec![match what.split_once(": ") {
            Some((who, words)) => format!("{who}: \"{words}\""),
            None => format!("\"{what}\""),
        }],
        NodeKind::Set { name, to } => vec![format!("{name} = {to}")],
        NodeKind::Change { name, by } => vec![format!("{name} + {by}")],
        NodeKind::If { test } => match test.strip_prefix("has(").and_then(|t| t.strip_suffix(')')) {
            Some(item) => vec![format!("Item: {}", unquote(item))],
            None => vec![test.clone()],
        },
        NodeKind::Repeat { times } => vec![format!("{times} times, then on")],
        NodeKind::Do { action, args } => {
            let p = parts(args);
            match action.as_str() {
                "open" | "close" => vec![format!("Play: {} · {} s", p.get(1).cloned().unwrap_or_default(), p.get(2).cloned().unwrap_or_else(|| "1.5".into()))],
                "play" => vec![format!("Play: {}", p.first().cloned().unwrap_or_default())],
                "go_to" => vec![format!("To: {}", p.first().cloned().unwrap_or_default())],
                "shift_rooms" => vec!["The generated rooms rearrange".into()],
                "give" | "take" => vec![format!("Item: {}", p.first().cloned().unwrap_or_default())],
                _ => vec![format!("{action}({args})")],
            }
        }
    }
}

/// The Script Canvas window's own state.
pub struct GraphPane {
    pub file: String,
    pub graph: Graph,
    saved: Graph,
    /// A box whose way out is being wired (and whether it's its second way).
    wiring: Option<(u32, bool)>,
    pub picked: Option<u32>,
    pub notes: Vec<String>,
    pub search: String,
    /// Where the canvas is looked at from (dragging the empty canvas moves it).
    pub pan: egui::Vec2,
    changed_at: Option<std::time::Instant>,
}

/// What the Script Canvas asks the editor for after drawing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Asked {
    pub close: bool,
    /// "Describe it, Claude builds it": the Claude panel opens with the ask begun.
    pub describe: bool,
    /// Saved: put the script on these things (the When boxes' triggers).
    pub attach: Vec<(String, String)>,
}

impl GraphPane {
    pub fn new(folder: &std::path::Path) -> GraphPane {
        let file = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()).find(|p| p.to_string_lossy().ends_with(".graph.json")).and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_else(|| "exit-door.graph.json".into());
        let mut p = GraphPane { file, graph: Graph::default(), saved: Graph::default(), wiring: None, picked: None, notes: Vec::new(), search: String::new(), pan: egui::Vec2::ZERO, changed_at: None };
        p.open(folder);
        p
    }

    fn open(&mut self, folder: &std::path::Path) {
        let path = folder.join(&self.file);
        if let Ok(text) = std::fs::read_to_string(&path) {
            match serde_json::from_str::<Graph>(&text) {
                Ok(g) => {
                    self.saved = g.clone();
                    self.graph = g;
                }
                Err(e) => self.notes.push(format!("can't open {}: {e} (it's left as it is)", path.display())),
            }
        }
    }

    /// The script file the graph makes (`name.hs`).
    pub fn script_file(&self) -> String {
        self.file.trim_end_matches(".graph.json").to_string() + ".hs"
    }

    /// Saves the graph and the script it makes (`name.graph.json` and `name.hs`, which tells the Script Canvas which
    /// block ran).
    pub fn save(&mut self, folder: &std::path::Path) -> Result<(), String> {
        let path = folder.join(&self.file);
        hearth_save::write_atomic(&path, serde_json::to_string_pretty(&self.graph).map_err(|e| e.to_string())?.as_bytes())?;
        let hs = folder.join(self.script_file());
        hearth_save::write_atomic(&hs, self.graph.script_traced().as_bytes())?;
        self.saved = self.graph.clone();
        Ok(())
    }

    /// Adds a block from the Blocks list, beside the chosen one (wired after it) or at the left.
    pub fn add_template(&mut self, t: &Template) -> u32 {
        let after = self.picked.and_then(|p| self.graph.node(p).cloned());
        // As approved: a check sits below its When; a check's Yes goes up and right, its No down and right.
        let at = match &after {
            Some(n) => match (&n.kind, n.next.is_some()) {
                (NodeKind::When { .. }, _) if matches!((t.kind)(), NodeKind::If { .. }) => [n.at[0] + 348.0, n.at[1] + 120.0],
                (NodeKind::If { .. } | NodeKind::Repeat { .. }, false) => [n.at[0] + 350.0, n.at[1] - 100.0],
                (NodeKind::If { .. } | NodeKind::Repeat { .. }, true) => [n.at[0] + 350.0, n.at[1] + 140.0],
                (_, has_next) => [n.at[0] + 340.0, n.at[1] + if has_next { 140.0 } else { 0.0 }],
            },
            None => [40.0 - self.pan.x, 80.0 + self.graph.nodes.len() as f32 * 30.0 % 400.0 - self.pan.y],
        };
        let id = self.graph.add((t.kind)(), at);
        if let Some(n) = self.graph.node_mut(id) {
            n.title = t.title.to_string();
        }
        if let Some(a) = after.filter(|a| a.next.is_none() && !matches!((t.kind)(), NodeKind::When { .. })) {
            let _ = self.graph.wire(a.id, id, false);
        }
        self.picked = Some(id);
        id
    }

    /// The window (as approved): the canvas of blocks and wires, the Blocks list, Add a block, Describe it (greyed
    /// until Claude is in the editor). `ran`: the block the game just ran (while playing).
    pub fn ui(&mut self, ui: &mut egui::Ui, folder: &std::path::Path, level: &str, ran: Option<u32>, playing: bool) -> Asked {
        let mut asked = Asked::default();
        let mut add: Option<usize> = None;
        let list = templates();
        // The top: the canvas's name and level; Add a block; Describe it.
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::hover());
            ui.painter().rect_filled(r, egui::CornerRadius::same(9), look::EMBER);
            let c = r.center();
            let st = egui::Stroke::new(1.8, look::ON_EMBER);
            ui.painter().line_segment([c + egui::vec2(-6.0, -6.0), c + egui::vec2(-1.0, -6.0)], st);
            ui.painter().line_segment([c + egui::vec2(-1.0, -6.0), c + egui::vec2(-1.0, 6.0)], st);
            ui.painter().line_segment([c + egui::vec2(-1.0, 6.0), c + egui::vec2(6.0, 6.0)], st);
            ui.vertical(|ui| {
                ui.label(egui::RichText::new("Script Canvas").strong().color(look::TEXT));
                let name = self.file.trim_end_matches(".graph.json").replace(['-', '_'], " ");
                let sub = ui.add(egui::Label::new(egui::RichText::new(format!("{} · {level}{}", capital(&name), if self.graph != self.saved { " · saving…" } else { "" })).small().color(look::DIM)).sense(egui::Sense::click())).on_hover_text("Another canvas, or a new one");
                egui::Popup::menu(&sub).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                    let files: Vec<String> = std::fs::read_dir(folder).into_iter().flatten().flatten().filter_map(|e| e.file_name().to_str().map(str::to_string)).filter(|n| n.ends_with(".graph.json")).collect();
                    for f in files {
                        if ui.selectable_label(f == self.file, f.trim_end_matches(".graph.json")).clicked() {
                            self.file = f;
                            self.graph = Graph::default();
                            self.saved = Graph::default();
                            self.open(folder);
                            self.picked = None;
                            ui.close();
                        }
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.file).desired_width(200.0));
                        if ui.button("Open or start").clicked() {
                            if !self.file.ends_with(".graph.json") {
                                self.file = format!("{}.graph.json", self.file.trim_end_matches(".hs"));
                            }
                            self.graph = Graph::default();
                            self.saved = Graph::default();
                            self.open(folder);
                        }
                    });
                });
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(look::pill_button("Close")).clicked() {
                    asked.close = true;
                }
                if ui.add(look::ember_button("Describe it, Claude builds it")).on_hover_text("Opens Claude with this script named: say what it should do").clicked() {
                    asked.describe = true;
                }
                let search = ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Add a block").desired_width(290.0).margin(egui::Margin { left: 30, right: 8, top: 6, bottom: 6 }));
                look::icon(ui.painter(), search.rect.left_center() + egui::vec2(15.0, 0.0), 13.0, look::Icon::Search, look::DIM);
                if search.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    add = list.iter().position(|t| t.name.to_lowercase().contains(&self.search.to_lowercase()) && !self.search.trim().is_empty());
                }
            });
        });
        ui.add_space(8.0);
        let h = ui.available_height().min(ui.ctx().content_rect().height() - 130.0).max(420.0);
        let right_w = 290.0;
        let left_w = (ui.available_width() - right_w - 12.0).max(420.0);
        let mut remove = None;
        ui.horizontal_top(|ui| {
            // The canvas.
            let (rect, canvas) = ui.allocate_exact_size(egui::vec2(left_w, h), egui::Sense::click_and_drag());
            let painter = ui.painter_at(rect);
            painter.rect_filled(rect, egui::CornerRadius::same(12), egui::Color32::from_rgb(0x12, 0x11, 0x10));
            painter.rect_stroke(rect, egui::CornerRadius::same(12), egui::Stroke::new(1.0, look::LINE), egui::StrokeKind::Inside);
            let mut y = rect.top() + 18.0;
            while y < rect.bottom() {
                let mut x = rect.left() + 18.0;
                while x < rect.right() {
                    painter.circle_filled(egui::pos2(x, y), 0.8, egui::Color32::from_white_alpha(18));
                    x += 24.0;
                }
                y += 24.0;
            }
            if canvas.dragged() && self.wiring.is_none() {
                self.pan += canvas.drag_delta();
            }
            if canvas.clicked() {
                self.picked = None;
                self.wiring = None;
            }
            let w = 222.0;
            let height = |n: &Node| 36.0 + rows_of(n).len() as f32 * 17.0 + 4.0 + if matches!(n.kind, NodeKind::If { .. } | NodeKind::Repeat { .. }) { 22.0 } else { 10.0 };
            let box_of = |n: &Node| egui::Rect::from_min_size(rect.min + self.pan + egui::vec2(n.at[0], n.at[1]), egui::vec2(w, height(n)));
            let out_at = |n: &Node, second: bool| {
                let r = box_of(n);
                match (&n.kind, second) {
                    (NodeKind::If { .. } | NodeKind::Repeat { .. }, false) => egui::pos2(r.right(), r.top() + 36.0 + (rows_of(n).len() as f32) * 17.0),
                    (NodeKind::If { .. } | NodeKind::Repeat { .. }, true) => egui::pos2(r.right(), r.bottom() - 16.0),
                    _ => egui::pos2(r.right(), r.top() + 36.0),
                }
            };
            // Wires first, under the boxes.
            for n in &self.graph.nodes {
                for (to, second) in [(n.next, false), (n.otherwise, true)] {
                    let Some(t) = to.and_then(|to| self.graph.node(to)) else { continue };
                    let from = out_at(n, second);
                    let into = box_of(t).left_top() + egui::vec2(0.0, 36.0);
                    let colour = if second { egui::Color32::from_rgb(0xE0, 0x80, 0x60) } else { look::EMBER };
                    let bend = ((into.x - from.x).abs() * 0.5).max(40.0);
                    painter.add(egui::epaint::CubicBezierShape::from_points_stroke([from, from + egui::vec2(bend, 0.0), into - egui::vec2(bend, 0.0), into], false, egui::Color32::TRANSPARENT, egui::Stroke::new(2.0, colour)));
                    // Only for someone (Who: player): that check rides along, in blue, as approved.
                    if !second {
                        if let Some(k) = rows_of(n).iter().position(|(_, who)| *who) {
                            let from = egui::pos2(box_of(n).right(), box_of(n).top() + 47.0 + k as f32 * 17.0);
                            let into = box_of(t).left_bottom() - egui::vec2(0.0, 16.0);
                            let bend = ((into.x - from.x).abs() * 0.5).max(40.0);
                            painter.add(egui::epaint::CubicBezierShape::from_points_stroke([from, from + egui::vec2(bend, 0.0), into - egui::vec2(bend, 0.0), into], false, egui::Color32::TRANSPARENT, egui::Stroke::new(1.5, egui::Color32::from_rgb(0x9A, 0xB8, 0xE8))));
                        }
                    }
                }
            }
            if let Some((from, second)) = self.wiring {
                if let (Some(n), Some(p)) = (self.graph.node(from), ui.input(|i| i.pointer.hover_pos())) {
                    let a = out_at(n, second);
                    painter.add(egui::epaint::CubicBezierShape::from_points_stroke([a, a + egui::vec2(60.0, 0.0), p - egui::vec2(60.0, 0.0), p], false, egui::Color32::TRANSPARENT, egui::Stroke::new(2.0, look::EMBER_TEXT)));
                    ui.ctx().request_repaint();
                }
            }
            let ids: Vec<u32> = self.graph.nodes.iter().map(|n| n.id).collect();
            for id in ids {
                let Some(n) = self.graph.node(id).cloned() else { continue };
                let r = box_of(&n);
                if !rect.intersects(r) {
                    continue;
                }
                let drag = ui.interact(r, ui.scope_id().with(("canvas node", id)), egui::Sense::click_and_drag());
                if drag.dragged() {
                    if let Some(m) = self.graph.node_mut(id) {
                        m.at[0] += drag.drag_delta().x;
                        m.at[1] += drag.drag_delta().y;
                    }
                }
                if drag.drag_stopped() {
                    if let Some(m) = self.graph.node_mut(id) {
                        m.at = [(m.at[0] / 8.0).round() * 8.0, (m.at[1] / 8.0).round() * 8.0];
                    }
                }
                if drag.clicked() {
                    if let Some((from, second)) = self.wiring.take() {
                        if let Err(e) = self.graph.wire(from, id, second) {
                            self.notes.push(e);
                        }
                    } else {
                        self.picked = Some(id);
                    }
                }
                drag.context_menu(|ui| {
                    if ui.button("Take the block away").clicked() {
                        remove = Some(id);
                        ui.close();
                    }
                    if ui.button("Unwire its ways out").clicked() {
                        if let Some(m) = self.graph.node_mut(id) {
                            m.next = None;
                            m.otherwise = None;
                        }
                        ui.close();
                    }
                });
                let on = self.picked == Some(id);
                let just_ran = ran == Some(id);
                let (head, edge) = match &n.kind {
                    NodeKind::When { .. } => (egui::Color32::from_rgb(0x5A, 0x3A, 0x22), look::LINE),
                    NodeKind::If { .. } => (egui::Color32::from_rgb(0x55, 0x30, 0x20), look::EMBER),
                    NodeKind::Do { action, .. } if action == "open" || action == "close" => (egui::Color32::from_rgb(0x2F, 0x4A, 0x36), look::LINE),
                    NodeKind::Say { .. } => (egui::Color32::from_rgb(0x4A, 0x2E, 0x26), look::LINE),
                    _ => (egui::Color32::from_rgb(0x3A, 0x33, 0x2D), look::LINE),
                };
                let edge = if just_ran { egui::Color32::from_rgb(0xFF, 0xD9, 0x8A) } else if on { look::EMBER } else { edge };
                painter.rect_filled(r, egui::CornerRadius::same(10), egui::Color32::from_rgb(0x1E, 0x1B, 0x18));
                painter.rect_filled(egui::Rect::from_min_size(r.min, egui::vec2(w, 32.0)), egui::CornerRadius { nw: 10, ne: 10, sw: 0, se: 0 }, head);
                painter.rect_stroke(r, egui::CornerRadius::same(10), egui::Stroke::new(if just_ran || on || matches!(n.kind, NodeKind::If { .. }) { 2.0 } else { 1.0 }, edge), egui::StrokeKind::Inside);
                painter.text(r.left_top() + egui::vec2(13.0, 16.0), egui::Align2::LEFT_CENTER, title_of(&n), egui::FontId::new(13.0, egui::FontFamily::Name("Geist Medium".into())), look::TEXT);
                for (k, (l, who)) in rows_of(&n).iter().enumerate() {
                    let colour = if *who { egui::Color32::from_rgb(0x9A, 0xB8, 0xE8) } else { look::SOFT };
                    painter.text(r.left_top() + egui::vec2(13.0, 47.0 + k as f32 * 17.0), egui::Align2::LEFT_CENTER, l, egui::FontId::proportional(12.0), colour);
                }
                if matches!(n.kind, NodeKind::If { .. } | NodeKind::Repeat { .. }) {
                    let (yes, no) = if matches!(n.kind, NodeKind::If { .. }) { ("Yes", "No") } else { ("Each time", "After") };
                    painter.text(egui::pos2(r.left() + 13.0, r.bottom() - 16.0), egui::Align2::LEFT_CENTER, yes, egui::FontId::proportional(12.0), look::GOOD_TEXT);
                    painter.text(egui::pos2(r.right() - 13.0, r.bottom() - 16.0), egui::Align2::RIGHT_CENTER, no, egui::FontId::proportional(12.0), egui::Color32::from_rgb(0xFF, 0xB0, 0x8A));
                }
                // Ways out: click one, then click the block it leads to.
                let two = matches!(n.kind, NodeKind::If { .. } | NodeKind::Repeat { .. });
                for second in [false, true] {
                    if second && !two {
                        continue;
                    }
                    let at = out_at(&n, second);
                    let dot = ui.interact(egui::Rect::from_center_size(at, egui::vec2(14.0, 14.0)), ui.scope_id().with(("canvas out", id, second)), egui::Sense::click());
                    let wiring = self.wiring == Some((id, second));
                    painter.circle_filled(at, if wiring || dot.hovered() { 6.0 } else { 4.5 }, if second { egui::Color32::from_rgb(0xE0, 0x80, 0x60) } else { look::EMBER });
                    let tip = match (&n.kind, second) {
                        (NodeKind::If { .. }, false) => "Yes: click, then click the block it leads to",
                        (NodeKind::If { .. }, true) => "No: click, then click the block it leads to",
                        (NodeKind::Repeat { .. }, false) => "Each time round: click, then click a block",
                        (NodeKind::Repeat { .. }, true) => "After: click, then click a block",
                        _ => "Next: click, then click the block it leads to",
                    };
                    if dot.on_hover_text(tip).clicked() {
                        self.wiring = Some((id, second));
                    }
                }
            }
            // What's wrong, and what ran.
            let (_, problems) = self.graph.blocks();
            let mut y = rect.bottom() - 22.0;
            let foot = if playing { "Running in Play: the highlighted block just ran" } else { "Play the level to see each block light up as it runs" };
            painter.text(egui::pos2(rect.left() + 28.0, y), egui::Align2::LEFT_CENTER, foot, egui::FontId::proportional(12.5), look::SOFT);
            for p in problems.iter().chain(self.notes.iter().rev().take(2)) {
                y -= 20.0;
                painter.text(egui::pos2(rect.left() + 28.0, y), egui::Align2::LEFT_CENTER, p, egui::FontId::proportional(12.0), egui::Color32::from_rgb(0xF0, 0xC0, 0x6A));
            }
            if self.graph.nodes.is_empty() {
                painter.text(rect.center(), egui::Align2::CENTER_CENTER, "Start with a When block from the list on the right", egui::FontId::proportional(14.0), look::DIM);
            }
            // The chosen block's settings, beside it.
            if let Some(id) = self.picked {
                let at = self.graph.node(id).map(|n| box_of(n).left_bottom() + egui::vec2(0.0, 8.0));
                if let (Some(at), Some(n)) = (at, self.graph.node_mut(id)) {
                    egui::Area::new(ui.scope_id().with(("canvas edit", id))).fixed_pos(at).order(egui::Order::Foreground).show(ui.ctx(), |ui| {
                        look::card().show(ui, |ui| {
                            ui.set_width(300.0);
                            ui.add(egui::TextEdit::singleline(&mut n.title).hint_text("Its name on the canvas"));
                            match &mut n.kind {
                                NodeKind::When { event, with, only, on } => {
                                    ui.horizontal(|ui| {
                                        ui.label("When");
                                        ui.add(egui::TextEdit::singleline(event).desired_width(110.0));
                                        ui.label("hands over");
                                        ui.add(egui::TextEdit::singleline(with).desired_width(60.0));
                                    });
                                    ui.horizontal(|ui| {
                                        ui.label("Only for");
                                        ui.add(egui::TextEdit::singleline(only).hint_text("anyone").desired_width(90.0));
                                        ui.label("on");
                                        ui.add(egui::TextEdit::singleline(on).hint_text("the trigger's name").desired_width(110.0));
                                    });
                                }
                                NodeKind::Say { what } => {
                                    ui.add(egui::TextEdit::multiline(what).desired_rows(2).hint_text("Who: what they say"));
                                }
                                NodeKind::Set { name, to } | NodeKind::Change { name, by: to } => {
                                    ui.horizontal(|ui| {
                                        ui.add(egui::TextEdit::singleline(name).desired_width(110.0));
                                        ui.add(egui::TextEdit::singleline(to).desired_width(150.0));
                                    });
                                }
                                NodeKind::If { test } => {
                                    ui.add(egui::TextEdit::singleline(test).hint_text("has(\"Level 2 keycard\")"));
                                }
                                NodeKind::Repeat { times } => {
                                    ui.add(egui::TextEdit::singleline(times).desired_width(80.0));
                                }
                                NodeKind::Do { action, args } => {
                                    ui.horizontal(|ui| {
                                        egui::ComboBox::from_id_salt(("canvas action", id)).selected_text(action.clone()).show_ui(ui, |ui| {
                                            for (a, _, what) in hearth_game::scripting::ACTIONS {
                                                if ui.selectable_label(action == a, *a).on_hover_text(*what).clicked() {
                                                    *action = a.to_string();
                                                }
                                            }
                                        });
                                        ui.add(egui::TextEdit::singleline(args).desired_width(170.0));
                                    });
                                    if let Some((_, given, what)) = hearth_game::scripting::ACTIONS.iter().find(|a| a.0 == action) {
                                        ui.label(egui::RichText::new(format!("{what} (given: {given})")).small().color(look::DIM));
                                    }
                                }
                            }
                        });
                    });
                }
            }
            // The Blocks list.
            look::card().show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(right_w - 26.0);
                    ui.set_min_height(h - 26.0);
                    ui.label(egui::RichText::new("Blocks").strong().color(look::TEXT));
                    let words = self.search.trim().to_lowercase();
                    let shown: Vec<(usize, &Template)> = list.iter().enumerate().filter(|(k, t)| if words.is_empty() { *k < 7 } else { t.name.to_lowercase().contains(&words) || t.title.to_lowercase().contains(&words) }).collect();
                    let mut group = "";
                    for (k, t) in shown {
                        if t.group != group {
                            group = t.group;
                            ui.add_space(4.0);
                            ui.label(egui::RichText::new(group).small().color(look::DIM));
                        }
                        let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 32.0), egui::Sense::click());
                        ui.painter().rect_filled(r, egui::CornerRadius::same(8), if resp.hovered() { look::RAISED } else { look::CARD });
                        ui.painter().text(r.left_center() + egui::vec2(10.0, 0.0), egui::Align2::LEFT_CENTER, t.name, egui::FontId::proportional(13.0), look::TEXT);
                        if resp.on_hover_text("Adds it (after the chosen block, wired on)").clicked() {
                            add = Some(k);
                        }
                        ui.add_space(4.0);
                    }
                });
            });
        });
        if let Some(k) = add {
            self.add_template(&list[k]);
            self.search.clear();
        }
        if let Some(id) = remove {
            self.graph.remove(id);
            self.picked = None;
        }
        // Saved by itself a moment after a change (the graph and its script), and put on its triggers.
        if self.graph != self.saved {
            let at = *self.changed_at.get_or_insert_with(std::time::Instant::now);
            if at.elapsed().as_secs_f32() > 0.8 && !ui.input(|i| i.pointer.any_down()) {
                match self.save(folder) {
                    Ok(()) => {
                        asked.attach = self.graph.nodes.iter().filter_map(|n| match &n.kind {
                            NodeKind::When { on, .. } if !on.is_empty() => Some((on.clone(), self.script_file())),
                            _ => None,
                        }).collect();
                    }
                    Err(e) => self.notes.push(e),
                }
                self.changed_at = None;
            } else {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(300));
            }
        }
        asked
    }
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(src: &str, event: &str, args: &[hearth_script::Value]) -> Vec<String> {
        let mut e = hearth_script::Engine::new("graph.hs");
        e.load(src).unwrap_or_else(|err| panic!("{err}\n{src}"));
        let _ = e.take_output();
        e.fire(event, args).unwrap();
        e.take_output()
    }

    #[test]
    fn a_graph_follows_its_wires_into_a_script_that_runs() {
        let mut g = Graph::default();
        let when = g.add(NodeKind::When { event: "touched".into(), with: "other".into(), only: String::new(), on: String::new() }, [0.0, 0.0]);
        let check = g.add(NodeKind::If { test: "other == \"Player\"".into() }, [0.0, 80.0]);
        let yes = g.add(NodeKind::Say { what: "the floor creaks".into() }, [0.0, 160.0]);
        let no = g.add(NodeKind::Say { what: "=other".into() }, [200.0, 160.0]);
        let thrice = g.add(NodeKind::Repeat { times: "3".into() }, [0.0, 240.0]);
        let drip = g.add(NodeKind::Say { what: "drip".into() }, [0.0, 320.0]);
        g.wire(when, check, false).unwrap();
        g.wire(check, yes, false).unwrap();
        g.wire(check, no, true).unwrap();
        g.wire(yes, thrice, false).unwrap();
        g.wire(thrice, drip, false).unwrap();
        assert!(g.wire(yes, when, false).is_err(), "nothing leads into a When");
        assert!(g.wire(yes, yes, false).is_err());
        let (blocks, problems) = g.blocks();
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(blocks.stacks.len(), 1);
        let src = g.script();
        let player = run(&src, "touched", &[hearth_script::Value::text("Player")]);
        assert_eq!(player, ["the floor creaks", "drip", "drip", "drip"]);
        assert_eq!(run(&src, "touched", &[hearth_script::Value::text("Rat")]), ["Rat"]);
        // Saved and read back the same.
        let back: Graph = serde_json::from_str(&serde_json::to_string(&g).unwrap()).unwrap();
        assert_eq!(back, g);
    }

    #[test]
    fn circles_and_boxes_nothing_reaches_are_said() {
        let mut g = Graph::default();
        let when = g.add(NodeKind::When { event: "start".into(), with: String::new(), only: String::new(), on: String::new() }, [0.0, 0.0]);
        let a = g.add(NodeKind::Say { what: "a".into() }, [0.0, 80.0]);
        let b = g.add(NodeKind::Say { what: "b".into() }, [0.0, 160.0]);
        let lonely = g.add(NodeKind::Say { what: "never".into() }, [300.0, 0.0]);
        g.wire(when, a, false).unwrap();
        g.wire(a, b, false).unwrap();
        g.wire(b, a, false).unwrap();
        let (blocks, problems) = g.blocks();
        assert!(problems.iter().any(|p| p.contains("circle")), "{problems:?}");
        assert!(problems.iter().any(|p| p.contains(&format!("box {lonely}"))), "{problems:?}");
        assert_eq!(blocks.stacks[0].blocks.len(), 2, "the circle is cut: a, then b");
        assert_eq!(run(&g.script(), "start", &[]), ["a", "b"]);
        // Taking a box away takes its wires too.
        g.remove(b);
        assert_eq!(g.node(a).unwrap().next, None);
    }

    #[test]
    fn canvas_blocks_read_plainly_and_only_run_for_the_player() {
        let mut g = Graph::default();
        let t = templates();
        let when = g.add((t[0].kind)(), [0.0, 0.0]);
        let check = g.add((t[7].kind)(), [300.0, 0.0]);
        let say = g.add((t[9].kind)(), [600.0, 0.0]);
        g.wire(when, check, false).unwrap();
        g.wire(check, say, true).unwrap();
        if let Some(n) = g.node_mut(when) {
            n.title = t[0].title.into();
            if let NodeKind::When { on, .. } = &mut n.kind {
                *on = "ExitDoorZone".into();
            }
        }
        assert_eq!(title_of(g.node(when).unwrap()), "When the player enters");
        assert_eq!(lines_of(g.node(when).unwrap()), vec!["Trigger: ExitDoorZone".to_string(), "Who: player".to_string()]);
        assert_eq!(lines_of(g.node(check).unwrap()), vec!["Item: Level 2 keycard".to_string()]);
        assert_eq!(lines_of(g.node(say).unwrap()), vec!["Reyes: \"Locked. There has to be a card somewhere.\"".to_string()]);
        let open = Node { id: 9, kind: (t[4].kind)(), at: [0.0, 0.0], next: None, otherwise: None, title: String::new() };
        assert_eq!(lines_of(&open), vec!["Play: door_heavy_open · 1.5 s".to_string()]);
        // Only for the player: a rat walking in hears nothing; the player without the card hears Reyes.
        let src = g.script().replace("has(\"Level 2 keycard\")", "false");
        assert_eq!(run(&src, "touched", &[hearth_script::Value::text("Rat")]), Vec::<String>::new());
        assert_eq!(run(&src, "touched", &[hearth_script::Value::text("Player")]), ["Reyes: Locked. There has to be a card somewhere."]);
        // The game's version tells which block ran.
        assert!(g.script_traced().contains(&format!("ran({when})")) && g.script_traced().contains(&format!("ran({check})")));
    }
}
