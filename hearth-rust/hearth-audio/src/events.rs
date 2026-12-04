//! Sound events and banks (the Audio Controls Editor's triggers and soundbanks): a game plays "footstep on wood",
//! not a file. An event picks one of its sounds at random (no two the same in a row), at a loudness and pitch
//! between its limits, through its bus. A bank is a file listing sound files and events, loaded at once.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// Something that happens with a sound.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SoundEvent {
    pub name: String,
    /// Names in the sound library: one is picked each time.
    pub sounds: Vec<String>,
    /// Decibels, between.
    pub volume: [f32; 2],
    /// How fast it plays (1 = as recorded; 0.9 to 1.1 makes each step sound a little different), between.
    pub pitch: [f32; 2],
    pub bus: String,
    /// Heard out to this many metres.
    pub range: f32,
}

impl Default for SoundEvent {
    fn default() -> SoundEvent {
        SoundEvent { name: String::new(), sounds: Vec::new(), volume: [0.0, 0.0], pitch: [1.0, 1.0], bus: crate::mixer::EFFECTS.into(), range: 30.0 }
    }
}

/// A bank: sound files (by the names events use) and events. Files are from the bank's folder.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SoundBank {
    pub sounds: BTreeMap<String, String>,
    pub events: Vec<SoundEvent>,
}

impl SoundBank {
    pub fn read(path: &Path) -> Result<SoundBank, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("can't read the sound bank {}: {e}", path.display()))?;
        serde_json::from_str(&text).map_err(|e| format!("the sound bank {} is broken: {e}", path.display()))
    }
}

/// Events a game asked for this frame (a world resource): the window plays them (`Audio::play_queued`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SoundQueue(pub Vec<(String, glam::Vec3)>);

/// Asks for an event to be played at a place (from game code, which has the world but not the sound device).
pub fn play_later(w: &mut hearth_world::World, event: &str, at: glam::Vec3) {
    if w.resource::<SoundQueue>().is_none() {
        w.insert_resource(SoundQueue::default());
    }
    if let Some(q) = w.resource_mut::<SoundQueue>() {
        q.0.push((event.to_string(), at));
    }
}

/// Picks which of an event's sounds, and how loud and how fast, from a running number (so tests can repeat it).
pub fn choose(event: &SoundEvent, roll: &mut u64, last: Option<usize>) -> Option<(usize, f32, f32)> {
    if event.sounds.is_empty() {
        return None;
    }
    let mut next = || {
        *roll ^= *roll << 13;
        *roll ^= *roll >> 7;
        *roll ^= *roll << 17;
        (*roll >> 11) as f32 / (1u64 << 53) as f32
    };
    let n = event.sounds.len();
    let mut pick = ((next() * n as f32) as usize).min(n - 1);
    // Never the same one twice in a row (when there's another).
    if n > 1 && Some(pick) == last {
        pick = (pick + 1 + ((next() * (n - 1) as f32) as usize).min(n - 2)) % n;
    }
    let between = |[a, b]: [f32; 2], r: f32| a + (b - a) * r;
    Some((pick, between(event.volume, next()), between(event.pitch, next()).clamp(0.1, 4.0)))
}
