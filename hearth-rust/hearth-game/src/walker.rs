//! Walking characters: the player (first person) and anything that walks (monsters, people), moved by physics'
//! character controller so they slide along walls, climb steps and stairs, and fall.

use glam::{Quat, Vec3};
use hearth_physics::Physics;
use hearth_world::{Children, Entity, Time, Transform, World};
use serde::{Deserialize, Serialize};

use crate::{Input, View};

/// Something that walks. Give it a `Body::Moved` and a capsule `Shape` too. Its game (input, or monster logic)
/// sets `wish`; the fixed steps move it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Walker {
    /// Where it wants to go along the ground, metres a second.
    pub wish: Vec3,
    /// Jump at the next chance (cleared when it jumps).
    pub jump: bool,
    /// How fast it's going up (+) or falling (-), metres a second.
    pub fall: f32,
    pub grounded: bool,
    /// The highest step it walks up (metres).
    pub step_height: f32,
    /// The steepest slope it walks up (degrees).
    pub max_slope: f32,
    /// Metres a second, each second.
    pub gravity: f32,
    /// Speed straight up when it jumps.
    pub jump_speed: f32,
}

impl Default for Walker {
    fn default() -> Walker {
        Walker { wish: Vec3::ZERO, jump: false, fall: 0.0, grounded: false, step_height: 0.35, max_slope: 46.0, gravity: 20.0, jump_speed: 6.0 }
    }
}

/// The player's controls for a walker: move and look with the game's actions, the camera (the walker's child
/// with a View) at eye height.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FirstPerson {
    /// Metres a second walking, sprinting and crouched.
    pub speed: f32,
    pub sprint_speed: f32,
    pub crouch_speed: f32,
    /// Degrees per unit of look.
    pub turn: f32,
    pub yaw: f32,
    pub pitch: f32,
    /// The camera's height above the walker's middle, standing and crouched.
    pub eye: f32,
    pub crouch_eye: f32,
}

impl Default for FirstPerson {
    fn default() -> FirstPerson {
        FirstPerson { speed: 4.0, sprint_speed: 6.5, crouch_speed: 1.8, turn: 1.0, yaw: 0.0, pitch: 0.0, eye: 0.7, crouch_eye: 0.1 }
    }
}

impl FirstPerson {
    /// The system (Game::new adds it to `update`): reads the controls each frame.
    pub fn system(w: &mut World) {
        let Some(input) = w.resource::<Input>() else { return };
        let (mx, my) = (input.axis("move_x"), input.axis("move_y"));
        let ((sx, mouse_x), (sy, mouse_y)) = (input.axis_parts("look_x"), input.axis_parts("look_y"));
        let (sprint, crouch, jump) = (input.held("sprint"), input.held("crouch"), input.pressed("jump"));
        let dt = w.resource::<Time>().map(|t| t.delta).unwrap_or(0.0);
        let players: Vec<Entity> = w.query::<FirstPerson>().map(|(e, _)| e).collect();
        for e in players {
            let Some(fp) = w.get_mut::<FirstPerson>(e) else { continue };
            fp.yaw -= (sx * 90.0 * dt + mouse_x) * fp.turn;
            fp.pitch = (fp.pitch + (sy * 90.0 * dt + mouse_y) * fp.turn).clamp(-88.0, 88.0);
            let fp = *fp;
            let speed = if crouch { fp.crouch_speed } else if sprint { fp.sprint_speed } else { fp.speed };
            let facing = Quat::from_rotation_z(fp.yaw.to_radians());
            let wish = (facing * Vec3::new(mx, my, 0.0)).clamp_length_max(1.0) * speed;
            if let Some(wk) = w.get_mut::<Walker>(e) {
                wk.wish = wish;
                wk.jump |= jump && !crouch;
            }
            // The camera: turned with the look, at eye height.
            let cam = w.get::<Children>(e).and_then(|c| c.0.iter().copied().find(|&c| w.has::<View>(c)));
            if let Some(t) = cam.and_then(|c| w.get_mut::<Transform>(c)) {
                t.rotation = facing * Quat::from_rotation_x(fp.pitch.to_radians());
                let eye = if crouch { fp.crouch_eye } else { fp.eye };
                t.translation = Vec3::new(0.0, 0.0, t.translation.z + (eye - t.translation.z) * (dt * 12.0).min(1.0));
            }
        }
    }
}

/// One fixed step for every walker (Game::tick runs it after the fixed systems).
pub fn step(w: &mut World, physics: &Physics, dt: f32) {
    let walkers: Vec<(Entity, Walker)> = w.query::<Walker>().map(|(e, k)| (e, *k)).collect();
    for (e, mut k) in walkers {
        if k.grounded && k.jump {
            k.fall = k.jump_speed;
            k.grounded = false;
        }
        k.jump = false;
        k.fall -= k.gravity * dt;
        let motion = Vec3::new(k.wish.x * dt, k.wish.y * dt, k.fall * dt);
        if let Some(r) = physics.walk(w, e, motion, dt, k.step_height, k.max_slope) {
            if r.grounded && k.fall < 0.0 {
                k.fall = 0.0;
            }
            // Head hit the ceiling: start falling.
            if k.fall > 0.0 && r.moved.z < motion.z * 0.5 {
                k.fall = 0.0;
            }
            k.grounded = r.grounded;
        }
        if let Some(slot) = w.get_mut::<Walker>(e) {
            *slot = k;
        }
    }
}
