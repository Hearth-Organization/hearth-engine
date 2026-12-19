//! Hearth Engine's editor: build a level with the game's own renderer, physics and sound.
//!
//! The level in the middle (drawn by hearth-render, exactly as the game draws it), what's in it on the left,
//! the chosen thing's settings on the right, notes at the bottom. Undo and redo for everything, Play to try
//! it (physics runs; Stop puts everything back), levels saved safely through hearth-save.
//!
//! The editor is plain data plus `ui()`, so it runs without a window too (the tests draw it into a picture).

pub mod paint;
pub mod anim_pane;
pub mod pad;
pub mod retarget_pane;
pub mod processor_pane;
pub mod coop_pane;
pub mod tests_pane;
pub mod parts_pane;
pub mod ui_pane;
pub mod import_pane;
pub mod levelgen_pane;
pub mod package_pane;
pub mod project_pane;
pub mod pathing_pane;
pub mod pcg_pane;
pub mod particle_pane;
pub mod anim_graph_pane;
pub mod splash;
pub mod audio_pane;
pub mod look;
pub mod blocks;
pub mod graph;
pub mod cine_pane;
pub mod matcanvas_pane;
pub mod keys;
pub mod material_pane;
pub mod prefab_pane;
pub mod crash;
pub mod files;
pub mod hub;
pub mod palette;
pub mod projects;
pub mod scripts;
pub mod settings;
pub mod settings_pane;
pub mod console_pane;
pub mod backup;
pub mod toasts;
pub mod crash_pane;
pub mod firstrun;
pub mod profiler_pane;
pub mod lighting_pane;
pub mod physics_pane;
pub mod sandbox;
pub mod sandbox_pane;
pub mod layered_pane;
pub mod fx_pane;
pub mod sound_graph_pane;
pub mod fracture_pane;
pub mod ability_pane;
pub mod mixer_pane;
pub mod level_dialogs;
pub mod script_console;
pub mod add_component;
pub mod viewport;
pub mod assets_pane;
pub mod voice_pane;
pub mod bridge;
pub mod claude_pane;
pub mod python_pane;
pub mod tabs;

pub use palette::{Command, Palette};

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use glam::{EulerRot, Mat4, Quat, Vec2, Vec3};
use hearth_game::{extract, levels, load_model, resolve, BasicShape, Environment, FromModel, Game, Hidden, Lamp, Model, ModelCache, ModelRef, Primitive, SunLight, View};
use hearth_physics::{Body, Shape, ShapeKind};
use hearth_render::{Camera, GodRays, Renderer, Scene, Sky};
use hearth_world::scene::Registry;
use hearth_world::{Children, Entity, GlobalTransform, Name, Parent, Transform, World};
use serde_json::Value;

/// The editor's own camera (not part of the level).
#[derive(Clone, Copy, Debug)]
pub struct EditorCamera {
    pub eye: Vec3,
    /// Degrees: turning left and right, looking up and down.
    pub yaw: f32,
    pub pitch: f32,
    pub fov: f32,
}

impl Default for EditorCamera {
    fn default() -> EditorCamera {
        EditorCamera { eye: Vec3::new(0.0, -10.0, 5.0), yaw: 0.0, pitch: -22.0, fov: 60.0 }
    }
}

impl EditorCamera {
    pub fn rotation(&self) -> Quat {
        Quat::from_rotation_z(self.yaw.to_radians()) * Quat::from_rotation_x(self.pitch.to_radians())
    }

    pub fn camera(&self) -> Camera {
        let r = self.rotation();
        Camera { eye: self.eye, target: self.eye + r * Vec3::Y, up: r * Vec3::Z, fov: self.fov, near: 0.05, far: 2000.0 }
    }
}

/// What dragging the handles on the chosen thing does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    /// Choose things by clicking (no handles).
    Select,
    Move,
    Turn,
    Size,
}

/// What the "Open", "Save as" and "Add a model" boxes are asking for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asking {
    SaveAs,
    AddModel,
    AddPrefab,
    SavePrefab,
}

/// The terrain paint brush (Terrain › Paint the ground in the view): drag on the chosen terrain to raise it, with
/// Ctrl (or "Dig down") to lower it.
#[derive(Clone, Copy, Debug)]
pub struct TerrainBrush {
    /// How wide (metres from the middle).
    pub radius: f32,
    /// Metres a second at the middle.
    pub strength: f32,
    pub lower: bool,
    /// Where it's over the ground now.
    pub at: Option<Vec3>,
    /// A stroke is going (one undo step when it ends).
    pub stroking: bool,
    /// Painting a kind of ground instead of heights (0: rubbing out, back to the ground's own; k: the terrain's
    /// `layers[k - 1]`). None: raising and lowering.
    pub layer: Option<u8>,
    /// Planting a kind of plant (the terrain's `Plants`, by place in its list); Ctrl takes them away.
    pub plant: Option<usize>,
    /// Cutting caves, cuttings and overhangs (voxels, `hearth_game::terrain_cuts`): drag digs a ball the brush's
    /// size (Ctrl: adds rock), one ball every half a brush moved.
    pub cave: bool,
    /// Where the last ball was cut in this stroke.
    pub last_cut: Option<Vec3>,
}

impl Default for TerrainBrush {
    fn default() -> TerrainBrush {
        TerrainBrush { radius: 4.0, strength: 2.0, lower: false, at: None, stroking: false, layer: None, plant: None, cave: false, last_cut: None }
    }
}

/// Something being sent on its own thread: None until it's done, then the code or why not.
type Sending = std::sync::Arc<std::sync::Mutex<Option<Result<String, String>>>>;

/// A game open in a tab of its own, waiting while another tab is picked (its world isn't stepped: paused).
pub struct GameTab {
    game: Game,
    path: Option<PathBuf>,
    folder: PathBuf,
    selected: Option<Entity>,
    camera: EditorCamera,
    unsaved: bool,
    undo: Vec<Value>,
    redo: Vec<Value>,
    stable: Value,
    playing: Option<Value>,
    last_saved: Value,
}

pub struct Editor {
    pub game: Game,
    /// The other games open in tabs (game tabs: many games in one window), paused while hidden; and where the
    /// picked one sits among them.
    pub game_tabs: Vec<GameTab>,
    pub game_tab_at: usize,
    pub registry: Registry,
    /// The level file (None until it's saved).
    pub path: Option<PathBuf>,
    /// Where relative model files are found (the level's folder).
    pub folder: PathBuf,
    pub selected: Option<Entity>,
    pub camera: EditorCamera,
    /// What went wrong or was done, newest last.
    pub notes: Vec<String>,
    /// Every message, by where it came from and how bad it is, kept in this run's log file (Console and logs).
    pub log: console_pane::Log,
    /// The Console and logs window, when open.
    pub console_pane: Option<console_pane::ConsolePane>,
    /// Changed since the last save.
    pub unsaved: bool,
    undo: Vec<Value>,
    redo: Vec<Value>,
    /// The level as it is now (before the edit in progress): what Undo goes back to.
    stable: Value,
    /// The level before Play (Stop puts it back).
    playing: Option<Value>,
    pub scene: Scene,
    view_texture: Option<(egui::TextureId, [u32; 2])>,
    wanted_view: [u32; 2],
    view_rect: egui::Rect,
    asking: Option<(Asking, String)>,
    frame_time: f32,
    /// What the handles do (keys 1, 2, 3).
    pub tool: Tool,
    /// The bottom panel shows the profiler instead of the notes.
    pub show_profiler: bool,
    /// The bottom panel shows the order systems run in (wins over the profiler).
    pub show_order: bool,
    /// Where the handles were last drawn (the thing's middle, then the ends of x, y and z), in window points.
    pub handle_points: Option<[egui::Pos2; 4]>,
    /// The command palette, while it's open.
    pub palette: Option<Palette>,
    /// Commands run from the palette lately, most recent first.
    pub recent_commands: Vec<Command>,
    /// The left panel shows the files in the level's folder instead of what's in the level.
    pub show_files: bool,
    files: Option<Vec<files::File>>,
    files_search: String,
    /// A file being renamed or moved in the Files tab: the file and the name typed.
    renaming: Option<(files::File, String)>,
    /// The terrain paint brush, while it's on.
    pub brush: Option<TerrainBrush>,
    /// The particle editor, open on this emitter.
    pub particle_editor: Option<Entity>,
    /// The Animation graph window, when open.
    pub anim_graph: Option<anim_graph_pane::AnimGraphPane>,
    /// Small pictures of the project's pictures (None: couldn't be read).
    thumbs: HashMap<PathBuf, Option<egui::TextureHandle>>,
    /// The editor's own settings (File › Settings).
    pub settings: settings::Settings,
    pub show_settings: bool,
    /// The Settings page shown (settings_pane::PAGES).
    pub settings_page: usize,
    /// Check for updates: the newest release's name once GitHub answers.
    pub update_check: Option<Checking>,
    pub show_about: bool,
    /// The Hub (the start page) fills the window instead of the level.
    pub show_hub: bool,
    /// The grey box face picked (Alt+click a face of the chosen grey box).
    pub picked_face: Option<usize>,
    /// How far the grey box buttons push, pull and extrude (metres).
    pub face_step: f32,
    /// The remote console window: the port, what's typed, and what came back.
    pub remote: Option<(u16, String, Vec<String>)>,
    /// The script editor, while it's open.
    pub scripts: Option<scripts::Scripts>,
    /// The animation editor, while it's open.
    pub show_animation: bool,
    /// The Asset Processor window, while it's open.
    pub processor: Option<processor_pane::ProcessorPane>,
    /// The co-op test lobby, when open.
    pub coop: Option<coop_pane::CoopPane>,
    /// The Tests window, when open.
    pub tests: Option<tests_pane::TestsPane>,
    /// The Live parts window, when open.
    pub live_parts: Option<parts_pane::PartsPane>,
    /// The Game UI editor, when open.
    pub ui_editor: Option<ui_pane::UiPane>,
    /// The Import window, when open.
    pub import: Option<import_pane::ImportPane>,
    /// The Level Generator window, when open.
    pub levelgen: Option<levelgen_pane::LevelGenPane>,
    /// The Package window, when open.
    pub package: Option<package_pane::PackagePane>,
    /// The Project settings window, when open.
    pub project_settings: Option<project_pane::ProjectPane>,
    /// The Monster pathing window, when open.
    pub pathing: Option<pathing_pane::PathingPane>,
    /// The Script graph window, when open.
    pub graph: Option<graph::GraphPane>,
    /// The cinematics tool, while it's open.
    pub cine: Option<cine_pane::CinePane>,
    /// The script blocks window, while it's open.
    pub blocks: Option<blocks::Pane>,
    /// The material editor, while it's open.
    pub materials: Option<material_pane::MaterialPane>,
    /// The Material canvas, while it's open.
    pub matcanvas: Option<matcanvas_pane::MatCanvasPane>,
    /// The command whose new keys are being chosen (Settings › Controls and keys: the next key pressed).
    pub key_capture: Option<Command>,
    /// The editor's sound volume last given to the sound (decibels).
    sound_volume_set: Option<f32>,
    /// The graphics API the engine draws with ("Vulkan"), for what the editor says.
    pub graphics_api: String,
    /// The level waiting while a prefab is open on its own.
    pub prefab_edit: Option<prefab_pane::PrefabEditing>,
    /// The inspector asked to open this prefab.
    wants_prefab_edit: Option<String>,
    /// The Project Manager, while it's open.
    pub projects: Option<projects::Projects>,
    /// Where the Project Manager looks (None: `~/.o3de`).
    pub projects_home: Option<PathBuf>,
    /// The welcome (the editor's window opens it on the first run; tools and tests don't).
    pub show_welcome: bool,
    /// A crash report from last time, shown once.
    pub crash_report: Option<(PathBuf, String)>,
    /// The crash screen's note ("What were you doing?") and what sending said (sent on its own thread).
    crash_note: String,
    /// The bottom panel shows the Build tab.
    show_build_tab: bool,
    /// The Hub's Build, and the standalone game it started (its memory measured while it runs).
    pub hub_build: std::sync::Arc<std::sync::Mutex<hub::BuildState>>,
    pub standalone: Option<std::process::Child>,
    pub game_mb: Option<u64>,
    /// The Audio controls window (sound banks and events), when open.
    pub audio_controls: Option<audio_pane::AudioPane>,
    crash_sent: Option<Sending>,
    /// Where the open level's backups go (backup::dir), and when it was last backed up.
    pub backup_dir: PathBuf,
    last_backup: std::time::Instant,
    /// The cards at the top right (toasts).
    pub toasts: Vec<toasts::Toast>,
    watch: toasts::Watch,
    /// The co-op test's join log lines already in Console and logs.
    coop_logged: usize,
    /// Add component, when open (for the picked thing).
    pub add_component: Option<add_component::AddComponent>,
    /// The script console, when open.
    pub script_console: Option<script_console::ScriptConsole>,
    /// New, open and save level dialogs, when one is up.
    pub level_dialog: Option<level_dialogs::LevelDialog>,
    /// The level as last saved or opened (what Save first measures changes against).
    pub last_saved: Value,
    /// Closing was asked for and the changes dealt with: the window closes.
    pub wants_quit: bool,
    /// Audio and mixing, when open.
    pub mixer_pane: Option<mixer_pane::MixerPane>,
    /// The level's sound while it plays in the view (or why there's none).
    pub sound: Option<Result<hearth_audio::Audio<kira::backend::cpal::CpalBackend>, String>>,
    /// Physics settings, when open.
    pub physics_pane: Option<physics_pane::PhysicsPane>,
    /// The sandbox open over the level (changes kept apart from it until merged).
    pub sandbox: Option<sandbox::Sandbox>,
    pub sandbox_pane: Option<sandbox_pane::SandboxPane>,
    /// Layered materials (slabs stacked and mixed).
    pub layered: Option<layered_pane::LayeredPane>,
    /// The effect editor (emitters as stacks of modules).
    pub fx_pane: Option<fx_pane::FxPane>,
    /// Sound graphs (procedural sounds from wired nodes).
    pub sound_graph: Option<sound_graph_pane::SoundGraphPane>,
    /// Destruction, open on the picked thing.
    pub fracture_pane: Option<fracture_pane::FracturePane>,
    /// Retargeting (how motions fit a character, chain by chain), when open.
    pub retarget: Option<retarget_pane::RetargetPane>,
    /// Abilities and combat, open on the project's abilities file.
    pub ability_pane: Option<ability_pane::AbilityPane>,
    /// Every collision shape drawn in the view (Physics › Show colliders in the viewport).
    pub show_colliders: bool,
    /// Lighting and look, when open.
    pub lighting: Option<lighting_pane::LightingPane>,
    /// The Profiler window, when open.
    pub profiler: Option<profiler_pane::ProfilerPane>,
    /// First-run setup's step (firstrun::STEPS).
    pub setup_step: usize,
    /// The level playing full screen in its own window, while it runs.
    pub full_screen: Option<std::process::Child>,
    /// The Asset Processor was paused because a game runs (carried on when it stops).
    paused_for_game: bool,
    /// The Asset Processor's runs whose failures are in the log.
    processor_logged: usize,
    /// The view (the approved Viewport): which way it looks, split into 1, 2 or 4, the extra views, the handle being
    /// dragged, wireframe, and whether this graphics card can draw it; the Viewport options window.
    pub view_kind: viewport::ViewKind,
    pub split: usize,
    pub splits: Vec<viewport::SplitView>,
    pub drag: Option<viewport::HandleDrag>,
    pub wireframe: bool,
    pub can_wireframe: bool,
    pub viewport_pane: bool,
    /// The Assets window (View › Assets), when open.
    pub assets: Option<assets_pane::AssetsPane>,
    /// The Animation window's preview (what it shows, its turn, its picture).
    pub anim_view: anim_pane::AnimView,
    /// Voice Studio, when open.
    pub voice: Option<voice_pane::VoicePane>,
    /// Claude's link to the editor (bridge.rs) and which project it's for.
    pub bridge: Option<bridge::Bridge>,
    pub bridge_for: Option<PathBuf>,
    /// The Claude panel, while it's open.
    pub claude: Option<claude_pane::ClaudePane>,
    /// This frame the Claude panel is drawn in the right-hand panel (not as its own window).
    pub claude_docked: bool,
    /// Things whose changes made while playing stay when Play stops (their numbers in the level as it was).
    pub keep_after_play: std::collections::BTreeSet<u64>,
    /// Let Claude drive (the Play menu): Claude may hold the game's controls through the editor's link while playing.
    /// Off each time the editor starts; never saved.
    pub claude_drives: bool,
    /// The controls Claude is holding now.
    pub driven: hearth_game::input::Driven,
    /// Tools › Python scripts, while open (or while one runs).
    pub python: Option<python_pane::PythonPane>,
}

const MAX_UNDO: usize = 200;

fn fresh_world(cache: ModelCache) -> World {
    let mut w = Game::new("").world;
    w.insert_resource(cache);
    w
}

impl Editor {
    /// An editor with a new level: a floor, a sun and a camera.
    pub fn new(renderer: &mut Renderer) -> Editor {
        let mut game = Game::new("Hearth Editor");
        let mut registry = levels::registry();
        hearth_nav::hunt::register(&mut registry);
        let floor = game.world.spawn_named("Floor", Transform { scale: Vec3::new(40.0, 40.0, 1.0), ..Transform::default() });
        game.world.insert(floor, Primitive { color: [0.35, 0.36, 0.34, 1.0], roughness: 0.9, ..Primitive::new(BasicShape::Plane) });
        game.world.insert(floor, Body::Fixed);
        game.world.insert(floor, Shape::new(ShapeKind::Box { half: Vec3::new(20.0, 20.0, 0.05) }));
        let sun = game.world.spawn_named("Sun", Transform { rotation: Quat::from_euler(EulerRot::XYZ, 0.5, 0.3, 0.0), ..Transform::default() });
        game.world.insert(sun, SunLight::default());
        let cam = game.world.spawn_named("Player camera", Transform::at(Vec3::new(0.0, -6.0, 1.7)));
        game.world.insert(cam, View::default());
        let mut e = Editor {
            game,
            game_tabs: Vec::new(),
            game_tab_at: 0,
            registry,
            path: None,
            folder: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
            selected: None,
            camera: EditorCamera::default(),
            log: console_pane::Log::new(&console_pane::logs_dir()),
            console_pane: None,
            notes: vec!["A new level. Right-drag in the view to look around, WASD to fly while right-dragging.".into()],
            unsaved: false,
            undo: Vec::new(),
            redo: Vec::new(),
            stable: Value::Null,
            playing: None,
            scene: Scene::default(),
            view_texture: None,
            wanted_view: [renderer.width, renderer.height],
            view_rect: egui::Rect::NOTHING,
            asking: None,
            frame_time: 0.0,
            tool: Tool::Move,
            show_profiler: false,
            show_order: false,
            handle_points: None,
            palette: None,
            show_files: false,
            files: None,
            files_search: String::new(),
            renaming: None,
            brush: None,
            particle_editor: None,
            anim_graph: None,
            thumbs: HashMap::new(),
            settings: settings::Settings::load(&settings::default_path()),
            show_settings: false,
            settings_page: 0,
            update_check: None,
            show_about: false,
            show_hub: false,
            picked_face: None,
            face_step: 1.0,
            remote: None,
            scripts: None,
            show_animation: false,
            processor: None,
            coop: None,
            tests: None,
            live_parts: None,
            recent_commands: Vec::new(),
            ui_editor: None,
            import: None,
            levelgen: None,
            package: None,
            project_settings: None,
            pathing: None,
            graph: None,
            cine: None,
            blocks: None,
            materials: None,
            matcanvas: None,
            graphics_api: String::new(),
            key_capture: None,
            sound_volume_set: None,
            prefab_edit: None,
            wants_prefab_edit: None,
            projects: None,
            projects_home: None,
            show_welcome: false,
            crash_report: None,
            crash_note: String::new(),
            show_build_tab: false,
            hub_build: Default::default(),
            standalone: None,
            game_mb: None,
            audio_controls: None,
            crash_sent: None,
            backup_dir: backup::dir(),
            last_backup: std::time::Instant::now(),
            toasts: Vec::new(),
            watch: toasts::Watch::default(),
            setup_step: 0,
            profiler: None,
            lighting: None,
            physics_pane: None,
            sandbox: None,
            sandbox_pane: None,
            layered: None,
            fx_pane: None,
            sound_graph: None,
            fracture_pane: None,
            retarget: None,
            ability_pane: None,
            mixer_pane: None,
            level_dialog: None,
            script_console: None,
            add_component: None,
            last_saved: Value::Null,
            wants_quit: false,
            sound: None,
            show_colliders: false,
            view_kind: viewport::ViewKind::Perspective,
            split: 1,
            splits: Vec::new(),
            drag: None,
            wireframe: false,
            can_wireframe: false,
            viewport_pane: false,
            assets: None,
            anim_view: anim_pane::AnimView::default(),
            voice: None,
            bridge: None,
            bridge_for: None,
            claude: None,
            claude_docked: false,
            keep_after_play: Default::default(),
            claude_drives: false,
            driven: Default::default(),
            python: None,
            coop_logged: 0,
            full_screen: None,
            paused_for_game: false,
            processor_logged: 0,
        };
        if let Some(n) = e.settings.note.take() {
            e.notes.push(n);
        }
        if let Some(p) = &e.settings.problem {
            e.notes.push(format!("Editor settings: {p}"));
        }
        let notes = resolve(&mut e.game.world, renderer, &e.folder.clone());
        e.note_all(notes);
        e.game.world.update_transforms();
        e.stable = e.snapshot();
        e
    }

    /// The world grid's commands (hearth_game::world_grid): split the level into streamed cells next to its file
    /// (`<level>-grid`), bring them back to edit, or build the far proxies again. Splitting and gathering change
    /// files on disk, so the level is saved straight after (undo can't put the files back).
    pub fn world_grid(&mut self, c: Command) {
        use hearth_game::world_grid;
        if self.playing.is_some() {
            self.note("World grid: stop playing first");
            return;
        }
        let Some(path) = self.path.clone() else {
            self.note("World grid: save the level first (its cells are kept next to it)");
            return;
        };
        let dir = path.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| self.folder.clone());
        let name = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "level".into());
        let folder = format!("{}-grid", name.replace(['/', '\\', '.'], "-"));
        let said = match c {
            Command::WorldGridSplit => world_grid::split(&mut self.game.world, &self.registry, &dir, &folder, &world_grid::GridSettings::default()).map(|r| {
                let layers: Vec<String> = r.layers.iter().map(|(n, size, cells)| format!("{n}: {cells} cells of {size} m")).collect();
                self.note_all(r.notes.clone());
                format!("World grid: {} things cut into cells ({}), {} kept in the level, {} far proxies", r.moved, layers.join(", "), r.kept, r.proxies)
            }),
            Command::WorldGridGather => world_grid::gather(&mut self.game.world, &self.registry, &dir).map(|n| format!("World grid: {n} things are back in the level to edit; split again when you're done")),
            _ => {
                let grid = self.game.world.query::<world_grid::WorldGrid>().next().map(|(_, g)| g.folder.clone());
                match grid {
                    Some(f) => world_grid::build_proxies(&self.registry, &dir, &f).map(|(n, notes)| {
                        self.note_all(notes);
                        format!("World grid: {n} far proxies built")
                    }),
                    None => Err("this level has no world grid yet (split it first)".into()),
                }
            }
        };
        match said {
            Ok(text) => {
                self.note(text);
                if c != Command::WorldGridProxies {
                    self.selected = None;
                    self.changed();
                    if let Err(e) = self.save(&path) {
                        self.note(format!("World grid: the level couldn't be saved: {e}"));
                    }
                }
            }
            Err(e) => self.note(format!("World grid: {e}")),
        }
    }

    pub fn world(&self) -> &World {
        &self.game.world
    }

    pub fn note(&mut self, text: impl Into<String>) {
        let text = text.into();
        self.log.push(if self.playing.is_some() { "Game" } else { "Editor" }, &text);
        if console_pane::level_of(&text) == console_pane::Level::Error {
            self.toast(toasts::Toast { title: "Something went wrong".into(), text: text.clone(), kind: toasts::Kind::Bad, made: std::time::Instant::now(), action: Some(("Open the log", toasts::Action::OpenLog)), claude: true });
        }
        self.notes.push(text);
        let n = self.notes.len();
        if n > 300 {
            self.notes.drain(..n - 300);
        }
    }

    fn note_all(&mut self, notes: Vec<String>) {
        for n in notes {
            self.note(n);
        }
    }

    pub fn is_playing(&self) -> bool {
        self.playing.is_some()
    }

    // ---- Undo and redo ----

    pub fn snapshot(&self) -> Value {
        levels::save(&self.game.world, &self.registry)
    }

    /// Call after a change is made: the state before it goes on the undo list.
    pub fn changed(&mut self) {
        if let Some(pe) = &mut self.prefab_edit {
            pe.unsaved = true;
        }
        if self.playing.is_some() {
            return;
        }
        let now = self.snapshot();
        if now == self.stable {
            return;
        }
        let before = std::mem::replace(&mut self.stable, now);
        self.undo.push(before);
        if self.undo.len() > MAX_UNDO {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.unsaved = true;
    }

    fn restore(&mut self, level: &Value, renderer: &mut Renderer) -> Result<(), String> {
        let cache = self.game.world.remove_resource::<ModelCache>().unwrap_or_default();
        let old_selected = self.selected.map(|e| e.index as u64);
        self.game.world = fresh_world(cache);
        self.game.physics = hearth_physics::Physics::new();
        let (ids, notes) = levels::load_ids(&mut self.game.world, renderer, &self.registry, level, &self.folder)?;
        self.note_all(notes);
        self.selected = old_selected.and_then(|i| ids.get(&i).copied());
        Ok(())
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty() && self.playing.is_none()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty() && self.playing.is_none()
    }

    pub fn undo(&mut self, renderer: &mut Renderer) {
        if !self.can_undo() {
            return;
        }
        let Some(before) = self.undo.pop() else { return };
        let now = std::mem::replace(&mut self.stable, before.clone());
        self.redo.push(now);
        if let Err(e) = self.restore(&before, renderer) {
            self.note(format!("couldn't undo: {e}"));
        }
        self.unsaved = true;
    }

    pub fn redo(&mut self, renderer: &mut Renderer) {
        if !self.can_redo() {
            return;
        }
        let Some(next) = self.redo.pop() else { return };
        let now = std::mem::replace(&mut self.stable, next.clone());
        self.undo.push(now);
        if let Err(e) = self.restore(&next, renderer) {
            self.note(format!("couldn't redo: {e}"));
        }
        self.unsaved = true;
    }

    // ---- Adding and removing ----

    /// Where new things go: a few metres in front of the editor camera, on the floor.
    fn spot(&self) -> Vec3 {
        let r = self.camera.rotation();
        let p = self.camera.eye + r * Vec3::Y * 6.0;
        Vec3::new(p.x, p.y, 0.5)
    }

    pub fn add_primitive(&mut self, shape: BasicShape, renderer: &mut Renderer) -> Entity {
        let name = match shape {
            BasicShape::Cube => "Cube",
            BasicShape::Sphere => "Ball",
            BasicShape::Plane => "Plane",
            BasicShape::Cylinder => "Cylinder",
            BasicShape::Cone => "Cone",
            BasicShape::Capsule => "Capsule",
            BasicShape::Torus => "Ring",
            BasicShape::Wedge => "Ramp",
        };
        let at = self.spot();
        let e = self.game.world.spawn_named(name, Transform::at(at));
        self.game.world.insert(e, Primitive::new(shape));
        let kind = match shape {
            BasicShape::Cube => ShapeKind::Box { half: Vec3::splat(0.5) },
            BasicShape::Sphere => ShapeKind::Ball { radius: 0.5 },
            BasicShape::Plane => ShapeKind::Box { half: Vec3::new(0.5, 0.5, 0.01) },
            BasicShape::Cylinder => ShapeKind::Cylinder { half_height: 0.5, radius: 0.5 },
            BasicShape::Cone => ShapeKind::Cone { half_height: 0.5, radius: 0.5 },
            BasicShape::Capsule => ShapeKind::Capsule { half_height: 0.25, radius: 0.25 },
            // A ring rolls like a flat cylinder; a ramp is solid as its own shape.
            BasicShape::Torus => ShapeKind::Cylinder { half_height: 0.125, radius: 0.5 },
            BasicShape::Wedge => {
                let m = hearth_render::shapes::wedge();
                ShapeKind::Mesh { vertices: m.vertices.iter().map(|v| Vec3::from(v.pos)).collect(), triangles: m.indices.chunks(3).map(|t| [t[0], t[1], t[2]]).collect() }
            }
        };
        self.game.world.insert(e, Shape::new(kind));
        // Planes and ramps stay put (a ramp is a mesh shape, which only fixed things can have).
        self.game.world.insert(e, if matches!(shape, BasicShape::Plane | BasicShape::Wedge) { Body::Fixed } else { Body::Dynamic });
        self.after_add(e, renderer)
    }

    pub fn add_lamp(&mut self, renderer: &mut Renderer) -> Entity {
        let e = self.game.world.spawn_named("Lamp", Transform::at(self.spot() + Vec3::Z * 2.0));
        self.game.world.insert(e, Lamp { color: [1.0, 0.8, 0.55], intensity: 6.0, range: 10.0, cone: None, shadows: false, size: 0.0, length: 0.0, width: 0.0 });
        self.after_add(e, renderer)
    }

    pub fn add_sun(&mut self, renderer: &mut Renderer) -> Entity {
        let e = self.game.world.spawn_named("Sun", Transform { rotation: Quat::from_rotation_x(0.4), ..Transform::default() });
        self.game.world.insert(e, SunLight::default());
        self.after_add(e, renderer)
    }

    pub fn add_camera(&mut self, renderer: &mut Renderer) -> Entity {
        let t = Transform { translation: self.camera.eye, rotation: self.camera.rotation(), ..Transform::default() };
        let e = self.game.world.spawn_named("Camera", t);
        self.game.world.insert(e, View::default());
        self.after_add(e, renderer)
    }

    pub fn add_empty(&mut self, renderer: &mut Renderer) -> Entity {
        let e = self.game.world.spawn_named("Empty", Transform::at(self.spot()));
        self.after_add(e, renderer)
    }

    /// Places a copy of a prefab file in front of the camera.
    pub fn add_prefab(&mut self, file: &str, renderer: &mut Renderer) -> Result<Entity, String> {
        let path = if Path::new(file).is_absolute() { PathBuf::from(file) } else { self.folder.join(file) };
        if !path.exists() {
            return Err(format!("there's no prefab at {}", path.display()));
        }
        let name = path.file_name().and_then(|n| n.to_str()).map(|n| n.trim_end_matches(".json").trim_end_matches(".prefab").to_string()).unwrap_or_else(|| "Prefab".into());
        let e = self.game.world.spawn_named(&name, Transform::at(self.spot()));
        self.game.world.insert(e, hearth_game::Prefab { file: file.to_string(), overrides: Default::default() });
        Ok(self.after_add(e, renderer))
    }

    /// Saves the chosen thing and what's under it as a prefab file.
    pub fn save_prefab(&mut self, path: &Path) -> Result<(), String> {
        let e = self.selected.ok_or("choose something to save as a prefab")?;
        hearth_game::prefabs::save(&self.game.world, e, path)?;
        self.note(format!("saved the prefab {}", path.display()));
        Ok(())
    }

    pub fn add_model(&mut self, file: &str, renderer: &mut Renderer) -> Result<Entity, String> {
        let path = if Path::new(file).is_absolute() { PathBuf::from(file) } else { self.folder.join(file) };
        let at = Transform::at(self.spot());
        let (e, notes) = load_model(&mut self.game.world, renderer, &path, at)?;
        // Saved the way it was typed (relative files move with the level's folder).
        self.game.world.insert(e, ModelRef { file: file.to_string() });
        self.game.world.insert(e, hearth_game::Built(file.to_string()));
        self.note_all(notes);
        Ok(self.after_add(e, renderer))
    }

    fn after_add(&mut self, e: Entity, renderer: &mut Renderer) -> Entity {
        // Under the selected empty or thing, if any? No: new things go at the top, where they're easy to find.
        let notes = resolve(&mut self.game.world, renderer, &self.folder.clone());
        self.note_all(notes);
        // Claude's link (for a project: a folder with project.json): its heartbeat and what Claude asked for.
        if self.folder.join("project.json").is_file() {
            self.bridge_frame(renderer);
        }
        self.game.world.update_transforms();
        self.selected = Some(e);
        self.changed();
        e
    }

    pub fn delete_selected(&mut self) {
        if let Some(e) = self.selected.take() {
            if self.game.world.has::<FromModel>(e) {
                self.note("that's part of a model file; delete the whole model instead");
                self.selected = Some(e);
                return;
            }
            self.game.world.despawn(e);
            self.changed();
        }
    }

    /// Copies the selected thing (and what's under it) beside itself.
    pub fn duplicate_selected(&mut self, renderer: &mut Renderer) {
        let Some(e) = self.selected else { return };
        if self.game.world.has::<FromModel>(e) {
            self.note("that's part of a model file; duplicate the whole model instead");
            return;
        }
        // Save just this branch and load it back as new entities.
        let mut keep = std::collections::HashSet::new();
        let mut todo = vec![e];
        while let Some(x) = todo.pop() {
            if self.game.world.has::<FromModel>(x) {
                continue;
            }
            keep.insert(x);
            if let Some(c) = self.game.world.get::<Children>(x) {
                todo.extend(c.0.iter().copied());
            }
        }
        let branch = self.registry.save_where(&self.game.world, |x| keep.contains(&x));
        match levels::load_ids(&mut self.game.world, renderer, &self.registry, &branch, &self.folder.clone()) {
            Ok((ids, notes)) => {
                self.note_all(notes);
                if let Some(&copy) = ids.get(&(e.index as u64)) {
                    let parent = self.game.world.get::<Parent>(e).map(|p| p.0);
                    let _ = self.game.world.set_parent(copy, parent);
                    if let Some(t) = self.game.world.get_mut::<Transform>(copy) {
                        t.translation += Vec3::new(1.0, 0.0, 0.0);
                    }
                    if let Some(n) = self.game.world.get_mut::<Name>(copy) {
                        n.0 = format!("{} copy", n.0);
                    }
                    self.selected = Some(copy);
                }
                self.game.world.update_transforms();
                self.changed();
            }
            Err(err) => self.note(format!("couldn't copy it: {err}")),
        }
    }

    // ---- Files ----

    pub fn save(&mut self, path: &Path) -> Result<(), String> {
        if self.playing.is_some() {
            return Err("stop playing first (what's saved is the level, not the game in progress)".into());
        }
        // In a sandbox, Save keeps the sandbox: the level itself is only changed by merging.
        if self.sandbox.as_ref().is_some_and(|s| s.level == path) {
            let file = self.save_sandbox()?;
            self.note(format!("saved the sandbox ({}); the level itself is untouched", file.display()));
            return Ok(());
        }
        crash::doing("saving the level");
        levels::save_file(&self.game.world, &self.registry, path)?;
        backup::drop_for(&self.backup_dir, path);
        self.last_saved = self.snapshot();
        self.path = Some(path.to_path_buf());
        self.unsaved = false;
        crash::doing("editing");
        self.note(format!("saved {}", path.display()));
        self.remember_level(path);
        Ok(())
    }

    /// Plays the level as it is now in its own full-screen window, the way the finished game runs (the game
    /// launcher next to the editor): the level is written beside the open one as `.playtest-level.json` (hidden from
    /// the file lists), so its models and scripts are found the same way. Nothing in the editor changes.
    pub fn play_full_screen(&mut self) -> Result<std::process::Child, String> {
        let launcher = crate::package_pane::launcher();
        if !launcher.is_file() {
            return Err(format!("the game launcher isn't next to the editor ({})", launcher.display()));
        }
        let folder = self.path.as_ref().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_else(|| self.folder.clone());
        let file = folder.join(".playtest-level.json");
        levels::save_file(&self.game.world, &self.registry, &file)?;
        let title = self.path.as_ref().and_then(|p| p.file_stem()).map(|n| format!("{} (playtest)", n.to_string_lossy())).unwrap_or_else(|| "Playtest".into());
        std::process::Command::new(&launcher).arg(&file).args(["--fullscreen", "--playtest", "--title", &title]).spawn().map_err(|e| format!("couldn't start the game launcher: {e}"))
    }

    /// The picked game's state, swapped with a tab's (the one going out keeps everything, paused).
    fn swap_game(&mut self, t: &mut GameTab) {
        std::mem::swap(&mut self.game, &mut t.game);
        std::mem::swap(&mut self.path, &mut t.path);
        std::mem::swap(&mut self.folder, &mut t.folder);
        std::mem::swap(&mut self.selected, &mut t.selected);
        std::mem::swap(&mut self.camera, &mut t.camera);
        std::mem::swap(&mut self.unsaved, &mut t.unsaved);
        std::mem::swap(&mut self.undo, &mut t.undo);
        std::mem::swap(&mut self.redo, &mut t.redo);
        std::mem::swap(&mut self.stable, &mut t.stable);
        std::mem::swap(&mut self.playing, &mut t.playing);
        std::mem::swap(&mut self.last_saved, &mut t.last_saved);
    }

    /// The game tabs' names in order, and which is picked.
    pub fn game_tab_names(&self) -> (Vec<String>, usize) {
        let name = |p: &Option<PathBuf>| p.as_ref().and_then(|p| p.file_stem()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "Untitled".into());
        let mut names: Vec<String> = self.game_tabs.iter().map(|t| name(&t.path)).collect();
        let at = self.game_tab_at.min(names.len());
        names.insert(at, name(&self.path));
        (names, at)
    }

    /// Opens a level in a game tab of its own (the game open now waits in its tab, paused).
    pub fn open_in_new_tab(&mut self, path: &Path, renderer: &mut Renderer) -> Result<(), String> {
        let mut fresh = GameTab { game: Game::new("Hearth Editor"), path: None, folder: self.folder.clone(), selected: None, camera: EditorCamera::default(), unsaved: false, undo: Vec::new(), redo: Vec::new(), stable: Value::Null, playing: None, last_saved: Value::Null };
        self.swap_game(&mut fresh);
        let at = (self.game_tab_at + 1).min(self.game_tabs.len() + 1);
        self.game_tabs.insert(self.game_tab_at.min(self.game_tabs.len()), fresh);
        self.game_tab_at = at;
        if let Err(e) = self.open(path, renderer) {
            // couldn't open: back to the game that was picked
            let back = self.game_tab_at - 1;
            let mut t = self.game_tabs.remove(back);
            self.swap_game(&mut t);
            self.game_tab_at = back;
            return Err(e);
        }
        Ok(())
    }

    /// Picks game tab `k` (in `game_tab_names`' order).
    pub fn pick_game_tab(&mut self, k: usize) {
        let (names, at) = self.game_tab_names();
        if k == at || k >= names.len() {
            return;
        }
        // the stored list has every tab but the picked one: tab k is stored at k, or k - 1 past the picked one
        let slot = if k < at { k } else { k - 1 };
        let mut t = self.game_tabs.remove(slot);
        self.swap_game(&mut t);
        self.game_tabs.insert(at.min(self.game_tabs.len()), t);
        self.game_tab_at = k;
        self.note(format!("{} picked; the other games wait", names[k]));
    }

    /// Closes a game tab that isn't picked (one with unsaved changes stays, and says so).
    pub fn close_game_tab(&mut self, k: usize) -> Result<(), String> {
        let (names, at) = self.game_tab_names();
        if k == at {
            return Err("pick another tab first".into());
        }
        let slot = if k < at { k } else { k - 1 };
        let t = self.game_tabs.get(slot).ok_or("there's no such tab")?;
        if t.unsaved {
            return Err(format!("{} has changes that aren't saved: pick it and save first", names[k]));
        }
        self.game_tabs.remove(slot);
        if k < at {
            self.game_tab_at -= 1;
        }
        Ok(())
    }

    /// The game tabs along the strip (only when more than one game is open).
    fn game_tabs_ui(&mut self, ui: &mut egui::Ui) {
        let (names, at) = self.game_tab_names();
        if names.len() < 2 {
            return;
        }
        let mut pick = None;
        let mut close = None;
        for (k, n) in names.iter().enumerate() {
            let on = k == at;
            let b = egui::Button::new(egui::RichText::new(format!("▶ {n}")).color(if on { look::TEXT } else { look::DIM })).fill(if on { look::RAISED } else { egui::Color32::TRANSPARENT }).corner_radius(egui::CornerRadius::same(8));
            let r = ui.add(b).on_hover_text(if on { "The game you're working on" } else { "Paused while hidden: pick it to carry on" });
            if r.clicked() {
                pick = Some(k);
            }
            if !on {
                r.context_menu(|ui| {
                    if ui.button("Close this game").clicked() {
                        close = Some(k);
                        ui.close();
                    }
                });
            }
        }
        ui.separator();
        if let Some(k) = pick {
            self.pick_game_tab(k);
        }
        if let Some(k) = close {
            if let Err(e) = self.close_game_tab(k) {
                self.note(e);
            }
        }
    }

    pub fn open(&mut self, path: &Path, renderer: &mut Renderer) -> Result<(), String> {
        crash::doing(&format!("opening {}", path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()));
        let level = match hearth_save::load(path) {
            hearth_save::Loaded::Good(v) => v,
            hearth_save::Loaded::FromBackup(v) => {
                self.note(format!("{} was broken; its backup was opened", path.display()));
                v
            }
            hearth_save::Loaded::Missing => return Err(format!("there's no level at {}", path.display())),
            hearth_save::Loaded::Broken(why) => return Err(why),
        };
        self.playing = None;
        self.folder = path.parent().map(Path::to_path_buf).unwrap_or_else(|| self.folder.clone());
        self.selected = None;
        self.restore(&level, renderer)?;
        // The project's physics (gravity, steps a second, what collides with what).
        let project = hub::project_of(&self.folder).unwrap_or_else(|| self.folder.clone());
        let (physics, problem) = hearth_physics::Settings::load(&project);
        self.game.physics.use_settings(&physics);
        if let Some(p) = problem {
            self.note(format!("the project's physics settings couldn't be read: {p}"));
        }
        self.undo.clear();
        self.redo.clear();
        self.stable = self.snapshot();
        self.path = Some(path.to_path_buf());
        self.unsaved = false;
        self.note(format!("opened {}", path.display()));
        self.last_saved = self.snapshot();
        self.remember_level(path);
        crash::doing("editing");
        Ok(())
    }

    fn remember_level(&mut self, path: &Path) {
        let full = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        self.settings.remember_level(&full);
        self.save_settings();
    }

    fn save_settings(&mut self) {
        if self.settings.problem.is_some() && self.settings.path.as_os_str().is_empty() {
            return; // in memory only
        }
        if let Err(e) = self.settings.save() {
            self.note(e);
        }
    }

    /// How many files to build at once (Settings › Performance: the number set, or automatic from the cores and
    /// the free memory when builds mustn't freeze the computer).
    pub fn build_jobs(&self) -> usize {
        let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
        self.settings.values.jobs(cores, settings_pane::free_mb())
    }

    // ---- Playing ----

    pub fn play(&mut self) {
        if self.playing.is_none() {
            crash::doing("entering Play");
            self.playing = Some(self.snapshot());
            // Cinematics' voice lines and sounds are named from the project's folder.
            let project = hub::project_of(&self.folder).unwrap_or_else(|| self.folder.clone());
            self.game.world.insert_resource(hearth_game::cinematics::ProjectFolder(project));
            // Streamed parts and the world grid's cells are read from the level's own folder, as the game does.
            let dir = self.path.as_ref().and_then(|p| p.parent()).map(|p| p.to_path_buf()).unwrap_or_else(|| self.folder.clone());
            if let Some(s) = self.game.world.resource_mut::<hearth_game::streaming::Streaming>() {
                s.folder = dir;
            }
            self.note("playing: physics runs. Stop puts everything back.");
            crash::doing("playing");
        }
    }

    pub fn stop(&mut self, renderer: &mut Renderer) {
        // Hosting ends with the playtest, and its sound.
        self.stop_coop();
        self.sound = None;
        if let Some(before) = self.playing.take() {
            crash::doing("stopping Play");
            self.driven.release(self.game.input_mut());
            // Live parts' stop runs in the world they played in, before it's put back.
            let said = hearth_game::parts::run(&mut self.game.world, 0.0, false);
            self.note_all(said);
            // What was marked "Keep after Play" goes into the level as it was, as the editor's own change (undo takes
            // it back); everything else is put back.
            let keep = std::mem::take(&mut self.keep_after_play);
            let (level, kept) = keep_from_play(&before, &keep, |id| {
                let e = self.game.world.entities().into_iter().find(|e| e.index as u64 == id)?;
                Some(self.registry.save_one(&self.game.world, e))
            });
            if kept > 0 {
                self.stable = before.clone();
            }
            if let Err(e) = self.restore(&level, renderer) {
                self.note(format!("couldn't put the level back: {e}"));
            }
            if kept > 0 {
                self.changed();
                self.note(format!("stopped; kept what changed in {kept} thing{} (undo takes it back)", if kept == 1 { "" } else { "s" }));
            } else {
                self.note("stopped");
            }
            crash::doing("editing");
        }
    }

    // ---- Each frame ----

    /// Steps the editor (or the game, while playing) and draws the level into the renderer's picture.
    pub fn frame(&mut self, renderer: &mut Renderer, dt: f32) {
        self.frame_time = self.frame_time * 0.9 + dt * 0.1;
        // A level with changes that aren't saved is backed up every two minutes (a crash loses at most that).
        if self.unsaved && self.playing.is_none() && self.last_backup.elapsed().as_secs() >= backup::EVERY_SECS {
            self.last_backup = std::time::Instant::now();
            if let Some(level) = self.path.clone() {
                let made = serde_json::to_string_pretty(&levels::save(&self.game.world, &self.registry)).map_err(|e| e.to_string()).and_then(|t| backup::write(&self.backup_dir, &level, t.as_bytes()));
                if let Err(e) = made {
                    self.note(format!("couldn't back up the level: {e}"));
                }
            }
        }
        let started = std::time::Instant::now();
        let [w, h] = self.wanted_view;
        if w > 0 && h > 0 && (w, h) != (renderer.width, renderer.height) {
            renderer.resize_picture(w, h);
        }
        let notes = resolve(&mut self.game.world, renderer, &self.folder.clone());
        self.note_all(notes);
        // The material editor: the level shows its changes (Live), and its preview is drawn.
        if self.graphics_api.is_empty() {
            self.graphics_api = renderer.graphics_api.clone();
        }
        self.material_frame(renderer);
        self.anim_frame(renderer);
        self.cine_frame(renderer);
        // Lighting and look's before picture (the look it opened with), when it's wanted.
        // The Build's own messages, in Console and logs under Build.
        let said: Vec<String> = self.hub_build.lock().map(|mut b| std::mem::take(&mut b.said)).unwrap_or_default();
        for line in said {
            self.log.push("Build", &line);
        }
        self.lighting_before(renderer);
        // A script stopped at a stop point: the game waits for the Scripts window's Continue.
        let script_stopped = self.game.world.resource::<hearth_game::scripting::ScriptPaused>().is_some();
        // The project's live parts (Rust code built while the editor runs): ready whether or not their window is open.
        let folder = self.folder.clone();
        hearth_game::parts::ensure(&mut self.game.world, &folder);
        if self.playing.is_some() && !script_stopped {
            // Claude's held controls (Let Claude drive), before the game reads its input.
            if self.claude_drives {
                self.driven.step(self.game.input_mut(), dt);
            } else {
                self.driven.release(self.game.input_mut());
            }
            self.game.tick(dt);
            let n = std::mem::take(&mut self.game.notes);
            self.note_all(n);
            // Its sound too.
            self.sound_frame(dt);
        } else {
            self.game.world.update_transforms();
            // Particles move in the editor too, so you can see them.
            let t = self.game.world.resource::<hearth_world::Time>().copied().unwrap_or_default();
            self.game.world.insert_resource(hearth_world::Time { delta: dt, elapsed: t.elapsed + dt as f64, frame: t.frame + 1 });
            hearth_game::particles::system(&mut self.game.world);
            // Cloth hangs in the editor too.
            hearth_game::cloth::system(&mut self.game.world);
            hearth_game::hair::system(&mut self.game.world);
            hearth_game::worn_cloth::system(&mut self.game.world);
            // Builds finish and are swapped in while not playing too.
            let said = hearth_game::parts::run(&mut self.game.world, dt, false);
            self.note_all(said);
        }
        let mut notes = hearth_game::cloth::upload(&mut self.game.world, renderer);
        notes.extend(hearth_game::hair::upload(&mut self.game.world, renderer));
        notes.extend(hearth_game::worn_cloth::upload(&mut self.game.world, renderer));
        notes.extend(hearth_game::video::upload(&mut self.game.world, renderer));
        self.note_all(notes);
        let _ = extract(&self.game.world, &mut self.scene);
        // Physics › Show colliders: every collision shape.
        if self.show_colliders {
            let mut d = hearth_game::debug::DebugDraw::default();
            d.draw_physics(&self.game.world);
            self.scene.lines.extend(d.lines());
        }
        if let Some(p) = &self.pathing {
            self.scene.lines.extend(p.lines());
        }
        let ring = self.brush_lines();
        self.scene.lines.extend(ring);
        if self.playing.is_none() || !self.game.world.query::<View>().any(|_| true) {
            self.scene.camera = self.camera.camera();
        }
        // The view's grid (Viewport options › Show grid) and wireframe (where the graphics card can).
        if self.settings.values.show_grid && self.playing.is_none() {
            self.scene.lines.extend(viewport::grid_lines(self.camera.eye, 40));
        }
        self.scene.wireframe = self.wireframe;
        // Settings › Viewport and play › Graphics in the view: only ever lighter than the level asks.
        let g = &self.settings.values;
        renderer.detail_on_gpu = g.view_detail_on_gpu;
        self.scene.ray_tracing &= g.view_ray_tracing;
        self.scene.shadow_cascades &= g.view_sharp_shadows;
        if !g.view_particles {
            self.scene.particles.clear();
        }
        if !g.view_air {
            self.scene.god_rays = None;
            self.scene.fog = None;
        }
        // Split 2 and Split 4: the other views first, so the picture left is the main view's.
        self.draw_splits(renderer);
        let draw_start = std::time::Instant::now();
        if let Err(e) = renderer.draw_offscreen(&self.scene) {
            self.note(e);
        }
        let drawing = draw_start.elapsed().as_secs_f32() * 1000.0;
        let editor = started.elapsed().as_secs_f32() * 1000.0 - drawing;
        let triangles = renderer.last_triangles;
        let gpu = renderer.gpu_times();
        if let Some(p) = self.game.world.resource_mut::<hearth_game::profile::Profile>() {
            p.add("editor", editor.max(0.0));
            p.add("drawing", drawing);
            // The graphics card's own time for each part (a frame or two behind), kept in recordings too.
            for (name, ms) in gpu {
                p.add(&format!("graphics card: {name}"), ms);
            }
            p.triangles = triangles;
            p.end_frame(dt * 1000.0);
        }
    }

    /// Keeps egui's copy of the renderer's picture up to date (call before `ui` each frame).
    pub fn sync_view_texture(&mut self, egui_renderer: &mut egui_wgpu::Renderer, renderer: &mut Renderer) {
        let size = [renderer.width, renderer.height];
        let view = renderer.picture().create_view(&wgpu::TextureViewDescriptor::default());
        match self.view_texture {
            None => {
                let id = egui_renderer.register_native_texture(renderer.device(), &view, wgpu::FilterMode::Linear);
                self.view_texture = Some((id, size));
            }
            Some((id, old)) if old != size => {
                egui_renderer.update_egui_texture_from_wgpu_texture(renderer.device(), &view, wgpu::FilterMode::Linear, id);
                self.view_texture = Some((id, size));
            }
            Some(_) => {}
        }
        self.sync_split_textures(egui_renderer, renderer);
        self.sync_material_preview(egui_renderer, renderer);
        self.sync_anim_preview(egui_renderer, renderer);
        self.sync_cine_preview(egui_renderer, renderer);
    }

    fn top_of_model(&self, mut e: Entity) -> Entity {
        while self.game.world.has::<FromModel>(e) {
            match self.game.world.get::<Parent>(e) {
                Some(Parent(p)) => e = *p,
                None => break,
            }
        }
        e
    }

    /// The thing under a point in the view (0..1 across and down), nearest first.
    pub fn pick(&self, renderer: &Renderer, at: Vec2) -> Option<Entity> {
        let aspect = renderer.width as f32 / renderer.height.max(1) as f32;
        self.pick_with(&self.scene.camera, aspect, renderer, at)
    }

    /// The thing under a point in a view with this camera.
    pub fn pick_with(&self, camera: &Camera, aspect: f32, renderer: &Renderer, at: Vec2) -> Option<Entity> {
        let inv = camera.view_proj(aspect).inverse();
        let ndc = Vec2::new(at.x * 2.0 - 1.0, 1.0 - at.y * 2.0);
        let near = inv.project_point3(ndc.extend(0.0));
        let far = inv.project_point3(ndc.extend(1.0));
        let dir = (far - near).normalize_or_zero();
        let mut best: Option<(f32, Entity)> = None;
        for (e, m) in self.game.world.query::<Model>() {
            if self.game.world.has::<Hidden>(e) {
                continue;
            }
            let Some((lo, hi)) = renderer.mesh_bounds(m.mesh) else { continue };
            let mat = self.game.world.get::<GlobalTransform>(e).map(|g| g.0).unwrap_or(Mat4::IDENTITY);
            let inv_m = mat.inverse();
            let (o, d) = (inv_m.transform_point3(near), inv_m.transform_vector3(dir));
            if let Some(t) = ray_box(o, d, lo - Vec3::splat(1e-3), hi + Vec3::splat(1e-3)) {
                if best.is_none_or(|(bt, _)| t < bt) {
                    best = Some((t, e));
                }
            }
        }
        best.map(|(_, e)| self.top_of_model(e))
    }

    /// The face of the chosen grey box under a point in the view (0 to 1 across and down).
    pub fn pick_face(&self, renderer: &Renderer, at: Vec2) -> Option<usize> {
        let e = self.selected?;
        let b = self.game.world.get::<hearth_game::WhiteBox>(e)?;
        let aspect = renderer.width as f32 / renderer.height.max(1) as f32;
        let inv = self.scene.camera.view_proj(aspect).inverse();
        let ndc = Vec2::new(at.x * 2.0 - 1.0, 1.0 - at.y * 2.0);
        let (near, far) = (inv.project_point3(ndc.extend(0.0)), inv.project_point3(ndc.extend(1.0)));
        let m = self.game.world.get::<GlobalTransform>(e).map(|g| g.0).unwrap_or(Mat4::IDENTITY).inverse();
        b.ray(m.transform_point3(near), m.transform_vector3((far - near).normalize_or_zero())).map(|(f, _)| f)
    }

    /// A handle on the picked grey box face, sticking out along it: drag it to pull the face out or push it in
    /// (one Undo for each drag).
    fn face_handle(&mut self, ui: &egui::Ui, rect: egui::Rect, renderer: &Renderer) {
        let (Some(e), Some(f)) = (self.selected, self.picked_face) else { return };
        let (Some(b), Some(g)) = (self.game.world.get::<hearth_game::WhiteBox>(e), self.game.world.get::<GlobalTransform>(e)) else { return };
        if f >= b.faces.len() {
            return;
        }
        let vp = self.scene.camera.view_proj(renderer.width as f32 / renderer.height.max(1) as f32) * g.0;
        let screen = |p: Vec3| {
            let c = vp * p.extend(1.0);
            (c.w > 0.01).then(|| egui::pos2(rect.min.x + (c.x / c.w * 0.5 + 0.5) * rect.width(), rect.min.y + (0.5 - c.y / c.w * 0.5) * rect.height()))
        };
        let (mid, n) = (b.center(f), b.normal(f));
        let painter = ui.painter().with_clip_rect(rect);
        // The face's own handle (not when looking straight at it: it would be a dot).
        let face_drag = match (screen(mid), screen(mid + n)) {
            (Some(a), Some(tip)) if (tip - a).length() >= 2.0 => {
                let per_metre = (tip - a).length();
                let dir = (tip - a) / per_metre;
                let end = a + dir * 60.0;
                painter.line_segment([a, end], egui::Stroke::new(3.0, look::EMBER_TEXT));
                let id = ui.scope_id().with(("grey box face handle", e.index, f));
                let r = ui.interact(egui::Rect::from_center_size(end, egui::vec2(22.0, 22.0)), id, egui::Sense::drag());
                // the approved viewport's ember handle
                painter.circle_filled(end, if r.hovered() || r.dragged() { 10.0 } else { 8.0 }, look::EMBER);
                let r = r.on_hover_text("Drag to pull the face out or push it in");
                let by = if r.dragged() { r.drag_delta().dot(dir) / per_metre } else { 0.0 };
                Some((by, r.drag_stopped()))
            }
            _ => None,
        };
        if let Some((by, stopped)) = face_drag {
            if by != 0.0 {
                if let Some(b) = self.game.world.get_mut::<hearth_game::WhiteBox>(e) {
                    b.push(f, by);
                }
            }
            if stopped {
                self.changed();
            }
        }
        // A handle on each of the face's edges: drag one to raise or lower that edge along the face (a ramp, a sloped
        // roof); with Shift, out or in across the face (a wider or narrower end).
        let Some(b) = self.game.world.get::<hearth_game::WhiteBox>(e) else { return };
        let Some(face) = b.faces.get(f).cloned() else { return };
        let corners: Vec<Vec3> = face.iter().map(|&i| Vec3::from(b.points[i as usize])).collect();
        let mut drag: Option<(usize, Vec3)> = None;
        let mut stopped = false;
        let shift = ui.input(|i| i.modifiers.shift);
        for k in 0..corners.len() {
            let mid = (corners[k] + corners[(k + 1) % corners.len()]) * 0.5;
            let way = if shift { (mid - b.center(f)).normalize_or_zero() } else { n };
            let (Some(at), Some(ahead)) = (screen(mid), screen(mid + way)) else { continue };
            let along = ahead - at;
            let per_metre = along.length();
            if per_metre < 2.0 {
                continue;
            }
            let id = ui.scope_id().with(("grey box edge handle", e.index, f, k));
            let r = ui.interact(egui::Rect::from_center_size(at, egui::vec2(18.0, 18.0)), id, egui::Sense::drag());
            let size = if r.hovered() || r.dragged() { 7.0 } else { 5.0 };
            painter.rect_filled(egui::Rect::from_center_size(at, egui::vec2(size * 2.0, size * 2.0)), 2.0, look::TEXT);
            let r = r.on_hover_text("Drag to raise or lower this edge (Shift: out or in across the face)");
            if r.dragged() {
                let by = r.drag_delta().dot(along / per_metre) / per_metre;
                if by != 0.0 {
                    drag = Some((k, way * by));
                }
            }
            stopped |= r.drag_stopped();
        }
        if let Some((k, by)) = drag {
            if let Some(b) = self.game.world.get_mut::<hearth_game::WhiteBox>(e) {
                b.move_edge(f, k, by);
            }
        }
        if stopped {
            self.changed();
        }
    }

    fn draw_picked_face(&self, ui: &egui::Ui, rect: egui::Rect, renderer: &Renderer) {
        let (Some(e), Some(f)) = (self.selected, self.picked_face) else { return };
        let (Some(b), Some(g)) = (self.game.world.get::<hearth_game::WhiteBox>(e), self.game.world.get::<GlobalTransform>(e)) else { return };
        let Some(face) = b.faces.get(f) else { return };
        let vp = self.scene.camera.view_proj(renderer.width as f32 / renderer.height.max(1) as f32) * g.0;
        let pts: Vec<egui::Pos2> = face
            .iter()
            .filter_map(|&i| {
                let c = vp * Vec3::from(b.points[i as usize]).extend(1.0);
                (c.w > 0.01).then(|| egui::pos2(rect.min.x + (c.x / c.w * 0.5 + 0.5) * rect.width(), rect.min.y + (0.5 - c.y / c.w * 0.5) * rect.height()))
            })
            .collect();
        if pts.len() == face.len() {
            // egui fills polygons whose corners go clockwise on screen.
            let mut pts = pts;
            let area: f32 = (0..pts.len()).map(|k| {
                let (a, b) = (pts[k], pts[(k + 1) % pts.len()]);
                a.x * b.y - b.x * a.y
            }).sum();
            if area < 0.0 {
                pts.reverse();
            }
            let painter = ui.painter().with_clip_rect(rect);
            painter.add(egui::Shape::convex_polygon(pts, egui::Color32::from_rgba_unmultiplied(255, 150, 40, 140), egui::Stroke::new(3.0, egui::Color32::from_rgb(255, 200, 90))));
        }
    }

    // ---- The interface ----

    pub fn ui(&mut self, ui: &mut egui::Ui, renderer: &mut Renderer) {
        // set again when the right-hand panel holds the Claude panel this frame
        self.claude_docked = false;
        self.shortcuts(ui, renderer);
        if let Some(f) = self.wants_prefab_edit.take() {
            if let Err(e) = self.edit_prefab(Path::new(&f), renderer) {
                self.note(e);
            }
        }
        // A prefab open on its own: its own screen (the approved prefab editing).
        if self.prefab_edit.is_some() && !self.show_hub {
            self.prefab_screen(ui, renderer);
            self.palette_box(ui, renderer);
            self.settings_screen(ui, renderer);
            self.console_window(ui);
            self.watch_for_toasts();
            self.toasts_area(ui);
            return;
        }
        egui::Panel::top("menu").show(ui, |ui| self.menu(ui, renderer));
        // The tool tabs (HearthEditorShell): the level, then each open tool; the picked one fills the middle.
        if !self.show_hub {
            egui::Panel::top("tabs").frame(egui::Frame::new().fill(look::BACK).inner_margin(egui::Margin::symmetric(8, 4))).show(ui, |ui| {
                ui.horizontal(|ui| {
                    self.game_tabs_ui(ui);
                    tabs::strip(ui);
                });
            });
        }
        let area = ui.available_rect_before_wrap();
        tabs::with(ui.ctx(), |s| s.begin(area));
        if self.show_hub {
            egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| self.hub(ui, renderer));
            self.palette_box(ui, renderer);
            self.projects_box(ui);
            self.settings_screen(ui, renderer);
            self.console_window(ui);
            self.setup_box(ui, renderer);
            self.watch_for_toasts();
            self.toasts_area(ui);
            self.crash_screen(ui, renderer);
            self.pause_processing_for_games();
            self.level_dialog_box(ui, renderer);
            self.about_box(ui, renderer);
            return;
        }
        egui::Panel::bottom("notes").resizable(true).default_size(170.0).frame(egui::Frame::new().fill(look::BACK).inner_margin(egui::Margin { left: 0, right: 0, top: 0, bottom: 10 })).show(ui, |ui| {
            look::card().show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                self.notes_panel(ui, renderer);
            });
        });
        // The approved editor: cards on the dark window (the Scene and Assets on the left, the thing's settings on the
        // right).
        let side = egui::Frame::new().fill(look::BACK).inner_margin(egui::Margin::same(10));
        egui::Panel::left("level").resizable(true).default_size(240.0).frame(side).show(ui, |ui| {
            if self.show_files {
                look::card().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(look::heading("Assets", 14.0));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("Back to the scene").clicked() {
                                self.show_files = false;
                            }
                        });
                    });
                    self.files_panel(ui, renderer);
                });
            } else {
                let count = self.game.world.query::<Name>().filter(|(e, _)| !self.game.world.has::<FromModel>(*e)).count();
                let assets_h = 170.0;
                look::card().show(ui, |ui| {
                    ui.set_max_height((ui.available_height() - assets_h).max(160.0));
                    ui.horizontal(|ui| {
                        ui.label(look::heading("Scene", 14.0));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(egui::RichText::new(count.to_string()).color(look::DIM).small()));
                    });
                    ui.add_space(4.0);
                    self.tree(ui);
                });
                ui.add_space(10.0);
                look::card().show(ui, |ui| {
                    ui.label(look::heading("Assets", 14.0));
                    ui.add_space(4.0);
                    self.asset_tiles(ui);
                });
            }
        });
        egui::Panel::right("settings").resizable(true).default_size(310.0).frame(side).show(ui, |ui| {
            // As approved: the Inspector, and the Claude panel under it on the right when it's open (View › Claude)
            let claude_h = if self.claude.is_some() { (ui.available_height() * 0.45).clamp(280.0, 520.0) } else { 0.0 };
            look::card().show(ui, |ui| {
                ui.set_min_height(ui.available_height() - 28.0 - claude_h);
                ui.set_max_height(ui.available_height() - 28.0 - claude_h);
                egui::ScrollArea::vertical().id_salt("inspector").show(ui, |ui| self.inspector(ui));
            });
            self.claude_docked = true;
            if let Some(mut pane) = self.claude.take() {
                ui.add_space(8.0);
                let folder = self.folder.clone();
                let mut close = false;
                look::card().show(ui, |ui| {
                    ui.set_min_height(claude_h - 36.0);
                    ui.set_max_height(claude_h - 36.0);
                    if let Some(m) = pane.ui(ui, &folder) {
                        ui.ctx().copy_text(m);
                    }
                    close = ui.add(look::pill_button("Close")).on_hover_text("View › Claude opens it again").clicked();
                });
                if !close {
                    self.claude = Some(pane);
                }
            }
        });
        egui::CentralPanel::default().show(ui, |ui| self.viewport(ui, renderer));
        self.asking_box(ui, renderer);
        self.palette_box(ui, renderer);
        self.settings_screen(ui, renderer);
        self.console_window(ui);
        self.about_box(ui, renderer);
        self.remote_box(ui);
        self.scripts_box(ui);
        self.animation_box(ui);
        self.processor_box(ui);
        self.coop_box(ui);
        self.tests_box(ui);
        self.parts_box(ui);
        self.ui_box(ui);
        self.import_box(ui, renderer);
        self.levelgen_box(ui);
        self.package_box(ui);
        self.project_box(ui);
        self.pathing_box(ui);
        self.particle_box(ui);
        self.anim_graph_box(ui);
        self.audio_box(ui);
        if let Some(mut g) = self.graph.take() {
            let folder = self.folder.clone();
            let level = self.path.as_ref().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "this level".into());
            // The block the game just ran (while playing): lit up on the canvas.
            let now = self.game.world.resource::<hearth_world::Time>().map(|t| t.elapsed).unwrap_or(0.0);
            let ran = self.game.world.resource::<hearth_game::scripting::ScriptTrace>().filter(|t| self.playing.is_some() && t.file == g.script_file() && now - t.at < 3.0).map(|t| t.block);
            let playing = self.playing.is_some();
            let mut asked = graph::Asked::default();
            if crate::tabs::shown(ui.ctx(), "Script Canvas") {
                crate::tabs::place(ui.ctx(), egui::Window::new("Script Canvas").title_bar(false).default_size([1580.0, 880.0]).fade_in(false), "Script Canvas").show(ui.ctx(), |ui| {
                    crate::tabs::fill(ui);
                    ui.set_min_size(egui::vec2(1100.0, 640.0));
                    asked = g.ui(ui, &folder, &level, ran, playing);
                });
            }
            if asked.describe {
                let claude = self.claude.get_or_insert_with(claude_pane::ClaudePane::default);
                claude.text = format!("Build the Script Canvas script {} so it does this: ", g.file);
            }
            // Saved: the script goes on its triggers (the things named in its When blocks).
            for (thing, file) in asked.attach {
                match self.game.world.find(&thing) {
                    Some(e) if self.game.world.get::<hearth_game::scripting::Script>(e).is_some_and(|s| s.file == file) => {}
                    Some(e) => {
                        self.game.world.insert(e, hearth_game::scripting::Script { file: file.clone() });
                        self.note(format!("{thing} runs {file} now"));
                        self.changed();
                    }
                    None => g.notes.push(format!("there's nothing called \"{thing}\" in the level to put the script on")),
                }
            }
            if !asked.close {
                self.graph = Some(g);
            }
        }
        self.cinematics_box(ui, renderer);
        self.blocks_box(ui);
        self.material_box(ui);
        self.matcanvas_box(ui);
        self.projects_box(ui);
        self.setup_box(ui, renderer);
        self.watch_for_toasts();
        self.toasts_area(ui);
        self.crash_screen(ui, renderer);
        self.pause_processing_for_games();
        self.level_dialog_box(ui, renderer);
        self.profiler_window(ui, renderer);
        self.lighting_box(ui);
        self.physics_box(ui);
        self.layered_box(ui);
        self.fx_box(ui);
        self.sound_graph_box(ui);
        self.fracture_box(ui);
        self.retarget_box(ui, renderer);
        self.ability_box(ui);
        self.mixer_box(ui);
        self.script_console_box(ui);
        self.add_component_box(ui);
        self.viewport_options(ui);
        self.assets_box(ui, renderer);
        self.sandbox_box(ui, renderer);
        self.voice_box(ui);
        self.claude_box(ui);
        self.python_box(ui);
    }

    /// Settings › Pause asset processing while a game runs: paused while the level plays (in the view, full screen
    /// or standalone), carried on after (only when it paused it itself).
    fn pause_processing_for_games(&mut self) {
        let mut running = self.playing.is_some();
        for child in [&mut self.full_screen, &mut self.standalone] {
            if let Some(c) = child {
                if matches!(c.try_wait(), Ok(None)) {
                    running = true;
                } else {
                    *child = None;
                }
            }
        }
        let want = running && self.settings.values.pause_processing_while_playing;
        if let Some(p) = &self.processor {
            if want && !self.paused_for_game {
                p.paused.store(true, std::sync::atomic::Ordering::SeqCst);
                self.paused_for_game = true;
            } else if !want && self.paused_for_game {
                p.paused.store(false, std::sync::atomic::Ordering::SeqCst);
                self.paused_for_game = false;
            }
        } else {
            self.paused_for_game = false;
        }
    }

    /// Typing console lines into a game running on its own (full screen, or a standalone build).
    fn blocks_box(&mut self, ui: &mut egui::Ui) {
        let Some(b) = &mut self.blocks else { return };
        let mut open = true;
        if crate::tabs::shown(ui.ctx(), "Script blocks") {
            // Laid out as the approved screens: the flame and what it's about, Close on the right, then the blocks.
            crate::tabs::place(ui.ctx(), egui::Window::new("Script blocks").title_bar(false).default_width(860.0).fade_in(false), "Script blocks").show(ui.ctx(), |ui| {
                crate::tabs::fill(ui);
                ui.horizontal(|ui| {
                    let _ = look::flame_tile(ui, 30.0);
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new("Script blocks").strong().color(look::TEXT));
                        let what = b.open.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().trim_end_matches(".blocks.json").to_string()).unwrap_or_else(|| "pick or make a block script".into());
                        ui.label(egui::RichText::new(format!("{what} · {}", if b.unsaved() { "not saved yet" } else { "saved" })).small().color(look::DIM));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(look::pill_button("Close")).on_hover_text("Saves it first").clicked() {
                            open = false;
                        }
                    });
                });
                ui.add_space(8.0);
                look::card().show(ui, |ui| b.ui(ui));
            });
        }
        if !open {
            if b.unsaved() {
                if let Err(e) = b.save() {
                    self.note(e);
                    return;
                }
            }
            self.blocks = None;
        }
    }

    fn scripts_box(&mut self, ui: &mut egui::Ui) {
        let Some(sc) = &mut self.scripts else {
            // No Scripts window: no stop points, and nothing waits.
            self.game.world.remove_resource::<hearth_game::scripting::ScriptStops>();
            self.game.world.remove_resource::<hearth_game::scripting::ScriptPaused>();
            return;
        };
        // The debugger: the window's stop points go to the game; a run that stopped comes to the window.
        let want = sc.stops_for_game();
        if self.game.world.resource::<hearth_game::scripting::ScriptStops>() != Some(&want) {
            self.game.world.insert_resource(want);
        }
        if let Some(p) = self.game.world.remove_resource::<hearth_game::scripting::ScriptPaused>() {
            if sc.open_name().as_deref() != Some(p.file.as_str()) && !sc.unsaved() {
                let path = sc.folder.join(&p.file);
                sc.open_file(&path);
            }
            sc.paused = Some(p);
        }
        let mut open = true;
        if crate::tabs::shown(ui.ctx(), "Scripts") {
            crate::tabs::place(ui.ctx(), egui::Window::new("Scripts").open(&mut open).default_width(760.0).fade_in(false), "Scripts").show(ui.ctx(), |ui| sc.ui(ui));
        }
        if let Some(p) = sc.paused.take() {
            if self.playing.is_some() {
                self.game.world.insert_resource(p);
            }
        }
        if let Some(line) = sc.to_level.take() {
            let said = scripts::send_to_level(&mut self.game.world, &self.folder, &line);
            sc.output.extend(said);
        }
        if !open {
            if sc.unsaved() {
                if let Err(e) = sc.save() {
                    self.note(e);
                    return;
                }
            }
            self.scripts = None;
        }
    }

    fn remote_box(&mut self, ui: &mut egui::Ui) {
        let Some((port, text, log)) = &mut self.remote else { return };
        let mut open = true;
        if crate::tabs::shown(ui.ctx(), "Remote console") {
            crate::tabs::place(ui.ctx(), egui::Window::new("Remote console").open(&mut open).default_width(520.0).fade_in(false), "Remote console").show(ui.ctx(), |ui| {
                crate::tabs::fill(ui);
                ui.horizontal(|ui| {
                    ui.label("The game on this computer, port");
                    ui.add(egui::DragValue::new(port).range(1..=65535));
                });
                egui::ScrollArea::vertical().max_height(240.0).stick_to_bottom(true).show(ui, |ui| {
                    for l in log.iter() {
                        ui.label(egui::RichText::new(l).monospace());
                    }
                });
                let r = ui.add(egui::TextEdit::singleline(text).hint_text("A console line (help lists them)").desired_width(f32::INFINITY));
                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && !text.trim().is_empty() {
                    log.push(format!("> {text}"));
                    log.push(hearth_game::remote::send(*port, text).unwrap_or_else(|e| e));
                    text.clear();
                    r.request_focus();
                }
            });
        }
        if !open {
            self.remote = None;
        }
    }

    fn projects_box(&mut self, ui: &mut egui::Ui) {
        let Some(pm) = &mut self.projects else { return };
        let mut open = true;
        let mut asked = projects::Asked::Nothing;
        let top = ui.ctx().content_rect().center_top() + egui::vec2(0.0, 50.0);
        egui::Window::new("Projects").open(&mut open).collapsible(false).resizable(false).pivot(egui::Align2::CENTER_TOP).default_pos(top).fade_in(false).show(ui.ctx(), |ui| {
            asked = pm.ui(ui);
        });
        if !open {
            self.projects = None;
        }
        if let projects::Asked::Build(project) = &asked {
            self.processor = Some(processor_pane::ProcessorPane::with_jobs(project, self.build_jobs()));
            self.projects = None;
            return;
        }
        if let projects::Asked::OpenLevels(dir) = asked {
            if let Err(e) = std::fs::create_dir_all(&dir) {
                self.note(format!("can't make {}: {e}", dir.display()));
                return;
            }
            self.folder = dir;
            self.show_files = true;
            self.files = None;
            self.projects = None;
            self.note(format!("working in {}", self.folder.display()));
        }
    }

    fn about_box(&mut self, ui: &mut egui::Ui, renderer: &Renderer) {
        if !self.show_about {
            return;
        }
        let mut open = true;
        let frame = egui::Frame::new().fill(look::PANEL).stroke(egui::Stroke::new(1.0, look::LINE)).corner_radius(egui::CornerRadius::same(16)).inner_margin(egui::Margin::same(32)).shadow(egui::epaint::Shadow { offset: [0, 12], blur: 48, spread: 0, color: egui::Color32::from_black_alpha(140) });
        egui::Window::new("About Hearth Engine").title_bar(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO).frame(frame).fade_in(false).show(ui.ctx(), |ui| {
            ui.set_width(520.0);
            ui.vertical_centered(|ui| {
                let _ = look::flame_tile(ui, 84.0);
                ui.add_space(12.0);
                ui.label(look::heading("Hearth Engine", 26.0));
                ui.add_space(6.0);
                let build = option_env!("GITHUB_RUN_NUMBER").map(|n| format!(" · build {n}")).unwrap_or_default();
                ui.label(egui::RichText::new(format!("Version {}{build} · {}", hearth_game::VERSION, about_os())).color(look::SOFT));
                ui.add_space(8.0);
                ui.label(egui::RichText::new("Made by Dragongamer9 for Hearth OS. All in Rust (Apache 2.0 or MIT), the same engine as the O3DE-based Hearth Engine, with Hearth's own look, tools and laptop tuning.").color(look::DIM));
                ui.label(egui::RichText::new(format!("{} · {}", renderer.adapter_name, renderer.ray_tracing_note)).color(look::FAINT).small());
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    let links = [("Source code", "https://github.com/Hearth-Organization/hearth-engine"), ("Licenses", "https://github.com/Hearth-Organization/hearth-engine/blob/hearth/main/hearth-rust/BORROWED.md"), ("What's new", "https://github.com/Hearth-Organization/hearth-engine/releases")];
                    let width: f32 = links.iter().map(|(t, _)| t.len() as f32 * 7.5 + 16.0).sum();
                    ui.add_space(((ui.available_width() - width) / 2.0).max(0.0));
                    for (text, url) in links {
                        if ui.add(egui::Label::new(egui::RichText::new(text).color(look::EMBER_TEXT).underline()).sense(egui::Sense::click())).on_hover_text(url).clicked() {
                            if let Err(e) = open_link(url) {
                                ui.ctx().copy_text(url.to_string());
                                self.note(format!("Couldn't open {url} ({e}); it's copied, paste it in a browser."));
                            }
                        }
                    }
                });
                ui.add_space(12.0);
                if ui.add(look::pill_button("Close").min_size(egui::vec2(76.0, 32.0))).clicked() {
                    open = false;
                }
            });
        });
        self.show_about = open;
    }

    fn shortcuts(&mut self, ui: &mut egui::Ui, renderer: &mut Renderer) {
        let open = ui.input_mut(|i| {
            i.consume_key(egui::Modifiers::COMMAND, egui::Key::K) | i.consume_key(egui::Modifiers::COMMAND, egui::Key::P) | i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::P) | i.consume_key(egui::Modifiers::NONE, egui::Key::F1)
        });
        if open {
            self.palette = if self.palette.is_some() { None } else { Some(Palette::default()) };
        }
        if self.palette.is_some() || ui.ctx().egui_wants_keyboard_input() || self.key_capture.is_some() {
            return;
        }
        // The keys the person gave commands (Settings › Controls and keys) come first.
        let mine: Vec<(Command, egui::Modifiers, egui::Key)> = self.settings.values.keys.iter().filter_map(|(name, k)| Some((keys::command_named(name)?, keys::parse(k)?))).map(|(c, (m, k))| (c, m, k)).collect();
        for (c, m, k) in mine {
            if ui.input_mut(|i| i.consume_key(m, k)) && self.can(c) {
                self.run(c, renderer);
            }
        }
        // A command whose keys were changed doesn't answer its usual ones any more.
        let usual = |c: Command| !self.settings.values.keys.contains_key(&format!("{c:?}"));
        let (u_standalone, u_full, u_play) = (usual(Command::PlayStandalone), usual(Command::PlayFullScreen), usual(Command::Play));
        let (u_select, u_move, u_turn, u_size, u_x, u_f) = (usual(Command::ToolSelect), usual(Command::ToolMove), usual(Command::ToolTurn), usual(Command::ToolSize), usual(Command::WorldLocal), usual(Command::FocusSelection));
        let (u_new, u_open, u_gen, u_build) = (usual(Command::NewLevel), usual(Command::Open), usual(Command::LevelGenerator), usual(Command::Build));
        let (u_undo, u_redo, u_dup, u_del, u_save) = (usual(Command::Undo), usual(Command::Redo), usual(Command::Duplicate), usual(Command::Delete), usual(Command::Save));
        if u_standalone && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::F11)) {
            self.run(Command::PlayStandalone, renderer);
        } else if u_full && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F11)) {
            self.run(Command::PlayFullScreen, renderer);
        }
        if u_play && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::G)) {
            if self.playing.is_some() {
                self.stop(renderer);
            } else {
                self.play();
            }
        }
        use egui::{Key, Modifiers};
        // The approved Viewport's keys: Q W E R (and 1 2 3), X world or local, F focus. Not while flying with the
        // right mouse button (W A S D Q E move the camera then).
        let flying = ui.input(|i| i.pointer.secondary_down());
        let (tool, x, f) = ui.input(|i| {
            let plain = i.modifiers.is_none();
            let p = |k: Key| plain && !flying && i.key_pressed(k);
            let tool = if u_move && (p(Key::Num1) || p(Key::W)) {
                Some(Tool::Move)
            } else if u_turn && (p(Key::Num2) || p(Key::E)) {
                Some(Tool::Turn)
            } else if u_size && (p(Key::Num3) || p(Key::R)) {
                Some(Tool::Size)
            } else if u_select && p(Key::Q) {
                Some(Tool::Select)
            } else {
                None
            };
            (tool, u_x && p(Key::X), u_f && p(Key::F))
        });
        if let Some(t) = tool {
            self.tool = t;
            self.brush = None;
        }
        if x {
            self.run(Command::WorldLocal, renderer);
        }
        if f {
            self.run(Command::FocusSelection, renderer);
        }
        // The approved menus' keys: a new level, open one, the Level Generator, build.
        let (new, open, gen, build) = ui.input_mut(|i| {
            (
                i.consume_key(Modifiers::COMMAND, Key::N),
                i.consume_key(Modifiers::COMMAND, Key::O),
                i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::L),
                i.consume_key(Modifiers::COMMAND, Key::B),
            )
        });
        for (pressed, c) in [(new && u_new, Command::NewLevel), (open && u_open, Command::Open), (gen && u_gen, Command::LevelGenerator), (build && u_build, Command::Build)] {
            if pressed {
                self.run(c, renderer);
            }
        }
        let (undo, redo, redo2, dup, del, save) = ui.input_mut(|i| {
            (
                i.consume_key(Modifiers::COMMAND, Key::Z),
                i.consume_key(Modifiers::COMMAND, Key::Y),
                i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z),
                i.consume_key(Modifiers::COMMAND, Key::D),
                i.consume_key(Modifiers::NONE, Key::Delete),
                i.consume_key(Modifiers::COMMAND, Key::S),
            )
        });
        if undo && u_undo {
            self.undo(renderer);
        }
        if (redo || redo2) && u_redo {
            self.redo(renderer);
        }
        if dup && u_dup {
            self.duplicate_selected(renderer);
        }
        if del && u_del {
            self.delete_selected();
        }
        if save && u_save {
            self.save_or_ask();
        }
    }

    fn save_or_ask(&mut self) {
        if self.prefab_edit.is_some() {
            if let Err(e) = self.save_open_prefab() {
                self.note(e);
            }
            return;
        }
        match self.path.clone() {
            Some(p) => {
                if let Err(e) = self.save(&p) {
                    self.note(e);
                }
            }
            None => self.asking = Some((Asking::SaveAs, self.folder.join("level.json").to_string_lossy().into_owned())),
        }
    }

    /// Whether a command can be used now (greyed out in the menus, left out of the palette when not).
    pub fn can(&self, c: Command) -> bool {
        let sel = self.selected.is_some();
        match c {
            Command::Undo => self.can_undo(),
            Command::Redo => self.can_redo(),
            Command::Duplicate | Command::Delete | Command::SavePrefab => sel,
            Command::Unpack => self.selected.is_some_and(|e| self.game.world.has::<hearth_game::Prefab>(e)),
            Command::Play => self.playing.is_none(),
            Command::Stop => self.playing.is_some(),
            Command::Wireframe => self.can_wireframe,
            Command::FocusSelection => sel,
            Command::PlayHere => self.playing.is_none(),
            Command::ParticleEditor => self.selected.is_some_and(|e| self.game.world.has::<hearth_game::ParticleEmitter>(e)),
            Command::WorldGridSplit => self.playing.is_none() && self.path.is_some() && self.game.world.query::<hearth_game::world_grid::WorldGrid>().next().is_none(),
            Command::WorldGridGather | Command::WorldGridProxies => self.playing.is_none() && self.game.world.query::<hearth_game::world_grid::WorldGrid>().next().is_some(),
            _ => true,
        }
    }

    fn rename(&mut self, e: Entity, name: &str) {
        if let Some(n) = self.game.world.get_mut::<Name>(e) {
            n.0 = name.to_string();
        }
    }

    /// Does what a menu item or the palette asked for.
    pub fn run(&mut self, c: Command, renderer: &mut Renderer) {
        if !self.can(c) {
            return;
        }
        // One command is one step to undo, however many changes it makes.
        let steps = self.undo.len();
        self.run_steps(c, renderer);
        if self.undo.len() > steps + 1 {
            self.undo.truncate(steps + 1);
        }
    }

    fn run_steps(&mut self, c: Command, renderer: &mut Renderer) {
        match c {
            Command::NewLevel => {
                let project = hub::project_of(&self.folder).unwrap_or_else(|| self.folder.clone());
                let n = files::scan(&project).iter().filter(|f| f.kind == files::Kind::Level).count();
                self.level_dialog = Some(level_dialogs::LevelDialog::New { name: format!("Level{n}"), start: level_dialogs::Start::Empty });
            }
            Command::Open => self.level_dialog = Some(level_dialogs::LevelDialog::Open { search: String::new(), picked: None }),
            Command::Save => self.save_or_ask(),
            Command::SaveAs => {
                let p = self.path.clone().unwrap_or_else(|| self.folder.join("level.json"));
                self.asking = Some((Asking::SaveAs, p.to_string_lossy().into_owned()));
            }
            Command::Undo => self.undo(renderer),
            Command::Redo => self.redo(renderer),
            Command::Duplicate => self.duplicate_selected(renderer),
            Command::Delete => self.delete_selected(),
            Command::SavePrefab => {
                let name = self.selected.and_then(|e| self.game.world.get::<Name>(e)).map(|n| n.0.to_lowercase().replace(' ', "-")).unwrap_or_else(|| "prefab".into());
                self.asking = Some((Asking::SavePrefab, self.folder.join(format!("{name}.prefab.json")).to_string_lossy().into_owned()));
            }
            Command::Unpack => {
                if let Some(e) = self.selected {
                    hearth_game::prefabs::unpack(&mut self.game.world, e);
                    self.changed();
                }
            }
            Command::AddCube => {
                self.add_primitive(BasicShape::Cube, renderer);
            }
            Command::AddBall => {
                self.add_primitive(BasicShape::Sphere, renderer);
            }
            Command::AddPlane => {
                self.add_primitive(BasicShape::Plane, renderer);
            }
            Command::AddLamp => {
                self.add_lamp(renderer);
            }
            Command::AddSpot => {
                let e = self.add_lamp(renderer);
                if let Some(l) = self.game.world.get_mut::<Lamp>(e) {
                    l.cone = Some([25.0, 35.0]);
                }
                self.rename(e, "Spot light");
                self.changed();
            }
            Command::AddSun => {
                self.add_sun(renderer);
            }
            Command::AddCamera => {
                self.add_camera(renderer);
            }
            Command::AddEmpty => {
                self.add_empty(renderer);
            }
            Command::WorldGridSplit | Command::WorldGridGather | Command::WorldGridProxies => self.world_grid(c),
            Command::AddTree => {
                let e = self.add_empty(renderer);
                self.game.world.insert(e, hearth_game::trees::GrownTree::default());
                self.rename(e, "Tree");
                self.changed();
            }
            Command::AddScatter => {
                let e = self.add_empty(renderer);
                // The rail-side rules when there's a track to follow; otherwise trees on the ground.
                let track = self.game.world.query::<hearth_game::rails::Track>().find_map(|(t, _)| self.game.world.get::<Name>(t).map(|n| n.0.clone()));
                let graph = match track {
                    Some(t) => hearth_game::pcg::PcgGraph::rail_side(&t),
                    None => {
                        let mut g = hearth_game::pcg::PcgGraph::default();
                        let ground = g.add(hearth_game::pcg::PcgRule::OnGround { per_100m2: 1.0 }, &[]);
                        let shaped = g.add(hearth_game::pcg::PcgRule::Shape { yaw: true, min_scale: 0.8, max_scale: 1.3, jitter: 0.5, on_ground: true }, &[ground]);
                        g.add(hearth_game::pcg::PcgRule::Place { model: String::new(), shape: Some(BasicShape::Cone), color: [0.12, 0.35, 0.12, 1.0] }, &[shaped]);
                        g
                    }
                };
                self.game.world.insert(e, graph);
                self.rename(e, "Scatter rules");
                self.changed();
            }
            Command::AddWhiteBox => {
                let e = self.add_empty(renderer);
                if let Some(t) = self.game.world.get_mut::<Transform>(e) {
                    t.translation.z = 0.0;
                }
                self.game.world.insert(e, hearth_game::WhiteBox::cube(Vec3::new(4.0, 4.0, 3.0)));
                self.rename(e, "Grey box");
                self.picked_face = Some(1);
                self.changed();
            }
            Command::AddTerrain => {
                let e = self.add_empty(renderer);
                if let Some(t) = self.game.world.get_mut::<Transform>(e) {
                    t.translation = Vec3::ZERO;
                }
                self.game.world.insert(e, hearth_game::Terrain::default());
                self.rename(e, "Terrain");
                self.changed();
            }
            Command::AddBlood | Command::AddMould | Command::AddWetSpot => {
                let (label, stain) = match c {
                    Command::AddBlood => ("Blood", hearth_game::Stain::blood()),
                    Command::AddMould => ("Mould", hearth_game::Stain::mould()),
                    _ => ("Wet spot", hearth_game::Stain::wet()),
                };
                let e = self.add_empty(renderer);
                if let Some(t) = self.game.world.get_mut::<Transform>(e) {
                    t.translation.z = 0.0;
                    t.scale = Vec3::new(1.5, 1.5, 0.6);
                }
                self.game.world.insert(e, stain);
                self.rename(e, label);
                self.changed();
            }
            Command::AddSparks | Command::AddDust | Command::AddSmoke | Command::AddRain => {
                let (label, emitter) = match c {
                    Command::AddSparks => ("Sparks", hearth_game::ParticleEmitter::sparks()),
                    Command::AddDust => ("Dust in the air", hearth_game::ParticleEmitter::dust()),
                    Command::AddRain => ("Rain", hearth_game::ParticleEmitter::rain()),
                    _ => ("Smoke", hearth_game::ParticleEmitter::smoke()),
                };
                let e = self.add_empty(renderer);
                self.game.world.insert(e, emitter);
                self.rename(e, label);
                self.changed();
            }
            Command::AddModel => self.asking = Some((Asking::AddModel, String::new())),
            Command::AddPrefab => self.asking = Some((Asking::AddPrefab, String::new())),
            Command::ToolSelect => self.tool = Tool::Select,
            Command::WorldLocal => {
                self.settings.values.local_axes = !self.settings.values.local_axes;
                self.save_view_settings();
            }
            Command::Snap => {
                self.settings.values.snap = !self.settings.values.snap;
                self.save_view_settings();
            }
            Command::Wireframe => self.wireframe = !self.wireframe,
            Command::FocusSelection => self.focus_selection(renderer),
            Command::PlayHere => self.play_here(),
            Command::SplitOne => self.set_split(1),
            Command::SplitTwo => self.set_split(2),
            Command::SplitFour => self.set_split(4),
            Command::ViewportOptions => self.viewport_pane = true,
            Command::Assets => self.assets = Some(assets_pane::AssetsPane::new(&self.folder)),
            Command::VoiceStudio => self.voice = Some(voice_pane::VoicePane::new(&self.folder)),
            Command::Claude => self.claude = Some(claude_pane::ClaudePane::default()),
            Command::PythonScripts => self.python = Some(python_pane::PythonPane { scripts: python_pane::scripts_in(&self.folder), running: Vec::new() }),
            Command::ToolMove => self.tool = Tool::Move,
            Command::ToolTurn => self.tool = Tool::Turn,
            Command::ToolSize => self.tool = Tool::Size,
            Command::Play => self.play(),
            Command::Build => {
                if !self.hub_build.lock().map(|b| b.running).unwrap_or(false) {
                    let (state, project) = (self.hub_build.clone(), hub::project_of(&self.folder).unwrap_or_else(|| self.folder.clone()));
                    std::thread::spawn(move || hub::build_project(&project, &state));
                    self.note("building: the project, its levels and prefabs, its files, the launcher");
                }
            }
            Command::PlayStandalone => match self.path.clone() {
                Some(level) => match std::process::Command::new(package_pane::launcher()).arg(&level).arg("--windowed").spawn() {
                    Ok(child) => {
                        self.standalone = Some(child);
                        self.note("the saved level is playing in its own window");
                    }
                    Err(e) => self.note(format!("couldn't start the game launcher: {e}")),
                },
                None => self.note("Save the level first: the standalone window plays the saved one."),
            },
            Command::PlayFullScreen => match self.play_full_screen() {
                Ok(child) => {
                    self.full_screen = Some(child);
                    self.note("playing full screen in its own window (Esc or Alt+F4 to come back)");
                }
                Err(e) => self.note(e),
            },
            Command::Stop => self.stop(renderer),
            Command::ShowNotes => {
                self.show_profiler = false;
                self.show_order = false;
            }
            Command::ShowProfiler => {
                self.show_profiler = true;
                self.show_order = false;
                self.profiler = Some(profiler_pane::ProfilerPane::default());
            }
            Command::ShowOrder => self.show_order = true,
            Command::ShowFiles => {
                self.show_files = true;
                self.files = None;
            }
            Command::ShowLevel => self.show_files = false,
            Command::Settings => self.show_settings = true,
            Command::PhysicsSettings => {
                let project = hub::project_of(&self.folder).unwrap_or_else(|| self.folder.clone());
                let (settings, problem) = hearth_physics::Settings::load(&project);
                self.physics_pane = Some(physics_pane::PhysicsPane { settings, problem });
            }
            Command::Sandbox => self.sandbox_pane = Some(sandbox_pane::SandboxPane::default()),
            Command::LayeredMaterials => {
                let project = hub::project_of(&self.folder).unwrap_or_else(|| self.folder.clone());
                self.layered = Some(layered_pane::LayeredPane::new(&project));
            }
            Command::Effects => self.open_fx(),
            Command::SoundGraphs => {
                let project = hub::project_of(&self.folder).unwrap_or_else(|| self.folder.clone());
                self.sound_graph = Some(sound_graph_pane::SoundGraphPane::new(&project));
            }
            Command::Destruction => self.open_destruction(),
            Command::Retargeting => self.open_retargeting(),
            Command::Abilities => {
                let project = hub::project_of(&self.folder).unwrap_or_else(|| self.folder.clone());
                self.ability_pane = Some(ability_pane::AbilityPane::open(&project));
            }
            Command::AddComponent => self.add_component = Some(add_component::AddComponent::default()),
            Command::ScriptConsole => self.script_console = Some(script_console::ScriptConsole::default()),
            Command::AudioMixing => self.mixer_pane = Some(mixer_pane::MixerPane::default()),
            Command::Lighting => self.lighting = Some(lighting_pane::LightingPane::new(&self.game.world.resource::<Environment>().copied().unwrap_or_default())),
            Command::ConsoleAndLogs => self.console_pane = Some(console_pane::ConsolePane::default()),
            Command::About => self.show_about = true,
            Command::Hub => self.show_hub = !self.show_hub,
            Command::Animation => self.show_animation = true,
            Command::AssetProcessor => self.processor = Some(processor_pane::ProcessorPane::with_jobs(&self.folder, self.build_jobs())),
            Command::CoopTest => self.coop = Some(coop_pane::CoopPane::default()),
            Command::RunTests => self.tests = Some(tests_pane::TestsPane::default()),
            Command::LiveParts => self.live_parts = Some(parts_pane::PartsPane::default()),
            Command::GameUi => self.ui_editor = Some(ui_pane::UiPane::default()),
            Command::Import => self.import = Some(import_pane::ImportPane::default()),
            Command::LevelGenerator => self.levelgen = Some(levelgen_pane::LevelGenPane::default()),
            Command::Package => self.package = Some(package_pane::PackagePane::new(&self.folder)),
            Command::Pathing => self.pathing = Some(pathing_pane::PathingPane::default()),
            Command::AudioControls => {
                let project = hub::project_of(&self.folder).unwrap_or_else(|| self.folder.clone());
                self.audio_controls = Some(audio_pane::AudioPane::new(&project));
            }
            Command::AnimGraph => match self.selected.filter(|&e| self.game.world.has::<hearth_game::Animator>(e) || self.game.world.has::<hearth_game::ModelNodes>(e)) {
                Some(e) => self.anim_graph = Some(anim_graph_pane::AnimGraphPane { entity: e, picked: anim_graph_pane::Picked::Nothing, new_value: String::new() }),
                None => self.note("Pick an animated model first (one with clips, or an Animator)."),
            },
            Command::ParticleEditor => match self.selected.filter(|&e| self.game.world.has::<hearth_game::ParticleEmitter>(e)) {
                Some(e) => self.particle_editor = Some(e),
                None => self.note("Pick something with particles first (Add › Particles makes some)."),
            },
            Command::ProjectSettings => self.project_settings = Some(project_pane::ProjectPane::new(&self.folder)),
            Command::ScriptGraph => self.graph = Some(graph::GraphPane::new(&self.folder)),
            Command::Materials => self.materials = Some(material_pane::MaterialPane::new(&self.folder)),
            Command::MaterialCanvas => self.matcanvas = Some(matcanvas_pane::MatCanvasPane::new(&self.folder)),
            Command::MaterialLibrary => {
                let said = match hearth_game::materials::write_library(&self.folder) {
                    Ok(w) if w.is_empty() => "the project has the whole material library already".to_string(),
                    Ok(w) => format!("added {} materials to materials/ (concrete, wood, steel, glass and more)", w.len()),
                    Err(e) => e,
                };
                self.note(said);
            }
            Command::ScriptBlocks => self.blocks = Some(blocks::Pane::new(&self.folder)),
            Command::Cinematics => self.cine = Some(cine_pane::CinePane::default()),
            Command::Scripts => self.scripts = Some(scripts::Scripts::new(&self.folder)),
            Command::RemoteConsole => self.remote = Some((hearth_game::remote::PORT, String::new(), Vec::new())),
            Command::CheckFiles => {
                let reports = hearth_game::serialize::check_folder(&self.folder);
                let bad = reports.iter().filter(|r| !r.ok()).count();
                let lines: Vec<String> = reports.iter().map(|r| r.line()).collect();
                self.note_all(lines);
                self.note(format!("checked {} level and prefab files in {}: {bad} broken", reports.len(), self.folder.display()));
                self.show_profiler = false;
                self.show_order = false;
            }
            Command::Projects => self.projects = Some(projects::Projects::open(self.projects_home.clone())),
            Command::Welcome => self.show_welcome = true,
            Command::RayTracing => {
                if let Some(env) = self.game.world.resource_mut::<Environment>() {
                    env.ray_tracing = !env.ray_tracing;
                    let on = env.ray_tracing;
                    self.changed();
                    self.note(if on { "Ray tracing on (where the graphics card has it)." } else { "Ray tracing off." });
                }
            }
        }
    }

    /// A command's keys now (the person's from Settings › Controls and keys, else the usual ones).
    pub fn key_of(&self, c: Command) -> String {
        keys::of(c, &self.settings.values.keys)
    }

    /// A menu item for a command: its name, its keys, greyed out when it can't be used.
    fn item(&mut self, ui: &mut egui::Ui, c: Command, name: &str, renderer: &mut Renderer) {
        let keys = self.key_of(c);
        // The keys on the right, as the approved menus show them.
        let b = egui::Button::new(name).shortcut_text(egui::RichText::new(keys).monospace().color(look::DIM));
        let r = ui.add_enabled(self.can(c), b);
        if r.clicked() {
            self.run(c, renderer);
        }
        if let Some(why) = self.why_not(c) {
            r.on_disabled_hover_text(why);
        }
    }

    /// Why a command can't be used now (shown on its greyed menu item).
    pub fn why_not(&self, c: Command) -> Option<&'static str> {
        if self.can(c) {
            return None;
        }
        Some(match c {
            Command::Wireframe => "This graphics card (or its driver) can't draw lines, so wireframe can't be shown",
            Command::FocusSelection | Command::Duplicate | Command::Delete | Command::SavePrefab => "Choose something first",
            Command::PlayHere | Command::Play => "Already playing: Stop first",
            Command::Stop => "Not playing",
            Command::Undo => "Nothing to undo",
            Command::Redo => "Nothing to redo",
            Command::Unpack => "Choose a prefab first",
            Command::ParticleEditor => "Choose something with particles first (Add › Particles makes some)",
            Command::WorldGridSplit if self.playing.is_some() => "Stop playing first",
            Command::WorldGridSplit if self.path.is_none() => "Save the level first: its cells are kept next to it",
            Command::WorldGridSplit => "This level is already split: bring the cells back in first",
            Command::WorldGridGather | Command::WorldGridProxies if self.playing.is_some() => "Stop playing first",
            Command::WorldGridGather | Command::WorldGridProxies => "This level has no world grid yet (split it first)",
            _ => "Can't be used right now",
        })
    }

    fn menu(&mut self, ui: &mut egui::Ui, renderer: &mut Renderer) {
        // The approved editor's header: the flame and what's open, the menus, then search, the build, Build and
        // the Play split button on the right.
        egui::Frame::new().inner_margin(egui::Margin::symmetric(8, 6)).show(ui, |ui| {
            ui.horizontal(|ui| {
                look::flame_tile(ui, 30.0);
                ui.vertical(|ui| {
                    let project = hub::project_of(&self.folder).map(|p| hearth_project::project_name(&p)).unwrap_or_else(|| "Hearth Engine".into());
                    ui.label(egui::RichText::new(project).color(look::TEXT).strong());
                    let level = self.path.as_ref().and_then(|p| p.file_stem()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "new level".into());
                    ui.label(egui::RichText::new(format!("{level}{} · Hearth Engine", if self.unsaved { " (not saved)" } else { "" })).color(look::DIM).small());
                });
                ui.add_space(12.0);
                egui::MenuBar::new().ui(ui, |ui| self.menus(ui, renderer));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // Play: the split button (Play full screen, and the other ways in its list).
                    if self.playing.is_some() {
                        if ui.add(look::ember_button("■  Stop")).clicked() {
                            self.stop(renderer);
                        }
                    } else {
                        let more = ui.menu_button(egui::RichText::new("    ").color(look::ON_EMBER), |ui| {
                            ui.set_min_width(260.0);
                            self.item(ui, Command::Play, "Play in viewport", renderer);
                            self.item(ui, Command::PlayFullScreen, "Play full screen", renderer);
                            self.item(ui, Command::PlayStandalone, "Standalone game window", renderer);
                            self.item(ui, Command::CoopTest, "Co-op test…", renderer);
                            ui.separator();
                            // As approved: the words, and a switch on the right.
                            ui.horizontal(|ui| {
                                ui.label("Let Claude drive").on_hover_text("While playing, Claude can hold the game's keys and buttons (and look around) through the editor's link, to play-test it for you. Off each time the editor starts");
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    let _ = crate::package_pane::toggle(ui, &mut self.claude_drives);
                                });
                            });
                        });
                        // The split button's other half: the ember with a drawn chevron.
                        let r = more.response.rect;
                        ui.painter().rect_filled(r, egui::CornerRadius::same(16), look::EMBER);
                        look::icon(ui.painter(), r.center(), 14.0, look::Icon::Down, look::ON_EMBER);
                        if ui.add(look::ember_button("▶  Play full screen")).on_hover_text("F11").clicked() {
                            self.run(Command::PlayFullScreen, renderer);
                        }
                    }
                    if ui.add(look::pill_button("Build")).on_hover_text("Checks the project, its levels and prefabs, builds its files and finds the launcher").clicked() {
                        self.run(Command::Build, renderer);
                    }
                    let built = self.hub_build.lock().map(|b| b.clone()).unwrap_or_default();
                    let (chip, colour) = if built.stopped.is_some() {
                        ("Build stopped", look::BAD)
                    } else if built.running {
                        ("Building…", look::DIM)
                    } else if built.done == hub::BUILD_STEPS.len() {
                        ("● Build OK", look::GOOD_TEXT)
                    } else {
                        ("Not built", look::DIM)
                    };
                    ui.add_space(4.0);
                    look::chip(ui, chip, colour).on_hover_text(built.line());
                    ui.add_space(4.0);
                    // Search or run a command (the palette).
                    let search = egui::Button::new(egui::RichText::new("      Search or run a command      Ctrl K").color(look::DIM)).fill(look::PANEL).stroke(egui::Stroke::new(1.0, look::LINE)).corner_radius(egui::CornerRadius::same(10)).min_size(egui::vec2(270.0, 30.0));
                    let r = ui.add(search);
                    look::icon(ui.painter(), r.rect.left_center() + egui::vec2(18.0, 0.0), 14.0, look::Icon::Search, look::DIM);
                    if r.clicked() {
                        self.palette = Some(Palette::default());
                    }
                });
            });
        });
    }

    /// The menus: File, Edit, View, Level (with Add), Build.
    fn menus(&mut self, ui: &mut egui::Ui, renderer: &mut Renderer) {
        ui.menu_button("File", |ui| {
            self.item(ui, Command::Hub, "The Hub (start page)", renderer);
            self.item(ui, Command::Projects, "Projects…", renderer);
            self.item(ui, Command::ProjectSettings, "Project settings…", renderer);
            ui.separator();
            for (c, n) in [(Command::NewLevel, "New level"), (Command::Open, "Open…"), (Command::Save, "Save"), (Command::SaveAs, "Save as…")] {
                self.item(ui, c, n, renderer);
            }
            ui.separator();
            self.item(ui, Command::Import, "Import a model…", renderer);
            self.item(ui, Command::CheckFiles, "Check every level and prefab file", renderer);
        });
        ui.menu_button("Edit", |ui| {
            self.item(ui, Command::Undo, "Undo", renderer);
            self.item(ui, Command::Redo, "Redo", renderer);
            ui.separator();
            self.item(ui, Command::Duplicate, "Duplicate", renderer);
            self.item(ui, Command::Delete, "Delete", renderer);
            ui.separator();
            self.item(ui, Command::SavePrefab, "Save as a prefab…", renderer);
            self.item(ui, Command::Unpack, "Unpack the prefab", renderer);
            ui.separator();
            self.item(ui, Command::Materials, "Materials…", renderer);
            self.item(ui, Command::MaterialCanvas, "Material canvas…", renderer);
            self.item(ui, Command::LayeredMaterials, "Layered materials…", renderer);
            self.item(ui, Command::MaterialLibrary, "Add the default material library", renderer);
            ui.separator();
            self.item(ui, Command::Settings, "Settings…", renderer);
            if ui.button("Command palette  (Ctrl K)").clicked() {
                self.palette = Some(Palette::default());
            }
        });
        ui.menu_button("View", |ui| {
            for (c, n) in [(Command::ShowLevel, "What's in the level"), (Command::ShowFiles, "Files"), (Command::ShowNotes, "Console"), (Command::ShowProfiler, "Profiler"), (Command::ShowOrder, "The system order")] {
                self.item(ui, c, n, renderer);
            }
            ui.separator();
            self.item(ui, Command::Assets, "Assets…", renderer);
            self.item(ui, Command::VoiceStudio, "Voice Studio…", renderer);
            self.item(ui, Command::Claude, "Claude…", renderer);
            self.item(ui, Command::PythonScripts, "Python scripts…", renderer);
            self.item(ui, Command::ViewportOptions, "Viewport options…", renderer);
            ui.menu_button("Split the view", |ui| {
                for (c, n) in [(Command::SplitOne, "One view"), (Command::SplitTwo, "Split 2 (a top view beside it)"), (Command::SplitFour, "Split 4 (top, front and side)")] {
                    self.item(ui, c, n, renderer);
                }
            });
            self.item(ui, Command::Wireframe, "Wireframe on or off", renderer);
            self.item(ui, Command::RayTracing, "Ray tracing on or off", renderer);
            self.item(ui, Command::ConsoleAndLogs, "Console and logs…", renderer);
            self.item(ui, Command::Lighting, "Lighting and look…", renderer);
            self.item(ui, Command::PhysicsSettings, "Physics…", renderer);
            self.item(ui, Command::Sandbox, "Sandbox (try changes without touching the level)…", renderer);
            self.item(ui, Command::Effects, "Effects (emitters made of modules)…", renderer);
            self.item(ui, Command::Destruction, "Destruction (how the picked thing breaks)…", renderer);
            self.item(ui, Command::Abilities, "Abilities and combat…", renderer);
            self.item(ui, Command::AudioMixing, "Audio and mixing…", renderer);
            self.item(ui, Command::SoundGraphs, "Sound graphs…", renderer);
            self.item(ui, Command::ScriptConsole, "Script console…", renderer);
            self.item(ui, Command::RemoteConsole, "Remote console (a running game)…", renderer);
            ui.separator();
            self.item(ui, Command::Welcome, "Show the welcome again", renderer);
            self.item(ui, Command::About, "About Hearth Engine", renderer);
        });
        ui.menu_button("Level", |ui| {
            // As the approved menus: the level itself first.
            self.item(ui, Command::NewLevel, "New level…", renderer);
            self.item(ui, Command::Open, "Open level…", renderer);
            self.item(ui, Command::Save, "Save level", renderer);
            ui.separator();
            self.item(ui, Command::LevelGenerator, "Level Generator", renderer);
            self.item(ui, Command::Lighting, "Lighting and look", renderer);
            self.item(ui, Command::Pathing, "Monster pathing", renderer);
            ui.menu_button("World grid (huge worlds)", |ui| {
                self.item(ui, Command::WorldGridSplit, "Split into streamed cells", renderer);
                self.item(ui, Command::WorldGridGather, "Bring the cells back in to edit", renderer);
                self.item(ui, Command::WorldGridProxies, "Build the far proxies again", renderer);
            });
            ui.separator();
            self.item(ui, Command::SaveAs, "Export level…", renderer);
            if ui.button("Level settings").on_hover_text("The whole level's sky, light and finish (nothing picked)").clicked() {
                self.selected = None;
                ui.close();
            }
            ui.separator();
            self.item(ui, Command::AddComponent, "Add component…", renderer);
            ui.menu_button("Add", |ui| {
                for (c, n) in [(Command::AddCube, "Cube"), (Command::AddBall, "Ball"), (Command::AddPlane, "Plane")] {
                    self.item(ui, c, n, renderer);
                }
                ui.menu_button("More shapes", |ui| {
                    for (shape, n) in [(BasicShape::Cylinder, "Cylinder"), (BasicShape::Cone, "Cone"), (BasicShape::Capsule, "Capsule"), (BasicShape::Torus, "Ring"), (BasicShape::Wedge, "Ramp")] {
                        if ui.button(n).clicked() {
                            self.add_primitive(shape, renderer);
                        }
                    }
                });
                ui.separator();
                for (c, n) in [(Command::AddLamp, "Lamp"), (Command::AddSpot, "Spot light"), (Command::AddSun, "Sun"), (Command::AddCamera, "Camera (from this view)"), (Command::AddEmpty, "Empty"), (Command::AddTerrain, "Terrain (hills)")] {
                    self.item(ui, c, n, renderer);
                }
                self.item(ui, Command::AddWhiteBox, "Grey box (block out rooms)", renderer);
                self.item(ui, Command::AddScatter, "Scatter rules (PCG)", renderer);
                self.item(ui, Command::AddTree, "Grown tree", renderer);
                ui.menu_button("Stain", |ui| {
                    for (c, n) in [(Command::AddBlood, "Blood"), (Command::AddMould, "Mould"), (Command::AddWetSpot, "Wet spot")] {
                        self.item(ui, c, n, renderer);
                    }
                });
                ui.menu_button("Particles", |ui| {
                    for (c, n) in [(Command::AddSparks, "Sparks"), (Command::AddDust, "Dust in the air"), (Command::AddSmoke, "Smoke"), (Command::AddRain, "Rain")] {
                        self.item(ui, c, n, renderer);
                    }
                });
                ui.separator();
                self.item(ui, Command::AddModel, "Model file (.glb, .gltf)…", renderer);
                self.item(ui, Command::AddPrefab, "Prefab…", renderer);
            });
            ui.separator();
            self.item(ui, Command::LevelGenerator, "Level Generator…", renderer);
            self.item(ui, Command::Pathing, "Monster pathing…", renderer);
            self.item(ui, Command::Cinematics, "Cinematics…", renderer);
            self.item(ui, Command::GameUi, "Game UI…", renderer);
            ui.separator();
            self.item(ui, Command::Scripts, "Scripts…", renderer);
            self.item(ui, Command::ScriptBlocks, "Script blocks…", renderer);
            self.item(ui, Command::ScriptGraph, "Script Canvas…", renderer);
            ui.separator();
            self.item(ui, Command::Animation, "Animation…", renderer);
            self.item(ui, Command::AnimGraph, "Animation graph…", renderer);
            self.item(ui, Command::Retargeting, "Retargeting…", renderer);
            self.item(ui, Command::ParticleEditor, "Particle editor…", renderer);
            self.item(ui, Command::AudioControls, "Audio controls…", renderer);
        });
        ui.menu_button("Build", |ui| {
            self.item(ui, Command::Build, "Build", renderer);
            self.item(ui, Command::AssetProcessor, "Asset Processor…", renderer);
            self.item(ui, Command::RunTests, "Tests…", renderer);
            self.item(ui, Command::LiveParts, "Live parts…", renderer);
            self.item(ui, Command::Package, "Package the game…", renderer);
            ui.separator();
            self.item(ui, Command::PlayFullScreen, "Play full screen", renderer);
            self.item(ui, Command::PlayStandalone, "Standalone game window", renderer);
            self.item(ui, Command::CoopTest, "Co-op test…", renderer);
        });
    }

    /// The command palette: a box at the top of the window with the commands that fit what's typed.
    fn palette_box(&mut self, ui: &mut egui::Ui, renderer: &mut Renderer) {
        let Some(mut p) = self.palette.clone() else { return };
        if p.files.is_none() {
            let project = hub::project_of(&self.folder).unwrap_or_else(|| self.folder.clone());
            p.files = Some(files::scan(&project));
        }
        let things: Vec<String> = self.game.world.query::<Name>().filter(|(e, _)| !self.game.world.has::<FromModel>(*e)).map(|(_, n)| n.0.clone()).collect();
        let hits: Vec<palette::Hit> = palette::find_mode(&p.text, &self.recent_commands, p.files.as_deref().unwrap_or(&[]), &things, |c| self.can(c)).into_iter().take(9).collect();
        let (up, down, enter, escape) = ui.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                i.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
                i.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
            )
        });
        if down && !hits.is_empty() {
            p.picked = (p.picked + 1) % hits.len();
        }
        if up && !hits.is_empty() {
            p.picked = (p.picked + hits.len() - 1) % hits.len();
        }
        p.picked = p.picked.min(hits.len().saturating_sub(1));
        let mut chosen = if enter { hits.get(p.picked).cloned() } else { None };
        let screen = ui.ctx().content_rect();
        let width = 660.0_f32.min(screen.width() - 32.0);
        let frame = egui::Frame::new().fill(look::PANEL).stroke(egui::Stroke::new(1.0, look::LINE)).corner_radius(egui::CornerRadius::same(16)).inner_margin(egui::Margin::same(10)).shadow(egui::epaint::Shadow { offset: [0, 12], blur: 48, spread: 0, color: egui::Color32::from_black_alpha(150) });
        egui::Area::new(ui.scope_id().with("command palette"))
            .fixed_pos(egui::pos2(screen.center().x - width / 2.0, screen.top() + 110.0))
            .order(egui::Order::Foreground)
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                frame.show(ui, |ui| {
                    ui.set_width(width);
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("›").color(look::DIM));
                        let before = p.text.clone();
                        let r = ui.add(egui::TextEdit::singleline(&mut p.text).hint_text("Search or run a command").frame(egui::Frame::NONE).desired_width(width - 90.0));
                        r.request_focus();
                        if p.text != before {
                            p.picked = 0;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(egui::RichText::new("Ctrl+K").color(look::DIM).small());
                        });
                    });
                    ui.separator();
                    if hits.is_empty() {
                        ui.label(egui::RichText::new("Nothing fits: try fewer letters, or ? for help.").color(look::DIM));
                    }
                    for (k, hit) in hits.iter().enumerate() {
                        let on = k == p.picked;
                        let (name, side) = hit.words();
                        let (kind, keys) = match hit {
                            palette::Hit::Command(c) => {
                                let menu = palette::COMMANDS.iter().find(|x| x.0 == *c).map(|x| x.2).unwrap_or("");
                                (menu.to_string(), self.key_of(*c))
                            }
                            palette::Hit::File(f) => (if f.kind == files::Kind::Level { "Level".to_string() } else { "Asset".to_string() }, String::new()),
                            _ => (side.clone(), String::new()),
                        };
                        let icon = match hit {
                            palette::Hit::Command(_) => match kind.as_str() {
                                "Game" => None,
                                "Level" => Some(look::Icon::Sparkle),
                                "View" => Some(look::Icon::Camera),
                                "Edit" => Some(look::Icon::Move),
                                "Build" => Some(look::Icon::Solid),
                                _ => Some(look::Icon::Empty),
                            },
                            palette::Hit::File(_) => Some(look::Icon::Shape),
                            palette::Hit::Thing(_) => Some(look::Icon::Lamp),
                            palette::Hit::Setting(_) => Some(look::Icon::Turn),
                            palette::Hit::Help(..) => Some(look::Icon::Search),
                        };
                        let resp = egui::Frame::new().fill(if on { look::PICKED } else { egui::Color32::TRANSPARENT }).corner_radius(egui::CornerRadius::same(10)).inner_margin(egui::Margin::symmetric(10, 7)).show(ui, |ui| {
                            ui.set_width(ui.available_width().max(1.0));
                            ui.horizontal(|ui| {
                                let (r, _) = ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::hover());
                                ui.painter().rect_filled(r, egui::CornerRadius::same(7), look::RAISED);
                                match icon {
                                    Some(i) => look::icon(ui.painter(), r.center(), 13.0, i, if on { look::EMBER_TEXT } else { look::SOFT }),
                                    None => {
                                        let c = r.center();
                                        ui.painter().add(egui::Shape::convex_polygon(vec![c + egui::vec2(-3.0, -5.0), c + egui::vec2(5.0, 0.0), c + egui::vec2(-3.0, 5.0)], if on { look::EMBER_TEXT } else { look::SOFT }, egui::Stroke::NONE));
                                    }
                                }
                                ui.vertical(|ui| {
                                    ui.label(egui::RichText::new(&name).color(if on { look::EMBER_TEXT } else { look::TEXT }));
                                    ui.label(egui::RichText::new(&kind).color(look::DIM).small());
                                });
                                if !keys.is_empty() {
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        ui.label(egui::RichText::new(&keys).monospace().color(look::DIM).small());
                                    });
                                }
                            });
                        });
                        if resp.response.interact(egui::Sense::click()).clicked() {
                            chosen = Some(hit.clone());
                        }
                    }
                    ui.separator();
                    ui.label(egui::RichText::new("Type > for commands · @ for assets · # for things in the level · ? for help").color(look::DIM).small());
                });
            });
        let keep_open = matches!(chosen, Some(palette::Hit::Help(..)));
        if let Some(palette::Hit::Help(k, _)) = &chosen {
            p.text = k.to_string();
            p.picked = 0;
        }
        self.palette = if escape || (chosen.is_some() && !keep_open) { None } else { Some(p) };
        match chosen {
            Some(palette::Hit::Command(c)) => {
                palette::used(&mut self.recent_commands, c);
                self.run(c, renderer);
            }
            Some(palette::Hit::File(f)) => {
                let name = f.path.to_string_lossy().into_owned();
                let result = match f.kind {
                    files::Kind::Level => {
                        self.after_saving(level_dialogs::Then::Open(f.path.clone()), renderer);
                        Ok(())
                    }
                    files::Kind::Prefab => self.add_prefab(&name, renderer).map(|_| ()),
                    files::Kind::Model => self.add_model(&name, renderer).map(|_| ()),
                    _ => {
                        self.files_search = f.name.clone();
                        self.show_files = true;
                        Ok(())
                    }
                };
                if let Err(e) = result {
                    self.note(e);
                }
            }
            Some(palette::Hit::Setting(_)) => self.show_settings = true,
            Some(palette::Hit::Thing(t)) => {
                let e = self.game.world.query::<Name>().find(|(_, n)| n.0 == t).map(|(e, _)| e);
                if let Some(e) = e {
                    self.selected = Some(e);
                    // Looked at: the camera a few metres back from it.
                    if let Some(at) = self.game.world.get::<hearth_world::GlobalTransform>(e).map(|g| g.0.w_axis.truncate()) {
                        let back = self.camera.rotation() * Vec3::Y;
                        self.camera.eye = at - back * 6.0;
                    }
                }
            }
            Some(palette::Hit::Help(..)) | None => {}
        }
    }

    fn notes_panel(&mut self, ui: &mut egui::Ui, renderer: &Renderer) {
        // The tabs (the approved editor: Console, Build, Tests; then the Profiler and the system order).
        ui.horizontal(|ui| {
            let tab = |ui: &mut egui::Ui, on: bool, text: &str| {
                let b = egui::Button::new(egui::RichText::new(text).color(if on { look::TEXT } else { look::DIM })).fill(if on { look::RAISED } else { egui::Color32::TRANSPARENT }).corner_radius(egui::CornerRadius::same(8));
                ui.add(b).clicked()
            };
            let notes = !self.show_profiler && !self.show_order && !self.show_build_tab;
            if tab(ui, notes, "Console") {
                (self.show_profiler, self.show_order, self.show_build_tab) = (false, false, false);
            }
            if tab(ui, self.show_build_tab, "Build") {
                (self.show_profiler, self.show_order, self.show_build_tab) = (false, false, true);
            }
            if tab(ui, false, "Tests") {
                self.tests = Some(tests_pane::TestsPane::default());
            }
            if tab(ui, self.show_profiler && !self.show_order, "Profiler") {
                (self.show_profiler, self.show_order, self.show_build_tab) = (true, false, false);
            }
            if tab(ui, self.show_order, "System order") {
                (self.show_profiler, self.show_order, self.show_build_tab) = (false, true, false);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(egui::RichText::new(format!("{} · {}", renderer.adapter_name, renderer.ray_tracing_note)).color(look::FAINT).small());
            });
        });
        ui.add_space(4.0);
        if self.show_build_tab {
            let built = self.hub_build.lock().map(|b| b.clone()).unwrap_or_default();
            ui.label(egui::RichText::new(built.line()).color(if built.stopped.is_some() { look::BAD } else { look::SOFT }));
            for (k, step) in hub::BUILD_STEPS.iter().enumerate() {
                let (mark, colour) = match &built.stopped {
                    Some((at, _)) if *at == k => ("stopped ", look::BAD),
                    _ if k < built.done => ("done    ", look::GOOD_TEXT),
                    _ => ("to do   ", look::FAINT),
                };
                ui.label(egui::RichText::new(format!("{mark}  {step}")).color(colour).monospace());
            }
            if ui.add_enabled(!built.running, look::pill_button("Build now")).clicked() {
                let (state, project) = (self.hub_build.clone(), hub::project_of(&self.folder).unwrap_or_else(|| self.folder.clone()));
                std::thread::spawn(move || hub::build_project(&project, &state));
            }
            return;
        }
        if self.show_order {
            let order = self.game.frame_order();
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.weak(if self.playing.is_some() { "Each frame runs these, top to bottom." } else { "Each frame runs these, top to bottom, when you Play (times are from the last frame that ran)." });
                let mut stage = "";
                for (i, step) in order.into_iter().enumerate() {
                    let k = i + 1;
                    if step.stage != stage {
                        stage = step.stage;
                        ui.strong(stage);
                    }
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(format!("{k:>3}.  {:<28}", step.name)).monospace());
                        ui.weak(step.ms.map(|ms| format!("{ms:.2} ms")).unwrap_or_else(|| "didn't run".into()));
                    });
                }
            });
            return;
        }
        if self.show_profiler {
            // Recording: keep every frame, save it next to the project, and look through a saved one.
            let file = self.folder.join("profiler-recording.json");
            let mut note = None;
            if let Some(p) = self.game.world.resource_mut::<hearth_game::profile::Profile>() {
                ui.horizontal(|ui| {
                    if p.recording.is_none() {
                        if ui.button("Record").on_hover_text("Keep every frame from now on").clicked() {
                            p.record();
                        }
                    } else {
                        ui.label(format!("recording: {} frames", p.recording.as_ref().map(|r| r.frames.len()).unwrap_or(0)));
                        if ui.button("Stop and save").clicked() {
                            if let Some(r) = p.stop_recording() {
                                note = Some(match r.save(&file) {
                                    Ok(()) => format!("saved {} frames to {}", r.frames.len(), file.display()),
                                    Err(e) => e,
                                });
                            }
                        }
                    }
                });
            }
            // The saved recording, looked through (read when asked).
            let id = ui.scope_id().with("profiler recording");
            if ui.button("Look through the saved recording").clicked() {
                match hearth_game::profile::Recording::load(&file) {
                    Ok(r) => {
                        ui.data_mut(|d| d.insert_temp(id, std::sync::Arc::new(r)));
                    }
                    Err(e) => note = Some(e),
                }
            }
            if let Some(r) = ui.data_mut(|d| d.get_temp::<std::sync::Arc<hearth_game::profile::Recording>>(id)) {
                egui::CollapsingHeader::new(format!("The saved recording: {} frames", r.frames.len())).default_open(true).show(ui, |ui| {
                    ui.label("Slowest frames");
                    for (k, ms) in r.slowest(5) {
                        ui.label(format!("frame {k}: {ms:.1} ms"));
                    }
                    ui.label("Each part: on average, at worst");
                    for part in r.summary().iter().take(12) {
                        ui.label(format!("{}: {:.2} ms, {:.2} ms", part.name, part.average, part.worst));
                    }
                });
            }
            if let Some(n) = note {
                self.note(n);
            }
            // The graphics card's own time for each part of the frame.
            let gpu = renderer.gpu_times();
            egui::CollapsingHeader::new(if gpu.is_empty() { "Graphics card: no timings".to_string() } else { format!("Graphics card: {:.2} ms a frame", gpu.iter().map(|g| g.1).sum::<f32>()) }).default_open(false).show(ui, |ui| {
                if !renderer.gpu_timed() {
                    ui.weak("This graphics card (or its driver) can't time the parts of a frame.");
                }
                for (name, ms) in &gpu {
                    ui.label(format!("{name}: {ms:.2} ms"));
                }
            });
            if let Some(p) = self.game.world.resource::<hearth_game::profile::Profile>() {
                egui::ScrollArea::vertical().show(ui, |ui| p.show(ui));
            }
            return;
        }
        if ui.add(look::pill_button("Open Console and logs")).on_hover_text("Every message by where it came from, earlier runs, console commands").clicked() {
            self.console_pane = Some(console_pane::ConsolePane::default());
        }
        egui::ScrollArea::vertical().stick_to_bottom(true).show(ui, |ui| {
            for n in self.notes.iter().rev().take(40).rev() {
                ui.label(n);
            }
        });
    }

    /// The asset browser: the level folder's files by kind, a summary, a search box.
    fn files_panel(&mut self, ui: &mut egui::Ui, renderer: &mut Renderer) {
        let all = self.files.get_or_insert_with(|| files::scan(&self.folder)).clone();
        ui.weak(self.folder.to_string_lossy().into_owned());
        ui.label(files::summary(&all));
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.files_search).hint_text("Search the files").desired_width(ui.available_width() - 70.0));
            if ui.button("Refresh").clicked() {
                self.files = None;
            }
        });
        ui.separator();
        let shown = files::filter(&all, &self.files_search);
        let mut chosen: Option<files::File> = None;
        let mut rename: Option<(files::File, String)> = None;
        let mut loaded = 0;
        if let Some((f, to)) = &mut self.renaming {
            ui.horizontal(|ui| {
                ui.label("New name");
                let r = ui.add(egui::TextEdit::singleline(to).desired_width(ui.available_width() - 120.0));
                let go = ui.button("Rename").clicked() || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
                if go {
                    rename = Some((f.clone(), to.clone()));
                }
                if ui.button("Cancel").clicked() {
                    rename = Some((f.clone(), String::new()));
                }
            });
            ui.weak("Folders are made as needed (props/chair.glb); levels and prefabs that use it are changed to the new name.");
        }
        egui::ScrollArea::vertical().show(ui, |ui| {
            for k in files::Kind::ALL {
                let these: Vec<&&files::File> = shown.iter().filter(|f| f.kind == k).collect();
                if these.is_empty() {
                    continue;
                }
                egui::CollapsingHeader::new(format!("{} ({})", k.label(), these.len())).default_open(true).show(ui, |ui| {
                    for f in these {
                        let hint = match k {
                            files::Kind::Level => "Open it",
                            files::Kind::Prefab | files::Kind::Model => "Add it to the level",
                            _ => "",
                        };
                        let r = ui
                            .horizontal(|ui| {
                                if k == files::Kind::Picture {
                                    // Read a few a frame, so a big folder doesn't stall the editor.
                                    if !self.thumbs.contains_key(&f.path) && loaded < 4 {
                                        loaded += 1;
                                        let t = files::thumbnail(&f.path, 48).map(|img| ui.ctx().load_texture(f.name.clone(), img, egui::TextureOptions::LINEAR));
                                        self.thumbs.insert(f.path.clone(), t);
                                    }
                                    match self.thumbs.get(&f.path) {
                                        Some(Some(t)) => {
                                            ui.add(egui::Image::new(egui::load::SizedTexture::new(t.id(), egui::vec2(24.0, 24.0))));
                                        }
                                        _ => {
                                            ui.add_space(28.0);
                                        }
                                    }
                                }
                                ui.add(egui::Button::new(&f.name).frame(false).sense(egui::Sense::click_and_drag()))
                            })
                            .inner
                            .on_hover_text(format!("{} · {}{}", files::size(f.bytes), hint, if hint.is_empty() { "" } else { " (or drag it into the view)" }));
                        if matches!(k, files::Kind::Prefab | files::Kind::Model) {
                            r.dnd_set_drag_payload((*f).clone());
                        }
                        if r.clicked() {
                            chosen = Some((*f).clone());
                        }
                        r.context_menu(|ui| {
                            if ui.button("Rename or move…").clicked() {
                                self.renaming = Some(((*f).clone(), f.name.clone()));
                                ui.close();
                            }
                        });
                    }
                });
            }
        });
        if let Some((f, to)) = rename {
            self.renaming = None;
            if !to.is_empty() {
                self.rename_file(&f, &to, renderer);
            }
        }
        let Some(f) = chosen else { return };
        let name = f.path.to_string_lossy().into_owned();
        let result = match f.kind {
            files::Kind::Level => self.open(&f.path, renderer),
            files::Kind::Prefab => self.add_prefab(&name, renderer).map(|_| ()),
            files::Kind::Model => self.add_model(&name, renderer).map(|_| ()),
            files::Kind::Material => {
                let mut m = material_pane::MaterialPane::new(f.path.parent().unwrap_or(&self.folder));
                m.load(&f.path);
                self.materials = Some(m);
                Ok(())
            }
            _ => Err(format!("{} can be used from a thing's settings (a material, a sound), not added by itself.", f.name)),
        };
        match result {
            Err(e) => self.note(e),
            Ok(()) if f.kind == files::Kind::Level => self.files = None,
            Ok(()) => {}
        }
    }

    /// Renames or moves a project file (Files tab). Not while the open level has unsaved changes, since the level
    /// in the editor names the file too; after it, the open level is read again so it has the new name.
    pub fn rename_file(&mut self, f: &files::File, to: &str, renderer: &mut Renderer) {
        if self.unsaved {
            self.note("Save the level first: it may use this file, and it's read again with the new name.");
            return;
        }
        match files::rename(&self.folder, f, to) {
            Ok((dest, changed)) => {
                self.thumbs.remove(&f.path);
                if self.path.as_deref() == Some(f.path.as_path()) {
                    self.path = Some(dest.clone());
                }
                if let Some(open) = self.path.clone() {
                    if let Err(e) = self.open(&open, renderer) {
                        self.note(e);
                    }
                }
                self.note(format!("{} is now {to}{}", f.name, if changed > 0 { format!(" ({changed} levels and prefabs changed to it)") } else { String::new() }));
            }
            Err(e) => self.note(e),
        }
        self.files = None;
    }

    /// The terrain brush in the view: finds the ground under the pointer and paints while dragging.
    fn terrain_brush(&mut self, ui: &egui::Ui, response: &egui::Response, renderer: &Renderer) {
        let Some(mut b) = self.brush else { return };
        let Some(e) = self.selected.filter(|&e| self.game.world.has::<hearth_game::Terrain>(e)) else {
            // The brush is for the chosen terrain: picking something else puts it away.
            self.brush = None;
            return;
        };
        let middle = self.game.world.get::<GlobalTransform>(e).map(|g| g.0.transform_point3(Vec3::ZERO)).unwrap_or_default();
        let picture = self.game.world.get::<hearth_game::terrain::TerrainPicture>(e).and_then(|p| p.picture.clone());
        b.at = response.hover_pos().and_then(|p| {
            let at = (p - response.rect.min) / response.rect.size();
            let aspect = renderer.width as f32 / renderer.height.max(1) as f32;
            let inv = self.scene.camera.view_proj(aspect).inverse();
            let ndc = Vec2::new(at.x * 2.0 - 1.0, 1.0 - at.y * 2.0);
            let near = inv.project_point3(ndc.extend(0.0));
            let far = inv.project_point3(ndc.extend(1.0));
            let t = self.game.world.get::<hearth_game::Terrain>(e)?;
            t.hit(picture.as_deref(), near - middle, far - near, 2000.0).map(|h| h + middle)
        });
        if response.dragged_by(egui::PointerButton::Primary) {
            if let Some(at) = b.at {
                let dt = ui.input(|i| i.stable_dt).min(0.1);
                let down = b.lower != ui.input(|i| i.modifiers.ctrl);
                if let Some(k) = b.plant {
                    // Planting (Ctrl: taking away) where the brush is, on the ground.
                    let ground = self.game.world.get::<hearth_game::Terrain>(e).cloned();
                    let seed = ui.input(|i| (i.time * 1000.0) as u64) ^ 0x9e37_79b9_7f4a_7c15;
                    let clear = ui.input(|i| i.modifiers.ctrl);
                    if let (Some(t), Some(p)) = (ground, self.game.world.get_mut::<hearth_game::foliage::Plants>(e)) {
                        if let Some(kind) = p.kinds.get_mut(k) {
                            let (x, y) = (at.x - middle.x, at.y - middle.y);
                            if clear {
                                kind.clear(x, y, b.radius);
                            } else {
                                let pic = picture.clone();
                                kind.plant(x, y, b.radius, dt, seed, &|px, py| t.ground_at(pic.as_deref(), px, py));
                            }
                            b.stroking = true;
                        }
                    }
                } else if b.cave {
                    // A ball dug (Ctrl: filled) every half a brush moved, so a drag carves a tunnel or a cave.
                    let far_enough = b.last_cut.is_none_or(|p| p.distance(at) >= b.radius * 0.5);
                    if far_enough {
                        let fill = ui.input(|i| i.modifiers.ctrl) != b.lower;
                        let local = (at - middle).to_array();
                        let edit = if fill { hearth_game::terrain_cuts::CutEdit::Fill { at: local, radius: b.radius } } else { hearth_game::terrain_cuts::CutEdit::Dig { at: local, radius: b.radius } };
                        if let Some(t) = self.game.world.get_mut::<hearth_game::Terrain>(e) {
                            t.cut(edit, picture.as_deref());
                        }
                        b.last_cut = Some(at);
                        b.stroking = true;
                    }
                } else if let Some(t) = self.game.world.get_mut::<hearth_game::Terrain>(e) {
                    match b.layer {
                        Some(l) => t.paint_layer(at.x - middle.x, at.y - middle.y, b.radius, l),
                        None => t.paint(at.x - middle.x, at.y - middle.y, b.radius, b.strength * dt * if down { -1.0 } else { 1.0 }),
                    }
                    b.stroking = true;
                }
            }
            ui.ctx().request_repaint();
        }
        let ended = b.stroking && !response.dragged_by(egui::PointerButton::Primary);
        if ended {
            b.stroking = false;
            b.last_cut = None;
        }
        self.brush = Some(b);
        if ended {
            self.changed();
        }
    }

    /// The brush's ring on the ground (added to the scene's lines each frame).
    fn brush_lines(&self) -> Vec<hearth_render::Line> {
        let (Some(b), Some(e)) = (self.brush, self.selected) else { return Vec::new() };
        let (Some(at), Some(t)) = (b.at, self.game.world.get::<hearth_game::Terrain>(e)) else { return Vec::new() };
        let middle = self.game.world.get::<GlobalTransform>(e).map(|g| g.0.transform_point3(Vec3::ZERO)).unwrap_or_default();
        let picture = self.game.world.get::<hearth_game::terrain::TerrainPicture>(e).and_then(|p| p.picture.clone());
        let color = if b.lower { [0.55, 0.75, 1.0, 1.0] } else { [0.94, 0.55, 0.24, 1.0] };
        let point = |k: usize| {
            let a = k as f32 / 40.0 * std::f32::consts::TAU;
            let (x, y) = (at.x + a.cos() * b.radius, at.y + a.sin() * b.radius);
            Vec3::new(x, y, middle.z + t.ground_at(picture.as_deref(), x - middle.x, y - middle.y) + 0.08)
        };
        (0..40).map(|k| hearth_render::Line { a: point(k), b: point(k + 1), color, on_top: true }).collect()
    }

    /// Where a point on the view meets the ground (z = 0), or the usual spot ahead when it looks up.
    fn ground_at(&self, renderer: &Renderer, at: Vec2) -> Vec3 {
        let aspect = renderer.width as f32 / renderer.height.max(1) as f32;
        let inv = self.scene.camera.view_proj(aspect).inverse();
        let ndc = Vec2::new(at.x * 2.0 - 1.0, 1.0 - at.y * 2.0);
        let near = inv.project_point3(ndc.extend(0.0));
        let far = inv.project_point3(ndc.extend(1.0));
        let dir = (far - near).normalize_or_zero();
        if dir.z < -0.01 {
            let t = -near.z / dir.z;
            if t > 0.0 && t < 500.0 {
                return near + dir * t;
            }
        }
        self.spot()
    }

    /// The Assets card's tiles: how many materials, textures (pictures), prefabs and sounds; a tile opens them.
    fn asset_tiles(&mut self, ui: &mut egui::Ui) {
        let all = self.files.get_or_insert_with(|| files::scan(&self.folder)).clone();
        let count = |k: files::Kind| all.iter().filter(|f| f.kind == k).count();
        let materials = all.iter().filter(|f| f.name.ends_with(".material.json")).count();
        let tiles = [(materials, "Materials", files::Kind::Material), (count(files::Kind::Picture), "Textures", files::Kind::Picture), (count(files::Kind::Prefab), "Prefabs", files::Kind::Prefab), (count(files::Kind::Sound), "Sounds", files::Kind::Sound)];
        let w = (ui.available_width() - 8.0) / 2.0;
        egui::Grid::new(ui.scope_id().with("asset tiles")).num_columns(2).spacing([8.0, 8.0]).show(ui, |ui| {
            for (k, (n, label, kind)) in tiles.into_iter().enumerate() {
                let (r, resp) = ui.allocate_exact_size(egui::vec2(w, 54.0), egui::Sense::click());
                let fill = if resp.hovered() { look::RAISED } else { look::CARD };
                ui.painter().rect_filled(r, egui::CornerRadius::same(10), fill);
                ui.painter().text(r.left_top() + egui::vec2(10.0, 8.0), egui::Align2::LEFT_TOP, n.to_string(), egui::FontId::new(18.0, egui::FontFamily::Name("Geist Medium".into())), look::TEXT);
                ui.painter().text(r.left_bottom() + egui::vec2(10.0, -8.0), egui::Align2::LEFT_BOTTOM, label, egui::FontId::proportional(11.5), look::DIM);
                // Opens Assets on that kind (the approved Assets window).
                if resp.on_hover_text(format!("Show the {} in Assets", label.to_lowercase())).clicked() {
                    let mut pane = assets_pane::AssetsPane::new(&self.folder);
                    pane.kind = Some(kind);
                    self.assets = Some(pane);
                }
                if k % 2 == 1 {
                    ui.end_row();
                }
            }
        });
    }

    fn tree(&mut self, ui: &mut egui::Ui) {
        let roots: Vec<Entity> = self.game.world.query::<Name>().map(|(e, _)| e).filter(|&e| !self.game.world.has::<Parent>(e)).collect();
        egui::ScrollArea::vertical().show(ui, |ui| {
            for e in roots {
                self.tree_row(ui, e, 0);
            }
        });
    }

    fn tree_row(&mut self, ui: &mut egui::Ui, e: Entity, depth: usize) {
        if depth > 32 {
            return;
        }
        let w = &self.game.world;
        let name = w.get::<Name>(e).map(|n| n.0.clone()).unwrap_or_else(|| format!("#{}", e.index));
        // An icon for what it is (the approved outliner's icons).
        let kind = if w.has::<Lamp>(e) {
            look::Icon::Lamp
        } else if w.has::<SunLight>(e) {
            look::Icon::Sun
        } else if w.has::<View>(e) {
            look::Icon::Camera
        } else if w.has::<hearth_game::Terrain>(e) || w.has::<hearth_game::WhiteBox>(e) {
            look::Icon::Ground
        } else if w.has::<hearth_game::ParticleEmitter>(e) {
            look::Icon::Sparkle
        } else if w.has::<hearth_audio::Emitter>(e) {
            look::Icon::Sound
        } else if w.has::<hearth_physics::Body>(e) && !w.has::<Model>(e) && !w.has::<Primitive>(e) {
            look::Icon::Solid
        } else if w.has::<ModelRef>(e) || w.has::<Primitive>(e) || w.has::<Model>(e) {
            look::Icon::Shape
        } else {
            look::Icon::Empty
        };
        let from_model = w.has::<FromModel>(e);
        let children: Vec<Entity> = w.get::<Children>(e).map(|c| c.0.clone()).unwrap_or_default();
        // A row: picked ones on the ember tint, as approved.
        let picked = self.selected == Some(e);
        let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 28.0), egui::Sense::click());
        if picked {
            ui.painter().rect_filled(r, egui::CornerRadius::same(8), look::PICKED);
        } else if resp.hovered() {
            ui.painter().rect_filled(r, egui::CornerRadius::same(8), look::CARD);
        }
        let x = r.left() + 10.0 + depth as f32 * 18.0;
        let colour = if picked { look::EMBER_TEXT } else if from_model { look::DIM } else { look::TEXT };
        look::icon(ui.painter(), egui::pos2(x + 6.0, r.center().y), 13.0, kind, if picked { look::EMBER_TEXT } else { look::SOFT });
        ui.painter().text(egui::pos2(x + 20.0, r.center().y), egui::Align2::LEFT_CENTER, &name, egui::FontId::proportional(13.0), colour);
        if resp.clicked() {
            self.selected = Some(e);
        }
        // A model file's insides are shown folded away unless one of them is chosen.
        let show_children = !w.has::<ModelRef>(e) || self.selected.is_some_and(|s| s == e || self.is_under(s, e));
        if show_children {
            for c in children {
                self.tree_row(ui, c, depth + 1);
            }
        }
    }

    fn is_under(&self, mut e: Entity, top: Entity) -> bool {
        for _ in 0..64 {
            match self.game.world.get::<Parent>(e) {
                Some(Parent(p)) if *p == top => return true,
                Some(Parent(p)) => e = *p,
                None => return false,
            }
        }
        false
    }

    fn inspector(&mut self, ui: &mut egui::Ui) {
        let Some(e) = self.selected.filter(|&e| self.game.world.is_alive(e)) else {
            self.selected = None;
            ui.heading("The whole level");
            ui.label("Pick something in the view or the list to change it.");
            ui.separator();
            self.environment(ui);
            return;
        };
        // While playing: changes to it can stay when Play stops (only things that were in the level before Play).
        if let Some(before) = &self.playing {
            let id = e.index as u64;
            let was_there = before["entities"].as_array().is_some_and(|l| l.iter().any(|x| x["id"].as_u64() == Some(id)));
            let mut keep = self.keep_after_play.contains(&id);
            look::card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new("Keep after Play").color(look::TEXT));
                        ui.label(egui::RichText::new(if was_there { "What you change here now stays when you stop" } else { "Made by the game while playing: it goes when you stop" }).small().color(look::DIM));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_enabled_ui(was_there, |ui| {
                            if package_pane::toggle(ui, &mut keep).changed() {
                                if keep {
                                    self.keep_after_play.insert(id);
                                } else {
                                    self.keep_after_play.remove(&id);
                                }
                            }
                        });
                    });
                });
            });
            ui.add_space(6.0);
        }
        let mut done = false;
        let from_model = self.game.world.has::<FromModel>(e);
        let w = &mut self.game.world;
        if let Some(n) = w.get_mut::<Name>(e) {
            let r = ui.add(egui::TextEdit::singleline(&mut n.0).font(egui::TextStyle::Heading));
            done |= r.lost_focus();
        }
        if from_model {
            let in_prefab = w.has::<hearth_game::prefabs::PrefabDepth>(e);
            ui.label(egui::RichText::new(if in_prefab { "Part of a prefab copy: changes here are kept as this copy's own." } else { "Part of a model file: changes here aren't saved (change the file)." }).weak());
        }
        ui.separator();
        if let Some(t) = w.get_mut::<Transform>(e) {
            egui::CollapsingHeader::new("Place").default_open(true).show(ui, |ui| {
                done |= vec3_row(ui, "Position", &mut t.translation, 0.05);
                let (x, y, z) = t.rotation.to_euler(EulerRot::XYZ);
                // (+ 0 turns -0 into 0)
                let mut deg = Vec3::new(x, y, z) * (180.0 / std::f32::consts::PI) + Vec3::ZERO;
                let before = deg;
                done |= vec3_row(ui, "Turn (°)", &mut deg, 1.0);
                if deg != before {
                    let r = deg * (std::f32::consts::PI / 180.0);
                    t.rotation = Quat::from_euler(EulerRot::XYZ, r.x, r.y, r.z);
                }
                done |= vec3_row(ui, "Size", &mut t.scale, 0.02);
            });
        }
        if let Some(p) = w.get_mut::<Primitive>(e) {
            egui::CollapsingHeader::new("Shape and colour").default_open(true).show(ui, |ui| {
                egui::ComboBox::from_id_salt("basic shape").selected_text(format!("{:?}", p.shape)).show_ui(ui, |ui| {
                    for s in BasicShape::ALL {
                        done |= ui.selectable_value(&mut p.shape, s, format!("{s:?}")).clicked();
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Colour");
                    done |= ui.color_edit_button_rgba_unmultiplied(&mut p.color).changed();
                });
                done |= finished(&ui.add(egui::Slider::new(&mut p.metallic, 0.0..=1.0).text("Metal")));
                done |= finished(&ui.add(egui::Slider::new(&mut p.roughness, 0.0..=1.0).text("Rough")));
                ui.horizontal(|ui| {
                    ui.label("Glow");
                    done |= ui.color_edit_button_rgb(&mut p.emissive).changed();
                });
            });
        }
        let mut reimport = None;
        if let Some(m) = w.get_mut::<ModelRef>(e) {
            egui::CollapsingHeader::new("Model file").default_open(true).show(ui, |ui| {
                done |= ui.text_edit_singleline(&mut m.file).lost_focus();
                // How the file is brought in (kept next to it, for every level that uses it).
                let path = if std::path::Path::new(&m.file).is_absolute() { PathBuf::from(&m.file) } else { self.folder.join(&m.file) };
                let id = ui.scope_id().with(("import settings", &m.file));
                let mut s: hearth_game::ImportSettings = ui.data_mut(|d| d.get_temp(id)).unwrap_or_else(|| hearth_game::ImportSettings::for_model(&path).0);
                egui::CollapsingHeader::new("Import settings").id_salt(id).show(ui, |ui| {
                    ui.add(egui::DragValue::new(&mut s.scale).range(0.0001..=1000.0).speed(0.01).prefix("Size ×"));
                    ui.add(egui::DragValue::new(&mut s.turn).range(-360.0..=360.0).suffix("°").prefix("Turned "));
                    ui.checkbox(&mut s.z_up, "Already Z-up (made for Hearth or O3DE)");
                    ui.checkbox(&mut s.lights, "Bring in its lights");
                    ui.checkbox(&mut s.lods, "Fewer triangles far away (LODs)");
                    if ui.button("Save and bring it in again").clicked() {
                        match s.save_for(&path) {
                            Ok(()) => reimport = Some(m.file.clone()),
                            Err(err) => self.notes.push(format!("{}: {err}", path.display())),
                        }
                    }
                });
                ui.data_mut(|d| d.insert_temp(id, s));
            });
        }
        if let Some(file) = reimport {
            match hearth_game::models::reimport(w, &self.folder, &file) {
                hearth_game::models::Reimport::Kept(why) => self.notes.push(why),
                hearth_game::models::Reimport::Waiting => self.notes.push(format!("{file}: brought in again when the asset processor finishes building")),
                hearth_game::models::Reimport::Swapped => {}
            }
        }
        if let Some(l) = w.get_mut::<Lamp>(e) {
            egui::CollapsingHeader::new("Lamp").default_open(true).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Colour");
                    done |= ui.color_edit_button_rgb(&mut l.color).changed();
                });
                done |= finished(&ui.add(egui::Slider::new(&mut l.intensity, 0.0..=100.0).logarithmic(true).text("Brightness")));
                done |= finished(&ui.add(egui::Slider::new(&mut l.range, 0.5..=100.0).logarithmic(true).text("Reach (m)")));
                done |= ui.checkbox(&mut l.shadows, "Casts shadows (spots always do)").changed();
                done |= finished(&ui.add(egui::Slider::new(&mut l.size, 0.0..=2.0).text("Size (m): softer shine")));
                if l.cone.is_none() {
                    done |= finished(&ui.add(egui::Slider::new(&mut l.length, 0.0..=4.0).text("Tube length (m, 0 = a bulb)")));
                    ui.add_enabled_ui(l.length > 0.0, |ui| {
                        done |= finished(&ui.add(egui::Slider::new(&mut l.width, 0.0..=4.0).text("Panel width (m, 0 = a tube)")));
                    })
                    .response
                    .on_disabled_hover_text("Give it a length first: a panel is a tube with a width");
                }
                let mut spot = l.cone.is_some();
                if ui.checkbox(&mut spot, "Spot (shines one way: turn it to aim)").changed() {
                    l.cone = if spot { Some([25.0, 35.0]) } else { None };
                    done = true;
                }
                if let Some(c) = &mut l.cone {
                    done |= finished(&ui.add(egui::Slider::new(&mut c[1], 1.0..=89.0).text("Width (°)")));
                    let width = c[1];
                    c[0] = c[0].min(width - 0.5).max(0.0);
                    done |= finished(&ui.add(egui::Slider::new(&mut c[0], 0.0..=width).text("Sharp edge to soft")));
                }
            });
        }
        if let Some(s) = w.get_mut::<SunLight>(e) {
            egui::CollapsingHeader::new("Sun").default_open(true).show(ui, |ui| {
                ui.label(egui::RichText::new("Turn it (Place › Turn) to aim the light.").weak());
                ui.horizontal(|ui| {
                    ui.label("Colour");
                    done |= ui.color_edit_button_rgb(&mut s.color).changed();
                });
                done |= finished(&ui.add(egui::Slider::new(&mut s.intensity, 0.0..=20.0).text("Brightness")));
            });
        }
        if let Some(v) = w.get_mut::<View>(e) {
            egui::CollapsingHeader::new("Camera").default_open(true).show(ui, |ui| {
                ui.label(egui::RichText::new("While playing, the game looks through this camera.").weak());
                done |= finished(&ui.add(egui::Slider::new(&mut v.fov, 20.0..=120.0).text("Field of view (°)")));
            });
        }
        if let Some(s) = w.get_mut::<hearth_game::Stain>(e) {
            egui::CollapsingHeader::new("Stain").default_open(true).show(ui, |ui| {
                ui.label(egui::RichText::new("Paints what's inside its box (Place › Size). Point its -Z at the surface.").weak());
                egui::ComboBox::from_id_salt("stain shape").selected_text(format!("{:?}", s.shape)).show_ui(ui, |ui| {
                    for k in [hearth_render::DecalShape::Blot, hearth_render::DecalShape::Splat, hearth_render::DecalShape::Stain] {
                        done |= ui.selectable_value(&mut s.shape, k, format!("{k:?}")).clicked();
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Colour");
                    done |= ui.color_edit_button_rgba_unmultiplied(&mut s.color).changed();
                });
                done |= finished(&ui.add(egui::Slider::new(&mut s.seed, 0.0..=100.0).text("Pattern")));
                done |= ui.checkbox(&mut s.paint, "Covers (blood, paint) instead of tinting").changed();
                done |= finished(&ui.add(egui::Slider::new(&mut s.shine, 0.0..=1.0).text("Shines (wet)")));
                done |= finished(&ui.add(egui::Slider::new(&mut s.max_angle, 0.0..=180.0).text("Paints surfaces up to (°)")));
                done |= finished(&ui.add(egui::Slider::new(&mut s.bump, -1.0..=1.0).text("Bumps (sunk in · raised)")));
            });
        }
        let grey_name = w.get::<Name>(e).map(|n| n.0.clone()).unwrap_or_else(|| "grey box".into());
        // The level's other grey boxes, each already moved into this one's space (turned and sized as they are), to
        // join into it.
        let others: Vec<(Entity, String, hearth_game::WhiteBox)> = if w.has::<hearth_game::WhiteBox>(e) {
            let into = w.get::<GlobalTransform>(e).map(|g| g.0).unwrap_or(Mat4::IDENTITY).inverse();
            w.query::<hearth_game::WhiteBox>()
                .filter(|(o, _)| *o != e)
                .map(|(o, ob)| {
                    let m = into * w.get::<GlobalTransform>(o).map(|g| g.0).unwrap_or(Mat4::IDENTITY);
                    let mut moved = ob.clone();
                    for p in &mut moved.points {
                        *p = m.transform_point3(Vec3::from(*p)).to_array();
                    }
                    (o, w.get::<Name>(o).map(|n| n.0.clone()).unwrap_or_else(|| "grey box".into()), moved)
                })
                .collect()
        } else {
            Vec::new()
        };
        let mut joined: Option<Entity> = None;
        if let Some(b) = w.get_mut::<hearth_game::WhiteBox>(e) {
            egui::CollapsingHeader::new("Grey box").default_open(true).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Colour");
                    done |= ui.color_edit_button_rgba_unmultiplied(&mut b.color).changed();
                    done |= ui.checkbox(&mut b.solid, "Solid").changed();
                });
                ui.label(format!("{} faces · Alt+click a face in the view to pick it", b.faces.len()));
                let names = |b: &hearth_game::WhiteBox, f: usize| {
                    let n = b.normal(f);
                    let way = [(Vec3::Z, "top"), (-Vec3::Z, "bottom"), (Vec3::X, "+x side"), (-Vec3::X, "-x side"), (Vec3::Y, "+y side"), (-Vec3::Y, "-y side")].into_iter().max_by(|a, c| n.dot(a.0).total_cmp(&n.dot(c.0))).map(|x| x.1).unwrap_or("");
                    format!("Face {} ({way})", f + 1)
                };
                let picked = self.picked_face.filter(|&f| f < b.faces.len());
                egui::ComboBox::from_id_salt("whitebox face").selected_text(picked.map(|f| names(b, f)).unwrap_or_else(|| "No face picked".into())).show_ui(ui, |ui| {
                    for f in 0..b.faces.len() {
                        if ui.selectable_label(picked == Some(f), names(b, f)).clicked() {
                            self.picked_face = Some(f);
                        }
                    }
                });
                ui.add(egui::Slider::new(&mut self.face_step, 0.05..=10.0).logarithmic(true).text("Step (m)"));
                if let Some(f) = picked {
                    let step = self.face_step;
                    ui.horizontal(|ui| {
                        if ui.button("Pull out").clicked() {
                            b.push(f, step);
                            done = true;
                        }
                        if ui.button("Push in").clicked() {
                            b.push(f, -step);
                            done = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        if ui.button("Extrude out").on_hover_text("New faces around it: pull a corridor out of a wall").clicked() {
                            b.extrude(f, step);
                            done = true;
                        }
                        if ui.button("Extrude in").on_hover_text("A dent or a doorway").clicked() {
                            b.extrude(f, -step);
                            done = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        if ui.button("Smaller").clicked() {
                            b.scale_face(f, 0.8);
                            done = true;
                        }
                        if ui.button("Bigger").clicked() {
                            b.scale_face(f, 1.25);
                            done = true;
                        }
                        if ui.button("Cut in two").on_hover_text("Halves of a four-cornered face, to pull out one part of a wall").clicked() && b.cut(f, 0.5).is_some() {
                            done = true;
                        }
                    });
                }
                if !others.is_empty() {
                    egui::ComboBox::from_id_salt("whitebox join").selected_text("Join another grey box into this one").show_ui(ui, |ui| {
                        for (o, n, ob) in &others {
                            if ui.selectable_label(false, n).on_hover_text("It becomes part of this one, where it is now").clicked() {
                                b.join(ob, Vec3::ZERO);
                                joined = Some(*o);
                                done = true;
                            }
                        }
                    });
                }
                let name = &grey_name;
                if ui.button("Make a model file of it").on_hover_text("Written to models/ as a glTF file, to place like any model").clicked() {
                    let file = self.folder.join("models").join(format!("{}.gltf", name.to_lowercase().replace(' ', "-")));
                    let _ = std::fs::create_dir_all(file.parent().unwrap_or(&self.folder));
                    let said = match b.save_model(&file) {
                        Ok(()) => format!("made {}", file.display()),
                        Err(err) => err,
                    };
                    self.notes.push(said);
                }
            });
        }
        if let Some(o) = joined {
            w.despawn(o);
        }
        if let Some(t) = w.get_mut::<hearth_game::Terrain>(e) {
            egui::CollapsingHeader::new("Terrain").default_open(true).show(ui, |ui| {
                done |= finished(&ui.add(egui::Slider::new(&mut t.size, 8.0..=2048.0).logarithmic(true).text("Across (m)")));
                done |= finished(&ui.add(egui::Slider::new(&mut t.spacing, 0.25..=8.0).logarithmic(true).text("Point spacing (m)")));
                done |= finished(&ui.add(egui::Slider::new(&mut t.height, 0.0..=200.0).text("Hill height (m)")));
                done |= finished(&ui.add(egui::Slider::new(&mut t.hill_size, 2.0..=500.0).logarithmic(true).text("Hill width (m)")));
                done |= finished(&ui.add(egui::Slider::new(&mut t.roughness, 0.0..=1.0).text("Rough")));
                done |= finished(&ui.add(egui::Slider::new(&mut t.rock_slope, 10.0..=90.0).text("Rock where steeper than (°)")));
                ui.horizontal(|ui| {
                    ui.label("Rock");
                    done |= ui.color_edit_button_rgba_unmultiplied(&mut t.slope_color).changed();
                });
                done |= finished(&ui.add(egui::DragValue::new(&mut t.seed).prefix("Seed ")));
                ui.horizontal(|ui| {
                    ui.label("Ground");
                    done |= ui.color_edit_button_rgba_unmultiplied(&mut t.color).changed();
                });
                ui.horizontal(|ui| {
                    ui.label("Heightmap");
                    done |= finished(&ui.add(egui::TextEdit::singleline(&mut t.heightmap).hint_text("none: hills from noise").desired_width(160.0)));
                });
                if !t.raised.is_empty() && ui.button("Clear the painted heights").clicked() {
                    t.raised.clear();
                    done = true;
                }
                ui.separator();
                let on = self.brush.is_some();
                if ui.selectable_label(on, "Paint the ground in the view").clicked() {
                    self.brush = if on { None } else { Some(TerrainBrush::default()) };
                }
                // Kinds of ground to paint (mud, a path, sand).
                ui.label("Kinds of ground");
                let mut gone = None;
                for (k, l) in t.layers.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        done |= ui.color_edit_button_rgba_unmultiplied(&mut l.color).changed();
                        done |= finished(&ui.add(egui::TextEdit::singleline(&mut l.name).desired_width(90.0)));
                        done |= finished(&ui.add(egui::Slider::new(&mut l.roughness, 0.05..=1.0).text("Rough")));
                        if ui.small_button("✕").on_hover_text("Take this kind away (where it's painted goes back to the ground's own)").clicked() {
                            gone = Some(k);
                        }
                    });
                }
                if let Some(k) = gone {
                    t.layers.remove(k);
                    // Squares of later kinds move down one; this kind's go back to the ground's own.
                    for p in &mut t.painted {
                        let n = k as u8 + 1;
                        if *p == n {
                            *p = 0;
                        } else if *p > n {
                            *p -= 1;
                        }
                    }
                    done = true;
                }
                egui::ComboBox::from_id_salt("terrain add layer").selected_text("Add a kind of ground").show_ui(ui, |ui| {
                    for preset in hearth_game::terrain::TerrainLayer::presets() {
                        if t.layers.len() < 250 && ui.selectable_label(false, &preset.name).clicked() {
                            t.layers.push(preset);
                            done = true;
                        }
                    }
                });
                if let Some(b) = &mut self.brush {
                    ui.horizontal_wrapped(|ui| {
                        ui.radio_value(&mut b.layer, None, "Raise or lower");
                        for (k, l) in t.layers.iter().enumerate() {
                            ui.radio_value(&mut b.layer, Some(k as u8 + 1), format!("Paint {}", l.name));
                        }
                        if !t.layers.is_empty() {
                            ui.radio_value(&mut b.layer, Some(0), "Rub out");
                        }
                    });
                    if b.layer.is_some_and(|l| l as usize > t.layers.len()) {
                        b.layer = None;
                    }
                    ui.add(egui::Slider::new(&mut b.radius, 0.5..=64.0).logarithmic(true).text("Brush size (m)"));
                    ui.checkbox(&mut b.cave, "Caves and overhangs (dig into the ground)").on_hover_text("Cuts into the ground in 3D: tunnels, caves, cuttings, overhangs. Ctrl adds rock instead.");
                    if b.cave {
                        ui.checkbox(&mut b.lower, "Add rock instead of digging");
                        ui.weak("Drag on the terrain to dig a tunnel or a cave the brush's size (Ctrl: the other way). Each stroke is one Undo.");
                        if !t.cuts.is_empty() {
                            ui.label(format!("{} cuts", t.cuts.len()));
                            if ui.button("Fill every cut in").on_hover_text("The plain hills again").clicked() {
                                t.clear_cuts();
                                done = true;
                            }
                        }
                    } else if b.layer.is_none() {
                        ui.add(egui::Slider::new(&mut b.strength, 0.1..=20.0).logarithmic(true).text("Strength (m a second)"));
                        ui.checkbox(&mut b.lower, "Dig down");
                        ui.weak("Drag on the terrain to raise it (Ctrl: the other way). Each stroke is one Undo.");
                    } else {
                        ui.weak("Drag on the terrain to paint it. Each stroke is one Undo.");
                    }
                }
            });
        }
        if w.has::<hearth_game::pcg::PcgGraph>(e) {
            done |= pcg_pane::rules_box(ui, w, e);
        }
        if w.has::<hearth_game::trees::GrownTree>(e) {
            done |= pcg_pane::tree_box(ui, w, e, &self.folder);
        }
        if w.has::<hearth_game::Terrain>(e) {
            egui::CollapsingHeader::new("Plants (trees, grass, bushes)").default_open(true).show(ui, |ui| {
                if self.brush.is_none() {
                    ui.weak("Turn on Terrain › Paint the ground in the view to plant with the brush.");
                }
                // Plants: kinds and where they grow (painted with the brush).
                if !w.has::<hearth_game::foliage::Plants>(e) && ui.button("Add plants to this terrain").clicked() {
                    w.insert(e, hearth_game::foliage::Plants::default());
                    done = true;
                }
                let plant_names: Vec<String> = w.get::<hearth_game::foliage::Plants>(e).map(|p| p.kinds.iter().map(|k| k.name.clone()).collect()).unwrap_or_default();
                if let Some(p) = w.get_mut::<hearth_game::foliage::Plants>(e) {
                    let mut gone = None;
                    for (k, kind) in p.kinds.iter_mut().enumerate() {
                        egui::CollapsingHeader::new(format!("{} ({} planted)", kind.name, kind.places.len())).id_salt(("plant kind", k)).show(ui, |ui| {
                            ui.horizontal(|ui| { ui.label("Name"); done |= finished(&ui.add(egui::TextEdit::singleline(&mut kind.name).desired_width(120.0))); });
                            ui.horizontal(|ui| { ui.label("Model"); done |= finished(&ui.add(egui::TextEdit::singleline(&mut kind.model).hint_text("trees/oak.glb").desired_width(160.0))); });
                            ui.horizontal(|ui| { ui.label("Far model"); done |= finished(&ui.add(egui::TextEdit::singleline(&mut kind.far_model).hint_text("none: the same").desired_width(140.0))); });
                            if !kind.far_model.is_empty() {
                                done |= finished(&ui.add(egui::Slider::new(&mut kind.far_from, 5.0..=500.0).text("Far model from (m)")));
                            }
                            done |= finished(&ui.add(egui::Slider::new(&mut kind.max_distance, 0.0..=3000.0).text("Drawn out to (m, 0: all)")));
                            done |= finished(&ui.add(egui::Slider::new(&mut kind.density, 0.1..=2000.0).logarithmic(true).text("Planted per 100 m²")));
                            done |= finished(&ui.add(egui::Slider::new(&mut kind.size[0], 0.1..=10.0).text("Smallest")));
                            done |= finished(&ui.add(egui::Slider::new(&mut kind.size[1], 0.1..=10.0).text("Biggest")));
                            done |= finished(&ui.add(egui::Slider::new(&mut kind.sway, 0.0..=0.2).text("Sways in the wind")));
                            ui.horizontal(|ui| {
                                if !kind.places.is_empty() && ui.button("Clear them all").clicked() {
                                    kind.places.clear();
                                    done = true;
                                }
                                if ui.small_button("Take this kind away").clicked() {
                                    gone = Some(k);
                                }
                            });
                        });
                    }
                    if let Some(k) = gone {
                        p.kinds.remove(k);
                        if let Some(b) = &mut self.brush {
                            b.plant = None;
                        }
                        done = true;
                    }
                    ui.horizontal(|ui| {
                        if ui.button("Add grass").clicked() {
                            p.kinds.push(hearth_game::foliage::PlantKind::default());
                            done = true;
                        }
                        if ui.button("Add trees").clicked() {
                            p.kinds.push(hearth_game::foliage::PlantKind { name: "Trees".into(), density: 1.5, size: [0.8, 1.3], sway: 0.002, far_from: 120.0, ..hearth_game::foliage::PlantKind::default() });
                            done = true;
                        }
                    });
                }
                if let Some(b) = &mut self.brush {
                    if b.plant.is_some_and(|k| k >= plant_names.len()) {
                        b.plant = None;
                    }
                    ui.horizontal_wrapped(|ui| {
                        for (k, name) in plant_names.iter().enumerate() {
                            if ui.radio(b.plant == Some(k), format!("Plant {name}")).clicked() {
                                b.plant = Some(k);
                                b.layer = None;
                            }
                        }
                    });
                    if b.plant.is_some() && ui.radio(false, "Shape the ground instead").clicked() {
                        b.plant = None;
                    }
                }
                if let Some(b) = self.brush.as_mut().filter(|b| b.plant.is_some()) {
                    ui.add(egui::Slider::new(&mut b.radius, 0.5..=64.0).logarithmic(true).text("Brush size (m)"));
                    ui.weak("Drag on the terrain to plant (Ctrl: take them away). Each stroke is one Undo.");
                }
            });
        }
        if let Some(p) = w.get_mut::<hearth_game::ParticleEmitter>(e) {
            egui::CollapsingHeader::new("Particles").default_open(true).show(ui, |ui| {
                if ui.button("Open the particle editor").on_hover_text("Size and colour as curves over a particle's life").clicked() {
                    self.particle_editor = Some(e);
                }
                done |= ui.checkbox(&mut p.on, "On").changed();
                if ui.checkbox(&mut p.gpu, "On the graphics card (tens of thousands)").on_hover_text("Spray, mist, steam and smoke by the thousand, moved by the card each frame: they bump into what's on screen and go with the wind").changed() {
                    if p.gpu && p.max < 10_000 {
                        p.max = 20_000;
                    }
                    done = true;
                }
                if p.gpu {
                    done |= ui.checkbox(&mut p.sorted, "Drawn far to near (smoke, steam)").on_hover_text("Sorted on the graphics card each frame, so see-through ones blend right").changed();
                    done |= ui.checkbox(&mut p.shadowed, "Darker in the sun's shadow").changed();
                }
                let most = if p.gpu { 20_000.0 } else { 1000.0 };
                done |= finished(&ui.add(egui::Slider::new(&mut p.rate, 0.0..=most).logarithmic(true).text("A second")));
                done |= finished(&ui.add(egui::Slider::new(&mut p.speed[1], 0.0..=20.0).text("Speed")));
                done |= finished(&ui.add(egui::Slider::new(&mut p.spread, 0.0..=180.0).text("Spread (°)")));
                done |= finished(&ui.add(egui::Slider::new(&mut p.gravity, -5.0..=20.0).text("Falls")));
                done |= finished(&ui.add(egui::Slider::new(&mut p.lifetime[1], 0.05..=20.0).logarithmic(true).text("Lives (s)")));
                done |= finished(&ui.add(egui::Slider::new(&mut p.size[0], 0.005..=3.0).logarithmic(true).text("Size at start")));
                done |= finished(&ui.add(egui::Slider::new(&mut p.size[1], 0.005..=3.0).logarithmic(true).text("Size at end")));
                ui.horizontal(|ui| {
                    ui.label("Colour");
                    done |= ui.color_edit_button_rgba_unmultiplied(&mut p.color_start).changed();
                    ui.label("to");
                    done |= ui.color_edit_button_rgba_unmultiplied(&mut p.color_end).changed();
                });
                done |= ui.checkbox(&mut p.glow, "Glows (adds light)").changed();
                ui.add_enabled_ui(!p.glow, |ui| done |= ui.checkbox(&mut p.lit, "Lit by lamps and the sun").changed());
                ui.horizontal(|ui| {
                    ui.label("Picture");
                    done |= finished(&ui.add(egui::TextEdit::singleline(&mut p.picture).hint_text("none: soft dots").desired_width(160.0)));
                });
                if p.gpu {
                    let mut most = p.max as f32;
                    if finished(&ui.add(egui::Slider::new(&mut most, 100.0..=1_000_000.0).logarithmic(true).text("At most alive"))) {
                        p.max = most as usize;
                        done = true;
                    }
                    done |= finished(&ui.add(egui::Slider::new(&mut p.radius, 0.0..=10.0).text("Born within (m)")));
                    done |= finished(&ui.add(egui::Slider::new(&mut p.drag, 0.0..=5.0).text("Air holds them")));
                    done |= finished(&ui.add(egui::Slider::new(&mut p.wind, 0.0..=1.0).text("Wind carries them")));
                    done |= finished(&ui.add(egui::Slider::new(&mut p.soft, 0.0..=3.0).text("Soft edges (m)")));
                    for (label, v) in [("Ground at", &mut p.floor), ("Water at", &mut p.water)] {
                        ui.horizontal(|ui| {
                            let mut on = v.is_some();
                            if ui.checkbox(&mut on, label).changed() {
                                *v = if on { Some(0.0) } else { None };
                                done = true;
                            }
                            if let Some(h) = v.as_mut() {
                                done |= finished(&ui.add(egui::DragValue::new(h).speed(0.05).suffix(" m")));
                            }
                        });
                    }
                }
                done |= ui.checkbox(&mut p.collide, if p.gpu { "Bump into what's on screen" } else { "Bump into things" }).changed();
                if p.collide {
                    done |= ui.checkbox(&mut p.die_on_hit, "End where they hit").changed();
                    if !p.die_on_hit {
                        done |= finished(&ui.add(egui::Slider::new(&mut p.bounce, 0.0..=1.0).text("Bounce")));
                    }
                }
            });
        }
        let mut open_fx = false;
        if let Some(fx) = w.get_mut::<hearth_game::fx::Fx>(e) {
            egui::CollapsingHeader::new("Effect").default_open(true).show(ui, |ui| {
                if ui.button("Open the effect editor").on_hover_text("Its emitters as stacks of modules, playing").clicked() {
                    open_fx = true;
                }
                done |= ui.checkbox(&mut fx.on, "On").changed();
                let names: Vec<&str> = fx.emitters.iter().map(|em| em.name.as_str()).collect();
                ui.weak(format!("Emitters: {}", names.join(", ")));
            });
        }
        if open_fx {
            self.open_fx();
        }
        let w = &mut self.game.world;
        let mut open_destruction = false;
        if let Some(d) = w.get_mut::<hearth_game::destruction::Destructible>(e) {
            egui::CollapsingHeader::new("Breaks").default_open(true).show(ui, |ui| {
                if ui.button("Open Destruction").on_hover_text("How it breaks: its pieces, set up as steps, and Bake").clicked() {
                    open_destruction = true;
                }
                ui.label(if d.file.is_empty() { "Breaks round wherever it's hit".to_string() } else { format!("Breaks into the pieces in {}", d.file) });
                if d.file.is_empty() {
                    ui.horizontal(|ui| {
                        ui.label("Pieces");
                        done |= finished(&ui.add(egui::DragValue::new(&mut d.pieces).range(2..=128)));
                    });
                }
                done |= finished(&ui.add(egui::Slider::new(&mut d.strength, 1.0..=10_000.0).logarithmic(true).text("Strength (a m²)")));
                done |= finished(&ui.add(egui::Slider::new(&mut d.debris_seconds, 0.5..=120.0).logarithmic(true).text("Debris stays (s)")));
            });
        }
        if open_destruction {
            self.open_destruction();
        }
        let w = &mut self.game.world;
        if let Some(c) = w.get_mut::<hearth_game::combat::Combatant>(e) {
            egui::CollapsingHeader::new("Fighter").default_open(true).show(ui, |ui| {
                if ui.button("Open Abilities and combat").on_hover_text("Its abilities, effects and combo, and a fight to try them on").clicked() {
                    let project = hub::project_of(&self.folder).unwrap_or_else(|| self.folder.clone());
                    self.ability_pane = Some(ability_pane::AbilityPane::open(&project));
                }
                ui.horizontal(|ui| {
                    ui.label("Team");
                    done |= finished(&ui.add(egui::DragValue::new(&mut c.team).range(0..=64)));
                    ui.weak("(0: hurts and is hurt by everyone)");
                });
                ui.horizontal(|ui| {
                    ui.label("Combo");
                    done |= ui.text_edit_singleline(&mut c.combo).lost_focus();
                });
                ui.horizontal(|ui| {
                    ui.label("Abilities");
                    let mut text = c.abilities.join(", ");
                    if ui.text_edit_singleline(&mut text).lost_focus() {
                        c.abilities = text.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
                        done = true;
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Weapon held in");
                    done |= ui.text_edit_singleline(&mut c.weapon_on).lost_focus();
                });
                ui.horizontal(|ui| {
                    ui.label("Player's buttons");
                    let mut text = c.controls.join(", ");
                    if ui.text_edit_singleline(&mut text).lost_focus() {
                        c.controls = text.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
                        done = true;
                    }
                });
                ui.weak(format!("{} hurt boxes, {} weapon hit boxes", c.hurtboxes.len(), c.weapon.len()));
            });
        }
        if let Some(b) = w.get_mut::<Body>(e) {
            egui::CollapsingHeader::new("Physics").default_open(true).show(ui, |ui| {
                egui::ComboBox::from_id_salt("body").selected_text(body_name(*b)).show_ui(ui, |ui| {
                    for k in [Body::Dynamic, Body::Fixed, Body::Moved] {
                        done |= ui.selectable_value(b, k, body_name(k)).clicked();
                    }
                });
            });
        }
        if let Some(s) = w.get_mut::<Shape>(e) {
            egui::CollapsingHeader::new("Collision shape").default_open(false).show(ui, |ui| {
                match &mut s.kind {
                    ShapeKind::Ball { radius } => done |= finished(&ui.add(egui::DragValue::new(radius).speed(0.02).prefix("Ball, radius "))),
                    ShapeKind::Box { half } => {
                        let mut size = *half * 2.0;
                        done |= vec3_row(ui, "Box size", &mut size, 0.02);
                        *half = size * 0.5;
                    }
                    ShapeKind::Capsule { half_height, radius } => {
                        done |= finished(&ui.add(egui::DragValue::new(half_height).speed(0.02).prefix("Capsule, half height ")));
                        done |= finished(&ui.add(egui::DragValue::new(radius).speed(0.02).prefix("radius ")));
                    }
                    ShapeKind::Cylinder { half_height, radius } | ShapeKind::Cone { half_height, radius } => {
                        done |= finished(&ui.add(egui::DragValue::new(half_height).speed(0.02).prefix("Half height ")));
                        done |= finished(&ui.add(egui::DragValue::new(radius).speed(0.02).prefix("radius ")));
                    }
                    ShapeKind::Mesh { triangles, .. } => {
                        ui.label(format!("A mesh of {} triangles", triangles.len()));
                    }
                    ShapeKind::Hulls { hulls } => {
                        ui.label(format!("{} broken pieces (hulls)", hulls.len()));
                    }
                    ShapeKind::Heights { columns, rows, size, .. } => {
                        ui.label(format!("Ground from {columns} by {rows} heights over {:.0} by {:.0} m", size.x, size.y));
                    }
                }
                // The project's own layer names too (collision-layers.json), looked at again every couple of seconds.
                let now = ui.input(|i| i.time);
                let id = ui.scope_id().with("collision layer names");
                let names = match ui.data_mut(|d| d.get_temp::<(f64, hearth_physics::layers::Names)>(id)) {
                    Some((t, n)) if now - t < 2.0 => n,
                    _ => {
                        let n = levels::layer_names(&self.folder).0;
                        ui.data_mut(|d| d.insert_temp(id, (now, n.clone())));
                        n
                    }
                };
                egui::ComboBox::from_label("Layer").selected_text(names.name(s.layer)).show_ui(ui, |ui| {
                    for (k, n) in names.named() {
                        done |= ui.selectable_value(&mut s.layer, k, n).clicked();
                    }
                });
                ui.menu_button("Bumps into…", |ui| {
                    for (k, n) in names.named() {
                        let bit = hearth_physics::layers::bit(k);
                        let mut on = s.bumps & bit != 0;
                        if ui.checkbox(&mut on, n).changed() {
                            s.bumps = if on { s.bumps | bit } else { s.bumps & !bit };
                            done = true;
                        }
                    }
                });
                done |= finished(&ui.add(egui::Slider::new(&mut s.friction, 0.0..=2.0).text("Grip")));
                done |= finished(&ui.add(egui::Slider::new(&mut s.bounciness, 0.0..=1.0).text("Bounce")));
                done |= ui.checkbox(&mut s.sensor, "Only senses (nothing bumps into it)").changed();
            });
        }
        if let Some(f) = w.get_mut::<hearth_physics::ForceRegion>(e) {
            egui::CollapsingHeader::new("Push").default_open(true).show(ui, |ui| {
                use hearth_physics::ForceKind as K;
                let kinds: [(&str, K); 4] = [("Wind (one way in the world)", K::Wind { direction: Vec3::X }), ("Fan (one way, turns with it)", K::Local { direction: Vec3::Y }), ("Out from the middle", K::Point), ("Slows things (water, mud)", K::Drag)];
                let now = kinds.iter().find(|(_, k)| std::mem::discriminant(k) == std::mem::discriminant(&f.kind)).map(|(n, _)| *n).unwrap_or("Push");
                egui::ComboBox::from_label("Kind").selected_text(now).show_ui(ui, |ui| {
                    for (name, k) in kinds {
                        if ui.selectable_label(std::mem::discriminant(&k) == std::mem::discriminant(&f.kind), name).clicked() && std::mem::discriminant(&k) != std::mem::discriminant(&f.kind) {
                            f.kind = k;
                            done = true;
                        }
                    }
                });
                if let K::Wind { direction } | K::Local { direction } = &mut f.kind {
                    done |= vec3_row(ui, "Which way", direction, 0.05);
                }
                done |= finished(&ui.add(egui::DragValue::new(&mut f.strength).speed(0.1).prefix("Strength ").suffix(" m/s each second")));
                ui.label("It pushes what's inside its collision shape.");
            });
        }
        if let Some(j) = w.get_mut::<hearth_physics::Joint>(e) {
            egui::CollapsingHeader::new("Joint").default_open(true).show(ui, |ui| {
                use hearth_physics::JointKind as K;
                let kinds: [(&str, K); 6] = [
                    ("Weld (stuck together)", K::Weld),
                    ("Hinge (doors, lids)", K::Hinge { axis: Vec3::Z, limits: Some([-100.0, 100.0]), motor: 0.0 }),
                    ("Ball (chains, hanging lamps)", K::Ball),
                    ("Slider (drawers, lifts)", K::Slider { axis: Vec3::X, limits: Some([0.0, 1.0]) }),
                    ("Rope", K::Rope { length: 2.0 }),
                    ("Spring", K::Spring { length: 1.0, stiffness: 200.0, damping: 10.0 }),
                ];
                let now = kinds.iter().find(|(_, k)| std::mem::discriminant(k) == std::mem::discriminant(&j.kind)).map(|(n, _)| *n).unwrap_or("Joint");
                egui::ComboBox::from_label("Kind").selected_text(now).show_ui(ui, |ui| {
                    for (name, k) in kinds {
                        if ui.selectable_label(std::mem::discriminant(&k) == std::mem::discriminant(&j.kind), name).clicked() && std::mem::discriminant(&k) != std::mem::discriminant(&j.kind) {
                            j.kind = k;
                            done = true;
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Joined to");
                    done |= ui.text_edit_singleline(&mut j.to).on_hover_text("The other thing's name; empty holds it to the world where it is").lost_focus();
                });
                done |= vec3_row(ui, "Where", &mut j.at, 0.02);
                match &mut j.kind {
                    K::Hinge { axis, limits, motor } => {
                        done |= vec3_row(ui, "Turns about", axis, 0.05);
                        if let Some([lo, hi]) = limits {
                            done |= finished(&ui.add(egui::DragValue::new(lo).speed(1.0).prefix("From ").suffix("°")));
                            done |= finished(&ui.add(egui::DragValue::new(hi).speed(1.0).prefix("to ").suffix("°")));
                        }
                        done |= finished(&ui.add(egui::DragValue::new(motor).speed(1.0).prefix("Motor ").suffix("° a second")));
                    }
                    K::Slider { axis, limits } => {
                        done |= vec3_row(ui, "Slides along", axis, 0.05);
                        if let Some([lo, hi]) = limits {
                            done |= finished(&ui.add(egui::DragValue::new(lo).speed(0.02).prefix("From ").suffix(" m")));
                            done |= finished(&ui.add(egui::DragValue::new(hi).speed(0.02).prefix("to ").suffix(" m")));
                        }
                    }
                    K::Rope { length } => done |= finished(&ui.add(egui::DragValue::new(length).speed(0.02).prefix("Length ").suffix(" m"))),
                    K::Spring { length, stiffness, damping } => {
                        done |= finished(&ui.add(egui::DragValue::new(length).speed(0.02).prefix("Length ").suffix(" m")));
                        done |= finished(&ui.add(egui::DragValue::new(stiffness).speed(1.0).prefix("Stiffness ")));
                        done |= finished(&ui.add(egui::DragValue::new(damping).speed(0.2).prefix("Damping ")));
                    }
                    K::Weld | K::Ball => {}
                }
                done |= finished(&ui.add(egui::DragValue::new(&mut j.breaks_at).speed(10.0).prefix("Breaks at ").suffix(" N (0 = never)")));
                done |= ui.checkbox(&mut j.bump_each_other, "The two can bump into each other").changed();
            });
        }
        let bus_names: Vec<String> = w.resource::<hearth_audio::Mixer>().map(|m| m.buses.iter().map(|b| b.name.clone()).collect()).unwrap_or_default();
        if let Some(s) = w.get_mut::<hearth_audio::Emitter>(e) {
            egui::CollapsingHeader::new("Sound").default_open(true).show(ui, |ui| {
                done |= ui.text_edit_singleline(&mut s.sound).lost_focus();
                egui::ComboBox::from_id_salt("sound bus").selected_text(format!("Through {}", s.bus)).show_ui(ui, |ui| {
                    for n in &bus_names {
                        done |= ui.selectable_value(&mut s.bus, n.clone(), n).clicked();
                    }
                });
                done |= finished(&ui.add(egui::Slider::new(&mut s.volume, -40.0..=12.0).text("Volume (dB)")));
                done |= ui.checkbox(&mut s.looping, "Loops").changed();
                done |= finished(&ui.add(egui::Slider::new(&mut s.range, 1.0..=200.0).logarithmic(true).text("Heard to (m)")));
            });
        }
        ui.separator();
        if ui.add(look::pill_button("Add component…")).on_hover_text("Give it a part: a light, physics, a sound, a script…").clicked() {
            self.add_component = Some(add_component::AddComponent::default());
        }
        ui.menu_button("Take away…", |ui| {
            let w = &mut self.game.world;
            if w.has::<Lamp>(e) && ui.button("Its lamp").clicked() {
                w.remove::<Lamp>(e);
                done = true;
            }
            if w.has::<Body>(e) && ui.button("Its physics").clicked() {
                w.remove::<Body>(e);
                w.remove::<Shape>(e);
                done = true;
            }
            if w.has::<hearth_physics::ForceRegion>(e) && ui.button("Its push").clicked() {
                w.remove::<hearth_physics::ForceRegion>(e);
                done = true;
            }
            if w.has::<hearth_physics::Joint>(e) && ui.button("Its joint").clicked() {
                w.remove::<hearth_physics::Joint>(e);
                done = true;
            }
            if w.has::<hearth_audio::Emitter>(e) && ui.button("Its sound").clicked() {
                w.remove::<hearth_audio::Emitter>(e);
                done = true;
            }
            if w.has::<Hidden>(e) && ui.button("Its hiding (show it)").clicked() {
                w.remove::<Hidden>(e);
                done = true;
            }
        });
        done |= self.prefab_section(ui, e);
        if done {
            // A part of a prefab copy changed here: kept as the copy's own change.
            if from_model && hearth_game::prefabs::copy_of(&self.game.world, e).is_some() && self.game.world.has::<hearth_game::prefabs::PrefabDepth>(e) {
                match hearth_game::prefabs::keep_part_changes(&mut self.game.world, e, &self.folder.clone()) {
                    Ok(kept) if !kept.is_empty() => self.note(format!("kept as this copy's own: {}", kept.join(", "))),
                    Ok(_) => {}
                    Err(err) => self.note(err),
                }
            }
            self.game.world.update_transforms();
            self.changed();
        }
    }

    fn environment(&mut self, ui: &mut egui::Ui) {
        let mut done = false;
        let Some(env) = self.game.world.resource_mut::<Environment>() else { return };
        egui::CollapsingHeader::new("Sky and light").default_open(true).show(ui, |ui| {
            let mut sky = env.sky.is_some();
            if ui.checkbox(&mut sky, "Sky").changed() {
                env.sky = if sky { Some(Sky::default()) } else { None };
                done = true;
            }
            if let Some(s) = &mut env.sky {
                done |= ui.checkbox(&mut s.physical, "Real sky (from where the sun is: turn the sun for sunset or night)").changed();
                if s.physical {
                    done |= finished(&ui.add(egui::Slider::new(&mut s.stars, 0.0..=5.0).text("Stars at night")));
                    done |= finished(&ui.add(egui::Slider::new(&mut s.clouds, 0.0..=1.0).text("Clouds")));
                    done |= finished(&ui.add(egui::Slider::new(&mut s.moon, 0.0..=4.0).text("Moon (opposite the sun)")));
                }
                for (label, c) in [("Overhead", &mut s.zenith), ("Horizon", &mut s.horizon), ("Ground", &mut s.ground)] {
                    ui.horizontal(|ui| {
                        ui.label(label);
                        done |= ui.color_edit_button_rgb(c).changed();
                    });
                }
            } else {
                ui.horizontal(|ui| {
                    ui.label("Light from everywhere");
                    done |= ui.color_edit_button_rgb(&mut env.ambient).changed();
                });
            }
            done |= finished(&ui.add(egui::Slider::new(&mut env.exposure, 0.1..=4.0).logarithmic(true).text("Exposure")));
            done |= ui.checkbox(&mut env.shadows, "Sun shadows").changed();
            ui.horizontal(|ui| {
                ui.label("Sun shadows far off (clipmap)");
                egui::ComboBox::from_id_salt("sun clipmap").selected_text(env.sun_clipmap.name()).show_ui(ui, |ui| {
                    for c in hearth_render::SunClipmap::ALL {
                        let what = if c == hearth_render::SunClipmap::Off { "Off (whole place and near cascades)".to_string() } else { format!("{} ({} rings of {} px, {} m round)", c.name(), c.levels(), c.size(), c.first() * (1u32 << (c.levels() - 1)) as f32) };
                        done |= ui.selectable_value(&mut env.sun_clipmap, c, what).clicked();
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.label("Shadows for many lamps");
                egui::ComboBox::from_id_salt("lamp shadows").selected_text(env.lamp_shadows.name()).show_ui(ui, |ui| {
                    for s in hearth_render::LampShadows::ALL {
                        let what = if s == hearth_render::LampShadows::Off { "Off (the first 4 spots and 2 lamps)".to_string() } else { format!("{} ({} views, {} a frame)", s.name(), s.layers(), s.per_frame()) };
                        done |= ui.selectable_value(&mut env.lamp_shadows, s, what).clicked();
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.label("Light from all round (probe grid)");
                egui::ComboBox::from_id_salt("gi volume").selected_text(env.gi.name()).show_ui(ui, |ui| {
                    for g in hearth_render::GiVolume::ALL {
                        let what = if g == hearth_render::GiVolume::Off { "Off (the sky's)".to_string() } else { let [x, y, z] = g.dims(); format!("{} ({x} x {y} x {z} probes, {} m apart, {} a frame)", g.name(), g.spacing(), g.per_frame()) };
                        done |= ui.selectable_value(&mut env.gi, g, what).clicked();
                    }
                });
            });
            done |= ui.checkbox(&mut env.ray_tracing, "Ray tracing (on graphics cards that have it)").changed();
        });
        egui::CollapsingHeader::new("Finish").default_open(true).show(ui, |ui| {
            let p = &mut env.post;
            done |= finished(&ui.add(egui::Slider::new(&mut p.bloom, 0.0..=1.0).text("Glow (bloom)")));
            done |= finished(&ui.add(egui::Slider::new(&mut p.bloom_threshold, 0.2..=4.0).text("Glows above")));
            done |= finished(&ui.add(egui::Slider::new(&mut p.saturation, 0.0..=2.0).text("Colour")));
            done |= finished(&ui.add(egui::Slider::new(&mut p.contrast, 0.5..=1.5).text("Contrast")));
            done |= finished(&ui.add(egui::Slider::new(&mut p.warmth, -1.0..=1.0).text("Cool to warm")));
            done |= finished(&ui.add(egui::Slider::new(&mut p.vignette, 0.0..=1.0).text("Dark corners")));
            done |= finished(&ui.add(egui::Slider::new(&mut p.grain, 0.0..=1.0).text("Film grain")));
            done |= finished(&ui.add(egui::Slider::new(&mut p.ao, 0.0..=2.0).text("Shade in corners (AO)")));
            done |= finished(&ui.add(egui::Slider::new(&mut p.ao_radius, 0.1..=3.0).text("AO reach (m)")));
            done |= ui.checkbox(&mut p.smooth_edges, "Smooth jagged edges").changed();
            done |= ui.checkbox(&mut p.temporal, "Smooth edges over time (TAA)").changed();
            ui.horizontal(|ui| {
                ui.label("Upscaler (draws smaller, rebuilds over frames)");
                egui::ComboBox::from_id_salt("upscaler").selected_text(p.upscale.name()).show_ui(ui, |ui| {
                    for u in hearth_render::Upscale::ALL {
                        let pct = (u.scale() * 100.0).round();
                        done |= ui.selectable_value(&mut p.upscale, u, if u == hearth_render::Upscale::Off { "Off (full size)".to_string() } else { format!("{} ({pct}% size)", u.name()) }).clicked();
                    }
                });
            });
            if p.upscale != hearth_render::Upscale::Off {
                done |= finished(&ui.add(egui::Slider::new(&mut p.upscale_sharpen, 0.0..=1.0).text("Upscaler sharpening")));
            }
            done |= finished(&ui.add(egui::Slider::new(&mut p.reflections, 0.0..=2.0).text("Reflections")));
            done |= finished(&ui.add(egui::Slider::new(&mut p.bounce, 0.0..=3.0).text("Bounced light")));
            ui.separator();
            done |= finished(&ui.add(egui::Slider::new(&mut p.focus_distance, 0.0..=100.0).logarithmic(true).text("Focus at (m, 0 = everything sharp)")));
            if p.focus_distance > 0.0 {
                done |= finished(&ui.add(egui::Slider::new(&mut p.focus_range, 0.1..=20.0).logarithmic(true).text("Sharp either side (m)")));
                done |= finished(&ui.add(egui::Slider::new(&mut p.focus_blur, 0.0..=0.05).text("Most blur")));
            }
            done |= finished(&ui.add(egui::Slider::new(&mut p.motion_blur, 0.0..=2.0).text("Motion blur")));
            done |= ui.checkbox(&mut p.eye_adaptation, "The eye gets used to dark and bright").changed();
            if p.eye_adaptation {
                done |= finished(&ui.add(egui::Slider::new(&mut p.adapt_speed, 0.1..=5.0).text("How quickly")));
                done |= finished(&ui.add(egui::Slider::new(&mut p.adapt_max, 1.0..=16.0).text("Brightens up to (times)")));
                done |= finished(&ui.add(egui::Slider::new(&mut p.adapt_min, 0.05..=1.0).text("Darkens down to (times)")));
            }
        });
        egui::CollapsingHeader::new("Fog").default_open(false).show(ui, |ui| {
            let mut on = env.fog.is_some();
            if ui.checkbox(&mut on, "Fog, thickest low down").changed() {
                env.fog = if on { Some(hearth_render::Fog::default()) } else { None };
                done = true;
            }
            ui.horizontal(|ui| {
                ui.label("Volumetric fog (lit by the sun and lamps; fog boxes)");
                egui::ComboBox::from_id_salt("volumetric fog").selected_text(env.volumetric.quality.name()).show_ui(ui, |ui| {
                    for q in hearth_render::FogQuality::ALL {
                        let what = if q == hearth_render::FogQuality::Off { "Off (height fog and god rays)".to_string() } else { let [x, y, z] = q.dims(); format!("{} ({x} x {y} x {z})", q.name()) };
                        done |= ui.selectable_value(&mut env.volumetric.quality, q, what).clicked();
                    }
                });
            });
            if env.volumetric.quality != hearth_render::FogQuality::Off {
                let v = &mut env.volumetric;
                done |= finished(&ui.add(egui::Slider::new(&mut v.distance, 10.0..=500.0).logarithmic(true).text("Reaches (m)")));
                done |= finished(&ui.add(egui::Slider::new(&mut v.forward, 0.0..=0.9).text("Beams toward the light")));
                done |= finished(&ui.add(egui::Slider::new(&mut v.brightness, 0.0..=4.0).text("Light in the fog")));
                done |= ui.checkbox(&mut v.lamps, "Lamps light the fog").changed();
            }
            if let Some(f) = &mut env.fog {
                ui.horizontal(|ui| {
                    ui.label("Colour");
                    done |= ui.color_edit_button_rgb(&mut f.color).changed();
                });
                done |= finished(&ui.add(egui::Slider::new(&mut f.density, 0.0..=0.3).logarithmic(true).text("Thickness")));
                done |= finished(&ui.add(egui::Slider::new(&mut f.height_falloff, 0.0..=2.0).text("Thins going up")));
                done |= finished(&ui.add(egui::DragValue::new(&mut f.base_height).speed(0.1).prefix("Thickest at ").suffix(" m")));
                done |= finished(&ui.add(egui::Slider::new(&mut f.max, 0.0..=1.0).text("Hides at most")));
                done |= finished(&ui.add(egui::Slider::new(&mut f.sun_glow, 0.0..=2.0).text("Sun glow")));
            }
        });
        egui::CollapsingHeader::new("God rays").default_open(true).show(ui, |ui| {
            let mut on = env.god_rays.is_some();
            if ui.checkbox(&mut on, "Beams of sunlight in the air").changed() {
                env.god_rays = if on { Some(GodRays::default()) } else { None };
                done = true;
            }
            if let Some(g) = &mut env.god_rays {
                done |= finished(&ui.add(egui::Slider::new(&mut g.density, 0.0..=0.4).text("Haze")));
                done |= finished(&ui.add(egui::Slider::new(&mut g.strength, 0.0..=4.0).text("Brightness")));
                done |= finished(&ui.add(egui::Slider::new(&mut g.toward_sun, 0.0..=0.9).text("Brighter toward the sun")));
                egui::ComboBox::from_id_salt("ray steps").selected_text(format!("{} steps", g.steps)).show_ui(ui, |ui| {
                    for (n, label) in [(16, "16 (handhelds)"), (32, "32 (normal)"), (64, "64 (best)")] {
                        done |= ui.selectable_value(&mut g.steps, n, label).clicked();
                    }
                });
            }
        });
        if let Some(music) = self.game.world.resource_mut::<hearth_audio::Music>() {
            egui::CollapsingHeader::new("Music").default_open(false).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Song");
                    done |= finished(&ui.add(egui::TextEdit::singleline(&mut music.song).hint_text("none").desired_width(160.0)));
                });
                done |= finished(&ui.add(egui::Slider::new(&mut music.volume, -40.0..=12.0).text("Volume (dB)")));
                done |= finished(&ui.add(egui::Slider::new(&mut music.fade, 0.0..=10.0).text("Fades across (s)")));
                done |= ui.checkbox(&mut music.looping, "Loops").changed();
            });
        }
        if let Some(mixer) = self.game.world.resource_mut::<hearth_audio::Mixer>() {
            egui::CollapsingHeader::new("Mixing").default_open(false).show(ui, |ui| {
                done |= finished(&ui.add(egui::Slider::new(&mut mixer.master, -40.0..=12.0).text("Everything (dB)")));
                for b in &mut mixer.buses {
                    ui.horizontal(|ui| {
                        done |= ui.checkbox(&mut b.muted, "").on_hover_text("Muted").changed();
                        done |= finished(&ui.add(egui::Slider::new(&mut b.volume, -40.0..=12.0).text(b.name.clone())));
                    });
                }
                ui.label("Ducking: while one plays, another is turned down");
                let names: Vec<String> = mixer.buses.iter().map(|b| b.name.clone()).collect();
                let mut gone = None;
                for (i, d) in mixer.ducks.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label("While");
                        egui::ComboBox::from_id_salt(("duck when", i)).selected_text(d.when.clone()).show_ui(ui, |ui| {
                            for n in &names {
                                done |= ui.selectable_value(&mut d.when, n.clone(), n).clicked();
                            }
                        });
                        ui.label("plays, lower");
                        egui::ComboBox::from_id_salt(("duck lower", i)).selected_text(d.lower.clone()).show_ui(ui, |ui| {
                            for n in &names {
                                done |= ui.selectable_value(&mut d.lower, n.clone(), n).clicked();
                            }
                        });
                        done |= finished(&ui.add(egui::DragValue::new(&mut d.by).range(0.0..=40.0).suffix(" dB")));
                        done |= finished(&ui.add(egui::DragValue::new(&mut d.fade).range(0.0..=5.0).speed(0.05).suffix(" s")));
                        if ui.small_button("✕").on_hover_text("Stop this ducking").clicked() {
                            gone = Some(i);
                        }
                    });
                }
                if let Some(i) = gone {
                    mixer.ducks.remove(i);
                    done = true;
                }
                if ui.button("Add ducking").clicked() {
                    mixer.ducks.push(hearth_audio::Duck::default());
                    done = true;
                }
            });
        }
        if done {
            self.changed();
        }
    }

    fn viewport(&mut self, ui: &mut egui::Ui, renderer: &mut Renderer) {
        let ppp = ui.ctx().pixels_per_point();
        // Split 2 and Split 4 (the approved Viewport): the main view top left, the others beside and below it.
        let rects = viewport::split_rects(ui.available_rect_before_wrap(), self.split, 6.0);
        let avail = rects[0].size();
        // Settings › Performance › Render scale: a smaller picture, stretched to fill the view.
        let scale = self.settings.values.render_scale.clamp(25, 100) as f32 / 100.0;
        self.wanted_view = [(avail.x * ppp * scale).round().max(16.0) as u32, (avail.y * ppp * scale).round().max(16.0) as u32];
        let Some((id, _)) = self.view_texture else {
            ui.label("Starting the view…");
            return;
        };
        let response = ui.put(rects[0], egui::Image::new(egui::load::SizedTexture::new(id, avail)).sense(egui::Sense::click_and_drag()));
        self.split_views(ui, &rects[1..], renderer);
        self.view_rect = response.rect;
        // A model or prefab dragged from the Files tab: added where it's dropped, on the ground.
        if let Some(f) = response.dnd_release_payload::<files::File>() {
            let at = ui.input(|i| i.pointer.interact_pos()).map(|p| (p - response.rect.min) / response.rect.size()).map(|v| Vec2::new(v.x, v.y));
            let name = f.path.to_string_lossy().into_owned();
            let added = if f.kind == files::Kind::Prefab { self.add_prefab(&name, renderer) } else { self.add_model(&name, renderer) };
            match added {
                Ok(e) => {
                    if let Some(at) = at {
                        let p = self.ground_at(renderer, at);
                        if let Some(t) = self.game.world.get_mut::<Transform>(e) {
                            t.translation = p;
                        }
                    }
                }
                Err(e) => self.note(e),
            }
        }
        self.handles(ui, response.rect, renderer);
        // Look around with the right mouse button, fly with WASD (Q and E down and up) while holding it.
        if response.dragged_by(egui::PointerButton::Secondary) {
            let d = response.drag_delta();
            let look = self.settings.values.look_speed;
            self.camera.yaw -= d.x * look;
            self.camera.pitch = (self.camera.pitch - d.y * look).clamp(-89.0, 89.0);
            if d != egui::Vec2::ZERO {
                self.view_kind = viewport::ViewKind::Perspective;
            }
            let dt = ui.input(|i| i.stable_dt).min(0.1);
            let (fwd, side, up, fast) = ui.input(|i| {
                use egui::Key;
                let k = |a: Key, b: Key| i.key_down(a) as i32 as f32 - i.key_down(b) as i32 as f32;
                (k(Key::W, Key::S), k(Key::D, Key::A), k(Key::E, Key::Q), i.modifiers.shift)
            });
            let r = self.camera.rotation();
            let speed = if fast { self.settings.values.fast_speed } else { self.settings.values.fly_speed };
            self.camera.eye += (r * Vec3::Y * fwd + r * Vec3::X * side + Vec3::Z * up) * speed * dt;
            ui.ctx().request_repaint();
        }
        if response.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 {
                let r = self.camera.rotation();
                self.camera.eye += r * Vec3::Y * scroll * 0.02;
            }
        }
        self.terrain_brush(ui, &response, renderer);
        if self.brush.is_none() && response.clicked_by(egui::PointerButton::Primary) {
            if let Some(p) = response.interact_pointer_pos() {
                let at = (p - response.rect.min) / response.rect.size();
                let alt = ui.input(|i| i.modifiers.alt);
                let face = if alt { self.pick_face(renderer, Vec2::new(at.x, at.y)) } else { None };
                match face {
                    Some(f) => self.picked_face = Some(f),
                    None => {
                        let before = self.selected;
                        self.selected = self.pick(renderer, Vec2::new(at.x, at.y));
                        if self.selected != before {
                            self.picked_face = None;
                        }
                    }
                }
            }
        }
        self.draw_picked_face(ui, response.rect, renderer);
        // The approved Viewport's controls over the view.
        self.view_overlay(ui, response.rect, renderer);
        // The status chips, bottom left of the view (the approved editor): frames a second, what's drawn, memory.
        let fps = if self.frame_time > 0.0 { 1.0 / self.frame_time } else { 0.0 };
        let things = self.game.world.query::<Name>().filter(|(e, _)| !self.game.world.has::<FromModel>(*e)).count();
        let mut chips = vec![format!("{fps:.0} fps"), format!("{things} things · {} triangles", renderer.last_triangles)];
        if let Some(mb) = hub::memory_mb() {
            chips.push(format!("{mb} MB"));
        }
        let mut x = response.rect.left() + 14.0;
        // Something chosen: the approved Viewport's status bar (its name, where it is, frames a second) instead.
        if self.status_bar(ui, response.rect) {
            chips.clear();
        }
        for c in chips {
            let g = ui.painter().layout_no_wrap(c, egui::FontId::monospace(11.5), look::SOFT);
            let r = egui::Rect::from_min_size(egui::pos2(x, response.rect.bottom() - 36.0), g.size() + egui::vec2(18.0, 10.0));
            ui.painter().rect_filled(r, egui::CornerRadius::same(8), egui::Color32::from_rgba_unmultiplied(0x17, 0x15, 0x13, 225));
            x = r.right() + 8.0;
            ui.painter().galley(r.min + egui::vec2(9.0, 5.0), g, look::SOFT);
        }
        self.face_handle(ui, response.rect, renderer);
        // A box around the chosen thing.
        if let Some(e) = self.selected {
            if let Some(m) = self.game.world.get::<Model>(e).copied().or_else(|| self.first_model_under(e).and_then(|c| self.game.world.get::<Model>(c).copied())) {
                let owner = if self.game.world.has::<Model>(e) { e } else { self.first_model_under(e).unwrap_or(e) };
                if let (Some((lo, hi)), Some(g)) = (renderer.mesh_bounds(m.mesh), self.game.world.get::<GlobalTransform>(owner)) {
                    self.draw_box(ui, response.rect, renderer, g.0, lo, hi);
                }
            }
        }
        if self.playing.is_some() {
            ui.painter().text(response.rect.left_top() + egui::vec2(16.0, 66.0), egui::Align2::LEFT_TOP, "PLAYING", egui::FontId::proportional(18.0), egui::Color32::from_rgb(255, 120, 80));
        }
    }

    /// Arrows on the chosen thing: drag one to move it along that way (or turn it round that way, or size it).
    fn handles(&mut self, ui: &mut egui::Ui, rect: egui::Rect, renderer: &Renderer) {
        self.handle_points = None;
        if self.tool == Tool::Select || self.brush.is_some() {
            self.drag = None;
            return;
        }
        let Some(e) = self.selected.filter(|&e| self.game.world.is_alive(e) && !self.game.world.has::<FromModel>(e)) else { return };
        let (Some(g), Some(t)) = (self.game.world.get::<GlobalTransform>(e).map(|g| g.0), self.game.world.get::<Transform>(e).copied()) else { return };
        let vp = self.scene.camera.view_proj(renderer.width as f32 / renderer.height.max(1) as f32);
        let screen = |p: Vec3| -> Option<egui::Pos2> {
            let c = vp * p.extend(1.0);
            (c.w > 0.05).then(|| egui::pos2(rect.min.x + (c.x / c.w * 0.5 + 0.5) * rect.width(), rect.min.y + (0.5 - c.y / c.w * 0.5) * rect.height()))
        };
        let origin = g.transform_point3(Vec3::ZERO);
        let Some(p0) = screen(origin) else { return };
        // Viewport options › Gizmo size.
        let length = (self.scene.camera.eye - origin).length().max(0.5) * 0.15 * self.settings.values.gizmo_size.clamp(0.25, 4.0);
        // Sizing goes along the thing's own sides; moving and turning along the world's, or its own when Local.
        let (_, own_turn, _) = g.to_scale_rotation_translation();
        let own = self.tool == Tool::Size || self.settings.values.local_axes;
        let axes: [Vec3; 3] = if own { [own_turn * Vec3::X, own_turn * Vec3::Y, own_turn * Vec3::Z] } else { [Vec3::X, Vec3::Y, Vec3::Z] };
        let colours = [egui::Color32::from_rgb(235, 80, 70), egui::Color32::from_rgb(110, 210, 90), egui::Color32::from_rgb(80, 140, 245)];
        let mut ends = [p0; 3];
        for k in 0..3 {
            match screen(origin + axes[k] * length) {
                Some(p) => ends[k] = p,
                None => return,
            }
        }
        self.handle_points = Some([p0, ends[0], ends[1], ends[2]]);
        let painter = ui.painter().with_clip_rect(rect);
        // The parent's space (positions and turns are stored relative to the parent).
        let parent = self.game.world.get::<Parent>(e).and_then(|p| self.game.world.get::<GlobalTransform>(p.0)).map(|g| g.0).unwrap_or(Mat4::IDENTITY);
        let into_parent = parent.inverse();
        let mut finished_drag = false;
        let mut new_t = t;
        let snap = self.snap_now(ui);
        let (snap_move, snap_turn) = (self.settings.values.snap_move, self.settings.values.snap_turn);
        for k in 0..3 {
            let id = egui::Id::unique(("hearth editor handle", k));
            let hit = egui::Rect::from_center_size(ends[k], egui::vec2(22.0, 22.0)).union(egui::Rect::from_two_pos(p0, ends[k]).expand(4.0));
            let r = ui.interact(hit.intersect(rect), id, egui::Sense::drag());
            let hot = r.hovered() || r.dragged();
            let stroke = egui::Stroke::new(if hot { 4.0 } else { 2.5 }, colours[k]);
            painter.line_segment([p0, ends[k]], stroke);
            match self.tool {
                Tool::Move => {
                    painter.circle_filled(ends[k], if hot { 7.0 } else { 5.5 }, colours[k]);
                }
                Tool::Turn => {
                    painter.circle_stroke(ends[k], if hot { 8.0 } else { 6.5 }, stroke);
                }
                Tool::Size => {
                    painter.rect_filled(egui::Rect::from_center_size(ends[k], egui::vec2(10.0, 10.0)), 1.0, colours[k]);
                }
                Tool::Select => {}
            }
            // A drag starts from the thing as it was, and adds up (so it can snap).
            if r.drag_started_by(egui::PointerButton::Primary) {
                self.drag = Some(viewport::HandleDrag { axis: k, start: t, amount: 0.0 });
            }
            if r.dragged_by(egui::PointerButton::Primary) {
                let along_screen = ends[k] - p0;
                let px = along_screen.length();
                if let Some(d) = self.drag.as_mut().filter(|d| d.axis == k) {
                    if px > 2.0 {
                        let m = r.drag_delta();
                        let pixels = (m.x * along_screen.x + m.y * along_screen.y) / px;
                        let world = pixels / px * length;
                        d.amount += match self.tool {
                            Tool::Turn => (pixels * 0.01).to_degrees(),
                            Tool::Size => world / length,
                            _ => world,
                        };
                    }
                    let amount = viewport::drag_amount(self.tool, d.amount, snap, snap_move, snap_turn);
                    let start = d.start;
                    new_t = start;
                    match self.tool {
                        Tool::Move => new_t.translation = start.translation + into_parent.transform_vector3(axes[k] * amount),
                        Tool::Turn => {
                            let axis = into_parent.transform_vector3(axes[k]).normalize_or(axes[k]);
                            new_t.rotation = (viewport::turn(axis, amount) * start.rotation).normalize();
                        }
                        Tool::Size => new_t.scale[k] = (start.scale[k] * (1.0 + amount).max(0.05)).max(0.001),
                        Tool::Select => {}
                    }
                }
            }
            finished_drag |= r.drag_stopped();
        }
        painter.circle_filled(p0, 3.5, egui::Color32::WHITE);
        if new_t != t {
            if let Some(tt) = self.game.world.get_mut::<Transform>(e) {
                *tt = new_t;
            }
            self.game.world.update_transforms();
        }
        if finished_drag {
            self.drag = None;
            self.changed();
        }
    }

    fn first_model_under(&self, e: Entity) -> Option<Entity> {
        let mut todo = vec![e];
        let mut n = 0;
        while let Some(x) = todo.pop() {
            n += 1;
            if n > 10_000 {
                break;
            }
            if self.game.world.has::<Model>(x) {
                return Some(x);
            }
            if let Some(c) = self.game.world.get::<Children>(x) {
                todo.extend(c.0.iter().copied());
            }
        }
        None
    }

    fn draw_box(&self, ui: &egui::Ui, rect: egui::Rect, renderer: &Renderer, m: Mat4, lo: Vec3, hi: Vec3) {
        let vp = self.scene.camera.view_proj(renderer.width as f32 / renderer.height.max(1) as f32) * m;
        let corner = |i: usize| Vec3::new(if i & 1 == 0 { lo.x } else { hi.x }, if i & 2 == 0 { lo.y } else { hi.y }, if i & 4 == 0 { lo.z } else { hi.z });
        let screen = |p: Vec3| -> Option<egui::Pos2> {
            let c = vp * p.extend(1.0);
            if c.w <= 0.01 {
                return None;
            }
            let (x, y) = (c.x / c.w, c.y / c.w);
            Some(egui::pos2(rect.min.x + (x * 0.5 + 0.5) * rect.width(), rect.min.y + (0.5 - y * 0.5) * rect.height()))
        };
        let stroke = egui::Stroke::new(1.5, egui::Color32::from_rgb(255, 170, 60));
        let painter = ui.painter().with_clip_rect(rect);
        for (a, b) in [(0, 1), (2, 3), (4, 5), (6, 7), (0, 2), (1, 3), (4, 6), (5, 7), (0, 4), (1, 5), (2, 6), (3, 7)] {
            if let (Some(pa), Some(pb)) = (screen(corner(a)), screen(corner(b))) {
                painter.line_segment([pa, pb], stroke);
            }
        }
    }

    fn asking_box(&mut self, ui: &mut egui::Ui, renderer: &mut Renderer) {
        let Some((what, mut text)) = self.asking.clone() else { return };
        let title = match what {
            Asking::SaveAs => "Save the level as",
            Asking::AddModel => "Add a model file",
            Asking::AddPrefab => "Add a prefab",
            Asking::SavePrefab => "Save this as a prefab",
        };
        let mut close = false;
        let mut go = false;
        egui::Window::new(title).collapsible(false).resizable(false).show(ui.ctx(), |ui| {
            ui.label(match what {
                Asking::AddModel => "The file (.glb or .gltf), from the level's folder or a full path:",
                _ => "The file:",
            });
            let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(420.0));
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                go = true;
            }
            ui.horizontal(|ui| {
                go |= ui.button(match what {
                    Asking::SaveAs => "Save",
                    Asking::AddModel | Asking::AddPrefab => "Add",
                    Asking::SavePrefab => "Save",
                })
                .clicked();
                close |= ui.button("Cancel").clicked();
            });
        });
        self.asking = Some((what, text.clone()));
        if go {
            let result = match what {
                Asking::SaveAs => self.save(Path::new(&text)),
                Asking::AddModel => self.add_model(&text, renderer).map(|_| ()),
                Asking::AddPrefab => self.add_prefab(&text, renderer).map(|_| ()),
                Asking::SavePrefab => self.save_prefab(Path::new(&text)),
            };
            match result {
                Ok(()) => close = true,
                Err(e) => self.note(e),
            }
        }
        if close {
            self.asking = None;
        }
    }
}

fn body_name(b: Body) -> &'static str {
    match b {
        Body::Dynamic => "Moved by physics (falls, gets pushed)",
        Body::Fixed => "Never moves (floors, walls)",
        Body::Moved => "Moved by the game (doors, lifts)",
    }
}

/// Opens a web page in the browser.
pub fn open_link(url: &str) -> Result<(), String> {
    std::process::Command::new("xdg-open").arg(url).spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// "Linux", "Windows" (the About box's version line).
fn about_os() -> &'static str {
    match std::env::consts::OS {
        "linux" => "Linux",
        "windows" => "Windows",
        "macos" => "macOS",
        o => o,
    }
}

/// Check for updates, while it asks GitHub (then the newest release's name, or why it couldn't tell).
pub type Checking = std::sync::Arc<std::sync::Mutex<Option<Result<String, String>>>>;

/// An edit is finished: a drag let go, a typed number entered, or a click.
pub(crate) fn finished(r: &egui::Response) -> bool {
    r.drag_stopped() || r.lost_focus() || (r.changed() && !r.dragged() && !r.has_focus())
}

fn vec3_row(ui: &mut egui::Ui, label: &str, v: &mut Vec3, speed: f64) -> bool {
    let mut done = false;
    ui.horizontal(|ui| {
        ui.label(label);
        done |= finished(&ui.add(egui::DragValue::new(&mut v.x).speed(speed).prefix("x ")));
        done |= finished(&ui.add(egui::DragValue::new(&mut v.y).speed(speed).prefix("y ")));
        done |= finished(&ui.add(egui::DragValue::new(&mut v.z).speed(speed).prefix("z ")));
    });
    done
}

/// Where a ray (from `o` along `d`) first enters a box, if it does.
fn ray_box(o: Vec3, d: Vec3, lo: Vec3, hi: Vec3) -> Option<f32> {
    let mut t0 = 0.0f32;
    let mut t1 = f32::INFINITY;
    for k in 0..3 {
        if d[k].abs() < 1e-8 {
            if o[k] < lo[k] || o[k] > hi[k] {
                return None;
            }
        } else {
            let (a, b) = ((lo[k] - o[k]) / d[k], (hi[k] - o[k]) / d[k]);
            t0 = t0.max(a.min(b));
            t1 = t1.min(a.max(b));
        }
    }
    (t0 <= t1).then_some(t0)
}

/// Draws the editor into a picture without a window (for tests and screenshots): `frames` frames at `size`.
pub fn screenshot(editor: &mut Editor, renderer: &mut Renderer, size: [u32; 2], frames: u32) -> Result<Vec<u8>, String> {
    let mut d = Driver::new(renderer, size);
    // A new painter: the view's pictures (the view, split views, the material preview) are handed to it afresh.
    editor.view_texture = None;
    for s in &mut editor.splits {
        s.texture = None;
    }
    if let Some(m) = &mut editor.materials {
        m.picture = None;
    }
    editor.anim_view.picture = None;
    if let Some(c) = &mut editor.cine {
        c.picture = None;
    }
    let mut last = Vec::new();
    for _ in 0..frames.max(1) {
        last = d.frame(editor, renderer, Vec::new())?;
    }
    Ok(last)
}

/// Runs the editor without a window, frame by frame, with made-up mouse and keyboard events (tests, screenshots).
pub struct Driver {
    ctx: egui::Context,
    egui_r: egui_wgpu::Renderer,
    target: wgpu::Texture,
    size: [u32; 2],
}

impl Driver {
    pub fn new(renderer: &Renderer, size: [u32; 2]) -> Driver {
        let format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let egui_r = egui_wgpu::Renderer::new(renderer.device(), format, egui_wgpu::RendererOptions::default());
        let target = renderer.device().create_texture(&wgpu::TextureDescriptor {
            label: Some("editor screenshot"),
            size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        // Hearth's look, as the editor's window has it (so screenshots show what people see).
        let ctx = egui::Context::default();
        look::apply(&ctx);
        Driver { ctx, egui_r, target, size }
    }

    /// One frame with these events; gives back the picture.
    pub fn frame(&mut self, editor: &mut Editor, renderer: &mut Renderer, events: Vec<egui::Event>) -> Result<Vec<u8>, String> {
        let size = self.size;
        editor.sync_view_texture(&mut self.egui_r, renderer);
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(size[0] as f32, size[1] as f32))), events, ..Default::default() };
        let full = self.ctx.run_ui(input, |ui| editor.ui(ui, renderer));
        editor.frame(renderer, 1.0 / 60.0);
        self.paint_out(full, renderer)
    }

    /// One frame of something other than the editor (the splash): gives back the picture.
    pub fn draw(&mut self, renderer: &Renderer, mut f: impl FnMut(&mut egui::Ui)) -> Result<Vec<u8>, String> {
        let size = self.size;
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(size[0] as f32, size[1] as f32))), ..Default::default() };
        let full = self.ctx.run_ui(input, |ui| f(ui));
        self.paint_out(full, renderer)
    }

    fn paint_out(&mut self, full: egui::FullOutput, renderer: &Renderer) -> Result<Vec<u8>, String> {
        let size = self.size;
        let view = self.target.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = renderer.device().create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("editor screenshot") });
        {
            let _clear = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("clear"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
                multiview_mask: None,
            });
        }
        paint::paint(&mut self.egui_r, &self.ctx, full, size, renderer.device(), renderer.queue(), &mut encoder, &view);
        renderer.queue().submit(Some(encoder.finish()));
        renderer.read_rgba(&self.target)
    }
}

/// Things the tests check.
pub fn names(world: &World) -> HashMap<String, Entity> {
    world.query::<Name>().map(|(e, n)| (n.0.clone(), e)).collect()
}

/// The level to go back to when Play stops: the level as it was, with the components of the things marked to keep
/// (their numbers in it) as they are now (`now` gives a thing's components, None when it's gone). Gives how many
/// were kept. A thing made while playing isn't in the level, so it can't be kept.
pub fn keep_from_play(before: &Value, keep: &std::collections::BTreeSet<u64>, now: impl Fn(u64) -> Option<serde_json::Map<String, Value>>) -> (Value, usize) {
    let mut level = before.clone();
    let mut kept = 0;
    if let Some(list) = level["entities"].as_array_mut() {
        for item in list.iter_mut() {
            let Some(id) = item["id"].as_u64() else { continue };
            if !keep.contains(&id) {
                continue;
            }
            if let Some(comps) = now(id) {
                item["components"] = Value::Object(comps);
                kept += 1;
            }
        }
    }
    (level, kept)
}

#[cfg(test)]
mod keep_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_things_marked_keep_their_changes_from_play() {
        let before = json!({"format": 3, "entities": [
            {"id": 1, "components": {"Name": "Door", "Transform": {"x": 0}}},
            {"id": 2, "components": {"Name": "Lamp", "Transform": {"x": 5}}}
        ]});
        let keep: std::collections::BTreeSet<u64> = [1, 9].into_iter().collect();
        let now = |id: u64| match id {
            1 => Some(json!({"Name": "Door", "Transform": {"x": 3}}).as_object().unwrap().clone()),
            2 => Some(json!({"Name": "Lamp", "Transform": {"x": 99}}).as_object().unwrap().clone()),
            _ => None,
        };
        let (level, kept) = keep_from_play(&before, &keep, now);
        assert_eq!(kept, 1, "the door, marked; 9 wasn't in the level");
        assert_eq!(level["entities"][0]["components"]["Transform"]["x"], 3, "the door keeps where it was moved in Play");
        assert_eq!(level["entities"][1]["components"]["Transform"]["x"], 5, "the lamp, not marked, goes back");
    }
}
