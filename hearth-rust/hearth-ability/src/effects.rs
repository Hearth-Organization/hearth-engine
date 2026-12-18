//! Effects: what happens to a fighter. An instant effect changes base values once (a sword hit, a potion); a
//! lasting one holds its modifiers and tags for a while or for ever (a buff, a stun, a slow), and a periodic one
//! changes base values every so often while it lasts (poison, regeneration). Applying the same lasting effect again
//! starts a second one, refreshes the first, or adds a stack, as the effect says.

use serde::{Deserialize, Serialize};

use crate::attributes::Modifier;
use crate::tags::{Tag, TagQuery};
use crate::ActorId;

/// How long an effect lasts.
#[derive(Clone, Copy, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Lasts {
    /// Once, now.
    #[default]
    Instant,
    /// This many seconds.
    Seconds(f32),
    /// Until something takes it away.
    Forever,
}

/// What applying a lasting effect that's already on does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stacking {
    /// Starts its time again.
    #[default]
    Refresh,
    /// Adds a stack (up to `max_stacks`) and starts its time again.
    Stack,
    /// Another, on its own clock.
    Separate,
}

/// An effect, as written in the abilities file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EffectDef {
    pub name: String,
    pub lasts: Lasts,
    /// Seconds between the changes of a periodic effect (0: not periodic). A periodic effect changes base values
    /// each period instead of holding modifiers.
    pub period: f32,
    pub modifiers: Vec<Modifier>,
    /// Tags the target has while it lasts (`State.Stunned`).
    pub grant_tags: Vec<Tag>,
    /// What the target must (and mustn't) have for it to land (`none: [State.Invulnerable]`).
    pub require: TagQuery,
    /// Lasting effects that grant any of these are taken off when this lands (a cleanse takes `State.Poisoned`).
    pub removes: Vec<Tag>,
    pub stacking: Stacking,
    pub max_stacks: u32,
}

impl Default for EffectDef {
    fn default() -> EffectDef {
        EffectDef {
            name: String::new(),
            lasts: Lasts::Instant,
            period: 0.0,
            modifiers: Vec::new(),
            grant_tags: Vec::new(),
            require: TagQuery::default(),
            removes: Vec::new(),
            stacking: Stacking::Refresh,
            max_stacks: 1,
        }
    }
}

impl EffectDef {
    pub fn instant(name: &str, modifiers: Vec<Modifier>) -> EffectDef {
        EffectDef { name: name.into(), modifiers, ..EffectDef::default() }
    }

    pub fn lasting(name: &str, seconds: f32, modifiers: Vec<Modifier>, grant_tags: &[&str]) -> EffectDef {
        EffectDef { name: name.into(), lasts: Lasts::Seconds(seconds), modifiers, grant_tags: grant_tags.iter().map(|t| Tag::new(t)).collect(), ..EffectDef::default() }
    }

    /// Whether it changes base values (instant or periodic) rather than holding modifiers.
    pub fn changes_base(&self) -> bool {
        self.lasts == Lasts::Instant || self.period > 0.0
    }
}

/// An effect on a fighter now.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ActiveEffect {
    pub effect: String,
    /// Seconds left (infinite for ever).
    pub left: f32,
    /// Seconds until its next period.
    pub next_period: f32,
    pub stacks: u32,
    /// Who put it on.
    pub source: Option<ActorId>,
    /// How strongly (a weak spot, a charged attack).
    pub scale: f32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effects_read_from_the_abilities_file() {
        let e: EffectDef = serde_json::from_str(r#"{"name": "Poison", "lasts": {"seconds": 6}, "period": 1, "modifiers": [{"attribute": "health", "value": -2}], "grant_tags": ["State.Poisoned"], "stacking": "stack", "max_stacks": 3}"#).unwrap();
        assert_eq!(e.lasts, Lasts::Seconds(6.0));
        assert!(e.changes_base());
        assert_eq!(e.grant_tags, vec![Tag::new("State.Poisoned")]);
        assert_eq!(e.stacking, Stacking::Stack);
        let hit: EffectDef = serde_json::from_str(r#"{"name": "Slash"}"#).unwrap();
        assert_eq!(hit.lasts, Lasts::Instant);
        assert!(hit.changes_base());
        let buff = EffectDef::lasting("Rage", 5.0, vec![], &["State.Raging"]);
        assert!(!buff.changes_base());
    }
}
