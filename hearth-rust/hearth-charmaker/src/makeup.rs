//! Makeup: blush, lipstick, eyeshadow and eyeliner painted into a VRoid face's own pictures, Honey Select-style.
//! Each is a colour and a strength (0 = none). Where to paint comes from the face itself: its eyes (the iris and
//! eye-white parts), its mouth (the mouth part) and their size, so it lands right on any VRoid face and follows the
//! face sliders' look. Edges are soft; the skin's light and shade show through.

use glam::{Vec2, Vec3};
use hearth_assets::ModelFile;

use crate::colors::{to_lin, to_srgb};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Makeup {
    pub blush: Option<([f32; 3], f32)>,
    pub lips: Option<([f32; 3], f32)>,
    pub shadow: Option<([f32; 3], f32)>,
    pub liner: Option<([f32; 3], f32)>,
}

impl Makeup {
    /// Each kind, by name, for the creator's lists.
    pub fn slots(&mut self) -> [(&'static str, &mut Option<([f32; 3], f32)>); 4] {
        [("blush", &mut self.blush), ("lips", &mut self.lips), ("shadow", &mut self.shadow), ("liner", &mut self.liner)]
    }

    /// As the creator saves it: "blush=#ff8fa8:0.50,lips=#c8283c:0.80" (only what's worn).
    pub fn to_spec(&self) -> String {
        let mut me = *self;
        me.slots()
            .into_iter()
            .filter_map(|(k, v)| v.filter(|(_, s)| *s > 0.0).map(|(c, s)| format!("{k}=#{:02x}{:02x}{:02x}:{s:.2}", (c[0] * 255.0).round() as u8, (c[1] * 255.0).round() as u8, (c[2] * 255.0).round() as u8)))
            .collect::<Vec<_>>()
            .join(",")
    }

    pub fn from_spec(spec: &str) -> Makeup {
        let mut m = Makeup::default();
        for part in spec.split(',') {
            let Some((k, v)) = part.split_once('=') else { continue };
            let (hex, strength) = v.split_once(':').unwrap_or((v, "1"));
            let hex = hex.trim().trim_start_matches('#');
            let Ok(n) = u32::from_str_radix(hex, 16) else { continue };
            if hex.len() != 6 {
                continue;
            }
            let c = [((n >> 16) & 255) as f32 / 255.0, ((n >> 8) & 255) as f32 / 255.0, (n & 255) as f32 / 255.0];
            let s = strength.trim().parse::<f32>().unwrap_or(1.0).clamp(0.0, 1.0);
            for (name, slot) in m.slots() {
                if name == k.trim() {
                    *slot = Some((c, s));
                }
            }
        }
        m
    }
}

fn luma(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

fn smooth(x: f32) -> f32 {
    let t = x.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A soft oval on the face (front view): 1 in the middle, 0 at its edge.
#[derive(Clone, Copy)]
struct Oval {
    at: Vec3,
    r: Vec2,
}

impl Oval {
    fn weight(&self, p: Vec3, front: f32) -> f32 {
        if p.z < front {
            return 0.0;
        }
        let d = Vec2::new((p.x - self.at.x) / self.r.x, (p.y - self.at.y) / self.r.y).length();
        smooth(1.0 - d)
    }
}

/// Paints into a picture through a part's triangles: each texel gets `weight` (from its spot on the face) and
/// `blend` (from its colour, linear, and that weight).
pub(crate) fn paint(img: &mut hearth_assets::Image, data: &hearth_render::MeshData, weight: &dyn Fn(Vec3) -> f32, blend: &dyn Fn([f32; 3], f32) -> [f32; 3]) {
    let (w, h) = (img.width as usize, img.height as usize);
    if w == 0 || h == 0 {
        return;
    }
    let mut done = vec![false; w * h];
    for tri in data.indices.chunks(3) {
        if tri.len() < 3 {
            continue;
        }
        let v = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
        if v.iter().any(|&i| i >= data.vertices.len()) {
            continue;
        }
        let p = v.map(|i| Vec3::from(data.vertices[i].pos));
        // skip triangles nowhere near (corners, middle and edge middles all outside)
        let probes = [p[0], p[1], p[2], (p[0] + p[1] + p[2]) / 3.0, (p[0] + p[1]) * 0.5, (p[1] + p[2]) * 0.5, (p[2] + p[0]) * 0.5];
        if probes.iter().all(|&q| weight(q) <= 0.0) {
            continue;
        }
        let uv = v.map(|i| Vec2::from(data.vertices[i].uv) * Vec2::new(w as f32, h as f32));
        let lo = uv[0].min(uv[1]).min(uv[2]).floor().max(Vec2::ZERO);
        let hi = uv[0].max(uv[1]).max(uv[2]).ceil().min(Vec2::new(w as f32 - 1.0, h as f32 - 1.0));
        let area = (uv[1] - uv[0]).perp_dot(uv[2] - uv[0]);
        if area.abs() < 1.0e-6 || hi.x < lo.x || hi.y < lo.y {
            continue;
        }
        for y in lo.y as usize..=hi.y as usize {
            for x in lo.x as usize..=hi.x as usize {
                let c = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                let b1 = (c - uv[0]).perp_dot(uv[2] - uv[0]) / area;
                let b2 = (uv[1] - uv[0]).perp_dot(c - uv[0]) / area;
                let b0 = 1.0 - b1 - b2;
                if b0 < -0.01 || b1 < -0.01 || b2 < -0.01 {
                    continue;
                }
                let k = y * w + x;
                if done[k] {
                    continue;
                }
                let at = p[0] * b0 + p[1] * b1 + p[2] * b2;
                let wt = weight(at);
                if wt <= 0.0 {
                    continue;
                }
                done[k] = true;
                let px = &mut img.rgba[k * 4..k * 4 + 3];
                let lin = [to_lin(px[0]), to_lin(px[1]), to_lin(px[2])];
                let out = blend(lin, wt);
                for i in 0..3 {
                    px[i] = to_srgb(out[i]);
                }
            }
        }
    }
}

/// Puts the makeup on. False when the model has no face this understands (nothing changed).
pub fn apply(file: &mut ModelFile, m: &Makeup) -> bool {
    let worn = |s: Option<([f32; 3], f32)>| s.filter(|(_, k)| *k > 0.001);
    if [m.blush, m.lips, m.shadow, m.liner].iter().all(|s| worn(*s).is_none()) {
        return true;
    }
    // where the eyes and mouth are
    let (mut el, mut er, mut mouth) = ((Vec3::ZERO, 0.0f32), (Vec3::ZERO, 0.0f32), (Vec3::ZERO, 0.0f32));
    let name_of = |file: &ModelFile, mat: Option<usize>| mat.and_then(|i| file.materials.get(i)).map(|m| m.name.to_ascii_lowercase()).unwrap_or_default();
    for mesh in &file.meshes {
        for (data, mat) in &mesh.parts {
            let n = name_of(file, *mat);
            let used = crate::drawn(data);
            for v in data.vertices.iter().zip(&used).filter(|(_, u)| **u).map(|(v, _)| v) {
                let p = Vec3::from(v.pos);
                if n.contains("iris") || n.contains("eyewhite") {
                    let e = if p.x > 0.0 { &mut el } else { &mut er };
                    e.0 += p;
                    e.1 += 1.0;
                } else if n.contains("mouth") {
                    mouth.0 += p;
                    mouth.1 += 1.0;
                }
            }
        }
    }
    if el.1 == 0.0 || er.1 == 0.0 {
        return false;
    }
    let (cl, cr) = (el.0 / el.1, er.0 / er.1);
    let eye_gap = (cl.x - cr.x).abs();
    let eye_r = eye_gap * 0.3;
    let eyes_mid = (cl + cr) * 0.5;
    let mouth_at = if mouth.1 > 0.0 { mouth.0 / mouth.1 } else { eyes_mid - Vec3::Y * eye_gap * 0.9 };
    // only the front of the face (not the back of the head, which can share the picture)
    let front = eyes_mid.z - eye_gap * 0.9;

    // the skin picture's lit brightness: makeup keeps the skin's shading by following its light and dark
    let mut skin_parts: Vec<(usize, usize, usize)> = Vec::new(); // (mesh, part, image)
    let mut liner_parts: Vec<(usize, usize, usize)> = Vec::new();
    for (mi, mesh) in file.meshes.iter().enumerate() {
        for (pi, (_, mat)) in mesh.parts.iter().enumerate() {
            let n = name_of(file, *mat);
            let Some(tex) = mat.and_then(|i| file.materials.get(i)).and_then(|m| m.texture) else { continue };
            if n.contains("face") && n.contains("skin") {
                skin_parts.push((mi, pi, tex));
            } else if n.contains("eyeline") || n.contains("eyelash") {
                liner_parts.push((mi, pi, tex));
            }
        }
    }
    let skin_light = skin_parts.first().and_then(|&(_, _, t)| file.images.get(t)).map(|img| {
        let mut l: Vec<f32> = img.rgba.chunks(4).filter(|p| p[3] > 128).map(|p| luma([to_lin(p[0]), to_lin(p[1]), to_lin(p[2])])).collect();
        l.sort_by(|a, b| a.total_cmp(b));
        l.get(l.len() * 2 / 3).copied().unwrap_or(0.6)
    }).unwrap_or(0.6).max(0.05);
    let lin3 = |c: [f32; 3]| c.map(|v| to_lin((v.clamp(0.0, 1.0) * 255.0) as u8));
    // the colour put on, lit like the skin under it
    let tint = move |px: [f32; 3], t: [f32; 3], a: f32| -> [f32; 3] {
        let shade = (luma(px) / skin_light).clamp(0.2, 1.15);
        [0, 1, 2].map(|k| px[k] + (t[k] * shade - px[k]) * a)
    };

    let mut ovals: Vec<(Oval, [f32; 3], f32)> = Vec::new();
    if let Some((c, s)) = worn(m.blush) {
        let t = lin3(c);
        for e in [cl, cr] {
            let at = Vec3::new(e.x * 1.08, e.y - eye_gap * 0.42, e.z);
            ovals.push((Oval { at, r: Vec2::new(eye_gap * 0.34, eye_gap * 0.2) }, t, s * 0.5));
        }
    }
    if let Some((c, s)) = worn(m.lips) {
        let t = lin3(c);
        ovals.push((Oval { at: mouth_at, r: Vec2::new(eye_gap * 0.27, eye_gap * 0.1) }, t, s * 0.9));
    }
    if let Some((c, s)) = worn(m.shadow) {
        let t = lin3(c);
        for e in [cl, cr] {
            let at = Vec3::new(e.x * 1.02, e.y + eye_r * 0.75, e.z);
            ovals.push((Oval { at, r: Vec2::new(eye_r * 1.35, eye_r * 0.7) }, t, s * 0.65));
        }
    }
    for &(mi, pi, tex) in &skin_parts {
        let data = file.meshes[mi].parts[pi].0.clone();
        let Some(img) = file.images.get_mut(tex) else { continue };
        for (oval, t, a) in &ovals {
            let (oval, t, a) = (*oval, *t, *a);
            paint(img, &data, &move |p| oval.weight(p, front), &move |px, w| tint(px, t, a * w));
        }
    }
    // eyeliner: the lines' own picture, darker pixels coloured
    if let Some((c, s)) = worn(m.liner) {
        let t = lin3(c);
        for &(mi, pi, tex) in &liner_parts {
            let data = file.meshes[mi].parts[pi].0.clone();
            let Some(img) = file.images.get_mut(tex) else { continue };
            paint(img, &data, &|_| 1.0, &move |px, _| {
                let ink = (1.0 - luma(px) / 0.35).clamp(0.0, 1.0);
                let a = s * ink;
                [0, 1, 2].map(|k| px[k] + (t[k] * 0.55 - px[k]) * a)
            });
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makeup_saves_and_loads() {
        let m = Makeup { blush: Some(([1.0, 0.5, 0.6], 0.5)), lips: Some(([0.8, 0.1, 0.2], 0.8)), ..Default::default() };
        let back = Makeup::from_spec(&m.to_spec());
        assert_eq!(m.to_spec(), back.to_spec());
        assert!(back.shadow.is_none() && back.liner.is_none());
        assert!(Makeup::from_spec("").to_spec().is_empty());
        assert!(Makeup::from_spec("lips=#zzzzzz:1").lips.is_none());
    }
}
