//! The window: opens it, feeds keyboard, mouse and controllers into the game's input, ticks the game, plays
//! its sound and draws it.

use std::sync::Arc;
use std::time::Instant;

use hearth_audio::Audio;
use hearth_render::{Renderer, Scene};
use kira::backend::cpal::CpalBackend;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{DeviceEvent, DeviceId, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop, OwnedDisplayHandle};
use winit::keyboard::PhysicalKey;
use winit::window::{CursorGrabMode, Fullscreen, Window, WindowId};

use crate::input::{Control, PadAxis, PadButton};
use crate::{extract, Game};

/// How the window opens.
#[derive(Clone, Debug)]
pub struct Settings {
    pub width: u32,
    pub height: u32,
    pub fullscreen: bool,
    /// Wait for the screen between frames (no tearing).
    pub vsync: bool,
    /// Hide the mouse pointer and keep it in the window (first-person games).
    pub capture_mouse: bool,
    /// Play sound (off when there's no sound device; the game still runs).
    pub sound: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { width: 1280, height: 720, fullscreen: false, vsync: true, capture_mouse: false, sound: true }
    }
}

type Setup = Box<dyn FnOnce(&mut Game, &mut Renderer, Option<&mut Audio<CpalBackend>>)>;

struct App {
    game: Game,
    settings: Settings,
    setup: Option<Setup>,
    display: OwnedDisplayHandle,
    window: Option<Arc<Window>>,
    renderer: Option<Renderer>,
    audio: Option<Audio<CpalBackend>>,
    pads: Option<gilrs::Gilrs>,
    scene: Scene,
    last: Instant,
    failed: Option<String>,
    egui: egui::Context,
    egui_state: Option<egui_winit::State>,
    egui_renderer: Option<egui_wgpu::Renderer>,
    /// The pointer as last set on the window (free for menus or held for looking).
    pointer_free: Option<bool>,
}

/// Opens the window and plays the game until it's closed. `setup` runs once the window is open, to load
/// meshes and textures into the renderer and sounds into the audio, and to fill the world.
pub fn run(game: Game, settings: Settings, setup: impl FnOnce(&mut Game, &mut Renderer, Option<&mut Audio<CpalBackend>>) + 'static) -> Result<(), String> {
    // A shipped game's files in .pak files next to it (O3DE's Archive): mounted before anything loads.
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf())) {
        match hearth_vfs::mount_game_paks(&dir) {
            Ok(p) if !p.is_empty() => eprintln!("game files from {} pak(s) in {}", p.len(), dir.display()),
            Ok(_) => {}
            Err(e) => eprintln!("the game's paks couldn't be read: {e}"),
        }
    }
    let event_loop = EventLoop::new().map_err(|e| format!("can't open windows here: {e}"))?;
    let pads = match gilrs::Gilrs::new() {
        Ok(g) => Some(g),
        Err(e) => {
            eprintln!("controllers won't work this time: {e}");
            None
        }
    };
    let mut app = App {
        game,
        settings,
        setup: Some(Box::new(setup)),
        display: event_loop.owned_display_handle(),
        window: None,
        renderer: None,
        audio: None,
        pads,
        scene: Scene::default(),
        last: Instant::now(),
        failed: None,
        egui: egui::Context::default(),
        egui_state: None,
        egui_renderer: None,
        pointer_free: None,
    };
    event_loop.run_app(&mut app).map_err(|e| format!("the window stopped: {e}"))?;
    match app.failed {
        Some(why) => Err(why),
        None => Ok(()),
    }
}

fn pad_button(b: gilrs::Button) -> Option<PadButton> {
    use gilrs::Button as B;
    Some(match b {
        B::South => PadButton::South,
        B::East => PadButton::East,
        B::West => PadButton::West,
        B::North => PadButton::North,
        B::LeftTrigger => PadButton::LeftBumper,
        B::RightTrigger => PadButton::RightBumper,
        B::LeftTrigger2 => PadButton::LeftTrigger,
        B::RightTrigger2 => PadButton::RightTrigger,
        B::Select => PadButton::Select,
        B::Start => PadButton::Start,
        B::Mode => PadButton::Home,
        B::LeftThumb => PadButton::LeftStick,
        B::RightThumb => PadButton::RightStick,
        B::DPadUp => PadButton::Up,
        B::DPadDown => PadButton::Down,
        B::DPadLeft => PadButton::Left,
        B::DPadRight => PadButton::Right,
        _ => return None,
    })
}

fn pad_axis(a: gilrs::Axis) -> Option<PadAxis> {
    use gilrs::Axis as A;
    Some(match a {
        A::LeftStickX => PadAxis::LeftX,
        A::LeftStickY => PadAxis::LeftY,
        A::RightStickX => PadAxis::RightX,
        A::RightStickY => PadAxis::RightY,
        A::LeftZ => PadAxis::LeftTrigger,
        A::RightZ => PadAxis::RightTrigger,
        _ => return None,
    })
}

impl App {
    fn fail(&mut self, event_loop: &ActiveEventLoop, why: String) {
        eprintln!("{why}");
        self.failed = Some(why);
        event_loop.exit();
    }

    fn read_pads(&mut self) {
        let Some(pads) = &mut self.pads else { return };
        let input = self.game.world.resource_mut::<crate::Input>().expect("Game::new adds the input");
        while let Some(gilrs::Event { event, .. }) = pads.next_event() {
            match event {
                gilrs::EventType::ButtonPressed(b, _) => {
                    if let Some(b) = pad_button(b) {
                        input.set(Control::Pad(b), true);
                    }
                }
                gilrs::EventType::ButtonReleased(b, _) => {
                    if let Some(b) = pad_button(b) {
                        input.set(Control::Pad(b), false);
                    }
                }
                // Triggers also come as how far they're pressed.
                gilrs::EventType::ButtonChanged(gilrs::Button::LeftTrigger2, v, _) => input.set_pad_axis(PadAxis::LeftTrigger, v),
                gilrs::EventType::ButtonChanged(gilrs::Button::RightTrigger2, v, _) => input.set_pad_axis(PadAxis::RightTrigger, v),
                gilrs::EventType::AxisChanged(a, v, _) => {
                    if let Some(a) = pad_axis(a) {
                        input.set_pad_axis(a, v);
                    }
                }
                gilrs::EventType::Disconnected => input.release_all(),
                _ => {}
            }
        }
    }

    fn frame(&mut self) {
        let now = Instant::now();
        let dt = (now - self.last).as_secs_f32();
        let frame_ms = dt * 1000.0;
        self.last = now;
        self.read_pads();
        self.game.tick(dt);
        if let Some(audio) = &mut self.audio {
            let problems = audio.update(&self.game.world, Some(&self.game.physics), dt);
            self.game.note(problems);
        }
        let problems = extract(&self.game.world, &mut self.scene);
        if self.game.world.resource::<hearth_world::Time>().is_some_and(|t| t.frame == 1) {
            self.game.note(problems);
        }
        self.apply_pointer();
        let draw_start = Instant::now();
        self.draw();
        let drawing = draw_start.elapsed().as_secs_f32() * 1000.0;
        let triangles = self.renderer.as_ref().map(|r| r.last_triangles).unwrap_or(0);
        if let Some(p) = self.game.world.resource_mut::<crate::profile::Profile>() {
            p.add("drawing", drawing);
            p.triangles = triangles;
            p.end_frame(frame_ms);
        }
    }

    fn draw(&mut self) {
        let (Some(r), Some(window)) = (&mut self.renderer, &self.window) else { return };
        if self.game.ui.is_empty() {
            if let Err(e) = r.present(&self.scene) {
                self.game.note(vec![e]);
            }
            return;
        }
        // The 3D view, then the interface over it.
        if let Err(e) = r.draw_offscreen(&self.scene) {
            self.game.note(vec![e]);
        }
        let (Some(state), Some(egui_r)) = (&mut self.egui_state, &mut self.egui_renderer) else { return };
        let raw = state.take_egui_input(window);
        let mut full = crate::ui::run_layers(&self.egui, raw, &mut self.game.ui, &mut self.game.world);
        state.handle_platform_output(window, std::mem::take(&mut full.platform_output));
        let size = window.inner_size();
        let ctx = self.egui.clone();
        if let Err(e) = r.present_with(true, |device, queue, encoder, target| crate::ui::paint(egui_r, &ctx, full, [size.width.max(1), size.height.max(1)], device, queue, encoder, target)) {
            self.game.note(vec![e]);
        }
    }

    /// Shows or hides and holds the pointer when the game's Pointer resource changes.
    fn apply_pointer(&mut self) {
        let free = self.game.world.resource::<crate::ui::Pointer>().is_some_and(|p| p.free) || !self.settings.capture_mouse;
        let Some(window) = &self.window else { return };
        if self.pointer_free == Some(free) {
            return;
        }
        self.pointer_free = Some(free);
        if free {
            let _ = window.set_cursor_grab(CursorGrabMode::None);
            window.set_cursor_visible(true);
        } else {
            if window.set_cursor_grab(CursorGrabMode::Locked).is_err() {
                let _ = window.set_cursor_grab(CursorGrabMode::Confined);
            }
            window.set_cursor_visible(false);
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let mut attrs = Window::default_attributes().with_title(self.game.title.clone()).with_inner_size(LogicalSize::new(self.settings.width as f64, self.settings.height as f64));
        if self.settings.fullscreen {
            attrs = attrs.with_fullscreen(Some(Fullscreen::Borderless(None)));
        }
        let window = match event_loop.create_window(attrs) {
            Ok(w) => Arc::new(w),
            Err(e) => return self.fail(event_loop, format!("the window wouldn't open: {e}")),
        };
        let size = window.inner_size();
        let mut renderer = match Renderer::for_window(self.display.clone(), window.clone(), size.width.max(1), size.height.max(1)) {
            Ok(r) => r,
            Err(e) => return self.fail(event_loop, e),
        };
        renderer.set_vsync(self.settings.vsync);
        if let Some(format) = renderer.window_format() {
            self.egui_renderer = Some(egui_wgpu::Renderer::new(renderer.device(), format, egui_wgpu::RendererOptions::default()));
            self.egui_state = Some(egui_winit::State::new(self.egui.clone(), egui::ViewportId::ROOT, &window, Some(window.scale_factor() as f32), None, Some(renderer.device().limits().max_texture_dimension_2d as usize)));
        }
        if self.settings.sound {
            match Audio::<CpalBackend>::new(Default::default()) {
                Ok(a) => self.audio = Some(a),
                Err(e) => self.game.note(vec![format!("no sound this time: {e}")]),
            }
        }
        if let Some(setup) = self.setup.take() {
            setup(&mut self.game, &mut renderer, self.audio.as_mut());
        }
        self.game.world.update_transforms();
        self.renderer = Some(renderer);
        self.last = Instant::now();
        window.request_redraw();
        self.window = Some(window);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        // The interface sees everything first; what it uses (a click on a menu button, typing) the game doesn't get.
        let mut taken = false;
        if let (Some(state), Some(window), false) = (&mut self.egui_state, &self.window, self.game.ui.is_empty()) {
            taken = state.on_window_event(window, &event).consumed;
        }
        let pointer_free = self.game.world.resource::<crate::ui::Pointer>().is_some_and(|p| p.free);
        let input = self.game.world.resource_mut::<crate::Input>().expect("Game::new adds the input");
        if taken && matches!(event, WindowEvent::KeyboardInput { .. } | WindowEvent::MouseInput { .. } | WindowEvent::MouseWheel { .. }) {
            return;
        }
        // With a menu open, the mouse buttons are the menu's.
        if pointer_free && matches!(event, WindowEvent::MouseInput { .. }) {
            return;
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let Some(r) = &mut self.renderer {
                    r.resize(size.width.max(1), size.height.max(1));
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let (PhysicalKey::Code(code), false) = (event.physical_key, event.repeat) {
                    input.set(Control::Key(code), event.state.is_pressed());
                }
            }
            WindowEvent::MouseInput { state, button, .. } => input.set(Control::Mouse(button), state.is_pressed()),
            WindowEvent::CursorMoved { position, .. } => input.cursor = glam::Vec2::new(position.x as f32, position.y as f32),
            WindowEvent::MouseWheel { delta, .. } => {
                input.wheel += match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0,
                }
            }
            WindowEvent::Focused(false) => input.release_all(),
            WindowEvent::RedrawRequested => {
                self.frame();
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            _ => {}
        }
    }

    fn device_event(&mut self, _event_loop: &ActiveEventLoop, _id: DeviceId, event: DeviceEvent) {
        if let DeviceEvent::MouseMotion { delta } = event {
            if self.game.world.resource::<crate::ui::Pointer>().is_some_and(|p| p.free) {
                return;
            }
            if let Some(input) = self.game.world.resource_mut::<crate::Input>() {
                input.mouse_motion(delta.0 as f32, delta.1 as f32);
            }
        }
    }
}
