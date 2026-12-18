//! The effect editor (Niagara's idea of an emitter as a stack of modules): the picked thing's effect, one emitter
//! at a time, as its stack: Spawn, Birth, Update (in order), Events and Draw, each module a row to change or take out,
//! and Add under each. On the right the effect plays from the side as it is now (every emitter, events and all).
//! Changes go on the thing at once; each finished change is one Undo.

use glam::{Mat4, Vec3};
use hearth_game::fx::{step, Birth, Change, Fx, FxEmitter, FxState, Handler, Look, Spawn, Trigger};
use hearth_world::Entity;

use crate::look;
use crate::Editor;

/// The effect editor's state.
pub struct FxPane {
    pub target: Option<Entity>,
    pub fx: Fx,
    pub picked: usize,
    /// The preview's own particles.
    pub preview: FxState,
}

impl FxPane {
    pub fn new(target: Option<Entity>, fx: Option<Fx>) -> FxPane {
        let fx = fx.unwrap_or_else(|| hearth_game::fx::examples().remove(1).1);
        let mut p = FxPane { target, fx, picked: 0, preview: FxState::default() };
        p.warm_up();
        p
    }

    /// Plays the preview from the start for a second and a half (so it shows what it does).
    pub fn warm_up(&mut self) {
        self.preview = FxState::default();
        for _ in 0..90 {
            step(&self.fx, &mut self.preview, Mat4::from_translation(Vec3::new(0.0, 0.0, 1.0)), 1.0 / 60.0);
        }
    }
}

fn num(ui: &mut egui::Ui, label: &str, v: &mut f32, speed: f64) -> bool {
    ui.label(egui::RichText::new(label).color(look::DIM));
    crate::finished(&ui.add(egui::DragValue::new(v).speed(speed)))
}

fn color(ui: &mut egui::Ui, label: &str, c: &mut [f32; 4]) -> bool {
    ui.label(egui::RichText::new(label).color(look::DIM));
    let mut ch = false;
    for (k, n) in ["r", "g", "b", "a"].iter().enumerate() {
        ch |= crate::finished(&ui.add(egui::DragValue::new(&mut c[k]).speed(0.01).prefix(*n)));
    }
    ch
}

fn spawn_row(ui: &mut egui::Ui, s: &mut Spawn) -> bool {
    match s {
        Spawn::Rate { per_second } => {
            ui.label("Rate");
            num(ui, "a second", per_second, 1.0)
        }
        Spawn::Burst { count, every } => {
            ui.label("Burst");
            let mut ch = crate::finished(&ui.add(egui::DragValue::new(count).range(0..=10_000)));
            ch |= num(ui, "every (s, 0: once)", every, 0.05);
            ch
        }
        Spawn::PerMetre { count } => {
            ui.label("Per metre moved");
            num(ui, "", count, 0.1)
        }
    }
}

fn birth_row(ui: &mut egui::Ui, b: &mut Birth) -> bool {
    match b {
        Birth::Life { min, max } => {
            ui.label("Lives");
            num(ui, "from (s)", min, 0.01) | num(ui, "to", max, 0.01)
        }
        Birth::Cone { degrees, speed } => {
            ui.label("Leaves in a cone");
            num(ui, "°", degrees, 1.0) | num(ui, "speed from", &mut speed[0], 0.05) | num(ui, "to", &mut speed[1], 0.05)
        }
        Birth::Ball { radius } => {
            ui.label("Born in a ball");
            num(ui, "radius", radius, 0.01)
        }
        Birth::Size { min, max } => {
            ui.label("Size");
            num(ui, "from", min, 0.005) | num(ui, "to", max, 0.005)
        }
        Birth::Color { color: c } => {
            ui.label("Colour");
            color(ui, "", c)
        }
        Birth::Spin { most } => {
            ui.label("Spin");
            num(ui, "most (rad/s)", most, 0.1)
        }
    }
}

fn change_row(ui: &mut egui::Ui, c: &mut Change) -> bool {
    match c {
        Change::Gravity { pull } => {
            ui.label("Gravity");
            num(ui, "pull", pull, 0.1)
        }
        Change::Drag { per_second } => {
            ui.label("Drag");
            num(ui, "a second", per_second, 0.01)
        }
        Change::Noise { strength, scale } => {
            ui.label("Noise");
            num(ui, "strength", strength, 0.05) | num(ui, "scale", scale, 0.05)
        }
        Change::Vortex { strength } => {
            ui.label("Vortex");
            num(ui, "strength", strength, 0.05)
        }
        Change::Attract { point, strength } => {
            ui.label("Pulled to");
            num(ui, "x", &mut point.x, 0.05) | num(ui, "y", &mut point.y, 0.05) | num(ui, "z", &mut point.z, 0.05) | num(ui, "strength", strength, 0.05)
        }
        Change::SizeOverLife { to } => {
            ui.label("Size over life");
            num(ui, "to ×", to, 0.05)
        }
        Change::ColorOverLife { to } => {
            ui.label("Colour over life");
            color(ui, "to", to)
        }
        Change::Floor { height, bounce, die } => {
            ui.label("Floor");
            let mut ch = num(ui, "height", height, 0.05) | num(ui, "bounce", bounce, 0.01);
            ch |= ui.checkbox(die, "ends there").changed();
            ch
        }
    }
}

fn new_spawns() -> Vec<(&'static str, Spawn)> {
    vec![("Rate", Spawn::Rate { per_second: 20.0 }), ("Burst", Spawn::Burst { count: 30, every: 0.0 }), ("Per metre moved", Spawn::PerMetre { count: 10.0 })]
}

fn new_births() -> Vec<(&'static str, Birth)> {
    vec![
        ("Lives", Birth::Life { min: 1.0, max: 2.0 }),
        ("Leaves in a cone", Birth::Cone { degrees: 25.0, speed: [1.0, 2.0] }),
        ("Born in a ball", Birth::Ball { radius: 0.2 }),
        ("Size", Birth::Size { min: 0.05, max: 0.1 }),
        ("Colour", Birth::Color { color: [1.0, 1.0, 1.0, 1.0] }),
        ("Spin", Birth::Spin { most: 2.0 }),
    ]
}

fn new_changes() -> Vec<(&'static str, Change)> {
    vec![
        ("Gravity", Change::Gravity { pull: 9.8 }),
        ("Drag", Change::Drag { per_second: 0.5 }),
        ("Noise", Change::Noise { strength: 0.5, scale: 1.0 }),
        ("Vortex", Change::Vortex { strength: 1.0 }),
        ("Pulled to a point", Change::Attract { point: Vec3::new(0.0, 0.0, 1.0), strength: 1.0 }),
        ("Size over life", Change::SizeOverLife { to: 2.0 }),
        ("Colour over life", Change::ColorOverLife { to: [1.0, 1.0, 1.0, 0.0] }),
        ("Floor", Change::Floor { height: 0.0, bounce: 0.3, die: false }),
    ]
}

/// One section of the stack: its rows (each with ×), then Add.
fn section<T: Clone>(ui: &mut egui::Ui, title: &str, list: &mut Vec<T>, row: impl Fn(&mut egui::Ui, &mut T) -> bool, adds: Vec<(&'static str, T)>) -> bool {
    let mut ch = false;
    ui.label(look::heading(title, 14.0));
    let mut gone = None;
    for (k, m) in list.iter_mut().enumerate() {
        ui.push_id((title, k), |ui| {
            ui.horizontal_wrapped(|ui| {
                ch |= row(ui, m);
                if ui.small_button("×").on_hover_text("Take this module out").clicked() {
                    gone = Some(k);
                }
            });
        });
    }
    if let Some(k) = gone {
        list.remove(k);
        ch = true;
    }
    egui::ComboBox::from_id_salt(("add", title)).selected_text(format!("Add to {}", title.to_lowercase())).show_ui(ui, |ui| {
        for (name, m) in adds {
            if ui.selectable_label(false, name).clicked() {
                list.push(m);
                ch = true;
            }
        }
    });
    ui.add_space(6.0);
    ch
}

/// The effect played from the side (x across, z up), each emitter's particles as dots, ribbons as lines.
fn preview(ui: &mut egui::Ui, fx: &Fx, st: &FxState, size: egui::Vec2) {
    let (r, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let p = ui.painter().with_clip_rect(r);
    p.rect_filled(r, egui::CornerRadius::same(10), look::BACK);
    let to = |v: Vec3| r.center_bottom() + egui::vec2(v.x * r.height() / 6.0, -v.z * r.height() / 6.0 - 12.0);
    p.line_segment([egui::pos2(r.left(), to(Vec3::ZERO).y), egui::pos2(r.right(), to(Vec3::ZERO).y)], egui::Stroke::new(1.0, look::LINE));
    for (k, em) in fx.emitters.iter().enumerate() {
        let bits = st.bits(k);
        match em.look {
            Look::Ribbon { .. } => {
                let mut order: Vec<_> = bits.iter().collect();
                order.sort_by_key(|b| b.n);
                let pts: Vec<egui::Pos2> = order.iter().map(|b| to(b.pos)).collect();
                p.add(egui::Shape::line(pts, egui::Stroke::new(3.0, look::EMBER)));
            }
            _ => {
                for b in bits {
                    let c = b.color;
                    let col = egui::Color32::from_rgba_unmultiplied((c[0].clamp(0.0, 1.0) * 255.0) as u8, (c[1].clamp(0.0, 1.0) * 255.0) as u8, (c[2].clamp(0.0, 1.0) * 255.0) as u8, (c[3].clamp(0.0, 1.0) * 255.0) as u8);
                    let rad = (b.size * r.height() / 12.0).clamp(1.0, 14.0);
                    if matches!(em.look, Look::Meshes { .. }) {
                        p.rect_filled(egui::Rect::from_center_size(to(b.pos), egui::vec2(rad * 2.0, rad * 2.0)), egui::CornerRadius::same(1), col);
                    } else {
                        p.circle_filled(to(b.pos), rad, col);
                    }
                }
            }
        }
    }
}

impl Editor {
    /// Opens the effect editor on the picked thing (its effect, or a new one to try).
    pub fn open_fx(&mut self) {
        let target = self.selected;
        let fx = target.and_then(|e| self.game.world.get::<Fx>(e)).cloned();
        self.fx_pane = Some(FxPane::new(target, fx));
    }

    pub(crate) fn fx_box(&mut self, ui: &mut egui::Ui) {
        let Some(mut pane) = self.fx_pane.take() else { return };
        let mut close = false;
        let mut changed = false;
        let mut apply = false;
        if crate::tabs::shown(ui.ctx(), "Effects") {
            crate::tabs::place(ui.ctx(), egui::Window::new("Effects").title_bar(false).default_size([1500.0, 860.0]).fade_in(false), "Effects").show(ui.ctx(), |ui| {
                crate::tabs::fill(ui);
                ui.horizontal(|ui| {
                    let _ = look::flame_tile(ui, 30.0);
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new("Effects").color(look::TEXT).strong());
                        ui.label(egui::RichText::new("Emitters as stacks of modules: spawn, birth, update, events, draw").color(look::DIM).small());
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(look::pill_button("Close")).clicked() {
                            close = true;
                        }
                        if ui.add_enabled(pane.target.is_some(), look::ember_button("Put it on the picked thing")).on_disabled_hover_text("Pick a thing in the level first").clicked() {
                            apply = true;
                        }
                        egui::ComboBox::from_id_salt("fx examples").selected_text("Start from…").show_ui(ui, |ui| {
                            for (n, fx) in hearth_game::fx::examples() {
                                if ui.selectable_label(false, n).clicked() {
                                    pane.fx = fx;
                                    pane.picked = 0;
                                    changed = true;
                                }
                            }
                        });
                    });
                });
                ui.add_space(8.0);
                ui.horizontal_top(|ui| {
                    look::card().show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(200.0);
                            ui.set_min_height(700.0);
                            ui.label(look::heading("Emitters", 14.0));
                            for (k, em) in pane.fx.emitters.iter().enumerate() {
                                if ui.selectable_label(pane.picked == k, &em.name).clicked() {
                                    pane.picked = k;
                                }
                            }
                            if ui.add(look::pill_button("New emitter")).clicked() {
                                let n = pane.fx.emitters.len() + 1;
                                pane.fx.emitters.push(FxEmitter { name: format!("Emitter {n}"), ..FxEmitter::default() });
                                pane.picked = pane.fx.emitters.len() - 1;
                                changed = true;
                            }
                            changed |= ui.checkbox(&mut pane.fx.on, "On").changed();
                        });
                    });
                    let wide = (ui.available_width() - 560.0).max(460.0);
                    let names: Vec<String> = pane.fx.emitters.iter().map(|e| e.name.clone()).collect();
                    look::card().show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(wide);
                            egui::ScrollArea::vertical().id_salt("fx stack").max_height(760.0).show(ui, |ui| {
                                let k = pane.picked.min(pane.fx.emitters.len().saturating_sub(1));
                                let Some(em) = pane.fx.emitters.get_mut(k) else { return };
                                ui.horizontal(|ui| {
                                    changed |= ui.text_edit_singleline(&mut em.name).changed();
                                    ui.label(egui::RichText::new("at most").color(look::DIM));
                                    changed |= crate::finished(&ui.add(egui::DragValue::new(&mut em.max).range(1..=20_000)));
                                });
                                changed |= section(ui, "Spawn", &mut em.spawn, spawn_row, new_spawns());
                                changed |= section(ui, "Birth", &mut em.birth, birth_row, new_births());
                                changed |= section(ui, "Update", &mut em.update, change_row, new_changes());
                                let others = names.clone();
                                changed |= section(
                                    ui,
                                    "Events",
                                    &mut em.events,
                                    |ui, h: &mut Handler| {
                                        let mut ch = false;
                                        ui.label("When one");
                                        for (t, n) in [(Trigger::Death, "dies"), (Trigger::Hit, "hits the floor"), (Trigger::Birth, "is born")] {
                                            ch |= ui.selectable_value(&mut h.on, t, n).changed();
                                        }
                                        ui.label("start");
                                        ch |= crate::finished(&ui.add(egui::DragValue::new(&mut h.count).range(1..=64)));
                                        egui::ComboBox::from_id_salt(("event to", h.count)).selected_text(h.emitter.clone()).show_ui(ui, |ui| {
                                            for o in &others {
                                                if ui.selectable_label(h.emitter == *o, o).clicked() {
                                                    h.emitter = o.clone();
                                                    ch = true;
                                                }
                                            }
                                        });
                                        ch
                                    },
                                    vec![("When one dies, start another emitter's", Handler { on: Trigger::Death, emitter: names.first().cloned().unwrap_or_default(), count: 8, inherit: 0.3 })],
                                );
                                ui.label(look::heading("Draw", 14.0));
                                ui.horizontal(|ui| {
                                    let which = match em.look {
                                        Look::Sprites { .. } => 0,
                                        Look::Ribbon { .. } => 1,
                                        Look::Meshes { .. } => 2,
                                    };
                                    let mut pick = which;
                                    for (n, label) in ["Sprites", "Ribbon", "Meshes"].iter().enumerate() {
                                        ui.selectable_value(&mut pick, n, *label);
                                    }
                                    if pick != which {
                                        em.look = match pick {
                                            0 => Look::Sprites { glow: false },
                                            1 => Look::Ribbon { width: 0.15, glow: true },
                                            _ => Look::Meshes { shape: hearth_game::BasicShape::Cube, scale: 1.0 },
                                        };
                                        changed = true;
                                    }
                                });
                                match &mut em.look {
                                    Look::Sprites { glow } => changed |= ui.checkbox(glow, "Glows (added light)").changed(),
                                    Look::Ribbon { width, glow } => {
                                        ui.horizontal(|ui| {
                                            changed |= num(ui, "width", width, 0.01);
                                            changed |= ui.checkbox(glow, "Glows").changed();
                                        });
                                    }
                                    Look::Meshes { shape, scale } => {
                                        ui.horizontal(|ui| {
                                            for s in [hearth_game::BasicShape::Cube, hearth_game::BasicShape::Sphere, hearth_game::BasicShape::Cylinder, hearth_game::BasicShape::Cone] {
                                                changed |= ui.selectable_value(shape, s, format!("{s:?}")).changed();
                                            }
                                            changed |= num(ui, "scale", scale, 0.05);
                                        });
                                    }
                                }
                            });
                        });
                    });
                    look::card().show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(510.0);
                            ui.label(look::heading("Playing (from the side)", 15.0));
                            preview(ui, &pane.fx, &pane.preview, egui::vec2(500.0, 420.0));
                            let alive: usize = (0..pane.fx.emitters.len()).map(|k| pane.preview.bits(k).len()).sum();
                            ui.label(egui::RichText::new(format!("{alive} alive")).color(look::SOFT));
                            if ui.add(look::pill_button("Play again")).clicked() {
                                pane.warm_up();
                            }
                        });
                    });
                });
            });
        }
        // The preview keeps playing while the tab is open.
        let dt = ui.ctx().input(|i| i.stable_dt).clamp(0.0, 0.1);
        step(&pane.fx, &mut pane.preview, Mat4::from_translation(Vec3::new(0.0, 0.0, 1.0)), dt);
        if changed {
            pane.warm_up();
        }
        if changed || apply {
            if let Some(e) = pane.target.filter(|e| self.game.world.is_alive(*e)) {
                if apply || self.game.world.has::<Fx>(e) {
                    self.game.world.insert(e, pane.fx.clone());
                    self.changed();
                }
            }
        }
        if !close {
            self.fx_pane = Some(pane);
        }
    }
}
