//! Live parts: game code in Rust written while the editor (or the game) runs, built on its own in seconds and swapped
//! in without stopping or rebuilding the engine. Each part is a small Rust library in the project's `parts/<name>/`
//! folder (its code in `src/lib.rs`, the API in `src/hearth.rs`, see part_api.rs); saving its code builds it again
//! and the new one takes over on the next frame, while playing. Claude writes parts through the editor's link
//! (`part_write`, then `parts` for how the build went and what the part said).
//!
//! A part reaches the world only through the API's table (things by name, components as level JSON, the game's
//! named values, the console), so a part built for API version 1 keeps working as the engine changes. A part that
//! panics is stopped and said in the console; the editor and game keep running. A part that doesn't build leaves
//! the one before it running.

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::SystemTime;

use hearth_world::scene::Registry;
use hearth_world::{Entity, Name, Transform, World};
use serde_json::{json, Map, Value};

/// The part API's version: a part says which it was made for, and one made for another isn't loaded.
pub const API: u32 = 1;
/// The API every part is given as its `src/hearth.rs`.
pub const API_SOURCE: &str = include_str!("part_api.rs");

/// A new part's code: it says hello and moves nothing.
pub const STARTER: &str = r#"#[macro_use]
mod hearth;
use hearth::*;

// start: when Play starts (or this part is swapped in while playing).
fn start(w: &mut World) {
    w.log("started");
}

// tick: every frame while playing. w.dt() is the frame's seconds.
fn tick(_w: &mut World) {}

// stop: when Play stops (or before a newer build takes over).
fn stop(_w: &mut World) {}

part!(start, tick, stop);
"#;

/// The engine's side of the API, laid out exactly as part_api.rs's `Host` (read by the part, not here).
#[repr(C)]
#[allow(dead_code)]
struct Host {
    ctx: *mut c_void,
    find: extern "C" fn(*mut c_void, *const u8, usize) -> u64,
    get: extern "C" fn(*mut c_void, u64, *const u8, usize, *mut usize) -> *const u8,
    set: extern "C" fn(*mut c_void, u64, *const u8, usize, *const u8, usize) -> bool,
    spawn: extern "C" fn(*mut c_void, *const u8, usize) -> u64,
    despawn: extern "C" fn(*mut c_void, u64),
    value: extern "C" fn(*mut c_void, *const u8, usize) -> f64,
    set_value: extern "C" fn(*mut c_void, *const u8, usize, f64),
    log: extern "C" fn(*mut c_void, *const u8, usize),
    dt: f32,
    time: f64,
}

/// What a call into a part can reach: the world, its component names, and where its words go.
struct Ctx {
    world: *mut World,
    registry: *const Registry,
    buf: Vec<u8>,
    said: Vec<String>,
}

fn ctx<'a>(c: *mut c_void) -> &'a mut Ctx {
    // SAFETY: the engine passes its own Ctx, alive for the whole call into the part.
    unsafe { &mut *(c as *mut Ctx) }
}

fn text<'a>(p: *const u8, n: usize) -> &'a str {
    if p.is_null() || n == 0 {
        return "";
    }
    // SAFETY: the part hands a pointer and length of its own string, alive for the call.
    std::str::from_utf8(unsafe { std::slice::from_raw_parts(p, n) }).unwrap_or("")
}

/// A thing's number for parts: its generation and index, so a number never points at a later thing in its place.
pub fn thing_id(e: Entity) -> u64 {
    ((e.generation as u64) << 32) | e.index as u64
}

pub fn thing_of(id: u64) -> Entity {
    Entity { index: id as u32, generation: (id >> 32) as u32 }
}

fn alive(c: &Ctx, id: u64) -> Option<Entity> {
    let e = thing_of(id);
    // SAFETY: see ctx.
    unsafe { &*c.world }.is_alive(e).then_some(e)
}

extern "C" fn host_find(c: *mut c_void, p: *const u8, n: usize) -> u64 {
    let c = ctx(c);
    let name = text(p, n);
    // SAFETY: see ctx.
    let world = unsafe { &*c.world };
    world.query::<Name>().find(|(_, x)| x.0 == name).map(|(e, _)| thing_id(e) + 1).unwrap_or(0)
}

extern "C" fn host_get(c: *mut c_void, id: u64, p: *const u8, n: usize, len: *mut usize) -> *const u8 {
    let c = ctx(c);
    let Some(e) = alive(c, id) else { return std::ptr::null() };
    // SAFETY: see ctx.
    let (world, registry) = unsafe { (&*c.world, &*c.registry) };
    let Some(v) = registry.save_one(world, e).remove(text(p, n)) else { return std::ptr::null() };
    c.buf = v.to_string().into_bytes();
    if !len.is_null() {
        // SAFETY: the part hands a place for the length.
        unsafe { *len = c.buf.len() };
    }
    c.buf.as_ptr()
}

extern "C" fn host_set(c: *mut c_void, id: u64, cp: *const u8, cn: usize, jp: *const u8, jn: usize) -> bool {
    let c = ctx(c);
    let Some(e) = alive(c, id) else { return false };
    // SAFETY: see ctx.
    let (world, registry) = unsafe { (&mut *c.world, &*c.registry) };
    set_component(world, registry, e, text(cp, cn), text(jp, jn))
}

/// Sets a component from JSON as a level holds it; a JSON object changes only the fields it names. False (and
/// nothing changed) when the JSON doesn't fit the component or the game has no component by that name.
pub fn set_component(world: &mut World, registry: &Registry, e: Entity, component: &str, json: &str) -> bool {
    let Ok(given) = serde_json::from_str::<Value>(json) else { return false };
    let merged = match (registry.save_one(world, e).remove(component), given) {
        (Some(Value::Object(mut was)), Value::Object(now)) => {
            for (k, v) in now {
                was.insert(k, v);
            }
            Value::Object(was)
        }
        (_, v) => v,
    };
    let mut one = Map::new();
    one.insert(component.to_string(), merged);
    registry.load_some(world, e, &one).is_empty()
}

extern "C" fn host_spawn(c: *mut c_void, p: *const u8, n: usize) -> u64 {
    let c = ctx(c);
    // SAFETY: see ctx.
    let world = unsafe { &mut *c.world };
    thing_id(world.spawn_named(text(p, n), Transform::default())) + 1
}

extern "C" fn host_despawn(c: *mut c_void, id: u64) {
    let c = ctx(c);
    if let Some(e) = alive(c, id) {
        // SAFETY: see ctx.
        unsafe { &mut *c.world }.despawn(e);
    }
}

extern "C" fn host_value(c: *mut c_void, p: *const u8, n: usize) -> f64 {
    let c = ctx(c);
    // SAFETY: see ctx.
    let world = unsafe { &*c.world };
    world.resource::<crate::canvas::CanvasValues>().and_then(|v| v.0.get(text(p, n)).copied()).unwrap_or(0.0) as f64
}

extern "C" fn host_set_value(c: *mut c_void, p: *const u8, n: usize, v: f64) {
    let c = ctx(c);
    // SAFETY: see ctx.
    let world = unsafe { &mut *c.world };
    if world.resource::<crate::canvas::CanvasValues>().is_none() {
        world.insert_resource(crate::canvas::CanvasValues::default());
    }
    if let Some(values) = world.resource_mut::<crate::canvas::CanvasValues>() {
        values.0.insert(text(p, n).to_string(), v as f32);
    }
}

extern "C" fn host_log(c: *mut c_void, p: *const u8, n: usize) {
    let c = ctx(c);
    if c.said.len() < 200 {
        c.said.push(text(p, n).to_string());
    }
}

type Call = unsafe extern "C" fn(*const Host) -> bool;

/// A built part, loaded.
struct Loaded {
    start: Call,
    tick: Call,
    stop: Call,
    /// Kept loaded for as long as the editor runs (a Rust library is never safely unloaded), so the calls stay good.
    _lib: std::mem::ManuallyDrop<libloading::Library>,
}

/// How a part is doing, as the Live parts window and Claude see it.
#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    /// Being built (its code changed, or it's new).
    Building,
    /// Built and loaded; it runs while playing.
    Ready,
    /// Its code didn't build: `errors` says why (the build before it, if any, still runs).
    DidNotBuild,
    /// It panicked or its library couldn't load: said in the console; it runs again once its code is saved.
    Stopped(String),
}

impl Status {
    pub fn words(&self) -> String {
        match self {
            Status::Building => "building".into(),
            Status::Ready => "ready".into(),
            Status::DidNotBuild => "didn't build".into(),
            Status::Stopped(why) => format!("stopped: {why}"),
        }
    }
}

pub struct Part {
    pub name: String,
    pub status: Status,
    /// The last build's errors (file:line: what's wrong), empty when it built.
    pub errors: Vec<String>,
    /// When its code was last built (or seen building).
    seen: Option<SystemTime>,
    loaded: Option<Loaded>,
    started: bool,
}

impl Part {
    pub fn running(&self) -> bool {
        self.loaded.is_some() && !matches!(self.status, Status::Stopped(_))
    }
}

/// The project's live parts (a world resource the editor puts in; Game::tick runs them).
pub struct LiveParts {
    /// `<project>/parts`.
    pub folder: PathBuf,
    pub parts: Vec<Part>,
    registry: Registry,
    done_tx: mpsc::Sender<(String, Result<PathBuf, Vec<String>>)>,
    done_rx: mpsc::Receiver<(String, Result<PathBuf, Vec<String>>)>,
    /// What parts said and how builds went, for the console (taken each frame).
    pub said: Vec<String>,
    playing: bool,
    time: f64,
    since_look: f32,
    copies: u64,
}

impl LiveParts {
    /// The project's parts (none yet is fine): each one already built since its code changed is loaded, the
    /// others are built.
    pub fn new(project: &Path) -> LiveParts {
        let (done_tx, done_rx) = mpsc::channel();
        let folder = project.join("parts");
        let _ = std::fs::remove_dir_all(folder.join("target").join("live"));
        let mut lp = LiveParts { folder, parts: Vec::new(), registry: crate::levels::registry(), done_tx, done_rx, said: Vec::new(), playing: false, time: 0.0, since_look: 0.0, copies: 0 };
        lp.look();
        lp
    }

    /// A part's folder.
    pub fn dir(&self, name: &str) -> PathBuf {
        self.folder.join(name)
    }

    /// A part's code file (what's opened and edited).
    pub fn code_file(&self, name: &str) -> PathBuf {
        self.dir(name).join("src").join("lib.rs")
    }

    /// Writes a part's code (a new part gets its folder and API), and builds it: it takes over on a coming frame.
    /// Names are lowercase words with dashes ("door", "lift-buttons").
    pub fn write(&mut self, name: &str, code: &str) -> Result<(), String> {
        check_name(name)?;
        scaffold(&self.folder, name)?;
        write_atomic(&self.code_file(name), code)?;
        if !self.parts.iter().any(|p| p.name == name) {
            self.parts.push(Part { name: name.into(), status: Status::Building, errors: Vec::new(), seen: None, loaded: None, started: false });
        }
        self.build(name);
        Ok(())
    }

    /// A new part with the starter code (or its code as it is, if it's already there).
    pub fn add(&mut self, name: &str) -> Result<(), String> {
        check_name(name)?;
        if self.code_file(name).is_file() {
            return Err(format!("there's already a part called {name}"));
        }
        self.write(name, STARTER)
    }

    /// Builds a part again now (in the background).
    pub fn build(&mut self, name: &str) {
        let Some(p) = self.parts.iter_mut().find(|p| p.name == name) else { return };
        p.status = Status::Building;
        p.seen = modified(&self.folder.join(name));
        let (folder, name, tx) = (self.folder.clone(), name.to_string(), self.done_tx.clone());
        std::thread::spawn(move || {
            let r = build_part(&folder, &name);
            let _ = tx.send((name, r));
        });
    }

    /// The parts as the editor's link answers `parts`: each one's name, how it's doing, its build's errors, its
    /// code file, and what parts said since last asked.
    pub fn report(&mut self) -> Value {
        let said = std::mem::take(&mut self.said);
        json!({
            "parts": self.parts.iter().map(|p| json!({"name": p.name, "status": p.status.words(), "errors": p.errors, "running": p.running() && self.playing, "file": self.code_file(&p.name)})).collect::<Vec<_>>(),
            "said": said,
            "cargo": cargo().is_some(),
        })
    }

    /// Finds parts added or changed on disk (by the person in their code editor, or Claude) and builds them.
    fn look(&mut self) {
        let Ok(rd) = std::fs::read_dir(&self.folder) else { return };
        let mut names: Vec<String> = rd.flatten().filter(|e| e.path().join("src").join("lib.rs").is_file()).map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| check_name(n).is_ok()).collect();
        names.sort();
        for name in names {
            let code = modified(&self.folder.join(&name));
            match self.parts.iter().find(|p| p.name == name) {
                None => {
                    self.parts.push(Part { name: name.clone(), status: Status::Building, errors: Vec::new(), seen: None, loaded: None, started: false });
                    // Built already, after its code last changed: loaded as it is.
                    let lib = built_lib(&self.folder, &name);
                    if matches!((modified(&lib), code), (Some(b), Some(c)) if b >= c) {
                        self.take(&name, Ok(lib));
                        if let Some(p) = self.parts.iter_mut().find(|p| p.name == name) {
                            p.seen = code;
                        }
                    } else {
                        self.build(&name);
                    }
                }
                Some(p) if p.status != Status::Building && p.seen != code => self.build(&name),
                Some(_) => {}
            }
        }
    }

    /// One frame: finished builds take over, changed code is built, and while playing each part's tick runs (its
    /// start first). When playing stops each part's stop runs.
    pub fn frame(&mut self, world: &mut World, dt: f32, playing: bool) {
        while let Ok((name, r)) = self.done_rx.try_recv() {
            self.take_in(world, &name, r);
        }
        self.since_look += dt;
        if self.since_look >= 0.5 {
            self.since_look = 0.0;
            self.look();
        }
        if playing {
            self.time += dt as f64;
        }
        let names: Vec<String> = self.parts.iter().map(|p| p.name.clone()).collect();
        for name in names {
            let (start, stop) = {
                let p = self.parts.iter().find(|p| p.name == name).unwrap();
                (playing && !p.started && p.running(), !playing && p.started)
            };
            if stop {
                self.call(world, &name, |l| l.stop, dt);
                if let Some(p) = self.parts.iter_mut().find(|p| p.name == name) {
                    p.started = false;
                }
            }
            if start {
                if let Some(p) = self.parts.iter_mut().find(|p| p.name == name) {
                    p.started = true;
                }
                self.call(world, &name, |l| l.start, dt);
            }
            if playing && self.parts.iter().any(|p| p.name == name && p.started && p.running()) {
                self.call(world, &name, |l| l.tick, dt);
            }
        }
        if !playing {
            self.time = 0.0;
        }
        self.playing = playing;
    }

    fn take_in(&mut self, world: &mut World, name: &str, r: Result<PathBuf, Vec<String>>) {
        // The one running stops before the new one takes over (its start runs on this frame, while playing).
        if r.is_ok() && self.parts.iter().any(|p| p.name == name && p.started) {
            self.call(world, name, |l| l.stop, 0.0);
            if let Some(p) = self.parts.iter_mut().find(|p| p.name == name) {
                p.started = false;
            }
        }
        self.take(name, r);
    }

    fn take(&mut self, name: &str, r: Result<PathBuf, Vec<String>>) {
        let copy = self.folder.join("target").join("live").join(format!("{name}-{}-{}{}", std::process::id(), self.copies, std::env::consts::DLL_SUFFIX));
        self.copies += 1;
        let Some(i) = self.parts.iter().position(|p| p.name == name) else { return };
        match r {
            Err(errors) => {
                self.said.push(format!("part {name} didn't build: {}", errors.first().cloned().unwrap_or_default()));
                self.parts[i].errors = errors;
                self.parts[i].status = Status::DidNotBuild;
            }
            Ok(lib) => match load(&lib, &copy) {
                Ok(l) => {
                    self.said.push(format!("part {name} is in"));
                    self.parts[i].loaded = Some(l);
                    self.parts[i].errors.clear();
                    self.parts[i].status = Status::Ready;
                }
                Err(why) => {
                    self.said.push(format!("part {name} couldn't be loaded: {why}"));
                    self.parts[i].status = Status::Stopped(why);
                }
            },
        }
    }

    fn call(&mut self, world: &mut World, name: &str, which: fn(&Loaded) -> Call, dt: f32) {
        let Some(i) = self.parts.iter().position(|p| p.name == name) else { return };
        let Some(f) = self.parts[i].loaded.as_ref().map(which) else { return };
        let mut c = Ctx { world: world as *mut World, registry: &self.registry as *const Registry, buf: Vec::new(), said: Vec::new() };
        let host = Host {
            ctx: &mut c as *mut Ctx as *mut c_void,
            find: host_find,
            get: host_get,
            set: host_set,
            spawn: host_spawn,
            despawn: host_despawn,
            value: host_value,
            set_value: host_set_value,
            log: host_log,
            dt,
            time: self.time,
        };
        // SAFETY: the part was checked for API version 1, whose functions take this table.
        let fine = unsafe { f(&host) };
        for line in c.said.drain(..) {
            self.said.push(format!("{name}: {line}"));
        }
        if !fine {
            self.parts[i].status = Status::Stopped("it panicked (see the console); save its code to run it again".into());
            self.parts[i].started = false;
        }
    }
}

/// Runs the world's live parts for a frame, if it has any; what they said comes back for the console.
pub fn run(world: &mut World, dt: f32, playing: bool) -> Vec<String> {
    let Some(mut lp) = world.remove_resource::<LiveParts>() else { return Vec::new() };
    lp.frame(world, dt, playing);
    let said = std::mem::take(&mut lp.said);
    world.insert_resource(lp);
    said
}

/// Gives the world the project's live parts, if it hasn't them yet (or has another project's).
pub fn ensure(world: &mut World, project: &Path) {
    let folder = project.join("parts");
    if world.resource::<LiveParts>().is_some_and(|lp| lp.folder == folder) {
        return;
    }
    world.insert_resource(LiveParts::new(project));
}

pub fn check_name(name: &str) -> Result<(), String> {
    let fine = !name.is_empty() && name.len() <= 40 && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') && !name.starts_with('-') && name != "target";
    if fine {
        Ok(())
    } else {
        Err(format!("\"{name}\" can't be a part's name: use lowercase words with dashes, like door or lift-buttons"))
    }
}

/// A part's folder, made if it's new: its Cargo.toml (no other crates, so it builds offline and in seconds) and the
/// API as src/hearth.rs (always the engine's own, so a part follows the engine it runs in).
pub fn scaffold(folder: &Path, name: &str) -> Result<(), String> {
    let dir = folder.join(name);
    std::fs::create_dir_all(dir.join("src")).map_err(|e| format!("can't make {}: {e}", dir.display()))?;
    let toml = format!(
        "# A Hearth Engine live part: built by the editor when its code is saved.\n[package]\nname = \"hearth_part_{}\"\nversion = \"0.0.0\"\nedition = \"2021\"\npublish = false\n\n[lib]\npath = \"src/lib.rs\"\ncrate-type = [\"cdylib\"]\n\n# Its own, not part of any workspace around it.\n[workspace]\n\n[profile.release]\nopt-level = 2\nincremental = true\n",
        name.replace('-', "_")
    );
    if std::fs::read_to_string(dir.join("Cargo.toml")).ok().as_deref() != Some(toml.as_str()) {
        write_atomic(&dir.join("Cargo.toml"), &toml)?;
    }
    if std::fs::read_to_string(dir.join("src").join("hearth.rs")).ok().as_deref() != Some(API_SOURCE) {
        write_atomic(&dir.join("src").join("hearth.rs"), API_SOURCE)?;
    }
    Ok(())
}

fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text).and_then(|_| std::fs::rename(&tmp, path)).map_err(|e| format!("can't write {}: {e}", path.display()))
}

/// The newest change in a part's code (its folder's .rs files and Cargo.toml).
fn modified(path: &Path) -> Option<SystemTime> {
    if path.is_file() {
        return std::fs::metadata(path).and_then(|m| m.modified()).ok();
    }
    let mut newest: Option<SystemTime> = None;
    let mut stack = vec![path.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "rs") || p.file_name().is_some_and(|f| f == "Cargo.toml") {
                let t = e.metadata().and_then(|m| m.modified()).ok();
                newest = newest.max(t);
            }
        }
    }
    newest
}

/// Where a part's build puts its library.
pub fn built_lib(folder: &Path, name: &str) -> PathBuf {
    folder.join("target").join("release").join(format!("{}hearth_part_{}{}", std::env::consts::DLL_PREFIX, name.replace('-', "_"), std::env::consts::DLL_SUFFIX))
}

/// Rust's cargo here: HEARTH_CARGO, the cargo running these tests, the one on the PATH, or rustup's.
pub fn cargo() -> Option<PathBuf> {
    for var in ["HEARTH_CARGO", "CARGO"] {
        if let Some(v) = std::env::var_os(var).filter(|v| !v.is_empty()) {
            let p = PathBuf::from(v);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    let on_path = std::env::var_os("PATH").and_then(|path| std::env::split_paths(&path).map(|d| d.join("cargo")).find(|p| p.is_file()));
    on_path.or_else(|| {
        let home = std::env::var_os("HOME").map(PathBuf::from)?;
        let p = home.join(".cargo").join("bin").join("cargo");
        p.is_file().then_some(p)
    })
}

/// Builds one part (only it: seconds), giving its library or the build's errors in plain lines.
pub fn build_part(folder: &Path, name: &str) -> Result<PathBuf, Vec<String>> {
    let Some(cargo) = cargo() else {
        return Err(vec!["Rust isn't installed on this PC, so parts can't be built: Live parts › Get Rust installs it (rustup, about 300 MB)".into()]);
    };
    if let Err(e) = scaffold(folder, name) {
        return Err(vec![e]);
    }
    let out = std::process::Command::new(cargo)
        .args(["build", "--release", "--quiet", "--message-format", "short", "--manifest-path"])
        .arg(folder.join(name).join("Cargo.toml"))
        .env("CARGO_TARGET_DIR", folder.join("target"))
        .env_remove("RUSTFLAGS")
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .env_remove("CARGO_BUILD_RUSTFLAGS")
        .output()
        .map_err(|e| vec![format!("cargo couldn't start: {e}")])?;
    if out.status.success() {
        return Ok(built_lib(folder, name));
    }
    let base = format!("{}/", folder.join(name).display());
    let lines: Vec<String> = String::from_utf8_lossy(&out.stderr).lines().filter(|l| l.contains("error")).map(|l| l.replace(&base, "")).filter(|l| !l.starts_with("error: could not compile")).collect();
    Err(if lines.is_empty() { vec!["it didn't build (cargo said nothing more)".into()] } else { lines })
}

/// Loads a built part from a copy of its library (so the next build can't be the same file the system already has
/// open), checking it was made for this API.
fn load(lib: &Path, copy: &Path) -> Result<Loaded, String> {
    if let Some(d) = copy.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    std::fs::copy(lib, copy).map_err(|e| format!("its library isn't there ({e})"))?;
    // SAFETY: a part's library runs no code when it's opened (it's a Rust cdylib with no constructors of its own).
    let l = unsafe { libloading::Library::new(copy) }.map_err(|e| e.to_string())?;
    // SAFETY: the symbols are the part! macro's, with these types.
    unsafe {
        let api: libloading::Symbol<unsafe extern "C" fn() -> u32> = l.get(b"hearth_part_api\0").map_err(|_| "it isn't a part (no part! line)".to_string())?;
        let v = api();
        if v != API {
            return Err(format!("it was made for part API {v}, and this engine has {API}"));
        }
        let start = *l.get::<Call>(b"hearth_part_start\0").map_err(|e| e.to_string())?;
        let tick = *l.get::<Call>(b"hearth_part_tick\0").map_err(|e| e.to_string())?;
        let stop = *l.get::<Call>(b"hearth_part_stop\0").map_err(|e| e.to_string())?;
        Ok(Loaded { start, tick, stop, _lib: std::mem::ManuallyDrop::new(l) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn part_names_are_lowercase_words_with_dashes() {
        assert!(check_name("door").is_ok());
        assert!(check_name("lift-buttons2").is_ok());
        for bad in ["", "Door", "door part", "../x", "-x", "target", "a_b"] {
            assert!(check_name(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_thing_s_number_holds_its_generation() {
        let e = Entity { index: 7, generation: 3 };
        assert_eq!(thing_of(thing_id(e)), e);
    }

    #[test]
    fn setting_a_component_changes_only_the_fields_named() {
        let reg = crate::levels::registry();
        let mut w = World::new();
        let e = w.spawn_named("Door", Transform::default());
        assert!(set_component(&mut w, &reg, e, "Transform", r#"{"translation":[1,2,3]}"#));
        let t = w.get::<Transform>(e).unwrap();
        assert_eq!(t.translation, glam::Vec3::new(1.0, 2.0, 3.0));
        assert_eq!(t.scale, Transform::default().scale, "the rest is as it was");
        assert!(!set_component(&mut w, &reg, e, "Transform", "not json"));
        assert!(!set_component(&mut w, &reg, e, "NoSuchThing", "{}"));
    }

    #[test]
    fn the_part_api_handed_out_matches_the_engine_s_table() {
        // The part's Host and the engine's are the same table, field for field.
        let fields = ["ctx", "find", "get", "set", "spawn", "despawn", "value", "set_value", "log", "dt", "time"];
        let part_side = API_SOURCE.split("pub struct Host {").nth(1).unwrap().split('}').next().unwrap();
        let mine = include_str!("parts.rs");
        let engine_side = mine.split("struct Host {").nth(1).unwrap().split('}').next().unwrap();
        let order = |s: &str| -> Vec<String> { s.lines().filter_map(|l| l.trim().trim_start_matches("pub ").split(':').next().map(str::trim).map(String::from)).filter(|n| fields.contains(&n.as_str())).collect() };
        assert_eq!(order(part_side), fields);
        assert_eq!(order(engine_side), fields);
        assert!(STARTER.contains("part!(start, tick, stop)"));
    }
}
