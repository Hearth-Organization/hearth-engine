//! Sandboxes: try changes to a level without touching it. Starting a sandbox remembers the level as it is (each
//! thing gets a sandbox tag, so it's known again after undo and redo); everything done after is only in the
//! sandbox (saving writes the sandbox's own file next to the level, never the level). The Sandbox tab lists every
//! change (added, removed, changed and which parts), and the ticked ones are merged into the level; the rest stay in
//! the sandbox to keep trying or throw away. A level can have several sandboxes, kept for later.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

/// The component name sandbox tags are saved under.
pub const TAG: &str = "SandboxTag";

/// A thing's sandbox tag: who it is, whatever the editor numbers it after undo.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SandboxTag(pub u64);

/// Which thing a change is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Key {
    /// There when the sandbox started.
    Tag(u64),
    /// Made in the sandbox (its number in the sandbox's level).
    New(u64),
}

/// What changed.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Added,
    Removed,
    /// Which parts (components) changed, were added or went, and whether it moved to another parent.
    Changed(Vec<String>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub key: Key,
    /// Its name (or what it is), for the list.
    pub name: String,
    pub kind: Kind,
}

impl Change {
    /// In plain words: "Added Crate", "Changed Door (Transform, Lamp)".
    pub fn words(&self) -> String {
        match &self.kind {
            Kind::Added => format!("Added {}", self.name),
            Kind::Removed => format!("Removed {}", self.name),
            Kind::Changed(parts) => format!("Changed {} ({})", self.name, parts.join(", ")),
        }
    }
}

#[derive(Clone, Debug)]
struct Item {
    key: Key,
    parent: Option<Key>,
    components: Map<String, Value>,
}

/// A level's things by key (their parents by key too).
fn items(level: &Value) -> Vec<Item> {
    let list = level["entities"].as_array().cloned().unwrap_or_default();
    let key_of = |e: &Value| -> Key {
        match e["components"][TAG].as_u64().or_else(|| e["components"][TAG].as_array().and_then(|a| a.first()).and_then(Value::as_u64)) {
            Some(t) => Key::Tag(t),
            None => Key::New(e["id"].as_u64().unwrap_or(0)),
        }
    };
    let by_id: HashMap<u64, Key> = list.iter().filter_map(|e| e["id"].as_u64().map(|id| (id, key_of(e)))).collect();
    list.iter()
        .map(|e| {
            let mut components = e["components"].as_object().cloned().unwrap_or_default();
            components.remove(TAG);
            Item { key: key_of(e), parent: e["parent"].as_u64().and_then(|p| by_id.get(&p).copied()), components }
        })
        .collect()
}

fn name_of(c: &Map<String, Value>) -> String {
    c.get("Name").and_then(|n| n.as_str().map(str::to_string).or_else(|| n.as_array().and_then(|a| a.first()).and_then(Value::as_str).map(str::to_string))).unwrap_or_else(|| {
        let mut parts: Vec<&String> = c.keys().filter(|k| *k != "Transform").collect();
        parts.sort();
        parts.first().map(|p| format!("a {p}")).unwrap_or_else(|| "a thing".into())
    })
}

/// Every change from `base` (the level when the sandbox started) to `now`, in the level's order.
pub fn changes(base: &Value, now: &Value) -> Vec<Change> {
    let before: BTreeMap<Key, Item> = items(base).into_iter().map(|i| (i.key, i)).collect();
    let after = items(now);
    let mut out = Vec::new();
    for b in before.values() {
        if !after.iter().any(|a| a.key == b.key) {
            out.push(Change { key: b.key, name: name_of(&b.components), kind: Kind::Removed });
        }
    }
    for a in &after {
        match before.get(&a.key) {
            None => out.push(Change { key: a.key, name: name_of(&a.components), kind: Kind::Added }),
            Some(b) => {
                let mut parts: Vec<String> = a.components.iter().filter(|(k, v)| b.components.get(*k) != Some(*v)).map(|(k, _)| k.clone()).collect();
                parts.extend(b.components.keys().filter(|k| !a.components.contains_key(*k)).cloned());
                if a.parent != b.parent {
                    parts.push("its parent".into());
                }
                parts.sort();
                parts.dedup();
                if !parts.is_empty() {
                    out.push(Change { key: a.key, name: name_of(&a.components), kind: Kind::Changed(parts) });
                }
            }
        }
    }
    out
}

/// The level with only the `chosen` changes made (tags kept: it's the sandbox's new starting point), and the tags
/// the things made in the sandbox got (their number in `now`, their tag), to put on them in the editor.
pub fn merge(base: &Value, now: &Value, chosen: &[Key]) -> (Value, Vec<(u64, u64)>) {
    let before = items(base);
    let after: HashMap<Key, Item> = items(now).into_iter().map(|i| (i.key, i)).collect();
    let mut result: Vec<Item> = Vec::new();
    for b in &before {
        let take = chosen.contains(&b.key);
        match after.get(&b.key) {
            // Removed in the sandbox: gone only when chosen.
            None if take => {}
            Some(a) if take => result.push(a.clone()),
            _ => result.push(b.clone()),
        }
    }
    for a in items(now) {
        if matches!(a.key, Key::New(_)) && chosen.contains(&a.key) {
            result.push(a);
        }
    }
    // A thing whose parent isn't in the result is kept without one.
    let present: Vec<Key> = result.iter().map(|i| i.key).collect();
    let mut tag_next = present
        .iter()
        .filter_map(|k| match k {
            Key::Tag(t) => Some(*t),
            Key::New(_) => None,
        })
        .max()
        .unwrap_or(0)
        + 1;
    // New things become tagged ones (the sandbox carries on from here).
    let mut new_tags: HashMap<Key, u64> = HashMap::new();
    for i in &result {
        if let Key::New(_) = i.key {
            new_tags.insert(i.key, tag_next);
            tag_next += 1;
        }
    }
    let tag_of = |k: &Key| match k {
        Key::Tag(t) => *t,
        Key::New(_) => new_tags[k],
    };
    let index: HashMap<Key, usize> = result.iter().enumerate().map(|(n, i)| (i.key, n)).collect();
    let entities: Vec<Value> = result
        .iter()
        .enumerate()
        .map(|(n, i)| {
            let mut c = i.components.clone();
            c.insert(TAG.into(), json!(tag_of(&i.key)));
            let mut e = json!({ "id": n, "components": c });
            if let Some(p) = i.parent.and_then(|p| index.get(&p)) {
                e["parent"] = json!(p);
            }
            e
        })
        .collect();
    let mut out = base.clone();
    out["entities"] = Value::Array(entities);
    let given = new_tags
        .iter()
        .filter_map(|(k, t)| match k {
            Key::New(id) => Some((*id, *t)),
            Key::Tag(_) => None,
        })
        .collect();
    (out, given)
}

/// The level without sandbox tags (what's written to the level's own file).
pub fn strip(level: &Value) -> Value {
    let mut out = level.clone();
    if let Some(list) = out["entities"].as_array_mut() {
        for e in list {
            if let Some(c) = e["components"].as_object_mut() {
                c.remove(TAG);
            }
        }
    }
    out
}

/// Where a level's sandboxes are kept: `<level folder>/.sandboxes/<level name>/`.
pub fn folder_for(level: &Path) -> PathBuf {
    let stem = level.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "level".into());
    level.parent().unwrap_or(Path::new(".")).join(".sandboxes").join(stem)
}

/// A sandbox's file name from its name ("Try a darker hall" → `try-a-darker-hall.json`).
pub fn file_for(level: &Path, name: &str) -> PathBuf {
    let stem: String = name.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
    let stem = stem.trim_matches('-');
    folder_for(level).join(format!("{}.json", if stem.is_empty() { "sandbox" } else { stem }))
}

/// A sandbox: its name, the level it's over, the level when it started (or was last merged).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sandbox {
    pub name: String,
    pub level: PathBuf,
    pub base: Value,
    /// Changes ticked to merge.
    #[serde(skip)]
    pub ticked: Vec<Key>,
}

/// A saved sandbox: its base and where it had got to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedSandbox {
    pub name: String,
    pub base: Value,
    pub now: Value,
}

impl SavedSandbox {
    pub fn save(&self, level: &Path) -> Result<PathBuf, String> {
        let path = file_for(level, &self.name);
        let v = serde_json::to_value(self).map_err(|e| e.to_string())?;
        hearth_save::save_whole(&path, &v, false)?;
        Ok(path)
    }

    pub fn load(path: &Path) -> Result<SavedSandbox, String> {
        match hearth_save::load(path) {
            hearth_save::Loaded::Good(v) | hearth_save::Loaded::FromBackup(v) => serde_json::from_value(v).map_err(|e| format!("{}: {e}", path.display())),
            hearth_save::Loaded::Missing => Err(format!("there's no sandbox at {}", path.display())),
            hearth_save::Loaded::Broken(why) => Err(why),
        }
    }
}

/// The sandboxes kept for a level (their files).
pub fn list(level: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(folder_for(level)).map(|r| r.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect()).unwrap_or_default();
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A thing in a test level: id, sandbox tag, name, x, parent.
    type Thing<'a> = (u64, Option<u64>, &'a str, f64, Option<u64>);

    fn level(things: &[Thing]) -> Value {
        let entities: Vec<Value> = things
            .iter()
            .map(|(id, tag, name, x, parent)| {
                let mut c = json!({ "Name": name, "Transform": { "translation": [x, 0.0, 0.0] } });
                if let Some(t) = tag {
                    c[TAG] = json!(t);
                }
                let mut e = json!({ "id": id, "components": c });
                if let Some(p) = parent {
                    e["parent"] = json!(p);
                }
                e
            })
            .collect();
        json!({ "format": 1, "entities": entities })
    }

    #[test]
    fn changes_are_found_by_tag_whatever_the_numbers() {
        let base = level(&[(0, Some(1), "Floor", 0.0, None), (1, Some(2), "Crate", 1.0, None), (2, Some(3), "Lamp", 2.0, Some(1))]);
        // After an undo the numbers changed; the crate moved, the floor went, a door came, the lamp lost its parent.
        let now = level(&[(5, Some(2), "Crate", 4.0, None), (6, Some(3), "Lamp", 2.0, None), (7, None, "Door", 9.0, None)]);
        let c = changes(&base, &now);
        let words: Vec<String> = c.iter().map(|x| x.words()).collect();
        assert_eq!(words, ["Removed Floor", "Changed Crate (Transform)", "Changed Lamp (its parent)", "Added Door"]);
        assert!(changes(&base, &base).is_empty());
    }

    #[test]
    fn only_the_ticked_changes_are_merged_and_the_rest_stay_to_try() {
        let base = level(&[(0, Some(1), "Floor", 0.0, None), (1, Some(2), "Crate", 1.0, None), (2, Some(3), "Lamp", 2.0, Some(1))]);
        let now = level(&[(5, Some(2), "Crate", 4.0, None), (6, Some(3), "Lamp", 2.5, Some(5)), (7, None, "Door", 9.0, Some(5))]);
        // Keep the crate's move and the door; leave the floor's removal and the lamp's move in the sandbox.
        let (merged, given) = merge(&base, &now, &[Key::Tag(2), Key::New(7)]);
        assert_eq!(given, vec![(7, 4)]);
        let names: Vec<&str> = merged["entities"].as_array().unwrap().iter().map(|e| e["components"]["Name"].as_str().unwrap()).collect();
        assert_eq!(names, ["Floor", "Crate", "Lamp", "Door"]);
        assert_eq!(merged["entities"][1]["components"]["Transform"]["translation"][0], 4.0);
        assert_eq!(merged["entities"][2]["components"]["Transform"]["translation"][0], 2.0, "the lamp's move wasn't ticked");
        assert_eq!(merged["entities"][3]["parent"], 1, "the door is on the crate");
        assert_eq!(merged["entities"][3]["components"][TAG], 4, "a new thing gets a tag of its own");
        // The editor puts the door's new tag on it.
        let mut now = now;
        now["entities"][2]["components"][TAG] = json!(4);
        let left: Vec<String> = changes(&merged, &now).iter().map(|x| x.words()).collect();
        assert_eq!(left, ["Removed Floor", "Changed Lamp (Transform)"], "what wasn't merged is still to try");
        let clean = strip(&merged);
        assert!(clean["entities"].as_array().unwrap().iter().all(|e| e["components"].get(TAG).is_none()), "the level's file has no tags");
    }

    #[test]
    fn sandboxes_are_kept_next_to_the_level() {
        let dir = std::env::temp_dir().join(format!("hearth-sandbox-{}", std::process::id()));
        let level_file = dir.join("Levels").join("hall.hlevel");
        assert_eq!(file_for(&level_file, "Try a darker hall!"), dir.join("Levels/.sandboxes/hall/try-a-darker-hall.json"));
        let s = SavedSandbox { name: "Darker".into(), base: json!({ "format": 1, "entities": [] }), now: json!({ "format": 1, "entities": [] }) };
        let path = s.save(&level_file).unwrap();
        assert_eq!(list(&level_file), vec![path.clone()]);
        assert_eq!(SavedSandbox::load(&path).unwrap(), s);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
