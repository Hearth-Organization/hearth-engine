//! Hearth Engine's gameplay abilities and combat, the anime RPG's fighting and Noclip Protocol's weapons: our own
//! take on the ideas of a gameplay ability system (attributes, effects, cooldowns, tags), written from the public
//! descriptions of how such systems work, not from any engine's code.
//!
//! - `tags`: dotted gameplay tags (`State.Stunned`), counted, with queries.
//! - `attributes`: health, stamina, ammo…: base values and the modifiers on them, with limits.
//! - `effects`: instant, lasting and periodic effects, stacking.
//! - `ability`: abilities (cost, cooldown, tags, cancelling, effects) and the fighter that uses them; the book
//!   (`abilities.json`) they're all written in.
//! - `hitbox`: hit and hurt boxes (spheres, capsules, boxes), swept swings, one hit per swing, shots.
//! - `combo`: combos driven by the attack animations' windows, with an input buffer.
//! - `arena`: a fight, moved on a step at a time.
//! - `hooks`: what Hearth Script and Lua hear of a fight, and what they can ask of it.
//!
//! Light by design (the i3 laptop): a fighter is a few hundred bytes, hit tests start with a bounding-sphere check,
//! and nothing runs when no window is open.
//!
//! ```
//! use hearth_ability::{examples, Arena};
//! let mut fight = Arena::new(examples::book());
//! let hero = fight.add("Hero", 1, &["Light slash", "Heavy slash"], "Sword");
//! let dummy = fight.add("Dummy", 2, &[], "");
//! fight.fighter_mut(hero).unwrap().weapon = examples::sword();
//! fight.fighter_mut(dummy).unwrap().hurtboxes = examples::body();
//! fight.fighter_mut(dummy).unwrap().position = glam::Vec3::new(0.0, 1.0, 0.0);
//! fight.press(hero, "light");
//! for _ in 0..30 {
//!     fight.step(1.0 / 60.0);
//! }
//! assert!(fight.fighter(dummy).unwrap().system.attributes.get("health") < 100.0);
//! ```

pub mod ability;
pub mod arena;
pub mod attributes;
pub mod combo;
pub mod effects;
pub mod examples;
pub mod hitbox;
pub mod hooks;
pub mod tags;

/// A fighter's id (the game uses its entity).
pub type ActorId = u64;

pub use ability::{AbilityDef, AbilitySystem, Book, Cost, Event};
pub use arena::{Arena, Fighter, HurtVolume};
pub use attributes::{AttributeDef, Attributes, ModOp, Modifier};
pub use combo::{ComboDef, ComboEvent, ComboRunner};
pub use effects::{EffectDef, Lasts, Stacking};
pub use hitbox::{Hit, Hitbox, Hurtbox, Placed, Shape, Volume};
pub use hooks::{hook, HookValue, Look, Order};
pub use tags::{Tag, TagQuery, TagSet};
