//! Cinematics (HearthCinematicsPane), as approved: the cutscene seen through its shot's camera, drawn by the engine
//! (the shot's name, the words being said); the timeline: play, where it is, and its rows (Cameras: the shots;
//! Voices: Voice Studio's lines; Sound; Lights: lamps flickering, going out or dimming; each thing's keys; each
//! number's keys; Moments: console lines), each clip dragged along, clicked to see it, right-clicked to take it
//! away; the chosen shot (its camera, move, lens, length and line) or clip; Add camera shot and Watch full screen.
//! Voice lines follow Voice Studio: a line made longer or shorter there moves everything after it.

use std::path::{Path, PathBuf};

use glam::{EulerRot, Vec3};
use hearth_game::cinematics::{apply, LightClip, LightEffect, Moment, PlaceKey, SoundClip, ValueKey, ValueTrack, VoiceClip};
use hearth_game::{Cinematic, Ease, View};
use hearth_world::{Entity, Name, Transform};

use crate::look;
use crate::Editor;

/// A clip on the timeline: its row and its place in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clip {
    Shot(usize),
    Voice(usize),
    Sound(usize),
    Light(usize),
    Moment(usize),
}

/// The cinematics window's own state.
#[derive(Clone, Debug, Default)]
pub struct CinePane {
    /// The cinematic being worked on.
    pub cinematic: Option<Entity>,
    pub camera_pick: String,
    pub moment_text: String,
    /// The editor's view looks through the shot's camera too.
    pub look_through: bool,
    /// Render a movie of it after this frame's window.
    pub movie: bool,
    /// Watch it full screen after this frame's window.
    pub watch: bool,
    /// Add a shot (a new camera where the view is when there's none) after this frame's window.
    pub add_shot: bool,
    /// The number to key on the picked thing: "Component.field" ("Lamp.intensity", "Lamp.color.0").
    pub value_field: String,
    pub selected: Option<Clip>,
    /// The preview's picture (drawn by the engine through the shot's camera): texture, id, size.
    pub picture: Option<(wgpu::Texture, egui::TextureId, [u32; 2])>,
    /// When Voice Studio's lines were last read.
    pub voices_read: Option<std::time::Instant>,
}

/// "1:42".
pub fn clock(t: f32) -> String {
    let s = t.max(0.0).round() as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

/// "Push in, 2 m", "Pull out, 1.5 m", "Holds still".
pub fn move_words(push: f32) -> String {
    let m = |v: f32| {
        let s = format!("{v:.1}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    };
    if push > 0.01 {
        format!("Push in, {} m", m(push))
    } else if push < -0.01 {
        format!("Pull out, {} m", m(-push))
    } else {
        "Holds still".into()
    }
}

/// Voice Studio's lines (from `<project>/Voice/voice_lines.json`): (scene, id, who, text, recording from the
/// project's folder, seconds) for each made one.
pub fn studio_lines(project: &Path) -> Vec<(String, String, String, String, String, f32)> {
    let Ok(text) = std::fs::read_to_string(project.join("Voice").join("voice_lines.json")) else { return Vec::new() };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { return Vec::new() };
    let mut out = Vec::new();
    for s in v["scenes"].as_array().into_iter().flatten() {
        for l in s["lines"].as_array().into_iter().flatten() {
            let Some(file) = l["made"]["file"].as_str() else { continue };
            let id = l["id"].as_i64().map(|i| i.to_string()).or_else(|| l["id"].as_str().map(str::to_string)).unwrap_or_default();
            out.push((s["name"].as_str().unwrap_or("").to_string(), id, l["who"].as_str().unwrap_or("Someone").to_string(), l["text"].as_str().unwrap_or("").to_string(), format!("Voice/{file}"), l["made"]["seconds"].as_f64().unwrap_or(0.0) as f32));
        }
    }
    out
}

/// A clip's short name: "Halvorsen 3" for Director Halvorsen's line 3.
pub fn line_name(who: &str, id: &str) -> String {
    format!("{} {id}", who.split_whitespace().last().unwrap_or(who))
}

/// Moves everything at or after `from` by `by` seconds (a voice line got longer or shorter), and the length too.
pub fn shift_after(c: &mut Cinematic, from: f32, by: f32) {
    let moved = |at: &mut f32| {
        if *at >= from - 1e-4 {
            *at = (*at + by).max(0.0);
        }
    };
    c.shots.iter_mut().for_each(|s| moved(&mut s.at));
    c.voices.iter_mut().for_each(|s| moved(&mut s.at));
    c.sounds.iter_mut().for_each(|s| moved(&mut s.at));
    c.lights.iter_mut().for_each(|s| moved(&mut s.at));
    c.moments.iter_mut().for_each(|s| moved(&mut s.at));
    c.tracks.iter_mut().flat_map(|t| t.keys.iter_mut()).for_each(|k| moved(&mut k.at));
    c.values.iter_mut().flat_map(|t| t.keys.iter_mut()).for_each(|k| moved(&mut k.at));
    c.length = (c.length + by).max(0.5);
}

/// Brings each voice line up to date with Voice Studio (its words, recording and length). Gives how many changed.
pub fn follow_studio(c: &mut Cinematic, lines: &[(String, String, String, String, String, f32)]) -> usize {
    let mut changed = 0;
    for k in 0..c.voices.len() {
        let v = c.voices[k].clone();
        let Some((_, _, who, text, file, seconds)) = lines.iter().find(|l| l.0 == v.scene && l.1 == v.id) else { continue };
        if (seconds - v.length).abs() > 0.02 {
            let end = v.at + v.length;
            shift_after(c, end, seconds - v.length);
            changed += 1;
        }
        let x = &mut c.voices[k];
        if x.text != *text || x.file != *file || (x.length - seconds).abs() > 0.02 {
            changed += (x.text != *text || x.file != *file) as usize;
            x.text = text.clone();
            x.file = file.clone();
            x.length = *seconds;
            x.name = line_name(who, &x.id);
        }
    }
    changed
}

impl Editor {
    pub(crate) fn sync_cine_preview(&mut self, egui_renderer: &mut egui_wgpu::Renderer, renderer: &hearth_render::Renderer) {
        let Some(pane) = &mut self.cine else { return };
        let size = [renderer.width, renderer.height];
        match &pane.picture {
            Some((_, _, now)) if *now == size => {}
            Some((_, id, _)) => {
                let id = *id;
                let t = renderer.picture_copy_target(size[0], size[1]);
                egui_renderer.update_egui_texture_from_wgpu_texture(renderer.device(), &t.create_view(&wgpu::TextureViewDescriptor::default()), wgpu::FilterMode::Linear, id);
                pane.picture = Some((t, id, size));
            }
            None => {
                let t = renderer.picture_copy_target(size[0], size[1]);
                let id = egui_renderer.register_native_texture(renderer.device(), &t.create_view(&wgpu::TextureViewDescriptor::default()), wgpu::FilterMode::Linear);
                pane.picture = Some((t, id, size));
            }
        }
    }

    /// Draws the preview through the shot's camera (before the level).
    pub(crate) fn cine_frame(&mut self, renderer: &mut hearth_render::Renderer) {
        let Some(pane) = &self.cine else { return };
        let Some(target) = pane.picture.as_ref().map(|p| p.0.clone()) else { return };
        let Some(ce) = pane.cinematic else { return };
        let Some(c) = self.game.world.get::<Cinematic>(ce) else { return };
        let Some(cam) = c.shot_at(c.time).map(str::to_string).and_then(|n| self.game.world.query::<Name>().find(|(e, x)| x.0 == n && self.game.world.has::<View>(*e)).map(|(e, _)| e)) else { return };
        let Some(camera) = hearth_game::cameras::camera_of(&self.game.world, cam) else { return };
        let mut scene = self.scene.clone();
        scene.camera = camera;
        scene.lines.clear();
        match renderer.draw_offscreen(&scene) {
            Ok(()) => {
                renderer.copy_picture_to(&target);
            }
            Err(e) => self.note(e),
        }
    }

    pub(crate) fn cinematics_box(&mut self, ui: &mut egui::Ui, renderer: &mut hearth_render::Renderer) {
        if self.cine.is_none() {
            return;
        }
        let mut close = false;
        if crate::tabs::shown(ui.ctx(), "Cinematics") {
            crate::tabs::place(ui.ctx(), egui::Window::new("Cinematics").title_bar(false).default_size([1580.0, 880.0]).fade_in(false), "Cinematics").show(ui.ctx(), |ui| {
                crate::tabs::fill(ui);
                ui.set_min_size(egui::vec2(1100.0, 640.0));
                close = self.cinematics_ui(ui);
            });
        }
        let movie = self.cine.as_mut().and_then(|p| std::mem::take(&mut p.movie).then_some(p.cinematic)).flatten();
        if let Some(ce) = movie {
            let _ = self.render_movie(ce, renderer);
        }
        if self.cine.as_mut().is_some_and(|p| std::mem::take(&mut p.add_shot)) {
            self.add_camera_shot(renderer);
        }
        if let Some(ce) = self.cine.as_mut().and_then(|p| std::mem::take(&mut p.watch).then_some(p.cinematic)).flatten() {
            self.watch_full_screen(ce);
        }
        if close {
            // Lamps and the shot's camera as they were.
            hearth_game::cinematics::settle(&mut self.game.world);
            self.cine = None;
        }
    }

    /// A shot at the line through the camera picked (or the first camera; or a new camera where the view is).
    pub fn add_camera_shot(&mut self, renderer: &mut hearth_render::Renderer) {
        let Some(ce) = self.cine.as_ref().and_then(|p| p.cinematic) else { return };
        let picked = self.cine.as_ref().map(|p| p.camera_pick.clone()).filter(|s| !s.is_empty());
        let first = self.game.world.query::<View>().find_map(|(e, _)| self.game.world.get::<Name>(e).map(|n| n.0.clone()));
        let camera = match picked.or(first) {
            Some(n) => n,
            None => {
                let e = self.add_camera(renderer);
                let n = format!("Shot camera {}", self.game.world.query::<View>().count());
                if let Some(x) = self.game.world.get_mut::<Name>(e) {
                    x.0 = n.clone();
                }
                n
            }
        };
        if let Some(c) = self.game.world.get_mut::<Cinematic>(ce) {
            let at = c.time;
            c.add_shot(at, &camera);
            let k = c.shots.iter().position(|s| (s.at - at).abs() < 1e-4).unwrap_or(0);
            if let Some(p) = &mut self.cine {
                p.selected = Some(Clip::Shot(k));
            }
        }
        self.changed();
    }

    /// Plays it full screen from the start in the game's own window (the level as it is now).
    fn watch_full_screen(&mut self, ce: Entity) {
        let before = self.game.world.get::<Cinematic>(ce).map(|c| (c.playing, c.time));
        if let Some(c) = self.game.world.get_mut::<Cinematic>(ce) {
            c.playing = true;
            c.time = 0.0;
        }
        let started = self.play_full_screen();
        if let (Some((playing, time)), Some(c)) = (before, self.game.world.get_mut::<Cinematic>(ce)) {
            c.playing = playing;
            c.time = time;
        }
        match started {
            Ok(child) => {
                self.full_screen = Some(child);
                self.note("the cinematic plays full screen in its own window (Esc or Alt+F4 to come back)");
            }
            Err(e) => self.note(e),
        }
    }

    /// Renders a cinematic to films next to the level, 30 a second: landscape (name.h264, 1280 x 720) and, from the
    /// same render, vertical (name-vertical.h264, 720 x 1280) unless the cinematic turns that off (the owner's rule:
    /// every video in both shapes). The cinematic's lens gives depth of field and motion blur.
    pub fn render_movie(&mut self, cinematic: Entity, renderer: &mut hearth_render::Renderer) -> Result<PathBuf, String> {
        let name = self.game.world.get::<Name>(cinematic).map(|n| n.0.to_lowercase().replace(' ', "-")).unwrap_or_else(|| "cinematic".into());
        let path = self.folder.join(format!("{name}.h264"));
        let vertical = self.folder.join(format!("{name}-vertical.h264"));
        match hearth_game::cinematics::render_movie_shapes(&mut self.game.world, renderer, cinematic, 30.0, (1280, 720), &path, Some(&vertical)) {
            Ok(made) => {
                match &made.vertical {
                    Some(v) => self.note(format!("rendered {} pictures to {} and {}", made.frames, path.display(), v.display())),
                    None => self.note(format!("rendered {} pictures to {}", made.frames, path.display())),
                }
                Ok(path)
            }
            Err(e) => {
                self.note(format!("the movie couldn't be made: {e}"));
                Err(e)
            }
        }
    }

    /// The window; true when it's closed.
    fn cinematics_ui(&mut self, ui: &mut egui::Ui) -> bool {
        let mut close = false;
        let mut pane = self.cine.clone().unwrap_or_default();
        let project = crate::hub::project_of(&self.folder).unwrap_or_else(|| self.folder.clone());
        self.game.world.insert_resource(hearth_game::cinematics::ProjectFolder(project.clone()));
        let list: Vec<(Entity, String)> = {
            let w = &self.game.world;
            w.query::<Cinematic>().map(|(e, _)| (e, w.get::<Name>(e).map(|n| n.0.clone()).unwrap_or_default())).collect()
        };
        if pane.cinematic.is_none_or(|e| !self.game.world.has::<Cinematic>(e)) {
            pane.cinematic = list.first().map(|x| x.0);
        }
        let cameras: Vec<String> = self.game.world.query::<View>().filter_map(|(e, _)| self.game.world.get::<Name>(e).map(|n| n.0.clone())).collect();
        let current = pane.cinematic.and_then(|e| self.game.world.get::<Cinematic>(e).cloned());
        let name = pane.cinematic.and_then(|e| list.iter().find(|x| x.0 == e)).map(|x| x.1.clone()).unwrap_or_else(|| "No cinematic".into());
        // The top: the camera, Cinematics, which one and how long (a menu of them); Add camera shot, Watch full screen.
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::hover());
            ui.painter().rect_filled(r, egui::CornerRadius::same(9), look::EMBER);
            look::icon(ui.painter(), r.center(), 15.0, look::Icon::Camera, look::ON_EMBER);
            ui.vertical(|ui| {
                ui.label(egui::RichText::new("Cinematics").strong().color(look::TEXT));
                let sub = ui.add(egui::Label::new(egui::RichText::new(format!("{name} · {}", current.as_ref().map(|c| clock(c.length)).unwrap_or_default())).small().color(look::DIM)).sense(egui::Sense::click())).on_hover_text("The level's cinematics, or a new one");
                egui::Popup::menu(&sub).show(|ui| {
                    for (e, n) in &list {
                        if ui.selectable_label(pane.cinematic == Some(*e), n).clicked() {
                            pane.cinematic = Some(*e);
                            pane.selected = None;
                        }
                    }
                    ui.separator();
                    if ui.button("New cinematic").clicked() {
                        let e = self.game.world.spawn_named(&format!("Cinematic {}", list.len() + 1), Transform::default());
                        self.game.world.insert(e, Cinematic::default());
                        pane.cinematic = Some(e);
                        pane.selected = None;
                        self.changed();
                    }
                });
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(look::pill_button("Close")).clicked() {
                    close = true;
                }
                let has = current.is_some();
                if ui.add_enabled(has && self.playing.is_none(), look::ember_button("Watch full screen")).on_hover_text("From the start, in the game's own window").on_disabled_hover_text(if has { "Already playing" } else { "Make a cinematic first" }).clicked() {
                    pane.watch = true;
                }
                if ui.add_enabled(has, look::pill_button("Add camera shot")).on_hover_text("A cut here, to the camera picked below (or a new camera where the view is)").on_disabled_hover_text("Make a cinematic first").clicked() {
                    pane.add_shot = true;
                }
            });
        });
        ui.add_space(8.0);
        let (Some(ce), Some(mut c)) = (pane.cinematic, current) else {
            ui.add_space(60.0);
            ui.vertical_centered(|ui| {
                ui.label(egui::RichText::new("No cinematics in this level yet.").color(look::DIM));
                ui.add_space(8.0);
                if ui.add(look::ember_button("New cinematic")).clicked() {
                    let e = self.game.world.spawn_named("Cinematic 1", Transform::default());
                    self.game.world.insert(e, Cinematic::default());
                    pane.cinematic = Some(e);
                    self.changed();
                }
            });
            self.cine = Some(pane);
            return close;
        };
        let before = c.clone();
        let mut scrubbed = false;
        let mut edited = false;
        // Voice Studio's lines (read every few seconds): the cinematic's lines follow them.
        let studio = studio_lines(&project);
        if pane.voices_read.is_none_or(|t| t.elapsed().as_secs_f32() > 3.0) {
            pane.voices_read = Some(std::time::Instant::now());
            if follow_studio(&mut c, &studio) > 0 {
                edited = true;
            }
        }
        let h = ui.available_height().min(ui.ctx().content_rect().height() - 130.0).max(420.0);
        let right_w = 300.0;
        let left_w = (ui.available_width() - right_w - 12.0).max(480.0);
        let len = c.length.max(0.1);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(left_w);
                // Through the shot's camera.
                let view_h = (h * 0.52).max(240.0);
                let (rect, _) = ui.allocate_exact_size(egui::vec2(left_w, view_h), egui::Sense::hover());
                ui.painter().rect_filled(rect, egui::CornerRadius::same(12), egui::Color32::from_rgb(0x15, 0x17, 0x1B));
                let shot_k = c.shots.iter().rposition(|s| s.at <= c.time);
                match (&pane.picture, shot_k) {
                    (Some((_, id, size)), Some(_)) => {
                        let (tw, th) = (size[0] as f32, size[1] as f32);
                        let (ta, ra) = (tw / th.max(1.0), rect.width() / rect.height().max(1.0));
                        let uv = if ra > ta { let v = ta / ra; egui::Rect::from_min_max(egui::pos2(0.0, 0.5 - v / 2.0), egui::pos2(1.0, 0.5 + v / 2.0)) } else { let u = ra / ta; egui::Rect::from_min_max(egui::pos2(0.5 - u / 2.0, 0.0), egui::pos2(0.5 + u / 2.0, 1.0)) };
                        egui::Image::new(egui::load::SizedTexture::new(*id, rect.size())).uv(uv).corner_radius(12).paint_at(ui, rect);
                    }
                    _ => {
                        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "No shot here yet: Add camera shot cuts to a camera", egui::FontId::proportional(13.0), look::DIM);
                    }
                }
                if let Some(k) = shot_k {
                    let s = &c.shots[k];
                    let words = if s.name.is_empty() { format!("Shot {} · {}", k + 1, s.camera) } else { format!("Shot {} · {}", k + 1, s.name) };
                    chip(ui, rect.min + egui::vec2(14.0, 14.0), &words);
                }
                if let Some(v) = c.voices.iter().find(|v| c.time >= v.at && c.time < v.at + v.length.max(0.5)).filter(|v| !v.text.is_empty()) {
                    let g = ui.painter().layout(v.text.clone(), egui::FontId::proportional(15.0), egui::Color32::WHITE, rect.width() * 0.7);
                    let at = egui::pos2(rect.center().x - g.size().x / 2.0, rect.bottom() - 30.0 - g.size().y);
                    ui.painter().rect_filled(egui::Rect::from_min_size(at - egui::vec2(14.0, 7.0), g.size() + egui::vec2(28.0, 14.0)), egui::CornerRadius::same(6), egui::Color32::from_rgba_unmultiplied(0, 0, 0, 200));
                    ui.painter().galley(at, g, egui::Color32::WHITE);
                }
                ui.add_space(10.0);
                // The timeline.
                egui::Frame::new().fill(look::PANEL).stroke(egui::Stroke::new(1.0, look::LINE)).corner_radius(egui::CornerRadius::same(12)).inner_margin(egui::Margin::same(12)).show(ui, |ui| {
                    ui.set_width(left_w - 24.0);
                    ui.set_min_height(h - view_h - 36.0);
                    ui.horizontal(|ui| {
                        let (r, resp) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::click());
                        ui.painter().circle_filled(r.center(), 17.0, look::EMBER);
                        if c.playing {
                            for dx in [-4.0, 4.0] {
                                ui.painter().rect_filled(egui::Rect::from_center_size(r.center() + egui::vec2(dx, 0.0), egui::vec2(4.0, 12.0)), 1.0, look::ON_EMBER);
                            }
                        } else {
                            let ctr = r.center() + egui::vec2(1.5, 0.0);
                            ui.painter().add(egui::Shape::convex_polygon(vec![ctr + egui::vec2(-4.5, -6.5), ctr + egui::vec2(6.5, 0.0), ctr + egui::vec2(-4.5, 6.5)], look::ON_EMBER, egui::Stroke::NONE));
                        }
                        if resp.on_hover_text("Play or pause").clicked() {
                            if !c.playing && c.time >= c.length - 1e-3 {
                                c.time = 0.0;
                            }
                            c.playing = !c.playing;
                        }
                        ui.add_space(6.0);
                        ui.label(egui::RichText::new(format!("{} / {}", clock(c.time), clock(c.length))).monospace().size(14.0).color(look::TEXT));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let add = ui.add(look::pill_button("Add…")).on_hover_text("A voice line, a sound, a light change or a moment, here");
                            egui::Popup::menu(&add).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                                ui.set_width(320.0);
                                ui.menu_button("A voice line (Voice Studio)", |ui| {
                                    if studio.is_empty() {
                                        ui.label(egui::RichText::new("No lines made in Voice Studio yet.").color(look::DIM));
                                    }
                                    for (scene, id, who, text, file, seconds) in &studio {
                                        let label = format!("{} · {}: {}", scene, line_name(who, id), text.chars().take(40).collect::<String>());
                                        if ui.button(label).clicked() {
                                            c.voices.push(VoiceClip { at: c.time, scene: scene.clone(), id: id.clone(), name: line_name(who, id), text: text.clone(), file: file.clone(), length: *seconds });
                                            pane.selected = Some(Clip::Voice(c.voices.len() - 1));
                                            edited = true;
                                            ui.close();
                                        }
                                    }
                                });
                                if ui.button("A sound file…").clicked() {
                                    match crate::import_pane::pick_files() {
                                        Ok(files) => {
                                            for f in files {
                                                let length = crate::mixer_pane::waveform(&f, 8).map(|(l, _)| l).unwrap_or(2.0);
                                                let file = f.strip_prefix(&project).map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|_| f.to_string_lossy().into_owned());
                                                let name = f.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                                                c.sounds.push(SoundClip { at: c.time, length, name, file });
                                                pane.selected = Some(Clip::Sound(c.sounds.len() - 1));
                                                edited = true;
                                            }
                                        }
                                        Err(e) => self.notes.push(e),
                                    }
                                    ui.close();
                                }
                                for (effect, word) in [(LightEffect::Flicker, "Lights flicker"), (LightEffect::Off, "Lights go out"), (LightEffect::Dim, "Lights dim")] {
                                    if ui.button(word).clicked() {
                                        c.lights.push(LightClip { at: c.time, length: 2.0, name: word.to_string(), effect, lamps: String::new() });
                                        pane.selected = Some(Clip::Light(c.lights.len() - 1));
                                        edited = true;
                                        ui.close();
                                    }
                                }
                                ui.separator();
                                ui.horizontal(|ui| {
                                    ui.add(egui::TextEdit::singleline(&mut pane.moment_text).hint_text("a console line to run here").desired_width(200.0));
                                    if ui.add_enabled(!pane.moment_text.trim().is_empty(), egui::Button::new("Add the moment")).clicked() {
                                        c.moments.push(Moment { at: c.time, line: pane.moment_text.trim().to_string() });
                                        c.moments.sort_by(|a, b| a.at.total_cmp(&b.at));
                                        pane.moment_text.clear();
                                        edited = true;
                                    }
                                });
                            });
                        });
                    });
                    ui.add_space(6.0);
                    let label_w = 120.0;
                    let row_h = 26.0;
                    let rows = 5 + c.tracks.len() + c.values.len();
                    let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), rows as f32 * row_h + 8.0), egui::Sense::click_and_drag());
                    let p = ui.painter_at(rect);
                    let track = egui::Rect::from_min_max(rect.min + egui::vec2(label_w, 0.0), rect.max);
                    let x_of = |t: f32| track.left() + track.width() * (t / len).clamp(0.0, 1.0);
                    let row_r = |r: usize| egui::Rect::from_min_size(egui::pos2(track.left(), rect.top() + 4.0 + r as f32 * row_h), egui::vec2(track.width(), row_h - 6.0));
                    // (clip, row, start, end, label, colour)
                    let mut clips: Vec<(Clip, usize, f32, f32, String, egui::Color32)> = Vec::new();
                    let colour = |hex: u32| egui::Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8);
                    for (k, s) in c.shots.iter().enumerate() {
                        let end = c.shots.get(k + 1).map(|n| n.at).unwrap_or(len);
                        clips.push((Clip::Shot(k), 0, s.at, end, if s.name.is_empty() { format!("Shot {} {}", k + 1, s.camera) } else { format!("Shot {} {}", k + 1, s.name) }, colour(0xE8743B)));
                    }
                    for (k, v) in c.voices.iter().enumerate() {
                        clips.push((Clip::Voice(k), 1, v.at, v.at + v.length.max(0.3), v.name.clone(), colour(0x9AB8E8)));
                    }
                    for (k, s) in c.sounds.iter().enumerate() {
                        clips.push((Clip::Sound(k), 2, s.at, s.at + s.length.max(0.3), s.name.clone(), colour(0xC9B46A)));
                    }
                    for (k, l) in c.lights.iter().enumerate() {
                        clips.push((Clip::Light(k), 3, l.at, l.at + l.length.max(0.3), l.name.clone(), colour(0x7FE0A0)));
                    }
                    let names = ["Cameras", "Voices", "Sound", "Lights"];
                    for (r, n) in names.iter().enumerate() {
                        p.text(egui::pos2(rect.left(), row_r(r).center().y), egui::Align2::LEFT_CENTER, *n, egui::FontId::proportional(12.5), look::SOFT);
                        p.rect_filled(row_r(r), egui::CornerRadius::same(5), egui::Color32::from_rgb(0x13, 0x11, 0x10));
                    }
                    let mut drag: Option<(Clip, f32)> = None;
                    let mut gone: Option<Clip> = None;
                    let mut dropped = false;
                    for (clip, row, start, end, label, col) in &clips {
                        let rr = row_r(*row);
                        let r = egui::Rect::from_min_max(egui::pos2(x_of(*start) + 1.0, rr.top() + 2.0), egui::pos2((x_of(*end) - 1.0).max(x_of(*start) + 6.0), rr.bottom() - 2.0));
                        let on = pane.selected == Some(*clip);
                        p.rect_filled(r, egui::CornerRadius::same(4), col.gamma_multiply(if on { 0.9 } else { 0.55 }));
                        if on {
                            p.rect_stroke(r, egui::CornerRadius::same(4), egui::Stroke::new(1.5, look::TEXT), egui::StrokeKind::Inside);
                        }
                        let g = p.layout_no_wrap(label.clone(), egui::FontId::proportional(11.0), look::TEXT);
                        if g.size().x < r.width() - 8.0 {
                            p.galley(egui::pos2(r.left() + 5.0, r.center().y - g.size().y / 2.0), g, look::TEXT);
                        }
                        let resp = ui.interact(r, ui.scope_id().with(("cine clip", format!("{clip:?}"))), egui::Sense::click_and_drag()).on_hover_text(format!("{label}: {:.1} s to {:.1} s (drag it along; right-click to take it away)", start, end));
                        if resp.clicked() {
                            pane.selected = Some(*clip);
                        }
                        if resp.dragged() {
                            let dx = resp.drag_delta().x / track.width() * len;
                            drag = Some((*clip, dx));
                        }
                        dropped |= resp.drag_stopped();
                        if resp.secondary_clicked() {
                            gone = Some(*clip);
                        }
                    }
                    // Each thing's keys, each number's keys, and the moments.
                    let mut handles: Vec<(usize, usize, f32)> = Vec::new();
                    for (k, tr) in c.tracks.iter().enumerate() {
                        let rr = row_r(4 + k);
                        p.text(egui::pos2(rect.left(), rr.center().y), egui::Align2::LEFT_CENTER, &tr.thing, egui::FontId::proportional(12.0), look::SOFT);
                        p.line_segment([rr.left_center(), rr.right_center()], egui::Stroke::new(1.0, look::LINE));
                        for wk in tr.keys.windows(2) {
                            p.line_segment([egui::pos2(x_of(wk[0].at), rr.center().y), egui::pos2(x_of(wk[1].at), rr.center().y)], egui::Stroke::new(3.0, egui::Color32::from_rgb(0x6A, 0x48, 0x2A)));
                        }
                        for (i, key) in tr.keys.iter().enumerate() {
                            let at = egui::pos2(x_of(key.at), rr.center().y);
                            p.add(egui::Shape::convex_polygon(vec![at + egui::vec2(0.0, -6.0), at + egui::vec2(6.0, 0.0), at + egui::vec2(0.0, 6.0), at + egui::vec2(-6.0, 0.0)], look::EMBER, egui::Stroke::NONE));
                            handles.push((4 + k, i, key.at));
                        }
                    }
                    for (k, vt) in c.values.iter().enumerate() {
                        let rr = row_r(4 + c.tracks.len() + k);
                        p.text(egui::pos2(rect.left(), rr.center().y), egui::Align2::LEFT_CENTER, format!("{} {}", vt.thing, vt.field), egui::FontId::proportional(11.5), look::SOFT);
                        p.line_segment([rr.left_center(), rr.right_center()], egui::Stroke::new(1.0, look::LINE));
                        for (i, key) in vt.keys.iter().enumerate() {
                            p.circle_filled(egui::pos2(x_of(key.at), rr.center().y), 5.0, egui::Color32::from_rgb(0x8C, 0xB4, 0xF0));
                            handles.push((4 + c.tracks.len() + k, i, key.at));
                        }
                    }
                    let moments_row = 4 + c.tracks.len() + c.values.len();
                    let rr = row_r(moments_row);
                    p.text(egui::pos2(rect.left(), rr.center().y), egui::Align2::LEFT_CENTER, "Moments", egui::FontId::proportional(12.5), look::SOFT);
                    for (k, m) in c.moments.iter().enumerate() {
                        let at = egui::pos2(x_of(m.at), rr.center().y);
                        p.circle_filled(at, 5.0, egui::Color32::from_rgb(0xA8, 0xD8, 0x8C));
                        let mr = ui.interact(egui::Rect::from_center_size(at, egui::vec2(12.0, 16.0)), ui.scope_id().with(("cine moment", k)), egui::Sense::click_and_drag()).on_hover_text(format!("{:.2} s: {} (drag it along; right-click to take it away)", m.at, m.line));
                        if mr.clicked() {
                            pane.selected = Some(Clip::Moment(k));
                        }
                        if mr.dragged() {
                            drag = Some((Clip::Moment(k), mr.drag_delta().x / track.width() * len));
                        }
                        dropped |= mr.drag_stopped();
                        if mr.secondary_clicked() {
                            gone = Some(Clip::Moment(k));
                        }
                    }
                    let mut key_moved: Option<(usize, usize, f32)> = None;
                    let mut key_gone: Option<(usize, usize)> = None;
                    for (row, i, at) in handles {
                        let centre = egui::pos2(x_of(at), row_r(row).center().y);
                        let r = ui.interact(egui::Rect::from_center_size(centre, egui::vec2(12.0, 16.0)), ui.scope_id().with(("cine key", row, i)), egui::Sense::click_and_drag());
                        if r.dragged() {
                            if let Some(pos) = r.interact_pointer_pos() {
                                key_moved = Some((row, i, ((pos.x - track.left()) / track.width()).clamp(0.0, 1.0) * len));
                            }
                        }
                        dropped |= r.drag_stopped();
                        if r.secondary_clicked() {
                            key_gone = Some((row, i));
                        }
                        r.on_hover_text(format!("{at:.2} s: drag it along; right-click to take it away"));
                    }
                    // Where it is now.
                    let x = x_of(c.time);
                    p.line_segment([egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())], egui::Stroke::new(2.0, look::TEXT));
                    let tracks = c.tracks.len();
                    if let Some((clip, dx)) = drag {
                        let mv = |at: &mut f32| *at = (*at + dx).clamp(0.0, len);
                        match clip {
                            Clip::Shot(k) => mv(&mut c.shots[k].at),
                            Clip::Voice(k) => mv(&mut c.voices[k].at),
                            Clip::Sound(k) => mv(&mut c.sounds[k].at),
                            Clip::Light(k) => mv(&mut c.lights[k].at),
                            Clip::Moment(k) => mv(&mut c.moments[k].at),
                        }
                        c.playing = false;
                    }
                    if let Some((row, i, to)) = key_moved {
                        if row < 4 + tracks {
                            c.tracks[row - 4].keys[i].at = to;
                        } else {
                            c.values[row - 4 - tracks].keys[i].at = to;
                        }
                        c.playing = false;
                    }
                    if let Some(clip) = gone {
                        match clip {
                            Clip::Shot(k) => {
                                c.shots.remove(k);
                            }
                            Clip::Voice(k) => {
                                c.voices.remove(k);
                            }
                            Clip::Sound(k) => {
                                c.sounds.remove(k);
                            }
                            Clip::Light(k) => {
                                c.lights.remove(k);
                            }
                            Clip::Moment(k) => {
                                c.moments.remove(k);
                            }
                        }
                        pane.selected = None;
                        edited = true;
                    }
                    if let Some((row, i)) = key_gone {
                        if row < 4 + tracks {
                            c.tracks[row - 4].keys.remove(i);
                        } else {
                            c.values[row - 4 - tracks].keys.remove(i);
                        }
                        edited = true;
                    }
                    if dropped {
                        // Back in time order once it's let go (the chosen shot stays chosen).
                        let chosen = match pane.selected {
                            Some(Clip::Shot(k)) => c.shots.get(k).cloned(),
                            _ => None,
                        };
                        c.shots.sort_by(|a, b| a.at.total_cmp(&b.at));
                        if let Some(s) = chosen {
                            pane.selected = c.shots.iter().position(|x| *x == s).map(Clip::Shot);
                        }
                        c.moments.sort_by(|a, b| a.at.total_cmp(&b.at));
                        for t in &mut c.tracks {
                            t.keys.sort_by(|a, b| a.at.total_cmp(&b.at));
                        }
                        for t in &mut c.values {
                            t.keys.sort_by(|a, b| a.at.total_cmp(&b.at));
                        }
                        edited = true;
                    }
                    let on_something = drag.is_some() || key_moved.is_some() || dropped || gone.is_some() || key_gone.is_some();
                    if !on_something && (response.dragged() || response.clicked()) {
                        if let Some(pos) = response.interact_pointer_pos() {
                            c.time = ((pos.x - track.left()) / track.width()).clamp(0.0, 1.0) * len;
                            c.playing = false;
                            scrubbed = true;
                        }
                    }
                });
            });
            // What's chosen.
            look::card().show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(right_w - 26.0);
                    ui.set_min_height(h - 26.0);
                    let row = |ui: &mut egui::Ui, what: &str, add: &mut dyn FnMut(&mut egui::Ui)| {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(what).color(look::DIM));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| add(ui));
                        });
                    };
                    match pane.selected {
                        Some(Clip::Shot(k)) if k < c.shots.len() => {
                            ui.label(egui::RichText::new(format!("Shot {}", k + 1)).strong().color(look::TEXT));
                            ui.add_space(4.0);
                            let end = c.shots.get(k + 1).map(|n| n.at).unwrap_or(c.length);
                            let line = c.voices.iter().find(|v| v.at < end && v.at + v.length > c.shots[k].at).map(|v| v.name.clone());
                            let s = &mut c.shots[k];
                            edited |= ui.add(egui::TextEdit::singleline(&mut s.name).hint_text("What it shows (Briefing room, slow push in)").desired_width(f32::INFINITY)).changed();
                            row(ui, "Camera", &mut |ui| {
                                egui::ComboBox::from_id_salt("shot camera").selected_text(s.camera.clone()).show_ui(ui, |ui| {
                                    for cam in &cameras {
                                        if ui.selectable_label(s.camera == *cam, cam).clicked() {
                                            s.camera = cam.clone();
                                            edited = true;
                                        }
                                    }
                                });
                            });
                            row(ui, "Move", &mut |ui| {
                                ui.label(egui::RichText::new(move_words(s.push)).color(look::TEXT));
                            });
                            edited |= ui.add(egui::Slider::new(&mut s.push, -5.0..=5.0).show_value(false).trailing_fill(true)).on_hover_text("Push in (right) or pull out (left), in metres over the shot").changed();
                            row(ui, "Lens", &mut |ui| {
                                ui.label(egui::RichText::new(if s.lens > 0.0 { format!("{:.0} mm", s.lens) } else { "The camera's own".into() }).color(look::TEXT));
                            });
                            edited |= ui.add(egui::Slider::new(&mut s.lens, 0.0..=135.0).show_value(false).trailing_fill(true)).on_hover_text("Wide (14 mm) to close (135 mm); all the way left: the camera's own").changed();
                            let mut length = end - s.at;
                            row(ui, "Length", &mut |ui| {
                                if ui.add(egui::DragValue::new(&mut length).range(0.2..=600.0).speed(0.05).suffix(" s")).changed() {
                                    edited = true;
                                }
                            });
                            let start = c.shots[k].at;
                            if (length - (end - start)).abs() > 1e-4 {
                                match c.shots.get_mut(k + 1) {
                                    Some(n) => n.at = start + length,
                                    None => c.length = start + length,
                                }
                            }
                            row(ui, "Line", &mut |ui| {
                                ui.label(egui::RichText::new(line.as_ref().map(|l| format!("{l} (Voice Studio)")).unwrap_or_else(|| "None".into())).color(look::TEXT));
                            });
                            ui.add_space(6.0);
                            egui::Frame::new().fill(look::CARD).corner_radius(egui::CornerRadius::same(8)).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
                                ui.label(egui::RichText::new("Lines come from Voice Studio. Edit a line there and this shot's timing follows.").color(look::SOFT));
                            });
                        }
                        Some(Clip::Voice(k)) if k < c.voices.len() => {
                            let v = &mut c.voices[k];
                            ui.label(egui::RichText::new(v.name.clone()).strong().color(look::TEXT));
                            ui.label(egui::RichText::new(format!("\"{}\"", v.text)).color(look::SOFT));
                            row(ui, "Starts", &mut |ui| {
                                edited |= ui.add(egui::DragValue::new(&mut v.at).range(0.0..=len).speed(0.05).suffix(" s")).changed();
                            });
                            row(ui, "Length", &mut |ui| {
                                ui.label(egui::RichText::new(format!("{:.1} s", v.length)).color(look::TEXT));
                            });
                            row(ui, "Recording", &mut |ui| {
                                let ok = project.join(&v.file).is_file();
                                ui.label(egui::RichText::new(if ok { "Made" } else { "Missing" }).color(if ok { look::GOOD_TEXT } else { look::BAD }));
                            });
                            ui.add_space(6.0);
                            if ui.add(look::pill_button("Change it in Voice Studio")).clicked() {
                                self.voice = Some(crate::voice_pane::VoicePane::new(&self.folder));
                            }
                        }
                        Some(Clip::Sound(k)) if k < c.sounds.len() => {
                            let s = &mut c.sounds[k];
                            ui.label(egui::RichText::new("Sound").strong().color(look::TEXT));
                            edited |= ui.text_edit_singleline(&mut s.name).changed();
                            row(ui, "File", &mut |ui| {
                                ui.label(egui::RichText::new(s.file.clone()).color(if project.join(&s.file).is_file() || Path::new(&s.file).is_file() { look::TEXT } else { look::BAD }));
                            });
                            row(ui, "Starts", &mut |ui| {
                                edited |= ui.add(egui::DragValue::new(&mut s.at).range(0.0..=len).speed(0.05).suffix(" s")).changed();
                            });
                            row(ui, "Shown for", &mut |ui| {
                                edited |= ui.add(egui::DragValue::new(&mut s.length).range(0.1..=600.0).speed(0.05).suffix(" s")).changed();
                            });
                        }
                        Some(Clip::Light(k)) if k < c.lights.len() => {
                            let l = &mut c.lights[k];
                            ui.label(egui::RichText::new("Lights").strong().color(look::TEXT));
                            edited |= ui.text_edit_singleline(&mut l.name).changed();
                            ui.horizontal(|ui| {
                                for (e, w) in [(LightEffect::Flicker, "Flicker"), (LightEffect::Off, "Off"), (LightEffect::Dim, "Dim")] {
                                    if ui.selectable_label(l.effect == e, w).clicked() {
                                        l.effect = e;
                                        edited = true;
                                    }
                                }
                            });
                            row(ui, "Which lamps", &mut |ui| {
                                edited |= ui.add(egui::TextEdit::singleline(&mut l.lamps).hint_text("every lamp").desired_width(140.0)).on_hover_text("Lamps whose names have these words in them").changed();
                            });
                            row(ui, "Starts", &mut |ui| {
                                edited |= ui.add(egui::DragValue::new(&mut l.at).range(0.0..=len).speed(0.05).suffix(" s")).changed();
                            });
                            row(ui, "Length", &mut |ui| {
                                edited |= ui.add(egui::DragValue::new(&mut l.length).range(0.1..=600.0).speed(0.05).suffix(" s")).changed();
                            });
                        }
                        Some(Clip::Moment(k)) if k < c.moments.len() => {
                            ui.label(egui::RichText::new("Moment").strong().color(look::TEXT));
                            edited |= ui.text_edit_singleline(&mut c.moments[k].line).on_hover_text("A console line run at this moment").changed();
                        }
                        _ => {
                            ui.label(egui::RichText::new(name.clone()).strong().color(look::TEXT));
                            ui.label(egui::RichText::new("Click a clip on the timeline to see it here.").color(look::DIM));
                        }
                    }
                    // The cinematic, and keying the picked thing.
                    ui.add_space(12.0);
                    ui.separator();
                    ui.label(egui::RichText::new("The cinematic").strong().color(look::TEXT));
                    row(ui, "Length", &mut |ui| {
                        edited |= ui.add(egui::DragValue::new(&mut c.length).range(0.5..=600.0).speed(0.1).suffix(" s")).changed();
                    });
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut c.looping, "Loop");
                        ui.checkbox(&mut pane.look_through, "The view follows the shot");
                    });
                    egui::ComboBox::from_id_salt("cine camera").selected_text(if pane.camera_pick.is_empty() { "Camera for new shots".to_string() } else { pane.camera_pick.clone() }).show_ui(ui, |ui| {
                        for cam in &cameras {
                            ui.selectable_value(&mut pane.camera_pick, cam.clone(), cam);
                        }
                    });
                    let picked = self.selected.filter(|&e| e != ce).and_then(|e| self.game.world.get::<Name>(e).map(|n| n.0.clone()).zip(self.game.world.get::<Transform>(e).copied()));
                    let label = match &picked {
                        Some((n, _)) => format!("Key {n} here"),
                        None => "Key the picked thing here".into(),
                    };
                    if ui.add_enabled(picked.is_some(), egui::Button::new(label)).on_hover_text("Where it is now, at this moment; it moves smoothly between its keys").on_disabled_hover_text("Pick a thing in the level first").clicked() {
                        if let Some((n, t)) = picked {
                            let (x, y, z) = t.rotation.to_euler(EulerRot::XYZ);
                            c.key(&n, PlaceKey { at: c.time, position: t.translation, turn: Vec3::new(x.to_degrees(), y.to_degrees(), z.to_degrees()), ease: Ease::InOut });
                            edited = true;
                        }
                    }
                    // A number of the picked thing's, keyed as it is now.
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut pane.value_field).hint_text("Lamp.intensity").desired_width(120.0));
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
                        let why = if picked.is_none() { "Pick a thing to key one of its numbers" } else { "That thing has no such number" };
                        if ui.add_enabled(now.is_some(), egui::Button::new("Key it here")).on_disabled_hover_text(why).clicked() {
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
                    ui.separator();
                    ui.label("Movie lens");
                    edited |= ui.add(egui::Slider::new(&mut c.lens.samples, 1..=64).text("Pictures per frame (smoother blur, slower)")).changed();
                    edited |= ui.add(egui::Slider::new(&mut c.lens.f_stop, 0.0..=22.0).text("f-number (0: everything sharp)")).changed();
                    if c.lens.f_stop > 0.0 {
                        edited |= ui.add(egui::Slider::new(&mut c.lens.focal_mm, 12.0..=200.0).text("Focal length (mm)")).changed();
                        edited |= ui.add(egui::Slider::new(&mut c.lens.focus_distance, 0.3..=200.0).logarithmic(true).text("Focus at (m)")).changed();
                    }
                    edited |= ui.add(egui::Slider::new(&mut c.lens.shutter, 0.0..=1.0).text("Shutter (motion blur; 0.5 the film look)")).changed();
                    if c.lens.samples < 2 && (c.lens.f_stop > 0.0 || c.lens.shutter > 0.0) {
                        ui.label("Depth of field and motion blur need 2 or more pictures per frame.");
                    }
                    edited |= ui.checkbox(&mut c.vertical, "Vertical (9:16) film too, from the same render").changed();
                    if ui.button("Render a movie").on_hover_text("Every moment of it, through its shots' cameras, as a film next to the level").clicked() {
                        pane.movie = true;
                    }
                });
            });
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
        close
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

fn chip(ui: &egui::Ui, at: egui::Pos2, text: &str) {
    let g = ui.painter().layout_no_wrap(text.to_string(), egui::FontId::proportional(12.5), look::TEXT);
    let r = egui::Rect::from_min_size(at, g.size() + egui::vec2(20.0, 10.0));
    ui.painter().rect_filled(r, egui::CornerRadius::same(12), egui::Color32::from_rgba_unmultiplied(0x10, 0x0E, 0x0C, 220));
    ui.painter().galley(r.min + egui::vec2(10.0, 5.0), g, look::TEXT);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shots_read_plainly_and_voice_lines_follow_voice_studio() {
        assert_eq!(clock(102.0), "1:42");
        assert_eq!(move_words(2.0), "Push in, 2 m");
        assert_eq!(move_words(-1.5), "Pull out, 1.5 m");
        assert_eq!(move_words(0.0), "Holds still");
        assert_eq!(line_name("Director Halvorsen", "3"), "Halvorsen 3");
        let mut c = Cinematic { length: 20.0, ..Default::default() };
        c.add_shot(0.0, "Wide");
        c.add_shot(10.0, "Close");
        c.voices.push(VoiceClip { at: 2.0, scene: "Foundation intro".into(), id: "3".into(), name: "Halvorsen 3".into(), text: "Old".into(), file: "Voice/foundation-intro/3.wav".into(), length: 4.0 });
        c.moments.push(Moment { at: 12.0, line: "play alarm".into() });
        // Made 1.5 s longer in Voice Studio: what comes after it moves on by as much.
        let studio = vec![("Foundation intro".to_string(), "3".to_string(), "Director Halvorsen".to_string(), "We call it Level 0.".to_string(), "Voice/foundation-intro/3.wav".to_string(), 5.5f32)];
        assert!(follow_studio(&mut c, &studio) > 0);
        assert_eq!(c.voices[0].text, "We call it Level 0.");
        assert!((c.voices[0].length - 5.5).abs() < 1e-4);
        assert!((c.shots[1].at - 11.5).abs() < 1e-4 && (c.moments[0].at - 13.5).abs() < 1e-4 && (c.length - 21.5).abs() < 1e-4);
        assert!((c.shots[0].at).abs() < 1e-4, "what's before it stays");
        assert_eq!(follow_studio(&mut c, &studio), 0, "once it's caught up nothing moves");
        // Voice Studio's file is read for its made lines.
        let dir = std::env::temp_dir().join(format!("hearth-cine-voices-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Voice")).unwrap();
        std::fs::write(dir.join("Voice/voice_lines.json"), r#"{"scenes": [{"name": "Foundation intro", "lines": [{"id": 3, "who": "Director Halvorsen", "text": "Hi.", "made": {"file": "foundation-intro/3.wav", "seconds": 1.25}}, {"id": 4, "who": "X", "text": "not made"}]}]}"#).unwrap();
        let lines = studio_lines(&dir);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].4, "Voice/foundation-intro/3.wav");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
