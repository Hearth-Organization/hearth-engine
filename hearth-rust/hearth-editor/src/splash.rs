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
    let back = egui::Color32::from_rgb(0x12, 0x0E, 0x0B);
    let ember = egui::Color32::from_rgb(0xF0, 0x8C, 0x3C);
    let text = egui::Color32::from_rgb(0xEC, 0xE6, 0xDE);
    let dim = egui::Color32::from_gray(140);
    egui::Frame::new().fill(back).show(ui, |ui| {
        ui.set_min_size(ui.available_size());
        let full = ui.max_rect();
        let p = ui.painter();
        // The flame.
        let c = full.center() - egui::vec2(0.0, 90.0);
        let pts = |k: f32| vec![c + egui::vec2(0.0, -34.0) * k, c + egui::vec2(20.0, 0.0) * k, c + egui::vec2(18.0, 20.0) * k, c + egui::vec2(0.0, 34.0) * k, c + egui::vec2(-18.0, 20.0) * k, c + egui::vec2(-20.0, 0.0) * k];
        p.add(egui::Shape::convex_polygon(pts(1.0), ember, egui::Stroke::NONE));
        p.add(egui::Shape::convex_polygon(pts(0.5).into_iter().map(|q| q + egui::vec2(0.0, 13.0)).collect(), egui::Color32::from_rgb(0xFF, 0xD0, 0x80), egui::Stroke::NONE));
        p.text(full.center() - egui::vec2(0.0, 20.0), egui::Align2::CENTER_CENTER, "Hearth Engine", egui::FontId::proportional(34.0), text);
        p.text(full.center() + egui::vec2(0.0, 14.0), egui::Align2::CENTER_CENTER, env!("CARGO_PKG_VERSION"), egui::FontId::proportional(13.0), dim);
        // What it's doing, and how far along.
        let bar = egui::Rect::from_center_size(full.center() + egui::vec2(0.0, 60.0), egui::vec2(320.0, 6.0));
        p.rect_filled(bar, 3.0, egui::Color32::from_gray(40));
        let mut fill = bar;
        fill.set_width(bar.width() * s.percent() as f32 / 100.0);
        p.rect_filled(fill, 3.0, ember);
        p.text(bar.left_top() - egui::vec2(0.0, 8.0), egui::Align2::LEFT_BOTTOM, s.step(), egui::FontId::proportional(13.0), text);
        p.text(bar.right_top() - egui::vec2(0.0, 8.0), egui::Align2::RIGHT_BOTTOM, format!("{}%", s.percent()), egui::FontId::proportional(13.0), dim);
        if !s.project.is_empty() {
            p.text(bar.center_bottom() + egui::vec2(0.0, 22.0), egui::Align2::CENTER_TOP, format!("Opening {}", s.project), egui::FontId::proportional(13.0), dim);
        }
        p.text(full.center_bottom() - egui::vec2(0.0, 24.0), egui::Align2::CENTER_BOTTOM, "All in Rust (Apache 2.0 or MIT)", egui::FontId::proportional(11.0), dim);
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
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| show(ui, &Startup::new("Pools")));
        out.textures_delta.clear();
    }
}
