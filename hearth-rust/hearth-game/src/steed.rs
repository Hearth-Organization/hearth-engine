//! Animals with bones and moves of their own, and riding them. A [`Breed`] is one kind off its file (`horse.glb`, its
//! gaits and coats in `horse.json`); a [`Creature`] is one of them: it stands, grazes, walks, trots or gallops as fast as it
//! goes over the ground, jumps, swims, and carries whoever's on its back ([`seat`] is how they sit). Metres, seconds, Z up.

use std::collections::HashMap;
use std::path::Path;

use glam::{Mat4, Quat, Vec3};
use hearth_assets::{AnimationAsset, ModelFile, Property};
use hearth_render::{Material, MaterialKind, MeshId, Object, Renderer, SkinnedObject, TextureId};

#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct About {
    name: String,
    gaits: HashMap<String, f32>,
    coats: Vec<String>,
    waterline: f32,
    /// A fish: water's the only place it goes.
    swims: bool,
}

struct Piece {
    mesh: MeshId,
    material: Material,
    skin: usize,
    /// Saddle and bridle: only on those that are ridden.
    tack: bool,
}

pub struct Breed {
    pub name: String,
    file: ModelFile,
    clips: HashMap<String, usize>,
    /// Its gaits, slowest first: the clip and the speed over the ground it's made for (metres a second).
    gaits: Vec<(usize, f32)>,
    swim: Option<(usize, f32)>,
    /// Beating its wings, and holding them out: the clip, and the speed it's made for.
    fly: Option<(usize, f32)>,
    glide: Option<usize>,
    /// How deep it sits in the water (metres).
    pub waterline: f32,
    pub fish: bool,
    pieces: Vec<Piece>,
    pub coats: Vec<TextureId>,
    saddle: Option<usize>,
    upright: Mat4,
}

/// Where each bone is against its parent.
type Pose = Vec<(Vec3, Quat)>;

impl Breed {
    /// Off its file, onto the graphics card.
    pub fn load(r: &mut Renderer, path: &Path) -> Result<Breed, String> {
        let about: About = std::fs::read_to_string(path.with_extension("json")).map_err(|e| e.to_string()).and_then(|s| serde_json::from_str(&s).map_err(|e| e.to_string())).map_err(|e| format!("{}: {e}", path.with_extension("json").display()))?;
        let file = hearth_assets::load(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let clips: HashMap<String, usize> = file.animations.iter().enumerate().map(|(i, a)| (a.name.clone(), i)).collect();
        let mut gaits: Vec<(usize, f32)> = about.gaits.iter().filter(|(n, _)| (about.swims || !n.starts_with("Swim")) && !n.starts_with("Fly") && !n.starts_with("Glide")).filter_map(|(n, v)| Some((*clips.get(n)?, *v))).collect();
        gaits.sort_by(|a, b| a.1.total_cmp(&b.1));
        let swim = clips.get("Swim_Loop").map(|c| (*c, about.gaits.get("Swim_Loop").copied().unwrap_or(1.5)));
        let swim = swim.filter(|_| !about.swims);
        let fly = clips.get("Fly_Loop").map(|c| (*c, about.gaits.get("Fly_Loop").copied().unwrap_or(9.0)));
        let glide = clips.get("Glide_Loop").copied();
        let saddle = file.nodes.iter().position(|n| n.name == "saddle");
        let (up, _) = crate::models::upload(r, file);
        let upright = up.settings.upright().matrix();
        let mut pieces = Vec::new();
        for (m, _, node) in up.parts_with_nodes() {
            let Some(skin) = up.file.nodes[node].skin else { continue };
            let tack = up.file.nodes[node].name.to_ascii_lowercase().contains("tack");
            pieces.push(Piece { mesh: m.mesh, material: Material { color: [1.0; 4], texture: m.material.texture, kind: MaterialKind::Toon, roughness: 0.85, double_sided: true, shade: Some([0.62, 0.58, 0.74]), ..Material::default() }, skin, tack });
        }
        if pieces.is_empty() {
            return Err(format!("{}: nothing on bones in it", path.display()));
        }
        let mut coats = Vec::new();
        for c in &about.coats {
            let p = path.with_file_name(format!("{}-{c}.png", path.file_stem().unwrap_or_default().to_string_lossy()));
            match image::open(&p) {
                Ok(i) => {
                    let i = i.to_rgba8();
                    coats.push(r.add_texture(&i, i.width(), i.height())?);
                }
                Err(e) => eprintln!("{}: {e}", p.display()),
            }
        }
        // (only the bones and moves are needed from here)
        let mut file = up.file;
        file.images.clear();
        file.meshes.clear();
        Ok(Breed { name: about.name, file, clips, gaits, swim, fly, glide, waterline: about.waterline, fish: about.swims, pieces, coats, saddle, upright })
    }

    pub fn ridden(&self) -> bool {
        self.saddle.is_some()
    }

    /// Its walk, its trot and its gallop (metres a second); whichever it has.
    pub fn speeds(&self) -> [f32; 3] {
        let g = |i: usize| self.gaits.get(i.min(self.gaits.len().saturating_sub(1))).map_or(1.0, |g| g.1);
        [g(0), g(1), g(2)]
    }

    /// How fast it flies (metres a second), if it does.
    pub fn flies(&self) -> Option<f32> {
        self.fly.map(|f| f.1)
    }

    fn length(&self, clip: usize) -> f32 {
        self.file.animations[clip].length.max(0.05)
    }

    fn sample(&self, clip: usize, t: f32) -> Pose {
        let mut p: Pose = self.file.nodes.iter().map(|n| (n.translation, n.rotation)).collect();
        for c in &self.file.animations[clip].channels {
            let v = AnimationAsset::sample(c, t);
            match c.property {
                Property::Rotation => p[c.node].1 = Quat::from_array(v).normalize(),
                Property::Translation => p[c.node].0 = Vec3::new(v[0], v[1], v[2]),
                _ => {}
            }
        }
        p
    }

    fn world(&self, pose: &Pose) -> Vec<Mat4> {
        let mut out = vec![Mat4::IDENTITY; self.file.nodes.len()];
        let mut todo: Vec<(usize, Mat4)> = self.file.roots.iter().map(|&n| (n, Mat4::IDENTITY)).collect();
        while let Some((n, up)) = todo.pop() {
            let node = &self.file.nodes[n];
            out[n] = up * Mat4::from_scale_rotation_translation(node.scale, pose[n].1, pose[n].0);
            todo.extend(node.children.iter().map(|&c| (c, out[n])));
        }
        out
    }
}

/// What it's doing besides going somewhere.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Doing {
    Stands,
    Grazes,
    /// Once through, then back to standing or going: a jump, rearing up, a kick.
    Once(usize),
    Swims,
    /// On the wing: gliding, or beating.
    Flies(bool),
    /// Dead: it stays lying.
    Lies(usize),
}

pub struct Creature {
    pub at: Vec3,
    pub yaw: f32,
    /// Nose up (+) or down on a slope (radians).
    pub pitch: f32,
    pub speed: f32,
    pub coat: usize,
    pub tack: bool,
    pub size: f32,
    doing: Doing,
    clip: usize,
    t: f32,
    from: Option<Pose>,
    since: f32,
    pose: Pose,
}

fn mix(a: &Pose, b: &Pose, k: f32) -> Pose {
    a.iter().zip(b).map(|(x, y)| (x.0.lerp(y.0, k), x.1.slerp(y.1, k))).collect()
}

/// Fading from one move to the next (seconds).
const FADE: f32 = 0.24;

impl Creature {
    pub fn new(b: &Breed, at: Vec3, yaw: f32, coat: usize) -> Creature {
        let clip = b.clips.get("Idle_Loop").copied().unwrap_or(0);
        // (no two breathe together)
        let t = (at.x * 0.37 + at.y * 0.73).rem_euclid(1.0) * b.length(clip);
        Creature { at, yaw, pitch: 0.0, speed: 0.0, coat, tack: false, size: 1.0, doing: Doing::Stands, clip, t, from: None, since: 9.0, pose: b.sample(clip, t) }
    }

    /// Does a move once (`Jump`, `Rear`, `Attack`, `Hit`), or lies down for good (`Death`). False when it has none.
    pub fn once(&mut self, b: &Breed, clip: &str) -> bool {
        let Some(&c) = b.clips.get(clip) else { return false };
        self.doing = if clip == "Death" { Doing::Lies(c) } else { Doing::Once(c) };
        self.go(c, 0.10);
        true
    }

    pub fn graze(&mut self, on: bool) {
        if matches!(self.doing, Doing::Stands | Doing::Grazes) {
            self.doing = if on { Doing::Grazes } else { Doing::Stands };
        }
    }

    pub fn swim(&mut self, on: bool) {
        if on && !matches!(self.doing, Doing::Lies(_)) {
            self.doing = Doing::Swims;
        } else if !on && self.doing == Doing::Swims {
            self.doing = Doing::Stands;
        }
    }

    /// On the wing (gliding or not), or down again.
    pub fn fly(&mut self, on: Option<bool>) {
        match on {
            Some(glides) if !matches!(self.doing, Doing::Lies(_)) => self.doing = Doing::Flies(glides),
            None if matches!(self.doing, Doing::Flies(_)) => self.doing = Doing::Stands,
            _ => {}
        }
    }

    pub fn doing(&self) -> Doing {
        self.doing
    }

    fn go(&mut self, clip: usize, _quick: f32) {
        self.from = Some(std::mem::take(&mut self.pose));
        (self.clip, self.t, self.since) = (clip, 0.0, 0.0);
    }

    /// On by `dt`, going `self.speed` over the ground.
    pub fn step(&mut self, b: &Breed, dt: f32) {
        let want = match self.doing {
            Doing::Once(c) if self.t < b.length(c) - 0.02 => (c, 1.0),
            Doing::Lies(c) => (c, 1.0),
            Doing::Swims if b.swim.is_some() => { let (c, v) = b.swim.unwrap(); (c, (0.6 + self.speed / v * 0.5).min(1.6)) }
            Doing::Flies(glides) if b.fly.is_some() => match b.glide {
                Some(g) if glides => (g, 1.0),
                _ => { let (c, v) = b.fly.unwrap(); (c, (1.35 - self.speed / v * 0.4).clamp(0.8, 1.35)) }
            },
            d => {
                if matches!(d, Doing::Once(_)) {
                    self.doing = Doing::Stands;
                }
                let v = self.speed / self.size;
                if v < 0.12 || b.gaits.is_empty() {
                    let c = if self.doing == Doing::Grazes { b.clips.get("Graze_Loop").or(b.clips.get("Peck_Loop")) } else { None };
                    (c.or(b.clips.get("Idle_Loop")).copied().unwrap_or(0), 1.0)
                } else {
                    // the gait made nearest this speed; it keeps the one it's in till another fits clearly better
                    let off = |g: &(usize, f32)| (v / g.1).ln().abs() - if g.0 == self.clip { 0.16 } else { 0.0 };
                    let g = b.gaits.iter().min_by(|x, y| off(x).total_cmp(&off(y))).unwrap();
                    // (its legs go as fast as the ground goes by)
                    (g.0, (v / g.1).clamp(0.4, 1.7))
                }
            }
        };
        if want.0 != self.clip {
            // from gait to gait the legs carry on where they were in the stride
            let through = self.t / b.length(self.clip);
            let gait = |c: usize| b.gaits.iter().any(|g| g.0 == c);
            let on = gait(want.0) && gait(self.clip);
            self.go(want.0, FADE);
            if on {
                self.t = through.fract() * b.length(want.0);
            }
        }
        self.t += dt * want.1;
        self.since += dt;
        let long = b.length(self.clip);
        let t = if matches!(self.doing, Doing::Once(_) | Doing::Lies(_)) { self.t.min(long - 0.001) } else { self.t %= long; self.t };
        let now = b.sample(self.clip, t);
        self.pose = match &self.from {
            Some(f) if self.since < FADE && f.len() == now.len() => {
                let k = self.since / FADE;
                mix(f, &now, k * k * (3.0 - 2.0 * k))
            }
            _ => {
                self.from = None;
                now
            }
        };
    }

    fn place(&self, b: &Breed) -> Mat4 {
        Mat4::from_translation(self.at) * Mat4::from_rotation_z(self.yaw) * Mat4::from_rotation_y(-self.pitch) * Mat4::from_rotation_z(std::f32::consts::FRAC_PI_2) * Mat4::from_scale(Vec3::splat(self.size)) * b.upright
    }

    /// Where its saddle is now, and how far its back tips forward (radians, + nose down).
    pub fn saddle(&self, b: &Breed) -> Option<(Vec3, f32)> {
        let n = b.saddle?;
        let m = self.place(b) * b.world(&self.pose)[n];
        // (which way its back runs, against level)
        let way = m.transform_vector3(Vec3::Z).normalize_or_zero();
        Some((m.w_axis.truncate(), -way.z.clamp(-0.9, 0.9).asin()))
    }

    pub fn draw(&self, b: &Breed, out: &mut Vec<SkinnedObject>) {
        let world = b.world(&self.pose);
        let place = self.place(b);
        let mut had: Option<(usize, Vec<Mat4>)> = None;
        for p in b.pieces.iter().filter(|p| self.tack || !p.tack) {
            if had.as_ref().is_none_or(|h| h.0 != p.skin) {
                had = Some((p.skin, crate::vrm::bones(&b.file, p.skin, &world)));
            }
            let mut material = p.material;
            if !p.tack {
                if let Some(t) = b.coats.get(self.coat % b.coats.len().max(1)) {
                    material.texture = Some(*t);
                }
            }
            out.push(SkinnedObject { object: Object { mesh: p.mesh, transform: place, material }, bones: had.as_ref().unwrap().1.clone() });
        }
    }
}

/// Sits a person on a bench: knees bent, feet flat before it, the left hand out to a tiller, the right at rest on the knee.
/// `lean`: tipped forward so far (radians).
pub fn sit(file: &ModelFile, rest: &[Quat], l: &mut [Quat], lean: f32) {
    let still = crate::vrm::world_matrices(file, rest);
    let bone = |n: &str| file.humanoid.iter().find(|(b, _)| b == n).map(|(_, i)| *i);
    let Some(hips) = bone("hips") else { return };
    let turn = |m: &Mat4| m.to_scale_rotation_translation().1;
    let face = bone("leftHand").map_or(1.0, |h| if still[h].w_axis.x < 0.0 { -1.0 } else { 1.0 });
    let parent = crate::vrm::parents(file);
    let set = |l: &mut [Quat], n: usize, want: Quat| {
        let now = crate::vrm::world_matrices(file, l);
        l[n] = (parent[n].map_or(Quat::IDENTITY, |p| turn(&now[p])).inverse() * want).normalize();
    };
    let tipped = Quat::from_rotation_x(lean * face);
    set(l, hips, tipped * turn(&still[hips]));
    // (sat up straight, looking where she's going, whatever she was doing before)
    for (b, much) in [("spine", 0.9), ("chest", 0.9), ("upperChest", 0.9), ("neck", 0.85), ("head", 0.8), ("leftShoulder", 0.9), ("rightShoulder", 0.9)] {
        if let Some(n) = bone(b) {
            l[n] = l[n].slerp(rest[n], much);
        }
    }
    for (side, s) in [("left", 1.0f32), ("right", -1.0)] {
        let d = |x: f32, y: f32, z: f32| Vec3::new(x * s * face, y, z * face).normalize();
        for (part, way) in [("UpperLeg", d(0.13, -0.20, 0.97)), ("LowerLeg", d(0.02, -1.0, if s > 0.0 { 0.10 } else { -0.12 }))] {
            if let Some(n) = bone(&format!("{side}{part}")) {
                set(l, n, Quat::from_rotation_arc(Vec3::NEG_Y, way) * turn(&still[n]));
            }
        }
        if let Some(n) = bone(&format!("{side}Foot")) {
            set(l, n, Quat::from_rotation_y(0.16 * s) * turn(&still[n]));
        }
        let arm = if s > 0.0 { [d(0.52, -0.80, 0.30), d(0.10, -0.22, 0.97), d(0.0, -0.12, 0.99)] } else { [d(0.22, -0.94, 0.20), d(-0.10, -0.42, 0.90), d(-0.06, -0.30, 0.95)] };
        for (part, way) in ["UpperArm", "LowerArm", "Hand"].into_iter().zip(arm) {
            if let Some(n) = bone(&format!("{side}{part}")) {
                set(l, n, tipped * Quat::from_rotation_arc(d(1.0, 0.0, 0.0), way) * turn(&still[n]));
            }
        }
    }
}

/// Sits a person astride: hips level with the back (`lean`: tipped forward so far, radians), legs down either side with a
/// bend at the knee, and (`reins`, 0 to 1) both hands forward on the reins. `l` is every bone against its parent.
pub fn seat(file: &ModelFile, rest: &[Quat], l: &mut [Quat], lean: f32, reins: f32) {
    let bone = |n: &str| file.humanoid.iter().find(|(b, _)| b == n).map(|(_, i)| *i);
    let Some(hips) = bone("hips") else { return };
    let turn = |m: &Mat4| m.to_scale_rotation_translation().1;
    let still = crate::vrm::world_matrices(file, rest);
    // (which way it faces: its left hand is on +x when it faces +z)
    let face = bone("leftHand").map_or(1.0, |h| if still[h].w_axis.x < 0.0 { -1.0 } else { 1.0 });
    let parent = crate::vrm::parents(file);
    let set = |l: &mut [Quat], n: usize, want: Quat| {
        let now = crate::vrm::world_matrices(file, l);
        l[n] = (parent[n].map_or(Quat::IDENTITY, |p| turn(&now[p])).inverse() * want).normalize();
    };
    let hips_now = Quat::from_rotation_x(lean * face) * turn(&still[hips]);
    set(l, hips, hips_now);
    let tipped = Quat::from_rotation_x(lean * face * 0.55);
    // the small of the back gives half of it back: she sits up while the horse tips
    for (side, s) in [("left", 1.0f32), ("right", -1.0)] {
        let d = |x: f32, y: f32, z: f32| Vec3::new(x * s * face, y, z * face).normalize();
        let down = Vec3::NEG_Y;
        for (part, way) in [("UpperLeg", d(0.46, -0.68, 0.58)), ("LowerLeg", d(0.03, -1.0, -0.20))] {
            if let Some(n) = bone(&format!("{side}{part}")) {
                set(l, n, tipped * Quat::from_rotation_arc(down, way) * turn(&still[n]));
            }
        }
        if let Some(n) = bone(&format!("{side}Foot")) {
            set(l, n, Quat::from_rotation_y(0.30 * s) * Quat::from_rotation_x(-0.16 * face) * turn(&still[n]));
        }
        if reins > 0.0 {
            let out = d(1.0, 0.0, 0.0);
            for (part, way) in [("UpperArm", d(0.24, -0.88, 0.34)), ("LowerArm", d(-0.30, -0.06, 0.95)), ("Hand", d(-0.12, -0.16, 0.95))] {
                if let Some(n) = bone(&format!("{side}{part}")) {
                    let was = l[n];
                    set(l, n, tipped * Quat::from_rotation_arc(out, way) * turn(&still[n]));
                    l[n] = was.slerp(l[n], reins);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hearth_assets::{Channel, NodeAsset};

    fn breed() -> Breed {
        let node = |n: &str, at: Vec3, children: Vec<usize>| NodeAsset { name: n.into(), translation: at, rotation: Quat::IDENTITY, scale: Vec3::ONE, mesh: None, skin: None, light: None, children };
        let clip = |name: &str, length: f32, y: f32| AnimationAsset { name: name.into(), length, channels: vec![Channel { node: 0, property: Property::Translation, times: vec![0.0], values: vec![[0.0, y, 0.0, 1.0]], step: false }] };
        let file = ModelFile { nodes: vec![node("root", Vec3::ZERO, vec![1]), node("saddle", Vec3::new(0.0, 1.5, 0.1), vec![])], roots: vec![0], animations: vec![clip("Idle_Loop", 2.0, 0.0), clip("Walk_Loop", 1.0, 0.0), clip("Trot_Loop", 0.7, 0.0), clip("Gallop_Loop", 0.5, 0.2), clip("Jump", 0.8, 0.5)], ..Default::default() };
        let clips = file.animations.iter().enumerate().map(|(i, a)| (a.name.clone(), i)).collect();
        // (a model's up is Y; the world's is Z)
        Breed { name: "horse".into(), file, clips, gaits: vec![(1, 1.75), (2, 3.7), (3, 10.5)], swim: None, fly: None, glide: None, waterline: 0.0, fish: false, pieces: Vec::new(), coats: Vec::new(), saddle: Some(1), upright: Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2) }
    }

    #[test]
    fn it_goes_in_the_gait_its_speed_asks_for_and_jumps_once() {
        let b = breed();
        let mut c = Creature::new(&b, Vec3::new(5.0, 2.0, 1.0), 0.0, 0);
        let mut at = |c: &mut Creature, v: f32| { c.speed = v; for _ in 0..40 { c.step(&b, 1.0 / 60.0) } c.clip };
        assert_eq!((at(&mut c, 0.0), at(&mut c, 1.6), at(&mut c, 4.2), at(&mut c, 11.0), at(&mut c, 0.0)), (0, 1, 2, 3, 0));
        // between two gaits it doesn't dither
        let first = at(&mut c, 2.5);
        assert!((0..30).all(|k| at(&mut c, 2.5 + 0.1 * (k as f32).sin()) == first));
        assert!(c.once(&b, "Jump") && c.clip == 4);
        for _ in 0..90 { c.step(&b, 1.0 / 60.0) }
        assert!(c.clip != 4 && !c.once(&b, "Fly"));
        c.speed = 0.0;
        for _ in 0..60 { c.step(&b, 1.0 / 60.0) }
        let (s, lean) = c.saddle(&b).unwrap();
        assert!((s - Vec3::new(5.1, 2.0, 2.5)).length() < 1e-3 && lean.abs() < 1e-3, "the saddle is on its back, ahead of its middle: {s} {lean}");
        // uphill its nose is up, and its back tips the rider back
        c.pitch = 0.3;
        assert!((c.saddle(&b).unwrap().1 + 0.3).abs() < 1e-3, "{}", c.saddle(&b).unwrap().1);
    }

    #[test]
    fn a_rider_sits_astride_with_hands_forward() {
        let node = |n: &str, at: Vec3, children: Vec<usize>| NodeAsset { name: n.into(), translation: at, rotation: Quat::IDENTITY, scale: Vec3::ONE, mesh: None, skin: None, light: None, children };
        let names = ["hips", "leftUpperLeg", "leftLowerLeg", "leftFoot", "rightUpperLeg", "rightLowerLeg", "rightFoot", "leftUpperArm", "leftLowerArm", "leftHand"];
        let file = ModelFile {
            nodes: vec![node("h", Vec3::new(0.0, 0.9, 0.0), vec![1, 4, 7]), node("lu", Vec3::new(0.09, -0.05, 0.0), vec![2]), node("ll", Vec3::new(0.0, -0.4, 0.0), vec![3]), node("lf", Vec3::new(0.0, -0.4, 0.0), vec![]), node("ru", Vec3::new(-0.09, -0.05, 0.0), vec![5]), node("rl", Vec3::new(0.0, -0.4, 0.0), vec![6]), node("rf", Vec3::new(0.0, -0.4, 0.0), vec![]), node("la", Vec3::new(0.15, 0.5, 0.0), vec![8]), node("lb", Vec3::new(0.25, 0.0, 0.0), vec![9]), node("lh", Vec3::new(0.23, 0.0, 0.0), vec![])],
            roots: vec![0],
            humanoid: names.iter().enumerate().map(|(i, n)| (n.to_string(), i)).collect(),
            ..Default::default()
        };
        let rest = vec![Quat::IDENTITY; 10];
        let mut l = rest.clone();
        seat(&file, &rest, &mut l, 0.0, 1.0);
        let w = crate::vrm::world_matrices(&file, &l);
        let at = |n: usize| w[n].w_axis.truncate();
        assert!(at(2).x > 0.22 && at(5).x < -0.22 && at(2).z > 0.15, "knees out and forward: {} {}", at(2), at(5));
        assert!(at(3).y < at(2).y - 0.3 && (at(3).x - at(6).x) > 0.5, "feet down either side");
        assert!(at(9).z > 0.2 && at(9).y > 0.9 && at(9).x < 0.35, "a hand on the reins: {}", at(9));
    }
}
