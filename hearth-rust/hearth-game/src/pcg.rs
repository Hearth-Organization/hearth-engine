//! Rule-based scatter (the PCG framework idea from Unreal Engine's public docs, our own build): a graph of rules on
//! an entity places things on terrain, along rails and in boxes: rail-side vegetation, fences, poles, buildings.
//! Sources make points (on the ground, along a track, in a box), filters keep some (slope, height, distance from a
//! track, noise, spacing), changes turn and size them, and outputs put a model or a shape at each point.
//!
//! The same graph and seed always give the same points, each with an id that stays put when other points come or go.
//! What a person does to the placed things by hand (moved, deleted) is kept as edits on top (`PcgGraph::edits`) and
//! applied every time the graph runs again, so tweaking a rule never undoes the hand work. Placed things aren't
//! saved with the level (they're made from the graph).

use std::collections::{HashMap, HashSet};

use glam::{Quat, Vec2, Vec3};
use hearth_world::{Entity, Transform, World};
use serde::{Deserialize, Serialize};

use crate::models::{BasicShape, ModelRef, Primitive};

/// One rule.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "rule")]
pub enum PcgRule {
    /// Points on the ground (the first terrain) across the graph's area, `per_100m2` for every 100 square metres.
    OnGround { per_100m2: f32 },
    /// Points along a track (the entity of that name), every `spacing` metres, `side` metres off it (on both sides
    /// when `both_sides`).
    AlongTrack { track: String, spacing: f32, side: f32, both_sides: bool },
    /// Points filling a box round the graph's entity (`half` metres each way), `per_100m3` for every 100 cubic metres.
    InBox { half: [f32; 3], per_100m3: f32 },
    /// Keeps points where the ground is gentler than `max_degrees`.
    Slope { max_degrees: f32 },
    /// Keeps points between two heights.
    Height { min: f32, max: f32 },
    /// Keeps points between `min` and `max` metres from a track (keep the trees off the line).
    NearTrack { track: String, min: f32, max: f32 },
    /// Keeps points where smooth noise (`size` metres across) is above `threshold` (0 to 1): clumps and clearings.
    Noise { size: f32, threshold: f32 },
    /// Drops points closer than `spacing` to one kept before them.
    Spacing { spacing: f32 },
    /// Turns (a random turn round the up axis), sizes (between `min_scale` and `max_scale`) and nudges (`jitter` metres)
    /// each point, and puts it on the ground when `on_ground`.
    Shape { yaw: bool, min_scale: f32, max_scale: f32, jitter: f32, on_ground: bool },
    /// All the points of its inputs.
    Merge,
    /// The first input's points further than `radius` from every point of the others.
    Without { radius: f32 },
    /// Puts a model file (or, with no file, a shape) at each point.
    Place { model: String, shape: Option<BasicShape>, color: [f32; 4] },
}

/// A rule in the graph: what it does, which rules feed it, and where it sits in the editor's view.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PcgNode {
    pub id: u32,
    pub rule: PcgRule,
    #[serde(default)]
    pub inputs: Vec<u32>,
    #[serde(default)]
    pub at: [f32; 2],
}

/// A change made by hand to a placed thing, kept on top of the graph.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum PcgEdit {
    /// Moved, turned or sized (its whole transform, relative to the graph's entity).
    Moved { id: u64, place: [f32; 3], turn: [f32; 4], size: [f32; 3] },
    /// Deleted.
    Removed { id: u64 },
}

/// The rules on an entity (saved in levels). Things are placed within `area` metres each way of it (across the
/// ground).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PcgGraph {
    pub seed: u32,
    pub area: [f32; 2],
    pub nodes: Vec<PcgNode>,
    pub edits: Vec<PcgEdit>,
    /// The most things it places (a safety limit; the laptop's Low halves densities instead: `density`).
    pub limit: usize,
    /// Every source's density times this: the quality setting (1 on a strong PC, 0.5 on the laptop).
    pub density: f32,
}

impl Default for PcgGraph {
    fn default() -> PcgGraph {
        PcgGraph { seed: 1, area: [64.0, 64.0], nodes: Vec::new(), edits: Vec::new(), limit: 20_000, density: 1.0 }
    }
}

/// A point: where, its turn round the up axis, its size, and an id that stays put.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PcgPoint {
    pub id: u64,
    pub at: Vec3,
    pub yaw: f32,
    pub scale: f32,
}

/// On the things a graph placed (not saved): which graph, and which point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PcgMade {
    pub graph: Entity,
    pub point: u64,
}

/// What the rules read from the world (the terrain, the tracks and where they are): placed again when it changes.
#[derive(Clone, Debug, PartialEq)]
pub struct PcgInputs {
    terrain: Option<crate::Terrain>,
    tracks: Vec<(crate::rails::Track, Option<Transform>)>,
}

/// What a graph placed last time: its rules (edits aside) and each point's transform as placed.
#[derive(Clone, Debug, Default)]
pub struct PcgBuilt {
    pub graph: Option<PcgGraph>,
    pub inputs: Option<PcgInputs>,
    pub placed: HashMap<u64, (Entity, Transform)>,
    /// What went wrong (a rule fed by a missing one), newest last.
    pub notes: Vec<String>,
}

fn mix(mut h: u64) -> u64 {
    h ^= h >> 33;
    h = h.wrapping_mul(0xff51_afd7_ed55_8ccd);
    h ^= h >> 33;
    h = h.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    h ^ (h >> 33)
}

/// A number from 0 to 1 that's always the same for the same seed and keys.
fn rand(seed: u32, a: u64, b: u64) -> f32 {
    (mix(mix(seed as u64 ^ a.wrapping_mul(0x9e37_79b9_7f4a_7c15)) ^ b) >> 40) as f32 / (1u64 << 24) as f32
}

fn smooth_noise(seed: u32, p: Vec2, size: f32) -> f32 {
    let q = p / size.max(0.01);
    let (i, f) = (q.floor(), q.fract());
    let corner = |x: f32, y: f32| rand(seed, (i.x + x) as i64 as u64, (i.y + y) as i64 as u64);
    let u = f * f * (Vec2::splat(3.0) - 2.0 * f);
    let a = corner(0.0, 0.0) + (corner(1.0, 0.0) - corner(0.0, 0.0)) * u.x;
    let b = corner(0.0, 1.0) + (corner(1.0, 1.0) - corner(0.0, 1.0)) * u.x;
    a + (b - a) * u.y
}

/// What the rules can ask of the world: the ground's height and slope, and tracks by name.
pub struct Ground {
    terrain: Option<(crate::Terrain, Vec3, Option<std::sync::Arc<crate::terrain::HeightPicture>>)>,
    tracks: HashMap<String, (crate::rails::TrackShape, glam::Mat4)>,
}

impl Ground {
    pub fn of(w: &World) -> Ground {
        let terrain = w.query::<crate::Terrain>().next().map(|(e, t)| {
            let at = crate::view::world_matrix(w, e).w_axis.truncate();
            let pic = w.get::<crate::terrain::TerrainPicture>(e).and_then(|p| p.picture.clone());
            (t.clone(), at, pic)
        });
        let tracks = w
            .query::<crate::rails::Track>()
            .filter_map(|(e, t)| w.get::<hearth_world::Name>(e).map(|n| (n.0.clone(), (crate::rails::TrackShape::new(t), crate::view::world_matrix(w, e)))))
            .collect();
        Ground { terrain, tracks }
    }

    /// The ground's height at a place (0 with no terrain).
    pub fn height(&self, x: f32, y: f32) -> f32 {
        match &self.terrain {
            Some((t, at, pic)) => t.ground_at(pic.as_deref(), x - at.x, y - at.y) + at.z,
            None => 0.0,
        }
    }

    /// How steep the ground is (degrees).
    pub fn slope(&self, x: f32, y: f32) -> f32 {
        let e = 0.5;
        let dx = (self.height(x + e, y) - self.height(x - e, y)) / (2.0 * e);
        let dy = (self.height(x, y + e) - self.height(x, y - e)) / (2.0 * e);
        (dx * dx + dy * dy).sqrt().atan().to_degrees()
    }

    /// Places along a track every `spacing` metres (world), with the way it runs.
    fn along(&self, name: &str, spacing: f32) -> Option<Vec<(Vec3, Vec3)>> {
        let (shape, m) = self.tracks.get(name)?;
        let n = (shape.length / spacing.max(0.1) as f64).floor() as usize;
        Some((0..=n).map(|k| {
            let d = k as f64 * spacing.max(0.1) as f64;
            let p = m.transform_point3(shape.at(d).as_vec3());
            let dir = m.transform_vector3(shape.direction(d).as_vec3()).normalize_or(Vec3::X);
            (p, dir)
        }).collect())
    }

    /// How far a place is from a track across the ground (sampled every metre; None: no such track).
    fn distance_to(&self, name: &str, p: Vec3) -> Option<f32> {
        let (shape, m) = self.tracks.get(name)?;
        let n = (shape.length.ceil() as usize).max(1);
        let mut best = f32::MAX;
        for k in 0..=n {
            let q = m.transform_point3(shape.at(k as f64).as_vec3());
            best = best.min((q.truncate() - p.truncate()).length());
        }
        Some(best)
    }
}

/// Every output's points, by the output's id, in a fixed order. Problems (a missing input, a missing track) are notes.
pub fn evaluate(g: &PcgGraph, centre: Vec3, ground: &Ground) -> (Vec<(u32, Vec<PcgPoint>)>, Vec<String>) {
    let mut notes = Vec::new();
    let mut done: HashMap<u32, Vec<PcgPoint>> = HashMap::new();
    let by_id: HashMap<u32, &PcgNode> = g.nodes.iter().map(|n| (n.id, n)).collect();
    let mut outputs = Vec::new();
    for n in &g.nodes {
        if matches!(n.rule, PcgRule::Place { .. }) {
            let pts = run(n.id, g, centre, ground, &by_id, &mut done, &mut notes, &mut HashSet::new());
            outputs.push((n.id, pts));
        }
    }
    (outputs, notes)
}

#[allow(clippy::too_many_arguments)]
fn run(id: u32, g: &PcgGraph, centre: Vec3, ground: &Ground, by_id: &HashMap<u32, &PcgNode>, done: &mut HashMap<u32, Vec<PcgPoint>>, notes: &mut Vec<String>, busy: &mut HashSet<u32>) -> Vec<PcgPoint> {
    if let Some(p) = done.get(&id) {
        return p.clone();
    }
    let Some(node) = by_id.get(&id).copied() else {
        notes.push(format!("a rule is fed by rule {id}, which isn't in the graph"));
        return Vec::new();
    };
    if !busy.insert(id) {
        notes.push(format!("rule {id} feeds itself round a circle, so it was left out"));
        return Vec::new();
    }
    let inputs: Vec<Vec<PcgPoint>> = node.inputs.iter().map(|&i| run(i, g, centre, ground, by_id, done, notes, busy)).collect();
    busy.remove(&id);
    let first = || inputs.first().cloned().unwrap_or_default();
    let seed = g.seed;
    let key = |k: u64| mix(((id as u64) << 40) ^ k ^ seed as u64);
    let density = g.density.max(0.0);
    let area = Vec2::from(g.area).max(Vec2::splat(0.5));
    let out: Vec<PcgPoint> = match &node.rule {
        PcgRule::OnGround { per_100m2 } => {
            // A jittered grid: one point a square, each nudged within its square (even, never clumped).
            let per = (per_100m2 * density).max(0.0);
            if per <= 0.0 {
                Vec::new()
            } else {
                let step = (100.0 / per).sqrt();
                let (nx, ny) = ((2.0 * area.x / step).ceil() as i64, (2.0 * area.y / step).ceil() as i64);
                let mut v = Vec::new();
                for j in 0..ny {
                    for i in 0..nx {
                        let k = key(((i as u64) << 32) ^ j as u64);
                        let x = centre.x - area.x + (i as f32 + rand(seed, k, 1)) * step;
                        let y = centre.y - area.y + (j as f32 + rand(seed, k, 2)) * step;
                        if (x - centre.x).abs() <= area.x && (y - centre.y).abs() <= area.y {
                            v.push(PcgPoint { id: k, at: Vec3::new(x, y, ground.height(x, y)), yaw: 0.0, scale: 1.0 });
                        }
                    }
                }
                v
            }
        }
        PcgRule::AlongTrack { track, spacing, side, both_sides } => match ground.along(track, *spacing / density.max(0.05)) {
            Some(places) => {
                let mut v = Vec::new();
                for (k, (p, dir)) in places.into_iter().enumerate() {
                    let left = Vec3::new(-dir.y, dir.x, 0.0).normalize_or(Vec3::Y);
                    let sides: &[f32] = if *both_sides { &[1.0, -1.0] } else { &[1.0] };
                    for (s, &sign) in sides.iter().enumerate() {
                        let q = p + left * *side * sign;
                        v.push(PcgPoint { id: key(((k as u64) << 1) | s as u64), at: Vec3::new(q.x, q.y, ground.height(q.x, q.y)), yaw: dir.y.atan2(dir.x), scale: 1.0 });
                    }
                }
                v
            }
            None => {
                notes.push(format!("there's no track named \"{track}\" for rule {id}"));
                Vec::new()
            }
        },
        PcgRule::InBox { half, per_100m3 } => {
            let h = Vec3::from(*half).max(Vec3::splat(0.1));
            let count = ((8.0 * h.x * h.y * h.z) / 100.0 * per_100m3 * density).round().max(0.0) as u64;
            (0..count.min(g.limit as u64)).map(|k| {
                let r = Vec3::new(rand(seed, key(k), 1), rand(seed, key(k), 2), rand(seed, key(k), 3)) * 2.0 - Vec3::ONE;
                PcgPoint { id: key(k), at: centre + r * h, yaw: 0.0, scale: 1.0 }
            }).collect()
        }
        PcgRule::Slope { max_degrees } => first().into_iter().filter(|p| ground.slope(p.at.x, p.at.y) <= *max_degrees).collect(),
        PcgRule::Height { min, max } => first().into_iter().filter(|p| p.at.z >= *min && p.at.z <= *max).collect(),
        PcgRule::NearTrack { track, min, max } => {
            let pts = first();
            if ground.tracks.contains_key(track) {
                pts.into_iter().filter(|p| ground.distance_to(track, p.at).is_some_and(|d| d >= *min && d <= *max)).collect()
            } else {
                notes.push(format!("there's no track named \"{track}\" for rule {id}"));
                pts
            }
        }
        PcgRule::Noise { size, threshold } => first().into_iter().filter(|p| smooth_noise(seed ^ id, p.at.truncate(), *size) >= *threshold).collect(),
        PcgRule::Spacing { spacing } => {
            // A grid of buckets: each point checks its neighbours' kept points only.
            let s = spacing.max(0.01);
            let mut kept: Vec<PcgPoint> = Vec::new();
            let mut buckets: HashMap<(i64, i64), Vec<Vec2>> = HashMap::new();
            for p in first() {
                let c = ((p.at.x / s).floor() as i64, (p.at.y / s).floor() as i64);
                let near = (-1..=1).any(|dx| (-1..=1).any(|dy| buckets.get(&(c.0 + dx, c.1 + dy)).is_some_and(|b| b.iter().any(|q| q.distance(p.at.truncate()) < s))));
                if !near {
                    buckets.entry(c).or_default().push(p.at.truncate());
                    kept.push(p);
                }
            }
            kept
        }
        PcgRule::Shape { yaw, min_scale, max_scale, jitter, on_ground } => first()
            .into_iter()
            .map(|p| {
                let r = |k: u64| rand(seed, p.id ^ key(0), k);
                let at = p.at + Vec3::new(r(4) * 2.0 - 1.0, r(5) * 2.0 - 1.0, 0.0) * *jitter;
                let z = if *on_ground { ground.height(at.x, at.y) } else { at.z };
                PcgPoint { id: p.id, at: Vec3::new(at.x, at.y, z), yaw: if *yaw { r(6) * std::f32::consts::TAU } else { p.yaw }, scale: min_scale + (max_scale - min_scale) * r(7) }
            })
            .collect(),
        PcgRule::Merge => inputs.iter().flatten().copied().collect(),
        PcgRule::Without { radius } => {
            let others: Vec<Vec3> = inputs.iter().skip(1).flatten().map(|p| p.at).collect();
            first().into_iter().filter(|p| others.iter().all(|q| q.truncate().distance(p.at.truncate()) > *radius)).collect()
        }
        PcgRule::Place { .. } => first(),
    };
    let mut out = out;
    out.truncate(g.limit);
    done.insert(id, out.clone());
    out
}

/// Turns a point into a transform relative to the graph's entity (`centre` is where that is).
fn place_of(p: &PcgPoint, centre: Vec3) -> Transform {
    Transform { translation: p.at - centre, rotation: Quat::from_rotation_z(p.yaw), scale: Vec3::splat(p.scale) }
}

/// Is this something a graph placed (not saved with the level)?
pub fn made_by_pcg(w: &World, e: Entity) -> bool {
    w.has::<PcgMade>(e) || w.get::<hearth_world::Parent>(e).is_some_and(|p| w.has::<PcgMade>(p.0))
}

/// Keeps what was done by hand to a graph's placed things as edits (moved, turned, sized, deleted).
pub fn keep_hand_edits(w: &mut World, graph: Entity) {
    let Some(built) = w.get::<PcgBuilt>(graph).cloned() else { return };
    let mut edits: Vec<PcgEdit> = Vec::new();
    for (&id, (e, was)) in &built.placed {
        if !w.is_alive(*e) || w.get::<PcgMade>(*e).is_none_or(|m| m.point != id) {
            edits.push(PcgEdit::Removed { id });
            continue;
        }
        let Some(now) = w.get::<Transform>(*e).copied() else { continue };
        if now != *was {
            edits.push(PcgEdit::Moved { id, place: now.translation.to_array(), turn: now.rotation.to_array(), size: now.scale.to_array() });
        }
    }
    if edits.is_empty() {
        return;
    }
    if let Some(g) = w.get_mut::<PcgGraph>(graph) {
        for e in edits {
            let id = match &e {
                PcgEdit::Moved { id, .. } | PcgEdit::Removed { id } => *id,
            };
            g.edits.retain(|x| !matches!(x, PcgEdit::Moved { id: i, .. } | PcgEdit::Removed { id: i } if *i == id));
            g.edits.push(e);
        }
    }
    // What's there now is what was placed (so the same change isn't kept twice).
    let now: Vec<(u64, Option<Transform>)> = built.placed.iter().map(|(&id, (e, _))| (id, if w.is_alive(*e) { w.get::<Transform>(*e).copied() } else { None })).collect();
    if let Some(b) = w.get_mut::<PcgBuilt>(graph) {
        for (id, t) in now {
            match t {
                Some(t) => {
                    if let Some(slot) = b.placed.get_mut(&id) {
                        slot.1 = t;
                    }
                }
                None => {
                    b.placed.remove(&id);
                }
            }
        }
    }
}

/// Places (again) what every graph whose rules or inputs changed makes, with the hand edits on top. Run with the
/// other builders (`models::resolve`); quick when nothing changed. Gives notes.
pub fn build(w: &mut World) -> Vec<String> {
    let mut notes = Vec::new();
    let graphs: Vec<Entity> = w.query::<PcgGraph>().map(|(e, _)| e).collect();
    if graphs.is_empty() {
        return notes;
    }
    let ground = Ground::of(w);
    // What the rules read from the world: the terrain and the tracks (rebuilt when they change).
    let inputs = PcgInputs { terrain: w.query::<crate::Terrain>().next().map(|(_, t)| t.clone()), tracks: w.query::<crate::rails::Track>().map(|(e, t)| (t.clone(), w.get::<Transform>(e).copied())).collect() };
    for e in graphs {
        keep_hand_edits(w, e);
        let Some(g) = w.get::<PcgGraph>(e).cloned() else { continue };
        let rules = PcgGraph { edits: Vec::new(), ..g.clone() };
        if w.get::<PcgBuilt>(e).is_some_and(|b| b.graph.as_ref() == Some(&rules) && b.inputs.as_ref() == Some(&inputs)) {
            continue;
        }
        // The old ones go.
        let old: Vec<Entity> = w.query::<PcgMade>().filter(|(_, m)| m.graph == e).map(|(x, _)| x).collect();
        for x in old {
            w.despawn(x);
        }
        let centre = crate::view::world_matrix(w, e).w_axis.truncate();
        let (outputs, said) = evaluate(&g, centre, &ground);
        let mut placed = HashMap::new();
        let removed: HashSet<u64> = g.edits.iter().filter_map(|x| if let PcgEdit::Removed { id } = x { Some(*id) } else { None }).collect();
        let moved: HashMap<u64, Transform> = g
            .edits
            .iter()
            .filter_map(|x| if let PcgEdit::Moved { id, place, turn, size } = x { Some((*id, Transform { translation: Vec3::from(*place), rotation: Quat::from_array(*turn), scale: Vec3::from(*size) })) } else { None })
            .collect();
        for (out, points) in outputs {
            let Some(PcgRule::Place { model, shape, color }) = g.nodes.iter().find(|n| n.id == out).map(|n| &n.rule) else { continue };
            for p in points {
                let id = mix(p.id ^ ((out as u64) << 48));
                if removed.contains(&id) {
                    continue;
                }
                let t = moved.get(&id).copied().unwrap_or_else(|| place_of(&p, centre));
                let x = w.spawn_named("Placed", t);
                if !model.is_empty() {
                    w.insert(x, ModelRef { file: model.clone() });
                } else {
                    w.insert(x, Primitive { color: *color, ..Primitive::new(shape.unwrap_or(BasicShape::Cube)) });
                }
                w.insert(x, PcgMade { graph: e, point: id });
                let _ = w.set_parent(x, Some(e));
                placed.insert(id, (x, t));
            }
        }
        notes.extend(said.iter().cloned());
        w.insert(e, PcgBuilt { graph: Some(rules), inputs: Some(inputs.clone()), placed, notes: said.clone() });
    }
    w.update_transforms();
    notes
}

impl PcgGraph {
    /// A new rule (its id the next free one), fed by `inputs`.
    pub fn add(&mut self, rule: PcgRule, inputs: &[u32]) -> u32 {
        let id = self.nodes.iter().map(|n| n.id + 1).max().unwrap_or(1);
        let at = [self.nodes.len() as f32 * 180.0, 0.0];
        self.nodes.push(PcgNode { id, rule, inputs: inputs.to_vec(), at });
        id
    }

    /// Rail-side scatter: trees on the ground away from the line, a fence and poles along it (Iron Horizon).
    pub fn rail_side(track: &str) -> PcgGraph {
        let mut g = PcgGraph { area: [150.0, 150.0], ..PcgGraph::default() };
        let ground = g.add(PcgRule::OnGround { per_100m2: 2.0 }, &[]);
        let gentle = g.add(PcgRule::Slope { max_degrees: 30.0 }, &[ground]);
        let off_line = g.add(PcgRule::NearTrack { track: track.into(), min: 8.0, max: 60.0 }, &[gentle]);
        let clumps = g.add(PcgRule::Noise { size: 25.0, threshold: 0.45 }, &[off_line]);
        let spaced = g.add(PcgRule::Spacing { spacing: 3.0 }, &[clumps]);
        let trees = g.add(PcgRule::Shape { yaw: true, min_scale: 0.8, max_scale: 1.4, jitter: 0.5, on_ground: true }, &[spaced]);
        g.add(PcgRule::Place { model: String::new(), shape: Some(BasicShape::Cone), color: [0.12, 0.35, 0.12, 1.0] }, &[trees]);
        let fence = g.add(PcgRule::AlongTrack { track: track.into(), spacing: 3.0, side: 4.0, both_sides: true }, &[]);
        g.add(PcgRule::Place { model: String::new(), shape: Some(BasicShape::Cube), color: [0.45, 0.32, 0.2, 1.0] }, &[fence]);
        let poles = g.add(PcgRule::AlongTrack { track: track.into(), spacing: 50.0, side: 6.0, both_sides: false }, &[]);
        g.add(PcgRule::Place { model: String::new(), shape: Some(BasicShape::Cylinder), color: [0.35, 0.3, 0.25, 1.0] }, &[poles]);
        g
    }
}
