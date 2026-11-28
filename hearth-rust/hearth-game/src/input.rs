//! Keyboard, mouse and controllers, read as named actions so a game (and the player) can rebind them.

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
}

impl Input {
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

    pub fn bindings(&self, action: &str) -> &[Control] {
        self.actions.get(action).map(|v| v.as_slice()).unwrap_or(&[])
    }

    // What the window and controllers report.

    pub fn set(&mut self, control: Control, down: bool) {
        if down {
            if self.held.insert(control) {
                self.pressed.insert(control);
            }
        } else if self.held.remove(&control) {
            self.released.insert(control);
        }
    }

    pub fn set_pad_axis(&mut self, axis: PadAxis, value: f32) {
        self.pad.insert(axis, value.clamp(-1.0, 1.0));
    }

    pub fn mouse_motion(&mut self, dx: f32, dy: f32) {
        self.mouse += Vec2::new(dx, dy);
    }

    /// Lets go of everything (the window lost focus, a controller was unplugged).
    pub fn release_all(&mut self) {
        for c in std::mem::take(&mut self.held) {
            self.released.insert(c);
        }
        self.pad.clear();
    }

    /// Clears this frame's presses, releases and mouse movement (done by `Game::tick`).
    pub fn end_frame(&mut self) {
        self.pressed.clear();
        self.released.clear();
        self.mouse = Vec2::ZERO;
        self.wheel = 0.0;
    }

    // What the game reads.

    pub fn is_held(&self, control: Control) -> bool {
        self.held.contains(&control)
    }

    /// The action's controls are held down.
    pub fn held(&self, action: &str) -> bool {
        self.bindings(action).iter().any(|c| self.held.contains(c))
    }

    /// The action was pressed this frame.
    pub fn pressed(&self, action: &str) -> bool {
        self.bindings(action).iter().any(|c| self.pressed.contains(c))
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
        for s in self.axes.get(name).map(|v| v.as_slice()).unwrap_or(&[]) {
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
