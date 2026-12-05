//! Entities and components: the things in a level (an entity is just an id) and what they have (components: a
//! name, a transform, a mesh, a light, a script...). Systems run each frame in the order they were added.
//! Parents and children move together. Levels are saved and loaded as JSON (atomic writes, with a backup).
//!
//! This is the Rust rewrite of O3DE's AzFramework entities and components.
//!
//! Components talk through events (EBus): `send` and `send_to` queue one for systems to `read` (this frame's and
//! last frame's), and `listen` handlers hear `notify` / `notify_to` at once. Components can need others
//! (`require`: adding a door adds its collision shape first) and do something when added or taken off
//! (`on_add`, `on_remove`: activation and deactivation, needed ones first).

pub mod scene;

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::rc::Rc;

use glam::{Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};

/// An entity: its slot and which use of that slot (so an old id never points at a new entity).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Entity {
    pub index: u32,
    pub generation: u32,
}

trait AnyStorage: Any {
    fn remove_entity(&mut self, e: Entity);
    fn has_entity(&self, e: Entity) -> bool;
    fn as_any(&self) -> &dyn Any;
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

/// One component type's values, packed together (fast to go through), with a lookup by entity.
struct Storage<T> {
    values: Vec<T>,
    owners: Vec<Entity>,
    slot: Vec<Option<usize>>,
}

impl<T: 'static> Storage<T> {
    fn new() -> Storage<T> {
        Storage { values: Vec::new(), owners: Vec::new(), slot: Vec::new() }
    }
    fn index(&self, e: Entity) -> Option<usize> {
        let i = (*self.slot.get(e.index as usize)?)?;
        (self.owners[i] == e).then_some(i)
    }
    fn insert(&mut self, e: Entity, v: T) {
        if let Some(i) = self.index(e) {
            self.values[i] = v;
            return;
        }
        if self.slot.len() <= e.index as usize {
            self.slot.resize(e.index as usize + 1, None);
        }
        self.slot[e.index as usize] = Some(self.values.len());
        self.values.push(v);
        self.owners.push(e);
    }
    fn take(&mut self, e: Entity) -> Option<T> {
        let i = self.index(e)?;
        self.slot[e.index as usize] = None;
        let last = self.values.len() - 1;
        if i != last {
            let moved = self.owners[last];
            self.slot[moved.index as usize] = Some(i);
        }
        self.owners.swap_remove(i);
        Some(self.values.swap_remove(i))
    }
}

impl<T: 'static> AnyStorage for Storage<T> {
    fn remove_entity(&mut self, e: Entity) {
        self.take(e);
    }
    fn has_entity(&self, e: Entity) -> bool {
        self.index(e).is_some()
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Name(pub String);

/// Where a thing is, relative to its parent (or the world).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Transform {
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

impl Default for Transform {
    fn default() -> Transform {
        Transform { translation: Vec3::ZERO, rotation: Quat::IDENTITY, scale: Vec3::ONE }
    }
}

impl Transform {
    pub fn at(translation: Vec3) -> Transform {
        Transform { translation, ..Transform::default() }
    }
    pub fn matrix(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.scale, self.rotation, self.translation)
    }
}

/// Where a thing is in the world (worked out from the transforms up its parents).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlobalTransform(pub Mat4);

/// Where the world's (0, 0, 0) is in the whole place, in metres, in double precision (a world resource; none is
/// (0, 0, 0)). Huge worlds (Iron Horizon's lines over 50 miles) keep what's near the camera close to (0, 0, 0), where
/// 32-bit numbers are exact to well under a millimetre, by moving everything back now and then
/// (`World::shift_origin`); the true place of anything is this plus its position (`World::global`).
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Origin(pub glam::DVec3);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Parent(pub Entity);

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Children(pub Vec<Entity>);

/// Frame time, for systems.
#[derive(Clone, Copy, Debug, Default)]
pub struct Time {
    pub delta: f32,
    pub elapsed: f64,
    pub frame: u64,
}

type Hook = Rc<dyn Fn(&mut World, Entity)>;
type Handler = Rc<dyn Fn(&mut World, Option<Entity>, &dyn Any)>;

/// Queued events of one type: last frame's and this frame's, each with who it's for (None: everyone).
struct Queue<T> {
    last: Vec<(Option<Entity>, T)>,
    now: Vec<(Option<Entity>, T)>,
}

trait AnyQueue: Any {
    fn next_frame(&mut self);
    fn as_any(&self) -> &dyn Any;
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

impl<T: 'static> AnyQueue for Queue<T> {
    fn next_frame(&mut self) {
        self.last = std::mem::take(&mut self.now);
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

#[derive(Default)]
pub struct World {
    generations: Vec<u32>,
    alive: Vec<bool>,
    free: Vec<u32>,
    storages: HashMap<TypeId, Box<dyn AnyStorage>>,
    resources: HashMap<TypeId, Box<dyn Any>>,
    queues: HashMap<TypeId, Box<dyn AnyQueue>>,
    handlers: HashMap<TypeId, Vec<Handler>>,
    /// What each component type needs added first (by adding a made-up one when it's missing).
    needs: HashMap<TypeId, Vec<Hook>>,
    added: HashMap<TypeId, Vec<Hook>>,
    removed: HashMap<TypeId, Vec<Hook>>,
}

impl World {
    pub fn new() -> World {
        World::default()
    }

    pub fn spawn(&mut self) -> Entity {
        if let Some(i) = self.free.pop() {
            self.alive[i as usize] = true;
            return Entity { index: i, generation: self.generations[i as usize] };
        }
        self.generations.push(0);
        self.alive.push(true);
        Entity { index: (self.generations.len() - 1) as u32, generation: 0 }
    }

    /// A new entity with a name and a transform.
    pub fn spawn_named(&mut self, name: &str, t: Transform) -> Entity {
        let e = self.spawn();
        self.insert(e, Name(name.into()));
        self.insert(e, t);
        e
    }

    pub fn is_alive(&self, e: Entity) -> bool {
        self.alive.get(e.index as usize).copied().unwrap_or(false) && self.generations[e.index as usize] == e.generation
    }

    /// Removes an entity, its components and its children (and theirs).
    pub fn despawn(&mut self, e: Entity) {
        if !self.is_alive(e) {
            return;
        }
        if let Some(children) = self.get::<Children>(e).cloned() {
            for c in children.0 {
                self.despawn(c);
            }
        }
        if let Some(Parent(p)) = self.get::<Parent>(e).copied() {
            if let Some(ch) = self.get_mut::<Children>(p) {
                ch.0.retain(|&c| c != e);
            }
        }
        // Taken-off hooks first, while the entity still has everything.
        if !self.removed.is_empty() {
            let hooks: Vec<Hook> = self.removed.iter().filter(|(t, _)| self.storages.get(t).is_some_and(|s| s.has_entity(e))).flat_map(|(_, h)| h.iter().cloned()).collect();
            for h in hooks {
                h(self, e);
            }
        }
        for s in self.storages.values_mut() {
            s.remove_entity(e);
        }
        let i = e.index as usize;
        self.alive[i] = false;
        self.generations[i] = self.generations[i].wrapping_add(1);
        self.free.push(e.index);
    }

    /// Where (0, 0, 0) is in the whole place (double precision).
    pub fn origin(&self) -> glam::DVec3 {
        self.resource::<Origin>().map(|o| o.0).unwrap_or(glam::DVec3::ZERO)
    }

    /// A position here as a place in the whole world (double precision).
    pub fn global(&self, local: Vec3) -> glam::DVec3 {
        self.origin() + local.as_dvec3()
    }

    /// A place in the whole world as a position here (near the camera: exact).
    pub fn local(&self, global: glam::DVec3) -> Vec3 {
        (global - self.origin()).as_vec3()
    }

    /// Moves (0, 0, 0) to `by` (from where it is now): every top-level thing moves back by `by` (children follow
    /// their parents), so nothing moves in the whole world, only the numbers. The physics, particles and anything
    /// else keeping positions of its own are moved by their owners (hearth-game's floating origin does them all).
    pub fn shift_origin(&mut self, by: Vec3) {
        if by == Vec3::ZERO {
            return;
        }
        let roots: Vec<Entity> = self.query::<Transform>().map(|(e, _)| e).filter(|e| !self.has::<Parent>(*e)).collect();
        for e in roots {
            if let Some(t) = self.get_mut::<Transform>(e) {
                t.translation -= by;
            }
        }
        let o = self.origin() + by.as_dvec3();
        self.insert_resource(Origin(o));
        self.update_transforms();
    }

    /// Changes every `T` on every core at once (systems with heavy work per entity: particles, crowds, cloth): the
    /// values are split into a part per core, each worked on its own thread. `f` must only touch its own value.
    pub fn par_for_each_mut<T: Send + Sync + 'static>(&mut self, f: impl Fn(Entity, &mut T) + Sync) {
        let st = self.storage_mut::<T>();
        let n = st.values.len();
        let cores = std::thread::available_parallelism().map(|c| c.get()).unwrap_or(1).min(n.max(1));
        if cores <= 1 || n < 64 {
            for (v, e) in st.values.iter_mut().zip(st.owners.iter()) {
                f(*e, v);
            }
            return;
        }
        let chunk = n.div_ceil(cores);
        let owners = &st.owners;
        let f = &f;
        std::thread::scope(|scope| {
            for (k, part) in st.values.chunks_mut(chunk).enumerate() {
                let who = &owners[k * chunk..(k * chunk + part.len())];
                scope.spawn(move || {
                    for (v, e) in part.iter_mut().zip(who) {
                        f(*e, v);
                    }
                });
            }
        });
    }

    /// Like `par_for_each_mut`, with another component of the same entity to read (an emitter's settings beside its
    /// state). Entities without a `B` are skipped.
    pub fn par_join<A: Send + Sync + 'static, B: Sync + 'static>(&mut self, f: impl Fn(Entity, &mut A, &B) + Sync) {
        assert_ne!(TypeId::of::<A>(), TypeId::of::<B>(), "par_join needs two different components");
        self.storage_mut::<A>();
        let b_ptr: *const Storage<B> = match self.storage::<B>() {
            Some(b) => b,
            None => return,
        };
        // SAFETY: A and B are different types, so their storages are different boxes in the map: the one changed
        // (A, through `&mut self`) and the one read (B) never overlap, and the map isn't changed while both are held.
        let b: &Storage<B> = unsafe { &*b_ptr };
        let a = self.storage_mut::<A>();
        let n = a.values.len();
        let cores = std::thread::available_parallelism().map(|c| c.get()).unwrap_or(1).min(n.max(1));
        let chunk = n.div_ceil(cores.max(1)).max(1);
        let owners = &a.owners;
        let f = &f;
        std::thread::scope(|scope| {
            for (k, part) in a.values.chunks_mut(chunk).enumerate() {
                let who = &owners[k * chunk..(k * chunk + part.len())];
                scope.spawn(move || {
                    for (v, e) in part.iter_mut().zip(who) {
                        if let Some(i) = b.index(*e) {
                            f(*e, v, &b.values[i]);
                        }
                    }
                });
            }
        });
    }

    fn storage<T: 'static>(&self) -> Option<&Storage<T>> {
        self.storages.get(&TypeId::of::<T>()).and_then(|s| s.as_any().downcast_ref())
    }

    fn storage_mut<T: 'static>(&mut self) -> &mut Storage<T> {
        self.storages
            .entry(TypeId::of::<T>())
            .or_insert_with(|| Box::new(Storage::<T>::new()))
            .as_any_mut()
            .downcast_mut()
            .expect("a storage holds its own type")
    }

    /// Gives an entity a component (replacing one of the same type). Does nothing for a removed entity.
    /// The first time an entity gets a T, what T needs is added first, then T's `on_add` hooks run.
    pub fn insert<T: 'static>(&mut self, e: Entity, v: T) {
        if !self.is_alive(e) {
            return;
        }
        let new = !self.has::<T>(e);
        let t = TypeId::of::<T>();
        if new {
            if let Some(needs) = self.needs.get(&t).cloned() {
                for n in needs {
                    n(self, e);
                }
            }
        }
        self.storage_mut::<T>().insert(e, v);
        if new {
            if let Some(hooks) = self.added.get(&t).cloned() {
                for h in hooks {
                    h(self, e);
                }
            }
        }
    }

    /// Takes a component off (its `on_remove` hooks run first, with it still on).
    pub fn remove<T: 'static>(&mut self, e: Entity) -> Option<T> {
        if self.has::<T>(e) {
            if let Some(hooks) = self.removed.get(&TypeId::of::<T>()).cloned() {
                for h in hooks {
                    h(self, e);
                }
            }
        }
        self.storage_mut::<T>().take(e)
    }

    /// An entity with an A needs a B: adding an A to one without a B adds `B::default()` first (and what B needs).
    pub fn require<A: 'static, B: Default + 'static>(&mut self) {
        self.needs.entry(TypeId::of::<A>()).or_default().push(Rc::new(|w: &mut World, e: Entity| {
            if !w.has::<B>(e) {
                w.insert(e, B::default());
            }
        }));
    }

    /// Runs when an entity first gets a T (after what T needs; a level's entities get theirs as they're loaded).
    pub fn on_add<T: 'static>(&mut self, f: impl Fn(&mut World, Entity) + 'static) {
        self.added.entry(TypeId::of::<T>()).or_default().push(Rc::new(f));
    }

    /// Runs when a T is taken off an entity or the entity goes (with the T still on).
    pub fn on_remove<T: 'static>(&mut self, f: impl Fn(&mut World, Entity) + 'static) {
        self.removed.entry(TypeId::of::<T>()).or_default().push(Rc::new(f));
    }

    fn queue_mut<T: 'static>(&mut self) -> &mut Queue<T> {
        self.queues
            .entry(TypeId::of::<T>())
            .or_insert_with(|| Box::new(Queue::<T> { last: Vec::new(), now: Vec::new() }))
            .as_any_mut()
            .downcast_mut()
            .expect("a queue holds its own type")
    }

    /// Queues an event for everyone (read with `read`, this frame and next).
    pub fn send<T: 'static>(&mut self, ev: T) {
        self.queue_mut::<T>().now.push((None, ev));
    }

    /// Queues an event for one entity (read with `read_for`).
    pub fn send_to<T: 'static>(&mut self, e: Entity, ev: T) {
        self.queue_mut::<T>().now.push((Some(e), ev));
    }

    /// The T events sent last frame and this frame so far, oldest first, with who each was for.
    pub fn read<T: 'static>(&self) -> impl Iterator<Item = (Option<Entity>, &T)> {
        let q = self.queues.get(&TypeId::of::<T>()).and_then(|q| q.as_any().downcast_ref::<Queue<T>>());
        q.into_iter().flat_map(|q| q.last.iter().chain(q.now.iter()).map(|(e, v)| (*e, v)))
    }

    /// The T events for an entity (sent to it, or to everyone).
    pub fn read_for<T: 'static>(&self, e: Entity) -> impl Iterator<Item = &T> {
        self.read::<T>().filter(move |(to, _)| to.is_none_or(|to| to == e)).map(|(_, v)| v)
    }

    /// Moves the event queues on a frame (`Schedule::run` does this): last frame's are dropped.
    pub fn next_frame(&mut self) {
        for q in self.queues.values_mut() {
            q.next_frame();
        }
    }

    /// Hears T events the moment they're `notify`d (the handler gets who it was for, None for everyone).
    pub fn listen<T: 'static>(&mut self, f: impl Fn(&mut World, Option<Entity>, &T) + 'static) {
        self.handlers.entry(TypeId::of::<T>()).or_default().push(Rc::new(move |w: &mut World, to: Option<Entity>, ev: &dyn Any| {
            if let Some(ev) = ev.downcast_ref::<T>() {
                f(w, to, ev);
            }
        }));
    }

    /// Tells every `listen`er now. Returns how many heard it.
    pub fn notify<T: 'static>(&mut self, ev: &T) -> usize {
        self.call(None, ev)
    }

    /// Tells the listeners now that it's for this entity.
    pub fn notify_to<T: 'static>(&mut self, e: Entity, ev: &T) -> usize {
        self.call(Some(e), ev)
    }

    fn call<T: 'static>(&mut self, to: Option<Entity>, ev: &T) -> usize {
        let hs = self.handlers.get(&TypeId::of::<T>()).cloned().unwrap_or_default();
        for h in &hs {
            h(self, to, ev);
        }
        hs.len()
    }

    pub fn get<T: 'static>(&self, e: Entity) -> Option<&T> {
        let s = self.storage::<T>()?;
        s.index(e).map(|i| &s.values[i])
    }

    pub fn get_mut<T: 'static>(&mut self, e: Entity) -> Option<&mut T> {
        let s = self.storage_mut::<T>();
        s.index(e).map(move |i| &mut s.values[i])
    }

    pub fn has<T: 'static>(&self, e: Entity) -> bool {
        self.get::<T>(e).is_some()
    }

    /// Every entity with a T, and its T.
    pub fn query<T: 'static>(&self) -> impl Iterator<Item = (Entity, &T)> {
        self.storage::<T>().into_iter().flat_map(|s| s.owners.iter().copied().zip(s.values.iter()))
    }

    /// Changes every T in place.
    pub fn for_each_mut<T: 'static>(&mut self, mut f: impl FnMut(Entity, &mut T)) {
        let s = self.storage_mut::<T>();
        for (e, v) in s.owners.iter().copied().zip(s.values.iter_mut()) {
            f(e, v);
        }
    }

    /// The entities that have both an A and a B.
    pub fn with_both<A: 'static, B: 'static>(&self) -> Vec<Entity> {
        self.query::<A>().map(|(e, _)| e).filter(|&e| self.has::<B>(e)).collect()
    }

    pub fn count<T: 'static>(&self) -> usize {
        self.storage::<T>().map(|s| s.values.len()).unwrap_or(0)
    }

    pub fn find(&self, name: &str) -> Option<Entity> {
        let mut found: Vec<Entity> = self.query::<Name>().filter(|(_, n)| n.0 == name).map(|(e, _)| e).collect();
        found.sort();
        found.first().copied()
    }

    /// Makes `child` a child of `parent` (or of nothing), keeping both sides in step. Refuses loops.
    pub fn set_parent(&mut self, child: Entity, parent: Option<Entity>) -> Result<(), String> {
        if !self.is_alive(child) {
            return Err("that entity is gone".into());
        }
        if let Some(p) = parent {
            if !self.is_alive(p) {
                return Err("the parent is gone".into());
            }
            let mut up = Some(p);
            while let Some(a) = up {
                if a == child {
                    return Err("that would make a thing its own parent".into());
                }
                up = self.get::<Parent>(a).map(|p| p.0);
            }
        }
        if let Some(Parent(old)) = self.remove::<Parent>(child) {
            if let Some(ch) = self.get_mut::<Children>(old) {
                ch.0.retain(|&c| c != child);
            }
        }
        if let Some(p) = parent {
            self.insert(child, Parent(p));
            if !self.has::<Children>(p) {
                self.insert(p, Children::default());
            }
            if let Some(ch) = self.get_mut::<Children>(p) {
                ch.0.push(child);
            }
        }
        Ok(())
    }

    /// Works out every entity's place in the world from its transform and its parents'.
    pub fn update_transforms(&mut self) {
        let roots: Vec<Entity> = self.query::<Transform>().map(|(e, _)| e).filter(|&e| !self.has::<Parent>(e)).collect();
        let mut todo: Vec<(Entity, Mat4)> = roots.into_iter().map(|e| (e, Mat4::IDENTITY)).collect();
        while let Some((e, up)) = todo.pop() {
            let local = self.get::<Transform>(e).map(|t| t.matrix()).unwrap_or(Mat4::IDENTITY);
            let world = up * local;
            self.insert(e, GlobalTransform(world));
            if let Some(ch) = self.get::<Children>(e) {
                todo.extend(ch.0.iter().map(|&c| (c, world)));
            }
        }
    }

    pub fn insert_resource<T: 'static>(&mut self, v: T) {
        self.resources.insert(TypeId::of::<T>(), Box::new(v));
    }

    /// Takes a resource out of the world (put it back with `insert_resource`).
    pub fn remove_resource<T: 'static>(&mut self) -> Option<T> {
        self.resources.remove(&TypeId::of::<T>()).and_then(|r| r.downcast::<T>().ok()).map(|b| *b)
    }

    pub fn resource<T: 'static>(&self) -> Option<&T> {
        self.resources.get(&TypeId::of::<T>()).and_then(|r| r.downcast_ref())
    }

    pub fn resource_mut<T: 'static>(&mut self) -> Option<&mut T> {
        self.resources.get_mut(&TypeId::of::<T>()).and_then(|r| r.downcast_mut())
    }

    pub fn entities(&self) -> Vec<Entity> {
        (0..self.alive.len()).filter(|&i| self.alive[i]).map(|i| Entity { index: i as u32, generation: self.generations[i] }).collect()
    }
}

type System = Box<dyn FnMut(&mut World)>;

/// The systems that run each frame, in the order they were added.
#[derive(Default)]
pub struct Schedule {
    systems: Vec<(String, System)>,
    /// How long each system took last run (milliseconds), for the profiler.
    timings: Vec<(String, f32)>,
    /// Running it doesn't move the event queues on (a fixed-step schedule run several times a frame).
    pub keeps_events: bool,
}

impl Schedule {
    /// A schedule run several times a frame (fixed steps): it leaves the event queues for the frame's own.
    pub fn fixed_step() -> Schedule {
        Schedule { keeps_events: true, ..Schedule::default() }
    }

    pub fn add(&mut self, name: &str, f: impl FnMut(&mut World) + 'static) -> &mut Schedule {
        self.systems.push((name.to_string(), Box::new(f)));
        self
    }

    pub fn names(&self) -> Vec<&str> {
        self.systems.iter().map(|(n, _)| n.as_str()).collect()
    }

    /// One frame: moves time on, runs every system, then works out where everything is.
    pub fn run(&mut self, world: &mut World, delta: f32) {
        let t = world.resource::<Time>().copied().unwrap_or_default();
        if !self.keeps_events {
            world.next_frame();
        }
        world.insert_resource(Time { delta, elapsed: t.elapsed + delta as f64, frame: t.frame + 1 });
        self.timings.clear();
        for (name, s) in &mut self.systems {
            let t0 = std::time::Instant::now();
            s(world);
            self.timings.push((name.clone(), t0.elapsed().as_secs_f32() * 1000.0));
        }
        world.update_transforms();
    }

    /// How long each system took last run (milliseconds).
    pub fn timings(&self) -> &[(String, f32)] {
        &self.timings
    }
}
