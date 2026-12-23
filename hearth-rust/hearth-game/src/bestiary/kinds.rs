//! Beasts, dragons, serpents, crawlers and what flies; and which kind of body a form gets.

use super::folk::{Face, PERSON, Two, folk, two};
use super::*;

/// A wing from a shoulder: 0 a leathery one on fingers, 1 a feathered one, 2 an insect's glassy pair, 3 a moth's. `s` the side.
pub(super) fn wing(b: &mut Body, parent: usize, at: Vec3, s: f32, long: f32, kind: u32, beat: (f32, f32)) {
    let root = b.bone(Some(parent), at);
    let elbow = at + vec3(s * long * 0.42, long * 0.10, long * 0.34);
    let out = b.bone(Some(root), elbow);
    b.turn(root, Y, beat.0 * -s, beat.1 * -s, 0.0, 1.0);
    b.turn(out, Y, beat.0 * -s * 0.7, beat.1 * -s * 0.8, 0.16, 1.0);
    let tip = at + vec3(s * long, long * 0.22, long * 0.28);
    match kind {
        0 => {
            b.lump(root, MAIN, at, long * 0.050, elbow, long * 0.032);
            b.lump(out, MAIN, elbow, long * 0.032, tip, long * 0.010);
            b.horn(out, BONE, elbow, elbow + Z * long * 0.06, elbow + vec3(s * 0.02, -0.06, 0.13) * long, long * 0.022);
            // the skin between: scalloped along its foot
            let ends = [tip, at + vec3(s * long * 0.86, long * 0.46, -long * 0.05), at + vec3(s * long * 0.56, long * 0.56, -long * 0.13), at + vec3(s * long * 0.22, long * 0.50, -long * 0.13), at + vec3(0.0, long * 0.40, -long * 0.03)];
            for w in 0..4 {
                let (p, q) = (ends[w], ends[w + 1]);
                let from = if w == 3 { at } else { elbow };
                let bone = if w >= 2 { root } else { out };
                b.sheet(bone, ACCENT, 6, 6, long * 0.004, &|i, j| {
                    let e = p.lerp(q, j).lerp(from, 0.16 * (j * PI).sin());
                    from.lerp(e, i) + Y * long * 0.03 * (i * PI).sin()
                });
                b.lump(bone, MAIN, from, long * 0.014, p, long * 0.006);
            }
            b.sheet(root, ACCENT, 5, 5, long * 0.004, &|i, j| elbow.lerp(at, j).lerp(ends[3], i));
        }
        1 => {
            b.lump(root, PALE, at, long * 0.075, elbow, long * 0.055);
            b.lump(out, PALE, elbow, long * 0.055, tip, long * 0.018);
            // feathers: three rows, longest at the tip
            for row in 0..3 {
                let n = 11 - row * 2;
                for k in 0..n {
                    let t = k as f32 / (n - 1) as f32;
                    let base = if t < 0.45 { at.lerp(elbow, t / 0.45) } else { elbow.lerp(tip, (t - 0.45) / 0.55) };
                    let l = long * mix(0.34, 0.62, t) * (1.0 - row as f32 * 0.26);
                    let way = vec3(s * mix(0.12, 0.95, t * t), 0.42, -mix(0.95, 0.45, t)).normalize();
                    let side = way.cross(Y).normalize_or(X);
                    let off = Y * (row as f32 * 0.012 + 0.01) * long;
                    b.sheet(if t < 0.45 { root } else { out }, if row == 0 { MAIN } else { PALE }, 5, 2, long * 0.004, &|i, j| base - off + way * l * i + side * (j - 0.5) * long * 0.11 * (1.0 - (i * 1.15 - 0.15).max(0.0).powi(4)).max(0.0).sqrt());
                }
            }
        }
        _ => {
            let moth = kind == 3;
            for (k, (ang, l)) in [(0.45f32, 1.0f32), (-0.35, 0.74)].into_iter().enumerate() {
                let bone = if k == 0 { out } else { root };
                let way = vec3(s * ang.cos(), 0.30 + 0.3 * k as f32, ang.sin()).normalize();
                let side = way.cross(Y).normalize_or(Z);
                let wide = if moth { 0.66 } else { 0.27 };
                b.sheet(bone, if moth { MAIN } else { PALE }, 8, 6, long * 0.003, &|i, j| at + way * long * l * i + side * (j - 0.5) * long * wide * ((i * 0.94 + 0.03) * PI).sin().max(0.0).sqrt());
                if moth {
                    // a moth's eye-spots, both sides
                    let c = at + way * long * l * 0.62;
                    b.egg(bone, ACCENT, c, vec3(0.10, 0.018, 0.10) * long, Quat::IDENTITY);
                    b.egg(bone, BLACK, c, vec3(0.052, 0.026, 0.052) * long, Quat::IDENTITY);
                } else {
                    b.horn(bone, DARK, at, at + way * long * l * 0.5 + side * long * 0.10, at + way * long * l * 0.96, long * 0.012);
                }
            }
        }
    }
}

/// Four-footed: wolves, foxes, hares, rats, boars; low and splayed: lizards, drakes; with wings and a long neck: dragons.
#[derive(Clone, Copy)]
pub(super) struct Four {
    pub long: f32,
    pub deep: f32,
    pub legs: f32,
    /// Feet out to the sides (0 under it, 1 a lizard's).
    pub splay: f32,
    pub neck: f32,
    pub head: f32,
    pub snout: f32,
    /// 0 pointed, 1 long, 2 round, 3 none.
    pub ears: u32,
    pub tails: u32,
    pub tail: f32,
    pub bushy: f32,
    /// 0 none, 1 one on the brow, 2 swept back, 3 antlers, 4 tusks.
    pub horns: u32,
    pub spines: bool,
    pub wings: Option<u32>,
    pub mane: f32,
    pub bony: bool,
    pub slit: bool,
    /// How long its horns and ears are, against the usual.
    pub horn: f32,
    pub ear: f32,
}

pub(super) const HOUND: Four = Four { long: 0.66, deep: 0.155, legs: 0.36, splay: 0.0, neck: 0.18, head: 0.17, snout: 0.62, ears: 0, tails: 1, tail: 0.38, bushy: 0.42, horns: 0, spines: false, wings: None, mane: 0.0, bony: false, slit: false, horn: 1.0, ear: 1.0 };

/// Each form its own animal: its proportions, and what the years have given it.
fn own(w: &mut Way, q: &Four) -> Four {
    let d = &mut w.d;
    let mut by = |v: f32, much: f32| v * d.from(1.0 - much, 1.0 + much);
    Four { long: by(q.long, 0.13), deep: by(q.deep, 0.14), legs: by(q.legs, 0.20), neck: by(q.neck, 0.22), head: by(q.head, 0.10), snout: by(q.snout, 0.22), tail: by(q.tail, 0.22), bushy: by(q.bushy, 0.22), mane: by(q.mane, 0.35), horn: by(q.horn * mix(0.70, 1.75, w.t), 0.25), ear: by(q.ear, 0.28), ..*q }
}

/// What a beast grows as it rises: a ruff, plates down its back, spikes at the shoulder, a second pair of horns, a gem.
fn risen(b: &mut Body, w: &mut Way, q: &Four, chest: usize, root: usize, head: usize, face: Vec3, hip_z: f32) {
    let (l, r, h, st) = (q.long, q.deep, q.head, w.f.stage);
    // (foxes and hares stay graceful)
    let fair = matches!(w.f.track.as_str(), "Tails" | "Moonhop" | "Shrine") || w.f.body == "spirit";
    let pick = w.d.unit();
    if st >= 4 && q.mane <= 0.05 && !q.bony && q.splay < 0.2 && (fair || pick < 0.6) {
        // a ruff of tufts at its breast
        for k in 0..7 {
            let a = (k as f32 / 6.0 - 0.5) * 2.6;
            let c = vec3(a.sin() * r * 0.62, -l * 0.30 - r * 0.62, hip_z + r * 0.15 - (1.0 - a.cos()) * r * 0.1);
            b.lump(chest, PALE, c, r * 0.30, c + vec3(a.sin() * r * 0.34, -r * 0.20, -r * mix(0.55, 0.95, w.t)), r * 0.05);
        }
    }
    if st >= 6 && !fair && !q.bony && w.d.unit() < 0.5 {
        // plates, overlapping, from the neck to the hips
        let n = 4 + (st / 5) as usize;
        for k in 0..n {
            let t = k as f32 / (n - 1) as f32;
            let c = vec3(0.0, mix(-l * 0.34, l * 0.40, t), hip_z + r * mix(0.55, 0.30, t));
            let turn = Quat::from_rotation_x(0.30);
            b.egg(if t < 0.5 { chest } else { root }, if pick < 0.5 { DARK } else { BONE }, c, vec3(r * 0.86, l * 0.55 / n as f32 * 1.35, r * 0.62), turn);
        }
    }
    if st >= 9 && !fair && w.d.unit() < 0.6 {
        let n = 1 + (st / 6) as usize;
        for s in [-1.0f32, 1.0] {
            for k in 0..n {
                let p = vec3(s * r * 0.72, -l * 0.30 + k as f32 * r * 0.42, hip_z + r * 0.42);
                let long = r * mix(0.7, 1.5, w.t) * (1.0 - 0.18 * k as f32);
                b.horn(chest, BONE, p, p + vec3(s * long * 0.6, 0.05 * long, long * 0.35), p + vec3(s * long * 0.8, long * 0.35, long), r * 0.17);
            }
        }
    }
    if st >= 8 && q.horns != 1 && !fair && w.d.unit() < 0.45 {
        for s in [-1.0f32, 1.0] {
            let p = face + vec3(s * h * 0.55, h * 0.12, h * 0.25);
            b.horn(head, BONE, p, p + vec3(s * 0.45, 0.25, -0.05) * h * q.horn, p + vec3(s * 0.55, -0.35, -0.10) * h * q.horn, h * 0.13);
        }
    }
    if fair && st >= 7 || st >= 13 {
        // a gem on its brow
        b.egg(head, GLOW, face + vec3(0.0, -h * 0.55, h * 0.52), vec3(0.085, 0.06, 0.13) * h, Quat::IDENTITY);
    }
    if fair && st >= 9 {
        // lights that keep it company
        for k in 0..(st / 3).min(6) {
            let a = k as f32 / (st / 3).min(6) as f32 * TAU;
            let c = vec3(a.cos() * l * 0.62, a.sin() * l * 0.66, hip_z + r * 1.5 + 0.05 * (k as f32 * 2.1).sin());
            let j = b.bone(Some(root), c);
            b.slide(j, Z, 0.03, 0.03, k as f32 * 0.17, 1.0);
            b.egg(j, GLOW, c, vec3(0.018, 0.018, 0.030), Quat::IDENTITY);
        }
    }
}

pub(super) fn four(b: &mut Body, w: &mut Way, q: &Four) {
    let q = &own(w, q);
    b.melt = if q.bony { 0.018 } else { 0.05 };
    let (l, r) = (q.long, q.deep);
    let hip_z = q.legs + r * 0.55;
    let root = b.bone(None, vec3(0.0, l * 0.40, hip_z));
    let chest = b.bone(Some(root), vec3(0.0, -l * 0.10, hip_z + r * 0.10));
    b.slide(root, Z, 0.006, 0.022, 0.0, 2.0);
    b.turn(chest, X, 0.02, 0.05, 0.25, 2.0);
    b.turn(chest, Z, 0.0, 0.05, 0.0, 1.0);
    let thin = if q.bony { 0.34 } else { 1.0 };
    let (hip, breast) = (vec3(0.0, l * 0.36, hip_z), vec3(0.0, -l * 0.30, hip_z + r * 0.12));
    if q.bony {
        // a spine and a cage of ribs
        b.lump(root, MAIN, hip, r * 0.30, breast, r * 0.26);
        for k in 0..6 {
            let u = k as f32 / 5.0;
            let y = mix(l * 0.18, -l * 0.34, u);
            let out = r * mix(0.62, 0.95, (u * PI).sin());
            let z = hip_z + r * 0.10;
            let bone = if k > 1 { chest } else { root };
            for s in [-1.0f32, 1.0] {
                b.lump(bone, MAIN, vec3(0.0, y, z + r * 0.1), r * 0.085, vec3(s * out, y - 0.02, z - r * 0.35), r * 0.075);
                b.lump(bone, MAIN, vec3(s * out, y - 0.02, z - r * 0.35), r * 0.075, vec3(s * out * 0.35, y - 0.05, z - r), r * 0.055);
            }
        }
        b.ball(root, MAIN, hip, r * 0.50);
    } else {
        b.lump(root, MAIN, hip, r * 0.86, vec3(0.0, 0.0, hip_z - r * 0.04), r * 0.88);
        b.lump(chest, MAIN, vec3(0.0, 0.0, hip_z), r * 0.88, breast, r * 1.04);
        b.lump(chest, PALE, vec3(0.0, -l * 0.34, hip_z - r * 0.28), r * 0.72, vec3(0.0, l * 0.1, hip_z - r * 0.34), r * 0.62);
    }
    if q.mane > 0.0 {
        for k in 0..9 {
            let a = (k as f32 / 8.0 - 0.5) * 4.4;
            let c = breast + vec3(a.sin() * r * 0.95, -r * 0.55, a.cos() * r * 0.95 + r * 0.25);
            b.lump(chest, DARK, c, r * 0.46 * q.mane, c + vec3(a.sin() * r * 0.35, r * 0.9, a.cos() * r * 0.35), r * 0.08);
        }
    }
    // the neck and head
    let base = breast + vec3(0.0, -r * 0.30, r * 0.35);
    let top = base + vec3(0.0, -q.neck * 0.55, q.neck * 0.85);
    let neck = b.bone(Some(chest), base);
    b.turn(neck, X, 0.04, 0.05, 0.1, 1.0);
    let m = base.lerp(top, 0.5) + vec3(0.0, 0.10 * q.neck, 0.0);
    let mid = b.bone(Some(neck), m);
    b.turn(mid, X, 0.05, 0.04, 0.3, 1.0);
    let head = b.bone(Some(mid), top);
    b.turn(head, X, 0.05, 0.05, 0.6, 1.0);
    b.turn(head, Z, 0.10, 0.02, 0.0, 1.0);
    let h = q.head;
    let half = (r + h) * 0.31 * thin;
    b.lump(neck, MAIN, base, r * 0.62 * thin, m, half);
    b.lump(mid, MAIN, m, half, top, h * 0.62 * thin);
    let face = top + vec3(0.0, -h * 0.25, h * 0.15);
    muzzle(b, w, q, head, face, h);
    risen(b, w, q, chest, root, head, face, hip_z);
    // the legs: a trot, corner to corner
    for (k, (s, front)) in [(-1.0f32, true), (1.0, false), (1.0, true), (-1.0, false)].into_iter().enumerate() {
        let out = r * mix(0.62, 0.85, q.splay);
        let a = vec3(s * out, if front { -l * 0.30 } else { l * 0.38 }, hip_z - r * 0.10);
        let foot = vec3(s * (out + q.splay * q.legs), a.y + if front { -0.02 } else { 0.03 }, 0.0);
        let knee = a.lerp(foot, 0.50) + vec3(s * q.splay * q.legs * 0.35, if front { 0.12 } else { -0.10 } * q.legs, q.splay * q.legs * 0.55);
        let hock = foot + vec3(0.0, if front { 0.02 } else { 0.10 } * q.legs, q.legs * 0.20);
        let g = (0.10 + 0.075 * r / q.legs.max(0.1)).min(0.24) * q.legs.max(r * 0.8) * if q.bony { 0.5 } else { 1.0 };
        let line = b.limb(if front { chest } else { root }, MAIN, &[(a, g * 2.1), (knee, g * 1.25), (hock, g * 0.80), (foot + vec3(0.0, -g * 0.6, g * 0.45), g * 0.85)]);
        b.lump(line[2], if q.bony { MAIN } else { DARK }, foot + vec3(0.0, 0.0, g * 0.55), g * 0.85, foot + vec3(0.0, -g * 1.6, g * 0.45), g * 0.72);
        let ph = if k < 2 { 0.0 } else { 0.5 };
        b.turn(line[0], X, 0.0, 0.42, ph, 1.0);
        b.fold(line[1], X, 0.70, ph + 0.75);
        b.fold(line[2], X, -0.35, ph + 0.75);
        for c in -1i32..=1 {
            let p = foot + vec3(c as f32 * g * 0.45, -g * 2.1, g * 0.35);
            b.horn(line[2], BONE, p, p + vec3(0.0, -g * 0.5, g * 0.1), p + vec3(0.0, -g * 0.9, -g * 0.25), g * 0.20);
        }
    }
    tails(b, q, root, hip_z, thin);
    if q.spines {
        for k in 0..8 {
            let t = k as f32 / 7.0;
            let p = vec3(0.0, mix(l * 0.38, -l * 0.34, t), hip_z + r * if q.bony { 0.25 } else { mix(0.72, 1.05, t) });
            b.horn(if t > 0.45 { chest } else { root }, ACCENT, p, p + vec3(0.0, r * 0.15, r * 0.35), p + vec3(0.0, r * 0.45, r * mix(0.45, 0.75, (t * PI).sin())), r * 0.15);
        }
    }
    if let Some(kind) = q.wings {
        for s in [-1.0f32, 1.0] {
            wing(b, chest, vec3(s * r * 0.55, -l * 0.18, hip_z + r * if q.bony { 0.3 } else { 0.85 }), s, l * mix(1.25, 2.1, w.t), kind, (0.10, 0.34));
        }
    }
    b.stride = (q.legs * 1.7).max(0.25);
    b.beat = (3.4, 0.62);
}

fn tails(b: &mut Body, q: &Four, root: usize, hip_z: f32, thin: f32) {
    let (l, r) = (q.long, q.deep);
    let bush = q.bushy > 0.0;
    for k in 0..q.tails {
        let spread = if q.tails > 1 { (k as f32 / (q.tails - 1) as f32 - 0.5) * 2.0 } else { 0.0 };
        let n = 6;
        let line: Vec<(Vec3, f32)> = (0..=n).map(|i| {
            let t = i as f32 / n as f32;
            let rise = if bush { 0.55 * t } else { -0.15 * t - 0.25 * t * (1.0 - t) };
            let p = vec3(spread * q.tail * 0.75 * t, l * 0.42 + r * 0.6 + q.tail * t * (0.85 - 0.25 * spread.abs()), (hip_z + r * 0.25 + q.tail * rise - spread.abs() * q.tail * 0.12 * t).max(0.03));
            let fat = if bush { r * q.bushy * (0.25 + 0.85 * (t * PI * 0.86).sin()) * if q.tails > 3 { 0.62 } else { 1.0 } } else { r * 0.62 * (1.0 - t).powf(0.8) * thin.max(0.5) + 0.013 };
            (p, fat)
        }).collect();
        let bones = b.limb(root, MAIN, &line);
        for (i, k2) in bones.iter().enumerate() {
            b.turn(*k2, Z, 0.10, 0.12, i as f32 * 0.09 + k as f32 * 0.13, 1.0);
            b.turn(*k2, X, 0.03, 0.03, i as f32 * 0.07 + k as f32 * 0.21, 1.0);
        }
        let (p, f) = line[n];
        if bush {
            b.ball(bones[n - 1], PALE, p, f * 1.15 + 0.01);
        } else if q.wings.is_some() || q.horns >= 2 {
            let way = (p - line[n - 1].0).normalize_or(Y);
            b.sheet(bones[n - 1], ACCENT, 4, 4, r * 0.03, &|i, j| p + way * q.tail * 0.20 * i + Z * (j - 0.5) * q.tail * 0.20 * (i * PI * 0.9 + 0.2).sin().max(0.0));
        }
        if q.spines && !bush {
            for i in 0..n {
                let (p, f) = line[i];
                b.horn(bones[i], ACCENT, p + Z * f * 0.8, p + vec3(0.0, f * 0.5, f * 1.4), p + vec3(0.0, f * 1.4, f * 1.9), f * 0.35);
            }
        }
    }
}

fn muzzle(b: &mut Body, w: &mut Way, q: &Four, head: usize, face: Vec3, h: f32) {
    b.ball(head, MAIN, face, h * 0.72);
    let nose = face + vec3(0.0, -h * (0.55 + q.snout), -h * 0.24);
    b.lump(head, if q.bony { MAIN } else { PALE }, face + vec3(0.0, -h * 0.35, -h * 0.18), h * 0.44, nose, h * 0.25);
    b.lump(head, MAIN, face + vec3(0.0, -h * 0.30, h * 0.02), h * 0.42, nose + Z * h * 0.10, h * 0.20);
    b.egg(head, BLACK, nose + vec3(0.0, -h * 0.21, h * 0.12), vec3(h * 0.12, h * 0.08, h * 0.08), Quat::IDENTITY);
    // the jaw, its teeth
    let jaw = b.bone(Some(head), face + vec3(0.0, -h * 0.1, -h * 0.30));
    b.hold(jaw, X, 0.05);
    b.turn(jaw, X, 0.05, 0.08, 0.2, 1.0);
    b.lump(jaw, PALE, face + vec3(0.0, -h * 0.15, -h * 0.42), h * 0.24, nose + vec3(0.0, h * 0.08, -h * 0.22), h * 0.13);
    b.gems(head, face + vec3(0.0, -h * 0.56, h * 0.24), h * 0.42, h * 0.21, q.slit);
    for s in [-1.0f32, 1.0] {
        if q.snout > 0.3 {
            for (k, y) in [(0, 0.10f32), (1, 0.32), (2, 0.50)] {
                let p = nose + vec3(s * h * mix(0.15, 0.24, y), h * y, -h * 0.08);
                b.horn(head, BONE, p, p - Z * h * 0.08, p - Z * h * if k == 0 { 0.26 } else { 0.15 } - Y * h * 0.02, h * 0.050);
            }
        }
        let e = face + vec3(s * h * 0.42, h * 0.10, h * 0.55);
        match q.ears {
            0 => {
                let up = e + vec3(s * h * 0.20, h * 0.06, h * 0.75 * q.ear);
                b.sheet(head, MAIN, 5, 5, h * 0.05, &|i, j| e.lerp(up, i) + X * (j - 0.5) * h * 0.55 * (1.0 - i) + Y * h * 0.10 * ((j - 0.5) * 2.0).powi(2));
                b.sheet(head, DARK, 4, 4, h * 0.02, &|i, j| (e - Y * h * 0.09).lerp(up - Y * h * 0.04, i * 0.8) + X * (j - 0.5) * h * 0.30 * (1.0 - i) + Y * h * 0.06 * ((j - 0.5) * 2.0).powi(2));
            }
            1 => {
                let k = b.bone(Some(head), e);
                b.turn(k, X, 0.10, 0.16, 0.4, 1.0);
                b.lump(k, MAIN, e, h * 0.17, e + vec3(s * h * 0.18, h * 0.35, h * 1.35 * q.ear), h * 0.13);
                b.lump(k, PALE, e + vec3(s * h * 0.02, -h * 0.10, h * 0.2), h * 0.09, e + vec3(s * h * 0.17, h * 0.22, h * 1.2 * q.ear), h * 0.07);
            }
            2 => {
                let lay = Quat::from_rotation_z(-s * 0.4);
                b.egg(head, MAIN, e + vec3(s * h * 0.18, 0.0, h * 0.05), vec3(h * 0.30, h * 0.07, h * 0.30), lay);
                b.egg(head, PALE, e + vec3(s * h * 0.18, -h * 0.05, h * 0.05), vec3(h * 0.21, h * 0.05, h * 0.21), lay);
            }
            _ => {}
        }
        match q.horns {
            1 if s > 0.0 => b.horn(head, ACCENT, face + vec3(0.0, -h * 0.35, h * 0.55), face + vec3(0.0, -h * 0.55, h * (0.55 + 0.55 * q.horn)), face + vec3(0.0, -h * 0.60, h * (0.55 + 1.35 * q.horn)), h * 0.13 * q.horn.sqrt()),
            2 => b.horn(head, BONE, face + vec3(s * h * 0.32, h * 0.05, h * 0.52), face + vec3(s * h * 0.32, h * 0.05, h * 0.52) + vec3(s * 0.33, 0.70, 0.43) * h * q.horn, face + vec3(s * h * 0.32, h * 0.05, h * 0.52) + vec3(s * 0.43, 1.35, 0.43) * h * q.horn, h * 0.16 * q.horn.sqrt()),
            3 => {
                let p = face + vec3(s * h * 0.35, h * 0.10, h * 0.55);
                b.horn(head, BONE, p, p + vec3(s * 0.7, 0.2, 0.6) * h, p + vec3(s * 0.6, 0.3, 1.7) * h, h * 0.13);
                for (t, l) in [(0.4f32, 0.6f32), (0.7, 0.5)] {
                    let q = p + vec3(s * (1.4 * t * (1.0 - t) + 0.6 * t * t), 0.4 * t * (1.0 - t) + 0.3 * t * t, 1.2 * t * (1.0 - t) + 1.7 * t * t) * h;
                    b.horn(head, BONE, q, q + vec3(s * 0.3, -0.2, 0.2) * h * l, q + vec3(s * 0.5, -0.3, 0.7) * h * l, h * 0.07);
                }
            }
            4 => {
                let p = nose + vec3(s * h * 0.22, h * 0.20, 0.0);
                b.horn(jaw, BONE, p, p + vec3(s * 0.35, -0.2, 0.1) * h * q.horn, p + vec3(s * 0.25, -0.35, 0.65) * h * q.horn, h * 0.09);
            }
            _ => {}
        }
    }
    if w.royal() {
        crown(b, head, face + Z * h * 0.80, h * 0.40);
    }
}

/// A long body of rings: snakes, eels, centipedes, hydras.
fn serpent(b: &mut Body, w: &mut Way, legs: bool, heads: u32, fins: bool, hood: bool) {
    b.melt = if legs { 0.014 } else { 0.03 };
    let n = 18usize;
    let r0 = 0.052;
    let at = |t: f32| vec3((t * 7.5).sin() * 0.095 * smooth(0.0, 0.2, t), t - 0.45, r0 * 0.95);
    let along = |k: usize| 0.18 + 0.82 * k as f32 / n as f32;
    let fat = |t: f32| r0 * (1.0 - 0.92 * smooth(0.55, 1.0, t)) * (0.85 + 0.15 * smooth(0.0, 0.3, t)) + 0.003;
    let root = b.bone(None, at(0.18));
    let mut up = root;
    for k in 0..n {
        let j = b.bone(Some(up), at(along(k)));
        b.slide(j, X, 0.0, 0.010, -(k as f32) * 0.10, 1.0);
        b.turn(j, Z, 0.012, 0.13, -(k as f32) * 0.10, 1.0);
        up = j;
        let (t0, t1) = (along(k), along(k + 1));
        let (p, q) = (at(t0), at(t1));
        if legs {
            b.lump(j, if k % 2 == 0 { MAIN } else { DARK }, p.lerp(q, 0.25), fat(t0) * 1.05, p.lerp(q, 0.75), fat(t0) * 1.05);
            for s in [-1.0f32, 1.0] {
                let a = p + vec3(s * fat(t0) * 0.7, 0.0, 0.0);
                let l = b.bone(Some(j), a);
                let r = fat(t0) + 0.022;
                let ph = k as f32 * 0.17 + if s > 0.0 { 0.5 } else { 0.0 };
                b.turn(l, Y, 0.05 * s, 0.30 * s, ph, 2.0);
                b.turn(l, Z, 0.0, 0.35, ph + 0.25, 2.0);
                b.horn(l, ACCENT, a, a + vec3(s * r * 1.1, 0.01, r * 0.9), vec3(a.x + s * r * 1.9, a.y + 0.02, 0.002), r * 0.16);
            }
        } else {
            b.lump(j, MAIN, p, fat(t0), q, fat(t1));
            b.lump(j, PALE, p - Z * fat(t0) * 0.35, fat(t0) * 0.80, q - Z * fat(t1) * 0.35, fat(t1) * 0.80);
        }
        if fins && k % 2 == 0 && k < n - 2 {
            let tall = fat(t0) * 1.5;
            b.sheet(j, ACCENT, 4, 6, 0.0015, &|i, u| p.lerp(q, u * 2.2) + Z * (fat(t0) * 0.8 + tall * i * (0.6 + 0.4 * (u * PI).sin())) + Y * i * 0.02);
        }
    }
    let heads = heads.max(1);
    for k in 0..heads {
        let a = if heads == 1 { 0.0 } else { (k as f32 / (heads - 1) as f32 - 0.5) * 2.0 };
        let tall = if legs { 0.02 } else { mix(0.24, 0.36, w.t) * (1.0 - 0.25 * a.abs()) + if heads > 1 { 0.10 } else { 0.0 } };
        let p0 = at(0.18);
        let m = 5;
        let slim = if heads > 1 { 0.62 } else { 0.80 };
        let line: Vec<(Vec3, f32)> = (0..=m).map(|i| {
            let t = i as f32 / m as f32;
            (p0 + vec3(a * 0.26 * t, -0.16 * t - 0.05 * (t * PI).sin(), tall * (t * FRAC_PI_2).sin()), r0 * mix(1.0, slim, t))
        }).collect();
        let l = b.limb(root, MAIN, &line);
        for (i, j) in l.iter().enumerate() {
            b.turn(*j, Z, 0.05, 0.05, i as f32 * 0.12 + k as f32 * 0.21, 1.0);
            b.turn(*j, X, 0.035, 0.03, i as f32 * 0.10 + k as f32 * 0.31, 1.0);
        }
        let (hb, c) = (l[m], line[m].0);
        let h = r0 * if heads > 1 { 1.15 } else { 1.45 };
        let g = |x: f32, y: f32, z: f32| c + vec3(x, -y, z) * h;
        b.ball(hb, MAIN, g(0.0, 0.1, 0.1), h * 0.88);
        b.lump(hb, MAIN, g(0.0, 0.5, 0.08), h * 0.66, g(0.0, 1.35, -0.05), h * 0.36);
        let jaw = b.bone(Some(hb), g(0.0, 0.1, -0.2));
        b.hold(jaw, X, 0.14);
        b.turn(jaw, X, 0.08, 0.12, k as f32 * 0.3, 1.0);
        b.lump(jaw, PALE, g(0.0, 0.3, -0.38), h * 0.48, g(0.0, 1.15, -0.45), h * 0.26);
        for s in [-1.0f32, 1.0] {
            let p = g(s * 0.24, 1.35, -0.20);
            b.horn(hb, BONE, p, p + vec3(0.0, 0.05, -0.2) * h, p + vec3(0.0, 0.18, -0.55) * h, h * 0.085);
            if legs {
                let p = g(s * 0.45, 0.85, -0.1);
                b.horn(jaw, ACCENT, p, p + vec3(s * 0.7, -0.5, 0.0) * h, p + vec3(-s * 0.1, -1.1, 0.0) * h, h * 0.16);
                let e = g(s * 0.3, 0.7, 0.6);
                b.horn(hb, ACCENT, e, e + vec3(s * 0.8, -0.8, 1.0) * h, e + vec3(s * 2.0, -1.6, 0.8) * h, h * 0.07);
            } else if w.t > 0.4 {
                let p = g(s * 0.45, -0.2, 0.65);
                b.horn(hb, ACCENT, p, p + vec3(s * 0.2, 0.7, 0.4) * h, p + vec3(s * 0.15, 1.5, 0.5) * h, h * 0.14);
            }
            if hood {
                b.sheet(l[m - 1], MAIN, 6, 5, h * 0.05, &|i, j| g(s * j * 1.5 * (i * PI).sin().max(0.0).sqrt(), -0.1 - 0.2 * j, mix(0.3, -2.6, i)));
                b.egg(l[m - 1], ACCENT, g(s * 0.75, 0.10, -1.0), vec3(0.28, 0.07, 0.38) * h, Quat::IDENTITY);
            }
        }
        b.gems(hb, g(0.0, 0.72, 0.42), h * 0.54, h * 0.24, true);
        if !legs {
            b.lump(jaw, ACCENT, g(0.0, 0.8, -0.30), h * 0.07, g(0.0, 1.9, -0.36), h * 0.04);
        }
        if w.royal() && k == heads / 2 {
            crown(b, hb, g(0.0, 0.0, 1.0), h * 0.55);
        }
    }
    b.stride = 0.55;
    b.beat = (4.0, 1.1);
}

/// Many-legged: spiders, scorpions, ants, crabs, mantises. Gives back its middle's bone.
pub(super) fn crawler(b: &mut Body, w: &mut Way, kind: &str) -> usize {
    b.melt = 0.022;
    let z = 0.24;
    let root = b.bone(None, vec3(0.0, 0.0, z));
    b.slide(root, Z, 0.012, 0.014, 0.0, 2.0);
    b.turn(root, X, 0.02, 0.03, 0.1, 2.0);
    let (legs, long) = match kind {
        "ant" | "mantis" => (3usize, 0.42f32),
        _ => (4, 0.52),
    };
    let back = b.bone(Some(root), vec3(0.0, 0.10, z));
    b.turn(back, X, 0.04, 0.04, 0.3, 1.0);
    match kind {
        "scorpion" => {
            for k in 0..5 {
                let y = -0.14 + k as f32 * 0.075;
                let r = 0.078 - (k as f32 - 1.5).abs() * 0.007;
                b.lump(root, if k % 2 == 0 { MAIN } else { DARK }, vec3(-0.06, y, z), r, vec3(0.06, y, z), r);
            }
            // the tail over its back, the sting
            let line: Vec<(Vec3, f32)> = (0..=6).map(|k| {
                let t = k as f32 / 6.0;
                let a = t * 3.5;
                (vec3(0.0, 0.22 + 0.24 * a.sin() * (1.0 - 0.2 * t), z + 0.285 * (1.0 - a.cos())), mix(0.055, 0.034, t))
            }).collect();
            let l = b.limb(back, MAIN, &line);
            for (i, k) in l.iter().enumerate() {
                b.turn(*k, X, 0.035, 0.04, i as f32 * 0.08, 1.0);
                b.ball(*k, if i % 2 == 0 { MAIN } else { DARK }, line[i].0, line[i].1 * 1.18);
            }
            let p = line[6].0;
            b.ball(l[6], ACCENT, p + vec3(0.0, -0.03, 0.0), 0.052);
            b.horn(l[6], BONE, p + vec3(0.0, -0.06, 0.0), p + vec3(0.0, -0.13, 0.0), p + vec3(0.0, -0.15, -0.10), 0.024);
        }
        "crab" => {
            b.lump(root, MAIN, vec3(-0.13, 0.0, z), 0.15, vec3(0.13, 0.0, z), 0.15);
            b.lump(root, PALE, vec3(-0.12, -0.03, z - 0.05), 0.12, vec3(0.12, -0.03, z - 0.05), 0.12);
            for k in 0..7 {
                let a = (k as f32 / 6.0 - 0.5) * 2.6;
                let p = vec3(a.sin() * 0.27, a.cos() * 0.10, z + 0.06);
                b.horn(root, ACCENT, p, p + vec3(a.sin() * 0.03, a.cos() * 0.03, 0.03), p + vec3(a.sin() * 0.07, a.cos() * 0.06, 0.05), 0.022);
            }
            if w.has(&["isle", "island", "fortress", "boulder", "coral"]) {
                // a hill grows on its back
                for k in 0..7 {
                    let a = k as f32 * 2.4;
                    let q = 0.13 * (k as f32 / 7.0).sqrt();
                    let p = vec3(a.cos() * q * 1.4, a.sin() * q, z);
                    b.ball(root, DARK, p + Z * 0.13, 0.07);
                    b.ball(root, LEAF, p + Z * (0.21 + 0.02 * (k % 3) as f32), 0.052);
                }
            }
        }
        "mantis" => {
            b.limb(root, MAIN, &[(vec3(0.0, 0.02, z), 0.055), (vec3(0.0, -0.10, z + 0.16), 0.045), (vec3(0.0, -0.15, z + 0.30), 0.036)]);
            b.lump(back, MAIN, vec3(0.0, 0.05, z), 0.070, vec3(0.0, 0.42, z + 0.02), 0.030);
        }
        _ => {
            // a round belly, a slim waist
            let big = if kind == "ant" { 0.115 } else { 0.165 };
            b.lump(root, MAIN, vec3(0.0, -0.04, z), 0.088, vec3(0.0, 0.03, z), 0.070);
            b.lump(back, MAIN, vec3(0.0, 0.16, z + 0.02), big * 0.86, vec3(0.0, 0.24, z + 0.05), big);
            if kind == "spider" {
                // a sign on its back
                for (y, x) in [(0.16f32, 0.034f32), (0.24, 0.050), (0.31, 0.030)] {
                    b.egg(back, ACCENT, vec3(0.0, y, z + 0.05 + (big * big - (y - 0.24).powi(2)).max(0.0).sqrt() * 0.98), vec3(x, 0.018, 0.012), Quat::IDENTITY);
                }
                b.horn(back, DARK, vec3(0.0, 0.38, z + 0.02), vec3(0.0, 0.42, z), vec3(0.0, 0.45, z - 0.03), 0.026);
            }
        }
    }
    let (hc, h) = match kind {
        "mantis" => (vec3(0.0, -0.18, z + 0.33), 0.060),
        "crab" => (vec3(0.0, -0.13, z + 0.02), 0.05),
        _ => (vec3(0.0, -0.20, z + 0.02), 0.085),
    };
    let head = b.bone(Some(root), hc);
    b.turn(head, Z, 0.10, 0.04, 0.2, 1.0);
    if kind != "crab" {
        b.ball(head, MAIN, hc, h);
    }
    if kind == "spider" {
        for (x, up, r) in [(0.030f32, 0.025f32, 0.028f32), (0.066, 0.030, 0.018), (0.018, 0.064, 0.013), (0.050, 0.062, 0.012)] {
            for s in [-1.0f32, 1.0] {
                let c = hc + vec3(s * x, -(h * h - x * x - up * up).max(0.0).sqrt() * 0.96, up);
                b.egg(head, IRIS, c, Vec3::splat(r), Quat::IDENTITY);
                b.egg(head, BLACK, c - Y * r * 0.45, Vec3::splat(r * 0.72), Quat::IDENTITY);
                b.egg(head, WHITE, c + vec3(-s * r * 0.2, -r * 1.05, r * 0.3), Vec3::splat(r * 0.20), Quat::IDENTITY);
            }
        }
    }
    for s in [-1.0f32, 1.0] {
        if kind == "crab" {
            let p = vec3(s * 0.06, -0.12, z + 0.10);
            b.horn(head, MAIN, p, p + vec3(0.0, -0.02, 0.05), p + vec3(0.0, -0.03, 0.10), 0.020);
            b.eye(head, p + vec3(0.0, -0.03, 0.11), 0.034, vec3(s * 0.3, -1.0, 0.1), false);
        } else {
            if kind != "spider" {
                b.egg(head, IRIS, hc + vec3(s * h * 0.62, -h * 0.55, h * 0.35), vec3(0.42, 0.45, 0.52) * h, Quat::IDENTITY);
                b.egg(head, WHITE, hc + vec3(s * h * 0.70, -h * 0.98, h * 0.60), Vec3::splat(h * 0.10), Quat::IDENTITY);
                let p = hc + vec3(s * h * 0.3, -h * 0.4, h * 0.8);
                b.horn(head, DARK, p, p + vec3(s * 0.05, -0.06, 0.12), p + vec3(s * 0.12, -0.18, 0.12), 0.010);
            }
            let p = hc + vec3(s * h * 0.40, -h * 0.80, -h * 0.35);
            b.horn(head, DARK, p, p + vec3(s * 0.02, -0.03, -0.01), p + vec3(-s * 0.005, -0.045, -0.055), 0.018);
        }
        // claws, or a mantis's scythes
        if matches!(kind, "scorpion" | "crab") {
            let size = if kind == "crab" { 1.25 } else { 1.0 };
            let a = vec3(s * 0.12, -0.13, z);
            let l = b.limb(root, MAIN, &[(a, 0.030), (a + vec3(s * 0.14, -0.05, 0.05), 0.028), (a + vec3(s * 0.12, -0.20, 0.04) * size, 0.030)]);
            b.turn(l[0], Z, 0.10 * s, 0.10 * s, 0.0, 1.0);
            b.turn(l[1], Z, 0.14 * s, 0.10 * s, 0.3, 1.0);
            let c = b.bones[l[2]].at;
            b.lump(l[2], MAIN, c, 0.052 * size, c + vec3(0.0, -0.06, 0.0) * size, 0.060 * size);
            let nip = b.bone(Some(l[2]), c + vec3(-s * 0.02, -0.07, 0.0) * size);
            b.turn(nip, Z, 0.18 * s, 0.10 * s, 0.1, 2.0);
            let p = c + vec3(s * 0.03, -0.09, 0.0) * size;
            b.horn(l[2], ACCENT, p, p + vec3(s * 0.05, -0.08, 0.0) * size, p + vec3(-s * 0.025, -0.17, 0.0) * size, 0.034 * size);
            let p = c + vec3(-s * 0.03, -0.09, 0.0) * size;
            b.horn(nip, ACCENT, p, p + vec3(-s * 0.03, -0.07, 0.0) * size, p + vec3(s * 0.02, -0.14, 0.0) * size, 0.026 * size);
        } else if kind == "mantis" {
            let a = vec3(s * 0.04, -0.14, z + 0.24);
            let l = b.limb(root, MAIN, &[(a, 0.024), (a + vec3(s * 0.09, -0.08, 0.06), 0.026), (a + vec3(s * 0.07, -0.20, -0.08), 0.014)]);
            b.turn(l[0], X, 0.10, 0.08, 0.0, 1.0);
            b.turn(l[1], X, 0.14, 0.08, 0.2, 1.0);
            let c = b.bones[l[2]].at;
            b.horn(l[2], METAL, c, c + vec3(0.0, -0.10, 0.10), c + vec3(0.0, 0.01, 0.24), 0.026);
        }
        for k in 0..legs {
            let f = k as f32 / (legs - 1) as f32;
            let ang = mix(-0.95, 0.95, f);
            let d = vec3(s * ang.cos(), ang.sin(), 0.0);
            let a = vec3(s * 0.05, mix(-0.09, 0.06, f), z) + d * if kind == "crab" { 0.13 } else { 0.03 };
            let far = long * w.d.from(0.96, 1.04);
            let knee = a + d * far * 0.42 + Z * if kind == "crab" { 0.07 } else { 0.19 };
            let shin = a + d * far * 0.78 - Z * 0.02;
            let l = b.limb(root, MAIN, &[(a, 0.026), (knee, 0.021), (shin, 0.013), ((a + d * far).with_z(0.004), 0.005)]);
            b.ball(l[1], DARK, knee, 0.026);
            let ph = ((k % 2) as f32 + if s > 0.0 { 1.0 } else { 0.0 }) * 0.5;
            b.turn(l[0], Z, 0.0, 0.26, ph, 1.0);
            b.turn(l[0], Y, 0.0, 0.12 * s, ph + 0.25, 1.0);
            b.turn(l[1], Y, 0.01 * s, 0.06 * s, ph + 0.35, 1.0);
        }
    }
    if w.royal() {
        crown(b, head, hc + Z * h * 1.15, h * 0.62);
    }
    b.stride = long * 0.9;
    b.beat = (3.0, 0.6);
    root
}

/// Bats (0), hornets and dragonflies (2), moths (3): in the air, beating.
pub(super) fn flyer(b: &mut Body, w: &mut Way, kind: u32) {
    b.melt = 0.03;
    let z = 0.62;
    let root = b.bone(None, vec3(0.0, 0.0, z));
    b.slide(root, Z, 0.035, 0.035, 0.25, 2.0);
    b.turn(root, X, 0.05, 0.12, 0.0, 1.0);
    b.lump(root, MAIN, vec3(0.0, -0.05, z), 0.095, vec3(0.0, 0.08, z - 0.03), 0.080);
    b.lump(root, PALE, vec3(0.0, -0.08, z - 0.03), 0.075, vec3(0.0, 0.05, z - 0.06), 0.060);
    let head = b.bone(Some(root), vec3(0.0, -0.14, z + 0.03));
    b.turn(head, Z, 0.10, 0.05, 0.1, 1.0);
    let c = vec3(0.0, -0.18, z + 0.05);
    b.ball(head, MAIN, c, 0.078);
    for s in [-1.0f32, 1.0] {
        if kind == 0 {
            b.sheet(head, MAIN, 5, 5, 0.006, &|i, j| c + vec3(s * (0.045 + 0.05 * i), 0.01, 0.05 + 0.15 * i) + X * (j - 0.5) * 0.085 * (1.0 - i * i));
            b.sheet(head, ACCENT, 4, 4, 0.003, &|i, j| c + vec3(s * (0.045 + 0.04 * i), -0.004, 0.055 + 0.12 * i) + X * (j - 0.5) * 0.050 * (1.0 - i * i));
            let p = c + vec3(s * 0.020, -0.072, -0.028);
            b.horn(head, BONE, p, p - Z * 0.015, p - Z * 0.040, 0.008);
            b.eye(head, c + vec3(s * 0.034, -0.060, 0.018), 0.025, vec3(s * 0.3, -1.0, 0.1), false);
        } else {
            b.egg(head, IRIS, c + vec3(s * 0.046, -0.038, 0.016), vec3(0.036, 0.040, 0.046), Quat::IDENTITY);
            b.egg(head, WHITE, c + vec3(s * 0.052, -0.076, 0.036), Vec3::splat(0.008), Quat::IDENTITY);
            let p = c + vec3(s * 0.02, -0.03, 0.06);
            if kind == 3 {
                // feathery feelers
                b.sheet(head, ACCENT, 7, 4, 0.002, &|i, j| p + vec3(s * 0.12 * i, -0.10 * i, 0.13 * i) + vec3(-s * 0.5, 0.0, 0.5) * (j - 0.5) * 0.07 * (i * PI).sin());
            } else {
                b.horn(head, DARK, p, p + vec3(s * 0.04, -0.05, 0.07), p + vec3(s * 0.06, -0.13, 0.08), 0.007);
            }
            for k in 0..3 {
                let a = vec3(s * 0.05, -0.04 + 0.05 * k as f32, z - 0.08);
                b.horn(root, DARK, a, a + vec3(s * 0.07, 0.0, -0.05), a + vec3(s * 0.05, 0.03, -0.16), 0.011);
            }
        }
        wing(b, root, vec3(s * 0.05, -0.01, z + 0.04), s, if kind == 0 { 0.62 } else { 0.50 }, kind, (0.55, 0.60));
    }
    if kind != 0 {
        let slim = w.has(&["dragonfly", "darter", "needle", "blade"]);
        let long = if slim { 0.46 } else { 0.24 };
        let line: Vec<(Vec3, f32)> = (0..=5).map(|k| {
            let t = k as f32 / 5.0;
            (vec3(0.0, 0.08 + long * t, z - 0.03 - 0.10 * t), if slim { mix(0.040, 0.020, t) } else { 0.085 * (1.0 - t * t * 0.85) })
        }).collect();
        let l = b.limb(root, MAIN, &line);
        for (i, j) in l.iter().enumerate() {
            b.turn(*j, X, 0.05, 0.05, i as f32 * 0.08, 1.0);
            b.ball(*j, if i % 2 == 0 { DARK } else { MAIN }, line[i].0, line[i].1 * 1.06);
        }
        if kind == 2 && !slim {
            let p = line[5].0;
            b.horn(l[5], BONE, p, p + vec3(0.0, 0.05, -0.03), p + vec3(0.0, 0.10, -0.08), 0.016);
        }
    }
    b.stride = 1.4;
    b.beat = (0.50, 0.42);
}

/// The sculptor: which kind of body, how it's grown.
pub(super) fn sculpt(b: &mut Body, w: &mut Way) {
    shape(b, w);
    let (st, folk) = (w.f.stage, w.f.body.contains("humanoid") || matches!(w.f.body.as_str(), "beast" | "small-beast" | "reptile" | "dragon" | "giant"));
    if folk || st < 6 || b.bones.is_empty() || b.lumps.is_empty() {
        return;
    }
    // the signs of a high form on those with no horns or plates to grow: shards that circle it, a halo, spines
    let (lo, hi) = reach(&b.lumps);
    let (c, half) = ((lo + hi) / 2.0, (hi - lo) / 2.0);
    let r = half.x.max(half.y).clamp(0.12, 0.62);
    let pick = (w.d.unit() * 2.99) as u32;
    let n = 2 + (st / 4) as usize;
    if pick != 1 {
        for k in 0..n {
            let a = k as f32 / n as f32 * TAU + 0.4;
            let p = vec3(c.x + a.cos() * r * 1.22, c.y + a.sin() * r * 1.22, mix(lo.z.max(0.0), hi.z, 0.62) + 0.06 * (k as f32 * 2.3).sin());
            let j = b.bone(Some(0), p);
            b.slide(j, Z, 0.03, 0.03, k as f32 * 0.19, 1.0);
            let long = mix(0.05, 0.11, w.t);
            b.egg(j, if pick == 0 { GLOW } else { ACCENT }, p, vec3(long * 0.30, long * 0.30, long), Quat::from_rotation_z(a) * Quat::from_rotation_y(0.35));
        }
    }
    if pick != 0 && st >= 9 {
        // a halo over it, flames of light on its rim
        let (z, q) = (hi.z + 0.06, (r * 0.55).clamp(0.08, 0.26));
        let j = b.bone(Some(0), vec3(c.x, c.y, z));
        b.slide(j, Z, 0.012, 0.012, 0.3, 1.0);
        for k in 0..16 {
            let at = |k: usize| { let a = k as f32 / 16.0 * TAU; vec3(c.x + a.cos() * q, c.y + a.sin() * q, z) };
            b.bar(j, GLOW, at(k), at(k + 1), 0.008);
            if st >= 13 && k % 2 == 0 {
                let p = at(k);
                b.horn(j, GLOW, p, p + Z * 0.03, p + Z * mix(0.05, 0.12, w.t), 0.012);
            }
        }
    }
}

fn shape(b: &mut Body, w: &mut Way) {
    let (f, t) = (w.f, w.t);
    let st = f.stage;
    match f.body.as_str() {
        "blob" => small::blob(b, w),
        "crawler" => {
            let kind = match f.track.as_str() {
                "Stinger" => "scorpion",
                "Colony" => "ant",
                "Shell" => "crab",
                _ if w.has(&["mantis"]) => "mantis",
                _ => "spider",
            };
            crawler(b, w, kind);
        }
        "serpent" => {
            let heads = if w.has(&["twin"]) { 2 } else if w.has(&["three"]) { 3 } else if w.has(&["hydra"]) { 5 + st / 8 } else { 1 };
            let hood = w.has(&["cobra", "hood"]);
            serpent(b, w, f.family == "crawlers", heads, f.family == "sea", hood);
        }
        // (bats begin among the small beasts)
        "small-beast" | "beast" if f.track == "Wing" || w.has(&[" bat", "bat "]) || w.name == "bat" => flyer(b, w, 0),
        "beast" if f.track == "Swamp" => {
            small::frog(b);
            b.slide(0, Z, 0.0, 0.10, 0.0, 1.0);
            b.stride = 0.9;
        }
        "small-beast" | "beast" => {
            let q = match f.track.as_str() {
                "Tails" => {
                    let said = [("two", 2), ("three", 3), ("five", 5), ("seven", 7), ("nine", 9), ("celestial", 9)].iter().find(|(s, _)| w.name.contains(s)).map(|s| s.1);
                    Four { long: 0.52, deep: 0.13, legs: 0.24, head: 0.16, snout: 0.75, tails: said.unwrap_or(if st > 4 { (st / 2).min(9) } else { 1 }), tail: 0.45, bushy: 0.85, ..HOUND }
                }
                "Horn" | "Moonhop" if st < 8 => Four { long: 0.40, deep: 0.17, legs: 0.16, neck: 0.10, snout: 0.15, ears: 1, tail: 0.06, bushy: 0.42, horns: if f.track != "Horn" { 0 } else if w.has(&["jackalope"]) { 3 } else { 1 }, ..HOUND },
                "Horn" => Four { long: 0.66, deep: 0.27, legs: 0.24, neck: 0.08, head: 0.22, snout: 0.45, ears: 2, tail: 0.25, bushy: 0.0, horns: [2, 4, 1, 2, 3][st as usize % 5], spines: st % 3 != 1, mane: if st % 3 == 0 { 0.9 } else { 0.35 }, ..HOUND },
                "Moonhop" => Four { long: 0.46, legs: 0.24, neck: 0.14, snout: 0.2, ears: 1, tail: 0.08, bushy: 0.50, horns: 3, ..HOUND },
                "Plague" => Four { long: 0.56, deep: 0.18, legs: 0.13, neck: 0.06, snout: 0.85, ears: 2, tail: 0.55, bushy: 0.0, spines: t > 0.3, ..HOUND },
                "Vermin" => Four { tail: 0.45, bushy: 0.0, spines: t > 0.3, horns: if t > 0.35 { 2 } else { 0 }, bony: true, ..HOUND },
                _ => Four { mane: smooth(0.15, 0.5, t), deep: 0.155 + 0.03 * t, spines: w.has(&["fang", "fenrir", "king"]), ..HOUND },
            };
            four(b, w, &q);
        }
        "reptile" | "dragon" => {
            let wyrm = f.body == "dragon" || f.track == "Wyrm" || w.has(&["wyvern", "drake", "wyrm", "dragon", "cockatrice"]);
            let q = if wyrm {
                Four { long: 0.62, deep: 0.15 + 0.03 * t, legs: 0.27, splay: 0.30, neck: mix(0.26, 0.50, t), head: mix(0.17, 0.155, t), snout: 0.95, ears: 3, tail: mix(0.70, 1.0, t), bushy: 0.0, horns: 2, spines: true, wings: (st > 2 || f.body == "dragon").then_some(0), bony: f.family == "undead", slit: true, ..HOUND }
            } else {
                Four { long: 0.56, deep: 0.13 + 0.05 * t, legs: 0.11, splay: 1.0, neck: 0.10, head: 0.14, snout: 0.75, ears: 3, tail: 0.62, bushy: 0.0, horns: if t > 0.3 { 2 } else { 0 }, spines: st > 2, slit: true, ..HOUND }
            };
            four(b, w, &q);
        }
        "spirit" if f.family == "beasts" => {
            let q = Four { long: 0.52, deep: 0.13, legs: 0.26, head: 0.16, snout: 0.75, tails: (1 + st / 2).min(9), tail: 0.52, bushy: 0.85, ..HOUND };
            four(b, w, &q);
        }
        "spirit" => small::ghost(b, w, matches!(f.track.as_str(), "Fallen" | "Pact")),
        "flyer" => flyer(b, w, if f.family == "beasts" { 0 } else if f.track == "Dust" || f.track == "Silk" { 3 } else { 2 }),
        "plant" | "flower-humanoid" => small::plant(b, w),
        "construct" => small::construct(b, w),
        "elemental" => small::elemental(b, w),
        "aquatic" => small::aquatic(b, w),
        "insect" => small::insect(b, w),
        "oddity" => small::oddity(b, w),
        "skeleton" => {
            let mage = f.track == "Gravemage";
            let q = Two { broad: 0.125, belly: 0.08, legs: 0.48, arms: 0.45, hunch: 0.15, limb: 0.046, wears: if mage { 4 } else if t > 0.2 { 3 } else { 1 }, holds: if mage { 5 } else { [2, 3, 2, 4, 7][st as usize % 5] }, bony: true, face: Face::Skull, ..PERSON };
            two(b, w, &q, None);
        }
        "half-spider" | "half-scorpion" => {
            let spider = f.body == "half-spider";
            let root = crawler(b, w, if spider { "spider" } else { "scorpion" });
            two(b, w, &Two { waist_up: Some(0.34), head: 0.13, broad: 0.085, belly: 0.065, arms: 0.30, limb: 0.030, skin: PALE, holds: if spider { 5 } else { 3 }, ..PERSON }, Some(root));
            b.stride = 0.47;
            b.beat = (3.0, 0.6);
        }
        "half-serpent" | "half-fish" => half(b, w, f.body == "half-fish"),
        "giant" => {
            let q = if f.family == "elementals" { Two { head: 0.11, broad: 0.21, belly: 0.15, legs: 0.36, arms: 0.52, hunch: 0.3, limb: 0.066, wears: 0, rocky: true, face: Face::Hollow, ..PERSON } } else { Two { head: 0.12, broad: 0.17, belly: 0.13, legs: 0.42, arms: 0.47, hunch: 0.2, limb: 0.055, wears: 3, holds: 4, ..PERSON } };
            two(b, w, &q, None);
        }
        _ => {
            let q = folk(w);
            let [_, chest, _] = two(b, w, &q, None);
            if f.body == "winged-humanoid" || w.has(&["imp", "harpy"]) {
                let kind = match f.family.as_str() {
                    "spirits" if f.track != "Pact" => 1,
                    "monster-folk" => 1,
                    "insects" if f.track == "Hive" => 2,
                    "insects" => 3,
                    _ => 0,
                };
                for s in [-1.0f32, 1.0] {
                    wing(b, chest, vec3(s * 0.05, 0.10, 0.72), s, 0.62, kind, (0.10, 0.30));
                }
            }
            if matches!(q.face, Face::Rat | Face::Lizard | Face::Kobold | Face::Fox) || w.has(&["imp", "demon", "fiend"]) {
                let (bushy, rat) = (q.face == Face::Fox, q.face == Face::Rat);
                let line: Vec<(Vec3, f32)> = (0..=5).map(|k| {
                    let t = k as f32 / 5.0;
                    (vec3(0.0, 0.07 + 0.36 * t, q.legs * 0.95 - 0.30 * t + if bushy { 0.42 } else { 0.12 } * t * t), if bushy { 0.03 + 0.06 * (t * PI).sin() } else { mix(0.045, 0.007, t) * if rat { 0.5 } else { 1.0 } })
                }).collect();
                let l = b.limb(0, if rat { PALE } else { MAIN }, &line);
                for (i, j) in l.iter().enumerate() {
                    b.turn(*j, Z, 0.08, 0.12, i as f32 * 0.1, 1.0);
                }
            }
        }
    }
}

/// Lamias and merfolk: a person to the waist, a coil or a fish's tail below.
fn half(b: &mut Body, w: &mut Way, fish: bool) {
    b.melt = 0.03;
    let root = b.bone(None, vec3(0.0, 0.0, 0.10));
    let line: Vec<(Vec3, f32)> = (0..=9).map(|k| {
        let t = k as f32 / 9.0;
        let a = t * if fish { 1.2 } else { 4.6 };
        (vec3(a.sin() * 0.26 * t.sqrt(), 0.02 + t * if fish { 0.42 } else { 0.32 }, mix(0.44, 0.07, smooth(0.0, 0.34, t))), mix(0.085, 0.018, t.powf(1.3)))
    }).collect();
    let l = b.limb(root, MAIN, &line);
    for (i, j) in l.iter().enumerate().skip(2) {
        b.turn(*j, Z, 0.04, 0.12, -(i as f32) * 0.11, 1.0);
    }
    if fish {
        let e = line[9].0;
        for s in [-1.0f32, 1.0] {
            b.sheet(l[9], ACCENT, 6, 4, 0.004, &|i, j| e + vec3(s * (0.22 * i - 0.08 * j * i), 0.20 * i + 0.03 * j, 0.04 * i));
        }
    }
    let fighter = w.has(&["warrior", "queen", "sovereign", "guard"]);
    let [_, _, head] = two(b, w, &Two { waist_up: Some(0.44), head: 0.15, broad: 0.095, belly: 0.075, arms: 0.36, limb: 0.032, skin: PALE, holds: if fighter { 3 } else { 5 }, ..PERSON }, Some(root));
    // snakes for hair
    for k in 0..if w.has(&["gorgon", "stone-eyed"]) { 9 } else { 0 } {
        let a = (k as f32 / 8.0 - 0.5) * 3.6 + FRAC_PI_2;
        let p = vec3(a.cos() * 0.075, 0.015 + a.sin() * 0.06, 0.95);
        let l = b.limb(head, LEAF, &[(p, 0.034), (p + vec3(a.cos() * 0.05, a.sin() * 0.04, -0.12), 0.030), (p + vec3(a.cos() * 0.06, a.sin() * 0.06, -0.28), 0.010)]);
        b.turn(l[0], X, 0.05, 0.10, k as f32 * 0.13, 1.0);
        b.turn(l[1], X, 0.08, 0.14, k as f32 * 0.13 + 0.2, 1.0);
    }
    b.stride = 0.8;
    b.beat = (3.4, 1.2);
}
