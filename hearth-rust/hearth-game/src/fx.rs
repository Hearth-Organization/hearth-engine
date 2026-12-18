//! Effects made of modules (Niagara's idea of an emitter as a stack of modules, our own build): an `Fx` on an entity
//! holds emitters; each emitter is its spawn modules (a rate, bursts, some per metre moved), its birth modules (how
//! long they live, which way and how fast, where in a ball, size, colour, spin), its update modules in order
//! (gravity, drag, noise, a vortex, pulled to a point, size and colour over life, a floor they hit), its events (when
//! one dies, hits the floor or is born, another emitter of the same effect starts some there: sparks that leave smoke
//! where they land, fireworks that burst) and how it's drawn: sprites (sorted far to near), a ribbon through the
//! particles in birth order (trails, sword arcs, smoke trails), or meshes (debris, shells, leaves: real meshes that
//! cast shadows). Saved in levels; the editor's effect editor shows the stack.
//!
//! Cheap by design (the i3 laptop): each emitter keeps at most `max`, ribbons reuse one mesh, meshes are drawn as
//! instanced copies.

use std::collections::HashMap;

use glam::{Mat4, Quat, Vec3};
use hearth_render::{Material, MeshData, MeshId, Particle, ParticleBatch, Renderer, Vertex};
use hearth_world::{Entity, GlobalTransform, Time, World};
use serde::{Deserialize, Serialize};

/// How new particles come.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "module")]
pub enum Spawn {
    /// So many a second.
    Rate { per_second: f32 },
    /// So many at once, then again every `every` seconds (0: once).
    Burst { count: u32, every: f32 },
    /// So many for each metre the entity moves (a trail behind something fast).
    PerMetre { count: f32 },
}

/// What a particle is born with.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "module")]
pub enum Birth {
    Life { min: f32, max: f32 },
    /// Leaves along the entity's +Z, within `degrees` of it, at a speed between.
    Cone { degrees: f32, speed: [f32; 2] },
    /// Born anywhere in a ball this big round the emitter.
    Ball { radius: f32 },
    Size { min: f32, max: f32 },
    Color { color: [f32; 4] },
    Spin { most: f32 },
}

/// What happens to every particle each frame, in order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "module")]
pub enum Change {
    /// Pulled down (metres a second, each second; below 0 rises).
    Gravity { pull: f32 },
    /// The air slows them.
    Drag { per_second: f32 },
    /// Wandering (smoke curling, fireflies).
    Noise { strength: f32, scale: f32 },
    /// Swirling round the emitter's up axis.
    Vortex { strength: f32 },
    /// Pulled towards a point (from the emitter).
    Attract { point: Vec3, strength: f32 },
    /// Grows (or shrinks) to this times its birth size by the end of its life.
    SizeOverLife { to: f32 },
    /// Turns to this colour by the end of its life.
    ColorOverLife { to: [f32; 4] },
    /// A floor at this height (in the world): bounces off it, or ends there.
    Floor { height: f32, bounce: f32, die: bool },
}

/// When an event happens.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Trigger {
    Death,
    /// Hit a floor.
    Hit,
    Birth,
}

/// An event: when a particle of this emitter dies, hits or is born, `count` of another emitter start there.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Handler {
    pub on: Trigger,
    /// The other emitter (by name, in the same effect).
    pub emitter: String,
    pub count: u32,
    /// How much of the particle's speed they keep (0 to 1).
    pub inherit: f32,
}

/// How an emitter is drawn.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "draw")]
pub enum Look {
    Sprites { glow: bool },
    /// A strip through the particles in the order they were born, facing the camera, `width` wide (narrowing to the
    /// tail), fading at its tail.
    Ribbon { width: f32, glow: bool },
    /// A shape on each particle (cast shadows like any mesh).
    Meshes { shape: crate::BasicShape, scale: f32 },
}

/// One emitter: its modules.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FxEmitter {
    pub name: String,
    pub spawn: Vec<Spawn>,
    pub birth: Vec<Birth>,
    pub update: Vec<Change>,
    pub events: Vec<Handler>,
    pub look: Look,
    /// At most this many alive.
    pub max: usize,
}

impl Default for FxEmitter {
    fn default() -> FxEmitter {
        FxEmitter { name: "Emitter".into(), spawn: vec![Spawn::Rate { per_second: 20.0 }], birth: vec![Birth::Life { min: 1.0, max: 2.0 }, Birth::Cone { degrees: 25.0, speed: [1.0, 2.0] }], update: Vec::new(), events: Vec::new(), look: Look::Sprites { glow: false }, max: 500 }
    }
}

/// An effect: emitters made of modules. Saved in levels.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fx {
    pub on: bool,
    pub emitters: Vec<FxEmitter>,
}

impl Default for Fx {
    fn default() -> Fx {
        Fx { on: true, emitters: vec![FxEmitter::default()] }
    }
}

/// A particle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bit {
    pub pos: Vec3,
    pub vel: Vec3,
    pub age: f32,
    pub life: f32,
    pub size: f32,
    pub color: [f32; 4],
    pub rot: f32,
    pub spin: f32,
    /// Its birth order (ribbons join them in it).
    pub n: u64,
}

#[derive(Clone, Debug, Default)]
struct EmitterState {
    bits: Vec<Bit>,
    owed: f32,
    burst_in: Vec<f32>,
    /// Births asked for by events: where, at what speed.
    queued: Vec<(Vec3, Vec3)>,
    born: u64,
}

/// An effect's particles (made by the system; not saved).
#[derive(Clone, Debug, Default)]
pub struct FxState {
    emitters: Vec<EmitterState>,
    last: Option<Vec3>,
    seed: u64,
    started: bool,
}

impl FxState {
    /// The particles of emitter `k`.
    pub fn bits(&self, k: usize) -> &[Bit] {
        self.emitters.get(k).map(|e| e.bits.as_slice()).unwrap_or(&[])
    }

    fn rand(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        (self.seed >> 40) as f32 / (1u64 << 24) as f32
    }
}

fn smooth_noise(p: Vec3) -> Vec3 {
    // Cheap wandering: sums of sines at odd angles (smooth, never repeating soon).
    Vec3::new((p.y * 1.7 + p.z * 0.9).sin() + (p.z * 2.3 - p.x * 1.1).sin() * 0.5, (p.z * 1.3 + p.x * 1.9).sin() + (p.x * 2.9 - p.y * 0.7).sin() * 0.5, (p.x * 1.1 + p.y * 1.5).sin() + (p.y * 2.1 - p.z * 1.3).sin() * 0.5)
}

/// Births of one emitter: from where, with its birth modules.
fn birth(em: &FxEmitter, st: &mut FxState, at: Mat4, from: Option<(Vec3, Vec3)>, n: u64) -> Bit {
    let origin = at.transform_point3(Vec3::ZERO);
    let (_, turn, _) = at.to_scale_rotation_translation();
    let mut b = Bit { pos: from.map(|f| f.0).unwrap_or(origin), vel: from.map(|f| f.1).unwrap_or(Vec3::ZERO), age: 0.0, life: 1.0, size: 0.1, color: [1.0; 4], rot: 0.0, spin: 0.0, n };
    for m in &em.birth {
        match m {
            Birth::Life { min, max } => b.life = (min + (max - min) * st.rand()).max(0.01),
            Birth::Cone { degrees, speed } => {
                let cos_max = degrees.clamp(0.0, 180.0).to_radians().cos();
                let z = 1.0 - st.rand() * (1.0 - cos_max);
                let a = st.rand() * std::f32::consts::TAU;
                let r = (1.0 - z * z).max(0.0).sqrt();
                let dir = turn * Vec3::new(r * a.cos(), r * a.sin(), z);
                b.vel += dir * (speed[0] + (speed[1] - speed[0]) * st.rand());
            }
            Birth::Ball { radius } => {
                let p = Vec3::new(st.rand() * 2.0 - 1.0, st.rand() * 2.0 - 1.0, st.rand() * 2.0 - 1.0);
                b.pos += p * *radius;
            }
            Birth::Size { min, max } => b.size = min + (max - min) * st.rand(),
            Birth::Color { color } => b.color = *color,
            Birth::Spin { most } => {
                b.rot = st.rand() * std::f32::consts::TAU;
                b.spin = (st.rand() * 2.0 - 1.0) * most;
            }
        }
    }
    b
}

/// Moves one effect on by `dt` (its entity at `at`): births, modules, events. Returns how many events fired.
pub fn step(fx: &Fx, st: &mut FxState, at: Mat4, dt: f32) -> usize {
    if st.emitters.len() != fx.emitters.len() {
        st.emitters = fx.emitters.iter().map(|em| EmitterState { burst_in: em.spawn.iter().map(|_| 0.0).collect(), ..EmitterState::default() }).collect();
        st.started = false;
    }
    let origin = at.transform_point3(Vec3::ZERO);
    let moved = st.last.map(|l| l.distance(origin)).unwrap_or(0.0);
    st.last = Some(origin);
    let first = !st.started;
    st.started = true;
    let mut fired = 0;
    // Events heard this step: (emitter index, place, speed, count).
    let mut sends: Vec<(usize, Vec3, Vec3, u32)> = Vec::new();
    let names: HashMap<&str, usize> = fx.emitters.iter().enumerate().map(|(k, e)| (e.name.as_str(), k)).collect();
    for (k, em) in fx.emitters.iter().enumerate() {
        // Births: the modules', then the ones events asked for.
        let mut want = 0u32;
        if fx.on {
            for (j, s) in em.spawn.iter().enumerate() {
                match s {
                    Spawn::Rate { per_second } => {
                        let e = &mut st.emitters[k];
                        e.owed += per_second.max(0.0) * dt;
                        let whole = e.owed.floor();
                        e.owed -= whole;
                        want += whole as u32;
                    }
                    Spawn::Burst { count, every } => {
                        let e = &mut st.emitters[k];
                        if first {
                            want += count;
                            e.burst_in[j] = *every;
                        } else if *every > 0.0 {
                            e.burst_in[j] -= dt;
                            if e.burst_in[j] <= 0.0 {
                                want += count;
                                e.burst_in[j] += every;
                            }
                        }
                    }
                    Spawn::PerMetre { count } => {
                        let e = &mut st.emitters[k];
                        e.owed += count.max(0.0) * moved;
                        let whole = e.owed.floor();
                        e.owed -= whole;
                        want += whole as u32;
                    }
                }
            }
        }
        let queued = std::mem::take(&mut st.emitters[k].queued);
        let room = em.max.saturating_sub(st.emitters[k].bits.len());
        let mut made = Vec::new();
        for _ in 0..(want as usize).min(room) {
            let n = st.emitters[k].born;
            st.emitters[k].born += 1;
            made.push(birth(em, st, at, None, n));
        }
        for q in queued.into_iter().take(room.saturating_sub(made.len())) {
            let n = st.emitters[k].born;
            st.emitters[k].born += 1;
            made.push(birth(em, st, at, Some(q), n));
        }
        for h in em.events.iter().filter(|h| h.on == Trigger::Birth) {
            if let Some(&to) = names.get(h.emitter.as_str()) {
                for b in &made {
                    sends.push((to, b.pos, b.vel * h.inherit, h.count));
                }
            }
        }
        st.emitters[k].bits.extend(made);
        // The update modules, in order.
        let mut hit: Vec<(Vec3, Vec3)> = Vec::new();
        for b in &mut st.emitters[k].bits {
            let t0 = (b.age / b.life).clamp(0.0, 1.0);
            b.age += dt;
            let t1 = (b.age / b.life).clamp(0.0, 1.0);
            for m in &em.update {
                match m {
                    Change::Gravity { pull } => b.vel.z -= pull * dt,
                    Change::Drag { per_second } => b.vel *= (1.0 - per_second * dt).max(0.0),
                    Change::Noise { strength, scale } => b.vel += smooth_noise(b.pos * scale.max(0.01) + Vec3::splat(b.n as f32 * 0.37)) * strength * dt,
                    Change::Vortex { strength } => {
                        let d = b.pos - origin;
                        b.vel += Vec3::new(-d.y, d.x, 0.0).normalize_or_zero() * strength * dt;
                    }
                    Change::Attract { point, strength } => {
                        let to = at.transform_point3(*point) - b.pos;
                        b.vel += to.normalize_or_zero() * strength * dt;
                    }
                    // Over life: the change for this step's part of its life.
                    Change::SizeOverLife { to } => {
                        let f = |t: f32| 1.0 + (to - 1.0) * t;
                        b.size *= f(t1) / f(t0).max(1e-4);
                    }
                    Change::ColorOverLife { to } => {
                        let share = if t0 >= 1.0 { 1.0 } else { ((t1 - t0) / (1.0 - t0)).clamp(0.0, 1.0) };
                        for (c, t) in b.color.iter_mut().zip(to.iter()) {
                            *c += (t - *c) * share;
                        }
                    }
                    Change::Floor { .. } => {}
                }
            }
            b.pos += b.vel * dt;
            b.rot += b.spin * dt;
            for m in &em.update {
                if let Change::Floor { height, bounce, die } = m {
                    if b.pos.z < *height && b.vel.z < 0.0 {
                        hit.push((Vec3::new(b.pos.x, b.pos.y, *height), b.vel));
                        b.pos.z = *height;
                        if *die {
                            b.age = b.life;
                        } else {
                            b.vel.z = -b.vel.z * bounce.clamp(0.0, 1.0);
                            b.vel.x *= 0.8;
                            b.vel.y *= 0.8;
                        }
                    }
                }
            }
        }
        let dead: Vec<(Vec3, Vec3)> = st.emitters[k].bits.iter().filter(|b| b.age >= b.life).map(|b| (b.pos, b.vel)).collect();
        st.emitters[k].bits.retain(|b| b.age < b.life);
        for h in &em.events {
            let Some(&to) = names.get(h.emitter.as_str()) else { continue };
            let list = match h.on {
                Trigger::Death => &dead,
                Trigger::Hit => &hit,
                Trigger::Birth => continue,
            };
            for (p, v) in list {
                sends.push((to, *p, *v * h.inherit.clamp(0.0, 1.0), h.count));
            }
        }
    }
    for (to, p, v, count) in sends {
        fired += 1;
        if let Some(e) = st.emitters.get_mut(to) {
            for _ in 0..count.min(64) {
                e.queued.push((p, v));
            }
        }
    }
    fired
}

/// The `effects` system (Game::new adds it after particles).
pub fn system(w: &mut World) {
    let dt = w.resource::<Time>().map(|t| t.delta).unwrap_or(0.0);
    let list: Vec<(Entity, Fx, Mat4)> = w.query::<Fx>().map(|(e, fx)| (e, fx.clone(), w.get::<GlobalTransform>(e).map(|g| g.0).unwrap_or(Mat4::IDENTITY))).collect();
    for (e, fx, at) in list {
        if !w.has::<FxState>(e) {
            w.insert(e, FxState { seed: 0x2545_F491_4F6C_DD1D ^ ((e.index as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15)), ..FxState::default() });
        }
        if let Some(st) = w.get_mut::<FxState>(e) {
            step(&fx, st, at, dt);
        }
    }
}

/// The sprites of every effect, for the renderer (`extract` adds them to the scene's particles).
pub fn batches(w: &World) -> Vec<ParticleBatch> {
    let mut out = Vec::new();
    for (e, fx) in w.query::<Fx>() {
        let Some(st) = w.get::<FxState>(e) else { continue };
        for (k, em) in fx.emitters.iter().enumerate() {
            if let Look::Sprites { glow } = em.look {
                let particles = st.bits(k).iter().map(|b| Particle { position: b.pos, size: b.size, color: b.color, rotation: b.rot }).collect();
                out.push(ParticleBatch { particles, texture: None, glow });
            }
        }
    }
    out
}

/// A ribbon's mesh through particles in birth order (`corners` long: the unused ones folded onto the last), facing
/// `eye`.
pub fn ribbon(bits: &[Bit], width: f32, eye: Vec3, corners: usize) -> Vec<Vertex> {
    let mut order: Vec<&Bit> = bits.iter().collect();
    order.sort_by_key(|b| b.n);
    let mut v = Vec::with_capacity(corners);
    let n = order.len();
    for (i, b) in order.iter().enumerate() {
        let next = order.get(i + 1).map(|x| x.pos).unwrap_or(b.pos);
        let prev = if i > 0 { order[i - 1].pos } else { b.pos };
        let along = (next - prev).normalize_or(Vec3::Z);
        let side = along.cross(eye - b.pos).normalize_or(Vec3::X);
        // Narrowing towards the tail (the oldest).
        let w = width * 0.5 * ((i + 1) as f32 / n.max(1) as f32);
        let normal = (eye - b.pos).normalize_or(Vec3::Z);
        let u = i as f32 / n.max(2).saturating_sub(1) as f32;
        v.push(Vertex { pos: (b.pos - side * w).into(), normal: normal.into(), uv: [u, 0.0] });
        v.push(Vertex { pos: (b.pos + side * w).into(), normal: normal.into(), uv: [u, 1.0] });
        if v.len() >= corners {
            break;
        }
    }
    let last = v.last().copied().unwrap_or(Vertex { pos: [0.0; 3], normal: [0.0, 0.0, 1.0], uv: [0.0; 2] });
    v.resize(corners, last);
    v
}

/// The meshes and copies effects draw with (a world resource kept by `build`).
#[derive(Default)]
pub struct FxDrawn {
    ribbons: HashMap<(Entity, usize), (Entity, MeshId)>,
    sets: HashMap<(Entity, usize), hearth_render::InstancesId>,
}

/// The copies effects draw this frame (`extract` adds them to the scene).
#[derive(Clone, Debug, Default)]
pub struct FxInstanced(pub Vec<hearth_render::Instanced>);

/// Under a ribbon's drawn entity: which effect and emitter it draws.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RibbonOf(pub Entity, pub usize);

/// Makes and updates ribbons' meshes and meshes' copies (part of `resolve`, which has the renderer).
pub fn build(w: &mut World, renderer: &mut Renderer) -> Vec<String> {
    let mut notes = Vec::new();
    let mut drawn = w.remove_resource::<FxDrawn>().unwrap_or_default();
    let eye = crate::cameras::final_camera(w).map(|c| c.eye).unwrap_or(Vec3::ZERO);
    let mut instanced = Vec::new();
    let mut seen_ribbons = Vec::new();
    let mut seen_sets = Vec::new();
    let effects: Vec<(Entity, Fx)> = w.query::<Fx>().map(|(e, f)| (e, f.clone())).collect();
    for (e, fx) in effects {
        let Some(st) = w.get::<FxState>(e).cloned() else { continue };
        for (k, em) in fx.emitters.iter().enumerate() {
            match &em.look {
                Look::Ribbon { width, glow } => {
                    let corners = (em.max.clamp(2, 4096)) * 2;
                    let verts = ribbon(st.bits(k), *width, eye, corners);
                    seen_ribbons.push((e, k));
                    let material = Material { color: [1.0, 1.0, 1.0, 1.0], emissive: if *glow { [2.0, 1.6, 1.0] } else { [0.0; 3] }, roughness: 0.6, double_sided: true, ..Material::default() };
                    match drawn.ribbons.get(&(e, k)).copied() {
                        Some((holder, mesh)) if w.is_alive(holder) => {
                            if let Err(err) = renderer.update_mesh(mesh, &verts) {
                                notes.push(format!("an effect's ribbon couldn't be drawn: {err}"));
                            }
                        }
                        _ => {
                            let mut m = MeshData::default();
                            m.vertices = verts;
                            for q in 0..(corners / 2).saturating_sub(1) as u32 {
                                let (a, b, c, d) = (q * 2, q * 2 + 1, q * 2 + 2, q * 2 + 3);
                                m.indices.extend([a, b, c, b, d, c]);
                            }
                            match renderer.add_mesh(&m) {
                                Ok(mesh) => {
                                    let holder = w.spawn_named("Effect ribbon", hearth_world::Transform::default());
                                    w.insert(holder, crate::FromModel);
                                    w.insert(holder, RibbonOf(e, k));
                                    w.insert(holder, crate::Model { mesh, material });
                                    drawn.ribbons.insert((e, k), (holder, mesh));
                                }
                                Err(err) => notes.push(format!("an effect's ribbon couldn't be made: {err}")),
                            }
                        }
                    }
                }
                Look::Meshes { shape, scale } => {
                    // The same meshes basic shapes use.
                    let got = match w.resource_mut::<crate::ModelCache>() {
                        Some(c) => c.basic(renderer, *shape),
                        None => Err("there's no model cache".to_string()),
                    };
                    let mesh = match got {
                        Ok(m) => m,
                        Err(err) => {
                            notes.push(format!("an effect's mesh couldn't be made: {err}"));
                            continue;
                        }
                    };
                    let places: Vec<Mat4> = st.bits(k).iter().map(|b| Mat4::from_scale_rotation_translation(Vec3::splat(b.size * scale), Quat::from_rotation_z(b.rot) * Quat::from_rotation_x(b.rot * 0.7), b.pos)).collect();
                    seen_sets.push((e, k));
                    let set = match drawn.sets.get(&(e, k)) {
                        Some(s) => renderer.update_instances(*s, &places).map(|_| *s),
                        None => renderer.add_instances(&places),
                    };
                    match set {
                        Ok(set) => {
                            drawn.sets.insert((e, k), set);
                            if !places.is_empty() {
                                let c = st.bits(k).first().map(|b| b.color).unwrap_or([0.6, 0.6, 0.6, 1.0]);
                                instanced.push(hearth_render::Instanced { mesh, material: Material { color: c, roughness: 0.7, ..Material::default() }, set, max_distance: 0.0, min_distance: 0.0, crowd: None });
                            }
                        }
                        Err(err) => notes.push(format!("an effect's meshes couldn't be placed: {err}")),
                    }
                }
                Look::Sprites { .. } => {}
            }
        }
    }
    // What's gone: its ribbon and copies go too.
    let gone: Vec<(Entity, usize)> = drawn.ribbons.keys().copied().filter(|k| !seen_ribbons.contains(k)).collect();
    for k in gone {
        if let Some((holder, mesh)) = drawn.ribbons.remove(&k) {
            w.despawn(holder);
            renderer.remove_mesh(mesh);
        }
    }
    let gone: Vec<(Entity, usize)> = drawn.sets.keys().copied().filter(|k| !seen_sets.contains(k)).collect();
    for k in gone {
        if let Some(set) = drawn.sets.remove(&k) {
            renderer.remove_instances(set);
        }
    }
    w.insert_resource(FxInstanced(instanced));
    w.insert_resource(drawn);
    notes
}

/// Ready-made effects: a sword's arc (a ribbon), sparks that leave smoke where they land (an event), a firework
/// (bursts on death), shell casings (meshes).
pub fn examples() -> Vec<(&'static str, Fx)> {
    let sparks = FxEmitter {
        name: "Sparks".into(),
        spawn: vec![Spawn::Rate { per_second: 60.0 }],
        birth: vec![Birth::Life { min: 0.6, max: 1.2 }, Birth::Cone { degrees: 35.0, speed: [3.0, 6.0] }, Birth::Size { min: 0.03, max: 0.05 }, Birth::Color { color: [6.0, 3.0, 0.8, 1.0] }],
        update: vec![Change::Gravity { pull: 9.8 }, Change::Drag { per_second: 0.2 }, Change::ColorOverLife { to: [2.0, 0.4, 0.05, 0.0] }, Change::Floor { height: 0.0, bounce: 0.3, die: true }],
        events: vec![Handler { on: Trigger::Hit, emitter: "Smoke".into(), count: 2, inherit: 0.1 }],
        look: Look::Sprites { glow: true },
        max: 400,
    };
    let smoke = FxEmitter {
        name: "Smoke".into(),
        spawn: vec![],
        birth: vec![Birth::Life { min: 1.0, max: 2.0 }, Birth::Size { min: 0.08, max: 0.15 }, Birth::Color { color: [0.3, 0.3, 0.3, 0.5] }, Birth::Spin { most: 1.0 }],
        update: vec![Change::Gravity { pull: -0.4 }, Change::Noise { strength: 0.6, scale: 2.0 }, Change::SizeOverLife { to: 4.0 }, Change::ColorOverLife { to: [0.4, 0.4, 0.4, 0.0] }],
        look: Look::Sprites { glow: false },
        max: 600,
        ..FxEmitter::default()
    };
    let arc = FxEmitter {
        name: "Arc".into(),
        spawn: vec![Spawn::Rate { per_second: 90.0 }],
        birth: vec![Birth::Life { min: 0.25, max: 0.25 }, Birth::Size { min: 0.1, max: 0.1 }],
        update: vec![],
        look: Look::Ribbon { width: 0.18, glow: true },
        max: 32,
        ..FxEmitter::default()
    };
    let rocket = FxEmitter {
        name: "Rocket".into(),
        spawn: vec![Spawn::Burst { count: 1, every: 1.5 }],
        birth: vec![Birth::Life { min: 1.0, max: 1.0 }, Birth::Cone { degrees: 5.0, speed: [9.0, 10.0] }, Birth::Size { min: 0.08, max: 0.08 }, Birth::Color { color: [4.0, 3.0, 2.0, 1.0] }],
        update: vec![Change::Gravity { pull: 4.0 }],
        events: vec![Handler { on: Trigger::Death, emitter: "Stars".into(), count: 48, inherit: 0.3 }],
        look: Look::Sprites { glow: true },
        max: 8,
    };
    let stars = FxEmitter {
        name: "Stars".into(),
        spawn: vec![],
        birth: vec![Birth::Life { min: 0.8, max: 1.4 }, Birth::Cone { degrees: 180.0, speed: [3.0, 5.0] }, Birth::Size { min: 0.05, max: 0.07 }, Birth::Color { color: [3.0, 1.0, 4.0, 1.0] }],
        update: vec![Change::Gravity { pull: 2.0 }, Change::Drag { per_second: 1.0 }, Change::ColorOverLife { to: [1.0, 0.2, 2.0, 0.0] }],
        look: Look::Sprites { glow: true },
        max: 600,
        ..FxEmitter::default()
    };
    let casings = FxEmitter {
        name: "Casings".into(),
        spawn: vec![Spawn::Rate { per_second: 8.0 }],
        birth: vec![Birth::Life { min: 3.0, max: 3.0 }, Birth::Cone { degrees: 20.0, speed: [2.0, 3.0] }, Birth::Size { min: 0.03, max: 0.03 }, Birth::Color { color: [0.8, 0.6, 0.2, 1.0] }, Birth::Spin { most: 12.0 }],
        update: vec![Change::Gravity { pull: 9.8 }, Change::Floor { height: 0.0, bounce: 0.35, die: false }],
        look: Look::Meshes { shape: crate::BasicShape::Cylinder, scale: 1.0 },
        max: 64,
        ..FxEmitter::default()
    };
    vec![
        ("Sword arc", Fx { on: true, emitters: vec![arc] }),
        ("Sparks and smoke", Fx { on: true, emitters: vec![sparks, smoke] }),
        ("Firework", Fx { on: true, emitters: vec![rocket, stars] }),
        ("Shell casings", Fx { on: true, emitters: vec![casings] }),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(fx: &Fx, st: &mut FxState, at: Mat4, secs: f32) -> usize {
        let mut fired = 0;
        for _ in 0..(secs * 60.0) as usize {
            fired += step(fx, st, at, 1.0 / 60.0);
        }
        fired
    }

    fn state() -> FxState {
        FxState { seed: 0x1234_5678_9ABC_DEF1, ..FxState::default() }
    }

    #[test]
    fn sparks_that_land_leave_smoke() {
        let (_, fx) = examples().remove(1);
        let mut st = state();
        let fired = run(&fx, &mut st, Mat4::from_translation(Vec3::new(0.0, 0.0, 1.0)), 1.5);
        assert!(fired > 10, "sparks hit the floor: {fired}");
        assert!(!st.bits(1).is_empty(), "smoke where they landed");
        assert!(st.bits(0).iter().all(|b| b.pos.z >= -1e-4), "nothing under the floor");
        assert!(st.bits(1).iter().all(|b| b.pos.z < 1.5), "the smoke starts low, where the sparks land");
        // Turned off: no more come, and what's there dies out.
        let mut off = fx.clone();
        off.on = false;
        run(&off, &mut st, Mat4::IDENTITY, 4.0);
        assert!(st.bits(0).is_empty() && st.bits(1).is_empty());
    }

    #[test]
    fn a_firework_bursts_when_its_rocket_dies_and_bursts_repeat() {
        let (_, fx) = examples().remove(2);
        let mut st = state();
        run(&fx, &mut st, Mat4::IDENTITY, 0.9);
        assert_eq!(st.bits(0).len(), 1, "one rocket, rising");
        assert!(st.bits(1).is_empty());
        run(&fx, &mut st, Mat4::IDENTITY, 0.2);
        assert!(st.bits(1).len() >= 40, "it burst: {}", st.bits(1).len());
        let high = st.bits(1).iter().map(|b| b.pos.z).fold(f32::MIN, f32::max);
        assert!(high > 3.0, "up where the rocket was: {high}");
        run(&fx, &mut st, Mat4::IDENTITY, 0.5);
        assert_eq!(st.bits(0).len(), 1, "the next rocket, 1.5 s after the first");
    }

    #[test]
    fn a_ribbon_follows_birth_order_and_keeps_its_size() {
        let (_, fx) = examples().remove(0);
        let mut st = state();
        // Swung round: the emitter moves along an arc.
        for k in 0..30 {
            let a = k as f32 * 0.05;
            step(&fx, &mut st, Mat4::from_translation(Vec3::new(a.cos(), a.sin(), 1.0)), 1.0 / 60.0);
        }
        let bits = st.bits(0);
        assert!(bits.len() > 5 && bits.len() <= 32);
        let v = ribbon(bits, 0.2, Vec3::new(0.0, 0.0, 10.0), 64);
        assert_eq!(v.len(), 64, "always the same size (one mesh, updated)");
        let head = Vec3::from(v[(bits.len() - 1) * 2].pos);
        let tail = Vec3::from(v[0].pos);
        assert!(head.distance(tail) > 0.3, "it stretches along the swing");
        let tail_w = Vec3::from(v[0].pos).distance(Vec3::from(v[1].pos));
        let head_w = Vec3::from(v[(bits.len() - 1) * 2].pos).distance(Vec3::from(v[(bits.len() - 1) * 2 + 1].pos));
        assert!(head_w > tail_w, "narrowing to the tail");
    }

    #[test]
    fn modules_shape_the_particles() {
        let em = FxEmitter {
            name: "Test".into(),
            spawn: vec![Spawn::Burst { count: 50, every: 0.0 }],
            birth: vec![Birth::Life { min: 2.0, max: 2.0 }, Birth::Size { min: 0.1, max: 0.1 }, Birth::Color { color: [1.0, 1.0, 1.0, 1.0] }],
            update: vec![Change::SizeOverLife { to: 3.0 }, Change::ColorOverLife { to: [1.0, 0.0, 0.0, 0.0] }, Change::Vortex { strength: 2.0 }],
            ..FxEmitter::default()
        };
        let fx = Fx { on: true, emitters: vec![em] };
        let mut st = state();
        run(&fx, &mut st, Mat4::IDENTITY, 1.0);
        let b = st.bits(0)[0];
        assert!((b.size - 0.2).abs() < 0.01, "half way: twice its size: {}", b.size);
        assert!((b.color[1] - 0.5).abs() < 0.05 && (b.color[3] - 0.5).abs() < 0.05, "half way to red and clear: {:?}", b.color);
        assert_eq!(st.bits(0).len(), 50, "one burst only");
        let json = serde_json::to_string(&examples()).unwrap();
        assert!(json.contains("\"module\":\"rate\"") && json.contains("\"draw\":\"ribbon\""));
        let back: Vec<(String, Fx)> = serde_json::from_str(&json).unwrap();
        assert_eq!(back.len(), 4);
    }
}
