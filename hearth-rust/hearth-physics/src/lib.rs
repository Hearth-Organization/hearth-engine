//! Physics for Hearth World entities, with Rapier (pure Rust, Apache-2.0) in PhysX's place. Give an entity a
//! `Body` and a `Shape` and it falls, bounces, stacks and gets in the way; rays find what they hit; touches are
//! reported so the game (and Hearth Script) can react. Z is up.
//!
//! Also: collision layers (what bumps into what, as O3DE's collision layers and groups), joints between bodies
//! (hinged doors, welds, ropes, springs, sliders; they can break), heightfield ground (`ShapeKind::Heights`), and
//! queries: rays with where and which way they hit, shapes swept through the world, and what overlaps a shape.
//! Broken pieces (`ShapeKind::Hulls`, convex hulls together as one body) start with a `StartVelocity`.

use std::collections::{HashMap, HashSet};

use glam::{Quat, Vec3};
use hearth_world::{Entity, Parent, Transform, World};
use rapier3d::prelude::{ColliderBuilder, GenericJoint, Group, ImpulseJointHandle, InteractionGroups, InteractionTestMode, PhysicsWorld, QueryFilter, Ray, RigidBodyBuilder, RigidBodyHandle, SharedShape};
use serde::{Deserialize, Serialize};

type RVec = rapier3d::math::Vector;

fn to_r(v: Vec3) -> RVec {
    RVec::new(v.x, v.y, v.z)
}

fn from_r(v: RVec) -> Vec3 {
    Vec3::new(v.x, v.y, v.z)
}

fn rot_r(q: Quat) -> rapier3d::math::Rotation {
    rapier3d::math::Rotation::from_xyzw(q.x, q.y, q.z, q.w)
}

fn pose_r(at: Vec3, q: Quat) -> rapier3d::math::Pose {
    rapier3d::math::Pose::from_parts(to_r(at), rot_r(q))
}

/// Collision layers: every shape is on one layer (0 to 31) and bumps into the layers in its `bumps` list. Two
/// things collide only when each bumps into the other's layer. Rays and sweeps say which layers they can hit. These
/// are the layers Hearth names; a game can use the rest as it likes.
pub mod layers {
    pub const WORLD: u8 = 0;
    pub const PLAYER: u8 = 1;
    pub const MONSTER: u8 = 2;
    pub const PROP: u8 = 3;
    pub const DEBRIS: u8 = 4;
    pub const TRIGGER: u8 = 5;
    pub const PROJECTILE: u8 = 6;
    /// Every layer.
    pub const ALL: u32 = u32::MAX;
    /// The names shown in the editor, by layer number.
    pub const NAMES: [&str; 7] = ["World", "Player", "Monster", "Prop", "Debris", "Trigger", "Projectile"];

    /// The bit for one layer, for `bumps` and query masks.
    pub const fn bit(layer: u8) -> u32 {
        1 << (layer & 31)
    }

    /// A layer's name ("Layer 9" for unnamed ones).
    pub fn name(layer: u8) -> String {
        NAMES.get(layer as usize).map(|n| n.to_string()).unwrap_or_else(|| format!("Layer {layer}"))
    }

    /// A project's own names for the layers Hearth leaves free (7 to 31: "Water", "Vehicle"), kept in the
    /// project's `collision-layers.json` as `{"8": "Water"}`. Hearth's own seven keep their names.
    #[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
    #[serde(transparent)]
    pub struct Names(pub std::collections::BTreeMap<String, String>);

    impl Names {
        /// A layer's name: Hearth's, the project's, or "Layer 9".
        pub fn name(&self, layer: u8) -> String {
            if (layer as usize) < NAMES.len() {
                return name(layer);
            }
            self.0.get(&layer.to_string()).filter(|n| !n.trim().is_empty()).cloned().unwrap_or_else(|| name(layer))
        }

        /// The layers with names (Hearth's and the project's), in order, for lists to pick from.
        pub fn named(&self) -> Vec<(u8, String)> {
            (0..32u8).filter(|&l| (l as usize) < NAMES.len() || self.0.get(&l.to_string()).is_some_and(|n| !n.trim().is_empty())).map(|l| (l, self.name(l))).collect()
        }

        /// The layer with this name (any case), for scripts and settings that name layers.
        pub fn layer(&self, name: &str) -> Option<u8> {
            (0..32u8).find(|&l| self.name(l).eq_ignore_ascii_case(name.trim()))
        }
    }
}

fn all_layers() -> u32 {
    layers::ALL
}

fn is_all(m: &u32) -> bool {
    *m == layers::ALL
}

fn is_zero(l: &u8) -> bool {
    *l == 0
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Body {
    /// Moved by physics (falls, gets pushed).
    Dynamic,
    /// Never moves (floors, walls).
    Fixed,
    /// Moved by the game (doors, lifts), pushing dynamic things out of the way.
    Moved,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ShapeKind {
    Ball { radius: f32 },
    /// Half sizes along x, y and z.
    Box { half: Vec3 },
    /// Upright (along Z): the usual shape for a character.
    Capsule { half_height: f32, radius: f32 },
    /// Upright (along Z).
    Cylinder { half_height: f32, radius: f32 },
    /// Upright (along Z), point up.
    Cone { half_height: f32, radius: f32 },
    /// A triangle mesh (for level geometry; fixed bodies only).
    Mesh { vertices: Vec<Vec3>, triangles: Vec<[u32; 3]> },
    /// Ground from a grid of heights (terrain; fixed bodies only): `columns` points across x and `rows` along y,
    /// row by row from the -y edge, spread evenly over `size` metres and centred on the entity. Much lighter than
    /// the same ground as a mesh.
    Heights { columns: u32, rows: u32, heights: Vec<f32>, size: glam::Vec2 },
    /// Convex pieces (each the hull of its corners), together one body: a broken piece of a wall, a chunk of
    /// rock (`hearth-fracture`). Light for physics: no meshes.
    Hulls { hulls: Vec<Vec<Vec3>> },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shape {
    pub kind: ShapeKind,
    pub friction: f32,
    /// 0 = no bounce, 1 = bounces back fully.
    pub bounciness: f32,
    /// Only reports touches; nothing collides with it (trigger areas).
    pub sensor: bool,
    /// Its collision layer (see `layers`).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub layer: u8,
    /// The layers it bumps into, one bit each (`layers::bit`); everything by default.
    #[serde(default = "all_layers", skip_serializing_if = "is_all")]
    pub bumps: u32,
}

impl Shape {
    pub fn new(kind: ShapeKind) -> Shape {
        Shape { kind, friction: 0.6, bounciness: 0.0, sensor: false, layer: 0, bumps: layers::ALL }
    }

    /// On a layer.
    pub fn on(mut self, layer: u8) -> Shape {
        self.layer = layer & 31;
        self
    }

    /// Passes through the given layer.
    pub fn ignoring(mut self, layer: u8) -> Shape {
        self.bumps &= !layers::bit(layer);
        self
    }

    fn groups(&self, matrix: &[u32; 32]) -> InteractionGroups {
        let bumps = self.bumps & matrix[(self.layer & 31) as usize];
        InteractionGroups::new(Group::from_bits_truncate(layers::bit(self.layer)), Group::from_bits_truncate(bumps), InteractionTestMode::And)
    }
}

/// Builds a shape for physics, sized by the entity's scale; also the transform of the shape on its body.
fn shared(kind: &ShapeKind, s: Vec3) -> Result<(SharedShape, Option<rapier3d::math::Pose>), String> {
    Ok(match kind {
        ShapeKind::Ball { radius } => (SharedShape::ball(radius * s.max_element()), None),
        ShapeKind::Box { half } => (SharedShape::cuboid(half.x * s.x, half.y * s.y, half.z * s.z), None),
        ShapeKind::Capsule { half_height, radius } => (SharedShape::capsule_z(half_height * s.z, radius * s.x.max(s.y)), None),
        // Rapier's cylinders and cones stand along Y: turned a quarter about X to stand along Z.
        ShapeKind::Cylinder { half_height, radius } => (SharedShape::cylinder(half_height * s.z, radius * s.x.max(s.y)), Some(pose_r(Vec3::ZERO, upright(kind)))),
        ShapeKind::Cone { half_height, radius } => (SharedShape::cone(half_height * s.z, radius * s.x.max(s.y)), Some(pose_r(Vec3::ZERO, upright(kind)))),
        ShapeKind::Mesh { vertices, triangles } => {
            if triangles.is_empty() || triangles.iter().flatten().any(|&i| i as usize >= vertices.len()) {
                return Err("the mesh shape is broken: it has no triangles, or a triangle points past its corners".into());
            }
            (SharedShape::trimesh(vertices.iter().map(|v| to_r(*v * s)).collect(), triangles.clone()).map_err(|e| format!("the mesh shape is broken: {e:?}"))?, None)
        }
        ShapeKind::Heights { columns, rows, heights, size } => {
            let (c, r) = (*columns as usize, *rows as usize);
            if c < 2 || r < 2 || heights.len() != c * r {
                return Err(format!("the heights grid is broken: {c} by {r} points needs {} heights, it has {}", c * r, heights.len()));
            }
            if heights.iter().any(|h| !h.is_finite()) || !(size.x > 0.0 && size.y > 0.0) {
                return Err("the heights grid is broken: a height isn't a number, or its size isn't above 0".into());
            }
            // Parry's grid is Y-up, rows along its z and columns along x (column by column). Turned a quarter
            // about x, its y is our z and its z is our -y, so its first row is our last (the +y edge).
            let mut data = Vec::with_capacity(c * r);
            for j in 0..c {
                for i in 0..r {
                    data.push(heights[(r - 1 - i) * c + j]);
                }
            }
            let grid = rapier3d::geometry::Array2::new(r, c, data);
            let turn = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
            (SharedShape::heightfield(grid, RVec::new(size.x * s.x, s.z, size.y * s.y)), Some(pose_r(Vec3::ZERO, turn)))
        }
        ShapeKind::Hulls { hulls } => {
            let mut parts = Vec::with_capacity(hulls.len());
            for h in hulls {
                let points: Vec<RVec> = h.iter().map(|v| to_r(*v * s)).collect();
                match SharedShape::convex_hull(&points) {
                    Some(c) => parts.push((pose_r(Vec3::ZERO, Quat::IDENTITY), c)),
                    None => return Err("a hull is broken: it's flat or has fewer than four corners".into()),
                }
            }
            match parts.len() {
                0 => return Err("a hulls shape needs at least one hull".into()),
                1 => (parts.remove(0).1, None),
                _ => (SharedShape::compound(parts), None),
            }
        }
    })
}

/// The turn that stands Rapier's Y-up cylinders and cones along Z.
fn upright(kind: &ShapeKind) -> Quat {
    match kind {
        ShapeKind::Cylinder { .. } | ShapeKind::Cone { .. } => Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
        _ => Quat::IDENTITY,
    }
}

/// How fast a dynamic body is going when physics first takes it (metres a second, and turning in radians a
/// second about each axis). Not saved; read once.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StartVelocity {
    pub linear: Vec3,
    pub angular: Vec3,
}

/// What a ray or a sweep hit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub entity: Entity,
    /// How far along it went.
    pub distance: f32,
    /// Where it touched.
    pub point: Vec3,
    /// Which way the surface it hit faces.
    pub normal: Vec3,
}

/// How a joint lets two things move.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum JointKind {
    /// Stuck together.
    Weld,
    /// Turns about `axis` (in this thing's own space), between `limits` degrees if given; a motor turns it at
    /// `motor` degrees a second (0 = no motor). Doors, lids, wheels.
    Hinge { axis: Vec3, limits: Option<[f32; 2]>, motor: f32 },
    /// Turns every way about the point (a chain link, a hanging lamp).
    Ball,
    /// Slides along `axis`, between `limits` metres if given (drawers, lifts).
    Slider { axis: Vec3, limits: Option<[f32; 2]> },
    /// Never further apart than `length` metres, but free to come closer.
    Rope { length: f32 },
    /// Pulled back towards `length` metres apart; `stiffness` and `damping` say how hard and how bouncy.
    Spring { length: f32, stiffness: f32, damping: f32 },
}

/// Joins this body to another (by its name), or to the world where it is now (`to` empty). The point where they
/// join is `at`, in this thing's own space. Saved in levels.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Joint {
    pub to: String,
    pub kind: JointKind,
    pub at: Vec3,
    /// Breaks when pulled harder than this many newtons (0 = never). A broken joint is taken off and reported.
    pub breaks_at: f32,
    /// The two joined things can bump into each other (off by default: a door doesn't fight its frame).
    pub bump_each_other: bool,
    /// A ball joint turns at most this many degrees from how it was joined, every way (an elbow, a neck; 0 = free).
    pub swing: f32,
}

impl Default for Joint {
    fn default() -> Joint {
        Joint { to: String::new(), kind: JointKind::Weld, at: Vec3::ZERO, breaks_at: 0.0, bump_each_other: false, swing: 0.0 }
    }
}

/// Pushes things inside the entity's shape (O3DE's force regions): wind, a fan, an explosion's push, water
/// slowing things down. Put it with a `Body::Fixed` (or `Moved`) and a sensor `Shape` that marks where it acts.
/// `strength` is in metres a second, each second: the same push moves light and heavy things alike.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ForceRegion {
    pub kind: ForceKind,
    pub strength: f32,
}

impl Default for ForceRegion {
    fn default() -> ForceRegion {
        ForceRegion { kind: ForceKind::Wind { direction: Vec3::X }, strength: 5.0 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ForceKind {
    /// Along a direction in the world.
    Wind { direction: Vec3 },
    /// Along a direction in the region's own space (turns with it: a fan).
    Local { direction: Vec3 },
    /// Away from the region's middle (negative pulls in).
    Point,
    /// Slows things down in proportion to their speed (water, mud, thick air).
    Drag,
}

struct Made {
    joint: Joint,
    handle: ImpulseJointHandle,
    other: Option<Entity>,
    /// The fixed point a joint to the world hangs on.
    anchor: Option<RigidBodyHandle>,
}

/// Something touched something (or stopped touching).
/// What a `walk` did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Walked {
    pub moved: Vec3,
    /// Standing on something.
    pub grounded: bool,
    /// Bumped into a wall on the way.
    pub hit_wall: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Touch {
    Started(Entity, Entity),
    Stopped(Entity, Entity),
}

pub struct Physics {
    pub world: PhysicsWorld,
    bodies: HashMap<Entity, RigidBodyHandle>,
    by_handle: HashMap<RigidBodyHandle, Entity>,
    touching: HashSet<(Entity, Entity)>,
    /// Steps a second (fixed, so the game behaves the same every time).
    pub rate: f32,
    leftover: f32,
    pub touches: Vec<Touch>,
    joints: HashMap<Entity, Made>,
    /// Joints that broke (the entity they were on), since `take_broken`.
    pub broken: Vec<Entity>,
    /// The project's collision matrix: the layers each layer bumps into (both must, for two things to collide).
    pub matrix: [u32; 32],
}

/// A project's physics settings (Physics settings: gravity, steps a second, what collides with what), kept in its
/// `physics.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Metres a second, each second, downward.
    pub gravity: f32,
    /// Physics steps a second.
    pub rate: f32,
    /// The layers each layer bumps into (one bit each, `layers::bit`).
    pub matrix: [u32; 32],
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { gravity: 9.81, rate: 60.0, matrix: [layers::ALL; 32] }
    }
}

impl Settings {
    pub fn file(project: &std::path::Path) -> std::path::PathBuf {
        project.join("physics.json")
    }

    /// A project's settings, and why they couldn't be read (then the defaults, and nothing is written over it).
    pub fn load(project: &std::path::Path) -> (Settings, Option<String>) {
        match hearth_save::load(&Settings::file(project)) {
            hearth_save::Loaded::Good(v) | hearth_save::Loaded::FromBackup(v) => match serde_json::from_value(v) {
                Ok(s) => (s, None),
                Err(e) => (Settings::default(), Some(format!("physics.json couldn't be read ({e}); it's left as it is"))),
            },
            hearth_save::Loaded::Missing => (Settings::default(), None),
            hearth_save::Loaded::Broken(why) => (Settings::default(), Some(why)),
        }
    }

    /// Saves them into the project's physics.json, keeping anything else in it (never over a file that can't be read).
    pub fn save(&self, project: &std::path::Path) -> Result<(), String> {
        let path = Settings::file(project);
        let mut v = match hearth_save::load(&path) {
            hearth_save::Loaded::Good(v) | hearth_save::Loaded::FromBackup(v) => v,
            hearth_save::Loaded::Missing => serde_json::json!({}),
            hearth_save::Loaded::Broken(why) => return Err(format!("{why}: not saved over it")),
        };
        let mine = serde_json::to_value(self).map_err(|e| e.to_string())?;
        if let (Some(o), Some(m)) = (v.as_object_mut(), mine.as_object()) {
            for (k, x) in m {
                o.insert(k.clone(), x.clone());
            }
        }
        hearth_save::write_atomic(&path, serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?.as_bytes())
    }

    /// Whether two layers bump into each other.
    pub fn bumps(&self, a: u8, b: u8) -> bool {
        self.matrix[(a & 31) as usize] & layers::bit(b) != 0 && self.matrix[(b & 31) as usize] & layers::bit(a) != 0
    }

    /// Makes two layers bump into each other, or pass through (both ways).
    pub fn set(&mut self, a: u8, b: u8, on: bool) {
        for (x, y) in [(a, b), (b, a)] {
            let m = &mut self.matrix[(x & 31) as usize];
            if on {
                *m |= layers::bit(y);
            } else {
                *m &= !layers::bit(y);
            }
        }
    }
}

impl Default for Physics {
    fn default() -> Physics {
        Physics::new()
    }
}

fn pair(a: Entity, b: Entity) -> (Entity, Entity) {
    if a <= b {
        (a, b)
    } else {
        (b, a)
    }
}

impl Physics {
    pub fn new() -> Physics {
        let mut world = PhysicsWorld::new();
        world.gravity = RVec::new(0.0, 0.0, -9.81);
        Physics { world, bodies: HashMap::new(), by_handle: HashMap::new(), touching: HashSet::new(), rate: 60.0, leftover: 0.0, touches: Vec::new(), joints: HashMap::new(), broken: Vec::new(), matrix: [layers::ALL; 32] }
    }

    /// Uses a project's settings: its gravity, steps a second and collision matrix.
    pub fn use_settings(&mut self, s: &Settings) {
        self.set_gravity(Vec3::new(0.0, 0.0, -s.gravity));
        self.rate = s.rate.clamp(10.0, 1000.0);
        self.matrix = s.matrix;
    }

    pub fn set_gravity(&mut self, g: Vec3) {
        self.world.gravity = to_r(g);
    }

    fn add(&mut self, w: &World, e: Entity) -> Result<(), String> {
        let (Some(body), Some(shape)) = (w.get::<Body>(e), w.get::<Shape>(e)) else { return Ok(()) };
        let t = w.get::<Transform>(e).copied().unwrap_or_default();
        let mut builder = match body {
            Body::Dynamic => RigidBodyBuilder::dynamic(),
            Body::Fixed => RigidBodyBuilder::fixed(),
            Body::Moved => RigidBodyBuilder::kinematic_position_based(),
        };
        // Thrown from the start (a broken piece flying off).
        if let (Body::Dynamic, Some(v)) = (body, w.get::<StartVelocity>(e)) {
            builder = builder.linvel(to_r(v.linear)).angvel(to_r(v.angular));
        }
        let handle = self.world.insert_body(builder.translation(to_r(t.translation)).ccd_enabled(*body == Body::Dynamic).build());
        if let Some(b) = self.world.bodies.get_mut(handle) {
            let q = t.rotation;
            b.set_rotation(rapier3d::math::Rotation::from_xyzw(q.x, q.y, q.z, q.w), false);
        }
        if matches!(shape.kind, ShapeKind::Mesh { .. } | ShapeKind::Heights { .. }) && *body != Body::Fixed {
            self.world.remove_body(handle);
            return Err("a mesh or heights shape can only be on a fixed body (use boxes, balls or capsules for things that move)".into());
        }
        let (geometry, offset) = match shared(&shape.kind, t.scale) {
            Ok(g) => g,
            Err(p) => {
                self.world.remove_body(handle);
                return Err(p);
            }
        };
        let mut collider = ColliderBuilder::new(geometry).friction(shape.friction).restitution(shape.bounciness).sensor(shape.sensor).collision_groups(shape.groups(&self.matrix)).user_data(shape.layer as u128);
        if let Some(o) = offset {
            collider = collider.position(o);
        }
        self.world.insert_collider(collider.build(), Some(handle));
        self.bodies.insert(e, handle);
        self.by_handle.insert(handle, e);
        Ok(())
    }

    /// Brings physics in step with the world: new bodies in, removed ones out, moved bodies to their transforms.
    pub fn sync(&mut self, w: &World) -> Vec<String> {
        let mut problems = Vec::new();
        let gone: Vec<Entity> = self.bodies.keys().copied().filter(|&e| !w.is_alive(e) || !w.has::<Body>(e)).collect();
        for e in gone {
            if let Some(h) = self.bodies.remove(&e) {
                self.by_handle.remove(&h);
                self.world.remove_body(h);
            }
        }
        let wanted: Vec<Entity> = w.with_both::<Body, Shape>().into_iter().filter(|e| !self.bodies.contains_key(e)).collect();
        for e in wanted {
            if w.has::<Parent>(e) {
                problems.push(format!("{e:?}: a physics body can't have a parent (it moves on its own)"));
                continue;
            }
            if let Err(p) = self.add(w, e) {
                problems.push(format!("{e:?}: {p}"));
            }
        }
        // Layers changed (the editor, the game): the collider follows.
        for (e, h) in &self.bodies {
            let Some(shape) = w.get::<Shape>(*e) else { continue };
            let Some(c) = self.world.bodies.get(*h).and_then(|b| b.colliders().first().copied()) else { continue };
            if let Some(col) = self.world.colliders.get_mut(c) {
                if col.collision_groups() != shape.groups(&self.matrix) {
                    col.set_collision_groups(shape.groups(&self.matrix));
                    col.user_data = shape.layer as u128;
                    // A resting thing wakes up, so it falls through what it no longer bumps into.
                    if let Some(b) = self.world.bodies.get_mut(*h) {
                        b.wake_up(true);
                    }
                }
            }
        }
        problems.append(&mut self.sync_joints(w));
        for (e, h) in &self.bodies {
            if w.get::<Body>(*e) == Some(&Body::Moved) {
                if let (Some(t), Some(b)) = (w.get::<Transform>(*e), self.world.bodies.get_mut(*h)) {
                    let q = t.rotation;
                    b.set_next_kinematic_position(rapier3d::math::Pose::from_parts(to_r(t.translation), rapier3d::math::Rotation::from_xyzw(q.x, q.y, q.z, q.w)));
                }
            }
        }
        problems
    }

    /// The world's origin moved by `by` (`World::shift_origin`, hearth-game's floating origin): every body moves
    /// back by it too, so nothing moves in the whole world. Call it with the world's shift, before the next step.
    pub fn shift_origin(&mut self, by: Vec3) {
        if by == Vec3::ZERO {
            return;
        }
        for (_, b) in self.world.bodies.iter_mut() {
            let t = from_r(b.translation()) - by;
            if b.is_kinematic() {
                b.set_next_kinematic_translation(to_r(t));
            }
            b.set_translation(to_r(t), false);
        }
    }

    /// One step of a force region's push on every dynamic thing inside it.
    fn push_inside(&mut self, e: Entity, region: &ForceRegion, t: &Transform, dt: f32) {
        let Some(h) = self.bodies.get(&e) else { return };
        let Some(c) = self.world.bodies.get(*h).and_then(|b| b.colliders().first().copied()) else { return };
        let Some(col) = self.world.colliders.get(c) else { return };
        let (shape, pose) = (col.shared_shape().clone(), *col.position());
        let inside: Vec<RigidBodyHandle> = {
            let q = self.world.query_pipeline_with_filter(QueryFilter::default().exclude_rigid_body(*h).exclude_sensors());
            q.intersect_shape(pose, shape.as_ref()).filter_map(|(_, c)| c.parent()).collect()
        };
        for b in inside {
            let Some(body) = self.world.bodies.get_mut(b) else { continue };
            if !body.is_dynamic() {
                continue;
            }
            let (v, at, m) = (from_r(body.linvel()), from_r(body.translation()), body.mass());
            let accel = match &region.kind {
                ForceKind::Wind { direction } => direction.normalize_or_zero() * region.strength,
                ForceKind::Local { direction } => (t.rotation * *direction).normalize_or_zero() * region.strength,
                ForceKind::Point => (at - t.translation).normalize_or_zero() * region.strength,
                // Never more than stopping it (a very thick region doesn't throw things backwards).
                ForceKind::Drag => -v * region.strength.max(0.0).min(1.0 / dt.max(1e-6)),
            };
            body.apply_impulse(to_r(accel * m * dt), true);
        }
    }

    fn drop_joint(&mut self, e: Entity) {
        if let Some(m) = self.joints.remove(&e) {
            self.world.remove_impulse_joint(m.handle);
            if let Some(a) = m.anchor {
                self.world.remove_body(a);
            }
        }
    }

    fn sync_joints(&mut self, w: &World) -> Vec<String> {
        let mut problems = Vec::new();
        // Joints whose thing, setting or partner changed or went away are taken down (and made again below).
        let stale: Vec<Entity> = self
            .joints
            .iter()
            .filter(|(e, m)| w.get::<Joint>(**e) != Some(&m.joint) || !self.bodies.contains_key(e) || m.other.is_some_and(|o| !self.bodies.contains_key(&o) || w.find(&m.joint.to) != Some(o)))
            .map(|(e, _)| *e)
            .collect();
        for e in stale {
            self.drop_joint(e);
        }
        let wanted: Vec<(Entity, Joint)> = w.query::<Joint>().filter(|(e, _)| !self.joints.contains_key(e)).map(|(e, j)| (e, j.clone())).collect();
        for (e, j) in wanted {
            let Some(&h1) = self.bodies.get(&e) else {
                problems.push(format!("{e:?}: a joint needs a physics body and shape on the same thing"));
                continue;
            };
            let other = if j.to.is_empty() {
                None
            } else {
                match w.find(&j.to).filter(|o| self.bodies.contains_key(o) && *o != e) {
                    Some(o) => Some(o),
                    None => {
                        problems.push(format!("{e:?}: the joint is to \"{}\", but nothing with that name has a physics body", j.to));
                        continue;
                    }
                }
            };
            let t1 = w.get::<Transform>(e).copied().unwrap_or_default();
            let anchor_world = t1.translation + t1.rotation * (j.at * t1.scale);
            let local1 = j.at * t1.scale;
            let (h2, t2, anchor) = match other {
                Some(o) => (self.bodies[&o], w.get::<Transform>(o).copied().unwrap_or_default(), None),
                None => {
                    let a = self.world.insert_body(RigidBodyBuilder::fixed().pose(pose_r(t1.translation, t1.rotation)).build());
                    (a, t1, Some(a))
                }
            };
            let local2 = t2.rotation.inverse() * (anchor_world - t2.translation);
            // The joint's own x axis along the hinge or slide, the same way round on both sides.
            let axis = match &j.kind {
                JointKind::Hinge { axis, .. } | JointKind::Slider { axis, .. } => axis.try_normalize().unwrap_or(Vec3::Z),
                _ => Vec3::X,
            };
            let r1 = Quat::from_rotation_arc(Vec3::X, axis);
            let r2 = t2.rotation.inverse() * t1.rotation * r1;
            use rapier3d::prelude::{FixedJointBuilder, PrismaticJointBuilder, RevoluteJointBuilder, RopeJointBuilder, SphericalJointBuilder, SpringJointBuilder};
            let mut g: GenericJoint = match &j.kind {
                JointKind::Weld => FixedJointBuilder::new().into(),
                JointKind::Hinge { limits, motor, .. } => {
                    let mut b = RevoluteJointBuilder::new(RVec::X);
                    if let Some([lo, hi]) = limits {
                        b = b.limits([lo.min(*hi).to_radians(), hi.max(*lo).to_radians()]);
                    }
                    if *motor != 0.0 {
                        b = b.motor_velocity(motor.to_radians(), 1.0e4).motor_max_force(1.0e6);
                    }
                    b.into()
                }
                JointKind::Ball => {
                    let mut b = SphericalJointBuilder::new();
                    if j.swing > 0.0 {
                        let s = j.swing.min(180.0).to_radians();
                        for axis in [rapier3d::prelude::JointAxis::AngX, rapier3d::prelude::JointAxis::AngY, rapier3d::prelude::JointAxis::AngZ] {
                            b = b.limits(axis, [-s, s]);
                        }
                    }
                    b.into()
                }
                JointKind::Slider { limits, .. } => {
                    let mut b = PrismaticJointBuilder::new(RVec::X);
                    if let Some([lo, hi]) = limits {
                        b = b.limits([lo.min(*hi), hi.max(*lo)]);
                    }
                    b.into()
                }
                JointKind::Rope { length } => RopeJointBuilder::new(length.max(0.0)).into(),
                JointKind::Spring { length, stiffness, damping } => SpringJointBuilder::new(length.max(0.0), stiffness.max(0.0), damping.max(0.0)).into(),
            };
            g.set_local_frame1(pose_r(local1, r1));
            g.set_local_frame2(pose_r(local2, r2));
            g.set_contacts_enabled(j.bump_each_other);
            let handle = self.world.insert_impulse_joint(h1, h2, g);
            self.joints.insert(e, Made { joint: j, handle, other, anchor });
        }
        problems
    }

    /// Joints that broke since the last call (the things they were on).
    pub fn take_broken(&mut self) -> Vec<Entity> {
        std::mem::take(&mut self.broken)
    }

    /// Moves physics on by `dt` (in fixed steps) and writes where dynamic things ended up back to their transforms.
    pub fn step(&mut self, w: &mut World, dt: f32) -> Vec<String> {
        let problems = self.sync(w);
        let step = 1.0 / self.rate.max(1.0);
        self.world.integration_parameters.dt = step;
        self.leftover += dt;
        let mut steps = 0;
        let regions: Vec<(Entity, ForceRegion, Transform)> = self.bodies.keys().filter_map(|e| Some((*e, w.get::<ForceRegion>(*e)?.clone(), w.get::<Transform>(*e).copied().unwrap_or_default()))).collect();
        while self.leftover >= step && steps < 8 {
            for (e, region, t) in &regions {
                self.push_inside(*e, region, t, step);
            }
            self.world.step();
            self.leftover -= step;
            steps += 1;
        }
        if steps == 8 {
            self.leftover = 0.0; // too slow to keep up: drop the backlog instead of freezing
        }
        // Joints pulled harder than they can take break, and come off the thing (so they stay broken when saved).
        let snapped: Vec<Entity> = self
            .joints
            .iter()
            .filter(|(_, m)| m.joint.breaks_at > 0.0)
            .filter(|(_, m)| {
                self.world.impulse_joints.get(m.handle).is_some_and(|j| {
                    let i = j.impulses;
                    Vec3::new(i[0], i[1], i[2]).length() / step > m.joint.breaks_at
                })
            })
            .map(|(e, _)| *e)
            .collect();
        for e in snapped {
            self.drop_joint(e);
            w.remove::<Joint>(e);
            self.broken.push(e);
        }
        for (e, h) in &self.bodies {
            if w.get::<Body>(*e) != Some(&Body::Dynamic) {
                continue;
            }
            if let (Some(b), Some(t)) = (self.world.bodies.get(*h), w.get_mut::<Transform>(*e)) {
                t.translation = from_r(b.translation());
                let r = b.rotation();
                t.rotation = Quat::from_xyzw(r.x, r.y, r.z, r.w);
            }
        }
        // Touches that started and stopped.
        let mut now = HashSet::new();
        for p in self.world.contact_pairs() {
            if !p.has_any_active_contact() {
                continue;
            }
            let (a, b) = (self.world.colliders.get(p.collider1).and_then(|c| c.parent()), self.world.colliders.get(p.collider2).and_then(|c| c.parent()));
            if let (Some(a), Some(b)) = (a.and_then(|h| self.by_handle.get(&h)), b.and_then(|h| self.by_handle.get(&h))) {
                now.insert(pair(*a, *b));
            }
        }
        for (c1, c2, intersecting) in self.world.narrow_phase.intersection_pairs() {
            if !intersecting {
                continue;
            }
            let a = self.world.colliders.get(c1).and_then(|c| c.parent()).and_then(|h| self.by_handle.get(&h));
            let b = self.world.colliders.get(c2).and_then(|c| c.parent()).and_then(|h| self.by_handle.get(&h));
            if let (Some(a), Some(b)) = (a, b) {
                now.insert(pair(*a, *b));
            }
        }
        let mut started: Vec<_> = now.difference(&self.touching).copied().collect();
        let mut stopped: Vec<_> = self.touching.difference(&now).copied().collect();
        started.sort();
        stopped.sort();
        self.touches.extend(started.into_iter().map(|(a, b)| Touch::Started(a, b)));
        self.touches.extend(stopped.into_iter().map(|(a, b)| Touch::Stopped(a, b)));
        self.touching = now;
        problems
    }

    /// What a ray from `from` along `dir` hits first, and how far away (within `max`).
    pub fn ray(&self, from: Vec3, dir: Vec3, max: f32, ignore: Option<Entity>) -> Option<(Entity, f32)> {
        self.ray_past(from, dir, max, ignore.as_slice())
    }

    /// A ray that passes through the given entities.
    pub fn ray_past(&self, from: Vec3, dir: Vec3, max: f32, ignore: &[Entity]) -> Option<(Entity, f32)> {
        let skip: Vec<_> = ignore.iter().filter_map(|e| self.bodies.get(e).copied()).collect();
        let pred = |_: rapier3d::geometry::ColliderHandle, c: &rapier3d::geometry::Collider| c.parent().is_none_or(|p| !skip.contains(&p));
        let filter = QueryFilter::default().predicate(&pred);
        let q = self.world.query_pipeline_with_filter(filter);
        let (collider, toi) = q.cast_ray(&Ray::new(to_r(from), to_r(dir.normalize_or_zero())), max, true)?;
        let parent = self.world.colliders.get(collider)?.parent()?;
        Some((*self.by_handle.get(&parent)?, toi))
    }

    fn filter_pred(&self, ignore: &[Entity], layers: u32) -> impl Fn(rapier3d::geometry::ColliderHandle, &rapier3d::geometry::Collider) -> bool {
        let skip: Vec<_> = ignore.iter().filter_map(|e| self.bodies.get(e).copied()).collect();
        move |_: rapier3d::geometry::ColliderHandle, c: &rapier3d::geometry::Collider| c.parent().is_none_or(|p| !skip.contains(&p)) && layers & layers::bit((c.user_data & 31) as u8) != 0
    }

    fn entity_of(&self, c: rapier3d::geometry::ColliderHandle) -> Option<Entity> {
        let parent = self.world.colliders.get(c)?.parent()?;
        self.by_handle.get(&parent).copied()
    }

    /// A ray that says where and which way it hit: passes through `ignore` and trigger areas, and only hits
    /// shapes on the `layers` given (`layers::ALL` for everything).
    pub fn ray_hit(&self, from: Vec3, dir: Vec3, max: f32, ignore: &[Entity], layers: u32) -> Option<Hit> {
        let pred = self.filter_pred(ignore, layers);
        let q = self.world.query_pipeline_with_filter(QueryFilter::default().exclude_sensors().predicate(&pred));
        let d = dir.normalize_or_zero();
        let (c, hit) = q.cast_ray_and_get_normal(&Ray::new(to_r(from), to_r(d)), max, true)?;
        Some(Hit { entity: self.entity_of(c)?, distance: hit.time_of_impact, point: from + d * hit.time_of_impact, normal: from_r(hit.normal) })
    }

    /// Sweeps a shape (a ball, box or capsule) from `from`, turned by `rotation`, along `dir` for up to `max`
    /// metres: the first thing it would hit (a sword swing, a thrown crate, will a monster get through). Passes
    /// through `ignore` and trigger areas; only hits the `layers` given.
    #[allow(clippy::too_many_arguments)]
    pub fn sweep(&self, shape: &ShapeKind, from: Vec3, rotation: Quat, dir: Vec3, max: f32, ignore: &[Entity], layers: u32) -> Option<Hit> {
        if matches!(shape, ShapeKind::Mesh { .. } | ShapeKind::Heights { .. }) {
            return None;
        }
        let (geometry, _) = shared(shape, Vec3::ONE).ok()?;
        let pred = self.filter_pred(ignore, layers);
        let q = self.world.query_pipeline_with_filter(QueryFilter::default().exclude_sensors().predicate(&pred));
        let d = dir.normalize_or_zero();
        let options = rapier3d::parry::query::ShapeCastOptions { max_time_of_impact: max, stop_at_penetration: true, ..Default::default() };
        let (c, hit) = q.cast_shape(&pose_r(from, rotation * upright(shape)), to_r(d), geometry.as_ref(), options)?;
        Some(Hit { entity: self.entity_of(c)?, distance: hit.time_of_impact, point: from_r(hit.witness1), normal: from_r(hit.normal1) })
    }

    /// Everything a shape (ball, box or capsule) placed at `at` would overlap: is there room here. Leaves out
    /// `ignore` and trigger areas; only the `layers` given. Sorted, so it's the same every time.
    pub fn overlapping(&self, shape: &ShapeKind, at: Vec3, rotation: Quat, ignore: &[Entity], layers: u32) -> Vec<Entity> {
        if matches!(shape, ShapeKind::Mesh { .. } | ShapeKind::Heights { .. }) {
            return Vec::new();
        }
        let Ok((geometry, _)) = shared(shape, Vec3::ONE) else { return Vec::new() };
        let pred = self.filter_pred(ignore, layers);
        let q = self.world.query_pipeline_with_filter(QueryFilter::default().exclude_sensors().predicate(&pred));
        let mut out: Vec<Entity> = q.intersect_shape(pose_r(at, rotation), geometry.as_ref()).filter_map(|(c, _)| self.entity_of(c)).collect();
        out.sort();
        out.dedup();
        out
    }

    /// Moves a walking character (a `Moved` body with a capsule or other shape) by `motion` the way a person
    /// moves: sliding along walls, up steps no higher than `step_height`, up slopes no steeper than `max_slope`
    /// degrees, and staying on the ground going down. Moves its transform; gives back what happened. None until
    /// physics has the body (after the first `step`).
    pub fn walk(&self, w: &mut World, e: Entity, motion: Vec3, dt: f32, step_height: f32, max_slope: f32) -> Option<Walked> {
        use rapier3d::control::{CharacterAutostep, CharacterLength, KinematicCharacterController};
        let h = *self.bodies.get(&e)?;
        let body = self.world.bodies.get(h)?;
        let collider = self.world.colliders.get(*body.colliders().first()?)?;
        let t = *w.get::<Transform>(e)?;
        let pose = rapier3d::math::Pose::from_parts(to_r(t.translation), rapier3d::math::Rotation::from_xyzw(t.rotation.x, t.rotation.y, t.rotation.z, t.rotation.w));
        let slope = max_slope.clamp(1.0, 89.0).to_radians();
        let ctrl = KinematicCharacterController {
            up: RVec::Z,
            offset: CharacterLength::Absolute(0.02),
            autostep: (step_height > 0.0).then_some(CharacterAutostep { max_height: CharacterLength::Absolute(step_height), min_width: CharacterLength::Absolute(0.15), include_dynamic_bodies: false }),
            max_slope_climb_angle: slope,
            min_slope_slide_angle: (slope + 0.05).min(1.55),
            snap_to_ground: Some(CharacterLength::Absolute(step_height.max(0.1))),
            ..KinematicCharacterController::default()
        };
        let filter = QueryFilter::default().exclude_rigid_body(h).exclude_sensors();
        let q = self.world.query_pipeline_with_filter(filter);
        let mut hit_wall = false;
        let m = ctrl.move_shape(dt, &q, collider.shape(), &pose, to_r(motion), |c| {
            if c.hit.normal1.z.abs() < 0.7 {
                hit_wall = true;
            }
        });
        let moved = from_r(m.translation);
        if let Some(t) = w.get_mut::<Transform>(e) {
            t.translation += moved;
        }
        Some(Walked { moved, grounded: m.grounded, hit_wall })
    }

    /// Pushes a dynamic thing (an explosion, a kick).
    pub fn push(&mut self, e: Entity, impulse: Vec3) {
        if let Some(b) = self.bodies.get(&e).and_then(|h| self.world.bodies.get_mut(*h)) {
            b.apply_impulse(to_r(impulse), true);
        }
    }

    /// Whether a body has gone to sleep (come to rest; physics stops moving it until something wakes it).
    pub fn is_sleeping(&self, e: Entity) -> Option<bool> {
        self.bodies.get(&e).and_then(|h| self.world.bodies.get(*h)).map(|b| b.is_sleeping())
    }

    pub fn velocity(&self, e: Entity) -> Option<Vec3> {
        self.bodies.get(&e).and_then(|h| self.world.bodies.get(*h)).map(|b| from_r(b.linvel()))
    }

    pub fn take_touches(&mut self) -> Vec<Touch> {
        std::mem::take(&mut self.touches)
    }
}
