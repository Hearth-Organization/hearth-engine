//! Particle emitters on entities: sparks, dust in the air, smoke, blood, fire. Simulated here each frame; drawn by
//! hearth-render. Saved in levels.

use glam::{Mat4, Vec3};
use hearth_render::{Particle, ParticleBatch};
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
        ParticleEmitter { rate: 15.0, lifetime: [5.0, 9.0], speed: [0.02, 0.1], spread: 180.0, gravity: 0.0, drag: 0.0, size: [0.015, 0.015], color_start: [0.9, 0.85, 0.7, 0.5], color_end: [0.9, 0.85, 0.7, 0.0], ..ParticleEmitter::default() }
    }

    /// Smoke: slow, rising, growing, fading.
    pub fn smoke() -> ParticleEmitter {
        ParticleEmitter { rate: 12.0, lifetime: [2.5, 4.0], speed: [0.4, 0.8], spread: 15.0, gravity: -0.3, drag: 0.6, size: [0.3, 1.6], color_start: [0.25, 0.25, 0.25, 0.5], color_end: [0.4, 0.4, 0.4, 0.0], ..ParticleEmitter::default() }
    }
}

#[derive(Clone, Copy, Debug)]
struct Live {
    pos: Vec3,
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
    let dt = w.resource::<Time>().map(|t| t.delta).unwrap_or(0.0);
    let emitters: Vec<(Entity, ParticleEmitter)> = w.query::<ParticleEmitter>().map(|(e, p)| (e, p.clone())).collect();
    for (e, em) in emitters {
        let m = w.get::<GlobalTransform>(e).map(|g| g.0).unwrap_or(Mat4::IDENTITY);
        if !w.has::<ParticleState>(e) {
            w.insert(e, ParticleState { seed: 0x9E37_79B9_7F4A_7C15 ^ ((e.index as u64 + 1) * 0x2545_F491_4F6C_DD1D), ..ParticleState::default() });
        }
        let Some(st) = w.get_mut::<ParticleState>(e) else { continue };
        // Move and age what's alive.
        let fall = Vec3::new(0.0, 0.0, -em.gravity);
        for p in &mut st.live {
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
            st.live.push(Live { pos: origin, vel: dir * between(r1, em.speed), age: 0.0, life: between(r2, em.lifetime).max(0.01), rot: r3 * std::f32::consts::TAU, spin: (r4 - 0.5) * 2.0 });
        }
    }
}

/// The batches to draw (hearth-game's `extract` calls this).
pub fn batches(w: &World) -> Vec<ParticleBatch> {
    let mut out = Vec::new();
    for (e, em) in w.query::<ParticleEmitter>() {
        let Some(st) = w.get::<ParticleState>(e) else { continue };
        let mix = |a: [f32; 4], b: [f32; 4], t: f32| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t, a[3] + (b[3] - a[3]) * t];
        let particles = st
            .live
            .iter()
            .map(|p| {
                let t = (p.age / p.life).clamp(0.0, 1.0);
                Particle { position: p.pos, size: em.size[0] + (em.size[1] - em.size[0]) * t, color: mix(em.color_start, em.color_end, t), rotation: p.rot }
            })
            .collect();
        out.push(ParticleBatch { particles, texture: None, glow: em.glow });
    }
    out
}
