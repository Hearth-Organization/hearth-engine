//! The Monster pathing window (HearthPathingPane): builds the walk map for the open level (`hearth-nav`: where a
//! walker of this size can stand, kept from walls, no steps higher than it can climb), shows it in the view, and
//! tries a way between two things in the level, so you can see where monsters can and can't go before playing.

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
}

impl Default for PathingPane {
    fn default() -> PathingPane {
        PathingPane { agent: Agent::default(), cell: 0.25, map: None, from: None, to: None, way: None, show: true, said: String::new() }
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

impl Editor {
    pub(crate) fn pathing_box(&mut self, ui: &mut egui::Ui) {
        let Some(mut pane) = self.pathing.take() else { return };
        let mut open = true;
        let selected = self.selected;
        egui::Window::new("Monster pathing").open(&mut open).default_width(420.0).fade_in(false).show(ui.ctx(), |ui| {
            ui.label("Who walks");
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut pane.agent.radius).range(0.05..=5.0).speed(0.01).prefix("Width ").suffix(" m").custom_formatter(|v, _| format!("{:.2}", v * 2.0)).custom_parser(|t| t.parse::<f64>().ok().map(|v| v / 2.0)));
                ui.add(egui::DragValue::new(&mut pane.agent.height).range(0.1..=20.0).speed(0.01).prefix("Height ").suffix(" m"));
                ui.add(egui::DragValue::new(&mut pane.agent.step).range(0.0..=3.0).speed(0.01).prefix("Climbs ").suffix(" m"));
            });
            ui.add(egui::DragValue::new(&mut pane.cell).range(0.05..=2.0).speed(0.01).prefix("Spots every ").suffix(" m"));
            ui.horizontal(|ui| {
                if ui.button("Build the walk map").clicked() {
                    match build(&self.game.world, pane.agent, pane.cell) {
                        Ok(m) => {
                            pane.said = format!("{} spots to stand on", m.open_count());
                            pane.map = Some(m);
                            pane.try_way(&self.game.world);
                        }
                        Err(e) => {
                            pane.said = e;
                            pane.map = None;
                            pane.way = None;
                        }
                    }
                }
                ui.checkbox(&mut pane.show, "Show it in the view");
            });
            if !pane.said.is_empty() {
                ui.label(&pane.said);
            }
            ui.separator();
            ui.label("Try a way between two things");
            let name = |e: Option<Entity>| e.and_then(|e| self.game.world.get::<hearth_world::Name>(e).map(|n| n.0.clone())).unwrap_or_else(|| "—".into());
            ui.horizontal(|ui| {
                ui.label(format!("From {}", name(pane.from)));
                if ui.add_enabled(selected.is_some(), egui::Button::new("The selected one")).clicked() {
                    pane.from = selected;
                    pane.try_way(&self.game.world);
                }
            });
            ui.horizontal(|ui| {
                ui.label(format!("To {}", name(pane.to)));
                if ui.add_enabled(selected.is_some(), egui::Button::new("The selected one")).clicked() {
                    pane.to = selected;
                    pane.try_way(&self.game.world);
                }
            });
            match &pane.way {
                Some(Some(way)) => {
                    let length: f32 = way.windows(2).map(|p| p[0].distance(p[1])).sum();
                    ui.colored_label(egui::Color32::from_rgb(0xF0, 0x8C, 0x3C), format!("A way, {length:.1} m long ({:.0} ft)", length * 3.281));
                }
                Some(None) => {
                    ui.colored_label(egui::Color32::from_rgb(0xFF, 0x8F, 0x7F), "No way there for a walker this size: a wall, a gap or a step too high.");
                }
                None if pane.map.is_none() => {
                    ui.weak("Build the walk map first.");
                }
                None => {
                    ui.weak("Pick a thing, press \"The selected one\", then another.");
                }
            }
        });
        if open {
            self.pathing = Some(pane);
        }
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
