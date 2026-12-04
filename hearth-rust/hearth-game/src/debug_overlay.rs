//! The debug overlay (HearthDebugOverlay), as approved: F3 shows it over any game. Top left, frames a second (smooth,
//! uneven or slow) with the last frames drawn, and the frame, graphics card, memory, lights on screen and anything
//! the game adds; top right, the game's own values (a level's seed, the chunk, ...), its debug switches (each a
//! console setting) and Fly (noclip), and Save a bug report; along the bottom, the keys (F3 hide, F4 fly, F8 bug
//! report).
//!
//! A game adds to it through the `DebugOverlay` resource: `title`, `rows` (filled each frame), `stats` and
//! `switches` (a console setting each, so they work from the console and key binds too).

use std::path::PathBuf;

use hearth_world::{GlobalTransform, World};

use crate::view::Lamp;

/// A value in the overlay: a name, its value, and whether it's worth a look (shown in ember).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub name: String,
    pub value: String,
    pub notice: bool,
}

#[derive(Clone, Debug, Default)]
pub struct DebugOverlay {
    pub shown: bool,
    /// The right-hand card's heading (the level's name).
    pub title: String,
    /// The game's own values, top right (set each frame or when they change).
    pub rows: Vec<Row>,
    /// More numbers under the engine's own, top left ("Chunks loaded").
    pub stats: Vec<Row>,
    /// Debug switches: (what it's called, the console setting it turns on and off).
    pub switches: Vec<(String, String)>,
    /// Fly (noclip): the flying camera, while it's on (outside a playtest, which has its own).
    pub fly: Option<hearth_world::Entity>,
    /// Where bug reports go.
    pub reports: PathBuf,
    /// What happened last ("Saved bug-....txt"), for a few seconds.
    pub said: Option<(String, f32)>,
}

impl DebugOverlay {
    /// Sets one of the game's values (top right), adding it the first time.
    pub fn set(&mut self, name: &str, value: impl Into<String>, notice: bool) {
        let value = value.into();
        match self.rows.iter_mut().find(|r| r.name == name) {
            Some(r) => {
                r.value = value;
                r.notice = notice;
            }
            None => self.rows.push(Row { name: name.to_string(), value, notice }),
        }
    }

    /// Sets one of the numbers under the engine's own (top left).
    pub fn stat(&mut self, name: &str, value: impl Into<String>) {
        let value = value.into();
        match self.stats.iter_mut().find(|r| r.name == name) {
            Some(r) => r.value = value,
            None => self.stats.push(Row { name: name.to_string(), value, notice: false }),
        }
    }

    /// Adds a debug switch for a console setting (added to the console as off, when it isn't there yet).
    pub fn switch(w: &mut World, name: &str, setting: &str, help: &str) {
        if let Some(c) = w.resource_mut::<crate::console::Console>() {
            c.var(setting, crate::console::Value::Switch(false), help);
        }
        if let Some(d) = w.resource_mut::<DebugOverlay>() {
            if !d.switches.iter().any(|(_, s)| s == setting) {
                d.switches.push((name.to_string(), setting.to_string()));
            }
        }
    }
}

/// Where bug reports go by default: `$XDG_STATE_HOME/hearth-engine/bug-reports`.
pub fn default_reports() -> PathBuf {
    let state = std::env::var_os("XDG_STATE_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state"))).unwrap_or_else(|| PathBuf::from("."));
    state.join("hearth-engine").join("bug-reports")
}

/// "smooth" (steady and fast), "uneven" (fast but with hitches) or "slow".
pub fn feel(fps: f32, worst_ms: f32) -> &'static str {
    if fps < 45.0 {
        "slow"
    } else if worst_ms > 1000.0 / fps * 2.5 {
        "uneven"
    } else {
        "smooth"
    }
}

/// The graphics card's time for a frame (its parts' times; the drawing time when the card can't time them).
pub fn graphics_ms(parts: &[(String, f32)]) -> f32 {
    let gpu: f32 = parts.iter().filter(|(n, _)| n.starts_with("graphics card:")).map(|(_, ms)| ms).sum();
    if gpu > 0.0 {
        gpu
    } else {
        parts.iter().filter(|(n, _)| n == "drawing").map(|(_, ms)| ms).sum()
    }
}

/// Lamps whose middle is on screen.
pub fn lights_on_screen(w: &World, aspect: f32) -> usize {
    let Some(cam) = crate::cameras::final_camera(w) else { return 0 };
    w.query::<Lamp>().filter(|(e, _)| w.get::<GlobalTransform>(*e).is_some_and(|g| crate::debug::on_screen(&cam, aspect, g.0.w_axis.truncate()).is_some())).count()
}

/// The words of a bug report: what's being played, the overlay's values, how it runs, where the camera is and the
/// console's last lines.
pub fn report(w: &World) -> String {
    let d = w.resource::<DebugOverlay>().cloned().unwrap_or_default();
    let mut out = format!("Bug report · Hearth Engine {}\n\n", env!("CARGO_PKG_VERSION"));
    out += &format!("Level: {}\n", if d.title.is_empty() { "(not named)" } else { d.title.as_str() });
    for r in d.rows.iter().chain(d.stats.iter()) {
        out += &format!("{}: {}\n", r.name, r.value);
    }
    if let Some(p) = w.resource::<crate::profile::Profile>() {
        out += &format!("Frames a second: {:.0}\nFrame: {:.1} ms\nGraphics: {:.1} ms\n", p.fps(), p.frames.back().copied().unwrap_or(0.0), graphics_ms(&p.parts));
    }
    if let Some(mb) = crate::playtest::memory_mb() {
        out += &format!("Memory: {mb:.0} MB\n");
    }
    if let Some(c) = crate::cameras::final_camera(w) {
        out += &format!("Camera at {:.2}, {:.2}, {:.2} looking at {:.2}, {:.2}, {:.2}\n", c.eye.x, c.eye.y, c.eye.z, c.target.x, c.target.y, c.target.z);
    }
    let on: Vec<&str> = d.switches.iter().filter(|(_, s)| w.resource::<crate::console::Console>().is_some_and(|c| c.switch(s))).map(|(n, _)| n.as_str()).collect();
    out += &format!("Debug switches on: {}\n", if on.is_empty() { "none".to_string() } else { on.join(", ") });
    if let Some(c) = w.resource::<crate::console::Console>() {
        out += "\nThe console's last lines:\n";
        for l in c.history.iter().rev().take(40).rev() {
            out += &format!("{l}\n");
        }
    }
    out
}

/// Saves a bug report (and asks for a screenshot in a playtest). Gives where it went.
pub fn save_report(w: &mut World) -> Result<PathBuf, String> {
    let text = report(w);
    let folder = w.resource::<DebugOverlay>().map(|d| d.reports.clone()).filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(default_reports);
    std::fs::create_dir_all(&folder).map_err(|e| format!("couldn't make {} ({e})", folder.display()))?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let path = folder.join(format!("bug-{stamp}.txt"));
    hearth_save::write_atomic(&path, text.as_bytes())?;
    if let Some(p) = w.resource_mut::<crate::playtest::Playtest>() {
        p.screenshot = true;
    }
    Ok(path)
}

/// Fly (noclip): in a playtest, its free camera; otherwise the overlay's own flying camera.
pub fn toggle_fly(w: &mut World) {
    if w.resource::<crate::playtest::Playtest>().is_some() {
        crate::playtest::toggle_free_camera(w);
        return;
    }
    let had = w.resource::<DebugOverlay>().and_then(|d| d.fly);
    match had {
        Some(e) => {
            crate::playtest::end_flying(w, e);
            if let Some(d) = w.resource_mut::<DebugOverlay>() {
                d.fly = None;
            }
        }
        None => {
            let e = crate::playtest::start_flying(w);
            if let Some(d) = w.resource_mut::<DebugOverlay>() {
                d.fly = Some(e);
            }
        }
    }
}

pub fn flying(w: &World) -> bool {
    w.resource::<crate::playtest::Playtest>().map(|p| p.free_camera.is_some()).unwrap_or_else(|| w.resource::<DebugOverlay>().is_some_and(|d| d.fly.is_some()))
}

/// Moves the overlay's flying camera (a playtest moves its own).
pub fn fly_system(w: &mut World) {
    if w.resource::<DebugOverlay>().is_some_and(|d| d.fly.is_some()) && w.resource::<crate::playtest::Playtest>().is_none() {
        crate::view::Fly::system(w);
    }
}

/// The overlay (an interface layer Game::new adds).
pub fn layer(ui: &mut egui::Ui, w: &mut World) {
    let (f3, f4, f8, dt) = ui.input(|i| (i.key_pressed(egui::Key::F3), i.key_pressed(egui::Key::F4), i.key_pressed(egui::Key::F8), i.stable_dt));
    if w.resource::<DebugOverlay>().is_none() {
        w.insert_resource(DebugOverlay { reports: default_reports(), ..DebugOverlay::default() });
    }
    if f3 {
        if let Some(d) = w.resource_mut::<DebugOverlay>() {
            d.shown = !d.shown;
        }
    }
    if !w.resource::<DebugOverlay>().is_some_and(|d| d.shown) {
        return;
    }
    if f4 {
        toggle_fly(w);
    }
    let mut save = f8;
    if let Some(d) = w.resource_mut::<DebugOverlay>() {
        if let Some((_, left)) = &mut d.said {
            *left -= dt;
            if *left <= 0.0 {
                d.said = None;
            }
        }
    }
    let screen = ui.ctx().content_rect();
    let aspect = screen.width() / screen.height().max(1.0);
    let lights = lights_on_screen(w, aspect);
    let d = w.resource::<DebugOverlay>().cloned().unwrap_or_default();
    let (fps, frames, parts, worst) = w.resource::<crate::profile::Profile>().map(|p| (p.fps(), p.frames.iter().rev().take(120).rev().copied().collect::<Vec<f32>>(), p.parts.clone(), p.frames.iter().rev().take(60).copied().fold(0.0, f32::max))).unwrap_or_default();
    let flying = flying(w);
    let switches: Vec<(String, String, bool)> = d.switches.iter().map(|(n, s)| (n.clone(), s.clone(), w.resource::<crate::console::Console>().is_some_and(|c| c.switch(s)))).collect();

    let card = egui::Color32::from_rgba_unmultiplied(0x2A, 0x26, 0x22, 230);
    let text = egui::Color32::from_rgb(0xEC, 0xE6, 0xDE);
    let dim = egui::Color32::from_rgb(0xA8, 0xA0, 0x96);
    let ember = egui::Color32::from_rgb(0xE8, 0x74, 0x3B);
    let ember_text = egui::Color32::from_rgb(0xFF, 0xB0, 0x86);
    let good = egui::Color32::from_rgb(0xA6, 0xDD, 0x97);
    let frame = || egui::Frame::new().fill(card).stroke(egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(255, 255, 255, 18))).corner_radius(12.0).inner_margin(egui::Margin::same(16));
    let pair = |ui: &mut egui::Ui, a: &str, b: &str, c: egui::Color32| {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(a).color(dim));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(egui::RichText::new(b).color(c).monospace());
            });
        });
    };
    // Top left: how it runs.
    egui::Area::new(ui.scope_id().with("debug overlay runs")).fixed_pos(screen.left_top() + egui::vec2(20.0, 20.0)).order(egui::Order::Foreground).fade_in(false).show(ui.ctx(), |ui| {
        frame().show(ui, |ui| {
            ui.set_width(280.0);
            let how = feel(fps, worst);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(format!("{fps:.0}")).color(text).size(28.0).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(egui::RichText::new(format!("fps · {how}")).color(if how == "smooth" { good } else { ember_text }));
                });
            });
            // The last frames: a mark for each, taller when slower; the line is a frame at 60 a second.
            let (r, _) = ui.allocate_exact_size(egui::vec2(280.0, 44.0), egui::Sense::hover());
            let p = ui.painter();
            p.rect_filled(r, 6.0, egui::Color32::from_rgb(0x12, 0x10, 0x0E));
            let target = r.bottom() - 44.0 * (16.7 / 50.0);
            p.line_segment([egui::pos2(r.left(), target), egui::pos2(r.right(), target)], egui::Stroke::new(1.0, ember.gamma_multiply(0.8)));
            let step = r.width() / 120.0;
            for (k, ms) in frames.iter().enumerate() {
                let h = (ms / 50.0).clamp(0.02, 1.0) * r.height();
                let x = r.left() + k as f32 * step;
                let slow = *ms > 16.7 * 1.5;
                p.line_segment([egui::pos2(x, r.bottom()), egui::pos2(x, r.bottom() - h)], egui::Stroke::new(step.max(1.0) * 0.7, if slow { egui::Color32::from_rgb(0xF0, 0xC0, 0x6A) } else { egui::Color32::from_rgba_unmultiplied(0xEC, 0xE6, 0xDE, 40) }));
            }
            ui.add_space(6.0);
            pair(ui, "Frame", &format!("{:.1} ms", frames.last().copied().unwrap_or(0.0)), text);
            pair(ui, "Graphics", &format!("{:.1} ms", graphics_ms(&parts)), text);
            pair(ui, "Memory", &crate::playtest::memory_mb().map(|m| format!("{m:.0} MB")).unwrap_or_else(|| "can't tell here".into()), text);
            pair(ui, "Lights on screen", &lights.to_string(), text);
            for s in &d.stats {
                pair(ui, &s.name, &s.value, text);
            }
        });
    });
    // Top right: the game's values and switches.
    let mut flip: Option<String> = None;
    let mut fly = false;
    egui::Area::new(ui.scope_id().with("debug overlay game")).anchor(egui::Align2::RIGHT_TOP, egui::vec2(-20.0, 20.0)).order(egui::Order::Foreground).fade_in(false).show(ui.ctx(), |ui| {
        frame().show(ui, |ui| {
            ui.set_width(300.0);
            ui.label(egui::RichText::new(if d.title.is_empty() { "This game" } else { d.title.as_str() }).color(text).strong());
            for r in &d.rows {
                pair(ui, &r.name, &r.value, if r.notice { ember_text } else { text });
            }
            ui.separator();
            let toggle = |ui: &mut egui::Ui, name: &str, on: bool| -> bool {
                let mut clicked = false;
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(name).color(text));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (r, resp) = ui.allocate_exact_size(egui::vec2(32.0, 18.0), egui::Sense::click());
                        ui.painter().rect_filled(r, 9.0, if on { ember } else { egui::Color32::from_rgb(0x3A, 0x35, 0x30) });
                        let x = if on { r.right() - 9.0 } else { r.left() + 9.0 };
                        ui.painter().circle_filled(egui::pos2(x, r.center().y), 6.5, if on { egui::Color32::from_rgb(0x1A, 0x0F, 0x08) } else { dim });
                        clicked = resp.clicked();
                    });
                });
                clicked
            };
            for (name, setting, on) in &switches {
                if toggle(ui, name, *on) {
                    flip = Some(setting.clone());
                }
            }
            if toggle(ui, "Fly (noclip)", flying) {
                fly = true;
            }
            ui.add_space(6.0);
            let b = egui::Button::new(egui::RichText::new("Save a bug report for Claude").color(egui::Color32::from_rgb(0x1A, 0x0F, 0x08)).strong()).fill(ember).corner_radius(16.0).min_size(egui::vec2(300.0, 32.0));
            if ui.add(b).on_hover_text("Saves what's here, how it runs and the console's last lines to a file to give Claude").clicked() {
                save = true;
            }
            if let Some((said, _)) = &d.said {
                ui.label(egui::RichText::new(said).color(dim).small());
            }
        });
    });
    // The keys.
    egui::Area::new(ui.scope_id().with("debug overlay keys")).anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -20.0)).order(egui::Order::Foreground).fade_in(false).show(ui.ctx(), |ui| {
        egui::Frame::new().fill(card).corner_radius(16.0).inner_margin(egui::Margin::symmetric(16, 6)).show(ui, |ui| {
            ui.horizontal(|ui| {
                for (k, what) in [("F3", "Hide"), ("F4", if flying { "Stop flying" } else { "Fly" }), ("F8", "Bug report")] {
                    ui.label(egui::RichText::new(k).color(text).monospace().strong());
                    ui.label(egui::RichText::new(what).color(dim));
                    ui.add_space(6.0);
                }
            });
        });
    });
    if let Some(setting) = flip {
        if let Some(c) = w.resource_mut::<crate::console::Console>() {
            let on = c.switch(&setting);
            let _ = c.change(&setting, if on { "0" } else { "1" });
        }
    }
    if fly {
        toggle_fly(w);
    }
    if save {
        let said = match save_report(w) {
            Ok(p) => format!("Saved {}", p.display()),
            Err(e) => format!("Couldn't save the bug report: {e}"),
        };
        if let Some(d) = w.resource_mut::<DebugOverlay>() {
            d.said = Some((said, 6.0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_overlay_reads_how_it_runs_and_saves_a_report() {
        assert_eq!(feel(58.0, 20.0), "smooth");
        assert_eq!(feel(58.0, 60.0), "uneven");
        assert_eq!(feel(30.0, 34.0), "slow");
        assert_eq!(graphics_ms(&[("drawing".into(), 3.0), ("graphics card: sky".into(), 1.5), ("graphics card: lit".into(), 2.0)]), 3.5);
        assert_eq!(graphics_ms(&[("drawing".into(), 3.0)]), 3.0);

        let mut game = crate::Game::new("test");
        let dir = std::env::temp_dir().join(format!("hearth-bug-reports-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        game.world.insert_resource(DebugOverlay { reports: dir.clone(), title: "Level 0".into(), ..DebugOverlay::default() });
        DebugOverlay::switch(&mut game.world, "Show chunk borders", "debug_chunk_borders", "draw where chunks meet");
        if let Some(d) = game.world.resource_mut::<DebugOverlay>() {
            d.set("Seed", "1241888585", false);
            d.set("Steps heard", "0 of 19", true);
            d.stat("Chunks loaded", "9");
        }
        if let Some(c) = game.world.resource_mut::<crate::console::Console>() {
            c.change("debug_chunk_borders", "1").unwrap();
        }
        let path = save_report(&mut game.world).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        for want in ["Level: Level 0", "Seed: 1241888585", "Steps heard: 0 of 19", "Chunks loaded: 9", "Debug switches on: Show chunk borders"] {
            assert!(text.contains(want), "{want} in:\n{text}");
        }
        assert!(!flying(&game.world));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
