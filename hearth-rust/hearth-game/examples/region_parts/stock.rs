//! The buildings made in Blender (hearth-workspace `anime-game/assets/2026-12-24-blender-buildings`): each a `.bld` at three
//! levels, dressed in the same surfaces as the ones the engine makes, drawn as copies of one mesh. A town takes its houses from
//! its land's set; where a set has none, the engine's own stand as before.

use super::{append, home::{flipped, Tints}, Built};
use glam::{Mat4, Vec3};
use hearth_game::town::{Building, Surface};
use hearth_render::{Instanced, Material, MeshData, Renderer, Vertex};
use std::collections::HashMap;
use std::path::Path;

/// Out to where each level's drawn (metres): near, middle, and the far one from there on.
const REACH: [f32; 2] = [45.0, 240.0];
const FAR: f32 = 9000.0;
/// A palace is seen from much farther.
const GREAT: [f32; 2] = [190.0, 1100.0];

#[derive(Default)]
pub struct Made {
    pub name: String,
    pub kind: String,
    pub wide: f32,
    pub deep: f32,
    /// Its lanterns' flames.
    pub lamps: Vec<Vec3>,
    /// Its open fires: where, how wide and how tall.
    pub fires: Vec<(Vec3, f32, f32)>,
    /// Water pouring off it: the lip's two ends and where its middle lands.
    pub falls: Vec<[Vec3; 3]>,
    /// The same, but running down a slope.
    pub chutes: Vec<[Vec3; 3]>,
    /// Where one stands to go in, and (indoors) its fires.
    pub doors: Vec<Vec3>,
    pub smoke: Vec<Vec3>,
    /// Indoors: where somebody lives or works: the place, which way they face (degrees, 0 to the front door), their trade.
    pub folk: Vec<(Vec3, f32, String)>,
    pub helm: Option<Vec3>,
    /// A ship's outline at the water, an airship's propellers, a docking tower's berth.
    pub hull: Vec<Vec3>,
    pub propellers: Vec<Vec3>,
    pub berth: Option<Vec3>,
    pub levels: Vec<Building>,
}

#[derive(Default)]
pub struct Stock {
    pub made: Vec<Made>,
}

/// One surface of one building at one fineness, and where all its copies stand.
pub struct Copies {
    pub drawn: Instanced,
    feet: std::sync::Arc<Vec<Vec3>>,
}

impl Copies {
    /// Whether any copy could be drawn from within `slack` metres of `eye`: the rest needn't be asked about at all.
    pub fn near(&self, eye: Vec3, slack: f32) -> bool {
        let (from, to) = (self.drawn.min_distance - slack, self.drawn.max_distance + slack);
        self.feet.iter().any(|p| { let d = p.distance(eye); d >= from && d <= to })
    }
}

/// A building of the stock's, standing somewhere.
#[derive(Clone, Copy)]
pub struct Stood {
    pub made: usize,
    pub at: Mat4,
    pub tints: Tints,
    /// Its own number: the rooms behind its door come from it.
    pub seed: u64,
}

impl Stood {
    /// One of the stock's, in its own colours. The same place in the world always has the same.
    pub fn new(made: usize, at: Mat4, shutter: [f32; 3], awning: [f32; 3]) -> Stood {
        let seed = ((at.w_axis.x * 4.0) as i64 as u64).wrapping_mul(0x9E37_79B9) ^ ((at.w_axis.y * 4.0) as i64 as u64).wrapping_mul(0x85EB_CA6B);
        Stood { made, at, tints: Tints::of(seed, shutter, awning), seed }
    }
}

/// Where the Blender buildings are kept: `buildings` beside the region, or BUILDINGS.
pub fn shelf(path: &Path) -> Option<std::path::PathBuf> {
    std::env::var("BUILDINGS").map(std::path::PathBuf::from).ok().or_else(|| {
        let near = path.parent().unwrap_or(std::path::Path::new("."));
        [near.join("buildings"), near.join("../buildings"), "all/buildings".into()].into_iter().find(|p| p.is_dir())
    })
}

/// The water pouring off the buildings that stand here, a mesh for each height it falls (metres): a broad sheet behind and
/// strands in front of it, springing clear of the lip.
pub fn falls(stock: &Stock, stood: &[Stood]) -> Vec<(f32, MeshData)> {
    let mut out: Vec<(f32, MeshData)> = Vec::new();
    for s in stood {
        let made = &stock.made[s.made];
        for (f, runs) in made.falls.iter().map(|f| (f, false)).chain(made.chutes.iter().map(|f| (f, true))) {
            let [a, b, foot] = f.map(|p| s.at.transform_point3(p));
            let (mid, along) = ((a + b) * 0.5, b - a);
            let (tall, wide) = ((mid.z - foot.z).max(0.2), along.length() * 0.5);
            let side = along.normalize_or(Vec3::X);
            let way = (foot - mid).with_z(0.0);
            let step = [1.0, 2.0, 4.0, 7.0, 11.0, 16.0, 24.0, 36.0].into_iter().min_by(|x: &f32, y: &f32| (x - tall).abs().total_cmp(&(y - tall).abs())).unwrap();
            if !out.iter().any(|o| o.0 == step) {
                out.push((step, MeshData::default()));
            }
            let m = &mut out.iter_mut().find(|o| o.0 == step).unwrap().1;
            let strands = 1 + (wide * 2.0 / 1.4).ceil().clamp(2.0, 14.0) as u32;
            for k in 0..strands {
                let own = |n: f32| ((k as f32 * 12.9 + n * 78.2 + a.x * 0.7 + a.y * 1.3).sin() * 43758.5).fract().abs();
                let (at, half, clear) = if k == 0 { (0.0, wide, 0.0) } else {
                    let e = (k as f32 - 0.5) / (strands - 1) as f32 * 2.0 - 1.0;
                    (e * wide * 0.92, wide * (0.9 + own(1.0)) / (strands - 1) as f32, 0.08 + 0.12 * own(2.0))
                };
                let base = m.vertices.len() as u32;
                let rows = if runs { 12 } else { (tall / 0.9).ceil().clamp(5.0, 26.0) as u32 };
                const ACROSS: u32 = 4;
                for j in 0..=rows {
                    // (over the lip from a little way in, then down faster and faster)
                    let t = j as f32 / rows as f32;
                    let (reach, down) = if runs { (t, tall * t) } else { ((t * 1.8).min(1.0).powf(0.55) * (1.0 + clear) - 0.10, tall * (t - 0.04).max(0.0).powf(1.35) / 0.96f32.powf(1.35)) };
                    let c = mid + way * reach + side * at * (1.0 + 0.10 * t) + Vec3::Z * (0.16 + clear * 0.4 - down);
                    for i in 0..=ACROSS {
                        let f = i as f32 / ACROSS as f32 * 2.0 - 1.0;
                        let p = c + side * f * half * (1.0 + 0.15 * t);
                        let n = (way.normalize_or(Vec3::NEG_Y) + Vec3::Z * 0.4).normalize();
                        m.vertices.push(Vertex { pos: p.into(), normal: n.into(), uv: [down + t * way.length() * 0.3, hearth_render::looks::falls_uv(f, k)] });
                        if j > 0 && i > 0 {
                            let (q, w) = (base + (j - 1) * (ACROSS + 1) + i - 1, base + j * (ACROSS + 1) + i - 1);
                            m.indices.extend([q, w, w + 1, q, w + 1, q + 1]);
                        }
                    }
                }
            }
        }
    }
    out
}

impl Stock {
    /// Another's buildings after its own, and where each of them stands.
    pub fn join(&mut self, other: Stock, stood: Vec<Stood>) -> Vec<Stood> {
        let n = self.made.len();
        self.made.extend(other.made);
        stood.into_iter().map(|s| Stood { made: s.made + n, ..s }).collect()
    }
}

fn read(path: &Path) -> Result<(serde_json::Value, Building), String> {
    // (the kit lays a beam's length up the picture, the painted grain runs across it: turned here. The rooms' maker turns its own)
    let turned = !path.file_name().is_some_and(|n| n.to_string_lossy().contains("room-"));
    let b = std::fs::read(path).map_err(|e| e.to_string())?;
    let four = |at: usize| b.get(at..at + 4).map(|q| [q[0], q[1], q[2], q[3]]).ok_or("it's cut short");
    if four(0)? != *b"BLD1" {
        return Err("not a building".into());
    }
    let head = u32::from_le_bytes(four(4)?) as usize;
    let about: serde_json::Value = serde_json::from_slice(b.get(8..8 + head).ok_or("it's cut short")?).map_err(|e| e.to_string())?;
    let mut at = 8 + head;
    let mut parts = Vec::new();
    for p in about["parts"].as_array().ok_or("no parts")? {
        let surf = Surface::ALL.into_iter().find(|s| Some(format!("{s:?}").as_str()) == p[0].as_str()).ok_or_else(|| format!("no surface {}", p[0]))?;
        let (nv, nt) = (p[1].as_u64().unwrap_or(0) as usize, p[2].as_u64().unwrap_or(0) as usize);
        let body = b.get(at..at + nv * 32 + nt * 12).ok_or("it's cut short")?;
        let f = |i: usize| f32::from_le_bytes([body[i], body[i + 1], body[i + 2], body[i + 3]]);
        let vertices = (0..nv).map(|v| { let o = v * 32; Vertex { pos: [f(o), f(o + 4), f(o + 8)], normal: [f(o + 12), f(o + 16), f(o + 20)], uv: if turned && surf == Surface::Timber { [f(o + 28), f(o + 24)] } else { [f(o + 24), f(o + 28)] } } }).collect();
        let indices: Vec<u32> = body[nv * 32..].chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        if indices.iter().any(|i| *i as usize >= nv) {
            return Err("a corner it hasn't got".into());
        }
        parts.push((surf, MeshData { vertices, indices, ..Default::default() }));
        at += nv * 32 + nt * 12;
    }
    Ok((about, Building { parts }))
}

impl Stock {
    /// Every building of these sets in a folder; one that can't be read is left out and said.
    pub fn open(dir: &Path, sets: &[&str]) -> Stock {
        let mut names: Vec<String> = std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| Some(e.file_name().to_str()?.strip_suffix(".bld")?.to_string())).filter(|n| !n.ends_with("-mid") && !n.ends_with("-far") && sets.iter().any(|s| n.starts_with(&format!("{s}-")))).collect();
        names.sort();
        let mut made = Vec::new();
        for name in names {
            let all: Result<Vec<_>, String> = ["", "-mid", "-far"].iter().map(|t| (t, dir.join(format!("{name}{t}.bld")))).filter(|(t, p)| t.is_empty() || !name.contains("room-") && p.exists()).map(|(_, p)| read(&p)).collect();
            match all {
                Ok(mut l) => {
                    let about = l[0].0.clone();
                    let n = |k: &str, or: f32| about[k].as_f64().map(|v| v as f32).filter(|v| *v > 0.5).unwrap_or(or);
                    let kind = if name.starts_with("palace-") { "palace" } else if name.starts_with("great-") { name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '-') } else { name.split('-').nth(1).unwrap_or_default() }.to_string();
                    let spots = |k: &str| -> Vec<Vec3> { about[k].as_array().into_iter().flatten().filter_map(|p| { let n = |k: usize| p[k].as_f64().map(|v| v as f32); Some(Vec3::new(n(0)?, n(1)?, n(2)?)) }).collect() };
                    let threes = |k: &str| spots(k).chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
                    // (near by, flames burn; farther off their shapes do)
                    let fires = if kind.ends_with("room") { Vec::new() } else { l[0].1.parts.iter_mut().filter(|p| p.0 == Surface::LitGlass).flat_map(|p| hearth_game::town::take_flames(&mut p.1)).collect() };
                    made.push(Made { fires, falls: threes("falls"), chutes: threes("chutes"), lamps: spots("lamps"), doors: spots("doors"), smoke: spots("smoke"), helm: spots("helm").first().copied(), hull: spots("hull"), propellers: spots("propellers"), berth: spots("berth").first().copied(), folk: about["folk"].as_array().into_iter().flatten().filter_map(|p| { let n = |k: usize| p[k].as_f64().map(|v| v as f32); Some((Vec3::new(n(0)?, n(1)?, n(2)?), n(3).unwrap_or(0.0), p[4].as_str().unwrap_or_default().to_string())) }).collect(), kind, wide: n("width", 8.0), deep: n("depth", 10.0), levels: l.into_iter().map(|q| q.1).collect(), name });
                }
                Err(e) => eprintln!("the building {name} was left out: {e}"),
            }
        }
        // each house a second time, the other way round
        let twins: Vec<Made> = made.iter().filter(|m| matches!(m.kind.as_str(), "house" | "cottage") && m.levels.len() == 3).map(|m| {
            let turn = |v: &Vec<Vec3>| v.iter().map(|p| Vec3::new(-p.x, p.y, p.z)).collect();
            Made { name: format!("{}-turned", m.name), kind: m.kind.clone(), wide: m.wide, deep: m.deep, lamps: turn(&m.lamps), falls: Vec::new(), chutes: Vec::new(), fires: m.fires.iter().map(|f| (Vec3::new(-f.0.x, f.0.y, f.0.z), f.1, f.2)).collect(), doors: turn(&m.doors), smoke: turn(&m.smoke), folk: Vec::new(), helm: None, hull: Vec::new(), propellers: Vec::new(), berth: None, levels: m.levels.iter().map(|b| Building { parts: b.parts.iter().map(|(s, q)| (*s, flipped(q))).collect() }).collect() }
        }).collect();
        made.extend(twins);
        Stock { made }
    }

    /// The rooms in these sets, taken out of the buildings that stand in the streets.
    pub fn take_rooms(&mut self) -> Vec<Made> {
        let (rooms, rest) = std::mem::take(&mut self.made).into_iter().partition(|m| m.kind.ends_with("room"));
        self.made = rest;
        rooms
    }

    /// One of a kind, by its size: among the few nearest in width, `pick` says which. None when the sets have none.
    pub fn fit(&self, kind: &str, wide: f32, pick: usize) -> Option<usize> {
        let mut of: Vec<usize> = (0..self.made.len()).filter(|i| self.made[*i].kind == kind).collect();
        of.sort_by(|a, b| (self.made[*a].wide - wide).abs().total_cmp(&(self.made[*b].wide - wide).abs()));
        // (houses stretch to their plot by a tenth at most)
        let near = of.iter().filter(|i| (self.made[**i].wide / wide - 1.0).abs() < 0.10).count().max(3).min(of.len());
        (near > 0).then(|| of[pick % near])
    }

    /// Any of a kind.
    pub fn any(&self, kind: &str, pick: usize) -> Option<usize> {
        let of: Vec<usize> = (0..self.made.len()).filter(|i| self.made[*i].kind == kind).collect();
        (!of.is_empty()).then(|| of[pick % of.len()])
    }

    /// Stretched to stand on a plot this wide and deep.
    pub fn to_plot(&self, made: usize, wide: f32, deep: f32) -> Mat4 {
        let m = &self.made[made];
        let (x, y) = ((wide / m.wide).clamp(0.88, 1.12), (deep / m.deep).clamp(0.85, 1.12));
        Mat4::from_scale(Vec3::new(x, y, (x * 0.6 + 0.4).clamp(0.95, 1.05)))
    }

    /// What's solid of them: their middle level's, moved into place.
    pub fn hard(&self, stood: &[Stood]) -> Built {
        let mut b = Built::default();
        for s in stood {
            for (surf, m) in &self.made[s.made].levels.get(1).unwrap_or(&self.made[s.made].levels[0]).parts {
                append(b.parts.entry(*surf).or_default(), m, s.at);
            }
        }
        b
    }

    /// Put on the graphics card: every kind once, drawn wherever it stands.
    pub fn show(&self, r: &mut Renderer, stood: &[Stood], mats: &HashMap<Surface, Material>) -> Vec<Copies> {
        let mut out = Vec::new();
        let mut by: HashMap<usize, Vec<&Stood>> = HashMap::new();
        for s in stood {
            by.entry(s.made).or_default().push(s);
        }
        let (mut tris, mut draws) = ([0usize; 3], 0);
        let mut by: Vec<_> = by.into_iter().collect();
        by.sort_by_key(|k| k.0);
        for (i, stood) in by {
            // (each copy carries its own colour for the surfaces that take one, and where it stands is what says how fine it's
            // drawn: instancing.wgsl and shader.wgsl know it by the last corner)
            let colored = |slot: Option<usize>| -> Vec<Mat4> {
                stood.iter().map(|s| {
                    let c = slot.map_or([1.0; 3], |k| s.tints.0[k]);
                    let mut m = s.at;
                    (m.x_axis.w, m.y_axis.w, m.z_axis.w, m.w_axis.w) = (c[0], c[1], c[2], -1.0);
                    m
                }).collect()
            };
            let mut sets: HashMap<Option<usize>, hearth_render::InstancesId> = HashMap::new();
            let feet: std::sync::Arc<Vec<Vec3>> = std::sync::Arc::new(stood.iter().map(|s| s.at.w_axis.truncate()).collect());
            for (lv, b) in self.made[i].levels.iter().enumerate() {
                let (from, to) = { let e = if matches!(self.made[i].kind.as_str(), "palace" | "ship" | "airship" | "airdock" | "propeller") { GREAT } else { REACH }; [(0.0, e[0]), (e[0], e[1]), (e[1], FAR)][lv] };
                for (surf, m) in &b.parts {
                    if m.indices.is_empty() {
                        continue;
                    }
                    let slot = Tints::slot(*surf);
                    let set = match sets.get(&slot) {
                        Some(s) => *s,
                        None => { let Ok(s) = r.add_instances(&colored(slot)) else { continue }; sets.insert(slot, s); s }
                    };
                    let (Some(mat), Ok(mesh)) = (mats.get(surf), r.add_mesh(m)) else { continue };
                    let material = if matches!(slot, Some(4 | 5)) { Material { color: [1.0; 4], ..*mat } } else { *mat };
                    tris[lv] += m.indices.len() / 3 * stood.len();
                    draws += 1;
                    out.push(Copies { drawn: Instanced { mesh, material, set, max_distance: to, min_distance: from, crowd: None }, feet: feet.clone() });
                }
            }
        }
        eprintln!("from Blender: {} buildings of {} kinds, {tris:?} triangles near, middle and far, {draws} draws", stood.len(), self.made.len());
        out
    }
}
