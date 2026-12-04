//! The startup splash (HearthSplash): the flame, Hearth Engine and its version, what it's doing now and how far
//! along, and which project it's opening, drawn between each real step of starting (the graphics card, the settings
//! and last crash, the level), so it moves as the editor gets ready.

/// The editor's start, a step at a time.
#[derive(Clone, Debug)]
pub struct Startup {
    /// What each step does, in order (shown while it's being done).
    pub steps: Vec<&'static str>,
    /// How many are done.
    pub done: usize,
    /// What's being opened ("Opening the Pools"), or empty.
    pub project: String,
}

impl Startup {
    pub fn new(project: &str) -> Startup {
        Startup { steps: vec!["Starting the graphics card", "Reading the settings", "Opening the level", "Ready"], done: 1, project: project.to_string() }
    }

    /// How far along, 0 to 100.
    pub fn percent(&self) -> u32 {
        ((self.done.min(self.steps.len()) * 100) / self.steps.len().max(1)) as u32
    }

    /// What it's doing now.
    pub fn step(&self) -> &'static str {
        self.steps.get(self.done).or(self.steps.last()).copied().unwrap_or("")
    }

    pub fn finished(&self) -> bool {
        self.done + 1 >= self.steps.len()
    }
}

/// The project a level is in (its folder's project.json name, else the folder's name), for "Opening …".
pub fn project_of(level: Option<&std::path::Path>) -> String {
    let Some(level) = level else { return String::new() };
    match level.ancestors().find(|a| a.join("project.json").is_file()) {
        Some(p) => hearth_project::project_name(p),
        None => level.parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
    }
}

/// Draws the splash, filling the window.
pub fn show(ui: &mut egui::Ui, s: &Startup) {
    use crate::look;
    egui::Frame::new().fill(look::BACK).show(ui, |ui| {
        ui.set_min_size(ui.available_size());
        let full = ui.max_rect();
        let p = ui.painter();
        let c = full.center();
        // The ember's light behind the flame (as approved).
        look::glow(p, c - egui::vec2(0.0, 120.0), 560.0, egui::Color32::from_rgba_unmultiplied(0xE8, 0x74, 0x3B, 34));
        look::glow(p, c - egui::vec2(0.0, 190.0), 150.0, egui::Color32::from_rgba_unmultiplied(0xE8, 0x74, 0x3B, 60));
        // The flame tile, the name and the version.
        look::flame_at(p, egui::Rect::from_center_size(c - egui::vec2(0.0, 190.0), egui::vec2(112.0, 112.0)));
        p.text(c - egui::vec2(0.0, 78.0), egui::Align2::CENTER_CENTER, "Hearth Engine", egui::FontId::new(46.0, egui::FontFamily::Name("Geist Medium".into())), look::TEXT);
        p.text(c - egui::vec2(0.0, 34.0), egui::Align2::CENTER_CENTER, env!("CARGO_PKG_VERSION"), egui::FontId::proportional(14.0), look::DIM);
        // How far along, and what it's doing.
        let bar = egui::Rect::from_center_size(c + egui::vec2(0.0, 27.0), egui::vec2(420.0, 5.0));
        p.rect_filled(bar, 3.0, egui::Color32::from_rgb(0x2A, 0x25, 0x21));
        let mut fill = bar;
        fill.set_width(bar.width() * s.percent() as f32 / 100.0);
        p.rect_filled(fill, 3.0, look::EMBER);
        p.text(bar.left_bottom() + egui::vec2(0.0, 12.0), egui::Align2::LEFT_TOP, s.step(), egui::FontId::proportional(13.0), look::SOFT);
        p.text(bar.right_bottom() + egui::vec2(0.0, 12.0), egui::Align2::RIGHT_TOP, format!("{}%", s.percent()), egui::FontId::monospace(12.5), look::DIM);
        // Bottom left: which project; bottom right: what it's built on.
        let y = full.bottom() - 32.0;
        let words = if s.project.is_empty() { "Starting the editor".to_string() } else { format!("Opening {}", s.project) };
        p.circle_filled(egui::pos2(full.left() + 36.0, y), 4.0, look::GOOD);
        p.text(egui::pos2(full.left() + 50.0, y), egui::Align2::LEFT_CENTER, words, egui::FontId::proportional(13.0), look::SOFT);
        p.text(egui::pos2(full.right() - 32.0, y), egui::Align2::RIGHT_CENTER, "All in Rust (Apache 2.0 or MIT)", egui::FontId::proportional(12.0), look::FAINT);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_splash_moves_with_each_real_step() {
        let mut s = Startup::new("Pools");
        assert_eq!((s.step(), s.percent()), ("Reading the settings", 25), "the graphics card is up before anything can be drawn");
        s.done += 1;
        assert_eq!((s.step(), s.percent(), s.finished()), ("Opening the level", 50, false));
        s.done += 1;
        assert_eq!((s.step(), s.percent(), s.finished()), ("Ready", 75, true));
        s.done = 9;
        assert_eq!((s.step(), s.percent()), ("Ready", 100));
        assert_eq!(project_of(None), "");
        assert_eq!(project_of(Some(std::path::Path::new("/nowhere/Pools/level.json"))), "Pools");
        // Drawn without trouble.
        let ctx = egui::Context::default();
        crate::look::apply(&ctx);
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| show(ui, &Startup::new("Pools")));
        out.textures_delta.clear();
    }
}
