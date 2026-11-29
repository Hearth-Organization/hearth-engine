//! What the player sees: models, lights and the camera, as components on world entities, turned into the
//! scene hearth-render draws.

use glam::{Mat4, Quat, Vec3};
use hearth_render::{Camera, DetailId, DetailObject, GodRays, Material, MeshId, Object, PointLight, Post, Scene, Sky, SkinnedObject, Spot, Sun};
use hearth_world::{GlobalTransform, Time, Transform, World};
use serde::{Deserialize, Serialize};

use crate::Input;

/// A model drawn where the entity is.
#[derive(Clone, Copy, Debug)]
pub struct Model {
    pub mesh: MeshId,
    pub material: Material,
}

/// A Nanite-style detail model (hearth-detail): full detail up close, fewer triangles far away.
#[derive(Clone, Copy, Debug)]
pub struct Detailed {
    pub detail: DetailId,
    pub material: Material,
    /// How far (pixels) a simplification may move the shape on screen.
    pub max_pixels: f32,
}

/// Not drawn (its lights still shine).
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Hidden;

/// The camera: looks along the entity's +Y, with +Z up (turn the entity to aim it).
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct View {
    /// Up and down field of view, in degrees.
    pub fov: f32,
    pub near: f32,
    pub far: f32,
}

impl Default for View {
    fn default() -> View {
        View { fov: 70.0, near: 0.05, far: 1000.0 }
    }
}

/// The sun: shines along the entity's -Z (unturned, straight down).
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct SunLight {
    pub color: [f32; 3],
    pub intensity: f32,
}

impl Default for SunLight {
    fn default() -> SunLight {
        SunLight { color: [1.0, 0.95, 0.85], intensity: 3.0 }
    }
}

/// A lamp shining all round from where the entity is.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Lamp {
    pub color: [f32; 3],
    pub intensity: f32,
    /// It reaches this far (metres).
    pub range: f32,
    /// A spot light: its inner and outer angles (degrees from the middle); it points along the entity's -Z.
    #[serde(default)]
    pub cone: Option<[f32; 2]>,
    /// An all-round lamp casts shadows (spots always do). Only the first two shadowed lamps in view get them.
    #[serde(default)]
    pub shadows: bool,
}

/// How the whole place looks (a world resource).
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Environment {
    pub sky: Option<Sky>,
    /// Light from everywhere when there's no sky.
    pub ambient: [f32; 3],
    /// The background where nothing is drawn (linear colour).
    pub clear: [f32; 4],
    pub exposure: f32,
    pub shadows: bool,
    pub god_rays: Option<GodRays>,
    /// Bloom, colour grading, vignette, grain.
    #[serde(default)]
    pub post: Post,
    /// Ray tracing where the graphics card has it.
    #[serde(default = "on")]
    pub ray_tracing: bool,
}

fn on() -> bool {
    true
}

impl Default for Environment {
    fn default() -> Environment {
        Environment { sky: Some(Sky::default()), ambient: [0.03; 3], clear: [0.0, 0.0, 0.0, 1.0], exposure: 1.0, shadows: true, god_rays: None, post: Post::default(), ray_tracing: true }
    }
}

fn world_matrix(w: &World, e: hearth_world::Entity) -> Mat4 {
    w.get::<GlobalTransform>(e).map(|g| g.0).or_else(|| w.get::<Transform>(e).map(|t| t.matrix())).unwrap_or(Mat4::IDENTITY)
}

/// Fills `scene` from the world (call after `update_transforms`). The scene's lists are reused each frame.
/// Returns what's wrong (no camera); the scene is still filled.
pub fn extract(w: &World, scene: &mut Scene) -> Vec<String> {
    let mut problems = Vec::new();
    let env = w.resource::<Environment>().copied().unwrap_or_default();
    scene.sky = env.sky;
    scene.ambient = env.ambient;
    scene.clear = env.clear;
    scene.exposure = env.exposure;
    scene.shadows = env.shadows;
    scene.god_rays = env.god_rays;
    scene.post = env.post;
    scene.ray_tracing = env.ray_tracing;
    // A cinematic's shot, else the first camera.
    let cut = w.resource::<crate::cinematics::ActiveCamera>().and_then(|a| a.0).filter(|&e| w.is_alive(e)).and_then(|e| w.get::<View>(e).map(|v| (e, v)));
    match cut.or_else(|| w.query::<View>().next()) {
        Some((e, v)) => {
            let m = world_matrix(w, e);
            let eye = m.transform_point3(Vec3::ZERO);
            let forward = m.transform_vector3(Vec3::Y).normalize_or(Vec3::Y);
            let up = m.transform_vector3(Vec3::Z).normalize_or(Vec3::Z);
            scene.camera = Camera { eye, target: eye + forward, up, fov: v.fov, near: v.near, far: v.far };
        }
        None => problems.push("there's no camera: give an entity a View".into()),
    }
    scene.sun = w.query::<SunLight>().next().map(|(e, s)| Sun {
        direction: world_matrix(w, e).transform_vector3(Vec3::NEG_Z).normalize_or(Vec3::NEG_Z),
        color: s.color,
        intensity: s.intensity,
    });
    scene.lights.clear();
    scene.lights.extend(w.query::<Lamp>().map(|(e, l)| {
        let m = world_matrix(w, e);
        PointLight {
            position: m.transform_point3(Vec3::ZERO),
            color: l.color,
            intensity: l.intensity,
            range: l.range,
            spot: l.cone.map(|[inner, outer]| Spot { direction: m.transform_vector3(Vec3::NEG_Z).normalize_or(Vec3::NEG_Z), inner, outer }),
            shadows: l.shadows,
        }
    }));
    scene.particles = crate::particles::batches(w);
    scene.decals = crate::stains::decals(w);
    scene.lines = w.resource::<crate::debug::DebugDraw>().map(|d| d.lines()).unwrap_or_default();
    scene.objects.clear();
    scene.skinned.clear();
    for (e, m) in w.query::<Model>().filter(|(e, _)| !w.has::<Hidden>(*e)) {
        let object = Object { mesh: m.mesh, transform: world_matrix(w, e), material: m.material };
        match w.get::<crate::Skinned>(e) {
            Some(s) => {
                // Each bone: from the mesh at rest to where the bone is now, seen from the mesh.
                let into_mesh = object.transform.inverse();
                let bones = s.bones.iter().zip(&s.inverse_bind).map(|(&b, ibm)| into_mesh * world_matrix(w, b) * *ibm).collect();
                scene.skinned.push(SkinnedObject { object, bones });
            }
            None => scene.objects.push(object),
        }
    }
    scene.details.clear();
    scene.details.extend(w.query::<Detailed>().filter(|(e, _)| !w.has::<Hidden>(*e)).map(|(e, d)| DetailObject { detail: d.detail, transform: world_matrix(w, e), material: d.material, max_pixels: d.max_pixels }));
    problems
}

/// Flies the entity around with the move and look controls (for the editor, testing and spectating).
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Fly {
    /// Metres a second (twice as fast while sprinting).
    pub speed: f32,
    /// Degrees per unit of look (the mouse's look scale is per pixel).
    pub turn: f32,
    pub yaw: f32,
    pub pitch: f32,
}

impl Default for Fly {
    fn default() -> Fly {
        Fly { speed: 5.0, turn: 1.0, yaw: 0.0, pitch: 0.0 }
    }
}

impl Fly {
    /// The system: add it to `Game::update`.
    pub fn system(w: &mut World) {
        let Some(input) = w.resource::<Input>() else { return };
        let (mx, my, fast, up, down) = (input.axis("move_x"), input.axis("move_y"), input.held("sprint"), input.held("jump"), input.held("crouch"));
        let ((sx, mouse_x), (sy, mouse_y)) = (input.axis_parts("look_x"), input.axis_parts("look_y"));
        let dt = w.resource::<Time>().map(|t| t.delta).unwrap_or(0.0);
        let flyers: Vec<_> = w.query::<Fly>().map(|(e, _)| e).collect();
        for e in flyers {
            let Some(f) = w.get_mut::<Fly>(e) else { continue };
            // The mouse is already per frame; sticks turn up to 90 degrees a second.
            f.yaw -= (sx * 90.0 * dt + mouse_x) * f.turn;
            f.pitch = (f.pitch + (sy * 90.0 * dt + mouse_y) * f.turn).clamp(-89.0, 89.0);
            let rotation = Quat::from_rotation_z(f.yaw.to_radians()) * Quat::from_rotation_x(f.pitch.to_radians());
            let speed = f.speed * if fast { 2.0 } else { 1.0 };
            let along = rotation * Vec3::Y * my + rotation * Vec3::X * mx + Vec3::Z * ((up as i32 - down as i32) as f32);
            if let Some(t) = w.get_mut::<Transform>(e) {
                t.rotation = rotation;
                t.translation += along.clamp_length_max(1.0) * speed * dt;
            }
        }
    }
}
