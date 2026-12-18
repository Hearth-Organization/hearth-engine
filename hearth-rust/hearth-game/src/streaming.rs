//! Streaming (O3DE's AZ::IO Streamer and the Streamer gem, level streaming): parts of a world kept in their own
//! level files, read in the background and added when the camera comes near, taken away when it goes far, nearest
//! first. For endless places (the Backrooms' levels) and big outdoor ones.
//!
//! Put a `StreamedLevel` on an entity where the part goes: its file is read on another thread when the camera is
//! within `load_within` metres, its entities are added (moved by the anchor's place), and their models load on the
//! window's next frame (`Pending`, which the window resolves). Beyond `unload_beyond` they're taken away again.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};

use glam::Vec3;
use hearth_world::{Entity, Parent, Transform, World};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A part of the world kept in its own level file. Saved in levels.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StreamedLevel {
    /// The level file (relative to `Streaming::folder`).
    pub file: String,
    pub load_within: f32,
    /// Further than `load_within`, so walking along the edge doesn't load and unload it every step.
    pub unload_beyond: f32,
    /// Higher loads first when several are waiting.
    pub priority: i32,
}

impl Default for StreamedLevel {
    fn default() -> StreamedLevel {
        StreamedLevel { file: String::new(), load_within: 60.0, unload_beyond: 80.0, priority: 0 }
    }
}

/// On the entities a streamed part added: which anchor they came with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StreamedFrom(pub Entity);

enum State {
    Reading(Receiver<Result<Value, String>>),
    In(Vec<Entity>),
    /// Couldn't be read: not tried again until the file changes name or the camera leaves and comes back.
    Failed,
}

/// The streaming state (a world resource).
pub struct Streaming {
    /// Where streamed level files are.
    pub folder: PathBuf,
    /// How many files are read at once.
    pub at_once: usize,
    /// The components a streamed level can hold (the level registry by default).
    pub registry: hearth_world::scene::Registry,
    parts: HashMap<Entity, State>,
    /// Model files of parts that came in, read (and put on the graphics card) in the background before the window
    /// is asked to place them, so it never waits for a file.
    waiting: Vec<PathBuf>,
    /// What went wrong (a missing file), newest last.
    pub notes: Vec<String>,
}

impl Default for Streaming {
    fn default() -> Streaming {
        Streaming { folder: PathBuf::from("."), at_once: 2, registry: crate::levels::registry(), parts: HashMap::new(), waiting: Vec::new(), notes: Vec::new() }
    }
}

impl Streaming {
    /// The entities a part added (empty while it's out or still reading).
    pub fn entities(&self, anchor: Entity) -> &[Entity] {
        match self.parts.get(&anchor) {
            Some(State::In(list)) => list,
            _ => &[],
        }
    }

    /// Model files of parts that came in still being read in the background.
    pub fn waiting_models(&self) -> usize {
        self.waiting.len()
    }

    /// The part is being read now.
    pub fn reading(&self, anchor: Entity) -> bool {
        matches!(self.parts.get(&anchor), Some(State::Reading(_)))
    }
}

/// Models to load on the window's next frame (in this folder), after a part came in.
#[derive(Clone, Debug, Default)]
pub struct Pending(pub Option<PathBuf>);

fn read(path: PathBuf) -> Receiver<Result<Value, String>> {
    let (tx, rx) = channel();
    let _ = std::thread::Builder::new().name("streaming".into()).spawn(move || {
        let v = match hearth_save::load(&path) {
            hearth_save::Loaded::Good(v) | hearth_save::Loaded::FromBackup(v) => Ok(v),
            hearth_save::Loaded::Missing => Err(format!("there's no level at {}", path.display())),
            hearth_save::Loaded::Broken(why) => Err(why),
        };
        let _ = tx.send(v);
    });
    rx
}

fn take_out(w: &mut World, list: &[Entity]) {
    for &e in list {
        if w.is_alive(e) {
            w.despawn(e);
        }
    }
}

/// The `streaming` system (each frame): starts reads for near parts (nearest and most important first), adds
/// what has been read, and takes far parts away.
pub fn system(w: &mut World) {
    let Some(mut s) = w.remove_resource::<Streaming>() else { return };
    let viewer = crate::cameras::showing(w).map(|e| crate::view::world_matrix(w, e).w_axis.truncate());
    let anchors: Vec<(Entity, StreamedLevel, Vec3)> = w.query::<StreamedLevel>().map(|(e, l)| (e, l.clone(), crate::view::world_matrix(w, e).w_axis.truncate())).collect();
    // Parts whose anchor went: their entities go too.
    let gone: Vec<Entity> = s.parts.keys().copied().filter(|a| !anchors.iter().any(|(e, _, _)| e == a)).collect();
    for a in gone {
        if let Some(State::In(list)) = s.parts.remove(&a) {
            take_out(w, &list);
        }
    }
    let Some(viewer) = viewer else {
        w.insert_resource(s);
        return;
    };
    // Far: out.
    for (a, l, at) in &anchors {
        if viewer.distance(*at) > l.unload_beyond.max(l.load_within) {
            // Reading or failed: forgotten, so coming back near tries again.
            if let Some(State::In(list)) = s.parts.remove(a) {
                take_out(w, &list);
            }
        }
    }
    // Read: what's done comes in.
    let mut arrived = false;
    let was_waiting = !s.waiting.is_empty();
    let mut models: Vec<PathBuf> = Vec::new();
    let reading: Vec<Entity> = s.parts.iter().filter(|(_, st)| matches!(st, State::Reading(_))).map(|(e, _)| *e).collect();
    for a in reading {
        let Some(State::Reading(rx)) = s.parts.get(&a) else { continue };
        let Ok(result) = rx.try_recv() else { continue };
        let offset = anchors.iter().find(|(e, _, _)| *e == a).map(|(_, _, at)| *at).unwrap_or(Vec3::ZERO);
        let state = match result.and_then(|level| s.registry.load(w, &level)) {
            Ok((ids, notes)) => {
                s.notes.extend(notes);
                let list: Vec<Entity> = ids.into_values().collect();
                for &e in &list {
                    w.insert(e, StreamedFrom(a));
                    if let Some(r) = w.get::<crate::ModelRef>(e) {
                        let p = std::path::Path::new(&r.file);
                        models.push(if p.is_absolute() { p.to_path_buf() } else { s.folder.join(p) });
                    }
                    // The part's top things are placed from the anchor.
                    if !w.has::<Parent>(e) {
                        if let Some(t) = w.get_mut::<Transform>(e) {
                            t.translation += offset;
                        }
                    }
                }
                arrived = true;
                State::In(list)
            }
            Err(e) => {
                s.notes.push(e);
                State::Failed
            }
        };
        s.parts.insert(a, state);
    }
    // Near: start reading, nearest and most important first, a few at a time.
    let mut wanted: Vec<(Entity, &StreamedLevel, f32)> = anchors.iter().filter(|(a, l, at)| !s.parts.contains_key(a) && viewer.distance(*at) <= l.load_within).map(|(a, l, at)| (*a, l, viewer.distance(*at))).collect();
    wanted.sort_by(|x, y| y.1.priority.cmp(&x.1.priority).then(x.2.total_cmp(&y.2)));
    let busy = s.parts.values().filter(|st| matches!(st, State::Reading(_))).count();
    for (a, l, _) in wanted.into_iter().take(s.at_once.saturating_sub(busy)) {
        let path = s.folder.join(&l.file);
        s.parts.insert(a, State::Reading(read(path)));
    }
    // The models of what came in are read on other threads first (and put on the graphics card there when the
    // window gave the cache an uploader); the window places them once all are ready.
    match w.resource_mut::<crate::ModelCache>() {
        Some(cache) => {
            for p in &models {
                cache.preload(p);
            }
            s.waiting.extend(models);
            s.waiting.retain(|p| !cache.ready(p));
        }
        None => s.waiting.clear(),
    }
    if (arrived || was_waiting) && s.waiting.is_empty() {
        let folder = s.folder.clone();
        w.insert_resource(Pending(Some(folder)));
    }
    w.update_transforms();
    w.insert_resource(s);
}
