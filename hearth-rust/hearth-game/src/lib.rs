//! Hearth Engine's game runtime: everything that turns the engine's parts into a game you can play.
//!
//! - [`Game`]: the world, the game's systems (every frame, and 60 times a second for gameplay), physics.
//! - [`input`]: keyboard, mouse and controllers, with named actions ("jump", "move_x") a game can rebind.
//! - [`view`]: the world's models, lights and camera turned into what hearth-render draws.
//! - [`models`]: glTF and GLB models (Blender, Tripo3D) put into the world.
//! - [`levels`]: a whole place saved in one file and loaded back.
//! - [`run`]: opens the window and plays (sound included).

pub mod remote;
pub mod rails;
pub mod figure;
pub mod foliage;
pub mod bestiary;
pub mod closet;
pub mod folk;
pub mod gear;
pub mod automation;
pub mod serialize;
pub mod achievements;
pub mod store_link;
pub mod cameras;
pub mod crag;
pub mod crash;
pub mod animation;
pub mod autorig;
pub mod anim_graph;
pub mod canvas;
pub mod military_hud;
pub mod cinematics;
pub mod cloth;
pub mod flow;
pub mod crowd;
pub mod destruction;
pub mod combat;
pub mod worn_cloth;
pub mod hair;
pub mod console;
pub mod debug;
pub mod debug_overlay;
pub mod input;
pub mod jobs;
pub mod launch;
pub mod ui;
pub mod steed;
pub mod wake;
pub mod walker;
pub mod vrm;
pub mod creator;
pub mod retarget;
pub mod retarget_chains;
pub mod levels;
pub mod made_clips;
pub mod market;
pub mod materials;
pub mod layered;
pub mod moves;
pub mod net;
pub mod lagcomp;
pub mod server;
pub mod particles;
pub mod fx;
pub mod parts;
pub mod pcg;

/// Hearth Engine's version as people see it: the owner's number the .deb was built with (HEARTH_VERSION), else the
/// crate's.
pub const VERSION: &str = match option_env!("HEARTH_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};
pub mod popups;
pub mod prefabs;
pub mod ragdoll;
pub mod rig;
pub mod profile;
pub mod playtest;
pub mod scripting;
pub mod lua;
pub mod barrier;
pub mod states;
pub mod streaming;
pub mod stride;
pub mod stains;
pub mod terrain;
pub mod terrain_cuts;
pub mod interiors;
pub mod anime_trees;
pub mod town;
pub mod lairs;
pub mod landmarks;
pub mod wayside;
pub mod grand;
pub mod trees;
pub mod testing;
pub mod whitebox;
pub mod world_grid;
pub mod generated;
pub mod tweens;
pub mod touch;
pub mod models;
pub mod motion_matching;
pub mod mocap;
pub mod vmc;
pub mod video;
pub mod view;
mod window;

pub use animation::Animator;
pub use anim_graph::AnimGraph;
pub use cinematics::Cinematic;
pub use particles::{ParticleEmitter, ParticlePicture, ParticleState};
pub use prefabs::Prefab;
pub use stains::Stain;
pub use terrain::Terrain;
pub use whitebox::WhiteBox;
pub use tweens::{Ease, Tween, Tweens};
pub use walker::{FirstPerson, Walker};
pub use models::{load_model, resolve, spawn_model, BasicShape, Built, FromModel, ImportSettings, ModelCache, ModelNodes, ModelRef, Primitive, Skinned};
pub use input::{AxisSource, Control, Input, PadAxis, PadButton};
pub use cameras::{Cameras, Follow, Orbit, Shake};
pub use view::{extract, Detailed, Environment, Fly, FogBox, Hidden, Lamp, Model, MoreInstanced, MoreObjects, MoreSkinned, MoreWater, ReflectionProbe, RendererJobs, SunLight, View, WholeScene};
pub use window::{run, Mode, Monitor, Screen, Settings};

use glam::Vec3;
use hearth_physics::Physics;
use hearth_world::{Schedule, World};

/// One line of the frame order: which part of the frame, the system's name, how long it took last frame.
#[derive(Clone, Debug, PartialEq)]
pub struct FrameStep {
    pub stage: &'static str,
    pub name: String,
    pub ms: Option<f32>,
}

/// Gameplay steps this many times a second, whatever the frame rate.
pub const FIXED_RATE: f32 = 60.0;

pub struct Game {
    pub title: String,
    pub world: World,
    /// Runs once a frame (cameras, animation, the interface).
    pub update: Schedule,
    /// Runs 60 times a second (movement, rules, anything that must play the same on every computer).
    pub fixed: Schedule,
    pub physics: Physics,
    behind: f32,
    /// What went wrong while playing (missing sounds, bad meshes), newest last; the game can show or log these.
    pub notes: Vec<String>,
    /// The interface drawn over the game (HUDs, menus), in order.
    pub ui: Vec<(String, ui::Layer)>,
}

impl Game {
    pub fn new(title: &str) -> Game {
        let mut world = World::new();
        world.insert_resource(Input::game_defaults());
        world.insert_resource(Environment::default());
        world.insert_resource(hearth_audio::Mixer::default());
        world.insert_resource(hearth_audio::Music::default());
        world.insert_resource(ModelCache::default());
        world.insert_resource(ui::Pointer::default());
        world.insert_resource(debug::DebugDraw::default());
        world.insert_resource(debug_overlay::DebugOverlay { reports: debug_overlay::default_reports(), ..Default::default() });
        let mut console = console::Console::default();
        console.var("stats", console::Value::Switch(false), "show frames a second and what each part of a frame takes");
        console.var("camera_shake", console::Value::Number(1.0), "how much cameras shake, 0 (never) to 1");
        console.command("barrier", "join a Barrier server's keyboard and mouse: barrier host[:port] [name], barrier off", barrier::console_command);
        world.insert_resource(console);
        world.insert_resource(states::GameStates::default());
        world.insert_resource(popups::Popups::default());
        world.insert_resource(profile::Profile::default());
        world.insert_resource(cameras::Cameras::default());
        world.insert_resource(streaming::Streaming::default());
        world.insert_resource(scripting::Scripts::default());
        world.insert_resource(lua::LuaScripts::default());
        world.insert_resource(destruction::Damage::default());
        world.insert_resource(destruction::DestructionSettings::default());
        world.insert_resource(combat::Combat::default());
        world.insert_resource(scripting::FrameTouches::default());
        world.insert_resource(net::NetEvents::default());
        let mut update = Schedule::default();
        update.add("generated levels", generated::system);
        update.add("motion matching", motion_matching::system);
        update.add("animation graphs", anim_graph::system);
        update.add("animation", Animator::system);
        update.add("live link", vmc::system);
        update.add("control rigs", rig::system);
        update.add("fighting", combat::system);
        update.add("ragdolls", ragdoll::system);
        update.add("cloth", cloth::system);
        update.add("hair", hair::system);
        update.add("worn cloth", worn_cloth::system);
        update.add("first person", FirstPerson::system);
        update.add("particles", particles::system);
        update.add("effects", fx::system);
        update.add("tweens", tweens::system);
        update.add("scripts", scripting::system);
        update.add("lua scripts", lua::system);
        update.add("destruction", destruction::system);
        update.add("barrier", barrier::system);
        update.add("cinematics", cinematics::system);
        update.add("debug fly", debug_overlay::fly_system);
        update.add("flickering lights", view::flicker_system);
        update.add("canvases on things", canvas::show_system);
        update.add("cameras", cameras::system);
        update.add("key binds", console::binds_system);
        update.add("world grid", world_grid::system);
        update.add("streaming", streaming::system);
        update.add("hosting", net::host_system);
        update.add("joined", net::join_system);
        // Fixed steps (60 a second, the same on every machine): trains on their rails.
        let mut fixed = Schedule::fixed_step();
        fixed.add("rails", rails::system);
        Game { title: title.to_string(), world, update, fixed, physics: Physics::new(), behind: 0.0, notes: Vec::new(), ui: vec![("stats".to_string(), Box::new(profile::layer) as ui::Layer), ("debug text".to_string(), Box::new(debug::text_layer) as ui::Layer), ("canvases".to_string(), Box::new(canvas::layer) as ui::Layer), ("world view".to_string(), Box::new(debug::world_layer) as ui::Layer), ("on-screen controller".to_string(), Box::new(touch::layer) as ui::Layer), ("subtitles".to_string(), Box::new(cinematics::subtitles_layer) as ui::Layer), ("popups".to_string(), Box::new(popups::layer) as ui::Layer), ("debug overlay".to_string(), Box::new(debug_overlay::layer) as ui::Layer), ("console".to_string(), Box::new(console::layer) as ui::Layer)] }
    }

    /// The order everything runs in each frame (the system order viewer, TickBusOrderViewer), with how long each
    /// took last frame when it ran.
    pub fn frame_order(&self) -> Vec<FrameStep> {
        let took = |name: &str| self.world.resource::<profile::Profile>().and_then(|p| p.took(name));
        let mut out = Vec::new();
        let mut push = |stage: &'static str, name: &str| out.push(FrameStep { stage, name: name.to_string(), ms: took(name) });
        for n in self.fixed.names() {
            push("Fixed steps (60 a second)", n);
        }
        push("Fixed steps (60 a second)", "walking");
        push("Once a frame", "physics");
        for n in self.update.names() {
            push("Once a frame", n);
        }
        push("Once a frame", "camera placing");
        for (n, _) in &self.ui {
            push("Interface layers", n);
        }
        out
    }

    /// Lets the editor or a terminal type console lines into this game while it runs (this computer only).
    /// Returns the port (0: any free one).
    pub fn listen_remote(&mut self, port: u16) -> Result<u16, String> {
        let title = self.title.clone();
        let port = remote::listen_named(&mut self.world, port, &title)?;
        if !self.update.names().contains(&"remote console") {
            self.update.add("remote console", remote::system);
        }
        Ok(port)
    }

    /// Remembers the console's settings and bound keys in `path` from now on (the game's settings file), putting
    /// back what was remembered. A file that can't be read is never written over; the reason is given back.
    pub fn remember_console(&mut self, path: &std::path::Path) -> Result<(), String> {
        self.world.resource_mut::<console::Console>().ok_or("the game has no console")?.remember_in(path)
    }

    /// Like `listen_remote`, but other computers on the network can type into the game too, with `password`
    /// (and the editor finds it with `remote::find_on_network`).
    pub fn listen_remote_open(&mut self, port: u16, password: &str) -> Result<u16, String> {
        let title = self.title.clone();
        let port = remote::listen_open(&mut self.world, port, password, &title)?;
        if !self.update.names().contains(&"remote console") {
            self.update.add("remote console", remote::system);
        }
        Ok(port)
    }

    /// Adds an interface layer (drawn every frame, over the 3D view and the layers added before it).
    pub fn add_ui(&mut self, name: &str, layer: impl FnMut(&mut egui::Ui, &mut World) + 'static) {
        self.ui.push((name.to_string(), Box::new(layer)));
    }

    pub fn input(&self) -> &Input {
        self.world.resource::<Input>().expect("Game::new adds the input")
    }

    pub fn input_mut(&mut self) -> &mut Input {
        self.world.resource_mut::<Input>().expect("Game::new adds the input")
    }

    /// One frame of `dt` seconds: the fixed steps it's owed (at most 8, so a slow frame can't snowball),
    /// physics, the frame's systems, then the world's positions are brought up to date.
    pub fn tick(&mut self, dt: f32) {
        let dt = dt.clamp(0.0, 0.25);
        // The input's clock (taps, long presses) moves on first, so this frame's gestures are seen this frame.
        self.input_mut().advance(dt);
        let step = 1.0 / FIXED_RATE;
        let frame_start = std::time::Instant::now();
        let mut parts: Vec<(String, f32)> = Vec::new();
        // A pausing state (a pause menu) stops gameplay; the frame's systems and the interface still run.
        let paused = self.world.resource::<states::GameStates>().is_some_and(|s| s.paused());
        if !paused {
            self.behind += dt;
        }
        let mut steps = 0;
        while self.behind >= step && steps < 8 {
            self.fixed.run(&mut self.world, step);
            parts.extend(self.fixed.timings().iter().cloned());
            let t0 = std::time::Instant::now();
            walker::step(&mut self.world, &self.physics, step);
            parts.push(("walking".into(), t0.elapsed().as_secs_f32() * 1000.0));
            self.behind -= step;
            steps += 1;
        }
        if steps == 8 {
            self.behind = 0.0;
        }
        if !paused {
            // Huge worlds: far from (0, 0, 0), everything moves back (before the physics step, so its view of
            // the world is made afresh with it).
            self.recenter();
            let t0 = std::time::Instant::now();
            let problems = self.physics.step(&mut self.world, dt);
            parts.push(("physics".into(), t0.elapsed().as_secs_f32() * 1000.0));
            self.note(problems);
        }
        // This frame's touches, for scripts (and so they never pile up).
        let touches = self.physics.take_touches();
        self.world.insert_resource(scripting::FrameTouches(touches));
        self.world.update_transforms();
        self.update.run(&mut self.world, dt);
        parts.extend(self.update.timings().iter().cloned());
        // Particles that bump into things stop, bounce or end at the surface.
        if !paused {
            particles::bump(&mut self.world, &self.physics);
        }
        // Shoves scripts asked for.
        let pushes = self.world.resource_mut::<scripting::Pushes>().map(|p| std::mem::take(&mut p.0)).unwrap_or_default();
        for (e, v) in pushes {
            self.physics.push(e, v);
        }
        // Live parts (Rust code built while the editor runs): their tick, after the frame's systems.
        if !paused {
            let said = parts::run(&mut self.world, dt, true);
            self.note(said);
        }
        self.world.update_transforms();
        // What the network did (joins, leaves, refusals) is told as notes; the list starts fresh each frame.
        let net_events = self.world.resource_mut::<net::NetEvents>().map(|n| std::mem::take(&mut n.0)).unwrap_or_default();
        // Kept for a frame for tools that look on (the editor's co-op test).
        self.world.insert_resource(net::LastEvents(net_events.clone()));
        // Things that came over from the host: their models load on the window's next frame.
        if net_events.iter().any(|e| matches!(e, net::NetEvent::Spawned(_))) {
            let folder = self.world.resource::<streaming::Streaming>().map(|s| s.folder.clone()).unwrap_or_else(|| ".".into());
            self.world.insert_resource(streaming::Pending(Some(folder)));
        }
        let net_notes: Vec<String> = net_events
            .into_iter()
            .filter_map(|e| match e {
                net::NetEvent::Joined(_, who) => Some(format!("{who} joined")),
                net::NetEvent::Left(_, who) => Some(format!("{who} left")),
                net::NetEvent::Refused(why) => Some(format!("the host said no: {why}")),
                net::NetEvent::Disconnected(why) => Some(format!("lost the host: {why}")),
                net::NetEvent::Problem(p) => Some(p),
                _ => None,
            })
            .collect();
        self.note(net_notes);
        // What scripts said and got wrong.
        let script_notes = self.world.resource_mut::<scripting::Scripts>().map(|s| std::mem::take(&mut s.notes)).unwrap_or_default();
        self.note(script_notes);
        // Following and orbiting cameras go where their targets ended up this frame.
        let t0 = std::time::Instant::now();
        let notes = cameras::place(&mut self.world, &self.physics, dt);
        parts.push(("camera placing".into(), t0.elapsed().as_secs_f32() * 1000.0));
        self.note(notes);
        self.world.update_transforms();
        // The physics view (the console's physics_view), and debug lines ageing.
        let physics_view = self.world.resource::<console::Console>().is_some_and(|c| c.switch("physics_view"));
        if let Some(mut d) = self.world.remove_resource::<debug::DebugDraw>() {
            d.age(dt);
            if physics_view || d.physics {
                d.draw_physics(&self.world);
            }
            self.world.insert_resource(d);
        }
        let frame_ms = frame_start.elapsed().as_secs_f32() * 1000.0;
        let threads = if profile::timeline_on() { profile::frame_timeline(frame_start, &parts) } else { Vec::new() };
        if let Some(p) = self.world.resource_mut::<profile::Profile>() {
            p.threads = threads;
            for (name, ms) in parts {
                p.add(&name, ms);
            }
            // The window adds the drawing and ends the frame; a game run without one (tests, servers) ends it here.
            p.add("game", frame_ms);
        }
        self.input_mut().end_frame();
    }

    /// The floating origin (`FloatingOrigin`): when the camera is further than `every` metres from (0, 0, 0) across
    /// the ground, the world, its physics and its particles move back under it, so what's near the camera stays
    /// exact (Iron Horizon's lines over 50 miles). Gives how far (0, 0, 0) moved, if it did.
    pub fn recenter(&mut self) -> Option<Vec3> {
        let f = self.world.resource::<FloatingOrigin>().copied().unwrap_or_default();
        if !f.on {
            return None;
        }
        let cam = cameras::showing(&self.world)?;
        let at = view::world_matrix(&self.world, cam).transform_point3(Vec3::ZERO);
        if at.truncate().length() < f.every.max(100.0) {
            return None;
        }
        let snap = f.snap.max(1.0);
        let by = Vec3::new((at.x / snap).round() * snap, (at.y / snap).round() * snap, 0.0);
        self.world.shift_origin(by);
        self.physics.shift_origin(by);
        particles::shift(&mut self.world, by);
        self.world.insert_resource(OriginShifted(by));
        Some(by)
    }

    pub fn note(&mut self, mut problems: Vec<String>) {
        // Kept for `log` (repeats folded); anyone watching through the remote console sees each new one as it
        // happens, and a repeat only at 10, 100, 1000 times (a problem every frame doesn't drown the feed).
        let now = self.world.resource::<hearth_world::Time>().map(|t| t.elapsed).unwrap_or(0.0);
        if self.world.resource::<automation::NoteLog>().is_none() {
            self.world.insert_resource(automation::NoteLog::default());
        }
        let counts: Vec<u64> = match self.world.resource_mut::<automation::NoteLog>() {
            Some(l) => problems.iter().map(|p| l.add(p, now)).collect(),
            None => vec![1; problems.len()],
        };
        if let Some(r) = self.world.resource::<remote::RemoteConsole>() {
            for (p, n) in problems.iter().zip(&counts) {
                if automation::worth_telling(*n) {
                    r.tell_watchers(&if *n > 1 { format!("{p} (x{n})") } else { p.clone() });
                }
            }
        }
        // The game's own list keeps one line per problem too (one already in it isn't added again).
        problems.retain(|p| !self.notes.contains(p));
        // A joined game sends what went wrong to the host too (its co-op lobby shows it under the player).
        if let Some(j) = self.world.resource_mut::<net::Join>() {
            for p in &problems {
                j.say(net::LOG, serde_json::Value::from(p.clone()));
            }
        }
        self.notes.append(&mut problems);
        let len = self.notes.len();
        if len > 200 {
            self.notes.drain(..len - 200);
        }
    }
}


/// Keeps what's near the camera close to (0, 0, 0) in huge worlds (a world resource; on unless turned off).
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FloatingOrigin {
    pub on: bool,
    /// Moves when the camera is this many metres from (0, 0, 0) across the ground (2 km: well under a millimetre
    /// of error anywhere near).
    pub every: f32,
    /// Moves by whole steps of this many metres (so the numbers stay round).
    pub snap: f32,
}

impl Default for FloatingOrigin {
    fn default() -> FloatingOrigin {
        FloatingOrigin { on: true, every: 2000.0, snap: 100.0 }
    }
}

/// The last move of (0, 0, 0) (a world resource): game code keeping positions of its own moves them back by it, or
/// keeps them as whole-world places (`World::global`, `World::local`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OriginShifted(pub Vec3);
