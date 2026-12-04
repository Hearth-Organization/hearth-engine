//! Script Canvas (visual scripting with node graphs): boxes joined by wires instead of stacks. Each "When" box
//! starts a line of boxes; a box's wire says what happens next; an "If" box has a wire for yes and one for no, a
//! "Repeat" box one for each time round and one for after. A graph becomes script blocks (and so Hearth Script)
//! by following its wires, and is saved as `name.graph.json` beside the `.hs` the game runs. Mistakes (a wire going
//! round in a circle, a box nothing leads to) are said in plain words.

use serde::{Deserialize, Serialize};

use crate::blocks::{Block, Blocks, Stack};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "node")]
pub enum NodeKind {
    /// Where a line starts: the game's event and what it hands over ("touched", "other").
    When { event: String, with: String },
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
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Graph {
    pub nodes: Vec<Node>,
}

impl Graph {
    pub fn add(&mut self, kind: NodeKind, at: [f32; 2]) -> u32 {
        let id = self.nodes.iter().map(|n| n.id + 1).max().unwrap_or(1);
        self.nodes.push(Node { id, kind, at, next: None, otherwise: None });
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
    fn line(&self, start: Option<u32>, before: &[u32], seen: &mut Vec<u32>, problems: &mut Vec<String>) -> Vec<Block> {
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
                    let then = self.line(n.next, &path, seen, problems);
                    let otherwise = self.line(n.otherwise, &path, seen, problems);
                    out.push(Block::If { test: test.clone(), then, otherwise });
                    // Both ways end the line (what follows is on each way's own wires).
                    at = None;
                }
                NodeKind::Repeat { times } => {
                    let body = self.line(n.next, &path, seen, problems);
                    out.push(Block::Repeat { times: times.clone(), body });
                    at = n.otherwise;
                }
            }
        }
        out
    }

    /// The graph as script blocks (one stack for each When, in order down the canvas), and what's wrong with it.
    pub fn blocks(&self) -> (Blocks, Vec<String>) {
        let mut problems = Vec::new();
        let mut seen = Vec::new();
        let mut whens: Vec<&Node> = self.nodes.iter().filter(|n| matches!(n.kind, NodeKind::When { .. })).collect();
        whens.sort_by(|a, b| a.at[1].total_cmp(&b.at[1]).then(a.id.cmp(&b.id)));
        let mut stacks = Vec::new();
        for w in whens {
            let NodeKind::When { event, with } = &w.kind else { continue };
            seen.push(w.id);
            let blocks = self.line(w.next, &[w.id], &mut seen, &mut problems);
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
}



/// The Script graph window's own state.
pub struct GraphPane {
    pub file: String,
    pub graph: Graph,
    saved: Graph,
    /// A box whose way out is being wired (and whether it's its second way).
    wiring: Option<(u32, bool)>,
    picked: Option<u32>,
    pub notes: Vec<String>,
}

impl GraphPane {
    pub fn new(folder: &std::path::Path) -> GraphPane {
        let file = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()).find(|p| p.to_string_lossy().ends_with(".graph.json")).and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_else(|| "door.graph.json".into());
        let mut p = GraphPane { file, graph: Graph::default(), saved: Graph::default(), wiring: None, picked: None, notes: Vec::new() };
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

    /// Saves the graph and the script it makes (`name.graph.json` and `name.hs`).
    pub fn save(&mut self, folder: &std::path::Path) -> Result<(), String> {
        let path = folder.join(&self.file);
        hearth_save::write_atomic(&path, serde_json::to_string_pretty(&self.graph).map_err(|e| e.to_string())?.as_bytes())?;
        let hs = folder.join(self.file.trim_end_matches(".graph.json").to_string() + ".hs");
        hearth_save::write_atomic(&hs, self.graph.script().as_bytes())?;
        self.saved = self.graph.clone();
        Ok(())
    }

    fn title(k: &NodeKind) -> &'static str {
        match k {
            NodeKind::When { .. } => "When",
            NodeKind::Say { .. } => "Say",
            NodeKind::Set { .. } => "Set",
            NodeKind::Change { .. } => "Change",
            NodeKind::If { .. } => "If",
            NodeKind::Repeat { .. } => "Repeat",
            NodeKind::Do { .. } => "Do",
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, folder: &std::path::Path) {
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.file).desired_width(200.0));
            if ui.button("Open").clicked() {
                self.open(folder);
            }
            if ui.add_enabled(self.graph != self.saved, egui::Button::new("Save")).clicked() {
                if let Err(e) = self.save(folder) {
                    self.notes.push(e);
                }
            }
            ui.separator();
            let add: [(&str, NodeKind); 7] = [
                ("When", NodeKind::When { event: "touched".into(), with: "other".into() }),
                ("Say", NodeKind::Say { what: "hello".into() }),
                ("Set", NodeKind::Set { name: "found".into(), to: "0".into() }),
                ("Change", NodeKind::Change { name: "found".into(), by: "1".into() }),
                ("If", NodeKind::If { test: "found > 2".into() }),
                ("Repeat", NodeKind::Repeat { times: "3".into() }),
                ("Do", NodeKind::Do { action: "push".into(), args: "\"Crate\", 0, 5, 0".into() }),
            ];
            for (label, kind) in add {
                if ui.small_button(label).clicked() {
                    let n = self.graph.nodes.len() as f32;
                    self.picked = Some(self.graph.add(kind, [20.0 + (n % 4.0) * 30.0, 20.0 + n * 18.0 % 300.0]));
                }
            }
        });
        let (_, problems) = self.graph.blocks();
        for p in &problems {
            ui.colored_label(egui::Color32::from_rgb(0xF0, 0xC0, 0x6A), p);
        }
        // The canvas: boxes to drag, a dot on each way out to wire (click it, then click a box).
        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 380.0), egui::Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 4.0, egui::Color32::from_rgb(0x1E, 0x1B, 0x18));
        let size = egui::vec2(190.0, 58.0);
        let box_of = |n: &Node| egui::Rect::from_min_size(rect.min + egui::vec2(n.at[0], n.at[1]), size);
        // Wires first, under the boxes.
        for n in &self.graph.nodes {
            for (to, second) in [(n.next, false), (n.otherwise, true)] {
                let Some(to) = to else { continue };
                let Some(t) = self.graph.node(to) else { continue };
                let from = box_of(n).right_center() + egui::vec2(0.0, if second { 14.0 } else { -6.0 });
                let into = box_of(t).left_center();
                let colour = if second { egui::Color32::from_rgb(0xE0, 0x80, 0x60) } else { egui::Color32::from_rgb(0xA8, 0xD8, 0x8C) };
                painter.add(egui::epaint::CubicBezierShape::from_points_stroke([from, from + egui::vec2(50.0, 0.0), into - egui::vec2(50.0, 0.0), into], false, egui::Color32::TRANSPARENT, egui::Stroke::new(2.0, colour)));
            }
        }
        let mut remove = None;
        let ids: Vec<u32> = self.graph.nodes.iter().map(|n| n.id).collect();
        for id in ids {
            let Some(n) = self.graph.node(id).cloned() else { continue };
            let r = box_of(&n);
            let drag = ui.interact(r, ui.scope_id().with(("graph node", id)), egui::Sense::click_and_drag());
            if drag.dragged() {
                if let Some(m) = self.graph.node_mut(id) {
                    m.at[0] += drag.drag_delta().x;
                    m.at[1] += drag.drag_delta().y;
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
            let fill = if self.picked == Some(id) { egui::Color32::from_rgb(0x5A, 0x3A, 0x22) } else { egui::Color32::from_rgb(0x34, 0x2C, 0x26) };
            painter.rect_filled(r, 6.0, fill);
            let line = match &n.kind {
                NodeKind::When { event, with } => format!("{event}({with})"),
                NodeKind::Say { what } => what.clone(),
                NodeKind::Set { name, to } => format!("{name} = {to}"),
                NodeKind::Change { name, by } => format!("{name} += {by}"),
                NodeKind::If { test } => test.clone(),
                NodeKind::Repeat { times } => format!("{times} times"),
                NodeKind::Do { action, args } => format!("{action}({args})"),
            };
            painter.text(r.left_top() + egui::vec2(8.0, 6.0), egui::Align2::LEFT_TOP, format!("{} {}", GraphPane::title(&n.kind), n.id), egui::FontId::proportional(12.0), egui::Color32::from_rgb(0xEC, 0xE6, 0xDE));
            painter.text(r.left_top() + egui::vec2(8.0, 26.0), egui::Align2::LEFT_TOP, line, egui::FontId::monospace(11.0), egui::Color32::from_gray(190));
            // Ways out.
            let two = matches!(n.kind, NodeKind::If { .. } | NodeKind::Repeat { .. });
            for (second, dy) in [(false, -6.0), (true, 14.0)] {
                if second && !two {
                    continue;
                }
                let at = r.right_center() + egui::vec2(0.0, dy);
                let dot = ui.interact(egui::Rect::from_center_size(at, egui::vec2(12.0, 12.0)), ui.scope_id().with(("graph out", id, second)), egui::Sense::click());
                let on = self.wiring == Some((id, second));
                painter.circle_filled(at, if on { 6.0 } else { 4.5 }, if second { egui::Color32::from_rgb(0xE0, 0x80, 0x60) } else { egui::Color32::from_rgb(0xA8, 0xD8, 0x8C) });
                if dot.on_hover_text(match (&n.kind, second) {
                    (NodeKind::If { .. }, false) => "yes: click, then click the box it leads to",
                    (NodeKind::If { .. }, true) => "no: click, then click the box it leads to",
                    (NodeKind::Repeat { .. }, false) => "each time round",
                    (NodeKind::Repeat { .. }, true) => "after",
                    _ => "next: click, then click the box it leads to",
                }).clicked() {
                    self.wiring = Some((id, second));
                }
            }
        }
        // The picked box's settings.
        if let Some(id) = self.picked {
            if let Some(n) = self.graph.node_mut(id) {
                ui.horizontal(|ui| {
                    ui.label(format!("Box {id}"));
                    match &mut n.kind {
                        NodeKind::When { event, with } => {
                            ui.add(egui::TextEdit::singleline(event).hint_text("event").desired_width(140.0));
                            ui.add(egui::TextEdit::singleline(with).hint_text("what it hands over").desired_width(140.0));
                        }
                        NodeKind::Say { what } => {
                            ui.add(egui::TextEdit::singleline(what).desired_width(280.0));
                        }
                        NodeKind::Set { name, to } | NodeKind::Change { name, by: to } => {
                            ui.add(egui::TextEdit::singleline(name).desired_width(120.0));
                            ui.add(egui::TextEdit::singleline(to).desired_width(160.0));
                        }
                        NodeKind::If { test } => {
                            ui.add(egui::TextEdit::singleline(test).desired_width(280.0));
                        }
                        NodeKind::Repeat { times } => {
                            ui.add(egui::TextEdit::singleline(times).desired_width(80.0));
                        }
                        NodeKind::Do { action, args } => {
                            ui.add(egui::TextEdit::singleline(action).desired_width(120.0));
                            ui.add(egui::TextEdit::singleline(args).desired_width(200.0));
                        }
                    }
                    if ui.button("Take the box away").clicked() {
                        remove = Some(id);
                    }
                });
            }
        }
        if let Some(id) = remove {
            self.graph.remove(id);
            self.picked = None;
        }
        for n in self.notes.iter().rev().take(3) {
            ui.weak(n);
        }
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
        let when = g.add(NodeKind::When { event: "touched".into(), with: "other".into() }, [0.0, 0.0]);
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
        let when = g.add(NodeKind::When { event: "start".into(), with: String::new() }, [0.0, 0.0]);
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
}
