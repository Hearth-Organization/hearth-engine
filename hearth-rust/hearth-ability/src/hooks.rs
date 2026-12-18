//! What scripts hear of a fight. Each event becomes a script event with plain values, the same for Hearth Script
//! (`when hit(attacker, target, ability, part) { … }`) and Lua (`OnEvent(self, "hit", attacker, target, …)`):
//!
//! | event | values |
//! |---|---|
//! | `ability_started` | who, ability |
//! | `ability_refused` | who, ability, why |
//! | `ability_ended` | who, ability, cancelled |
//! | `cooldown_ready` | who, ability |
//! | `effect_on` | who, effect, from (or nothing), stacks |
//! | `effect_off` | who, effect |
//! | `attribute_changed` | who, attribute, by, now |
//! | `died` | who, by (or nothing) |
//! | `hit` | attacker, target, ability, part |
//! | `combo` | who, combo, move |
//! | `window_opened` / `window_closed` | who, window (`hit`, `combo`, or the clip's own) |
//!
//! Who is the fighter's name (the game gives the names).

use crate::ability::Event;
use crate::ActorId;

/// A value in a script event.
#[derive(Clone, Debug, PartialEq)]
pub enum HookValue {
    /// A fighter (the game turns it into its name).
    Actor(ActorId),
    Text(String),
    Num(f64),
    Bool(bool),
    /// Nothing (no attacker).
    Nothing,
}

/// The script event for a fight event: its name and values.
pub fn hook(e: &Event) -> (&'static str, Vec<HookValue>) {
    use HookValue::{Actor, Bool, Nothing, Num, Text};
    let who = |a: &Option<ActorId>| a.map(Actor).unwrap_or(Nothing);
    match e {
        Event::Started { actor, ability } => ("ability_started", vec![Actor(*actor), Text(ability.clone())]),
        Event::Refused { actor, ability, why } => ("ability_refused", vec![Actor(*actor), Text(ability.clone()), Text(why.clone())]),
        Event::Ended { actor, ability, cancelled } => ("ability_ended", vec![Actor(*actor), Text(ability.clone()), Bool(*cancelled)]),
        Event::CooldownReady { actor, ability } => ("cooldown_ready", vec![Actor(*actor), Text(ability.clone())]),
        Event::EffectOn { actor, effect, source, stacks } => ("effect_on", vec![Actor(*actor), Text(effect.clone()), who(source), Num(*stacks as f64)]),
        Event::EffectOff { actor, effect } => ("effect_off", vec![Actor(*actor), Text(effect.clone())]),
        Event::Changed { actor, attribute, by, now, .. } => ("attribute_changed", vec![Actor(*actor), Text(attribute.clone()), Num(*by as f64), Num(*now as f64)]),
        Event::Died { actor, by } => ("died", vec![Actor(*actor), who(by)]),
        Event::Hit { attacker, target, ability, part, .. } => ("hit", vec![Actor(*attacker), Actor(*target), Text(ability.clone()), Text(part.clone())]),
        Event::Combo { actor, combo, step } => ("combo", vec![Actor(*actor), Text(combo.clone()), Text(step.clone())]),
        Event::Window { actor, name, begin: true } => ("window_opened", vec![Actor(*actor), Text(name.clone())]),
        Event::Window { actor, name, begin: false } => ("window_closed", vec![Actor(*actor), Text(name.clone())]),
    }
}

/// What scripts can ask of a fight (`start("Player", "Fireball")` in Hearth Script, `Ability.Start(id, name)` in
/// Lua). The game carries them out at its next fight step.
#[derive(Clone, Debug, PartialEq)]
pub enum Order {
    Start(String),
    Press(String),
    Apply(String),
    Remove(String),
    AddTag(String),
    RemoveTag(String),
    SetBase(String, f32),
}

/// A fighter as scripts see it this frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    pub attributes: Vec<(String, f32)>,
    pub tags: Vec<String>,
    pub cooldowns: Vec<(String, f32)>,
    pub down: bool,
}

impl Look {
    pub fn of(s: &crate::AbilitySystem) -> Look {
        Look {
            attributes: s.attributes.names().map(|n| (n.to_string(), s.attributes.get(n))).collect(),
            tags: s.tags.iter().map(|t| t.to_string()).collect(),
            cooldowns: s.cooldowns.iter().map(|(a, (left, _))| (a.clone(), *left)).collect(),
            down: s.is_down(),
        }
    }

    pub fn attribute(&self, name: &str) -> Option<f32> {
        self.attributes.iter().find(|(n, _)| n == name).map(|(_, v)| *v)
    }

    /// Whether it has the tag (or one under it).
    pub fn has_tag(&self, tag: &str) -> bool {
        let t = crate::Tag::new(tag);
        self.tags.iter().any(|h| crate::Tag::new(h).is(&t))
    }

    pub fn cooldown(&self, ability: &str) -> f32 {
        self.cooldowns.iter().find(|(a, _)| a == ability).map(|(_, l)| *l).unwrap_or(0.0)
    }
}

/// Carries out a script's order on a fight.
pub fn carry_out(arena: &mut crate::Arena, id: ActorId, order: &Order) -> Result<(), String> {
    match order {
        Order::Start(a) => arena.start(id, a),
        Order::Press(i) => {
            arena.press(id, i);
            Ok(())
        }
        Order::Apply(e) => arena.apply(id, e, None),
        Order::Remove(e) => {
            let crate::Arena { book, fighters, events, .. } = arena;
            let f = fighters.iter_mut().find(|f| f.system.id == id).ok_or("there's no such fighter")?;
            f.system.remove(book, e);
            events.extend(f.system.take_events());
            Ok(())
        }
        Order::AddTag(t) | Order::RemoveTag(t) => {
            let add = matches!(order, Order::AddTag(_));
            let f = arena.fighter_mut(id).ok_or("there's no such fighter")?;
            if add {
                f.system.tags.add(&crate::Tag::new(t));
            } else {
                f.system.tags.remove(&crate::Tag::new(t));
            }
            Ok(())
        }
        Order::SetBase(a, v) => {
            let crate::Arena { book, fighters, events, .. } = arena;
            let f = fighters.iter_mut().find(|f| f.system.id == id).ok_or("there's no such fighter")?;
            if !f.system.attributes.has(a) {
                return Err(format!("there's no attribute called \"{a}\""));
            }
            f.system.attributes.set_base(a, *v, &[]);
            f.system.refresh(book);
            events.extend(f.system.take_events());
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_event_has_a_script_name() {
        let e = Event::Hit { attacker: 1, target: 2, ability: "Slash".into(), part: "head".into(), point: glam::Vec3::ZERO };
        assert_eq!(hook(&e), ("hit", vec![HookValue::Actor(1), HookValue::Actor(2), HookValue::Text("Slash".into()), HookValue::Text("head".into())]));
        let d = Event::Died { actor: 2, by: None };
        assert_eq!(hook(&d).1, vec![HookValue::Actor(2), HookValue::Nothing]);
    }
}
