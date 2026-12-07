//! Keyboard, mouse, controllers and touch, read as named actions so a game (and the player) can rebind them.
//!
//! Input contexts (O3DE's input contexts): a game pushes "menu", "driving" or "map" and that context's own bindings
//! win while it's on top; one that blocks below turns off every action it doesn't bind itself (a pause menu
//! stops "fire"). Touch screens give touches, gestures (tap, double tap, long press, swipe, pinch, two-finger
//! drag) and, switched on, an on-screen controller (`touch.rs`).

use std::collections::{HashMap, HashSet};

use glam::Vec2;
pub use winit::event::MouseButton;
pub use winit::keyboard::KeyCode;

/// A controller button (the Xbox layout's places: South is A on Xbox, Cross on PlayStation).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PadButton {
    South,
    East,
    West,
    North,
    LeftBumper,
    RightBumper,
    LeftTrigger,
    RightTrigger,
    Select,
    Start,
    Home,
    LeftStick,
    RightStick,
    Up,
    Down,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PadAxis {
    LeftX,
    LeftY,
    RightX,
    RightY,
    LeftTrigger,
    RightTrigger,
}

/// Something that can be held down.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Control {
    Key(KeyCode),
    Mouse(MouseButton),
    Pad(PadButton),
}

/// Keys a person can name (in the console's `bind`, in settings files): letters, digits, F1 to F12, the arrows,
/// the number pad and the usual others.
pub const NAMED_KEYS: &[KeyCode] = {
    use KeyCode::*;
    &[
        KeyA, KeyB, KeyC, KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM, KeyN, KeyO, KeyP, KeyQ, KeyR, KeyS, KeyT, KeyU, KeyV, KeyW, KeyX, KeyY, KeyZ,
        Digit0, Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9,
        F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12,
        ArrowUp, ArrowDown, ArrowLeft, ArrowRight, Space, Tab, Enter, Escape, Backspace, Insert, Delete, Home, End, PageUp, PageDown,
        ShiftLeft, ShiftRight, ControlLeft, ControlRight, AltLeft, AltRight, CapsLock,
        Minus, Equal, BracketLeft, BracketRight, Semicolon, Quote, Comma, Period, Slash, Backslash,
        Numpad0, Numpad1, Numpad2, Numpad3, Numpad4, Numpad5, Numpad6, Numpad7, Numpad8, Numpad9, NumpadAdd, NumpadSubtract, NumpadMultiply, NumpadDivide, NumpadEnter, NumpadDecimal,
    ]
};

/// A key's name for people: "A", "1", "F5", "Space", "ArrowUp", "Numpad1".
pub fn key_name(k: KeyCode) -> String {
    let d = format!("{k:?}");
    d.strip_prefix("Key").or_else(|| d.strip_prefix("Digit")).filter(|r| !r.is_empty()).map(str::to_string).unwrap_or(d)
}

/// The key a person named (any case; "a", "KeyA", "1", "digit1", "f5", "space", "up" all work).
pub fn key_named(name: &str) -> Option<KeyCode> {
    let n = name.trim().to_ascii_lowercase();
    let n = match n.as_str() {
        "up" | "down" | "left" | "right" => format!("arrow{n}"),
        "esc" => "escape".into(),
        "return" => "enter".into(),
        "ctrl" | "control" => "controlleft".into(),
        "shift" => "shiftleft".into(),
        "alt" => "altleft".into(),
        _ => n,
    };
    NAMED_KEYS.iter().copied().find(|&k| key_name(k).to_ascii_lowercase() == n || format!("{k:?}").to_ascii_lowercase() == n)
}

/// Where an axis (a value from -1 to 1, like "move_x") comes from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AxisSource {
    /// A stick or trigger, times a scale (-1 flips it).
    Pad(PadAxis, f32),
    /// Two controls: one for -1, one for +1.
    Keys { minus: Control, plus: Control },
    /// The mouse's movement this frame (pixels), times a scale. Not limited to -1..1.
    MouseX(f32),
    MouseY(f32),
}

#[derive(Clone, Debug, Default)]
pub struct Input {
    held: HashSet<Control>,
    pressed: HashSet<Control>,
    released: HashSet<Control>,
    pad: HashMap<PadAxis, f32>,
    mouse: Vec2,
    /// Where the mouse pointer is in the window (pixels).
    pub cursor: Vec2,
    /// The scroll wheel this frame (lines; up is positive).
    pub wheel: f32,
    actions: HashMap<String, Vec<Control>>,
    axes: HashMap<String, Vec<AxisSource>>,
    /// Stick movement smaller than this is ignored (worn sticks drift).
    pub deadzone: f32,
    /// Input contexts, bottom first: (name, blocks what's below).
    contexts: Vec<(String, bool)>,
    context_actions: HashMap<String, HashMap<String, Vec<Control>>>,
    context_axes: HashMap<String, HashMap<String, Vec<AxisSource>>>,
    /// Fingers on the screen, this frame's gestures and the on-screen controller.
    pub touch: crate::touch::Touches,
    /// The window's size in pixels (for touch distances and the on-screen controller).
    pub screen: Vec2,
    /// Seconds since the game started (for taps and long presses).
    pub time: f32,
    /// A controller was used last (not the keyboard or mouse): interfaces show controller prompts.
    pub gamepad: bool,
    /// Rumbles asked for this frame (the window plays them on every controller that can rumble).
    rumbles: Vec<Rumble>,
    /// The player turned rumble off (the game's settings).
    pub rumble_off: bool,
}

/// A controller rumble: how hard the big (strong, low) and small (weak, high) motors shake, 0 to 1, and for how long.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rumble {
    pub strong: f32,
    pub weak: f32,
    pub seconds: f32,
}

impl Input {
    /// Shakes the controllers: the big motor `strong`, the small one `weak` (0 to 1), for `seconds` (a hit: 0.6, 0.3,
    /// 0.2; an explosion: 1, 1, 0.6). Nothing when the player turned rumble off.
    pub fn rumble(&mut self, strong: f32, weak: f32, seconds: f32) {
        if self.rumble_off || seconds <= 0.0 || (strong <= 0.0 && weak <= 0.0) {
            return;
        }
        self.rumbles.push(Rumble { strong: strong.clamp(0.0, 1.0), weak: weak.clamp(0.0, 1.0), seconds: seconds.min(10.0) });
    }

    /// The rumbles asked for since the last call (the window takes them each frame).
    pub fn take_rumbles(&mut self) -> Vec<Rumble> {
        std::mem::take(&mut self.rumbles)
    }

    /// No bindings at all.
    pub fn new() -> Input {
        Input { deadzone: 0.15, ..Input::default() }
    }

    /// The usual bindings for a first- or third-person game, on keyboard and mouse and on a controller:
    /// move_x, move_y, look_x, look_y, jump, fire, aim, interact, crouch, sprint, reload, menu, map.
    pub fn game_defaults() -> Input {
        use AxisSource as A;
        use Control::{Key, Mouse, Pad};
        let keys = |minus, plus| A::Keys { minus: Key(minus), plus: Key(plus) };
        let mut i = Input::new();
        for (name, sources) in [
            ("move_x", vec![keys(KeyCode::KeyA, KeyCode::KeyD), keys(KeyCode::ArrowLeft, KeyCode::ArrowRight), A::Pad(PadAxis::LeftX, 1.0)]),
            ("move_y", vec![keys(KeyCode::KeyS, KeyCode::KeyW), keys(KeyCode::ArrowDown, KeyCode::ArrowUp), A::Pad(PadAxis::LeftY, 1.0)]),
            ("look_x", vec![A::MouseX(0.1), A::Pad(PadAxis::RightX, 2.5)]),
            ("look_y", vec![A::MouseY(-0.1), A::Pad(PadAxis::RightY, 2.5)]),
        ] {
            for s in sources {
                i.bind_axis(name, s);
            }
        }
        for (name, controls) in [
            ("jump", vec![Key(KeyCode::Space), Pad(PadButton::South)]),
            ("fire", vec![Mouse(MouseButton::Left), Pad(PadButton::RightTrigger)]),
            ("aim", vec![Mouse(MouseButton::Right), Pad(PadButton::LeftTrigger)]),
            ("interact", vec![Key(KeyCode::KeyE), Pad(PadButton::West)]),
            ("crouch", vec![Key(KeyCode::ControlLeft), Key(KeyCode::KeyC), Pad(PadButton::East)]),
            ("sprint", vec![Key(KeyCode::ShiftLeft), Pad(PadButton::LeftStick)]),
            ("reload", vec![Key(KeyCode::KeyR), Pad(PadButton::North)]),
            ("menu", vec![Key(KeyCode::Escape), Pad(PadButton::Start)]),
            ("map", vec![Key(KeyCode::Tab), Pad(PadButton::Select)]),
        ] {
            for c in controls {
                i.bind(name, c);
            }
        }
        i
    }

    pub fn bind(&mut self, action: &str, control: Control) {
        let list = self.actions.entry(action.to_string()).or_default();
        if !list.contains(&control) {
            list.push(control);
        }
    }

    pub fn bind_axis(&mut self, axis: &str, source: AxisSource) {
        self.axes.entry(axis.to_string()).or_default().push(source);
    }

    /// Takes every binding off an action or axis (to rebind it).
    pub fn unbind(&mut self, name: &str) {
        self.actions.remove(name);
        self.axes.remove(name);
    }

    /// The controls for an action now: the top context's own, else (unless a context blocks below) the next
    /// one down, ending with the usual bindings.
    pub fn bindings(&self, action: &str) -> &[Control] {
        for (name, blocks) in self.contexts.iter().rev() {
            if let Some(list) = self.context_actions.get(name).and_then(|m| m.get(action)) {
                return list;
            }
            if *blocks {
                return &[];
            }
        }
        self.actions.get(action).map(|v| v.as_slice()).unwrap_or(&[])
    }

    fn axis_sources(&self, axis: &str) -> &[AxisSource] {
        for (name, blocks) in self.contexts.iter().rev() {
            if let Some(list) = self.context_axes.get(name).and_then(|m| m.get(axis)) {
                return list;
            }
            if *blocks {
                return &[];
            }
        }
        self.axes.get(axis).map(|v| v.as_slice()).unwrap_or(&[])
    }

    /// Binds a control to an action inside a context (used only while that context is on).
    pub fn bind_in(&mut self, context: &str, action: &str, control: Control) {
        let list = self.context_actions.entry(context.to_string()).or_default().entry(action.to_string()).or_default();
        if !list.contains(&control) {
            list.push(control);
        }
    }

    pub fn bind_axis_in(&mut self, context: &str, axis: &str, source: AxisSource) {
        self.context_axes.entry(context.to_string()).or_default().entry(axis.to_string()).or_default().push(source);
    }

    /// Turns a context on (on top). `blocks_below`: actions it doesn't bind do nothing while it's on.
    pub fn push_context(&mut self, name: &str, blocks_below: bool) {
        self.contexts.retain(|(n, _)| n != name);
        self.contexts.push((name.to_string(), blocks_below));
    }

    /// Turns a context off (wherever it is in the stack).
    pub fn pop_context(&mut self, name: &str) {
        self.contexts.retain(|(n, _)| n != name);
    }

    /// The contexts on, bottom first.
    pub fn contexts(&self) -> Vec<&str> {
        self.contexts.iter().map(|(n, _)| n.as_str()).collect()
    }

    // Touch screens (the window reports these).

    pub fn touch_down(&mut self, id: u64, at: Vec2) {
        let screen = self.screen_size();
        if let Some(press) = self.touch.down(id, at, self.time, screen) {
            self.apply_pad(press);
        }
    }

    pub fn touch_move(&mut self, id: u64, at: Vec2) {
        let screen = self.screen_size();
        if let Some(press) = self.touch.moved(id, at, screen) {
            self.apply_pad(press);
        }
    }

    pub fn touch_up(&mut self, id: u64, at: Vec2) {
        let screen = self.screen_size();
        if let Some(press) = self.touch.up(id, at, self.time, screen) {
            self.apply_pad(press);
        }
    }

    fn apply_pad(&mut self, p: crate::touch::PadChange) {
        match p {
            crate::touch::PadChange::Stick(v) => {
                self.set_pad_axis(PadAxis::LeftX, v.x);
                self.set_pad_axis(PadAxis::LeftY, v.y);
            }
            crate::touch::PadChange::Button(b, down) => self.set(Control::Pad(b), down),
        }
    }

    /// The screen size, or a usual one before the window has said.
    pub fn screen_size(&self) -> Vec2 {
        if self.screen.x > 0.0 && self.screen.y > 0.0 {
            self.screen
        } else {
            Vec2::new(1280.0, 720.0)
        }
    }

    /// Moves the clock on (Game::tick does this): long presses are noticed here.
    pub fn advance(&mut self, dt: f32) {
        self.time += dt.max(0.0);
        let screen = self.screen_size();
        self.touch.advance(self.time, screen);
    }

    /// This frame's gestures.
    pub fn gestures(&self) -> &[crate::touch::Gesture] {
        self.touch.gestures()
    }

    // What the window and controllers report.

    pub fn set(&mut self, control: Control, down: bool) {
        if down {
            self.gamepad = matches!(control, Control::Pad(_));
        }
        if down {
            if self.held.insert(control) {
                self.pressed.insert(control);
            }
        } else if self.held.remove(&control) {
            self.released.insert(control);
        }
    }

    pub fn set_pad_axis(&mut self, axis: PadAxis, value: f32) {
        if value.abs() > 0.5 {
            self.gamepad = true;
        }
        self.pad.insert(axis, value.clamp(-1.0, 1.0));
    }

    pub fn mouse_motion(&mut self, dx: f32, dy: f32) {
        if dx.abs() + dy.abs() > 2.0 {
            self.gamepad = false;
        }
        self.mouse += Vec2::new(dx, dy);
    }

    /// Lets go of everything (the window lost focus, a controller was unplugged).
    pub fn release_all(&mut self) {
        for c in std::mem::take(&mut self.held) {
            self.released.insert(c);
        }
        self.pad.clear();
        self.touch.cancel_all();
    }

    /// Clears this frame's presses, releases and mouse movement (done by `Game::tick`).
    pub fn end_frame(&mut self) {
        self.pressed.clear();
        self.released.clear();
        self.mouse = Vec2::ZERO;
        self.wheel = 0.0;
        self.touch.end_frame();
    }

    // What the game reads.

    pub fn is_held(&self, control: Control) -> bool {
        self.held.contains(&control)
    }

    /// The control went down this frame.
    pub fn just_pressed(&self, control: Control) -> bool {
        self.pressed.contains(&control)
    }

    /// The action's controls are held down.
    pub fn held(&self, action: &str) -> bool {
        self.bindings(action).iter().any(|c| self.held.contains(c))
    }

    /// The action was pressed this frame.
    pub fn pressed(&self, action: &str) -> bool {
        self.bindings(action).iter().any(|c| self.pressed.contains(c))
    }

    /// Every action held now, by name (what a co-op client sends its host).
    pub fn held_actions(&self) -> Vec<String> {
        let mut names: Vec<&String> = self.actions.keys().chain(self.context_actions.values().flat_map(|m| m.keys())).collect();
        names.sort();
        names.dedup();
        names.into_iter().filter(|n| self.held(n)).cloned().collect()
    }

    /// Every axis that isn't at rest now, by name (keys and sticks; the mouse's movement is added in).
    pub fn moving_axes(&self) -> Vec<(String, f32)> {
        let mut names: Vec<&String> = self.axes.keys().chain(self.context_axes.values().flat_map(|m| m.keys())).collect();
        names.sort();
        names.dedup();
        names.into_iter().map(|n| (n.clone(), self.axis(n))).filter(|(_, v)| *v != 0.0).collect()
    }

    /// The action was let go this frame.
    pub fn released(&self, action: &str) -> bool {
        self.bindings(action).iter().any(|c| self.released.contains(c))
    }

    fn stick(&self, a: PadAxis) -> f32 {
        let v = self.pad.get(&a).copied().unwrap_or(0.0);
        let dz = self.deadzone.clamp(0.0, 0.9);
        if v.abs() <= dz {
            0.0
        } else {
            v.signum() * (v.abs() - dz) / (1.0 - dz)
        }
    }

    /// An axis. Keys give -1 to 1; a stick gives -1 to 1 times its scale (look speed), and whichever is pushed
    /// further wins; the mouse adds its movement on top.
    pub fn axis(&self, name: &str) -> f32 {
        let (held, mouse) = self.axis_parts(name);
        held + mouse
    }

    /// An axis in two parts: (keys and sticks, which are per second; the mouse, which is per frame).
    pub fn axis_parts(&self, name: &str) -> (f32, f32) {
        let (mut keys, mut stick, mut mouse) = (0.0f32, 0.0f32, 0.0f32);
        for s in self.axis_sources(name) {
            match *s {
                AxisSource::Pad(a, scale) => stick += self.stick(a) * scale,
                AxisSource::Keys { minus, plus } => keys += (self.held.contains(&plus) as i32 - self.held.contains(&minus) as i32) as f32,
                AxisSource::MouseX(scale) => mouse += self.mouse.x * scale,
                AxisSource::MouseY(scale) => mouse += self.mouse.y * scale,
            }
        }
        let keys = keys.clamp(-1.0, 1.0);
        (if stick.abs() > keys.abs() { stick } else { keys }, mouse)
    }
}

/// A control by what someone calls it: one of the game's actions (its first control now), a key ("W", "Space",
/// "Left"), a mouse button ("mouse left") or a controller button ("pad south", "pad start").
pub fn control_named(input: &Input, name: &str) -> Option<Control> {
    let n = name.trim();
    if let Some(c) = input.bindings(n).first() {
        return Some(*c);
    }
    let lower = n.to_ascii_lowercase();
    if let Some(b) = lower.strip_prefix("mouse ") {
        return match b.trim() {
            "left" => Some(Control::Mouse(MouseButton::Left)),
            "right" => Some(Control::Mouse(MouseButton::Right)),
            "middle" => Some(Control::Mouse(MouseButton::Middle)),
            _ => None,
        };
    }
    if let Some(b) = lower.strip_prefix("pad ") {
        use PadButton::*;
        let all = [South, East, West, North, LeftBumper, RightBumper, LeftTrigger, RightTrigger, Select, Start, Home, LeftStick, RightStick, Up, Down, Left, Right];
        let want: String = b.chars().filter(|c| c.is_alphanumeric()).collect();
        return all.into_iter().find(|p| format!("{p:?}").to_ascii_lowercase() == want).map(Control::Pad);
    }
    key_named(n).map(Control::Key)
}

/// Controls held for a while on someone's behalf: Claude playing the game through the editor's link ("Let Claude
/// drive"). Each is held for its seconds (at most ten) and let go after; a person's own keys still work beside it.
#[derive(Clone, Debug, Default)]
pub struct Driven {
    holds: Vec<(Control, f32)>,
}

impl Driven {
    pub fn hold(&mut self, c: Control, seconds: f32) {
        self.holds.retain(|(h, _)| *h != c);
        self.holds.push((c, seconds.clamp(0.0, 10.0)));
    }

    /// One frame: what's held is down (pressed on its first frame), what's run out is let go.
    pub fn step(&mut self, input: &mut Input, dt: f32) {
        for (c, left) in &mut self.holds {
            if *left > 0.0 && !input.is_held(*c) {
                input.set(*c, true);
            }
            *left -= dt;
            if *left <= 0.0 {
                input.set(*c, false);
            }
        }
        self.holds.retain(|(_, left)| *left > 0.0);
    }

    /// Lets everything go (Stop, or driving turned off).
    pub fn release(&mut self, input: &mut Input) {
        for (c, _) in self.holds.drain(..) {
            input.set(c, false);
        }
    }

    pub fn holding(&self) -> Vec<(Control, f32)> {
        self.holds.clone()
    }
}

#[cfg(test)]
mod drive_tests {
    use super::*;

    #[test]
    fn claude_holds_controls_for_their_seconds_then_lets_go() {
        let mut i = Input::new();
        i.bind("jump", Control::Key(KeyCode::Space));
        assert_eq!(control_named(&i, "jump"), Some(Control::Key(KeyCode::Space)), "an action is its control");
        assert_eq!(control_named(&i, "W"), Some(Control::Key(KeyCode::KeyW)));
        assert_eq!(control_named(&i, "mouse left"), Some(Control::Mouse(MouseButton::Left)));
        assert_eq!(control_named(&i, "pad south"), Some(Control::Pad(PadButton::South)));
        assert_eq!(control_named(&i, "pad left bumper"), Some(Control::Pad(PadButton::LeftBumper)));
        assert_eq!(control_named(&i, "nothing like it"), None);
        let mut d = Driven::default();
        d.hold(Control::Key(KeyCode::KeyW), 0.45);
        d.hold(Control::Key(KeyCode::Space), 60.0);
        assert_eq!(d.holding()[1].1, 10.0, "at most ten seconds");
        d.step(&mut i, 0.1);
        assert!(i.is_held(Control::Key(KeyCode::KeyW)) && i.just_pressed(Control::Key(KeyCode::KeyW)));
        assert!(i.pressed("jump"));
        i.end_frame();
        for _ in 0..4 {
            d.step(&mut i, 0.1);
            i.end_frame();
        }
        assert!(!i.is_held(Control::Key(KeyCode::KeyW)), "let go after its half second");
        assert!(i.is_held(Control::Key(KeyCode::Space)));
        d.release(&mut i);
        assert!(!i.is_held(Control::Key(KeyCode::Space)) && d.holding().is_empty());
    }
}

#[cfg(test)]
mod rumble_tests {
    use super::*;

    #[test]
    fn rumbles_are_kept_for_the_window_within_limits_and_never_when_turned_off() {
        let mut i = Input::new();
        i.rumble(2.0, 0.3, 0.2);
        i.rumble(0.0, 0.0, 1.0);
        i.rumble(1.0, 1.0, 60.0);
        let got = i.take_rumbles();
        assert_eq!(got, vec![Rumble { strong: 1.0, weak: 0.3, seconds: 0.2 }, Rumble { strong: 1.0, weak: 1.0, seconds: 10.0 }], "too hard is full, nothing is nothing, too long is ten seconds");
        assert!(i.take_rumbles().is_empty(), "each one once");
        i.rumble_off = true;
        i.rumble(1.0, 1.0, 0.5);
        assert!(i.take_rumbles().is_empty(), "off is off");
    }
}
