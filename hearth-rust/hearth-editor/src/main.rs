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
    /// Starting: the splash, drawn between each real step.
    startup: Option<hearth_editor::splash::Startup>,
    /// Controllers, for moving about the panels (`hearth_editor::pad`).
    pads: hearth_editor::pad::Pads,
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
        let renderer = match Renderer::for_window(self.display.clone(), window.clone(), size.width.max(1), size.height.max(1)) {
            Ok(r) => r,
            Err(e) => {
                self.failed = Some(e);
                return event_loop.exit();
            }
        };
        let Some(format) = renderer.window_format() else { return };
        let egui_renderer = egui_wgpu::Renderer::new(renderer.device(), format, egui_wgpu::RendererOptions::default());
        let state = egui_winit::State::new(self.ctx.clone(), egui::ViewportId::ROOT, &window, Some(window.scale_factor() as f32), None, Some(renderer.device().limits().max_texture_dimension_2d as usize));
        hearth_editor::crash::set_graphics(format!("Graphics: {} ({})", renderer.adapter_name, renderer.ray_tracing_note));
        // The rest happens a step at a time, with the splash drawn between them (`startup_step`).
        self.startup = Some(hearth_editor::splash::Startup::new(&hearth_editor::splash::project_of(self.open.as_deref())));
        self.renderer = Some(renderer);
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
                // Changes that aren't saved: Save first (Save, Don't save or Cancel) before it closes.
                match (&mut self.editor, &mut self.renderer) {
                    (Some(e), Some(r)) if e.unsaved && !e.is_playing() => e.after_saving(hearth_editor::level_dialogs::Then::Quit, r),
                    _ => event_loop.exit(),
                }
            }
            WindowEvent::Resized(size) => {
                // The window's size; the 3D view follows its panel.
                if let Some(r) = &mut self.renderer {
                    r.resize_window(size.width.max(1), size.height.max(1));
                }
            }
            WindowEvent::RedrawRequested => {
                self.frame();
                if self.editor.as_ref().is_some_and(|e| e.wants_quit) {
                    event_loop.exit();
                }
            }
            WindowEvent::Focused(true) => window.request_redraw(),
            _ => {}
        }
    }
}

impl App {
    /// One step of starting: draws the splash, then does the next real step.
    fn startup_step(&mut self) {
        let (Some(window), Some(state), Some(renderer), Some(egui_r), Some(s)) = (&self.window, &mut self.egui_state, &mut self.renderer, &mut self.egui_renderer, &mut self.startup) else { return };
        let input = state.take_egui_input(window);
        let shown = s.clone();
        let mut full = self.ctx.run_ui(input, |ui| hearth_editor::splash::show(ui, &shown));
        state.handle_platform_output(window, std::mem::take(&mut full.platform_output));
        let size = window.inner_size();
        let ctx = self.ctx.clone();
        let _ = renderer.present_with(false, |device, queue, encoder, target| {
            paint::paint(egui_r, &ctx, full, [size.width.max(1), size.height.max(1)], device, queue, encoder, target);
        });
        match s.done {
            1 => {
                let mut editor = Editor::new(renderer);
                editor.crash_report = hearth_editor::crash::unseen(&hearth_editor::crash::default_dir());
                editor.show_welcome = !editor.settings.values.welcomed;
                // The Hub first, unless a level was named when the editor was started.
                editor.show_hub = self.open.is_none();
                if s.project.is_empty() {
                    let last = editor.settings.values.recent.first().filter(|_| editor.settings.values.open_last_level).map(std::path::PathBuf::from);
                    s.project = hearth_editor::splash::project_of(last.as_deref());
                }
                self.editor = Some(editor);
            }
            2 => {
                if let Some(editor) = &mut self.editor {
                    let last = editor.settings.values.recent.first().filter(|_| editor.settings.values.open_last_level).map(std::path::PathBuf::from).filter(|p| p.exists());
                    if let Some(path) = self.open.take().or(last) {
                        if let Err(e) = editor.open(&path, renderer) {
                            editor.note(e);
                        }
                    }
                }
            }
            _ => {}
        }
        s.done += 1;
        if s.done >= s.steps.len() {
            self.startup = None;
            self.last = Instant::now();
        }
        window.request_redraw();
    }

    fn frame(&mut self) {
        if self.startup.is_some() {
            return self.startup_step();
        }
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
        let mut input = state.take_egui_input(window);
        // A controller moves about the panels (not while playing: the game has it then).
        let pad = self.pads.events();
        if !editor.is_playing() {
            input.events.extend(pad);
        }
        let mut full = self.ctx.run_ui(input, |ui| editor.ui(ui, renderer));
        state.handle_platform_output(window, std::mem::take(&mut full.platform_output));
        // Settings › Performance › Pause the viewport when the editor isn't in front: the level isn't drawn or
        // stepped then (the panels still answer, a few times a second).
        let paused = editor.settings.values.pause_unfocused && !window.has_focus() && !editor.is_playing();
        if !paused {
            editor.frame(renderer, dt);
        }
        let size = window.inner_size();
        let ctx = self.ctx.clone();
        let shown = renderer.present_with(false, |device, queue, encoder, target| {
            paint::paint(egui_r, &ctx, full, [size.width.max(1), size.height.max(1)], device, queue, encoder, target);
        });
        if let Err(e) = shown {
            editor.note(e);
        }
        // Settings › Performance › Most frames a second (0: as many as the screen shows).
        let cap = editor.settings.values.fps_cap;
        let shortest = if paused { std::time::Duration::from_millis(200) } else if cap > 0 { std::time::Duration::from_secs_f64(1.0 / cap as f64) } else { std::time::Duration::ZERO };
        let took = now.elapsed();
        if took < shortest {
            std::thread::sleep(shortest - took);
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
    let ctx = egui::Context::default();
    // Hearth's look on everything (Geist, the warm panels, the ember).
    hearth_editor::look::apply(&ctx);
    let mut app = App {
        display: event_loop.owned_display_handle(),
        open,
        window: None,
        renderer: None,
        editor: None,
        egui_state: None,
        egui_renderer: None,
        ctx,
        last: Instant::now(),
        failed: None,
        vsync: None,
        startup: None,
        pads: hearth_editor::pad::Pads::new(),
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
