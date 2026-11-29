//! The serialize tools (SerializeContextTools): what a level can hold, and checking, showing and re-saving level
//! and prefab files without the game running. `hearth-serialize types | check FOLDER | dump FILE | resave FILE`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use hearth_world::World;
use serde_json::Value;

use crate::levels;

/// What a check found in one file.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Report {
    pub path: PathBuf,
    pub things: usize,
    /// How many of each component.
    pub components: BTreeMap<String, usize>,
    /// Left out when loading (components this game doesn't have).
    pub notes: Vec<String>,
    /// Why it can't be loaded (None: it loads).
    pub error: Option<String>,
}

impl Report {
    pub fn ok(&self) -> bool {
        self.error.is_none()
    }

    pub fn line(&self) -> String {
        match &self.error {
            Some(e) => format!("BROKEN  {}: {e}", self.path.display()),
            None if self.notes.is_empty() => format!("ok      {} ({} things)", self.path.display(), self.things),
            None => format!("ok      {} ({} things; {} left out: {})", self.path.display(), self.things, self.notes.len(), self.notes.join("; ")),
        }
    }
}

/// Loads a level or prefab file into an empty world and says what's in it and what's wrong.
pub fn check_file(path: &Path) -> Report {
    let mut r = Report { path: path.to_path_buf(), ..Report::default() };
    let level = match hearth_save::load(path) {
        hearth_save::Loaded::Good(v) => v,
        hearth_save::Loaded::FromBackup(v) => {
            r.notes.push("the file was broken; its backup was read".into());
            v
        }
        hearth_save::Loaded::Missing => {
            r.error = Some("there's no file there".into());
            return r;
        }
        hearth_save::Loaded::Broken(why) => {
            r.error = Some(why);
            return r;
        }
    };
    if let Some(env) = level.get("environment").filter(|v| !v.is_null()) {
        if let Err(e) = serde_json::from_value::<crate::Environment>(env.clone()) {
            r.error = Some(format!("its sky and light settings are broken: {e}"));
            return r;
        }
    }
    let mut world = World::new();
    match levels::registry().load(&mut world, &level) {
        Ok((ids, notes)) => {
            r.things = ids.len();
            r.notes.extend(notes);
        }
        Err(e) => {
            r.error = Some(e);
            return r;
        }
    }
    for it in level["entities"].as_array().into_iter().flatten() {
        for name in it["components"].as_object().into_iter().flatten().map(|(k, _)| k) {
            *r.components.entry(name.clone()).or_default() += 1;
        }
    }
    r
}

/// Every level and prefab file under a folder (a few folders deep), checked.
pub fn check_folder(folder: &Path) -> Vec<Report> {
    let mut files = Vec::new();
    collect(folder, 0, &mut files);
    files.sort();
    files.iter().map(|f| check_file(f)).collect()
}

fn collect(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > 5 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || name == "target" {
            continue;
        }
        if p.is_dir() {
            collect(&p, depth + 1, out);
        } else if name.ends_with(".json") && is_level(&p) {
            out.push(p);
        }
    }
}

/// Whether a JSON file is a Hearth level or prefab (and not some other JSON).
fn is_level(p: &Path) -> bool {
    std::fs::read(p).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).is_some_and(|v| v["format"].as_u64().is_some() && v.get("entities").is_some())
}

/// A file's things and their components, one per line, for reading.
pub fn dump(path: &Path) -> Result<String, String> {
    let level = match hearth_save::load(path) {
        hearth_save::Loaded::Good(v) | hearth_save::Loaded::FromBackup(v) => v,
        hearth_save::Loaded::Missing => return Err(format!("there's no file at {}", path.display())),
        hearth_save::Loaded::Broken(why) => return Err(why),
    };
    let mut out = String::new();
    for it in level["entities"].as_array().ok_or("it has no entity list")? {
        let name = it["components"]["Name"].as_str().unwrap_or("(no name)");
        let parent = it["parent"].as_u64().map(|p| format!(" in {p}")).unwrap_or_default();
        out.push_str(&format!("{} {name}{parent}\n", it["id"]));
        for (k, v) in it["components"].as_object().into_iter().flatten().filter(|(k, _)| *k != "Name") {
            out.push_str(&format!("    {k}: {v}\n"));
        }
    }
    Ok(out)
}

/// Loads a file and saves it again in today's format (atomic, the one before kept as a backup). Refuses a file that
/// doesn't load cleanly, so nothing is ever lost by re-saving.
pub fn resave(path: &Path) -> Result<String, String> {
    let r = check_file(path);
    if let Some(e) = r.error {
        return Err(format!("not re-saved: {e}. Nothing was changed"));
    }
    if !r.notes.is_empty() {
        return Err(format!("not re-saved: these would be lost: {}. Nothing was changed", r.notes.join("; ")));
    }
    let Ok(level) = (match hearth_save::load(path) {
        hearth_save::Loaded::Good(v) | hearth_save::Loaded::FromBackup(v) => Ok(v),
        _ => Err(()),
    }) else {
        return Err("it couldn't be read again".into());
    };
    let mut world = World::new();
    let registry = levels::registry();
    registry.load(&mut world, &level)?;
    let mut again = registry.save(&world);
    if let Some(env) = level.get("environment") {
        again["environment"] = env.clone();
    }
    let text = serde_json::to_string_pretty(&again).map_err(|e| e.to_string())?;
    hearth_save::write_atomic(path, text.as_bytes())?;
    Ok(format!("re-saved {} ({} things)", path.display(), r.things))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_are_checked_shown_and_resaved_safely() {
        let d = std::env::temp_dir().join(format!("hearth-serialize-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("sub")).unwrap();
        let mut w = crate::Game::new("t").world;
        let e = w.spawn_named("Box", hearth_world::Transform::default());
        w.insert(e, crate::Primitive::new(crate::BasicShape::Cube));
        let lamp = w.spawn_named("Lamp", hearth_world::Transform::default());
        w.set_parent(lamp, Some(e)).unwrap();
        levels::save_file(&w, &levels::registry(), &d.join("good.json")).unwrap();
        std::fs::write(d.join("sub/odd.json"), r#"{"format": 1, "entities": [{"id": 1, "components": {"Name": "Old", "Wobble": 3}}]}"#).unwrap();
        std::fs::write(d.join("sub/broken.json"), r#"{"format": 1, "entities": [{"id": 1, "components": {"Transform": "nope"}}]}"#).unwrap();
        std::fs::write(d.join("settings.json"), r#"{"volume": 3}"#).unwrap();
        let reports = check_folder(&d);
        assert_eq!(reports.len(), 3, "{reports:?}");
        let good = reports.iter().find(|r| r.path.ends_with("good.json")).unwrap();
        assert!(good.ok() && good.notes.is_empty() && good.things == 2);
        assert_eq!(good.components.get("Primitive"), Some(&1));
        let odd = reports.iter().find(|r| r.path.ends_with("odd.json")).unwrap();
        assert!(odd.ok() && odd.notes.len() == 1, "{odd:?}");
        assert!(!reports.iter().find(|r| r.path.ends_with("broken.json")).unwrap().ok());
        let text = dump(&d.join("good.json")).unwrap();
        assert!(text.contains("Box") && text.contains("Primitive") && text.contains("Lamp in"), "{text}");
        assert!(resave(&d.join("good.json")).is_ok());
        assert!(d.join("good.json.bak").exists());
        let before = std::fs::read_to_string(d.join("sub/odd.json")).unwrap();
        assert!(resave(&d.join("sub/odd.json")).is_err(), "Wobble would be lost");
        assert_eq!(std::fs::read_to_string(d.join("sub/odd.json")).unwrap(), before);
        assert!(levels::registry().names().contains(&"Lamp"));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
