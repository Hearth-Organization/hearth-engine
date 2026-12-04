//! Levels saved and loaded: every entity with its name, transform, parent and the components a game registers.
//!
//! Components change over a game's life (a field renamed, split, made a list): `Registry::upgrade` adds a step
//! that brings a component saved before a version up to it (the serialize context's version converters). A level
//! records each component's version (`"versions"`), and loading an older level runs the steps it missed, in order,
//! and says so; a level saved by a newer version of the game is refused rather than read wrong.

use std::collections::HashMap;
use std::path::Path;

use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Map, Value};

use crate::{Entity, Name, Parent, Transform, World};

type Save = Box<dyn Fn(&World, Entity) -> Option<Value>>;
type Load = Box<dyn Fn(&mut World, Entity, &Value) -> Result<(), String>>;
type Step = Box<dyn Fn(&mut Value) -> Result<(), String>>;

struct Kind {
    name: String,
    save: Save,
    load: Load,
    /// Steps up: (the version it brings a saved value to, the step), in order.
    steps: Vec<(u32, Step)>,
}

impl Kind {
    fn version(&self) -> u32 {
        self.steps.last().map(|(v, _)| *v).unwrap_or(0)
    }

    /// A value saved at `from` brought up to now (unchanged when it's already current).
    fn bring_up(&self, from: u32, value: &Value) -> Result<Option<Value>, String> {
        if from > self.version() {
            return Err(format!("its {} was saved by a newer version of the game (version {from}; this one knows up to {})", self.name, self.version()));
        }
        if from == self.version() {
            return Ok(None);
        }
        let mut v = value.clone();
        for (to, step) in self.steps.iter().filter(|(to, _)| *to > from) {
            step(&mut v).map_err(|e| format!("its {} couldn't be brought up to version {to}: {e}", self.name))?;
        }
        Ok(Some(v))
    }
}

/// The version a level says a component was saved at (0 when it doesn't say: before versions were kept).
fn saved_version(level: &Value, name: &str) -> u32 {
    level["versions"][name].as_u64().unwrap_or(0) as u32
}

/// The component types a level can hold, by the name they're saved under.
#[derive(Default)]
pub struct Registry {
    kinds: Vec<Kind>,
}

impl Registry {
    /// With Name and Transform already in.
    pub fn new() -> Registry {
        let mut r = Registry::default();
        r.add::<Name>("Name");
        r.add::<Transform>("Transform");
        r
    }

    pub fn add<T: Serialize + DeserializeOwned + 'static>(&mut self, name: &str) {
        self.kinds.push(Kind {
            name: name.to_string(),
            save: Box::new(|w, e| w.get::<T>(e).and_then(|v| serde_json::to_value(v).ok())),
            load: Box::new(|w, e, v| {
                let value: T = serde_json::from_value(v.clone()).map_err(|err| err.to_string())?;
                w.insert(e, value);
                Ok(())
            }),
            steps: Vec::new(),
        });
    }

    /// A step bringing the component saved under `name`, as saved before `version`, up to `version` (rename a
    /// field, fill in a new one, change units). Steps go in order: version 1's, then 2's. Returns false when no
    /// component is saved under that name or the version isn't after the last step's.
    pub fn upgrade(&mut self, name: &str, version: u32, step: impl Fn(&mut Value) -> Result<(), String> + 'static) -> bool {
        let Some(k) = self.kinds.iter_mut().find(|k| k.name == name) else { return false };
        if version <= k.version() {
            return false;
        }
        k.steps.push((version, Box::new(step)));
        true
    }

    /// The version a component is saved at now (0 until it has an upgrade step).
    pub fn version(&self, name: &str) -> Option<u32> {
        self.kinds.iter().find(|k| k.name == name).map(Kind::version)
    }

    /// A blank of a component (serialize tools' createtype): as the type makes one when nothing is given (every
    /// setting at its usual value). None when the type needs something given (no blank) or isn't here.
    pub fn blank(&self, name: &str) -> Option<Value> {
        let k = self.kinds.iter().find(|k| k.name == name)?;
        for given in [json!({}), Value::Null, json!([])] {
            let mut w = World::new();
            let e = w.spawn();
            if (k.load)(&mut w, e, &given).is_ok() {
                return (k.save)(&w, e);
            }
        }
        None
    }

    /// A component's settings and what kind each is ("number", "text", "switch", "list", "group", "nothing"), from
    /// its blank. None when it has no blank.
    pub fn fields(&self, name: &str) -> Option<Vec<(String, &'static str)>> {
        let kind = |v: &Value| match v {
            Value::Null => "nothing",
            Value::Bool(_) => "switch",
            Value::Number(_) => "number",
            Value::String(_) => "text",
            Value::Array(_) => "list",
            Value::Object(_) => "group",
        };
        Some(match self.blank(name)? {
            Value::Object(m) => m.iter().map(|(k, v)| (k.clone(), kind(v))).collect(),
            other => vec![(String::new(), kind(&other))],
        })
    }

    /// The names components are saved under, in the order they were added.
    pub fn names(&self) -> Vec<&str> {
        self.kinds.iter().map(|k| k.name.as_str()).collect()
    }

    /// Each component's version now (the ones with upgrade steps), as levels record them.
    pub fn versions(&self) -> Map<String, Value> {
        self.kinds.iter().filter(|k| k.version() > 0).map(|k| (k.name.clone(), json!(k.version()))).collect()
    }

    /// One entity's components as JSON (name to value), as a level saves them.
    pub fn save_one(&self, world: &World, e: Entity) -> Map<String, Value> {
        let mut comps = Map::new();
        for k in &self.kinds {
            if let Some(v) = (k.save)(world, e) {
                comps.insert(k.name.clone(), v);
            }
        }
        comps
    }

    /// Puts components (as `save_one` gives them) onto an entity. Unknown or broken ones are notes.
    pub fn load_some(&self, world: &mut World, e: Entity, comps: &Map<String, Value>) -> Vec<String> {
        let mut notes = Vec::new();
        for (name, value) in comps {
            match self.kinds.iter().find(|k| k.name == *name) {
                Some(k) => {
                    if let Err(err) = (k.load)(world, e, value) {
                        notes.push(format!("its {name} is broken: {err}"));
                    }
                }
                None => notes.push(format!("\"{name}\" isn't a component this game has, so it was left out")),
            }
        }
        notes
    }

    /// The level as JSON: `{"format": 1, "entities": [{"id": 3, "parent": 1, "components": {...}}]}`.
    pub fn save(&self, world: &World) -> Value {
        self.save_where(world, |_| true)
    }

    /// Like `save`, with only the entities `keep` says yes to (made-at-load entities, like a model's insides,
    /// stay out). An entity whose parent is left out is saved without one.
    pub fn save_where(&self, world: &World, keep: impl Fn(Entity) -> bool) -> Value {
        let mut list = Vec::new();
        for e in world.entities().into_iter().filter(|&e| keep(e)) {
            let comps = self.save_one(world, e);
            let mut item = json!({ "id": e.index, "components": comps });
            if let Some(Parent(p)) = world.get::<Parent>(e).filter(|Parent(p)| keep(*p)) {
                item["parent"] = json!(p.index);
            }
            list.push(item);
        }
        let mut level = json!({ "format": 1, "entities": list });
        let versions = self.versions();
        if !versions.is_empty() {
            level["versions"] = Value::Object(versions);
        }
        level
    }

    /// Adds a saved level's entities to the world. Unknown components are kept out with a note, not an error.
    /// Returns the new entities by their saved ids, and the notes.
    pub fn load(&self, world: &mut World, level: &Value) -> Result<(HashMap<u64, Entity>, Vec<String>), String> {
        if level["format"].as_u64() != Some(1) {
            return Err("this isn't a Hearth level (format 1)".into());
        }
        let items = level["entities"].as_array().ok_or("the level has no entity list")?;
        let mut ids = HashMap::new();
        let mut notes = Vec::new();
        // Older components brought up first, so a newer one refuses the level before anything is added.
        let mut upgraded: HashMap<(usize, String), Value> = HashMap::new();
        let mut brought: Vec<String> = Vec::new();
        for (i, it) in items.iter().enumerate() {
            for (name, value) in it["components"].as_object().into_iter().flatten() {
                let Some(k) = self.kinds.iter().find(|k| k.name == *name) else { continue };
                let from = saved_version(level, name);
                if let Some(v) = k.bring_up(from, value).map_err(|e| format!("entity {}: {e}", it["id"]))? {
                    upgraded.insert((i, name.clone()), v);
                    let line = format!("{name} brought up from version {from} to {}", k.version());
                    if !brought.contains(&line) {
                        brought.push(line);
                    }
                }
            }
        }
        notes.extend(brought);
        for it in items {
            let id = it["id"].as_u64().ok_or("an entity has no id")?;
            if ids.insert(id, world.spawn()).is_some() {
                return Err(format!("two entities have the id {id}"));
            }
        }
        for (i, it) in items.iter().enumerate() {
            let e = ids[&it["id"].as_u64().unwrap_or_default()];
            for (name, value) in it["components"].as_object().into_iter().flatten() {
                let value = upgraded.get(&(i, name.clone())).unwrap_or(value);
                match self.kinds.iter().find(|k| k.name == *name) {
                    Some(k) => (k.load)(world, e, value).map_err(|err| format!("entity {}: its {name} is broken: {err}", it["id"]))?,
                    None => notes.push(format!("entity {}: \"{name}\" isn't a component this game has, so it was left out", it["id"])),
                }
            }
        }
        for it in items {
            if let Some(p) = it["parent"].as_u64() {
                let child = ids[&it["id"].as_u64().unwrap_or_default()];
                let parent = *ids.get(&p).ok_or_else(|| format!("entity {}'s parent {p} isn't in the level", it["id"]))?;
                world.set_parent(child, Some(parent))?;
            }
        }
        world.update_transforms();
        Ok((ids, notes))
    }

    /// Loads one saved entity's components onto an existing entity (overwriting the ones it has). The level must
    /// hold exactly one entity.
    pub fn load_onto(&self, world: &mut World, level: &Value, target: Entity) -> Result<Vec<String>, String> {
        let items = level["entities"].as_array().ok_or("the level has no entity list")?;
        let [item] = items.as_slice() else { return Err("load_onto needs exactly one entity".into()) };
        let mut notes = Vec::new();
        for (name, value) in item["components"].as_object().into_iter().flatten() {
            match self.kinds.iter().find(|k| k.name == *name) {
                Some(k) => {
                    let up = k.bring_up(saved_version(level, name), value)?;
                    (k.load)(world, target, up.as_ref().unwrap_or(value))?
                }
                None => notes.push(format!("\"{name}\" isn't a component this game has, so it was left out")),
            }
        }
        Ok(notes)
    }

    pub fn save_file(&self, world: &World, path: &Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(&self.save(world)).map_err(|e| e.to_string())?;
        hearth_save::write_atomic(path, text.as_bytes())
    }

    pub fn load_file(&self, world: &mut World, path: &Path) -> Result<(HashMap<u64, Entity>, Vec<String>), String> {
        let level = match hearth_save::load(path) {
            hearth_save::Loaded::Good(v) | hearth_save::Loaded::FromBackup(v) => v,
            hearth_save::Loaded::Missing => return Err(format!("there's no level at {}", path.display())),
            hearth_save::Loaded::Broken(why) => return Err(why),
        };
        self.load(world, &level)
    }
}
