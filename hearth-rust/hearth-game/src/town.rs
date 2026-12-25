//! Town buildings made from real parts: every beam, window frame, sill, shutter, door, roof slab, dormer and chimney
//! is geometry, and every surface gets a high-resolution painted picture laid on by the metre, so a house stays sharp
//! at any distance (a model made from one picture smears up close). The look is the owner's anime town references
//! (Neverdeep, Dec 2026): tall narrow European townhouses, plaster and dark timber, stone plinths, recessed windows
//! with frames, sills and shutters, steep terracotta or slate roofs with dormers and chimneys, upper floors jutting
//! out over the street. Painted, semi-realistic, muted colours.
//!
//! A house is built with its front at y = 0 facing -Y, its width along X (centred), its depth toward +Y, standing on
//! z = 0. Each `Building` is a mesh per surface (plaster, timber, stone, roof, ...), so a whole town draws in a few
//! calls per house; `Pictures::make` paints each surface's picture once.

use glam::{Quat, Vec3};
use hearth_render::{MeshData, Vertex};

/// What a part of a house is made of: each has its own painted picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Surface {
    Plaster,
    Timber,
    Stone,
    Terracotta,
    Slate,
    Brick,
    /// Window frames, sills and trim (painted wood, off-white).
    Frame,
    Glass,
    /// Doors (wood planks).
    Door,
    /// Shutters (painted planks; their colour comes from the material).
    Shutter,
    /// A shop's cloth awning (stripes; their colour comes from the material).
    Awning,
    /// Leaded windows lit warm from inside (`grand`'s buildings): give its material a warm glow.
    LitGlass,
    /// Gilding: finials, crests, tracery.
    Gold,
    /// A red banner with gold trim and an eight-pointed star; its picture is three whole
    /// banners side by side (so its detail is as fine across as down), each a third of it wide, not by the metre.
    Banner,
    /// Black wrought iron: lanterns, grilles, hinges.
    Iron,
    /// Warm white cut stone, every block its own tint.
    PaleStone,
    /// Living rock: crags, caves, boulders, painted in broad patches with cracks (`crag`).
    Rock,
    /// Leaves: window boxes, ivy, bushes in pots.
    Leaf,
    /// Flowers: four stripes side by side (red, rose, gold, violet), a quarter of the picture each.
    Bloom,
    /// Straw roofs, bales and mats.
    Thatch,
    /// Snow lying thick on a roof or a sill.
    Snow,
}

impl Surface {
    pub const ALL: [Surface; 21] = [Surface::Plaster, Surface::Timber, Surface::Stone, Surface::Terracotta, Surface::Slate, Surface::Brick, Surface::Frame, Surface::Glass, Surface::Door, Surface::Shutter, Surface::Awning, Surface::LitGlass, Surface::Gold, Surface::Banner, Surface::Iron, Surface::PaleStone, Surface::Rock, Surface::Leaf, Surface::Bloom, Surface::Thatch, Surface::Snow];
    /// How many metres one repeat of its picture covers.
    pub fn tile(self) -> f32 {
        match self {
            Surface::Plaster => 3.0,
            Surface::Timber => 1.5,
            Surface::Stone => 2.0,
            Surface::Terracotta | Surface::Slate => 1.2,
            Surface::Brick => 1.0,
            Surface::Frame => 1.0,
            Surface::Glass => 1.0,
            Surface::Door | Surface::Shutter => 1.0,
            Surface::Awning => 1.0,
            Surface::LitGlass => 1.6,
            Surface::Gold | Surface::Iron | Surface::Banner => 1.0,
            Surface::PaleStone => 6.0,
            Surface::Rock => 7.0,
            Surface::Leaf | Surface::Bloom => 1.0,
            Surface::Thatch => 2.0,
            Surface::Snow => 6.0,
        }
    }
    /// Whether it shines by its own light (its picture is also where it glows).
    pub fn glows(self) -> bool {
        self == Surface::LitGlass
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Roof {
    /// The gable faces the street (ridge running back).
    FrontGable,
    /// The ridge runs along the street (the long slope faces it), usually with dormers.
    SideRidge,
}

/// One house.
#[derive(Clone, Debug)]
pub struct HouseSpec {
    /// Metres.
    pub width: f32,
    pub depth: f32,
    /// Storeys above the ground floor's.
    pub floors: u32,
    pub ground_height: f32,
    pub floor_height: f32,
    /// How far each upper floor juts out over the one below (metres).
    pub jetty: f32,
    /// Upper floors framed in dark timber (else plain plaster with stone trim).
    pub timbered: bool,
    /// The ground floor in stone (else plaster).
    pub stone_ground: bool,
    pub roof: Roof,
    pub slate: bool,
    /// Roof pitch in degrees.
    pub pitch: f32,
    pub dormers: u32,
    pub chimneys: u32,
    pub shutters: bool,
    pub arched_door: bool,
    /// Where the door is across the front (0 left, 1 right).
    pub door_at: f32,
    /// The plaster's colour (times its picture): cream, grey, pale ochre, rose...
    pub plaster_tint: [f32; 3],
    /// A shop on the ground floor: wide display windows and a cloth awning.
    pub shop: bool,
    /// Built all of stone with a stepped gable to the street (the northern townhouses of the city gate reference).
    pub stepped: bool,
    /// The shutters' and awning's colours.
    pub shutter_tint: [f32; 3],
    pub awning_tint: [f32; 3],
    pub seed: u64,
}

fn rnd(seed: &mut u64) -> f32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    (*seed % 100_000) as f32 / 100_000.0
}

impl HouseSpec {
    /// A townhouse in the references' range: 20 to 30 ft wide, two to four storeys, mostly timbered.
    pub fn random(seed: u64) -> HouseSpec {
        let mut h = HouseSpec::random_base(seed);
        let mut s = h.seed;
        if h.roof == Roof::FrontGable && rnd(&mut s) < 0.22 {
            h.stepped = true;
            h.timbered = false;
            h.stone_ground = true;
            h.jetty = 0.0;
            h.slate = true;
            h.pitch = 52.0;
        }
        h.seed = s;
        h
    }

    fn random_base(seed: u64) -> HouseSpec {
        let mut s = seed.wrapping_mul(0x9E3779B97F4A7C15) | 1;
        let roof = if rnd(&mut s) < 0.6 { Roof::FrontGable } else { Roof::SideRidge };
        let floors = 1 + (rnd(&mut s) * 2.6) as u32;
        HouseSpec {
            width: 6.2 + rnd(&mut s) * 2.8,
            depth: 9.0 + rnd(&mut s) * 3.0,
            floors,
            ground_height: 3.3,
            floor_height: 2.9 + rnd(&mut s) * 0.3,
            jetty: if rnd(&mut s) < 0.6 { 0.3 + rnd(&mut s) * 0.25 } else { 0.0 },
            timbered: rnd(&mut s) < 0.65,
            stone_ground: rnd(&mut s) < 0.45,
            roof,
            slate: rnd(&mut s) < 0.35,
            pitch: 48.0 + rnd(&mut s) * 10.0,
            dormers: if roof == Roof::SideRidge { 1 + (rnd(&mut s) * 2.9) as u32 } else { 0 },
            chimneys: 1 + (rnd(&mut s) < 0.4) as u32,
            shutters: rnd(&mut s) < 0.5,
            arched_door: rnd(&mut s) < 0.45,
            door_at: 0.25 + rnd(&mut s) * 0.5,
            plaster_tint: [[1.0, 0.98, 0.94], [0.96, 0.95, 0.93], [0.98, 0.92, 0.80], [0.90, 0.90, 0.90], [0.98, 0.90, 0.86], [0.92, 0.94, 0.96]][(rnd(&mut s) * 6.0) as usize % 6],
            shop: rnd(&mut s) < 0.35,
            stepped: false,
            shutter_tint: [[0.36, 0.48, 0.42], [0.34, 0.42, 0.56], [0.52, 0.34, 0.28], [0.40, 0.40, 0.42], [0.30, 0.36, 0.30]][(rnd(&mut s) * 5.0) as usize % 5],
            awning_tint: [[0.62, 0.22, 0.20], [0.24, 0.42, 0.36], [0.24, 0.32, 0.52], [0.70, 0.56, 0.24]][(rnd(&mut s) * 4.0) as usize % 4],
            seed: s,
        }
    }

    /// Its height to the ridge (metres).
    pub fn height(&self) -> f32 {
        let walls = self.ground_height + self.floors as f32 * self.floor_height;
        let span = match self.roof {
            Roof::FrontGable => self.width,
            Roof::SideRidge => self.depth,
        };
        walls + span / 2.0 * self.pitch.to_radians().tan()
    }
}

/// A corner whose picture coordinate starts here is a fire's place ([`Builder::fire`]).
const FIRE: f32 = 9000.0;

/// Takes the fires out of a lit-glass mesh: where each is, how wide and how tall.
pub fn take_fires(m: &mut MeshData) -> Vec<(Vec3, f32, f32)> {
    let mut out = Vec::new();
    let v = &m.vertices;
    m.indices = m.indices.chunks_exact(3).filter(|t| {
        let c = &v[t[0] as usize];
        if t[0] == t[1] && t[1] == t[2] && c.uv[0] >= FIRE {
            out.push((Vec3::from(c.pos), c.uv[0] - FIRE, c.uv[1]));
            return false;
        }
        true
    }).flatten().copied().collect();
    out
}

/// Takes flames made as shapes out of a lit-glass mesh, to burn as living fires instead: pieces round at the foot and drawn
/// up to a point, those standing together being one fire. Where each is, how wide and how tall.
pub fn take_flames(m: &mut MeshData) -> Vec<(Vec3, f32, f32)> {
    use std::collections::HashMap;
    fn root(up: &mut [usize], mut i: usize) -> usize {
        while up[i] != i {
            up[i] = up[up[i]];
            i = up[i];
        }
        i
    }
    let mut same: HashMap<[i32; 3], usize> = HashMap::new();
    let mut up: Vec<usize> = Vec::with_capacity(m.vertices.len());
    for (i, v) in m.vertices.iter().enumerate() {
        up.push(*same.entry(v.pos.map(|c| (c * 500.0).round() as i32)).or_insert(i));
    }
    for t in m.indices.chunks_exact(3) {
        let r = [0, 1, 2].map(|k| root(&mut up, t[k] as usize));
        let r2 = root(&mut up, r[2]);
        up[r[1]] = r[0];
        let r0 = root(&mut up, r[0]);
        up[r2] = r0;
    }
    let mut pieces: HashMap<usize, Vec<Vec3>> = HashMap::new();
    for i in 0..m.vertices.len() {
        let r = root(&mut up, i);
        pieces.entry(r).or_default().push(Vec3::from(m.vertices[i].pos));
    }
    let mut tongues: Vec<(usize, Vec3, f32, f32)> = pieces.iter().filter_map(|(k, v)| {
        let (lo, hi) = v.iter().fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
        let h = hi.z - lo.z;
        if v.len() < 12 || h < 0.3 {
            return None;
        }
        let top: Vec<&Vec3> = v.iter().filter(|p| p.z > hi.z - h * 0.02).collect();
        let foot: Vec<&Vec3> = v.iter().filter(|p| p.z < lo.z + h * 0.02).collect();
        let mid = foot.iter().fold(Vec3::ZERO, |a, p| a + **p) / foot.len() as f32;
        let pointed = top.iter().all(|p| p.truncate().distance(top[0].truncate()) < h * 0.02);
        // (as wide one way as another, and wide enough to be a fire's foot)
        let wide = |a: f32| { let d = glam::Vec2::from_angle(a); let (x, y) = foot.iter().map(|p| p.truncate().dot(d)).fold((f32::MAX, f32::MIN), |(x, y), q| (x.min(q), y.max(q))); y - x };
        let ways = [0.0, 0.79, 1.57, 2.36].map(wide);
        let (thin, broad) = (ways.into_iter().fold(f32::MAX, f32::min), ways.into_iter().fold(0.0, f32::max));
        let most = (hi - lo).truncate().max_element();
        (pointed && thin > broad * 0.55 && broad > h * 0.08 && most < h * 1.3 && most > h * 0.15).then_some((*k, Vec3::new(mid.x, mid.y, lo.z), most * 0.5, h))
    }).collect();
    tongues.sort_by(|a, b| b.3.total_cmp(&a.3).then(a.1.x.total_cmp(&b.1.x)).then(a.1.y.total_cmp(&b.1.y)));
    let gone: std::collections::HashSet<usize> = tongues.iter().map(|t| t.0).collect();
    m.indices = m.indices.chunks_exact(3).filter(|t| !gone.contains(&root(&mut up, t[0] as usize))).flatten().copied().collect();
    let mut fires: Vec<(Vec3, f32, f32)> = Vec::new();
    for (_, at, r, h) in tongues {
        if let Some(f) = fires.iter_mut().find(|f| f.0.truncate().distance(at.truncate()) < f.2 * 0.6 && (f.0.z - at.z).abs() < f.2 * 0.6) {
            f.1 = f.1.max((f.0.truncate().distance(at.truncate()) + r).min(f.2 * 0.5));
        } else {
            fires.push((at, r, h));
        }
    }
    fires
}

/// A house's meshes, one per surface.
pub struct Building {
    pub parts: Vec<(Surface, MeshData)>,
}

/// Builds a `Building` from boxes, cylinders, cones and triangles, one mesh per surface (pictures laid on by the
/// metre). Used by the town's houses and gate and by `landmarks` (castles, walls, mills, bridges).
pub struct Builder {
    pub parts: Vec<(Surface, MeshData)>,
}

impl Builder {
    pub fn new() -> Builder {
        Builder { parts: Vec::new() }
    }
    pub fn finish(self) -> Building {
        Building { parts: self.parts }
    }
    pub fn mesh(&mut self, s: Surface) -> &mut MeshData {
        if let Some(i) = self.parts.iter().position(|(k, _)| *k == s) {
            return &mut self.parts[i].1;
        }
        self.parts.push((s, MeshData::default()));
        &mut self.parts.last_mut().unwrap().1
    }

    /// A living fire: no shape, only its place (how wide, how tall), left as one corner in the lit glass for whoever draws the
    /// scene to find ([`Building`]s get moved and joined) and burn there with sparks of light.
    pub fn fire(&mut self, at: Vec3, r: f32, h: f32) {
        let m = self.mesh(Surface::LitGlass);
        let n = m.vertices.len() as u32;
        m.vertices.push(Vertex { pos: at.into(), normal: [0.0, 0.0, 1.0], uv: [FIRE + r, h] });
        m.indices.extend([n, n, n]);
    }

    /// A box: centre, full size, turned; its faces' picture coordinates in metres over the surface's repeat.
    pub fn boxr(&mut self, s: Surface, c: Vec3, size: Vec3, rot: Quat) {
        let tile = s.tile();
        let h = size * 0.5;
        let m = self.mesh(s);
        let axes = [Vec3::X, Vec3::Y, Vec3::Z];
        for (ai, a) in axes.iter().enumerate() {
            for sign in [-1.0f32, 1.0] {
                let n = *a * sign;
                // the face's two directions: for walls, u across and v up; for tops, u along x and v along y
                let (u, v) = match ai {
                    0 => (Vec3::Y * sign, Vec3::Z),
                    1 => (-Vec3::X * sign, Vec3::Z),
                    _ => (Vec3::X, Vec3::Y * sign),
                };
                let (hu, hv) = (u.abs().dot(h), v.abs().dot(h));
                let centre = n * n.abs().dot(h);
                let base = m.vertices.len() as u32;
                for (a2, b2) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                    let p = centre + u * hu * a2 + v * hv * b2;
                    let world = c + rot * p;
                    // picture coordinates by where the corner is in the world, so neighbouring parts line up
                    let wu = rot * u;
                    let wv = rot * v;
                    let uv = [world.dot(wu) / tile, -world.dot(wv) / tile];
                    m.vertices.push(Vertex { pos: world.into(), normal: (rot * n).into(), uv });
                }
                m.indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
            }
        }
    }

    pub fn boxa(&mut self, s: Surface, lo: Vec3, hi: Vec3) {
        self.boxr(s, (lo + hi) * 0.5, hi - lo, Quat::IDENTITY);
    }

    /// A flat triangle (a gable end), its picture laid on by the metre along `u` and up.
    pub fn tri(&mut self, s: Surface, a: Vec3, b: Vec3, c: Vec3, n: Vec3) {
        let tile = s.tile();
        let u = (b - a).normalize();
        let m = self.mesh(s);
        let base = m.vertices.len() as u32;
        for p in [a, b, c] {
            m.vertices.push(Vertex { pos: p.into(), normal: n.into(), uv: [p.dot(u) / tile, -p.z / tile] });
        }
        m.indices.extend([base, base + 1, base + 2]);
    }

    /// An upright round tower: bottom centre, radius, height, sides; its picture wrapped round by the metre.
    pub fn cyl(&mut self, s: Surface, c: Vec3, r: f32, h: f32, segs: u32, cap: bool) {
        let tile = s.tile();
        let m = self.mesh(s);
        let base = m.vertices.len() as u32;
        let circ = std::f32::consts::TAU * r;
        for k in 0..=segs {
            let a = k as f32 / segs as f32 * std::f32::consts::TAU;
            let n = Vec3::new(a.cos(), a.sin(), 0.0);
            for z in [0.0f32, h] {
                let p = c + n * r + Vec3::Z * z;
                m.vertices.push(Vertex { pos: p.into(), normal: n.into(), uv: [k as f32 / segs as f32 * circ / tile, -(c.z + z) / tile] });
            }
        }
        for k in 0..segs {
            let i = base + k * 2;
            m.indices.extend([i, i + 2, i + 3, i, i + 3, i + 1]);
        }
        if cap {
            let mid = m.vertices.len() as u32;
            m.vertices.push(Vertex { pos: (c + Vec3::Z * h).into(), normal: [0.0, 0.0, 1.0], uv: [c.x / tile, c.y / tile] });
            for k in 0..=segs {
                let a = k as f32 / segs as f32 * std::f32::consts::TAU;
                let p = c + Vec3::new(a.cos(), a.sin(), 0.0) * r + Vec3::Z * h;
                m.vertices.push(Vertex { pos: p.into(), normal: [0.0, 0.0, 1.0], uv: [p.x / tile, p.y / tile] });
            }
            for k in 0..segs {
                m.indices.extend([mid, mid + 1 + k, mid + 2 + k]);
            }
        }
    }

    /// A pointed round roof: base centre, radius, height; the tiles run down the slope.
    pub fn cone(&mut self, s: Surface, c: Vec3, r: f32, h: f32, segs: u32) {
        let tile = s.tile();
        let m = self.mesh(s);
        let slant = (r * r + h * h).sqrt();
        let circ = std::f32::consts::TAU * r;
        let base = m.vertices.len() as u32;
        for k in 0..=segs {
            let a = k as f32 / segs as f32 * std::f32::consts::TAU;
            let d = Vec3::new(a.cos(), a.sin(), 0.0);
            let n = (d * h + Vec3::Z * r).normalize();
            let u = k as f32 / segs as f32 * circ / tile;
            m.vertices.push(Vertex { pos: (c + d * r).into(), normal: n.into(), uv: [u, slant / tile] });
            m.vertices.push(Vertex { pos: (c + Vec3::Z * h).into(), normal: n.into(), uv: [u * 0.02, 0.0] });
        }
        for k in 0..segs {
            let i = base + k * 2;
            m.indices.extend([i, i + 2, i + 1, i + 1, i + 2, i + 3]);
        }
        // the boards under the eaves: without them the sky shows through between wall and roof, seen from the street
        let tile = Surface::Timber.tile();
        let m = self.mesh(Surface::Timber);
        let mid = m.vertices.len() as u32;
        let under = c + Vec3::Z * 0.02;
        m.vertices.push(Vertex { pos: under.into(), normal: [0.0, 0.0, -1.0], uv: [c.x / tile, c.y / tile] });
        for k in 0..=segs {
            let a = k as f32 / segs as f32 * std::f32::consts::TAU;
            let p = under + Vec3::new(a.cos(), a.sin(), 0.0) * (r * 0.995);
            m.vertices.push(Vertex { pos: p.into(), normal: [0.0, 0.0, -1.0], uv: [p.x / tile, p.y / tile] });
        }
        for k in 0..segs {
            m.indices.extend([mid, mid + 2 + k, mid + 1 + k]);
        }
    }
}

/// Battlements along a wall top: merlons from `a` to `b` (on the wall's top), `t` thick.
pub fn battlements(b: &mut Builder, a: Vec3, bb: Vec3, t: f32) {
    let len = (bb - a).length();
    let dir = (bb - a) / len;
    let n = (len / 1.6).floor().max(1.0) as i32;
    let step = len / n as f32;
    let rot = Quat::from_rotation_z(dir.y.atan2(dir.x));
    for k in 0..n {
        let c = a + dir * (step * (k as f32 + 0.5)) + Vec3::Z * 0.55;
        b.boxr(Surface::Stone, c, Vec3::new(step * 0.55, t, 1.1), rot);
    }
}

/// The gate into a walled city (Jobless Reincarnation's style): a stone gatehouse with a round arch, its doors
/// standing open, two round towers with tall pointed slate roofs, battlements, arrow slits, banners, and the town
/// wall running off to both sides. Its front faces -Y; the road runs through along Y; the ground is z = 0.
pub fn city_gate(seed: u64) -> Building {
    let mut b = Builder { parts: Vec::new() };
    let mut seed = seed | 1;
    let (gw, gd, gh) = (13.0f32, 9.0f32, 15.0f32); // gatehouse
    let (aw, spring) = (5.6f32, 5.0f32); // the arch's width and where it starts to curve
    let ar = aw / 2.0;
    let hw = gw / 2.0;
    // the gatehouse: two piers, the stone above the arch filled in slices that follow the curve
    b.boxa(Surface::Stone, Vec3::new(-hw, 0.0, 0.0), Vec3::new(-ar, gd, gh));
    b.boxa(Surface::Stone, Vec3::new(ar, 0.0, 0.0), Vec3::new(hw, gd, gh));
    b.boxa(Surface::Stone, Vec3::new(-ar, 0.0, spring + ar), Vec3::new(ar, gd, gh));
    let slices = 14;
    for k in 0..slices {
        let z0 = spring + ar * k as f32 / slices as f32;
        let z1 = spring + ar * (k + 1) as f32 / slices as f32;
        let x = (ar * ar - (z0 - spring).powi(2)).max(0.0).sqrt();
        b.boxa(Surface::Stone, Vec3::new(-ar, 0.0, z0), Vec3::new(-x, gd, z1));
        b.boxa(Surface::Stone, Vec3::new(x, 0.0, z0), Vec3::new(ar, gd, z1));
    }
    // the arch's ring of wedge stones, standing proud of the wall front and back
    let wedges = 15;
    for y in [-0.25f32, gd + 0.25] {
        for k in 0..wedges {
            let a = std::f32::consts::PI * (k as f32 + 0.5) / wedges as f32;
            let c = Vec3::new(a.cos() * (ar + 0.45), y, spring + a.sin() * (ar + 0.45));
            b.boxr(Surface::Stone, c, Vec3::new(0.55, 0.5, 0.95), Quat::from_rotation_y(-(std::f32::consts::FRAC_PI_2 - a)));
        }
        // the keystone, bigger
        b.boxa(Surface::Stone, Vec3::new(-0.45, y - 0.3, spring + ar), Vec3::new(0.45, y + 0.3, spring + ar + 1.3));
    }
    // jambs down to the ground
    for side in [-1.0f32, 1.0] {
        for y in [-0.25f32, gd + 0.25] {
            b.boxa(Surface::Stone, Vec3::new(side * ar - 0.45, y - 0.25, 0.0), Vec3::new(side * ar + 0.45, y + 0.25, spring));
        }
    }
    // the doors, standing open against the passage walls; iron straps
    for side in [-1.0f32, 1.0] {
        let x = side * (ar - 0.15);
        b.boxa(Surface::Door, Vec3::new(x - 0.12, 1.0, 0.0), Vec3::new(x + 0.12, 1.0 + ar, spring + ar * 0.55));
        for z in [1.2f32, 3.2, 5.2] {
            b.boxa(Surface::Frame, Vec3::new(x - side * 0.16 - 0.03, 1.1, z), Vec3::new(x - side * 0.16 + 0.03, 0.9 + ar, z + 0.14));
        }
    }
    // a string course and a corbelled parapet with battlements on top
    b.boxa(Surface::Stone, Vec3::new(-hw - 0.2, -0.2, gh - 3.2), Vec3::new(hw + 0.2, gd + 0.2, gh - 2.9));
    for k in 0..9 {
        let x = -hw + gw * (k as f32 + 0.5) / 9.0;
        for y in [-0.3f32, gd + 0.3] {
            b.boxa(Surface::Stone, Vec3::new(x - 0.3, y - 0.3, gh - 0.9), Vec3::new(x + 0.3, y + 0.3, gh));
        }
    }
    b.boxa(Surface::Stone, Vec3::new(-hw - 0.5, -0.6, gh), Vec3::new(hw + 0.5, gd + 0.6, gh + 0.5));
    for (y0, y1) in [(-0.6f32, -0.1f32), (gd + 0.1, gd + 0.6)] {
        battlements(&mut b, Vec3::new(-hw - 0.5, (y0 + y1) / 2.0, gh + 0.5), Vec3::new(hw + 0.5, (y0 + y1) / 2.0, gh + 0.5), y1 - y0);
    }
    // a small roofed lookout on the gatehouse
    b.boxa(Surface::Stone, Vec3::new(-2.2, gd * 0.3, gh + 0.5), Vec3::new(2.2, gd * 0.7, gh + 3.3));
    b.cone(Surface::Slate, Vec3::new(0.0, gd * 0.5, gh + 3.3), 2.8, 4.0, 4);
    // windows over the arch: a pair of tall round-headed ones, and the city's coat (a stone panel)
    for x in [-1.6f32, 1.6] {
        b.boxa(Surface::Glass, Vec3::new(x - 0.45, -0.06, gh - 6.2), Vec3::new(x + 0.45, 0.0, gh - 4.2));
        b.boxa(Surface::Stone, Vec3::new(x - 0.62, -0.18, gh - 6.35), Vec3::new(x + 0.62, 0.0, gh - 6.2));
        b.cyl(Surface::Stone, Vec3::new(x, -0.05, gh - 4.25), 0.55, 0.12, 10, true);
    }
    // banners hanging from the parapet either side of the arch
    for x in [-4.6f32, 4.6] {
        b.boxa(Surface::Awning, Vec3::new(x - 0.75, -0.75, gh - 7.5), Vec3::new(x + 0.75, -0.68, gh - 0.4));
        b.boxa(Surface::Frame, Vec3::new(x - 0.9, -0.8, gh - 0.5), Vec3::new(x + 0.9, -0.6, gh - 0.38));
    }
    // two round towers at the front corners, taller than the gatehouse, with tall pointed roofs
    let (tr, th) = (3.3f32, gh + 5.0);
    for side in [-1.0f32, 1.0] {
        let c = Vec3::new(side * (hw + 1.4), gd * 0.35, 0.0);
        b.cyl(Surface::Stone, c, tr + 0.35, 1.6, 24, false); // a sloped-out plinth
        b.cyl(Surface::Stone, c, tr, th, 24, true);
        // a band of corbels and an overhanging top under the roof
        b.cyl(Surface::Stone, c + Vec3::Z * (th - 0.6), tr + 0.45, 0.6, 24, true);
        b.cone(Surface::Slate, c + Vec3::Z * th, tr + 0.9, 8.5 + rnd(&mut seed) * 1.0, 24);
        // a finial
        b.boxa(Surface::Frame, c + Vec3::new(-0.06, -0.06, th + 8.0), c + Vec3::new(0.06, 0.06, th + 10.6));
        // arrow slits round the tower, three high
        for z in [4.0f32, 9.0, 14.0] {
            for k in 0..4 {
                let a = -std::f32::consts::FRAC_PI_2 + side * 0.5 + (k as f32 - 1.5) * 0.9 + if z > 8.0 { 0.45 } else { 0.0 };
                let d = Vec3::new(a.cos(), a.sin(), 0.0);
                b.boxr(Surface::Glass, c + d * (tr - 0.02) + Vec3::Z * z, Vec3::new(0.12, 0.3, 1.3), Quat::from_rotation_z(a + std::f32::consts::FRAC_PI_2));
                b.boxr(Surface::Stone, c + d * (tr + 0.02) + Vec3::Z * (z - 0.75), Vec3::new(0.6, 0.18, 0.15), Quat::from_rotation_z(a + std::f32::consts::FRAC_PI_2));
            }
        }
        // a window high up, with a little roof
        let a = -std::f32::consts::FRAC_PI_2 + side * 0.15;
        let d = Vec3::new(a.cos(), a.sin(), 0.0);
        b.boxr(Surface::Glass, c + d * (tr - 0.02) + Vec3::Z * (th - 3.2), Vec3::new(1.0, 0.3, 1.6), Quat::from_rotation_z(a + std::f32::consts::FRAC_PI_2));
        b.boxr(Surface::Frame, c + d * (tr + 0.02) + Vec3::Z * (th - 4.05), Vec3::new(1.3, 0.25, 0.14), Quat::from_rotation_z(a + std::f32::consts::FRAC_PI_2));
        // the town wall running off to the side, with a walk and battlements on the outer edge
        let (wl, wh, wt) = (26.0f32, 10.5f32, 2.6f32);
        let x0 = side * (hw + 1.4 + tr * 0.6);
        let x1 = side * (hw + 1.4 + tr * 0.6 + wl);
        let (xa, xb) = if side < 0.0 { (x1, x0) } else { (x0, x1) };
        b.boxa(Surface::Stone, Vec3::new(xa, gd * 0.35 - wt / 2.0, 0.0), Vec3::new(xb, gd * 0.35 + wt / 2.0, wh));
        b.boxa(Surface::Stone, Vec3::new(xa, gd * 0.35 - wt / 2.0 - 0.3, 0.0), Vec3::new(xb, gd * 0.35 + wt / 2.0 + 0.3, 1.2));
        b.boxa(Surface::Stone, Vec3::new(xa, gd * 0.35 - wt / 2.0 - 0.25, wh - 0.35), Vec3::new(xb, gd * 0.35 - wt / 2.0 + 0.35, wh + 0.15));
        battlements(&mut b, Vec3::new(xa, gd * 0.35 - wt / 2.0 + 0.05, wh + 0.15), Vec3::new(xb, gd * 0.35 - wt / 2.0 + 0.05, wh + 0.15), 0.6);
        // buttresses along the wall's face
        let mut x = x0 + side * 6.0;
        while (x - x1) * side < -2.0 {
            b.boxa(Surface::Stone, Vec3::new(x - 0.7, gd * 0.35 - wt / 2.0 - 1.4, 0.0), Vec3::new(x + 0.7, gd * 0.35 - wt / 2.0, wh * 0.55));
            x += side * 7.0;
        }
        // a smaller round tower at the wall's end
        let ce = Vec3::new(x1 + side * 1.2, gd * 0.35, 0.0);
        b.cyl(Surface::Stone, ce, 2.4, wh + 3.5, 20, true);
        b.cyl(Surface::Stone, ce + Vec3::Z * (wh + 3.0), 2.75, 0.5, 20, true);
        b.cone(Surface::Slate, ce + Vec3::Z * (wh + 3.5), 3.1, 6.0, 20);
    }
    Building { parts: b.parts }
}

/// Builds a house.
pub fn house(spec: &HouseSpec) -> Building {
    let mut b = Builder { parts: Vec::new() };
    let mut seed = spec.seed | 1;
    let (w, d) = (spec.width, spec.depth);
    let hw = w / 2.0;
    let beam = 0.2;
    // the stone plinth
    b.boxa(Surface::Stone, Vec3::new(-hw - 0.08, -0.08, 0.0), Vec3::new(hw + 0.08, d + 0.08, 0.55));
    // floors: the ground floor, then each upper one jutting out a little more toward the street
    let mut z = 0.0f32;
    let mut front = 0.0f32;
    let total = 1 + spec.floors;
    for f in 0..total {
        let fh = if f == 0 { spec.ground_height } else { spec.floor_height };
        if f > 0 {
            front -= spec.jetty;
        }
        let wall = if (f == 0 && spec.stone_ground) || spec.stepped { Surface::Stone } else { Surface::Plaster };
        b.boxa(wall, Vec3::new(-hw, front, z.max(0.4)), Vec3::new(hw, d, z + fh));
        // windows across the front
        let n = ((w / 2.3).floor() as i32).max(1);
        let (ww, wh) = if f == 0 { (1.0, 1.5) } else { (0.95, 1.45) };
        let sill_z = z + if f == 0 { 0.95 } else { 0.8 };
        let door_slot = if f == 0 { ((spec.door_at * n as f32) as i32).clamp(0, n - 1) } else { -1 };
        let fy = front;
        for k in 0..n {
            let x = -hw + w * (k as f32 + 0.5) / n as f32;
            if k == door_slot {
                // the door: a frame, the planks set back, a step
                let (dw, dh) = (1.15, 2.35);
                b.boxa(Surface::Door, Vec3::new(x - dw / 2.0, fy - 0.03, z + 0.1), Vec3::new(x + dw / 2.0, fy + 0.02, z + dh));
                b.boxa(Surface::Frame, Vec3::new(x - dw / 2.0 - 0.14, fy - 0.1, z + 0.1), Vec3::new(x - dw / 2.0, fy + 0.02, z + dh + 0.14));
                b.boxa(Surface::Frame, Vec3::new(x + dw / 2.0, fy - 0.1, z + 0.1), Vec3::new(x + dw / 2.0 + 0.14, fy + 0.02, z + dh + 0.14));
                if spec.arched_door {
                    // an arch of stone blocks over the door
                    for j in 0..9 {
                        let a = std::f32::consts::PI * j as f32 / 8.0;
                        let p = Vec3::new(x + a.cos() * (dw / 2.0 + 0.07), fy - 0.06, z + dh + a.sin() * 0.45);
                        b.boxr(Surface::Stone, p, Vec3::new(0.24, 0.14, 0.3), Quat::from_rotation_y(-(a - std::f32::consts::FRAC_PI_2)));
                    }
                } else {
                    b.boxa(Surface::Frame, Vec3::new(x - dw / 2.0 - 0.14, fy - 0.12, z + dh), Vec3::new(x + dw / 2.0 + 0.14, fy + 0.02, z + dh + 0.18));
                }
                b.boxa(Surface::Stone, Vec3::new(x - dw / 2.0 - 0.2, fy - 0.45, 0.0), Vec3::new(x + dw / 2.0 + 0.2, fy, 0.62));
                continue;
            }
            if f == 0 && spec.shop {
                // a wide display window, many small panes, low to the street
                let sw = w / n as f32 - 0.5;
                let (sz, sh) = (z + 0.55, 2.0);
                b.boxa(Surface::Glass, Vec3::new(x - sw / 2.0, fy - 0.02, sz), Vec3::new(x + sw / 2.0, fy + 0.01, sz + sh));
                b.boxa(Surface::Timber, Vec3::new(x - sw / 2.0 - 0.12, fy - 0.12, sz - 0.12), Vec3::new(x + sw / 2.0 + 0.12, fy + 0.01, sz));
                b.boxa(Surface::Timber, Vec3::new(x - sw / 2.0 - 0.12, fy - 0.12, sz + sh), Vec3::new(x + sw / 2.0 + 0.12, fy + 0.01, sz + sh + 0.16));
                for side in [-1.0f32, 1.0] {
                    b.boxa(Surface::Timber, Vec3::new(x + side * sw / 2.0 - 0.06, fy - 0.12, sz), Vec3::new(x + side * sw / 2.0 + 0.06, fy + 0.01, sz + sh));
                }
                let panes = (sw / 0.45).max(2.0) as i32;
                for j in 1..panes {
                    let px = x - sw / 2.0 + sw * j as f32 / panes as f32;
                    b.boxa(Surface::Frame, Vec3::new(px - 0.025, fy - 0.05, sz), Vec3::new(px + 0.025, fy, sz + sh));
                }
                for j in 1..3 {
                    let pz = sz + sh * j as f32 / 3.0;
                    b.boxa(Surface::Frame, Vec3::new(x - sw / 2.0, fy - 0.05, pz - 0.025), Vec3::new(x + sw / 2.0, fy, pz + 0.025));
                }
                continue;
            }
            window(&mut b, Vec3::new(x, fy, sill_z), ww, wh, spec.shutters && f > 0, &mut seed);
        }
        if f == 0 && spec.shop {
            // the awning: cloth sloping out over the whole front, on two iron arms
            let az = z + spec.ground_height - 0.15;
            let out = 1.4f32;
            let drop = 0.75f32;
            let len = (out * out + drop * drop).sqrt();
            b.boxr(Surface::Awning, Vec3::new(0.0, fy - out / 2.0, az - drop / 2.0), Vec3::new(w - 0.3, len, 0.04), Quat::from_rotation_x(-(drop / out).atan()));
            b.boxa(Surface::Awning, Vec3::new(-(w - 0.3) / 2.0, fy - out - 0.02, az - drop - 0.3), Vec3::new((w - 0.3) / 2.0, fy - out + 0.02, az - drop));
            for side in [-1.0f32, 1.0] {
                let ax = side * (w / 2.0 - 0.3);
                b.boxr(Surface::Timber, Vec3::new(ax, fy - out / 2.0, az - drop / 2.0 - 0.08), Vec3::new(0.04, len, 0.04), Quat::from_rotation_x(-(drop / out).atan()));
            }
        }
        // windows down the side walls too (they show along a bending street)
        let ns = ((d / 3.2).floor() as i32).max(1);
        for side in [-1.0f32, 1.0] {
            for k in 0..ns {
                if f == 0 && k == 0 {
                    continue;
                }
                let y = front + (d - front) * (k as f32 + 0.5) / ns as f32;
                side_window(&mut b, Vec3::new(side * hw, y, sill_z), side, 0.85, 1.3);
            }
        }
        // timber framing on the upper floors (and the plates between floors on every house)
        if f > 0 {
            b.boxa(Surface::Timber, Vec3::new(-hw - 0.03, front - 0.06, z - 0.12), Vec3::new(hw + 0.03, front + 0.05, z + 0.16));
            if spec.jetty > 0.0 {
                // the joist ends that carry the jutting floor
                let joists = (w / 0.55) as i32;
                for k in 0..=joists {
                    let x = -hw + w * k as f32 / joists as f32;
                    b.boxa(Surface::Timber, Vec3::new(x - 0.07, front, z - 0.26), Vec3::new(x + 0.07, front + spec.jetty + 0.05, z - 0.1));
                }
            }
            if spec.timbered {
                timber_front(&mut b, front, z, w, fh, n, beam, &mut seed);
                for side in [-1.0f32, 1.0] {
                    timber_side(&mut b, side * hw, front, d, z, fh, beam);
                }
            } else {
                // plain plaster: stone quoins at the corners
                for side in [-1.0f32, 1.0] {
                    let mut q = z;
                    let mut k = 0;
                    while q < z + fh - 0.1 {
                        let wide = if k % 2 == 0 { 0.55 } else { 0.35 };
                        b.boxa(Surface::Stone, Vec3::new(side * hw - if side > 0.0 { wide } else { -wide } - 0.0, front - 0.04, q), Vec3::new(side * hw + 0.04 * side, front + wide, q + 0.32));
                        q += 0.34;
                        k += 1;
                    }
                }
            }
        }
        z += fh;
    }
    // the roof
    let tan = spec.pitch.to_radians().tan();
    let over = 0.45;
    let roofs = if spec.slate { Surface::Slate } else { Surface::Terracotta };
    let thick = 0.14;
    match spec.roof {
        Roof::FrontGable => {
            let rise = hw * tan;
            let slope_len = (hw + over) / spec.pitch.to_radians().cos();
            let (y0, y1) = (front - over, d + over * 0.6);
            for side in [-1.0f32, 1.0] {
                // a slab from the eave to the ridge, along the depth
                let ang = side * spec.pitch.to_radians();
                let mid = Vec3::new(side * (hw + over) / 2.0, (y0 + y1) / 2.0, z + rise - (hw + over) / 2.0 * tan + thick * 0.5);
                b.boxr(roofs, mid, Vec3::new(slope_len, y1 - y0, thick), Quat::from_rotation_y(ang));
                // barge boards along the gable's edge
                b.boxr(Surface::Timber, mid + Vec3::new(0.0, y0 - mid.y + 0.04, -0.12), Vec3::new(slope_len, 0.08, 0.3), Quat::from_rotation_y(ang));
            }
            b.boxa(roofs, Vec3::new(-0.16, y0, z + rise - 0.02), Vec3::new(0.16, y1, z + rise + 0.2));
            // the gable ends: plaster triangles, the front one framed in timber
            if spec.stepped {
                // a stepped stone gable standing above the roof line, each step capped
                let steps = 6;
                for k in 0..steps {
                    let t0 = k as f32 / steps as f32;
                    let half = hw * (1.0 - t0) + 0.05;
                    let z0 = z + rise * t0;
                    let z1 = z + rise * (k + 1) as f32 / steps as f32 + 0.35;
                    b.boxa(Surface::Stone, Vec3::new(-half, front - 0.15, z0), Vec3::new(half, front + 0.35, z1));
                    for side in [-1.0f32, 1.0] {
                        let x0 = side * half;
                        let (xa, xb) = if side < 0.0 { (x0 - 0.05, x0 + hw / steps as f32 + 0.05) } else { (x0 - hw / steps as f32 - 0.05, x0 + 0.05) };
                        b.boxa(Surface::Frame, Vec3::new(xa, front - 0.2, z1), Vec3::new(xb, front + 0.4, z1 + 0.1));
                    }
                }
                // a round window high in the gable
                b.boxa(Surface::Glass, Vec3::new(-0.35, front - 0.17, z + rise * 0.42), Vec3::new(0.35, front - 0.15, z + rise * 0.42 + 0.7));
                b.boxa(Surface::Frame, Vec3::new(-0.45, front - 0.22, z + rise * 0.42 - 0.1), Vec3::new(0.45, front - 0.16, z + rise * 0.42));
            }
            for (yy, n) in [(front, -Vec3::Y), (d, Vec3::Y)] {
                let (l, r, top) = (Vec3::new(-hw, yy, z), Vec3::new(hw, yy, z), Vec3::new(0.0, yy, z + rise));
                if n.y < 0.0 {
                    b.tri(Surface::Plaster, l, top, r, n);
                } else {
                    b.tri(Surface::Plaster, r, top, l, n);
                }
            }
            if spec.timbered && !spec.stepped {
                let y = front - 0.05;
                b.boxa(Surface::Timber, Vec3::new(-0.1, y, z), Vec3::new(0.1, y + 0.06, z + rise - 0.1));
                b.boxa(Surface::Timber, Vec3::new(-hw * 0.55, y, z + rise * 0.42), Vec3::new(hw * 0.55, y + 0.06, z + rise * 0.42 + 0.18));
                for side in [-1.0f32, 1.0] {
                    let a = Vec3::new(side * hw * 0.85, y, z + 0.1);
                    let c = Vec3::new(side * 0.15, y, z + rise * 0.42);
                    b.boxr(Surface::Timber, (a + c) * 0.5 + Vec3::Y * 0.03, Vec3::new((c - a).length(), 0.06, 0.17), Quat::from_rotation_y(-((c.z - a.z) / (c.x - a.x)).atan()));
                }
            }
            // a small attic window in the gable
            if !spec.stepped {
            window(&mut b, Vec3::new(0.0, front, z + rise * 0.48), 0.7, 0.9, false, &mut seed);
            }
        }
        Roof::SideRidge => {
            let depth_span = d - front;
            let hd = depth_span / 2.0;
            let rise = hd * tan;
            let slope_len = (hd + over) / spec.pitch.to_radians().cos();
            let ymid = front + hd;
            for side in [-1.0f32, 1.0] {
                let ang = side * spec.pitch.to_radians();
                let mid = Vec3::new(0.0, ymid + side * (hd + over) / 2.0, z + rise - (hd + over) / 2.0 * tan + thick * 0.5);
                b.boxr(roofs, mid, Vec3::new(w + over * 1.2, slope_len, thick), Quat::from_rotation_x(-ang));
            }
            b.boxa(roofs, Vec3::new(-hw - over * 0.6, ymid - 0.16, z + rise - 0.02), Vec3::new(hw + over * 0.6, ymid + 0.16, z + rise + 0.2));
            for (xx, n) in [(-hw, -Vec3::X), (hw, Vec3::X)] {
                let (a, c, top) = (Vec3::new(xx, front, z), Vec3::new(xx, d, z), Vec3::new(xx, ymid, z + rise));
                if n.x < 0.0 {
                    b.tri(Surface::Plaster, c, top, a, n);
                } else {
                    b.tri(Surface::Plaster, a, top, c, n);
                }
            }
            // the eave board along the front
            b.boxa(Surface::Timber, Vec3::new(-hw - over * 0.6, front - over - 0.05, z - over * tan - 0.1), Vec3::new(hw + over * 0.6, front - over + 0.05, z - over * tan + 0.15));
            // dormers on the front slope
            for k in 0..spec.dormers {
                let x = -hw + w * (k as f32 + 0.5) / spec.dormers as f32;
                let dz = z + rise * 0.28;
                let dy = front + (dz - z) / tan;
                let (dw, dh, dd) = (1.4, 1.5, 1.6);
                b.boxa(Surface::Plaster, Vec3::new(x - dw / 2.0, dy - 0.2, dz), Vec3::new(x + dw / 2.0, dy + dd, dz + dh));
                window(&mut b, Vec3::new(x, dy - 0.2, dz + 0.25), 0.8, 0.95, false, &mut seed);
                let r2 = dw / 2.0 * tan;
                for side in [-1.0f32, 1.0] {
                    let ang = side * spec.pitch.to_radians();
                    let l = (dw / 2.0 + 0.2) / spec.pitch.to_radians().cos();
                    b.boxr(roofs, Vec3::new(x + side * (dw / 2.0 + 0.2) / 2.0, dy + dd / 2.0 - 0.1, dz + dh + r2 - (dw / 2.0 + 0.2) / 2.0 * tan + 0.06), Vec3::new(l, dd + 0.3, 0.1), Quat::from_rotation_y(ang));
                }
                b.tri(Surface::Plaster, Vec3::new(x - dw / 2.0, dy - 0.2, dz + dh), Vec3::new(x, dy - 0.2, dz + dh + r2), Vec3::new(x + dw / 2.0, dy - 0.2, dz + dh), -Vec3::Y);
            }
        }
    }
    // chimneys: brick stacks above the ridge, with a cap
    for k in 0..spec.chimneys {
        let x = (if k == 0 { 0.3 } else { -0.3 }) * w * (0.6 + rnd(&mut seed) * 0.4);
        let y = front + (d - front) * (0.3 + 0.4 * rnd(&mut seed));
        let top = spec.height() + 0.9 + rnd(&mut seed) * 0.6;
        b.boxa(Surface::Brick, Vec3::new(x - 0.4, y - 0.35, z), Vec3::new(x + 0.4, y + 0.35, top));
        b.boxa(Surface::Stone, Vec3::new(x - 0.5, y - 0.45, top), Vec3::new(x + 0.5, y + 0.45, top + 0.15));
        b.boxa(Surface::Brick, Vec3::new(x - 0.12, y - 0.12, top + 0.15), Vec3::new(x + 0.12, y + 0.12, top + 0.45));
    }
    Building { parts: b.parts }
}

/// A window on a front wall at y = `fy`: the glass set back, a frame with a cross, a sill, maybe shutters.
fn window(b: &mut Builder, at: Vec3, w: f32, h: f32, shutters: bool, seed: &mut u64) {
    let (x, fy, z) = (at.x, at.y, at.z);
    let t = 0.09;
    b.boxa(Surface::Glass, Vec3::new(x - w / 2.0, fy - 0.02, z), Vec3::new(x + w / 2.0, fy + 0.01, z + h));
    // the frame round it, standing out of the wall
    b.boxa(Surface::Frame, Vec3::new(x - w / 2.0 - t, fy - 0.1, z), Vec3::new(x - w / 2.0, fy + 0.01, z + h));
    b.boxa(Surface::Frame, Vec3::new(x + w / 2.0, fy - 0.1, z), Vec3::new(x + w / 2.0 + t, fy + 0.01, z + h));
    b.boxa(Surface::Frame, Vec3::new(x - w / 2.0 - t, fy - 0.12, z + h), Vec3::new(x + w / 2.0 + t, fy + 0.01, z + h + 0.13));
    // the cross: one upright, one bar
    b.boxa(Surface::Frame, Vec3::new(x - 0.03, fy - 0.06, z), Vec3::new(x + 0.03, fy + 0.0, z + h));
    b.boxa(Surface::Frame, Vec3::new(x - w / 2.0, fy - 0.06, z + h * 0.62), Vec3::new(x + w / 2.0, fy, z + h * 0.62 + 0.06));
    // the sill sticks out further
    b.boxa(Surface::Frame, Vec3::new(x - w / 2.0 - 0.15, fy - 0.2, z - 0.1), Vec3::new(x + w / 2.0 + 0.15, fy + 0.01, z));
    if shutters {
        let open = 0.12 + rnd(seed) * 0.08;
        for side in [-1.0f32, 1.0] {
            let sx = x + side * (w / 2.0 + t + w / 4.0 + 0.02);
            b.boxa(Surface::Shutter, Vec3::new(sx - w / 4.0, fy - open, z), Vec3::new(sx + w / 4.0, fy - open + 0.05, z + h));
        }
    }
}

/// A plainer window on a side wall at x = `x` (facing `side`).
fn side_window(b: &mut Builder, at: Vec3, side: f32, w: f32, h: f32) {
    let (x, y, z) = (at.x, at.y, at.z);
    let o = side * 0.02;
    b.boxa(Surface::Glass, Vec3::new(x.min(x + o), y - w / 2.0, z), Vec3::new(x.max(x + o), y + w / 2.0, z + h));
    let f = |b: &mut Builder, y0: f32, y1: f32, z0: f32, z1: f32, out: f32| {
        b.boxa(Surface::Frame, Vec3::new(x.min(x + side * out), y0, z0), Vec3::new(x.max(x + side * out), y1, z1));
    };
    f(b, y - w / 2.0 - 0.08, y - w / 2.0, z, z + h, 0.09);
    f(b, y + w / 2.0, y + w / 2.0 + 0.08, z, z + h, 0.09);
    f(b, y - w / 2.0 - 0.08, y + w / 2.0 + 0.08, z + h, z + h + 0.12, 0.1);
    f(b, y - w / 2.0 - 0.14, y + w / 2.0 + 0.14, z - 0.09, z, 0.18);
}

/// Dark timber framing over a front wall's floor: posts between the windows, a rail under them, braces.
fn timber_front(b: &mut Builder, fy: f32, z: f32, w: f32, fh: f32, n: i32, beam: f32, seed: &mut u64) {
    let hw = w / 2.0;
    let y = fy - 0.05;
    b.boxa(Surface::Timber, Vec3::new(-hw - 0.02, y, z + fh - 0.16), Vec3::new(hw + 0.02, y + 0.06, z + fh));
    b.boxa(Surface::Timber, Vec3::new(-hw, y, z + 0.62), Vec3::new(hw, y + 0.06, z + 0.62 + beam * 0.8));
    for k in 0..=n {
        let x = -hw + w * k as f32 / n as f32;
        let x = x.clamp(-hw + beam / 2.0, hw - beam / 2.0);
        b.boxa(Surface::Timber, Vec3::new(x - beam / 2.0, y, z), Vec3::new(x + beam / 2.0, y + 0.06, z + fh));
        // braces down from each post (the curved "man" figure is drawn as two straight ones)
        if k < n && rnd(seed) < 0.7 {
            let x1 = -hw + w * (k as f32 + 0.5) / n as f32 - 0.62;
            let a = Vec3::new(x + beam / 2.0, y + 0.03, z + 0.62);
            let c = Vec3::new(x1, y + 0.03, z + 0.1);
            let len = (c - a).length();
            if x1 > a.x + 0.15 {
                b.boxr(Surface::Timber, (a + c) * 0.5, Vec3::new(len, 0.06, 0.15), Quat::from_rotation_y(((a.z - c.z) / (c.x - a.x)).atan()));
            }
        }
    }
}

/// Timber over a side wall's floor: corner and middle posts, the top plate, a rail.
fn timber_side(b: &mut Builder, x: f32, front: f32, d: f32, z: f32, fh: f32, beam: f32) {
    let o = x.signum() * 0.05;
    let (x0, x1) = (x.min(x + o), x.max(x + o));
    b.boxa(Surface::Timber, Vec3::new(x0, front, z + fh - 0.16), Vec3::new(x1, d, z + fh));
    b.boxa(Surface::Timber, Vec3::new(x0, front, z + 0.62), Vec3::new(x1, d, z + 0.62 + beam * 0.8));
    let posts = ((d - front) / 1.8) as i32;
    for k in 0..=posts {
        let y = (front + (d - front) * k as f32 / posts as f32).clamp(front + beam / 2.0, d - beam / 2.0);
        b.boxa(Surface::Timber, Vec3::new(x0, y - beam / 2.0, z), Vec3::new(x1, y + beam / 2.0, z + fh));
    }
}

// ---------------------------------------------------------------- the painted pictures

fn hash2(x: i32, y: i32, k: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(374761393) ^ (y as u32).wrapping_mul(668265263) ^ k.wrapping_mul(2246822519);
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    ((h ^ (h >> 16)) & 0xffff) as f32 / 65535.0
}

/// Smooth value noise that repeats every `period` cells (0 to 1).
fn noise(u: f32, v: f32, period: i32, k: u32) -> f32 {
    let (x, y) = (u * period as f32, v * period as f32);
    let (xi, yi) = (x.floor() as i32, y.floor() as i32);
    let (fx, fy) = (x - xi as f32, y - yi as f32);
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let at = |a: i32, b: i32| hash2(a.rem_euclid(period), b.rem_euclid(period), k);
    let top = at(xi, yi) + (at(xi + 1, yi) - at(xi, yi)) * sx;
    let bot = at(xi, yi + 1) + (at(xi + 1, yi + 1) - at(xi, yi + 1)) * sx;
    top + (bot - top) * sy
}

/// Like `noise`, with its own number of cells across (pu) and down (pv), so stretched grain still repeats seamlessly.
fn noise2(u: f32, v: f32, pu: i32, pv: i32, k: u32) -> f32 {
    let (x, y) = (u * pu as f32, v * pv as f32);
    let (xi, yi) = (x.floor() as i32, y.floor() as i32);
    let (fx, fy) = (x - xi as f32, y - yi as f32);
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let at = |a: i32, b: i32| hash2(a.rem_euclid(pu), b.rem_euclid(pv), k);
    let top = at(xi, yi) + (at(xi + 1, yi) - at(xi, yi)) * sx;
    let bot = at(xi, yi + 1) + (at(xi + 1, yi + 1) - at(xi, yi + 1)) * sx;
    top + (bot - top) * sy
}

fn fbm(u: f32, v: f32, k: u32) -> f32 {
    noise(u, v, 4, k) * 0.5 + noise(u, v, 8, k + 1) * 0.25 + noise(u, v, 16, k + 2) * 0.15 + noise(u, v, 32, k + 3) * 0.1
}

/// Every surface's picture (RGBA, sRGB), painted once at `size` pixels square; it repeats seamlessly.
pub struct Pictures {
    pub size: u32,
    pub pictures: Vec<(Surface, Vec<u8>)>,
}

impl Pictures {
    pub fn make(size: u32) -> Pictures {
        let pictures = Surface::ALL.iter().map(|&s| (s, paint(s, size))).collect();
        Pictures { size, pictures }
    }
}

fn paint(s: Surface, n: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((n * n * 4) as usize);
    for y in 0..n {
        for x in 0..n {
            let (u, v) = (x as f32 / n as f32, y as f32 / n as f32);
            let c = colour(s, u, v);
            out.extend_from_slice(&[(c[0].clamp(0.0, 1.0) * 255.0) as u8, (c[1].clamp(0.0, 1.0) * 255.0) as u8, (c[2].clamp(0.0, 1.0) * 255.0) as u8, 255]);
        }
    }
    out
}

fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

fn colour(s: Surface, u: f32, v: f32) -> [f32; 3] {
    match s {
        Surface::Plaster => {
            // warm off-white lime plaster: big soft patches, brush strokes, a faint grain
            let base = [0.90, 0.88, 0.83];
            let patch = fbm(u, v, 11);
            let stroke = noise(u * 0.5, v * 6.0, 16, 12) * 0.5 + noise(u, v * 3.0, 32, 13) * 0.5;
            let grain = hash2((u * 1024.0) as i32, (v * 1024.0) as i32, 14);
            let k = 0.93 + (patch - 0.5) * 0.12 + (stroke - 0.5) * 0.05 + (grain - 0.5) * 0.025;
            let warm = (noise(u, v, 4, 15) - 0.5) * 0.04;
            [base[0] * k + warm, base[1] * k, base[2] * k - warm]
        }
        Surface::Timber => {
            // dark oak: grain streaks along the beam, darker knots
            // (stretched noise with its own periods, so the grain meets itself at the picture's edges)
            let streak = noise2(u, v, 2, 24, 21) * 0.55 + noise2(u, v, 4, 64, 22) * 0.3 + noise2(u, v, 3, 160, 24) * 0.15;
            // a few soft, small, dark knots instead of hard rings
            let kn = noise2(u, v, 5, 7, 23);
            let knot = ((kn - 0.80) / 0.12).clamp(0.0, 1.0);
            let knot = knot * knot * (3.0 - 2.0 * knot);
            let k = 0.86 + (streak - 0.5) * 0.32 - knot * 0.18;
            [0.30 * k, 0.21 * k, 0.15 * k]
        }
        Surface::Stone => {
            // dressed stone blocks, 0.5 m high, staggered, pale grey-beige with mortar
            let rows = 4.0;
            let r = (v * rows).floor();
            let off = if r as i32 % 2 == 0 { 0.0 } else { 0.5 };
            let cols = 2.0 + (hash2(r as i32, 0, 31) * 1.5).floor();
            let cu = (u * cols + off).fract();
            let cv = (v * rows).fract();
            let id = hash2((u * cols + off).floor() as i32, r as i32, 32);
            let mortar = cu < 0.025 || cv < 0.05;
            let edge = (cu.min(1.0 - cu) * 20.0).min(cv.min(1.0 - cv) * 12.0).min(1.0);
            if mortar {
                return [0.55, 0.53, 0.50];
            }
            let k = 0.78 + id * 0.12 + (fbm(u, v, 33) - 0.5) * 0.14 - (1.0 - edge) * 0.08;
            [0.80 * k, 0.77 * k, 0.72 * k]
        }
        Surface::Terracotta | Surface::Slate => {
            // overlapping rows down the slope (v), each tile's lower edge shadowed; tiles staggered row by row
            let rows = 5.0;
            let r = (v * rows).floor();
            let rv = (v * rows).fract();
            let per = if s == Surface::Slate { 4.0 } else { 6.0 };
            let off = if r as i32 % 2 == 0 { 0.0 } else { 0.5 };
            let cu = (u * per + off).fract();
            let id = hash2((u * per + off).floor() as i32, r as i32, 41);
            let lip = (1.0 - rv).powf(0.6);
            let gap = if cu < 0.04 { 0.7 } else { 1.0 };
            let curve = if s == Surface::Terracotta { 0.92 + 0.08 * (cu * std::f32::consts::PI).sin() } else { 1.0 };
            let weather = (fbm(u, v, 42) - 0.5) * 0.2;
            let k = (0.72 + 0.28 * lip) * gap * curve * (0.9 + id * 0.18) + weather;
            let base = if s == Surface::Terracotta { mix3([0.64, 0.36, 0.25], [0.52, 0.32, 0.26], id) } else { mix3([0.34, 0.36, 0.41], [0.29, 0.31, 0.36], id) };
            [base[0] * k, base[1] * k, base[2] * k]
        }
        Surface::Brick => {
            let rows = 13.0;
            let r = (v * rows).floor();
            let off = if r as i32 % 2 == 0 { 0.0 } else { 0.5 };
            let cu = (u * 4.0 + off).fract();
            let cv = (v * rows).fract();
            if cu < 0.04 || cv < 0.12 {
                return [0.62, 0.60, 0.56];
            }
            let id = hash2((u * 4.0 + off).floor() as i32, r as i32, 51);
            let k = 0.8 + id * 0.25 + (fbm(u, v, 52) - 0.5) * 0.1;
            [0.56 * k, 0.32 * k, 0.26 * k]
        }
        Surface::Frame => {
            let k = 0.95 + (noise(u * 0.5, v * 20.0, 8, 61) - 0.5) * 0.06;
            [0.93 * k, 0.92 * k, 0.88 * k]
        }
        Surface::Glass => {
            // dark panes with a pale sky reflection across the top
            let sky = (1.0 - v).powf(3.0) * 0.25;
            [0.16 + sky, 0.20 + sky, 0.26 + sky * 1.1]
        }
        Surface::Awning => {
            // canvas in wide stripes (white and the awning's colour), a little faded
            let stripe = ((u * 8.0).floor() as i32) % 2 == 0;
            let weave = 0.96 + (hash2((u * 512.0) as i32, (v * 512.0) as i32, 81) - 0.5) * 0.05;
            let fade = 0.94 + (fbm(u, v, 82) - 0.5) * 0.08;
            let k = weave * fade;
            if stripe { [0.95 * k, 0.94 * k, 0.90 * k] } else { [0.55 * k, 0.55 * k, 0.55 * k] }
        }
        Surface::LitGlass => {
            // small diamond panes in dark lead, each its own shade of candlelight
            let n = 6.0;
            let (a, c) = (u * n + v * n, u * n - v * n);
            let (fa, fc) = (a.rem_euclid(1.0), c.rem_euclid(1.0));
            if fa < 0.11 || fc < 0.11 {
                return [0.24, 0.12, 0.05];
            }
            let id = hash2((a.floor() as i32).rem_euclid(n as i32 * 2), (c.floor() as i32).rem_euclid(n as i32 * 2), 91);
            let soft = 0.90 + (fbm(u, v, 92) - 0.5) * 0.35;
            let c = if id < 0.6 { mix3([1.0, 0.84, 0.52], [1.0, 0.92, 0.70], id / 0.6) } else { mix3([1.0, 0.72, 0.38], [1.0, 0.82, 0.50], (id - 0.6) / 0.4) };
            [c[0] * soft, c[1] * soft, c[2] * soft]
        }
        Surface::Gold => {
            // beaten gold: soft bright and deep patches
            let k = 0.88 + (fbm(u, v, 95) - 0.5) * 0.5 + (noise(u, v, 32, 96) - 0.5) * 0.08;
            [0.98 * k, 0.76 * k, 0.30 * k]
        }
        Surface::Banner => {
            // a banner three times as tall as wide: a gold hem, a thin gold line inside it, the star
            let u = (u * 3.0).fract();
            let gold = |k: f32| [0.93 * k, 0.70 * k, 0.27 * k];
            let weave = 0.97 + (hash2((u * 700.0) as i32, (v * 1400.0) as i32, 101) - 0.5) * 0.06;
            let edge = u.min(1.0 - u).min(v * 3.0).min((1.0 - v) * 3.0);
            if edge < 0.075 || (edge > 0.115 && edge < 0.135) {
                return gold(weave);
            }
            let (x, y) = (u - 0.5, (v - 0.40) * 3.0);
            let rad = (x * x + y * y).sqrt();
            let star = |r1: f32, r0: f32| {
                // how far out the star's edge is in this direction: points at every eighth of a turn
                let step = std::f32::consts::FRAC_PI_4;
                let t = (y.atan2(x).rem_euclid(step) - step / 2.0).abs() / (step / 2.0);
                // (straight sides from a point to the notch beside it)
                let half = step / 2.0;
                let a = (1.0 - t) * half;
                r1 * r0 * half.sin() / (r1 * a.sin() + r0 * (half - a).sin())
            };
            if rad < star(0.30, 0.155) && !(rad > 0.085 && rad < 0.105) {
                return gold(weave * 1.03);
            }
            let ring = (rad - 0.355).abs() < 0.012;
            if ring {
                return gold(weave);
            }
            let k = weave * (0.94 + (fbm(u, v, 102) - 0.5) * 0.16);
            [0.70 * k, 0.09 * k, 0.11 * k]
        }
        Surface::Iron => {
            let k = 0.85 + (fbm(u, v, 105) - 0.5) * 0.5;
            [0.13 * k, 0.125 * k, 0.14 * k]
        }
        Surface::Leaf => {
            let k = 0.80 + noise(u, v, 9, 71) * 0.30 + noise(u, v, 40, 72) * 0.10;
            mix3([0.20, 0.40, 0.14], [0.36, 0.56, 0.20], noise(u, v, 5, 73)).map(|c| c * k)
        }
        Surface::Bloom => {
            let k = 0.90 + noise(u, v, 14, 74) * 0.16;
            [[0.86, 0.16, 0.18], [0.95, 0.50, 0.62], [0.97, 0.78, 0.24], [0.56, 0.40, 0.84]][((u.rem_euclid(1.0) * 4.0) as usize).min(3)].map(|c: f32| c * k)
        }
        Surface::Thatch => {
            // straw combed down the slope in thick courses, each one's cut edge dark under it
            let course = (v * 4.0).fract();
            let straw = noise2(u, v, 96, 5, 75) * 0.5 + noise2(u, v, 40, 3, 76) * 0.5;
            let edge = if course > 0.90 { 0.62 + (1.0 - course) * 2.0 } else { 1.0 };
            let k = (0.72 + straw * 0.44 + (1.0 - course) * 0.06) * edge;
            mix3([0.70, 0.54, 0.28], [0.80, 0.66, 0.38], noise(u, v, 4, 77)).map(|c| c * k)
        }
        Surface::Snow => {
            let k = 0.95 + (fbm(u, v, 78) - 0.5) * 0.10;
            [0.93 * k, 0.95 * k, 0.99 * k]
        }
        Surface::Rock => {
            // broad patches of a few flat tones with firm edges, strokes across them, dark cracks lit along one lip
            let tau = std::f32::consts::TAU;
            let (wu, wv) = (u + (fbm(u, v, 121) - 0.5) * 0.16, v + (fbm(u, v, 122) - 0.5) * 0.16);
            let tone = noise2(wu, wv, 5, 7, 123) * 0.6 + noise2(wu, wv, 11, 16, 124) * 0.4;
            let steps = [0.34f32, 0.47, 0.60];
            let soft = |x: f32, e: f32| ((x - e) / 0.022 + 0.5).clamp(0.0, 1.0);
            let level = steps.iter().map(|e| soft(tone, *e)).sum::<f32>() / 3.0;
            let mut c = mix3([0.485, 0.465, 0.50], [0.66, 0.63, 0.595], level);
            // (strokes run along the beds of the stone, a little downhill)
            let stroke = noise2(wu + wv * 1.0, wv, 6, 58, 125) - 0.5;
            let bed = ((wv * 6.0 + wu) * tau).sin() * 0.5 + 0.5;
            // cracks: where a slow noise crosses its middle, some of the way
            let line = |salt: u32, a: i32, b: i32, w: f32| { let d = noise2(wu, wv, a, b, salt) - 0.5; (d.abs() < w, d > 0.0 && d < w * 3.2) };
            let on = fbm(u, v, 128) > 0.52;
            let (dark, lip) = line(126, 4, 9, 0.010);
            let (thin, _) = line(127, 13, 9, 0.012);
            if dark && on { c = [0.23, 0.22, 0.28]; } else if lip && on { c = mix3(c, [0.80, 0.77, 0.72], 0.55); }
            if thin && !on { c = mix3(c, [0.28, 0.27, 0.33], 0.6); }
            let k = 1.0 + stroke * 0.16 - bed.powi(6) * 0.09;
            [c[0] * k, c[1] * k, c[2] * k]
        }
        Surface::PaleStone => {
            // cut blocks 0.5 m high in courses, warm white: each its own tint (cream, rose, grey, honey), fine joints,
            // softly lit upper edges, long pale weather streaks over the whole
            let rows = 12.0;
            let r = (v * rows).floor();
            let cols = 6.0 + (hash2(r as i32, 0, 111) * 2.99).floor();
            let off = hash2(r as i32, 1, 112);
            let cu = (u * cols + off).rem_euclid(1.0);
            let cv = (v * rows).rem_euclid(1.0);
            let col = ((u * cols + off).floor() as i32).rem_euclid(cols as i32);
            let id = hash2(col, r as i32, 113);
            let tone = hash2(col, r as i32, 114);
            let (dx, dy) = (cu.min(1.0 - cu) / cols * 6.0, cv.min(1.0 - cv) / rows * 6.0);
            let wob = (noise(u, v, 64, 115) - 0.5) * 0.010;
            let d = dx.min(dy) + wob;
            if d < 0.012 {
                return [0.70, 0.64, 0.57];
            }
            let tint = if tone < 0.50 { [0.97, 0.93, 0.86] } else if tone < 0.68 { [0.97, 0.90, 0.80] } else if tone < 0.82 { [0.95, 0.93, 0.89] } else if tone < 0.94 { [0.96, 0.89, 0.84] } else { [0.94, 0.87, 0.77] };
            let lit = if cv < 0.12 { 0.035 } else if cv > 0.88 { -0.05 } else { 0.0 };
            let k = 0.93 + id * 0.09 + (fbm(u, v, 116) - 0.5) * 0.14 + (noise2(u, v, 24, 3, 117) - 0.5) * 0.06 + lit + (noise(u, v, 48, 118) - 0.5) * 0.05;
            [tint[0] * k, tint[1] * k, tint[2] * k]
        }
        Surface::Door | Surface::Shutter => {
            // vertical planks with dark gaps and grain
            let planks = 6.0;
            let pu = (u * planks).fract();
            if pu < 0.04 {
                return if s == Surface::Door { [0.16, 0.11, 0.08] } else { [0.35, 0.35, 0.35] };
            }
            let id = hash2((u * planks).floor() as i32, 0, 71);
            let grain = noise(u * 2.0, v * 30.0, 8, 72) - 0.5;
            let k = 0.85 + id * 0.15 + grain * 0.2;
            if s == Surface::Door {
                [0.42 * k, 0.28 * k, 0.18 * k]
            } else {
                // shutters are painted: near white here, tinted by their material
                [0.86 * k, 0.86 * k, 0.86 * k]
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn houses_are_whole_and_in_range() {
        for seed in 0..50 {
            let spec = HouseSpec::random(seed);
            let h = spec.height();
            // 20 to 30 ft wide, two to four storeys, under about 75 ft to the ridge
            assert!(spec.width >= 6.0 && spec.width <= 9.1, "width {}", spec.width);
            assert!(h > 7.0 && h < 23.0, "height {h}");
            let b = house(&spec);
            let surfaces: Vec<Surface> = b.parts.iter().map(|(s, _)| *s).collect();
            for need in [Surface::Plaster, Surface::Glass, Surface::Frame, Surface::Door, Surface::Brick] {
                assert!(surfaces.contains(&need), "seed {seed} has no {need:?}");
            }
            for (_, m) in &b.parts {
                assert!(m.indices.len() % 3 == 0 && m.indices.iter().all(|&i| (i as usize) < m.vertices.len()));
                assert!(m.vertices.iter().all(|v| v.pos.iter().all(|c| c.is_finite())));
            }
        }
    }

    #[test]
    fn the_city_gate_is_whole() {
        let g = city_gate(3);
        for (_, m) in &g.parts {
            assert!(!m.indices.is_empty());
            assert!(m.indices.iter().all(|&i| (i as usize) < m.vertices.len()));
            assert!(m.vertices.iter().all(|v| v.pos.iter().all(|c| c.is_finite() && c.abs() < 80.0)));
        }
    }

    #[test]
    fn pictures_repeat_without_a_seam() {
        // the left and right edges (and top and bottom) of each picture nearly match, so walls show no seams
        for s in [Surface::Plaster, Surface::Timber, Surface::Terracotta] {
            let a = colour(s, 0.0, 0.37);
            let b = colour(s, 0.99999, 0.37);
            let d: f32 = (0..3).map(|i| (a[i] - b[i]).abs()).sum();
            assert!(d < 0.08, "{s:?} seam {d}");
        }
    }

    /// From the street, looking up under a round roof's eaves, there's wood, not sky (the elves' houses, Dec 22 2026).
    #[test]
    fn a_round_roof_is_closed_underneath() {
        let mut b = Builder::new();
        b.cone(Surface::Slate, Vec3::new(1.0, 2.0, 5.0), 3.0, 6.0, 12);
        let b = b.finish();
        let down: f32 = b.parts.iter().flat_map(|(_, m)| m.indices.chunks(3).map(move |t| { let [a, b, c] = [t[0], t[1], t[2]].map(|i| Vec3::from(m.vertices[i as usize].pos)); -(b - a).cross(c - a).z / 2.0 })).filter(|a| *a > 0.0).sum();
        assert!(down > 0.93 * std::f32::consts::PI * 9.0 * 0.95, "{down} of {}", std::f32::consts::PI * 9.0);
    }
}

#[cfg(test)]
mod flames {
    use super::*;
    #[test]
    fn a_flame_burns_and_a_window_stays() {
        let mut m = MeshData::default();
        let v = |p: Vec3| Vertex { pos: p.into(), normal: [0.0, 0.0, 1.0], uv: [0.1, 0.0] };
        for k in 0..6 {
            let at = |i: i32| { let a = i as f32 / 6.0 * std::f32::consts::TAU; Vec3::new(5.0 + a.cos() * 0.4, a.sin() * 0.4, 1.0) };
            let n = m.vertices.len() as u32;
            m.vertices.extend([v(at(k)), v(at((k + 1) % 6)), v(Vec3::new(5.0, 0.0, 3.0))]);
            m.indices.extend([n, n + 1, n + 2]);
        }
        let n = m.vertices.len() as u32;
        m.vertices.extend([v(Vec3::ZERO), v(Vec3::X), v(Vec3::new(1.0, 0.0, 2.0)), v(Vec3::new(0.0, 0.0, 2.0))]);
        m.indices.extend([n, n + 1, n + 2, n, n + 2, n + 3]);
        let f = take_flames(&mut m);
        assert_eq!(f.len(), 1);
        assert!((f[0].0 - Vec3::new(5.0, 0.0, 1.0)).length() < 0.05 && (f[0].2 - 2.0).abs() < 0.01);
        assert_eq!(m.indices.len(), 6);
    }
}
