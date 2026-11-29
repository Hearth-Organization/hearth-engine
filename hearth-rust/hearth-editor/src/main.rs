//! The Hearth Editor's window. `hearth-editor [level.json]`

use std::sync::Arc;
use std::time::Instant;

use hearth_editor::{paint, Editor};
use hearth_render::Renderer;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop, OwnedDisplayHandle};
use winit::window::{Window, WindowId};

struct App {
    display: OwnedDisplayHandle,
    open: Option<std::path::PathBuf>,
    window: Option<Arc<Window>>,
    renderer: Option<Renderer>,
    editor: Option<Editor>,
    egui_state: Option<egui_winit::State>,
    egui_renderer: Option<egui_wgpu::Renderer>,
    ctx: egui::Context,
    last: Instant,
    failed: Option<String>,
    vsync: Option<bool>,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes().with_title("Hearth Editor").with_inner_size(LogicalSize::new(1600.0, 960.0)).with_maximized(true);
        let window = match event_loop.create_window(attrs) {
            Ok(w) => Arc::new(w),
            Err(e) => {
                self.failed = Some(format!("the window wouldn't open: {e}"));
                return event_loop.exit();
            }
        };
        let size = window.inner_size();
        let mut renderer = match Renderer::for_window(self.display.clone(), window.clone(), size.width.max(1), size.height.max(1)) {
            Ok(r) => r,
            Err(e) => {
                self.failed = Some(e);
                return event_loop.exit();
            }
        };
        let Some(format) = renderer.window_format() else { return };
        let egui_renderer = egui_wgpu::Renderer::new(renderer.device(), format, egui_wgpu::RendererOptions::default());
        let state = egui_winit::State::new(self.ctx.clone(), egui::ViewportId::ROOT, &window, Some(window.scale_factor() as f32), None, Some(renderer.device().limits().max_texture_dimension_2d as usize));
        hearth_editor::crash::set_about(format!("Graphics: {} ({})", renderer.adapter_name, renderer.ray_tracing_note));
        let mut editor = Editor::new(&mut renderer);
        editor.crash_report = hearth_editor::crash::unseen(&hearth_editor::crash::default_dir());
        editor.show_welcome = !editor.settings.values.welcomed;
        let last = editor.settings.values.recent.first().filter(|_| editor.settings.values.open_last_level).map(std::path::PathBuf::from).filter(|p| p.exists());
        // The Hub first, unless a level was named when the editor was started.
        editor.show_hub = self.open.is_none();
        if let Some(path) = self.open.take().or(last) {
            if let Err(e) = editor.open(&path, &mut renderer) {
                editor.note(e);
            }
        }
        self.renderer = Some(renderer);
        self.editor = Some(editor);
        self.egui_state = Some(state);
        self.egui_renderer = Some(egui_renderer);
        self.last = Instant::now();
        window.request_redraw();
        self.window = Some(window);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let (Some(window), Some(state)) = (&self.window, &mut self.egui_state) else { return };
        let response = state.on_window_event(window, &event);
        if response.repaint {
            window.request_redraw();
        }
        match event {
            WindowEvent::CloseRequested => {
                if self.editor.as_ref().is_some_and(|e| e.unsaved) {
                    eprintln!("closing with changes that weren't saved");
                }
                event_loop.exit();
            }
            WindowEvent::Resized(size) => {
                // The window's size; the 3D view follows its panel.
                if let Some(r) = &mut self.renderer {
                    r.resize_window(size.width.max(1), size.height.max(1));
                }
            }
            WindowEvent::RedrawRequested => self.frame(),
            _ => {}
        }
    }
}

impl App {
    fn frame(&mut self) {
        let (Some(window), Some(state), Some(renderer), Some(editor), Some(egui_r)) = (&self.window, &mut self.egui_state, &mut self.renderer, &mut self.editor, &mut self.egui_renderer) else { return };
        let now = Instant::now();
        let dt = (now - self.last).as_secs_f32().min(0.25);
        self.last = now;
        // The editor's settings: text size and vsync follow them as soon as they change.
        let (scale, vsync) = (editor.settings.values.ui_scale.clamp(0.5, 3.0), editor.settings.values.vsync);
        if self.ctx.zoom_factor() != scale {
            self.ctx.set_zoom_factor(scale);
        }
        if self.vsync != Some(vsync) {
            renderer.set_vsync(vsync);
            self.vsync = Some(vsync);
        }
        editor.sync_view_texture(egui_r, renderer);
        let input = state.take_egui_input(window);
        let mut full = self.ctx.run_ui(input, |ui| editor.ui(ui, renderer));
        state.handle_platform_output(window, std::mem::take(&mut full.platform_output));
        editor.frame(renderer, dt);
        let size = window.inner_size();
        let ctx = self.ctx.clone();
        let shown = renderer.present_with(false, |device, queue, encoder, target| {
            paint::paint(egui_r, &ctx, full, [size.width.max(1), size.height.max(1)], device, queue, encoder, target);
        });
        if let Err(e) = shown {
            editor.note(e);
        }
        window.request_redraw();
    }
}

fn main() {
    hearth_editor::crash::install(&hearth_editor::crash::default_dir());
    let open = std::env::args().nth(1).map(std::path::PathBuf::from);
    let event_loop = match EventLoop::new() {
        Ok(l) => l,
        Err(e) => {
            eprintln!("can't open windows here: {e}");
            std::process::exit(1);
        }
    };
    let mut app = App {
        display: event_loop.owned_display_handle(),
        open,
        window: None,
        renderer: None,
        editor: None,
        egui_state: None,
        egui_renderer: None,
        ctx: egui::Context::default(),
        last: Instant::now(),
        failed: None,
        vsync: None,
    };
    if let Err(e) = event_loop.run_app(&mut app) {
        eprintln!("the window stopped: {e}");
        std::process::exit(1);
    }
    if let Some(e) = app.failed {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
