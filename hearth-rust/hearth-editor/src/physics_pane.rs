//! Physics settings (HearthPhysicsPane), as approved: what collides with what (the project's collision matrix: tick
//! a box to make two layers bump into each other), the world's gravity and physics steps a second, and the player's
//! body (its height, width, step up, steepest slope, walking and sprinting speed and jump, from the level's player).
//! Kept in the project's physics.json as they change, and used by the editor and the game. Show colliders draws
//! every collision shape in the view.

use hearth_physics::{layers, Settings, ShapeKind};

use crate::look;
use crate::Editor;

/// The layers in the matrix, with the names the window shows (Hearth's layer behind each).
pub const SHOWN: [(u8, &str); 5] = [(layers::WORLD, "World"), (layers::PLAYER, "Player"), (layers::MONSTER, "Entities"), (layers::PROP, "Items"), (layers::TRIGGER, "Triggers")];

pub struct PhysicsPane {
    pub settings: Settings,
    pub problem: Option<String>,
}

/// The level's player body: (height, width, step up, steepest slope, walk, sprint, jump height), from the thing with
/// First person (its capsule and walker), or None.
pub fn player_body(w: &hearth_world::World) -> Option<(f32, f32, f32, f32, f32, f32, f32)> {
    let (e, fp) = w.query::<hearth_game::FirstPerson>().next()?;
    let walker = w.get::<hearth_game::Walker>(e).copied().unwrap_or_default();
    let scale = w.get::<hearth_world::Transform>(e).map(|t| t.scale).unwrap_or(glam::Vec3::ONE);
    let (height, width) = match w.get::<hearth_physics::Shape>(e).map(|s| &s.kind) {
        Some(ShapeKind::Capsule { half_height, radius }) => ((half_height + radius) * 2.0 * scale.z, radius * 2.0 * scale.x),
        Some(ShapeKind::Cylinder { half_height, radius }) => (half_height * 2.0 * scale.z, radius * 2.0 * scale.x),
        Some(ShapeKind::Box { half }) => (half.z * 2.0 * scale.z, half.x.max(half.y) * 2.0 * scale.x),
        _ => (1.8, 0.7),
    };
    let jump = walker.jump_speed * walker.jump_speed / (2.0 * walker.gravity.max(0.1));
    Some((height, width, walker.step_height, walker.max_slope, fp.speed, fp.sprint_speed, jump))
}

impl Editor {
    pub(crate) fn physics_box(&mut self, ui: &mut egui::Ui) {
        let Some(mut pane) = self.physics_pane.take() else { return };
        let project = crate::hub::project_of(&self.folder).unwrap_or_else(|| self.folder.clone());
        let mut close = false;
        let mut changed = false;
        let body = player_body(&self.game.world);
        if crate::tabs::shown(ui.ctx(), "Physics") {
            crate::tabs::place(ui.ctx(), egui::Window::new("Physics").title_bar(false).default_size([1500.0, 860.0]).fade_in(false), "Physics").show(ui.ctx(), |ui| {
                crate::tabs::fill(ui);
                ui.horizontal(|ui| {
                    let _ = look::flame_tile(ui, 30.0);
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new("Physics").color(look::TEXT).strong());
                        ui.label(egui::RichText::new("Collisions, the player's body, gravity").color(look::DIM).small());
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(look::pill_button("Close")).clicked() {
                            close = true;
                        }
                        let b = if self.show_colliders { look::pill_button("Show colliders in the viewport").fill(look::PICKED) } else { look::pill_button("Show colliders in the viewport") };
                        if ui.add(b).on_hover_text("Every collision shape drawn in the view").clicked() {
                            self.show_colliders = !self.show_colliders;
                        }
                    });
                });
                ui.add_space(8.0);
                ui.horizontal_top(|ui| {
                    let wide = (ui.available_width() - 350.0).max(480.0);
                    ui.vertical(|ui| {
                        ui.set_width(wide);
                        look::card().show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.set_width(ui.available_width().max(1.0));
                                ui.label(look::heading("What collides with what", 16.0));
                                ui.label(egui::RichText::new("Tick a box to make two layers bump into each other.").color(look::DIM));
                                ui.add_space(8.0);
                                egui::Grid::new(ui.scope_id().with("matrix")).num_columns(SHOWN.len() + 1).spacing([60.0, 10.0]).show(ui, |ui| {
                                    ui.label("");
                                    for (_, name) in SHOWN {
                                        ui.label(egui::RichText::new(name).color(look::SOFT));
                                    }
                                    ui.end_row();
                                    for (i, (a, row)) in SHOWN.iter().enumerate().take(SHOWN.len() - 1) {
                                        ui.label(egui::RichText::new(*row).color(look::TEXT));
                                        for (j, (b, col)) in SHOWN.iter().enumerate() {
                                            if j < i {
                                                ui.label("");
                                                continue;
                                            }
                                            let mut on = pane.settings.bumps(*a, *b);
                                            if ui.checkbox(&mut on, "").on_hover_text(format!("{row} and {col} ({} and {})", layers::name(*a), layers::name(*b))).changed() {
                                                pane.settings.set(*a, *b, on);
                                                changed = true;
                                            }
                                        }
                                        ui.end_row();
                                    }
                                });
                            });
                        });
                        ui.add_space(10.0);
                        look::card().show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.set_width(ui.available_width().max(1.0));
                                ui.set_min_height(460.0);
                                ui.label(look::heading("World", 16.0));
                                let w = ui.available_width();
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new("Gravity").color(look::TEXT));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        let _ = look::chip(ui, &format!("{:.1} m/s²", pane.settings.gravity), look::SOFT);
                                    });
                                });
                                ui.spacing_mut().slider_width = w;
                                changed |= crate::finished(&ui.add(egui::Slider::new(&mut pane.settings.gravity, 0.0..=20.0).show_value(false)));
                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new("Physics steps per second").color(look::TEXT));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        let _ = look::chip(ui, &format!("{:.0}", pane.settings.rate), look::SOFT);
                                    });
                                });
                                changed |= crate::finished(&ui.add(egui::Slider::new(&mut pane.settings.rate, 30.0..=180.0).step_by(10.0).show_value(false)));
                                if let Some(p) = &pane.problem {
                                    ui.add_space(8.0);
                                    ui.colored_label(look::BAD, p);
                                }
                                ui.add_space(8.0);
                                ui.label(egui::RichText::new(format!("Kept in {}", Settings::file(&project).display())).color(look::FAINT).small());
                            });
                        });
                    });
                    look::card().show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(300.0);
                            ui.set_min_height(760.0);
                            ui.label(look::heading("Player body", 16.0));
                            let (r, _) = ui.allocate_exact_size(egui::vec2(300.0, 180.0), egui::Sense::hover());
                            ui.painter().rect_filled(r, egui::CornerRadius::same(10), look::BACK);
                            match body {
                                Some((height, width, step, slope, walk, sprint, jump)) => {
                                    let k = 150.0 / height.max(0.1);
                                    let cap = egui::Rect::from_center_size(r.center(), egui::vec2((width * k).clamp(12.0, 140.0), (height * k).min(160.0)));
                                    ui.painter().rect(cap, egui::CornerRadius::same((cap.width() / 2.0).min(127.0) as u8), egui::Color32::from_rgb(0x1C, 0x24, 0x1E), egui::Stroke::new(2.0, look::GOOD), egui::StrokeKind::Inside);
                                    let pair = |ui: &mut egui::Ui, a: &str, b: String| {
                                        ui.horizontal(|ui| {
                                            ui.set_min_height(28.0);
                                            ui.label(egui::RichText::new(a).color(look::DIM));
                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                ui.label(egui::RichText::new(b).color(look::TEXT));
                                            });
                                        });
                                    };
                                    ui.add_space(8.0);
                                    pair(ui, "Height", format!("{height:.1} m"));
                                    pair(ui, "Width", format!("{width:.1} m"));
                                    pair(ui, "Step up", format!("{step:.2} m"));
                                    pair(ui, "Steepest slope", format!("{slope:.0}°"));
                                    pair(ui, "Walk / sprint", format!("{walk:.1} / {sprint:.1} m/s"));
                                    pair(ui, "Jump", format!("{jump:.1} m"));
                                    ui.label(egui::RichText::new("From the level's player (its First person, Walker and shape): change them there.").color(look::FAINT).small());
                                }
                                None => {
                                    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, "No player", egui::FontId::proportional(14.0), look::DIM);
                                    ui.label(egui::RichText::new("This level has no player yet: give a thing First person (and a Walker and a capsule) and its body shows here.").color(look::DIM));
                                }
                            }
                        });
                    });
                });
            });
        }
        if changed {
            self.game.physics.use_settings(&pane.settings);
            if pane.problem.is_none() {
                if let Err(e) = pane.settings.save(&project) {
                    pane.problem = Some(e);
                }
            }
        }
        if !close {
            self.physics_pane = Some(pane);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_player_body_is_read_from_the_level() {
        let mut w = hearth_world::World::new();
        assert!(super::player_body(&w).is_none());
        let p = w.spawn_named("Player", hearth_world::Transform::default());
        w.insert(p, hearth_game::FirstPerson::default());
        w.insert(p, hearth_game::Walker::default());
        w.insert(p, hearth_physics::Shape::new(hearth_physics::ShapeKind::Capsule { half_height: 0.55, radius: 0.35 }));
        let (h, wd, step, _, walk, sprint, jump) = super::player_body(&w).unwrap();
        assert!((h - 1.8).abs() < 1e-4 && (wd - 0.7).abs() < 1e-4 && step > 0.0 && sprint > walk && jump > 0.5, "{h} {wd} {jump}");
    }
}
