//! Tweens: smooth changes over time (a door swinging open, a lift rising, a pickup bobbing), with easing.
//! Saved in levels.

use glam::{Quat, Vec3};
use hearth_world::{Time, Transform, World};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ease {
    Linear,
    /// Starts slow.
    In,
    /// Ends slow.
    Out,
    /// Both.
    InOut,
    /// Overshoots and settles back.
    Back,
    /// Bounces at the end.
    Bounce,
}

impl Ease {
    pub fn apply(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Ease::Linear => t,
            Ease::In => t * t * t,
            Ease::Out => 1.0 - (1.0 - t).powi(3),
            Ease::InOut => {
                if t < 0.5 {
                    4.0 * t * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
                }
            }
            Ease::Back => {
                let (c1, c3) = (1.70158, 2.70158);
                1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2)
            }
            Ease::Bounce => {
                let (n, d) = (7.5625, 2.75);
                if t < 1.0 / d {
                    n * t * t
                } else if t < 2.0 / d {
                    let t = t - 1.5 / d;
                    n * t * t + 0.75
                } else if t < 2.5 / d {
                    let t = t - 2.25 / d;
                    n * t * t + 0.9375
                } else {
                    let t = t - 2.625 / d;
                    n * t * t + 0.984375
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Change {
    /// Position (relative to the parent).
    Move { from: Vec3, to: Vec3 },
    /// Turn, as degrees round x, y and z.
    Turn { from: Vec3, to: Vec3 },
    Size { from: Vec3, to: Vec3 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Repeat {
    Once,
    /// From the start again.
    Loop,
    /// There and back.
    PingPong,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tween {
    pub change: Change,
    /// Seconds.
    pub duration: f32,
    pub ease: Ease,
    pub repeat: Repeat,
    /// Seconds before it starts.
    #[serde(default)]
    pub delay: f32,
    /// Seconds in (counting the delay).
    #[serde(default)]
    pub time: f32,
    #[serde(default = "yes")]
    pub playing: bool,
}

fn yes() -> bool {
    true
}

impl Tween {
    pub fn new(change: Change, duration: f32) -> Tween {
        Tween { change, duration, ease: Ease::InOut, repeat: Repeat::Once, delay: 0.0, time: 0.0, playing: true }
    }

    /// 0 to 1 along the change, with the repeat and easing.
    pub fn progress(&self) -> f32 {
        let t = ((self.time - self.delay) / self.duration.max(1e-4)).max(0.0);
        let along = match self.repeat {
            Repeat::Once => t.min(1.0),
            Repeat::Loop => t.fract(),
            Repeat::PingPong => {
                let k = t % 2.0;
                if k > 1.0 {
                    2.0 - k
                } else {
                    k
                }
            }
        };
        self.ease.apply(along)
    }

    pub fn finished(&self) -> bool {
        self.repeat == Repeat::Once && self.time >= self.delay + self.duration
    }
}

/// The tweens on an entity (several can run at once: move and turn together).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Tweens(pub Vec<Tween>);

/// The system (Game::new adds it to `update`).
pub fn system(w: &mut World) {
    let dt = w.resource::<Time>().map(|t| t.delta).unwrap_or(0.0);
    let list: Vec<_> = w.query::<Tweens>().map(|(e, _)| e).collect();
    for e in list {
        let Some(ts) = w.get_mut::<Tweens>(e) else { continue };
        let mut changes = Vec::new();
        for t in &mut ts.0 {
            if t.playing {
                t.time += dt;
            }
            changes.push((t.change, t.progress()));
        }
        if let Some(tr) = w.get_mut::<Transform>(e) {
            for (c, p) in changes {
                match c {
                    Change::Move { from, to } => tr.translation = from.lerp(to, p),
                    Change::Turn { from, to } => {
                        let d = from.lerp(to, p) * (std::f32::consts::PI / 180.0);
                        tr.rotation = Quat::from_euler(glam::EulerRot::XYZ, d.x, d.y, d.z);
                    }
                    Change::Size { from, to } => tr.scale = from.lerp(to, p),
                }
            }
        }
    }
}
