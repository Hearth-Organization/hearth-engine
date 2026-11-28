//! Animation clips from model files, played on the model's own bone entities.

use hearth_assets::{AnimationAsset, Property};
use hearth_world::{Time, Transform, World};
use serde::{Deserialize, Serialize};

use crate::models::ModelNodes;

/// Plays a clip on a model (put it on the model's top entity, the one with the file). Saved in levels.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Animator {
    /// The clip's name (empty: the file's first clip).
    pub clip: String,
    /// Seconds into the clip.
    pub time: f32,
    /// 1 = normal speed, 2 = twice as fast, -1 = backwards.
    pub speed: f32,
    pub looping: bool,
    pub playing: bool,
}

impl Default for Animator {
    fn default() -> Animator {
        Animator { clip: String::new(), time: 0.0, speed: 1.0, looping: true, playing: true }
    }
}

impl Animator {
    pub fn play(clip: &str) -> Animator {
        Animator { clip: clip.to_string(), ..Animator::default() }
    }

    /// The system (Game::new adds it to `update`): moves clips on and sets the bones from them.
    pub fn system(w: &mut World) {
        let dt = w.resource::<Time>().map(|t| t.delta).unwrap_or(0.0);
        let models: Vec<_> = w.query::<Animator>().map(|(e, _)| e).collect();
        for e in models {
            let Some(nodes) = w.get::<ModelNodes>(e).cloned() else { continue };
            let Some(a) = w.get_mut::<Animator>(e) else { continue };
            let clip = if a.clip.is_empty() { nodes.clips.first() } else { nodes.clips.iter().find(|c| c.name == a.clip) };
            let Some(clip) = clip else { continue };
            if a.playing {
                a.time += dt * a.speed;
            }
            let length = clip.length.max(1e-4);
            if a.looping {
                a.time = a.time.rem_euclid(length);
            } else if a.time >= length || a.time <= 0.0 {
                a.time = a.time.clamp(0.0, length);
            }
            let time = a.time;
            pose(w, &nodes, clip, time);
        }
    }
}

/// Sets the model's nodes to where the clip has them at `time`.
pub fn pose(w: &mut World, nodes: &ModelNodes, clip: &AnimationAsset, time: f32) {
    for ch in &clip.channels {
        let Some(Some(e)) = nodes.nodes.get(ch.node) else { continue };
        let v = AnimationAsset::sample(ch, time);
        if let Some(t) = w.get_mut::<Transform>(*e) {
            match ch.property {
                Property::Translation => t.translation = glam::Vec3::new(v[0], v[1], v[2]),
                Property::Rotation => t.rotation = glam::Quat::from_array(v).normalize(),
                Property::Scale => t.scale = glam::Vec3::new(v[0], v[1], v[2]),
            }
        }
    }
}
