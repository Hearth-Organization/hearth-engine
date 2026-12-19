//! Trees and bushes grown, not modelled (Unreal 5.8's procedural vegetation idea, our own build on the space
//! colonization method of Runions, Lane and Prusinkiewicz, "Modeling Trees with a Space Colonization Algorithm",
//! 2007): points of light fill the crown's shape, shifted toward where the light comes from; branches grow toward the
//! points near them (and toward the light), points are used up as branches reach them, and the thickness follows the
//! pipe model (a branch as thick as all it carries). Twigs in the shade of the rest of the crown drop off, as on a
//! real tree. Branches can be pruned by hand (each by its number, which stays put for the same seed) and the crown
//! sculpted by its shape, lean and size.
//!
//! A grown tree is drawn as bark and leaf cards, as Nanite-style detail models when asked (`GrownTree::detail`:
//! full detail up close, far fewer triangles far away), and saved as a model for the foliage painter
//! (`save_model`).

use std::collections::HashMap;

use glam::{Quat, Vec3};
use hearth_render::{Material, MeshData, Renderer, Vertex};
use hearth_world::{Children, Entity, Transform, World};
use serde::{Deserialize, Serialize};

use crate::models::FromModel;
use crate::Model;

/// The crown's outline.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CrownShape {
    /// A ball (oaks, bushes).
    Round,
    /// Wide at the bottom, a point at the top (firs, spruces).
    Cone,
    /// Tall and narrow (poplars).
    Column,
}

/// How a tree grows (saved in levels).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GrownTree {
    pub seed: u32,
    /// Trunk before the crown starts, and the crown's height and width (radius), metres.
    pub trunk: f32,
    pub crown_height: f32,
    pub crown_radius: f32,
    pub shape: CrownShape,
    /// Where the light comes from (toward it), and how much the tree reaches for it (0 to 1).
    pub light: [f32; 3],
    pub reach_for_light: f32,
    /// The crown leaning (metres sideways at its middle) for sculpting.
    pub lean: [f32; 2],
    /// How many points of light fill the crown (more: a fuller tree, slower to grow). The quality setting.
    pub points: u32,
    /// Branch step (metres) and how far a branch notices points.
    pub step: f32,
    pub reach: f32,
    /// Twigs shaded by more than this share of the crown drop off (1: none drop).
    pub shade_drop: f32,
    /// Branches pruned by hand (their numbers; everything they carry goes too), and every side branch forking off
    /// lower than this (metres; 0: none) pruned: below it each fork keeps only its main (thickest) way on, so the
    /// trunk and leader carry on up and the crown starts higher (raising the crown, as a tree surgeon does).
    pub pruned: Vec<u32>,
    pub prune_below: f32,
    pub bark: [f32; 4],
    pub leaf: [f32; 4],
    pub leaf_size: f32,
    /// Drawn as Nanite-style detail models (else as plain meshes).
    pub detail: bool,
}

impl Default for GrownTree {
    fn default() -> GrownTree {
        GrownTree { seed: 1, trunk: 2.5, crown_height: 6.0, crown_radius: 3.0, shape: CrownShape::Round, light: [0.3, -0.2, 1.0], reach_for_light: 0.35, lean: [0.0, 0.0], points: 700, step: 0.3, reach: 2.2, shade_drop: 0.85, pruned: Vec::new(), prune_below: 0.0, bark: [0.28, 0.2, 0.14, 1.0], leaf: [0.16, 0.38, 0.12, 1.0], leaf_size: 0.35, detail: false }
    }
}

impl GrownTree {
    /// A bush: no trunk to speak of, round and low.
    pub fn bush() -> GrownTree {
        GrownTree { trunk: 0.15, crown_height: 1.4, crown_radius: 1.0, points: 300, step: 0.12, reach: 0.8, leaf_size: 0.16, ..GrownTree::default() }
    }

    /// A fir: tall, cone-shaped.
    pub fn fir() -> GrownTree {
        GrownTree { trunk: 1.5, crown_height: 10.0, crown_radius: 2.6, shape: CrownShape::Cone, leaf: [0.08, 0.24, 0.1, 1.0], ..GrownTree::default() }
    }
}

/// One node of the branches: where, which node it grew from, how thick, and its number.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Node {
    pub at: Vec3,
    pub parent: Option<usize>,
    pub radius: f32,
    /// Leaves grow on it (a tip, or near one).
    pub leafy: bool,
}

/// A grown tree's branches.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Grown {
    pub nodes: Vec<Node>,
}

fn mix(mut h: u64) -> u64 {
    h ^= h >> 33;
    h = h.wrapping_mul(0xff51_afd7_ed55_8ccd);
    h ^= h >> 33;
    h = h.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    h ^ (h >> 33)
}

fn rand(seed: u32, k: u64) -> f32 {
    (mix(mix(seed as u64 + 1) ^ k) >> 40) as f32 / (1u64 << 24) as f32
}

impl GrownTree {
    /// The crown's points of light: inside its shape, shifted toward the light (and by the lean).
    fn light_points(&self) -> Vec<Vec3> {
        let light = Vec3::from(self.light).normalize_or(Vec3::Z);
        let mid = Vec3::new(self.lean[0], self.lean[1], self.trunk + self.crown_height * 0.5) + Vec3::new(light.x, light.y, 0.0) * self.crown_radius * 0.35 * self.reach_for_light;
        let (r, h) = (self.crown_radius.max(0.05), self.crown_height.max(0.05) * 0.5);
        let mut out = Vec::new();
        let mut k = 0u64;
        while out.len() < self.points as usize && k < self.points as u64 * 40 {
            let p = Vec3::new(rand(self.seed, k * 3) * 2.0 - 1.0, rand(self.seed, k * 3 + 1) * 2.0 - 1.0, rand(self.seed, k * 3 + 2) * 2.0 - 1.0);
            k += 1;
            let up = (p.z + 1.0) * 0.5; // 0 at the crown's bottom, 1 at its top
            let width = match self.shape {
                CrownShape::Round => (1.0 - p.z * p.z).max(0.0).sqrt(),
                CrownShape::Cone => 1.0 - up,
                CrownShape::Column => 0.45 * (1.0 - p.z * p.z).max(0.0).sqrt().sqrt(),
            };
            if p.x * p.x + p.y * p.y <= width * width {
                out.push(mid + Vec3::new(p.x * r, p.y * r, p.z * h));
            }
        }
        out
    }

    /// Grows the branches.
    pub fn grow(&self) -> Grown {
        let mut points = self.light_points();
        let light = Vec3::from(self.light).normalize_or(Vec3::Z);
        let step = self.step.max(0.02);
        let reach = self.reach.max(step * 2.0);
        let kill = step * 2.0;
        let mut nodes = vec![Node { at: Vec3::ZERO, parent: None, radius: 0.0, leafy: false }];
        // The trunk up to the crown.
        while nodes.last().is_some_and(|n| n.at.z < self.trunk) {
            let last = nodes.len() - 1;
            let at = nodes[last].at + Vec3::Z * step;
            nodes.push(Node { at, parent: Some(last), radius: 0.0, leafy: false });
        }
        // Space colonization: each point pulls its nearest branch node (within reach).
        let cell = reach;
        let key = |p: Vec3| ((p.x / cell).floor() as i64, (p.y / cell).floor() as i64, (p.z / cell).floor() as i64);
        let mut grid: HashMap<(i64, i64, i64), Vec<usize>> = HashMap::new();
        for (i, n) in nodes.iter().enumerate() {
            grid.entry(key(n.at)).or_default().push(i);
        }
        let limit = (self.points as usize * 8).max(64);
        let mut started = false;
        for _round in 0..400 {
            if points.is_empty() || nodes.len() > limit {
                break;
            }
            let mut pull: HashMap<usize, Vec3> = HashMap::new();
            for p in &points {
                let c = key(*p);
                let mut best: Option<(usize, f32)> = None;
                for dx in -1..=1 {
                    for dy in -1..=1 {
                        for dz in -1..=1 {
                            for &i in grid.get(&(c.0 + dx, c.1 + dy, c.2 + dz)).into_iter().flatten() {
                                let d = nodes[i].at.distance(*p);
                                if d < reach && best.is_none_or(|b| d < b.1) {
                                    best = Some((i, d));
                                }
                            }
                        }
                    }
                }
                if let Some((i, _)) = best {
                    *pull.entry(i).or_insert(Vec3::ZERO) += (*p - nodes[i].at).normalize_or_zero();
                }
            }
            if pull.is_empty() {
                if started {
                    break;
                }
                // Nothing near yet: the top keeps climbing toward the crown.
                let top = nodes.len() - 1;
                let at = nodes[top].at + Vec3::Z * step;
                grid.entry(key(at)).or_default().push(nodes.len());
                nodes.push(Node { at, parent: Some(top), radius: 0.0, leafy: false });
                if at.z > self.trunk + self.crown_height * 2.0 {
                    break;
                }
                continue;
            }
            started = true;
            let mut order: Vec<(usize, Vec3)> = pull.into_iter().collect();
            order.sort_by_key(|(i, _)| *i);
            for (i, dir) in order {
                let d = (dir.normalize_or_zero() + light * self.reach_for_light).normalize_or(Vec3::Z);
                let at = nodes[i].at + d * step;
                // Never a second node in the same place (two points pulling exactly against each other).
                if nodes.iter().rev().take(64).any(|n| n.at.distance(at) < step * 0.2) {
                    continue;
                }
                grid.entry(key(at)).or_default().push(nodes.len());
                nodes.push(Node { at, parent: Some(i), radius: 0.0, leafy: false });
            }
            // Points a branch reached are used up.
            points.retain(|p| {
                let c = key(*p);
                !(-1..=1).any(|dx| (-1..=1).any(|dy| (-1..=1).any(|dz| grid.get(&(c.0 + dx, c.1 + dy, c.2 + dz)).is_some_and(|l| l.iter().any(|&i| nodes[i].at.distance(*p) < kill)))))
            });
        }
        let mut g = Grown { nodes };
        g.finish(self);
        g
    }

    /// The tree as it's drawn: grown, pruned (by hand, below a height, and the shaded twigs), thickened.
    pub fn make(&self) -> Grown {
        let mut g = self.grow();
        let mut gone = vec![false; g.nodes.len()];
        for &p in &self.pruned {
            if let Some(x) = gone.get_mut(p as usize) {
                *x = true;
            }
        }
        if self.prune_below > 0.0 {
            // Side branches forking off lower than the height: each fork there keeps only its thickest way on (the
            // trunk, then the leader). Space colonization starts the whole crown from the trunk's top, so "leaving
            // the trunk" alone would take all or nothing.
            let mut kids: Vec<Vec<usize>> = vec![Vec::new(); g.nodes.len()];
            for (i, n) in g.nodes.iter().enumerate() {
                if let Some(p) = n.parent {
                    kids[p].push(i);
                }
            }
            for (p, k) in kids.iter().enumerate() {
                if k.len() < 2 || g.nodes[p].at.z >= self.prune_below {
                    continue;
                }
                let main = main_child(&g, k);
                for &c in k {
                    if c != main {
                        gone[c] = true;
                    }
                }
            }
        }
        // Shaded twigs: a tip with most of the crown between it and the light drops off.
        let mut child_count = vec![0u32; g.nodes.len()];
        for n in &g.nodes {
            if let Some(p) = n.parent {
                child_count[p] += 1;
            }
        }
        let tips: Vec<usize> = (0..g.nodes.len()).filter(|&i| child_count[i] == 0).collect();
        let light = Vec3::from(self.light).normalize_or(Vec3::Z);
        if self.shade_drop < 1.0 && tips.len() > 8 {
            let tip_points: Vec<Vec3> = tips.iter().map(|&i| g.nodes[i].at).collect();
            for &t in &tips {
                let p = g.nodes[t].at;
                let shading = tip_points.iter().filter(|q| {
                    let to = **q - p;
                    let along = to.dot(light);
                    along > 0.0 && (to - light * along).length() < self.crown_radius * 0.35
                });
                if shading.count() as f32 > tip_points.len() as f32 * self.shade_drop * 0.25 {
                    // The whole twig drops: back to where it forks (at most four steps).
                    gone[t] = true;
                    let mut k = g.nodes[t].parent;
                    for _ in 0..3 {
                        let Some(j) = k else { break };
                        if child_count[j] != 1 || g.nodes[j].at.z < self.trunk {
                            break;
                        }
                        gone[j] = true;
                        k = g.nodes[j].parent;
                    }
                }
            }
        }
        // What hangs from a pruned node goes too (parents always come before their children).
        for (i, n) in g.nodes.iter().enumerate() {
            if n.parent.is_some_and(|p| gone[p]) {
                gone[i] = true;
            }
        }
        let mut new_index = vec![usize::MAX; g.nodes.len()];
        let mut kept = Vec::new();
        for (i, n) in g.nodes.iter().enumerate() {
            if !gone[i] {
                new_index[i] = kept.len();
                kept.push(Node { parent: n.parent.map(|p| new_index[p]).filter(|&p| p != usize::MAX), ..*n });
            }
        }
        g.nodes = kept;
        g.finish(self);
        g
    }

    /// The bark and the leaves as meshes (in the tree's own space, Z up, the trunk's foot at 0). The bark is welded:
    /// each run of branch (the trunk on up its leader, and each side branch from its fork out to its tip) is one
    /// continuous tube with a ring of corners at every node shared by the segments either side and a closed tip, so a
    /// detail model can simplify it (a tube of separate segments can't lose a corner without opening a crack).
    pub fn meshes(&self, g: &Grown) -> (MeshData, MeshData) {
        let mut bark = MeshData::default();
        let mut kids: Vec<Vec<usize>> = vec![Vec::new(); g.nodes.len()];
        for (i, n) in g.nodes.iter().enumerate() {
            if let Some(p) = n.parent {
                kids[p].push(i);
            }
        }
        // Each run starts at the root or at a fork's side branch and follows the thickest child out to a tip.
        let mut starts: Vec<usize> = (0..g.nodes.len()).filter(|&i| g.nodes[i].parent.is_none()).collect();
        let mut k = 0;
        while k < starts.len() {
            let first = starts[k];
            k += 1;
            // (position, radius) along the run; a side branch starts at its fork, as thick as itself.
            let mut run: Vec<(Vec3, f32)> = Vec::new();
            if let Some(p) = g.nodes[first].parent {
                run.push((g.nodes[p].at, g.nodes[first].radius));
            }
            let mut at = first;
            loop {
                run.push((g.nodes[at].at, g.nodes[at].radius));
                if kids[at].is_empty() {
                    break;
                }
                let main = main_child(g, &kids[at]);
                starts.extend(kids[at].iter().copied().filter(|&c| c != main));
                at = main;
            }
            welded_tube(&mut bark, &run, first as u32);
        }
        let mut leaves = MeshData::default();
        for (i, n) in g.nodes.iter().enumerate() {
            if !n.leafy {
                continue;
            }
            for k in 0..2u64 {
                let r = |j: u64| rand(self.seed ^ 0x5eed, (i as u64) * 16 + k * 4 + j);
                let turn = Quat::from_rotation_z(r(0) * std::f32::consts::TAU) * Quat::from_rotation_x((r(1) - 0.5) * 1.6);
                let s = self.leaf_size * (0.7 + 0.6 * r(2));
                let (u, v) = (turn * Vec3::X * s, turn * Vec3::Y * s);
                let c = n.at + (turn * Vec3::Z) * s * 0.2;
                let normal = (turn * Vec3::Z).to_array();
                let first = leaves.vertices.len() as u32;
                for (corner, uv) in [(c - u - v, [0.0, 0.0]), (c + u - v, [1.0, 0.0]), (c + u + v, [1.0, 1.0]), (c - u + v, [0.0, 1.0])] {
                    leaves.vertices.push(Vertex { pos: corner.to_array(), normal, uv });
                }
                leaves.indices.extend_from_slice(&[first, first + 1, first + 2, first, first + 2, first + 3]);
            }
        }
        (bark, leaves)
    }
}

/// Of a fork's children, the one that carries most (the thickest; the first of equals).
fn main_child(g: &Grown, kids: &[usize]) -> usize {
    let mut best = kids[0];
    for &c in &kids[1..] {
        if g.nodes[c].radius > g.nodes[best].radius {
            best = c;
        }
    }
    best
}

/// One continuous tube along `run` (places and radii, from the base out): a ring of corners at each place, shared
/// by the segments either side (turned along with the run, never twisting), closed to a point at the tip. The
/// number of sides follows how thick the run starts.
fn welded_tube(m: &mut MeshData, run: &[(Vec3, f32)], seed: u32) {
    if run.len() < 2 {
        return;
    }
    let r0 = run[0].1.max(run[1].1);
    let sides: u32 = if r0 > 0.08 { 8 } else if r0 > 0.02 { 5 } else { 3 };
    let spin = (seed % 7) as f32 * 0.3;
    let last = run.len() - 1;
    let axis_at = |i: usize| -> Vec3 {
        let ahead = if i < last { (run[i + 1].0 - run[i].0).normalize_or_zero() } else { Vec3::ZERO };
        let behind = if i > 0 { (run[i].0 - run[i - 1].0).normalize_or_zero() } else { Vec3::ZERO };
        (ahead + behind).normalize_or(Vec3::Z)
    };
    let first_axis = axis_at(0);
    let mut side = if first_axis.z.abs() < 0.9 { first_axis.cross(Vec3::Z).normalize() } else { first_axis.cross(Vec3::X).normalize() };
    let mut along = 0.0f32;
    let base = m.vertices.len() as u32;
    // The rings (every place but the tip).
    for (i, &(p, r)) in run.iter().enumerate().take(last) {
        let axis = axis_at(i);
        // carried along from the ring before (parallel transport), so the tube doesn't twist
        side = (side - axis * side.dot(axis)).normalize_or(if axis.z.abs() < 0.9 { axis.cross(Vec3::Z).normalize() } else { axis.cross(Vec3::X).normalize() });
        let up = side.cross(axis);
        if i > 0 {
            along += run[i].0.distance(run[i - 1].0);
        }
        for k in 0..sides {
            let t = k as f32 / sides as f32 * std::f32::consts::TAU + spin;
            let dir = side * t.cos() + up * t.sin();
            m.vertices.push(Vertex { pos: (p + dir * r).to_array(), normal: dir.to_array(), uv: [k as f32 / sides as f32, along] });
        }
    }
    // The tip: one corner closing the tube.
    let tip_axis = axis_at(last);
    along += run[last].0.distance(run[last - 1].0);
    m.vertices.push(Vertex { pos: run[last].0.to_array(), normal: tip_axis.to_array(), uv: [0.5, along] });
    let tip = m.vertices.len() as u32 - 1;
    for i in 0..last as u32 {
        let a = base + i * sides;
        for k in 0..sides {
            let (a0, a1) = (a + k, a + (k + 1) % sides);
            if i + 1 < last as u32 {
                let (b0, b1) = (a0 + sides, a1 + sides);
                m.indices.extend_from_slice(&[a0, a1, b0, a1, b1, b0]);
            } else {
                m.indices.extend_from_slice(&[a0, a1, tip]);
            }
        }
    }
}

impl Grown {
    /// Marks the leafy nodes and works out every node's thickness by the pipe model.
    fn finish(&mut self, t: &GrownTree) {
        let n = self.nodes.len();
        let mut children = vec![0u32; n];
        for node in &self.nodes {
            if let Some(p) = node.parent {
                children[p] += 1;
            }
        }
        let tip_r = (t.step * 0.06).max(0.004);
        let mut r2 = vec![0.0f32; n];
        // Children come after their parents: from the last back, each adds its share to its parent.
        for i in (0..n).rev() {
            if children[i] == 0 {
                r2[i] = tip_r * tip_r;
            }
            if let Some(p) = self.nodes[i].parent {
                r2[p] += r2[i];
            }
        }
        // Leaves on the tips and the two nodes below them.
        let mut leafy = vec![false; n];
        for (i, node) in self.nodes.iter().enumerate() {
            if children[i] == 0 && node.at.z > t.trunk * 0.5 {
                let mut k = Some(i);
                for _ in 0..3 {
                    let Some(j) = k else { break };
                    leafy[j] = true;
                    k = self.nodes[j].parent;
                }
            }
        }
        for (i, node) in self.nodes.iter_mut().enumerate() {
            node.radius = r2[i].sqrt();
            node.leafy = leafy[i];
        }
    }

    /// The nodes nothing grows from.
    pub fn tips(&self) -> usize {
        let mut has_child = vec![false; self.nodes.len()];
        for n in &self.nodes {
            if let Some(p) = n.parent {
                has_child[p] = true;
            }
        }
        has_child.iter().filter(|c| !**c).count()
    }

    /// The middle of the leafy nodes.
    pub fn leaf_middle(&self) -> Vec3 {
        let l: Vec<Vec3> = self.nodes.iter().filter(|n| n.leafy).map(|n| n.at).collect();
        l.iter().copied().sum::<Vec3>() / l.len().max(1) as f32
    }
}

/// A mesh as a detail model's input.
pub fn detail_mesh(m: &MeshData) -> hearth_detail::Mesh {
    hearth_detail::Mesh { vertices: m.vertices.iter().map(|v| hearth_detail::Vertex { pos: v.pos, normal: v.normal, uv: v.uv }).collect(), indices: m.indices.clone() }
}

/// Saves a grown tree as a model file (.glb) for the foliage painter's plants.
pub fn save_model(t: &GrownTree, path: &std::path::Path) -> Result<(), String> {
    let (bark, leaves) = t.meshes(&t.make());
    let c = |x: [f32; 4]| [x[0], x[1], x[2]];
    hearth_save::write_atomic(path, &crate::world_grid::proxy_glb(&[(c(t.bark), bark), (c(t.leaf), leaves)]))
}

/// What a tree was last built from.
#[derive(Clone, Debug, PartialEq)]
pub struct BuiltTree(pub GrownTree);

/// Builds every tree whose settings changed: its bark and leaves as children (detail models when asked).
pub fn build(w: &mut World, renderer: &mut Renderer) -> Vec<String> {
    let mut notes = Vec::new();
    let trees: Vec<(Entity, GrownTree)> = w.query::<GrownTree>().map(|(e, t)| (e, t.clone())).collect();
    for (e, t) in trees {
        if w.get::<BuiltTree>(e).is_some_and(|b| b.0 == t) {
            continue;
        }
        let old: Vec<Entity> = w.get::<Children>(e).map(|c| c.0.clone()).unwrap_or_default();
        for c in old {
            if w.has::<FromModel>(c) {
                w.despawn(c);
            }
        }
        w.insert(e, BuiltTree(t.clone()));
        let (bark, leaves) = t.meshes(&t.make());
        for (name, mesh, color, two_sided) in [("Bark", bark, t.bark, false), ("Leaves", leaves, t.leaf, true)] {
            if mesh.indices.is_empty() {
                continue;
            }
            let material = Material { color, roughness: 0.9, double_sided: two_sided, sway: if two_sided { 0.6 } else { 0.1 }, ..Material::default() };
            let c = w.spawn_named(name, Transform::default());
            w.insert(c, FromModel);
            let as_detail = t.detail.then(|| hearth_detail::build(&detail_mesh(&mesh)).map_err(|e| format!("tree {name}: {e}")).and_then(|d| renderer.add_detail(d)));
            match as_detail {
                Some(Ok(id)) => w.insert(c, crate::Detailed { detail: id, material, max_pixels: 1.0 }),
                other => {
                    if let Some(Err(err)) = other {
                        notes.push(err);
                    }
                    match renderer.add_mesh(&mesh) {
                        Ok(id) => w.insert(c, Model { mesh: id, material }),
                        Err(err) => notes.push(format!("tree {name}: {err}")),
                    }
                }
            }
            let _ = w.set_parent(c, Some(e));
        }
    }
    notes
}
