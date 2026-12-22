//! A lifelike human body to dress: MakeHuman's base mesh, shapes and bone weights (all CC0, read from its `data`
//! folder), shaped by named sliders, posed, and smoothed to a finer surface. Every body is an adult: only the grown-up
//! shapes are ever read.
//!
//! Everything here is in metres, Y up, facing +Z, feet on the ground.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use glam::{Affine3A, Mat4, Quat, Vec2, Vec3};
use hearth_render::{MeshData, Vertex};

/// Decimetres (MakeHuman's unit) to metres.
const SCALE: f32 = 0.1;

#[derive(Clone, Debug)]
pub struct Bone {
    pub name: String,
    pub parent: Option<usize>,
    pub head: Vec3,
    pub tail: Vec3,
}

/// The base mesh as read, being shaped: its helper shapes (eyes, lashes, where the joints are) included.
#[derive(Clone)]
pub struct Human {
    data: PathBuf,
    pub points: Vec<Vec3>,
    pub uvs: Vec<Vec2>,
    /// Quads: (group, corner points, corner picture coordinates).
    pub faces: Vec<(u16, [u32; 4], [u32; 4])>,
    pub groups: Vec<String>,
    /// For each point: up to four bones and how much each moves it.
    pub weights: Vec<([u8; 4], [f32; 4])>,
    joints: Vec<(String, String, Option<String>, Vec<usize>, Vec<usize>)>,
    pub bones: Vec<Bone>,
}

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

impl Human {
    /// Reads the base mesh, its skeleton and weights from MakeHuman's `data` folder.
    pub fn load(data: &Path) -> Result<Human, String> {
        let obj = read(&data.join("3dobjs/base.obj"))?;
        let (mut points, mut uvs, mut faces, mut groups) = (Vec::new(), Vec::new(), Vec::new(), Vec::<String>::new());
        let mut group = 0u16;
        for line in obj.lines() {
            let mut w = line.split_ascii_whitespace();
            match w.next() {
                Some("v") => {
                    let p: Vec<f32> = w.filter_map(|x| x.parse().ok()).collect();
                    points.push(Vec3::new(p[0], p[1], p[2]) * SCALE);
                }
                Some("vt") => {
                    let p: Vec<f32> = w.filter_map(|x| x.parse().ok()).collect();
                    uvs.push(Vec2::new(p[0], 1.0 - p[1]));
                }
                Some("g") => {
                    let name = w.next().unwrap_or("").to_string();
                    group = groups.iter().position(|g| *g == name).unwrap_or_else(|| {
                        groups.push(name);
                        groups.len() - 1
                    }) as u16;
                }
                Some("f") => {
                    let c: Vec<(u32, u32)> = w
                        .map(|c| {
                            let mut b = c.split('/');
                            let v: u32 = b.next().and_then(|x| x.parse().ok()).unwrap_or(1);
                            let t: u32 = b.next().and_then(|x| x.parse().ok()).unwrap_or(1);
                            (v - 1, t - 1)
                        })
                        .collect();
                    if c.len() >= 3 {
                        let l = *c.get(3).unwrap_or(&c[2]);
                        faces.push((group, [c[0].0, c[1].0, c[2].0, l.0], [c[0].1, c[1].1, c[2].1, l.1]));
                    }
                }
                _ => {}
            }
        }
        let rig: serde_json::Value = serde_json::from_str(&read(&data.join("rigs/default.mhskel"))?).map_err(|e| e.to_string())?;
        let list = |key: &serde_json::Value| -> Vec<usize> {
            rig["joints"][key.as_str().unwrap_or("")].as_array().map(|a| a.iter().filter_map(|x| x.as_u64().map(|x| x as usize)).collect()).unwrap_or_default()
        };
        let empty = serde_json::Map::new();
        let raw = rig["bones"].as_object().unwrap_or(&empty);
        // parents first
        let mut order: Vec<String> = Vec::new();
        while order.len() < raw.len() {
            let before = order.len();
            for (name, b) in raw {
                if !order.contains(name) && b["parent"].as_str().is_none_or(|p| order.iter().any(|o| o == p)) {
                    order.push(name.clone());
                }
            }
            if order.len() == before {
                return Err("the skeleton's bones go round in a circle".into());
            }
        }
        let joints = order.iter().map(|n| (n.clone(), n.clone(), raw[n]["parent"].as_str().map(str::to_string), list(&raw[n]["head"]), list(&raw[n]["tail"]))).collect::<Vec<_>>();
        let file: serde_json::Value = serde_json::from_str(&read(&data.join("rigs/default_weights.mhw"))?).map_err(|e| e.to_string())?;
        let mut all: Vec<Vec<(u8, f32)>> = vec![Vec::new(); points.len()];
        if let Some(w) = file["weights"].as_object() {
            for (bone, pairs) in w {
                let Some(k) = order.iter().position(|o| o == bone) else { continue };
                for p in pairs.as_array().into_iter().flatten() {
                    if let (Some(v), Some(x)) = (p[0].as_u64(), p[1].as_f64()) {
                        if let Some(l) = all.get_mut(v as usize) {
                            l.push((k as u8, x as f32));
                        }
                    }
                }
            }
        }
        let weights = all.into_iter().map(best_four).collect();
        let mut h = Human { data: data.to_path_buf(), points, uvs, faces, groups, weights, joints, bones: Vec::new() };
        h.find_bones();
        Ok(h)
    }

    /// Mixes in one of MakeHuman's shapes (a `.target` under `data/targets`, without the ending). Shapes of babies,
    /// children and genitals are never read.
    pub fn shape(&mut self, name: &str, amount: f32) -> Result<(), String> {
        let low = name.to_ascii_lowercase();
        if low.contains("baby") || low.contains("child") || low.contains("genital") {
            return Err(format!("{name}: only adult body shapes"));
        }
        for (v, d) in self.target(name)? {
            self.points[v] += d * amount;
        }
        Ok(())
    }

    /// The same shape on both sides (`l-` and `r-` files).
    pub fn shape_both(&mut self, folder: &str, name: &str, amount: f32) -> Result<(), String> {
        self.shape(&format!("{folder}/l-{name}"), amount)?;
        self.shape(&format!("{folder}/r-{name}"), amount)
    }

    /// How far a shape moves each point it touches (metres).
    pub fn target(&self, name: &str) -> Result<Vec<(usize, Vec3)>, String> {
        let text = read(&self.data.join("targets").join(format!("{name}.target")))?;
        Ok(text
            .lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| {
                let mut w = l.split_ascii_whitespace();
                let v: usize = w.next()?.parse().ok()?;
                let d: Vec<f32> = w.filter_map(|x| x.parse().ok()).collect();
                (d.len() == 3 && v < self.points.len()).then(|| (v, Vec3::new(d[0], d[1], d[2]) * SCALE))
            })
            .collect())
    }

    /// The bones where the body's own joints are now (call after shaping).
    pub fn find_bones(&mut self) {
        let mid = |l: &[usize]| if l.is_empty() { Vec3::ZERO } else { l.iter().map(|&i| self.points[i]).sum::<Vec3>() / l.len() as f32 };
        self.bones = self
            .joints
            .iter()
            .map(|(name, _, parent, head, tail)| Bone { name: name.clone(), parent: parent.as_ref().and_then(|p| self.joints.iter().position(|j| j.0 == *p)), head: mid(head), tail: mid(tail) })
            .collect();
    }

    pub fn bone(&self, name: &str) -> usize {
        self.bones.iter().position(|b| b.name == name).unwrap_or(0)
    }

    /// Puts the soles on the ground, the body over the middle.
    pub fn stand(&mut self) {
        let body = self.group("body");
        let low = self.faces.iter().filter(|f| f.0 == body).flat_map(|f| f.1).map(|v| self.points[v as usize].y).fold(f32::MAX, f32::min);
        for p in &mut self.points {
            p.y -= low;
        }
        self.find_bones();
    }

    pub fn group(&self, name: &str) -> u16 {
        self.groups.iter().position(|g| g == name).map(|x| x as u16).unwrap_or(u16::MAX)
    }

    /// Bends the body: each named bone turned (in the world's axes) about its head, its children along with it. The
    /// posed body is the new resting shape.
    pub fn pose(&mut self, turns: &[(&str, Quat)]) {
        let world = self.turned(turns);
        bend(&world, &mut self.points, &self.weights);
        for (b, w) in self.bones.iter_mut().zip(&world) {
            b.head = w.transform_point3(b.head);
            b.tail = w.transform_point3(b.tail);
        }
    }

    /// How each bone moves from where it is now when the named ones are turned (in the world's axes) about their heads.
    pub fn turned(&self, turns: &[(&str, Quat)]) -> Vec<Affine3A> {
        let mut world: Vec<Affine3A> = Vec::with_capacity(self.bones.len());
        for b in &self.bones {
            let own = turns.iter().find(|t| t.0 == b.name).map(|t| t.1).unwrap_or(Quat::IDENTITY);
            let turn = Affine3A::from_translation(b.head) * Affine3A::from_quat(own) * Affine3A::from_translation(-b.head);
            world.push(match b.parent {
                Some(p) => world[p] * turn,
                None => turn,
            });
        }
        world
    }

    /// Some of the mesh's quads (those `keep` says yes to) as a surface to smooth and draw.
    pub fn quads(&self, keep: impl Fn(&str, &[u32; 4]) -> bool) -> Quads {
        let mut map: HashMap<u32, u32> = HashMap::new();
        let mut q = Quads::default();
        for (g, v, t) in &self.faces {
            if !keep(&self.groups[*g as usize], v) {
                continue;
            }
            let idx = v.map(|v| {
                *map.entry(v).or_insert_with(|| {
                    q.points.push(self.points[v as usize]);
                    q.weights.push(self.weights[v as usize]);
                    q.from.push(v);
                    q.points.len() as u32 - 1
                })
            });
            q.faces.push(idx);
            q.uvs.push(t.map(|t| self.uvs.get(t as usize).copied().unwrap_or(Vec2::ZERO)));
        }
        q
    }
}

/// The one movement a point with these weights makes.
pub fn moved(world: &[Affine3A], (j, w): &crate::tailor::Weights) -> Affine3A {
    let total: f32 = w.iter().sum();
    if total <= 0.0 {
        return Affine3A::IDENTITY;
    }
    let mut m = Affine3A::ZERO;
    for k in 0..4 {
        if w[k] > 0.0 {
            let (b, x) = (&world[j[k] as usize], w[k] / total);
            m.matrix3 += b.matrix3 * x;
            m.translation += b.translation * x;
        }
    }
    m
}

/// Moves points with their bones.
pub fn bend(world: &[Affine3A], points: &mut [Vec3], weights: &[crate::tailor::Weights]) {
    for (p, w) in points.iter_mut().zip(weights) {
        *p = moved(world, w).transform_point3(*p);
    }
}

/// Moves a finished mesh with its bones, its facing too.
pub fn bend_mesh(world: &[Affine3A], mesh: &mut MeshData, weights: &[crate::tailor::Weights]) {
    for (v, w) in mesh.vertices.iter_mut().zip(weights) {
        let m = moved(world, w);
        v.pos = m.transform_point3(v.pos.into()).into();
        v.normal = m.transform_vector3(v.normal.into()).normalize_or(v.normal.into()).into();
    }
}

/// The four strongest of a point's bones, adding up to one.
pub fn best_four(mut l: Vec<(u8, f32)>) -> ([u8; 4], [f32; 4]) {
    l.sort_by(|a, b| b.1.total_cmp(&a.1));
    l.truncate(4);
    let sum: f32 = l.iter().map(|x| x.1).sum();
    let (mut j, mut w) = ([0u8; 4], [0.0f32; 4]);
    for (k, (b, x)) in l.into_iter().enumerate() {
        j[k] = b;
        w[k] = if sum > 0.0 { x / sum } else { 0.0 };
    }
    (j, w)
}

/// A surface of quads (a triangle's last corner is written twice).
#[derive(Clone, Default)]
pub struct Quads {
    pub points: Vec<Vec3>,
    pub weights: Vec<([u8; 4], [f32; 4])>,
    /// The base mesh's point each came from (u32::MAX: made in between).
    pub from: Vec<u32>,
    pub faces: Vec<[u32; 4]>,
    pub uvs: Vec<[Vec2; 4]>,
}

fn mix_weights(list: &[(([u8; 4], [f32; 4]), f32)]) -> ([u8; 4], [f32; 4]) {
    let mut all: Vec<(u8, f32)> = Vec::with_capacity(16);
    for ((j, w), k) in list {
        for i in 0..4 {
            if w[i] > 0.0 {
                match all.iter_mut().find(|a| a.0 == j[i]) {
                    Some(a) => a.1 += w[i] * k,
                    None => all.push((j[i], w[i] * k)),
                }
            }
        }
    }
    best_four(all)
}

impl Quads {
    /// A mesh of triangles as quads with two corners together (for painting), its `flat` being picture coordinates.
    pub fn of_sheet(s: &crate::tailor::Sheet) -> Quads {
        Quads {
            points: s.points.clone(),
            weights: vec![([0; 4], [1.0, 0.0, 0.0, 0.0]); s.points.len()],
            from: vec![u32::MAX; s.points.len()],
            faces: s.tris.iter().map(|t| [t[0], t[1], t[2], t[2]]).collect(),
            uvs: s.tris.iter().map(|t| [s.flat[t[0] as usize], s.flat[t[1] as usize], s.flat[t[2] as usize], s.flat[t[2] as usize]]).collect(),
        }
    }

    /// Four times the quads, the surface rounded (Catmull-Clark); open edges stay smooth curves.
    pub fn smooth(&self) -> Quads {
        let n = self.points.len();
        let mut out = Quads { points: vec![Vec3::ZERO; n], weights: self.weights.clone(), from: self.from.clone(), ..Quads::default() };
        // the middles of the faces
        let corners = |f: &[u32; 4]| -> usize { if f[3] == f[2] { 3 } else { 4 } };
        let mut fp = Vec::with_capacity(self.faces.len());
        for f in &self.faces {
            let k = corners(f);
            let c = f[..k].iter().map(|&v| self.points[v as usize]).sum::<Vec3>() / k as f32;
            let w = mix_weights(&f[..k].iter().map(|&v| (self.weights[v as usize], 1.0 / k as f32)).collect::<Vec<_>>());
            fp.push(out.points.len() as u32);
            out.points.push(c);
            out.weights.push(w);
            out.from.push(u32::MAX);
        }
        // the edges, and the faces either side
        let mut edges: HashMap<(u32, u32), (u32, Vec<u32>)> = HashMap::new();
        for (fi, f) in self.faces.iter().enumerate() {
            let k = corners(f);
            for c in 0..k {
                let (a, b) = (f[c], f[(c + 1) % k]);
                edges.entry((a.min(b), a.max(b))).or_insert((0, Vec::new())).1.push(fi as u32);
            }
        }
        let mut keys: Vec<(u32, u32)> = edges.keys().copied().collect();
        keys.sort_unstable();
        let mut around: Vec<(Vec3, u32, Vec3, u32, Vec3, u32)> = vec![(Vec3::ZERO, 0, Vec3::ZERO, 0, Vec3::ZERO, 0); n];
        for key in keys {
            let e = edges.get_mut(&key).expect("listed");
            let (a, b) = (self.points[key.0 as usize], self.points[key.1 as usize]);
            let mid = (a + b) * 0.5;
            let open = e.1.len() != 2;
            let p = if open { mid } else { (a + b + out.points[fp[e.1[0] as usize] as usize] + out.points[fp[e.1[1] as usize] as usize]) * 0.25 };
            e.0 = out.points.len() as u32;
            out.points.push(p);
            out.weights.push(mix_weights(&[(self.weights[key.0 as usize], 0.5), (self.weights[key.1 as usize], 0.5)]));
            out.from.push(u32::MAX);
            for v in [key.0, key.1] {
                let r = &mut around[v as usize];
                r.2 += mid;
                r.3 += 1;
                if open {
                    r.4 += mid;
                    r.5 += 1;
                }
            }
        }
        for (fi, f) in self.faces.iter().enumerate() {
            for &v in &f[..corners(f)] {
                let r = &mut around[v as usize];
                r.0 += out.points[fp[fi] as usize];
                r.1 += 1;
            }
        }
        for v in 0..n {
            let (fs, fc, es, ec, bs, bc) = around[v];
            let p = self.points[v];
            out.points[v] = if bc >= 2 {
                (bs / bc as f32) * 0.5 + p * 0.5
            } else if fc >= 3 {
                let m = fc as f32;
                (fs / m + 2.0 * es / ec.max(1) as f32 + (m - 3.0) * p) / m
            } else {
                p
            };
        }
        for (fi, f) in self.faces.iter().enumerate() {
            let k = corners(f);
            let t = &self.uvs[fi];
            let mid = t[..k].iter().sum::<Vec2>() / k as f32;
            for c in 0..k {
                let (prev, next) = ((c + k - 1) % k, (c + 1) % k);
                let e = |a: u32, b: u32| edges[&(a.min(b), a.max(b))].0;
                out.faces.push([f[c], e(f[c], f[next]), fp[fi], e(f[prev], f[c])]);
                out.uvs.push([t[c], (t[c] + t[next]) * 0.5, mid, (t[prev] + t[c]) * 0.5]);
            }
        }
        out
    }

    /// Which way the surface faces at each point.
    pub fn normals(&self) -> Vec<Vec3> {
        let mut n = vec![Vec3::ZERO; self.points.len()];
        for f in &self.faces {
            let [a, b, c, d] = f.map(|v| self.points[v as usize]);
            let m = (c - a).cross(d - b);
            for &v in f {
                n[v as usize] += m;
            }
        }
        n.into_iter().map(|x| x.normalize_or(Vec3::Y)).collect()
    }

    pub fn triangles(&self) -> Vec<[u32; 3]> {
        let mut t = Vec::with_capacity(self.faces.len() * 2);
        for f in &self.faces {
            t.push([f[0], f[1], f[2]]);
            if f[3] != f[2] {
                t.push([f[0], f[2], f[3]]);
            }
        }
        t
    }

    /// Ready to draw (points split where the picture coordinates part).
    pub fn mesh(&self) -> MeshData {
        let normals = self.normals();
        let mut m = MeshData::default();
        let mut seen: HashMap<(u32, u32, u32), u32> = HashMap::new();
        for (f, t) in self.faces.iter().zip(&self.uvs) {
            let id: Vec<u32> = (0..4)
                .map(|k| {
                    let key = (f[k], t[k].x.to_bits(), t[k].y.to_bits());
                    *seen.entry(key).or_insert_with(|| {
                        let v = f[k] as usize;
                        m.vertices.push(Vertex { pos: self.points[v].into(), normal: normals[v].into(), uv: t[k].into() });
                        m.joints.push(self.weights[v].0);
                        m.weights.push(self.weights[v].1);
                        m.vertices.len() as u32 - 1
                    })
                })
                .collect();
            m.indices.extend([id[0], id[1], id[2]]);
            if f[3] != f[2] {
                m.indices.extend([id[0], id[2], id[3]]);
            }
        }
        m
    }
}

/// Our Y-up, facing +Z metres to the engine's Z-up world, facing -Y (toward a camera in front).
pub fn to_world() -> Mat4 {
    Mat4::from_cols_array(&[1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0])
}
