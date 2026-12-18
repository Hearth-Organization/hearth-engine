//! Gameplay tags: dotted names like `State.Stunned` or `Weapon.Sword.Heavy`. A tag counts as itself and as every
//! tag it is under (`Weapon.Sword.Heavy` is also `Weapon.Sword` and `Weapon`). Tags are counted, so when two
//! effects both stun, the stun lasts until both have ended.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

/// One tag (`State.Stunned`).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub struct Tag(String);

impl Tag {
    /// A tag from its name; spaces and dots at the ends are left out.
    pub fn new(name: &str) -> Tag {
        Tag(name.trim().trim_matches('.').to_string())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether this tag is `other` or under it (`State.Stunned` is `State`; `Statement` is not `State`).
    pub fn is(&self, other: &Tag) -> bool {
        if other.0.is_empty() {
            return false;
        }
        self.0 == other.0 || (self.0.len() > other.0.len() && self.0.starts_with(&other.0) && self.0.as_bytes()[other.0.len()] == b'.')
    }

    /// The tags this one is under, nearest first (`A.B.C` gives `A.B`, then `A`).
    pub fn parents(&self) -> Vec<Tag> {
        let mut out = Vec::new();
        let mut s = self.0.as_str();
        while let Some(i) = s.rfind('.') {
            s = &s[..i];
            out.push(Tag(s.to_string()));
        }
        out
    }
}

impl From<&str> for Tag {
    fn from(s: &str) -> Tag {
        Tag::new(s)
    }
}

impl From<String> for Tag {
    fn from(s: String) -> Tag {
        Tag::new(&s)
    }
}

impl From<Tag> for String {
    fn from(t: Tag) -> String {
        t.0
    }
}

impl fmt::Display for Tag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The tags something has, each with how many things gave it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TagSet {
    counts: BTreeMap<Tag, u32>,
}

impl TagSet {
    pub fn new() -> TagSet {
        TagSet::default()
    }

    /// Adds one count of a tag.
    pub fn add(&mut self, tag: &Tag) {
        if !tag.0.is_empty() {
            *self.counts.entry(tag.clone()).or_insert(0) += 1;
        }
    }

    /// Takes one count away; the tag goes when nothing gives it any more. False if it wasn't there.
    pub fn remove(&mut self, tag: &Tag) -> bool {
        match self.counts.get_mut(tag) {
            Some(n) if *n > 1 => {
                *n -= 1;
                true
            }
            Some(_) => {
                self.counts.remove(tag);
                true
            }
            None => false,
        }
    }

    /// Takes the tag away whatever gave it.
    pub fn clear(&mut self, tag: &Tag) {
        self.counts.remove(tag);
    }

    /// Whether any tag held is `tag` or under it (holding `State.Stunned` means `has("State")`).
    pub fn has(&self, tag: &Tag) -> bool {
        self.counts.keys().any(|t| t.is(tag))
    }

    /// Whether exactly this tag is held.
    pub fn has_exact(&self, tag: &Tag) -> bool {
        self.counts.contains_key(tag)
    }

    /// How many things give exactly this tag.
    pub fn count(&self, tag: &Tag) -> u32 {
        self.counts.get(tag).copied().unwrap_or(0)
    }

    pub fn has_all(&self, tags: &[Tag]) -> bool {
        tags.iter().all(|t| self.has(t))
    }

    pub fn has_any(&self, tags: &[Tag]) -> bool {
        tags.iter().any(|t| self.has(t))
    }

    pub fn iter(&self) -> impl Iterator<Item = &Tag> {
        self.counts.keys()
    }

    pub fn len(&self) -> usize {
        self.counts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.counts.is_empty()
    }
}

/// Which tags something must have (all of), may need one of (any of) and must not have (none of).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TagQuery {
    pub all: Vec<Tag>,
    pub any: Vec<Tag>,
    pub none: Vec<Tag>,
}

impl TagQuery {
    pub fn is_empty(&self) -> bool {
        self.all.is_empty() && self.any.is_empty() && self.none.is_empty()
    }

    pub fn matches(&self, set: &TagSet) -> bool {
        self.why_not(set).is_none()
    }

    /// Why the tags don't match, in plain words (None: they match).
    pub fn why_not(&self, set: &TagSet) -> Option<String> {
        if let Some(t) = self.all.iter().find(|t| !set.has(t)) {
            return Some(format!("needs {t}"));
        }
        if !self.any.is_empty() && !set.has_any(&self.any) {
            let names: Vec<&str> = self.any.iter().map(|t| t.as_str()).collect();
            return Some(format!("needs one of {}", names.join(", ")));
        }
        if let Some(t) = self.none.iter().find(|t| set.has(t)) {
            return Some(format!("blocked by {t}"));
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tag_counts_as_the_tags_it_is_under() {
        let t = Tag::new("Weapon.Sword.Heavy");
        assert!(t.is(&"Weapon".into()));
        assert!(t.is(&"Weapon.Sword".into()));
        assert!(!t.is(&"Weapon.Sw".into()), "only whole parts match");
        assert!(!Tag::new("Statement").is(&"State".into()));
        assert_eq!(t.parents(), vec![Tag::new("Weapon.Sword"), Tag::new("Weapon")]);
        assert_eq!(Tag::new(" .State.Dead. ").as_str(), "State.Dead");
    }

    #[test]
    fn tags_are_counted() {
        let mut s = TagSet::new();
        let stun = Tag::new("State.Stunned");
        s.add(&stun);
        s.add(&stun);
        assert!(s.has(&"State".into()));
        assert!(s.remove(&stun));
        assert!(s.has(&stun), "the second stun still holds");
        assert!(s.remove(&stun));
        assert!(!s.has(&stun));
        assert!(!s.remove(&stun));
    }

    #[test]
    fn queries_say_why_not() {
        let mut s = TagSet::new();
        s.add(&"State.Stunned".into());
        let q = TagQuery { all: vec!["State".into()], any: vec![], none: vec!["State.Stunned".into()] };
        assert_eq!(q.why_not(&s).as_deref(), Some("blocked by State.Stunned"));
        let q = TagQuery { any: vec!["Weapon.Gun".into(), "Weapon.Sword".into()], ..TagQuery::default() };
        assert_eq!(q.why_not(&s).as_deref(), Some("needs one of Weapon.Gun, Weapon.Sword"));
        assert!(TagQuery::default().matches(&s));
        let json = serde_json::to_string(&q).unwrap();
        assert!(json.contains("\"Weapon.Gun\""), "tags save as plain names: {json}");
        let back: TagQuery = serde_json::from_str(&json).unwrap();
        assert_eq!(back, q);
    }
}
