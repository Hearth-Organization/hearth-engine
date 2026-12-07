//! The Monster pathing window (HearthPathingPane), as approved: builds the walk map for the open level (`hearth-nav`:
//! where a walker of this size can stand, kept from walls, no steps higher than it can climb) and shows it from
//! above, with the monsters' paths, what they heard and how far they see; the monsters in the test and what each is
//! doing (`hearth_nav::hunt`); the walk area's size, how high it climbs, rebuilding as rooms load, and the picked
//! monster's hearing, sight and whether it keeps out of working lights. Test with a monster plays the level with
//! the monsters hunting (adding one when the level has none).

use glam::Vec3;
use hearth_nav::{Agent, NavMap};
use hearth_physics::{Body, Physics, Shape, ShapeKind};
use hearth_render::Line;
use hearth_world::{Entity, GlobalTransform, Transform, World};

use crate::Editor;

pub struct PathingPane {
    pub agent: Agent,
    /// Metres between map spots.
    pub cell: f32,
    pub map: Option<NavMap>,
    /// The way tried, between two things in the level.
    pub from: Option<Entity>,
    pub to: Option<Entity>,
    pub way: Option<Option<Vec<Vec3>>>,
    pub show: bool,
    pub said: String,
    /// What the top view shows: the walk area, the paths, what they heard, how far they see.
    pub layers: [bool; 4],
    /// How long the last build took (seconds).
    pub built_in: Option<f32>,
    /// The walk map in big squares for the top view: (corner, square size, across, along, open).
    pub squares: Option<(Vec3, f32, usize, usize, Vec<bool>)>,
    /// The monster whose settings are shown.
    pub picked: Option<Entity>,
    /// Rebuild the map when more rooms have streamed in.
    pub rebuild_as_rooms_load: bool,
    rooms_seen: usize,
}

/// The top view's layers.
pub const LAYERS: [&str; 4] = ["Walk area", "Paths", "Hearing", "Sight"];

/// The walk map in at most about `most` squares each way (open where any spot inside is).
pub fn squares(map: &NavMap, most: usize) -> (Vec3, f32, usize, usize, Vec<bool>) {
    let (origin, w, h) = map.grid();
    let k = ((w.max(h) as usize).div_ceil(most.max(1))).max(1);
    let (cols, rows) = ((w as usize).div_ceil(k), (h as usize).div_ceil(k));
    let mut open = vec![false; cols * rows];
    for y in 0..h {
        for x in 0..w {
            if map.open_at(x, y) {
                open[(y as usize / k) * cols + x as usize / k] = true;
            }
        }
    }
    (origin, map.cell * k as f32, cols, rows, open)
}

impl Default for PathingPane {
    fn default() -> PathingPane {
        PathingPane { agent: Agent::default(), cell: 0.25, map: None, from: None, to: None, way: None, show: true, said: String::new(), layers: [true; 4], built_in: None, squares: None, picked: None, rebuild_as_rooms_load: true, rooms_seen: 0 }
    }
}

fn place(w: &World, e: Entity) -> Option<Vec3> {
    w.get::<GlobalTransform>(e).map(|g| g.0.transform_point3(Vec3::ZERO)).or_else(|| w.get::<Transform>(e).map(|t| t.translation))
}

/// The box round everything solid in the level (with room above for walkers), or None when nothing is solid.
pub fn bounds(w: &World) -> Option<(Vec3, Vec3)> {
    let mut lo = Vec3::splat(f32::MAX);
    let mut hi = Vec3::splat(f32::MIN);
    for (e, _) in w.query::<Body>() {
        let Some(at) = place(w, e) else { continue };
        let scale = w.get::<Transform>(e).map(|t| t.scale.abs()).unwrap_or(Vec3::ONE);
        let half = match w.get::<Shape>(e).map(|s| &s.kind) {
            Some(ShapeKind::Box { half }) => *half * scale,
            Some(ShapeKind::Ball { radius }) => Vec3::splat(*radius) * scale,
            Some(ShapeKind::Mesh { vertices, .. }) => vertices.iter().fold(Vec3::ZERO, |m, v| m.max(v.abs())) * scale,
            _ => Vec3::splat(2.0),
        };
        // Turned boxes: the longest side either way.
        let r = Vec3::new(half.x.max(half.y), half.x.max(half.y), half.z);
        lo = lo.min(at - r);
        hi = hi.max(at + r);
    }
    (lo.x <= hi.x).then(|| (lo - Vec3::new(0.5, 0.5, 1.0), hi + Vec3::new(0.5, 0.5, 3.0)))
}

/// Builds the walk map from the level as it is now, with physics of its own (nothing in the level moves).
pub fn build(w: &World, agent: Agent, cell: f32) -> Result<NavMap, String> {
    let (lo, hi) = bounds(w).ok_or("there's nothing solid in the level to walk on: give the floor a Body and a Shape")?;
    let size = hi - lo;
    let cells = (size.x / cell.max(0.05)) * (size.y / cell.max(0.05));
    if cells > 4_000_000.0 {
        return Err(format!("the level is {:.0} × {:.0} m: that's too many spots at {cell} m apart; make them further apart", size.x, size.y));
    }
    let mut physics = Physics::new();
    let problems = physics.sync(w);
    // One step so rays can find things; it's this physics' own copy, so the level doesn't move.
    physics.world.step();
    let map = NavMap::build(&physics, lo, hi, cell, agent);
    if map.open_count() == 0 {
        let why = if problems.is_empty() { String::new() } else { format!(" ({})", problems.join("; ")) };
        return Err(format!("nowhere to stand for a walker this size{why}"));
    }
    Ok(map)
}

impl PathingPane {
    /// Tries the way between the two things picked.
    pub fn try_way(&mut self, w: &World) {
        self.way = match (&self.map, self.from.and_then(|e| place(w, e)), self.to.and_then(|e| place(w, e))) {
            (Some(map), Some(a), Some(b)) => Some(map.path(a, b)),
            _ => None,
        };
    }

    /// What to draw in the view: a small cross on each spot (green), and the way (orange) when there is one.
    pub fn lines(&self) -> Vec<Line> {
        let mut out = Vec::new();
        if !self.show {
            return out;
        }
        if let Some(map) = &self.map {
            let spots = map.spots();
            // Thinned out on big maps, so drawing stays quick.
            let every = (spots.len() / 20_000).max(1);
            let r = map.cell * 0.3;
            let green = [0.43, 0.75, 0.47, 0.8];
            for p in spots.iter().step_by(every) {
                let p = *p + Vec3::Z * 0.03;
                out.push(Line { a: p - Vec3::X * r, b: p + Vec3::X * r, color: green, on_top: false });
                out.push(Line { a: p - Vec3::Y * r, b: p + Vec3::Y * r, color: green, on_top: false });
            }
        }
        if let Some(Some(way)) = &self.way {
            for pair in way.windows(2) {
                out.push(Line { a: pair[0] + Vec3::Z * 0.1, b: pair[1] + Vec3::Z * 0.1, color: [0.94, 0.55, 0.24, 1.0], on_top: true });
            }
        }
        out
    }
}

impl PathingPane {
    /// Builds the walk map now (timed), and its squares for the top view.
    pub fn rebuild(&mut self, w: &World) {
        let t = std::time::Instant::now();
        match build(w, self.agent, self.cell) {
            Ok(m) => {
                self.said = format!("{} spots to stand on", m.open_count());
                self.squares = Some(squares(&m, 60));
                self.map = Some(m);
                self.try_way(w);
            }
            Err(e) => {
                self.said = e;
                self.map = None;
                self.squares = None;
                self.way = None;
            }
        }
        self.built_in = Some(t.elapsed().as_secs_f32());
    }
}

/// How many rooms (streamed parts) are in the level now.
fn rooms(w: &World) -> usize {
    w.query::<hearth_game::streaming::StreamedLevel>().count()
}

impl Editor {
    pub(crate) fn pathing_box(&mut self, ui: &mut egui::Ui) {
        use crate::look;
        use hearth_nav::hunt::{self, Hunter, Prey};
        let Some(mut pane) = self.pathing.take() else { return };
        let mut close = false;
        let mut test = false;
        if pane.map.is_none() && pane.built_in.is_none() {
            pane.rebuild(&self.game.world);
        }
        // Rooms that streamed in: built again (when asked).
        let now_rooms = rooms(&self.game.world);
        if pane.rebuild_as_rooms_load && now_rooms != pane.rooms_seen {
            if pane.rooms_seen != 0 {
                pane.rebuild(&self.game.world);
                if let Some(m) = &pane.map {
                    self.game.world.insert_resource(m.clone());
                }
            }
            pane.rooms_seen = now_rooms;
        }
        let level = self.path.as_ref().and_then(|p| p.file_stem()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "This level".into());
        let hunters: Vec<(Entity, String, Hunter, Vec3)> = self.game.world.query::<Hunter>().map(|(e, h)| (e, self.game.world.get::<hearth_world::Name>(e).map(|n| n.0.clone()).unwrap_or_else(|| "Monster".into()), h.clone(), place(&self.game.world, e).unwrap_or(Vec3::ZERO))).collect();
        let prey: Vec<(String, Vec3)> = self.game.world.query::<Prey>().filter_map(|(e, _)| place(&self.game.world, e).map(|p| (self.game.world.get::<hearth_world::Name>(e).map(|n| n.0.clone()).unwrap_or_else(|| "Player".into()), p))).collect();
        let mut paths: Vec<(Option<Vec3>, Vec<Vec3>)> = hunters.iter().filter_map(|(e, _, _, at)| self.game.world.get::<hearth_nav::Navigator>(*e).map(|n| (Some(*at), n.path.clone()))).filter(|p| !p.1.is_empty()).collect();
        if let Some(Some(way)) = &pane.way {
            paths.push((None, way.clone()));
        }
        if pane.picked.is_none_or(|p| !hunters.iter().any(|h| h.0 == p)) {
            pane.picked = hunters.first().map(|h| h.0);
        }
        let mut changed_hunter: Option<(Entity, Hunter)> = None;
        let mut rebuild = false;
        if crate::tabs::shown(ui.ctx(), "Monster pathing") {
            crate::tabs::place(ui.ctx(), egui::Window::new("Monster pathing").title_bar(false).default_size([1500.0, 860.0]).fade_in(false), "Monster pathing").show(ui.ctx(), |ui| {
                crate::tabs::fill(ui);
                // The header.
                ui.horizontal(|ui| {
                    let _ = look::flame_tile(ui, 30.0);
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new("Monster pathing").color(look::TEXT).strong());
                        ui.label(egui::RichText::new(format!("{level} · where entities can walk and how they hunt")).color(look::DIM).small());
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(look::pill_button("Close")).clicked() {
                            close = true;
                        }
                        let playing = self.playing.is_some();
                        if ui.add_enabled(pane.map.is_some(), look::ember_button(if playing { "Testing: Stop in the bar" } else { "Test with a monster" })).on_disabled_hover_text("Build the walk map first (nothing solid to walk on yet)").clicked() && !playing {
                            test = true;
                        }
                        if ui.add(look::pill_button("Rebuild")).clicked() {
                            rebuild = true;
                        }
                        for k in (0..4).rev() {
                            let on = pane.layers[k];
                            let b = egui::Button::new(egui::RichText::new(LAYERS[k]).color(if on { look::EMBER_TEXT } else { look::DIM })).fill(if on { look::PICKED } else { egui::Color32::TRANSPARENT }).stroke(egui::Stroke::new(1.0, if on { look::PICKED } else { look::LINE })).corner_radius(egui::CornerRadius::same(14));
                            if ui.add(b).clicked() {
                                pane.layers[k] = !on;
                            }
                        }
                    });
                });
                ui.add_space(8.0);
                ui.horizontal_top(|ui| {
                    // The top view.
                    let wide = look::beside(ui.available_width(), 370.0, ui.spacing().item_spacing.x).max(400.0);
                    look::card().show(ui, |ui| ui.vertical(|ui| {
                        ui.set_width(wide);
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("Top view").color(look::TEXT).strong());
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if let Some(t) = pane.built_in {
                                    let _ = look::chip(ui, &format!("Built in {t:.1} s"), look::GOOD_TEXT);
                                }
                                let _ = look::chip(ui, &format!("Rooms loaded: {now_rooms}"), look::GOOD_TEXT);
                            });
                        });
                        let (r, _) = ui.allocate_exact_size(egui::vec2(wide, 700.0), egui::Sense::hover());
                        let p = ui.painter_at(r);
                        p.rect_filled(r, egui::CornerRadius::same(8), look::BACK);
                        match &pane.squares {
                            None => {
                                p.text(r.center(), egui::Align2::CENTER_CENTER, if pane.said.is_empty() { "Building the walk map…" } else { pane.said.as_str() }, egui::FontId::proportional(14.0), look::DIM);
                            }
                            Some((origin, size, cols, rows, open)) => {
                                let inner = r.shrink(14.0);
                                let scale = (inner.width() / (*cols as f32 * size)).min(inner.height() / (*rows as f32 * size));
                                let (mw, mh) = (*cols as f32 * size * scale, *rows as f32 * size * scale);
                                let corner = egui::pos2(inner.center().x - mw / 2.0, inner.center().y + mh / 2.0);
                                let to_screen = |v: Vec3| egui::pos2(corner.x + (v.x - origin.x) * scale, corner.y - (v.y - origin.y) * scale);
                                let sq = size * scale;
                                for y in 0..*rows {
                                    for x in 0..*cols {
                                        let at = egui::pos2(corner.x + x as f32 * sq, corner.y - (y + 1) as f32 * sq);
                                        let cell = egui::Rect::from_min_size(at, egui::vec2(sq, sq)).shrink(if sq > 6.0 { 1.0 } else { 0.0 });
                                        let walk = open[y * cols + x];
                                        let colour = if walk && pane.layers[0] { egui::Color32::from_rgb(0x2A, 0x3D, 0x50) } else { egui::Color32::from_rgb(0x2C, 0x28, 0x24) };
                                        p.rect_filled(cell, egui::CornerRadius::ZERO, colour);
                                    }
                                }
                                // How far each monster sees (half in the dark).
                                if pane.layers[3] {
                                    for (_, _, h, at) in &hunters {
                                        p.circle(to_screen(*at), h.sight * scale, egui::Color32::from_rgba_unmultiplied(0xF0, 0xC0, 0x6A, 14), egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(0xF0, 0xC0, 0x6A, 90)));
                                    }
                                }
                                // What they heard.
                                if pane.layers[2] {
                                    for (_, _, h, _) in &hunters {
                                        if let Some(n) = &h.heard {
                                            let c = to_screen(n.at);
                                            let rad = n.reach.min(h.hearing) * scale;
                                            p.circle_filled(c, rad, egui::Color32::from_rgba_unmultiplied(0xE0, 0x50, 0x40, 40));
                                            dashed_circle(&p, c, rad, egui::Color32::from_rgb(0xE0, 0x60, 0x50));
                                            let words = format!("Hears {} · {:.0} m", n.what, n.reach.min(h.hearing));
                                            let g = p.layout_no_wrap(words, egui::FontId::proportional(12.0), look::TEXT);
                                            let at = c + egui::vec2(0.0, rad * 0.55);
                                            let back = egui::Rect::from_center_size(at, g.size() + egui::vec2(18.0, 8.0));
                                            p.rect_filled(back, egui::CornerRadius::same(10), egui::Color32::from_rgba_unmultiplied(0x12, 0x10, 0x0E, 230));
                                            p.galley(back.min + egui::vec2(9.0, 4.0), g, look::TEXT);
                                        }
                                    }
                                }
                                // The paths (and the way tried).
                                if pane.layers[1] {
                                    for (from, path) in &paths {
                                        let mut pts: Vec<egui::Pos2> = from.iter().map(|v| to_screen(*v)).collect();
                                        pts.extend(path.iter().map(|v| to_screen(*v)));
                                        for pair in pts.windows(2) {
                                            p.add(egui::Shape::dashed_line(&[pair[0], pair[1]], egui::Stroke::new(3.0, look::EMBER), 9.0, 6.0));
                                        }
                                    }
                                }
                                // Who's there.
                                let tag = |pt: egui::Pos2, words: &str, fill: egui::Color32, below: bool| {
                                    let g = p.layout_no_wrap(words.to_string(), egui::FontId::proportional(11.5), egui::Color32::from_rgb(0x1A, 0x0F, 0x08));
                                    let at = pt + egui::vec2(0.0, if below { 22.0 } else { -22.0 });
                                    let back = egui::Rect::from_center_size(at, g.size() + egui::vec2(14.0, 6.0));
                                    p.rect_filled(back, egui::CornerRadius::same(9), fill);
                                    p.galley(back.min + egui::vec2(7.0, 3.0), g, egui::Color32::from_rgb(0x1A, 0x0F, 0x08));
                                };
                                for (name, at) in &prey {
                                    let c = to_screen(*at);
                                    p.circle_filled(c, 11.0, look::GOOD);
                                    tag(c, name, look::GOOD, false);
                                }
                                for (_, name, h, at) in &hunters {
                                    let c = to_screen(*at);
                                    let colour = state_colour(&h.state);
                                    p.circle_filled(c, 11.0, colour);
                                    tag(c, name, colour, true);
                                }
                            }
                        }
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            for words in ["Blue: monsters can walk", "Orange dashes: current path", "Red ring: heard a sound", "Yellow: how far they see"] {
                                ui.label(egui::RichText::new(words).color(look::DIM).small());
                                ui.add_space(10.0);
                            }
                        });
                    }));
                    // The monsters and the settings.
                    look::card().show(ui, |ui| ui.vertical(|ui| {
                        ui.set_width(370.0);
                        ui.set_min_height(760.0);
                        ui.label(egui::RichText::new("Monsters in the test").color(look::TEXT).strong());
                        if hunters.is_empty() {
                            ui.label(egui::RichText::new("No monsters in the level yet: Test with a monster adds one (a Hunter that walks), or add Hunter and Navigator to one.").color(look::DIM));
                        }
                        for (e, name, h, _) in &hunters {
                            let on = pane.picked == Some(*e);
                            let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 34.0), egui::Sense::click());
                            if on {
                                ui.painter().rect_filled(r, egui::CornerRadius::same(8), look::PICKED);
                            }
                            ui.painter().circle_filled(r.left_center() + egui::vec2(14.0, 0.0), 4.5, state_colour(&h.state));
                            ui.painter().text(r.left_center() + egui::vec2(30.0, 0.0), egui::Align2::LEFT_CENTER, name, egui::FontId::proportional(14.0), if on { look::EMBER_TEXT } else { look::TEXT });
                            ui.painter().text(r.right_center() - egui::vec2(10.0, 0.0), egui::Align2::RIGHT_CENTER, hunt::doing(&self.game.world, h), egui::FontId::proportional(12.0), look::DIM);
                            if resp.clicked() {
                                pane.picked = Some(*e);
                            }
                        }
                        ui.add_space(8.0);
                        ui.label(egui::RichText::new("Settings").color(look::TEXT).strong());
                        let row = |ui: &mut egui::Ui, name: &str, about: &str, control: &mut dyn FnMut(&mut egui::Ui) -> bool| -> bool {
                            let mut changed = false;
                            ui.separator();
                            ui.horizontal(|ui| {
                                ui.set_min_height(44.0);
                                ui.vertical(|ui| {
                                    ui.set_width(160.0);
                                    ui.label(egui::RichText::new(name).color(look::TEXT));
                                    if !about.is_empty() {
                                        ui.label(egui::RichText::new(about).color(look::DIM).small());
                                    }
                                });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| changed = control(ui));
                            });
                            changed
                        };
                        let mut width = pane.agent.radius * 2.0;
                        if row(ui, "Walk area size", "How tight a gap monsters fit through", &mut |ui| crate::finished(&ui.add(egui::Slider::new(&mut width, 0.2..=2.0).suffix(" m").fixed_decimals(1)))) {
                            pane.agent.radius = width / 2.0;
                            rebuild = true;
                        }
                        if row(ui, "Max climb", "", &mut |ui| crate::finished(&ui.add(egui::Slider::new(&mut pane.agent.step, 0.0..=1.0).suffix(" m").fixed_decimals(1)))) {
                            rebuild = true;
                        }
                        row(ui, "Rebuild as rooms load", "For levels that stream in rooms", &mut |ui| crate::package_pane::toggle(ui, &mut pane.rebuild_as_rooms_load).changed());
                        let picked = pane.picked.and_then(|e| hunters.iter().find(|h| h.0 == e)).cloned();
                        match picked {
                            Some((e, name, mut h, _)) => {
                                let mut c = false;
                                c |= row(ui, "Hearing range", "Footsteps and voice chat", &mut |ui| ui.add(egui::Slider::new(&mut h.hearing, 0.0..=40.0).suffix(" m").fixed_decimals(0)).changed());
                                c |= row(ui, "Sight range", "Halved in dark zones", &mut |ui| ui.add(egui::Slider::new(&mut h.sight, 0.0..=60.0).suffix(" m").fixed_decimals(0)).changed());
                                c |= row(ui, "Avoid working lights", &format!("{name} only"), &mut |ui| crate::package_pane::toggle(ui, &mut h.avoid_lights).changed());
                                if c {
                                    changed_hunter = Some((e, h));
                                }
                            }
                            None => {
                                for (name, about) in [("Hearing range", "Pick a monster first"), ("Sight range", "Pick a monster first"), ("Avoid working lights", "Pick a monster first")] {
                                    row(ui, name, about, &mut |ui| {
                                        ui.add_enabled_ui(false, |ui| ui.label(egui::RichText::new("no monster").color(look::FAINT)));
                                        false
                                    });
                                }
                            }
                        }
                        if !pane.said.is_empty() {
                            ui.add_space(6.0);
                            ui.label(egui::RichText::new(&pane.said).color(look::DIM).small());
                        }
                    }));
                });
            });
        }
        if let Some((e, h)) = changed_hunter {
            if let Some(x) = self.game.world.get_mut::<Hunter>(e) {
                x.hearing = h.hearing;
                x.sight = h.sight;
                x.avoid_lights = h.avoid_lights;
                self.unsaved = self.playing.is_none() || self.unsaved;
            }
        }
        if rebuild {
            pane.rebuild(&self.game.world);
            if let Some(m) = &pane.map {
                if self.game.world.resource::<hearth_nav::NavMap>().is_some() {
                    self.game.world.insert_resource(m.clone());
                }
            }
        }
        if test {
            if let Err(e) = self.test_with_a_monster(&pane) {
                pane.said = e;
            }
        }
        if !close {
            self.pathing = Some(pane);
        }
    }

    /// Plays the level with the monsters hunting: the walk map, their senses and walking turned on, and a monster
    /// added (where it's furthest from the prey) when the level has none. Stop puts everything back.
    pub fn test_with_a_monster(&mut self, pane: &PathingPane) -> Result<(), String> {
        let map = pane.map.clone().ok_or("build the walk map first")?;
        self.play();
        let names: Vec<String> = self.game.update.names().iter().map(|n| n.to_string()).collect();
        if !names.iter().any(|n| n == "monster senses") {
            self.game.update.add("monster senses", hearth_nav::hunt::system);
        }
        if !names.iter().any(|n| n == "navigate") {
            self.game.update.add("navigate", hearth_nav::Navigator::system);
        }
        let prey: Vec<Vec3> = self.game.world.query::<hearth_nav::hunt::Prey>().filter_map(|(e, _)| place(&self.game.world, e)).collect();
        if self.game.world.query::<hearth_nav::hunt::Hunter>().next().is_none() {
            let spots = map.spots();
            let start = spots.iter().copied().max_by(|a, b| {
                let far = |p: &Vec3| prey.iter().map(|q| q.distance(*p)).fold(f32::MAX, f32::min);
                far(a).total_cmp(&far(b))
            });
            let at = start.ok_or("nowhere on the walk map to put a monster")? + Vec3::Z * (map.agent.height * 0.5 + 0.05);
            let m = self.game.world.spawn_named("Test monster", Transform::at(at));
            self.game.world.insert(m, Body::Moved);
            self.game.world.insert(m, Shape::new(ShapeKind::Capsule { half_height: (map.agent.height * 0.5 - map.agent.radius).max(0.1), radius: map.agent.radius }));
            self.game.world.insert(m, hearth_game::Walker::default());
            self.game.world.insert(m, hearth_nav::Navigator::default());
            self.game.world.insert(m, hearth_nav::hunt::Hunter::default());
        }
        self.game.world.insert_resource(map);
        if prey.is_empty() {
            self.note("testing the monsters: nothing in the level is Prey yet (give the player Prey) so they wander and listen");
        } else {
            self.note("testing the monsters: they hunt the Prey; Stop puts everything back");
        }
        Ok(())
    }
}

fn state_colour(s: &hearth_nav::hunt::HuntState) -> egui::Color32 {
    use hearth_nav::hunt::HuntState;
    match s {
        HuntState::Hunting(_) => egui::Color32::from_rgb(0xE8, 0x5A, 0x4A),
        HuntState::Searching(_) => crate::look::EMBER,
        HuntState::Wandering => egui::Color32::from_rgb(0xF0, 0xD0, 0x5A),
        HuntState::Hiding => crate::look::DIM,
    }
}

/// A ring drawn in dashes.
fn dashed_circle(p: &egui::Painter, c: egui::Pos2, r: f32, colour: egui::Color32) {
    let n = ((r * std::f32::consts::TAU / 8.0) as usize).clamp(12, 240);
    for k in (0..n).step_by(2) {
        let a0 = k as f32 / n as f32 * std::f32::consts::TAU;
        let a1 = (k + 1) as f32 / n as f32 * std::f32::consts::TAU;
        p.line_segment([c + egui::vec2(a0.cos(), a0.sin()) * r, c + egui::vec2(a1.cos(), a1.sin()) * r], egui::Stroke::new(1.2, colour));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(w: &mut World, name: &str, at: Vec3, half: Vec3) -> Entity {
        let e = w.spawn_named(name, Transform::at(at));
        w.insert(e, Body::Fixed);
        w.insert(e, Shape::new(ShapeKind::Box { half }));
        e
    }

    #[test]
    fn the_pathing_window_builds_the_walk_map_and_finds_a_way_through_the_door() {
        let mut w = World::new();
        assert!(build(&w, Agent::default(), 0.25).is_err(), "nothing solid: said plainly");
        solid(&mut w, "Floor", Vec3::new(0.0, 0.0, -0.05), Vec3::new(6.0, 6.0, 0.05));
        solid(&mut w, "Wall left", Vec3::new(-2.0, 0.0, 1.5), Vec3::new(4.0, 0.15, 1.5));
        solid(&mut w, "Wall right", Vec3::new(5.0, 0.0, 1.5), Vec3::new(1.0, 0.15, 1.5));
        let a = w.spawn_named("Monster", Transform::at(Vec3::new(-3.0, -3.0, 0.0)));
        let b = w.spawn_named("Player", Transform::at(Vec3::new(-3.0, 3.0, 0.0)));
        w.update_transforms();
        let (lo, hi) = bounds(&w).unwrap();
        assert!(lo.x <= -6.0 && hi.x >= 6.0 && hi.z > 3.0, "{lo} {hi}");
        let mut pane = PathingPane { map: Some(build(&w, Agent::default(), 0.25).unwrap()), from: Some(a), to: Some(b), ..Default::default() };
        pane.try_way(&w);
        let way = pane.way.clone().unwrap().expect("through the doorway");
        assert!(way.iter().any(|p| p.x > 2.0 && p.x < 4.0), "it goes round by the door: {way:?}");
        assert!(pane.lines().len() > 1000);
        // A walker wider than the doorway can't get through.
        let wide = Agent { radius: 1.2, ..Agent::default() };
        pane.map = Some(build(&w, wide, 0.25).unwrap());
        pane.try_way(&w);
        assert_eq!(pane.way, Some(None));
        // The level itself didn't move.
        assert_eq!(w.get::<Transform>(a).unwrap().translation, Vec3::new(-3.0, -3.0, 0.0));
    }
}
