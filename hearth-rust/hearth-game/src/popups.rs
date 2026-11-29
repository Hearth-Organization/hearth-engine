//! Message popups: a box with a title, a message and buttons ("Save before quitting?"). The game asks; the answer
//! comes back by the popup's id. A world resource, drawn by an interface layer that Game::new adds.

use hearth_world::World;

#[derive(Clone, Debug, PartialEq)]
pub struct Popup {
    pub id: String,
    pub title: String,
    pub text: String,
    pub buttons: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Popups {
    waiting: Vec<Popup>,
    answers: Vec<(String, String)>,
}

impl Popups {
    /// Shows a popup (after any already showing).
    pub fn ask(&mut self, id: &str, title: &str, text: &str, buttons: &[&str]) {
        self.waiting.push(Popup { id: id.into(), title: title.into(), text: text.into(), buttons: buttons.iter().map(|b| b.to_string()).collect() });
    }

    /// The button pressed on popup `id`, once (taken).
    pub fn answer(&mut self, id: &str) -> Option<String> {
        let k = self.answers.iter().position(|(i, _)| i == id)?;
        Some(self.answers.remove(k).1)
    }

    pub fn showing(&self) -> Option<&Popup> {
        self.waiting.first()
    }

    /// Presses a button on the popup showing (what clicking does; also for tests).
    pub fn press(&mut self, button: &str) {
        if self.waiting.is_empty() {
            return;
        }
        let p = self.waiting.remove(0);
        self.answers.push((p.id, button.to_string()));
    }
}

/// The interface layer.
pub fn layer(ui: &mut egui::Ui, w: &mut World) {
    let Some(p) = w.resource::<Popups>().and_then(|p| p.showing().cloned()) else { return };
    let mut pressed = None;
    egui::Modal::new(egui::Id::unique(("popup", p.id.as_str()))).show(ui.ctx(), |ui| {
        ui.set_min_width(320.0);
        ui.heading(&p.title);
        ui.add_space(6.0);
        ui.label(&p.text);
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            for b in &p.buttons {
                if ui.button(b).clicked() {
                    pressed = Some(b.clone());
                }
            }
        });
    });
    if let (Some(b), Some(ps)) = (pressed, w.resource_mut::<Popups>()) {
        ps.press(&b);
    }
}
