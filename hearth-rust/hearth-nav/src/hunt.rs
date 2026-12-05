//! Monsters that hunt (HearthMonsterSenses): a `Hunter` hears noises (footsteps, anything a game makes with
//! `make_noise`) within its hearing range and sees `Prey` (the players) within its sight range, halved where it's
//! dark, when no wall is between them (along the walk map). It hunts what it sees, searches where it heard
//! something, hides from working lights when it shies from them, and wanders otherwise; its `Navigator` takes it
//! there. Saved in levels (`register`).

use std::collections::HashMap;

use glam::Vec3;
use hearth_game::Lamp;
use hearth_world::scene::Registry;
use hearth_world::{Entity, GlobalTransform, Name, Transform, World};
use serde::{Deserialize, Serialize};

use crate::{NavMap, Navigator};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hunter {
    /// Metres it hears footsteps and other noises from.
    pub hearing: f32,
    /// Metres it sees prey from where it's lit (half that in the dark).
    pub sight: f32,
    /// It keeps out of working lights (and hides when it's in one).
    pub avoid_lights: bool,
    #[serde(skip)]
    pub state: HuntState,
    /// The last noise it heard.
    #[serde(skip)]
    pub heard: Option<Noise>,
}

impl Default for Hunter {
    fn default() -> Hunter {
        Hunter { hearing: 12.0, sight: 18.0, avoid_lights: false, state: HuntState::Wandering, heard: None }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum HuntState {
    #[default]
    Wandering,
    /// Seen, and going after it.
    Hunting(Entity),
    /// Heard something there and going to look.
    Searching(Vec3),
    /// In a working light, keeping still until it's dark.
    Hiding,
}

/// What hunters hunt (the players). Saved in levels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Prey;

/// A noise: where, how far it carries (metres) and what it was ("footsteps").
#[derive(Clone, Debug, PartialEq)]
pub struct Noise {
    pub at: Vec3,
    pub reach: f32,
    pub what: String,
}

/// This frame's noises (a world resource; heard and cleared by the system).
#[derive(Clone, Debug, Default)]
pub struct Noises(pub Vec<Noise>);

/// How loud the player talks now (0 to 1: the microphone's level, `hearth_audio::Microphone::level`), set by the game
/// for voice chat. Talking carries 3 to 20 metres by how loud; `who` is the talking prey (None: every prey).
#[derive(Clone, Copy, Debug, Default)]
pub struct Voice {
    pub level: f32,
    pub who: Option<Entity>,
}

/// How far talking at a level carries.
pub fn voice_reach(level: f32) -> f32 {
    (level * 60.0).clamp(3.0, 20.0)
}

/// Where each prey was last frame (for footsteps).
#[derive(Clone, Debug, Default)]
struct Tracks(HashMap<Entity, Vec3>);

/// Footsteps carry this far walking, and twice that running (over 4 m a second).
pub const FOOTSTEPS: f32 = 7.0;

/// Makes a noise that hunters in range hear this frame.
pub fn make_noise(w: &mut World, at: Vec3, reach: f32, what: &str) {
    if w.resource::<Noises>().is_none() {
        w.insert_resource(Noises::default());
    }
    if let Some(n) = w.resource_mut::<Noises>() {
        n.0.push(Noise { at, reach, what: what.to_string() });
    }
}

/// Hunter, Prey and Navigator, for levels.
pub fn register(r: &mut Registry) {
    r.add::<Hunter>("Hunter");
    r.add::<Prey>("Prey");
    r.add::<Navigator>("Navigator");
}

fn place(w: &World, e: Entity) -> Option<Vec3> {
    w.get::<GlobalTransform>(e).map(|g| g.0.w_axis.truncate()).or_else(|| w.get::<Transform>(e).map(|t| t.translation))
}

/// A working light reaches the place (a lamp turned up, within most of its range).
pub fn lit(w: &World, p: Vec3) -> bool {
    w.query::<Lamp>().any(|(e, l)| l.intensity > 0.05 && place(w, e).is_some_and(|at| at.distance(p) < l.range * 0.6))
}

/// Nothing stands between two places (along the walk map: a wall is a gap in it). True without a map.
pub fn can_see(map: Option<&NavMap>, a: Vec3, b: Vec3) -> bool {
    let Some(map) = map else { return true };
    let d = b - a;
    let flat = d.truncate().length();
    let steps = (flat / (map.cell * 0.5)).ceil().max(1.0) as usize;
    let z = a.z.max(b.z);
    (1..steps).all(|k| {
        let p = a + d * (k as f32 / steps as f32);
        let p = Vec3::new(p.x, p.y, z);
        map.node_at(p).is_some_and(|n| map.place(n).truncate().distance(p.truncate()) < map.cell)
    })
}

/// What a hunter is doing, in words ("Hunting Chris", "Wandering").
pub fn doing(w: &World, h: &Hunter) -> String {
    match h.state {
        HuntState::Wandering => "Wandering".into(),
        HuntState::Hunting(e) => format!("Hunting {}", w.get::<Name>(e).map(|n| n.0.clone()).unwrap_or_else(|| "someone".into())),
        HuntState::Searching(_) => format!("Heard {}", h.heard.as_ref().map(|n| n.what.as_str()).unwrap_or("something")),
        HuntState::Hiding => "Hiding".into(),
    }
}

/// The system: footsteps from prey that moves, then what each hunter hears and sees (before `Navigator::system`).
pub fn system(w: &mut World) {
    // The console's `monsters 0` (the co-op test's Monsters switch): they stand still and notice nothing.
    if w.resource::<hearth_game::console::Console>().is_some_and(|c| c.get("monsters").is_some() && !c.switch("monsters")) {
        let hunters: Vec<Entity> = w.query::<Hunter>().map(|(e, _)| e).collect();
        for e in hunters {
            if let Some(h) = w.get_mut::<Hunter>(e) {
                h.state = HuntState::Wandering;
            }
            if let Some(n) = w.get_mut::<Navigator>(e) {
                n.target = None;
            }
        }
        return;
    }
    let dt = w.resource::<hearth_world::Time>().map(|t| t.delta).unwrap_or(0.0);
    let prey: Vec<(Entity, Vec3)> = w.query::<Prey>().filter_map(|(e, _)| place(w, e).map(|p| (e, p))).collect();
    // Footsteps.
    let mut tracks = w.remove_resource::<Tracks>().unwrap_or_default();
    for (e, p) in &prey {
        if let Some(was) = tracks.0.insert(*e, *p) {
            let speed = if dt > 0.0 { (p.truncate() - was.truncate()).length() / dt } else { 0.0 };
            if speed > 0.5 {
                let running = speed > 4.0;
                make_noise(w, *p, if running { FOOTSTEPS * 2.0 } else { FOOTSTEPS }, if running { "running" } else { "footsteps" });
            }
        }
    }
    tracks.0.retain(|e, _| prey.iter().any(|(p, _)| p == e));
    // Voice chat.
    if let Some(v) = w.resource::<Voice>().copied().filter(|v| v.level > 0.05) {
        for (e, p) in &prey {
            if v.who.is_none_or(|who| who == *e) {
                make_noise(w, *p, voice_reach(v.level), "voice chat");
            }
        }
    }
    w.insert_resource(tracks);
    let noises = w.remove_resource::<Noises>().unwrap_or_default();
    w.insert_resource(Noises::default());
    let map = w.remove_resource::<NavMap>();
    let hunters: Vec<Entity> = w.query::<Hunter>().map(|(e, _)| e).collect();
    for e in hunters {
        let Some(at) = place(w, e) else { continue };
        let Some(h) = w.get::<Hunter>(e).cloned() else { continue };
        // What it sees: the nearest prey in range (half the range in the dark) with nothing between.
        let seen = prey
            .iter()
            .filter(|(_, p)| {
                let range = if lit(w, *p) { h.sight } else { h.sight * 0.5 };
                p.distance(at) <= range && can_see(map.as_ref(), at, *p)
            })
            .min_by(|a, b| a.1.distance(at).total_cmp(&b.1.distance(at)))
            .copied();
        let heard = noises.0.iter().filter(|n| n.at.distance(at) <= n.reach.min(h.hearing)).min_by(|a, b| a.at.distance(at).total_cmp(&b.at.distance(at))).cloned();
        let arrived = w.get::<Navigator>(e).is_none_or(|n| n.arrived());
        let (state, go) = match (seen, &heard) {
            (Some((p, where_)), _) => (HuntState::Hunting(p), Some(where_)),
            (None, Some(n)) => (HuntState::Searching(n.at), Some(n.at)),
            (None, None) if h.avoid_lights && lit(w, at) => (HuntState::Hiding, None),
            (None, None) => match h.state {
                HuntState::Searching(p) if !arrived => (HuntState::Searching(p), None),
                // Lost sight: goes to where it was last seen.
                HuntState::Hunting(_) if !arrived => (h.state, None),
                _ => (HuntState::Wandering, None),
            },
        };
        // Starting to hunt someone it sees: scripts hear "sees_player" (who saw, who was seen).
        if let (HuntState::Hunting(p), true) = (state, h.state != state) {
            let who = w.get::<Name>(e).map(|n| n.0.clone()).unwrap_or_default();
            let seen = w.get::<Name>(p).map(|n| n.0.clone()).unwrap_or_default();
            if w.resource::<hearth_game::scripting::ScriptEvents>().is_none() {
                w.insert_resource(hearth_game::scripting::ScriptEvents::default());
            }
            if let Some(ev) = w.resource_mut::<hearth_game::scripting::ScriptEvents>() {
                ev.0.push(("sees_player".into(), vec![hearth_script::Value::text(&who), hearth_script::Value::text(&seen)]));
            }
        }
        if let Some(hh) = w.get_mut::<Hunter>(e) {
            hh.state = state;
            if heard.is_some() {
                hh.heard = heard;
            }
        }
        if let Some(nav) = w.get_mut::<Navigator>(e) {
            match (state, go) {
                (_, Some(p)) => nav.go_to(p),
                (HuntState::Hiding, _) => nav.target = None,
                _ => {}
            }
        }
    }
    if let Some(m) = map {
        w.insert_resource(m);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hunter_hears_footsteps_sees_prey_and_hides_from_lights() {
        let mut w = World::new();
        w.insert_resource(hearth_world::Time { delta: 0.1, ..Default::default() });
        let monster = w.spawn_named("Smiler", Transform::at(Vec3::new(0.0, 0.0, 1.0)));
        w.insert(monster, Hunter { sight: 10.0, hearing: 12.0, ..Hunter::default() });
        w.insert(monster, Navigator::default());
        let chris = w.spawn_named("Chris", Transform::at(Vec3::new(9.0, 0.0, 1.0)));
        w.insert(chris, Prey);
        w.update_transforms();
        system(&mut w);
        assert_eq!(w.get::<Hunter>(monster).unwrap().state, HuntState::Wandering, "9 m away in the dark: past half of 10 m");
        // Chris walks: the footsteps carry 7 m, and the monster is 9 m off.
        w.get_mut::<Transform>(chris).unwrap().translation = Vec3::new(5.9, 0.0, 1.0);
        w.update_transforms();
        system(&mut w);
        let h = w.get::<Hunter>(monster).unwrap().clone();
        assert_eq!(h.state, HuntState::Searching(Vec3::new(5.9, 0.0, 1.0)), "heard the footsteps");
        assert_eq!(doing(&w, &h), "Heard running");
        assert_eq!(w.get::<Navigator>(monster).unwrap().target, Some(Vec3::new(5.9, 0.0, 1.0)));
        // A light over Chris: seen from 10 m.
        let lamp = w.spawn_named("Lamp", Transform::at(Vec3::new(6.0, 0.0, 3.0)));
        w.insert(lamp, Lamp { color: [1.0; 3], intensity: 3.0, range: 8.0, cone: None, shadows: false, size: 0.0, length: 0.0, width: 0.0 });
        w.update_transforms();
        system(&mut w);
        let h = w.get::<Hunter>(monster).unwrap().clone();
        assert_eq!(h.state, HuntState::Hunting(chris));
        assert_eq!(doing(&w, &h), "Hunting Chris");
        // One that shies from light hides in it when it sees nothing.
        let shy = w.spawn_named("Skin-stealer", Transform::at(Vec3::new(6.0, 30.0, 1.0)));
        w.insert(shy, Hunter { avoid_lights: true, sight: 1.0, hearing: 0.0, ..Hunter::default() });
        let lamp2 = w.spawn_named("Lamp 2", Transform::at(Vec3::new(6.0, 30.0, 3.0)));
        w.insert(lamp2, Lamp { color: [1.0; 3], intensity: 3.0, range: 8.0, cone: None, shadows: false, size: 0.0, length: 0.0, width: 0.0 });
        w.update_transforms();
        system(&mut w);
        assert_eq!(w.get::<Hunter>(shy).unwrap().state, HuntState::Hiding);
        // Talking: heard as far as it carries.
        assert_eq!((voice_reach(0.02), voice_reach(0.2), voice_reach(0.9)), (3.0, 12.0, 20.0));
        let ear = w.spawn_named("Hound", Transform::at(Vec3::new(5.9, 10.0, 1.0)));
        w.insert(ear, Hunter { sight: 0.0, ..Hunter::default() });
        w.insert_resource(Voice { level: 0.2, who: Some(chris) });
        w.update_transforms();
        system(&mut w);
        let h = w.get::<Hunter>(ear).unwrap().clone();
        assert_eq!(doing(&w, &h), "Heard voice chat", "10 m off, talking carries 12");
    }
}
