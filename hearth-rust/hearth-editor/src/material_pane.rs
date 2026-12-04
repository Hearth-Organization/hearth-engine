//! The material editor (HearthMaterialPane), as approved (Material): the material's name and whether it's saved,
//! Live in the level (the level shows the changes as they're made, before saving), Revert and Save; a big preview
//! drawn by the engine itself on a sphere, a wall or a cube, in the level's own light, a studio's or a dark zone's
//! (drag to turn, scroll to zoom); Surface (tint, roughness, metallic, normal strength, texture scale in metres), Wear
//! (yellowing, damp patches, fade where stains are), Cost on this computer (how heavy its shader is, its textures'
//! memory, how many things use it), and its textures (base colour, normal, roughness, glow) with Add a texture.
//! Material files are `name.material.json`; everything using one changes with it.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use glam::{Mat4, Quat, Vec3};
use hearth_game::materials::{MaterialCache, MaterialFile, UseMaterial};
use hearth_game::Primitive;
use hearth_render::{shapes, Camera, MeshId, Object, PointLight, Renderer, Scene, Sky, Sun};

use crate::look;
use crate::Editor;

/// What the preview shows the material on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Sphere,
    Wall,
    Cube,
}

/// The light the preview is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Light {
    /// The open level's own sun, sky and ambient light.
    Level,
    Studio,
    /// Nearly dark, with one warm lamp.
    Dark,
}

pub struct MaterialPane {
    pub open: Option<PathBuf>,
    pub material: MaterialFile,
    saved: MaterialFile,
    /// When the file was last read or written (it's read again when it changes and nothing here is unsaved).
    read_at: Option<SystemTime>,
    pub new_name: String,
    pub message: String,
    /// The level shows the changes before they're saved.
    pub live: bool,
    pub shape: Shape,
    pub light: Light,
    /// The preview's turn (degrees) and distance.
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    /// The preview's picture (drawn by the engine), its id here and size; the meshes it's drawn on.
    pub picture: Option<(wgpu::Texture, egui::TextureId, [u32; 2])>,
    meshes: Option<[MeshId; 3]>,
    /// Only the preview is used (the Material canvas's): no window, nothing saved.
    pub hidden: bool,
    /// Where the preview's pictures are named from, when it isn't the open file's folder.
    pub preview_folder: Option<PathBuf>,
    thumbs: std::collections::HashMap<PathBuf, Option<egui::TextureHandle>>,
}

pub fn list(folder: &Path) -> Vec<PathBuf> {
    let mut v: Vec<_> = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.to_string_lossy().ends_with(".material.json")).collect();
    v.sort();
    v
}

fn modified(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

/// "#E9D58C" for a linear colour.
pub fn hex(c: [f32; 4]) -> String {
    let g = |v: f32| (v.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0).round() as u8;
    format!("#{:02X}{:02X}{:02X}", g(c[0]), g(c[1]), g(c[2]))
}

/// How heavy the material is to draw: "Light", "Medium" or "Heavy" (pictures, bumps, damp patches, fading round
/// stains each add to it).
pub fn shader_cost(m: &MaterialFile) -> &'static str {
    let pictures = [&m.texture, &m.normal_map, &m.metal_rough_map, &m.emissive_map].iter().filter(|p| p.is_some()).count();
    let score = pictures + if m.damp > 0.0 { 2 } else { 0 } + if m.fade_under_stains { 2 } else { 0 } + if m.color[3] < 1.0 { 1 } else { 0 };
    match score {
        0..=2 => "Light",
        3..=5 => "Medium",
        _ => "Heavy",
    }
}

/// About how much memory its pictures take on the graphics card (with their smaller copies), in MB.
pub fn texture_memory_mb(m: &MaterialFile, dir: &Path) -> f32 {
    [&m.texture, &m.normal_map, &m.metal_rough_map, &m.emissive_map]
        .iter()
        .filter_map(|p| p.as_ref())
        .filter_map(|p| image::image_dimensions(dir.join(p)).ok())
        .map(|(w, h)| w as f32 * h as f32 * 4.0 * 1.333 / (1024.0 * 1024.0))
        .sum()
}

/// "laptop" when this computer has a battery, else "computer".
pub fn this_computer() -> &'static str {
    let battery = std::fs::read_dir("/sys/class/power_supply").into_iter().flatten().flatten().any(|e| e.file_name().to_string_lossy().starts_with("BAT"));
    if battery {
        "laptop"
    } else {
        "computer"
    }
}

impl MaterialPane {
    pub fn new(folder: &Path) -> MaterialPane {
        let mut p = MaterialPane {
            open: None,
            material: MaterialFile::default(),
            saved: MaterialFile::default(),
            read_at: None,
            new_name: "wallpaper".into(),
            message: String::new(),
            live: true,
            shape: Shape::Sphere,
            light: Light::Level,
            yaw: 0.0,
            pitch: 0.0,
            distance: 3.2,
            picture: None,
            meshes: None,
            hidden: false,
            preview_folder: None,
            thumbs: Default::default(),
        };
        if let Some(f) = list(folder).into_iter().next() {
            p.load(&f);
        }
        p
    }

    pub fn load(&mut self, f: &Path) {
        match MaterialFile::load(f) {
            Ok(m) => {
                self.saved = m.clone();
                self.material = m;
                self.open = Some(f.to_path_buf());
                self.read_at = modified(f);
                self.message.clear();
            }
            Err(e) => self.message = format!("{e} (it's left as it is)"),
        }
    }

    pub fn unsaved(&self) -> bool {
        self.material != self.saved
    }

    pub fn save(&mut self) -> Result<(), String> {
        let f = self.open.clone().ok_or("no material is open")?;
        self.material.save(&f)?;
        self.saved = self.material.clone();
        self.read_at = modified(&f);
        Ok(())
    }

    pub fn revert(&mut self) {
        self.material = self.saved.clone();
    }

    /// Read again when the file changed on disk and nothing here is unsaved.
    pub fn follow_file(&mut self) {
        let Some(f) = self.open.clone() else { return };
        if !self.unsaved() && modified(&f) != self.read_at {
            self.load(&f);
        }
    }

    pub fn name(&self) -> String {
        self.open.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().trim_end_matches(".material.json").to_string()).unwrap_or_else(|| "No material".into())
    }

    /// The preview's scene: the material on the shape, in the light picked (`level` gives the open level's).
    pub fn scene(&self, material: hearth_render::Material, level: &Scene) -> Option<Scene> {
        let meshes = self.meshes?;
        let turn = Quat::from_rotation_z(self.yaw.to_radians()) * Quat::from_rotation_x(self.pitch.to_radians());
        let (mesh, transform) = match self.shape {
            Shape::Sphere => (meshes[0], Mat4::from_quat(turn) * Mat4::from_scale(Vec3::splat(1.0))),
            // The wall stands facing the camera (the plane lies flat; stood up it faces -Y).
            Shape::Wall => (meshes[1], Mat4::from_quat(turn) * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2) * Mat4::from_scale(Vec3::splat(0.75))),
            Shape::Cube => (meshes[2], Mat4::from_quat(turn * Quat::from_rotation_z(0.6) * Quat::from_rotation_x(0.35)) * Mat4::from_scale(Vec3::splat(1.2))),
        };
        let mut s = Scene { camera: Camera { eye: Vec3::new(0.0, -self.distance, 0.25), target: Vec3::ZERO, fov: 45.0, near: 0.05, far: 100.0, ..Camera::default() }, clear: [0.03, 0.028, 0.026, 1.0], ..Scene::default() };
        s.objects.push(Object { mesh, transform, material });
        match self.light {
            Light::Level => {
                s.sun = level.sun;
                s.sky = level.sky;
                s.ambient = level.ambient;
                s.exposure = level.exposure;
                s.lights = level.lights.iter().take(2).map(|l| PointLight { position: Vec3::new(-1.5, -2.0, 1.8), ..*l }).collect();
            }
            Light::Studio => {
                s.sun = Some(Sun { direction: Vec3::new(0.6, 0.8, -0.7).normalize(), color: [1.0, 0.98, 0.95], intensity: 3.0 });
                s.sky = Some(Sky { zenith: [0.5, 0.5, 0.52], horizon: [0.45, 0.44, 0.42], ground: [0.12, 0.11, 0.1], ..Sky::default() });
                s.ambient = [0.35; 3];
                s.exposure = 1.0;
            }
            Light::Dark => {
                s.ambient = [0.015, 0.015, 0.02];
                s.exposure = 1.0;
                s.lights.push(PointLight { position: Vec3::new(-1.6, -1.8, 1.4), color: [1.0, 0.72, 0.42], intensity: 9.0, range: 8.0, spot: None, shadows: false, size: 0.2 });
            }
        }
        Some(s)
    }
}

impl Editor {
    /// Keeps the preview's picture the renderer's size (with the view's picture).
    pub fn sync_material_preview(&mut self, egui_renderer: &mut egui_wgpu::Renderer, renderer: &mut Renderer) {
        let Some(pane) = &mut self.materials else { return };
        if pane.meshes.is_none() {
            let made = (|| Ok::<_, String>([renderer.add_mesh(&shapes::sphere(48, 64))?, renderer.add_mesh(&shapes::plane(2.2))?, renderer.add_mesh(&shapes::cube())?]))();
            match made {
                Ok(m) => pane.meshes = Some(m),
                Err(e) => pane.message = format!("the preview can't be drawn: {e}"),
            }
        }
        let size = [renderer.width, renderer.height];
        match &pane.picture {
            Some((_, _, now)) if *now == size => {}
            Some((_, id, _)) => {
                let id = *id;
                let t = renderer.picture_copy_target(size[0], size[1]);
                egui_renderer.update_egui_texture_from_wgpu_texture(renderer.device(), &t.create_view(&wgpu::TextureViewDescriptor::default()), wgpu::FilterMode::Linear, id);
                pane.picture = Some((t, id, size));
            }
            None => {
                let t = renderer.picture_copy_target(size[0], size[1]);
                let id = egui_renderer.register_native_texture(renderer.device(), &t.create_view(&wgpu::TextureViewDescriptor::default()), wgpu::FilterMode::Linear);
                pane.picture = Some((t, id, size));
            }
        }
    }

    /// Before the level is drawn: the level shows the changes (Live), and the preview is drawn.
    pub fn material_frame(&mut self, renderer: &mut Renderer) {
        let live = self.materials.as_mut().and_then(|p| {
            p.follow_file();
            (p.live && !p.hidden && p.unsaved()).then(|| p.open.clone().map(|f| (f, p.material.clone()))).flatten()
        });
        let was_live = self.game.world.resource::<MaterialCache>().is_some_and(|c| c.live.is_some());
        if live.is_some() || was_live {
            if self.game.world.resource::<MaterialCache>().is_none() {
                self.game.world.insert_resource(MaterialCache::default());
            }
            if let Some(c) = self.game.world.resource_mut::<MaterialCache>() {
                c.live = live;
            }
            let notes = hearth_game::materials::apply(&mut self.game.world, renderer, &self.folder.clone());
            self.note_all(notes);
        }
        let Some(pane) = &self.materials else { return };
        let Some(target) = pane.picture.as_ref().map(|p| p.0.clone()) else { return };
        let dir = pane.preview_folder.clone().or_else(|| pane.open.as_ref().and_then(|p| p.parent()).map(Path::to_path_buf)).unwrap_or_else(|| self.folder.clone());
        let file = pane.material.clone();
        let mut notes = Vec::new();
        let mut cache = self.game.world.remove_resource::<MaterialCache>().unwrap_or_default();
        let material = cache.build(renderer, &dir, &file, &mut notes);
        self.game.world.insert_resource(cache);
        let Some(scene) = self.materials.as_ref().and_then(|p| p.scene(material, &self.scene)) else { return };
        match renderer.draw_offscreen(&scene) {
            Ok(()) => {
                renderer.copy_picture_to(&target);
            }
            Err(e) => self.note(e),
        }
        notes.sort();
        notes.dedup();
        self.note_all(notes);
    }

    pub(crate) fn material_box(&mut self, ui: &mut egui::Ui) {
        if self.materials.as_ref().is_none_or(|m| m.hidden) {
            return;
        }
        let mut close = false;
        egui::Window::new("Material").title_bar(false).default_size([1580.0, 880.0]).fade_in(false).show(ui.ctx(), |ui| {
            ui.set_min_size(egui::vec2(1100.0, 640.0));
            close = self.material_ui(ui);
        });
        if close {
            if let Some(m) = &mut self.materials {
                if m.unsaved() {
                    if let Err(e) = m.save() {
                        self.note(e);
                        return;
                    }
                }
            }
            self.materials = None;
        }
    }

    /// The window; true when it's closed.
    fn material_ui(&mut self, ui: &mut egui::Ui) -> bool {
        let folder = self.folder.clone();
        let picked = self.selected.filter(|&e| self.game.world.has::<hearth_game::Model>(e));
        let picked_prim = picked.and_then(|e| self.game.world.get::<Primitive>(e).copied());
        let level_name = self.path.as_ref().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "The level".into());
        // How many things in the level use it.
        let users = {
            let open = self.materials.as_ref().and_then(|p| p.open.clone());
            open.map(|f| self.game.world.query::<UseMaterial>().filter(|(_, u)| folder.join(&u.file) == f || Path::new(&u.file) == f).count()).unwrap_or(0)
        };
        let Some(pane) = &mut self.materials else { return true };
        let mut close = false;
        let mut pick = None;
        let mut use_it = false;
        let mut stop_using = false;
        // The top: the flame, its name (a menu: other materials, a new one, use it on the chosen thing), what it
        // is and whether it's saved; Live in the level, Revert, Save.
        ui.horizontal(|ui| {
            look::flame_tile(ui, 30.0);
            ui.vertical(|ui| {
                let name = ui.add(egui::Label::new(egui::RichText::new(pane.name()).strong().color(look::TEXT)).sense(egui::Sense::click())).on_hover_text("Other materials, a new one, or use it on the chosen thing");
                egui::Popup::menu(&name).show(|ui| {
                    for f in list(&folder) {
                        let n = f.file_name().map(|n| n.to_string_lossy().trim_end_matches(".material.json").to_string()).unwrap_or_default();
                        if ui.selectable_label(pane.open.as_deref() == Some(f.as_path()), n).clicked() {
                            pick = Some(f.clone());
                        }
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut pane.new_name).desired_width(130.0));
                        let from = if picked_prim.is_some() { "New, like the chosen thing" } else { "New material" };
                        if ui.button(from).clicked() {
                            let f = folder.join(format!("{}.material.json", pane.new_name.trim()));
                            if f.exists() {
                                pane.message = format!("{} is already there", f.display());
                            } else {
                                let m = match picked_prim {
                                    Some(p) => MaterialFile { color: p.color, metallic: p.metallic, roughness: p.roughness, emissive: p.emissive, ..Default::default() },
                                    None => MaterialFile::default(),
                                };
                                match m.save(&f) {
                                    Ok(()) => pick = Some(f),
                                    Err(e) => pane.message = e,
                                }
                            }
                        }
                    });
                    ui.separator();
                    if ui.add_enabled(picked.is_some(), egui::Button::new("Use on the chosen thing")).on_disabled_hover_text("Choose a thing in the level first").clicked() {
                        use_it = true;
                    }
                    if ui.add_enabled(picked.is_some(), egui::Button::new("The chosen thing's own colours again")).on_disabled_hover_text("Choose a thing in the level first").clicked() {
                        stop_using = true;
                    }
                });
                let state = if pane.open.is_none() { "nothing open" } else if pane.unsaved() { "unsaved changes" } else { "saved" };
                ui.label(egui::RichText::new(format!("Material · StandardPBR · {state}")).small().color(look::DIM));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(look::pill_button("Close")).on_hover_text("Saves it and closes").clicked() {
                    close = true;
                }
                if ui.add_enabled(pane.unsaved(), look::ember_button("Save")).on_hover_text("Everything using it changes").on_disabled_hover_text("Nothing to save").clicked() {
                    if let Err(e) = pane.save() {
                        pane.message = e;
                    }
                }
                if ui.add_enabled(pane.unsaved(), look::pill_button("Revert")).on_hover_text("Back to the saved material").on_disabled_hover_text("Nothing changed").clicked() {
                    pane.revert();
                }
                // Live in the level: on, the level shows the changes before they're saved.
                let words = if pane.live { "Live in the level" } else { "Only here until saved" };
                let g = ui.painter().layout_no_wrap(words.to_string(), egui::FontId::proportional(12.5), look::TEXT);
                let (r, resp) = ui.allocate_exact_size(g.size() + egui::vec2(36.0, 14.0), egui::Sense::click());
                ui.painter().rect_filled(r, egui::CornerRadius::same(14), if pane.live { egui::Color32::from_rgb(0x33, 0x1E, 0x14) } else { look::RAISED });
                ui.painter().circle_filled(r.left_center() + egui::vec2(14.0, 0.0), 3.5, if pane.live { look::EMBER } else { look::FAINT });
                ui.painter().galley(r.min + egui::vec2(26.0, 7.0), g, if pane.live { look::EMBER_TEXT } else { look::SOFT });
                if resp.on_hover_text(if pane.live { "The level shows the changes as you make them. Click to show only the saved material there." } else { "The level shows the saved material. Click to show the changes as you make them." }).clicked() {
                    pane.live = !pane.live;
                }
            });
        });
        if !pane.message.is_empty() {
            ui.label(egui::RichText::new(&pane.message).color(look::BAD));
        }
        ui.add_space(8.0);
        let h = ui.available_height().min(ui.ctx().content_rect().height() - 130.0).max(400.0);
        let side_w = 300.0;
        let left_w = (ui.available_width() - side_w - 12.0).max(400.0);
        let dir = pane.open.as_ref().and_then(|p| p.parent()).map(Path::to_path_buf).unwrap_or_else(|| folder.clone());
        let mut add_texture = None;
        let mut card_rects: Vec<(Option<u8>, egui::Rect)> = Vec::new();
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(left_w);
                // The preview, drawn by the engine.
                let card_h = 130.0;
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(left_w, h - card_h - 12.0), egui::Sense::click_and_drag());
                ui.painter().rect_filled(rect, egui::CornerRadius::same(12), egui::Color32::from_rgb(0x15, 0x13, 0x11));
                if let Some((_, id, size)) = &pane.picture {
                    // Shown without stretching: the middle of the picture, as wide as the space is.
                    let (tw, th) = (size[0] as f32, size[1] as f32);
                    let (ta, ra) = (tw / th.max(1.0), rect.width() / rect.height().max(1.0));
                    let uv = if ra > ta { let v = ta / ra; egui::Rect::from_min_max(egui::pos2(0.0, 0.5 - v / 2.0), egui::pos2(1.0, 0.5 + v / 2.0)) } else { let u = ra / ta; egui::Rect::from_min_max(egui::pos2(0.5 - u / 2.0, 0.0), egui::pos2(0.5 + u / 2.0, 1.0)) };
                    egui::Image::new(egui::load::SizedTexture::new(*id, rect.size())).uv(uv).corner_radius(12).paint_at(ui, rect);
                } else {
                    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "Drawing the preview…", egui::FontId::proportional(13.0), look::DIM);
                }
                if resp.dragged_by(egui::PointerButton::Primary) || resp.dragged_by(egui::PointerButton::Secondary) {
                    let d = resp.drag_delta();
                    pane.yaw += d.x * 0.4;
                    pane.pitch = (pane.pitch + d.y * 0.4).clamp(-80.0, 80.0);
                }
                if resp.hovered() {
                    let scroll = ui.input(|i| i.smooth_scroll_delta.y);
                    if scroll != 0.0 {
                        pane.distance = (pane.distance * (1.0 - scroll * 0.002)).clamp(1.6, 12.0);
                    }
                }
                // The shapes, top left; the lights, top right.
                let mut x = rect.left() + 14.0;
                for (shape, word) in [(Shape::Sphere, "Sphere"), (Shape::Wall, "Wall"), (Shape::Cube, "Cube")] {
                    let r = small_pill(ui, egui::pos2(x, rect.top() + 14.0), word, pane.shape == shape);
                    x = r.rect.right() + 6.0;
                    if r.clicked() {
                        pane.shape = shape;
                    }
                }
                let lights = [(Light::Level, format!("{level_name} lights")), (Light::Studio, "Studio".to_string()), (Light::Dark, "Dark zone".to_string())];
                let widths: f32 = lights.iter().map(|(_, w)| pill_w(ui, w) + 6.0).sum();
                let mut x = rect.right() - 14.0 - widths;
                for (light, word) in &lights {
                    let r = small_pill(ui, egui::pos2(x, rect.top() + 14.0), word, pane.light == *light);
                    x = r.rect.right() + 6.0;
                    if r.clicked() {
                        pane.light = *light;
                    }
                }
                ui.painter().text(rect.left_bottom() + egui::vec2(24.0, -26.0), egui::Align2::LEFT_CENTER, "Drag to turn · scroll to zoom", egui::FontId::monospace(11.5), look::SOFT);
                ui.add_space(12.0);
                // The textures.
                let slots: [(&str, u8); 4] = [("Base color", 0), ("Normal", 1), ("Roughness", 2), ("Glow", 3)];
                let used: Vec<(&str, u8, String)> = slots.iter().filter_map(|(n, k)| slot(&pane.material, *k).map(|f| (*n, *k, f))).collect();
                let cards = used.len() + 1;
                let cw = ((left_w - 10.0 * (cards as f32 - 1.0)) / cards.max(4) as f32).min((left_w - 30.0) / 4.0);
                ui.horizontal(|ui| {
                    for (name, k, file) in &used {
                        let (r, resp) = ui.allocate_exact_size(egui::vec2(cw, card_h), egui::Sense::click());
                        card_rects.push((Some(*k), r));
                        ui.painter().rect_filled(r, egui::CornerRadius::same(10), look::CARD);
                        ui.painter().rect_stroke(r, egui::CornerRadius::same(10), egui::Stroke::new(1.0, look::LINE), egui::StrokeKind::Inside);
                        let pic = egui::Rect::from_min_size(r.min + egui::vec2(10.0, 10.0), egui::vec2(cw - 20.0, 70.0));
                        let path = dir.join(file);
                        let tex = pane.thumbs.entry(path.clone()).or_insert_with(|| crate::files::thumbnail(&path, 256).map(|img| ui.ctx().load_texture(file.clone(), img, egui::TextureOptions::LINEAR)));
                        match tex {
                            Some(t) => {
                                egui::Image::new(egui::load::SizedTexture::new(t.id(), pic.size())).corner_radius(6).paint_at(ui, pic);
                            }
                            None => {
                                ui.painter().rect_filled(pic, egui::CornerRadius::same(6), look::RAISED);
                                ui.painter().text(pic.center(), egui::Align2::CENTER_CENTER, "Can't be read", egui::FontId::proportional(11.0), look::BAD);
                            }
                        }
                        ui.painter().text(egui::pos2(r.left() + 10.0, pic.bottom() + 16.0), egui::Align2::LEFT_CENTER, *name, egui::FontId::proportional(13.0), look::TEXT);
                        let stem = Path::new(file).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                        ui.painter().text(egui::pos2(r.left() + 10.0, pic.bottom() + 32.0), egui::Align2::LEFT_CENTER, stem, egui::FontId::proportional(11.0), look::DIM);
                        let resp = resp.on_hover_text(format!("{file}: click for another picture, right-click to take it off"));
                        if resp.clicked() {
                            add_texture = Some(Some(*k));
                        }
                        resp.context_menu(|ui| {
                            if ui.button("Another picture…").clicked() {
                                add_texture = Some(Some(*k));
                                ui.close();
                            }
                            if ui.button("Take it off").clicked() {
                                set_slot(&mut pane.material, *k, None);
                                ui.close();
                            }
                        });
                    }
                    // Add a texture: the first empty slot (or pick which).
                    let free: Vec<(&str, u8)> = slots.iter().filter(|(_, k)| slot(&pane.material, *k).is_none()).copied().collect();
                    let (r, resp) = ui.allocate_exact_size(egui::vec2(cw, card_h), if free.is_empty() { egui::Sense::hover() } else { egui::Sense::click() });
                    card_rects.push((None, r));
                    let dash = egui::Stroke::new(1.0, if resp.hovered() && !free.is_empty() { look::SOFT } else { look::LINE });
                    ui.painter().add(egui::Shape::dashed_line(&[r.left_top() + egui::vec2(10.0, 0.0), r.right_top() - egui::vec2(10.0, 0.0), r.right_bottom() - egui::vec2(10.0, 0.0), r.left_bottom() + egui::vec2(10.0, 0.0), r.left_top() + egui::vec2(10.0, 0.0)], dash, 4.0, 3.0));
                    ui.painter().line_segment([r.left_top() + egui::vec2(0.0, 10.0), r.left_bottom() - egui::vec2(0.0, 10.0)], dash);
                    ui.painter().line_segment([r.right_top() + egui::vec2(0.0, 10.0), r.right_bottom() - egui::vec2(0.0, 10.0)], dash);
                    let c = if free.is_empty() { look::FAINT } else { look::SOFT };
                    ui.painter().text(r.center() - egui::vec2(0.0, 12.0), egui::Align2::CENTER_CENTER, "+", egui::FontId::proportional(20.0), c);
                    ui.painter().text(r.center() + egui::vec2(0.0, 12.0), egui::Align2::CENTER_CENTER, "Add a texture", egui::FontId::proportional(13.0), c);
                    let resp = if free.is_empty() { resp.on_hover_text("Every slot has a picture: click one to change it") } else { resp.on_hover_text(format!("A picture for its {}", free[0].0.to_lowercase())) };
                    if resp.clicked() {
                        add_texture = Some(None);
                    }
                });
            });
            // Surface, Wear, Cost.
            ui.vertical(|ui| {
                ui.set_width(side_w);
                let m = &mut pane.material;
                look::card().show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(side_w - 26.0);
                        ui.label(egui::RichText::new("Surface").strong().color(look::TEXT));
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("Tint").color(look::SOFT));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(egui::RichText::new(hex(m.color)).monospace().color(look::TEXT));
                                let mut rgb = [m.color[0], m.color[1], m.color[2]];
                                if ui.color_edit_button_rgb(&mut rgb).on_hover_text("The material's colour (multiplies its base colour picture)").changed() {
                                    m.color = [rgb[0], rgb[1], rgb[2], m.color[3]];
                                }
                            });
                        });
                        slider(ui, "Roughness", &mut m.roughness, 0.0..=1.0, |v| format!("{v:.2}"));
                        slider(ui, "Metallic", &mut m.metallic, 0.0..=1.0, |v| format!("{v:.2}"));
                        slider(ui, "Normal strength", &mut m.normal_strength, 0.0..=2.0, |v| format!("{v:.2}"));
                        slider(ui, "Texture scale", &mut m.texture_scale, 0.0..=5.0, |v| if v <= 0.0 { "model's".into() } else { format!("{v:.1} m") });
                    });
                });
                ui.add_space(8.0);
                look::card().show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(side_w - 26.0);
                        ui.label(egui::RichText::new("Wear").strong().color(look::TEXT));
                        ui.add_space(6.0);
                        slider(ui, "Yellowing", &mut m.yellowing, 0.0..=1.0, |v| format!("{v:.2}"));
                        slider(ui, "Damp patches", &mut m.damp, 0.0..=1.0, |v| format!("{v:.2}"));
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("Fade where stains are").color(look::SOFT));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| crate::package_pane::toggle(ui, &mut m.fade_under_stains).on_hover_text("Paler round the level's stains, as old paper fades round a mark"));
                        });
                    });
                });
                ui.add_space(8.0);
                look::card().show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(side_w - 26.0);
                        ui.set_min_height((h - 470.0).max(110.0));
                        ui.label(egui::RichText::new(format!("Cost on this {}", this_computer())).strong().color(look::TEXT));
                        ui.add_space(6.0);
                        let cost = shader_cost(m);
                        let colour = match cost {
                            "Light" => look::GOOD_TEXT,
                            "Medium" => look::EMBER_TEXT,
                            _ => look::BAD,
                        };
                        for (what, value, c) in [("Shader", cost.to_string(), colour), ("Texture memory", format!("{:.0} MB", texture_memory_mb(m, &dir).abs()), look::SOFT), ("Used on screen", format!("{users} {}", if users == 1 { "thing" } else { "things" }), look::SOFT)] {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(what).color(look::DIM));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(egui::RichText::new(value).color(c)));
                            });
                        }
                    });
                });
            });
        });
        // A picture dropped on a texture card (or anywhere: the first empty slot).
        let (dropped, at) = ui.ctx().input(|i| (i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect::<Vec<PathBuf>>(), i.pointer.hover_pos()));
        if let Some(f) = dropped.into_iter().find(|f| crate::files::Kind::of(f) == Some(crate::files::Kind::Picture)) {
            let on = at.and_then(|p| card_rects.iter().find(|(_, r)| r.contains(p)).map(|(k, _)| *k)).flatten();
            if let Some(k) = on.or_else(|| [0u8, 1, 2, 3].into_iter().find(|k| slot(&pane.material, *k).is_none())) {
                set_slot(&mut pane.material, k, Some(relative_to(&dir, &f)));
            }
        }
        // A picture for a slot (the file picker).
        if let Some(which) = add_texture {
            let k = which.or_else(|| [0u8, 1, 2, 3].into_iter().find(|k| slot(&pane.material, *k).is_none()));
            if let Some(k) = k {
                match crate::import_pane::pick_files() {
                    Ok(files) => {
                        if let Some(f) = files.into_iter().next() {
                            let rel = relative_to(&dir, &f);
                            set_slot(&mut pane.material, k, Some(rel));
                        }
                    }
                    Err(e) => pane.message = e,
                }
            }
        }
        if let Some(f) = pick {
            if pane.unsaved() {
                if let Err(e) = pane.save() {
                    pane.message = e;
                    return close;
                }
            }
            pane.load(&f);
        }
        let file = pane.open.clone();
        if let (true, Some(e), Some(f)) = (use_it, picked, file) {
            if let Err(err) = self.materials.as_mut().map(|p| p.save()).unwrap_or(Ok(())) {
                self.note(err);
            }
            let rel = f.strip_prefix(&folder).map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|_| f.to_string_lossy().into_owned());
            self.game.world.insert(e, UseMaterial { file: rel });
            self.changed();
        }
        if let (true, Some(e)) = (stop_using, picked) {
            self.game.world.remove::<UseMaterial>(e);
            if let Some(p) = self.game.world.get::<Primitive>(e).copied() {
                if let Some(m) = self.game.world.get_mut::<hearth_game::Model>(e) {
                    m.material = p.material();
                }
            }
            self.changed();
        }
        close
    }
}

/// The picture in a slot (0 base colour, 1 normal, 2 roughness and metal, 3 glow).
fn slot(m: &MaterialFile, k: u8) -> Option<String> {
    match k {
        0 => m.texture.clone(),
        1 => m.normal_map.clone(),
        2 => m.metal_rough_map.clone(),
        _ => m.emissive_map.clone(),
    }
}

fn set_slot(m: &mut MaterialFile, k: u8, v: Option<String>) {
    match k {
        0 => m.texture = v,
        1 => m.normal_map = v,
        2 => m.metal_rough_map = v,
        _ => m.emissive_map = v,
    }
}

/// `to` named from the folder `from` ("../textures/wall.png"), or its whole path when they share nothing.
pub fn relative_to(from: &Path, to: &Path) -> String {
    let a: Vec<_> = from.components().collect();
    let b: Vec<_> = to.components().collect();
    let common = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    if common == 0 {
        return to.to_string_lossy().into_owned();
    }
    let mut out: Vec<String> = std::iter::repeat_n("..".to_string(), a.len() - common).collect();
    out.extend(b[common..].iter().map(|c| c.as_os_str().to_string_lossy().into_owned()));
    out.join("/")
}

fn pill_w(ui: &egui::Ui, text: &str) -> f32 {
    ui.painter().layout_no_wrap(text.to_string(), egui::FontId::proportional(12.5), look::TEXT).size().x + 22.0
}

fn small_pill(ui: &egui::Ui, at: egui::Pos2, text: &str, on: bool) -> egui::Response {
    let r = egui::Rect::from_min_size(at, egui::vec2(pill_w(ui, text), 26.0));
    let resp = ui.interact(r, ui.scope_id().with(("material pill", text.to_string())), egui::Sense::click());
    let fill = if on { look::TEXT } else if resp.hovered() { look::RAISED } else { egui::Color32::TRANSPARENT };
    ui.painter().rect_filled(r, egui::CornerRadius::same(13), fill);
    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(12.5), if on { look::ON_EMBER } else { look::TEXT });
    resp
}

/// A setting with its value in a chip on the right and an ember slider under it (as approved).
fn slider(ui: &mut egui::Ui, name: &str, v: &mut f32, range: std::ops::RangeInclusive<f32>, show: impl Fn(f32) -> String) {
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(name).color(look::SOFT));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let g = ui.painter().layout_no_wrap(show(*v), egui::FontId::monospace(11.5), look::TEXT);
            let (r, _) = ui.allocate_exact_size(g.size() + egui::vec2(14.0, 6.0), egui::Sense::hover());
            ui.painter().rect_filled(r, egui::CornerRadius::same(5), look::RAISED);
            ui.painter().galley(r.min + egui::vec2(7.0, 3.0), g, look::TEXT);
        });
    });
    let w = ui.available_width();
    ui.spacing_mut().slider_width = w;
    ui.add(egui::Slider::new(v, range).show_value(false).trailing_fill(true));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_material_costs_and_its_colour_and_pictures() {
        assert_eq!(hex([1.0, 0.0, 0.0, 1.0]), "#FF0000");
        let plain = MaterialFile::default();
        assert_eq!(shader_cost(&plain), "Light");
        let heavy = MaterialFile { texture: Some("a.png".into()), normal_map: Some("n.png".into()), metal_rough_map: Some("r.png".into()), damp: 0.3, fade_under_stains: true, ..Default::default() };
        assert_eq!(shader_cost(&heavy), "Heavy");
        let dir = std::env::temp_dir().join(format!("hearth-mat-pane-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("textures")).unwrap();
        image::RgbaImage::new(512, 512).save(dir.join("textures/a.png")).unwrap();
        let m = MaterialFile { texture: Some("textures/a.png".into()), ..Default::default() };
        assert!((texture_memory_mb(&m, &dir) - 1.33).abs() < 0.05);
        assert_eq!(relative_to(&dir.join("materials"), &dir.join("textures/a.png")), "../textures/a.png");
        // Revert, and a file changed on disk is read again when nothing here is unsaved.
        let f = dir.join("wall.material.json");
        MaterialFile::default().save(&f).unwrap();
        let mut p = MaterialPane::new(&dir);
        assert_eq!(p.open.as_deref(), Some(f.as_path()));
        p.material.roughness = 0.9;
        assert!(p.unsaved());
        p.revert();
        assert!(!p.unsaved());
        std::thread::sleep(std::time::Duration::from_millis(1100));
        MaterialFile { roughness: 0.1, ..Default::default() }.save(&f).unwrap();
        p.follow_file();
        assert_eq!(p.material.roughness, 0.1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
