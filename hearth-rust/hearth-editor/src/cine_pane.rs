//! The cinematics tool (HearthCinematicsPane): a cutscene's timeline. Camera shots along the top, a row of keys for
//! each thing it moves, the moments that run console lines; drag through it to see it, and look through the shot's
//! camera.

use glam::{EulerRot, Vec3};
use hearth_game::cinematics::{apply, Moment, PlaceKey, ValueKey, ValueTrack};
use hearth_game::{Cinematic, Ease, View};
use hearth_world::{Entity, Name, Transform};

use crate::Editor;

/// The cinematics window's own state.
#[derive(Clone, Debug, Default)]
pub struct CinePane {
    /// The cinematic being worked on.
    pub cinematic: Option<Entity>,
    pub camera_pick: String,
    pub moment_text: String,
    /// The editor's view looks through the shot's camera.
    pub look_through: bool,
    /// Render a movie of it after this frame's window.
    pub movie: bool,
    /// The number to key on the picked thing: "Component.field" ("Lamp.intensity", "Lamp.color.0").
    pub value_field: String,
}

impl Editor {
    pub(crate) fn cinematics_box(&mut self, ui: &mut egui::Ui, renderer: &mut hearth_render::Renderer) {
        if self.cine.is_none() {
            return;
        }
        let mut open = true;
        egui::Window::new("Cinematics").open(&mut open).default_width(820.0).fade_in(false).show(ui.ctx(), |ui| self.cinematics_ui(ui));
        let movie = self.cine.as_mut().and_then(|p| std::mem::take(&mut p.movie).then_some(p.cinematic)).flatten();
        if let Some(ce) = movie {
            let _ = self.render_movie(ce, renderer);
        }
        if !open {
            self.cine = None;
        }
    }

    /// Renders a cinematic to a film next to the level (name.h264, 1280 x 720, 30 a second).
    pub fn render_movie(&mut self, cinematic: Entity, renderer: &mut hearth_render::Renderer) -> Result<std::path::PathBuf, String> {
        let name = self.game.world.get::<Name>(cinematic).map(|n| n.0.to_lowercase().replace(' ', "-")).unwrap_or_else(|| "cinematic".into());
        let path = self.folder.join(format!("{name}.h264"));
        match hearth_game::cinematics::render_movie(&mut self.game.world, renderer, cinematic, 30.0, (1280, 720), &path) {
            Ok(frames) => {
                self.note(format!("rendered {frames} pictures to {}", path.display()));
                Ok(path)
            }
            Err(e) => {
                self.note(format!("the movie couldn't be made: {e}"));
                Err(e)
            }
        }
    }

    fn cinematics_ui(&mut self, ui: &mut egui::Ui) {
        let mut pane = self.cine.clone().unwrap_or_default();
        let w = &self.game.world;
        let list: Vec<(Entity, String)> = w.query::<Cinematic>().map(|(e, _)| (e, w.get::<Name>(e).map(|n| n.0.clone()).unwrap_or_default())).collect();
        if pane.cinematic.is_none_or(|e| !w.has::<Cinematic>(e)) {
            pane.cinematic = list.first().map(|x| x.0);
        }
        ui.horizontal(|ui| {
            for (e, name) in &list {
                if ui.selectable_label(pane.cinematic == Some(*e), name).clicked() {
                    pane.cinematic = Some(*e);
                }
            }
            if ui.button("New cinematic").clicked() {
                let e = self.game.world.spawn_named(&format!("Cinematic {}", list.len() + 1), Transform::default());
                self.game.world.insert(e, Cinematic::default());
                pane.cinematic = Some(e);
                self.changed();
            }
        });
        let Some(ce) = pane.cinematic else {
            ui.weak("No cinematics in this level yet.");
            self.cine = Some(pane);
            return;
        };
        let Some(mut c) = self.game.world.get::<Cinematic>(ce).cloned() else { return };
        let before = c.clone();
        let cameras: Vec<String> = self.game.world.query::<View>().filter_map(|(e, _)| self.game.world.get::<Name>(e).map(|n| n.0.clone())).collect();
        let mut scrubbed = false;
        let mut edited = false;
        ui.horizontal(|ui| {
            if ui.button("|<").clicked() {
                c.time = 0.0;
                scrubbed = true;
            }
            if ui.button(if c.playing { "Pause" } else { "Play" }).clicked() {
                c.playing = !c.playing;
            }
            ui.checkbox(&mut c.looping, "Loop");
            edited |= ui.add(egui::DragValue::new(&mut c.length).range(0.5..=600.0).speed(0.1).prefix("Length ").suffix(" s")).changed();
            ui.label(format!("{:.2} s", c.time));
            ui.checkbox(&mut pane.look_through, "Look through the shot's camera");
            if ui.button("Render a movie").on_hover_text("Every moment of it, through its shots' cameras, as a film next to the level").clicked() {
                pane.movie = true;
            }
        });
        ui.separator();
        // The timeline.
        let rows = 2 + c.tracks.len() + c.values.len();
        let (label_w, row_h) = (150.0, 22.0);
        let width = ui.available_width().max(500.0);
        let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 20.0 + rows as f32 * row_h), egui::Sense::click_and_drag());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 6.0, egui::Color32::from_rgb(0x15, 0x13, 0x11));
        let track = egui::Rect::from_min_max(rect.min + egui::vec2(label_w, 0.0), rect.max - egui::vec2(8.0, 0.0));
        let len = c.length.max(0.1);
        let x_of = |t: f32| track.left() + track.width() * (t / len).clamp(0.0, 1.0);
        let step = if len > 30.0 { 5.0 } else if len > 8.0 { 1.0 } else { 0.5 };
        let mut t = 0.0;
        while t <= len + 1e-4 {
            let x = x_of(t);
            p.line_segment([egui::pos2(x, rect.top() + 14.0), egui::pos2(x, rect.bottom())], egui::Stroke::new(1.0, egui::Color32::from_gray(38)));
            p.text(egui::pos2(x + 2.0, rect.top() + 2.0), egui::Align2::LEFT_TOP, if step < 1.0 { format!("{t:.1}") } else { format!("{t:.0}") }, egui::FontId::proportional(10.0), egui::Color32::from_gray(120));
            t += step;
        }
        let row_y = |r: usize| rect.top() + 20.0 + r as f32 * row_h + row_h / 2.0;
        let text = egui::Color32::from_rgb(0xEC, 0xE6, 0xDE);
        // Shots: blocks from each cut to the next.
        p.text(egui::pos2(rect.left() + 8.0, row_y(0)), egui::Align2::LEFT_CENTER, "Camera shots", egui::FontId::proportional(12.0), text);
        for (k, s) in c.shots.iter().enumerate() {
            let end = c.shots.get(k + 1).map(|n| n.at).unwrap_or(len);
            let r = egui::Rect::from_min_max(egui::pos2(x_of(s.at) + 1.0, row_y(0) - 8.0), egui::pos2(x_of(end) - 1.0, row_y(0) + 8.0));
            p.rect_filled(r, 4.0, if k.is_multiple_of(2) { egui::Color32::from_rgb(0x5A, 0x3A, 0x22) } else { egui::Color32::from_rgb(0x3E, 0x2C, 0x20) });
            p.text(r.left_center() + egui::vec2(5.0, 0.0), egui::Align2::LEFT_CENTER, &s.camera, egui::FontId::proportional(11.0), text);
        }
        // Moments.
        p.text(egui::pos2(rect.left() + 8.0, row_y(1)), egui::Align2::LEFT_CENTER, "Moments", egui::FontId::proportional(12.0), text);
        for m in &c.moments {
            let at = egui::pos2(x_of(m.at), row_y(1));
            p.circle_filled(at, 4.5, egui::Color32::from_rgb(0xA8, 0xD8, 0x8C));
            p.text(at + egui::vec2(7.0, 0.0), egui::Align2::LEFT_CENTER, &m.line, egui::FontId::proportional(10.0), egui::Color32::from_gray(170));
        }
        // Each thing's keys.
        for (k, tr) in c.tracks.iter().enumerate() {
            let y = row_y(2 + k);
            p.text(egui::pos2(rect.left() + 8.0, y), egui::Align2::LEFT_CENTER, &tr.thing, egui::FontId::proportional(12.0), text);
            p.line_segment([egui::pos2(track.left(), y), egui::pos2(track.right(), y)], egui::Stroke::new(1.0, egui::Color32::from_gray(48)));
            for w in tr.keys.windows(2) {
                p.line_segment([egui::pos2(x_of(w[0].at), y), egui::pos2(x_of(w[1].at), y)], egui::Stroke::new(3.0, egui::Color32::from_rgb(0x6A, 0x48, 0x2A)));
            }
            for key in &tr.keys {
                let at = egui::pos2(x_of(key.at), y);
                p.add(egui::Shape::convex_polygon(vec![at + egui::vec2(0.0, -6.0), at + egui::vec2(6.0, 0.0), at + egui::vec2(0.0, 6.0), at + egui::vec2(-6.0, 0.0)], egui::Color32::from_rgb(0xF0, 0x8C, 0x3C), egui::Stroke::NONE));
            }
        }
        // Each number's keys (a component's number changing over time).
        for (k, vt) in c.values.iter().enumerate() {
            let y = row_y(2 + c.tracks.len() + k);
            p.text(egui::pos2(rect.left() + 8.0, y), egui::Align2::LEFT_CENTER, format!("{}: {} {}", vt.thing, vt.component, vt.field), egui::FontId::proportional(11.0), text);
            p.line_segment([egui::pos2(track.left(), y), egui::pos2(track.right(), y)], egui::Stroke::new(1.0, egui::Color32::from_gray(48)));
            for key in &vt.keys {
                p.circle_filled(egui::pos2(x_of(key.at), y), 5.0, egui::Color32::from_rgb(0x8C, 0xB4, 0xF0));
            }
        }
        let x = x_of(c.time);
        p.line_segment([egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())], egui::Stroke::new(2.0, egui::Color32::from_rgb(0xFF, 0xC8, 0x5A)));
        // Keys, cuts and moments dragged along the time (right-click one to take it away).
        // (row: 0 shots, 1 moments, 2.. things' keys, then numbers' keys; index in the row; where it is)
        let mut handles: Vec<(usize, usize, f32)> = Vec::new();
        handles.extend(c.shots.iter().enumerate().map(|(i, s)| (0, i, s.at)));
        handles.extend(c.moments.iter().enumerate().map(|(i, m)| (1, i, m.at)));
        for (k, tr) in c.tracks.iter().enumerate() {
            handles.extend(tr.keys.iter().enumerate().map(|(i, key)| (2 + k, i, key.at)));
        }
        for (k, vt) in c.values.iter().enumerate() {
            handles.extend(vt.keys.iter().enumerate().map(|(i, key)| (2 + c.tracks.len() + k, i, key.at)));
        }
        let mut moved: Option<(usize, usize, f32)> = None;
        let mut gone: Option<(usize, usize)> = None;
        let mut dropped = false;
        for (row, i, at) in handles {
            let centre = egui::pos2(x_of(at), if row == 0 { row_y(0) } else { row_y(row) });
            let r = ui.interact(egui::Rect::from_center_size(if row == 0 { centre - egui::vec2(-3.0, 0.0) } else { centre }, egui::vec2(12.0, 16.0)), ui.scope_id().with(("cine handle", row, i)), egui::Sense::click_and_drag());
            if r.hovered() || r.dragged() {
                p.circle_stroke(centre, 8.0, egui::Stroke::new(1.5, egui::Color32::WHITE));
            }
            if r.dragged() {
                if let Some(pos) = r.interact_pointer_pos() {
                    moved = Some((row, i, ((pos.x - track.left()) / track.width()).clamp(0.0, 1.0) * len));
                }
            }
            dropped |= r.drag_stopped();
            if r.secondary_clicked() {
                gone = Some((row, i));
            }
            r.on_hover_text(format!("{at:.2} s: drag it along; right-click to take it away"));
        }
        let tracks = c.tracks.len();
        if let Some((row, i, to)) = moved {
            match row {
                0 => c.shots[i].at = to,
                1 => c.moments[i].at = to,
                r if r < 2 + tracks => c.tracks[r - 2].keys[i].at = to,
                r => c.values[r - 2 - tracks].keys[i].at = to,
            }
            c.playing = false;
        }
        if let Some((row, i)) = gone {
            match row {
                0 => {
                    c.shots.remove(i);
                }
                1 => {
                    c.moments.remove(i);
                }
                r if r < 2 + tracks => {
                    c.tracks[r - 2].keys.remove(i);
                }
                r => {
                    c.values[r - 2 - tracks].keys.remove(i);
                }
            }
            edited = true;
        }
        if dropped {
            // Back in time order once it's let go.
            c.shots.sort_by(|a, b| a.at.total_cmp(&b.at));
            c.moments.sort_by(|a, b| a.at.total_cmp(&b.at));
            for t in &mut c.tracks {
                t.keys.sort_by(|a, b| a.at.total_cmp(&b.at));
            }
            for t in &mut c.values {
                t.keys.sort_by(|a, b| a.at.total_cmp(&b.at));
            }
            edited = true;
        }
        let on_handle = moved.is_some() || dropped || gone.is_some();
        if !on_handle && (response.dragged() || response.clicked()) {
            if let Some(pos) = response.interact_pointer_pos() {
                c.time = ((pos.x - track.left()) / track.width()).clamp(0.0, 1.0) * len;
                c.playing = false;
                scrubbed = true;
            }
        }
        ui.separator();
        // Adding to it, at the moment the line is on.
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("cine camera").selected_text(if pane.camera_pick.is_empty() { "a camera".to_string() } else { pane.camera_pick.clone() }).show_ui(ui, |ui| {
                for cam in &cameras {
                    ui.selectable_value(&mut pane.camera_pick, cam.clone(), cam);
                }
            });
            if ui.add_enabled(!pane.camera_pick.is_empty(), egui::Button::new("Cut to it here")).clicked() {
                c.add_shot(c.time, &pane.camera_pick);
                edited = true;
            }
            ui.separator();
            let picked = self.selected.filter(|&e| e != ce).and_then(|e| self.game.world.get::<Name>(e).map(|n| n.0.clone()).zip(self.game.world.get::<Transform>(e).copied()));
            let label = match &picked {
                Some((n, _)) => format!("Key {n} here"),
                None => "Key the picked thing here".into(),
            };
            if ui.add_enabled(picked.is_some(), egui::Button::new(label)).on_hover_text("Where it is now, at this moment; it moves smoothly between its keys").clicked() {
                if let Some((n, t)) = picked {
                    let (x, y, z) = t.rotation.to_euler(EulerRot::XYZ);
                    c.key(&n, PlaceKey { at: c.time, position: t.translation, turn: Vec3::new(x.to_degrees(), y.to_degrees(), z.to_degrees()), ease: Ease::InOut });
                    edited = true;
                }
            }
        });
        // A number of the picked thing's, keyed as it is now (change it in the thing's settings, key it again later).
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut pane.value_field).hint_text("Lamp.intensity").desired_width(160.0));
            let picked = self.selected.filter(|&e| e != ce).and_then(|e| self.game.world.get::<Name>(e).map(|n| (e, n.0.clone())));
            let reg = hearth_game::levels::registry();
            let now = picked.as_ref().zip(pane.value_field.split_once('.')).and_then(|((e, _), (comp, field))| {
                let comps = reg.save_one(&self.game.world, *e);
                let mut v = comps.get(comp)?;
                for part in field.split('.') {
                    v = match v {
                        serde_json::Value::Object(m) => m.get(part)?,
                        serde_json::Value::Array(a) => a.get(part.parse::<usize>().ok()?)?,
                        _ => return None,
                    };
                }
                v.as_f64().map(|n| n as f32)
            });
            let label = match (&picked, now) {
                (Some((_, n)), Some(v)) => format!("Key {n}'s {} ({v:.2}) here", pane.value_field),
                (Some(_), None) => "That thing has no such number".into(),
                _ => "Pick a thing to key a number".into(),
            };
            if ui.add_enabled(now.is_some(), egui::Button::new(label)).clicked() {
                if let (Some((_, name)), Some(v), Some((comp, field))) = (picked, now, pane.value_field.split_once('.')) {
                    let key = ValueKey { at: c.time, value: v, ease: Ease::InOut };
                    match c.values.iter_mut().find(|t| t.thing == name && t.component == comp && t.field == field) {
                        Some(t) => {
                            t.keys.retain(|k| (k.at - key.at).abs() > 0.03);
                            t.keys.push(key);
                            t.keys.sort_by(|a, b| a.at.total_cmp(&b.at));
                        }
                        None => c.values.push(ValueTrack { thing: name, component: comp.to_string(), field: field.to_string(), keys: vec![key] }),
                    }
                    edited = true;
                }
            }
        });
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut pane.moment_text).hint_text("a console line to run here").desired_width(260.0));
            if ui.add_enabled(!pane.moment_text.trim().is_empty(), egui::Button::new("Add the moment")).clicked() {
                c.moments.push(Moment { at: c.time, line: pane.moment_text.trim().to_string() });
                c.moments.sort_by(|a, b| a.at.total_cmp(&b.at));
                pane.moment_text.clear();
                edited = true;
            }
        });
        // Playing in the editor: time moves on here.
        if c.playing && self.playing.is_none() {
            let dt = ui.input(|i| i.stable_dt).min(0.1);
            c.time += dt;
            if c.time >= c.length {
                if c.looping {
                    c.time = c.time.rem_euclid(c.length.max(0.1));
                } else {
                    c.time = c.length;
                    c.playing = false;
                }
            }
            scrubbed = true;
            ui.ctx().request_repaint();
        }
        if scrubbed || edited {
            let cam = apply(&mut self.game.world, &c, c.time);
            if pane.look_through {
                if let Some(t) = cam.and_then(|e| self.game.world.get::<Transform>(e).copied()) {
                    self.look_like(t);
                }
            }
        }
        if let Some(x) = self.game.world.get_mut::<Cinematic>(ce) {
            // Where the line is and whether it's playing aren't edits; what's in it is.
            *x = c.clone();
        }
        if edited || c.looping != before.looping {
            self.changed();
        }
        self.cine = Some(pane);
    }

    /// Puts the editor's view where a camera thing is, looking the way it looks.
    fn look_like(&mut self, t: Transform) {
        let f = t.rotation * Vec3::Y;
        self.camera.eye = t.translation;
        // The editor camera looks along Rz(yaw) * Rx(pitch) * +Y.
        self.camera.yaw = (-f.x).atan2(f.y).to_degrees();
        self.camera.pitch = f.z.clamp(-1.0, 1.0).asin().to_degrees();
    }
}
