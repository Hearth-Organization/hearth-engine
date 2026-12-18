//! Hit boxes and hurt boxes. A hit box is the part of an attack that hurts (a sword's blade, a fist, a fireball);
//! it's only on while its animation window (`hit`) is open. A hurt box is where a fighter can be hurt (body, head,
//! the weak spot on a boss), each with how much more (or less) it takes. Each swing hits each fighter once, on its
//! best hurt box (a head shot beats a body hit), and a fast swing is swept between frames so it can't pass through
//! someone. Guns use `raycast` (a shot that hits the first hurt box along its line).

use std::collections::{BTreeMap, HashSet};

use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

use crate::ActorId;

/// A shape, in its own space: capsules stand along their Z (up) axis.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    Sphere { radius: f32 },
    Capsule { radius: f32, half_height: f32 },
    Box { half: Vec3 },
}

impl Default for Shape {
    fn default() -> Shape {
        Shape::Sphere { radius: 0.3 }
    }
}

impl Shape {
    /// A sphere that holds it all.
    pub fn bounding_radius(&self) -> f32 {
        match *self {
            Shape::Sphere { radius } => radius,
            Shape::Capsule { radius, half_height } => radius + half_height,
            Shape::Box { half } => half.length(),
        }
    }

    /// Its smallest size across (how far it may move between checks without skipping something).
    pub fn thinnest(&self) -> f32 {
        match *self {
            Shape::Sphere { radius } | Shape::Capsule { radius, .. } => radius * 2.0,
            Shape::Box { half } => half.min_element() * 2.0,
        }
    }
}

/// A shape placed on a fighter or a weapon: where it sits from its owner (or the owner's bone).
#[derive(Clone, Copy, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Volume {
    pub shape: Shape,
    pub offset: Vec3,
    pub rotation: Quat,
}

impl Volume {
    pub fn new(shape: Shape, offset: Vec3) -> Volume {
        Volume { shape, offset, rotation: Quat::IDENTITY }
    }

    /// Where it is in the world, for an owner at `position` turned by `rotation`.
    pub fn place(&self, position: Vec3, rotation: Quat) -> Placed {
        Placed { shape: self.shape, center: position + rotation * self.offset, rotation: (rotation * self.rotation).normalize() }
    }
}

/// A shape in the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub shape: Shape,
    pub center: Vec3,
    pub rotation: Quat,
}

fn closest_on_segment(a: Vec3, b: Vec3, p: Vec3) -> Vec3 {
    let ab = b - a;
    let l2 = ab.length_squared();
    if l2 < 1e-12 {
        return a;
    }
    a + ab * ((p - a).dot(ab) / l2).clamp(0.0, 1.0)
}

/// The nearest points of two segments (Ericson, Real-Time Collision Detection, 5.1.9).
fn segment_segment(p1: Vec3, q1: Vec3, p2: Vec3, q2: Vec3) -> (Vec3, Vec3) {
    let d1 = q1 - p1;
    let d2 = q2 - p2;
    let r = p1 - p2;
    let a = d1.length_squared();
    let e = d2.length_squared();
    let f = d2.dot(r);
    if a < 1e-12 && e < 1e-12 {
        return (p1, p2);
    }
    let (s, t);
    if a < 1e-12 {
        s = 0.0;
        t = (f / e).clamp(0.0, 1.0);
    } else {
        let c = d1.dot(r);
        if e < 1e-12 {
            t = 0.0;
            s = (-c / a).clamp(0.0, 1.0);
        } else {
            let b = d1.dot(d2);
            let denom = a * e - b * b;
            let mut s0 = if denom > 1e-12 { ((b * f - c * e) / denom).clamp(0.0, 1.0) } else { 0.0 };
            let mut t0 = (b * s0 + f) / e;
            if t0 < 0.0 {
                t0 = 0.0;
                s0 = (-c / a).clamp(0.0, 1.0);
            } else if t0 > 1.0 {
                t0 = 1.0;
                s0 = ((b - c) / a).clamp(0.0, 1.0);
            }
            s = s0;
            t = t0;
        }
    }
    (p1 + d1 * s, p2 + d2 * t)
}

/// Whether a segment (in a box's own space) crosses the box (slab test).
fn segment_hits_box(a: Vec3, b: Vec3, half: Vec3) -> bool {
    let d = b - a;
    let (mut t0, mut t1) = (0.0f32, 1.0f32);
    for k in 0..3 {
        if d[k].abs() < 1e-9 {
            if a[k] < -half[k] || a[k] > half[k] {
                return false;
            }
        } else {
            let inv = 1.0 / d[k];
            let (mut ta, mut tb) = ((-half[k] - a[k]) * inv, (half[k] - a[k]) * inv);
            if ta > tb {
                std::mem::swap(&mut ta, &mut tb);
            }
            t0 = t0.max(ta);
            t1 = t1.min(tb);
            if t0 > t1 {
                return false;
            }
        }
    }
    true
}

/// The smallest of a convex function on [lo, hi] (golden-section search).
fn convex_min(mut lo: f32, mut hi: f32, f: impl Fn(f32) -> f32) -> (f32, f32) {
    const G: f32 = 0.618_034;
    let mut x1 = hi - G * (hi - lo);
    let mut x2 = lo + G * (hi - lo);
    let (mut f1, mut f2) = (f(x1), f(x2));
    for _ in 0..48 {
        if f1 <= f2 {
            hi = x2;
            x2 = x1;
            f2 = f1;
            x1 = hi - G * (hi - lo);
            f1 = f(x1);
        } else {
            lo = x1;
            x1 = x2;
            f1 = f2;
            x2 = lo + G * (hi - lo);
            f2 = f(x2);
        }
    }
    let mut best = ((lo + hi) * 0.5, f((lo + hi) * 0.5));
    for t in [lo, hi] {
        let v = f(t);
        if v < best.1 {
            best = (t, v);
        }
    }
    best
}

impl Placed {
    /// A sphere's or capsule's middle line (a sphere's is a point).
    fn spine(&self) -> (Vec3, Vec3) {
        match self.shape {
            Shape::Capsule { half_height, .. } => {
                let up = self.rotation * Vec3::Z * half_height;
                (self.center - up, self.center + up)
            }
            _ => (self.center, self.center),
        }
    }

    fn round(&self) -> Option<f32> {
        match self.shape {
            Shape::Sphere { radius } | Shape::Capsule { radius, .. } => Some(radius),
            Shape::Box { .. } => None,
        }
    }

    /// The nearest point of it to `p` (`p` itself when inside).
    pub fn closest_point(&self, p: Vec3) -> Vec3 {
        match self.shape {
            Shape::Box { half } => {
                let local = self.rotation.inverse() * (p - self.center);
                self.center + self.rotation * local.clamp(-half, half)
            }
            _ => {
                let (a, b) = self.spine();
                let q = closest_on_segment(a, b, p);
                q + (p - q).clamp_length_max(self.round().unwrap_or(0.0))
            }
        }
    }

    /// How far `p` is from it (0 inside).
    pub fn distance_to(&self, p: Vec3) -> f32 {
        (p - self.closest_point(p)).length()
    }

    /// Whether two shapes touch.
    pub fn overlaps(&self, other: &Placed) -> bool {
        if (self.center - other.center).length() > self.shape.bounding_radius() + other.shape.bounding_radius() {
            return false;
        }
        match (self.round(), other.round()) {
            (Some(ra), Some(rb)) => {
                let (a0, a1) = self.spine();
                let (b0, b1) = other.spine();
                let (p, q) = segment_segment(a0, a1, b0, b1);
                (p - q).length() <= ra + rb
            }
            (Some(r), None) => other.segment_distance(self.spine(), r),
            (None, Some(r)) => self.segment_distance(other.spine(), r),
            (None, None) => self.boxes_overlap(other),
        }
    }

    /// For a box: whether a segment comes within `r` of it.
    fn segment_distance(&self, (a, b): (Vec3, Vec3), r: f32) -> bool {
        let Shape::Box { half } = self.shape else { return false };
        let inv = self.rotation.inverse();
        let (la, lb) = (inv * (a - self.center), inv * (b - self.center));
        if segment_hits_box(la, lb, half) {
            return true;
        }
        let d = |t: f32| {
            let p = la.lerp(lb, t);
            (p - p.clamp(-half, half)).length()
        };
        convex_min(0.0, 1.0, d).1 <= r
    }

    /// Two boxes, by the separating axis test (15 axes).
    fn boxes_overlap(&self, other: &Placed) -> bool {
        let (Shape::Box { half: ha }, Shape::Box { half: hb }) = (self.shape, other.shape) else { return false };
        let ax = [self.rotation * Vec3::X, self.rotation * Vec3::Y, self.rotation * Vec3::Z];
        let bx = [other.rotation * Vec3::X, other.rotation * Vec3::Y, other.rotation * Vec3::Z];
        let t = other.center - self.center;
        let mut axes: Vec<Vec3> = ax.iter().chain(bx.iter()).copied().collect();
        for a in &ax {
            for b in &bx {
                let c = a.cross(*b);
                if c.length_squared() > 1e-8 {
                    axes.push(c.normalize());
                }
            }
        }
        axes.iter().all(|l| {
            let ra = ha.x * ax[0].dot(*l).abs() + ha.y * ax[1].dot(*l).abs() + ha.z * ax[2].dot(*l).abs();
            let rb = hb.x * bx[0].dot(*l).abs() + hb.y * bx[1].dot(*l).abs() + hb.z * bx[2].dot(*l).abs();
            t.dot(*l).abs() <= ra + rb
        })
    }

    /// Where a ray from `origin` along `dir` (of length 1) first touches it, within `max` (None: it misses).
    pub fn ray(&self, origin: Vec3, dir: Vec3, max: f32) -> Option<f32> {
        let d = |t: f32| self.distance_to(origin + dir * t);
        if d(0.0) <= 1e-4 {
            return Some(0.0);
        }
        let (t_min, closest) = convex_min(0.0, max, d);
        if closest > 1e-3 {
            return None;
        }
        // The first touch is before the nearest point: halve the gap until it's found.
        let (mut lo, mut hi) = (0.0, t_min);
        for _ in 0..40 {
            let mid = (lo + hi) * 0.5;
            if d(mid) <= 1e-4 {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        Some(hi)
    }

    /// Between two placings (`t` from 0 to 1).
    pub fn lerp(&self, to: &Placed, t: f32) -> Placed {
        Placed { shape: self.shape, center: self.center.lerp(to.center, t), rotation: self.rotation.slerp(to.rotation, t) }
    }

    /// Whether it touched `other` anywhere on its way from `from` to here (enough steps that it can't skip past).
    pub fn swept_overlaps(&self, from: &Placed, other: &Placed) -> bool {
        let travel = (self.center - from.center).length() + self.rotation.angle_between(from.rotation) * self.shape.bounding_radius();
        let thin = (self.shape.thinnest().min(other.shape.thinnest()) * 0.5).max(0.01);
        let steps = ((travel / thin).ceil() as usize).clamp(1, 32);
        (0..=steps).any(|k| from.lerp(self, k as f32 / steps as f32).overlaps(other))
    }
}

/// An attack's hit box this frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Hitbox {
    pub attacker: ActorId,
    /// 0: on no team (hits everyone).
    pub team: u32,
    /// Which swing (each swing hits each fighter once).
    pub swing: u64,
    pub ability: String,
    pub shape: Placed,
    /// Where it was the frame before (swept from there).
    pub previous: Option<Placed>,
}

/// Where a fighter can be hurt.
#[derive(Clone, Debug, PartialEq)]
pub struct Hurtbox {
    pub owner: ActorId,
    pub team: u32,
    /// `body`, `head`, `weak spot`.
    pub part: String,
    /// How much more it takes (2 = double).
    pub multiplier: f32,
    pub shape: Placed,
}

/// A hit that landed.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub attacker: ActorId,
    pub target: ActorId,
    pub swing: u64,
    pub ability: String,
    pub part: String,
    pub multiplier: f32,
    /// Where (on the hurt box, nearest the hit box).
    pub point: Vec3,
}

/// Which swings have already hit whom.
#[derive(Clone, Debug, Default)]
pub struct HitMemory {
    seen: HashSet<(u64, ActorId)>,
}

impl HitMemory {
    pub fn has_hit(&self, swing: u64, target: ActorId) -> bool {
        self.seen.contains(&(swing, target))
    }

    /// Forgets a swing that's over.
    pub fn forget(&mut self, swing: u64) {
        self.seen.retain(|(s, _)| *s != swing);
    }

    pub fn len(&self) -> usize {
        self.seen.len()
    }

    pub fn is_empty(&self) -> bool {
        self.seen.is_empty()
    }
}

fn hostile(a_team: u32, b_team: u32, friendly_fire: bool) -> bool {
    friendly_fire || a_team == 0 || b_team == 0 || a_team != b_team
}

/// The hits this frame: each swing hits each fighter at most once, on its best hurt box.
pub fn resolve(hitboxes: &[Hitbox], hurtboxes: &[Hurtbox], memory: &mut HitMemory, friendly_fire: bool) -> Vec<Hit> {
    let mut best: BTreeMap<(u64, ActorId), Hit> = BTreeMap::new();
    for h in hitboxes {
        for u in hurtboxes {
            if u.owner == h.attacker || !hostile(h.team, u.team, friendly_fire) || memory.has_hit(h.swing, u.owner) {
                continue;
            }
            let touched = match &h.previous {
                Some(prev) => h.shape.swept_overlaps(prev, &u.shape),
                None => h.shape.overlaps(&u.shape),
            };
            if !touched {
                continue;
            }
            let hit = Hit { attacker: h.attacker, target: u.owner, swing: h.swing, ability: h.ability.clone(), part: u.part.clone(), multiplier: u.multiplier, point: u.shape.closest_point(h.shape.center) };
            match best.get(&(h.swing, u.owner)) {
                Some(b) if b.multiplier >= hit.multiplier => {}
                _ => {
                    best.insert((h.swing, u.owner), hit);
                }
            }
        }
    }
    for k in best.keys() {
        memory.seen.insert(*k);
    }
    best.into_values().collect()
}

/// A shot: the first hurt box along the line (not the shooter's own, nor its team's unless `friendly_fire`).
/// Returns the hurt box's index and how far along.
pub fn raycast(origin: Vec3, dir: Vec3, max: f32, shooter: ActorId, team: u32, hurtboxes: &[Hurtbox], friendly_fire: bool) -> Option<(usize, f32)> {
    let dir = dir.normalize_or_zero();
    if dir == Vec3::ZERO {
        return None;
    }
    let mut out: Option<(usize, f32)> = None;
    for (k, u) in hurtboxes.iter().enumerate() {
        if u.owner == shooter || !hostile(team, u.team, friendly_fire) {
            continue;
        }
        // Far off the line: skip the search.
        let to = u.shape.center - origin;
        let along = to.dot(dir).clamp(0.0, max);
        if (to - dir * along).length() > u.shape.shape.bounding_radius() + 1e-3 {
            continue;
        }
        if let Some(t) = u.shape.ray(origin, dir, max) {
            if out.is_none_or(|(_, best)| t < best) {
                out = Some((k, t));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(shape: Shape, x: f32, y: f32, z: f32) -> Placed {
        Placed { shape, center: Vec3::new(x, y, z), rotation: Quat::IDENTITY }
    }

    #[test]
    fn shapes_touch_where_they_should() {
        let s = Shape::Sphere { radius: 0.5 };
        let c = Shape::Capsule { radius: 0.3, half_height: 0.6 };
        let b = Shape::Box { half: Vec3::new(0.5, 0.5, 0.5) };
        assert!(at(s, 0.0, 0.0, 0.0).overlaps(&at(s, 0.99, 0.0, 0.0)));
        assert!(!at(s, 0.0, 0.0, 0.0).overlaps(&at(s, 1.01, 0.0, 0.0)));
        // A standing capsule: touched along its height, not above it.
        assert!(at(c, 0.0, 0.0, 0.0).overlaps(&at(s, 0.79, 0.0, 0.5)));
        assert!(!at(c, 0.0, 0.0, 0.0).overlaps(&at(s, 0.0, 0.0, 1.45)));
        // Box and sphere: on a face, and off a corner (the corner is farther than the face).
        assert!(at(b, 0.0, 0.0, 0.0).overlaps(&at(s, 0.99, 0.0, 0.0)));
        assert!(!at(b, 0.0, 0.0, 0.0).overlaps(&at(s, 0.9, 0.9, 0.0)), "off the corner by 0.07");
        // Box and capsule lying through it; box and capsule beside it.
        let lying = Placed { shape: c, center: Vec3::new(0.0, 0.0, 0.0), rotation: Quat::from_rotation_y(std::f32::consts::FRAC_PI_2) };
        assert!(at(b, 0.0, 0.0, 0.0).overlaps(&lying));
        assert!(!at(b, 0.0, 2.0, 0.0).overlaps(&lying));
        // Two boxes, one turned 45° so its corner reaches.
        let turned = Placed { shape: b, center: Vec3::new(1.15, 0.0, 0.0), rotation: Quat::from_rotation_z(std::f32::consts::FRAC_PI_4) };
        assert!(at(b, 0.0, 0.0, 0.0).overlaps(&turned), "the turned box's corner reaches 1.15 - 0.707");
        let far = Placed { center: Vec3::new(1.3, 0.0, 0.0), ..turned };
        assert!(!at(b, 0.0, 0.0, 0.0).overlaps(&far));
    }

    #[test]
    fn rays_find_the_first_touch() {
        let s = at(Shape::Sphere { radius: 1.0 }, 5.0, 0.0, 0.0);
        let t = s.ray(Vec3::ZERO, Vec3::X, 100.0).unwrap();
        assert!((t - 4.0).abs() < 1e-3, "{t}");
        assert!(s.ray(Vec3::ZERO, Vec3::Y, 100.0).is_none());
        assert!(s.ray(Vec3::ZERO, Vec3::X, 3.0).is_none(), "too short");
        let b = at(Shape::Box { half: Vec3::splat(0.5) }, 0.0, 3.0, 0.0);
        let t = b.ray(Vec3::ZERO, Vec3::Y, 10.0).unwrap();
        assert!((t - 2.5).abs() < 1e-3, "{t}");
        let c = at(Shape::Capsule { radius: 0.25, half_height: 1.0 }, 0.0, 0.0, 10.0);
        let t = c.ray(Vec3::ZERO, Vec3::Z, 20.0).unwrap();
        assert!((t - 8.75).abs() < 1e-3, "capsule's bottom cap: {t}");
    }

    #[test]
    fn a_fast_swing_is_swept_and_hits_once() {
        let blade = Shape::Capsule { radius: 0.05, half_height: 0.4 };
        let body = Hurtbox { owner: 2, team: 2, part: "body".into(), multiplier: 1.0, shape: at(Shape::Capsule { radius: 0.3, half_height: 0.6 }, 0.0, 1.0, 0.0) };
        let head = Hurtbox { owner: 2, team: 2, part: "head".into(), multiplier: 2.0, shape: at(Shape::Sphere { radius: 0.15 }, 0.0, 1.0, 0.85) };
        // The blade jumps from one side of the body to the other in one frame (2 m).
        let from = at(blade, -1.0, 1.0, 0.5);
        let to = at(blade, 1.0, 1.0, 0.5);
        let swing = Hitbox { attacker: 1, team: 1, swing: 7, ability: "Slash".into(), shape: to, previous: Some(from) };
        let mut mem = HitMemory::default();
        let hits = resolve(std::slice::from_ref(&swing), &[body.clone(), head.clone()], &mut mem, false);
        assert_eq!(hits.len(), 1, "swept through the body: {hits:?}");
        assert_eq!(hits[0].part, "head", "the blade's top passes the head too, and the head counts more");
        let again = resolve(std::slice::from_ref(&swing), &[body.clone(), head], &mut mem, false);
        assert!(again.is_empty(), "the same swing doesn't hit twice");
        // Not swept: it misses.
        let teleport = Hitbox { previous: None, swing: 8, ..swing.clone() };
        assert!(resolve(&[teleport], std::slice::from_ref(&body), &mut mem, false).is_empty());
        // A team mate isn't hit unless friendly fire is on.
        let mate = Hurtbox { owner: 3, team: 1, ..body };
        let slash = Hitbox { swing: 9, previous: None, shape: at(blade, 0.0, 1.0, 0.0), ..swing };
        assert!(resolve(std::slice::from_ref(&slash), std::slice::from_ref(&mate), &mut mem, false).is_empty());
        assert_eq!(resolve(&[slash], &[mate], &mut mem, true).len(), 1);
    }

    #[test]
    fn a_shot_hits_the_nearest_target_not_the_shooter() {
        let hurt = |owner, x| Hurtbox { owner, team: owner as u32, part: "body".into(), multiplier: 1.0, shape: at(Shape::Capsule { radius: 0.3, half_height: 0.6 }, x, 0.0, 0.0) };
        let list = [hurt(1, 0.0), hurt(2, 10.0), hurt(3, 5.0)];
        let (k, t) = raycast(Vec3::ZERO, Vec3::X, 100.0, 1, 1, &list, false).unwrap();
        assert_eq!(list[k].owner, 3);
        assert!((t - 4.7).abs() < 1e-3, "{t}");
        assert!(raycast(Vec3::ZERO, Vec3::Y, 100.0, 1, 1, &list, false).is_none());
    }
}
