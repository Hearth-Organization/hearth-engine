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

/// How the window opens (and a game's screen settings, remembered in its settings file).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Settings {
    pub width: u32,
    pub height: u32,
    pub fullscreen: bool,
    /// Full screen at exactly `width` by `height` (and `refresh_mhz`), the screen switching to it; else full
    /// screen fills the screen at its own resolution (borderless, quick to switch away from).
    pub exclusive: bool,
    /// The refresh rate for exclusive full screen, in thousandths of a hertz (0: the fastest there is).
    pub refresh_mhz: u32,
    /// Which screen, by name (empty: the one the window is on).
    pub monitor: String,
    /// Wait for the screen between frames (no tearing).
    pub vsync: bool,
    /// Hide the mouse pointer and keep it in the window (first-person games).
    pub capture_mouse: bool,
    /// Play sound (off when there's no sound device; the game still runs).
    pub sound: bool,
    /// The 3D picture drawn at this share of the window's size and stretched to fill it (a resolution scale: 0.67
    /// draws a 2880-pixel-wide window's picture at 1920). 1: the window's own size.
    pub render_scale: f32,
    /// The temporal upscaler (the player's choice; Off leaves it to the game's own look): the 3D picture drawn at
    /// 67 % (Quality), 58 % (Balanced) or 50 % (Performance, for the i3/Intel laptop and handhelds) and rebuilt to
    /// full size over frames, sharper than `render_scale`'s plain stretch.
    pub upscale: hearth_render::Upscale,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { width: 1280, height: 720, fullscreen: false, exclusive: false, refresh_mhz: 0, monitor: String::new(), vsync: true, capture_mouse: false, sound: true, render_scale: 1.0, upscale: hearth_render::Upscale::Off }
    }
}

/// The 3D picture's size for a window this big at the settings' render scale.
pub fn picture_size(settings: &Settings, width: u32, height: u32) -> (u32, u32) {
    let k = if settings.render_scale > 0.0 { settings.render_scale.clamp(0.25, 2.0) } else { 1.0 };
    (((width.max(1) as f32 * k).round() as u32).max(1), ((height.max(1) as f32 * k).round() as u32).max(1))
}

impl Settings {
    /// Where a game keeps its settings: `$XDG_CONFIG_HOME/<the game>/settings.json` (`~/.config/...`).
    pub fn path(title: &str) -> std::path::PathBuf {
        let base = std::env::var_os("XDG_CONFIG_HOME").map(std::path::PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config"))).unwrap_or_else(|| std::path::PathBuf::from("."));
        let name: String = title.chars().map(|c| if c.is_alphanumeric() || c == '-' { c.to_ascii_lowercase() } else { '-' }).collect();
        let name = name.trim_matches('-');
        base.join(if name.is_empty() { "hearth-game" } else { name }).join("settings.json")
    }

    /// The screen settings remembered in the file (under "screen"), on top of `start` (the game's own defaults).
    /// A file that can't be read gives `start` and the reason; it's never written over.
    pub fn load(path: &std::path::Path, start: Settings) -> (Settings, Option<String>) {
        let v = match hearth_save::load(path) {
            hearth_save::Loaded::Missing => return (start, None),
            hearth_save::Loaded::Good(v) | hearth_save::Loaded::FromBackup(v) => v,
            hearth_save::Loaded::Broken(why) => return (start, Some(format!("{why}; the usual screen settings are used and the file is left alone"))),
        };
        let Some(screen) = v.get("screen") else { return (start, None) };
        let mut base = serde_json::to_value(&start).unwrap_or_default();
        hearth_save::merge(&mut base, screen);
        match serde_json::from_value::<Settings>(base) {
            Ok(s) => (s, None),
            Err(e) => (start, Some(format!("the screen settings in {} are broken ({e}); the usual ones are used", path.display()))),
        }
    }

    /// Remembers what differs from `start` (the game's defaults) in the file, under "screen"; what's back to
    /// its default is taken out. The rest of the file (the game's other settings) is kept.
    pub fn save(&self, path: &std::path::Path, start: &Settings) -> Result<(), String> {
        let (now, usual) = (serde_json::to_value(self).map_err(|e| e.to_string())?, serde_json::to_value(start).map_err(|e| e.to_string())?);
        let mut changes = serde_json::Map::new();
        if let (Some(now), Some(usual)) = (now.as_object(), usual.as_object()) {
            for (k, v) in now {
                changes.insert(k.clone(), if usual.get(k) == Some(v) { serde_json::Value::Null } else { v.clone() });
            }
        }
        hearth_save::save_changes(path, &serde_json::json!({ "screen": changes })).map(|_| ())
    }
}

/// A screen size and refresh rate a monitor can show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Mode {
    pub width: u32,
    pub height: u32,
    pub refresh_mhz: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Monitor {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub scale: f64,
    pub modes: Vec<Mode>,
}

/// The screens and what the window is set to (a world resource the window keeps). A game's options menu reads
/// the resolutions and sets `request` to change the window; the window does it and updates `current`.
#[derive(Clone, Debug, Default)]
pub struct Screen {
    pub monitors: Vec<Monitor>,
    pub current: Settings,
    pub request: Option<Settings>,
}

impl Screen {
    /// The sizes a monitor can show (by name, or the first), biggest first, each once.
    pub fn resolutions(&self, monitor: &str) -> Vec<(u32, u32)> {
        let Some(m) = self.monitors.iter().find(|m| m.name == monitor).or(self.monitors.first()) else { return Vec::new() };
        let mut sizes: Vec<(u32, u32)> = m.modes.iter().map(|m| (m.width, m.height)).collect();
        sizes.sort_by_key(|s| std::cmp::Reverse((s.0 * s.1, s.0)));
        sizes.dedup();
        sizes
    }

    /// The refresh rates for one size, fastest first (thousandths of a hertz).
    pub fn refresh_rates(&self, monitor: &str, width: u32, height: u32) -> Vec<u32> {
        let Some(m) = self.monitors.iter().find(|m| m.name == monitor).or(self.monitors.first()) else { return Vec::new() };
        let mut r: Vec<u32> = m.modes.iter().filter(|m| m.width == width && m.height == height).map(|m| m.refresh_mhz).collect();
        r.sort_unstable();
        r.reverse();
        r.dedup();
        r
    }
}

fn fullscreen_for(window: &Window, s: &Settings) -> Option<Fullscreen> {
    if !s.fullscreen {
        return None;
    }
    let monitor = window.available_monitors().find(|m| !s.monitor.is_empty() && m.name().as_deref() == Some(s.monitor.as_str())).or_else(|| window.current_monitor()).or_else(|| {
        // (a window that opened off every screen, where a switched-off one used to be: the biggest screen)
        window.available_monitors().max_by_key(|m| m.size().width as u64 * m.size().height as u64)
    });
    if s.exclusive {
        if let Some(mode) = monitor.as_ref().and_then(|m| {
            m.video_modes().filter(|v| v.size().width == s.width && v.size().height == s.height && (s.refresh_mhz == 0 || v.refresh_rate_millihertz() == s.refresh_mhz)).max_by_key(|v| (v.refresh_rate_millihertz(), v.bit_depth()))
        }) {
            return Some(Fullscreen::Exclusive(mode));
        }
    }
    Some(Fullscreen::Borderless(monitor))
}

fn monitors(window: &Window) -> Vec<Monitor> {
    window
        .available_monitors()
        .map(|m| Monitor {
            name: m.name().unwrap_or_else(|| "Screen".into()),
            width: m.size().width,
            height: m.size().height,
            scale: m.scale_factor(),
            modes: m.video_modes().map(|v| Mode { width: v.size().width, height: v.size().height, refresh_mhz: v.refresh_rate_millihertz() }).collect(),
        })
        .collect()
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
    /// Rumbles playing (kept until they end: dropping one stops it).
    rumbling: Vec<(gilrs::ff::Effect, Instant)>,
    scene: Scene,
    last: Instant,
    failed: Option<String>,
    egui: egui::Context,
    egui_state: Option<egui_winit::State>,
    egui_renderer: Option<egui_wgpu::Renderer>,
    /// The pointer as last set on the window (free for menus or held for looking).
    pointer_free: Option<bool>,
    /// Played from another device (`RemoteLook`).
    remote: RemoteLook,
    /// Frames drawn since the window opened (up to a few): full screen that came out smaller than the screen is left and
    /// asked for again once the window's settled (Firebox took the size back while a game was still loading).
    opened: u32,
}

/// Opens the window and plays the game until it's closed. `setup` runs once the window is open, to load
/// meshes and textures into the renderer and sounds into the audio, and to fill the world.
pub fn run(game: Game, settings: Settings, setup: impl FnOnce(&mut Game, &mut Renderer, Option<&mut Audio<CpalBackend>>) + 'static) -> Result<(), String> {
    // If it stops unexpectedly, a report says why (in the game's own folder, `crash::game_dir`).
    crate::crash::set_program(format!("{} (Hearth Engine {})", game.title, crate::VERSION));
    crate::crash::install(&crate::crash::game_dir(&game.title));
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
        rumbling: Vec::new(),
        scene: Scene::default(),
        last: Instant::now(),
        failed: None,
        egui: egui::Context::default(),
        egui_state: None,
        egui_renderer: None,
        pointer_free: None,
        remote: RemoteLook::default(),
        opened: 0,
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

    /// Plays the rumbles the game asked for on every controller that can rumble.
    fn play_rumbles(&mut self) {
        let now = Instant::now();
        self.rumbling.retain(|(_, end)| *end > now);
        let Some(pads) = &mut self.pads else { return };
        let Some(input) = self.game.world.resource_mut::<crate::Input>() else { return };
        let asked = input.take_rumbles();
        if asked.is_empty() {
            return;
        }
        let ids: Vec<gilrs::GamepadId> = pads.gamepads().filter(|(_, g)| g.is_ff_supported()).map(|(id, _)| id).collect();
        if ids.is_empty() {
            return;
        }
        for r in asked {
            let ms = (r.seconds * 1000.0).round().max(1.0) as u32;
            let effect = |kind| gilrs::ff::BaseEffect { kind, scheduling: gilrs::ff::Replay { play_for: gilrs::ff::Ticks::from_ms(ms), ..Default::default() }, envelope: Default::default() };
            let made = gilrs::ff::EffectBuilder::new()
                .add_effect(effect(gilrs::ff::BaseEffectType::Strong { magnitude: (r.strong * u16::MAX as f32) as u16 }))
                .add_effect(effect(gilrs::ff::BaseEffectType::Weak { magnitude: (r.weak * u16::MAX as f32) as u16 }))
                .repeat(gilrs::ff::Repeat::For(gilrs::ff::Ticks::from_ms(ms)))
                .gamepads(&ids)
                .finish(pads);
            match made {
                Ok(e) => {
                    if e.play().is_ok() {
                        self.rumbling.push((e, now + std::time::Duration::from_millis(ms as u64 + 50)));
                    }
                }
                Err(e) => eprintln!("a rumble couldn't play: {e}"),
            }
        }
    }

    fn frame(&mut self) {
        let now = Instant::now();
        let dt = (now - self.last).as_secs_f32();
        let frame_ms = dt * 1000.0;
        self.last = now;
        self.read_pads();
        self.apply_screen();
        if self.opened < 24 {
            self.opened += 1;
            if let (true, Some(window)) = (self.settings.fullscreen, &self.window) {
                let small = window.current_monitor().is_some_and(|m| window.inner_size().width < m.size().width);
                match self.opened {
                    12 if small => window.set_fullscreen(None),
                    24 if window.fullscreen().is_none() => window.set_fullscreen(fullscreen_for(window, &self.settings)),
                    _ => {}
                }
            }
        }
        // A paused playtest (F8): time stands still, the overlay and the free camera's view still draw.
        let paused = self.game.world.resource::<crate::playtest::Playtest>().is_some_and(|p| p.paused);
        self.game.tick(if paused { 0.0 } else { dt });
        self.play_rumbles();
        // A script asked for another level (go_to): this one goes, that one comes in.
        if let Some(next) = self.game.world.remove_resource::<crate::scripting::NextLevel>() {
            let root = self.game.world.resource::<crate::cinematics::ProjectFolder>().map(|f| f.0.clone()).unwrap_or_default();
            match (crate::launch::find_level(&root, &next.0), &mut self.renderer) {
                (Some(path), Some(r)) => {
                    let all: Vec<hearth_world::Entity> = self.game.world.query::<hearth_world::Transform>().map(|(e, _)| e).collect();
                    for e in all {
                        self.game.world.despawn(e);
                    }
                    match crate::launch::prepare(&mut self.game, r, &path) {
                        Ok(notes) => self.game.note(notes),
                        Err(e) => self.game.note(vec![e]),
                    }
                    if let Some(p) = self.game.world.resource_mut::<crate::playtest::Playtest>() {
                        p.level = next.0.clone();
                    }
                }
                _ => self.game.note(vec![format!("a script asked for the level \"{}\", but there's no level with that name in the project", next.0)]),
            }
        }
        // Cloth's new shapes and films' new pictures onto the graphics card.
        if let Some(r) = &mut self.renderer {
            let mut notes = crate::cloth::upload(&mut self.game.world, r);
            notes.extend(crate::hair::upload(&mut self.game.world, r));
            notes.extend(crate::worn_cloth::upload(&mut self.game.world, r));
            notes.extend(crate::video::upload(&mut self.game.world, r));
            self.game.note(notes);
        }
        // Work that needs the renderer (a character creator's rebuilt model, and the like): every frame.
        if let Some(r) = &mut self.renderer {
            crate::view::RendererJobs::run(&mut self.game.world, r);
        }
        // Models read in the background go on the graphics card on their reading thread (fast geometry streaming).
        if let (Some(r), Some(cache)) = (&self.renderer, self.game.world.resource_mut::<crate::ModelCache>()) {
            cache.keep_uploader(r);
        }
        // Parts of the world that streamed in: their models onto the graphics card.
        if let Some(folder) = self.game.world.resource_mut::<crate::streaming::Pending>().and_then(|p| p.0.take()) {
            if let Some(r) = &mut self.renderer {
                let notes = crate::resolve(&mut self.game.world, r, &folder);
                self.game.note(notes);
            }
        }
        if let Some(audio) = &mut self.audio {
            let mut problems = audio.play_queued(&mut self.game.world);
            problems.extend(audio.update(&self.game.world, Some(&self.game.physics), dt));
            self.game.note(problems);
        }
        let problems = extract(&self.game.world, &mut self.scene);
        if self.game.world.resource::<hearth_world::Time>().is_some_and(|t| t.frame == 1) {
            self.game.note(problems);
        }
        self.apply_pointer();
        self.look_remotely(dt);
        let draw_start = Instant::now();
        self.draw();
        let drawing = draw_start.elapsed().as_secs_f32() * 1000.0;
        let triangles = self.renderer.as_ref().map(|r| r.last_triangles).unwrap_or(0);
        let draw_calls = self.renderer.as_ref().map(|r| r.last_draw_calls).unwrap_or(0);
        let present = self.renderer.as_ref().and_then(|r| r.present_info()).unwrap_or_default();
        let gpu = self.renderer.as_ref().map(|r| r.gpu_times()).unwrap_or_default();
        let cpu = self.renderer.as_ref().map(|r| r.cpu_times()).unwrap_or_default();
        if let Some(p) = self.game.world.resource_mut::<crate::profile::Profile>() {
            p.add("drawing", drawing);
            // The graphics card's own time for each part (a frame or two behind), kept in recordings too.
            for (name, ms) in gpu {
                p.add(&format!("graphics card: {name}"), ms);
            }
            // and the processor's own time for each part of the drawing
            for (name, ms) in cpu {
                p.add(&format!("drawing: {name}"), ms);
            }
            p.triangles = triangles;
            p.draw_calls = draw_calls;
            p.present = present;
            p.end_frame(frame_ms);
        }
    }

    fn draw(&mut self) {
        // The player's upscaler setting over the game's own.
        if self.settings.upscale != hearth_render::Upscale::Off {
            self.scene.post.upscale = self.settings.upscale;
        }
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
        // a screenshot asked for (the console's `screenshot`, a test's): this frame drawn with its interface into a
        // picture of its own and saved, instead of shown
        let capture = self.game.world.resource_mut::<crate::automation::ScreenshotRequest>().and_then(|q| q.0.take());
        if let Some(path) = capture {
            let said = r
                .capture_with(|device, queue, encoder, target| crate::ui::paint(egui_r, &ctx, full, [size.width.max(1), size.height.max(1)], device, queue, encoder, target))
                .and_then(|(w, h, rgba)| crate::automation::save_png(&path, w, h, rgba))
                .map(|p| format!("Saved {}", p.display()))
                .unwrap_or_else(|e| e);
            self.game.note(vec![said]);
            return;
        }
        if let Err(e) = r.present_with(true, |device, queue, encoder, target| crate::ui::paint(egui_r, &ctx, full, [size.width.max(1), size.height.max(1)], device, queue, encoder, target)) {
            self.game.note(vec![e]);
        }
    }

    /// The playtest's keys that need the window: a screenshot of the picture, windowed or full screen.
    fn playtest_requests(&mut self) {
        // `screenshot` from the console (here or over the remote console): the picture just drawn.
        if let Some(path) = self.game.world.resource_mut::<crate::automation::ScreenshotRequest>().and_then(|r| r.0.take()) {
            let said = match &self.renderer {
                Some(r) => {
                    let t = r.picture();
                    let (w, h) = (t.width(), t.height());
                    r.read_rgba(t).and_then(|rgba| crate::automation::save_png(&path, w, h, rgba)).map(|p| format!("Saved {}", p.display())).unwrap_or_else(|e| e)
                }
                None => "no picture to save yet".into(),
            };
            self.game.note(vec![said]);
        }
        let Some(p) = self.game.world.resource_mut::<crate::playtest::Playtest>() else { return };
        let (shot, toggle, folder) = (std::mem::take(&mut p.screenshot), std::mem::take(&mut p.toggle_window), p.shots.clone());
        if shot {
            let said = match &self.renderer {
                Some(r) => {
                    let t = r.picture();
                    let (w, h) = (t.width(), t.height());
                    r.read_rgba(t).and_then(|rgba| crate::playtest::save_shot(&folder, w, h, rgba)).map(|p| format!("Saved {}", p.display())).unwrap_or_else(|e| e)
                }
                None => "no picture to save yet".into(),
            };
            if let Some(p) = self.game.world.resource_mut::<crate::playtest::Playtest>() {
                p.said = Some((said, 4.0));
            }
        }
        if toggle {
            let mut want = self.settings.clone();
            want.fullscreen = !want.fullscreen;
            match self.game.world.resource_mut::<Screen>() {
                Some(s) => s.request = Some(want),
                None => self.game.world.insert_resource(Screen { monitors: Vec::new(), current: self.settings.clone(), request: Some(want) }),
            }
        }
    }

    /// Changes the window when the game asks (its options menu): full screen or not, which screen, size, vsync.
    fn apply_screen(&mut self) {
        let Some(want) = self.game.world.resource_mut::<Screen>().and_then(|s| s.request.take()) else { return };
        let Some(window) = &self.window else { return };
        window.set_fullscreen(fullscreen_for(window, &want));
        if !want.fullscreen && ((want.width, want.height) != (self.settings.width, self.settings.height) || self.settings.fullscreen) {
            let _ = window.request_inner_size(LogicalSize::new(want.width.max(320) as f64, want.height.max(200) as f64));
        }
        if let Some(r) = &mut self.renderer {
            r.set_vsync(want.vsync);
        }
        self.pointer_free = None;
        self.settings = want.clone();
        if let Some(s) = self.game.world.resource_mut::<Screen>() {
            s.current = want;
        }
    }

    /// Looking about with a pointer that only says where it is.
    fn look_remotely(&mut self, dt: f32) {
        if !self.remote.on || self.pointer_free != Some(false) {
            (self.remote.was, self.remote.moved) = (None, false);
            return;
        }
        let Some(input) = self.game.world.resource_mut::<crate::Input>() else { return };
        let (at, screen) = (input.cursor, input.screen);
        let by = self.remote.look(at, screen, dt);
        if by != glam::Vec2::ZERO {
            input.mouse_motion(by.x, by.y);
        }
    }

    /// Shows or hides and holds the pointer when the game's Pointer resource changes.
    fn apply_pointer(&mut self) {
        let free = self.game.world.resource::<crate::ui::Pointer>().is_some_and(|p| p.free) || !self.settings.capture_mouse;
        let Some(window) = &self.window else { return };
        let remote = self.remote.now();
        if self.pointer_free == Some(free) && !remote.1 {
            return;
        }
        self.pointer_free = Some(free);
        if free {
            let _ = window.set_cursor_grab(CursorGrabMode::None);
            window.set_cursor_visible(true);
        } else {
            // (a pointer sent as a place on the screen says nothing while it's locked: held inside the window instead)
            if remote.0 || window.set_cursor_grab(CursorGrabMode::Locked).is_err() {
                let _ = window.set_cursor_grab(CursorGrabMode::Confined);
            }
            window.set_cursor_visible(false);
        }
    }
}

/// Played from another device over Hearth's Remote play, whose pointer says where it is and not how far it moved: a held
/// pointer gives nothing then. It's kept inside the window, the view turns by how far its place changed, and goes on
/// turning while it's at an edge (it can't move further there). A real mouse, once it moves, is used as always.
#[derive(Default)]
struct RemoteLook {
    on: bool,
    checked: Option<Instant>,
    was: Option<glam::Vec2>,
    /// Whether it has moved since the view was last its to turn.
    moved: bool,
    /// Seconds left since a real mouse moved.
    quiet: f32,
}

impl RemoteLook {
    /// Whether a remote pointer is there, and whether that just changed (looked at every two seconds: it comes when somebody connects).
    fn now(&mut self) -> (bool, bool) {
        if self.checked.is_some_and(|t| t.elapsed().as_secs_f32() < 2.0) {
            return (self.on, false);
        }
        self.checked = Some(Instant::now());
        let on = std::fs::read_to_string("/proc/bus/input/devices").is_ok_and(|d| d.contains("Name=\"Hearth Stream pointer\"") || d.contains("Mouse (Absolute)\""));
        let changed = on != self.on;
        self.on = on;
        (on, changed)
    }

    /// How far to look this frame, as a mouse's movement in pixels.
    fn look(&mut self, at: glam::Vec2, screen: glam::Vec2, dt: f32) -> glam::Vec2 {
        let was = self.was.replace(at);
        self.quiet = (self.quiet - dt).max(0.0);
        if self.quiet > 0.0 || screen.min_element() < 16.0 {
            return glam::Vec2::ZERO;
        }
        let mut by = was.map_or(glam::Vec2::ZERO, |w| at - w);
        // (the first place it's seen at, or a jump across the screen: not somebody looking round)
        if by.length() > screen.x * 0.4 {
            by = glam::Vec2::ZERO;
        }
        // (a pointer nobody has touched yet stands at the corner: it turns nothing)
        self.moved |= by != glam::Vec2::ZERO;
        if !self.moved {
            return by;
        }
        // at an edge: on it goes, faster the closer it is
        let push = |p: f32, size: f32| {
            let rim = size * 0.04;
            if p < rim { p / rim - 1.0 } else if p > size - rim { 1.0 - (size - p) / rim } else { 0.0 }
        };
        by + glam::Vec2::new(push(at.x, screen.x) * 900.0, push(at.y, screen.y) * 350.0) * dt
    }
}

#[cfg(test)]
mod remote_tests {
    use super::*;
    use glam::Vec2;

    /// The owner, Dec 24: over Remote play the camera didn't follow the mouse.
    #[test]
    fn a_pointer_that_only_says_where_it_is_turns_the_view() {
        let (mut r, screen, dt) = (RemoteLook::default(), Vec2::new(1920.0, 1080.0), 1.0 / 60.0);
        assert_eq!(r.look(Vec2::new(900.0, 500.0), screen, dt), Vec2::ZERO, "the first place is no movement");
        assert_eq!(r.look(Vec2::new(930.0, 490.0), screen, dt), Vec2::new(30.0, -10.0));
        assert_eq!(r.look(Vec2::new(930.0, 490.0), screen, dt), Vec2::ZERO, "still: the view is still");
        r.look(Vec2::new(1500.0, 490.0), screen, dt);
        r.look(Vec2::new(1919.0, 490.0), screen, dt);
        let on = r.look(Vec2::new(1919.0, 490.0), screen, dt);
        assert!(on.x > 10.0 && on.y == 0.0, "goes on turning at the edge: {on}");
        let mut fresh = RemoteLook::default();
        assert!((0..60).all(|_| fresh.look(Vec2::ZERO, screen, dt) == Vec2::ZERO), "untouched, it looks nowhere");
        r.quiet = 0.25;
        assert_eq!(r.look(Vec2::new(1000.0, 490.0), screen, dt), Vec2::ZERO, "a real mouse is moving: not twice");
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes().with_title(self.game.title.clone()).with_inner_size(LogicalSize::new(self.settings.width as f64, self.settings.height as f64));
        let window = match event_loop.create_window(attrs) {
            Ok(w) => Arc::new(w),
            Err(e) => return self.fail(event_loop, format!("the window wouldn't open: {e}")),
        };
        // Full screen on the chosen screen, at the chosen size for exclusive (else filling the screen).
        if self.settings.fullscreen {
            window.set_fullscreen(fullscreen_for(&window, &self.settings));
        }
        self.game.world.insert_resource(Screen { monitors: monitors(&window), current: self.settings.clone(), request: None });
        let size = window.inner_size();
        let mut renderer = match Renderer::for_window(self.display.clone(), window.clone(), size.width.max(1), size.height.max(1)) {
            Ok(r) => r,
            Err(e) => return self.fail(event_loop, e),
        };
        let (pw, ph) = picture_size(&self.settings, size.width, size.height);
        renderer.resize_picture(pw, ph);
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
                input.screen = glam::Vec2::new(size.width as f32, size.height as f32);
                if let Some(r) = &mut self.renderer {
                    let (pw, ph) = picture_size(&self.settings, size.width, size.height);
                    r.resize_picture(pw, ph);
                    r.resize_window(size.width.max(1), size.height.max(1));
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
            WindowEvent::Touch(t) => {
                let at = glam::Vec2::new(t.location.x as f32, t.location.y as f32);
                match t.phase {
                    winit::event::TouchPhase::Started => input.touch_down(t.id, at),
                    winit::event::TouchPhase::Moved => input.touch_move(t.id, at),
                    winit::event::TouchPhase::Ended | winit::event::TouchPhase::Cancelled => input.touch_up(t.id, at),
                }
            }
            WindowEvent::RedrawRequested => {
                self.frame();
                self.playtest_requests();
                if self.game.world.resource::<crate::playtest::Playtest>().is_some_and(|p| p.quit) {
                    event_loop.exit();
                    return;
                }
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
                self.remote.quiet = 0.25;
            }
        }
    }
}
