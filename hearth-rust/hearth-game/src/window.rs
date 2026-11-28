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
}

/// Opens the window and plays the game until it's closed. `setup` runs once the window is open, to load
/// meshes and textures into the renderer and sounds into the audio, and to fill the world.
pub fn run(game: Game, settings: Settings, setup: impl FnOnce(&mut Game, &mut Renderer, Option<&mut Audio<CpalBackend>>) + 'static) -> Result<(), String> {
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
        if let Some(r) = &mut self.renderer {
            if let Err(e) = r.present(&self.scene) {
                self.game.note(vec![e]);
            }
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
        if self.settings.capture_mouse {
            // Locked is best (the pointer stays put); some systems only confine it.
            if window.set_cursor_grab(CursorGrabMode::Locked).is_err() {
                let _ = window.set_cursor_grab(CursorGrabMode::Confined);
            }
            window.set_cursor_visible(false);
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
        let input = self.game.world.resource_mut::<crate::Input>().expect("Game::new adds the input");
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
            if let Some(input) = self.game.world.resource_mut::<crate::Input>() {
                input.mouse_motion(delta.0 as f32, delta.1 as f32);
            }
        }
    }
}
