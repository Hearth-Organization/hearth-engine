//! A face to look at up close: a grown-up's features drawn a little toward an ideal (larger eyes, smaller nose and
//! chin), skin painted with pores, flush and make-up, eyes with a real iris and a wet surface, lashes and brows hair
//! by hair. Metres, Y up, facing +Z, on a `Human`.

use glam::{Vec2, Vec3, vec2, vec3};
use hearth_render::{DataKind, Material, MaterialKind, MeshData, Renderer, Vertex};

use crate::human::{Human, Quads};
use crate::strands::{Dice, smooth, strand};
use crate::tailor::Near;

/// One pull on the face: everything within `reach` of `at` scaled by `size` about it and moved by `shift`, fading out.
#[derive(Clone, Copy)]
pub struct Pull {
    pub at: Vec3,
    pub reach: Vec3,
    pub size: Vec3,
    pub shift: Vec3,
}

#[derive(Clone, Default)]
pub struct Sculpt(pub Vec<Pull>);

impl Sculpt {
    pub fn on(&self, mut p: Vec3) -> Vec3 {
        for k in &self.0 {
            let d = (p - k.at) / k.reach;
            let w = 1.0 - smooth(0.25, 1.0, d.length());
            if w > 0.0 {
                p += (p - k.at) * (k.size - Vec3::ONE) * w + k.shift * w;
            }
        }
        p
    }
}

/// Where the features are.
#[derive(Clone, Copy, Debug)]
pub struct Marks {
    /// The left eyeball's middle and radius (hers: +x), and the right one's.
    pub eyes: [Vec3; 2],
    pub eye_radius: f32,
    pub mouth: Vec3,
    pub nose: Vec3,
    pub chin: Vec3,
    pub head: Vec3,
}

pub fn marks(h: &Human) -> Marks {
    let of = |g: &str| -> Vec<Vec3> {
        let g = h.group(g);
        h.faces.iter().filter(|f| f.0 == g).flat_map(|f| f.1).map(|v| h.points[v as usize]).collect()
    };
    let mid = |l: &[Vec3]| (l.iter().copied().fold(Vec3::MAX, Vec3::min) + l.iter().copied().fold(Vec3::MIN, Vec3::max)) * 0.5;
    let (l, r) = (of("helper-l-eye"), of("helper-r-eye"));
    let (el, er) = (mid(&l), mid(&r));
    let radius = l.iter().map(|p| p.x).fold(f32::MIN, f32::max) - el.x;
    let body = h.group("body");
    let skin: Vec<Vec3> = h.faces.iter().filter(|f| f.0 == body).flat_map(|f| f.1).map(|v| h.points[v as usize]).collect();
    let front = |lo: f32, hi: f32| skin.iter().copied().filter(|p| p.x.abs() < 0.004 && p.y > lo && p.y < hi).fold(vec3(0.0, 0.0, -9.0), |a, b| if b.z > a.z { b } else { a });
    let nose = front(el.y - 0.060, el.y - 0.015);
    let mouth = front(el.y - 0.085, el.y - 0.055);
    let chin = front(el.y - 0.125, el.y - 0.095);
    Marks { eyes: [el, er], eye_radius: radius, mouth, nose, chin, head: h.bones[h.bone("head")].head }
}

/// The pulls that take a natural face toward the ideal of stylized games: `amount` 0 none, 1 all the way.
pub fn ideal(m: &Marks, amount: f32) -> Sculpt {
    let s = |x: f32, y: f32, z: f32| Vec3::ONE + (vec3(x, y, z) - Vec3::ONE) * amount;
    let mut l = Vec::new();
    let face = (m.eyes[0] + m.eyes[1]) * 0.5;
    // the back of the skull rounder, its front corner lower
    l.push(Pull { at: face + vec3(0.0, 0.085, -0.155), reach: vec3(0.12, 0.09, 0.09), size: Vec3::ONE, shift: vec3(0.0, 0.009, -0.004) });
    l.push(Pull { at: face + vec3(0.0, 0.100, -0.050), reach: vec3(0.10, 0.05, 0.05), size: Vec3::ONE, shift: vec3(0.0, -0.0035, 0.0) });
    // the lower face shorter and narrower, the jaw slim
    l.push(Pull { at: m.chin + vec3(0.0, 0.004, -0.045), reach: vec3(0.115, 0.070, 0.115), size: s(0.95, 0.93, 0.97), shift: vec3(0.0, 0.0036, -0.001) * amount });
    for side in [1.0f32, -1.0] {
        // the jaw's corners in, so the face tapers from the cheekbones
        l.push(Pull { at: vec3(side * 0.052, m.mouth.y - 0.004, m.mouth.z - 0.060), reach: vec3(0.036, 0.046, 0.055), size: Vec3::ONE, shift: vec3(-side * 0.0015, 0.0, 0.0) * amount });
        // ... with a soft corner under the ear
        l.push(Pull { at: vec3(side * 0.054, m.mouth.y - 0.010, m.mouth.z - 0.108), reach: vec3(0.034, 0.034, 0.040), size: Vec3::ONE, shift: vec3(side * 0.0010, -0.0085, -0.0015) });
    }
    // the nose small and short, its bridge soft
    l.push(Pull { at: m.nose + vec3(0.0, 0.004, -0.012), reach: vec3(0.034, 0.036, 0.036), size: s(0.84, 0.84, 0.82), shift: vec3(0.0, 0.0014, -0.0026) * amount });
    // the mouth a little narrower, the lips fuller
    l.push(Pull { at: m.mouth + vec3(0.0, 0.0, -0.008), reach: vec3(0.040, 0.022, 0.036), size: s(0.94, 1.02, 1.02), shift: vec3(0.0, 0.0020, 0.0) * amount });
    for (e, side) in [(m.eyes[0], 1.0), (m.eyes[1], -1.0)] {
        // the eyes large, a little tilted up at their outer corners
        l.push(Pull { at: e + vec3(0.0, 0.0, 0.008), reach: vec3(0.056, 0.050, 0.060), size: s(1.38, 1.40, 1.08), shift: vec3(side * 0.0016, -0.0030, 0.0010) * amount });
        l.push(Pull { at: e + vec3(side * 0.020, 0.001, 0.006), reach: vec3(0.018, 0.018, 0.03), size: Vec3::ONE, shift: vec3(side * 0.0010, 0.0022, 0.0) * amount });
        // soft cheeks
        l.push(Pull { at: e + vec3(side * 0.012, -0.036, 0.010), reach: vec3(0.040, 0.034, 0.045), size: Vec3::ONE, shift: vec3(side * 0.0010, 0.0, 0.0044) * amount });
    }
    // the forehead lower, smooth and a little forward
    l.push(Pull { at: face + vec3(0.0, 0.030, -0.075), reach: vec3(0.170, 0.150, 0.200), size: s(1.0, 0.93, 1.0), shift: Vec3::ZERO });
    // (smooth)
    l.push(Pull { at: face + vec3(0.0, 0.055, 0.010), reach: vec3(0.070, 0.050, 0.060), size: Vec3::ONE, shift: vec3(0.0, 0.0, 0.0025) * amount });
    Sculpt(l)
}

/// An anime head from a VRM model, fitted over ours: each part's name, shape (its `flat` the picture coordinates) and
/// picture, and where its features are. `chin` and `top` are the heights its chin and skull should come to.
pub struct AnimeHead {
    pub parts: Vec<(String, crate::tailor::Sheet, Option<usize>)>,
    pub marks: Marks,
}

pub fn anime_head(file: &hearth_assets::ModelFile, over: &Marks, top: f32, bigger: f32) -> Option<AnimeHead> {
    let mut raw: Vec<(String, crate::tailor::Sheet, Option<usize>)> = Vec::new();
    for mesh in &file.meshes {
        for (d, mat) in &mesh.parts {
            let Some(mat) = mat.and_then(|m| file.materials.get(m)) else { continue };
            let n = &mat.name;
            if !["_EYE", "_FACE", "Face_00_SKIN"].iter().any(|k| n.contains(k)) {
                continue;
            }
            let mut ids: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
            let mut s = crate::tailor::Sheet::default();
            for t in d.indices.chunks(3) {
                let t: Vec<u32> = t
                    .iter()
                    .map(|&i| {
                        *ids.entry(i).or_insert_with(|| {
                            s.points.push(Vec3::from(d.vertices[i as usize].pos));
                            s.flat.push(Vec2::from(d.vertices[i as usize].uv));
                            s.points.len() as u32 - 1
                        })
                    })
                    .collect();
                s.tris.push([t[0], t[1], t[2]]);
            }
            raw.push((n.clone(), s, mat.texture));
        }
    }
    let skin = raw.iter().find(|p| p.0.contains("Face_00_SKIN"))?.1.clone();
    let mid = |k: &str, side: f32| {
        let l: Vec<Vec3> = raw.iter().filter(|p| p.0.contains(k)).flat_map(|p| p.1.points.iter()).copied().filter(|p| p.x * side >= 0.0).collect();
        l.iter().sum::<Vec3>() / l.len().max(1) as f32
    };
    let ahead = skin.points.iter().copied().filter(|p| p.x.abs() < 0.004).collect::<Vec<_>>();
    let mouth = { let l: Vec<Vec3> = raw.iter().filter(|p| p.0.contains("FaceMouth")).flat_map(|p| p.1.points.iter()).copied().collect(); let far = l.iter().map(|p| p.z).fold(f32::MIN, f32::max); let y = l.iter().filter(|p| p.z > far - 0.012).map(|p| p.y).fold(f32::MAX, f32::min) + 0.001; ahead.iter().copied().filter(|p| (p.y - y).abs() < 0.012).max_by(|a, b| a.z.total_cmp(&b.z))? };
    let eyes = [mid("EyeIris", 1.0), mid("EyeIris", -1.0)];
    let nose = ahead.iter().copied().filter(|p| p.y > mouth.y + 0.008 && p.y < eyes[0].y).max_by(|a, b| a.z.total_cmp(&b.z))?;
    // the chin: the lowest place still well to the front
    let chin = ahead.iter().copied().filter(|p| p.y < mouth.y && p.z > mouth.z - 0.028).min_by(|a, b| a.y.total_cmp(&b.y))?;
    let high = skin.points.iter().map(|p| p.y).fold(f32::MIN, f32::max);
    let k = (top - over.chin.y) / (high - chin.y) * bigger;
    let to = |p: Vec3| vec3(p.x * k, over.chin.y + (p.y - chin.y) * k, over.chin.z - 0.016 + (p.z - chin.z) * k);
    for p in &mut raw {
        for q in &mut p.1.points {
            *q = to(*q);
        }
    }
    let marks = Marks { eyes: eyes.map(to), eye_radius: 0.016 * k, mouth: to(mouth), nose: to(nose), chin: to(chin), head: over.head };
    // a grown woman's proportions: a longer lower face, eyes not so tall, a firmer jaw, level brows, ears laid back
    let grow = |p: Vec3, brow: bool| -> Vec3 {
        let mut p = p;
        let (chin, eye) = (marks.chin.y, marks.eyes[0].y);
        let front = smooth(-0.01, 0.05, p.z);
        // the eyes drawn a little smaller, their outer corners lifted
        for (k, e) in marks.eyes.iter().enumerate() {
            let s = if k == 0 { 1.0 } else { -1.0 };
            let d = p - *e;
            let near = 1.0 - smooth(0.55, 1.45, vec2(d.x / 0.030, d.y / 0.030).length());
            p.y += (d.y * -0.24 + d.x * s * 0.10) * near * front;
            p.x += (d.x * -0.05 - s * 0.0058) * near * front;
        }
        // the corners of the mouth turned up a little
        {
            let d = p - marks.mouth;
            p.y += 0.0030 * smooth(0.002, 0.013, d.x.abs()) * (1.0 - smooth(0.012, 0.030, vec2(d.x, d.y * 1.4).length())) * front;
        }
        if brow {
            let u = ((p.x.abs() - 0.014) / 0.045).clamp(0.0, 1.0);
            p.y += -0.0178 + 0.0268 * u - 0.0080 * smooth(0.55, 1.0, u);
            p.x += p.x.signum() * 0.006 * u;
            p.x -= p.x.signum() * 0.004;
        }
        // everything from the chin to the eyes stretched, the brow and skull taking up the rest
        let y = p.y - chin;
        let (was, now) = (eye - chin, (eye - chin) * 1.135);
        let high = top - chin + 0.012;
        p.y = chin + if y < 0.0 { y } else if y < was { y * now / was } else { now + (y - was) * (high - now) / (high - was).max(0.01) };
        // slimmer cheeks, a jaw that isn't a point
        let low = 1.0 - smooth(chin - 0.002, chin + 0.075, p.y);
        let cheek = smooth(chin + 0.012, chin + 0.045, p.y) * smooth(chin + 0.105, chin + 0.060, p.y);
        p.x *= 0.97 - 0.075 * cheek * front + 0.20 * low * smooth(0.030, 0.006, p.x.abs()) * front;
        p
    };
    for (name, s, _) in &mut raw {
        let brow = name.contains("Brow");
        if brow {
            // fuller brows
            for side in [1.0f32, -1.0] {
                let mine = |p: &Vec3| p.x * side > 0.0;
                let l: Vec<f32> = s.points.iter().filter(|p| mine(p)).map(|p| p.y).collect();
                let mid = l.iter().sum::<f32>() / l.len().max(1) as f32;
                s.points.iter_mut().filter(|p| mine(p)).for_each(|p| p.y = mid + (p.y - mid) * 1.35);
            }
        }
        for q in &mut s.points {
            *q = grow(*q, brow);
        }
    }
    // (her own ears and the back of her skull stay: only the face is another's)
    for (name, s, _) in &mut raw {
        if name.contains("Face_00_SKIN") {
            let p = &s.points;
            s.tris.retain(|t| t.iter().all(|&i| { let q = p[i as usize]; q.z > 0.030 && (q.x.abs() < 0.072 || q.z > 0.060) }));
        }
    }
    let g = |p: Vec3| grow(p, false);
    let marks = Marks { eyes: marks.eyes.map(g), eye_radius: marks.eye_radius, mouth: g(marks.mouth), nose: g(marks.nose), chin: marks.chin, head: marks.head };
    Some(AnimeHead { parts: raw, marks })
}

/// Smooths small creases out of the skin round some places: (where, how far, how much).
pub fn soften(h: &mut Human, spots: &[(Vec3, f32, f32)], times: usize) {
    let g = h.group("body");
    let mut next: std::collections::HashMap<u32, Vec<u32>> = std::collections::HashMap::new();
    for (_, f, _) in h.faces.iter().filter(|f| f.0 == g) {
        for k in 0..4 {
            let (a, b) = (f[k], f[(k + 1) % 4]);
            if a != b && spots.iter().any(|s| h.points[a as usize].distance(s.0) < s.1 * 1.3) {
                next.entry(a).or_default().push(b);
                next.entry(b).or_default().push(a);
            }
        }
    }
    let weight = |p: Vec3| spots.iter().map(|s| s.2 * (1.0 - smooth(0.35, 1.0, p.distance(s.0) / s.1))).fold(0.0, f32::max);
    for _ in 0..times {
        let new: Vec<(u32, Vec3)> = next
            .iter()
            .filter(|(_, l)| l.len() >= 6)
            .map(|(v, l)| {
                let p = h.points[*v as usize];
                let mid = l.iter().map(|&b| h.points[b as usize]).sum::<Vec3>() / l.len() as f32;
                (*v, p.lerp(mid, weight(p)))
            })
            .collect();
        for (v, p) in new {
            h.points[v as usize] = p;
        }
    }
}

/// What to paint on the skin (linear colours).
#[derive(Clone, Copy, Debug)]
pub struct Paint {
    pub skin: Vec3,
    pub flush: Vec3,
    pub lips: Vec3,
    pub shadow: Vec3,
    pub liner: Vec3,
    /// Brows, and the scalp's shade under the hair.
    pub hair: Vec3,
    /// How much powder lies under the brows (0 for a head that brings its own).
    pub brows: f32,
    pub crown: Option<crate::strands::Crown>,
    pub makeup: f32,
}

impl Default for Paint {
    fn default() -> Paint {
        Paint { skin: vec3(0.78, 0.475, 0.360), flush: vec3(0.70, 0.24, 0.20), lips: vec3(0.52, 0.185, 0.160), shadow: vec3(0.33, 0.14, 0.12), liner: vec3(0.045, 0.022, 0.02), hair: vec3(0.085, 0.035, 0.022), brows: 1.0, crown: None, makeup: 1.0 }
    }
}

fn hash(p: (i32, i32, i32), k: u32) -> f32 {
    let mut h = (p.0 as u32).wrapping_mul(374_761_393) ^ (p.1 as u32).wrapping_mul(668_265_263) ^ (p.2 as u32).wrapping_mul(1_440_662_683) ^ k.wrapping_mul(2_246_822_519);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^= h >> 16;
    (h & 0xff_ffff) as f32 / 16_777_215.0
}

/// Smooth noise in space (0..1).
fn noise(p: Vec3, k: u32) -> f32 {
    let i = p.floor();
    let f = p - i;
    let u = f * f * (Vec3::splat(3.0) - 2.0 * f);
    let i = (i.x as i32, i.y as i32, i.z as i32);
    let at = |x, y, z| hash((i.0 + x, i.1 + y, i.2 + z), k);
    let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
    l(l(l(at(0, 0, 0), at(1, 0, 0), u.x), l(at(0, 1, 0), at(1, 1, 0), u.x), u.y), l(l(at(0, 0, 1), at(1, 0, 1), u.x), l(at(0, 1, 1), at(1, 1, 1), u.x), u.y), u.z)
}

fn clouds(p: Vec3, k: u32) -> f32 {
    noise(p, k) * 0.5 + noise(p * 2.1, k + 1) * 0.3 + noise(p * 4.3, k + 2) * 0.2
}

/// Little pillows of skin with creases between them: how far from a crease (0..1, about).
fn pillows(p: Vec3, k: u32) -> f32 {
    let c = p.floor();
    let (mut a, mut b) = (9.0f32, 9.0f32);
    for x in -1..=1 {
        for y in -1..=1 {
            for z in -1..=1 {
                let i = (c.x as i32 + x, c.y as i32 + y, c.z as i32 + z);
                let d = vec3(i.0 as f32 + hash(i, k), i.1 as f32 + hash(i, k + 1), i.2 as f32 + hash(i, k + 2)).distance(p);
                if d < a {
                    b = a;
                    a = d;
                } else if d < b {
                    b = d;
                }
            }
        }
    }
    b - a
}

/// Scattered points: how far the nearest is (in cells), and its own number.
fn spots(p: Vec3, k: u32) -> (f32, f32) {
    let c = p.floor();
    let mut best = (9.0f32, 0.0f32);
    for x in -1..=1 {
        for y in -1..=1 {
            for z in -1..=1 {
                let i = (c.x as i32 + x, c.y as i32 + y, c.z as i32 + z);
                let d = vec3(i.0 as f32 + hash(i, k), i.1 as f32 + hash(i, k + 1), i.2 as f32 + hash(i, k + 2)).distance(p);
                if d < best.0 {
                    best = (d, hash(i, k + 3));
                }
            }
        }
    }
    best
}

/// The fold above an upper lid: 1 in its line, 0 away from it.
fn crease_at(p: Vec3, lid: &[Vec3]) -> f32 {
    let (d, t) = lid_way(p, lid);
    let at = 0.0024 + 0.0024 * (t.clamp(0.0, 1.0) * std::f32::consts::PI).sin().max(0.0).powf(0.6);
    (-((d - at) / 0.000_85).powi(2)).exp() * smooth(0.02, 0.18, t) * smooth(1.0, 0.70, t)
}

/// How far from a lid's line, and how far along it (0..1).
fn lid_way(p: Vec3, lid: &[Vec3]) -> (f32, f32) {
    let mut best = (f32::MAX, 0.0);
    for (i, w) in lid.windows(2).enumerate() {
        let d = w[1] - w[0];
        let t = ((p - w[0]).dot(d) / d.length_squared().max(1e-12)).clamp(0.0, 1.0);
        let far = (w[0] + d * t).distance(p);
        if far < best.0 {
            best = (far, (i as f32 + t) / (lid.len() - 1) as f32);
        }
    }
    best
}

/// The lips' outline above and below the line where they meet, corner to middle: a real bow with its two peaks.
fn lip_edge(t: f32, upper: bool) -> f32 {
    const UP: [(f32, f32); 7] = [(0.0, 0.80), (0.10, 0.865), (0.21, 0.94), (0.42, 0.885), (0.64, 0.70), (0.85, 0.385), (1.0, 0.0)];
    const LOW: [(f32, f32); 7] = [(0.0, 1.0), (0.18, 1.0), (0.36, 0.93), (0.55, 0.76), (0.74, 0.49), (0.90, 0.20), (1.0, 0.0)];
    let l = if upper { &UP } else { &LOW };
    let p: Vec<Vec3> = l.iter().map(|q| vec3(q.0, q.1, 0.0)).collect();
    // (the points aren't evenly spaced: found by halving)
    let (mut a, mut b) = (0.0f32, 1.0f32);
    for _ in 0..14 {
        let m = (a + b) * 0.5;
        if crate::strands::along(&p, m).x < t { a = m } else { b = m }
    }
    crate::strands::along(&p, (a + b) * 0.5).y.max(0.0)
}

/// The fine shapes a base mesh is too coarse for, pressed into the finished skin: the lids' creases, open nostrils and
/// the nose's wings, the groove from nose to lip. Returns where the nostrils are, and how deep
/// inside one each point lies (0 to 1).
pub fn carve(q: &mut Quads, rest: &[Vec3], before: &Marks, m: &Marks, lid: &[Vec<Vec3>; 2]) -> (Vec<Vec3>, Vec<f32>) {
    let n = q.normals();
    let mut dark = vec![0.0f32; q.points.len()];
    // each nostril: the deepest hollow under the nose
    let under: Vec<usize> = (0..q.points.len()).filter(|&i| { let d = q.points[i] - m.nose; d.x.abs() < 0.013 && d.y < 0.004 && d.y > -0.016 && d.z < 0.002 && d.z > -0.022 }).collect();
    let mut holes = Vec::new();
    for s in [1.0f32, -1.0] {
        let best = under
            .iter()
            .filter(|&&i| { let x = q.points[i].x * s; x > 0.0018 && x < 0.0095 && n[i].y < 0.1 })
            .map(|&i| {
                let l: Vec<Vec3> = under.iter().map(|&j| q.points[j]).filter(|p| p.distance(q.points[i]) < 0.0048).collect();
                ((l.iter().sum::<Vec3>() / l.len() as f32 - q.points[i]).dot(n[i]), i)
            })
            .max_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, i)) = best {
            holes.push(q.points[i]);
        }
    }
    if holes.len() == 2 {
        // (the same on both sides)
        let c = vec3((holes[0].x - holes[1].x) * 0.5, (holes[0].y + holes[1].y) * 0.5, (holes[0].z + holes[1].z) * 0.5);
        holes = vec![c, vec3(-c.x, c.y, c.z)];
        println!("nostril {:?} from the nose tip", c - m.nose);
    }
    for (i, p) in q.points.iter_mut().enumerate() {
        let mut to = *p;
        for (k, h) in holes.iter().enumerate() {
            let s = if k == 0 { 1.0 } else { -1.0 };
            // (the opening lies a little outside and behind its deepest place)
            let d = *p - *h - vec3(s * 0.0005, 0.0010, -0.0020);
            // up into the nose, longer front to back than across
            let far = (d.x * d.x / (0.0040f32 * 0.0040) + d.y * d.y / (0.0040f32 * 0.0040) + d.z * d.z / (0.0062f32 * 0.0062)).sqrt();
            let faces_out = smooth(0.40, 0.15, n[i].y) * (1.0 - smooth(0.25, 0.55, n[i].x * s) * smooth(0.0008, 0.0026, d.x * s));
            let deep = (1.0 - smooth(0.62, 1.0, far)) * faces_out;
            to += vec3(0.0, 0.0035, -0.0110) * deep;
            dark[i] = dark[i].max(smooth(0.0, 0.55, (1.0 - smooth(0.62, 1.12, far)) * faces_out));
            // the wing: a little fuller, with a groove behind it
            let w = *h + vec3(s * 0.0052, 0.0022, -0.0012);
            to += n[i] * 0.000_35 * (-((*p - w) / 0.0036).length_squared()).exp();
            let g = *h + vec3(s * 0.0082, 0.0046, -0.0050);
            to -= n[i] * 0.000_55 * (-((*p - g) / vec3(0.0026, 0.0048, 0.0044)).length_squared()).exp();
        }
        for (k, e) in m.eyes.iter().enumerate() {
            if p.distance(*e) < 0.040 && p.y > e.y - 0.004 && lid[k].len() > 1 {
                let f = crease_at(*p, &lid[k]);
                let (d, _) = lid_way(*p, &lid[k]);
                to -= n[i] * (0.000_70 * f);
                // the lid below the fold swells a little over the ball
                to += n[i] * 0.000_25 * (-((d - 0.0018) / 0.0015).powi(2)).exp() * smooth(e.y + 0.001, e.y + 0.004, p.y);
            }
        }
        // the groove between nose and lip, its two soft ridges running into the bow's peaks
        let r = rest[i] - before.mouth;
        let y = r.y - LIP_SEAM;
        let along = smooth(0.0085, 0.0125, y) * smooth(0.0235, 0.0170, y) * smooth(-0.03, -0.02, r.z);
        if along > 0.0 && r.x.abs() < 0.014 {
            to -= n[i] * 0.000_55 * (-(r.x / 0.0028).powi(2)).exp() * along;
            to += n[i] * 0.000_22 * (-((r.x.abs() - 0.0050) / 0.0022).powi(2)).exp() * along;
        }
        // the lips just touch, all the way into the corners
        if r.x.abs() < 0.030 && r.z > -0.045 && y.abs() < 0.018 {
            let shut = 0.000_85 * smooth(0.0268, 0.0225, r.x.abs()) * (-(y / 0.0042).powi(2)).exp();
            to.y -= if y > 0.0 { shut } else { -shut };
        }
        let t = (r.x.abs() / 0.0238).min(1.0);
        if r.x.abs() < 0.034 && r.z > -0.04 && y.abs() < 0.022 {
            let front = smooth(-0.03, -0.018, r.z) * (1.0 - t * t);
            // the bow: two soft peaks, with a dip between, and a fuller middle below it
            to.y += 0.000_25 * (-((r.x.abs() - 0.0046) / 0.0026).powi(2) - ((y - 0.0100) / 0.0026).powi(2)).exp();
            to.y -= 0.000_15 * (-(r.x / 0.0028).powi(2) - ((y - 0.0098) / 0.0022).powi(2)).exp();
            to += n[i] * 0.000_35 * (-(r.x / 0.0040).powi(2) - ((y - 0.0036) / 0.0030).powi(2)).exp();
            to += (n[i] * 0.000_25 + vec3(0.0, 0.000_30, 0.0)) * (-((r.x.abs() - 0.0115) / 0.0050).powi(2) - ((y - 0.0052) / 0.0034).powi(2)).exp();
            // the lower lip: two pillows
            to += n[i] * 0.000_40 * (-((r.x.abs() - 0.0062) / 0.0048).powi(2) - ((y + 0.0055) / 0.0035).powi(2)).exp();
            // ... thinning toward the corners
            to += (n[i] * -0.000_9 + vec3(0.0, 0.000_7, 0.0)) * (-((r.x.abs() - 0.0170) / 0.0050).powi(2) - ((y + 0.0062) / 0.0040).powi(2)).exp();
            // a thin raised line where lip meets skin, felt more than seen
            let e = if y > 0.0 { 0.0104 * lip_edge(t, true) - y } else { 0.0108 * lip_edge(t, false) + y };
            to += n[i] * 0.000_18 * (-((e + 0.0002) / 0.0014).powi(2)).exp() * front;
        }
        *p = to;
    }
    (holes, dark)
}

/// Pores: small round pits scattered evenly (how deep here, 0..1).
fn pores(p: Vec3, k: u32) -> f32 {
    let c = p.floor();
    let mut deep: f32 = 0.0;
    for x in -1..=1 {
        for y in -1..=1 {
            for z in -1..=1 {
                let i = (c.x as i32 + x, c.y as i32 + y, c.z as i32 + z);
                let at = vec3(i.0 as f32 + hash(i, k), i.1 as f32 + hash(i, k + 1), i.2 as f32 + hash(i, k + 2));
                let r = 0.20 + 0.28 * hash(i, k + 3);
                deep = deep.max(1.0 - smooth(0.0, r, at.distance(p)));
            }
        }
    }
    deep
}

/// Where the lips meet, above the mouth's front (metres, on the base mesh).
const LIP_SEAM: f32 = -0.0072;

/// The skin's pictures: colour, bumps, and openness-roughness-metal, `n` by `n`.
pub struct Skin {
    pub n: usize,
    pub color: Vec<u8>,
    pub normal: Vec<u8>,
    pub orm: Vec<u8>,
    /// How many metres of skin the picture covers.
    pub cover: f32,
}

/// New picture coordinates for the head alone: wrapped round it, the face given the most room.
pub fn wrap_head(q: &mut Quads, m: &Marks) {
    let c = vec2(0.0, m.eyes[0].z - 0.075);
    let (lo, hi) = q.points.iter().fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p.y), a.1.max(p.y)));
    let turn = |p: Vec3| (p.x - c.x).atan2(p.z - c.y) / std::f32::consts::PI;
    for (f, t) in q.faces.iter().zip(&mut q.uvs) {
        let mut a = f.map(|v| turn(q.points[v as usize]));
        let (l, h) = (a.iter().copied().fold(f32::MAX, f32::min), a.iter().copied().fold(f32::MIN, f32::max));
        if h - l > 1.0 {
            // across the seam at the back
            // (each face belongs to the end its middle is on)
            let left = f.iter().map(|&v| q.points[v as usize].x).sum::<f32>() > 0.0;
            for x in &mut a {
                if left && *x < 0.0 {
                    *x = 1.0;
                } else if !left && *x > 0.0 {
                    *x = -1.0;
                }
            }
        }
        for k in 0..4 {
            let x = a[k];
            let y = (hi - q.points[f[k] as usize].y) / (hi - lo);
            let wide = if x > 1.0 { 2.0 - bulge(2.0 - x) } else { bulge(x) };
            t[k] = vec2(0.5 + 0.5 * wide, 0.002 + 0.996 * y);
        }
    }
}

/// Takes the inside of the mouth out of the head's skin (`rest`: the same points before the face was reshaped).
pub fn mouth_inside(q: &mut Quads, rest: &[Vec3], before: &Marks) -> Quads {
    // what lies behind the closed lips, looking from the front
    let at = |v: u32| rest[v as usize] - before.mouth;
    let round = |c: Vec3| c.x.abs() < 0.055 && (c.y - LIP_SEAM).abs() < 0.055 && c.z > -0.14;
    let near: Vec<[Vec3; 3]> = q.faces.iter().filter(|f| round(at(f[0]))).flat_map(|f| [[at(f[0]), at(f[1]), at(f[2])], [at(f[0]), at(f[2]), at(f[3])]]).collect();
    // (sorted into small squares, so each face only asks the ones in front of it)
    let square = |x: f32, y: f32| ((x / 0.0015).floor() as i32, (y / 0.0015).floor() as i32);
    let mut over: std::collections::HashMap<(i32, i32), Vec<u32>> = std::collections::HashMap::new();
    for (i, t) in near.iter().enumerate() {
        let (lo, hi) = (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]));
        let (lo, hi) = (square(lo.x, lo.y), square(hi.x, hi.y));
        for x in lo.0..=hi.0 {
            for y in lo.1..=hi.1 {
                over.entry((x, y)).or_default().push(i as u32);
            }
        }
    }
    let inside = |f: &[u32; 4]| {
        let c = f.iter().map(|&v| at(v)).sum::<Vec3>() * 0.25;
        round(c)
            && over.get(&square(c.x, c.y)).is_some_and(|l| l.iter().map(|&i| &near[i as usize]).any(|t| {
                let p = t.map(|p| vec2(p.x - c.x, p.y - c.y));
                let area = (p[1] - p[0]).perp_dot(p[2] - p[0]);
                if area.abs() < 1e-14 {
                    return false;
                }
                let (a, b) = (p[1].perp_dot(p[2]) / area, p[2].perp_dot(p[0]) / area);
                let d = 1.0 - a - b;
                a > 0.0 && b > 0.0 && d > 0.0 && t[0].z * a + t[1].z * b + t[2].z * d > c.z + 0.000_6
            }))
    };
    // ... and joins up with the hollow of the mouth
    let hidden: Vec<bool> = q.faces.iter().map(inside).collect();
    let mut by: std::collections::HashMap<u32, Vec<usize>> = std::collections::HashMap::new();
    for (i, f) in q.faces.iter().enumerate().filter(|(i, _)| hidden[*i]) {
        for v in f {
            by.entry(*v).or_default().push(i);
        }
    }
    let mut taken = vec![false; q.faces.len()];
    let start = (0..q.faces.len()).filter(|&i| hidden[i]).min_by(|&a, &b| at(q.faces[a][0]).distance(vec3(0.0, LIP_SEAM, -0.03)).total_cmp(&at(q.faces[b][0]).distance(vec3(0.0, LIP_SEAM, -0.03))));
    let mut todo: Vec<usize> = start.into_iter().collect();
    while let Some(i) = todo.pop() {
        if !std::mem::replace(&mut taken[i], true) {
            todo.extend(q.faces[i].iter().flat_map(|v| &by[v]).copied().filter(|&j| !taken[j]));
        }
    }
    let mut out = Quads { points: q.points.clone(), weights: q.weights.clone(), from: q.from.clone(), faces: Vec::new(), uvs: Vec::new() };
    let (faces, uvs) = (std::mem::take(&mut q.faces), std::mem::take(&mut q.uvs));
    for ((f, t), taken) in faces.into_iter().zip(uvs).zip(taken) {
        let to = if taken { &mut out } else { &mut *q };
        to.faces.push(f);
        to.uvs.push(t);
    }
    out
}

/// A rounder skull: the crown raised, the corner where the forehead turns into it taken back. `c`: the middle of the
/// skull. By how much, every ten degrees from the brow over the top to the back of the head, along the middle.
pub fn round_skull(points: &mut [Vec3], c: Vec3) {
    const BY: [f32; 19] = [1.0, 0.996, 0.987, 0.977, 0.966, 0.970, 0.994, 1.028, 1.043, 1.043, 1.032, 1.021, 1.013, 1.010, 1.016, 1.010, 1.004, 1.0, 1.0];
    for p in points {
        let d = *p - c;
        let a = d.y.atan2(d.z).to_degrees() / 10.0;
        if d.y > 0.0 && (0.0..18.0).contains(&a) {
            let k = a.floor() as usize;
            let (t, w) = (a - k as f32, 1.0 - smooth(0.015, 0.080, d.x.abs()));
            let t = t * t * (3.0 - 2.0 * t);
            let by = BY[k] + (BY[k + 1] - BY[k]) * t;
            *p = c + d * (1.0 + (by - 1.0) * w);
        }
    }
}

/// Smooths the finished skin round some places: (where, how far, how much).
pub fn ease(q: &mut Quads, spots: &[(Vec3, f32, f32)], times: usize) {
    let weight = |p: Vec3| spots.iter().map(|s| s.2 * (1.0 - smooth(0.35, 1.0, p.distance(s.0) / s.1))).fold(0.0, f32::max);
    let mut edges: std::collections::BTreeMap<(u32, u32), u32> = std::collections::BTreeMap::new();
    for f in &q.faces {
        for k in 0..4 {
            let (a, b) = (f[k], f[(k + 1) % 4]);
            if a != b && spots.iter().any(|s| q.points[a as usize].distance(s.0) < s.1 * 1.1) {
                *edges.entry((a.min(b), a.max(b))).or_default() += 1;
            }
        }
    }
    // (a point on an open edge only follows its neighbours along that edge)
    let rim: std::collections::HashSet<u32> = edges.iter().filter(|e| *e.1 == 1).flat_map(|e| [e.0.0, e.0.1]).collect();
    let mut next: std::collections::BTreeMap<u32, Vec<u32>> = std::collections::BTreeMap::new();
    for ((a, b), n) in edges {
        for (a, b) in [(a, b), (b, a)] {
            if n == 1 || !rim.contains(&a) {
                next.entry(a).or_default().push(b);
            }
        }
    }
    let list: Vec<(usize, Vec<u32>, f32)> = next.into_iter().filter(|(_, l)| l.len() >= 2).map(|(v, l)| (v as usize, l, weight(q.points[v as usize]))).filter(|l| l.2 > 0.0).collect();
    for _ in 0..times {
        let new: Vec<Vec3> = list.iter().map(|(v, l, w)| q.points[*v].lerp(l.iter().map(|&b| q.points[b as usize]).sum::<Vec3>() / l.len() as f32, *w)).collect();
        for (l, p) in list.iter().zip(new) {
            q.points[l.0] = p;
        }
    }
}

/// How much of the open air each point of the skin sees within `reach` (1 all of it, 0 none): what darkens nostrils,
/// the corners of the mouth, the folds of the lids and the ears.
pub fn openness(q: &Quads, reach: f32) -> Vec<f32> {
    let n = q.normals();
    let size = 0.0018f32;
    let cell = |p: Vec3| { let c = (p / size).floor(); (c.x as i32, c.y as i32, c.z as i32) };
    let tris: Vec<[Vec3; 3]> = q.faces.iter().flat_map(|f| { let p = f.map(|v| q.points[v as usize]); [[p[0], p[1], p[2]], [p[0], p[2], p[3]]] }).collect();
    let mut at: std::collections::HashMap<(i32, i32, i32), Vec<u32>> = std::collections::HashMap::new();
    for (i, t) in tris.iter().enumerate() {
        let (lo, hi) = (cell(t[0].min(t[1]).min(t[2])), cell(t[0].max(t[1]).max(t[2])));
        for x in lo.0..=hi.0 {
            for y in lo.1..=hi.1 {
                for z in lo.2..=hi.2 {
                    at.entry((x, y, z)).or_default().push(i as u32);
                }
            }
        }
    }
    let used: Vec<bool> = { let mut u = vec![false; q.points.len()]; q.faces.iter().flatten().for_each(|&v| u[v as usize] = true); u };
    const RAYS: usize = 24;
    let look = |v: usize| -> f32 {
        if !used[v] {
            return 1.0;
        }
        let up = n[v];
        let side = up.any_orthonormal_vector();
        let over = up.cross(side);
        let o = q.points[v] + up * 0.000_15;
        let turn = hash((v as i32, 3, 5), 7) * std::f32::consts::TAU;
        let mut seen = 0.0;
        for k in 0..RAYS {
            let (a, r) = (k as f32 * 2.399_963 + turn, ((k as f32 + 0.5) / RAYS as f32).sqrt());
            let d = side * (a.cos() * r) + over * (a.sin() * r) + up * (1.0 - r * r).sqrt();
            let mut far = reach;
            let mut last = (i32::MAX, 0, 0);
            let mut t = 0.0;
            while t < far {
                let c = cell(o + d * t);
                t += size * 0.5;
                if c == last {
                    continue;
                }
                last = c;
                for &i in at.get(&c).map(|l| l.as_slice()).unwrap_or_default() {
                    let t = &tris[i as usize];
                    let (e1, e2) = (t[1] - t[0], t[2] - t[0]);
                    let h = d.cross(e2);
                    let a = e1.dot(h);
                    if a.abs() < 1e-16 {
                        continue;
                    }
                    let s = o - t[0];
                    let (u, k) = (s.dot(h) / a, s.cross(e1));
                    let (w, x) = (d.dot(k) / a, e2.dot(k) / a);
                    if u >= 0.0 && w >= 0.0 && u + w <= 1.0 && x > 0.000_1 {
                        far = far.min(x);
                    }
                }
            }
            seen += (far / reach).min(1.0).powf(0.6);
        }
        seen / RAYS as f32
    };
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let count = q.points.len();
    let step = count.div_ceil(threads * 4).max(1);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut out = vec![1.0f32; count];
    let parts: Vec<std::sync::Mutex<&mut [f32]>> = out.chunks_mut(step).map(std::sync::Mutex::new).collect();
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(part) = parts.get(i) else { break };
                for (k, x) in part.lock().unwrap().iter_mut().enumerate() {
                    *x = look(i * step + k);
                }
            });
        }
    });
    drop(parts);
    // (a little smoothing takes out the grain of so few looks)
    for _ in 0..2 {
        let mut sum = vec![(0.0f32, 0u32); count];
        for f in &q.faces {
            let m = f.iter().map(|&v| out[v as usize]).sum::<f32>() * 0.25;
            f.iter().for_each(|&v| { sum[v as usize].0 += m; sum[v as usize].1 += 1; });
        }
        for (x, (s, n)) in out.iter_mut().zip(sum) {
            if n > 0 {
                *x = s / n as f32;
            }
        }
    }
    out
}

fn bulge(x: f32) -> f32 {
    1.55 * x - 0.55 * x * x * x
}

/// Paints skin over `body` (already smoothed; picture coordinates as MakeHuman's). `lip` for the base's own points.
/// `air` is how open each point of `body` is (see `openness`), or empty.
/// `rest` is where each point of `body` was on the face before it was reshaped (`before` its landmarks): the lips are
/// drawn there.
pub fn paint_skin(h: &Human, body: &Quads, rest: &[Vec3], before: &Marks, m: &Marks, lid: &[Vec<Vec3>; 2], look: &Paint, air: &[f32], n: usize) -> Skin {
    // finger ends and knuckles, a little redder
    let red: Vec<Vec3> = h.bones.iter().filter(|b| b.name.starts_with("finger")).flat_map(|b| [b.head, b.tail]).collect();
    #[derive(Clone, Copy)]
    struct Texel {
        color: Vec3,
        height: f32,
        rough: f32,
        open: f32,
        grain: f32,
        size: Vec2,
        set: bool,
        /// How far out it lies: what's outermost is what's seen (the inside of the mouth never paints over the lips).
        out: f32,
    }
    let mut px: Vec<Texel> = (0..n * n).map(|_| Texel { color: look.skin, height: 0.0, rough: 0.5, open: 1.0, grain: 0.5, size: Vec2::ONE, set: false, out: -1.0 }).collect();
    let faces: Vec<([u32; 3], [Vec2; 3])> = body.faces.iter().zip(&body.uvs).flat_map(|(f, t)| [([f[0], f[1], f[2]], [t[0], t[1], t[2]]), ([f[0], f[2], f[3]], [t[0], t[2], t[3]])]).collect();
    let cores = std::thread::available_parallelism().map(|x| x.get()).unwrap_or(4);
    let per = n.div_ceil(cores * 4);
    let eye_mid = (m.eyes[0] + m.eyes[1]) * 0.5;
    // each finger's last bone and joints, and the way its nail faces
    struct Finger {
        /// Its nail's size beside the others'.
        size: f32,
        thumb: bool,
        tip: Vec3,
        along: Vec3,
        back: Vec3,
        across: Vec3,
        joints: Vec<Vec3>,
    }
    let fingers: Vec<Finger> = {
        let bone = |n: String| h.bones.iter().find(|b| b.name == n);
        let mut l = Vec::new();
        for side in ["L", "R"] {
            for k in 1..=5 {
                let (Some(a), Some(b), Some(c)) = (bone(format!("finger{k}-1.{side}")), bone(format!("finger{k}-2.{side}")), bone(format!("finger{k}-3.{side}"))) else { continue };
                let along = (c.tail - c.head).normalize_or(Vec3::NEG_Y);
                // a finger folds toward the palm: its back is the outside of the fold
                let bend = (b.tail - b.head).normalize_or(along) - (a.tail - a.head).normalize_or(along);
                let other = bone(format!("finger{}-1.{side}", if k < 5 { k + 1 } else { 4 })).map(|o| o.head - a.head).unwrap_or(Vec3::Z);
                let mut back = along.cross(other * if k < 5 { 1.0 } else { -1.0 }).normalize_or(Vec3::Z);
                if back.dot(bend) > 0.0 {
                    back = -back;
                }
                l.push(Finger { size: [1.15, 0.97, 1.0, 0.95, 0.80][k - 1], thumb: k == 1, tip: c.tail, along, back, across: along.cross(back), joints: vec![a.head, b.head, c.head] });
            }
        }
        l
    };
    let shade = |p: Vec3, q0: Vec3| -> (Vec3, f32, f32, f32, f32) {
        let mm = p * 1000.0;
        let on_face = 1.0 - smooth(0.10, 0.16, p.distance(eye_mid + vec3(0.0, -0.03, -0.03)));
        let mut c = look.skin * (0.90 + 0.20 * clouds(mm / 14.0, 3)) * (0.95 + 0.10 * clouds(mm / 2.2, 5));
        // blotches so faint they only keep it from looking like plastic
        c = c.lerp(c * vec3(1.04, 0.90, 0.87), smooth(0.42, 0.75, clouds(mm / 5.5, 9)) * 0.60);
        // faint freckles over nose and cheeks, no two alike
        let sunny = on_face * (-((p - m.nose - vec3(0.0, 0.010, -0.02)) / vec3(0.046, 0.018, 0.05)).length_squared()).exp();
        if sunny > 0.02 {
            let (d, id) = spots(mm / 2.6, 101);
            let big = 0.10 + 0.16 * id;
            c = c.lerp(c * vec3(0.84, 0.66, 0.54), (1.0 - smooth(big * 0.5, big, d)) * sunny * smooth(0.35, 0.95, (id * 7.3).fract()) * 0.55);
        }
        let mut flush = 0.0f32;
        for (e, s) in [(m.eyes[0], 1.0f32), (m.eyes[1], -1.0)] {
            let q = (p - (e + vec3(s * 0.020, -0.037, 0.010))) / vec3(0.027, 0.018, 0.04);
            flush += 0.42 * look.makeup * (-q.length_squared() * 1.5).exp();
        }
        flush += 0.30 * (-((p - m.nose) / vec3(0.012, 0.010, 0.014)).length_squared()).exp();
        flush += 0.16 * (-((p - m.chin) / vec3(0.016, 0.012, 0.02)).length_squared()).exp();
        // ears
        flush += 0.35 * smooth(0.064, 0.080, p.x.abs()) * on_face;
        for j in &red {
            flush += 0.20 * (-(p.distance_squared(*j)) / (0.0085 * 0.0085)).exp();
        }
        c = c.lerp(look.flush * 0.55 + c * 0.55, flush.min(0.8));
        // colour in zones, as blood lies under a face: forehead paler and yellower, cheeks to nose redder, jaw cooler
        let high = smooth(m.eyes[0].y + 0.008, m.eyes[0].y + 0.05, p.y) * on_face;
        let low = smooth(m.mouth.y + 0.004, m.chin.y, p.y) * on_face;
        c *= Vec3::ONE.lerp(vec3(1.02, 1.03, 0.97), high * 0.8).lerp(vec3(0.97, 0.985, 1.01), low * 0.7);
        let mut rough = 0.64 - 0.08 * on_face * (-((p - (eye_mid + vec3(0.0, 0.0, 0.02))) / vec3(0.022, 0.07, 0.05)).length_squared()).exp();
        rough += (clouds(mm / 3.0, 21) - 0.5) * 0.20;
        // pores, strongest on nose and cheeks; the finest skin lines everywhere
        let nose_near = (-((p - m.nose) / vec3(0.030, 0.034, 0.03)).length_squared()).exp();
        let cheeks: f32 = [1.0f32, -1.0].iter().map(|s| (-((p - m.nose - vec3(s * 0.020, 0.004, -0.018)) / vec3(0.016, 0.018, 0.03)).length_squared()).exp()).sum();
        let brow_up = smooth(m.eyes[0].y + 0.022, m.eyes[0].y + 0.050, p.y) * on_face;
        // how coarse the skin is here: coarsest on the nose and beside it, finer on the forehead, finest at the edges
        let mut grain = (0.34 + 0.75 * nose_near.max(cheeks * 0.85)) * (1.0 - 0.25 * brow_up);
        let pore = pores(mm / 0.95, 31) * (0.22 + 1.0 * nose_near.max(cheeks * 0.9)) * on_face;
        // a pore is a little dark hole, and the skin between creases a little paler
        c *= Vec3::ONE.lerp(vec3(0.70, 0.52, 0.46), (pore * 0.26).min(0.4));
        let lines = noise(vec3(mm.x * 2.6 + mm.y * 0.9, mm.y * 2.2 - mm.x * 0.7, mm.z * 2.4), 41) + 0.6 * noise(mm * 4.4, 43);
        let mut height = -pore * 0.000_260 + (lines - 0.8) * 0.000_110 * (0.35 + 0.65 * grain);
        // shade under and round the eyes
        // how thin it is: ears, the nose's wings, fingers
        let mut open = 0.04 + 0.9 * smooth(0.062, 0.074, p.x.abs()) * smooth(0.10, 0.06, (p.y - eye_mid.y).abs()) * on_face;
        open += 0.45 * (-((p - m.nose - vec3(0.0, -0.004, -0.006)) / vec3(0.013, 0.010, 0.012)).length_squared()).exp();
        for j in &red {
            open += 0.35 * (-(p.distance_squared(*j)) / (0.011 * 0.011)).exp();
        }
        let open = open.min(1.0);
        // shine where skin is taut and oily: nose, cheekbones, brow bone, chin; the rest stays soft
        for (at, wide, much) in [
            (m.nose + vec3(0.0, 0.004, 0.0), vec3(0.008, 0.016, 0.014), 0.20f32),
            (m.eyes[0] + vec3(0.022, -0.020, 0.0), vec3(0.018, 0.009, 0.03), 0.17),
            (m.eyes[1] + vec3(-0.022, -0.020, 0.0), vec3(0.018, 0.009, 0.03), 0.17),
            (m.chin + vec3(0.0, 0.006, 0.0), vec3(0.010, 0.008, 0.02), 0.14),
            (eye_mid + vec3(0.0, 0.040, 0.02), vec3(0.030, 0.014, 0.04), 0.13),
        ] {
            rough -= much * (-((p - at) / wide).length_squared()).exp();
        }
        for (k, e) in m.eyes.iter().enumerate() {
            if p.distance(*e) > 0.045 {
                continue;
            }
            let s = if k == 0 { 1.0 } else { -1.0 };
            let near_lid = |l: &Vec<Vec3>| l.windows(2).map(|w| { let d = w[1] - w[0]; let t = ((p - w[0]).dot(d) / d.length_squared().max(1e-12)).clamp(0.0, 1.0); (w[0] + d * t).distance(p) }).fold(f32::MAX, f32::min);
            let up = near_lid(&lid[k]);
            let above = smooth(-0.004, 0.004, p.y - e.y);
            let outer = smooth(-0.012, 0.022, (p.x - e.x) * s);
            // shadow over the lid, deeper toward the outer corner
            let sh = (1.0 - smooth(0.001, 0.0125 + 0.004 * outer, up)) * (0.35 + 0.65 * outer) * (0.10 + 0.90 * above) * look.makeup;
            c = c.lerp(look.shadow * 0.8 + c * 0.22, sh * 0.72);
            rough -= sh * 0.10;
            // a line along the lashes
            let li = 1.0 - smooth(0.000_5 + 0.000_6 * outer, 0.001_3 + 0.001_2 * outer, up);
            c = c.lerp(look.liner, li * 0.92 * look.makeup.max(0.4) * (0.25 + 0.75 * above));
            // soft violet-brown in the hollow under the eye and at its inner corner
            // the lids are the finest skin there is
            grain *= 1.0 - 0.92 * (1.0 - smooth(0.004, 0.0125, up));
            height *= 1.0 - 0.75 * (1.0 - smooth(0.004, 0.0125, up));
            // the crease above the lashes
            let fold = crease_at(p, &lid[k]);
            c = c.lerp(c * vec3(0.72, 0.52, 0.50), fold * above * 0.75);
            let hollow = (-((p - (*e + vec3(-s * 0.010, -0.018, 0.006))) / vec3(0.013, 0.0075, 0.02)).length_squared()).exp();
            c = c.lerp(c * vec3(0.90, 0.78, 0.82), hollow * 0.25);
            // the wet pink rim and corner of the eye
            let ball = p.distance(*e);
            let rim = (1.0 - smooth(m.eye_radius * 1.02, m.eye_radius * 1.16, ball)) * look.brows;
            c = c.lerp(vec3(0.46, 0.15, 0.13), rim * 0.55 * (1.0 - above * 0.6));
            rough = rough + (0.22 - rough) * rim;
        }
        // hands: the skin's fine diamond creases, lines over the knuckles, veins, nails
        if on_face <= 0.0 {
            let net = 1.0 - smooth(0.0, 0.30, pillows(mm / 1.25, 71));
            height -= net * 0.000_085;
            c *= 1.0 - 0.05 * net;
            let vein = (noise(mm / 17.0, 73) - 0.5).abs() + (noise(mm / 8.0, 74) - 0.5).abs() * 0.25;
            c = c.lerp(c * vec3(0.86, 0.95, 1.04), (1.0 - smooth(0.02, 0.10, vein)) * 0.35);
            // (a nail belongs to the finger it's on, not to the one lying beside it)
            let mine = fingers.iter().map(|g| { let a = g.joints[2]; let d = g.tip - a; let t = ((p - a).dot(d) / d.length_squared()).clamp(0.0, 1.0); p.distance(a + d * t) }).enumerate().min_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0);
            for (which, g) in fingers.iter().enumerate() {
                if p.distance(g.tip) > 0.12 {
                    continue;
                }
                for (i, j) in g.joints.iter().enumerate().filter(|(i, _)| !(g.thumb && *i == 0)) {
                    let d = p - *j;
                    let (run, out) = (d.dot(g.along), d.dot(g.back));
                    if d.length() < 0.022 && out > 0.0 {
                        let wide = if i == 0 { 0.0065 } else { 0.0042 };
                        let near = (-(run / wide).powi(2)).exp() * smooth(0.001, 0.005, out);
                        let way = run * 1000.0 + (noise(mm * 0.45, 81 + i as u32) - 0.5) * 2.2 + d.dot(g.across) * d.dot(g.across) * 9000.0;
                        let line = 1.0 - smooth(0.0, 0.34, ((way / if i == 0 { 2.1 } else { 1.35 }).fract().abs() - 0.5).abs() * 2.0);
                        height -= line * near * if i == 0 { 0.000_20 } else { 0.000_38 };
                        c = c.lerp(c * vec3(0.98, 0.80, 0.76), near * (0.35 + 0.55 * line));
                    }
                }
                // the nail
                let d = p - (g.tip - g.along * 0.0075 * g.size);
                let (u, v, up) = (d.dot(g.across) / (0.0056 * g.size), d.dot(g.along) / (0.0072 * g.size), d.dot(g.back));
                if mine == Some(which) && up > 0.0015 && u.abs() < 1.5 && v.abs() < 1.5 {
                    let shape = (u.abs().powf(2.6) + if v < 0.0 { (-v).powf(2.2) } else { v.powf(3.4) }).powf(0.4);
                    let nail = 1.0 - smooth(0.93, 1.0, shape);
                    let rim = (-((shape - 1.03) / 0.07).powi(2)).exp();
                    c = c.lerp(c * vec3(0.93, 0.70, 0.66), rim * 0.55);
                    height -= rim * 0.000_12;
                    if nail > 0.0 {
                        let moon = 1.0 - smooth(-0.04, 0.10, v + 0.70 + u * u * 0.45);
                        let edge = smooth(0.74, 0.82, v + u * u * 0.10);
                        let pink = vec3(0.76, 0.43, 0.37) * (0.96 + 0.08 * noise(vec3(u * 9.0, 0.0, 0.0), 91));
                        let n = pink.lerp(vec3(0.80, 0.58, 0.52), moon * 0.45).lerp(vec3(0.82, 0.74, 0.66), edge * 0.85);
                        c = c.lerp(n, nail);
                        rough = rough + (0.30 - rough) * nail;
                        height = height * (1.0 - nail) + noise(vec3(u * 14.0, v * 0.6, 0.0), 92) * 0.000_010 * nail;
                    }
                }
            }
        }
        // powder under the brows
        for (e, s) in [(m.eyes[0], 1.0f32), (m.eyes[1], -1.0)] {
            let r = m.eye_radius;
            let x = (p.x - e.x) * s / r;
            if p.z > e.z - 0.01 && x > -1.0 && x < 1.6 {
                let t = (x + 0.80) / 2.18;
                let line = 1.20 + 0.62 * t.clamp(0.0, 1.0) - 0.46 * t.clamp(0.0, 1.0).powi(3);
                let half = 0.15 * (1.0 - smooth(0.45, 1.0, t) * 0.75);
                let w = (1.0 - smooth(half * 0.4, half * 1.4, ((p.y - e.y) / r - line).abs())) * smooth(0.06, 0.48, t) * (1.0 - smooth(0.92, 1.03, t));
                c = c.lerp(look.hair, w * 0.36 * look.brows);
            }
        }
        // the scalp shows dark between the hairs, fading out at the hairline
        if let Some(k) = &look.crown {
            let up = k.above(p) + (noise(mm * 0.9, 61) - 0.5) * 0.006;
            if p.y > m.chin.y - 0.03 {
                // (but in the parting it's skin)
                let q = p - k.middle;
                let line = k.part * (1.0 - 0.6 * smooth(0.05, -0.09, q.z));
                let part = smooth(0.0014, 0.0002, (q.x - line + (noise(mm * 0.12, 63) - 0.5) * 0.0014).abs()) * smooth(-0.075, -0.045, q.z) * smooth(0.0, 0.05, q.y);
                c = c.lerp(look.hair * 0.6, smooth(-0.002, 0.014, up) * 0.92 * (1.0 - 0.45 * part));
            }
        }
        // lips: a drawn outline, with a cupid's bow, on the face as it was before it was reshaped
        let l = {
            let d = q0 - before.mouth;
            let t = (d.x.abs() / 0.0246).min(1.0);
            let y = d.y - LIP_SEAM;
            let soft = 0.001_1 + (noise(mm * 1.3, 51) - 0.5) * 0.000_6;
            let e = if y > 0.0 { 0.0112 * lip_edge(t, true) - y } else { 0.0108 * lip_edge(t, false) + y };
            let front = smooth(-0.035, -0.025, d.z);
            if t < 1.0 { smooth(-soft * 0.4, soft, e) * front } else { 0.0 }
        };
        // the shade in the corners of the mouth, where the lips run out
        {
            let d = q0 - before.mouth;
            let x = d.x.abs();
            let w = smooth(0.0170, 0.0235, x) * smooth(0.0275, 0.0232, x) * smooth(-0.05, -0.035, d.z);
            let w = w * (0.75 * (-((d.y - LIP_SEAM) / 0.0011).powi(2)).exp() + 0.12 * (-((d.y - LIP_SEAM) / 0.0042).powi(2)).exp());
            c = c.lerp(c * vec3(0.30, 0.13, 0.11), w);
            rough += (0.85 - rough) * w;
        }
        if l > 0.0 {
            let seam = 1.0 - smooth(0.0, 0.002_6, (q0.y - before.mouth.y - LIP_SEAM).abs());
            let inner = look.lips * (0.86 + 0.22 * clouds(mm / 2.0, 53));
            // fuller colour inside, thinning toward the edge as real lips do
            c = c.lerp(inner * (1.0 - 0.38 * seam), l * (0.52 + 0.24 * l));
            rough = rough + (0.42 - rough) * l;
            // fine upright creases
            let crease = noise(vec3(mm.x * 1.9 + (noise(mm * 0.5, 55) - 0.5) * 2.0, mm.y * 0.28, 0.0), 57);
            height = height * (1.0 - l) - l * (1.0 - smooth(0.25, 0.6, crease)) * 0.000_085;
        }
        (c, height, rough.clamp(0.2, 0.9), open * (1.0 - l), grain.clamp(0.0, 1.0) * (1.0 - l))
    };
    std::thread::scope(|s| {
        for (k, part) in px.chunks_mut(per * n).enumerate() {
            let (faces, shade) = (&faces, &shade);
            s.spawn(move || {
                let (y0, y1) = (k * per, k * per + part.len() / n);
                // (past the right edge, the seam at the back: painted at both ends)
                let past = |t: &[Vec2; 3]| t[0].x.max(t[1].x).max(t[2].x) > 1.0;
                let twice = faces.iter().map(|(f, t)| (f, *t)).chain(faces.iter().filter(|(_, t)| past(t)).map(|(f, t)| (f, t.map(|t| t - Vec2::X))));
                for (f, t) in twice {
                    let q = t.map(|t| t * n as f32);
                    let lo = q[0].min(q[1]).min(q[2]) - 1.0;
                    let hi = q[0].max(q[1]).max(q[2]) + 1.0;
                    if hi.y < y0 as f32 || lo.y > y1 as f32 {
                        continue;
                    }
                    let area = (q[1] - q[0]).perp_dot(q[2] - q[0]);
                    if area.abs() < 1e-9 {
                        continue;
                    }
                    let p = f.map(|i| body.points[i as usize]);
                    // metres a texel is across and down
                    let (du, dv) = (q[1] - q[0], q[2] - q[0]);
                    let (e1, e2) = (p[1] - p[0], p[2] - p[0]);
                    let pu = (e1 * dv.y - e2 * du.y) / area;
                    let pv = (e2 * du.x - e1 * dv.x) / area;
                    let size = vec2(pu.length(), pv.length());
                    let slack = 1.2 / area.abs().sqrt().max(1.0);
                    for y in (lo.y.max(y0 as f32) as usize)..=(hi.y as usize).min(y1 - 1) {
                        for x in (lo.x.max(0.0) as usize)..=(hi.x as usize).min(n - 1) {
                            let c = vec2(x as f32 + 0.5, y as f32 + 0.5);
                            let (a, b, d) = ((q[1] - c).perp_dot(q[2] - c) / area, (q[2] - c).perp_dot(q[0] - c) / area, (q[0] - c).perp_dot(q[1] - c) / area);
                            let inside = a >= 0.0 && b >= 0.0 && d >= 0.0;
                            let near = a >= -slack && b >= -slack && d >= -slack;
                            let e = &mut part[(y - y0) * n + x];
                            let at = p[0] * a + p[1] * b + p[2] * d;
                            let out = vec2(at.x, at.z - eye_mid.z + 0.075).length();
                            if !((inside && (!e.set || out > e.out)) || (near && !e.set)) {
                                continue;
                            }
                            let q0 = rest[f[0] as usize] * a + rest[f[1] as usize] * b + rest[f[2] as usize] * d;
                            let (mut color, height, mut rough, open, mut grain) = shade(at, q0);
                            if let (Some(x), Some(y), Some(z)) = (air.get(f[0] as usize), air.get(f[1] as usize), air.get(f[2] as usize)) {
                                // folds and hollows: darker, and redder, since what light gets in has been through skin
                                let o = smooth(0.12, 0.86, x * a + y * b + z * d);
                                color *= vec3(0.05 + 0.95 * o.powf(0.62), 0.02 + 0.98 * o, 0.018 + 0.982 * o.powf(1.08));
                                rough += (0.92 - rough) * (1.0 - o);
                                grain *= o;
                            }
                            *e = Texel { color, height, rough, open, grain, size, set: inside, out };
                        }
                    }
                }
            });
        }
    });
    // what's painted spreads over the gaps next to it (nothing pale creeps in at an edge)
    let mut edge: Vec<usize> = (0..n * n).filter(|&i| !px[i].set).collect();
    for _ in 0..n / 90 {
        let new: Vec<(usize, usize)> = edge
            .iter()
            .filter_map(|&i| {
                let (x, y) = (i % n, i / n);
                [(x > 0, i.wrapping_sub(1)), (x + 1 < n, i + 1), (y > 0, i.wrapping_sub(n)), (y + 1 < n, i + n)].into_iter().find(|(ok, j)| *ok && px[*j].set).map(|(_, j)| (i, j))
            })
            .collect();
        for (i, j) in &new {
            px[*i] = Texel { set: true, ..px[*j] };
        }
        edge.retain(|&i| !px[i].set);
    }
    let (mut color, mut normal, mut orm) = (vec![255u8; n * n * 4], vec![255u8; n * n * 4], vec![255u8; n * n * 4]);
    let srgb = |x: f32| (if x <= 0.003_130_8 { x * 12.92 } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 } * 255.0 + 0.5) as u8;
    for y in 0..n {
        for x in 0..n {
            let i = y * n + x;
            let t = &px[i];
            let at = |x: usize, y: usize| { let q = &px[y.min(n - 1) * n + x.min(n - 1)]; if q.set { q.height } else { t.height } };
            let dx = (at(x + 1, y) - at(x.saturating_sub(1), y)) / (2.0 * t.size.x.max(1e-7));
            let dy = (at(x, y + 1) - at(x, y.saturating_sub(1))) / (2.0 * t.size.y.max(1e-7));
            let nn = vec3(-dx, dy, 1.0).normalize();
            for k in 0..3 {
                color[i * 4 + k] = srgb(t.color.to_array()[k].clamp(0.0, 1.0));
                normal[i * 4 + k] = ((nn.to_array()[k] * 0.5 + 0.5) * 255.0 + 0.5) as u8;
            }
            orm[i * 4] = (t.open * 255.0) as u8;
            orm[i * 4 + 1] = (t.rough * 255.0) as u8;
            orm[i * 4 + 2] = (t.grain * 255.0) as u8;
        }
    }
    // (as an area, on average)
    let (mut real, mut flat) = (0.0f32, 1e-9f32);
    for (f, t) in &faces {
        let p = f.map(|i| body.points[i as usize]);
        real += (p[1] - p[0]).cross(p[2] - p[0]).length();
        flat += (t[1] - t[0]).perp_dot(t[2] - t[0]).abs();
    }
    Skin { n, color, normal, orm, cover: (real / flat).sqrt() }
}

/// The skin's pictures on the graphics card and the material that uses them.
pub fn skin_material(r: &mut Renderer, s: &Skin) -> Result<Material, String> {
    let n = s.n as u32;
    Ok(Material {
        color: [1.0; 4],
        roughness: 1.0,
        texture: Some(r.add_texture(&s.color, n, n)?),
        normal_map: Some(r.add_data_texture(&s.normal, n, n, DataKind::Normal)?),
        metal_rough_map: Some(r.add_data_texture(&s.orm, n, n, DataKind::Linear)?),
        kind: MaterialKind::Skin,
        scatter: [1.0, 0.24, 0.12],
        clear_coat: 0.35,
        through: 0.8,
        // (how much skin the picture covers: the engine draws the finest grain itself, at any closeness)
        height_scale: s.cover,
        normal_strength: std::env::var("BUMP").ok().and_then(|x| x.parse().ok()).unwrap_or(0.55),
        ..Material::default()
    })
}

/// The lash lines (each eye's upper lid edge, inner corner to outer), and the lower ones: read from the base mesh's
/// lash strips. Returns [left upper, right upper], [left lower, right lower].
pub fn lid_lines(h: &Human, m: &Marks) -> [[Vec<Vec3>; 2]; 2] {
    let line = |group: &str, e: Vec3| -> Vec<Vec3> {
        let g = h.group(group);
        // the strip's root: its points nearest the eyeball, one for each small step across
        let pts: Vec<Vec3> = h.faces.iter().filter(|f| f.0 == g).flat_map(|f| f.1).map(|v| h.points[v as usize]).collect();
        let (lo, hi) = pts.iter().fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p.x), a.1.max(p.x)));
        let steps = 11;
        let mut out: Vec<Vec3> = Vec::new();
        for k in 0..steps {
            let x = lo + (hi - lo) * (0.02 + 0.93 * k as f32 / (steps - 1) as f32);
            let w = (hi - lo) / steps as f32 * 0.75;
            if let Some(p) = pts.iter().filter(|p| (p.x - x).abs() < w).min_by(|a, b| a.distance(e).total_cmp(&b.distance(e))) {
                if out.last().is_none_or(|q: &Vec3| q.distance(*p) > 1e-5) {
                    out.push(*p);
                }
            }
        }
        if e.x < 0.0 {
            out.reverse();
        }
        // smoothed, and cut into even steps
        for _ in 0..3 {
            let old = out.clone();
            for i in 1..out.len().saturating_sub(1) {
                out[i] = (old[i - 1] + old[i] * 2.0 + old[i + 1]) * 0.25;
            }
        }
        (0..=40).map(|i| crate::strands::along(&out, i as f32 / 40.0)).collect()
    };
    [
        [line("helper-l-eyelashes-2", m.eyes[0]), line("helper-r-eyelashes-2", m.eyes[1])],
        [line("helper-l-eyelashes-1", m.eyes[0]), line("helper-r-eyelashes-1", m.eyes[1])],
    ]
}

/// Lashes along the lids: long and curled above, short below.
pub fn lashes(lines: &[[Vec<Vec3>; 2]; 2], m: &Marks, seed: u32) -> MeshData {
    let mut out = MeshData::default();
    let mut d = Dice(seed);
    for (row, eyes) in lines.iter().enumerate() {
        for (k, l) in eyes.iter().enumerate() {
            let e = m.eyes[k];
            let s = if k == 0 { 1.0 } else { -1.0 };
            let count = if row == 0 { 250 } else { 90 };
            // they grow in little bunches whose tips lean together, each bunch its own length
            let bunches: Vec<(f32, f32, f32)> = { let n = if row == 0 { 30 } else { 18 }; (0..n).map(|i| (((i as f32 + 0.5 + 0.38 * d.both()) / n as f32).clamp(0.0, 1.0), 0.74 + 0.40 * d.roll(), d.bell() * if row == 0 { 0.26 } else { 0.35 })).collect() };
            for i in 0..count {
                let t = (i as f32 + d.roll()) / count as f32 * if row == 0 { 0.965 } else { 0.93 } + if row == 0 { 0.01 } else { 0.04 };
                let up = if row == 0 { 1.0 } else { -1.0 };
                // the curve of a lash grown at `t`: out from the lid, then sweeping up and away to the side
                let lash = |t: f32, much: f32, turn: f32| -> (Vec3, Vec3, Vec<Vec3>) {
                    let root = crate::strands::along(l, t);
                    let from = (root - e).normalize_or(Vec3::Z);
                    let root = root + if row == 0 { from * 0.001_2 + vec3(0.0, -0.000_5, 0.001_0) } else { from * 0.001_3 + vec3(0.0, -0.000_9, 0.000_5) };
                    let long = much * if row == 0 { 0.0038 + 0.0040 * smooth(0.05, 0.88, t) - 0.0026 * smooth(0.86, 1.0, t) } else { 0.0021 + 0.0016 * t - 0.0010 * smooth(0.86, 1.0, t) };
                    let fan = (t - 0.30) * 1.7 + turn;
                    let dir = if row == 0 { (from * 0.8 + vec3(s * fan, -0.45, 1.0)).normalize() } else { (from * 0.6 + vec3(s * fan * 0.9, -0.75, 0.55)).normalize() };
                    let pts = (0..=8)
                        .map(|j| {
                            let q = j as f32 / 8.0;
                            root + dir * long * q * (1.0 - 0.18 * q) + vec3(0.0, up * q * q * if row == 0 { 0.78 } else { -0.12 }, -0.10 * q * q) * long
                        })
                        .collect();
                    (root, from, pts)
                };
                let b = bunches.iter().min_by(|a, b| (a.0 - t).abs().total_cmp(&(b.0 - t).abs())).unwrap();
                let alone = d.roll() > 0.72;
                let (_, from, own) = lash(t, (0.55 + 0.45 * d.roll()) * b.1, d.bell() * 0.22);
                let (_, _, lead) = lash(b.0, b.1, b.2);
                let pull = if alone { 0.15 } else { 0.45 + 0.3 * d.roll() };
                let pts: Vec<Vec3> = own.iter().zip(&lead).enumerate().map(|(j, (o, w))| { let q = j as f32 / 8.0; o.lerp(*w + (*o - own[0]) * 0.0, pull * q * q * (3.0 - 2.0 * q) * 0.9) }).collect();
                if row == 0 && i == 0 {
                    // the dark line the lashes grow from, thicker toward the outer corner and drawn out past it
                    let last = crate::strands::along(l, 1.0);
                    let run = (last - crate::strands::along(l, 0.9)).normalize_or(Vec3::X * s);
                    let line: Vec<Vec3> = (0..=30)
                        .map(|j| {
                            let q = j as f32 / 30.0;
                            let p = if q <= 1.0 { crate::strands::along(l, q) } else { last + (run * 0.6 + vec3(s * 0.4, 0.75, -0.15)) * (q - 1.0) * 0.011 };
                            p + (p - e).normalize_or(Vec3::Z) * 0.001_1 + vec3(0.0, 0.000_05, 0.000_6)
                        })
                        .collect();
                    strand(&mut out, &line, |t| (0.000_85 + 0.000_45 * smooth(0.10, 0.65, t)) * (1.0 - smooth(0.80, 1.0, t)), |p| (p - e).normalize_or(Vec3::Z), 0.5, 0.0, None);
                }
                strand(&mut out, &pts, |t| if row == 0 { 0.000_25 } else { 0.000_14 } * (1.0 - t * 0.86), |_| vec3(from.x, 0.35 * up, 0.8).normalize(), d.roll(), 0.0, None);
            }
        }
    }
    out
}

/// The soft wet flesh in the inner corner of each eye, spanned between the lids where they meet, and the shade the upper
/// lid throws on the ball below it (its picture coordinates: along the lid, and down).
pub fn eye_corners(lines: &[[Vec<Vec3>; 2]; 2], m: &Marks) -> (MeshData, MeshData) {
    let (mut flesh, mut shade) = (MeshData::default(), MeshData::default());
    let r = m.eye_radius;
    for k in 0..2 {
        let (up, low, e) = (&lines[0][k], &lines[1][k], m.eyes[k]);
        let on = |p: Vec3, off: f32| e + (p - e).normalize_or(Vec3::Z) * (p.distance(e).min(r * 1.35) + off);
        let grid = |m: &mut MeshData, w: usize, h: usize, at: &dyn Fn(f32, f32) -> Vec3| {
            let base = m.vertices.len() as u32;
            let p: Vec<Vec3> = (0..=h).flat_map(|j| (0..=w).map(move |i| (i, j))).map(|(i, j)| at(i as f32 / w as f32, j as f32 / h as f32)).collect();
            let get = |i: usize, j: usize| p[j.min(h) * (w + 1) + i.min(w)];
            for j in 0..=h {
                for i in 0..=w {
                    let (a, b) = (get(i + 1, j) - get(i.saturating_sub(1), j), get(i, j + 1) - get(i, j.saturating_sub(1)));
                    let c = get(i, j);
                    let mut n = a.cross(b).normalize_or(Vec3::Z);
                    if n.dot(c - e) < 0.0 {
                        n = -n;
                    }
                    m.vertices.push(Vertex { pos: c.into(), normal: n.into(), uv: [i as f32 / w as f32, j as f32 / h as f32] });
                }
            }
            for j in 0..h as u32 {
                for i in 0..w as u32 {
                    let a = base + j * (w as u32 + 1) + i;
                    let (b, c, d) = (a + 1, a + w as u32 + 1, a + w as u32 + 2);
                    let tri = |m: &mut MeshData, a: u32, b: u32, c: u32| {
                        let [x, y, z] = [a, b, c].map(|q| Vec3::from(m.vertices[q as usize].pos));
                        let ahead = (y - x).cross(z - x).dot(x - e) > 0.0;
                        m.indices.extend(if ahead { [a, b, c] } else { [a, c, b] });
                    };
                    tri(m, a, b, c);
                    tri(m, b, d, c);
                }
            }
        };
        let along = crate::strands::along;
        // a little hill that sinks into the white at its rounded end
        grid(&mut flesh, 14, 12, &|u, v| {
            // (the lids meet a little further in than the lashes start)
            let mid = (up[0] + low[0]) * 0.5;
            let inner = mid + (mid - (along(up, 0.10) + along(low, 0.10)) * 0.5).normalize_or(Vec3::X) * 0.002_4;
            let wide = (1.0 - u.powi(2)).max(0.0).sqrt() * 1.04;
            let v = 0.5 + (v - 0.5) * wide;
            let p = inner.lerp(along(low, 0.060).lerp(along(up, 0.050), v), u.powf(0.85));
            let ball = r * 1.012;
            let q = e + (p - e).normalize_or(Vec3::Z) * ball.max(p.distance(e).min(ball + 0.0016 * (1.0 - u)));
            q + (q - e).normalize_or(Vec3::Z) * (0.000_55 * (1.0 - (2.0 * v - 1.0).powi(2)).max(0.0) * (1.0 - u) - 0.000_22)
        });
        grid(&mut shade, 40, 8, &|u, v| {
            let p = along(up, 0.02 + 0.96 * u) + Vec3::Y * 0.0008;
            let p = p.lerp(along(low, 0.02 + 0.96 * u), v * 0.62);
            on(e + (p - e).normalize_or(Vec3::Z) * r * 1.0, r * 0.095)
        });
    }
    (flesh, shade)
}

/// Brows: hairs lying along a gentle arch, feathered at both ends, on the skin.
pub fn brows(skin: &Near, m: &Marks, seed: u32) -> MeshData {
    let mut out = MeshData::default();
    let mut d = Dice(seed);
    for (k, e) in m.eyes.iter().enumerate() {
        let s = if k == 0 { 1.0 } else { -1.0 };
        let r = m.eye_radius;
        // the arch in front of the face, inner end to tail
        let line = [vec3(-s * r * 0.80, r * 1.20, 0.0), vec3(-s * r * 0.25, r * 1.36, 0.0), vec3(s * r * 0.40, r * 1.50, 0.0), vec3(s * r * 0.95, r * 1.50, 0.0), vec3(s * r * 1.38, r * 1.34, 0.0)].map(|q| q + *e);
        for _ in 0..1250 {
            let t = d.roll().powf(0.80);
            let half = 0.0025 * (1.0 - smooth(0.45, 1.0, t) * 0.78) * (0.50 + 0.50 * smooth(0.0, 0.24, t));
            let a = crate::strands::along(&line, t);
            let b = crate::strands::along(&line, (t + 0.03).min(1.0));
            let run = (b - a).normalize_or(Vec3::X * s);
            let v = d.both();
            let start = a + Vec3::Y * v * half;
            // the lower hairs sweep up, the upper ones down, all toward the tail; the first few nearly upright
            let sweep = -v * 0.42 + 0.95 * (1.0 - smooth(0.0, 0.22, t));
            let dir = (run + Vec3::Y * sweep + Vec3::X * d.bell() * 0.08).normalize();
            let long = 0.0062 * (0.65 + 0.5 * d.roll()) * (1.0 - 0.35 * t);
            let mut pts = Vec::new();
            for j in 0..=6 {
                let q = j as f32 / 6.0;
                let mut p = start + dir * long * q;
                // straight back onto the skin from the front
                let mut hit = None;
                p.z = e.z + r * 1.3;
                for _ in 0..8 {
                    if let Some(h) = skin.find(p, 0.04) {
                        p.z = h.2.z + (p.truncate().distance(h.2.truncate())) * 0.5;
                        hit = Some(h);
                    }
                }
                if let Some((tri, _, at, _)) = hit {
                    let [x, y, z] = skin.tris[tri].map(|i| skin.points[i as usize]);
                    let n = (y - x).cross(z - x).normalize_or(Vec3::Z);
                    // straight behind the hair, on this triangle's plane
                    let d = p.truncate() - at.truncate();
                    let at = vec3(p.x, p.y, at.z - (n.x * d.x + n.y * d.y) / n.z.max(0.25));
                    pts.push(at + n * (0.000_12 + 0.000_55 * (q * std::f32::consts::PI).sin()));
                }
            }
            let fine = 0.62 + 0.38 * smooth(0.0, 0.30, t);
            strand(&mut out, &pts, |t| 0.000_19 * fine * (1.0 - t * 0.85), |p| (p - *e).normalize_or(Vec3::Z), d.roll(), 0.0, None);
        }
    }
    out
}

/// An eye: the ball with its iris painted, and the clear wet dome over it. The ball's picture coordinates run out
/// from its middle (the iris), as the engine's eye material expects.
pub struct Eye {
    pub ball: MeshData,
    /// The bulging clear window over the iris.
    pub dome: MeshData,
    /// The wet film over the white.
    pub film: MeshData,
}

/// `gaze` is the way it looks. Shaped by `sculpt` like the lids round it.
pub fn eye(at: Vec3, radius: f32, gaze: Vec3, sculpt: &Sculpt) -> Eye {
    let f = gaze.normalize();
    let side = Vec3::Y.cross(f).normalize_or(Vec3::X);
    let up = f.cross(side);
    let (rings, spokes) = (44usize, 72usize);
    // the iris reaches this far round the ball (radians)
    let iris = 0.485f32;
    let build = |dome: bool, from: usize, to: usize| {
        let mut m = MeshData::default();
        let mut pos: Vec<Vec3> = Vec::new();
        for i in 0..=rings {
            let a = (i as f32 / rings as f32).powf(1.25) * 1.75;
            for j in 0..spokes {
                let b = j as f32 / spokes as f32 * std::f32::consts::TAU;
                let dir = f * a.cos() + (side * b.cos() + up * b.sin()) * a.sin();
                let r = if dome {
                    // the cornea bulges over the iris
                    radius * (1.004 + 0.085 * (1.0 - smooth(0.0, iris * 1.18, a)).powf(0.8))
                } else {
                    // the iris is a shallow dish set back behind it
                    radius * (0.985 - 0.050 * (1.0 - smooth(iris * 0.78, iris * 1.04, a)) + 0.020 * (1.0 - smooth(0.0, iris * 0.8, a)))
                };
                pos.push(sculpt.on(at + dir * r));
                let uv = vec2(0.5 + b.cos() * a / iris * 0.2, 0.5 - b.sin() * a / iris * 0.2);
                m.vertices.push(Vertex { pos: pos[pos.len() - 1].into(), normal: [0.0; 3], uv: uv.into() });
            }
        }
        for i in from..to {
            for j in 0..spokes {
                let n = (j + 1) % spokes;
                let [a, b, c, d] = [i * spokes + j, i * spokes + n, (i + 1) * spokes + n, (i + 1) * spokes + j].map(|x| x as u32);
                m.indices.extend([a, d, c, a, c, b]);
            }
        }
        let mut n = vec![Vec3::ZERO; pos.len()];
        for t in m.indices.chunks(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| pos[i as usize]);
            let k = (b - a).cross(c - a);
            for &i in t {
                n[i as usize] += k;
            }
        }
        // the middle point is written once a spoke: one facing for all of them
        let first: Vec3 = n[..spokes].iter().sum();
        n[..spokes].fill(first);
        for (v, n) in m.vertices.iter_mut().zip(n) {
            v.normal = n.normalize_or(f).into();
        }
        m
    };
    let split = (rings as f32 * (iris * 1.22 / 1.75).powf(0.8)) as usize;
    Eye { ball: build(false, 0, rings), dome: build(true, 0, split), film: build(true, split, rings) }
}

/// The eye's picture: a fibrous iris in two colours with a dark ring, the pupil, the white with faint veins.
pub fn iris_picture(n: usize, outer: Vec3, inner: Vec3) -> Vec<u8> {
    let mut px = vec![255u8; n * n * 4];
    let srgb = |x: f32| (if x <= 0.003_130_8 { x * 12.92 } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 } * 255.0 + 0.5) as u8;
    for y in 0..n {
        for x in 0..n {
            let p = vec2((x as f32 + 0.5) / n as f32 - 0.5, (y as f32 + 0.5) / n as f32 - 0.5);
            let r = p.length() / 0.2;
            let a = p.y.atan2(p.x);
            // fibres run out from the pupil, forking and wavering
            let round = |k: f32, q: f32, id: u32| noise(vec3(a.cos() * k + 61.3, a.sin() * k + 61.7, r * q), id);
            let fibre = round(26.0, 2.2, 1) * 0.55 + round(60.0, 3.5, 2) * 0.45;
            let gaps = smooth(0.55, 0.78, round(9.0, 4.0, 3));
            let collar = 0.52 + 0.05 * (round(11.0, 0.5, 4) - 0.5);
            let mut c = inner.lerp(outer, smooth(collar - 0.12, collar + 0.25, r));
            c *= 0.45 + 1.15 * fibre;
            c *= 1.0 - 0.45 * gaps * smooth(0.4, 0.6, r);
            c += inner * 0.35 * (1.0 - smooth(0.0, 0.07, (r - collar).abs()));
            // lighter low down, where light gathers after the cornea; dark under the upper lid
            c *= 0.62 + 0.75 * smooth(-0.9, 0.9, p.y / 0.2);
            // the dark ring at the edge, and the pupil
            c *= 1.0 - 0.80 * smooth(0.68, 1.0, r);
            let pupil = 0.36 + 0.012 * (round(14.0, 0.0, 5) - 0.5);
            c *= smooth(pupil - 0.03, pupil + 0.05, r);
            let veins = smooth(0.62, 0.80, noise(vec3(a.cos() * 7.0 + 31.3, a.sin() * 7.0 + 31.7, r * 1.4), 6)) * smooth(1.5, 3.0, r) * noise(vec3(p.x * 160.0 + 200.3, p.y * 160.0 + 200.7, 0.5), 7);
            let white = vec3(0.60, 0.555, 0.525).lerp(vec3(0.60, 0.17, 0.13), veins * 0.75 + smooth(1.7, 3.0, r) * 0.30);
            c = c.lerp(white, smooth(0.93, 1.09, r));
            // the upper lid's shadow, and the ball turning away at its sides
            let q = p / 0.2;
            c *= 1.0 - 0.74 * (1.0 - smooth(-1.10, -0.15, q.y));
            c *= 1.0 - 0.45 * smooth(1.2, 2.3, q.x.abs());
            let i = (y * n + x) * 4;
            for k in 0..3 {
                px[i + k] = srgb(c.to_array()[k].clamp(0.0, 1.0));
            }
        }
    }
    px
}
