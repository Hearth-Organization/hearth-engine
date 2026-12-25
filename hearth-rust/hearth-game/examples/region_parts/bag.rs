//! The bag, as the owner chose it (Midnight, screen 2): what she has on down both sides of her, what it all comes to, everything
//! she carries by its picture, and the one she's looking at. `play.rs` does what's asked here.

use crate::hud::{icon, keys, panel, plain, scale, strong, thousands, title, DEEP, GOLD, INK, LINE, VIGOR};
use crate::things::{Spot, Sum, Thing, GRADES, MOST};
use egui::{pos2, vec2, Align2, Color32, Rect, Shape, Stroke, StrokeKind};

pub const FILTERS: [&str; 7] = ["All", "Weapons", "Armor", "Potions", "Food", "Magic", "Keys"];
pub const TABS: [&str; 6] = ["Bag", "Character", "Evolution", "Map", "Journal", "Bestiary"];
const COLUMNS: usize = 6;
const ROWS: usize = 5;

pub fn grade_color(g: u8) -> Color32 {
    [Color32::from_rgb(174, 180, 196), Color32::from_rgb(108, 192, 112), Color32::from_rgb(90, 162, 240), Color32::from_rgb(180, 128, 242), Color32::from_rgb(242, 169, 60)][g as usize % 5]
}

/// What a place in the grid holds: one of the bag's things, or the potions or torches she has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell { Thing(usize), Potions, Torches }

/// What's in the grid under a filter, in order.
pub fn cells(bag: &[Thing], potions: u32, torches: u32, filter: usize) -> Vec<Cell> {
    let is = |t: &Thing| match filter { 0 => true, 1 => t.spot() == Some(Spot::Main), 2 => t.spot().is_some_and(|s| s != Spot::Main), 4 => t.is_food(), _ => false };
    let order = |k: &usize| { let t = &bag[*k]; (t.spot().map_or(20, |s| s as usize), u8::MAX - t.grade, !t.on, *k) };
    let mut things: Vec<usize> = (0..bag.len()).filter(|k| is(&bag[*k])).collect();
    things.sort_by_key(order);
    let mut out: Vec<Cell> = things.iter().filter(|k| !bag[**k].is_food()).map(|k| Cell::Thing(*k)).collect();
    if matches!(filter, 0 | 3) && potions > 0 { out.push(Cell::Potions) }
    if filter == 0 && torches > 0 { out.push(Cell::Torches) }
    out.extend(things.iter().filter(|k| bag[**k].is_food()).map(|k| Cell::Thing(*k)));
    out
}

/// What's shown.
pub struct Shown<'a> {
    pub bag: &'a [Thing],
    pub cells: &'a [Cell],
    pub filter: usize,
    pub on: usize,
    pub first_row: usize,
    pub compare: bool,
    pub now: &'a Sum,
    /// What it would all come to with the picked one on.
    pub then: Option<Sum>,
    pub crowns: u32,
    /// How many potions and torches.
    pub counts: (u32, u32),
    /// Something to tell her (why it can't go on, what's just happened).
    pub says: &'a str,
    pub pad: bool,
}

/// What she did with the pointer.
#[derive(Default)]
pub struct Did { pub over: Option<usize>, pub clicked: bool, pub filter: Option<usize>, pub off: Option<Spot>, pub wheel: i32 }

/// The pictures of things, kept on the card by design.
pub type Pictures = std::collections::HashMap<String, egui::TextureHandle>;

fn cell(p: &egui::Painter, r: Rect, grade: Option<u8>, s: f32) {
    p.rect_filled(r, 6.0 * s, Color32::from_rgba_unmultiplied(60, 70, 130, 92));
    if let Some(g) = grade {
        // its fineness, from below
        let c = grade_color(g);
        let mut m = egui::Mesh::default();
        for (y, a) in [(r.top() + 2.0 * s, 0u8), (r.bottom() - 3.0 * s, 118)] { for x in [r.left() + 1.5 * s, r.right() - 1.5 * s] { m.colored_vertex(pos2(x, y), Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)) } }
        m.add_triangle(0, 1, 2); m.add_triangle(1, 2, 3);
        p.add(Shape::mesh(m));
        p.rect_filled(Rect::from_min_max(pos2(r.left() + 1.0 * s, r.bottom() - 5.0 * s), r.right_bottom() - vec2(1.0, 0.0) * s), 2.0 * s, c);
    }
    p.rect_stroke(r, 6.0 * s, Stroke::new(1.5 * s, LINE.gamma_multiply(0.36)), StrokeKind::Inside);
}

fn picture(p: &egui::Painter, r: Rect, t: &Thing, pictures: &Pictures, s: f32) {
    let spot = t.spot();
    if matches!(spot, Some(Spot::Main | Spot::Off)) {
        if let Some(i) = pictures.get(&t.design) {
            p.with_clip_rect(r.shrink(2.0 * s).intersect(p.clip_rect())).image(i.id(), r.shrink(3.0 * s), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        return;
    }
    let (what, c) = if t.is_food() { ("bread", INK) } else { (spot.map_or("gem", Spot::icon), if matches!(spot, Some(Spot::Ring | Spot::Neck)) { GOLD } else { INK }) };
    icon(p, what, r.center(), r.width() * 0.58, c);
}

/// The row of screens along the top; those not made yet are faint.
pub fn tabs(p: &egui::Painter, at: &dyn Fn(f32, f32) -> egui::Pos2, on: usize, s: f32) {
    let key = |x: f32, k: &str| {
        let r = Rect::from_min_size(at(x, 51.0), vec2(34.0, 34.0) * s);
        p.rect_filled(r, 6.0 * s, DEEP);
        p.rect_stroke(r, 6.0 * s, Stroke::new(1.5 * s, LINE), StrokeKind::Inside);
        p.text(r.center(), Align2::CENTER_CENTER, k, strong(20.0 * s), LINE);
    };
    key(84.0, "Q");
    let mut x = at(171.0, 0.0).x;
    for (k, t) in TABS.iter().enumerate() {
        let c = if k == on { INK } else { INK.gamma_multiply(0.5) };
        let r = p.text(pos2(x, at(0.0, 62.0).y), Align2::LEFT_CENTER, *t, title(28.0 * s), c);
        if k == on { p.rect_filled(Rect::from_min_size(pos2(r.left(), at(0.0, 88.0).y), vec2(r.width(), 3.0 * s)), 1.0, GOLD); }
        x = r.right() + 44.0 * s;
    }
    key(1004.0, "R");
}

/// The panel about one thing. `than`: what's on in its place, to set it against.
fn about(p: &egui::Painter, r: Rect, t: &Thing, than: Option<&Thing>, s: f32) {
    let solid = r.shrink(1.0);
    p.rect_filled(solid, 5.0 * s, DEEP);
    panel(p, r, s);
    let (x, wide) = (r.left() + 33.0 * s, r.width() - 66.0 * s);
    let mut y = r.top() + 39.0 * s;
    p.text(pos2(x, y), Align2::LEFT_CENTER, t.sort(), strong(21.0 * s), grade_color(t.grade));
    y += 32.0 * s;
    let name = p.layout(t.name(), title(28.0 * s), INK, wide);
    p.galley(pos2(x, y - 16.0 * s), name.clone(), INK);
    y += name.size().y - 2.0 * s;
    let mut row = |what: &str, much: String, more: Option<f32>| {
        p.text(pos2(x, y), Align2::LEFT_CENTER, what, plain(23.0 * s), INK);
        let mut right = r.right() - 33.0 * s;
        if let Some(m) = more.filter(|m| m.abs() >= 0.5) {
            let q = p.text(pos2(right, y), Align2::RIGHT_CENTER, format!("{m:+.0}"), strong(23.0 * s), if m > 0.0 { VIGOR } else { crate::hud::HEALTH });
            right = q.left() - 6.0 * s;
        }
        p.text(pos2(right, y), Align2::RIGHT_CENTER, much, strong(23.0 * s), INK);
        y += 29.0 * s;
    };
    let spot = t.spot();
    if spot == Some(Spot::Main) {
        row("Attack", format!("{:.0}", t.attack() * 10.0), Some((t.attack() - than.map_or(6.0, |o| o.attack())) * 10.0).filter(|_| !t.on));
        row("Swing", t.swing().into(), None);
    } else if t.defense() > 0.0 || matches!(spot, Some(s) if !matches!(s, Spot::Ring | Spot::Neck)) {
        row("Defense", format!("{:.0}", t.defense()), Some(t.defense() - than.map_or(0.0, |o| o.defense())).filter(|_| !t.on));
    }
    row("Weight", { let w = t.pounds(); if w.fract() == 0.0 { format!("{w:.0} lb") } else { format!("{w:.1} lb") } }, None);
    row("Worth", format!("{} crowns", thousands(t.worth())), None);
    let says = t.says();
    if !says.is_empty() {
        let g = p.layout(says, plain(22.0 * s), GOLD, wide);
        p.galley(pos2(x, y - 6.0 * s), g, GOLD);
    }
}

fn tall(p: &egui::Painter, t: &Thing, s: f32) -> f32 {
    let wide = 354.0 * s;
    let rows = if t.spot() == Some(Spot::Main) { 4.0 } else if t.defense() > 0.0 || matches!(t.spot(), Some(q) if !matches!(q, Spot::Ring | Spot::Neck)) { 3.0 } else { 2.0 };
    let says = t.says();
    let h = if says.is_empty() { 0.0 } else { p.layout(says, plain(22.0 * s), GOLD, wide).size().y + 8.0 * s };
    (39.0 + 32.0 + rows * 29.0 + 18.0) * s + p.layout(t.name(), title(28.0 * s), INK, wide).size().y + h
}

pub fn show(ctx: &egui::Context, d: &Shown, pictures: &Pictures) -> Did {
    let rect = ctx.content_rect();
    let s = scale(rect);
    let mid = rect.center();
    let at = |x: f32, y: f32| pos2(mid.x + (x - 960.0) * s, mid.y + (y - 540.0) * s);
    let mut did = Did::default();
    egui::Area::new(egui::Id::new("bag")).order(egui::Order::Foreground).fixed_pos(rect.min).show(ctx, |ui| {
        ui.set_min_size(rect.size());
        let p = ui.painter().clone();
        // darker at the top and to the right, where it's read
        let veil = |a: [(f32, u8); 4], across: bool| {
            let mut m = egui::Mesh::default();
            for (t, k) in a {
                let c = Color32::from_rgba_unmultiplied(13, 17, 41, k);
                let (q, w) = if across { let x = rect.left() + rect.width() * t; (pos2(x, rect.top()), pos2(x, rect.bottom())) } else { let y = rect.top() + rect.height() * t; (pos2(rect.left(), y), pos2(rect.right(), y)) };
                m.colored_vertex(q, c); m.colored_vertex(w, c);
            }
            for k in 0..3 { let k = k * 2; m.add_triangle(k, k + 1, k + 2); m.add_triangle(k + 1, k + 2, k + 3) }
            p.add(Shape::mesh(m));
        };
        veil([(0.0, 224), (0.14, 0), (0.5, 0), (1.0, 90)], false);
        veil([(0.0, 205), (0.19, 120), (0.32, 70), (0.46, 188)], true);
        p.rect_filled(Rect::from_min_max(pos2(rect.left() + rect.width() * 0.46, rect.top()), rect.max), 0.0, Color32::from_rgba_unmultiplied(13, 17, 41, 188));
        tabs(&p, &at, 0, s);

        // what she has on
        for (k, spot) in Spot::ALL.into_iter().enumerate() {
            let (x, y) = (if k < 5 { 84.0 } else { 660.0 }, 148.0 + 111.0 * (k % 5) as f32);
            let r = Rect::from_min_size(at(x, y), vec2(92.0, 92.0) * s);
            let t = d.bag.iter().find(|t| t.on && t.spot() == Some(spot));
            cell(&p, r, t.map(|t| t.grade), s);
            match t { Some(t) if matches!(spot, Spot::Main | Spot::Off) => picture(&p, r, t, pictures, s), Some(_) => icon(&p, spot.icon(), r.center(), 54.0 * s, INK), None => icon(&p, spot.icon(), r.center(), 54.0 * s, INK.gamma_multiply(0.72)) }
            let own = d.bag.iter().any(|t| t.on && t.design == crate::things::OWN);
            let gown = d.bag.iter().any(|t| t.on && t.spot() == Some(Spot::Body) && hearth_game::gear::is_gown(&t.design));
            let two = d.bag.iter().any(|t| t.on && t.two_handed());
            let name = match (t, spot) { (Some(t), _) => t.name(), (None, Spot::Legs | Spot::Feet) if own => "With her coat".into(), (None, Spot::Legs) if gown => "With her gown".into(), (None, Spot::Off) if two => "Both hands full".into(), _ => "None".into() };
            let g = p.layout(name, strong(23.0 * s), INK, 168.0 * s);
            let tx = r.right() + 16.0 * s;
            let h = g.size().y + 22.0 * s;
            crate::hud::text(&p, pos2(tx, r.center().y - h / 2.0 + 10.0 * s), Align2::LEFT_CENTER, spot.says(), plain(20.0 * s), INK.gamma_multiply(0.88));
            p.galley_with_override_text_color(pos2(tx + 1.0 * s, r.center().y - h / 2.0 + 24.0 * s), g.clone(), Color32::from_black_alpha(170));
            p.galley(pos2(tx, r.center().y - h / 2.0 + 22.0 * s), g, INK);
            if ui.interact(r, egui::Id::new(("worn", k)), egui::Sense::click()).clicked() && t.is_some() { did.off = Some(spot) }
        }

        // what it comes to
        let r = Rect::from_min_size(at(84.0, 724.0), vec2(852.0, 136.0) * s);
        panel(&p, r, s);
        let more = |f: fn(&Sum) -> f32| d.then.as_ref().map(|t| f(t) - f(d.now)).filter(|m| m.abs() >= 0.5);
        let stats: [(&str, String, Option<f32>, f32); 5] = [
            ("Attack", format!("{:.0}", d.now.attack * 10.0), more(|q| q.attack * 10.0), 163.0),
            ("Defense", format!("{:.0}", d.now.defense), more(|q| q.defense), 324.0),
            ("Magic", "\u{2013}".into(), None, 473.0),
            ("Speed", format!("{:.0}", d.now.pace * 100.0), more(|q| q.pace * 100.0), 613.0),
            ("Carrying", format!("{:.0} / {MOST:.0} lb", d.now.carrying), None, 811.0),
        ];
        for (what, much, m, x) in stats {
            p.text(at(x, 768.0), Align2::CENTER_CENTER, what, plain(21.0 * s), INK.gamma_multiply(0.75));
            let heavy = what == "Carrying" && d.now.carrying > MOST;
            let q = p.text(at(x - if m.is_some() { 16.0 } else { 0.0 }, 806.0), Align2::CENTER_CENTER, much, title(38.0 * s), if heavy { crate::hud::HEALTH } else { INK });
            if let Some(m) = m { p.text(pos2(q.right() + 4.0 * s, at(0.0, 812.0).y), Align2::LEFT_CENTER, format!("{m:+.0}"), strong(22.0 * s), if m > 0.0 { VIGOR } else { crate::hud::HEALTH }); }
        }

        // everything
        let r = Rect::from_min_size(at(990.0, 140.0), vec2(846.0, 810.0) * s);
        panel(&p, r, s);
        p.text(at(1031.0, 188.0), Align2::LEFT_CENTER, "Everything you carry", title(32.0 * s), INK);
        p.text(at(1795.0, 187.0), Align2::RIGHT_CENTER, format!("{} crowns", thousands(d.crowns)), strong(23.0 * s), GOLD);
        let mut x = at(1019.0, 0.0).x;
        for (k, f) in FILTERS.iter().enumerate() {
            let g = p.layout_no_wrap(f.to_string(), if k == d.filter { strong(22.0 * s) } else { plain(22.0 * s) }, INK);
            let q = Rect::from_min_size(pos2(x, at(0.0, 223.0).y), vec2(g.size().x + 34.0 * s, 43.0 * s));
            if k == d.filter { p.rect_filled(q, 21.0 * s, GOLD); }
            p.text(q.center(), Align2::CENTER_CENTER, *f, if k == d.filter { strong(22.0 * s) } else { plain(22.0 * s) }, if k == d.filter { DEEP } else { INK });
            if ui.interact(q, egui::Id::new(("filter", k)), egui::Sense::click()).clicked() { did.filter = Some(k) }
            x = q.right() + 4.0 * s;
        }
        let place = |k: usize| Rect::from_min_size(at(1031.0 + 129.0 * (k % COLUMNS) as f32, 284.0 + 127.0 * (k / COLUMNS) as f32), vec2(112.0, 112.0) * s);
        for k in 0..COLUMNS * ROWS {
            let (r, i) = (place(k), k + d.first_row * COLUMNS);
            let Some(c) = d.cells.get(i) else { cell(&p, r, None, s); continue };
            let (grade, n) = match c { Cell::Thing(t) => (d.bag[*t].grade, d.bag[*t].n), Cell::Potions => (1, 0), Cell::Torches => (0, 0) };
            cell(&p, r, Some(grade), s);
            match c { Cell::Thing(t) => picture(&p, r, &d.bag[*t], pictures, s), Cell::Potions => icon(&p, "potion", r.center(), 65.0 * s, crate::hud::HEALTH), Cell::Torches => icon(&p, "torch", r.center(), 65.0 * s, GOLD) }
            let n = match c { Cell::Thing(_) => n, Cell::Potions => d.potions(), Cell::Torches => d.torches() };
            if n > 1 || !matches!(c, Cell::Thing(_)) || matches!(c, Cell::Thing(t) if d.bag[*t].is_food()) { p.text(r.right_bottom() - vec2(8.0, 6.0) * s, Align2::RIGHT_BOTTOM, n.to_string(), strong(20.0 * s), INK); }
            // (what's on has a gold corner)
            if matches!(c, Cell::Thing(t) if d.bag[*t].on) {
                let c = r.left_top() + vec2(3.0, 3.0) * s;
                p.add(Shape::convex_polygon(vec![c, c + vec2(22.0, 0.0) * s, c + vec2(0.0, 22.0) * s], GOLD, Stroke::NONE));
            }
            if i == d.on { p.rect_stroke(r.expand(5.0 * s), 8.0 * s, Stroke::new(3.0 * s, GOLD), StrokeKind::Inside); }
            let hit = ui.interact(r, egui::Id::new(("cell", k)), egui::Sense::click());
            if hit.hovered() { did.over = Some(i) }
            if hit.clicked() { (did.over, did.clicked) = (Some(i), true) }
        }
        if d.cells.is_empty() {
            let none = ["You're carrying nothing at all.", "No weapons.", "No armor.", "No potions.", "No food.", "You have no magic yet.", "No keys."][d.filter % 7];
            p.text(at(1413.0, 540.0), Align2::CENTER_CENTER, none, plain(27.0 * s), INK.gamma_multiply(0.7));
        }
        // (more below, or above)
        let rows = d.cells.len().div_ceil(COLUMNS);
        if rows > ROWS {
            let (top, tall) = (at(0.0, 284.0).y, 620.0 * s);
            let b = Rect::from_min_size(pos2(at(1806.0, 0.0).x, top + tall * d.first_row as f32 / rows as f32), vec2(5.0 * s, tall * ROWS as f32 / rows as f32));
            p.rect_filled(b, 3.0 * s, LINE.gamma_multiply(0.7));
        }
        did.wheel = ui.input(|i| if i.smooth_scroll_delta.y > 2.0 { -1 } else if i.smooth_scroll_delta.y < -2.0 { 1 } else { 0 });

        // the one she's looking at
        if let Some(Cell::Thing(t)) = d.cells.get(d.on) {
            let t = &d.bag[*t];
            let k = d.on - (d.first_row * COLUMNS).min(d.on);
            let c = place(k.min(COLUMNS * ROWS - 1));
            let (w, h) = (420.0 * s, tall(&p, t, s));
            let than = d.bag.iter().find(|o| o.on && o.spot() == t.spot() && !std::ptr::eq(*o, t));
            // below and beside its picture, or above when there's no room
            let x = (c.left() + 82.0 * s).min(at(1792.0, 0.0).x - w).max(at(1000.0, 0.0).x);
            let y = if c.bottom() + 24.0 * s + h < at(0.0, 990.0).y { c.bottom() + 24.0 * s } else { c.top() - 22.0 * s - h };
            let r = Rect::from_min_size(pos2(x, y), vec2(w, h));
            about(&p, r, t, than, s);
            if let Some(o) = than.filter(|_| d.compare) {
                let h = tall(&p, o, s);
                let r = Rect::from_min_size(pos2(r.left() - w - 14.0 * s, r.top()), vec2(w, h));
                about(&p, r, o, None, s);
                let g = p.layout_no_wrap("You have on".into(), strong(20.0 * s), DEEP);
                let tag = Rect::from_min_size(r.right_top() + vec2(-24.0 * s - g.size().x - 24.0 * s, -16.0 * s), g.size() + vec2(24.0, 8.0) * s);
                p.rect_filled(tag, 15.0 * s, GOLD);
                p.galley(tag.min + vec2(12.0, 4.0) * s, g, DEEP);
            }
        }
        if !d.says.is_empty() { crate::hud::text(&p, at(510.0, 906.0), Align2::CENTER_CENTER, d.says, strong(25.0 * s), GOLD); }
        let does = match d.cells.get(d.on) { Some(Cell::Thing(t)) if d.bag[*t].on => "Take off", Some(Cell::Thing(t)) if d.bag[*t].is_food() => "Eat", Some(Cell::Potions) => "Drink", Some(Cell::Torches) => "Light", _ => "Put on" };
        let says = if d.pad { format!("X: {does}    Y: compare    B: drop    Start: close") } else { format!("E: {does}    F: compare    X: drop    Esc: close") };
        keys(&p, at(1580.0, 1026.0), &says, s * 0.86, false);
    });
    did
}

impl Shown<'_> {
    fn potions(&self) -> u32 { self.counts.0 }
    fn torches(&self) -> u32 { self.counts.1 }
}

/// The names of the fineness, for whoever says it.
pub fn grade_name(g: u8) -> &'static str { GRADES[g as usize % 5] }
