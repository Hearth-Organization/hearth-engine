//! Clips made in the editor from a model's own (the animation editor's Make a clip and Key a part): a part of a
//! clip, faster or slower, with parts of the body turned at moments. Kept beside the model as
//! `<model>.clips.json` (atomic, a backup, never written over a file that couldn't be read) and baked into real
//! clips when the model loads, so the game plays them like any other.

use std::path::{Path, PathBuf};

use glam::Quat;
use hearth_assets::{AnimationAsset, Channel, Property};
use serde::{Deserialize, Serialize};

/// How far either side of a key it reaches (seconds): the turn eases in and out over this.
pub const KEY_REACH: f32 = 0.3;
/// Keys a second in a baked clip.
pub const RATE: f32 = 30.0;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClipFile {
    pub clips: Vec<MadeClip>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MadeClip {
    pub name: String,
    /// The model's clip it's made from.
    pub from: String,
    /// The part of it (seconds into it).
    pub start: f32,
    pub end: f32,
    /// 1 = as it was, 2 = twice as fast.
    pub speed: f32,
    pub keys: Vec<PartKey>,
}

impl Default for MadeClip {
    fn default() -> MadeClip {
        MadeClip { name: String::new(), from: String::new(), start: 0.0, end: 0.0, speed: 1.0, keys: Vec::new() }
    }
}

/// A part of the body turned at a moment of the made clip.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PartKey {
    /// The model file's node.
    pub node: usize,
    /// Seconds into the made clip.
    pub at: f32,
    /// How it's turned then (a quaternion, x y z w).
    pub turn: [f32; 4],
    /// How it was turned before the key (used where the clip doesn't move this part at all).
    pub base: [f32; 4],
}

/// Where a model's made clips are kept.
pub fn path_for(model: &Path) -> PathBuf {
    let mut s = model.as_os_str().to_owned();
    s.push(".clips.json");
    PathBuf::from(s)
}

/// The made clips of a model: none when there's no file; the reason when it can't be read (then nothing is ever
/// saved over it).
pub fn load(model: &Path) -> Result<ClipFile, String> {
    let p = path_for(model);
    match hearth_save::load(&p) {
        hearth_save::Loaded::Missing => Ok(ClipFile::default()),
        hearth_save::Loaded::Good(v) | hearth_save::Loaded::FromBackup(v) => serde_json::from_value(v).map_err(|e| format!("{} is broken ({e}); its clips are left out and it's left alone", p.display())),
        hearth_save::Loaded::Broken(why) => Err(format!("{why}; its clips are left out and it's left alone")),
    }
}

/// Saves them (atomically, the one before kept as the backup); refused when the file there can't be read.
pub fn save(model: &Path, file: &ClipFile) -> Result<(), String> {
    let p = path_for(model);
    if let hearth_save::Loaded::Broken(why) = hearth_save::load(&p) {
        return Err(format!("{why}; nothing was saved over it"));
    }
    let text = serde_json::to_vec_pretty(file).map_err(|e| e.to_string())?;
    hearth_save::write_atomic(&p, &text)
}

/// A made clip as a real one, from the model's clips.
pub fn bake(source: &[AnimationAsset], c: &MadeClip) -> Result<AnimationAsset, String> {
    let src = source.iter().find(|s| s.name == c.from).ok_or_else(|| format!("\"{}\" is made from \"{}\", which isn't in the model", c.name, c.from))?;
    let speed = if c.speed.abs() < 0.05 { 1.0 } else { c.speed.abs() };
    let (a, b) = (c.start.clamp(0.0, src.length), c.end.clamp(0.0, src.length));
    if b - a < 1.0 / RATE {
        return Err(format!("\"{}\" is too short (from {a:.2} to {b:.2} s)", c.name));
    }
    let length = (b - a) / speed;
    let n = (length * RATE).ceil() as usize;
    let mut times: Vec<f32> = (0..=n).map(|i| (i as f32 / RATE).min(length)).collect();
    times.dedup();
    let mut channels: Vec<Channel> = src
        .channels
        .iter()
        .map(|ch| Channel { node: ch.node, property: ch.property, times: times.clone(), values: times.iter().map(|t| AnimationAsset::sample(ch, a + t * speed)).collect(), step: ch.step })
        .collect();
    for k in &c.keys {
        let i = match channels.iter().position(|ch| ch.node == k.node && ch.property == Property::Rotation) {
            Some(i) => i,
            None => {
                channels.push(Channel { node: k.node, property: Property::Rotation, times: times.clone(), values: vec![k.base; times.len()], step: false });
                channels.len() - 1
            }
        };
        let ch = &mut channels[i];
        let to = Quat::from_array(k.turn).normalize();
        for (t, v) in ch.times.iter().zip(ch.values.iter_mut()) {
            let w = 1.0 - (t - k.at).abs() / KEY_REACH;
            if w > 0.0 {
                // Eased, so the turn starts and ends gently.
                let w = w * w * (3.0 - 2.0 * w);
                *v = Quat::from_array(*v).normalize().slerp(to, w).to_array();
            }
        }
    }
    Ok(AnimationAsset { name: c.name.clone(), length, channels })
}

/// The model's own clips with its made ones baked on after them; what couldn't be made, said in words.
pub fn with_made(own: &[AnimationAsset], file: &ClipFile) -> (Vec<AnimationAsset>, Vec<String>) {
    let mut all = own.to_vec();
    let mut notes = Vec::new();
    for c in &file.clips {
        if all.iter().any(|x| x.name == c.name) {
            notes.push(format!("a made clip is called \"{}\" like one already there; it's left out", c.name));
            continue;
        }
        match bake(&all, c) {
            Ok(x) => all.push(x),
            Err(e) => notes.push(e),
        }
    }
    (all, notes)
}

/// A name not taken yet: "Stalk (part)", then "Stalk (part) 2"...
pub fn free_name(want: &str, taken: &[String]) -> String {
    if !taken.iter().any(|t| t == want) {
        return want.to_string();
    }
    (2..).map(|n| format!("{want} {n}")).find(|n| !taken.iter().any(|t| t == n)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn walk() -> AnimationAsset {
        AnimationAsset {
            name: "Walk".into(),
            length: 2.0,
            channels: vec![Channel { node: 1, property: Property::Translation, times: vec![0.0, 2.0], values: vec![[0.0; 4], [2.0, 0.0, 0.0, 0.0]], step: false }],
        }
    }

    #[test]
    fn made_clips_cut_speed_up_and_turn_parts() {
        let own = vec![walk()];
        let mut c = MadeClip { name: "Walk (part)".into(), from: "Walk".into(), start: 0.5, end: 1.5, speed: 2.0, keys: Vec::new() };
        let made = bake(&own, &c).unwrap();
        assert!((made.length - 0.5).abs() < 1e-5, "a second of it, twice as fast");
        let x = |m: &AnimationAsset, t: f32| AnimationAsset::sample(&m.channels[0], t)[0];
        assert!((x(&made, 0.0) - 0.5).abs() < 1e-3 && (x(&made, 0.5) - 1.5).abs() < 1e-3);
        // A key turns the head (node 2, not moved by the clip) a quarter turn at 0.25 s, easing in and out.
        let quarter = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2).to_array();
        c.keys.push(PartKey { node: 2, at: 0.25, turn: quarter, base: Quat::IDENTITY.to_array() });
        let made = bake(&own, &c).unwrap();
        let head = made.channels.iter().find(|ch| ch.node == 2 && ch.property == Property::Rotation).unwrap();
        let angle = |t: f32| Quat::from_array(AnimationAsset::sample(head, t)).angle_between(Quat::IDENTITY);
        assert!((angle(0.25) - std::f32::consts::FRAC_PI_2).abs() < 0.02, "turned at the key");
        assert!(angle(0.0) < angle(0.15) && angle(0.15) < angle(0.25), "easing in");
        // Too short, or from a clip that isn't there: said, not made.
        assert!(bake(&own, &MadeClip { end: 0.51, ..c.clone() }).is_err());
        assert!(bake(&own, &MadeClip { from: "Run".into(), ..c.clone() }).unwrap_err().contains("Run"));
        // Saved beside the model, read back, and never written over a broken file.
        let dir = std::env::temp_dir().join(format!("hearth-made-clips-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let model = dir.join("hound.glb");
        let file = ClipFile { clips: vec![c.clone()] };
        save(&model, &file).unwrap();
        assert_eq!(load(&model).unwrap(), file);
        let (all, notes) = with_made(&own, &file);
        assert!(notes.is_empty() && all.len() == 2 && all[1].name == "Walk (part)");
        std::fs::write(path_for(&model), b"{ broken").unwrap();
        std::fs::remove_file(hearth_save::backup_path(&path_for(&model))).ok();
        assert!(load(&model).is_err());
        assert!(save(&model, &ClipFile::default()).is_err(), "nothing saved over a broken file");
        assert_eq!(free_name("Walk", &["Walk".into(), "Walk 2".into()]), "Walk 3");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
