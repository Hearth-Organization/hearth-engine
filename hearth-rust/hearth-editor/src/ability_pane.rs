//! Abilities and combat (the anime RPG's fighting, Noclip's weapons): the project's abilities file as a tab. On the
//! left, its abilities, effects, combos and attributes; in the middle, the picked one to change (cost, cooldown,
//! tags, effects; an effect's modifiers, how long it lasts and stacks; a combo's moves with their windows drawn on
//! a timeline); on the right, what's wrong with the file in plain words and "Try it": the first combo played on a
//! training dummy with the book as it is now, its hits, the dummy's health and the hero's stamina drawn over time.
//! Every change is saved at once (atomically, with a backup), and a game that's playing picks it up.

use std::path::{Path, PathBuf};

use hearth_ability::combo::{COMBO, HIT};
use hearth_ability::{examples, AbilityDef, Arena, AttributeDef, Book, ComboDef, Cost, EffectDef, Event, Lasts, ModOp, Modifier, Stacking, Tag};

use crate::look;
use crate::Editor;

/// The lists on the left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Abilities,
    Effects,
    Combos,
    Attributes,
}

/// One frame of a trial fight.
#[derive(Clone, Debug, PartialEq)]
pub struct TrialFrame {
    pub health: f32,
    pub stamina: f32,
    pub hit_open: bool,
    pub combo_open: bool,
    pub landed: bool,
}

/// What "Try it" found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Trial {
    pub frames: Vec<TrialFrame>,
    /// What happened, in plain words, with the time.
    pub lines: Vec<String>,
}

/// Runs the combo from start to end on a training dummy a metre in front: each move pressed into the middle of
/// the move before's combo window, following its first link. Three seconds at 60 frames a second.
pub fn trial(book: &Book, combo: &str) -> Trial {
    let mut a = Arena::new(book.clone());
    let abilities: Vec<&str> = book.abilities.iter().map(|x| x.name.as_str()).collect();
    let hero = a.add("Hero", 1, &abilities, combo);
    let dummy = a.add("Dummy", 2, &[], "");
    if let Some(h) = a.fighter_mut(hero) {
        h.weapon = examples::sword();
        h.hurtboxes = examples::body();
    }
    if let Some(d) = a.fighter_mut(dummy) {
        d.hurtboxes = examples::body();
        d.position = glam::Vec3::new(0.0, 1.0, 0.0);
    }
    // When to press what: the first start link, then each move's first link in the middle of its combo window.
    let mut presses: Vec<(usize, String)> = Vec::new();
    if let Some(def) = book.combo(combo) {
        if let Some(first) = def.start.first() {
            presses.push((0, first.input.clone()));
            let mut at = 0.0f32;
            let mut k = def.find(&first.to);
            let mut guard = 0;
            while let Some(i) = k {
                guard += 1;
                if guard > 16 {
                    break;
                }
                let m = &def.moves[i];
                let (Some(w), Some(next)) = (m.windows.iter().find(|w| w.name == COMBO), m.next.first()) else { break };
                let press = at + (w.start + w.end) * 0.5;
                presses.push(((press * 60.0).round() as usize, next.input.clone()));
                at = (press * 60.0).round() / 60.0;
                k = def.find(&next.to);
            }
        }
    }
    let mut out = Trial::default();
    for f in 0..180usize {
        for (at, input) in &presses {
            if *at == f {
                a.press(hero, input);
            }
        }
        a.step(1.0 / 60.0);
        let t = (f + 1) as f32 / 60.0;
        let names = |id: u64| if id == hero { "Hero" } else { "Dummy" };
        for e in a.take_events() {
            let line = match e {
                Event::Combo { step, .. } => Some(format!("{t:.2} s  {step}")),
                Event::Hit { target, part, ability, .. } => Some(format!("{t:.2} s  {ability} hits the {} ({part})", names(target).to_lowercase())),
                Event::Refused { why, .. } => Some(format!("{t:.2} s  refused: {why}")),
                Event::Changed { actor, attribute, by, now, .. } if actor == dummy => Some(format!("{t:.2} s  dummy {attribute} {by:+.0} → {now:.0}")),
                Event::EffectOn { actor, effect, .. } if actor == dummy && book.effect(&effect).is_some_and(|d| d.lasts != Lasts::Instant) => Some(format!("{t:.2} s  dummy: {effect}")),
                Event::Died { actor, .. } => Some(format!("{t:.2} s  {} is down", names(actor))),
                _ => None,
            };
            out.lines.extend(line);
        }
        let h = a.fighter(hero);
        out.frames.push(TrialFrame {
            health: a.fighter(dummy).map(|d| d.system.attributes.get("health")).unwrap_or(0.0),
            stamina: h.map(|h| h.system.attributes.get("stamina")).unwrap_or(0.0),
            hit_open: h.is_some_and(|h| h.runner.is_open(HIT)),
            combo_open: h.is_some_and(|h| h.runner.is_open(COMBO)),
            landed: !a.hits.is_empty(),
        });
    }
    out
}

/// The Abilities and combat tab.
pub struct AbilityPane {
    pub file: PathBuf,
    pub book: Book,
    /// Why the file couldn't be read (nothing is saved over it then).
    pub problem: Option<String>,
    pub section: Section,
    /// The picked item in the section's list.
    pub picked: usize,
    pub trial: Option<Trial>,
    /// What happened on the last save.
    pub saved: Option<Result<(), String>>,
}

impl AbilityPane {
    /// Opens the project's abilities file (a new project's starts with the example: the sword and the rifle).
    pub fn open(project: &Path) -> AbilityPane {
        let file = project.join("abilities.json");
        let (book, problem) = if file.is_file() || hearth_save::backup_path(&file).is_file() {
            match Book::load(&file) {
                Ok(b) => (b, None),
                Err(e) => (Book::default(), Some(format!("{e}. Nothing will be saved over it: fix or move it, then open this again."))),
            }
        } else {
            (examples::book(), None)
        };
        AbilityPane { file, book, problem, section: Section::Abilities, picked: 0, trial: None, saved: None }
    }

    /// The names in the picked section's list.
    pub fn names(&self) -> Vec<String> {
        match self.section {
            Section::Abilities => self.book.abilities.iter().map(|a| a.name.clone()).collect(),
            Section::Effects => self.book.effects.iter().map(|e| e.name.clone()).collect(),
            Section::Combos => self.book.combos.iter().map(|c| c.name.clone()).collect(),
            Section::Attributes => self.book.attributes.iter().map(|a| a.name.clone()).collect(),
        }
    }

    /// Adds a new item to the section ("New ability 2") and picks it.
    pub fn add(&mut self) {
        let names = self.names();
        let base = match self.section {
            Section::Abilities => "New ability",
            Section::Effects => "New effect",
            Section::Combos => "New combo",
            Section::Attributes => "new_attribute",
        };
        let mut name = base.to_string();
        let mut n = 2;
        while names.contains(&name) {
            name = format!("{base} {n}");
            n += 1;
        }
        match self.section {
            Section::Abilities => self.book.abilities.push(AbilityDef { name, ..AbilityDef::default() }),
            Section::Effects => self.book.effects.push(EffectDef { name, ..EffectDef::default() }),
            Section::Combos => self.book.combos.push(ComboDef { name, ..ComboDef::default() }),
            Section::Attributes => self.book.attributes.push(AttributeDef::new(&name.replace(' ', "_"), 0.0)),
        }
        self.picked = self.names().len() - 1;
    }

    /// Takes the picked item out.
    pub fn remove_picked(&mut self) {
        let k = self.picked;
        match self.section {
            Section::Abilities if k < self.book.abilities.len() => drop(self.book.abilities.remove(k)),
            Section::Effects if k < self.book.effects.len() => drop(self.book.effects.remove(k)),
            Section::Combos if k < self.book.combos.len() => drop(self.book.combos.remove(k)),
            Section::Attributes if k < self.book.attributes.len() => drop(self.book.attributes.remove(k)),
            _ => {}
        }
        self.picked = self.picked.min(self.names().len().saturating_sub(1));
    }

    /// Saves the book (never over a file that couldn't be read).
    pub fn save(&mut self) {
        self.saved = Some(if self.problem.is_some() { Err("not saved: the file couldn't be read".into()) } else { self.book.save(&self.file) });
    }

    /// Runs "Try it" on the first combo.
    pub fn try_it(&mut self) {
        let combo = self.book.combos.first().map(|c| c.name.clone()).unwrap_or_default();
        self.trial = Some(trial(&self.book, &combo));
    }
}

/// A list of names typed with commas between ("Burn, Stagger"). Kept as typed while it has the focus.
fn names_field(ui: &mut egui::Ui, salt: impl std::hash::Hash + std::fmt::Debug, hint: &str, values: &mut Vec<String>) -> bool {
    let id = ui.make_persistent_id(salt);
    let mut text: String = ui.data_mut(|d| d.get_temp::<String>(id)).unwrap_or_else(|| values.join(", "));
    let r = ui.add(egui::TextEdit::singleline(&mut text).hint_text(hint).desired_width(ui.available_width().min(420.0)));
    let mut changed = false;
    if r.changed() {
        *values = text.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
        changed = true;
    }
    if r.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, text));
    } else {
        ui.data_mut(|d| d.remove::<String>(id));
    }
    changed
}

fn tags_field(ui: &mut egui::Ui, salt: impl std::hash::Hash + std::fmt::Debug, hint: &str, tags: &mut Vec<Tag>) -> bool {
    let mut names: Vec<String> = tags.iter().map(|t| t.to_string()).collect();
    if names_field(ui, salt, hint, &mut names) {
        *tags = names.iter().map(|n| Tag::new(n)).collect();
        true
    } else {
        false
    }
}

fn row(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui) -> bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.add_sized([150.0, 22.0], egui::Label::new(egui::RichText::new(label).color(look::DIM)));
        changed = add(ui);
    });
    changed
}

fn seconds(ui: &mut egui::Ui, v: &mut f32, most: f32) -> bool {
    crate::finished(&ui.add(egui::DragValue::new(v).range(0.0..=most).speed(0.01).suffix(" s")))
}

fn pick_name(ui: &mut egui::Ui, salt: impl std::hash::Hash + std::fmt::Debug, value: &mut String, choices: &[String]) -> bool {
    let mut changed = false;
    egui::ComboBox::from_id_salt(salt).selected_text(if value.is_empty() { "(none)".to_string() } else { value.clone() }).show_ui(ui, |ui| {
        for c in choices {
            if ui.selectable_label(value == c, c).clicked() {
                *value = c.clone();
                changed = true;
            }
        }
    });
    changed
}

fn ability_card(ui: &mut egui::Ui, a: &mut AbilityDef, attributes: &[String], effects: &[String]) -> bool {
    let mut ch = false;
    ch |= row(ui, "Name", |ui| ui.text_edit_singleline(&mut a.name).changed());
    ch |= row(ui, "What it is (tags)", |ui| tags_field(ui, ("ab tags", &a.name), "Ability.Attack.Light", &mut a.tags));
    ch |= row(ui, "Cooldown", |ui| seconds(ui, &mut a.cooldown, 600.0));
    ch |= row(ui, "Runs for", |ui| seconds(ui, &mut a.active_for, 60.0));
    ui.add_space(6.0);
    ui.label(look::heading("Cost", 14.0));
    let mut gone = None;
    for (k, c) in a.cost.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            ch |= pick_name(ui, ("cost attr", k), &mut c.attribute, attributes);
            ch |= crate::finished(&ui.add(egui::DragValue::new(&mut c.amount).range(0.0..=10_000.0).speed(0.5)));
            if ui.small_button("Remove").clicked() {
                gone = Some(k);
            }
        });
    }
    if let Some(k) = gone {
        a.cost.remove(k);
        ch = true;
    }
    if ui.small_button("Add a cost").clicked() {
        a.cost.push(Cost { attribute: attributes.iter().find(|n| *n == "stamina").or(attributes.first()).cloned().unwrap_or_default(), amount: 10.0 });
        ch = true;
    }
    ui.add_space(6.0);
    ui.label(look::heading("Tags", 14.0));
    ch |= row(ui, "Needs", |ui| tags_field(ui, ("ab all", &a.name), "State.Armed", &mut a.require.all));
    ch |= row(ui, "Not while", |ui| tags_field(ui, ("ab none", &a.name), "State.Stunned, State.Dead", &mut a.require.none));
    ch |= row(ui, "Gives while running", |ui| tags_field(ui, ("ab grant", &a.name), "State.Attacking", &mut a.grant_tags));
    ch |= row(ui, "Cancels", |ui| tags_field(ui, ("ab cancels", &a.name), "Ability.Attack", &mut a.cancels));
    ch |= row(ui, "Waits for", |ui| tags_field(ui, ("ab blocked", &a.name), "Ability.Attack", &mut a.blocked_by));
    ui.add_space(6.0);
    ui.label(look::heading("Effects", 14.0));
    let hint = effects.iter().take(2).cloned().collect::<Vec<_>>().join(", ");
    ch |= row(ui, "On its user", |ui| names_field(ui, ("ab self", &a.name), &hint, &mut a.self_effects));
    ch |= row(ui, "When it ends", |ui| names_field(ui, ("ab end", &a.name), &hint, &mut a.end_effects));
    ch |= row(ui, "On what it hits", |ui| names_field(ui, ("ab hit", &a.name), &hint, &mut a.hit_effects));
    let mut scale = a.scale_by.clone();
    if row(ui, "Hits scaled by", |ui| pick_name(ui, "ab scale", &mut scale, attributes)) {
        a.scale_by = scale;
        ch = true;
    }
    ch
}

fn effect_card(ui: &mut egui::Ui, e: &mut EffectDef, attributes: &[String]) -> bool {
    let mut ch = false;
    ch |= row(ui, "Name", |ui| ui.text_edit_singleline(&mut e.name).changed());
    let kind = match e.lasts {
        Lasts::Instant => 0,
        Lasts::Seconds(_) => 1,
        Lasts::Forever => 2,
    };
    let mut pick = kind;
    row(ui, "Lasts", |ui| {
        ui.selectable_value(&mut pick, 0, "Once, now");
        ui.selectable_value(&mut pick, 1, "A while");
        ui.selectable_value(&mut pick, 2, "Until taken off");
        false
    });
    if pick != kind {
        e.lasts = match pick {
            0 => Lasts::Instant,
            1 => Lasts::Seconds(3.0),
            _ => Lasts::Forever,
        };
        ch = true;
    }
    if let Lasts::Seconds(s) = &mut e.lasts {
        ch |= row(ui, "For", |ui| seconds(ui, s, 3600.0));
    }
    if e.lasts != Lasts::Instant {
        ch |= row(ui, "Every (periodic)", |ui| seconds(ui, &mut e.period, 60.0));
        row(ui, "Again while on", |ui| {
            let mut c = false;
            for (s, n) in [(Stacking::Refresh, "Starts again"), (Stacking::Stack, "Adds a stack"), (Stacking::Separate, "Another one")] {
                c |= ui.selectable_value(&mut e.stacking, s, n).changed();
            }
            ch |= c;
            c
        });
        if e.stacking == Stacking::Stack {
            ch |= row(ui, "Most stacks", |ui| crate::finished(&ui.add(egui::DragValue::new(&mut e.max_stacks).range(1..=99))));
        }
    }
    ui.add_space(6.0);
    ui.label(look::heading("Changes", 14.0));
    let mut gone = None;
    for (k, m) in e.modifiers.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            ch |= pick_name(ui, ("mod attr", k), &mut m.attribute, attributes);
            for (op, n) in [(ModOp::Add, "add"), (ModOp::Multiply, "times"), (ModOp::Override, "set to")] {
                ch |= ui.selectable_value(&mut m.op, op, n).changed();
            }
            ch |= crate::finished(&ui.add(egui::DragValue::new(&mut m.value).speed(0.1)));
            if ui.small_button("Remove").clicked() {
                gone = Some(k);
            }
        });
    }
    if let Some(k) = gone {
        e.modifiers.remove(k);
        ch = true;
    }
    if ui.small_button("Add a change").clicked() {
        e.modifiers.push(Modifier::add(attributes.iter().find(|n| *n == "health").or(attributes.first()).map(|s| s.as_str()).unwrap_or("health"), -10.0));
        ch = true;
    }
    ui.add_space(6.0);
    ui.label(look::heading("Tags", 14.0));
    ch |= row(ui, "Gives", |ui| tags_field(ui, ("ef grant", &e.name), "State.Stunned", &mut e.grant_tags));
    ch |= row(ui, "Doesn't land on", |ui| tags_field(ui, ("ef none", &e.name), "State.Invulnerable", &mut e.require.none));
    ch |= row(ui, "Takes off", |ui| tags_field(ui, ("ef removes", &e.name), "State.Poisoned", &mut e.removes));
    ch
}

/// A combo's moves on one timeline each: the clip's length, its hit window (red), its combo window (blue), its
/// other windows (grey), and where each press leads.
fn combo_timeline(ui: &mut egui::Ui, c: &ComboDef) {
    let longest = c.moves.iter().map(|m| m.length).fold(0.5f32, f32::max);
    let w = ui.available_width().min(760.0);
    for m in &c.moves {
        let (r, _) = ui.allocate_exact_size(egui::vec2(w, 34.0), egui::Sense::hover());
        let p = ui.painter();
        let label_w = 120.0;
        p.text(r.left_center(), egui::Align2::LEFT_CENTER, &m.name, egui::FontId::proportional(13.0), look::TEXT);
        let span = (r.width() - label_w - 150.0).max(80.0);
        let x = |t: f32| r.left() + label_w + span * (t / longest).clamp(0.0, 1.0);
        let bar = egui::Rect::from_min_max(egui::pos2(x(0.0), r.top() + 6.0), egui::pos2(x(m.length), r.bottom() - 6.0));
        p.rect_filled(bar, egui::CornerRadius::same(5), look::RAISED);
        for win in &m.windows {
            let colour = match win.name.as_str() {
                HIT => egui::Color32::from_rgb(0xE6, 0x46, 0x3C),
                COMBO => egui::Color32::from_rgb(0x46, 0x82, 0xF0),
                _ => egui::Color32::from_gray(90),
            };
            let (top, bottom) = match win.name.as_str() {
                HIT => (bar.top(), bar.center().y),
                COMBO => (bar.center().y, bar.bottom()),
                _ => (bar.bottom() - 3.0, bar.bottom()),
            };
            let wr = egui::Rect::from_min_max(egui::pos2(x(win.start), top), egui::pos2(x(win.end).max(x(win.start) + 2.0), bottom));
            p.rect_filled(wr, egui::CornerRadius::same(3), colour);
        }
        let next: Vec<String> = m.next.iter().map(|l| format!("{} → {}", l.input, l.to)).collect();
        p.text(egui::pos2(x(longest) + 10.0, r.center().y), egui::Align2::LEFT_CENTER, next.join(", "), egui::FontId::proportional(11.5), look::DIM);
    }
}

fn combo_card(ui: &mut egui::Ui, c: &mut ComboDef, abilities: &[String]) -> bool {
    let mut ch = false;
    ch |= row(ui, "Name", |ui| ui.text_edit_singleline(&mut c.name).changed());
    ch |= row(ui, "Press remembered for", |ui| seconds(ui, &mut c.buffer, 1.0));
    ui.add_space(6.0);
    combo_timeline(ui, c);
    ui.add_space(6.0);
    let moves: Vec<String> = c.moves.iter().map(|m| m.name.clone()).collect();
    ui.label(look::heading("From standing", 14.0));
    for (k, l) in c.start.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            ch |= ui.add(egui::TextEdit::singleline(&mut l.input).desired_width(80.0)).changed();
            ui.label("→");
            ch |= pick_name(ui, ("start to", k), &mut l.to, &moves);
        });
    }
    for (k, m) in c.moves.iter_mut().enumerate() {
        egui::CollapsingHeader::new(format!("{} ({:.2} s)", m.name, m.length)).id_salt(("move", k)).show(ui, |ui| {
            ch |= row(ui, "Name", |ui| ui.text_edit_singleline(&mut m.name).changed());
            ch |= row(ui, "Ability", |ui| pick_name(ui, ("move ability", k), &mut m.ability, abilities));
            ch |= row(ui, "Clip", |ui| ui.text_edit_singleline(&mut m.clip).changed());
            ch |= row(ui, "Length", |ui| seconds(ui, &mut m.length, 10.0));
            for w in m.windows.iter_mut() {
                ui.horizontal(|ui| {
                    ch |= ui.add(egui::TextEdit::singleline(&mut w.name).desired_width(80.0)).changed();
                    ch |= crate::finished(&ui.add(egui::DragValue::new(&mut w.start).range(0.0..=10.0).speed(0.01).prefix("from ").suffix(" s")));
                    ch |= crate::finished(&ui.add(egui::DragValue::new(&mut w.end).range(0.0..=10.0).speed(0.01).prefix("to ").suffix(" s")));
                });
            }
            if ui.small_button("Add a window").clicked() {
                m.windows.push(hearth_ability::combo::Window::new(HIT, 0.1, 0.2));
                ch = true;
            }
            for (j, l) in m.next.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ch |= ui.add(egui::TextEdit::singleline(&mut l.input).desired_width(80.0)).changed();
                    ui.label("→");
                    ch |= pick_name(ui, ("next to", k, j), &mut l.to, &moves);
                });
            }
            if ui.small_button("Add a next move").clicked() {
                m.next.push(hearth_ability::combo::Link::new("light", moves.first().map(|s| s.as_str()).unwrap_or("")));
                ch = true;
            }
        });
    }
    if ui.small_button("Add a move").clicked() {
        let n = c.moves.len() + 1;
        c.moves.push(hearth_ability::combo::Move {
            name: format!("Move {n}"),
            length: 0.6,
            windows: vec![hearth_ability::combo::Window::new(HIT, 0.12, 0.26), hearth_ability::combo::Window::new(COMBO, 0.26, 0.5)],
            ..Default::default()
        });
        ch = true;
    }
    ch
}

fn attribute_card(ui: &mut egui::Ui, a: &mut AttributeDef, others: &[String]) -> bool {
    let mut ch = false;
    ch |= row(ui, "Name", |ui| ui.text_edit_singleline(&mut a.name).changed());
    ch |= row(ui, "Starts at", |ui| crate::finished(&ui.add(egui::DragValue::new(&mut a.base).speed(0.5))));
    ch |= row(ui, "Lowest", |ui| crate::finished(&ui.add(egui::DragValue::new(&mut a.min).speed(0.5))));
    let mut capped = a.max.is_some();
    if row(ui, "Has a top", |ui| ui.checkbox(&mut capped, "").changed()) {
        a.max = capped.then_some(a.base.max(1.0));
        ch = true;
    }
    if let Some(m) = &mut a.max {
        ch |= row(ui, "Top", |ui| crate::finished(&ui.add(egui::DragValue::new(m).speed(0.5))));
    }
    let mut from = a.max_from.clone();
    let mut choices = vec![String::new()];
    choices.extend(others.iter().filter(|o| **o != a.name).cloned());
    if row(ui, "Never above", |ui| pick_name(ui, "max from", &mut from, &choices)) {
        a.max_from = from;
        ch = true;
    }
    ch
}

/// The trial's picture: the windows (red hit, blue combo), hits (white), the dummy's health (green) and the
/// hero's stamina (yellow).
fn trial_graph(ui: &mut egui::Ui, t: &Trial) {
    let w = ui.available_width().max(200.0);
    let (r, _) = ui.allocate_exact_size(egui::vec2(w, 150.0), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(r, egui::CornerRadius::same(8), look::BACK);
    let n = t.frames.len().max(1) as f32;
    let col = r.width() / n;
    let y = |v: f32| r.bottom() - 6.0 - (v / 100.0).clamp(0.0, 1.0) * (r.height() - 40.0);
    for (k, f) in t.frames.iter().enumerate() {
        let x = r.left() + k as f32 * col;
        if f.hit_open {
            p.rect_filled(egui::Rect::from_min_size(egui::pos2(x, r.top() + 6.0), egui::vec2(col + 0.5, 10.0)), egui::CornerRadius::ZERO, egui::Color32::from_rgb(0xE6, 0x46, 0x3C));
        }
        if f.combo_open {
            p.rect_filled(egui::Rect::from_min_size(egui::pos2(x, r.top() + 18.0), egui::vec2(col + 0.5, 10.0)), egui::CornerRadius::ZERO, egui::Color32::from_rgb(0x46, 0x82, 0xF0));
        }
        if f.landed {
            p.line_segment([egui::pos2(x, r.top() + 4.0), egui::pos2(x, r.bottom() - 4.0)], egui::Stroke::new(1.5, egui::Color32::WHITE));
        }
        if k > 0 {
            let b = &t.frames[k - 1];
            p.line_segment([egui::pos2(x - col, y(b.health)), egui::pos2(x, y(f.health))], egui::Stroke::new(2.0, look::GOOD));
            p.line_segment([egui::pos2(x - col, y(b.stamina)), egui::pos2(x, y(f.stamina))], egui::Stroke::new(2.0, egui::Color32::from_rgb(0xF0, 0xC8, 0x3C)));
        }
    }
}

impl Editor {
    pub(crate) fn ability_box(&mut self, ui: &mut egui::Ui) {
        let Some(mut pane) = self.ability_pane.take() else { return };
        let mut close = false;
        let mut changed = false;
        if crate::tabs::shown(ui.ctx(), "Abilities") {
            crate::tabs::place(ui.ctx(), egui::Window::new("Abilities").title_bar(false).default_size([1500.0, 860.0]).fade_in(false), "Abilities").show(ui.ctx(), |ui| {
                crate::tabs::fill(ui);
                ui.horizontal(|ui| {
                    let _ = look::flame_tile(ui, 30.0);
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new("Abilities and combat").color(look::TEXT).strong());
                        ui.label(egui::RichText::new(format!("Attributes, effects, abilities and combos · {}", pane.file.display())).color(look::DIM).small());
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(look::pill_button("Close")).clicked() {
                            close = true;
                        }
                        if ui.add(look::ember_button("Try it")).on_hover_text("The first combo on a training dummy, with the book as it is now").clicked() {
                            pane.try_it();
                        }
                        match &pane.saved {
                            Some(Ok(())) => {
                                let _ = look::chip(ui, "Saved", look::GOOD);
                            }
                            Some(Err(e)) => {
                                ui.colored_label(look::BAD, e);
                            }
                            None => {}
                        }
                    });
                });
                if let Some(p) = &pane.problem {
                    ui.colored_label(look::BAD, p);
                }
                ui.add_space(8.0);
                ui.horizontal_top(|ui| {
                    // The lists.
                    look::card().show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(230.0);
                            ui.set_min_height(700.0);
                            for (s, n) in [(Section::Abilities, "Abilities"), (Section::Effects, "Effects"), (Section::Combos, "Combos"), (Section::Attributes, "Attributes")] {
                                if ui.selectable_label(pane.section == s, n).clicked() && pane.section != s {
                                    pane.section = s;
                                    pane.picked = 0;
                                }
                            }
                            ui.separator();
                            egui::ScrollArea::vertical().id_salt("ability list").max_height(520.0).show(ui, |ui| {
                                for (k, n) in pane.names().iter().enumerate() {
                                    if ui.selectable_label(pane.picked == k, n).clicked() {
                                        pane.picked = k;
                                    }
                                }
                            });
                            ui.separator();
                            ui.horizontal(|ui| {
                                if ui.add(look::pill_button("New")).clicked() {
                                    pane.add();
                                    changed = true;
                                }
                                let can = !pane.names().is_empty();
                                if ui.add_enabled(can, look::pill_button("Remove")).on_disabled_hover_text("Nothing to remove here").clicked() {
                                    pane.remove_picked();
                                    changed = true;
                                }
                            });
                        });
                    });
                    // The picked one.
                    let wide = (ui.available_width() - 420.0).max(420.0);
                    look::card().show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(wide);
                            ui.set_min_height(700.0);
                            let attributes: Vec<String> = pane.book.attributes.iter().map(|a| a.name.clone()).collect();
                            let effects: Vec<String> = pane.book.effects.iter().map(|e| e.name.clone()).collect();
                            let abilities: Vec<String> = pane.book.abilities.iter().map(|a| a.name.clone()).collect();
                            let k = pane.picked;
                            egui::ScrollArea::vertical().id_salt("ability card").show(ui, |ui| {
                                let empty = |ui: &mut egui::Ui| {
                                    ui.label(egui::RichText::new("Nothing here yet: New adds one.").color(look::DIM));
                                };
                                match pane.section {
                                    Section::Abilities => match pane.book.abilities.get_mut(k) {
                                        Some(a) => changed |= ability_card(ui, a, &attributes, &effects),
                                        None => empty(ui),
                                    },
                                    Section::Effects => match pane.book.effects.get_mut(k) {
                                        Some(e) => changed |= effect_card(ui, e, &attributes),
                                        None => empty(ui),
                                    },
                                    Section::Combos => match pane.book.combos.get_mut(k) {
                                        Some(c) => changed |= combo_card(ui, c, &abilities),
                                        None => empty(ui),
                                    },
                                    Section::Attributes => match pane.book.attributes.get_mut(k) {
                                        Some(a) => changed |= attribute_card(ui, a, &attributes),
                                        None => empty(ui),
                                    },
                                }
                            });
                        });
                    });
                    // What's wrong, and Try it.
                    look::card().show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(360.0);
                            ui.set_min_height(700.0);
                            ui.label(look::heading("Problems", 15.0));
                            let problems = pane.book.problems();
                            if problems.is_empty() {
                                let _ = look::chip(ui, "None: everything points somewhere", look::GOOD);
                            }
                            for p in problems.iter().take(12) {
                                ui.colored_label(look::BAD, p);
                            }
                            ui.add_space(10.0);
                            ui.label(look::heading("Try it", 15.0));
                            match &pane.trial {
                                Some(t) => {
                                    trial_graph(ui, t);
                                    ui.label(egui::RichText::new("Red: hit window · blue: combo window · white: a hit · green: the dummy's health · yellow: stamina").color(look::FAINT).small());
                                    egui::ScrollArea::vertical().id_salt("trial lines").max_height(300.0).show(ui, |ui| {
                                        for l in &t.lines {
                                            ui.label(egui::RichText::new(l).color(look::SOFT).monospace());
                                        }
                                    });
                                }
                                None => {
                                    ui.label(egui::RichText::new("Try it plays the first combo on a training dummy a metre away and shows what happened.").color(look::DIM));
                                }
                            }
                        });
                    });
                });
            });
        }
        if changed {
            pane.save();
            if pane.trial.is_some() {
                pane.try_it();
            }
        }
        if !close {
            self.ability_pane = Some(pane);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trying_the_example_combo_lands_every_hit() {
        let t = trial(&examples::book(), "Sword");
        let steps: Vec<&String> = t.lines.iter().filter(|l| l.ends_with("Slash 1") || l.ends_with("Slash 2") || l.ends_with("Slash 3") || l.ends_with("Finisher")).collect();
        assert_eq!(steps.len(), 4, "{:#?}", t.lines);
        assert_eq!(t.lines.iter().filter(|l| l.contains("hits the dummy")).count(), 4, "{:#?}", t.lines);
        assert_eq!(t.frames.last().unwrap().health, 100.0 - 12.0 * 3.0 - 30.0);
        assert!(t.frames.iter().any(|f| f.hit_open) && t.frames.iter().any(|f| f.combo_open));
    }

    #[test]
    fn new_items_get_their_own_names_and_a_broken_file_is_never_saved_over() {
        let dir = std::env::temp_dir().join(format!("hearth-ability-pane-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut p = AbilityPane::open(&dir);
        assert!(p.book.ability("Light slash").is_some(), "a new project starts with the example");
        p.add();
        p.add();
        assert_eq!(p.names()[p.picked], "New ability 2");
        p.remove_picked();
        assert_eq!(p.names().last().map(|s| s.as_str()), Some("New ability"));
        p.save();
        assert_eq!(p.saved, Some(Ok(())));
        assert!(Book::load(&dir.join("abilities.json")).unwrap().ability("New ability").is_some());
        std::fs::write(dir.join("abilities.json"), "{ broken").unwrap();
        std::fs::remove_file(hearth_save::backup_path(&dir.join("abilities.json"))).ok();
        let mut q = AbilityPane::open(&dir);
        assert!(q.problem.is_some());
        q.save();
        assert!(matches!(q.saved, Some(Err(_))));
        assert_eq!(std::fs::read_to_string(dir.join("abilities.json")).unwrap(), "{ broken", "untouched");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
