//! Plants on a terrain (Iron Horizon's trees, grass and bushes by the million): each kind is a model and the places
//! it grows (in the terrain's own space), painted with the editor's plant brush. They're drawn as copies on the
//! graphics card (`hearth_render::Instanced`): one set per kind and model part, only the ones in view, a simpler far
//! model past `far_from`, swaying in the wind.

use std::path::Path;

use glam::{Mat4, Quat, Vec3};
use hearth_render::{InstancesId, Material, MeshId, Renderer};
use hearth_world::{Entity, World};
use serde::{Deserialize, Serialize};

/// One kind of plant and where it grows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlantKind {
    pub name: String,
    /// The model (glTF, FBX or OBJ, from the project folder), its foot at its origin.
    pub model: String,
    /// A simpler model drawn past `far_from` metres (empty: the same model all the way).
    pub far_model: String,
    pub far_from: f32,
    /// Not drawn past this many metres (0: as far as can be seen).
    pub max_distance: f32,
    /// Each place: x, y, z (in the terrain's own space), turn (degrees), size.
    pub places: Vec<[f32; 5]>,
    /// The brush plants this many per 100 square metres (about 1,076 square feet), sized between these.
    pub density: f32,
    pub size: [f32; 2],
    /// Sways in the wind (grass 0.02, trees 0.002).
    pub sway: f32,
}

impl Default for PlantKind {
    fn default() -> PlantKind {
        PlantKind { name: "Grass".into(), model: String::new(), far_model: String::new(), far_from: 60.0, max_distance: 0.0, places: Vec::new(), density: 40.0, size: [0.8, 1.2], sway: 0.02 }
    }
}

/// The plants on a terrain (or anything else: the places are in its own space).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Plants {
    pub kinds: Vec<PlantKind>,
}

/// The most places one kind keeps (one set of copies on the card).
pub const MAX_PLACES: usize = hearth_render::instancing::MAX_COPIES;

fn rand(seed: &mut u64) -> f32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    (*seed >> 40) as f32 / (1u64 << 24) as f32
}

impl PlantKind {
    /// Plants within `radius` of (x, y) for `seconds` of brushing (density per 100 m² a second of brushing at full),
    /// on the ground `ground(x, y)`; never two closer than `spacing`. Gives how many were planted.
    pub fn plant(&mut self, x: f32, y: f32, radius: f32, seconds: f32, seed: u64, ground: &dyn Fn(f32, f32) -> f32) -> usize {
        let area = std::f32::consts::PI * radius * radius;
        let want = (self.density.max(0.0) * area / 100.0 * seconds).round() as usize;
        let spacing = (100.0 / self.density.max(0.01)).sqrt() * 0.5;
        let mut s = seed | 1;
        let mut made = 0;
        for _ in 0..want.min(20_000) {
            if self.places.len() >= MAX_PLACES {
                break;
            }
            let a = rand(&mut s) * std::f32::consts::TAU;
            let r = rand(&mut s).sqrt() * radius;
            let (px, py) = (x + a.cos() * r, y + a.sin() * r);
            // keep them apart: look only at the latest few hundred (a stroke's own)
            let from = self.places.len().saturating_sub(400);
            if self.places[from..].iter().any(|p| (p[0] - px).powi(2) + (p[1] - py).powi(2) < spacing * spacing) {
                continue;
            }
            let size = self.size[0] + (self.size[1] - self.size[0]).max(0.0) * rand(&mut s);
            self.places.push([px, py, ground(px, py), rand(&mut s) * 360.0, size]);
            made += 1;
        }
        made
    }

    /// Takes away the places within `radius` of (x, y). Gives how many went.
    pub fn clear(&mut self, x: f32, y: f32, radius: f32) -> usize {
        let before = self.places.len();
        self.places.retain(|p| (p[0] - x).powi(2) + (p[1] - y).powi(2) > radius * radius);
        before - self.places.len()
    }

    /// The copies' places in the world: the owner's matrix, each place, then a model part's own place.
    pub fn matrices(&self, owner: Mat4, part: Mat4) -> Vec<Mat4> {
        self.places.iter().map(|p| owner * Mat4::from_scale_rotation_translation(Vec3::splat(p[4].max(0.01)), Quat::from_rotation_z(p[3].to_radians()), Vec3::new(p[0], p[1], p[2])) * part).collect()
    }
}

/// What a kind is drawn with now (worked out from `Plants`; not saved).
#[derive(Clone, Debug, Default)]
pub struct PlantsBuilt {
    /// What it was built from (the plants, the owner's place), to know when to build again.
    from: Option<(Plants, [f32; 16])>,
    /// For each kind: (mesh, material, set, near or far).
    pub sets: Vec<Vec<(MeshId, Material, InstancesId, bool)>>,
}

/// A model file's parts with their places inside it (the node tree walked from its roots, upright as imported).
fn parts_of(m: &crate::models::Uploaded) -> Vec<(crate::view::Model, Mat4)> {
    m.flat_parts()
}

/// Builds (or builds again) every changed `Plants`' copies on the graphics card (`models::resolve` calls this).
pub fn resolve(world: &mut World, renderer: &mut Renderer, folder: &Path) -> Vec<String> {
    let mut notes = Vec::new();
    let list: Vec<(Entity, Plants)> = world.query::<Plants>().map(|(e, p)| (e, p.clone())).collect();
    // Plants taken away: their copies go too.
    let gone: Vec<Entity> = world.query::<PlantsBuilt>().map(|(e, _)| e).filter(|e| !world.has::<Plants>(*e)).collect();
    for e in gone {
        if let Some(b) = world.remove::<PlantsBuilt>(e) {
            b.sets.iter().flatten().for_each(|s| renderer.remove_instances(s.2));
        }
    }
    for (e, plants) in list {
        let owner = crate::view::world_matrix(world, e);
        let key = (plants.clone(), owner.to_cols_array());
        if world.get::<PlantsBuilt>(e).and_then(|b| b.from.as_ref()) == Some(&key) {
            continue;
        }
        if let Some(old) = world.remove::<PlantsBuilt>(e) {
            old.sets.iter().flatten().for_each(|s| renderer.remove_instances(s.2));
        }
        let mut built = PlantsBuilt { from: Some(key), sets: Vec::new() };
        for kind in &plants.kinds {
            let mut sets = Vec::new();
            for (file, far) in [(&kind.model, false), (&kind.far_model, true)] {
                if file.is_empty() || kind.places.is_empty() {
                    continue;
                }
                let path = if Path::new(file).is_absolute() { Path::new(file).to_path_buf() } else { folder.join(file) };
                if world.resource::<crate::models::ModelCache>().is_none() {
                    world.insert_resource(crate::models::ModelCache::default());
                }
                let parts = match world.resource_mut::<crate::models::ModelCache>().map(|c| c.get(renderer, &path).map(|(u, n)| (parts_of(u), n))) {
                    Some(Ok((p, n))) => {
                        notes.extend(n);
                        p
                    }
                    Some(Err(why)) => {
                        notes.push(format!("{}: {file} can't be used ({why})", kind.name));
                        continue;
                    }
                    None => continue,
                };
                for (model, local) in parts {
                    match renderer.add_instances(&kind.matrices(owner, local)) {
                        Ok(set) => {
                            let mut material = model.material;
                            if kind.sway > 0.0 {
                                material.sway = kind.sway;
                            }
                            sets.push((model.mesh, material, set, far));
                        }
                        Err(why) => notes.push(format!("{}: {why}", kind.name)),
                    }
                }
            }
            built.sets.push(sets);
        }
        world.insert(e, built);
    }
    notes
}

/// The copies to draw this frame (hearth-game's `extract` adds them to the scene).
pub fn instanced(world: &World) -> Vec<hearth_render::Instanced> {
    let mut out = Vec::new();
    for (e, b) in world.query::<PlantsBuilt>() {
        let Some(plants) = world.get::<Plants>(e) else { continue };
        for (kind, sets) in plants.kinds.iter().zip(&b.sets) {
            let has_far = sets.iter().any(|s| s.3);
            for &(mesh, material, set, far) in sets {
                let (min_distance, max_distance) = match (far, has_far) {
                    (false, true) => (0.0, kind.far_from),
                    (true, _) => (kind.far_from, kind.max_distance),
                    (false, false) => (0.0, kind.max_distance),
                };
                out.push(hearth_render::Instanced { mesh, material, set, max_distance, min_distance, crowd: None });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_brush_plants_evenly_on_the_ground_and_clears_where_it_rubs() {
        let mut k = PlantKind { density: 50.0, ..PlantKind::default() };
        let ground = |x: f32, y: f32| x * 0.1 + y * 0.05;
        let made = k.plant(0.0, 0.0, 10.0, 1.0, 7, &ground);
        // 50 per 100 m² over a 10 m circle (314 m²) is about 157; some are skipped to keep them apart.
        assert!((60..=170).contains(&made), "{made}");
        assert!(k.places.iter().all(|p| (p[0] * p[0] + p[1] * p[1]).sqrt() <= 10.01), "inside the brush");
        assert!(k.places.iter().all(|p| (p[2] - ground(p[0], p[1])).abs() < 1e-5), "on the ground");
        assert!(k.places.iter().all(|p| (0.8..=1.2).contains(&p[4])), "sized between");
        let gone = k.clear(0.0, 0.0, 5.0);
        assert!(gone > 0 && k.places.iter().all(|p| (p[0] * p[0] + p[1] * p[1]).sqrt() > 5.0), "rubbed out in the middle");
        // Placed where the owner is, turned and sized.
        let m = k.matrices(Mat4::from_translation(Vec3::new(100.0, 0.0, 0.0)), Mat4::IDENTITY);
        assert_eq!(m.len(), k.places.len());
        let p = k.places[0];
        assert!((m[0].transform_point3(Vec3::ZERO) - Vec3::new(100.0 + p[0], p[1], p[2])).length() < 1e-4);
    }
}
