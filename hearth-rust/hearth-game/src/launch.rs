//! The game launcher (O3DE's game launcher, LauncherUnified): plays a level on its own, the way the finished game
//! runs, with no editor. `hearth-launcher LEVEL.json` (see `Options::parse` for the rest).

use std::path::{Path, PathBuf};

use glam::Vec3;
use hearth_render::Renderer;
use hearth_world::Transform;

use crate::{levels, Fly, Game, Settings, View};

/// What the launcher was asked to do.
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    pub level: PathBuf,
    /// The game's name (its window title, and where its settings and crash reports go). From the level's folder
    /// when not given.
    pub title: String,
    /// Overrides for this run only (not remembered).
    pub fullscreen: Option<bool>,
    pub size: Option<(u32, u32)>,
    pub sound: Option<bool>,
    /// Co-op: host on this port, or join this address ("pc-name:47900"), with this password and player name.
    pub host: Option<u16>,
    pub join: Option<String>,
    pub password: String,
    pub name: String,
    /// Played from the editor: the playtest overlay (keys for pause, screenshots, a free camera; Esc goes back).
    pub playtest: bool,
}

pub const USAGE: &str = "hearth-launcher LEVEL.json [--title NAME] [--fullscreen | --windowed] [--size 1920x1080] [--no-sound] [--host PORT | --join ADDRESS] [--password WORDS] [--name PLAYER] [--playtest]";

impl Options {
    /// Reads the command line (without the program's own name).
    pub fn parse(args: &[String]) -> Result<Options, String> {
        let mut level = None;
        let mut o = Options { level: PathBuf::new(), title: String::new(), fullscreen: None, size: None, sound: None, host: None, join: None, password: String::new(), name: String::new(), playtest: false };
        let mut it = args.iter();
        while let Some(a) = it.next() {
            match a.as_str() {
                "--fullscreen" => o.fullscreen = Some(true),
                "--windowed" => o.fullscreen = Some(false),
                "--no-sound" => o.sound = Some(false),
                "--playtest" => o.playtest = true,
                "--title" => o.title = it.next().ok_or("--title needs a name")?.clone(),
                "--size" => {
                    let v = it.next().ok_or("--size needs WIDTHxHEIGHT, like 1920x1080")?;
                    let (w, h) = v.split_once(['x', 'X']).ok_or_else(|| format!("--size {v}: use WIDTHxHEIGHT, like 1920x1080"))?;
                    let (w, h) = (w.trim().parse::<u32>().map_err(|_| format!("--size {v}: {w} isn't a number"))?, h.trim().parse::<u32>().map_err(|_| format!("--size {v}: {h} isn't a number"))?);
                    if w < 320 || h < 200 {
                        return Err(format!("--size {v} is too small (at least 320x200)"));
                    }
                    o.size = Some((w, h));
                }
                "--host" => {
                    let v = it.next().ok_or("--host needs a port, like 47900")?;
                    o.host = Some(v.parse().map_err(|_| format!("--host {v}: a port is a number, like 47900"))?);
                }
                "--join" => o.join = Some(it.next().ok_or("--join needs the host's address, like pc-name:47900")?.clone()),
                "--password" => o.password = it.next().ok_or("--password needs the words")?.clone(),
                "--name" => o.name = it.next().ok_or("--name needs the player's name")?.clone(),
                "-h" | "--help" => return Err(USAGE.into()),
                flag if flag.starts_with("--") => return Err(format!("{flag} isn't something the launcher knows\n{USAGE}")),
                path if level.is_none() => level = Some(PathBuf::from(path)),
                extra => return Err(format!("only one level at a time (\"{extra}\" too)\n{USAGE}")),
            }
        }
        o.level = level.ok_or_else(|| format!("which level? {USAGE}"))?;
        if o.host.is_some() && o.join.is_some() {
            return Err("host or join, not both".into());
        }
        if (o.host.is_some() || o.join.is_some()) && o.password.trim().len() < 4 {
            return Err("co-op needs --password with at least 4 letters (the same on every computer)".into());
        }
        if o.title.is_empty() {
            o.title = default_title(&o.level);
        }
        Ok(o)
    }

    /// The window settings: the game's remembered ones, then this run's overrides. Also why the remembered ones
    /// couldn't be read, if so.
    pub fn settings(&self, remembered: &Path) -> (Settings, Option<String>) {
        let start = Settings { capture_mouse: true, ..Settings::default() };
        let (mut s, problem) = Settings::load(remembered, start);
        if let Some(f) = self.fullscreen {
            s.fullscreen = f;
        }
        if let Some((w, h)) = self.size {
            (s.width, s.height) = (w, h);
        }
        if let Some(on) = self.sound {
            s.sound = on;
        }
        (s, problem)
    }
}

/// A game's name from its level's place: the project folder above "Levels", else the level's own name.
pub fn default_title(level: &Path) -> String {
    let parent = level.parent();
    let project = parent.filter(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("levels"))).and_then(|p| p.parent()).and_then(|p| p.file_name());
    project.or_else(|| level.file_stem()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "Hearth game".into())
}

/// Loads the level into the game and makes it playable: a camera to see through (a flying one when the level has
/// none), the fly controls when it uses them. Gives back what went wrong along the way; a level that can't be
/// read at all is an error.
pub fn prepare(game: &mut Game, renderer: &mut Renderer, level: &Path) -> Result<Vec<String>, String> {
    // Parts of the world streamed in as you go are found next to the level.
    if let (Some(s), Some(dir)) = (game.world.resource_mut::<crate::streaming::Streaming>(), level.parent()) {
        s.folder = dir.to_path_buf();
    }
    // The project's folder (cinematics' voice lines and sounds are named from it).
    let root = level.ancestors().find(|a| a.join("project.json").is_file()).or(level.parent()).map(Path::to_path_buf).unwrap_or_default();
    // Its abilities file (fighting).
    if let Some(c) = game.world.resource_mut::<crate::combat::Combat>() {
        c.file = root.join("abilities.json");
    }
    game.world.insert_resource(crate::cinematics::ProjectFolder(root));
    // The project's physics (gravity, steps a second, what collides with what).
    if let Some(project) = level.ancestors().find(|a| a.join("project.json").is_file()) {
        let (s, problem) = hearth_physics::Settings::load(project);
        game.physics.use_settings(&s);
        if let Some(p) = problem {
            eprintln!("the project's physics settings couldn't be read: {p}");
        }
    }
    // And its scripts.
    if let (Some(s), Some(dir)) = (game.world.resource_mut::<crate::scripting::Scripts>(), level.parent()) {
        s.folder = dir.to_path_buf();
    }
    let (_, mut notes) = levels::load_file(&mut game.world, renderer, &levels::registry(), level).map_err(|e| format!("the level {} couldn't be opened: {e}", level.display()))?;
    if game.world.query::<View>().next().is_none() {
        let cam = game.world.spawn_named("Camera", Transform::at(Vec3::new(0.0, -10.0, 3.0)));
        game.world.insert(cam, View::default());
        game.world.insert(cam, Fly::default());
        notes.push("the level has no camera, so a flying one was added (move with WASD or the left stick)".into());
    }
    if game.world.query::<Fly>().next().is_some() && !game.update.names().contains(&"fly") {
        game.update.add("fly", Fly::system);
    }
    game.world.update_transforms();
    Ok(notes)
}

/// Starts co-op as the options say: hosting (everything in the level shared) or joining. Gives back what happened.
pub fn start_coop(game: &mut Game, options: &Options) -> Result<Option<String>, String> {
    if let Some(port) = options.host {
        let host = crate::net::Host::listen(port, &options.password, levels::registry())?;
        let port = host.port();
        crate::net::share_level(&mut game.world);
        game.world.insert_resource(host);
        return Ok(Some(format!("hosting on port {port}: others join with --join this-pc:{port} and the password")));
    }
    if let Some(addr) = &options.join {
        let name = if options.name.trim().is_empty() { std::env::var("USER").unwrap_or_else(|_| "Player".into()) } else { options.name.clone() };
        let join = crate::net::Join::connect(addr, &name, &options.password, levels::registry())?;
        game.world.insert_resource(join);
        return Ok(Some(format!("joining {addr}")));
    }
    Ok(None)
}

/// A level by its name ("Level 1", "level1", "level-1") under the project's folder (a few folders deep).
pub fn find_level(root: &Path, name: &str) -> Option<PathBuf> {
    let simple = |s: &str| s.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_lowercase();
    let want = simple(name.trim_end_matches(".json"));
    fn walk(dir: &Path, depth: usize, want: &str, simple: &dyn Fn(&str) -> String, found: &mut Option<PathBuf>) {
        if depth > 4 || found.is_some() {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        let mut list: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        list.sort();
        for p in &list {
            let file = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if file.starts_with('.') || file == "Cache" || file == "target" {
                continue;
            }
            if p.is_file() && file.ends_with(".json") && !file.ends_with(".prefab.json") && !file.ends_with(".material.json") && simple(file.trim_end_matches(".json")) == want {
                *found = Some(p.clone());
                return;
            }
        }
        for p in list.iter().filter(|p| p.is_dir()) {
            walk(p, depth + 1, want, simple, found);
        }
    }
    let mut found = None;
    walk(root, 0, &want, &simple, &mut found);
    found
}

