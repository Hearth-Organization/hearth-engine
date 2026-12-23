//! Those that stand on two feet: goblins, orcs, ogres, golems, the walking dead, ratkin, giants, and the upper halves of
//! arachnes, lamias and merfolk; their faces, what they wear and what they carry.

use super::*;

pub(super) struct Two {
    /// Of its height: head, shoulders' half width, belly.
    pub head: f32,
    pub broad: f32,
    pub belly: f32,
    pub legs: f32,
    pub arms: f32,
    /// Leaning forward.
    pub hunch: f32,
    pub limb: f32,
    pub skin: usize,
    /// 0 bare stone or bone, 1 a loincloth and wraps, 2 a tunic, 3 plate, 4 a robe.
    pub wears: u32,
    /// 0 nothing, 1 club, 2 sword, 3 spear, 4 axe, 5 staff, 6 daggers, 7 mace.
    pub holds: u32,
    pub bony: bool,
    /// Rough stone, sharp edged.
    pub rocky: bool,
    pub face: Face,
    /// Only from the waist up, at this height.
    pub waist_up: Option<f32>,
}

pub(super) const PERSON: Two = Two { head: 0.17, broad: 0.13, belly: 0.10, legs: 0.46, arms: 0.44, hunch: 0.1, limb: 0.044, skin: MAIN, wears: 2, holds: 0, bony: false, rocky: false, face: Face::Plain, waist_up: None };

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Face {
    Goblin,
    Orc,
    Rat,
    Lizard,
    Skull,
    Plain,
    Hollow,
    Frog,
    Kobold,
    Bird,
    Bug,
    Fox,
}

/// Gives back (hips, chest, head) bones.
pub(super) fn two(b: &mut Body, w: &mut Way, q: &Two, parent: Option<usize>) -> [usize; 3] {
    // (each its own build)
    let q = &{
        let mut by = |v: f32, much: f32| v * w.d.from(1.0 - much, 1.0 + much);
        let much = if parent.is_some() { 0.05 } else { 0.13 };
        Two { head: by(q.head, 0.07), broad: by(q.broad, much), belly: by(q.belly, much * 1.3), limb: by(q.limb, much), hunch: by(q.hunch, 0.4), ..*q }
    };
    b.melt = if q.rocky { 0.012 } else if q.bony { 0.016 } else { 0.032 };
    let hip_z = q.waist_up.unwrap_or(q.legs);
    let top = 1.0 - q.head * 1.05;
    let lean = q.hunch * 0.20;
    let hips = b.bone(parent, vec3(0.0, 0.0, hip_z));
    if parent.is_none() {
        b.slide(hips, Z, 0.004, 0.018, 0.0, 2.0);
    }
    b.turn(hips, Z, 0.0, 0.10, 0.0, 1.0);
    let waist = b.bone(Some(hips), vec3(0.0, -lean * 0.2, mix(hip_z, top, 0.35)));
    let chest = b.bone(Some(waist), vec3(0.0, -lean * 0.6, mix(hip_z, top, 0.70)));
    b.turn(waist, X, 0.02, 0.04, 0.0, 2.0);
    b.turn(chest, X, 0.03, 0.03, 0.15, 1.0);
    b.turn(chest, Z, 0.0, 0.14, 0.5, 1.0);
    let neck_at = vec3(0.0, -lean, top);
    let head = b.bone(Some(chest), neck_at);
    b.turn(head, X, 0.03, 0.04, 0.3, 1.0);
    b.turn(head, Z, 0.10, 0.06, 0.1, 1.0);
    let (cw, bw) = (q.broad, q.belly);
    let (hp, wp, cp) = (b.bones[hips].at, b.bones[waist].at, b.bones[chest].at);
    let s0 = q.skin;
    if q.bony {
        b.lump(hips, s0, hp, 0.030, cp, 0.026);
        b.lump(chest, s0, cp, 0.026, neck_at, 0.024);
        for s in [-1.0f32, 1.0] {
            b.lump(hips, s0, hp, 0.035, hp + vec3(s * cw * 0.55, 0.0, 0.025), 0.038);
            for k in 0..5 {
                let u = k as f32 / 4.0;
                let z = mix(wp.z + 0.02, cp.z + (top - cp.z) * 0.72, u);
                let r = cw * mix(0.62, 0.80, (u * PI * 0.8).sin());
                let y = -lean * mix(0.3, 0.8, u);
                b.lump(chest, s0, vec3(0.0, y + 0.03, z), 0.013, vec3(s * r, y, z - 0.012), 0.012);
                b.lump(chest, s0, vec3(s * r, y, z - 0.012), 0.012, vec3(s * 0.02, y - r * 0.72, z - 0.035), 0.010);
            }
        }
        b.lump(chest, s0, vec3(-cw * 0.95, -lean, top - 0.045), 0.018, vec3(cw * 0.95, -lean, top - 0.045), 0.018);
    } else if q.rocky {
        // boulders fitted together, a glowing heart
        b.ball(hips, s0, hp + Z * 0.02, cw * 0.62);
        b.ball(waist, DARK, wp, cw * 0.55);
        b.lump(chest, s0, cp + vec3(-cw * 0.42, 0.0, 0.02), cw * 0.62, cp + vec3(cw * 0.42, 0.0, 0.02), cw * 0.62);
        b.ball(chest, PALE, cp + vec3(0.0, -cw * 0.42, -0.02), cw * 0.40);
        b.egg(chest, GLOW, cp + vec3(0.0, -cw * 0.80, 0.0), vec3(cw * 0.17, cw * 0.09, cw * 0.17), Quat::IDENTITY);
    } else {
        // (what covers its body is its shape: cloth or plate over all of it, the neck bare)
        let (on, big) = match q.wears { 2 | 4 => (CLOTH, 1.06), 3 => (METAL, 1.14), _ => (s0, 1.0) };
        b.lump(hips, on, hp, bw * 0.92 * big, wp, bw * 1.05 * big);
        b.lump(waist, if on == s0 && q.belly > q.broad * 0.8 { PALE } else { on }, wp + vec3(0.0, -bw * 0.18, 0.0), bw * 0.98 * big, cp, cw * 0.62 * big);
        b.lump(chest, on, cp + vec3(-cw * 0.40, 0.0, 0.02), cw * 0.52 * big, cp + vec3(cw * 0.40, 0.0, 0.02), cw * 0.52 * big);
        b.lump(chest, s0, cp + Z * 0.03, cw * 0.5, neck_at, q.head * 0.36);
        if on != s0 {
            let ring = |r: f32, j: f32| vec3((-j * TAU).cos() * r, (-j * TAU).sin() * r * 0.9, 0.0);
            let c = cp.lerp(neck_at, 0.62);
            b.grid(chest, ACCENT, 3, 24, &|i, j| c + ring(q.head * 0.40 + cw * 0.10 * (i * PI).sin(), j) + Z * (0.5 - i) * cw * 0.22);
        }
    }
    let h = q.head * 0.52;
    let hc = neck_at + vec3(0.0, -h * 0.30 * (1.0 + q.hunch), h * 0.92);
    face(b, w, head, hc, h, q);
    // arms
    for s in [-1.0f32, 1.0] {
        let a = cp + vec3(s * cw, 0.0, (top - cp.z) * 0.45);
        let len = q.arms;
        let elbow = a + vec3(s * len * 0.13, len * 0.05, -len * 0.48);
        let wrist = elbow + vec3(s * len * 0.02, -len * 0.20, -len * 0.42);
        let g = q.limb * if q.bony { 0.42 } else { 1.0 };
        if q.rocky {
            let l = b.limb(chest, s0, &[(a, g * 0.8), (elbow, g * 0.9), (wrist, g)]);
            b.ball(l[0], s0, a, g * 1.55);
            b.ball(l[1], DARK, elbow, g * 1.05);
            b.ball(l[1], s0, elbow.lerp(wrist, 0.6), g * 1.45);
            b.ball(l[2], s0, wrist, g * 1.40);
            arm_sway(b, &l, s);
            continue;
        }
        let l = b.limb(chest, s0, &[(a, g * 1.18), (elbow, g * 0.86), (wrist, g * 0.66)]);
        b.lump(l[2], s0, wrist, g * 0.72, wrist + vec3(0.0, -g * 0.5, -g * 0.9), g * 0.74);
        for k in 0..3 {
            let p = wrist + vec3((k as f32 - 1.0) * g * 0.42, -g * 0.9, -g);
            b.lump(l[2], s0, p, g * 0.26, p + vec3(0.0, -g * 0.25, -g * 0.75), g * 0.20);
            if matches!(q.face, Face::Goblin | Face::Rat | Face::Lizard | Face::Kobold | Face::Skull | Face::Hollow) {
                let c = p + vec3(0.0, -g * 0.25, -g * 0.85);
                b.horn(l[2], BONE, c, c - Z * g * 0.2, c + vec3(0.0, -g * 0.15, -g * 0.55), g * 0.13);
            }
        }
        arm_sway(b, &l, s);
        let cuff = |i: f32, j: f32, r: f32| (X * (-j * TAU).cos() + Y * (-j * TAU).sin()) * g * r + elbow.lerp(wrist, i);
        if q.wears == 3 {
            // shoulder plates and bracers
            b.egg(l[0], METAL, a + vec3(s * g * 0.3, 0.0, g * 0.5), vec3(g * 1.9, g * 1.8, g * 1.35), Quat::from_rotation_y(s * 0.4));
            b.egg(l[0], ACCENT, a + vec3(s * g * 0.4, 0.0, g * 1.7), vec3(g * 0.4, g * 1.3, g * 0.25), Quat::from_rotation_y(s * 0.4));
            b.grid(l[1], METAL, 3, 12, &|i, j| cuff(mix(0.25, 0.95, i), j, mix(1.25, 0.95, i)));
        } else if !q.bony && q.wears >= 2 {
            // sleeves
            b.lump(l[0], CLOTH, a, g * 1.42, elbow, g * 1.16);
            b.grid(l[0], ACCENT, 2, 12, &|i, j| cuff(-0.04 + 0.10 * i, j, 1.30));
        }
        if q.wears == 1 || q.wears == 2 {
            b.grid(l[1], if q.wears == 1 { CLOTH } else { DARK }, 3, 12, &|i, j| cuff(mix(0.45, 0.95, i), j, mix(1.05, 0.90, i)));
        }
        if s < 0.0 || q.holds == 6 {
            weapon(b, l[2], wrist + vec3(0.0, -g * 0.9, -g * 1.1), q.holds, w);
        }
    }
    // legs
    if q.waist_up.is_none() {
        for s in [-1.0f32, 1.0] {
            let a = hp + vec3(s * cw * 0.45, 0.0, -0.01);
            let g = q.limb * if q.bony { 0.46 } else { 1.0 };
            let foot = vec3(s * cw * 0.55, 0.0, g * 0.5);
            let knee = a.lerp(foot, 0.5) + vec3(s * 0.01, -0.03, 0.0);
            let l = b.limb(hips, if q.wears >= 2 && !q.bony { DARK } else { s0 }, &[(a, g * 1.45), (knee, g * 1.02), (foot + vec3(0.0, 0.01, g * 0.4), g * 0.74)]);
            if q.rocky {
                b.ball(l[0], s0, a.lerp(knee, 0.5), g * 1.5);
                b.ball(l[1], s0, knee.lerp(foot, 0.6), g * 1.45);
            }
            let boot = if q.wears >= 2 && !q.bony { DARK } else { s0 };
            b.lump(l[2], boot, foot + vec3(0.0, g * 0.35, 0.0), g * 0.72, foot + vec3(s * g * 0.2, -g * 1.9, -g * 0.02), g * 0.62);
            let ph = if s < 0.0 { 0.0 } else { 0.5 };
            b.turn(l[0], X, 0.0, 0.46, ph, 1.0);
            b.fold(l[1], X, 0.80, ph + 0.75);
            b.turn(l[2], X, 0.0, 0.20, ph + 0.30, 1.0);
            if q.wears == 3 {
                b.grid(l[1], METAL, 3, 12, &|i, j| knee.lerp(foot, mix(0.05, 0.85, i)) + (X * (-j * TAU).cos() + Y * (-j * TAU).sin()) * g * mix(1.35, 1.0, i));
                b.egg(l[1], METAL, knee - Y * g * 0.8, vec3(g * 0.8, g * 0.5, g * 0.8), Quat::IDENTITY);
            }
        }
    }
    dress(b, q, [hips, waist, chest], [hp, wp, cp], lean, hip_z);
    b.stride = q.legs * 1.9;
    b.beat = (3.2, 0.95);
    [hips, chest, head]
}

fn dress(b: &mut Body, q: &Two, bones: [usize; 3], at: [Vec3; 3], lean: f32, hip_z: f32) {
    let ([hips, waist, chest], [hp, wp, cp], cw, bw) = (bones, at, q.broad, q.belly);
    match q.wears {
        1 => {
            // a kilt of hides, a belt, a strap over the shoulder
            b.grid(hips, CLOTH, 5, 36, &|i, j| {
                let a = -j * TAU;
                let r = bw * 1.06 + 0.02 + 0.05 * i + 0.008 * (a * 8.0).sin() * i;
                hp + vec3(a.cos() * r.max(cw * 0.85), a.sin() * r, 0.03 - i * hip_z * (0.44 + 0.05 * (a * 5.0).sin()))
            });
            b.grid(hips, DARK, 2, 24, &|i, j| hp + vec3((-j * TAU).cos() * (bw * 1.10 + 0.025).max(cw * 0.87), (-j * TAU).sin() * (bw * 1.08 + 0.025), 0.04 - i * 0.045));
            b.egg(hips, ACCENT, hp + vec3(0.0, -bw * 1.08 - 0.03, 0.018), vec3(0.024, 0.012, 0.024), Quat::IDENTITY);
        }
        2 | 4 => {
            let (lo, flare) = if q.wears == 4 { (0.03f32, 0.55f32) } else { (hip_z * 0.55, 0.28) };
            let z1 = cp.z + 0.05;
            let body = |t: f32, j: f32| {
                let a = -j * TAU;
                let r = mix(cw * 0.92, bw * 1.14, smooth(0.0, 0.4, t)) + flare * cw * smooth(0.35, 1.0, t) + 0.020 + 0.010 * (a * 9.0).sin() * t;
                vec3(a.cos() * r * 1.08, a.sin() * r * 0.94 - lean * mix(0.65, 0.0, smooth(0.0, 0.5, t)), mix(z1, lo, t))
            };
            let out = |j: f32| vec3((-j * TAU).cos(), (-j * TAU).sin(), 0.0);
            b.grid(hips, CLOTH, 8, 32, &|i, j| body(0.42 + i * 0.58, j));
            b.grid(hips, ACCENT, 1, 32, &|i, j| body(0.94 + i * 0.06, j) + out(j) * 0.006);
            b.grid(waist, DARK, 1, 24, &|i, j| body(0.40 + i * 0.05, j) + out(j) * 0.010);
            b.egg(waist, ACCENT, body(0.425, 0.25) - Y * 0.012, vec3(0.022, 0.010, 0.020), Quat::IDENTITY);
        }
        3 => {
            // a ridge down the breastplate, a belt
            b.lump(chest, ACCENT, cp + vec3(0.0, -cw * 0.56, 0.05), 0.012, wp + vec3(0.0, -bw * 1.30, 0.02), 0.012);
            b.grid(hips, DARK, 2, 24, &|i, j| hp + vec3((-j * TAU).cos() * (bw * 1.12 + 0.02), (-j * TAU).sin() * (bw * 1.10 + 0.02), 0.06 - i * 0.04));
            b.egg(chest, GLOW, cp + vec3(0.0, -cw * 0.62, 0.03), vec3(0.024, 0.014, 0.032), Quat::IDENTITY);
            for k in 0..6 {
                let a = k as f32 / 6.0 * TAU + 0.52;
                b.sheet(hips, METAL, 4, 4, 0.005, &|i, j| {
                    let a = a + (j - 0.5) * 0.95;
                    let r = bw * 1.10 + 0.03 + 0.05 * i;
                    hp + vec3(a.cos() * r, a.sin() * r, 0.05 - i * hip_z * 0.36)
                });
            }
        }
        _ => {}
    }
}

pub(super) fn arm_sway(b: &mut Body, l: &[usize], s: f32) {
    let ph = if s < 0.0 { 0.5 } else { 0.0 };
    b.turn(l[0], X, 0.04, 0.36, ph, 1.0);
    b.turn(l[0], Y, 0.03 * s, 0.03 * s, 0.2, 1.0);
    b.turn(l[1], X, 0.05, 0.05, ph + 0.1, 1.0);
    b.fold(l[1], X, -0.40, ph + 0.5);
}

fn face(b: &mut Body, w: &mut Way, head: usize, c: Vec3, h: f32, q: &Two) {
    let s0 = q.skin;
    let f = |x: f32, y: f32, z: f32| c + vec3(x, -y, z) * h;
    let jaw = b.bone(Some(head), f(0.0, 0.1, -0.35));
    b.turn(jaw, X, 0.03, 0.05, 0.4, 1.0);
    match q.face {
        Face::Goblin => {
            b.ball(head, s0, f(0.0, 0.0, 0.15), h * 0.92);
            b.lump(jaw, s0, f(0.0, 0.25, -0.45), h * 0.52, f(0.0, 0.50, -0.55), h * 0.36);
            // a long nose, great ears, a crooked grin
            b.lump(head, s0, f(0.0, 0.80, 0.05), h * 0.20, f(0.0, 1.45, -0.28), h * 0.15);
            b.lump(head, DARK, f(-0.30, 0.80, -0.40), h * 0.05, f(0.34, 0.80, -0.34), h * 0.05);
            for s in [-1.0f32, 1.0] {
                let e = f(s * 0.80, 0.0, 0.15);
                let ear = |i: f32, j: f32, k: f32| e + vec3(s * i * 1.55, 0.30 * i, 0.45 * i) * h * k + Z * (j - 0.5) * h * 0.85 * k * (1.0 - i).powf(0.7) * (0.7 + i);
                b.sheet(head, s0, 7, 5, h * 0.05, &|i, j| ear(i, j, 1.0));
                b.sheet(head, PALE, 6, 4, h * 0.02, &|i, j| ear(i, j, 0.75) - Y * h * 0.09);
                let p = f(s * 0.26, 0.86, -0.42);
                b.horn(jaw, BONE, p, p + Z * h * 0.12, p + vec3(s * 0.04, -0.05, 0.34) * h, h * 0.075);
            }
            b.eyes(head, f(0.0, 0.72, 0.30), h * 0.40, h * 0.25, true);
        }
        Face::Orc => {
            b.ball(head, s0, f(0.0, 0.0, 0.10), h * 0.88);
            b.lump(head, s0, f(-0.45, 0.62, 0.32), h * 0.24, f(0.45, 0.62, 0.32), h * 0.24);
            b.lump(jaw, s0, f(-0.22, 0.42, -0.50), h * 0.50, f(0.22, 0.42, -0.50), h * 0.50);
            b.ball(head, s0, f(0.0, 0.88, 0.02), h * 0.22);
            for s in [-1.0f32, 1.0] {
                let p = f(s * 0.36, 0.86, -0.42);
                b.horn(jaw, BONE, p, p + vec3(s * 0.12, -0.10, 0.2) * h, p + vec3(s * 0.10, -0.12, 0.62) * h, h * 0.12);
                let e = f(s * 0.82, -0.05, 0.12);
                b.sheet(head, s0, 5, 4, h * 0.05, &|i, j| e + vec3(s * i * 0.70, 0.2 * i, 0.35 * i) * h + Z * (j - 0.5) * h * 0.48 * (1.0 - i * 0.9));
            }
            b.gems(head, f(0.0, 0.82, 0.14), h * 0.32, h * 0.15, false);
            // a crest of hair
            for k in 0..6 {
                let a = k as f32 / 5.0 * 1.9 + 0.7;
                let p = f(0.0, a.cos() * 0.80, 0.10 + a.sin() * 0.88);
                b.lump(head, DARK, p, h * 0.20, p + vec3(0.0, 0.30, 0.42) * h, h * 0.05);
            }
        }
        Face::Rat | Face::Fox | Face::Kobold | Face::Lizard => {
            let snout = match q.face {
                Face::Fox => 1.15f32,
                Face::Kobold => 1.0,
                _ => 1.35,
            };
            b.ball(head, s0, f(0.0, 0.0, 0.10), h * 0.80);
            b.lump(head, s0, f(0.0, 0.45, 0.02), h * 0.50, f(0.0, snout, -0.18), h * 0.20);
            b.lump(jaw, PALE, f(0.0, 0.30, -0.34), h * 0.36, f(0.0, snout * 0.92, -0.36), h * 0.14);
            b.egg(head, BLACK, f(0.0, snout + 0.20, -0.10), vec3(0.12, 0.08, 0.09) * h, Quat::IDENTITY);
            for s in [-1.0f32, 1.0] {
                let e = f(s * 0.48, -0.05, 0.62);
                match q.face {
                    Face::Rat => {
                        let lay = Quat::from_rotation_z(-s * 0.35);
                        b.egg(head, s0, e + vec3(s * 0.32, 0.0, 0.18) * h, vec3(0.46, 0.09, 0.46) * h, lay);
                        b.egg(head, PALE, e + vec3(s * 0.32, -0.07, 0.18) * h, vec3(0.34, 0.07, 0.34) * h, lay);
                    }
                    Face::Fox => {
                        b.sheet(head, s0, 5, 5, h * 0.05, &|i, j| e + vec3(s * 0.15 * i, 0.05, 1.05 * i) * h + X * (j - 0.5) * h * 0.62 * (1.0 - i));
                        b.sheet(head, DARK, 5, 5, h * 0.02, &|i, j| e + vec3(s * 0.12 * i, -0.04, 0.80 * i) * h + X * (j - 0.5) * h * 0.36 * (1.0 - i));
                    }
                    _ => b.horn(head, BONE, e, e + vec3(s * 0.15, 0.55, 0.40) * h, e + vec3(s * 0.10, 1.15, 0.45) * h, h * 0.13),
                }
                for k in 0..3 {
                    let p = f(s * 0.16, snout * (0.55 + 0.22 * k as f32), -0.25);
                    b.horn(head, BONE, p, p - Z * h * 0.06, p - Z * h * 0.17, h * 0.045);
                }
            }
            b.gems(head, f(0.0, 0.66, 0.34), h * 0.46, h * 0.20, q.face != Face::Rat);
            if q.face == Face::Lizard {
                for k in 0..5 {
                    let y = k as f32 * 0.32;
                    let p = f(0.0, 0.5 - y, 0.80 - (y - 0.3).powi(2) * 0.5);
                    b.horn(head, ACCENT, p, p + vec3(0.0, 0.1, 0.25) * h, p + vec3(0.0, 0.35, 0.5) * h, h * 0.10);
                }
            }
        }
        Face::Skull => {
            b.ball(head, s0, f(0.0, -0.05, 0.22), h * 0.80);
            b.lump(head, s0, f(0.0, 0.40, -0.02), h * 0.52, f(0.0, 0.62, -0.28), h * 0.30);
            b.lump(jaw, s0, f(0.0, 0.32, -0.62), h * 0.28, f(0.0, 0.62, -0.70), h * 0.22);
            for s in [-1.0f32, 1.0] {
                b.egg(head, BLACK, f(s * 0.32, 0.72, 0.18), vec3(0.25, 0.20, 0.25) * h, Quat::IDENTITY);
                b.egg(head, GLOW, f(s * 0.32, 0.88, 0.18), Vec3::splat(h * 0.105), Quat::IDENTITY);
                b.lump(head, s0, f(s * 0.56, 0.45, -0.05), h * 0.16, f(s * 0.40, 0.60, -0.15), h * 0.13);
            }
            b.egg(head, BLACK, f(0.0, 0.94, -0.08), vec3(0.09, 0.07, 0.12) * h, Quat::IDENTITY);
            for k in 0..6 {
                let x = (k as f32 - 2.5) * 0.105;
                b.egg(head, BONE, f(x, 0.92 - x * x * 1.6, -0.40), vec3(0.046, 0.05, 0.10) * h, Quat::IDENTITY);
                b.egg(jaw, BONE, f(x, 0.85 - x * x * 1.6, -0.56), vec3(0.046, 0.05, 0.09) * h, Quat::IDENTITY);
            }
        }
        Face::Frog => {
            b.lump(head, s0, f(-0.30, 0.0, 0.0), h * 0.82, f(0.30, 0.0, 0.0), h * 0.82);
            b.lump(jaw, PALE, f(-0.32, 0.20, -0.38), h * 0.56, f(0.32, 0.20, -0.38), h * 0.56);
            for s in [-1.0f32, 1.0] {
                b.ball(head, s0, f(s * 0.52, 0.30, 0.72), h * 0.36);
                b.eye(head, f(s * 0.55, 0.52, 0.78), h * 0.27, vec3(s * 0.55, -1.0, 0.1), true);
            }
            b.lump(head, DARK, f(-0.6, 0.72, -0.12), h * 0.05, f(0.6, 0.72, -0.12), h * 0.05);
        }
        Face::Bird => {
            b.ball(head, s0, f(0.0, 0.0, 0.10), h * 0.78);
            let p = f(0.0, 0.70, -0.02);
            b.horn(head, ACCENT, p, p + vec3(0.0, -0.5, 0.05) * h, p + vec3(0.0, -0.72, -0.35) * h, h * 0.22);
            for k in 0..5 {
                let x = (k as f32 - 2.0) * 0.16;
                let p = f(x, -0.2, 0.75);
                b.lump(head, ACCENT, p, h * 0.16, p + vec3(x, 0.65, 0.65) * h, h * 0.04);
            }
            b.eyes(head, f(0.0, 0.55, 0.22), h * 0.38, h * 0.21, false);
        }
        Face::Bug => {
            b.ball(head, s0, f(0.0, 0.0, 0.05), h * 0.76);
            for s in [-1.0f32, 1.0] {
                b.egg(head, IRIS, f(s * 0.48, 0.42, 0.22), vec3(0.34, 0.36, 0.44) * h, Quat::IDENTITY);
                b.egg(head, WHITE, f(s * 0.60, 0.74, 0.42), Vec3::splat(h * 0.08), Quat::IDENTITY);
                let p = f(s * 0.22, 0.45, 0.68);
                b.horn(head, DARK, p, p + vec3(s * 0.35, -0.3, 0.8) * h, p + vec3(s * 0.75, -0.75, 1.15) * h, h * 0.06);
                let m = f(s * 0.22, 0.62, -0.42);
                b.horn(jaw, BONE, m, m + vec3(s * 0.25, -0.2, -0.1) * h, m + vec3(-s * 0.12, -0.35, -0.22) * h, h * 0.10);
            }
        }
        Face::Hollow => {
            b.ball(head, s0, f(0.0, 0.0, 0.18), h * 0.86);
            b.lump(jaw, s0, f(0.0, 0.18, -0.38), h * 0.50, f(0.0, 0.34, -0.52), h * 0.34);
            for s in [-1.0f32, 1.0] {
                b.egg(head, BLACK, f(s * 0.32, 0.74, 0.16), vec3(0.22, 0.18, 0.25) * h, Quat::IDENTITY);
                b.egg(head, GLOW, f(s * 0.32, 0.89, 0.16), vec3(0.09, 0.06, 0.09) * h, Quat::IDENTITY);
            }
            b.egg(jaw, BLACK, f(0.0, 0.66, -0.40), vec3(0.22, 0.12, 0.16) * h, Quat::IDENTITY);
        }
        Face::Plain => {
            b.ball(head, s0, f(0.0, 0.0, 0.18), h * 0.86);
            b.lump(jaw, s0, f(0.0, 0.18, -0.38), h * 0.50, f(0.0, 0.34, -0.52), h * 0.34);
            b.eyes(head, f(0.0, 0.66, 0.16), h * 0.33, h * 0.21, false);
            b.lump(head, s0, f(0.0, 0.82, 0.0), h * 0.07, f(0.0, 0.92, -0.12), h * 0.07);
            b.lump(head, DARK, f(-0.16, 0.74, -0.36), h * 0.035, f(0.16, 0.74, -0.36), h * 0.035);
            // hair, long at the back
            for k in 0..9 {
                let a = (k as f32 / 8.0 - 0.5) * 3.9;
                let p = f(a.sin() * 0.55, -a.cos() * 0.45, 0.62);
                let e = f(a.sin() * 0.95, -a.cos() * 0.70 - 0.1, -0.85);
                b.lump(head, ACCENT, p, h * 0.34, p.lerp(e, 0.5) + (p - f(0.0, 0.0, 0.62)) * 0.25, h * 0.27);
                b.lump(head, ACCENT, p.lerp(e, 0.5) + (p - f(0.0, 0.0, 0.62)) * 0.25, h * 0.27, e, h * 0.06);
            }
            for k in 0..5 {
                let x = (k as f32 - 2.0) * 0.26;
                b.lump(head, ACCENT, f(x * 0.8, 0.50, 0.88), h * 0.24, f(x * 1.35, 0.86 - x * x * 0.5, 0.40 - 0.12 * (k % 2) as f32), h * 0.05);
            }
        }
    }
    if w.has(&["oni", "demon", "imp", "fiend", "devil", "infernal", "pit", "burning", "dragon", "ifrit", "djinn", "titan"]) {
        for s in [-1.0f32, 1.0] {
            let p = f(s * 0.42, 0.35, 0.80);
            b.horn(head, BONE, p, p + vec3(s * 0.45, 0.0, 0.5) * h, p + vec3(s * 0.25, 0.05, 1.25) * h, h * 0.16);
        }
    }
    if w.royal() {
        crown(b, head, f(0.0, 0.0, 1.08), h * 0.58);
    }
}

pub(super) fn weapon(b: &mut Body, bone: usize, p: Vec3, kind: u32, w: &mut Way) {
    let up = vec3(0.0, -0.45, 0.89).normalize();
    let across = up.cross(X);
    let k = w.d.from(0.9, 1.15);
    let blade = |b: &mut Body, a: Vec3, long: f32, wide: f32| {
        let side = up.cross(X).normalize_or(Y);
        for s in [-1.0f32, 1.0] {
            b.grid(bone, METAL, 8, 4, &|i, j| {
                let q = (1.0 - (i * 1.05 - 0.05).max(0.0).powi(5)).max(0.0) * wide;
                a + up * long * i + side * (j - 0.5) * 2.0 * q * s + X * s * wide * 0.22 * (1.0 - ((j - 0.5) * 2.0).abs())
            });
        }
    };
    match kind {
        1 => {
            b.grid(bone, DARK, 8, 10, &|i, j| p + up * mix(-0.10, 0.42, i) * k + (X * (j * TAU).cos() + across * (j * TAU).sin()) * mix(0.016, 0.055, i * i));
            b.egg(bone, DARK, p + up * 0.42 * k, Vec3::splat(0.055), Quat::IDENTITY);
            for i in 0..6 {
                let a = i as f32 * 2.4;
                let o = X * a.cos() + across * a.sin();
                let q = p + up * (0.24 + 0.03 * i as f32) * k + o * 0.04;
                b.horn(bone, BONE, q, q + o * 0.03, q + o * 0.06, 0.014);
            }
        }
        2 | 6 => {
            b.bar(bone, DARK, p - up * 0.07, p + up * 0.05, 0.014);
            b.bar(bone, ACCENT, p + up * 0.05 - across * 0.06, p + up * 0.05 + across * 0.06, 0.012);
            blade(b, p + up * 0.06, if kind == 6 { 0.20 } else { 0.52 * k }, if kind == 6 { 0.018 } else { 0.028 });
        }
        3 => {
            b.bar(bone, DARK, p - up * 0.40, p + up * 0.62, 0.012);
            blade(b, p + up * 0.62, 0.17, 0.034);
            b.egg(bone, ACCENT, p + up * 0.60, vec3(0.022, 0.022, 0.03), Quat::IDENTITY);
        }
        4 => {
            b.bar(bone, DARK, p - up * 0.16, p + up * 0.48, 0.016);
            for s in [-1.0f32, 1.0] {
                b.sheet(bone, METAL, 5, 6, 0.008, &|i, j| p + up * (0.38 + (j - 0.5) * mix(0.07, 0.26, i)) + across * s * (0.01 + 0.15 * i + 0.03 * (1.0 - ((j - 0.5) * 2.0).powi(2)) * i));
            }
        }
        5 => {
            b.bar(bone, DARK, p - up * 0.40, p + up * 0.55, 0.013);
            let c = p + up * 0.62;
            b.egg(bone, GLOW, c, Vec3::splat(0.045), Quat::IDENTITY);
            for i in 0..4 {
                let a = i as f32 / 4.0 * TAU;
                let o = X * a.cos() + across * a.sin();
                b.horn(bone, BONE, p + up * 0.54, c + o * 0.10 - up * 0.02, c + o * 0.03 + up * 0.09, 0.016);
            }
        }
        7 => {
            b.bar(bone, DARK, p - up * 0.12, p + up * 0.36, 0.015);
            let c = p + up * 0.40;
            b.egg(bone, METAL, c, Vec3::splat(0.055), Quat::IDENTITY);
            for i in 0..12 {
                let v = (1.0 - 2.0 * (i as f32 + 0.5) / 12.0f32).acos();
                let u = i as f32 * 2.4;
                let o = vec3(v.sin() * u.cos(), v.sin() * u.sin(), v.cos());
                b.horn(bone, METAL, c + o * 0.045, c + o * 0.07, c + o * 0.10, 0.013);
            }
        }
        _ => {}
    }
}

/// What a two-legged one is like, by its line and how far it's grown.
pub(super) fn folk(w: &Way) -> Two {
    let t = w.t;
    let arms = [1, 2, 4, 3, 7][(w.f.stage as usize + w.f.track.len()) % 5];
    let wears = if t > 0.34 { 3 } else if t > 0.12 { 2 } else { 1 };
    let magic = w.has(&["mage", "shaman", "witch", "hex", "priest", "sage", "seer", "caller", "oracle", "lich", "speaker", "sorcer", "adept", "necro", "alchem", "warlock", "elder", "druid", "mystic"]);
    let or = |a: u32| if magic { 5 } else { a };
    let q = match w.f.track.as_str() {
        "Tribe" | "Hex" | "Knife" => Two { head: mix(0.33, 0.17, t * 1.6).max(0.17), broad: mix(0.11, 0.18, t), belly: mix(0.12, 0.13, t), legs: 0.36, hunch: mix(0.6, 0.15, t), limb: mix(0.036, 0.055, t), wears, holds: or(if w.f.track == "Knife" { 6 } else { arms }), face: if w.has(&["oni"]) { Face::Orc } else { Face::Goblin }, ..PERSON },
        "Hob" | "Orc" | "Bloodrite" => Two { head: 0.16, broad: mix(0.17, 0.21, t), belly: mix(0.13, 0.14, t), legs: 0.40, arms: 0.48, hunch: 0.40, limb: mix(0.055, 0.066, t), wears, holds: or(arms), face: Face::Orc, ..PERSON },
        "Tunnels" => Two { head: 0.25, broad: 0.10, belly: 0.09, legs: 0.38, arms: 0.40, hunch: 0.5, limb: 0.034, wears, holds: or(3), face: Face::Kobold, ..PERSON },
        "Ratkin" => Two { head: 0.24, broad: 0.10, belly: 0.11, legs: 0.36, arms: 0.42, hunch: 0.6, limb: 0.034, wears: wears.max(2), holds: or(6), face: Face::Rat, ..PERSON },
        "Lizard" | "Scale" | "Dragonblood" => Two { broad: mix(0.13, 0.18, t), belly: 0.11, legs: 0.42, arms: 0.45, hunch: 0.45, limb: 0.048, wears, holds: or(3), face: Face::Lizard, ..PERSON },
        "Infernal" => Two { head: mix(0.28, 0.15, t * 2.0).max(0.15), broad: mix(0.10, 0.19, t), legs: 0.42, arms: 0.45, hunch: mix(0.5, 0.05, t), limb: mix(0.030, 0.055, t), wears, holds: if t > 0.2 { arms } else { 0 }, face: Face::Goblin, ..PERSON },
        "Rot" | "Hunger" => Two { broad: mix(0.13, 0.22, t), belly: if w.f.track == "Rot" { mix(0.12, 0.22, t) } else { 0.08 }, legs: 0.42, arms: 0.52, hunch: 0.8, limb: 0.046, wears: if t < 0.3 { 2 } else { 1 }, face: Face::Hollow, ..PERSON },
        "Giantkin" => Two { head: 0.13, broad: 0.20, belly: 0.19, legs: 0.36, arms: 0.50, hunch: 0.4, limb: 0.066, wears: 1, holds: [1, 1, 4, 7][w.f.stage as usize % 4], face: Face::Orc, ..PERSON },
        "Swamp" => Two { head: 0.22, broad: 0.15, belly: 0.17, legs: 0.30, hunch: 0.4, limb: 0.046, wears, holds: or(3), face: Face::Frog, ..PERSON },
        "Kin" | "Pack" | "Tails" | "Shrine" | "Moonhop" => Two { head: 0.18, broad: 0.15, legs: 0.44, arms: 0.45, hunch: 0.2, limb: 0.045, wears: wears.max(2), holds: or(2), face: Face::Fox, ..PERSON },
        "Sky" => Two { head: 0.19, broad: 0.10, belly: 0.085, legs: 0.44, arms: 0.36, hunch: 0.2, limb: 0.034, wears: wears.max(2), face: Face::Bird, ..PERSON },
        "Horn" | "Blade" | "Hive" | "Silk" | "Dust" | "Colony" | "Stinger" | "Shell" => Two { broad: 0.15, belly: 0.09, legs: 0.44, arms: 0.45, limb: 0.042, wears: wears.max(2), holds: or(arms), face: Face::Bug, ..PERSON },
        "Gravemage" | "Bone" => Two { broad: 0.125, belly: 0.08, legs: 0.48, arms: 0.45, hunch: 0.15, limb: 0.046, wears: 4, holds: 5, bony: true, face: Face::Skull, ..PERSON },
        "Earth" => Two { head: 0.12, broad: 0.22, belly: 0.15, legs: 0.34, arms: 0.52, hunch: 0.4, limb: 0.068, wears: 0, rocky: true, face: Face::Hollow, ..PERSON },
        _ => Two { wears: if magic || t > 0.5 && t < 0.7 { 4 } else { wears.max(2) }, holds: or(arms.max(2)), ..PERSON },
    };
    if q.wears == 3 && magic { Two { wears: 4, ..q } } else { q }
}
