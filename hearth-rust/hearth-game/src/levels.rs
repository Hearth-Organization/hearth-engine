//! Levels: a whole place in one file (every entity's name, place, parent, models, lights, camera, physics and
//! sounds, and how the place looks). Saved safely (hearth-save: written whole or not at all, with a backup).

use std::path::Path;

use hearth_render::Renderer;
use hearth_world::scene::Registry;
use hearth_world::{Entity, World};
use serde_json::Value;

use crate::models::{resolve, FromModel, ModelRef, Primitive};
use crate::{Environment, Fly, Hidden, Lamp, SunLight, View};

/// Every component a Hearth level saves. A game adds its own with `registry.add::<T>("Name")`.
pub fn registry() -> Registry {
    let mut r = Registry::new();
    r.add::<ModelRef>("Model");
    r.add::<Primitive>("Primitive");
    r.add::<crate::Animator>("Animator");
    r.add::<crate::animation::AnimEvents>("AnimEvents");
    r.add::<crate::generated::GeneratedLevel>("GeneratedLevel");
    r.add::<crate::AnimGraph>("AnimGraph");
    r.add::<crate::motion_matching::MotionMatching>("MotionMatching");
    r.add::<crate::ragdoll::Ragdoll>("Ragdoll");
    r.add::<crate::Walker>("Walker");
    r.add::<crate::ParticleEmitter>("Particles");
    r.add::<crate::fx::Fx>("Fx");
    r.add::<crate::rails::Track>("Track");
    r.add::<crate::foliage::Plants>("Plants");
    r.add::<crate::rails::RailVehicle>("Rail vehicle");
    r.add::<crate::Terrain>("Terrain");
    r.add::<crate::FogBox>("FogBox");
    r.add::<crate::cloth::Cloth>("Cloth");
    r.add::<crate::hair::Hair>("Hair");
    r.add::<crate::vmc::LiveLink>("LiveLink");
    r.add::<crate::rig::ControlRig>("ControlRig");
    r.add::<crate::worn_cloth::WornCloth>("WornCloth");
    r.add::<crate::video::VideoScreen>("VideoScreen");
    r.add::<crate::streaming::StreamedLevel>("StreamedLevel");
    r.add::<crate::world_grid::WorldGrid>("WorldGrid");
    r.add::<crate::world_grid::DataLayer>("DataLayer");
    r.add::<crate::world_grid::AlwaysLoaded>("AlwaysLoaded");
    r.add::<crate::pcg::PcgGraph>("PcgGraph");
    r.add::<crate::trees::GrownTree>("GrownTree");
    r.add::<crate::WhiteBox>("WhiteBox");
    r.add::<crate::destruction::Destructible>("Destructible");
    r.add::<crate::materials::UseMaterial>("UseMaterial");
    r.add::<crate::Stain>("Stain");
    r.add::<crate::Prefab>("Prefab");
    r.add::<crate::Tweens>("Tweens");
    r.add::<crate::scripting::Script>("Script");
    r.add::<crate::combat::Combatant>("Combatant");
    r.add::<crate::Cinematic>("Cinematic");
    r.add::<crate::FirstPerson>("FirstPerson");
    r.add::<View>("View");
    r.add::<crate::Follow>("Follow");
    r.add::<crate::Orbit>("Orbit");
    r.add::<crate::Shake>("Shake");
    r.add::<Fly>("Fly");
    r.add::<SunLight>("Sun");
    r.add::<Lamp>("Lamp");
    r.add::<crate::view::Flicker>("Flicker");
    r.add::<crate::canvas::ShowCanvas>("ShowCanvas");
    r.add::<Hidden>("Hidden");
    r.add::<hearth_physics::Body>("Body");
    r.add::<hearth_physics::Shape>("Shape");
    r.add::<hearth_physics::Joint>("Joint");
    r.add::<hearth_physics::ForceRegion>("ForceRegion");
    r.add::<hearth_audio::Emitter>("Sound");
    r.add::<hearth_audio::Listener>("Listener");
    r.add::<crate::net::ControlledBy>("ControlledBy");
    r.add::<crate::net::Relevance>("Relevance");
    r.add::<crate::animation::TwoBoneIk>("TwoBoneIk");
    r.add::<crate::animation::ChainIk>("ChainIk");
    r.add::<crate::animation::LookAt>("LookAt");
    r
}

/// The project's names for its own collision layers (`collision-layers.json` in its folder). None there: just
/// Hearth's. A broken file is a note, and Hearth's names are used.
pub fn layer_names(folder: &Path) -> (hearth_physics::layers::Names, Option<String>) {
    let file = folder.join("collision-layers.json");
    match hearth_save::load(&file) {
        hearth_save::Loaded::Good(v) | hearth_save::Loaded::FromBackup(v) => match serde_json::from_value(v) {
            Ok(n) => (n, None),
            Err(e) => (Default::default(), Some(format!("{}: the layer names are broken ({e})", file.display()))),
        },
        hearth_save::Loaded::Missing => (Default::default(), None),
        hearth_save::Loaded::Broken(why) => (Default::default(), Some(why)),
    }
}

/// The world as a level (models' insides left out: they come from their files).
pub fn save(world: &World, registry: &Registry) -> Value {
    // What the world grid streamed in comes from its cells' files, so it isn't saved here either.
    let mut level = registry.save_where(world, |e| !world.has::<FromModel>(e) && !crate::world_grid::made_by_grid(world, e) && !crate::pcg::made_by_pcg(world, e));
    // A huge world moved its origin: the positions are from there (saved with them, so they load where they were).
    let o = world.origin();
    if o != glam::DVec3::ZERO {
        level["origin"] = serde_json::json!([o.x, o.y, o.z]);
    }
    if let Some(env) = world.resource::<Environment>() {
        level["environment"] = serde_json::to_value(env).unwrap_or(Value::Null);
    }
    // The mixer and the music.
    if let (Some(m), Some(music)) = (world.resource::<hearth_audio::Mixer>(), world.resource::<hearth_audio::Music>()) {
        level["sound"] = serde_json::json!({ "mixer": m, "music": music });
    }
    level
}

pub fn save_file(world: &World, registry: &Registry, path: &Path) -> Result<(), String> {
    let text = serde_json::to_string_pretty(&save(world, registry)).map_err(|e| e.to_string())?;
    hearth_save::write_atomic(path, text.as_bytes())
}

/// Adds a level to the world: its entities, then each model from its file (from `folder` when the path is
/// relative), each file read and uploaded once. Gives back the new entities and what went wrong along the way
/// (a missing model file is a note, not a failure: the rest of the level still loads).
pub fn load(world: &mut World, renderer: &mut Renderer, registry: &Registry, level: &Value, folder: &Path) -> Result<(Vec<Entity>, Vec<String>), String> {
    let (ids, notes) = load_ids(world, renderer, registry, level, folder)?;
    let mut made: Vec<Entity> = ids.into_values().collect();
    made.sort_by_key(|e| e.index);
    Ok((made, notes))
}

/// Like `load`, giving the new entities by the ids they were saved with (an entity's saved id is its index
/// when it was saved, so an editor can find its selection again after undo).
pub fn load_ids(world: &mut World, renderer: &mut Renderer, registry: &Registry, level: &Value, folder: &Path) -> Result<(std::collections::HashMap<u64, Entity>, Vec<String>), String> {
    let (ids, mut notes) = registry.load(world, level)?;
    if let Some(o) = level.get("origin").and_then(|v| v.as_array()).filter(|a| a.len() == 3) {
        let n = |i: usize| o[i].as_f64().unwrap_or(0.0);
        world.insert_resource(hearth_world::Origin(glam::DVec3::new(n(0), n(1), n(2))));
    }
    if let Some(env) = level.get("environment").filter(|v| !v.is_null()) {
        match serde_json::from_value::<Environment>(env.clone()) {
            Ok(env) => world.insert_resource(env),
            Err(e) => notes.push(format!("the level's look (sky, light) is broken ({e}); the usual one is used")),
        }
    }
    if let Some(sound) = level.get("sound").filter(|v| !v.is_null()) {
        match serde_json::from_value::<hearth_audio::Mixer>(sound.get("mixer").cloned().unwrap_or_else(|| serde_json::json!({}))) {
            Ok(m) => world.insert_resource(m),
            Err(e) => notes.push(format!("the level's mixing is broken ({e}); the usual one is used")),
        }
        match serde_json::from_value::<hearth_audio::Music>(sound.get("music").cloned().unwrap_or_else(|| serde_json::json!({}))) {
            Ok(m) => world.insert_resource(m),
            Err(e) => notes.push(format!("the level's music is broken ({e}); none plays")),
        }
    }
    notes.append(&mut resolve(world, renderer, folder));
    world.update_transforms();
    Ok((ids, notes))
}

pub fn load_file(world: &mut World, renderer: &mut Renderer, registry: &Registry, path: &Path) -> Result<(Vec<Entity>, Vec<String>), String> {
    let level = match hearth_save::load(path) {
        hearth_save::Loaded::Good(v) => v,
        hearth_save::Loaded::FromBackup(v) => v,
        hearth_save::Loaded::Missing => return Err(format!("there's no level at {}", path.display())),
        hearth_save::Loaded::Broken(why) => return Err(why),
    };
    load(world, renderer, registry, &level, path.parent().unwrap_or(Path::new(".")))
}
