//! Game states: where the game is (the main menu, loading, playing, paused...), as a stack so a pause menu goes on
//! top of play and comes off again. A world resource.

/// One state, and whether gameplay (the fixed steps and physics) runs under it.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub name: String,
    /// Gameplay stops while this is on top (pause menus, the main menu).
    pub pauses: bool,
}

#[derive(Clone, Debug, Default)]
pub struct GameStates {
    stack: Vec<State>,
    /// Changes since last frame, oldest first: ("entered" | "left", name). Read and cleared by the game.
    pub changes: Vec<(&'static str, String)>,
}

impl GameStates {
    pub fn push(&mut self, name: &str, pauses: bool) {
        self.stack.push(State { name: name.to_string(), pauses });
        self.changes.push(("entered", name.to_string()));
    }

    pub fn pop(&mut self) -> Option<State> {
        let s = self.stack.pop()?;
        self.changes.push(("left", s.name.clone()));
        Some(s)
    }

    /// Swaps the whole stack for one state (the main menu to playing).
    pub fn switch(&mut self, name: &str, pauses: bool) {
        while self.pop().is_some() {}
        self.push(name, pauses);
    }

    pub fn current(&self) -> Option<&str> {
        self.stack.last().map(|s| s.name.as_str())
    }

    /// The state is anywhere on the stack (playing, under a pause menu).
    pub fn has(&self, name: &str) -> bool {
        self.stack.iter().any(|s| s.name == name)
    }

    pub fn paused(&self) -> bool {
        self.stack.last().is_some_and(|s| s.pauses)
    }
}
