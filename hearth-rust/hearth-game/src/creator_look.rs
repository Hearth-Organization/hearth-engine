//! The creator's look: the Honey Select-style design the owner approved (Dec 18, 2026; hearth-workspace
//! `anime-game/mockups/2026-12-18-creator-redesign`). An icon rail, a glass panel with picture grids and sliders, a
//! top bar (name, undo, redo, random, reset, save card) and a turntable dock under the character.

use std::path::{Path, PathBuf};

use egui::{Align2, Color32, CornerRadius, FontFamily, FontId, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Vec2, pos2, vec2};
use hearth_charmaker::{colors, face, shape};
use hearth_world::World;

use super::{Creator, Tab, label, thumb};

const PINK: Color32 = Color32::from_rgb(255, 111, 174);
const PURPLE: Color32 = Color32::from_rgb(200, 107, 255);
const INK: Color32 = Color32::from_rgb(244, 238, 251);
const SOFT: Color32 = Color32::from_rgb(230, 222, 243);
const DIM: Color32 = Color32::from_rgb(169, 159, 191);
const CARD: Color32 = Color32::from_rgb(42, 36, 64);

fn glass() -> Color32 {
    Color32::from_rgba_unmultiplied(18, 14, 30, 219)
}
fn line() -> Color32 {
    Color32::from_rgba_unmultiplied(255, 255, 255, 20)
}
fn faint() -> Color32 {
    Color32::from_rgba_unmultiplied(255, 255, 255, 14)
}

/// Inter in four weights.
#[derive(Clone, Copy)]
enum W {
    Regular,
    Semi,
    Bold,
    Black,
}

fn font(size: f32, w: W) -> FontId {
    let name = match w {
        W::Regular => return FontId::new(size, FontFamily::Proportional),
        W::Semi => "inter-semi",
        W::Bold => "inter-bold",
        W::Black => "inter-black",
    };
    FontId::new(size, FontFamily::Name(name.into()))
}

/// Puts Inter in (once).
fn fonts(ctx: &egui::Context) {
    let mut defs = egui::FontDefinitions::default();
    let add = |defs: &mut egui::FontDefinitions, key: &str, bytes: &'static [u8]| {
        defs.font_data.insert(key.into(), std::sync::Arc::new(egui::FontData::from_static(bytes)));
    };
    add(&mut defs, "inter", include_bytes!("../assets/fonts/Inter-Regular.otf"));
    add(&mut defs, "inter-semi", include_bytes!("../assets/fonts/Inter-SemiBold.otf"));
    add(&mut defs, "inter-bold", include_bytes!("../assets/fonts/Inter-Bold.otf"));
    add(&mut defs, "inter-black", include_bytes!("../assets/fonts/Inter-ExtraBold.otf"));
    let fallback: Vec<String> = defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let mut prop = vec!["inter".to_string()];
    prop.extend(fallback.iter().cloned());
    defs.families.insert(FontFamily::Proportional, prop);
    for k in ["inter-semi", "inter-bold", "inter-black"] {
        let mut list = vec![k.to_string()];
        list.extend(fallback.iter().cloned());
        defs.families.insert(FontFamily::Name(k.into()), list);
    }
    ctx.set_fonts(defs);
}

// ---------- drawing helpers ----------

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()), m(a.a(), b.a()))
}

/// A rounded rectangle filled with a colour that changes across it (a gradient).
fn rounded(painter: &egui::Painter, rect: Rect, r: f32, color_at: impl Fn(Pos2) -> Color32) {
    let r = r.min(rect.width() * 0.5).min(rect.height() * 0.5);
    let mut pts = Vec::new();
    let corners = [(rect.right_bottom() + vec2(-r, -r), 0.0), (rect.left_bottom() + vec2(r, -r), 90.0), (rect.left_top() + vec2(r, r), 180.0), (rect.right_top() + vec2(-r, r), 270.0)];
    for (c, start) in corners {
        for i in 0..=6 {
            let a = (start + i as f32 * 15.0_f32).to_radians();
            pts.push(c + vec2(a.cos(), a.sin()) * r);
        }
    }
    let mut mesh = egui::epaint::Mesh::default();
    let center = rect.center();
    mesh.colored_vertex(center, color_at(center));
    for p in &pts {
        mesh.colored_vertex(*p, color_at(*p));
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// The pink-to-purple fill of things that are on, with its glow.
fn accent(painter: &egui::Painter, rect: Rect, r: f32, glow: bool) {
    if glow {
        let shadow = egui::epaint::Shadow { offset: [0, 5], blur: 16, spread: 0, color: Color32::from_rgba_unmultiplied(255, 111, 174, 80) };
        painter.add(shadow.as_shape(rect, CornerRadius::same(r as u8)));
    }
    let (l, w) = (rect.left(), rect.width().max(1.0));
    rounded(painter, rect, r, |p| lerp_color(PINK, PURPLE, (p.x - l) / w));
}

/// A dark glass panel.
fn panel(painter: &egui::Painter, rect: Rect, r: f32) {
    let shadow = egui::epaint::Shadow { offset: [0, 10], blur: 30, spread: 0, color: Color32::from_black_alpha(60) };
    painter.add(shadow.as_shape(rect, CornerRadius::same(r as u8)));
    painter.rect_filled(rect, r, glass());
    painter.rect_stroke(rect, r, Stroke::new(1.0, line()), StrokeKind::Inside);
}

#[derive(Clone, Copy, PartialEq)]
enum Icon {
    Race,
    Body,
    Face,
    Hair,
    Outfit,
    Colours,
    Cards,
    Mods,
    Undo,
    Redo,
    Dice,
    Reset,
    Check,
    Left,
    Right,
    Spin,
    Search,
    Pencil,
}

/// Line icons drawn on a 24-point grid.
fn icon(painter: &egui::Painter, kind: Icon, rect: Rect, color: Color32, width: f32) {
    let s = rect.width() / 24.0;
    let p = |x: f32, y: f32| rect.min + vec2(x, y) * s;
    let st = Stroke::new(width, color);
    let poly = |pts: &[(f32, f32)]| painter.add(egui::Shape::line(pts.iter().map(|&(x, y)| p(x, y)).collect(), st));
    let circle = |x: f32, y: f32, r: f32| painter.circle_stroke(p(x, y), r * s, st);
    let dot = |x: f32, y: f32, r: f32| painter.circle_filled(p(x, y), r * s, color);
    let arc = |x: f32, y: f32, r: f32, a0: f32, a1: f32| {
        let pts: Vec<Pos2> = (0..=20).map(|i| {
            let a = (a0 + (a1 - a0) * i as f32 / 20.0).to_radians();
            p(x + r * a.cos(), y + r * a.sin())
        }).collect();
        painter.add(egui::Shape::line(pts, st));
    };
    let curve = |a: (f32, f32), b: (f32, f32), c: (f32, f32), d: (f32, f32)| {
        painter.add(egui::epaint::CubicBezierShape::from_points_stroke([p(a.0, a.1), p(b.0, b.1), p(c.0, c.1), p(d.0, d.1)], false, Color32::TRANSPARENT, st));
    };
    match kind {
        Icon::Race => {
            // a head with horns
            circle(12.0, 14.0, 6.5);
            poly(&[(7.4, 9.6), (4.6, 7.0), (4.4, 3.2)]);
            poly(&[(16.6, 9.6), (19.4, 7.0), (19.6, 3.2)]);
            dot(9.7, 13.4, 1.0);
            dot(14.3, 13.4, 1.0);
        }
        Icon::Body => {
            circle(12.0, 4.5, 2.5);
            poly(&[(12.0, 8.0), (12.0, 15.0)]);
            poly(&[(9.0, 21.0), (12.0, 15.0), (15.0, 21.0)]);
            poly(&[(6.0, 10.5), (12.0, 9.5), (18.0, 10.5)]);
        }
        Icon::Face => {
            circle(12.0, 12.0, 8.5);
            dot(9.0, 10.5, 1.0);
            dot(15.0, 10.5, 1.0);
            curve((9.0, 15.0), (10.5, 16.4), (13.5, 16.4), (15.0, 15.0));
        }
        Icon::Hair => {
            curve((5.0, 20.0), (3.6, 13.0), (5.5, 6.0), (12.0, 6.0));
            curve((12.0, 6.0), (18.5, 6.0), (20.4, 13.0), (19.0, 20.0));
            curve((8.0, 9.0), (10.0, 12.0), (14.0, 12.0), (17.0, 10.0));
            curve((12.0, 6.0), (11.0, 9.0), (9.0, 11.0), (6.0, 12.0));
        }
        Icon::Outfit => {
            poly(&[(8.0, 3.0), (12.0, 6.0), (16.0, 3.0), (20.0, 7.0), (17.0, 10.0), (17.0, 21.0), (7.0, 21.0), (7.0, 10.0), (4.0, 7.0), (8.0, 3.0)]);
        }
        Icon::Colours => {
            curve((12.0, 3.0), (5.0, 3.0), (3.0, 8.0), (3.0, 12.0));
            curve((3.0, 12.0), (3.0, 17.0), (7.0, 21.0), (12.0, 21.0));
            curve((12.0, 21.0), (14.5, 21.0), (14.0, 17.0), (15.5, 16.0));
            curve((15.5, 16.0), (17.5, 15.0), (21.0, 15.5), (21.0, 11.0));
            curve((21.0, 11.0), (21.0, 6.5), (17.0, 3.0), (12.0, 3.0));
            dot(7.5, 11.0, 1.2);
            dot(10.0, 7.0, 1.2);
            dot(15.0, 7.5, 1.2);
        }
        Icon::Cards => {
            painter.rect_stroke(Rect::from_min_max(p(4.0, 3.0), p(20.0, 21.0)), 2.0 * s, st, StrokeKind::Middle);
            poly(&[(8.0, 3.0), (8.0, 9.0), (16.0, 9.0), (16.0, 3.0)]);
            poly(&[(8.0, 21.0), (8.0, 15.0), (16.0, 15.0), (16.0, 21.0)]);
        }
        Icon::Mods => {
            poly(&[(4.0, 7.0), (14.0, 7.0)]);
            poly(&[(18.0, 7.0), (20.0, 7.0)]);
            poly(&[(4.0, 17.0), (8.0, 17.0)]);
            poly(&[(12.0, 17.0), (20.0, 17.0)]);
            circle(16.0, 7.0, 2.0);
            circle(10.0, 17.0, 2.0);
        }
        Icon::Undo => {
            poly(&[(9.0, 14.0), (4.0, 9.0), (9.0, 4.0)]);
            poly(&[(4.0, 9.0), (14.0, 9.0)]);
            arc(14.0, 15.0, 6.0, -90.0, 90.0);
            poly(&[(14.0, 21.0), (11.0, 21.0)]);
        }
        Icon::Redo => {
            poly(&[(15.0, 14.0), (20.0, 9.0), (15.0, 4.0)]);
            poly(&[(20.0, 9.0), (10.0, 9.0)]);
            arc(10.0, 15.0, 6.0, 90.0, 270.0);
            poly(&[(10.0, 21.0), (13.0, 21.0)]);
        }
        Icon::Dice => {
            painter.rect_stroke(Rect::from_min_max(p(3.0, 3.0), p(21.0, 21.0)), 4.0 * s, st, StrokeKind::Middle);
            dot(8.0, 8.0, 1.4);
            dot(12.0, 12.0, 1.4);
            dot(16.0, 16.0, 1.4);
        }
        Icon::Reset => {
            arc(12.0, 12.0, 9.0, 200.0, 520.0);
            poly(&[(3.0, 3.0), (3.0, 8.0), (8.0, 8.0)]);
        }
        Icon::Check => {
            poly(&[(5.0, 12.0), (10.0, 17.0), (19.0, 7.0)]);
        }
        Icon::Left => {
            poly(&[(15.0, 6.0), (9.0, 12.0), (15.0, 18.0)]);
        }
        Icon::Right => {
            poly(&[(9.0, 6.0), (15.0, 12.0), (9.0, 18.0)]);
        }
        Icon::Spin => {
            arc(12.0, 12.0, 9.0, -40.0, 270.0);
            poly(&[(21.0, 4.0), (21.0, 9.0), (16.0, 9.0)]);
        }
        Icon::Search => {
            circle(11.0, 11.0, 6.0);
            poly(&[(20.0, 20.0), (16.0, 16.0)]);
        }
        Icon::Pencil => {
            poly(&[(4.0, 20.0), (5.0, 15.5), (16.0, 4.5), (19.5, 8.0), (8.5, 19.0), (4.0, 20.0)]);
        }
    }
}

// ---------- widgets ----------

/// A pill tab: pink-purple when on.
fn pill(ui: &mut egui::Ui, text: &str, on: bool) -> Response {
    pill_padded(ui, text, on, 26.0)
}

fn pill_padded(ui: &mut egui::Ui, text: &str, on: bool, pad: f32) -> Response {
    let galley = ui.painter().layout_no_wrap(text.into(), font(12.5, W::Semi), INK);
    let size = vec2(galley.size().x + pad, 31.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let painter = ui.painter();
    if on {
        accent(painter, rect, 15.5, true);
    } else {
        painter.rect_filled(rect, 15.5, if resp.hovered() { Color32::from_rgba_unmultiplied(255, 255, 255, 24) } else { faint() });
        painter.rect_stroke(rect, 15.5, Stroke::new(1.0, line()), StrokeKind::Inside);
    }
    painter.text(rect.center(), Align2::CENTER_CENTER, text, font(12.5, W::Semi), if on { Color32::WHITE } else { DIM });
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A plain or pink button filling `rect`, with an optional icon.
fn button_at(ui: &mut egui::Ui, rect: Rect, id: &str, text: &str, ic: Option<Icon>, primary: bool, enabled: bool) -> Response {
    let resp = ui.interact(rect, ui.scope_id().with(id), if enabled { Sense::click() } else { Sense::hover() });
    let painter = ui.painter();
    let r = 12.0_f32.min(rect.height() * 0.32);
    if primary {
        accent(painter, rect, r, true);
    } else {
        painter.rect_filled(rect, r, if resp.hovered() && enabled { Color32::from_rgba_unmultiplied(255, 255, 255, 26) } else { Color32::from_rgba_unmultiplied(255, 255, 255, 15) });
        painter.rect_stroke(rect, r, Stroke::new(1.0, line()), StrokeKind::Inside);
    }
    let color = if !enabled { Color32::from_rgba_unmultiplied(244, 238, 251, 70) } else { INK };
    let f = font(13.0, W::Semi);
    let tw = if text.is_empty() { 0.0 } else { painter.layout_no_wrap(text.into(), f.clone(), color).size().x };
    let iw = if ic.is_some() { 19.0 } else { 0.0 };
    let gap = if ic.is_some() && !text.is_empty() { 8.0 } else { 0.0 };
    let x0 = rect.center().x - (tw + iw + gap) * 0.5;
    if let Some(k) = ic {
        icon(painter, k, Rect::from_min_size(pos2(x0, rect.center().y - 9.5), vec2(19.0, 19.0)), color, 1.9);
    }
    if !text.is_empty() {
        painter.text(pos2(x0 + iw + gap, rect.center().y), Align2::LEFT_CENTER, text, f, color);
    }
    if enabled { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp }
}

/// A section heading in small spaced capitals, with optional words on the right.
fn heading(ui: &mut egui::Ui, text: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
    let spaced: String = text.to_uppercase().chars().flat_map(|c| [c, '\u{200A}']).collect();
    ui.painter().text(pos2(rect.left(), rect.top() + 9.0), Align2::LEFT_CENTER, spaced, font(11.0, W::Bold), DIM);
}

/// A slider row: name, track, value box, reset arrow (when changed). True when a change is let go of.
fn slider_row(ui: &mut egui::Ui, id: &str, name: &str, v: &mut f32, lo: f32, hi: f32, default: f32) -> bool {
    let w = ui.available_width();
    let (row, _) = ui.allocate_exact_size(vec2(w, 34.0), Sense::hover());
    let painter = ui.painter().clone();
    painter.text(pos2(row.left(), row.center().y), Align2::LEFT_CENTER, name, font(13.0, W::Regular), SOFT);
    let track = Rect::from_min_max(pos2(row.left() + 114.0, row.center().y - 3.0), pos2(row.right() - 86.0, row.center().y + 3.0));
    let hit = track.expand2(vec2(8.0, 12.0));
    let resp = ui.interact(hit, ui.scope_id().with(("slider", id)), Sense::click_and_drag());
    let mut done = false;
    if let Some(p) = resp.interact_pointer_pos() {
        if resp.dragged() || resp.clicked() || resp.drag_started() {
            let t = ((p.x - track.left()) / track.width()).clamp(0.0, 1.0);
            *v = lo + (hi - lo) * t;
        }
    }
    if resp.drag_stopped() || resp.clicked() {
        done = true;
    }
    let t = ((*v - lo) / (hi - lo)).clamp(0.0, 1.0);
    painter.rect_filled(track, 3.0, Color32::from_rgba_unmultiplied(255, 255, 255, 26));
    let mid_t = ((default - lo) / (hi - lo)).clamp(0.0, 1.0);
    let mx = track.left() + track.width() * mid_t;
    painter.rect_filled(Rect::from_min_max(pos2(mx - 1.0, track.top() - 3.0), pos2(mx + 1.0, track.bottom() + 3.0)), 1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 64));
    let fill = Rect::from_min_max(track.min, pos2(track.left() + track.width() * t, track.bottom()));
    if fill.width() > 1.0 {
        let (l, fw) = (fill.left(), fill.width().max(1.0));
        rounded(&painter, fill, 3.0, |p| lerp_color(PURPLE, PINK, (p.x - l) / fw));
    }
    let knob = pos2(track.left() + track.width() * t, track.center().y);
    painter.circle_filled(knob, 12.0, Color32::from_rgba_unmultiplied(255, 111, 174, if resp.hovered() || resp.dragged() { 120 } else { 90 }));
    painter.circle_filled(knob, 8.0, Color32::WHITE);
    let vbox = Rect::from_min_size(pos2(row.right() - 76.0, row.center().y - 11.0), vec2(50.0, 22.0));
    painter.rect_filled(vbox, 8.0, faint());
    painter.text(vbox.center(), Align2::CENTER_CENTER, format!("{:.2}", v), font(12.0, W::Regular), INK);
    if (*v - default).abs() > 0.005 {
        let r = Rect::from_center_size(pos2(row.right() - 8.0, row.center().y), vec2(15.0, 15.0));
        let back = ui.interact(r.expand(3.0), ui.scope_id().with(("reset", id)), Sense::click()).on_hover_text("Back to as made");
        icon(&painter, Icon::Reset, r, if back.hovered() { Color32::WHITE } else { PINK }, 1.6);
        if back.clicked() {
            *v = default;
            done = true;
        }
    }
    done
}

/// A picture card for a grid. `None` picture: a striped "Her own"-style card with the name in the middle.
fn picture_card(ui: &mut egui::Ui, size: Vec2, pic: Option<&egui::TextureHandle>, name: &str, on: bool, plain: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let painter = ui.painter();
    if on {
        let shadow = egui::epaint::Shadow { offset: [0, 6], blur: 20, spread: 0, color: Color32::from_rgba_unmultiplied(255, 111, 174, 90) };
        painter.add(shadow.as_shape(rect, CornerRadius::same(14)));
    }
    painter.rect_filled(rect, 14.0, CARD);
    match (pic, plain) {
        (Some(tex), _) => {
            let img_size = tex.size_vec2();
            // cover the card, top kept (heads stay in)
            let scale = (rect.width() / img_size.x).max(rect.height() / img_size.y);
            let shown = vec2(rect.width() / (img_size.x * scale), rect.height() / (img_size.y * scale));
            let uv = Rect::from_min_max(pos2((1.0 - shown.x) * 0.5, 0.0), pos2((1.0 + shown.x) * 0.5, shown.y));
            egui::Image::new((tex.id(), rect.size())).uv(uv).corner_radius(14.0).paint_at(ui, rect);
        }
        (None, true) => {
            // stripes
            let clip = painter.with_clip_rect(rect.shrink(1.0));
            let mut x = rect.left() - rect.height();
            while x < rect.right() {
                clip.add(egui::Shape::convex_polygon(vec![pos2(x, rect.bottom()), pos2(x + 8.0, rect.bottom()), pos2(x + 8.0 + rect.height(), rect.top()), pos2(x + rect.height(), rect.top())], Color32::from_rgb(46, 39, 71), Stroke::NONE));
                x += 16.0;
            }
            painter.text(rect.center(), Align2::CENTER_CENTER, name, font(12.0, W::Regular), DIM);
        }
        (None, false) => {
            painter.text(rect.center() - vec2(0.0, 8.0), Align2::CENTER_CENTER, name.chars().last().map(|c| c.to_string()).unwrap_or_default(), font(30.0, W::Black), Color32::from_rgba_unmultiplied(255, 255, 255, 40));
        }
    }
    if !plain {
        let fade = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 36.0), rect.max);
        let (top, h) = (fade.top(), fade.height());
        rounded(painter, fade, 14.0, |p| lerp_color(Color32::from_rgba_unmultiplied(10, 8, 18, 0), Color32::from_rgba_unmultiplied(10, 8, 18, 230), ((p.y - top) / h) * 1.4));
        if rect.width() < 70.0 {
            painter.text(pos2(rect.center().x, rect.bottom() - 10.0), Align2::CENTER_CENTER, name, font(10.0, W::Semi), INK);
        } else {
            painter.text(pos2(rect.left() + 8.0, rect.bottom() - 10.0), Align2::LEFT_CENTER, name, font(11.5, W::Semi), INK);
        }
    }
    let edge = if on { Stroke::new(2.0, PINK) } else if resp.hovered() { Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 70)) } else { Stroke::new(1.0, line()) };
    painter.rect_stroke(rect, 14.0, edge, StrokeKind::Inside);
    if on {
        let c = pos2(rect.right() - 18.0, rect.top() + 18.0);
        painter.circle_filled(c, 11.0, PINK);
        icon(painter, Icon::Check, Rect::from_center_size(c, vec2(14.0, 14.0)), Color32::WHITE, 2.2);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A grid of cards, `cols` across.
fn grid<T>(ui: &mut egui::Ui, cols: usize, card_h: f32, items: &[T], mut each: impl FnMut(&mut egui::Ui, Vec2, &T)) {
    let gap = 10.0;
    let w = ((ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32).floor();
    for row in items.chunks(cols) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for it in row {
                each(ui, vec2(w, card_h.max(0.0)), it);
            }
        });
        ui.add_space(gap - ui.spacing().item_spacing.y);
    }
}

// ---------- the pictures for options ----------

/// Where an option's picture is: beside a pack's .vrm, or made by the thumbs tool for presets.
pub fn picture_path(kind: &str, key: &str, base: &Path) -> PathBuf {
    match key.strip_prefix("file:") {
        Some(p) => PathBuf::from(p).with_extension("png"),
        None => {
            let stem = base.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            PathBuf::from("creator-thumbs").join(stem).join(format!("{kind}-{key}.png"))
        }
    }
}

fn pack_of(p: &Path) -> String {
    // mods/<pack>/creator/<kind>/<file>
    let parts: Vec<String> = p.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect();
    parts.iter().position(|s| s == "creator").and_then(|i| i.checked_sub(1)).and_then(|i| parts.get(i).cloned()).unwrap_or_default()
}

fn nice_name(p: &Path, kind: &str) -> String {
    let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    match stem.strip_prefix("AvatarSample_") {
        Some(x) => format!("{kind} {x}"),
        None => label(&stem.replace('-', " ")),
    }
}

// ---------- the screen ----------

pub fn layer(ui: &mut egui::Ui, world: &mut World) {
    let Some(c) = world.resource_mut::<Creator>() else { return };
    if c.hide_ui {
        return;
    }
    // once per interface (a screenshot tool makes a new one each time)
    let marker = ui.ctx().viewport_id().0.with("hearth creator fonts");
    if !ui.ctx().data(|d| d.get_temp::<bool>(marker).unwrap_or(false)) {
        fonts(ui.ctx());
        ui.ctx().data_mut(|d| d.insert_temp(marker, true));
        // pictures loaded into an earlier interface don't exist in this one
        c.thumbs.clear();
        c.fonts_set = true;
    }
    let screen = ui.max_rect();
    let now = ui.input(|i| i.time);
    let rail = Rect::from_min_max(screen.min + vec2(16.0, 16.0), pos2(screen.left() + 92.0, screen.bottom() - 16.0));
    let side = Rect::from_min_max(pos2(screen.left() + 104.0, screen.top() + 16.0), pos2(screen.left() + 514.0, screen.bottom() - 16.0));
    let view = Rect::from_min_max(pos2(side.right() + 16.0, screen.top()), screen.max);

    // drag to turn, scroll to zoom (underneath everything else)
    let drag = ui.interact(view, ui.scope_id().with("creator view"), Sense::drag());
    if drag.dragged() {
        c.spin += drag.drag_delta().x * 0.01;
        c.spin_to = c.spin;
        c.spinning = false;
    }
    if drag.hovered() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll != 0.0 {
            c.zoom_to = (c.zoom_to + scroll * 0.002).clamp(0.0, 1.0);
        }
    }
    // soft light on the floor under her (whole body only)
    let floor = (1.0 - c.zoom * 3.0).clamp(0.0, 1.0);
    if floor > 0.0 {
        let center = pos2(view.center().x, screen.bottom() - 35.0);
        for i in 0..14 {
            let k = 1.0 - i as f32 / 14.0;
            let a = (6.0 * floor * (1.0 - k).max(0.15)) as u8;
            let r = vec2(260.0, 40.0) * k;
            painter_ellipse(ui.painter(), center, r, Color32::from_rgba_unmultiplied(255, 150, 210, a));
        }
    }

    let mut changed = false;
    rail_ui(ui, c, rail);
    side_ui(ui, c, side, &mut changed);
    top_ui(ui, c, Rect::from_min_max(pos2(view.left(), screen.top() + 16.0), pos2(screen.right() - 16.0, screen.top() + 66.0)));
    dock_ui(ui, c, view, screen);
    ui.painter().text(pos2(screen.right() - 24.0, screen.bottom() - 36.0), Align2::RIGHT_CENTER, "Drag to turn \u{00B7} scroll to zoom", font(12.0, W::Regular), Color32::from_rgba_unmultiplied(255, 255, 255, 115));

    // what the last save or load said, for a few seconds
    if c.said != c.said_shown {
        c.said_shown = c.said.clone();
        c.said_at = now;
    }
    if !c.said.is_empty() && now - c.said_at < 4.0 {
        let f = font(13.0, W::Semi);
        let w = ui.painter().layout_no_wrap(c.said.clone(), f.clone(), INK).size().x + 32.0;
        let r = Rect::from_center_size(pos2(view.center().x, screen.top() + 96.0), vec2(w, 36.0));
        panel(ui.painter(), r, 12.0);
        ui.painter().text(r.center(), Align2::CENTER_CENTER, c.said.clone(), f, INK);
    }

    if changed {
        c.dirty = true;
    }
    // undo: a step once a change is let go of (sliders while dragging aren't steps yet; renaming isn't one)
    if !ui.input(|i| i.pointer.any_down()) {
        let mut now_c = c.character();
        now_c.name.clear();
        if c.last.as_ref() != Some(&now_c) {
            if let Some(prev) = c.last.take() {
                c.undo.push(prev);
                if c.undo.len() > 100 {
                    c.undo.remove(0);
                }
                if !c.stepping {
                    c.redo.clear();
                }
            }
            c.last = Some(now_c);
        }
        c.stepping = false;
    }
}

fn painter_ellipse(painter: &egui::Painter, c: Pos2, r: Vec2, color: Color32) {
    let pts: Vec<Pos2> = (0..40).map(|i| {
        let a = i as f32 / 40.0 * std::f32::consts::TAU;
        c + vec2(a.cos() * r.x, a.sin() * r.y)
    }).collect();
    painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
}

fn rail_ui(ui: &mut egui::Ui, c: &mut Creator, rect: Rect) {
    panel(ui.painter(), rect, 22.0);
    let logo = Rect::from_center_size(pos2(rect.center().x, rect.top() + 36.0), vec2(44.0, 44.0));
    accent(ui.painter(), logo, 14.0, true);
    ui.painter().text(logo.center(), Align2::CENTER_CENTER, "HE", font(15.0, W::Black), Color32::WHITE);
    let items = [(Tab::Race, Icon::Race, "Race"), (Tab::Body, Icon::Body, "Body"), (Tab::Face, Icon::Face, "Face"), (Tab::Hair, Icon::Hair, "Hair"), (Tab::Outfit, Icon::Outfit, "Outfit"), (Tab::Colors, Icon::Colours, "Colours"), (Tab::Save, Icon::Cards, "Cards")];
    let mut y = logo.bottom() + 18.0;
    let item = |ui: &mut egui::Ui, c: &mut Creator, t: Tab, ic: Icon, name: &str, y: f32| {
        let r = Rect::from_min_size(pos2(rect.center().x - 31.0, y), vec2(62.0, 58.0));
        let resp = ui.interact(r, ui.scope_id().with(("rail", name)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        let on = c.tab == t;
        let painter = ui.painter();
        if on {
            let top = r.top();
            rounded(painter, r, 14.0, |p| lerp_color(Color32::from_rgba_unmultiplied(255, 111, 174, 72), Color32::from_rgba_unmultiplied(200, 107, 255, 40), (p.y - top) / 58.0));
            painter.rect_stroke(r, 14.0, Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 111, 174, 140)), StrokeKind::Inside);
        } else if resp.hovered() {
            painter.rect_filled(r, 14.0, faint());
        }
        let color = if on || resp.hovered() { Color32::WHITE } else { DIM };
        icon(painter, ic, Rect::from_center_size(pos2(r.center().x, r.top() + 21.0), vec2(24.0, 24.0)), color, 1.8);
        painter.text(pos2(r.center().x, r.top() + 44.0), Align2::CENTER_CENTER, name, font(10.5, W::Semi), color);
        if resp.clicked() {
            c.tab = t;
        }
    };
    for (t, ic, name) in items {
        item(ui, c, t, ic, name, y);
        y += 64.0;
    }
    item(ui, c, Tab::Mods, Icon::Mods, "Mods", rect.bottom() - 72.0);
}

fn top_ui(ui: &mut egui::Ui, c: &mut Creator, bar: Rect) {
    // the name chip
    let name_w = (ui.painter().layout_no_wrap(c.name.clone(), font(18.0, W::Bold), INK).size().x + 110.0).clamp(150.0, 320.0);
    let chip = Rect::from_min_size(bar.min, vec2(name_w, 50.0));
    panel(ui.painter(), chip, 16.0);
    ui.painter().text(pos2(chip.left() + 16.0, chip.center().y), Align2::LEFT_CENTER, "N\u{200A}A\u{200A}M\u{200A}E", font(11.0, W::Bold), DIM);
    let field = Rect::from_min_max(pos2(chip.left() + 64.0, chip.top() + 8.0), pos2(chip.right() - 34.0, chip.bottom() - 8.0));
    if c.renaming {
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(field));
        let te = child.add(egui::TextEdit::singleline(&mut c.name).font(font(18.0, W::Bold)).text_color(INK).frame(egui::Frame::NONE).desired_width(field.width()));
        if !c.renamed_once {
            te.request_focus();
            c.renamed_once = true;
        }
        if te.lost_focus() {
            c.renaming = false;
        }
    } else {
        ui.painter().text(pos2(field.left(), chip.center().y), Align2::LEFT_CENTER, if c.name.is_empty() { "Unnamed" } else { &c.name }, font(18.0, W::Bold), INK);
    }
    let pen = Rect::from_center_size(pos2(chip.right() - 20.0, chip.center().y), vec2(13.0, 13.0));
    let hit = ui.interact(chip, ui.scope_id().with("rename"), Sense::click()).on_hover_cursor(egui::CursorIcon::Text).on_hover_text("Rename");
    icon(ui.painter(), Icon::Pencil, pen, DIM, 1.6);
    if hit.clicked() && !c.renaming {
        c.renaming = true;
        c.renamed_once = false;
    }
    if c.busy() {
        let r = Rect::from_min_size(pos2(chip.right() + 10.0, chip.top() + 13.0), vec2(92.0, 24.0));
        ui.painter().rect_filled(r, 12.0, faint());
        ui.painter().text(r.center(), Align2::CENTER_CENTER, "Building\u{2026}", font(11.5, W::Semi), DIM);
    }

    // the buttons, from the right
    let mut x = bar.right();
    let mut place = |w: f32| {
        x -= w;
        let r = Rect::from_min_size(pos2(x, bar.top()), vec2(w, 50.0));
        x -= 10.0;
        r
    };
    let save = place(119.0);
    let reset = place(95.0);
    let random = place(110.0);
    let redo = place(50.0);
    let undo = place(50.0);
    for r in [reset, random, redo, undo] {
        panel(ui.painter(), r, 16.0);
    }
    if button_at(ui, save, "save card", "Save card", Some(Icon::Check), true, true).clicked() {
        c.said = match c.save() {
            Ok(_) => format!("Saved {} and its card", if c.name.is_empty() { "the character" } else { &c.name }),
            Err(e) => format!("Couldn't save: {e}"),
        };
    }
    if top_button(ui, reset, "reset", "Reset", Some(Icon::Reset), true).clicked() {
        c.reset();
    }
    if top_button(ui, random, "random", "Random", Some(Icon::Dice), true).clicked() {
        c.randomize();
    }
    let can_redo = !c.redo.is_empty();
    if top_button(ui, redo, "redo", "", Some(Icon::Redo), can_redo).on_hover_text("Redo").clicked() {
        redo_step(c);
    }
    let can_undo = !c.undo.is_empty();
    if top_button(ui, undo, "undo", "", Some(Icon::Undo), can_undo).on_hover_text("Undo").clicked() {
        undo_step(c);
    }
}

/// Undo: back one step (the name stays).
pub fn undo_step(c: &mut Creator) {
    if let Some(prev) = c.undo.pop() {
        let mut cur = c.character();
        cur.name.clear();
        c.redo.push(cur);
        step_to(c, prev);
    }
}

/// Redo: forward again after an undo.
pub fn redo_step(c: &mut Creator) {
    if let Some(next) = c.redo.pop() {
        let mut cur = c.character();
        cur.name.clear();
        c.undo.push(cur);
        step_to(c, next);
    }
}

/// Goes to an undo or redo step (the name stays as it is).
fn step_to(c: &mut Creator, mut to: super::Character) {
    to.name = c.name.clone();
    c.take(&to);
    to.name.clear();
    c.last = Some(to);
    c.stepping = true;
}

/// A top-bar button (glass already drawn behind it).
fn top_button(ui: &mut egui::Ui, rect: Rect, id: &str, text: &str, ic: Option<Icon>, enabled: bool) -> Response {
    let resp = ui.interact(rect, ui.scope_id().with(("top", id)), if enabled { Sense::click() } else { Sense::hover() });
    let painter = ui.painter();
    if resp.hovered() && enabled {
        painter.rect_filled(rect, 16.0, faint());
    }
    let color = if enabled { INK } else { Color32::from_rgba_unmultiplied(244, 238, 251, 70) };
    let f = font(13.0, W::Semi);
    let tw = if text.is_empty() { 0.0 } else { painter.layout_no_wrap(text.into(), f.clone(), color).size().x + 8.0 };
    let x0 = rect.center().x - (19.0 + tw) * 0.5;
    if let Some(k) = ic {
        icon(painter, k, Rect::from_min_size(pos2(x0, rect.center().y - 9.5), vec2(19.0, 19.0)), color, 1.9);
    }
    if !text.is_empty() {
        painter.text(pos2(x0 + 27.0, rect.center().y), Align2::LEFT_CENTER, text, f, color);
    }
    if enabled { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp }
}

fn dock_ui(ui: &mut egui::Ui, c: &mut Creator, view: Rect, screen: Rect) {
    let f = font(12.5, W::Semi);
    let tw = |s: &str| ui.painter().layout_no_wrap(s.into(), f.clone(), INK).size().x;
    let widths = [42.0, tw("Spin") + 24.0 + 26.0, 42.0, 9.0, tw("Whole body") + 24.0, tw("Face") + 24.0, 9.0, 23.0, 126.0];
    let total: f32 = widths.iter().sum::<f32>() + 4.0 * (widths.len() as f32 - 1.0) + 12.0;
    let dock = Rect::from_center_size(pos2(view.center().x, screen.bottom() - 49.0), vec2(total, 54.0));
    panel(ui.painter(), dock, 18.0);
    let mut x = dock.left() + 6.0;
    let mut cells = Vec::new();
    for w in widths {
        cells.push(Rect::from_min_size(pos2(x, dock.top() + 6.0), vec2(w, 42.0)));
        x += w + 4.0;
    }
    let cell = |ui: &mut egui::Ui, r: Rect, id: &str, text: &str, ic: Option<Icon>, on: bool| -> bool {
        let resp = ui.interact(r, ui.scope_id().with(("dock", id)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        let painter = ui.painter();
        if on {
            painter.rect_filled(r, 13.0, Color32::from_rgba_unmultiplied(255, 111, 174, 56));
        } else if resp.hovered() {
            painter.rect_filled(r, 13.0, faint());
        }
        let color = if on { Color32::WHITE } else { SOFT };
        match (ic, text.is_empty()) {
            (Some(k), true) => icon(painter, k, Rect::from_center_size(r.center(), vec2(19.0, 19.0)), color, 1.9),
            (Some(k), false) => {
                let w = painter.layout_no_wrap(text.into(), font(12.5, W::Semi), color).size().x;
                let x0 = r.center().x - (w + 26.0) * 0.5;
                icon(painter, k, Rect::from_min_size(pos2(x0, r.center().y - 9.5), vec2(19.0, 19.0)), color, 1.9);
                painter.text(pos2(x0 + 26.0, r.center().y), Align2::LEFT_CENTER, text, font(12.5, W::Semi), color);
            }
            _ => {
                painter.text(r.center(), Align2::CENTER_CENTER, text, font(12.5, W::Semi), color);
            }
        }
        resp.clicked()
    };
    if cell(ui, cells[0], "left", "", Some(Icon::Left), false) {
        c.spin_to -= 0.5;
        c.spinning = false;
    }
    if cell(ui, cells[1], "spin", "Spin", Some(Icon::Spin), c.spinning) {
        c.spinning = !c.spinning;
    }
    if cell(ui, cells[2], "right", "", Some(Icon::Right), false) {
        c.spin_to += 0.5;
        c.spinning = false;
    }
    let close = c.zoom_to > 0.5;
    if cell(ui, cells[4], "whole", "Whole body", None, !close) {
        c.zoom_to = 0.0;
    }
    if cell(ui, cells[5], "face", "Face", None, close) {
        c.zoom_to = 1.0;
    }
    for i in [3, 6] {
        let r = cells[i];
        ui.painter().rect_filled(Rect::from_center_size(r.center(), vec2(1.0, 26.0)), 0.0, line());
    }
    icon(ui.painter(), Icon::Search, Rect::from_center_size(cells[7].center() + vec2(4.0, 0.0), vec2(17.0, 17.0)), DIM, 2.0);
    // zoom slider
    let zr = cells[8];
    let track = Rect::from_min_max(pos2(zr.left() + 8.0, zr.center().y - 2.5), pos2(zr.right() - 8.0, zr.center().y + 2.5));
    let resp = ui.interact(track.expand2(vec2(8.0, 12.0)), ui.scope_id().with("zoom"), Sense::click_and_drag());
    if let Some(p) = resp.interact_pointer_pos() {
        if resp.dragged() || resp.clicked() || resp.drag_started() {
            c.zoom_to = ((p.x - track.left()) / track.width()).clamp(0.0, 1.0);
            c.zoom = c.zoom_to;
        }
    }
    let painter = ui.painter();
    painter.rect_filled(track, 2.5, Color32::from_rgba_unmultiplied(255, 255, 255, 30));
    let kx = track.left() + track.width() * c.zoom_to;
    painter.rect_filled(Rect::from_min_max(track.min, pos2(kx, track.bottom())), 2.5, PINK);
    painter.circle_filled(pos2(kx, track.center().y), 7.0, Color32::WHITE);
}

fn side_ui(ui: &mut egui::Ui, c: &mut Creator, rect: Rect, changed: &mut bool) {
    panel(ui.painter(), rect, 22.0);
    let inner = rect.shrink2(vec2(22.0, 22.0));
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::top_down(egui::Align::Min)));
    ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
    let ui = &mut ui;
    let foot_h = 56.0;
    let sub = c.sub.get(&c.tab).copied().unwrap_or(0);
    let mut set_sub = None;

    // title and sub-tabs
    let base = c.base_path.clone();
    let hair_list = filtered(&c.packs.hair, &c.pack_filter);
    let outfit_list = filtered(&c.packs.outfits, &c.pack_filter);
    let packs_with = |list: &[PathBuf]| {
        let mut p: Vec<String> = list.iter().map(|x| pack_of(x)).collect();
        p.sort();
        p.dedup();
        p.len()
    };
    let plural = |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    let (title, note, subs): (&str, String, &[&str]) = match c.tab {
        Tab::Race => ("Race", "Who you start as".into(), &[]),
        Tab::Body => ("Body", "Shape and size".into(), &["Overall", "Upper body", "Arms", "Legs"]),
        Tab::Face => ("Face", "Features and shape".into(), &["Overall", "Eyes", "Brows", "Nose", "Mouth", "Ears", "Makeup"]),
        Tab::Hair => ("Hair", format!("{} \u{00B7} {}", plural(c.packs.hair.len(), "style", "styles"), plural(packs_with(&c.packs.hair), "pack", "packs")), &["Hairstyle", "Colour"]),
        Tab::Outfit => ("Outfit", format!("{} \u{00B7} {}", plural(c.packs.outfits.len(), "outfit", "outfits"), plural(packs_with(&c.packs.outfits), "pack", "packs")), &["Outfit", "Shoes & accessories", "Extras"]),
        Tab::Colors => ("Colours", "Skin, hair, eyes and clothes".into(), &["Presets", "Each part"]),
        Tab::Save => ("Cards", plural(c.saved().len(), "character", "characters"), &[]),
        Tab::Mods => ("Mods", plural(c.packs.names.len(), "pack", "packs"), &["Packs", "Base character"]),
    };
    let (trow, _) = ui.allocate_exact_size(vec2(inner.width(), 34.0), Sense::hover());
    let tg = ui.painter().layout_no_wrap(title.into(), font(26.0, W::Black), INK);
    let tw = tg.size().x;
    ui.painter().galley(pos2(trow.left(), trow.top()), tg, INK);
    ui.painter().text(pos2(trow.left() + tw + 10.0, trow.top() + 22.0), Align2::LEFT_BOTTOM, note, font(13.0, W::Regular), DIM);
    if !subs.is_empty() {
        ui.add_space(14.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            // as many as fit on one line: tighter pills when there are lots
            let pad = if subs.len() > 4 { 16.0 } else { 26.0 };
            for (i, s) in subs.iter().enumerate() {
                if pill_padded(ui, s, i == sub, pad).clicked() {
                    set_sub = Some(i);
                }
            }
        });
        ui.add_space(14.0);
    } else {
        ui.add_space(14.0);
    }

    // the page, scrolling between the title and the foot
    let page_h = (inner.bottom() - foot_h - ui.cursor().top()).max(50.0);
    let mut foot: Vec<(&str, u8)> = Vec::new();
    egui::ScrollArea::vertical().id_salt(("creator page", c.tab as u8, sub)).max_height(page_h).auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
        ui.set_width(inner.width() - 8.0);
        match (c.tab, sub) {
            (Tab::Race, _) => {
                let mut items: Vec<Option<PathBuf>> = vec![None];
                let place = |p: &PathBuf| crate::bestiary::kin::RACES.iter().position(|r| p.file_stem().is_some_and(|s| s == r.parts)).unwrap_or(99);
                let mut folk = c.packs.folk.clone();
                folk.sort_by_key(|p| (place(p), p.clone()));
                items.extend(folk.into_iter().map(Some));
                let current = c.beast.clone();
                grid(ui, 3, 0.0, &items, |ui, size, it| {
                    let size = vec2(size.x, size.x);
                    match it {
                        None => {
                            if picture_card(ui, size, None, "Human", current.is_empty(), true).clicked() && !current.is_empty() {
                                c.become_race(None);
                            }
                        }
                        Some(p) => {
                            let name = crate::bestiary::kin::race(p).map(|r| r.name.to_string()).unwrap_or_else(|| nice_name(p, "Race"));
                            let tex = thumb(ui.ctx(), &mut c.thumbs, &p.with_extension("png"));
                            let on = Path::new(&current) == p.as_path();
                            if picture_card(ui, size, tex.as_ref(), &name, on, false).clicked() && !on {
                                c.become_race(Some(p));
                            }
                        }
                    }
                });
                ui.add_space(8.0);
                let more = if c.packs.folk.is_empty() { "Add races in mods/<pack>/creator/folk/" } else { "Picking a race sets its build and skin. Change anything you like after. Skeletons, Living Armor and the Beasts have a head of their own; everyone else has a face and hair to change too." };
                ui.label(egui::RichText::new(more).font(font(12.0, W::Regular)).color(DIM));
            }
            (Tab::Body, s) => {
                let groups: &[(&str, &[&str])] = match s {
                    0 => &[("Overall", &["height", "head", "weight", "muscle"]), ("Figure", &["shoulders", "bust", "waist", "hips", "thighs"]), ("Physics", &["bust_soft", "butt_soft"])],
                    1 => &[("Upper body", &["neck", "neck_width", "shoulders", "chest", "bust", "torso", "waist"])],
                    2 => &[("Arms", &["arms", "upper_arms", "forearms", "arm_thickness", "upper_arm_size", "forearm_size", "hands"])],
                    _ => &[("Legs", &["hips", "legs", "thigh_length", "shin_length", "thighs", "calves", "feet"])],
                };
                if s == 0 {
                    heading(ui, "Presets");
                    let mut presets: Vec<(String, String, String)> = vec![("As made".into(), String::new(), String::new())];
                    presets.extend(shape::PRESETS.iter().map(|p| (label(p), p.to_string(), shape::Body::preset(p).to_spec())));
                    presets.extend(c.packs.body.iter().map(|(n, s)| (n.clone(), String::new(), shape::Body::from_spec(s).to_spec())));
                    let current = c.body.to_spec();
                    egui::ScrollArea::horizontal().id_salt("body presets").show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            for (name, key, spec) in &presets {
                                let pic = picture_path("body", if key.is_empty() { "as-made" } else { key }, &base);
                                let tex = thumb(ui.ctx(), &mut c.thumbs, &pic);
                                if picture_card(ui, vec2(56.0, 150.0), tex.as_ref(), name, *spec == current, false).clicked() {
                                    c.body = shape::Body::from_spec(spec);
                                    *changed = true;
                                }
                            }
                        });
                    });
                    ui.add_space(10.0);
                }
                let defaults = shape::Body::default();
                for (g, names) in groups {
                    heading(ui, g);
                    let mut d = defaults.clone();
                    let dflt: Vec<(&str, f32)> = d.sliders().into_iter().map(|(k, v)| (k, *v)).collect();
                    for want in names.iter() {
                        let names_map = [("head", "Head size"), ("bust_soft", "Chest softness"), ("butt_soft", "Rear softness")];
                        let shown = names_map.iter().find(|(k, _)| k == want).map(|(_, v)| v.to_string()).unwrap_or_else(|| label(want));
                        let def = dflt.iter().find(|(k, _)| k == want).map(|(_, v)| *v).unwrap_or(1.0);
                        for (k, v) in c.body.sliders() {
                            if k == *want {
                                let (lo, hi) = shape::Body::range(k);
                                *changed |= slider_row(ui, k, &shown, v, lo, hi, def);
                            }
                        }
                    }
                    ui.add_space(10.0);
                }
                foot = vec![("Reset Body", 0), ("Random Body", 1)];
            }
            (Tab::Face, 6) => {
                let kinds = [("blush", "Blush", BLUSH), ("lips", "Lipstick", LIPS), ("shadow", "Eyeshadow", SHADOWS), ("liner", "Eyeliner", LINERS)];
                for (key, title, swatches) in kinds {
                    heading(ui, title);
                    *changed |= makeup_choice(ui, c, key, swatches);
                    ui.add_space(8.0);
                }
                foot = vec![("No makeup", 5), ("Random Face", 1)];
            }
            (Tab::Face, s) => {
                let groups: &[(&str, &[&str])] = match s {
                    0 => &[("Face shape", &["face_width", "cheeks", "jaw_width", "chin_length", "chin_width", "chin_forward"])],
                    1 => &[("Eyes", &["eye_size", "eye_width", "eye_spacing", "eye_height", "eye_tilt"])],
                    2 => &[("Brows", &["brow_height", "brow_tilt", "brow_spacing"])],
                    3 => &[("Nose", &["nose_height", "nose_size", "nose_length"])],
                    4 => &[("Mouth", &["mouth_size", "mouth_width", "mouth_height"])],
                    _ => &[("Ears", &["ear_size", "ear_point"])],
                };
                if s == 0 {
                    heading(ui, "Presets");
                    let mut presets: Vec<(String, String, String)> = vec![("As made".into(), String::new(), String::new())];
                    presets.extend(face::PRESETS.iter().map(|p| (label(p), p.to_string(), face::Face::preset(p).to_spec())));
                    presets.extend(c.packs.face.iter().map(|(n, s)| (n.clone(), String::new(), face::Face::from_spec(s).to_spec())));
                    let current = c.face.to_spec();
                    egui::ScrollArea::horizontal().id_salt("face presets").show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            for (name, key, spec) in &presets {
                                let pic = picture_path("face", if key.is_empty() { "as-made" } else { key }, &base);
                                let tex = thumb(ui.ctx(), &mut c.thumbs, &pic);
                                if picture_card(ui, vec2(74.0, 92.0), tex.as_ref(), name, *spec == current, false).clicked() {
                                    c.face = face::Face::from_spec(spec);
                                    *changed = true;
                                }
                            }
                        });
                    });
                    ui.add_space(10.0);
                }
                let mut d = face::Face::default();
                let dflt: Vec<(&str, f32)> = d.sliders().into_iter().map(|(k, v)| (k, *v)).collect();
                for (g, names) in groups {
                    heading(ui, g);
                    for want in names.iter() {
                        let def = dflt.iter().find(|(k, _)| k == want).map(|(_, v)| *v).unwrap_or(0.0);
                        for (k, v) in c.face.sliders() {
                            if k == *want {
                                let (lo, hi) = face::Face::range(k);
                                *changed |= slider_row(ui, k, &label(k), v, lo, hi, def);
                            }
                        }
                    }
                    ui.add_space(10.0);
                }
                foot = vec![("Reset Face", 0), ("Random Face", 1)];
            }
            (Tab::Hair, 0) => {
                section_with_filter(ui, c, "Hairstyles");
                let mut items: Vec<Option<PathBuf>> = vec![None];
                items.extend(hair_list.iter().cloned().map(Some));
                let current = c.hair.clone();
                grid(ui, 3, 0.0, &items, |ui, size, it| {
                    let size = vec2(size.x, size.x);
                    match it {
                        None => {
                            if picture_card(ui, size, None, "Her own", current.is_empty() || !current.starts_with("file:"), true).clicked() {
                                c.hair.clear();
                                *changed = true;
                            }
                        }
                        Some(p) => {
                            let key = format!("file:{}", p.display());
                            let tex = thumb(ui.ctx(), &mut c.thumbs, &p.with_extension("png"));
                            if picture_card(ui, size, tex.as_ref(), &nice_name(p, "Style"), current == key, false).clicked() {
                                c.hair = key;
                                *changed = true;
                            }
                        }
                    }
                });
                if c.packs.hair.is_empty() {
                    ui.label(egui::RichText::new("Add hair packs in mods/<pack>/creator/hair/").font(font(12.0, W::Regular)).color(DIM));
                }
                foot = vec![("\u{25C0} Previous", 2), ("Next \u{25B6}", 3)];
            }
            (Tab::Hair, _) => {
                heading(ui, "Hair colour");
                *changed |= colour_choice(ui, c, "hair");
                ui.add_space(10.0);
                heading(ui, "Second colour (her right side)");
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                    if pill(ui, "One colour", c.extras.hair2.is_none()).clicked() {
                        c.extras.hair2 = None;
                        *changed = true;
                    }
                    for sw in SWATCHES {
                        let col = [sw[0] as f32 / 255.0, sw[1] as f32 / 255.0, sw[2] as f32 / 255.0];
                        let (r, resp) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
                        let on = c.extras.hair2.is_some_and(|x| (0..3).all(|i| (x[i] - col[i]).abs() < 0.01));
                        if on {
                            ui.painter().circle_filled(r.center(), 17.0, PINK);
                            ui.painter().circle_filled(r.center(), 15.0, Color32::WHITE);
                        }
                        ui.painter().circle_filled(r.center(), 13.0, Color32::from_rgb(sw[0], sw[1], sw[2]));
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            c.extras.hair2 = Some(col);
                            *changed = true;
                        }
                    }
                });
            }
            (Tab::Outfit, 0) => {
                section_with_filter(ui, c, "Outfits");
                let mut items: Vec<Option<PathBuf>> = vec![None];
                items.extend(outfit_list.iter().cloned().map(Some));
                let current = c.outfit.clone();
                grid(ui, 3, 170.0, &items, |ui, size, it| match it {
                    None => {
                        if picture_card(ui, size, None, "Her own", current.is_empty(), true).clicked() {
                            c.outfit.clear();
                            *changed = true;
                        }
                    }
                    Some(p) => {
                        // a Hearth Forge outfit (pieces of several, with its colours and extras) or a whole one
                        let recipe = super::outfit_recipe(p);
                        let key = recipe.as_ref().map(|r| r.0.clone()).unwrap_or_else(|| format!("file:{}", p.display()));
                        let tex = thumb(ui.ctx(), &mut c.thumbs, &p.with_extension("png"));
                        if picture_card(ui, size, tex.as_ref(), &nice_name(p, "Outfit"), current == key, false).clicked() {
                            if let Some((_, col_spec, extras)) = recipe {
                                let mut cl = c.colors.clone();
                                let theirs = colors::Colors::from_spec(&col_spec);
                                cl.top = theirs.top.or(cl.top);
                                cl.bottom = theirs.bottom.or(cl.bottom);
                                cl.shoes = theirs.shoes.or(cl.shoes);
                                c.colors = cl;
                                if !extras.is_empty() {
                                    c.extras = hearth_charmaker::extras::Extras::from_spec(&format!("{},{extras}", c.extras.to_spec()));
                                }
                            }
                            c.outfit = key;
                            *changed = true;
                        }
                    }
                });
                if c.packs.outfits.is_empty() {
                    ui.label(egui::RichText::new("Add outfit packs in mods/<pack>/creator/outfits/").font(font(12.0, W::Regular)).color(DIM));
                }
                foot = vec![("\u{25C0} Previous", 2), ("Next \u{25B6}", 3)];
            }
            (Tab::Outfit, 2) => {
                heading(ui, "Made by the creator");
                let mut e = c.extras.clone();
                let flip = |ui: &mut egui::Ui, id: &str, name: &str, v: &mut bool| switch_row(ui, id, name, v);
                let mut any = false;
                any |= flip(ui, "x-ears", "Cat ears", &mut e.ears);
                any |= flip(ui, "x-tail", "Striped tail", &mut e.tail);
                any |= flip(ui, "x-wings", "Bat wings", &mut e.wings);
                // feathered wings: black (a fallen angel's) or white (an angel's), in place of the bat wings
                let mut black = e.feathers.is_some_and(|c| c[0] < 0.5);
                let mut white = e.feathers.is_some_and(|c| c[0] >= 0.5);
                if flip(ui, "x-feathers-black", "Black feathered wings", &mut black) {
                    e.feathers = black.then_some([0.11, 0.1, 0.13]);
                    any = true;
                }
                if flip(ui, "x-feathers-white", "White feathered wings", &mut white) {
                    e.feathers = white.then_some([0.95, 0.94, 0.91]);
                    any = true;
                }
                any |= flip(ui, "x-horns", "Horns", &mut e.horns);
                any |= flip(ui, "x-stripes", "Stripes on dark cloth", &mut e.stripes);
                any |= flip(ui, "x-fishnets", "Fishnet thigh-highs", &mut e.fishnets);
                if any {
                    c.extras = e;
                    *changed = true;
                }
                ui.add_space(8.0);
                ui.label(egui::RichText::new("Two-colour hair: Hair › Colour.").font(font(12.0, W::Regular)).color(DIM));
            }
            (Tab::Outfit, _) => {
                heading(ui, "Shoes and accessories");
                let pieces = c.optional_pieces();
                if pieces.is_empty() {
                    ui.label(egui::RichText::new("This outfit has no pieces that come off.").font(font(13.0, W::Regular)).color(DIM));
                }
                for (name, mat) in pieces {
                    let mut on = !c.hidden.contains(&mat);
                    if switch_row(ui, &mat, &name, &mut on) {
                        if on {
                            c.hidden.remove(&mat);
                        } else {
                            c.hidden.insert(mat);
                        }
                        *changed = true;
                    }
                }
                ui.add_space(10.0);
                ui.label(egui::RichText::new("Clothing always stays on.").font(font(12.0, W::Regular)).color(DIM));
            }
            (Tab::Colors, 0) => {
                heading(ui, "Presets");
                let mut items: Vec<(String, colors::Colors)> = vec![("As made".into(), colors::Colors::default())];
                items.extend(colors::PRESETS.iter().map(|p| (label(p), colors::Colors::preset(p))));
                items.extend(c.packs.colors.iter().map(|(n, s)| (n.clone(), colors::Colors::from_spec(s))));
                let current = c.colors.to_spec();
                grid(ui, 3, 92.0, &items, |ui, size, (name, set)| {
                    if colour_card(ui, size, name, set, set.to_spec() == current).clicked() {
                        c.colors = set.clone();
                        *changed = true;
                    }
                });
            }
            (Tab::Colors, _) => {
                let slots: Vec<&'static str> = c.colors.slots().into_iter().map(|(k, _)| k).collect();
                for k in slots {
                    heading(ui, &label(k));
                    *changed |= colour_choice(ui, c, k);
                    ui.add_space(6.0);
                }
            }
            (Tab::Save, _) => {
                let saved = c.saved();
                if saved.is_empty() {
                    ui.label(egui::RichText::new("No characters yet. Save card keeps this one.").font(font(13.0, W::Regular)).color(DIM));
                }
                let mut pick = None;
                let me = super::file_name(&c.name);
                grid(ui, 3, 153.0, &saved, |ui, size, p| {
                    let name = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                    let tex = thumb(ui.ctx(), &mut c.thumbs, p);
                    if picture_card(ui, size, tex.as_ref(), &label(&name), name == me, false).on_hover_text(format!("Load {name}")).clicked() {
                        pick = Some((p.clone(), name));
                    }
                });
                if let Some((p, name)) = pick {
                    c.said = match c.load(&p) {
                        Ok(()) => format!("Loaded {}", label(&name)),
                        Err(e) => format!("Couldn't load: {e}"),
                    };
                }
                foot = vec![("Save card", 4)];
            }
            (Tab::Mods, 0) => {
                heading(ui, "Installed packs");
                if c.packs.names.is_empty() {
                    ui.label(egui::RichText::new("No packs. Drop a pack folder in mods/.").font(font(13.0, W::Regular)).color(DIM));
                }
                for name in c.packs.names.clone() {
                    let count = |list: &[PathBuf]| list.iter().filter(|p| pack_of(p) == name).count();
                    let bits = [(count(&c.packs.hair), "hairstyle", "hairstyles"), (count(&c.packs.outfits), "outfit", "outfits"), (count(&c.packs.bases), "base", "bases")];
                    let text: Vec<String> = bits.iter().filter(|(n, _, _)| *n > 0).map(|(n, a, b)| plural(*n, a, b)).collect();
                    info_row(ui, &name, &if text.is_empty() { "presets".to_string() } else { text.join(" \u{00B7} ") });
                }
                for e in c.packs.problems.clone() {
                    info_row(ui, "Couldn't read", &e);
                }
            }
            (Tab::Mods, _) => {
                heading(ui, "Base character");
                let bases = c.bases(&c.first_base.clone());
                let mut pick = None;
                grid(ui, 3, 170.0, &bases, |ui, size, b| {
                    let name = b.file_stem().map(|s| label(&s.to_string_lossy())).unwrap_or_default();
                    let tex = thumb(ui.ctx(), &mut c.thumbs, &picture_path("base", "as-made", b));
                    if picture_card(ui, size, tex.as_ref(), &name, *b == c.base_path, tex.is_none()).clicked() {
                        pick = Some(b.clone());
                    }
                });
                if let Some(b) = pick {
                    if let Err(e) = c.switch_base(&b) {
                        c.said = e;
                    }
                }
            }
        }
    });
    if let Some(i) = set_sub {
        c.sub.insert(c.tab, i);
    }

    // the foot
    if !foot.is_empty() {
        let top = inner.bottom() - foot_h + 14.0;
        ui.painter().rect_filled(Rect::from_min_max(pos2(inner.left(), top - 14.0), pos2(inner.right(), top - 13.0)), 0.0, line());
        let n = foot.len() as f32;
        let w = (inner.width() - 8.0 * (n - 1.0)) / n;
        for (i, (text, what)) in foot.iter().enumerate() {
            let r = Rect::from_min_size(pos2(inner.left() + i as f32 * (w + 8.0), top), vec2(w, 40.0));
            if button_at(ui, r, &format!("foot{what}"), text, None, *what == 4, true).clicked() {
                match what {
                    5 => c.makeup = Default::default(),
                    0 if c.tab == Tab::Body => c.body = shape::Body::default(),
                    0 => c.face = face::Face::default(),
                    1 if c.tab == Tab::Body => c.body = random_body(&mut c.seed),
                    1 => c.face = random_face(&mut c.seed),
                    2 | 3 => step_option(c, *what == 3, &hair_list, &outfit_list),
                    _ => {
                        c.said = match c.save() {
                            Ok(_) => format!("Saved {} and its card", if c.name.is_empty() { "the character" } else { &c.name }),
                            Err(e) => format!("Couldn't save: {e}"),
                        };
                    }
                }
                if *what != 4 {
                    *changed = true;
                }
            }
        }
    }
}

fn filtered(list: &[PathBuf], filter: &Option<String>) -> Vec<PathBuf> {
    list.iter().filter(|p| filter.as_ref().is_none_or(|f| pack_of(p) == *f)).cloned().collect()
}

/// Previous or next hairstyle or outfit (with "her own" as the first).
fn step_option(c: &mut Creator, forward: bool, hair: &[PathBuf], outfits: &[PathBuf]) {
    let (list, now) = if c.tab == Tab::Hair { (hair, &mut c.hair) } else { (outfits, &mut c.outfit) };
    let mut keys = vec![String::new()];
    keys.extend(list.iter().map(|p| super::outfit_recipe(p).map(|r| r.0).unwrap_or_else(|| format!("file:{}", p.display()))));
    let i = keys.iter().position(|k| k == now || (k.is_empty() && !now.starts_with("file:"))).unwrap_or(0) as i64;
    let n = keys.len() as i64;
    let j = (i + if forward { 1 } else { -1 }).rem_euclid(n) as usize;
    *now = keys[j].clone();
}

fn next_random(seed: &mut u64) -> f32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    (*seed >> 11) as f32 / (1u64 << 53) as f32
}

fn random_body(seed: &mut u64) -> shape::Body {
    let mut b = shape::Body::default();
    for (k, v) in b.sliders() {
        let (lo, hi) = shape::Body::range(k);
        *v = (*v + (next_random(seed) - 0.5) * (hi - lo) * 0.45).clamp(lo, hi);
    }
    b
}

fn random_face(seed: &mut u64) -> face::Face {
    let mut f = face::Face::default();
    for (k, v) in f.sliders() {
        let (lo, hi) = face::Face::range(k);
        *v = (*v + (next_random(seed) - 0.5) * (hi - lo) * 0.4).clamp(lo, hi);
    }
    f
}

/// "HAIRSTYLES ... All packs ▾": the heading with the pack filter.
fn section_with_filter(ui: &mut egui::Ui, c: &mut Creator, text: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
    let spaced: String = text.to_uppercase().chars().flat_map(|ch| [ch, '\u{200A}']).collect();
    ui.painter().text(pos2(rect.left(), rect.top() + 9.0), Align2::LEFT_CENTER, spaced, font(11.0, W::Bold), DIM);
    let now = c.pack_filter.clone().unwrap_or_else(|| "All packs".into());
    let w = ui.painter().layout_no_wrap(now.clone(), font(12.0, W::Bold), PINK).size().x + 14.0;
    let r = Rect::from_min_size(pos2(rect.right() - w, rect.top()), vec2(w, 18.0));
    let resp = ui.interact(r, ui.scope_id().with(("filter", text)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    ui.painter().text(pos2(rect.right() - 14.0, rect.top() + 9.0), Align2::RIGHT_CENTER, now, font(12.0, W::Bold), PINK);
    // the ▾ (Inter has no such glyph): a small triangle
    let t = pos2(rect.right() - 5.0, rect.top() + 9.5);
    ui.painter().add(egui::Shape::convex_polygon(vec![t + vec2(-4.0, -2.5), t + vec2(4.0, -2.5), t + vec2(0.0, 2.5)], PINK, Stroke::NONE));
    let names = c.packs.names.clone();
    egui::Popup::menu(&resp).show(|ui| {
        ui.set_min_width(140.0);
        if ui.selectable_label(c.pack_filter.is_none(), "All packs").clicked() {
            c.pack_filter = None;
        }
        for n in names {
            if ui.selectable_label(c.pack_filter.as_ref() == Some(&n), &n).clicked() {
                c.pack_filter = Some(n);
            }
        }
    });
}

/// A row with a switch (shoes and accessories). True when flipped.
fn switch_row(ui: &mut egui::Ui, id: &str, name: &str, on: &mut bool) -> bool {
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
    let painter = ui.painter();
    painter.text(pos2(row.left(), row.center().y), Align2::LEFT_CENTER, name, font(13.0, W::Regular), SOFT);
    let sw = Rect::from_min_size(pos2(row.right() - 46.0, row.center().y - 12.0), vec2(42.0, 24.0));
    let resp = ui.interact(sw.expand(4.0), ui.scope_id().with(("switch", id)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    if *on {
        accent(ui.painter(), sw, 12.0, false);
    } else {
        ui.painter().rect_filled(sw, 12.0, Color32::from_rgba_unmultiplied(255, 255, 255, 30));
    }
    let kx = if *on { sw.right() - 12.0 } else { sw.left() + 12.0 };
    ui.painter().circle_filled(pos2(kx, sw.center().y), 9.0, Color32::WHITE);
    if resp.clicked() {
        *on = !*on;
        return true;
    }
    false
}

fn info_row(ui: &mut egui::Ui, name: &str, text: &str) {
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::hover());
    let r = row.shrink2(vec2(0.0, 4.0));
    ui.painter().rect_filled(r, 12.0, faint());
    ui.painter().rect_stroke(r, 12.0, Stroke::new(1.0, line()), StrokeKind::Inside);
    ui.painter().text(pos2(r.left() + 14.0, r.top() + 15.0), Align2::LEFT_CENTER, name, font(13.5, W::Semi), INK);
    ui.painter().text(pos2(r.left() + 14.0, r.bottom() - 13.0), Align2::LEFT_CENTER, text, font(11.5, W::Regular), DIM);
}

/// A colour preset card: its main colours as dots, its name.
fn colour_card(ui: &mut egui::Ui, size: Vec2, name: &str, set: &colors::Colors, on: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let painter = ui.painter();
    painter.rect_filled(rect, 14.0, CARD);
    let dots: Vec<[f32; 3]> = [set.hair, set.eyes, set.skin, set.top, set.bottom].into_iter().flatten().collect();
    if dots.is_empty() {
        painter.text(rect.center() - vec2(0.0, 10.0), Align2::CENTER_CENTER, "as made", font(11.0, W::Regular), DIM);
    }
    let n = dots.len().max(1) as f32;
    for (i, d) in dots.iter().enumerate() {
        let x = rect.center().x + (i as f32 - (n - 1.0) * 0.5) * 20.0;
        let col = Color32::from_rgb((d[0] * 255.0) as u8, (d[1] * 255.0) as u8, (d[2] * 255.0) as u8);
        painter.circle_filled(pos2(x, rect.top() + 34.0), 10.0, col);
        painter.circle_stroke(pos2(x, rect.top() + 34.0), 10.0, Stroke::new(1.5, Color32::from_rgba_unmultiplied(255, 255, 255, 50)));
    }
    painter.text(pos2(rect.center().x, rect.bottom() - 18.0), Align2::CENTER_CENTER, name, font(12.0, W::Semi), INK);
    let edge = if on { Stroke::new(2.0, PINK) } else if resp.hovered() { Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 70)) } else { Stroke::new(1.0, line()) };
    painter.rect_stroke(rect, 14.0, edge, StrokeKind::Inside);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

const SWATCHES: &[[u8; 3]] = &[[30, 25, 25], [70, 45, 35], [120, 75, 45], [250, 215, 130], [214, 216, 228], [250, 150, 190], [170, 30, 45], [35, 38, 70], [70, 140, 230], [60, 170, 120], [140, 90, 220], [255, 255, 255]];

/// One part's colour: "As made" or a colour (swatches and a picker). True when it changed.
fn colour_choice(ui: &mut egui::Ui, c: &mut Creator, slot: &str) -> bool {
    let mut changed = false;
    let mut slots = c.colors.slots();
    let Some((_, v)) = slots.iter_mut().find(|(k, _)| *k == slot) else { return false };
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        if pill(ui, "As made", v.is_none()).clicked() {
            **v = None;
            changed = true;
        }
        for s in SWATCHES {
            let col = [s[0] as f32 / 255.0, s[1] as f32 / 255.0, s[2] as f32 / 255.0];
            let (r, resp) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
            let on = v.is_some_and(|x| (0..3).all(|i| (x[i] - col[i]).abs() < 0.01));
            if on {
                ui.painter().circle_filled(r.center(), 17.0, PINK);
                ui.painter().circle_filled(r.center(), 15.0, Color32::WHITE);
            }
            ui.painter().circle_filled(r.center(), 13.0, Color32::from_rgb(s[0], s[1], s[2]));
            ui.painter().circle_stroke(r.center(), 13.0, Stroke::new(2.0, Color32::from_rgba_unmultiplied(255, 255, 255, 38)));
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                **v = Some(col);
                changed = true;
            }
        }
    });
    ui.add_space(8.0);
    let mut rgb = v.unwrap_or([0.8, 0.8, 0.8]);
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Any colour").font(font(12.5, W::Regular)).color(DIM));
        let r = egui::color_picker::color_edit_button_rgb(ui, &mut rgb);
        if r.changed() {
            **v = Some(rgb);
            changed = true;
        }
    });
    changed
}

const BLUSH: &[[u8; 3]] = &[[255, 143, 168], [255, 120, 120], [255, 170, 140], [230, 110, 150], [200, 90, 110]];
const LIPS: &[[u8; 3]] = &[[200, 40, 60], [230, 90, 110], [255, 140, 150], [150, 30, 60], [180, 70, 50], [110, 30, 70], [60, 30, 40]];
const SHADOWS: &[[u8; 3]] = &[[180, 110, 90], [200, 120, 160], [140, 100, 200], [90, 120, 200], [210, 170, 100], [90, 60, 70], [40, 40, 50]];
const LINERS: &[[u8; 3]] = &[[20, 20, 25], [80, 50, 40], [60, 40, 110], [40, 70, 140], [140, 30, 50]];

/// One kind of makeup: None or a colour, and how strong. True when it changed.
fn makeup_choice(ui: &mut egui::Ui, c: &mut Creator, key: &str, swatches: &[[u8; 3]]) -> bool {
    let mut changed = false;
    let mut slots = c.makeup.slots();
    let Some((_, v)) = slots.iter_mut().find(|(k, _)| *k == key) else { return false };
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        if pill(ui, "None", v.is_none()).clicked() {
            **v = None;
            changed = true;
        }
        for s in swatches {
            let col = [s[0] as f32 / 255.0, s[1] as f32 / 255.0, s[2] as f32 / 255.0];
            let (r, resp) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
            let on = v.is_some_and(|(x, _)| (0..3).all(|i| (x[i] - col[i]).abs() < 0.01));
            if on {
                ui.painter().circle_filled(r.center(), 17.0, PINK);
                ui.painter().circle_filled(r.center(), 15.0, Color32::WHITE);
            }
            ui.painter().circle_filled(r.center(), 13.0, Color32::from_rgb(s[0], s[1], s[2]));
            ui.painter().circle_stroke(r.center(), 13.0, Stroke::new(2.0, Color32::from_rgba_unmultiplied(255, 255, 255, 38)));
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                let strength = v.map(|(_, s)| s).unwrap_or(0.6);
                **v = Some((col, strength));
                changed = true;
            }
        }
    });
    if let Some((_, strength)) = v.as_mut() {
        ui.add_space(4.0);
        changed |= slider_row(ui, &format!("{key} strength"), "Strength", strength, 0.0, 1.0, 0.6);
    }
    changed
}
