//! The Level Generator window (HearthLevelGenerator): the endless rooms-and-halls generator's settings (seed, cell
//! size, how open, how many big rooms), a map of what it makes, and Build: the chunks round the middle made into
//! one solid grey box in the level (floor and walls), to walk and change.

use glam::Vec3;
use hearth_game::WhiteBox;
use hearth_levelgen::{chunk, wall_box, Settings};
use hearth_world::{Entity, Transform, World};

use crate::Editor;

pub struct LevelGenPane {
    pub settings: Settings,
    /// Chunks each way from the middle to build (1 = 3 by 3).
    pub reach: i32,
    pub wall_height: f32,
}

impl Default for LevelGenPane {
    fn default() -> LevelGenPane {
        LevelGenPane { settings: Settings::default(), reach: 1, wall_height: 3.0 }
    }
}

/// The walls of the chunks within `reach` of the middle chunk, as boxes (centre x, y, size x, y in metres).
pub fn walls(s: &Settings, reach: i32) -> Vec<[f32; 4]> {
    let mut out = Vec::new();
    for cy in -reach..=reach {
        for cx in -reach..=reach {
            out.extend(chunk(s, cx, cy).walls.iter().map(|w| wall_box(s, w, 0.2)));
        }
    }
    out
}

/// Builds the generated place into the world as one grey box (a floor and every wall), named "Generated level".
pub fn build(world: &mut World, s: &Settings, reach: i32, height: f32) -> Entity {
    let span = s.chunk_cells as f32 * s.cell_size * (2 * reach + 1) as f32;
    let start = -(reach as f32) * s.chunk_cells as f32 * s.cell_size;
    let mut shape = WhiteBox::cube(Vec3::new(span, span, 0.2));
    // The floor's top at 0, under every chunk built.
    for p in &mut shape.points {
        p[0] += start + span * 0.5;
        p[1] += start + span * 0.5;
        p[2] -= 0.2;
    }
    for [x, y, w, d] in walls(s, reach) {
        shape.join(&WhiteBox::cube(Vec3::new(w, d, height)), Vec3::new(x, y, 0.0));
    }
    shape.color = [0.78, 0.72, 0.5, 1.0];
    let e = world.spawn_named("Generated level", Transform::default());
    world.insert(e, shape);
    e
}

impl Editor {
    pub(crate) fn levelgen_box(&mut self, ui: &mut egui::Ui) {
        let Some(mut pane) = self.levelgen.take() else { return };
        let mut open = true;
        let mut build_it = false;
        egui::Window::new("Level Generator").open(&mut open).default_width(520.0).fade_in(false).show(ui.ctx(), |ui| {
            let s = &mut pane.settings;
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut s.seed).prefix("Seed "));
                if ui.button("Another").clicked() {
                    s.seed = s.seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407) >> 1;
                }
            });
            ui.add(egui::Slider::new(&mut s.chunk_cells, 2..=16).text("Cells a chunk"));
            ui.add(egui::Slider::new(&mut s.cell_size, 1.0..=12.0).text("Cell size (m)"));
            ui.add(egui::Slider::new(&mut s.open, 0.0..=1.0).text("Open (0 maze, 1 open plan)"));
            ui.add(egui::Slider::new(&mut s.border_open, 0.0..=1.0).text("Extra doorways between chunks"));
            ui.add(egui::Slider::new(&mut s.room_chance, 0.0..=1.0).text("Big rooms"));
            ui.add(egui::Slider::new(&mut pane.reach, 0..=4).text("Chunks round the middle"));
            ui.add(egui::Slider::new(&mut pane.wall_height, 2.0..=8.0).text("Wall height (m)"));
            // The map, from above.
            let list = walls(&pane.settings, pane.reach);
            let span = pane.settings.chunk_cells as f32 * pane.settings.cell_size * (2 * pane.reach + 1) as f32;
            let start = -(pane.reach as f32) * pane.settings.chunk_cells as f32 * pane.settings.cell_size;
            let size = ui.available_width().min(420.0);
            let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
            let p = ui.painter_at(rect);
            p.rect_filled(rect, 4.0, egui::Color32::from_rgb(0x2A, 0x26, 0x1C));
            let k = size / span.max(1.0);
            for [x, y, w, d] in &list {
                let c = rect.left_bottom() + egui::vec2((x - start) * k, -(y - start) * k);
                p.rect_filled(egui::Rect::from_center_size(c, egui::vec2((w * k).max(1.0), (d * k).max(1.0))), 0.0, egui::Color32::from_rgb(0xC8, 0xB8, 0x7A));
            }
            ui.label(format!("{} walls over {span:.0} × {span:.0} m", list.len()));
            if ui.button("Build it into the level").on_hover_text("One grey box: the floor and every wall, solid, to walk and change").clicked() {
                build_it = true;
            }
        });
        if build_it {
            let e = build(&mut self.game.world, &pane.settings, pane.reach, pane.wall_height);
            self.selected = Some(e);
            self.note("built the generated level (a grey box called Generated level)");
            self.changed();
        }
        if open {
            self.levelgen = Some(pane);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_generated_place_is_built_as_one_solid_grey_box() {
        let s = hearth_levelgen::Settings::default();
        let walls = super::walls(&s, 1);
        assert!(!walls.is_empty());
        assert_eq!(walls, super::walls(&s, 1), "the same seed, the same place");
        let mut w = hearth_world::World::new();
        let e = super::build(&mut w, &s, 1, 3.0);
        let b = w.get::<hearth_game::WhiteBox>(e).unwrap();
        assert!(b.solid);
        assert_eq!(b.faces.len(), 6 * (walls.len() + 1), "a floor and a box for every wall");
        let (lo, hi) = b.bounds();
        assert!((hi.z - 3.0).abs() < 1e-4 && (lo.z + 0.2).abs() < 1e-4, "{lo} {hi}");
    }
}
