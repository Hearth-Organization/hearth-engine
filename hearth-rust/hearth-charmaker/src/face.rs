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
}

impl Default for Face {
    fn default() -> Self {
        Face { eye_size: 1.0, eye_width: 1.0, eye_spacing: 0.0, eye_height: 0.0, brow_height: 0.0, mouth_size: 1.0, mouth_height: 0.0, jaw_width: 1.0, chin_length: 1.0, face_width: 1.0 }
    }
}

impl Face {
    pub fn preset(name: &str) -> Face {
        let f = Face::default();
        match name {
            "cute" => Face { eye_size: 1.18, eye_height: -0.12, jaw_width: 0.94, chin_length: 0.9, mouth_size: 0.9, ..f },
            "sharp" => Face { eye_size: 0.88, eye_width: 1.12, jaw_width: 0.88, chin_length: 1.12, brow_height: -0.15, ..f },
            "mature" => Face { eye_size: 0.9, eye_height: 0.1, chin_length: 1.15, face_width: 0.96, mouth_size: 1.05, ..f },
            "round" => Face { face_width: 1.08, jaw_width: 1.1, chin_length: 0.9, eye_size: 1.05, eye_spacing: 0.12, ..f },
            "wide-eyed" => Face { eye_size: 1.28, eye_spacing: 0.08, brow_height: 0.2, ..f },
            _ => f,
        }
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
                    Kind::Skin => skin_lo = skin_lo.min(p.y),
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
            let to = glam::Vec2::new(c.x + (p.x - c.x) * k.x + side * f.eye_spacing * eye_r * we, c.y + (p.y - c.y) * k.y + f.eye_height * eye_r * we);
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
        }
        // the mouth: whole for its parts, fading round it on the skin
        let dm = ((p - mouth_at) * Vec3::new(1.0, 1.4, 0.0)).length();
        let wm = match kind {
            Kind::Mouth => 1.0,
            Kind::Skin => 1.0 - smooth(eye_r * 0.7, eye_r * 1.6, dm),
            _ => 0.0,
        };
        if wm > 0.0 {
            let k = 1.0 + (f.mouth_size - 1.0) * wm;
            q.x = mouth_at.x + (q.x - mouth_at.x) * k;
            q.y += f.mouth_height * eye_r * wm;
            scale.x *= k;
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
