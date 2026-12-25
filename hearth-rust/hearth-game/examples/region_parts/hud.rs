//! What's on the screen while playing, in the look the owner chose (Midnight, Dec 25, 2026: hearth-workspace
//! `anime-game/mockups/2026-12-25-game-ui`, `checklist.md` says what's in): dark blue glass, gold, health as a ring round her
//! portrait. Everything's measured on a screen 1,080 high and grows with it.

use crate::Grower;
use egui::{pos2, vec2, Align2, Color32, FontId, Pos2, Rect, Shape, Stroke, Vec2};
use glam::Vec3;
use hearth_render::{Camera, Object, Renderer, Scene, SkinnedObject};
use std::sync::mpsc::{channel, Receiver};

pub const GLASS: Color32 = Color32::from_rgba_premultiplied(13, 16, 35, 204);
pub const DEEP: Color32 = Color32::from_rgb(13, 17, 41);
pub const LINE: Color32 = Color32::from_rgb(216, 180, 108);
pub const INK: Color32 = Color32::from_rgb(246, 238, 219);
pub const GOLD: Color32 = Color32::from_rgb(255, 216, 131);
pub const HEALTH: Color32 = Color32::from_rgb(255, 125, 115);
pub const VIGOR: Color32 = Color32::from_rgb(143, 220, 138);

/// The titles' letters, the plain ones, and the strong ones.
pub fn title(size: f32) -> FontId { FontId::new(size, egui::FontFamily::Name("nd-title".into())) }
pub fn plain(size: f32) -> FontId { FontId::proportional(size) }
pub fn strong(size: f32) -> FontId { FontId::new(size, egui::FontFamily::Name("nd-strong".into())) }

/// Its letters, put in once; false on the frame they're put in (they're there from the next).
pub fn letters(ctx: &egui::Context) -> bool {
    let id = egui::Id::new("neverdeep letters");
    let was = ctx.data(|d| d.get_temp::<u64>(id));
    let now = ctx.cumulative_pass_nr();
    if let Some(since) = was {
        return now > since;
    }
    let mut f = egui::FontDefinitions::default();
    let fallback = f.families.get(&egui::FontFamily::Proportional).cloned().unwrap_or_default();
    for (name, bytes) in [("nd-title", include_bytes!("../../assets/fonts/MarcellusSC-Regular.ttf").as_slice()), ("nd-plain", include_bytes!("../../assets/fonts/AlegreyaSans-Medium.ttf").as_slice()), ("nd-strong", include_bytes!("../../assets/fonts/AlegreyaSans-Bold.ttf").as_slice())] {
        f.font_data.insert(name.into(), std::sync::Arc::new(egui::FontData::from_static(bytes)));
        let list: Vec<String> = std::iter::once(name.to_string()).chain(fallback.iter().cloned()).collect();
        f.families.insert(if name == "nd-plain" { egui::FontFamily::Proportional } else { egui::FontFamily::Name(name.into()) }, list);
    }
    ctx.set_fonts(f);
    ctx.data_mut(|d| d.insert_temp(id, now));
    false
}

/// A picture of something of hers: small and square, clear where there's nothing.
pub struct Photo(pub egui::ColorImage);

/// Takes one of `skinned` and `still` as `cam` sees them, over the middle of the picture. (Drawn where the game's own frame
/// goes, just before that's drawn.)
pub fn photo(r: &mut Renderer, like: &Scene, skinned: Vec<SkinnedObject>, still: Vec<Object>, cam: Camera, sheet: [f32; 3], wide: usize) -> Option<Photo> {
    let scene = Scene { camera: cam, sun: like.sun, ambient: [0.62, 0.62, 0.70], objects: still, skinned, clear: [sheet[0], sheet[1], sheet[2], 1.0], post: like.post, ..Scene::default() };
    let px = r.render(&scene).ok()?;
    let (w, h) = (r.width as usize, r.height as usize);
    if px.len() != w * h * 4 || h == 0 {
        return None;
    }
    // (the middle square, brought down to size by averaging)
    let side = w.min(h);
    let (x0, y0) = ((w - side) / 2, (h - side) / 2);
    let out = (0..wide * wide).map(|k| {
        let span = |i: usize| (i * side / wide, ((i + 1) * side / wide).max(i * side / wide + 1));
        let ((xa, xb), (ya, yb)) = (span(k % wide), span(k / wide));
        let mut sum = [0u32; 3];
        for y in ya..yb {
            for x in xa..xb {
                let o = ((y0 + y) * w + x0 + x) * 4;
                (0..3).for_each(|c| sum[c] += px[o + c] as u32);
            }
        }
        let n = ((xb - xa) * (yb - ya)) as u32;
        Color32::from_rgb((sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8)
    }).collect();
    Some(Photo(egui::ColorImage::new([wide, wide], out)))
}

/// The same of a thing by itself, clear all round it: taken on black and on white, and what differs is what's behind.
pub fn cutout(r: &mut Renderer, like: &Scene, still: Vec<Object>, cam: Camera, wide: usize) -> Option<egui::ColorImage> {
    let plain = Scene { sun: like.sun, ..Scene::default() };
    let b = photo(r, &plain, Vec::new(), still.clone(), cam, [0.0; 3], wide)?.0;
    let w = photo(r, &plain, Vec::new(), still, cam, [1.0; 3], wide)?.0;
    let behind = (w.pixels[0].g() as f32 - b.pixels[0].g() as f32).max(1.0);
    let out = b.pixels.iter().zip(&w.pixels).map(|(b, w)| {
        let a = (1.0 - (w.g() as f32 - b.g() as f32) / behind).clamp(0.0, 1.0);
        Color32::from_rgba_premultiplied(b.r(), b.g(), b.b(), ((a * 255.0) as u8).max(b.r().max(b.g()).max(b.b())))
    }).collect();
    let mut out = egui::ColorImage::new([wide, wide], out);
    // (the black picture isn't quite black behind: what's clear is clear)
    for p in &mut out.pixels { if p.a() < 10 { *p = Color32::TRANSPARENT } }
    Some(out)
}

/// The country round her from above, painted a piece at a time on a thread of its own.
#[derive(Default)]
pub struct Chart {
    /// Its middle (metres), and the picture (a number for each, so the screen knows a new one).
    pub done: Option<([f32; 2], u64)>,
    pub fresh: Option<egui::ColorImage>,
    coming: Option<Receiver<([f32; 2], egui::ColorImage)>>,
    made: u64,
}

/// How much country a chart shows, one side to the other (metres), and how much of that's on the round map.
const WIDE: f32 = 560.0;
const SHOWN: f32 = 230.0;
const DOTS: usize = 320;

impl Chart {
    pub fn follow(&mut self, at: Vec3, g: &Grower) {
        if let Some(rx) = &self.coming {
            match rx.try_recv() {
                Ok((mid, img)) => {
                    self.made += 1;
                    (self.done, self.fresh, self.coming) = (Some((mid, self.made)), Some(img), None);
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.coming = None,
                _ => {}
            }
            return;
        }
        if self.done.is_some_and(|(m, _)| (m[0] - at.x).abs().max((m[1] - at.y).abs()) < (WIDE - SHOWN) * 0.5 * 0.55) {
            return;
        }
        let (tx, rx) = channel();
        self.coming = Some(rx);
        let (g, mid) = (g.clone(), [at.x, at.y]);
        std::thread::spawn(move || {
            let _ = tx.send((mid, paint(&g, mid)));
        });
    }
}

fn paint(g: &Grower, mid: [f32; 2]) -> egui::ColorImage {
    let step = (WIDE / DOTS as f32) as f64;
    let spot = |i: usize, j: usize| (mid[0] as f64 + (i as f64 + 0.5 - DOTS as f64 / 2.0) * step, mid[1] as f64 + (DOTS as f64 / 2.0 - j as f64 - 0.5) * step);
    let ways: Vec<_> = g.land.roads.iter().filter(|(l, r, _)| l.dist(mid[0] as f64, mid[1] as f64).0 < WIDE as f64 * 0.75 + r.width * crate::FT).collect();
    let (snowy, sandy) = (g.lk.northern, g.lk.desert);
    let ground = if snowy { [214.0, 222.0, 232.0] } else if sandy { [214.0, 188.0, 134.0] } else { [140.0, 156.0, 104.0] };
    let mut out = Vec::with_capacity(DOTS * DOTS);
    for j in 0..DOTS {
        for i in 0..DOTS {
            let (x, y) = spot(i, j);
            let z = g.stand(x, y);
            // (lit from the north-west, so hills stand out)
            let lit = (((z - g.stand(x - 4.0, y + 4.0)) / 5.6).clamp(-0.9, 0.9) * 42.0) as f64;
            let mut c = ground.map(|v: f64| v + lit);
            let wet = g.land.water_level_near(x, y).map(|l| (l - crate::Land::drop(x, y)) as f32 - z);
            if let Some(deep) = wet.filter(|d| *d > 0.05) {
                let k = (deep as f64 / 9.0).min(1.0);
                c = if g.land.molten(x, y) { [232.0, 104.0, 44.0] } else { [96.0 - 50.0 * k, 158.0 - 56.0 * k, 186.0 - 36.0 * k] };
            } else {
                let way = ways.iter().map(|(l, r, _)| l.dist(x, y).0 - (r.width * crate::FT / 2.0).max(1.8)).fold(f64::MAX, f64::min);
                if way < 0.0 { c = [232.0, 217.0, 176.0] } else if way < step { c = [150.0, 134.0, 104.0] }
                if g.occupied.contains(&((x / 2.0).floor() as i64, (y / 2.0).floor() as i64)) && way > 0.0 { c = [98.0 + lit * 0.4, 84.0 + lit * 0.4, 92.0 + lit * 0.4] }
            }
            out.push(Color32::from_rgb(c[0].clamp(0.0, 255.0) as u8, c[1].clamp(0.0, 255.0) as u8, c[2].clamp(0.0, 255.0) as u8));
        }
    }
    egui::ColorImage::new([DOTS, DOTS], out)
}

/// What the round map marks.
#[derive(Clone, Copy, PartialEq)]
pub enum Mark { Quest, Foe, Boat, Horse, Harbor, Labyrinth }

/// A great foe she's fighting.
pub struct Great { pub name: String, pub left: f32, pub level: u32, pub worst: &'static str }

/// Everything the play screen shows, this frame.
pub struct Shown<'a> {
    pub name: &'a str,
    pub level: u32,
    /// How far to the next level, health and stamina (all 0 to 1), and health as it's written.
    pub grown: f32,
    pub health: f32,
    pub whole: f32,
    pub vigor: f32,
    pub place: &'a str,
    pub clock: String,
    pub crowns: u32,
    pub at: Vec3,
    pub yaw: f32,
    pub looks: f32,
    pub marks: Vec<(Vec3, Mark)>,
    pub great: Option<Great>,
    pub arm: &'a str,
    /// What's helping or hurting her; each move's wait and whether she's breath for it; a controller in hand; how many potions and
    /// torches; and why what she asked for couldn't be done.
    pub upon: Vec<crate::arms::Upon>,
    pub waits: [(f32, bool); 4],
    pub pad: bool,
    pub things: [u32; 2],
    pub no: Option<(&'static str, f32)>,
    /// The quest she follows: its name, what to do, how far she is, and what it brings.
    pub quest: Option<(String, String, String, String)>,
}

/// The pictures the screen keeps on the graphics card.
#[derive(Clone, Default)]
pub struct Kept { face: Option<egui::TextureHandle>, arm: Option<egui::TextureHandle>, chart: Option<(u64, egui::TextureHandle)> }

pub fn text(p: &egui::Painter, at: Pos2, to: Align2, says: &str, font: FontId, c: Color32) -> Rect {
    let s = font.size;
    let dark = Color32::from_black_alpha((c.a() as f32 * 0.62) as u8);
    for d in [vec2(0.0, s * 0.07), vec2(s * 0.05, s * 0.04), vec2(-s * 0.05, s * 0.04)] {
        p.text(at + d, to, says, font.clone(), dark);
    }
    p.text(at, to, says, font, c)
}

/// Part of a ring, from `a` to `b` (radians, clockwise from the right), its ends round.
fn arc(p: &egui::Painter, mid: Pos2, r: f32, a: f32, b: f32, wide: f32, c: Color32) {
    if b - a < 0.004 { return }
    let n = ((b - a) * r / 5.0).ceil().max(2.0) as usize;
    let at = |t: f32| mid + vec2(t.cos(), t.sin()) * r;
    p.add(Shape::line((0..=n).map(|k| at(a + (b - a) * k as f32 / n as f32)).collect(), Stroke::new(wide, c)));
    p.circle_filled(at(a), wide / 2.0, c);
    p.circle_filled(at(b), wide / 2.0, c);
}

fn bar(p: &egui::Painter, r: Rect, much: f32, c: Color32, s: f32) {
    p.rect_filled(r.expand(1.5 * s), r.height(), Color32::from_rgba_unmultiplied(255, 255, 255, 88));
    p.rect_filled(r, r.height() / 2.0, Color32::from_rgb(15, 18, 38));
    if much > 0.004 {
        p.rect_filled(Rect::from_min_size(r.min, vec2((r.width() * much.min(1.0)).max(r.height() * 0.7), r.height())), r.height() / 2.0, c);
    }
}

fn diamond(p: &egui::Painter, at: Pos2, r: f32, c: Color32, edge: Stroke) {
    p.add(Shape::convex_polygon(vec![at - vec2(0.0, r), at + vec2(r, 0.0), at + vec2(0.0, r), at - vec2(r, 0.0)], c, edge));
}

/// A round picture.
fn disc(p: &egui::Painter, tex: egui::TextureId, mid: Pos2, r: f32, uv: impl Fn(Vec2) -> Pos2) {
    let mut m = egui::Mesh::with_texture(tex);
    let v = |m: &mut egui::Mesh, d: Vec2| m.vertices.push(egui::epaint::Vertex { pos: mid + d * r, uv: uv(d), color: Color32::WHITE });
    v(&mut m, Vec2::ZERO);
    const N: u32 = 72;
    for k in 0..N {
        let a = k as f32 / N as f32 * std::f32::consts::TAU;
        v(&mut m, vec2(a.cos(), a.sin()));
        m.add_triangle(0, 1 + k, 1 + (k + 1) % N);
    }
    p.add(Shape::mesh(m));
}

/// The screen's own little pictures, drawn in lines on a square 24 across: moves (M), lines (L) and curves (C, S's written out), ends round.
const ICONS: &[(&str, &str)] = &[
    ("slash", "M4 20 C10 18 18 10 20 3 M7 21 C14 18 20 13 21 8 M4 20 L7 19"),
    ("spin", "O12 12 8 -0.3 5.2 M20 3 L20 7 L16 7 O12 12 3.5 0.1 5.1"),
    ("bolt", "M13 2 L5 14 L11 14 L10 22 L18 10 L12 10 L13 2"),
    ("moon", "M20 14.5 C18 19 14 21 11 20.4 C6 19.6 3 16 3 11.5 C3 8 6 4.4 10 3.6 C8.6 8 11 14.6 20 14.5 M17 4 L17 7 M15.5 5.5 L18.5 5.5"),
    ("potion", "M9.5 3 L14.5 3 M10.5 3 L10.5 8 L6 16.5 C5 19 6.5 21 8.7 21 L15.3 21 C17.5 21 19 19 18 16.5 L13.5 8 L13.5 3 M7.5 15 L16.5 15"),
    ("torch", "M12 21 L12 12 M9 12 L15 12 L14 15 L10 15 L9 12 M12 11 C9 9 10 6 12 3 C14 6 15 9 12 11"),
    ("shield", "M12 3 C15 5 18 5.5 20 5.5 L20 11 C20 16 16 19.5 12 21 C8 19.5 4 16 4 11 L4 5.5 C6 5.5 9 5 12 3"),
    ("helm", "M5 19 L5 12 C5 8 8 5 12 5 C16 5 19 8 19 12 L19 19 L15 19 L15 14 L13 14 L13 12 L11 12 L11 14 L9 14 L9 19 L5 19 M12 5 L12 2"),
    ("chest", "M7 4 L10 6 L14 6 L17 4 L21 7 L19 11 L19 20 L5 20 L5 11 L3 7 L7 4 M12 7 L12 20"),
    ("legs", "M7 3 L17 3 L18 21 L14 21 L12 10 L10 21 L6 21 L7 3"),
    ("boots", "M8 3 L13 3 L13 13 L19 16 C20 16.5 20 18 20 20 L7 20 C6 14 8 11 8 3 M8 8 L13 8"),
    ("glove", "M8 21 L8 15 L5 11 L6.5 9.5 L9 12 L9 4.5 C9 3 11.6 3 11.6 4.5 L11.6 10 L11.6 3.5 C11.6 2 14.2 2 14.2 3.5 L14.2 10 L14.2 4.5 C14.2 3 16.8 3 16.8 4.5 L16.8 15 L15.8 21 L8 21"),
    ("neck", "M5 3 C5 10 8 14 12 15 C16 14 19 10 19 3 M12 15 L9.5 18 L12 22 L14.5 18 L12 15"),
    ("cloak", "M9 3 L15 3 L20 20 C17 21.5 15 20.5 12 20.5 C9 20.5 7 21.5 4 20 L9 3 M9 3 C10 6 14 6 15 3"),
    ("ring", "O12 15 6 0 6.2832 M9.5 6 L14.5 6 L12 9 L9.5 6 L11 3 L13 3 L14.5 6"),
    ("bread", "M4 13 C4 9 8 7 12 7 C16 7 20 9 20 13 C20 14 19 15 18 15 L18 18 L6 18 L6 15 C5 15 4 14 4 13 M9 10 L10 12 M13 9.5 L14 11.5"),
    ("gem", "M7 4 L17 4 L21 9 L12 20 L3 9 L7 4 M3 9 L21 9 M9 9 L12 20 L15 9 L12 4 L9 9"),
    ("paper", "M6 3 L18 3 L18 21 L9 21 C7 21 6 20 6 18 L6 3 M9 8 L15 8 M9 12 L15 12 M6 17 L14 17"),
    ("book", "M12 6 C10 4 7 3.6 4 4.5 L4 18.5 C7 17.6 10 18 12 20 C14 18 17 17.6 20 18.5 L20 4.5 C17 3.6 14 4 12 6 L12 20"),
    ("check", "M5 12.5 L10 17.5 L19 7"),
    ("sun", "O12 12 3.6 0 6.2832 M12 3 L12 5 M12 19 L12 21 M3 12 L5 12 M19 12 L21 12 M5.6 5.6 L7 7 M17 17 L18.4 18.4 M5.6 18.4 L7 17 M17 7 L18.4 5.6"),
    ("leaf", "M20 4 C10 4 5 8 5 14 C5 17 7 19 10 19 C16 19 20 14 20 4 M4 21 C6 16 10 12 14 10"),
    ("flame", "M12 21 C7 21 5 17.5 6 14 C7 11 10 9 10.5 3 C14 6 14 9 14.5 11 C15.5 10.5 16 9.5 16 8.5 C19 12 19.5 21 12 21"),
    ("skull", "M8 20 L8 17 C2 13 4 4 12 4 C20 4 22 13 16 17 L16 20 L8 20 O9 11.5 1.3 0 6.2832 O15 11.5 1.3 0 6.2832 M12 17 L12 20"),
    ("snow", "M12 3 L12 21 M4.2 7.5 L19.8 16.5 M4.2 16.5 L19.8 7.5 M9.5 4.5 L12 7 L14.5 4.5 M9.5 19.5 L12 17 L14.5 19.5"),
    ("drop", "M12 3 C15 8 18 11 18 15 C18 18.5 15.5 21 12 21 C8.5 21 6 18.5 6 15 C6 11 9 8 12 3"),
    ("lungs", "M12 4 L12 11 L8 14 M12 11 L16 14 M9 7 C5 9 3 14 4 19 C7 20 9 18 9 16 L9 7 M15 7 C19 9 21 14 20 19 C17 20 15 18 15 16 L15 7"),
];

pub fn icon(p: &egui::Painter, what: &str, mid: Pos2, size: f32, c: Color32) {
    let Some((_, d)) = ICONS.iter().find(|i| i.0 == what) else { return };
    let k = size / 24.0;
    let to = |x: f32, y: f32| mid + vec2(x - 12.0, y - 12.0) * k;
    let stroke = Stroke::new(2.0 * k, c);
    let mut lines: Vec<Vec<Pos2>> = Vec::new();
    let mut words = d.split_whitespace();
    while let Some(w) = words.next() {
        let first: f32 = w[1..].parse().unwrap_or(0.0);
        let mut next = || words.next().and_then(|n| n.parse::<f32>().ok()).unwrap_or(0.0);
        match w.as_bytes()[0] {
            b'M' => { let y = next(); lines.push(vec![to(first, y)]) }
            b'L' => { let y = next(); lines.last_mut().unwrap().push(to(first, y)) }
            b'C' => {
                let l = lines.last_mut().unwrap();
                let a = *l.last().unwrap();
                let (b, e, z) = (to(first, next()), to(next(), next()), to(next(), next()));
                l.extend((1..=14).map(|i| { let t = i as f32 / 14.0; let u = 1.0 - t; pos2(0.0, 0.0) + a.to_vec2() * u * u * u + b.to_vec2() * 3.0 * u * u * t + e.to_vec2() * 3.0 * u * t * t + z.to_vec2() * t * t * t }));
            }
            _ => {
                let (y, r, from, on) = (next(), next(), next(), next());
                lines.push((0..=36).map(|i| { let a = from + on * i as f32 / 36.0; to(first + a.cos() * r, y + a.sin() * r) }).collect());
            }
        }
    }
    for l in lines {
        for q in [l[0], *l.last().unwrap()] { p.circle_filled(q, k, c); }
        p.add(Shape::line(l, stroke));
    }
}

/// A panel of the look: glass, a line round it and another inside, a gold diamond at each corner.
pub fn panel(p: &egui::Painter, r: Rect, s: f32) {
    p.rect_filled(r, 5.0 * s, Color32::from_rgba_unmultiplied(13, 16, 35, 225));
    let line = LINE.gamma_multiply(0.42);
    p.rect_stroke(r, 5.0 * s, Stroke::new(1.5 * s, line), egui::StrokeKind::Inside);
    p.rect_stroke(r.shrink(6.0 * s), 3.0 * s, Stroke::new(1.5 * s, line), egui::StrokeKind::Inside);
    for c in [r.left_top(), r.right_top(), r.left_bottom(), r.right_bottom()] { diamond(p, c, 9.5 * s, LINE, Stroke::NONE) }
}

/// Talking with somebody: what they say, and what can be said back (its picture, its words). Gives which one the pointer's on, and whether
/// it was clicked.
pub fn talking(ctx: &egui::Context, name: &str, does: &str, says: &str, ago: f32, answers: &[(&'static str, String)], on: usize, pad: bool) -> (Option<usize>, bool) {
    let rect = ctx.content_rect();
    let s = scale(rect);
    let mid = rect.center().x;
    let at = |x: f32, y: f32| pos2(mid + (x - 960.0) * s, rect.bottom() - (1080.0 - y) * s);
    let mut over = (None, false);
    egui::Area::new(egui::Id::new("talking")).order(egui::Order::Foreground).fixed_pos(rect.min).show(ctx, |ui| {
        ui.set_min_size(rect.size());
        let p = ui.painter().clone();
        // darker towards the bottom, where it's read
        let mut m = egui::Mesh::default();
        for (y, a) in [(rect.top(), 40u8), (rect.bottom() - 420.0 * s, 70), (rect.bottom(), 205)] { for x in [rect.left(), rect.right()] { m.colored_vertex(pos2(x, y), Color32::from_rgba_unmultiplied(6, 8, 24, a)) } }
        for k in [0, 2] { m.add_triangle(k, k + 1, k + 2); m.add_triangle(k + 1, k + 2, k + 3) }
        p.add(Shape::mesh(m));
        // what they say, a few words at a time
        let r = Rect::from_min_max(at(400.0, 786.0), at(1520.0, 982.0));
        panel(&p, r, s);
        let shown: String = says.chars().take((ago * 62.0) as usize).collect();
        let mut job = egui::text::LayoutJob::simple(says.to_string(), plain(32.0 * s), INK, r.width() - 106.0 * s);
        let whole = p.layout_job(job.clone());
        // (smaller if it wouldn't fit)
        let small = if whole.size().y > r.height() - 76.0 * s { 26.0 } else { 32.0 };
        job = egui::text::LayoutJob::simple(shown, plain(small * s), INK, r.width() - 106.0 * s);
        let words = p.layout_job(job);
        p.galley(r.min + vec2(53.0, 46.0) * s, words, INK);
        // who
        let (n, d) = (p.layout_no_wrap(name.to_string(), title(34.0 * s), INK), p.layout_no_wrap(does.to_string(), plain(23.0 * s), INK.gamma_multiply(0.7)));
        let tag = Rect::from_min_size(at(440.0, 752.0), vec2(n.size().x + d.size().x + 72.0 * s, 62.0 * s));
        p.rect_filled(tag, 4.0 * s, DEEP);
        p.rect_stroke(tag, 4.0 * s, Stroke::new(2.0 * s, LINE), egui::StrokeKind::Inside);
        let x = tag.left() + 32.0 * s;
        let (nw, nh, dh) = (n.size().x, n.size().y, d.size().y);
        p.galley(pos2(x, tag.center().y - nh / 2.0), n, INK);
        p.galley(pos2(x + nw + 9.0 * s, tag.center().y - dh / 2.0 + 3.0 * s), d, INK);
        // what she can say
        let from = 714.0 - 74.5 * answers.len() as f32 + 15.0;
        for (k, (what, words)) in answers.iter().enumerate() {
            let r = Rect::from_min_size(at(1130.0, from + 74.5 * k as f32), vec2(640.0, 59.5) * s);
            let said = ui.interact(r, egui::Id::new(("answer", k)), egui::Sense::click());
            if said.hovered() { over.0 = Some(k) }
            if said.clicked() { over = (Some(k), true) }
            let lit = k == on;
            p.rect_filled(r, 5.0 * s, if lit { GOLD } else { Color32::from_rgba_unmultiplied(13, 16, 35, 225) });
            if !lit { p.rect_stroke(r, 5.0 * s, Stroke::new(1.5 * s, LINE.gamma_multiply(0.42)), egui::StrokeKind::Inside); }
            let c = if lit { DEEP } else { INK };
            icon(&p, what, pos2(r.left() + 42.0 * s, r.center().y), 28.0 * s, c);
            p.text(pos2(r.left() + 72.0 * s, r.center().y), Align2::LEFT_CENTER, words, if lit { strong(26.0 * s) } else { plain(26.0 * s) }, c);
        }
        keys(&p, at(1640.0, 1026.0), if pad { "X: choose    A: next    Start: leave" } else { "E: choose    Space: next    Esc: leave" }, s * 0.86, false);
    });
    over
}

/// How big everything is on this screen.
pub fn scale(rect: Rect) -> f32 {
    (rect.height() / 1080.0).min(rect.width() / 1180.0).max(0.45)
}

/// Keys and what they do (`E: go in    Esc: leave`), each key in its own little frame, in a row about `mid`.
pub fn keys(p: &egui::Painter, mid: Pos2, says: &str, s: f32, back: bool) {
    let (key_f, word_f) = (strong(23.0 * s), plain(27.0 * s));
    let parts: Vec<(Option<std::sync::Arc<egui::Galley>>, std::sync::Arc<egui::Galley>)> = says.split("    ").map(|part| {
        // (a key's name is short: "The Baker: ..." isn't one)
        let (k, what) = part.split_once(": ").filter(|(k, _)| k.chars().count() < 22 && !says.contains("  :")).unwrap_or(("", part));
        let mut what = what.trim().to_string();
        if !k.is_empty() { if let Some(c) = what.get(..1) { what = c.to_uppercase() + &what[1..] } }
        ((!k.is_empty()).then(|| p.layout_no_wrap(k.trim().to_string(), key_f.clone(), LINE)), p.layout_no_wrap(what, word_f.clone(), INK))
    }).collect();
    let (gap, pad) = (30.0 * s, 9.0 * s);
    let one = |k: &Option<std::sync::Arc<egui::Galley>>, w: &egui::Galley| w.size().x + k.as_ref().map_or(0.0, |k| k.size().x.max(16.0 * s) + pad * 2.0 + 10.0 * s);
    let whole: f32 = parts.iter().map(|(k, w)| one(k, w)).sum::<f32>() + gap * (parts.len() - 1) as f32;
    let tall = 38.0 * s;
    if back {
        let r = Rect::from_center_size(mid, vec2(whole + 52.0 * s, tall + 26.0 * s));
        p.rect_filled(r, 6.0 * s, GLASS);
        p.rect_stroke(r, 6.0 * s, Stroke::new(1.5 * s, LINE.gamma_multiply(0.42)), egui::StrokeKind::Inside);
    }
    let mut x = mid.x - whole / 2.0;
    for (k, w) in parts {
        let next = x + one(&k, &w) + gap;
        if let Some(k) = k {
            let r = Rect::from_min_size(pos2(x, mid.y - tall / 2.0), vec2(k.size().x.max(16.0 * s) + pad * 2.0, tall));
            p.rect_filled(r, 7.0 * s, DEEP);
            p.rect_stroke(r, 7.0 * s, Stroke::new(1.6 * s, LINE), egui::StrokeKind::Inside);
            p.galley(r.center() - k.size() / 2.0, k, LINE);
            x = r.right() + 10.0 * s;
        }
        p.galley(pos2(x, mid.y - w.size().y / 2.0), w, INK);
        x = next;
    }
}

/// Draws it. `photos`: new pictures of her face and of what she holds, once; `chart`: the country round her.
pub fn show(ctx: &egui::Context, d: &Shown, photos: [Option<egui::ColorImage>; 2], chart: &mut Chart) {
    let id = egui::Id::new("neverdeep pictures");
    let mut kept = ctx.data(|m| m.get_temp::<Kept>(id)).unwrap_or_default();
    let [face, arm] = photos;
    if let Some(i) = face { kept.face = Some(ctx.load_texture("her face", i, egui::TextureOptions::LINEAR)) }
    if let Some(i) = arm { kept.arm = Some(ctx.load_texture("in hand", i, egui::TextureOptions::LINEAR)) }
    if let (Some(i), Some((_, n))) = (chart.fresh.take(), chart.done) { kept.chart = Some((n, ctx.load_texture("the country", i, egui::TextureOptions::LINEAR))) }
    ctx.data_mut(|m| m.insert_temp(id, kept.clone()));

    let rect = ctx.content_rect();
    let s = scale(rect);
    let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::new("play screen")));
    // the picture's a little darker behind what's written
    let shade = |y0: f32, y1: f32, a: u8, b: u8| {
        let mut m = egui::Mesh::default();
        for (y, c) in [(y0, a), (y1, b)] { for x in [rect.left(), rect.right()] { m.colored_vertex(pos2(x, y), Color32::from_rgba_unmultiplied(6, 8, 24, c)) } }
        m.add_triangle(0, 1, 2); m.add_triangle(1, 2, 3);
        p.add(Shape::mesh(m));
    };
    shade(rect.top(), rect.top() + 190.0 * s, 100, 0);
    shade(rect.bottom() - 260.0 * s, rect.bottom(), 0, 140);

    // herself, her health a ring round her
    let mid = pos2(rect.left() + 166.0 * s, rect.bottom() - 154.0 * s);
    let (from, turn) = (std::f32::consts::PI * 0.75, std::f32::consts::PI * 1.5);
    p.circle_filled(mid, 108.0 * s, GLASS);
    arc(&p, mid, 99.0 * s, from, from + turn, 17.0 * s, Color32::from_rgba_unmultiplied(8, 10, 24, 190));
    let low = d.health < 0.3;
    let beat = if low { 0.72 + 0.28 * (ctx.input(|i| i.time) as f32 * 7.0).sin() } else { 1.0 };
    arc(&p, mid, 99.0 * s, from, from + turn * d.health.clamp(0.0, 1.0), 13.0 * s, HEALTH.gamma_multiply(beat));
    if let Some(t) = &kept.face {
        disc(&p, t.id(), mid, 82.0 * s, |d| pos2(0.5 + d.x * 0.5, 0.5 + d.y * 0.5));
    } else {
        p.circle_filled(mid, 82.0 * s, DEEP);
        text(&p, mid, Align2::CENTER_CENTER, &d.name.chars().take(1).collect::<String>(), title(80.0 * s), LINE);
    }
    p.circle_stroke(mid, 82.0 * s, Stroke::new(3.0 * s, LINE));
    let tag = Rect::from_center_size(mid + vec2(0.0, 97.0 * s), vec2(66.0, 44.0) * s);
    p.rect_filled(tag, 22.0 * s, DEEP);
    p.rect_stroke(tag, 22.0 * s, Stroke::new(2.0 * s, LINE), egui::StrokeKind::Inside);
    p.text(tag.center(), Align2::CENTER_CENTER, d.level.to_string(), title(29.0 * s), INK);
    let x = mid.x + 130.0 * s;
    let y = rect.bottom() - 58.0 * s;
    text(&p, pos2(x, y - 128.0 * s), Align2::LEFT_BOTTOM, d.name, title(33.0 * s), Color32::WHITE);
    let n = text(&p, pos2(x, y - 90.0 * s), Align2::LEFT_BOTTOM, &format!("{:.0}", d.health * d.whole), strong(32.0 * s), Color32::WHITE);
    text(&p, pos2(n.right() + 7.0 * s, y - 92.0 * s), Align2::LEFT_BOTTOM, &format!("/ {:.0}", d.whole), strong(24.0 * s), Color32::WHITE);
    let green = if d.vigor < 0.2 { Color32::from_rgb(240, 190, 90) } else { VIGOR };
    bar(&p, Rect::from_min_size(pos2(x, y - 78.0 * s), vec2(300.0, 12.0) * s), d.vigor, green, s);
    bar(&p, Rect::from_min_size(pos2(x, y - 50.0 * s), vec2(220.0, 5.0) * s), d.grown, GOLD, s);

    // what's helping her, and what's hurting her
    for (k, u) in d.upon.iter().take(6).enumerate() {
        let r = Rect::from_min_size(pos2(x + 56.0 * s * k as f32, y - 32.0 * s), vec2(46.0, 46.0) * s);
        p.rect_filled(r, 6.0 * s, GLASS);
        p.rect_stroke(r, 6.0 * s, Stroke::new(1.5 * s, LINE.gamma_multiply(0.42)), egui::StrokeKind::Inside);
        use crate::arms::Upon as U;
        let (what, c) = match u { U::Torch => ("sun", GOLD), U::Mending => ("leaf", VIGOR), U::Spent => ("lungs", HEALTH), U::Burning => ("flame", HEALTH), U::Poisoned => ("skull", HEALTH), U::Chilled => ("snow", HEALTH), U::Numbed => ("bolt", HEALTH), U::Soaked => ("drop", HEALTH) };
        icon(&p, what, r.center(), 28.0 * s, c);
    }

    // her four moves
    for (k, what) in ["slash", "spin", "bolt", "moon"].into_iter().enumerate() {
        let c = pos2(rect.center().x + (k as f32 - 1.5) * 108.0 * s, rect.bottom() - 133.0 * s);
        let (wait, able) = d.waits[k];
        let r = 47.0 * s;
        let edge = [(0.0, -r), (r, 0.0), (0.0, r), (-r, 0.0)].map(|(x, y)| c + vec2(x, y));
        // (its corners a little rounded)
        let mut line = Vec::new();
        for i in 0..4 {
            let (a, b, z) = (edge[(i + 3) % 4], edge[i], edge[(i + 1) % 4]);
            let (from, to) = (b + (a - b) * 0.14, b + (z - b) * 0.14);
            line.extend((0..=5).map(|q| { let q = q as f32 / 5.0; let (m, n) = (from + (b - from) * q, b + (to - b) * q); m + (n - m) * q }));
        }
        p.add(Shape::convex_polygon(line, GLASS, Stroke::new(2.3 * s, if able { LINE } else { LINE.gamma_multiply(0.5) })));
        icon(&p, what, c, 54.0 * s, INK.gamma_multiply(if wait > 0.0 { 0.35 } else if able { 1.0 } else { 0.5 }));
        if wait > 0.0 { text(&p, c, Align2::CENTER_CENTER, &format!("{:.0}", wait.ceil()), title(40.0 * s), Color32::WHITE); }
        let key = Rect::from_center_size(c + vec2(0.0, 58.0 * s), vec2(34.0, 34.0) * s);
        p.rect_filled(key, 6.0 * s, DEEP);
        p.rect_stroke(key, 6.0 * s, Stroke::new(1.5 * s, LINE), egui::StrokeKind::Inside);
        p.text(key.center(), Align2::CENTER_CENTER, if d.pad { ["X", "Y", "B", "A"][k] } else { ["1", "2", "3", "4"][k] }, strong(20.0 * s), LINE);
    }
    if let Some((why, ago)) = d.no {
        let a = ((1.6 - ago) / 0.5).clamp(0.0, 1.0);
        text(&p, pos2(rect.center().x, rect.bottom() - 226.0 * s), Align2::CENTER_CENTER, why, plain(27.0 * s), INK.gamma_multiply(a));
    }

    // what's to hand: potions and torches
    for (k, (what, c)) in [("potion", HEALTH), ("torch", GOLD)].into_iter().enumerate() {
        let r = Rect::from_min_size(pos2(rect.right() - (522.0 - 108.0 * k as f32) * s, rect.bottom() - 144.0 * s), vec2(92.0, 92.0) * s);
        p.rect_filled(r, 6.0 * s, GLASS);
        p.rect_stroke(r, 6.0 * s, Stroke::new(1.5 * s, LINE.gamma_multiply(0.42)), egui::StrokeKind::Inside);
        icon(&p, what, r.center(), 55.0 * s, c.gamma_multiply(if d.things[k] > 0 { 1.0 } else { 0.35 }));
        p.text(r.right_bottom() - vec2(9.0, 5.0) * s, Align2::RIGHT_BOTTOM, d.things[k].to_string(), strong(20.0 * s), INK);
    }

    // what's in her hand
    if let Some(t) = &kept.arm {
        let r = Rect::from_min_max(pos2(rect.right() - 306.0 * s, rect.bottom() - 180.0 * s), pos2(rect.right() - 56.0 * s, rect.bottom() - 52.0 * s));
        p.rect_filled(r, 6.0 * s, GLASS);
        // (a wide window on a square picture)
        let k = r.height() / r.width() / 2.0;
        p.with_clip_rect(r.shrink(2.0 * s)).image(t.id(), r, Rect::from_min_max(pos2(0.0, 0.5 - k), pos2(1.0, 0.5 + k)), Color32::WHITE);
        p.rect_stroke(r, 6.0 * s, Stroke::new(1.6 * s, LINE), egui::StrokeKind::Inside);
        if !d.arm.is_empty() { text(&p, r.left_top() - vec2(0.0, 8.0 * s), Align2::LEFT_BOTTOM, d.arm, plain(23.0 * s), INK); }
    }

    // where she is
    let r = 118.0 * s;
    let m = pos2(rect.right() - 174.0 * s, rect.top() + 162.0 * s);
    let mut words = rect.right() - 56.0 * s;
    if let (Some((_, t)), Some((c, _))) = (&kept.chart, chart.done) {
        words = m.x - r - 22.0 * s;
        let here = vec2((d.at.x - c[0]) / WIDE, -(d.at.y - c[1]) / WIDE);
        disc(&p, t.id(), m, r, |q| pos2(0.5, 0.5) + here + q * (SHOWN / WIDE / 2.0));
        // which way she's looking
        let look = -d.looks;
        let mut cone = egui::Mesh::default();
        cone.colored_vertex(m, Color32::from_white_alpha(120));
        for k in 0..=12 { let a = look + (k as f32 / 12.0 - 0.5) * 1.05; cone.colored_vertex(m + vec2(a.cos(), a.sin()) * r * 0.86, Color32::from_white_alpha(0)); }
        for k in 0..12 { cone.add_triangle(0, k + 1, k + 2) }
        p.add(Shape::mesh(cone));
        for (at, what) in &d.marks {
            let mut q = vec2(at.x - d.at.x, d.at.y - at.y) * (2.0 * r / SHOWN);
            let far = q.length() > r - 12.0 * s;
            if far && matches!(what, Mark::Foe) { continue }
            if far { q = q.normalized() * (r - 9.0 * s) }
            let dark = Stroke::new(1.8 * s, Color32::from_rgb(34, 30, 44));
            match what {
                Mark::Quest => diamond(&p, m + q, 12.0 * s, Color32::from_rgb(255, 211, 77), dark),
                Mark::Foe => { p.circle(m + q, 6.5 * s, Color32::from_rgb(226, 87, 74), dark); }
                Mark::Boat => diamond(&p, m + q, 10.0 * s, Color32::from_rgb(110, 190, 255), dark),
                Mark::Horse => diamond(&p, m + q, 9.0 * s, Color32::from_rgb(222, 170, 110), dark),
                Mark::Harbor => diamond(&p, m + q, 10.0 * s, Color32::from_rgb(79, 208, 200), dark),
                Mark::Labyrinth => diamond(&p, m + q, 10.0 * s, Color32::from_rgb(180, 128, 242), dark),
            }
        }
        let (f, l) = (vec2(d.yaw.cos(), -d.yaw.sin()), vec2(d.yaw.sin(), d.yaw.cos()));
        let tip = m + f * 14.0 * s;
        for (w, c) in [(1.35, Color32::from_rgb(34, 48, 76)), (1.0, Color32::WHITE)] {
            let at = |v: Vec2| m + (v - vec2(0.0, 0.0)) * w;
            let (a, b, t) = (at(l * 9.0 * s - f * 10.0 * s), at(-l * 9.0 * s - f * 10.0 * s), m + (tip - m) * w);
            let notch = at(-f * 4.0 * s);
            p.add(Shape::convex_polygon(vec![t, a, notch], c, Stroke::NONE));
            p.add(Shape::convex_polygon(vec![t, notch, b], c, Stroke::NONE));
        }
        p.circle_stroke(m, r, Stroke::new(4.0 * s, LINE));
        let north = m - vec2(0.0, r);
        p.circle(north, 16.0 * s, DEEP, Stroke::new(2.0 * s, LINE));
        p.text(north, Align2::CENTER_CENTER, "N", title(20.0 * s), INK);
    }
    let top = rect.top() + 60.0 * s;
    text(&p, pos2(words, top), Align2::RIGHT_TOP, d.place, title(31.0 * s), Color32::WHITE);
    text(&p, pos2(words, top + 40.0 * s), Align2::RIGHT_TOP, &d.clock, plain(24.0 * s), INK);
    text(&p, pos2(words, top + 80.0 * s), Align2::RIGHT_TOP, &format!("{} crowns", thousands(d.crowns)), strong(24.0 * s), GOLD);

    // what she's after
    if let Some((name, what, far, brings)) = &d.quest {
        // (darker behind it: it's read over lamps and snow)
        let mut m = egui::Mesh::default();
        let (w, h) = (560.0 * s, 210.0 * s);
        for (y, a) in [(0.0, 150u8), (0.62 * h, 120), (h, 0)] { for (x, k) in [(0.0, 1.0), (0.55 * w, 0.75), (w, 0.0)] { m.colored_vertex(rect.min + vec2(x, y), Color32::from_rgba_unmultiplied(6, 8, 24, (a as f32 * k) as u8)) } }
        for j in 0..2 { for i in 0..2 { let q = j * 3 + i; m.add_triangle(q, q + 1, q + 3); m.add_triangle(q + 1, q + 3, q + 4) } }
        p.add(Shape::mesh(m));
        let (x, y) = (rect.left() + 68.0 * s, rect.top() + 68.0 * s);
        let tall = [vec2(0.0, -17.0), vec2(10.0, 0.0), vec2(0.0, 17.0), vec2(-10.0, 0.0)].map(|v| pos2(x, y) + v * s);
        p.add(Shape::convex_polygon(tall.to_vec(), Color32::from_rgb(255, 211, 77), Stroke::new(1.8 * s, Color32::from_rgb(90, 66, 16))));
        let x = x + 28.0 * s;
        text(&p, pos2(x, y), Align2::LEFT_CENTER, name, title(29.0 * s), Color32::WHITE);
        let w = text(&p, pos2(x, y + 38.0 * s), Align2::LEFT_CENTER, what, plain(24.0 * s), INK);
        text(&p, pos2(w.right() + 12.0 * s, y + 38.0 * s), Align2::LEFT_CENTER, far, strong(24.0 * s), Color32::WHITE);
        text(&p, pos2(x, y + 70.0 * s), Align2::LEFT_CENTER, brings, plain(22.0 * s), INK.gamma_multiply(0.85));
    }

    // the great foe
    if let Some(g) = &d.great {
        let c = rect.center().x;
        let (y, w) = (rect.top() + 100.0 * s, 610.0 * s);
        text(&p, pos2(c, y - 16.0 * s), Align2::CENTER_BOTTOM, &g.name, title(37.0 * s), Color32::WHITE);
        bar(&p, Rect::from_center_size(pos2(c, y), vec2(w, 14.0 * s)), g.left, HEALTH, s);
        for x in [-1.0, 1.0] { diamond(&p, pos2(c + x * (w / 2.0 + 20.0 * s), y), 9.0 * s, LINE, Stroke::NONE) }
        text(&p, pos2(c, y + 15.0 * s), Align2::CENTER_TOP, &format!("Level {}  \u{b7}  weak to {}", g.level, g.worst), plain(23.0 * s), INK);
    }
}

pub fn thousands(n: u32) -> String {
    if n < 1000 { n.to_string() } else { format!("{},{:03}", thousands(n / 1000), n % 1000) }
}

/// What she's learned by fighting: kept in `life.json`, with her crowns.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Life {
    #[serde(default)]
    pub learned: u32,
    #[serde(default)]
    pub crowns: Option<u32>,
    #[serde(default = "three")]
    pub potions: u32,
    #[serde(default = "three")]
    pub torches: u32,
    /// What she's been asked to do and how far she is, and which of it she's following.
    #[serde(default)]
    pub quests: std::collections::BTreeMap<String, crate::quests::Taken>,
    #[serde(default)]
    pub follows: Option<String>,
    /// Everything else she carries, what she's wearing with it.
    #[serde(default = "first_things")]
    pub bag: Vec<crate::things::Thing>,
}

/// What she sets out with: her coat, her blade, some bread.
fn first_things() -> Vec<crate::things::Thing> {
    use crate::things::{Thing, FIRST_BLADE, OWN};
    vec![Thing { on: true, ..Thing::new(OWN, 2) }, Thing { on: true, ..Thing::new(FIRST_BLADE, 2) }, Thing { n: 2, ..Thing::new("bread", 0) }]
}

fn three() -> u32 { 3 }

impl Default for Life {
    fn default() -> Life { Life { learned: 0, crowns: None, potions: 3, torches: 3, quests: Default::default(), follows: None, bag: first_things() } }
}

/// All that's been learned by the time a level's reached.
fn needs(level: u32) -> u32 {
    (55.0 * (level.saturating_sub(1) as f32).powf(1.9)).round() as u32
}

impl Life {
    fn file() -> std::path::PathBuf { crate::colossus::regions().join("life.json") }

    /// As it was left. (A file that can't be read is set aside, never written over.)
    pub fn read() -> Life {
        let f = Life::file();
        let Ok(s) = std::fs::read_to_string(&f) else { return Life::default() };
        serde_json::from_str(&s).unwrap_or_else(|e| {
            eprintln!("her life can't be read ({e}): kept as life.broken.json");
            let _ = std::fs::copy(&f, f.with_extension("broken.json"));
            Life::default()
        })
    }

    pub fn keep(&self) {
        let (f, new) = (Life::file(), Life::file().with_extension("new"));
        if let Err(e) = std::fs::write(&new, serde_json::to_string(self).unwrap_or_default()).and_then(|_| std::fs::rename(&new, &f)) {
            eprintln!("her life wasn't kept: {e}");
        }
    }

    pub fn level(&self) -> u32 {
        (2..=100).take_while(|l| self.learned >= needs(*l)).count() as u32 + 1
    }

    /// How far to the next (0 to 1).
    pub fn on_the_way(&self) -> f32 {
        let l = self.level();
        (self.learned - needs(l)) as f32 / (needs(l + 1) - needs(l)).max(1) as f32
    }
}

/// What beating one teaches, by its stage.
pub fn teaches(stage: u32) -> u32 {
    (9.0 * (stage.max(1) as f32).powf(1.45)).round() as u32
}

/// The clock as one would say it.
pub fn clock(hour: f32) -> String {
    let (h, m) = (hour as u32 % 24, (hour.fract() * 60.0) as u32);
    let part = match h { 5..=11 => "in the morning", 12..=16 => "in the afternoon", 17..=20 => "in the evening", _ => "at night" };
    format!("{}:{m:02} {part}", if h % 12 == 0 { 12 } else { h % 12 })
}
