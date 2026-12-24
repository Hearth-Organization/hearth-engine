//! Under the ground: a labyrinth's floor to walk through, however big. Its rock and everything standing in it is made in square
//! pieces round her on other threads, there where she is and gone behind her; the dark is held off by the light she carries.

use crate::labyrinth::{self, Fixed, Floor, Made, Pictures, Placed};
use glam::{Mat4, Vec2, Vec3};
use hearth_game::terrain_cuts::GroundCuts;
use hearth_physics::{Body, Shape, ShapeKind};
use hearth_game::interiors::add_box;
use hearth_render::{Material, MaterialKind, MeshData, Object, PointLight, Renderer, Scene};
use hearth_world::{Entity, Transform, World};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

/// A piece's side (metres), and how many out from hers are made.
const PIECE: f32 = 56.0;
const OUT: i32 = 3;

type Key = (i32, i32);

struct Piece {
    placed: Placed,
    body: Entity,
}

pub struct Below {
    pub floor: Arc<Floor>,
    cuts: Arc<GroundCuts>,
    /// The digging near each piece, to ask how open a place is quickly.
    near: Mutex<HashMap<Key, Arc<GroundCuts>>>,
    pieces: HashMap<Key, Option<Piece>>,
    asked: HashSet<Key>,
    ask: Sender<Key>,
    made: Mutex<Receiver<(Key, Made)>>,
    /// Made, waiting to go on the graphics card.
    ready: Vec<(Key, Made)>,
    pictures: Pictures,
    pub changed: bool,
    chests: Vec<Chest>,
    /// Where each ladder's head and foot are.
    ladders: Vec<[Vec3; 2]>,
    /// The bridges and columns to stand on and bump into, put into the world the first time.
    solid: Option<MeshData>,
    /// The shut ways she's opened (where each is).
    opened: Vec<Vec3>,
    /// A chest: its body, its bands, its lid, the lid's bands, the gold in it.
    parts: Vec<Object>,
}

struct Chest {
    at: Vec3,
    yaw: f32,
    open: bool,
    /// Crowns in it.
    gold: u32,
}

fn key(p: Vec3) -> Key {
    ((p.x / PIECE).floor() as i32, (p.y / PIECE).floor() as i32)
}

impl Below {
    pub fn open(r: &mut Renderer, floor: Floor) -> Below {
        let cuts = Arc::new(labyrinth::dig(&floor));
        let fixed = Fixed::new(r, &floor);
        let floor = Arc::new(floor);
        let (ask, asked_of) = channel::<Key>();
        let (give, made) = channel();
        let asked_of = Arc::new(Mutex::new(asked_of));
        let (low, high) = floor.depths();
        for _ in 0..std::thread::available_parallelism().map(|n| (n.get() / 3).clamp(1, 6)).unwrap_or(2) {
            let (asked_of, give, floor, cuts, fixed) = (asked_of.clone(), give.clone(), floor.clone(), cuts.clone(), fixed.clone());
            std::thread::spawn(move || loop {
                let Ok(k) = asked_of.lock().unwrap().recv() else { return };
                let (x0, y0) = (k.0 as f32 * PIECE, k.1 as f32 * PIECE);
                let (x1, y1) = (x0 + PIECE, y0 + PIECE);
                let pad = floor.cell * 5.0;
                let near = cuts.near(Vec3::new(x0 - 45.0, y0 - 45.0, low - 60.0), Vec3::new(x1 + 45.0, y1 + 45.0, high + 60.0));
                let part = floor.piece([x0, y0, x1, y1]);
                let m = labyrinth::build(&part, &near, Some([x0 - pad, y0 - pad, low - 6.0, x1 + pad, y1 + pad, high + 6.0]), Some([x0, y0, x1, y1]), &fixed);
                if give.send((k, m)).is_err() {
                    return;
                }
            });
        }
        let mut b = Below { floor, cuts, near: Mutex::default(), pieces: HashMap::new(), asked: HashSet::new(), ask, made: Mutex::new(made), ready: Vec::new(), pictures: Pictures::new(), changed: false, chests: Vec::new(), ladders: Vec::new(), solid: None, opened: Vec::new(), parts: chest(r) };
        // the chests: each with its back to the nearest wall, richer the deeper
        b.chests = b.floor.chests.iter().enumerate().map(|(k, c)| {
            let c = Vec3::from(*c);
            let at = c.truncate().extend(b.stand(c + Vec3::Z * 0.4));
            let yaw = (0..12).map(|i| i as f32 * std::f32::consts::TAU / 12.0).max_by(|p, q| { let f = |a: f32| b.room(at + Vec3::new(a.cos(), a.sin(), 0.6) * Vec3::new(1.6, 1.6, 1.0)); f(*p).total_cmp(&f(*q)) }).unwrap_or(0.0);
            Chest { at, yaw, open: false, gold: 12 + (crate::people::rnd(k, 91) * 40.0) as u32 + (-c.z).max(0.0) as u32 / 4 }
        }).collect();
        b.solid = Some(b.floor.standing()).filter(|m| !m.indices.is_empty());
        // somewhere sound to stand: room for her, the floor level about it, and no molten rock over it
        let sound = |p: Vec3, z: f32, within: f32| {
            let f = b.stand(p);
            let q = p.truncate().extend(f);
            let hot = b.floor.lava_at().any(|(c, s)| (q.x - c.x).abs() < s.x / 2.0 + 0.5 && (q.y - c.y).abs() < s.y / 2.0 + 0.5 && f < c.z + 0.6 && f > c.z - 40.0);
            let level = [Vec3::X, -Vec3::X, Vec3::Y, -Vec3::Y].iter().all(|o| (b.stand(q + *o * 0.55 + Vec3::Z * 0.3) - f).abs() < 0.5);
            ((f - z).abs() < within && !hot && level && b.room(q + Vec3::Z * 0.9) > 0.45).then_some(q)
        };
        let ladders: Vec<[Vec3; 2]> = b.floor.climbs().filter_map(|(top, deep, wall)| {
            // the head: on over the edge, on whatever floor the ladder comes up to; the foot: about straight below it
            let side = Vec2::new(-wall.y, wall.x);
            let about = |from: f32, to: f32, n: i32| (0..=n).flat_map(move |k| [0.0f32, 0.9, -0.9, 1.8, -1.8].map(|s| (wall * (from + (to - from) * k as f32 / n as f32) + side * s).extend(0.0))).collect::<Vec<_>>();
            let head = about(1.0, 7.0, 20).into_iter().chain(about(0.0, -4.0, 12)).find_map(|o| sound(top + o + Vec3::Z * 0.6, top.z, 1.8))?;
            let low = top - Vec3::Z * (deep - 0.8);
            let foot = about(0.3, -4.5, 14).into_iter().find_map(|o| sound(low + o, low.z - 0.8, 4.0))?;
            Some([head, foot])
        }).collect();
        b.ladders = ladders;
        eprintln!("{} of {} ladders can be climbed", b.ladders.len(), b.floor.climbs().count());
        b
    }

    /// The ladder she's at: where it takes her, and whether that's up.
    pub fn ladder(&self, at: Vec3) -> Option<(Vec3, bool)> {
        self.ladders.iter().find_map(|[head, foot]| if head.distance(at) < 1.9 { Some((*foot, false)) } else if foot.distance(at) < 1.9 { Some((*head, true)) } else { None })
    }

    /// The shut chest she's standing at.
    pub fn chest(&self, at: Vec3) -> Option<usize> {
        self.chests.iter().position(|c| !c.open && c.at.distance(at) < 2.2)
    }

    /// Opens it: what was in it.
    pub fn unlock(&mut self, k: usize) -> u32 {
        self.changed = true;
        self.chests[k].open = true;
        std::mem::take(&mut self.chests[k].gold)
    }

    /// How far `p` is from the rock (metres; below 0 inside it).
    pub fn room(&self, p: Vec3) -> f32 {
        let k = key(p);
        let near = self.near.lock().unwrap().entry(k).or_insert_with(|| {
            let lo = Vec3::new(k.0 as f32 * PIECE, k.1 as f32 * PIECE, -1e5);
            Arc::new(self.cuts.near(lo - Vec3::new(20.0, 20.0, 0.0), Vec3::new(lo.x + PIECE + 20.0, lo.y + PIECE + 20.0, 1e5)))
        }).clone();
        near.field_at(&|_, _| 0.0, p)
    }

    /// The floor under `q` (looked for from a little above it down).
    pub fn stand(&self, q: Vec3) -> f32 {
        let mut p = q + Vec3::Z * 0.9;
        // (in the rock: up out of it first)
        for _ in 0..16 {
            if self.room(p) > 0.02 {
                break;
            }
            p.z += 0.25;
        }
        for _ in 0..140 {
            let f = self.room(p);
            if f < 0.02 || p.z < q.z - 60.0 {
                break;
            }
            p.z -= (f * 0.7).clamp(0.02, 3.0);
        }
        p.z
    }

    /// The water's top over `q`, if there's a pool there.
    pub fn water(&self, q: Vec3) -> Option<f32> {
        self.floor.pools_at().find(|(c, s)| (q.x - c.x).abs() < s.x / 2.0 && (q.y - c.y).abs() < s.y / 2.0 && c.z > q.z - 3.0 && c.z < q.z + 8.0).map(|(c, _)| c.z)
    }

    pub fn molten(&self, q: Vec3) -> bool {
        self.floor.lava_at().any(|(c, s)| (q.x - c.x).abs() < s.x / 2.0 && (q.y - c.y).abs() < s.y / 2.0 && (c.z - q.z).abs() < 2.5)
    }

    fn wants(&self, at: Vec3) -> Vec<Key> {
        let (cx, cy) = key(at);
        let mut v: Vec<Key> = (-OUT..=OUT).flat_map(|j| (-OUT..=OUT).map(move |i| (cx + i, cy + j))).filter(|k| (k.0 - cx).pow(2) + (k.1 - cy).pow(2) <= OUT * OUT + 1).collect();
        v.sort_by_key(|k| (k.0 - cx).pow(2) + (k.1 - cy).pow(2));
        v
    }

    /// Asks for the pieces round her and lets go of those far behind; one that's come goes on the graphics card (all of them,
    /// waited for, at the start).
    pub fn follow(&mut self, w: &mut World, r: &mut Renderer, at: Vec3, all: bool) {
        // (never without a floor under her: where there's none made yet, it's waited for)
        let all = all || !self.pieces.contains_key(&key(at));
        if let Some(m) = self.solid.take() {
            let e = w.spawn_named("bridges and columns", Transform::default());
            w.insert(e, Body::Fixed);
            w.insert(e, Shape::new(ShapeKind::Mesh { vertices: m.vertices.iter().map(|v| Vec3::from(v.pos)).collect(), triangles: m.indices.chunks(3).map(|t| [t[0], t[1], t[2]]).collect() }));
        }
        for k in self.wants(at) {
            if !self.pieces.contains_key(&k) && self.asked.insert(k) {
                let _ = self.ask.send(k);
            }
        }
        let (cx, cy) = key(at);
        let far: Vec<Key> = self.pieces.keys().copied().filter(|k| (k.0 - cx).abs().max((k.1 - cy).abs()) > OUT + 1).collect();
        for k in far {
            if let Some(Some(p)) = self.pieces.remove(&k) {
                w.despawn(p.body);
                for m in p.placed.meshes {
                    r.remove_mesh(m);
                }
                self.changed = true;
            }
        }
        loop {
            if all && !self.asked.is_empty() && self.ready.is_empty() {
                if let Ok(m) = self.made.lock().unwrap().recv() {
                    self.ready.push(m);
                }
            }
            while let Ok(m) = self.made.lock().unwrap().try_recv() {
                self.ready.push(m);
            }
            let Some((k, m)) = self.ready.pop() else { break };
            self.asked.remove(&k);
            if m.rock.1.is_empty() {
                self.pieces.insert(k, None);
            } else {
                let e = w.spawn_named("the rock", Transform::default());
                w.insert(e, Body::Fixed);
                w.insert(e, Shape::new(ShapeKind::Mesh { vertices: m.rock.0.clone(), triangles: m.rock.1.clone() }));
                let placed = m.place(r, &mut self.pictures);
                self.pieces.insert(k, Some(Piece { placed, body: e }));
                self.changed = true;
            }
            if !all {
                break;
            }
        }
    }

    /// Everything of the pieces round her, into the scene (its own things kept: the first `things`).
    pub fn show(&mut self, scene: &mut Scene, things: usize, at: Vec3) {
        self.changed = false;
        scene.objects.truncate(things);
        scene.lights.clear();
        for p in self.pieces.values().flatten() {
            scene.objects.extend(p.placed.objects.iter().cloned());
            scene.lights.extend(p.placed.lights.iter().cloned());
            for (c, objects, lights) in &p.placed.rooms {
                if c.distance(at) < 30.0 {
                    scene.objects.extend(objects.iter().cloned());
                    scene.lights.extend(lights.iter().cloned());
                }
            }
        }
        for c in self.chests.iter().filter(|c| c.at.distance(at) < 70.0) {
            let place = Mat4::from_translation(c.at) * Mat4::from_rotation_z(c.yaw);
            // (the lid turns about its back edge)
            let lid = place * Mat4::from_translation(Vec3::new(-0.27, 0.0, 0.46)) * Mat4::from_rotation_y(if c.open { -1.75 } else { 0.0 });
            for (i, o) in self.parts.iter().enumerate().filter(|(i, _)| *i < 4 || c.open) {
                scene.objects.push(Object { transform: if (2..4).contains(&i) { lid } else { place }, ..o.clone() });
            }
        }
        // (a flame close to rock lights it, it doesn't burn it white)
        for l in scene.lights.iter_mut().filter(|l| l.spot.is_none() && l.along == Vec3::ZERO && l.size < 2.2) {
            (l.size, l.intensity) = (2.2, l.intensity * 0.62);
        }
        scene.lights.sort_by(|a, b| (a.position.distance(at) - a.range).total_cmp(&(b.position.distance(at) - b.range)));
        scene.lights.truncate(700);
    }

    /// The light that goes with her: a small cool sun over her shoulder, soft (what's beside it is lit, not burnt white).
    pub fn carried(at: Vec3, yaw: f32, t: f32) -> PointLight {
        let side = Vec3::new(yaw.sin(), -yaw.cos(), 0.0);
        let back = Vec3::new(-yaw.cos(), -yaw.sin(), 0.0);
        let p = at + side * 0.7 + back * 0.35 + Vec3::Z * (2.15 + 0.10 * (t * 1.3).sin()) + Vec3::new((t * 0.7).sin(), (t * 0.9).cos(), 0.0) * 0.12;
        PointLight { position: p, color: [0.72, 0.84, 1.0], intensity: 13.0, range: 38.0, spot: None, shadows: false, size: 4.6, along: Vec3::ZERO, across: Vec3::ZERO }
    }

    /// The way she's standing at, if she is: where it leads.
    pub fn way(&self, at: Vec3) -> Option<(&str, bool)> {
        self.floor.ways().find(|w| w.0.distance(at) < 4.5 && self.shut(w.0).is_none()).map(|w| (w.1, w.2))
    }

    /// What opens a way that's still shut.
    fn shut(&self, way: Vec3) -> Option<&str> {
        self.floor.locks().find(|l| l.0 == way && !self.opened.contains(&way)).map(|l| l.1)
    }

    /// What there is to say where she stands: a way that's shut, one to go down, or the wheel or chain that opens one.
    pub fn says(&self, at: Vec3) -> Option<String> {
        if let Some((_, up)) = self.ladder(at) {
            return Some(if up { "E: climb up".into() } else { "E: climb down".into() });
        }
        if let Some((way, what, _)) = self.floor.locks().find(|l| l.2.distance(at) < 3.5 && !self.opened.contains(&l.0)) {
            let _ = way;
            return Some(format!("E: {what}"));
        }
        let w = self.floor.ways().find(|w| w.0.distance(at) < 4.5)?;
        Some(match self.shut(w.0) {
            Some(what) => format!("It won't open. There must be a way: {what}"),
            None if w.2 => match self.floor.called(w.0) { "" => "E: go deeper".into(), c => format!("E: go down ({c})") },
            None => "E: go back up".into(),
        })
    }

    /// Turns the wheel or pulls the chain she's at, if there's one.
    pub fn turn(&mut self, at: Vec3) -> bool {
        let Some(way) = self.floor.locks().find(|l| l.2.distance(at) < 3.5 && !self.opened.contains(&l.0)).map(|l| l.0) else { return false };
        self.opened.push(way);
        true
    }

    /// Where she comes in: from `from`'s way, or the first way in.
    pub fn door(&self, from: Option<&str>) -> (Vec3, f32) {
        let ways: Vec<_> = self.floor.ways().collect();
        let w = from.and_then(|f| ways.iter().find(|w| w.1 == f)).or(ways.iter().find(|w| !w.2)).or(ways.first());
        let (at, yaw) = w.map(|w| (w.0, w.3)).unwrap_or_else(|| self.floor.first_view());
        let step = Vec2::from_angle(yaw) * 2.0;
        let q = at + step.extend(0.4);
        let q = if self.room(q + Vec3::Z) > 0.6 { q } else { at + Vec3::Z * 0.4 };
        (q.truncate().extend(self.stand(q)), yaw)
    }
}

/// A treasure chest, front to +x: its body and iron bands, its lid (about its hinge) and that one's bands, the gold inside.
fn chest(r: &mut Renderer) -> Vec<Object> {
    let (mut body, mut iron, mut lid, mut bands, mut gold) = <(MeshData, MeshData, MeshData, MeshData, MeshData)>::default();
    let b = |m: &mut MeshData, c: [f32; 3], h: [f32; 3]| add_box(m, Vec3::from(c), Vec3::X * h[0], Vec3::Y * h[1], Vec3::Z * h[2]);
    // (hollow: a floor and four sides)
    b(&mut body, [0.0, 0.0, 0.05], [0.27, 0.46, 0.05]);
    for s in [-1.0f32, 1.0] {
        b(&mut body, [0.25 * s, 0.0, 0.25], [0.025, 0.46, 0.21]);
        b(&mut body, [0.0, 0.44 * s, 0.25], [0.27, 0.025, 0.21]);
        b(&mut iron, [0.0, 0.31 * s, 0.03], [0.29, 0.04, 0.035]);
        b(&mut iron, [0.275, 0.31 * s, 0.24], [0.012, 0.04, 0.22]);
        b(&mut iron, [-0.275, 0.31 * s, 0.24], [0.012, 0.04, 0.22]);
    }
    // a rounded lid, in five staves
    for k in 0..5 {
        let a = (k as f32 - 2.0) * 0.52;
        let up = Vec3::new(a.sin(), 0.0, a.cos());
        let across = Vec3::new(a.cos(), 0.0, -a.sin());
        let c = Vec3::new(0.27, 0.0, 0.0) + Vec3::new(up.x * 0.255, 0.0, up.z * 0.20);
        add_box(&mut lid, c, across * 0.078, Vec3::Y * 0.47, up * 0.022);
        for s in [-1.0f32, 1.0] {
            add_box(&mut bands, c + up * 0.012 + Vec3::Y * 0.31 * s, across * 0.084, Vec3::Y * 0.04, up * 0.022);
        }
    }
    for s in [-1.0f32, 1.0] {
        b(&mut lid, [0.27, 0.45 * s, 0.09], [0.2, 0.02, 0.09]);
    }
    b(&mut bands, [0.55, 0.0, 0.02], [0.02, 0.06, 0.07]);
    for k in 0..46usize {
        let q = |s: u64| crate::people::rnd(k, s) - 0.5;
        let (x, y) = (q(95) * 0.42, q(96) * 0.8);
        let heap = 0.30 - (x * x * 1.2 + y * y * 0.35) + crate::people::rnd(k, 97) * 0.05;
        add_box(&mut gold, Vec3::new(x, y, heap), Vec3::new(0.05, q(98) * 0.05, q(99) * 0.05), Vec3::new(-q(98) * 0.05, 0.05, 0.0), Vec3::Z * 0.012);
    }
    b(&mut gold, [0.0, 0.0, 0.17], [0.22, 0.41, 0.09]);
    let toon = |c: [f32; 3], glow: f32| Material { color: [c[0], c[1], c[2], 1.0], roughness: 0.7, kind: MaterialKind::Toon, double_sided: true, emissive: [c[0] * glow, c[1] * glow, c[2] * glow], ..Material::default() };
    let (wood, metal, coin) = (toon([0.20, 0.085, 0.035], 0.0), toon([0.16, 0.15, 0.16], 0.0), toon([0.95, 0.60, 0.10], 0.35));
    [(body, wood), (iron, metal), (lid, wood), (bands, metal), (gold, coin)].into_iter().filter_map(|(m, material)| Some(Object { mesh: r.add_mesh(&m).ok()?, transform: Mat4::IDENTITY, material })).collect()
}

/// A piece of it, drawn: her own small sun.
pub fn orb(r: &mut Renderer) -> Object {
    labyrinth::orb(r)
}
