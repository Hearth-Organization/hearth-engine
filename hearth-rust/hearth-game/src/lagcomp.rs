//! Lag compensation for hits: the host remembers where every shared thing with a body shape was over the last
//! second, and a player's shot is checked against where things were when that player saw them (their view is a
//! little behind the host's), not where they are now. So a shot that hit on the player's screen hits on the host,
//! however far away the player is, up to `Host::max_rewind`.
//!
//! Shapes rewound: balls, boxes and capsules (what characters and moving things use); level geometry doesn't move,
//! so it isn't remembered.

use std::collections::VecDeque;

use glam::{Quat, Vec3};
use hearth_physics::ShapeKind;
use hearth_world::Entity;

/// Where things were at one moment.
#[derive(Clone, Debug, PartialEq)]
pub struct Moment {
    /// Host seconds.
    pub time: f64,
    pub places: Vec<(Entity, Vec3, Quat)>,
}

/// The last second or so of where things were.
#[derive(Clone, Debug)]
pub struct History {
    moments: VecDeque<Moment>,
    /// Seconds kept.
    pub keep: f64,
}

impl Default for History {
    fn default() -> History {
        History { moments: VecDeque::new(), keep: 1.0 }
    }
}

impl History {
    /// Remembers where things are now (moments older than `keep` are let go).
    pub fn record(&mut self, time: f64, places: Vec<(Entity, Vec3, Quat)>) {
        if self.moments.back().is_some_and(|m| m.time >= time) {
            self.moments.pop_back();
        }
        self.moments.push_back(Moment { time, places });
        while self.moments.front().is_some_and(|m| m.time < time - self.keep) {
            self.moments.pop_front();
        }
    }

    pub fn oldest(&self) -> Option<f64> {
        self.moments.front().map(|m| m.time)
    }

    pub fn newest(&self) -> Option<f64> {
        self.moments.back().map(|m| m.time)
    }

    pub fn len(&self) -> usize {
        self.moments.len()
    }

    pub fn is_empty(&self) -> bool {
        self.moments.is_empty()
    }

    /// Where things were at `time`, between the two moments around it (the oldest or newest when outside them).
    pub fn at(&self, time: f64) -> Vec<(Entity, Vec3, Quat)> {
        let (Some(first), Some(last)) = (self.moments.front(), self.moments.back()) else { return Vec::new() };
        if time <= first.time {
            return first.places.clone();
        }
        if time >= last.time {
            return last.places.clone();
        }
        let k = self.moments.iter().position(|m| m.time > time).unwrap_or(self.moments.len() - 1).max(1);
        let (a, b) = (&self.moments[k - 1], &self.moments[k]);
        let f = ((time - a.time) / (b.time - a.time).max(1e-9)) as f32;
        a.places
            .iter()
            .map(|(e, p, q)| match b.places.iter().find(|x| x.0 == *e) {
                Some((_, p2, q2)) => (*e, p.lerp(*p2, f), q.slerp(*q2, f)),
                None => (*e, *p, *q),
            })
            .collect()
    }
}

fn ray_sphere(o: Vec3, d: Vec3, c: Vec3, r: f32) -> Option<f32> {
    let m = o - c;
    let b = m.dot(d);
    let cc = m.dot(m) - r * r;
    if cc > 0.0 && b > 0.0 {
        return None;
    }
    let disc = b * b - cc;
    if disc < 0.0 {
        return None;
    }
    Some((-b - disc.sqrt()).max(0.0))
}

fn ray_capsule(o: Vec3, d: Vec3, h: f32, r: f32) -> Option<f32> {
    let mut best = [ray_sphere(o, d, Vec3::new(0.0, 0.0, h), r), ray_sphere(o, d, Vec3::new(0.0, 0.0, -h), r)].into_iter().flatten().fold(f32::INFINITY, f32::min);
    let a = d.x * d.x + d.y * d.y;
    let c = o.x * o.x + o.y * o.y - r * r;
    if c <= 0.0 && o.z.abs() <= h {
        return Some(0.0);
    }
    if a > 1e-12 {
        let b = o.x * d.x + o.y * d.y;
        let disc = b * b - a * c;
        if disc >= 0.0 {
            let t = (-b - disc.sqrt()) / a;
            if t >= 0.0 && (o.z + t * d.z).abs() <= h {
                best = best.min(t);
            }
        }
    }
    best.is_finite().then_some(best)
}

fn ray_box(o: Vec3, d: Vec3, half: Vec3) -> Option<f32> {
    let (mut t0, mut t1) = (0.0f32, f32::INFINITY);
    for k in 0..3 {
        if d[k].abs() < 1e-9 {
            if o[k] < -half[k] || o[k] > half[k] {
                return None;
            }
        } else {
            let inv = 1.0 / d[k];
            let (mut a, mut b) = ((-half[k] - o[k]) * inv, (half[k] - o[k]) * inv);
            if a > b {
                std::mem::swap(&mut a, &mut b);
            }
            t0 = t0.max(a);
            t1 = t1.min(b);
            if t0 > t1 {
                return None;
            }
        }
    }
    Some(t0)
}

/// Where a ray (from `o`, along `d` of length 1) first meets a shape placed at `at`, turned by `turn` and sized by
/// `scale`, within `max`. Balls, boxes and capsules (cylinders and cones as capsules); others give None.
pub fn ray_shape(kind: &ShapeKind, scale: Vec3, at: Vec3, turn: Quat, o: Vec3, d: Vec3, max: f32) -> Option<f32> {
    let inv = turn.inverse();
    let (lo, ld) = (inv * (o - at), inv * d);
    let t = match kind {
        ShapeKind::Ball { radius } => ray_sphere(lo, ld, Vec3::ZERO, radius * scale.max_element()),
        ShapeKind::Box { half } => ray_box(lo, ld, *half * scale),
        ShapeKind::Capsule { half_height, radius } | ShapeKind::Cylinder { half_height, radius } | ShapeKind::Cone { half_height, radius } => ray_capsule(lo, ld, half_height * scale.z, radius * scale.x.max(scale.y)),
        _ => None,
    }?;
    (t <= max).then_some(t)
}

/// The first thing a ray meets among `places` (each with its shape and scale from `shape_of`), leaving out
/// `ignore`: the thing and how far along.
pub fn first_hit(places: &[(Entity, Vec3, Quat)], shape_of: impl Fn(Entity) -> Option<(ShapeKind, Vec3)>, o: Vec3, d: Vec3, max: f32, ignore: &[Entity]) -> Option<(Entity, f32)> {
    let d = d.normalize_or_zero();
    if d == Vec3::ZERO {
        return None;
    }
    let mut best: Option<(Entity, f32)> = None;
    for (e, at, turn) in places {
        if ignore.contains(e) {
            continue;
        }
        let Some((kind, scale)) = shape_of(*e) else { continue };
        if let Some(t) = ray_shape(&kind, scale, *at, *turn, o, d, max) {
            if best.is_none_or(|(_, b)| t < b) {
                best = Some((*e, t));
            }
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ent(i: u32) -> Entity {
        Entity { index: i, generation: 0 }
    }

    #[test]
    fn rays_meet_balls_boxes_and_capsules() {
        let o = Vec3::ZERO;
        assert!((ray_shape(&ShapeKind::Ball { radius: 1.0 }, Vec3::ONE, Vec3::new(5.0, 0.0, 0.0), Quat::IDENTITY, o, Vec3::X, 100.0).unwrap() - 4.0).abs() < 1e-4);
        assert!((ray_shape(&ShapeKind::Box { half: Vec3::splat(0.5) }, Vec3::new(2.0, 1.0, 1.0), Vec3::new(5.0, 0.0, 0.0), Quat::IDENTITY, o, Vec3::X, 100.0).unwrap() - 4.0).abs() < 1e-4, "scaled box");
        let cap = ShapeKind::Capsule { half_height: 0.6, radius: 0.3 };
        assert!((ray_shape(&cap, Vec3::ONE, Vec3::new(5.0, 0.0, 0.0), Quat::IDENTITY, o, Vec3::X, 100.0).unwrap() - 4.7).abs() < 1e-4, "its side");
        assert!((ray_shape(&cap, Vec3::ONE, Vec3::new(0.0, 0.0, 5.0), Quat::IDENTITY, o, Vec3::Z, 100.0).unwrap() - 4.1).abs() < 1e-4, "its end");
        assert!(ray_shape(&cap, Vec3::ONE, Vec3::new(5.0, 0.0, 1.0), Quat::IDENTITY, o, Vec3::X, 100.0).is_none(), "over its top");
        let lying = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        assert!(ray_shape(&cap, Vec3::ONE, Vec3::new(5.0, 0.0, 0.5), lying, o, Vec3::X, 100.0).is_none(), "lying down, it's lower");
        assert!(ray_shape(&ShapeKind::Ball { radius: 1.0 }, Vec3::ONE, Vec3::new(5.0, 0.0, 0.0), Quat::IDENTITY, o, Vec3::X, 3.0).is_none(), "out of range");
    }

    #[test]
    fn a_shot_is_checked_where_things_were() {
        // A runner crossing in front at 5 m/s, recorded 60 times a second.
        let mut h = History::default();
        for k in 0..=120 {
            let t = k as f64 / 60.0;
            h.record(t, vec![(ent(1), Vec3::new(-5.0 + 5.0 * t as f32, 10.0, 0.0), Quat::IDENTITY)]);
        }
        assert!(h.oldest().unwrap() >= 1.0 - 1e-9, "only the last second is kept");
        let shape = |_| Some((ShapeKind::Capsule { half_height: 0.6, radius: 0.3 }, Vec3::ONE));
        // At 2 s the runner is at x 5; the player saw them at x 4 (0.2 s ago) and fired straight at that.
        let dir = Vec3::new(4.0, 10.0, 0.0).normalize();
        let now = h.at(2.0);
        assert!(first_hit(&now, shape, Vec3::ZERO, dir, 50.0, &[]).is_none(), "without rewinding it misses");
        let then = h.at(1.8);
        assert!((then[0].1.x - 4.0).abs() < 1e-3, "{:?}", then[0].1);
        let (e, t) = first_hit(&then, shape, Vec3::ZERO, dir, 50.0, &[]).expect("rewound, it hits");
        assert_eq!(e, ent(1));
        assert!(t > 10.0 && t < 11.0, "{t}");
        assert!(first_hit(&then, shape, Vec3::ZERO, dir, 50.0, &[ent(1)]).is_none(), "the shooter's own is left out");
        // Between two moments: half way.
        let mid = h.at(1.5 + 0.5 / 60.0);
        assert!((mid[0].1.x - (2.5 + 2.5 / 60.0)).abs() < 1e-3);
    }
}
