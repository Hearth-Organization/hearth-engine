//! Monsters, every form of them (a game's `data/monsters.json`): each is sculpted from its kind of body, its line and how
//! far it's grown, painted on its own skin (stripes, spots, scales, glowing marks), boned, and given a way of standing and
//! moving that repeats without a seam, so any number of them can live in the world (`hearth_render::crowd`).
//!
//! A body is soft lumps melted together (hard parts: eyes, teeth, horns, blades, are set on it). It faces -Y and stands
//! on z = 0. Every design here is our own.

mod folk;
mod kinds;
pub mod art;
pub mod kin;
mod paint;
mod person;
mod small;

pub use person::{Like, person, wings};

use glam::{Mat4, Quat, UVec3, Vec2, Vec3, vec3};
use hearth_render::{BakedFrames, MeshData, Vertex};
use paint::Paint;
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// One form, as the game's list has it.
#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(default)]
pub struct Form {
    pub id: String,
    pub name: String,
    pub family: String,
    pub track: String,
    pub stage: u32,
    pub body: String,
    pub size_ft: f32,
}

/// A monster ready to draw: one mesh, its painted skin, what of it glows, and how it moves.
pub struct Monster {
    pub mesh: MeshData,
    /// Its pictures: colours and glow, `side` across each way (rgba).
    pub skin: Vec<u8>,
    pub glow: Vec<u8>,
    pub side: u32,
    /// "stand" and "walk", at `BAKE_FPS`.
    pub moves: BakedFrames,
    /// How far it goes in one round of its walk (metres), and how fast it likes to go (metres a second).
    pub stride: f32,
    pub pace: f32,
    /// How tall, and how far round it reaches (metres).
    pub tall: f32,
    pub round: f32,
    /// Its other moves, by name (`gallop`, `prowl`, `bite`, `claw`, `flinch`, `fall`): which clip, and how fast it goes in it.
    pub acts: Vec<(String, usize, f32)>,
}

impl Monster {
    pub fn act(&self, name: &str) -> Option<(usize, f32)> {
        self.acts.iter().find(|a| a.0 == name).map(|a| (a.1, a.2))
    }
}

// hues: places in a form's palette
const MAIN: usize = 0;
const PALE: usize = 1;
const DARK: usize = 2;
const ACCENT: usize = 3;
const BONE: usize = 4;
const WHITE: usize = 5;
const IRIS: usize = 6;
const BLACK: usize = 7;
const GLOW: usize = 8;
const METAL: usize = 9;
const CLOTH: usize = 10;
const LEAF: usize = 11;

const X: Vec3 = Vec3::X;
const Y: Vec3 = Vec3::Y;
const Z: Vec3 = Vec3::Z;

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

struct Dice(u64);
impl Dice {
    fn new(s: &str) -> Dice {
        Dice(s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)) | 1)
    }
    fn unit(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / 16_777_216.0
    }
    fn from(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.unit()
    }
}

/// How a bone sways: this way, so much standing, so much walking, from a phase (of a turn), so many times in a round.
type Sway = (Vec3, f32, f32, f32, f32);

struct Bone {
    parent: Option<usize>,
    at: Vec3,
    /// How it's held always (a jaw a little open).
    held: Quat,
    turns: Vec<Sway>,
    slides: Vec<Sway>,
    swells: Vec<Sway>,
    /// Folds one way only while walking (knees, elbows): axis, how far, from what phase.
    folds: Vec<(Vec3, f32, f32)>,
}

/// A soft lump: a ball stretched from `a` to `b`.
struct Lump {
    a: Vec3,
    b: Vec3,
    ra: f32,
    rb: f32,
    bone: usize,
    hue: usize,
    /// How far it melts into what it touches.
    melt: f32,
}

struct Hard {
    pos: Vec<Vec3>,
    normal: Vec<Vec3>,
    tris: Vec<[u32; 3]>,
    hue: usize,
    bone: usize,
}

#[derive(Default)]
struct Body {
    bones: Vec<Bone>,
    lumps: Vec<Lump>,
    hard: Vec<Hard>,
    melt: f32,
    /// How far it goes in a round of its walk, against its length.
    stride: f32,
    /// How long a round takes, standing and walking (seconds, for one a metre long).
    beat: (f32, f32),
}

impl Body {
    fn bone(&mut self, parent: Option<usize>, at: Vec3) -> usize {
        self.bones.push(Bone { parent, at, held: Quat::IDENTITY, turns: Vec::new(), slides: Vec::new(), swells: Vec::new(), folds: Vec::new() });
        self.bones.len() - 1
    }
    fn hold(&mut self, k: usize, axis: Vec3, angle: f32) {
        self.bones[k].held = Quat::from_axis_angle(axis, angle);
    }
    fn turn(&mut self, k: usize, axis: Vec3, stand: f32, walk: f32, phase: f32, times: f32) {
        self.bones[k].turns.push((axis, stand, walk, phase, times));
    }
    fn slide(&mut self, k: usize, way: Vec3, stand: f32, walk: f32, phase: f32, times: f32) {
        self.bones[k].slides.push((way, stand, walk, phase, times));
    }
    fn swell(&mut self, k: usize, way: Vec3, stand: f32, walk: f32, phase: f32, times: f32) {
        self.bones[k].swells.push((way, stand, walk, phase, times));
    }
    fn fold(&mut self, k: usize, axis: Vec3, far: f32, phase: f32) {
        self.bones[k].folds.push((axis, far, phase));
    }
    fn lump(&mut self, bone: usize, hue: usize, a: Vec3, ra: f32, b: Vec3, rb: f32) {
        let melt = self.melt;
        self.lumps.push(Lump { a, b, ra, rb, bone, hue, melt });
    }
    fn ball(&mut self, bone: usize, hue: usize, c: Vec3, r: f32) {
        self.lump(bone, hue, c, r, c, r);
    }
    /// Bones along a line, each hanging from the last, with flesh between.
    fn limb(&mut self, parent: usize, hue: usize, line: &[(Vec3, f32)]) -> Vec<usize> {
        let mut out = Vec::new();
        let mut up = parent;
        for (k, (p, r)) in line.iter().enumerate() {
            let b = self.bone(Some(up), *p);
            if let Some((q, s)) = line.get(k + 1) {
                self.lump(b, hue, *p, *r, *q, *s);
            }
            out.push(b);
            up = b;
        }
        out
    }

    // ---- hard parts
    /// A sheet of `rows` by `cols`; it faces where (along the columns) x (along the rows) points.
    fn grid(&mut self, bone: usize, hue: usize, rows: usize, cols: usize, at: &dyn Fn(f32, f32) -> Vec3) {
        let mut h = Hard { pos: Vec::new(), normal: Vec::new(), tris: Vec::new(), hue, bone };
        for i in 0..=rows {
            for j in 0..=cols {
                h.pos.push(at(i as f32 / rows as f32, j as f32 / cols as f32));
            }
        }
        let w = cols as u32 + 1;
        for i in 0..rows as u32 {
            for j in 0..cols as u32 {
                let k = i * w + j;
                h.tris.extend([[k, k + 1, k + w], [k + 1, k + w + 1, k + w]]);
            }
        }
        h.normal = vec![Vec3::ZERO; h.pos.len()];
        for t in &h.tris {
            let [a, b, c] = t.map(|i| h.pos[i as usize]);
            let n = (b - a).cross(c - a);
            t.iter().for_each(|i| h.normal[*i as usize] += n);
        }
        h.normal.iter_mut().for_each(|n| *n = n.normalize_or(Vec3::Z));
        self.hard.push(h);
    }
    fn egg(&mut self, bone: usize, hue: usize, c: Vec3, r: Vec3, turn: Quat) {
        self.grid(bone, hue, 9, 14, &|i, j| {
            let (v, u) = (i * PI, -j * TAU);
            c + turn * (vec3(v.sin() * u.cos(), v.sin() * u.sin(), v.cos()) * r)
        });
    }
    /// A horn, a claw, a fang: from `a` along a bend to a point.
    fn horn(&mut self, bone: usize, hue: usize, a: Vec3, mid: Vec3, tip: Vec3, r: f32) {
        let at = |t: f32| a * (1.0 - t) * (1.0 - t) + mid * 2.0 * t * (1.0 - t) + tip * t * t;
        let side = (tip - a).normalize_or(Z).any_orthonormal_vector();
        self.grid(bone, hue, 8, 8, &|i, j| {
            let way = (at((i + 0.05).min(1.0)) - at((i - 0.05).max(0.0))).normalize_or(Vec3::Z);
            let u = (side - way * side.dot(way)).normalize_or(Vec3::X);
            let v = way.cross(u);
            let q = r * (1.0 - i).powf(0.85) + 0.0005;
            at(i) + (u * (j * TAU).cos() + v * (j * TAU).sin()) * q
        });
    }
    /// A round bar.
    fn bar(&mut self, bone: usize, hue: usize, a: Vec3, c: Vec3, r: f32) {
        let way = (c - a).normalize_or(Z);
        let side = way.any_orthonormal_vector();
        let v = way.cross(side);
        self.grid(bone, hue, 3, 8, &|i, j| a.lerp(c, i) + (side * (j * TAU).cos() + v * (j * TAU).sin()) * r);
    }
    /// A flat thing seen from both sides, a little thick: a wing's skin, a petal, a fin.
    fn sheet(&mut self, bone: usize, hue: usize, rows: usize, cols: usize, thick: f32, at: &dyn Fn(f32, f32) -> Vec3) {
        let (a, b, c) = (at(0.5, 0.45), at(0.55, 0.45), at(0.5, 0.55));
        let n = (b - a).cross(c - a).normalize_or(Vec3::Z) * thick;
        self.grid(bone, hue, rows, cols, &|i, j| at(i, 1.0 - j) + n);
        self.grid(bone, hue, rows, cols, &|i, j| at(i, j) - n);
    }
    fn boxy(&mut self, bone: usize, hue: usize, lo: Vec3, hi: Vec3) {
        let s = hi - lo;
        for (o, u, v) in [(lo, Y, X), (vec3(lo.x, lo.y, hi.z), X, Y), (lo, X, Z), (vec3(lo.x, hi.y, lo.z), Z, X), (lo, Z, Y), (vec3(hi.x, lo.y, lo.z), Y, Z)] {
            self.grid(bone, hue, 1, 1, &|i, j| o + u * s.dot(u) * j + v * s.dot(v) * i);
        }
    }
    fn eye(&mut self, bone: usize, c: Vec3, r: f32, look: Vec3, slit: bool) {
        let look = look.normalize();
        let turn = Quat::from_rotation_arc(Vec3::Z, look);
        self.egg(bone, WHITE, c, Vec3::splat(r), turn);
        self.egg(bone, IRIS, c + look * r * 0.42, vec3(r * 0.74, r * 0.74, r * 0.66), turn);
        let up = turn.inverse() * Vec3::Z;
        let roll = Quat::from_rotation_z(up.y.atan2(up.x));
        self.egg(bone, BLACK, c + look * r * 0.66, vec3(r * 0.52, if slit { r * 0.16 } else { r * 0.36 }, r * 0.46), turn * roll);
        // the light in it
        let side = (Vec3::Z - look * look.z).normalize_or(Vec3::X);
        self.egg(bone, WHITE, c + look * r * 1.0 + side * r * 0.34, Vec3::splat(r * 0.18), turn);
    }
    /// A beast's eyes: a dark rim, a big bright iris set flat into the face.
    fn gems(&mut self, bone: usize, c: Vec3, apart: f32, r: f32, slit: bool) {
        for s in [-1.0f32, 1.0] {
            let look = vec3(0.62 * s, -1.0, 0.12).normalize();
            let c = c + X * apart * s;
            let turn = Quat::from_rotation_arc(Z, look);
            let up = turn.inverse() * Z;
            // (tilted: the outer corner higher)
            let roll = Quat::from_rotation_z(up.y.atan2(up.x) + 0.30 * s);
            self.egg(bone, BLACK, c, vec3(r * 1.02, r * 1.30, r * 0.42), turn * roll);
            self.egg(bone, IRIS, c + look * r * 0.10, vec3(r * 0.84, r * 1.02, r * 0.42), turn * roll);
            self.egg(bone, BLACK, c + look * r * 0.18, vec3(r * 0.66, if slit { r * 0.17 } else { r * 0.44 }, r * 0.42), turn * roll);
            let side = (Z - look * look.z).normalize_or(X);
            self.egg(bone, WHITE, c + look * r * 0.52 + side * r * 0.38 - X * r * 0.2, Vec3::splat(r * 0.20), turn);
        }
    }
    /// Two eyes on a face at `c`, `apart` from the middle, looking ahead and a little out.
    fn eyes(&mut self, bone: usize, c: Vec3, apart: f32, r: f32, slit: bool) {
        for s in [-1.0f32, 1.0] {
            self.eye(bone, c + Vec3::X * apart * s, r, vec3(0.42 * s, -1.0, 0.05), slit);
        }
    }
}

/// What's being made: the form, the words of its name, its own dice and how far it's grown (0 to 1).
struct Way<'a> {
    f: &'a Form,
    name: String,
    d: Dice,
    t: f32,
}

impl Way<'_> {
    fn has(&self, w: &[&str]) -> bool {
        w.iter().any(|w| self.name.contains(w))
    }
    fn royal(&self) -> bool {
        self.has(&["king", "queen", "emperor", "empress", "lord", "sovereign", "prince", "duke", "monarch", "sultan", "crowned"])
    }
}

fn crown(b: &mut Body, bone: usize, c: Vec3, r: f32) {
    b.grid(bone, ACCENT, 2, 20, &|i, j| c + vec3((j * TAU).cos() * r, (j * TAU).sin() * r, (i - 0.5) * r * 0.5));
    for k in 0..5 {
        let a = k as f32 / 5.0 * TAU - FRAC_PI_2;
        let p = c + vec3(a.cos() * r, a.sin() * r, r * 0.2);
        b.horn(bone, ACCENT, p, p + Z * r * 0.4, p + Z * r * 0.85, r * 0.30);
        b.egg(bone, GLOW, c + vec3(a.cos() * r * 1.05, a.sin() * r * 1.05, 0.0), Vec3::splat(r * 0.13), Quat::IDENTITY);
    }
}

// ------------------------------------------------------------------------------------------------ made solid

fn field(l: &Lump, p: Vec3) -> f32 {
    let ab = l.b - l.a;
    let t = if ab.length_squared() < 1e-9 { 0.0 } else { ((p - l.a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0) };
    p.distance(l.a + ab * t) - mix(l.ra, l.rb, t)
}

fn reach(lumps: &[Lump]) -> (Vec3, Vec3) {
    lumps.iter().fold((Vec3::MAX, Vec3::MIN), |(lo, hi), l| (lo.min(l.a - Vec3::splat(l.ra)).min(l.b - Vec3::splat(l.rb)), hi.max(l.a + Vec3::splat(l.ra)).max(l.b + Vec3::splat(l.rb))))
}

struct Grown {
    pos: Vec<Vec3>,
    normal: Vec<Vec3>,
    tris: Vec<[u32; 3]>,
}

/// The skin of all the lumps melted together.
fn grow(b: &Body, cell: f32) -> Grown {
    let mut out = Grown { pos: Vec::new(), normal: Vec::new(), tris: Vec::new() };
    if b.lumps.is_empty() {
        return out;
    }
    let (lo, hi) = reach(&b.lumps);
    let (lo, hi) = (lo - Vec3::splat(cell * 3.0), hi + Vec3::splat(cell * 3.0));
    let n = ((hi - lo) / cell).ceil().as_uvec3() + UVec3::ONE;
    let (nx, ny, nz) = (n.x as usize, n.y as usize, n.z as usize);
    let mut v = vec![9.0f32; nx * ny * nz];
    let id = |x: usize, y: usize, z: usize| (z * ny + y) * nx + x;
    // each lump only where it can matter
    for l in &b.lumps {
        let pad = Vec3::splat(l.ra.max(l.rb) + l.melt * 1.6 + cell * 2.5);
        let a = ((l.a.min(l.b) - pad - lo) / cell).floor().max(Vec3::ZERO).as_uvec3();
        let e = ((l.a.max(l.b) + pad - lo) / cell).ceil().as_uvec3().min(n - UVec3::ONE);
        let k = l.melt.max(1e-4);
        for z in a.z as usize..=e.z as usize {
            for y in a.y as usize..=e.y as usize {
                for x in a.x as usize..=e.x as usize {
                    let d = field(l, lo + vec3(x as f32, y as f32, z as f32) * cell);
                    let old = &mut v[id(x, y, z)];
                    let h = (k - (*old - d).abs()).max(0.0) / k;
                    *old = old.min(d) - h * h * k * 0.25;
                }
            }
        }
    }
    // one corner in every cell the skin passes through
    let mut corner: HashMap<usize, u32> = HashMap::new();
    for z in 0..nz - 1 {
        for y in 0..ny - 1 {
            for x in 0..nx - 1 {
                let mut inside = 0;
                let mut c = [0.0f32; 8];
                for (i, s) in c.iter_mut().enumerate() {
                    *s = v[id(x + (i & 1), y + ((i >> 1) & 1), z + (i >> 2))];
                    inside += u32::from(*s < 0.0);
                }
                if inside == 0 || inside == 8 {
                    continue;
                }
                let at = |i: usize| vec3((i & 1) as f32, ((i >> 1) & 1) as f32, (i >> 2) as f32);
                let (mut sum, mut m) = (Vec3::ZERO, 0.0);
                for (i, j) in [(0, 1), (2, 3), (4, 5), (6, 7), (0, 2), (1, 3), (4, 6), (5, 7), (0, 4), (1, 5), (2, 6), (3, 7)] {
                    if (c[i] < 0.0) != (c[j] < 0.0) {
                        sum += at(i).lerp(at(j), c[i] / (c[i] - c[j]));
                        m += 1.0;
                    }
                }
                let g = vec3((c[1] + c[3] + c[5] + c[7]) - (c[0] + c[2] + c[4] + c[6]), (c[2] + c[3] + c[6] + c[7]) - (c[0] + c[1] + c[4] + c[5]), (c[4] + c[5] + c[6] + c[7]) - (c[0] + c[1] + c[2] + c[3]));
                corner.insert(id(x, y, z), out.pos.len() as u32);
                out.pos.push(lo + (vec3(x as f32, y as f32, z as f32) + sum / m) * cell);
                out.normal.push(g.normalize_or(Vec3::Z));
            }
        }
    }
    for z in 1..nz - 1 {
        for y in 1..ny - 1 {
            for x in 1..nx - 1 {
                let here = v[id(x, y, z)] < 0.0;
                for (d, a, c) in [((1usize, 0usize, 0usize), (0usize, 1usize, 0usize), (0usize, 0usize, 1usize)), ((0, 1, 0), (0, 0, 1), (1, 0, 0)), ((0, 0, 1), (1, 0, 0), (0, 1, 0))] {
                    if here == (v[id(x + d.0, y + d.1, z + d.2)] < 0.0) {
                        continue;
                    }
                    let q = [id(x, y, z), id(x - a.0, y - a.1, z - a.2), id(x - a.0 - c.0, y - a.1 - c.1, z - a.2 - c.2), id(x - c.0, y - c.1, z - c.2)];
                    let Some(q) = q.iter().map(|i| corner.get(i).copied()).collect::<Option<Vec<u32>>>() else { continue };
                    if here {
                        out.tris.extend([[q[0], q[1], q[2]], [q[0], q[2], q[3]]]);
                    } else {
                        out.tris.extend([[q[0], q[2], q[1]], [q[0], q[3], q[2]]]);
                    }
                }
            }
        }
    }
    out
}

/// How many dots of its picture each pair of triangles gets across; the plain colours along the top are bigger, so they
/// stay themselves far off.
const PATCH: u32 = 8;
const SWATCH: u32 = 32;
const SIDE: u32 = 1024;

/// Makes a monster. `fine`: how many cells across its longest side (90 is good near; 44 for a crowd).
pub fn make(f: &Form, fine: u32) -> Monster {
    let mut d = Dice::new(&f.id);
    let p = Paint::of(f, &mut d);
    let mut w = Way { f, name: f.name.to_ascii_lowercase(), d, t: (f.stage as f32 / 20.0).min(1.0) };
    let mut b = Body { melt: 0.03, stride: 0.8, beat: (3.0, 0.8), ..Default::default() };
    kinds::sculpt(&mut b, &mut w);
    solid(f, &b, &p, fine)
}

fn solid(f: &Form, b: &Body, p: &Paint, fine: u32) -> Monster {
    let soft = reach(&b.lumps);
    let (lo, hi) = b.hard.iter().flat_map(|h| &h.pos).fold(soft, |(lo, hi), v| (lo.min(*v), hi.max(*v)));
    let across = (SIDE / PATCH) as usize;
    let skip = (SWATCH / PATCH) as usize;
    let most = across * (across - skip) * 2;
    let mut cell = if b.lumps.is_empty() { 0.02 } else { (soft.1 - soft.0).max_element().max(0.2) / fine as f32 };
    let mut g = grow(b, cell);
    while g.tris.len() > most {
        cell *= (g.tris.len() as f32 / most as f32).sqrt() * 1.05;
        g = grow(b, cell);
    }
    let mut mesh = MeshData::default();
    let (mut skin, mut glow) = (vec![0u8; (SIDE * SIDE * 4) as usize], vec![0u8; (SIDE * SIDE * 4) as usize]);
    let put = |to: &mut [u8], x: u32, y: u32, c: Vec3| {
        let o = ((y * SIDE + x) * 4) as usize;
        to[o] = (c.x * 255.0) as u8;
        to[o + 1] = (c.y * 255.0) as u8;
        to[o + 2] = (c.z * 255.0) as u8;
        to[o + 3] = 255;
    };
    for (k, c) in p.pal.iter().enumerate() {
        for y in 0..SWATCH {
            for x in 0..SWATCH {
                put(&mut skin, k as u32 * SWATCH + x, y, *c);
                put(&mut glow, k as u32 * SWATCH + x, y, if k == GLOW { *c } else if k == IRIS { *c * 0.35 } else { *c * p.lit * 0.6 });
            }
        }
    }
    // which bones a corner of the skin follows
    let held: Vec<([u8; 4], [f32; 4])> = g.pos.iter().map(|q| {
        let mut near: Vec<(usize, f32)> = Vec::new();
        for l in &b.lumps {
            let d = field(l, *q).max(0.0);
            if d < 0.12 {
                let k = (-d * 90.0).exp();
                match near.iter_mut().find(|n| n.0 == l.bone) {
                    Some(n) => n.1 = n.1.max(k),
                    None => near.push((l.bone, k)),
                }
            }
        }
        near.sort_by(|a, b| b.1.total_cmp(&a.1));
        near.truncate(4);
        let sum: f32 = near.iter().map(|n| n.1).sum::<f32>().max(1e-6);
        let (mut j, mut w) = ([0u8; 4], [0.0f32; 4]);
        for (k, (bone, s)) in near.iter().enumerate() {
            (j[k], w[k]) = (*bone as u8, s / sum);
        }
        if near.is_empty() {
            w[0] = 1.0;
        }
        (j, w)
    }).collect();
    for (k, t) in g.tris.iter().enumerate() {
        // two triangles to a square of the picture, each painted a little past its edge
        let sq = k / 2;
        let (x0, y0) = ((sq % across) as u32 * PATCH, (skip + sq / across) as u32 * PATCH);
        let q = PATCH as f32;
        let uv: [Vec2; 3] = if k % 2 == 1 { [Vec2::new(q - 0.5, q - 0.5), Vec2::new(2.5, q - 0.5), Vec2::new(q - 0.5, 2.5)] } else { [Vec2::new(0.5, 0.5), Vec2::new(q - 2.5, 0.5), Vec2::new(0.5, q - 2.5)] };
        let (v, n) = (t.map(|i| g.pos[i as usize]), t.map(|i| g.normal[i as usize]));
        let mid = (v[0] + v[1] + v[2]) / 3.0;
        let near: Vec<&Lump> = b.lumps.iter().filter(|l| field(l, mid) < 0.05 + cell).collect();
        let (e1, e2) = (uv[1] - uv[0], uv[2] - uv[0]);
        let det = e1.perp_dot(e2);
        for y in 0..PATCH {
            for x in 0..PATCH {
                let d = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) - uv[0];
                let (s, r) = (d.perp_dot(e2) / det, e1.perp_dot(d) / det);
                if s + r > 1.40 || s < -0.35 || r < -0.35 {
                    continue;
                }
                let at = v[0] + (v[1] - v[0]) * s + (v[2] - v[0]) * r;
                let nn = (n[0] + (n[1] - n[0]) * s + (n[2] - n[0]) * r).normalize_or(Vec3::Z);
                let (c, l) = p.at(&near, at, nn);
                put(&mut skin, x0 + x, y0 + y, c);
                put(&mut glow, x0 + x, y0 + y, c * l);
            }
        }
        for i in 0..3 {
            mesh.indices.push(mesh.vertices.len() as u32);
            mesh.vertices.push(Vertex { pos: v[i].into(), normal: n[i].into(), uv: [(x0 as f32 + uv[i].x) / SIDE as f32, (y0 as f32 + uv[i].y) / SIDE as f32] });
            let (j, w) = held[t[i] as usize];
            mesh.joints.push(j);
            mesh.weights.push(w);
        }
    }
    for h in &b.hard {
        let from = mesh.vertices.len() as u32;
        let uv = [(h.hue as f32 + 0.5) * SWATCH as f32 / SIDE as f32, 0.5 * SWATCH as f32 / SIDE as f32];
        for (q, n) in h.pos.iter().zip(&h.normal) {
            mesh.vertices.push(Vertex { pos: (*q).into(), normal: (*n).into(), uv });
            mesh.joints.push([h.bone as u8, 0, 0, 0]);
            mesh.weights.push([1.0, 0.0, 0.0, 0.0]);
        }
        mesh.indices.extend(h.tris.iter().flatten().map(|i| i + from));
    }
    // to its real size, standing on the ground
    let scale = f.size_ft.max(0.5) * 0.3048 / (hi - lo).max_element().max(1e-3);
    let foot = if lo.z < 0.06 { -lo.z } else { 0.0 };
    let place = |q: Vec3| (q + Z * foot) * scale;
    for v in &mut mesh.vertices {
        v.pos = place(v.pos.into()).into();
    }
    // how it moves: standing and walking, a whole round of each
    let slow = scale.max(0.15).sqrt();
    let fps = hearth_render::crowd::BAKE_FPS;
    let back: Vec<Mat4> = b.bones.iter().map(|j| Mat4::from_translation(-place(j.at))).collect();
    let round = |walk: bool, beat: f32| -> Vec<Vec<Mat4>> {
        let n = (beat * slow * fps).round().clamp(8.0, 120.0) as usize;
        (0..n).map(|k| {
            let t = k as f32 / n as f32;
            let wave = |s: &Sway| (if walk { s.2 } else { s.1 }) * ((t * s.4.round() + s.3) * TAU).sin();
            let mut world: Vec<Mat4> = Vec::with_capacity(b.bones.len());
            for j in &b.bones {
                let from = j.parent.map_or(-Z * foot, |p| b.bones[p].at);
                let slide: Vec3 = j.slides.iter().map(|s| s.0 * wave(s)).sum();
                let mut turn = j.turns.iter().fold(j.held, |q, s| q * Quat::from_axis_angle(s.0.normalize_or(Z), wave(s)));
                if walk {
                    turn = j.folds.iter().fold(turn, |q, (a, far, ph)| q * Quat::from_axis_angle(*a, far * 0.5 * (1.0 + ((t + ph) * TAU).sin())));
                }
                let swell = Vec3::ONE + j.swells.iter().map(|s| s.0 * wave(s)).sum::<Vec3>();
                let local = Mat4::from_translation((j.at - from + slide) * scale) * Mat4::from_quat(turn) * Mat4::from_scale(swell);
                world.push(j.parent.map_or(local, |p| world[p] * local));
            }
            world.iter().zip(&back).map(|(w, b)| *w * *b).collect()
        }).collect()
    };
    let mut moves = BakedFrames::new(b.bones.len());
    let (still, going) = (round(false, b.beat.0), round(true, b.beat.1));
    let steps = going.len() as f32 / fps;
    let _ = moves.push_clip("stand", still);
    let _ = moves.push_clip("walk", going);
    let stride = b.stride * scale;
    let (lo, hi) = (place(lo), place(hi));
    Monster { mesh, skin, glow, side: SIDE, moves, stride, pace: stride / steps, tall: hi.z, round: lo.x.abs().max(hi.x).max(lo.y.abs()).max(hi.y), acts: Vec::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(name: &str, family: &str, track: &str, stage: u32, body: &str, size: f32) -> Form {
        Form { id: name.to_ascii_lowercase().replace(' ', "-"), name: name.into(), family: family.into(), track: track.into(), stage, body: body.into(), size_ft: size }
    }

    #[test]
    fn every_kind_of_body_is_whole_and_moves_without_a_seam() {
        for f in [
            form("Slime", "ooze", "Jelly", 1, "blob", 1.0),
            form("Slime King", "ooze", "Swarm", 12, "blob", 10.0),
            form("Spider", "crawlers", "Weaver", 1, "crawler", 1.0),
            form("Scorpion", "crawlers", "Stinger", 3, "crawler", 3.0),
            form("Crab", "sea", "Shell", 1, "crawler", 1.0),
            form("Arachne", "crawlers", "Weaver", 9, "half-spider", 8.0),
            form("Cobra", "reptiles", "Serpent", 5, "serpent", 15.0),
            form("Hydra", "reptiles", "Serpent", 12, "serpent", 60.0),
            form("Centipede", "crawlers", "Coil", 1, "serpent", 2.0),
            form("Wolf Pup", "beasts", "Pack", 1, "small-beast", 1.5),
            form("Nine-Tails", "beasts", "Tails", 12, "beast", 10.0),
            form("Dragon", "reptiles", "Wyrm", 10, "dragon", 40.0),
            form("Bone Dragon", "undead", "Vermin", 12, "dragon", 25.0),
            form("Ghost", "spirits", "Haunt", 1, "spirit", 5.0),
            form("Wisp", "spirits", "Light", 1, "spirit", 1.0),
            form("Bat", "beasts", "Wing", 1, "small-beast", 1.0),
            form("Moth", "insects", "Dust", 3, "flyer", 2.0),
            form("Goblin", "goblin-kin", "Tribe", 1, "small-humanoid", 3.0),
            form("Orc King", "monster-folk", "Orc", 11, "humanoid", 7.5),
            form("Skeleton", "undead", "Bone", 1, "skeleton", 6.0),
            form("Sapling", "plants", "Wood", 1, "plant", 2.0),
            form("Glowcap", "plants", "Spore", 3, "plant", 1.2),
            form("Venus Trap", "plants", "Maw", 7, "plant", 8.0),
            form("Mimic", "constructs", "Hoard", 1, "construct", 2.0),
            form("Stone Golem", "constructs", "Golem", 4, "construct", 10.0),
            form("Blade Swarm", "constructs", "Blade", 6, "construct", 2.0),
            form("Ember", "elementals", "Fire", 1, "elemental", 1.0),
            form("Frost Elemental", "elementals", "Ice", 6, "elemental", 7.0),
            form("Moon Jelly", "sea", "Drift", 3, "aquatic", 2.0),
            form("Giant Frog", "sea", "Swamp", 5, "aquatic", 5.0),
            form("Rhino Beetle", "insects", "Horn", 4, "insect", 4.0),
            form("Floating Eyeball", "oddities", "Gaze", 1, "oddity", 1.0),
            form("Living Book", "oddities", "Page", 1, "oddity", 1.0),
            form("Lamia", "reptiles", "Coil", 6, "half-serpent", 14.0),
            form("Mermaid", "sea", "Song", 4, "half-fish", 6.5),
            form("Demon", "spirits", "Pact", 9, "winged-humanoid", 8.0),
            form("Titan", "elementals", "Earth", 12, "giant", 32.0),
        ] {
            let m = make(&f, 36);
            assert!(m.mesh.indices.len() > 900 && m.mesh.indices.len() / 3 < 70_000, "{}: {} triangles", f.name, m.mesh.indices.len() / 3);
            assert!(m.moves.bones < 250, "{}: {} bones", f.name, m.moves.bones);
            assert_eq!(m.mesh.joints.len(), m.mesh.vertices.len());
            assert!(m.mesh.vertices.iter().all(|v| v.pos.iter().chain(&v.normal).all(|c| c.is_finite())), "{}", f.name);
            assert!(m.moves.matrices.iter().all(|m| m.is_finite()), "{}", f.name);
            assert!(m.mesh.vertices.iter().all(|v| v.pos[2] > -0.08 * f.size_ft * 0.3048), "{} is in the ground", f.name);
            let long = m.mesh.vertices.iter().fold((Vec3::MAX, Vec3::MIN), |(a, b), v| (a.min(v.pos.into()), b.max(v.pos.into())));
            assert!(((long.1 - long.0).max_element() / (f.size_ft * 0.3048) - 1.0).abs() < 0.15, "{}: {:?}", f.name, long);
            // from a round's last frame to its first is no more than any other step
            for c in &m.moves.clips {
                let row = |k: u32| &m.moves.matrices[((c.first + k) as usize * m.moves.bones)..((c.first + k + 1) as usize * m.moves.bones)];
                let step = |a: u32, b: u32| row(a).iter().zip(row(b)).map(|(p, q)| p.w_axis.distance(q.w_axis)).fold(0.0f32, f32::max);
                let most = (0..c.frames - 1).map(|k| step(k, k + 1)).fold(0.0f32, f32::max);
                assert!(step(c.frames - 1, 0) <= most * 1.6 + 1e-4, "{} {}: a jump at the seam", f.name, c.name);
            }
        }
    }
}
