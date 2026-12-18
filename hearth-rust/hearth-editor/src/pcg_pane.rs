//! The scatter rules' graph in the inspector (hearth_game::pcg): each rule as a box with its settings and what feeds
//! it, added from a list, a ready-made rail-side graph, and the hand edits kept on top (forgettable).

use hearth_game::pcg::{PcgGraph, PcgRule};
use hearth_game::BasicShape;
use hearth_world::{Entity, Name, World};

fn title(r: &PcgRule) -> &'static str {
    match r {
        PcgRule::OnGround { .. } => "On the ground",
        PcgRule::AlongTrack { .. } => "Along a track",
        PcgRule::InBox { .. } => "In a box",
        PcgRule::Slope { .. } => "Gentle ground only",
        PcgRule::Height { .. } => "Between two heights",
        PcgRule::NearTrack { .. } => "Distance from a track",
        PcgRule::Noise { .. } => "Clumps (noise)",
        PcgRule::Spacing { .. } => "Spaced apart",
        PcgRule::Shape { .. } => "Turn and size",
        PcgRule::Merge => "Merge",
        PcgRule::Without { .. } => "Without (away from others)",
        PcgRule::Place { .. } => "Place",
    }
}

/// Every kind of rule, as it's added.
fn blanks(track: &str) -> Vec<PcgRule> {
    vec![
        PcgRule::OnGround { per_100m2: 1.0 },
        PcgRule::AlongTrack { track: track.into(), spacing: 10.0, side: 5.0, both_sides: true },
        PcgRule::InBox { half: [10.0, 10.0, 5.0], per_100m3: 1.0 },
        PcgRule::Slope { max_degrees: 30.0 },
        PcgRule::Height { min: -1000.0, max: 1000.0 },
        PcgRule::NearTrack { track: track.into(), min: 5.0, max: 50.0 },
        PcgRule::Noise { size: 20.0, threshold: 0.5 },
        PcgRule::Spacing { spacing: 2.0 },
        PcgRule::Shape { yaw: true, min_scale: 0.8, max_scale: 1.2, jitter: 0.5, on_ground: true },
        PcgRule::Merge,
        PcgRule::Without { radius: 5.0 },
        PcgRule::Place { model: String::new(), shape: Some(BasicShape::Cube), color: [0.6, 0.6, 0.6, 1.0] },
    ]
}

fn num(ui: &mut egui::Ui, v: &mut f32, label: &str, range: std::ops::RangeInclusive<f32>) -> bool {
    ui.add(egui::DragValue::new(v).range(range).speed(0.1).prefix(format!("{label} "))).changed()
}

/// The rules' box for an entity with a `PcgGraph`. Gives true when something changed (one Undo step).
pub fn rules_box(ui: &mut egui::Ui, w: &mut World, e: Entity) -> bool {
    let mut done = false;
    let tracks: Vec<String> = w.query::<hearth_game::rails::Track>().filter_map(|(t, _)| w.get::<Name>(t).map(|n| n.0.clone())).collect();
    let placed = w.get::<hearth_game::pcg::PcgBuilt>(e).map(|b| (b.placed.len(), b.notes.clone())).unwrap_or_default();
    let Some(g) = w.get_mut::<PcgGraph>(e) else { return false };
    egui::CollapsingHeader::new("Scatter rules (PCG)").default_open(true).show(ui, |ui| {
        ui.label(format!("{} things placed, {} hand edits kept on top", placed.0, g.edits.len()));
        for n in &placed.1 {
            ui.colored_label(egui::Color32::from_rgb(230, 160, 90), n);
        }
        ui.horizontal(|ui| {
            done |= ui.add(egui::DragValue::new(&mut g.seed).prefix("Seed ")).changed();
            done |= num(ui, &mut g.area[0], "Area x ±", 1.0..=100_000.0);
            done |= num(ui, &mut g.area[1], "y ±", 1.0..=100_000.0);
        });
        ui.horizontal(|ui| {
            done |= ui.add(egui::Slider::new(&mut g.density, 0.05..=2.0).text("Density (quality)")).changed();
            if !g.edits.is_empty() && ui.button("Forget the hand edits").on_hover_text("Everything back where the rules put it").clicked() {
                g.edits.clear();
                done = true;
            }
        });
        let ids: Vec<(u32, &'static str)> = g.nodes.iter().map(|n| (n.id, title(&n.rule))).collect();
        let mut gone = None;
        for (k, n) in g.nodes.iter_mut().enumerate() {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.strong(format!("{} · {}", n.id, title(&n.rule)));
                    if ui.small_button("✕").on_hover_text("Take this rule away").clicked() {
                        gone = Some(k);
                    }
                });
                // What feeds it: each input's drop-down, and one more to add.
                if !matches!(n.rule, PcgRule::OnGround { .. } | PcgRule::AlongTrack { .. } | PcgRule::InBox { .. }) {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Fed by");
                        let mut drop = None;
                        for (slot, input) in n.inputs.iter_mut().enumerate() {
                            let name = ids.iter().find(|(i, _)| i == input).map(|(i, t)| format!("{i} · {t}")).unwrap_or_else(|| format!("{input} (missing)"));
                            egui::ComboBox::from_id_salt(("pcg input", e, n.id, slot)).selected_text(name).show_ui(ui, |ui| {
                                for (i, t) in ids.iter().filter(|(i, _)| *i != n.id) {
                                    done |= ui.selectable_value(input, *i, format!("{i} · {t}")).changed();
                                }
                                if ui.selectable_label(false, "(nothing)").clicked() {
                                    drop = Some(slot);
                                }
                            });
                        }
                        if let Some(d) = drop {
                            n.inputs.remove(d);
                            done = true;
                        }
                        egui::ComboBox::from_id_salt(("pcg add input", e, n.id)).selected_text("+").show_ui(ui, |ui| {
                            for (i, t) in ids.iter().filter(|(i, _)| *i != n.id) {
                                if ui.selectable_label(false, format!("{i} · {t}")).clicked() {
                                    n.inputs.push(*i);
                                    done = true;
                                }
                            }
                        });
                    });
                }
                let track_pick = |ui: &mut egui::Ui, track: &mut String, salt: u32| {
                    let mut changed = false;
                    egui::ComboBox::from_id_salt(("pcg track", e, salt)).selected_text(if track.is_empty() { "Pick a track" } else { track.as_str() }).show_ui(ui, |ui| {
                        for t in &tracks {
                            changed |= ui.selectable_value(track, t.clone(), t).changed();
                        }
                    });
                    changed
                };
                ui.horizontal_wrapped(|ui| match &mut n.rule {
                    PcgRule::OnGround { per_100m2 } => done |= num(ui, per_100m2, "Per 100 m²", 0.0..=1000.0),
                    PcgRule::AlongTrack { track, spacing, side, both_sides } => {
                        done |= track_pick(ui, track, n.id);
                        done |= num(ui, spacing, "Every (m)", 0.1..=10_000.0);
                        done |= num(ui, side, "Off to the side (m)", -1000.0..=1000.0);
                        done |= ui.checkbox(both_sides, "Both sides").changed();
                    }
                    PcgRule::InBox { half, per_100m3 } => {
                        for (a, l) in half.iter_mut().zip(["x ±", "y ±", "z ±"]) {
                            done |= num(ui, a, l, 0.1..=10_000.0);
                        }
                        done |= num(ui, per_100m3, "Per 100 m³", 0.0..=1000.0);
                    }
                    PcgRule::Slope { max_degrees } => done |= num(ui, max_degrees, "Steepest (°)", 0.0..=90.0),
                    PcgRule::Height { min, max } => {
                        done |= num(ui, min, "From (m)", -100_000.0..=100_000.0);
                        done |= num(ui, max, "To (m)", -100_000.0..=100_000.0);
                    }
                    PcgRule::NearTrack { track, min, max } => {
                        done |= track_pick(ui, track, n.id);
                        done |= num(ui, min, "From (m)", 0.0..=100_000.0);
                        done |= num(ui, max, "To (m)", 0.0..=100_000.0);
                    }
                    PcgRule::Noise { size, threshold } => {
                        done |= num(ui, size, "Clump size (m)", 0.5..=10_000.0);
                        done |= ui.add(egui::Slider::new(threshold, 0.0..=1.0).text("Clearings")).changed();
                    }
                    PcgRule::Spacing { spacing } => done |= num(ui, spacing, "At least (m) apart", 0.01..=1000.0),
                    PcgRule::Shape { yaw, min_scale, max_scale, jitter, on_ground } => {
                        done |= ui.checkbox(yaw, "Turned at random").changed();
                        done |= num(ui, min_scale, "Size from", 0.01..=100.0);
                        done |= num(ui, max_scale, "to", 0.01..=100.0);
                        done |= num(ui, jitter, "Nudge (m)", 0.0..=100.0);
                        done |= ui.checkbox(on_ground, "On the ground").changed();
                    }
                    PcgRule::Merge => {
                        ui.weak("All of its inputs' points");
                    }
                    PcgRule::Without { radius } => done |= num(ui, radius, "Away from the others by (m)", 0.0..=10_000.0),
                    PcgRule::Place { model, shape, color } => {
                        let r = ui.add(egui::TextEdit::singleline(model).hint_text("a model file (empty: a shape)").desired_width(150.0));
                        done |= r.lost_focus();
                        if model.is_empty() {
                            egui::ComboBox::from_id_salt(("pcg shape", e, n.id)).selected_text(format!("{:?}", shape.unwrap_or(BasicShape::Cube))).show_ui(ui, |ui| {
                                for s in BasicShape::ALL {
                                    done |= ui.selectable_value(shape, Some(s), format!("{s:?}")).changed();
                                }
                            });
                            done |= ui.color_edit_button_rgba_unmultiplied(color).changed();
                        }
                    }
                });
            });
        }
        if let Some(k) = gone {
            let id = g.nodes[k].id;
            g.nodes.remove(k);
            for n in &mut g.nodes {
                n.inputs.retain(|&i| i != id);
            }
            done = true;
        }
        let first_track = tracks.first().cloned().unwrap_or_default();
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt(("pcg add rule", e)).selected_text("Add a rule").show_ui(ui, |ui| {
                let last = g.nodes.last().map(|n| n.id);
                for r in blanks(&first_track) {
                    if ui.selectable_label(false, title(&r)).clicked() {
                        let feeds: Vec<u32> = if matches!(r, PcgRule::OnGround { .. } | PcgRule::AlongTrack { .. } | PcgRule::InBox { .. }) { Vec::new() } else { last.into_iter().collect() };
                        g.add(r, &feeds);
                        done = true;
                    }
                }
            });
            let can = !first_track.is_empty();
            if ui.add_enabled(can, egui::Button::new("Rail-side preset")).on_hover_text("Trees away from the line, a fence and poles along it").on_disabled_hover_text("Add a track first: the preset follows it").clicked() {
                let keep = (g.seed, g.edits.clone());
                *g = PcgGraph::rail_side(&first_track);
                (g.seed, g.edits) = keep;
                done = true;
            }
        });
    });
    done
}

/// A grown tree's box in the inspector: its shape, the light, pruning, and saving it as a plant model.
pub fn tree_box(ui: &mut egui::Ui, w: &mut World, e: Entity, folder: &std::path::Path) -> bool {
    use hearth_game::trees::{CrownShape, GrownTree};
    let mut done = false;
    let Some(t) = w.get_mut::<GrownTree>(e) else { return false };
    egui::CollapsingHeader::new("Grown tree").default_open(true).show(ui, |ui| {
        ui.horizontal(|ui| {
            for (name, preset) in [("Tree", GrownTree::default()), ("Bush", GrownTree::bush()), ("Fir", GrownTree::fir())] {
                if ui.button(name).on_hover_text("Start again from this kind (keeps the seed)").clicked() {
                    let seed = t.seed;
                    *t = GrownTree { seed, ..preset };
                    done = true;
                }
            }
        });
        done |= ui.add(egui::DragValue::new(&mut t.seed).prefix("Seed ")).changed();
        ui.horizontal(|ui| {
            for (s, name) in [(CrownShape::Round, "Round"), (CrownShape::Cone, "Cone"), (CrownShape::Column, "Column")] {
                done |= ui.radio_value(&mut t.shape, s, name).changed();
            }
        });
        done |= ui.add(egui::Slider::new(&mut t.trunk, 0.0..=20.0).text("Trunk (m)")).changed();
        done |= ui.add(egui::Slider::new(&mut t.crown_height, 0.5..=40.0).text("Crown height (m)")).changed();
        done |= ui.add(egui::Slider::new(&mut t.crown_radius, 0.3..=20.0).text("Crown width (m)")).changed();
        done |= ui.add(egui::Slider::new(&mut t.reach_for_light, 0.0..=1.0).text("Reaches for the light")).changed();
        ui.horizontal(|ui| {
            ui.label("Light from");
            for (k, l) in ["x", "y", "up"].iter().enumerate() {
                done |= ui.add(egui::DragValue::new(&mut t.light[k]).speed(0.05).range(-1.0..=1.0).prefix(format!("{l} "))).changed();
            }
        });
        ui.horizontal(|ui| {
            ui.label("Lean (m)");
            done |= ui.add(egui::DragValue::new(&mut t.lean[0]).speed(0.05).prefix("x ")).changed();
            done |= ui.add(egui::DragValue::new(&mut t.lean[1]).speed(0.05).prefix("y ")).changed();
        });
        done |= ui.add(egui::Slider::new(&mut t.points, 50..=4000).logarithmic(true).text("Fullness (quality)")).changed();
        done |= ui.add(egui::Slider::new(&mut t.shade_drop, 0.2..=1.0).text("Keep shaded twigs")).changed();
        done |= ui.add(egui::Slider::new(&mut t.prune_below, 0.0..=20.0).text("Prune branches below (m)")).changed();
        ui.horizontal(|ui| {
            ui.label(format!("{} branches pruned by number", t.pruned.len()));
            let mut n: u32 = 0;
            let r = ui.add(egui::DragValue::new(&mut n).prefix("Prune branch "));
            if r.changed() && n > 0 && !t.pruned.contains(&n) {
                t.pruned.push(n);
                done = true;
            }
            if !t.pruned.is_empty() && ui.button("Grow them back").clicked() {
                t.pruned.clear();
                done = true;
            }
        });
        ui.horizontal(|ui| {
            done |= ui.color_edit_button_rgba_unmultiplied(&mut t.bark).changed();
            ui.label("Bark");
            done |= ui.color_edit_button_rgba_unmultiplied(&mut t.leaf).changed();
            ui.label("Leaves");
        });
        done |= ui.checkbox(&mut t.detail, "Nanite-style detail (full up close, fewer triangles far away)").changed();
        let said = egui::Id::unique(("tree saved", e));
        if ui.button("Save as a plant model").on_hover_text("A .glb in the project's trees folder, for the terrain's plants").clicked() {
            let path = folder.join("trees").join(format!("tree-{}.glb", t.seed));
            let text = match hearth_game::trees::save_model(t, &path) {
                Ok(()) => format!("Saved {} (pick it as a plant's model)", path.display()),
                Err(err) => format!("The tree couldn't be saved: {err}"),
            };
            ui.ctx().data_mut(|d| d.insert_temp(said, text));
        }
        if let Some(text) = ui.ctx().data(|d| d.get_temp::<String>(said)) {
            ui.weak(text);
        }
    });
    done
}
