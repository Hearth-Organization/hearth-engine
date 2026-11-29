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
}

impl Default for EditorSettings {
    fn default() -> Self {
        EditorSettings { fly_speed: 6.0, fast_speed: 20.0, look_speed: 0.2, ui_scale: 1.0, vsync: true, open_last_level: true, recent: Vec::new(), welcomed: false }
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
