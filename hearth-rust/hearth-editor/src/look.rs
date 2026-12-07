//! Hearth's look for the whole editor (the approved Hearth Engine screens, `noclip-protocol/mockups/
//! ui-and-hearth-engine` in hearth-workspace): Geist and Geist Mono, the warm near-black panels and cards, the ember
//! accent with dark text on it, soft rounded corners, quiet lines. Every window and panel gets it at once
//! (`apply`); screens use the colours here for anything they draw themselves.

use egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Stroke};

/// The window's background.
pub const BACK: Color32 = Color32::from_rgb(0x0D, 0x0C, 0x0B);
/// Panels and windows.
pub const PANEL: Color32 = Color32::from_rgb(0x17, 0x15, 0x13);
/// Cards and rows inside a panel.
pub const CARD: Color32 = Color32::from_rgb(0x1F, 0x1C, 0x19);
/// Raised: buttons, fields.
pub const RAISED: Color32 = Color32::from_rgb(0x24, 0x21, 0x1E);
/// Lines between things.
pub const LINE: Color32 = Color32::from_rgb(0x3A, 0x35, 0x30);
pub const TEXT: Color32 = Color32::from_rgb(0xEC, 0xE6, 0xDE);
/// Less important words.
pub const SOFT: Color32 = Color32::from_rgb(0xB8, 0xAF, 0xA4);
pub const DIM: Color32 = Color32::from_rgb(0x8D, 0x85, 0x7B);
pub const FAINT: Color32 = Color32::from_rgb(0x6F, 0x68, 0x5F);
/// The ember: the main button, what's picked, switches that are on.
pub const EMBER: Color32 = Color32::from_rgb(0xE8, 0x74, 0x3B);
/// Words on the ember.
pub const ON_EMBER: Color32 = Color32::from_rgb(0x1A, 0x0F, 0x08);
/// Words on a picked (ember-tinted) row.
pub const EMBER_TEXT: Color32 = Color32::from_rgb(0xFF, 0xCF, 0xB4);
/// A picked row's background.
pub const PICKED: Color32 = Color32::from_rgb(0x3A, 0x24, 0x18);
pub const GOOD: Color32 = Color32::from_rgb(0x7F, 0xCF, 0x6A);
pub const GOOD_TEXT: Color32 = Color32::from_rgb(0xA6, 0xDD, 0x97);
pub const BAD: Color32 = Color32::from_rgb(0xFF, 0x8F, 0x7F);

const GEIST: &[u8] = include_bytes!("../../../Code/Framework/AzQtComponents/AzQtComponents/Components/Fonts/Geist/Geist-Regular.ttf");
const GEIST_MEDIUM: &[u8] = include_bytes!("../../../Code/Framework/AzQtComponents/AzQtComponents/Components/Fonts/Geist/Geist-Medium.ttf");
const GEIST_MONO: &[u8] = include_bytes!("../../../Code/Framework/AzQtComponents/AzQtComponents/Components/Fonts/Geist/GeistMono-Regular.ttf");

/// Geist for words, Geist Mono for code and numbers, egui's own fonts after them for anything Geist doesn't have
/// (arrows, symbols). "Geist Medium" is there for headings.
pub fn fonts() -> FontDefinitions {
    let mut f = FontDefinitions::default();
    f.font_data.insert("Geist".into(), std::sync::Arc::new(FontData::from_static(GEIST)));
    f.font_data.insert("Geist Medium".into(), std::sync::Arc::new(FontData::from_static(GEIST_MEDIUM)));
    f.font_data.insert("Geist Mono".into(), std::sync::Arc::new(FontData::from_static(GEIST_MONO)));
    f.families.entry(FontFamily::Proportional).or_default().insert(0, "Geist".into());
    f.families.entry(FontFamily::Monospace).or_default().insert(0, "Geist Mono".into());
    let mut medium = vec!["Geist Medium".to_string()];
    medium.extend(f.families.get(&FontFamily::Proportional).cloned().unwrap_or_default());
    f.families.insert(FontFamily::Name("Geist Medium".into()), medium);
    f
}

/// The colours and shapes of every widget.
pub fn visuals() -> egui::Visuals {
    let mut v = egui::Visuals::dark();
    v.panel_fill = BACK;
    v.window_fill = PANEL;
    v.window_stroke = Stroke::new(1.0, LINE);
    v.window_corner_radius = CornerRadius::same(14);
    v.menu_corner_radius = CornerRadius::same(10);
    v.extreme_bg_color = Color32::from_rgb(0x12, 0x10, 0x0F);
    v.faint_bg_color = CARD;
    v.code_bg_color = CARD;
    v.hyperlink_color = EMBER;
    v.warn_fg_color = Color32::from_rgb(0xF0, 0xC0, 0x6A);
    v.error_fg_color = BAD;
    v.selection.bg_fill = PICKED;
    v.selection.stroke = Stroke::new(1.0, EMBER_TEXT);
    v.override_text_color = None;
    let round = CornerRadius::same(8);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = PANEL;
    w.noninteractive.weak_bg_fill = PANEL;
    w.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    w.noninteractive.fg_stroke = Stroke::new(1.0, SOFT);
    w.noninteractive.corner_radius = round;
    w.inactive.bg_fill = RAISED;
    w.inactive.weak_bg_fill = RAISED;
    w.inactive.bg_stroke = Stroke::NONE;
    w.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    w.inactive.corner_radius = round;
    w.hovered.bg_fill = Color32::from_rgb(0x2E, 0x2A, 0x26);
    w.hovered.weak_bg_fill = Color32::from_rgb(0x2E, 0x2A, 0x26);
    w.hovered.bg_stroke = Stroke::new(1.0, LINE);
    w.hovered.fg_stroke = Stroke::new(1.5, TEXT);
    w.hovered.corner_radius = round;
    w.active.bg_fill = EMBER;
    w.active.weak_bg_fill = PICKED;
    w.active.bg_stroke = Stroke::new(1.0, EMBER);
    w.active.fg_stroke = Stroke::new(1.5, ON_EMBER);
    w.active.corner_radius = round;
    w.open.bg_fill = CARD;
    w.open.weak_bg_fill = CARD;
    w.open.bg_stroke = Stroke::new(1.0, LINE);
    w.open.fg_stroke = Stroke::new(1.0, TEXT);
    w.open.corner_radius = round;
    v
}

/// Puts Hearth's look on everything (call once, when the editor's window opens).
pub fn apply(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    ctx.all_styles_mut(|s| {
        s.visuals = visuals();
        s.spacing.item_spacing = egui::vec2(8.0, 6.0);
        s.spacing.button_padding = egui::vec2(12.0, 5.0);
        s.spacing.window_margin = egui::Margin::same(14);
        s.spacing.menu_margin = egui::Margin::same(8);
        s.spacing.interact_size.y = 26.0;
        use egui::{FontId, TextStyle};
        s.text_styles.insert(TextStyle::Body, FontId::proportional(13.5));
        s.text_styles.insert(TextStyle::Button, FontId::proportional(13.5));
        s.text_styles.insert(TextStyle::Small, FontId::proportional(11.0));
        s.text_styles.insert(TextStyle::Monospace, FontId::monospace(12.5));
        s.text_styles.insert(TextStyle::Heading, FontId::new(17.0, FontFamily::Name("Geist Medium".into())));
    });
}

/// A heading in Geist Medium.
pub fn heading(text: impl Into<String>, size: f32) -> egui::RichText {
    egui::RichText::new(text).family(FontFamily::Name("Geist Medium".into())).size(size).color(TEXT)
}

/// The main button: ember with dark words, round ends.
pub fn ember_button(text: &str) -> egui::Button<'static> {
    egui::Button::new(egui::RichText::new(text.to_string()).color(ON_EMBER).family(FontFamily::Name("Geist Medium".into()))).fill(EMBER).corner_radius(CornerRadius::same(20)).min_size(egui::vec2(0.0, 32.0))
}

/// A quiet button with a thin edge and round ends.
pub fn pill_button(text: &str) -> egui::Button<'static> {
    egui::Button::new(egui::RichText::new(text.to_string()).color(TEXT)).fill(Color32::TRANSPARENT).stroke(Stroke::new(1.0, LINE)).corner_radius(CornerRadius::same(20)).min_size(egui::vec2(0.0, 32.0))
}

/// A card: a rounded box on a panel.
/// What a card adds round what's in it (its margin and edge, both sides).
pub const CARD_EDGE: f32 = 30.0;

/// The width for what's in a card that sits beside a card `right` wide (what's in it), so the two together fill
/// `avail` exactly and nothing runs off the window's right edge (Dec 7: several windows were cut off).
pub fn beside(avail: f32, right: f32, spacing: f32) -> f32 {
    avail - right - 2.0 * CARD_EDGE - spacing
}

pub fn card() -> egui::Frame {
    egui::Frame::new().fill(PANEL).stroke(Stroke::new(1.0, Color32::from_rgb(0x26, 0x22, 0x1F))).corner_radius(CornerRadius::same(14)).inner_margin(egui::Margin::same(14))
}

/// A small chip: a word on a tinted, rounded background ("Build OK", "connected").
pub fn chip(ui: &mut egui::Ui, text: &str, colour: Color32) -> egui::Response {
    let fill = Color32::from_rgba_unmultiplied(colour.r(), colour.g(), colour.b(), 34);
    egui::Frame::new().fill(fill).corner_radius(CornerRadius::same(12)).inner_margin(egui::Margin::symmetric(9, 3)).show(ui, |ui| ui.label(egui::RichText::new(text).color(colour).small())).response
}

/// The flame tile: the ember square with the dark flame in it (the editor's and the Hub's corner).
pub fn flame_tile(ui: &mut egui::Ui, size: f32) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    flame_at(ui.painter(), r);
    resp
}

/// The flame tile drawn in a square (the splash's).
pub fn flame_at(p: &egui::Painter, r: egui::Rect) {
    let size = r.width();
    p.rect_filled(r, CornerRadius::same((size * 0.3).min(255.0) as u8), EMBER);
    let c = r.center();
    let k = size / 30.0;
    let pts: Vec<egui::Pos2> = [(0.0, -8.0), (5.0, -2.0), (5.5, 3.0), (3.0, 7.0), (0.0, 8.0), (-3.0, 7.0), (-5.5, 3.0), (-4.5, -1.0), (-2.0, -3.5)].iter().map(|(x, y)| c + egui::vec2(*x, *y) * k).collect();
    p.add(egui::Shape::convex_polygon(pts, ON_EMBER, Stroke::NONE));
}

/// A soft round glow (`colour` in the middle, fading to nothing at `radius`): the splash's ember light.
pub fn glow(p: &egui::Painter, c: egui::Pos2, radius: f32, colour: Color32) {
    // Rings fading as (1 - t)², so the light falls off softly.
    let (rings, n) = (10u32, 64u32);
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(c, colour);
    for ring in 1..=rings {
        let t = ring as f32 / rings as f32;
        let fade = (1.0 - t) * (1.0 - t);
        for i in 0..n {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            mesh.colored_vertex(c + egui::vec2(a.cos(), a.sin()) * radius * t, colour.gamma_multiply(fade));
        }
    }
    let at = |ring: u32, i: u32| 1 + (ring - 1) * n + i % n;
    for i in 0..n {
        mesh.add_triangle(0, at(1, i), at(1, i + 1));
    }
    for ring in 1..rings {
        for i in 0..n {
            mesh.add_triangle(at(ring, i), at(ring + 1, i), at(ring + 1, i + 1));
            mesh.add_triangle(at(ring, i), at(ring + 1, i + 1), at(ring, i + 1));
        }
    }
    p.add(egui::Shape::mesh(mesh));
}

/// The little drawn icons (drawn, not letters, so they never show as empty boxes in any font).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Move,
    Turn,
    Size,
    Search,
    Down,
    /// The outliner's: what a thing is.
    Lamp,
    Sun,
    Camera,
    Shape,
    Ground,
    Sparkle,
    Sound,
    Solid,
    Empty,
    /// The view's tools: choose (an arrow pointer) and paint (a brush).
    Pointer,
    Brush,
}

/// Draws an icon about `size` across, centred at `c`.
pub fn icon(p: &egui::Painter, c: egui::Pos2, size: f32, which: Icon, colour: Color32) {
    let k = size / 16.0;
    let st = Stroke::new(1.6 * k.max(0.8), colour);
    let v = |x: f32, y: f32| c + egui::vec2(x, y) * k;
    let head = |tip: egui::Pos2, from: egui::Pos2| {
        let d = (tip - from).normalized() * 3.5 * k;
        let n = d.rot90();
        p.line_segment([tip, tip - d + n], st);
        p.line_segment([tip, tip - d - n], st);
    };
    match which {
        Icon::Move => {
            for (x, y) in [(7.0, 0.0), (-7.0, 0.0), (0.0, 7.0), (0.0, -7.0)] {
                p.line_segment([c, v(x, y)], st);
                head(v(x, y), c);
            }
        }
        Icon::Turn => {
            let pts: Vec<egui::Pos2> = (0..=20).map(|i| {
                let a = (40.0 + i as f32 * 14.0_f32).to_radians();
                v(a.cos() * 6.0, -a.sin() * 6.0)
            }).collect();
            let (last, before) = (pts[pts.len() - 1], pts[pts.len() - 2]);
            p.add(egui::Shape::line(pts, st));
            head(last, before);
        }
        Icon::Size => {
            p.line_segment([v(-5.5, 5.5), v(5.5, -5.5)], st);
            head(v(5.5, -5.5), v(-5.5, 5.5));
            head(v(-5.5, 5.5), v(5.5, -5.5));
        }
        Icon::Search => {
            p.circle_stroke(v(-1.5, -1.5), 5.0 * k, st);
            p.line_segment([v(2.2, 2.2), v(6.5, 6.5)], st);
        }
        Icon::Down => {
            p.line_segment([v(-4.5, -2.0), v(0.0, 2.5)], st);
            p.line_segment([v(0.0, 2.5), v(4.5, -2.0)], st);
        }
        Icon::Lamp => {
            p.circle_stroke(v(0.0, -1.5), 4.5 * k, st);
            p.line_segment([v(-2.0, 5.0), v(2.0, 5.0)], st);
        }
        Icon::Sun => {
            p.circle_stroke(c, 3.0 * k, st);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                p.line_segment([v(a.cos() * 5.0, a.sin() * 5.0), v(a.cos() * 7.0, a.sin() * 7.0)], st);
            }
        }
        Icon::Camera => {
            p.rect_stroke(egui::Rect::from_min_max(v(-6.5, -3.5), v(2.5, 3.5)), CornerRadius::same(2), st, egui::StrokeKind::Middle);
            p.add(egui::Shape::convex_polygon(vec![v(3.5, 0.0), v(7.0, -3.0), v(7.0, 3.0)], Color32::TRANSPARENT, st));
        }
        Icon::Shape => {
            p.add(egui::Shape::convex_polygon(vec![v(0.0, -6.5), v(6.0, -3.0), v(6.0, 3.5), v(0.0, 7.0), v(-6.0, 3.5), v(-6.0, -3.0)], Color32::TRANSPARENT, st));
            p.line_segment([v(-6.0, -3.0), v(0.0, 0.5)], st);
            p.line_segment([v(6.0, -3.0), v(0.0, 0.5)], st);
            p.line_segment([v(0.0, 0.5), v(0.0, 7.0)], st);
        }
        Icon::Ground => {
            for y in [-3.0, 0.5, 4.0] {
                p.line_segment([v(-6.5, y), v(6.5, y)], st);
            }
        }
        Icon::Sparkle => {
            p.line_segment([v(0.0, -6.5), v(0.0, 6.5)], st);
            p.line_segment([v(-6.5, 0.0), v(6.5, 0.0)], st);
            p.line_segment([v(-3.5, -3.5), v(3.5, 3.5)], st);
            p.line_segment([v(3.5, -3.5), v(-3.5, 3.5)], st);
        }
        Icon::Sound => {
            p.add(egui::Shape::convex_polygon(vec![v(-6.0, -2.0), v(-3.0, -2.0), v(1.0, -5.5), v(1.0, 5.5), v(-3.0, 2.0), v(-6.0, 2.0)], Color32::TRANSPARENT, st));
            p.line_segment([v(3.5, -2.5), v(3.5, 2.5)], st);
            p.line_segment([v(6.0, -4.5), v(6.0, 4.5)], st);
        }
        Icon::Solid => {
            p.add(egui::Shape::convex_polygon(vec![v(0.0, -6.0), v(6.0, 0.0), v(0.0, 6.0), v(-6.0, 0.0)], Color32::TRANSPARENT, st));
        }
        Icon::Empty => {
            p.circle_stroke(c, 4.5 * k, st);
        }
        Icon::Pointer => {
            p.add(egui::Shape::convex_polygon(vec![v(-5.0, -6.5), v(5.0, 1.0), v(0.5, 1.5), v(-1.5, 6.0)], Color32::TRANSPARENT, st));
        }
        Icon::Brush => {
            p.line_segment([v(6.0, -6.0), v(-0.5, 0.5)], st);
            p.add(egui::Shape::convex_polygon(vec![v(-1.0, 0.0), v(0.0, 1.0), v(-3.0, 6.5), v(-6.5, 6.5), v(-6.5, 3.0)], Color32::TRANSPARENT, st));
        }
    }
}

/// The approved slider: a thin track, filled in ember up to a small round knob (drag or click it; arrow keys move
/// it when it has focus, and focus shows as a ring). Changed when the value changed.
pub fn track(ui: &mut egui::Ui, v: &mut f32, range: std::ops::RangeInclusive<f32>) -> egui::Response {
    let (lo, hi) = (*range.start(), *range.end());
    let (rect, mut resp) = ui.allocate_exact_size(egui::vec2(ui.available_width().max(40.0), 18.0), egui::Sense::click_and_drag());
    let span = (hi - lo).max(f32::EPSILON);
    let (x0, x1) = (rect.left() + 6.0, rect.right() - 6.0);
    let before = *v;
    if let Some(p) = resp.interact_pointer_pos() {
        if resp.dragged() || resp.clicked() {
            resp.request_focus();
            *v = lo + ((p.x - x0) / (x1 - x0)).clamp(0.0, 1.0) * span;
        }
    }
    if resp.has_focus() {
        let step = span / 50.0;
        let (left, right) = ui.input(|i| (i.key_pressed(egui::Key::ArrowLeft), i.key_pressed(egui::Key::ArrowRight)));
        if left {
            *v -= step;
        }
        if right {
            *v += step;
        }
    }
    *v = v.clamp(lo, hi);
    if (*v - before).abs() > f32::EPSILON {
        resp.mark_changed();
    }
    let t = (*v - lo) / span;
    let x = x0 + t * (x1 - x0);
    let y = rect.center().y;
    let p = ui.painter();
    p.rect_filled(egui::Rect::from_min_max(egui::pos2(x0, y - 2.0), egui::pos2(x1, y + 2.0)), CornerRadius::same(2), Color32::from_rgb(0x2C, 0x28, 0x24));
    p.rect_filled(egui::Rect::from_min_max(egui::pos2(x0, y - 2.0), egui::pos2(x, y + 2.0)), CornerRadius::same(2), EMBER);
    if resp.has_focus() {
        p.circle_stroke(egui::pos2(x, y), 10.0, Stroke::new(1.5, EMBER_TEXT));
    }
    p.circle_filled(egui::pos2(x, y), 6.5, EMBER_TEXT);
    p.circle_filled(egui::pos2(x, y), 4.5, EMBER);
    resp
}

/// A setting with its value in a chip on the right and the approved slider under it; true when it changed.
pub fn setting_slider(ui: &mut egui::Ui, name: &str, v: &mut f32, range: std::ops::RangeInclusive<f32>, show: impl Fn(f32) -> String) -> bool {
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(name).color(SOFT));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let g = ui.painter().layout_no_wrap(show(*v), egui::FontId::monospace(11.5), TEXT);
            let (r, _) = ui.allocate_exact_size(g.size() + egui::vec2(14.0, 6.0), egui::Sense::hover());
            ui.painter().rect_filled(r, CornerRadius::same(5), RAISED);
            ui.painter().galley(r.min + egui::vec2(7.0, 3.0), g, TEXT);
        });
    });
    track(ui, v, range).changed()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_cards_side_by_side_fill_the_window_exactly() {
        let (avail, right, gap) = (1200.0, 380.0, 8.0);
        let left = beside(avail, right, gap);
        assert_eq!(left + CARD_EDGE + gap + right + CARD_EDGE, avail, "nothing runs off the right edge");
        assert_eq!(CARD_EDGE, 2.0 * (14.0 + 1.0), "a card's margin and edge, both sides");
    }

    #[test]
    fn hearths_look_loads_its_fonts_and_colours() {
        let f = fonts();
        assert!(f.font_data.contains_key("Geist") && f.font_data.contains_key("Geist Mono"));
        assert_eq!(f.families[&FontFamily::Proportional][0], "Geist");
        assert_eq!(f.families[&FontFamily::Monospace][0], "Geist Mono");
        assert!(GEIST.len() > 10_000 && GEIST[..4] == [0, 1, 0, 0], "a real font, not a placeholder");
        let v = visuals();
        assert_eq!((v.panel_fill, v.window_fill, v.widgets.active.bg_fill), (BACK, PANEL, EMBER));
        // Everything draws with it.
        let ctx = egui::Context::default();
        apply(&ctx);
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            flame_tile(ui, 30.0);
            ui.label(heading("Hearth Engine", 22.0));
            ui.add(ember_button("Open editor"));
            ui.add(pill_button("Build"));
            chip(ui, "Build OK", GOOD);
            for i in [Icon::Move, Icon::Turn, Icon::Size, Icon::Search, Icon::Down, Icon::Lamp, Icon::Sun, Icon::Camera, Icon::Shape, Icon::Ground, Icon::Sparkle, Icon::Sound, Icon::Solid, Icon::Empty, Icon::Pointer, Icon::Brush] {
                icon(ui.painter(), egui::pos2(20.0, 20.0), 16.0, i, TEXT);
            }
            card().show(ui, |ui| ui.monospace("60 fps"));
        });
        out.textures_delta.clear();
    }
}
