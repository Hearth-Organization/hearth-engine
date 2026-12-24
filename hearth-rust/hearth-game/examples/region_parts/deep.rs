//! What goes by outside the Colossus's windows: the bottom of the sea in the light of its own lamps (kelp, coral, drowned
//! pillars, jellyfish, sharks, now and then something very much larger), or the country it's walking over.

use glam::{Mat4, Quat, Vec3};
use hearth_game::bestiary::{self, Monster};
use hearth_render::{Material, MaterialKind, MeshData, MeshId, Object, Particle, Renderer, Scene, SkinnedObject, Vertex};
use std::f32::consts::{PI, TAU};
use std::path::Path;

/// One stretch of ground, over and over (metres): along, and to each side; and how far under the town's own floor it lies.
const LONG: f32 = 320.0;
const WIDE: f32 = 300.0;
const DOWN: f32 = -10.0;
const LAND: f32 = -30.0;

struct Prop {
    what: usize,
    at: Vec3,
    size: f32,
    turn: f32,
}

struct Swimmer {
    made: Monster,
    mesh: MeshId,
    material: Material,
    /// How many, how far to the side, how high, how fast ahead of the Colossus (metres a second), how far between goings-by.
    many: usize,
    side: [f32; 2],
    high: [f32; 2],
    speed: f32,
    round: f32,
}

pub struct Deep {
    ground: MeshId,
    shapes: [MeshId; 5],
    props: Vec<Prop>,
    life: Vec<Swimmer>,
    gone: f32,
    clock: f32,
}

fn dice(a: usize, b: i64) -> f32 {
    crate::hash(a as i64, b, 9151)
}

/// The lie of the ground: low along the way, rising in shoulders and crags to both sides; the same again every `LONG`.
fn lie(x: f32, y: f32) -> f32 {
    let t = y / LONG * TAU;
    let out = ((x.abs() - 34.0) / 120.0).clamp(0.0, 1.0);
    let crag = 0.55 + 0.45 * ((t * 2.0 + x * 0.021).sin() * (t * 3.0 - x * 0.034 + 1.3).cos());
    out * out * (3.0 - 2.0 * out) * 46.0 * crag + (t * 5.0 + x * 0.09).sin() * 0.9 + (t * 9.0 - x * 0.16).cos() * 0.6 + (x * 0.05 + 2.0 * (t * 2.0).sin()).sin() * 1.6
}

fn tubes(list: &[(Vec<Vec3>, f32, f32)], sides: usize) -> MeshData {
    let mut m = MeshData::default();
    for (line, r0, r1) in list {
        let first = m.vertices.len() as u32;
        for (i, p) in line.iter().enumerate() {
            let way = (line[(i + 1).min(line.len() - 1)] - line[i.max(1) - 1]).normalize_or(Vec3::Z);
            let q = Quat::from_rotation_arc(Vec3::Z, way);
            let r = r0 + (r1 - r0) * i as f32 / (line.len() - 1) as f32;
            for s in 0..=sides {
                let a = s as f32 / sides as f32 * TAU;
                let n = q * Vec3::new(a.cos(), a.sin(), 0.0);
                m.vertices.push(Vertex { pos: (*p + n * r).into(), normal: n.into(), uv: [s as f32 / sides as f32, i as f32] });
            }
        }
        let ring = sides as u32 + 1;
        for i in 0..line.len() as u32 - 1 {
            for s in 0..sides as u32 {
                let k = first + i * ring + s;
                m.indices.extend([k, k + 1, k + ring, k + 1, k + ring + 1, k + ring]);
            }
        }
        let end = line.len() as u32 - 1;
        let top = m.vertices.len() as u32;
        m.vertices.push(Vertex { pos: line[end as usize].into(), normal: [0.0, 0.0, 1.0], uv: [0.5, 0.5] });
        for s in 0..sides as u32 {
            m.indices.extend([first + end * ring + s, first + end * ring + s + 1, top]);
        }
    }
    m
}

fn kelp() -> MeshData {
    let mut m = MeshData::default();
    for k in 0..7 {
        let (a, tall) = (k as f32 * 2.4, 9.0 + 9.0 * dice(k, 1));
        let foot = Vec3::new(a.cos(), a.sin(), 0.0) * (0.4 + 1.5 * dice(k, 2));
        let first = m.vertices.len() as u32;
        for i in 0..=16 {
            let t = i as f32 / 16.0;
            let mid = foot + Vec3::new((t * 7.0 + a).sin() * 0.7 * t, (t * 6.0 + a * 2.0).cos() * 0.7 * t, t * tall);
            let b = a + t * 3.0;
            let wide = 0.42 * (1.0 - t).powf(0.4) * (0.7 + 0.3 * (t * 46.0).sin());
            for s in [-1.0, 1.0] {
                m.vertices.push(Vertex { pos: (mid + Vec3::new(b.cos(), b.sin(), 0.0) * wide * s).into(), normal: [-b.sin(), b.cos(), 0.2], uv: [s * 0.5 + 0.5, t] });
            }
        }
        for i in 0..16 {
            let q = first + i * 2;
            m.indices.extend([q, q + 1, q + 2, q + 1, q + 3, q + 2]);
        }
    }
    m
}

fn coral() -> MeshData {
    let branches: Vec<_> = (0..13).map(|k| {
        let (a, lean, tall) = (k as f32 * 2.4, 0.25 + 0.7 * dice(k, 3), 1.3 + 2.0 * dice(k, 4));
        let line = (0..5).map(|i| { let t = i as f32 / 4.0; Vec3::new(a.cos() * lean * t * tall * (1.3 - 0.5 * t), a.sin() * lean * t * tall * (1.3 - 0.5 * t), t * tall) }).collect();
        (line, 0.20, 0.07)
    }).collect();
    tubes(&branches, 6)
}

/// A drowned pillar, its drums a little out of line, and another fallen by it.
fn pillars() -> MeshData {
    let up = |x: f32, tall: f32| (0..=(tall / 1.5) as usize).map(|i| Vec3::new(x + (i as f32 * 1.7).sin() * 0.10, (i as f32 * 2.3).cos() * 0.10, i as f32 * 1.5 - 0.6)).collect::<Vec<_>>();
    let down = (0..6).map(|i| Vec3::new(4.0 + i as f32 * 1.6, 2.0 + i as f32 * 0.5, 0.7)).collect();
    let cap = |x: f32, z: f32| vec![Vec3::new(x, 0.0, z), Vec3::new(x, 0.0, z + 0.9)];
    tubes(&[(up(0.0, 11.0), 1.0, 0.85), (up(5.5, 5.5), 1.0, 0.95), (down, 0.95, 0.85), (cap(0.0, 9.6), 1.0, 1.6), (cap(0.0, -1.0), 1.7, 1.5), (cap(5.5, -1.0), 1.7, 1.5)], 12)
}

fn boulder() -> MeshData {
    let mut m = MeshData::default();
    let (n, k) = (18u32, 11u32);
    let at = |a: f32, b: f32| { let d = Vec3::new(b.sin() * a.cos(), b.sin() * a.sin(), b.cos()); d * (1.0 + 0.22 * (d.x * 3.1 + d.z * 2.0).sin() + 0.16 * (d.y * 4.3 - d.z * 3.0).cos()) * Vec3::new(1.0, 1.0, 0.85) };
    for j in 0..=k {
        for i in 0..=n {
            let (a, b) = (i as f32 / n as f32 * TAU, j as f32 / k as f32 * PI);
            let p = at(a, b);
            let nn = (at(a + 0.05, b) - at(a - 0.05, b)).cross(at(a, b - 0.05) - at(a, b + 0.05)).normalize_or(p.normalize_or(Vec3::Z));
            m.vertices.push(Vertex { pos: p.into(), normal: nn.into(), uv: [i as f32 / n as f32, j as f32 / k as f32] });
        }
    }
    for j in 0..k {
        for i in 0..n {
            let q = j * (n + 1) + i;
            m.indices.extend([q, q + n + 1, q + 1, q + 1, q + n + 1, q + n + 2]);
        }
    }
    m
}

fn stretch() -> MeshData {
    let (nx, ny) = (100u32, 64u32);
    let mut m = MeshData::default();
    for j in 0..=ny {
        for i in 0..=nx {
            let (x, y) = ((i as f32 / nx as f32 * 2.0 - 1.0) * WIDE, j as f32 / ny as f32 * LONG);
            let n = Vec3::new(lie(x - 1.0, y) - lie(x + 1.0, y), lie(x, y - 1.0) - lie(x, y + 1.0), 2.0).normalize();
            m.vertices.push(Vertex { pos: [x, y, lie(x, y)], normal: n.into(), uv: [x / 8.0, y / 8.0] });
        }
    }
    for j in 0..ny {
        for i in 0..nx {
            let q = j * (nx + 1) + i;
            m.indices.extend([q, q + 1, q + nx + 1, q + 1, q + nx + 2, q + nx + 1]);
        }
    }
    m
}

impl Deep {
    pub fn new(r: &mut Renderer, monsters: &Path) -> Option<Deep> {
        let ground = r.add_mesh(&stretch()).ok()?;
        let trunk = tubes(&[((0..5).map(|i| Vec3::new((i as f32).sin() * 0.15, 0.0, i as f32 * 1.6 - 0.8)).collect(), 0.55, 0.3)], 8);
        let shapes = [r.add_mesh(&kelp()).ok()?, r.add_mesh(&coral()).ok()?, r.add_mesh(&boulder()).ok()?, r.add_mesh(&pillars()).ok()?, r.add_mesh(&trunk).ok()?];
        let props = (0..240).map(|k| {
            let what = match k % 15 { 0..=6 => 0, 7..=10 => 1, 11..=13 => 2, _ => 3 };
            let side = if dice(k, 11) < 0.5 { -1.0 } else { 1.0 };
            let (x, y) = (side * (5.0 + 100.0 * dice(k, 12).powf(1.7)), dice(k, 13) * LONG);
            let size = [1.3 + 1.2 * dice(k, 14), 2.6 + 3.6 * dice(k, 14), 1.4 + 5.0 * dice(k, 14).powi(2), 1.5 + 1.0 * dice(k, 14)][what];
            // (down the middle, where the town itself goes by, only what stays under its floor)
            let (what, size) = if x.abs() < 42.0 { (if what == 0 || what == 3 { 1 } else { what }, size.min(1.6)) } else { (what, size) };
            Prop { what, at: Vec3::new(x, y, lie(x, y) - 0.2), size, turn: dice(k, 15) * TAU }
        }).collect();
        let mut life = Vec::new();
        for (name, feet, many, side, high, speed, round) in [
            ("leviathan", 324.0, 1, [0.0, 0.0], [10.0, 10.0], 9.0, 900.0),
            ("kraken", 67.0, 1, [-78.0, -78.0], [16.0, 16.0], -4.0, 900.0),
            ("great-shark", 16.0, 6, [-46.0, 46.0], [8.0, 26.0], 4.5, 220.0),
            ("glow-jelly", 6.0, 12, [-52.0, 52.0], [2.0, 30.0], 0.0, 200.0),
            ("moon-jelly", 4.0, 14, [-40.0, 40.0], [4.0, 30.0], 0.0, 180.0),
            ("salmon", 3.2, 60, [-34.0, 34.0], [12.0, 27.0], 10.0, 130.0),
        ] {
            let monsters = if monsters.join(format!("{name}.glb")).exists() { monsters.to_path_buf() } else { monsters.join("../animals") };
            let made = match bestiary::art::load(&monsters.join(format!("{name}.glb")), &[format!("{name}-far.glb"), format!("{name}.glb")].map(|f| monsters.join(f)).into_iter().find(|f| f.exists()).unwrap_or_default(), feet) { Ok(m) => m.0, Err(e) => { eprintln!("no {name} outside the windows yet: {e}"); continue } };
            let Ok(skin) = r.add_texture(&made.skin, made.side, made.side) else { continue };
            let glow = if made.glow.is_empty() { None } else { r.add_texture(&made.glow, made.side, made.side).ok() };
            let jelly = name.ends_with("jelly");
            let material = Material { color: if jelly { [1.0; 4] } else { [0.62, 0.72, 0.82, 1.0] }, texture: Some(skin), emissive: if glow.is_some() { [2.2; 3] } else if jelly { [0.10, 0.30, 0.36] } else { [0.0; 3] }, emissive_map: glow, kind: MaterialKind::Toon, roughness: 0.8, double_sided: true, sheltered: true, ..Default::default() };
            let Ok(mesh) = r.add_mesh(&made.mesh) else { continue };
            life.push(Swimmer { made, mesh, material, many, side, high, speed, round });
        }
        Some(Deep { ground, shapes, props, life, gone: 40.0, clock: 0.0 })
    }

    /// `place`: the town's own; `pace`: how fast it's walking (metres a second).
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&mut self, dt: f32, place: Mat4, pace: f32, sea: bool, still: &mut Vec<Object>, skinned: &mut Vec<SkinnedObject>, motes: &mut Vec<Particle>) {
        self.gone += pace * dt;
        self.clock += dt;
        let down = if sea { DOWN } else { LAND };
        let on = self.gone.rem_euclid(LONG);
        let toon = |c: [f32; 3], glow: [f32; 3]| Material { color: [c[0], c[1], c[2], 1.0], emissive: glow, kind: MaterialKind::Toon, roughness: 0.95, double_sided: true, sheltered: true, no_shadow: true, ..Default::default() };
        let ground = if sea { toon([0.22, 0.28, 0.27], [0.002, 0.010, 0.014]) } else { toon([0.22, 0.42, 0.12], [0.0; 3]) };
        for t in -1..=2 {
            let along = t as f32 * LONG - on;
            still.push(Object { mesh: self.ground, transform: place * Mat4::from_translation(Vec3::new(0.0, along, down)), material: ground });
            for (k, p) in self.props.iter().enumerate() {
                let y = p.at.y + along;
                if !(-70.0..330.0).contains(&y) {
                    continue;
                }
                let at = |z: f32, size: f32| place * Mat4::from_translation(Vec3::new(p.at.x, y, p.at.z + down + z)) * Mat4::from_rotation_z(p.turn) * Mat4::from_scale(Vec3::splat(size));
                if sea {
                    let hue = [[0.62, 0.18, 0.30], [0.66, 0.34, 0.12], [0.42, 0.20, 0.58], [0.12, 0.52, 0.50]][k % 4];
                    let mut m = match p.what { 0 => toon([0.05, 0.24, 0.12], [0.004, 0.030, 0.018]), 1 => toon(hue, hue.map(|c| c * 0.30)), 2 => toon([0.13, 0.19, 0.24], [0.0; 3]), _ => toon([0.32, 0.38, 0.38], [0.0; 3]) };
                    m.sway = if p.what == 0 { 0.0035 } else { 0.0 };
                    still.push(Object { mesh: self.shapes[p.what], transform: at(0.0, p.size), material: m });
                } else if p.what < 2 {
                    // (a wood: a trunk under two round heads of leaves)
                    let s = 0.9 + p.size * 0.35;
                    still.push(Object { mesh: self.shapes[4], transform: at(0.0, s), material: toon([0.26, 0.16, 0.09], [0.0; 3]) });
                    still.push(Object { mesh: self.shapes[2], transform: at(6.6 * s, 2.9 * s), material: toon([[0.16, 0.36, 0.09], [0.22, 0.42, 0.10], [0.12, 0.30, 0.12]][k % 3], [0.0; 3]) });
                } else {
                    still.push(Object { mesh: self.shapes[2], transform: at(0.0, p.size.max(1.2)), material: toon([0.40, 0.40, 0.40], [0.0; 3]) });
                }
            }
        }
        if !sea {
            return;
        }
        for (s, w) in self.life.iter().enumerate() {
            let f = &w.made.moves;
            for i in 0..w.many {
                let q = |n: i64| dice(s * 40 + i, 60 + n);
                // (going the Colossus's way they pass slowly; the ones that only drift go by as the ground does)
                let along = (if w.many == 1 { 30.0 + s as f32 * 130.0 } else { q(1) * w.round } + 170.0 - self.clock * pace.max(1.0) + self.clock * w.speed * if q(2) < 0.7 { 1.0 } else { -1.0 }).rem_euclid(w.round) - 130.0;
                if along > 300.0 && s != 0 {
                    continue;
                }
                let bob = (self.clock * (0.35 + 0.3 * q(3)) + q(4) * TAU).sin();
                let x = w.side[0] + (w.side[1] - w.side[0]) * q(5);
                let z = w.high[0] + (w.high[1] - w.high[0]) * q(6);
                // (never through the town itself)
                let x = if along < 52.0 && x.abs() < 44.0 { 44.0f32.copysign(x) } else { x };
                let at = Vec3::new(x + bob * 1.5, along, z + bob * if w.many > 1 { 1.4 } else { 4.0 });
                let turn = if w.speed == 0.0 { q(7) * TAU } else if q(2) < 0.7 && w.speed > 0.0 { PI + bob * 0.12 } else { bob * 0.12 };
                let clip = if w.speed == 0.0 { 0 } else { 1.min(f.clips.len() - 1) };
                let c = &f.clips[clip];
                let n = c.frames.max(1) as usize;
                let t = self.clock * hearth_render::crowd::BAKE_FPS * if w.many > 1 { 0.8 } else { 0.5 } + q(8) * n as f32;
                let (a, k) = (t as usize % n, t.fract());
                let row = |i: usize| &f.matrices[(c.first as usize + i) * f.bones..(c.first as usize + i + 1) * f.bones];
                let bones = row(a).iter().zip(row((a + 1) % n)).map(|(p, q)| *p * (1.0 - k) + *q * k).collect();
                // (the greatest of them goes right across, ahead of the helm's windows)
                let (at, turn) = if s == 0 { (Vec3::new((self.clock * w.speed + 330.0).rem_euclid(w.round) - w.round / 2.0, 135.0, at.z), PI / 2.0 + bob * 0.10) } else { (at, turn) };
                skinned.push(SkinnedObject { object: Object { mesh: w.mesh, transform: place * Mat4::from_translation(at) * Mat4::from_rotation_z(turn), material: w.material }, bones });
            }
        }
        // the snow of the deep, always falling, and strings of bubbles from its joints
        for k in 0..260 {
            let q = |n: i64| dice(k, 80 + n);
            let y = (q(1) * 90.0 - self.clock * pace.max(0.6)).rem_euclid(90.0) + 45.0;
            let p = Vec3::new(q(2) * 90.0 - 45.0, y, (q(3) * 44.0 - self.clock * (0.2 + 0.3 * q(4))).rem_euclid(44.0) - 6.0);
            motes.push(Particle { position: place.transform_point3(p), size: 0.03 + 0.05 * q(5), color: [0.55, 0.80, 0.88, 0.55], rotation: 0.0 });
        }
        for k in 0..60 {
            let q = |n: i64| dice(k, 90 + n);
            let life = (self.clock * 0.22 + q(1)).fract();
            let p = Vec3::new(if k % 2 == 0 { -15.0 } else { 15.0 } + (life * 9.0 + q(2) * 6.0).sin() * 1.2, 46.0 + q(3) * 3.0, life * 40.0 - 4.0);
            motes.push(Particle { position: place.transform_point3(p), size: 0.06 + 0.12 * q(4), color: [0.75, 0.95, 1.0, 0.5 * (1.0 - life)], rotation: 0.0 });
        }
    }
}

/// The light outside: deep blue under the sea, the day's over land.
pub fn light(scene: &mut Scene, sea: bool) {
    if let Some(s) = &mut scene.sky {
        (s.physical, s.stars, s.moon) = (false, 0.0, 0.0);
        (s.horizon, s.zenith, s.ground) = if sea { ([0.006, 0.060, 0.100], [0.012, 0.14, 0.21], [0.002, 0.020, 0.040]) } else { ([0.66, 0.78, 0.88], [0.20, 0.44, 0.80], [0.30, 0.40, 0.24]) };
    }
    scene.fog = Some(hearth_render::Fog { color: if sea { [0.006, 0.060, 0.100] } else { [0.60, 0.74, 0.86] }, density: if sea { 0.0034 } else { 0.0008 }, height_falloff: 0.0, max: 1.0, sun_glow: 0.0, ..Default::default() });
    // (a town of lamps and a great lit heart: bright enough to live in)
    scene.ambient = if sea { [4.3, 3.8, 3.4] } else { [3.1, 2.8, 2.5] };
    scene.wind = Vec3::new(2.0, 1.0, 0.0);
}
