//! Script blocks (HearthScriptBlocksPane): Hearth Script made from blocks instead of typed. A script is stacks of
//! blocks, each under a "When" (an event the game fires); blocks say things, set and change names, ask "if", repeat,
//! and do anything the game offers (unlock, play, open...). The blocks are turned into Hearth Script as you go,
//! checked, and saved as both `name.blocks.json` (the blocks) and `name.hs` (the script the game runs), so anyone
//! can open the code and keep going.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "block")]
pub enum Block {
    /// say(x)
    Say { what: String },
    /// name = x (a kept name, made at the top of the script)
    Set { name: String, to: String },
    /// name += by
    Change { name: String, by: String },
    /// if cond { ... } else { ... }
    If { test: String, then: Vec<Block>, otherwise: Vec<Block> },
    /// for i in range(0, times) { ... }
    Repeat { times: String, body: Vec<Block> },
    /// anything the game offers: unlock("Gym door"), play("Lock click")
    Do { action: String, args: String },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stack {
    /// The event, and what it hands over ("picked_up", "item").
    pub when: String,
    pub with: String,
    pub blocks: Vec<Block>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Blocks {
    pub stacks: Vec<Stack>,
}

/// A value typed in a block: text, unless it's a number, true or false, already in quotes, or starts with `=` (then
/// the rest is a name or a sum: `=found + 1`).
fn value(v: &str) -> String {
    let v = v.trim();
    if let Some(expr) = v.strip_prefix('=') {
        return expr.trim().to_string();
    }
    if v.parse::<f64>().is_ok() || v == "true" || v == "false" || (v.len() >= 2 && v.starts_with('"') && v.ends_with('"')) {
        return v.to_string();
    }
    format!("{v:?}")
}

/// A name or a sum, typed as is (the If test, Change's amount, Repeat's times).
fn expr(v: &str) -> String {
    let v = v.trim();
    let v = v.strip_prefix('=').unwrap_or(v).trim();
    if v.is_empty() { "0".into() } else { v.to_string() }
}

fn names_set(blocks: &[Block], out: &mut Vec<String>) {
    for b in blocks {
        match b {
            Block::Set { name, .. } | Block::Change { name, .. } => {
                if !name.trim().is_empty() && !out.contains(&name.trim().to_string()) {
                    out.push(name.trim().to_string());
                }
            }
            Block::If { then, otherwise, .. } => {
                names_set(then, out);
                names_set(otherwise, out);
            }
            Block::Repeat { body, .. } => names_set(body, out),
            _ => {}
        }
    }
}

fn write(blocks: &[Block], depth: usize, out: &mut String) {
    let pad = "    ".repeat(depth);
    for b in blocks {
        match b {
            Block::Say { what } => out.push_str(&format!("{pad}say({})\n", value(what))),
            Block::Set { name, to } => out.push_str(&format!("{pad}{} = {}\n", name.trim(), value(to))),
            Block::Change { name, by } => out.push_str(&format!("{pad}{} += {}\n", name.trim(), expr(by))),
            Block::If { test, then, otherwise } => {
                out.push_str(&format!("{pad}if {} {{\n", test.trim()));
                write(then, depth + 1, out);
                if !otherwise.is_empty() {
                    out.push_str(&format!("{pad}}} else {{\n"));
                    write(otherwise, depth + 1, out);
                }
                out.push_str(&format!("{pad}}}\n"));
            }
            Block::Repeat { times, body } => {
                out.push_str(&format!("{pad}for i in range(0, {}) {{\n", expr(times)));
                write(body, depth + 1, out);
                out.push_str(&format!("{pad}}}\n"));
            }
            Block::Do { action, args } => {
                let args: Vec<String> = args.split(',').map(str::trim).filter(|a| !a.is_empty()).map(value).collect();
                out.push_str(&format!("{pad}{}({})\n", action.trim(), args.join(", ")));
            }
        }
    }
}

impl Blocks {
    /// The Hearth Script these blocks make.
    pub fn script(&self) -> String {
        let mut out = String::from("// Made from script blocks: edit the blocks (name.blocks.json), or change this and keep going in code.\n");
        let mut names = Vec::new();
        for s in &self.stacks {
            names_set(&s.blocks, &mut names);
        }
        for n in &names {
            out.push_str(&format!("keep let {n} = 0\n"));
        }
        for s in &self.stacks {
            out.push('\n');
            out.push_str(&format!("when {}({}) {{\n", s.when.trim(), s.with.trim()));
            write(&s.blocks, 1, &mut out);
            out.push_str("}\n");
        }
        out
    }

    /// The example a new blocks script starts with.
    pub fn example() -> Blocks {
        Blocks {
            stacks: vec![Stack {
                when: "picked_up".into(),
                with: "item".into(),
                blocks: vec![
                    Block::Change { name: "found".into(), by: "1".into() },
                    Block::If {
                        test: "item == \"Gym key\"".into(),
                        then: vec![Block::Do { action: "unlock".into(), args: "Gym door".into() }, Block::Say { what: "the gym door clicks open".into() }],
                        otherwise: vec![Block::Say { what: "that doesn't fit".into() }],
                    },
                ],
            }],
        }
    }
}

/// The kinds of block in the palette: their names and colours.
pub const KINDS: &[(&str, [u8; 3])] = &[("Say", [0x8C, 0x6A, 0xD8]), ("Set", [0xE0, 0x8A, 0x2E]), ("Change", [0xE0, 0x8A, 0x2E]), ("If", [0xD8, 0xA8, 0x2E]), ("Repeat", [0xD8, 0xA8, 0x2E]), ("Do", [0x4C, 0x97, 0xE0])];

pub fn new_block(kind: &str) -> Block {
    match kind {
        "Say" => Block::Say { what: "hello".into() },
        "Set" => Block::Set { name: "doors_open".into(), to: "0".into() },
        "Change" => Block::Change { name: "doors_open".into(), by: "1".into() },
        "If" => Block::If { test: "item == \"Gym key\"".into(), then: Vec::new(), otherwise: Vec::new() },
        "Repeat" => Block::Repeat { times: "3".into(), body: Vec::new() },
        _ => Block::Do { action: "play".into(), args: "Lock click".into() },
    }
}

fn colour(b: &Block) -> egui::Color32 {
    let k = match b {
        Block::Say { .. } => 0,
        Block::Set { .. } => 1,
        Block::Change { .. } => 2,
        Block::If { .. } => 3,
        Block::Repeat { .. } => 4,
        Block::Do { .. } => 5,
    };
    let [r, g, bl] = KINDS[k].1;
    egui::Color32::from_rgb(r, g, bl)
}

/// What a click on a block's buttons asked for.
enum Edit {
    Up(usize),
    Down(usize),
    Remove(usize),
    /// Dragged by its grip from one place in the list to another.
    Move(usize, usize),
}

/// Asks the window to move a block from one list to another once it's drawn (the lists are nested, so only the
/// window can reach both).
fn ask_move(ui: &egui::Ui, from: (String, usize), to: (String, usize)) {
    ui.ctx().data_mut(|d| d.insert_temp(egui::Id::unique("hearth blocks move"), (from, to)));
}

/// A list of blocks by its id: "stack0" (a When's), "stack0-2-then", "stack0-2-else", "stack0-2-body" (inside the
/// block at 2), nested as deep as they go.
pub fn list_at<'a>(stacks: &'a mut [Stack], id: &str) -> Option<&'a mut Vec<Block>> {
    let rest = id.strip_prefix("stack")?;
    let mut parts = rest.split('-');
    let k: usize = parts.next()?.parse().ok()?;
    let mut list = &mut stacks.get_mut(k)?.blocks;
    loop {
        let Some(i) = parts.next() else { return Some(list) };
        let i: usize = i.parse().ok()?;
        let which = parts.next()?;
        list = match (list.get_mut(i)?, which) {
            (Block::If { then, .. }, "then") => then,
            (Block::If { otherwise, .. }, "else") => otherwise,
            (Block::Repeat { body, .. }, "body") => body,
            _ => return None,
        };
    }
}

/// Moves a block from one list to another (into place `to.1`, before what was there). A block can't go inside
/// itself; then nothing moves and it says why.
pub fn move_between(stacks: &mut [Stack], from: (&str, usize), to: (&str, usize)) -> Result<(), String> {
    let inside = format!("{}-{}-", from.0, from.1);
    if to.0.starts_with(&inside) {
        return Err("a block can't go inside itself".into());
    }
    // Taking it out shifts what comes after it in its list, which may lie on the way to the other list.
    let mut to_id = to.0.to_string();
    if let Some(after) = to.0.strip_prefix(&format!("{}-", from.0)) {
        let (j, tail) = after.split_once('-').unwrap_or((after, ""));
        if let Ok(j) = j.parse::<usize>() {
            if j > from.1 {
                to_id = format!("{}-{}-{tail}", from.0, j - 1);
            }
        }
    }
    let list = list_at(stacks, from.0).ok_or("that block isn't there any more")?;
    if from.1 >= list.len() {
        return Err("that block isn't there any more".into());
    }
    let b = list.remove(from.1);
    match list_at(stacks, &to_id) {
        Some(target) => {
            let at = to.1.min(target.len());
            target.insert(at, b);
            Ok(())
        }
        None => {
            // Put back where it was.
            if let Some(l) = list_at(stacks, from.0) {
                l.insert(from.1.min(l.len()), b);
            }
            Err("that place isn't there any more".into())
        }
    }
}

/// Moves a block from one place in a list to another (where the other one was).
pub fn move_block(blocks: &mut Vec<Block>, from: usize, to: usize) {
    if from >= blocks.len() || from == to {
        return;
    }
    let b = blocks.remove(from);
    blocks.insert(to.min(blocks.len()), b);
}

/// Draws a list of blocks (nested ones inside If and Repeat); returns whether anything changed. `adding` is the kind
/// picked in the palette: each list has a "+ here" to put one in.
pub fn ui_blocks(ui: &mut egui::Ui, blocks: &mut Vec<Block>, adding: Option<&str>, id: &str) -> bool {
    let mut changed = false;
    let mut edit = None;
    let n = blocks.len();
    for (k, b) in blocks.iter_mut().enumerate() {
        let c = colour(b);
        let frame = egui::Frame::new().fill(c.gamma_multiply(0.35)).stroke(egui::Stroke::new(1.5, c)).corner_radius(6.0).inner_margin(egui::Margin::symmetric(8, 4)).show(ui, |ui| {
            ui.horizontal(|ui| {
                // Its grip: drag it onto another block in the same list to move it there.
                let grip = ui.add(egui::Label::new(egui::RichText::new("⠿").strong()).sense(egui::Sense::drag())).on_hover_text("Drag to move it");
                grip.dnd_set_drag_payload((id.to_string(), k));
                let field = |ui: &mut egui::Ui, s: &mut String, w: f32| ui.add(egui::TextEdit::singleline(s).desired_width(w)).changed();
                match b {
                    Block::Say { what } => {
                        ui.strong("say");
                        changed |= field(ui, what, 220.0);
                    }
                    Block::Set { name, to } => {
                        ui.strong("set");
                        changed |= field(ui, name, 110.0);
                        ui.label("to");
                        changed |= field(ui, to, 110.0);
                    }
                    Block::Change { name, by } => {
                        ui.strong("change");
                        changed |= field(ui, name, 110.0);
                        ui.label("by");
                        changed |= field(ui, by, 60.0);
                    }
                    Block::If { test, .. } => {
                        ui.strong("if");
                        changed |= field(ui, test, 220.0);
                    }
                    Block::Repeat { times, .. } => {
                        ui.strong("repeat");
                        changed |= field(ui, times, 50.0);
                        ui.label("times");
                    }
                    Block::Do { action, args } => {
                        ui.strong("do");
                        // Every game action, with what it's given; any other name can still be typed.
                        let known = hearth_game::scripting::ACTIONS.iter().find(|a| a.0 == action.trim());
                        egui::ComboBox::from_id_salt((id, k, "action")).selected_text(action.clone()).width(90.0).show_ui(ui, |ui| {
                            for (name, needs, does) in hearth_game::scripting::ACTIONS {
                                if ui.selectable_label(action.trim() == *name, *name).on_hover_text(format!("{does} (given {needs})")).clicked() {
                                    *action = name.to_string();
                                    changed = true;
                                }
                            }
                            ui.separator();
                            changed |= ui.add(egui::TextEdit::singleline(action).hint_text("or type one").desired_width(110.0)).changed();
                        });
                        ui.label("with");
                        changed |= ui.add(egui::TextEdit::singleline(args).desired_width(160.0).hint_text(known.map(|a| a.1).unwrap_or("values, with commas"))).changed();
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("x").on_hover_text("Take it out").clicked() {
                        edit = Some(Edit::Remove(k));
                    }
                    if k + 1 < n && ui.small_button("v").on_hover_text("Down").clicked() {
                        edit = Some(Edit::Down(k));
                    }
                    if k > 0 && ui.small_button("^").on_hover_text("Up").clicked() {
                        edit = Some(Edit::Up(k));
                    }
                });
            });
            match b {
                Block::If { then, otherwise, .. } => {
                    ui.indent(format!("{id}-{k}-then"), |ui| changed |= ui_blocks(ui, then, adding, &format!("{id}-{k}-then")));
                    ui.strong("else");
                    ui.indent(format!("{id}-{k}-else"), |ui| changed |= ui_blocks(ui, otherwise, adding, &format!("{id}-{k}-else")));
                }
                Block::Repeat { body, .. } => {
                    ui.indent(format!("{id}-{k}-body"), |ui| changed |= ui_blocks(ui, body, adding, &format!("{id}-{k}-body")));
                }
                _ => {}
            }
        });
        // A block dragged over this one: a line shows where it goes, and letting go puts it there (from this list,
        // or from another: then it goes in above this one).
        if let Some(p) = frame.response.dnd_hover_payload::<(String, usize)>() {
            let r = frame.response.rect;
            if p.0 == id && p.1 != k {
                let y = if p.1 < k { r.bottom() } else { r.top() };
                ui.painter().hline(r.x_range(), y, egui::Stroke::new(2.5, egui::Color32::from_rgb(0xF0, 0x8C, 0x3C)));
                if ui.input(|i| i.pointer.any_released()) {
                    edit = Some(Edit::Move(p.1, k));
                }
            } else if p.0 != id {
                ui.painter().hline(r.x_range(), r.top(), egui::Stroke::new(2.5, egui::Color32::from_rgb(0xF0, 0x8C, 0x3C)));
                if ui.input(|i| i.pointer.any_released()) {
                    ask_move(ui, (p.0.clone(), p.1), (id.to_string(), k));
                }
            }
        }
    }
    // While a block from another list is dragged: a place at the end of this one (so empty lists take blocks too).
    if egui::DragAndDrop::has_payload_of_type::<(String, usize)>(ui.ctx()) {
        let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width().min(260.0), 18.0), egui::Sense::hover());
        let from = egui::DragAndDrop::payload::<(String, usize)>(ui.ctx());
        let other = from.as_ref().is_some_and(|f| f.0 != id);
        let over = other && resp.contains_pointer();
        if other {
            ui.painter().rect_stroke(r, 4.0, egui::Stroke::new(1.0, if over { egui::Color32::from_rgb(0xF0, 0x8C, 0x3C) } else { egui::Color32::from_white_alpha(40) }), egui::StrokeKind::Inside);
            ui.painter().text(r.left_center() + egui::vec2(6.0, 0.0), egui::Align2::LEFT_CENTER, "drop here", egui::FontId::proportional(10.5), egui::Color32::from_white_alpha(110));
        }
        if over && ui.input(|i| i.pointer.any_released()) {
            if let Some(f) = from {
                ask_move(ui, (f.0.clone(), f.1), (id.to_string(), n));
            }
        }
    }
    match edit {
        Some(Edit::Move(from, to)) => {
            move_block(blocks, from, to);
            changed = true;
        }
        Some(Edit::Up(k)) => {
            blocks.swap(k, k - 1);
            changed = true;
        }
        Some(Edit::Down(k)) => {
            blocks.swap(k, k + 1);
            changed = true;
        }
        Some(Edit::Remove(k)) => {
            blocks.remove(k);
            changed = true;
        }
        None => {}
    }
    if let Some(kind) = adding {
        if ui.add(egui::Button::new(egui::RichText::new(format!("+ {kind} here")).small()).frame(false)).clicked() {
            blocks.push(new_block(kind));
            changed = true;
        }
    }
    changed
}

/// The Script blocks window.
pub struct Pane {
    pub folder: std::path::PathBuf,
    /// The blocks file open (`name.blocks.json`).
    pub open: Option<std::path::PathBuf>,
    pub blocks: Blocks,
    saved: Blocks,
    /// The kind of block picked in the palette (each list then has "+ here").
    pub adding: Option<&'static str>,
    pub try_line: String,
    pub output: Vec<String>,
    pub new_name: String,
}

pub fn list(folder: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut v: Vec<_> = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.to_string_lossy().ends_with(".blocks.json")).collect();
    v.sort();
    v
}

impl Pane {
    pub fn new(folder: &std::path::Path) -> Pane {
        let mut p = Pane { folder: folder.to_path_buf(), open: None, blocks: Blocks::default(), saved: Blocks::default(), adding: Some("Say"), try_line: "picked_up Gym key".into(), output: Vec::new(), new_name: "gym-door".into() };
        if let Some(f) = list(folder).into_iter().next() {
            p.open_file(&f);
        }
        p
    }

    pub fn open_file(&mut self, f: &std::path::Path) {
        match std::fs::read(f).map_err(|e| e.to_string()).and_then(|b| serde_json::from_slice::<Blocks>(&b).map_err(|e| e.to_string())) {
            Ok(b) => {
                self.saved = b.clone();
                self.blocks = b;
                self.open = Some(f.to_path_buf());
            }
            Err(e) => self.output.push(format!("can't open {}: {e} (it's left as it is)", f.display())),
        }
    }

    pub fn unsaved(&self) -> bool {
        self.blocks != self.saved
    }

    /// Saves the blocks and the script they make (both atomic).
    pub fn save(&mut self) -> Result<(), String> {
        let f = self.open.clone().ok_or("no blocks file is open")?;
        let json = serde_json::to_string_pretty(&self.blocks).map_err(|e| e.to_string())?;
        hearth_save::write_atomic(&f, json.as_bytes())?;
        let hs = std::path::PathBuf::from(f.to_string_lossy().trim_end_matches(".blocks.json").to_string() + ".hs");
        hearth_save::write_atomic(&hs, self.blocks.script().as_bytes())?;
        self.saved = self.blocks.clone();
        Ok(())
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        let files = list(&self.folder);
        let mut pick = None;
        ui.horizontal_top(|ui| {
            // Files and the palette.
            ui.vertical(|ui| {
                ui.set_width(170.0);
                ui.strong("Block scripts");
                for f in &files {
                    let name = f.file_name().map(|n| n.to_string_lossy().trim_end_matches(".blocks.json").to_string()).unwrap_or_default();
                    if ui.selectable_label(self.open.as_deref() == Some(f.as_path()), name).clicked() {
                        pick = Some(f.clone());
                    }
                }
                ui.add(egui::TextEdit::singleline(&mut self.new_name).desired_width(160.0));
                if ui.button("New block script").clicked() {
                    let f = self.folder.join(format!("{}.blocks.json", self.new_name.trim()));
                    if f.exists() {
                        self.output.push(format!("{} is already there", f.display()));
                    } else {
                        self.open = Some(f.clone());
                        self.blocks = Blocks::example();
                        self.saved = Blocks::default();
                        match self.save() {
                            Ok(()) => pick = Some(f),
                            Err(e) => self.output.push(e),
                        }
                    }
                }
                ui.separator();
                ui.strong("Blocks");
                ui.weak("Pick one, then + where it goes");
                for (k, c) in KINDS {
                    let col = egui::Color32::from_rgb(c[0], c[1], c[2]);
                    let on = self.adding == Some(*k);
                    if ui.add(egui::Button::new(egui::RichText::new(*k).strong().color(egui::Color32::WHITE)).fill(if on { col } else { col.gamma_multiply(0.45) }).min_size(egui::vec2(150.0, 24.0))).clicked() {
                        self.adding = Some(k);
                    }
                }
                ui.weak("Text is text; =name or =sum uses a name");
            });
            ui.separator();
            // The stacks.
            ui.vertical(|ui| {
                if self.open.is_none() {
                    ui.weak("Pick or make a block script.");
                    return;
                }
                ui.horizontal(|ui| {
                    ui.strong(self.open.as_ref().and_then(|f| f.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
                    if self.unsaved() {
                        ui.weak("(not saved)");
                    }
                    if ui.add_enabled(self.unsaved(), egui::Button::new("Save")).on_hover_text("Saves the blocks and the Hearth Script they make").clicked() {
                        if let Err(e) = self.save() {
                            self.output.push(e);
                        }
                    }
                    if ui.button("+ When").clicked() {
                        self.blocks.stacks.push(Stack { when: "level_started".into(), with: String::new(), blocks: Vec::new() });
                    }
                });
                let adding = self.adding;
                let mut drop_stack = None;
                egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                    for (k, st) in self.blocks.stacks.iter_mut().enumerate() {
                        egui::Frame::new().fill(egui::Color32::from_rgb(0x2A, 0x22, 0x1A)).stroke(egui::Stroke::new(2.0, egui::Color32::from_rgb(0xF0, 0x8C, 0x3C))).corner_radius(8.0).inner_margin(8.0).show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("when").strong().color(egui::Color32::from_rgb(0xFF, 0xC0, 0x80)));
                                ui.add(egui::TextEdit::singleline(&mut st.when).desired_width(120.0));
                                ui.label("with");
                                ui.add(egui::TextEdit::singleline(&mut st.with).desired_width(80.0).hint_text("nothing"));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.small_button("x").on_hover_text("Take this When out").clicked() {
                                        drop_stack = Some(k);
                                    }
                                });
                            });
                            ui_blocks(ui, &mut st.blocks, adding, &format!("stack{k}"));
                        });
                        ui.add_space(6.0);
                    }
                });
                if let Some(k) = drop_stack {
                    self.blocks.stacks.remove(k);
                }
                // A block dragged into another list (asked for while drawing).
                if let Some(((fid, fk), (tid, tk))) = ui.ctx().data_mut(|d| d.remove_temp::<((String, usize), (String, usize))>(egui::Id::unique("hearth blocks move"))) {
                    if let Err(why) = move_between(&mut self.blocks.stacks, (&fid, fk), (&tid, tk)) {
                        self.output.push(format!("Not moved: {why}"));
                    }
                }
                // The script they make, checked; and trying it.
                let code = self.blocks.script();
                ui.collapsing("The Hearth Script these make", |ui| {
                    ui.label(egui::RichText::new(&code).monospace().size(11.0));
                });
                match crate::scripts::check(&code) {
                    Some((_, m)) => ui.colored_label(egui::Color32::from_rgb(0xFF, 0x9F, 0x8F), m),
                    None => ui.colored_label(egui::Color32::from_rgb(0x6E, 0xBE, 0x78), "It makes a script with no mistakes."),
                };
                ui.horizontal(|ui| {
                    ui.label("Try it:");
                    ui.add(egui::TextEdit::singleline(&mut self.try_line).desired_width(240.0));
                    if ui.button("Run").clicked() {
                        self.output.push(format!("> {}", self.try_line));
                        let out = crate::scripts::run("blocks", &code, &self.try_line);
                        self.output.extend(out);
                    }
                });
                for l in self.output.iter().rev().take(6).rev() {
                    ui.label(egui::RichText::new(l).monospace());
                }
            });
        });
        if let Some(f) = pick {
            if self.unsaved() {
                if let Err(e) = self.save() {
                    self.output.push(e);
                    return;
                }
            }
            self.open_file(&f);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dragged_block_lands_where_it_is_let_go() {
        let say = |w: &str| Block::Say { what: w.into() };
        let mut list = vec![say("a"), say("b"), say("c"), say("d")];
        move_block(&mut list, 0, 2);
        assert_eq!(list, vec![say("b"), say("c"), say("a"), say("d")], "down onto c: after it");
        move_block(&mut list, 3, 0);
        assert_eq!(list, vec![say("d"), say("b"), say("c"), say("a")], "up onto the first: before it");
        move_block(&mut list, 9, 0);
        move_block(&mut list, 1, 1);
        assert_eq!(list.len(), 4, "nothing lost");
    }

    #[test]
    fn a_block_moves_into_another_list_but_never_into_itself() {
        let say = |w: &str| Block::Say { what: w.into() };
        let mut stacks = vec![
            Stack { when: "a".into(), with: String::new(), blocks: vec![say("x"), Block::If { test: "t".into(), then: vec![say("in")], otherwise: Vec::new() }] },
            Stack { when: "b".into(), with: String::new(), blocks: vec![say("y")] },
        ];
        // x from the first When into the If's empty else (the If moves up one when x comes out).
        move_between(&mut stacks, ("stack0", 0), ("stack0-1-else", 0)).unwrap();
        let Block::If { otherwise, .. } = &stacks[0].blocks[0] else { panic!("{:?}", stacks[0].blocks) };
        assert_eq!(otherwise, &vec![say("x")]);
        // y from the second When into the If's then, first.
        move_between(&mut stacks, ("stack1", 0), ("stack0-0-then", 0)).unwrap();
        let Block::If { then, .. } = &stacks[0].blocks[0] else { panic!() };
        assert_eq!(then, &vec![say("y"), say("in")]);
        assert!(stacks[1].blocks.is_empty());
        // The If into its own then: refused, nothing lost.
        assert!(move_between(&mut stacks, ("stack0", 0), ("stack0-0-then", 1)).is_err());
        assert_eq!(stacks[0].blocks.len(), 1);
        assert!(list_at(&mut stacks, "stack0-0-body").is_none(), "an If has no body");
        assert!(move_between(&mut stacks, ("stack0", 5), ("stack1", 0)).is_err());
    }

    #[test]
    fn blocks_make_hearth_script_that_runs() {
        let b = Blocks::example();
        let code = b.script();
        assert!(code.contains("keep let found = 0"), "{code}");
        assert!(code.contains("when picked_up(item) {"));
        assert!(code.contains("unlock(\"Gym door\")"), "{code}");
        assert!(crate::scripts::check(&code).is_none(), "{code}\n{:?}", crate::scripts::check(&code));
        // unlock() isn't in the plain script engine (the game adds it), so try a version with say only.
        let mut b2 = b.clone();
        if let Block::If { then, .. } = &mut b2.stacks[0].blocks[1] {
            then.remove(0);
        }
        let out = crate::scripts::run("t.hs", &b2.script(), "picked_up Gym key");
        assert_eq!(out, ["the gym door clicks open"], "{}", b2.script());
        let json = serde_json::to_string(&b).unwrap();
        assert_eq!(serde_json::from_str::<Blocks>(&json).unwrap(), b);
        assert_eq!(value("Gym key"), "\"Gym key\"");
        assert_eq!(value("3"), "3");
        assert_eq!(value("=found + 1"), "found + 1");
        assert_eq!(value("item"), "\"item\"", "a word is text");
        assert_eq!(value("=item"), "item", "= makes it a name");
        assert_eq!(expr("found + 1"), "found + 1");
    }
}
