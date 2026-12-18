//! Abilities and the fighter that uses them. An ability (a light slash, a fireball, a dodge, a rifle shot) has a
//! cost in attributes (stamina, mana, ammo), a cooldown, tags it needs and tags that block it, tags it gives while
//! it runs, abilities it cancels, effects it puts on its user and effects it puts on what its hit boxes hit.
//!
//! Every refusal says why in plain words ("Fireball is cooling down (1.2 s left)", "not enough stamina (5 of 20)").

use std::collections::BTreeMap;
use std::path::Path;

use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::attributes::{AttributeDef, Attributes, ModOp, Modifier};
use crate::combo::ComboDef;
use crate::effects::{ActiveEffect, EffectDef, Lasts, Stacking};
use crate::tags::{Tag, TagQuery, TagSet};
use crate::ActorId;

/// The tag a fighter gets when its health (`Book::death_attribute`) reaches 0.
pub const DEAD: &str = "State.Dead";

/// What an ability takes to use.
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Cost {
    pub attribute: String,
    pub amount: f32,
}

/// An ability, as written in the abilities file.
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AbilityDef {
    pub name: String,
    /// What it is (`Ability.Attack.Light`), for cancelling and blocking.
    pub tags: Vec<Tag>,
    pub cost: Vec<Cost>,
    /// Seconds before it can be used again.
    pub cooldown: f32,
    /// What its user must (and mustn't) have.
    pub require: TagQuery,
    /// Seconds it runs (0: it's done at once).
    pub active_for: f32,
    /// Tags its user has while it runs (`State.Attacking`).
    pub grant_tags: Vec<Tag>,
    /// Starting it cancels the user's running abilities with these tags (a dodge cancels `Ability.Attack`).
    pub cancels: Vec<Tag>,
    /// It can't start while one of the user's running abilities has one of these tags.
    pub blocked_by: Vec<Tag>,
    /// Effects put on its user when it starts.
    pub self_effects: Vec<String>,
    /// Effects put on its user when it ends without being cut short (a reload fills the magazine at its end).
    pub end_effects: Vec<String>,
    /// Effects put on what its hit boxes (or its shot) hit.
    pub hit_effects: Vec<String>,
    /// An attribute of the user that scales what its hits do (`attack_power`, 1 = as written; empty: as written).
    pub scale_by: String,
}

/// Everything a game's fighting is made of: the abilities file (`abilities.json` in the project).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Book {
    pub attributes: Vec<AttributeDef>,
    pub effects: Vec<EffectDef>,
    pub abilities: Vec<AbilityDef>,
    pub combos: Vec<ComboDef>,
    /// The attribute whose reaching 0 means down (`health`).
    pub death_attribute: String,
    /// The attribute that softens damage (`armor`: damage × 100 / (100 + armor)); empty: none.
    pub armor_attribute: String,
}

impl Default for Book {
    fn default() -> Book {
        Book { attributes: Vec::new(), effects: Vec::new(), abilities: Vec::new(), combos: Vec::new(), death_attribute: "health".into(), armor_attribute: "armor".into() }
    }
}

impl Book {
    pub fn effect(&self, name: &str) -> Option<&EffectDef> {
        self.effects.iter().find(|e| e.name == name)
    }

    pub fn ability(&self, name: &str) -> Option<&AbilityDef> {
        self.abilities.iter().find(|a| a.name == name)
    }

    pub fn combo(&self, name: &str) -> Option<&ComboDef> {
        self.combos.iter().find(|c| c.name == name)
    }

    /// Reads an abilities file (its backup if the file is broken). No file: an empty book.
    pub fn load(path: &Path) -> Result<Book, String> {
        match hearth_save::load(path) {
            hearth_save::Loaded::Missing => Ok(Book::default()),
            hearth_save::Loaded::Good(v) | hearth_save::Loaded::FromBackup(v) => serde_json::from_value(v).map_err(|e| format!("{}: {e}", path.display())),
            hearth_save::Loaded::Broken(why) => Err(why),
        }
    }

    /// Saves it (atomically, with a backup; never over a file that couldn't be read).
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let v = serde_json::to_value(self).map_err(|e| e.to_string())?;
        hearth_save::save_whole(path, &v, false)
    }

    /// What's wrong in it, in plain words (names that point at nothing, moves that lead nowhere).
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        let attr = |n: &str| self.attributes.iter().any(|a| a.name == n);
        for a in &self.abilities {
            for e in a.self_effects.iter().chain(&a.end_effects).chain(&a.hit_effects) {
                if self.effect(e).is_none() {
                    out.push(format!("{}: there's no effect called \"{e}\"", a.name));
                }
            }
            for c in &a.cost {
                if !attr(&c.attribute) {
                    out.push(format!("{}: it costs {}, which isn't an attribute", a.name, c.attribute));
                }
            }
            if !a.scale_by.is_empty() && !attr(&a.scale_by) {
                out.push(format!("{}: it's scaled by {}, which isn't an attribute", a.name, a.scale_by));
            }
        }
        for e in &self.effects {
            for m in &e.modifiers {
                if !attr(&m.attribute) {
                    out.push(format!("{}: it changes {}, which isn't an attribute", e.name, m.attribute));
                }
            }
        }
        for a in &self.attributes {
            if !a.max_from.is_empty() && !attr(&a.max_from) {
                out.push(format!("{}: its top is {}, which isn't an attribute", a.name, a.max_from));
            }
        }
        for c in &self.combos {
            out.extend(c.problems(self));
        }
        let mut seen = std::collections::HashSet::new();
        for n in self.abilities.iter().map(|a| &a.name).chain(self.effects.iter().map(|e| &e.name)) {
            if !seen.insert(n) {
                out.push(format!("two things are called \"{n}\""));
            }
        }
        out
    }
}

/// What happened in a fight (for sounds, the HUD, scripts and the editor).
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Started { actor: ActorId, ability: String },
    Refused { actor: ActorId, ability: String, why: String },
    Ended { actor: ActorId, ability: String, cancelled: bool },
    CooldownReady { actor: ActorId, ability: String },
    EffectOn { actor: ActorId, effect: String, source: Option<ActorId>, stacks: u32 },
    EffectOff { actor: ActorId, effect: String },
    Changed { actor: ActorId, attribute: String, by: f32, now: f32, source: Option<ActorId> },
    Died { actor: ActorId, by: Option<ActorId> },
    Hit { attacker: ActorId, target: ActorId, ability: String, part: String, point: Vec3 },
    /// A combo moved on to this step.
    Combo { actor: ActorId, combo: String, step: String },
    /// An animation window opened (`begin`) or closed (`hit`, `combo`, or any the clip names).
    Window { actor: ActorId, name: String, begin: bool },
}

/// One fighter's abilities, attributes, tags and effects.
#[derive(Clone, Debug, Default)]
pub struct AbilitySystem {
    pub id: ActorId,
    pub attributes: Attributes,
    pub tags: TagSet,
    /// The abilities it has been given.
    pub abilities: Vec<String>,
    pub effects: Vec<ActiveEffect>,
    /// Ability → (seconds left, seconds in all).
    pub cooldowns: BTreeMap<String, (f32, f32)>,
    /// Running abilities and their seconds left.
    pub running: Vec<(String, f32)>,
    /// What happened since the events were last taken.
    pub events: Vec<Event>,
    down: bool,
}

impl AbilitySystem {
    pub fn new(id: ActorId, book: &Book) -> AbilitySystem {
        AbilitySystem { id, attributes: Attributes::new(&book.attributes), ..AbilitySystem::default() }
    }

    /// Gives it an ability.
    pub fn grant(&mut self, ability: &str) {
        if !self.abilities.iter().any(|a| a == ability) {
            self.abilities.push(ability.to_string());
        }
    }

    pub fn is_down(&self) -> bool {
        self.down
    }

    /// Seconds left on an ability's cooldown (0: ready).
    pub fn cooldown_left(&self, ability: &str) -> f32 {
        self.cooldowns.get(ability).map(|c| c.0).unwrap_or(0.0)
    }

    pub fn is_running(&self, ability: &str) -> bool {
        self.running.iter().any(|(a, _)| a == ability)
    }

    /// Takes the events that happened since last time.
    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    fn lasting(&self, book: &Book) -> Vec<(Modifier, u32)> {
        let mut out = Vec::new();
        for a in &self.effects {
            if let Some(def) = book.effect(&a.effect) {
                if !def.changes_base() {
                    out.extend(def.modifiers.iter().map(|m| (m.clone(), a.stacks)));
                }
            }
        }
        out
    }

    /// Works the current values out again (after effects came or went).
    pub fn refresh(&mut self, book: &Book) {
        let lasting = self.lasting(book);
        let refs: Vec<(&Modifier, u32)> = lasting.iter().map(|(m, n)| (m, *n)).collect();
        self.attributes.recompute(&refs);
        self.check_down(book, None);
    }

    fn change(&mut self, book: &Book, m: &Modifier, scale: f32, source: Option<ActorId>) {
        let lasting = self.lasting(book);
        let refs: Vec<(&Modifier, u32)> = lasting.iter().map(|(m, n)| (m, *n)).collect();
        let by = self.attributes.change_base(m, scale, &refs);
        if by != 0.0 {
            self.events.push(Event::Changed { actor: self.id, attribute: m.attribute.clone(), by, now: self.attributes.get(&m.attribute), source });
        }
        self.check_down(book, source);
    }

    fn check_down(&mut self, book: &Book, by: Option<ActorId>) {
        if book.death_attribute.is_empty() || !self.attributes.has(&book.death_attribute) {
            return;
        }
        let alive = self.attributes.get(&book.death_attribute) > 0.0;
        if !alive && !self.down {
            self.down = true;
            self.tags.add(&Tag::new(DEAD));
            let running: Vec<String> = self.running.iter().map(|(a, _)| a.clone()).collect();
            for a in running {
                self.end(book, &a, true);
            }
            self.events.push(Event::Died { actor: self.id, by });
        } else if alive && self.down {
            self.down = false;
            self.tags.clear(&Tag::new(DEAD));
        }
    }

    /// Whether the ability can start now, and why not.
    pub fn can_start<'b>(&self, book: &'b Book, name: &str) -> Result<&'b AbilityDef, String> {
        let def = book.ability(name).ok_or_else(|| format!("there's no ability called \"{name}\""))?;
        if !self.abilities.iter().any(|a| a == name) {
            return Err(format!("{name} hasn't been given to this fighter"));
        }
        if self.down {
            return Err(format!("{name}: this fighter is down"));
        }
        let left = self.cooldown_left(name);
        if left > 0.0 {
            return Err(format!("{name} is cooling down ({left:.1} s left)"));
        }
        if let Some(why) = def.require.why_not(&self.tags) {
            return Err(format!("{name} {why}"));
        }
        for (other, _) in &self.running {
            if let Some(o) = book.ability(other) {
                if o.tags.iter().any(|t| def.blocked_by.iter().any(|b| t.is(b))) && !o.tags.iter().any(|t| def.cancels.iter().any(|c| t.is(c))) {
                    return Err(format!("{name} can't start while {other} is going"));
                }
            }
        }
        for c in &def.cost {
            let have = self.attributes.get(&c.attribute);
            if have < c.amount {
                return Err(format!("not enough {} for {name} ({} of {})", c.attribute, trim(have), trim(c.amount)));
            }
        }
        Ok(def)
    }

    /// Starts an ability (pays its cost, starts its cooldown). A refusal is also an event.
    pub fn try_start(&mut self, book: &Book, name: &str) -> Result<(), String> {
        let def = match self.can_start(book, name) {
            Ok(d) => d.clone(),
            Err(why) => {
                self.events.push(Event::Refused { actor: self.id, ability: name.to_string(), why: why.clone() });
                return Err(why);
            }
        };
        // What it cancels.
        let cancel: Vec<String> = self
            .running
            .iter()
            .filter(|(a, _)| book.ability(a).is_some_and(|o| o.tags.iter().any(|t| def.cancels.iter().any(|c| t.is(c)))))
            .map(|(a, _)| a.clone())
            .collect();
        for a in cancel {
            self.end(book, &a, true);
        }
        for c in &def.cost {
            self.change(book, &Modifier { attribute: c.attribute.clone(), op: ModOp::Add, value: -c.amount }, 1.0, Some(self.id));
        }
        if def.cooldown > 0.0 {
            self.cooldowns.insert(def.name.clone(), (def.cooldown, def.cooldown));
        }
        self.events.push(Event::Started { actor: self.id, ability: def.name.clone() });
        if def.active_for > 0.0 {
            for t in &def.grant_tags {
                self.tags.add(t);
            }
            self.running.push((def.name.clone(), def.active_for));
        }
        for e in &def.self_effects {
            let _ = self.apply(book, e, Some(self.id), 1.0);
        }
        Ok(())
    }

    /// Ends a running ability (cancelled: cut short).
    pub fn end(&mut self, book: &Book, name: &str, cancelled: bool) {
        let Some(k) = self.running.iter().position(|(a, _)| a == name) else { return };
        self.running.remove(k);
        if let Some(def) = book.ability(name) {
            for t in &def.grant_tags {
                self.tags.remove(t);
            }
        }
        self.events.push(Event::Ended { actor: self.id, ability: name.to_string(), cancelled });
        if !cancelled {
            if let Some(def) = book.ability(name) {
                for e in &def.end_effects {
                    let _ = self.apply(book, e, Some(self.id), 1.0);
                }
            }
        }
    }

    /// The scale its hits get (`scale_by`), 1 when it has none.
    pub fn hit_scale(&self, def: &AbilityDef) -> f32 {
        if def.scale_by.is_empty() || !self.attributes.has(&def.scale_by) {
            1.0
        } else {
            self.attributes.get(&def.scale_by)
        }
    }

    /// Puts an effect on it. `scale` multiplies what its added amounts do (a weak spot, a charged hit).
    pub fn apply(&mut self, book: &Book, name: &str, source: Option<ActorId>, scale: f32) -> Result<(), String> {
        let def = book.effect(name).ok_or_else(|| format!("there's no effect called \"{name}\""))?.clone();
        if let Some(why) = def.require.why_not(&self.tags) {
            return Err(format!("{name} didn't land: {why}"));
        }
        if !def.removes.is_empty() {
            let gone: Vec<usize> = (0..self.effects.len())
                .rev()
                .filter(|&k| book.effect(&self.effects[k].effect).is_some_and(|d| d.grant_tags.iter().any(|t| def.removes.iter().any(|r| t.is(r)))))
                .collect();
            for k in gone {
                self.remove_at(book, k);
            }
        }
        match def.lasts {
            Lasts::Instant => {
                for m in &def.modifiers {
                    let mut s = scale;
                    // Armor softens damage to health.
                    if m.attribute == book.death_attribute && m.op == ModOp::Add && m.value < 0.0 && !book.armor_attribute.is_empty() && self.attributes.has(&book.armor_attribute) {
                        s *= 100.0 / (100.0 + self.attributes.get(&book.armor_attribute).max(0.0));
                    }
                    self.change(book, m, s, source);
                }
                self.events.push(Event::EffectOn { actor: self.id, effect: def.name.clone(), source, stacks: 1 });
            }
            Lasts::Seconds(_) | Lasts::Forever => {
                let left = match def.lasts {
                    Lasts::Seconds(s) => s,
                    _ => f32::INFINITY,
                };
                let same = self.effects.iter().position(|a| a.effect == def.name);
                let stacks = match (same, def.stacking) {
                    (Some(k), Stacking::Refresh) => {
                        self.effects[k].left = left;
                        self.effects[k].source = source;
                        self.effects[k].stacks
                    }
                    (Some(k), Stacking::Stack) => {
                        let a = &mut self.effects[k];
                        a.stacks = (a.stacks + 1).min(def.max_stacks.max(1));
                        a.left = left;
                        a.stacks
                    }
                    _ => {
                        self.effects.push(ActiveEffect { effect: def.name.clone(), left, next_period: def.period, stacks: 1, source, scale });
                        for t in &def.grant_tags {
                            self.tags.add(t);
                        }
                        1
                    }
                };
                self.events.push(Event::EffectOn { actor: self.id, effect: def.name.clone(), source, stacks });
                self.refresh(book);
            }
        }
        Ok(())
    }

    fn remove_at(&mut self, book: &Book, k: usize) {
        let a = self.effects.remove(k);
        if let Some(def) = book.effect(&a.effect) {
            for t in &def.grant_tags {
                self.tags.remove(t);
            }
        }
        self.events.push(Event::EffectOff { actor: self.id, effect: a.effect });
    }

    /// Takes an effect off (every copy of it).
    pub fn remove(&mut self, book: &Book, name: &str) {
        while let Some(k) = self.effects.iter().position(|a| a.effect == name) {
            self.remove_at(book, k);
        }
        self.refresh(book);
    }

    /// Moves time on: cooldowns, running abilities, lasting and periodic effects.
    pub fn tick(&mut self, book: &Book, dt: f32) {
        let mut ready = Vec::new();
        for (name, (left, _)) in self.cooldowns.iter_mut() {
            *left -= dt;
            if *left <= 0.0 {
                ready.push(name.clone());
            }
        }
        for name in ready {
            self.cooldowns.remove(&name);
            self.events.push(Event::CooldownReady { actor: self.id, ability: name });
        }
        let mut done = Vec::new();
        for (name, left) in &mut self.running {
            *left -= dt;
            if *left <= 0.0 {
                done.push(name.clone());
            }
        }
        for name in done {
            self.end(book, &name, false);
        }
        // Periodic changes (a little slack so the last one at the very end still lands).
        let mut changes: Vec<(Modifier, f32, Option<ActorId>)> = Vec::new();
        for a in &mut self.effects {
            a.left -= dt;
            let Some(def) = book.effect(&a.effect) else { continue };
            if def.period <= 0.0 || def.lasts == Lasts::Instant {
                continue;
            }
            a.next_period -= dt;
            while a.next_period <= 1e-3 && a.left > -1e-3 {
                for m in &def.modifiers {
                    changes.push((m.clone(), a.scale * a.stacks as f32, a.source));
                }
                a.next_period += def.period;
            }
        }
        for (m, s, src) in changes {
            self.change(book, &m, s, src);
        }
        let mut k = self.effects.len();
        let mut any = false;
        while k > 0 {
            k -= 1;
            if self.effects[k].left <= 1e-3 && self.effects[k].left.is_finite() {
                self.remove_at(book, k);
                any = true;
            }
        }
        if any {
            self.refresh(book);
        }
    }
}

/// 12.0 → "12", 2.5 → "2.5".
fn trim(v: f32) -> String {
    if (v - v.round()).abs() < 1e-4 {
        format!("{}", v.round() as i64)
    } else {
        format!("{v:.1}")
    }
}
