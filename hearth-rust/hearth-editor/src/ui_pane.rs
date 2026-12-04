//! The Game UI editor (HearthUiEditor, LyShine's UI Editor): makes and changes a UI canvas file (a HUD, a menu):
//! its parts in a list (add, rename, reorder, remove), each one's kind, place (anchor, offset, size, pivot) and
//! colour, and a preview of the screen with the game's sample values filled in. Saved as `.uicanvas.json` in the
//! project, which the game shows with `ShownCanvases`.

use std::path::PathBuf;

use hearth_game::canvas::{draw, Canvas, CanvasValues, Element, Kind};

use crate::Editor;

pub struct UiPane {
    pub file: String,
    pub canvas: Canvas,
    pub picked: Option<usize>,
    /// Sample values for the preview ("health 72").
    pub samples: String,
    pub saved: bool,
}

impl Default for UiPane {
    fn default() -> UiPane {
        UiPane { file: "ui/hud.uicanvas.json".into(), canvas: Canvas::default(), picked: None, samples: "health 72, ammo 12".into(), saved: true }
    }
}

/// Sample values from "name number, name number".
pub fn samples(text: &str) -> CanvasValues {
    let mut v = CanvasValues::default();
    for part in text.split(',') {
        let mut words = part.split_whitespace();
        if let (Some(name), Some(n)) = (words.next(), words.next().and_then(|n| n.parse::<f32>().ok())) {
            v.0.insert(name.to_string(), n);
        }
    }
    v
}

fn kind_name(k: &Kind) -> &'static str {
    match k {
        Kind::Panel => "Panel",
        Kind::Text { .. } => "Text",
        Kind::Bar { .. } => "Bar",
        Kind::Button { .. } => "Button",
        Kind::Picture { .. } => "Picture",
    }
}

impl Editor {
    fn ui_path(&self, file: &str) -> PathBuf {
        if std::path::Path::new(file).is_absolute() {
            PathBuf::from(file)
        } else {
            self.folder.join(file)
        }
    }

    pub(crate) fn ui_box(&mut self, ui: &mut egui::Ui) {
        let Some(mut pane) = self.ui_editor.take() else { return };
        let mut open = true;
        egui::Window::new("Game UI").open(&mut open).default_size([820.0, 560.0]).fade_in(false).show(ui.ctx(), |ui| {
            ui.horizontal(|ui| {
                ui.label("Canvas file");
                ui.add(egui::TextEdit::singleline(&mut pane.file).desired_width(260.0));
                if ui.button("Open").clicked() {
                    match Canvas::load(&self.ui_path(&pane.file)) {
                        Ok(c) => {
                            pane.canvas = c;
                            pane.picked = None;
                            pane.saved = true;
                        }
                        Err(e) => self.notes.push(e),
                    }
                }
                if ui.add_enabled(!pane.saved, egui::Button::new("Save")).clicked() {
                    let path = self.ui_path(&pane.file);
                    if let Some(dir) = path.parent() {
                        let _ = std::fs::create_dir_all(dir);
                    }
                    match pane.canvas.save(&path) {
                        Ok(()) => {
                            pane.saved = true;
                            self.notes.push(format!("saved {}", path.display()));
                        }
                        Err(e) => self.notes.push(e),
                    }
                }
                if !pane.saved {
                    ui.weak("changed, not saved");
                }
            });
            ui.separator();
            ui.columns(2, |cols| {
                // The parts, and the picked one's settings.
                let ui = &mut cols[0];
                ui.horizontal(|ui| {
                    for (label, kind) in [
                        ("Panel", Kind::Panel),
                        ("Text", Kind::Text { text: "Text".into(), size: 18.0 }),
                        ("Bar", Kind::Bar { value: "health".into(), max: 100.0 }),
                        ("Button", Kind::Button { text: "Button".into(), event: "pressed".into() }),
                        ("Picture", Kind::Picture { file: String::new() }),
                    ] {
                        if ui.button(format!("Add {label}")).clicked() {
                            let n = pane.canvas.elements.len() + 1;
                            pane.canvas.elements.push(Element { name: format!("{label} {n}"), kind, anchor: [0.5, 0.5], pivot: [0.5, 0.5], size: [160.0, 32.0], ..Element::default() });
                            pane.picked = Some(pane.canvas.elements.len() - 1);
                            pane.saved = false;
                        }
                    }
                });
                let mut action: Option<(usize, i32)> = None;
                egui::ScrollArea::vertical().id_salt("ui parts").max_height(150.0).show(ui, |ui| {
                    for (i, el) in pane.canvas.elements.iter().enumerate() {
                        ui.horizontal(|ui| {
                            if ui.selectable_label(pane.picked == Some(i), format!("{} ({})", el.name, kind_name(&el.kind))).clicked() {
                                pane.picked = Some(i);
                            }
                            if ui.small_button("↑").on_hover_text("Draw earlier (under)").clicked() {
                                action = Some((i, -1));
                            }
                            if ui.small_button("↓").on_hover_text("Draw later (on top)").clicked() {
                                action = Some((i, 1));
                            }
                            if ui.small_button("✕").on_hover_text("Remove").clicked() {
                                action = Some((i, 0));
                            }
                        });
                    }
                });
                if let Some((i, how)) = action {
                    let n = pane.canvas.elements.len();
                    match how {
                        0 => {
                            pane.canvas.elements.remove(i);
                            pane.picked = None;
                        }
                        d => {
                            let j = (i as i32 + d).clamp(0, n as i32 - 1) as usize;
                            pane.canvas.elements.swap(i, j);
                            pane.picked = Some(j);
                        }
                    }
                    pane.saved = false;
                }
                ui.separator();
                if let Some(el) = pane.picked.and_then(|i| pane.canvas.elements.get_mut(i)) {
                    let mut changed = false;
                    changed |= ui.add(egui::TextEdit::singleline(&mut el.name).hint_text("name")).changed();
                    changed |= ui.checkbox(&mut el.visible, "Shown").changed();
                    match &mut el.kind {
                        Kind::Panel => {}
                        Kind::Text { text, size } => {
                            changed |= ui.add(egui::TextEdit::singleline(text).hint_text("words, {value}")).changed();
                            changed |= ui.add(egui::Slider::new(size, 6.0..=96.0).text("Size")).changed();
                        }
                        Kind::Bar { value, max } => {
                            changed |= ui.add(egui::TextEdit::singleline(value).hint_text("the value it shows")).changed();
                            changed |= ui.add(egui::DragValue::new(max).range(0.001..=100000.0).prefix("Full at ")).changed();
                        }
                        Kind::Button { text, event } => {
                            changed |= ui.add(egui::TextEdit::singleline(text).hint_text("words")).changed();
                            changed |= ui.add(egui::TextEdit::singleline(event).hint_text("what the game hears")).changed();
                        }
                        Kind::Picture { file } => {
                            changed |= ui.add(egui::TextEdit::singleline(file).hint_text("a picture beside the canvas: ui/crosshair.png")).changed();
                        }
                    }
                    let mut pair = |ui: &mut egui::Ui, label: &str, v: &mut [f32; 2], speed: f64| {
                        ui.horizontal(|ui| {
                            ui.label(label);
                            changed |= ui.add(egui::DragValue::new(&mut v[0]).speed(speed)).changed();
                            changed |= ui.add(egui::DragValue::new(&mut v[1]).speed(speed)).changed();
                        });
                    };
                    pair(ui, "Hangs from (0 to 1)", &mut el.anchor, 0.01);
                    pair(ui, "Offset", &mut el.offset, 1.0);
                    pair(ui, "Size", &mut el.size, 1.0);
                    pair(ui, "Its point at the anchor", &mut el.pivot, 0.01);
                    ui.horizontal(|ui| {
                        ui.label("Colour");
                        changed |= ui.color_edit_button_rgba_unmultiplied(&mut el.color).changed();
                    });
                    if changed {
                        pane.saved = false;
                    }
                } else {
                    ui.weak("Pick a part to change it, or add one.");
                }
                // The preview, a 16:9 screen.
                let ui = &mut cols[1];
                ui.horizontal(|ui| {
                    ui.label("Sample values");
                    ui.add(egui::TextEdit::singleline(&mut pane.samples).desired_width(200.0));
                });
                let width = ui.available_width();
                let (rect, screen) = ui.allocate_exact_size(egui::vec2(width, width * 9.0 / 16.0), egui::Sense::click_and_drag());
                ui.painter().rect_filled(rect, 4.0, egui::Color32::from_rgb(0x20, 0x24, 0x2A));
                let values = samples(&pane.samples);
                // Pictures are found from the canvas file's folder (the level's for one not saved yet).
                if pane.canvas.folder.as_os_str().is_empty() {
                    pane.canvas.folder = self.ui_path(&pane.file).parent().map(std::path::Path::to_path_buf).unwrap_or_else(|| self.folder.clone());
                }
                let mut preview = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                preview.set_clip_rect(rect);
                let _ = draw(&mut preview, &pane.canvas, &values);
                // Click a part on the screen to pick it; drag it to move it; drag its corner to size it.
                let size = [rect.width(), rect.height()];
                let under = |p: egui::Pos2| pane.canvas.elements.iter().enumerate().rev().find(|(_, e)| {
                    let [x, y, w, h] = e.rect(size);
                    e.visible && egui::Rect::from_min_size(rect.min + egui::vec2(x, y), egui::vec2(w, h)).contains(p)
                }).map(|(i, _)| i);
                if screen.clicked() || screen.drag_started() {
                    if let Some(p) = screen.interact_pointer_pos() {
                        pane.picked = under(p);
                    }
                }
                if let Some(i) = pane.picked.filter(|&i| i < pane.canvas.elements.len()) {
                    let [x, y, w, h] = pane.canvas.elements[i].rect(size);
                    let r = egui::Rect::from_min_size(rect.min + egui::vec2(x, y), egui::vec2(w, h));
                    ui.painter().rect_stroke(r, 2.0, egui::Stroke::new(1.5, egui::Color32::from_rgb(0xFF, 0xB4, 0x5A)), egui::StrokeKind::Outside);
                    let corner = ui.interact(egui::Rect::from_center_size(r.right_bottom(), egui::vec2(14.0, 14.0)), ui.scope_id().with(("ui part corner", i)), egui::Sense::drag());
                    ui.painter().rect_filled(egui::Rect::from_center_size(r.right_bottom(), egui::vec2(8.0, 8.0)), 1.0, egui::Color32::from_rgb(0xFF, 0xB4, 0x5A));
                    let e = &mut pane.canvas.elements[i];
                    if corner.dragged() {
                        let d = corner.drag_delta();
                        e.size = [(e.size[0] + d.x).max(4.0), (e.size[1] + d.y).max(4.0)];
                        pane.saved = false;
                    } else if screen.dragged() {
                        let d = screen.drag_delta();
                        e.offset = [(e.offset[0] + d.x).round(), (e.offset[1] + d.y).round()];
                        pane.saved = false;
                    }
                    if corner.drag_stopped() {
                        e.size = [e.size[0].round(), e.size[1].round()];
                    }
                }
            });
        });
        if open {
            self.ui_editor = Some(pane);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn sample_values_are_read_from_words() {
        let v = super::samples("health 72, ammo 12.5, broken, , name x");
        assert_eq!(v.0.get("health"), Some(&72.0));
        assert_eq!(v.0.get("ammo"), Some(&12.5));
        assert_eq!(v.0.len(), 2);
    }
}
