//! What the player sees: models, lights and the camera, as components on world entities, turned into the
//! scene hearth-render draws.

use glam::{Mat4, Quat, Vec3};
use hearth_render::{DetailId, DetailObject, GodRays, Material, MeshId, Object, PointLight, Post, Scene, Sky, SkinnedObject, Spot, Sun};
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
    /// How big the glowing part is (metres across: a bulb 0.1, a ceiling panel 0.6; 0 = a point). Bigger lamps
    /// make softer, wider shine on things.
    #[serde(default)]
    pub size: f32,
    /// A long light (a fluorescent tube) this many metres long, along the entity's X (0 = not long).
    #[serde(default)]
    pub length: f32,
    /// With a length, a flat panel this many metres wide along the entity's Y, shining down its -Z (a ceiling
    /// panel, a window's glow).
    #[serde(default)]
    pub width: f32,
}

/// A reflection and light probe here (Atom's reflection probe, DiffuseProbeGrid's remembered light): it photographs
/// what's round it, and what's within `radius` metres reflects that and is lit by the light it saw bouncing round.
/// Change `version` to make it look again (after the room changed). Saved in levels.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReflectionProbe {
    pub radius: f32,
    pub version: u32,
}

/// A box of mist here (a pit, a doorway's haze, steam over a yard), seen with volumetric fog on
/// (`Environment::volumetric`); its middle is the entity's place. Saved in levels.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FogBox {
    /// Half its size each way (metres).
    pub half_size: [f32; 3],
    /// How thick it is inside (0.05 light, 0.3 thick).
    pub density: f32,
    /// Its colour (linear).
    pub color: [f32; 3],
    /// How far in from its sides it fades in (metres).
    pub soft: f32,
}

impl Default for FogBox {
    fn default() -> FogBox {
        let v = hearth_render::FogVolume::default();
        FogBox { half_size: v.half_size, density: v.density, color: v.color, soft: v.soft }
    }
}

impl Default for ReflectionProbe {
    fn default() -> ReflectionProbe {
        ReflectionProbe { radius: 8.0, version: 0 }
    }
}

/// A lamp that flickers (a dying tube): every so often its light dips, `speed` dips a second on average, down to
/// `depth` of its brightness (1: right out). Saved in levels.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Flicker {
    pub speed: f32,
    pub depth: f32,
    /// The lamp's own brightness (taken the first time).
    #[serde(skip)]
    pub base: Option<f32>,
}

impl Default for Flicker {
    fn default() -> Flicker {
        Flicker { speed: 2.0, depth: 0.8, base: None }
    }
}

/// A surface that dims with the nearest flickering lamp within `reach` metres, by `amount` (from its material file's
/// Flicker with nearby light; not saved: the material file says it).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FollowFlicker {
    pub amount: f32,
    pub reach: f32,
}

/// How bright a surface following flickering lamps is drawn (0 to 1): the nearest lamp within reach (`lamps`: where
/// each flickering lamp is and how bright it is now, 1 its own brightness), followed by `amount`; 1 with none near.
pub fn follow_factor(at: Vec3, amount: f32, reach: f32, lamps: &[(Vec3, f32)]) -> f32 {
    let nearest = lamps.iter().filter(|(p, _)| p.distance(at) <= reach).min_by(|a, b| a.0.distance(at).total_cmp(&b.0.distance(at)));
    match nearest {
        Some((_, k)) => 1.0 - amount.clamp(0.0, 1.0) * (1.0 - k.clamp(0.0, 1.0)),
        None => 1.0,
    }
}

/// How bright a flickering lamp is at a moment (0 to 1): steady, with short dips that come at random but the same
/// way every time for the same lamp.
pub fn flicker_at(seed: u32, speed: f32, depth: f32, t: f64) -> f32 {
    let slot = (t * speed.max(0.01) as f64 * 4.0).floor() as u64;
    let mut x = slot.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (seed as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    x ^= x >> 31;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 29;
    let r = (x >> 40) as f32 / (1u64 << 24) as f32;
    if r < 0.25 { 1.0 - depth.clamp(0.0, 1.0) * (0.5 + r * 2.0) } else { 1.0 }
}

/// The `flickering lights` system.
pub fn flicker_system(w: &mut World) {
    let t = w.resource::<hearth_world::Time>().map(|t| t.elapsed).unwrap_or(0.0);
    let lamps: Vec<hearth_world::Entity> = w.query::<Flicker>().map(|(e, _)| e).collect();
    for e in lamps {
        let Some(base) = w.get::<Lamp>(e).map(|l| l.intensity) else { continue };
        let Some(f) = w.get_mut::<Flicker>(e) else { continue };
        let base = *f.base.get_or_insert(base);
        let k = flicker_at(e.index, f.speed, f.depth, t);
        if let Some(l) = w.get_mut::<Lamp>(e) {
            l.intensity = base * k;
        }
    }
}

/// Copies a game puts on the graphics card itself (`Renderer::add_instances`), drawn with the plants' each frame: a
/// world resource. For forests and the like a game streams in its own way (Iron Horizon's trees from its own files).
#[derive(Clone, Debug, Default)]
pub struct MoreInstanced(pub Vec<hearth_render::Instanced>);

/// Bending (skinned) models a game draws itself each frame, outside the world's entities: a world resource. The
/// character creator's model goes here (it's rebuilt as sliders move, posed and turned by the creator).
#[derive(Clone, Debug, Default)]
pub struct MoreSkinned(pub Vec<hearth_render::SkinnedObject>);

/// Still things a game draws itself each frame, outside the world's entities (the creator's parts that don't bend).
#[derive(Clone, Debug, Default)]
pub struct MoreObjects(pub Vec<hearth_render::Object>);

/// Things that need the graphics card, done at the start of the next frame (uploading a rebuilt model): a world
/// resource. Systems and interface layers only get the world, so they put work here.
#[derive(Default)]
pub struct RendererJobs(pub Vec<RendererJob>);

/// One piece of work that needs the renderer.
pub type RendererJob = Box<dyn FnOnce(&mut hearth_world::World, &mut hearth_render::Renderer)>;

impl RendererJobs {
    /// Runs and clears the jobs waiting in the world.
    pub fn run(world: &mut hearth_world::World, renderer: &mut hearth_render::Renderer) {
        let jobs = world.resource_mut::<RendererJobs>().map(|j| std::mem::take(&mut j.0)).unwrap_or_default();
        for job in jobs {
            job(world, renderer);
        }
    }
}

/// Water surfaces a game sets itself (lakes, rivers' reaches, the sea), drawn each frame: a world resource.
#[derive(Clone, Debug, Default)]
pub struct MoreWater(pub Vec<hearth_render::water::Water>);

/// How the whole place looks (a world resource).
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Environment {
    pub sky: Option<Sky>,
    /// Light from everywhere when there's no sky.
    pub ambient: [f32; 3],
    /// Everything drawn as its wires (Hearth Forge's Wire view of a character).
    pub wireframe: bool,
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
    /// Height fog (none when off).
    #[serde(default)]
    pub fog: Option<hearth_render::Fog>,
    /// The wind (metres a second, along the ground mostly): it carries steam, smoke, mist and spray.
    #[serde(default)]
    pub wind: [f32; 3],
    /// Rain, puddles, snow and dirt on every material out in it (each 0 to 1; a sheltered material keeps out).
    #[serde(default)]
    pub weather: hearth_render::Weather,
    /// Shadows for many lamps (past the first 4 spots and 2 lamps): Off, Low (the laptop), Medium, High, Max.
    #[serde(default)]
    pub lamp_shadows: hearth_render::LampShadows,
    /// Light from all round worked out in the world (a grid of light probes round the camera): Off, Low (the
    /// laptop), Medium, High.
    #[serde(default)]
    pub gi: hearth_render::GiVolume,
    /// Volumetric fog (the height fog and fog boxes lit by the sun and lamps): Off, Low (the laptop), Medium, High.
    #[serde(default)]
    pub volumetric: hearth_render::VolumetricFog,
    /// The sun's shadow as rings of maps round the camera, for big worlds: Off, Low (the laptop), High, Max.
    #[serde(default)]
    pub sun_clipmap: hearth_render::SunClipmap,
}

fn on() -> bool {
    true
}

impl Default for Environment {
    fn default() -> Environment {
        Environment { sky: Some(Sky::default()), ambient: [0.03; 3], wireframe: false, clear: [0.0, 0.0, 0.0, 1.0], exposure: 1.0, shadows: true, god_rays: None, post: Post::default(), ray_tracing: true, fog: None, wind: [0.0; 3], weather: hearth_render::Weather::default(), lamp_shadows: hearth_render::LampShadows::Off, gi: hearth_render::GiVolume::Off, volumetric: hearth_render::VolumetricFog { quality: hearth_render::FogQuality::Off, distance: 120.0, forward: 0.5, brightness: 1.0, lamps: true }, sun_clipmap: hearth_render::SunClipmap::Off }
    }
}

pub(crate) fn world_matrix(w: &World, e: hearth_world::Entity) -> Mat4 {
    w.get::<GlobalTransform>(e).map(|g| g.0).or_else(|| w.get::<Transform>(e).map(|t| t.matrix())).unwrap_or(Mat4::IDENTITY)
}

/// A whole picture a game puts together itself (a region built from its design), drawn from the world's camera with
/// the world's extra things (`MoreObjects`, `MoreSkinned`) in it: a world resource, instead of the world's own things.
pub struct WholeScene(pub Scene);

/// Fills `scene` from the world (call after `update_transforms`). The scene's lists are reused each frame.
/// Returns what's wrong (no camera); the scene is still filled.
pub fn extract(w: &World, scene: &mut Scene) -> Vec<String> {
    let mut problems = Vec::new();
    if let Some(whole) = w.resource::<WholeScene>() {
        scene.clone_from(&whole.0);
        scene.time = w.resource::<hearth_world::Time>().map(|t| t.elapsed as f32).unwrap_or(0.0);
        match crate::cameras::final_camera(w) {
            Some(c) => scene.camera = c,
            None => problems.push("there's no camera: give an entity a View".into()),
        }
        scene.objects.extend(w.resource::<MoreObjects>().iter().flat_map(|m| m.0.iter().cloned()));
        scene.skinned.extend(w.resource::<MoreSkinned>().iter().flat_map(|m| m.0.iter().cloned()));
        return problems;
    }
    let env = w.resource::<Environment>().copied().unwrap_or_default();
    scene.sky = env.sky;
    scene.ambient = env.ambient;
    scene.wireframe = env.wireframe;
    scene.clear = env.clear;
    scene.exposure = env.exposure;
    scene.shadows = env.shadows;
    scene.god_rays = env.god_rays;
    scene.post = env.post;
    scene.ray_tracing = env.ray_tracing;
    scene.fog = env.fog;
    scene.wind = Vec3::from(env.wind);
    scene.weather = env.weather;
    scene.lamp_shadows = env.lamp_shadows;
    scene.gi = env.gi;
    scene.volumetric = env.volumetric;
    scene.sun_clipmap = env.sun_clipmap;
    scene.fog_volumes = w
        .query::<FogBox>()
        .map(|(e, f)| hearth_render::FogVolume { center: world_matrix(w, e).transform_point3(Vec3::ZERO).to_array(), half_size: f.half_size, density: f.density, color: f.color, soft: f.soft })
        .collect();
    scene.origin = w.origin();
    scene.time = w.resource::<hearth_world::Time>().map(|t| t.elapsed as f32).unwrap_or(0.0);
    // A cinematic's shot, else the camera picked, else the first camera; blended and shaken (cameras.rs).
    match crate::cameras::final_camera(w) {
        Some(c) => scene.camera = c,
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
            size: l.size,
            // A tube along the lamp's X; a panel with its Y too, shining down its -Z.
            along: m.transform_vector3(Vec3::X) * (l.length.max(0.0) * 0.5),
            across: if l.length > 0.0 { m.transform_vector3(Vec3::Y) * (l.width.max(0.0) * 0.5) } else { Vec3::ZERO },
        }
    }));
    // The renderer lights the first MAX_LIGHTS: the nearest to the camera (what reaches it first), so a level with
    // hundreds of lamps lights what's round the player, not whichever came first.
    let eye = scene.camera.eye;
    scene.lights.sort_by(|a, b| ((a.position - eye).length() - a.range).total_cmp(&((b.position - eye).length() - b.range)));
    scene.probes = w.query::<ReflectionProbe>().map(|(e, p)| hearth_render::probes::Probe { position: world_matrix(w, e).transform_point3(Vec3::ZERO), radius: p.radius.max(0.5), version: p.version }).collect();
    scene.particles = crate::particles::batches(w);
    scene.particles.extend(crate::fx::batches(w));
    scene.gpu_particles = crate::particles::gpu_emitters(w);
    scene.instanced = crate::foliage::instanced(w);
    if let Some(more) = w.resource::<MoreInstanced>() {
        scene.instanced.extend(more.0.iter().copied());
    }
    if let Some(more) = w.resource::<crate::fx::FxInstanced>() {
        scene.instanced.extend(more.0.iter().copied());
    }
    if let Some(more) = w.resource::<MoreWater>() {
        scene.water = more.0.clone();
    }
    scene.decals = crate::stains::decals(w);
    scene.lines = w.resource::<crate::debug::DebugDraw>().map(|d| d.lines()).unwrap_or_default();
    scene.objects.clear();
    scene.skinned.clear();
    if let Some(more) = w.resource::<MoreSkinned>() {
        scene.skinned.extend(more.0.iter().cloned());
    }
    if let Some(more) = w.resource::<MoreObjects>() {
        scene.objects.extend(more.0.iter().cloned());
    }
    let eye = scene.camera.eye;
    // Flickering lamps as they are now (for surfaces that follow them).
    let flickering: Vec<(Vec3, f32)> = w
        .query::<Flicker>()
        .filter_map(|(e, f)| {
            let base = f.base.filter(|b| *b > 0.0)?;
            let now = w.get::<Lamp>(e)?.intensity;
            Some((world_matrix(w, e).transform_point3(Vec3::ZERO), now / base))
        })
        .collect();
    for (e, m) in w.query::<Model>().filter(|(e, _)| !w.has::<Hidden>(*e)) {
        let transform = world_matrix(w, e);
        // Far away: its LOD (fewer triangles), when it has them.
        let mesh = match w.get::<crate::models::Lods>(e) {
            Some(l) => {
                let (scale, _, at) = transform.to_scale_rotation_translation();
                l.pick(m.mesh, at.distance(eye), scale.max_element())
            }
            None => m.mesh,
        };
        let mut material = m.material;
        if let Some(f) = w.get::<FollowFlicker>(e) {
            let k = follow_factor(transform.transform_point3(Vec3::ZERO), f.amount, f.reach, &flickering);
            for c in 0..3 {
                material.color[c] *= k;
                material.emissive[c] *= k;
            }
        }
        let object = Object { mesh, transform, material };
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

#[cfg(test)]
mod follow_tests {
    use super::*;

    #[test]
    fn a_surface_dims_with_the_nearest_flickering_lamp_within_reach() {
        let lamps = [(Vec3::new(0.0, 0.0, 3.0), 0.2), (Vec3::new(10.0, 0.0, 3.0), 1.0)];
        // right under the dipping lamp, following fully: as dim as the lamp
        assert!((follow_factor(Vec3::new(0.0, 0.0, 2.5), 1.0, 4.0, &lamps) - 0.2).abs() < 1e-6);
        // following half: halfway
        assert!((follow_factor(Vec3::new(0.0, 0.0, 2.5), 0.5, 4.0, &lamps) - 0.6).abs() < 1e-6);
        // the nearest one counts (the steady lamp across the room)
        assert_eq!(follow_factor(Vec3::new(9.0, 0.0, 3.0), 1.0, 4.0, &lamps), 1.0);
        // none within reach: steady
        assert_eq!(follow_factor(Vec3::new(5.0, 0.0, -20.0), 1.0, 4.0, &lamps), 1.0);
    }
}
