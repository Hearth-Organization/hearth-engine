//! A ready-made abilities file: the anime RPG's sword (a three-hit combo with a heavy finisher, a dodge, a
//! fireball) and Noclip Protocol's rifle (ammo, fire rate, reload, head shots). A new project's abilities file starts
//! from it, and the tests and the editor's "Try it" fight with it.

use glam::Vec3;

use crate::ability::{AbilityDef, Book, Cost};
use crate::arena::HurtVolume;
use crate::attributes::{AttributeDef, Modifier};
use crate::combo::{ComboDef, Link, Move, Window, COMBO, HIT};
use crate::effects::{EffectDef, Lasts, Stacking};
use crate::hitbox::{Shape, Volume};
use crate::tags::{Tag, TagQuery};

fn tags(t: &[&str]) -> Vec<Tag> {
    t.iter().map(|s| Tag::new(s)).collect()
}

fn slash(name: &str, clip: &str, length: f32, hit: (f32, f32), combo: (f32, f32), next: Vec<Link>) -> Move {
    Move {
        name: name.into(),
        ability: if name == "Finisher" { "Heavy slash".into() } else { "Light slash".into() },
        clip: clip.into(),
        length,
        windows: vec![Window::new(HIT, hit.0, hit.1), Window::new(COMBO, combo.0, combo.1), Window::new("trail", hit.0 - 0.05, hit.1 + 0.05)],
        next,
    }
}

/// The example book.
pub fn book() -> Book {
    let mut b = written();
    // Nothing hurts or staggers a dodging fighter.
    for e in &mut b.effects {
        if e.name == "Stagger" || e.modifiers.iter().any(|m| m.attribute == "health" && m.value < 0.0) {
            e.require.none = tags(&["State.Invulnerable"]);
        }
    }
    b
}

fn written() -> Book {
    Book {
        attributes: vec![
            AttributeDef::new("max_health", 100.0),
            AttributeDef::new("health", 100.0).capped_by("max_health"),
            AttributeDef::new("max_stamina", 100.0),
            AttributeDef::new("stamina", 100.0).capped_by("max_stamina"),
            AttributeDef::new("mana", 50.0),
            AttributeDef::new("attack_power", 1.0),
            AttributeDef::new("armor", 0.0),
            AttributeDef { name: "ammo".into(), base: 30.0, max: Some(30.0), ..AttributeDef::default() },
            AttributeDef::new("move_speed", 5.0),
        ],
        effects: vec![
            EffectDef::instant("Slash damage", vec![Modifier::add("health", -12.0)]),
            EffectDef::instant("Heavy damage", vec![Modifier::add("health", -30.0)]),
            EffectDef::lasting("Stagger", 0.4, vec![Modifier::multiply("move_speed", 0.2)], &["State.Staggered"]),
            EffectDef { name: "Burn".into(), lasts: Lasts::Seconds(3.0), period: 1.0, modifiers: vec![Modifier::add("health", -4.0)], grant_tags: tags(&["State.Burning"]), stacking: Stacking::Stack, max_stacks: 3, ..EffectDef::default() },
            EffectDef::instant("Fire damage", vec![Modifier::add("health", -20.0)]),
            EffectDef::lasting("Dodging", 0.35, vec![], &["State.Invulnerable"]),
            EffectDef::instant("Rifle damage", vec![Modifier::add("health", -18.0)]),
            EffectDef::instant("Fill the magazine", vec![Modifier::set("ammo", 30.0)]),
            EffectDef::instant("Stamina regen", vec![Modifier::add("stamina", 25.0)]),
            EffectDef::lasting("Rage", 8.0, vec![Modifier::multiply("attack_power", 1.5)], &["State.Raging"]),
        ],
        abilities: vec![
            AbilityDef {
                name: "Light slash".into(),
                tags: tags(&["Ability.Attack.Light"]),
                cost: vec![Cost { attribute: "stamina".into(), amount: 8.0 }],
                active_for: 0.5,
                grant_tags: tags(&["State.Attacking"]),
                require: TagQuery { none: tags(&["State.Staggered", "State.Dead"]), ..TagQuery::default() },
                hit_effects: vec!["Slash damage".into()],
                scale_by: "attack_power".into(),
                ..AbilityDef::default()
            },
            AbilityDef {
                name: "Heavy slash".into(),
                tags: tags(&["Ability.Attack.Heavy"]),
                cost: vec![Cost { attribute: "stamina".into(), amount: 20.0 }],
                cooldown: 1.0,
                active_for: 0.8,
                grant_tags: tags(&["State.Attacking"]),
                require: TagQuery { none: tags(&["State.Staggered", "State.Dead"]), ..TagQuery::default() },
                hit_effects: vec!["Heavy damage".into(), "Stagger".into()],
                scale_by: "attack_power".into(),
                ..AbilityDef::default()
            },
            AbilityDef {
                name: "Dodge".into(),
                tags: tags(&["Ability.Move.Dodge"]),
                cost: vec![Cost { attribute: "stamina".into(), amount: 15.0 }],
                cooldown: 0.6,
                active_for: 0.35,
                cancels: tags(&["Ability.Attack"]),
                self_effects: vec!["Dodging".into()],
                ..AbilityDef::default()
            },
            AbilityDef {
                name: "Fireball".into(),
                tags: tags(&["Ability.Spell.Fire"]),
                cost: vec![Cost { attribute: "mana".into(), amount: 15.0 }],
                cooldown: 3.0,
                blocked_by: tags(&["Ability.Attack"]),
                hit_effects: vec!["Fire damage".into(), "Burn".into()],
                scale_by: "attack_power".into(),
                ..AbilityDef::default()
            },
            AbilityDef {
                name: "Rifle shot".into(),
                tags: tags(&["Ability.Weapon.Rifle"]),
                cost: vec![Cost { attribute: "ammo".into(), amount: 1.0 }],
                cooldown: 0.1,
                require: TagQuery { none: tags(&["State.Reloading"]), ..TagQuery::default() },
                hit_effects: vec!["Rifle damage".into()],
                ..AbilityDef::default()
            },
            AbilityDef {
                name: "Reload".into(),
                tags: tags(&["Ability.Weapon.Reload"]),
                active_for: 1.6,
                cooldown: 1.6,
                grant_tags: tags(&["State.Reloading"]),
                end_effects: vec!["Fill the magazine".into()],
                ..AbilityDef::default()
            },
        ],
        combos: vec![ComboDef {
            name: "Sword".into(),
            start: vec![Link::new("light", "Slash 1"), Link::new("heavy", "Finisher")],
            moves: vec![
                slash("Slash 1", "sword_slash_1", 0.6, (0.12, 0.26), (0.26, 0.5), vec![Link::new("light", "Slash 2"), Link::new("heavy", "Finisher")]),
                slash("Slash 2", "sword_slash_2", 0.6, (0.12, 0.26), (0.26, 0.5), vec![Link::new("light", "Slash 3"), Link::new("heavy", "Finisher")]),
                slash("Slash 3", "sword_slash_3", 0.7, (0.15, 0.3), (0.3, 0.55), vec![Link::new("heavy", "Finisher")]),
                slash("Finisher", "sword_finisher", 1.0, (0.35, 0.55), (0.9, 0.9), vec![]),
            ],
            buffer: 0.25,
        }],
        ..Book::default()
    }
}

/// A standing body: a capsule for the body and a sphere for the head (twice the damage).
pub fn body() -> Vec<HurtVolume> {
    vec![
        HurtVolume { part: "body".into(), multiplier: 1.0, volume: Volume::new(Shape::Capsule { radius: 0.3, half_height: 0.55 }, Vec3::new(0.0, 0.0, 0.85)) },
        HurtVolume { part: "head".into(), multiplier: 2.0, volume: Volume::new(Shape::Sphere { radius: 0.14 }, Vec3::new(0.0, 0.0, 1.62)) },
    ]
}

/// A sword held out in front (+Y), a little over a metre long.
pub fn sword() -> Vec<Volume> {
    vec![Volume { shape: Shape::Capsule { radius: 0.06, half_height: 0.55 }, offset: Vec3::new(0.0, 0.95, 1.1), rotation: glam::Quat::from_rotation_x(std::f32::consts::FRAC_PI_2) }]
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_example_has_no_problems() {
        let b = super::book();
        assert_eq!(b.problems(), Vec::<String>::new());
    }
}
