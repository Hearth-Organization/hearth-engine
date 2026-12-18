//! Destruction (the editor's Destruction tab): how the picked thing breaks, set up as a graph of steps (its mesh,
//! sites spread or crowded round a hit, the fracture, bond strength, anchoring, joining small pieces). Drag the
//! steps about, pick one to change it; the pieces are drawn on the right, pulled apart so each shows, with what's
//! anchored darker. "Bake" saves the pieces next to the level (`<name>.hfracture`) and the thing then breaks into
//! exactly these while playing; without a bake it breaks round wherever it's hit.

use glam::Vec3;
use hearth_fracture::{box_mesh, Collection, Graph, Node, Step, Tri};
use hearth_world::{Entity, Name};

use crate::look;
use crate::Editor;

/// The steps that can be added, with a new one's settings.
pub fn new_steps() -> Vec<Step> {
    vec![
        Step::OwnMesh,
        Step::Box { half: Vec3::splat(0.5) },
        Step::Uniform { count: 24, seed: 1 },
        Step::Clustered { count: 24, seed: 1, around: Vec3::ZERO, spread: 0.5 },
        Step::Fracture,
        Step::Strength { per_square_metre: 400.0 },
        Step::Anchor { below: 0.0 },
        Step::MergeSmall { volume: 0.0005 },
    ]
}

/// The Destruction tab.
pub struct FracturePane {
    /// The thing being set up (None: a 1 m box, to try things).
    pub target: Option<Entity>,
    pub graph: Graph,
    /// The step picked.
    pub picked: usize,
    pub result: Option<Result<Collection, String>>,
    /// How far apart the pieces are drawn (0: as they fit together).
    pub explode: f32,
    /// What the last Bake did.
    pub baked: Option<Result<String, String>>,
    dragging: Option<usize>,
}

impl FracturePane {
    pub fn new(target: Option<Entity>, graph: Option<Graph>) -> FracturePane {
        FracturePane { target, graph: graph.unwrap_or_default(), picked: 2, result: None, explode: 0.35, baked: None, dragging: None }
    }

    /// Runs the graph on the mesh.
    pub fn run(&mut self, mesh: &[Tri]) {
        self.result = Some(self.graph.run(mesh));
    }

    /// Adds a step wired from the picked one (a second wire from the step before it, when it needs two).
    pub fn add_step(&mut self, step: Step) {
        let from = self.picked.min(self.graph.nodes.len().saturating_sub(1));
        let at = self.graph.nodes.get(from).map(|n| [n.at[0] + 220.0, n.at[1] + 40.0]).unwrap_or([0.0, 0.0]);
        let mut inputs = Vec::new();
        for k in 0..step.inputs() {
            inputs.push(from.saturating_sub(k));
        }
        self.graph.nodes.push(Node { step, inputs, at });
        self.picked = self.graph.nodes.len() - 1;
    }
}

/// The thing's mesh, or a 1 m box when it has none.
fn mesh_for(ed: &Editor, target: Option<Entity>) -> (Vec<Tri>, bool) {
    match target.map(|e| hearth_game::destruction::own_mesh(&ed.game.world, e)) {
        Some(m) if !m.is_empty() => (m, true),
        _ => (box_mesh(Vec3::splat(0.5)), false),
    }
}

/// Draws pieces turned to show three sides, pulled apart by `explode`.
pub fn draw_pieces(ui: &mut egui::Ui, c: &Collection, explode: f32, size: egui::Vec2) {
    let (r, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let p = ui.painter().with_clip_rect(r);
    p.rect_filled(r, egui::CornerRadius::same(10), look::BACK);
    if c.parts.is_empty() {
        return;
    }
    let all: Vec<usize> = (0..c.parts.len()).collect();
    let (mid, _) = c.centre_of(&all);
    let view = Vec3::new(1.0, -1.6, 0.9).normalize();
    let right = Vec3::Z.cross(view).normalize();
    let up = view.cross(right);
    let light = Vec3::new(0.4, -0.7, 0.8).normalize();
    // Every triangle with its depth, far first.
    let mut tris: Vec<(f32, [egui::Pos2; 3], egui::Color32)> = Vec::new();
    let mut lo = egui::Vec2::splat(f32::MAX);
    let mut hi = egui::Vec2::splat(f32::MIN);
    let mut flat = Vec::new();
    for (k, part) in c.parts.iter().enumerate() {
        let shift = (part.centre - mid) * explode;
        let hue = (k as f32 * 0.618_034).fract();
        let base = if part.anchored { [0.42, 0.45, 0.4] } else { [0.75 + 0.2 * hue, 0.55 + 0.25 * (1.0 - hue), 0.4 + 0.2 * hue] };
        for t in part.triangles.iter().take(4000) {
            let n = (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero();
            if n.dot(view) <= 0.0 {
                continue;
            }
            let shade = 0.35 + 0.65 * n.dot(light).max(0.0);
            let pts = t.map(|v| {
                let q = v - mid + shift;
                egui::vec2(q.dot(right), -q.dot(up))
            });
            for q in pts {
                lo = lo.min(q);
                hi = hi.max(q);
            }
            let depth = t.iter().map(|v| (*v - mid + shift).dot(view)).sum::<f32>();
            let col = egui::Color32::from_rgb((base[0] * shade * 255.0) as u8, (base[1] * shade * 255.0) as u8, (base[2] * shade * 255.0) as u8);
            flat.push((depth, pts, col));
        }
    }
    let span = (hi - lo).max(egui::Vec2::splat(1e-3));
    let scale = ((r.width() - 30.0) / span.x).min((r.height() - 30.0) / span.y);
    let centre = (lo + hi) * 0.5;
    for (depth, pts, col) in flat {
        tris.push((depth, pts.map(|q| r.center() + (q - centre) * scale), col));
    }
    tris.sort_by(|a, b| a.0.total_cmp(&b.0));
    p.add(egui::Shape::mesh(preview_mesh(&tris)));
}

/// The preview's triangles (far first) as one plain mesh. Drawn as outlined polygons, egui's smoothing stretched
/// thin triangles into long shards across the picture.
pub fn preview_mesh(tris: &[(f32, [egui::Pos2; 3], egui::Color32)]) -> egui::Mesh {
    let mut m = egui::Mesh::default();
    for (_, pts, col) in tris {
        if pts.iter().any(|q| !q.x.is_finite() || !q.y.is_finite()) {
            continue;
        }
        let base = m.vertices.len() as u32;
        for q in pts {
            m.colored_vertex(*q, *col);
        }
        m.add_triangle(base, base + 1, base + 2);
    }
    m
}

fn num(ui: &mut egui::Ui, label: &str, v: &mut f32, speed: f64) -> bool {
    let mut ch = false;
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(label).color(look::DIM));
        ch = crate::finished(&ui.add(egui::DragValue::new(v).speed(speed)));
    });
    ch
}

fn sites_row(ui: &mut egui::Ui, count: &mut u32, seed: &mut u64) -> bool {
    let mut ch = false;
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Pieces").color(look::DIM));
        ch |= crate::finished(&ui.add(egui::DragValue::new(count).range(2..=256)));
        ui.label(egui::RichText::new("Seed").color(look::DIM));
        ch |= crate::finished(&ui.add(egui::DragValue::new(seed)));
        if ui.small_button("Another").on_hover_text("A different scatter").clicked() {
            *seed = seed.wrapping_add(1);
            ch = true;
        }
    });
    ch
}

fn step_settings(ui: &mut egui::Ui, step: &mut Step) -> bool {
    let mut ch = false;
    match step {
        Step::OwnMesh | Step::Fracture => {
            ui.label(egui::RichText::new("Nothing to set.").color(look::DIM));
        }
        Step::Box { half } => {
            ch |= num(ui, "Half width", &mut half.x, 0.01);
            ch |= num(ui, "Half depth", &mut half.y, 0.01);
            ch |= num(ui, "Half height", &mut half.z, 0.01);
        }
        Step::Uniform { count, seed } => ch |= sites_row(ui, count, seed),
        Step::Clustered { count, seed, around, spread } => {
            ch |= sites_row(ui, count, seed);
            ch |= num(ui, "Hit at x", &mut around.x, 0.01);
            ch |= num(ui, "Hit at y", &mut around.y, 0.01);
            ch |= num(ui, "Hit at z", &mut around.z, 0.01);
            ch |= num(ui, "Spread (m)", spread, 0.01);
        }
        Step::Strength { per_square_metre } => ch |= num(ui, "Damage to break 1 m² of face", per_square_metre, 5.0),
        Step::Anchor { below } => ch |= num(ui, "Anchored below (m, its own space)", below, 0.01),
        Step::MergeSmall { volume } => ch |= num(ui, "Smallest piece (m³)", volume, 0.0001),
    }
    ch
}

impl Editor {
    /// Opens the Destruction tab on the picked thing.
    pub fn open_destruction(&mut self) {
        let target = self.selected;
        let graph = target.and_then(|e| self.game.world.get::<hearth_game::destruction::Destructible>(e)).and_then(|d| d.graph.clone());
        let mut pane = FracturePane::new(target, graph);
        let (mesh, _) = mesh_for(self, target);
        pane.run(&mesh);
        self.fracture_pane = Some(pane);
    }

    /// Saves the pieces next to the level and gives the thing them (and the graph that made them).
    pub fn bake_destruction(&mut self) -> Result<String, String> {
        let Some(pane) = self.fracture_pane.as_ref() else { return Err("the Destruction tab isn't open".into()) };
        let e = pane.target.ok_or("pick the thing to break first")?;
        let (mesh, real) = mesh_for(self, Some(e));
        if !real {
            return Err("it has no box shape, cube or grey box to break".into());
        }
        let graph = pane.graph.clone();
        let c = graph.run(&mesh)?;
        let name: String = self.game.world.get::<Name>(e).map(|n| n.0.clone()).unwrap_or_else(|| "broken".into());
        let file = format!("{}.hfracture", name.to_lowercase().replace(|ch: char| !ch.is_alphanumeric(), "-"));
        c.save(&self.folder.join(&file))?;
        let w = &mut self.game.world;
        let mut d = w.get::<hearth_game::destruction::Destructible>(e).cloned().unwrap_or_default();
        d.file = file.clone();
        d.graph = Some(graph);
        w.insert(e, d);
        Ok(format!("Saved {} pieces in {file}", c.parts.len()))
    }

    pub(crate) fn fracture_box(&mut self, ui: &mut egui::Ui) {
        let Some(mut pane) = self.fracture_pane.take() else { return };
        let mut close = false;
        let mut changed = false;
        let mut bake = false;
        let target_name = pane.target.and_then(|e| self.game.world.get::<Name>(e)).map(|n| n.0.clone());
        let (mesh, real) = mesh_for(self, pane.target);
        if crate::tabs::shown(ui.ctx(), "Destruction") {
            crate::tabs::place(ui.ctx(), egui::Window::new("Destruction").title_bar(false).default_size([1500.0, 860.0]).fade_in(false), "Destruction").show(ui.ctx(), |ui| {
                crate::tabs::fill(ui);
                ui.horizontal(|ui| {
                    let _ = look::flame_tile(ui, 30.0);
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new("Destruction").color(look::TEXT).strong());
                        let what = match (&target_name, real) {
                            (Some(n), true) => format!("How {n} breaks"),
                            (Some(n), false) => format!("{n} has no box shape, cube or grey box: trying on a 1 m box"),
                            (None, _) => "Nothing picked: trying on a 1 m box".to_string(),
                        };
                        ui.label(egui::RichText::new(what).color(look::DIM).small());
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(look::pill_button("Close")).clicked() {
                            close = true;
                        }
                        if ui.add_enabled(real, look::ember_button("Bake")).on_hover_text("Save these pieces next to the level; it breaks into them while playing").on_disabled_hover_text("Pick a thing with a box shape, cube or grey box").clicked() {
                            bake = true;
                        }
                        match &pane.baked {
                            Some(Ok(s)) => {
                                let _ = look::chip(ui, s, look::GOOD);
                            }
                            Some(Err(e)) => {
                                ui.colored_label(look::BAD, e);
                            }
                            None => {}
                        }
                    });
                });
                ui.add_space(8.0);
                ui.horizontal_top(|ui| {
                    // The graph.
                    let wide = (ui.available_width() - 560.0).max(520.0);
                    look::card().show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(wide);
                            ui.label(look::heading("Steps", 15.0));
                            let (r, resp) = ui.allocate_exact_size(egui::vec2(wide, 520.0), egui::Sense::click_and_drag());
                            let p = ui.painter().with_clip_rect(r);
                            p.rect_filled(r, egui::CornerRadius::same(10), look::BACK);
                            let origin = r.min + egui::vec2(16.0, 30.0);
                            // Spreads shrink to fit when the steps run wider or taller than the canvas (nothing is cut off).
                            let (far_x, far_y) = pane.graph.nodes.iter().fold((1.0f32, 1.0f32), |(x, y), n| (x.max(n.at[0]), y.max(n.at[1])));
                            let zoom = 1.0f32.min((wide - 32.0 - 180.0).max(60.0) / far_x).min((520.0 - 30.0 - 80.0) / far_y).max(0.2);
                            let node_rect = |n: &Node| egui::Rect::from_min_size(origin + egui::vec2(n.at[0] * zoom, n.at[1] * zoom), egui::vec2(180.0, 64.0));
                            // Wires.
                            for n in &pane.graph.nodes {
                                let to = node_rect(n);
                                for (slot, &i) in n.inputs.iter().enumerate() {
                                    let Some(from) = pane.graph.nodes.get(i) else { continue };
                                    let a = node_rect(from).right_center();
                                    let b = to.left_top() + egui::vec2(0.0, 22.0 + slot as f32 * 20.0);
                                    let pts: Vec<egui::Pos2> = (0..=16)
                                        .map(|k| {
                                            let t = k as f32 / 16.0;
                                            let c1 = a + egui::vec2(60.0, 0.0);
                                            let c2 = b - egui::vec2(60.0, 0.0);
                                            let u = 1.0 - t;
                                            (a.to_vec2() * u * u * u + c1.to_vec2() * 3.0 * u * u * t + c2.to_vec2() * 3.0 * u * t * t + b.to_vec2() * t * t * t).to_pos2()
                                        })
                                        .collect();
                                    p.add(egui::Shape::line(pts, egui::Stroke::new(2.0, look::EMBER)));
                                }
                            }
                            // Nodes.
                            for (k, n) in pane.graph.nodes.iter().enumerate() {
                                let nr = node_rect(n);
                                let fill = if k == pane.picked { look::PICKED } else { look::RAISED };
                                p.rect(nr, egui::CornerRadius::same(10), fill, egui::Stroke::new(if k == pane.graph.output { 2.0 } else { 1.0 }, if k == pane.graph.output { look::EMBER } else { look::LINE }), egui::StrokeKind::Inside);
                                p.text(nr.left_top() + egui::vec2(12.0, 10.0), egui::Align2::LEFT_TOP, n.step.name(), egui::FontId::proportional(13.5), look::TEXT);
                                let sub = match &n.step {
                                    Step::Uniform { count, .. } | Step::Clustered { count, .. } => format!("{count} pieces"),
                                    Step::Strength { per_square_metre } => format!("{per_square_metre:.0} a m²"),
                                    Step::Anchor { below } if *below < -1e30 => "nothing anchored".into(),
                                    Step::Anchor { below } => format!("below {below:.2} m"),
                                    Step::MergeSmall { volume } => format!("under {volume:.4} m³"),
                                    Step::Box { half } => format!("{:.2} × {:.2} × {:.2} m", half.x * 2.0, half.y * 2.0, half.z * 2.0),
                                    _ => String::new(),
                                };
                                p.text(nr.left_top() + egui::vec2(12.0, 34.0), egui::Align2::LEFT_TOP, sub, egui::FontId::proportional(12.0), look::DIM);
                                if k == pane.graph.output {
                                    p.text(nr.right_top() + egui::vec2(-10.0, 10.0), egui::Align2::RIGHT_TOP, "result", egui::FontId::proportional(11.0), look::EMBER_TEXT);
                                }
                            }
                            // Pick and drag.
                            if let Some(pos) = resp.interact_pointer_pos() {
                                if resp.drag_started() || resp.clicked() {
                                    pane.dragging = pane.graph.nodes.iter().rposition(|n| node_rect(n).contains(pos));
                                    if let Some(k) = pane.dragging {
                                        pane.picked = k;
                                    }
                                }
                                if resp.dragged() {
                                    if let Some(k) = pane.dragging {
                                        let d = resp.drag_delta() / zoom;
                                        pane.graph.nodes[k].at[0] += d.x;
                                        pane.graph.nodes[k].at[1] += d.y;
                                    }
                                }
                            }
                            if resp.drag_stopped() {
                                pane.dragging = None;
                            }
                            ui.horizontal(|ui| {
                                egui::ComboBox::from_id_salt("add step").selected_text("Add a step after the picked one").show_ui(ui, |ui| {
                                    for s in new_steps() {
                                        if ui.selectable_label(false, s.name()).clicked() {
                                            pane.add_step(s);
                                            changed = true;
                                        }
                                    }
                                });
                                if ui.add_enabled(pane.picked != pane.graph.output, look::pill_button("Make it the result")).on_disabled_hover_text("It is the result").clicked() {
                                    pane.graph.output = pane.picked;
                                    changed = true;
                                }
                            });
                        });
                    });
                    // The picked step, and the pieces.
                    look::card().show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(520.0);
                            let k = pane.picked.min(pane.graph.nodes.len().saturating_sub(1));
                            let names: Vec<String> = pane.graph.nodes.iter().enumerate().map(|(i, n)| format!("{}. {}", i + 1, n.step.name())).collect();
                            if let Some(n) = pane.graph.nodes.get_mut(k) {
                                ui.label(look::heading(n.step.name(), 15.0));
                                changed |= step_settings(ui, &mut n.step);
                                for slot in 0..n.step.inputs() {
                                    if n.inputs.len() <= slot {
                                        n.inputs.push(0);
                                    }
                                    ui.horizontal(|ui| {
                                        ui.label(egui::RichText::new(if slot == 0 { "From" } else { "Sites from" }).color(look::DIM));
                                        egui::ComboBox::from_id_salt(("wire", slot)).selected_text(names.get(n.inputs[slot]).cloned().unwrap_or_default()).show_ui(ui, |ui| {
                                            for (i, nm) in names.iter().enumerate() {
                                                if i != k && ui.selectable_label(n.inputs[slot] == i, nm).clicked() {
                                                    n.inputs[slot] = i;
                                                    changed = true;
                                                }
                                            }
                                        });
                                    });
                                }
                            }
                            ui.separator();
                            ui.horizontal(|ui| {
                                ui.label(look::heading("Pieces", 15.0));
                                ui.add(egui::Slider::new(&mut pane.explode, 0.0..=1.5).text("Pulled apart"));
                            });
                            match &pane.result {
                                Some(Ok(c)) => {
                                    draw_pieces(ui, c, pane.explode, egui::vec2(510.0, 380.0));
                                    let anchored = c.parts.iter().filter(|p| p.anchored).count();
                                    let volume: f32 = c.parts.iter().map(|p| p.volume).sum();
                                    ui.label(egui::RichText::new(format!("{} pieces ({anchored} anchored), {} bonds, {volume:.2} m³", c.parts.len(), c.bonds.len())).color(look::SOFT));
                                }
                                Some(Err(e)) => {
                                    ui.colored_label(look::BAD, e);
                                }
                                None => {}
                            }
                        });
                    });
                });
            });
        }
        if changed {
            pane.run(&mesh);
        }
        if !close {
            self.fracture_pane = Some(pane);
        }
        if bake {
            let r = self.bake_destruction();
            if let Some(p) = self.fracture_pane.as_mut() {
                p.baked = Some(r);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_preview_is_one_plain_mesh_that_stays_in_its_box() {
        let c = hearth_fracture::Graph::standard(24, 1).run(&box_mesh(Vec3::new(2.0, 0.15, 1.5))).unwrap();
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| draw_pieces(ui, &c, 0.35, egui::vec2(510.0, 380.0)));
        out.textures_delta.clear();
        let (clip, mesh) = out
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Mesh(m) => Some((s.clip_rect, m.clone())),
                _ => None,
            })
            .max_by_key(|(_, m)| m.vertices.len())
            .expect("the pieces are drawn as a mesh");
        assert!(mesh.vertices.len() > 300, "{}", mesh.vertices.len());
        for v in &mesh.vertices {
            assert!(clip.expand(1.0).contains(v.pos), "a corner outside the preview: {:?} not in {clip:?}", v.pos);
        }
    }

    #[test]
    fn adding_a_step_wires_it_from_the_picked_one() {
        let mut p = FracturePane::new(None, None);
        p.picked = 5;
        p.add_step(Step::Anchor { below: -0.4 });
        assert_eq!(p.graph.nodes.last().unwrap().inputs, vec![5]);
        p.graph.output = p.picked;
        p.run(&box_mesh(Vec3::new(1.0, 0.2, 0.5)));
        let c = p.result.clone().unwrap().unwrap();
        assert!(c.parts.iter().any(|x| x.anchored));
    }
}
