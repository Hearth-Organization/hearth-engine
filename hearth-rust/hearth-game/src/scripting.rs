//! Hearth Script in the running game (O3DE's Lua scripts on entities, ScriptEvents): put a `Script` on an entity and
//! its file runs with the game. It hears what happens (`when start()`, `when tick(dt)`, `when touched(other)`,
//! `when pressed(action)`, events other scripts `send`), and changes the world through game functions (move, hide,
//! play a console line, send an event, wait and then do something). Saving the file reloads it while the game
//! runs; a script with a mistake keeps its last good version, and the mistake is a note, never a crash.
//!
//! Game functions a script gets, besides the language's own (GUIDE.md): `me()`, `where(name)` (a record with x, y,
//! z, or nil), `distance(a, b)`, `time()`, `held(action)`, `move_to(name, x, y, z)`, `move_by(name, x, y, z)`,
//! `turn_to(name, degrees)`, `hide(name)`, `show(name)`, `destroy(name)`, `console(line)`, `send(event, …)` (to
//! every script), `after(seconds, event, …)` (to this script, later) and `eval(text)` (works out a sum).
//! Fighting (see `combat`): `use_ability`, `press`, `apply_effect`, `remove_effect`, `add_tag`, `remove_tag`,
//! `set_attribute`, `attribute`, `has_tag`, `cooldown`, `is_down`; and `when hit(attacker, target, ability, part)`,
//! `when died(who, by)` and the other fight events.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::SystemTime;

use glam::{Quat, Vec3};
use hearth_script::{Engine, Value};
use hearth_world::{Entity, Name, Time, Transform, World};
use serde::{Deserialize, Serialize};

/// A script on an entity. Saved in levels.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Script {
    /// The script file (relative to `Scripts::folder`).
    pub file: String,
}

enum Cmd {
    Move(String, Vec3, bool),
    Turn(String, f32),
    Hide(String, bool),
    Destroy(String),
    Push(String, Vec3),
    Console(String),
    Send(String, Vec<Value>),
    After(f64, Entity, String, Vec<Value>),
    Play(String, Vec3),
    Slide(String, f32, f32, String),
    Give(String, i64),
    GoTo(String),
    Shift,
    Ran(String, u32),
    Fight(String, hearth_ability::Order),
}

/// Events for every script from elsewhere in the game (a hunter sees the player: "sees_player"), sent next frame.
#[derive(Clone, Debug, Default)]
pub struct ScriptEvents(pub Vec<(String, Vec<Value>)>);

/// What the players carry (keycards, items): `has`, `give` and `take` in scripts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Inventory(pub std::collections::BTreeMap<String, i64>);

/// A script asked for another level (`go_to`): the game opens it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NextLevel(pub String);

/// A script asked the generated rooms to shift (`shift_rooms`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ShiftRooms;

/// The last block a script graph ran (`ran(id)`, put in by the Script Canvas): which script, which block, when.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScriptTrace {
    pub file: String,
    pub block: u32,
    pub at: f64,
}

/// Words a script said (`say`), shown as subtitles for a moment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spoken {
    pub text: String,
    pub until: f64,
}

/// Things sliding (a door opening): the thing, from, to, seconds in, seconds it takes.
#[derive(Clone, Debug, Default)]
struct Slides(Vec<(Entity, Vec3, Vec3, f32, f32)>);

/// Lamps lit last frame (so a light going out is heard: "light_died").
#[derive(Clone, Debug, Default)]
struct LampsLit(HashMap<Entity, bool>);

#[derive(Default)]
struct Shared {
    me: Option<Entity>,
    my_name: String,
    places: HashMap<String, Vec3>,
    held: HashSet<String>,
    now: f64,
    commands: Vec<Cmd>,
    items: std::collections::BTreeMap<String, i64>,
    file: String,
    /// Fighters as scripts see them this frame (by name).
    fighters: std::collections::BTreeMap<String, hearth_ability::Look>,
}

struct Loaded {
    engine: Engine,
    file: String,
    modified: Option<SystemTime>,
    started: bool,
}

/// The game's scripts (a world resource).
pub struct Scripts {
    /// Where script files are.
    pub folder: PathBuf,
    loaded: HashMap<Entity, Loaded>,
    shared: Rc<RefCell<Shared>>,
    timers: Vec<(f64, Entity, String, Vec<Value>)>,
    /// What went wrong and what scripts said, newest last (the game shows these as notes).
    pub notes: Vec<String>,
    /// What scripts said this frame (shown as subtitles).
    said: Vec<String>,
}

impl Default for Scripts {
    fn default() -> Scripts {
        Scripts { folder: PathBuf::from("."), loaded: HashMap::new(), shared: Rc::new(RefCell::new(Shared::default())), timers: Vec::new(), notes: Vec::new(), said: Vec::new() }
    }
}

/// Pushes scripts asked for this frame (`push("Crate", x, y, z)`: a shove, as an impulse); the game gives them
/// to physics after the frame's systems.
#[derive(Clone, Debug, Default)]
pub struct Pushes(pub Vec<(Entity, Vec3)>);

/// The physics touches of this frame (Game::tick puts them here).
#[derive(Clone, Debug, Default)]
pub struct FrameTouches(pub Vec<hearth_physics::Touch>);

fn text_arg(args: &[Value], k: usize, what: &str) -> Result<String, String> {
    match args.get(k) {
        Some(Value::Text(t)) => Ok(t.to_string()),
        Some(v) => Err(format!("{what} needs a name in quotes, not {}", v.kind())),
        None => Err(format!("{what} needs a name")),
    }
}

fn num_arg(args: &[Value], k: usize, what: &str) -> Result<f64, String> {
    args.get(k).and_then(Value::as_num).ok_or_else(|| format!("{what} needs a number as its value {}", k + 1))
}

fn place(v: Vec3) -> Value {
    Value::record(vec![("x", Value::Num(v.x as f64)), ("y", Value::Num(v.y as f64)), ("z", Value::Num(v.z as f64))])
}

/// Works out a sum like "2 * (x + 1)" with the numbers given for its names (O3DE's ExpressionEvaluation).
pub fn evaluate(expr: &str, names: &[(&str, f64)]) -> Result<f64, String> {
    let mut e = Engine::new("sum");
    e.step_limit = 100_000;
    let mut src = String::new();
    for (n, v) in names {
        if !n.chars().all(|c| c.is_alphanumeric() || c == '_') || n.is_empty() {
            return Err(format!("\"{n}\" can't be a name in a sum"));
        }
        src.push_str(&format!("let {n} = {v:?}\n"));
    }
    src.push_str(&format!("let result__ = ({})\n", expr.replace('\n', " ")));
    e.load(&src).map_err(|err| err.to_string())?;
    match e.get("result__") {
        Some(Value::Num(n)) => Ok(n),
        Some(v) => Err(format!("that works out to {}, not a number", v.kind())),
        None => Err("that doesn't work out to anything".into()),
    }
}

/// The game's actions a script (or a "do" block) can take: (name, what it's given, what it does).
pub const ACTIONS: &[(&str, &str, &str)] = &[
    ("move_to", "thing, x, y, z", "puts the thing at a place"),
    ("move_by", "thing, x, y, z", "moves the thing by so far"),
    ("push", "thing, x, y, z", "a shove on something with physics"),
    ("turn_to", "thing, degrees", "turns the thing to face that way"),
    ("destroy", "thing", "takes the thing out of the level"),
    ("console", "line", "runs a console line (play hum, open gym-door)"),
    ("send", "event, values…", "every script in the level hears the event"),
    ("after", "seconds, event", "this script hears the event later"),
    ("say", "words", "shows the words"),
    ("play", "sound", "plays a sound event from where the script's thing is"),
    ("open", "thing, sound, seconds", "slides the thing up out of the way (a heavy door) with a sound"),
    ("close", "thing, sound, seconds", "slides the thing back down"),
    ("give", "item", "the player gets an item (a keycard)"),
    ("take", "item", "the player loses an item"),
    ("go_to", "level", "the game opens another level"),
    ("shift_rooms", "", "the generated rooms rearrange"),
    ("use_ability", "fighter, ability", "the fighter uses an ability (its cost and cooldown count)"),
    ("press", "fighter, action", "presses the fighter's combo (light, heavy)"),
    ("apply_effect", "fighter, effect", "puts an effect on the fighter (Burn, Rage)"),
    ("remove_effect", "fighter, effect", "takes an effect off the fighter"),
    ("add_tag", "fighter, tag", "gives the fighter a tag (State.Invulnerable)"),
    ("remove_tag", "fighter, tag", "takes a tag away"),
    ("set_attribute", "fighter, attribute, value", "sets an attribute (health 100)"),
];

fn game_functions(engine: &mut Engine, shared: &Rc<RefCell<Shared>>) {
    let s = shared.clone();
    engine.register("me", move |_| Ok(Value::text(&s.borrow().my_name)));
    let s = shared.clone();
    engine.register("where", move |a| {
        let name = text_arg(a, 0, "where")?;
        Ok(s.borrow().places.get(&name).map(|p| place(*p)).unwrap_or(Value::Nil))
    });
    let s = shared.clone();
    engine.register("distance", move |a| {
        let (x, y) = (text_arg(a, 0, "distance")?, text_arg(a, 1, "distance")?);
        let sh = s.borrow();
        match (sh.places.get(&x), sh.places.get(&y)) {
            (Some(p), Some(q)) => Ok(Value::Num(p.distance(*q) as f64)),
            _ => Ok(Value::Nil),
        }
    });
    let s = shared.clone();
    engine.register("time", move |_| Ok(Value::Num(s.borrow().now)));
    let s = shared.clone();
    engine.register("held", move |a| Ok(Value::Bool(s.borrow().held.contains(&text_arg(a, 0, "held")?))));
    for (fname, relative) in [("move_to", false), ("move_by", true)] {
        let s = shared.clone();
        engine.register(fname, move |a| {
            let name = text_arg(a, 0, fname)?;
            let v = Vec3::new(num_arg(a, 1, fname)? as f32, num_arg(a, 2, fname)? as f32, num_arg(a, 3, fname)? as f32);
            s.borrow_mut().commands.push(Cmd::Move(name, v, relative));
            Ok(Value::Nil)
        });
    }
    let s = shared.clone();
    engine.register("push", move |a| {
        let name = text_arg(a, 0, "push")?;
        let v = Vec3::new(num_arg(a, 1, "push")? as f32, num_arg(a, 2, "push")? as f32, num_arg(a, 3, "push")? as f32);
        s.borrow_mut().commands.push(Cmd::Push(name, v));
        Ok(Value::Nil)
    });
    let s = shared.clone();
    engine.register("turn_to", move |a| {
        let name = text_arg(a, 0, "turn_to")?;
        let deg = num_arg(a, 1, "turn_to")? as f32;
        s.borrow_mut().commands.push(Cmd::Turn(name, deg));
        Ok(Value::Nil)
    });
    for (fname, hide) in [("hide", true), ("show", false)] {
        let s = shared.clone();
        engine.register(fname, move |a| {
            let name = text_arg(a, 0, fname)?;
            s.borrow_mut().commands.push(Cmd::Hide(name, hide));
            Ok(Value::Nil)
        });
    }
    let s = shared.clone();
    engine.register("destroy", move |a| {
        let name = text_arg(a, 0, "destroy")?;
        s.borrow_mut().commands.push(Cmd::Destroy(name));
        Ok(Value::Nil)
    });
    let s = shared.clone();
    engine.register("console", move |a| {
        let line = text_arg(a, 0, "console")?;
        s.borrow_mut().commands.push(Cmd::Console(line));
        Ok(Value::Nil)
    });
    let s = shared.clone();
    engine.register("send", move |a| {
        let event = text_arg(a, 0, "send")?;
        s.borrow_mut().commands.push(Cmd::Send(event, a[1..].to_vec()));
        Ok(Value::Nil)
    });
    let s = shared.clone();
    engine.register("after", move |a| {
        let secs = num_arg(a, 0, "after")?.max(0.0);
        let event = text_arg(a, 1, "after")?;
        let mut sh = s.borrow_mut();
        let (Some(me), now) = (sh.me, sh.now) else { return Err("after only works in a script on something".into()) };
        sh.commands.push(Cmd::After(now + secs, me, event, a.get(2..).map(|x| x.to_vec()).unwrap_or_default()));
        Ok(Value::Nil)
    });
    let s = shared.clone();
    engine.register("play", move |a| {
        let sound = text_arg(a, 0, "play")?;
        let mut sh = s.borrow_mut();
        let at = sh.places.get(&sh.my_name).copied().unwrap_or_default();
        sh.commands.push(Cmd::Play(sound, at));
        Ok(Value::Nil)
    });
    for (fname, up) in [("open", 1.0f32), ("close", -1.0f32)] {
        let s = shared.clone();
        engine.register(fname, move |a| {
            let thing = text_arg(a, 0, fname)?;
            let sound = a.get(1).map(|v| v.to_string()).filter(|t| !t.is_empty() && t != "nil").unwrap_or_default();
            let secs = a.get(2).and_then(|v| if let Value::Num(n) = v { Some(*n as f32) } else { None }).unwrap_or(1.5);
            s.borrow_mut().commands.push(Cmd::Slide(thing, up * 2.5, secs.max(0.05), sound));
            Ok(Value::Nil)
        });
    }
    // Fighting (hearth-ability): orders by the fighter's name, carried out at the next fight step.
    let orders: [(&str, OrderOf); 6] = [
        ("use_ability", hearth_ability::Order::Start),
        ("press", hearth_ability::Order::Press),
        ("apply_effect", hearth_ability::Order::Apply),
        ("remove_effect", hearth_ability::Order::Remove),
        ("add_tag", hearth_ability::Order::AddTag),
        ("remove_tag", hearth_ability::Order::RemoveTag),
    ];
    for (fname, make) in orders {
        let s = shared.clone();
        engine.register(fname, move |a| {
            let (who, what) = (text_arg(a, 0, fname)?, text_arg(a, 1, fname)?);
            s.borrow_mut().commands.push(Cmd::Fight(who, make(what)));
            Ok(Value::Nil)
        });
    }
    let s = shared.clone();
    engine.register("set_attribute", move |a| {
        let (who, name) = (text_arg(a, 0, "set_attribute")?, text_arg(a, 1, "set_attribute")?);
        let v = num_arg(a, 2, "set_attribute")?;
        s.borrow_mut().commands.push(Cmd::Fight(who, hearth_ability::Order::SetBase(name, v as f32)));
        Ok(Value::Nil)
    });
    let s = shared.clone();
    engine.register("attribute", move |a| {
        let (who, name) = (text_arg(a, 0, "attribute")?, text_arg(a, 1, "attribute")?);
        let sh = s.borrow();
        let look = sh.fighters.get(&who).ok_or_else(|| format!("attribute: \"{who}\" isn't a fighter"))?;
        Ok(look.attribute(&name).map(|v| Value::Num(v as f64)).unwrap_or(Value::Nil))
    });
    let s = shared.clone();
    engine.register("has_tag", move |a| {
        let (who, tag) = (text_arg(a, 0, "has_tag")?, text_arg(a, 1, "has_tag")?);
        let has = s.borrow().fighters.get(&who).is_some_and(|l| l.has_tag(&tag));
        Ok(Value::Bool(has))
    });
    let s = shared.clone();
    engine.register("cooldown", move |a| {
        let (who, ability) = (text_arg(a, 0, "cooldown")?, text_arg(a, 1, "cooldown")?);
        let left = s.borrow().fighters.get(&who).map(|l| l.cooldown(&ability)).unwrap_or(0.0);
        Ok(Value::Num(left as f64))
    });
    let s = shared.clone();
    engine.register("is_down", move |a| {
        let who = text_arg(a, 0, "is_down")?;
        let down = s.borrow().fighters.get(&who).is_some_and(|l| l.down);
        Ok(Value::Bool(down))
    });
    let s = shared.clone();
    engine.register("has", move |a| {
        let item = text_arg(a, 0, "has")?;
        Ok(Value::Bool(s.borrow().items.get(&item).copied().unwrap_or(0) > 0))
    });
    for (fname, by) in [("give", 1i64), ("take", -1i64)] {
        let s = shared.clone();
        engine.register(fname, move |a| {
            let item = text_arg(a, 0, fname)?;
            let mut sh = s.borrow_mut();
            let n = sh.items.entry(item.clone()).or_insert(0);
            *n = (*n + by).max(0);
            sh.commands.push(Cmd::Give(item, by));
            Ok(Value::Nil)
        });
    }
    let s = shared.clone();
    engine.register("go_to", move |a| {
        let level = text_arg(a, 0, "go_to")?;
        s.borrow_mut().commands.push(Cmd::GoTo(level));
        Ok(Value::Nil)
    });
    let s = shared.clone();
    engine.register("shift_rooms", move |_| {
        s.borrow_mut().commands.push(Cmd::Shift);
        Ok(Value::Nil)
    });
    let s = shared.clone();
    engine.register("ran", move |a| {
        let id = num_arg(a, 0, "ran")? as u32;
        let mut sh = s.borrow_mut();
        let file = sh.file.clone();
        sh.commands.push(Cmd::Ran(file, id));
        Ok(Value::Nil)
    });
    engine.register("eval", move |a| {
        let text = text_arg(a, 0, "eval")?;
        evaluate(&text, &[]).map(Value::Num)
    });
}

impl Scripts {
    /// Fires an event on one script, noting a mistake.
    fn fire(&mut self, e: Entity, my_name: &str, event: &str, args: &[Value]) {
        let Some(l) = self.loaded.get_mut(&e) else { return };
        if !l.engine.listens(event) {
            return;
        }
        {
            let mut sh = self.shared.borrow_mut();
            sh.me = Some(e);
            sh.my_name = my_name.to_string();
            sh.file = l.file.clone();
        }
        if let Err(err) = l.engine.fire(event, args) {
            self.notes.push(err.to_string());
        }
        for line in l.engine.take_output() {
            self.said.push(line.clone());
            self.notes.push(format!("{}: {line}", l.file));
        }
    }

    /// Fires an event on every script (a script event).
    pub fn send(&mut self, w: &World, event: &str, args: &[Value]) {
        let mut all: Vec<Entity> = self.loaded.keys().copied().collect();
        all.sort();
        for e in all {
            let name = w.get::<Name>(e).map(|n| n.0.clone()).unwrap_or_default();
            self.fire(e, &name, event, args);
        }
    }

    /// The script on this entity's value of a top-level name (for tests and the editor).
    pub fn value(&self, e: Entity, name: &str) -> Option<Value> {
        self.loaded.get(&e).and_then(|l| l.engine.get(name))
    }
}

fn find(w: &World, name: &str) -> Option<Entity> {
    w.find(name)
}

/// The `scripts` system (each frame): loads and reloads script files, fires start, tick, touches, presses, timers and
/// script events, then does what the scripts asked.
/// The debugger's stop points, by script file (the editor's Scripts window sets them; none: nothing recorded).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScriptStops(pub HashMap<String, Vec<u32>>);

/// A script reached a stop point: what it did from there, to step through. The game waits (scripts don't run)
/// until it's taken away (the editor's Continue).
#[derive(Clone, Debug)]
pub struct ScriptPaused {
    pub file: String,
    pub trace: hearth_script::debug::Trace,
}

pub fn system(w: &mut World) {
    if w.resource::<ScriptPaused>().is_some() {
        return;
    }
    let Some(mut s) = w.remove_resource::<Scripts>() else { return };
    let dt = w.resource::<Time>().map(|t| t.delta).unwrap_or(0.0);
    let now = w.resource::<Time>().map(|t| t.elapsed).unwrap_or(0.0);
    // What scripts can see this frame.
    {
        let mut sh = s.shared.borrow_mut();
        sh.now = now;
        sh.places = w.query::<Name>().map(|(e, n)| (n.0.clone(), crate::view::world_matrix(w, e).w_axis.truncate())).collect();
        sh.held = w.resource::<crate::Input>().map(|i| i.held_actions().into_iter().collect()).unwrap_or_default();
        sh.items = w.resource::<Inventory>().map(|i| i.0.clone()).unwrap_or_default();
        sh.fighters = w.resource::<crate::combat::CombatLooks>().map(|l| l.0.clone()).unwrap_or_default();
    }
    // Things sliding along (doors opening).
    if let Some(mut sl) = w.remove_resource::<Slides>() {
        for (e, from, to, t, secs) in &mut sl.0 {
            *t = (*t + dt).min(*secs);
            let k = *t / secs.max(1e-3);
            let k = k * k * (3.0 - 2.0 * k);
            if let Some(tr) = w.get_mut::<Transform>(*e) {
                tr.translation = from.lerp(*to, k);
            }
        }
        sl.0.retain(|(e, _, _, t, secs)| t < secs && w.is_alive(*e));
        if !sl.0.is_empty() {
            w.insert_resource(sl);
        }
    }
    // Load new scripts, reload changed files, drop the ones whose entity or script went.
    let want: Vec<(Entity, String)> = w.query::<Script>().map(|(e, sc)| (e, sc.file.clone())).collect();
    s.loaded.retain(|e, l| want.iter().any(|(x, f)| x == e && *f == l.file));
    for (e, file) in &want {
        if file.is_empty() {
            continue;
        }
        let path = s.folder.join(file);
        let modified = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        let fresh = match s.loaded.get(e) {
            Some(l) => l.modified != modified,
            None => true,
        };
        if !fresh {
            continue;
        }
        let src = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(err) => {
                if !s.loaded.contains_key(e) {
                    s.notes.push(format!("{file}: can't read it ({err})"));
                    // Remembered as tried, so it's not tried every frame; a change to the file tries again.
                    let mut engine = Engine::new(file);
                    game_functions(&mut engine, &s.shared);
                    s.loaded.insert(*e, Loaded { engine, file: file.clone(), modified, started: true });
                }
                continue;
            }
        };
        let shared = s.shared.clone();
        let l = s.loaded.entry(*e).or_insert_with(|| {
            let mut engine = Engine::new(file);
            game_functions(&mut engine, &shared);
            Loaded { engine, file: file.clone(), modified: None, started: false }
        });
        l.modified = modified;
        {
            let mut sh = shared.borrow_mut();
            sh.me = Some(*e);
            sh.my_name = w.get::<Name>(*e).map(|n| n.0.clone()).unwrap_or_default();
        }
        if let Err(err) = l.engine.load(&src) {
            s.notes.push(format!("{err} (the last version that worked keeps running)"));
        }
    }
    // Stop points the editor set.
    let stops = w.resource::<ScriptStops>().cloned().unwrap_or_default();
    for l in s.loaded.values_mut() {
        let want = stops.0.get(&l.file).cloned().unwrap_or_default();
        if l.engine.stops() != want {
            l.engine.set_stops(&want);
        }
    }
    let mut order: Vec<Entity> = s.loaded.keys().copied().collect();
    order.sort();
    let name_of = |w: &World, e: Entity| w.get::<Name>(e).map(|n| n.0.clone()).unwrap_or_default();
    // Start, once each.
    for &e in &order {
        if s.loaded.get(&e).is_some_and(|l| !l.started && l.engine.is_loaded()) {
            if let Some(l) = s.loaded.get_mut(&e) {
                l.started = true;
            }
            s.fire(e, &name_of(w, e), "start", &[]);
        }
    }
    // Presses, touches, the frame and timers.
    let pressed: Vec<String> = w.resource::<crate::Input>().map(|i| i.held_actions().into_iter().filter(|a| i.pressed(a)).collect()).unwrap_or_default();
    let touches = w.resource::<FrameTouches>().map(|t| t.0.clone()).unwrap_or_default();
    for &e in &order {
        let me = name_of(w, e);
        for a in &pressed {
            s.fire(e, &me, "pressed", &[Value::text(a)]);
        }
        for t in &touches {
            let (event, a, b) = match *t {
                hearth_physics::Touch::Started(a, b) => ("touched", a, b),
                hearth_physics::Touch::Stopped(a, b) => ("stopped_touching", a, b),
            };
            let other = if a == e { Some(b) } else if b == e { Some(a) } else { None };
            if let Some(o) = other {
                s.fire(e, &me, event, &[Value::text(&name_of(w, o))]);
            }
        }
        s.fire(e, &me, "tick", &[Value::Num(dt as f64)]);
    }
    let due: Vec<(f64, Entity, String, Vec<Value>)> = {
        let (due, later): (Vec<_>, Vec<_>) = std::mem::take(&mut s.timers).into_iter().partition(|t| t.0 <= now);
        s.timers = later;
        due
    };
    for (_, e, event, args) in due {
        let me = name_of(w, e);
        s.fire(e, &me, &event, &args);
    }
    // Events from elsewhere in the game, and lights going out.
    if let Some(ev) = w.remove_resource::<ScriptEvents>() {
        for (event, args) in ev.0 {
            s.send(w, &event, &args);
        }
    }
    let mut lit = w.remove_resource::<LampsLit>().unwrap_or_default();
    let lamps: Vec<(Entity, bool)> = w.query::<crate::Lamp>().map(|(e, l)| (e, l.intensity > 0.05 && !w.has::<crate::Hidden>(e))).collect();
    for (e, on) in &lamps {
        if lit.0.get(e) == Some(&true) && !on {
            let name = name_of(w, *e);
            s.send(w, "light_died", &[Value::text(&name)]);
        }
    }
    lit.0 = lamps.into_iter().collect();
    w.insert_resource(lit);
    // What the scripts asked for (a script event's handlers can ask for more: a few rounds at most).
    for _ in 0..4 {
        let cmds = std::mem::take(&mut s.shared.borrow_mut().commands);
        if cmds.is_empty() {
            break;
        }
        for c in cmds {
            match c {
                Cmd::Move(name, v, relative) => match find(w, &name).and_then(|e| w.get_mut::<Transform>(e)) {
                    Some(t) => t.translation = if relative { t.translation + v } else { v },
                    None => s.notes.push(format!("a script moved \"{name}\", but nothing has that name")),
                },
                Cmd::Push(name, v) => match find(w, &name) {
                    Some(e) => {
                        if w.resource::<Pushes>().is_none() {
                            w.insert_resource(Pushes::default());
                        }
                        if let Some(p) = w.resource_mut::<Pushes>() {
                            p.0.push((e, v));
                        }
                    }
                    None => s.notes.push(format!("push: there's nothing called \"{name}\"")),
                },
                Cmd::Turn(name, deg) => {
                    if let Some(t) = find(w, &name).and_then(|e| w.get_mut::<Transform>(e)) {
                        t.rotation = Quat::from_rotation_z(deg.to_radians());
                    }
                }
                Cmd::Hide(name, hide) => match find(w, &name) {
                    Some(e) if hide => w.insert(e, crate::Hidden),
                    Some(e) => {
                        w.remove::<crate::Hidden>(e);
                    }
                    None => s.notes.push(format!("a script hid or showed \"{name}\", but nothing has that name")),
                },
                Cmd::Destroy(name) => {
                    if let Some(e) = find(w, &name) {
                        w.despawn(e);
                    }
                }
                Cmd::Console(line) => {
                    let answer = crate::console::run(w, &line);
                    if !answer.is_empty() {
                        s.notes.push(answer);
                    }
                }
                Cmd::Send(event, args) => s.send(w, &event, &args),
                Cmd::After(at, e, event, args) => s.timers.push((at, e, event, args)),
                Cmd::Play(sound, at) => hearth_audio::events::play_later(w, &sound, at),
                Cmd::Slide(name, up, secs, sound) => match find(w, &name) {
                    Some(e) => {
                        let from = w.get::<Transform>(e).map(|t| t.translation).unwrap_or_default();
                        if !sound.is_empty() {
                            let at = crate::view::world_matrix(w, e).w_axis.truncate();
                            hearth_audio::events::play_later(w, &sound, at);
                        }
                        let mut sl = w.remove_resource::<Slides>().unwrap_or_default();
                        sl.0.retain(|x| x.0 != e);
                        sl.0.push((e, from, from + Vec3::Z * up, 0.0, secs));
                        w.insert_resource(sl);
                    }
                    None => s.notes.push(format!("a script opened or closed \"{name}\", but nothing has that name")),
                },
                Cmd::Give(item, by) => {
                    let mut inv = w.remove_resource::<Inventory>().unwrap_or_default();
                    let n = inv.0.entry(item).or_insert(0);
                    *n = (*n + by).max(0);
                    w.insert_resource(inv);
                }
                Cmd::GoTo(level) => w.insert_resource(NextLevel(level)),
                Cmd::Shift => w.insert_resource(ShiftRooms),
                Cmd::Ran(file, block) => w.insert_resource(ScriptTrace { file, block, at: now }),
                Cmd::Fight(who, order) => match w.resource_mut::<crate::combat::CombatOrders>() {
                    Some(o) => o.0.push((who, order)),
                    None => w.insert_resource(crate::combat::CombatOrders(vec![(who, order)])),
                },
            }
        }
    }
    // What scripts said: shown as subtitles for a moment.
    let last = s.said.pop();
    s.said.clear();
    if let Some(text) = last {
        let until = now + 2.5 + text.chars().count() as f64 * 0.05;
        w.insert_resource(Spoken { text, until });
    }
    // A stop point reached: the game waits for the editor.
    let mut paused = None;
    for &e in &order {
        if let Some(l) = s.loaded.get_mut(&e) {
            if let Some(trace) = l.engine.take_paused() {
                paused.get_or_insert(ScriptPaused { file: l.file.clone(), trace });
            }
        }
    }
    if let Some(p) = paused {
        w.insert_resource(p);
    }
    w.update_transforms();
    w.insert_resource(s);
}

/// Makes a fighting order from a name (Lua and Hearth Script map their words to these).
type OrderOf = fn(String) -> hearth_ability::Order;
