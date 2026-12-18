//! Fighting in the game (hearth-ability on entities): put a `Combatant` on a character and it gets the abilities,
//! attributes and combo the project's abilities file (`abilities.json`) gives it. Each frame its hurt boxes follow
//! it, its weapon follows the part it's held in (`weapon_on`, a hand or the sword), its combo follows its Animator's
//! clip (a move that starts plays its clip), the actions in `controls` press its combo, and every fight event goes
//! to Hearth Script, Lua and the rest of the game (`World::read::<Event>`).
//!
//! Scripts can ask for things by the fighter's name:
//! - Hearth Script: `use_ability(who, ability)`, `press(who, action)`, `apply_effect(who, effect)`,
//!   `remove_effect(who, effect)`, `add_tag(who, tag)`, `remove_tag(who, tag)`, `set_attribute(who, name, value)`,
//!   and read `attribute(who, name)`, `has_tag(who, tag)`, `cooldown(who, ability)`, `is_down(who)`.
//! - Lua: `Ability.Start(id, name)`, `Ability.Press(id, action)`, `Ability.Apply(id, effect)`,
//!   `Ability.Remove(id, effect)`, `Ability.AddTag(id, tag)`, `Ability.RemoveTag(id, tag)`,
//!   `Ability.SetAttribute(id, name, value)`, `Ability.Attribute(id, name)`, `Ability.HasTag(id, tag)`,
//!   `Ability.Cooldown(id, ability)`, `Ability.IsDown(id)`; and `OnEvent(self, name, …)` hears every fight event.
//!
//! The abilities file reloads when it's saved; a broken one is a note and the last good one keeps going.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::time::SystemTime;

use glam::{Quat, Vec3};
use hearth_ability::{hook, Arena, Book, Event, HookValue, HurtVolume, Look, Order, Volume};
use hearth_world::{Entity, Name, Time, World};
use serde::{Deserialize, Serialize};

/// A fighter. Saved in levels.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Combatant {
    /// The abilities it has (by name, from the abilities file).
    pub abilities: Vec<String>,
    /// 0: on no team (everyone can hurt it).
    pub team: u32,
    /// Its combo (by name; empty: none).
    pub combo: String,
    pub hurtboxes: Vec<HurtVolume>,
    /// The weapon's hit boxes, from `weapon_on` (or from the fighter).
    pub weapon: Vec<Volume>,
    /// The part the weapon is held in, by name (a hand bone, the sword); empty: the fighter itself.
    pub weapon_on: String,
    /// Actions that press its combo (`light`, `heavy`): the player's fighter. Empty: scripts and AI press it.
    pub controls: Vec<String>,
}

impl Default for Combatant {
    fn default() -> Combatant {
        Combatant { abilities: Vec::new(), team: 1, combo: String::new(), hurtboxes: hearth_ability::examples::body(), weapon: Vec::new(), weapon_on: String::new(), controls: Vec::new() }
    }
}

/// Every fight in the game (a world resource).
pub struct Combat {
    /// The abilities file.
    pub file: PathBuf,
    pub arena: Arena,
    /// What went wrong (a broken abilities file, an order for someone who isn't a fighter), newest last.
    pub notes: Vec<String>,
    ids: HashMap<Entity, u64>,
    /// The file's time when it was last read (None: not read yet).
    modified: Option<Option<SystemTime>>,
    /// A book given by `use_book`: the file isn't read.
    fixed: bool,
}

impl Default for Combat {
    fn default() -> Combat {
        Combat { file: PathBuf::from("abilities.json"), arena: Arena::new(Book::default()), notes: Vec::new(), ids: HashMap::new(), modified: None, fixed: false }
    }
}

impl Combat {
    /// The fighter on an entity.
    pub fn fighter(&self, e: Entity) -> Option<&hearth_ability::Fighter> {
        self.ids.get(&e).and_then(|id| self.arena.fighter(*id))
    }

    /// Uses a fresh book now (tests, the editor) instead of the file.
    pub fn use_book(&mut self, book: Book) {
        self.arena = Arena::new(book);
        self.ids.clear();
        self.fixed = true;
    }
}

/// What scripts asked of fighters this frame, by name (carried out at the next fight step).
#[derive(Clone, Debug, Default)]
pub struct CombatOrders(pub Vec<(String, Order)>);

/// What scripts see of each fighter this frame, by name.
#[derive(Clone, Debug, Default)]
pub struct CombatLooks(pub BTreeMap<String, Look>);

fn id_of(e: Entity) -> u64 {
    e.index as u64 | (e.generation as u64) << 32
}

fn name_of(w: &World, e: Entity) -> String {
    w.get::<Name>(e).map(|n| n.0.clone()).unwrap_or_else(|| format!("fighter {}", e.index))
}

/// The `fighting` system (Game::new adds it after animation).
pub fn system(w: &mut World) {
    let Some(mut c) = w.remove_resource::<Combat>() else { return };
    let dt = w.resource::<Time>().map(|t| t.delta).unwrap_or(0.0);
    // The abilities file, read again when it changes.
    if !c.fixed {
        let modified = std::fs::metadata(&c.file).and_then(|m| m.modified()).ok();
        if c.modified != Some(modified) {
            c.modified = Some(modified);
            match Book::load(&c.file) {
                Ok(book) => {
                    for p in book.problems() {
                        c.notes.push(format!("{}: {p}", c.file.display()));
                    }
                    c.arena = Arena::new(book);
                    c.ids.clear();
                }
                Err(e) => c.notes.push(format!("{e} (the last abilities that worked are kept)")),
            }
        }
    }
    // Fighters that went.
    let want: Vec<(Entity, Combatant)> = w.query::<Combatant>().map(|(e, k)| (e, k.clone())).collect();
    let gone: Vec<Entity> = c.ids.keys().copied().filter(|e| !want.iter().any(|(x, _)| x == e)).collect();
    for e in gone {
        if let Some(id) = c.ids.remove(&e) {
            c.arena.remove(id);
        }
    }
    let input = w.resource::<crate::Input>();
    let pressed: Vec<String> = want.iter().flat_map(|(_, k)| k.controls.iter()).filter(|a| input.is_some_and(|i| i.pressed(a))).cloned().collect();
    // New fighters, and where every fighter and weapon is now.
    for (e, k) in &want {
        let id = id_of(*e);
        if !c.ids.contains_key(e) {
            let refs: Vec<&str> = k.abilities.iter().map(|s| s.as_str()).collect();
            c.arena.add_with_id(id, &name_of(w, *e), k.team, &refs, &k.combo);
            c.ids.insert(*e, id);
        }
        let (_, rotation, position) = crate::view::world_matrix(w, *e).to_scale_rotation_translation();
        let weapon = if k.weapon_on.is_empty() {
            k.weapon.clone()
        } else {
            match w.find(&k.weapon_on) {
                // The weapon's shapes held where the part is, said from the fighter.
                Some(part) => {
                    let (_, pr, pp) = crate::view::world_matrix(w, part).to_scale_rotation_translation();
                    let inv = rotation.inverse();
                    k.weapon.iter().map(|v| Volume { shape: v.shape, offset: inv * (pp + pr * v.offset - position), rotation: (inv * pr * v.rotation).normalize() }).collect()
                }
                None => k.weapon.clone(),
            }
        };
        let clip_time = {
            let book = &c.arena.book;
            let f = c.arena.fighter(id);
            let clip = f.and_then(|f| book.combo(&f.combo).and_then(|d| f.runner.current(d))).map(|m| m.clip.clone());
            match (clip, w.get::<crate::Animator>(*e)) {
                (Some(clip), Some(a)) if !clip.is_empty() && a.clip == clip => Some(a.time),
                _ => None,
            }
        };
        if let Some(f) = c.arena.fighter_mut(id) {
            f.position = position;
            f.rotation = rotation;
            f.team = k.team;
            f.hurtboxes = k.hurtboxes.clone();
            f.weapon = weapon;
            f.clip_time = clip_time;
            if !k.controls.is_empty() {
                for a in pressed.iter().filter(|a| k.controls.contains(a)) {
                    f.runner.press(a);
                }
            }
        }
    }
    // What scripts asked for.
    if let Some(orders) = w.remove_resource::<CombatOrders>() {
        for (who, order) in orders.0 {
            match c.arena.by_name(&who) {
                Some(id) => {
                    if let Err(why) = hearth_ability::hooks::carry_out(&mut c.arena, id, &order) {
                        c.notes.push(format!("{who}: {why}"));
                    }
                }
                None => c.notes.push(format!("{who} isn't a fighter (give it a Combatant)")),
            }
        }
    }
    c.arena.step(dt);
    let events = c.arena.take_events();
    let by_id: HashMap<u64, Entity> = c.ids.iter().map(|(e, id)| (*id, *e)).collect();
    // A move that started plays its clip.
    for ev in &events {
        if let Event::Combo { actor, combo, step } = ev {
            let clip = c.arena.book.combo(combo).and_then(|d| d.moves.iter().find(|m| &m.name == step)).map(|m| m.clip.clone()).unwrap_or_default();
            if let (Some(e), false) = (by_id.get(actor), clip.is_empty()) {
                if let Some(a) = w.get_mut::<crate::Animator>(*e) {
                    a.crossfade(&clip, 0.06);
                    a.looping = false;
                    a.playing = true;
                }
            }
        }
    }
    // Scripts hear it.
    let names: HashMap<u64, String> = by_id.iter().map(|(id, e)| (*id, name_of(w, *e))).collect();
    let mut to_scripts = Vec::new();
    let mut to_lua = Vec::new();
    for ev in &events {
        let (name, values) = hook(ev);
        let mut sv = Vec::new();
        let mut lv = Vec::new();
        for v in values {
            match v {
                HookValue::Actor(id) => {
                    let n = names.get(&id).cloned().unwrap_or_default();
                    lv.push(id.to_string());
                    sv.push(hearth_script::Value::text(&n));
                }
                HookValue::Text(t) => {
                    lv.push(t.clone());
                    sv.push(hearth_script::Value::text(&t));
                }
                HookValue::Num(x) => {
                    lv.push(format!("{x}"));
                    sv.push(hearth_script::Value::Num(x));
                }
                HookValue::Bool(b) => {
                    lv.push(b.to_string());
                    sv.push(hearth_script::Value::Bool(b));
                }
                HookValue::Nothing => {
                    lv.push(String::new());
                    sv.push(hearth_script::Value::Nil);
                }
            }
        }
        to_scripts.push((name.to_string(), sv));
        to_lua.push((name.to_string(), lv));
    }
    if !to_scripts.is_empty() {
        match w.resource_mut::<crate::scripting::ScriptEvents>() {
            Some(se) => se.0.extend(to_scripts),
            None => w.insert_resource(crate::scripting::ScriptEvents(to_scripts)),
        }
        match w.resource_mut::<crate::lua::LuaEvents>() {
            Some(le) => le.0.extend(to_lua),
            None => w.insert_resource(crate::lua::LuaEvents(to_lua)),
        }
    }
    // What scripts see next frame.
    let looks: BTreeMap<String, Look> = c.arena.fighters.iter().map(|f| (f.name.clone(), Look::of(&f.system))).collect();
    w.insert_resource(CombatLooks(looks));
    for ev in events {
        w.send(ev);
    }
    if c.notes.len() > 200 {
        let extra = c.notes.len() - 200;
        c.notes.drain(..extra);
    }
    w.insert_resource(c);
}

/// Where a fighter's hurt boxes and (while it swings) its weapon are, for the debug view: (centre, radius, hurting).
pub fn debug_shapes(w: &World) -> Vec<(Vec3, f32, bool)> {
    let Some(c) = w.resource::<Combat>() else { return Vec::new() };
    let mut out = Vec::new();
    for f in &c.arena.fighters {
        out.extend(f.hurtboxes_now().iter().map(|h| (h.shape.center, h.shape.shape.bounding_radius(), false)));
        if f.runner.is_open(hearth_ability::combo::HIT) {
            out.extend(f.weapon_now().iter().map(|p| (p.center, p.shape.bounding_radius(), true)));
        }
    }
    out
}

/// A fighter's facing, for tools: the way it looks (+Y turned by its rotation).
pub fn facing(rotation: Quat) -> Vec3 {
    rotation * Vec3::Y
}
