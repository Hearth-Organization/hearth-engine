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
    /// Holds other parts (their `parent`): they're placed in its box and shown with it.
    Group,
    /// A ring that fills round with the value `value` (0 to `max`): a sanity meter.
    Meter { value: String, max: f32 },
    /// Rows, as many as the value `count`: each row's words are `text` with `{i}` its number from 0
    /// ("{squad.{i}.name} · {squad.{i}.state}").
    List { count: String, text: String, size: f32 },
    /// A compass tape: the value `heading` (degrees, 0 north, clockwise) in the middle, 120° across, ticks every
    /// 5°, N NE E ... every 45°, and the heading's number under it (the military HUD's).
    Compass { heading: String, size: f32 },
    /// `count` blocks side by side, as many lit as the value `value` is of `max` (health in ten, a magazine's rounds).
    Segments { value: String, max: f32, count: u32, gap: f32 },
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
    /// The group it's in (its name; empty: the screen): placed in the group's box, shown with it.
    pub parent: String,
    /// A bar or meter pulses when its value is below this much of full (0.25: a quarter; 0: never).
    pub pulse_below: f32,
    /// Shown while a controller is being used (off: only with the keyboard and mouse, like a key prompt).
    pub gamepad: bool,
    /// Words on a dark pill (an interact prompt).
    pub backed: bool,
    /// Where words sit across their box: 0 left, 0.5 middle, 1 right.
    pub align: f32,
    /// Words in the monospace face.
    pub mono: bool,
    /// A panel fading from its colour to this one (left to right with `fade_across`, else top to bottom).
    pub fade_to: Option<[f32; 4]>,
    pub fade_across: bool,
}

impl Default for Element {
    fn default() -> Element {
        Element { name: String::new(), kind: Kind::Panel, anchor: [0.0, 0.0], offset: [0.0, 0.0], size: [100.0, 30.0], pivot: [0.0, 0.0], color: [1.0, 1.0, 1.0, 1.0], visible: true, parent: String::new(), pulse_below: 0.0, gamepad: true, backed: false, align: 0.0, mono: false, fade_to: None, fade_across: false }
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

/// Words the game shows on its canvases (a world resource): "squad.2.state" = "down".
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CanvasTexts(pub BTreeMap<String, String>);

impl Canvas {
    /// Each part's box on a screen of this size (left, top, width, height), groups' parts inside their group's box;
    /// None for a part hidden (itself or a group it's in), or hidden on a controller when one's in use.
    pub fn rects(&self, screen: [f32; 2], gamepad: bool) -> Vec<Option<[f32; 4]>> {
        let mut out: Vec<Option<[f32; 4]>> = vec![None; self.elements.len()];
        let mut done = vec![false; self.elements.len()];
        fn place(c: &Canvas, k: usize, screen: [f32; 2], gamepad: bool, out: &mut [Option<[f32; 4]>], done: &mut [bool], depth: usize) -> Option<[f32; 4]> {
            if done[k] {
                return out[k];
            }
            done[k] = true;
            let el = &c.elements[k];
            if !el.visible || (gamepad && !el.gamepad) || depth > 16 {
                return None;
            }
            let within = if el.parent.is_empty() {
                Some([0.0, 0.0, screen[0], screen[1]])
            } else {
                match c.elements.iter().position(|e| e.name == el.parent && !std::ptr::eq(e, el)) {
                    Some(p) => place(c, p, screen, gamepad, out, done, depth + 1),
                    None => Some([0.0, 0.0, screen[0], screen[1]]),
                }
            };
            let r = within.map(|[px, py, pw, ph]| {
                let [x, y, w, h] = el.rect([pw, ph]);
                [px + x, py + y, w, h]
            });
            out[k] = r;
            r
        }
        for k in 0..self.elements.len() {
            place(self, k, screen, gamepad, &mut out, &mut done, 0);
        }
        out
    }
}

/// How full a bar or meter is (0 to 1), or None for other parts.
pub fn fullness(el: &Element, values: &CanvasValues) -> Option<f32> {
    match &el.kind {
        Kind::Bar { value, max } | Kind::Meter { value, max } | Kind::Segments { value, max, .. } => Some((values.0.get(value).copied().unwrap_or(0.0) / max.max(1e-6)).clamp(0.0, 1.0)),
        _ => None,
    }
}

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

/// Text with `{name}` replaced by the game's words or value; unknown names are left as they are.
pub fn fill_all(text: &str, values: &CanvasValues, texts: &CanvasTexts) -> String {
    let mut words = values.clone();
    let mut out = text.to_string();
    for (k, v) in &texts.0 {
        out = out.replace(&format!("{{{k}}}"), v);
    }
    words.0.retain(|k, _| !texts.0.contains_key(k));
    fill(&out, &words)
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
    draw_with(ui, canvas, values, &CanvasTexts::default(), false, 0.0)
}

/// Draws one canvas with the game's words too, whether a controller is in use (parts off on a controller are
/// hidden) and the time (for pulsing); gives the events of buttons pressed.
pub fn draw_with(ui: &mut egui::Ui, canvas: &Canvas, values: &CanvasValues, texts: &CanvasTexts, gamepad: bool, time: f32) -> Vec<String> {
    let screen = ui.max_rect();
    let rects = canvas.rects([screen.width(), screen.height()], gamepad);
    let mut pressed = Vec::new();
    for (el, rect) in canvas.elements.iter().zip(rects) {
        let Some([x, y, w, h]) = rect else { continue };
        let r = egui::Rect::from_min_size(screen.min + egui::vec2(x, y), egui::vec2(w, h));
        // Low: pulsing.
        let mut c = el.color;
        if fullness(el, values).is_some_and(|k| el.pulse_below > 0.0 && k < el.pulse_below) {
            c[3] *= 0.55 + 0.45 * (time * 6.0).sin().abs();
        }
        let p = ui.painter();
        match &el.kind {
            Kind::Panel => match el.fade_to {
                Some(to) => {
                    let (a, b) = (colour(c), colour(to));
                    let mut m = egui::Mesh::default();
                    let (tl, tr, br, bl) = if el.fade_across { (a, b, b, a) } else { (a, a, b, b) };
                    m.colored_vertex(r.left_top(), tl);
                    m.colored_vertex(r.right_top(), tr);
                    m.colored_vertex(r.right_bottom(), br);
                    m.colored_vertex(r.left_bottom(), bl);
                    m.add_triangle(0, 1, 2);
                    m.add_triangle(0, 2, 3);
                    p.add(egui::Shape::mesh(m));
                }
                None => {
                    p.rect_filled(r, 6.0, colour(c));
                }
            },
            Kind::Group => {}
            Kind::Text { text, size } => {
                let words = fill_all(text, values, texts);
                if el.backed {
                    let g = p.layout_no_wrap(words.clone(), egui::FontId::proportional(size.max(4.0)), colour(c));
                    let back = egui::Rect::from_center_size(r.center(), g.size() + egui::vec2(size * 1.2, size * 0.7));
                    p.rect_filled(back, egui::CornerRadius::same((back.height() / 2.0).min(255.0) as u8), egui::Color32::from_black_alpha(200));
                    p.galley(back.center() - g.size() / 2.0, g, colour(c));
                } else {
                    let font = if el.mono { egui::FontId::monospace(size.max(4.0)) } else { egui::FontId::proportional(size.max(4.0)) };
                    // words wider than their box go onto more lines inside it
                    let g = p.layout(words, font, colour(c), r.width().max(1.0));
                    let a = el.align.clamp(0.0, 1.0);
                    let x = r.left() + (r.width() - g.size().x) * a;
                    let y = if g.size().y > r.height() { r.top() } else { r.center().y - g.size().y / 2.0 };
                    p.galley(egui::pos2(x, y), g, colour(c));
                }
            }
            Kind::Bar { .. } => {
                let k = fullness(el, values).unwrap_or(0.0);
                p.rect_filled(r, 3.0, egui::Color32::from_black_alpha(140));
                p.rect_filled(egui::Rect::from_min_size(r.min, egui::vec2(r.width() * k, r.height())), 3.0, colour(c));
            }
            Kind::Meter { .. } => {
                let k = fullness(el, values).unwrap_or(0.0);
                let radius = r.width().min(r.height()) / 2.0 - 2.0;
                let thick = (radius * 0.14).max(2.0);
                p.circle_stroke(r.center(), radius, egui::Stroke::new(thick, egui::Color32::from_black_alpha(140)));
                let n = 48;
                let pts: Vec<egui::Pos2> = (0..=((n as f32 * k).ceil() as usize)).map(|i| {
                    let a = -std::f32::consts::FRAC_PI_2 + (i as f32 / n as f32).min(k) * std::f32::consts::TAU;
                    r.center() + egui::vec2(a.cos(), a.sin()) * radius
                }).collect();
                if pts.len() > 1 {
                    p.add(egui::Shape::line(pts, egui::Stroke::new(thick, colour(c))));
                }
            }
            Kind::List { count, text, size } => {
                let rows = values.0.get(count).copied().unwrap_or(0.0).max(0.0) as usize;
                let row_h = size + 14.0;
                for i in 0..rows.min(64) {
                    let words = fill_all(&text.replace("{i}", &i.to_string()), values, texts);
                    let g = p.layout_no_wrap(words, egui::FontId::proportional(size.max(4.0)), colour(c));
                    let row = egui::Rect::from_min_size(r.min + egui::vec2(0.0, i as f32 * (row_h + 4.0)), egui::vec2(r.width(), row_h));
                    p.rect_filled(row, egui::CornerRadius::same((row_h / 2.0).min(255.0) as u8), egui::Color32::from_black_alpha(190));
                    p.galley(row.left_center() + egui::vec2(12.0, -g.size().y / 2.0), g, colour(c));
                }
            }
            Kind::Compass { heading, size } => {
                let h = values.0.get(heading).copied().unwrap_or(0.0).rem_euclid(360.0);
                let per = r.width() / 120.0;
                let ink = |a: f32| colour([c[0], c[1], c[2], c[3] * a]);
                let tape = egui::Rect::from_min_size(r.min, egui::vec2(r.width(), (r.height() - size * 1.8).max(size * 2.0)));
                let painter = p.with_clip_rect(tape);
                let first = ((h - 60.0) / 5.0).ceil() as i32;
                let last = ((h + 60.0) / 5.0).floor() as i32;
                for k in first..=last {
                    let deg = k as f32 * 5.0;
                    let x = tape.center().x + (deg - h) * per;
                    let d = (deg.rem_euclid(360.0) + 0.5) as i32 % 360;
                    let (len, a) = if d % 45 == 0 { (size * 1.0, 0.85) } else if d % 15 == 0 { (size * 0.6, 0.45) } else { (size * 0.35, 0.45) };
                    painter.line_segment([egui::pos2(x, tape.top()), egui::pos2(x, tape.top() + len)], egui::Stroke::new(1.0, ink(a)));
                    if d % 45 == 0 {
                        let name = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"][(d / 45) as usize % 8];
                        let strong = d == 0;
                        painter.text(egui::pos2(x, tape.top() + size * 1.2), egui::Align2::CENTER_TOP, name, egui::FontId::monospace(*size), ink(if strong { 1.0 } else { 0.75 }));
                    }
                }
                // the heading's line, and its number under the tape
                p.line_segment([egui::pos2(tape.center().x, tape.top()), egui::pos2(tape.center().x, tape.bottom())], egui::Stroke::new(1.0, egui::Color32::from_rgb(0xF0, 0xCF, 0x5A)));
                let num = egui::Rect::from_center_size(egui::pos2(tape.center().x, tape.bottom() + size * 0.9), egui::vec2(size * 5.0, size * 1.5));
                p.rect_filled(num, 0.0, egui::Color32::from_black_alpha(140));
                p.text(num.center(), egui::Align2::CENTER_CENTER, format!("{:.0}°", h.round().rem_euclid(360.0)), egui::FontId::monospace(*size), ink(1.0));
            }
            Kind::Segments { count, gap, .. } => {
                let k = fullness(el, values).unwrap_or(0.0);
                let n = (*count).clamp(1, 200);
                let lit = (k * n as f32).round() as u32;
                let w = ((r.width() - gap * (n - 1) as f32) / n as f32).max(1.0);
                for i in 0..n {
                    let seg = egui::Rect::from_min_size(egui::pos2(r.left() + i as f32 * (w + gap), r.top()), egui::vec2(w, r.height()));
                    let on = i < lit;
                    p.rect_filled(seg, 0.0, colour(if on { c } else { [c[0], c[1], c[2], c[3] * 0.15] }));
                }
            }
            Kind::Button { text, event } => {
                if ui.put(r, egui::Button::new(fill_all(text, values, texts))).clicked() {
                    pressed.push(event.clone());
                }
            }
            Kind::Picture { file } => match picture(ui.ctx(), &canvas.folder.join(file)) {
                Some(t) => {
                    p.image(t.id(), r, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), colour(c));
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
    let texts = w.resource::<CanvasTexts>().cloned().unwrap_or_default();
    let gamepad = w.resource::<crate::Input>().is_some_and(|i| i.gamepad);
    let time = w.resource::<hearth_world::Time>().map(|t| t.elapsed as f32).unwrap_or(0.0);
    let mut pressed = Vec::new();
    for c in &shown.0 {
        pressed.extend(draw_with(ui, c, &values, &texts, gamepad, time));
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

#[cfg(test)]
mod hud_tests {
    use super::*;

    #[test]
    fn groups_place_their_parts_and_words_fill_in() {
        let hud = Element { name: "HUD".into(), kind: Kind::Group, anchor: [0.0, 1.0], pivot: [0.0, 1.0], offset: [20.0, -20.0], size: [400.0, 100.0], ..Element::default() };
        let sanity = Element { name: "Sanity meter".into(), parent: "HUD".into(), kind: Kind::Meter { value: "player.sanity".into(), max: 100.0 }, offset: [280.0, 14.0], size: [52.0, 52.0], pulse_below: 0.25, ..Element::default() };
        let prompt = Element { name: "Interact prompt".into(), kind: Kind::Text { text: "[E] Open hatch".into(), size: 14.0 }, gamepad: false, backed: true, ..Element::default() };
        let c = Canvas { elements: vec![hud, sanity, prompt], ..Canvas::default() };
        let r = c.rects([1920.0, 1080.0], false);
        assert_eq!(r[0], Some([20.0, 960.0, 400.0, 100.0]));
        assert_eq!(r[1], Some([300.0, 974.0, 52.0, 52.0]), "inside its group's box");
        assert!(c.rects([1920.0, 1080.0], true)[2].is_none(), "the key prompt hides on a controller");
        let mut hidden = c.clone();
        hidden.elements[0].visible = false;
        assert!(hidden.rects([1920.0, 1080.0], false)[1].is_none(), "a hidden group hides its parts");
        let mut values = CanvasValues::default();
        values.0.insert("player.sanity".into(), 20.0);
        assert_eq!(fullness(&c.elements[1], &values), Some(0.2));
        let mut texts = CanvasTexts::default();
        texts.0.insert("squad.2.state".into(), "down".into());
        values.0.insert("squad.0.health".into(), 100.0);
        assert_eq!(fill_all("Alex · {squad.2.state}, Chris · {squad.0.health}", &values, &texts), "Alex · down, Chris · 100");
    }
}
