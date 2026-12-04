//! Mixing (the Audio Controls Editor's buses and the mixer): every sound goes through a bus (effects, music, voice,
//! ambience, or one the game names), each bus has its own loudness and can be muted, and ducking lowers some buses
//! while another is busy (music dips while someone talks). Music plays on the music bus and fades from one song to
//! the next. Both are world resources, saved in levels (`hearth-game::levels`).

use serde::{Deserialize, Serialize};

/// As quiet as a bus gets (decibels): silent.
pub const SILENT: f32 = -80.0;

/// A bus: a group of sounds turned up and down together.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bus {
    pub name: String,
    /// Decibels (0 = as mixed, -6 = half as loud).
    pub volume: f32,
    pub muted: bool,
}

impl Default for Bus {
    fn default() -> Bus {
        Bus { name: String::new(), volume: 0.0, muted: false }
    }
}

/// While any sound on `when` plays, `lower` is turned down by `by` decibels (and back up after), over `fade`
/// seconds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Duck {
    pub when: String,
    pub lower: String,
    pub by: f32,
    pub fade: f32,
}

impl Default for Duck {
    fn default() -> Duck {
        Duck { when: "voice".into(), lower: "music".into(), by: 9.0, fade: 0.3 }
    }
}

/// The mixer (a world resource).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mixer {
    /// Everything (decibels).
    pub master: f32,
    pub buses: Vec<Bus>,
    pub ducks: Vec<Duck>,
}

/// Where a sound goes when it doesn't say.
pub const EFFECTS: &str = "effects";
pub const MUSIC: &str = "music";

impl Default for Mixer {
    fn default() -> Mixer {
        Mixer {
            master: 0.0,
            buses: ["effects", "music", "voice", "ambience"].iter().map(|n| Bus { name: n.to_string(), ..Bus::default() }).collect(),
            ducks: vec![Duck::default(), Duck { lower: "ambience".into(), by: 4.0, ..Duck::default() }],
        }
    }
}

impl Mixer {
    /// How loud a bus is now (decibels), given which buses have something playing. A bus the mixer doesn't list
    /// plays at the master level.
    pub fn level(&self, bus: &str, busy: &dyn Fn(&str) -> bool) -> f32 {
        let b = self.buses.iter().find(|b| b.name == bus);
        if b.is_some_and(|b| b.muted) {
            return SILENT;
        }
        let duck = self.ducks.iter().filter(|d| d.lower == bus && d.when != bus && busy(&d.when)).map(|d| d.by.abs()).fold(0.0, f32::max);
        (self.master + b.map(|b| b.volume).unwrap_or(0.0) - duck).clamp(SILENT, 24.0)
    }

    /// How long a bus takes to change (seconds): its slowest duck's fade, or a moment.
    pub fn fade(&self, bus: &str) -> f32 {
        self.ducks.iter().filter(|d| d.lower == bus).map(|d| d.fade.max(0.0)).fold(0.12, f32::max)
    }

    /// The bus called this, made if it isn't there.
    pub fn bus_mut(&mut self, name: &str) -> &mut Bus {
        if let Some(i) = self.buses.iter().position(|b| b.name == name) {
            return &mut self.buses[i];
        }
        self.buses.push(Bus { name: name.to_string(), ..Bus::default() });
        self.buses.last_mut().expect("just pushed")
    }
}

/// The music playing (a world resource): set `song` to change it (fades across), empty for none.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Music {
    /// A name in the sound library.
    pub song: String,
    /// Decibels.
    pub volume: f32,
    /// Seconds one song fades out and the next in.
    pub fade: f32,
    pub looping: bool,
}

impl Default for Music {
    fn default() -> Music {
        Music { song: String::new(), volume: 0.0, fade: 2.0, looping: true }
    }
}
