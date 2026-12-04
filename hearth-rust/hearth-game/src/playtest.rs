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

/// The overlay (a ui layer): reads its keys and draws the bars.
pub fn layer(ui: &mut egui::Ui, w: &mut World) {
    let keys = ui.input(|i| (i.key_pressed(egui::Key::Escape), i.key_pressed(egui::Key::F8), i.key_pressed(egui::Key::F9), i.key_pressed(egui::Key::F10), i.key_pressed(egui::Key::F11), i.stable_dt));
    let (esc, f8, f9, f10, f11, dt) = keys;
    // The debug overlay (F3) takes F8 for its bug report and covers the bars while it's shown.
    let debug = w.resource::<crate::debug_overlay::DebugOverlay>().is_some_and(|d| d.shown);
    let f8 = f8 && !debug;
    if f10 {
        toggle_free_camera(w);
    }
    let fps = w.resource::<crate::profile::Profile>().map(|p| p.fps()).unwrap_or(0.0);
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
    let p = p.clone();
    if debug {
        return;
    }
    let bar = egui::Color32::from_rgba_unmultiplied(16, 12, 10, 215);
    let text = egui::Color32::from_rgb(0xEC, 0xE6, 0xDE);
    let ember = egui::Color32::from_rgb(0xF0, 0x8C, 0x3C);
    let screen = ui.ctx().content_rect();
    egui::Area::new(egui::Id::unique("playtest top")).fixed_pos(screen.left_top() + egui::vec2(16.0, 12.0)).order(egui::Order::Foreground).show(ui.ctx(), |ui| {
        egui::Frame::new().fill(bar).corner_radius(10.0).inner_margin(egui::Margin::symmetric(14, 8)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(format!("Testing · {}", p.level)).color(text).strong());
                ui.separator();
                ui.label(egui::RichText::new(format!("{fps:.0} fps")).color(text));
                ui.label(egui::RichText::new(format!("{:.1} ms", if fps > 0.0 { 1000.0 / fps } else { 0.0 })).color(egui::Color32::from_gray(170)));
                if let Some(mb) = memory_mb() {
                    ui.label(egui::RichText::new(format!("game {mb:.0} MB")).color(egui::Color32::from_gray(170)));
                }
                if p.paused {
                    ui.label(egui::RichText::new("Paused").color(ember).strong());
                }
                if p.free_camera.is_some() {
                    ui.label(egui::RichText::new("Free camera").color(ember).strong());
                }
                ui.separator();
                ui.label(egui::RichText::new("Back to editor").color(text));
                ui.label(egui::RichText::new("Esc").color(ember).monospace());
            });
        });
    });
    egui::Area::new(egui::Id::unique("playtest keys")).anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -14.0)).order(egui::Order::Foreground).show(ui.ctx(), |ui| {
        egui::Frame::new().fill(bar).corner_radius(10.0).inner_margin(egui::Margin::symmetric(14, 6)).show(ui, |ui| {
            ui.horizontal(|ui| {
                let key = |ui: &mut egui::Ui, k: &str, what: &str| {
                    ui.label(egui::RichText::new(k).color(ember).monospace());
                    ui.label(egui::RichText::new(what).color(text));
                    ui.add_space(8.0);
                };
                for (k, what) in [("W A S D", "move"), ("Shift", "run"), ("Space", "jump"), ("F", "use")] {
                    key(ui, k, what);
                }
                ui.separator();
                key(ui, "F8", if p.paused { "Carry on" } else { "Pause" });
                key(ui, "F9", "Screenshot");
                key(ui, "F10", if p.free_camera.is_some() { "Game camera" } else { "Free camera" });
                key(ui, "F11", "Windowed");
            });
            if let Some((said, _)) = &p.said {
                ui.label(egui::RichText::new(said).color(egui::Color32::from_gray(190)).small());
            }
        });
    });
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
        let _ = std::fs::remove_dir_all(&dir);
    }
}
