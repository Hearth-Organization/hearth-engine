//! Cameras beyond the plain one (O3DE's Camera, CameraFramework and StartingPointCamera): following a thing from
//! behind (third person), orbiting around it with the look controls, shaking (hits, explosions, low sanity), and
//! blending smoothly from one camera to another. Follow and Orbit keep the camera out of walls with a physics ray.
//!
//! Put `Follow` or `Orbit` on an entity with a `View` (not a child of anything), naming what it watches. `Shake`
//! on a camera shakes it; `shake(world, amount)` shakes whichever camera is showing. `Cameras` (a resource) says
//! which camera shows: `cut_to` or `blend_to`. The console's `camera_shake` (0 to 1) turns shaking down for people
//! who'd rather not have it.

use glam::{Mat3, Quat, Vec3};
use hearth_physics::Physics;
use hearth_render::Camera;
use hearth_world::{Entity, Parent, Time, Transform, World};
use serde::{Deserialize, Serialize};

use crate::{Input, View};

/// Follows a thing from behind and above, turning with it, catching up over `lag` seconds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Follow {
    /// The name of what it follows.
    pub target: String,
    /// Where the camera sits, in the target's facing: x right, y ahead, z up (behind and above is negative y).
    pub offset: Vec3,
    /// The point on the target it looks at.
    pub look_at: Vec3,
    /// Seconds to catch up (0 = fixed to it).
    pub lag: f32,
    /// Turns round as the target turns (else keeps its own direction, like a top-down camera).
    pub turn_with_target: bool,
    /// Comes in closer instead of going through walls.
    pub keep_clear: bool,
}

impl Default for Follow {
    fn default() -> Follow {
        Follow { target: String::new(), offset: Vec3::new(0.0, -4.0, 1.8), look_at: Vec3::new(0.0, 0.0, 1.0), lag: 0.15, turn_with_target: true, keep_clear: true }
    }
}

/// Circles a thing, turned with the look controls (mouse, right stick) and zoomed with the `zoom` control.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Orbit {
    pub target: String,
    pub look_at: Vec3,
    pub distance: f32,
    pub min_distance: f32,
    pub max_distance: f32,
    /// Degrees round (0 = looking north, along +y) and down (positive looks down on it).
    pub yaw: f32,
    pub pitch: f32,
    pub min_pitch: f32,
    pub max_pitch: f32,
    /// Degrees per unit of look (0 = the controls don't turn it).
    pub turn: f32,
    pub keep_clear: bool,
}

impl Default for Orbit {
    fn default() -> Orbit {
        Orbit { target: String::new(), look_at: Vec3::new(0.0, 0.0, 1.0), distance: 6.0, min_distance: 1.5, max_distance: 20.0, yaw: 0.0, pitch: 20.0, min_pitch: -30.0, max_pitch: 80.0, turn: 1.0, keep_clear: true }
    }
}

/// Shakes a camera. `trauma` (0 to 1) is how hard; it wears off by `recovery` a second. The shake grows with
/// trauma squared, so small knocks are gentle and big ones violent.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shake {
    pub trauma: f32,
    pub recovery: f32,
    /// At full trauma: degrees of turn and metres of movement.
    pub max_angle: f32,
    pub max_offset: f32,
    /// How fast it shakes (wobbles a second).
    pub speed: f32,
    #[serde(skip)]
    pub time: f32,
}

impl Default for Shake {
    fn default() -> Shake {
        Shake { trauma: 0.0, recovery: 1.2, max_angle: 6.0, max_offset: 0.12, speed: 18.0, time: 0.0 }
    }
}

impl Shake {
    /// A knock (0 to 1), added to what's already shaking, never past 1.
    pub fn add(&mut self, amount: f32) {
        self.trauma = (self.trauma + amount.max(0.0)).min(1.0);
    }

    /// How far it's turned (yaw, pitch, roll in degrees) and moved (metres) right now, at `scale` (the console's
    /// camera_shake). Smooth wobbles, the same every time for the same moment.
    pub fn offsets(&self, scale: f32) -> (Vec3, Vec3) {
        let s = self.trauma.clamp(0.0, 1.0).powi(2) * scale.clamp(0.0, 1.0);
        if s <= 0.0 {
            return (Vec3::ZERO, Vec3::ZERO);
        }
        let t = self.time * self.speed;
        let n = |seed: f32| ((t + seed).sin() + (t * 2.31 + seed * 1.7).sin() * 0.5 + (t * 4.07 + seed * 0.3).sin() * 0.25) / 1.75;
        (Vec3::new(n(1.0), n(17.0), n(33.0) * 0.5) * self.max_angle * s, Vec3::new(n(51.0), n(73.0), n(91.0)) * self.max_offset * s)
    }
}

/// Which camera shows, and the blend into it.
#[derive(Clone, Debug, Default)]
pub struct Cameras {
    active: Option<Entity>,
    pending: Option<(Entity, f32)>,
    from: Option<Camera>,
    blend: f32,
    t: f32,
}

impl Cameras {
    /// Shows this camera from the next frame.
    pub fn cut_to(&mut self, e: Entity) {
        self.pending = Some((e, 0.0));
    }

    /// Moves smoothly from the camera showing now to this one over `seconds`.
    pub fn blend_to(&mut self, e: Entity, seconds: f32) {
        self.pending = Some((e, seconds.max(0.0)));
    }

    /// The camera picked (None: the first one in the world).
    pub fn active(&self) -> Option<Entity> {
        self.active
    }

    /// How far through a blend (0 to 1), or None when not blending.
    pub fn blending(&self) -> Option<f32> {
        (self.from.is_some() && self.t < self.blend).then(|| self.t / self.blend)
    }
}

/// The camera that shows: a cinematic's shot, else the one `Cameras` picked, else the first camera.
pub fn showing(w: &World) -> Option<Entity> {
    let cut = w.resource::<crate::cinematics::ActiveCamera>().and_then(|a| a.0).filter(|&e| w.is_alive(e) && w.has::<View>(e));
    let picked = w.resource::<Cameras>().and_then(|c| c.active).filter(|&e| w.is_alive(e) && w.has::<View>(e));
    cut.or(picked).or_else(|| w.query::<View>().next().map(|(e, _)| e))
}

/// The camera an entity with a `View` sees through (before blending and shaking).
pub fn camera_of(w: &World, e: Entity) -> Option<Camera> {
    let v = *w.get::<View>(e)?;
    let m = crate::view::world_matrix(w, e);
    let eye = m.transform_point3(Vec3::ZERO);
    let forward = m.transform_vector3(Vec3::Y).normalize_or(Vec3::Y);
    let up = m.transform_vector3(Vec3::Z).normalize_or(Vec3::Z);
    // A cinematic's shot: pushing in or out, through its lens.
    let look = w.get::<crate::cinematics::ShotLook>(e).copied().unwrap_or_default();
    let eye = eye + forward * look.forward;
    Some(Camera { eye, target: eye + forward, up, fov: look.fov.unwrap_or(v.fov), near: v.near, far: v.far })
}

/// The camera to draw from: the showing one, part way through a blend, shaken.
pub fn final_camera(w: &World) -> Option<Camera> {
    let e = showing(w)?;
    let mut c = camera_of(w, e)?;
    if let Some(cams) = w.resource::<Cameras>() {
        if let (Some(from), Some(k)) = (cams.from, cams.blending()) {
            let k = k * k * (3.0 - 2.0 * k);
            let dir = (from.target - from.eye).normalize_or(Vec3::Y).lerp((c.target - c.eye).normalize_or(Vec3::Y), k).normalize_or(Vec3::Y);
            c.eye = from.eye.lerp(c.eye, k);
            c.target = c.eye + dir;
            c.up = from.up.lerp(c.up, k).normalize_or(Vec3::Z);
            c.fov = from.fov + (c.fov - from.fov) * k;
        }
    }
    if let Some(s) = w.get::<Shake>(e) {
        let scale = w.resource::<crate::console::Console>().and_then(|c| c.number("camera_shake")).unwrap_or(1.0);
        let (angles, offset) = s.offsets(scale);
        if angles != Vec3::ZERO || offset != Vec3::ZERO {
            let forward = (c.target - c.eye).normalize_or(Vec3::Y);
            let right = forward.cross(c.up).normalize_or(Vec3::X);
            let up = right.cross(forward);
            let turn = Quat::from_axis_angle(up, angles.x.to_radians()) * Quat::from_axis_angle(right, angles.y.to_radians()) * Quat::from_axis_angle(forward, angles.z.to_radians());
            c.eye += right * offset.x + up * offset.y + forward * offset.z;
            c.target = c.eye + turn * forward;
            c.up = turn * up;
        }
    }
    Some(c)
}

/// Shakes the camera that's showing (an explosion, a hit). Gives it a `Shake` if it hasn't one.
pub fn shake(w: &mut World, amount: f32) {
    let Some(e) = showing(w) else { return };
    if !w.has::<Shake>(e) {
        w.insert(e, Shake::default());
    }
    if let Some(s) = w.get_mut::<Shake>(e) {
        s.add(amount);
    }
}

/// Turns an entity at `eye` to look at `at`, +z up (+y is where an entity looks).
pub fn look_rotation(eye: Vec3, at: Vec3) -> Quat {
    let f = (at - eye).normalize_or(Vec3::Y);
    let right = f.cross(Vec3::Z).try_normalize().unwrap_or(Vec3::X);
    let up = right.cross(f);
    Quat::from_mat3(&Mat3::from_cols(right, f, up)).normalize()
}

/// The frame's camera work (the `cameras` system): shakes wear off, blends move on, a new pick takes over.
pub fn system(w: &mut World) {
    let dt = w.resource::<Time>().map(|t| t.delta).unwrap_or(0.0);
    let shaking: Vec<Entity> = w.query::<Shake>().map(|(e, _)| e).collect();
    for e in shaking {
        if let Some(s) = w.get_mut::<Shake>(e) {
            s.time += dt;
            s.trauma = (s.trauma - s.recovery * dt).max(0.0);
        }
    }
    if w.resource::<Cameras>().is_none() {
        w.insert_resource(Cameras::default());
    }
    let pending = w.resource_mut::<Cameras>().and_then(|c| c.pending.take());
    if let Some((to, seconds)) = pending {
        // The blend starts from what was on screen, mid-blend or shaking included.
        let from = if seconds > 0.0 { final_camera(w) } else { None };
        if let Some(c) = w.resource_mut::<Cameras>() {
            c.active = Some(to);
            c.from = from;
            c.blend = seconds;
            c.t = 0.0;
        }
    } else if let Some(c) = w.resource_mut::<Cameras>() {
        c.t += dt;
        if c.t >= c.blend {
            c.from = None;
        }
    }
}

fn clear_of_walls(physics: &Physics, from: Vec3, to: Vec3, ignore: &[Entity]) -> Vec3 {
    let d = to - from;
    let len = d.length();
    if len < 1e-3 {
        return to;
    }
    match physics.ray_hit(from, d / len, len, ignore, !hearth_physics::layers::bit(hearth_physics::layers::TRIGGER)) {
        // Stop a little short, so the near plane doesn't clip the wall.
        Some(h) => from + d / len * (h.distance - 0.2).max(0.05),
        None => to,
    }
}

/// Places every Follow and Orbit camera (Game::tick runs it after the frame's systems, before drawing). Gives back
/// what's wrong (a target that isn't there).
pub fn place(w: &mut World, physics: &Physics, dt: f32) -> Vec<String> {
    let mut notes = Vec::new();
    let input = w.resource::<Input>().map(|i| (i.axis_parts("look_x"), i.axis_parts("look_y"), i.axis("zoom")));
    let follows: Vec<(Entity, Follow)> = w.query::<Follow>().map(|(e, f)| (e, f.clone())).collect();
    let orbits: Vec<(Entity, Orbit)> = w.query::<Orbit>().map(|(e, o)| (e, o.clone())).collect();
    let mut target_of = |w: &World, cam: Entity, name: &str| -> Option<(Entity, Vec3, Quat)> {
        if w.has::<Parent>(cam) {
            notes.push(format!("{cam:?}: a following camera can't be a child of something (it places itself)"));
            return None;
        }
        let Some(t) = w.find(name).filter(|&t| t != cam) else {
            notes.push(format!("{cam:?}: the camera follows \"{name}\", but nothing has that name"));
            return None;
        };
        let (_, rot, at) = crate::view::world_matrix(w, t).to_scale_rotation_translation();
        Some((t, at, rot))
    };
    for (cam, f) in follows {
        let Some((t, at, rot)) = target_of(w, cam, &f.target) else { continue };
        let (yaw, _, _) = rot.to_euler(glam::EulerRot::ZXY);
        let facing = if f.turn_with_target { Quat::from_rotation_z(yaw) } else { Quat::IDENTITY };
        let look = at + facing * f.look_at;
        let wanted = at + facing * f.offset;
        let now = w.get::<Transform>(cam).map(|t| t.translation).unwrap_or(wanted);
        let k = if f.lag > 0.0 { 1.0 - (-dt / f.lag).exp() } else { 1.0 };
        let mut eye = now.lerp(wanted, k);
        if f.keep_clear {
            eye = clear_of_walls(physics, look, eye, &[t, cam]);
        }
        if let Some(tr) = w.get_mut::<Transform>(cam) {
            tr.translation = eye;
            tr.rotation = look_rotation(eye, look);
        }
    }
    for (cam, mut o) in orbits {
        let Some((t, at, _)) = target_of(w, cam, &o.target) else { continue };
        if let Some(((sx, mx), (sy, my), zoom)) = input.filter(|_| o.turn != 0.0) {
            o.yaw -= (sx * 90.0 * dt + mx) * o.turn;
            o.pitch = (o.pitch - (sy * 90.0 * dt + my) * o.turn).clamp(o.min_pitch, o.max_pitch);
            o.distance = (o.distance * (1.0 - zoom * 0.1)).clamp(o.min_distance, o.max_distance);
        }
        let look = at + o.look_at;
        let q = Quat::from_rotation_z(o.yaw.to_radians()) * Quat::from_rotation_x(-o.pitch.to_radians());
        let mut eye = look - q * Vec3::Y * o.distance;
        if o.keep_clear {
            eye = clear_of_walls(physics, look, eye, &[t, cam]);
        }
        if let Some(tr) = w.get_mut::<Transform>(cam) {
            tr.translation = eye;
            tr.rotation = look_rotation(eye, look);
        }
        if let Some(slot) = w.get_mut::<Orbit>(cam) {
            *slot = o;
        }
    }
    notes
}
