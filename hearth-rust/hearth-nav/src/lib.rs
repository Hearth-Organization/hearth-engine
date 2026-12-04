//! Navigation (Recast's job, in Rust): a map of where a walker of a given size can stand, found by sampling the
//! level with physics rays (floors stacked above each other included), kept back from walls by the walker's width,
//! never stepping off ledges higher than it can climb; the shortest way between two places (A*), straightened so
//! walkers go in straight lines; and `Navigator`, which walks a `Walker` along it. Links (Recast's off-mesh
//! links) join places walking can't: a jump across a gap, a ladder up a wall, a drop off a ledge; the way there
//! uses them, and a `Navigator` crosses them (climbing, jumping in an arc, dropping).

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

use glam::Vec3;
use hearth_game::Walker;
use hearth_physics::Physics;
use hearth_world::{Entity, Transform, World};
use serde::{Deserialize, Serialize};

pub mod hunt;

/// The size and reach of what's walking.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Agent {
    /// Kept this far from walls (metres).
    pub radius: f32,
    /// Needs this much room above the floor.
    pub height: f32,
    /// Steps up or down at most this.
    pub step: f32,
}

impl Default for Agent {
    fn default() -> Agent {
        Agent { radius: 0.35, height: 1.8, step: 0.35 }
    }
}

/// One floor in one cell: its height.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Spot {
    z: f32,
    open: bool,
}

/// A place on the map: cell (x, y) and which floor there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Node {
    pub x: i32,
    pub y: i32,
    pub floor: u8,
}

#[derive(Clone)]
pub struct NavMap {
    pub agent: Agent,
    pub cell: f32,
    origin: Vec3,
    w: i32,
    h: i32,
    /// Floors in each cell, lowest first.
    cells: Vec<Vec<Spot>>,
    links: Vec<MapLink>,
    /// The top of the box it samples (rays start there).
    top: f32,
}

/// How a link is crossed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LinkKind {
    /// Leapt across in an arc (a gap, a fence).
    Jump,
    /// Climbed straight up or down (a ladder, a vent's rungs).
    Ladder,
    /// Dropped off a ledge (one way only, unless it's also given the other way as something else).
    Drop,
}

#[derive(Clone, Copy, Debug)]
struct MapLink {
    from: Node,
    to: Node,
    kind: LinkKind,
    cost: f32,
}

/// A step along a way: where to, and how (None: walking).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hop {
    pub to: Vec3,
    pub by: Option<LinkKind>,
}

const MAX_FLOORS: usize = 8;

impl NavMap {
    /// Samples the level between `min` and `max` (corners of a box) every `cell` metres. Physics must have
    /// stepped once since the level's solid things were added.
    pub fn build(physics: &Physics, min: Vec3, max: Vec3, cell: f32, agent: Agent) -> NavMap {
        let cell = cell.max(0.05);
        let w = (((max.x - min.x) / cell).ceil() as i32).max(1);
        let h = (((max.y - min.y) / cell).ceil() as i32).max(1);
        // Each row on its own core (physics answers rays from many threads at once).
        let rows: Vec<i32> = (0..h).collect();
        let cells: Vec<Vec<Spot>> = hearth_game::jobs::par_map(&rows, |&y| {
            let mut row = Vec::with_capacity(w as usize);
            for x in 0..w {
                row.push(column(physics, min, max, cell, &agent, x, y));
            }
            row
        })
        .into_iter()
        .flatten()
        .collect();
        let mut map = NavMap { agent, cell, origin: min, w, h, cells, links: Vec::new(), top: max.z };
        map.keep_from_walls();
        map
    }

    fn at(&self, x: i32, y: i32) -> &[Spot] {
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            return &[];
        }
        &self.cells[(y * self.w + x) as usize]
    }

    /// The floor next door that a walker on `z` can step to.
    fn step_to(&self, x: i32, y: i32, z: f32) -> Option<u8> {
        self.at(x, y).iter().enumerate().filter(|(_, s)| s.open && (s.z - z).abs() <= self.agent.step).min_by(|a, b| (a.1.z - z).abs().total_cmp(&(b.1.z - z).abs())).map(|(i, _)| i as u8)
    }

    /// Closes floor spots within the walker's radius of a wall or a drop.
    fn keep_from_walls(&mut self) {
        let closed = self.near_walls([0, 0, self.w - 1, self.h - 1]);
        for (x, y, f) in closed {
            self.cells[(y * self.w + x) as usize][f].open = false;
        }
    }

    /// Samples part of the level again (a door shut, a crate pushed into a corridor, a wall knocked down): the
    /// cells between `lo` and `hi`, and the walker's width round them. Physics must have stepped since the change.
    /// Links whose ends are gone are dropped. Gives how many cells changed.
    pub fn rebuild(&mut self, physics: &Physics, lo: Vec3, hi: Vec3) -> usize {
        let reach = (self.agent.radius / self.cell).ceil() as i32;
        let cell_of = |p: Vec3| (((p.x - self.origin.x) / self.cell).floor() as i32, ((p.y - self.origin.y) / self.cell).floor() as i32);
        let ((ax, ay), (bx, by)) = (cell_of(lo.min(hi)), cell_of(lo.max(hi)));
        let clamp = |x0: i32, y0: i32, x1: i32, y1: i32| [x0.max(0), y0.max(0), x1.min(self.w - 1), y1.min(self.h - 1)];
        // Kept from walls again: the box and a walker's width round it. Sampled: a walker's width more, so those
        // have their real neighbours; the outer ring is put back as it was.
        let inner = clamp(ax - reach - 1, ay - reach - 1, bx + reach + 1, by + reach + 1);
        let outer = clamp(inner[0] - reach - 1, inner[1] - reach - 1, inner[2] + reach + 1, inner[3] + reach + 1);
        if inner[0] > inner[2] || inner[1] > inner[3] {
            return 0;
        }
        let mut before = std::collections::HashMap::new();
        let mins = Vec3::new(self.origin.x, self.origin.y, self.origin.z);
        let tops = Vec3::new(self.origin.x + self.w as f32 * self.cell, self.origin.y + self.h as f32 * self.cell, self.top);
        for y in outer[1]..=outer[3] {
            for x in outer[0]..=outer[2] {
                let i = (y * self.w + x) as usize;
                before.insert((x, y), self.cells[i].clone());
                self.cells[i] = column(physics, mins, tops, self.cell, &self.agent, x, y);
            }
        }
        let closed = self.near_walls(inner);
        for (x, y, f) in closed {
            self.cells[(y * self.w + x) as usize][f].open = false;
        }
        let mut changed = 0;
        for ((x, y), old) in before {
            let i = (y * self.w + x) as usize;
            let in_inner = x >= inner[0] && x <= inner[2] && y >= inner[1] && y <= inner[3];
            if !in_inner {
                self.cells[i] = old;
            } else if self.cells[i] != old {
                changed += 1;
            }
        }
        // Links to floors that are gone (or closed) go too.
        let ok = |n: Node, m: &NavMap| m.at(n.x, n.y).get(n.floor as usize).is_some_and(|s| s.open);
        let links = std::mem::take(&mut self.links);
        self.links = links.into_iter().filter(|l| ok(l.from, self) && ok(l.to, self)).collect();
        changed
    }

    /// The floor spots in a box of cells ([x0, y0, x1, y1]) within the walker's radius of a wall or a drop.
    fn near_walls(&self, [x0, y0, x1, y1]: [i32; 4]) -> Vec<(i32, i32, usize)> {
        let reach = (self.agent.radius / self.cell).ceil() as i32;
        let mut closed = Vec::new();
        for y in y0..=y1 {
            for x in x0..=x1 {
                for (f, s) in self.at(x, y).iter().enumerate() {
                    if !s.open {
                        continue;
                    }
                    'near: for dy in -reach..=reach {
                        for dx in -reach..=reach {
                            if (dx * dx + dy * dy) as f32 * self.cell * self.cell > (self.agent.radius + self.cell * 0.5).powi(2) {
                                continue;
                            }
                            if self.step_to(x + dx, y + dy, s.z).is_none() {
                                closed.push((x, y, f));
                                break 'near;
                            }
                        }
                    }
                }
            }
        }
        closed
    }

    /// The map spot nearest a place (the floor closest below or at its height).
    pub fn node_at(&self, p: Vec3) -> Option<Node> {
        let x = ((p.x - self.origin.x) / self.cell).floor() as i32;
        let y = ((p.y - self.origin.y) / self.cell).floor() as i32;
        // This cell, else the nearest open one close by.
        for r in 0i32..6 {
            let mut best: Option<(f32, Node)> = None;
            for dy in -r..=r {
                for dx in -r..=r {
                    if dx.abs().max(dy.abs()) != r {
                        continue;
                    }
                    for (f, s) in self.at(x + dx, y + dy).iter().enumerate() {
                        if !s.open || s.z > p.z + self.agent.step + 0.5 {
                            continue;
                        }
                        let d = (p.z - s.z).abs() + (dx * dx + dy * dy) as f32 * self.cell;
                        if best.is_none_or(|(b, _)| d < b) {
                            best = Some((d, Node { x: x + dx, y: y + dy, floor: f as u8 }));
                        }
                    }
                }
            }
            if let Some((_, n)) = best {
                return Some(n);
            }
        }
        None
    }

    /// Where a map spot is (its middle, on the floor).
    pub fn place(&self, n: Node) -> Vec3 {
        let z = self.at(n.x, n.y).get(n.floor as usize).map(|s| s.z).unwrap_or(self.origin.z);
        Vec3::new(self.origin.x + (n.x as f32 + 0.5) * self.cell, self.origin.y + (n.y as f32 + 0.5) * self.cell, z)
    }

    pub fn walkable(&self, p: Vec3) -> bool {
        self.node_at(p).is_some_and(|n| (self.place(n).z - p.z).abs() < self.agent.step + 0.5 && self.place(n).truncate().distance(p.truncate()) < self.cell)
    }

    /// Joins two places walking can't (both must be on the map): a jump, a ladder, a drop. `both_ways` for
    /// jumps and ladders that go back too. Gives what's wrong when an end isn't on the map.
    pub fn add_link(&mut self, from: Vec3, to: Vec3, kind: LinkKind, both_ways: bool) -> Result<(), String> {
        let a = self.node_at(from).filter(|n| self.place(*n).distance(from) < self.agent.height).ok_or_else(|| format!("the link's start {from} isn't on the map"))?;
        let b = self.node_at(to).filter(|n| self.place(*n).distance(to) < self.agent.height).ok_or_else(|| format!("the link's end {to} isn't on the map"))?;
        // Crossing costs more than walking as far (so a walk round that's not much longer is taken instead).
        let cost = self.place(a).distance(self.place(b)) * match kind {
            LinkKind::Jump => 2.0,
            LinkKind::Ladder => 2.5,
            LinkKind::Drop => 1.5,
        };
        self.links.push(MapLink { from: a, to: b, kind, cost });
        if both_ways && kind != LinkKind::Drop {
            self.links.push(MapLink { from: b, to: a, kind, cost });
        }
        Ok(())
    }

    /// How many links the map has (each way counted).
    pub fn link_count(&self) -> usize {
        self.links.len()
    }

    fn link(&self, a: Node, b: Node) -> Option<LinkKind> {
        self.links.iter().find(|l| l.from == a && l.to == b).map(|l| l.kind)
    }

    fn neighbours(&self, n: Node) -> Vec<(Node, f32)> {
        let mut out: Vec<(Node, f32)> = self.walk_neighbours(n).collect();
        out.extend(self.links.iter().filter(|l| l.from == n).map(|l| (l.to, l.cost)));
        out
    }

    fn walk_neighbours(&self, n: Node) -> impl Iterator<Item = (Node, f32)> + '_ {
        let z = self.place(n).z;
        const D: [(i32, i32, f32); 8] = [(1, 0, 1.0), (-1, 0, 1.0), (0, 1, 1.0), (0, -1, 1.0), (1, 1, std::f32::consts::SQRT_2), (1, -1, std::f32::consts::SQRT_2), (-1, 1, std::f32::consts::SQRT_2), (-1, -1, std::f32::consts::SQRT_2)];
        D.iter().filter_map(move |&(dx, dy, cost)| {
            let f = self.step_to(n.x + dx, n.y + dy, z)?;
            // Diagonals only when both sides are open too (no cutting corners).
            if dx != 0 && dy != 0 && (self.step_to(n.x + dx, n.y, z).is_none() || self.step_to(n.x, n.y + dy, z).is_none()) {
                return None;
            }
            Some((Node { x: n.x + dx, y: n.y + dy, floor: f }, cost * self.cell))
        })
    }

    /// The shortest way from `from` to `to`, as places to walk through (straightened). None when there's no way.
    pub fn path(&self, from: Vec3, to: Vec3) -> Option<Vec<Vec3>> {
        self.hops(from, to).map(|h| h.into_iter().map(|h| h.to).collect())
    }

    /// The shortest way, saying how each step is taken (walking, or across a link).
    pub fn hops(&self, from: Vec3, to: Vec3) -> Option<Vec<Hop>> {
        let (a, b) = (self.node_at(from)?, self.node_at(to)?);
        let mut open = BinaryHeap::new();
        let mut came: HashMap<Node, Node> = HashMap::new();
        let mut cost: HashMap<Node, f32> = HashMap::new();
        let guess = |n: Node| self.place(n).distance(self.place(b));
        cost.insert(a, 0.0);
        open.push(Open { f: guess(a), node: a });
        let mut visited = 0;
        while let Some(Open { node, .. }) = open.pop() {
            if node == b {
                let mut nodes = vec![b];
                let mut cur = b;
                while let Some(&p) = came.get(&cur) {
                    nodes.push(p);
                    cur = p;
                }
                nodes.reverse();
                // Straightened between links; each link kept as its own step.
                let mut hops = vec![Hop { to: self.place(nodes[0]), by: None }];
                let mut start = 0;
                for k in 0..nodes.len() {
                    let crossing = (k + 1 < nodes.len()).then(|| self.link(nodes[k], nodes[k + 1])).flatten().filter(|_| !self.walk_neighbours(nodes[k]).any(|(n, _)| n == nodes[k + 1]));
                    if crossing.is_some() || k + 1 == nodes.len() {
                        hops.extend(self.straighten(&nodes[start..=k]).into_iter().skip(1).map(|n| Hop { to: self.place(n), by: None }));
                        if let Some(kind) = crossing {
                            hops.push(Hop { to: self.place(nodes[k + 1]), by: Some(kind) });
                            start = k + 1;
                        }
                    }
                }
                if let Some(last) = hops.last_mut() {
                    last.to = Vec3::new(to.x, to.y, last.to.z);
                }
                return Some(hops);
            }
            visited += 1;
            if visited > 400_000 {
                return None;
            }
            let g = cost[&node];
            for (next, step) in self.neighbours(node) {
                let ng = g + step;
                if cost.get(&next).is_none_or(|&c| ng < c) {
                    cost.insert(next, ng);
                    came.insert(next, node);
                    open.push(Open { f: ng + guess(next), node: next });
                }
            }
        }
        None
    }

    /// Can a walker go straight from `a` to `b` on the map (every cell on the line open and stepped to)?
    fn straight(&self, a: Node, b: Node) -> bool {
        if a.floor != b.floor && self.place(a).z != self.place(b).z && (self.place(a).z - self.place(b).z).abs() > self.agent.step * 4.0 {
            return false;
        }
        let (x0, y0, x1, y1) = (a.x as f32 + 0.5, a.y as f32 + 0.5, b.x as f32 + 0.5, b.y as f32 + 0.5);
        let n = ((x1 - x0).abs().max((y1 - y0).abs()) * 3.0).ceil() as i32;
        let mut z = self.place(a).z;
        let mut prev = (a.x, a.y);
        for k in 1..=n.max(1) {
            let t = k as f32 / n.max(1) as f32;
            // Check a walker's width either side of the line too (the map is already shrunk by the radius).
            let (cx, cy) = ((x0 + (x1 - x0) * t).floor() as i32, (y0 + (y1 - y0) * t).floor() as i32);
            if (cx, cy) == prev {
                continue;
            }
            match self.step_to(cx, cy, z) {
                Some(f) => z = self.at(cx, cy)[f as usize].z,
                None => return false,
            }
            // Moving diagonally between cells: both side cells must be open.
            if cx != prev.0 && cy != prev.1 && (self.step_to(cx, prev.1, z).is_none() || self.step_to(prev.0, cy, z).is_none()) {
                return false;
            }
            prev = (cx, cy);
        }
        true
    }

    fn straighten(&self, nodes: &[Node]) -> Vec<Node> {
        let mut out = vec![nodes[0]];
        let mut i = 0;
        while i < nodes.len() - 1 {
            let mut j = nodes.len() - 1;
            while j > i + 1 && !self.straight(nodes[i], nodes[j]) {
                j -= 1;
            }
            out.push(nodes[j]);
            i = j;
        }
        out
    }

    /// Every spot a walker can stand on (each cell's middle, on its floor), for drawing the map.
    pub fn spots(&self) -> Vec<Vec3> {
        let mut out = Vec::new();
        for y in 0..self.h {
            for x in 0..self.w {
                for (f, s) in self.at(x, y).iter().enumerate() {
                    if s.open {
                        out.push(self.place(Node { x, y, floor: f as u8 }));
                    }
                }
            }
        }
        out
    }

    /// The map's corner (lowest x and y), and how many cells across and along.
    pub fn grid(&self) -> (Vec3, i32, i32) {
        (self.origin, self.w, self.h)
    }

    /// A walker can stand somewhere in the cell (on any floor).
    pub fn open_at(&self, x: i32, y: i32) -> bool {
        self.at(x, y).iter().any(|s| s.open)
    }

    /// How many map spots a walker can stand on.
    pub fn open_count(&self) -> usize {
        self.cells.iter().flatten().filter(|s| s.open).count()
    }

    /// How many floors there are in the cell at a place.
    pub fn floors_at(&self, p: Vec3) -> usize {
        let x = ((p.x - self.origin.x) / self.cell).floor() as i32;
        let y = ((p.y - self.origin.y) / self.cell).floor() as i32;
        self.at(x, y).len()
    }
}


/// Every floor in one map cell, lowest first.
fn column(physics: &Physics, min: Vec3, max: Vec3, cell: f32, agent: &Agent, x: i32, y: i32) -> Vec<Spot> {
    let c = Vec3::new(min.x + (x as f32 + 0.5) * cell, min.y + (y as f32 + 0.5) * cell, max.z);
    // Down from the top: every surface we pass is a floor if something stands on it (ray goes on).
    let mut from = c;
    let mut floors = Vec::new();
    let mut left = max.z - min.z;
    while floors.len() < MAX_FLOORS && left > 0.0 {
        let Some((_, d)) = physics.ray(from, Vec3::NEG_Z, left, None) else { break };
        let z = from.z - d;
        // Room above: up from just over the floor to whatever's overhead.
        let up = Vec3::new(c.x, c.y, z + 0.05);
        let room = physics.ray(up, Vec3::Z, agent.height, None).map(|(_, r)| r + 0.05).unwrap_or(f32::INFINITY);
        floors.push(Spot { z, open: room >= agent.height });
        // Carry on below this surface (through its thickness).
        let mut below = z - 0.02;
        let mut tries = 0;
        while tries < 50 {
            match physics.ray(Vec3::new(c.x, c.y, below), Vec3::Z, 0.01, None) {
                Some(_) => below -= 0.05,
                None => break,
            }
            tries += 1;
        }
        left -= from.z - below;
        from = Vec3::new(c.x, c.y, below);
    }
    floors.reverse();
    floors
}

#[derive(PartialEq)]
struct Open {
    f: f32,
    node: Node,
}
impl Eq for Open {}
impl PartialOrd for Open {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Open {
    fn cmp(&self, o: &Self) -> Ordering {
        o.f.total_cmp(&self.f).then_with(|| o.node.cmp(&self.node))
    }
}

/// Walks a `Walker` to a place along the map (monsters, people). Saved in levels.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Navigator {
    pub target: Option<Vec3>,
    /// Metres a second.
    pub speed: f32,
    /// Close enough (metres).
    pub arrive: f32,
    #[serde(skip)]
    pub path: Vec<Vec3>,
    #[serde(skip)]
    planned_for: Option<Vec3>,
    /// No way there (cleared when the target changes).
    #[serde(skip)]
    pub stuck: bool,
    /// Room kept round it (metres): walkers closer than this steer apart instead of walking into each other.
    pub room: f32,
    /// How each point of `path` is reached (None: walking).
    #[serde(skip)]
    pub by: Vec<Option<LinkKind>>,
    /// Crossing a link now.
    #[serde(skip)]
    pub crossing: Option<Crossing>,
}

/// A link being crossed: from where to where, how, and how far along (0 to 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crossing {
    pub from: Vec3,
    pub to: Vec3,
    pub kind: LinkKind,
    pub along: f32,
    /// Seconds it takes.
    pub seconds: f32,
}

impl Crossing {
    fn new(from: Vec3, to: Vec3, kind: LinkKind) -> Crossing {
        let d = to - from;
        let seconds = match kind {
            // Rungs at 1.5 m a second up or down, and the step on and off.
            LinkKind::Ladder => d.z.abs() / 1.5 + d.truncate().length() / 2.0 + 0.2,
            LinkKind::Jump => 0.35 + d.length() * 0.08,
            // Falling as things fall (from rest), with a little step off first.
            LinkKind::Drop => (2.0 * d.z.abs().max(0.05) / 9.8).sqrt() + 0.1,
        };
        Crossing { from, to, kind, along: 0.0, seconds: seconds.max(0.05) }
    }

    /// Where the feet are now.
    pub fn feet(&self) -> Vec3 {
        let t = self.along.clamp(0.0, 1.0);
        match self.kind {
            // Up the ladder first and then across onto the top (or across and down, going down).
            LinkKind::Ladder => {
                let up = self.to.z > self.from.z;
                let (z, flat) = if up { ((t / 0.85).min(1.0), ((t - 0.85) / 0.15).max(0.0)) } else { (((t - 0.15) / 0.85).max(0.0), (t / 0.15).min(1.0)) };
                let flat_at = self.from.truncate().lerp(self.to.truncate(), flat);
                flat_at.extend(self.from.z + (self.to.z - self.from.z) * z)
            }
            // An arc: half a metre over the higher end, plus a little for long jumps.
            LinkKind::Jump => {
                let lift = 0.5 + self.from.distance(self.to) * 0.1;
                self.from.lerp(self.to, t) + Vec3::Z * (4.0 * lift * t * (1.0 - t))
            }
            // Off the edge, then falling faster and faster.
            LinkKind::Drop => {
                let flat = self.from.truncate().lerp(self.to.truncate(), (t * 3.0).min(1.0));
                flat.extend(self.from.z + (self.to.z - self.from.z) * t * t)
            }
        }
    }
}

impl Default for Navigator {
    fn default() -> Navigator {
        Navigator { target: None, speed: 3.0, arrive: 0.4, path: Vec::new(), planned_for: None, stuck: false, room: 0.8, by: Vec::new(), crossing: None }
    }
}

impl Navigator {
    pub fn go_to(&mut self, p: Vec3) {
        self.target = Some(p);
    }

    pub fn arrived(&self) -> bool {
        self.target.is_none()
    }

    /// The system: needs the map as a world resource (`world.insert_resource(map)`). Plans when the target
    /// changes, then steers the walker point to point.
    pub fn system(w: &mut World) {
        let Some(map) = w.remove_resource::<NavMap>() else { return };
        let dt = w.resource::<hearth_world::Time>().map(|t| t.delta).unwrap_or(0.0);
        let half = map.agent.height * 0.5;
        let movers: Vec<Entity> = w.query::<Navigator>().map(|(e, _)| e).collect();
        let mut wishes: Vec<(Entity, Vec3, Vec3, f32, f32)> = Vec::new();
        for e in movers {
            let Some(at) = w.get::<Transform>(e).map(|t| t.translation) else { continue };
            let feet = at - Vec3::Z * (map.agent.height * 0.5);
            let Some(nav) = w.get_mut::<Navigator>(e) else { continue };
            let mut wish = Vec3::ZERO;
            // Crossing a link: carried along it (climbing, leaping, falling), not walking.
            if let Some(mut c) = nav.crossing {
                c.along += dt / c.seconds;
                let place = c.feet();
                if c.along >= 1.0 {
                    nav.crossing = None;
                    if !nav.path.is_empty() {
                        nav.path.remove(0);
                    }
                    if !nav.by.is_empty() {
                        nav.by.remove(0);
                    }
                } else {
                    nav.crossing = Some(c);
                }
                if let Some(t) = w.get_mut::<Transform>(e) {
                    t.translation = place + Vec3::Z * half;
                }
                if let Some(k) = w.get_mut::<Walker>(e) {
                    k.wish = Vec3::ZERO;
                    k.fall = 0.0;
                }
                continue;
            }
            if let Some(target) = nav.target {
                if nav.planned_for != Some(target) {
                    nav.planned_for = Some(target);
                    match map.hops(feet, target) {
                        Some(h) => {
                            nav.path = h.iter().map(|h| h.to).collect();
                            nav.by = h.iter().map(|h| h.by).collect();
                            nav.stuck = false;
                        }
                        None => {
                            nav.path.clear();
                            nav.by.clear();
                            nav.stuck = true;
                        }
                    }
                }
                // The next step is across a link: start crossing it from here.
                let link_next = match (nav.path.first(), nav.by.first()) {
                    (Some(&next), Some(&Some(kind))) => Some((next, kind)),
                    _ => None,
                };
                if let Some((next, kind)) = link_next {
                    nav.crossing = Some(Crossing::new(feet, next, kind));
                    if let Some(k) = w.get_mut::<Walker>(e) {
                        k.wish = Vec3::ZERO;
                    }
                    continue;
                }
                while let Some(&next) = nav.path.first() {
                    let to = (next - feet).truncate();
                    let last = nav.path.len() == 1;
                    if to.length() < if last { nav.arrive } else { map.cell.max(0.2) } {
                        nav.path.remove(0);
                        if !nav.by.is_empty() {
                            nav.by.remove(0);
                        }
                        // Next is a link: stop here and cross it on the next frame.
                        if nav.by.first().is_some_and(|b| b.is_some()) {
                            break;
                        }
                    } else {
                        wish = (to.normalize() * nav.speed).extend(0.0);
                        if last && to.length() < nav.speed * 0.25 {
                            wish *= to.length() / (nav.speed * 0.25);
                        }
                        break;
                    }
                }
                if nav.path.is_empty() && !nav.stuck {
                    nav.target = None;
                    nav.planned_for = None;
                }
            }
            wishes.push((e, feet, wish, nav.room.max(0.0), nav.speed));
        }
        // Walkers steer round each other: each is pushed away from the others within its room, harder the closer
        // they are (sideways when they meet head on, so they pass instead of pushing), never faster than it walks.
        for (i, &(e, at, wish, room, speed)) in wishes.iter().enumerate() {
            let mut away = Vec3::ZERO;
            for (j, &(_, other, other_wish, other_room, _)) in wishes.iter().enumerate() {
                let reach = room.max(other_room);
                let d = (at - other).truncate();
                let dist = d.length();
                if i == j || reach <= 0.0 || dist >= reach || (at.z - other.z).abs() > 1.5 {
                    continue;
                }
                let push = 1.0 - dist / reach;
                let dir = if dist > 1e-3 { d / dist } else { glam::Vec2::new(1.0, 0.0) };
                // Coming straight at each other: lean to the right (each its own right, so they pass).
                let side = if wish.truncate().length() > 1e-3 && wish.truncate().normalize().dot(-dir) > 0.7 && other_wish.truncate().dot(dir) > 0.0 { glam::Vec2::new(dir.y, -dir.x) * 0.5 } else { glam::Vec2::ZERO };
                away += ((dir + side) * push).extend(0.0);
            }
            let mut steer = wish + away * speed.max(0.5) * 1.5;
            steer.z = 0.0;
            if steer.length() > speed.max(0.5) {
                steer = steer.normalize() * speed.max(0.5);
            }
            if let Some(k) = w.get_mut::<Walker>(e) {
                k.wish = if away == Vec3::ZERO { wish } else { steer };
            }
        }
        w.insert_resource(map);
    }
}
