//! Finer anime bodies: a VRoid-style base is about ten thousand triangles with flat, plain skin. This rounds every
//! limb, face and garment (each edge bulges the way its ends' facings say, so seams never open and clothes stay over
//! the skin), and paints the body's anatomy into its skin picture as a cel artist does: collarbones, the cords of the neck,
//! the spine and shoulder blades, kneecaps, elbows, ankles, and a warm flush where joints are.

use std::collections::HashMap;

use glam::{Vec2, Vec3};
use hearth_assets::{Image, ModelFile, MorphTarget};
use hearth_render::{MeshData, Vertex};

use crate::strands::smooth;

/// Rounds out every skinned part but the hair (already fine), `levels` times: each level is four times the triangles.
pub fn round_out(file: &mut ModelFile, levels: u32) {
    let names: Vec<String> = file.materials.iter().map(|m| m.name.to_ascii_lowercase()).collect();
    for mesh in &mut file.meshes {
        // points at one place with nearly one facing get exactly one, across all the mesh's parts: no edge can open
        let key = |p: [f32; 3]| p.map(|x| (x * 50_000.0).round() as i32);
        let mut at: HashMap<[i32; 3], Vec<Vec3>> = HashMap::new();
        for (d, _) in &mesh.parts {
            for v in &d.vertices {
                let n = Vec3::from(v.normal);
                let l = at.entry(key(v.pos)).or_default();
                if !l.iter().any(|m| m.distance(n) < 1e-4) {
                    l.push(n);
                }
            }
        }
        for (d, _) in &mut mesh.parts {
            for v in &mut d.vertices {
                let n = Vec3::from(v.normal);
                let near: Vec3 = at[&key(v.pos)].iter().filter(|m| m.dot(n) > 0.6).sum();
                v.normal = near.normalize_or(n).into();
            }
        }
        for (pi, (d, mat)) in mesh.parts.iter_mut().enumerate() {
            if d.joints.is_empty() || mat.and_then(|m| names.get(m)).is_some_and(|n| n.contains("hair")) {
                continue;
            }
            let mut none = Vec::new();
            let shapes = mesh.morphs.get_mut(pi).unwrap_or(&mut none);
            only_used(d, shapes);
            for _ in 0..levels {
                split(d, shapes);
            }
        }
    }
}

/// Drops the points no triangle uses (parts of one mesh each carry them all).
fn only_used(d: &mut MeshData, shapes: &mut [MorphTarget]) {
    let mut new = vec![u32::MAX; d.vertices.len()];
    let mut keep = Vec::new();
    for i in &mut d.indices {
        let k = *i as usize;
        if new[k] == u32::MAX {
            new[k] = keep.len() as u32;
            keep.push(k);
        }
        *i = new[k];
    }
    fn pick<T: Copy>(v: &mut Vec<T>, keep: &[usize]) {
        if !v.is_empty() {
            *v = keep.iter().map(|k| v[*k]).collect();
        }
    }
    pick(&mut d.vertices, &keep);
    pick(&mut d.joints, &keep);
    pick(&mut d.weights, &keep);
    for s in shapes {
        pick(&mut s.positions, &keep);
        pick(&mut s.normals, &keep);
    }
}

/// Each triangle into four, the new points lifted onto the curve their edge's two facings describe.
fn split(d: &mut MeshData, shapes: &mut [MorphTarget]) {
    let mut mid: HashMap<(u32, u32), u32> = HashMap::new();
    let mut out = Vec::with_capacity(d.indices.len() * 4);
    for t in std::mem::take(&mut d.indices).chunks_exact(3) {
        let m = [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])].map(|(a, b)| {
            *mid.entry((a.min(b), a.max(b))).or_insert_with(|| {
                let (i, j) = (a.min(b) as usize, a.max(b) as usize);
                let (u, w) = (d.vertices[i], d.vertices[j]);
                d.vertices.push(between(&u, &w));
                let (bones, weights) = blend(d.joints[i], d.weights[i], d.joints[j], d.weights[j]);
                d.joints.push(bones);
                d.weights.push(weights);
                for s in shapes.iter_mut() {
                    for list in [&mut s.positions, &mut s.normals] {
                        if !list.is_empty() {
                            let m = (Vec3::from(list[i]) + Vec3::from(list[j])) * 0.5;
                            list.push(m.into());
                        }
                    }
                }
                d.vertices.len() as u32 - 1
            })
        });
        out.extend([t[0], m[0], m[2], m[0], t[1], m[1], m[2], m[1], t[2], m[0], m[1], m[2]]);
    }
    d.indices = out;
}

fn between(a: &Vertex, b: &Vertex) -> Vertex {
    let (p, q, n, m) = (Vec3::from(a.pos), Vec3::from(b.pos), Vec3::from(a.normal), Vec3::from(b.normal));
    let c = (p + q) * 0.5;
    // (Phong tessellation: onto each end's own flat plane, then between them; the sum in one fixed order, so the same
    // edge met from its other side gives the same point to the last bit)
    let lift = (n * (c - p).dot(n) + m * (c - q).dot(m)) * -0.5;
    // (a fold's two sides face apart: nothing to round there)
    let lift = lift * smooth(-0.2, 0.4, n.dot(m)) * 0.8;
    Vertex { pos: (c + lift).to_array(), normal: (n + m).normalize_or(n).to_array(), uv: ((Vec2::from(a.uv) + Vec2::from(b.uv)) * 0.5).to_array() }
}

fn blend(ja: [u8; 4], wa: [f32; 4], jb: [u8; 4], wb: [f32; 4]) -> ([u8; 4], [f32; 4]) {
    let mut all: Vec<(u8, f32)> = Vec::with_capacity(8);
    for (j, w) in ja.into_iter().zip(wa).chain(jb.into_iter().zip(wb)) {
        if w > 0.0 {
            match all.iter_mut().find(|x| x.0 == j) {
                Some(x) => x.1 += w,
                None => all.push((j, w)),
            }
        }
    }
    all.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    all.truncate(4);
    let sum: f32 = all.iter().map(|x| x.1).sum::<f32>().max(1e-9);
    let (mut j, mut w) = ([0; 4], [0.0; 4]);
    for (k, x) in all.into_iter().enumerate() {
        (j[k], w[k]) = (x.0, x.1 / sum);
    }
    (j, w)
}

/// Where the body's landmarks are at rest (its own space, Y up).
struct Marks {
    hips: Vec3,
    neck: Vec3,
    chest: Vec3,
    head: Vec3,
    sides: [Side; 2],
    /// Which way it faces along Z.
    front: f32,
}

struct Side {
    arm: Vec3,
    elbow: Vec3,
    hand: Vec3,
    hip: Vec3,
    knee: Vec3,
    foot: Vec3,
    /// Each finger's three joints.
    fingers: [[Vec3; 3]; 4],
}

impl Marks {
    fn of(file: &ModelFile) -> Option<Marks> {
        let rest: Vec<_> = file.nodes.iter().map(|n| n.rotation).collect();
        let world = crate::shape::world_of(file, &rest);
        let at: HashMap<String, Vec3> = file.humanoid.iter().map(|(b, k)| (b.to_ascii_lowercase(), world[*k].w_axis.truncate())).collect();
        let (foot, toes) = (at.get("leftfoot")?, at.get("lefttoes")?);
        let front = (toes.z - foot.z).signum();
        // (a bone it hasn't got is far away: nothing is painted for it)
        let get = |b: &str| at.get(b).copied().unwrap_or(Vec3::splat(99.0));
        let side = |s: &str| {
            let b = |k: &str| get(&format!("{s}{k}"));
            Side { arm: b("upperarm"), elbow: b("lowerarm"), hand: b("hand"), hip: b("upperleg"), knee: b("lowerleg"), foot: b("foot"), fingers: ["index", "middle", "ring", "little"].map(|f| ["proximal", "intermediate", "distal"].map(|j| b(&format!("{f}{j}")))) }
        };
        Some(Marks { hips: get("hips"), neck: get("neck"), chest: get("chest").max(get("upperchest").min(Vec3::splat(9.0))), head: get("head"), sides: [side("left"), side("right")], front })
    }
}

/// How far `p` is from the line a-b, and how far along it (0 to 1).
fn line(p: Vec3, a: Vec3, b: Vec3) -> (f32, f32) {
    let t = ((p - a).dot(b - a) / (b - a).length_squared().max(1e-9)).clamp(0.0, 1.0);
    (p.distance(a + (b - a) * t), t)
}

/// Paints the anatomy into the body's skin picture, made `size` pixels a side. `strength` 1 as drawn, 0 none.
/// False if there's no body skin to paint.
pub fn paint_anatomy(file: &mut ModelFile, size: u32, strength: f32) -> bool {
    let Some(marks) = Marks::of(file) else { return false };
    let skin = |file: &ModelFile, m: Option<usize>| m.and_then(|m| file.materials.get(m)).is_some_and(|m| { let n = m.name.to_ascii_lowercase(); n.contains("body") && n.contains("skin") });
    let Some(material) = file.meshes.iter().flat_map(|m| &m.parts).map(|p| p.1).find(|m| skin(file, *m)).flatten() else { return false };
    let Some(tex) = file.materials[material].texture else { return false };
    let mut img = bigger(&file.images[tex], size);
    let (w, h) = (img.width as usize, img.height as usize);
    let parts: Vec<&MeshData> = file.meshes.iter().flat_map(|m| &m.parts).filter(|(_, m)| *m == Some(material)).map(|p| &p.0).collect();
    // the painting depends only on the body, not its colours: kept, so changing a colour or a slider doesn't wait for it
    type Kept = (u64, std::sync::Arc<Vec<[u8; 3]>>);
    static KEPT: std::sync::Mutex<Vec<Kept>> = std::sync::Mutex::new(Vec::new());
    let mut id = (w as u64) << 32 | h as u64;
    let mut stir = |x: u32| id = (id ^ u64::from(x)).wrapping_mul(0x0100_0000_01b3).rotate_left(23);
    for d in &parts {
        d.vertices.iter().for_each(|v| v.pos.iter().chain(&v.uv).for_each(|x| stir(x.to_bits())));
        d.indices.iter().for_each(|i| stir(*i));
    }
    let found = KEPT.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|k| k.0 == id).map(|k| k.1.clone());
    let layer = found.unwrap_or_else(|| {
        let layer = std::sync::Arc::new(painting(&parts, w, h, &marks));
        let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
        kept.truncate(2);
        kept.insert(0, (id, layer.clone()));
        layer
    });
    for (px, q) in img.rgba.chunks_exact_mut(4).zip(layer.iter()).filter(|(_, q)| **q != [0; 3]) {
        let [shade, warm, light] = q.map(|x| f32::from(x) / 255.0 * strength);
        for (k, (s, r)) in [(0.93, 1.0), (0.74, 0.84), (0.72, 0.83)].into_iter().enumerate() {
            let f = (1.0 + (s - 1.0) * shade.min(1.0)) * (1.0 + (r - 1.0) * warm.min(1.0)) * (1.0 + 0.05 * light);
            px[k] = (f32::from(px[k]) * f).min(255.0) as u8;
        }
    }
    file.images.push(img);
    file.materials[material].texture = Some(file.images.len() - 1);
    true
}

/// The painting itself over a `w` by `h` picture: shade, warmth and light for each place on the body (0 to 255 each).
fn painting(parts: &[&MeshData], w: usize, h: usize, marks: &Marks) -> Vec<[u8; 3]> {
    // which place on the body each pixel shows (a hair past each edge too, so seams have no unpainted rim)
    let mut on: Vec<(u32, u32, [f32; 2])> = vec![(u32::MAX, 0, [0.0; 2]); w * h];
    let mut whole = vec![false; w * h];
    for (pi, d) in parts.iter().enumerate() {
        for (ti, t) in d.indices.chunks_exact(3).enumerate() {
            let q = [0, 1, 2].map(|k| { let uv = d.vertices[t[k] as usize].uv; Vec2::new(uv[0].rem_euclid(1.0001) * w as f32, uv[1].rem_euclid(1.0001) * h as f32) - 0.5 });
            let area = (q[1] - q[0]).perp_dot(q[2] - q[0]);
            if area.abs() < 1e-9 {
                continue;
            }
            let slack = 1.5 / area.abs().sqrt().max(1.5);
            let (lo, hi) = (q[0].min(q[1]).min(q[2]), q[0].max(q[1]).max(q[2]));
            for y in (lo.y.floor().max(0.0) as usize)..=(hi.y.ceil() as usize).min(h - 1) {
                for x in (lo.x.floor().max(0.0) as usize)..=(hi.x.ceil() as usize).min(w - 1) {
                    let e = Vec2::new(x as f32, y as f32) - q[0];
                    let (b, c) = (e.perp_dot(q[2] - q[0]) / area, (q[1] - q[0]).perp_dot(e) / area);
                    let k = y * w + x;
                    if b < -slack || c < -slack || b + c > 1.0 + slack || whole[k] {
                        continue;
                    }
                    whole[k] = b >= 0.0 && c >= 0.0 && b + c <= 1.0;
                    on[k] = (ti as u32, pi as u32, [b, c]);
                }
            }
        }
    }
    let mut out = vec![[0u8; 3]; w * h];
    let rows = h.div_ceil(std::thread::available_parallelism().map_or(2, |x| x.get()) * 4) * w;
    let jobs = std::sync::Mutex::new(out.chunks_mut(rows).zip(on.chunks(rows)));
    std::thread::scope(|go| {
        for _ in 0..std::thread::available_parallelism().map_or(2, |x| x.get()) {
            go.spawn(|| loop {
                let Some((out, on)) = jobs.lock().unwrap_or_else(|e| e.into_inner()).next() else { break };
                for (out, (t, p, [b, c])) in out.iter_mut().zip(on).filter(|(_, o)| o.0 != u32::MAX) {
                    let d = parts[*p as usize];
                    let v = [0, 1, 2].map(|k| &d.vertices[d.indices[*t as usize * 3 + k] as usize]);
                    let mix = |f: fn(&Vertex) -> [f32; 3]| Vec3::from(f(v[0])) * (1.0 - b - c) + Vec3::from(f(v[1])) * *b + Vec3::from(f(v[2])) * *c;
                    let (shade, warm, light) = anatomy(mix(|v| v.pos), mix(|v| v.normal).normalize_or(Vec3::Y), marks);
                    *out = [shade, warm, light].map(|x| (x.clamp(0.0, 1.0) * 255.0).round() as u8);
                }
            });
        }
    });
    out
}

/// How much shade, warmth and light a cel artist would put at a place on the body (each 0 to 1).
fn anatomy(p: Vec3, n: Vec3, m: &Marks) -> (f32, f32, f32) {
    let f = m.front;
    let ahead = n.z * f;
    let (neck, chest, head) = (m.neck, m.chest, m.head);
    let unit = neck.y - m.hips.y; // the trunk's length: everything is sized by it
    let (mut shade, mut warm, mut light) = (0.0f32, 0.0f32, 0.0f32);
    let blob = |c: Vec3, r: f32| (-(p.distance(c) / r).powi(2)).exp();
    // one soft-edged stroke: darkest on its line, gone within `wide`, thinning at both ends
    let stroke = |a: Vec3, b: Vec3, wide: f32| { let (d, t) = line(p, a, b); (1.0 - smooth(0.0, wide, d)) * smooth(0.0, 0.18, t) * (1.0 - smooth(0.75, 1.0, t)) };
    for side in &m.sides {
        let Side { arm, elbow, hand, hip, knee, foot, fingers } = *side;
        let out = arm.x.signum();
        // the collarbone: from the notch under the throat out and a little up to the shoulder, shade under, light on top
        let notch = Vec3::new(out * unit * 0.030, neck.y - unit * 0.035, p.z);
        let tip = Vec3::new(arm.x - out * unit * 0.03, arm.y + unit * 0.035, p.z);
        let (d, t) = line(p, notch, tip);
        let sag = notch.lerp(tip, t).y - unit * 0.012 * (t * std::f32::consts::PI).sin();
        let under = sag - p.y;
        let reach = smooth(0.0, 0.10, t) * (1.0 - smooth(0.70, 1.0, t)) * smooth(0.15, 0.5, ahead.max(n.y * 0.6));
        if d < unit * 0.12 {
            shade += 0.85 * reach * smooth(-unit * 0.004, unit * 0.003, under) * (1.0 - smooth(unit * 0.004, unit * 0.034, under));
            light += 0.9 * reach * (1.0 - smooth(0.0, unit * 0.014, (under + unit * 0.012).abs()));
        }
        // the cord of the neck, from behind the jaw to the notch
        let cord = Vec3::new(out * unit * 0.085, head.y + unit * 0.02, p.z);
        shade += 0.42 * stroke(cord, notch, unit * 0.020) * smooth(0.0, 0.4, ahead);
        // shoulder blades: an arc each side of the spine
        let blade = Vec3::new(out * unit * 0.165, chest.y + unit * 0.13, p.z);
        let r = Vec2::new((p.x - blade.x) * 1.25, p.y - blade.y).length();
        let low = smooth(0.35, -0.55, (p.y - blade.y) / (unit * 0.13)) * smooth(-1.3, -0.1, -(p.x - blade.x) * out / (unit * 0.13));
        shade += 0.40 * (1.0 - smooth(0.0, unit * 0.028, (r - unit * 0.125).abs())) * low * smooth(0.25, 0.7, -ahead);
        // the shoulder's cap, elbows, knuckles, knees, heels: warm
        warm += 0.45 * blob(arm + Vec3::new(out * unit * 0.05, unit * 0.06, 0.0), unit * 0.10);
        warm += 0.55 * blob(elbow + Vec3::new(0.0, 0.0, -f * unit * 0.07), unit * 0.075);
        shade += 0.30 * (1.0 - smooth(0.0, unit * 0.010, (p.x - elbow.x).abs())) * smooth(0.55, 0.9, ahead) * (1.0 - smooth(unit * 0.03, unit * 0.09, (p.y - elbow.y).abs()));
        warm += 0.55 * blob(hand + (hand - elbow).normalize_or(Vec3::X) * unit * 0.20, unit * 0.09);
        // each finger: warm at the knuckle and the tip, a fine line across its joints
        for [a, c, d] in fingers {
            if p.distance(c) > unit * 0.16 {
                continue;
            }
            let way = (d - c).normalize_or(Vec3::X);
            let tip = d + way * d.distance(c) * 0.95;
            warm += 0.55 * blob(a, unit * 0.020) + 0.75 * blob(tip, unit * 0.022) + 0.30 * blob(c, unit * 0.014);
            for j in [c, d] {
                let off = p - j;
                shade += 0.55 * (1.0 - smooth(0.0, unit * 0.0035, off.dot(way).abs())) * (1.0 - smooth(unit * 0.018, unit * 0.026, (off - way * off.dot(way)).length()));
            }
        }
        let cap = knee + Vec3::new(0.0, unit * 0.015, f * unit * 0.10);
        warm += 0.42 * blob(cap, unit * 0.105);
        light += 0.8 * blob(cap + Vec3::Y * unit * 0.015, unit * 0.045);
        // under the kneecap: a shallow cup, and a dimple each side of it
        let (dx, dy) = ((p.x - knee.x) / unit, (p.y - knee.y) / unit);
        let front_knee = smooth(0.15, 0.6, ahead);
        let cup = -0.052 + 1.6 * (dx * dx) / 0.05 * 0.02;
        shade += 0.42 * (1.0 - smooth(0.0, 0.020, (dy - cup).abs())) * (1.0 - smooth(0.035, 0.062, dx.abs())) * front_knee;
        shade += 0.26 * (1.0 - smooth(0.0, 0.026, (dx.abs() - 0.066).abs())) * smooth(-0.045, -0.005, dy) * (1.0 - smooth(0.035, 0.085, dy)) * front_knee;
        // behind the knee: its crease; the calf's two halves
        shade += 0.45 * (1.0 - smooth(0.0, 0.014, dy.abs())) * (1.0 - smooth(0.03, 0.085, dx.abs())) * smooth(0.3, 0.8, -ahead);
        let calf = Vec3::new(knee.x, knee.y - unit * 0.20, p.z);
        shade += 0.22 * stroke(calf, calf - Vec3::Y * unit * 0.26, unit * 0.018) * smooth(0.4, 0.9, -ahead);
        // the shin's edge catches light; the ankle bones; the heel's cord
        light += 0.5 * stroke(knee - Vec3::Y * unit * 0.10, foot + Vec3::Y * unit * 0.12, unit * 0.06) * smooth(0.5, 0.95, ahead);
        warm += 0.70 * blob(foot + Vec3::new(out * unit * 0.055, 0.0, 0.0), unit * 0.05) + 0.6 * blob(foot - Vec3::new(out * unit * 0.055, 0.0, 0.0), unit * 0.05);
        warm += 0.6 * blob(foot + Vec3::new(0.0, -unit * 0.08, -f * unit * 0.09), unit * 0.07);
        // the long muscle down the outside of the thigh
        let thigh = [hip + Vec3::new(out * unit * 0.07, -unit * 0.18, 0.0), knee + Vec3::new(out * unit * 0.035, unit * 0.14, 0.0)].map(|q| Vec3::new(q.x, q.y, p.z));
        shade += 0.20 * stroke(thigh[0], thigh[1], unit * 0.026) * smooth(0.2, 0.6, ahead);
        // the upper arm's muscle, front
        let along = (elbow - arm).normalize_or(Vec3::X);
        let q = (p - arm).dot(along) / arm.distance(elbow).max(1e-6);
        let low_side = (p - arm - along * (p - arm).dot(along)).y / unit;
        shade += 0.22 * smooth(0.28, 0.42, q) * (1.0 - smooth(0.70, 0.88, q)) * (1.0 - smooth(0.0, 0.016, (low_side + 0.012).abs())) * smooth(0.3, 0.8, ahead);
    }
    // the hollow of the throat, the line down the middle of the waist, the spine
    shade += 0.75 * blob(Vec3::new(0.0, neck.y - unit * 0.045, p.z), unit * 0.022) * smooth(0.2, 0.6, ahead);
    let mid = |y0: f32, y1: f32| smooth(y0, y0 + unit * 0.05, p.y) * (1.0 - smooth(y1 - unit * 0.05, y1, p.y));
    let hips = m.hips;
    shade += 0.24 * (1.0 - smooth(0.0, unit * 0.016, p.x.abs())) * mid(hips.y + unit * 0.24, hips.y + unit * 0.56) * smooth(0.5, 0.9, ahead);
    shade += 0.42 * (1.0 - smooth(0.0, unit * 0.022, p.x.abs())) * mid(hips.y + unit * 0.12, neck.y) * smooth(0.4, 0.9, -ahead);
    // under the jaw, the shade a head casts on its neck
    shade += 0.35 * smooth(neck.y + unit * 0.045, head.y + unit * 0.01, p.y) * (1.0 - smooth(unit * 0.12, unit * 0.16, p.x.abs())) * smooth(-0.1, 0.5, ahead);
    (shade.min(1.0), warm.min(1.0), light.min(1.0))
}

/// A picture made larger, smoothly (Catmull-Rom).
fn bigger(img: &Image, size: u32) -> Image {
    if img.width >= size {
        return img.clone();
    }
    let (w, h) = (img.width as i32, img.height as i32);
    let (nw, nh) = (size as usize, (size as u64 * h as u64 / w as u64) as usize);
    let k = w as f32 / nw as f32;
    let near = |x: usize| { let at = (x as f32 + 0.5) * k - 0.5; let i = at.floor(); let t = at - i; (i as i32, [((2.0 - t) * t - 1.0) * t * 0.5, ((3.0 * t - 5.0) * t * t + 2.0) * 0.5, ((4.0 - 3.0 * t) * t + 1.0) * t * 0.5, (t - 1.0) * t * t * 0.5]) };
    let cols: Vec<_> = (0..nw).map(near).collect();
    let mut wide = vec![0.0f32; nw * h as usize * 4];
    for y in 0..h as usize {
        for (x, (i, c)) in cols.iter().enumerate() {
            for (o, c) in c.iter().enumerate() {
                let s = (y * w as usize + (i + o as i32 - 1).clamp(0, w - 1) as usize) * 4;
                for q in 0..4 {
                    wide[(y * nw + x) * 4 + q] += img.rgba[s + q] as f32 * c;
                }
            }
        }
    }
    let mut rgba = vec![0u8; nw * nh * 4];
    for y in 0..nh {
        let (i, c) = near(y);
        for x in 0..nw * 4 {
            let v: f32 = c.iter().enumerate().map(|(o, c)| wide[(i + o as i32 - 1).clamp(0, h - 1) as usize * nw * 4 + x] * c).sum();
            rgba[y * nw * 4 + x] = (v + 0.5).clamp(0.0, 255.0) as u8;
        }
    }
    Image { rgba, width: nw as u32, height: nh as u32 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_boxy_limb_comes_out_round_and_whole() {
        // a six-sided tube (a VRoid shin is about that), in two parts that share an edge
        let ring = |k: usize| std::f32::consts::TAU * k as f32 / 6.0;
        let part = |from: usize| {
            let mut d = MeshData::default();
            for k in from..=from + 3 {
                for y in [0.0f32, 1.0] {
                    let n = [ring(k % 6).cos(), 0.0, ring(k % 6).sin()];
                    d.vertices.push(Vertex { pos: [n[0], y, n[2]], normal: n, uv: [0.0; 2] });
                    d.joints.push([y as u8, 0, 0, 0]);
                    d.weights.push([1.0, 0.0, 0.0, 0.0]);
                }
            }
            for i in 0..3u32 {
                d.indices.extend([i * 2, i * 2 + 1, i * 2 + 2, i * 2 + 1, i * 2 + 3, i * 2 + 2]);
            }
            d
        };
        let mut file = ModelFile { meshes: vec![hearth_assets::MeshAsset { name: "limb".into(), parts: vec![(part(0), None), (part(3), None)], morphs: vec![] }], ..Default::default() };
        round_out(&mut file, 2);
        let parts = &file.meshes[0].parts;
        assert_eq!(parts[0].0.indices.len(), 6 * 3 * 16);
        let flattest = parts.iter().flat_map(|p| &p.0.vertices).map(|v| v.pos[0].hypot(v.pos[2])).fold(f32::MAX, f32::min);
        assert!(flattest > 0.95, "was 0.87 flat-sided, now {flattest}");
        // every point on the shared edges is in both parts, exactly
        let on = |k: usize| -> Vec<[u32; 3]> { parts[k].0.vertices.iter().filter(|v| v.pos[2].abs() < 1e-5).map(|v| v.pos.map(f32::to_bits)).collect() };
        let (a, b) = (on(0), on(1));
        assert!(a.len() >= 10 && a.iter().all(|p| b.contains(p)), "the seam opened");
        for (d, _) in parts {
            assert!(d.weights.iter().all(|w| (w.iter().sum::<f32>() - 1.0).abs() < 1e-5));
        }
    }
}
