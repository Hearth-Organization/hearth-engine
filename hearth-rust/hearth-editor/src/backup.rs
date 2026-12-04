//! Backups of the open level while it has changes that aren't saved (every two minutes), so a crash loses at most
//! two minutes: the crash screen says when it was backed up and opens the backup. Kept apart from the level (never
//! over it) in `$XDG_STATE_HOME/hearth-engine/backups` (`HEARTH_BACKUP_DIR` wins); saving the level drops it.

use std::path::{Path, PathBuf};

/// How often a level with changes is backed up.
pub const EVERY_SECS: u64 = 120;

pub fn dir() -> PathBuf {
    if let Some(p) = std::env::var_os("HEARTH_BACKUP_DIR") {
        return PathBuf::from(p);
    }
    let state = std::env::var_os("XDG_STATE_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state"))).unwrap_or_else(|| PathBuf::from("."));
    state.join("hearth-engine").join("backups")
}

/// The newest backup: which level it is of, and when it was made (seconds since 1970).
#[derive(Clone, Debug, PartialEq)]
pub struct Backup {
    pub level: PathBuf,
    pub file: PathBuf,
    pub made: u64,
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Writes the level's backup (the level as it is now, in `level`'s words) and what it's of.
pub fn write(dir: &Path, level: &Path, contents: &[u8]) -> Result<Backup, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("couldn't make {} ({e})", dir.display()))?;
    let file = dir.join("level-backup.json");
    hearth_save::write_atomic(&file, contents)?;
    let made = now();
    let about = serde_json::json!({ "level": level.to_string_lossy(), "made": made });
    hearth_save::write_atomic(&dir.join("backup.json"), about.to_string().as_bytes())?;
    Ok(Backup { level: level.to_path_buf(), file, made })
}

/// The newest backup, when there is one.
pub fn latest(dir: &Path) -> Option<Backup> {
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("backup.json")).ok()?).ok()?;
    let file = dir.join("level-backup.json");
    if !file.is_file() {
        return None;
    }
    Some(Backup { level: PathBuf::from(v["level"].as_str()?), file, made: v["made"].as_u64()? })
}

/// The level was saved (or the backup opened and dealt with): the backup isn't needed.
pub fn drop_for(dir: &Path, level: &Path) {
    if latest(dir).is_some_and(|b| b.level == level) {
        let _ = std::fs::remove_file(dir.join("backup.json"));
        let _ = std::fs::remove_file(dir.join("level-backup.json"));
    }
}

/// "2 minutes", "1 minute", "less than a minute", "3 hours".
pub fn how_long(secs: u64) -> String {
    match secs {
        0..=59 => "less than a minute".into(),
        60..=119 => "1 minute".into(),
        120..=3599 => format!("{} minutes", secs / 60),
        3600..=7199 => "1 hour".into(),
        _ => format!("{} hours", secs / 3600),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_backup_is_kept_apart_and_dropped_when_saved() {
        let d = std::env::temp_dir().join(format!("hearth-backups-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(latest(&d), None);
        let level = Path::new("/home/dragon/noclip/Levels/level0.json");
        let b = write(&d, level, br#"{"format": 1, "entities": []}"#).unwrap();
        assert_eq!(latest(&d), Some(b.clone()));
        assert_eq!(std::fs::read(&b.file).unwrap(), br#"{"format": 1, "entities": []}"#);
        drop_for(&d, Path::new("/somewhere/else.json"));
        assert!(latest(&d).is_some(), "another level's save leaves it");
        drop_for(&d, level);
        assert_eq!(latest(&d), None);
        assert_eq!((how_long(30), how_long(130), how_long(7300)), ("less than a minute".into(), "2 minutes".into(), "2 hours".into()));
        let _ = std::fs::remove_dir_all(&d);
    }
}
