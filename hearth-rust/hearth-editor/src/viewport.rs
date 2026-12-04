//! The viewport, as approved (Viewport: "toolbar, gizmos and camera"): the tool box top left (choose, move, turn,
//! size, paint; Q W E R), the bar top middle (World or Local, Snap 0.5 m and 15°, Perspective or a top, front or side
//! view, Lit or Wireframe), the axis gizmo top right with the camera's speed, what's being dragged and by how much
//! beside the handle, the status bar bottom left (the chosen thing, where it is, frames a second), Focus F and Play
//! here bottom right, the ground grid and the lights' icons, and Split 2 and Split 4 (a top view beside it, or top,
//! front and side views too). The Viewport options window has the shortcuts and the gizmo's settings.

use glam::{Mat4, Quat, Vec3};
use hearth_render::{Camera, Line, Renderer};
use hearth_world::{Entity, GlobalTransform, Name, Transform};

use crate::{look, Editor, Tool};

/// Which way a view looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewKind {
    Perspective,
    Top,
    Front,
    Side,
}

impl ViewKind {
    pub const ALL: [ViewKind; 4] = [ViewKind::Perspective, ViewKind::Top, ViewKind::Front, ViewKind::Side];

    pub fn name(self) -> &'static str {
        match self {
            ViewKind::Perspective => "Perspective",
            ViewKind::Top => "Top",
            ViewKind::Front => "Front",
            ViewKind::Side => "Side",
        }
    }

    /// (yaw, pitch) in degrees for the editor's camera (Z up; yaw 0 looks along +Y).
    pub fn angles(self) -> Option<(f32, f32)> {
        match self {
            ViewKind::Perspective => None,
            ViewKind::Top => Some((0.0, -89.0)),
            ViewKind::Front => Some((0.0, 0.0)),
            ViewKind::Side => Some((90.0, 0.0)),
        }
    }
}

/// One of the extra views when the view is split.
pub struct SplitView {
    pub kind: ViewKind,
    /// How far it looks from (scroll to change), and the point it looks at (right-drag to move).
    pub distance: f32,
    pub centre: Vec3,
    /// Its picture: the texture, its id in the interface and its size.
    pub texture: Option<(wgpu::Texture, egui::TextureId, [u32; 2])>,
}

impl SplitView {
    pub fn new(kind: ViewKind, centre: Vec3) -> SplitView {
        SplitView { kind, distance: 40.0, centre, texture: None }
    }

    /// Its camera: far off with a narrow lens, so it looks almost flat (as a top, front or side view does).
    pub fn camera(&self) -> Camera {
        let (dir, up) = view_axes(self.kind);
        let fov = if self.kind == ViewKind::Perspective { 50.0 } else { 20.0 };
        Camera { eye: self.centre - dir * self.distance, target: self.centre, up, fov, near: 0.1, far: self.distance * 4.0 + 500.0 }
    }
}

/// (the way a view looks, its up).
pub fn view_axes(kind: ViewKind) -> (Vec3, Vec3) {
    match kind {
        ViewKind::Top => (-Vec3::Z, Vec3::Y),
        ViewKind::Front => (Vec3::Y, Vec3::Z),
        ViewKind::Side => (-Vec3::X, Vec3::Z),
        ViewKind::Perspective => (Vec3::new(-0.6, 0.6, -0.5).normalize(), Vec3::Z),
    }
}

/// The kinds the extra views show: Split 2 a top view; Split 4 top, front and side.
pub fn split_kinds(split: usize) -> &'static [ViewKind] {
    match split {
        2 => &[ViewKind::Top],
        4 => &[ViewKind::Top, ViewKind::Front, ViewKind::Side],
        _ => &[],
    }
}

/// Where each view goes: the main one first (left, or top left), then the others.
pub fn split_rects(full: egui::Rect, split: usize, gap: f32) -> Vec<egui::Rect> {
    let half_w = ((full.width() - gap) / 2.0).max(8.0);
    let half_h = ((full.height() - gap) / 2.0).max(8.0);
    match split {
        2 => vec![egui::Rect::from_min_size(full.min, egui::vec2(half_w, full.height())), egui::Rect::from_min_size(full.min + egui::vec2(half_w + gap, 0.0), egui::vec2(half_w, full.height()))],
        4 => {
            let at = |x: f32, y: f32| egui::Rect::from_min_size(full.min + egui::vec2(x * (half_w + gap), y * (half_h + gap)), egui::vec2(half_w, half_h));
            vec![at(0.0, 0.0), at(1.0, 0.0), at(0.0, 1.0), at(1.0, 1.0)]
        }
        _ => vec![full],
    }
}

/// `v` to the nearest step (no step: as it is).
pub fn snapped(v: f32, step: f32) -> f32 {
    if step > 0.0 {
        (v / step).round() * step
    } else {
        v
    }
}

/// A handle being dragged: which one, the thing before, and how far (metres moved, degrees turned, or how much
/// bigger: 0.2 is 20 % bigger) before snapping.
#[derive(Clone, Copy, Debug)]
pub struct HandleDrag {
    pub axis: usize,
    pub start: Transform,
    pub amount: f32,
}

/// The amount used: snapped when snap is on (sizes snap to tenths).
pub fn drag_amount(tool: Tool, amount: f32, snap: bool, snap_move: f32, snap_turn: f32) -> f32 {
    if !snap {
        return amount;
    }
    match tool {
        Tool::Move => snapped(amount, snap_move),
        Tool::Turn => snapped(amount, snap_turn),
        Tool::Size => snapped(amount, 0.1),
        Tool::Select => amount,
    }
}

/// What's shown beside the handle while dragging: "x +2.50 m", "z +15°", "y ×1.20".
pub fn readout(tool: Tool, axis: usize, amount: f32) -> String {
    let a = ["x", "y", "z"][axis.min(2)];
    let sign = |v: f32| if v < 0.0 { "−" } else { "+" };
    match tool {
        Tool::Turn => format!("{a} {}{:.0}°", sign(amount), amount.abs()),
        Tool::Size => format!("{a} ×{:.2}", 1.0 + amount),
        _ => format!("{a} {}{:.2} m", sign(amount), amount.abs()),
    }
}

/// Just above the ground, so a floor at 0 doesn't hide the grid.
pub const GRID_Z: f32 = 0.01;

/// The ground grid: a line every metre for `half` metres around `around` (every tenth brighter).
pub fn grid_lines(around: Vec3, half: i32) -> Vec<Line> {
    let (cx, cy) = (around.x.round() as i32, around.y.round() as i32);
    let mut out = Vec::new();
    let colour = |k: i32| if k % 10 == 0 { [0.55, 0.5, 0.45, 0.55] } else { [0.4, 0.37, 0.33, 0.28] };
    let (lo_x, hi_x, lo_y, hi_y) = ((cx - half) as f32, (cx + half) as f32, (cy - half) as f32, (cy + half) as f32);
    for x in cx - half..=cx + half {
        out.push(Line { a: Vec3::new(x as f32, lo_y, GRID_Z), b: Vec3::new(x as f32, hi_y, GRID_Z), color: colour(x), on_top: false });
    }
    for y in cy - half..=cy + half {
        out.push(Line { a: Vec3::new(lo_x, y as f32, GRID_Z), b: Vec3::new(hi_x, y as f32, GRID_Z), color: colour(y), on_top: false });
    }
    out
}

/// Where a point lands in a view (None behind the camera).
fn on_screen(vp: Mat4, rect: egui::Rect, p: Vec3) -> Option<egui::Pos2> {
    let c = vp * p.extend(1.0);
    (c.w > 0.05).then(|| egui::pos2(rect.min.x + (c.x / c.w * 0.5 + 0.5) * rect.width(), rect.min.y + (0.5 - c.y / c.w * 0.5) * rect.height()))
}

const BAR: egui::Color32 = egui::Color32::from_rgba_premultiplied(0x15, 0x13, 0x11, 235);

/// A pill on the view (drawn, not laid out): its response.
fn pill(ui: &egui::Ui, at: egui::Pos2, text: &str, on: bool, enabled: bool, id: egui::Id) -> egui::Response {
    let g = ui.painter().layout_no_wrap(text.to_string(), egui::FontId::proportional(12.5), look::TEXT);
    let r = egui::Rect::from_min_size(at, egui::vec2(g.size().x + 24.0, 26.0));
    let resp = ui.interact(r, id, if enabled { egui::Sense::click() } else { egui::Sense::hover() });
    let fill = if on { look::PICKED } else if resp.hovered() && enabled { look::RAISED } else { egui::Color32::TRANSPARENT };
    ui.painter().rect_filled(r, egui::CornerRadius::same(13), fill);
    ui.painter().rect_stroke(r, egui::CornerRadius::same(13), egui::Stroke::new(1.0, if on { egui::Color32::from_rgb(0x5A, 0x34, 0x22) } else { look::LINE }), egui::StrokeKind::Inside);
    let colour = if !enabled { look::FAINT } else if on { look::EMBER_TEXT } else { look::SOFT };
    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(12.5), colour);
    resp
}

fn pill_width(ui: &egui::Ui, text: &str) -> f32 {
    ui.painter().layout_no_wrap(text.to_string(), egui::FontId::proportional(12.5), look::TEXT).size().x + 24.0
}

impl Editor {
    /// Where to look when focusing: the chosen thing, or a point in front of the camera.
    pub fn focus_point(&self) -> Vec3 {
        self.selected.and_then(|e| self.game.world.get::<GlobalTransform>(e)).map(|g| g.0.transform_point3(Vec3::ZERO)).unwrap_or_else(|| self.camera.eye + self.camera.rotation() * Vec3::Y * 10.0)
    }

    /// Focus selection (F): the camera turns to the chosen thing and comes close enough to see all of it.
    pub fn focus_selection(&mut self, renderer: &Renderer) {
        let Some(e) = self.selected else { return };
        let at = self.focus_point();
        let size = self.size_of(e, renderer).max(0.5);
        let back = self.camera.rotation() * Vec3::Y;
        self.camera.eye = at - back * (size * 2.2 + 1.0);
    }

    /// About how big a thing is across (its own model's box, or its children's), in metres.
    pub(crate) fn size_of(&self, e: Entity, renderer: &Renderer) -> f32 {
        let mut todo = vec![e];
        let mut biggest: f32 = 0.0;
        let mut n = 0;
        while let Some(x) = todo.pop() {
            n += 1;
            if n > 5000 {
                break;
            }
            if let (Some(m), Some(g)) = (self.game.world.get::<hearth_game::Model>(x), self.game.world.get::<GlobalTransform>(x)) {
                if let Some((lo, hi)) = renderer.mesh_bounds(m.mesh) {
                    let (s, _, _) = g.0.to_scale_rotation_translation();
                    biggest = biggest.max(((hi - lo) * s.abs()).length());
                }
            }
            if let Some(c) = self.game.world.get::<hearth_world::Children>(x) {
                todo.extend(c.0.iter().copied());
            }
        }
        biggest
    }

    /// Looks the main view's camera along a kind of view, at the focus point (Perspective puts the usual
    /// three-quarter look back).
    pub fn look_as(&mut self, kind: ViewKind) {
        let at = self.focus_point();
        let dist = (self.camera.eye - at).length().clamp(4.0, 200.0);
        let (yaw, pitch) = kind.angles().unwrap_or((self.camera.yaw, -22.0));
        self.camera.yaw = yaw;
        self.camera.pitch = pitch;
        self.camera.eye = at - self.camera.rotation() * Vec3::Y * dist;
        self.view_kind = kind;
    }

    /// Play here (Play from camera): plays with the player standing where the camera is, looking its way.
    pub fn play_here(&mut self) {
        if self.is_playing() {
            return;
        }
        let (eye, yaw, pitch) = (self.camera.eye, self.camera.yaw, self.camera.pitch);
        self.play();
        let player = self.game.world.query::<hearth_game::FirstPerson>().next().map(|(e, fp)| (e, fp.eye));
        match player {
            Some((e, eye_up)) => {
                if let Some(t) = self.game.world.get_mut::<Transform>(e) {
                    t.translation = eye - Vec3::Z * eye_up;
                }
                if let Some(fp) = self.game.world.get_mut::<hearth_game::FirstPerson>(e) {
                    fp.yaw = yaw;
                    fp.pitch = pitch;
                }
                self.game.world.update_transforms();
            }
            None => self.note("this level has no player (First person), so Play here plays from the camera as it is"),
        }
    }

    /// Splits the view (1, 2 or 4), keeping the extra views' own settings where they stay.
    pub fn set_split(&mut self, split: usize) {
        let kinds = split_kinds(split);
        let centre = self.focus_point();
        self.splits.truncate(kinds.len());
        for (k, kind) in kinds.iter().enumerate() {
            match self.splits.get_mut(k) {
                Some(s) => s.kind = *kind,
                None => self.splits.push(SplitView::new(*kind, centre)),
            }
        }
        self.split = if kinds.is_empty() { 1 } else { split };
    }

    /// The extra views' pictures (before the main view is drawn, so the renderer's picture ends up the main one's).
    pub fn draw_splits(&mut self, renderer: &mut Renderer) {
        if self.splits.is_empty() {
            return;
        }
        let main = self.scene.camera;
        let views: Vec<(Camera, wgpu::Texture)> = self.splits.iter().filter_map(|s| s.texture.as_ref().map(|t| (s.camera(), t.0.clone()))).collect();
        for (camera, target) in views {
            self.scene.camera = camera;
            if let Err(e) = renderer.draw_offscreen(&self.scene) {
                self.note(e);
                break;
            }
            renderer.copy_picture_to(&target);
        }
        self.scene.camera = main;
    }

    /// Makes the extra views' textures the renderer's size (called with the main view's texture).
    pub fn sync_split_textures(&mut self, egui_renderer: &mut egui_wgpu::Renderer, renderer: &Renderer) {
        let size = [renderer.width, renderer.height];
        for s in &mut self.splits {
            match &s.texture {
                Some((_, _, now)) if *now == size => {}
                Some((_, id, _)) => {
                    let id = *id;
                    let t = renderer.picture_copy_target(size[0], size[1]);
                    egui_renderer.update_egui_texture_from_wgpu_texture(renderer.device(), &t.create_view(&wgpu::TextureViewDescriptor::default()), wgpu::FilterMode::Linear, id);
                    s.texture = Some((t, id, size));
                }
                None => {
                    let t = renderer.picture_copy_target(size[0], size[1]);
                    let id = egui_renderer.register_native_texture(renderer.device(), &t.create_view(&wgpu::TextureViewDescriptor::default()), wgpu::FilterMode::Linear);
                    s.texture = Some((t, id, size));
                }
            }
        }
    }

    /// The extra views: their pictures, which way each looks (a menu), scroll to come closer, right-drag to move,
    /// click to choose.
    pub fn split_views(&mut self, ui: &mut egui::Ui, rects: &[egui::Rect], renderer: &Renderer) {
        for (k, rect) in rects.iter().enumerate() {
            let Some(s) = self.splits.get(k) else { break };
            let resp = match &s.texture {
                Some((_, id, _)) => ui.put(*rect, egui::Image::new(egui::load::SizedTexture::new(*id, rect.size())).sense(egui::Sense::click_and_drag())),
                None => ui.put(*rect, egui::Label::new("Starting the view…")),
            };
            let cam = s.camera();
            let aspect = rect.width() / rect.height().max(1.0);
            if resp.hovered() {
                let scroll = ui.input(|i| i.smooth_scroll_delta.y);
                if scroll != 0.0 {
                    self.splits[k].distance = (self.splits[k].distance * (1.0 - scroll * 0.002)).clamp(2.0, 2000.0);
                }
            }
            if resp.dragged_by(egui::PointerButton::Secondary) || resp.dragged_by(egui::PointerButton::Middle) {
                let d = resp.drag_delta();
                let (dir, up) = view_axes(self.splits[k].kind);
                let right = dir.cross(up).normalize_or_zero();
                let per_point = 2.0 * self.splits[k].distance * (cam.fov.to_radians() / 2.0).tan() / rect.height().max(1.0);
                self.splits[k].centre += (-right * d.x + up * d.y) * per_point;
            }
            if resp.clicked_by(egui::PointerButton::Primary) {
                if let Some(p) = resp.interact_pointer_pos() {
                    let at = (p - rect.min) / rect.size();
                    self.selected = self.pick_with(&cam, aspect, renderer, glam::Vec2::new(at.x, at.y));
                }
            }
            // Which way it looks, top left of it.
            let s = &self.splits[k];
            let name = s.kind.name();
            let back = egui::Rect::from_min_size(rect.min + egui::vec2(10.0, 10.0), egui::vec2(pill_width(ui, name), 26.0));
            ui.painter().rect_filled(back, egui::CornerRadius::same(13), BAR);
            let chip = pill(ui, rect.min + egui::vec2(10.0, 10.0), name, false, true, ui.scope_id().with(("split kind", k))).on_hover_text("Look from the top, front or side");
            let mut pick = None;
            egui::Popup::menu(&chip).show(|ui| {
                for kind in ViewKind::ALL {
                    if ui.selectable_label(s.kind == kind, kind.name()).clicked() {
                        pick = Some(kind);
                    }
                }
            });
            if let Some(kind) = pick {
                self.splits[k].kind = kind;
            }
            // The chosen thing's box.
            if let Some(e) = self.selected {
                if let Some(g) = self.game.world.get::<GlobalTransform>(e) {
                    if let Some(p) = on_screen(cam.view_proj(aspect), *rect, g.0.transform_point3(Vec3::ZERO)) {
                        ui.painter().with_clip_rect(*rect).circle_stroke(p, 7.0, egui::Stroke::new(2.0, look::EMBER));
                    }
                }
            }
        }
    }

    /// The view's controls drawn over it (the approved Viewport).
    pub fn view_overlay(&mut self, ui: &mut egui::Ui, rect: egui::Rect, renderer: &mut Renderer) {
        self.can_wireframe = renderer.can_wireframe();
        self.tool_box(ui, rect);
        self.top_bar(ui, rect);
        self.axis_gizmo(ui, rect);
        self.light_icons(ui, rect, renderer);
        self.bottom_right(ui, rect, renderer);
        if let Some(d) = self.drag {
            if let Some(pts) = self.handle_points {
                let amount = drag_amount(self.tool, d.amount, self.snap_now(ui), self.settings.values.snap_move, self.settings.values.snap_turn);
                let text = readout(self.tool, d.axis, amount);
                let g = ui.painter().layout_no_wrap(text, egui::FontId::monospace(11.5), look::ON_EMBER);
                let at = pts[d.axis + 1] + egui::vec2(14.0, -12.0);
                let r = egui::Rect::from_min_size(at, g.size() + egui::vec2(16.0, 8.0));
                ui.painter().rect_filled(r, egui::CornerRadius::same(6), look::EMBER);
                ui.painter().galley(r.min + egui::vec2(8.0, 4.0), g, look::ON_EMBER);
            }
        }
    }

    /// Snap on now: the setting, flipped while Ctrl is held.
    pub fn snap_now(&self, ui: &egui::Ui) -> bool {
        self.settings.values.snap != ui.input(|i| i.modifiers.command)
    }

    fn tool_box(&mut self, ui: &mut egui::Ui, rect: egui::Rect) {
        let terrain = self.selected.is_some_and(|e| self.game.world.has::<hearth_game::Terrain>(e));
        let box_rect = egui::Rect::from_min_size(rect.min + egui::vec2(14.0, 14.0), egui::vec2(194.0, 42.0));
        ui.painter().rect_filled(box_rect, egui::CornerRadius::same(10), BAR);
        ui.painter().rect_stroke(box_rect, egui::CornerRadius::same(10), egui::Stroke::new(1.0, look::LINE), egui::StrokeKind::Inside);
        let tools: [(Option<Tool>, look::Icon, &str); 5] = [
            (Some(Tool::Select), look::Icon::Pointer, "Choose (Q): click things, no handles"),
            (Some(Tool::Move), look::Icon::Move, "Move (W or 1)"),
            (Some(Tool::Turn), look::Icon::Turn, "Turn (E or 2)"),
            (Some(Tool::Size), look::Icon::Size, "Size (R or 3)"),
            (None, look::Icon::Brush, "Paint the chosen terrain"),
        ];
        for (k, (tool, icon, tip)) in tools.into_iter().enumerate() {
            let c = egui::pos2(box_rect.left() + 21.0 + k as f32 * 38.0, box_rect.center().y);
            let r = egui::Rect::from_center_size(c, egui::vec2(32.0, 32.0));
            let enabled = tool.is_some() || terrain;
            let resp = ui.interact(r, ui.scope_id().with(("view tool box", k)), if enabled { egui::Sense::click() } else { egui::Sense::hover() });
            let on = match tool {
                Some(t) => self.tool == t && self.brush.is_none(),
                None => self.brush.is_some(),
            };
            if on {
                ui.painter().rect_filled(r, egui::CornerRadius::same(8), look::EMBER);
            } else if resp.hovered() && enabled {
                ui.painter().rect_filled(r, egui::CornerRadius::same(8), look::RAISED);
            }
            look::icon(ui.painter(), c, 15.0, icon, if on { look::ON_EMBER } else if enabled { look::TEXT } else { look::FAINT });
            let resp = if enabled { resp.on_hover_text(tip) } else { resp.on_hover_text("Paint: choose a terrain first (it paints the chosen terrain)") };
            if resp.clicked() {
                match tool {
                    Some(t) => {
                        self.tool = t;
                        self.brush = None;
                    }
                    None => self.brush = if self.brush.is_some() { None } else { Some(crate::TerrainBrush::default()) },
                }
            }
        }
    }

    fn top_bar(&mut self, ui: &mut egui::Ui, rect: egui::Rect) {
        let v = self.settings.values.clone();
        let snap_text = format!("Snap {} m", trim(v.snap_move));
        let turn_text = format!("{}°", trim(v.snap_turn));
        let groups: [&[&str]; 4] = [&["World", "Local"], &[snap_text.as_str(), turn_text.as_str()], &[self.view_kind.name()], &["Lit", "Wireframe"]];
        let gap = 6.0;
        let sep = 12.0;
        let widths: Vec<Vec<f32>> = groups.iter().map(|g| g.iter().map(|t| pill_width(ui, t)).collect()).collect();
        let total: f32 = widths.iter().map(|g| g.iter().sum::<f32>() + gap * (g.len() as f32 - 1.0)).sum::<f32>() + sep * 3.0 + 16.0;
        // In the middle at the top; under the tool box when the view is too narrow for it there (split views).
        let bar = if rect.width() >= total + 2.0 * 236.0 {
            egui::Rect::from_center_size(egui::pos2(rect.center().x, rect.top() + 32.0), egui::vec2(total, 38.0))
        } else {
            egui::Rect::from_min_size(egui::pos2(rect.left() + 14.0, rect.top() + 64.0), egui::vec2(total, 38.0))
        };
        ui.painter().rect_filled(bar, egui::CornerRadius::same(19), BAR);
        ui.painter().rect_stroke(bar, egui::CornerRadius::same(19), egui::Stroke::new(1.0, look::LINE), egui::StrokeKind::Inside);
        let mut x = bar.left() + 8.0;
        let y = bar.top() + 6.0;
        let id = |k: &str| ui.scope_id().with(("view bar", k.to_string()));
        let put = |ui: &egui::Ui, x: &mut f32, text: &str, on: bool, enabled: bool| {
            let r = pill(ui, egui::pos2(*x, y), text, on, enabled, id(text));
            *x += r.rect.width() + gap;
            r
        };
        // World / Local.
        let local = v.local_axes;
        if put(ui, &mut x, "World", !local, true).on_hover_text("Handles along the world's directions (X)").clicked() {
            self.settings.values.local_axes = false;
        }
        if put(ui, &mut x, "Local", local, true).on_hover_text("Handles along the thing's own sides (X)").clicked() {
            self.settings.values.local_axes = true;
        }
        x += sep - gap;
        separator(ui, x - sep / 2.0, bar);
        // Snap: click for on or off, the menu for how far.
        let s = put(ui, &mut x, &snap_text, v.snap, true).on_hover_text("Snap on or off (Ctrl while dragging flips it). Right-click: how far");
        if s.clicked() {
            self.settings.values.snap = !v.snap;
        }
        s.context_menu(|ui| {
            for step in [0.1, 0.25, 0.5, 1.0, 2.0, 5.0] {
                if ui.selectable_label(v.snap_move == step, format!("{} m", trim(step))).clicked() {
                    self.settings.values.snap_move = step;
                }
            }
        });
        let t = put(ui, &mut x, &turn_text, v.snap, true).on_hover_text("Turning snaps to this (click for the next). Right-click: pick one");
        if t.clicked() {
            let steps = [5.0, 15.0, 45.0, 90.0];
            let next = steps.iter().position(|s| *s == v.snap_turn).map(|k| steps[(k + 1) % steps.len()]).unwrap_or(15.0);
            self.settings.values.snap_turn = next;
        }
        t.context_menu(|ui| {
            for step in [1.0, 5.0, 10.0, 15.0, 30.0, 45.0, 90.0] {
                if ui.selectable_label(v.snap_turn == step, format!("{}°", trim(step))).clicked() {
                    self.settings.values.snap_turn = step;
                }
            }
        });
        x += sep - gap;
        separator(ui, x - sep / 2.0, bar);
        // Perspective, top, front or side.
        let kind = put(ui, &mut x, self.view_kind.name(), false, true).on_hover_text("Look from the top, front or side (or the usual perspective)");
        let mut look_as = None;
        egui::Popup::menu(&kind).show(|ui| {
            for k in ViewKind::ALL {
                if ui.selectable_label(self.view_kind == k, k.name()).clicked() {
                    look_as = Some(k);
                }
            }
        });
        if let Some(k) = look_as {
            self.look_as(k);
        }
        x += sep - gap;
        separator(ui, x - sep / 2.0, bar);
        if put(ui, &mut x, "Lit", !self.wireframe, true).on_hover_text("Lit: as the game draws it").clicked() {
            self.wireframe = false;
        }
        let can = self.can_wireframe;
        let w = put(ui, &mut x, "Wireframe", self.wireframe && can, can);
        let w = if can { w.on_hover_text("Only the edges of everything") } else { w.on_hover_text("Wireframe: this graphics card (or its driver) can't draw lines, so it can't be shown here") };
        if w.clicked() {
            self.wireframe = !self.wireframe;
        }
        if self.settings.values != v {
            self.save_view_settings();
        }
    }

    fn axis_gizmo(&mut self, ui: &mut egui::Ui, rect: egui::Rect) {
        let r = egui::Rect::from_min_size(egui::pos2(rect.right() - 104.0, rect.top() + 14.0), egui::vec2(90.0, 94.0));
        ui.painter().rect_filled(r, egui::CornerRadius::same(10), BAR);
        ui.painter().rect_stroke(r, egui::CornerRadius::same(10), egui::Stroke::new(1.0, look::LINE), egui::StrokeKind::Inside);
        let c = egui::pos2(r.center().x, r.top() + 36.0);
        ui.painter().circle_filled(c, 26.0, egui::Color32::from_rgb(0x22, 0x1F, 0x1C));
        let inv = self.camera.rotation().inverse();
        let axes = [(Vec3::X, "X", egui::Color32::from_rgb(235, 80, 70), ViewKind::Side), (Vec3::Y, "Y", egui::Color32::from_rgb(110, 210, 90), ViewKind::Front), (Vec3::Z, "Z", egui::Color32::from_rgb(80, 140, 245), ViewKind::Top)];
        // Back ones first.
        let mut order: Vec<usize> = (0..3).collect();
        order.sort_by(|a, b| (inv * axes[*a].0).y.total_cmp(&(inv * axes[*b].0).y).reverse());
        let mut look_as = None;
        for k in order {
            let (axis, name, colour, kind) = axes[k];
            let l = inv * axis;
            let end = c + egui::vec2(l.x, -l.z) * 20.0;
            ui.painter().line_segment([c, end], egui::Stroke::new(2.0, colour));
            ui.painter().text(end + egui::vec2(l.x, -l.z) * 5.0, egui::Align2::CENTER_CENTER, name, egui::FontId::proportional(9.5), colour);
            let hit = ui.interact(egui::Rect::from_center_size(end, egui::vec2(16.0, 16.0)), ui.scope_id().with(("axis gizmo", k)), egui::Sense::click());
            if hit.on_hover_text(format!("Look from the {}", kind.name().to_lowercase())).clicked() {
                look_as = Some(kind);
            }
        }
        if let Some(k) = look_as {
            self.look_as(k);
        }
        let speed = format!("Camera {} m/s", trim(self.settings.values.fly_speed));
        ui.painter().text(egui::pos2(r.center().x, r.bottom() - 13.0), egui::Align2::CENTER_CENTER, speed, egui::FontId::proportional(11.0), look::DIM);
    }

    /// Icons on the lights (Show light icons): click one to choose it.
    fn light_icons(&mut self, ui: &mut egui::Ui, rect: egui::Rect, renderer: &Renderer) {
        if !self.settings.values.show_light_icons {
            return;
        }
        let vp = self.scene.camera.view_proj(renderer.width as f32 / renderer.height.max(1) as f32);
        let mut lights: Vec<(Entity, look::Icon)> = self.game.world.query::<hearth_game::Lamp>().map(|(e, _)| (e, look::Icon::Lamp)).collect();
        lights.extend(self.game.world.query::<hearth_game::SunLight>().map(|(e, _)| (e, look::Icon::Sun)));
        let painter = ui.painter().with_clip_rect(rect);
        for (e, icon) in lights {
            if self.game.world.has::<hearth_game::Hidden>(e) {
                continue;
            }
            let Some(g) = self.game.world.get::<GlobalTransform>(e) else { continue };
            let Some(p) = on_screen(vp, rect, g.0.transform_point3(Vec3::ZERO)) else { continue };
            if !rect.shrink(8.0).contains(p) {
                continue;
            }
            let picked = self.selected == Some(e);
            painter.circle_filled(p, 11.0, egui::Color32::from_rgba_unmultiplied(0x17, 0x15, 0x13, 210));
            painter.circle_stroke(p, 11.0, egui::Stroke::new(1.0, if picked { look::EMBER } else { look::LINE }));
            look::icon(&painter, p, 13.0, icon, if picked { look::EMBER } else { egui::Color32::from_rgb(0xFF, 0xD9, 0x8A) });
            let name = self.game.world.get::<Name>(e).map(|n| n.0.clone()).unwrap_or_else(|| "A light".into());
            if ui.interact(egui::Rect::from_center_size(p, egui::vec2(22.0, 22.0)), ui.scope_id().with(("light icon", e)), egui::Sense::click()).on_hover_text(name).clicked() {
                self.selected = Some(e);
            }
        }
    }

    fn bottom_right(&mut self, ui: &mut egui::Ui, rect: egui::Rect, renderer: &Renderer) {
        let y = rect.bottom() - 40.0;
        let play_w = pill_width(ui, "Play here");
        let focus_w = pill_width(ui, "Focus F");
        let play_r = egui::Rect::from_min_size(egui::pos2(rect.right() - 14.0 - play_w, y), egui::vec2(play_w, 28.0));
        let can_play = !self.is_playing();
        let play = ui.interact(play_r, ui.scope_id().with("play here"), if can_play { egui::Sense::click() } else { egui::Sense::hover() });
        ui.painter().rect_filled(play_r, egui::CornerRadius::same(14), if can_play { look::EMBER } else { look::RAISED });
        ui.painter().text(play_r.center(), egui::Align2::CENTER_CENTER, "Play here", egui::FontId::proportional(13.0), if can_play { look::ON_EMBER } else { look::FAINT });
        let play = if can_play { play.on_hover_text("Play from the camera: the player starts where you're looking from (Ctrl+G plays from the start)") } else { play.on_hover_text("Already playing: Stop first") };
        if play.clicked() {
            self.play_here();
        }
        let has = self.selected.is_some();
        let f = pill(ui, egui::pos2(play_r.left() - 8.0 - focus_w, y + 1.0), "Focus F", false, has, ui.scope_id().with("focus"));
        let f = if has { f.on_hover_text("Bring the camera to the chosen thing") } else { f.on_hover_text("Focus: choose something first") };
        if f.clicked() {
            self.focus_selection(renderer);
        }
    }

    /// The status bar bottom left when something is chosen: its name, where it is, frames a second.
    pub fn status_bar(&self, ui: &egui::Ui, rect: egui::Rect) -> bool {
        let Some(e) = self.selected else { return false };
        let Some(g) = self.game.world.get::<GlobalTransform>(e) else { return false };
        let p = g.0.transform_point3(Vec3::ZERO);
        let name = self.game.world.get::<Name>(e).map(|n| n.0.clone()).unwrap_or_else(|| "Something".into());
        let fps = if self.frame_time > 0.0 { 1.0 / self.frame_time } else { 0.0 };
        let num = |v: f32| format!("{v:.1}").replace('-', "−");
        let font = egui::FontId::monospace(11.5);
        let mut job = egui::text::LayoutJob::default();
        let fmt = |c: egui::Color32| egui::TextFormat { font_id: font.clone(), color: c, ..Default::default() };
        job.append(&name, 0.0, fmt(look::TEXT));
        job.append("  ·  ", 0.0, fmt(look::FAINT));
        job.append(&format!("x {} y {} z {}", num(p.x), num(p.y), num(p.z)), 0.0, fmt(look::SOFT));
        job.append("  ·  ", 0.0, fmt(look::FAINT));
        job.append(&format!("{fps:.0} fps"), 0.0, fmt(look::GOOD_TEXT));
        let g = ui.painter().layout_job(job);
        let r = egui::Rect::from_min_size(egui::pos2(rect.left() + 14.0, rect.bottom() - 40.0), g.size() + egui::vec2(24.0, 14.0));
        ui.painter().rect_filled(r, egui::CornerRadius::same(14), BAR);
        ui.painter().rect_stroke(r, egui::CornerRadius::same(14), egui::Stroke::new(1.0, look::LINE), egui::StrokeKind::Inside);
        ui.painter().galley(r.min + egui::vec2(12.0, 7.0), g, look::TEXT);
        true
    }

    /// The view settings changed on the view: kept like every other setting.
    pub fn save_view_settings(&mut self) {
        if self.settings.problem.is_some() && self.settings.path.as_os_str().is_empty() {
            return;
        }
        if let Err(e) = self.settings.save() {
            self.note(e);
        }
    }

    /// The Viewport options window (View › Viewport options): the shortcuts, the gizmo's size, the grid and the
    /// lights' icons, and Split 2 or Split 4.
    pub fn viewport_options(&mut self, ui: &mut egui::Ui) {
        if !self.viewport_pane {
            return;
        }
        let mut open = true;
        let before = self.settings.values.clone();
        let mut split = None;
        let right = ui.ctx().content_rect().right_top() + egui::vec2(-16.0, 64.0);
        egui::Window::new("Viewport").title_bar(false).default_size([340.0, 600.0]).fade_in(false).resizable(false).pivot(egui::Align2::RIGHT_TOP).default_pos(right).show(ui.ctx(), |ui| {
            ui.set_width(330.0);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new("Viewport").strong().color(look::TEXT));
                    ui.label(egui::RichText::new("Toolbar, gizmos and camera").small().color(look::DIM));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(look::pill_button("Close")).clicked() {
                        open = false;
                    }
                    for n in [4, 2] {
                        let on = self.split == n;
                        let b = if on { look::ember_button(&format!("Split {n}")) } else { look::pill_button(&format!("Split {n}")) };
                        if ui.add(b).on_hover_text(if on { "Back to one view" } else if n == 2 { "A top view beside it" } else { "Top, front and side views too" }).clicked() {
                            split = Some(if on { 1 } else { n });
                        }
                    }
                });
            });
            ui.add_space(8.0);
            look::card().show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new("Shortcuts").strong().color(look::TEXT));
                    for (what, keys) in SHORTCUTS {
                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(*what).color(look::SOFT));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| key_cap(ui, keys));
                        });
                    }
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new("Gizmo").strong().color(look::TEXT));
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Size").color(look::SOFT));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(egui::RichText::new(format!("{:.1}×", self.settings.values.gizmo_size)).monospace().color(look::DIM));
                            ui.add(egui::Slider::new(&mut self.settings.values.gizmo_size, 0.5..=2.0).show_value(false));
                        });
                    });
                    ui.separator();
                    for (name, on) in [("Show grid", &mut self.settings.values.show_grid), ("Show light icons", &mut self.settings.values.show_light_icons)] {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(name).color(look::SOFT));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| crate::package_pane::toggle(ui, on));
                        });
                        ui.separator();
                    }
                });
            });
        });
        if let Some(n) = split {
            self.set_split(n);
        }
        if self.settings.values != before {
            self.save_view_settings();
        }
        self.viewport_pane = open;
    }
}

/// The shortcuts card's rows (as approved).
pub const SHORTCUTS: &[(&str, &str)] = &[
    ("Select", "Q"),
    ("Move", "W"),
    ("Rotate", "E"),
    ("Scale", "R"),
    ("World / local", "X"),
    ("Snap on / off", "Ctrl"),
    ("Fly camera", "Right mouse + WASD"),
    ("Focus selection", "F"),
    ("Play from camera", "Ctrl+G"),
];

fn key_cap(ui: &mut egui::Ui, keys: &str) {
    let g = ui.painter().layout_no_wrap(keys.to_string(), egui::FontId::monospace(11.5), look::SOFT);
    let (r, _) = ui.allocate_exact_size(g.size() + egui::vec2(12.0, 6.0), egui::Sense::hover());
    ui.painter().rect_filled(r, egui::CornerRadius::same(5), look::RAISED);
    ui.painter().galley(r.min + egui::vec2(6.0, 3.0), g, look::SOFT);
}

fn separator(ui: &egui::Ui, x: f32, bar: egui::Rect) {
    ui.painter().line_segment([egui::pos2(x, bar.top() + 10.0), egui::pos2(x, bar.bottom() - 10.0)], egui::Stroke::new(1.0, look::LINE));
}

/// 0.5 → "0.5", 15.0 → "15".
fn trim(v: f32) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// A turn of `degrees` about `axis` (for the handles).
pub fn turn(axis: Vec3, degrees: f32) -> Quat {
    Quat::from_axis_angle(axis, degrees.to_radians())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapping_and_what_the_handle_says() {
        assert_eq!(snapped(1.3, 0.5), 1.5);
        assert_eq!(snapped(-0.2, 0.5), -0.0);
        assert_eq!(drag_amount(Tool::Move, 2.62, true, 0.5, 15.0), 2.5);
        assert_eq!(drag_amount(Tool::Move, 2.62, false, 0.5, 15.0), 2.62);
        assert_eq!(drag_amount(Tool::Turn, 22.0, true, 0.5, 15.0), 15.0);
        assert!((drag_amount(Tool::Size, 0.23, true, 0.5, 15.0) - 0.2).abs() < 1e-5);
        assert_eq!(readout(Tool::Move, 0, 2.5), "x +2.50 m");
        assert_eq!(readout(Tool::Turn, 2, -15.0), "z −15°");
        assert_eq!(readout(Tool::Size, 1, 0.2), "y ×1.20");
        assert_eq!(trim(0.5), "0.5");
        assert_eq!(trim(15.0), "15");
    }

    #[test]
    fn split_views_tile_the_view_and_look_their_way() {
        let full = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1000.0, 600.0));
        assert_eq!(split_rects(full, 1, 4.0), vec![full]);
        let two = split_rects(full, 2, 4.0);
        assert_eq!(two.len(), 2);
        assert!(two[0].right() < two[1].left() && (two[0].width() - two[1].width()).abs() < 0.01);
        let four = split_rects(full, 4, 4.0);
        assert_eq!(four.len(), 4);
        for (a, ra) in four.iter().enumerate() {
            assert!(full.contains_rect(*ra));
            for rb in four.iter().skip(a + 1) {
                assert!(!ra.intersects(rb.shrink(0.5)), "views don't overlap");
            }
        }
        assert_eq!(split_kinds(2), &[ViewKind::Top]);
        let top = SplitView::new(ViewKind::Top, Vec3::new(3.0, 4.0, 0.0)).camera();
        assert!(top.eye.z > 30.0 && (top.eye.x - 3.0).abs() < 1e-4, "the top view looks down on the point: {:?}", top.eye);
        let side = SplitView::new(ViewKind::Side, Vec3::ZERO).camera();
        assert!(side.eye.x > 30.0);
        // The editor camera's angles for each kind look the same way as the split views do.
        for kind in [ViewKind::Top, ViewKind::Front, ViewKind::Side] {
            let (yaw, pitch) = kind.angles().unwrap();
            let look = Quat::from_rotation_z(yaw.to_radians()) * Quat::from_rotation_x(pitch.to_radians()) * Vec3::Y;
            assert!(look.dot(view_axes(kind).0) > 0.99, "{kind:?}");
        }
    }

    #[test]
    fn the_grid_lies_on_the_ground_around_the_camera() {
        let lines = grid_lines(Vec3::new(10.4, -3.0, 5.0), 20);
        assert_eq!(lines.len(), 82);
        assert!(lines.iter().all(|l| l.a.z == GRID_Z && l.b.z == GRID_Z && !l.on_top));
        assert!(lines.iter().any(|l| l.a.x == 30.0) && lines.iter().any(|l| l.a.y == -23.0));
    }
}
