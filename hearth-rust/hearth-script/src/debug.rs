//! Stepping through a script (the Lua editor's debugger, LuaIDE): stop points on lines; when the game reaches one,
//! the rest of that event or call is recorded line by line with every value in reach, and the game pauses so the
//! editor can step through it: Step (the next line), Step over (past what this line calls), Step out (back to what
//! called it), Back, and Continue (to the next stop point). A script's event runs in one go on the game's thread, so
//! the recording is exactly what it did; nothing runs twice.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use crate::interp::Scope;
use crate::value::Value;

/// One line the script ran.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub line: u32,
    /// How deep in calls (0: the event or call itself).
    pub depth: usize,
    /// The values in reach then (nearest first), shown as text.
    pub values: Vec<(String, String)>,
}

/// A recorded run from a stop point, and where the editor is in it.
#[derive(Debug, Clone, PartialEq)]
pub struct Trace {
    pub steps: Vec<Step>,
    pub at: usize,
    /// Stopped recording at the step limit (the run went on past it).
    pub cut_short: bool,
}

impl Trace {
    /// The line the editor shows (None: past the end; the game goes on).
    pub fn current(&self) -> Option<&Step> {
        self.steps.get(self.at)
    }

    fn go_to_first(&mut self, keep: impl Fn(&Step) -> bool) {
        self.at = (self.at + 1..self.steps.len()).find(|&j| keep(&self.steps[j])).unwrap_or(self.steps.len());
    }

    /// The next line, into calls.
    pub fn step(&mut self) {
        self.at = (self.at + 1).min(self.steps.len());
    }

    /// The next line at this depth or shallower (past what this line calls).
    pub fn step_over(&mut self) {
        let Some(d) = self.current().map(|s| s.depth) else { return };
        self.go_to_first(|s| s.depth <= d);
    }

    /// Back to what called this (the next line shallower).
    pub fn step_out(&mut self) {
        let Some(d) = self.current().map(|s| s.depth) else { return };
        self.go_to_first(|s| s.depth < d);
    }

    /// The line before.
    pub fn back(&mut self) {
        self.at = self.at.saturating_sub(1);
    }

    /// On to the next stop point (or the end).
    pub fn continue_to(&mut self, stops: &BTreeSet<u32>) {
        if self.current().is_none() {
            return;
        }
        self.go_to_first(|s| stops.contains(&s.line));
    }

    pub fn finished(&self) -> bool {
        self.at >= self.steps.len()
    }
}

/// A script's stop points and what it's recording (shared with its interpreter while it runs).
#[derive(Debug, Default)]
pub struct Debug {
    pub stops: BTreeSet<u32>,
    recording: Option<Vec<Step>>,
    pub paused: Option<Trace>,
    cut_short: bool,
}

/// Steps one recording keeps (a loop that runs long is cut there, and says so).
pub const MAX_STEPS: usize = 20_000;

/// The values in reach in a scope, nearest first, without the built-in functions (the outermost scope).
pub fn values_in(scope: &Rc<RefCell<Scope>>) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut s = Some(scope.clone());
    while let Some(sc) = s {
        let b = sc.borrow();
        let Some(parent) = b.parent.clone() else { break }; // the outermost holds the built-ins
        let mut here: Vec<(String, String)> = b
            .vars
            .iter()
            .filter(|(_, v)| !matches!(v, Value::Func(..) | Value::Native(..)))
            .filter(|(n, _)| !out.iter().any(|(o, _)| o == *n))
            .map(|(n, v)| {
                let mut t = v.to_string();
                if t.chars().count() > 80 {
                    t = t.chars().take(79).collect::<String>() + "…";
                }
                (n.clone(), t)
            })
            .collect();
        here.sort();
        out.extend(here);
        drop(b);
        s = Some(parent);
    }
    out
}

impl Debug {
    /// The interpreter is about to run `line`.
    pub fn at_line(&mut self, line: u32, depth: usize, scope: &Rc<RefCell<Scope>>) {
        match &mut self.recording {
            Some(steps) => {
                if steps.len() < MAX_STEPS {
                    steps.push(Step { line, depth, values: values_in(scope) });
                } else {
                    self.cut_short = true;
                }
            }
            None if self.paused.is_none() && self.stops.contains(&line) => {
                self.recording = Some(vec![Step { line, depth, values: values_in(scope) }]);
                self.cut_short = false;
            }
            None => {}
        }
    }

    /// The event or call finished: what was recorded is ready to step through.
    pub fn finish(&mut self) {
        if let Some(steps) = self.recording.take() {
            // depths relative to where it stopped, so Step out from the first line leaves the call it's in
            let base = steps.iter().map(|s| s.depth).min().unwrap_or(0);
            let steps = steps.into_iter().map(|s| Step { depth: s.depth - base, ..s }).collect();
            self.paused = Some(Trace { steps, at: 0, cut_short: self.cut_short });
        }
    }
}
