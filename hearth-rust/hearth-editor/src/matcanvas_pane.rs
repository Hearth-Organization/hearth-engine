//! The Material canvas (HearthMaterialCanvasPane), as approved: a new surface type made from blocks and wires
//! (Texture, Noise, Blend: darken where damp, Height and distance: damp rising from the floor, into the Surface
//! output's base colour, roughness and normal), whether it compiles and how heavy it is on this computer, the
//! engine's own preview of it, the Blocks list, and Save as a material type (a material file the material editor
//! and every level can use, the blocks kept in it so the canvas opens it again). Flicker with nearby light (the
//! surface dims with the nearest flickering lamp: hearth-game's `FollowFlicker`) and Describe a look for Claude (opens
//! the Claude panel with the ask begun).

use std::path::{Path, PathBuf};

use hearth_game::materials::MaterialFile;
use serde::{Deserialize, Serialize};

use crate::look;
use crate::Editor;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "block")]
pub enum Block {
    /// A picture file (from the material's folder).
    Texture { name: String, file: String },
    /// Smooth noise: the damp map.
    Noise { name: String },
    /// Darkens where its mask is: how much, how soft the edges.
    Blend { name: String, amount: f32, softness: f32 },
    /// Damp rising from the floor this many metres.
    Height { name: String, metres: f32 },
    /// The surface dims with the nearest flickering lamp within `reach` metres, by `amount` (1: just as much as the
    /// lamp). Works on its own: no wires (a tube's own panel, or a wall by a dying light).
    Flicker { name: String, amount: f32, reach: f32 },
    Output,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub id: u32,
    pub block: Block,
    pub at: [f32; 2],
}

/// A wire: from a block's way out to another's way in (its number: Blend 0 base, 1 mask; Output 0 base colour,
/// 1 roughness, 2 normal).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Wire {
    pub from: u32,
    pub to: u32,
    pub input: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Canvas {
    pub nodes: Vec<Node>,
    pub wires: Vec<Wire>,
}

/// A block's ways in, by name.
pub fn inputs(b: &Block) -> &'static [&'static str] {
    match b {
        Block::Blend { .. } => &["Base", "Where"],
        Block::Output => &["Base color", "Roughness", "Normal"],
        _ => &[],
    }
}

pub fn title(b: &Block) -> String {
    match b {
        Block::Texture { name, .. } | Block::Noise { name } | Block::Blend { name, .. } | Block::Height { name, .. } | Block::Flicker { name, .. } => name.clone(),
        Block::Output => "Surface output".into(),
    }
}

impl Canvas {
    pub fn node(&self, id: u32) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }

    pub fn put(&mut self, block: Block, at: [f32; 2]) -> u32 {
        let id = self.nodes.iter().map(|n| n.id + 1).max().unwrap_or(1);
        self.nodes.push(Node { id, block, at });
        id
    }

    /// Joins `from`'s way out to `to`'s way in `input` (taking the place of a wire already there).
    pub fn wire(&mut self, from: u32, to: u32, input: usize) -> Result<(), String> {
        let (Some(a), Some(b)) = (self.node(from), self.node(to)) else { return Err("there's no such block".into()) };
        if matches!(a.block, Block::Output) {
            return Err("the Surface output is where the wires end".into());
        }
        if input >= inputs(&b.block).len() {
            return Err(format!("{} has nothing to wire into there", title(&b.block)));
        }
        if from == to {
            return Err("a block can't feed itself".into());
        }
        self.wires.retain(|w| !(w.to == to && w.input == input));
        self.wires.push(Wire { from, to, input });
        Ok(())
    }

    fn feeding(&self, to: u32, input: usize) -> Option<&Node> {
        self.wires.iter().find(|w| w.to == to && w.input == input).and_then(|w| self.node(w.from))
    }

    /// The material the canvas makes (on top of `base`), or what's wrong.
    pub fn compile(&self, base: &MaterialFile) -> Result<MaterialFile, Vec<String>> {
        let mut m = base.clone();
        let mut problems = Vec::new();
        let Some(out) = self.nodes.iter().find(|n| matches!(n.block, Block::Output)) else { return Err(vec!["there's no Surface output block".into()]) };
        m.texture = None;
        m.normal_map = None;
        m.metal_rough_map = None;
        m.damp = 0.0;
        m.damp_height = 0.0;
        m.flicker_follow = 0.0;
        // a Flicker block anywhere on the canvas: the surface follows the nearest flickering lamp
        if let Some((amount, reach)) = self.nodes.iter().find_map(|n| match n.block {
            Block::Flicker { amount, reach, .. } => Some((amount, reach)),
            _ => None,
        }) {
            m.flicker_follow = amount.clamp(0.0, 1.0);
            m.flicker_reach = reach.max(0.5);
        }
        match self.feeding(out.id, 0).map(|n| &n.block) {
            Some(Block::Texture { file, .. }) => m.texture = Some(file.clone()).filter(|f| !f.is_empty()),
            Some(Block::Blend { amount, softness, .. }) => {
                let blend = self.feeding(out.id, 0).map(|n| n.id).unwrap_or(0);
                match self.feeding(blend, 0).map(|n| &n.block) {
                    Some(Block::Texture { file, .. }) => m.texture = Some(file.clone()).filter(|f| !f.is_empty()),
                    Some(_) => problems.push("Blend's base needs a Texture".into()),
                    None => {}
                }
                match self.feeding(blend, 1).map(|n| &n.block) {
                    Some(Block::Noise { .. }) => {
                        m.damp = *amount;
                        m.damp_softness = *softness;
                    }
                    Some(Block::Height { metres, .. }) => {
                        m.damp = *amount;
                        m.damp_softness = *softness;
                        m.damp_height = *metres;
                    }
                    Some(_) => problems.push("Blend's Where needs a Noise or Height block".into()),
                    None => problems.push("Blend has nothing saying where (wire a Noise into it)".into()),
                }
            }
            Some(b) => problems.push(format!("{} can't be the base colour", title(b))),
            None => problems.push("nothing is wired into Base color".into()),
        }
        match self.feeding(out.id, 1).map(|n| &n.block) {
            Some(Block::Texture { file, .. }) => m.metal_rough_map = Some(file.clone()).filter(|f| !f.is_empty()),
            Some(Block::Height { metres, .. }) => m.damp_height = *metres,
            Some(b) => problems.push(format!("{} can't be the roughness", title(b))),
            None => {}
        }
        match self.feeding(out.id, 2).map(|n| &n.block) {
            Some(Block::Texture { file, .. }) => m.normal_map = Some(file.clone()).filter(|f| !f.is_empty()),
            // Damp rising from the floor (the approved picture wires the height in here).
            Some(Block::Height { metres, .. }) => m.damp_height = *metres,
            Some(b) => problems.push(format!("{} can't be the normal", title(b))),
            None => {}
        }
        if problems.is_empty() {
            Ok(m)
        } else {
            Err(problems)
        }
    }

    /// The damp wallpaper the approved picture shows (a start for a new surface type).
    pub fn damp_wallpaper(texture: &str) -> Canvas {
        let mut c = Canvas::default();
        let tex = c.put(Block::Texture { name: "Wallpaper texture".into(), file: texture.into() }, [30.0, 80.0]);
        let noise = c.put(Block::Noise { name: "Damp map (noise)".into() }, [30.0, 290.0]);
        let height = c.put(Block::Height { name: "Height from floor".into(), metres: 0.6 }, [30.0, 440.0]);
        let blend = c.put(Block::Blend { name: "Darken where damp".into(), amount: 0.45, softness: 0.3 }, [400.0, 200.0]);
        let out = c.put(Block::Output, [760.0, 260.0]);
        let _ = c.wire(tex, blend, 0);
        let _ = c.wire(noise, blend, 1);
        let _ = c.wire(blend, out, 0);
        let _ = c.wire(height, out, 2);
        c
    }
}

pub struct MatCanvasPane {
    pub name: String,
    pub canvas: Canvas,
    /// Where the material is saved (`materials/<name>.material.json` in the project).
    pub folder: PathBuf,
    pub picked: Option<u32>,
    /// A way out being wired.
    wiring: Option<u32>,
    pub said: Option<String>,
    thumbs: std::collections::HashMap<PathBuf, Option<egui::TextureHandle>>,
}

impl MatCanvasPane {
    pub fn new(folder: &Path) -> MatCanvasPane {
        let project = crate::hub::project_of(folder).unwrap_or_else(|| folder.to_path_buf());
        let materials = project.join("materials");
        // Pictures are named from here ("../textures/wall.png"), so it's there before anything is read through it.
        let _ = std::fs::create_dir_all(&materials);
        // A picture to start from: the project's first wallpaper-ish picture, else none.
        let pic = crate::files::scan(&project).into_iter().filter(|f| f.kind == crate::files::Kind::Picture).map(|f| f.path).find(|p| p.to_string_lossy().to_lowercase().contains("wall")).map(|p| crate::material_pane::relative_to(&materials, &p)).unwrap_or_default();
        MatCanvasPane { name: "Damp wallpaper".into(), canvas: Canvas::damp_wallpaper(&pic), folder: materials, picked: None, wiring: None, said: None, thumbs: Default::default() }
    }

    pub fn file(&self) -> PathBuf {
        let slug: String = self.name.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
        self.folder.join(format!("{}.material.json", slug.trim_matches('-')))
    }

    /// Saves the surface type: the material it makes, with its blocks kept in it.
    pub fn save(&self) -> Result<PathBuf, String> {
        let mut m = self.canvas.compile(&MaterialFile { color: [1.0, 1.0, 1.0, 1.0], roughness: 0.8, ..MaterialFile::default() }).map_err(|p| p.join("; "))?;
        m.canvas = Some(serde_json::to_value(&self.canvas).map_err(|e| e.to_string())?);
        std::fs::create_dir_all(&self.folder).map_err(|e| format!("can't make {}: {e}", self.folder.display()))?;
        let path = self.file();
        m.save(&path)?;
        Ok(path)
    }
}

fn palette() -> Vec<(&'static str, Option<Block>, &'static str)> {
    vec![
        ("Texture", Some(Block::Texture { name: "Texture".into(), file: String::new() }), "A picture file"),
        ("Noise", Some(Block::Noise { name: "Noise".into() }), "Smooth patches (where damp is)"),
        ("Blend", Some(Block::Blend { name: "Darken where damp".into(), amount: 0.45, softness: 0.3 }), "Darkens the base where the noise says"),
        ("Height and distance", Some(Block::Height { name: "Height from floor".into(), metres: 0.6 }), "Only so high up from the floor"),
        ("Flicker with nearby light", Some(Block::Flicker { name: "Flicker with nearby light".into(), amount: 0.8, reach: 4.0 }), "Dims with the nearest flickering lamp (no wires needed)"),
    ]
}

impl Editor {
    pub(crate) fn matcanvas_box(&mut self, ui: &mut egui::Ui) {
        let Some(mut pane) = self.matcanvas.take() else { return };
        let mut close = false;
        let mut describe: Option<String> = None;
        let compiled = pane.canvas.compile(&MaterialFile { color: [1.0; 4], roughness: 0.8, ..MaterialFile::default() });
        let cost = compiled.as_ref().map(crate::material_pane::shader_cost).unwrap_or("Heavy");
        let api = self.graphics_api.clone();
        if crate::tabs::shown(ui.ctx(), "Material canvas") {
            crate::tabs::place(ui.ctx(), egui::Window::new("Material canvas").title_bar(false).default_size([1580.0, 880.0]).fade_in(false), "Material canvas").show(ui.ctx(), |ui| {
                crate::tabs::fill(ui);
                ui.set_min_size(egui::vec2(1100.0, 640.0));
                ui.horizontal(|ui| {
                    look::flame_tile(ui, 30.0);
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new("Material canvas").strong().color(look::TEXT));
                        ui.horizontal(|ui| {
                            let w = ui.painter().layout_no_wrap(pane.name.clone(), egui::TextStyle::Small.resolve(ui.style()), look::DIM).size().x + 6.0;
                            ui.add(egui::TextEdit::singleline(&mut pane.name).font(egui::TextStyle::Small).text_color(look::DIM).frame(egui::Frame::NONE).margin(egui::Margin::ZERO).desired_width(w.max(40.0)));
                            ui.label(egui::RichText::new("(a new surface type)").small().color(look::DIM));
                        });
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(look::pill_button("Close")).clicked() {
                            close = true;
                        }
                        if ui.add_enabled(compiled.is_ok(), look::ember_button("Save as a material type")).on_hover_text("A material file every level can use (the material editor opens it too)").on_disabled_hover_text("It doesn't compile yet: see what's wrong on the canvas").clicked() {
                            match pane.save() {
                                Ok(p) => pane.said = Some(format!("Saved {}", p.display())),
                                Err(e) => pane.said = Some(e),
                            }
                        }
                        let (words, good) = match &compiled {
                            Ok(_) => (format!("Compiles for {api} · {} on this {}", cost.to_lowercase(), crate::material_pane::this_computer()), true),
                            Err(p) => (format!("Doesn't compile: {}", p[0]), false),
                        };
                        let g = ui.painter().layout_no_wrap(words, egui::FontId::proportional(12.5), if good { look::GOOD_TEXT } else { look::BAD });
                        let (r, _) = ui.allocate_exact_size(g.size() + egui::vec2(24.0, 14.0), egui::Sense::hover());
                        ui.painter().rect_filled(r, egui::CornerRadius::same(14), if good { egui::Color32::from_rgb(0x1A, 0x24, 0x1A) } else { egui::Color32::from_rgb(0x2A, 0x16, 0x14) });
                        ui.painter().galley(r.min + egui::vec2(12.0, 7.0), g, look::TEXT);
                    });
                });
                ui.add_space(8.0);
                let h = ui.available_height().min(ui.ctx().content_rect().height() - 130.0).max(420.0);
                let right_w = 290.0;
                let left_w = (ui.available_width() - right_w - 12.0).max(420.0);
                let mut add: Option<Block> = None;
                ui.horizontal_top(|ui| {
                    let (rect, canvas) = ui.allocate_exact_size(egui::vec2(left_w, h), egui::Sense::click());
                    let p = ui.painter_at(rect);
                    p.rect_filled(rect, egui::CornerRadius::same(12), egui::Color32::from_rgb(0x12, 0x11, 0x10));
                    p.rect_stroke(rect, egui::CornerRadius::same(12), egui::Stroke::new(1.0, look::LINE), egui::StrokeKind::Inside);
                    let mut y = rect.top() + 18.0;
                    while y < rect.bottom() {
                        let mut x = rect.left() + 18.0;
                        while x < rect.right() {
                            p.circle_filled(egui::pos2(x, y), 0.8, egui::Color32::from_white_alpha(18));
                            x += 24.0;
                        }
                        y += 24.0;
                    }
                    if canvas.clicked() {
                        pane.picked = None;
                        pane.wiring = None;
                    }
                    let w = 210.0;
                    let height = |b: &Block| match b {
                        Block::Texture { .. } | Block::Noise { .. } => 124.0,
                        Block::Output => 36.0 + 3.0 * 21.0 + 10.0,
                        _ => 70.0,
                    };
                    let box_of = |n: &Node| egui::Rect::from_min_size(rect.min + egui::vec2(n.at[0], n.at[1]), egui::vec2(w, height(&n.block)));
                    let in_at = |n: &Node, k: usize| {
                        let r = box_of(n);
                        match n.block {
                            Block::Output => egui::pos2(r.left(), r.top() + 46.0 + k as f32 * 21.0),
                            _ => egui::pos2(r.left(), r.top() + 26.0 + k as f32 * 30.0),
                        }
                    };
                    let out_at = |n: &Node| egui::pos2(box_of(n).right(), box_of(n).top() + (box_of(n).height() / 2.0).min(40.0));
                    let colour = |b: &Block| match b {
                        Block::Texture { .. } => egui::Color32::from_rgb(0xC9, 0xB4, 0x6A),
                        Block::Noise { .. } => egui::Color32::from_rgb(0x9A, 0xB8, 0xE8),
                        Block::Height { .. } => egui::Color32::from_rgb(0x7F, 0xE0, 0xA0),
                        Block::Flicker { .. } => egui::Color32::from_rgb(0xF0, 0xD0, 0x70),
                        _ => egui::Color32::from_rgb(0xC9, 0xB4, 0x6A),
                    };
                    for wire in &pane.canvas.wires {
                        let (Some(a), Some(b)) = (pane.canvas.node(wire.from), pane.canvas.node(wire.to)) else { continue };
                        let (s, e) = (out_at(a), in_at(b, wire.input));
                        let bend = ((e.x - s.x).abs() * 0.5).max(40.0);
                        p.add(egui::epaint::CubicBezierShape::from_points_stroke([s, s + egui::vec2(bend, 0.0), e - egui::vec2(bend, 0.0), e], false, egui::Color32::TRANSPARENT, egui::Stroke::new(2.0, colour(&a.block))));
                    }
                    let ids: Vec<u32> = pane.canvas.nodes.iter().map(|n| n.id).collect();
                    let mut remove = None;
                    for id in ids {
                        let Some(n) = pane.canvas.node(id).cloned() else { continue };
                        let r = box_of(&n);
                        let resp = ui.interact(r, ui.scope_id().with(("mat node", id)), egui::Sense::click_and_drag());
                        if resp.dragged() {
                            if let Some(m) = pane.canvas.nodes.iter_mut().find(|m| m.id == id) {
                                m.at[0] += resp.drag_delta().x;
                                m.at[1] += resp.drag_delta().y;
                            }
                        }
                        if resp.clicked() {
                            pane.picked = Some(id);
                            pane.wiring = None;
                        }
                        resp.context_menu(|ui| {
                            if !matches!(n.block, Block::Output) && ui.button("Take the block away").clicked() {
                                remove = Some(id);
                                ui.close();
                            }
                        });
                        let on = pane.picked == Some(id);
                        let head = match n.block {
                            Block::Texture { .. } => egui::Color32::from_rgb(0x4A, 0x40, 0x2A),
                            Block::Noise { .. } => egui::Color32::from_rgb(0x34, 0x38, 0x48),
                            Block::Height { .. } => egui::Color32::from_rgb(0x2F, 0x4A, 0x36),
                            Block::Flicker { .. } => egui::Color32::from_rgb(0x4A, 0x42, 0x22),
                            Block::Blend { .. } => egui::Color32::from_rgb(0x55, 0x30, 0x20),
                            Block::Output => egui::Color32::from_rgb(0x3A, 0x36, 0x32),
                        };
                        p.rect_filled(r, egui::CornerRadius::same(10), egui::Color32::from_rgb(0x1E, 0x1B, 0x18));
                        p.rect_filled(egui::Rect::from_min_size(r.min, egui::vec2(w, 32.0)), egui::CornerRadius { nw: 10, ne: 10, sw: 0, se: 0 }, head);
                        p.rect_stroke(r, egui::CornerRadius::same(10), egui::Stroke::new(if on || matches!(n.block, Block::Blend { .. }) { 2.0 } else { 1.0 }, if on || matches!(n.block, Block::Blend { .. }) { look::EMBER } else { look::LINE }), egui::StrokeKind::Inside);
                        p.text(r.left_top() + egui::vec2(12.0, 16.0), egui::Align2::LEFT_CENTER, title(&n.block), egui::FontId::new(13.0, egui::FontFamily::Name("Geist Medium".into())), look::TEXT);
                        match &n.block {
                            Block::Texture { file, .. } => {
                                let pic = egui::Rect::from_min_size(r.min + egui::vec2(10.0, 42.0), egui::vec2(w - 20.0, 70.0));
                                let path = pane.folder.join(file);
                                let t = pane.thumbs.entry(path.clone()).or_insert_with(|| crate::files::thumbnail(&path, 256).map(|img| ui.ctx().load_texture(file.clone(), img, egui::TextureOptions::LINEAR)));
                                match t {
                                    Some(t) => {
                                        egui::Image::new(egui::load::SizedTexture::new(t.id(), pic.size())).corner_radius(6).paint_at(ui, pic);
                                    }
                                    None => {
                                        p.rect_filled(pic, egui::CornerRadius::same(6), look::RAISED);
                                        p.text(pic.center(), egui::Align2::CENTER_CENTER, if file.is_empty() { "Choose a picture" } else { "Can't be read" }, egui::FontId::proportional(11.5), look::DIM);
                                    }
                                }
                            }
                            Block::Noise { .. } => {
                                let pic = egui::Rect::from_min_size(r.min + egui::vec2(10.0, 42.0), egui::vec2(w - 20.0, 70.0));
                                let mut mesh = egui::Mesh::default();
                                mesh.colored_vertex(pic.left_top(), egui::Color32::from_gray(40));
                                mesh.colored_vertex(pic.right_top(), egui::Color32::from_gray(14));
                                mesh.colored_vertex(pic.right_bottom(), egui::Color32::from_gray(18));
                                mesh.colored_vertex(pic.left_bottom(), egui::Color32::from_gray(52));
                                mesh.add_triangle(0, 1, 2);
                                mesh.add_triangle(0, 2, 3);
                                p.add(egui::Shape::mesh(mesh));
                                look::glow(&p, pic.left_center() + egui::vec2(55.0, 0.0), 40.0, egui::Color32::from_white_alpha(40));
                            }
                            Block::Blend { amount, softness, .. } => {
                                p.text(r.left_top() + egui::vec2(12.0, 48.0), egui::Align2::LEFT_CENTER, format!("Amount {amount:.2} · softness {softness:.1}"), egui::FontId::proportional(12.0), look::SOFT);
                            }
                            Block::Height { metres, .. } => {
                                p.text(r.left_top() + egui::vec2(12.0, 48.0), egui::Align2::LEFT_CENTER, format!("Damp rises {metres:.1} m"), egui::FontId::proportional(12.0), look::SOFT);
                            }
                            Block::Flicker { amount, reach, .. } => {
                                p.text(r.left_top() + egui::vec2(12.0, 48.0), egui::Align2::LEFT_CENTER, format!("Follows {:.0} % · lamps within {reach:.0} m", amount * 100.0), egui::FontId::proportional(12.0), look::SOFT);
                            }
                            Block::Output => {
                                for (k, name) in inputs(&n.block).iter().enumerate() {
                                    p.text(r.left_top() + egui::vec2(12.0, 46.0 + k as f32 * 21.0), egui::Align2::LEFT_CENTER, *name, egui::FontId::proportional(12.0), look::SOFT);
                                }
                            }
                        }
                        // Ways in (click one after a way out to wire them) and the way out.
                        for k in 0..inputs(&n.block).len() {
                            let at = in_at(&n, k);
                            let dot = ui.interact(egui::Rect::from_center_size(at, egui::vec2(14.0, 14.0)), ui.scope_id().with(("mat in", id, k)), egui::Sense::click());
                            p.circle_filled(at, if dot.hovered() { 6.0 } else { 4.0 }, look::LINE);
                            if dot.on_hover_text(format!("{}: click a way out first, then here", inputs(&n.block)[k])).clicked() {
                                if let Some(from) = pane.wiring.take() {
                                    if let Err(e) = pane.canvas.wire(from, id, k) {
                                        pane.said = Some(e);
                                    }
                                }
                            }
                        }
                        if !matches!(n.block, Block::Output) {
                            let at = out_at(&n);
                            let dot = ui.interact(egui::Rect::from_center_size(at, egui::vec2(14.0, 14.0)), ui.scope_id().with(("mat out", id)), egui::Sense::click());
                            p.circle_filled(at, if pane.wiring == Some(id) || dot.hovered() { 6.0 } else { 4.5 }, colour(&n.block));
                            if dot.on_hover_text("Click, then click the way in it feeds").clicked() {
                                pane.wiring = Some(id);
                            }
                        }
                    }
                    if let Some(id) = remove {
                        pane.canvas.nodes.retain(|n| n.id != id);
                        pane.canvas.wires.retain(|w| w.from != id && w.to != id);
                        pane.picked = None;
                    }
                    if let Some(s) = &pane.said {
                        p.text(rect.left_bottom() + egui::vec2(24.0, -22.0), egui::Align2::LEFT_CENTER, s, egui::FontId::proportional(12.5), look::SOFT);
                    }
                    if let Err(problems) = &compiled {
                        let mut y = rect.bottom() - 46.0;
                        for pr in problems {
                            p.text(egui::pos2(rect.left() + 24.0, y), egui::Align2::LEFT_CENTER, pr, egui::FontId::proportional(12.0), egui::Color32::from_rgb(0xF0, 0xC0, 0x6A));
                            y -= 20.0;
                        }
                    }
                    // The chosen block's settings, under it.
                    if let Some(id) = pane.picked {
                        let at = pane.canvas.node(id).map(|n| box_of(n).left_bottom() + egui::vec2(0.0, 8.0));
                        let folder = pane.folder.clone();
                        if let (Some(at), Some(n)) = (at, pane.canvas.nodes.iter_mut().find(|n| n.id == id)) {
                            egui::Area::new(ui.scope_id().with(("mat edit", id))).fixed_pos(at).order(egui::Order::Foreground).show(ui.ctx(), |ui| {
                                look::card().show(ui, |ui| {
                                    ui.set_width(260.0);
                                    match &mut n.block {
                                        Block::Texture { name, file } => {
                                            ui.text_edit_singleline(name);
                                            ui.horizontal(|ui| {
                                                ui.add(egui::TextEdit::singleline(file).desired_width(160.0).hint_text("../textures/wall.png"));
                                                if ui.button("Choose…").clicked() {
                                                    if let Ok(files) = crate::import_pane::pick_files() {
                                                        if let Some(f) = files.into_iter().next() {
                                                            *file = crate::material_pane::relative_to(&folder, &f);
                                                        }
                                                    }
                                                }
                                            });
                                        }
                                        Block::Noise { name } => {
                                            ui.text_edit_singleline(name);
                                        }
                                        Block::Blend { name, amount, softness } => {
                                            ui.text_edit_singleline(name);
                                            ui.add(egui::Slider::new(amount, 0.0..=1.0).text("Amount"));
                                            ui.add(egui::Slider::new(softness, 0.01..=1.0).text("Softness"));
                                        }
                                        Block::Height { name, metres } => {
                                            ui.text_edit_singleline(name);
                                            ui.add(egui::Slider::new(metres, 0.1..=4.0).text("Rises (m)"));
                                        }
                                        Block::Flicker { name, amount, reach } => {
                                            ui.text_edit_singleline(name);
                                            ui.add(egui::Slider::new(amount, 0.0..=1.0).text("How much it follows"));
                                            ui.add(egui::Slider::new(reach, 0.5..=20.0).text("Lamps within (m)"));
                                        }
                                        Block::Output => {
                                            ui.label(egui::RichText::new("Wire blocks into its base colour, roughness and normal.").color(look::DIM));
                                        }
                                    }
                                });
                            });
                        }
                    }
                    // The preview and the Blocks list.
                    ui.vertical(|ui| {
                        ui.set_width(right_w);
                        let (pr, _) = ui.allocate_exact_size(egui::vec2(right_w, 240.0), egui::Sense::hover());
                        ui.painter().rect_filled(pr, egui::CornerRadius::same(12), egui::Color32::from_rgb(0x15, 0x13, 0x11));
                        match self.materials.as_ref().and_then(|m| m.picture.as_ref()) {
                            Some((_, id, size)) => {
                                let (tw, th) = (size[0] as f32, size[1] as f32);
                                let (ta, ra) = (tw / th.max(1.0), pr.width() / pr.height());
                                let uv = if ra > ta { let v = ta / ra; egui::Rect::from_min_max(egui::pos2(0.0, 0.5 - v / 2.0), egui::pos2(1.0, 0.5 + v / 2.0)) } else { let u = ra / ta; egui::Rect::from_min_max(egui::pos2(0.5 - u / 2.0, 0.0), egui::pos2(0.5 + u / 2.0, 1.0)) };
                                egui::Image::new(egui::load::SizedTexture::new(*id, pr.size())).uv(uv).corner_radius(12).paint_at(ui, pr);
                            }
                            None => {
                                ui.painter().text(pr.center(), egui::Align2::CENTER_CENTER, "Drawing the preview…", egui::FontId::proportional(12.5), look::DIM);
                            }
                        }
                        ui.add_space(10.0);
                        look::card().show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.set_width(right_w - 26.0);
                                ui.set_min_height(h - 290.0);
                                ui.label(egui::RichText::new("Blocks").strong().color(look::TEXT));
                                ui.add_space(4.0);
                                for (name, block, tip) in palette() {
                                    let enabled = block.is_some();
                                    let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 32.0), if enabled { egui::Sense::click() } else { egui::Sense::hover() });
                                    ui.painter().rect_filled(r, egui::CornerRadius::same(8), if resp.hovered() && enabled { look::RAISED } else { look::CARD });
                                    ui.painter().text(r.left_center() + egui::vec2(10.0, 0.0), egui::Align2::LEFT_CENTER, name, egui::FontId::proportional(13.0), if enabled { look::TEXT } else { look::FAINT });
                                    if resp.on_hover_text(tip).clicked() {
                                        add = block;
                                    }
                                    ui.add_space(4.0);
                                }
                                ui.add_space((ui.available_height() - 46.0).max(8.0));
                                // Claude is in the editor (View › Claude): the panel opens with the ask written, to finish and send
                                if ui.add(look::pill_button("Describe a look for Claude").min_size(egui::vec2(ui.available_width(), 34.0))).on_hover_text("Opens Claude with this surface type named: say how it should look").clicked() {
                                    describe = Some(format!("Make the surface type \"{}\" on the Material canvas look like: ", pane.name));
                                }
                            });
                        });
                    });
                });
                if let Some(b) = add {
                    let n = pane.canvas.nodes.len() as f32;
                    pane.picked = Some(pane.canvas.put(b, [30.0 + n * 20.0, 60.0 + n * 40.0 % 400.0]));
                }
            });
        }
        // The engine's preview: the material editor's, hidden, showing what the canvas makes on a wall.
        // (Not while the material editor itself is open: its preview stays its own.)
        if let (Ok(m), true) = (&compiled, self.materials.as_ref().is_none_or(|m| m.hidden)) {
            let preview = self.materials.get_or_insert_with(|| {
                let mut p = crate::material_pane::MaterialPane::new(&pane.folder);
                p.open = None;
                p
            });
            preview.hidden = true;
            preview.shape = crate::material_pane::Shape::Wall;
            preview.light = crate::material_pane::Light::Studio;
            preview.distance = 1.4;
            preview.live = false;
            let mut shown = m.clone();
            // Pictures are named from the materials folder; the preview reads them from there too.
            shown.canvas = None;
            preview.material = shown;
            preview.preview_folder = Some(pane.folder.clone());
        }
        if let Some(ask) = describe {
            let claude = self.claude.get_or_insert_with(crate::claude_pane::ClaudePane::default);
            claude.text = ask;
        }
        if close {
            if self.materials.as_ref().is_some_and(|m| m.hidden) {
                self.materials = None;
            }
        } else {
            self.matcanvas = Some(pane);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flicker_block_makes_the_surface_follow_flickering_lamps() {
        let mut c = Canvas::damp_wallpaper("../textures/wall.png");
        assert_eq!(c.compile(&MaterialFile::default()).unwrap().flicker_follow, 0.0, "steady without the block");
        let block = palette().into_iter().find(|(n, ..)| *n == "Flicker with nearby light").and_then(|(_, b, _)| b).expect("the block is in the list, not greyed");
        c.put(block, [30.0, 560.0]);
        let m = c.compile(&MaterialFile::default()).unwrap();
        assert!((m.flicker_follow - 0.8).abs() < 1e-6 && (m.flicker_reach - 4.0).abs() < 1e-6, "no wires needed: {} {}", m.flicker_follow, m.flicker_reach);
    }

    #[test]
    fn the_damp_wallpaper_compiles_into_a_material() {
        let c = Canvas::damp_wallpaper("../textures/wall.png");
        let m = c.compile(&MaterialFile::default()).unwrap();
        assert_eq!(m.texture.as_deref(), Some("../textures/wall.png"));
        assert!((m.damp - 0.45).abs() < 1e-6 && (m.damp_softness - 0.3).abs() < 1e-6 && (m.damp_height - 0.6).abs() < 1e-6);
        // Unwired: said in plain words.
        let mut broken = c.clone();
        broken.wires.retain(|w| w.input != 1);
        let problems = broken.compile(&MaterialFile::default()).unwrap_err();
        assert!(problems.iter().any(|p| p.contains("nothing saying where")), "{problems:?}");
        let out = c.nodes.iter().find(|n| matches!(n.block, Block::Output)).unwrap().id;
        assert!(c.clone().wire(out, 1, 0).is_err(), "nothing comes out of the output");
        // Saved as a material type, the blocks kept in it.
        let dir = std::env::temp_dir().join(format!("hearth-matcanvas-{}", std::process::id()));
        let pane = MatCanvasPane { name: "Damp wallpaper".into(), canvas: c.clone(), folder: dir.clone(), picked: None, wiring: None, said: None, thumbs: Default::default() };
        let path = pane.save().unwrap();
        assert!(path.ends_with("damp-wallpaper.material.json"));
        let back = MaterialFile::load(&path).unwrap();
        assert!((back.damp - 0.45).abs() < 1e-6);
        let kept: Canvas = serde_json::from_value(back.canvas.unwrap()).unwrap();
        assert_eq!(kept, c);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
