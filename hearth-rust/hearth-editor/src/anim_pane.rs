//! The animation editor (HearthAnimationPane): the picked model's clips, a timeline with every animated part's keys,
//! play, pause, step and drag through it; how fast, whether it loops; what the level starts with is saved.

use hearth_game::animation::pose;
use hearth_game::{Animator, ModelNodes};
use hearth_world::Name;

use crate::Editor;

/// The keys' colours: moves, turns, sizes.
fn property_colour(p: hearth_assets::Property) -> egui::Color32 {
    match p {
        hearth_assets::Property::Translation => egui::Color32::from_rgb(0x8C, 0xC4, 0xF0),
        hearth_assets::Property::Rotation => egui::Color32::from_rgb(0xF0, 0x8C, 0x3C),
        hearth_assets::Property::Scale => egui::Color32::from_rgb(0xA8, 0xD8, 0x8C),
    }
}

fn property_name(p: hearth_assets::Property) -> &'static str {
    match p {
        hearth_assets::Property::Translation => "moves",
        hearth_assets::Property::Rotation => "turns",
        hearth_assets::Property::Scale => "sizes",
    }
}

impl Editor {
    pub(crate) fn animation_box(&mut self, ui: &mut egui::Ui) {
        if !self.show_animation {
            return;
        }
        let mut open = true;
        egui::Window::new("Animation").open(&mut open).default_width(720.0).fade_in(false).show(ui.ctx(), |ui| self.animation_ui(ui));
        self.show_animation = open;
    }

    fn animation_ui(&mut self, ui: &mut egui::Ui) {
        let Some(e) = self.selected else {
            ui.weak("Pick a model that moves (a .glb with animations).");
            return;
        };
        let Some(nodes) = self.game.world.get::<ModelNodes>(e).cloned() else {
            ui.weak("This has no animations. Pick a model made from a file with clips in it.");
            return;
        };
        if nodes.clips.is_empty() {
            ui.weak("This model's file has no animation clips.");
            return;
        }
        if !self.game.world.has::<Animator>(e) {
            ui.label("It isn't animated in the level yet.");
            if ui.button("Animate it").clicked() {
                self.game.world.insert(e, Animator { playing: false, ..Animator::default() });
                self.changed();
            }
            return;
        }
        let graphed = self.game.world.has::<hearth_game::AnimGraph>(e);
        if ui.button(if graphed { "Animation graph…" } else { "Make an animation graph (states and rules)…" }).clicked() {
            self.anim_graph = Some(crate::anim_graph_pane::AnimGraphPane { entity: e, picked: crate::anim_graph_pane::Picked::Nothing, new_value: String::new() });
        }
        if graphed {
            ui.weak("Its animation graph picks the clip while playing.");
        }
        let mut a = self.game.world.get::<Animator>(e).cloned().unwrap_or_default();
        let before = a.clone();
        let clip_i = if a.clip.is_empty() { 0 } else { nodes.clips.iter().position(|c| c.name == a.clip).unwrap_or(0) };
        let clip = &nodes.clips[clip_i];
        let length = clip.length.max(1e-4);
        // The clips and how they play.
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("anim clip").selected_text(if clip.name.is_empty() { format!("Clip {}", clip_i + 1) } else { clip.name.clone() }).show_ui(ui, |ui| {
                for (k, c) in nodes.clips.iter().enumerate() {
                    let label = format!("{}  ({:.2} s)", if c.name.is_empty() { format!("Clip {}", k + 1) } else { c.name.clone() }, c.length);
                    if ui.selectable_label(k == clip_i, label).clicked() {
                        a.clip = c.name.clone();
                        a.time = 0.0;
                    }
                }
            });
            let fps = 30.0;
            if ui.button("|<").on_hover_text("To the start").clicked() {
                a.time = 0.0;
            }
            if ui.button("<").on_hover_text("A frame back").clicked() {
                a.time = (a.time - 1.0 / fps).max(0.0);
                a.playing = false;
            }
            if ui.button(if a.playing { "Pause" } else { "Play" }).clicked() {
                a.playing = !a.playing;
            }
            if ui.button(">").on_hover_text("A frame on").clicked() {
                a.time = (a.time + 1.0 / fps).min(length);
                a.playing = false;
            }
            if ui.button(">|").on_hover_text("To the end").clicked() {
                a.time = length;
            }
            ui.checkbox(&mut a.looping, "Loop");
            ui.add(egui::DragValue::new(&mut a.speed).speed(0.02).range(-4.0..=4.0).prefix("Speed ").suffix("x"));
            ui.label(format!("{:.2} / {:.2} s · frame {}", a.time, length, (a.time * fps).round() as i32));
        });
        ui.separator();
        // The timeline: one row for each animated part, its keys as dots; drag anywhere to move through it.
        let rows = clip.channels.len().clamp(1, 14);
        let label_w = 170.0;
        let row_h = 18.0;
        let width = ui.available_width().max(400.0);
        let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 22.0 + rows as f32 * row_h), egui::Sense::click_and_drag());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 6.0, egui::Color32::from_rgb(0x15, 0x13, 0x11));
        let track = egui::Rect::from_min_max(rect.min + egui::vec2(label_w, 0.0), rect.max - egui::vec2(8.0, 0.0));
        let x_of = |t: f32| track.left() + track.width() * (t / length).clamp(0.0, 1.0);
        // Seconds along the top.
        let step = if length > 8.0 { 1.0 } else if length > 2.0 { 0.5 } else { 0.1 };
        let mut t = 0.0;
        while t <= length + 1e-4 {
            let x = x_of(t);
            p.line_segment([egui::pos2(x, rect.top() + 14.0), egui::pos2(x, rect.bottom())], egui::Stroke::new(1.0, egui::Color32::from_gray(38)));
            p.text(egui::pos2(x + 2.0, rect.top() + 2.0), egui::Align2::LEFT_TOP, format!("{t:.1}"), egui::FontId::proportional(10.0), egui::Color32::from_gray(120));
            t += step;
        }
        for (r, ch) in clip.channels.iter().take(rows).enumerate() {
            let y = rect.top() + 22.0 + r as f32 * row_h + row_h / 2.0;
            let part = nodes.nodes.get(ch.node).copied().flatten().and_then(|n| self.game.world.get::<Name>(n)).map(|n| n.0.clone()).unwrap_or_else(|| format!("part {}", ch.node));
            p.text(egui::pos2(rect.left() + 8.0, y), egui::Align2::LEFT_CENTER, format!("{part} · {}", property_name(ch.property)), egui::FontId::proportional(12.0), egui::Color32::from_rgb(0xEC, 0xE6, 0xDE));
            p.line_segment([egui::pos2(track.left(), y), egui::pos2(track.right(), y)], egui::Stroke::new(1.0, egui::Color32::from_gray(48)));
            let colour = property_colour(ch.property);
            for &kt in &ch.times {
                let c = egui::pos2(x_of(kt), y);
                p.add(egui::Shape::convex_polygon(vec![c + egui::vec2(0.0, -5.0), c + egui::vec2(5.0, 0.0), c + egui::vec2(0.0, 5.0), c + egui::vec2(-5.0, 0.0)], colour, egui::Stroke::NONE));
            }
        }
        if clip.channels.len() > rows {
            ui.weak(format!("and {} more parts", clip.channels.len() - rows));
        }
        // Where it is now.
        let x = x_of(a.time);
        p.line_segment([egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())], egui::Stroke::new(2.0, egui::Color32::from_rgb(0xFF, 0xC8, 0x5A)));
        if response.dragged() || response.clicked() {
            if let Some(pos) = response.interact_pointer_pos() {
                a.time = ((pos.x - track.left()) / track.width()).clamp(0.0, 1.0) * length;
                a.playing = false;
            }
        }
        // Playing in the editor (the level isn't playing): move time on here, and pose the model.
        if a.playing && self.playing.is_none() {
            let dt = ui.input(|i| i.stable_dt).min(0.1);
            a.time += dt * a.speed;
            a.time = if a.looping { a.time.rem_euclid(length) } else { a.time.clamp(0.0, length) };
            ui.ctx().request_repaint();
        }
        let clip = nodes.clips[if a.clip.is_empty() { 0 } else { nodes.clips.iter().position(|c| c.name == a.clip).unwrap_or(0) }].clone();
        pose(&mut self.game.world, &nodes, &clip, a.time);
        let settings_changed = a.clip != before.clip || a.looping != before.looping || a.speed != before.speed;
        if let Some(x) = self.game.world.get_mut::<Animator>(e) {
            *x = a;
        }
        if settings_changed {
            self.changed();
        }
    }
}
