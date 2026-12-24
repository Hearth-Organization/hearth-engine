//! Audio for Hearth World entities: Kira plays the sounds (3D, so they come from where things are), and Hearth's
//! own acoustics (the Steam Audio idea, written in Rust) make them fit the place:
//!
//! - **Behind walls, muffled**: physics rays from the listener to each sound count the walls in between; each
//!   wall cuts the high sounds and the loudness, so a monster behind a door sounds behind a door.
//! - **Echoes that fit the room**: rays out from the listener measure the space; a big empty hall echoes long,
//!   a small room barely, outdoors not at all.
//! - **Sound graphs** (`graph`): sounds made while they play from wired nodes, with parameters the game sets.
//! - **Mixing** (`mixer`): every sound goes through a bus with its own loudness; ducking turns music down while
//!   someone talks; music fades from song to song.

pub mod acoustics;
pub mod events;
pub mod graph;
pub mod microphone;
pub mod mixer;

pub use events::{SoundBank, SoundEvent};
pub use mixer::{Bus, Duck, Mixer, Music};

use std::collections::HashMap;
use std::sync::Arc;

use glam::{Quat, Vec3};
use hearth_physics::Physics;
use hearth_world::{Entity, GlobalTransform, World};
use kira::backend::Backend;
use kira::effect::filter::{FilterBuilder, FilterHandle};
use kira::effect::reverb::{ReverbBuilder, ReverbHandle};
use kira::listener::ListenerHandle;
use kira::sound::static_sound::{StaticSoundData, StaticSoundHandle};
use kira::sound::PlaybackState;
use kira::track::{SendTrackBuilder, SendTrackHandle, SpatialTrackBuilder, SpatialTrackHandle, TrackBuilder, TrackHandle};
use kira::{AudioManager, AudioManagerSettings, Tween};
use serde::{Deserialize, Serialize};

/// The entity that hears (the player's head or the camera).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Listener;

/// A project's sound banks, in order.
pub fn project_banks(project: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![project.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(list) = std::fs::read_dir(&d) else { continue };
        for e in list.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if p.is_dir() {
                if !name.starts_with('.') && !matches!(name.as_str(), "Cache" | "target") {
                    stack.push(p);
                }
            } else if name.ends_with(".bank.json") {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

/// A sound coming from an entity.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Emitter {
    /// A name in the sound library.
    pub sound: String,
    /// Decibels (0 = as recorded, -6 = half as loud).
    pub volume: f32,
    pub looping: bool,
    /// Heard out to this many metres.
    pub range: f32,
    /// The mixer's bus it goes through (effects, voice, ambience...).
    pub bus: String,
}

impl Default for Emitter {
    fn default() -> Emitter {
        Emitter { sound: String::new(), volume: 0.0, looping: true, range: 30.0, bus: mixer::EFFECTS.into() }
    }
}

struct Playing {
    track: SpatialTrackHandle,
    filter: FilterHandle,
    sound: StaticSoundHandle,
    walls: u32,
    bus: String,
}

struct BusTrack {
    track: TrackHandle,
    level: f32,
}

pub struct Audio<B: Backend> {
    manager: AudioManager<B>,
    listener: ListenerHandle,
    library: HashMap<String, StaticSoundData>,
    playing: HashMap<Entity, Playing>,
    room: SendTrackHandle,
    reverb: ReverbHandle,
    /// How walls muffle and echoes work (a game can change these).
    pub acoustics: acoustics::Settings,
    since_room: f32,
    buses: HashMap<String, BusTrack>,
    /// The song asked for last (tried once, even if it wasn't in the library) and its sound if it plays.
    song: String,
    music: Option<StaticSoundHandle>,
    /// Events by name, from banks or added in code.
    events: HashMap<String, SoundEvent>,
    /// Sounds played once (events), kept until they finish.
    one_shots: Vec<(SpatialTrackHandle, StaticSoundHandle, String)>,
    roll: u64,
    last_pick: HashMap<String, usize>,
    /// Each sound: how many times it was asked to play, and how many of those could be heard (its bus and volume
    /// not silenced, the listener in range). Asked but never heard is a sound that's broken somewhere.
    pub stats: std::collections::BTreeMap<String, SoundStat>,
    ear: Vec3,
}

/// How a sound did: asked to play, and heard.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SoundStat {
    pub asked: u32,
    pub heard: u32,
}

/// Quieter than this (decibels) can't be heard.
pub const SILENT_DB: f32 = -59.0;

/// Whether a sound would be heard: its bus and own volume above silence and the listener within its range.
pub fn audible(bus_db: f32, bus_muted: bool, own_db: f32, distance: f32, range: f32) -> bool {
    !bus_muted && bus_db > SILENT_DB && own_db > SILENT_DB && bus_db + own_db > SILENT_DB && distance <= range.max(1.1)
}

fn smooth() -> Tween {
    Tween { duration: std::time::Duration::from_millis(120), ..Tween::default() }
}

impl<B: Backend> Audio<B> {
    pub fn new(settings: AudioManagerSettings<B>) -> Result<Audio<B>, String> {
        let mut manager = AudioManager::<B>::new(settings).map_err(|_| "the sound device wouldn't start".to_string())?;
        let listener = manager.add_listener(Vec3::ZERO, Quat::IDENTITY).map_err(|e| format!("{e:?}"))?;
        // The room's echo: everything is sent through it, more or less depending on the space.
        let mut room_builder = SendTrackBuilder::new();
        let reverb = room_builder.add_effect(ReverbBuilder::new().mix(1.0f32).feedback(0.0).damping(0.6));
        let room = manager.add_send_track(room_builder).map_err(|e| format!("{e:?}"))?;
        Ok(Audio { manager, listener, library: HashMap::new(), playing: HashMap::new(), room, reverb, acoustics: acoustics::Settings::default(), since_room: 1.0, buses: HashMap::new(), song: String::new(), music: None, events: HashMap::new(), one_shots: Vec::new(), roll: 0x2545_F491_4F6C_DD1D, last_pick: HashMap::new(), stats: Default::default(), ear: Vec3::ZERO })
    }

    /// Adds a sound file (wav, ogg, mp3, flac) to the library under a name.
    pub fn load(&mut self, name: &str, path: &std::path::Path) -> Result<(), String> {
        let data = StaticSoundData::from_file(path).map_err(|e| format!("can't load the sound {}: {e}", path.display()))?;
        self.library.insert(name.to_string(), data);
        Ok(())
    }

    /// Adds a sound made in code (stereo frames at a sample rate).
    pub fn add_frames(&mut self, name: &str, sample_rate: u32, frames: Vec<kira::Frame>) {
        self.library.insert(name.to_string(), StaticSoundData { sample_rate, frames: Arc::from(frames), settings: Default::default(), slice: None });
    }

    pub fn has(&self, name: &str) -> bool {
        self.library.contains_key(name)
    }

    /// Adds (or replaces) an event.
    pub fn add_event(&mut self, event: SoundEvent) {
        self.events.insert(event.name.clone(), event);
    }

    pub fn event(&self, name: &str) -> Option<&SoundEvent> {
        self.events.get(name)
    }

    /// Loads a bank: its sound files into the library and its events. A file that won't load is a note; the rest
    /// still loads. Gives the notes.
    pub fn load_bank(&mut self, path: &std::path::Path) -> Result<Vec<String>, String> {
        let bank = SoundBank::read(path)?;
        let dir = path.parent().unwrap_or(std::path::Path::new("."));
        let mut notes = Vec::new();
        for (name, file) in &bank.sounds {
            if let Err(e) = self.load(name, &dir.join(file)) {
                notes.push(e);
            }
        }
        for ev in bank.events {
            if let Some(missing) = ev.sounds.iter().find(|s| !self.library.contains_key(*s)) {
                notes.push(format!("the event \"{}\" uses \"{missing}\", which isn't in the library", ev.name));
            }
            self.add_event(ev);
        }
        Ok(notes)
    }

    /// Plays an event once at a place (a footstep, a door slam, a gunshot). Gives which of its sounds it picked.
    pub fn play_event(&mut self, name: &str, at: Vec3, mixer: &Mixer) -> Result<String, String> {
        let ev = self.events.get(name).cloned().ok_or_else(|| format!("there's no sound event called \"{name}\""))?;
        let mut roll = self.roll;
        let (k, db, pitch) = events::choose(&ev, &mut roll, self.last_pick.get(name).copied()).ok_or_else(|| format!("the sound event \"{name}\" has no sounds"))?;
        self.roll = roll;
        self.last_pick.insert(name.to_string(), k);
        let sound = ev.sounds[k].clone();
        let data = self.library.get(&sound).cloned().ok_or_else(|| format!("there's no sound called \"{sound}\" in the library"))?;
        let bus_name = if ev.bus.is_empty() { mixer::EFFECTS } else { ev.bus.as_str() };
        let level = mixer.level(bus_name, &|_| false);
        let muted = mixer.buses.iter().any(|b| b.name == bus_name && b.muted);
        let heard = audible(level, muted, db, self.ear.distance(at), ev.range);
        let stat = self.stats.entry(sound.clone()).or_default();
        stat.asked += 1;
        stat.heard += heard as u32;
        let listener: kira::listener::ListenerId = (&self.listener).into();
        let builder = SpatialTrackBuilder::new().distances((1.0, ev.range.max(1.1))).volume(db).with_send(&self.room, -12.0f32);
        let mut track = self.bus(bus_name, level)?.add_spatial_sub_track(listener, at, builder).map_err(|e| format!("too many sounds at once: {e:?}"))?;
        let handle = track.play(data.playback_rate(pitch as f64)).map_err(|e| format!("the sound wouldn't play: {e:?}"))?;
        self.one_shots.push((track, handle, bus_name.to_string()));
        Ok(sound)
    }

    /// Plays a sound file once where the listener is (a cinematic's voice line or sound): `voice:<path>` through the
    /// voice bus, `file:<path>` through effects. The file is loaded the first time.
    pub fn play_file(&mut self, name: &str, mixer: &Mixer) -> Result<String, String> {
        let (bus, path) = match (name.strip_prefix("voice:"), name.strip_prefix("file:")) {
            (Some(p), _) => ("voice", p),
            (_, Some(p)) => (mixer::EFFECTS, p),
            _ => return Err(format!("\"{name}\" isn't a sound file")),
        };
        if !self.library.contains_key(path) {
            self.load(path, std::path::Path::new(path))?;
        }
        if !self.events.contains_key(name) {
            self.add_event(SoundEvent { name: name.to_string(), sounds: vec![path.to_string()], bus: bus.to_string(), range: 10_000.0, ..SoundEvent::default() });
        }
        let at = self.ear;
        self.play_event(name, at, mixer)
    }

    /// Plays a sound file once from a place (somebody speaking): `from:<metres it carries>:<pitch>:<path>`, through the voice bus.
    pub fn play_from(&mut self, name: &str, at: Vec3, mixer: &Mixer) -> Result<String, String> {
        let mut parts = name.strip_prefix("from:").unwrap_or_default().splitn(3, ':');
        let (Some(range), Some(pitch), Some(path)) = (parts.next().and_then(|r| r.parse::<f32>().ok()), parts.next().and_then(|p| p.parse::<f32>().ok()), parts.next()) else {
            return Err(format!("\"{name}\" isn't a sound from a place"));
        };
        if !self.library.contains_key(path) {
            self.load(path, std::path::Path::new(path))?;
        }
        self.add_event(SoundEvent { name: name.to_string(), sounds: vec![path.to_string()], bus: "voice".into(), range, pitch: [pitch, pitch], ..SoundEvent::default() });
        self.play_event(name, at, mixer)
    }

    /// Plays a sound graph through a bus (heard where the listener is); the handle sets its parameters and stops it
    /// (one that plays until stopped stops when the handle is dropped).
    pub fn play_graph(&mut self, graph: &graph::SoundGraph, bus: &str, mixer: &Mixer) -> Result<graph::GraphHandle, String> {
        if let Some(p) = graph.problem() {
            return Err(p);
        }
        let bus_name = if bus.is_empty() { mixer::EFFECTS } else { bus };
        let level = mixer.level(bus_name, &|_| false);
        self.bus(bus_name, level)?.play(graph::GraphSoundData(graph.clone())).map_err(|e| format!("the sound graph wouldn't play: {e:?}"))
    }

    /// Plays the events the game asked for (`events::play_later`) and empties the queue. Gives what went wrong.
    pub fn play_queued(&mut self, w: &mut World) -> Vec<String> {
        let queued = w.resource_mut::<events::SoundQueue>().map(|q| std::mem::take(&mut q.0)).unwrap_or_default();
        let mixer = w.resource::<Mixer>().cloned().unwrap_or_default();
        queued
            .into_iter()
            .filter_map(|(name, at)| if name.starts_with("from:") { self.play_from(&name, at, &mixer).err() } else if name.starts_with("voice:") || name.starts_with("file:") { self.play_file(&name, &mixer).err() } else { self.play_event(&name, at, &mixer).err() })
            .collect()
    }

    /// Events playing now.
    pub fn one_shots(&self) -> usize {
        self.one_shots.len()
    }

    /// The bus's track, made (at the mixer's level for it) the first time a sound goes through it.
    fn bus(&mut self, name: &str, level: f32) -> Result<&mut TrackHandle, String> {
        if !self.buses.contains_key(name) {
            let track = self.manager.add_sub_track(TrackBuilder::new().volume(level)).map_err(|e| format!("too many buses: {e:?}"))?;
            self.buses.insert(name.to_string(), BusTrack { track, level });
        }
        Ok(&mut self.buses.get_mut(name).expect("just made").track)
    }

    /// Brings the sound in step with the world: new emitters start, removed ones stop, everything moves with its
    /// entity, and the acoustics follow (walls between, the room's size). Needs `update_transforms` first.
    /// Everything this plays, louder or quieter (decibels, 0 = as mixed): the editor's own volume, on top of the
    /// level's mixer.
    pub fn set_volume(&mut self, db: f32) {
        self.manager.main_track().set_volume(db.clamp(mixer::SILENT, 12.0), smooth());
    }

    pub fn update(&mut self, w: &World, physics: Option<&Physics>, dt: f32) -> Vec<String> {
        let mut problems = Vec::new();
        let mixer = w.resource::<Mixer>().cloned().unwrap_or_default();
        let ear = w.query::<Listener>().next().and_then(|(e, _)| w.get::<GlobalTransform>(e).map(|g| (e, g.0)));
        let ear_pos = ear.map(|(_, m)| m.transform_point3(Vec3::ZERO)).unwrap_or(Vec3::ZERO);
        self.ear = ear_pos;
        if let Some((_, m)) = ear {
            let (_, rotation, _) = m.to_scale_rotation_translation();
            self.listener.set_position(ear_pos, smooth());
            self.listener.set_orientation(rotation, smooth());
        }
        // Gone or no longer emitting: stop.
        let gone: Vec<Entity> = self.playing.keys().copied().filter(|&e| !w.is_alive(e) || !w.has::<Emitter>(e)).collect();
        for e in gone {
            if let Some(mut p) = self.playing.remove(&e) {
                p.sound.stop(smooth());
            }
        }
        for (e, em) in w.query::<Emitter>() {
            let pos = w.get::<GlobalTransform>(e).map(|g| g.0.transform_point3(Vec3::ZERO)).unwrap_or(Vec3::ZERO);
            if !self.playing.contains_key(&e) {
                let Some(data) = self.library.get(&em.sound) else {
                    problems.push(format!("{e:?}: there's no sound called \"{}\" in the library", em.sound));
                    continue;
                };
                let data = data.clone();
                let mut builder = SpatialTrackBuilder::new().distances((1.0, em.range.max(1.1))).volume(em.volume).with_send(&self.room, -12.0f32);
                let filter = builder.add_effect(FilterBuilder::new().cutoff(20_000.0));
                let bus_name = if em.bus.is_empty() { mixer::EFFECTS } else { em.bus.as_str() };
                let listener: kira::listener::ListenerId = (&self.listener).into();
                let level = mixer.level(bus_name, &|_| false);
                let muted = mixer.buses.iter().any(|b| b.name == bus_name && b.muted);
                let stat = self.stats.entry(em.sound.clone()).or_default();
                stat.asked += 1;
                stat.heard += audible(level, muted, em.volume, ear_pos.distance(pos), em.range) as u32;
                let bus = match self.bus(bus_name, level) {
                    Ok(b) => b,
                    Err(e) => {
                        problems.push(e);
                        continue;
                    }
                };
                let mut track = match bus.add_spatial_sub_track(listener, pos, builder) {
                    Ok(t) => t,
                    Err(e) => {
                        problems.push(format!("too many sounds at once: {e:?}"));
                        continue;
                    }
                };
                let mut data = data;
                if em.looping {
                    data = data.loop_region(..);
                }
                match track.play(data) {
                    Ok(sound) => {
                        self.playing.insert(e, Playing { track, filter, sound, walls: 0, bus: bus_name.to_string() });
                    }
                    Err(err) => problems.push(format!("{e:?}: the sound wouldn't play: {err:?}")),
                }
                continue;
            }
            let p = self.playing.get_mut(&e).expect("just checked");
            p.track.set_position(pos, smooth());
            if let Some(ph) = physics {
                let walls = acoustics::walls_between(ph, ear_pos, pos, ear.map(|(e, _)| e), Some(e));
                if walls != p.walls {
                    p.walls = walls;
                    let (cutoff, db) = self.acoustics.muffle(walls);
                    p.filter.set_cutoff(cutoff as f64, smooth());
                    p.track.set_volume(em.volume + db, smooth());
                }
            }
        }
        // Music: a new song fades in as the old one fades out.
        let wanted = w.resource::<Music>().filter(|m| !m.song.is_empty()).cloned();
        if wanted.as_ref().map(|m| m.song.as_str()).unwrap_or("") != self.song {
            let fade = Tween { duration: std::time::Duration::from_secs_f32(wanted.as_ref().map(|m| m.fade).unwrap_or(1.0).max(0.0)), ..Tween::default() };
            if let Some(mut old) = self.music.take() {
                old.stop(fade);
            }
            self.song = wanted.as_ref().map(|m| m.song.clone()).unwrap_or_default();
            if let Some(m) = wanted {
                match self.library.get(&m.song).cloned() {
                    None => problems.push(format!("there's no song called \"{}\" in the library", m.song)),
                    Some(mut data) => {
                        if m.looping {
                            data = data.loop_region(..);
                        }
                        data = data.volume(m.volume).fade_in_tween(fade);
                        let level = mixer.level(mixer::MUSIC, &|_| false);
                        match self.bus(mixer::MUSIC, level).and_then(|b| b.play(data).map_err(|e| format!("the music wouldn't play: {e:?}"))) {
                            Ok(h) => self.music = Some(h),
                            Err(e) => problems.push(e),
                        }
                    }
                }
            }
        }
        // Finished one-shots go.
        self.one_shots.retain(|(_, h, _)| h.state() != PlaybackState::Stopped);
        // The mixer: each bus at its level, lowered while the buses that duck it are busy.
        let busy: std::collections::HashSet<String> = self.playing.values().filter(|p| p.sound.state() != PlaybackState::Stopped).map(|p| p.bus.clone()).chain(self.one_shots.iter().map(|(_, _, b)| b.clone())).chain(self.music.as_ref().filter(|h| h.state() != PlaybackState::Stopped).map(|_| mixer::MUSIC.to_string())).collect();
        for (name, b) in self.buses.iter_mut() {
            let level = mixer.level(name, &|bus| busy.contains(bus));
            if (level - b.level).abs() > 0.01 {
                b.level = level;
                b.track.set_volume(level, Tween { duration: std::time::Duration::from_secs_f32(mixer.fade(name)), ..Tween::default() });
            }
        }
        // The room's echo, a few times a second.
        self.since_room += dt;
        if let (Some(ph), true) = (physics, self.since_room >= 0.25) {
            self.since_room = 0.0;
            let echo = self.acoustics.room(|dir| ph.ray(ear_pos, dir, 60.0, ear.map(|(e, _)| e)).map(|h| h.1));
            self.reverb.set_feedback(echo.feedback as f64, Tween { duration: std::time::Duration::from_millis(400), ..Tween::default() });
            self.room.set_volume(echo.send_db, smooth());
        }
        problems
    }

    pub fn playing(&self) -> usize {
        self.playing.len()
    }

    /// Sounds going through a bus now (looping ones and events).
    pub fn busy(&self, bus: &str) -> usize {
        self.playing.values().filter(|p| p.bus == bus && p.sound.state() != PlaybackState::Stopped).count() + self.one_shots.iter().filter(|(_, _, b)| b == bus).count()
    }

    /// An entity's sound is playing now.
    pub fn is_playing(&self, e: Entity) -> bool {
        self.playing.get(&e).is_some_and(|p| p.sound.state() != PlaybackState::Stopped)
    }

    /// Loads every sound bank in a project (`*.bank.json`, not in Cache, target or hidden folders). Gives the notes.
    pub fn load_project_banks(&mut self, project: &std::path::Path) -> Vec<String> {
        let mut notes = Vec::new();
        for bank in project_banks(project) {
            match self.load_bank(&bank) {
                Ok(n) => notes.extend(n),
                Err(e) => notes.push(e),
            }
        }
        notes
    }

    /// A bus's loudness as last set (decibels), once a sound has gone through it.
    pub fn bus_level(&self, name: &str) -> Option<f32> {
        self.buses.get(name).map(|b| b.level)
    }

    /// The song playing.
    pub fn music(&self) -> Option<&str> {
        self.music.as_ref().map(|_| self.song.as_str())
    }

    /// Walls between the listener and an entity's sound, as last worked out.
    pub fn walls(&self, e: Entity) -> Option<u32> {
        self.playing.get(&e).map(|p| p.walls)
    }
}
