//! Debug drawing: lines, boxes, spheres, arrows and text in the world for one frame (or for a while), and the
//! physics view that draws every collision shape. A world resource: `world.resource_mut::<DebugDraw>()`.

use glam::{Mat4, Vec3};
use hearth_physics::{Body, Shape, ShapeKind};
use hearth_render::Line;
use hearth_world::{GlobalTransform, Transform, World};

/// Words at a place in the world (a monster's state over its head, a value at a point).
#[derive(Clone, Debug, PartialEq)]
pub struct WorldText {
    pub at: Vec3,
    pub text: String,
    pub color: [f32; 4],
}

#[derive(Clone, Debug, Default)]
pub struct DebugDraw {
    /// Lines and how many more seconds they stay (0: this frame only).
    lines: Vec<(Line, f32)>,
    texts: Vec<(WorldText, f32)>,
    /// Draw every physics shape (green: fixed, blue: moved by the game, orange: moved by physics, grey: sensors).
    pub physics: bool,
}

impl DebugDraw {
    /// Words at a place, for this frame (`seconds` 0) or a while.
    pub fn text(&mut self, at: Vec3, text: &str, color: [f32; 4], seconds: f32) {
        self.texts.push((WorldText { at, text: text.to_string(), color }, seconds));
    }

    pub fn texts(&self) -> Vec<WorldText> {
        self.texts.iter().map(|(t, _)| t.clone()).collect()
    }

    pub fn line(&mut self, a: Vec3, b: Vec3, color: [f32; 4], on_top: bool, seconds: f32) {
        self.lines.push((Line { a, b, color, on_top }, seconds));
    }

    pub fn arrow(&mut self, from: Vec3, to: Vec3, color: [f32; 4]) {
        self.line(from, to, color, true, 0.0);
        let d = (to - from).normalize_or(Vec3::X);
        let side = d.cross(Vec3::Z).normalize_or(Vec3::X) * 0.12 * (to - from).length().min(2.0);
        let back = to - d * 0.25 * (to - from).length().min(2.0);
        self.line(to, back + side, color, true, 0.0);
        self.line(to, back - side, color, true, 0.0);
    }

    /// A box (`half` its half sizes) placed by `m`.
    pub fn cube(&mut self, m: Mat4, half: Vec3, color: [f32; 4], on_top: bool) {
        let c = |i: u32| m.transform_point3(Vec3::new(if i & 1 == 0 { -half.x } else { half.x }, if i & 2 == 0 { -half.y } else { half.y }, if i & 4 == 0 { -half.z } else { half.z }));
        for (a, b) in [(0, 1), (2, 3), (4, 5), (6, 7), (0, 2), (1, 3), (4, 6), (5, 7), (0, 4), (1, 5), (2, 6), (3, 7)] {
            self.line(c(a), c(b), color, on_top, 0.0);
        }
    }

    /// A sphere as three rings.
    pub fn sphere(&mut self, m: Mat4, radius: f32, color: [f32; 4], on_top: bool) {
        let n = 24;
        for axis in 0..3 {
            for k in 0..n {
                let ring = |t: f32| {
                    let (s, c) = (t.sin() * radius, t.cos() * radius);
                    m.transform_point3(match axis {
                        0 => Vec3::new(c, s, 0.0),
                        1 => Vec3::new(c, 0.0, s),
                        _ => Vec3::new(0.0, c, s),
                    })
                };
                let (a, b) = (k as f32 / n as f32 * std::f32::consts::TAU, (k + 1) as f32 / n as f32 * std::f32::consts::TAU);
                self.line(ring(a), ring(b), color, on_top, 0.0);
            }
        }
    }

    /// An upright capsule: two rings and four sides.
    pub fn capsule(&mut self, m: Mat4, half_height: f32, radius: f32, color: [f32; 4], on_top: bool) {
        let n = 20;
        for z in [-half_height, half_height] {
            for k in 0..n {
                let p = |t: f32| m.transform_point3(Vec3::new(t.cos() * radius, t.sin() * radius, z));
                let (a, b) = (k as f32 / n as f32 * std::f32::consts::TAU, (k + 1) as f32 / n as f32 * std::f32::consts::TAU);
                self.line(p(a), p(b), color, on_top, 0.0);
            }
        }
        for (x, y) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
            let top = Vec3::new(x * radius, y * radius, half_height);
            self.line(m.transform_point3(top), m.transform_point3(top - Vec3::Z * half_height * 2.0), color, on_top, 0.0);
            self.line(m.transform_point3(top), m.transform_point3(Vec3::Z * (half_height + radius)), color, on_top, 0.0);
            self.line(m.transform_point3(top - Vec3::Z * half_height * 2.0), m.transform_point3(-Vec3::Z * (half_height + radius)), color, on_top, 0.0);
        }
    }

    /// This frame's lines (for the renderer); lines whose time is up are dropped after.
    pub fn lines(&self) -> Vec<Line> {
        self.lines.iter().map(|(l, _)| *l).collect()
    }

    /// Ages the lines by `dt` (Game::tick does it).
    pub fn age(&mut self, dt: f32) {
        self.lines.retain_mut(|(_, left)| {
            *left -= dt;
            *left > 0.0
        });
        self.texts.retain_mut(|(_, left)| {
            *left -= dt;
            *left > 0.0
        });
    }

    /// The physics view: every shape, as physics sees it.
    pub fn draw_physics(&mut self, w: &World) {
        for (e, shape) in w.query::<Shape>() {
            let Some(body) = w.get::<Body>(e) else { continue };
            let m = w.get::<GlobalTransform>(e).map(|g| g.0).or_else(|| w.get::<Transform>(e).map(|t| t.matrix())).unwrap_or(Mat4::IDENTITY);
            let color = if shape.sensor {
                [0.7, 0.7, 0.7, 0.8]
            } else {
                match body {
                    Body::Fixed => [0.2, 1.0, 0.3, 0.9],
                    Body::Moved => [0.3, 0.6, 1.0, 0.9],
                    Body::Dynamic => [1.0, 0.6, 0.15, 0.9],
                }
            };
            match &shape.kind {
                ShapeKind::Box { half } => self.cube(m, *half, color, true),
                ShapeKind::Ball { radius } => self.sphere(m, *radius, color, true),
                ShapeKind::Capsule { half_height, radius } => self.capsule(m, *half_height, *radius, color, true),
                // Near enough to see: a capsule's outline.
                ShapeKind::Cylinder { half_height, radius } | ShapeKind::Cone { half_height, radius } => self.capsule(m, *half_height, *radius, color, true),
                ShapeKind::Mesh { vertices, triangles } => {
                    for t in triangles.iter().take(20_000) {
                        let p = |i: u32| m.transform_point3(vertices.get(i as usize).copied().unwrap_or_default());
                        self.line(p(t[0]), p(t[1]), color, true, 0.0);
                        self.line(p(t[1]), p(t[2]), color, true, 0.0);
                        self.line(p(t[2]), p(t[0]), color, true, 0.0);
                    }
                }
                // Each broken piece as the box round it.
                ShapeKind::Hulls { hulls } => {
                    for h in hulls.iter().take(256) {
                        let lo = h.iter().copied().fold(Vec3::splat(f32::MAX), Vec3::min);
                        let hi = h.iter().copied().fold(Vec3::splat(f32::MIN), Vec3::max);
                        if lo.x <= hi.x {
                            self.cube(m * Mat4::from_translation((lo + hi) * 0.5), (hi - lo) * 0.5, color, true);
                        }
                    }
                }
                ShapeKind::Heights { columns, rows, heights, size } => {
                    let (c, r) = (*columns as usize, *rows as usize);
                    if c < 2 || r < 2 || heights.len() != c * r {
                        continue;
                    }
                    // Every few points on big grids, so the view stays light.
                    let every = (c.max(r) / 64).max(1);
                    let p = |i: usize, j: usize| m.transform_point3(Vec3::new(-size.x * 0.5 + j as f32 * size.x / (c - 1) as f32, -size.y * 0.5 + i as f32 * size.y / (r - 1) as f32, heights[i * c + j]));
                    for i in (0..r).step_by(every) {
                        for j in (0..c).step_by(every) {
                            if j + every < c {
                                self.line(p(i, j), p(i, j + every), color, true, 0.0);
                            }
                            if i + every < r {
                                self.line(p(i, j), p(i + every, j), color, true, 0.0);
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Where a point in the world shows on screen (0 to 1 across and down), or None behind the camera or off screen.
pub fn on_screen(camera: &hearth_render::Camera, aspect: f32, p: Vec3) -> Option<(f32, f32)> {
    let clip = camera.view_proj(aspect) * p.extend(1.0);
    if clip.w <= 0.0 {
        return None;
    }
    let (x, y) = (clip.x / clip.w, clip.y / clip.w);
    if !(-1.0..=1.0).contains(&x) || !(-1.0..=1.0).contains(&y) {
        return None;
    }
    Some((x * 0.5 + 0.5, 0.5 - y * 0.5))
}

/// Draws the debug text over the game (an interface layer Game::new adds).
/// One line for each thing in the world (its name, or its number), with the names of its saved components.
pub fn world_lines(w: &World) -> Vec<(hearth_world::Entity, String)> {
    let reg = crate::levels::registry();
    let mut out: Vec<(hearth_world::Entity, String)> = w
        .entities()
        .into_iter()
        .map(|e| {
            let name = w.get::<hearth_world::Name>(e).map(|n| n.0.clone()).unwrap_or_else(|| format!("#{}", e.index));
            let comps: Vec<String> = reg.save_one(w, e).keys().filter(|k| *k != "Name").cloned().collect();
            (e, if comps.is_empty() { name } else { format!("{name}: {}", comps.join(", ")) })
        })
        .collect();
    out.sort_by(|a, b| a.1.cmp(&b.1));
    out
}

/// The in-game world view (console `world_view 1`): every thing in the world, and the picked one's settings, while
/// playing (ImGui's entity outliner and inspector).
pub fn world_layer(ui: &mut egui::Ui, w: &mut World) {
    if !w.resource::<crate::console::Console>().is_some_and(|c| c.switch("world_view")) {
        return;
    }
    let lines = world_lines(w);
    let id = egui::Id::unique("world view pick");
    let mut picked: Option<u32> = ui.data_mut(|d| d.get_temp(id));
    egui::Window::new("World").default_pos([16.0, 80.0]).default_size([360.0, 420.0]).show(ui.ctx(), |ui| {
        ui.label(format!("{} things", lines.len()));
        egui::ScrollArea::vertical().id_salt("world things").max_height(220.0).show(ui, |ui| {
            for (e, line) in lines.iter().take(500) {
                if ui.selectable_label(picked == Some(e.index), line).clicked() {
                    picked = Some(e.index);
                }
            }
        });
        if let Some(e) = picked.and_then(|i| lines.iter().map(|(e, _)| *e).find(|e| e.index == i)) {
            ui.separator();
            let comps = crate::levels::registry().save_one(w, e);
            egui::ScrollArea::vertical().id_salt("world settings").show(ui, |ui| {
                for (name, value) in comps {
                    ui.label(egui::RichText::new(name).strong());
                    ui.label(egui::RichText::new(serde_json::to_string_pretty(&value).unwrap_or_default()).monospace().size(11.0));
                }
            });
        }
    });
    ui.data_mut(|d| d.insert_temp(id, picked));
}

pub fn text_layer(ui: &mut egui::Ui, w: &mut World) {
    let Some(d) = w.resource::<DebugDraw>() else { return };
    if d.texts.is_empty() {
        return;
    }
    let Some(cam) = crate::cameras::final_camera(w) else { return };
    let screen = ui.ctx().content_rect();
    let aspect = screen.width() / screen.height().max(1.0);
    let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("debug text")));
    for (t, _) in &d.texts {
        let Some((x, y)) = on_screen(&cam, aspect, t.at) else { continue };
        let c = t.color.map(|v| (v.clamp(0.0, 1.0) * 255.0) as u8);
        let at = egui::pos2(screen.left() + x * screen.width(), screen.top() + y * screen.height());
        painter.text(at + egui::vec2(1.0, 1.0), egui::Align2::CENTER_BOTTOM, &t.text, egui::FontId::monospace(13.0), egui::Color32::from_black_alpha(200));
        painter.text(at, egui::Align2::CENTER_BOTTOM, &t.text, egui::FontId::monospace(13.0), egui::Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]));
    }
}
