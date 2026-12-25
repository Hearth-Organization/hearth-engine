//! The weather, working as Iron Horizon's does (its `Weather.cpp`): sun, cloud, fog, rain, thunderstorms, snow and blizzards,
//! each easing into the next, with a wind that gusts and wanders; rain wets the ground and leaves puddles that dry after, snow
//! builds up on everything while it falls and settles away once it stops. Far fewer drops than Iron Horizon's (the owner:
//! "just dial back the rain allot"). Each continent has its own: ash falls in Mordessa, dust blows in Sahrun.
//!
//! What it is now comes from the clock and the land, so it's the same weather on the next square of the map. WEATHER=rain (or
//! any [`Kind`]'s name) keeps it to one.

use glam::Vec3;
use hearth_render::{Fog, Line, Particle, ParticleBatch, Scene, Sky, Sun};
use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Sunny,
    Cloudy,
    Fog,
    Rain,
    Storm,
    Snow,
    Blizzard,
    /// Mordessa's: gray flakes off the fire peaks.
    Ash,
    /// Sahrun's: the wind up, sand in it.
    Dust,
}
use Kind::*;

/// How long each weather lasts before the next is drawn (seconds).
const SPELL: u64 = 7 * 60;

struct Aim {
    cloud: f32,
    fog: f32,
    rain: f32,
    snow: f32,
    /// Metres a second, about tree-top height.
    wind: f32,
}

fn aim(k: Kind) -> Aim {
    let a = |cloud, fog, rain, snow, wind| Aim { cloud, fog, rain, snow, wind };
    match k {
        Sunny => a(0.0, 0.0, 0.0, 0.0, 3.0),
        Cloudy => a(0.62, 0.0, 0.0, 0.0, 5.0),
        Fog => a(0.50, 1.0, 0.0, 0.0, 1.2),
        Rain => a(0.80, 0.12, 0.40, 0.0, 6.0),
        Storm => a(1.0, 0.28, 1.0, 0.0, 14.0),
        Snow => a(0.72, 0.20, 0.0, 0.70, 4.5),
        Blizzard => a(1.0, 0.75, 0.0, 1.0, 16.0),
        Ash => a(0.55, 0.22, 0.0, 0.45, 3.0),
        Dust => a(0.55, 0.65, 0.0, 0.0, 13.0),
    }
}

/// How often each comes, by continent (in a hundred).
fn climate(land: &str) -> &'static [(Kind, u32)] {
    match land {
        "mordessa" => &[(Sunny, 46), (Cloudy, 14), (Ash, 32), (Fog, 5), (Storm, 3)],
        "sahrun" => &[(Sunny, 82), (Cloudy, 6), (Dust, 11), (Rain, 1)],
        "elunwyr" => &[(Sunny, 56), (Cloudy, 16), (Fog, 14), (Rain, 12), (Storm, 2)],
        "kaelthos" => &[(Sunny, 58), (Cloudy, 12), (Rain, 20), (Storm, 7), (Fog, 3)],
        "hrimgard" => &[(Sunny, 34), (Cloudy, 20), (Snow, 34), (Blizzard, 7), (Fog, 5)],
        "aurelan" => &[(Sunny, 62), (Cloudy, 24), (Rain, 8), (Storm, 3), (Fog, 3)],
        _ => &[(Sunny, 60), (Cloudy, 18), (Rain, 12), (Fog, 7), (Storm, 3)],
    }
}

fn dice(a: u64) -> f32 {
    let mut h = a.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    h ^= h >> 31;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 29;
    (h % 1_000_003) as f32 / 1_000_003.0
}

fn drawn(land: &str, spell: u64) -> Kind {
    let salt = land.bytes().fold(7u64, |h, b| h.wrapping_mul(131).wrapping_add(b as u64));
    let kinds = climate(land);
    let mut at = dice(spell.wrapping_mul(31).wrapping_add(salt)) * kinds.iter().map(|k| k.1).sum::<u32>() as f32;
    kinds.iter().find(|k| { at -= k.1 as f32; at <= 0.0 }).unwrap_or(&kinds[0]).0
}

fn toward(now: &mut f32, want: f32, step: f32) {
    *now += (want - *now).clamp(-step, step);
}

pub struct Air {
    land: String,
    kept: Option<Kind>,
    clock: f64,
    cloud: f32,
    fog: f32,
    rain: f32,
    snow: f32,
    wet: f32,
    /// Snow lying (0 to 1, 1 about a foot).
    lying: f32,
    mean: f32,
    pub wind: Vec3,
    strike: f32,
    flash: f32,
    /// How the scene looks on a clear day.
    clear: (Option<Sky>, Option<Fog>, Option<Sun>, [f32; 3]),
    batch: usize,
    now: Kind,
}

/// Seconds since 1970: everybody's clock.
fn seconds() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

impl Air {
    pub fn new(land: &str, scene: &mut Scene) -> Air {
        let land = land.to_ascii_lowercase();
        let kept = std::env::var("WEATHER").ok().and_then(|k| [Sunny, Cloudy, Fog, Rain, Storm, Snow, Blizzard, Ash, Dust].into_iter().find(|x| format!("{x:?}").eq_ignore_ascii_case(k.trim())));
        let clock = seconds();
        let now = kept.unwrap_or_else(|| drawn(&land, clock as u64 / SPELL));
        let a = aim(now);
        scene.particles.push(ParticleBatch::default());
        let clear = (scene.sky, scene.fog, scene.sun, scene.ambient);
        // (it's been like this a while)
        Air { kept, clock, cloud: a.cloud, fog: a.fog, rain: a.rain, snow: a.snow, wet: if a.rain > 0.0 { 0.8 } else { 0.0 }, lying: if matches!(now, Snow | Blizzard) { 0.55 } else { 0.0 }, mean: a.wind, wind: Vec3::ZERO, strike: 14.0, flash: 0.0, clear, batch: scene.particles.len() - 1, now, land }
    }

    pub fn step(&mut self, dt: f32, eye: Vec3, scene: &mut Scene, ground: &dyn Fn(Vec3) -> f32, water: &dyn Fn(Vec3) -> Option<f32>) {
        self.clock += dt as f64;
        let time = self.clock;
        self.now = self.kept.unwrap_or_else(|| drawn(&self.land, time as u64 / SPELL));
        let a = aim(self.now);
        // the sky clouds over in about 40 seconds; what falls waits for the cloud and comes in about 20
        toward(&mut self.cloud, a.cloud, dt / 40.0);
        toward(&mut self.fog, a.fog, dt / 40.0);
        toward(&mut self.rain, if self.cloud > 0.55 { a.rain } else { 0.0 }, dt / 20.0);
        toward(&mut self.snow, if self.cloud > 0.45 { a.snow } else { 0.0 }, dt / 20.0);
        // the ground soaks in a couple of minutes and dries in about eight
        self.wet = (self.wet + if self.rain > 0.05 { self.rain * dt / 60.0 } else { -dt / 480.0 }).clamp(0.0, 1.0);
        let ash = matches!(self.now, Ash) || self.land == "mordessa";
        self.lying = (self.lying + if self.snow > 0.1 && !ash { self.snow * dt / 300.0 } else { -dt / 900.0 }).clamp(0.0, 1.0);
        self.mean += (a.wind - self.mean) * (dt / 30.0).min(1.0);
        let gust = 1.0 + 0.25 * ((time * 0.31).sin() * (time * 0.093 + 1.3).sin()) as f32 + 0.15 * (time * 1.7).sin() as f32;
        let speed = (self.mean * gust).max(0.0);
        let way = 0.65 + 0.35 * (time * 0.004).sin() as f32;
        self.wind = Vec3::new(way.cos(), way.sin(), 0.0) * speed;
        // lightning: the whole sky lit a moment, now and then
        if self.rain > 0.7 {
            self.strike -= dt;
            if self.strike <= 0.0 {
                self.flash = 0.45 + 0.55 * dice(time as u64);
                self.strike = 18.0 + 50.0 * dice(time as u64 ^ 0x55);
            }
        }
        self.flash = (self.flash - dt * 3.2).max(0.0);
        self.show(scene);
        self.falls(time, eye, scene, ground, water);
    }

    /// Indoors: no rain, no sun, the light of the windows and the lamps.
    pub fn shut_out(&self, scene: &mut Scene, great: bool, windows: bool) {
        scene.lines.clear();
        scene.particles[self.batch].particles.clear();
        if let Some(s) = &mut scene.sun {
            s.intensity = 0.0;
        }
        // (what shows through a crack in the boards is dark)
        if let Some(s) = &mut scene.sky {
            (s.horizon, s.zenith, s.clouds) = ([0.03, 0.025, 0.02], [0.02, 0.018, 0.016], 0.0);
        }
        // (a great room is a long way from its lamps)
        scene.ambient = if great { [4.6, 4.2, 3.9] } else { [2.3, 2.1, 1.95] };
        if !windows {
            // (with a sky, the shading takes its light from that instead)
            scene.sky = None;
            scene.clear = [0.02, 0.017, 0.014, 1.0];
            scene.ambient = if great { [0.40, 0.36, 0.34] } else { [0.22, 0.20, 0.19] };
        }
        if self.land == "mordessa" {
            // (black stone and dark wood give little of it back)
            scene.ambient = scene.ambient.map(|v| v * 1.5);
        }
        scene.fog = None;
        scene.weather = Default::default();
        scene.wind = Vec3::ZERO;
    }

    /// Below decks: no rain.
    pub fn dry(&self, scene: &mut Scene) {
        scene.lines.clear();
        scene.particles[self.batch].particles.clear();
    }

    /// The sky grayed, the sun behind cloud, the haze nearer, and what's lying or standing on everything.
    fn show(&self, scene: &mut Scene) {
        let (sky, fog, sun, ambient) = &self.clear;
        let mix = |a: [f32; 3], b: [f32; 3], t: f32| [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t);
        let gray = |c: [f32; 3]| c[0] * 0.3 + c[1] * 0.5 + c[2] * 0.2;
        let dark = 1.0 - 0.38 * self.rain - 0.10 * self.fog;
        let lit = self.flash * (0.6 + 0.4 * (self.clock * 60.0).sin() as f32);
        // each land's own cloud: gray, but ember-brown over Mordessa and sand over Sahrun
        let tone = match self.land.as_str() { "mordessa" => [1.25, 0.74, 0.66], "sahrun" => [1.22, 1.02, 0.72], _ => [0.94, 1.0, 1.10] };
        let mut haze = [0.6; 3];
        if let Some(s) = sky {
            let (h, z) = (gray(s.horizon), gray(s.zenith));
            let over = |v: f32| tone.map(|t| (v * t * dark).min(1.0));
            let mut n = *s;
            n.horizon = mix(s.horizon, over(h * 0.86), self.cloud);
            n.zenith = mix(s.zenith, over(z * 0.4 + h * 0.36), self.cloud);
            n.clouds = s.clouds + (1.0 - s.clouds).min(0.35) * self.cloud - 0.55 * self.fog.max(self.rain * 0.7) * s.clouds;
            for c in [&mut n.horizon, &mut n.zenith] {
                *c = c.map(|v| v + lit * 0.55);
            }
            haze = n.horizon;
            scene.sky = Some(n);
        }
        if let Some(s) = sun {
            let mut n = *s;
            n.intensity = s.intensity * (1.0 - 0.78 * self.cloud) + lit * 2.0;
            n.color = mix(s.color, [0.90, 0.94, 1.0].map(|v| v * gray(s.color).max(0.4)), self.cloud * 0.8);
            scene.sun = Some(n);
        }
        scene.ambient = ambient.map(|v| v * (1.0 + 0.42 * self.cloud - 0.20 * self.rain) + lit * 0.25);
        let base = fog.unwrap_or(hearth_render::Fog { color: haze, density: 0.00005, height_falloff: 0.0004, base_height: 0.0, max: 0.6, sun_glow: 0.3 });
        let thick = 0.0075 * self.fog.powf(1.6) + 0.0010 * self.rain + 0.0012 * self.snow;
        scene.fog = Some(Fog { color: mix(base.color, haze, (self.cloud + self.fog).min(1.0)), density: base.density + thick, max: base.max + (0.97 - base.max).max(0.0) * (self.fog * 1.3 + self.rain * 0.4 + self.snow * 0.4).min(1.0), sun_glow: base.sun_glow * (1.0 - self.cloud), ..base });
        scene.wind = self.wind;
        scene.weather = hearth_render::Weather { wetness: self.wet * 0.55, puddles: self.wet * 0.45, snow: self.lying, dirt: 0.0 };
    }

    /// Drops and flakes in a box round the camera, held to the world (they don't slide along with it), each falling through and
    /// starting again at the top.
    fn falls(&self, time: f64, eye: Vec3, scene: &mut Scene, ground: &dyn Fn(Vec3) -> f32, water: &dyn Fn(Vec3) -> Option<f32>) {
        scene.lines.clear();
        let mut flakes = std::mem::take(&mut scene.particles[self.batch].particles);
        flakes.clear();
        let place = |i: u64, size: f32, height: f32, fall: f32, carried: f32| -> Vec3 {
            let h = [dice(i * 3 + 1) * size, dice(i * 3 + 2) * size, dice(i * 3 + 3) * height];
            let drift = |k: usize| (h[k] as f64 + time * (self.wind[k] * carried) as f64 - eye[k] as f64).rem_euclid(size as f64) as f32;
            Vec3::new(eye.x - size * 0.5 + drift(0), eye.y - size * 0.5 + drift(1), eye.z + height * 0.55 - ((h[2] as f64 + time * fall as f64).rem_euclid(height as f64)) as f32)
        };
        let shine = 0.55 + 0.45 * (1.0 - self.cloud) + self.flash;
        // rain: a few hundred long thin streaks (Iron Horizon has 5,000 in a storm)
        for i in 0..(self.rain * 950.0) as u64 {
            let p = place(i, 30.0, 18.0, 11.0, 0.5);
            let long = 0.42 + 0.30 * dice(i + 77);
            let away = p.distance(eye);
            let seen = 0.21 * (1.0 - away / 26.0).clamp(0.15, 1.0);
            scene.lines.push(Line { a: p, b: p - Vec3::new(-self.wind.x * 0.05, -self.wind.y * 0.05, 1.0) * long, color: [0.80 * shine, 0.88 * shine, 1.0 * shine, seen], on_top: false });
        }
        // where they land near by: a bead thrown up
        for i in 0..(self.rain * 90.0) as u64 {
            let beat = time * 3.2 + dice(i * 11 + 5) as f64;
            let (k, t) = (beat.floor() as u64, beat.fract() as f32);
            let (a, r) = (dice(i * 911 + k * 31) * TAU, 1.0 + 10.0 * dice(i * 577 + k * 17).sqrt());
            let q = Vec3::new(eye.x + a.cos() * r, eye.y + a.sin() * r, eye.z);
            let z = ground(q).max(water(q).unwrap_or(f32::MIN));
            if (z - eye.z).abs() > 9.0 {
                continue;
            }
            for s in 0..3 {
                let b = a + s as f32 * 2.1;
                flakes.push(Particle { position: Vec3::new(q.x + b.cos() * t * 0.07, q.y + b.sin() * t * 0.07, z + 0.02 + 0.16 * t * (1.0 - t) * 2.0), size: 0.022 * (1.0 - t * 0.6), color: [0.86 * shine, 0.92 * shine, 1.0 * shine, 0.55 * (1.0 - t)], rotation: 0.0 });
            }
        }
        // snow (or ash): flakes that wander down, thicker and flying in a blizzard
        let heavy = ((self.snow - 0.8) / 0.2).clamp(0.0, 1.0);
        let gray = self.land == "mordessa";
        for i in 0..(self.snow * 2600.0 * (1.0 + heavy)) as u64 {
            let near = i % 3 == 0;
            let mut p = if near { place(i + 100_000, 11.0, 8.0, 0.9 + 0.4 * dice(i), 0.85) } else { place(i + 100_000, 34.0, 17.0, 1.1 + 0.5 * dice(i), 0.9) };
            p.x += (time * 1.7 + i as f64).sin() as f32 * 0.25;
            p.y += (time * 1.3 + i as f64 * 0.7).cos() as f32 * 0.2;
            let away = p.distance(eye);
            if away < 0.7 {
                continue;
            }
            let size = (if near { 0.030 } else { 0.052 }) * (0.7 + 0.8 * dice(i + 9));
            let c = if gray { [0.30, 0.27, 0.27, 0.80] } else { [0.95 * shine + 0.1, 0.97 * shine + 0.1, 1.0 * shine + 0.1, 0.92] };
            flakes.push(Particle { position: p, size, color: c, rotation: i as f32 });
            if heavy > 0.1 && i % 2 == 0 {
                scene.lines.push(Line { a: p, b: p - self.wind * 0.016 + Vec3::Z * 0.01, color: [0.95, 0.97, 1.0, 0.45 * heavy], on_top: false });
            }
        }
        // dust: low streaks of sand going by
        if self.land == "sahrun" && self.fog > 0.1 {
            for i in 0..(self.fog * 500.0) as u64 {
                let p = place(i + 500_000, 30.0, 7.0, 0.35, 1.0);
                scene.lines.push(Line { a: p, b: p - self.wind * 0.05, color: [0.95, 0.80, 0.52, 0.20], on_top: false });
            }
        }
        scene.particles[self.batch].particles = flakes;
    }
}
