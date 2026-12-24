//! Terrain that a height grid can't hold (Unreal 5.8's mesh terrain idea, our own build): tunnels, cuttings, caves
//! and overhangs. Where a terrain has cuts, the ground inside their box is a field of voxels (how far each point is
//! above the ground, then dug and filled by the cuts in order), meshed with the character maker's surface nets
//! (`hearth_charmaker::nets`), drawn as ground and rock and solid for physics. The height grid drops below the box
//! there, so trains run into the tunnel and nothing stands on the old hillside. Iron Horizon's rail tunnels are the
//! first use (`CutEdit::Tunnel`: a round bore with a flat floor, from portal to portal).

use glam::{Vec2, Vec3};
use hearth_physics::{Body, Shape, ShapeKind};
use hearth_render::{Material, MeshData, Renderer, Vertex};
use hearth_world::{Entity, Transform, World};
use serde::{Deserialize, Serialize};

use crate::models::FromModel;
use crate::terrain::{HeightPicture, Terrain, TerrainGround};
use crate::Model;

/// One cut, relative to the terrain's middle (metres).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum CutEdit {
    /// Takes ground away in a ball (a cave, a cutting's side).
    Dig { at: [f32; 3], radius: f32 },
    /// Adds ground in a ball (an overhang, an arch of rock).
    Fill { at: [f32; 3], radius: f32 },
    /// A tunnel from portal to portal: a round bore `radius` across with a flat floor `floor` metres below its
    /// middle line (a rail tunnel: the track runs on the floor).
    Tunnel { from: [f32; 3], to: [f32; 3], radius: f32, floor: f32 },
    /// Takes ground away in a box (a carved hall or chamber with flat walls, floor and ceiling; a chasm when deep and
    /// narrow).
    DigBox { min: [f32; 3], max: [f32; 3] },
    /// Adds ground in a box (a bridge over a chasm, a level floor laid in a cavern, a pillar).
    FillBox { min: [f32; 3], max: [f32; 3] },
    /// A natural cavern: a ball dug out with rough, lumpy walls (`rough` 0 smooth .. 0.4 very broken; the lumps a
    /// fifth of the radius across), the same every time for the same place.
    Cave { at: [f32; 3], radius: f32, rough: f32 },
    /// A natural rift: a box dug out with broken, uneven walls (a chasm, a crack, a sunken pool); `rough` in metres.
    Rift { min: [f32; 3], max: [f32; 3], rough: f32 },
    /// A boulder or rock pile: a lumpy ball of rock added (`rough` as for `Cave`).
    Boulder { at: [f32; 3], radius: f32, rough: f32 },
}

/// Smooth 3D noise in -1..1 (fixed, no seed that changes).
pub fn noise3(p: Vec3) -> f32 {
    let h = |x: i32, y: i32, z: i32| {
        let mut k = (x as u32).wrapping_mul(0x8DA6B343) ^ (y as u32).wrapping_mul(0xD8163841) ^ (z as u32).wrapping_mul(0xCB1AB31F);
        k ^= k >> 13;
        k = k.wrapping_mul(0x5BD1E995);
        k ^= k >> 15;
        (k & 0xFFFF) as f32 / 32767.5 - 1.0
    };
    let i = p.floor();
    let f = p - i;
    let u = f * f * (Vec3::splat(3.0) - 2.0 * f);
    let (x, y, z) = (i.x as i32, i.y as i32, i.z as i32);
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let x00 = lerp(h(x, y, z), h(x + 1, y, z), u.x);
    let x10 = lerp(h(x, y + 1, z), h(x + 1, y + 1, z), u.x);
    let x01 = lerp(h(x, y, z + 1), h(x + 1, y, z + 1), u.x);
    let x11 = lerp(h(x, y + 1, z + 1), h(x + 1, y + 1, z + 1), u.x);
    lerp(lerp(x00, x10, u.y), lerp(x01, x11, u.y), u.z)
}

/// Three octaves of `noise3`, about -1..1.
fn rough_noise(p: Vec3) -> f32 {
    noise3(p) * 0.6 + noise3(p * 2.03 + Vec3::splat(17.0)) * 0.3 + noise3(p * 4.1 + Vec3::splat(41.0)) * 0.15
}

/// How far a point is outside a box (negative inside).
fn box_distance(p: Vec3, min: Vec3, max: Vec3) -> f32 {
    let c = (min + max) * 0.5;
    let h = (max - min) * 0.5;
    let q = (p - c).abs() - h;
    q.max(Vec3::ZERO).length() + q.max_element().min(0.0)
}

impl CutEdit {
    /// The box it reaches (low, high).
    fn reach(&self) -> (Vec3, Vec3) {
        match self {
            CutEdit::Dig { at, radius } | CutEdit::Fill { at, radius } => (Vec3::from(*at) - Vec3::splat(*radius), Vec3::from(*at) + Vec3::splat(*radius)),
            CutEdit::Tunnel { from, to, radius, .. } => {
                let (a, b) = (Vec3::from(*from), Vec3::from(*to));
                (a.min(b) - Vec3::splat(*radius), a.max(b) + Vec3::splat(*radius))
            }
            CutEdit::DigBox { min, max } | CutEdit::FillBox { min, max } => (Vec3::from(*min), Vec3::from(*max)),
            CutEdit::Rift { min, max, rough } => (Vec3::from(*min) - Vec3::splat(*rough), Vec3::from(*max) + Vec3::splat(*rough)),
            CutEdit::Cave { at, radius, rough } | CutEdit::Boulder { at, radius, rough } => {
                let r = radius * (1.0 + rough);
                (Vec3::from(*at) - Vec3::splat(r), Vec3::from(*at) + Vec3::splat(r))
            }
        }
    }

    /// Applies it to a field value at `p` (above the ground positive, solid negative).
    fn apply(&self, f: f32, p: Vec3) -> f32 {
        match self {
            CutEdit::Dig { at, radius } => f.max(radius - p.distance(Vec3::from(*at))),
            CutEdit::Fill { at, radius } => f.min(p.distance(Vec3::from(*at)) - radius),
            CutEdit::Tunnel { from, to, radius, floor } => {
                let (a, b) = (Vec3::from(*from), Vec3::from(*to));
                let ab = b - a;
                let t = if ab.length_squared() > 0.0 { ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0) } else { 0.0 };
                let on = a + ab * t;
                // inside the bore and above its floor: air
                let bore = radius - p.distance(on);
                let above_floor = p.z - (on.z - floor);
                f.max(bore.min(above_floor))
            }
            CutEdit::DigBox { min, max } => f.max(-box_distance(p, Vec3::from(*min), Vec3::from(*max))),
            CutEdit::FillBox { min, max } => f.min(box_distance(p, Vec3::from(*min), Vec3::from(*max))),
            CutEdit::Boulder { at, radius, rough } => {
                let c = Vec3::from(*at);
                let d = p.distance(c);
                if d > radius * (1.0 + rough) + 1.0 {
                    return f;
                }
                f.min(d - radius * (1.0 + rough * rough_noise((p - c) / (radius * 0.45).max(0.3) + c * 0.07)))
            }
            CutEdit::Rift { min, max, rough } => {
                let d = box_distance(p, Vec3::from(*min), Vec3::from(*max));
                if d > rough + 1.0 {
                    return f;
                }
                f.max(-(d - rough * rough_noise(p / 2.5)))
            }
            CutEdit::Cave { at, radius, rough } => {
                let c = Vec3::from(*at);
                let d = p.distance(c);
                if d > radius * (1.0 + rough) + 1.0 {
                    return f;
                }
                let n = rough_noise((p - c) / (radius * 0.2).max(0.5) + c * 0.013);
                f.max(radius * (1.0 + rough * n) - d)
            }
        }
    }
}

impl Terrain {
    /// The height grid's floor under the cut part at a place (None outside it): the grid drops there so only the
    /// voxels' mesh is the ground.
    pub(crate) fn cut_floor_at(&self, x: f32, y: f32) -> Option<f32> {
        let b = self.cut_box?;
        let inset = self.size / self.cells().max(1) as f32 * 1.5 + self.cut_cell.max(0.1);
        (x > b[0] + inset && x < b[3] - inset && y > b[1] + inset && y < b[4] - inset).then_some(b[2] - 1.0)
    }

    /// The rectangle (x low, y low, x high, y high, relative to the terrain's middle) of the height grid's squares
    /// that drop under the cut part: they aren't drawn, and the cut part's mesh is drawn over exactly this. None
    /// without cuts, or when no point of the grid drops.
    pub fn cut_hole(&self) -> Option<[f32; 4]> {
        let b = self.cut_box?;
        let n = self.cells();
        let step = self.size / n as f32;
        let half = self.size * 0.5;
        let (mx, my) = ((b[0] + b[3]) * 0.5, (b[1] + b[4]) * 0.5);
        let span = |along_x: bool| -> Option<(f32, f32)> {
            let dropped: Vec<usize> = (0..=n)
                .filter(|&i| {
                    let v = -half + i as f32 * step;
                    let floor = if along_x { self.cut_floor_at(v, my) } else { self.cut_floor_at(mx, v) };
                    floor.is_some()
                })
                .collect();
            let (first, last) = (*dropped.first()?, *dropped.last()?);
            // the squares touching a dropped point: one step out on each side
            Some((-half + first.saturating_sub(1) as f32 * step, -half + (last + 1).min(n) as f32 * step))
        };
        let (x0, x1) = span(true)?;
        let (y0, y1) = span(false)?;
        Some([x0, y0, x1, y1])
    }

    /// Cuts the ground (a tunnel, a cave, an overhang): added after the others, and the box the voxels fill made to
    /// hold them all with room round them, from the ground as it is there.
    pub fn cut(&mut self, edit: CutEdit, picture: Option<&HeightPicture>) {
        self.cuts.push(edit);
        self.cut_box = self.make_cut_box(picture);
    }

    /// Takes every cut away (the plain height grid again).
    pub fn clear_cuts(&mut self) {
        self.cuts.clear();
        self.cut_box = None;
    }

    fn make_cut_box(&self, picture: Option<&HeightPicture>) -> Option<[f32; 6]> {
        let (mut lo, mut hi) = self.cuts.iter().map(|c| c.reach()).reduce(|(a, b), (c, d)| (a.min(c), b.max(d)))?;
        // Room round the cuts: a few voxels and two of the height grid's steps (where it drops under the box).
        let step = self.size / self.cells().max(1) as f32;
        let cell = self.cut_cell.max(0.1);
        let room = step * 2.0 + cell * 3.0;
        let half = self.size * 0.5;
        lo = Vec3::new((lo.x - room).max(-half), (lo.y - room).max(-half), lo.z);
        hi = Vec3::new((hi.x + room).min(half), (hi.y + room).min(half), hi.z);
        // The ground's own highs and lows inside.
        let n = 24;
        for i in 0..=n {
            for j in 0..=n {
                let x = lo.x + (hi.x - lo.x) * i as f32 / n as f32;
                let y = lo.y + (hi.y - lo.y) * j as f32 / n as f32;
                let g = self.ground_raw(picture, x, y);
                lo.z = lo.z.min(g);
                hi.z = hi.z.max(g);
            }
        }
        Some([lo.x, lo.y, lo.z - cell * 3.0, hi.x, hi.y, hi.z + cell * 3.0])
    }

    /// The voxels' value at a place: how far above the ground (negative inside it), cut by each cut in order.
    pub fn cut_field_at(&self, picture: Option<&HeightPicture>, p: Vec3) -> f32 {
        let f = p.z - self.ground_raw(picture, p.x, p.y);
        self.cuts.iter().fold(f, |f, c| c.apply(f, p))
    }

    /// The cut part's surface as a mesh (relative to the terrain's middle), and how many voxels it took. Empty
    /// without cuts.
    pub fn cut_mesh(&self, picture: Option<&HeightPicture>) -> (Vec<Vec3>, Vec<u32>) {
        let Some(b) = self.cut_box else { return (Vec::new(), Vec::new()) };
        let cell = self.cut_cell.max(0.1);
        let (lo, hi) = (Vec3::new(b[0], b[1], b[2]), Vec3::new(b[3], b[4], b[5]));
        let n = ((hi - lo) / cell).ceil().as_uvec3() + glam::UVec3::ONE;
        let (nx, ny, nz) = (n.x as usize, n.y as usize, n.z as usize);
        // A safety limit: about 16 million voxels (a coarser cell is needed past it).
        if nx * ny * nz > 16_000_000 {
            return (Vec::new(), Vec::new());
        }
        let ground: Vec<f32> = (0..ny).flat_map(|y| (0..nx).map(move |x| (x, y))).map(|(x, y)| self.ground_raw(picture, lo.x + x as f32 * cell, lo.y + y as f32 * cell)).collect();
        let mut field = vec![0.0f32; nx * ny * nz];
        for z in 0..nz {
            for y in 0..ny {
                for x in 0..nx {
                    let p = lo + Vec3::new(x as f32, y as f32, z as f32) * cell;
                    let f = p.z - ground[y * nx + x];
                    field[(z * ny + y) * nx + x] = self.cuts.iter().fold(f, |f, c| c.apply(f, p));
                }
            }
        }
        let dist = |p: Vec3| self.cut_field_at(picture, p);
        hearth_charmaker::nets(&field, [nx, ny, nz], lo, cell, &dist, 1)
    }

    /// Too many voxels for one cut box (the cell needs to be coarser).
    pub fn cut_too_big(&self) -> bool {
        let Some(b) = self.cut_box else { return false };
        let cell = self.cut_cell.max(0.1);
        let n = |a: f32, b: f32| ((b - a) / cell).ceil() as usize + 1;
        n(b[0], b[3]) * n(b[1], b[4]) * n(b[2], b[5]) > 16_000_000
    }
}

/// The triangles of the cut part's mesh that are drawn: those reaching into the hole the height grid leaves for it
/// (`Terrain::cut_hole`), so the two never lie over each other (they fought where they did: a faint dashed seam).
/// All of them when the grid has no hole. The solid (physics) mesh keeps every triangle.
pub fn drawn_triangles(t: &Terrain, positions: &[Vec3], indices: &[u32]) -> Vec<u32> {
    let Some(h) = t.cut_hole() else { return indices.to_vec() };
    let pad = t.cut_cell.max(0.1) * 0.25;
    let inside = |p: Vec3| p.x > h[0] - pad && p.x < h[2] + pad && p.y > h[1] - pad && p.y < h[3] + pad;
    indices.as_chunks::<3>().0.iter().filter(|tri| tri.iter().any(|&i| inside(positions[i as usize]))).flatten().copied().collect()
}

/// The cut part's mesh in two: ground (facing up, gentler than the rock slope) and rock (steep walls, tunnels' and
/// caves' insides), with normals from the field. The ground's uv is the terrain's ground picture's (`ground_uv`), so
/// it can wear the same picture as the height grid round it.
pub fn split_by_slope(t: &Terrain, picture: Option<&HeightPicture>, positions: &[Vec3], indices: &[u32]) -> (MeshData, MeshData) {
    let up_limit = t.rock_slope.to_radians().cos();
    let normal = |p: Vec3| {
        let e = t.cut_cell.max(0.1) * 0.5;
        let g = Vec3::new(
            t.cut_field_at(picture, p + Vec3::X * e) - t.cut_field_at(picture, p - Vec3::X * e),
            t.cut_field_at(picture, p + Vec3::Y * e) - t.cut_field_at(picture, p - Vec3::Y * e),
            t.cut_field_at(picture, p + Vec3::Z * e) - t.cut_field_at(picture, p - Vec3::Z * e),
        );
        g.normalize_or(Vec3::Z)
    };
    let normals: Vec<Vec3> = positions.iter().map(|&p| normal(p)).collect();
    let mut ground = MeshData::default();
    let mut rock = MeshData::default();
    for tri in indices.as_chunks::<3>().0 {
        let (a, b, c) = (positions[tri[0] as usize], positions[tri[1] as usize], positions[tri[2] as usize]);
        let facing = (b - a).cross(c - a).normalize_or_zero();
        let is_ground = facing.z >= up_limit;
        let into = if is_ground { &mut ground } else { &mut rock };
        for &i in tri {
            let p = positions[i as usize];
            let uv = if is_ground { t.ground_uv(p.x, p.y) } else { [p.x / t.picture_size.max(0.1), p.y / t.picture_size.max(0.1)] };
            into.vertices.push(Vertex { pos: p.to_array(), normal: normals[i as usize].to_array(), uv });
            into.indices.push(into.vertices.len() as u32 - 1);
        }
    }
    (ground, rock)
}

/// Makes a terrain's cut part: drawn (ground and rock, children of the terrain) and solid (a mesh body where the
/// terrain is). Called by `terrain::build` whenever the terrain changes; `ground` is the material the height grid
/// wears (its ground picture), for the cut part's ground too (None: plain colours).
pub(crate) fn build(world: &mut World, renderer: &mut Renderer, e: Entity, t: &Terrain, picture: Option<&HeightPicture>, at: Transform, ground: Option<Material>) -> Vec<String> {
    let mut notes = Vec::new();
    if t.cuts.is_empty() || t.cut_box.is_none() {
        return notes;
    }
    if t.cut_too_big() {
        notes.push("the terrain's cuts cover too much for their voxel size: make the voxels bigger (cut_cell) or the cuts smaller".into());
        return notes;
    }
    let (positions, indices) = t.cut_mesh(picture);
    if indices.is_empty() {
        return notes;
    }
    let drawn = drawn_triangles(t, &positions, &indices);
    let (ground_mesh, rock) = split_by_slope(t, picture, &positions, &drawn);
    let plain = |color: [f32; 4]| Material { color, roughness: 0.95, ..Material::default() };
    for (name, mesh, material) in [("Terrain cut ground", ground_mesh, ground.unwrap_or_else(|| plain(t.color))), ("Terrain cut rock", rock, plain(t.slope_color))] {
        if mesh.indices.is_empty() {
            continue;
        }
        match renderer.add_mesh(&mesh) {
            Ok(id) => {
                let c = world.spawn_named(name, Transform::default());
                world.insert(c, FromModel);
                world.insert(c, Model { mesh: id, material });
                let _ = world.set_parent(c, Some(e));
            }
            Err(err) => notes.push(format!("the terrain's cut part: {err}")),
        }
    }
    let solid = world.spawn_named("Terrain cut solid", at);
    world.insert(solid, FromModel);
    world.insert(solid, TerrainGround(e));
    world.insert(solid, Body::Fixed);
    world.insert(solid, Shape::new(ShapeKind::Mesh { vertices: positions, triangles: indices.as_chunks::<3>().0.to_vec() }));
    notes
}

/// A rail tunnel through a terrain along a line (relative to the terrain's middle), sized for a train: a bore 9 m
/// across with its flat floor at `rail_height` (the rails' height), from portal to portal (start and end it outside
/// the hill so its portals are open).
pub fn rail_tunnel(t: &mut Terrain, picture: Option<&HeightPicture>, from: Vec2, to: Vec2, rail_height: f32) {
    let floor = 1.5;
    let radius = 4.5;
    let mid = |p: Vec2| Vec3::new(p.x, p.y, rail_height + floor);
    t.cut(CutEdit::Tunnel { from: mid(from).to_array(), to: mid(to).to_array(), radius, floor }, picture);
}

/// Cuts in any ground given as a height function, not only a `Terrain`'s grid: a planet's streamed ground
/// (Neverdeep), where blasts leave craters and people dig pits, cellars and tunnels. The ground's own mesh leaves a
/// hole of whole squares (`align` across, on its grid) under the cuts, and this fills it with the dug surface; the
/// voxels take their height from the same function, so the two meet exactly at the hole's edge.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GroundCuts {
    pub cuts: Vec<CutEdit>,
    /// The voxels' size (metres).
    pub cell: f32,
}

/// The dug surface: its points and triangles, the hole the ground's mesh leaves for it (x low, y low, x high,
/// y high) and every triangle again for physics.
pub struct CutSurface {
    pub positions: Vec<Vec3>,
    pub indices: Vec<u32>,
    pub hole: [f32; 4],
    /// Every triangle, the ones under the ground's own mesh too: what physics stands on.
    pub solid: Vec<u32>,
}

impl CutSurface {
    /// Solid for physics (with the ground's own shape outside the hole: walk down into a crater, stand in a pit).
    pub fn shape(&self) -> ShapeKind {
        ShapeKind::Mesh { vertices: self.positions.clone(), triangles: self.solid.as_chunks::<3>().0.to_vec() }
    }
}

impl GroundCuts {
    pub fn new(cell: f32) -> GroundCuts {
        GroundCuts { cuts: Vec::new(), cell }
    }

    /// Adds a cut (after the others: a fill after a dig puts ground back).
    pub fn cut(&mut self, edit: CutEdit) {
        self.cuts.push(edit);
    }

    /// The hole in the ground's grid (squares `align` across, from the origin) that holds every cut.
    pub fn hole(&self, align: f32) -> Option<[f32; 4]> {
        let (lo, hi) = self.cuts.iter().map(|c| c.reach()).reduce(|(a, b), (c, d)| (a.min(c), b.max(d)))?;
        let a = align.max(self.cell);
        Some([((lo.x - self.cell * 2.0) / a).floor() * a, ((lo.y - self.cell * 2.0) / a).floor() * a, ((hi.x + self.cell * 2.0) / a).ceil() * a, ((hi.y + self.cell * 2.0) / a).ceil() * a])
    }

    /// Above the ground positive, inside it negative, after the cuts.
    pub fn field_at(&self, ground: &dyn Fn(f32, f32) -> f32, p: Vec3) -> f32 {
        let f = p.z - ground(p.x, p.y);
        self.cuts.iter().fold(f, |f, c| c.apply(f, p))
    }

    /// Where the cuts open the rock just under the ground (`depth` below it), on a grid `step` apart: places where a
    /// deep cave would break through to the sky. Each is (x, y).
    pub fn breaks_through(&self, ground: &dyn Fn(f32, f32) -> f32, depth: f32, step: f32) -> Vec<[f32; 2]> {
        let Some(h) = self.hole(step) else { return Vec::new() };
        let mut out = Vec::new();
        let mut y = h[1];
        while y <= h[3] {
            let mut x = h[0];
            while x <= h[2] {
                let z = ground(x, y) - depth;
                let p = Vec3::new(x, y, z);
                let f = self.cuts.iter().fold(-depth, |f, c| {
                    let (lo, hi) = c.reach();
                    if p.x < lo.x || p.y < lo.y || p.z < lo.z || p.x > hi.x || p.y > hi.y || p.z > hi.z { f } else { c.apply(f, p) }
                });
                if f > 0.0 {
                    out.push([x, y]);
                }
                x += step;
            }
            y += step;
        }
        out
    }

    /// Thin columns of rock left standing in the open (where dug balls didn't quite meet): points on a grid `step` apart
    /// at height `z` that are rock while all four neighbours `step` away are open. Each is (x, y).
    pub fn needles(&self, ground: &dyn Fn(f32, f32) -> f32, z: f32, step: f32) -> Vec<[f32; 2]> {
        let Some(h) = self.hole(step) else { return Vec::new() };
        let near: Vec<&CutEdit> = self.cuts.iter().filter(|c| { let (lo, hi) = c.reach(); lo.z <= z && hi.z >= z }).collect();
        let at = |x: f32, y: f32| {
            let p = Vec3::new(x, y, z);
            near.iter().fold(p.z - ground(x, y), |f, c| {
                let (lo, hi) = c.reach();
                if p.x < lo.x || p.y < lo.y || p.x > hi.x || p.y > hi.y { f } else { c.apply(f, p) }
            })
        };
        let (nx, ny) = (((h[2] - h[0]) / step) as usize + 1, ((h[3] - h[1]) / step) as usize + 1);
        let grid: Vec<f32> = (0..ny).flat_map(|j| (0..nx).map(move |i| (i, j))).map(|(i, j)| at(h[0] + i as f32 * step, h[1] + j as f32 * step)).collect();
        let mut out = Vec::new();
        for j in 1..ny.saturating_sub(1) {
            for i in 1..nx.saturating_sub(1) {
                let g = |di: isize, dj: isize| grid[(j as isize + dj) as usize * nx + (i as isize + di) as usize];
                if g(0, 0) < 0.0 && g(1, 0) > 0.0 && g(-1, 0) > 0.0 && g(0, 1) > 0.0 && g(0, -1) > 0.0 {
                    out.push([h[0] + i as f32 * step, h[1] + j as f32 * step]);
                }
            }
        }
        out
    }

    /// Only the cuts that reach into a box, in their order: enough for anything asked inside it, and much quicker.
    pub fn near(&self, lo: Vec3, hi: Vec3) -> GroundCuts {
        let mut g = GroundCuts::new(self.cell);
        g.cuts = self.cuts.iter().filter(|c| { let (l, h) = c.reach(); l.cmple(hi).all() && h.cmpge(lo).all() }).cloned().collect();
        g
    }

    /// The dug surface over the hole (None without cuts, or past about 16 million voxels).
    pub fn surface(&self, ground: &dyn Fn(f32, f32) -> f32, align: f32) -> Option<CutSurface> {
        self.surface_and_field(ground, align).map(|(s, _)| s)
    }

    /// The dug surface, and the voxels it was made from: how far each is from the surface (air positive), to look up
    /// how open a place is (light from all round, baked into the rock's corners and cracks).
    pub fn surface_and_field(&self, ground: &dyn Fn(f32, f32) -> f32, align: f32) -> Option<(CutSurface, CutField)> {
        self.surface_within(ground, align, None)
    }

    /// The same, only inside a box (x, y, z low; x, y, z high): a piece of a floor too big to build whole, for a
    /// picture of one part of it.
    pub fn surface_within(&self, ground: &dyn Fn(f32, f32) -> f32, align: f32, within: Option<[f32; 6]>) -> Option<(CutSurface, CutField)> {
        let mut hole = self.hole(align)?;
        if let Some(b) = within {
            hole = [hole[0].max(b[0]), hole[1].max(b[1]), hole[2].min(b[3]), hole[3].min(b[4])];
        }
        if hole[2] <= hole[0] || hole[3] <= hole[1] {
            return None;
        }
        let cell = self.cell.max(0.05);
        // a voxel past the hole on every side, so the surface reaches all the way to its edge
        // (on the same grid wherever it starts, across and up: two pieces made on their own meet without a gap)
        let snap = |v: f32| (v / cell + 0.001).floor() * cell;
        let (x0, y0, x1, y1) = (snap(hole[0] - cell), snap(hole[1] - cell), hole[2] + cell, hole[3] + cell);
        let (nx, ny) = (((x1 - x0) / cell).ceil() as usize + 1, ((y1 - y0) / cell).ceil() as usize + 1);
        let ground_grid: Vec<f32> = (0..ny).flat_map(|y| (0..nx).map(move |x| (x, y))).map(|(x, y)| ground(x0 + x as f32 * cell, y0 + y as f32 * cell)).collect();
        let (glo, ghi) = ground_grid.iter().fold((f32::MAX, f32::MIN), |(a, b), &g| (a.min(g), b.max(g)));
        let (mut zlo, mut zhi) = (f32::MAX, f32::MIN);
        for c in &self.cuts {
            let (l, h) = c.reach();
            zlo = zlo.min(l.z);
            zhi = zhi.max(h.z);
        }
        // the ground's own surface only when the cuts reach up to it; a deep cave stops at its own roof
        if zhi >= glo - cell * 3.0 {
            zlo = zlo.min(glo);
            zhi = zhi.max(ghi);
        }
        if let Some(b) = within {
            zlo = zlo.max(b[2]);
            zhi = zhi.min(b[5]);
        }
        let lo = Vec3::new(x0, y0, snap(zlo - cell * 3.0));
        let nz = ((zhi + cell * 3.0 - lo.z) / cell).ceil() as usize + 1;
        if nx * ny * nz > 16_000_000 {
            return None;
        }
        let mut field = vec![0.0f32; nx * ny * nz];
        // a slab at a time on every core, each block of voxels asking only the cuts that come near it (in their order)
        const BLOCK: usize = 12;
        let near = cell * 4.0;
        let reaches: Vec<(Vec3, Vec3)> = self.cuts.iter().map(|c| c.reach()).collect();
        let slabs: Vec<(usize, &mut [f32])> = field.chunks_mut(nx * ny * BLOCK).enumerate().collect();
        let todo = std::sync::Mutex::new(slabs);
        std::thread::scope(|sc| {
            for _ in 0..std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2) {
                sc.spawn(|| {
                    let mut mine: Vec<&CutEdit> = Vec::new();
                    loop {
                        let Some((k, slab)) = todo.lock().unwrap().pop() else { return };
                        let z0 = k * BLOCK;
                        let zn = slab.len() / (nx * ny);
                        for by in (0..ny).step_by(BLOCK) {
                            for bx in (0..nx).step_by(BLOCK) {
                                let a = lo + Vec3::new(bx as f32, by as f32, z0 as f32) * cell - Vec3::splat(near);
                                let b = lo + Vec3::new((bx + BLOCK) as f32, (by + BLOCK) as f32, (z0 + BLOCK) as f32) * cell + Vec3::splat(near);
                                mine.clear();
                                mine.extend(self.cuts.iter().zip(&reaches).filter(|(_, (l, h))| l.cmple(b).all() && h.cmpge(a).all()).map(|c| c.0));
                                for z in 0..zn {
                                    for y in by..(by + BLOCK).min(ny) {
                                        for x in bx..(bx + BLOCK).min(nx) {
                                            let p = lo + Vec3::new(x as f32, y as f32, (z0 + z) as f32) * cell;
                                            let f = p.z - ground_grid[y * nx + x];
                                            slab[(z * ny + y) * nx + x] = mine.iter().fold(f, |f, c| c.apply(f, p));
                                        }
                                    }
                                }
                            }
                        }
                    }
                });
            }
        });
        let dist = |p: Vec3| self.field_at(ground, p);
        let (positions, all) = hearth_charmaker::nets(&field, [nx, ny, nz], lo, cell, &dist, 1);
        // drawn: the triangles over the hole (the ground's own mesh draws the rest)
        let pad = cell * 0.5;
        let inside = |p: Vec3| p.x > hole[0] - pad && p.x < hole[2] + pad && p.y > hole[1] - pad && p.y < hole[3] + pad;
        let indices: Vec<u32> = all.chunks(3).filter(|t| inside((positions[t[0] as usize] + positions[t[1] as usize] + positions[t[2] as usize]) / 3.0)).flatten().copied().collect();
        Some((CutSurface { positions, indices, hole, solid: all }, CutField { values: field, size: [nx, ny, nz], low: lo, cell }))
    }
}

/// The voxels a dug surface was made from: the field at every corner of a grid (air positive, rock negative).
pub struct CutField {
    pub values: Vec<f32>,
    pub size: [usize; 3],
    pub low: Vec3,
    pub cell: f32,
}

impl CutField {
    /// The field at a point, smoothly between the voxels' corners; past the grid's edge, the nearest edge's value.
    pub fn at(&self, p: Vec3) -> f32 {
        let g = (p - self.low) / self.cell;
        let [nx, ny, nz] = self.size;
        let clampi = |v: f32, n: usize| (v.floor().max(0.0) as usize).min(n.saturating_sub(2));
        let (x, y, z) = (clampi(g.x, nx), clampi(g.y, ny), clampi(g.z, nz));
        let f = Vec3::new((g.x - x as f32).clamp(0.0, 1.0), (g.y - y as f32).clamp(0.0, 1.0), (g.z - z as f32).clamp(0.0, 1.0));
        let v = |dx: usize, dy: usize, dz: usize| self.values[((z + dz) * ny + y + dy) * nx + x + dx];
        let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let a = l(l(v(0, 0, 0), v(1, 0, 0), f.x), l(v(0, 1, 0), v(1, 1, 0), f.x), f.y);
        let b = l(l(v(0, 0, 1), v(1, 0, 1), f.x), l(v(0, 1, 1), v(1, 1, 1), f.x), f.y);
        l(a, b, f.z)
    }
}
