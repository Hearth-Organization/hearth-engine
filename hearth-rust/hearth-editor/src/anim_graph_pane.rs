//! The Animation graph window (EMotionFX's anim graph editor): the chosen model's states as boxes and its rules as
//! arrows between them. Drag a box to place it; click a box or an arrow's dot to change it; the state it's in now
//! glows while playing, and its values can be tried there. Each finished change is one Undo.

use hearth_game::anim_graph::{GraphRule, GraphState};
use hearth_game::{AnimGraph, ModelNodes};
use hearth_world::{Entity, Name};

use crate::Editor;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Picked {
    Nothing,
    State(usize),
    Rule(usize),
}

pub struct AnimGraphPane {
    pub entity: Entity,
    pub picked: Picked,
    /// A value being added: its name.
    pub new_value: String,
}

const BOX: egui::Vec2 = egui::vec2(130.0, 46.0);

/// A graph made from a model's clips: a state for each, in a row, the first one where it starts.
pub fn from_clips(clips: &[String]) -> AnimGraph {
    let states = clips.iter().enumerate().map(|(k, c)| GraphState { name: c.clone(), clip: c.clone(), at: [30.0 + (k % 4) as f32 * 170.0, 40.0 + (k / 4) as f32 * 110.0], ..GraphState::default() }).collect();
    AnimGraph { states, ..AnimGraph::default() }
}

/// Renames a state, and every rule that names it.
pub fn rename(g: &mut AnimGraph, k: usize, to: &str) {
    let Some(old) = g.states.get(k).map(|s| s.name.clone()) else { return };
    g.states[k].name = to.to_string();
    for r in &mut g.rules {
        for end in [&mut r.from, &mut r.to] {
            if *end == old {
                *end = to.to_string();
            }
        }
    }
}

/// Takes a state away, and the rules to and from it.
pub fn remove_state(g: &mut AnimGraph, k: usize) {
    if k >= g.states.len() {
        return;
    }
    let name = g.states.remove(k).name;
    g.rules.retain(|r| r.from != name && r.to != name);
}

/// A name not used yet ("State", "State 2", ...).
pub fn free_name(g: &AnimGraph, base: &str) -> String {
    (1..).map(|n| if n == 1 { base.to_string() } else { format!("{base} {n}") }).find(|n| g.states.iter().all(|s| &s.name != n)).unwrap_or_default()
}

impl Editor {
    pub(crate) fn anim_graph_box(&mut self, ui: &mut egui::Ui) {
        let Some(mut pane) = self.anim_graph.take() else { return };
        let e = pane.entity;
        if !self.game.world.is_alive(e) {
            return;
        }
        let clips: Vec<String> = self.game.world.get::<ModelNodes>(e).map(|n| n.clips.iter().map(|c| c.name.clone()).collect()).unwrap_or_default();
        let mut g = self.game.world.get::<AnimGraph>(e).cloned().unwrap_or_else(|| from_clips(&clips));
        let had = self.game.world.has::<AnimGraph>(e);
        let name = self.game.world.get::<Name>(e).map(|n| n.0.clone()).unwrap_or_else(|| "model".into());
        let playing = self.playing.is_some();
        let (mut changed, mut finished) = (!had, !had);
        let mut open = true;
        if crate::tabs::shown(ui.ctx(), format!("Animation graph: {name}")) {
            crate::tabs::place(ui.ctx(), egui::Window::new(format!("Animation graph: {name}")).open(&mut open).default_size([860.0, 480.0]).fade_in(false), format!("Animation graph: {name}")).show(ui.ctx(), |ui| {
                crate::tabs::fill(ui);
                ui.horizontal_top(|ui| {
                    // The boxes and arrows.
                    let (rect, back) = ui.allocate_exact_size(egui::vec2(560.0, 420.0), egui::Sense::click());
                    let painter = ui.painter().with_clip_rect(rect);
                    painter.rect_filled(rect, 6.0, egui::Color32::from_gray(22));
                    if back.clicked() {
                        pane.picked = Picked::Nothing;
                    }
                    let middle = |s: &GraphState| rect.min + egui::vec2(s.at[0], s.at[1]) + BOX / 2.0;
                    for (k, r) in g.rules.iter().enumerate() {
                        let to = g.state(&r.to).map(&middle);
                        let from = if r.from == "*" { to.map(|t| t + egui::vec2(0.0, -BOX.y)) } else { g.state(&r.from).map(&middle) };
                        let (Some(a), Some(b)) = (from, to) else { continue };
                        // Two-way pairs side by side, not on top of each other.
                        let side = (b - a).normalized().rot90() * 6.0;
                        let (a, b) = (a + side, b + side);
                        let tip = b - (b - a).normalized() * (BOX.y * 0.6);
                        let on = pane.picked == Picked::Rule(k);
                        let colour = if on { egui::Color32::from_rgb(0xF0, 0x8C, 0x3C) } else { egui::Color32::from_gray(150) };
                        painter.arrow(a, tip - a, egui::Stroke::new(if on { 3.0 } else { 2.0 }, colour));
                        let dot = a + (tip - a) * 0.5;
                        let hit = ui.interact(egui::Rect::from_center_size(dot, egui::vec2(16.0, 16.0)), ui.scope_id().with(("rule", k)), egui::Sense::click());
                        painter.circle_filled(dot, if hit.hovered() || on { 6.0 } else { 4.0 }, colour);
                        if hit.on_hover_text(if r.when.is_empty() { "always".to_string() } else { r.when.join(" and ") }).clicked() {
                            pane.picked = Picked::Rule(k);
                        }
                    }
                    let mut dragged = false;
                    for k in 0..g.states.len() {
                        let s = &g.states[k];
                        let r = egui::Rect::from_min_size(rect.min + egui::vec2(s.at[0], s.at[1]), BOX);
                        let hit = ui.interact(r, ui.scope_id().with(("state", k)), egui::Sense::click_and_drag());
                        let now = playing && g.current == s.name;
                        let picked = pane.picked == Picked::State(k);
                        let fill = if now { egui::Color32::from_rgb(0x6A, 0x34, 0x14) } else { egui::Color32::from_gray(44) };
                        let edge = if picked || now { egui::Color32::from_rgb(0xF0, 0x8C, 0x3C) } else { egui::Color32::from_gray(90) };
                        painter.rect_filled(r, 8.0, fill);
                        painter.rect_stroke(r, 8.0, egui::Stroke::new(if picked { 2.5 } else { 1.5 }, edge), egui::StrokeKind::Inside);
                        painter.text(r.center() - egui::vec2(0.0, 8.0), egui::Align2::CENTER_CENTER, &s.name, egui::FontId::proportional(15.0), egui::Color32::WHITE);
                        let under = if s.clip.is_empty() { "first clip".to_string() } else { s.clip.clone() };
                        painter.text(r.center() + egui::vec2(0.0, 11.0), egui::Align2::CENTER_CENTER, format!("{under}{}", if s.looping { " ⟳" } else { "" }), egui::FontId::proportional(11.0), egui::Color32::from_gray(170));
                        if k == 0 {
                            painter.text(r.left_top() + egui::vec2(4.0, -2.0), egui::Align2::LEFT_BOTTOM, "starts here", egui::FontId::proportional(10.0), egui::Color32::from_gray(140));
                        }
                        if hit.dragged() {
                            let d = hit.drag_delta();
                            let s = &mut g.states[k];
                            s.at = [(s.at[0] + d.x).clamp(0.0, rect.width() - BOX.x), (s.at[1] + d.y).clamp(12.0, rect.height() - BOX.y)];
                            changed = true;
                            dragged = true;
                        }
                        if hit.drag_stopped() {
                            finished = true;
                        }
                        if hit.clicked() || (hit.drag_started() && !dragged) {
                            pane.picked = Picked::State(k);
                        }
                    }
                    // What's picked, the values and what's wrong.
                    ui.vertical(|ui| {
                        ui.set_width(270.0);
                        ui.horizontal(|ui| {
                            if ui.button("Add a state").clicked() {
                                let n = free_name(&g, "State");
                                g.states.push(GraphState { name: n, at: [20.0 + (g.states.len() % 3) as f32 * 40.0, 300.0], ..GraphState::default() });
                                pane.picked = Picked::State(g.states.len() - 1);
                                changed = true;
                                finished = true;
                            }
                            if !clips.is_empty() && ui.button("One for each clip").on_hover_text("Starts again: a state for each of the model's clips").clicked() {
                                g = from_clips(&clips);
                                pane.picked = Picked::Nothing;
                                changed = true;
                                finished = true;
                            }
                        });
                        ui.separator();
                        let fin = |r: &egui::Response| r.lost_focus() || r.drag_stopped() || (r.changed() && !r.dragged() && !r.has_focus());
                        match pane.picked {
                            Picked::State(k) if k < g.states.len() => {
                                let mut name = g.states[k].name.clone();
                                let r = ui.add(egui::TextEdit::singleline(&mut name).hint_text("its name"));
                                if name != g.states[k].name && !name.trim().is_empty() && g.states.iter().all(|s| s.name != name) {
                                    rename(&mut g, k, &name);
                                    changed = true;
                                }
                                finished |= r.lost_focus();
                                let s = &mut g.states[k];
                                egui::ComboBox::from_label("Clip").selected_text(if s.clip.is_empty() { "the first".to_string() } else { s.clip.clone() }).show_ui(ui, |ui| {
                                    for c in &clips {
                                        if ui.selectable_label(&s.clip == c, c).clicked() {
                                            s.clip = c.clone();
                                            changed = true;
                                            finished = true;
                                        }
                                    }
                                });
                                if clips.is_empty() {
                                    ui.weak("The model has no clips.");
                                }
                                let r = ui.checkbox(&mut s.looping, "Loops");
                                changed |= r.changed();
                                finished |= r.changed();
                                let r = ui.add(egui::Slider::new(&mut s.speed, -3.0..=3.0).text("Speed"));
                                changed |= r.changed();
                                finished |= fin(&r);
                                // A blend tree instead of one clip.
                                let values: Vec<String> = g.numbers.keys().cloned().collect();
                                let s = &mut g.states[k];
                                egui::CollapsingHeader::new(if s.blend.len() >= 2 { "Blend tree (on)" } else { "Blend tree" }).id_salt(("blend tree", k)).show(ui, |ui| {
                                    ui.weak("Clips along a value, mixed by where it is (walk at 1, run at 4). Two or more turn it on.");
                                    egui::ComboBox::from_label("By").selected_text(if s.blend_by.is_empty() { "pick a value".to_string() } else { s.blend_by.clone() }).show_ui(ui, |ui| {
                                        for v in &values {
                                            if ui.selectable_label(&s.blend_by == v, v).clicked() {
                                                s.blend_by = v.clone();
                                                changed = true;
                                                finished = true;
                                            }
                                        }
                                    });
                                    if values.is_empty() {
                                        ui.weak("Add a number value below first.");
                                    }
                                    let mut gone = None;
                                    for (i, (at, clip)) in s.blend.iter_mut().enumerate() {
                                        ui.horizontal(|ui| {
                                            let r = ui.add(egui::DragValue::new(at).speed(0.05).prefix("at "));
                                            changed |= r.changed();
                                            finished |= fin(&r);
                                            egui::ComboBox::from_id_salt(("blend clip", k, i)).selected_text(clip.clone()).show_ui(ui, |ui| {
                                                for c in &clips {
                                                    if ui.selectable_label(*clip == *c, c).clicked() {
                                                        *clip = c.clone();
                                                        changed = true;
                                                        finished = true;
                                                    }
                                                }
                                            });
                                            if ui.small_button("✕").clicked() {
                                                gone = Some(i);
                                            }
                                        });
                                    }
                                    if let Some(i) = gone {
                                        s.blend.remove(i);
                                        changed = true;
                                        finished = true;
                                    }
                                    if ui.add_enabled(!clips.is_empty(), egui::Button::new("Add a clip to it")).clicked() {
                                        let at = s.blend.last().map(|b| b.0 + 1.0).unwrap_or(0.0);
                                        s.blend.push((at, clips.first().cloned().unwrap_or_default()));
                                        changed = true;
                                        finished = true;
                                    }
                                });
                                let here = g.states[k].name.clone();
                                let others: Vec<String> = g.states.iter().map(|s| s.name.clone()).filter(|n| *n != here).collect();
                                egui::ComboBox::from_id_salt("rule to").selected_text("A rule from here to…").show_ui(ui, |ui| {
                                    for o in &others {
                                        if ui.selectable_label(false, o).clicked() {
                                            g.rules.push(GraphRule { from: here.clone(), to: o.clone(), ..GraphRule::default() });
                                            pane.picked = Picked::Rule(g.rules.len() - 1);
                                            changed = true;
                                            finished = true;
                                        }
                                    }
                                });
                                if ui.button("Take this state away").clicked() {
                                    remove_state(&mut g, k);
                                    pane.picked = Picked::Nothing;
                                    changed = true;
                                    finished = true;
                                }
                            }
                            Picked::Rule(k) if k < g.rules.len() => {
                                let names: Vec<String> = std::iter::once("*".to_string()).chain(g.states.iter().map(|s| s.name.clone())).collect();
                                let r = &mut g.rules[k];
                                for (label, end, any) in [("From", &mut r.from, true), ("To", &mut r.to, false)] {
                                    egui::ComboBox::from_label(label).selected_text(if end.as_str() == "*" { "any state".to_string() } else { end.clone() }).show_ui(ui, |ui| {
                                        for n in names.iter().filter(|n| any || n.as_str() != "*") {
                                            if ui.selectable_label(*end == *n, if n == "*" { "any state" } else { n }).clicked() {
                                                *end = n.clone();
                                                changed = true;
                                                finished = true;
                                            }
                                        }
                                    });
                                }
                                ui.label("When (each line must hold):");
                                let mut text = r.when.join("\n");
                                let t = ui.add(egui::TextEdit::multiline(&mut text).desired_rows(3).hint_text("speed > 0.1\nnot grounded"));
                                if t.changed() {
                                    r.when = text.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect();
                                    changed = true;
                                }
                                finished |= t.lost_focus();
                                let b = ui.add(egui::Slider::new(&mut r.blend, 0.0..=2.0).text("Blend (s)"));
                                changed |= b.changed();
                                finished |= fin(&b);
                                let c = ui.checkbox(&mut r.at_end, "Only once its clip has ended");
                                changed |= c.changed();
                                finished |= c.changed();
                                if ui.button("Take this rule away").clicked() {
                                    g.rules.remove(k);
                                    pane.picked = Picked::Nothing;
                                    changed = true;
                                    finished = true;
                                }
                            }
                            _ => {
                                ui.weak("Click a box (a state) or an arrow's dot (a rule) to change it. Drag boxes to place them.");
                            }
                        }
                        ui.separator();
                        ui.strong("Values");
                        ui.weak(if playing { "Try them: the graph follows straight away." } else { "Their starting values (the game sets them; anim_value in the console too)." });
                        let numbers: Vec<String> = g.numbers.keys().cloned().collect();
                        for k in numbers {
                            if let Some(v) = g.numbers.get_mut(&k) {
                                let r = ui.add(egui::Slider::new(v, -10.0..=10.0).text(&k));
                                changed |= r.changed();
                                finished |= fin(&r);
                            }
                        }
                        let flags: Vec<String> = g.flags.keys().cloned().collect();
                        for k in flags {
                            if let Some(v) = g.flags.get_mut(&k) {
                                let r = ui.checkbox(v, &k);
                                changed |= r.changed();
                                finished |= r.changed();
                            }
                        }
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut pane.new_value).hint_text("a value's name").desired_width(110.0));
                            let ok = !pane.new_value.trim().is_empty();
                            if ui.add_enabled(ok, egui::Button::new("Number")).clicked() {
                                g.set(pane.new_value.trim(), 0.0);
                                pane.new_value.clear();
                                changed = true;
                                finished = true;
                            }
                            if ui.add_enabled(ok, egui::Button::new("On/off")).clicked() {
                                g.flag(pane.new_value.trim(), false);
                                pane.new_value.clear();
                                changed = true;
                                finished = true;
                            }
                        });
                        for p in g.problems() {
                            ui.colored_label(egui::Color32::from_rgb(0xFF, 0x8F, 0x7F), p);
                        }
                    });
                });
            });
        }
        if changed {
            // While playing, only the values and the boxes change live; the rest too (the graph keeps where it is).
            let current = self.game.world.get::<AnimGraph>(e).map(|x| (x.current.clone(), x.time));
            if let Some((c, t)) = current {
                g.current = c;
                g.time = t;
            }
            self.game.world.insert(e, g);
        }
        if finished && !playing {
            self.changed();
        }
        if open {
            self.anim_graph = Some(pane);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn states_are_made_renamed_and_taken_away_with_their_rules() {
        let mut g = from_clips(&["idle".into(), "walk".into(), "run".into()]);
        assert_eq!(g.states.iter().map(|s| s.clip.as_str()).collect::<Vec<_>>(), ["idle", "walk", "run"]);
        g.rules.push(GraphRule { from: "idle".into(), to: "walk".into(), ..GraphRule::default() });
        g.rules.push(GraphRule { from: "*".into(), to: "run".into(), ..GraphRule::default() });
        rename(&mut g, 1, "Walking");
        assert_eq!((g.rules[0].to.as_str(), g.states[1].name.as_str()), ("Walking", "Walking"));
        assert!(g.problems().is_empty(), "{:?}", g.problems());
        assert_eq!(free_name(&g, "idle"), "idle 2");
        assert_eq!(free_name(&g, "State"), "State");
        remove_state(&mut g, 2);
        assert_eq!(g.rules.len(), 1, "the rule to run went with it");
        remove_state(&mut g, 9);
        assert_eq!(g.states.len(), 2);
    }
}
