//! Prefabs: a group of things saved in its own file (a lamp post, a furnished room, a barricade) and placed as many
//! times as wanted. Each copy follows the file (change the file, every copy changes), can change parts of itself
//! (`overrides`), can hold other prefabs, and can be unpacked into ordinary things to edit freely. Copies are remade
//! the moment their file is saved (from anywhere: the editor, another program), checked a few times a second.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use hearth_world::{Children, Entity, Name, Parent, Transform, World};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::models::FromModel;

/// "Put this prefab here." Saved in levels; what's in it is made when the level loads.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Prefab {
    /// The prefab file, from the level's folder (or a full path).
    pub file: String,
    /// Changes for this copy: "Part name/Component" → the component as it should be (as saved in level files).
    #[serde(default)]
    pub overrides: BTreeMap<String, Value>,
}

/// What a copy was last made from (so it's remade when the file name or overrides change).
#[derive(Clone, Debug, PartialEq)]
pub struct BuiltPrefab(pub String, pub BTreeMap<String, Value>);

/// How many prefabs deep (a prefab can hold prefabs; this stops one that holds itself).
#[derive(Clone, Copy, Debug)]
pub struct PrefabDepth(pub u8);

const MAX_DEPTH: u8 = 8;

/// When a copy's file was last changed, as it was made from it (not saved).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PrefabFileTime(pub Option<SystemTime>);

/// Watching prefab files for changes (a world resource; `build` makes it).
#[derive(Clone, Debug)]
pub struct PrefabWatch {
    /// How often files are looked at.
    pub every: Duration,
    last: Option<Instant>,
}

impl Default for PrefabWatch {
    fn default() -> PrefabWatch {
        PrefabWatch { every: Duration::from_millis(500), last: None }
    }
}

impl PrefabWatch {
    /// Looking at files this often.
    pub fn every(every: Duration) -> PrefabWatch {
        PrefabWatch { every, last: None }
    }
}

fn file_time(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

fn path_of(folder: &Path, file: &str) -> PathBuf {
    if Path::new(file).is_absolute() {
        PathBuf::from(file)
    } else {
        folder.join(file)
    }
}

/// Copies whose file changed since they were made are made again (a few times a second at most).
fn watch(world: &mut World, folder: &Path) {
    let mut w = world.remove_resource::<PrefabWatch>().unwrap_or_default();
    if w.last.is_none_or(|t| t.elapsed() >= w.every) {
        w.last = Some(Instant::now());
        let mut times: HashMap<String, Option<SystemTime>> = HashMap::new();
        let copies: Vec<(Entity, String)> = world.query::<Prefab>().filter(|(e, _)| world.has::<BuiltPrefab>(*e)).map(|(e, p)| (e, p.file.clone())).collect();
        for (e, file) in copies {
            let now = *times.entry(file.clone()).or_insert_with(|| file_time(&path_of(folder, &file)));
            if world.get::<PrefabFileTime>(e).is_some_and(|t| t.0 != now) {
                world.remove::<BuiltPrefab>(e);
            }
        }
    }
    world.insert_resource(w);
}

/// Saves `root` and everything under it (that isn't from a file) as a prefab file, `root` placed at the middle.
pub fn save(world: &World, root: Entity, path: &Path) -> Result<(), String> {
    let mut keep = std::collections::HashSet::new();
    let mut todo = vec![root];
    while let Some(e) = todo.pop() {
        if world.has::<FromModel>(e) && e != root {
            continue;
        }
        keep.insert(e);
        if let Some(c) = world.get::<Children>(e) {
            todo.extend(c.0.iter().copied());
        }
    }
    let reg = crate::levels::registry();
    let mut level = reg.save_where(world, |e| keep.contains(&e));
    // The root at the middle (a copy is placed by its own entity), and not a child of anything; it keeps its size
    // and turn (a tall lamp post stays tall).
    let mut middle = world.get::<Transform>(root).copied().unwrap_or_default();
    middle.translation = glam::Vec3::ZERO;
    if let Some(list) = level["entities"].as_array_mut() {
        for item in list {
            if item["id"].as_u64() == Some(root.index as u64) {
                item["components"]["Transform"] = serde_json::to_value(middle).unwrap_or(Value::Null);
                if let Some(o) = item.as_object_mut() {
                    o.remove("parent");
                }
            }
        }
    }
    let text = serde_json::to_string_pretty(&level).map_err(|e| e.to_string())?;
    hearth_save::write_atomic(path, text.as_bytes())
}

/// Makes every copy that needs making (new ones, and ones whose file or overrides changed). `resolve` calls this
/// before models and shapes, a few rounds deep for prefabs in prefabs.
pub fn build(world: &mut World, folder: &Path) -> Vec<String> {
    let mut notes = Vec::new();
    let reg = crate::levels::registry();
    watch(world, folder);
    for _round in 0..MAX_DEPTH {
        let todo: Vec<(Entity, Prefab)> = world.query::<Prefab>().filter(|(e, p)| world.get::<BuiltPrefab>(*e).is_none_or(|b| b.0 != p.file || b.1 != p.overrides)).map(|(e, p)| (e, p.clone())).collect();
        if todo.is_empty() {
            break;
        }
        for (e, p) in todo {
            // Gone already (it was inside another copy remade this round).
            if !world.is_alive(e) {
                continue;
            }
            world.insert(e, BuiltPrefab(p.file.clone(), p.overrides.clone()));
            // Last time's contents go.
            for c in world.get::<Children>(e).map(|c| c.0.clone()).unwrap_or_default() {
                if world.has::<FromModel>(c) {
                    world.despawn(c);
                }
            }
            let depth = world.get::<PrefabDepth>(e).map(|d| d.0).unwrap_or(0);
            if depth >= MAX_DEPTH {
                notes.push(format!("{}: prefabs inside prefabs too deep (does it hold itself?)", p.file));
                continue;
            }
            let path = path_of(folder, &p.file);
            world.insert(e, PrefabFileTime(file_time(&path)));
            let level = match hearth_save::load(&path) {
                hearth_save::Loaded::Good(v) | hearth_save::Loaded::FromBackup(v) => v,
                hearth_save::Loaded::Missing => {
                    notes.push(format!("there's no prefab at {}", path.display()));
                    continue;
                }
                hearth_save::Loaded::Broken(why) => {
                    notes.push(why);
                    continue;
                }
            };
            let (ids, mut n) = match reg.load(world, &level) {
                Ok(r) => r,
                Err(err) => {
                    notes.push(format!("{}: {err}", p.file));
                    continue;
                }
            };
            notes.append(&mut n);
            let made: Vec<Entity> = ids.values().copied().collect();
            for &m in &made {
                world.insert(m, FromModel);
                world.insert(m, PrefabDepth(depth + 1));
                if !world.has::<Parent>(m) {
                    let _ = world.set_parent(m, Some(e));
                }
            }
            // This copy's changes.
            for (key, value) in &p.overrides {
                let Some((part, component)) = key.rsplit_once('/') else {
                    notes.push(format!("{}: the change \"{key}\" needs a part name and a component (\"Lamp/Lamp\")", p.file));
                    continue;
                };
                let Some(&target) = made.iter().find(|&&m| world.get::<Name>(m).is_some_and(|n| n.0 == part)) else {
                    notes.push(format!("{}: there's no part called \"{part}\"", p.file));
                    continue;
                };
                // Overrides are kept as the components are now (a Prefab saved by an older game is brought up as a whole).
                let one = serde_json::json!({ "format": 1, "versions": reg.versions(), "entities": [{ "id": 0, "components": { component: value } }] });
                match reg.load_onto(world, &one, target) {
                    Ok(mut n) => notes.append(&mut n),
                    Err(err) => notes.push(format!("{}: the change to {key} is broken: {err}", p.file)),
                }
            }
        }
    }
    notes
}

/// The prefab copy a part belongs to (the nearest thing above it with a `Prefab`).
pub fn copy_of(world: &World, part: Entity) -> Option<Entity> {
    let mut at = world.get::<Parent>(part).map(|p| p.0);
    while let Some(e) = at {
        if world.has::<Prefab>(e) {
            return Some(e);
        }
        at = world.get::<Parent>(e).map(|p| p.0);
    }
    None
}

/// A part of a copy was changed in place (the editor, a game): every component of it that's no longer as the
/// prefab file has it is kept as one of the copy's own changes ("Part/Component" in `overrides`), so it's saved
/// with the level and survives the file being remade. Gives the changes kept.
pub fn keep_part_changes(world: &mut World, part: Entity, folder: &Path) -> Result<Vec<String>, String> {
    let copy = copy_of(world, part).ok_or("that isn't part of a prefab copy")?;
    let name = world.get::<Name>(part).map(|n| n.0.clone()).ok_or("the part has no name to keep its changes by")?;
    let prefab = world.get::<Prefab>(copy).cloned().ok_or("the copy has no prefab")?;
    let path = path_of(folder, &prefab.file);
    let level = match hearth_save::load(&path) {
        hearth_save::Loaded::Good(v) | hearth_save::Loaded::FromBackup(v) => v,
        hearth_save::Loaded::Missing => return Err(format!("there's no prefab at {}", path.display())),
        hearth_save::Loaded::Broken(why) => return Err(why),
    };
    let in_file = level["entities"].as_array().and_then(|list| list.iter().find(|it| it["components"]["Name"] == Value::String(name.clone()))).ok_or_else(|| format!("{}: there's no part called \"{name}\"", prefab.file))?;
    let reg = crate::levels::registry();
    let now = reg.save_one(world, part);
    let mut kept = Vec::new();
    let mut overrides = prefab.overrides.clone();
    for (component, value) in now {
        if component == "Name" || in_file["components"].get(&component) == Some(&value) {
            continue;
        }
        let key = format!("{name}/{component}");
        if overrides.get(&key) != Some(&value) {
            overrides.insert(key.clone(), value);
            kept.push(key);
        }
    }
    if !kept.is_empty() {
        let file = prefab.file.clone();
        if let Some(p) = world.get_mut::<Prefab>(copy) {
            p.overrides = overrides.clone();
        }
        // Already as it should look: not remade (the part stays the same thing, still picked).
        world.insert(copy, BuiltPrefab(file, overrides));
    }
    Ok(kept)
}

/// Makes one copy's own changes into changes to the prefab file (every copy gets them): each "Part/Component" is
/// written into the file's part, the copy's own list is emptied, and every copy is made again. A change to a part
/// the file doesn't have is left on the copy and said. Gives what went into the file.
pub fn apply_to_file(world: &mut World, copy: Entity, folder: &Path) -> Result<Vec<String>, String> {
    let prefab = world.get::<Prefab>(copy).cloned().ok_or("that isn't a prefab copy")?;
    let path = path_of(folder, &prefab.file);
    let mut level = match hearth_save::load(&path) {
        hearth_save::Loaded::Good(v) | hearth_save::Loaded::FromBackup(v) => v,
        hearth_save::Loaded::Missing => return Err(format!("there's no prefab at {}", path.display())),
        hearth_save::Loaded::Broken(why) => return Err(why),
    };
    let mut applied = Vec::new();
    let mut left = BTreeMap::new();
    for (key, value) in &prefab.overrides {
        let Some((part, component)) = key.rsplit_once('/') else {
            left.insert(key.clone(), value.clone());
            continue;
        };
        let item = level["entities"].as_array_mut().and_then(|list| list.iter_mut().find(|it| it["components"]["Name"] == Value::String(part.to_string())));
        match item {
            Some(it) => {
                it["components"][component] = value.clone();
                applied.push(key.clone());
            }
            None => {
                left.insert(key.clone(), value.clone());
            }
        }
    }
    if applied.is_empty() {
        return Ok(applied);
    }
    let text = serde_json::to_string_pretty(&level).map_err(|e| e.to_string())?;
    hearth_save::write_atomic(&path, text.as_bytes())?;
    if let Some(p) = world.get_mut::<Prefab>(copy) {
        p.overrides = left;
    }
    // Every copy of this file is made again from it (the one changed included).
    let copies: Vec<Entity> = world.query::<Prefab>().filter(|(_, p)| p.file == prefab.file).map(|(e, _)| e).collect();
    for c in copies {
        world.remove::<BuiltPrefab>(c);
    }
    Ok(applied)
}

/// Turns a copy into ordinary things (editable, saved with the level, no longer following the file).
pub fn unpack(world: &mut World, e: Entity) {
    world.remove::<Prefab>(e);
    world.remove::<BuiltPrefab>(e);
    world.remove::<PrefabFileTime>(e);
    let mut todo: Vec<Entity> = world.get::<Children>(e).map(|c| c.0.clone()).unwrap_or_default();
    while let Some(x) = todo.pop() {
        if world.has::<PrefabDepth>(x) {
            world.remove::<FromModel>(x);
            world.remove::<PrefabDepth>(x);
            // Models from files stay "from the file" inside; only the prefab's own parts are unpacked.
            if let Some(c) = world.get::<Children>(x) {
                todo.extend(c.0.iter().copied());
            }
        }
    }
}
