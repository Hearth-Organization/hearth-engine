//! Track and the vehicles held to it (Iron Horizon): a `Track` is a smooth curve through points (Catmull-Rom, measured
//! by its length), and a `RailVehicle` is held to one at a distance along it, moved each fixed step by its forces
//! (traction, brakes, rolling resistance, the grade, air drag). Distance is kept in double precision, the steps are
//! fixed (60 a second) and the sums are done in the same order every time, so every machine gets the same train in
//! the same place (multiplayer); a car coupled behind another keeps its gap. Vehicles are moved bodies: they push
//! loose things out of the way.

use glam::{DVec3, Mat4, Quat, Vec3};
use hearth_world::{Entity, Time, Transform, World};
use serde::{Deserialize, Serialize};

/// A track: a smooth curve through its points (in the entity's own space, so moving the entity moves the track).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Track {
    pub points: Vec<[f64; 3]>,
    /// Joins its end to its start (a loop).
    pub closed: bool,
}

/// How far along the track each of these points is (worked out from the points; not saved).
#[derive(Clone, Debug, Default)]
pub struct TrackShape {
    points: Vec<DVec3>,
    /// (distance, segment, t) samples along it, for finding a place by distance.
    table: Vec<(f64, usize, f64)>,
    pub length: f64,
    closed: bool,
}

const SAMPLES: usize = 16;

impl TrackShape {
    pub fn new(t: &Track) -> TrackShape {
        let points: Vec<DVec3> = t.points.iter().map(|p| DVec3::from_array(*p)).collect();
        let mut s = TrackShape { points, table: Vec::new(), length: 0.0, closed: t.closed && t.points.len() > 2 };
        let segs = s.segments();
        let mut d = 0.0;
        let mut last = s.at_seg(0, 0.0);
        s.table.push((0.0, 0, 0.0));
        for seg in 0..segs {
            for k in 1..=SAMPLES {
                let t = k as f64 / SAMPLES as f64;
                let p = s.at_seg(seg, t);
                d += p.distance(last);
                last = p;
                s.table.push((d, seg, t));
            }
        }
        s.length = d;
        s
    }

    fn segments(&self) -> usize {
        match self.points.len() {
            0 | 1 => 0,
            n if self.closed => n,
            n => n - 1,
        }
    }

    fn point(&self, i: isize) -> DVec3 {
        let n = self.points.len() as isize;
        if n == 0 {
            return DVec3::ZERO;
        }
        if self.closed {
            self.points[i.rem_euclid(n) as usize]
        } else if i < 0 {
            // Past the ends: carried on the way the curve bends there (three points), else straight on (two), so a
            // curve keeps its radius right to its ends.
            if n >= 3 { self.points[0] * 3.0 - self.points[1] * 3.0 + self.points[2] } else { self.points[0] * 2.0 - self.points[1.min(n as usize - 1)] }
        } else if i >= n {
            let m = n as usize;
            if m >= 3 { self.points[m - 1] * 3.0 - self.points[m - 2] * 3.0 + self.points[m - 3] } else { self.points[m - 1] * 2.0 - self.points[m.saturating_sub(2)] }
        } else {
            self.points[i as usize]
        }
    }

    /// The curve within segment `seg` at `t` (0 to 1): Catmull-Rom, through every point.
    fn at_seg(&self, seg: usize, t: f64) -> DVec3 {
        if self.points.len() < 2 {
            return self.points.first().copied().unwrap_or(DVec3::ZERO);
        }
        let i = seg as isize;
        let (p0, p1, p2, p3) = (self.point(i - 1), self.point(i), self.point(i + 1), self.point(i + 2));
        let (t2, t3) = (t * t, t * t * t);
        (p1 * 2.0 + (p2 - p0) * t + (p0 * 2.0 - p1 * 5.0 + p2 * 4.0 - p3) * t2 + (p1 * 3.0 - p0 - p2 * 3.0 + p3) * t3) * 0.5
    }

    /// The place `d` metres along (in the track's own space), clamped to its ends (or wrapped round a loop).
    pub fn at(&self, d: f64) -> DVec3 {
        let (seg, t) = self.find(d);
        self.at_seg(seg, t)
    }

    /// Which way it runs `d` metres along (unit length).
    pub fn direction(&self, d: f64) -> DVec3 {
        let a = self.at(d - 0.25);
        let b = self.at(d + 0.25);
        let v = b - a;
        if v.length_squared() < 1e-12 { DVec3::X } else { v.normalize() }
    }

    fn find(&self, d: f64) -> (usize, f64) {
        if self.table.len() < 2 || self.length <= 0.0 {
            return (0, 0.0);
        }
        let d = if self.closed { d.rem_euclid(self.length) } else { d.clamp(0.0, self.length) };
        let k = self.table.partition_point(|e| e.0 < d).clamp(1, self.table.len() - 1);
        let (d0, s0, t0) = self.table[k - 1];
        let (d1, s1, t1) = self.table[k];
        let f = if d1 > d0 { (d - d0) / (d1 - d0) } else { 0.0 };
        // the samples either side may be in different segments (t1 = 1 at a segment's end)
        if s0 == s1 { (s0, t0 + (t1 - t0) * f) } else { (s1, t1 * f) }
    }

    pub fn closed(&self) -> bool {
        self.closed
    }
}

/// A vehicle held to a track: a locomotive, a car, a handcar.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RailVehicle {
    /// The track's entity, by name.
    pub track: String,
    /// Metres along the track (double precision: exact 50 miles out).
    pub distance: f64,
    /// Metres a second along the track (backwards below 0).
    pub speed: f64,
    /// Kilograms.
    pub mass: f64,
    /// Pulling force now (newtons; below 0 pushes backwards): the throttle.
    pub traction: f64,
    /// Brake force now (newtons, always against the way it moves; never pushes it backwards).
    pub brake: f64,
    /// Rolling resistance (a share of its weight: steel on steel about 0.002).
    pub rolling: f64,
    /// Air drag: newtons at 1 m/s (grows with the square of the speed).
    pub drag: f64,
    /// Coupled behind this vehicle (by name), this many metres back along the track: it follows it exactly.
    pub coupled_to: String,
    pub gap: f64,
    /// Faces backwards along the track.
    pub reversed: bool,
}

impl Default for RailVehicle {
    fn default() -> RailVehicle {
        RailVehicle { track: String::new(), distance: 0.0, speed: 0.0, mass: 50_000.0, traction: 0.0, brake: 0.0, rolling: 0.002, drag: 6.0, coupled_to: String::new(), gap: 15.0, reversed: false }
    }
}

pub const G: f64 = 9.80665;

/// One fixed step of a free vehicle's speed: forces in, speed out (the same sums in the same order everywhere).
pub fn next_speed(v: &RailVehicle, grade: f64, dt: f64) -> f64 {
    let m = v.mass.max(1.0);
    // Along the track: pulling, the grade (uphill holds it back), then what only slows it.
    let pull = v.traction - m * G * grade;
    let mut speed = v.speed + pull / m * dt;
    let slowing = (v.brake.max(0.0) + v.rolling.max(0.0) * m * G + v.drag.max(0.0) * speed * speed) / m * dt;
    // Slowing forces stop it; they never push it back the other way.
    speed = if speed > 0.0 { (speed - slowing).max(0.0) } else { (speed + slowing).min(0.0) };
    speed
}

/// The shapes of the tracks in the world (rebuilt when a track changes; a world resource).
#[derive(Default)]
pub struct Tracks {
    shapes: std::collections::HashMap<Entity, (Track, TrackShape)>,
}

impl Tracks {
    fn get(&mut self, e: Entity, t: &Track) -> &TrackShape {
        let fresh = self.shapes.get(&e).map(|(old, _)| old != t).unwrap_or(true);
        if fresh {
            self.shapes.insert(e, (t.clone(), TrackShape::new(t)));
        }
        &self.shapes[&e].1
    }
}

/// The fixed-step system (Game::new adds it): free vehicles by their forces, then coupled ones behind theirs, each
/// placed on its track facing along it, Z up.
pub fn system(w: &mut World) {
    let dt = w.resource::<Time>().map(|t| t.delta as f64).unwrap_or(0.0);
    let mut tracks = w.remove_resource::<Tracks>().unwrap_or_default();
    // In a fixed order (by entity), so every machine does the same.
    let mut list: Vec<(Entity, RailVehicle)> = w.query::<RailVehicle>().map(|(e, v)| (e, v.clone())).collect();
    list.sort_by_key(|(e, _)| (e.index, e.generation));
    let mut placed: std::collections::HashMap<String, f64> = std::collections::HashMap::new();
    let names: std::collections::HashMap<Entity, String> = list.iter().filter_map(|(e, _)| w.get::<hearth_world::Name>(*e).map(|n| (*e, n.0.clone()))).collect();
    // Free ones first, then coupled ones (a chain is followed link by link, at most as long as the train).
    let mut todo: Vec<(Entity, RailVehicle)> = Vec::new();
    for (e, mut v) in list {
        let Some(te) = w.find(&v.track) else { continue };
        let Some(track) = w.get::<Track>(te).cloned() else { continue };
        let shape = tracks.get(te, &track).clone();
        if !v.coupled_to.is_empty() {
            todo.push((e, v));
            continue;
        }
        let grade = shape.direction(v.distance).z;
        v.speed = next_speed(&v, grade, dt);
        v.distance += v.speed * dt;
        if !shape.closed() {
            // The buffers at the ends.
            if v.distance <= 0.0 || v.distance >= shape.length {
                v.distance = v.distance.clamp(0.0, shape.length);
                v.speed = 0.0;
            }
        }
        if let Some(n) = names.get(&e) {
            placed.insert(n.clone(), v.distance);
        }
        put(w, e, te, &shape, &v);
    }
    for _ in 0..todo.len() {
        let mut left = Vec::new();
        for (e, mut v) in std::mem::take(&mut todo) {
            match placed.get(&v.coupled_to) {
                Some(&lead) => {
                    let Some(te) = w.find(&v.track) else { continue };
                    let Some(track) = w.get::<Track>(te).cloned() else { continue };
                    let shape = tracks.get(te, &track).clone();
                    let before = v.distance;
                    v.distance = lead - v.gap;
                    v.speed = if dt > 0.0 { (v.distance - before) / dt } else { 0.0 };
                    if let Some(n) = names.get(&e) {
                        placed.insert(n.clone(), v.distance);
                    }
                    put(w, e, te, &shape, &v);
                }
                None => left.push((e, v)),
            }
        }
        if left.is_empty() {
            break;
        }
        todo = left;
    }
    w.insert_resource(tracks);
}

fn put(w: &mut World, e: Entity, te: Entity, shape: &TrackShape, v: &RailVehicle) {
    let m = crate::view::world_matrix(w, te);
    let local = shape.at(v.distance);
    let mut dir = shape.direction(v.distance);
    if v.reversed {
        dir = -dir;
    }
    let at = m.transform_point3(local.as_vec3());
    let forward = m.transform_vector3(dir.as_vec3()).normalize_or(Vec3::X);
    // Facing along the track (its +X), Z up, pitched with the grade.
    let side = Vec3::Z.cross(forward).normalize_or(Vec3::Y);
    let up = forward.cross(side).normalize_or(Vec3::Z);
    let rotation = Quat::from_mat4(&Mat4::from_cols(forward.extend(0.0), side.extend(0.0), up.extend(0.0), glam::Vec4::W));
    if let Some(t) = w.get_mut::<Transform>(e) {
        t.translation = at;
        t.rotation = rotation;
    }
    if let Some(r) = w.get_mut::<RailVehicle>(e) {
        r.distance = v.distance;
        r.speed = v.speed;
    }
}

/// A mesh bent along a curve (track, a road, a fence, a wire): the mesh runs along its +X (`piece` metres long), its Y
/// across and Z up; copies of it are laid end to end from `from` to `to` metres along the shape, each bent to follow
/// it, with the normals turned to match. One mesh for the whole stretch (draw it at the track's entity).
pub fn bend_along(piece: &hearth_render::MeshData, length: f32, shape: &TrackShape, from: f64, to: f64) -> hearth_render::MeshData {
    let mut out = hearth_render::MeshData::default();
    let length = length.max(0.01) as f64;
    let (lo_x, hi_x) = piece.vertices.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v.pos[0]), b.max(v.pos[0])));
    let span = ((hi_x - lo_x) as f64).max(1e-6);
    let to = to.min(shape.length).max(from);
    let count = ((to - from) / length).ceil().max(1.0) as usize;
    for k in 0..count {
        let start = from + k as f64 * length;
        let base = out.vertices.len() as u32;
        for v in &piece.vertices {
            // Along: where this corner falls in the piece, scaled so the copies meet end to end.
            let d = (start + (v.pos[0] - lo_x) as f64 / span * length).min(to);
            let at = shape.at(d);
            let fwd = shape.direction(d);
            let side = DVec3::Z.cross(fwd).try_normalize().unwrap_or(DVec3::Y);
            let up = fwd.cross(side).normalize();
            let p = at + side * v.pos[1] as f64 + up * v.pos[2] as f64;
            let n = (fwd * v.normal[0] as f64 + side * v.normal[1] as f64 + up * v.normal[2] as f64).normalize_or_zero();
            out.vertices.push(hearth_render::Vertex { pos: p.as_vec3().to_array(), normal: n.as_vec3().to_array(), uv: [v.uv[0] + k as f32, v.uv[1]] });
        }
        out.indices.extend(piece.indices.iter().map(|i| i + base));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rail_piece_bends_along_a_curve_end_to_end() {
        // A quarter circle of radius 200 m (a mainline curve), and a 10 m piece of "rail" 1.4 m wide.
        let q = Track { points: (0..=8).map(|k| { let a = k as f64 / 8.0 * std::f64::consts::FRAC_PI_2; [200.0 * a.cos(), 200.0 * a.sin(), 0.0] }).collect(), closed: false };
        let shape = TrackShape::new(&q);
        let mut piece = hearth_render::shapes::cube();
        for v in &mut piece.vertices {
            v.pos = [v.pos[0] * 10.0 + 5.0, v.pos[1] * 1.4, v.pos[2] * 0.2];
        }
        let bent = bend_along(&piece, 10.0, &shape, 0.0, shape.length);
        let copies = (shape.length / 10.0).ceil() as usize;
        assert_eq!(bent.vertices.len(), piece.vertices.len() * copies);
        assert_eq!(bent.indices.len(), piece.indices.len() * copies);
        // Every corner stays within its half width of the curve (radius 200), none cut across it.
        let half = piece.vertices.iter().map(|v| v.pos[1].abs()).fold(0.0f32, f32::max) as f64;
        for v in &bent.vertices {
            let r = (v.pos[0] as f64).hypot(v.pos[1] as f64);
            assert!((r - 200.0).abs() < half + 0.05, "off the curve: r = {r} (half width {half})");
        }
        assert!(bent.indices.iter().all(|i| (*i as usize) < bent.vertices.len()));
    }

    fn line() -> Track {
        Track { points: vec![[0.0, 0.0, 0.0], [500.0, 0.0, 0.0], [1000.0, 0.0, 0.0]], closed: false }
    }

    #[test]
    fn a_track_is_measured_and_passes_through_its_points() {
        let s = TrackShape::new(&line());
        assert!((s.length - 1000.0).abs() < 0.01, "{}", s.length);
        assert!(s.at(500.0).distance(DVec3::new(500.0, 0.0, 0.0)) < 0.01);
        assert!(s.at(-5.0).distance(DVec3::ZERO) < 1e-6, "clamped to its start");
        assert!((s.direction(250.0) - DVec3::X).length() < 1e-6);
        // A curve: a quarter circle of radius 100 through 5 points is about 157 m long.
        let q = Track { points: (0..=4).map(|k| { let a = k as f64 / 4.0 * std::f64::consts::FRAC_PI_2; [100.0 * a.cos(), 100.0 * a.sin(), 0.0] }).collect(), closed: false };
        let qs = TrackShape::new(&q);
        assert!((qs.length - 157.08).abs() < 1.0, "{}", qs.length);
        let mid = qs.at(qs.length / 2.0);
        assert!((mid.length() - 100.0).abs() < 0.5, "stays on the curve: {mid}");
        // A loop wraps.
        let ring = Track { points: (0..8).map(|k| { let a = k as f64 / 8.0 * std::f64::consts::TAU; [50.0 * a.cos(), 50.0 * a.sin(), 0.0] }).collect(), closed: true };
        let rs = TrackShape::new(&ring);
        assert!(rs.at(rs.length + 10.0).distance(rs.at(10.0)) < 1e-6);
    }

    #[test]
    fn forces_speed_it_up_brakes_stop_it_and_never_push_it_back() {
        let mut v = RailVehicle { mass: 100_000.0, traction: 200_000.0, drag: 0.0, rolling: 0.0, ..RailVehicle::default() };
        v.speed = next_speed(&v, 0.0, 1.0);
        assert!((v.speed - 2.0).abs() < 1e-9, "F = m a: {}", v.speed);
        // Uphill at 2%: pulls back by m g 0.02.
        let up = next_speed(&RailVehicle { traction: 0.0, speed: 10.0, ..v.clone() }, 0.02, 1.0);
        assert!((up - (10.0 - G * 0.02)).abs() < 1e-9);
        // Brakes: stop, never reverse.
        let stopped = next_speed(&RailVehicle { traction: 0.0, brake: 1.0e9, speed: 3.0, ..v.clone() }, 0.0, 1.0);
        assert_eq!(stopped, 0.0);
        let back = next_speed(&RailVehicle { traction: 0.0, brake: 1.0e9, speed: -3.0, ..v }, 0.0, 1.0);
        assert_eq!(back, 0.0);
    }
}
