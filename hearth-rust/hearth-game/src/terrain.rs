//! Terrain: hills and valleys from noise (or set by hand), built in chunks that draw and collide like any floor.
//! Saved in levels as its settings; the chunks are made when the level loads (and again when the settings change).

use glam::{Vec2, Vec3};
use hearth_physics::{Body, Shape, ShapeKind};
use hearth_render::{Material, MeshData, Renderer, Vertex};
use hearth_world::{Children, Entity, Transform, World};
use serde::{Deserialize, Serialize};

use crate::models::FromModel;
use crate::Model;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Terrain {
    /// Across, in metres (it's square, centred on the entity).
    pub size: f32,
    /// Metres between points (smaller is finer and heavier).
    pub spacing: f32,
    /// The highest hills (metres).
    pub height: f32,
    /// How wide the hills are (metres).
    pub hill_size: f32,
    /// Smaller bumps on top of the hills (0 = smooth, 1 = rough).
    pub roughness: f32,
    pub seed: u32,
    /// Linear colour of the ground, and of steep slopes (rock).
    pub color: [f32; 4],
    pub slope_color: [f32; 4],
}

impl Default for Terrain {
    fn default() -> Terrain {
        Terrain { size: 128.0, spacing: 1.0, height: 12.0, hill_size: 40.0, roughness: 0.5, seed: 1, color: [0.18, 0.26, 0.1, 1.0], slope_color: [0.3, 0.28, 0.25, 1.0] }
    }
}

fn hash(seed: u32, x: i32, y: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8DA6_B343) ^ (y as u32).wrapping_mul(0xD816_3841) ^ seed.wrapping_mul(0xCB1A_B31F);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    (h & 0xFF_FFFF) as f32 / 0xFF_FFFF as f32
}

/// Smooth noise from 0 to 1.
fn noise(seed: u32, p: Vec2) -> f32 {
    let i = p.floor();
    let f = p - i;
    let u = f * f * (Vec2::splat(3.0) - 2.0 * f);
    let (x, y) = (i.x as i32, i.y as i32);
    let a = hash(seed, x, y);
    let b = hash(seed, x + 1, y);
    let c = hash(seed, x, y + 1);
    let d = hash(seed, x + 1, y + 1);
    a + (b - a) * u.x + (c - a) * u.y + (a - b - c + d) * u.x * u.y
}

impl Terrain {
    /// The ground's height at a place (relative to the entity, x and y from its middle).
    pub fn height_at(&self, x: f32, y: f32) -> f32 {
        let mut p = Vec2::new(x, y) / self.hill_size.max(0.1);
        let mut amp = 1.0;
        let mut total = 0.0;
        let mut norm = 0.0;
        for octave in 0..6 {
            total += noise(self.seed.wrapping_add(octave * 7919), p) * amp;
            norm += amp;
            amp *= 0.5 * self.roughness.clamp(0.0, 1.0) + 0.15;
            p *= 2.03;
        }
        (total / norm) * self.height
    }

    /// The ground as a grid of heights for physics: the same points the meshes are made of.
    pub fn heights(&self) -> ShapeKind {
        let n = ((self.size / self.spacing.max(0.05)).round() as usize).max(1);
        let half = self.size * 0.5;
        let step = self.size / n as f32;
        let mut heights = Vec::with_capacity((n + 1) * (n + 1));
        for j in 0..=n {
            for i in 0..=n {
                heights.push(self.height_at(-half + i as f32 * step, -half + j as f32 * step));
            }
        }
        ShapeKind::Heights { columns: n as u32 + 1, rows: n as u32 + 1, heights, size: Vec2::splat(self.size) }
    }

    /// The meshes, a chunk at a time (`chunk` points a side): each mesh's vertices are relative to the entity.
    pub fn chunks(&self, chunk: usize) -> Vec<MeshData> {
        let n = ((self.size / self.spacing.max(0.05)).round() as usize).max(1);
        let half = self.size * 0.5;
        let step = self.size / n as f32;
        let mut out = Vec::new();
        let mut cy = 0;
        while cy < n {
            let mut cx = 0;
            while cx < n {
                let (w, h) = ((n - cx).min(chunk), (n - cy).min(chunk));
                let mut m = MeshData::default();
                for j in 0..=h {
                    for i in 0..=w {
                        let (x, y) = (-half + (cx + i) as f32 * step, -half + (cy + j) as f32 * step);
                        let z = self.height_at(x, y);
                        let e = step * 0.5;
                        let normal = Vec3::new(self.height_at(x - e, y) - self.height_at(x + e, y), self.height_at(x, y - e) - self.height_at(x, y + e), 2.0 * e).normalize();
                        m.vertices.push(Vertex { pos: [x, y, z], normal: normal.to_array(), uv: [x / 4.0, y / 4.0] });
                    }
                }
                for j in 0..h {
                    for i in 0..w {
                        let a = (j * (w + 1) + i) as u32;
                        let b = a + 1;
                        let c = a + (w + 1) as u32;
                        let d = c + 1;
                        m.indices.extend([a, b, d, a, d, c]);
                    }
                }
                out.push(m);
                cx += chunk;
            }
            cy += chunk;
        }
        out
    }
}

/// What a terrain was last built from (so it's rebuilt when its settings change).
#[derive(Clone, Debug, PartialEq)]
pub struct BuiltTerrain(pub Terrain);

/// Builds (or rebuilds) every terrain's chunks: drawn, and solid to physics. `resolve` calls this.
pub fn build(world: &mut World, renderer: &mut Renderer) -> Vec<String> {
    let mut notes = Vec::new();
    let terrains: Vec<(Entity, Terrain)> = world.query::<Terrain>().map(|(e, t)| (e, t.clone())).collect();
    for (e, t) in terrains {
        if world.get::<BuiltTerrain>(e).is_some_and(|b| b.0 == t) {
            continue;
        }
        let old: Vec<Entity> = world.get::<Children>(e).map(|c| c.0.clone()).unwrap_or_default();
        for c in old {
            if world.has::<FromModel>(c) {
                world.despawn(c);
            }
        }
        let old_ground: Vec<Entity> = world.query::<TerrainGround>().filter(|(_, g)| g.0 == e).map(|(x, _)| x).collect();
        for x in old_ground {
            world.despawn(x);
        }
        world.insert(e, BuiltTerrain(t.clone()));
        let at = world.get::<Transform>(e).copied().unwrap_or_default();
        for (k, mesh) in t.chunks(64).into_iter().enumerate() {
            let mesh_id = match renderer.add_mesh(&mesh) {
                Ok(m) => m,
                Err(err) => {
                    notes.push(format!("terrain chunk {k}: {err}"));
                    continue;
                }
            };
            let c = world.spawn_named(&format!("Terrain chunk {k}"), Transform::default());
            world.insert(c, FromModel);
            world.insert(c, Model { mesh: mesh_id, material: Material { color: t.color, roughness: 0.95, ..Material::default() } });
            let _ = world.set_parent(c, Some(e));
        }
        // Solid ground: one grid of heights (physics bodies can't have parents, so it sits on its own, where the
        // terrain is). The same points as the drawn chunks.
        let solid = world.spawn_named("Terrain ground", Transform { translation: at.translation, rotation: at.rotation, scale: at.scale });
        world.insert(solid, FromModel);
        world.insert(solid, TerrainGround(e));
        world.insert(solid, Body::Fixed);
        world.insert(solid, Shape::new(t.heights()));
    }
    // Ground pieces whose terrain went away go too.
    let orphans: Vec<Entity> = world.query::<TerrainGround>().filter(|(_, g)| !world.is_alive(g.0) || !world.has::<Terrain>(g.0) || world.get::<BuiltTerrain>(g.0).is_none_or(|b| world.get::<Terrain>(g.0) != Some(&b.0))).map(|(e, _)| e).collect();
    for o in orphans {
        world.despawn(o);
    }
    notes
}

/// On a terrain's solid ground pieces: which terrain they belong to.
#[derive(Clone, Copy, Debug)]
pub struct TerrainGround(pub Entity);
