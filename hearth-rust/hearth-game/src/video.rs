//! Films on screens in the game (O3DE's VideoPlaybackFramework): a `VideoScreen` on something with a model (a TV,
//! a projector screen, a monitor in the Foundation's base) plays an H.264 film (.mp4 or .h264) onto it, at the
//! film's own speed, glowing like a screen. The window decodes and uploads it each frame (`upload`).

use std::collections::HashMap;

use hearth_render::{Renderer, TextureId};
use hearth_video::Video;
use hearth_world::{Entity, Time, World};
use serde::{Deserialize, Serialize};

/// Saved in levels.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VideoScreen {
    /// The film (relative to the game's folder).
    pub file: String,
    pub looping: bool,
    pub playing: bool,
    /// How brightly it glows (0: lit by the room like a poster).
    pub glow: f32,
}

impl Default for VideoScreen {
    fn default() -> VideoScreen {
        VideoScreen { file: String::new(), looping: true, playing: true, glow: 1.0 }
    }
}

struct Playing {
    file: String,
    video: Option<Video>,
    texture: Option<TextureId>,
}

/// The films playing (a world resource the window keeps).
#[derive(Default)]
pub struct Videos {
    playing: HashMap<Entity, Playing>,
}

/// Opens, plays on and uploads every screen's film (the window calls this each frame). Gives back what went wrong.
pub fn upload(w: &mut World, renderer: &mut Renderer) -> Vec<String> {
    let screens: Vec<(Entity, VideoScreen)> = w.query::<VideoScreen>().map(|(e, s)| (e, s.clone())).collect();
    if screens.is_empty() && w.resource::<Videos>().is_none() {
        return Vec::new();
    }
    let mut notes = Vec::new();
    let mut v = w.remove_resource::<Videos>().unwrap_or_default();
    v.playing.retain(|e, p| screens.iter().any(|(x, s)| x == e && s.file == p.file));
    let dt = w.resource::<Time>().map(|t| t.delta as f64).unwrap_or(0.0);
    let folder = w.resource::<crate::streaming::Streaming>().map(|s| s.folder.clone()).unwrap_or_else(|| ".".into());
    for (e, screen) in screens {
        if screen.file.is_empty() {
            continue;
        }
        let p = v.playing.entry(e).or_insert_with(|| {
            let video = match Video::open(&folder.join(&screen.file), 30.0) {
                Ok(v) => Some(v),
                Err(err) => {
                    notes.push(format!("{}: {err}", screen.file));
                    None
                }
            };
            Playing { file: screen.file.clone(), video, texture: None }
        });
        let Some(video) = p.video.as_mut() else { continue };
        video.looping = screen.looping;
        let changed = if screen.playing {
            match video.advance(dt) {
                Ok(c) => c,
                Err(err) => {
                    notes.push(format!("{}: {err}", screen.file));
                    p.video = None;
                    continue;
                }
            }
        } else {
            false
        };
        if p.texture.is_none() {
            match renderer.add_video_texture(video.width as u32, video.height as u32) {
                Ok(t) => p.texture = Some(t),
                Err(err) => {
                    notes.push(format!("{}: {err}", screen.file));
                    continue;
                }
            }
        }
        let Some(tex) = p.texture else { continue };
        if changed || video.frames == 1 {
            if let Err(err) = renderer.update_video_texture(tex, video.rgba()) {
                notes.push(format!("{}: {err}", screen.file));
            }
        }
        // The screen's model shows the film (and glows with it).
        if let Some(m) = w.get_mut::<crate::Model>(e) {
            m.material.texture = Some(tex);
            m.material.color = [1.0, 1.0, 1.0, 1.0];
            m.material.emissive_map = (screen.glow > 0.0).then_some(tex);
            m.material.emissive = [screen.glow.max(0.0); 3];
        }
    }
    w.insert_resource(v);
    notes
}
