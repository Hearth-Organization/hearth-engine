//! Particle emitters on entities: sparks, dust in the air, smoke, blood, fire. Simulated here each frame; drawn by
//! hearth-render. Saved in levels.
//!
//! A picture on each particle comes from a file (`picture`, loaded by the window's `resolve`); they can bump into
//! things and bounce or end there (`collide`), and smoke and dust can be lit by the lamps and sun around them
//! (`lit`) instead of being their own colour everywhere.

use glam::{Mat4, Vec3};
use hearth_render::{Particle, ParticleBatch, TextureId};
use hearth_world::{Entity, GlobalTransform, Time, World};
use serde::{Deserialize, Serialize};

/// Puts out particles along the entity's +Z, in a cone.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ParticleEmitter {
    pub on: bool,
    /// A second.
    pub rate: f32,
    /// All at once when it starts (an explosion, a splash).
    pub burst: u32,
    /// Seconds each lives (a random amount between).
    pub lifetime: [f32; 2],
    /// Metres a second leaving (between).
    pub speed: [f32; 2],
    /// How far from straight out they can go (degrees; 180 = every way).
    pub spread: f32,
    /// Pulls them down (metres a second, each second; dust floats with ~0, sparks fall with ~9.8).
    pub gravity: f32,
    /// Air slowing them (0 = none).
    pub drag: f32,
    /// Size across at birth and at death (metres).
    pub size: [f32; 2],
    /// Colour at birth and at death (linear; above 1 glows; alpha fades them).
    pub color_start: [f32; 4],
    pub color_end: [f32; 4],
    /// Added light (sparks, fire) instead of covering (smoke, dust).
    pub glow: bool,
    /// At most this many alive at once.
    pub max: usize,
    /// A picture for each particle (a smoke puff, a spark, a raindrop), relative to the project folder; empty
    /// draws soft round dots.
    pub picture: String,
    /// They bump into things (anything with a physics shape) instead of going through.
    pub collide: bool,
    /// How much of their speed into a surface they keep, bouncing back (0 = they stop and slide, 1 = all).
    pub bounce: f32,
    /// They end where they hit (raindrops, bullets' sparks).
    pub die_on_hit: bool,
    /// Lit by the lamps, the sun and the ambient light around them (smoke, dust), instead of their own colour
    /// everywhere. Glowing ones are their own light, so this is for covering ones.
    pub lit: bool,
    /// How the size goes from `size[0]` to `size[1]` over a particle's life: points of (life 0 to 1, how far along
    /// 0 to 1), in order of life. Empty: evenly. (The particle editor's curve.)
    pub size_over_life: Vec<[f32; 2]>,
    /// The same for the colour, `color_start` to `color_end` (fade in and out, flash).
    pub color_over_life: Vec<[f32; 2]>,
    /// Simulated on the graphics card: tens of thousands (spray, mist, steam, smoke), bumping into whatever is on
    /// screen when `collide` is on, carried by the place's wind. Curves aren't used (start to end, evenly).
    pub gpu: bool,
    /// On the graphics card: born anywhere this many metres around the entity (0 = a point).
    pub radius: f32,
    /// On the graphics card: how much the wind carries them (0 none, 1 all of it).
    pub wind: f32,
    /// On the graphics card: fade over this many metres where they meet a surface.
    pub soft: f32,
    /// On the graphics card: a flat ground and a water surface (heights, metres) they stop on, off screen too;
    /// spray ends in the water.
    pub floor: Option<f32>,
    pub water: Option<f32>,
    /// On the graphics card: drawn far to near (see-through smoke and steam blend right; sorted on the card).
    pub sorted: bool,
    /// On the graphics card: darker in the sun's shadow.
    pub shadowed: bool,
}

/// A curve's value at `t` (0 to 1): straight between its points, flat past the ends; `t` itself when it has none.
pub fn curve_at(points: &[[f32; 2]], t: f32) -> f32 {
    let Some(first) = points.first() else { return t };
    if t <= first[0] {
        return first[1];
    }
    for w in points.windows(2) {
        let ([a, va], [b, vb]) = (w[0], w[1]);
        if t <= b {
            return if b > a { va + (vb - va) * (t - a) / (b - a) } else { vb };
        }
    }
    points.last().map(|p| p[1]).unwrap_or(t)
}

impl Default for ParticleEmitter {
    fn default() -> ParticleEmitter {
        ParticleEmitter {
            on: true,
            rate: 30.0,
            burst: 0,
            lifetime: [0.8, 1.6],
            speed: [0.5, 1.5],
            spread: 25.0,
            gravity: 0.0,
            drag: 0.5,
            size: [0.08, 0.2],
            color_start: [1.0, 1.0, 1.0, 0.8],
            color_end: [1.0, 1.0, 1.0, 0.0],
            glow: false,
            max: 2000,
            picture: String::new(),
            collide: false,
            bounce: 0.3,
            die_on_hit: false,
            lit: false,
            size_over_life: Vec::new(),
            color_over_life: Vec::new(),
            gpu: false,
            radius: 0.0,
            wind: 1.0,
            soft: 0.3,
            floor: None,
            water: None,
            sorted: false,
            shadowed: false,
        }
    }
}

impl ParticleEmitter {
    /// Sparks: bright, fast, falling.
    pub fn sparks() -> ParticleEmitter {
        ParticleEmitter { rate: 120.0, lifetime: [0.4, 0.9], speed: [2.0, 5.0], spread: 40.0, gravity: 9.8, drag: 0.3, size: [0.04, 0.02], color_start: [6.0, 3.0, 0.8, 1.0], color_end: [2.0, 0.4, 0.05, 0.0], glow: true, ..ParticleEmitter::default() }
    }

    /// Dust hanging in the air (the Backrooms' haze in a beam of light).
    pub fn dust() -> ParticleEmitter {
        ParticleEmitter { rate: 15.0, lifetime: [5.0, 9.0], speed: [0.02, 0.1], spread: 180.0, gravity: 0.0, drag: 0.0, size: [0.015, 0.015], color_start: [0.9, 0.85, 0.7, 0.5], color_end: [0.9, 0.85, 0.7, 0.0], lit: true, ..ParticleEmitter::default() }
    }

    /// Smoke: slow, rising, growing, fading.
    pub fn smoke() -> ParticleEmitter {
        ParticleEmitter { rate: 12.0, lifetime: [2.5, 4.0], speed: [0.4, 0.8], spread: 15.0, gravity: -0.3, drag: 0.6, size: [0.3, 1.6], color_start: [0.25, 0.25, 0.25, 0.5], color_end: [0.4, 0.4, 0.4, 0.0], lit: true, ..ParticleEmitter::default() }
    }

    /// Rain: falling fast, ending where it lands.
    pub fn rain() -> ParticleEmitter {
        ParticleEmitter { rate: 400.0, lifetime: [1.5, 1.5], speed: [0.0, 0.5], spread: 180.0, gravity: 30.0, drag: 0.0, size: [0.02, 0.02], color_start: [0.7, 0.75, 0.8, 0.5], color_end: [0.7, 0.75, 0.8, 0.5], collide: true, die_on_hit: true, lit: true, max: 6000, ..ParticleEmitter::default() }
    }
}

#[derive(Clone, Copy, Debug)]
struct Live {
    pos: Vec3,
    /// Where it was last frame (for bumping into things on the way).
    was: Vec3,
    vel: Vec3,
    age: f32,
    life: f32,
    rot: f32,
    spin: f32,
}

/// What's alive (made by the system; not saved).
#[derive(Clone, Debug, Default)]
pub struct ParticleState {
    live: Vec<Live>,
    owed: f32,
    seed: u64,
    burst_done: bool,
    /// A GPU emitter's burst goes in this frame (it was just turned on).
    burst_now: bool,
    /// Where the emitter is this frame (set before the emitters are worked on every core at once).
    at: Mat4,
}

impl ParticleState {
    pub fn count(&self) -> usize {
        self.live.len()
    }

    /// Where they are, for tests and effects.
    pub fn positions(&self) -> impl Iterator<Item = Vec3> + '_ {
        self.live.iter().map(|p| p.pos)
    }

    fn next(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        (self.seed >> 11) as f32 / (1u64 << 53) as f32
    }
}

fn between(r: f32, [a, b]: [f32; 2]) -> f32 {
    a + (b - a) * r
}

/// The system (Game::new adds it to `update`).
pub fn system(w: &mut World) {
    gpu_bursts(w);
    let dt = w.resource::<Time>().map(|t| t.delta).unwrap_or(0.0);
    // Where each emitter is (one thread), then every emitter moved and fed on every core at once.
    let emitters: Vec<Entity> = w.query::<ParticleEmitter>().filter(|(_, p)| !p.gpu).map(|(e, _)| e).collect();
    for e in emitters {
        let m = w.get::<GlobalTransform>(e).map(|g| g.0).unwrap_or(Mat4::IDENTITY);
        if !w.has::<ParticleState>(e) {
            w.insert(e, ParticleState { seed: 0x9E37_79B9_7F4A_7C15 ^ ((e.index as u64 + 1) * 0x2545_F491_4F6C_DD1D), ..ParticleState::default() });
        }
        if let Some(st) = w.get_mut::<ParticleState>(e) {
            st.at = m;
        }
    }
    w.par_join::<ParticleState, ParticleEmitter>(|_, st, em| {
        if !em.gpu {
            step(st, em, dt);
        }
    });
}

/// One emitter's particles for a frame: moved, aged, and new ones from where it is.
fn step(st: &mut ParticleState, em: &ParticleEmitter, dt: f32) {
    let m = st.at;
    {
        // Move and age what's alive.
        let fall = Vec3::new(0.0, 0.0, -em.gravity);
        for p in &mut st.live {
            p.was = p.pos;
            p.vel += fall * dt;
            p.vel *= (1.0 - em.drag * dt).max(0.0);
            p.pos += p.vel * dt;
            p.age += dt;
            p.rot += p.spin * dt;
        }
        st.live.retain(|p| p.age < p.life);
        // New ones.
        let mut new = 0usize;
        if em.on {
            if !st.burst_done {
                new += em.burst as usize;
                st.burst_done = true;
            }
            st.owed += em.rate.max(0.0) * dt;
            new += st.owed.floor() as usize;
            st.owed -= st.owed.floor();
        } else {
            st.burst_done = false;
        }
        let origin = m.transform_point3(Vec3::ZERO);
        let (_, turn, _) = m.to_scale_rotation_translation();
        for _ in 0..new.min(em.max.saturating_sub(st.live.len())) {
            // A direction in the cone around +Z.
            let cos_max = em.spread.clamp(0.0, 180.0).to_radians().cos();
            let z = 1.0 - st.next() * (1.0 - cos_max);
            let a = st.next() * std::f32::consts::TAU;
            let r = (1.0 - z * z).max(0.0).sqrt();
            let dir = turn * Vec3::new(r * a.cos(), r * a.sin(), z);
            let (r1, r2, r3, r4) = (st.next(), st.next(), st.next(), st.next());
            st.live.push(Live { pos: origin, was: origin, vel: dir * between(r1, em.speed), age: 0.0, life: between(r2, em.lifetime).max(0.01), rot: r3 * std::f32::consts::TAU, spin: (r4 - 0.5) * 2.0 });
        }
    }
}

/// Particles bump into things on their way this frame (Game::tick calls this after the frame's systems, with the
/// physics just stepped): they stop at the surface and bounce off it, or end there.
pub fn bump(w: &mut World, physics: &hearth_physics::Physics) {
    let emitters: Vec<(Entity, f32, bool)> = w.query::<ParticleEmitter>().filter(|(_, em)| em.collide && !em.gpu).map(|(e, em)| (e, em.bounce.clamp(0.0, 1.0), em.die_on_hit)).collect();
    for (e, bounce, die) in emitters {
        let Some(st) = w.get_mut::<ParticleState>(e) else { continue };
        for p in &mut st.live {
            let way = p.pos - p.was;
            let far = way.length();
            if far <= 1e-6 {
                continue;
            }
            let Some(hit) = physics.ray_hit(p.was, way, far, &[], hearth_physics::layers::ALL) else { continue };
            if die {
                p.age = p.life;
                continue;
            }
            let n = hit.normal.normalize_or_zero();
            p.pos = hit.point + n * 0.005;
            let into = p.vel.dot(n);
            if into < 0.0 {
                p.vel -= n * into * (1.0 + bounce);
            }
        }
        st.live.retain(|p| p.age < p.life);
    }
}

/// The picture an emitter's `picture` file made (put on by `load_pictures`; not saved).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParticlePicture {
    pub file: String,
    pub texture: Option<TextureId>,
}

/// The light at a point, from the ambient light, the sun (no shadows) and the lamps (as the main shader falls
/// them off), for lit particles.
struct LightHere {
    ambient: Vec3,
    sun: Vec3,
    lamps: Vec<LampHere>,
}

struct LampHere {
    at: Vec3,
    color: Vec3,
    range: f32,
    /// A spot's way and its inner and outer cosines.
    cone: Option<(Vec3, f32, f32)>,
}

impl LightHere {
    fn gather(w: &World) -> LightHere {
        let ambient = w.resource::<crate::Environment>().map(|e| Vec3::from(e.ambient)).unwrap_or(Vec3::splat(0.03));
        let sun = w.query::<crate::SunLight>().next().map(|(_, s)| Vec3::from(s.color) * s.intensity).unwrap_or(Vec3::ZERO);
        let lamps = w
            .query::<crate::Lamp>()
            .map(|(e, l)| {
                let m = crate::view::world_matrix(w, e);
                let cone = l.cone.map(|[inner, outer]| (m.transform_vector3(Vec3::NEG_Z).normalize_or(Vec3::NEG_Z), inner.to_radians().cos(), outer.to_radians().cos()));
                LampHere { at: m.transform_point3(Vec3::ZERO), color: Vec3::from(l.color) * l.intensity, range: l.range, cone }
            })
            .collect();
        LightHere { ambient, sun, lamps }
    }

    fn at(&self, p: Vec3) -> Vec3 {
        // Lit from every side alike (a puff has no one way it faces): a surface's light over pi.
        let mut c = self.sun;
        for LampHere { at, color, range, cone } in &self.lamps {
            let d = *at - p;
            let dist = d.length();
            let mut fall = (1.0 - (dist / range.max(1e-3)).powi(4)).clamp(0.0, 1.0).powi(2) / (dist * dist).max(0.01);
            if let Some((dir, cos_inner, cos_outer)) = cone {
                let along = (-d / dist.max(1e-4)).dot(*dir);
                let t = ((along - cos_outer) / (cos_inner - cos_outer).max(1e-4)).clamp(0.0, 1.0);
                fall *= t * t * (3.0 - 2.0 * t);
            }
            c += *color * fall;
        }
        self.ambient + c / std::f32::consts::PI
    }
}

/// The world's origin moved (the floating origin): live particles move back with everything else.
pub fn shift(w: &mut World, by: Vec3) {
    let list: Vec<Entity> = w.query::<ParticleState>().map(|(e, _)| e).collect();
    for e in list {
        if let Some(st) = w.get_mut::<ParticleState>(e) {
            for p in &mut st.live {
                p.pos -= by;
                p.was -= by;
            }
        }
    }
}

/// The batches to draw (hearth-game's `extract` calls this).
pub fn batches(w: &World) -> Vec<ParticleBatch> {
    let mut out = Vec::new();
    let mut light: Option<LightHere> = None;
    for (e, em) in w.query::<ParticleEmitter>() {
        if em.gpu {
            continue;
        }
        let Some(st) = w.get::<ParticleState>(e) else { continue };
        let mix = |a: [f32; 4], b: [f32; 4], t: f32| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t, a[3] + (b[3] - a[3]) * t];
        let lights = if em.lit && !em.glow { Some(&*light.get_or_insert_with(|| LightHere::gather(w))) } else { None };
        let particles = st
            .live
            .iter()
            .map(|p| {
                let t = (p.age / p.life).clamp(0.0, 1.0);
                let mut color = mix(em.color_start, em.color_end, curve_at(&em.color_over_life, t));
                if let Some(l) = lights {
                    let here = l.at(p.pos);
                    color = [color[0] * here.x, color[1] * here.y, color[2] * here.z, color[3]];
                }
                Particle { position: p.pos, size: em.size[0] + (em.size[1] - em.size[0]) * curve_at(&em.size_over_life, t), color, rotation: p.rot }
            })
            .collect();
        let texture = w.get::<ParticlePicture>(e).filter(|pic| !em.picture.is_empty() && pic.file == em.picture).and_then(|pic| pic.texture);
        out.push(ParticleBatch { particles, texture, glow: em.glow });
    }
    out
}

/// The emitters simulated on the graphics card, for the renderer (hearth-game's `extract` calls this). Each keeps its
/// entity's number as its id, so its particles live on between frames; a burst goes once each time it's turned on.
pub fn gpu_emitters(w: &World) -> Vec<hearth_render::GpuEmitter> {
    let mut out = Vec::new();
    for (e, em) in w.query::<ParticleEmitter>() {
        if !em.gpu || !em.on {
            continue;
        }
        let m = w.get::<GlobalTransform>(e).map(|g| g.0).unwrap_or(Mat4::IDENTITY);
        let texture = w.get::<ParticlePicture>(e).filter(|pic| !em.picture.is_empty() && pic.file == em.picture).and_then(|pic| pic.texture);
        // The burst goes in the frame after the emitter is turned on (or appears), once.
        let burst = if w.get::<ParticleState>(e).map(|s| s.burst_now).unwrap_or(false) { em.burst } else { 0 };
        out.push(gpu_emitter(e, em, m, texture, burst));
    }
    out
}

/// One emitter as the renderer takes it (its entity's +Z is the way out; the box `radius` turns with nothing).
pub fn gpu_emitter(e: Entity, em: &ParticleEmitter, m: Mat4, texture: Option<TextureId>, burst: u32) -> hearth_render::GpuEmitter {
    hearth_render::GpuEmitter {
        id: ((e.generation as u64) << 32) | e.index as u64,
        max: (em.max.max(1) as u32).min(hearth_render::gpu_particles::MAX_PARTICLES),
        rate: em.rate,
        burst,
        position: m.transform_point3(Vec3::ZERO),
        direction: m.transform_vector3(Vec3::Z).normalize_or(Vec3::Z),
        spread: em.spread,
        radius: em.radius,
        speed: em.speed,
        inherit: Vec3::ZERO,
        lifetime: em.lifetime,
        size: em.size,
        color_start: em.color_start,
        color_end: em.color_end,
        // ParticleEmitter's gravity is metres a second each second; the card's is times Earth's.
        gravity: em.gravity / 9.81,
        drag: em.drag,
        wind: em.wind,
        collide: hearth_render::GpuCollide { screen: em.collide, floor: em.floor, water: em.water, end_on_water: true, bounce: em.bounce, end_on_hit: em.die_on_hit },
        glow: em.glow,
        lit: em.lit,
        soft: em.soft,
        texture,
        spin: 1.0,
        sorted: em.sorted && !em.glow,
        shadowed: em.shadowed && em.lit,
    }
}

/// A GPU emitter's burst: due in the frame after it's turned on (or appears), then not again until it's turned off and
/// on again (the particle system calls this first, each frame).
pub fn gpu_bursts(w: &mut World) {
    let list: Vec<(Entity, bool)> = w.query::<ParticleEmitter>().filter(|(_, em)| em.gpu).map(|(e, em)| (e, em.on)).collect();
    for (e, on) in list {
        if !w.has::<ParticleState>(e) {
            w.insert(e, ParticleState::default());
        }
        if let Some(st) = w.get_mut::<ParticleState>(e) {
            st.burst_now = on && !st.burst_done;
            st.burst_done = on;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::curve_at;

    #[test]
    fn a_gpu_emitter_points_its_way_and_keeps_its_entity_as_its_id() {
        use super::*;
        let mut w = World::new();
        let e = w.spawn();
        let em = ParticleEmitter { gpu: true, gravity: 9.81, burst: 50, collide: true, water: Some(0.0), ..ParticleEmitter::default() };
        // Turned to point along +X.
        let m = Mat4::from_translation(Vec3::new(1.0, 2.0, 3.0)) * Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let g = gpu_emitter(e, &em, m, None, 50);
        assert!((g.position - Vec3::new(1.0, 2.0, 3.0)).length() < 1e-5);
        assert!((g.direction - Vec3::X).length() < 1e-5, "its +Z: {:?}", g.direction);
        assert!((g.gravity - 1.0).abs() < 1e-5, "9.81 m/s² is Earth's");
        assert!(g.collide.screen && g.collide.water == Some(0.0));
        assert_eq!(g.id, gpu_emitter(e, &em, Mat4::IDENTITY, None, 0).id, "the same id every frame");
        // In the world: drawn by the card, not simulated here; the burst goes once.
        w.insert(e, em);
        system(&mut w);
        assert!(w.get::<ParticleState>(e).map(|s| s.live.is_empty()).unwrap_or(true), "not simulated on the CPU");
        assert_eq!(gpu_emitters(&w)[0].burst, 50, "the frame it's turned on: its burst");
        system(&mut w);
        assert_eq!(gpu_emitters(&w)[0].burst, 0, "the burst went, once");
        assert!(batches(&w).is_empty(), "nor drawn as CPU particles");
    }

    #[test]
    fn curves_over_life_go_straight_between_their_points() {
        assert_eq!(curve_at(&[], 0.3), 0.3, "no curve: evenly");
        let pop = [[0.0, 0.0], [0.2, 1.0], [1.0, 0.0]];
        assert_eq!(curve_at(&pop, 0.0), 0.0);
        assert!((curve_at(&pop, 0.1) - 0.5).abs() < 1e-6);
        assert_eq!(curve_at(&pop, 0.2), 1.0);
        assert!((curve_at(&pop, 0.6) - 0.5).abs() < 1e-6);
        assert_eq!(curve_at(&[[0.5, 0.7]], 0.9), 0.7, "flat past the ends");
        assert_eq!(curve_at(&[[0.5, 0.2], [0.5, 0.9]], 0.5), 0.2);
        // Saved with the level; older levels without curves still read.
        let em = super::ParticleEmitter { size_over_life: pop.to_vec(), ..Default::default() };
        let back: super::ParticleEmitter = serde_json::from_value(serde_json::to_value(&em).unwrap()).unwrap();
        assert_eq!(back, em);
        let old: super::ParticleEmitter = serde_json::from_value(serde_json::json!({ "rate": 5.0 })).unwrap();
        assert!(old.size_over_life.is_empty() && old.color_over_life.is_empty());
    }
}
