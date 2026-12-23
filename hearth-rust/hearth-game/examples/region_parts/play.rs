//! Walking the region yourself: the hero, the camera behind her, solid walls and ground, and grass and trees that
//! follow her as she goes.

use crate::people::People;
use crate::{append, tuft_mesh, Built, Grower, Land, FT};
use glam::{Mat4, Vec3};
use hearth_game::cameras::{Cameras, Orbit};
use hearth_game::creator::Hero;
use hearth_game::{Game, Input, MoreObjects, MoreSkinned, RendererJobs, View, Walker, WholeScene};
use hearth_physics::{layers, Body, Shape, ShapeKind};
use hearth_render::{Material, MeshData, MeshId, Object, Renderer, Scene};
use hearth_world::{Entity, Time, Transform, World};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{channel, Receiver, Sender};

/// Half her height and her width, for bumping into things (metres).
const TALL: f32 = 0.82;
const WIDE: f32 = 0.24;
/// The grass's squares: how big (metres), and how many are grown out from her.
const PLOT: f32 = 20.0;
const PLOTS: i32 = 5;

pub type NearTrees = Box<dyn Fn(Vec3, &mut Vec<Object>) -> usize>;

/// What's solid: everything built in the hill city and round it, up to a little over her head (nothing higher can
/// be touched).
pub fn solids(built: &Built, land: &Land, ground: &dyn Fn(f64, f64) -> f32, stand: &dyn Fn(f64, f64) -> f32) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let (mut verts, mut tris) = (Vec::new(), Vec::new());
    let Some(t) = land.towns.iter().find(|t| t.crown > 0.0) else { return (verts, tris) };
    let (cx, cy, reach) = (t.at[0] * FT, t.at[1] * FT, t.radius * FT * 1.9);
    for m in built.parts.values().chain(built.tinted.iter().map(|(_, _, m)| m)) {
        let mut seen: HashMap<u32, u32> = HashMap::new();
        for k in m.indices.chunks_exact(3) {
            let p = [k[0], k[1], k[2]].map(|i| Vec3::from(m.vertices[i as usize].pos));
            let mid = (p[0] + p[1] + p[2]) / 3.0;
            if ((mid.x as f64 - cx).powi(2) + (mid.y as f64 - cy).powi(2)).sqrt() > reach {
                continue;
            }
            // (from the ground, or from a bridge's deck high over the river's bed)
            let low = p[0].z.min(p[1].z).min(p[2].z);
            let high = p[0].z.max(p[1].z).max(p[2].z);
            let g = ground(mid.x as f64, mid.y as f64);
            let deck = stand(mid.x as f64, mid.y as f64);
            if (low > g + 3.2 || high < g - 1.0) && (low > deck + 3.2 || high < deck - 1.0) {
                continue;
            }
            tris.push([k[0], k[1], k[2]].map(|i| {
                *seen.entry(i).or_insert_with(|| {
                    verts.push(Vec3::from(m.vertices[i as usize].pos));
                    verts.len() as u32 - 1
                })
            }));
        }
    }
    eprintln!("solid: {} triangles", tris.len());
    (verts, tris)
}

/// A square of the city, one surface of it, at four finenesses: far off, the parts too small to see are left out.
pub struct Block {
    lo: Vec3,
    hi: Vec3,
    meshes: [Option<MeshId>; LEVELS.len()],
    material: Material,
}

/// How far off (metres) each fineness starts, the smallest part it still draws (metres across: a pixel or two from
/// there), and the thinnest bar (for window frames and beams, which are long but thin).
const LEVELS: [(f32, f32, f32); 5] = [(0.0, 0.0, 0.0), (70.0, 0.14, 0.062), (200.0, 0.42, 0.13), (600.0, 1.2, 0.36), (1800.0, 3.2, 0.9)];

/// Everything built of one surface, cut into squares and thinned out for far off.
pub fn blocks(r: &mut Renderer, mesh: &MeshData, bars: bool, material: Material, out: &mut Vec<Block>, count: &mut [usize; LEVELS.len()]) {
    const SIDE: f32 = 110.0;
    let mut squares: HashMap<(i32, i32), Vec<[u32; 3]>> = HashMap::new();
    for k in mesh.indices.chunks_exact(3) {
        let p = Vec3::from(mesh.vertices[k[0] as usize].pos);
        squares.entry(((p.x / SIDE).floor() as i32, (p.y / SIDE).floor() as i32)).or_default().push([k[0], k[1], k[2]]);
    }
    let squares: Vec<Vec<[u32; 3]>> = squares.into_values().collect();
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let made: Vec<(Vec3, Vec3, Vec<MeshData>)> = std::thread::scope(|sc| {
        let jobs: Vec<_> = (0..threads).map(|t| { let squares = &squares; sc.spawn(move || squares.iter().skip(t).step_by(threads).map(|tris| thin(mesh, bars, tris)).collect::<Vec<_>>()) }).collect();
        jobs.into_iter().flat_map(|j| j.join().expect("cutting the city up")).collect()
    });
    for (lo, hi, levels) in made {
        let mut ids = [None; LEVELS.len()];
        for (k, m) in levels.iter().enumerate() {
            count[k] += m.indices.len() / 3;
            // (nothing left out since the finer one: the same mesh)
            ids[k] = if m.indices.is_empty() { None } else if k > 0 && m.indices.len() == levels[k - 1].indices.len() { ids[k - 1] } else { r.add_mesh(m).ok() };
        }
        out.push(Block { lo, hi, meshes: ids, material });
    }
}

/// One square's triangles, whole and without its smaller parts (a part: triangles joined by their corners).
fn thin(mesh: &MeshData, bars: bool, tris: &[[u32; 3]]) -> (Vec3, Vec3, Vec<MeshData>) {
    let mut place: HashMap<[i32; 3], u32> = HashMap::new();
    let mut group: Vec<u32> = Vec::new();
    fn root(g: &mut [u32], mut i: u32) -> u32 {
        while g[i as usize] != i {
            g[i as usize] = g[g[i as usize] as usize];
            i = g[i as usize];
        }
        i
    }
    let corner = |v: u32, place: &mut HashMap<[i32; 3], u32>, group: &mut Vec<u32>| -> u32 {
        let key = mesh.vertices[v as usize].pos.map(|c| (c * 500.0).round() as i32);
        *place.entry(key).or_insert_with(|| {
            group.push(group.len() as u32);
            group.len() as u32 - 1
        })
    };
    let mut first = Vec::with_capacity(tris.len());
    for t in tris {
        let c = t.map(|v| corner(v, &mut place, &mut group));
        let a = root(&mut group, c[0]);
        for k in [c[1], c[2]] {
            let b = root(&mut group, k);
            group[b as usize] = a;
        }
        first.push(c[0]);
    }
    // each part's box, and its triangles' area and how wide they are (weighed by area)
    let mut boxes: HashMap<u32, (Vec3, Vec3, f32, f32)> = HashMap::new();
    let whose: Vec<u32> = first.iter().map(|&c| root(&mut group, c)).collect();
    let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
    for (t, g) in tris.iter().zip(&whose) {
        let b = boxes.entry(*g).or_insert((Vec3::MAX, Vec3::MIN, 0.0, 0.0));
        let q = t.map(|v| Vec3::from(mesh.vertices[v as usize].pos));
        for p in q {
            (b.0, b.1) = (b.0.min(p), b.1.max(p));
            (lo, hi) = (lo.min(p), hi.max(p));
        }
        let area = (q[1] - q[0]).cross(q[2] - q[0]).length() / 2.0;
        let longest = q[0].distance(q[1]).max(q[1].distance(q[2])).max(q[2].distance(q[0]));
        b.2 += area;
        b.3 += area * 2.0 * area / longest.max(1e-6);
    }
    let levels = LEVELS
        .iter()
        .map(|&(_, least, thinnest)| {
            let mut m = MeshData::default();
            let mut seen: HashMap<u32, u32> = HashMap::new();
            for (t, g) in tris.iter().zip(&whose) {
                let (a, b, area, wide) = boxes[g];
                if (b - a).length() < least || (bars && wide / area.max(1e-9) < thinnest) {
                    continue;
                }
                for v in t {
                    let i = *seen.entry(*v).or_insert_with(|| {
                        m.vertices.push(mesh.vertices[*v as usize]);
                        m.vertices.len() as u32 - 1
                    });
                    m.indices.push(i);
                }
            }
            m
        })
        .collect();
    (lo, hi, levels)
}

/// A square of grass, by its place in the grid and how finely it's grown (0 the finest).
type Plot = (i32, i32, u8);

struct Play {
    hero: Hero,
    folk: People,
    walker: Entity,
    /// What the camera looks at.
    seen: Entity,
    grower: Grower,
    near_trees: NearTrees,
    city: Vec<Block>,
    /// Which way she faces, how fast she goes and where she's drawn (smoothed between physics' steps).
    yaw: f32,
    speed: f32,
    at: Vec3,
    /// The picture's things without the near trees, and where the eye was when they were last picked.
    things: usize,
    picked: Option<Vec3>,
    /// The grass on the graphics card, what's being grown, and the one growing it.
    plots: HashMap<(i32, i32), (u8, Vec<Object>)>,
    asked: HashSet<Plot>,
    ask: Sender<Plot>,
    grown: Receiver<(Plot, Vec<(usize, MeshData)>)>,
    mats: Vec<Material>,
    menu: bool,
}

#[allow(clippy::too_many_arguments)]
pub fn start(g: &mut Game, hero: Hero, folk: People, at: Vec3, yaw: f32, scene: Scene, (verts, tris): (Vec<Vec3>, Vec<[u32; 3]>), grower: Grower, near_trees: NearTrees, city: Vec<Block>, mats: Vec<Material>) {
    let w = &mut g.world;
    if !tris.is_empty() {
        let e = w.spawn_named("the city", Transform::default());
        w.insert(e, Body::Fixed);
        w.insert(e, Shape::new(ShapeKind::Mesh { vertices: verts, triangles: tris }));
    }
    // the ground, as it's drawn
    {
        let (n, step) = (grower.n, grower.step as f32);
        let e = w.spawn_named("the ground", Transform::default());
        w.insert(e, Body::Fixed);
        // only round where she can get to on foot in a sitting: a mile each way
        let span = ((1600.0 / step) as usize).min(n / 2);
        let (ci, cj) = (((at.x + grower.half as f32) / step) as usize, ((at.y + grower.half as f32) / step) as usize);
        let (i0, j0) = (ci.saturating_sub(span), cj.saturating_sub(span));
        let (i1, j1) = ((ci + span).min(n), (cj + span).min(n));
        let row = (i1 - i0 + 1) as u32;
        let mut vertices = Vec::new();
        for j in j0..=j1 {
            for i in i0..=i1 {
                vertices.push(Vec3::new(i as f32 * step - grower.half as f32, j as f32 * step - grower.half as f32, grower.heights[j * (n + 1) + i]));
            }
        }
        let mut triangles = Vec::new();
        for j in 0..(j1 - j0) as u32 {
            for i in 0..(i1 - i0) as u32 {
                let a = j * row + i;
                triangles.extend([[a, a + 1, a + row], [a + 1, a + row + 1, a + row]]);
            }
        }
        w.insert(e, Shape::new(ShapeKind::Mesh { vertices, triangles }));
    }
    let walker = w.spawn_named("hero", Transform { translation: at + Vec3::Z * (TALL + 0.1), ..Transform::default() });
    w.insert(walker, Body::Moved);
    // (a layer the camera sees through)
    w.insert(walker, Shape::new(ShapeKind::Capsule { half_height: TALL - WIDE, radius: WIDE }).on(layers::TRIGGER));
    w.insert(walker, Walker { step_height: 0.45, max_slope: 48.0, jump_speed: 6.2, ..Walker::default() });
    let seen = w.spawn_named("hero seen", Transform { translation: at, ..Transform::default() });
    let cam = w.spawn_named("camera", Transform::default());
    w.insert(cam, View { fov: scene.camera.fov, near: scene.camera.near.min(0.12), far: scene.camera.far });
    // (she looks along +x at yaw 0, the orbit north along +y)
    w.insert(cam, Orbit { target: "hero seen".into(), look_at: Vec3::Z * 1.42, distance: 3.9, min_distance: 1.6, max_distance: 9.0, yaw: yaw.to_degrees() - 90.0, pitch: 5.0, min_pitch: -32.0, max_pitch: 62.0, ..Orbit::default() });
    w.resource_mut::<Cameras>().expect("Game::new adds the cameras").cut_to(cam);
    let (ask, asked_of) = channel::<Plot>();
    let (give, grown) = channel();
    {
        let grower = grower.clone();
        let tuft = tuft_mesh((Vec3::Z - scene.sun.map(|s| s.direction).unwrap_or(Vec3::NEG_Z) * 1.1).normalize().into());
        std::thread::spawn(move || {
            while let Ok(p) = asked_of.recv() {
                if give.send((p, grow(&grower, &tuft, p))).is_err() {
                    return;
                }
            }
        });
    }
    let things = scene.objects.len();
    w.insert_resource(MoreObjects::default());
    w.insert_resource(MoreSkinned::default());
    if w.resource::<RendererJobs>().is_none() {
        w.insert_resource(RendererJobs::default());
    }
    w.insert_resource(WholeScene(scene));
    w.insert_resource(Play { hero, folk, walker, seen, grower, near_trees, city, yaw, speed: 0.0, at, things, picked: None, plots: HashMap::new(), asked: HashSet::new(), ask, grown, mats, menu: false });
    g.update.add("hero", system);
    g.add_ui("hints", hints);
}

/// Grows one square of grass, one mesh a kind.
fn grow(g: &Grower, tuft: &MeshData, (px, py, coarse): Plot) -> Vec<(usize, MeshData)> {
    let step = [0.42f32, 0.7, 1.1][coarse as usize];
    let far = [10.0f32, 45.0, 85.0][coarse as usize];
    let mut sets: Vec<MeshData> = vec![MeshData::default(); 5];
    let n = (PLOT / step).round() as i32;
    let step = PLOT / n as f32;
    for j in 0..n {
        for i in 0..n {
            let (x, y) = (px as f32 * PLOT + (i as f32 + 0.5) * step, py as f32 * PLOT + (j as f32 + 0.5) * step);
            let jx = crate::hash((x * 10.0) as i64, (y * 10.0) as i64, 211) - 0.5;
            let jy = crate::hash((x * 10.0) as i64, (y * 10.0) as i64, 223) - 0.5;
            if let Some((k, at)) = g.tuft((x + jx * step) as f64, (y + jy * step) as f64, far) {
                append(&mut sets[k], tuft, at);
            }
        }
    }
    sets.into_iter().enumerate().filter(|(_, m)| !m.indices.is_empty()).collect()
}

fn system(w: &mut World) {
    let Some(mut p) = w.remove_resource::<Play>() else { return };
    let dt = w.resource::<Time>().map(|t| t.delta).unwrap_or(0.0).max(1e-4);
    let (mut mx, mut my, sprint, slow, jump, menu) = w.resource::<Input>().map(|i| (i.axis("move_x"), i.axis("move_y"), i.held("sprint"), i.held("crouch"), i.pressed("jump"), i.pressed("menu"))).unwrap_or_default();
    if menu {
        p.menu = !p.menu;
        if let Some(c) = w.resource_mut::<hearth_game::ui::Pointer>() {
            c.free = p.menu;
        }
        // (the camera holds still while the menu is up)
        let cams: Vec<Entity> = w.query::<Orbit>().map(|(e, _)| e).collect();
        for c in cams {
            if let Some(o) = w.get_mut::<Orbit>(c) {
                o.turn = if p.menu { 0.0 } else { 1.0 };
            }
        }
    }
    if p.menu {
        (mx, my) = (0.0, 0.0);
    }
    // where she's asked to go, as the camera looks
    let cam_yaw = w.query::<Orbit>().next().map(|(_, o)| o.yaw.to_radians()).unwrap_or(0.0);
    let push = (mx * mx + my * my).sqrt().min(1.0);
    let ahead = Vec3::new(-cam_yaw.sin(), cam_yaw.cos(), 0.0);
    let right = Vec3::new(cam_yaw.cos(), cam_yaw.sin(), 0.0);
    let dir = (ahead * my + right * mx).normalize_or_zero();
    let (walk, run) = p.hero.speeds();
    let top = if push < 0.05 {
        0.0
    } else if slow || push < 0.55 {
        walk
    } else if sprint {
        run * 1.55
    } else {
        run
    };
    p.speed += (top - p.speed) * (1.0 - (-dt * if top > p.speed { 7.0 } else { 11.0 }).exp());
    let before = p.yaw;
    if push >= 0.05 {
        let want = dir.y.atan2(dir.x);
        let off = (want - p.yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
        p.yaw += off * (1.0 - (-dt * 10.0).exp());
    }
    let turn = (p.yaw - before) / dt;
    let going = Vec3::new(p.yaw.cos(), p.yaw.sin(), 0.0) * p.speed;
    let going = if p.speed > 0.05 { p.folk.round(p.at, going) } else { going };
    // she won't wade in over her waist
    let next = p.at + going * 0.25;
    let deep = p.grower.land.water_level_near(next.x as f64, next.y as f64).is_some_and(|l| (l - Land::drop(next.x as f64, next.y as f64)) as f32 > p.grower.stand(next.x as f64, next.y as f64) + 0.9);
    if let Some(k) = w.get_mut::<Walker>(p.walker) {
        k.wish = if deep { Vec3::ZERO } else { going };
        k.jump |= jump && !p.menu;
    }
    let mut feet = w.get::<Transform>(p.walker).map(|t| t.translation).unwrap_or(p.at) - Vec3::Z * TALL;
    let floor = p.grower.stand(feet.x as f64, feet.y as f64);
    // fallen through the world somehow: back on top of it
    if feet.z < floor - 4.0 {
        feet.z = floor + 0.2;
        if let Some(t) = w.get_mut::<Transform>(p.walker) {
            t.translation = feet + Vec3::Z * TALL;
        }
        if let Some(k) = w.get_mut::<Walker>(p.walker) {
            k.fall = 0.0;
        }
    }
    let grounded = w.get::<Walker>(p.walker).is_some_and(|k| k.grounded);
    // drawn between physics' steps: carried on at the speed she's really going, eased to where she really is
    let was = p.at;
    let ease = 1.0 - (-dt * 22.0).exp();
    p.at.x += (feet.x - p.at.x) * ease;
    p.at.y += (feet.y - p.at.y) * ease;
    p.at.z += (feet.z - p.at.z) * (1.0 - (-dt * if grounded { 16.0 } else { 40.0 }).exp());
    let moved = ((p.at - was).truncate().length() / dt).min(12.0);
    p.hero.step(dt, if grounded { moved } else { moved * 0.35 }, turn.clamp(-6.0, 6.0));
    if let Some(t) = w.get_mut::<Transform>(p.seen) {
        // the camera looks past her shoulder
        t.translation = p.at + right * 0.42;
    }
    let (mut skinned, mut still) = p.hero.parts(p.at, p.yaw);
    let eye = hearth_game::cameras::final_camera(w).map(|c| (c.eye, c.target)).unwrap_or((p.at, p.at + right));
    {
        let grower = &p.grower;
        p.folk.step(dt, Some(p.at), eye.0, &|q| grower.stand(q.x as f64, q.y as f64) + 0.03);
    }
    p.folk.draw(eye.0, eye.1, &mut skinned);
    // the grass round her
    let (cx, cy) = ((p.at.x / PLOT).floor() as i32, (p.at.y / PLOT).floor() as i32);
    let mut wanted: Vec<(i32, Plot)> = Vec::new();
    for j in -PLOTS..=PLOTS {
        for i in -PLOTS..=PLOTS {
            let r = i * i + j * j;
            if r > PLOTS * PLOTS + 1 {
                continue;
            }
            let coarse = if r <= 2 { 0 } else if r <= 9 { 1 } else { 2 };
            wanted.push((r, (cx + i, cy + j, coarse)));
        }
    }
    wanted.sort();
    for (_, plot) in &wanted {
        let have = p.plots.get(&(plot.0, plot.1)).map(|k| k.0);
        // (grown finer than it needs to be is fine until it's far off)
        if have.is_none_or(|h| h > plot.2) && p.asked.len() < 24 && p.asked.insert(*plot) {
            let _ = p.ask.send(*plot);
        }
    }
    let gone: Vec<(i32, i32)> = p.plots.keys().copied().filter(|k| (k.0 - cx).pow(2) + (k.1 - cy).pow(2) > (PLOTS + 2).pow(2)).collect();
    let mut drop_meshes: Vec<MeshId> = gone.iter().filter_map(|k| p.plots.remove(k)).flat_map(|(_, o)| o.into_iter().map(|o| o.mesh)).collect();
    let mut fresh = Vec::new();
    while fresh.len() < 2 {
        let Ok((plot, meshes)) = p.grown.try_recv() else { break };
        p.asked.remove(&plot);
        fresh.push((plot, meshes));
    }
    for (_, o) in p.plots.values() {
        still.extend(o.iter().cloned());
    }
    if let Some(m) = w.resource_mut::<MoreSkinned>() {
        m.0 = skinned;
    }
    if let Some(m) = w.resource_mut::<MoreObjects>() {
        m.0 = still;
    }
    // the trees and lamps nearest her
    if p.picked.is_none_or(|q| q.distance(p.at) > 8.0) {
        p.picked = Some(p.at);
        if let Some(s) = w.resource_mut::<WholeScene>() {
            s.0.objects.truncate(p.things);
            (p.near_trees)(p.at, &mut s.0.objects);
            for b in &p.city {
                let off = (p.at.clamp(b.lo, b.hi) - p.at).length();
                let k = LEVELS.iter().rposition(|l| off >= l.0).unwrap_or(0);
                if let Some(mesh) = b.meshes[k] {
                    s.0.objects.push(Object { mesh, transform: Mat4::IDENTITY, material: b.material });
                }
            }
            let at = p.at;
            s.0.lights.sort_by(|a, b| ((a.position - at).length() - a.range).total_cmp(&((b.position - at).length() - b.range)));
        }
    }
    if let Some(jobs) = w.resource_mut::<RendererJobs>() {
        jobs.0.push(Box::new(move |w: &mut World, r: &mut Renderer| {
            let view = hearth_game::cameras::final_camera(w).map(|c| (c.eye, c.target));
            let Some(p) = w.resource_mut::<Play>() else { return };
            if let Some((eye, target)) = view {
                let mut crowd = Default::default();
                p.folk.crowd(r, eye, target, &mut crowd);
                if let Some(s) = w.resource_mut::<WholeScene>() {
                    s.0.crowds = crowd;
                }
            }
            let Some(p) = w.resource_mut::<Play>() else { return };
            for ((x, y, coarse), meshes) in fresh {
                let made: Vec<Object> = meshes.into_iter().filter_map(|(k, m)| r.add_mesh(&m).ok().map(|id| Object { mesh: id, transform: Mat4::IDENTITY, material: p.mats[k] })).collect();
                if let Some((_, old)) = p.plots.insert((x, y), (coarse, made)) {
                    drop_meshes.extend(old.into_iter().map(|o| o.mesh));
                }
            }
            // (the pictures' list still has the old ones for this frame: they go after the new list is made)
            if !drop_meshes.is_empty() {
                if let Some(m) = w.resource_mut::<MoreObjects>() {
                    m.0.retain(|o| !drop_meshes.contains(&o.mesh));
                }
                for m in drop_meshes {
                    r.remove_mesh(m);
                }
            }
        }));
    }
    w.insert_resource(p);
}

/// The controls for the first moments, and the menu.
fn hints(ui: &mut egui::Ui, w: &mut World) {
    let t = w.resource::<Time>().map(|t| t.elapsed as f32).unwrap_or(0.0);
    let menu = w.resource::<Play>().is_some_and(|p| p.menu);
    let ctx = ui.ctx().clone();
    if menu {
        egui::Area::new(egui::Id::new("menu")).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(&ctx, |ui| {
            egui::Frame::popup(ui.style()).inner_margin(28.0).show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.heading("Neverdeep");
                    ui.add_space(12.0);
                    if ui.add_sized([220.0, 40.0], egui::Button::new("Keep playing")).clicked() {
                        if let Some(p) = w.resource_mut::<Play>() {
                            p.menu = false;
                        }
                        if let Some(c) = w.resource_mut::<hearth_game::ui::Pointer>() {
                            c.free = false;
                        }
                        let cams: Vec<Entity> = w.query::<Orbit>().map(|(e, _)| e).collect();
                        for c in cams {
                            if let Some(o) = w.get_mut::<Orbit>(c) {
                                o.turn = 1.0;
                            }
                        }
                    }
                    ui.add_space(6.0);
                    if ui.add_sized([220.0, 40.0], egui::Button::new("Quit")).clicked() {
                        std::process::exit(0);
                    }
                });
            });
        });
        return;
    }
    // whoever she's looking at: their name and what they do
    if let Some(who) = w.resource::<Play>().and_then(|p| p.folk.facing(p.at, p.yaw)) {
        let says = who.talk((t / 7.0) as usize).to_string();
        let (name, does) = (who.name.clone(), format!("{} {}", if who.people == hearth_game::folk::People::Human { "" } else { who.people.name() }, who.trade).trim().to_string());
        egui::Area::new(egui::Id::new("who")).anchor(egui::Align2::CENTER_BOTTOM, [0.0, -96.0]).show(&ctx, |ui| {
            egui::Frame::new().fill(egui::Color32::from_black_alpha(120)).corner_radius(8.0).inner_margin(egui::Margin::symmetric(22, 10)).show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.label(egui::RichText::new(name).size(26.0).color(egui::Color32::from_rgb(255, 240, 210)));
                    ui.label(egui::RichText::new(does).size(17.0).color(egui::Color32::from_white_alpha(210)));
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new(says).size(21.0).color(egui::Color32::WHITE));
                });
            });
        });
    } else if let Some(name) = w.resource::<Play>().and_then(|p| p.folk.horde.facing(p.at, p.yaw)).map(str::to_string) {
        egui::Area::new(egui::Id::new("who")).anchor(egui::Align2::CENTER_BOTTOM, [0.0, -96.0]).show(&ctx, |ui| {
            egui::Frame::new().fill(egui::Color32::from_black_alpha(120)).corner_radius(8.0).inner_margin(egui::Margin::symmetric(22, 10)).show(ui, |ui| {
                ui.label(egui::RichText::new(name).size(26.0).color(egui::Color32::from_rgb(255, 200, 190)));
            });
        });
    }
    if t < 14.0 {
        let fade = ((14.0 - t) / 2.0).clamp(0.0, 1.0);
        egui::Area::new(egui::Id::new("controls")).anchor(egui::Align2::CENTER_BOTTOM, [0.0, -36.0]).show(&ctx, |ui| {
            ui.label(egui::RichText::new("WASD or left stick: run    Shift: sprint    C: walk    Space: jump    Mouse or right stick: look    Esc: menu").size(20.0).color(egui::Color32::from_white_alpha((fade * 235.0) as u8)).background_color(egui::Color32::from_black_alpha((fade * 110.0) as u8)));
        });
    }
}

/// The game with nobody at the controls: she runs over the bridge and through the gate, turns, jumps, runs at a
/// house; a picture every second and how long each frame took.
pub fn test(dir: &std::path::Path) {
    use hearth_game::input::Control;
    use winit::keyboard::KeyCode as K;
    std::fs::create_dir_all(dir).expect("the test's folder");
    let (w, h) = (1920u32, 1080u32);
    let mut r = Renderer::headless(w, h).expect("a graphics card");
    let mut g = Game::new("Neverdeep");
    crate::region(Some(&mut r), Some(&mut g));
    let mut scene = Scene::default();
    let dt = 1.0 / 60.0;
    let mut took = Vec::new();
    let mut spent = [0f32; 4];
    let whole = 60 * std::env::var("SECONDS").ok().and_then(|v| v.parse::<i32>().ok()).unwrap_or(24);
    for k in 0..whole {
        let t = k as f32 * dt;
        {
            let i = g.world.resource_mut::<Input>().unwrap();
            i.set(Control::Key(K::KeyW), t > 1.0);
            i.set(Control::Key(K::ShiftLeft), (3.0..11.0).contains(&t));
            i.set(Control::Key(K::Space), (5.0..5.1).contains(&t));
            if (14.0..15.0).contains(&t) {
                i.mouse_motion(-13.0, 0.0);
            }
        }
        let start = std::time::Instant::now();
        g.tick(dt);
        let a = start.elapsed().as_secs_f32();
        RendererJobs::run(&mut g.world, &mut r);
        let b = start.elapsed().as_secs_f32();
        let notes = hearth_game::extract(&g.world, &mut scene);
        let c = start.elapsed().as_secs_f32();
        r.draw_offscreen(&scene).expect("a frame");
        let d = start.elapsed().as_secs_f32();
        for (sum, v) in spent.iter_mut().zip([a, b - a, c - b, d - c]) {
            *sum += v * 1000.0 / 60.0;
        }
        took.push(start.elapsed().as_secs_f32() * 1000.0);
        if k % 60 == 59 {
            let img = r.render(&scene).expect("a frame");
            let ms = took.iter().sum::<f32>() / took.len() as f32;
            let worst = took.iter().copied().fold(0.0, f32::max);
            took.clear();
            println!("   game {:.1}, to the card {:.1}, picture put together {:.1}, drawing {:.1} ms; {} things, {} bending, {} lights, {} triangles", spent[0], spent[1], spent[2], spent[3], scene.objects.len(), scene.skinned.len(), scene.lights.len(), r.last_triangles);
            spent = [0.0; 4];
            if k / 60 % 4 == 3 {
                for (who, mut t) in [("processor", r.cpu_times()), ("card", r.gpu_times())] {
                    t.sort_by(|a, b| b.1.total_cmp(&a.1));
                    println!("   {who}: {}", t.iter().take(9).map(|(n, ms)| format!("{n} {ms:.1}")).collect::<Vec<_>>().join(", "));
                }
            }
            let p = g.world.resource::<Play>().unwrap();
            println!("{t:.0} s: at {:.0}, {:.0} ft, up {:.2} ft over the ground, {:.1} mph, {ms:.1} ms a frame, worst {worst:.0} {notes:?}", p.at.x as f64 / FT, p.at.y as f64 / FT, (p.at.z - p.grower.stand(p.at.x as f64, p.at.y as f64)) as f64 / FT, p.speed * 2.237);
            image::save_buffer(dir.join(format!("{:02}.png", k / 60)), &img, w, h, image::ColorType::Rgba8).expect("saving");
        }
    }
}
