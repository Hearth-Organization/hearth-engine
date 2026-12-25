//! Her own boat (made in Blender: hearth-workspace `anime-game/assets/2026-12-24-blender-buildings/studio/vessel_boat.py`): bought
//! at a harbour, sailed from the bench at its stern, and lying wherever she left it when she comes back.

use crate::{home::Tints, stock::Made};
use glam::{Mat4, Vec3};
use hearth_game::town::Surface;
use hearth_render::{Material, Object, Renderer};
use std::collections::HashMap;
use std::path::PathBuf;

/// What a harbour asks for one (crowns).
pub const PRICE: u32 = 40;
/// What `JOURNEY` says she's riding when she comes over a square's edge in it.
pub const MARK: usize = 9000;
/// Half as long as it is, and as wide (metres); how much water it needs under its middle line.
const LONG: f32 = 3.1;
const WIDE: f32 = 1.05;
const DRAWS: f32 = 0.55;
/// The bench she steers from (in the boat, its bow along +y, the water at 0), and the mast's foot.
const BENCH: Vec3 = Vec3::new(0.34, -2.60, 0.63);
const MAST: Vec3 = Vec3::new(0.0, 0.85, 0.0);
/// Under sail, and with all of it drawing (metres a second: 7 and 10 miles an hour); at the oars, backwards.
const SAILS: f32 = 3.13;
const FAST: f32 = 4.47;
const ROWS: f32 = 1.0;
/// How long getting in or out takes (seconds).
pub const LEAP: f32 = 0.7;

/// Where it was left.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
struct Kept {
    /// The square of the world, or the region's file.
    place: String,
    /// Feet from its middle, and the way its bow points (radians).
    at: [f64; 2],
    yaw: f32,
}

/// What the water's like round it, and what's in its way.
pub struct Round<'a> {
    /// The water's top at a spot, waves and all, and the ground under it. None: no water there.
    pub water: &'a dyn Fn(f32, f32) -> Option<(f32, f32)>,
    /// How far to something solid from a spot, that way, if it's within so far.
    pub solid: &'a dyn Fn(Vec3, Vec3, f32) -> Option<f32>,
}

/// What she asks of it: ahead (+) or back, to the left (+) or the right (-1 to 1), all sail.
#[derive(Clone, Copy, Default)]
pub struct Helm {
    pub ahead: f32,
    pub left: f32,
    pub fast: bool,
}

pub struct Skiff {
    /// Hull, yard, cloth.
    made: [Vec<Object>; 3],
    kept: Option<Kept>,
    here: String,
    /// Where it lies in this square (the water's level under it for z), if it does.
    pub at: Option<Vec3>,
    pub yaw: f32,
    pub speed: f32,
    /// How fast it's turning (radians a second), how it leans (to the bow, to the right) and rides.
    pub turning: f32,
    tip: [f32; 2],
    /// How much of the sail's out (0 to 1), and which way it's swung (-1 to 1).
    sail: f32,
    swung: f32,
    /// How far she is into it (0 to 1), where from (or to), and whether she's getting out.
    pub on: f32,
    pub from: (Vec3, f32),
    pub aboard: bool,
    pub leaving: bool,
    pub was_far: f32,
    /// She's asked for it to be brought to the quay.
    pub wanted: bool,
    /// It has just run onto something (seconds since), and against the world's edge.
    pub bumped: f32,
    pub edge: f32,
    since_kept: f32,
    /// How far the camera's lifted to keep it over the waves (metres).
    pub lifted: f32,
    /// Every harbour there is, for its compass.
    harbors: Vec<(String, [f64; 2])>,
}

fn file() -> PathBuf {
    crate::colossus::regions().join("boat.json")
}

impl Skiff {
    /// `vessels`: the ship's and the airship's file of made things, with the boat's three among them. `here`: this square's name.
    pub fn gather(r: &mut Renderer, vessels: &[Made], mats: &HashMap<Surface, Material>, here: String) -> Option<Skiff> {
        let colors = Tints([[1.0; 3], [1.0; 3], [1.0; 3], [1.0; 3], [0.13, 0.34, 0.40], [0.13, 0.30, 0.52], [1.0; 3]]);
        let mut one = |kind: &str| -> Option<Vec<Object>> {
            let m = vessels.iter().find(|m| m.kind == kind)?;
            Some(m.levels[0].parts.iter().filter_map(|(surf, mesh)| {
                let mut material = *mats.get(surf)?;
                if let Some(k @ (4 | 5)) = Tints::slot(*surf) {
                    let c = colors.0[k];
                    material.color = [c[0], c[1], c[2], 1.0];
                }
                // (a sail's two faces are its own; a gathered one is turned inside out)
                material.double_sided |= kind == "boatsail";
                Some(Object { mesh: r.add_mesh(mesh).ok()?, transform: Mat4::IDENTITY, material })
            }).collect())
        };
        let made = [one("boat")?, one("boatspar")?, one("boatsail")?];
        let kept = std::fs::read_to_string(file()).ok().and_then(|s| serde_json::from_str::<Kept>(&s).map_err(|e| eprintln!("the boat's place can't be read: {e}")).ok());
        let mut b = Skiff { made, kept: kept.clone(), here, at: None, yaw: 0.0, speed: 0.0, turning: 0.0, tip: [0.0; 2], sail: 0.0, swung: 1.0, on: 0.0, from: (Vec3::ZERO, 0.0), aboard: false, leaving: false, was_far: 0.0, wanted: false, bumped: 99.0, edge: 99.0, since_kept: 0.0, lifted: 0.0, harbors: crate::voyage::harbors() };
        if let Some(k) = kept.filter(|k| k.place == b.here) {
            b.at = Some(Vec3::new((k.at[0] * crate::FT) as f32, (k.at[1] * crate::FT) as f32, 0.0));
            b.yaw = k.yaw;
        }
        Some(b)
    }

    /// The nearest harbour: its name, how far (miles), which way (radians, 0 east). `middle`: the square's (degrees north and east).
    pub fn harbor(&self, middle: (f64, f64)) -> Option<(&str, f64, f64)> {
        let at = self.at?;
        let north = middle.0 + at.y as f64 / crate::FT / crate::planet::FT_DEG;
        let here = [north, middle.1 + at.x as f64 / crate::FT / (crate::planet::FT_DEG * north.to_radians().cos().max(0.02))];
        let far = |h: &(String, [f64; 2])| crate::colossus::miles(here, h.1);
        let h = self.harbors.iter().min_by(|a, b| far(a).total_cmp(&far(b)))?;
        Some((&h.0, far(h), crate::voyage::toward(here, h.1)))
    }

    /// Whether she has one at all, wherever it is.
    pub fn hers(&self) -> bool {
        self.kept.is_some()
    }

    /// Laid here, and remembered.
    pub fn lay(&mut self, at: Vec3, yaw: f32) {
        (self.at, self.yaw, self.speed, self.turning, self.sail) = (Some(at), yaw, 0.0, 0.0, 0.0);
        self.keep();
    }

    pub fn keep(&mut self) {
        let Some(at) = self.at else { return };
        let k = Kept { place: self.here.clone(), at: [at.x as f64 / crate::FT, at.y as f64 / crate::FT], yaw: self.yaw };
        self.since_kept = 0.0;
        if self.kept.as_ref() == Some(&k) {
            return;
        }
        // (written beside it and put in its place, so it's never half a file)
        let (f, new) = (file(), file().with_extension("new"));
        if let Err(e) = std::fs::write(&new, serde_json::to_string(&k).unwrap_or_default()).and_then(|_| std::fs::rename(&new, &f)) {
            eprintln!("the boat's place wasn't kept: {e}");
        }
        self.kept = Some(k);
    }

    fn way(&self) -> Vec3 {
        Vec3::new(self.yaw.cos(), self.yaw.sin(), 0.0)
    }

    /// The places round its hull that need water under them.
    fn feet(at: Vec3, yaw: f32) -> [Vec3; 7] {
        let (f, l) = (Vec3::new(yaw.cos(), yaw.sin(), 0.0), Vec3::new(-yaw.sin(), yaw.cos(), 0.0));
        [Vec3::ZERO, f * LONG, f * -LONG, f * 1.4 + l * WIDE, f * 1.4 - l * WIDE, f * -1.8 + l * WIDE, f * -1.8 - l * WIDE].map(|q| at + q)
    }

    /// How much water there's to spare under it, lying there so (under 0: it would be aground).
    fn room(at: Vec3, yaw: f32, round: &Round) -> f32 {
        Self::feet(at, yaw).iter().map(|q| (round.water)(q.x, q.y).map_or(-9.0, |(top, ground)| top - ground - DRAWS)).fold(f32::MAX, f32::min)
    }

    /// Whether nothing solid's in it, lying there so.
    fn clear(at: Vec3, yaw: f32, round: &Round) -> bool {
        let mid = at + Vec3::Z * 0.45;
        Self::feet(at, yaw)[1..].iter().all(|q| { let d = (*q - at).with_z(0.0); (round.solid)(mid, d, d.length() + 0.25).is_none() })
            // (nor over it: a pier's deck, a ship's side)
            && (round.solid)(at + Vec3::Z * 0.2, Vec3::Z, 5.0).is_none()
    }

    /// A berth near a spot on the quay: the nearest with room for it.
    pub fn berth(near: Vec3, yaw: f32, round: &Round) -> Option<(Vec3, f32)> {
        (0..2600).find_map(|k| {
            let (a, d) = (k as f32 * 2.399, 4.5 + 0.028 * k as f32);
            let q = near + Vec3::new(a.cos(), a.sin(), 0.0) * d;
            let q = q.with_z((round.water)(q.x, q.y)?.0);
            [yaw, yaw + std::f32::consts::FRAC_PI_2].into_iter().find(|y| Self::room(q, *y, round) > 0.15 && Self::clear(q, *y, round)).map(|y| (q, y))
        })
    }

    /// Whether she could get in from there.
    pub fn near(&self, p: Vec3) -> bool {
        let Some(at) = self.at else { return false };
        let d = p - at;
        let along = d.dot(self.way()).clamp(-LONG, LONG);
        !self.aboard && (d - self.way() * along).truncate().length() < 2.7 && d.z.abs() < 3.2
    }

    pub fn board(&mut self, from: Vec3, yaw: f32) {
        (self.aboard, self.leaving, self.on, self.from) = (true, false, 0.0, (from, yaw));
    }

    /// Where she'd step out to: a quay or a shore beside it, else the water.
    pub fn ashore(&self, round: &Round) -> Vec3 {
        let at = self.at.unwrap_or(Vec3::ZERO);
        let mut best: Option<(f32, Vec3)> = None;
        for k in 0..96 {
            let (a, d) = ((k % 24) as f32 * 0.2618, 1.7 + (k / 24) as f32 * 0.75);
            for along in [-2.0, 0.0, 2.0] {
                let q = at + self.way() * along + Vec3::new(a.cos(), a.sin(), 0.0) * d;
                let up = q.with_z(at.z + 3.2);
                let deck = (round.solid)(up, Vec3::NEG_Z, 3.4).map(|t| up.z - t);
                let (top, ground) = (round.water)(q.x, q.y).unwrap_or((-1e6, -1e6));
                let z = deck.or((ground > top - 0.75 && ground > -1e5).then_some(ground));
                // (no water there at all: dry land, as high as the feet find it)
                let Some(z) = z else { continue };
                let off = (q - at).dot(self.way()).abs();
                let far = (q - at).truncate().length() + (z - at.z - 0.3).abs() * 0.6 - if deck.is_some() { 0.8 } else { 0.0 };
                if off < LONG + 1.4 && best.is_none_or(|b| far < b.0) {
                    best = Some((far, q.with_z(z)));
                }
            }
        }
        best.map_or(at + Vec3::new(-self.yaw.sin(), self.yaw.cos(), 0.0) * 1.9 - Vec3::Z * 0.9, |b| b.1)
    }

    /// The boat as it lies: its bow along its +y.
    pub fn place(&self) -> Mat4 {
        let at = self.at.unwrap_or(Vec3::ZERO);
        Mat4::from_translation(at + Vec3::Z * 0.04) * Mat4::from_rotation_z(self.yaw - std::f32::consts::FRAC_PI_2) * Mat4::from_rotation_x(self.tip[0]) * Mat4::from_rotation_y(self.tip[1])
    }

    pub fn bench(&self) -> Vec3 {
        self.place().transform_point3(BENCH)
    }

    /// Moves it: she sails it if she's aboard, else it lies where it is, lifting on the waves. `wind`: which way that blows (radians).
    pub fn step(&mut self, dt: f32, helm: Helm, wind: f32, round: &Round) {
        self.bumped += dt;
        self.edge += dt;
        self.since_kept += dt;
        let Some(mut at) = self.at else { return };
        let sails = self.aboard && self.on >= 1.0 && !self.leaving;
        let helm = if sails { helm } else { Helm::default() };
        let want = if helm.ahead > 0.1 { if helm.fast { FAST } else { SAILS } } else if helm.ahead < -0.1 { -ROWS } else { 0.0 };
        // (it gathers way slowly, and carries it a good while)
        let slow = if want.abs() > self.speed.abs() { 2.4 } else if helm.ahead < -0.1 { 1.1 } else { 3.6 };
        self.speed += (want - self.speed) * (1.0 - (-dt / slow).exp());
        self.sail += (if helm.ahead > 0.1 { if helm.fast { 1.0 } else { 0.86 } } else { 0.10 } - self.sail) * (1.0 - (-dt * 2.0).exp());
        // (at a stand she's turned with an oar)
        let grips = 0.34 + 0.66 * (self.speed.abs() / 2.0).min(1.0);
        self.turning += (helm.left * 0.52 * grips - self.turning) * (1.0 - (-dt * 2.2).exp());
        let was = Self::room(at, self.yaw, round);
        let hits = |at: Vec3, yaw: f32| { let r = Self::room(at, yaw, round); r < 0.0 && r <= was + 1e-4 };
        let yaw = self.yaw + self.turning * dt;
        if self.turning.abs() > 1e-3 {
            let f = Vec3::new(yaw.cos(), yaw.sin(), 0.0);
            let l = Vec3::new(-yaw.sin(), yaw.cos(), 0.0) * self.turning.signum();
            let from = at + Vec3::Z * 0.45;
            // (bow one way, stern the other)
            if hits(at, yaw) || (round.solid)(from + f * LONG * 0.9, l, 0.35).is_some() || (round.solid)(from - f * LONG * 0.9, -l, 0.35).is_some() { self.turning *= -0.2 } else { self.yaw = yaw }
        }
        if self.speed.abs() > 0.01 {
            let f = self.way() * self.speed.signum();
            let l = Vec3::new(-self.yaw.sin(), self.yaw.cos(), 0.0);
            let go = self.speed.abs() * dt;
            let from = at + Vec3::Z * 0.45;
            let wall = [-0.75, 0.0, 0.75].iter().any(|s| (round.solid)(from + l * *s, f, LONG + 0.25 + go).is_some());
            let next = at + f * go;
            if wall || hits(next, self.yaw) {
                if self.speed.abs() > 0.8 { self.bumped = 0.0 }
                self.speed *= -0.18;
            } else {
                at = next;
            }
        }
        // up and down and tipping with the water under its ends and sides
        let (f, l) = (self.way(), Vec3::new(-self.yaw.sin(), self.yaw.cos(), 0.0));
        let top = |q: Vec3| (round.water)(q.x, q.y).map(|w| w.0);
        let (bow, stern, left, right) = (top(at + f * 2.4), top(at - f * 2.4), top(at + l * WIDE), top(at - l * WIDE));
        let known: Vec<f32> = [bow, stern, left, right].into_iter().flatten().collect();
        if !known.is_empty() {
            let z = known.iter().sum::<f32>() / known.len() as f32;
            at.z = if at.z == 0.0 || (at.z - z).abs() > 6.0 { z } else { at.z + (z - at.z) * (1.0 - (-dt * 7.0).exp()) };
        }
        let side = (wind - self.yaw).sin();
        let lean = -side * self.sail * (0.02 + 0.022 * self.speed.max(0.0)) + self.turning * self.speed * 0.045;
        let pitch = bow.zip(stern).map_or(0.0, |(a, b)| ((a - b) / 4.8).atan()) + self.speed.max(0.0) * 0.008;
        let roll = left.zip(right).map_or(0.0, |(a, b)| ((a - b) / (2.0 * WIDE)).atan() * 0.55) + lean;
        let k = 1.0 - (-dt * 4.0).exp();
        self.tip[0] += (pitch.clamp(-0.4, 0.4) - self.tip[0]) * k;
        self.tip[1] += (roll.clamp(-0.35, 0.35) - self.tip[1]) * k;
        // (the sail goes over to the wind's lee; near enough dead astern it stays where it is)
        if side.abs() > 0.12 {
            self.swung += (-side.signum() - self.swung) * (1.0 - (-dt * 1.6).exp());
        }
        self.at = Some(at);
        if self.aboard && self.since_kept > 5.0 {
            self.keep();
        }
    }

    /// The hull, the yard, and the cloth filled or gathered up to it.
    pub fn draw(&self, time: f32, out: &mut Vec<Object>) {
        if self.at.is_none() {
            return;
        }
        let place = self.place();
        let mast = place * Mat4::from_translation(MAST) * Mat4::from_rotation_z(self.swung * (0.10 + 0.26 * self.sail));
        // (the yard, from low over the bow to high behind the mast: what's off it is drawn in towards it)
        let (low, high) = (Vec3::new(0.0, 2.10, 1.05), Vec3::new(0.0, -1.90, 5.75));
        let along = (high - low).normalize();
        let along = Mat4::from_translation(low) * Mat4::from_rotation_x(along.z.atan2(along.y));
        let full = self.swung * (0.25 + 0.75 * self.sail) * (1.0 + 0.05 * (time * 2.3).sin() + 0.03 * (time * 5.1).sin());
        let cloth = mast * along * Mat4::from_scale(Vec3::new(if full.abs() < 0.05 { 0.05 } else { full }, 1.0, self.sail.max(0.05))) * along.inverse();
        for (parts, to) in self.made.iter().zip([place, mast, cloth]) {
            out.extend(parts.iter().map(|o| Object { transform: to, ..o.clone() }));
        }
    }
}
