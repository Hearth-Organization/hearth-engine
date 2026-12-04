//! Animation graphs (EMotionFX's anim graphs): states, each playing one of the model's clips, and rules for going
//! from one to another, tested on values the game or its scripts set ("speed > 0.1", "attacking", "not grounded").
//! Changes are blended with the Animator's crossfade. Saved in levels; drawn and edited in the editor's Animation
//! graph window, where the values can be tried while playing.

use std::collections::BTreeMap;

use hearth_world::{Name, Time, World};
use serde::{Deserialize, Serialize};

use crate::animation::Animator;
use crate::ModelNodes;

/// One state: the clip it plays and how.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GraphState {
    pub name: String,
    /// The model's clip (empty: its first).
    pub clip: String,
    pub looping: bool,
    pub speed: f32,
    /// Where its box is in the editor's window.
    pub at: [f32; 2],
    /// A blend tree instead of one clip: clips placed along a value (walk at 1, run at 4), mixed by where the
    /// value `blend_by` is. Empty: just `clip`.
    pub blend: Vec<(f32, String)>,
    pub blend_by: String,
}

impl Default for GraphState {
    fn default() -> GraphState {
        GraphState { name: "Idle".into(), clip: String::new(), looping: true, speed: 1.0, at: [40.0, 40.0], blend: Vec::new(), blend_by: String::new() }
    }
}

impl GraphState {
    /// The blend tree as the Animator's blend space, at the graph's value (None: one clip).
    pub fn blend_space(&self, g: &AnimGraph) -> Option<crate::animation::BlendSpace> {
        (self.blend.len() >= 2).then(|| crate::animation::BlendSpace { value: g.numbers.get(&self.blend_by).copied().unwrap_or(0.0), clips: self.blend.clone() })
    }
}

/// A way from one state to another.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GraphRule {
    /// From this state ("*": from any).
    pub from: String,
    pub to: String,
    /// All must hold: "speed > 0.1", "speed < 3", "attacking", "not grounded".
    pub when: Vec<String>,
    /// Seconds to blend over.
    pub blend: f32,
    /// Only once the state's clip has played to its end (an attack finishing).
    pub at_end: bool,
}

impl Default for GraphRule {
    fn default() -> GraphRule {
        GraphRule { from: String::new(), to: String::new(), when: Vec::new(), blend: 0.2, at_end: false }
    }
}

/// A rule's test, read from its words.
#[derive(Clone, Debug, PartialEq)]
pub enum Test {
    Above(String, f32),
    Below(String, f32),
    On(String),
    Off(String),
}

impl Test {
    /// "speed > 0.1", "speed < 3", "attacking", "not grounded".
    pub fn parse(s: &str) -> Result<Test, String> {
        let s = s.trim();
        let number = |k: &str, x: &str, sign: char| x.trim().parse::<f32>().map(|x| (k.trim().to_string(), x)).map_err(|_| format!("\"{s}\": the number after {sign} isn't a number"));
        if let Some((k, x)) = s.split_once('>') {
            return number(k, x, '>').map(|(k, x)| Test::Above(k, x));
        }
        if let Some((k, x)) = s.split_once('<') {
            return number(k, x, '<').map(|(k, x)| Test::Below(k, x));
        }
        if let Some(k) = s.strip_prefix("not ") {
            return Ok(Test::Off(k.trim().into()));
        }
        if s.is_empty() {
            return Err("an empty test".into());
        }
        Ok(Test::On(s.into()))
    }

    fn holds(&self, g: &AnimGraph) -> bool {
        match self {
            Test::Above(k, x) => g.numbers.get(k).copied().unwrap_or(0.0) > *x,
            Test::Below(k, x) => g.numbers.get(k).copied().unwrap_or(0.0) < *x,
            Test::On(k) => g.flags.get(k).copied().unwrap_or(false),
            Test::Off(k) => !g.flags.get(k).copied().unwrap_or(false),
        }
    }
}

/// On a model with an Animator: which clip plays, chosen by the rules.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AnimGraph {
    /// The first is where it starts.
    pub states: Vec<GraphState>,
    pub rules: Vec<GraphRule>,
    /// The values its rules test (the game sets them; their starting values are saved).
    pub numbers: BTreeMap<String, f32>,
    pub flags: BTreeMap<String, bool>,
    /// The state it's in now.
    #[serde(skip)]
    pub current: String,
    /// Seconds in it.
    #[serde(skip)]
    pub time: f32,
}

impl AnimGraph {
    pub fn set(&mut self, name: &str, x: f32) {
        self.numbers.insert(name.into(), x);
    }

    pub fn flag(&mut self, name: &str, on: bool) {
        self.flags.insert(name.into(), on);
    }

    /// What's wrong with it, in plain words (empty: nothing).
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.states.is_empty() {
            out.push("it has no states: add one".into());
        }
        for (k, s) in self.states.iter().enumerate() {
            if s.name.trim().is_empty() {
                out.push(format!("state {} has no name", k + 1));
            } else if self.states.iter().filter(|o| o.name == s.name).count() > 1 && self.states.iter().position(|o| o.name == s.name) == Some(k) {
                out.push(format!("two states are called \"{}\"", s.name));
            }
        }
        for r in &self.rules {
            for name in [&r.from, &r.to] {
                if name != "*" && !self.states.iter().any(|s| &s.name == name) {
                    out.push(format!("a rule uses the state \"{name}\", which isn't there"));
                }
            }
            if r.to == "*" {
                out.push("a rule can't go to \"*\": pick the state it goes to".into());
            }
            for t in &r.when {
                if let Err(e) = Test::parse(t) {
                    out.push(format!("{} to {}: {e}", r.from, r.to));
                }
            }
        }
        out
    }

    /// The rule to follow now from the current state (`finished`: its clip has played to its end), if any: the
    /// first that holds, in the order they're listed.
    pub fn next(&self, finished: bool) -> Option<&GraphRule> {
        let here = &self.current;
        self.rules.iter().find(|r| (&r.from == here || r.from == "*") && &r.to != here && self.states.iter().any(|s| s.name == r.to) && (!r.at_end || finished) && r.when.iter().all(|t| Test::parse(t).is_ok_and(|t| t.holds(self))))
    }

    pub fn state(&self, name: &str) -> Option<&GraphState> {
        self.states.iter().find(|s| s.name == name)
    }
}

/// The system (before the animation): follows the rules and tells each Animator what to play.
pub fn system(w: &mut World) {
    let dt = w.resource::<Time>().map(|t| t.delta).unwrap_or(0.0);
    let things: Vec<_> = w.query::<AnimGraph>().map(|(e, _)| e).collect();
    for e in things {
        let length = |w: &World, clip: &str| w.get::<ModelNodes>(e).and_then(|n| if clip.is_empty() { n.clips.first() } else { n.clips.iter().find(|c| c.name == clip) }).map(|c| c.length);
        let Some(g) = w.get::<AnimGraph>(e) else { continue };
        if g.states.is_empty() {
            continue;
        }
        // Where it is, and whether that state's clip has finished.
        let (enter, finished) = match g.state(&g.current) {
            None => (Some((g.states[0].clone(), 0.0)), false),
            Some(s) => {
                let played = w.get::<Animator>(e).map(|a| a.time).unwrap_or(g.time);
                let done = !s.looping && length(w, &s.clip).is_some_and(|l| played >= l - 1e-3);
                (None, done)
            }
        };
        let enter = enter.or_else(|| g.next(finished).and_then(|r| g.state(&r.to).map(|s| (s.clone(), r.blend))));
        // A blend tree in the state it stays in follows its value.
        let space = g.state(&g.current).and_then(|s| s.blend_space(g));
        let entering = enter.as_ref().map(|(s, _)| s.blend_space(g));
        let Some(g) = w.get_mut::<AnimGraph>(e) else { continue };
        g.time += dt;
        let Some((to, blend)) = enter else {
            if let (Some(space), Some(a)) = (space, w.get_mut::<Animator>(e)) {
                match &mut a.blend {
                    Some(b) => b.value = space.value,
                    None => a.blend = Some(space),
                }
            }
            continue;
        };
        let space = entering.flatten();
        let first = g.current.is_empty();
        g.current = to.name.clone();
        g.time = 0.0;
        match w.get_mut::<Animator>(e) {
            Some(a) => {
                // Out of a blend tree, or into one: no crossfade (the blend space keeps clips in step itself).
                let fade = if first || a.blend.is_some() || space.is_some() { 0.0 } else { blend };
                a.blend = None;
                a.crossfade(&to.clip, fade);
                a.blend = space;
                a.looping = to.looping;
                a.speed = to.speed;
                a.playing = true;
            }
            None => {
                w.insert(e, Animator { clip: to.clip.clone(), looping: to.looping, speed: to.speed, playing: true, blend: space, ..Animator::default() });
            }
        }
    }
}

/// The console's `anim_value THING NAME VALUE`: sets a value a thing's animation graph tests (a number, or on/off).
pub fn console_value(w: &mut World, words: &[&str]) -> String {
    let [thing, name, value] = words else { return "anim_value THING NAME VALUE (a number, or on / off)".into() };
    let Some(e) = w.query::<Name>().find(|(e, n)| n.0 == *thing && w.has::<AnimGraph>(*e)).map(|(e, _)| e) else {
        return format!("nothing called \"{thing}\" has an animation graph");
    };
    let Some(g) = w.get_mut::<AnimGraph>(e) else { return String::new() };
    match *value {
        "on" | "true" => g.flag(name, true),
        "off" | "false" => g.flag(name, false),
        x => match x.parse::<f32>() {
            Ok(x) => g.set(name, x),
            Err(_) => return format!("\"{x}\" isn't a number, on or off"),
        },
    }
    format!("{thing}: {name} = {value} (now in {})", if g.current.is_empty() { "its first state" } else { &g.current })
}

#[cfg(test)]
mod tests {
    use super::*;
    use hearth_world::Transform;

    fn walker() -> AnimGraph {
        AnimGraph {
            states: vec![
                GraphState { name: "Idle".into(), clip: "idle".into(), ..GraphState::default() },
                GraphState { name: "Walk".into(), clip: "walk".into(), ..GraphState::default() },
                GraphState { name: "Jump".into(), clip: "jump".into(), looping: false, ..GraphState::default() },
            ],
            rules: vec![
                GraphRule { from: "Idle".into(), to: "Walk".into(), when: vec!["speed > 0.1".into()], blend: 0.3, ..GraphRule::default() },
                GraphRule { from: "Walk".into(), to: "Idle".into(), when: vec!["speed < 0.1".into()], ..GraphRule::default() },
                GraphRule { from: "*".into(), to: "Jump".into(), when: vec!["jumping".into(), "not hurt".into()], blend: 0.1, ..GraphRule::default() },
            ],
            ..AnimGraph::default()
        }
    }

    #[test]
    fn the_graph_follows_its_rules_and_tells_the_animator() {
        let mut w = World::new();
        w.insert_resource(Time { delta: 1.0 / 60.0, elapsed: 0.0, frame: 1 });
        let e = w.spawn_named("Guard", Transform::default());
        w.insert(e, walker());
        assert!(w.get::<AnimGraph>(e).unwrap().problems().is_empty());
        system(&mut w);
        assert_eq!(w.get::<AnimGraph>(e).unwrap().current, "Idle", "starts in the first");
        assert_eq!(w.get::<Animator>(e).unwrap().clip, "idle");
        system(&mut w);
        assert_eq!(w.get::<AnimGraph>(e).unwrap().current, "Idle", "nothing holds: stays");
        assert!(console_value(&mut w, &["Guard", "speed", "2.5"]).contains("speed = 2.5"));
        system(&mut w);
        let a = w.get::<Animator>(e).unwrap();
        assert_eq!((w.get::<AnimGraph>(e).unwrap().current.as_str(), a.clip.as_str(), a.fade), ("Walk", "walk", 0.3), "blended over the rule's time");
        // "*": from any state; every test must hold.
        console_value(&mut w, &["Guard", "jumping", "on"]);
        console_value(&mut w, &["Guard", "hurt", "on"]);
        system(&mut w);
        assert_eq!(w.get::<AnimGraph>(e).unwrap().current, "Walk", "hurt: no jump");
        console_value(&mut w, &["Guard", "hurt", "off"]);
        system(&mut w);
        assert_eq!(w.get::<AnimGraph>(e).unwrap().current, "Jump");
        assert!(!w.get::<Animator>(e).unwrap().looping);
        // A blend tree: walk and run mixed by speed, following the value while it stays there.
        w.get_mut::<AnimGraph>(e).unwrap().states.push(GraphState { name: "Move".into(), blend: vec![(1.0, "walk".into()), (4.0, "run".into())], blend_by: "speed".into(), ..GraphState::default() });
        w.get_mut::<AnimGraph>(e).unwrap().rules.push(GraphRule { from: "Jump".into(), to: "Move".into(), when: vec!["not jumping".into()], ..GraphRule::default() });
        console_value(&mut w, &["Guard", "jumping", "off"]);
        system(&mut w);
        assert_eq!(w.get::<AnimGraph>(e).unwrap().current, "Move");
        assert_eq!(w.get::<Animator>(e).unwrap().blend.as_ref().map(|b| b.value), Some(2.5));
        console_value(&mut w, &["Guard", "speed", "3.5"]);
        system(&mut w);
        assert_eq!(w.get::<Animator>(e).unwrap().blend.as_ref().map(|b| b.value), Some(3.5), "follows the value");
        assert!(console_value(&mut w, &["Nobody", "x", "1"]).contains("nothing called"));
        assert!(console_value(&mut w, &["Guard", "x", "lots"]).contains("isn't a number"));
    }

    #[test]
    fn a_broken_graph_says_what_is_wrong() {
        let mut g = walker();
        g.rules.push(GraphRule { from: "Run".into(), to: "*".into(), when: vec!["speed > fast".into()], ..GraphRule::default() });
        g.states.push(GraphState { name: "Idle".into(), ..GraphState::default() });
        let p = g.problems().join(" | ");
        assert!(p.contains("\"Run\", which isn't there") && p.contains("can't go to \"*\"") && p.contains("isn't a number") && p.contains("two states are called \"Idle\""), "{p}");
        assert!(AnimGraph::default().problems()[0].contains("no states"));
        assert_eq!(Test::parse("not grounded"), Ok(Test::Off("grounded".into())));
        assert!(Test::parse("  ").is_err());
        // Saved with the level; where it is now isn't.
        let mut saved = walker();
        saved.current = "Walk".into();
        let back: AnimGraph = serde_json::from_value(serde_json::to_value(&saved).unwrap()).unwrap();
        assert_eq!(back.states, saved.states);
        assert!(back.current.is_empty());
    }
}
