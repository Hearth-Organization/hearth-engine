//! The particle editor (OpenParticleSystem's editor): its own window for the chosen particle emitter, with the size
//! and the colour drawn as curves over a particle's life (drag a point, double-click to add one, right-click to take
//! one away), a strip showing the colour over life, and the emitter's main settings. Changes show in the view as
//! they're made; each finished change is one Undo.

use hearth_game::particles::curve_at;
use hearth_game::ParticleEmitter;
use hearth_world::Name;

use crate::Editor;

/// Ready-made curves: (name, points).
pub const PRESETS: &[(&str, &[[f32; 2]])] = &[
    ("Evenly", &[]),
    ("Grow, then shrink", &[[0.0, 0.0], [0.3, 1.0], [1.0, 0.0]]),
    ("Fade in and out", &[[0.0, 1.0], [0.15, 0.0], [0.7, 0.0], [1.0, 1.0]]),
    ("Quick start, slow end", &[[0.0, 0.0], [0.2, 0.7], [1.0, 1.0]]),
    ("Hold, then go", &[[0.0, 0.0], [0.7, 0.0], [1.0, 1.0]]),
];

/// What a curve editor did this frame.
#[derive(Default)]
pub struct Edited {
    /// The points changed (show it now).
    pub changed: bool,
    /// A change finished (one Undo).
    pub finished: bool,
}

/// Moves a point, keeping the curve in order of life and inside 0 to 1. Returns its new place in the list.
pub fn move_point(points: &mut [[f32; 2]], k: usize, to: [f32; 2]) -> usize {
    if k >= points.len() {
        return k;
    }
    points[k] = [to[0].clamp(0.0, 1.0), to[1].clamp(0.0, 1.0)];
    let p = points[k];
    points.sort_by(|a, b| a[0].total_cmp(&b[0]));
    points.iter().position(|q| *q == p).unwrap_or(k)
}

/// Adds a point (a straight curve gets its two ends first, so adding one bends it there).
pub fn add_point(points: &mut Vec<[f32; 2]>, at: [f32; 2]) {
    if points.is_empty() {
        points.extend([[0.0, 0.0], [1.0, 1.0]]);
    }
    points.push([at[0].clamp(0.0, 1.0), at[1].clamp(0.0, 1.0)]);
    points.sort_by(|a, b| a[0].total_cmp(&b[0]));
}

/// A curve over life, drawn and edited. `stroke` is its colour.
pub fn curve(ui: &mut egui::Ui, salt: &str, points: &mut Vec<[f32; 2]>, stroke: egui::Color32) -> Edited {
    let mut out = Edited::default();
    let (rect, back) = ui.allocate_exact_size(egui::vec2(ui.available_width().min(420.0), 130.0), egui::Sense::click());
    let painter = ui.painter().with_clip_rect(rect.expand(6.0));
    painter.rect_filled(rect, 4.0, egui::Color32::from_gray(24));
    for k in 1..4 {
        let x = rect.left() + rect.width() * k as f32 / 4.0;
        painter.line_segment([egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())], egui::Stroke::new(1.0, egui::Color32::from_gray(40)));
    }
    let to_screen = |p: [f32; 2]| egui::pos2(rect.left() + p[0] * rect.width(), rect.bottom() - p[1] * rect.height());
    let from_screen = |p: egui::Pos2| [((p.x - rect.left()) / rect.width()).clamp(0.0, 1.0), ((rect.bottom() - p.y) / rect.height()).clamp(0.0, 1.0)];
    let line: Vec<egui::Pos2> = (0..=64).map(|i| i as f32 / 64.0).map(|t| to_screen([t, curve_at(points, t)])).collect();
    painter.add(egui::Shape::line(line, egui::Stroke::new(2.0, stroke)));
    painter.text(rect.left_bottom() + egui::vec2(4.0, -4.0), egui::Align2::LEFT_BOTTOM, "born", egui::FontId::proportional(11.0), egui::Color32::from_gray(120));
    painter.text(rect.right_bottom() + egui::vec2(-4.0, -4.0), egui::Align2::RIGHT_BOTTOM, "gone", egui::FontId::proportional(11.0), egui::Color32::from_gray(120));
    let mut remove = None;
    let mut moved: Option<(usize, [f32; 2])> = None;
    for (k, p) in points.iter().enumerate() {
        let c = to_screen(*p);
        let r = ui.interact(egui::Rect::from_center_size(c, egui::vec2(16.0, 16.0)), ui.scope_id().with((salt, "point", k)), egui::Sense::click_and_drag());
        painter.circle_filled(c, if r.hovered() || r.dragged() { 7.0 } else { 5.0 }, stroke);
        if r.dragged() {
            if let Some(pos) = r.interact_pointer_pos() {
                moved = Some((k, from_screen(pos)));
            }
        }
        if r.drag_stopped() {
            out.finished = true;
        }
        if r.secondary_clicked() {
            remove = Some(k);
        }
        r.on_hover_text(format!("{:.0}% of its life: {:.0}%. Drag it; right-click to take it away", p[0] * 100.0, p[1] * 100.0));
    }
    if let Some((k, to)) = moved {
        move_point(points, k, to);
        out.changed = true;
    }
    if let Some(k) = remove {
        points.remove(k);
        if points.len() < 2 {
            points.clear(); // one point left is a flat line: back to evenly
        }
        out.changed = true;
        out.finished = true;
    }
    if back.double_clicked() {
        if let Some(pos) = back.interact_pointer_pos() {
            add_point(points, from_screen(pos));
            out.changed = true;
            out.finished = true;
        }
    }
    ui.horizontal_wrapped(|ui| {
        for (name, preset) in PRESETS {
            if ui.small_button(*name).clicked() {
                *points = preset.to_vec();
                out.changed = true;
                out.finished = true;
            }
        }
    });
    out
}

fn color32(c: [f32; 4]) -> egui::Color32 {
    let g = |v: f32| (v.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8;
    egui::Color32::from_rgba_unmultiplied(g(c[0]), g(c[1]), g(c[2]), (c[3].clamp(0.0, 1.0) * 255.0) as u8)
}

impl Editor {
    pub(crate) fn particle_box(&mut self, ui: &mut egui::Ui) {
        let Some(e) = self.particle_editor else { return };
        let Some(mut em) = self.game.world.get::<ParticleEmitter>(e).cloned() else {
            self.particle_editor = None;
            return;
        };
        let name = self.game.world.get::<Name>(e).map(|n| n.0.clone()).unwrap_or_else(|| "Particles".into());
        let mut open = true;
        let mut changed = false;
        let mut finished = false;
        let fin = |r: &egui::Response| r.drag_stopped() || r.lost_focus() || (r.changed() && !r.dragged());
        if crate::tabs::shown(ui.ctx(), format!("Particle editor: {name}")) {
            crate::tabs::place(ui.ctx(), egui::Window::new(format!("Particle editor: {name}")).title_bar(false).default_width(520.0).fade_in(false), format!("Particle editor: {name}")).show(ui.ctx(), |ui| {
                crate::tabs::fill(ui);
                // Laid out as the approved screens: the flame and what it's about, then its settings in cards.
                ui.horizontal(|ui| {
                    let _ = crate::look::flame_tile(ui, 30.0);
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new("Particle editor").strong().color(crate::look::TEXT));
                        ui.label(egui::RichText::new(format!("{name} · {} a second · {}", em.rate, if em.gpu { "on the graphics card" } else { "on the processor" })).small().color(crate::look::DIM));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(crate::look::pill_button("Close")).clicked() {
                            open = false;
                        }
                    });
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Start from").color(crate::look::SOFT));
                    for (label, preset) in [("Sparks", ParticleEmitter::sparks()), ("Dust", ParticleEmitter::dust()), ("Smoke", ParticleEmitter::smoke()), ("Rain", ParticleEmitter::rain())] {
                        if ui.add(crate::look::pill_button(label)).on_hover_text("Start from this (its curves and settings)").clicked() {
                            em = ParticleEmitter { on: em.on, picture: em.picture.clone(), ..preset };
                            changed = true;
                            finished = true;
                        }
                    }
                });
                ui.separator();
                ui.strong("Size over life");
                ui.horizontal(|ui| {
                    for r in [ui.add(egui::DragValue::new(&mut em.size[0]).range(0.001..=20.0).speed(0.005).prefix("born ").suffix(" m")), ui.add(egui::DragValue::new(&mut em.size[1]).range(0.001..=20.0).speed(0.005).prefix("gone ").suffix(" m"))] {
                        changed |= r.changed();
                        finished |= fin(&r);
                    }
                });
                let s = curve(ui, "size", &mut em.size_over_life, egui::Color32::from_rgb(0xF0, 0x8C, 0x3C));
                changed |= s.changed;
                finished |= s.finished;
                ui.add_space(6.0);
                ui.strong("Colour over life");
                ui.horizontal(|ui| {
                    ui.label("born");
                    let a = ui.color_edit_button_rgba_unmultiplied(&mut em.color_start);
                    ui.label("gone");
                    let b = ui.color_edit_button_rgba_unmultiplied(&mut em.color_end);
                    for r in [a, b] {
                        changed |= r.changed();
                        finished |= r.changed();
                    }
                });
                // The colour along a life, as a strip.
                let (strip, _) = ui.allocate_exact_size(egui::vec2(ui.available_width().min(420.0), 14.0), egui::Sense::hover());
                for i in 0..48 {
                    let t = (i as f32 + 0.5) / 48.0;
                    let f = curve_at(&em.color_over_life, t);
                    let c: Vec<f32> = (0..4).map(|k| em.color_start[k] + (em.color_end[k] - em.color_start[k]) * f).collect();
                    let x0 = strip.left() + strip.width() * i as f32 / 48.0;
                    ui.painter().rect_filled(egui::Rect::from_min_max(egui::pos2(x0, strip.top()), egui::pos2(x0 + strip.width() / 48.0 + 0.5, strip.bottom())), 0.0, color32([c[0], c[1], c[2], c[3]]));
                }
                let c = curve(ui, "colour", &mut em.color_over_life, egui::Color32::from_rgb(0x8C, 0xC8, 0xF0));
                changed |= c.changed;
                finished |= c.finished;
                ui.separator();
                egui::Grid::new(ui.scope_id().with("particle settings")).num_columns(2).show(ui, |ui| {
                    let mut row = |ui: &mut egui::Ui, label: &str, r: egui::Response| {
                        ui.label(label);
                        changed |= r.changed();
                        finished |= fin(&r);
                        ui.end_row();
                    };
                    let r = ui.add(egui::DragValue::new(&mut em.rate).range(0.0..=5000.0).speed(1.0).suffix(" a second"));
                    row(ui, "How many", r);
                    let r = ui.add(egui::DragValue::new(&mut em.lifetime[1]).range(0.02..=60.0).speed(0.02).suffix(" s"));
                    row(ui, "Live up to", r);
                    let r = ui.add(egui::DragValue::new(&mut em.speed[1]).range(0.0..=100.0).speed(0.05).suffix(" m/s"));
                    row(ui, "Speed up to", r);
                    let r = ui.add(egui::DragValue::new(&mut em.spread).range(0.0..=180.0).speed(0.5).suffix("°"));
                    row(ui, "Spread", r);
                    let r = ui.add(egui::DragValue::new(&mut em.gravity).range(-20.0..=40.0).speed(0.05));
                    row(ui, "Falls", r);
                    let r = ui.checkbox(&mut em.glow, "Glows (adds light)");
                    row(ui, "", r);
                });
            });
        }
        if changed {
            if let Some(live) = self.game.world.get_mut::<ParticleEmitter>(e) {
                *live = em;
            }
        }
        if finished {
            self.changed();
        }
        if !open {
            self.particle_editor = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curve_points_stay_in_order_and_inside() {
        let mut c = Vec::new();
        add_point(&mut c, [0.4, 0.9]);
        assert_eq!(c, vec![[0.0, 0.0], [0.4, 0.9], [1.0, 1.0]], "a straight curve gets its ends first");
        let k = move_point(&mut c, 1, [1.4, -0.2]);
        assert_eq!(c[k], [1.0, 0.0]);
        assert!(c.windows(2).all(|w| w[0][0] <= w[1][0]), "{c:?}");
        let k = move_point(&mut c, 2, [0.1, 0.5]);
        assert_eq!((k, c[1]), (1, [0.1, 0.5]));
        assert_eq!(move_point(&mut c, 9, [0.0, 0.0]), 9, "no such point: nothing moves");
        for (_, p) in PRESETS {
            assert!(p.windows(2).all(|w| w[0][0] <= w[1][0]) && p.iter().all(|q| (0.0..=1.0).contains(&q[0]) && (0.0..=1.0).contains(&q[1])));
        }
    }
}
