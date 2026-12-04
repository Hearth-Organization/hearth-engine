//! UI canvases (LyShine's canvases): a game's screens and HUDs kept in files (`.uicanvas.json`) instead of code:
//! panels, text, bars and buttons, each placed by an anchor on the screen (0,0 the top left, 1,1 the bottom right),
//! an offset and a size in points, so a HUD sits in its corner at any window size. Text says `{health}` to show a
//! value the game sets (`CanvasValues`); a bar fills from one; a button's press is told to the game
//! (`CanvasEvents`). Shown canvases are a world resource (`ShownCanvases`) drawn by the "canvases" interface layer.

use std::collections::BTreeMap;
use std::path::Path;

use hearth_world::World;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum Kind {
    /// A plain box (a backing behind other things).
    Panel,
    /// Words; `{name}` is replaced by the game's value of that name.
    Text { text: String, size: f32 },
    /// Fills left to right with the value `value` (0 to `max`).
    Bar { value: String, max: f32 },
    /// Pressed: the game hears `event`.
    Button { text: String, event: String },
    /// A picture file (PNG or JPEG, from the canvas's folder), stretched over its box and tinted by its colour.
    Picture { file: String },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Element {
    pub name: String,
    pub kind: Kind,
    /// Where on the screen it hangs from (0 to 1 across and down).
    pub anchor: [f32; 2],
    /// Points from the anchor.
    pub offset: [f32; 2],
    /// Points across and down.
    pub size: [f32; 2],
    /// Which point of it is at the anchor (0,0 its top left, 0.5,0.5 its middle).
    pub pivot: [f32; 2],
    /// Linear colour and alpha (the box's, the text's, the bar's fill).
    pub color: [f32; 4],
    pub visible: bool,
}

impl Default for Element {
    fn default() -> Element {
        Element { name: String::new(), kind: Kind::Panel, anchor: [0.0, 0.0], offset: [0.0, 0.0], size: [100.0, 30.0], pivot: [0.0, 0.0], color: [1.0, 1.0, 1.0, 1.0], visible: true }
    }
}

impl Element {
    /// Where it is on a screen of this size (points): left, top, width, height.
    pub fn rect(&self, screen: [f32; 2]) -> [f32; 4] {
        let x = self.anchor[0] * screen[0] + self.offset[0] - self.pivot[0] * self.size[0];
        let y = self.anchor[1] * screen[1] + self.offset[1] - self.pivot[1] * self.size[1];
        [x, y, self.size[0], self.size[1]]
    }
}

/// A canvas: its elements, drawn in order (later on top).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Canvas {
    pub elements: Vec<Element>,
    /// Where its pictures are found from (the canvas file's folder; not saved).
    #[serde(skip)]
    pub folder: std::path::PathBuf,
}

impl Canvas {
    pub fn load(path: &Path) -> Result<Canvas, String> {
        match hearth_save::load(path) {
            hearth_save::Loaded::Good(v) | hearth_save::Loaded::FromBackup(v) => serde_json::from_value::<Canvas>(v)
                .map(|c| Canvas { folder: path.parent().map(Path::to_path_buf).unwrap_or_default(), ..c })
                .map_err(|e| format!("the canvas {} is broken: {e}", path.display())),
            hearth_save::Loaded::Missing => Err(format!("there's no canvas at {}", path.display())),
            hearth_save::Loaded::Broken(why) => Err(why),
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        hearth_save::write_atomic(path, text.as_bytes())
    }

    pub fn element_mut(&mut self, name: &str) -> Option<&mut Element> {
        self.elements.iter_mut().find(|e| e.name == name)
    }
}

/// Values the game shows on its canvases (a world resource): "health" = 0.7, "ammo" = 12.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CanvasValues(pub BTreeMap<String, f32>);

/// Buttons pressed this frame (a world resource the layer fills and the game empties).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CanvasEvents(pub Vec<String>);

/// The canvases on screen now, in order (a world resource).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShownCanvases(pub Vec<Canvas>);

/// Shows a canvas file while the thing it's on is there and not hidden (a HUD on the player, a menu on a screen).
/// The file is from the level's folder. Saved in levels.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShowCanvas {
    pub file: String,
}

/// The canvases ShowCanvas put on screen (by file), so they come off again with it.
#[derive(Clone, Debug, Default)]
struct FromThings(Vec<(String, Canvas)>);

/// The `canvases on things` system: each ShowCanvas's canvas is on screen while its thing is (and not hidden).
pub fn show_system(w: &mut World) {
    let folder = w.resource::<crate::scripting::Scripts>().map(|s| s.folder.clone()).unwrap_or_default();
    let wanted: Vec<String> = w.query::<ShowCanvas>().filter(|(e, s)| !s.file.is_empty() && !w.has::<crate::Hidden>(*e)).map(|(_, s)| s.file.clone()).collect();
    let mut mine = w.remove_resource::<FromThings>().unwrap_or_default();
    if mine.0.is_empty() && wanted.is_empty() {
        w.insert_resource(mine);
        return;
    }
    let mut shown = w.remove_resource::<ShownCanvases>().unwrap_or_default();
    // Ours come off, then go back on (those still wanted), after the game's own.
    shown.0.retain(|c| !mine.0.iter().any(|(_, m)| m == c));
    mine.0.retain(|(f, _)| wanted.contains(f));
    for file in wanted {
        if !mine.0.iter().any(|(f, _)| *f == file) {
            if let Ok(c) = Canvas::load(&folder.join(&file)) {
                mine.0.push((file, c));
            }
        }
    }
    shown.0.extend(mine.0.iter().map(|(_, c)| c.clone()));
    w.insert_resource(shown);
    w.insert_resource(mine);
}

/// Text with `{name}` replaced by the value (whole numbers without a point); unknown names are left as they are.
pub fn fill(text: &str, values: &CanvasValues) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        match after.find('}') {
            Some(close) => {
                let name = &after[..close];
                match values.0.get(name) {
                    Some(v) if v.fract() == 0.0 && v.abs() < 1e9 => out.push_str(&format!("{}", *v as i64)),
                    Some(v) => out.push_str(&format!("{v:.1}")),
                    None => out.push_str(&rest[open..open + close + 2]),
                }
                rest = &after[close + 1..];
            }
            None => {
                out.push_str(&rest[open..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

fn colour(c: [f32; 4]) -> egui::Color32 {
    let s = |v: f32| (v.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0).round() as u8;
    egui::Color32::from_rgba_unmultiplied(s(c[0]), s(c[1]), s(c[2]), (c[3].clamp(0.0, 1.0) * 255.0).round() as u8)
}

/// Draws one canvas into the screen's `ui`; gives the events of buttons pressed.
pub fn draw(ui: &mut egui::Ui, canvas: &Canvas, values: &CanvasValues) -> Vec<String> {
    let screen = ui.max_rect();
    let mut pressed = Vec::new();
    for el in canvas.elements.iter().filter(|e| e.visible) {
        let [x, y, w, h] = el.rect([screen.width(), screen.height()]);
        let r = egui::Rect::from_min_size(screen.min + egui::vec2(x, y), egui::vec2(w, h));
        let p = ui.painter();
        match &el.kind {
            Kind::Panel => {
                p.rect_filled(r, 6.0, colour(el.color));
            }
            Kind::Text { text, size } => {
                p.text(r.left_center(), egui::Align2::LEFT_CENTER, fill(text, values), egui::FontId::proportional(size.max(4.0)), colour(el.color));
            }
            Kind::Bar { value, max } => {
                let k = (values.0.get(value).copied().unwrap_or(0.0) / max.max(1e-6)).clamp(0.0, 1.0);
                p.rect_filled(r, 3.0, egui::Color32::from_black_alpha(140));
                p.rect_filled(egui::Rect::from_min_size(r.min, egui::vec2(r.width() * k, r.height())), 3.0, colour(el.color));
            }
            Kind::Button { text, event } => {
                if ui.put(r, egui::Button::new(fill(text, values))).clicked() {
                    pressed.push(event.clone());
                }
            }
            Kind::Picture { file } => match picture(ui.ctx(), &canvas.folder.join(file)) {
                Some(t) => {
                    p.image(t.id(), r, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), colour(el.color));
                }
                None => {
                    // Said on the screen, not a blank: which picture is missing.
                    p.rect_stroke(r, 2.0, egui::Stroke::new(1.0, egui::Color32::from_rgb(0xFF, 0x8F, 0x7F)), egui::StrokeKind::Inside);
                    p.text(r.center(), egui::Align2::CENTER_CENTER, format!("no picture: {file}"), egui::FontId::proportional(11.0), egui::Color32::from_rgb(0xFF, 0x8F, 0x7F));
                }
            },
        }
    }
    pressed
}

/// A picture file as a texture, read once and kept (in egui's memory, by its path); None if it can't be read.
pub fn picture(ctx: &egui::Context, path: &Path) -> Option<egui::TextureHandle> {
    let id = egui::Id::unique(("canvas picture", path));
    if let Some(t) = ctx.data(|d| d.get_temp::<Option<egui::TextureHandle>>(id)) {
        return t;
    }
    let t = image::open(path).ok().map(|img| {
        let img = img.to_rgba8();
        ctx.load_texture(path.to_string_lossy(), egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw()), egui::TextureOptions::LINEAR)
    });
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    t
}

/// The "canvases" interface layer: draws the shown canvases, and tells the game which buttons were pressed.
pub fn layer(ui: &mut egui::Ui, w: &mut World) {
    let Some(shown) = w.resource::<ShownCanvases>().cloned() else { return };
    let values = w.resource::<CanvasValues>().cloned().unwrap_or_default();
    let mut pressed = Vec::new();
    for c in &shown.0 {
        pressed.extend(draw(ui, c, &values));
    }
    if !pressed.is_empty() {
        if w.resource::<CanvasEvents>().is_none() {
            w.insert_resource(CanvasEvents::default());
        }
        if let Some(e) = w.resource_mut::<CanvasEvents>() {
            e.0.extend(pressed);
        }
    }
}
