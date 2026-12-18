//! Face sculpting on a base model, the way Fallout 4's creator does it: parts of the face (the eyes, brows, mouth,
//! jaw, chin, cheeks) move and resize, and the skin round them follows smoothly. Works on VRoid's face (its eye,
//! brow and mouth parts are found by their material names); the face's expressions are reshaped with it.

use glam::Vec3;
use hearth_assets::ModelFile;

/// The face sliders. Sizes: 1.0 as made. Moves: a share of the eye's size (0.2 is a fifth of an eye; + is up or apart).
#[derive(Clone, Debug)]
pub struct Face {
    pub eye_size: f32,
    pub eye_width: f32,
    pub eye_spacing: f32,
    pub eye_height: f32,
    pub brow_height: f32,
    pub mouth_size: f32,
    pub mouth_height: f32,
    pub jaw_width: f32,
    pub chin_length: f32,
    pub face_width: f32,
    /// Outer corners up (+) or down, in radians.
    pub eye_tilt: f32,
    /// Outer ends up (+) or down, a share of the eye's size.
    pub brow_tilt: f32,
    pub brow_spacing: f32,
    pub nose_height: f32,
    pub nose_size: f32,
    /// How far the nose stands out (1.0 as made).
    pub nose_length: f32,
    pub mouth_width: f32,
    /// Fuller (+) or hollower cheeks.
    pub cheeks: f32,
    pub chin_width: f32,
    /// Chin forward (+) or back.
    pub chin_forward: f32,
    pub ear_size: f32,
    /// Pointed ear tips (elves): 0 none.
    pub ear_point: f32,
}

impl Default for Face {
    fn default() -> Self {
        Face { eye_size: 1.0, eye_width: 1.0, eye_spacing: 0.0, eye_height: 0.0, brow_height: 0.0, mouth_size: 1.0, mouth_height: 0.0, jaw_width: 1.0, chin_length: 1.0, face_width: 1.0, eye_tilt: 0.0, brow_tilt: 0.0, brow_spacing: 0.0, nose_height: 0.0, nose_size: 1.0, nose_length: 1.0, mouth_width: 1.0, cheeks: 0.0, chin_width: 1.0, chin_forward: 0.0, ear_size: 1.0, ear_point: 0.0 }
    }
}

/// The presets by name, in the creator's order.
pub const PRESETS: &[&str] = &["cute", "sharp", "mature", "round", "wide-eyed", "fierce", "elf"];

impl Face {
    pub fn preset(name: &str) -> Face {
        let f = Face::default();
        match name {
            "cute" => Face { eye_size: 1.22, eye_height: -0.15, jaw_width: 0.92, chin_length: 0.88, mouth_size: 0.85, cheeks: 0.4, nose_size: 0.85, ..f },
            "sharp" => Face { eye_size: 0.86, eye_width: 1.15, eye_tilt: 0.16, brow_tilt: 0.35, jaw_width: 0.86, chin_length: 1.14, chin_forward: 0.3, brow_height: -0.2, cheeks: -0.4, ..f },
            "mature" => Face { eye_size: 0.86, eye_height: 0.12, eye_tilt: 0.05, chin_length: 1.18, face_width: 0.95, mouth_width: 1.08, nose_length: 1.3, nose_size: 1.1, cheeks: -0.25, ..f },
            "round" => Face { face_width: 1.1, jaw_width: 1.14, chin_length: 0.86, chin_width: 1.15, eye_size: 1.06, eye_spacing: 0.14, cheeks: 0.7, ..f },
            "wide-eyed" => Face { eye_size: 1.32, eye_spacing: 0.1, brow_height: 0.28, eye_tilt: -0.08, ..f },
            "elf" => Face { ear_point: 1.0, ear_size: 1.1, eye_tilt: 0.12, brow_tilt: 0.3, chin_length: 1.08, jaw_width: 0.9, nose_length: 1.15, ..f },
            "fierce" => Face { eye_tilt: 0.22, eye_size: 0.9, brow_tilt: 0.5, brow_height: -0.25, brow_spacing: -0.15, mouth_width: 1.1, chin_forward: 0.4, ..f },
            _ => f,
        }
    }

    /// Every slider by name, in the creator's order.
    pub fn sliders(&mut self) -> [(&'static str, &mut f32); 22] {
        [("eye_size", &mut self.eye_size), ("eye_width", &mut self.eye_width), ("eye_spacing", &mut self.eye_spacing), ("eye_height", &mut self.eye_height), ("eye_tilt", &mut self.eye_tilt), ("brow_height", &mut self.brow_height), ("brow_tilt", &mut self.brow_tilt), ("brow_spacing", &mut self.brow_spacing), ("nose_height", &mut self.nose_height), ("nose_size", &mut self.nose_size), ("nose_length", &mut self.nose_length), ("mouth_size", &mut self.mouth_size), ("mouth_width", &mut self.mouth_width), ("mouth_height", &mut self.mouth_height), ("cheeks", &mut self.cheeks), ("jaw_width", &mut self.jaw_width), ("chin_length", &mut self.chin_length), ("chin_width", &mut self.chin_width), ("chin_forward", &mut self.chin_forward), ("face_width", &mut self.face_width), ("ear_size", &mut self.ear_size), ("ear_point", &mut self.ear_point)]
    }

    /// The range a slider may take.
    pub fn range(name: &str) -> (f32, f32) {
        match name {
            "eye_tilt" => (-0.35, 0.35),
            "ear_point" => (0.0, 1.5),
            "eye_spacing" | "eye_height" | "brow_height" | "brow_tilt" | "brow_spacing" | "nose_height" | "mouth_height" | "cheeks" | "chin_forward" => (-1.0, 1.0),
            _ => (0.6, 1.5),
        }
    }

    /// Only the sliders changed from the default: "eye_tilt=0.200,ear_point=1.000".
    pub fn to_spec(&self) -> String {
        let mut me = self.clone();
        let mut d = Face::default();
        let base: Vec<f32> = d.sliders().iter().map(|(_, v)| **v).collect();
        me.sliders().iter().zip(base).filter(|((_, v), b)| (**v - b).abs() > 1e-4).map(|((k, v), _)| format!("{k}={:.3}", **v)).collect::<Vec<_>>().join(",")
    }

    /// A preset and any slider changes: "sharp,eye_tilt=0.2,ear_point=1".
    pub fn from_spec(spec: &str) -> Face {
        let mut parts = spec.split(',').map(str::trim).filter(|p| !p.is_empty());
        let mut f = match parts.clone().next() {
            Some(first) if !first.contains('=') => {
                parts.next();
                Face::preset(first)
            }
            _ => Face::default(),
        };
        for p in parts {
            let Some((k, v)) = p.split_once('=') else { continue };
            let Ok(v) = v.trim().parse::<f32>() else { continue };
            let k = k.trim();
            let (lo, hi) = Face::range(k);
            if let Some((_, slot)) = f.sliders().into_iter().find(|(n, _)| *n == k) {
                *slot = v.clamp(lo, hi);
            }
        }
        f
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Skin,
    Eye,
    Brow,
    Mouth,
    Other,
}

fn kind_of(name: &str) -> Kind {
    let n = name.to_ascii_lowercase();
    if n.contains("iris") || n.contains("eyewhite") || n.contains("highlight") || n.contains("eyeline") || n.contains("lash") {
        Kind::Eye
    } else if n.contains("brow") {
        Kind::Brow
    } else if n.contains("mouth") || n.contains("teeth") || n.contains("tongue") {
        Kind::Mouth
    } else if n.contains("face") && n.contains("skin") {
        Kind::Skin
    } else {
        Kind::Other
    }
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Sculpts the face. Returns false if the model has no face this understands (nothing changed).
pub fn apply(file: &mut ModelFile, f: &Face) -> bool {
    // the face's parts, and where its eyes and mouth are (in the mesh's space: Y up, facing +Z, its left +X)
    let mut eyes_l = (Vec3::ZERO, 0.0f32, f32::MIN);
    let mut eyes_r = (Vec3::ZERO, 0.0f32, f32::MIN);
    let mut mouth = (Vec3::ZERO, 0.0f32);
    let mut skin_lo = f32::MAX;
    let mut brows = [(0.0f32, 0.0f32); 2];
    let mut skin_pts: Vec<Vec3> = Vec::new();
    let mut found = false;
    for mesh in &file.meshes {
        for (data, mat) in &mesh.parts {
            let kind = mat.and_then(|m| file.materials.get(m)).map(|m| kind_of(&m.name)).unwrap_or(Kind::Other);
            let used = crate::drawn(data);
            for v in data.vertices.iter().zip(&used).filter(|(_, u)| **u).map(|(v, _)| v) {
                let p = Vec3::from(v.pos);
                match kind {
                    Kind::Eye => {
                        let e = if p.x > 0.0 { &mut eyes_l } else { &mut eyes_r };
                        e.0 += p;
                        e.1 += 1.0;
                        found = true;
                    }
                    Kind::Mouth => {
                        mouth.0 += p;
                        mouth.1 += 1.0;
                    }
                    Kind::Skin => {
                        skin_lo = skin_lo.min(p.y);
                        skin_pts.push(p);
                    }
                    Kind::Brow => {
                        let b = &mut brows[if p.x > 0.0 { 0 } else { 1 }];
                        b.0 += p.x.abs();
                        b.1 += 1.0;
                    }
                    _ => {}
                }
            }
        }
    }
    if !found || eyes_l.1 == 0.0 || eyes_r.1 == 0.0 {
        return false;
    }
    let cl = eyes_l.0 / eyes_l.1;
    let cr = eyes_r.0 / eyes_r.1;
    // each eye's size: the farthest eye vertex from its middle (sideways and up-down)
    for mesh in &file.meshes {
        for (data, mat) in &mesh.parts {
            let name = mat.and_then(|m| file.materials.get(m)).map(|m| m.name.to_ascii_lowercase()).unwrap_or_default();
            if !(name.contains("eyewhite") || name.contains("iris")) {
                continue;
            }
            let used = crate::drawn(data);
            for v in data.vertices.iter().zip(&used).filter(|(_, u)| **u).map(|(v, _)| v) {
                let p = Vec3::from(v.pos);
                let (c, e) = if p.x > 0.0 { (cl, &mut eyes_l) } else { (cr, &mut eyes_r) };
                e.2 = e.2.max(((p - c) * Vec3::new(1.0, 1.0, 0.0)).length());
            }
        }
    }
    let eye_r = (eyes_l.2 + eyes_r.2) * 0.5;
    let mouth_at = if mouth.1 > 0.0 { mouth.0 / mouth.1 } else { (cl + cr) * 0.5 - Vec3::Y * eye_r * 2.5 };
    let eye_y = (cl.y + cr.y) * 0.5;
    let chin_y = skin_lo.min(mouth_at.y - eye_r);
    let brow_x = [brows[0], brows[1]].map(|(s, n)| if n > 0.0 { s / n } else { cl.x.abs() });
    // the nose: the skin standing out most between the eyes and the mouth, on the middle line
    let (nose_lo, nose_hi) = (mouth_at.y + eye_r * 0.4, eye_y - eye_r * 0.6);
    let nose_at = skin_pts
        .iter()
        .filter(|p| p.x.abs() < eye_r * 0.5 && p.y > nose_lo && p.y < nose_hi)
        .copied()
        .max_by(|a, b| a.z.total_cmp(&b.z))
        .unwrap_or(Vec3::new(0.0, (eye_y + mouth_at.y) * 0.5, cl.z));
    // the head's half width at the eyes, and where the ears are (the widest skin near eye height)
    let near_eyes = skin_pts.iter().filter(|p| (p.y - eye_y).abs() < eye_r * 2.5);
    let half_w = near_eyes.clone().map(|p| p.x.abs()).fold(0.0f32, f32::max).max(cl.x.abs() * 1.5);
    let ear_pts: Vec<Vec3> = near_eyes.filter(|p| p.x.abs() > half_w * 0.88).copied().collect();
    let ear_at = if ear_pts.is_empty() { Vec3::new(half_w, eye_y - eye_r, cl.z - eye_r * 3.0) } else { ear_pts.iter().fold(Vec3::ZERO, |a, p| a + Vec3::new(p.x.abs(), p.y, p.z)) / ear_pts.len() as f32 };
    let ear_top = ear_pts.iter().map(|p| p.y).filter(|&y| y < ear_at.y + eye_r * 1.6).fold(ear_at.y + eye_r * 0.5, f32::max);
    if std::env::var("FACE_DEBUG").is_ok() {
        eprintln!("face: eyes {cl} {cr} r {eye_r}, mouth {mouth_at}, nose {nose_at}, half width {half_w}, ear {ear_at} ({} points) reach {}", ear_pts.len(), ear_pts.iter().map(|p| (Vec3::new(p.x.abs(), p.y, p.z) - ear_at).length()).fold(0.0f32, f32::max));
    }
    let ear_reach = ear_pts.iter().map(|p| (Vec3::new(p.x.abs(), p.y, p.z) - ear_at).length()).fold(eye_r, f32::max);
    // how each vertex of a face part moves
    let shift = |p: Vec3, kind: Kind| -> (Vec3, glam::Vec2) {
        let mut q = p;
        let mut scale = glam::Vec2::ONE;
        if matches!(kind, Kind::Other) {
            return (q, scale);
        }
        // the eyes: whole for an eye's own parts, fading out round both eyes on the skin (blended, so the
        // skin between them moves smoothly)
        let sx = if p.x > 0.0 { 1.0f32 } else { -1.0 };
        let mut moved = glam::Vec2::ZERO;
        let mut weight_sum = 0.0;
        let mut k_sum = glam::Vec2::ZERO;
        for (c, side) in [(cl, 1.0f32), (cr, -1.0)] {
            let d = ((p - c) * Vec3::new(1.0, 1.0, 0.0)).length();
            let we = match kind {
                Kind::Eye => if side == sx { 1.0 } else { 0.0 },
                Kind::Skin => 1.0 - smooth(eye_r * 1.0, eye_r * 1.9, d),
                _ => 0.0,
            };
            if we <= 0.0 {
                continue;
            }
            let k = glam::Vec2::new(1.0 + (f.eye_size * f.eye_width - 1.0) * we, 1.0 + (f.eye_size - 1.0) * we);
            let d = glam::Vec2::new((p.x - c.x) * k.x, (p.y - c.y) * k.y);
            let (sa, ca) = (side * f.eye_tilt * we).sin_cos();
            let d = glam::Vec2::new(d.x * ca - d.y * sa, d.x * sa + d.y * ca);
            let to = glam::Vec2::new(c.x + d.x + side * f.eye_spacing * eye_r * we, c.y + d.y + f.eye_height * eye_r * we);
            moved += to - glam::Vec2::new(p.x, p.y);
            weight_sum += we;
            k_sum += k - glam::Vec2::ONE;
        }
        if weight_sum > 1.0 {
            moved /= weight_sum;
            k_sum /= weight_sum;
        }
        q.x += moved.x;
        q.y += moved.y;
        scale *= glam::Vec2::ONE + k_sum;
        // the brows
        if kind == Kind::Brow {
            q.y += f.brow_height * eye_r;
            q.y += f.eye_height * eye_r * 0.6;
            q.x += sx * f.eye_spacing * eye_r * 0.7;
            let bx = brow_x[if p.x > 0.0 { 0 } else { 1 }];
            q.y += f.brow_tilt * (p.x.abs() - bx);
            q.x += sx * f.brow_spacing * eye_r;
        }
        // the mouth: whole for its parts, fading round it on the skin
        let dm = ((p - mouth_at) * Vec3::new(1.0, 1.4, 0.0)).length();
        let wm = match kind {
            Kind::Mouth => 1.0,
            Kind::Skin => 1.0 - smooth(eye_r * 0.7, eye_r * 1.6, dm),
            _ => 0.0,
        };
        if wm > 0.0 {
            let k = 1.0 + (f.mouth_size * f.mouth_width - 1.0) * wm;
            q.x = mouth_at.x + (q.x - mouth_at.x) * k;
            q.y += f.mouth_height * eye_r * wm;
            scale.x *= k;
        }
        if kind == Kind::Skin {
            // the nose
            let dn = ((p - nose_at) * Vec3::new(1.3, 0.9, 0.0)).length();
            let wn = 1.0 - smooth(eye_r * 0.45, eye_r * 1.25, dn);
            if wn > 0.0 {
                let base = nose_at.z - eye_r * 0.9;
                q += (p - nose_at) * Vec3::new(1.0, 1.0, 0.0) * (f.nose_size - 1.0) * wn;
                if p.z > base {
                    q.z += (p.z - base) * (f.nose_length * f.nose_size - 1.0) * wn;
                }
                q.y += f.nose_height * eye_r * wn;
            }
            // the cheeks: below and outside the eyes, above the mouth
            let cx = cl.x.abs() * 1.05;
            let dc = glam::Vec2::new((p.x.abs() - cx) / (eye_r * 1.6), (p.y - (eye_y + mouth_at.y) * 0.5 + eye_r * 0.2) / (eye_r * 1.4)).length();
            let wc = 1.0 - smooth(0.4, 1.0, dc);
            if wc > 0.0 && p.z > ear_at.z {
                q.z += f.cheeks * eye_r * 0.35 * wc;
                q.x += sx * f.cheeks * eye_r * 0.25 * wc;
            }
            // the chin
            let below = smooth(mouth_at.y, chin_y, p.y);
            if below > 0.0 {
                q.x *= 1.0 + (f.chin_width - 1.0) * below;
                q.z += f.chin_forward * eye_r * 0.5 * below;
            }
            // the ears: grown from their middle, tips drawn up and back for elves
            let e = Vec3::new(p.x.abs(), p.y, p.z);
            let de = (e - ear_at).length();
            let wear = (1.0 - smooth(ear_reach * 0.9, ear_reach * 1.4, de)) * smooth(half_w * 0.8, half_w * 0.9, p.x.abs());
            if wear > 0.0 {
                let out = (e - ear_at) * (f.ear_size - 1.0) * wear;
                q += Vec3::new(sx * out.x, out.y, out.z);
                // the part of the ear already lying toward the tip's way is drawn out along it: a long point
                let dir = Vec3::new(0.5, 0.62, -0.6).normalize();
                let t = smooth(ear_at.y, ear_top, p.y) * smooth(half_w * 0.86, half_w * 0.93, p.x.abs());
                let pull = dir * f.ear_point * ear_reach * 2.6 * t * t * wear;
                q += Vec3::new(sx * pull.x, pull.y, pull.z);
            }
        }
        // jaw width and chin length, growing toward the chin (the skin below the eyes, and the mouth with it)
        if matches!(kind, Kind::Skin | Kind::Mouth) {
            let down = smooth(eye_y, chin_y, p.y);
            if down > 0.0 {
                let jw = 1.0 + (f.jaw_width - 1.0) * down;
                q.x *= jw;
                scale.x *= jw;
                if p.y < mouth_at.y + eye_r * 0.5 {
                    let below = smooth(mouth_at.y + eye_r * 0.5, chin_y, p.y);
                    q.y -= (f.chin_length - 1.0) * (mouth_at.y - chin_y) * below;
                }
            }
            // the whole face's width (cheeks), all but the very top
            let side = 1.0 - smooth(eye_y + eye_r * 2.0, eye_y + eye_r * 4.0, p.y);
            let fw = 1.0 + (f.face_width - 1.0) * side;
            q.x *= fw;
            scale.x *= fw;
        }
        if matches!(kind, Kind::Eye | Kind::Brow) {
            let fw = f.face_width;
            q.x *= fw;
        }
        (q, scale)
    };
    let kinds: Vec<Kind> = file.materials.iter().map(|m| kind_of(&m.name)).collect();
    for mesh in file.meshes.iter_mut() {
        for (pi, (data, mat)) in mesh.parts.iter_mut().enumerate() {
            let kind = mat.and_then(|m| kinds.get(m).copied()).unwrap_or(Kind::Other);
            if kind == Kind::Other {
                continue;
            }
            let mut scales = Vec::with_capacity(data.vertices.len());
            for v in data.vertices.iter_mut() {
                let (q, s) = shift(Vec3::from(v.pos), kind);
                v.pos = q.into();
                scales.push(s);
            }
            // expressions keep their place on the reshaped face: their moves grow and shrink with it
            if let Some(shapes) = mesh.morphs.get_mut(pi) {
                for t in shapes.iter_mut() {
                    for (d, s) in t.positions.iter_mut().zip(&scales) {
                        d[0] *= s.x;
                        d[1] *= s.y;
                    }
                }
            }
        }
    }
    true
}
