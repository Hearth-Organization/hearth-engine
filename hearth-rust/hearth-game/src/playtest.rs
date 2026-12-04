//! The full-screen playtest's overlay (HearthPlaytestOverlay): when the editor plays a level full screen
//! (`hearth-launcher LEVEL --playtest`), a bar along the top says what's being tested, how fast it runs and how much
//! memory the game uses, with "Back to editor (Esc)"; along the bottom, the keys: F8 pause, F9 screenshot (into the
//! project's user/shots), F10 free camera (fly around, the game keeps going), F11 windowed or full screen.

use std::path::PathBuf;

use glam::Vec3;
use hearth_world::{Transform, World};

use crate::view::{Fly, View};

/// The playtest's state (a world resource, only in a playtest).
#[derive(Clone, Debug, Default)]
pub struct Playtest {
    /// The level being tested (its name).
    pub level: String,
    pub paused: bool,
    /// The free camera, while it's on.
    pub free_camera: Option<hearth_world::Entity>,
    /// Where screenshots go.
    pub shots: PathBuf,
    /// Asked for by the keys; the window does them (it has the screen and the picture).
    pub quit: bool,
    pub screenshot: bool,
    pub toggle_window: bool,
    /// A short note shown for a moment ("Saved shot-…png").
    pub said: Option<(String, f32)>,
}

impl Playtest {
    pub fn new(level: &std::path::Path) -> Playtest {
        let name = level.file_stem().map(|n| n.to_string_lossy().trim_start_matches('.').replace("playtest-level", "level").to_string()).unwrap_or_default();
        let project = level.ancestors().find(|a| a.join("project.json").is_file()).map(PathBuf::from).or_else(|| level.parent().map(PathBuf::from)).unwrap_or_default();
        Playtest { level: name, shots: project.join("user").join("shots"), ..Playtest::default() }
    }
}

/// The game's memory in megabytes (from /proc; None elsewhere).
pub fn memory_mb() -> Option<f32> {
    let text = std::fs::read_to_string("/proc/self/status").ok()?;
    let kb: f32 = text.lines().find(|l| l.starts_with("VmRSS:"))?.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb / 1024.0)
}

/// Turns the free camera on or off: a flying camera where the game's camera is now, shown instead of it.
pub fn toggle_free_camera(w: &mut World) {
    let Some(p) = w.resource::<Playtest>().cloned() else { return };
    match p.free_camera {
        Some(e) => {
            end_flying(w, e);
            if let Some(p) = w.resource_mut::<Playtest>() {
                p.free_camera = None;
            }
        }
        None => {
            let e = start_flying(w);
            if let Some(p) = w.resource_mut::<Playtest>() {
                p.free_camera = Some(e);
            }
        }
    }
}

/// A flying camera where the game's camera is now, shown instead of it (the playtest's free camera, the debug
/// overlay's Fly).
pub fn start_flying(w: &mut World) -> hearth_world::Entity {
    let from = crate::cameras::final_camera(w);
    let eye = from.map(|c| c.eye).unwrap_or(Vec3::new(0.0, -5.0, 2.0));
    let look = from.map(|c| (c.target - c.eye).normalize_or(Vec3::Y)).unwrap_or(Vec3::Y);
    let yaw = (-look.x).atan2(look.y).to_degrees();
    let pitch = look.z.clamp(-1.0, 1.0).asin().to_degrees();
    let e = w.spawn_named("Free camera", Transform::at(eye));
    w.insert(e, View::default());
    w.insert(e, Fly { yaw, pitch, ..Fly::default() });
    if w.resource::<crate::cameras::Cameras>().is_none() {
        w.insert_resource(crate::cameras::Cameras::default());
    }
    if let Some(cams) = w.resource_mut::<crate::cameras::Cameras>() {
        cams.cut_to(e);
    }
    e
}

/// Back to the game's own camera (the first one).
pub fn end_flying(w: &mut World, e: hearth_world::Entity) {
    w.despawn(e);
    let first = w.query::<View>().map(|(e, _)| e).next();
    if let (Some(c), Some(cams)) = (first, w.resource_mut::<crate::cameras::Cameras>()) {
        cams.cut_to(c);
    }
}

/// Someone else playing (Claude, the Hearth helper, a test through the remote console): who, what they're doing,
/// the keys they hold. Shown on the playtest's "… is driving" card until control is taken back.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Driving {
    pub who: String,
    pub doing: String,
    pub held: Vec<String>,
}

/// The console lines someone driving uses: `drive WHO what they're doing`, `press KEY`, `release KEY`, `undrive`.
pub fn register(w: &mut World) {
    let Some(c) = w.resource_mut::<crate::console::Console>() else { return };
    c.command("drive", "drive WHO what they're doing: someone else plays (the card says so)", |w, a| {
        let who = a.first().map(|s| s.to_string()).unwrap_or_else(|| "Someone".into());
        let doing = a.iter().skip(1).copied().collect::<Vec<_>>().join(" ");
        let held = w.resource::<Driving>().map(|d| d.held.clone()).unwrap_or_default();
        w.insert_resource(Driving { who: who.clone(), doing, held });
        format!("{who} is driving")
    });
    c.command("press", "press KEY: holds a key down for whoever is driving", |w, a| drive_key(w, a, true));
    c.command("release", "release KEY: lets a key go", |w, a| drive_key(w, a, false));
    c.command("undrive", "undrive: gives control back", |w, _| {
        take_back(w);
        "control is back with the player".into()
    });
}

fn drive_key(w: &mut World, a: &[&str], down: bool) -> String {
    if w.resource::<Driving>().is_none() {
        return "nobody is driving: drive WHO first (control was taken back, or never given)".into();
    }
    let Some(name) = a.first() else { return "which key?".into() };
    let Some(code) = crate::input::key_named(name) else { return format!("\"{name}\" isn't a key") };
    if let Some(i) = w.resource_mut::<crate::Input>() {
        i.set(crate::Control::Key(code), down);
    }
    if let Some(d) = w.resource_mut::<Driving>() {
        let k = name.to_ascii_uppercase();
        d.held.retain(|h| *h != k);
        if down {
            d.held.push(k);
        }
    }
    String::new()
}

/// Take back control: whoever was driving lets go of every key, and the card goes.
pub fn take_back(w: &mut World) {
    let Some(d) = w.remove_resource::<Driving>() else { return };
    for k in d.held {
        if let (Some(code), Some(i)) = (crate::input::key_named(&k), w.resource_mut::<crate::Input>()) {
            i.set(crate::Control::Key(code), false);
        }
    }
}

/// The overlay (a ui layer), as approved: the bar at the top (testing what, its seed, frames a second, Back to
/// editor), the frame time, chunks and memory at the bottom left, the keys at the bottom right, and the "… is
/// driving" card while someone else plays.
pub fn layer(ui: &mut egui::Ui, w: &mut World) {
    let keys = ui.input(|i| (i.key_pressed(egui::Key::Escape), i.key_pressed(egui::Key::F8), i.key_pressed(egui::Key::F9), i.key_pressed(egui::Key::F10), i.key_pressed(egui::Key::F11), i.stable_dt));
    let (mut esc, mut f8, mut f9, mut f10, mut f11, dt) = keys;
    // The debug overlay (F3) takes F8 for its bug report and covers the bars while it's shown.
    let debug = w.resource::<crate::debug_overlay::DebugOverlay>().is_some_and(|d| d.shown);
    f8 &= !debug;
    let fps = w.resource::<crate::profile::Profile>().map(|p| p.fps()).unwrap_or(0.0);
    let seed = w.query::<crate::generated::GeneratedLevel>().map(|(_, g)| g.seed).next();
    let chunks = w.query::<crate::generated::GeneratedLevel>().map(|(_, g)| (2 * g.reach.max(0) + 1).pow(2)).next();
    let driving = w.resource::<Driving>().cloned();
    let Some(p) = w.resource::<Playtest>().cloned() else { return };
    if debug {
        apply_keys(w, esc, f8, f9, f10, f11, dt);
        return;
    }
    let bar = egui::Color32::from_rgba_unmultiplied(0x3A, 0x37, 0x34, 235);
    let inner = egui::Color32::from_rgba_unmultiplied(0x4A, 0x46, 0x42, 255);
    let text = egui::Color32::from_rgb(0xEC, 0xE6, 0xDE);
    let dim = egui::Color32::from_rgb(0xA8, 0xA0, 0x96);
    let ember = egui::Color32::from_rgb(0xE8, 0x74, 0x3B);
    let screen = ui.ctx().content_rect();
    let mono = |s: f32| egui::FontId::monospace(s);
    let keycap = |ui: &mut egui::Ui, k: &str, on: bool| -> egui::Response {
        let g = ui.painter().layout_no_wrap(k.to_string(), mono(11.5), if on { egui::Color32::from_rgb(0x1A, 0x0F, 0x08) } else { text });
        let (r, resp) = ui.allocate_exact_size(g.size() + egui::vec2(14.0, 10.0), egui::Sense::click());
        ui.painter().rect_filled(r, egui::CornerRadius::same(6), if on { ember } else { inner });
        ui.painter().galley(r.min + egui::vec2(7.0, 5.0), g, text);
        resp
    };
    // The top bar, in the middle.
    egui::Area::new(egui::Id::unique("playtest top")).anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 16.0)).order(egui::Order::Foreground).show(ui.ctx(), |ui| {
        egui::Frame::new().fill(bar).corner_radius(26.0).inner_margin(egui::Margin { left: 16, right: 6, top: 6, bottom: 6 }).show(ui, |ui| {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                ui.painter().circle_filled(r.center(), 3.5, ember);
                ui.label(egui::RichText::new(format!("Testing · {}", p.level)).color(text).size(13.5));
                if let Some(seed) = seed {
                    ui.label(egui::RichText::new(format!("seed {seed}")).font(mono(11.5)).color(dim));
                }
                ui.label(egui::RichText::new(format!("{fps:.0} fps")).font(mono(11.5)).color(dim));
                if p.paused {
                    ui.label(egui::RichText::new("Paused").color(ember).strong());
                }
                if p.free_camera.is_some() {
                    ui.label(egui::RichText::new("Free camera").color(ember).strong());
                }
                egui::Frame::new().fill(inner).corner_radius(20.0).inner_margin(egui::Margin { left: 12, right: 6, top: 4, bottom: 4 }).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let back = ui.add(egui::Label::new(egui::RichText::new("Back to editor").color(text).size(13.5)).sense(egui::Sense::click()));
                        let k = keycap(ui, "Esc", false);
                        if back.clicked() || k.clicked() {
                            esc = true;
                        }
                    });
                });
            });
        });
    });
    // Frame time, chunks, memory: bottom left.
    egui::Area::new(egui::Id::unique("playtest stats")).anchor(egui::Align2::LEFT_BOTTOM, egui::vec2(18.0, -16.0)).order(egui::Order::Foreground).show(ui.ctx(), |ui| {
        ui.horizontal(|ui| {
            let mut chips = vec![format!("{:.1} ms", if fps > 0.0 { 1000.0 / fps } else { 0.0 })];
            if let Some(n) = chunks {
                chips.push(format!("{n} chunks"));
            }
            if let Some(mb) = memory_mb() {
                chips.push(format!("game {mb:.0} MB"));
            }
            for c in chips {
                egui::Frame::new().fill(bar).corner_radius(12.0).inner_margin(egui::Margin::symmetric(10, 5)).show(ui, |ui| {
                    ui.label(egui::RichText::new(c).font(mono(11.5)).color(text));
                });
            }
        });
    });
    // The keys: bottom right (each can be clicked too).
    egui::Area::new(egui::Id::unique("playtest keys")).anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-18.0, -14.0)).order(egui::Order::Foreground).show(ui.ctx(), |ui| {
        egui::Frame::new().fill(bar).corner_radius(20.0).inner_margin(egui::Margin::symmetric(12, 7)).show(ui, |ui| {
            ui.horizontal(|ui| {
                for (k, what, hit) in [("F8", if p.paused { "Carry on" } else { "Pause" }, &mut f8), ("F9", "Screenshot", &mut f9), ("F10", if p.free_camera.is_some() { "Game camera" } else { "Free camera" }, &mut f10), ("F11", "Windowed", &mut f11)] {
                    let a = keycap(ui, k, false);
                    let b = ui.add(egui::Label::new(egui::RichText::new(what).color(dim).size(13.0)).sense(egui::Sense::click()));
                    if a.clicked() || b.clicked() {
                        *hit = true;
                    }
                    ui.add_space(6.0);
                }
            });
            if let Some((said, _)) = &p.said {
                ui.label(egui::RichText::new(said).color(dim).small());
            }
        });
    });
    // Someone else driving.
    let mut take = false;
    if let Some(d) = &driving {
        egui::Area::new(egui::Id::unique("playtest driving")).anchor(egui::Align2::RIGHT_TOP, egui::vec2(-178.0, 76.0)).order(egui::Order::Foreground).show(ui.ctx(), |ui| {
            egui::Frame::new().fill(bar).corner_radius(12.0).inner_margin(egui::Margin::same(14)).show(ui, |ui| {
                ui.set_width(262.0);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(format!("{} is driving", d.who)).color(text).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(egui::RichText::new("live").small().color(egui::Color32::from_rgb(0xA6, 0xDD, 0x97))));
                });
                if !d.doing.is_empty() {
                    ui.label(egui::RichText::new(&d.doing).color(dim).size(12.5));
                }
                ui.add_space(6.0);
                let held = |k: &str| d.held.iter().any(|h| h.eq_ignore_ascii_case(k));
                for row in [&["W"][..], &["A", "S", "D"][..], &["Shift", "Space", "F"][..]] {
                    ui.horizontal(|ui| {
                        let widths: f32 = row.iter().map(|k| k.len() as f32 * 7.0 + 18.0).sum::<f32>() + 6.0 * (row.len() as f32 - 1.0);
                        ui.add_space(((ui.available_width() - widths) / 2.0).max(0.0));
                        for k in row {
                            keycap(ui, k, held(k));
                        }
                    });
                }
                ui.add_space(6.0);
                let b = egui::Button::new(egui::RichText::new("Take back control").color(text)).fill(inner).corner_radius(8.0).min_size(egui::vec2(ui.available_width(), 32.0));
                if ui.add(b).clicked() {
                    take = true;
                }
            });
        });
    }
    if take {
        take_back(w);
    }
    apply_keys(w, esc, f8, f9, f10, f11, dt);
}

/// What the keys (or their buttons) asked for.
fn apply_keys(w: &mut World, esc: bool, f8: bool, f9: bool, f10: bool, f11: bool, dt: f32) {
    if f10 {
        toggle_free_camera(w);
    }
    let Some(p) = w.resource_mut::<Playtest>() else { return };
    p.quit |= esc;
    p.screenshot |= f9;
    p.toggle_window |= f11;
    if f8 {
        p.paused = !p.paused;
    }
    if let Some((_, left)) = &mut p.said {
        *left -= dt;
        if *left <= 0.0 {
            p.said = None;
        }
    }
}

/// Saves a screenshot (RGBA rows, top first) as a PNG in the shots folder; says where.
pub fn save_shot(folder: &std::path::Path, width: u32, height: u32, rgba: Vec<u8>) -> Result<PathBuf, String> {
    std::fs::create_dir_all(folder).map_err(|e| format!("can't make {}: {e}", folder.display()))?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let path = folder.join(format!("shot-{stamp}.png"));
    let img = image::RgbaImage::from_raw(width, height, rgba).ok_or("the picture came back the wrong size")?;
    img.save(&path).map_err(|e| format!("can't save {}: {e}", path.display()))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_playtest_knows_its_level_and_where_shots_go() {
        let dir = std::env::temp_dir().join(format!("hearth-playtest-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Levels")).unwrap();
        std::fs::write(dir.join("project.json"), "{}").unwrap();
        let p = Playtest::new(&dir.join("Levels/.playtest-level.json"));
        assert_eq!((p.level.as_str(), p.shots.clone()), ("level", dir.join("user/shots")));
        assert_eq!(Playtest::new(&dir.join("Levels/pools.json")).level, "pools");
        let shot = save_shot(&p.shots, 2, 2, vec![255; 16]).unwrap();
        assert!(shot.is_file());
        assert!(save_shot(&p.shots, 3, 3, vec![0; 4]).is_err(), "the wrong size is said, not saved");
        // The free camera: on where the game's camera was, then off again.
        let mut w = World::new();
        w.insert_resource(p);
        let cam = w.spawn_named("Camera", Transform::at(Vec3::new(1.0, 2.0, 3.0)));
        w.insert(cam, View::default());
        w.update_transforms();
        toggle_free_camera(&mut w);
        let free = w.resource::<Playtest>().unwrap().free_camera.expect("on");
        assert!(w.has::<Fly>(free) && w.get::<Transform>(free).unwrap().translation == Vec3::new(1.0, 2.0, 3.0));
        toggle_free_camera(&mut w);
        assert!(!w.is_alive(free) && w.resource::<Playtest>().unwrap().free_camera.is_none());
        // Someone driving: the keys they hold, then control taken back (every key let go).
        w.insert_resource(crate::console::Console::default());
        w.insert_resource(crate::Input::new());
        register(&mut w);
        assert!(crate::console::run(&mut w, "press w").contains("nobody is driving"));
        crate::console::run(&mut w, "drive Claude Walking to the flickering light");
        crate::console::run(&mut w, "press w");
        let d = w.resource::<Driving>().cloned().unwrap();
        assert_eq!((d.who.as_str(), d.doing.as_str(), d.held.clone()), ("Claude", "Walking to the flickering light", vec!["W".to_string()]));
        let w_key = crate::input::key_named("w").unwrap();
        assert!(w.resource::<crate::Input>().unwrap().is_held(crate::Control::Key(w_key)));
        take_back(&mut w);
        assert!(w.resource::<Driving>().is_none() && !w.resource::<crate::Input>().unwrap().is_held(crate::Control::Key(w_key)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
