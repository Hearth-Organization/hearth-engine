//! Models from files into the world: each node becomes an entity (with its name, place and parent), meshes
//! become Models, glTF lights become Lamps and Suns.

use std::path::Path;

use hearth_assets::{LightAsset, ModelFile};
use hearth_render::{Material, Renderer};
use hearth_world::{Entity, Transform, World};

use crate::{Lamp, Model, SunLight};

/// Reads a model file (.gltf or .glb) and puts it into the world at `at`. Gives back the model's top entity.
pub fn load_model(world: &mut World, renderer: &mut Renderer, path: &Path, at: Transform) -> Result<(Entity, Vec<String>), String> {
    let file = hearth_assets::load(path)?;
    let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Model").to_string();
    spawn_model(world, renderer, &file, &name, at)
}

/// Puts a model that's already read into the world. Its meshes and textures go onto the graphics card (each
/// time: share one spawned model with `hearth_world` prefabs to place many).
pub fn spawn_model(world: &mut World, renderer: &mut Renderer, file: &ModelFile, name: &str, at: Transform) -> Result<(Entity, Vec<String>), String> {
    let mut notes = file.notes.clone();
    let mut textures = Vec::new();
    for (i, img) in file.images.iter().enumerate() {
        match renderer.add_texture(&img.rgba, img.width, img.height) {
            Ok(t) => textures.push(Some(t)),
            Err(e) => {
                notes.push(format!("image {i} wouldn't load: {e}"));
                textures.push(None);
            }
        }
    }
    let materials: Vec<Material> = file
        .materials
        .iter()
        .map(|m| Material { color: m.color, metallic: m.metallic, roughness: m.roughness, emissive: m.emissive, texture: m.texture.and_then(|t| textures.get(t).copied().flatten()) })
        .collect();
    let mut meshes = Vec::new();
    for m in &file.meshes {
        let mut parts = Vec::new();
        for (k, (data, material)) in m.parts.iter().enumerate() {
            match renderer.add_mesh(data) {
                Ok(id) => parts.push(Model { mesh: id, material: material.and_then(|i| materials.get(i).copied()).unwrap_or_default() }),
                Err(e) => notes.push(format!("mesh \"{}\" part {k} wouldn't load: {e}", m.name)),
            }
        }
        meshes.push(parts);
    }
    let root = world.spawn_named(name, at);
    // glTF is Y-up; this turns it Z-up.
    let upright = world.spawn_named("Upright", Transform { rotation: ModelFile::UP_FIX, ..Transform::default() });
    world.set_parent(upright, Some(root))?;
    let mut todo: Vec<(usize, Entity, u32)> = file.roots.iter().map(|&n| (n, upright, 0)).collect();
    while let Some((n, parent, depth)) = todo.pop() {
        let Some(node) = file.nodes.get(n) else { continue };
        if depth > 64 {
            notes.push("the model's node tree is too deep (or loops); the rest is left out".into());
            continue;
        }
        let label = if node.name.is_empty() { format!("Node {n}") } else { node.name.clone() };
        let e = world.spawn_named(&label, Transform { translation: node.translation, rotation: node.rotation, scale: node.scale });
        world.set_parent(e, Some(parent))?;
        if let Some(parts) = node.mesh.and_then(|m| meshes.get(m)) {
            for (k, part) in parts.iter().enumerate() {
                if k == 0 {
                    world.insert(e, *part);
                } else {
                    let extra = world.spawn_named(&format!("{label} part {k}"), Transform::default());
                    world.set_parent(extra, Some(e))?;
                    world.insert(extra, *part);
                }
            }
        }
        match node.light {
            Some(LightAsset::Sun { color, intensity }) => world.insert(e, SunLight { color, intensity }),
            Some(LightAsset::Lamp { color, intensity, range }) => world.insert(e, Lamp { color, intensity, range }),
            None => {}
        }
        todo.extend(node.children.iter().map(|&c| (c, e, depth + 1)));
    }
    Ok((root, notes))
}
