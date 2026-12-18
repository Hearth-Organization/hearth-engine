//! Add component (HearthAddComponent), as approved: give the picked thing a part, found by a few letters or by kind
//! (Suggested for this thing, the game's own scripts, Lights, Physics, Audio, AI and pathing, Scripting, Rendering,
//! UI), each with what it does; the game's own are marked with its name. Arrow keys move, Enter adds, Shift+Enter
//! adds and keeps it open, Esc closes.

use glam::Vec3;
use hearth_physics::{Body, Shape, ShapeKind};
use hearth_world::{Entity, World};

use crate::look;
use crate::Editor;

/// The kinds, in the order shown (Suggested and the game's own come first).
pub const KINDS: [&str; 8] = ["Lights", "Physics", "Audio", "AI and pathing", "Scripting", "Rendering", "Camera and animation", "UI"];

/// A part to add: its kind, name, what it does, the icon letter, and whether the thing has it already.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub kind: String,
    pub name: String,
    pub about: String,
    pub icon: look::Icon,
    /// The game's own (a script in the project): its name, for the tag.
    pub game: Option<String>,
    /// A script file (the game's own), or an engine part's key.
    pub key: String,
}

const ENGINE: &[(&str, &str, &str, &str, look::Icon)] = &[
    ("Lights", "point", "Point light", "Light that shines in every direction.", look::Icon::Lamp),
    ("Lights", "spot", "Spot light", "Light in a cone, along the thing's front.", look::Icon::Lamp),
    ("Lights", "flicker", "Flickering light", "A light that dips and buzzes now and then.", look::Icon::Sparkle),
    ("Lights", "sun", "Sun", "Light from far away, the same everywhere.", look::Icon::Sun),
    ("Physics", "solid", "Solid", "Never moves; things bump into it (floors, walls).", look::Icon::Solid),
    ("Physics", "dynamic", "Physics object", "Falls and gets pushed.", look::Icon::Solid),
    ("Physics", "moved", "Moved by the game", "Doors and lifts: pushes things out of the way.", look::Icon::Move),
    ("Physics", "trigger", "Trigger area", "Runs something when a player walks in.", look::Icon::Empty),
    ("Physics", "joint", "Joint (hinge)", "Swings on a hinge (doors, lids).", look::Icon::Turn),
    ("Physics", "push", "Push region", "Wind, a fan or water: pushes what's inside.", look::Icon::Sparkle),
    ("Physics", "walker", "Walker", "Walks on the ground, up steps and slopes.", look::Icon::Move),
    ("Physics", "destructible", "Breaks", "Breaks into pieces when hit (set up in Destruction).", look::Icon::Solid),
    ("Audio", "emitter", "Sound emitter", "Plays a sound here, with distance falloff.", look::Icon::Sound),
    ("Audio", "listener", "Listener", "Hears for the player (the head or camera).", look::Icon::Sound),
    ("AI and pathing", "hunter", "Hunter", "A monster: hears, sees, hunts the players.", look::Icon::Empty),
    ("AI and pathing", "navigator", "Navigator", "Walks itself along the walk map.", look::Icon::Move),
    ("AI and pathing", "prey", "Prey", "What hunters hunt (the players).", look::Icon::Empty),
    ("Scripting", "script", "Script", "A Hearth Script on it (pick the file after).", look::Icon::Search),
    ("Scripting", "tweens", "Tweens", "Moves, turns or fades it over time.", look::Icon::Turn),
    ("Scripting", "fighter", "Fighter", "Abilities, a combo, hit and hurt boxes (Abilities and combat sets them up).", look::Icon::Move),
    ("Rendering", "particles", "Particles", "Sparks, dust, smoke or rain.", look::Icon::Sparkle),
    ("Rendering", "fx", "Effect", "Emitters made of modules: events, ribbons, meshes (the effect editor).", look::Icon::Sparkle),
    ("Rendering", "shape", "Basic shape", "A cube, ball, cylinder or plane.", look::Icon::Shape),
    ("Rendering", "whitebox", "Grey box", "A box to block out a level (faces and edges change).", look::Icon::Shape),
    ("Rendering", "terrain", "Terrain", "Hills, painted ground.", look::Icon::Ground),
    ("Rendering", "video", "Video screen", "Plays a film on it.", look::Icon::Camera),
    ("Rendering", "hidden", "Hidden", "Not drawn (still there for scripts and physics).", look::Icon::Empty),
    ("Camera and animation", "view", "Camera", "A view the game can see through.", look::Icon::Camera),
    ("Camera and animation", "firstperson", "First person", "The player: walks, looks, sprints and jumps.", look::Icon::Camera),
    ("Camera and animation", "follow", "Follow", "A camera that follows a thing.", look::Icon::Move),
    ("Camera and animation", "shake", "Shake", "Shakes the camera.", look::Icon::Turn),
    ("Camera and animation", "animator", "Animator", "Plays the model's animations.", look::Icon::Sound),
    ("UI", "canvas", "Game UI canvas", "Shows a HUD or menu canvas (made in Game UI).", look::Icon::Empty),
];

/// What a thing has (for Suggested, and to leave out what it has).
fn has(w: &World, e: Entity, key: &str) -> bool {
    match key {
        "point" | "spot" => w.has::<hearth_game::Lamp>(e),
        "flicker" => w.has::<hearth_game::view::Flicker>(e),
        "sun" => w.has::<hearth_game::SunLight>(e),
        "solid" | "dynamic" | "moved" | "trigger" => w.has::<Body>(e),
        "joint" => w.has::<hearth_physics::Joint>(e),
        "push" => w.has::<hearth_physics::ForceRegion>(e),
        "walker" => w.has::<hearth_game::Walker>(e),
        "destructible" => w.has::<hearth_game::destruction::Destructible>(e),
        "emitter" => w.has::<hearth_audio::Emitter>(e),
        "listener" => w.has::<hearth_audio::Listener>(e),
        "hunter" => w.has::<hearth_nav::hunt::Hunter>(e),
        "navigator" => w.has::<hearth_nav::Navigator>(e),
        "prey" => w.has::<hearth_nav::hunt::Prey>(e),
        "script" => w.has::<hearth_game::scripting::Script>(e),
        "tweens" => w.has::<hearth_game::Tweens>(e),
        "fighter" => w.has::<hearth_game::combat::Combatant>(e),
        "particles" => w.has::<hearth_game::ParticleEmitter>(e),
        "fx" => w.has::<hearth_game::fx::Fx>(e),
        "shape" => w.has::<hearth_game::Primitive>(e),
        "whitebox" => w.has::<hearth_game::WhiteBox>(e),
        "terrain" => w.has::<hearth_game::Terrain>(e),
        "video" => w.has::<hearth_game::video::VideoScreen>(e),
        "hidden" => w.has::<hearth_game::Hidden>(e),
        "view" => w.has::<hearth_game::View>(e),
        "firstperson" => w.has::<hearth_game::FirstPerson>(e),
        "follow" => w.has::<hearth_game::Follow>(e),
        "canvas" => w.has::<hearth_game::canvas::ShowCanvas>(e),
        "shake" => w.has::<hearth_game::Shake>(e),
        "animator" => w.has::<hearth_game::Animator>(e),
        _ => false,
    }
}

/// Every part that can be added to a thing: the game's own scripts first, then the engine's.
pub fn parts(w: &World, e: Entity, project: &std::path::Path, level_folder: &std::path::Path, game: &str) -> Vec<Part> {
    let mut out: Vec<Part> = crate::scripts::list(project)
        .into_iter()
        .map(|path| {
            // From the level's folder (Script files are), or the whole path.
            let file = path.strip_prefix(level_folder).map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|_| path.to_string_lossy().into_owned());
            let about = std::fs::read_to_string(&path).ok().and_then(|t| t.lines().find(|l| l.trim_start().starts_with("//")).map(|l| l.trim_start_matches(['/', ' ']).to_string())).unwrap_or_else(|| "A script of this game's.".into());
            let name = std::path::Path::new(&file).file_stem().map(|n| n.to_string_lossy().replace(['_', '-'], " ")).unwrap_or_default();
            let mut name = name;
            if let Some(f) = name.get_mut(0..1) {
                f.make_ascii_uppercase();
            }
            Part { kind: game.to_string(), name, about, icon: look::Icon::Search, game: Some(game.to_string()), key: file }
        })
        .collect();
    out.extend(ENGINE.iter().filter(|(_, key, ..)| !has(w, e, key)).map(|(kind, key, name, about, icon)| Part { kind: kind.to_string(), name: name.to_string(), about: about.to_string(), icon: *icon, game: None, key: key.to_string() }));
    out
}

/// What fits this thing (shown first): lights for a light, physics for a shape, sound for a speaker, and so on.
pub fn suggested(w: &World, e: Entity, all: &[Part]) -> Vec<Part> {
    let mut keys: Vec<&str> = Vec::new();
    if w.has::<hearth_game::Lamp>(e) {
        keys.extend(["flicker", "emitter", "script"]);
    }
    if w.has::<hearth_game::Primitive>(e) || w.has::<hearth_game::ModelRef>(e) || w.has::<hearth_game::WhiteBox>(e) {
        keys.extend(["solid", "dynamic", "trigger", "point"]);
    }
    if w.has::<hearth_game::FirstPerson>(e) {
        keys.extend(["listener", "prey", "walker"]);
    }
    if w.has::<hearth_game::Walker>(e) {
        keys.extend(["navigator", "hunter"]);
    }
    if keys.is_empty() {
        keys.extend(["point", "emitter", "shape", "solid", "script", "particles"]);
    }
    let mut out: Vec<Part> = keys.iter().filter_map(|k| all.iter().find(|p| p.key == *k)).cloned().collect();
    // The game's own scripts fit everything.
    out.extend(all.iter().filter(|p| p.game.is_some()).take(3).cloned());
    out
}

/// The parts that have these letters (in the name or what it does).
pub fn search<'a>(all: &'a [Part], words: &str) -> Vec<&'a Part> {
    let w = words.trim().to_lowercase();
    let mut hits: Vec<(usize, &Part)> = all.iter().filter_map(|p| {
        let name = p.name.to_lowercase();
        if w.is_empty() {
            Some((1, p))
        } else if name.starts_with(&w) {
            Some((0, p))
        } else if name.contains(&w) || p.about.to_lowercase().contains(&w) {
            Some((1, p))
        } else {
            None
        }
    }).collect();
    hits.sort_by_key(|(rank, _)| *rank);
    hits.into_iter().map(|(_, p)| p).collect()
}

/// Gives a thing a part. Gives what it did.
pub fn add(w: &mut World, e: Entity, part: &Part) -> String {
    if part.game.is_some() {
        w.insert(e, hearth_game::scripting::Script { file: part.key.clone() });
        return format!("gave it {}", part.name);
    }
    let lamp = hearth_game::Lamp { color: [1.0, 0.85, 0.6], intensity: 6.0, range: 10.0, cone: None, shadows: false, size: 0.0, length: 0.0, width: 0.0 };
    match part.key.as_str() {
        "point" => w.insert(e, lamp),
        "spot" => w.insert(e, hearth_game::Lamp { cone: Some([20.0, 35.0]), shadows: true, ..lamp }),
        "flicker" => {
            if !w.has::<hearth_game::Lamp>(e) {
                w.insert(e, hearth_game::Lamp { color: [1.0, 0.95, 0.75], size: 0.6, ..lamp });
            }
            w.insert(e, hearth_game::view::Flicker::default());
        }
        "sun" => w.insert(e, hearth_game::SunLight::default()),
        "solid" | "dynamic" | "moved" | "trigger" => {
            w.insert(e, match part.key.as_str() {
                "dynamic" => Body::Dynamic,
                "moved" => Body::Moved,
                _ => Body::Fixed,
            });
            if !w.has::<Shape>(e) {
                w.insert(e, Shape::new(ShapeKind::Box { half: Vec3::splat(0.5) }));
            }
            if part.key == "trigger" {
                if let Some(s) = w.get_mut::<Shape>(e) {
                    s.sensor = true;
                    s.layer = hearth_physics::layers::TRIGGER;
                }
            }
        }
        "joint" => w.insert(e, hearth_physics::Joint { kind: hearth_physics::JointKind::Hinge { axis: Vec3::Z, limits: Some([-100.0, 100.0]), motor: 0.0 }, ..Default::default() }),
        "push" => {
            w.insert(e, hearth_physics::ForceRegion::default());
            if !w.has::<Body>(e) {
                w.insert(e, Body::Fixed);
            }
            if !w.has::<Shape>(e) {
                w.insert(e, Shape { sensor: true, ..Shape::new(ShapeKind::Box { half: Vec3::splat(1.0) }) });
            }
        }
        "walker" => {
            w.insert(e, hearth_game::Walker::default());
            if !w.has::<Body>(e) {
                w.insert(e, Body::Moved);
            }
            if !w.has::<Shape>(e) {
                w.insert(e, Shape::new(ShapeKind::Capsule { half_height: 0.55, radius: 0.35 }));
            }
        }
        "emitter" => w.insert(e, hearth_audio::Emitter { sound: "sound name".into(), ..Default::default() }),
        "listener" => w.insert(e, hearth_audio::Listener),
        "hunter" => w.insert(e, hearth_nav::hunt::Hunter::default()),
        "navigator" => w.insert(e, hearth_nav::Navigator::default()),
        "prey" => w.insert(e, hearth_nav::hunt::Prey),
        "destructible" => {
            w.insert(e, hearth_game::destruction::Destructible::default());
            if !w.has::<Body>(e) {
                w.insert(e, Body::Fixed);
            }
            if !w.has::<hearth_physics::Shape>(e) {
                w.insert(e, hearth_physics::Shape::new(hearth_physics::ShapeKind::Box { half: glam::Vec3::splat(0.5) }));
            }
        }
        "script" => w.insert(e, hearth_game::scripting::Script { file: String::new() }),
        "tweens" => w.insert(e, hearth_game::Tweens::default()),
        "fighter" => w.insert(e, hearth_game::combat::Combatant::default()),
        "particles" => w.insert(e, hearth_game::ParticleEmitter::default()),
        "fx" => w.insert(e, hearth_game::fx::Fx::default()),
        "shape" => w.insert(e, hearth_game::Primitive::new(hearth_game::BasicShape::Cube)),
        "whitebox" => w.insert(e, hearth_game::WhiteBox::default()),
        "terrain" => w.insert(e, hearth_game::Terrain::default()),
        "video" => w.insert(e, hearth_game::video::VideoScreen::default()),
        "hidden" => w.insert(e, hearth_game::Hidden),
        "view" => w.insert(e, hearth_game::View::default()),
        "firstperson" => w.insert(e, hearth_game::FirstPerson::default()),
        "follow" => w.insert(e, hearth_game::Follow::default()),
        "shake" => w.insert(e, hearth_game::Shake::default()),
        "animator" => w.insert(e, hearth_game::Animator::default()),
        "canvas" => w.insert(e, hearth_game::canvas::ShowCanvas::default()),
        _ => return format!("{} can't be added here", part.name),
    }
    format!("gave it {}", part.name.to_lowercase())
}

#[derive(Default)]
pub struct AddComponent {
    pub search: String,
    /// The kind shown (None: Suggested).
    pub kind: Option<String>,
    pub at: usize,
}

impl Editor {
    pub(crate) fn add_component_box(&mut self, ui: &mut egui::Ui) {
        let Some(mut pane) = self.add_component.take() else { return };
        let Some(e) = self.selected.filter(|e| self.game.world.is_alive(*e)) else {
            self.note("pick a thing first, then Add component");
            return;
        };
        let project = crate::hub::project_of(&self.folder).unwrap_or_else(|| self.folder.clone());
        let game = Some(crate::splash::project_of(self.path.as_deref())).filter(|g| !g.is_empty()).unwrap_or_else(|| "This game".into());
        let all = parts(&self.game.world, e, &project, &self.folder.clone(), &game);
        let suggested_list = suggested(&self.game.world, e, &all);
        let name = self.game.world.get::<hearth_world::Name>(e).map(|n| n.0.clone()).unwrap_or_else(|| "this".into());
        let shown: Vec<Part> = if !pane.search.trim().is_empty() {
            search(&all, &pane.search).into_iter().cloned().collect()
        } else {
            match &pane.kind {
                None => suggested_list.clone(),
                Some(k) => all.iter().filter(|p| &p.kind == k).cloned().collect(),
            }
        };
        pane.at = pane.at.min(shown.len().saturating_sub(1));
        let (up, down, enter, shift, esc) = ui.input(|i| (i.key_pressed(egui::Key::ArrowUp), i.key_pressed(egui::Key::ArrowDown), i.key_pressed(egui::Key::Enter), i.modifiers.shift, i.key_pressed(egui::Key::Escape)));
        if up {
            pane.at = pane.at.saturating_sub(1);
        }
        if down && pane.at + 1 < shown.len() {
            pane.at += 1;
        }
        let mut add_now: Option<(Part, bool)> = if enter { shown.get(pane.at).cloned().map(|p| (p, shift)) } else { None };
        let mut close = esc;
        let frame = egui::Frame::new().fill(look::PANEL).stroke(egui::Stroke::new(1.0, look::LINE)).corner_radius(egui::CornerRadius::same(16)).inner_margin(egui::Margin::same(16)).shadow(egui::epaint::Shadow { offset: [0, 12], blur: 48, spread: 0, color: egui::Color32::from_black_alpha(150) });
        egui::Window::new("Add component").title_bar(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO).frame(frame).fade_in(false).show(ui.ctx(), |ui| {
            ui.set_width(880.0);
            ui.horizontal(|ui| {
                ui.label(look::heading(format!("Add to \"{name}\""), 16.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(egui::RichText::new("Esc to close").color(look::DIM));
                });
            });
            ui.add_space(6.0);
            egui::Frame::new().fill(look::BACK).stroke(egui::Stroke::new(1.0, look::EMBER.gamma_multiply(0.6))).corner_radius(egui::CornerRadius::same(10)).inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
                    look::icon(ui.painter(), r.center(), 14.0, look::Icon::Search, look::DIM);
                    let te = ui.add(egui::TextEdit::singleline(&mut pane.search).hint_text("Find a part").frame(egui::Frame::NONE).desired_width(ui.available_width() - 90.0));
                    if !te.has_focus() && !esc {
                        te.request_focus();
                    }
                    if te.changed() {
                        pane.at = 0;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(egui::RichText::new(format!("{} result{}", shown.len(), if shown.len() == 1 { "" } else { "s" })).color(look::DIM).small());
                    });
                });
            });
            ui.add_space(10.0);
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(190.0);
                    let mut kinds: Vec<(Option<String>, String, usize)> = vec![(None, "Suggested".into(), suggested_list.len())];
                    if all.iter().any(|p| p.game.is_some()) {
                        kinds.push((Some(game.clone()), game.clone(), all.iter().filter(|p| p.game.is_some()).count()));
                    }
                    for k in KINDS {
                        kinds.push((Some(k.to_string()), k.to_string(), all.iter().filter(|p| p.kind == k).count()));
                    }
                    for (key, label, n) in kinds {
                        let on = pane.search.trim().is_empty() && pane.kind == key;
                        let (r, resp) = ui.allocate_exact_size(egui::vec2(190.0, 30.0), egui::Sense::click());
                        if on {
                            ui.painter().rect_filled(r, egui::CornerRadius::same(8), look::PICKED);
                        }
                        ui.painter().text(r.left_center() + egui::vec2(10.0, 0.0), egui::Align2::LEFT_CENTER, &label, egui::FontId::proportional(13.5), if on { look::EMBER_TEXT } else { look::TEXT });
                        ui.painter().text(r.right_center() - egui::vec2(10.0, 0.0), egui::Align2::RIGHT_CENTER, n.to_string(), egui::FontId::proportional(12.0), look::DIM);
                        if resp.clicked() {
                            pane.kind = key;
                            pane.search.clear();
                            pane.at = 0;
                        }
                    }
                });
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width().max(1.0));
                    if shown.is_empty() {
                        ui.label(egui::RichText::new("Nothing has those letters (or it has them all already).").color(look::DIM));
                    }
                    egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                        for (k, p) in shown.iter().enumerate() {
                            let on = k == pane.at;
                            let resp = egui::Frame::new().fill(if on { look::PICKED } else { egui::Color32::TRANSPARENT }).stroke(egui::Stroke::new(if on { 1.0 } else { 0.0 }, look::EMBER.gamma_multiply(0.6))).corner_radius(egui::CornerRadius::same(10)).inner_margin(egui::Margin::symmetric(10, 8)).show(ui, |ui| {
                                ui.set_width(ui.available_width().max(1.0));
                                ui.horizontal(|ui| {
                                    let (r, _) = ui.allocate_exact_size(egui::vec2(32.0, 32.0), egui::Sense::hover());
                                    ui.painter().rect_filled(r, egui::CornerRadius::same(8), look::RAISED);
                                    look::icon(ui.painter(), r.center(), 16.0, p.icon, look::EMBER_TEXT);
                                    ui.vertical(|ui| {
                                        ui.label(egui::RichText::new(&p.name).color(look::TEXT));
                                        ui.label(egui::RichText::new(&p.about).color(look::DIM).small());
                                    });
                                    if let Some(g) = &p.game {
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            let _ = look::chip(ui, g.split_whitespace().next().unwrap_or(g), look::EMBER_TEXT);
                                        });
                                    }
                                });
                            });
                            let click = resp.response.interact(egui::Sense::click());
                            if click.clicked() {
                                pane.at = k;
                            }
                            if click.double_clicked() {
                                add_now = Some((p.clone(), false));
                            }
                        }
                    });
                });
            });
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("↑ ↓ to move · Enter to add · Shift+Enter adds and keeps this open").color(look::DIM).small());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = shown.get(pane.at).map(|p| format!("Add {}", p.name)).unwrap_or_else(|| "Add".into());
                    if ui.add_enabled(!shown.is_empty(), look::ember_button(&label)).clicked() {
                        add_now = shown.get(pane.at).cloned().map(|p| (p, false));
                    }
                    if ui.add(look::pill_button("Cancel")).clicked() {
                        close = true;
                    }
                });
            });
        });
        if let Some((part, keep)) = add_now {
            let said = add(&mut self.game.world, e, &part);
            self.game.world.update_transforms();
            self.changed();
            self.note(said);
            if !keep {
                close = true;
            }
        }
        if !close {
            self.add_component = Some(pane);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_are_found_suggested_and_added() {
        let mut w = World::new();
        let e = w.spawn_named("Ceiling light 04", hearth_world::Transform::default());
        w.insert(e, hearth_game::Lamp { color: [1.0; 3], intensity: 3.0, range: 7.0, cone: None, shadows: false, size: 0.0, length: 0.0, width: 0.0 });
        let dir = std::env::temp_dir().join(format!("hearth-add-component-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("scripts")).unwrap();
        std::fs::write(dir.join("scripts/footsteps.hs"), "// Step sounds by floor type and speed.\nwhen tick(dt) { }\n").unwrap();
        let all = parts(&w, e, &dir, &dir, "Noclip Protocol");
        assert!(!all.iter().any(|p| p.key == "point"), "it's a light already");
        let steps = all.iter().find(|p| p.game.is_some()).expect("the game's own script");
        assert_eq!((steps.name.as_str(), steps.about.as_str()), ("Footsteps", "Step sounds by floor type and speed."));
        let sug = suggested(&w, e, &all);
        assert_eq!(sug[0].name, "Flickering light");
        let hits = search(&all, "light");
        assert!(hits.iter().any(|p| p.name == "Flickering light"));
        assert!(hits.iter().all(|p| p.name.to_lowercase().contains("light") || p.about.to_lowercase().contains("light")));
        add(&mut w, e, &sug[0]);
        assert!(w.has::<hearth_game::view::Flicker>(e));
        add(&mut w, e, all.iter().find(|p| p.key == "trigger").unwrap());
        assert!(w.get::<Shape>(e).unwrap().sensor);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
