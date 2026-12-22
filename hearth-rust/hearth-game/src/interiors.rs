//! Rooms inside buildings, so a town's houses can be walked into: the walls built with real holes where the doors and
//! windows are (so what you see through a window from the street is the room behind it, and from inside, the street),
//! floors of boards, the upper floor on joists, a stair up through a well in it, partition walls with doorways, and
//! each room furnished for what it is: a common room with a hearth, a long table and a dresser of plates; a kitchen with
//! a worktable, shelves of jars and sacks; a bedroom with a bed, a chest, a wardrobe and a washstand; a second bedroom
//! with two beds and a desk. Lamps, candles and the hearth light them.
//!
//! The game builds a house's outside (its timber frame, shutters, roof) as it likes and hands this the shell: where its
//! storeys are, how thick the walls are, where the door and the windows go. Partition walls are moved so that they
//! never meet a window. Everything comes back in parts by what it is made of, for the game to give its own materials.
//!
//! Cost: a two-storey house's rooms are about 15,000 triangles and 11 lamps. Seen through its open door, Lanternhold's
//! square drew in 3.0 s against 2.8 s with the house shut (about 7%, on the CPU renderer: no graphics card here). So a
//! town should build the rooms only of the houses near the player (say within 40 m) and keep the rest as shells with
//! lit panes.

use glam::Vec3;
use hearth_render::{MeshData, Vertex};

/// A wall of a building, by the way it faces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    XMinus,
    XPlus,
    YMinus,
    YPlus,
}

impl Side {
    pub fn from_name(s: &str) -> Option<Side> {
        match s {
            "x-" => Some(Side::XMinus),
            "x+" => Some(Side::XPlus),
            "y-" => Some(Side::YMinus),
            "y+" => Some(Side::YPlus),
            _ => None,
        }
    }
    /// Out of the building.
    pub fn out(self) -> Vec3 {
        match self {
            Side::XMinus => -Vec3::X,
            Side::XPlus => Vec3::X,
            Side::YMinus => -Vec3::Y,
            Side::YPlus => Vec3::Y,
        }
    }
    /// Along the wall (x for the walls facing y, y for the walls facing x).
    pub fn along(self) -> Vec3 {
        match self {
            Side::XMinus | Side::XPlus => Vec3::Y,
            Side::YMinus | Side::YPlus => Vec3::X,
        }
    }
    pub const ALL: [Side; 4] = [Side::YMinus, Side::YPlus, Side::XMinus, Side::XPlus];
}

/// One storey: the height of its floor (where the walls stand), how tall it is, and its outer half-sizes across x and y.
#[derive(Clone, Copy, Debug)]
pub struct Storey {
    pub floor: f32,
    pub height: f32,
    pub half: [f32; 2],
}

/// A hole through an outer wall: a door or a window, on `side`, in storey `storey`, `at` along the wall from its
/// middle (metres, along `Side::along`), `half_width` each way, from `bottom` to `top` above the storey's floor.
#[derive(Clone, Copy, Debug)]
pub struct Opening {
    pub side: Side,
    pub storey: usize,
    pub at: f32,
    pub half_width: f32,
    pub bottom: f32,
    pub top: f32,
}

/// The building as its outside sees it.
#[derive(Clone, Debug)]
pub struct Shell {
    /// The middle of its footprint (x, y).
    pub center: [f32; 2],
    /// Bottom up.
    pub storeys: Vec<Storey>,
    /// How thick the outer walls are (metres).
    pub wall: f32,
    pub door: Opening,
    pub windows: Vec<Opening>,
}

/// Its colours.
#[derive(Clone, Copy, Debug)]
pub struct Style {
    /// The outer walls' plaster, and the rooms' (often a warmer white).
    pub plaster_out: [f32; 3],
    pub plaster_in: [f32; 3],
    /// Cloth: a blanket, a rug, a curtain, a cushion.
    pub cloth: [[f32; 3]; 4],
    pub seed: u64,
    /// The rooms laid out the other way round (the stair rising to the left, the hearth on the other side).
    pub mirror: bool,
    /// How far the front door stands open (radians, 0 shut).
    pub door_swing: f32,
}

/// A room, for cameras and for the game: its name and the box it fills.
#[derive(Clone, Debug)]
pub struct Room {
    pub name: &'static str,
    pub min: Vec3,
    pub max: Vec3,
}

/// What's built, by what it's made of.
#[derive(Default)]
pub struct InteriorParts {
    /// The outer walls' outside faces (plaster, around the holes).
    pub outer_walls: MeshData,
    /// Every wall's room side, the partitions, the ceilings' plaster.
    pub inner_walls: MeshData,
    /// Floorboards.
    pub floors: MeshData,
    /// Beams, joists, the stair, the door, window boards, frames.
    pub timber: MeshData,
    /// Furniture.
    pub furniture: MeshData,
    /// The hearths and their chimney breasts.
    pub stone: MeshData,
    /// Iron: the fire's dogs, hooks, a lantern's frame.
    pub iron: MeshData,
    /// The front door's iron straps: iron too, but kept apart, since they swing with the door through its doorway.
    pub door_iron: MeshData,
    /// Cloth and small things in their own colours.
    pub things: Vec<(MeshData, [f32; 3])>,
    /// What glows: flames, candle flames, the fire's embers.
    pub flames: MeshData,
    /// Lamps: place, colour, strength, reach.
    pub lights: Vec<(Vec3, [f32; 3], f32, f32)>,
    pub rooms: Vec<Room>,
    /// Space that must stay empty, as (min, max) boxes: the way through every door, the room side of every window, the
    /// ladder's climb. Nothing that stands or hangs in the rooms may reach into them (see `blocked`).
    pub keep_clear: Vec<(Vec3, Vec3, &'static str)>,
}

impl InteriorParts {
    /// What stands or hangs in the way of a door, a window or a ladder: one line for each box that something reaches
    /// into, naming what. Empty when every way through is clear.
    pub fn blocked(&self) -> Vec<String> {
        const THINGS: [&str; 20] = ["cloth 0", "cloth 1", "cloth 2", "cloth 3", "pots", "plates", "glazed plates", "books", "books", "books", "books", "books", "food", "greens", "brass", "wax", "water", "paper", "a small thing", "a small thing"];
        let mut meshes: Vec<(&str, &MeshData)> = vec![("furniture", &self.furniture), ("iron", &self.iron)];
        meshes.extend(self.things.iter().enumerate().map(|(k, (m, _))| (THINGS[k.min(19)], m)));
        let mut out = Vec::new();
        for &(lo, hi, what) in &self.keep_clear {
            for &(name, m) in &meshes {
                let hit = m.indices.chunks(3).enumerate().find_map(|(ti, t)| {
                    let [a, b, c] = [t[0], t[1], t[2]].map(|i| Vec3::from(m.vertices[i as usize].pos));
                    let (tlo, thi) = (a.min(b).min(c), a.max(b).max(c));
                    if tlo.cmpgt(hi).any() || thi.cmplt(lo).any() {
                        return None;
                    }
                    // points spread over the triangle: a shelf can cross a doorway with all its corners outside it
                    (0..=8).flat_map(|i| (0..=8 - i).map(move |j| (i, j))).map(|(i, j)| a + (b - a) * (i as f32 / 8.0) + (c - a) * (j as f32 / 8.0)).find(|p| p.cmpgt(lo).all() && p.cmplt(hi).all()).map(|p| (ti, p))
                });
                if let Some((ti, at)) = hit {
                    let (mid, half) = ((lo + hi) * 0.5, (hi - lo) * 0.5);
                    let rel = at - mid;
                    let (olo, ohi) = piece_bounds(m, ti);
                    let (oc, os) = ((olo + ohi) * 0.5 - mid, ohi - olo);
                    out.push(format!(
                        "{name} in {what}: {:+.2} {:+.2} {:+.2} from its middle (half size {:.2} {:.2} {:.2}); the piece is {:.2} x {:.2} x {:.2}, its middle at {:+.2} {:+.2} {:+.2} (at {:.2?})",
                        rel.x, rel.y, rel.z, half.x, half.y, half.z, os.x, os.y, os.z, oc.x, oc.y, oc.z, ((olo + ohi) * 0.5).to_array()
                    ));
                }
            }
        }
        out
    }
}

/// The bounds of the piece a triangle belongs to: every triangle joined to it by a shared corner (for naming what's in
/// the way).
fn piece_bounds(m: &MeshData, tri: usize) -> (Vec3, Vec3) {
    let key = |i: u32| {
        let p = Vec3::from(m.vertices[i as usize].pos) * 500.0;
        (p.x.round() as i64, p.y.round() as i64, p.z.round() as i64)
    };
    let mut by_corner: std::collections::HashMap<(i64, i64, i64), Vec<usize>> = std::collections::HashMap::new();
    for (t, c) in m.indices.chunks(3).enumerate() {
        for &i in c {
            by_corner.entry(key(i)).or_default().push(t);
        }
    }
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    let mut seen = vec![false; m.indices.len() / 3];
    let mut todo = vec![tri];
    seen[tri] = true;
    while let Some(t) = todo.pop() {
        for &i in &m.indices[t * 3..t * 3 + 3] {
            let p = Vec3::from(m.vertices[i as usize].pos);
            lo = lo.min(p);
            hi = hi.max(p);
            for &u in &by_corner[&key(i)] {
                if !seen[u] {
                    seen[u] = true;
                    todo.push(u);
                }
            }
        }
    }
    (lo, hi)
}

/// A box of space to keep clear, from two opposite corners.
fn keep(v: &mut Vec<(Vec3, Vec3, &'static str)>, a: Vec3, b: Vec3, what: &'static str) {
    v.push((a.min(b), a.max(b), what));
}

/// A box: middle, and three half-axes.
pub fn add_box(m: &mut MeshData, c: Vec3, a: Vec3, b: Vec3, h: Vec3) {
    let faces = [(a, b, h), (-a, h, b), (b, h, a), (-b, a, h), (h, a, b), (-h, b, a)];
    for (n, u, v) in faces {
        let base = m.vertices.len() as u32;
        let nn = n.normalize_or_zero();
        // picture coordinates in metres (one repeat every 1.3 m), the first along the face's longer side, so a wood
        // picture's grain runs along a post, a leg or a plank as wood does
        let long_u = u.length() >= v.length();
        for (su, sv) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let p = c + n + u * su + v * sv;
            let (pu, pv) = (su * u.length() / 1.3, sv * v.length() / 1.3);
            m.vertices.push(Vertex { pos: p.to_array(), normal: nn.to_array(), uv: if long_u { [pu, pv] } else { [pv, pu] } });
        }
        let (p0, p1, p2) = (c + n - u - v, c + n + u - v, c + n + u + v);
        if (p1 - p0).cross(p2 - p0).dot(n) >= 0.0 {
            m.indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        } else {
            m.indices.extend([base, base + 2, base + 1, base, base + 3, base + 2]);
        }
    }
}

/// A box from its eight corners: the first four one face going round, the last four the opposite face in the same
/// order. Faces turn outward whatever the order.
pub fn corner_box(m: &mut MeshData, p: [Vec3; 8]) {
    let mid = p.iter().copied().sum::<Vec3>() / 8.0;
    for f in [[0usize, 1, 2, 3], [4, 5, 6, 7], [0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6], [3, 0, 4, 7]] {
        let q = f.map(|i| p[i]);
        let mut n = (q[1] - q[0]).cross(q[2] - q[0]).normalize_or_zero();
        let flip = n.dot((q[0] + q[2]) * 0.5 - mid) < 0.0;
        if flip {
            n = -n;
        }
        let base = m.vertices.len() as u32;
        for (k, v) in q.iter().enumerate() {
            m.vertices.push(Vertex { pos: v.to_array(), normal: n.to_array(), uv: [if k == 1 || k == 2 { 1.0 } else { 0.0 }, if k >= 2 { 1.0 } else { 0.0 }] });
        }
        if flip { m.indices.extend([base, base + 2, base + 1, base, base + 3, base + 2]) } else { m.indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]) }
    }
}

/// A turned shape (a jar, a jug, a bowl, a barrel): a profile of (radius, height) round the upright at `at`.
pub fn lathe(m: &mut MeshData, at: Vec3, prof: &[(f32, f32)], scale: f32) {
    let segs = 14u32;
    let base = m.vertices.len() as u32;
    for (k, &(r, z)) in prof.iter().enumerate() {
        let (pr, pz) = if k > 0 { prof[k - 1] } else { (r, z - 0.01) };
        let slope = (r - pr, z - pz);
        for j in 0..segs {
            let a = j as f32 / segs as f32 * std::f32::consts::TAU;
            let d = Vec3::new(a.cos(), a.sin(), 0.0);
            let n = (d * slope.1 - Vec3::Z * slope.0).normalize_or(d);
            m.vertices.push(Vertex { pos: (at + d * r * scale + Vec3::Z * z * scale).to_array(), normal: n.to_array(), uv: [j as f32 / segs as f32, z] });
        }
    }
    for i in 0..prof.len() as u32 - 1 {
        for j in 0..segs {
            let (a, b) = (base + i * segs + j, base + i * segs + (j + 1) % segs);
            let (c, d) = (a + segs, b + segs);
            m.indices.extend([a, b, d, a, d, c]);
        }
    }
}

fn hash(a: u64, b: u64) -> f32 {
    let mut h = a.wrapping_mul(0x9E3779B97F4A7C15) ^ b.wrapping_mul(0xC2B2AE3D27D4EB4F);
    h ^= h >> 31;
    h = h.wrapping_mul(0xD6E8FEB86659FD93);
    h ^= h >> 32;
    (h & 0xFFFFFF) as f32 / 0xFFFFFF as f32
}

/// A wall from `-len` to `len` along `along` about `mid` (a point on its face's middle line at the floor), `height`
/// tall, `thick` through (centred on `mid`), with holes (at, half width, bottom, top). Its two halves through go to
/// `out_m` (the side facing `out`) and `in_m`.
#[allow(clippy::too_many_arguments)]
fn holed_wall(out_m: &mut MeshData, in_m: &mut MeshData, mid: Vec3, along: Vec3, out: Vec3, len: f32, height: f32, thick: f32, holes: &[(f32, f32, f32, f32)]) {
    let mut holes: Vec<(f32, f32, f32, f32)> = holes.iter().copied().filter(|h| h.0 + h.1 > -len && h.0 - h.1 < len).collect();
    holes.sort_by(|a, b| a.0.total_cmp(&b.0));
    // Cut into a grid at every hole's edges, so neighbouring pieces share whole edges: no cracks of light at the
    // joins, no two faces in one plane, no corner of one piece in the middle of another's edge.
    let mut cuts_a = vec![-len, len];
    let mut cuts_z = vec![0.0, height];
    for &(at, hw, bottom, top) in &holes {
        cuts_a.extend([(at - hw).clamp(-len, len), (at + hw).clamp(-len, len)]);
        cuts_z.extend([bottom.clamp(0.0, height), top.clamp(0.0, height)]);
    }
    for v in [&mut cuts_a, &mut cuts_z] {
        v.sort_by(|a, b| a.total_cmp(b));
        v.dedup_by(|a, b| (*a - *b).abs() < 0.002);
    }
    for w in cuts_a.windows(2) {
        for v in cuts_z.windows(2) {
            let (a0, a1, z0, z1) = (w[0], w[1], v[0], v[1]);
            let (am, zm) = ((a0 + a1) * 0.5, (z0 + z1) * 0.5);
            if holes.iter().any(|&(at, hw, bottom, top)| (am - at).abs() < hw && zm > bottom && zm < top) {
                continue;
            }
            // every corner worked out from the cut values alone, so neighbouring pieces meet exactly (no pinholes)
            let at = |a: f32, z: f32, t: f32| mid + along * a + Vec3::Z * z + out * t;
            for (m, t0, t1) in [(&mut *out_m, 0.0, thick * 0.5), (&mut *in_m, -thick * 0.5, 0.0)] {
                corner_box(m, [at(a0, z0, t0), at(a1, z0, t0), at(a1, z1, t0), at(a0, z1, t0), at(a0, z0, t1), at(a1, z0, t1), at(a1, z1, t1), at(a0, z1, t1)]);
            }
        }
    }
}

/// Moves a partition's place `p` (along a wall) off the windows in that wall, keeping between `lo` and `hi`.
fn clear_of(p: f32, holes: &[(f32, f32)], half: f32, lo: f32, hi: f32) -> f32 {
    let hits = |q: f32| holes.iter().any(|&(at, hw)| (q - at).abs() < hw + half + 0.08);
    if !hits(p) {
        return p;
    }
    for k in 1..60 {
        for s in [1.0f32, -1.0] {
            let q = p + s * k as f32 * 0.1;
            if q > lo && q < hi && !hits(q) {
                return q;
            }
        }
    }
    p
}

/// A house's frame: its middle, the door's way (out), the way along the door's wall, so rooms can be laid out as
/// "across" (along the door's wall) and "deep" (towards the door).
struct Frame {
    c: Vec3,
    across: Vec3,
    front: Vec3,
}

impl Frame {
    fn at(&self, a: f32, d: f32, z: f32) -> Vec3 {
        self.c + self.across * a + self.front * d + Vec3::Z * z
    }
}

/// Builds the walls with their holes, the floors, the stair, the rooms and their furniture.
pub fn build(shell: &Shell, style: &Style) -> InteriorParts {
    let mut p = InteriorParts::default();
    let r = |k: u64| hash(style.seed, k);
    let c = Vec3::new(shell.center[0], shell.center[1], 0.0);
    let t = shell.wall;
    let mut cloth: Vec<MeshData> = (0..4).map(|_| MeshData::default()).collect();
    let mut pots = MeshData::default();
    let mut plates = MeshData::default();
    // the plates kept for show on the dresser and the rack: glazed blue
    let mut glazed = MeshData::default();
    // books in five bindings: red, green, blue, brown leather, ochre
    let mut books: Vec<MeshData> = (0..BOOK_COLOURS.len()).map(|_| MeshData::default()).collect();
    let mut food = MeshData::default();
    let mut greens = MeshData::default();
    let brass = MeshData::default();
    let mut water = MeshData::default();
    let mut paper = MeshData::default();
    // sacks of flour and meal: undyed sacking
    let mut sacking = MeshData::default();
    let mut wax = MeshData::default();

    // ---- the outer walls, storey by storey, holed where the doors and windows are
    for (si, st) in shell.storeys.iter().enumerate() {
        let [hx, hy] = st.half;
        for side in Side::ALL {
            let (out, along) = (side.out(), side.along());
            let half_out = if out.x != 0.0 { hx } else { hy };
            // the walls facing y run the whole width; the walls facing x fit between them
            let len = if out.y != 0.0 { if along.x != 0.0 { hx } else { hy } } else { hy - t * 0.5 + 0.02 };
            let mid = Vec3::new(c.x, c.y, st.floor) + out * (half_out - t * 0.5);
            let mut holes: Vec<(f32, f32, f32, f32)> = shell.windows.iter().filter(|w| w.side == side && w.storey == si).map(|w| (w.at, w.half_width, w.bottom, w.top)).collect();
            let d = shell.door;
            if d.side == side && d.storey == si {
                holes.push((d.at, d.half_width, d.bottom, d.top));
            }
            holed_wall(&mut p.outer_walls, &mut p.inner_walls, mid, along, out, len, st.height, t, &holes);
            // in front of each hole, room side: a window's depth of sill, a door's swing and the step through it
            for &(at, hw, bottom, top) in &holes {
                let into = if bottom < 0.2 { 0.95 } else { 0.28 };
                let face = mid - out * (t * 0.5) + along * at + Vec3::Z * st.floor;
                keep(&mut p.keep_clear, face + along * (hw - 0.04) + Vec3::Z * if bottom < 0.2 { 0.2 } else { bottom + 0.22 }, face - along * (hw - 0.04) - out * into + Vec3::Z * (top - 0.04), if bottom < 0.2 { "the front door" } else { "a window" });
            }
            // a skirting board along its foot inside, broken at the door
            let skirt_holes: Vec<(f32, f32, f32, f32)> = holes.iter().filter(|h| h.2 < 0.2).map(|h| (h.0, h.1, 0.0, 1.0)).collect();
            let inner_len = if out.y != 0.0 { len - t } else { len };
            holed_wall(&mut p.timber, &mut MeshData::default(), mid - out * (t * 0.5 + 0.015) + Vec3::Z * 0.12, along, out, inner_len, 0.14, 0.03, &skirt_holes);
            // the holes' insides: boards round each window and door (sill, head, jambs)
            for &(at, hw, bottom, top) in &holes {
                let face = mid + along * at;
                let deep = t * 0.5 - 0.012;
                if bottom > 0.01 {
                    // the sill: a board in the hole's foot, jutting into the room
                    add_box(&mut p.timber, face - out * 0.04 + Vec3::Z * (bottom + 0.02), along * (hw + 0.05), out * (deep + 0.04), Vec3::Z * 0.022);
                }
                add_box(&mut p.timber, face + Vec3::Z * (top - 0.022), along * hw, out * deep, Vec3::Z * 0.022);
                for e in [-1.0f32, 1.0] {
                    add_box(&mut p.timber, face + along * e * (hw - 0.022) + Vec3::Z * (bottom + top) * 0.5, along * 0.022, out * deep, Vec3::Z * (top - bottom) * 0.5);
                }
            }
        }
    }

    // ---- the layout, in the door's frame
    let d = shell.door;
    let f = Frame { c, across: d.side.along() * if style.mirror { -1.0 } else { 1.0 }, front: d.side.out() };
    let halves = |st: &Storey| {
        let (ha, hd) = if f.front.x != 0.0 { (st.half[1], st.half[0]) } else { (st.half[0], st.half[1]) };
        (ha - t, hd - t)
    };
    // windows by wall, in this frame: (on which wall, storey, place along that wall in "across" or "deep" terms)
    let windows_on = |storey: usize, wall: &str| -> Vec<(f32, f32)> {
        shell
            .windows
            .iter()
            .chain(std::iter::once(&shell.door))
            .filter(|w| w.storey == storey)
            .filter(|w| {
                let o = w.side.out();
                match wall {
                    "front" => o.dot(f.front) > 0.5,
                    "back" => o.dot(f.front) < -0.5,
                    "left" => o.dot(f.across) < -0.5,
                    "right" => o.dot(f.across) > 0.5,
                    _ => false,
                }
            })
            .map(|w| {
                // the window's "at" runs along its wall's own along: turn it into across or deep
                let along = w.side.along();
                let s = if wall == "front" || wall == "back" { along.dot(f.across) } else { along.dot(f.front) };
                (w.at * s, w.half_width)
            })
            .collect()
    };
    let ground = shell.storeys[0];
    let upper = shell.storeys.get(1).copied();
    let (ia, id) = halves(&ground);
    let z0 = ground.floor + 0.12;
    let h0 = ground.height - 0.12;

    // a cottage (one storey, or too narrow for the full layout): one room with a sleeping corner, and a loft above if
    // it has an upper storey
    'layout: {
    if upper.is_none() || ia < 4.4 || id < 4.4 {
        add_box(&mut p.floors, f.at(0.0, 0.0, z0 - 0.03), f.across * ia, f.front * id, Vec3::Z * 0.03);
        let door_a = shell.door.at * shell.door.side.along().dot(f.across);
        let left_w = windows_on(0, "left");
        let right_w = windows_on(0, "right");
        let front_w = windows_on(0, "front");
        // a roomy cottage gets a wall across the back, a bedroom behind it; a small one a sleeping corner with a curtain
        let roomy = ia > 4.0 && id > 4.5;
        let part_d = -id + 3.4;
        if roomy {
            let bed_door_a = clear_of(ia * 0.35, &[], 0.6, -ia + 1.0, ia - 1.0);
            partition(&mut p.inner_walls, &mut p.keep_clear, f.at(0.0, part_d, z0), f.across, f.front, ia, h0, 0.14, &[(bed_door_a, 0.55, 0.0, 2.15)]);
            for e in [-1.0f32, 1.0] {
                add_box(&mut p.timber, f.at(bed_door_a + e * 0.58, part_d, z0 + 1.1), f.across * 0.05, f.front * 0.09, Vec3::Z * 1.1);
            }
            add_box(&mut p.timber, f.at(bed_door_a, part_d, z0 + 2.2), f.across * 0.63, f.front * 0.09, Vec3::Z * 0.06);
            // the bedroom: a second bed (unless the loft's ladder comes down there), a wardrobe, a rug, a candle
            if upper.is_none() {
                bed_at(&mut p, &mut cloth, f.at(ia - 0.7, -id, z0), f.front, f.across, 0.48, false);
            }
            wardrobe(&mut p.furniture, &mut p.iron, f.at(-ia * 0.1, -id + 0.35, z0), f.front, f.across);
            rounded_box(&mut cloth[2], f.at(0.0, (part_d - id) * 0.5, z0 + 0.012), f.across * (ia * 0.5), f.front * 1.0, Vec3::Z * 0.012, 0.01);
            hanging_lantern(&mut p, f.at(0.0, (part_d - id) * 0.5, z0 + h0 - 0.05), 0.6, 4.0, 8.0);
            p.rooms.push(Room { name: "bedroom", min: f.at(-ia, -id, z0).min(f.at(ia, part_d, z0 + h0)), max: f.at(-ia, -id, z0).max(f.at(ia, part_d, z0 + h0)) });
            // a dresser against the new wall on the living side
            dresser(&mut p.furniture, &mut glazed, &mut pots, f.at(-ia * 0.45, part_d + 0.07, z0), f.across, f.front);
        }
        // the sleeping corner at the back on the left: the bed's head to the back wall, a curtain on a rod beside it
        let bed_hw = if ia > 2.6 { 0.62 } else { 0.48 };
        let bed_a = -ia + bed_hw + 0.05;
        bed_at(&mut p, &mut cloth, f.at(bed_a, -id, z0), f.front, f.across, bed_hw, ia > 2.6);
        chest(&mut p.furniture, &mut p.iron, f.at(bed_a, -id + 2.35, z0), f.front, f.across);
        let rod_a = bed_a + bed_hw + 0.3;
        let rod_len = if roomy { 0.0 } else { (2.6f32).min(id * 2.0 - 1.5) };
        if !roomy {
        add_box(&mut p.timber, f.at(rod_a, -id + rod_len * 0.5, z0 + 2.05), f.across * 0.025, f.front * rod_len * 0.5, Vec3::Z * 0.025);
        add_box(&mut p.timber, f.at(rod_a, -id + rod_len - 0.03, z0 + 1.02), f.across * 0.03, f.front * 0.03, Vec3::Z * 1.02);
        }
        // the curtain, drawn back towards the wall in soft folds
        for q in 0..if roomy { 0 } else { 5 } {
            let dq = -id + 0.12 + q as f32 * 0.17;
            rounded_box(&mut cloth[1], f.at(rod_a + if q % 2 == 0 { 0.03 } else { -0.03 }, dq, z0 + 1.05), f.across * 0.05, f.front * 0.1, Vec3::Z * 0.98, 0.04);
        }
        picture(&mut p, &mut cloth, f.at(bed_a, -id + 0.08, z0 + 1.55), f.front, f.across, 0.3, 0.24, style.seed + 7);
        // the hearth on the right wall, off its windows
        let hearth_lo = if roomy { part_d + 1.3 } else { -id + 1.3 };
        let hearth_d = clear_of(if roomy { (part_d + id) * 0.5 - 0.5 } else { -id * 0.15 }, &right_w, 1.25, hearth_lo, id - 1.4);
        hearth(&mut p, f.at(ia, hearth_d, z0), -f.across, f.front, h0, &mut pots, &mut wax);
        // the table in the room's middle, a bench and two chairs
        let tab = f.at(-ia * 0.12, id * 0.3, z0);
        let tab_half = (ia * 0.38).clamp(0.55, if ia > 4.5 { 1.1 } else { 0.9 });
        table_at(&mut p.furniture, tab, f.across, f.front, tab_half, 0.42);
        bench(&mut p.furniture, tab - f.front * 0.7, f.across, f.front, tab_half - 0.05);
        chair(&mut p.furniture, tab + f.front * 0.68, f.across, -f.front);
        chair(&mut p.furniture, tab + f.across * (tab_half + 0.45), -f.front, -f.across);
        for q in 0..2 {
            lathe(&mut plates, tab + f.across * (q as f32 - 0.5) * 0.7 + f.front * 0.18 + Vec3::Z * 0.807, &[(0.15, 0.035), (0.14, 0.03), (0.11, 0.0), (0.0, 0.0)], 1.0);
        }
        lathe(&mut food, tab + Vec3::Z * 0.8, &[(0.0, 0.0), (0.12, 0.01), (0.15, 0.06), (0.08, 0.1), (0.0, 0.11)], 1.0);
        candle(&mut p, &mut wax, tab + f.across * (tab_half - 0.2) - f.front * 0.15 + Vec3::Z * 0.8, 1.2);
        rounded_box(&mut cloth[2], tab + Vec3::Z * 0.012, f.across * (tab_half + 0.5), f.front * 1.0, Vec3::Z * 0.012, 0.01);
        // a shelf of jars and books on the back wall, a barrel and sacks in the corner past it
        let back_wall = if roomy { part_d + 0.07 } else { -id + 0.08 };
        // where the loft's hatch and ladder go (across): in a roomy cottage at the back of the bedroom on the right; in a
        // small one at the back between the curtained bed and the hearth's side of the room, kept off the fire's corner
        let hatch_mid = if roomy || upper.is_none() { ia - 0.775 } else { (ia * 0.3).clamp(rod_a + 1.0, (ia - 1.4).max(rod_a + 1.0)) };
        let shelf_a = if roomy {
            clear_of(ia * 0.25 + 0.6, &[(ia * 0.35, 0.55), (-ia * 0.45, 0.75)], 0.62, -ia + 0.7, ia - 0.7)
        } else if upper.is_some() {
            clear_of((rod_a + hatch_mid) * 0.5, &[(hatch_mid, 0.85), (rod_a, 0.1)], 0.62, -ia + 0.7, ia - 0.7)
        } else {
            ia * 0.25
        };
        wall_shelf(&mut p.furniture, &mut pots, &mut books, f.at(shelf_a, back_wall, z0 + 1.5), f.front, f.across, style.seed + 9);
        let barrel = f.at(ia - 0.45, back_wall + 0.4, z0);
        if (hearth_d - (back_wall + 0.4)).abs() > 1.6 {
            lathe(&mut p.furniture, barrel, &[(0.26, 0.0), (0.3, 0.35), (0.26, 0.72), (0.0, 0.72)], 1.0);
            sack(&mut sacking, barrel - f.across * 0.65 + f.front * 0.05, f.front, 1.0, style.seed + 61);
        }
        // an armchair by the fire on a small rug, a bookcase on the left wall where there's room
        if ia > 3.0 {
            // the armchair in front of the fire, moved further out if the loft's ladder comes down there
            let ladder_zone = |a: f32, d: f32| upper.is_some() && (a - hatch_mid).abs() < 1.1 && d < -id + 2.9;
            // a wide room: a settle facing the fire too, on a big rug, the armchair beside it
            let settle_by_fire = ia > 4.2 && !ladder_zone(ia - 3.0, hearth_d) && hearth_d - 0.8 > (if roomy { part_d } else { -id }) + 0.3 && hearth_d + 1.9 < id - 0.6;
            if settle_by_fire {
                rounded_box(&mut cloth[0], f.at(ia - 1.95, hearth_d + 0.2, z0 + 0.012), f.across * 1.3, f.front * 1.25, Vec3::Z * 0.012, 0.01);
                settle(&mut p.furniture, &mut cloth, f.at(ia - 3.05, hearth_d - 0.1, z0), f.front, f.across, 0.75);
            }
            let arm_base = if settle_by_fire { hearth_d + 1.35 } else { hearth_d + 0.95 };
            let arm_d = if ladder_zone(ia - 2.3, arm_base) { hearth_d + 1.7 } else { arm_base };
            if arm_d < id - 0.8 && !ladder_zone(ia - 2.3, arm_d) {
                armchair(&mut p.furniture, &mut cloth, f.at(ia - 2.3, arm_d, z0), f.front, (f.across - f.front * 0.4).normalize());
            }
            if !settle_by_fire {
                rounded_box(&mut cloth[0], f.at(ia - 1.7, hearth_d, z0 + 0.012), f.across * 0.6, f.front * 1.0, Vec3::Z * 0.012, 0.01);
            }
            let bk_lo = if roomy { part_d + 0.8 } else { -id + 3.0 };
            let bk_d = clear_of((bk_lo + id - 0.8) * 0.5, &left_w, 0.6, bk_lo, id - 0.8);
            if bk_d > bk_lo && bk_d < id - 0.8 && !left_w.iter().any(|w| (w.0 - bk_d).abs() < w.1 + 0.6) {
                bookcase(&mut p.furniture, &mut books, &mut pots, f.at(-ia + 0.2, bk_d, z0), f.across, f.front, style.seed + 11);
            }
        }
        if roomy {
            hanging_lantern(&mut p, f.at(ia * 0.45, hearth_d, z0 + h0 - 0.05), 0.6, 4.0, 8.0);
        }
        // herbs drying under the ceiling by the hearth
        for q in 0..3 {
            herb_bundle(&mut greens, f.at(ia - 1.3, hearth_d - 0.6 + q as f32 * 0.6, z0 + h0 - 0.35), 0.4, style.seed + 20 + q);
        }
        // pegs with cloaks by the door, off the front windows
        let pegs_a = clear_of(door_a + if door_a > 0.0 { -1.35 } else { 1.35 }, &front_w, 0.45, -ia + 0.5, ia - 0.5);
        peg_rail(&mut p, &mut cloth, f.at(pegs_a, id - 0.07, z0 + 1.72), f.across, -f.front, 2, 0.5);
        // a plant on a stool under a left window, if there's one clear of the bed
        if let Some(&(wa, _)) = left_w.iter().find(|w| w.0 > if roomy { part_d + 0.8 } else { -id + 3.0 }) {
            add_box(&mut p.furniture, f.at(-ia + 0.3, wa, z0 + 0.25), f.across * 0.18, f.front * 0.18, Vec3::Z * 0.25);
            lathe(&mut pots, f.at(-ia + 0.3, wa, z0 + 0.5), &[(0.0, 0.0), (0.1, 0.0), (0.13, 0.2), (0.14, 0.22)], 1.0);
            leafy(&mut greens, f.at(-ia + 0.3, wa, z0 + 0.68), 0.35, style.seed + 30);
        }
        hanging_lantern(&mut p, f.at(0.0, 0.0, z0 + h0 - 0.05), 0.6, 5.0, 9.0);
        // a big cottage's front half filled: a spinning wheel on a rug in the corner away from the door, a chest under
        // a front window, a lamp on the left wall, so the floor by the door isn't bare
        if ia > 3.6 && id > 3.6 {
            let corner_a = if door_a > 0.0 { -ia + 1.0 } else { ia - 1.0 };
            let toward = if door_a > 0.0 { f.across } else { -f.across };
            if (corner_a - door_a).abs() > 1.6 && (corner_a > 0.0) == (door_a < 0.0) {
                let wheel = f.at(corner_a, id - 1.05, z0);
                rounded_box(&mut cloth[1], wheel + toward * 0.15 + Vec3::Z * 0.012, f.across * 0.75, f.front * 0.6, Vec3::Z * 0.012, 0.01);
                spinning_wheel(&mut p.furniture, wheel, (toward - f.front).normalize());
                add_box(&mut p.furniture, wheel + toward * 0.75 + Vec3::Z * 0.22, f.across * 0.17, f.front * 0.17, Vec3::Z * 0.22);
                lathe(&mut cloth[3], wheel + toward * 0.75 + Vec3::Z * 0.44, &[(0.0, 0.0), (0.12, 0.0), (0.15, 0.08), (0.12, 0.12), (0.0, 0.13)], 1.0);
            }
            if let Some(&(wa, _)) = front_w.iter().find(|w| (w.0 - door_a).abs() > 1.6 && (w.0 - corner_a).abs() > 1.3) {
                chest(&mut p.furniture, &mut p.iron, f.at(wa, id - 0.3, z0), f.front, f.across);
                rounded_box(&mut cloth[0], f.at(wa, id - 0.3, z0 + 0.6), f.front * 0.2, f.across * 0.42, Vec3::Z * 0.025, 0.02);
            }
            let lamp_d = clear_of(id * 0.35, &left_w, 0.3, -id + 1.0, id - 1.0);
            if !left_w.iter().any(|w| (w.0 - lamp_d).abs() < w.1 + 0.3) {
                wall_lamp(&mut p, f.at(-ia + 0.02, lamp_d, z0 + 1.9), f.across, 3.0, 7.0);
            }
        }
        let room_back = if roomy { part_d } else { -id };
        p.rooms.push(Room { name: "cottage room", min: f.at(-ia, room_back, z0).min(f.at(ia, id, z0 + h0)), max: f.at(-ia, room_back, z0).max(f.at(ia, id, z0 + h0)) });
        // the ceiling: joists, and a loft over them if the house has an upper storey
        let joists = |p: &mut InteriorParts, z: f32, ha: f32, hd: f32| {
            let n = ((2.0 * ha) / 0.9).floor().max(1.0) as i32;
            for k in 0..=n {
                let a = -ha + 0.15 + (2.0 * ha - 0.3) * k as f32 / n as f32;
                add_box(&mut p.timber, f.at(a, 0.0, z - 0.11), f.across * 0.1, f.front * hd, Vec3::Z * 0.11);
            }
            add_box(&mut p.inner_walls, f.at(0.0, 0.0, z + 0.05), f.across * ha, f.front * hd, Vec3::Z * 0.05);
        };
        match upper {
            None => joists(&mut p, ground.floor + ground.height, ia, id),
            Some(up) => {
                let (ua, ud) = halves(&up);
                let z1 = up.floor + 0.12;
                // the loft floor with a hatch at the back on the right, a ladder up to it
                let hatch = (hatch_mid - 0.525, hatch_mid + 0.525, -id + 0.2, -id + 1.2);
                for k in 0..=(((2.0 * ia) / 0.9).floor() as i32) {
                    let a = -ia + 0.15 + (2.0 * ia - 0.3) * k as f32 / ((2.0 * ia) / 0.9).floor().max(1.0);
                    if a > hatch.0 - 0.1 && a < hatch.1 + 0.1 {
                        add_box(&mut p.timber, f.at(a, (hatch.3 + id) * 0.5, up.floor - 0.16), f.across * 0.1, f.front * (id - hatch.3) * 0.5, Vec3::Z * 0.11);
                    } else {
                        add_box(&mut p.timber, f.at(a, 0.0, up.floor - 0.16), f.across * 0.1, f.front * id, Vec3::Z * 0.11);
                    }
                }
                let slab = |p: &mut InteriorParts, a0: f32, a1: f32, d0: f32, d1: f32| {
                    if a1 - a0 > 0.01 && d1 - d0 > 0.01 {
                        add_box(&mut p.floors, f.at((a0 + a1) * 0.5, (d0 + d1) * 0.5, z1 - 0.06), f.across * (a1 - a0) * 0.5, f.front * (d1 - d0) * 0.5, Vec3::Z * 0.06);
                        add_box(&mut p.inner_walls, f.at((a0 + a1) * 0.5, (d0 + d1) * 0.5, z1 - 0.2), f.across * (a1 - a0) * 0.5, f.front * (d1 - d0) * 0.5, Vec3::Z * 0.06);
                    }
                };
                slab(&mut p, -ua, ua, hatch.3, ud);
                slab(&mut p, -ua, hatch.0, -ud, hatch.3);
                slab(&mut p, hatch.1, ua, -ud, hatch.3);
                slab(&mut p, hatch.0, hatch.1, -ud, hatch.2);
                // the ladder: two rails leaning from the floor up through the hatch, rungs between
                let foot = f.at((hatch.0 + hatch.1) * 0.5, hatch.3 + 0.55, z0);
                let top = f.at((hatch.0 + hatch.1) * 0.5, (hatch.2 + hatch.3) * 0.5, z1 + 0.9);
                let up_dir = (top - foot).normalize();
                for e in [-1.0f32, 1.0] {
                    let o = f.across * e * 0.24;
                    add_box(&mut p.timber, (foot + top) * 0.5 + o, (top - foot) * 0.5, f.across * 0.03, up_dir.cross(f.across).normalize() * 0.035);
                }
                // the climb: in front of the ladder all the way up, and the hatch's opening into the loft
                let climb = up_dir.cross(f.across).normalize();
                let climb = if climb.dot(f.front) > 0.0 { climb } else { -climb };
                for q in 0..5 {
                    let pq = foot + (top - foot) * ((q as f32 + 0.5) / 5.0);
                    keep(&mut p.keep_clear, pq - f.across * 0.3 + Vec3::Z * 0.15, pq + f.across * 0.3 + climb * 0.55 - Vec3::Z * 0.15, "the ladder");
                }
                keep(&mut p.keep_clear, f.at(hatch.0 + 0.05, hatch.2 + 0.05, z1 + 0.05), f.at(hatch.1 - 0.05, hatch.3 - 0.05, z1 + 1.8), "the hatch");
                let rungs = ((top - foot).length() / 0.3) as i32;
                for q in 1..rungs {
                    add_box(&mut p.timber, foot + (top - foot) * (q as f32 / rungs as f32), f.across * 0.24, up_dir * 0.02, up_dir.cross(f.across).normalize() * 0.02);
                }
                // the loft: a bed under each end, a chest, a rug, a lantern, a wardrobe if there's room
                let h1 = up.height - 0.12;
                bed_at(&mut p, &mut cloth, f.at(-ua + 0.05, ud - 0.7, z1), f.across, -f.front, 0.48, false);
                if ud > 2.6 {
                    bed_at(&mut p, &mut cloth, f.at(-ua + 0.05, -ud + 0.7 + 0.1, z1), f.across, f.front, 0.48, false);
                }
                chest(&mut p.furniture, &mut p.iron, f.at(-ua + 2.35, ud - 0.7, z1), f.across, f.front);
                rounded_box(&mut cloth[0], f.at(0.0, 0.0, z1 + 0.012), f.across * (ua * 0.3).min(1.4), f.front * (ud * 0.3).min(1.0), Vec3::Z * 0.012, 0.01);
                // a small table and stool with a candle under the middle of the right wall, a shelf and a picture
                let lt = f.at(ua - 0.45, 0.3, z1);
                table_at(&mut p.furniture, lt, f.front, f.across, 0.4, 0.3);
                add_box(&mut p.furniture, lt - f.across * 0.6 + Vec3::Z * 0.22, f.across * 0.17, f.front * 0.17, Vec3::Z * 0.22);
                candle(&mut p, &mut wax, lt + Vec3::Z * 0.8, 1.0);
                wall_shelf(&mut p.furniture, &mut pots, &mut books, f.at(0.6, -ud + 0.08, z1 + 1.5), f.front, f.across, style.seed + 13);
                picture(&mut p, &mut cloth, f.at(-ua + 0.08, 0.0, z1 + 1.55), f.across, f.front, 0.3, 0.24, style.seed + 15);
                if ua > 2.4 {
                    wardrobe(&mut p.furniture, &mut p.iron, f.at(ua - 0.35, ud - 0.9, z1), -f.across, f.front);
                }
                hanging_lantern(&mut p, f.at(0.0, 0.0, z1 + h1 - 0.05), 0.6, 4.0, 8.0);
                // coats on pegs on the front wall off its windows, a lamp on the right wall, a stool and a basket by
                // the far bed, a rug beside it: a loft lived in, not bare boards
                let front_u = windows_on(1, "front");
                let peg_a = clear_of(ua * 0.35, &front_u, 0.6, -ua + 0.8, ua - 0.8);
                if !front_u.iter().any(|w| (w.0 - peg_a).abs() < w.1 + 0.6) {
                    peg_rail(&mut p, &mut cloth, f.at(peg_a, ud - 0.07, z1 + 1.65), f.across, -f.front, 3, 0.45);
                }
                let right_u = windows_on(1, "right");
                let lamp_d = clear_of(-ud * 0.3, &right_u, 0.3, -ud + 0.8, ud - 0.8);
                if !right_u.iter().any(|w| (w.0 - lamp_d).abs() < w.1 + 0.3) && (lamp_d - 0.3).abs() > 0.8 {
                    wall_lamp(&mut p, f.at(ua - 0.02, lamp_d, z1 + 1.8), -f.across, 2.5, 6.5);
                }
                if ud > 2.6 {
                    let far = f.at(-ua + 2.35, -ud + 0.8, z1);
                    add_box(&mut p.furniture, far + Vec3::Z * 0.22, f.across * 0.17, f.front * 0.17, Vec3::Z * 0.22);
                    lathe(&mut p.furniture, far + f.across * 0.5, &[(0.0, 0.0), (0.16, 0.0), (0.2, 0.22), (0.21, 0.25)], 1.0);
                    rounded_box(&mut cloth[1], f.at(-ua + 1.1, -ud + 2.0, z1 + 0.012), f.across * 0.6, f.front * 0.4, Vec3::Z * 0.012, 0.01);
                }
                p.rooms.push(Room { name: "loft", min: f.at(-ua, -ud, z1).min(f.at(ua, ud, z1 + h1)), max: f.at(-ua, -ud, z1).max(f.at(ua, ud, z1 + h1)) });
                joists(&mut p, up.floor + up.height, ua, ud);
            }
        }
        break 'layout;
    }
    // floors: boards over the whole ground storey
    add_box(&mut p.floors, f.at(0.0, 0.0, z0 - 0.03), f.across * ia, f.front * id, Vec3::Z * 0.03);
    // ground: the stair along the back wall, rising towards the right
    let rise_to = upper.map(|u| u.floor + 0.12).unwrap_or(z0 + h0);
    let climb = rise_to - z0;
    let steps = (climb / 0.21).ceil().max(1.0) as i32;
    let rise = climb / steps as f32;
    let run = ((2.0 * ia - 1.6) / steps as f32).min(0.28);
    let stair_w = 1.0;
    let a_start = -ia + 0.35;
    let a_top = a_start + run * steps as f32;
    let back = -id;
    for k in 0..steps {
        let a = a_start + run * (k as f32 + 0.5);
        let top = rise * (k + 1) as f32;
        // an open flight: treads and risers between two stringers, so you see under it
        add_box(&mut p.furniture, f.at(a + 0.02, back + stair_w * 0.5, z0 + top - 0.025), f.across * (run * 0.5 + 0.03), f.front * (stair_w * 0.5 - 0.04), Vec3::Z * 0.03);
        add_box(&mut p.timber, f.at(a - run * 0.5 + 0.015, back + stair_w * 0.5, z0 + top - rise * 0.5), f.across * 0.015, f.front * (stair_w * 0.5 - 0.06), Vec3::Z * rise * 0.5);
    }
    // the stringers, along the wall and along the room side
    for e in [0.03f32, stair_w - 0.03] {
        let (s0, s1) = (f.at(a_start, back + e, z0 + 0.1), f.at(a_top, back + e, z0 + climb - 0.12));
        let dir = (s1 - s0) * 0.5;
        add_box(&mut p.timber, (s0 + s1) * 0.5, dir, f.front * 0.04, dir.cross(f.front).normalize() * 0.16);
    }
    // a post under its top, and a cupboard for brooms under its low end
    add_box(&mut p.timber, f.at(a_top - 0.08, back + stair_w - 0.05, z0 + climb * 0.5), f.across * 0.06, f.front * 0.06, Vec3::Z * climb * 0.5);
    // its handrail on the room side, on posts
    let rail_d = back + stair_w + 0.04;
    let (ra, rb) = (f.at(a_start + 0.15, rail_d, z0 + rise + 0.95), f.at(a_top - 0.1, rail_d, z0 + climb + 0.95));
    add_box(&mut p.timber, (ra + rb) * 0.5, (rb - ra) * 0.5, f.front * 0.035, (rb - ra).cross(f.front).normalize() * 0.035);
    for q in 0..5 {
        let tq = q as f32 / 4.0;
        let a = a_start + 0.15 + (a_top - a_start - 0.25) * tq;
        let zt = rise * (1.0 + (steps - 1) as f32 * tq);
        add_box(&mut p.timber, f.at(a, rail_d, z0 + zt + 0.47), f.across * 0.035, f.front * 0.035, Vec3::Z * 0.48);
    }

    // the partition between the common room (front) and the kitchen (back), off the side walls' windows
    let side_w: Vec<(f32, f32)> = windows_on(0, "left").into_iter().chain(windows_on(0, "right")).collect();
    let part_d = clear_of(-id + 4.2, &side_w, 0.07, -id + 3.0, id - 3.0);
    let kitchen_door_a = -ia + 1.7;
    partition(&mut p.inner_walls, &mut p.keep_clear, f.at(0.0, part_d, z0), f.across, f.front, ia, h0, 0.14, &[(kitchen_door_a, 0.55, 0.0, 2.15)]);
    for e in [-1.0f32, 1.0] {
        add_box(&mut p.timber, f.at(kitchen_door_a + e * 0.58, part_d, z0 + 1.1), f.across * 0.05, f.front * 0.09, Vec3::Z * 1.1);
    }
    add_box(&mut p.timber, f.at(kitchen_door_a, part_d, z0 + 2.2), f.across * 0.63, f.front * 0.09, Vec3::Z * 0.06);
    p.rooms.push(Room { name: "common room", min: f.at(-ia, part_d, z0).min(f.at(ia, id, z0 + h0)), max: f.at(-ia, part_d, z0).max(f.at(ia, id, z0 + h0)) });
    p.rooms.push(Room { name: "kitchen", min: f.at(-ia, back, z0).min(f.at(ia, part_d, z0 + h0)), max: f.at(-ia, back, z0).max(f.at(ia, part_d, z0 + h0)) });

    // ---- the common room
    let room_mid = (part_d + id) * 0.5;
    // the hearth on a side wall clear of its windows, or against the partition
    let left_w = windows_on(0, "left");
    let right_w = windows_on(0, "right");
    let fits = |ws: &[(f32, f32)], at: f32| !ws.iter().any(|&(w, hw)| (w - at).abs() < hw + 1.1);
    let (hearth_at, hearth_in, hearth_along) = if fits(&left_w, room_mid) {
        (f.at(-ia, room_mid, z0), f.across, f.front)
    } else if fits(&right_w, room_mid) {
        (f.at(ia, room_mid, z0), -f.across, f.front)
    } else {
        (f.at(ia * 0.45, part_d, z0), f.front, f.across)
    };
    hearth(&mut p, hearth_at, hearth_in, hearth_along, h0, &mut pots, &mut wax);
    // the long table, its benches, a rug under it, a lantern over it
    let table = f.at(ia * 0.12, room_mid + 0.2, z0);
    table_at(&mut p.furniture, table, f.across, f.front, 1.25, 0.5);
    for e in [-1.0f32, 1.0] {
        bench(&mut p.furniture, table + f.front * e * 0.85, f.across, f.front, 1.15);
    }
    add_box(&mut cloth[1], table + Vec3::Z * 0.01, f.across * 1.9, f.front * 1.35, Vec3::Z * 0.008);
    add_box(&mut cloth[2], table + Vec3::Z * 0.012, f.across * 1.75, f.front * 1.2, Vec3::Z * 0.008);
    for q in 0..4 {
        let a = -0.9 + q as f32 * 0.6;
        lathe(&mut plates, table + f.across * a + f.front * if q % 2 == 0 { 0.22 } else { -0.22 } + Vec3::Z * 0.807, &[(0.15, 0.035), (0.14, 0.03), (0.11, 0.0), (0.0, 0.0)], 1.0);
        lathe(&mut pots, table + f.across * (a + 0.2) + f.front * if q % 2 == 0 { 0.32 } else { -0.32 } + Vec3::Z * 0.8, &[(0.0, 0.0), (0.04, 0.0), (0.045, 0.1), (0.05, 0.12)], 1.0);
    }
    lathe(&mut food, table + Vec3::Z * 0.8, &[(0.0, 0.0), (0.16, 0.01), (0.2, 0.08), (0.1, 0.12), (0.0, 0.13)], 1.0);
    hanging_lantern(&mut p, table + Vec3::Z * (h0 - 0.05), 1.25, 5.5, 9.0);
    // the dresser against the partition, plates on its shelves
    let dress_a = clear_of(ia * 0.45, &[(hearth_at.dot(f.across) - c.dot(f.across), 1.1), (kitchen_door_a, 0.55)], 0.8, -ia + 0.9, ia - 0.9);
    dresser(&mut p.furniture, &mut glazed, &mut pots, f.at(dress_a, part_d + 0.07, z0), f.across, f.front);
    let pic_a = clear_of(dress_a - 2.0, &[(kitchen_door_a, 0.55), (dress_a, 0.75)], 0.55, -ia + 0.6, ia - 0.6);
    picture(&mut p, &mut cloth, f.at(pic_a, part_d + 0.08, z0 + 1.7), f.front, f.across, 0.5, 0.38, style.seed + 4);
    // by the door: a bench, pegs with cloaks, a barrel
    let door_a = shell.door.at * shell.door.side.along().dot(f.across);
    let by_door = if door_a > 0.0 { door_a - 1.6 } else { door_a + 1.6 };
    bench(&mut p.furniture, f.at(by_door, id - 0.3, z0), f.across, f.front, 0.6);
    lathe(&mut p.furniture, f.at(if door_a > 0.0 { ia - 0.45 } else { -ia + 0.45 }, id - 0.45, z0), &[(0.26, 0.0), (0.31, 0.45), (0.26, 0.9), (0.0, 0.9)], 1.0);
    peg_rail(&mut p, &mut cloth, f.at(by_door, id - 0.02, z0 + 1.8), f.across, -f.front, 3, 0.45);
    // a candle on the windowsill of each lit front window
    for (wa, _) in windows_on(0, "front") {
        if (wa - door_a).abs() > 0.8 {
            candle(&mut p, &mut wax, f.at(wa, id + 0.02, z0 + ground.height * 0.55 - 0.62 - 0.12 + 0.07), 0.7);
        }
    }

    // ---- the kitchen
    let k_mid = (back + stair_w + part_d) * 0.5;
    let wt = f.at(-ia * 0.12, k_mid + 0.2, z0);
    add_box(&mut p.furniture, wt + Vec3::Z * 0.86, f.across * 0.9, f.front * 0.45, Vec3::Z * 0.05);
    for (ea, ed) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        add_box(&mut p.furniture, wt + f.across * ea * 0.82 + f.front * ed * 0.38 + Vec3::Z * 0.42, f.across * 0.05, f.front * 0.05, Vec3::Z * 0.42);
    }
    add_box(&mut p.furniture, wt + Vec3::Z * 0.18, f.across * 0.82, f.front * 0.38, Vec3::Z * 0.02);
    for q in 0..3 {
        lathe(&mut food, wt + f.across * (-0.5 + q as f32 * 0.4) + Vec3::Z * 0.91, &[(0.0, 0.0), (0.12, 0.02), (0.13, 0.07), (0.07, 0.11), (0.0, 0.12)], 1.0);
    }
    lathe(&mut pots, wt + f.across * 0.6 + f.front * 0.1 + Vec3::Z * 0.91, &[(0.0, 0.0), (0.18, 0.0), (0.22, 0.12), (0.24, 0.14)], 1.0);
    candle(&mut p, &mut wax, wt + f.front * 0.25 - f.across * 0.6 + Vec3::Z * 0.91, 1.8);
    hanging_lantern(&mut p, wt + Vec3::Z * (h0 - 0.05), 1.0, 4.5, 8.0);
    // shelves of jars on the left wall, sacks and a barrel in the corner, herbs drying from a beam
    let shelf_d = clear_of(k_mid, &windows_on(0, "left"), 0.6, back + stair_w + 0.7, part_d - 0.7);
    let shelf = f.at(-ia + 0.18, shelf_d, z0);
    for lvl in 0..3 {
        let zz = 0.9 + lvl as f32 * 0.55;
        add_box(&mut p.furniture, shelf + Vec3::Z * zz, f.across * 0.16, f.front * 0.55, Vec3::Z * 0.025);
        for q in 0..4 {
            let jar = shelf + f.front * (-0.42 + q as f32 * 0.28) + Vec3::Z * (zz + 0.025);
            let s = 0.8 + r(100 + lvl * 7 + q) * 0.5;
            lathe(&mut pots, jar, &[(0.0, 0.0), (0.07, 0.0), (0.08, 0.1), (0.06, 0.16), (0.05, 0.19), (0.0, 0.19)], s);
        }
    }
    for e in [-1.0f32, 1.0] {
        add_box(&mut p.furniture, shelf + f.front * e * 0.53 + Vec3::Z * 1.0, f.across * 0.16, f.front * 0.025, Vec3::Z * 1.0);
    }
    let corner = f.at(ia - 0.55, part_d - 0.5, z0);
    for q in 0..3 {
        let sp = corner - f.across * q as f32 * 0.5;
        sack(&mut sacking, sp, f.across, 0.95, style.seed + 62);
    }
    lathe(&mut p.furniture, corner - f.front * 1.0, &[(0.27, 0.0), (0.32, 0.45), (0.27, 0.9), (0.0, 0.9)], 1.0);
    // herbs drying in bundles from a rail under the ceiling, heads down, each a sheaf of drooping leaves
    let rail_d = k_mid - 0.35;
    let rail = f.at(-ia * 0.3, rail_d, z0 + h0 - 0.4);
    add_box(&mut p.timber, rail, f.across * 1.5, f.front * 0.03, Vec3::Z * 0.03);
    for e in [-1.0f32, 1.0] {
        add_box(&mut p.iron, rail + f.across * e * 1.45 + Vec3::Z * 0.2, f.across * 0.008, f.front * 0.008, Vec3::Z * 0.2);
    }
    for q in 0..6 {
        let hb = rail + f.across * (-1.25 + q as f32 * 0.5) + f.front * if q % 2 == 0 { 0.06 } else { -0.06 };
        add_box(&mut p.iron, hb - Vec3::Z * 0.06, f.across * 0.005, f.front * 0.005, Vec3::Z * 0.06);
        lathe(&mut food, hb - Vec3::Z * 0.14, &[(0.02, 0.0), (0.022, 0.025), (0.02, 0.045)], 1.0);
        herb_bundle(&mut greens, hb - Vec3::Z * 0.16, 0.36 + r(510 + q) * 0.12, style.seed + q);
    }
    // on the long wall opposite the shelves: a plate rack and a row of hooks with ladles and a sieve
    let rack_d = clear_of(k_mid, &windows_on(0, "right"), 0.5, back + stair_w + 0.6, part_d - 0.6);
    let rack = f.at(ia - 0.06, rack_d, z0 + 1.5);
    add_box(&mut p.furniture, rack, f.across * 0.06, f.front * 0.45, Vec3::Z * 0.03);
    add_box(&mut p.furniture, rack + Vec3::Z * 0.32, f.across * 0.06, f.front * 0.45, Vec3::Z * 0.02);
    for q in 0..5 {
        let pc = rack - f.across * 0.04 + f.front * (-0.36 + q as f32 * 0.18) + Vec3::Z * 0.16;
        disc(&mut glazed, pc, (-f.across + Vec3::Z * 0.3).normalize(), f.front, 0.11);
    }
    let mut keep_off = windows_on(0, "right");
    keep_off.push((rack_d, 0.45));
    let hooks_d = clear_of(rack_d + if rack_d > k_mid { -1.05 } else { 1.05 }, &keep_off, 0.4, back + stair_w + 0.5, part_d - 0.5);
    // no room beside the rack between the windows: hang the hooks from the rack's foot instead
    let crowded = keep_off.iter().any(|&(at, hw)| (hooks_d - at).abs() < hw + 0.4);
    let (hooks_d, hooks_z) = if crowded { (rack_d, z0 + 1.46) } else { (hooks_d, z0 + 1.55) };
    for q in 0..4 {
        let hook = f.at(ia - 0.06, hooks_d + q as f32 * 0.2 - 0.3, hooks_z);
        add_box(&mut p.iron, hook, f.across * 0.04, f.front * 0.01, Vec3::Z * 0.01);
        if q % 2 == 0 {
            add_box(&mut p.iron, hook - f.across * 0.04 - Vec3::Z * 0.17, f.across * 0.01, f.front * 0.012, Vec3::Z * 0.15);
            lathe(&mut p.iron, hook - f.across * 0.04 - Vec3::Z * 0.4, &[(0.0, 0.0), (0.05, 0.02), (0.06, 0.06)], 1.0);
        } else {
            pan(&mut p.iron, hook - f.across * 0.03 - Vec3::Z * 0.2, -f.across, 0.09);
        }
    }
    // the cooking hearth on the partition's kitchen side, pans on hooks beside it, a water barrel with a dipper
    let cook_a = clear_of(ia * 0.42, &[(kitchen_door_a, 0.6)], 1.2, -ia + 1.3, ia - 1.3);
    hearth(&mut p, f.at(cook_a, part_d - 0.07, z0), -f.front, f.across, h0, &mut pots, &mut wax);
    for q in 0..3 {
        let hook = f.at(cook_a + 1.35 + q as f32 * 0.32, part_d - 0.09, z0 + 1.75);
        add_box(&mut p.iron, hook, f.across * 0.01, f.front * 0.04, Vec3::Z * 0.01);
        let size = 0.12 + q as f32 * 0.03;
        pan(&mut p.iron, hook - f.front * 0.03 - Vec3::Z * (0.05 + size * 2.0), -f.front, size);
    }
    let barrel = f.at(ia - 0.45, back + stair_w + 0.5, z0);
    lathe(&mut p.furniture, barrel, &[(0.26, 0.0), (0.3, 0.35), (0.26, 0.72), (0.0, 0.72)], 1.0);
    for zz in [0.12f32, 0.6] {
        lathe(&mut p.iron, barrel + Vec3::Z * zz, &[(0.28 + (zz - 0.36).abs() * 0.05, 0.0), (0.285 + (zz - 0.36).abs() * 0.05, 0.03)], 1.0);
    }
    lathe(&mut water, barrel + Vec3::Z * 0.66, &[(0.0, 0.0), (0.255, 0.0), (0.255, 0.005)], 1.0);
    add_box(&mut p.furniture, barrel + Vec3::Z * 0.74 + f.across * 0.12, f.across * 0.2, f.front * 0.02, Vec3::Z * 0.015);
    // along the partition's kitchen side, between its door and the cooking hearth: a sideboard with bowls and a loaf,
    // a shelf of jugs over it, and past the hearth a pantry cupboard and a broom
    let (gap0, gap1) = (kitchen_door_a + 0.75, cook_a - 1.3);
    if gap1 - gap0 > 1.4 {
        let sb_a = (gap0 + gap1) * 0.5;
        let sb_half = ((gap1 - gap0) * 0.5 - 0.15).min(1.0);
        let sb = f.at(sb_a, part_d - 0.38, z0);
        table_at(&mut p.furniture, sb + Vec3::Z * 0.1, f.across, f.front, sb_half, 0.3);
        add_box(&mut p.furniture, sb + Vec3::Z * 0.06, f.across * (sb_half - 0.05), f.front * 0.28, Vec3::Z * 0.06);
        for q in 0..3 {
            let at = sb + f.across * (-sb_half + 0.3 + q as f32 * (sb_half - 0.3)) + Vec3::Z * 0.91;
            if q == 1 {
                lathe(&mut food, at, &[(0.0, 0.0), (0.13, 0.02), (0.14, 0.07), (0.08, 0.11), (0.0, 0.12)], 1.0);
            } else {
                lathe(&mut pots, at, &[(0.0, 0.0), (0.1, 0.0), (0.16, 0.07), (0.18, 0.09)], 1.0);
            }
        }
        wall_shelf(&mut p.furniture, &mut pots, &mut books, f.at(sb_a, part_d - 0.07, z0 + 1.6), -f.front, f.across, style.seed + 41);
        for q in 0..2 {
            herb_bundle(&mut greens, f.at(sb_a - 0.5 + q as f32 * 1.0, part_d - 0.25, z0 + h0 - 0.3), 0.35, style.seed + 43 + q);
        }
    }
    if ia - 0.3 - (cook_a + 1.35 + 0.96) > 1.3 {
        let pa = ia - 0.75;
        wardrobe(&mut p.furniture, &mut p.iron, f.at(pa, part_d - 0.38, z0), -f.front, f.across);
        // the broom leant against the wall beside it
        let broom = f.at(pa - 0.85, part_d - 0.12, z0);
        let lean = (Vec3::Z - f.front * 0.15).normalize();
        add_box(&mut p.furniture, broom + lean * 0.75, f.across * 0.015, lean.cross(f.across).normalize() * 0.015, lean * 0.7);
        lathe(&mut greens, broom - f.front * 0.04, &[(0.0, 0.0), (0.12, 0.0), (0.08, 0.3), (0.03, 0.4)], 1.0);
    }
    // under the stair's high end: sacks and a basket
    for q in 0..2 {
        sack(&mut sacking, f.at(a_top - 0.8 - q as f32 * 0.55, back + 0.45, z0), f.front, 1.0 - q as f32 * 0.12, style.seed + 63 + q as u64);
    }
    lathe(&mut p.furniture, f.at(a_top - 2.0, back + 0.4, z0), &[(0.0, 0.0), (0.18, 0.0), (0.22, 0.25), (0.23, 0.28)], 1.0);

    // ---- ceilings: joists over the ground storey, the upper floor on them with a well for the stair
    let ceiling = |p: &mut InteriorParts, z: f32, ia: f32, id: f32, well: Option<(f32, f32, f32, f32)>| {
        let n = ((2.0 * ia) / 0.9).floor() as i32;
        for k in 0..=n {
            let a = -ia + 0.15 + (2.0 * ia - 0.3) * k as f32 / n as f32;
            let inside_well = well.map(|(a0, a1, _, _)| a > a0 - 0.1 && a < a1 + 0.1).unwrap_or(false);
            if inside_well {
                // the joist stops at the well and the well's trimmer takes it
                let (_, _, d0, d1) = well.unwrap();
                let from = d1;
                add_box(&mut p.timber, f.at(a, (from + id) * 0.5, z - 0.11), f.across * 0.1, f.front * (id - from) * 0.5, Vec3::Z * 0.11);
                let _ = d0;
            } else {
                add_box(&mut p.timber, f.at(a, 0.0, z - 0.11), f.across * 0.1, f.front * id, Vec3::Z * 0.11);
            }
        }
        // a big beam across the middle
        add_box(&mut p.timber, f.at(0.0, 0.0, z - 0.33), f.across * ia, f.front * 0.18, Vec3::Z * 0.2);
    };
    if let Some(up) = upper {
        let (ua, ud) = halves(&up);
        let z1 = up.floor + 0.12;
        let well = (a_start + 0.9, a_top + 0.05, -ud, -ud + stair_w + 0.05);
        ceiling(&mut p, up.floor - 0.05, ia, id, Some((well.0, well.1, back, back + stair_w)));
        // the boards of the upper floor round the well (its underside the ground storey's ceiling)
        let slab = |p: &mut InteriorParts, a0: f32, a1: f32, d0: f32, d1: f32| {
            if a1 - a0 > 0.01 && d1 - d0 > 0.01 {
                add_box(&mut p.floors, f.at((a0 + a1) * 0.5, (d0 + d1) * 0.5, z1 - 0.06), f.across * (a1 - a0) * 0.5, f.front * (d1 - d0) * 0.5, Vec3::Z * 0.06);
                add_box(&mut p.inner_walls, f.at((a0 + a1) * 0.5, (d0 + d1) * 0.5, z1 - 0.2), f.across * (a1 - a0) * 0.5, f.front * (d1 - d0) * 0.5, Vec3::Z * 0.06);
            }
        };
        slab(&mut p, -ua, ua, well.3, ud);
        slab(&mut p, -ua, well.0, -ud, well.3);
        slab(&mut p, well.1, ua, -ud, well.3);
        // a rail round the well's open side
        for (x0, x1) in [(well.0, well.1)] {
            add_box(&mut p.timber, f.at((x0 + x1) * 0.5, well.3 + 0.04, z1 + 0.95), f.across * (x1 - x0) * 0.5, f.front * 0.035, Vec3::Z * 0.035);
            let n = ((x1 - x0) / 0.9).ceil() as i32;
            for q in 0..=n {
                add_box(&mut p.timber, f.at(x0 + (x1 - x0) * q as f32 / n as f32, well.3 + 0.04, z1 + 0.48), f.across * 0.035, f.front * 0.035, Vec3::Z * 0.48);
            }
        }
        add_box(&mut p.timber, f.at(well.0 - 0.02, (well.2 + well.3) * 0.5, z1 + 0.95), f.across * 0.035, f.front * (well.3 - well.2) * 0.5, Vec3::Z * 0.035);
        add_box(&mut p.timber, f.at(well.0 - 0.02, well.2 + 0.05, z1 + 0.48), f.across * 0.035, f.front * 0.035, Vec3::Z * 0.48);

        let h1 = up.height - 0.12;
        // the corridor along the back, between the well and the bedrooms' wall, off the side windows
        let side_u: Vec<(f32, f32)> = windows_on(1, "left").into_iter().chain(windows_on(1, "right")).collect();
        // the bedrooms along the front, about 5 m deep; behind them, round the stair, a sitting room
        let cor_d = clear_of(ud - 5.0, &side_u, 0.07, well.3 + 2.5, ud - 3.6);
        let front_u = windows_on(1, "front");
        let split_a = clear_of(0.0, &front_u, 0.07, -ua + 2.5, ua - 2.5);
        let door_l = (-ua + split_a) * 0.5 + 0.8;
        let door_r = (split_a + ua) * 0.5 - 0.8;
        partition(&mut p.inner_walls, &mut p.keep_clear, f.at(0.0, cor_d, z1), f.across, f.front, ua, h1, 0.14, &[(door_l, 0.5, 0.0, 2.1), (door_r, 0.5, 0.0, 2.1)]);
        for da in [door_l, door_r] {
            for e in [-1.0f32, 1.0] {
                add_box(&mut p.timber, f.at(da + e * 0.53, cor_d, z1 + 1.05), f.across * 0.05, f.front * 0.09, Vec3::Z * 1.05);
            }
            add_box(&mut p.timber, f.at(da, cor_d, z1 + 2.15), f.across * 0.58, f.front * 0.09, Vec3::Z * 0.06);
        }
        let split_mid = f.at(split_a, (cor_d + ud) * 0.5, z1);
        partition(&mut p.inner_walls, &mut p.keep_clear, split_mid, f.front, f.across, (ud - cor_d) * 0.5, h1, 0.14, &[]);
        p.rooms.push(Room { name: "sitting room", min: f.at(-ua, -ud, z1).min(f.at(ua, cor_d, z1 + h1)), max: f.at(-ua, -ud, z1).max(f.at(ua, cor_d, z1 + h1)) });
        p.rooms.push(Room { name: "main bedroom", min: f.at(-ua, cor_d, z1).min(f.at(split_a, ud, z1 + h1)), max: f.at(-ua, cor_d, z1).max(f.at(split_a, ud, z1 + h1)) });
        p.rooms.push(Room { name: "second bedroom", min: f.at(split_a, cor_d, z1).min(f.at(ua, ud, z1 + h1)), max: f.at(split_a, cor_d, z1).max(f.at(ua, ud, z1 + h1)) });

        // the sitting room: a settle against the bedrooms' wall facing a low table and an armchair on a big rug, a
        // bookcase, a sewing table by a window, a linen chest, a plant, pictures, two wall lamps
        let sit_mid = (well.3 + cor_d) * 0.5;
        // the settle between the two bedroom doors, as long as the wall between them allows
        let (gap_lo, gap_hi) = (door_l + 0.62, door_r - 0.62);
        let settle_a = (gap_lo + gap_hi) * 0.5;
        let settle_hl = ((gap_hi - gap_lo) * 0.5 - 0.06).min(0.95);
        let settle_at = f.at(settle_a, cor_d - 0.32, z1);
        if settle_hl >= 0.5 {
            settle(&mut p.furniture, &mut cloth, settle_at, f.across, -f.front, settle_hl);
        } else {
            chair(&mut p.furniture, settle_at, f.across, -f.front);
        }
        let low = settle_at - f.front * 1.05;
        add_box(&mut p.furniture, low + Vec3::Z * 0.42, f.across * 0.55, f.front * 0.32, Vec3::Z * 0.03);
        for (ea, ed) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            add_box(&mut p.furniture, low + f.across * ea * 0.48 + f.front * ed * 0.25 + Vec3::Z * 0.2, f.across * 0.03, f.front * 0.03, Vec3::Z * 0.2);
        }
        lathe(&mut pots, low + f.across * 0.25 + Vec3::Z * 0.45, &[(0.0, 0.0), (0.05, 0.0), (0.06, 0.06), (0.045, 0.1), (0.05, 0.12)], 1.0);
        add_box(&mut books[1], low - f.across * 0.2 + Vec3::Z * 0.47, f.across * 0.12, f.front * 0.09, Vec3::Z * 0.025);
        armchair(&mut p.furniture, &mut cloth, low - f.front * 0.95 + f.across * 1.0, f.across, (f.front + f.across * 0.5).normalize());
        rounded_box(&mut cloth[1], low - f.front * 0.1 + Vec3::Z * 0.012, f.across * 1.7, f.front * 1.1, Vec3::Z * 0.012, 0.01);
        rounded_box(&mut cloth[2], low - f.front * 0.1 + Vec3::Z * 0.016, f.across * 1.5, f.front * 0.9, Vec3::Z * 0.012, 0.01);
        let bc_d = clear_of(sit_mid, &windows_on(1, "left"), 0.55, well.3 + 0.7, cor_d - 0.7);
        bookcase(&mut p.furniture, &mut books, &mut pots, f.at(-ua + 0.2, bc_d, z1), f.across, f.front, style.seed + 7);
        let sew = f.at(ua - 0.5, sit_mid + 0.6, z1);
        table_at(&mut p.furniture, sew, f.front, f.across, 0.45, 0.3);
        chair(&mut p.furniture, sew - f.across * 0.6, f.front, f.across);
        rounded_box(&mut cloth[0], sew + Vec3::Z * 0.83, f.front * 0.25, f.across * 0.18, Vec3::Z * 0.02, 0.015);
        lathe(&mut cloth[3], sew + f.front * 0.25 + Vec3::Z * 0.8, &[(0.0, 0.0), (0.06, 0.0), (0.07, 0.04), (0.05, 0.08), (0.0, 0.08)], 1.0);
        chest(&mut p.furniture, &mut p.iron, f.at(ua - 0.35, cor_d - 0.8, z1), f.across, f.front);
        lathe(&mut pots, f.at(-ua + 0.5, cor_d - 0.45, z1), &[(0.0, 0.0), (0.16, 0.0), (0.2, 0.3), (0.22, 0.34)], 1.0);
        leafy(&mut greens, f.at(-ua + 0.5, cor_d - 0.45, z1 + 0.32), 0.6, style.seed);
        picture(&mut p, &mut cloth, f.at(settle_a, cor_d - 0.08, z1 + 1.75), -f.front, f.across, settle_hl.clamp(0.3, 0.95) * 0.58, 0.4, style.seed + 5);
        // a lamp beside the picture, on whichever side keeps it out of a doorway
        let lamp_a = [settle_a - settle_hl - 0.3, settle_a + settle_hl + 0.3].into_iter().find(|a| (a - door_l).abs() > 0.75 && (a - door_r).abs() > 0.75);
        if let Some(la) = lamp_a {
            wall_lamp(&mut p, f.at(la, cor_d - 0.09, z1 + 1.9), -f.front, 3.0, 7.0);
        }
        wall_lamp(&mut p, f.at(ua - 0.09, sit_mid - 0.6, z1 + 1.9), -f.across, 3.0, 7.0);
        hanging_lantern(&mut p, f.at(ua * 0.35, sit_mid, z1 + h1 - 0.05), 0.9, 4.5, 9.0);
        // a window seat with cushions under a window on each side wall, where one looks into this room
        for (wall, inward) in [("left", f.across), ("right", -f.across)] {
            if let Some(&(wd, whw)) = windows_on(1, wall).iter().find(|w| w.0 > well.3 + 0.6 && w.0 < cor_d - 0.6) {
                let side_a = if wall == "left" { -ua } else { ua };
                let seat = f.at(side_a, wd, z1) + inward * 0.28;
                add_box(&mut p.furniture, seat + Vec3::Z * 0.22, inward * 0.28, f.front * (whw + 0.25), Vec3::Z * 0.22);
                rounded_box(&mut cloth[0], seat + Vec3::Z * 0.49, inward * 0.26, f.front * (whw + 0.2), Vec3::Z * 0.05, 0.04);
                for e in [-1.0f32, 1.0] {
                    rounded_box(&mut cloth[2], seat - inward * 0.12 + f.front * e * (whw - 0.05) + Vec3::Z * 0.68, inward * 0.08, f.front * 0.18, Vec3::Z * 0.16, 0.07);
                }
            }
        }
        // a spinning wheel by the sewing table
        spinning_wheel(&mut p.furniture, f.at(ua - 1.5, sit_mid + 1.4, z1), f.front);

        // the main bedroom: a big bed against the left wall with a night table, a chest at its foot, a wardrobe and a
        // washstand on the inner walls, a rug, a chair with a shawl, clothes on pegs, a picture and a shelf
        let (b0, b1) = (-ua, split_a);
        let bmid = (cor_d + ud) * 0.5;
        let bed_d = clear_of(bmid, &windows_on(1, "left"), 0.9, cor_d + 1.0, ud - 1.0);
        let bed = f.at(b0 + 0.02, bed_d, z1);
        bed_at(&mut p, &mut cloth, bed, f.across, f.front, 0.85, true);
        chest(&mut p.furniture, &mut p.iron, bed + f.across * 2.4, f.across, f.front);
        let night = bed + f.front * 1.25 + f.across * 0.3;
        add_box(&mut p.furniture, night + Vec3::Z * 0.3, f.across * 0.22, f.front * 0.2, Vec3::Z * 0.3);
        candle(&mut p, &mut wax, night + Vec3::Z * 0.62, 2.5);
        add_box(&mut books[3], night + f.across * 0.08 + Vec3::Z * 0.63, f.across * 0.08, f.front * 0.11, Vec3::Z * 0.02);
        wardrobe(&mut p.furniture, &mut p.iron, f.at(b1 - 0.68, cor_d + 0.42, z1), f.front, f.across);
        let ws = f.at(b1 - 0.35, ud - 1.0, z1);
        table_at(&mut p.furniture, ws, f.front, f.across, 0.3, 0.25);
        lathe(&mut pots, ws + Vec3::Z * 0.8, &[(0.0, 0.0), (0.12, 0.0), (0.2, 0.08), (0.22, 0.1)], 1.0);
        lathe(&mut pots, ws + f.front * 0.14 + Vec3::Z * 0.8, &[(0.0, 0.0), (0.05, 0.0), (0.07, 0.1), (0.04, 0.2), (0.05, 0.25)], 1.0);
        rounded_box(&mut cloth[2], ws - f.front * 0.18 + Vec3::Z * 0.82, f.front * 0.1, f.across * 0.14, Vec3::Z * 0.025, 0.02);
        rounded_box(&mut cloth[1], f.at((b0 + b1) * 0.5 + 0.35, bmid, z1 + 0.012), f.across * 1.0, f.front * 1.25, Vec3::Z * 0.012, 0.01);
        chair(&mut p.furniture, f.at(b1 - 1.1, ud - 0.75, z1), f.across, -f.front);
        hanging_coat(&mut cloth[0], f.at(b1 - 1.1, ud - 0.6, z1 + 0.55), -f.front, 0.6);
        peg_rail(&mut p, &mut cloth, f.at(b0 + 1.45, cor_d + 0.07, z1 + 1.78), f.across, f.front, 3, 0.5);
        hanging_lantern(&mut p, f.at((b0 + b1) * 0.5, bmid, z1 + h1 - 0.05), 0.9, 5.0, 9.0);
        picture(&mut p, &mut cloth, f.at(b0 + 0.1, bed_d, z1 + 1.75), f.across, f.front, 0.42, 0.32, style.seed);
        wall_shelf(&mut p.furniture, &mut pots, &mut books, f.at(b1 - 0.08, bmid + 0.4, z1 + 1.5), -f.across, f.front, style.seed + 1);

        // the second bedroom: two beds heads to the right wall, a rug between, a desk with books under the front
        // window, a chest, a shelf, a picture, clothes on pegs
        let (c0, c1) = (split_a, ua);
        for e in [-1.0f32, 1.0] {
            // (a narrow bed's head stays under the sills, so it may stand below a window)
            let bd = (bmid + e * 1.15).clamp(cor_d + 0.6, ud - 0.6);
            let b = f.at(c1 - 0.02, bd, z1);
            bed_at(&mut p, &mut cloth, b, -f.across, f.front, 0.48, false);
            chest(&mut p.furniture, &mut p.iron, b - f.across * 2.35, -f.across, f.front);
        }
        rounded_box(&mut cloth[2], f.at(c1 - 1.1, bmid, z1 + 0.012), f.across * 0.95, f.front * 0.45, Vec3::Z * 0.012, 0.01);
        let desk_a = clear_of((c0 + c1) * 0.5 - 0.6, &[], 0.6, c0 + 0.8, c1 - 0.8);
        let desk = f.at(desk_a, ud - 0.45, z1);
        table_at(&mut p.furniture, desk, f.across, f.front, 0.6, 0.3);
        chair(&mut p.furniture, desk - f.front * 0.6, f.across, f.front);
        for q in 0..5 {
            let bk = desk + f.across * (0.2 + q as f32 * 0.07) + Vec3::Z * (0.8 + 0.12);
            add_box(binding(&mut books, style.seed, 400 + q), bk, f.across * 0.03, f.front * 0.1, Vec3::Z * (0.11 + r(400 + q) * 0.03));
        }
        // an open book: two pale pages on its cover, a quill in a pot beside it
        add_box(&mut books[2], desk - f.across * 0.15 + Vec3::Z * 0.805, f.across * 0.21, f.front * 0.15, Vec3::Z * 0.006);
        for e in [-1.0f32, 1.0] {
            let page = (f.across * e + Vec3::Z * 0.12).normalize();
            add_box(&mut paper, desk - f.across * 0.15 + f.across * e * 0.1 + Vec3::Z * 0.818, page * 0.095, f.front * 0.135, page.cross(f.front).normalize() * 0.004);
        }
        lathe(&mut pots, desk + f.across * 0.1 - f.front * 0.18 + Vec3::Z * 0.8, &[(0.0, 0.0), (0.035, 0.0), (0.035, 0.07), (0.0, 0.07)], 1.0);
        add_box(&mut paper, desk + f.across * 0.1 - f.front * 0.18 + Vec3::Z * 0.95 + f.across * 0.02, (Vec3::Z + f.across * 0.2).normalize() * 0.11, f.front * 0.004, f.across * 0.015);
        candle(&mut p, &mut wax, desk - f.across * 0.5 - f.front * 0.15 + Vec3::Z * 0.8, 1.3);
        hanging_lantern(&mut p, f.at((c0 + c1) * 0.5, bmid, z1 + h1 - 0.05), 0.9, 5.0, 9.0);
        picture(&mut p, &mut cloth, f.at(c0 + 0.08, bmid, z1 + 1.65), f.across, f.front, 0.38, 0.3, style.seed + 2);
        wall_shelf(&mut p.furniture, &mut pots, &mut books, f.at(c0 + 0.08, bmid + 1.5, z1 + 1.5), f.across, f.front, style.seed + 3);
        peg_rail(&mut p, &mut cloth, f.at(c1 - 1.65, cor_d + 0.07, z1 + 1.72), f.across, f.front, 2, 0.5);

        // the top storey's ceiling, under the roof
        ceiling(&mut p, up.floor + up.height, ua, ud, None);
        add_box(&mut p.inner_walls, f.at(0.0, 0.0, up.floor + up.height + 0.05), f.across * ua, f.front * ud, Vec3::Z * 0.05);
    } else {
        ceiling(&mut p, ground.floor + ground.height, ia, id, None);
        add_box(&mut p.inner_walls, f.at(0.0, 0.0, ground.floor + ground.height + 0.05), f.across * ia, f.front * id, Vec3::Z * 0.05);
    }

    }
    // ---- the door, swung open into the room on its hinges
    let dd = shell.door;
    let dout = dd.side.out();
    let dalong = dd.side.along();
    let half_out = if dout.x != 0.0 { ground.half[0] } else { ground.half[1] };
    let hinge = Vec3::new(c.x, c.y, ground.floor) + dout * (half_out - t * 0.5) + dalong * (dd.at - dd.half_width + 0.04);
    let swing = style.door_swing;
    let leaf_dir = (dalong * swing.cos() - dout * swing.sin()).normalize();
    let leaf_w = dd.half_width * 2.0 - 0.1;
    add_box(&mut p.timber, hinge + leaf_dir * leaf_w * 0.5 + Vec3::Z * (dd.bottom + (dd.top - dd.bottom - 0.08) * 0.5 + 0.06), leaf_dir * leaf_w * 0.5, leaf_dir.cross(Vec3::Z) * 0.04, Vec3::Z * (dd.top - dd.bottom - 0.08) * 0.5);
    for zz in [0.4f32, 1.7] {
        add_box(&mut p.door_iron, hinge + leaf_dir * leaf_w * 0.35 + Vec3::Z * (dd.bottom + zz), leaf_dir * leaf_w * 0.33, leaf_dir.cross(Vec3::Z) * 0.05, Vec3::Z * 0.025);
    }

    for (k, m) in cloth.into_iter().enumerate() {
        p.things.push((m, style.cloth[k]));
    }
    p.things.push((pots, [0.66, 0.42, 0.28]));
    p.things.push((plates, [0.8, 0.76, 0.68]));
    p.things.push((glazed, [0.42, 0.55, 0.7]));
    for (m, c) in books.into_iter().zip(BOOK_COLOURS) {
        p.things.push((m, c));
    }
    p.things.push((food, [0.78, 0.55, 0.28]));
    p.things.push((greens, [0.36, 0.48, 0.22]));
    p.things.push((brass, [0.85, 0.65, 0.3]));
    p.things.push((wax, [0.95, 0.92, 0.82]));
    p.things.push((water, [0.18, 0.3, 0.34]));
    p.things.push((paper, [0.93, 0.9, 0.82]));
    p.things.push((sacking, [0.72, 0.62, 0.45]));
    p
}

/// An inner wall: both its faces are room walls.
#[allow(clippy::too_many_arguments)]
fn partition(m: &mut MeshData, clear: &mut Vec<(Vec3, Vec3, &'static str)>, mid: Vec3, along: Vec3, out: Vec3, len: f32, height: f32, thick: f32, holes: &[(f32, f32, f32, f32)]) {
    // the way through each door, a step each side
    for &(at, hw, bottom, top) in holes {
        let c = mid + along * at;
        keep(clear, c + along * (hw - 0.04) + out * (thick * 0.5 + 0.6) + Vec3::Z * (bottom + 0.2), c - along * (hw - 0.04) - out * (thick * 0.5 + 0.6) + Vec3::Z * (top - 0.04), "a door between rooms");
    }
    let mut other = MeshData::default();
    holed_wall(m, &mut other, mid, along, out, len, height, thick, holes);
    let base = m.vertices.len() as u32;
    m.vertices.extend(other.vertices);
    m.indices.extend(other.indices.iter().map(|i| i + base));
}

/// A fireplace against a wall: a stone surround and hearth, a chimney breast up to the ceiling, a timber mantel with
/// jugs and candles, logs on iron dogs and the fire in them, a pot hanging over it. `at` is the wall's room face at the
/// floor, `into` points into the room, `along` along the wall.
fn hearth(p: &mut InteriorParts, at: Vec3, into: Vec3, along: Vec3, height: f32, pots: &mut MeshData, wax: &mut MeshData) {
    let back = at + into * 0.3;
    // the surround: two cheeks and a lintel, the opening's back dark
    for e in [-1.0f32, 1.0] {
        add_box(&mut p.stone, back + along * e * 0.8 + Vec3::Z * 0.7, along * 0.2, into * 0.32, Vec3::Z * 0.7);
    }
    add_box(&mut p.stone, back + Vec3::Z * 1.3, along * 1.0, into * 0.32, Vec3::Z * 0.15);
    add_box(&mut p.iron, back - into * 0.2 + Vec3::Z * 0.6, along * 0.6, into * 0.08, Vec3::Z * 0.6);
    // the chimney breast to the ceiling
    add_box(&mut p.stone, at + into * 0.25 + Vec3::Z * (1.45 + (height - 1.45) * 0.5), along * 0.85, into * 0.25, Vec3::Z * (height - 1.45) * 0.5);
    // the hearthstone
    add_box(&mut p.stone, at + into * 0.8 + Vec3::Z * 0.04, along * 1.1, into * 0.5, Vec3::Z * 0.04);
    // the mantel and what's on it
    add_box(&mut p.timber, back + into * 0.08 + Vec3::Z * 1.5, along * 1.15, into * 0.42, Vec3::Z * 0.06);
    for q in 0..3 {
        lathe(pots, back + into * 0.1 + along * (-0.75 + q as f32 * 0.5) + Vec3::Z * 1.56, &[(0.0, 0.0), (0.06, 0.0), (0.08, 0.1), (0.05, 0.18), (0.06, 0.22)], 1.0);
    }
    for e in [-1.0f32, 1.0] {
        lathe(wax, back + into * 0.1 + along * e * 1.0 + Vec3::Z * 1.56, &[(0.0, 0.0), (0.03, 0.0), (0.03, 0.18), (0.0, 0.18)], 1.0);
        add_box(&mut p.flames, back + into * 0.1 + along * e * 1.0 + Vec3::Z * 1.77, along * 0.012, into * 0.012, Vec3::Z * 0.03);
    }
    // logs on dogs, the fire, embers
    let fire = back + into * 0.02 + Vec3::Z * 0.12;
    for e in [-1.0f32, 1.0] {
        add_box(&mut p.iron, fire + along * e * 0.35 + Vec3::Z * 0.05, along * 0.03, into * 0.22, Vec3::Z * 0.06);
    }
    for (k, a) in [(-0.1f32, 0.3f32), (0.12, -0.25), (0.0, 0.05)].iter().enumerate() {
        let dir = (along * a.1.cos() + into * a.1.sin()).normalize();
        add_box(&mut p.furniture, fire + along * a.0 + Vec3::Z * (0.12 + k as f32 * 0.1), dir * 0.42, dir.cross(Vec3::Z) * 0.07, Vec3::Z * 0.07);
    }
    for k in 0..5 {
        let o = (k as f32 - 2.0) * 0.13;
        add_box(&mut p.flames, fire + along * o + Vec3::Z * (0.38 + (k % 2) as f32 * 0.08), along * 0.06, into * 0.06, Vec3::Z * (0.18 - (o.abs() * 0.4)));
    }
    add_box(&mut p.flames, fire + Vec3::Z * 0.02, along * 0.45, into * 0.2, Vec3::Z * 0.02);
    // a pot on a hook over the fire
    add_box(&mut p.iron, fire + Vec3::Z * 0.95, along * 0.01, into * 0.01, Vec3::Z * 0.35);
    lathe(&mut p.iron, fire + Vec3::Z * 0.42, &[(0.0, 0.0), (0.16, 0.02), (0.2, 0.12), (0.18, 0.24), (0.19, 0.26)], 1.0);
    p.lights.push((fire + into * 0.5 + Vec3::Z * 0.5, [1.0, 0.55, 0.22], 9.0, 9.0));
}

/// A table: top and four legs, `half_long` along `along`, `half_wide` across.
fn table_at(m: &mut MeshData, at: Vec3, along: Vec3, across: Vec3, half_long: f32, half_wide: f32) {
    add_box(m, at + Vec3::Z * 0.76, along * half_long, across * half_wide, Vec3::Z * 0.04);
    for (ea, ed) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        add_box(m, at + along * ea * (half_long - 0.1) + across * ed * (half_wide - 0.08) + Vec3::Z * 0.36, along * 0.05, across * 0.05, Vec3::Z * 0.36);
    }
    add_box(m, at + Vec3::Z * 0.66, along * (half_long - 0.12), across * (half_wide - 0.1), Vec3::Z * 0.04);
}

fn bench(m: &mut MeshData, at: Vec3, along: Vec3, across: Vec3, half_long: f32) {
    add_box(m, at + Vec3::Z * 0.44, along * half_long, across * 0.17, Vec3::Z * 0.035);
    for e in [-1.0f32, 1.0] {
        add_box(m, at + along * e * (half_long - 0.15) + Vec3::Z * 0.21, along * 0.04, across * 0.14, Vec3::Z * 0.21);
    }
}

/// A chair facing `face`.
fn chair(m: &mut MeshData, at: Vec3, side: Vec3, face: Vec3) {
    add_box(m, at + Vec3::Z * 0.46, side * 0.22, face * 0.22, Vec3::Z * 0.03);
    for (ea, ed) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        add_box(m, at + side * ea * 0.18 + face * ed * 0.18 + Vec3::Z * 0.22, side * 0.025, face * 0.025, Vec3::Z * 0.22);
    }
    for e in [-1.0f32, 1.0] {
        add_box(m, at + side * e * 0.18 - face * 0.19 + Vec3::Z * 0.75, side * 0.025, face * 0.025, Vec3::Z * 0.28);
    }
    for zz in [0.72f32, 0.95] {
        add_box(m, at - face * 0.19 + Vec3::Z * zz, side * 0.18, face * 0.02, Vec3::Z * 0.04);
    }
}

/// A bed with its head against a wall at `at` (the middle of its head end at the floor), running along `along` into
/// the room, `half_wide` across: frame, posts, mattress, blanket over most of it, a pillow or two.
fn bed_at(p: &mut InteriorParts, cloth: &mut [MeshData], at: Vec3, along: Vec3, across: Vec3, half_wide: f32, big: bool) {
    let len = 2.05;
    let mid = at + along * len * 0.5;
    add_box(&mut p.furniture, mid + Vec3::Z * 0.28, along * len * 0.5, across * half_wide, Vec3::Z * 0.1);
    for (ea, ed) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        let post_h = if ea < 0.0 { if big { 0.75 } else { 0.5 } } else { 0.25 };
        add_box(&mut p.furniture, mid + along * ea * (len * 0.5 - 0.04) + across * ed * (half_wide - 0.04) + Vec3::Z * post_h, along * 0.05, across * 0.05, Vec3::Z * post_h);
    }
    add_box(&mut p.furniture, at + along * 0.04 + Vec3::Z * if big { 0.95 } else { 0.7 }, along * 0.03, across * half_wide, Vec3::Z * if big { 0.35 } else { 0.22 });
    rounded_box(&mut cloth[3], mid + Vec3::Z * 0.48, along * (len * 0.5 - 0.06), across * (half_wide - 0.04), Vec3::Z * 0.1, 0.07);
    // the blanket: over the top and falling down both sides, its edges soft
    rounded_box(&mut cloth[0], mid + along * 0.28 + Vec3::Z * 0.5, along * (len * 0.5 - 0.3), across * (half_wide + 0.03), Vec3::Z * 0.11, 0.06);
    rounded_box(&mut cloth[0], mid + along * (0.28 + len * 0.5 - 0.31) + Vec3::Z * 0.6, along * 0.07, across * (half_wide + 0.025), Vec3::Z * 0.035, 0.03);
    let pillows = if big { 2 } else { 1 };
    for q in 0..pillows {
        let o = if pillows == 1 { 0.0 } else { (q as f32 - 0.5) * half_wide };
        rounded_box(&mut cloth[2], at + along * 0.3 + across * o + Vec3::Z * 0.64, along * 0.17, across * (half_wide / pillows as f32 - 0.06), Vec3::Z * 0.07, 0.065);
    }
}

fn chest(m: &mut MeshData, iron: &mut MeshData, at: Vec3, along: Vec3, across: Vec3) {
    add_box(m, at + Vec3::Z * 0.25, along * 0.25, across * 0.5, Vec3::Z * 0.25);
    add_box(m, at + Vec3::Z * 0.53, along * 0.27, across * 0.52, Vec3::Z * 0.04);
    for e in [-0.6f32, 0.6] {
        add_box(iron, at + across * e * 0.5 + Vec3::Z * 0.28, along * 0.27, across * 0.025, Vec3::Z * 0.28);
    }
}

fn wardrobe(m: &mut MeshData, iron: &mut MeshData, at: Vec3, face: Vec3, side: Vec3) {
    add_box(m, at + Vec3::Z * 1.05, face * 0.3, side * 0.55, Vec3::Z * 1.05);
    add_box(m, at + Vec3::Z * 2.13, face * 0.34, side * 0.6, Vec3::Z * 0.05);
    add_box(m, at + face * 0.31 + Vec3::Z * 1.05, face * 0.01, side * 0.01, Vec3::Z * 0.95);
    for e in [-1.0f32, 1.0] {
        add_box(iron, at + face * 0.32 + side * e * 0.08 + Vec3::Z * 1.1, face * 0.02, side * 0.015, Vec3::Z * 0.07);
    }
}

/// A dresser: a cupboard below, rows of plates standing on shelves above.
fn dresser(m: &mut MeshData, plates: &mut MeshData, pots: &mut MeshData, at: Vec3, along: Vec3, face: Vec3) {
    let base = at + face * 0.28;
    add_box(m, base + Vec3::Z * 0.45, along * 0.85, face * 0.27, Vec3::Z * 0.45);
    add_box(m, base + Vec3::Z * 0.92, along * 0.9, face * 0.3, Vec3::Z * 0.03);
    let top = at + face * 0.12;
    for e in [-1.0f32, 1.0] {
        add_box(m, top + along * e * 0.82 + Vec3::Z * 1.5, along * 0.03, face * 0.12, Vec3::Z * 0.55);
    }
    for lvl in 0..3 {
        let z = 1.05 + lvl as f32 * 0.35;
        add_box(m, top + Vec3::Z * z, along * 0.82, face * 0.12, Vec3::Z * 0.015);
        for q in 0..5 {
            let pc = top + along * (-0.6 + q as f32 * 0.3) + Vec3::Z * (z + 0.13) - face * 0.04;
            // a plate standing on edge, leaning back against the rail
            disc(plates, pc, (face + Vec3::Z * 0.25).normalize(), along, 0.12);
        }
    }
    add_box(m, top + Vec3::Z * 2.08, along * 0.9, face * 0.16, Vec3::Z * 0.04);
    for q in 0..3 {
        lathe(pots, base + along * (-0.5 + q as f32 * 0.5) + Vec3::Z * 0.95, &[(0.0, 0.0), (0.06, 0.0), (0.09, 0.08), (0.06, 0.18), (0.07, 0.2)], 1.0);
    }
}

/// A framed picture on a wall at `at`, facing `face`: a timber frame round a painted field (a hill and a sky in the
/// house's cloth colours).
#[allow(clippy::too_many_arguments)]
fn picture(p: &mut InteriorParts, cloth: &mut [MeshData], at: Vec3, face: Vec3, along: Vec3, hw: f32, hh: f32, seed: u64) {
    // the frame: four mitred bars, a little proud of the canvas
    for e in [-1.0f32, 1.0] {
        add_box(&mut p.timber, at + Vec3::Z * e * (hh + 0.025) + face * 0.02, along * (hw + 0.05), face * 0.025, Vec3::Z * 0.025);
        add_box(&mut p.timber, at + along * e * (hw + 0.025) + face * 0.02, along * 0.025, face * 0.025, Vec3::Z * (hh + 0.05));
    }
    add_box(&mut p.timber, at, along * hw, face * 0.006, Vec3::Z * hh);
    // the painting: a sky in two bands, far hills, a near hill, a sun or moon, a little house or a tree
    let on = |k: f32| at + face * (0.007 + k * 0.001);
    let flat = |m: &mut MeshData, pts: &[(f32, f32)], k: f32| {
        let base = m.vertices.len() as u32;
        for &(u, v) in pts {
            m.vertices.push(Vertex { pos: (on(k) + along * u * hw + Vec3::Z * v * hh).to_array(), normal: face.to_array(), uv: [0.5, 0.5] });
        }
        for i in 1..pts.len() as u32 - 1 {
            m.indices.extend([base, base + i, base + i + 1, base, base + i + 1, base + i]);
        }
    };
    let (sky, hills, near) = if seed.is_multiple_of(2) { (2usize, 0usize, 3usize) } else { (2, 1, 3) };
    flat(&mut cloth[sky], &[(-1.0, -0.2), (1.0, -0.2), (1.0, 1.0), (-1.0, 1.0)], 0.0);
    let ridge: Vec<(f32, f32)> = (0..=12).map(|k| {
        let u = k as f32 / 6.0 - 1.0;
        (u, -0.1 + 0.25 * (u * 2.7 + seed as f32).sin().abs() + 0.1 * (u * 7.0 + seed as f32 * 0.3).sin())
    }).collect();
    let mut hill = vec![(-1.0f32, -1.0f32), (1.0, -1.0)];
    hill.extend(ridge.iter().rev());
    flat(&mut cloth[hills], &hill, 1.0);
    let near_pts: Vec<(f32, f32)> = std::iter::once((1.0f32, -1.0f32)).chain(std::iter::once((-1.0, -1.0))).chain((0..=10).map(|k| {
        let u = k as f32 / 5.0 - 1.0;
        (u, -0.55 + 0.2 * (1.0 - (u - 0.3).powi(2)).max(0.0))
    })).collect();
    flat(&mut cloth[near], &near_pts, 2.0);
    let sun: Vec<(f32, f32)> = (0..16).map(|k| {
        let a = k as f32 / 16.0 * std::f32::consts::TAU;
        (-0.55 + a.cos() * 0.13 * hh / hw, 0.62 + a.sin() * 0.13)
    }).collect();
    flat(&mut cloth[3], &sun, 1.5);
    // a tree on the near hill: a trunk and a round crown
    flat(&mut cloth[hills], &[(0.45, -0.4), (0.49, -0.4), (0.49, -0.1), (0.45, -0.1)], 3.0);
    let crown: Vec<(f32, f32)> = (0..14).map(|k| {
        let a = k as f32 / 14.0 * std::f32::consts::TAU;
        (0.47 + a.cos() * 0.14 * hh / hw, 0.0 + a.sin() * 0.16)
    }).collect();
    flat(&mut cloth[1], &crown, 3.0);
}

/// Books' bindings: deep red, green, blue, brown leather, ochre.
const BOOK_COLOURS: [[f32; 3]; 5] = [[0.45, 0.18, 0.14], [0.2, 0.32, 0.22], [0.18, 0.22, 0.38], [0.4, 0.27, 0.16], [0.6, 0.46, 0.22]];

/// One book's binding, picked by a fixed hash so a shelf mixes them.
fn binding(books: &mut [MeshData], seed: u64, k: u64) -> &mut MeshData {
    let n = books.len();
    &mut books[((hash(seed ^ 0x5bd1, k) * n as f32) as usize).min(n - 1)]
}

/// A shelf on a wall at `at` (its back), facing `face`: books and a jug or two on it.
#[allow(clippy::too_many_arguments)]
fn wall_shelf(m: &mut MeshData, pots: &mut MeshData, books: &mut [MeshData], at: Vec3, face: Vec3, along: Vec3, seed: u64) {
    add_box(m, at + face * 0.14, along * 0.6, face * 0.14, Vec3::Z * 0.025);
    for e in [-1.0f32, 1.0] {
        add_box(m, at + face * 0.08 + along * e * 0.45 - Vec3::Z * 0.1, along * 0.02, face * 0.08, Vec3::Z * 0.1);
    }
    for q in 0..6 {
        let hgt = 0.1 + hash(seed, q) * 0.05;
        add_box(binding(books, seed, q), at + face * 0.13 + along * (-0.5 + q as f32 * 0.055) + Vec3::Z * (0.025 + hgt), along * 0.024, face * 0.09, Vec3::Z * hgt);
    }
    lathe(pots, at + face * 0.14 + along * 0.3 + Vec3::Z * 0.025, &[(0.0, 0.0), (0.06, 0.0), (0.08, 0.09), (0.05, 0.17), (0.06, 0.2)], 1.0);
}

/// A candle in a holder, its flame and its light.
fn candle(p: &mut InteriorParts, wax: &mut MeshData, at: Vec3, strength: f32) {
    lathe(&mut p.iron, at, &[(0.0, 0.0), (0.06, 0.0), (0.06, 0.015), (0.02, 0.02), (0.02, 0.04)], 1.0);
    lathe(wax, at + Vec3::Z * 0.04, &[(0.0, 0.0), (0.022, 0.0), (0.022, 0.12), (0.0, 0.12)], 1.0);
    add_box(&mut p.flames, at + Vec3::Z * 0.185, Vec3::X * 0.01, Vec3::Y * 0.01, Vec3::Z * 0.025);
    p.lights.push((at + Vec3::Z * 0.3, [1.0, 0.62, 0.3], strength, 5.0));
}

/// A lantern hanging on a chain from the ceiling at `top`, `drop` below it.
fn hanging_lantern(p: &mut InteriorParts, top: Vec3, drop: f32, strength: f32, reach: f32) {
    add_box(&mut p.iron, top - Vec3::Z * drop * 0.5, Vec3::X * 0.012, Vec3::Y * 0.012, Vec3::Z * drop * 0.5);
    let at = top - Vec3::Z * (drop + 0.18);
    add_box(&mut p.flames, at, Vec3::X * 0.09, Vec3::Y * 0.09, Vec3::Z * 0.13);
    for (ex, ey) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        add_box(&mut p.iron, at + Vec3::new(ex, ey, 0.0) * 0.1, Vec3::X * 0.012, Vec3::Y * 0.012, Vec3::Z * 0.15);
    }
    add_box(&mut p.iron, at + Vec3::Z * 0.16, Vec3::X * 0.13, Vec3::Y * 0.13, Vec3::Z * 0.02);
    add_box(&mut p.iron, at - Vec3::Z * 0.15, Vec3::X * 0.11, Vec3::Y * 0.11, Vec3::Z * 0.015);
    // the light just under the lantern, so its own base casts no shadow over the room
    p.lights.push((at - Vec3::Z * 0.24, [1.0, 0.66, 0.34], strength, reach));
}

/// A lamp on a bracket on a wall, `face` into the room.
fn wall_lamp(p: &mut InteriorParts, at: Vec3, face: Vec3, strength: f32, reach: f32) {
    add_box(&mut p.iron, at + face * 0.12, face * 0.12, face.cross(Vec3::Z) * 0.015, Vec3::Z * 0.015);
    let l = at + face * 0.24 - Vec3::Z * 0.12;
    add_box(&mut p.flames, l, Vec3::X * 0.06, Vec3::Y * 0.06, Vec3::Z * 0.09);
    add_box(&mut p.iron, l + Vec3::Z * 0.11, Vec3::X * 0.08, Vec3::Y * 0.08, Vec3::Z * 0.015);
    p.lights.push((l + face * 0.1, [1.0, 0.66, 0.34], strength, reach));
}

/// A full sack standing on the floor at `at`, slumped a little and flattened toward `face` (where it leans), its
/// neck gathered and tied, the cloth above the tie frilled out and folded over. Smooth, and its own size.
fn sack(m: &mut MeshData, at: Vec3, face: Vec3, size: f32, seed: u64) {
    // (height, radius) up the sack, in metres at size 1
    let prof: [(f32, f32); 12] = [(0.0, 0.0), (0.0, 0.15), (0.025, 0.205), (0.09, 0.238), (0.25, 0.252), (0.42, 0.244), (0.55, 0.215), (0.63, 0.15), (0.67, 0.075), (0.705, 0.07), (0.75, 0.1), (0.73, 0.0)];
    let segs = 28usize;
    let side = face.cross(Vec3::Z).normalize_or(Vec3::X);
    let face = Vec3::Z.cross(side);
    let (ph, sq) = (hash(seed, 1) * 6.28, 0.86 + hash(seed, 2) * 0.08);
    let base = m.vertices.len() as u32;
    let mut pos = Vec::new();
    for (k, &(z, r)) in prof.iter().enumerate() {
        for j in 0..segs {
            let a = j as f32 / segs as f32 * std::f32::consts::TAU;
            // lumpy where the contents press out, the frill above the tie wavier still
            let wob = if k >= 9 { 0.16 * (5.0 * a + ph).sin() } else { 0.05 * (3.0 * a + ph).sin() + 0.035 * (5.0 * a + ph * 1.7).sin() };
            let slump = 1.0 + 0.06 * (z / 0.3).min(1.0) * (1.0 - z / 0.75).max(0.0);
            let d = side * a.cos() + face * a.sin() * sq;
            pos.push(at + (d * r * (1.0 + wob) * slump + Vec3::Z * z) * size);
        }
    }
    let mut idx = Vec::new();
    for i in 0..prof.len() - 1 {
        for j in 0..segs {
            let (a, b) = (i * segs + j, i * segs + (j + 1) % segs);
            let (c, d) = (a + segs, b + segs);
            idx.extend([a, d, b, a, c, d]);
        }
    }
    // smooth normals: each corner the sum of its triangles' faces
    let mut nrm = vec![Vec3::ZERO; pos.len()];
    for t in idx.chunks(3) {
        let n = (pos[t[1]] - pos[t[0]]).cross(pos[t[2]] - pos[t[0]]);
        for &i in t {
            nrm[i] += n;
        }
    }
    for (i, p) in pos.iter().enumerate() {
        let (j, k) = (i % segs, i / segs);
        m.vertices.push(Vertex { pos: p.to_array(), normal: nrm[i].normalize_or(Vec3::Z).to_array(), uv: [j as f32 / segs as f32 * 1.6, prof[k].0 * 2.0] });
    }
    m.indices.extend(idx.into_iter().map(|i| base + i as u32));
}

/// A box with rounded edges (cushions, bedding, rugs, sacks): middle, three half-axes, the edges' radius.
pub fn rounded_box(m: &mut MeshData, c: Vec3, a: Vec3, b: Vec3, h: Vec3, radius: f32) {
    let (ax, bx, hx) = (a.normalize_or(Vec3::X), b.normalize_or(Vec3::Y), h.normalize_or(Vec3::Z));
    let half = Vec3::new(a.length(), b.length(), h.length());
    let r = radius.min(half.x).min(half.y).min(half.z).max(0.001);
    let inner = half - Vec3::splat(r);
    // samples across each face: thick at the edges, where the rounding is
    let ticks = |hl: f32| {
        let k = r / hl;
        [-1.0, -1.0 + 0.3 * k, -1.0 + k, 1.0 - k, 1.0 - 0.3 * k, 1.0]
    };
    let faces: [(usize, f32); 6] = [(0, 1.0), (0, -1.0), (1, 1.0), (1, -1.0), (2, 1.0), (2, -1.0)];
    for (axis, sign) in faces {
        let (u_ax, v_ax) = ((axis + 1) % 3, (axis + 2) % 3);
        let (tu, tv) = (ticks(half[u_ax]), ticks(half[v_ax]));
        let base = m.vertices.len() as u32;
        for &sv in &tv {
            for &su in &tu {
                let mut q = Vec3::ZERO;
                q[axis] = sign * half[axis];
                q[u_ax] = su * half[u_ax];
                q[v_ax] = sv * half[v_ax];
                let core = q.clamp(-inner, inner);
                let n = (q - core).normalize_or(Vec3::ZERO);
                let local = core + n * r;
                let pos = c + ax * local.x + bx * local.y + hx * local.z;
                let nrm = (ax * n.x + bx * n.y + hx * n.z).normalize_or(Vec3::Z);
                m.vertices.push(Vertex { pos: pos.to_array(), normal: nrm.to_array(), uv: [(su + 1.0) * 0.5, (sv + 1.0) * 0.5] });
            }
        }
        let wv = tu.len() as u32;
        let out_dir = {
            let mut o = Vec3::ZERO;
            o[axis] = sign;
            ax * o.x + bx * o.y + hx * o.z
        };
        for j in 0..tv.len() as u32 - 1 {
            for i in 0..wv - 1 {
                let (p0, p1, p2, p3) = (base + j * wv + i, base + j * wv + i + 1, base + (j + 1) * wv + i + 1, base + (j + 1) * wv + i);
                let (a0, a1, a2) = (Vec3::from(m.vertices[p0 as usize].pos), Vec3::from(m.vertices[p1 as usize].pos), Vec3::from(m.vertices[p2 as usize].pos));
                if (a1 - a0).cross(a2 - a0).dot(out_dir) >= 0.0 {
                    m.indices.extend([p0, p1, p2, p0, p2, p3]);
                } else {
                    m.indices.extend([p0, p2, p1, p0, p3, p2]);
                }
            }
        }
    }
}

/// A turned shape pressed flat against a wall: `face` is the way out from the wall; `flat` how much it keeps of its
/// depth (1 round, 0.4 a cloak against a wall).
pub fn lathe_flat(m: &mut MeshData, at: Vec3, prof: &[(f32, f32)], face: Vec3, flat: f32) {
    let mut tmp = MeshData::default();
    lathe(&mut tmp, at, prof, 1.0);
    let base = m.vertices.len() as u32;
    for v in tmp.vertices {
        let d = Vec3::from(v.pos) - at;
        let along = d.dot(face);
        let pos = at + d - face * along * (1.0 - flat);
        let n = Vec3::from(v.normal);
        let nn = (n - face * n.dot(face) * (1.0 - 1.0 / flat.max(0.05))).normalize_or(n);
        m.vertices.push(Vertex { pos: pos.to_array(), normal: nn.to_array(), uv: v.uv });
    }
    m.indices.extend(tmp.indices.iter().map(|i| i + base));
}

/// A coat or cloak hanging from a peg, its foot at `at`, `len` long, against a wall (`face` out from it): narrow at
/// the shoulders, falling wider, a hood folded at the top.
fn hanging_coat(m: &mut MeshData, at: Vec3, face: Vec3, len: f32) {
    let l = len;
    lathe_flat(m, at, &[(0.24, 0.0), (0.23, 0.2 * l), (0.19, 0.55 * l), (0.16, 0.8 * l), (0.13, 0.9 * l), (0.06, 0.97 * l), (0.0, l)], face, 0.38);
    lathe_flat(m, at + Vec3::Z * 0.82 * l - face * 0.02, &[(0.0, 0.0), (0.09, 0.0), (0.11, 0.08), (0.08, 0.16), (0.0, 0.19)], face, 0.6);
}

/// A leafy pot plant: leaves arching out and up from `at`.
fn leafy(m: &mut MeshData, at: Vec3, size: f32, seed: u64) {
    for k in 0..9 {
        let a = k as f32 / 9.0 * std::f32::consts::TAU + hash(seed, k) * 0.6;
        let dir = Vec3::new(a.cos(), a.sin(), 0.0);
        let rise = 0.6 + hash(seed, k + 20) * 0.7;
        let tip = at + dir * size * 0.5 + Vec3::Z * size * rise;
        let mid = at + dir * size * 0.2 + Vec3::Z * size * rise * 0.7;
        let side = dir.cross(Vec3::Z) * size * 0.09;
        let base = m.vertices.len() as u32;
        let n = (dir * 0.3 + Vec3::Z).normalize();
        for p in [at, mid + side, tip, mid - side] {
            m.vertices.push(Vertex { pos: p.to_array(), normal: n.to_array(), uv: [0.5, 0.5] });
        }
        m.indices.extend([base, base + 1, base + 2, base, base + 2, base + 3, base, base + 2, base + 1, base, base + 3, base + 2]);
    }
}

/// A board of pegs on a wall at `at` (the board's middle), `face` out from the wall, `count` pegs `gap` apart, a
/// cloak or coat on each but the middle one.
#[allow(clippy::too_many_arguments)]
fn peg_rail(p: &mut InteriorParts, cloth: &mut [MeshData], at: Vec3, along: Vec3, face: Vec3, count: usize, gap: f32) {
    let span = gap * (count as f32 - 1.0) * 0.5 + 0.2;
    add_box(&mut p.timber, at + face * 0.02, along * span, face * 0.02, Vec3::Z * 0.06);
    for q in 0..count {
        let pa = at + along * (q as f32 * gap - gap * (count as f32 - 1.0) * 0.5);
        lathe(&mut p.furniture, pa + face * 0.04, &[(0.025, 0.0), (0.02, 0.03), (0.03, 0.05), (0.0, 0.06)], 1.0);
        add_box(&mut p.furniture, pa + face * 0.08, face * 0.05, along * 0.018, Vec3::Z * 0.018);
        if count < 3 || q != count / 2 {
            hanging_coat(&mut cloth[(q + 1) % 4], pa + face * 0.12 - Vec3::Z * 0.98, face, 0.95);
        }
    }
}

/// A spinning wheel: a big wheel on a slanted bench with three legs, a treadle and a spindle.
fn spinning_wheel(m: &mut MeshData, at: Vec3, face: Vec3) {
    let side = face.cross(Vec3::Z);
    add_box(m, at + Vec3::Z * 0.42, face * 0.45, side * 0.08, Vec3::Z * 0.04);
    for (o, s2) in [(0.38f32, 0.0f32), (-0.38, 0.12), (-0.38, -0.12)] {
        let top = at + face * o + side * s2 + Vec3::Z * 0.42;
        let foot = at + face * (o * 1.15) + side * (s2 * 1.6);
        add_box(m, (top + foot) * 0.5, (top - foot) * 0.5, side * 0.025, face * 0.025);
    }
    let hub = at + face * 0.15 + Vec3::Z * 0.82;
    let segs = 24;
    for k in 0..segs {
        let a0 = k as f32 / segs as f32 * std::f32::consts::TAU;
        let a1 = (k + 1) as f32 / segs as f32 * std::f32::consts::TAU;
        let (p0, p1) = (hub + (face * a0.cos() + Vec3::Z * a0.sin()) * 0.33, hub + (face * a1.cos() + Vec3::Z * a1.sin()) * 0.33);
        add_box(m, (p0 + p1) * 0.5, (p1 - p0) * 0.5, side * 0.02, (p1 - p0).cross(side).normalize() * 0.02);
        if k % 3 == 0 {
            let q = hub + (face * a0.cos() + Vec3::Z * a0.sin()) * 0.16;
            add_box(m, q, q - hub, side * 0.008, (q - hub).cross(side).normalize() * 0.008);
        }
    }
    for e in [-1.0f32, 1.0] {
        add_box(m, hub - Vec3::Z * 0.2 + side * e * 0.05, side * 0.015, face * 0.015, Vec3::Z * 0.22);
    }
    add_box(m, at - face * 0.4 + Vec3::Z * 0.62, face * 0.02, side * 0.02, Vec3::Z * 0.2);
    add_box(m, at - face * 0.3 + Vec3::Z * 0.82, face * 0.12, side * 0.015, Vec3::Z * 0.015);
    add_box(m, at + Vec3::Z * 0.05, face * 0.2, side * 0.1, Vec3::Z * 0.015);
}

/// A plate: a thin disc of `rad` at `at` facing `n`, both faces drawn, with a rim.
fn disc(m: &mut MeshData, at: Vec3, n: Vec3, u: Vec3, rad: f32) {
    let v = n.cross(u).normalize();
    let u = v.cross(n).normalize();
    let segs = 14u32;
    for side in [1.0f32, -1.0] {
        let base = m.vertices.len() as u32;
        let nn = n * side;
        m.vertices.push(Vertex { pos: (at + nn * 0.004).to_array(), normal: nn.to_array(), uv: [0.5, 0.5] });
        for k in 0..segs {
            let a = k as f32 / segs as f32 * std::f32::consts::TAU;
            let dir = u * a.cos() + v * a.sin();
            m.vertices.push(Vertex { pos: (at + dir * rad + nn * 0.012).to_array(), normal: (nn + dir * 0.3).normalize().to_array(), uv: [0.5, 0.5] });
        }
        for k in 0..segs {
            let (i1, i2) = (base + 1 + k, base + 1 + (k + 1) % segs);
            if side > 0.0 {
                m.indices.extend([base, i1, i2]);
            } else {
                m.indices.extend([base, i2, i1]);
            }
        }
    }
}

/// A bundle of herbs hung head down from `at`: a tied bunch of stems, leaves drooping out and down all round.
fn herb_bundle(m: &mut MeshData, at: Vec3, len: f32, seed: u64) {
    for k in 0..11 {
        let a = k as f32 / 11.0 * std::f32::consts::TAU + hash(seed, k) * 0.5;
        let dir = Vec3::new(a.cos(), a.sin(), 0.0);
        let l = len * (0.7 + hash(seed, k + 30) * 0.4);
        let top = at - Vec3::Z * 0.02;
        let tip = at + dir * l * 0.32 - Vec3::Z * l;
        let mid = at + dir * l * 0.18 - Vec3::Z * l * 0.55;
        let side = dir.cross(Vec3::Z) * l * 0.09;
        let base = m.vertices.len() as u32;
        let nrm = (dir + Vec3::Z * 0.2).normalize();
        for p in [top, mid + side, tip, mid - side] {
            m.vertices.push(Vertex { pos: p.to_array(), normal: nrm.to_array(), uv: [0.5, 0.5] });
        }
        m.indices.extend([base, base + 1, base + 2, base, base + 2, base + 3, base, base + 2, base + 1, base, base + 3, base + 2]);
    }
}

/// A frying pan or a pot lid hanging flat against a wall by its handle: a shallow dish facing `face`.
fn pan(m: &mut MeshData, at: Vec3, face: Vec3, size: f32) {
    let up = Vec3::Z;
    let side = face.cross(up);
    let segs = 14;
    let base = m.vertices.len() as u32;
    m.vertices.push(Vertex { pos: at.to_array(), normal: face.to_array(), uv: [0.5, 0.5] });
    for k in 0..segs {
        let a = k as f32 / segs as f32 * std::f32::consts::TAU;
        let p = at + (side * a.cos() + up * a.sin()) * size + face * 0.04;
        m.vertices.push(Vertex { pos: p.to_array(), normal: (face + (side * a.cos() + up * a.sin()) * 0.6).normalize().to_array(), uv: [0.5, 0.5] });
    }
    for k in 0..segs {
        m.indices.extend([base, base + 1 + k, base + 1 + (k + 1) % segs, base, base + 1 + (k + 1) % segs, base + 1 + k]);
    }
    add_box(m, at + up * (size + 0.12) + face * 0.03, side * 0.018, face * 0.01, up * 0.13);
}

/// A high-backed wooden settle with cushions, `face` the way its seat looks.
fn settle(m: &mut MeshData, cloth: &mut [MeshData], at: Vec3, along: Vec3, face: Vec3, half: f32) {
    add_box(m, at + Vec3::Z * 0.44, along * half, face * 0.25, Vec3::Z * 0.04);
    add_box(m, at - face * 0.23 + Vec3::Z * 0.75, along * half, face * 0.03, Vec3::Z * 0.4);
    for e in [-1.0f32, 1.0] {
        add_box(m, at + along * e * half + Vec3::Z * 0.4, along * 0.04, face * 0.27, Vec3::Z * 0.4);
        add_box(m, at + along * e * half + face * 0.05 + Vec3::Z * 0.68, along * 0.05, face * 0.2, Vec3::Z * 0.03);
    }
    for e in [-1.0f32, 1.0] {
        rounded_box(&mut cloth[2], at + along * e * half * 0.485 + Vec3::Z * 0.53, along * half * 0.46, face * 0.22, Vec3::Z * 0.055, 0.05);
        rounded_box(&mut cloth[1], at + along * e * half * 0.52 - face * 0.15 + Vec3::Z * 0.75, along * 0.2, face * 0.06, Vec3::Z * 0.17, 0.05);
    }
}

/// An armchair with a cushion and a throw over its arm.
fn armchair(m: &mut MeshData, cloth: &mut [MeshData], at: Vec3, _along: Vec3, face: Vec3) {
    let side = face.cross(Vec3::Z);
    add_box(m, at + Vec3::Z * 0.2, side * 0.38, face * 0.36, Vec3::Z * 0.2);
    add_box(m, at - face * 0.32 + Vec3::Z * 0.65, side * 0.38, face * 0.06, Vec3::Z * 0.42);
    for e in [-1.0f32, 1.0] {
        add_box(m, at + side * e * 0.34 + Vec3::Z * 0.5, side * 0.05, face * 0.36, Vec3::Z * 0.1);
    }
    rounded_box(&mut cloth[0], at + face * 0.03 + Vec3::Z * 0.46, side * 0.3, face * 0.3, Vec3::Z * 0.07, 0.06);
    rounded_box(&mut cloth[0], at - face * 0.22 + Vec3::Z * 0.75, side * 0.29, face * 0.07, Vec3::Z * 0.25, 0.06);
    rounded_box(&mut cloth[3], at + side * 0.36 + Vec3::Z * 0.52, side * 0.08, face * 0.25, Vec3::Z * 0.12, 0.05);
}

/// A tall bookcase against a wall at `at` (its back), `face` out from the wall: books of many heights and colours,
/// a jug or two.
#[allow(clippy::too_many_arguments)]
fn bookcase(m: &mut MeshData, books: &mut [MeshData], pots: &mut MeshData, at: Vec3, face: Vec3, along: Vec3, seed: u64) {
    add_box(m, at + face * 0.02 + Vec3::Z * 1.0, along * 0.6, face * 0.02, Vec3::Z * 1.0);
    for e in [-1.0f32, 1.0] {
        add_box(m, at + face * 0.17 + along * e * 0.6 + Vec3::Z * 1.0, along * 0.03, face * 0.17, Vec3::Z * 1.0);
    }
    for lvl in 0..5 {
        let z = 0.05 + lvl as f32 * 0.46;
        add_box(m, at + face * 0.17 + Vec3::Z * z, along * 0.6, face * 0.17, Vec3::Z * 0.02);
        if lvl == 4 {
            break;
        }
        let mut u = -0.55;
        let mut k = 0;
        while u < 0.52 {
            let r = hash(seed, lvl * 50 + k);
            let w = 0.025 + r * 0.025;
            if r < 0.07 {
                lathe(pots, at + face * 0.17 + along * (u + 0.08) + Vec3::Z * (z + 0.02), &[(0.0, 0.0), (0.06, 0.0), (0.07, 0.1), (0.04, 0.2), (0.05, 0.24)], 1.0);
                u += 0.18;
            } else {
                let hgt = 0.14 + hash(seed, lvl * 50 + k + 7) * 0.1;
                let lean = if hash(seed, lvl * 50 + k + 9) < 0.08 { 0.25 } else { 0.0 };
                let up = (Vec3::Z + along * lean).normalize();
                add_box(binding(books, seed, lvl * 50 + k + 3), at + face * 0.16 + along * (u + w) + up * hgt + Vec3::Z * (z + 0.02), along * w, face * (0.1 + r * 0.04), up * hgt);
                u += w * 2.0 + 0.004;
            }
            k += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shell() -> Shell {
        let st = |floor: f32, grow: f32| Storey { floor, height: 4.6, half: [6.0 + grow, 6.0 + grow] };
        let win = |side, storey, at| Opening { side, storey, at, half_width: 0.58, bottom: 1.85, top: 3.2 };
        Shell {
            center: [0.0, 0.0],
            storeys: vec![st(0.7, 0.0), st(5.3, 0.45)],
            wall: 0.25,
            door: Opening { side: Side::YMinus, storey: 0, at: 0.0, half_width: 0.66, bottom: 0.0, top: 2.2 },
            windows: vec![win(Side::YMinus, 0, -3.9), win(Side::YMinus, 0, 3.9), win(Side::XPlus, 0, 0.0), win(Side::XMinus, 1, 0.0), win(Side::YMinus, 1, 0.0)],
        }
    }

    #[test]
    fn a_two_storey_house_has_its_five_rooms_with_lamps_and_a_stair() {
        let p = build(&shell(), &Style { plaster_out: [0.9; 3], plaster_in: [0.9; 3], cloth: [[0.5; 3]; 4], seed: 3, mirror: true, door_swing: 0.0 });
        let names: Vec<&str> = p.rooms.iter().map(|r| r.name).collect();
        assert_eq!(names, ["common room", "kitchen", "sitting room", "main bedroom", "second bedroom"]);
        assert!(p.lights.len() >= 8);
        assert!(!p.timber.indices.is_empty() && !p.furniture.indices.is_empty());
        // every room lies inside the house
        for r in &p.rooms {
            assert!(r.min.x >= -6.5 && r.max.x <= 6.5 && r.min.y >= -6.5 && r.max.y <= 6.5, "{} spills out", r.name);
        }
    }

    #[test]
    fn nothing_stands_in_a_doorway_a_window_or_a_ladder() {
        // the full house, and cottages of a few sizes with and without a loft, both ways round
        let mut shells = vec![shell()];
        for (hx, hy, two) in [(3.2f32, 4.0f32, false), (4.6, 5.2, false), (4.6, 5.2, true), (3.6, 3.9, true), (5.4, 4.2, true)] {
            let mut s = shell();
            s.storeys = vec![Storey { floor: 0.7, height: 3.0, half: [hx, hy] }];
            if two {
                s.storeys.push(Storey { floor: 3.7, height: 2.6, half: [hx + 0.3, hy + 0.3] });
            }
            s.windows.retain(|w| w.storey < s.storeys.len());
            for w in &mut s.windows {
                w.at = w.at.clamp(-hx + 1.0, hx - 1.0);
                w.bottom = 0.9;
                w.top = 2.1;
            }
            shells.push(s);
        }
        for s in &shells {
            for mirror in [false, true] {
                for seed in 0..6 {
                    let p = build(s, &Style { plaster_out: [0.9; 3], plaster_in: [0.9; 3], cloth: [[0.5; 3]; 4], seed, mirror, door_swing: 1.2 });
                    assert!(!p.keep_clear.is_empty());
                    let bad = p.blocked();
                    assert!(bad.is_empty(), "{:?}: {bad:?}", s.storeys);
                }
            }
        }
    }

    #[test]
    fn a_window_leaves_a_real_hole_in_its_wall() {
        let (mut out, mut inn) = (MeshData::default(), MeshData::default());
        holed_wall(&mut out, &mut inn, Vec3::ZERO, Vec3::X, -Vec3::Y, 3.0, 3.0, 0.25, &[(0.0, 0.5, 1.0, 2.0)]);
        // nothing of the wall stands in the hole's middle
        let hit = out.vertices.chunks(4).any(|q| {
            let c = q.iter().fold(Vec3::ZERO, |s, v| s + Vec3::from(v.pos)) / 4.0;
            c.x.abs() < 0.3 && (c.z - 1.5).abs() < 0.3 && c.y.abs() < 0.2
        });
        assert!(!hit);
    }

    #[test]
    fn a_partition_moves_off_a_window() {
        assert!((clear_of(0.0, &[(0.0, 0.58)], 0.07, -5.0, 5.0)).abs() > 0.7);
        assert_eq!(clear_of(2.0, &[(0.0, 0.58)], 0.07, -5.0, 5.0), 2.0);
    }
}
