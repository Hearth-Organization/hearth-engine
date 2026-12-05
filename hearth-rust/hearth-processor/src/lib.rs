//! The Asset Processor (O3DE's AssetProcessor): finds a project's files, builds each one for the game into the cache
//! (`Cache/linux`), and remembers what it built so only changed files are built again. Watching keeps it going.
//!
//! - Pictures (PNG, JPEG) become compressed textures with all their mipmaps (`.dds`: BC1, BC3 with alpha, BC5 for
//!   normal maps), made by `hearth-texture`.
//! - Models (glTF, GLB) are read and checked (`hearth-import`); a model that would break the game fails with why,
//!   otherwise it's copied with its check beside it (`.check.json`).
//! - Everything else the game reads (levels, prefabs, scripts, sounds, materials, fonts) is copied.
//!
//! What it built is in `Cache/linux/assets.json` (written atomically, with a backup). A broken record only means
//! everything is built again: the cache can always be made again from the project.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

pub mod dds;

/// Raised whenever a builder makes something different, so everything is built again.
pub const BUILDERS: u32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Texture,
    Model,
    Copy,
    /// Built by the project's own Python builder (`builders/<extension>.py`).
    Python,
}

impl Kind {
    /// What builds this file, or None when the game doesn't use it.
    pub fn of(rel: &str) -> Option<Kind> {
        let lower = rel.to_lowercase();
        let ext = lower.rsplit('.').next().unwrap_or("");
        Some(match ext {
            "png" | "jpg" | "jpeg" | "hdr" => Kind::Texture,
            "glb" | "gltf" | "fbx" | "obj" => Kind::Model,
            "json" | "level" | "hs" | "hscript" | "lua" | "detail" | "ogg" | "wav" | "mp3" | "flac" | "ttf" | "otf" | "dds" | "ktx2" | "bin" | "txt" => Kind::Copy,
            _ => return None,
        })
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::Texture => "texture",
            Kind::Model => "model",
            Kind::Copy => "copy",
            Kind::Python => "python",
        }
    }

    /// What builds this file in a project: its own Python builder when it has one for the file's extension
    /// (`builders/<extension>.py`, the project's PythonAssetBuilder), else the engine's own.
    pub fn of_in(source: &Path, rel: &str) -> Option<Kind> {
        if !rel.starts_with("builders/") && python_builder(source, rel).is_some() {
            return Some(Kind::Python);
        }
        Kind::of(rel)
    }
}

/// The project's Python builder for a file, if it has one.
pub fn python_builder(source: &Path, rel: &str) -> Option<PathBuf> {
    let ext = rel.rsplit_once('.')?.1.to_lowercase();
    if ext.is_empty() || ext.contains('/') {
        return None;
    }
    let script = source.join("builders").join(format!("{ext}.py"));
    script.is_file().then_some(script)
}

/// How long a Python builder may take on one file.
pub const PYTHON_SECONDS: u64 = 120;

/// Runs a project's Python builder on one file: `python3 builders/<ext>.py <file> <folder>` (in the project), and
/// what it writes in the folder are the products (next to the file in the cache). Lines it prints starting "note:"
/// are notes, "problem:" mean the file failed its checks (asset validation); a builder that fails says why.
pub fn build_python(source: &Path, cache: &Path, rel: &str) -> Result<Vec<(String, Vec<u8>)>, String> {
    let script = python_builder(source, rel).ok_or("its Python builder is gone")?;
    let out = cache.join(".python").join(format!("{:016x}", fingerprint(rel.as_bytes())));
    let _ = std::fs::remove_dir_all(&out);
    std::fs::create_dir_all(&out).map_err(|e| format!("can't make {}: {e}", out.display()))?;
    let mut child = std::process::Command::new("python3")
        .arg(&script)
        .arg(source.join(rel))
        .arg(&out)
        .current_dir(source)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("can't run Python ({e}); is python3 installed?"))?;
    let started = std::time::Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if started.elapsed().as_secs() >= PYTHON_SECONDS => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("{} took more than {PYTHON_SECONDS} seconds and was stopped", script.display()));
            }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(20)),
            Err(e) => return Err(e.to_string()),
        }
    };
    let read = |r: Option<std::process::ChildStdout>| r.map(|mut o| { let mut s = String::new(); let _ = std::io::Read::read_to_string(&mut o, &mut s); s }).unwrap_or_default();
    let said = read(child.stdout.take());
    let mut err = String::new();
    if let Some(mut e) = child.stderr.take() {
        let _ = std::io::Read::read_to_string(&mut e, &mut err);
    }
    if !status.success() {
        let last: Vec<&str> = err.lines().rev().take(3).collect::<Vec<_>>().into_iter().rev().collect();
        return Err(format!("its Python builder failed: {}", if last.is_empty() { status.to_string() } else { last.join(" / ") }));
    }
    let problems: Vec<&str> = said.lines().filter_map(|l| l.strip_prefix("problem:")).map(str::trim).collect();
    if !problems.is_empty() {
        return Err(format!("it didn't pass its checks: {}", problems.join("; ")));
    }
    let dir = rel.rsplit_once('/').map(|(d, _)| format!("{d}/")).unwrap_or_default();
    let mut products: Vec<(String, Vec<u8>)> = said.lines().filter_map(|l| l.strip_prefix("note:")).map(|n| (format!("note:{}", n.trim()), Vec::new())).collect();
    let mut stack = vec![out.clone()];
    while let Some(d) = stack.pop() {
        for entry in std::fs::read_dir(&d).map_err(|e| e.to_string())?.flatten() {
            let p = entry.path();
            if p.is_dir() {
                stack.push(p);
            } else if let Ok(name) = p.strip_prefix(&out) {
                let bytes = std::fs::read(&p).map_err(|e| e.to_string())?;
                products.push((format!("{dir}{}", name.to_string_lossy().replace('\\', "/")), bytes));
            }
        }
    }
    let _ = std::fs::remove_dir_all(&out);
    if products.iter().all(|(n, _)| n.starts_with("note:")) {
        return Err("its Python builder wrote nothing".into());
    }
    Ok(products)
}

/// One file's record: what it was when it was built, and what came of it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Record {
    pub kind: Kind,
    pub size: u64,
    pub modified: u64,
    pub hash: u64,
    pub builders: u32,
    /// In the cache, with forward slashes.
    pub products: Vec<String>,
    /// Why it couldn't be built (it's tried again when it changes).
    pub error: Option<String>,
    /// What the builder noticed (a model's warnings).
    #[serde(default)]
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Database {
    pub files: BTreeMap<String, Record>,
    /// How many times in a row each failing file has failed (gone when it builds).
    #[serde(default)]
    pub tries: BTreeMap<String, u32>,
}

/// What needs doing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub build: Vec<(String, Kind)>,
    /// Gone from the project: their products are removed.
    pub remove: Vec<String>,
    /// Unchanged since they were built.
    pub kept: usize,
}

impl Plan {
    pub fn is_empty(&self) -> bool {
        self.build.is_empty() && self.remove.is_empty()
    }
}

/// How far along a run is, for a progress bar.
#[derive(Clone, Debug, PartialEq)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
    pub file: String,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    pub built: usize,
    pub failed: Vec<(String, String)>,
    pub removed: usize,
    pub kept: usize,
}

pub struct Processor {
    pub source: PathBuf,
    pub cache: PathBuf,
    pub db: Database,
    /// Set (from any thread) to pause: files already being built finish, the rest wait for the next run.
    pub pause: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

/// FNV-1a: a quick fingerprint of a file's bytes.
pub fn fingerprint(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

fn modified(meta: &std::fs::Metadata) -> u64 {
    meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_nanos() as u64).unwrap_or(0)
}

impl Processor {
    /// The project at `source`, built into `source/Cache/linux`.
    pub fn for_project(source: &Path) -> Processor {
        Processor::open(source, &source.join("Cache").join("linux"))
    }

    pub fn open(source: &Path, cache: &Path) -> Processor {
        let db = std::fs::read(cache.join("assets.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Processor { source: source.to_path_buf(), cache: cache.to_path_buf(), db, pause: Default::default() }
    }

    /// Every file the game uses, from the project folder, with forward slashes (hidden folders, the cache and build
    /// output skipped).
    pub fn sources(&self) -> Vec<String> {
        let mut out = Vec::new();
        self.walk(&self.source.clone(), 0, &mut out);
        out.sort();
        out
    }

    fn walk(&self, dir: &Path, depth: usize, out: &mut Vec<String>) {
        if depth > 12 {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for e in entries.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            if p.is_dir() {
                if p == self.cache || (depth == 0 && matches!(name.as_str(), "Cache" | "target" | "build" | "user")) {
                    continue;
                }
                self.walk(&p, depth + 1, out);
            } else if let Ok(rel) = p.strip_prefix(&self.source) {
                let rel = rel.to_string_lossy().replace('\\', "/");
                if Kind::of_in(&self.source, &rel).is_some() {
                    out.push(rel);
                }
            }
        }
    }

    /// What changed since the last run. Size and time first; when they differ, the bytes decide (a file saved again
    /// unchanged isn't built again).
    pub fn scan(&mut self) -> Plan {
        let mut plan = Plan::default();
        let found = self.sources();
        for rel in &found {
            let Some(kind) = Kind::of_in(&self.source, rel) else { continue };
            let Ok(meta) = std::fs::metadata(self.source.join(rel)) else { continue };
            let (size, when) = (meta.len(), modified(&meta));
            match self.db.files.get_mut(rel) {
                // A Python-built file is checked by its bytes and its builder's (a changed builder builds again).
                Some(r) if kind != Kind::Python && r.builders == BUILDERS && r.kind == kind && r.size == size && r.modified == when && r.products.iter().all(|p| self.cache.join(p).exists()) => plan.kept += 1,
                Some(r) if r.builders == BUILDERS && r.kind == kind && r.size == size && r.products.iter().all(|p| self.cache.join(p).exists()) => {
                    let same = std::fs::read(self.source.join(rel)).map(|b| content_hash(&self.source, rel, kind, &b) == r.hash).unwrap_or(false);
                    if same {
                        r.modified = when;
                        plan.kept += 1;
                    } else {
                        plan.build.push((rel.clone(), kind));
                    }
                }
                _ => plan.build.push((rel.clone(), kind)),
            }
        }
        for rel in self.db.files.keys() {
            if found.binary_search(rel).is_err() {
                plan.remove.push(rel.clone());
            }
        }
        plan
    }

    /// Builds what the plan says on `threads` threads, telling `progress` after each file, then saves the record.
    pub fn run(&mut self, plan: &Plan, threads: usize, progress: &(dyn Fn(Progress) + Sync)) -> Summary {
        self.run_watched(plan, threads, &|_| {}, progress)
    }

    /// `run`, also telling `started` as each file starts building (what's being worked on now).
    pub fn run_watched(&mut self, plan: &Plan, threads: usize, started: &(dyn Fn(&str) + Sync), progress: &(dyn Fn(Progress) + Sync)) -> Summary {
        let mut summary = Summary { kept: plan.kept, ..Default::default() };
        for rel in &plan.remove {
            if let Some(r) = self.db.files.remove(rel) {
                for p in r.products {
                    let _ = std::fs::remove_file(self.cache.join(p));
                }
                summary.removed += 1;
            }
        }
        let next = AtomicUsize::new(0);
        let done = AtomicUsize::new(0);
        let results: Mutex<Vec<(String, Record)>> = Mutex::new(Vec::new());
        let total = plan.build.len();
        let (source, cache, pause) = (&self.source, &self.cache, &self.pause);
        // "Still building" for the game (hearth_save::building): from the first file to the last record saved.
        let now = hearth_save::building::now();
        let marker = Mutex::new(hearth_save::building::Building { pid: std::process::id(), started: now, touched: now, done: 0, total, files: Vec::new() });
        if total > 0 {
            let _ = hearth_save::building::write(cache, &marker.lock().unwrap());
        }
        let say = |file: &str, start: bool| {
            let mut m = marker.lock().unwrap();
            if start {
                m.files.push(file.to_string());
            } else {
                m.files.retain(|f| f != file);
                m.done += 1;
            }
            m.touched = hearth_save::building::now();
            let _ = hearth_save::building::write(cache, &m);
        };
        std::thread::scope(|s| {
            for _ in 0..threads.clamp(1, 64).min(total.max(1)) {
                s.spawn(|| loop {
                    if pause.load(Ordering::SeqCst) {
                        break;
                    }
                    let i = next.fetch_add(1, Ordering::SeqCst);
                    let Some((rel, kind)) = plan.build.get(i) else { break };
                    started(rel);
                    say(rel, true);
                    let rec = build(source, cache, rel, *kind);
                    say(rel, false);
                    let n = done.fetch_add(1, Ordering::SeqCst) + 1;
                    progress(Progress { done: n, total, file: rel.clone(), error: rec.error.clone() });
                    results.lock().unwrap().push((rel.clone(), rec));
                });
            }
        });
        for (rel, rec) in results.into_inner().unwrap() {
            match &rec.error {
                Some(e) => {
                    summary.failed.push((rel.clone(), e.clone()));
                    *self.db.tries.entry(rel.clone()).or_insert(0) += 1;
                }
                None => {
                    summary.built += 1;
                    self.db.tries.remove(&rel);
                }
            }
            if let Some(old) = self.db.files.get(&rel) {
                for p in &old.products {
                    if !rec.products.contains(p) {
                        let _ = std::fs::remove_file(cache.join(p));
                    }
                }
            }
            self.db.files.insert(rel, rec);
        }
        summary.failed.sort();
        let _ = self.save();
        hearth_save::building::clear(&self.cache);
        summary
    }

    pub fn save(&self) -> Result<(), String> {
        let bytes = serde_json::to_vec_pretty(&self.db).map_err(|e| e.to_string())?;
        let path = self.cache.join("assets.json");
        if path.exists() {
            let _ = std::fs::copy(&path, hearth_save::backup_path(&path));
        }
        hearth_save::write_atomic(&path, &bytes)
    }

    /// Scans and builds what changed. Returns None when nothing had changed.
    pub fn update(&mut self, threads: usize, progress: &(dyn Fn(Progress) + Sync)) -> Option<Summary> {
        let plan = self.scan();
        if plan.is_empty() {
            if plan.kept > 0 {
                let _ = self.save();
            }
            return None;
        }
        Some(self.run(&plan, threads, progress))
    }

    /// Forgets the files that failed, so the next run tries them again even though they haven't changed (a builder
    /// fixed, a missing file put back). Returns how many.
    pub fn retry_failed(&mut self) -> usize {
        let before = self.db.files.len();
        self.db.files.retain(|_, r| r.error.is_none());
        before - self.db.files.len()
    }

    /// Files that failed last time, with why.
    pub fn failures(&self) -> Vec<(String, String)> {
        self.db.files.iter().filter_map(|(k, r)| r.error.clone().map(|e| (k.clone(), e))).collect()
    }

    /// Where the game finds the built copy of a project file.
    pub fn product(&self, rel: &str) -> Option<PathBuf> {
        self.db.files.get(rel).filter(|r| r.error.is_none()).and_then(|r| r.products.first()).map(|p| self.cache.join(p))
    }
}

/// The project's levels and prefabs (any .json in it) that name a file, by its name from the project or its file
/// name alone: what a failed file holds up.
pub fn needed_by(source: &Path, rel: &str) -> Vec<String> {
    fn names(v: &serde_json::Value, rel: &str, base: &str) -> bool {
        match v {
            serde_json::Value::String(s) => {
                let s = s.replace('\\', "/");
                s == rel || s.ends_with(&format!("/{rel}")) || (!base.is_empty() && s == base)
            }
            serde_json::Value::Array(a) => a.iter().any(|x| names(x, rel, base)),
            serde_json::Value::Object(o) => o.values().any(|x| names(x, rel, base)),
            _ => false,
        }
    }
    let base = rel.rsplit('/').next().filter(|b| *b != rel).unwrap_or("");
    let mut out = Vec::new();
    let mut stack = vec![source.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(list) = std::fs::read_dir(&d) else { continue };
        for e in list.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if p.is_dir() {
                if !name.starts_with('.') && !matches!(name.as_str(), "Cache" | "target" | "build" | "user") {
                    stack.push(p);
                }
            } else if name.ends_with(".json") && !name.starts_with('.') {
                let Ok(text) = std::fs::read_to_string(&p) else { continue };
                if !text.contains(if base.is_empty() { rel } else { base }) {
                    continue;
                }
                if serde_json::from_str::<serde_json::Value>(&text).is_ok_and(|v| names(&v, rel, base)) {
                    out.push(p.strip_prefix(source).unwrap_or(&p).to_string_lossy().replace('\\', "/"));
                }
            }
        }
    }
    out.sort();
    out
}

/// Builds one file (on any thread).
pub fn build(source: &Path, cache: &Path, rel: &str, kind: Kind) -> Record {
    let mut rec = Record { kind, size: 0, modified: 0, hash: 0, builders: BUILDERS, products: Vec::new(), error: None, notes: Vec::new() };
    let path = source.join(rel);
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) => {
            rec.error = Some(format!("can't read it: {e}"));
            return rec;
        }
    };
    if let Ok(meta) = std::fs::metadata(&path) {
        rec.size = meta.len();
        rec.modified = modified(&meta);
    }
    rec.hash = content_hash(source, rel, kind, &bytes);
    let made = match kind {
        Kind::Texture => build_texture_with(&bytes, rel, &TextureSettings::for_file(&path)),
        Kind::Model => build_model(&path, &bytes, rel),
        Kind::Copy => Ok(vec![(rel.to_string(), bytes)]),
        Kind::Python => build_python(source, cache, rel),
    };
    match made {
        Ok(products) => {
            let mut files = Vec::new();
            for (name, data) in products {
                if let Some(note) = name.strip_prefix("note:") {
                    rec.notes.push(note.to_string());
                    continue;
                }
                files.push((name, data));
            }
            match commit(cache, &files) {
                Ok(()) => rec.products = files.into_iter().map(|(n, _)| n).collect(),
                Err(e) => rec.error = Some(e),
            }
        }
        Err(e) => rec.error = Some(e),
    }
    rec
}

/// What a file's build depends on: its bytes, and for a Python-built one its builder's too.
pub fn content_hash(source: &Path, rel: &str, kind: Kind, bytes: &[u8]) -> u64 {
    match (kind, python_builder(source, rel).and_then(|s| std::fs::read(s).ok())) {
        (Kind::Python, Some(script)) => fingerprint(&[bytes, &script[..]].concat()),
        _ => fingerprint(bytes),
    }
}

/// Puts an asset's files in the cache together (a model and its check, a texture's parts): all written beside the
/// old ones first, then each swapped in, so nothing reading the cache finds a new model with an old check. When one
/// can't be written, none are swapped in and the old ones stay.
pub fn commit(cache: &Path, files: &[(String, Vec<u8>)]) -> Result<(), String> {
    let staged = |name: &str| cache.join(format!("{name}.hearth-new"));
    for (i, (name, data)) in files.iter().enumerate() {
        if let Err(e) = hearth_save::write_atomic(&staged(name), data) {
            for (n, _) in &files[..i] {
                let _ = std::fs::remove_file(staged(n));
            }
            return Err(e);
        }
    }
    for (name, _) in files {
        std::fs::rename(staged(name), cache.join(name)).map_err(|e| format!("can't put {name} in place: {e}"))?;
    }
    Ok(())
}

/// Which kind of texture a picture is, from its name (as the engine's presets do): `_n`, `_normal`, `_nrm` are
/// normal maps; `_mask`, `_rough`, `_metal`, `_ao`, `_height` are plain numbers, not colour.
pub fn texture_kind(rel: &str) -> (bool, bool) {
    let stem = rel.rsplit('/').next().unwrap_or(rel).to_lowercase();
    let stem = stem.rsplit_once('.').map(|(s, _)| s.to_string()).unwrap_or(stem);
    let normal = ["_n", "_normal", "_nrm", "_norm"].iter().any(|s| stem.ends_with(s));
    let linear = normal || ["_mask", "_rough", "_roughness", "_metal", "_metallic", "_ao", "_height", "_orm"].iter().any(|s| stem.ends_with(s));
    (normal, !linear)
}

/// How a picture is built, kept beside it in `<file>.import.json` (the Import window writes it).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TextureSettings {
    /// Compressed the usual way (smaller, a little softer); off: the sharpest kind (BC7, twice the size of BC1).
    pub compress: bool,
    /// The largest it's kept (bigger pictures lose their top sizes); 0: as big as it is.
    pub max_size: u32,
}

impl Default for TextureSettings {
    fn default() -> TextureSettings {
        TextureSettings { compress: true, max_size: 0 }
    }
}

impl TextureSettings {
    /// A picture's settings (the defaults when there are none or they can't be read).
    pub fn for_file(picture: &Path) -> TextureSettings {
        let mut name = picture.as_os_str().to_owned();
        name.push(".import.json");
        std::fs::read(PathBuf::from(name)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
}

fn build_texture_with(bytes: &[u8], rel: &str, settings: &TextureSettings) -> Result<Vec<(String, Vec<u8>)>, String> {
    let preset = hearth_texture::Preset::for_file(rel);
    if preset == hearth_texture::Preset::Skybox {
        return build_sky(bytes, rel);
    }
    let img = image::load_from_memory(bytes).map_err(|e| format!("not a picture it can read: {e}"))?.to_rgba8();
    let (w, h) = (img.width() as usize, img.height() as usize);
    if w < 4 || h < 4 {
        return Err(format!("{w}x{h} is too small for a texture (4x4 at least)"));
    }
    let (normal, srgb) = (preset == hearth_texture::Preset::Normals, preset.srgb());
    let has_alpha = !normal && img.pixels().any(|p| p[3] < 250);
    let bc = if !settings.compress && !normal { hearth_texture::Bc::Bc7 } else { preset.bc(has_alpha) };
    let top = hearth_texture::mips::Image { width: w, height: h, pixels: img.pixels().map(|p| [p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0, p[3] as f32 / 255.0]).collect() };
    let options = hearth_texture::mips::Options { srgb, normal_map: normal, smallest: 4, ..Default::default() };
    let chain = hearth_texture::mips::chain(&top, &options);
    let mut levels = Vec::new();
    // Sizes over the largest kept are left out (the next one down is the top).
    let max = if settings.max_size >= 4 { settings.max_size as usize } else { usize::MAX };
    let chain: Vec<_> = chain.into_iter().skip_while(|m| m.width.max(m.height) > max).collect();
    let (w, h) = chain.first().map(|m| (m.width, m.height)).unwrap_or((w, h));
    for m in &chain {
        if m.width < 4 || m.height < 4 {
            break;
        }
        let rgba: Vec<u8> = m.pixels.iter().flat_map(|p| p.map(|c| (c.clamp(0.0, 1.0) * 255.0 + 0.5) as u8)).collect();
        levels.push(hearth_texture::compress(&rgba, m.width, m.height, bc, 2, [1.0, 1.0, 1.0]));
    }
    let out = format!("{}.dds", rel);
    let file = if bc == hearth_texture::Bc::Bc7 { dds::write_dx10(w as u32, h as u32, dds::dxgi(bc, srgb), false, levels.len() as u32, &levels) } else { dds::write(w as u32, h as u32, bc, &levels) };
    Ok(vec![(out, file)])
}

/// A sky or reflection panorama: a BC6H cube map with mipmaps (HDR kept), faces a quarter of its width.
fn build_sky(bytes: &[u8], rel: &str) -> Result<Vec<(String, Vec<u8>)>, String> {
    let img = image::load_from_memory(bytes).map_err(|e| format!("not a picture it can read: {e}"))?;
    let hdr = matches!(img, image::DynamicImage::ImageRgb32F(_) | image::DynamicImage::ImageRgba32F(_));
    let f = img.to_rgb32f();
    let (w, h) = (f.width() as usize, f.height() as usize);
    if w < 8 || h < 4 {
        return Err(format!("{w}x{h} is too small for a sky (a panorama, twice as wide as high)"));
    }
    // An 8-bit picture is sRGB: made linear, like the HDR ones are.
    let pano: Vec<f32> = f.into_raw().into_iter().map(|c| if hdr { c } else { hearth_texture::mips::srgb_to_linear(c) }).collect();
    let size = (w / 4).next_power_of_two().clamp(16, 1024);
    let faces = hearth_texture::cube::from_panorama(&pano, w, h, size);
    let mut mips = 0;
    let mut data = Vec::new();
    for face in faces {
        let (mut img, mut s) = (face, size);
        let mut n = 0;
        loop {
            data.push(hearth_texture::bc6h::compress(&img, s, s));
            n += 1;
            if s <= 4 {
                break;
            }
            img = hearth_texture::cube::half(&img, s);
            s /= 2;
        }
        mips = n;
    }
    Ok(vec![(format!("{rel}.dds"), dds::write_dx10(size as u32, size as u32, dds::BC6H_UF16, true, mips, &data))])
}

fn build_model(path: &Path, bytes: &[u8], rel: &str) -> Result<Vec<(String, Vec<u8>)>, String> {
    let file = hearth_assets::load(path)?;
    let mut mesh = hearth_detail::Mesh::default();
    for m in &file.meshes {
        for (part, _) in &m.parts {
            let base = mesh.vertices.len() as u32;
            mesh.vertices.extend(part.vertices.iter().map(|v| hearth_detail::mesh::Vertex { pos: v.pos, normal: v.normal, uv: v.uv }));
            mesh.indices.extend(part.indices.iter().map(|i| i + base));
        }
    }
    let report = hearth_import::check(&mesh, &hearth_import::Limits::default());
    if report.worst() == hearth_import::Level::Stop {
        let why: Vec<String> = report.findings.iter().filter(|f| f.level == hearth_import::Level::Stop).map(|f| format!("{} {}", f.what, f.fix)).collect();
        return Err(why.join(" "));
    }
    let mut check = report.to_json();
    check["materials"] = file.materials.len().into();
    check["animations"] = file.animations.len().into();
    check["file_notes"] = file.notes.clone().into();
    let mut out = vec![(rel.to_string(), bytes.to_vec()), (format!("{rel}.check.json"), serde_json::to_vec_pretty(&check).unwrap_or_default())];
    for f in report.findings.iter().filter(|f| f.level == hearth_import::Level::Warn) {
        out.push((format!("note:{}", f.what), Vec::new()));
    }
    Ok(out)
}
