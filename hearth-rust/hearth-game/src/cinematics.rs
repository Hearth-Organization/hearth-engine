//! Cinematics (Maestro): a cutscene saved in the level. Camera shots cut between cameras, things are moved and
//! turned between keys, and console lines run at their moments (a sound, a door, a line of dialogue). Any number in
//! any saved component can have a track too (a lamp dimming, a door's hinge motor): `ValueTrack`.

use glam::{EulerRot, Quat, Vec3};
use hearth_world::{Entity, Name, Time, Transform, World};
use serde::{Deserialize, Serialize};

use crate::tweens::Ease;
use crate::View;

/// From this moment, the picture is seen through this camera (by its name).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shot {
    pub at: f32,
    pub camera: String,
}

/// Where a thing is at a moment: position (relative to its parent), turn in degrees, and how it gets to the next.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlaceKey {
    pub at: f32,
    pub position: Vec3,
    pub turn: Vec3,
    pub ease: Ease,
}

/// One thing's keys (the thing by its name).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MoveTrack {
    pub thing: String,
    pub keys: Vec<PlaceKey>,
}

/// A console line run at a moment ("play hum", "open gym-door").
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Moment {
    pub at: f32,
    pub line: String,
}

/// A number at a moment, eased into from the key before.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ValueKey {
    pub at: f32,
    pub value: f32,
    pub ease: Ease,
}

/// Changes one number of one component of a thing over time (Maestro's component tracks): the component by the name
/// levels save it under ("Lamp"), the number by its place in it ("intensity", "color.0" for the red of a colour).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ValueTrack {
    pub thing: String,
    pub component: String,
    pub field: String,
    pub keys: Vec<ValueKey>,
}

impl ValueTrack {
    /// The number at `t` (the first key's before it, the last key's after).
    pub fn value(&self, t: f32) -> Option<f32> {
        let mut keys: Vec<&ValueKey> = self.keys.iter().collect();
        keys.sort_by(|a, b| a.at.total_cmp(&b.at));
        let first = keys.first()?;
        if t <= first.at {
            return Some(first.value);
        }
        for pair in keys.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if t <= b.at {
                let k = b.ease.apply((t - a.at) / (b.at - a.at).max(1e-6));
                return Some(a.value + (b.value - a.value) * k);
            }
        }
        keys.last().map(|k| k.value)
    }
}

/// Sets a number inside a saved component's value ("color.0": the first of `color`). False when there's no number
/// there.
pub fn set_number(v: &mut serde_json::Value, field: &str, n: f32) -> bool {
    let mut at = v;
    for part in field.split('.').filter(|p| !p.is_empty()) {
        at = match at {
            serde_json::Value::Object(m) => match m.get_mut(part) {
                Some(x) => x,
                None => return false,
            },
            serde_json::Value::Array(a) => match part.parse::<usize>().ok().and_then(|i| a.get_mut(i)) {
                Some(x) => x,
                None => return false,
            },
            _ => return false,
        };
    }
    if !at.is_number() {
        return false;
    }
    *at = serde_json::json!(n);
    true
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cinematic {
    /// Seconds.
    pub length: f32,
    pub shots: Vec<Shot>,
    pub tracks: Vec<MoveTrack>,
    pub moments: Vec<Moment>,
    /// Numbers in components changed over time.
    pub values: Vec<ValueTrack>,
    pub time: f32,
    /// Plays when the game runs.
    pub playing: bool,
    pub looping: bool,
}

impl Default for Cinematic {
    fn default() -> Cinematic {
        Cinematic { length: 10.0, shots: Vec::new(), tracks: Vec::new(), moments: Vec::new(), values: Vec::new(), time: 0.0, playing: false, looping: false }
    }
}

/// The camera the picture is seen through, when a cinematic has cut to one (else the first camera).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ActiveCamera(pub Option<Entity>);

fn turn(deg: Vec3) -> Quat {
    Quat::from_euler(EulerRot::XYZ, deg.x.to_radians(), deg.y.to_radians(), deg.z.to_radians())
}

impl MoveTrack {
    /// Where the thing is at `t` (between keys, eased), or None with no keys.
    pub fn place(&self, t: f32) -> Option<(Vec3, Quat)> {
        let first = self.keys.first()?;
        if t <= first.at || self.keys.len() == 1 {
            return Some((first.position, turn(first.turn)));
        }
        for w in self.keys.windows(2) {
            let (a, b) = (w[0], w[1]);
            if t < b.at {
                let k = a.ease.apply((t - a.at) / (b.at - a.at).max(1e-6));
                return Some((a.position.lerp(b.position, k), turn(a.turn).slerp(turn(b.turn), k)));
            }
        }
        self.keys.last().map(|k| (k.position, turn(k.turn)))
    }

    /// Puts a key at `at` (replacing one within a twentieth of a second), keeping them in order.
    pub fn set_key(&mut self, key: PlaceKey) {
        self.keys.retain(|k| (k.at - key.at).abs() > 0.05);
        self.keys.push(key);
        self.keys.sort_by(|a, b| a.at.total_cmp(&b.at));
    }
}

impl Cinematic {
    /// The shot at `t`: the camera's name.
    pub fn shot_at(&self, t: f32) -> Option<&str> {
        self.shots.iter().filter(|s| s.at <= t + 1e-4).max_by(|a, b| a.at.total_cmp(&b.at)).map(|s| s.camera.as_str())
    }

    /// Puts a key for a thing (making its track when it has none).
    pub fn key(&mut self, thing: &str, key: PlaceKey) {
        match self.tracks.iter_mut().find(|t| t.thing == thing) {
            Some(t) => t.set_key(key),
            None => self.tracks.push(MoveTrack { thing: thing.to_string(), keys: vec![key] }),
        }
    }

    pub fn add_shot(&mut self, at: f32, camera: &str) {
        self.shots.retain(|s| (s.at - at).abs() > 0.05);
        self.shots.push(Shot { at, camera: camera.to_string() });
        self.shots.sort_by(|a, b| a.at.total_cmp(&b.at));
    }
}

fn named(w: &World, name: &str) -> Option<Entity> {
    w.query::<Name>().find(|(_, n)| n.0 == name).map(|(e, _)| e)
}

/// Puts everything where the cinematic has it at `t`, and returns the camera it's seen through then.
pub fn apply(w: &mut World, c: &Cinematic, t: f32) -> Option<Entity> {
    for track in &c.tracks {
        let (Some(e), Some((p, r))) = (named(w, &track.thing), track.place(t)) else { continue };
        if let Some(tr) = w.get_mut::<Transform>(e) {
            tr.translation = p;
            tr.rotation = r;
        }
    }
    if !c.values.is_empty() {
        let reg = crate::levels::registry();
        for track in &c.values {
            let (Some(e), Some(n)) = (named(w, &track.thing), track.value(t)) else { continue };
            let mut comps = reg.save_one(w, e);
            let Some(mut v) = comps.remove(&track.component) else { continue };
            if set_number(&mut v, &track.field, n) {
                let mut one = serde_json::Map::new();
                one.insert(track.component.clone(), v);
                let _ = reg.load_some(w, e, &one);
            }
        }
    }
    c.shot_at(t).and_then(|name| named(w, name)).filter(|&e| w.has::<View>(e))
}

/// The system (Game::new adds it to `update`): plays the cinematics that are playing.
pub fn system(w: &mut World) {
    let dt = w.resource::<Time>().map(|t| t.delta).unwrap_or(0.0);
    let list: Vec<(Entity, Cinematic)> = w.query::<Cinematic>().filter(|(_, c)| c.playing).map(|(e, c)| (e, c.clone())).collect();
    for (e, mut c) in list {
        let before = c.time;
        c.time += dt;
        let mut lines: Vec<String> = c.moments.iter().filter(|m| m.at > before - if before == 0.0 { 1e-6 } else { 0.0 } && m.at <= c.time).map(|m| m.line.clone()).collect();
        if c.time >= c.length {
            if c.looping {
                c.time = c.time.rem_euclid(c.length.max(1e-3));
                lines.extend(c.moments.iter().filter(|m| m.at <= c.time).map(|m| m.line.clone()));
            } else {
                c.time = c.length;
                c.playing = false;
            }
        }
        let cam = apply(w, &c, c.time);
        w.insert_resource(ActiveCamera(if c.playing { cam } else { None }));
        if let Some(x) = w.get_mut::<Cinematic>(e) {
            *x = c;
        }
        for l in lines {
            crate::console::run(w, &l);
        }
    }
}

/// Renders a cinematic to a film (H.264, `fps` pictures a second, `width` by `height`, both even) at `path`, from its
/// start to its end, through its shots' cameras. The renderer's picture size is put back after. Gives back how many
/// pictures it made.
pub fn render_movie(w: &mut World, renderer: &mut hearth_render::Renderer, cinematic: Entity, fps: f32, size: (u32, u32), path: &std::path::Path) -> Result<u64, String> {
    let c = w.get::<Cinematic>(cinematic).cloned().ok_or("that isn't a cinematic")?;
    let (width, height) = (size.0 & !1, size.1 & !1);
    let mut rec = hearth_video::Recorder::new(width as usize, height as usize)?;
    let before = (renderer.width, renderer.height);
    renderer.resize_picture(width, height);
    let mut scene = hearth_render::Scene::default();
    let frames = ((c.length * fps.max(1.0)).ceil() as u64).max(1);
    let mut result = Ok(());
    for k in 0..frames {
        let t = (k as f32 / fps.max(1.0)).min(c.length);
        let cam = apply(w, &c, t);
        w.insert_resource(ActiveCamera(cam));
        w.update_transforms();
        crate::extract(w, &mut scene);
        scene.time = t;
        match renderer.render(&scene) {
            Ok(rgba) => {
                if let Err(e) = rec.add(&rgba) {
                    result = Err(e);
                    break;
                }
            }
            Err(e) => {
                result = Err(e);
                break;
            }
        }
    }
    w.insert_resource(ActiveCamera(None));
    renderer.resize_picture(before.0, before.1);
    result?;
    rec.save(path)?;
    Ok(rec.frames)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn things_move_between_keys_and_shots_cut() {
        let mut c = Cinematic::default();
        c.key("Door", PlaceKey { at: 0.0, position: Vec3::ZERO, turn: Vec3::ZERO, ease: Ease::Linear });
        c.key("Door", PlaceKey { at: 2.0, position: Vec3::new(0.0, 0.0, 2.0), turn: Vec3::new(0.0, 0.0, 90.0), ease: Ease::Linear });
        c.key("Door", PlaceKey { at: 2.02, position: Vec3::new(0.0, 0.0, 4.0), turn: Vec3::ZERO, ease: Ease::Linear });
        assert_eq!(c.tracks[0].keys.len(), 2, "a key that close replaces the one there");
        let (p, _) = c.tracks[0].place(1.01).unwrap();
        assert!((p.z - 2.0).abs() < 1e-3, "halfway between 0 and the key at 2.02 s (z 4): {p}");
        c.add_shot(0.0, "Wide");
        c.add_shot(3.0, "Close");
        assert_eq!(c.shot_at(0.0), Some("Wide"));
        assert_eq!(c.shot_at(2.9), Some("Wide"));
        assert_eq!(c.shot_at(3.0), Some("Close"));
        let back: Cinematic = serde_json::from_value(serde_json::to_value(&c).unwrap()).unwrap();
        assert_eq!(back, c);
    }
}
