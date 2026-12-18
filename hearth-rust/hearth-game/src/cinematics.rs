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
    /// What it shows ("Briefing room, slow push in").
    #[serde(default)]
    pub name: String,
    /// The camera moves forward this many metres over the shot (back when negative): a push in or pull out.
    #[serde(default)]
    pub push: f32,
    /// The lens in millimetres (35 mm, 50 mm; 0: the camera's own field of view).
    #[serde(default)]
    pub lens: f32,
}

/// A line from Voice Studio said from `at`: its scene and id there, who and which line ("Halvorsen 3"), its words
/// (the subtitles) and its recording (from the project's folder), and how long it is.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VoiceClip {
    pub at: f32,
    pub scene: String,
    pub id: String,
    pub name: String,
    pub text: String,
    pub file: String,
    pub length: f32,
}

/// A sound file played from `at` (room tone, an alarm far away), shown for `length`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SoundClip {
    pub at: f32,
    pub length: f32,
    pub name: String,
    pub file: String,
}

/// What lamps do for a while.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LightEffect {
    #[default]
    Flicker,
    Off,
    Dim,
}

/// Lamps whose names have `lamps` in them (every lamp when it's empty) flicker, go out or dim from `at` for `length`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LightClip {
    pub at: f32,
    pub length: f32,
    pub name: String,
    pub effect: LightEffect,
    pub lamps: String,
}

/// The project's folder (voice lines and sound files are named from it). `launch::prepare` and the editor put it in.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProjectFolder(pub std::path::PathBuf);

/// The words being said now (a cinematic's voice line), drawn at the bottom of the screen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Subtitles(pub Option<String>);

/// A shot's push and lens, on the camera while the shot shows (not saved).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ShotLook {
    pub forward: f32,
    pub fov: Option<f32>,
}

/// The vertical field of view (degrees) of a lens in millimetres, on a full-frame camera (24 mm tall).
pub fn lens_fov(mm: f32) -> f32 {
    (2.0 * (12.0 / mm.max(1.0)).atan()).to_degrees()
}

/// Lamps' own brightness, kept while a light clip changes them (put back after).
#[derive(Clone, Debug, Default)]
pub struct LampsBefore(pub std::collections::HashMap<Entity, f32>);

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
    /// Voice Studio's lines, sound files, and what the lamps do.
    pub voices: Vec<VoiceClip>,
    pub sounds: Vec<SoundClip>,
    pub lights: Vec<LightClip>,
    /// Characters' animation (Sequencer's skeletal animation track): clips placed on the timeline per thing.
    pub animations: Vec<AnimTrack>,
    pub time: f32,
    /// Plays when the game runs.
    pub playing: bool,
    pub looping: bool,
    /// The movie render's lens: depth of field and motion blur by averaging several pictures per frame.
    pub lens: hearth_render::MovieLens,
    /// The movie render makes a vertical (9:16) film beside the landscape one, from the same render (the owner's
    /// rule: every video in both shapes).
    pub vertical: bool,
}

impl Default for Cinematic {
    fn default() -> Cinematic {
        Cinematic { length: 10.0, shots: Vec::new(), tracks: Vec::new(), moments: Vec::new(), values: Vec::new(), voices: Vec::new(), sounds: Vec::new(), lights: Vec::new(), animations: Vec::new(), time: 0.0, playing: false, looping: false, lens: hearth_render::MovieLens::default(), vertical: true }
    }
}

/// A clip placed on a cinematic's timeline for one character: from `at` for `length` seconds, starting `start`
/// seconds into the clip, at `speed`, mixed in from the clip before it over `blend` seconds (a crossfade where
/// they overlap), looping the clip if it's shorter than its place.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AnimSection {
    pub clip: String,
    pub at: f32,
    pub length: f32,
    pub start: f32,
    pub speed: f32,
    pub blend: f32,
    pub looping: bool,
}

impl Default for AnimSection {
    fn default() -> AnimSection {
        AnimSection { clip: String::new(), at: 0.0, length: 1.0, start: 0.0, speed: 1.0, blend: 0.0, looping: true }
    }
}

/// One character's clips on the timeline (its name, as other tracks).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AnimTrack {
    pub thing: String,
    pub sections: Vec<AnimSection>,
}

impl AnimTrack {
    /// What plays at `t`: each section on and how much (they add up to 1), with the time into its clip.
    pub fn weights(&self, t: f32, clip_length: impl Fn(&str) -> f32) -> Vec<(usize, f32, f32)> {
        let mut on: Vec<(usize, f32, f32)> = Vec::new();
        for (k, s) in self.sections.iter().enumerate() {
            if t < s.at || t > s.at + s.length {
                continue;
            }
            let len = clip_length(&s.clip).max(1e-3);
            let raw = s.start + (t - s.at) * s.speed;
            let time = if s.looping { raw.rem_euclid(len) } else { raw.clamp(0.0, len) };
            let fade = if s.blend > 0.0 { ((t - s.at) / s.blend).clamp(0.0, 1.0) } else { 1.0 };
            // Fading in takes its share from what was on before it.
            for o in &mut on {
                o.1 *= 1.0 - fade;
            }
            on.push((k, fade, time));
        }
        let total: f32 = on.iter().map(|o| o.1).sum();
        if total > 0.0 {
            for o in &mut on {
                o.1 /= total;
            }
        }
        on.retain(|o| o.1 > 1e-4);
        on
    }
}

/// Poses each character with an animation track at `t` (its clips by name from its model, mixed where they blend).
pub fn apply_animations(w: &mut World, c: &Cinematic, t: f32) -> Vec<String> {
    let mut notes = Vec::new();
    for track in &c.animations {
        let Some(e) = named(w, &track.thing) else {
            notes.push(format!("the cinematic animates {:?}, which isn't in the level", track.thing));
            continue;
        };
        let Some(nodes) = w.get::<crate::ModelNodes>(e).cloned() else {
            notes.push(format!("{:?} isn't a model with a skeleton to animate", track.thing));
            continue;
        };
        let clip = |name: &str| nodes.clips.iter().find(|c| c.name == name);
        let on = track.weights(t, |name| clip(name).map(|c| c.length).unwrap_or(1.0));
        let mut pose: Option<(crate::animation::Pose, f32)> = None;
        for (k, weight, time) in on {
            let s = &track.sections[k];
            let Some(asset) = clip(&s.clip) else {
                notes.push(format!("{:?} has no clip called {:?}", track.thing, s.clip));
                continue;
            };
            let p = crate::animation::sample_pose(asset, time);
            pose = Some(match pose {
                None => (p, weight),
                Some((acc, w_acc)) => {
                    let total = w_acc + weight;
                    (crate::animation::mix(&acc, &p, weight / total.max(1e-6)), total)
                }
            });
        }
        if let Some((p, _)) = pose {
            crate::animation::pose_mixed(w, &nodes, &p);
        }
    }
    notes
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
        self.shots.push(Shot { at, camera: camera.to_string(), name: String::new(), push: 0.0, lens: 0.0 });
        self.shots.sort_by(|a, b| a.at.total_cmp(&b.at));
    }
}

fn named(w: &World, name: &str) -> Option<Entity> {
    w.query::<Name>().find(|(_, n)| n.0 == name).map(|(e, _)| e)
}

/// Puts everything where the cinematic has it at `t`, and returns the camera it's seen through then.
pub fn apply(w: &mut World, c: &Cinematic, t: f32) -> Option<Entity> {
    if !c.animations.is_empty() {
        let _ = apply_animations(w, c, t);
    }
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
    // Lamps: flickering, out or dimmed while a light clip is on them; their own brightness back after.
    let mut before = w.remove_resource::<LampsBefore>().unwrap_or_default();
    let lamps: Vec<(Entity, String)> = w.query::<crate::Lamp>().map(|(e, _)| (e, w.get::<Name>(e).map(|n| n.0.to_lowercase()).unwrap_or_default())).collect();
    for (e, name) in lamps {
        let mut k = 1.0f32;
        let mut touched = false;
        for l in c.lights.iter().filter(|l| t >= l.at && t < l.at + l.length && (l.lamps.is_empty() || name.contains(&l.lamps.to_lowercase()))) {
            touched = true;
            k *= match l.effect {
                LightEffect::Flicker => crate::view::flicker_at(e.index, 3.0, 0.9, t as f64),
                LightEffect::Off => 0.0,
                LightEffect::Dim => 0.35,
            };
        }
        let Some(now) = w.get::<crate::Lamp>(e).map(|l| l.intensity) else { continue };
        if touched {
            let base = *before.0.entry(e).or_insert(now);
            if let Some(l) = w.get_mut::<crate::Lamp>(e) {
                l.intensity = base * k;
            }
        } else if let Some(base) = before.0.remove(&e) {
            if let Some(l) = w.get_mut::<crate::Lamp>(e) {
                l.intensity = base;
            }
        }
    }
    if !before.0.is_empty() {
        w.insert_resource(before);
    }
    // The words being said.
    let words = c.voices.iter().find(|v| t >= v.at && t < v.at + v.length.max(0.5)).map(|v| v.text.clone()).filter(|s| !s.is_empty());
    w.insert_resource(Subtitles(words));
    // The shot's camera, pushing in (or out) over the shot, through its lens.
    let shot = c.shots.iter().enumerate().rev().find(|(_, s)| s.at <= t);
    let cam = shot.and_then(|(_, s)| named(w, &s.camera)).filter(|&e| w.has::<View>(e));
    let others: Vec<Entity> = w.query::<ShotLook>().map(|(e, _)| e).filter(|e| Some(*e) != cam).collect();
    for e in others {
        w.remove::<ShotLook>(e);
    }
    if let (Some(e), Some((k, s))) = (cam, shot) {
        let end = c.shots.get(k + 1).map(|n| n.at).unwrap_or(c.length).max(s.at + 1e-3);
        let along = ((t - s.at) / (end - s.at)).clamp(0.0, 1.0);
        let eased = along * along * (3.0 - 2.0 * along);
        w.insert(e, ShotLook { forward: s.push * eased, fov: (s.lens > 0.0).then(|| lens_fov(s.lens)) });
    }
    cam
}

/// Puts the lamps a cinematic changed back as they were, and clears its words and camera moves (when it stops).
pub fn settle(w: &mut World) {
    if let Some(before) = w.remove_resource::<LampsBefore>() {
        for (e, base) in before.0 {
            if let Some(l) = w.get_mut::<crate::Lamp>(e) {
                l.intensity = base;
            }
        }
    }
    w.insert_resource(Subtitles(None));
    let looks: Vec<Entity> = w.query::<ShotLook>().map(|(e, _)| e).collect();
    for e in looks {
        w.remove::<ShotLook>(e);
    }
}

/// The subtitles' layer: the words being said, at the bottom of the screen.
pub fn subtitles_layer(ui: &mut egui::Ui, w: &mut World) {
    // A cinematic's line, else what a script just said.
    let now = w.resource::<Time>().map(|t| t.elapsed).unwrap_or(0.0);
    let spoken = w.resource::<crate::scripting::Spoken>().filter(|s| now < s.until).map(|s| s.text.clone());
    let Some(text) = w.resource::<Subtitles>().and_then(|s| s.0.clone()).or(spoken) else { return };
    let rect = ui.ctx().content_rect();
    let font = egui::FontId::proportional((rect.height() / 36.0).clamp(14.0, 30.0));
    let g = ui.painter().layout(text, font, egui::Color32::WHITE, rect.width() * 0.7);
    let at = egui::pos2(rect.center().x - g.size().x / 2.0, rect.bottom() - rect.height() * 0.08 - g.size().y);
    let back = egui::Rect::from_min_size(at - egui::vec2(14.0, 8.0), g.size() + egui::vec2(28.0, 16.0));
    ui.painter().rect_filled(back, egui::CornerRadius::same(8), egui::Color32::from_rgba_unmultiplied(0, 0, 0, 190));
    ui.painter().galley(at, g, egui::Color32::WHITE);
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
        // Voice lines and sounds that start now (their files from the project's folder).
        let wrapped = c.time < before;
        let starts = |at: f32| if wrapped { at > before || at <= c.time } else { at > before - if before == 0.0 { 1e-6 } else { 0.0 } && at <= c.time };
        let root = w.resource::<ProjectFolder>().map(|f| f.0.clone()).unwrap_or_default();
        let path = |f: &str| if std::path::Path::new(f).is_absolute() { f.to_string() } else { root.join(f).to_string_lossy().into_owned() };
        let mut play: Vec<String> = c.voices.iter().filter(|v| starts(v.at) && !v.file.is_empty()).map(|v| format!("voice:{}", path(&v.file))).collect();
        play.extend(c.sounds.iter().filter(|s| starts(s.at) && !s.file.is_empty()).map(|s| format!("file:{}", path(&s.file))));
        for p in play {
            hearth_audio::events::play_later(w, &p, glam::Vec3::ZERO);
        }
        let cam = apply(w, &c, c.time);
        w.insert_resource(ActiveCamera(if c.playing { cam } else { None }));
        if !c.playing {
            settle(w);
        }
        if let Some(x) = w.get_mut::<Cinematic>(e) {
            *x = c;
        }
        for l in lines {
            crate::console::run(w, &l);
        }
    }
}

/// Renders a cinematic to a film (H.264, `fps` pictures a second, `width` by `height`, both even) at `path`, from its
/// start to its end, through its shots' cameras, with the cinematic's own lens (`Cinematic::lens`) but landscape
/// only. The renderer's picture size is put back after. Gives back how many pictures it made.
pub fn render_movie(w: &mut World, renderer: &mut hearth_render::Renderer, cinematic: Entity, fps: f32, size: (u32, u32), path: &std::path::Path) -> Result<u64, String> {
    render_movie_shapes(w, renderer, cinematic, fps, size, path, None).map(|m| m.frames)
}

/// What a movie render made.
#[derive(Clone, Debug, PartialEq)]
pub struct MovieMade {
    pub frames: u64,
    /// The vertical film, when one was made.
    pub vertical: Option<std::path::PathBuf>,
}

/// Renders a cinematic as `render_movie` does, and when `vertical` is given (and `Cinematic::vertical` is on) a
/// vertical film beside it from the same render: each frame is drawn once as an open-gate square holding both, the
/// landscape film its middle rows (`size`) and the vertical one its middle columns (`size` turned on its side).
/// Each frame is the average of `Cinematic::lens.samples` pictures: through a real lens's opening (depth of field)
/// and across the shutter's time (motion blur), the renderer's own lens effects and smoothing over time put aside.
pub fn render_movie_shapes(w: &mut World, renderer: &mut hearth_render::Renderer, cinematic: Entity, fps: f32, size: (u32, u32), path: &std::path::Path, vertical: Option<&std::path::Path>) -> Result<MovieMade, String> {
    use hearth_render::accum;
    let c = w.get::<Cinematic>(cinematic).cloned().ok_or("that isn't a cinematic")?;
    let vertical = vertical.filter(|_| c.vertical);
    // with both shapes the size given is the landscape one (wider than tall)
    let (width, height) = if vertical.is_some() { (size.0.max(size.1).max(2) & !1, size.0.min(size.1).max(2) & !1) } else { (size.0.max(2) & !1, size.1.max(2) & !1) };
    let mut rec = hearth_video::Recorder::new(width as usize, height as usize)?;
    let mut rec_v = match vertical {
        Some(_) => Some(hearth_video::Recorder::new(height as usize, width as usize)?),
        None => None,
    };
    let before = (renderer.width, renderer.height);
    // both shapes: one square picture holding them; else the landscape frame alone
    let side = accum::open_gate(width, height, 60.0).0;
    let (pw, ph) = if rec_v.is_some() { (side, side) } else { (width, height) };
    renderer.resize_picture(pw, ph);
    let mut scene = hearth_render::Scene::default();
    let fps = fps.max(1.0);
    let frames = ((c.length * fps).ceil() as u64).max(1);
    let lens = c.lens;
    let samples = lens.samples.clamp(1, 256);
    let aperture = lens.aperture();
    let mut result = Ok(());
    'frames: for k in 0..frames {
        let t = (k as f32 / fps).min(c.length);
        let mut sum = accum::Accumulator::new((pw * ph) as usize);
        for s in 0..samples {
            // across the shutter's time: each sample a moment within it
            let ts = if lens.shutter > 0.0 && samples > 1 { (t + lens.shutter.min(1.0) * ((s as f32 + 0.5) / samples as f32 - 0.5) / fps).clamp(0.0, c.length) } else { t };
            let cam = apply(w, &c, ts);
            w.insert_resource(ActiveCamera(cam));
            w.update_transforms();
            crate::extract(w, &mut scene);
            scene.time = ts;
            if samples > 1 {
                // the averaging is the smoothing, depth of field and motion blur: the per-frame ones would smear it
                scene.post.temporal = false;
                scene.post.upscale = hearth_render::Upscale::Off;
                if aperture > 0.0 {
                    scene.post.focus_distance = 0.0;
                }
                if lens.shutter > 0.0 {
                    scene.post.motion_blur = 0.0;
                }
            }
            if aperture > 0.0 && samples > 1 {
                scene.camera = accum::lens_camera(&scene.camera, accum::disc_sample(s, samples), aperture, lens.focus_distance);
            }
            if rec_v.is_some() {
                scene.camera.fov = accum::open_gate(width, height, scene.camera.fov).1;
            }
            match renderer.render(&scene) {
                Ok(rgba) => sum.add(&rgba),
                Err(e) => {
                    result = Err(e);
                    break 'frames;
                }
            }
        }
        let picture = sum.finish();
        let added = match rec_v.as_mut() {
            Some(rv) => {
                let (land, vert) = accum::both_shapes(&picture, side, width, height);
                rec.add(&land).and_then(|_| rv.add(&vert))
            }
            None => rec.add(&picture),
        };
        if let Err(e) = added {
            result = Err(e);
            break;
        }
    }
    w.insert_resource(ActiveCamera(None));
    renderer.resize_picture(before.0, before.1);
    result?;
    rec.save(path)?;
    if let (Some(rv), Some(vp)) = (&rec_v, vertical) {
        rv.save(vp)?;
    }
    Ok(MovieMade { frames: rec.frames, vertical: vertical.map(|p| p.to_path_buf()) })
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
