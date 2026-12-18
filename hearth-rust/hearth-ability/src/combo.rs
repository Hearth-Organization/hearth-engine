//! Combos, driven by the attack animations' windows. Each move of a combo plays a clip that has named windows (an
//! animation's events with a start and an end): `hit` is when its hit boxes hurt, `combo` is when the next press
//! chains into the next move, and any other window (`trail`, `armor`, `sound_swing`) is passed on as an event. A
//! press a little before the combo window is remembered (the buffer) and chains as soon as the window opens; a
//! press too early or too late drops the combo.
//!
//! The runner keeps its own clock, or follows the animation's (`tick` with the clip's time), so slowing the
//! animation (a hit stop) slows the windows with it.

use serde::{Deserialize, Serialize};

use crate::ability::Book;

/// The window when hit boxes hurt.
pub const HIT: &str = "hit";
/// The window when the next press chains.
pub const COMBO: &str = "combo";

/// A named window in a move's clip (seconds from the clip's start; start = end is a single moment).
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Window {
    pub name: String,
    pub start: f32,
    pub end: f32,
}

impl Window {
    pub fn new(name: &str, start: f32, end: f32) -> Window {
        Window { name: name.into(), start, end }
    }
}

/// A press that leads to a move.
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Link {
    /// The action pressed (`light`, `heavy`, `fire`).
    pub input: String,
    /// The move it leads to.
    pub to: String,
}

impl Link {
    pub fn new(input: &str, to: &str) -> Link {
        Link { input: input.into(), to: to.into() }
    }
}

/// One move of a combo.
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Move {
    pub name: String,
    /// The ability it uses (its cost, cooldown and what its hits do).
    pub ability: String,
    /// The animation clip it plays.
    pub clip: String,
    /// Seconds (the clip's length).
    pub length: f32,
    pub windows: Vec<Window>,
    /// What each press during its combo window leads to.
    pub next: Vec<Link>,
}

/// A combo: its first moves (from standing) and the moves they lead to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ComboDef {
    pub name: String,
    pub start: Vec<Link>,
    pub moves: Vec<Move>,
    /// Seconds a press is remembered before its window opens.
    pub buffer: f32,
}

impl Default for ComboDef {
    fn default() -> ComboDef {
        ComboDef { name: String::new(), start: Vec::new(), moves: Vec::new(), buffer: 0.25 }
    }
}

impl ComboDef {
    pub fn find(&self, name: &str) -> Option<usize> {
        self.moves.iter().position(|m| m.name == name)
    }

    /// What's wrong in it, in plain words.
    pub fn problems(&self, book: &Book) -> Vec<String> {
        let mut out = Vec::new();
        for l in &self.start {
            if self.find(&l.to).is_none() {
                out.push(format!("{}: pressing {} leads to \"{}\", which isn't one of its moves", self.name, l.input, l.to));
            }
        }
        for m in &self.moves {
            if !m.ability.is_empty() && book.ability(&m.ability).is_none() {
                out.push(format!("{} › {}: there's no ability called \"{}\"", self.name, m.name, m.ability));
            }
            for l in &m.next {
                if self.find(&l.to).is_none() {
                    out.push(format!("{} › {}: pressing {} leads to \"{}\", which isn't one of its moves", self.name, m.name, l.input, l.to));
                }
            }
            if !m.next.is_empty() && !m.windows.iter().any(|w| w.name == COMBO) {
                out.push(format!("{} › {}: it leads on but has no combo window, so it never will", self.name, m.name));
            }
            for w in &m.windows {
                if w.end < w.start || w.start < 0.0 || w.end > m.length + 1e-4 {
                    out.push(format!("{} › {}: its {} window ({:.2} to {:.2} s) isn't inside the clip ({:.2} s)", self.name, m.name, w.name, w.start, w.end, m.length));
                }
            }
        }
        out
    }
}

/// What a combo did this step.
#[derive(Clone, Debug, PartialEq)]
pub enum ComboEvent {
    /// A move started: play its clip, use its ability.
    Started { step: String, ability: String, clip: String },
    /// A window opened.
    Opened(String),
    /// A window closed.
    Closed(String),
    /// The last move ended without a press: back to standing.
    Finished,
}

/// A fighter's place in a combo.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ComboRunner {
    /// The move under way (an index into the combo's moves).
    pub step: Option<usize>,
    /// Seconds into its clip.
    pub time: f32,
    /// The press waiting to be used and how old it is.
    pub buffered: Option<(String, f32)>,
    /// Windows open now.
    pub open: Vec<String>,
}

impl ComboRunner {
    /// A press of an action.
    pub fn press(&mut self, input: &str) {
        self.buffered = Some((input.to_string(), 0.0));
    }

    pub fn is_open(&self, window: &str) -> bool {
        self.open.iter().any(|w| w == window)
    }

    pub fn current<'a>(&self, def: &'a ComboDef) -> Option<&'a Move> {
        self.step.and_then(|k| def.moves.get(k))
    }

    /// Stops the combo (the move was refused, the fighter was hit or went down).
    pub fn stop(&mut self) -> Vec<ComboEvent> {
        let mut out: Vec<ComboEvent> = self.open.drain(..).map(ComboEvent::Closed).collect();
        if self.step.take().is_some() {
            out.push(ComboEvent::Finished);
        }
        self.time = 0.0;
        out
    }

    fn start(&mut self, def: &ComboDef, k: usize, out: &mut Vec<ComboEvent>) {
        out.extend(self.open.drain(..).map(ComboEvent::Closed));
        self.step = Some(k);
        self.time = 0.0;
        self.buffered = None;
        let m = &def.moves[k];
        out.push(ComboEvent::Started { step: m.name.clone(), ability: m.ability.clone(), clip: m.clip.clone() });
        self.sync(m, 0.0, 0.0, out);
    }

    /// Opens and closes windows for the clip going from `before` to `now`; a window passed whole in one step
    /// opens and closes (so a short hit still lands).
    fn sync(&mut self, m: &Move, before: f32, now: f32, out: &mut Vec<ComboEvent>) {
        for w in &m.windows {
            let inside = w.start <= now && now < w.end;
            let was = self.is_open(&w.name);
            if inside && !was {
                self.open.push(w.name.clone());
                out.push(ComboEvent::Opened(w.name.clone()));
            } else if !inside && was {
                self.open.retain(|o| o != &w.name);
                out.push(ComboEvent::Closed(w.name.clone()));
            } else if !inside && !was && w.start >= before && w.end <= now && now > before && (w.start > before || before == 0.0) {
                out.push(ComboEvent::Opened(w.name.clone()));
                out.push(ComboEvent::Closed(w.name.clone()));
            }
        }
    }

    /// Moves on by `dt` seconds. `clip_time`: the animation's own time in the move's clip (None: the runner's
    /// own clock).
    pub fn tick(&mut self, def: &ComboDef, dt: f32, clip_time: Option<f32>) -> Vec<ComboEvent> {
        let mut out = Vec::new();
        if let Some((_, age)) = &mut self.buffered {
            *age += dt;
        }
        match self.step {
            None => {
                if let Some((input, _)) = &self.buffered {
                    if let Some(k) = def.start.iter().find(|l| &l.input == input).and_then(|l| def.find(&l.to)) {
                        self.start(def, k, &mut out);
                        return out;
                    }
                }
            }
            Some(k) => {
                let Some(m) = def.moves.get(k).cloned() else {
                    return self.stop();
                };
                let before = self.time;
                let now = clip_time.unwrap_or(before + dt).max(before);
                self.time = now;
                // Passed the combo window whole this step (a long frame)? It still counts as open.
                let passed_combo = m.windows.iter().any(|w| w.name == COMBO && w.start <= now && w.end > before);
                self.sync(&m, before, now, &mut out);
                if let Some((input, _)) = self.buffered.clone() {
                    if self.is_open(COMBO) || passed_combo {
                        if let Some(next) = m.next.iter().find(|l| l.input == input).and_then(|l| def.find(&l.to)) {
                            self.start(def, next, &mut out);
                            return out;
                        }
                    }
                }
                if now >= m.length {
                    out.extend(self.stop());
                }
            }
        }
        if self.buffered.as_ref().is_some_and(|(_, age)| *age > def.buffer) {
            self.buffered = None;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Three slashes: light, light, then light or heavy for a finisher.
    pub fn three_hits() -> ComboDef {
        let mv = |name: &str, ability: &str, len: f32, next: Vec<Link>| Move {
            name: name.into(),
            ability: ability.into(),
            clip: format!("{name} clip"),
            length: len,
            windows: vec![Window::new(HIT, 0.15, 0.3), Window::new(COMBO, 0.3, 0.55), Window::new("trail", 0.1, 0.35)],
            next,
        };
        ComboDef {
            name: "Sword".into(),
            start: vec![Link::new("light", "Slash 1")],
            moves: vec![
                mv("Slash 1", "Light slash", 0.7, vec![Link::new("light", "Slash 2")]),
                mv("Slash 2", "Light slash", 0.7, vec![Link::new("light", "Slash 3"), Link::new("heavy", "Finisher")]),
                mv("Slash 3", "Light slash", 0.8, vec![]),
                mv("Finisher", "Heavy slash", 1.0, vec![]),
            ],
            buffer: 0.25,
        }
    }

    fn run(r: &mut ComboRunner, def: &ComboDef, secs: f32) -> Vec<ComboEvent> {
        let mut out = Vec::new();
        let steps = (secs * 60.0).round() as usize;
        for _ in 0..steps {
            out.extend(r.tick(def, 1.0 / 60.0, None));
        }
        out
    }

    fn started(ev: &[ComboEvent]) -> Vec<String> {
        ev.iter()
            .filter_map(|e| match e {
                ComboEvent::Started { step, .. } => Some(step.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn presses_in_the_window_chain_the_combo() {
        let def = three_hits();
        let mut r = ComboRunner::default();
        r.press("light");
        let ev = run(&mut r, &def, 0.4);
        assert_eq!(started(&ev), vec!["Slash 1"]);
        assert!(ev.contains(&ComboEvent::Opened(HIT.into())) && ev.contains(&ComboEvent::Closed(HIT.into())));
        assert!(r.is_open(COMBO));
        r.press("light");
        let ev = run(&mut r, &def, 1.0 / 60.0);
        assert_eq!(started(&ev), vec!["Slash 2"]);
        // Pressed a little early (0.1 s before the window): remembered, it chains when the window opens.
        run(&mut r, &def, 0.2);
        r.press("heavy");
        let ev = run(&mut r, &def, 0.2);
        assert_eq!(started(&ev), vec!["Finisher"]);
        let ev = run(&mut r, &def, 1.1);
        assert_eq!(ev.last(), Some(&ComboEvent::Finished));
        assert_eq!(r.step, None);
    }

    #[test]
    fn a_press_too_early_or_too_late_drops_the_combo() {
        let def = three_hits();
        let mut r = ComboRunner::default();
        r.press("light");
        run(&mut r, &def, 1.0 / 60.0);
        r.press("light");
        let ev = run(&mut r, &def, 0.9);
        assert_eq!(started(&ev), Vec::<String>::new(), "pressed at once: forgotten before the window");
        assert_eq!(ev.last(), Some(&ComboEvent::Finished));
        r.press("light");
        run(&mut r, &def, 0.6);
        r.press("light");
        let ev = run(&mut r, &def, 0.3);
        assert_eq!(started(&ev), vec!["Slash 1"], "after the window shut: it starts over instead of going on to Slash 2");
    }

    #[test]
    fn it_follows_the_animations_clock() {
        let def = three_hits();
        let mut r = ComboRunner::default();
        r.press("light");
        r.tick(&def, 0.016, None);
        // A hit stop: the animation stands still, so the hit window stays open however long the frames are.
        let ev = r.tick(&def, 0.016, Some(0.2));
        assert!(ev.contains(&ComboEvent::Opened(HIT.into())));
        for _ in 0..30 {
            assert!(r.tick(&def, 0.016, Some(0.2)).is_empty());
        }
        assert!(r.is_open(HIT));
        // A long frame jumps over the hit window: it still opens and closes, so the hit lands.
        let mut r = ComboRunner::default();
        r.press("light");
        r.tick(&def, 0.016, None);
        let ev = r.tick(&def, 0.4, Some(0.4));
        assert!(ev.contains(&ComboEvent::Opened(HIT.into())) && ev.contains(&ComboEvent::Closed(HIT.into())));
    }

    #[test]
    fn problems_are_explained() {
        let mut def = three_hits();
        def.moves[0].next.push(Link::new("heavy", "Uppercut"));
        def.moves[3].windows.push(Window::new("late", 0.9, 1.4));
        let p = def.problems(&Book::default());
        assert!(p.iter().any(|l| l.contains("\"Uppercut\", which isn't one of its moves")), "{p:?}");
        assert!(p.iter().any(|l| l.contains("late window")), "{p:?}");
        assert!(p.iter().any(|l| l.contains("no ability called \"Light slash\"")), "{p:?}");
    }
}
