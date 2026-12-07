//! The Game UI editor (HearthUiEditor, LyShine's UI Editor), as approved: a canvas file (a HUD, a menu) with its
//! layers (groups with their parts in them), Add (text, image, bar, button, list, meter), the canvas on a screen
//! size picked at the top (1920 × 1080, Steam Deck, ROG Ally, vertical) with a grid, parts dragged and sized in 8
//! point steps, and the chosen part's anchor (where it sticks when the screen size changes), position, size, fill
//! colour, the game value it's bound to, pulse when low, and whether it shows on a controller. Preview in game, Save.
//! Saved as `.uicanvas.json` in the project, which the game shows with `ShownCanvases`.

use std::path::PathBuf;

use hearth_game::canvas::{draw_with, Canvas, CanvasTexts, CanvasValues, Element, Kind};

use crate::look;
use crate::Editor;

/// The screens the canvas is tried on: name, size in pixels, the game's interface scale there.
pub const SCREENS: [(&str, [f32; 2], f32); 4] = [("1920 × 1080", [1920.0, 1080.0], 1.0), ("Steam Deck", [1280.0, 800.0], 1.0), ("ROG Ally", [1920.0, 1080.0], 1.5), ("Vertical", [1080.0, 1920.0], 1.0)];

/// Parts snap to this many points.
pub const SNAP: f32 = 8.0;

pub struct UiPane {
    pub file: String,
    pub canvas: Canvas,
    pub picked: Option<usize>,
    /// Sample values for the preview ("health 72, squad.2.state down").
    pub samples: String,
    pub saved: bool,
    pub screen: usize,
    /// Groups folded shut in the layers.
    pub folded: Vec<String>,
}

impl Default for UiPane {
    fn default() -> UiPane {
        UiPane { file: "ui/hud.uicanvas.json".into(), canvas: Canvas::default(), picked: None, samples: "health 72, stamina 50, player.sanity 64, ammo 24, ammo.spare 96, squad 3".into(), saved: true, screen: 0, folded: Vec::new() }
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

/// Sample words from "name words" (where they aren't numbers): "squad.2.state down".
pub fn sample_texts(text: &str) -> CanvasTexts {
    let mut v = CanvasTexts::default();
    for part in text.split(',') {
        let mut words = part.trim().splitn(2, ' ');
        if let (Some(name), Some(rest)) = (words.next(), words.next()) {
            if rest.trim().parse::<f32>().is_err() && !rest.trim().is_empty() {
                v.0.insert(name.to_string(), rest.trim().to_string());
            }
        }
    }
    v
}

fn kind_mark(k: &Kind) -> &'static str {
    match k {
        Kind::Text { .. } => "T",
        Kind::Meter { .. } => "·",
        Kind::Compass { .. } => "◇",
        Kind::Group => "▾",
        _ => "▭",
    }
}

/// The parts in the order the layers list shows them: each group followed by its parts (with their depth).
pub fn layer_order(c: &Canvas) -> Vec<(usize, usize)> {
    fn add(c: &Canvas, parent: &str, depth: usize, out: &mut Vec<(usize, usize)>) {
        for (k, e) in c.elements.iter().enumerate() {
            let top = e.parent.is_empty() || !c.elements.iter().any(|p| p.name == e.parent);
            if (parent.is_empty() && top) || (!parent.is_empty() && e.parent == parent) {
                if out.iter().any(|(x, _)| *x == k) || depth > 12 {
                    continue;
                }
                out.push((k, depth));
                if matches!(e.kind, Kind::Group) {
                    add(c, &e.name, depth + 1, out);
                }
            }
        }
    }
    let mut out = Vec::new();
    add(c, "", 0, &mut out);
    out
}

/// A name not used yet in the canvas ("Text 3").
pub fn free_name(c: &Canvas, base: &str) -> String {
    (1..).map(|n| format!("{base} {n}")).find(|n| !c.elements.iter().any(|e| e.name == *n)).unwrap_or_default()
}

fn snap(v: f32) -> f32 {
    (v / SNAP).round() * SNAP
}

impl Editor {
    fn ui_path(&self, file: &str) -> PathBuf {
        if std::path::Path::new(file).is_absolute() {
            PathBuf::from(file)
        } else {
            self.folder.join(file)
        }
    }

    /// Plays the level with this canvas on the screen and the sample values set.
    pub fn preview_canvas(&mut self) {
        let Some(pane) = &self.ui_editor else { return };
        let canvas = pane.canvas.clone();
        let (values, texts) = (samples(&pane.samples), sample_texts(&pane.samples));
        self.play();
        self.game.world.insert_resource(hearth_game::canvas::ShownCanvases(vec![canvas]));
        self.game.world.insert_resource(values);
        self.game.world.insert_resource(texts);
    }

    pub(crate) fn ui_box(&mut self, ui: &mut egui::Ui) {
        let Some(mut pane) = self.ui_editor.take() else { return };
        let mut close = false;
        let mut preview = false;
        let project = crate::hub::project_of(&self.folder).unwrap_or_else(|| self.folder.clone());
        let project_name = project.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if crate::tabs::shown(ui.ctx(), "Game UI") {
            crate::tabs::place(ui.ctx(), egui::Window::new("Game UI").title_bar(false).default_size([1580.0, 880.0]).fade_in(false), "Game UI").show(ui.ctx(), |ui| {
                crate::tabs::fill(ui);
                ui.set_min_size(egui::vec2(1100.0, 640.0));
                // The top: the flame, Game UI editor and the file (a menu of canvases); screen sizes, Preview, Save.
                ui.horizontal(|ui| {
                    look::flame_tile(ui, 30.0);
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new("Game UI editor").strong().color(look::TEXT));
                        let file_name = std::path::Path::new(&pane.file).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        let sub = ui.add(egui::Label::new(egui::RichText::new(format!("{project_name} · {file_name}{}", if pane.saved { "" } else { " · not saved" })).small().color(look::DIM)).sense(egui::Sense::click())).on_hover_text("Open another canvas, or start a new one");
                        egui::Popup::menu(&sub).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                            let files: Vec<crate::files::File> = crate::files::scan(&self.folder).into_iter().filter(|f| f.name.ends_with(".uicanvas.json")).collect();
                            for f in &files {
                                if ui.selectable_label(pane.file == f.name, &f.name).clicked() {
                                    match Canvas::load(&f.path) {
                                        Ok(c) => {
                                            pane.canvas = c;
                                            pane.file = f.name.clone();
                                            pane.picked = None;
                                            pane.saved = true;
                                        }
                                        Err(e) => self.notes.push(e),
                                    }
                                    ui.close();
                                }
                            }
                            ui.separator();
                            ui.horizontal(|ui| {
                                ui.add(egui::TextEdit::singleline(&mut pane.file).desired_width(220.0).hint_text("ui/menu.uicanvas.json"));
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
                            });
                        });
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(look::pill_button("Close")).clicked() {
                            close = true;
                        }
                        if ui.add_enabled(!pane.saved, look::ember_button("Save")).on_disabled_hover_text("Nothing changed").clicked() {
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
                        if ui.add_enabled(self.playing.is_none(), look::pill_button("Preview in game")).on_hover_text("Plays the level with this on the screen and the values tried here").on_disabled_hover_text("Already playing").clicked() {
                            preview = true;
                        }
                        // The approved military HUD (Noclip Protocol's Player HUD), as a canvas to change
                        if ui.add(look::pill_button("Start from the military HUD")).on_hover_text("Visor, compass, orders and radio, the squad, the wrist unit, the weapon and quick slots, each bound to a game value").clicked() {
                            let file = "ui/military-hud.uicanvas.json".to_string();
                            let folder = self.ui_path(&file).parent().map(std::path::Path::to_path_buf).unwrap_or_else(|| self.folder.clone());
                            match hearth_game::military_hud::install(&folder) {
                                Ok(c) => {
                                    pane.canvas = c;
                                    pane.file = file;
                                    pane.samples = hearth_game::military_hud::SAMPLES.into();
                                    pane.picked = None;
                                    pane.saved = false;
                                }
                                Err(e) => self.notes.push(format!("couldn't start from the military HUD: {e}")),
                            }
                        }
                        for (k, (name, _, _)) in SCREENS.iter().enumerate().rev() {
                            let on = pane.screen == k;
                            let b = egui::Button::new(egui::RichText::new(*name).size(12.5).color(if on { look::EMBER_TEXT } else { look::SOFT })).fill(if on { look::PICKED } else { egui::Color32::TRANSPARENT }).stroke(egui::Stroke::new(1.0, look::LINE)).corner_radius(egui::CornerRadius::same(13));
                            if ui.add(b).clicked() {
                                pane.screen = k;
                            }
                        }
                    });
                });
                ui.add_space(8.0);
                let h = ui.available_height().min(ui.ctx().content_rect().height() - 130.0).max(420.0);
                let side_w = 252.0;
                let right_w = 340.0;
                // Never wider than the screen: a floating window grows to what's in it, so its own width can't be the
                // measure (the canvas went off the right edge on Dec 7).
                let full = ui.available_width().min(ui.ctx().content_rect().width() - 48.0);
                let middle_w = (full - side_w - right_w - 24.0).max(360.0);
                let order = layer_order(&pane.canvas);
                ui.horizontal_top(|ui| {
                    // Layers and Add.
                    look::card().show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(side_w - 26.0);
                            ui.set_min_height(h - 26.0);
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("Layers").strong().color(look::TEXT));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.add(egui::Button::new("+").corner_radius(egui::CornerRadius::same(12)).min_size(egui::vec2(26.0, 26.0))).on_hover_text("A group (parts in it move and hide together)").clicked() {
                                        let name = free_name(&pane.canvas, "Group");
                                        pane.canvas.elements.push(Element { name, kind: Kind::Group, anchor: [0.0, 0.0], size: [400.0, 200.0], ..Element::default() });
                                        pane.picked = Some(pane.canvas.elements.len() - 1);
                                        pane.saved = false;
                                    }
                                });
                            });
                            ui.add_space(4.0);
                            let mut action: Option<(usize, &str)> = None;
                            egui::ScrollArea::vertical().id_salt("ui layers").max_height(h * 0.55).show(ui, |ui| {
                                let mut hidden_under: Option<usize> = None;
                                for &(k, depth) in &order {
                                    if hidden_under.is_some_and(|d| depth > d) {
                                        continue;
                                    }
                                    hidden_under = None;
                                    let el = &pane.canvas.elements[k];
                                    let folded = pane.folded.contains(&el.name);
                                    if matches!(el.kind, Kind::Group) && folded {
                                        hidden_under = Some(depth);
                                    }
                                    let on = pane.picked == Some(k);
                                    let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 32.0), egui::Sense::click());
                                    if on {
                                        ui.painter().rect_filled(r, egui::CornerRadius::same(6), look::PICKED);
                                    } else if resp.hovered() {
                                        ui.painter().rect_filled(r, egui::CornerRadius::same(6), look::RAISED);
                                    }
                                    let x = r.left() + 10.0 + depth as f32 * 18.0;
                                    let mark = if matches!(el.kind, Kind::Group) { if folded { "▸" } else { "▾" } } else { kind_mark(&el.kind) };
                                    ui.painter().text(egui::pos2(x, r.center().y), egui::Align2::LEFT_CENTER, mark, egui::FontId::proportional(12.0), if on { look::EMBER_TEXT } else { look::DIM });
                                    ui.painter().text(egui::pos2(x + 16.0, r.center().y), egui::Align2::LEFT_CENTER, &el.name, egui::FontId::proportional(13.0), if on { look::EMBER_TEXT } else if el.visible { look::TEXT } else { look::FAINT });
                                    if resp.clicked() {
                                        if matches!(el.kind, Kind::Group) && ui.input(|i| i.pointer.interact_pos()).is_some_and(|p| p.x < x + 14.0) {
                                            action = Some((k, "fold"));
                                        } else {
                                            pane.picked = Some(k);
                                        }
                                    }
                                    resp.context_menu(|ui| {
                                        for (what, word) in [("up", "Draw under (up the list)"), ("down", "Draw over (down the list)"), ("copy", "Duplicate"), ("hide", "Show or hide"), ("remove", "Remove")] {
                                            if ui.button(word).clicked() {
                                                action = Some((k, what));
                                                ui.close();
                                            }
                                        }
                                    });
                                }
                            });
                            if let Some((k, what)) = action {
                                let n = pane.canvas.elements.len();
                                match what {
                                    "fold" => {
                                        let name = pane.canvas.elements[k].name.clone();
                                        match pane.folded.iter().position(|f| *f == name) {
                                            Some(i) => {
                                                pane.folded.remove(i);
                                            }
                                            None => pane.folded.push(name),
                                        }
                                    }
                                    "up" | "down" => {
                                        let j = if what == "up" { k.saturating_sub(1) } else { (k + 1).min(n - 1) };
                                        pane.canvas.elements.swap(k, j);
                                        pane.picked = Some(j);
                                        pane.saved = false;
                                    }
                                    "copy" => {
                                        let mut e = pane.canvas.elements[k].clone();
                                        e.name = free_name(&pane.canvas, &e.name);
                                        e.offset = [e.offset[0] + SNAP * 2.0, e.offset[1] + SNAP * 2.0];
                                        pane.canvas.elements.insert(k + 1, e);
                                        pane.picked = Some(k + 1);
                                        pane.saved = false;
                                    }
                                    "hide" => {
                                        pane.canvas.elements[k].visible = !pane.canvas.elements[k].visible;
                                        pane.saved = false;
                                    }
                                    _ => {
                                        // A group's parts go to the screen (they stay).
                                        let name = pane.canvas.elements[k].name.clone();
                                        pane.canvas.elements.remove(k);
                                        for e in &mut pane.canvas.elements {
                                            if e.parent == name {
                                                e.parent.clear();
                                            }
                                        }
                                        pane.picked = None;
                                        pane.saved = false;
                                    }
                                }
                            }
                            ui.add_space(6.0);
                            ui.separator();
                            ui.label(egui::RichText::new("Add").strong().color(look::TEXT));
                            ui.add_space(4.0);
                            let into = pane.picked.and_then(|k| pane.canvas.elements.get(k)).map(|e| if matches!(e.kind, Kind::Group) { e.name.clone() } else { e.parent.clone() }).unwrap_or_default();
                            ui.horizontal_wrapped(|ui| {
                                for (label, kind, size) in [
                                    ("Text", Kind::Text { text: "Text".into(), size: 18.0 }, [160.0, 32.0]),
                                    ("Image", Kind::Picture { file: String::new() }, [64.0, 64.0]),
                                    ("Bar", Kind::Bar { value: "health".into(), max: 100.0 }, [240.0, 8.0]),
                                    ("Button", Kind::Button { text: "Button".into(), event: "pressed".into() }, [160.0, 40.0]),
                                    ("List", Kind::List { count: "squad".into(), text: "{squad.{i}.name} · {squad.{i}.health}".into(), size: 13.0 }, [96.0, 120.0]),
                                    ("Meter", Kind::Meter { value: "player.sanity".into(), max: 100.0 }, [56.0, 56.0]),
                                    ("Compass", Kind::Compass { heading: "player.heading".into(), size: 11.0 }, [425.0, 56.0]),
                                    ("Blocks", Kind::Segments { value: "player.health".into(), max: 100.0, count: 10, gap: 3.0 }, [240.0, 9.0]),
                                ] {
                                    let b = egui::Button::new(egui::RichText::new(label).size(12.5).color(look::SOFT)).fill(egui::Color32::TRANSPARENT).stroke(egui::Stroke::new(1.0, look::LINE)).corner_radius(egui::CornerRadius::same(13));
                                    if ui.add(b).on_hover_text(if into.is_empty() { "On the screen".to_string() } else { format!("In {into}") }).clicked() {
                                        let name = free_name(&pane.canvas, label);
                                        let at = pane.picked.map(|k| k + 1).unwrap_or(pane.canvas.elements.len()).min(pane.canvas.elements.len());
                                        pane.canvas.elements.insert(at, Element { name, kind, anchor: if into.is_empty() { [0.5, 0.5] } else { [0.0, 0.0] }, pivot: if into.is_empty() { [0.5, 0.5] } else { [0.0, 0.0] }, size, parent: into.clone(), ..Element::default() });
                                        pane.picked = Some(at);
                                        pane.saved = false;
                                    }
                                }
                            });
                            ui.add_space(8.0);
                            ui.label(egui::RichText::new("Try it with").color(look::DIM)).on_hover_text("Values the game would set: \"health 72, squad.2.state down\"");
                            ui.add(egui::TextEdit::multiline(&mut pane.samples).desired_rows(3).desired_width(f32::INFINITY));
                        });
                    });
                    // The canvas.
                    egui::Frame::new().fill(look::PANEL).stroke(egui::Stroke::new(1.0, look::LINE)).corner_radius(egui::CornerRadius::same(12)).inner_margin(egui::Margin::same(14)).show(ui, |ui| {
                        ui.set_width(middle_w - 28.0);
                        ui.set_min_height(h - 28.0);
                        let (_, px, scale) = SCREENS[pane.screen];
                        let points = [px[0] / scale, px[1] / scale];
                        let avail = egui::vec2(middle_w - 28.0, h - 70.0);
                        let zoom = (avail.x / points[0]).min(avail.y / points[1]).min(1.0);
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("Canvas").strong().color(look::TEXT));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(egui::RichText::new(format!("Snap {SNAP:.0} px · {:.0}%", zoom * 100.0)).small().color(look::DIM));
                            });
                        });
                        ui.add_space(6.0);
                        let size = egui::vec2(points[0], points[1]) * zoom;
                        let (outer, screen) = ui.allocate_exact_size(egui::vec2(avail.x, size.y), egui::Sense::click_and_drag());
                        let rect = egui::Rect::from_center_size(outer.center(), size);
                        ui.painter().rect_filled(rect, egui::CornerRadius::same(10), egui::Color32::from_rgb(0x2A, 0x27, 0x1F));
                        let grid = SNAP * 4.0 * zoom;
                        let mut gx = rect.left() + grid;
                        while gx < rect.right() {
                            ui.painter().line_segment([egui::pos2(gx, rect.top()), egui::pos2(gx, rect.bottom())], egui::Stroke::new(1.0, egui::Color32::from_white_alpha(10)));
                            gx += grid;
                        }
                        let mut gy = rect.top() + grid;
                        while gy < rect.bottom() {
                            ui.painter().line_segment([egui::pos2(rect.left(), gy), egui::pos2(rect.right(), gy)], egui::Stroke::new(1.0, egui::Color32::from_white_alpha(10)));
                            gy += grid;
                        }
                        let values = samples(&pane.samples);
                        let texts = sample_texts(&pane.samples);
                        if pane.canvas.folder.as_os_str().is_empty() {
                            pane.canvas.folder = self.ui_path(&pane.file).parent().map(std::path::Path::to_path_buf).unwrap_or_else(|| self.folder.clone());
                        }
                        // Drawn at the screen's size in points, then shown at this zoom.
                        let mut shown = pane.canvas.clone();
                        for e in &mut shown.elements {
                            e.offset = [e.offset[0] * zoom, e.offset[1] * zoom];
                            e.size = [e.size[0] * zoom, e.size[1] * zoom];
                            if let Kind::Text { size, .. } | Kind::List { size, .. } = &mut e.kind {
                                *size *= zoom;
                            }
                        }
                        let mut preview_ui = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                        preview_ui.set_clip_rect(rect);
                        let t = ui.input(|i| i.time) as f32;
                        let _ = draw_with(&mut preview_ui, &shown, &values, &texts, false, t);
                        if pane.canvas.elements.iter().any(|e| e.pulse_below > 0.0) {
                            ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
                        }
                        let rects = shown.rects([rect.width(), rect.height()], false);
                        let at = |k: usize| rects.get(k).copied().flatten().map(|[x, y, w, hh]| egui::Rect::from_min_size(rect.min + egui::vec2(x, y), egui::vec2(w, hh)));
                        // Click a part to choose it; drag it to move it (8 point steps); drag its corner to size it.
                        if screen.clicked() || screen.drag_started() {
                            if let Some(p) = screen.interact_pointer_pos() {
                                let under = order.iter().rev().map(|(k, _)| *k).find(|k| !matches!(pane.canvas.elements[*k].kind, Kind::Group) && at(*k).is_some_and(|r| r.contains(p)));
                                pane.picked = under.or_else(|| order.iter().rev().map(|(k, _)| *k).find(|k| at(*k).is_some_and(|r| r.contains(p))));
                            }
                        }
                        if let Some(k) = pane.picked.filter(|&k| k < pane.canvas.elements.len()) {
                            if let Some(r) = at(k) {
                                ui.painter().rect_stroke(r.expand(3.0), egui::CornerRadius::same(4), egui::Stroke::new(1.5, look::EMBER), egui::StrokeKind::Outside);
                                let e = &pane.canvas.elements[k];
                                let label = format!("{} · {:.0} × {:.0}", e.name, e.size[0], e.size[1]);
                                let g = ui.painter().layout_no_wrap(label, egui::FontId::monospace(11.0), look::ON_EMBER);
                                let lr = egui::Rect::from_min_size(egui::pos2(r.left(), r.top() - g.size().y - 12.0), g.size() + egui::vec2(12.0, 6.0));
                                ui.painter().rect_filled(lr, egui::CornerRadius::same(4), look::EMBER);
                                ui.painter().galley(lr.min + egui::vec2(6.0, 3.0), g, look::ON_EMBER);
                                let corner = ui.interact(egui::Rect::from_center_size(r.right_bottom(), egui::vec2(14.0, 14.0)), ui.scope_id().with(("ui part corner", k)), egui::Sense::drag());
                                ui.painter().rect_filled(egui::Rect::from_center_size(r.right_bottom(), egui::vec2(8.0, 8.0)), 1.0, look::EMBER);
                                let e = &mut pane.canvas.elements[k];
                                if corner.dragged() {
                                    let d = corner.drag_delta() / zoom;
                                    e.size = [(e.size[0] + d.x).max(4.0), (e.size[1] + d.y).max(4.0)];
                                    pane.saved = false;
                                } else if screen.dragged() {
                                    let d = screen.drag_delta() / zoom;
                                    e.offset = [e.offset[0] + d.x, e.offset[1] + d.y];
                                    pane.saved = false;
                                }
                                if corner.drag_stopped() {
                                    e.size = [snap(e.size[0]).max(SNAP), snap(e.size[1]).max(SNAP)];
                                }
                                if screen.drag_stopped() {
                                    e.offset = [snap(e.offset[0]), snap(e.offset[1])];
                                }
                            }
                        }
                    });
                    // The chosen part.
                    look::card().show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(right_w - 26.0);
                            ui.set_min_height(h - 26.0);
                            let Some(k) = pane.picked.filter(|&k| k < pane.canvas.elements.len()) else {
                                ui.label(egui::RichText::new("Choose a part on the canvas or in the layers, or add one.").color(look::DIM));
                                return;
                            };
                            let groups: Vec<String> = pane.canvas.elements.iter().filter(|e| matches!(e.kind, Kind::Group)).map(|e| e.name.clone()).collect();
                            let mut changed = false;
                            // The box it's placed in (its group's, or the screen's), in points.
                            let (_, px, scale) = SCREENS[pane.screen];
                            let screen_pts = [px[0] / scale, px[1] / scale];
                            let boxes = pane.canvas.rects(screen_pts, false);
                            let parent_name = pane.canvas.elements[k].parent.clone();
                            let within = pane.canvas.elements.iter().position(|e| e.name == parent_name && !parent_name.is_empty()).and_then(|p| boxes[p]).map(|r| [r[2], r[3]]).unwrap_or(screen_pts);
                            let el = &mut pane.canvas.elements[k];
                            let old_name = el.name.clone();
                            ui.horizontal(|ui| {
                                changed |= ui.add(egui::TextEdit::singleline(&mut el.name).frame(egui::Frame::NONE).font(egui::FontId::new(14.0, egui::FontFamily::Name("Geist Medium".into()))).desired_width(right_w - 120.0)).changed();
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    look::chip(ui, "Selected", look::EMBER_TEXT);
                                });
                            });
                            let field = |ui: &mut egui::Ui, title: &str, sub: &str, add: &mut dyn FnMut(&mut egui::Ui)| {
                                ui.separator();
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.label(egui::RichText::new(title).color(look::TEXT));
                                        if !sub.is_empty() {
                                            ui.label(egui::RichText::new(sub).small().color(look::DIM));
                                        }
                                    });
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| add(ui));
                                });
                            };
                            field(ui, "Anchor", "Where it sticks when the screen size changes", &mut |ui| {
                                let (r, _) = ui.allocate_exact_size(egui::vec2(44.0, 44.0), egui::Sense::hover());
                                for row in 0..3 {
                                    for col in 0..3 {
                                        let a = [col as f32 / 2.0, row as f32 / 2.0];
                                        let cell = egui::Rect::from_min_size(r.min + egui::vec2(col as f32 * 15.0, row as f32 * 15.0), egui::vec2(12.0, 12.0));
                                        let on = (el.anchor[0] - a[0]).abs() < 0.01 && (el.anchor[1] - a[1]).abs() < 0.01;
                                        let resp = ui.interact(cell, ui.scope_id().with(("anchor", row, col)), egui::Sense::click());
                                        ui.painter().rect_filled(cell, egui::CornerRadius::same(2), if on { look::EMBER } else if resp.hovered() { look::LINE } else { look::RAISED });
                                        if resp.clicked() && !on {
                                            // Kept where it is on this screen: its offset is worked out again from the new corner.
                                            let before = el.rect(within);
                                            el.anchor = a;
                                            el.pivot = a;
                                            let after = el.rect(within);
                                            el.offset = [snap(el.offset[0] + before[0] - after[0]), snap(el.offset[1] + before[1] - after[1])];
                                            changed = true;
                                        }
                                    }
                                }
                            });
                            field(ui, "Position", "From the anchor", &mut |ui| {
                                changed |= ui.add(egui::DragValue::new(&mut el.offset[1]).speed(1.0).prefix("y ")).changed();
                                ui.label(egui::RichText::new("·").color(look::DIM));
                                changed |= ui.add(egui::DragValue::new(&mut el.offset[0]).speed(1.0).prefix("x ")).changed();
                            });
                            field(ui, "Size", "", &mut |ui| {
                                changed |= ui.add(egui::DragValue::new(&mut el.size[1]).speed(1.0).range(1.0..=8000.0)).changed();
                                ui.label(egui::RichText::new("×").color(look::DIM));
                                changed |= ui.add(egui::DragValue::new(&mut el.size[0]).speed(1.0).range(1.0..=8000.0)).changed();
                            });
                            field(ui, "Fill colour", "", &mut |ui| {
                                changed |= ui.color_edit_button_rgba_unmultiplied(&mut el.color).changed();
                            });
                            match &mut el.kind {
                                Kind::Bar { value, max } | Kind::Meter { value, max } => {
                                    field(ui, "Bound to", "Game value that drives it", &mut |ui| {
                                        changed |= ui.add(egui::TextEdit::singleline(value).font(egui::TextStyle::Monospace).desired_width(130.0)).changed();
                                    });
                                    field(ui, "Full at", "", &mut |ui| {
                                        changed |= ui.add(egui::DragValue::new(max).range(0.001..=100000.0)).changed();
                                    });
                                }
                                Kind::Text { text, size } => {
                                    field(ui, "Words", "{value} shows a game value", &mut |ui| {
                                        changed |= ui.add(egui::TextEdit::singleline(text).desired_width(160.0)).changed();
                                    });
                                    field(ui, "Text size", "", &mut |ui| {
                                        changed |= ui.add(egui::DragValue::new(size).range(6.0..=200.0)).changed();
                                    });
                                }
                                Kind::List { count, text, size } => {
                                    field(ui, "Rows from", "Game value: how many", &mut |ui| {
                                        changed |= ui.add(egui::TextEdit::singleline(count).font(egui::TextStyle::Monospace).desired_width(130.0)).changed();
                                    });
                                    field(ui, "Each row", "{i} is the row's number", &mut |ui| {
                                        changed |= ui.add(egui::TextEdit::singleline(text).desired_width(160.0)).changed();
                                    });
                                    field(ui, "Text size", "", &mut |ui| {
                                        changed |= ui.add(egui::DragValue::new(size).range(6.0..=200.0)).changed();
                                    });
                                }
                                Kind::Button { text, event } => {
                                    field(ui, "Words", "", &mut |ui| {
                                        changed |= ui.add(egui::TextEdit::singleline(text).desired_width(160.0)).changed();
                                    });
                                    field(ui, "Pressed", "What the game hears", &mut |ui| {
                                        changed |= ui.add(egui::TextEdit::singleline(event).font(egui::TextStyle::Monospace).desired_width(130.0)).changed();
                                    });
                                }
                                Kind::Picture { file } => {
                                    field(ui, "Picture", "Beside the canvas file", &mut |ui| {
                                        changed |= ui.add(egui::TextEdit::singleline(file).desired_width(160.0).hint_text("ui/crosshair.png")).changed();
                                    });
                                }
                                Kind::Compass { heading, size } => {
                                    field(ui, "Bound to", "The heading (degrees)", &mut |ui| {
                                        changed |= ui.add(egui::TextEdit::singleline(heading).font(egui::TextStyle::Monospace).desired_width(130.0)).changed();
                                    });
                                    field(ui, "Text size", "", &mut |ui| {
                                        changed |= ui.add(egui::DragValue::new(size).range(6.0..=60.0)).changed();
                                    });
                                }
                                Kind::Segments { value, max, count, gap } => {
                                    field(ui, "Bound to", "Game value that lights them", &mut |ui| {
                                        changed |= ui.add(egui::TextEdit::singleline(value).font(egui::TextStyle::Monospace).desired_width(130.0)).changed();
                                    });
                                    field(ui, "Full at", "", &mut |ui| {
                                        changed |= ui.add(egui::DragValue::new(max).range(0.001..=100000.0)).changed();
                                    });
                                    field(ui, "Blocks", "", &mut |ui| {
                                        changed |= ui.add(egui::DragValue::new(count).range(1..=200)).changed();
                                    });
                                    field(ui, "Gap", "Points between them", &mut |ui| {
                                        changed |= ui.add(egui::DragValue::new(gap).range(0.0..=40.0)).changed();
                                    });
                                }
                                Kind::Panel | Kind::Group => {}
                            }
                            if matches!(el.kind, Kind::Bar { .. } | Kind::Meter { .. }) {
                                let mut pulse = el.pulse_below > 0.0;
                                let sub = format!("Below {:.0}%", if pulse { el.pulse_below * 100.0 } else { 25.0 });
                                field(ui, "Pulse when low", &sub, &mut |ui| {
                                    if crate::package_pane::toggle(ui, &mut pulse).changed() {
                                        changed = true;
                                    }
                                });
                                let want = if pulse { if el.pulse_below > 0.0 { el.pulse_below } else { 0.25 } } else { 0.0 };
                                if want != el.pulse_below {
                                    el.pulse_below = want;
                                }
                            }
                            if let Kind::Text { .. } = el.kind {
                                field(ui, "On a dark pill", "Like an interact prompt", &mut |ui| {
                                    changed |= crate::package_pane::toggle(ui, &mut el.backed).changed();
                                });
                            }
                            field(ui, "Shows on gamepad", "Off: only with the keyboard and mouse", &mut |ui| {
                                changed |= crate::package_pane::toggle(ui, &mut el.gamepad).changed();
                            });
                            field(ui, "In", "The group it moves and hides with", &mut |ui| {
                                egui::ComboBox::from_id_salt("ui part group").selected_text(if el.parent.is_empty() { "The screen".to_string() } else { el.parent.clone() }).show_ui(ui, |ui| {
                                    if ui.selectable_label(el.parent.is_empty(), "The screen").clicked() {
                                        el.parent.clear();
                                        changed = true;
                                    }
                                    for g in groups.iter().filter(|g| **g != el.name) {
                                        if ui.selectable_label(el.parent == *g, g).clicked() {
                                            el.parent = g.clone();
                                            changed = true;
                                        }
                                    }
                                });
                            });
                            // A renamed group keeps its parts.
                            let new_name = el.name.clone();
                            if changed {
                                if new_name != old_name {
                                    for e in &mut pane.canvas.elements {
                                        if e.parent == old_name {
                                            e.parent = new_name.clone();
                                        }
                                    }
                                }
                                pane.saved = false;
                            }
                        });
                    });
                });
            });
        }
        if preview {
            self.ui_editor = Some(pane);
            self.preview_canvas();
            return;
        }
        if !close {
            self.ui_editor = Some(pane);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_values_are_read_from_words() {
        let v = super::samples("health 72, ammo 12.5, broken, , name x");
        assert_eq!(v.0.get("health"), Some(&72.0));
        assert_eq!(v.0.get("ammo"), Some(&12.5));
        assert_eq!(v.0.len(), 2);
        let t = super::sample_texts("health 72, squad.2.state down, who Alex Reyes");
        assert_eq!(t.0.get("squad.2.state").map(String::as_str), Some("down"));
        assert_eq!(t.0.get("who").map(String::as_str), Some("Alex Reyes"));
        assert!(!t.0.contains_key("health"));
    }

    #[test]
    fn layers_list_groups_with_their_parts() {
        let c = Canvas {
            elements: vec![
                Element { name: "Toasts".into(), ..Element::default() },
                Element { name: "Health bar".into(), parent: "HUD".into(), ..Element::default() },
                Element { name: "HUD".into(), kind: Kind::Group, ..Element::default() },
                Element { name: "Player row".into(), parent: "Squad list".into(), ..Element::default() },
                Element { name: "Squad list".into(), parent: "HUD".into(), kind: Kind::Group, ..Element::default() },
            ],
            ..Canvas::default()
        };
        let names: Vec<(&str, usize)> = layer_order(&c).into_iter().map(|(k, d)| (c.elements[k].name.as_str(), d)).collect();
        assert_eq!(names, vec![("Toasts", 0), ("HUD", 0), ("Health bar", 1), ("Squad list", 1), ("Player row", 2)]);
        assert_eq!(free_name(&c, "Text"), "Text 1");
        assert_eq!(snap(13.0), 16.0);
    }
}
