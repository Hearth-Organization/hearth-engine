//! New, open and save level (HearthLevelDialogs), as approved. New level: its name and what to start from (Empty:
//! a camera and light; Backrooms level: the endless generator, a player and the room's sound; Foundation site: an
//! indoor facility room; Copy a level: this one). Open level: the project's levels, found by a few letters, each
//! with its look and when it was last changed. Save first: when there are changes that aren't saved, what changed,
//! and Don't save, Cancel or Save before going on (a new level, another one, or closing the editor).

use std::path::{Path, PathBuf};

use glam::Vec3;
use hearth_game::{levels, Environment, Lamp, SunLight, View, WhiteBox};
use hearth_physics::{Body, Shape, ShapeKind};
use hearth_world::{Transform, World};
use serde_json::Value;

use crate::look;
use crate::Editor;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    Empty,
    Backrooms,
    Foundation,
    Copy,
}

pub const STARTS: [(Start, &str, &str); 4] = [
    (Start::Empty, "Empty", "Just a camera and light"),
    (Start::Backrooms, "Backrooms level", "Endless generator, player, sound"),
    (Start::Foundation, "Foundation site", "Indoor facility kit"),
    (Start::Copy, "Copy a level", "Start from this level"),
];

/// What to do once the changes are saved (or not).
#[derive(Clone, Debug, PartialEq)]
pub enum Then {
    New(String, Start),
    Open(PathBuf),
    /// Open in a game tab of its own (the game open now waits in its tab; nothing to save first).
    OpenInTab(PathBuf),
    Quit,
}

#[derive(Clone, Debug, PartialEq)]
pub enum LevelDialog {
    New { name: String, start: Start },
    Open { search: String, picked: Option<PathBuf> },
    SaveFirst(Then),
}

/// A level's look (for its tile) and when it was last changed, from its file.
pub fn about_level(path: &Path) -> (Option<Environment>, Option<std::time::SystemTime>) {
    let env = std::fs::read(path).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).and_then(|v| serde_json::from_value(v["environment"].clone()).ok());
    (env, std::fs::metadata(path).and_then(|m| m.modified()).ok())
}

/// "Changed 2 hours ago", "Changed just now", "Changed last week".
pub fn ago(when: Option<std::time::SystemTime>) -> String {
    let Some(t) = when.and_then(|t| t.elapsed().ok()) else { return "Not started".into() };
    let s = t.as_secs();
    let words = match s {
        0..=59 => "just now".to_string(),
        60..=3599 => format!("{} min ago", s / 60),
        3600..=7199 => "an hour ago".into(),
        7200..=86_399 => format!("{} hours ago", s / 3600),
        86_400..=172_799 => "yesterday".into(),
        172_800..=604_799 => format!("{} days ago", s / 86_400),
        604_800..=1_209_599 => "last week".into(),
        _ => format!("{} weeks ago", s / 604_800),
    };
    format!("Changed {words}")
}

/// What changed between the level as saved and as it is, in a few words: (how many things, "the Bulb, the Hum sound
/// and the level's look").
pub fn what_changed(saved: &Value, now: &Value) -> (usize, String) {
    let mut names: Vec<String> = Vec::new();
    for (what, _, _) in crate::prefab_pane::changed(saved, now) {
        let thing = what.split(" › ").next().unwrap_or("").to_string();
        if !names.contains(&thing) {
            names.push(thing);
        }
    }
    if saved["environment"] != now["environment"] {
        names.push("the level's look".into());
    }
    if saved["sound"] != now["sound"] {
        names.push("the mixer".into());
    }
    let n = names.len();
    let words = match names.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] if n <= 3 => format!("{} and {last}", rest.join(", ")),
        more => format!("{}, {} and {} more", more[0], more[1], n - 2),
    };
    (n, words)
}

/// A level to start from, as the world it makes.
pub fn template(start: Start) -> World {
    let mut w = World::new();
    let mut env = Environment::default();
    let cam_at = Vec3::new(0.0, -6.0, 1.7);
    match start {
        Start::Empty | Start::Copy => {
            let sun = w.spawn_named("Sun", Transform { rotation: glam::Quat::from_euler(glam::EulerRot::XYZ, 0.5, 0.3, 0.0), ..Transform::default() });
            w.insert(sun, SunLight::default());
            let cam = w.spawn_named("Camera", Transform::at(cam_at));
            w.insert(cam, View::default());
        }
        Start::Backrooms => {
            let gen = hearth_levelgen::Settings::default();
            crate::levelgen_pane::build(&mut w, &gen, 1, 3.0);
            // The player, in the middle of the first room.
            let p = w.spawn_named("Player", Transform::at(Vec3::new(gen.cell_size * 0.5, gen.cell_size * 0.5, 0.95)));
            w.insert(p, hearth_game::FirstPerson::default());
            w.insert(p, hearth_game::Walker::default());
            w.insert(p, Body::Moved);
            w.insert(p, Shape::new(ShapeKind::Capsule { half_height: 0.55, radius: 0.35 }));
            w.insert(p, View::default());
            w.insert(p, hearth_audio::Listener);
            w.insert(p, hearth_nav::hunt::Prey);
            w.insert(p, hearth_audio::Emitter { sound: "roomtone".into(), volume: -12.0, looping: true, range: 8.0, bus: "ambience".into() });
            crate::lighting_pane::built_in()[0].apply(&mut env);
            env.sky = None;
        }
        Start::Foundation => {
            let (sx, sy, h) = (24.0, 16.0, 4.0);
            let mut room = WhiteBox::cube(Vec3::new(sx, sy, 0.2));
            for p in &mut room.points {
                p[2] -= 0.1;
            }
            for (at, size) in [(Vec3::new(0.0, sy / 2.0, 0.0), Vec3::new(sx, 0.3, h)), (Vec3::new(0.0, -sy / 2.0, 0.0), Vec3::new(sx, 0.3, h)), (Vec3::new(sx / 2.0, 0.0, 0.0), Vec3::new(0.3, sy, h)), (Vec3::new(-sx / 2.0, 0.0, 0.0), Vec3::new(0.3, sy, h))] {
                room.join(&WhiteBox::cube(size), at);
            }
            room.color = [0.62, 0.64, 0.66, 1.0];
            let r = w.spawn_named("Facility room", Transform::default());
            w.insert(r, room);
            for (k, x) in [-8.0, 0.0, 8.0].into_iter().enumerate() {
                for (j, y) in [-4.0, 4.0].into_iter().enumerate() {
                    let l = w.spawn_named(&format!("Ceiling light {}", k * 2 + j + 1), Transform::at(Vec3::new(x, y, h - 0.3)));
                    w.insert(l, Lamp { color: [0.85, 0.9, 1.0], intensity: 6.0, range: 9.0, cone: None, shadows: false, size: 0.6, length: 0.0, width: 0.0 });
                }
            }
            let cam = w.spawn_named("Camera", Transform::at(Vec3::new(0.0, -6.0, 1.7)));
            w.insert(cam, View::default());
            crate::lighting_pane::built_in()[2].apply(&mut env);
            env.sky = None;
        }
    }
    w.insert_resource(env);
    w
}

impl Editor {
    /// A level with changes that aren't saved: the changes, measured against the level as saved.
    pub fn changes_since_save(&self) -> (usize, String) {
        what_changed(&self.last_saved, &self.snapshot())
    }

    /// Goes on with what was asked (a new level, another one, closing), once any changes are dealt with.
    pub fn go_on(&mut self, then: Then, renderer: &mut hearth_render::Renderer) {
        let result = match then {
            Then::New(name, start) => self.new_level(&name, start, renderer),
            Then::Open(path) => self.open(&path, renderer),
            Then::OpenInTab(path) => self.open_in_new_tab(&path, renderer),
            Then::Quit => {
                self.wants_quit = true;
                Ok(())
            }
        };
        if let Err(e) = result {
            self.note(e);
        }
    }

    /// Asks about unsaved changes first (Save first), else goes on.
    pub fn after_saving(&mut self, then: Then, renderer: &mut hearth_render::Renderer) {
        if self.unsaved && self.playing.is_none() {
            self.level_dialog = Some(LevelDialog::SaveFirst(then));
        } else {
            self.level_dialog = None;
            self.go_on(then, renderer);
        }
    }

    /// Makes a new level from a start, saved straight away in the project's Levels folder.
    pub fn new_level(&mut self, name: &str, start: Start, renderer: &mut hearth_render::Renderer) -> Result<(), String> {
        let clean: String = name.trim().chars().map(|c| if c.is_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
        if clean.is_empty() {
            return Err("give the level a name".into());
        }
        let project = crate::hub::project_of(&self.folder).unwrap_or_else(|| self.folder.clone());
        let dir = if project.join("Levels").is_dir() { project.join("Levels") } else { project.clone() };
        let path = dir.join(format!("{clean}.json"));
        if path.exists() {
            return Err(format!("there's a level called {clean} already"));
        }
        let value = if start == Start::Copy { self.snapshot() } else { levels::save(&template(start), &self.registry) };
        self.playing = None;
        self.folder = dir.clone();
        self.selected = None;
        self.restore(&value, renderer)?;
        self.undo.clear();
        self.redo.clear();
        self.save(&path)?;
        self.stable = self.snapshot();
        Ok(())
    }

    pub(crate) fn level_dialog_box(&mut self, ui: &mut egui::Ui, renderer: &mut hearth_render::Renderer) {
        let Some(mut d) = self.level_dialog.take() else { return };
        let project = crate::hub::project_of(&self.folder).unwrap_or_else(|| self.folder.clone());
        let level = self.path.as_ref().and_then(|p| p.file_stem()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "the level".into());
        let mut close = false;
        let mut then: Option<Then> = None;
        let mut save_then: Option<Then> = None;
        let frame = egui::Frame::new().fill(look::PANEL).stroke(egui::Stroke::new(1.0, look::LINE)).corner_radius(egui::CornerRadius::same(16)).inner_margin(egui::Margin::same(22));
        let win = |title: &str| egui::Window::new(title.to_string()).title_bar(false).resizable(false).anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 80.0)).frame(frame).fade_in(false);
        match &mut d {
            LevelDialog::New { name, start } => {
                win("New level").show(ui.ctx(), |ui| {
                    ui.set_width(410.0);
                    ui.label(look::heading("New level", 18.0));
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new("Name").color(look::SOFT));
                    let r = ui.add(egui::TextEdit::singleline(name).desired_width(f32::INFINITY));
                    ui.add_space(8.0);
                    ui.label(egui::RichText::new("Start from").color(look::SOFT));
                    egui::Grid::new(ui.scope_id().with("starts")).num_columns(2).spacing([10.0, 10.0]).show(ui, |ui| {
                        for (k, (s, title, about)) in STARTS.iter().enumerate() {
                            let on = *start == *s;
                            let about = if *s == Start::Copy { format!("Start from {level}") } else { about.to_string() };
                            let resp = egui::Frame::new().fill(if on { look::PICKED } else { look::CARD }).stroke(egui::Stroke::new(if on { 1.5 } else { 1.0 }, if on { look::EMBER } else { look::LINE })).corner_radius(egui::CornerRadius::same(10)).inner_margin(egui::Margin::same(12)).show(ui, |ui| {
                                ui.set_width(174.0);
                                ui.set_min_height(48.0);
                                ui.vertical(|ui| {
                                    ui.label(egui::RichText::new(*title).color(look::TEXT).strong());
                                    ui.label(egui::RichText::new(about).color(look::DIM).small());
                                });
                            });
                            if resp.response.interact(egui::Sense::click()).clicked() {
                                *start = *s;
                            }
                            if k % 2 == 1 {
                                ui.end_row();
                            }
                        }
                    });
                    ui.add_space(12.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let go = ui.add_enabled(!name.trim().is_empty(), look::ember_button("Create level")).on_disabled_hover_text("Give it a name first").clicked() || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && !name.trim().is_empty());
                        if go {
                            then = Some(Then::New(name.clone(), *start));
                        }
                        if ui.add(look::pill_button("Cancel")).clicked() {
                            close = true;
                        }
                    });
                });
            }
            LevelDialog::Open { search, picked } => {
                let mut levels: Vec<crate::files::File> = crate::files::scan(&project).into_iter().filter(|f| f.kind == crate::files::Kind::Level).collect();
                levels.sort_by_key(|f| std::cmp::Reverse(std::fs::metadata(&f.path).and_then(|m| m.modified()).ok()));
                win("Open level").show(ui.ctx(), |ui| {
                    ui.set_width(410.0);
                    ui.label(look::heading("Open level", 18.0));
                    ui.add_space(6.0);
                    ui.add(egui::TextEdit::singleline(search).hint_text("Find a level").desired_width(f32::INFINITY));
                    ui.add_space(8.0);
                    let words = search.to_lowercase();
                    let shown: Vec<&crate::files::File> = levels.iter().filter(|f| words.is_empty() || f.name.to_lowercase().contains(&words)).collect();
                    if shown.is_empty() {
                        ui.label(egui::RichText::new(if levels.is_empty() { "No levels in this project yet: New level makes one." } else { "No level has those letters." }).color(look::DIM));
                    }
                    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                        for f in shown {
                            let on = picked.as_deref() == Some(f.path.as_path());
                            let (env, when) = about_level(&f.path);
                            let resp = egui::Frame::new().fill(if on { look::PICKED } else { egui::Color32::TRANSPARENT }).stroke(egui::Stroke::new(if on { 1.5 } else { 0.0 }, look::EMBER)).corner_radius(egui::CornerRadius::same(10)).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
                                ui.set_width(ui.available_width().max(1.0));
                                ui.horizontal(|ui| {
                                    let (r, _) = ui.allocate_exact_size(egui::vec2(64.0, 40.0), egui::Sense::hover());
                                    let (top, bottom) = crate::lighting_pane::Look::of(&env.unwrap_or_default()).swatch();
                                    let mut mesh = egui::Mesh::default();
                                    for (p, c) in [(r.left_top(), top), (r.right_top(), top), (r.right_bottom(), bottom), (r.left_bottom(), bottom)] {
                                        mesh.colored_vertex(p, c);
                                    }
                                    mesh.add_triangle(0, 1, 2);
                                    mesh.add_triangle(0, 2, 3);
                                    ui.painter().add(mesh);
                                    ui.vertical(|ui| {
                                        let stem = Path::new(&f.name).file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                                        ui.label(egui::RichText::new(stem).color(look::TEXT).strong());
                                        ui.label(egui::RichText::new(ago(when)).color(look::DIM).small());
                                    });
                                });
                            });
                            let click = resp.response.interact(egui::Sense::click());
                            if click.clicked() {
                                *picked = Some(f.path.clone());
                            }
                            if click.double_clicked() {
                                then = Some(Then::Open(f.path.clone()));
                            }
                        }
                    });
                    ui.add_space(10.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add_enabled(picked.is_some(), look::ember_button("Open")).on_disabled_hover_text("Pick a level first").clicked() {
                            then = picked.clone().map(Then::Open);
                        }
                        if ui.add_enabled(picked.is_some(), look::pill_button("Open in a new tab")).on_hover_text("Both games stay open in tabs; the hidden one waits, paused").on_disabled_hover_text("Pick a level first").clicked() {
                            then = picked.clone().map(Then::OpenInTab);
                        }
                        if ui.add(look::pill_button("Cancel")).clicked() {
                            close = true;
                        }
                    });
                });
            }
            LevelDialog::SaveFirst(next) => {
                let (n, words) = self.changes_since_save();
                win("Save first").show(ui.ctx(), |ui| {
                    ui.set_width(350.0);
                    ui.label(look::heading(format!("Save {level} first?"), 18.0));
                    ui.add_space(4.0);
                    let text = if n == 0 { "There are changes since you last saved.".to_string() } else { format!("You changed {n} thing{} since you last saved: {words}.", if n == 1 { "" } else { "s" }) };
                    ui.label(egui::RichText::new(text).color(look::SOFT));
                    ui.add_space(6.0);
                    egui::Frame::new().fill(look::BACK).corner_radius(egui::CornerRadius::same(8)).inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
                        ui.set_width(ui.available_width().max(1.0));
                        ui.label(egui::RichText::new("Hearth Engine keeps a backup every 2 minutes, so nothing is lost if it closes.").color(look::DIM).small());
                    });
                    ui.add_space(10.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(look::ember_button("Save")).clicked() {
                            save_then = Some(next.clone());
                        }
                        if ui.add(look::pill_button("Cancel")).clicked() {
                            close = true;
                        }
                        if ui.add(egui::Button::new(egui::RichText::new("Don't save").color(look::EMBER_TEXT)).frame(false)).clicked() {
                            then = Some(next.clone());
                        }
                    });
                });
            }
        }
        if let Some(t) = save_then {
            match &self.path.clone() {
                Some(p) => match self.save(p) {
                    Ok(()) => self.go_on(t, renderer),
                    Err(e) => {
                        self.note(format!("Couldn't save: {e}"));
                        self.level_dialog = Some(d);
                    }
                },
                None => {
                    self.note("save the level somewhere first (File › Save as)");
                    self.level_dialog = Some(d);
                }
            }
            return;
        }
        if let Some(t) = then {
            match (&d, t) {
                (_, Then::OpenInTab(p)) => self.go_on(Then::OpenInTab(p), renderer),
                (LevelDialog::SaveFirst(_), t) => {
                    self.unsaved = false;
                    self.go_on(t, renderer);
                }
                (_, t) => self.after_saving(t, renderer),
            }
            return;
        }
        if !close {
            self.level_dialog = Some(d);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn what_changed_since_saving_is_said_and_templates_make_levels() {
        let saved = json!({"entities": [{"components": {"Name": "Hum sound", "Emitter": {"volume": -14.0}}}, {"components": {"Name": "Bulb", "Transform": {"translation": [0, 0, 3]}}}], "environment": {"exposure": 1.0}});
        let now = json!({"entities": [{"components": {"Name": "Hum sound", "Emitter": {"volume": -20.0}}}, {"components": {"Name": "Bulb", "Transform": {"translation": [1, 0, 3]}}}], "environment": {"exposure": 0.5}});
        assert_eq!(what_changed(&saved, &now), (3, "Bulb, Hum sound and the level's look".to_string()));
        assert_eq!(what_changed(&saved, &saved).0, 0);
        assert_eq!(ago(None), "Not started");
        assert_eq!(ago(Some(std::time::SystemTime::now() - std::time::Duration::from_secs(7300))), "Changed 2 hours ago");
        let back = template(Start::Backrooms);
        assert!(back.query::<hearth_game::FirstPerson>().next().is_some() && back.query::<WhiteBox>().next().is_some());
        let site = template(Start::Foundation);
        assert_eq!(site.query::<Lamp>().count(), 6);
        assert!(template(Start::Empty).query::<View>().next().is_some());
    }
}
