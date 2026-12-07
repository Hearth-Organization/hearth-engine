//! The animation editor (HearthAnimationPane), as approved (Animation): the chosen thing's clips with their lengths;
//! the thing drawn by the engine playing the clip (its mesh, its skeleton, or both; drag to turn, scroll to zoom);
//! the timeline (play, where it is, speed and loop; the body's and the legs' keys, the clip's events such as
//! footstep sounds, which can be added, changed and taken off); "What it does when" (its animation graph's rules, in
//! words); Import clips and Try it in the level.

use glam::{Quat, Vec3};
use hearth_game::animation::{pose, AnimEvent, AnimEvents};
use hearth_game::made_clips::{self, ClipFile, MadeClip, PartKey};
use hearth_game::{Animator, ModelNodes};
use hearth_render::{Camera, Line, Renderer};
use hearth_world::{Entity, GlobalTransform, Name, Parent};

use crate::look;
use crate::Editor;

/// What the preview draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Show {
    Mesh,
    Skeleton,
    Both,
}

/// The preview: what it shows, its turn and distance, its picture.
pub struct AnimView {
    pub show: Show,
    pub yaw: f32,
    pub distance: f32,
    pub picture: Option<(wgpu::Texture, egui::TextureId, [u32; 2])>,
    /// The rule picked in "What it does when".
    pub rule: Option<usize>,
    /// Make a clip: the one being made (from the clip shown).
    pub make: Option<MadeClip>,
    /// Key a part: which part and how far it's turned (degrees about x, y, z) from how it is now.
    pub key_part: usize,
    pub key_turn: [f32; 3],
    /// What happened last (made, keyed, or why not).
    pub said: Option<String>,
}

/// What the timeline asked for, done after it's drawn.
enum MadeAsk {
    Make(MadeClip),
    Key(PartKey),
    DropKey(usize),
}

impl Default for AnimView {
    fn default() -> AnimView {
        AnimView { show: Show::Mesh, yaw: -35.0, distance: 0.0, picture: None, rule: None, make: None, key_part: 0, key_turn: [0.0; 3], said: None }
    }
}

/// The speeds the Speed button goes through.
pub const SPEEDS: [f32; 5] = [0.25, 0.5, 1.0, 1.5, 2.0];

/// Is a part a leg (its keys go on the Legs row)?
pub fn is_leg(name: &str) -> bool {
    let n = name.to_lowercase();
    ["leg", "foot", "feet", "thigh", "calf", "shin", "knee", "toe", "ankle"].iter().any(|w| n.contains(w))
}

/// Key times close together made into spans (start, end) for a row; a lone key is a short span.
pub fn spans(mut times: Vec<f32>, length: f32) -> Vec<(f32, f32)> {
    times.sort_by(f32::total_cmp);
    let gap = (length * 0.12).max(0.05);
    let mut out: Vec<(f32, f32)> = Vec::new();
    for t in times {
        match out.last_mut() {
            Some((_, end)) if t - *end <= gap => *end = t,
            _ => out.push((t, t)),
        }
    }
    out.into_iter().map(|(a, b)| if b - a < length * 0.02 { (a, (a + length * 0.02).min(length)) } else { (a, b) }).collect()
}

/// A rule in words: "when it hears you", "within 3 m", "at the end of its clip".
pub fn rule_words(r: &hearth_game::anim_graph::GraphRule) -> String {
    use hearth_game::anim_graph::Test;
    let mut parts: Vec<String> = r
        .when
        .iter()
        .map(|w| match Test::parse(w) {
            Ok(Test::Below(k, x)) if k.contains("distance") => format!("within {x} m"),
            Ok(Test::Above(k, x)) if k.contains("distance") => format!("further than {x} m"),
            Ok(Test::On(k)) => format!("when {}", k.replace('_', " ")),
            Ok(Test::Off(k)) => format!("when not {}", k.replace('_', " ")),
            Ok(Test::Above(k, x)) => format!("when {} is over {x}", k.replace('_', " ")),
            Ok(Test::Below(k, x)) => format!("when {} is under {x}", k.replace('_', " ")),
            Err(_) => w.clone(),
        })
        .collect();
    if r.at_end {
        parts.push("at the end of its clip".into());
    }
    if parts.is_empty() {
        "straight away".into()
    } else {
        parts.join(" and ")
    }
}

impl Editor {
    /// The preview's picture the renderer's size (with the view's).
    pub fn sync_anim_preview(&mut self, egui_renderer: &mut egui_wgpu::Renderer, renderer: &Renderer) {
        if !self.show_animation {
            return;
        }
        let size = [renderer.width, renderer.height];
        let v = &mut self.anim_view;
        match &v.picture {
            Some((_, _, now)) if *now == size => {}
            Some((_, id, _)) => {
                let id = *id;
                let t = renderer.picture_copy_target(size[0], size[1]);
                egui_renderer.update_egui_texture_from_wgpu_texture(renderer.device(), &t.create_view(&wgpu::TextureViewDescriptor::default()), wgpu::FilterMode::Linear, id);
                v.picture = Some((t, id, size));
            }
            None => {
                let t = renderer.picture_copy_target(size[0], size[1]);
                let id = egui_renderer.register_native_texture(renderer.device(), &t.create_view(&wgpu::TextureViewDescriptor::default()), wgpu::FilterMode::Linear);
                v.picture = Some((t, id, size));
            }
        }
    }

    /// The bones as lines (each to its parent), for Skeleton and Both.
    fn bone_lines(&self, nodes: &ModelNodes) -> Vec<Line> {
        let bones: std::collections::HashSet<Entity> = nodes.nodes.iter().flatten().copied().collect();
        let at = |e: Entity| self.game.world.get::<GlobalTransform>(e).map(|g| g.0.transform_point3(Vec3::ZERO));
        let mut out = Vec::new();
        for &b in &bones {
            let Some(p) = self.game.world.get::<Parent>(b).map(|p| p.0).filter(|p| bones.contains(p)) else { continue };
            if let (Some(a), Some(c)) = (at(b), at(p)) {
                out.push(Line { a, b: c, color: [1.0, 0.55, 0.25, 1.0], on_top: true });
            }
        }
        out
    }

    /// Draws the preview (before the level): the level's own picture, aimed at the thing, as Mesh, Skeleton or Both.
    pub fn anim_frame(&mut self, renderer: &mut Renderer) {
        if !self.show_animation {
            return;
        }
        let Some(e) = self.selected else { return };
        let Some(target) = self.anim_view.picture.as_ref().map(|p| p.0.clone()) else { return };
        let Some(nodes) = self.game.world.get::<ModelNodes>(e).cloned() else { return };
        let size = self.size_of(e, renderer).max(0.5);
        let middle = self.game.world.get::<GlobalTransform>(e).map(|g| g.0.transform_point3(Vec3::ZERO)).unwrap_or_default() + Vec3::Z * size * 0.3;
        if self.anim_view.distance <= 0.0 {
            self.anim_view.distance = size * 1.8 + 0.8;
        }
        let turn = Quat::from_rotation_z(self.anim_view.yaw.to_radians());
        let eye = middle + turn * Vec3::new(0.0, -self.anim_view.distance, self.anim_view.distance * 0.25);
        let mut scene = self.scene.clone();
        scene.camera = Camera { eye, target: middle, up: Vec3::Z, fov: 45.0, near: 0.05, far: 500.0 };
        scene.lines.clear();
        match self.anim_view.show {
            Show::Mesh => {}
            Show::Skeleton => {
                scene.objects.clear();
                scene.skinned.clear();
                scene.details.clear();
                scene.lines = self.bone_lines(&nodes);
            }
            Show::Both => scene.lines = self.bone_lines(&nodes),
        }
        match renderer.draw_offscreen(&scene) {
            Ok(()) => {
                renderer.copy_picture_to(&target);
            }
            Err(err) => self.note(err),
        }
    }

    pub(crate) fn animation_box(&mut self, ui: &mut egui::Ui) {
        if !self.show_animation {
            return;
        }
        let mut close = false;
        if crate::tabs::shown(ui.ctx(), "Animation") {
            crate::tabs::place(ui.ctx(), egui::Window::new("Animation").title_bar(false).default_size([1580.0, 880.0]).fade_in(false), "Animation").show(ui.ctx(), |ui| {
                crate::tabs::fill(ui);
                ui.set_min_size(egui::vec2(1100.0, 640.0));
                close = self.animation_ui(ui);
            });
        }
        if close {
            self.show_animation = false;
            self.anim_view.picture = None;
        }
    }

    /// The window; true when it's closed.
    fn animation_ui(&mut self, ui: &mut egui::Ui) -> bool {
        let mut close = false;
        let thing = self.selected;
        let name = thing.and_then(|e| self.game.world.get::<Name>(e)).map(|n| n.0.clone()).unwrap_or_else(|| "Nothing chosen".into());
        let nodes = thing.and_then(|e| self.game.world.get::<ModelNodes>(e).cloned());
        let clips = nodes.as_ref().map(|n| n.clips.len()).unwrap_or(0);
        let level = self.path.as_ref().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "the level".into());
        let mut import = false;
        let mut try_it = false;
        // The top: the figure, Animation and the thing; Import clips, Try it in the level.
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::hover());
            ui.painter().rect_filled(r, egui::CornerRadius::same(9), look::EMBER);
            figure(ui.painter(), r.center(), look::ON_EMBER);
            ui.vertical(|ui| {
                ui.label(egui::RichText::new("Animation").strong().color(look::TEXT));
                ui.label(egui::RichText::new(format!("{name} (entity) · {clips} clip{}", if clips == 1 { "" } else { "s" })).small().color(look::DIM));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(look::pill_button("Close")).clicked() {
                    close = true;
                }
                let can_try = self.playing.is_none() && clips > 0;
                if ui.add_enabled(can_try, look::ember_button(&format!("Try it in {level}"))).on_hover_text("Plays the level: it moves by its rules").on_disabled_hover_text(if clips == 0 { "Choose a thing with clips first" } else { "Already playing" }).clicked() {
                    try_it = true;
                }
                if ui.add(look::pill_button("Import clips")).on_hover_text("Bring in a model file with its clips (.glb)").clicked() {
                    import = true;
                }
            });
        });
        ui.add_space(8.0);
        if import {
            self.import = Some(crate::import_pane::ImportPane::default());
        }
        if try_it {
            self.play();
        }
        let (Some(e), Some(nodes)) = (thing, nodes.filter(|n| !n.clips.is_empty())) else {
            ui.add_space(60.0);
            ui.vertical_centered(|ui| {
                ui.label(egui::RichText::new("Choose a thing that moves: a model from a file with clips in it (.glb).").color(look::DIM));
                ui.add_space(8.0);
                if ui.add(look::pill_button("Import clips")).clicked() {
                    self.import = Some(crate::import_pane::ImportPane::default());
                }
            });
            return close;
        };
        if !self.game.world.has::<Animator>(e) {
            ui.add_space(60.0);
            ui.vertical_centered(|ui| {
                ui.label(egui::RichText::new("It isn't animated in the level yet.").color(look::DIM));
                ui.add_space(8.0);
                if ui.add(look::ember_button("Animate it")).clicked() {
                    self.game.world.insert(e, Animator { playing: false, ..Animator::default() });
                    self.changed();
                }
            });
            return close;
        }
        let mut a = self.game.world.get::<Animator>(e).cloned().unwrap_or_default();
        let before = a.clone();
        let clip_i = if a.clip.is_empty() { 0 } else { nodes.clips.iter().position(|c| c.name == a.clip).unwrap_or(0) };
        let clip = nodes.clips[clip_i].clone();
        let length = clip.length.max(1e-4);
        let clip_name = |k: usize, c: &hearth_assets::AnimationAsset| if c.name.is_empty() { format!("Clip {}", k + 1) } else { c.name.clone() };
        let mut events = self.game.world.get::<AnimEvents>(e).cloned().unwrap_or_default();
        let events_before = events.clone();
        let this_clip = |x: &AnimEvent| x.clip == clip.name || (x.clip.is_empty() && clip_i == 0);
        let graph = self.game.world.get::<hearth_game::AnimGraph>(e).cloned();
        let mut open_graph = false;
        let mut describe = false;
        // Clips made here (beside the model file): the shown one may be one of them, and then its parts can be keyed.
        let model = self.model_file(e);
        let made_file: Result<ClipFile, String> = match &model {
            Some(m) => made_clips::load(m),
            None => Err("it isn't from a model file".into()),
        };
        let made_now = made_file.as_ref().ok().and_then(|f| f.clips.iter().position(|c| c.name == clip.name));
        let made_keys: Vec<PartKey> = made_now.and_then(|i| made_file.as_ref().ok().map(|f| f.clips[i].keys.clone())).unwrap_or_default();
        let parts: Vec<(usize, String)> = nodes.nodes.iter().enumerate().filter_map(|(k, n)| Some((k, self.game.world.get::<Name>((*n)?)?.0.clone()))).collect();
        let mut ask: Option<MadeAsk> = None;
        let h = ui.available_height().min(ui.ctx().content_rect().height() - 130.0).max(420.0);
        let side_w = 232.0;
        let right_w = 300.0;
        let middle_w = (ui.available_width() - side_w - right_w - 24.0).max(360.0);
        ui.horizontal_top(|ui| {
            // Clips.
            look::card().show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(side_w - 26.0);
                    ui.set_min_height(h - 26.0);
                    ui.label(egui::RichText::new("Clips").strong().color(look::TEXT));
                    ui.add_space(6.0);
                    egui::ScrollArea::vertical().id_salt("anim clips").show(ui, |ui| {
                        for (k, c) in nodes.clips.iter().enumerate() {
                            let on = k == clip_i;
                            let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 30.0), egui::Sense::click());
                            if on {
                                ui.painter().rect_filled(r, egui::CornerRadius::same(6), look::PICKED);
                            } else if resp.hovered() {
                                ui.painter().rect_filled(r, egui::CornerRadius::same(6), look::RAISED);
                            }
                            ui.painter().text(r.left_center() + egui::vec2(10.0, 0.0), egui::Align2::LEFT_CENTER, clip_name(k, c), egui::FontId::proportional(13.0), if on { look::EMBER_TEXT } else { look::TEXT });
                            ui.painter().text(r.right_center() - egui::vec2(10.0, 0.0), egui::Align2::RIGHT_CENTER, format!("{:.1} s", c.length), egui::FontId::proportional(12.5), if on { look::EMBER_TEXT } else { look::DIM });
                            if resp.clicked() && !on {
                                a.clip = c.name.clone();
                                a.time = 0.0;
                            }
                        }
                    });
                });
            });
            ui.vertical(|ui| {
                ui.set_width(middle_w);
                // The thing, drawn by the engine.
                let view_h = h - 190.0;
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(middle_w, view_h), egui::Sense::click_and_drag());
                ui.painter().rect_filled(rect, egui::CornerRadius::same(12), egui::Color32::from_rgb(0x15, 0x13, 0x11));
                if let Some((_, id, size)) = &self.anim_view.picture {
                    let (tw, th) = (size[0] as f32, size[1] as f32);
                    let (ta, ra) = (tw / th.max(1.0), rect.width() / rect.height().max(1.0));
                    let uv = if ra > ta { let v = ta / ra; egui::Rect::from_min_max(egui::pos2(0.0, 0.5 - v / 2.0), egui::pos2(1.0, 0.5 + v / 2.0)) } else { let u = ra / ta; egui::Rect::from_min_max(egui::pos2(0.5 - u / 2.0, 0.0), egui::pos2(0.5 + u / 2.0, 1.0)) };
                    egui::Image::new(egui::load::SizedTexture::new(*id, rect.size())).uv(uv).corner_radius(12).paint_at(ui, rect);
                }
                if resp.dragged() {
                    self.anim_view.yaw += resp.drag_delta().x * 0.4;
                }
                if resp.hovered() {
                    let scroll = ui.input(|i| i.smooth_scroll_delta.y);
                    if scroll != 0.0 && self.anim_view.distance > 0.0 {
                        self.anim_view.distance = (self.anim_view.distance * (1.0 - scroll * 0.002)).clamp(0.5, 200.0);
                    }
                }
                let mut x = rect.left() + 14.0;
                for (show, word) in [(Show::Mesh, "Mesh"), (Show::Skeleton, "Skeleton"), (Show::Both, "Both")] {
                    let r = pill_at(ui, egui::pos2(x, rect.top() + 14.0), word, self.anim_view.show == show);
                    x = r.rect.right() + 6.0;
                    if r.clicked() {
                        self.anim_view.show = show;
                    }
                }
                ui.add_space(10.0);
                // The timeline.
                egui::Frame::new().fill(look::PANEL).stroke(egui::Stroke::new(1.0, look::LINE)).corner_radius(egui::CornerRadius::same(12)).inner_margin(egui::Margin::same(12)).show(ui, |ui| {
                    ui.set_width(middle_w - 24.0);
                    ui.horizontal(|ui| {
                        let (r, resp) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::click());
                        ui.painter().circle_filled(r.center(), 17.0, look::EMBER);
                        if a.playing {
                            for dx in [-4.0, 4.0] {
                                ui.painter().rect_filled(egui::Rect::from_center_size(r.center() + egui::vec2(dx, 0.0), egui::vec2(4.0, 12.0)), 1.0, look::ON_EMBER);
                            }
                        } else {
                            let c = r.center() + egui::vec2(1.5, 0.0);
                            ui.painter().add(egui::Shape::convex_polygon(vec![c + egui::vec2(-4.5, -6.5), c + egui::vec2(6.5, 0.0), c + egui::vec2(-4.5, 6.5)], look::ON_EMBER, egui::Stroke::NONE));
                        }
                        if resp.on_hover_text("Play or pause (Space)").clicked() {
                            a.playing = !a.playing;
                        }
                        ui.add_space(6.0);
                        ui.label(egui::RichText::new(format!("{:.2} / {:.2} s", a.time, length)).monospace().size(14.0).color(look::TEXT));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let speed = ui.add(egui::Label::new(egui::RichText::new(format!("Speed {}×{}", trim(a.speed), if a.looping { "" } else { " · once" })).color(look::DIM)).sense(egui::Sense::click())).on_hover_text("How fast, and whether it loops");
                            egui::Popup::menu(&speed).show(|ui| {
                                for s in SPEEDS {
                                    if ui.selectable_label((a.speed - s).abs() < 1e-4, format!("{}×", trim(s))).clicked() {
                                        a.speed = s;
                                    }
                                }
                                ui.separator();
                                ui.checkbox(&mut a.looping, "Loop");
                            });
                            ui.add_space(10.0);
                            // Key a part (only a clip made here: a model file's own clips stay as they came).
                            let why_not_key = match (&made_file, made_now) {
                                (Err(e), _) => Some(format!("Its made clips can't be read: {e}")),
                                (_, None) => Some("Only clips made here can be keyed: make one from this clip first".to_string()),
                                _ if parts.is_empty() => Some("It has no parts to turn".to_string()),
                                _ => None,
                            };
                            let key_b = ui.add_enabled(why_not_key.is_none(), look::pill_button("Key a part…")).on_hover_text("Turn a part of the body at this moment").on_disabled_hover_text(why_not_key.clone().unwrap_or_default());
                            egui::Popup::menu(&key_b).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                                ui.set_min_width(300.0);
                                let v = &mut self.anim_view;
                                let shown = parts.iter().find(|p| p.0 == v.key_part).map(|p| p.1.clone()).unwrap_or_else(|| "Choose a part".into());
                                egui::ComboBox::from_id_salt("key part").selected_text(shown).width(260.0).show_ui(ui, |ui| {
                                    for (k, n) in &parts {
                                        ui.selectable_value(&mut v.key_part, *k, n);
                                    }
                                });
                                for (axis, d) in ["Turn about x", "Turn about y", "Turn about z"].iter().zip(v.key_turn.iter_mut()) {
                                    ui.label(egui::RichText::new(*axis).color(look::SOFT));
                                    ui.add(egui::Slider::new(d, -180.0..=180.0).suffix("°"));
                                }
                                if ui.add(look::ember_button(&format!("Key it at {:.2} s", a.time))).clicked() {
                                    let node = v.key_part;
                                    let base = nodes.nodes.get(node).copied().flatten().and_then(|n| self.game.world.get::<hearth_world::Transform>(n)).map(|t| t.rotation).unwrap_or(Quat::IDENTITY);
                                    let [x, y, z] = v.key_turn.map(f32::to_radians);
                                    let turn = base * Quat::from_euler(glam::EulerRot::XYZ, x, y, z);
                                    ask = Some(MadeAsk::Key(PartKey { node, at: a.time, turn: turn.to_array(), base: base.to_array() }));
                                    v.key_turn = [0.0; 3];
                                    ui.close();
                                }
                            });
                            // Make a clip: a part of this one, faster or slower.
                            let make_b = ui.add(look::pill_button("Make a clip…")).on_hover_text("A new clip from part of this one (kept beside the model)");
                            if make_b.clicked() && self.anim_view.make.is_none() {
                                let taken: Vec<String> = nodes.clips.iter().map(|c| c.name.clone()).collect();
                                // Made from a made clip: from the model's own clip it came from.
                                let base = match (made_now, made_file.as_ref()) {
                                    (Some(i), Ok(f)) => f.clips[i].from.clone(),
                                    _ => clip.name.clone(),
                                };
                                let end = nodes.clips.iter().find(|c| c.name == base).map(|c| c.length).unwrap_or(length);
                                self.anim_view.make = Some(MadeClip { name: made_clips::free_name(&format!("{} (part)", clip_name(clip_i, &clip)), &taken), from: base, start: 0.0, end, speed: 1.0, keys: Vec::new() });
                            }
                            let make_open = egui::Popup::menu(&make_b).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                                ui.set_min_width(300.0);
                                let Some(m) = self.anim_view.make.as_mut() else { return };
                                ui.label(egui::RichText::new(format!("From \"{}\"", m.from)).color(look::SOFT));
                                ui.text_edit_singleline(&mut m.name);
                                let src_len = nodes.clips.iter().find(|c| c.name == m.from).map(|c| c.length).unwrap_or(length);
                                ui.horizontal(|ui| {
                                    ui.add(egui::DragValue::new(&mut m.start).range(0.0..=src_len).speed(0.01).suffix(" s").prefix("From "));
                                    if ui.small_button("Here").on_hover_text("Where the timeline is").clicked() {
                                        m.start = a.time.min(src_len);
                                    }
                                    ui.add(egui::DragValue::new(&mut m.end).range(0.0..=src_len).speed(0.01).suffix(" s").prefix("to "));
                                    if ui.small_button("Here").clicked() {
                                        m.end = a.time.min(src_len);
                                    }
                                });
                                ui.add(egui::Slider::new(&mut m.speed, 0.25..=3.0).text("Speed").suffix("×"));
                                let taken = nodes.clips.iter().any(|c| c.name == m.name);
                                let short = m.end - m.start < 1.0 / made_clips::RATE;
                                let why = if m.name.trim().is_empty() { Some("Give it a name") } else if taken { Some("A clip is already called that") } else if short { Some("From has to be before to") } else { None };
                                if ui.add_enabled(why.is_none(), look::ember_button("Make it")).on_disabled_hover_text(why.unwrap_or_default()).clicked() {
                                    ask = Some(MadeAsk::Make(m.clone()));
                                    ui.close();
                                }
                            });
                            // Closed without making it: the next one starts afresh.
                            if make_open.is_none() && !make_b.clicked() {
                                self.anim_view.make = None;
                            }
                        });
                    });
                    ui.add_space(6.0);
                    // Rows: the body's keys, the legs', the events.
                    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 84.0), egui::Sense::click_and_drag());
                    ui.painter().rect_filled(rect, egui::CornerRadius::same(8), egui::Color32::from_rgb(0x13, 0x11, 0x10));
                    let track = rect.shrink2(egui::vec2(12.0, 10.0));
                    let x_of = |t: f32| track.left() + track.width() * (t / length).clamp(0.0, 1.0);
                    let part = |node: usize| nodes.nodes.get(node).copied().flatten().and_then(|n| self.game.world.get::<Name>(n)).map(|n| n.0.clone()).unwrap_or_default();
                    let mut body = Vec::new();
                    let mut legs = Vec::new();
                    for ch in &clip.channels {
                        if is_leg(&part(ch.node)) {
                            legs.extend(ch.times.iter().copied());
                        } else {
                            body.extend(ch.times.iter().copied());
                        }
                    }
                    let rows = [(track.top() + 6.0, body, egui::Color32::from_rgb(0x6E, 0x34, 0x22)), (track.top() + 24.0, legs, egui::Color32::from_rgb(0x2F, 0x5A, 0x40))];
                    for (y, times, colour) in rows {
                        for (s, t) in spans(times, length) {
                            ui.painter().rect_filled(egui::Rect::from_min_max(egui::pos2(x_of(s), y), egui::pos2(x_of(t).max(x_of(s) + 4.0), y + 11.0)), egui::CornerRadius::same(3), colour);
                        }
                    }
                    // Keyed parts (a made clip's): little diamonds; right-click one to take it off.
                    for (k, key) in made_keys.iter().enumerate() {
                        let c = egui::pos2(x_of(key.at), track.top() + 40.0);
                        ui.painter().add(egui::Shape::convex_polygon(vec![c + egui::vec2(0.0, -5.0), c + egui::vec2(5.0, 0.0), c + egui::vec2(0.0, 5.0), c + egui::vec2(-5.0, 0.0)], look::EMBER_TEXT, egui::Stroke::NONE));
                        let part_name = parts.iter().find(|p| p.0 == key.node).map(|p| p.1.clone()).unwrap_or_default();
                        let kr = ui.interact(egui::Rect::from_center_size(c, egui::vec2(12.0, 12.0)), ui.scope_id().with(("part key", k)), egui::Sense::click()).on_hover_text(format!("{part_name} turned at {:.2} s (right-click to take it off)", key.at));
                        kr.context_menu(|ui| {
                            if ui.button("Take the key off").clicked() {
                                ask = Some(MadeAsk::DropKey(k));
                                ui.close();
                            }
                        });
                    }
                    let ev_y = track.top() + 50.0;
                    let mut drop_event = None;
                    for (k, ev) in events.events.iter().enumerate().filter(|(_, x)| this_clip(x)) {
                        let r = egui::Rect::from_center_size(egui::pos2(x_of(ev.at), ev_y), egui::vec2(8.0, 14.0));
                        ui.painter().rect_filled(r, egui::CornerRadius::same(3), egui::Color32::from_rgb(0xFF, 0xD9, 0x8A));
                        let er = ui.interact(r.expand(3.0), ui.scope_id().with(("anim event", k)), egui::Sense::click()).on_hover_text(format!("{} at {:.2} s (right-click to take it off)", ev.sound, ev.at));
                        er.context_menu(|ui| {
                            if ui.button("Take it off").clicked() {
                                drop_event = Some(k);
                                ui.close();
                            }
                        });
                    }
                    if let Some(k) = drop_event {
                        events.events.remove(k);
                    }
                    // Where it is now; click or drag to move through it, double-click the events row to add one.
                    let x = x_of(a.time);
                    ui.painter().line_segment([egui::pos2(x, rect.top() + 2.0), egui::pos2(x, rect.bottom() - 2.0)], egui::Stroke::new(2.0, look::TEXT));
                    if resp.double_clicked() {
                        if let Some(p) = resp.interact_pointer_pos() {
                            if p.y > ev_y - 12.0 {
                                let at = ((p.x - track.left()) / track.width()).clamp(0.0, 1.0) * length;
                                let sound = events.events.iter().rev().find(|x| this_clip(x)).map(|x| x.sound.clone()).unwrap_or_else(|| "footstep".into());
                                events.events.push(AnimEvent { clip: clip.name.clone(), at, sound });
                            }
                        }
                    } else if resp.dragged() || resp.clicked() {
                        if let Some(p) = resp.interact_pointer_pos() {
                            a.time = ((p.x - track.left()) / track.width()).clamp(0.0, 1.0) * length;
                            a.playing = false;
                        }
                    }
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Body").color(egui::Color32::from_rgb(0xE0, 0x9A, 0x7A)));
                        ui.add_space(8.0);
                        ui.label(egui::RichText::new("Legs").color(egui::Color32::from_rgb(0x8F, 0xCF, 0xA0)));
                        ui.add_space(8.0);
                        let sounds: Vec<String> = {
                            let mut v: Vec<String> = events.events.iter().filter(|x| this_clip(x)).map(|x| x.sound.clone()).collect();
                            v.dedup();
                            v
                        };
                        let words = if sounds.is_empty() { "Events: none (double-click the row to add one)".to_string() } else { format!("Events: {} sounds", sounds.join(", ")) };
                        let ev = ui.add(egui::Label::new(egui::RichText::new(words).color(egui::Color32::from_rgb(0xFF, 0xD9, 0x8A))).sense(egui::Sense::click())).on_hover_text("The clip's events: change their sounds, or add one here");
                        if let Some(said) = &self.anim_view.said {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(egui::RichText::new(said).small().color(look::DIM));
                            });
                        }
                        egui::Popup::menu(&ev).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                            for x in events.events.iter_mut().filter(|x| x.clip == clip.name || (x.clip.is_empty() && clip_i == 0)) {
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new(format!("{:.2} s", x.at)).monospace());
                                    ui.add(egui::TextEdit::singleline(&mut x.sound).desired_width(160.0).hint_text("a sound event"));
                                });
                            }
                            if ui.button(format!("Add one at {:.2} s", a.time)).clicked() {
                                events.events.push(AnimEvent { clip: clip.name.clone(), at: a.time, sound: "footstep".into() });
                            }
                        });
                    });
                });
            });
            // What it does when.
            look::card().show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(right_w - 26.0);
                    ui.set_min_height(h - 26.0);
                    ui.label(egui::RichText::new("What it does when").strong().color(look::TEXT));
                    ui.add_space(6.0);
                    match &graph {
                        Some(g) if !g.rules.is_empty() => {
                            for (k, r) in g.rules.iter().enumerate() {
                                let on = self.anim_view.rule == Some(k);
                                let from = if r.from == "*" || r.from.is_empty() { "Any".to_string() } else { r.from.clone() };
                                let mut job = egui::text::LayoutJob::default();
                                let f = |c: egui::Color32, strong: bool| egui::TextFormat { font_id: egui::FontId::new(13.0, if strong { egui::FontFamily::Name("Geist Medium".into()) } else { egui::FontFamily::Proportional }), color: c, ..Default::default() };
                                job.append(&format!("{from} → "), 0.0, f(look::SOFT, false));
                                job.append(&r.to, 0.0, f(look::TEXT, true));
                                job.append(&format!(" {}", rule_words(r)), 0.0, f(look::SOFT, false));
                                job.wrap.max_width = right_w - 60.0;
                                let text = ui.painter().layout_job(job);
                                let (rr, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), text.size().y + 20.0), egui::Sense::click());
                                ui.painter().rect_filled(rr, egui::CornerRadius::same(8), if on { look::PICKED } else if resp.hovered() { look::RAISED } else { look::CARD });
                                if on {
                                    ui.painter().rect_stroke(rr, egui::CornerRadius::same(8), egui::Stroke::new(1.0, look::EMBER), egui::StrokeKind::Inside);
                                }
                                ui.painter().galley(rr.min + egui::vec2(10.0, 10.0), text, look::TEXT);
                                if resp.on_hover_text("Shows the clip it goes to").clicked() {
                                    self.anim_view.rule = Some(k);
                                    if let Some(s) = g_state_clip(g, &r.to) {
                                        a.clip = s;
                                        a.time = 0.0;
                                    }
                                }
                                ui.add_space(4.0);
                            }
                            ui.add_space(4.0);
                            if ui.add(look::pill_button("Change the rules…")).on_hover_text("The animation graph: its states and the rules between them").clicked() {
                                open_graph = true;
                            }
                        }
                        _ => {
                            ui.label(egui::RichText::new("No rules yet: it plays the clip chosen here.").color(look::DIM));
                            ui.add_space(6.0);
                            if ui.add(look::pill_button("Make its rules…")).on_hover_text("An animation graph: states (Idle, Stalk, Run) and when it goes from one to another").clicked() {
                                open_graph = true;
                            }
                        }
                    }
                    ui.add_space((ui.available_height() - 46.0).max(8.0));
                    if ui.add(look::pill_button("Describe a behaviour for Claude").min_size(egui::vec2(ui.available_width(), 34.0))).on_hover_text("Opens Claude with this thing named: say how it should behave").clicked() {
                        describe = true;
                    }
                });
            });
        });
        if let (Some(ask), Some(model)) = (ask, &model) {
            let mut file = made_file.clone().unwrap_or_default();
            let old = file.clone();
            match ask {
                MadeAsk::Make(m) => {
                    a.clip = m.name.clone();
                    a.time = 0.0;
                    self.anim_view.make = None;
                    file.clips.push(m);
                }
                MadeAsk::Key(k) => {
                    if let Some(c) = made_now.and_then(|i| file.clips.get_mut(i)) {
                        c.keys.retain(|x| !(x.node == k.node && (x.at - k.at).abs() < 1.0 / made_clips::RATE));
                        c.keys.push(k);
                        c.keys.sort_by(|a, b| a.at.total_cmp(&b.at));
                    }
                }
                MadeAsk::DropKey(i) => {
                    if let Some(c) = made_now.and_then(|n| file.clips.get_mut(n)) {
                        if i < c.keys.len() {
                            c.keys.remove(i);
                        }
                    }
                }
            }
            self.anim_view.said = Some(match self.set_made_clips(e, model, &nodes, &old, &file) {
                Ok(()) => format!("Saved in {}", made_clips::path_for(model).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()),
                Err(why) => why,
            });
        }
        if describe {
            let who = self.game.world.get::<Name>(e).map(|n| n.0.clone()).unwrap_or_else(|| "the chosen thing".into());
            let claude = self.claude.get_or_insert_with(crate::claude_pane::ClaudePane::default);
            claude.text = format!("Make {who}'s animation rules (its graph, from its clips) behave like this: ");
        }
        if open_graph {
            self.anim_graph = Some(crate::anim_graph_pane::AnimGraphPane { entity: e, picked: crate::anim_graph_pane::Picked::Nothing, new_value: String::new() });
        }
        // Space plays or pauses; the arrows step a frame.
        if !ui.ctx().egui_wants_keyboard_input() {
            let (space, left, right) = ui.input(|i| (i.key_pressed(egui::Key::Space), i.key_pressed(egui::Key::ArrowLeft), i.key_pressed(egui::Key::ArrowRight)));
            if space {
                a.playing = !a.playing;
            }
            if left || right {
                a.time = (a.time + if right { 1.0 } else { -1.0 } / 30.0).clamp(0.0, length);
                a.playing = false;
            }
        }
        // Playing in the editor (the level isn't playing): move time on here, and pose the model.
        if a.playing && self.playing.is_none() {
            let dt = ui.input(|i| i.stable_dt).min(0.1);
            let len = nodes.clips[if a.clip.is_empty() { 0 } else { nodes.clips.iter().position(|c| c.name == a.clip).unwrap_or(0) }].length.max(1e-4);
            a.time += dt * a.speed;
            a.time = if a.looping { a.time.rem_euclid(len) } else { a.time.clamp(0.0, len) };
            ui.ctx().request_repaint();
        }
        let shown = nodes.clips[if a.clip.is_empty() { 0 } else { nodes.clips.iter().position(|c| c.name == a.clip).unwrap_or(0) }].clone();
        if self.playing.is_none() {
            pose(&mut self.game.world, &nodes, &shown, a.time);
        }
        let settings_changed = a.clip != before.clip || a.looping != before.looping || a.speed != before.speed;
        if let Some(x) = self.game.world.get_mut::<Animator>(e) {
            *x = a;
        }
        if events != events_before {
            if events.events.is_empty() {
                self.game.world.remove::<AnimEvents>(e);
            } else {
                self.game.world.insert(e, events);
            }
            self.changed();
        } else if settings_changed {
            self.changed();
        }
        close
    }
}

impl Editor {
    /// The model file a thing was made from (from the level's folder), if it was.
    pub fn model_file(&self, e: Entity) -> Option<std::path::PathBuf> {
        let f = &self.game.world.get::<hearth_game::ModelRef>(e)?.file;
        let p = std::path::PathBuf::from(f);
        Some(if p.is_absolute() { p } else { self.folder.join(p) })
    }

    /// Saves a model's made clips and gives the thing (and what's placed from the model next) the clips baked
    /// again; the file's own clips are kept as they came.
    pub fn set_made_clips(&mut self, e: Entity, model: &std::path::Path, nodes: &ModelNodes, old: &ClipFile, new: &ClipFile) -> Result<(), String> {
        let (all, notes) = made_clips::with_made(&own_clips(nodes, old), new);
        made_clips::save(model, new)?;
        let clips = std::sync::Arc::new(all);
        if let Some(n) = self.game.world.get_mut::<ModelNodes>(e) {
            n.clips = clips.clone();
        }
        if let Some(cache) = self.game.world.resource_mut::<hearth_game::ModelCache>() {
            cache.set_clips(model, clips);
        }
        if let Some(first) = notes.into_iter().next() {
            return Err(first);
        }
        Ok(())
    }
}

/// A model's own clips (without the ones made here).
pub fn own_clips(nodes: &ModelNodes, made: &ClipFile) -> Vec<hearth_assets::AnimationAsset> {
    nodes.clips.iter().filter(|c| !made.clips.iter().any(|m| m.name == c.name)).cloned().collect()
}

/// The clip a state of the graph plays.
fn g_state_clip(g: &hearth_game::AnimGraph, state: &str) -> Option<String> {
    g.state(state).map(|s| s.clip.clone())
}

fn trim(v: f32) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// A little figure (the Animation tile's).
fn figure(p: &egui::Painter, c: egui::Pos2, colour: egui::Color32) {
    let st = egui::Stroke::new(1.8, colour);
    p.circle_filled(c + egui::vec2(0.0, -6.5), 2.4, colour);
    p.line_segment([c + egui::vec2(0.0, -3.5), c + egui::vec2(0.0, 2.5)], st);
    p.line_segment([c + egui::vec2(-5.0, -1.5), c + egui::vec2(5.0, -1.5)], st);
    p.line_segment([c + egui::vec2(0.0, 2.5), c + egui::vec2(-3.5, 8.0)], st);
    p.line_segment([c + egui::vec2(0.0, 2.5), c + egui::vec2(3.5, 8.0)], st);
}

fn pill_at(ui: &egui::Ui, at: egui::Pos2, text: &str, on: bool) -> egui::Response {
    let w = ui.painter().layout_no_wrap(text.to_string(), egui::FontId::proportional(12.5), look::TEXT).size().x + 22.0;
    let r = egui::Rect::from_min_size(at, egui::vec2(w, 26.0));
    let resp = ui.interact(r, ui.scope_id().with(("anim pill", text.to_string())), egui::Sense::click());
    let fill = if on { look::TEXT } else if resp.hovered() { look::RAISED } else { egui::Color32::TRANSPARENT };
    ui.painter().rect_filled(r, egui::CornerRadius::same(13), fill);
    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(12.5), if on { look::ON_EMBER } else { look::TEXT });
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_rules_and_parts_read_plainly() {
        assert!(is_leg("Hound_LeftFoot") && is_leg("rear_leg.L") && !is_leg("Spine2"));
        assert_eq!(spans(vec![0.0, 0.1, 0.2, 1.4, 1.5], 2.4), vec![(0.0, 0.2), (1.4, 1.5)]);
        let rule = |when: &[&str], at_end: bool| hearth_game::anim_graph::GraphRule { from: "Run".into(), to: "Lunge".into(), when: when.iter().map(|s| s.to_string()).collect(), at_end, ..Default::default() };
        assert_eq!(rule_words(&rule(&["distance < 3"], false)), "within 3 m");
        assert_eq!(rule_words(&rule(&["hears_you"], false)), "when hears you");
        assert_eq!(rule_words(&rule(&[], true)), "at the end of its clip");
        assert_eq!(trim(1.0), "1");
    }
}
