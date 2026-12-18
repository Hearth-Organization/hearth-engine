//! Lua scripts on entities, as O3DE runs them (the Lua Script component): a `.lua` file returns a table, and the
//! game calls its `OnActivate(self)` when it starts, `OnTick(self, dt)` every frame and `OnDeactivate(self)` when it
//! goes; `self.entityId` is its entity. So the game's existing Lua (and O3DE's samples) carries over.
//!
//! What a script can reach (O3DE's names where it has them):
//! - `TransformBus.Event.GetWorldTranslation(id)` / `SetWorldTranslation(id, v)` / `GetWorldZ(id)` /
//!   `SetLocalRotation(id, degrees about Z)`, with `Vector3(x, y, z)` (a table with x, y, z and `+ - *`).
//! - `Debug.Log(text)`, `Entity.Find(name)` (an id or nil), `Entity.Name(id)`, `Time.Now()`,
//!   `Input.Held(action)`, `Input.Pressed(action)`, `Console(line)`, `Send(event, ...)` (Hearth Script's events:
//!   a Lua table's `OnEvent(self, name, ...)` hears them too), and `Ability.*` for fighting (see `combat`).
//!
//! Saving the file reloads it while the game runs; a script with a mistake keeps its last good version and the
//! mistake is a note, never a crash. Lua runs sandboxed: no files, no programs (`io`, `os.execute`, `require` of C
//! libraries and `load` of bytecode are gone).

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::SystemTime;

use glam::{Quat, Vec3};
use hearth_world::{Entity, Name, Time, Transform, World};
use mlua::{Function, Lua, MultiValue, RegistryKey, Table, Value};

use serde::{Deserialize, Serialize};

/// A Lua script on an entity (O3DE's Lua Script component). Saved in levels.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LuaScript {
    /// The `.lua` file (relative to `LuaScripts::folder`).
    pub file: String,
}

#[derive(Default)]
struct Frame {
    now: f64,
    names: HashMap<String, u64>,
    ids: HashMap<u64, (String, Vec3, f32)>,
    held: Vec<String>,
    pressed: Vec<String>,
    moves: Vec<(u64, Vec3)>,
    turns: Vec<(u64, f32)>,
    logs: Vec<String>,
    console: Vec<String>,
    sends: Vec<(String, Vec<String>)>,
    /// Fighters as scripts see them (by name) and what scripts asked of them.
    fighters: std::collections::BTreeMap<String, hearth_ability::Look>,
    orders: Vec<(String, hearth_ability::Order)>,
}

/// Events for every Lua script from elsewhere in the game (fighting's `hit`, `died`, …), heard by `OnEvent`.
#[derive(Clone, Debug, Default)]
pub struct LuaEvents(pub Vec<(String, Vec<String>)>);

struct Loaded {
    lua: Lua,
    table: RegistryKey,
    file: String,
    modified: Option<SystemTime>,
    started: bool,
}

/// The game's Lua scripts (a world resource).
pub struct LuaScripts {
    pub folder: PathBuf,
    loaded: HashMap<Entity, Loaded>,
    frame: Rc<RefCell<Frame>>,
    /// Mistakes and what scripts logged, newest last.
    pub notes: Vec<String>,
}

impl Default for LuaScripts {
    fn default() -> LuaScripts {
        LuaScripts { folder: PathBuf::from("."), loaded: HashMap::new(), frame: Rc::new(RefCell::new(Frame::default())), notes: Vec::new() }
    }
}

fn id_of(e: Entity) -> u64 {
    e.index as u64 | (e.generation as u64) << 32
}

fn entity_of(id: u64) -> Entity {
    Entity { index: id as u32, generation: (id >> 32) as u32 }
}

fn vec3(lua: &Lua, v: Vec3) -> mlua::Result<Table> {
    let make: Function = lua.globals().get("Vector3")?;
    make.call((v.x, v.y, v.z))
}

fn read_vec3(t: &Table) -> Vec3 {
    Vec3::new(t.get::<f32>("x").unwrap_or(0.0), t.get::<f32>("y").unwrap_or(0.0), t.get::<f32>("z").unwrap_or(0.0))
}

/// A fresh Lua with the game's functions (they read and queue through `frame`).
fn new_lua(frame: Rc<RefCell<Frame>>) -> mlua::Result<Lua> {
    let lua = Lua::new();
    let g = lua.globals();
    // sandbox: nothing that reaches the computer
    for name in ["io", "dofile", "loadfile"] {
        g.set(name, Value::Nil)?;
    }
    if let Ok(os) = g.get::<Table>("os") {
        for name in ["execute", "exit", "remove", "rename", "tmpname", "getenv"] {
            os.set(name, Value::Nil)?;
        }
    }
    lua.load(
        r#"
        local V = {}
        V.__index = V
        V.__add = function(a, b) return Vector3(a.x + b.x, a.y + b.y, a.z + b.z) end
        V.__sub = function(a, b) return Vector3(a.x - b.x, a.y - b.y, a.z - b.z) end
        V.__mul = function(a, b)
            if type(a) == "number" then return Vector3(b.x * a, b.y * a, b.z * a) end
            if type(b) == "number" then return Vector3(a.x * b, a.y * b, a.z * b) end
            return Vector3(a.x * b.x, a.y * b.y, a.z * b.z)
        end
        V.__tostring = function(v) return string.format("(%g, %g, %g)", v.x, v.y, v.z) end
        function V.GetLength(v) return math.sqrt(v.x * v.x + v.y * v.y + v.z * v.z) end
        function V.GetX(v) return v.x end
        function V.GetY(v) return v.y end
        function V.GetZ(v) return v.z end
        function Vector3(x, y, z) return setmetatable({ x = x or 0, y = y or 0, z = z or 0 }, V) end
        "#,
    )
    .set_name("Vector3")
    .exec()?;
    let f = frame.clone();
    let get = lua.create_function(move |lua, id: u64| match f.borrow().ids.get(&id) {
        Some((_, p, _)) => Ok(Value::Table(vec3(lua, *p)?)),
        None => Ok(Value::Nil),
    })?;
    let f = frame.clone();
    let set = lua.create_function(move |_, (id, v): (u64, Table)| {
        f.borrow_mut().moves.push((id, read_vec3(&v)));
        Ok(())
    })?;
    let f = frame.clone();
    let get_z = lua.create_function(move |_, id: u64| Ok(f.borrow().ids.get(&id).map(|(_, p, _)| p.z)))?;
    let f = frame.clone();
    let turn = lua.create_function(move |_, (id, degrees): (u64, f32)| {
        f.borrow_mut().turns.push((id, degrees));
        Ok(())
    })?;
    let transform = lua.create_table()?;
    let event = lua.create_table()?;
    event.set("GetWorldTranslation", get)?;
    event.set("SetWorldTranslation", set)?;
    event.set("GetWorldZ", get_z)?;
    event.set("SetLocalRotation", turn)?;
    transform.set("Event", event)?;
    g.set("TransformBus", transform)?;
    let f = frame.clone();
    let debug = lua.create_table()?;
    debug.set("Log", lua.create_function(move |_, text: String| {
        f.borrow_mut().logs.push(text);
        Ok(())
    })?)?;
    g.set("Debug", debug)?;
    let entity = lua.create_table()?;
    let f = frame.clone();
    entity.set("Find", lua.create_function(move |_, name: String| Ok(f.borrow().names.get(&name).copied()))?)?;
    let f = frame.clone();
    entity.set("Name", lua.create_function(move |_, id: u64| Ok(f.borrow().ids.get(&id).map(|e| e.0.clone())))?)?;
    g.set("Entity", entity)?;
    let time = lua.create_table()?;
    let f = frame.clone();
    time.set("Now", lua.create_function(move |_, ()| Ok(f.borrow().now))?)?;
    g.set("Time", time)?;
    let input = lua.create_table()?;
    let f = frame.clone();
    input.set("Held", lua.create_function(move |_, a: String| Ok(f.borrow().held.contains(&a)))?)?;
    let f = frame.clone();
    input.set("Pressed", lua.create_function(move |_, a: String| Ok(f.borrow().pressed.contains(&a)))?)?;
    g.set("Input", input)?;
    let f = frame.clone();
    g.set("Console", lua.create_function(move |_, line: String| {
        f.borrow_mut().console.push(line);
        Ok(())
    })?)?;
    // Fighting (hearth-ability): orders by the fighter's id, carried out at the next fight step.
    let ability = lua.create_table()?;
    let orders: [(&str, OrderOf); 6] = [
        ("Start", hearth_ability::Order::Start),
        ("Press", hearth_ability::Order::Press),
        ("Apply", hearth_ability::Order::Apply),
        ("Remove", hearth_ability::Order::Remove),
        ("AddTag", hearth_ability::Order::AddTag),
        ("RemoveTag", hearth_ability::Order::RemoveTag),
    ];
    for (fname, make) in orders {
        let f = frame.clone();
        ability.set(fname, lua.create_function(move |_, (id, what): (u64, String)| {
            let mut fr = f.borrow_mut();
            let Some(who) = fr.ids.get(&id).map(|e| e.0.clone()) else { return Ok(false) };
            fr.orders.push((who, make(what)));
            Ok(true)
        })?)?;
    }
    let f = frame.clone();
    ability.set("SetAttribute", lua.create_function(move |_, (id, name, value): (u64, String, f32)| {
        let mut fr = f.borrow_mut();
        let Some(who) = fr.ids.get(&id).map(|e| e.0.clone()) else { return Ok(false) };
        fr.orders.push((who, hearth_ability::Order::SetBase(name, value)));
        Ok(true)
    })?)?;
    let f = frame.clone();
    ability.set("Attribute", lua.create_function(move |_, (id, name): (u64, String)| {
        let fr = f.borrow();
        let v = fr.ids.get(&id).and_then(|e| fr.fighters.get(&e.0)).and_then(|l| l.attribute(&name));
        Ok(v)
    })?)?;
    let f = frame.clone();
    ability.set("HasTag", lua.create_function(move |_, (id, tag): (u64, String)| {
        let fr = f.borrow();
        let v = fr.ids.get(&id).and_then(|e| fr.fighters.get(&e.0)).is_some_and(|l| l.has_tag(&tag));
        Ok(v)
    })?)?;
    let f = frame.clone();
    ability.set("Cooldown", lua.create_function(move |_, (id, name): (u64, String)| {
        let fr = f.borrow();
        let v = fr.ids.get(&id).and_then(|e| fr.fighters.get(&e.0)).map(|l| l.cooldown(&name)).unwrap_or(0.0);
        Ok(v)
    })?)?;
    let f = frame.clone();
    ability.set("IsDown", lua.create_function(move |_, id: u64| {
        let fr = f.borrow();
        let v = fr.ids.get(&id).and_then(|e| fr.fighters.get(&e.0)).is_some_and(|l| l.down);
        Ok(v)
    })?)?;
    g.set("Ability", ability)?;
    let f = frame;
    g.set("Send", lua.create_function(move |_, (name, rest): (String, MultiValue)| {
        let args = rest.iter().map(|v| v.to_string().unwrap_or_default()).collect();
        f.borrow_mut().sends.push((name, args));
        Ok(())
    })?)?;
    drop(g);
    Ok(lua)
}

/// Loads a script's file: the table it returns, kept in its Lua.
fn load(frame: &Rc<RefCell<Frame>>, file: &str, src: &str, id: u64) -> Result<(Lua, RegistryKey), String> {
    let lua = new_lua(frame.clone()).map_err(|e| e.to_string())?;
    let table: Table = lua.load(src).set_name(file).eval().map_err(|e| e.to_string())?;
    table.set("entityId", id).map_err(|e| e.to_string())?;
    let key = lua.create_registry_value(table).map_err(|e| e.to_string())?;
    Ok((lua, key))
}

fn call(l: &Loaded, name: &str, arg: Option<f32>) -> Result<(), String> {
    let table: Table = l.lua.registry_value(&l.table).map_err(|e| e.to_string())?;
    match table.get::<Value>(name).map_err(|e| e.to_string())? {
        Value::Function(f) => match arg {
            Some(dt) => f.call::<()>((table.clone(), dt)).map_err(|e| e.to_string()),
            None => f.call::<()>(table.clone()).map_err(|e| e.to_string()),
        },
        _ => Ok(()),
    }
}

/// The `lua scripts` system.
pub fn system(w: &mut World) {
    let Some(mut s) = w.remove_resource::<LuaScripts>() else { return };
    let dt = w.resource::<Time>().map(|t| t.delta).unwrap_or(0.0);
    {
        let mut f = s.frame.borrow_mut();
        f.now = w.resource::<Time>().map(|t| t.elapsed).unwrap_or(0.0);
        f.names.clear();
        f.ids.clear();
        for (e, n) in w.query::<Name>() {
            let m = crate::view::world_matrix(w, e);
            let yaw = w.get::<Transform>(e).map(|t| t.rotation.to_euler(glam::EulerRot::ZYX).0.to_degrees()).unwrap_or(0.0);
            f.names.insert(n.0.clone(), id_of(e));
            f.ids.insert(id_of(e), (n.0.clone(), m.w_axis.truncate(), yaw));
        }
        let input = w.resource::<crate::Input>();
        f.held = input.map(|i| i.held_actions()).unwrap_or_default();
        f.pressed = input.map(|i| i.held_actions().into_iter().filter(|a| i.pressed(a)).collect()).unwrap_or_default();
        f.fighters = w.resource::<crate::combat::CombatLooks>().map(|l| l.0.clone()).unwrap_or_default();
    }
    // load new and changed files; drop the ones whose entity or script went
    let want: Vec<(Entity, String)> = w.query::<LuaScript>().map(|(e, sc)| (e, sc.file.clone())).collect();
    let gone: Vec<Entity> = s.loaded.keys().copied().filter(|e| !want.iter().any(|(x, f)| x == e && s.loaded.get(e).is_some_and(|l| l.file == *f))).collect();
    for e in gone {
        if let Some(l) = s.loaded.remove(&e) {
            if let Err(err) = call(&l, "OnDeactivate", None) {
                s.notes.push(format!("{}: {err}", l.file));
            }
        }
    }
    for (e, file) in &want {
        if file.is_empty() {
            continue;
        }
        let path = s.folder.join(file);
        let modified = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        if s.loaded.get(e).is_some_and(|l| l.modified == modified) {
            continue;
        }
        match std::fs::read_to_string(&path).map_err(|e| format!("can't read it ({e})")).and_then(|src| load(&s.frame, file, &src, id_of(*e))) {
            Ok((lua, table)) => {
                let started = false;
                if let Some(old) = s.loaded.remove(e) {
                    let _ = call(&old, "OnDeactivate", None);
                }
                s.loaded.insert(*e, Loaded { lua, table, file: file.clone(), modified, started });
            }
            Err(err) => {
                s.notes.push(format!("{file}: {err}"));
                // the last good version keeps running; remember this one was tried
                match s.loaded.get_mut(e) {
                    Some(l) => l.modified = modified,
                    None => {
                        if let Ok((lua, table)) = load(&s.frame, file, "return {}", id_of(*e)) {
                            s.loaded.insert(*e, Loaded { lua, table, file: file.clone(), modified, started: true });
                        }
                    }
                }
            }
        }
    }
    let mut sends = std::mem::take(&mut s.frame.borrow_mut().sends);
    if let Some(ev) = w.remove_resource::<LuaEvents>() {
        sends.extend(ev.0);
    }
    for l in s.loaded.values_mut() {
        if !l.started {
            l.started = true;
            if let Err(err) = call(l, "OnActivate", None) {
                s.notes.push(format!("{}: {err}", l.file));
            }
        }
        if let Err(err) = call(l, "OnTick", Some(dt)) {
            s.notes.push(format!("{}: {err}", l.file));
        }
        for (name, args) in &sends {
            let table: Option<Table> = l.lua.registry_value(&l.table).ok();
            if let Some(Value::Function(f)) = table.as_ref().and_then(|t| t.get::<Value>("OnEvent").ok()) {
                let mut mv = vec![Value::Table(table.clone().unwrap()), Value::String(l.lua.create_string(name).unwrap())];
                mv.extend(args.iter().filter_map(|a| l.lua.create_string(a).ok()).map(Value::String));
                if let Err(err) = f.call::<()>(MultiValue::from_vec(mv)) {
                    s.notes.push(format!("{}: {err}", l.file));
                }
            }
        }
    }
    // what the scripts asked for
    let (moves, turns, logs, console, orders) = {
        let mut f = s.frame.borrow_mut();
        (std::mem::take(&mut f.moves), std::mem::take(&mut f.turns), std::mem::take(&mut f.logs), std::mem::take(&mut f.console), std::mem::take(&mut f.orders))
    };
    if !orders.is_empty() {
        match w.resource_mut::<crate::combat::CombatOrders>() {
            Some(o) => o.0.extend(orders),
            None => w.insert_resource(crate::combat::CombatOrders(orders)),
        }
    }
    for (id, to) in moves {
        let e = entity_of(id);
        if let Some(t) = w.get_mut::<Transform>(e) {
            t.translation = to;
        }
    }
    for (id, degrees) in turns {
        if let Some(t) = w.get_mut::<Transform>(entity_of(id)) {
            t.rotation = Quat::from_rotation_z(degrees.to_radians());
        }
    }
    s.notes.extend(logs);
    for line in console {
        let said = crate::console::run(w, &line);
        if !said.is_empty() {
            s.notes.push(said);
        }
    }
    if s.notes.len() > 200 {
        let extra = s.notes.len() - 200;
        s.notes.drain(..extra);
    }
    w.insert_resource(s);
}

/// Makes a fighting order from a name (Lua and Hearth Script map their words to these).
type OrderOf = fn(String) -> hearth_ability::Order;
