//! A fight: fighters with their abilities, hurt boxes, weapons and combos, moved on a step at a time. The game
//! keeps one (fighters are its entities), the editor's "Try it" runs one with a training dummy, and the tests run
//! whole fights in one.
//!
//! Each step: combos move on (by their own clock or the animation's), a move that starts uses its ability (a
//! refusal stops the combo), weapons hurt while their move's `hit` window is open, each swing hits each fighter once
//! on its best hurt box, and the ability's hit effects land, scaled by the hurt box and the attacker.

use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

use crate::ability::{AbilitySystem, Book, Event};
use crate::combo::{ComboEvent, ComboRunner, HIT};
use crate::hitbox::{raycast, resolve, Hit, HitMemory, Hitbox, Hurtbox, Placed, Volume};
use crate::tags::Tag;
use crate::ActorId;

/// Being hit with this stops a fighter's combo (a stagger).
pub const STAGGERED: &str = "State.Staggered";

/// Where a fighter can be hurt, and how much more it takes there.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HurtVolume {
    pub part: String,
    pub multiplier: f32,
    pub volume: Volume,
}

impl Default for HurtVolume {
    fn default() -> HurtVolume {
        HurtVolume { part: "body".into(), multiplier: 1.0, volume: Volume::default() }
    }
}

/// One fighter in a fight.
#[derive(Clone, Debug)]
pub struct Fighter {
    pub name: String,
    pub system: AbilitySystem,
    /// 0: on no team.
    pub team: u32,
    pub position: Vec3,
    pub rotation: Quat,
    pub hurtboxes: Vec<HurtVolume>,
    /// The weapon's hit boxes (from the fighter).
    pub weapon: Vec<Volume>,
    /// Its combo (by name, from the book).
    pub combo: String,
    pub runner: ComboRunner,
    /// The animation's time in the move's clip (the game sets it before a step; None: the combo's own clock).
    pub clip_time: Option<f32>,
    /// The swing under way.
    pub swing: u64,
    last_weapon: Vec<Placed>,
}

impl Fighter {
    pub fn id(&self) -> ActorId {
        self.system.id
    }

    /// The ability of the move under way.
    pub fn move_ability(&self, book: &Book) -> Option<String> {
        let def = book.combo(&self.combo)?;
        self.runner.current(def).map(|m| m.ability.clone())
    }

    /// Its hurt boxes where it stands now.
    pub fn hurtboxes_now(&self) -> Vec<Hurtbox> {
        self.hurtboxes
            .iter()
            .map(|h| Hurtbox { owner: self.id(), team: self.team, part: h.part.clone(), multiplier: h.multiplier, shape: h.volume.place(self.position, self.rotation) })
            .collect()
    }

    /// Its weapon's hit boxes where they are now.
    pub fn weapon_now(&self) -> Vec<Placed> {
        self.weapon.iter().map(|v| v.place(self.position, self.rotation)).collect()
    }
}

/// A fight.
#[derive(Clone, Debug, Default)]
pub struct Arena {
    pub book: Book,
    pub fighters: Vec<Fighter>,
    pub memory: HitMemory,
    /// Team mates hurt each other.
    pub friendly_fire: bool,
    /// What happened (taken by the game each frame).
    pub events: Vec<Event>,
    /// The hits of the last step.
    pub hits: Vec<Hit>,
    next_id: ActorId,
    next_swing: u64,
}

impl Arena {
    pub fn new(book: Book) -> Arena {
        Arena { book, next_id: 1, next_swing: 1, ..Arena::default() }
    }

    /// Adds a fighter with these abilities; returns its id.
    pub fn add(&mut self, name: &str, team: u32, abilities: &[&str], combo: &str) -> ActorId {
        self.next_id = self.next_id.max(1);
        let id = self.next_id;
        self.next_id += 1;
        self.add_with_id(id, name, team, abilities, combo);
        id
    }

    /// Adds a fighter under an id the game chose (its entity).
    pub fn add_with_id(&mut self, id: ActorId, name: &str, team: u32, abilities: &[&str], combo: &str) {
        self.fighters.retain(|f| f.id() != id);
        let mut system = AbilitySystem::new(id, &self.book);
        for a in abilities {
            system.grant(a);
        }
        self.fighters.push(Fighter {
            name: name.to_string(),
            system,
            team,
            position: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            hurtboxes: Vec::new(),
            weapon: Vec::new(),
            combo: combo.to_string(),
            runner: ComboRunner::default(),
            clip_time: None,
            swing: 0,
            last_weapon: Vec::new(),
        });
    }

    pub fn remove(&mut self, id: ActorId) {
        self.fighters.retain(|f| f.id() != id);
    }

    pub fn fighter(&self, id: ActorId) -> Option<&Fighter> {
        self.fighters.iter().find(|f| f.id() == id)
    }

    pub fn fighter_mut(&mut self, id: ActorId) -> Option<&mut Fighter> {
        self.fighters.iter_mut().find(|f| f.id() == id)
    }

    pub fn by_name(&self, name: &str) -> Option<ActorId> {
        self.fighters.iter().find(|f| f.name == name).map(|f| f.id())
    }

    /// A press of an action for a fighter's combo.
    pub fn press(&mut self, id: ActorId, input: &str) {
        if let Some(f) = self.fighter_mut(id) {
            f.runner.press(input);
        }
    }

    /// Starts an ability straight away (not through a combo).
    pub fn start(&mut self, id: ActorId, ability: &str) -> Result<(), String> {
        let Arena { book, fighters, events, .. } = self;
        let f = fighters.iter_mut().find(|f| f.system.id == id).ok_or("there's no such fighter")?;
        let r = f.system.try_start(book, ability);
        events.extend(f.system.take_events());
        r
    }

    /// Puts an effect on a fighter.
    pub fn apply(&mut self, id: ActorId, effect: &str, source: Option<ActorId>) -> Result<(), String> {
        let Arena { book, fighters, events, .. } = self;
        let f = fighters.iter_mut().find(|f| f.system.id == id).ok_or("there's no such fighter")?;
        let r = f.system.apply(book, effect, source, 1.0);
        events.extend(f.system.take_events());
        r
    }

    /// Takes the events since last time.
    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    /// Lands a hit: the attacker's ability's hit effects on the target, scaled by the hurt box and the attacker.
    fn land(&mut self, hit: &Hit) {
        let Some(def) = self.book.ability(&hit.ability).cloned() else { return };
        let scale = self.fighter(hit.attacker).map(|a| a.system.hit_scale(&def)).unwrap_or(1.0) * hit.multiplier;
        self.events.push(Event::Hit { attacker: hit.attacker, target: hit.target, ability: hit.ability.clone(), part: hit.part.clone(), point: hit.point });
        let Arena { book, fighters, events, .. } = self;
        let Some(t) = fighters.iter_mut().find(|f| f.system.id == hit.target) else { return };
        for e in &def.hit_effects {
            let _ = t.system.apply(book, e, Some(hit.attacker), scale);
        }
        if t.system.tags.has(&Tag::new(STAGGERED)) || t.system.is_down() {
            for ce in t.runner.stop() {
                if let ComboEvent::Closed(name) = ce {
                    events.push(Event::Window { actor: hit.target, name, begin: false });
                }
            }
        }
        events.extend(t.system.take_events());
    }

    /// Fires a shot (a gun's ability: its ammo cost and fire rate as cost and cooldown): the first hurt box along
    /// the line takes the ability's hit effects. Ok(None): fired and missed.
    pub fn shoot(&mut self, id: ActorId, ability: &str, origin: Vec3, dir: Vec3, range: f32) -> Result<Option<Hit>, String> {
        self.start(id, ability)?;
        let team = self.fighter(id).map(|f| f.team).unwrap_or(0);
        let hurt: Vec<Hurtbox> = self.fighters.iter().filter(|f| !f.system.is_down()).flat_map(|f| f.hurtboxes_now()).collect();
        let Some((k, t)) = raycast(origin, dir, range, id, team, &hurt, self.friendly_fire) else { return Ok(None) };
        self.next_swing += 1;
        let hit = Hit { attacker: id, target: hurt[k].owner, swing: self.next_swing, ability: ability.to_string(), part: hurt[k].part.clone(), multiplier: hurt[k].multiplier, point: origin + dir.normalize_or_zero() * t };
        self.land(&hit);
        self.hits.push(hit.clone());
        Ok(Some(hit))
    }

    /// Moves the fight on by `dt` seconds.
    pub fn step(&mut self, dt: f32) {
        self.hits.clear();
        let mut swinging: Vec<bool> = vec![false; self.fighters.len()];
        {
            let Arena { book, fighters, memory, events, next_swing, .. } = self;
            for (k, f) in fighters.iter_mut().enumerate() {
                let id = f.system.id;
                let combo_events = match (f.system.is_down(), book.combo(&f.combo)) {
                    (true, _) => f.runner.stop(),
                    (false, Some(def)) => f.runner.tick(def, dt, f.clip_time),
                    (false, None) => Vec::new(),
                };
                for ce in combo_events {
                    match ce {
                        ComboEvent::Started { step, ability, .. } => {
                            if !ability.is_empty() && f.system.try_start(book, &ability).is_err() {
                                for c in f.runner.stop() {
                                    if let ComboEvent::Closed(name) = c {
                                        events.push(Event::Window { actor: id, name, begin: false });
                                    }
                                }
                                continue;
                            }
                            *next_swing += 1;
                            f.swing = *next_swing;
                            f.last_weapon.clear();
                            events.push(Event::Combo { actor: id, combo: f.combo.clone(), step });
                        }
                        ComboEvent::Opened(name) => {
                            if name == HIT {
                                swinging[k] = true;
                            }
                            events.push(Event::Window { actor: id, name, begin: true });
                        }
                        ComboEvent::Closed(name) => {
                            if name == HIT {
                                memory.forget(f.swing);
                                f.last_weapon.clear();
                            }
                            events.push(Event::Window { actor: id, name, begin: false });
                        }
                        ComboEvent::Finished => {}
                    }
                }
                f.system.tick(book, dt);
                events.extend(f.system.take_events());
            }
        }
        // Weapons that hurt now (a window opened and shut within this step still swings once).
        let mut hitboxes = Vec::new();
        for (k, f) in self.fighters.iter_mut().enumerate() {
            if f.system.is_down() || !(swinging[k] || f.runner.is_open(HIT)) {
                continue;
            }
            let Some(ability) = self.book.combo(&f.combo).and_then(|d| f.runner.current(d)).map(|m| m.ability.clone()) else { continue };
            let now = f.weapon_now();
            for (j, shape) in now.iter().enumerate() {
                hitboxes.push(Hitbox { attacker: f.system.id, team: f.team, swing: f.swing, ability: ability.clone(), shape: *shape, previous: f.last_weapon.get(j).copied() });
            }
            f.last_weapon = if f.runner.is_open(HIT) { now } else { Vec::new() };
        }
        if hitboxes.is_empty() {
            return;
        }
        let hurt: Vec<Hurtbox> = self.fighters.iter().filter(|f| !f.system.is_down()).flat_map(|f| f.hurtboxes_now()).collect();
        let hits = resolve(&hitboxes, &hurt, &mut self.memory, self.friendly_fire);
        for h in &hits {
            self.land(h);
        }
        self.hits = hits;
    }
}
