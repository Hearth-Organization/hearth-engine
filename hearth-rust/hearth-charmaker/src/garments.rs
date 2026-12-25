//! Clothes cut for the body they go on, in pieces that all go together: shirts, blouses, tunics, doublets, wrap
//! jackets, trousers, breeches, skirts, gowns, robes, vests, aprons, coats, capes, hats, belts, boots. A piece close to
//! the body starts as the body's own surface, let out and smoothed as cloth lies; a hanging one is a ring round the
//! waist's outline let down in pleats. Each gets hems, a painted cloth (weave, stripes, checks, embroidery) meant to be
//! dyed, and the bones of the body under it, so one body can carry a whole wardrobe and show any of it.
//!
//! Metres, Y up, facing +Z, in the body's resting shape (arms straight out).

use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

use glam::{Mat4, Vec2, Vec3, vec2, vec3};
use hearth_assets::{Image, MaterialAsset, MeshAsset, ModelFile, NodeAsset, SkinAsset, ToonAsset};
use hearth_render::{MeshData, Vertex};

use crate::hair_parts::rest_world;

/// Where on her something is.
#[derive(Clone, Copy)]
struct Spot {
    p: Vec3,
    n: Vec3,
    /// Along an arm: 0 at the shoulder joint, 1 at the wrist (below 0 on the body), and which (+1 her left).
    arm: f32,
    side: f32,
}

/// The body clothes are cut on: its skin joined up at the seams, and its measures.
pub struct Dummy {
    pos: Vec<Vec3>,
    normal: Vec<Vec3>,
    joints: Vec<[usize; 4]>,
    weights: Vec<[f32; 4]>,
    tris: Vec<[u32; 3]>,
    near: HashMap<[i32; 3], Vec<u32>>,
    /// The outline round the trunk and legs (arms left out) every `ROW` metres from the floor: how far out it is every
    /// 5 degrees from straight ahead toward her left, and its middle.
    rows: Vec<([f32; WAYS], Vec2)>,
    pub shoulder: Vec3,
    pub wrist: Vec3,
    pub elbow: f32,
    pub neck: Vec3,
    pub waist: f32,
    pub hip: f32,
    pub crotch: f32,
    pub knee: f32,
    pub ankle: Vec3,
    pub chest: f32,
    pub bones: Bones,
    /// Her left and right hands and forearms.
    hands: [usize; 2],
    forearms: [usize; 2],
    pub(crate) head: (Vec3, Vec3),
    pub man: bool,
}

#[derive(Clone, Copy, Default)]
pub struct Bones {
    pub hips: usize,
    pub spine: usize,
    pub chest: usize,
    pub head: usize,
    pub legs: [usize; 2],
    pub shins: [usize; 2],
}

const ROW: f32 = 0.01;
const WAYS: usize = 72;
const CELL: f32 = 0.03;

fn cell(p: Vec3) -> [i32; 3] {
    (p / CELL).floor().as_ivec3().to_array()
}

pub fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub(crate) fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Smooth bumps that never line up: folds, creases (-1 to 1).
fn wave(x: f32, seed: f32) -> f32 {
    ((x + seed * 1.7).sin() + (x * 1.73 + seed * 3.1).sin() * 0.6 + (x * 2.91 + seed * 5.3).sin() * 0.35) / 1.95
}

impl Dummy {
    pub fn new(file: &ModelFile, man: bool) -> Option<Dummy> {
        let world = rest_world(file);
        let at = |b: &str| file.humanoid.iter().find(|(n, _)| n == b).map(|(_, n)| (*n, world[*n].w_axis.truncate()));
        let (mut pos, mut joints, mut weights, mut tris) = (Vec::<Vec3>::new(), Vec::new(), Vec::new(), Vec::new());
        let mut had: HashMap<[i32; 3], u32> = HashMap::new();
        for node in &file.nodes {
            let (Some(k), Some(s)) = (node.mesh, node.skin) else { continue };
            for (data, mat) in &file.meshes[k].parts {
                let name = mat.and_then(|m| file.materials.get(m)).map(|m| m.name.to_ascii_lowercase()).unwrap_or_default();
                if !(name.contains("body") && name.contains("skin")) || data.joints.len() != data.vertices.len() {
                    continue;
                }
                let own = &file.skins[s].joints;
                let mut index = |i: u32, pos: &mut Vec<Vec3>| -> u32 {
                    let i = i as usize;
                    let p = Vec3::from(data.vertices[i].pos);
                    *had.entry((p * 20_000.0).round().as_ivec3().to_array()).or_insert_with(|| {
                        pos.push(p);
                        joints.push(data.joints[i].map(|j| own.get(j as usize).copied().unwrap_or(0)));
                        weights.push(data.weights[i]);
                        pos.len() as u32 - 1
                    })
                };
                for t in data.indices.chunks_exact(3) {
                    let t = [index(t[0], &mut pos), index(t[1], &mut pos), index(t[2], &mut pos)];
                    if t[0] != t[1] && t[1] != t[2] && t[0] != t[2] {
                        tris.push(t);
                    }
                }
            }
        }
        if tris.is_empty() {
            return None;
        }
        let normal = normals(&pos, &tris);
        let mut near: HashMap<[i32; 3], Vec<u32>> = HashMap::new();
        for (i, p) in pos.iter().enumerate() {
            near.entry(cell(*p)).or_default().push(i as u32);
        }
        let (hips, hip_at) = at("hips")?;
        let (spine, spine_at) = at("spine")?;
        let (chest, chest_at) = at("upperChest").or_else(|| at("chest"))?;
        let (head, head_at) = at("head")?;
        let (_, neck) = at("neck")?;
        let (leg_l, leg_at) = at("leftUpperLeg")?;
        let (shin_l, knee_at) = at("leftLowerLeg")?;
        let shoulder = at("leftUpperArm")?.1;
        let mut d = Dummy {
            normal,
            joints,
            weights,
            near,
            rows: Vec::new(),
            shoulder,
            wrist: at("leftHand")?.1,
            elbow: 0.5,
            neck,
            waist: mix(hip_at.y, chest_at.y, 0.30).max(spine_at.y),
            hip: leg_at.y,
            crotch: leg_at.y - 0.08,
            knee: knee_at.y,
            ankle: at("leftFoot")?.1,
            chest: chest_at.y,
            bones: Bones { hips, spine, chest, head, legs: [leg_l, at("rightUpperLeg")?.0], shins: [shin_l, at("rightLowerLeg")?.0] },
            hands: [at("leftHand")?.0, at("rightHand")?.0],
            forearms: [at("leftLowerArm")?.0, at("rightLowerArm")?.0],
            head: (Vec3::ZERO, Vec3::ZERO),
            man,
            pos,
            tris,
        };
        let elbow = at("leftLowerArm")?.1;
        d.elbow = (elbow.x - d.shoulder.x) / (d.wrist.x - d.shoulder.x);
        d.outline();
        // the skull: what the head bone bends, above the eyes
        let world_head = head_at;
        let hb = crate::hair_parts::head_box(file, head, &world).map(|(a, b)| (world[head].transform_point3(a), world[head].transform_point3(b))).unwrap_or((world_head - Vec3::splat(0.1), world_head + vec3(0.1, 0.2, 0.1)));
        d.head = (hb.0.min(hb.1), hb.0.max(hb.1));
        Some(d)
    }

    pub(crate) fn hand(&self, left: bool) -> usize {
        self.hands[usize::from(!left)]
    }
    pub(crate) fn forearm(&self, left: bool) -> usize {
        self.forearms[usize::from(!left)]
    }

    fn spot(&self, i: usize) -> Spot {
        let p = self.pos[i];
        let side = if p.x >= 0.0 { 1.0 } else { -1.0 };
        // (hips and thighs are as far out as a shoulder is: only what's as high as one is an arm)
        let arm = if p.y < self.shoulder.y - 0.14 { -1.0 } else { (p.x.abs() - self.shoulder.x) / (self.wrist.x - self.shoulder.x) };
        Spot { p, n: self.normal[i], arm, side }
    }

    /// The outline round the trunk and both legs at each height, as a string pulled round it would lie.
    fn outline(&mut self) {
        let top = self.neck.y + 0.05;
        let n = (top / ROW) as usize;
        let reach = self.shoulder.x + 0.035;
        self.rows = (0..n)
            .map(|k| {
                let y = (k as f32 + 0.5) * ROW;
                let mut pts: Vec<Vec2> = Vec::new();
                for t in &self.tris {
                    let [a, b, c] = t.map(|i| self.pos[i as usize]);
                    if a.y.min(b.y).min(c.y) > y || a.y.max(b.y).max(c.y) < y {
                        continue;
                    }
                    for (p, q) in [(a, b), (b, c), (c, a)] {
                        if (p.y > y) != (q.y > y) {
                            let r = p.lerp(q, (y - p.y) / (q.y - p.y));
                            if r.x.abs() < reach {
                                pts.push(vec2(r.x, r.z));
                            }
                        }
                    }
                }
                let h = hull(pts);
                if h.len() < 3 {
                    return ([0.0; WAYS], Vec2::ZERO);
                }
                let (lo, hi) = h.iter().fold((Vec2::MAX, Vec2::MIN), |(l, u), p| (l.min(*p), u.max(*p)));
                let mid = vec2(0.0, (lo.y + hi.y) / 2.0);
                let mut out = [0.0f32; WAYS];
                for (w, o) in out.iter_mut().enumerate() {
                    let a = w as f32 / WAYS as f32 * TAU;
                    let way = vec2(a.sin(), a.cos());
                    for i in 0..h.len() {
                        let (p, q) = (h[i] - mid, h[(i + 1) % h.len()] - mid);
                        let e = q - p;
                        let den = way.perp_dot(e);
                        if den.abs() < 1e-9 {
                            continue;
                        }
                        let (t, u) = (p.perp_dot(e) / den, p.perp_dot(way) / den);
                        if t > 0.0 && (-1e-4..=1.0001).contains(&u) {
                            *o = o.max(t);
                        }
                    }
                }
                (out, mid)
            })
            .collect();
    }

    /// How far out the outline is at a height, `a` radians from straight ahead toward her left; and its middle there.
    pub fn out(&self, y: f32, a: f32) -> (f32, Vec2) {
        let r = (y / ROW - 0.5).clamp(0.0, self.rows.len() as f32 - 1.001);
        let (k, f) = (r as usize, r.fract());
        let w = (a / TAU).rem_euclid(1.0) * WAYS as f32;
        let (i, g) = (w as usize % WAYS, w.fract());
        let at = |row: &([f32; WAYS], Vec2)| mix(row.0[i], row.0[(i + 1) % WAYS], g);
        let (a, b) = (&self.rows[k], &self.rows[(k + 1).min(self.rows.len() - 1)]);
        (mix(at(a), at(b), f), a.1.lerp(b.1, f))
    }

    /// The bones of the body nearest a place, smoothed over a few of its points.
    fn bend(&self, p: Vec3) -> Vec<(usize, f32)> {
        let c = cell(p);
        let mut best: Vec<(f32, u32)> = Vec::new();
        for r in 1..8i32 {
            for x in -r..=r {
                for y in -r..=r {
                    for z in -r..=r {
                        if r > 1 && x.abs().max(y.abs()).max(z.abs()) < r {
                            continue;
                        }
                        if let Some(l) = self.near.get(&[c[0] + x, c[1] + y, c[2] + z]) {
                            best.extend(l.iter().map(|i| (self.pos[*i as usize].distance_squared(p), *i)));
                        }
                    }
                }
            }
            if best.len() > 5 {
                break;
            }
        }
        best.sort_by(|a, b| a.0.total_cmp(&b.0));
        best.truncate(6);
        let mut out: Vec<(usize, f32)> = Vec::new();
        for (d, i) in best {
            let share = 1.0 / (d + 2e-5);
            for (j, w) in self.joints[i as usize].iter().zip(self.weights[i as usize]) {
                if w > 0.0 {
                    match out.iter_mut().find(|o| o.0 == *j) {
                        Some(o) => o.1 += w * share,
                        None => out.push((*j, w * share)),
                    }
                }
            }
        }
        four(out)
    }

    /// The bones a hanging skirt or gown follows: her hips above, more and more each side's leg below, so it opens as
    /// she steps.
    fn hang(&self, p: Vec3) -> Vec<(usize, f32)> {
        let down = smooth(self.hip + 0.02, mix(self.hip, self.knee, 0.75), p.y);
        let low = smooth(self.knee + 0.02, self.ankle.y, p.y);
        let left = smooth(-0.11, 0.11, p.x);
        // (front and back swing as one: a skirt spans the gap)
        let b = &self.bones;
        let leg = down * 0.72;
        let shin = low * 0.42 * leg;
        four(vec![(b.hips, 1.0 - leg), (b.legs[0], (leg - shin) * left), (b.legs[1], (leg - shin) * (1.0 - left)), (b.shins[0], shin * left), (b.shins[1], shin * (1.0 - left))])
    }
}

fn four(mut w: Vec<(usize, f32)>) -> Vec<(usize, f32)> {
    w.retain(|x| x.1 > 1e-5);
    w.sort_by(|a, b| b.1.total_cmp(&a.1));
    w.truncate(4);
    let sum: f32 = w.iter().map(|x| x.1).sum::<f32>().max(1e-6);
    w.iter_mut().for_each(|x| x.1 /= sum);
    w
}

fn hull(mut p: Vec<Vec2>) -> Vec<Vec2> {
    p.sort_by(|a, b| (a.x, a.y).partial_cmp(&(b.x, b.y)).unwrap_or(std::cmp::Ordering::Equal));
    p.dedup();
    if p.len() < 3 {
        return p;
    }
    let mut out: Vec<Vec2> = Vec::new();
    for pass in 0..2 {
        let from = out.len();
        let it: Box<dyn Iterator<Item = &Vec2>> = if pass == 0 { Box::new(p.iter()) } else { Box::new(p.iter().rev()) };
        for q in it {
            while out.len() >= from + 2 && (out[out.len() - 1] - out[out.len() - 2]).perp_dot(*q - out[out.len() - 2]) <= 0.0 {
                out.pop();
            }
            out.push(*q);
        }
        out.pop();
    }
    out
}

fn normals(pos: &[Vec3], tris: &[[u32; 3]]) -> Vec<Vec3> {
    let mut n = vec![Vec3::ZERO; pos.len()];
    for t in tris {
        let [a, b, c] = t.map(|i| pos[i as usize]);
        let f = (b - a).cross(c - a);
        for i in t {
            n[*i as usize] += f;
        }
    }
    n.into_iter().map(|v| v.normalize_or(Vec3::Y)).collect()
}

// ---------------------------------------------------------------------------------------------------- cloth being cut

/// A corner of cloth: where it is, its place on the cloth (metres across and along), and the bones it follows.
#[derive(Clone, Debug)]
pub(crate) struct Corner {
    pub p: Vec3,
    pub uv: Vec2,
    pub bend: Vec<(usize, f32)>,
}

/// Which of the garment's cloths a part is: they can each be dyed their own colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Stuff {
    /// The main cloth, in one of the painted patterns.
    Main(Pattern),
    /// The second colour: linings, collars, cuffs, sashes.
    Second(Pattern),
    /// Linen that stays white.
    Linen,
    Leather,
    Gold,
    Steel,
    /// Woven straw.
    Straw,
    Fur,
    /// Armour plate, engraved or not, in one of its metals.
    Plate(Metal, bool),
    /// Rings of mail.
    Mail(Metal),
    /// Overlapping scales.
    Scales(Metal),
    Wood,
    /// A cut stone, glowing a little: ruby, sapphire, emerald, amber, amethyst.
    Gem(u8),
    /// Hair, to be dyed the person's own colour.
    Hair,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Metal {
    Iron,
    Steel,
    Bronze,
    Gold,
    Black,
    /// Pale blue-silver.
    Moon,
    /// Red lacquer over iron.
    Lacquer,
    /// Deep blue, tempered.
    Blued,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pattern {
    Plain,
    Stripes,
    Checks,
    /// A band of gold embroidery along the hem (the picture's foot).
    Border,
    Damask,
    Flowers,
    Quilted,
    Knit,
    Diamonds,
    Herringbone,
    Dots,
    Chevrons,
    Leaves,
    Stars,
    Lattice,
    Brocade,
    /// Bands along the hem: a Greek key, waves, triangles, flowers.
    KeyBand,
    WaveBand,
    ToothBand,
    BloomBand,
    /// Thin stripes across.
    Rows,
    /// Big soft checks.
    Plaid,
}

impl Pattern {
    /// Whether it belongs at a hem.
    fn band(self) -> bool {
        matches!(self, Pattern::Border | Pattern::KeyBand | Pattern::WaveBand | Pattern::ToothBand | Pattern::BloomBand)
    }
}

/// One garment being made: its parts by what they're made of.
#[derive(Default)]
pub struct Garment {
    parts: Vec<(Stuff, Vec<Corner>, Vec<[u32; 3]>)>,
}

impl Garment {
    fn part(&mut self, s: Stuff) -> (&mut Vec<Corner>, &mut Vec<[u32; 3]>) {
        let k = match self.parts.iter().position(|p| p.0 == s) {
            Some(k) => k,
            None => {
                self.parts.push((s, Vec::new(), Vec::new()));
                self.parts.len() - 1
            }
        };
        let p = &mut self.parts[k];
        (&mut p.1, &mut p.2)
    }

    /// Another's parts, each corner moved by `to`.
    pub(crate) fn join(&mut self, other: Garment, to: &dyn Fn(Vec3) -> Vec3) {
        for (s, mut c, t) in other.parts {
            c.iter_mut().for_each(|c| c.p = to(c.p));
            self.add(s, c, t);
        }
    }

    /// All of it moving with one bone.
    pub(crate) fn bend_all(&mut self, bone: usize) {
        self.parts.iter_mut().flat_map(|p| p.1.iter_mut()).for_each(|c| c.bend = vec![(bone, 1.0)]);
    }

    /// Its corners, and how many triangles.
    pub fn shape(&self) -> (Vec<Vec3>, usize) {
        (self.parts.iter().flat_map(|p| p.1.iter().map(|c| c.p)).collect(), self.parts.iter().map(|p| p.2.len()).sum())
    }

    pub(crate) fn add(&mut self, s: Stuff, c: Vec<Corner>, t: Vec<[u32; 3]>) {
        let (cs, ts) = self.part(s);
        let from = cs.len() as u32;
        cs.extend(c);
        ts.extend(t.into_iter().map(|t| t.map(|i| i + from)));
    }

    /// A sheet of `rows` by `cols` corners (`closed`: the last column meets the first; its cloth place is carried on).
    pub(crate) fn sheet(&mut self, s: Stuff, rows: usize, cols: usize, closed: bool, at: &dyn Fn(usize, usize) -> Corner) {
        let n = cols + usize::from(closed);
        let mut c = Vec::with_capacity(rows * n);
        for r in 0..rows {
            for k in 0..n {
                c.push(at(r, k));
            }
        }
        let mut t = Vec::new();
        for r in 0..rows - 1 {
            for k in 0..n - 1 {
                let i = (r * n + k) as u32;
                let j = i + n as u32;
                t.push([i, i + 1, j]);
                t.push([i + 1, j + 1, j]);
            }
        }
        self.add(s, c, t);
    }

    /// A cord, piping or rolled hem along a line.
    fn cord(&mut self, s: Stuff, line: &[Corner], r: f32, closed: bool) {
        let n = line.len();
        if n < 2 {
            return;
        }
        let mut far = 0.0;
        let around = 6;
        let mut rings: Vec<Vec<Corner>> = Vec::new();
        let mut up = Vec3::Y;
        for i in 0..n + usize::from(closed) {
            let c = &line[i % n];
            let (a, b) = if closed { (&line[(i + n - 1) % n], &line[(i + 1) % n]) } else { (&line[i.saturating_sub(1)], &line[(i + 1).min(n - 1)]) };
            let way = (b.p - a.p).normalize_or(Vec3::X);
            up = (up - way * up.dot(way)).normalize_or(way.any_orthonormal_vector());
            let side = way.cross(up);
            if i > 0 {
                far += line[(i - 1) % n].p.distance(c.p);
            }
            let end = if !closed && (i == 0 || i == n - 1) { 0.5 } else { 1.0 };
            rings.push(
                (0..=around)
                    .map(|k| {
                        let a = k as f32 / around as f32 * TAU;
                        Corner { p: c.p + (up * a.cos() + side * a.sin()) * r * end, uv: vec2(far, k as f32 / around as f32 * r * 6.0), bend: c.bend.clone() }
                    })
                    .collect(),
            );
        }
        let rows = rings.len();
        self.sheet(s, rows, around + 1, false, &|r, k| rings[r][k].clone());
    }
}

/// What to do with the body's surface to make it cloth.
struct Shell<'a> {
    /// Kept where this is over 0 (cut cleanly at 0).
    keep: &'a dyn Fn(&Spot) -> f32,
    /// How far off the skin at least (metres).
    off: f32,
    /// How many times the shape is smoothed (a knee, a navel, toes).
    soften: usize,
    /// Moves a corner that's been let out: (where on her, where it is now).
    shape: &'a dyn Fn(&Spot, Vec3) -> Vec3,
}

/// Cloth cut from the body's surface: its corners, triangles, and its edges (each a closed line round an opening).
fn shell(d: &Dummy, s: &Shell) -> (Vec<Corner>, Vec<[u32; 3]>, Vec<Vec<usize>>) {
    let spots: Vec<Spot> = (0..d.pos.len()).map(|i| d.spot(i)).collect();
    let keep: Vec<f32> = spots.iter().map(|q| (s.keep)(q)).collect();
    // smoothed over its neighbours, a little further than it's kept (so the edge is as smooth as the rest)
    let mut round: Vec<Vec<u32>> = vec![Vec::new(); d.pos.len()];
    for t in &d.tris {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            if !round[a as usize].contains(&b) {
                round[a as usize].push(b);
            }
            if !round[b as usize].contains(&a) {
                round[b as usize].push(a);
            }
        }
    }
    let mut p: Vec<Vec3> = d.pos.clone();
    for _ in 0..s.soften {
        let was = p.clone();
        for (i, l) in round.iter().enumerate() {
            if keep[i] > -0.08 && l.len() > 2 {
                let mid = l.iter().map(|k| was[*k as usize]).sum::<Vec3>() / l.len() as f32;
                p[i] = was[i].lerp(mid, 0.6);
            }
        }
    }
    for i in 0..p.len() {
        // out over the skin, wherever the smoothing left it
        let inside = (p[i] - d.pos[i]).dot(d.normal[i]);
        p[i] += d.normal[i] * (s.off - inside).max(0.0);
        p[i] = (s.shape)(&spots[i], p[i]);
    }
    // cut along keep = 0
    let mut corners: Vec<Corner> = Vec::new();
    let mut ks: Vec<f32> = Vec::new();
    let mut made: HashMap<(u32, u32), u32> = HashMap::new();
    let whole = |i: u32, corners: &mut Vec<Corner>, ks: &mut Vec<f32>, made: &mut HashMap<(u32, u32), u32>| -> u32 {
        *made.entry((i, i)).or_insert_with(|| {
            let i = i as usize;
            corners.push(Corner { p: p[i], uv: Vec2::ZERO, bend: d.joints[i].iter().copied().zip(d.weights[i]).filter(|w| w.1 > 0.0).collect() });
            ks.push(keep[i]);
            corners.len() as u32 - 1
        })
    };
    let mut tris: Vec<[u32; 3]> = Vec::new();
    for t in &d.tris {
        let k = t.map(|i| keep[i as usize]);
        if k.iter().all(|k| *k <= 0.0) {
            continue;
        }
        if k.iter().all(|k| *k > 0.0) {
            tris.push(t.map(|i| whole(i, &mut corners, &mut ks, &mut made)));
            continue;
        }
        let mut poly: Vec<u32> = Vec::new();
        for e in 0..3 {
            let (a, b) = (t[e], t[(e + 1) % 3]);
            let (ka, kb) = (keep[a as usize], keep[b as usize]);
            if ka > 0.0 {
                poly.push(whole(a, &mut corners, &mut ks, &mut made));
            }
            if (ka > 0.0) != (kb > 0.0) {
                let key = (a.min(b), a.max(b));
                let id = *made.entry(key).or_insert_with(|| {
                    let (a, b) = (key.0 as usize, key.1 as usize);
                    let f = (keep[a] / (keep[a] - keep[b])).clamp(0.02, 0.98);
                    let mut bend: Vec<(usize, f32)> = d.joints[a].iter().copied().zip(d.weights[a].map(|w| w * (1.0 - f))).collect();
                    for (j, w) in d.joints[b].iter().zip(d.weights[b]) {
                        match bend.iter_mut().find(|x| x.0 == *j) {
                            Some(x) => x.1 += w * f,
                            None => bend.push((*j, w * f)),
                        }
                    }
                    corners.push(Corner { p: p[a].lerp(p[b], f), uv: Vec2::ZERO, bend: four(bend) });
                    ks.push(0.0);
                    corners.len() as u32 - 1
                });
                poly.push(id);
            }
        }
        for i in 1..poly.len().saturating_sub(1) {
            tris.push([poly[0], poly[i], poly[i + 1]]);
        }
    }
    tris.retain(|t| t[0] != t[1] && t[1] != t[2] && t[0] != t[2]);
    // the edges: sides used once, chained
    let mut sides: HashMap<(u32, u32), i32> = HashMap::new();
    for t in &tris {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            *sides.entry((a.min(b), a.max(b))).or_insert(0) += if a < b { 1 } else { -1 };
        }
    }
    let mut next: HashMap<u32, u32> = HashMap::new();
    for t in &tris {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            if sides[&(a.min(b), a.max(b))] != 0 {
                next.insert(a, b);
            }
        }
    }
    let mut loops = Vec::new();
    while let Some(&start) = next.keys().min() {
        let mut l = vec![start as usize];
        let mut at = start;
        while let Some(n) = next.remove(&at) {
            if n == start {
                break;
            }
            l.push(n as usize);
            at = n;
        }
        if l.len() > 5 {
            loops.push(l);
        }
    }
    (corners, tris, loops)
}

/// Lays the cloth's pattern on: each triangle's corners given their place on the cloth by `place` (across, along; how
/// far round before it comes back to the start, 0 never), a seam cut where it comes round.
fn laid(corners: Vec<Corner>, tris: Vec<[u32; 3]>, place: &dyn Fn(Vec3) -> (Vec2, f32)) -> (Vec<Corner>, Vec<[u32; 3]>) {
    let mut out: Vec<Corner> = Vec::new();
    let mut had: HashMap<(u32, i32, u8), u32> = HashMap::new();
    let uv: Vec<(Vec2, f32)> = corners.iter().map(|c| place(c.p)).collect();
    let tris = tris
        .into_iter()
        .map(|t| {
            let first = uv[t[0] as usize];
            t.map(|i| {
                let (mut u, round) = uv[i as usize];
                let mut k = 0;
                if round > 0.0 {
                    k = ((first.0.x - u.x) / round).round() as i32;
                    u.x += k as f32 * round;
                }
                *had.entry((i, k, (round * 50.0) as u8)).or_insert_with(|| {
                    out.push(Corner { uv: u, ..corners[i as usize].clone() });
                    out.len() as u32 - 1
                })
            })
        })
        .collect();
    (out, tris)
}

/// How a close garment's cloth lies: round the trunk (across from the middle of her back), along each sleeve or leg.
fn trunk_and_sleeves(d: &Dummy) -> impl Fn(Vec3) -> (Vec2, f32) + '_ {
    let arm = d.shoulder;
    move |p| {
        if p.x.abs() > arm.x + 0.02 {
            let a = (p.z - arm.z).atan2(p.y - arm.y);
            (vec2(a / TAU * 0.4, p.x.abs() * -1.0 + 1.0), 0.4)
        } else {
            let a = p.x.atan2(p.z);
            (vec2(a / TAU, p.y), 1.0)
        }
    }
}

fn legs_way(d: &Dummy) -> impl Fn(Vec3) -> (Vec2, f32) + '_ {
    move |p| {
        if p.y > d.crotch {
            (vec2(p.x.atan2(p.z) / TAU, p.y), 1.0)
        } else {
            let x = p.x - d.ankle.x * p.x.signum();
            (vec2(x.atan2(p.z) / TAU * 0.5, p.y), 0.5)
        }
    }
}

// ---------------------------------------------------------------------------------------------------- the pieces

/// How a sleeve goes: how far down the arm it ends (0 the shoulder, 1 the wrist), how loose it is up there, at the
/// elbow and at its end (metres off the arm), and whether it's gathered into a cuff.
#[derive(Clone, Copy, Debug)]
pub struct Sleeve {
    pub to: f32,
    pub loose: [f32; 3],
    pub cuff: Option<Stuff>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Neckline {
    /// Close round the neck.
    Round,
    /// Open in a point, this deep (metres).
    Vee(f32),
    Square,
    /// A standing collar.
    High,
    /// One side laid over the other, open to a point: robes and wrap jackets.
    Wrap,
}

#[derive(Clone, Copy, Debug)]
pub struct Top {
    pub cloth: Stuff,
    pub trim: Stuff,
    pub sleeve: Option<Sleeve>,
    pub neck: Neckline,
    /// Where it ends: 0 at the waist, 1 at the hips.
    pub hem: f32,
    /// How loose round the trunk (metres).
    pub loose: f32,
    /// Off the skin (metres): more for what goes over something else.
    pub over: f32,
    /// Down the front: buttons, or laces.
    pub front: Front,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Front {
    Plain,
    Buttons,
    Laces,
    /// Hangs open this wide at the hem (metres each side of the middle), as a vest or a coat.
    Open(f32),
}

fn neck_keep(d: &Dummy, n: Neckline) -> impl Fn(Vec3) -> f32 + '_ {
    neckline(d.neck, n)
}

/// Where a garment is kept (over 0) round the neck, whose foot is at `neck`.
fn neckline(neck: Vec3, n: Neckline) -> impl Fn(Vec3) -> f32 {
    move |p| {
        let front = smooth(-0.02, 0.05, p.z - neck.z);
        let across = p.x.abs();
        let base = neck.y - 0.012 - 0.045 * front;
        // (a circle round the neck, tilted forward)
        let round = |low: f32, wide: f32| ((across / wide).powi(2) + ((p.z - neck.z - 0.005) / (wide * 0.95)).powi(2)).sqrt() - 1.0 + ((low - p.y) * 9.0).max(0.0);
        // (never up on the head: the back of the skull is outside the circle too)
        let head = neck.y + 0.062 - p.y;
        let k: f32 = match n {
            Neckline::Round => round(base, 0.075) * 0.06,
            Neckline::High => (neck.y + 0.038 - p.y).min(0.3),
            Neckline::Vee(deep) => {
                let v = (base - deep + across * (deep / 0.060) - p.y) * 0.5;
                (round(base, 0.074) * 0.06).min(if p.z > neck.z + 0.005 { v } else { 1.0 })
            }
            Neckline::Square => {
                let open = if front > 0.4 { (across - 0.092).max(neck.y - 0.115 - p.y) } else { 1.0 };
                (round(base, 0.082) * 0.06).min(open)
            }
            Neckline::Wrap => {
                let deep = 0.17;
                let v = (across / 0.075) * deep - (p.y - (base - deep));
                (round(base, 0.076) * 0.06).min(if front > 0.4 && p.y > base - deep { v * 0.35 } else { 1.0 })
            }
        };
        k.min(head)
    }
}

/// A shirt, blouse, jacket, doublet, vest: anything cut close round the trunk, with or without sleeves.
pub fn top(d: &Dummy, g: &mut Garment, t: &Top) {
    let hem = mix(d.waist - 0.02, d.hip - 0.035, t.hem);
    let neck = neck_keep(d, t.neck);
    let sleeve_end = t.sleeve.map(|s| s.to).unwrap_or(-0.10);
    let open = if let Front::Open(w) = t.front { w } else { 0.0 };
    let keep = |s: &Spot| -> f32 {
        let trunk = s.p.y - hem;
        let arm = (sleeve_end - s.arm) * (d.wrist.x - d.shoulder.x);
        let mut k = trunk.min(neck(s.p));
        // (hands and the arm's way out: a sleeve ends across the arm; an armhole follows the shoulder)
        k = k.min(if t.sleeve.is_some() { arm } else { arm + (s.p.y - d.shoulder.y) * 0.25 });
        if open > 0.0 && s.p.z > d.neck.z + 0.02 {
            let wide = open * mix(0.35, 1.0, smooth(d.neck.y - 0.05, hem, s.p.y));
            k = k.min(s.p.x.abs() - wide);
        }
        k
    };
    let folds = 0.004 + t.loose * 0.10;
    let shape = |s: &Spot, p: Vec3| -> Vec3 {
        let mut p = p;
        if s.arm > -0.12 {
            // the sleeve: let out round the arm, more of it hanging under the arm than over it
            let Some(sl) = t.sleeve else { return p };
            let along = s.arm.clamp(0.0, 1.0);
            let e = d.elbow;
            let loose = if along < e { mix(sl.loose[0], sl.loose[1], along / e) } else { mix(sl.loose[1], sl.loose[2], (along - e) / (sl.to - e).max(0.05)) };
            let mut loose = loose * smooth(-0.12, 0.08, s.arm);
            if sl.cuff.is_some() {
                // gathered in at the cuff
                loose *= 1.0 - smooth(sl.to - 0.16, sl.to - 0.015, s.arm) * 0.92;
            }
            let axis = vec3(p.x, d.shoulder.y, d.shoulder.z);
            let r = (p - axis).normalize_or(Vec3::Y);
            let around = r.z.atan2(r.y);
            let creases = wave(along * 26.0 + around * 1.5, 2.0 + s.side) * smooth(0.18, 0.05, (along - e).abs()) * 0.006 + wave(around * 6.0, along * 2.0) * loose * 0.16;
            p += r * (loose * (1.0 - 0.35 * r.y.max(0.0)) + creases * smooth(-0.05, 0.12, s.arm));
        }
        // the trunk: hanging from the chest rather than following the waist
        let on = 1.0 - smooth(-0.22, -0.04, s.arm);
        if on > 0.0 {
            let a = p.x.atan2(p.z - d.out(p.y, 0.0).1.y);
            let (r0, mid) = d.out(p.y, a);
            let from = vec2(p.x, p.z) - mid;
            let r = from.length().max(1e-4);
            let below = smooth(d.chest + 0.04, d.waist, p.y);
            let chest = d.out(d.chest - 0.02, a).0;
            let hang = mix(r, r0.max(mix(r0, chest, 0.72)) + t.over, below * (t.loose * 22.0).min(1.0));
            let want = hang + t.loose * below + wave(a * 7.0 + p.y * 9.0, 1.0) * folds * below;
            let out = from * (mix(r, want.max(r), on) / r) + mid;
            (p.x, p.z) = (out.x, out.y);
        }
        p
    };
    let (c, tr, loops) = shell(d, &Shell { keep: &keep, off: t.over, soften: if t.loose > 0.012 { 9 } else { 4 }, shape: &shape });
    let edges: Vec<Vec<Corner>> = loops.iter().map(|l| l.iter().map(|i| c[*i].clone()).collect()).collect();
    let (c, tr) = laid(c, tr, &trunk_and_sleeves(d));
    g.add(t.cloth, c, tr);
    for e in &edges {
        let mid = e.iter().map(|c| c.p).sum::<Vec3>() / e.len() as f32;
        let hem_edge = mid.y < d.waist + 0.03 && mid.x.abs() < 0.05;
        let r = if hem_edge { 0.0035 } else { 0.0045 };
        g.cord(t.trim, e, r, true);
        // cuffs, turned back
        if let (Some(cuff), true) = (t.sleeve.and_then(|s| s.cuff), mid.x.abs() > d.shoulder.x + 0.05) {
            let side = mid.x.signum();
            let axis = vec3(0.0, d.shoulder.y, d.shoulder.z);
            let r = e.iter().map(|c| vec2(c.p.y - axis.y, c.p.z - axis.z).length()).fold(0.0, f32::max) + 0.004;
            let x1 = mid.x.abs() + 0.004;
            let bend = d.bend(mid);
            for (i, x) in [x1, x1 - 0.045].iter().enumerate() {
                let ring: Vec<Corner> = (0..20).map(|k| { let a = k as f32 / 20.0 * TAU; Corner { p: vec3(side * x, axis.y + a.cos() * (r + 0.0015), axis.z + a.sin() * (r + 0.0015)), uv: Vec2::ZERO, bend: bend.clone() } }).collect();
                g.cord(if i == 0 { t.trim } else { cuff }, &ring, 0.0028, true);
            }
            g.sheet(cuff, 5, 24, true, &|row, k| {
                let a = k as f32 / 24.0 * TAU;
                let f = row as f32 / 4.0;
                let x = x1 - 0.045 * f;
                let r = r + 0.0015 * (f * PI).sin();
                Corner { p: vec3(side * x, axis.y + a.cos() * r, axis.z + a.sin() * r * side), uv: vec2(a / TAU * 0.3, x), bend: d.bend(vec3(side * x, axis.y, axis.z)) }
            });
        }
    }
    // the front's closing
    let line = |x: f32, y0: f32, y1: f32, n: usize, lift: f32| -> Vec<Corner> {
        (0..n)
            .map(|k| {
                let y = mix(y0, y1, k as f32 / (n - 1) as f32);
                let p = front_of(d, x, y, &shape, t.over) + Vec3::Z * lift;
                Corner { p, uv: vec2(x, y), bend: d.bend(p) }
            })
            .collect()
    };
    let y_top = match t.neck { Neckline::Vee(v) => d.neck.y - 0.075 - v, Neckline::Square => d.neck.y - 0.13, Neckline::Wrap => d.neck.y - 0.22, Neckline::High => d.neck.y - 0.01, _ => d.neck.y - 0.07 };
    match t.front {
        Front::Buttons => {
            g.cord(t.trim, &line(0.0, y_top, hem + 0.006, 24, 0.0015), 0.0026, false);
            let n = ((y_top - hem) / 0.062).round().max(2.0) as usize;
            for c in line(0.017, y_top - 0.02, hem + 0.03, n, 0.003) {
                button(g, &c, 0.0085);
            }
        }
        Front::Laces => {
            let y1 = mix(y_top, hem, 0.72);
            for x in [-0.022f32, 0.022] {
                g.cord(t.trim, &line(x, y_top, y1, 16, 0.002), 0.0034, false);
            }
            let n = ((y_top - y1) / 0.034).round().max(2.0) as usize;
            for k in 0..n {
                let (ya, yb) = (mix(y_top, y1, k as f32 / n as f32), mix(y_top, y1, (k + 1) as f32 / n as f32));
                for s in [-1.0f32, 1.0] {
                    let a = &line(0.022 * s, ya, ya - 0.001, 2, 0.006)[0];
                    let b = &line(-0.022 * s, yb, yb - 0.001, 2, 0.006)[0];
                    let mid = Corner { p: (a.p + b.p) / 2.0 + Vec3::Z * 0.003, ..a.clone() };
                    g.cord(Stuff::Leather, &[a.clone(), mid, b.clone()], 0.0019, false);
                }
            }
        }
        _ => {}
    }
    if let Neckline::High = t.neck {
        // the collar's own band, standing off the neck
        let y0 = d.neck.y - 0.012;
        g.sheet(t.trim, 5, 28, true, &|row, k| {
            let f = row as f32 / 4.0;
            let a = k as f32 / 28.0 * TAU;
            let (r, mid) = d.out(y0 + f * 0.04, a);
            let r = r + 0.010 + 0.004 * f;
            let p = vec3(mid.x + a.sin() * r, y0 + f * 0.045 - 0.012 * a.cos().max(0.0), mid.y + a.cos() * r);
            Corner { p, uv: vec2(a / TAU * 0.4, f * 0.045), bend: d.bend(p) }
        });
    }
    if let Neckline::Wrap = t.neck {
        // the wide band of a robe's collar, her left over her right
        for s in [-1.0f32, 1.0] {
            let over = if s > 0.0 { 0.004 } else { 0.0 };
            let path: Vec<Vec3> = (0..18)
                .map(|k| {
                    let f = k as f32 / 17.0;
                    // from behind the neck, over the shoulder, down across to the other side of the waist
                    if f < 0.35 {
                        let a = PI * (1.0 - f / 0.35 * 0.62);
                        let (r, mid) = d.out(d.neck.y - 0.02, a);
                        vec3(s * (mid.x + a.sin() * (r + 0.012)), d.neck.y + mix(0.006, -0.018, f / 0.35), mid.y + a.cos() * (r + 0.010))
                    } else {
                        let g = (f - 0.35) / 0.65;
                        let x = s * mix(0.066, -0.055, g);
                        let y = mix(d.neck.y - 0.022, d.waist + 0.01, g);
                        front_of(d, x, y, &shape, t.over) + Vec3::Z * (0.004 + over)
                    }
                })
                .collect();
            g.sheet(t.trim, path.len(), 4, false, &|r, k| {
                let way = (path[(r + 1).min(path.len() - 1)] - path[r.saturating_sub(1)]).normalize_or(Vec3::Y);
                let out = vec3(path[r].x * 0.4, 0.0, path[r].z - d.neck.z).normalize_or(Vec3::Z);
                let side = way.cross(out).normalize_or(Vec3::X) * -s;
                let f = k as f32 / 3.0 - 0.5;
                let p = path[r] + side * f * 0.040 + out * 0.003 * (1.0 - (2.0 * f).powi(2));
                Corner { p, uv: vec2(f * 0.04, r as f32 * 0.03), bend: d.bend(p) }
            });
        }
    }
}

/// The cloth's front at x across and y up (as `shape` lets it out).
fn front_of(d: &Dummy, x: f32, y: f32, shape: &dyn Fn(&Spot, Vec3) -> Vec3, over: f32) -> Vec3 {
    let mut best: Option<(f32, usize)> = None;
    for (i, p) in d.pos.iter().enumerate() {
        if d.normal[i].z > 0.15 && (p.y - y).abs() < 0.05 && (p.x - x).abs() < 0.05 {
            let e = (p.x - x).powi(2) + (p.y - y).powi(2);
            if best.is_none_or(|b| e < b.0) {
                best = Some((e, i));
            }
        }
    }
    let a = x.atan2(0.1);
    let (r, mid) = d.out(y, a);
    let hull = mid.y + a.cos() * r;
    let z = best.map(|(_, i)| d.pos[i].z).unwrap_or(hull).max(hull - 0.03);
    let s = Spot { p: vec3(x, y, z), n: Vec3::Z, arm: -1.0, side: 1.0 };
    shape(&s, vec3(x, y, z.max(hull * 0.5 + z * 0.5) + over))
}

fn button(g: &mut Garment, at: &Corner, r: f32) {
    let b = at.bend.clone();
    g.sheet(Stuff::Gold, 4, 10, true, &|row, k| {
        let a = k as f32 / 10.0 * TAU;
        let (rr, z) = [(1.0, 0.0), (1.0, 0.35), (0.72, 0.62), (0.0, 0.5)][row];
        Corner { p: at.p + vec3(a.cos() * r * rr, -a.sin() * r * rr, z * r), uv: vec2(0.1, 0.1), bend: b.clone() }
    });
}

/// Trousers: how far down (0 the hips, 1 the ankle), how loose at the thigh, knee and end; gathered at the end or not.
pub fn trousers(d: &Dummy, g: &mut Garment, cloth: Stuff, trim: Stuff, to: f32, loose: [f32; 3], gathered: bool) {
    let low = mix(d.crotch, d.ankle.y + 0.01, to);
    let keep = |s: &Spot| (s.p.y - low).min(d.waist + 0.005 - s.p.y);
    let shape = |s: &Spot, p: Vec3| {
        let f = ((d.crotch + 0.06 - s.p.y) / (d.crotch + 0.06 - low)).clamp(0.0, 1.0);
        let l = if f < 0.5 { mix(loose[0], loose[1], f * 2.0) } else { mix(loose[1], loose[2], f * 2.0 - 1.0) };
        let l = l * smooth(d.hip + 0.05, d.crotch - 0.05, s.p.y) * if gathered { 1.0 - smooth(low + 0.09, low + 0.005, s.p.y) * 0.93 } else { 1.0 };
        let x = d.ankle.x * s.side;
        let axis = vec3(x, p.y, mix(d.ankle.z + 0.01, 0.0, ((p.y - d.knee) / (d.hip - d.knee)).clamp(0.0, 1.0)));
        let r = (p - axis).normalize_or(Vec3::Z);
        let a = r.x.atan2(r.z);
        // (the two legs' cloth doesn't go through each other)
        let inward = (-r.x * s.side).max(0.0);
        let room = (p.x.abs() - 0.002).max(0.0);
        let push = (l * (1.0 - 0.25 * inward)).min(mix(1.0, room / inward.max(0.05), inward));
        let knee = smooth(0.12, 0.02, (p.y - d.knee).abs());
        let q = p + r * (push + wave(a * 5.0 + p.y * 7.0, s.side) * l * 0.13 + wave(p.y * 70.0 + a, 4.0) * 0.004 * knee * (1.0 + l * 20.0).min(2.0));
        if q.x * s.side < 0.001 { vec3(0.001 * s.side, q.y, q.z) } else { q }
    };
    let (c, tr, loops) = shell(d, &Shell { keep: &keep, off: 0.006, soften: 7, shape: &shape });
    let edges: Vec<Vec<Corner>> = loops.iter().map(|l| l.iter().map(|i| c[*i].clone()).collect()).collect();
    let (c, tr) = laid(c, tr, &legs_way(d));
    g.add(cloth, c, tr);
    for e in &edges {
        g.cord(trim, e, 0.0045, true);
    }
}

/// Something that hangs from the waist (or the chest) down: skirts, gowns, robes, the skirts of a tunic or a coat.
#[derive(Clone, Copy, Debug)]
pub struct Skirt {
    pub cloth: Stuff,
    pub trim: Stuff,
    /// From this height to this one (metres).
    pub from: f32,
    pub to: f32,
    /// How much wider it is at the foot than her outline (metres), and off her at the top.
    pub flare: f32,
    pub off: f32,
    /// How many pleats go round, and how deep at the foot (metres).
    pub pleats: f32,
    pub deep: f32,
    /// Sharp folds (a pleated skirt) or round ones (a hanging one): 0 round, 1 sharp.
    pub sharp: f32,
    /// Open down the front (radians each side at the foot): coats, robes.
    pub open: f32,
    /// Slits up the sides, as high as this share of it.
    pub slits: f32,
}

pub fn skirt(d: &Dummy, g: &mut Garment, s: &Skirt) {
    let rows = (((s.from - s.to) / 0.045).round() as usize).clamp(4, 24);
    let cols = ((s.pleats * if s.sharp > 0.5 { 4.0 } else { 5.0 }) as usize).clamp(48, 128);
    // how far out the body is at each height, never less than above it (cloth falls straight)
    let span = (s.from - s.to).max(0.01);
    let at = move |row: f32, k: f32| -> Vec3 {
        let f = row;
        let y = s.from - span * f;
        let a = if s.open > 0.0 { mix(-PI + 1e-4, PI, k) } else { k * TAU };
        // (an open front: the angle squeezed toward the back, more toward the foot; k runs from behind round her)
        let a = if s.open > 0.0 {
            let gap = s.open * mix(0.35, 1.0, f);
            // from one front edge round behind to the other
            gap + (TAU - 2.0 * gap) * k
        } else {
            a
        };
        let mut r = d.out(y, a).0;
        let steps = 10;
        for i in 0..steps {
            let yy = mix(s.from, y, i as f32 / steps as f32);
            let drop = (yy - y) * 0.06;
            r = r.max(d.out(yy, a).0 - drop);
        }
        let mid = d.out(s.from, 0.0).1.lerp(d.out(y, 0.0).1, 0.35);
        let fall = f.powf(1.15);
        let turn = a * s.pleats;
        let round = turn.sin() * 0.7 + (a * (s.pleats * 0.5 + 1.0).round() + 1.0).sin() * 0.3;
        let edge = 1.0 - 2.0 * ((turn / TAU).rem_euclid(1.0) * 1.0 - 0.0).min(1.0);
        let fold = mix(round, edge * 0.8, s.sharp);
        let r = r + s.off + s.flare * fall + fold * s.deep * smooth(0.0, 0.55, f) + fold * s.deep * 0.12;
        vec3(mid.x + a.sin() * r, y + fold * s.deep * 0.10 * fall, mid.y + a.cos() * r)
    };
    let closed = s.open <= 0.0;
    let wide = d.out(s.from, 0.0).0 * TAU + s.flare * 3.0;
    let corner = |f: f32, k: f32| {
        let p = at(f, k);
        Corner { p, uv: vec2(k * wide, (1.0 - f) * span), bend: d.hang(p) }
    };
    let n = cols + usize::from(!closed);
    if s.slits > 0.0 {
        // two halves, parted at the sides from the slit's top down
        for half in 0..2 {
            let m = cols / 2;
            g.sheet(s.cloth, rows + 1, m + 1, false, &|r, k| {
                let f = r as f32 / rows as f32;
                let part = 0.045 * smooth(1.0 - s.slits, 1.0, f);
                let mut u = k as f32 / m as f32;
                u = part + (1.0 - 2.0 * part) * u;
                corner(f, 0.25 + (half as f32 + u) * 0.5)
            });
            let line: Vec<Corner> = (0..=m).map(|k| { let part = 0.045; corner(1.0, 0.25 + (half as f32 + part + (1.0 - 2.0 * part) * k as f32 / m as f32) * 0.5) }).collect();
            g.cord(s.trim, &line, 0.004, false);
        }
        return;
    }
    g.sheet(s.cloth, rows + 1, if closed { cols } else { n }, closed, &|r, k| corner(r as f32 / rows as f32, k as f32 / cols as f32));
    let foot: Vec<Corner> = (0..if closed { cols } else { cols + 1 }).map(|k| corner(1.0, k as f32 / cols as f32)).collect();
    g.cord(s.trim, &foot, 0.0045, closed);
    if !closed {
        for k in [0.0, 1.0] {
            let side: Vec<Corner> = (0..=rows).map(|r| corner(r as f32 / rows as f32, k)).collect();
            g.cord(s.trim, &side, 0.0045, false);
        }
    }
}

/// A gathered strip: a ruffle or flounce round her at a height.
pub fn ruffle(d: &Dummy, g: &mut Garment, s: Stuff, y: f32, out: f32, deep: f32, waves: f32) {
    let cols = 120;
    g.sheet(s, 4, cols, true, &|r, k| {
        let f = r as f32 / 3.0;
        let a = k as f32 / cols as f32 * TAU;
        let (r0, mid) = d.out(y, a);
        let w = (a * waves).sin();
        let r = r0 + out + f * deep * 0.45 + w * 0.013 * f;
        let p = vec3(mid.x + a.sin() * r, y - f * deep + w * 0.004 * f, mid.y + a.cos() * r);
        Corner { p, uv: vec2(a / TAU * 1.6, -f * deep), bend: d.hang(p) }
    });
}

/// A belt or sash at a height: how wide, how thick, with a buckle, a pouch, or a sash's tails.
pub fn belt(d: &Dummy, g: &mut Garment, s: Stuff, y: f32, off: f32, wide: f32, buckle: bool, tails: bool, pouch: bool) {
    let ring = |y: f32, a: f32, more: f32| {
        let (r0, mid) = d.out(y, a);
        let r = r0.max(d.out(y + 0.03, a).0 - 0.006).max(d.out(y - 0.03, a).0 - 0.006) + off + more;
        // (worn a little lower in front)
        vec3(mid.x + a.sin() * r, y - 0.012 * a.cos(), mid.y + a.cos() * r)
    };
    let cols = 60;
    let n = if tails { 7 } else { 5 };
    g.sheet(s, n, cols, true, &|r, k| {
        let f = r as f32 / (n - 1) as f32;
        let a = k as f32 / cols as f32 * TAU;
        let puff = if tails { 0.004 * (f * PI * 3.0).sin().abs() + 0.003 * wave(a * 3.0 + f * 5.0, 3.0) } else { 0.0022 * (1.0 - (2.0 * f - 1.0).powi(8)) };
        let p = ring(y + wide * (0.5 - f), a, puff);
        Corner { p, uv: vec2(a / TAU * 0.9, f * wide), bend: d.bend(p) }
    });
    if !tails {
        for e in [-0.5f32, 0.5] {
            let line: Vec<Corner> = (0..cols).map(|k| { let p = ring(y + wide * e * 0.94, k as f32 / cols as f32 * TAU, 0.0015); Corner { p, uv: Vec2::ZERO, bend: d.bend(p) } }).collect();
            g.cord(s, &line, 0.0022, true);
        }
    }
    let front = ring(y, 0.0, 0.004);
    let bend = d.bend(front);
    if buckle {
        let h = wide * 0.72;
        let square: Vec<Corner> = (0..24)
            .map(|k| {
                let a = k as f32 / 24.0 * TAU;
                let (c, s) = (a.cos(), a.sin());
                let m = (c.abs().powi(4) + s.abs().powi(4)).powf(0.25);
                Corner { p: front + vec3(c / m * h * 0.92, s / m * h * 0.80, 0.002 - (c / m * h).powi(2) * 2.0), uv: vec2(0.1, 0.1), bend: bend.clone() }
            })
            .collect();
        g.cord(Stuff::Gold, &square, 0.0042, true);
        let pin = [Corner { p: front + vec3(-h * 0.8, 0.0, 0.003), uv: Vec2::ZERO, bend: bend.clone() }, Corner { p: front + vec3(0.0, 0.0, 0.007), uv: Vec2::ZERO, bend: bend.clone() }, Corner { p: front + vec3(h * 0.8, 0.0, 0.003), uv: Vec2::ZERO, bend: bend.clone() }];
        g.cord(Stuff::Gold, &pin, 0.0028, false);
        // the strap's end hanging through
        g.sheet(s, 8, 3, false, &|r, k| {
            let f = r as f32 / 7.0;
            let x = h * 0.9 + (k as f32 - 1.0) * wide * 0.40 * (1.0 - smooth(0.8, 1.0, f) * 0.7);
            let p = ring(y - f * 0.095, 0.0, 0.007) + vec3(x + f * 0.02, 0.0, 0.003 * (f * 6.0).sin());
            Corner { p, uv: vec2(k as f32 * 0.02, f * 0.095), bend: d.hang(p) }
        });
    }
    if tails {
        for (x, long, lean) in [(0.05f32, 0.34f32, 0.03f32), (0.085, 0.27, 0.075)] {
            g.sheet(s, 12, 6, false, &|r, k| {
                let f = r as f32 / 11.0;
                let u = k as f32 / 5.0 - 0.5;
                let w = mix(0.035, 0.085, smooth(0.0, 0.7, f));
                let yy = y - f * long;
                let a = (x + lean * f + u * w) / 0.16;
                let p = ring(yy.max(0.3), a, 0.012 + 0.006 * wave(u * 9.0, f * 2.0) + 0.012 * f);
                Corner { p: vec3(p.x, yy, p.z), uv: vec2(u * w, f * long), bend: d.hang(p) }
            });
        }
        // the knot
        let k0 = ring(y, 0.32, 0.012);
        ball(g, s, k0, vec3(0.026, 0.022, 0.018), &d.bend(k0));
    }
    if pouch {
        let p0 = ring(y - 0.075, -0.95, 0.034);
        let b = d.hang(p0);
        let out = vec3(p0.x, 0.0, p0.z).normalize_or(Vec3::X);
        let side = Vec3::Y.cross(out);
        boxy(g, Stuff::Leather, p0, side * 0.052, Vec3::Y * 0.058, out * 0.026, 0.014, &b);
        // its flap and catch
        let f0 = p0 + Vec3::Y * 0.024 + out * 0.004;
        boxy(g, Stuff::Leather, f0, side * 0.055, Vec3::Y * 0.036, out * 0.028, 0.012, &b);
        button(g, &Corner { p: p0 + out * 0.033 - Vec3::Y * 0.004, uv: Vec2::ZERO, bend: b }, 0.007);
    }
}

fn ball(g: &mut Garment, s: Stuff, c: Vec3, r: Vec3, bend: &[(usize, f32)]) {
    g.sheet(s, 9, 12, true, &|row, k| {
        let (v, u) = (row as f32 / 8.0 * PI, k as f32 / 12.0 * TAU);
        Corner { p: c + vec3(v.sin() * u.sin(), v.cos(), v.sin() * u.cos()) * r, uv: vec2(u * 0.02, v * 0.02), bend: bend.to_vec() }
    });
}

/// A box with rounded corners: `x`, `y`, `z` its half sides.
fn boxy(g: &mut Garment, s: Stuff, c: Vec3, x: Vec3, y: Vec3, z: Vec3, round: f32, bend: &[(usize, f32)]) {
    let (lx, ly, lz) = (x.length(), y.length(), z.length());
    let (ux, uy, uz) = (x / lx, y / ly, z / lz);
    g.sheet(s, 11, 24, true, &|row, k| {
        let (v, u) = (row as f32 / 10.0 * PI, k as f32 / 24.0 * TAU);
        let n = vec3(v.sin() * u.sin(), v.cos(), v.sin() * u.cos());
        let sq = |a: f32| a.signum() * a.abs().powf(0.35);
        let q = vec3(sq(n.x), sq(n.y), sq(n.z));
        let q = q / q.abs().max_element().max(1e-4);
        let core = vec3(lx, ly, lz) - round;
        let p = (q * core.max(Vec3::ZERO)) + n * round;
        Corner { p: c + ux * p.x + uy * p.y + uz * p.z, uv: vec2(p.x + p.z, p.y), bend: bend.to_vec() }
    });
}

/// Boots or shoes: up to this height (metres), how loose the shaft is, a heel this high, a turned-down cuff or not.
pub fn boots(d: &Dummy, g: &mut Garment, s: Stuff, up: f32, loose: f32, heel: f32, cuff: Option<Stuff>, straps: usize) {
    let sole = 0.012;
    let keep = |q: &Spot| up - q.p.y;
    let shape = |q: &Spot, p: Vec3| {
        let x = d.ankle.x * q.side;
        let mut p = p;
        // a foot's shape, not toes: round in front, a little longer than the foot
        if q.p.y < d.ankle.y {
            let low = 1.0 - smooth(0.02, d.ankle.y, q.p.y);
            let fwd = (p.z - d.ankle.z - 0.06).max(0.0);
            p.x = x + (p.x - x) * (1.0 + 0.05 * low - fwd * 0.9 * low);
            p.z += 0.012 * low * smooth(0.0, 0.1, fwd);
            p.y = p.y.max(sole * 0.6);
        }
        let axis = vec3(x, p.y, d.ankle.z + 0.012);
        let r = (p - axis).normalize_or(Vec3::Z);
        let l = loose * smooth(d.ankle.y + 0.02, d.ankle.y + 0.16, p.y);
        let creases = wave(p.y * 85.0 + r.x * 2.0, 2.0 + q.side) * 0.0035 * smooth(0.09, 0.0, (p.y - d.ankle.y - 0.035).abs());
        p + r * (l + creases)
    };
    let (c, tr, loops) = shell(d, &Shell { keep: &keep, off: 0.0075, soften: 12, shape: &shape });
    let edges: Vec<Vec<Corner>> = loops.iter().map(|l| l.iter().map(|i| c[*i].clone()).collect()).collect();
    let (c, tr) = laid(c, tr, &legs_way(d));
    g.add(s, c.clone(), tr);
    for e in &edges {
        // (the body's own feet aren't closed underneath)
        if e.iter().map(|c| c.p.y).sum::<f32>() / (e.len() as f32) < up - 0.05 {
            continue;
        }
        g.cord(s, e, 0.005, true);
        if let Some(cf) = cuff {
            let side = if e[0].p.x > 0.0 { 1.0 } else { -1.0 };
            let mid = e.iter().map(|c| c.p).sum::<Vec3>() / e.len() as f32;
            let r = |a: f32| {
                let way = vec3(a.sin(), 0.0, a.cos());
                e.iter().map(|c| (c.p - mid).dot(way)).fold(0.0, f32::max)
            };
            let _ = side;
            g.sheet(cf, 6, 28, true, &|row, k| {
                let f = row as f32 / 5.0;
                let a = k as f32 / 28.0 * TAU;
                let rr = r(a) + 0.006 + 0.012 * (f * PI * 0.55).sin();
                let p = mid + vec3(a.sin() * rr, 0.005 - f * 0.062, a.cos() * rr);
                Corner { p, uv: vec2(a / TAU * 0.4, f * 0.062), bend: d.bend(p) }
            });
        }
    }
    for side in [1.0f32, -1.0] {
        // the sole: the foot's outline, and the heel
        let foot: Vec<Vec2> = hull(c.iter().filter(|c| c.p.x * side > 0.0 && c.p.y < 0.05).map(|c| vec2(c.p.x, c.p.z)).collect());
        if foot.len() < 3 {
            continue;
        }
        let mid = foot.iter().copied().sum::<Vec2>() / foot.len() as f32;
        let back = foot.iter().map(|p| p.y).fold(f32::MAX, f32::min);
        let m = 32;
        let rim = |k: usize, grow: f32| {
            let a = k as f32 / m as f32 * TAU;
            let way = vec2(a.sin(), a.cos());
            let mut r = 0.0f32;
            for i in 0..foot.len() {
                let (p, q) = (foot[i] - mid, foot[(i + 1) % foot.len()] - mid);
                let den = way.perp_dot(q - p);
                if den.abs() > 1e-9 {
                    let (t, u) = (p.perp_dot(q - p) / den, p.perp_dot(way) / den);
                    if t > 0.0 && (-1e-3..=1.001).contains(&u) {
                        r = r.max(t);
                    }
                }
            }
            mid + way * (r + grow)
        };
        let dark = Stuff::Leather;
        g.sheet(dark, 5, m, true, &|row, k| {
            let (grow, y) = [(-0.002, sole + 0.012), (0.005, sole + 0.006), (0.005, 0.0), (0.0, -0.004), (-10.0, -0.004)][row];
            let p = if grow < -1.0 { mid } else { rim(k, grow) };
            let lift = heel * smooth(back + 0.12, back + 0.05, p.y);
            let q = vec3(p.x, y + 0.0 * lift, p.y);
            Corner { p: q, uv: vec2(k as f32 * 0.02, y), bend: d.bend(q) }
        });
        for k in 0..straps {
            let y = mix(d.ankle.y + 0.03, up - 0.05, (k as f32 + 0.5) / straps as f32);
            let at = vec3(d.ankle.x * side, y, d.ankle.z + 0.012);
            let near: Vec<Vec3> = c.iter().filter(|c| c.p.x * side > 0.0 && (c.p.y - y).abs() < 0.03).map(|c| c.p).collect();
            let ring = |a: f32, more: f32| {
                let way = vec3(a.sin(), 0.0, a.cos());
                at + way * (near.iter().map(|p| (*p - at).dot(way)).fold(0.03, f32::max) + more)
            };
            g.sheet(Stuff::Leather, 4, 24, true, &|row, k| {
                let f = row as f32 / 3.0;
                let a = k as f32 / 24.0 * TAU;
                let p = ring(a, 0.0025 + 0.002 * (f * PI).sin()) + Vec3::Y * (0.5 - f) * 0.022;
                Corner { p, uv: vec2(a * 0.05, f * 0.022), bend: d.bend(p) }
            });
            let b = ring(side * 1.2, 0.006);
            boxy(g, Stuff::Gold, b, vec3(0.002, 0.0, 0.010), Vec3::Y * 0.014, vec3(0.003, 0.0, 0.0), 0.002, &d.bend(b));
        }
    }
}

/// A cape from her shoulders down her back to this height, with its clasps; a hood lying behind the neck or not.
pub fn cape(d: &Dummy, g: &mut Garment, s: Stuff, lining: Stuff, to: f32, hood: bool, short: bool) {
    // the mantle over the shoulders: the body's own surface, let out
    let reach = if short { 0.42 } else { 0.10 };
    let low = d.chest - if short { 0.02 } else { -0.03 };
    let keep = |q: &Spot| {
        let arm = (reach - q.arm) * 0.24;
        let hem = q.p.y - low - 0.035 * smooth(0.0, 0.05, q.p.z);
        let neck = (vec2(q.p.x, q.p.z - d.neck.z).length() - 0.062).min(0.1) + (d.neck.y - 0.02 - q.p.y).max(0.0);
        let front = if q.p.z > d.neck.z + 0.02 { q.p.x.abs() - mix(0.018, 0.075, smooth(d.neck.y - 0.03, low, q.p.y)) } else { 1.0 };
        // (the back of the head is the body's own skin too: a cloak stops at the neck)
        let skull = d.neck.y + 0.035 - q.p.y;
        arm.min(hem).min(neck).min(front).min(skull)
    };
    let shape = |q: &Spot, p: Vec3| {
        let r = vec3(p.x, 0.0, p.z - d.neck.z).normalize_or(Vec3::Z);
        let down = smooth(d.neck.y, low, q.p.y);
        p + r * (0.008 * down + wave(p.x.atan2(p.z) * 9.0, 2.0) * 0.004 * down) + Vec3::Y * 0.004
    };
    let (c, tr, loops) = shell(d, &Shell { keep: &keep, off: 0.022, soften: 10, shape: &shape });
    let edges: Vec<Vec<Corner>> = loops.iter().map(|l| l.iter().map(|i| c[*i].clone()).collect()).collect();
    let (c, tr) = laid(c, tr, &trunk_and_sleeves(d));
    g.add(s, c, tr);
    for e in &edges {
        g.cord(lining, e, 0.005, true);
    }
    if !short {
        // the long fall behind
        let top = d.shoulder.y - 0.035;
        let (rows, cols) = (22usize, 40usize);
        let corner = |r: f32, k: f32, back: f32| {
            let u = k * 2.0 - 1.0;
            let y = mix(top, to, r);
            let half = mix(0.185, 0.36, r.powf(0.8));
            let a = u * mix(1.05, 1.25, r);
            let base = d.out(mix(top - 0.03, d.hip, r.min(0.5) * 2.0), PI).0 + 0.03;
            let fold = (u * 14.0 + 0.6 * (r * 3.0).sin()).sin() * mix(0.006, 0.034, r) + (u * 6.0 + 1.0).sin() * 0.015 * r;
            let depth = base + 0.045 + r * 0.13 + fold;
            let mid = d.out(y.max(0.2), 0.0).1.y;
            let p = vec3(a.sin() / 1.0f32.max(a.sin().abs()) * half * (a.abs() / 1.0).min(1.0).max(0.0001).powf(0.0), y, mid - depth * (0.55 + 0.45 * a.cos()) + back);
            let p = vec3(half * u, p.y, p.z);
            let b = &d.bones;
            // its top moves with her shoulders, the rest with her back and hips
            let bend = four(vec![(b.chest, 1.0 - smooth(0.05, 0.75, r) * 0.65), (b.hips, smooth(0.05, 0.75, r) * 0.65)]);
            Corner { p, uv: vec2(u * 0.6, y), bend }
        };
        g.sheet(s, rows, cols, false, &|r, k| corner(r as f32 / (rows - 1) as f32, 1.0 - k as f32 / (cols - 1) as f32, 0.0));
        g.sheet(lining, rows, cols, false, &|r, k| corner(r as f32 / (rows - 1) as f32, k as f32 / (cols - 1) as f32, 0.004));
        let foot: Vec<Corner> = (0..cols).map(|k| corner(1.0, k as f32 / (cols - 1) as f32, 0.002)).collect();
        g.cord(lining, &foot, 0.005, false);
        for k in [0.0, 1.0] {
            let side: Vec<Corner> = (0..rows).map(|r| corner(r as f32 / (rows - 1) as f32, k, 0.002)).collect();
            g.cord(lining, &side, 0.005, false);
        }
    }
    if hood {
        // the hood thrown back: a soft roll round the neck, deep behind
        g.sheet(s, 12, 36, true, &|r, k| {
            let v = r as f32 / 11.0 * TAU;
            let a = k as f32 / 36.0 * TAU;
            let behind = smooth(0.2, 1.0, (1.0 - a.cos()) / 2.0);
            let (r0, mid) = d.out(d.neck.y - 0.02, a);
            let thick = mix(0.014, 0.052, behind);
            let ring = r0 + 0.028 + thick * 0.75;
            let up = mix(-0.030, 0.012, behind);
            let q = ring + v.cos() * thick;
            let p = vec3(mid.x + a.sin() * q, d.neck.y + up + v.sin() * thick * 0.8 - behind * 0.02, mid.y + a.cos() * q - behind * 0.02 + wave(a * 5.0 + v, 1.0) * 0.004);
            Corner { p, uv: vec2(a / TAU * 0.5, v / TAU * 0.25), bend: d.bend(vec3(0.0, d.neck.y - 0.05, d.neck.z - 0.05)) }
        });
    }
    // the clasp
    let c0 = front_of(d, 0.0, d.neck.y - 0.075, &|_, p| p, 0.026);
    let b = d.bend(c0);
    for x in [-0.036f32, 0.036] {
        ball(g, Stuff::Gold, c0 + vec3(x, 0.004, -0.002), vec3(0.013, 0.013, 0.006), &b);
    }
    let chain: Vec<Corner> = (0..9).map(|k| { let f = k as f32 / 8.0; Corner { p: c0 + vec3(mix(-0.034, 0.034, f), 0.002 - 0.012 * (f * PI).sin(), 0.003), uv: Vec2::ZERO, bend: b.clone() } }).collect();
    g.cord(Stuff::Gold, &chain, 0.0026, false);
}

/// An apron: a bib or not, tied behind.
pub fn apron(d: &Dummy, g: &mut Garment, s: Stuff, trim: Stuff, to: f32, off: f32, bib: bool) {
    let corner = |r: f32, k: f32| {
        let y = mix(d.waist, to, r);
        let a = (k * 2.0 - 1.0) * mix(0.95, 1.05, r);
        let mut rr = d.out(y, a).0;
        for i in 0..8 {
            rr = rr.max(d.out(mix(d.waist, y, i as f32 / 8.0), a).0 - 0.004);
        }
        let mid = d.out(d.waist, 0.0).1;
        let rr = rr + off + 0.03 * r + (a * 9.0).sin() * 0.007 * r;
        let p = vec3(mid.x + a.sin() * rr, y, mid.y + a.cos() * rr);
        Corner { p, uv: vec2(k * 0.5, y), bend: d.hang(p) }
    };
    g.sheet(s, 14, 25, false, &|r, k| corner(r as f32 / 13.0, k as f32 / 24.0));
    let line: Vec<Corner> = (0..14).map(|r| corner(r as f32 / 13.0, 0.0)).chain((1..25).map(|k| corner(1.0, k as f32 / 24.0))).chain((0..13).rev().map(|r| corner(r as f32 / 13.0, 1.0))).collect();
    g.cord(trim, &line, 0.0036, false);
    if bib {
        let at = |r: f32, k: f32| {
            let y = mix(d.waist, d.neck.y - 0.14, r);
            let x = (k * 2.0 - 1.0) * mix(0.125, 0.095, r);
            let p = front_of(d, x, y, &|_, p| p, off + 0.004);
            Corner { p, uv: vec2(x, y), bend: d.bend(p) }
        };
        g.sheet(s, 9, 11, false, &|r, k| at(1.0 - r as f32 / 8.0, k as f32 / 10.0));
        let line: Vec<Corner> = (0..9).map(|r| at(r as f32 / 8.0, 0.0)).chain((1..11).map(|k| at(1.0, k as f32 / 10.0))).chain((0..8).rev().map(|r| at(r as f32 / 8.0, 1.0))).collect();
        g.cord(trim, &line, 0.0034, false);
        // straps over the shoulders to the back of the waist
        for x in [-1.0f32, 1.0] {
            let path: Vec<Vec3> = (0..16)
                .map(|k| {
                    let f = k as f32 / 15.0;
                    let y = if f < 0.3 { mix(d.neck.y - 0.145, d.neck.y - 0.045, f / 0.3) } else if f < 0.5 { d.neck.y - 0.045 + 0.018 * ((f - 0.3) / 0.2 * PI).sin() } else { mix(d.neck.y - 0.045, d.waist, (f - 0.5) / 0.5) };
                    let px = x * mix(0.088, 0.075, f);
                    if f < 0.32 { front_of(d, px, y, &|_, p| p, off + 0.005) } else { back_of(d, px, y, off + 0.005).lerp(front_of(d, px, y, &|_, p| p, off + 0.005), 1.0 - smooth(0.32, 0.5, f)) + Vec3::Y * 0.012 * smooth(0.25, 0.36, f) * (1.0 - smooth(0.44, 0.56, f)) }
                })
                .collect();
            g.sheet(s, 16, 3, false, &|r, k| {
                let p = path[r] + Vec3::X * (k as f32 - 1.0) * 0.013;
                Corner { p, uv: vec2(k as f32 * 0.013, r as f32 * 0.03), bend: d.bend(p) }
            });
        }
    }
    belt(d, g, s, d.waist, off + 0.002, 0.032, false, false, false);
}

fn back_of(d: &Dummy, x: f32, y: f32, off: f32) -> Vec3 {
    let mut best: Option<(f32, Vec3)> = None;
    for (i, p) in d.pos.iter().enumerate() {
        if d.normal[i].z < -0.15 && (p.y - y).abs() < 0.05 && (p.x - x).abs() < 0.05 {
            let e = (p.x - x).powi(2) + (p.y - y).powi(2);
            if best.is_none_or(|b| e < b.0) {
                best = Some((e, *p));
            }
        }
    }
    vec3(x, y, best.map(|b| b.1.z).unwrap_or(-0.08) - off)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hat {
    /// A wide straw hat with a ribbon.
    Straw,
    /// Tall, bent at the tip, a wide brim.
    Witch,
    Beret,
    /// A cloth wound round the head.
    Turban,
    /// A cloth tied over the hair, its corner behind.
    Kerchief,
    /// A soft cap with a brim turned up on one side and a feather.
    Feathered,
    /// A round fur hat.
    FurCap,
    /// A thin gold band with a stone.
    Circlet,
}

pub fn hat(d: &Dummy, g: &mut Garment, h: Hat, s: Stuff, trim: Stuff) {
    let (lo, hi) = d.head;
    let half = vec3((hi.x - lo.x) / 2.0, 0.0, (hi.z - lo.z) / 2.0);
    let top = hi.y;
    let c = vec3((lo.x + hi.x) / 2.0, 0.0, (lo.z + hi.z) / 2.0);
    let bend = vec![(d.bones.head, 1.0)];
    // round the hair as well: that much out from the skull
    let room = 0.034;
    let (rx, rz) = (half.x + room, half.z + room);
    let brow = top - 0.075;
    // a turned shape round the head: (how far out against the head, height, back tilt)
    let mut turned = |s: Stuff, prof: &[(f32, f32)], cols: usize, bump: &dyn Fn(f32, f32) -> Vec3| {
        let n = prof.len();
        g.sheet(s, n, cols, true, &|r, k| {
            let a = k as f32 / cols as f32 * TAU;
            let (q, y) = prof[r];
            let p = vec3(c.x + a.sin() * rx * q, y - 0.022 * (1.0 - a.cos()) * 0.5 * q.min(1.4), c.z + a.cos() * rz * q) + bump(a, r as f32 / (n - 1) as f32);
            Corner { p, uv: vec2(a / TAU * 0.7, r as f32 / n as f32 * 0.35), bend: bend.clone() }
        });
    };
    match h {
        Hat::Straw => {
            turned(s, &[(0.0, top + 0.055), (0.5, top + 0.052), (0.85, top + 0.040), (0.98, top + 0.012), (1.02, brow + 0.012), (1.05, brow), (1.5, brow - 0.006), (1.95, brow - 0.020), (2.2, brow - 0.034), (2.22, brow - 0.037), (2.2, brow - 0.040), (1.5, brow - 0.011), (1.03, brow - 0.004)], 48, &|a, f| Vec3::Y * (a * 3.0).sin() * 0.008 * smooth(0.5, 0.8, f));
            turned(trim, &[(1.035, brow + 0.036), (1.06, brow + 0.034), (1.07, brow + 0.010), (1.06, brow + 0.002)], 40, &|_, _| Vec3::ZERO);
        }
        Hat::Witch => {
            turned(s, &[(0.02, top + 0.33), (0.10, top + 0.29), (0.22, top + 0.23), (0.38, top + 0.165), (0.58, top + 0.10), (0.80, top + 0.045), (0.98, brow + 0.045), (1.03, brow + 0.006), (1.35, brow - 0.004), (1.85, brow - 0.012), (2.35, brow - 0.03), (2.38, brow - 0.034), (2.35, brow - 0.037), (1.4, brow - 0.010), (1.02, brow - 0.004)], 48, &|a, f| {
                let up = 1.0 - smooth(0.0, 0.42, f);
                vec3(0.03 * up * up, -0.05 * up.powi(3), -0.11 * up * up) + Vec3::Y * ((a * 2.0).sin() * 0.022 + (a * 5.0).sin() * 0.006) * smooth(0.55, 0.78, f) + vec3(a.sin(), 0.0, a.cos()) * wave(a * 3.0 + f * 18.0, 2.0) * 0.007 * smooth(0.5, 0.2, f)
            });
            turned(trim, &[(0.93, brow + 0.052), (0.985, brow + 0.050), (1.05, brow + 0.014), (1.05, brow + 0.006)], 40, &|_, _| Vec3::ZERO);
        }
        Hat::Beret => {
            turned(s, &[(0.0, top + 0.040), (0.6, top + 0.042), (1.05, top + 0.026), (1.28, top - 0.002), (1.24, top - 0.026), (1.04, brow + 0.012), (1.0, brow + 0.002)], 40, &|a, f| vec3(0.030, 0.0, -0.006) * smooth(0.9, 0.3, f) + Vec3::Y * wave(a * 4.0, 1.0) * 0.004);
            turned(trim, &[(1.0, brow + 0.018), (1.03, brow + 0.016), (1.03, brow), (1.0, brow - 0.002)], 40, &|_, _| Vec3::ZERO);
        }
        Hat::Turban => {
            turned(s, &[(0.0, top + 0.060), (0.5, top + 0.056), (0.9, top + 0.040), (1.0, top + 0.02)], 40, &|_, _| Vec3::ZERO);
            for k in 0..5 {
                let f = k as f32 / 4.0;
                let tilt = [0.22f32, -0.24, 0.12, -0.13, 0.0][k];
                let y = mix(top + 0.03, brow + 0.012, f);
                let rr = mix(0.98, 1.10, (f * PI * 0.8).sin());
                let ring: Vec<Corner> = (0..36).map(|j| { let a = j as f32 / 36.0 * TAU; Corner { p: vec3(c.x + a.sin() * rx * rr, y + tilt * a.sin() * 0.11 - 0.010 * (1.0 - a.cos()), c.z + a.cos() * rz * rr), uv: Vec2::ZERO, bend: bend.clone() } }).collect();
                g.cord(s, &ring, 0.0205, true);
            }
            let jewel = vec3(c.x, brow + 0.035, c.z + rz * 1.10 + 0.017);
            ball(g, Stuff::Gold, jewel, vec3(0.016, 0.019, 0.007), &bend);
            ball(g, trim, jewel + Vec3::Z * 0.004, vec3(0.010, 0.012, 0.007), &bend);
        }
        Hat::Kerchief => {
            turned(s, &[(0.0, top + 0.026), (0.45, top + 0.024), (0.78, top + 0.008), (0.97, top - 0.028), (1.03, brow + 0.004), (1.035, brow - 0.012), (1.0, brow - 0.016)], 40, &|a, f| vec3(a.sin(), 0.0, a.cos()) * wave(a * 6.0, 1.0) * 0.003 * f + Vec3::Y * -0.035 * smooth(-0.1, -0.9, a.cos()) * f);
            // the knot and its two ends behind
            let k0 = vec3(c.x, brow - 0.066, c.z - rz * 1.03);
            ball(g, s, k0, vec3(0.022, 0.017, 0.015), &bend);
            for x in [-1.0f32, 1.0] {
                g.sheet(s, 7, 4, false, &|r, k| {
                    let f = r as f32 / 6.0;
                    let u = k as f32 / 3.0 - 0.5;
                    let w = mix(0.018, 0.050, (f * PI * 0.62).sin());
                    Corner { p: k0 + vec3(x * (0.012 + f * 0.050) + u * w, -f * 0.085 + u * 0.01 * x, -0.008 - 0.018 * (f * 2.0).sin()), uv: vec2(u * w, f * 0.1), bend: bend.clone() }
                });
            }
        }
        Hat::Feathered => {
            turned(s, &[(0.0, top + 0.048), (0.55, top + 0.050), (0.95, top + 0.030), (1.04, brow + 0.030), (1.03, brow + 0.004), (1.25, brow - 0.006), (1.62, brow - 0.004), (1.72, brow), (1.72, brow - 0.004), (1.25, brow - 0.012), (1.02, brow - 0.004)], 44, &|a, f| Vec3::Y * smooth(0.45, 0.9, f) * (smooth(0.2, 1.0, a.sin()) * 0.085 - 0.02 * (a * 2.0).cos()) + Vec3::X * smooth(0.45, 0.9, f) * smooth(0.2, 1.0, a.sin()) * -0.030);
            turned(trim, &[(1.045, brow + 0.030), (1.065, brow + 0.027), (1.065, brow + 0.010), (1.045, brow + 0.006)], 40, &|_, _| Vec3::ZERO);
            // the feather: a quill sweeping back, its vanes either side
            let quill = |f: f32| vec3(c.x + rx * 1.06 + 0.014 * (f * 3.0).sin(), brow + 0.028 + 0.115 * (f * 1.9).sin(), c.z + 0.045 - f * 0.235);
            let line: Vec<Corner> = (0..12).map(|k| Corner { p: quill(k as f32 / 11.0), uv: Vec2::ZERO, bend: bend.clone() }).collect();
            g.cord(Stuff::Linen, &line, 0.0019, false);
            g.sheet(Stuff::Linen, 24, 5, false, &|r, k| {
                let f = r as f32 / 23.0;
                let u = k as f32 / 2.0 - 1.0;
                let w = 0.030 * (smooth(0.0, 0.18, f) * (1.0 - smooth(0.72, 1.0, f))).max(0.02) * (1.0 - 0.22 * ((r % 3) as f32 == 2.0) as i32 as f32);
                Corner { p: quill(f) + vec3(0.006 * u * u, u * w, u.abs() * -0.018), uv: vec2(u * 0.02, f * 0.2), bend: bend.clone() }
            });
        }
        Hat::FurCap => {
            turned(s, &[(0.0, top + 0.066), (0.5, top + 0.062), (0.88, top + 0.040), (1.0, top + 0.008)], 40, &|_, _| Vec3::ZERO);
            turned(Stuff::Fur, &[(0.98, top + 0.014), (1.14, top + 0.012), (1.20, brow + 0.036), (1.20, brow + 0.010), (1.12, brow - 0.010), (1.0, brow - 0.012)], 56, &|a, f| vec3(a.sin(), 0.0, a.cos()) * (wave(a * 26.0 + f * 9.0, 1.0) * 0.006));
        }
        Hat::Circlet => {
            let y = brow - 0.022;
            let ring: Vec<Corner> = (0..40).map(|j| { let a = j as f32 / 40.0 * TAU; let dip = 0.012 * (1.0 - (a.sin()).abs() * 3.0).max(0.0) * a.cos().max(0.0); Corner { p: vec3(c.x + a.sin() * (half.x + 0.022), y - dip, c.z + a.cos() * (half.z + 0.022)), uv: Vec2::ZERO, bend: bend.clone() } }).collect();
            g.cord(Stuff::Gold, &ring, 0.0036, true);
            let j = vec3(c.x, y - 0.014, c.z + half.z + 0.026);
            ball(g, Stuff::Gold, j, vec3(0.012, 0.015, 0.005), &bend);
            ball(g, trim, j + Vec3::Z * 0.003, vec3(0.008, 0.010, 0.006), &bend);
        }
    }
}

/// A scarf or shawl's roll round the neck, an end down the front.
pub fn scarf(d: &Dummy, g: &mut Garment, s: Stuff) {
    let b = d.bend(vec3(0.0, d.neck.y - 0.05, d.neck.z));
    for (k, (y, r)) in [(0.012f32, 0.030f32), (-0.022, 0.044)].into_iter().enumerate() {
        g.sheet(s, 10, 32, true, &|row, c| {
            let v = row as f32 / 9.0 * TAU;
            let a = c as f32 / 32.0 * TAU;
            let (r0, mid) = d.out(d.neck.y - 0.01, a);
            let thick = 0.021 + 0.004 * wave(a * 4.0, k as f32);
            let q = r0 + r + v.cos() * thick;
            Corner { p: vec3(mid.x + a.sin() * q, d.neck.y + y - 0.022 * a.cos() + v.sin() * thick * 1.1 + 0.006 * wave(a * 3.0 + v * 2.0, 2.0), mid.y + a.cos() * q), uv: vec2(a / TAU * 0.5, v / TAU * 0.16), bend: b.clone() }
        });
    }
    let top = d.neck.y - 0.055;
    g.sheet(s, 14, 6, false, &|r, k| {
        let f = r as f32 / 13.0;
        let u = k as f32 / 5.0 - 0.5;
        let y = top - f * 0.36;
        let x = 0.045 + u * mix(0.055, 0.085, f);
        let p = front_of(d, x, y, &|_, p| p, 0.034 + 0.005 * wave(u * 8.0, f * 2.0));
        Corner { p, uv: vec2(u * 0.1, f * 0.36), bend: d.bend(p) }
    });
}

// ---------------------------------------------------------------------------------------------------- the wardrobe

/// Which part of an outfit a garment is; one of each is worn, and which skin it covers (nothing shows under it).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Slot {
    Top,
    Bottom,
    /// A top and bottom in one: gowns, robes.
    Gown,
    Over,
    /// Armour over the clothes: breast, shoulders, arms, legs each worn apart.
    Breast,
    Shoulders,
    Arms,
    Legs,
    Waist,
    Feet,
    Head,
    Neck,
    /// A weapon, and what's on the other arm.
    Weapon,
    Shield,
    /// The whole head of hair but the fringe; and something added to a head of hair.
    Hair,
    HairAdd,
}

/// A garment in the wardrobe: its name (its materials' names begin `Cut_<name>_`), what it is, and who wears it.
#[derive(Clone, Debug)]
pub struct Item {
    pub name: String,
    pub slot: Slot,
    /// "w" women, "m" men; "folk", "court", "work", "old", "cold", "hot", "guard"...
    pub by: Vec<&'static str>,
    /// The skin it covers, of `ZONES` ("hair": a helmet that closes over the hair).
    pub covers: Vec<&'static str>,
}

struct Known {
    name: &'static str,
    slot: Slot,
    by: &'static [&'static str],
    covers: &'static [&'static str],
}

/// The body's skin in the parts clothes cover or leave bare. (The trunk is never left: every outfit covers it.)
pub const ZONES: [&str; 8] = ["neck", "upperarm", "forearm", "thigh", "calf", "shin", "ankle", "foot"];

const A: &[&str] = &["upperarm", "forearm"];
const U: &[&str] = &["upperarm"];
const N: &[&str] = &[];
const L: &[&str] = &["thigh", "calf", "shin"];
const T: &[&str] = &["thigh"];

macro_rules! items { ($($n:literal $s:ident $by:expr, $c:expr;)*) => { &[$(Known { name: $n, slot: Slot::$s, by: &$by, covers: $c }),*] } }

/// The pieces drawn by hand; `design`s are numbered on from there, without end.
const KNOWN: &[Known] = items! {
    "linenshirt" Top ["w", "m", "folk", "work", "old"], A;
    "stripeshirt" Top ["w", "m", "folk", "work"], A;
    "rolledshirt" Top ["w", "m", "folk", "work", "hot"], U;
    "blouse" Top ["w", "folk", "court"], U;
    "squareblouse" Top ["w", "folk", "work"], A;
    "tunic" Top ["w", "m", "folk", "work", "old"], A;
    "bordertunic" Top ["w", "m", "folk", "court"], A;
    "checktunic" Top ["w", "m", "folk", "work"], A;
    "shorttunic" Top ["w", "m", "folk", "hot"], U;
    "doublet" Top ["m", "w", "court", "folk"], A;
    "damaskdoublet" Top ["m", "court"], A;
    "wrapjacket" Top ["w", "m", "folk", "old"], A;
    "knit" Top ["w", "m", "folk", "cold", "work", "old"], A;
    "bodice" Top ["w", "folk", "work"], U;
    "hose" Bottom ["m", "w", "guard"], L;
    "trousers" Bottom ["m", "w", "folk", "work", "old"], L;
    "baggy" Bottom ["m", "w", "folk", "hot"], L;
    "breeches" Bottom ["m", "folk", "court"], T;
    "stripetrousers" Bottom ["m", "folk"], L;
    "pleatskirt" Bottom ["w", "folk"], T;
    "longskirt" Bottom ["w", "folk", "work", "old"], L;
    "borderskirt" Bottom ["w", "folk", "court"], L;
    "checkskirt" Bottom ["w", "folk", "work"], T;
    "tierskirt" Bottom ["w", "folk"], L;
    "flowerskirt" Bottom ["w", "folk", "hot"], T;
    "kirtle" Gown ["w", "folk", "work"], &["upperarm", "forearm", "thigh", "calf", "shin"];
    "gown" Gown ["w", "court"], &["upperarm", "forearm", "thigh", "calf", "shin"];
    "sundress" Gown ["w", "folk", "hot"], T;
    "robe" Gown ["w", "m", "folk", "old", "court"], &["upperarm", "forearm", "thigh", "calf", "shin"];
    "damaskrobe" Gown ["m", "w", "court", "old"], &["upperarm", "forearm", "thigh", "calf", "shin"];
    "vest" Over ["m", "w", "folk", "work"], N;
    "damaskvest" Over ["m", "folk", "court"], N;
    "longcoat" Over ["m", "w", "folk", "cold", "court"], A;
    "cape" Over ["w", "m", "folk", "court"], N;
    "hoodcloak" Over ["w", "m", "folk", "cold", "old"], N;
    "capelet" Over ["w", "folk", "cold", "court"], N;
    "apron" Over ["w", "m", "work"], N;
    "bibapron" Over ["w", "m", "work"], N;
    "belt" Waist ["w", "m", "folk", "work"], N;
    "pouchbelt" Waist ["w", "m", "folk", "work"], N;
    "sash" Waist ["w", "m", "folk", "court", "hot"], N;
    "tallboots" Feet ["m", "w", "folk", "court", "guard"], &["calf", "shin", "ankle", "foot"];
    "cuffboots" Feet ["m", "w", "folk"], &["shin", "ankle", "foot"];
    "strapboots" Feet ["m", "w", "folk", "work"], &["shin", "ankle", "foot"];
    "ankleboots" Feet ["m", "w", "folk", "work", "old"], &["ankle", "foot"];
    "shoes" Feet ["m", "w", "folk", "court", "old", "hot"], &["foot"];
    "strawhat" Head ["w", "m", "work", "hot"], N;
    "witchhat" Head ["w", "m", "mage"], N;
    "beret" Head ["w", "m", "folk"], N;
    "turban" Head ["m", "w", "hot"], N;
    "kerchief" Head ["w", "work", "old"], N;
    "featherhat" Head ["m", "w", "court", "folk"], N;
    "furcap" Head ["m", "w", "cold"], N;
    "circlet" Head ["w", "m", "court"], N;
    "scarf" Neck ["w", "m", "cold", "folk", "old"], N;
};

pub fn make(d: &Dummy, name: &str) -> Garment {
    use Pattern::*;
    use Stuff::*;
    let mut g = Garment::default();
    let full = Sleeve { to: 0.98, loose: [0.016, 0.026, 0.034], cuff: Some(Linen) };
    let snug = Sleeve { to: 0.97, loose: [0.006, 0.008, 0.007], cuff: None };
    let wide = Sleeve { to: 0.98, loose: [0.018, 0.040, 0.095], cuff: None };
    let t = Top { cloth: Main(Plain), trim: Main(Plain), sleeve: Some(full), neck: Neckline::Vee(0.05), hem: 0.35, loose: 0.02, over: 0.008, front: Front::Plain };
    let waist = d.waist;
    let knee = d.knee;
    let ankle = d.ankle.y;
    let mid = |f: f32| mix(d.hip, ankle, f);
    let sk = Skirt { cloth: Main(Plain), trim: Main(Plain), from: waist, to: knee, flare: 0.09, off: 0.012, pleats: 14.0, deep: 0.014, sharp: 0.0, open: 0.0, slits: 0.0 };
    if matches!(name, "wrapjacket" | "robe" | "damaskrobe") {
        // the linen under a robe, showing in its opening
        top(d, &mut g, &Top { cloth: Linen, trim: Linen, sleeve: None, neck: Neckline::Vee(0.045), hem: 0.0, loose: 0.0, over: 0.005, front: Front::Plain });
    }
    match name {
        "linenshirt" => top(d, &mut g, &Top { cloth: Linen, trim: Linen, front: Front::Laces, ..t }),
        "stripeshirt" => top(d, &mut g, &Top { cloth: Main(Stripes), trim: Linen, neck: Neckline::Round, front: Front::Buttons, ..t }),
        "rolledshirt" => top(d, &mut g, &Top { sleeve: Some(Sleeve { to: 0.46, loose: [0.016, 0.028, 0.030], cuff: Some(Main(Plain)) }), front: Front::Laces, ..t }),
        "blouse" => {
            top(d, &mut g, &Top { cloth: Linen, trim: Second(Plain), sleeve: Some(Sleeve { to: 0.40, loose: [0.034, 0.058, 0.05], cuff: Some(Second(Plain)) }), neck: Neckline::Square, hem: 0.2, ..t });
        }
        "squareblouse" => top(d, &mut g, &Top { trim: Linen, sleeve: Some(Sleeve { to: 0.95, loose: [0.026, 0.040, 0.050], cuff: Some(Linen) }), neck: Neckline::Square, hem: 0.3, ..t }),
        "tunic" | "bordertunic" | "checktunic" | "shorttunic" => {
            let (cloth, trim) = match name { "bordertunic" => (Main(Plain), Gold), "checktunic" => (Main(Checks), Second(Plain)), _ => (Main(Plain), Second(Plain)) };
            let sleeve = if name == "shorttunic" { Sleeve { to: 0.36, loose: [0.018, 0.034, 0.040], cuff: None } } else { Sleeve { to: 0.96, loose: [0.014, 0.020, 0.026], cuff: Some(Second(Plain)) } };
            top(d, &mut g, &Top { cloth, trim, sleeve: Some(sleeve), neck: if name == "checktunic" { Neckline::Round } else { Neckline::Vee(0.045) }, hem: 0.05, ..t });
            let cloth = if name == "bordertunic" { Main(Border) } else { cloth };
            skirt(d, &mut g, &Skirt { cloth, trim, from: waist + 0.012, to: mid(0.30), flare: 0.055, off: 0.026, pleats: 11.0, deep: 0.012, slits: if name == "tunic" { 0.55 } else { 0.0 }, ..sk });
            belt(d, &mut g, Leather, waist, 0.034, 0.034, true, false, false);
        }
        "doublet" | "damaskdoublet" => {
            let cloth = if name == "doublet" { Main(Quilted) } else { Main(Damask) };
            top(d, &mut g, &Top { cloth, trim: if name == "doublet" { Second(Plain) } else { Gold }, sleeve: Some(Sleeve { to: 0.97, loose: [0.022, 0.012, 0.008], cuff: Some(Second(Plain)) }), neck: Neckline::High, hem: 0.30, loose: 0.008, over: 0.012, front: Front::Buttons });
            skirt(d, &mut g, &Skirt { cloth, trim: Second(Plain), from: waist + 0.004, to: mid(0.10), flare: 0.035, off: 0.020, pleats: 10.0, deep: 0.008, sharp: 0.0, open: 0.12, slits: 0.0 });
            belt(d, &mut g, Leather, waist, 0.026, 0.028, true, false, false);
        }
        "wrapjacket" => {
            top(d, &mut g, &Top { trim: Second(Plain), sleeve: Some(Sleeve { to: 0.92, loose: [0.018, 0.034, 0.060], cuff: None }), neck: Neckline::Wrap, hem: 0.1, ..t });
            skirt(d, &mut g, &Skirt { trim: Second(Plain), from: waist + 0.012, to: mid(0.16), flare: 0.04, off: 0.024, pleats: 8.0, deep: 0.008, ..sk });
            belt(d, &mut g, Second(Plain), waist, 0.032, 0.075, false, true, false);
        }
        "knit" => top(d, &mut g, &Top { cloth: Main(Knit), trim: Main(Knit), sleeve: Some(Sleeve { to: 0.98, loose: [0.014, 0.020, 0.024], cuff: Some(Main(Knit)) }), neck: Neckline::High, hem: 0.7, loose: 0.022, over: 0.012, ..t }),
        "bodice" => {
            top(d, &mut g, &Top { cloth: Linen, trim: Linen, sleeve: Some(Sleeve { to: 0.42, loose: [0.030, 0.050, 0.046], cuff: Some(Linen) }), neck: Neckline::Square, hem: 0.1, ..t });
            top(d, &mut g, &Top { cloth: Main(Plain), trim: Second(Plain), sleeve: None, neck: Neckline::Square, hem: 0.15, loose: 0.0, over: 0.024, front: Front::Laces });
        }
        "hose" => trousers(d, &mut g, Main(Plain), Leather, 0.97, [0.002, 0.001, 0.001], false),
        "trousers" => trousers(d, &mut g, Main(Plain), Main(Plain), 0.97, [0.018, 0.020, 0.024], false),
        "stripetrousers" => trousers(d, &mut g, Main(Stripes), Main(Plain), 0.97, [0.012, 0.014, 0.018], false),
        "baggy" => trousers(d, &mut g, Main(Plain), Second(Plain), 0.96, [0.030, 0.052, 0.060], true),
        "breeches" => trousers(d, &mut g, Main(Plain), Second(Plain), 0.50, [0.024, 0.032, 0.030], true),
        "pleatskirt" => skirt(d, &mut g, &Skirt { to: knee - 0.02, flare: 0.11, pleats: 24.0, deep: 0.017, sharp: 1.0, ..sk }),
        "checkskirt" => skirt(d, &mut g, &Skirt { cloth: Main(Checks), to: knee - 0.06, flare: 0.10, ..sk }),
        "flowerskirt" => {
            skirt(d, &mut g, &Skirt { cloth: Main(Flowers), trim: Linen, to: knee - 0.04, flare: 0.13, pleats: 13.0, deep: 0.02, ..sk });
            ruffle(d, &mut g, Linen, knee + 0.01, 0.10, 0.075, 22.0);
        }
        "longskirt" => skirt(d, &mut g, &Skirt { to: ankle + 0.02, flare: 0.15, pleats: 15.0, deep: 0.022, ..sk }),
        "borderskirt" => skirt(d, &mut g, &Skirt { cloth: Main(Border), trim: Gold, to: ankle + 0.03, flare: 0.15, pleats: 13.0, deep: 0.02, ..sk }),
        "tierskirt" => {
            for (k, (a, b, f)) in [(waist, mid(0.36), 0.06f32), (mid(0.32), mid(0.66), 0.115), (mid(0.62), ankle + 0.04, 0.17)].into_iter().enumerate() {
                skirt(d, &mut g, &Skirt { cloth: if k == 1 { Second(Plain) } else { Main(Plain) }, trim: Linen, from: a, to: b, flare: 0.05, off: 0.012 + f - 0.05, pleats: 17.0 + k as f32 * 4.0, deep: 0.016, ..sk });
            }
        }
        "kirtle" => {
            top(d, &mut g, &Top { cloth: Linen, trim: Linen, sleeve: Some(full), neck: Neckline::Square, hem: 0.0, ..t });
            top(d, &mut g, &Top { cloth: Main(Plain), trim: Second(Plain), sleeve: None, neck: Neckline::Square, hem: 0.0, loose: 0.0, over: 0.022, front: Front::Laces });
            skirt(d, &mut g, &Skirt { trim: Second(Plain), from: waist + 0.004, to: ankle + 0.02, flare: 0.16, off: 0.022, pleats: 15.0, deep: 0.022, ..sk });
        }
        "gown" => {
            top(d, &mut g, &Top { cloth: Main(Damask), trim: Gold, sleeve: Some(wide), neck: Neckline::Square, hem: 0.0, loose: 0.0, over: 0.009, front: Front::Plain });
            skirt(d, &mut g, &Skirt { cloth: Second(Plain), trim: Second(Plain), from: waist, to: ankle - 0.05, flare: 0.17, off: 0.010, pleats: 16.0, deep: 0.02, ..sk });
            skirt(d, &mut g, &Skirt { cloth: Main(Border), trim: Gold, from: waist + 0.004, to: ankle - 0.06, flare: 0.21, off: 0.020, pleats: 15.0, deep: 0.026, open: 0.42, ..sk });
            belt(d, &mut g, Gold, waist, 0.026, 0.016, false, false, false);
        }
        "sundress" => {
            top(d, &mut g, &Top { cloth: Main(Flowers), trim: Linen, sleeve: Some(Sleeve { to: 0.16, loose: [0.02, 0.036, 0.040], cuff: None }), neck: Neckline::Square, hem: 0.0, loose: 0.0, over: 0.008, front: Front::Plain });
            skirt(d, &mut g, &Skirt { cloth: Main(Flowers), trim: Linen, from: waist + 0.004, to: knee - 0.10, flare: 0.14, off: 0.012, pleats: 14.0, deep: 0.02, ..sk });
            belt(d, &mut g, Second(Plain), waist, 0.014, 0.045, false, true, false);
        }
        "robe" | "damaskrobe" => {
            let cloth = if name == "robe" { Main(Plain) } else { Main(Damask) };
            top(d, &mut g, &Top { cloth, trim: if name == "robe" { Second(Plain) } else { Gold }, sleeve: Some(wide), neck: Neckline::Wrap, hem: 0.0, ..t });
            skirt(d, &mut g, &Skirt { cloth: if name == "robe" { Main(Border) } else { cloth }, trim: Second(Plain), from: waist + 0.012, to: ankle + 0.01, flare: 0.08, off: 0.026, pleats: 9.0, deep: 0.014, ..sk });
            belt(d, &mut g, Second(Plain), waist, 0.034, 0.085, false, true, false);
        }
        "vest" | "damaskvest" => top(d, &mut g, &Top { cloth: if name == "vest" { Main(Plain) } else { Main(Damask) }, trim: if name == "vest" { Second(Plain) } else { Gold }, sleeve: None, neck: Neckline::Vee(0.05), hem: 0.55, loose: 0.018, over: 0.034, front: Front::Open(0.055) }),
        "longcoat" => {
            top(d, &mut g, &Top { trim: Gold, sleeve: Some(Sleeve { to: 0.95, loose: [0.034, 0.042, 0.052], cuff: Some(Second(Plain)) }), neck: Neckline::Vee(0.05), hem: 0.0, loose: 0.014, over: 0.036, front: Front::Open(0.07), ..t });
            skirt(d, &mut g, &Skirt { trim: Gold, from: waist + 0.012, to: knee - 0.12, flare: 0.13, off: 0.050, pleats: 9.0, deep: 0.018, open: 0.60, ..sk });
        }
        "cape" => cape(d, &mut g, Main(Plain), Second(Plain), knee - 0.12, false, false),
        "hoodcloak" => cape(d, &mut g, Main(Plain), Second(Plain), ankle + 0.10, true, false),
        "capelet" => cape(d, &mut g, Main(Plain), Fur, 0.0, true, true),
        "apron" => apron(d, &mut g, Linen, Linen, knee - 0.06, 0.036, false),
        "bibapron" => apron(d, &mut g, Leather, Leather, knee, 0.038, true),
        "belt" => belt(d, &mut g, Leather, waist, 0.034, 0.036, true, false, false),
        "pouchbelt" => belt(d, &mut g, Leather, waist - 0.01, 0.036, 0.032, true, false, true),
        "sash" => belt(d, &mut g, Second(Plain), waist, 0.034, 0.07, false, true, false),
        "tallboots" => boots(d, &mut g, Leather, knee - 0.05, 0.010, 0.0, None, 0),
        "cuffboots" => boots(d, &mut g, Leather, mix(ankle, knee, 0.62), 0.014, 0.0, Some(Second(Plain)), 0),
        "strapboots" => boots(d, &mut g, Leather, mix(ankle, knee, 0.68), 0.008, 0.0, None, 3),
        "ankleboots" => boots(d, &mut g, Leather, ankle + 0.085, 0.006, 0.0, None, 1),
        "shoes" => boots(d, &mut g, Leather, ankle - 0.028, 0.0, 0.0, None, 0),
        "strawhat" => hat(d, &mut g, Hat::Straw, Straw, Second(Plain)),
        "witchhat" => hat(d, &mut g, Hat::Witch, Main(Plain), Second(Plain)),
        "beret" => hat(d, &mut g, Hat::Beret, Main(Knit), Second(Plain)),
        "turban" => hat(d, &mut g, Hat::Turban, Main(Plain), Second(Plain)),
        "kerchief" => hat(d, &mut g, Hat::Kerchief, Second(Flowers), Second(Plain)),
        "featherhat" => hat(d, &mut g, Hat::Feathered, Main(Plain), Second(Plain)),
        "furcap" => hat(d, &mut g, Hat::FurCap, Second(Plain), Second(Plain)),
        "circlet" => hat(d, &mut g, Hat::Circlet, Gold, Second(Plain)),
        "scarf" => scarf(d, &mut g, Second(Stripes)),
        _ => designed(d, &mut g, name),
    }
    let _ = snug;
    g
}

// ---------------------------------------------------------------------------------------------------- putting it on

impl Stuff {
    /// Its material's name: what the creator's dyes go by (`Tops_..CLOTH_01` the main colour, `_02` the second).
    fn name(self, item: &Item) -> String {
        let kind = match item.slot { Slot::Bottom => "Bottoms", Slot::Feet => "Shoes", _ => "Tops" };
        let kind = if matches!(self, Stuff::Leather) { "Shoes" } else if item.slot == Slot::Bottom && matches!(self, Stuff::Second(_)) { "Tops" } else { kind };
        match self {
            Stuff::Main(p) => format!("Cut_{}_{kind}_{p:?}_CLOTH_01", item.name),
            Stuff::Second(p) => format!("Cut_{}_{kind}_{p:?}_CLOTH_02", item.name),
            Stuff::Leather => format!("Cut_{}_{kind}_Leather_CLOTH_01", item.name),
            _ => format!("Cut_{}_{}", item.name, format!("{self:?}").replace([' ', '(', ')', ','], "")),
        }
    }
    fn shade(self) -> [f32; 3] {
        match self {
            Stuff::Gold => [0.62, 0.42, 0.30],
            Stuff::Linen => [0.78, 0.76, 0.86],
            Stuff::Plate(..) | Stuff::Mail(_) | Stuff::Scales(_) | Stuff::Steel => [0.50, 0.50, 0.66],
            _ => [0.62, 0.58, 0.70],
        }
    }
}

/// One repeat of a cloth, half a metre across: painted in grays to be dyed (white linen, gold thread and the like as
/// they are).
fn picture(s: Stuff) -> Image {
    const N: usize = 512;
    let h = |x: i32, y: i32, k: i32| {
        let mut v = (x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263) ^ k.wrapping_mul(1_274_126_177)) as u32;
        v = (v ^ (v >> 13)).wrapping_mul(1_274_126_177);
        ((v ^ (v >> 16)) & 0xffff) as f32 / 65535.0
    };
    // soft noise that repeats
    let noise = |u: f32, v: f32, per: i32, k: i32| {
        let (x, y) = (u * per as f32, v * per as f32);
        let (i, j) = (x.floor() as i32, y.floor() as i32);
        let (f, g) = (smooth(0.0, 1.0, x.fract()), smooth(0.0, 1.0, y.fract()));
        let at = |a: i32, b: i32| h((i + a).rem_euclid(per), (j + b).rem_euclid(per), k);
        mix(mix(at(0, 0), at(1, 0), f), mix(at(0, 1), at(1, 1), f), g)
    };
    let mut rgba = Vec::with_capacity(N * N * 4);
    let gold = [0.86f32, 0.60, 0.22];
    let linen = [0.93f32, 0.90, 0.84];
    for y in 0..N {
        for x in 0..N {
            let (u, v) = (x as f32 / N as f32, y as f32 / N as f32);
            let soft = (noise(u, v, 5, 1) - 0.5) * 0.10 + (noise(u, v, 17, 2) - 0.5) * 0.05;
            let weave = (((x / 2 + y / 2) % 2) as f32 - 0.5) * 0.022;
            let gray = |l: f32| [l, l, l];
            let cloth = |p: Pattern| -> [f32; 3] {
                let base = 0.56 + soft + weave;
                match p {
                    Pattern::Plain => gray(base),
                    Pattern::Stripes => {
                        let t = (u * 12.0).fract();
                        if t < 0.30 { linen.map(|c| c + soft * 0.4) } else if (0.36..0.41).contains(&t) || (0.89..0.94).contains(&t) { gray(base * 0.62) } else { gray(base) }
                    }
                    Pattern::Checks => {
                        let (a, b) = ((u * 6.0).fract(), (v * 6.0).fract());
                        let k = f32::from(a < 0.42) + f32::from(b < 0.42);
                        let thin = (0.68..0.72).contains(&a) || (0.68..0.72).contains(&b);
                        if thin { linen.map(|c| c * 0.96 + soft) } else { gray(base * [1.12, 0.82, 0.52][k as usize]) }
                    }
                    Pattern::Border => {
                        // embroidery along the foot (v near 0 is the hem)
                        let y = v * 0.5;
                        let s = (u * 8.0).fract() - 0.5;
                        let line = (0.012..0.018).contains(&y) || (0.092..0.098).contains(&y) || (0.104..0.107).contains(&y);
                        let c = vec2(s * 0.0625, y - 0.055);
                        let vine = (c.y - 0.020 * (u * 8.0 * TAU).sin()).abs() < 0.0026;
                        let petal = { let a = c.y.atan2(c.x); let r = c.length(); r < 0.013 + 0.005 * (a * 5.0).cos() && r > 0.004 };
                        let dot = { let e = vec2(((s + 0.5).rem_euclid(1.0) - 0.5) * 0.0625, c.y); e.length() < 0.005 };
                        if line || vine || petal || dot { gold.map(|g| g * (0.96 + weave * 5.0)) } else if y < 0.112 { gray(base * 0.80) } else { gray(base) }
                    }
                    Pattern::Damask => {
                        let (a, b) = (u * 6.0, v * 4.0);
                        let row = b.floor() as i32;
                        let a = a + if row % 2 == 0 { 0.0 } else { 0.5 };
                        let c = vec2(a.fract() - 0.5, (b.fract() - 0.5) * 1.33);
                        let r = c.length();
                        let ang = c.x.atan2(c.y);
                        let leaf = r < 0.20 + 0.15 * (ang * 2.0).cos().abs().powf(1.6) + 0.05 * (ang * 6.0).cos();
                        let heart = r < 0.085 + 0.03 * (ang * 5.0).cos();
                        let frame = (c.x.abs() * 1.0 + c.y.abs() * 0.78 - 0.52).abs() < 0.022;
                        let vein = leaf && ((r * 34.0 + (ang * 2.0).cos() * 2.0).sin() > 0.75);
                        if heart { gold } else if frame { gray(base * 1.45) } else if vein { gray(base * 0.9) } else if leaf { gray(base * 1.36) } else { gray(base * 0.86) }
                    }
                    Pattern::Flowers => {
                        let mut out = gray(base);
                        for (cx, cy, k) in [(0.13f32, 0.16f32, 0), (0.62, 0.09, 1), (0.37, 0.42, 2), (0.86, 0.38, 0), (0.12, 0.70, 1), (0.60, 0.66, 0), (0.35, 0.90, 2), (0.87, 0.86, 1)] {
                            let c = vec2((u - cx + 0.5).rem_euclid(1.0) - 0.5, (v - cy + 0.5).rem_euclid(1.0) - 0.5);
                            let (r, a) = (c.length(), c.y.atan2(c.x) + k as f32);
                            let size = [0.062f32, 0.046, 0.036][k];
                            let q = rotate(c, 0.9 * k as f32 + 0.4);
                            for s in [-1.0f32, 1.0] {
                                let l = vec2(q.x - s * size * 1.35, q.y * 2.4);
                                if l.length() < size * 0.72 {
                                    out = gray(base * 0.60);
                                }
                            }
                            if r < size * (0.70 + 0.30 * (a * 5.0).cos()) {
                                out = linen.map(|c| c * (0.92 + 0.10 * (r / size)));
                            }
                            if r < size * 0.26 {
                                out = gold;
                            }
                        }
                        out
                    }
                    Pattern::Quilted => {
                        let (a, b) = ((u + v) * 9.0, (u - v) * 9.0);
                        let e = (a.rem_euclid(1.0) - 0.5).abs().max((b.rem_euclid(1.0) - 0.5).abs()) * 2.0;
                        let puff = 1.10 - 0.42 * e.powi(5);
                        let stud = vec2((a + 0.5).rem_euclid(1.0) - 0.5, (b + 0.5).rem_euclid(1.0) - 0.5).length() < 0.11;
                        if stud { gold } else { gray(base * puff) }
                    }
                    Pattern::Diamonds => {
                        let (a, b) = ((u * 5.0 + v * 4.0).fract() - 0.5, (u * 5.0 - v * 4.0).rem_euclid(1.0) - 0.5);
                        let k = ((u * 5.0 + v * 4.0).floor() + (u * 5.0 - v * 4.0).floor()).rem_euclid(2.0);
                        if a.abs().min(b.abs()) < 0.03 { linen } else { gray(base * if k < 1.0 { 1.14 } else { 0.74 }) }
                    }
                    Pattern::Herringbone => {
                        let col = (u * 16.0).floor();
                        let t = (v * 40.0 + if col as i32 % 2 == 0 { u } else { -u } * 40.0).rem_euclid(1.0);
                        gray(base * if t < 0.5 { 1.16 } else { 0.80 })
                    }
                    Pattern::Dots => {
                        let row = (v * 10.0).floor();
                        let c = vec2((u * 10.0 + if row as i32 % 2 == 0 { 0.0 } else { 0.5 }).fract() - 0.5, (v * 10.0).fract() - 0.5);
                        if c.length() < 0.15 { linen } else { gray(base) }
                    }
                    Pattern::Chevrons => {
                        let t = (v * 9.0 + ((u * 5.0).fract() - 0.5).abs() * 1.8).rem_euclid(1.0);
                        if t < 0.16 { linen } else if t < 0.5 { gray(base * 0.74) } else { gray(base) }
                    }
                    Pattern::Leaves => {
                        let row = (v * 5.0).floor();
                        let c = vec2((u * 5.0 + if row as i32 % 2 == 0 { 0.0 } else { 0.5 }).fract() - 0.5, (v * 5.0).fract() - 0.5);
                        let q = rotate(c, if row as i32 % 2 == 0 { 0.7 } else { -0.7 });
                        let w = 0.17 * (1.0 - (q.y / 0.38).powi(2)).max(0.0);
                        if q.x.abs() < 0.012 && q.y.abs() < 0.44 { gray(base * 0.6) } else if q.x.abs() < w { gray(base * if q.x > 0.0 { 1.38 } else { 1.20 }) } else { gray(base * 0.90) }
                    }
                    Pattern::Stars => {
                        let mut out = gray(base * 0.86);
                        for (cx, cy, r0) in [(0.12f32, 0.15f32, 0.035f32), (0.45, 0.30, 0.022), (0.78, 0.12, 0.030), (0.25, 0.55, 0.026), (0.62, 0.62, 0.038), (0.92, 0.50, 0.020), (0.10, 0.85, 0.022), (0.42, 0.88, 0.032), (0.82, 0.86, 0.026)] {
                            let c = vec2((u - cx + 0.5).rem_euclid(1.0) - 0.5, (v - cy + 0.5).rem_euclid(1.0) - 0.5);
                            let a = c.y.atan2(c.x);
                            if c.length() < r0 * (0.55 + 0.45 * (a * 4.0).cos().abs().powi(5)) {
                                out = gold;
                            }
                        }
                        out
                    }
                    Pattern::Lattice => {
                        let (a, b) = (((u + v) * 6.0).rem_euclid(1.0) - 0.5, ((u - v) * 6.0).rem_euclid(1.0) - 0.5);
                        let line = a.abs().min(b.abs()) < 0.045;
                        let knot = a.abs().max(b.abs()) < 0.11;
                        let bud = vec2(a.abs() - 0.5, b.abs() - 0.5).length() < 0.13;
                        if knot { gold } else if line { gray(base * 1.40) } else if bud { linen } else { gray(base * 0.88) }
                    }
                    Pattern::Brocade => {
                        let row = (v * 4.0).floor();
                        let c = vec2((u * 4.0 + if row as i32 % 2 == 0 { 0.0 } else { 0.5 }).fract() - 0.5, (v * 4.0).fract() - 0.5);
                        let (r, a) = (c.length(), c.y.atan2(c.x));
                        let curl = ((a * 3.0 + r * 26.0).sin() * 0.5 + 0.5) * smooth(0.46, 0.20, r) * smooth(0.08, 0.14, r);
                        if r < 0.075 + 0.02 * (a * 8.0).cos() { gold } else if curl > 0.62 { gold.map(|g| g * 0.95) } else if curl > 0.45 { gray(base * 0.55) } else { gray(base * 0.92) }
                    }
                    Pattern::KeyBand | Pattern::WaveBand | Pattern::ToothBand | Pattern::BloomBand => {
                        let y = v * 0.5;
                        let s = (u * 10.0).fract();
                        let edge = (0.010..0.015).contains(&y) || (0.074..0.079).contains(&y);
                        let t = (y - 0.022) / 0.045;
                        let inside = (0.0..1.0).contains(&t);
                        let mark = inside
                            && match p {
                                Pattern::KeyBand => {
                                    let (a, b) = ((s * 6.0) as i32, (t * 5.0) as i32);
                                    [[1, 1, 1, 1, 1, 0], [1, 0, 0, 0, 1, 0], [1, 0, 1, 0, 1, 0], [1, 0, 1, 1, 1, 0], [1, 0, 0, 0, 0, 1]][(4 - b.clamp(0, 4)) as usize][a.clamp(0, 5) as usize] == 1
                                }
                                Pattern::WaveBand => { let c = vec2(s - 0.55, t - 0.45); let (r, a) = (c.length(), c.y.atan2(c.x)); t < 0.18 + 0.12 * (s * TAU).sin() || (r < 0.40 && ((a + r * 11.0).rem_euclid(TAU)) < 1.9) }
                                Pattern::ToothBand => (s - 0.5).abs() * 2.0 < 1.0 - t && !((s - 0.5).abs() * 2.0 < 0.55 - t * 1.1),
                                _ => { let c = vec2((s - 0.5) * 1.1, t - 0.5); let (r, a) = (c.length(), c.y.atan2(c.x)); r < 0.24 + 0.16 * (a * 6.0).cos() && r > 0.10 || r < 0.06 }
                            };
                        let thread = if matches!(p, Pattern::ToothBand | Pattern::BloomBand) { linen } else { gold };
                        if edge || mark { thread } else if y < 0.082 { gray(base * 0.72) } else { gray(base) }
                    }
                    Pattern::Rows => {
                        let t = (v * 14.0).fract();
                        if t < 0.18 { linen } else if (0.30..0.36).contains(&t) { gray(base * 0.6) } else { gray(base) }
                    }
                    Pattern::Plaid => {
                        let (a, b) = ((u * 3.0).fract(), (v * 3.0).fract());
                        let w = |x: f32| if (0.10..0.45).contains(&x) { 0.70 } else if (0.62..0.70).contains(&x) { 1.35 } else { 1.0 };
                        let line = (0.26..0.285).contains(&a) || (0.26..0.285).contains(&b);
                        if line { gold.map(|g| g * 0.9) } else { gray((base * w(a) * w(b)).min(0.9)) }
                    }
                    Pattern::Knit => {
                        let (a, b) = ((u * 40.0).fract() - 0.5, (v * 56.0 + (u * 40.0).fract().min(1.0 - (u * 40.0).fract()) * 1.5).fract());
                        gray(base * (0.80 + 0.34 * (1.0 - (2.0 * a).abs().powi(3)) * (0.6 + 0.4 * (b * PI).sin())))
                    }
                }
            };
            let c = match s {
                Stuff::Main(p) | Stuff::Second(p) => cloth(p),
                Stuff::Linen => linen.map(|c| c + soft * 0.35 + weave * 0.8),
                Stuff::Leather => {
                    let grain = (noise(u, v, 70, 5) - 0.5) * 0.10 + (noise(u, v, 9, 6) - 0.5) * 0.16;
                    gray(0.46 + grain)
                }
                Stuff::Gold => {
                    let shine = 0.5 + 0.5 * ((u * 3.0 + v * 2.0) * TAU).sin();
                    [mix(0.74, 1.0, shine), mix(0.48, 0.83, shine), mix(0.17, 0.46, shine)]
                }
                Stuff::Steel => {
                    let shine = 0.5 + 0.5 * ((u * 2.0 + v * 3.0) * TAU).sin();
                    let l = mix(0.52, 0.90, shine);
                    [l * 0.97, l, l * 1.05]
                }
                Stuff::Plate(m, engraved) => {
                    // brushed plate with long soft shines, as an anime's armour is painted
                    let shine = 0.5 + 0.5 * ((u * 1.0 + v * 2.0) * TAU).sin();
                    let streak = smooth(0.80, 0.97, shine) * 0.16 + shine * 0.14;
                    let brushed = (noise(u, v * 0.25, 120, 11) - 0.5) * 0.035 + soft * 0.35;
                    let c = metal(m).map(|c| c * (0.80 + streak + brushed));
                    let row = (v * 6.0).floor();
                    let odd = row as i32 % 2 == 0;
                    let q = vec2((u * 6.0 + if odd { 0.0 } else { 0.5 }).fract() - 0.5, (v * 6.0).fract() - 0.5);
                    let (r, a) = (q.length(), q.y.atan2(q.x) * if odd { 1.0 } else { -1.0 });
                    let turn = (a * 2.0 + r * 21.0).rem_euclid(TAU) / TAU;
                    let thick = mix(0.13, 0.05, r / 0.45);
                    let leaf = vec2(q.x.abs() - 0.5, q.y.abs() - 0.5).length() < 0.10 + 0.05 * (a * 4.0).cos();
                    let curl = engraved && ((turn < thick || turn > 1.0 - thick) && r < 0.42 && r > 0.06 || r < 0.045 || leaf);
                    if curl { if matches!(m, Metal::Gold | Metal::Bronze) { c.map(|c| c * 0.62) } else { gold } } else { c }
                }
                Stuff::Mail(m) => {
                    let row = (v * 48.0).floor();
                    let q = vec2((u * 48.0 + if row as i32 % 2 == 0 { 0.0 } else { 0.5 }).fract() - 0.5, (v * 48.0).fract() - 0.5);
                    let r = q.length();
                    let ring = smooth(0.52, 0.40, r) * smooth(0.18, 0.28, r);
                    let up = 0.72 + 0.36 * (q.y * 2.0).clamp(-0.6, 0.6);
                    metal(m).map(|c| c * mix(0.26, 0.92, ring) * mix(1.0, up, ring))
                }
                Stuff::Scales(m) => {
                    let row = (v * 14.0).floor();
                    let q = vec2((u * 14.0 + if row as i32 % 2 == 0 { 0.0 } else { 0.5 }).fract() - 0.5, (v * 14.0).fract());
                    // each scale round at its foot, lying over the one below
                    let foot = 1.0 - (1.0 - (q.x * 2.0).powi(2)).max(0.0).sqrt() * 0.5 - 0.5;
                    let d = q.y - foot;
                    let l = if d < 0.0 { 0.36 } else { mix(1.08, 0.62, smooth(0.0, 1.0, d)) };
                    let rim = (0.0..0.07).contains(&d);
                    metal(m).map(|c| (c * if rim { 1.18 } else { l }).min(1.0))
                }
                Stuff::Wood => {
                    // (long grain that meets itself where the picture repeats)
                    let long = |k: f32, n, seed| mix(noise(u, v * k, n, seed), noise(u, (v - 1.0) * k + 1.0, n, seed), v);
                    let rings = (long(0.12, 26, 12) - 0.5) * 0.30 + (long(0.06, 90, 13) - 0.5) * 0.16;
                    let l = 0.50 + rings + soft;
                    [l * 0.98, l * 0.70, l * 0.47]
                }
                Stuff::Gem(k) => {
                    let shine = 0.62 + 0.55 * (((u * 5.0 + v * 9.0) * TAU).sin() * 0.5 + 0.5).powi(2);
                    [[0.95f32, 0.16, 0.24], [0.20, 0.46, 1.0], [0.14, 0.84, 0.46], [1.0, 0.66, 0.16], [0.70, 0.32, 1.0]][k as usize % 5].map(|c| c * shine + (shine - 0.95).max(0.0) * 1.2)
                }
                Stuff::Hair => {
                    // painted locks: strands along it, darker between, a soft shine across near its root
                    let long = |k: f32, n, seed| mix(noise(u, v * k, n, seed), noise(u, (v - 1.0) * k + 1.0, n, seed), v);
                    let strand = (long(0.05, 40, 21) - 0.5) * 0.30 + (long(0.03, 120, 22) - 0.5) * 0.18;
                    let ragged = 0.035 * (noise(u, 0.3, 46, 23) - 0.5);
                    let at = v + ragged;
                    let shine = (smooth(0.20, 0.235, at) * smooth(0.33, 0.27, at)).powf(1.5) * 0.36;
                    [(0.60 + strand + shine).max(0.2); 3]
                }
                Stuff::Straw => {
                    let t = ((u * 48.0).floor() as i32 + (v * 48.0).floor() as i32) % 2;
                    let l = 0.84 + if t == 0 { 0.07 } else { -0.05 } + (h(x as i32 / 3, y as i32 / 3, 9) - 0.5) * 0.08;
                    [l, l * 0.80, l * 0.47]
                }
                Stuff::Fur => {
                    let l = 0.86 + (noise(u, v, 90, 7) - 0.5) * 0.24 + (noise(u, v, 22, 8) - 0.5) * 0.14;
                    [l, l * 0.965, l * 0.90]
                }
            };
            for k in 0..3 {
                rgba.push((c[k].clamp(0.0, 1.0) * 255.0) as u8);
            }
            rgba.push(255);
        }
    }
    Image { rgba, width: N as u32, height: N as u32 }
}

fn metal(m: Metal) -> [f32; 3] {
    match m {
        Metal::Iron => [0.56, 0.56, 0.58],
        Metal::Steel => [0.80, 0.83, 0.88],
        Metal::Bronze => [0.80, 0.55, 0.32],
        Metal::Gold => [1.0, 0.77, 0.36],
        Metal::Black => [0.23, 0.22, 0.27],
        Metal::Moon => [0.72, 0.86, 1.0],
        Metal::Lacquer => [0.72, 0.16, 0.14],
        Metal::Blued => [0.34, 0.42, 0.56],
    }
}

fn rotate(v: Vec2, a: f32) -> Vec2 {
    vec2(v.x * a.cos() - v.y * a.sin(), v.x * a.sin() + v.y * a.cos())
}

/// Gives a body back the skin its maker left out under the clothes it came in (it can't be seen there, so VRoid drops
/// it): taken from others made on the same body, moved by how the two differ round it. Gives how many triangles.
pub fn whole_skin(file: &mut ModelFile, donor: &ModelFile) -> usize {
    type Key = [i32; 2];
    let key = |v: &Vertex| -> Key { v.uv.map(|x| (x * 8192.0).round() as i32) };
    let is_skin = |f: &ModelFile, m: Option<usize>| m.and_then(|m| f.materials.get(m)).is_some_and(|m| { let n = m.name.to_ascii_lowercase(); n.contains("body") && n.contains("skin") });
    let find = |f: &ModelFile| f.nodes.iter().enumerate().find_map(|(n, x)| { let k = x.mesh?; let p = f.meshes[k].parts.iter().position(|(_, m)| is_skin(f, *m))?; Some((k, p, f.nodes[n].skin?)) });
    let (Some((bk, bp, bs)), Some((dk, dp, ds))) = (find(file), find(donor)) else { return 0 };
    let mut has: std::collections::HashSet<[Key; 3]> = Default::default();
    let mut at: HashMap<Key, u32> = HashMap::new();
    let tri = |d: &MeshData, t: &[u32]| { let mut k = [0, 1, 2].map(|i| key(&d.vertices[t[i] as usize])); k.sort_unstable(); k };
    {
        let d = &file.meshes[bk].parts[bp].0;
        for t in d.indices.chunks_exact(3) {
            has.insert(tri(d, t));
            for i in t {
                at.entry(key(&d.vertices[*i as usize])).or_insert(*i);
            }
        }
    }
    let from = &donor.meshes[dk].parts[dp].0;
    let mut used: Vec<u32> = from.indices.clone();
    used.sort_unstable();
    used.dedup();
    // where both have skin: how far apart they are there
    let base = &file.meshes[bk].parts[bp].0;
    let both: Vec<(Vec3, Vec3)> = used.iter().filter_map(|i| { let v = &from.vertices[*i as usize]; at.get(&key(v)).map(|b| (Vec3::from(v.pos), Vec3::from(base.vertices[*b as usize].pos) - Vec3::from(v.pos))) }).collect();
    if both.len() < 100 {
        return 0;
    }
    let moved = |p: Vec3| -> Vec3 {
        let mut near: Vec<(f32, Vec3)> = both.iter().map(|(q, d)| (q.distance_squared(p), *d)).collect();
        near.select_nth_unstable_by(24, |a, b| a.0.total_cmp(&b.0));
        let far = near[24].0.max(1e-8);
        let (mut sum, mut w) = (Vec3::ZERO, 0.0);
        for (d, m) in &near[..24] {
            let k = (1.0 - d / far).max(0.0).powi(2) / (d + 1e-5);
            sum += *m * k;
            w += k;
        }
        p + sum / w.max(1e-9)
    };
    let mut joints: HashMap<u8, u8> = HashMap::new();
    let mut new_corners = Vec::new();
    let mut indices = Vec::new();
    let mut n = file.meshes[bk].parts[bp].0.vertices.len() as u32;
    for t in from.indices.chunks_exact(3).filter(|t| !has.contains(&tri(from, t))) {
        for i in t {
            let v = from.vertices[*i as usize];
            let id = *at.entry(key(&v)).or_insert_with(|| {
                let j = from.joints[*i as usize].map(|j| {
                    *joints.entry(j).or_insert_with(|| {
                        let name = &donor.nodes[donor.skins[ds].joints[j as usize]].name;
                        file.skins[bs].joints.iter().position(|b| file.nodes[*b].name == *name).unwrap_or(0) as u8
                    })
                });
                new_corners.push((Vertex { pos: moved(v.pos.into()).into(), ..v }, j, from.weights[*i as usize]));
                n += 1;
                n - 1
            });
            indices.push(id);
        }
    }
    let count = indices.len() / 3;
    let d = &mut file.meshes[bk].parts[bp].0;
    for (v, j, w) in new_corners {
        d.vertices.push(v);
        d.joints.push(j);
        d.weights.push(w);
    }
    d.indices.extend(indices);
    if let Some(m) = file.meshes[bk].morphs.get_mut(bp) {
        m.clear();
    }
    count
}

/// The body painted with another model's skin picture: some makers paint stockings on, or leave what clothes hid unpainted.
/// The last of a wardrobe's donors gives the picture, so it should be a clean one.
pub fn skin_picture(file: &mut ModelFile, donor: &ModelFile) {
    let find = |f: &ModelFile| f.materials.iter().find(|m| { let n = m.name.to_ascii_lowercase(); n.contains("body") && n.contains("skin") }).and_then(|m| m.texture);
    if let (Some(to), Some(of)) = (find(file), find(donor)) {
        // (see-through where that model's own clothes hid it; ours must be there)
        file.images[to] = donor.images[of].clone();
        let img = &mut file.images[to];
        // (and black where nothing was painted: plain skin there)
        let lit = |p: &[u8]| p[..3].iter().map(|v| u32::from(*v)).sum::<u32>() > 150;
        let (mut sum, mut n) = ([0u64; 3], 0u64);
        for p in img.rgba.chunks_exact(4).filter(|p| lit(p)) {
            (0..3).for_each(|k| sum[k] += u64::from(p[k]));
            n += 1;
        }
        let plain = sum.map(|v| (v / n.max(1)) as u8);
        for p in img.rgba.chunks_exact_mut(4) {
            if !lit(p) {
                p[..3].copy_from_slice(&plain);
            }
            p[3] = 255;
        }
    }
}

/// Each of `of` made into something, by `hands` threads.
fn share<T: Sync, R: Send>(of: &[T], hands: usize, make: &(dyn Fn(&T) -> R + Sync)) -> Vec<R> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let made: Vec<std::sync::Mutex<Option<R>>> = of.iter().map(|_| Default::default()).collect();
    std::thread::scope(|s| {
        for _ in 0..hands.min(of.len()) {
            s.spawn(|| {
                while let Some(t) = { let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed); of.get(i).map(|t| (i, t)) } {
                    *made[t.0].lock().unwrap() = Some(make(t.1));
                }
            });
        }
    });
    made.into_iter().filter_map(|m| m.into_inner().unwrap()).collect()
}

/// Takes off everything the model came dressed in and gives it the whole wardrobe instead (`names`, or all of it): each
/// garment a part of its own, all on, to be shown or not. The skin is split into `ZONES` (materials `..._SKIN_zone_<zone>`);
/// the trunk's is gone. Gives the names of what was made.
pub fn put_on(file: &mut ModelFile, man: bool, names: &[&str]) -> Vec<Item> {
    sew(file, man, names, false)
}

/// The same over what they already have on (a cloak, a hat, bracers on somebody's own outfit).
pub fn put_over(file: &mut ModelFile, man: bool, names: &[&str]) -> Vec<Item> {
    sew(file, man, names, true)
}

fn sew(file: &mut ModelFile, man: bool, names: &[&str], over: bool) -> Vec<Item> {
    let Some(d) = Dummy::new(file, man) else { return Vec::new() };
    if !over {
    let clothes: Vec<bool> = file.materials.iter().map(|m| crate::outfits::is_clothing(&m.name)).collect();
    for mesh in &mut file.meshes {
        let keep: Vec<bool> = mesh.parts.iter().map(|(_, m)| !m.is_some_and(|m| clothes[m])).collect();
        if mesh.morphs.len() == keep.len() {
            let mut k = keep.iter();
            mesh.morphs.retain(|_| *k.next().unwrap());
        }
        let mut k = keep.iter();
        mesh.parts.retain(|_| *k.next().unwrap());
    }
    zones(file, &d);
    }
    let world = rest_world(file);
    let mut joints: Vec<usize> = Vec::new();
    let mut parts: Vec<(MeshData, Option<usize>)> = Vec::new();
    let mut pictures: HashMap<Stuff, usize> = HashMap::new();
    let mut done = Vec::new();
    let sex = if man { "m" } else { "w" };
    let mut items: Vec<Item> = if names.is_empty() { known().filter(|i| i.by.contains(&sex)).collect() } else { names.iter().filter_map(|n| item(n)).collect() };
    let mut had = std::collections::HashSet::new();
    items.retain(|i| had.insert(i.name.clone()));
    // (a town's worth is a lot of sewing: many hands, and the cloths painted beside)
    let hands = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let sewn: Vec<Garment> = share(&items, hands, &|item| crate::weapons::carry(&d, &item.name).or_else(|| crate::hairdo::hair(&d, &item.name)).unwrap_or_else(|| make(&d, &item.name)));
    let mut stuffs: Vec<Stuff> = Vec::new();
    for (s, _, t) in sewn.iter().flat_map(|g| &g.parts) {
        if !t.is_empty() && !stuffs.contains(s) {
            stuffs.push(*s);
        }
    }
    for (s, p) in stuffs.iter().zip(share(&stuffs, hands, &|s| picture(*s))) {
        file.images.push(p);
        pictures.insert(*s, file.images.len() - 1);
    }
    for (item, g) in items.into_iter().zip(sewn) {
        for (stuff, corners, tris) in g.parts {
            if tris.is_empty() {
                continue;
            }
            let tex = pictures[&stuff];
            file.materials.push(material(stuff, &item, tex));
            let mat = file.materials.len() - 1;
            let mut data = mesh(stuff, &corners, &tris);
            for c in &corners {
                let mut j = [0u8; 4];
                let mut w = [0.0f32; 4];
                for (k, (node, share)) in c.bend.iter().take(4).enumerate() {
                    let at = joints.iter().position(|x| x == node).unwrap_or_else(|| {
                        joints.push(*node);
                        joints.len() - 1
                    });
                    (j[k], w[k]) = (at as u8, *share);
                }
                let sum: f32 = w.iter().sum::<f32>().max(1e-6);
                data.joints.push(j);
                data.weights.push(w.map(|x| x / sum));
            }
            parts.push((data, Some(mat)));
        }
        done.push(item);
    }
    let inverse_bind: Vec<Mat4> = joints.iter().map(|n| world[*n].inverse()).collect();
    file.skins.push(SkinAsset { joints, inverse_bind });
    let n = parts.len();
    file.meshes.push(MeshAsset { name: "Wardrobe".into(), parts, morphs: vec![Vec::new(); n] });
    file.nodes.push(NodeAsset { name: "Wardrobe".into(), translation: Vec3::ZERO, rotation: glam::Quat::IDENTITY, scale: Vec3::ONE, mesh: Some(file.meshes.len() - 1), skin: Some(file.skins.len() - 1), light: None, children: Vec::new() });
    file.roots.push(file.nodes.len() - 1);
    done
}

/// A garment or weapon on its own as a still model (a thing on a rack, on the ground, in a shop), in its own shape.
pub fn model(g: &Garment, name: &str) -> ModelFile {
    let item = Item { name: name.into(), slot: Slot::Weapon, by: Vec::new(), covers: Vec::new() };
    let mut file = ModelFile::default();
    let mut parts = Vec::new();
    for (stuff, corners, tris) in &g.parts {
        file.images.push(picture(*stuff));
        let tex = file.images.len() - 1;
        file.materials.push(material(*stuff, &item, tex));
        parts.push((mesh(*stuff, corners, tris), Some(file.materials.len() - 1)));
    }
    let n = parts.len();
    file.meshes.push(MeshAsset { name: name.into(), parts, morphs: vec![Vec::new(); n] });
    file.nodes.push(NodeAsset { name: name.into(), translation: Vec3::ZERO, rotation: glam::Quat::IDENTITY, scale: Vec3::ONE, mesh: Some(0), skin: None, light: None, children: Vec::new() });
    file.roots.push(0);
    file
}

fn material(stuff: Stuff, item: &Item, tex: usize) -> MaterialAsset {
    let gem = matches!(stuff, Stuff::Gem(_));
    MaterialAsset { name: stuff.name(item), color: [1.0; 4], roughness: 1.0, texture: Some(tex), emissive_map: gem.then_some(tex), emissive: if gem { [0.55; 3] } else { [0.0; 3] }, double_sided: true, toon: Some(ToonAsset { shade: stuff.shade(), outline: true, unlit: false }), ..Default::default() }
}

/// Corners and triangles as a mesh, shaded smooth over seams.
fn mesh(stuff: Stuff, corners: &[Corner], tris: &[[u32; 3]]) -> MeshData {
    let pos: Vec<Vec3> = corners.iter().map(|c| c.p).collect();
    // (corners at one place shade as one, seams or not; but a hard edge stays hard: cut metal and stone)
    let hard = matches!(stuff, Stuff::Gem(_) | Stuff::Plate(..));
    let flat = normals(&pos, tris);
    let mut same: HashMap<[i32; 3], Vec<usize>> = HashMap::new();
    let key = |p: &Vec3| (*p * 20_000.0).round().as_ivec3().to_array();
    for (i, p) in pos.iter().enumerate() {
        same.entry(key(p)).or_default().push(i);
    }
    // (weighed by the area of what meets there)
    let mut raw = vec![Vec3::ZERO; pos.len()];
    for t in tris {
        let [a, b, c] = t.map(|i| pos[i as usize]);
        let f = (b - a).cross(c - a);
        t.iter().for_each(|i| raw[*i as usize] += f);
    }
    let border = matches!(stuff, Stuff::Main(p) | Stuff::Second(p) if p.band());
    let mut data = MeshData::default();
    for (i, c) in corners.iter().enumerate() {
        let n = same[&key(&c.p)].iter().filter(|k| !hard || flat[**k].dot(flat[i]) > 0.62).map(|k| raw[*k]).sum::<Vec3>().normalize_or(flat[i]);
        // (an embroidered hem is at the picture's foot; the rest of the cloth above it is plain)
        let v = if border { (c.uv.y / 0.5).clamp(0.004, 0.6) } else { c.uv.y / 0.5 };
        data.vertices.push(Vertex { pos: c.p.into(), normal: n.into(), uv: [c.uv.x / 0.5, v] });
    }
    data.indices = tris.iter().flatten().copied().collect();
    data
}

/// Which part of the skin a place is: one of `ZONES`, a hand or the scalp ("hand": always bare), or the trunk (None).
fn zone(d: &Dummy, p: Vec3) -> Option<&'static str> {
    let arm = (p.x.abs() - d.shoulder.x) / (d.wrist.x - d.shoulder.x);
    if p.y > d.chest {
        if arm > 0.93 {
            return Some("hand");
        }
        if arm > d.elbow {
            return Some("forearm");
        }
        if arm > -0.08 {
            return Some("upperarm");
        }
    }
    if p.y > d.neck.y - 0.17 && p.x.abs() < d.shoulder.x + 0.03 {
        return Some("neck");
    }
    if p.y < d.ankle.y - 0.045 {
        return Some("foot");
    }
    if p.y < d.ankle.y + 0.035 {
        return Some("ankle");
    }
    if p.y < mix(d.ankle.y, d.knee, 0.55) {
        return Some("shin");
    }
    if p.y < d.knee - 0.06 {
        return Some("calf");
    }
    if p.y < d.crotch - 0.10 {
        return Some("thigh");
    }
    None
}

fn zones(file: &mut ModelFile, d: &Dummy) {
    let skins: Vec<bool> = file.materials.iter().map(|m| { let n = m.name.to_ascii_lowercase(); n.contains("body") && n.contains("skin") }).collect();
    let mut made: HashMap<(usize, &'static str), usize> = HashMap::new();
    for mesh in &mut file.meshes {
        let mut more = Vec::new();
        for (data, mat) in &mut mesh.parts {
            let Some(m) = mat.filter(|m| skins.get(*m).copied().unwrap_or(false)) else { continue };
            let mut by: HashMap<&'static str, Vec<u32>> = HashMap::new();
            for t in data.indices.chunks_exact(3) {
                let c = t.iter().map(|i| Vec3::from(data.vertices[*i as usize].pos)).sum::<Vec3>() / 3.0;
                if let Some(z) = zone(d, c) {
                    by.entry(z).or_default().extend(t);
                }
            }
            data.indices = by.remove("hand").unwrap_or_default();
            for z in ZONES {
                let Some(l) = by.remove(z) else { continue };
                let id = *made.entry((m, z)).or_insert_with(|| {
                    let mut c = file.materials[m].clone();
                    c.name = format!("{}_zone_{z}", c.name);
                    file.materials.push(c);
                    file.materials.len() - 1
                });
                let mut part = data.clone();
                part.indices = l;
                crate::hair_parts::compact(&mut part);
                more.push((part, Some(id)));
            }
        }
        if mesh.morphs.len() == mesh.parts.len() {
            mesh.morphs.extend(more.iter().map(|_| Vec::new()));
        }
        mesh.parts.extend(more);
    }
}

// ---------------------------------------------------------------------------------------------------- designs by number

/// Quick repeatable choices for a design.
pub(crate) struct Pick(u64);

impl Pick {
    pub fn new(kind: &str, n: u32) -> Pick {
        let mut h = 0xcbf2_9ce4_8422_2325u64 ^ u64::from(n).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        for b in kind.bytes() {
            h = (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3);
        }
        Pick(h)
    }
    pub fn unit(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 40) as f32 / 16_777_216.0
    }
    pub fn of<T: Copy>(&mut self, l: &[T]) -> T {
        l[(self.unit() * l.len() as f32) as usize % l.len()]
    }
    pub fn maybe(&mut self, p: f32) -> bool {
        self.unit() < p
    }
    pub fn from(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.unit()
    }
}

/// The kinds designs come in: each has as many as there are numbers.
pub const KINDS: &[(&str, Slot)] = &[
    ("shirt", Slot::Top), ("blouses", Slot::Top), ("tunics", Slot::Top), ("jackets", Slot::Top), ("wraps", Slot::Top), ("bodices", Slot::Top),
    ("pants", Slot::Bottom), ("skirts", Slot::Bottom), ("dresses", Slot::Gown), ("robes", Slot::Gown),
    ("vests", Slot::Over), ("coats", Slot::Over), ("cloaks", Slot::Over), ("aprons", Slot::Over),
    ("belts", Slot::Waist), ("boots", Slot::Feet), ("hats", Slot::Head),
    ("mail", Slot::Top), ("cuirass", Slot::Breast), ("pauldrons", Slot::Shoulders), ("vambraces", Slot::Arms), ("greaves", Slot::Legs), ("helms", Slot::Head),
];

fn known() -> impl Iterator<Item = Item> {
    KNOWN.iter().map(|k| Item { name: k.name.into(), slot: k.slot, by: k.by.to_vec(), covers: k.covers.to_vec() })
}

/// A design's kind and number: "tunics412" is the four hundred and twelfth tunic; "tunics412t" the same tucked in, to
/// go with a skirt (its own skirts would fight with the other's); "pants7t" tucked into high boots.
fn numbered(name: &str) -> Option<(&'static str, Slot, u32)> {
    let at = name.find(|c: char| c.is_ascii_digit())?;
    let n = name[at..].trim_end_matches('t').parse().ok()?;
    KINDS.iter().find(|k| k.0 == &name[..at]).map(|k| (k.0, k.1, n))
}

/// How far a top's sleeves stand off the arm at most (metres), 0 without sleeves: what a coat has to go over.
pub fn sleeve_room(name: &str) -> f32 {
    match numbered(name) {
        Some((kind @ ("shirt" | "blouses" | "tunics" | "jackets" | "wraps" | "bodices" | "dresses" | "robes"), _, n)) => if kind == "bodices" { 0.05 } else { plan_top(kind, n).0.sleeve.map(|s| s.loose.into_iter().fold(0.0, f32::max)).unwrap_or(0.0) },
        _ => 0.03,
    }
}

/// How low a skirt or gown goes: 0 the hip, 1 the ankle.
pub fn how_long(name: &str) -> f32 {
    match numbered(name) {
        Some(("skirts", _, n)) => plan_skirt(n).long,
        Some((kind @ ("dresses" | "robes"), _, n)) => plan_top(kind, n).1.map(|f| f.long).unwrap_or(0.0),
        _ => 0.0,
    }
}

/// What a piece is, by its name: one of the hand-drawn ones, or a numbered design.
pub fn item(name: &str) -> Option<Item> {
    if let Some(k) = known().find(|k| k.name == name) {
        return Some(k);
    }
    if let Some((kind, _)) = crate::hairdo::numbered(name) {
        let whole = crate::hairdo::HEADS.contains(&kind);
        return Some(Item { name: name.into(), slot: if whole { Slot::Hair } else { Slot::HairAdd }, by: vec!["w", "m"], covers: Vec::new() });
    }
    if let Some((kind, ..)) = crate::weapons::numbered(name) {
        return Some(Item { name: name.into(), slot: if kind == "shields" { Slot::Shield } else { Slot::Weapon }, by: vec!["w", "m"], covers: Vec::new() });
    }
    let (kind, slot, n) = numbered(name)?;
    let mut q = Pick::new(kind, n);
    let both = ["w", "m"];
    let arms = |to: f32| -> Vec<&'static str> { if to > 0.88 { A.to_vec() } else if to > 0.42 { U.to_vec() } else { Vec::new() } };
    let (by, covers): (Vec<&'static str>, Vec<&'static str>) = match kind {
        "shirt" | "tunics" | "jackets" => (both.into(), arms(plan_top(kind, n).0.sleeve.map(|s| s.to).unwrap_or(0.0))),
        "blouses" | "bodices" => (vec!["w"], arms(plan_top(kind, n).0.sleeve.map(|s| s.to).unwrap_or(0.0))),
        "wraps" | "robes" => (both.into(), if kind == "wraps" { arms(plan_top(kind, n).0.sleeve.map(|s| s.to).unwrap_or(0.0)) } else { vec!["upperarm", "forearm", "thigh", "calf", "shin"] }),
        "dresses" => {
            let (t, sk, _) = plan_top(kind, n);
            let mut c = arms(t.sleeve.map(|s| s.to).unwrap_or(0.0));
            if sk.is_some_and(|s| s.long > 0.8) {
                c.extend(["thigh", "calf", "shin"]);
            }
            (vec!["w"], c)
        }
        "pants" => (both.into(), if q.maybe(0.24) { T.to_vec() } else { L.to_vec() }),
        "skirts" => (vec!["w"], if plan_skirt(n).long > 0.8 { L.to_vec() } else { Vec::new() }),
        "boots" => (both.into(), match q.of(&[0, 1, 1, 2, 2, 3]) { 0 => vec!["foot"], 1 => vec!["ankle", "foot"], 2 => vec!["shin", "ankle", "foot"], _ => vec!["calf", "shin", "ankle", "foot"] }),
        "mail" => (both.into(), A.to_vec()),
        "helms" => (both.into(), if plan_helm(n).0 >= 4 { vec!["hair"] } else { Vec::new() }),
        "greaves" => (both.into(), Vec::new()),
        _ => (both.into(), Vec::new()),
    };
    Some(Item { name: name.into(), slot, by, covers })
}

const WOVEN: &[Pattern] = &[Pattern::Plain, Pattern::Plain, Pattern::Plain, Pattern::Plain, Pattern::Stripes, Pattern::Checks, Pattern::Herringbone, Pattern::Dots, Pattern::Diamonds, Pattern::Chevrons, Pattern::Rows, Pattern::Plaid, Pattern::Leaves, Pattern::Flowers];
const FINE: &[Pattern] = &[Pattern::Damask, Pattern::Brocade, Pattern::Lattice, Pattern::Stars, Pattern::Leaves, Pattern::Quilted, Pattern::Plain, Pattern::Diamonds];
const BANDS: &[Pattern] = &[Pattern::Border, Pattern::KeyBand, Pattern::WaveBand, Pattern::ToothBand, Pattern::BloomBand];

/// A skirt as a design has it: how long (0 the hip, 1 the ankle) and the rest as `Skirt`.
#[derive(Clone, Copy, Debug)]
struct Fall {
    cloth: Stuff,
    trim: Stuff,
    long: f32,
    flare: f32,
    pleats: f32,
    deep: f32,
    sharp: f32,
    open: f32,
    slits: f32,
    /// Parts it's made in, one under the other, and a ruffle at the foot.
    tiers: u32,
    ruffle: bool,
    /// Another skirt under an open one.
    under: bool,
}

/// How a design's belt goes: none, a strap, a strap and pouch, a sash, a gold chain.
fn plan_belt(q: &mut Pick) -> u32 {
    q.of(&[0, 1, 1, 2, 3, 3, 4])
}

fn plan_top(kind: &str, n: u32) -> (Top, Option<Fall>, u32) {
    use Pattern::*;
    use Stuff::*;
    let mut q = Pick::new(kind, n);
    let rich = q.maybe(0.35);
    let weave = if rich { q.of(FINE) } else { q.of(WOVEN) };
    let trim = q.of(&[Second(Plain), Second(Plain), Main(Plain), Linen, if rich { Gold } else { Leather }]);
    let cuffs = q.of(&[None, Some(Linen), Some(Second(Plain)), Some(trim)]);
    // sleeves: close, loose, puffed at the shoulder, belled at the wrist, tight above and full below
    let shape = q.of(&[0, 0, 1, 1, 2, 3, 4]);
    let to = q.of(&[0.14, 0.34, 0.46, 0.66, 0.97, 0.97, 0.97, 0.97]);
    let loose = match shape {
        0 => [0.008, 0.010, 0.010],
        1 => [0.016, 0.028, 0.036],
        2 => [0.040, 0.034, 0.010],
        3 => [0.012, 0.030, q.from(0.07, 0.12)],
        _ => [0.008, 0.012, 0.064],
    };
    let cuff = if shape == 3 { None } else if shape == 2 || shape == 4 { cuffs.or(Some(trim)) } else { cuffs };
    let sleeve = Some(Sleeve { to, loose, cuff });
    let neck = q.of(&[Neckline::Round, Neckline::Vee(0.045), Neckline::Vee(0.075), Neckline::Square, Neckline::High]);
    let front = q.of(&[Front::Plain, Front::Buttons, Front::Laces]);
    let mut t = Top { cloth: Main(weave), trim, sleeve, neck, hem: q.from(0.2, 0.6), loose: 0.02, over: 0.008, front };
    let mut fall: Option<Fall> = None;
    let mut waist = 0;
    let f = Fall { cloth: Main(weave), trim, long: 0.3, flare: 0.055, pleats: q.of(&[9.0, 11.0, 13.0]), deep: 0.013, sharp: 0.0, open: 0.0, slits: 0.0, tiers: 1, ruffle: false, under: false };
    let band = q.of(BANDS);
    match kind {
        "shirt" => {
            if q.maybe(0.35) {
                t.cloth = Linen;
            }
        }
        "blouses" => {
            t.cloth = if q.maybe(0.5) { Linen } else { t.cloth };
            t.neck = q.of(&[Neckline::Square, Neckline::Vee(0.06), Neckline::Round]);
            t.sleeve = Some(Sleeve { to: q.of(&[0.16, 0.38, 0.42, 0.7, 0.96]), loose: q.of(&[[0.036, 0.056, 0.05], [0.028, 0.044, 0.052], [0.040, 0.020, 0.010], [0.012, 0.030, 0.085]]), cuff: q.of(&[Some(Second(Plain)), Some(Linen), None]) });
            t.hem = 0.2;
        }
        "tunics" => {
            t.hem = 0.05;
            t.neck = q.of(&[Neckline::Vee(0.045), Neckline::Round, Neckline::Square, Neckline::High]);
            fall = Some(Fall { cloth: if q.maybe(0.45) { t.cloth = Main(Plain); Main(band) } else { t.cloth }, long: q.from(0.14, 0.52), flare: q.from(0.03, 0.09), slits: if q.maybe(0.35) { q.from(0.4, 0.8) } else { 0.0 }, ..f });
            waist = plan_belt(&mut q).max(1);
        }
        "jackets" => {
            t.loose = 0.008;
            t.over = 0.013;
            t.neck = q.of(&[Neckline::High, Neckline::High, Neckline::Round, Neckline::Vee(0.05)]);
            t.front = Front::Buttons;
            t.sleeve = Some(Sleeve { to: 0.97, loose: q.of(&[[0.022, 0.012, 0.008], [0.010, 0.010, 0.010], [0.036, 0.014, 0.008]]), cuff: Some(q.of(&[Second(Plain), trim, Fur])) });
            t.hem = 0.3;
            if q.maybe(0.7) {
                fall = Some(Fall { long: q.from(0.06, 0.30), flare: q.from(0.02, 0.06), open: q.of(&[0.0, 0.10, 0.25]), ..f });
            }
            waist = plan_belt(&mut q);
        }
        "wraps" => {
            t.neck = Neckline::Wrap;
            t.trim = q.of(&[Second(Plain), Second(Plain), Gold, Linen]);
            t.front = Front::Plain;
            t.sleeve = Some(Sleeve { to: q.of(&[0.5, 0.8, 0.94]), loose: q.of(&[[0.018, 0.034, 0.060], [0.012, 0.018, 0.024], [0.018, 0.040, 0.095]]), cuff: None });
            t.hem = 0.1;
            fall = Some(Fall { trim: t.trim, long: q.from(0.10, 0.34), flare: q.from(0.03, 0.06), ..f });
            waist = 3;
        }
        "bodices" => {
            t.sleeve = None;
            t.over = 0.030;
            t.loose = 0.004;
            t.hem = q.from(0.0, 0.25);
            t.neck = q.of(&[Neckline::Square, Neckline::Vee(0.07), Neckline::Square]);
            t.front = q.of(&[Front::Laces, Front::Laces, Front::Buttons]);
        }
        "dresses" => {
            t.hem = 0.0;
            t.loose = 0.0;
            t.neck = q.of(&[Neckline::Square, Neckline::Vee(0.055), Neckline::Round, Neckline::High]);
            t.sleeve = Some(Sleeve { to: q.of(&[0.14, 0.36, 0.7, 0.97, 0.97]), loose: q.of(&[[0.036, 0.050, 0.046], [0.008, 0.010, 0.010], [0.040, 0.016, 0.008], [0.016, 0.036, 0.10], [0.010, 0.014, 0.060]]), cuff: q.of(&[None, Some(trim), Some(Linen)]) });
            let long = q.of(&[0.42, 0.50, 0.97, 0.97, 0.97]);
            let open = if long > 0.8 && q.maybe(0.35) { q.from(0.25, 0.5) } else { 0.0 };
            fall = Some(Fall { cloth: if q.maybe(0.45) { Main(band) } else { t.cloth }, long, flare: q.from(0.12, 0.24), pleats: q.of(&[12.0, 14.0, 16.0, 22.0]), deep: q.from(0.016, 0.028), sharp: if q.maybe(0.15) { 1.0 } else { 0.0 }, open, tiers: if open == 0.0 { q.of(&[1, 1, 1, 2, 3]) } else { 1 }, ruffle: q.maybe(0.3) && open == 0.0, under: open > 0.0, ..f });
            waist = q.of(&[0, 1, 3, 3, 4]);
        }
        _ => {
            // robes
            let wrap = q.maybe(0.6);
            t.neck = if wrap { Neckline::Wrap } else { q.of(&[Neckline::High, Neckline::Vee(0.05), Neckline::Round]) };
            t.front = if wrap { Front::Plain } else { front };
            t.trim = q.of(&[Second(Plain), Gold, Second(Plain), Linen]);
            t.sleeve = Some(Sleeve { to: 0.97, loose: q.of(&[[0.018, 0.040, 0.095], [0.020, 0.034, 0.045], [0.018, 0.050, 0.12]]), cuff: None });
            t.hem = 0.0;
            fall = Some(Fall { cloth: if q.maybe(0.5) { t.cloth = Main(if rich { weave } else { Plain }); Main(band) } else { t.cloth }, trim: t.trim, long: 0.98, flare: q.from(0.06, 0.13), pleats: q.of(&[8.0, 10.0, 12.0]), open: if !wrap && q.maybe(0.4) { 0.2 } else { 0.0 }, under: true, ..f });
            waist = q.of(&[1, 3, 3, 4]);
        }
    }
    if let (Neckline::Square | Neckline::Wrap, Front::Buttons) = (t.neck, t.front) {
        t.front = Front::Plain;
    }
    (t, fall, waist)
}

fn plan_skirt(n: u32) -> Fall {
    use Pattern::*;
    use Stuff::*;
    let mut q = Pick::new("skirts", n);
    let weave = if q.maybe(0.3) { q.of(FINE) } else { q.of(WOVEN) };
    let band = q.of(BANDS);
    let long = q.of(&[0.32, 0.40, 0.46, 0.55, 0.97, 0.97, 0.97, 0.97]);
    let sharp = q.maybe(0.25);
    Fall { cloth: if q.maybe(0.4) { Main(band) } else { Main(weave) }, trim: q.of(&[Main(Plain), Second(Plain), Linen, Gold]), long, flare: q.from(0.08, 0.20), pleats: if sharp { q.of(&[18.0, 24.0, 28.0]) } else { q.of(&[11.0, 13.0, 15.0, 17.0]) }, deep: q.from(0.013, 0.026), sharp: f32::from(sharp), open: 0.0, slits: 0.0, tiers: if sharp { 1 } else { q.of(&[1, 1, 1, 2, 3]) }, ruffle: q.maybe(0.3), under: false }
}

fn hang_down(d: &Dummy, g: &mut Garment, f: &Fall, from: f32, off: f32) {
    let low = mix(d.hip, d.ankle.y + 0.02, f.long);
    let sk = Skirt { cloth: f.cloth, trim: f.trim, from, to: low, flare: f.flare, off, pleats: f.pleats, deep: f.deep, sharp: f.sharp, open: f.open, slits: f.slits };
    if f.under {
        skirt(d, g, &Skirt { cloth: Stuff::Second(Pattern::Plain), trim: Stuff::Second(Pattern::Plain), flare: f.flare - 0.055, off: off - 0.012, deep: f.deep * 0.35, open: 0.0, slits: 0.0, to: low + 0.012, ..sk });
    }
    let t = f.tiers.max(1);
    for k in 0..t {
        let (a, b) = (k as f32 / t as f32, (k + 1) as f32 / t as f32);
        let cloth = if k % 2 == 1 { Stuff::Second(Pattern::Plain) } else { f.cloth };
        let more = f.flare * a;
        skirt(d, g, &Skirt { cloth, from: mix(from, low, a) + if k > 0 { 0.03 } else { 0.0 }, to: mix(from, low, b), flare: f.flare / t as f32 + if t > 1 { 0.02 } else { 0.0 }, off: off + more - if k > 0 { 0.012 } else { 0.0 }, pleats: f.pleats + k as f32 * 4.0, ..sk });
    }
    if f.ruffle {
        ruffle(d, g, f.trim, low + 0.02, off + f.flare - 0.01, 0.065, (f.pleats * 1.6).round());
    }
}

fn girt(d: &Dummy, g: &mut Garment, how: u32, off: f32, wide: f32) {
    match how {
        1 => belt(d, g, Stuff::Leather, d.waist, off, wide * 0.034, true, false, false),
        2 => belt(d, g, Stuff::Leather, d.waist, off, wide * 0.032, true, false, true),
        3 => belt(d, g, Stuff::Second(Pattern::Plain), d.waist, off, wide * 0.066, false, true, false),
        4 => belt(d, g, Stuff::Gold, d.waist, off, 0.015, false, false, false),
        _ => {}
    }
}

fn plan_helm(n: u32) -> (u32, Metal, bool) {
    let mut q = Pick::new("helms", n);
    let (m, e) = set_metal(n);
    (q.of(&[0, 1, 2, 3, 4, 5, 6]), m, e && q.maybe(0.7))
}

/// Armour of one number is a set: the same metal, engraved or not, from helm to greaves.
fn set_metal(n: u32) -> (Metal, bool) {
    let mut q = Pick::new("set", n);
    (q.of(METALS), q.maybe(0.4))
}

const METALS: &[Metal] = &[Metal::Iron, Metal::Steel, Metal::Steel, Metal::Steel, Metal::Bronze, Metal::Gold, Metal::Black, Metal::Moon, Metal::Lacquer, Metal::Blued];

fn designed(d: &Dummy, g: &mut Garment, name: &str) {
    use Pattern::*;
    use Stuff::*;
    let Some((kind, _, n)) = numbered(name) else { return };
    let tucked = name.ends_with('t');
    let mut q = Pick::new(kind, n);
    let (waist, knee, ankle) = (d.waist, d.knee, d.ankle.y);
    match kind {
        "shirt" | "blouses" | "tunics" | "jackets" | "wraps" | "bodices" | "dresses" | "robes" => {
            let (t, fall, belt) = plan_top(kind, n);
            let mut w = Pick::new("waist", n);
            if t.neck == Neckline::Wrap || kind == "bodices" {
                let full = Sleeve { to: w.of(&[0.42, 0.97, 0.97]), loose: [0.028, 0.044, 0.046], cuff: Some(Linen) };
                top(d, g, &Top { cloth: Linen, trim: Linen, sleeve: (kind == "bodices").then_some(full), neck: if kind == "bodices" { t.neck } else { Neckline::Vee(0.045) }, hem: 0.1, loose: if kind == "bodices" { 0.004 } else { 0.0 }, over: 0.005, front: Front::Plain });
            }
            top(d, g, &t);
            if let Some(f) = fall.filter(|_| !(tucked && matches!(kind, "tunics" | "jackets" | "wraps"))) {
                // (a short skirt over trousers stands clear of them)
                let clear = if matches!(kind, "tunics" | "jackets" | "wraps") { 0.018 } else { 0.0 };
                hang_down(d, g, &f, waist + 0.010, t.over + 0.016 + clear);
            }
            let wide = w.from(0.8, 1.7);
            girt(d, g, belt, t.over + if tucked { 0.026 } else if matches!(kind, "tunics" | "jackets" | "wraps") && fall.is_some() { 0.050 } else if fall.is_some() { 0.036 } else { 0.026 }, wide);
        }
        "pants" => {
            let short = q.maybe(0.24);
            let cloth = Main(q.of(&[Plain, Plain, Plain, Stripes, Herringbone, Checks, Plaid, Rows, Quilted]));
            let l = q.of(&[[0.006, 0.006, 0.006], [0.014, 0.016, 0.020], [0.020, 0.026, 0.034], [0.030, 0.050, 0.058], [0.036, 0.022, 0.010]]);
            let gather = short || l[2] > 0.05 || q.maybe(0.3);
            trousers(d, g, cloth, q.of(&[Main(Plain), Second(Plain), Leather]), if short { q.from(0.42, 0.56) } else { 0.965 }, if tucked { [l[0], l[1].min(0.012), 0.004] } else { l }, gather && !tucked);
        }
        "skirts" => {
            hang_down(d, g, &plan_skirt(n), waist, 0.012);
            belt(d, g, plan_skirt(n).trim, waist - 0.004, 0.016, 0.03, false, false, false);
        }
        "vests" => {
            let cloth = Main(if q.maybe(0.5) { q.of(FINE) } else { q.of(WOVEN) });
            top(d, g, &Top { cloth, trim: q.of(&[Second(Plain), Gold, Leather, Fur]), sleeve: None, neck: q.of(&[Neckline::Vee(0.05), Neckline::Vee(0.09), Neckline::Round]), hem: q.from(0.1, 0.8), loose: 0.016, over: 0.034, front: if q.maybe(0.6) { Front::Open(q.from(0.02, 0.07)) } else { Front::Buttons } });
        }
        "coats" => {
            let cloth = Main(if q.maybe(0.3) { q.of(FINE) } else { q.of(&[Plain, Plain, Herringbone, Plaid]) });
            let trim = q.of(&[Gold, Second(Plain), Fur, Leather]);
            let bell = q.maybe(0.3);
            let open = q.from(0.04, 0.09);
            top(d, g, &Top { cloth, trim, sleeve: Some(Sleeve { to: 0.95, loose: if bell { [0.034, 0.046, 0.10] } else { [0.034, 0.040, 0.048] }, cuff: if bell { None } else { Some(q.of(&[Second(Plain), Fur, trim])) } }), neck: q.of(&[Neckline::Vee(0.05), Neckline::High, Neckline::Round]), hem: 0.0, loose: 0.014, over: 0.036, front: Front::Open(open) });
            let long = q.of(&[0.25, 0.45, 0.60, 0.85]);
            hang_down(d, g, &Fall { cloth: if q.maybe(0.4) { Main(q.of(BANDS)) } else { cloth }, trim, long, flare: q.from(0.07, 0.17), pleats: q.of(&[7.0, 9.0, 11.0]), deep: 0.018, sharp: 0.0, open: open * 8.0, slits: 0.0, tiers: 1, ruffle: false, under: false }, waist + 0.012, 0.050);
        }
        "cloaks" => {
            let short = q.maybe(0.3);
            cape(d, g, Main(q.of(&[Plain, Plain, Plain, Damask, Stars, Herringbone, Plaid, Leaves])), q.of(&[Second(Plain), Second(Plain), Fur, Gold]), mix(knee + 0.1, ankle + 0.08, q.unit()), q.maybe(0.5), short);
        }
        "aprons" => {
            let bib = q.maybe(0.5);
            let s = q.of(&[Linen, Linen, Leather, Second(Plain), Second(Stripes), Second(Checks), Second(Flowers)]);
            apron(d, g, s, q.of(&[s, Main(Plain), Linen]), mix(d.hip, ankle, q.from(0.3, 0.62)), 0.036, bib);
        }
        "belts" => {
            let how = q.of(&[1, 1, 2, 3, 3, 4]);
            let wide = q.from(0.7, 1.9);
            girt(d, g, how, 0.034, wide);
        }
        "boots" => {
            let high = q.of(&[0, 1, 1, 2, 2, 3]);
            let up = match high { 0 => ankle - 0.028, 1 => ankle + q.from(0.06, 0.10), 2 => mix(ankle, knee, q.from(0.58, 0.72)), _ => knee - 0.05 };
            let cuff = if high >= 1 && q.maybe(0.45) { Some(q.of(&[Second(Plain), Fur, Leather])) } else { None };
            boots(d, g, Leather, up, q.from(0.004, 0.016), 0.0, cuff, if high >= 1 { q.of(&[0, 0, 1, 2, 3]) } else { 0 });
        }
        "hats" => {
            let h = q.of(&[Hat::Straw, Hat::Witch, Hat::Beret, Hat::Turban, Hat::Kerchief, Hat::Feathered, Hat::FurCap, Hat::Circlet]);
            let s = match h { Hat::Straw => Straw, Hat::Circlet => Gold, Hat::Beret => Main(q.of(&[Knit, Plain, Checks, Herringbone])), _ => Main(q.of(&[Plain, Plain, Dots, Flowers, Stars, Stripes, Diamonds])) };
            hat(d, g, h, s, q.of(&[Second(Plain), Second(Plain), Leather, Gold]));
        }
        "mail" => {
            let m = match set_metal(n).0 { Metal::Lacquer | Metal::Blued => Metal::Iron, m => m };
            let s = q.of(&[Mail(m), Mail(m), Scales(m), Main(Quilted)]);
            // (a padded shirt under it, its sleeves to the wrist)
            let mut w = Pick::new("arming", n);
            top(d, g, &Top { cloth: w.of(&[Main(Quilted), Main(Quilted), Main(Plain), Linen]), trim: Leather, sleeve: Some(Sleeve { to: 0.96, loose: [0.003, 0.006, 0.004], cuff: None }), neck: Neckline::High, hem: 0.0, loose: 0.0, over: 0.004, front: Front::Plain });
            top(d, g, &Top { cloth: s, trim: q.of(&[Leather, Gold, Second(Plain)]), sleeve: Some(Sleeve { to: q.of(&[0.42, 0.90, 0.96]), loose: [0.010, 0.012, 0.014], cuff: None }), neck: q.of(&[Neckline::Round, Neckline::High]), hem: 0.0, loose: 0.006, over: 0.012, front: Front::Plain });
            hang_down(d, g, &Fall { cloth: s, trim: Leather, long: q.from(0.12, 0.38), flare: 0.04, pleats: 9.0, deep: 0.007, sharp: 0.0, open: 0.0, slits: if q.maybe(0.5) { 0.4 } else { 0.0 }, tiers: 1, ruffle: false, under: false }, waist + 0.010, 0.022);
            girt(d, g, 1, 0.034, 1.2);
        }
        "cuirass" => {
            let (m, e) = set_metal(n);
            let s = q.of(&[Plate(m, e), Plate(m, e), Plate(m, e), Scales(m), Leather]);
            let edge = q.of(&[Gold, Plate(m, false), Gold, Leather]);
            cuirass(d, g, s, edge, q.from(0.0, 0.016), q.of(&[0, 0, 1, 2, 3]));
            match q.of(&[0, 1, 2, 2, 3]) {
                1 => tassets(d, g, s, edge, 4, 1, 0.13),
                2 => tassets(d, g, s, edge, 6, 3, 0.20),
                3 => tassets(d, g, s, edge, 3, 2, 0.24),
                _ => {}
            }
        }
        "pauldrons" => {
            let (m, e) = set_metal(n);
            let (layers, size, spike, flare) = (q.of(&[1, 2, 3, 3, 4]), q.from(0.85, 1.35), q.of(&[0, 0, 0, 1, 3]), q.of(&[0.0, 0.0, 0.02, 0.045]));
            let one = q.maybe(0.18);
            for side in [1.0f32, -1.0] {
                if !(one && side < 0.0) {
                    pauldron(d, g, side, Plate(m, e), if matches!(m, Metal::Gold) { Plate(Metal::Steel, false) } else { Gold }, layers, size, spike, flare);
                }
            }
        }
        "vambraces" => {
            let (m, e) = set_metal(n);
            let s = q.of(&[Plate(m, e), Plate(m, e), Leather]);
            let elbow = q.maybe(0.55);
            for side in [1.0f32, -1.0] {
                limb(d, g, side, s, if s == Leather { Leather } else { Gold }, 0.62, 0.965, 0.012, q.0 % 2 == 0);
                if elbow {
                    joint(d, g, side, s, Gold, true);
                }
            }
        }
        "greaves" => {
            let (m, e) = set_metal(n);
            let (s, whole) = (Plate(m, e), q.maybe(0.45));
            for side in [1.0f32, -1.0] {
                shin_plate(d, g, side, s, Gold, ankle + 0.015, knee - 0.055, 0.027);
                joint(d, g, side, s, Gold, false);
                if whole {
                    shin_plate(d, g, side, s, Gold, knee + 0.075, d.crotch - 0.03, 0.028);
                }
                sabaton(d, g, side, s, Gold);
            }
        }
        "helms" => {
            let (style, m, e) = plan_helm(n);
            helm(d, g, style, Plate(m, e), if matches!(m, Metal::Gold) { Plate(Metal::Steel, false) } else { Gold }, q.maybe(0.35));
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------------------------------- armour

/// A breastplate and backplate: beaten to one smooth shape, a ridge down the front, its edges rolled. `mark`: a boss,
/// bands, or a star on the breast.
fn cuirass(d: &Dummy, g: &mut Garment, s: Stuff, edge: Stuff, ridge: f32, mark: u32) {
    let neck = neck_keep(d, Neckline::Round);
    let low = d.waist - 0.035;
    let keep = |q: &Spot| {
        let arm = (-0.10 - q.arm) * (d.wrist.x - d.shoulder.x) + (q.p.y - d.shoulder.y) * 0.25;
        (q.p.y - low + 0.03 * (q.p.x / 0.12).powi(2).min(1.0)).min(neck(q.p) - 0.012).min(if q.p.y > d.chest - 0.12 { arm } else { 1.0 })
    };
    let over = 0.030;
    let shape = |q: &Spot, p: Vec3| {
        let a = p.x.atan2(p.z - d.out(p.y, 0.0).1.y);
        let (r0, mid) = d.out(p.y, a);
        let from = vec2(p.x, p.z) - mid;
        let r = from.length().max(1e-4);
        // one swelling from the collar to the breast, drawn in to the waist, a little out again at its foot
        let up = ((p.y - d.waist) / (d.neck.y - d.waist)).clamp(-0.2, 1.0);
        let chest = d.out(d.chest - 0.02, a).0;
        let want = mix(d.out(d.waist, a).0, chest, smooth(0.0, 0.55, up)) + over + 0.012 * smooth(0.10, -0.10, up);
        let k = smooth(0.95, 0.62, up);
        let front = (a.cos()).max(0.0);
        let keel = ridge * (-(p.x / 0.024).powi(2)).exp() * smooth(1.0, 0.75, up);
        let r2 = mix(r, want.max(r0 + 0.018), k) + keel * front;
        let _ = q;
        let o = from * (r2.max(r) / r) + mid;
        vec3(o.x, p.y, o.y)
    };
    let (c, tr, loops) = shell(d, &Shell { keep: &keep, off: 0.026, soften: 22, shape: &shape });
    let edges: Vec<Vec<Corner>> = loops.iter().map(|l| l.iter().map(|i| c[*i].clone()).collect()).collect();
    let (c, tr) = laid(c, tr, &trunk_and_sleeves(d));
    g.add(s, c, tr);
    for e in &edges {
        g.cord(edge, e, 0.0065, true);
    }
    // bands and a boss on the breast
    let on = |x: f32, y: f32, lift: f32| {
        let p = front_of(d, x, y, &shape, 0.026);
        Corner { p: p + Vec3::Z * lift, uv: vec2(x, y), bend: d.bend(vec3(0.0, y, 0.0)) }
    };
    match mark {
        1 | 2 => {
            let y = d.chest + 0.005;
            let c0 = on(0.0, y, 0.006);
            ball(g, edge, c0.p, vec3(0.030, 0.034, 0.012), &c0.bend);
            ball(g, Stuff::Second(Pattern::Plain), c0.p + Vec3::Z * 0.006, vec3(0.019, 0.022, 0.012), &c0.bend);
            if mark == 2 {
                for s in [-1.0f32, 1.0] {
                    for k in 0..3 {
                        let line: Vec<Corner> = (0..10).map(|i| { let f = i as f32 / 9.0; on(s * mix(0.034, 0.135 - k as f32 * 0.012, f), y + 0.004 + (0.030 - k as f32 * 0.026) * f + 0.018 * (f * PI).sin(), 0.003) }).collect();
                        g.cord(edge, &line, 0.0042, false);
                    }
                }
            }
        }
        3 => {
            for k in 0..3 {
                let y = d.waist + 0.012 + k as f32 * 0.040;
                let line: Vec<Corner> = (0..=20).map(|i| { let x = mix(-0.115, 0.115, i as f32 / 20.0); on(x, y + 0.03 * (1.0 - (x / 0.115).abs()), 0.002) }).collect();
                g.cord(edge, &line, 0.0036, false);
            }
        }
        _ => {}
    }
}

/// Plates hanging from the waist over the hips: how many round her, how many each hangs in, how long.
fn tassets(d: &Dummy, g: &mut Garment, s: Stuff, edge: Stuff, round: u32, deep: u32, long: f32) {
    for i in 0..round {
        let mid = (i as f32 + 0.5) / round as f32 * TAU;
        let half = TAU / round as f32 * 0.56;
        for k in (0..deep).rev() {
            let (a, b) = (k as f32 / deep as f32, (k + 1) as f32 / deep as f32);
            let y0 = d.waist - 0.018 - long * a + if k > 0 { 0.016 } else { 0.0 };
            let y1 = d.waist - 0.018 - long * b;
            let last = k + 1 == deep;
            let at = |r: f32, u: f32| {
                let ang = mid + (u - 0.5) * 2.0 * half * mix(0.92, 1.0, r);
                let drop = if last { 0.035 * (1.0 - (2.0 * u - 1.0).powi(2)) } else { 0.008 * (1.0 - (2.0 * u - 1.0).powi(2)) };
                let y = mix(y0, y1 - drop, r);
                let mut o = d.out(y, ang).0;
                for j in 0..6 {
                    o = o.max(d.out(mix(d.waist, y, j as f32 / 6.0), ang).0 - 0.004);
                }
                let m = d.out(d.waist, 0.0).1;
                let q = o + 0.040 + 0.030 * ((d.waist - y) / long.max(0.05)) - 0.004 * k as f32 + 0.007 * (r * PI).sin() + 0.006 * (1.0 - (2.0 * u - 1.0).powi(2));
                let p = vec3(m.x + ang.sin() * q, y, m.y + ang.cos() * q);
                Corner { p, uv: vec2(u * 0.18, y), bend: d.hang(p) }
            };
            g.sheet(s, 5, 9, false, &|r, c| at(r as f32 / 4.0, c as f32 / 8.0));
            let line: Vec<Corner> = (0..5).map(|r| at(r as f32 / 4.0, 0.0)).chain((1..9).map(|c| at(1.0, c as f32 / 8.0))).chain((0..4).rev().map(|r| at(r as f32 / 4.0, 1.0))).collect();
            g.cord(edge, &line, 0.0042, false);
        }
    }
}

impl Dummy {
    /// How thick her arm is this far along it (0 the shoulder, 1 the wrist).
    fn arm_at(&self, t: f32) -> f32 {
        let x = mix(self.shoulder.x, self.wrist.x, t);
        self.pos.iter().filter(|p| (p.x - x).abs() < 0.018 && (p.y - self.shoulder.y).abs() < 0.09).map(|p| vec2(p.y - self.shoulder.y, p.z - self.shoulder.z).length()).fold(0.022, f32::max)
    }
    /// The middle of her leg at a height, and how thick it is that way.
    fn leg_at(&self, y: f32) -> Vec2 {
        let near: Vec<Vec2> = self.pos.iter().filter(|p| p.x > 0.004 && (p.y - y).abs() < 0.014).map(|p| vec2(p.x, p.z)).collect();
        if near.is_empty() { vec2(self.ankle.x, 0.0) } else { near.iter().copied().sum::<Vec2>() / near.len() as f32 }
    }
    fn leg_out(&self, y: f32, mid: Vec2, a: f32) -> f32 {
        let way = vec2(a.sin(), a.cos());
        self.pos.iter().filter(|p| p.x > 0.004 && (p.y - y).abs() < 0.016).map(|p| (vec2(p.x, p.z) - mid).dot(way)).fold(0.02, f32::max)
    }
}

/// A shoulder guard: plates one under the other from the neck's side down the arm.
fn pauldron(d: &Dummy, g: &mut Garment, side: f32, s: Stuff, edge: Stuff, layers: u32, size: f32, spikes: u32, flare: f32) {
    let c = d.shoulder;
    let arm = d.arm_at(0.06).min(0.075);
    let chest = d.bones.chest;
    let upper = d.bend(vec3(c.x + 0.10, c.y, c.z)).first().map(|b| b.0).unwrap_or(chest);
    let upper = if side > 0.0 { upper } else { d.bend(vec3(-c.x - 0.10, c.y, c.z)).first().map(|b| b.0).unwrap_or(chest) };
    let n = layers;
    for k in (0..n).rev() {
        // the first a dome over the joint, the next ones bands below it
        let (t0, t1) = if k == 0 { (-0.055f32, 0.070f32) } else { (0.030 + 0.042 * k as f32, 0.080 + 0.044 * k as f32) };
        let (t0, t1) = (t0 * size, t1 * size);
        let r = (arm + 0.040 - 0.004 * k as f32) * mix(1.0, size, 0.5);
        let at = |f: f32, u: f32| {
            let a = (u - 0.5) * 2.0 * 1.95 * mix(0.80, 1.0, f);
            let x = c.x + mix(t0, t1, f);
            let dome = if k == 0 { (1.0 - (1.0 - f).powi(2) * 0.86).max(0.0).sqrt() } else { 1.0 };
            let out = r * dome + if k == 0 { 0.010 * f } else { 0.006 * f } + 0.0;
            // the neck's side stands up in a flare
            let up = if k == 0 { flare * smooth(0.35, 0.0, f) * a.cos().max(0.0) } else { 0.0 };
            let p = vec3(side * x, c.y + 0.012 + a.cos() * out + up, c.z + a.sin() * out * 1.04);
            let w = smooth(-0.04, 0.05, x - c.x).max(if k > 0 { 0.9 } else { 0.0 }) * 0.88;
            Corner { p, uv: vec2(a * 0.09, x), bend: four(vec![(upper, w), (chest, 1.0 - w)]) }
        };
        let (rows, cols) = (if k == 0 { 9 } else { 4 }, 17);
        if side > 0.0 {
            g.sheet(s, rows, cols, false, &|i, j| at(i as f32 / (rows - 1) as f32, 1.0 - j as f32 / (cols - 1) as f32));
        } else {
            g.sheet(s, rows, cols, false, &|i, j| at(i as f32 / (rows - 1) as f32, j as f32 / (cols - 1) as f32));
        }
        let rim: Vec<Corner> = (0..cols).map(|j| at(1.0, j as f32 / (cols - 1) as f32)).collect();
        g.cord(edge, &rim, 0.0052, false);
        if k == 0 {
            let top: Vec<Corner> = (0..cols).map(|j| at(0.0, j as f32 / (cols - 1) as f32)).collect();
            g.cord(edge, &top, 0.0048, false);
            for q in 0..spikes {
                let u = 0.5 + (q as f32 - (spikes as f32 - 1.0) / 2.0) * 0.16;
                let b = at(0.55, u);
                let out = vec3(side * 0.25, ((u - 0.5) * 3.9).cos(), ((u - 0.5) * 3.9).sin()).normalize();
                let x = out.any_orthonormal_vector();
                let y = out.cross(x);
                g.sheet(edge, 5, 10, true, &|i, j| {
                    let (f, a) = (i as f32 / 4.0, j as f32 / 10.0 * TAU);
                    let r = 0.016 * (1.0 - f).powf(0.8);
                    Corner { p: b.p - out * 0.004 + out * f * 0.070 * size + (x * a.cos() + y * a.sin()) * r, uv: vec2(0.1 * a, f * 0.1), bend: b.bend.clone() }
                });
            }
        }
        // rivets along the band
        for u in [0.16f32, 0.5, 0.84] {
            if spikes == 0 || k > 0 {
                let b = at(if k == 0 { 0.84 } else { 0.5 }, u);
                ball(g, edge, b.p, Vec3::splat(0.0052), &b.bend);
            }
        }
    }
}

/// A forearm guard between two places along the arm, flared toward the elbow, buckled or closed.
fn limb(d: &Dummy, g: &mut Garment, side: f32, s: Stuff, edge: Stuff, t0: f32, t1: f32, off: f32, ridge: bool) {
    let rows = 8;
    let at = |f: f32, a: f32| {
        let t = mix(t0, t1, f);
        let r = d.arm_at(t).max(d.arm_at(t1)) + off + 0.012 * (1.0 - f).powi(2) + if ridge { 0.006 * (a.cos()).max(0.0).powi(6) } else { 0.0 };
        let x = mix(d.shoulder.x, d.wrist.x, t);
        let c = vec3(side * x, d.shoulder.y, d.shoulder.z);
        Corner { p: c + vec3(0.0, a.cos() * r, a.sin() * r), uv: vec2(a / TAU * 0.3, x), bend: d.bend(c + vec3(0.0, 0.03, 0.0)) }
    };
    let cols = 24;
    g.sheet(s, rows, cols, true, &|i, j| at(i as f32 / (rows - 1) as f32, if side > 0.0 { -(j as f32) } else { j as f32 } / cols as f32 * TAU));
    for f in [0.0, 1.0] {
        let rim: Vec<Corner> = (0..cols).map(|j| at(f, j as f32 / cols as f32 * TAU)).collect();
        g.cord(edge, &rim, 0.0046, true);
    }
    for f in [0.28f32, 0.72] {
        let strap: Vec<Corner> = (0..cols).map(|j| { let mut c = at(f, j as f32 / cols as f32 * TAU); c.p.y += 0.0; c }).collect();
        g.cord(Stuff::Leather, &strap, 0.0042, true);
    }
}

/// An elbow or knee cap: a dome with a fan at its outer side.
fn joint(d: &Dummy, g: &mut Garment, side: f32, s: Stuff, edge: Stuff, elbow: bool) {
    let (c, out, along, r) = if elbow {
        let x = mix(d.shoulder.x, d.wrist.x, d.elbow);
        (vec3(side * x, d.shoulder.y, d.shoulder.z), -Vec3::Z, Vec3::X, d.arm_at(d.elbow) + 0.020)
    } else {
        let m = d.leg_at(d.knee);
        (vec3(side * m.x, d.knee, m.y), Vec3::Z, Vec3::Y, d.leg_out(d.knee, m, 0.0) + 0.022)
    };
    let across = along.cross(out);
    let b = d.bend(c + out * (r - 0.02));
    let turn = if across.cross(along).dot(out) > 0.0 { 1.0 } else { -1.0 };
    let at = |v: f32, u: f32| {
        // v: from the cap's middle out; u round it
        let a = u * TAU * turn;
        let q = v * 1.25;
        let way = across * a.cos() + along * a.sin();
        c + (out * q.cos() + way * q.sin()) * r * (1.0 + 0.12 * (1.0 - v).powi(3))
    };
    g.sheet(s, 7, 20, true, &|i, j| { let p = at(i as f32 / 6.0, j as f32 / 20.0); Corner { p, uv: vec2(p.x + p.z, p.y), bend: b.clone() } });
    let rim: Vec<Corner> = (0..20).map(|j| Corner { p: at(1.0, j as f32 / 20.0), uv: Vec2::ZERO, bend: b.clone() }).collect();
    g.cord(edge, &rim, 0.0046, true);
    ball(g, edge, at(0.0, 0.0), Vec3::splat(0.0075), &b);
}

/// A plate down the front of the shin (or thigh), round to its sides, with a ridge.
fn shin_plate(d: &Dummy, g: &mut Garment, side: f32, s: Stuff, edge: Stuff, y0: f32, y1: f32, off: f32) {
    let rows = 9;
    let at = |f: f32, u: f32| {
        let y = mix(y1, y0, f);
        let m = d.leg_at(y);
        let a = (u - 0.5) * 2.0 * 1.9;
        let r = d.leg_out(y, m, a) + off + 0.008 * (-(a / 0.28).powi(2)).exp() + 0.010 * (1.0 - f).powi(3);
        let p = vec3(side * (m.x + a.sin() * r), y + 0.012 * a.cos() * (1.0 - f), m.y + a.cos() * r);
        Corner { p, uv: vec2(u * 0.22, y), bend: d.bend(vec3(side * m.x, y, m.y + 0.04)) }
    };
    let cols = 17;
    g.sheet(s, rows, cols, false, &|i, j| at(i as f32 / (rows - 1) as f32, if side > 0.0 { j as f32 } else { (cols - 1 - j) as f32 } / (cols - 1) as f32));
    let line: Vec<Corner> = (0..cols).map(|j| at(0.0, j as f32 / (cols - 1) as f32)).chain((1..rows).map(|i| at(i as f32 / (rows - 1) as f32, 1.0))).chain((0..cols - 1).rev().map(|j| at(1.0, j as f32 / (cols - 1) as f32))).chain((1..rows - 1).rev().map(|i| at(i as f32 / (rows - 1) as f32, 0.0))).collect();
    g.cord(edge, &line, 0.0046, true);
    for f in [0.25f32, 0.75] {
        let y = mix(y1, y0, f);
        let m = d.leg_at(y);
        let strap: Vec<Corner> = (0..20).map(|k| { let a = k as f32 / 20.0 * TAU; let r = d.leg_out(y, m, a) + off - 0.004; Corner { p: vec3(side * (m.x + a.sin() * r), y, m.y + a.cos() * r), uv: Vec2::ZERO, bend: d.bend(vec3(side * m.x, y, m.y)) } }).collect();
        g.cord(Stuff::Leather, &strap, 0.0050, true);
    }
}

/// Plates over the foot, toe to ankle.
fn sabaton(d: &Dummy, g: &mut Garment, side: f32, s: Stuff, edge: Stuff) {
    for k in 0..4 {
        let at = |f: f32, u: f32| {
            let along = (k as f32 + f * 1.25) / 4.2;
            let z = mix(d.ankle.z + 0.055, d.ankle.z + 0.195, along);
            let a = (u - 0.5) * PI * 1.02;
            let near: Vec<&Vec3> = d.pos.iter().filter(|p| p.x > 0.0 && p.y < d.ankle.y && (p.z - z).abs() < 0.018).collect();
            let wide = near.iter().map(|p| (p.x - d.ankle.x).abs()).fold(0.022, f32::max) + 0.018;
            let tall = near.iter().map(|p| p.y).fold(0.012, f32::max) + 0.020;
            let p = vec3(side * (d.ankle.x + a.sin() * wide), 0.004 + a.cos().max(0.0) * tall, z - 0.0);
            Corner { p, uv: vec2(u * 0.12, z), bend: d.bend(vec3(side * d.ankle.x, 0.03, z.min(d.ankle.z + 0.15))) }
        };
        g.sheet(s, 4, 11, false, &|i, j| at(i as f32 / 3.0, if side > 0.0 { 1.0 - j as f32 / 10.0 } else { j as f32 / 10.0 }));
        let rim: Vec<Corner> = (0..11).map(|j| at(1.0, j as f32 / 10.0)).collect();
        g.cord(edge, &rim, 0.0036, false);
    }
}

/// A helmet: 0 a simple cap with a nose guard, 1 winged, 2 horned, 3 a kettle hat, 4 cheeks and a neck guard, 5 a great
/// helm with a slit, 6 a knight's with a raised visor. `plume`: hair or feathers standing along the top.
fn helm(d: &Dummy, g: &mut Garment, style: u32, s: Stuff, edge: Stuff, plume: bool) {
    let (lo, hi) = d.head;
    let half = vec3((hi.x - lo.x) / 2.0 + 0.032, 0.0, (hi.z - lo.z) / 2.0 + 0.034);
    let c = vec3((lo.x + hi.x) / 2.0, 0.0, (lo.z + hi.z) / 2.0);
    let top = hi.y + 0.045;
    let bend = vec![(d.bones.head, 1.0)];
    let brow = hi.y - 0.085;
    // the skull of it: from the crown down to `foot(a)`
    let foot = |a: f32| -> f32 {
        let back = smooth(0.1, -0.6, a.cos());
        match style {
            0..=3 => brow - 0.020 * back,
            4 => brow - 0.115 * smooth(0.80, 0.60, a.cos()) - 0.012 * back,
            5 => lo.y - 0.045,
            _ => brow - 0.130 * smooth(0.75, 0.50, a.cos()) - 0.015 * back,
        }
    };
    let skull = |v: f32, a: f32, more: f32| {
        // v 0 at the crown, 1 at the edge
        let y1 = foot(a);
        let round = 0.115;
        let y = mix(top, y1, v);
        let down = ((top - y) / round).clamp(0.0, 1.0);
        let r = (1.0 - (1.0 - down).powi(2)).max(0.0).sqrt() * (1.0 - if style == 5 { 0.0 } else { 0.10 * smooth(brow, lo.y, y) });
        let comb = if matches!(style, 1 | 6 | 4) { 0.016 * (-(a.sin() / 0.10).powi(2)).exp() * (1.0 - v).sqrt().max(0.0) } else { 0.0 };
        vec3(c.x + a.sin() * (half.x + more) * r, y + comb, c.z + a.cos() * (half.z + more) * r)
    };
    let cols = 40;
    g.sheet(s, 15, cols, true, &|i, j| { let a = j as f32 / cols as f32 * TAU; let v = (i as f32 / 14.0).powf(1.25); let p = skull(v, a, 0.0); Corner { p, uv: vec2(a / TAU * 0.6, p.y), bend: bend.clone() } });
    let rim: Vec<Corner> = (0..cols).map(|j| Corner { p: skull(1.0, j as f32 / cols as f32 * TAU, 0.002), uv: Vec2::ZERO, bend: bend.clone() }).collect();
    g.cord(edge, &rim, 0.0052, true);
    let band: Vec<Corner> = (0..cols).map(|j| { let a = j as f32 / cols as f32 * TAU; let p = skull(1.0, a, 0.004); Corner { p: vec3(p.x, brow + 0.030 - 0.010 * (1.0 - a.cos()) / 2.0, p.z) , uv: Vec2::ZERO, bend: bend.clone() } }).collect();
    if style != 5 {
        // (the band sits on the skull at that height)
        let band: Vec<Corner> = band.iter().map(|b| { let a = (b.p.x - c.x).atan2(b.p.z - c.z); let v = ((top - b.p.y) / (top - foot(a))).clamp(0.0, 1.0); Corner { p: skull(v, a, 0.003), ..b.clone() } }).collect();
        g.cord(edge, &band, 0.0040, true);
    }
    let front = vec3(c.x, brow, c.z + half.z);
    match style {
        0 | 2 => {
            // the nose guard
            g.sheet(s, 6, 5, false, &|i, j| {
                let (f, u) = (i as f32 / 5.0, j as f32 / 4.0 - 0.5);
                let p = front + vec3(u * mix(0.030, 0.020, f), 0.012 - f * 0.078, 0.004 - u * u * 0.02 - f * 0.002);
                Corner { p, uv: vec2(u * 0.03, f * 0.08), bend: bend.clone() }
            });
        }
        3 => {
            g.sheet(s, 5, cols, true, &|i, j| {
                let (f, a) = (i as f32 / 4.0, j as f32 / cols as f32 * TAU);
                let p = skull(1.0, a, 0.0) + vec3(a.sin(), 0.0, a.cos()) * 0.062 * f - Vec3::Y * (0.030 * f * f - 0.004);
                Corner { p, uv: vec2(a / TAU * 0.7, f * 0.07), bend: bend.clone() }
            });
            let e: Vec<Corner> = (0..cols).map(|j| { let a = j as f32 / cols as f32 * TAU; Corner { p: skull(1.0, a, 0.0) + vec3(a.sin(), 0.0, a.cos()) * 0.062 - Vec3::Y * 0.026, uv: Vec2::ZERO, bend: bend.clone() } }).collect();
            g.cord(edge, &e, 0.0044, true);
        }
        5 => {
            // the slit for the eyes and the cross down the face
            let y = mix(lo.y, hi.y, 0.44);
            let bar = |g: &mut Garment, s: Stuff, y: f32, tall: f32, wide: f32, lift: f32| {
                g.sheet(s, 3, 21, false, &|i, j| {
                    let a = (j as f32 / 20.0 - 0.5) * 2.0 * wide;
                    let yy = y + (1.0 - i as f32) * tall;
                    let v = ((top - yy) / (top - foot(a))).clamp(0.0, 1.0);
                    Corner { p: skull(v, a, lift), uv: vec2(a * 0.1, i as f32 * 0.01), bend: bend.clone() }
                });
            };
            bar(g, edge, y, 0.017, 0.95, 0.004);
            bar(g, Stuff::Plate(Metal::Black, false), y, 0.0065, 0.86, 0.0065);
            let line: Vec<Corner> = (0..12).map(|k| { let yy = mix(brow + 0.03, lo.y - 0.035, k as f32 / 11.0); let v = ((top - yy) / (top - foot(0.0))).clamp(0.0, 1.0); Corner { p: skull(v, 0.0, 0.004), uv: Vec2::ZERO, bend: bend.clone() } }).collect();
            g.cord(edge, &line, 0.0072, false);
            for s in [-1.0f32, 1.0] {
                for k in 0..6 {
                    let a = s * (0.22 + 0.14 * (k % 3) as f32);
                    let yy = y - 0.055 - 0.022 * (k / 3) as f32;
                    let v = ((top - yy) / (top - foot(a))).clamp(0.0, 1.0);
                    ball(g, Stuff::Plate(Metal::Black, false), skull(v, a, 0.001), Vec3::splat(0.0042), &bend);
                }
            }
        }
        6 => {
            // the visor, lifted: a beaked plate standing over the brow
            let at = |f: f32, u: f32| {
                let a = (u - 0.5) * 2.0 * 1.15;
                let base = skull(0.62, a, 0.007);
                let out = vec3(a.sin(), 0.0, a.cos());
                let beak = 0.055 * (1.0 - (a / 1.15).powi(2)).max(0.0).powf(1.5);
                base + out * (f * (0.020 + beak)) + Vec3::Y * (0.010 + f * 0.062 - f * f * 0.030)
            };
            g.sheet(s, 6, 19, false, &|i, j| { let p = at(i as f32 / 5.0, j as f32 / 18.0); Corner { p, uv: vec2(j as f32 * 0.012, i as f32 * 0.014), bend: bend.clone() } });
            let e: Vec<Corner> = (0..19).map(|j| Corner { p: at(1.0, j as f32 / 18.0), uv: Vec2::ZERO, bend: bend.clone() }).collect();
            g.cord(edge, &e, 0.0046, false);
            for s in [-1.0f32, 1.0] {
                ball(g, edge, skull(0.72, s * 1.25, 0.008), vec3(0.008, 0.013, 0.013), &bend);
            }
        }
        _ => {}
    }
    if style == 1 {
        // a wing each side: feathers fanned back from the temple
        for sd in [-1.0f32, 1.0] {
            let root = skull(0.78, sd * 1.35, 0.006);
            for k in 0..5 {
                let f = k as f32 / 4.0;
                let way = vec3(sd * mix(0.34, 0.16, f), mix(1.0, 0.28, f), mix(-0.30, -1.0, f)).normalize();
                let long = mix(0.150, 0.095, f);
                let wide = way.cross(vec3(sd, 0.0, 0.0)).normalize_or(Vec3::Y);
                g.sheet(if k % 2 == 0 { edge } else { s }, 8, 3, false, &|i, j| {
                    let (t, u) = (i as f32 / 7.0, j as f32 - 1.0);
                    let w = 0.019 * (smooth(0.0, 0.25, t) * 0.5 + 0.5) * (1.0 - t.powi(3));
                    let p = root + way * t * long + wide * u * w + vec3(sd * (0.004 * k as f32 + 0.010 * t * t - 0.004 * u * u), 0.0, 0.0);
                    Corner { p, uv: vec2(u * 0.02, t * 0.1), bend: bend.clone() }
                });
            }
            ball(g, edge, root, vec3(0.008, 0.020, 0.020), &bend);
        }
    }
    if style == 2 {
        for sd in [-1.0f32, 1.0] {
            let root = skull(0.62, sd * 1.45, -0.004);
            let path: Vec<Vec3> = (0..14).map(|k| { let f = k as f32 / 13.0; root + vec3(sd * (0.090 * (f * 1.7).sin()), 0.130 * f * f + 0.010 * f, 0.030 * f - 0.05 * f * f) }).collect();
            let horn = Stuff::Linen;
            g.sheet(horn, 14, 12, true, &|i, j| {
                let f = i as f32 / 13.0;
                let way = (path[(i + 1).min(13)] - path[i.saturating_sub(1)]).normalize();
                let x = way.cross(Vec3::Z).normalize();
                let y = way.cross(x);
                let a = j as f32 / 12.0 * TAU;
                let r = 0.019 * (1.0 - f).powf(0.75) + 0.0012 * ((f * 40.0).sin()) * (1.0 - f);
                Corner { p: path[i] + (x * a.cos() + y * a.sin()) * r, uv: vec2(a * 0.02, f * 0.15), bend: bend.clone() }
            });
            ball(g, edge, root, vec3(0.012, 0.024, 0.024), &bend);
        }
    }
    if plume && style != 2 {
        // a crest from brow to nape
        g.sheet(Stuff::Second(Pattern::Plain), 24, 7, false, &|i, j| {
            let (f, u) = (i as f32 / 23.0, j as f32 / 6.0);
            let a = mix(-0.55, 2.45, f);
            let tall = 0.085 * smooth(-0.05, 0.22, f) * (1.0 - 0.35 * f) + 0.006 * (i as f32 * 2.4).sin();
            let r = vec2(half.z, 0.120) * 1.0;
            let mid = vec3(c.x, top - 0.115, c.z);
            let out = vec3(0.0, a.cos(), -a.sin());
            let base = mid + vec3(0.0, a.cos() * r.y, -a.sin() * r.x);
            let p = base + out * u * tall + vec3((1.0 - u) * 0.010 * (i as f32 * 1.7).sin(), 0.0, -0.03 * u * f);
            Corner { p, uv: vec2(f * 0.4, u * 0.08), bend: bend.clone() }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `MOLLY=base.vrm SKIN=donor.vrm cargo test --release -- --ignored soles`: what's cut on a real body.
    #[test]
    #[ignore]
    fn soles_keep_to_their_own_foot() {
        let read = |v: &str| hearth_assets::load(std::path::Path::new(&std::env::var(v).unwrap())).unwrap();
        let mut f = read("MOLLY");
        whole_skin(&mut f, &read("SKIN"));
        let d = Dummy::new(&f, false).unwrap();
        for n in ["shoes", "tallboots"] {
            for (s, c, t) in make(&d, n).parts {
                for t in t {
                    let x = t.map(|i| c[i as usize].p.x);
                    let across = x.iter().any(|x| *x > 0.0) && x.iter().any(|x| *x < 0.0);
                    assert!(!across, "{n} {s:?}: {:?}", t.map(|i| c[i as usize].p));
                    for i in t {
                        let c = &c[i as usize];
                        let other = d.bones.shins[if c.p.x > 0.0 { 1 } else { 0 }];
                        assert!(!c.bend.iter().any(|b| b.0 == other && b.1 > 0.05), "{n}: {c:?}");
                        assert!((c.bend.iter().map(|b| b.1).sum::<f32>() - 1.0).abs() < 0.02, "{n} {c:?}");
                    }
                }
            }
        }
    }

    /// A patch of a vest's cloth sat on the back of the head.
    #[test]
    fn necklines_stay_off_the_head() {
        let neck = vec3(0.0, 1.46, 0.0);
        for n in [Neckline::Round, Neckline::High, Neckline::Vee(0.05), Neckline::Square, Neckline::Wrap] {
            let keep = neckline(neck, n);
            assert!(keep(vec3(0.02, 1.62, -0.11)) < 0.0 && keep(vec3(0.0, 1.70, -0.09)) < 0.0, "{n:?} covers the back of the head");
            assert!(keep(vec3(0.12, 1.42, -0.01)) > 0.0 && keep(vec3(0.0, 1.38, -0.09)) > 0.0, "{n:?} leaves the shoulders bare");
        }
    }

    #[test]
    fn designs_have_names_places_and_are_the_same_again() {
        for (kind, slot) in KINDS {
            let mut seen = std::collections::HashSet::new();
            for n in 0..200u32 {
                let i = item(&format!("{kind}{n}")).unwrap();
                assert_eq!(i.slot, *slot);
                assert!(i.by.contains(&"w") || i.by.contains(&"m"));
                assert!(i.covers.iter().all(|c| ZONES.contains(c) || *c == "hair"), "{kind}{n}: {:?}", i.covers);
                if matches!(*kind, "shirt" | "blouses" | "tunics" | "jackets" | "wraps" | "bodices" | "dresses" | "robes") {
                    let p = plan_top(kind, n);
                    assert_eq!(format!("{p:?}"), format!("{:?}", plan_top(kind, n)));
                    seen.insert(format!("{p:?}"));
                }
            }
            assert!(seen.is_empty() || seen.len() > 190, "{kind}: only {} different", seen.len());
        }
        assert!(item("nothing12").is_none() && item("belt").is_some());
    }
}
