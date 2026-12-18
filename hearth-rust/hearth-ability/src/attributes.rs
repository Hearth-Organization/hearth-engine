//! Attributes: the numbers a fighter is made of (health, max health, stamina, mana, attack, armor, ammo). Each has
//! a base value (what instant effects like a hit or a potion change) and a current value: the base with the
//! modifiers of the effects lasting on it (a buff adds, a slow multiplies, a freeze overrides). Values stay inside
//! their limits; a limit can be another attribute (health never above max health, and lowering max health brings
//! health down with it).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// What an attribute is called, where it starts and its limits.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AttributeDef {
    pub name: String,
    /// Where it starts.
    pub base: f32,
    pub min: f32,
    /// A fixed top (None: none).
    pub max: Option<f32>,
    /// Another attribute that is its top (`max_health` for `health`; empty: none).
    pub max_from: String,
}

impl Default for AttributeDef {
    fn default() -> AttributeDef {
        AttributeDef { name: String::new(), base: 0.0, min: 0.0, max: None, max_from: String::new() }
    }
}

impl AttributeDef {
    pub fn new(name: &str, base: f32) -> AttributeDef {
        AttributeDef { name: name.into(), base, ..AttributeDef::default() }
    }

    pub fn capped_by(mut self, other: &str) -> AttributeDef {
        self.max_from = other.into();
        self
    }
}

/// How a modifier changes an attribute.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModOp {
    #[default]
    Add,
    Multiply,
    /// Sets it (the last one wins).
    Override,
}

/// A change to one attribute.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Modifier {
    pub attribute: String,
    pub op: ModOp,
    pub value: f32,
}

impl Default for Modifier {
    fn default() -> Modifier {
        Modifier { attribute: String::new(), op: ModOp::Add, value: 0.0 }
    }
}

impl Modifier {
    pub fn add(attribute: &str, value: f32) -> Modifier {
        Modifier { attribute: attribute.into(), op: ModOp::Add, value }
    }

    pub fn multiply(attribute: &str, value: f32) -> Modifier {
        Modifier { attribute: attribute.into(), op: ModOp::Multiply, value }
    }

    pub fn set(attribute: &str, value: f32) -> Modifier {
        Modifier { attribute: attribute.into(), op: ModOp::Override, value }
    }

    /// The value after this modifier, `times` over (stacks) and scaled (a weak spot doubles an added amount).
    pub fn apply(&self, to: f32, times: u32, scale: f32) -> f32 {
        let n = times.max(1) as i32;
        match self.op {
            ModOp::Add => to + self.value * scale * n as f32,
            ModOp::Multiply => to * self.value.powi(n),
            ModOp::Override => self.value,
        }
    }
}

/// One fighter's attributes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Attributes {
    defs: BTreeMap<String, AttributeDef>,
    base: BTreeMap<String, f32>,
    current: BTreeMap<String, f32>,
}

impl Attributes {
    pub fn new(defs: &[AttributeDef]) -> Attributes {
        let mut a = Attributes::default();
        for d in defs {
            a.defs.insert(d.name.clone(), d.clone());
            a.base.insert(d.name.clone(), d.base);
        }
        a.recompute(&[]);
        a
    }

    /// Whether it has this attribute.
    pub fn has(&self, name: &str) -> bool {
        self.base.contains_key(name)
    }

    /// The current value (0 for one it doesn't have).
    pub fn get(&self, name: &str) -> f32 {
        self.current.get(name).copied().unwrap_or(0.0)
    }

    /// The base value (0 for one it doesn't have).
    pub fn base(&self, name: &str) -> f32 {
        self.base.get(name).copied().unwrap_or(0.0)
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.base.keys().map(|s| s.as_str())
    }

    fn limits(&self, name: &str, current: &BTreeMap<String, f32>) -> (f32, f32) {
        let Some(d) = self.defs.get(name) else { return (f32::MIN, f32::MAX) };
        let mut hi = d.max.unwrap_or(f32::MAX);
        if !d.max_from.is_empty() && d.max_from != name {
            if let Some(m) = current.get(&d.max_from) {
                hi = hi.min(*m);
            }
        }
        (d.min, hi.max(d.min))
    }

    /// Changes the base value by `op` (a hit, a potion). Returns the change it made to the current value.
    pub fn change_base(&mut self, m: &Modifier, scale: f32, lasting: &[(&Modifier, u32)]) -> f32 {
        let before = self.get(&m.attribute);
        let Some(b) = self.base.get(&m.attribute).copied() else { return 0.0 };
        let (lo, hi) = self.limits(&m.attribute, &self.current);
        self.base.insert(m.attribute.clone(), m.apply(b, 1, scale).clamp(lo, hi));
        self.recompute(lasting);
        self.get(&m.attribute) - before
    }

    /// Sets a base value (loading a save, the editor).
    pub fn set_base(&mut self, name: &str, value: f32, lasting: &[(&Modifier, u32)]) {
        if self.base.contains_key(name) {
            let (lo, hi) = self.limits(name, &self.current);
            self.base.insert(name.to_string(), value.clamp(lo, hi));
            self.recompute(lasting);
        }
    }

    /// Works out every current value from the bases and the lasting modifiers (each with its stacks): adds first,
    /// then multiplies, then overrides; limits from other attributes after the attributes they come from.
    pub fn recompute(&mut self, lasting: &[(&Modifier, u32)]) {
        let mut current = BTreeMap::new();
        for (name, b) in &self.base {
            let mut v = *b;
            for (m, n) in lasting.iter().filter(|(m, _)| m.op == ModOp::Add && &m.attribute == name) {
                v = m.apply(v, *n, 1.0);
            }
            for (m, n) in lasting.iter().filter(|(m, _)| m.op == ModOp::Multiply && &m.attribute == name) {
                v = m.apply(v, *n, 1.0);
            }
            if let Some((m, n)) = lasting.iter().rev().find(|(m, _)| m.op == ModOp::Override && &m.attribute == name) {
                v = m.apply(v, *n, 1.0);
            }
            current.insert(name.clone(), v);
        }
        // Limits: the ones with a fixed top first, then those capped by another attribute (a chain of two at most
        // in practice; three rounds settle any chain that short).
        for _ in 0..3 {
            let names: Vec<String> = current.keys().cloned().collect();
            for name in names {
                let (lo, hi) = self.limits(&name, &current);
                if let Some(v) = current.get_mut(&name) {
                    *v = v.clamp(lo, hi);
                }
            }
        }
        // A lowered cap brings the base down too (max health lowered: health stays inside it after the buff ends).
        let names: Vec<String> = self.base.keys().cloned().collect();
        for name in names {
            let (lo, hi) = self.limits(&name, &current);
            if let Some(b) = self.base.get_mut(&name) {
                *b = b.clamp(lo, hi);
            }
        }
        self.current = current;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fighter() -> Attributes {
        Attributes::new(&[AttributeDef::new("max_health", 100.0), AttributeDef::new("health", 100.0).capped_by("max_health"), AttributeDef::new("attack", 10.0)])
    }

    #[test]
    fn hits_change_the_base_inside_its_limits() {
        let mut a = fighter();
        assert_eq!(a.change_base(&Modifier::add("health", -30.0), 1.0, &[]), -30.0);
        assert_eq!(a.get("health"), 70.0);
        assert_eq!(a.change_base(&Modifier::add("health", -30.0), 2.0, &[]), -60.0, "scaled (a weak spot)");
        assert_eq!(a.change_base(&Modifier::add("health", -500.0), 1.0, &[]), -10.0, "never below 0");
        assert_eq!(a.change_base(&Modifier::add("health", 500.0), 1.0, &[]), 100.0, "a potion fills to the top, no more");
        assert_eq!(a.change_base(&Modifier::add("mana", 5.0), 1.0, &[]), 0.0, "an attribute it doesn't have");
    }

    #[test]
    fn lasting_modifiers_add_then_multiply_then_override() {
        let mut a = fighter();
        let plus = Modifier::add("attack", 5.0);
        let twice = Modifier::multiply("attack", 2.0);
        a.recompute(&[(&twice, 1), (&plus, 2)]);
        assert_eq!(a.get("attack"), 40.0, "(10 + 5 × 2 stacks) × 2");
        assert_eq!(a.base("attack"), 10.0, "the base is untouched");
        let frozen = Modifier::set("attack", 0.0);
        a.recompute(&[(&twice, 1), (&frozen, 1)]);
        assert_eq!(a.get("attack"), 0.0);
        a.recompute(&[]);
        assert_eq!(a.get("attack"), 10.0, "buffs gone, back to the base");
    }

    #[test]
    fn a_lowered_cap_brings_health_down() {
        let mut a = fighter();
        let curse = Modifier::multiply("max_health", 0.5);
        a.recompute(&[(&curse, 1)]);
        assert_eq!(a.get("max_health"), 50.0);
        assert_eq!(a.get("health"), 50.0);
        a.recompute(&[]);
        assert_eq!(a.get("health"), 50.0, "the lost health doesn't come back by itself");
    }
}
