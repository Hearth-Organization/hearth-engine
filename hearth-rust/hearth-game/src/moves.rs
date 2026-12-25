//! A character's own moves from animation files (Quaternius's Universal Animation Library, CC0, and any other on Unreal's
//! or Mixamo's bones): standing, walking, running, three sword blows and their recoveries, a dodge, being hit, falling.
//! Each is fitted to the character's skeleton once and kept as poses, with how far the body really travels: from the
//! file's root where it moves, else from the foot that's planted (so feet stay where they're put and nobody slides).
//!
//! Everything is in the character's own space: +x her left, +y up, +z ahead.

use crate::retarget::{Motion, Retarget};
use glam::{Mat4, Quat, Vec3};
use hearth_assets::ModelFile;
use std::collections::HashMap;
use std::path::Path;

/// Unreal's bone names (its mannequin's) for VRM's humanoid bones, fingers included.
pub const UNREAL_TO_VRM: &[(&str, &str)] = &[
    ("pelvis", "hips"), ("spine_01", "spine"), ("spine_02", "chest"), ("spine_03", "upperChest"), ("neck_01", "neck"), ("Head", "head"),
    ("clavicle_l", "leftShoulder"), ("upperarm_l", "leftUpperArm"), ("lowerarm_l", "leftLowerArm"), ("hand_l", "leftHand"),
    ("clavicle_r", "rightShoulder"), ("upperarm_r", "rightUpperArm"), ("lowerarm_r", "rightLowerArm"), ("hand_r", "rightHand"),
    ("thigh_l", "leftUpperLeg"), ("calf_l", "leftLowerLeg"), ("foot_l", "leftFoot"), ("ball_l", "leftToes"),
    ("thigh_r", "rightUpperLeg"), ("calf_r", "rightLowerLeg"), ("foot_r", "rightFoot"), ("ball_r", "rightToes"),
    ("index_01_l", "leftIndexProximal"), ("index_02_l", "leftIndexIntermediate"), ("index_03_l", "leftIndexDistal"),
    ("middle_01_l", "leftMiddleProximal"), ("middle_02_l", "leftMiddleIntermediate"), ("middle_03_l", "leftMiddleDistal"),
    ("ring_01_l", "leftRingProximal"), ("ring_02_l", "leftRingIntermediate"), ("ring_03_l", "leftRingDistal"),
    ("pinky_01_l", "leftLittleProximal"), ("pinky_02_l", "leftLittleIntermediate"), ("pinky_03_l", "leftLittleDistal"),
    ("index_01_r", "rightIndexProximal"), ("index_02_r", "rightIndexIntermediate"), ("index_03_r", "rightIndexDistal"),
    ("middle_01_r", "rightMiddleProximal"), ("middle_02_r", "rightMiddleIntermediate"), ("middle_03_r", "rightMiddleDistal"),
    ("ring_01_r", "rightRingProximal"), ("ring_02_r", "rightRingIntermediate"), ("ring_03_r", "rightRingDistal"),
    ("pinky_01_r", "rightLittleProximal"), ("pinky_02_r", "rightLittleIntermediate"), ("pinky_03_r", "rightLittleDistal"),
];

/// Blender's Rigify bone names, as the first library uses them.
pub const RIGIFY_TO_VRM: &[(&str, &str)] = &[
    ("DEF-hips", "hips"), ("DEF-spine.001", "spine"), ("DEF-spine.002", "chest"), ("DEF-spine.003", "upperChest"), ("DEF-neck", "neck"), ("DEF-head", "head"),
    ("DEF-shoulder.L", "leftShoulder"), ("DEF-upper_arm.L", "leftUpperArm"), ("DEF-forearm.L", "leftLowerArm"), ("DEF-hand.L", "leftHand"),
    ("DEF-shoulder.R", "rightShoulder"), ("DEF-upper_arm.R", "rightUpperArm"), ("DEF-forearm.R", "rightLowerArm"), ("DEF-hand.R", "rightHand"),
    ("DEF-thigh.L", "leftUpperLeg"), ("DEF-shin.L", "leftLowerLeg"), ("DEF-foot.L", "leftFoot"), ("DEF-toe.L", "leftToes"),
    ("DEF-thigh.R", "rightUpperLeg"), ("DEF-shin.R", "rightLowerLeg"), ("DEF-foot.R", "rightFoot"), ("DEF-toe.R", "rightToes"),
    ("DEF-f_index.01.L", "leftIndexProximal"), ("DEF-f_index.02.L", "leftIndexIntermediate"), ("DEF-f_index.03.L", "leftIndexDistal"),
    ("DEF-f_middle.01.L", "leftMiddleProximal"), ("DEF-f_middle.02.L", "leftMiddleIntermediate"), ("DEF-f_middle.03.L", "leftMiddleDistal"),
    ("DEF-f_ring.01.L", "leftRingProximal"), ("DEF-f_ring.02.L", "leftRingIntermediate"), ("DEF-f_ring.03.L", "leftRingDistal"),
    ("DEF-f_pinky.01.L", "leftLittleProximal"), ("DEF-f_pinky.02.L", "leftLittleIntermediate"), ("DEF-f_pinky.03.L", "leftLittleDistal"),
    ("DEF-f_index.01.R", "rightIndexProximal"), ("DEF-f_index.02.R", "rightIndexIntermediate"), ("DEF-f_index.03.R", "rightIndexDistal"),
    ("DEF-f_middle.01.R", "rightMiddleProximal"), ("DEF-f_middle.02.R", "rightMiddleIntermediate"), ("DEF-f_middle.03.R", "rightMiddleDistal"),
    ("DEF-f_ring.01.R", "rightRingProximal"), ("DEF-f_ring.02.R", "rightRingIntermediate"), ("DEF-f_ring.03.R", "rightRingDistal"),
    ("DEF-f_pinky.01.R", "rightLittleProximal"), ("DEF-f_pinky.02.R", "rightLittleIntermediate"), ("DEF-f_pinky.03.R", "rightLittleDistal"),
];

const FPS: f32 = 60.0;
/// How high her hips go when she swims along, to how high they are standing.
const SWIM_HIPS: f32 = 1.14;

/// The clips used, and the blows: each with its recovery (the third's is in it).
pub const USED: [&str; 17] = ["Swim_Idle_Loop", "Swim_Fwd_Loop", "Idle_Loop", "Sword_Idle", "Walk_Loop", "Jog_Fwd_Loop", "Sprint_Loop", "Sword_Regular_A", "Sword_Regular_A_Rec", "Sword_Regular_B", "Sword_Regular_B_Rec", "Sword_Regular_C", "Roll_RM", "Hit_Chest", "Hit_Knockback", "LayToIdle", "Death01"];
pub const BLOWS: usize = 3;
const BLOW: [(&str, Option<&str>); BLOWS] = [("Sword_Regular_A", Some("Sword_Regular_A_Rec")), ("Sword_Regular_B", Some("Sword_Regular_B_Rec")), ("Sword_Regular_C", None)];

/// Her own moves with the blade, done at a word: each a blow or two of the three, quicker, turning, rushing or leaping.
pub const SKILLS: usize = 4;

/// One blow of such a move: which clip, how quick up to its strike and after, how many times round she turns, how high she
/// leaps (metres), and how fast she rushes ahead until it lands (metres a second).
struct Part { clip: usize, quick: (f32, f32), turns: f32, leap: f32, rush: f32 }

const SKILL: [&[Part]; SKILLS] = [
    &[Part { clip: 0, quick: (1.45, 1.7), turns: 0.0, leap: 0.0, rush: 1.5 }, Part { clip: 1, quick: (1.45, 1.3), turns: 0.0, leap: 0.0, rush: 1.5 }],
    &[Part { clip: 1, quick: (1.15, 1.5), turns: 1.0, leap: 0.0, rush: 0.0 }, Part { clip: 1, quick: (1.25, 1.2), turns: 1.0, leap: 0.0, rush: 0.0 }],
    &[Part { clip: 0, quick: (0.95, 1.1), turns: 0.0, leap: 0.0, rush: 15.0 }],
    &[Part { clip: 2, quick: (0.85, 1.1), turns: 0.0, leap: 1.7, rush: 4.5 }],
];
/// How long before its strike each begins (the windup's cut short; seconds of the clip).
const LEAD: f32 = 0.34;

/// One move on one character.
pub struct Move {
    pub length: f32,
    poses: Vec<Vec<Quat>>,
    hips: Vec<Vec3>,
    /// How far the body has gone by each frame.
    gone: Vec<Vec3>,
    /// A loop's own speed (metres a second).
    pub pace: f32,
    /// When the blade's point is quickest, and from when to when it cuts (seconds).
    pub lands: f32,
    pub cuts: (f32, f32),
}

impl Move {
    fn at(&self, t: f32) -> (usize, usize, f32) {
        let f = (t * FPS).clamp(0.0, (self.poses.len() - 1) as f32);
        (f as usize, (f as usize + 1).min(self.poses.len() - 1), f.fract())
    }

    pub fn pose(&self, t: f32) -> (Vec<Quat>, Vec3) {
        let (a, b, k) = self.at(t);
        (self.poses[a].iter().zip(&self.poses[b]).map(|(x, y)| x.slerp(*y, k)).collect(), self.hips[a].lerp(self.hips[b], k))
    }

    pub fn gone(&self, t: f32) -> Vec3 {
        let (a, b, k) = self.at(t);
        self.gone[a].lerp(self.gone[b], k)
    }
}

/// All of a character's moves.
pub struct Moves {
    of: HashMap<String, Move>,
    hips: usize,
}

impl Moves {
    /// Every clip of `USED` found in `files`, fitted to `file` standing in `rest`; `blade`: where a held blade's point is
    /// at rest, from which the blows' moments come.
    pub fn load(files: &[impl AsRef<Path>], file: &ModelFile, rest: &[Quat], blade: Vec3) -> Result<Moves, String> {
        let bone = |name: &str| file.humanoid.iter().find(|(b, _)| b == name).map(|(_, n)| *n);
        let hips = bone("hips").ok_or("the character has no hips")?;
        let hand = bone("rightHand").ok_or("the character has no right hand")?;
        let feet: Vec<[usize; 2]> = ["left", "right"].iter().filter_map(|s| Some([bone(&format!("{s}Foot"))?, bone(&format!("{s}Toes")).or_else(|| bone(&format!("{s}Foot")))?])).collect();
        if feet.len() < 2 {
            return Err("the character has no feet".into());
        }
        let rest_world = crate::vrm::world_matrices(file, rest);
        let hand_rest = rest_world[hand].inverse();
        let (ankle, toe) = (rest_world[feet[0][0]].w_axis.y, rest_world[feet[0][1]].w_axis.y);
        let mut of = HashMap::new();
        for p in files {
            let from = hearth_assets::load(p.as_ref()).map_err(|e| format!("{}: {e}", p.as_ref().display()))?;
            // (standing with the arms out, where the file has that: both skeletons are matched in it)
            for (i, clip) in from.animations.iter().enumerate().filter(|(_, c)| USED.contains(&c.name.as_str())) {
                let Some(motion) = Motion::from_clip(&from, i) else { continue };
                let names = if motion.index("DEF-hips").is_some() { RIGIFY_TO_VRM } else { UNREAL_TO_VRM };
                let mut fit = Retarget::new(&motion, file, rest, names)?;
                fit.arm_spread = 0.07;
                let root = motion.index("root");
                let n = (clip.length * FPS).round().max(1.0) as usize + 1;
                let looped = clip.name.ends_with("_Loop") || clip.name == "Sword_Idle";
                let start = root.map(|r| motion.pose_at(0.0).1[r]).unwrap_or(Vec3::ZERO);
                let (mut poses, mut hip, mut went, mut soles, mut tip) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
                for f in 0..n {
                    let t = (f as f32 / FPS).min(clip.length - 1e-4).max(0.0);
                    let mut l = rest.to_vec();
                    let (_, mut at) = fit.pose(&motion, t, rest, &mut l).ok_or("the hips weren't found")?;
                    let gone = root.map(|r| motion.pose_at(t).1[r] - start).unwrap_or(Vec3::ZERO);
                    let gone = fit.to_character(gone) * fit.scale();
                    let gone = Vec3::new(gone.x, 0.0, gone.z);
                    at -= gone;
                    let world = crate::vrm::world_matrices_moved(file, &l, Some((hips, at)));
                    // the lower sole on the ground, unless it's really in the air
                    let low = |s: &[usize; 2]| (world[s[0]].w_axis.y - ankle).min(world[s[1]].w_axis.y - toe);
                    let over = low(&feet[0]).min(low(&feet[1]));
                    if !looped && (over < 0.0 || !clip.name.contains("Roll") && over < 0.12) {
                        at.y -= over;
                    }
                    soles.push(feet.iter().map(|s| (world[s[1]].w_axis.truncate(), low(s) - if looped { 0.0 } else { over })).collect::<Vec<_>>());
                    tip.push((world[hand] * hand_rest).transform_point3(blade));
                    poses.push(l);
                    hip.push(at);
                    went.push(gone);
                }
                let mut pace = 0.0;
                if clip.name.starts_with("Swim") {
                    // (in water: nothing stands on the ground. Her hips as high as when she stands, treading water; lying along
                    // the water, just under its top, going ahead)
                    let mean = hip.iter().map(|h: &Vec3| h.y).sum::<f32>() / n as f32;
                    let want = rest_world[hips].w_axis.y * if clip.name.contains("Fwd") { SWIM_HIPS } else { 1.0 };
                    hip.iter_mut().for_each(|h| h.y += want - mean);
                    pace = 1.4;
                } else if looped {
                    // (the whole loop moved to stand on the ground; between a run's steps it's in the air)
                    let least = soles.iter().flatten().map(|s| s.1).fold(f32::MAX, f32::min);
                    hip.iter_mut().for_each(|h| h.y -= least);
                    soles.iter_mut().flatten().for_each(|s| s.1 -= least);
                    // how fast the ground goes by under a planted foot
                    let mut v: Vec<f32> = (1..n).flat_map(|f| (0..2).map(move |s| (f, s))).filter(|&(f, s)| soles[f][s].1 < 0.02 && soles[f - 1][s].1 < 0.02).map(|(f, s)| (soles[f - 1][s].0.z - soles[f][s].0.z) * FPS).collect();
                    v.sort_by(f32::total_cmp);
                    pace = v.get(v.len() * 6 / 10).copied().unwrap_or(0.0).max(0.0);
                } else if went.last().is_some_and(|g| g.length() < 0.05) {
                    // the planted foot stays where it is: the body goes past it
                    let mut on = usize::from(soles[0][1].1 < soles[0][0].1);
                    let mut sum = Vec3::ZERO;
                    went[0] = Vec3::ZERO;
                    for f in 1..n {
                        if soles[f][1 - on].1 + 0.015 < soles[f][on].1 {
                            on = 1 - on;
                        }
                        let d = soles[f - 1][on].0 - soles[f][on].0;
                        sum += Vec3::new(d.x, 0.0, d.z).clamp_length_max(0.12);
                        went[f] = sum;
                    }
                    // (a little smoothed: nobody's hips jerk)
                    let w = went.clone();
                    for f in 0..n {
                        let (a, b) = (f.saturating_sub(3), (f + 3).min(n - 1));
                        went[f] = w[a..=b].iter().sum::<Vec3>() / (b - a + 1) as f32;
                    }
                }
                let fast: Vec<f32> = (0..n).map(|f| if f == 0 { 0.0 } else { tip[f].distance(tip[f - 1]) * FPS }).collect();
                let peak = (0..n).max_by(|a, b| fast[*a].total_cmp(&fast[*b])).unwrap_or(0);
                let (mut a, mut b) = (peak, peak);
                while a > 0 && fast[a - 1] > fast[peak] * 0.22 { a -= 1 }
                while b + 1 < n && fast[b + 1] > fast[peak] * 0.22 { b += 1 }
                of.insert(clip.name.clone(), Move { length: clip.length, poses, hips: hip, gone: went, pace, lands: peak as f32 / FPS, cuts: (a as f32 / FPS, b as f32 / FPS) });
            }
        }
        match USED.iter().find(|n| !of.contains_key(**n)) {
            Some(n) => Err(format!("no {n} in the moves")),
            None => Ok(Moves { of, hips }),
        }
    }

    pub fn get(&self, name: &str) -> &Move {
        &self.of[name]
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Doing {
    /// On her feet: standing, walking, running.
    Going,
    Blow(usize),
    /// Coming back to her stance after a blow.
    Recovering(usize),
    Dodging,
    /// One of her own moves, and which blow of it.
    Skill(usize, usize),
    Hit(bool),
    /// Up off her back.
    Rising,
    Falling,
}

/// What a character is doing now, and the pose it gives.
pub struct Acting {
    moves: std::sync::Arc<Moves>,
    doing: Doing,
    t: f32,
    again: bool,
    landed: Option<usize>,
    /// Faded in from this over so many seconds, so long ago.
    from: Option<(Vec<Quat>, Vec3, f32)>,
    since: f32,
    now: Option<(Vec<Quat>, Vec3)>,
    /// Through the stride (0 to 1), smoothed speed, and how ready to fight she stands (0 to 1).
    phase: f32,
    speed: f32,
    pub ready: bool,
    /// In water over her chest: she swims.
    pub swims: bool,
    wet: f32,
    stroke: f32,
    guard: f32,
    idle: f32,
    /// How fast her own steps carry her just now (her space, metres a second).
    pub drive: Vec3,
    /// How far round she's turned in a move of her own (radians), and how high she is over the ground (metres).
    pub spin: f32,
    pub lift: f32,
    /// How quick her blows are with what's in her hand (1: as made).
    pub haste: f32,
}

/// How quick each blow is played: up to its strike, then after.
const QUICK: [(f32, f32); BLOWS] = [(1.0, 1.15), (1.05, 1.15), (1.1, 1.25)];

impl Acting {
    pub fn new(moves: Moves) -> Acting {
        Acting::sharing(moves.into())
    }

    /// Another's moves, done by themselves.
    pub fn sharing(moves: std::sync::Arc<Moves>) -> Acting {
        Acting { moves, doing: Doing::Going, t: 0.0, again: false, landed: None, from: None, since: 9.0, now: None, phase: 0.0, speed: 0.0, ready: false, swims: false, wet: 0.0, stroke: 0.0, guard: 0.0, idle: 0.0, drive: Vec3::ZERO, spin: 0.0, lift: 0.0, haste: 1.0 }
    }

    fn begin(&mut self, d: Doing, fade: f32) {
        self.from = self.now.clone().map(|(l, h)| (l, h, fade));
        (self.doing, self.t, self.since, self.again) = (d, 0.0, 0.0, false);
    }

    /// Asks for a blow: the first, or the next after the one under way.
    pub fn strike(&mut self) {
        if self.swims {
            return;
        }
        match self.doing.clone() {
            Doing::Going => self.begin(Doing::Blow(0), 0.10),
            Doing::Recovering(k) if self.t > 0.05 => self.begin(Doing::Blow((k + 1) % BLOWS), 0.10),
            Doing::Dodging if self.t > 0.75 => self.begin(Doing::Blow(0), 0.12),
            Doing::Blow(_) => self.again = true,
            _ => {}
        }
    }

    /// One of her own moves. False when she can't just now.
    pub fn skill(&mut self, k: usize) -> bool {
        let free = !self.swims && k < SKILLS && match self.doing {
            Doing::Going | Doing::Recovering(_) => true,
            Doing::Blow(b) => self.t > self.moves.get(BLOW[b].0).cuts.1,
            Doing::Dodging => self.t > 0.75,
            _ => false,
        };
        if free { self.skill_part(k, 0) }
        free
    }

    fn skill_part(&mut self, k: usize, i: usize) {
        self.begin(Doing::Skill(k, i), if i == 0 { 0.10 } else { 0.06 });
        self.t = self.skill_from(k, i);
    }

    /// When in its clip a move's blow begins.
    fn skill_from(&self, k: usize, i: usize) -> f32 {
        (self.moves.get(BLOW[SKILL[k][i].clip].0).lands - LEAD).max(0.0)
    }

    pub fn moves(&self) -> std::sync::Arc<Moves> {
        self.moves.clone()
    }

    /// How long after `strike` its first blow lands (seconds).
    pub fn lands(&self) -> f32 {
        self.moves.get(BLOW[0].0).lands / QUICK[0].0
    }

    /// A roll the way she faces. False when she can't just now.
    pub fn dodge(&mut self) -> bool {
        if self.swims {
            return false;
        }
        let free = match self.doing {
            Doing::Going | Doing::Recovering(_) => true,
            Doing::Blow(k) => self.t > self.moves.get(BLOW[k].0).cuts.1,
            Doing::Hit(false) => self.t > 0.18,
            Doing::Rising => self.t > 0.5,
            _ => false,
        };
        if free {
            self.begin(Doing::Dodging, 0.07);
        }
        free
    }

    /// Struck: a flinch, or knocked back.
    pub fn hit(&mut self, hard: bool) {
        if self.doing != Doing::Falling {
            self.begin(Doing::Hit(hard), 0.05);
        }
    }

    pub fn fall(&mut self) {
        self.begin(Doing::Falling, 0.12);
    }

    pub fn rise(&mut self) {
        self.begin(Doing::Going, 0.0);
        self.from = None;
    }

    pub fn striking(&self) -> bool {
        matches!(self.doing, Doing::Blow(_) | Doing::Skill(..))
    }

    /// Whether she can be steered (else her own steps carry her).
    pub fn free(&self) -> bool {
        matches!(self.doing, Doing::Going) || matches!(self.doing, Doing::Recovering(_)) && self.t > 0.22
    }

    /// Whether blows pass her by.
    pub fn safe(&self) -> bool {
        self.doing == Doing::Dodging && self.t > 0.02 && self.t < 0.95 || matches!(self.doing, Doing::Hit(true) | Doing::Rising) || matches!(self.doing, Doing::Skill(k, i) if SKILL[k][i].rush > 4.0 && self.t < self.moves.get(BLOW[SKILL[k][i].clip].0).lands)
    }

    /// Whether she can still turn to what she's striking.
    pub fn aiming(&self) -> bool {
        matches!(self.doing, Doing::Blow(k) if self.t < self.moves.get(BLOW[k].0).cuts.0 + 0.03) || matches!(self.doing, Doing::Skill(k, i) if SKILL[k][i].turns == 0.0 && self.t < self.moves.get(BLOW[SKILL[k][i].clip].0).cuts.0)
    }

    pub fn cutting(&self) -> bool {
        matches!(self.doing, Doing::Blow(k) if { let c = self.moves.get(BLOW[k].0).cuts; self.t >= c.0 - 0.02 && self.t <= c.1 + 0.03 }) || matches!(self.doing, Doing::Skill(k, i) if { let c = self.moves.get(BLOW[SKILL[k][i].clip].0).cuts; (SKILL[k][i].turns > 0.0 || self.t >= c.0 - 0.02) && self.t <= c.1 + 0.05 })
    }

    pub fn landed(&mut self) -> Option<usize> {
        self.landed.take()
    }

    /// The natural speeds of a walk and a run.
    pub fn speeds(&self) -> (f32, f32) {
        (self.moves.get("Walk_Loop").pace, self.moves.get("Jog_Fwd_Loop").pace)
    }

    pub fn hips(&self) -> usize {
        self.moves.hips
    }

    /// On by `dt`, going at `speed` over the ground: her pose and where her hips are.
    pub fn step(&mut self, dt: f32, speed: f32) -> (Vec<Quat>, Vec3) {
        self.since += dt;
        self.idle += dt;
        let ease = |now: f32, want: f32, rate: f32| now + (want - now) * (1.0 - (-rate * dt).exp());
        self.speed = ease(self.speed, speed, 12.0);
        self.wet = ease(self.wet, if self.swims { 1.0 } else { 0.0 }, 5.5);
        self.guard = ease(self.guard, if self.ready { 1.0 } else { 0.0 }, 5.0);
        let mut quick = 1.0;
        // a move that's over leads on
        let name = match self.doing.clone() {
            Doing::Going => None,
            Doing::Blow(k) => {
                let m = self.moves.get(BLOW[k].0);
                quick = if self.t < m.lands { QUICK[k].0 } else { QUICK[k].1 } * self.haste;
                let to = self.t + dt * quick;
                if self.t < m.lands && to >= m.lands {
                    self.landed = Some(k);
                }
                let over = if BLOW[k].1.is_some() { m.length } else { m.cuts.1 + 0.34 };
                if to >= over && self.again {
                    self.begin(Doing::Blow((k + 1) % BLOWS), 0.10);
                } else if to >= m.length {
                    if BLOW[k].1.is_some() { self.begin(Doing::Recovering(k), 0.03) } else { self.begin(Doing::Going, 0.25) }
                } else if BLOW[k].1.is_none() && to > m.length * 0.62 && speed > 0.6 {
                    self.begin(Doing::Going, 0.25);
                }
                Some(())
            }
            Doing::Skill(k, i) => {
                let part = &SKILL[k][i];
                let m = self.moves.get(BLOW[part.clip].0);
                quick = if self.t < m.lands { part.quick.0 } else { part.quick.1 } * self.haste;
                let to = self.t + dt * quick;
                if self.t < m.lands && to >= m.lands {
                    self.landed = Some(BLOWS + k);
                }
                if i + 1 < SKILL[k].len() {
                    if to >= m.cuts.1 + 0.05 { self.skill_part(k, i + 1) }
                } else if to >= m.length - 0.02 || to > m.cuts.1 + 0.30 && speed > 0.6 {
                    self.begin(Doing::Going, 0.28);
                }
                Some(())
            }
            Doing::Recovering(k) => {
                let m = self.moves.get(BLOW[k].1.unwrap());
                if self.t + dt >= m.length || self.t > 0.25 && speed > 0.6 {
                    self.begin(Doing::Going, 0.22);
                }
                Some(())
            }
            Doing::Dodging => {
                quick = 1.55;
                if self.t + dt * quick >= self.moves.get("Roll_RM").length * 0.86 {
                    self.begin(Doing::Going, 0.2);
                }
                Some(())
            }
            Doing::Hit(hard) => {
                quick = 1.1;
                if hard && self.t + dt * quick >= self.moves.get("Hit_Knockback").length + 0.25 {
                    self.begin(Doing::Rising, 0.20);
                } else if !hard && self.t + dt * quick >= self.moves.get("Hit_Chest").length * 0.9 {
                    self.begin(Doing::Going, 0.18);
                }
                Some(())
            }
            Doing::Rising => {
                quick = 1.45;
                if self.t + dt * quick >= self.moves.get("LayToIdle").length * 0.94 {
                    self.begin(Doing::Going, 0.2);
                }
                Some(())
            }
            Doing::Falling => Some(()),
        };
        let _ = name;
        let clip = match self.doing {
            Doing::Going => None,
            Doing::Blow(k) => Some(BLOW[k].0),
            Doing::Skill(k, i) => Some(BLOW[SKILL[k][i].clip].0),
            Doing::Recovering(k) => BLOW[k].1,
            Doing::Dodging => Some("Roll_RM"),
            Doing::Hit(h) => Some(if h { "Hit_Knockback" } else { "Hit_Chest" }),
            Doing::Rising => Some("LayToIdle"),
            Doing::Falling => Some("Death01"),
        };
        let (mut l, mut h) = match clip {
            Some(c) => {
                let m = self.moves.get(c);
                let was = self.t;
                self.t += dt * quick;
                // (the roll as recorded crosses eighteen feet: eleven is plenty)
                self.drive = (m.gone(self.t) - m.gone(was)) / dt.max(1e-4) * if self.doing == Doing::Dodging { 0.62 } else { 1.0 };
                m.pose(self.t)
            }
            None => {
                self.drive = Vec3::ZERO;
                self.going(dt)
            }
        };
        (self.spin, self.lift) = (0.0, 0.0);
        if let Doing::Skill(k, i) = self.doing {
            let (part, start) = (&SKILL[k][i], self.skill_from(k, i));
            let m = self.moves.get(BLOW[part.clip].0);
            // (round once and facing ahead again as the blade stops)
            let x = ((self.t - start) / (m.cuts.1 + 0.05 - start)).clamp(0.0, 1.0);
            self.spin = std::f32::consts::TAU * part.turns * x;
            let up = ((self.t - start) / (m.lands - start)).clamp(0.0, 1.0);
            self.lift = part.leap * 4.0 * up * (1.0 - up);
            if self.t < m.lands { self.drive.z = self.drive.z.max(0.0) + part.rush }
        }
        if let Some((fl, fh, fade)) = &self.from {
            if self.since < *fade {
                let k = self.since / fade;
                let k = k * k * (3.0 - 2.0 * k);
                l.iter_mut().zip(fl).for_each(|(a, b)| *a = b.slerp(*a, k));
                h = fh.lerp(h, k);
            } else {
                self.from = None;
            }
        }
        self.now = Some((l.clone(), h));
        (l, h)
    }

    /// On land or in the water, or partly from one to the other.
    fn going(&mut self, dt: f32) -> (Vec<Quat>, Vec3) {
        if self.wet < 0.005 {
            return self.on_foot(dt);
        }
        let mix = |a: (Vec<Quat>, Vec3), b: (Vec<Quat>, Vec3), k: f32| -> (Vec<Quat>, Vec3) { (a.0.iter().zip(&b.0).map(|(x, y)| x.slerp(*y, k)).collect(), a.1.lerp(b.1, k)) };
        let (still, along) = (self.moves.get("Swim_Idle_Loop"), self.moves.get("Swim_Fwd_Loop"));
        // (quicker strokes the faster she goes)
        let k = ((self.speed - 0.15) / 0.75).clamp(0.0, 1.0);
        let k = k * k * (3.0 - 2.0 * k);
        self.stroke = (self.stroke + dt * (0.75 + 0.35 * self.speed).min(1.7) / along.length).fract();
        let mut water = mix(still.pose(self.idle % still.length), along.pose(self.stroke * along.length), k);
        // (her head up out of it and her legs under, not flat on the top)
        let hips = self.moves.hips;
        water.0[hips] = Quat::from_rotation_x(-0.30 * k) * water.0[hips];
        if self.wet > 0.995 {
            return water;
        }
        let wet = self.wet;
        let land = self.on_foot(dt);
        mix(land, water, wet)
    }

    /// How far through a swimming stroke she is (0 to 1).
    pub fn stroke(&self) -> f32 {
        self.stroke
    }

    fn on_foot(&mut self, dt: f32) -> (Vec<Quat>, Vec3) {
        let mix = |a: (Vec<Quat>, Vec3), b: (Vec<Quat>, Vec3), k: f32| -> (Vec<Quat>, Vec3) { (a.0.iter().zip(&b.0).map(|(x, y)| x.slerp(*y, k)).collect(), a.1.lerp(b.1, k)) };
        let m = &self.moves;
        let still = |n: &str| { let c = m.get(n); c.pose(self.idle % c.length) };
        let stand = if self.guard < 0.01 { still("Idle_Loop") } else if self.guard > 0.99 { still("Sword_Idle") } else { mix(still("Idle_Loop"), still("Sword_Idle"), self.guard) };
        if self.speed < 0.04 {
            return stand;
        }
        let (walk, jog, sprint) = (m.get("Walk_Loop"), m.get("Jog_Fwd_Loop"), m.get("Sprint_Loop"));
        // between the two strides its speed falls between, both at the same moment of the stride
        let v = self.speed;
        let (a, b, k) = if v < jog.pace { (walk, jog, ((v - walk.pace * 1.15) / (jog.pace * 0.85 - walk.pace * 1.15).max(0.1)).clamp(0.0, 1.0)) } else { (jog, sprint, ((v - jog.pace * 1.1) / (sprint.pace * 0.92 - jog.pace * 1.1).max(0.1)).clamp(0.0, 1.0)) };
        let long = (a.pace * a.length) * (1.0 - k) + (b.pace * b.length) * k;
        self.phase = (self.phase + v * dt / long.max(0.2)).fract();
        let goes = if k < 0.01 { a.pose(self.phase * a.length) } else if k > 0.99 { b.pose(self.phase * b.length) } else { mix(a.pose(self.phase * a.length), b.pose(self.phase * b.length), k) };
        let on = (v / (walk.pace * 0.6).max(0.1)).clamp(0.0, 1.0);
        if on > 0.99 { goes } else { mix(stand, goes, on) }
    }

    /// Where a point fixed to the hand is in this pose.
    pub fn check(&self) -> String {
        USED.iter().map(|n| { let m = self.moves.get(n); let g = m.gone(m.length); format!("{n}: {:.2} s, pace {:.2}, goes {:.2} ahead {:.2} left, lands {:.2} cuts {:.2}-{:.2}\n", m.length, m.pace, g.z, g.x, m.lands, m.cuts.0, m.cuts.1) }).collect()
    }
}

/// A turn that takes `file`'s hand from rest to now (for what it holds).
pub fn hand_turn(rest: &Mat4, now: &Mat4) -> Mat4 {
    *now * rest.inverse()
}
