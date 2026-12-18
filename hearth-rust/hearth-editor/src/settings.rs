//! The editor's own settings (HearthSettingsPane), kept the owner's way: they change only when the person changes
//! them, they're written atomically with a backup (`hearth-save`), only the keys that changed are written (so
//! settings from a newer editor are kept), and nothing is ever saved over a file that couldn't be read.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct EditorSettings {
    /// Flying speed in the view (metres a second), and with Shift held.
    pub fly_speed: f32,
    pub fast_speed: f32,
    /// How fast the view turns when right-dragging.
    pub look_speed: f32,
    /// Size of the editor's text and controls.
    pub ui_scale: f32,
    /// Wait for the screen (no tearing, less power).
    pub vsync: bool,
    /// Open the last level when the editor starts.
    pub open_last_level: bool,
    /// Levels opened or saved, newest first.
    pub recent: Vec<String>,
    /// The welcome has been shown and closed.
    pub welcomed: bool,
    /// Performance: "battery", "balanced" or "full" (the preset picked last; each sets the ones below).
    pub power: String,
    /// The most frames a second the editor draws (0: no cap).
    pub fps_cap: u32,
    /// The view drawn at this much of its size (50, 75 or 100 percent): lower is smoother on built-in graphics.
    pub render_scale: u32,
    /// The view stops drawing while the editor isn't the window in front.
    pub pause_unfocused: bool,
    /// Files built at once by the Asset Processor (0: automatic).
    pub build_jobs: u32,
    /// Automatic build jobs follow the free memory (about one per 900 MB), so builds slow down instead of freezing.
    pub never_freeze: bool,
    /// The Asset Processor pauses while a game runs (Play, full screen or standalone), so playing stays smooth.
    pub pause_processing_while_playing: bool,
    /// The view (the approved Viewport): the handles' size, the ground grid, the lights' icons.
    pub gizmo_size: f32,
    pub show_grid: bool,
    pub show_light_icons: bool,
    /// Moving snaps to this many metres and turning to this many degrees while snap is on (Ctrl flips it while
    /// dragging); the handles follow the thing's own sides when local.
    pub snap: bool,
    pub snap_move: f32,
    pub snap_turn: f32,
    pub local_axes: bool,
    /// Graphics in the view (the whole editor, every level): ray tracing where the card has it, the sharper
    /// shadow near the camera, particles, and the air (god rays and fog). Off only makes the view lighter; the
    /// level and the game keep their own.
    pub view_ray_tracing: bool,
    pub view_sharp_shadows: bool,
    pub view_particles: bool,
    pub view_air: bool,
    /// Detail models (Nanite-style) picked by the graphics card; off: by the processor (for weak cards).
    pub view_detail_on_gpu: bool,
    /// Sound while a level plays in the editor, and how loud (decibels, 0 = as mixed).
    pub play_sound: bool,
    pub sound_volume: f32,
    /// Keys changed from the usual ones: a command's name to its keys ("Ctrl+Shift+L"; empty: none).
    pub keys: std::collections::BTreeMap<String, String>,
}

impl EditorSettings {
    /// What a preset sets: (fps cap, render scale, build jobs).
    pub fn preset(power: &str) -> (u32, u32, u32) {
        match power {
            "battery" => (30, 50, 2),
            "full" => (0, 100, 0),
            _ => (0, 100, 0),
        }
    }

    /// Picks a preset and sets what it sets.
    pub fn use_preset(&mut self, power: &str) {
        let (cap, scale, jobs) = EditorSettings::preset(power);
        self.power = power.to_string();
        self.fps_cap = cap;
        self.render_scale = scale;
        self.build_jobs = jobs;
        self.never_freeze = power != "full";
    }

    /// How many files the Asset Processor builds at once: the setting, or automatically by cores and (when
    /// `never_freeze`) free memory.
    pub fn jobs(&self, cores: usize, free_mb: Option<u64>) -> usize {
        if self.build_jobs > 0 {
            return self.build_jobs as usize;
        }
        let by_cores = cores.saturating_sub(1).max(1);
        match (self.never_freeze, free_mb) {
            (true, Some(free)) => by_cores.min((free / 900).max(1) as usize),
            _ => by_cores,
        }
    }
}

impl Default for EditorSettings {
    fn default() -> Self {
        EditorSettings { fly_speed: 6.0, fast_speed: 20.0, look_speed: 0.2, ui_scale: 1.0, vsync: true, open_last_level: true, recent: Vec::new(), welcomed: false, power: "balanced".into(), fps_cap: 0, render_scale: 100, pause_unfocused: true, build_jobs: 0, never_freeze: true, pause_processing_while_playing: true, gizmo_size: 1.0, show_grid: true, show_light_icons: true, snap: true, snap_move: 0.5, snap_turn: 15.0, local_axes: false, view_ray_tracing: true, view_sharp_shadows: true, view_particles: true, view_air: true, view_detail_on_gpu: true, play_sound: true, sound_volume: 0.0, keys: Default::default() }
    }
}

pub const MAX_RECENT: usize = 10;

/// The settings with where they live and anything that went wrong reading them.
#[derive(Clone, Debug)]
pub struct Settings {
    pub values: EditorSettings,
    /// What's in the file now (what changes are measured against).
    saved: EditorSettings,
    pub path: PathBuf,
    /// Why the file couldn't be used. While it's set, nothing is written (the file is kept as it is).
    pub problem: Option<String>,
    /// Shown once: the file was broken and its backup was used.
    pub note: Option<String>,
}

/// `HEARTH_EDITOR_SETTINGS`, else `$XDG_CONFIG_HOME/hearth-engine/editor-settings.json`, else `~/.config/...`.
pub fn default_path() -> PathBuf {
    if let Some(p) = std::env::var_os("HEARTH_EDITOR_SETTINGS") {
        return PathBuf::from(p);
    }
    let base = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config"))).unwrap_or_else(|| PathBuf::from("."));
    base.join("hearth-engine").join("editor-settings.json")
}

impl Settings {
    pub fn load(path: &Path) -> Settings {
        let (values, problem, note) = match hearth_save::load(path) {
            hearth_save::Loaded::Missing => (EditorSettings::default(), None, None),
            hearth_save::Loaded::Good(v) => match serde_json::from_value::<EditorSettings>(v) {
                Ok(s) => (s, None, None),
                Err(e) => (EditorSettings::default(), Some(format!("{} couldn't be read ({e}); it's kept as it is and nothing will be saved over it", path.display())), None),
            },
            hearth_save::Loaded::FromBackup(v) => match serde_json::from_value::<EditorSettings>(v) {
                Ok(s) => (s, None, Some(format!("{} was broken, so its backup was used", path.display()))),
                Err(e) => (EditorSettings::default(), Some(format!("{} and its backup couldn't be read ({e}); nothing will be saved over them", path.display())), None),
            },
            hearth_save::Loaded::Broken(why) => (EditorSettings::default(), Some(format!("{why}; nothing will be saved over it")), None),
        };
        Settings { saved: values.clone(), values, path: path.to_path_buf(), problem, note }
    }

    /// Defaults that are never written anywhere (for tests and tools).
    pub fn in_memory() -> Settings {
        Settings { values: EditorSettings::default(), saved: EditorSettings::default(), path: PathBuf::new(), problem: Some("not saved anywhere".into()), note: None }
    }

    /// Whether there are changes that aren't in the file yet.
    pub fn changed(&self) -> bool {
        self.values != self.saved
    }

    /// Writes only the settings that changed. Nothing when nothing changed, or when the file couldn't be read.
    pub fn save(&mut self) -> Result<(), String> {
        if !self.changed() {
            return Ok(());
        }
        if let Some(p) = &self.problem {
            return Err(format!("settings not saved: {p}"));
        }
        let (now, before) = (serde_json::to_value(&self.values).map_err(|e| e.to_string())?, serde_json::to_value(&self.saved).map_err(|e| e.to_string())?);
        let mut changes = serde_json::Map::new();
        if let (Value::Object(n), Value::Object(b)) = (&now, &before) {
            for (k, v) in n {
                if b.get(k) != Some(v) {
                    changes.insert(k.clone(), v.clone());
                }
            }
        }
        hearth_save::save_changes(&self.path, &Value::Object(changes))?;
        self.saved = self.values.clone();
        Ok(())
    }

    /// Puts a level at the top of the recent list.
    pub fn remember_level(&mut self, path: &Path) {
        let p = path.to_string_lossy().into_owned();
        self.values.recent.retain(|r| *r != p);
        self.values.recent.insert(0, p);
        self.values.recent.truncate(MAX_RECENT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hearth-settings-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn presets_set_what_they_say_and_build_jobs_follow_memory() {
        let mut s = EditorSettings::default();
        s.use_preset("battery");
        assert_eq!((s.fps_cap, s.render_scale, s.build_jobs, s.never_freeze), (30, 50, 2, true));
        assert_eq!(s.jobs(16, Some(64_000)), 2, "set by hand");
        s.use_preset("balanced");
        assert_eq!(s.jobs(8, Some(2_700)), 3, "about one per 900 MB free");
        assert_eq!(s.jobs(8, None), 7);
        s.use_preset("full");
        assert_eq!(s.jobs(8, Some(1_000)), 7, "full power: by cores only");
        // An older settings file still reads, with these at their starting values.
        let old: EditorSettings = serde_json::from_str(r#"{"fly_speed": 3.0}"#).unwrap();
        assert_eq!((old.power.as_str(), old.render_scale, old.pause_unfocused, old.pause_processing_while_playing), ("balanced", 100, true, true));
    }

    #[test]
    fn nothing_is_written_until_something_is_changed() {
        let d = dir("first");
        let p = d.join("editor-settings.json");
        let mut s = Settings::load(&p);
        assert_eq!(s.values, EditorSettings::default());
        s.save().unwrap();
        assert!(!p.exists(), "defaults are never written by themselves");
        s.values.fly_speed = 9.0;
        s.save().unwrap();
        let v: Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
        assert_eq!(v, serde_json::json!({ "fly_speed": 9.0 }), "only what changed is written");
        assert_eq!(Settings::load(&p).values.fly_speed, 9.0);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn settings_from_a_newer_editor_are_kept() {
        let d = dir("newer");
        let p = d.join("editor-settings.json");
        std::fs::write(&p, r#"{ "ui_scale": 1.25, "grid_snap": 0.5 }"#).unwrap();
        let mut s = Settings::load(&p);
        assert_eq!(s.values.ui_scale, 1.25);
        s.values.vsync = false;
        s.save().unwrap();
        let v: Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
        assert_eq!(v["grid_snap"], 0.5);
        assert_eq!(v["ui_scale"], 1.25);
        assert_eq!(v["vsync"], false);
        assert!(p.with_extension("json.bak").exists(), "the one before is kept as a backup");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_broken_file_is_never_saved_over() {
        let d = dir("broken");
        let p = d.join("editor-settings.json");
        std::fs::write(&p, "{ not json").unwrap();
        let mut s = Settings::load(&p);
        assert!(s.problem.is_some());
        s.values.fly_speed = 3.0;
        assert!(s.save().is_err());
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "{ not json");
        // A wrong type is the same: kept, not replaced.
        std::fs::write(&p, r#"{ "fly_speed": "fast" }"#).unwrap();
        let mut s = Settings::load(&p);
        assert!(s.problem.is_some());
        s.values.vsync = false;
        assert!(s.save().is_err());
        assert_eq!(std::fs::read_to_string(&p).unwrap(), r#"{ "fly_speed": "fast" }"#);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn the_backup_is_used_when_the_file_breaks() {
        let d = dir("backup");
        let p = d.join("editor-settings.json");
        let mut s = Settings::load(&p);
        s.values.fly_speed = 8.0;
        s.save().unwrap();
        s.values.fly_speed = 10.0;
        s.save().unwrap();
        std::fs::write(&p, "").unwrap();
        let s = Settings::load(&p);
        assert_eq!(s.values.fly_speed, 8.0);
        assert!(s.note.is_some() && s.problem.is_none());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn recent_levels_are_newest_first_without_repeats() {
        let mut s = Settings::in_memory();
        for k in 0..12 {
            s.remember_level(Path::new(&format!("/levels/{k}.json")));
        }
        s.remember_level(Path::new("/levels/5.json"));
        assert_eq!(s.values.recent.len(), MAX_RECENT);
        assert_eq!(s.values.recent[0], "/levels/5.json");
        assert_eq!(s.values.recent.iter().filter(|r| *r == "/levels/5.json").count(), 1);
    }
}
