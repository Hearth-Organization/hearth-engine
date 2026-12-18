//! Animated crowds (UE's Mass crowds and 5.8's Collections-style switch, our own way): a town's people or a horde,
//! each walking its own way along the flow fields (`hearth-rts`), drawn by how far they are from the camera:
//!
//! - **Full**: the nearest few are whole characters (entities with an `Animator`, IK, everything), picked up from
//!   exactly where their crowd copy was in its clip, so the switch can't be seen.
//! - **Baked**: further out, copies of one mesh playing clips baked into a picture on the card (`hearth_render::crowd`):
//!   thousands for the cost of one draw, each at its own moment and speed.
//! - **Impostor**: far away, flat cards turned to the camera showing the character drawn from the nearest side, in
//!   step with its walk (`bake_impostors`).
//! - **Hidden**: beyond that.
//!
//! How far each reaches, and how many full characters at most, come from `CrowdQuality` (Low for the i3-N305
//! laptop, High for the RTX PC, Off draws none).

use std::collections::HashMap;

use glam::{Mat4, Quat, Vec2, Vec3};
use hearth_assets::{AnimationAsset, ModelFile, Property};
use hearth_render::crowd::{crowd_place, impostor_place, BakedFrames, BAKE_FPS};
use hearth_render::{BakedAnimId, Camera, CrowdDraw, Instanced, InstancesId, Material, MeshData, MeshId, Renderer, Scene, Vertex};
use hearth_rts::flow::FlowField;
use hearth_rts::{Grid, Pos};
use hearth_world::{Entity, Transform, World};
use serde::{Deserialize, Serialize};

use crate::animation::{sample_pose, Pose};
use crate::models::Uploaded;
use crate::Animator;

/// How a crowd copy is drawn this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Tier {
    Full,
    Baked,
    Impostor,
    Hidden,
}

/// The crowd setting (Settings › Graphics › Crowds).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum CrowdQuality {
    /// No crowd drawn at all.
    Off,
    /// The i3-N305 laptop: few full characters, impostors early.
    #[default]
    Low,
    /// The RTX PC: many full characters, baked copies far out.
    High,
}

/// How far each way of drawing reaches (metres from the camera) and how many full characters at most.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CrowdLod {
    pub full_within: f32,
    pub max_full: usize,
    pub baked_within: f32,
    pub impostor_within: f32,
    /// Sides the impostors are drawn from, and poses of the walk for each.
    pub impostor_views: u32,
    pub impostor_poses: u32,
    /// Pixels a side of each impostor picture.
    pub impostor_px: u32,
}

impl CrowdLod {
    pub fn for_quality(q: CrowdQuality) -> CrowdLod {
        match q {
            CrowdQuality::Off => CrowdLod { full_within: 0.0, max_full: 0, baked_within: 0.0, impostor_within: 0.0, impostor_views: 1, impostor_poses: 1, impostor_px: 16 },
            CrowdQuality::Low => CrowdLod { full_within: 6.0, max_full: 4, baked_within: 25.0, impostor_within: 80.0, impostor_views: 8, impostor_poses: 4, impostor_px: 64 },
            CrowdQuality::High => CrowdLod { full_within: 15.0, max_full: 24, baked_within: 70.0, impostor_within: 250.0, impostor_views: 16, impostor_poses: 8, impostor_px: 128 },
        }
    }

    /// The tier for a copy this far away, knowing its last one (a copy keeps its tier a little past the line, so
    /// one standing on it doesn't flicker between the two), not counting the full-character limit.
    pub fn tier(&self, distance: f32, was: Tier) -> Tier {
        const KEEP: f32 = 1.12;
        let reach = |line: f32, t: Tier| if was == t || (t == Tier::Baked && was == Tier::Full) || (t == Tier::Impostor && was != Tier::Hidden) { line * KEEP } else { line };
        if distance < reach(self.full_within, Tier::Full) {
            Tier::Full
        } else if distance < reach(self.baked_within, Tier::Baked) {
            Tier::Baked
        } else if distance < reach(self.impostor_within, Tier::Impostor) {
            Tier::Impostor
        } else {
            Tier::Hidden
        }
    }
}

/// One person in a crowd.
#[derive(Clone, Debug, PartialEq)]
pub struct CrowdAgent {
    /// Where they stand on the ground (metres; the map's x and y).
    pub pos: Vec2,
    pub vel: Vec2,
    /// Which way they face: 0 is toward -y (a model's front, as imported), turning anticlockwise.
    pub heading: f32,
    /// The baked clip they play, how fast, and from when (`hearth_render::crowd::crowd_place`).
    pub clip: usize,
    pub speed: f32,
    pub start: f32,
    pub tier: Tier,
    /// Their whole character while they're `Full`.
    pub full: Option<Entity>,
}

impl CrowdAgent {
    /// Seconds into their clip at time `now`.
    pub fn phase(&self, now: f32, clip_length: f32) -> f32 {
        let t = now * self.speed + self.start;
        if clip_length > 0.0 { t.rem_euclid(clip_length) } else { 0.0 }
    }

    /// Plays at a new speed from now on without a jump in the clip.
    pub fn retime(&mut self, now: f32, speed: f32) {
        let speed = speed.clamp(0.0, hearth_render::crowd::MAX_SPEED);
        self.start += now * (self.speed - speed);
        self.speed = speed;
    }

    /// Their place on the ground, turned their way.
    pub fn place(&self, height: f32) -> Mat4 {
        Mat4::from_rotation_translation(Quat::from_rotation_z(self.heading), self.pos.extend(height))
    }
}

/// Which way to face to walk along `v`.
pub fn heading_of(v: Vec2) -> f32 {
    v.x.atan2(-v.y)
}

/// A crowd: its people, how they walk, and how they're drawn.
#[derive(Clone, Debug)]
pub struct Crowd {
    pub agents: Vec<CrowdAgent>,
    pub lod: CrowdLod,
    /// Fastest walk (m/s), and the speed the walk clip was made at (its speed is scaled to match).
    pub max_speed: f32,
    pub clip_speed: f32,
    /// How close two people get before they step apart (metres).
    pub radius: f32,
    /// The baked clips for walking and standing (`BakedFrames` numbers) and their lengths in seconds.
    pub walk: usize,
    pub idle: usize,
    pub lengths: Vec<f32>,
}

impl Crowd {
    /// `count` people spread over the walkable cells of `grid` (the same every time for a seed), standing.
    pub fn scatter(grid: &Grid, count: usize, seed: u64, frames: &BakedFrames, walk: &str, idle: &str, lod: CrowdLod) -> Result<Crowd, String> {
        let walk = frames.clips.iter().position(|c| c.name.eq_ignore_ascii_case(walk)).ok_or_else(|| format!("the crowd has no baked clip called {walk:?}"))?;
        let idle = frames.clips.iter().position(|c| c.name.eq_ignore_ascii_case(idle)).unwrap_or(walk);
        let mut rng = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let mut next = move || {
            rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((rng >> 33) as f32) / (1u64 << 31) as f32
        };
        let (w, h) = (grid.width, grid.height);
        let mut agents = Vec::with_capacity(count);
        let mut tries = 0;
        while agents.len() < count && tries < count * 50 + 100 {
            tries += 1;
            let p = Pos::new(next() * w as f32 * grid.cell_size, next() * h as f32 * grid.cell_size);
            if !grid.walkable(grid.cell_of(p)) {
                continue;
            }
            agents.push(CrowdAgent { pos: Vec2::new(p.x, p.y), vel: Vec2::ZERO, heading: next() * std::f32::consts::TAU, clip: idle, speed: 1.0, start: next() * 3.0, tier: Tier::Hidden, full: None });
        }
        if agents.len() < count {
            return Err(format!("only room for {} of the {count} people on the walkable ground", agents.len()));
        }
        let lengths = frames.clips.iter().map(|c| c.frames as f32 / BAKE_FPS).collect();
        Ok(Crowd { agents, lod, max_speed: 1.4, clip_speed: 1.4, radius: 0.45, walk, idle, lengths })
    }

    /// One step of walking along `flow` toward its goal: each person heads the way the field says, steps out of
    /// their neighbours' way, never into a wall, turns smoothly, and plays the walk (at a speed that matches their
    /// feet) or stands when they've arrived.
    pub fn step(&mut self, grid: &Grid, flow: &FlowField, now: f32, dt: f32) {
        if dt <= 0.0 {
            return;
        }
        let cell = (self.radius * 2.0).max(0.1);
        let key = |p: Vec2| ((p.x / cell).floor() as i32, (p.y / cell).floor() as i32);
        let mut buckets: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
        for (i, a) in self.agents.iter().enumerate() {
            buckets.entry(key(a.pos)).or_default().push(i);
        }
        let goal = grid.centre(flow.goal);
        let goal = Vec2::new(goal.x, goal.y);
        // Everyone heading for one spot stands round it: within this, they stop pressing in.
        let arrive = (grid.cell_size * 1.5).max(self.radius * 1.1 * (self.agents.len() as f32).sqrt());
        let positions: Vec<Vec2> = self.agents.iter().map(|a| a.pos).collect();
        for (i, a) in self.agents.iter_mut().enumerate() {
            let d = flow.direction(grid, Pos::new(a.pos.x, a.pos.y));
            let mut want = Vec2::new(d.x, d.y) * self.max_speed;
            let to_goal = a.pos.distance(goal);
            if to_goal < arrive {
                want *= ((to_goal - arrive * 0.8) / (arrive * 0.2)).clamp(0.0, 1.0);
            }
            // Step apart from neighbours closer than two radii.
            let (kx, ky) = key(a.pos);
            let mut push = Vec2::ZERO;
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for &j in buckets.get(&(kx + dx, ky + dy)).map(|v| v.as_slice()).unwrap_or(&[]) {
                        if j == i {
                            continue;
                        }
                        let off = a.pos - positions[j];
                        let dist = off.length();
                        if dist < self.radius * 2.0 {
                            let away = if dist > 1e-4 { off / dist } else { Vec2::new(((i * 7 + j) % 5) as f32 - 2.0, 1.0).normalize() };
                            push += away * (self.radius * 2.0 - dist) / (self.radius * 2.0);
                        }
                    }
                }
            }
            want += push * self.max_speed * 1.5;
            let steer = (dt * 6.0).min(1.0);
            a.vel = a.vel.lerp(want, steer).clamp_length_max(self.max_speed);
            // Never into a wall: slide along it.
            let try_at = |p: Vec2| grid.walkable(grid.cell_of(Pos::new(p.x, p.y)));
            let moved = a.pos + a.vel * dt;
            if try_at(moved) {
                a.pos = moved;
            } else if try_at(Vec2::new(moved.x, a.pos.y)) {
                a.pos.x = moved.x;
                a.vel.y = 0.0;
            } else if try_at(Vec2::new(a.pos.x, moved.y)) {
                a.pos.y = moved.y;
                a.vel.x = 0.0;
            } else {
                a.vel = Vec2::ZERO;
            }
            let speed = a.vel.length();
            if speed > 0.05 {
                let target = heading_of(a.vel);
                let turn = (target - a.heading + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
                a.heading += turn * (dt * 8.0).min(1.0);
            }
            // Walk (feet matching the ground) or stand.
            let walking = speed > 0.2;
            let clip = if walking { self.walk } else { self.idle };
            if clip != a.clip {
                a.clip = clip;
                a.start = -now * a.speed + (i % 7) as f32 * 0.13;
            }
            let play = if walking { (speed / self.clip_speed.max(0.01)).clamp(0.5, 2.5) } else { 1.0 };
            if (play - a.speed).abs() > 0.02 {
                a.retime(now, play);
            }
        }
    }

    /// Picks each person's tier from the camera at `eye`: the nearest within reach become full characters (at most
    /// `max_full`), then baked copies, impostors, hidden. Gives how many are in each (full, baked, impostor).
    pub fn assign_tiers(&mut self, eye: Vec3) -> (usize, usize, usize) {
        let eye2 = eye.truncate();
        let mut order: Vec<(f32, usize)> = self.agents.iter().enumerate().map(|(i, a)| (a.pos.distance(eye2).hypot(eye.z), i)).collect();
        order.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut counts = (0, 0, 0);
        for (d, i) in order {
            let a = &mut self.agents[i];
            let mut t = self.lod.tier(d, a.tier);
            if t == Tier::Full && counts.0 >= self.lod.max_full {
                t = Tier::Baked;
            }
            match t {
                Tier::Full => counts.0 += 1,
                Tier::Baked => counts.1 += 1,
                Tier::Impostor => counts.2 += 1,
                Tier::Hidden => {}
            }
            a.tier = t;
        }
        counts
    }
}

/// Every node's place in the file (no upright turn) for a pose (what the clip doesn't say stays at rest).
pub fn node_globals(file: &ModelFile, pose: &Pose) -> Vec<Mat4> {
    let mut out = vec![Mat4::IDENTITY; file.nodes.len()];
    let mut todo: Vec<(usize, Mat4, u32)> = file.roots.iter().map(|&n| (n, Mat4::IDENTITY, 0)).collect();
    while let Some((n, parent, depth)) = todo.pop() {
        let Some(node) = file.nodes.get(n) else { continue };
        if depth > 128 {
            continue;
        }
        let p = pose.get(&n).copied().unwrap_or_default();
        let local = Mat4::from_scale_rotation_translation(p.s.unwrap_or(node.scale), p.r.unwrap_or(node.rotation), p.t.unwrap_or(node.translation));
        out[n] = parent * local;
        todo.extend(node.children.iter().map(|&c| (c, out[n], depth + 1)));
    }
    out
}

/// Bakes clips of a skinned mesh (the node `mesh_node`, bent by skeleton `skin`) at `BAKE_FPS`: each frame, each
/// bone from the mesh at rest to the pose, seen from the mesh (what a character's bones are when it's drawn).
/// `in_place`: the skeleton's top bone keeps its first frame's place across the ground (the crowd walks it).
pub fn bake(file: &ModelFile, skin: usize, mesh_node: usize, clips: &[&AnimationAsset], in_place: bool) -> Result<BakedFrames, String> {
    let s = file.skins.get(skin).ok_or_else(|| format!("the model has no skeleton {skin}"))?;
    if s.joints.is_empty() {
        return Err("the skeleton has no bones".into());
    }
    let mut parent = vec![None; file.nodes.len()];
    for (i, n) in file.nodes.iter().enumerate() {
        for &c in &n.children {
            if let Some(p) = parent.get_mut(c) {
                *p = Some(i);
            }
        }
    }
    let top = s.joints.iter().copied().find(|j| parent[*j].is_none_or(|p| !s.joints.contains(&p))).unwrap_or(s.joints[0]);
    let mut out = BakedFrames::new(s.joints.len());
    for clip in clips {
        let n = ((clip.length * BAKE_FPS).round() as usize).max(1);
        let mut first_t: Option<Vec3> = None;
        let mut frames = Vec::with_capacity(n);
        for f in 0..n {
            let mut pose = sample_pose(clip, f as f32 / BAKE_FPS);
            if in_place && clip.channels.iter().any(|c| c.node == top && c.property == Property::Translation) {
                if let Some(t) = pose.get_mut(&top).and_then(|p| p.t.as_mut()) {
                    let f0 = *first_t.get_or_insert(*t);
                    // glTF is Y-up: keep the height, hold the ground-plane place.
                    *t = Vec3::new(f0.x, t.y, f0.z);
                }
            }
            let g = node_globals(file, &pose);
            let into_mesh = g.get(mesh_node).copied().unwrap_or(Mat4::IDENTITY).inverse();
            frames.push(s.joints.iter().zip(&s.inverse_bind).map(|(&j, ibm)| into_mesh * g[j] * *ibm).collect());
        }
        out.push_clip(&clip.name, frames)?;
    }
    Ok(out)
}

/// A simple walk for a VRM-style humanoid (the anime characters from hearth-charmaker, or any model whose
/// `humanoid` names its legs and arms): legs and arms swinging, a second a stride pair, made here so a crowd can
/// walk before it has motion-captured clips. Also "Idle": arms down, a slow sway.
pub fn humanoid_walk_and_idle(file: &ModelFile) -> Vec<AnimationAsset> {
    let bone = |n: &str| file.humanoid.iter().find(|(k, _)| k == n).map(|(_, i)| *i);
    let rest = |i: usize| file.nodes[i].rotation;
    let key = |node: usize, f: &dyn Fn(f32) -> Quat| {
        let times: Vec<f32> = (0..=16).map(|k| k as f32 / 16.0).collect();
        let values = times.iter().map(|&t| (rest(node) * f(t)).to_array()).collect();
        hearth_assets::Channel { node, property: Property::Rotation, times, values, step: false }
    };
    let tau = std::f32::consts::TAU;
    let mut walk = Vec::new();
    let mut idle = Vec::new();
    for (name, side) in [("leftUpperLeg", 1.0f32), ("rightUpperLeg", -1.0)] {
        if let Some(i) = bone(name) {
            walk.push(key(i, &|t: f32| Quat::from_rotation_x(side * 0.45 * (t * tau).sin())));
        }
    }
    for (name, side) in [("leftLowerLeg", 1.0f32), ("rightLowerLeg", -1.0)] {
        if let Some(i) = bone(name) {
            walk.push(key(i, &|t: f32| Quat::from_rotation_x(0.55 * (0.5 + 0.5 * (t * tau + side * 1.6).sin()))));
        }
    }
    for (name, side) in [("leftUpperArm", 1.0f32), ("rightUpperArm", -1.0)] {
        if let Some(i) = bone(name) {
            walk.push(key(i, &|t: f32| Quat::from_rotation_x(-side * 0.4 * (t * tau).sin()) * Quat::from_rotation_z(-side * 1.2)));
            idle.push(key(i, &|t: f32| Quat::from_rotation_z(-side * (1.25 + 0.03 * (t * tau).sin()))));
        }
    }
    if let Some(i) = bone("spine") {
        idle.push(key(i, &|t: f32| Quat::from_rotation_z(0.03 * (t * tau).sin())));
    }
    vec![AnimationAsset { name: "Walk".into(), length: 1.0, channels: walk }, AnimationAsset { name: "Idle".into(), length: 1.0, channels: idle }]
}

/// The pictures of a character from round about, for far impostors: `views` sides by `poses` moments of a clip,
/// `px` pixels a side each, in one atlas (rgba, `views` across and `poses` down; see-through where there's no
/// character). Drawn by the game's own renderer (its picture size), with the crowd's baked clip.
pub struct ImpostorAtlas {
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub cols: u32,
    pub rows: u32,
    /// How tall and wide the card is (metres): the character's height with a little room.
    pub size: f32,
}

/// Draws the impostor atlas (see `ImpostorAtlas`): the character (its skinned parts, baked as `anim`) on its own,
/// from `views` sides, at `poses` moments of `clip`, `height` metres tall.
#[allow(clippy::too_many_arguments)]
pub fn bake_impostors(r: &mut Renderer, parts: &[(MeshId, Material, Mat4)], anim: BakedAnimId, frames: &BakedFrames, clip: usize, views: u32, poses: u32, px: u32, height: f32) -> Result<ImpostorAtlas, String> {
    let (views, poses, px) = (views.max(1), poses.max(1), px.clamp(8, 512));
    let c = frames.clips.get(clip).ok_or("the impostors' clip isn't baked")?;
    let size = height * 1.15;
    let fov = 30.0f32;
    let distance = size * 0.5 / (fov.to_radians() * 0.5).tan();
    let mut scene = Scene { ambient: [0.55; 3], shadows: false, ray_tracing: false, clear: [0.0, 0.0, 0.0, 1.0], ..Scene::default() };
    scene.sun = Some(hearth_render::Sun { direction: Vec3::new(0.3, 0.5, -1.0).normalize(), color: [1.0; 3], intensity: 1.4 });
    scene.post = hearth_render::Post { bloom: 0.0, ao: 0.0, reflections: 0.0, bounce: 0.0, smooth_edges: false, ..hearth_render::Post::default() };
    // The background as it comes out, to tell it from the character.
    scene.camera = Camera { eye: Vec3::new(0.0, -distance, size * 0.5), target: Vec3::new(0.0, 0.0, size * 0.5), up: Vec3::Z, fov, near: 0.05, far: distance * 4.0 };
    let empty = r.render(&scene)?;
    let mut sets = Vec::new();
    for (mesh, _, _) in parts {
        sets.push((*mesh, r.add_instances(&[Mat4::IDENTITY])?));
    }
    let (aw, ah) = (views * px, poses * px);
    let mut atlas = vec![0u8; (aw * ah * 4) as usize];
    let shot = Shot { views, poses, px, distance, size, clip: c, anim };
    let result = draw_cells(r, &mut scene, &sets, parts, &shot, &empty, &mut atlas);
    for (_, set) in sets {
        r.remove_instances(set);
    }
    result?;
    Ok(ImpostorAtlas { rgba: atlas, width: aw, height: ah, cols: views, rows: poses, size })
}

/// What `bake_impostors` draws: how many sides and poses, each cell's pixels, from how far, the card's size.
struct Shot<'a> {
    views: u32,
    poses: u32,
    px: u32,
    distance: f32,
    size: f32,
    clip: &'a hearth_render::BakedClip,
    anim: BakedAnimId,
}

/// Draws every side at every pose and shrinks each picture's middle square into its cell of `atlas`.
fn draw_cells(r: &mut Renderer, scene: &mut Scene, sets: &[(MeshId, InstancesId)], parts: &[(MeshId, Material, Mat4)], shot: &Shot, empty: &[u8], atlas: &mut [u8]) -> Result<(), String> {
    let Shot { views, poses, px, distance, size, clip: c, anim } = *shot;
    let (w, h) = (r.width, r.height);
    let side = w.min(h);
    let aw = views * px;
    for p in 0..poses {
        let start = p as f32 / poses as f32 * (c.frames as f32 / BAKE_FPS);
        for ((_, set), (_, _, at)) in sets.iter().zip(parts) {
            r.update_instances(*set, &[crowd_place(*at, c, 0.0, start)])?;
        }
        scene.instanced = sets.iter().zip(parts).map(|((mesh, set), (_, material, _))| Instanced { mesh: *mesh, material: *material, set: *set, max_distance: 0.0, min_distance: 0.0, crowd: Some(CrowdDraw::Baked(anim)) }).collect();
        for v in 0..views {
            let a = v as f32 / views as f32 * std::f32::consts::TAU;
            scene.camera.eye = Vec3::new(a.sin() * distance, -a.cos() * distance, size * 0.5);
            let img = r.render(&scene)?;
            // The middle square, shrunk to the cell (each cell pixel the average of its square of pixels).
            let (x0, y0) = ((w - side) / 2, (h - side) / 2);
            for cy in 0..px {
                for cx in 0..px {
                    let (sx0, sx1) = (x0 + cx * side / px, x0 + ((cx + 1) * side / px).max(cx * side / px + 1));
                    let (sy0, sy1) = (y0 + cy * side / px, y0 + ((cy + 1) * side / px).max(cy * side / px + 1));
                    let (mut sum, mut solid, mut n) = ([0u32; 3], 0u32, 0u32);
                    for sy in sy0..sy1.min(h) {
                        for sx in sx0..sx1.min(w) {
                            let k = ((sy * w + sx) * 4) as usize;
                            n += 1;
                            let bg = (0..3).all(|ch| img[k + ch].abs_diff(empty[k + ch]) <= 2);
                            if !bg {
                                solid += 1;
                                for (ch, s) in sum.iter_mut().enumerate() {
                                    *s += img[k + ch] as u32;
                                }
                            }
                        }
                    }
                    let o = (((p * px + cy) * aw + v * px + cx) * 4) as usize;
                    if solid > 0 && solid * 2 >= n {
                        for (ch, s) in sum.iter().enumerate() {
                            atlas[o + ch] = (s / solid) as u8;
                        }
                        atlas[o + 3] = 255;
                    }
                }
            }
        }
    }
    Ok(())
}

/// A card `size` wide and tall standing on the ground, facing -y, its picture the right way up (both sides).
pub fn impostor_card(size: f32) -> MeshData {
    let n = [0.0, -1.0, 0.0];
    let s = size * 0.5;
    MeshData {
        vertices: vec![
            Vertex { pos: [-s, 0.0, 0.0], normal: n, uv: [0.0, 1.0] },
            Vertex { pos: [s, 0.0, 0.0], normal: n, uv: [1.0, 1.0] },
            Vertex { pos: [s, 0.0, size], normal: n, uv: [1.0, 0.0] },
            Vertex { pos: [-s, 0.0, size], normal: n, uv: [0.0, 0.0] },
        ],
        indices: vec![0, 1, 2, 0, 2, 3],
        ..MeshData::default()
    }
}

/// Which impostor picture shows a person: the side the camera sees them from and how far through their walk.
pub fn impostor_cell(agent: &CrowdAgent, eye: Vec3, now: f32, views: u32, poses: u32, walk_length: f32) -> (u32, f32) {
    let d = eye.truncate() - agent.pos;
    let facing_camera = d.x.atan2(-d.y);
    let rel = (facing_camera - agent.heading).rem_euclid(std::f32::consts::TAU);
    let view = ((rel / std::f32::consts::TAU * views as f32).round() as u32) % views.max(1);
    let through = if walk_length > 0.0 { agent.phase(now, walk_length) / walk_length } else { 0.0 };
    let pose = ((through * poses as f32) as u32).min(poses.max(1) - 1);
    (pose * views + view, facing_camera)
}

/// A crowd on the graphics card: its character's parts baked, the copies' sets, its impostors.
pub struct CrowdView {
    pub frames: BakedFrames,
    pub anim: BakedAnimId,
    /// Each skinned part of the character (mesh, material, place in the model) and its set of copies.
    pub parts: Vec<(MeshId, Material, Mat4)>,
    pub sets: Vec<InstancesId>,
    pub card: MeshId,
    pub card_material: Material,
    pub card_set: InstancesId,
    pub atlas: (u32, u32, f32),
    /// The impostors' picture (rgba, width, height), for the editor to show.
    pub atlas_picture: (Vec<u8>, u32, u32),
    /// The full character, for people up close.
    pub clips: Vec<String>,
}

impl CrowdView {
    /// Bakes `clips` of a loaded model's skinned parts and draws its impostors (the first clip, usually the walk).
    pub fn new(r: &mut Renderer, model: &Uploaded, clips: &[AnimationAsset], lod: &CrowdLod, height: f32) -> Result<CrowdView, String> {
        let skinned: Vec<_> = model.parts_with_nodes().into_iter().filter_map(|(m, at, node)| model.file.nodes[node].skin.map(|s| (m, at, node, s))).collect();
        let Some(&(_, _, node, skin)) = skinned.first() else { return Err("a crowd needs a character with a skeleton (a skinned model)".into()) };
        let refs: Vec<&AnimationAsset> = clips.iter().collect();
        let frames = bake(&model.file, skin, node, &refs, true)?;
        let anim = r.add_baked_animation(&frames)?;
        let parts: Vec<(MeshId, Material, Mat4)> = skinned.iter().filter(|p| p.3 == skin).map(|(m, at, _, _)| (m.mesh, m.material, *at)).collect();
        let atlas = bake_impostors(r, &parts, anim, &frames, 0, lod.impostor_views, lod.impostor_poses, lod.impostor_px, height)?;
        let tex = r.add_texture(&atlas.rgba, atlas.width, atlas.height)?;
        let card = r.add_mesh(&impostor_card(atlas.size))?;
        let card_material = Material { texture: Some(tex), roughness: 1.0, alpha_cutoff: 0.5, double_sided: true, ..Material::default() };
        let mut sets = Vec::new();
        for _ in &parts {
            sets.push(r.add_instances(&[])?);
        }
        let card_set = r.add_instances(&[])?;
        Ok(CrowdView { frames, anim, parts, sets, card, card_material, card_set, atlas: (atlas.cols, atlas.rows, atlas.size), atlas_picture: (atlas.rgba, atlas.width, atlas.height), clips: clips.iter().map(|c| c.name.clone()).collect() })
    }

    /// Sends this frame's copies: the baked ones where they stand, the impostors turned to the camera.
    pub fn update(&self, r: &mut Renderer, crowd: &Crowd, eye: Vec3, now: f32) -> Result<(), String> {
        let walk_len = crowd.lengths.get(crowd.walk).copied().unwrap_or(1.0);
        for ((_, _, at), set) in self.parts.iter().zip(&self.sets) {
            let places: Vec<Mat4> = crowd.agents.iter().filter(|a| a.tier == Tier::Baked).filter_map(|a| self.frames.clips.get(a.clip).map(|c| crowd_place(a.place(0.0) * *at, c, a.speed, a.start))).collect();
            r.update_instances(*set, &places)?;
        }
        let (cols, rows, _) = self.atlas;
        let cards: Vec<Mat4> = crowd
            .agents
            .iter()
            .filter(|a| a.tier == Tier::Impostor)
            .map(|a| {
                let (cell, facing) = impostor_cell(a, eye, now, cols, rows, walk_len);
                impostor_place(Mat4::from_rotation_translation(Quat::from_rotation_z(facing), a.pos.extend(0.0)), cell, cols, rows)
            })
            .collect();
        r.update_instances(self.card_set, &cards)
    }

    /// What to add to the scene (`MoreInstanced` or `Scene::instanced`).
    pub fn instanced(&self) -> Vec<Instanced> {
        let mut out: Vec<Instanced> = self.parts.iter().zip(&self.sets).map(|((mesh, material, _), set)| Instanced { mesh: *mesh, material: *material, set: *set, max_distance: 0.0, min_distance: 0.0, crowd: Some(CrowdDraw::Baked(self.anim)) }).collect();
        out.push(Instanced { mesh: self.card, material: self.card_material, set: self.card_set, max_distance: 0.0, min_distance: 0.0, crowd: Some(CrowdDraw::Impostor) });
        out
    }

    /// The Collections-style switch: people who became `Full` get their whole character (spawned with `spawn`,
    /// which gives its root), picked up at the same moment of the same clip; those who left `Full` lose it; the
    /// rest are moved to where their crowd self is.
    pub fn sync_full(&self, w: &mut World, crowd: &mut Crowd, now: f32, mut spawn: impl FnMut(&mut World) -> Option<Entity>) {
        for a in &mut crowd.agents {
            if a.tier != Tier::Full {
                if let Some(e) = a.full.take() {
                    w.despawn(e);
                }
                continue;
            }
            if a.full.is_none_or(|e| !w.is_alive(e)) {
                a.full = spawn(w);
            }
            let Some(e) = a.full else { continue };
            let len = crowd.lengths.get(a.clip).copied().unwrap_or(1.0);
            let name = self.clips.get(a.clip).cloned().unwrap_or_default();
            let t = a.phase(now, len);
            if let Some(tr) = w.get_mut::<Transform>(e) {
                tr.translation = a.pos.extend(0.0);
                tr.rotation = Quat::from_rotation_z(a.heading);
            }
            match w.get_mut::<Animator>(e) {
                Some(an) => {
                    if an.clip != name {
                        an.clip = name;
                    }
                    an.time = t;
                    an.speed = 0.0;
                    an.looping = true;
                }
                None => {
                    w.insert(e, Animator { time: t, speed: 0.0, looping: true, ..Animator::play(&name) });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frames() -> BakedFrames {
        let mut b = BakedFrames::new(1);
        b.push_clip("Walk", vec![vec![Mat4::IDENTITY]; 30]).unwrap();
        b.push_clip("Idle", vec![vec![Mat4::IDENTITY]; 60]).unwrap();
        b
    }

    #[test]
    fn tiers_step_down_with_distance_keep_a_margin_and_cap_full_characters() {
        let lod = CrowdLod::for_quality(CrowdQuality::Low);
        assert_eq!(lod.tier(3.0, Tier::Hidden), Tier::Full);
        assert_eq!(lod.tier(10.0, Tier::Hidden), Tier::Baked);
        assert_eq!(lod.tier(50.0, Tier::Hidden), Tier::Impostor);
        assert_eq!(lod.tier(500.0, Tier::Hidden), Tier::Hidden);
        // Just past a line, a copy keeps what it was (no flicker), but one coming in doesn't jump early.
        assert_eq!(lod.tier(6.3, Tier::Full), Tier::Full);
        assert_eq!(lod.tier(6.3, Tier::Baked), Tier::Baked);
        assert_eq!(lod.tier(26.0, Tier::Baked), Tier::Baked);
        assert_eq!(lod.tier(26.0, Tier::Impostor), Tier::Impostor);
        let off = CrowdLod::for_quality(CrowdQuality::Off);
        assert_eq!(off.tier(1.0, Tier::Hidden), Tier::Hidden, "off draws nobody");
        let high = CrowdLod::for_quality(CrowdQuality::High);
        assert!(high.max_full > lod.max_full && high.baked_within > lod.baked_within && high.impostor_px > lod.impostor_px);

        // Ten people in a line from the camera: at most four become full characters on Low.
        let grid = Grid::new(40, 4, 1.0);
        let mut crowd = Crowd::scatter(&grid, 10, 1, &frames(), "walk", "idle", lod).unwrap();
        for (i, a) in crowd.agents.iter_mut().enumerate() {
            a.pos = Vec2::new(0.5 + i as f32 * 0.5, 0.5);
        }
        let (full, baked, imp) = crowd.assign_tiers(Vec3::new(0.0, 0.5, 1.6));
        assert_eq!((full, baked, imp), (4, 6, 0));
        assert!(crowd.agents[..4].iter().all(|a| a.tier == Tier::Full), "the nearest are the full ones");
    }

    #[test]
    fn a_crowd_walks_the_flow_field_round_a_wall_without_crowding_into_one_spot() {
        let mut grid = Grid::new(30, 30, 1.0);
        for y in 0..24 {
            grid.set(hearth_rts::Cell { x: 15, y }, hearth_rts::grid::BLOCKED);
        }
        let mut crowd = Crowd::scatter(&grid, 0, 7, &frames(), "walk", "idle", CrowdLod::for_quality(CrowdQuality::Low)).unwrap();
        // 60 people on the left of the wall, heading for the right.
        for k in 0..60 {
            let (x, y) = (2.0 + (k % 10) as f32, 3.0 + (k / 10) as f32);
            crowd.agents.push(CrowdAgent { pos: Vec2::new(x, y), vel: Vec2::ZERO, heading: 0.0, clip: crowd.idle, speed: 1.0, start: 0.0, tier: Tier::Hidden, full: None });
        }
        let goal = hearth_rts::Cell { x: 25, y: 5 };
        let flow = FlowField::new(&grid, goal);
        let mut now = 0.0;
        let mut walked = false;
        for _ in 0..(60 * 60) {
            crowd.step(&grid, &flow, now, 1.0 / 60.0);
            now += 1.0 / 60.0;
            for a in &crowd.agents {
                assert!(grid.walkable(grid.cell_of(Pos::new(a.pos.x, a.pos.y))), "nobody walks into the wall: {:?}", a.pos);
            }
            walked |= crowd.agents.iter().any(|a| a.clip == crowd.walk && a.speed > 0.5);
        }
        assert!(walked, "they play the walk while walking");
        let arrived = crowd.agents.iter().filter(|a| a.pos.x > 15.0).count();
        assert!(arrived >= 54, "round the wall to the goal: {arrived} of 60");
        // Stood round the goal, apart from each other.
        let mut closest = f32::MAX;
        for (i, a) in crowd.agents.iter().enumerate() {
            for b in &crowd.agents[i + 1..] {
                closest = closest.min(a.pos.distance(b.pos));
            }
        }
        assert!(closest > crowd.radius * 0.8, "people keep apart: {closest}");
        assert!(crowd.agents.iter().filter(|a| a.clip == crowd.idle).count() > 30, "most stand once they're there");
    }

    #[test]
    fn a_change_of_speed_keeps_the_clip_where_it_was_and_impostors_pick_the_side_the_camera_sees() {
        let mut a = CrowdAgent { pos: Vec2::ZERO, vel: Vec2::ZERO, heading: 0.0, clip: 0, speed: 1.0, start: 0.2, tier: Tier::Impostor, full: None };
        let before = a.phase(3.0, 1.0);
        a.retime(3.0, 1.7);
        assert!((a.phase(3.0, 1.0) - before).abs() < 1e-4, "no jump in the clip");
        assert!((a.phase(3.5, 1.0) - (before + 0.85).rem_euclid(1.0)).abs() < 1e-4);
        // Facing -y with the camera in front (at -y): the front view (0); camera behind: the back (views / 2).
        assert_eq!(impostor_cell(&a, Vec3::new(0.0, -10.0, 2.0), 0.0, 8, 4, 1.0).0 % 8, 0);
        assert_eq!(impostor_cell(&a, Vec3::new(0.0, 10.0, 2.0), 0.0, 8, 4, 1.0).0 % 8, 4);
        // Camera off to +x: a quarter of the way round.
        let side = impostor_cell(&a, Vec3::new(10.0, 0.0, 2.0), 0.0, 8, 4, 1.0).0 % 8;
        assert!(side == 2 || side == 6, "{side}");
        // Half way through the walk: the third of four poses' row.
        a.speed = 0.0;
        a.start = 0.5;
        assert_eq!(impostor_cell(&a, Vec3::new(0.0, -10.0, 2.0), 0.0, 8, 4, 1.0).0 / 8, 2);
        assert!(heading_of(Vec2::new(0.0, -1.0)).abs() < 1e-6, "walking toward -y faces the front way");
    }
}
