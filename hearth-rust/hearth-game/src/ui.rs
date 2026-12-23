//! The game's own interface, drawn over the 3D view each frame: HUDs (health, sanity, ammo, a crosshair, prompts)
//! and menus. Each layer is a function given the frame's egui `Ui` and the world. When a menu wants the mouse or
//! keyboard, the game's controls don't get those clicks and keys.

use hearth_world::World;

pub type Layer = Box<dyn FnMut(&mut egui::Ui, &mut World)>;

/// Whether the mouse pointer is free (shown, for menus) or held by the game (hidden, for looking around).
/// A world resource: set `free` to open a menu, clear it to go back to playing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pointer {
    pub free: bool,
}

/// Paints egui's output with wgpu, onto `target` (over what's already there).
#[allow(clippy::too_many_arguments)]
pub fn paint(r: &mut egui_wgpu::Renderer, ctx: &egui::Context, full: egui::FullOutput, size: [u32; 2], device: &wgpu::Device, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView) {
    let egui::FullOutput { shapes, mut textures_delta, pixels_per_point, .. } = full;
    let jobs = ctx.tessellate(shapes, pixels_per_point);
    for (id, deltas) in textures_delta.set.drain() {
        for delta in &deltas {
            r.update_texture(device, queue, id, delta);
        }
    }
    let screen = egui_wgpu::ScreenDescriptor { size_in_pixels: size, pixels_per_point };
    let extra = r.update_buffers(device, queue, encoder, &jobs, &screen);
    queue.submit(extra);
    {
        let mut pass = encoder
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("interface"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
                multiview_mask: None,
            })
            .forget_lifetime();
        r.render(&mut pass, &jobs, &screen);
    }
    for id in textures_delta.free.drain() {
        r.free_texture(&id);
    }
}

/// Runs every layer for one frame.
pub fn run_layers(ctx: &egui::Context, raw: egui::RawInput, layers: &mut [(String, Layer)], world: &mut World) -> egui::FullOutput {
    ctx.run_ui(raw, |ui| {
        for (_, f) in layers.iter_mut() {
            f(ui, world);
        }
    })
}

/// Ready-made HUD pieces.
pub mod hud {
    /// A labelled bar (health, sanity, stamina), 0 to 1.
    pub fn bar(ui: &mut egui::Ui, label: &str, value: f32, colour: egui::Color32) {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(220.0, 16.0), egui::Sense::hover());
        let p = ui.painter();
        p.rect_filled(rect, 3.0, egui::Color32::from_black_alpha(140));
        let mut full = rect.shrink(2.0);
        full.set_width(full.width() * value.clamp(0.0, 1.0));
        p.rect_filled(full, 2.0, colour);
        p.text(rect.left_center() + egui::vec2(6.0, 0.0), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(11.0), egui::Color32::WHITE);
    }

    /// A small cross in the middle of the screen.
    pub fn crosshair(ui: &mut egui::Ui) {
        let c = ui.max_rect().center();
        let p = ui.painter();
        let s = egui::Stroke::new(1.5, egui::Color32::from_white_alpha(200));
        for (a, b) in [(egui::vec2(-9.0, 0.0), egui::vec2(-3.0, 0.0)), (egui::vec2(3.0, 0.0), egui::vec2(9.0, 0.0)), (egui::vec2(0.0, -9.0), egui::vec2(0.0, -3.0)), (egui::vec2(0.0, 3.0), egui::vec2(0.0, 9.0))] {
            p.line_segment([c + a, c + b], s);
        }
    }

    /// A prompt under the crosshair: "[E] Open".
    pub fn prompt(ui: &mut egui::Ui, key: &str, what: &str) {
        let c = ui.max_rect().center() + egui::vec2(0.0, 48.0);
        ui.painter().text(c, egui::Align2::CENTER_TOP, format!("[{key}] {what}"), egui::FontId::proportional(16.0), egui::Color32::WHITE);
    }
}

/// Draws the game (its 3D view and interface) into a picture without a window: for tests and screenshots.
pub fn screenshot(game: &mut crate::Game, renderer: &mut hearth_render::Renderer, frames: u32) -> Result<Vec<u8>, String> {
    Shooter::new(renderer).shoot(game, renderer, frames)
}

/// Takes many pictures of the game without a window (a film), keeping its drawing things between them, so each
/// picture doesn't make new ones.
pub struct Shooter {
    ctx: egui::Context,
    egui_r: egui_wgpu::Renderer,
    target: wgpu::Texture,
    view: wgpu::TextureView,
    picture_id: egui::TextureId,
    scene: hearth_render::Scene,
    size: [u32; 2],
}

impl Shooter {
    pub fn new(renderer: &mut hearth_render::Renderer) -> Shooter {
        let size = [renderer.width, renderer.height];
        let ctx = egui::Context::default();
        let format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let mut egui_r = egui_wgpu::Renderer::new(renderer.device(), format, egui_wgpu::RendererOptions::default());
        let target = renderer.device().create_texture(&wgpu::TextureDescriptor {
            label: Some("game screenshot"),
            size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = target.create_view(&Default::default());
        let picture = hearth_render::Renderer::interface_view(renderer.picture());
        let picture_id = egui_r.register_native_texture(renderer.device(), &picture, wgpu::FilterMode::Linear);
        Shooter { ctx, egui_r, target, view, picture_id, scene: hearth_render::Scene::default(), size }
    }

    /// Draws `frames` frames and gives the last one's picture (RGBA rows, top first).
    pub fn shoot(&mut self, game: &mut crate::Game, renderer: &mut hearth_render::Renderer, frames: u32) -> Result<Vec<u8>, String> {
        let size = self.size;
        for _ in 0..frames.max(1) {
            crate::view::RendererJobs::run(&mut game.world, renderer);
            game.world.update_transforms();
            crate::extract(&game.world, &mut self.scene);
            renderer.draw_offscreen(&self.scene)?;
            let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(size[0] as f32, size[1] as f32))), ..Default::default() };
            let layers = &mut game.ui;
            let world = &mut game.world;
            let picture_id = self.picture_id;
            let full = self.ctx.run_ui(raw, |ui| {
                // The 3D view behind everything (a window shows it directly).
                ui.painter().image(picture_id, ui.max_rect(), egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
                for (_, f) in layers.iter_mut() {
                    f(ui, world);
                }
            });
            let mut encoder = renderer.device().create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("game screenshot") });
            paint(&mut self.egui_r, &self.ctx, full, size, renderer.device(), renderer.queue(), &mut encoder, &self.view);
            renderer.queue().submit(Some(encoder.finish()));
        }
        renderer.read_rgba(&self.target)
    }
}

#[cfg(test)]
mod shooter_tests {
    /// A picture with the interface over it has the same colours as the picture alone (it came out far too dark once:
    /// made linear twice).
    #[test]
    fn a_screenshot_keeps_the_scenes_colours() {
        let Ok(mut r) = hearth_render::Renderer::headless(64, 64) else { return };
        let mut game = crate::Game::new("colours");
        if let Some(env) = game.world.resource_mut::<crate::Environment>() {
            env.sky = None;
            env.clear = [0.5, 0.2, 0.05, 1.0];
        }
        let mut shooter = super::Shooter::new(&mut r);
        let shot = shooter.shoot(&mut game, &mut r, 2).unwrap();
        let t = r.picture();
        let alone = r.read_rgba(t).unwrap();
        let at = (32 * 64 + 32) * 4;
        for k in 0..3 {
            assert!((i32::from(shot[at + k]) - i32::from(alone[at + k])).abs() <= 2, "{:?} should be {:?}", &shot[at..at + 3], &alone[at..at + 3]);
        }
    }
}
