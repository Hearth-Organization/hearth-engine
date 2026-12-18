//! World grid streaming (the World Partition idea from Unreal Engine's public docs and talks, our own build): a big
//! level is split into square cells, sized by itself to how crowded each part of the world is, each cell its own
//! level file streamed in near the camera (on top of `streaming::StreamedLevel`, so it reads on another thread and
//! comes in a few at a time) and taken away far from it. Things can be put in data layers (a winter layer, a
//! night-time layer, the rail-side clutter) that are streamed on their own and switched on and off while playing.
//! Far away each cell is drawn as one merged, simplified model (its far proxy, HLOD), built by the editor, so the
//! continent still shows out to the horizon. Works with the floating origin: cells are placed in the whole world's
//! double-precision coordinates.
//!
//! Hearth is Z-up: cells lie on the ground's X and Y.
//!
//! - `split` (editor): cuts a level's things into cells (and builds their far proxies), keeping in the level what
//!   must always be there (cameras, the sun, terrain, rails, anything marked `AlwaysLoaded`).
//! - `gather` (editor): brings every cell back into the level to edit it; split again after.
//! - `build_proxies` (editor): makes the far proxies again (after a model changed).
//! - `system` (each frame): places the cells' anchors and far proxies around the camera.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, TryRecvError};

use glam::{DVec3, Mat4, Vec3};
use hearth_render::{MeshData, Vertex};
use hearth_world::scene::Registry;
use hearth_world::{Entity, Parent, Transform, World};
use serde::{Deserialize, Serialize};

use crate::models::{FromModel, ImportSettings, ModelCache, ModelRef, Primitive};
use crate::streaming::{Pending, StreamedFrom, StreamedLevel, Streaming};

/// The data layer a thing is in (saved in levels). Things without one are in "main".
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataLayer(pub String);

/// Kept in the level itself, never cut into a cell (the player's train, a sky dome, a lake that spans many cells).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AlwaysLoaded;

/// On the level's grid entity (saved): where the grid's files are and how it streams on this machine.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WorldGrid {
    /// The grid's folder (from the level's folder): `grid.json`, the cells and the far proxies.
    pub folder: String,
    /// Data layers switched off (their cells aren't loaded or drawn).
    pub off: Vec<String>,
    /// How far cells load, as a share of each layer's own distance: the quality setting (1 on a strong PC; the
    /// laptop's "Low" uses 0.6). Never below 0.1.
    pub range: f32,
    /// Far proxies drawn past the loaded cells (off: nothing beyond them, the cheapest).
    pub far_proxies: bool,
}

impl Default for WorldGrid {
    fn default() -> WorldGrid {
        WorldGrid { folder: "grid".into(), off: Vec::new(), range: 1.0, far_proxies: true }
    }
}

/// One data layer's settings for `split`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LayerSettings {
    pub name: String,
    /// Cells of this layer load when the camera is this many metres from them (across the ground).
    pub load_within: f32,
    /// Higher loads first.
    pub priority: i32,
    /// Its cells get far proxies.
    pub proxies: bool,
}

impl Default for LayerSettings {
    fn default() -> LayerSettings {
        LayerSettings { name: "main".into(), load_within: 512.0, priority: 0, proxies: true }
    }
}

/// How `split` cuts a level.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GridSettings {
    /// About how many things a cell should hold: each layer's cell size is the smallest (a power of two times
    /// `smallest_cell`) where a thing shares its cell with this many on average (counted per thing, so a busy
    /// town decides the size and the empty country round it doesn't make it huge).
    pub per_cell: usize,
    pub smallest_cell: f64,
    pub largest_cell: f64,
    /// Settings for named layers (any other layer gets the defaults under its own name).
    pub layers: Vec<LayerSettings>,
    /// Far proxies: drawn out to this many metres.
    pub proxies_within: f32,
    /// About how many triangles one cell's proxy has.
    pub proxy_triangles: usize,
    /// Things smaller than this share of a cell's size are left out of its proxy (they can't be seen that far).
    pub proxy_smallest: f32,
}

impl Default for GridSettings {
    fn default() -> GridSettings {
        GridSettings { per_cell: 48, smallest_cell: 32.0, largest_cell: 2048.0, layers: Vec::new(), proxies_within: 6000.0, proxy_triangles: 3000, proxy_smallest: 1.0 / 64.0 }
    }
}

impl GridSettings {
    fn layer(&self, name: &str) -> LayerSettings {
        self.layers.iter().find(|l| l.name == name).cloned().unwrap_or_else(|| LayerSettings { name: name.to_string(), ..LayerSettings::default() })
    }
}

/// The grid's index (`grid.json` in its folder).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GridIndex {
    pub format: u32,
    pub layers: Vec<LayerIndex>,
    pub proxies_within: f32,
    /// What `split` was asked (so `build_proxies` builds the same way).
    #[serde(default)]
    pub settings: GridSettings,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LayerIndex {
    pub name: String,
    /// Metres a side (chosen by `split`).
    pub cell_size: f64,
    pub load_within: f32,
    pub priority: i32,
    pub cells: Vec<CellIndex>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CellIndex {
    pub x: i64,
    pub y: i64,
    /// The cell's level file (from the grid's folder).
    pub file: String,
    /// How many things it holds (top-level).
    pub things: usize,
    /// How high its things are on average (its anchor's height).
    pub height: f64,
    /// Its far proxy (a .glb, from the grid's folder), when it has one.
    #[serde(default)]
    pub proxy: Option<String>,
    /// Triangles in the cell (full detail) and in its proxy.
    #[serde(default)]
    pub triangles: usize,
    #[serde(default)]
    pub proxy_triangles: usize,
}

impl LayerIndex {
    /// A cell's middle in the whole world.
    pub fn centre(&self, c: &CellIndex) -> DVec3 {
        DVec3::new((c.x as f64 + 0.5) * self.cell_size, (c.y as f64 + 0.5) * self.cell_size, c.height)
    }
}

/// What `split` did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SplitReport {
    /// Per layer: its name, cell size and how many cells.
    pub layers: Vec<(String, f64, usize)>,
    /// Things moved into cells.
    pub moved: usize,
    /// Things kept in the level.
    pub kept: usize,
    pub proxies: usize,
    pub notes: Vec<String>,
}

fn grid_file(project: &Path, folder: &str) -> PathBuf {
    project.join(folder).join("grid.json")
}

/// Reads a grid's index.
pub fn read_index(project: &Path, folder: &str) -> Result<GridIndex, String> {
    let path = grid_file(project, folder);
    match hearth_save::load(&path) {
        hearth_save::Loaded::Good(v) | hearth_save::Loaded::FromBackup(v) => serde_json::from_value(v).map_err(|e| format!("the world grid's index ({}) is broken: {e}", path.display())),
        hearth_save::Loaded::Missing => Err(format!("there's no world grid at {}", path.display())),
        hearth_save::Loaded::Broken(why) => Err(why),
    }
}

fn write_index(project: &Path, folder: &str, index: &GridIndex) -> Result<(), String> {
    let text = serde_json::to_string_pretty(index).map_err(|e| e.to_string())?;
    hearth_save::write_atomic(&grid_file(project, folder), text.as_bytes())
}

/// Stays in the level: the camera, the sun, terrain and its plants, rails and trains, the grid itself, streamed
/// parts placed by hand, players, cutscenes, and anything marked `AlwaysLoaded`.
fn stays(w: &World, e: Entity) -> bool {
    w.has::<AlwaysLoaded>(e)
        || w.has::<crate::View>(e)
        || w.has::<crate::SunLight>(e)
        || w.has::<crate::Terrain>(e)
        || w.has::<crate::foliage::Plants>(e)
        || w.has::<crate::rails::Track>(e)
        || w.has::<crate::rails::RailVehicle>(e)
        || w.has::<StreamedLevel>(e)
        || w.has::<WorldGrid>(e)
        || w.has::<crate::FirstPerson>(e)
        || w.has::<crate::net::ControlledBy>(e)
        || w.has::<crate::Cinematic>(e)
}

/// How many things a thing shares its cell with, on average over the things, at a cell size.
pub fn crowding(points: &[DVec3], size: f64) -> f64 {
    let mut cells: HashMap<(i64, i64), usize> = HashMap::new();
    for p in points {
        *cells.entry(((p.x / size).floor() as i64, (p.y / size).floor() as i64)).or_default() += 1;
    }
    cells.values().map(|&n| (n * n) as f64).sum::<f64>() / points.len().max(1) as f64
}

/// The smallest cell size (a power of two times `smallest`, at most `largest`) where things share their cell with
/// `per_cell` others on average (`crowding`).
pub fn auto_cell_size(points: &[DVec3], per_cell: usize, smallest: f64, largest: f64) -> f64 {
    let smallest = smallest.max(1.0);
    let largest = largest.max(smallest);
    let mut size = smallest;
    while crowding(points, size) < per_cell.max(1) as f64 && size * 2.0 <= largest {
        size *= 2.0;
    }
    size
}

/// A grid folder is a plain folder inside the project (never "", "..", or a full path: gather deletes it).
fn check_folder(folder: &str) -> Result<(), String> {
    let p = Path::new(folder);
    if folder.trim().is_empty() || p.is_absolute() || p.components().any(|c| !matches!(c, std::path::Component::Normal(_))) {
        return Err(format!("\"{folder}\" can't be a world grid's folder: use a plain folder name inside the project, like \"grid\""));
    }
    Ok(())
}

/// Copies a thing and what's under it (a model's insides left out: they come from its file) into another world.
fn copy_into(src: &World, registry: &Registry, e: Entity, dst: &mut World, parent: Option<Entity>, notes: &mut Vec<String>) -> Entity {
    let made = dst.spawn();
    let comps = registry.save_one(src, e);
    notes.extend(registry.load_some(dst, made, &comps));
    if let Some(p) = parent {
        if let Err(err) = dst.set_parent(made, Some(p)) {
            notes.push(err);
        }
    }
    let children: Vec<Entity> = src.get::<hearth_world::Children>(e).map(|c| c.0.clone()).unwrap_or_default();
    for c in children {
        if !src.has::<FromModel>(c) {
            copy_into(src, registry, c, dst, Some(made), notes);
        }
    }
    made
}

/// Cuts the level's things into cells under `project/folder` (written there with `grid.json`), takes them out of
/// the level and adds the grid's entity in their place. Far proxies are built too (models read from `project`).
/// A level that already has a grid there must be gathered first.
pub fn split(world: &mut World, registry: &Registry, project: &Path, folder: &str, settings: &GridSettings) -> Result<SplitReport, String> {
    check_folder(folder)?;
    if grid_file(project, folder).exists() {
        return Err(format!("there's already a world grid in \"{folder}\": bring it back into the level first (Gather), then split again"));
    }
    if world.query::<WorldGrid>().next().is_some() {
        return Err("this level already streams a world grid: bring it back in first (Gather)".into());
    }
    world.update_transforms();
    let tops: Vec<Entity> = world.query::<Transform>().map(|(e, _)| e).filter(|&e| !world.has::<Parent>(e) && !world.has::<FromModel>(e) && !world.has::<GridMade>(e)).collect();
    let mut report = SplitReport::default();
    let mut by_layer: HashMap<String, Vec<(Entity, DVec3)>> = HashMap::new();
    for e in tops {
        if stays(world, e) {
            report.kept += 1;
            continue;
        }
        let layer = world.get::<DataLayer>(e).map(|l| l.0.clone()).filter(|l| !l.trim().is_empty()).unwrap_or_else(|| "main".into());
        let at = world.global(world.get::<Transform>(e).map(|t| t.translation).unwrap_or(Vec3::ZERO));
        by_layer.entry(layer).or_default().push((e, at));
    }
    let mut names: Vec<String> = by_layer.keys().cloned().collect();
    names.sort();
    let out = project.join(folder);
    let mut index = GridIndex { format: 1, layers: Vec::new(), proxies_within: settings.proxies_within, settings: settings.clone() };
    for name in names {
        let things = &by_layer[&name];
        let ls = settings.layer(&name);
        let points: Vec<DVec3> = things.iter().map(|(_, p)| *p).collect();
        let size = auto_cell_size(&points, settings.per_cell, settings.smallest_cell, settings.largest_cell);
        let mut cells: HashMap<(i64, i64), Vec<(Entity, DVec3)>> = HashMap::new();
        for &(e, p) in things {
            cells.entry(((p.x / size).floor() as i64, (p.y / size).floor() as i64)).or_default().push((e, p));
        }
        let mut keys: Vec<(i64, i64)> = cells.keys().copied().collect();
        keys.sort();
        let mut layer = LayerIndex { name: name.clone(), cell_size: size, load_within: ls.load_within, priority: ls.priority, cells: Vec::new() };
        let safe = name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect::<String>();
        for (x, y) in keys {
            let list = &cells[&(x, y)];
            let height = list.iter().map(|(_, p)| p.z).sum::<f64>() / list.len() as f64;
            let cell = CellIndex { x, y, file: format!("cells/{safe}/{x}_{y}.json"), things: list.len(), height, proxy: None, triangles: 0, proxy_triangles: 0 };
            let centre = layer.centre(&cell);
            let mut part = World::new();
            for &(e, p) in list {
                let copy = copy_into(world, registry, e, &mut part, None, &mut report.notes);
                if let Some(t) = part.get_mut::<Transform>(copy) {
                    t.translation = (p - centre).as_vec3();
                }
            }
            let text = serde_json::to_string_pretty(&registry.save(&part)).map_err(|e| e.to_string())?;
            hearth_save::write_atomic(&out.join(&cell.file), text.as_bytes())?;
            layer.cells.push(cell);
        }
        report.layers.push((name.clone(), size, layer.cells.len()));
        report.moved += things.len();
        index.layers.push(layer);
    }
    if settings.proxies_within > 0.0 {
        let (made, notes) = make_proxies(&mut index, registry, project, folder);
        report.proxies = made;
        report.notes.extend(notes);
    }
    write_index(project, folder, &index)?;
    for things in by_layer.values() {
        for &(e, _) in things {
            world.despawn(e);
        }
    }
    let grid = world.spawn_named("World grid", Transform::default());
    world.insert(grid, WorldGrid { folder: folder.to_string(), ..WorldGrid::default() });
    Ok(report)
}

/// Brings every cell back into the level (at its place in the whole world, in its data layer) and takes the grid
/// away (its files and the grid's entity), so the level can be edited as one. Gives how many things came back.
pub fn gather(world: &mut World, registry: &Registry, project: &Path) -> Result<usize, String> {
    let Some((grid_e, grid)) = world.query::<WorldGrid>().next().map(|(e, g)| (e, g.clone())) else {
        return Err("this level has no world grid".into());
    };
    check_folder(&grid.folder)?;
    let index = read_index(project, &grid.folder)?;
    // Whatever the grid streamed in now goes (it's read again from the files).
    clear_made(world);
    let out = project.join(&grid.folder);
    let mut brought = 0;
    let mut levels: Vec<(String, DVec3, serde_json::Value)> = Vec::new();
    for layer in &index.layers {
        for c in &layer.cells {
            let path = out.join(&c.file);
            let level = match hearth_save::load(&path) {
                hearth_save::Loaded::Good(v) | hearth_save::Loaded::FromBackup(v) => v,
                hearth_save::Loaded::Missing => return Err(format!("the cell {} is missing, so the grid can't be brought back whole (nothing was changed)", path.display())),
                hearth_save::Loaded::Broken(why) => return Err(format!("the cell {} is broken ({why}); nothing was changed", path.display())),
            };
            levels.push((layer.name.clone(), layer.centre(c), level));
        }
    }
    for (layer, centre, level) in levels {
        let (ids, _) = registry.load(world, &level)?;
        for e in ids.into_values() {
            if world.has::<Parent>(e) {
                continue;
            }
            let local = world.get::<Transform>(e).map(|t| t.translation).unwrap_or(Vec3::ZERO);
            let here = world.local(centre + local.as_dvec3());
            if let Some(t) = world.get_mut::<Transform>(e) {
                t.translation = here;
            }
            if layer != "main" {
                world.insert(e, DataLayer(layer.clone()));
            }
            brought += 1;
        }
    }
    world.despawn(grid_e);
    let _ = std::fs::remove_dir_all(&out);
    world.update_transforms();
    Ok(brought)
}

/// Makes the far proxies of a grid again (after a model in it changed). Gives how many were made, and notes.
pub fn build_proxies(registry: &Registry, project: &Path, folder: &str) -> Result<(usize, Vec<String>), String> {
    let mut index = read_index(project, folder)?;
    let made = make_proxies(&mut index, registry, project, folder);
    write_index(project, folder, &index)?;
    Ok(made)
}

/// The meshes of a cell's things, in the cell's own space, each with its colour (a material's colour times its
/// picture's average) and its size.
fn cell_meshes(part: &World, project: &Path, files: &mut HashMap<PathBuf, Option<hearth_assets::ModelFile>>, notes: &mut Vec<String>) -> Vec<(MeshData, [f32; 3], Mat4)> {
    let mut out = Vec::new();
    let matrix = |e: Entity| part.get::<hearth_world::GlobalTransform>(e).map(|g| g.0).unwrap_or(Mat4::IDENTITY);
    for (e, p) in part.query::<Primitive>() {
        out.push((crate::models::basic_mesh(p.shape), [p.color[0], p.color[1], p.color[2]], matrix(e)));
    }
    for (e, r) in part.query::<ModelRef>() {
        let path = if Path::new(&r.file).is_absolute() { PathBuf::from(&r.file) } else { project.join(&r.file) };
        let file = files.entry(path.clone()).or_insert_with(|| match hearth_assets::load(&path) {
            Ok(f) => Some(f),
            Err(err) => {
                notes.push(format!("far proxy: {err}"));
                None
            }
        });
        let Some(file) = file else { continue };
        let base = matrix(e) * ImportSettings::for_model(&path).0.upright().matrix();
        let colours: Vec<[f32; 3]> = file
            .materials
            .iter()
            .map(|m| {
                let avg = m.texture.and_then(|i| file.images.get(i)).map(average_colour).unwrap_or([1.0; 3]);
                [m.color[0] * avg[0], m.color[1] * avg[1], m.color[2] * avg[2]]
            })
            .collect();
        let mut todo: Vec<(usize, Mat4, u32)> = file.roots.iter().map(|&n| (n, base, 0)).collect();
        while let Some((n, parent, depth)) = todo.pop() {
            let Some(node) = file.nodes.get(n) else { continue };
            if depth > 64 {
                continue;
            }
            let m = parent * Mat4::from_scale_rotation_translation(node.scale, node.rotation, node.translation);
            if let Some(mesh) = node.mesh.and_then(|k| file.meshes.get(k)) {
                for (data, material) in &mesh.parts {
                    out.push((data.clone(), material.and_then(|i| colours.get(i).copied()).unwrap_or([0.8; 3]), m));
                }
            }
            todo.extend(node.children.iter().map(|&c| (c, m, depth + 1)));
        }
    }
    out
}

/// A picture's average colour (linear).
fn average_colour(img: &hearth_assets::Image) -> [f32; 3] {
    let mut sum = [0.0f64; 3];
    // Every 7th pixel is plenty for an average.
    let mut counted = 0usize;
    for px in img.rgba.as_chunks::<4>().0.iter().step_by(7) {
        for (s, &c) in sum.iter_mut().zip(px) {
            *s += (c as f64 / 255.0).powf(2.2);
        }
        counted += 1;
    }
    let counted = counted.max(1) as f64;
    sum.map(|s| (s / counted) as f32)
}

/// Merges a cell's meshes into one simplified model, a part per colour (colours rounded so similar ones merge).
/// Things smaller than `smallest` metres are left out. Gives the parts and how many triangles went in.
pub fn merge_for_proxy(meshes: &[(MeshData, [f32; 3], Mat4)], smallest: f32, triangles: usize) -> (Vec<([f32; 3], MeshData)>, usize) {
    let mut groups: HashMap<[u8; 3], (MeshData, [f64; 3], usize)> = HashMap::new();
    let mut total = 0;
    for (data, colour, m) in meshes {
        if data.indices.len() < 3 {
            continue;
        }
        total += data.indices.len() / 3;
        let points: Vec<Vec3> = data.vertices.iter().map(|v| m.transform_point3(Vec3::from(v.pos))).collect();
        let (lo, hi) = points.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        if (hi - lo).max_element() < smallest {
            continue;
        }
        let normal_m = m.inverse().transpose();
        let key = colour.map(|c| (c.clamp(0.0, 1.0).powf(1.0 / 2.2) * 7.0).round() as u8);
        let g = groups.entry(key).or_insert_with(|| (MeshData::default(), [0.0; 3], 0));
        let first = g.0.vertices.len() as u32;
        for (v, p) in data.vertices.iter().zip(&points) {
            let n = normal_m.transform_vector3(Vec3::from(v.normal)).normalize_or_zero();
            g.0.vertices.push(Vertex { pos: p.to_array(), normal: n.to_array(), uv: [0.0, 0.0] });
        }
        g.0.indices.extend(data.indices.iter().map(|i| i + first));
        let weight = (data.indices.len() / 3) as f64;
        for (s, &c) in g.1.iter_mut().zip(colour) {
            *s += c as f64 * weight;
        }
        g.2 += data.indices.len() / 3;
    }
    let kept: usize = groups.values().map(|g| g.2).sum();
    let share = if kept == 0 { 1.0 } else { (triangles as f32 / kept as f32).min(1.0) };
    let mut keys: Vec<[u8; 3]> = groups.keys().copied().collect();
    keys.sort();
    let mut parts = Vec::new();
    for k in keys {
        let (mesh, sum, count) = groups.remove(&k).unwrap_or_default();
        let colour = sum.map(|s| (s / count.max(1) as f64) as f32);
        let mesh = if share < 1.0 { hearth_assets::lod::simplify(&mesh, share).unwrap_or(mesh) } else { mesh };
        parts.push((colour, mesh));
    }
    (parts, total)
}

/// A glTF binary with one mesh, a part per colour (positions, normals, triangles; plain rough materials).
pub fn proxy_glb(parts: &[([f32; 3], MeshData)]) -> Vec<u8> {
    use serde_json::{json, Value};
    let mut bin: Vec<u8> = Vec::new();
    let mut views: Vec<Value> = Vec::new();
    let mut accessors: Vec<Value> = Vec::new();
    let mut prims: Vec<Value> = Vec::new();
    let mut materials: Vec<Value> = Vec::new();
    let mut add = |bin: &mut Vec<u8>, data: &[u8], target: u32, acc: Value| -> usize {
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }
        views.push(json!({ "buffer": 0, "byteOffset": bin.len(), "byteLength": data.len(), "target": target }));
        bin.extend_from_slice(data);
        let mut acc = acc;
        acc["bufferView"] = json!(views.len() - 1);
        accessors.push(acc);
        accessors.len() - 1
    };
    for (colour, mesh) in parts {
        if mesh.indices.len() < 3 || mesh.vertices.is_empty() {
            continue;
        }
        let (lo, hi) = mesh.vertices.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(lo, hi), v| (lo.min(Vec3::from(v.pos)), hi.max(Vec3::from(v.pos))));
        let pos: Vec<u8> = mesh.vertices.iter().flat_map(|v| v.pos).flat_map(|f| f.to_le_bytes()).collect();
        let nor: Vec<u8> = mesh.vertices.iter().flat_map(|v| v.normal).flat_map(|f| f.to_le_bytes()).collect();
        let idx: Vec<u8> = mesh.indices.iter().flat_map(|i| i.to_le_bytes()).collect();
        let p = add(&mut bin, &pos, 34962, json!({ "componentType": 5126, "count": mesh.vertices.len(), "type": "VEC3", "min": lo.to_array(), "max": hi.to_array() }));
        let n = add(&mut bin, &nor, 34962, json!({ "componentType": 5126, "count": mesh.vertices.len(), "type": "VEC3" }));
        let i = add(&mut bin, &idx, 34963, json!({ "componentType": 5125, "count": mesh.indices.len(), "type": "SCALAR" }));
        materials.push(json!({ "name": "far", "pbrMetallicRoughness": { "baseColorFactor": [colour[0], colour[1], colour[2], 1.0], "metallicFactor": 0.0, "roughnessFactor": 0.85 } }));
        prims.push(json!({ "attributes": { "POSITION": p, "NORMAL": n }, "indices": i, "material": materials.len() - 1 }));
    }
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }
    // Hearth is Z-up and glTF Y-up: the node turns it back (hearth-assets turns glTF's Y up into Z).
    let doc = json!({
        "asset": { "version": "2.0", "generator": "Hearth Engine world grid (far proxy)" },
        "scene": 0,
        "scenes": [{ "nodes": [0] }],
        "nodes": [{ "name": "far proxy", "mesh": 0, "rotation": [-std::f32::consts::FRAC_1_SQRT_2, 0.0, 0.0, std::f32::consts::FRAC_1_SQRT_2] }],
        "meshes": [{ "name": "far proxy", "primitives": prims }],
        "materials": materials,
        "accessors": accessors,
        "bufferViews": views,
        "buffers": [{ "byteLength": bin.len() }],
    });
    let mut text = serde_json::to_vec(&doc).unwrap_or_default();
    while !text.len().is_multiple_of(4) {
        text.push(b' ');
    }
    let total = 12 + 8 + text.len() + 8 + bin.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(text.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&text);
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&bin);
    out
}

fn make_proxies(index: &mut GridIndex, registry: &Registry, project: &Path, folder: &str) -> (usize, Vec<String>) {
    let out = project.join(folder);
    let mut files: HashMap<PathBuf, Option<hearth_assets::ModelFile>> = HashMap::new();
    let mut notes = Vec::new();
    let mut made = 0;
    let settings = index.settings.clone();
    for layer in &mut index.layers {
        let wants = settings.layer(&layer.name).proxies;
        let safe = layer.name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect::<String>();
        let size = layer.cell_size;
        for c in &mut layer.cells {
            c.proxy = None;
            c.proxy_triangles = 0;
            if !wants {
                continue;
            }
            let mut part = World::new();
            let level = match hearth_save::load(&out.join(&c.file)) {
                hearth_save::Loaded::Good(v) | hearth_save::Loaded::FromBackup(v) => v,
                _ => {
                    notes.push(format!("far proxy: the cell {} couldn't be read", c.file));
                    continue;
                }
            };
            if let Err(e) = registry.load(&mut part, &level) {
                notes.push(format!("far proxy: {}: {e}", c.file));
                continue;
            }
            part.update_transforms();
            let meshes = cell_meshes(&part, project, &mut files, &mut notes);
            let (parts, total) = merge_for_proxy(&meshes, (size as f32) * settings.proxy_smallest, settings.proxy_triangles);
            c.triangles = total;
            let kept: usize = parts.iter().map(|(_, m)| m.indices.len() / 3).sum();
            if kept == 0 {
                continue;
            }
            let file = format!("proxies/{safe}/{}_{}.glb", c.x, c.y);
            match hearth_save::write_atomic(&out.join(&file), &proxy_glb(&parts)) {
                Ok(()) => {
                    c.proxy = Some(file);
                    c.proxy_triangles = kept;
                    made += 1;
                }
                Err(e) => notes.push(format!("far proxy: {e}")),
            }
        }
    }
    (made, notes)
}

/// On the anchors and far proxies the grid places (made while playing, never saved).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridMade;

type CellKey = (usize, i64, i64);

/// The grid's state while playing (a world resource, made when needed).
#[derive(Default)]
pub struct GridState {
    folder: String,
    reading: Option<Receiver<Result<GridIndex, String>>>,
    index: Option<GridIndex>,
    /// Each layer's cells by place.
    lookup: Vec<HashMap<(i64, i64), usize>>,
    anchors: HashMap<CellKey, Entity>,
    proxies: HashMap<CellKey, Entity>,
    /// Proxies whose model is being read (and put on the graphics card) before they're shown.
    proxy_waiting: HashMap<CellKey, PathBuf>,
    /// Where the camera was when the cells were last looked over, and the layers that were off.
    last: Option<(DVec3, Vec<String>, f32, bool)>,
    /// What went wrong (a broken index), newest last.
    pub notes: Vec<String>,
}

impl GridState {
    /// Cells with an anchor placed (loading or loaded).
    pub fn anchored(&self) -> usize {
        self.anchors.len()
    }

    /// Far proxies shown.
    pub fn proxies_shown(&self) -> usize {
        self.proxies.len()
    }

    /// The grid's index once it's read.
    pub fn index(&self) -> Option<&GridIndex> {
        self.index.as_ref()
    }

    /// The anchor of a layer's cell, when it's placed.
    pub fn anchor(&self, layer: &str, x: i64, y: i64) -> Option<Entity> {
        let li = self.index.as_ref()?.layers.iter().position(|l| l.name == layer)?;
        self.anchors.get(&(li, x, y)).copied()
    }

    /// The far proxy shown for a layer's cell.
    pub fn proxy(&self, layer: &str, x: i64, y: i64) -> Option<Entity> {
        let li = self.index.as_ref()?.layers.iter().position(|l| l.name == layer)?;
        self.proxies.get(&(li, x, y)).copied()
    }
}

/// Switches a data layer on or off while playing (saved with the level's grid).
pub fn set_layer(w: &mut World, layer: &str, on: bool) {
    let Some(e) = w.query::<WorldGrid>().next().map(|(e, _)| e) else { return };
    if let Some(g) = w.get_mut::<WorldGrid>(e) {
        g.off.retain(|l| l != layer);
        if !on {
            g.off.push(layer.to_string());
        }
    }
}

/// Takes away every anchor and far proxy the grid placed (their streamed things go with the anchors).
fn clear_made(w: &mut World) {
    let made: Vec<Entity> = w.query::<GridMade>().map(|(e, _)| e).collect();
    for e in made {
        w.despawn(e);
    }
    if let Some(st) = w.resource_mut::<GridState>() {
        st.anchors.clear();
        st.proxies.clear();
        st.proxy_waiting.clear();
        st.last = None;
    }
}

/// Is a streamed cell in, with its models ready (so its far proxy can go)?
fn cell_in(s: &Streaming, anchor: Entity) -> bool {
    !s.entities(anchor).is_empty() && s.waiting_models() == 0
}

/// The `world grid` system (each frame, before streaming): places anchors for the cells near the camera and far
/// proxies for those beyond, and takes away what's gone out of reach.
pub fn system(w: &mut World) {
    let grid = w.query::<WorldGrid>().next().map(|(_, g)| g.clone());
    let Some(grid) = grid else {
        if w.resource::<GridState>().is_some_and(|s| !s.anchors.is_empty() || !s.proxies.is_empty()) {
            clear_made(w);
        }
        return;
    };
    let project = w.resource::<Streaming>().map(|s| s.folder.clone()).unwrap_or_else(|| PathBuf::from("."));
    if w.resource::<GridState>().is_none_or(|s| s.folder != grid.folder) {
        clear_made(w);
        let (tx, rx) = channel();
        let folder = grid.folder.clone();
        let p = project.clone();
        let _ = std::thread::Builder::new().name("world grid".into()).spawn(move || {
            let _ = tx.send(read_index(&p, &folder));
        });
        w.insert_resource(GridState { folder: grid.folder.clone(), reading: Some(rx), ..GridState::default() });
    }
    let Some(mut st) = w.remove_resource::<GridState>() else { return };
    // Anchors or proxies taken away by someone else (the editor putting the level back after Play): placed again.
    let (anchors, proxies) = (st.anchors.len(), st.proxies.len());
    st.anchors.retain(|_, e| w.is_alive(*e));
    st.proxies.retain(|_, e| w.is_alive(*e));
    if st.anchors.len() != anchors || st.proxies.len() != proxies {
        st.last = None;
    }
    if let Some(rx) = &st.reading {
        match rx.try_recv() {
            Ok(Ok(index)) => {
                st.lookup = index.layers.iter().map(|l| l.cells.iter().enumerate().map(|(i, c)| ((c.x, c.y), i)).collect()).collect();
                st.index = Some(index);
                st.reading = None;
            }
            Ok(Err(e)) => {
                st.notes.push(e);
                st.reading = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => st.reading = None,
        }
    }
    let viewer = crate::cameras::showing(w).map(|e| w.global(crate::view::world_matrix(w, e).w_axis.truncate()));
    let Some(viewer) = viewer else {
        w.insert_resource(st);
        return;
    };
    let Some(index) = st.index.take() else {
        w.insert_resource(st);
        return;
    };
    let range = grid.range.max(0.1);
    let mut cache = w.remove_resource::<ModelCache>();
    let streaming_now = w.remove_resource::<Streaming>();
    let mut pending = false;

    // Look the cells over again when the camera moved a few metres or the layers changed.
    let moved = st.last.as_ref().is_none_or(|(at, off, r, far)| (at.truncate() - viewer.truncate()).length() > 4.0 || *off != grid.off || *r != range || *far != grid.far_proxies);
    if moved {
        st.last = Some((viewer, grid.off.clone(), range, grid.far_proxies));
        let mut want_anchor: HashSet<CellKey> = HashSet::new();
        let mut near_proxy: HashSet<CellKey> = HashSet::new();
        for (li, layer) in index.layers.iter().enumerate() {
            if grid.off.contains(&layer.name) {
                continue;
            }
            let size = layer.cell_size;
            let load = layer.load_within as f64 * range as f64 + 0.71 * size;
            let far = if grid.far_proxies && layer.cells.iter().any(|c| c.proxy.is_some()) { (index.proxies_within as f64 * range as f64).max(load) } else { 0.0 };
            let reach = (load * 1.3).max(far);
            let across = (2.0 * reach / size).ceil() + 1.0;
            let cells: Vec<usize> = if across * across > layer.cells.len() as f64 {
                (0..layer.cells.len()).collect()
            } else {
                let (x0, x1) = (((viewer.x - reach) / size).floor() as i64, ((viewer.x + reach) / size).floor() as i64);
                let (y0, y1) = (((viewer.y - reach) / size).floor() as i64, ((viewer.y + reach) / size).floor() as i64);
                let mut list = Vec::new();
                for x in x0..=x1 {
                    for y in y0..=y1 {
                        if let Some(&i) = st.lookup[li].get(&(x, y)) {
                            list.push(i);
                        }
                    }
                }
                list
            };
            for i in cells {
                let c = &layer.cells[i];
                let d = (layer.centre(c).truncate() - viewer.truncate()).length();
                let key = (li, c.x, c.y);
                // Anchors a little past where they load, so the streaming's own in-and-out distances decide.
                if d <= load * 1.3 {
                    want_anchor.insert(key);
                }
                if c.proxy.is_some() && d <= far {
                    near_proxy.insert(key);
                }
            }
        }
        // Anchors: out of reach go (their things with them), new ones come.
        let gone: Vec<CellKey> = st.anchors.keys().copied().filter(|k| !want_anchor.contains(k)).collect();
        for k in gone {
            if let Some(e) = st.anchors.remove(&k) {
                w.despawn(e);
            }
        }
        let mut new: Vec<CellKey> = want_anchor.into_iter().filter(|k| !st.anchors.contains_key(k)).collect();
        new.sort();
        for key in new {
            let layer = &index.layers[key.0];
            let c = &layer.cells[st.lookup[key.0][&(key.1, key.2)]];
            let load = layer.load_within * range + 0.71 * layer.cell_size as f32;
            let at = w.local(layer.centre(c));
            let e = w.spawn_named(&format!("Cell {} {},{}", layer.name, c.x, c.y), Transform::at(at));
            w.insert(e, StreamedLevel { file: format!("{}/{}", grid.folder, c.file), load_within: load, unload_beyond: load * 1.25, priority: layer.priority });
            w.insert(e, GridMade);
            st.anchors.insert(key, e);
        }
        // Far proxies out of reach go.
        let gone: Vec<CellKey> = st.proxies.keys().copied().filter(|k| !near_proxy.contains(k)).collect();
        for k in gone {
            if let Some(e) = st.proxies.remove(&k) {
                w.despawn(e);
            }
        }
        st.proxy_waiting.retain(|k, _| near_proxy.contains(k));
        for key in near_proxy {
            if st.proxies.contains_key(&key) || st.proxy_waiting.contains_key(&key) {
                continue;
            }
            let layer = &index.layers[key.0];
            let c = &layer.cells[st.lookup[key.0][&(key.1, key.2)]];
            let Some(file) = &c.proxy else { continue };
            let path = project.join(&grid.folder).join(file);
            if let Some(cache) = cache.as_mut() {
                cache.preload(&path);
            }
            st.proxy_waiting.insert(key, path);
        }
    }

    // Each frame: a loaded cell hides its proxy; a cell not in (yet, or any more) shows it once its model is ready.
    let in_now: HashSet<CellKey> = match &streaming_now {
        Some(s) => st.anchors.iter().filter(|(_, a)| cell_in(s, **a)).map(|(k, _)| *k).collect(),
        None => HashSet::new(),
    };
    let hide: Vec<CellKey> = st.proxies.keys().copied().filter(|k| in_now.contains(k)).collect();
    for k in hide {
        if let Some(e) = st.proxies.remove(&k) {
            w.despawn(e);
        }
        // Shown again (read again: it's in the model cache) if the cell goes out while still in reach.
        let layer = &index.layers[k.0];
        if let Some(file) = &layer.cells[st.lookup[k.0][&(k.1, k.2)]].proxy {
            st.proxy_waiting.insert(k, project.join(&grid.folder).join(file));
        }
    }
    let waiting: Vec<(CellKey, PathBuf)> = st.proxy_waiting.iter().filter(|(k, _)| !in_now.contains(*k)).map(|(k, p)| (*k, p.clone())).collect();
    for (key, path) in waiting {
        let ready = match cache.as_mut() {
            Some(c) => c.ready(&path),
            None => true,
        };
        if !ready {
            continue;
        }
        st.proxy_waiting.remove(&key);
        let layer = &index.layers[key.0];
        let c = &layer.cells[st.lookup[key.0][&(key.1, key.2)]];
        // The proxy was built in the cell's own space, from its middle.
        let at = w.local(layer.centre(c));
        let e = w.spawn_named(&format!("Far {} {},{}", layer.name, c.x, c.y), Transform::at(at));
        w.insert(e, ModelRef { file: path.to_string_lossy().into_owned() });
        w.insert(e, GridMade);
        st.proxies.insert(key, e);
        pending = true;
    }
    if let Some(c) = cache {
        w.insert_resource(c);
    }
    if let Some(s) = streaming_now {
        w.insert_resource(s);
    }
    if pending {
        w.insert_resource(Pending(Some(project)));
    }
    w.update_transforms();
    st.index = Some(index);
    w.insert_resource(st);
}

/// Is this entity something the grid made, or streamed in by one of its anchors (not saved with the level)?
pub fn made_by_grid(w: &World, e: Entity) -> bool {
    w.has::<GridMade>(e) || w.get::<StreamedFrom>(e).is_some_and(|f| w.has::<GridMade>(f.0))
}
