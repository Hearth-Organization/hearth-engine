//! The Level Generator (HearthLevelGenerator), as approved: the generated chunks round the spawn room from above
//! (walls, pillars, the forward base, lights working, flickering, dying or dead, the dark zones); reachable cells,
//! walls and lights per chunk, the clear view at the spawn; the seed (a new one every run, or this one), Layout
//! (openness, open room chance, pillar chance, forward base size) and Horror (darkness, dark zone size, stains,
//! flickering lights, dying lights, room shifting: not yet); Run layout tests, Walk it in Play, Apply to level.
//! Built by `hearth_game::generated` (the game builds a new one each run when asked).

use glam::Vec3;
use hearth_game::generated::{GeneratedLevel, LightState};
use hearth_game::WhiteBox;
use hearth_levelgen::{chunk, wall_box, Settings};
use hearth_world::{Entity, Transform, World};

use crate::look;
use crate::Editor;

pub struct LevelGenPane {
    pub gen: GeneratedLevel,
    /// The layout tests' results: (what, passed).
    pub tests: Option<Vec<(String, bool)>>,
    /// Chunks each way from the middle to build (1 = 3 by 3); kept for the older callers.
    pub reach: i32,
    pub wall_height: f32,
    pub settings: Settings,
}

impl Default for LevelGenPane {
    fn default() -> LevelGenPane {
        let gen = GeneratedLevel::default();
        LevelGenPane { settings: gen.settings(), reach: gen.reach, wall_height: gen.wall_height, gen, tests: None }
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

/// Builds the bare generated place into the world as one grey box (a floor and every wall), named "Generated level".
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

/// The layout tests: every cell reachable, a clear view at the spawn, lights, nothing in the forward base.
pub fn layout_tests(g: &GeneratedLevel) -> Vec<(String, bool)> {
    let p = g.plan();
    let (reach, total) = g.reachable();
    let view = g.clear_view();
    let chunks = ((2 * g.reach.max(0) + 1) * (2 * g.reach.max(0) + 1)) as f32;
    let working = p.lights.iter().filter(|l| l.1 != LightState::Dead).count();
    vec![
        (format!("Every cell can be walked to ({reach} of {total})"), reach == total),
        (format!("A clear view at the spawn ({view:.0} m, 8 m or more)"), view >= 8.0),
        (format!("Lights that work ({:.1} a chunk)", working as f32 / chunks), working > 0),
        ("Nothing stands in the forward base".to_string(), p.pillars.iter().all(|[x, y]| (x - g.cell_size * 0.5).abs() >= g.base_size * 0.5 || (y - g.cell_size * 0.5).abs() >= g.base_size * 0.5)),
    ]
}

fn slider(ui: &mut egui::Ui, name: &str, v: &mut f32, range: std::ops::RangeInclusive<f32>, show: impl Fn(f32) -> String) -> bool {
    look::setting_slider(ui, name, v, range, show)
}

fn switch(ui: &mut egui::Ui, name: &str, on: &mut bool, enabled: bool, why: &str) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(name).color(if enabled { look::SOFT } else { look::FAINT }));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if enabled {
                changed = crate::package_pane::toggle(ui, on).changed();
            } else {
                ui.add_enabled_ui(false, |ui| {
                    let mut off = false;
                    crate::package_pane::toggle(ui, &mut off);
                })
                .response
                .on_disabled_hover_text(why);
            }
        });
    });
    changed
}

impl Editor {
    /// Builds the generated level into the open one (again, if it's there already); gives its top entity.
    pub fn apply_generated(&mut self, g: &GeneratedLevel) -> Entity {
        let found = self.game.world.query::<GeneratedLevel>().map(|(e, _)| e).next();
        let top = match found {
            Some(e) => e,
            None => self.game.world.spawn_named("Generated level", Transform::default()),
        };
        self.game.world.insert(top, g.clone());
        g.build(&mut self.game.world, top);
        self.game.world.update_transforms();
        top
    }

    pub(crate) fn levelgen_box(&mut self, ui: &mut egui::Ui) {
        let Some(mut pane) = self.levelgen.take() else { return };
        let mut close = false;
        let (mut apply, mut walk) = (false, false);
        let level = self.path.as_ref().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "The open level".into());
        if crate::tabs::shown(ui.ctx(), "Level Generator") {
            crate::tabs::place(ui.ctx(), egui::Window::new("Level Generator").title_bar(false).default_size([1580.0, 880.0]).fade_in(false), "Level Generator").show(ui.ctx(), |ui| {
                crate::tabs::fill(ui);
                ui.set_min_size(egui::vec2(1100.0, 640.0));
                ui.horizontal(|ui| {
                    look::flame_tile(ui, 30.0);
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new("Level Generator").strong().color(look::TEXT));
                        ui.label(egui::RichText::new(level.clone()).small().color(look::DIM));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(look::pill_button("Close")).clicked() {
                            close = true;
                        }
                        if ui.add(look::ember_button("Apply to level")).on_hover_text("Builds it into the level (again, if it's there): rooms, pillars, lights, stains").clicked() {
                            apply = true;
                        }
                        if ui.add_enabled(self.playing.is_none(), look::pill_button("Walk it in Play")).on_hover_text("Builds it and plays from the spawn room").on_disabled_hover_text("Already playing").clicked() {
                            walk = true;
                        }
                        if ui.add(look::pill_button("Run layout tests")).on_hover_text("Every cell reachable, a clear view at the spawn, lights, a clear base").clicked() {
                            pane.tests = Some(layout_tests(&pane.gen));
                        }
                    });
                });
                ui.add_space(8.0);
                let h = ui.available_height().min(ui.ctx().content_rect().height() - 130.0).max(420.0);
                let right_w = 300.0;
                let left_w = (ui.available_width() - right_w - 12.0).max(400.0);
                let g = &mut pane.gen;
                let plan = g.plan();
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(left_w);
                        let map_h = h - 96.0;
                        let (rect, _) = ui.allocate_exact_size(egui::vec2(left_w, map_h), egui::Sense::hover());
                        let p = ui.painter_at(rect);
                        p.rect_filled(rect, egui::CornerRadius::same(12), egui::Color32::from_rgb(0x12, 0x11, 0x0F));
                        let ([lo_x, lo_y], [hi_x, hi_y]) = plan.cells;
                        let c = g.cell_size;
                        let (x0, y0, span_x, span_y) = (lo_x as f32 * c, lo_y as f32 * c, (hi_x - lo_x + 1) as f32 * c, (hi_y - lo_y + 1) as f32 * c);
                        let area = rect.shrink2(egui::vec2(24.0, 44.0));
                        let k = (area.width() / span_x).min(area.height() / span_y);
                        let origin = egui::pos2(area.center().x - span_x * k / 2.0, area.center().y + span_y * k / 2.0);
                        let to = |x: f32, y: f32| egui::pos2(origin.x + (x - x0) * k, origin.y - (y - y0) * k);
                        p.rect_filled(egui::Rect::from_two_pos(to(x0, y0), to(x0 + span_x, y0 + span_y)), 2.0, egui::Color32::from_rgb(0x3A, 0x34, 0x22));
                        for [x, y] in &plan.dark {
                            p.rect_filled(egui::Rect::from_center_size(to(*x, *y), egui::vec2(c * k, c * k)), 0.0, egui::Color32::from_black_alpha(120));
                        }
                        // The forward base.
                        let half = g.base_size * 0.5;
                        let base = egui::Rect::from_two_pos(to(c * 0.5 - half, c * 0.5 - half), to(c * 0.5 + half, c * 0.5 + half));
                        p.rect_stroke(base, 2.0, egui::Stroke::new(1.5, egui::Color32::from_rgb(0x7F, 0xE0, 0xA0)), egui::StrokeKind::Inside);
                        for [x, y, w, d] in &plan.walls {
                            p.rect_filled(egui::Rect::from_center_size(to(*x, *y), egui::vec2((w * k).max(1.5), (d * k).max(1.5))), 0.0, egui::Color32::from_rgb(0xC8, 0xB8, 0x7A));
                        }
                        for [x, y] in &plan.pillars {
                            p.rect_filled(egui::Rect::from_center_size(to(*x, *y), egui::vec2((0.6 * k).max(2.0), (0.6 * k).max(2.0))), 0.0, egui::Color32::from_rgb(0xD8, 0xC8, 0x8A));
                        }
                        for [x, y] in &plan.stains {
                            p.circle_filled(to(*x, *y), (0.8 * k).max(1.5), egui::Color32::from_rgba_unmultiplied(0x6A, 0x5A, 0x30, 140));
                        }
                        for ([x, y], state) in &plan.lights {
                            let colour = match state {
                                LightState::Working => egui::Color32::from_rgb(0xFF, 0xF1, 0xC8),
                                LightState::Flickering => egui::Color32::from_rgb(0xF0, 0x8C, 0x3C),
                                LightState::Dying => egui::Color32::from_rgb(0xE8, 0x5A, 0x4A),
                                LightState::Dead => egui::Color32::from_rgb(0x55, 0x50, 0x48),
                            };
                            p.circle_filled(to(*x, *y), (0.35 * k).clamp(1.5, 4.0), colour);
                        }
                        // The key, top left; the size, bottom right.
                        let mut x = rect.left() + 16.0;
                        let y = rect.top() + 20.0;
                        for (word, colour) in [("Working", egui::Color32::from_rgb(0xFF, 0xF1, 0xC8)), ("Flickering", egui::Color32::from_rgb(0xF0, 0x8C, 0x3C)), ("Dead", egui::Color32::from_rgb(0x55, 0x50, 0x48)), ("Dying", egui::Color32::from_rgb(0xE8, 0x5A, 0x4A))] {
                            p.rect_filled(egui::Rect::from_center_size(egui::pos2(x + 4.0, y), egui::vec2(7.0, 7.0)), 1.5, colour);
                            let g = p.layout_no_wrap(word.to_string(), egui::FontId::proportional(12.5), look::SOFT);
                            let w = g.size().x;
                            p.galley(egui::pos2(x + 14.0, y - g.size().y / 2.0), g, look::SOFT);
                            x += w + 32.0;
                        }
                        p.rect_stroke(egui::Rect::from_center_size(egui::pos2(x + 4.0, y), egui::vec2(7.0, 7.0)), 1.5, egui::Stroke::new(1.5, egui::Color32::from_rgb(0x7F, 0xE0, 0xA0)), egui::StrokeKind::Inside);
                        let gg = p.layout_no_wrap("Forward base".to_string(), egui::FontId::proportional(12.5), look::SOFT);
                        let w = gg.size().x;
                        p.galley(egui::pos2(x + 14.0, y - gg.size().y / 2.0), gg, look::SOFT);
                        let chunks = (2 * g.reach.max(0) + 1).pow(2);
                        p.text(egui::pos2(x + 14.0 + w + 20.0, y), egui::Align2::LEFT_CENTER, format!("{chunks} generated chunks around the spawn room"), egui::FontId::proportional(12.5), look::TEXT);
                        p.text(rect.right_bottom() - egui::vec2(16.0, 14.0), egui::Align2::RIGHT_BOTTOM, format!("{chunks} chunks · {span_x:.0} × {span_y:.0} m"), egui::FontId::monospace(11.5), look::SOFT);
                        ui.add_space(10.0);
                        // What it makes.
                        let (reach, total) = g.reachable();
                        let walls_per = plan.walls.len() as f32 / chunks as f32;
                        let lights_per = plan.lights.iter().filter(|l| l.1 != LightState::Dead).count() as f32 / chunks as f32;
                        let w = (left_w - 30.0) / 4.0;
                        ui.horizontal(|ui| {
                            for (label, value, good) in [("Reachable cells", format!("{reach} / {total}"), reach == total), ("Walls per chunk", format!("{walls_per:.1}"), true), ("Lights per chunk", format!("{lights_per:.1}"), true), ("Clear view at spawn", format!("{:.0} m min", g.clear_view()), true)] {
                                let (r, _) = ui.allocate_exact_size(egui::vec2(w, 68.0), egui::Sense::hover());
                                ui.painter().rect_filled(r, egui::CornerRadius::same(10), look::CARD);
                                ui.painter().text(r.left_top() + egui::vec2(14.0, 14.0), egui::Align2::LEFT_TOP, label, egui::FontId::proportional(12.0), look::DIM);
                                ui.painter().text(r.left_top() + egui::vec2(14.0, 34.0), egui::Align2::LEFT_TOP, value, egui::FontId::new(20.0, egui::FontFamily::Name("Geist Medium".into())), if good { look::TEXT } else { look::BAD });
                            }
                        });
                        if let Some(tests) = &pane.tests {
                            ui.add_space(6.0);
                            let passed = tests.iter().filter(|t| t.1).count();
                            ui.horizontal_wrapped(|ui| {
                                ui.label(egui::RichText::new(format!("Layout tests: {passed} of {} passed.", tests.len())).color(if passed == tests.len() { look::GOOD_TEXT } else { look::BAD }));
                                for (what, ok) in tests {
                                    ui.label(egui::RichText::new(format!("{} {what}", if *ok { "✓" } else { "✗" })).small().color(if *ok { look::SOFT } else { look::BAD }));
                                }
                            });
                        }
                    });
                    ui.vertical(|ui| {
                        ui.set_width(right_w);
                        let mut changed = false;
                        look::card().show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.set_width(right_w - 26.0);
                                ui.label(egui::RichText::new("Seed").strong().color(look::TEXT));
                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    let mut text = g.seed.to_string();
                                    if ui.add(egui::TextEdit::singleline(&mut text).font(egui::TextStyle::Monospace).desired_width(right_w - 80.0)).changed() {
                                        if let Ok(n) = text.trim().parse::<u64>() {
                                            g.seed = n;
                                            changed = true;
                                        }
                                    }
                                    let (r, resp) = ui.allocate_exact_size(egui::vec2(34.0, 30.0), egui::Sense::click());
                                    ui.painter().rect_filled(r, egui::CornerRadius::same(8), if resp.hovered() { look::RAISED } else { look::CARD });
                                    look::icon(ui.painter(), r.center(), 14.0, look::Icon::Turn, look::TEXT);
                                    if resp.on_hover_text("Another seed").clicked() {
                                        g.seed = g.seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407) >> 1;
                                        changed = true;
                                    }
                                });
                                changed |= switch(ui, "New seed every run", &mut g.new_seed_each_run, true, "");
                            });
                        });
                        ui.add_space(8.0);
                        look::card().show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.set_width(right_w - 26.0);
                                ui.label(egui::RichText::new("Layout").strong().color(look::TEXT));
                                changed |= slider(ui, "Openness", &mut g.open, 0.0..=1.0, |v| format!("{v:.2}"));
                                changed |= slider(ui, "Open room chance", &mut g.room_chance, 0.0..=1.0, |v| format!("{v:.2}"));
                                changed |= slider(ui, "Pillar chance", &mut g.pillar_chance, 0.0..=1.0, |v| format!("{v:.2}"));
                                changed |= slider(ui, "Forward base size", &mut g.base_size, 4.0..=40.0, |v| format!("{v:.0} × {v:.0} m"));
                            });
                        });
                        ui.add_space(8.0);
                        look::card().show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.set_width(right_w - 26.0);
                                ui.label(egui::RichText::new("Horror").strong().color(look::TEXT));
                                let mut dark = g.darkness * 100.0;
                                if slider(ui, "Darkness", &mut dark, 0.0..=100.0, |v| format!("{v:.0}%")) {
                                    g.darkness = dark / 100.0;
                                    changed = true;
                                }
                                changed |= slider(ui, "Dark zone size", &mut g.dark_zone, 0.5..=10.0, |v| format!("{v:.1} cells"));
                                changed |= slider(ui, "Stains", &mut g.stains, 0.0..=1.0, |v| format!("{v:.2}"));
                                changed |= switch(ui, "Flickering lights", &mut g.flicker, true, "");
                                changed |= switch(ui, "Dying lights", &mut g.dying, true, "");
                                let mut shifting = false;
                                switch(ui, "Room shifting (soon)", &mut shifting, false, "Rooms that rearrange while nobody looks aren't in the Rust engine yet");
                            });
                        });
                        if changed {
                            pane.tests = None;
                        }
                    });
                });
            });
        }
        if apply || walk {
            let g = pane.gen.clone();
            let top = self.apply_generated(&g);
            self.selected = Some(top);
            self.note(format!("built the generated level (seed {}): rooms, {} lights, stains", g.seed, g.plan().lights.iter().filter(|l| l.1 != LightState::Dead).count()));
            self.changed();
            if walk {
                // From the middle of the spawn room, looking along it.
                self.camera.eye = Vec3::new(g.cell_size * 0.5, g.cell_size * 0.5, 1.7);
                self.camera.pitch = 0.0;
                self.play_here();
            }
        }
        if !close {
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

    #[test]
    fn layout_tests_pass_for_the_usual_place() {
        let g = hearth_game::generated::GeneratedLevel::default();
        let t = super::layout_tests(&g);
        assert!(t.iter().all(|(_, ok)| *ok), "{t:?}");
    }
}
