//! What has no beast's shape: slimes, ghosts, plants, things made and brought to life, elements, sea creatures, insects and
//! stranger things.

use super::folk::{Face, PERSON, Two, arm_sway, two, weapon};
use super::kinds::{Four, HOUND, crawler, flyer, four};
use super::*;

pub(super) fn blob(b: &mut Body, w: &mut Way) {
    b.melt = 0.10;
    let root = b.bone(None, vec3(0.0, 0.0, 0.02));
    let mid = b.bone(Some(root), vec3(0.0, 0.0, 0.30));
    let top = b.bone(Some(mid), vec3(0.0, 0.0, 0.58));
    // it squashes and springs
    b.swell(root, vec3(1.0, 1.0, -1.3), 0.030, 0.10, 0.0, 1.0);
    b.slide(mid, Z, 0.012, 0.075, 0.30, 1.0);
    b.slide(top, Y, 0.012, 0.050, 0.42, 1.0);
    b.slide(top, X, 0.016, 0.012, 0.0, 1.0);
    let tall = w.d.from(0.85, 1.10);
    b.ball(mid, MAIN, vec3(0.0, 0.0, 0.33 * tall), 0.355);
    for k in 0..7 {
        let a = k as f32 / 7.0 * TAU + 0.4;
        let q = w.d.from(0.20, 0.28);
        b.ball(root, MAIN, vec3(a.cos() * q, a.sin() * q, 0.13), w.d.from(0.15, 0.20));
    }
    b.lump(top, MAIN, vec3(0.0, 0.0, 0.55 * tall), 0.20, vec3(0.02, 0.05, 0.80 * tall), 0.040);
    let face = |x: f32, z: f32| vec3(x, -(0.355f32 * 0.355 - x * x - (z - 0.33 * tall).powi(2)).max(0.0).sqrt() * 1.04, z);
    // a shine on it
    b.egg(mid, WHITE, vec3(-0.17, -0.235, 0.50 * tall), vec3(0.050, 0.014, 0.030), Quat::from_rotation_y(0.7));
    let st = w.f.stage;
    if w.f.track == "Swarm" {
        for k in 0..(3 + st / 4).min(8) {
            let a = k as f32 * 2.4;
            let r = w.d.from(0.10, 0.17);
            let c = vec3(a.cos() * 0.55, a.sin() * 0.50, r * 0.9);
            let j = b.bone(Some(root), c.with_z(0.0));
            b.slide(j, Z, 0.01, 0.10, k as f32 * 0.17, 1.0);
            b.lumps.push(Lump { a: c, b: c + Z * r * 0.4, ra: r, rb: r * 0.5, bone: j, hue: MAIN, melt: 0.01 });
            for s in [-1.0f32, 1.0] {
                b.egg(j, BLACK, c + vec3(s * r * 0.35, -r * 0.93, r * 0.15), vec3(0.12, 0.06, 0.18) * r, Quat::IDENTITY);
            }
        }
    }
    if matches!(w.f.track.as_str(), "Acid" | "Sticky") {
        for k in 0..9 {
            let a = k as f32 * 2.4;
            let z = 0.18 + 0.05 * k as f32;
            let q = (0.355f32 * 0.355 - (z - 0.33 * tall).powi(2)).max(0.01).sqrt();
            b.egg(mid, if k % 2 == 0 { PALE } else { ACCENT }, vec3(a.cos() * q, a.sin() * q, z), Vec3::splat(w.d.from(0.022, 0.050)), Quat::IDENTITY);
        }
    }
    if w.t > 0.35 {
        // old ones have grown arms of ooze
        let n = 2 + st / 5;
        for k in 0..n {
            let a = k as f32 / n as f32 * TAU + 0.9;
            let d = vec3(a.cos(), a.sin(), 0.0);
            let l = b.limb(root, MAIN, &[(d * 0.28 + Z * 0.20, 0.10), (d * 0.48 + Z * 0.42, 0.065), (d * 0.60 + Z * 0.62, 0.045), (d * 0.56 + Z * 0.78, 0.022)]);
            for (i, j) in l.iter().enumerate() {
                b.turn(*j, d.cross(Z), 0.10, 0.14, i as f32 * 0.12 + k as f32 * 0.2, 1.0);
            }
        }
    }
    if w.has(&["devour", "abyss", "glutton", "many", "primordial", "endless", "titan"]) {
        for (x, z, r) in [(-0.13f32, 0.40f32, 0.070f32), (0.12, 0.44, 0.055), (0.0, 0.55, 0.045), (-0.21, 0.28, 0.040), (0.20, 0.30, 0.044), (0.06, 0.31, 0.030), (-0.06, 0.24, 0.028)] {
            b.eye(mid, face(x, z), r, vec3(x, -1.0, 0.1), true);
        }
        for k in 0..9 {
            let x = (k as f32 - 4.0) * 0.045;
            let p = face(x, 0.17 + x * x * 1.2);
            b.horn(mid, BONE, p, p - Z * 0.03 - Y * 0.01, p - Z * 0.07, 0.018);
        }
    } else {
        for s in [-1.0f32, 1.0] {
            let c = face(s * 0.125, 0.37 * tall);
            b.egg(mid, BLACK, c, vec3(0.044, 0.020, 0.066), Quat::IDENTITY);
            b.egg(mid, WHITE, c + vec3(-0.012, -0.018, 0.028), vec3(0.015, 0.008, 0.019), Quat::IDENTITY);
        }
        b.egg(mid, BLACK, face(0.0, 0.255 * tall), vec3(0.036, 0.016, 0.018), Quat::IDENTITY);
    }
    if w.royal() {
        crown(b, top, vec3(0.0, 0.0, 0.74 * tall), 0.15);
    }
    b.stride = 0.55;
    b.beat = (2.6, 0.75);
}

/// What floats: ghosts, wisps, angels' first shapes.
pub(super) fn ghost(b: &mut Body, w: &mut Way, dark: bool) {
    b.melt = 0.05;
    let root = b.bone(None, vec3(0.0, 0.0, 0.62));
    b.slide(root, Z, 0.030, 0.035, 0.0, 1.0);
    b.turn(root, X, 0.03, 0.10, 0.2, 1.0);
    if w.has(&["wisp", "will-o", "spark", "light", "star", "halo", "host", "choir", "lumin", "mote"]) {
        // a little flame of its own
        b.ball(root, PALE, vec3(0.0, 0.0, 0.60), 0.17);
        let l = b.limb(root, MAIN, &[(vec3(0.0, 0.0, 0.62), 0.21), (vec3(0.0, 0.02, 0.82), 0.12), (vec3(0.03, 0.03, 0.98), 0.030)]);
        for (i, j) in l.iter().enumerate() {
            b.turn(*j, X, 0.14, 0.18, i as f32 * 0.2, 2.0);
        }
        let n = 3 + w.f.stage.min(14) as usize;
        for k in 0..n {
            let a = k as f32 * 2.4;
            let q = 0.34 + 0.10 * ((k * 7 % 5) as f32 / 5.0);
            let c = vec3(a.cos() * q, a.sin() * q, 0.45 + 0.36 * (k as f32 / n as f32));
            let j = b.bone(Some(root), c);
            b.slide(j, Z, 0.05, 0.05, k as f32 * 0.23, 1.0);
            b.slide(j, X, 0.04, 0.04, k as f32 * 0.31, 1.0);
            b.egg(j, GLOW, c, Vec3::splat(w.d.from(0.022, 0.045)), Quat::IDENTITY);
        }
        if w.f.stage > 4 {
            // rings round it
            for tilt in [0.45f32, -0.6].into_iter().take(1 + (w.f.stage > 9) as usize) {
                let ring = b.bone(Some(root), vec3(0.0, 0.0, 0.62));
                b.turn(ring, Y, 0.12, 0.2, tilt, 1.0);
                let lay = Quat::from_rotation_y(tilt);
                b.grid(ring, ACCENT, 8, 36, &|i, j| {
                    let (u, v) = (j * TAU, i * TAU);
                    let r = 0.35 + 0.018 * v.cos();
                    vec3(0.0, 0.0, 0.62) + lay * vec3(u.cos() * r, u.sin() * r, 0.018 * v.sin())
                });
            }
        }
        for s in [-1.0f32, 1.0] {
            b.egg(root, BLACK, vec3(s * 0.075, -0.205, 0.64), vec3(0.024, 0.012, 0.038), Quat::IDENTITY);
        }
    } else {
        let line: Vec<(Vec3, f32)> = (0..=6).map(|k| {
            let t = k as f32 / 6.0;
            (vec3(0.06 * (t * 5.0).sin() * t, 0.16 * t * t, mix(0.66, 0.02, t)), mix(0.165, 0.012, t.powf(1.25)) + 0.05 * (t * PI).sin())
        }).collect();
        let l = b.limb(root, MAIN, &line);
        for (i, j) in l.iter().enumerate() {
            b.turn(*j, X, 0.05, 0.08, i as f32 * 0.10, 1.0);
            b.turn(*j, Y, 0.05, 0.05, i as f32 * 0.13 + 0.3, 1.0);
        }
        let hood = if dark { DARK } else { MAIN };
        // tatters round its foot
        for k in 0..7 {
            let a = k as f32 / 7.0 * TAU;
            let p = vec3(a.cos() * 0.13, a.sin() * 0.12 + 0.03, 0.34);
            let t = b.limb(l[2], hood, &[(p, 0.055), (p + vec3(a.cos() * 0.05, a.sin() * 0.05 + 0.03, -0.14), 0.035), (p + vec3(a.cos() * 0.06, a.sin() * 0.06 + 0.09, -0.27), 0.007)]);
            b.turn(t[0], X, 0.10, 0.14, k as f32 * 0.21, 1.0);
            b.turn(t[1], X, 0.14, 0.18, k as f32 * 0.21 + 0.15, 1.0);
        }
        let head = b.bone(Some(root), vec3(0.0, 0.0, 0.78));
        b.turn(head, Z, 0.12, 0.06, 0.0, 1.0);
        b.ball(head, MAIN, vec3(0.0, -0.01, 0.84), 0.135);
        // a hood drawn up to a point
        b.lump(head, hood, vec3(0.0, 0.03, 0.87), 0.135, vec3(0.0, 0.11, 1.02), 0.030);
        for s in [-1.0f32, 1.0] {
            b.egg(head, BLACK, vec3(s * 0.052, -0.138, 0.855), vec3(0.030, 0.022, 0.044), Quat::from_rotation_y(s * 0.25));
            b.egg(head, GLOW, vec3(s * 0.052, -0.158, 0.850), vec3(0.013, 0.010, 0.017), Quat::IDENTITY);
            let a = vec3(s * 0.15, 0.0, 0.64);
            let t = b.limb(root, MAIN, &[(a, 0.052), (a + vec3(s * 0.10, -0.10, -0.03), 0.040), (a + vec3(s * 0.08, -0.25, 0.02), 0.034), (a + vec3(s * 0.08, -0.31, -0.02), 0.014)]);
            b.turn(t[0], X, 0.10, 0.10, if s > 0.0 { 0.3 } else { 0.0 }, 1.0);
            b.turn(t[1], X, 0.12, 0.10, if s > 0.0 { 0.5 } else { 0.2 }, 1.0);
            if s < 0.0 && w.has(&["knight", "lancer", "warden", "champion", "reaper"]) {
                weapon(b, t[2], vec3(-0.23, -0.29, 0.64), 3, w);
            }
        }
        b.egg(head, BLACK, vec3(0.0, -0.140, 0.775), vec3(0.028, 0.018, 0.034 + 0.02 * w.t), Quat::IDENTITY);
        if w.royal() {
            crown(b, head, vec3(0.0, 0.03, 1.0), 0.085);
        }
    }
    b.stride = 0.8;
    b.beat = (3.6, 1.3);
}

pub(super) fn plant(b: &mut Body, w: &mut Way) {
    match w.f.track.as_str() {
        "Wood" => {
            // a walking tree
            let old = w.t;
            let q = Two { head: 0.20, broad: 0.14 + 0.05 * old, belly: 0.11 + 0.03 * old, legs: 0.30, arms: 0.52, hunch: 0.2, limb: 0.050 + 0.02 * old, wears: 0, face: Face::Hollow, ..PERSON };
            let [hips, chest, head] = two(b, w, &q, None);
            for k in 0..(9 + w.f.stage as usize) {
                let a = k as f32 * 2.4;
                let r = 0.05 + 0.045 * (k as f32).sqrt();
                b.ball(head, LEAF, vec3(a.cos() * r, a.sin() * r * 0.9 + 0.02, 0.95 + 0.10 * old + 0.08 * ((k * 5 % 7) as f32 / 7.0)), 0.070 + 0.03 * old);
            }
            for k in 0..6 {
                let a = k as f32 * 2.4;
                b.ball(if k % 2 == 0 { chest } else { hips }, LEAF, vec3(a.cos() * 0.16, a.sin() * 0.12, 0.42 + 0.06 * k as f32), 0.035);
            }
        }
        "Spore" => mushroom(b, w),
        _ => flower(b, w),
    }
}

fn mushroom(b: &mut Body, w: &mut Way) {
    b.melt = 0.03;
    let root = b.bone(None, vec3(0.0, 0.0, 0.16));
    b.slide(root, Z, 0.010, 0.05, 0.0, 2.0);
    let cap = b.bone(Some(root), vec3(0.0, 0.0, 0.50));
    b.turn(cap, X, 0.05, 0.10, 0.1, 1.0);
    b.turn(cap, Y, 0.04, 0.08, 0.35, 1.0);
    b.lump(root, MAIN, vec3(0.0, 0.0, 0.18), 0.155, vec3(0.0, 0.0, 0.46), 0.125);
    for k in 0..1 + (w.f.stage / 4) as usize {
        let a = k as f32 * 2.4;
        let (o, s) = if k == 0 { (Vec3::ZERO, 1.0) } else { (vec3(a.cos() * 0.24, a.sin() * 0.20 + 0.06, -0.20 + 0.05 * (k % 3) as f32), 0.42) };
        if k > 0 {
            b.lump(root, MAIN, o.with_z(0.10), 0.05, o + Z * 0.50, 0.040);
        }
        let c = vec3(0.0, 0.0, 0.52) + o;
        let dome = |v: f32, u: f32| c + (vec3(u.cos() * v.sin(), u.sin() * v.sin(), 0.0) * 0.36 + Z * (v.cos() * 0.27 + 0.03)) * s;
        b.grid(cap, ACCENT, 12, 30, &|i, j| dome(i * 1.95, -j * TAU));
        b.grid(cap, PALE, 3, 30, &|i, j| c + vec3((-j * TAU).cos(), (-j * TAU).sin(), 0.0) * mix(0.335, 0.12, i) * s - Z * (0.07 - 0.05 * i) * s);
        for m in 0..8 {
            b.egg(cap, WHITE, dome(0.35 + 0.13 * m as f32, m as f32 * 2.4), Vec3::splat(0.046 * s), Quat::IDENTITY);
        }
    }
    for s in [-1.0f32, 1.0] {
        b.egg(root, BLACK, vec3(s * 0.055, -0.140, 0.36), vec3(0.020, 0.012, 0.032), Quat::IDENTITY);
        b.egg(root, WHITE, vec3(s * 0.055 - 0.006, -0.152, 0.374), vec3(0.007, 0.004, 0.009), Quat::IDENTITY);
        let l = b.limb(root, MAIN, &[(vec3(s * 0.08, 0.0, 0.12), 0.070), (vec3(s * 0.09, -0.03, 0.045), 0.055)]);
        b.turn(l[0], X, 0.0, 0.5, if s > 0.0 { 0.5 } else { 0.0 }, 1.0);
        let a = b.limb(root, MAIN, &[(vec3(s * 0.14, 0.0, 0.33), 0.036), (vec3(s * 0.23, -0.04, 0.26), 0.030), (vec3(s * 0.25, -0.09, 0.20), 0.034)]);
        b.turn(a[0], X, 0.08, 0.3, if s > 0.0 { 0.0 } else { 0.5 }, 1.0);
    }
    b.stride = 0.42;
    b.beat = (3.0, 0.7);
}

/// Rooted things that drag themselves along: a flower, a flytrap, a thicket of thorns.
fn flower(b: &mut Body, w: &mut Way) {
    b.melt = 0.022;
    let root = b.bone(None, vec3(0.0, 0.0, 0.10));
    b.slide(root, Y, 0.0, 0.03, 0.0, 1.0);
    let maw = w.f.track == "Maw" || w.has(&["trap", "maw", "snap"]);
    let thorn = w.f.track == "Thorn";
    b.ball(root, MAIN, vec3(0.0, 0.0, 0.10), 0.13);
    let n = 7 + (w.f.stage / 3) as usize;
    for k in 0..n {
        let a = k as f32 / n as f32 * TAU;
        let d = vec3(a.cos(), a.sin(), 0.0);
        let side = d.cross(Z);
        let up = if thorn && k % 2 == 0 { 0.55 } else { 0.0 };
        let l = b.limb(root, if thorn { MAIN } else { DARK }, &[(d * 0.08 + Z * 0.10, 0.050), (d * 0.22 + Z * (0.12 + up * 0.4), 0.036), (d * 0.36 + Z * (0.05 + up * 0.9), 0.024), (d * 0.46 + Z * (0.02 + up * 1.2), 0.006)]);
        for (i, j) in l.iter().enumerate() {
            b.turn(*j, side, 0.03 + up * 0.08, 0.12, k as f32 * 0.29 + i as f32 * 0.12, 1.0);
            if thorn && i < 3 {
                let p = b.bones[*j].at;
                for q in [side, -side, Z] {
                    b.horn(*j, ACCENT, p, p + q * 0.04, p + q * 0.075 + d * 0.02, 0.015);
                }
            }
        }
        if !thorn && k % 2 == 0 {
            b.sheet(l[0], LEAF, 7, 4, 0.004, &|i, j| d * (0.08 + 0.36 * i) + Z * (0.14 + 0.16 * (i * 2.4).sin()) + side * (j - 0.5) * 0.19 * (i * PI).sin().max(0.0).sqrt());
        }
    }
    let heads = if maw { (1 + w.f.stage / 6).min(4) } else { 1 };
    for k in 0..heads {
        let x = if heads == 1 { 0.0 } else { (k as f32 / (heads - 1) as f32 - 0.5) * 0.62 };
        let tall = 0.70 - x.abs() * 0.35;
        let line: Vec<(Vec3, f32)> = (0..=5).map(|i| {
            let t = i as f32 / 5.0;
            (vec3(x * t, -0.10 * (t * PI).sin() + 0.04 * t, mix(0.12, tall, t)), mix(0.060, 0.040, t))
        }).collect();
        let l = b.limb(root, MAIN, &line);
        for (i, j) in l.iter().enumerate() {
            b.turn(*j, X, 0.04, 0.06, i as f32 * 0.1 + k as f32 * 0.27, 1.0);
            b.turn(*j, Y, 0.03, 0.04, i as f32 * 0.1 + k as f32 * 0.4, 1.0);
        }
        let (c, hb) = (line[5].0, l[5]);
        if maw {
            let jaw = b.bone(Some(hb), c + Y * 0.05);
            b.hold(jaw, X, 0.45);
            b.turn(jaw, X, 0.22, 0.28, k as f32 * 0.3, 2.0);
            let r = 0.17;
            for (bone, up) in [(hb, 1.0f32), (jaw, -1.0)] {
                let at = |v: f32, u: f32, q: f32| c + vec3(u.cos() * v.sin() * r * 0.92 * q, -0.10 + u.sin() * v.sin() * r * 1.15 * q, up * (v.cos() * r * 0.78 * q + 0.012));
                b.grid(bone, MAIN, 8, 24, &|i, j| at(i * 1.45, -j * TAU * up, 1.0));
                b.grid(bone, ACCENT, 7, 24, &|i, j| at(i * 1.44, j * TAU * up, 0.95));
                for m in 0..13 {
                    let u = m as f32 / 13.0 * TAU;
                    let p = at(1.45, u, 1.0);
                    let out = vec3(u.cos(), u.sin(), 0.0);
                    b.horn(bone, BONE, p, p + out * 0.035 - Z * up * 0.03, p + out * 0.02 - Z * up * 0.10, 0.014);
                }
            }
        } else {
            // a flower with a face in it
            let m = 8 + (w.f.stage / 4) as usize;
            for ring in 0..2 {
                let rf = ring as f32;
                for p in 0..m {
                    let a = (p as f32 + rf * 0.5) / m as f32 * TAU;
                    let d = vec3(a.cos(), -0.25, a.sin()).normalize();
                    let side = vec3(-a.sin(), 0.0, a.cos());
                    b.sheet(hb, if ring == 0 { ACCENT } else { PALE }, 6, 4, 0.004, &|i, j| c + vec3(0.0, -0.05 - 0.02 * rf, 0.02) + d * (0.24 - 0.06 * rf) * i - Y * 0.05 * i * i + side * (j - 0.5) * 0.13 * (i * PI * 0.88 + 0.3).sin().max(0.0));
                }
            }
            let f = c + vec3(0.0, -0.085, 0.02);
            b.egg(hb, if thorn { DARK } else { GLOW }, f, vec3(0.095, 0.050, 0.095), Quat::IDENTITY);
            for s in [-1.0f32, 1.0] {
                b.egg(hb, if thorn { GLOW } else { BLACK }, f + vec3(s * 0.034, -0.046, 0.014), vec3(0.013, 0.010, 0.022), Quat::IDENTITY);
            }
            b.egg(hb, BLACK, f + vec3(0.0, -0.048, -0.030), vec3(0.018, 0.008, 0.009), Quat::IDENTITY);
            if w.royal() {
                crown(b, hb, c + vec3(0.0, 0.02, 0.21), 0.075);
            }
        }
    }
    b.stride = 0.30;
    b.beat = (3.4, 1.0);
}

pub(super) fn construct(b: &mut Body, w: &mut Way) {
    match w.f.track.as_str() {
        "Hoard" => mimic(b, w),
        "Blade" => {
            // blades in the air, turning round a glowing heart
            let root = b.bone(None, vec3(0.0, 0.0, 0.55));
            b.slide(root, Z, 0.03, 0.04, 0.0, 1.0);
            b.egg(root, GLOW, vec3(0.0, 0.0, 0.55), Vec3::splat(0.055), Quat::IDENTITY);
            let n = (1 + w.f.stage as usize).min(13);
            for k in 0..n {
                let a = k as f32 / n as f32 * TAU;
                let d = vec3(a.cos(), a.sin(), 0.0);
                let c = d * 0.30 + Z * 0.55;
                let j = b.bone(Some(root), c);
                b.slide(j, Z, 0.05, 0.06, k as f32 * 0.17, 1.0);
                b.turn(j, Z, 0.25, 0.4, k as f32 * 0.11, 1.0);
                let long = if n < 3 { 0.65 } else { 0.42 };
                let up = if k % 2 == 0 { -1.0f32 } else { 1.0 };
                let s = d.cross(Z);
                for f in [-1.0f32, 1.0] {
                    b.grid(j, MAIN, 8, 4, &|i, u| {
                        let wd = 0.042 * (1.0 - (i * 1.04 - 0.04).max(0.0).powi(5)).max(0.0);
                        c + Z * up * (long * i - long * 0.4) + s * (u - 0.5) * 2.0 * wd * f * up + s.cross(Z) * f * 0.010 * (1.0 - ((u - 0.5) * 2.0).abs())
                    });
                }
                let hilt = |t: f32| c - Z * up * long * t;
                b.lump(j, ACCENT, hilt(0.41) - s * 0.075, 0.014, hilt(0.41) + s * 0.075, 0.014);
                b.lump(j, DARK, hilt(0.43), 0.014, hilt(0.62), 0.013);
                b.egg(j, GLOW, hilt(0.64), Vec3::splat(0.022), Quat::IDENTITY);
            }
            b.stride = 1.2;
            b.beat = (3.0, 1.0);
        }
        "Gears" if w.has(&["mouse", "rat", "hound", "dog", "horse", "beast"]) => {
            four(b, w, &Four { long: 0.55, legs: 0.16, splay: 0.1, neck: 0.10, head: 0.16, snout: 0.5, ears: 2, tail: 0.45, bushy: 0.0, ..HOUND });
            gears(b, 0, vec3(0.0, 0.10, 0.42), 0.10);
        }
        "Gears" if w.has(&["spider", "crab"]) => {
            let r = crawler(b, w, "spider");
            gears(b, r, vec3(0.0, 0.0, 0.34), 0.10);
        }
        track => {
            let t = w.t;
            let q = match track {
                "Steel" => Two { head: 0.15, broad: 0.15 + 0.03 * t, legs: 0.48, hunch: 0.0, limb: 0.048, skin: METAL, wears: 3, holds: [2, 4, 3, 2, 7][w.f.stage as usize % 5], face: Face::Hollow, ..PERSON },
                "Strings" => Two { head: 0.24, broad: 0.085, belly: 0.065, legs: 0.42, arms: 0.38, hunch: 0.0, limb: 0.026, ..PERSON },
                _ => Two { head: 0.15, broad: 0.20 + 0.03 * t, belly: 0.14, legs: 0.34, arms: 0.52, hunch: 0.45, limb: 0.064, wears: 0, rocky: true, face: Face::Hollow, ..PERSON },
            };
            let gear = track == "Gears";
            let steel = track == "Steel";
            let [_, chest, head] = two(b, w, &q, None);
            if gear {
                gears(b, chest, vec3(0.0, 0.24, 0.62), 0.12);
            }
            if steel {
                // a helm's crest
                for k in 0..7 {
                    let a = k as f32 / 6.0 * 2.2 + 0.4;
                    let p = vec3(0.0, -a.cos() * 0.085, 0.92 + a.sin() * 0.09);
                    b.lump(head, ACCENT, p, 0.022, p + vec3(0.0, 0.05, 0.06), 0.010);
                }
            }
        }
    }
}

/// A chest with teeth; old ones have grown arms and spilled their coins.
fn mimic(b: &mut Body, w: &mut Way) {
    b.melt = 0.02;
    let root = b.bone(None, Vec3::ZERO);
    b.swell(root, vec3(1.0, 1.0, -1.3), 0.012, 0.06, 0.0, 1.0);
    b.slide(root, Z, 0.0, 0.05, 0.25, 1.0);
    let (wx, dy) = (0.36f32, 0.23f32);
    let barrel = w.has(&["barrel"]);
    let lid = b.bone(Some(root), vec3(0.0, dy, 0.32));
    b.hold(lid, X, -0.42);
    b.turn(lid, X, 0.10, 0.22, 0.1, 1.0);
    if barrel {
        let ring = |r: f32, j: f32, z: f32| vec3((j * TAU).cos() * r, (j * TAU).sin() * r, z);
        b.grid(root, MAIN, 8, 24, &|i, j| ring(0.24 + 0.05 * (i * PI * 0.62).sin(), j, 0.34 * i));
        b.grid(lid, MAIN, 6, 24, &|i, j| ring(mix(0.29, 0.23, i), j, mix(0.36, 0.62, i)));
        b.grid(lid, DARK, 3, 24, &|i, j| ring(mix(0.23, 0.0, i), j, 0.62));
    } else {
        b.boxy(root, MAIN, vec3(-wx, -dy, 0.0), vec3(wx, dy, 0.30));
        let arch = |x: f32, a: f32, o: f32| vec3(x, -a.cos() * (dy + o), 0.33 + a.sin() * (0.17 + o));
        b.grid(lid, MAIN, 10, 2, &|i, j| arch(mix(-wx, wx, j), i * PI, 0.0));
        for x in [-wx, wx] {
            b.grid(lid, MAIN, 6, 8, &|i, j| {
                let a = if x > 0.0 { j } else { 1.0 - j } * PI;
                vec3(x, -a.cos() * dy * i, 0.33 + a.sin() * 0.17 * i)
            });
        }
        for x in [-0.80f32, 0.0, 0.80] {
            let x = x * wx;
            b.boxy(root, ACCENT, vec3(x - 0.028, -dy - 0.012, -0.004), vec3(x + 0.028, dy + 0.012, 0.302));
            b.grid(lid, ACCENT, 10, 1, &|i, j| arch(x + mix(-0.028, 0.028, j), i * PI, 0.013));
        }
    }
    // what's inside: dark, and teeth
    b.grid(root, BLACK, 1, 1, &|i, j| vec3(mix(-wx, wx, j) * 0.94, mix(-dy, dy, i) * 0.94, 0.306) * if barrel { vec3(0.6, 0.9, 1.0) } else { Vec3::ONE });
    let span = if barrel { 0.60 } else { 1.0 };
    for k in 0..9 {
        let x = (k as f32 - 4.0) / 4.4 * wx * span;
        let y = if barrel { -(0.27f32 * 0.27 - x * x).max(0.0).sqrt() } else { -dy + 0.02 };
        let (p, q) = (vec3(x, y, 0.34), vec3(x + 0.03 * span, y + 0.01, 0.30));
        b.horn(lid, BONE, p, p - Z * 0.03, p + vec3(0.0, -0.02, -0.095), 0.022);
        b.horn(root, BONE, q, q + Z * 0.03, q + vec3(0.0, -0.02, 0.080), 0.020);
    }
    let t = b.limb(root, ACCENT, &[(vec3(0.0, 0.05, 0.31), 0.055), (vec3(0.04, -0.20, 0.33), 0.055), (vec3(0.09, -0.36, 0.24), 0.045), (vec3(0.07, -0.44, 0.10), 0.030), (vec3(0.02, -0.52, 0.04), 0.012)]);
    for (i, j) in t.iter().enumerate() {
        b.turn(*j, Z, 0.12, 0.16, i as f32 * 0.15, 1.0);
    }
    for (x, r) in [(-0.14f32, 0.062f32), (0.13, 0.050)] {
        b.eye(lid, vec3(x, -dy * 0.72, 0.46), r, vec3(x * 0.6, -1.0, 0.0), true);
    }
    if w.f.stage > 3 {
        for s in [-1.0f32, 1.0] {
            let l = b.limb(root, MAIN, &[(vec3(s * wx, 0.0, 0.16), 0.050), (vec3(s * (wx + 0.13), -0.06, 0.22), 0.042), (vec3(s * (wx + 0.18), -0.20, 0.08), 0.040)]);
            arm_sway(b, &l, s);
            for k in 0..3 {
                let p = b.bones[l[2]].at + vec3((k as f32 - 1.0) * 0.03, -0.03, -0.02);
                b.horn(l[2], BONE, p, p + vec3(0.0, -0.04, 0.0), p + vec3(0.0, -0.06, -0.05), 0.014);
            }
        }
        for k in 0..14 {
            let a = k as f32 * 2.4;
            let q = 0.42 + 0.02 * k as f32;
            b.egg(root, ACCENT, vec3(a.cos() * q, a.sin() * q * 0.8, 0.012 + 0.006 * (k % 4) as f32), vec3(0.035, 0.035, 0.008), Quat::IDENTITY);
        }
    }
    b.stride = 0.5;
    b.beat = (2.8, 0.7);
}

fn gears(b: &mut Body, bone: usize, c: Vec3, r: f32) {
    let k = b.bone(Some(bone), c);
    b.turn(k, Y, 0.6, 1.4, 0.0, 1.0);
    for f in [-1.0f32, 1.0] {
        b.grid(k, ACCENT, 2, 48, &|i, j| {
            let a = j * TAU * f;
            let tooth = if (j * 12.0).fract() < 0.5 { 1.0 } else { 0.80 };
            c + vec3(a.cos(), 0.0, a.sin()) * r * mix(0.30, tooth, i) + Y * f * 0.022
        });
    }
    b.egg(k, GLOW, c, Vec3::splat(r * 0.26), Quat::IDENTITY);
}

pub(super) fn elemental(b: &mut Body, w: &mut Way) {
    let young = w.f.stage < 4;
    match w.f.track.as_str() {
        "Earth" if young => {
            b.melt = 0.02;
            let root = b.bone(None, Vec3::ZERO);
            b.turn(root, X, 0.03, 0.12, 0.0, 1.0);
            b.slide(root, Z, 0.0, 0.05, 0.25, 2.0);
            for (p, r) in [(vec3(0.0, 0.0, 0.30), 0.27), (vec3(0.16, 0.06, 0.20), 0.16), (vec3(-0.15, 0.05, 0.17), 0.15), (vec3(0.03, 0.10, 0.46), 0.15)] {
                b.ball(root, MAIN, p, r);
            }
            b.ball(root, LEAF, vec3(0.02, 0.06, 0.60), 0.09);
            b.eyes(root, vec3(0.0, -0.245, 0.34), 0.085, 0.045, false);
            b.stride = 0.5;
        }
        "Earth" => {
            let [_, chest, head] = two(b, w, &Two { head: 0.13, broad: 0.22, belly: 0.15, legs: 0.32, arms: 0.55, hunch: 0.5, limb: 0.070, wears: 0, rocky: true, face: Face::Hollow, ..PERSON }, None);
            for k in 0..8 {
                let a = k as f32 * 2.4;
                b.ball(chest, LEAF, vec3(a.cos() * 0.19, 0.05 + a.sin() * 0.08, 0.80 + 0.01 * k as f32), 0.045);
            }
            b.ball(head, LEAF, vec3(0.0, -0.05, 1.0), 0.055);
        }
        "Ice" => {
            b.melt = 0.004;
            let root = b.bone(None, vec3(0.0, 0.0, 0.50));
            b.slide(root, Z, 0.03, 0.04, 0.0, 1.0);
            b.lump(root, MAIN, vec3(0.0, 0.0, 0.42), 0.13, vec3(0.0, 0.0, 0.62), 0.12);
            let n = 9 + w.f.stage as usize;
            let c = vec3(0.0, 0.0, 0.52);
            for k in 0..n {
                let v = (1.0 - 2.0 * (k as f32 + 0.5) / n as f32).acos();
                let u = k as f32 * 2.4;
                let d = vec3(v.sin() * u.cos(), v.sin() * u.sin(), v.cos());
                // (none over its face)
                let l = w.d.from(0.20, 0.46) * if d.y < -0.75 { 0.35 } else { 1.0 };
                b.horn(root, if k % 3 == 0 { PALE } else { MAIN }, c + d * 0.07, c + d * l * 0.6, c + d * l, w.d.from(0.05, 0.085));
            }
            for k in 0..5 {
                let a = k as f32 / 5.0 * TAU;
                let c = vec3(a.cos() * 0.42, a.sin() * 0.42, 0.40);
                let j = b.bone(Some(root), c);
                b.slide(j, Z, 0.06, 0.06, k as f32 * 0.2, 1.0);
                b.horn(j, PALE, c, c + Z * 0.08, c + Z * 0.18, 0.030);
                b.horn(j, PALE, c, c - Z * 0.05, c - Z * 0.10, 0.030);
            }
            for s in [-1.0f32, 1.0] {
                b.egg(root, BLACK, vec3(s * 0.055, -0.128, 0.58), vec3(0.030, 0.014, 0.040), Quat::from_rotation_y(-s * 0.4));
                b.egg(root, GLOW, vec3(s * 0.055, -0.142, 0.58), vec3(0.018, 0.010, 0.026), Quat::from_rotation_y(-s * 0.4));
            }
            b.stride = 0.9;
            b.beat = (3.4, 1.2);
        }
        track => {
            // flame, water or wind: tongues round a heart, two bright eyes, arms once it's grown
            let (water, air) = (track == "Water", track == "Air");
            b.melt = if water { 0.08 } else { 0.05 };
            let root = b.bone(None, vec3(0.0, 0.0, 0.30));
            b.slide(root, Z, 0.02, 0.03, 0.0, 1.0);
            b.ball(root, MAIN, vec3(0.0, 0.0, 0.34), 0.21);
            b.lump(root, PALE, vec3(0.0, -0.05, 0.32), 0.15, vec3(0.0, -0.03, 0.46), 0.10);
            let n = if air { 5 } else { 9 };
            for k in 0..n {
                let a = k as f32 / n as f32 * TAU;
                let q = if k == 0 { 0.0 } else { 0.13 };
                let h = if k == 0 { 0.66 } else { w.d.from(0.30, 0.50) } * if water { 0.7 } else { 1.0 };
                let p = vec3(a.cos() * q, a.sin() * q + 0.03, 0.36);
                let l = b.limb(root, if k % 3 == 2 { ACCENT } else { MAIN }, &[(p, 0.115), (p + vec3(a.cos() * 0.05, a.sin() * 0.05 + 0.02, h * 0.45), 0.080), (p + vec3(a.cos() * 0.02, a.sin() * 0.02 + 0.05, h * 0.8), 0.040), (p + vec3(-a.cos() * 0.02, 0.08, h), 0.008)]);
                for (i, j) in l.iter().enumerate() {
                    b.turn(*j, X, 0.10, 0.14, i as f32 * 0.17 + k as f32 * 0.37, 2.0);
                    b.turn(*j, Y, 0.09, 0.10, i as f32 * 0.15 + k as f32 * 0.23, 1.0);
                }
            }
            // what's under it: a skirt of the same, thinning to the ground
            let l = b.limb(root, MAIN, &[(vec3(0.0, 0.0, 0.28), 0.17), (vec3(0.03, 0.03, 0.14), 0.10), (vec3(-0.02, 0.02, 0.03), 0.028)]);
            b.turn(l[1], Y, 0.12, 0.16, 0.0, 1.0);
            if air {
                for r in 0..3 {
                    let z = 0.14 + 0.17 * r as f32;
                    let ring = b.bone(Some(root), vec3(0.0, 0.0, z));
                    b.turn(ring, Z, 0.5, 0.8, r as f32 * 0.3, 1.0);
                    let q = 0.18 + 0.10 * r as f32;
                    let at = |k: f32| { let a = k * 5.2 + r as f32; vec3(a.cos() * q, a.sin() * q, z + 0.17 * k) };
                    let fat = |t: f32| 0.030 * (t * PI).sin().max(0.0) + 0.006;
                    for k in 0..14 {
                        let (s, t) = (k as f32 / 14.0, (k + 1) as f32 / 14.0);
                        b.lump(ring, if r == 1 { ACCENT } else { PALE }, at(s), fat(s), at(t), fat(t));
                    }
                }
            }
            for s in [-1.0f32, 1.0] {
                b.egg(root, if water { WHITE } else { BLACK }, vec3(s * 0.078, -0.200, 0.40), vec3(0.032, 0.020, 0.044), Quat::from_rotation_y(-s * 0.3));
                b.egg(root, if water { BLACK } else { WHITE }, vec3(s * 0.078, -0.219, 0.40), vec3(0.014, 0.010, 0.022), Quat::IDENTITY);
                if !young {
                    let a = vec3(s * 0.20, 0.0, 0.42);
                    let l = b.limb(root, MAIN, &[(a, 0.080), (a + vec3(s * 0.14, -0.06, -0.04), 0.060), (a + vec3(s * 0.14, -0.22, 0.02), 0.062), (a + vec3(s * 0.13, -0.27, 0.13), 0.012)]);
                    arm_sway(b, &l, s);
                }
            }
            b.stride = 0.8;
            b.beat = (2.4, 1.0);
        }
    }
}

pub(super) fn aquatic(b: &mut Body, w: &mut Way) {
    if w.has(&["frog", "toad"]) && !w.has(&["froglet"]) {
        frog(b);
        // it hops
        b.slide(0, Z, 0.0, 0.10, 0.0, 1.0);
        b.stride = 0.9;
        return;
    }
    b.melt = 0.03;
    match w.f.track.as_str() {
        "Drift" => {
            let root = b.bone(None, vec3(0.0, 0.0, 0.70));
            b.slide(root, Z, 0.04, 0.05, 0.0, 1.0);
            let bell = b.bone(Some(root), vec3(0.0, 0.0, 0.70));
            b.swell(bell, vec3(1.0, 1.0, -0.8), 0.06, 0.10, 0.1, 1.0);
            let kraken = w.has(&["kraken", "ink", "octo", "squid", "deep lord", "trench"]);
            let c = vec3(0.0, 0.0, 0.68);
            if kraken {
                b.lump(bell, MAIN, c, 0.17, c + vec3(0.0, 0.14, 0.24), 0.11);
                b.eyes(root, c + vec3(0.0, -0.125, -0.02), 0.095, 0.050, true);
            } else {
                b.grid(bell, MAIN, 12, 36, &|i, j| {
                    let (v, u) = (i * 1.75, -j * TAU);
                    let q = 0.27 * v.sin() * (1.0 + 0.05 * (u * 9.0).cos() * i);
                    c + vec3(u.cos() * q, u.sin() * q, 0.21 * v.cos())
                });
                b.grid(bell, PALE, 5, 36, &|i, j| {
                    let u = -j * TAU;
                    let q = mix(0.262, 0.03, i);
                    c + vec3(u.cos() * q, u.sin() * q, -0.036 + 0.05 * i)
                });
                for k in 0..6 {
                    let a = k as f32 / 6.0 * TAU + 0.5;
                    b.egg(bell, GLOW, c + vec3(a.cos() * 0.16, a.sin() * 0.16, 0.165), vec3(0.040, 0.040, 0.016), Quat::IDENTITY);
                }
                for s in [-1.0f32, 1.0] {
                    b.egg(bell, BLACK, c + vec3(s * 0.080, -0.250, 0.035), vec3(0.020, 0.012, 0.030), Quat::IDENTITY);
                }
            }
            let n = if kraken { 8 } else { 10 };
            for k in 0..n {
                let a = (k as f32 + 0.5) / n as f32 * TAU;
                let d = vec3(a.cos(), a.sin(), 0.0);
                let line: Vec<(Vec3, f32)> = (0..=6).map(|i| {
                    let t = i as f32 / 6.0;
                    if kraken { (d * (0.12 + 0.42 * t) + Z * (0.60 - 0.62 * (t * 1.35).sin() + 0.12 * t * t), mix(0.060, 0.008, t)) } else { (d * (0.18 + 0.04 * (t * 5.0 + a).sin()) + Z * (0.64 - 0.60 * t), mix(0.018, 0.006, t)) }
                }).collect();
                let l = b.limb(root, if kraken || k % 2 == 0 { MAIN } else { ACCENT }, &line);
                for (i, j) in l.iter().enumerate() {
                    b.turn(*j, d.cross(Z), 0.08, 0.12, i as f32 * 0.14 + k as f32 * 0.21, 1.0);
                    b.turn(*j, d, 0.05, 0.06, i as f32 * 0.12 + k as f32 * 0.33, 1.0);
                }
            }
            b.stride = 0.7;
            b.beat = (3.4, 1.5);
        }
        "Reef" if w.has(&["coral", "reef colossus", "reef mother", "living sea", "kingdom", "guardian"]) => {
            let root = b.bone(None, vec3(0.0, 0.0, 0.20));
            b.slide(root, Z, 0.01, 0.03, 0.0, 2.0);
            b.lump(root, DARK, vec3(-0.12, 0.0, 0.16), 0.17, vec3(0.12, 0.0, 0.16), 0.17);
            for k in 0..13 {
                let a = k as f32 * 2.4;
                let q = 0.05 + 0.020 * k as f32;
                let p = vec3(a.cos() * q, a.sin() * q * 0.7, 0.24);
                let h = w.d.from(0.24, 0.62) * (1.2 - q);
                let hue = [MAIN, ACCENT, PALE][k % 3];
                b.lump(root, hue, p, 0.035, p + vec3(a.cos() * 0.08, a.sin() * 0.05, h), 0.022);
                let m = p + vec3(a.cos() * 0.05, a.sin() * 0.03, h * 0.55);
                for s in [-1.0f32, 1.0] {
                    b.lump(root, hue, m, 0.022, m + vec3(s * 0.10, 0.02, 0.13), 0.018);
                }
            }
            b.eyes(root, vec3(0.0, -0.16, 0.20), 0.10, 0.045, false);
            for s in [-1.0f32, 1.0] {
                let l = b.limb(root, DARK, &[(vec3(s * 0.16, 0.0, 0.10), 0.075), (vec3(s * 0.20, -0.04, 0.05), 0.060)]);
                b.turn(l[0], X, 0.0, 0.4, if s > 0.0 { 0.5 } else { 0.0 }, 1.0);
            }
            b.stride = 0.35;
            b.beat = (3.6, 1.0);
        }
        _ => fish(b, w),
    }
}

/// A frog, sitting: a wide mouth, eyes on top, great folded legs.
pub(super) fn frog(b: &mut Body) {
    b.melt = 0.05;
    let root = b.bone(None, vec3(0.0, 0.12, 0.22));
    b.turn(root, X, 0.02, 0.10, 0.0, 1.0);
    b.lump(root, MAIN, vec3(0.0, 0.20, 0.17), 0.15, vec3(0.0, -0.08, 0.30), 0.19);
    let head = b.bone(Some(root), vec3(0.0, -0.10, 0.34));
    b.turn(head, X, 0.02, 0.05, 0.3, 1.0);
    b.lump(head, MAIN, vec3(-0.09, -0.20, 0.37), 0.145, vec3(0.09, -0.20, 0.37), 0.145);
    let jaw = b.bone(Some(head), vec3(0.0, -0.12, 0.30));
    b.swell(jaw, vec3(0.6, 0.8, 1.0), 0.07, 0.03, 0.0, 2.0);
    b.lump(jaw, PALE, vec3(-0.08, -0.21, 0.29), 0.125, vec3(0.08, -0.21, 0.29), 0.125);
    b.lump(jaw, PALE, vec3(0.0, -0.16, 0.22), 0.14, vec3(0.0, 0.05, 0.13), 0.11);
    // its smile
    for k in 0..12 {
        let at = |k: i32| {
            let a = (k as f32 / 12.0 - 0.5) * 2.7;
            vec3(a.sin() * 0.225, -0.185 - a.cos() * 0.158, 0.335 + 0.03 * a.abs())
        };
        b.bar(head, BLACK, at(k), at(k + 1), 0.006);
    }
    for s in [-1.0f32, 1.0] {
        b.ball(head, MAIN, vec3(s * 0.125, -0.20, 0.48), 0.070);
        b.eye(head, vec3(s * 0.135, -0.235, 0.495), 0.058, vec3(s * 0.5, -1.0, 0.15), true);
        let l = b.limb(root, MAIN, &[(vec3(s * 0.15, 0.20, 0.17), 0.105), (vec3(s * 0.27, -0.02, 0.22), 0.070), (vec3(s * 0.27, 0.22, 0.045), 0.040), (vec3(s * 0.31, 0.00, 0.025), 0.028)]);
        b.turn(l[0], X, 0.0, 0.30, 0.2, 1.0);
        b.turn(l[1], X, 0.0, 0.30, 0.7, 1.0);
        let f = b.limb(root, MAIN, &[(vec3(s * 0.15, -0.12, 0.23), 0.062), (vec3(s * 0.23, -0.17, 0.12), 0.042), (vec3(s * 0.20, -0.27, 0.025), 0.028)]);
        b.turn(f[0], X, 0.0, 0.35, 0.5, 1.0);
        for c in -1i32..=1 {
            let c = c as f32 * 0.035;
            b.lump(f[2], MAIN, vec3(s * 0.20, -0.27, 0.022), 0.020, vec3(s * 0.20 + c, -0.33, 0.016), 0.016);
            b.lump(l[3], MAIN, vec3(s * 0.31, 0.00, 0.022), 0.020, vec3(s * 0.32 + c, -0.09, 0.016), 0.017);
        }
    }
}

/// A shark's shape, or a tadpole's; some with little ones round them.
fn fish(b: &mut Body, w: &mut Way) {
    let tad = w.has(&["tadpole", "froglet"]);
    let z = 0.45;
    let root = b.bone(None, vec3(0.0, -0.10, z));
    b.slide(root, Z, 0.03, 0.03, 0.0, 1.0);
    let at = |y: f32, r: f32| (vec3(0.0, y, z), r);
    let line = if tad { [at(-0.22, 0.19), at(0.02, 0.13), at(0.20, 0.060), at(0.40, 0.030), at(0.56, 0.012)] } else { [at(-0.36, 0.085), at(-0.18, 0.135), at(0.05, 0.125), at(0.28, 0.060), at(0.42, 0.030)] };
    let l = b.limb(root, MAIN, &line);
    for (i, j) in l.iter().enumerate() {
        b.turn(*j, Z, 0.06, 0.16, -(i as f32) * 0.14, 1.0);
    }
    b.lump(l[1], PALE, vec3(0.0, -0.22, z - 0.05), 0.095, vec3(0.0, 0.08, z - 0.05), 0.085);
    let e = line[4].0;
    for s in [-1.0f32, 1.0] {
        b.sheet(l[4], ACCENT, 5, 4, 0.004, &|i, j| e + vec3(0.0, 0.18 * i + 0.05 * j, s * (0.20 * i - 0.09 * j * i)));
        b.sheet(l[1], ACCENT, 5, 4, 0.004, &|i, j| vec3(s * (0.10 + 0.20 * i), -0.12 + 0.12 * i + 0.13 * j * (1.0 - 0.6 * i), z - 0.04 - 0.07 * i));
        for k in 0..if tad { 0 } else { 3 } {
            b.egg(l[1], DARK, vec3(s * 0.124, -0.20 + 0.03 * k as f32, z), vec3(0.008, 0.005, 0.035), Quat::IDENTITY);
        }
    }
    if tad {
        b.eyes(l[0], vec3(0.0, -0.37, z + 0.06), 0.10, 0.052, false);
    } else {
        b.eyes(l[0], vec3(0.0, -0.38, z + 0.035), 0.066, 0.028, true);
        b.sheet(l[2], ACCENT, 5, 4, 0.004, &|i, j| vec3(0.0, -0.06 + 0.10 * i + 0.16 * j * (1.0 - 0.7 * i), z + 0.10 + 0.17 * i));
        let jaw = b.bone(Some(l[0]), vec3(0.0, -0.30, z - 0.04));
        b.hold(jaw, X, 0.12);
        b.turn(jaw, X, 0.10, 0.12, 0.0, 1.0);
        b.lump(jaw, PALE, vec3(0.0, -0.32, z - 0.075), 0.045, vec3(0.0, -0.42, z - 0.070), 0.034);
        for k in 0..7 {
            let a = (k as f32 - 3.0) * 0.28;
            let p = vec3(a.sin() * 0.060, -0.36 - a.cos() * 0.065, z - 0.030);
            b.horn(l[0], BONE, p, p - Z * 0.012, p - Z * 0.036, 0.011);
        }
    }
    if w.has(&["swarm", "pack", "school"]) {
        for (k, o) in [vec3(-0.34, 0.20, 0.08), vec3(0.36, 0.10, -0.10), vec3(-0.20, -0.35, 0.22), vec3(0.22, 0.42, 0.20)].into_iter().enumerate() {
            let c = vec3(0.0, 0.0, z) + o;
            let j = b.bone(Some(root), c);
            b.slide(j, X, 0.03, 0.04, k as f32 * 0.25, 1.0);
            b.turn(j, Z, 0.08, 0.14, k as f32 * 0.21, 1.0);
            b.lumps.push(Lump { a: c - Y * 0.09, b: c + Y * 0.07, ra: 0.045, rb: 0.018, bone: j, hue: if k % 2 == 0 { MAIN } else { ACCENT }, melt: 0.005 });
            b.sheet(j, ACCENT, 3, 3, 0.003, &|i, q| c + vec3(0.0, 0.07 + 0.07 * i, (q - 0.5) * 0.13 * i));
        }
    }
    b.stride = 1.2;
    b.beat = (2.6, 0.9);
}

pub(super) fn insect(b: &mut Body, w: &mut Way) {
    if w.has(&["larva", "worm", "cocoon", "grub", "caterpillar"]) {
        b.melt = 0.02;
        let root = b.bone(None, vec3(0.0, -0.30, 0.15));
        let mut up = root;
        for k in 0..7 {
            let t = k as f32 / 6.0;
            let c = vec3(0.0, mix(-0.32, 0.42, t), 0.155);
            let j = b.bone(Some(up), c);
            b.slide(j, Z, 0.002, 0.012, -(k as f32) * 0.16, 1.0);
            b.slide(j, Y, 0.0, 0.010, -(k as f32) * 0.16 + 0.25, 1.0);
            b.ball(j, if k % 2 == 0 { MAIN } else { PALE }, c, 0.155 - 0.05 * (t - 0.35).abs());
            for s in [-1.0f32, 1.0] {
                b.lump(j, ACCENT, c + vec3(s * 0.07, 0.0, -0.10), 0.028, c + vec3(s * 0.08, -0.01, -0.145), 0.020);
                b.egg(j, ACCENT, c + vec3(s * 0.138, 0.0, 0.05), vec3(0.018, 0.026, 0.026), Quat::IDENTITY);
            }
            up = j;
        }
        b.eyes(root, vec3(0.0, -0.45, 0.20), 0.062, 0.036, false);
        for s in [-1.0f32, 1.0] {
            let p = vec3(s * 0.05, -0.38, 0.28);
            b.horn(root, ACCENT, p, p + vec3(s * 0.02, -0.02, 0.07), p + vec3(s * 0.07, -0.05, 0.12), 0.012);
        }
        b.stride = 0.22;
        b.beat = (3.0, 0.9);
        return;
    }
    if w.f.track == "Swarm" && w.f.stage > 2 || w.has(&["swarm", "cloud"]) {
        // hundreds as one
        b.melt = 0.002;
        let root = b.bone(None, vec3(0.0, 0.0, 0.50));
        for k in 0..8 {
            let j = b.bone(Some(root), vec3(0.0, 0.0, 0.5));
            let a = k as f32 / 8.0 * TAU;
            b.slide(j, vec3(a.cos(), a.sin(), 0.3), 0.06, 0.07, k as f32 * 0.19, 1.0);
            b.slide(j, vec3(-a.sin(), a.cos(), 0.6), 0.05, 0.05, k as f32 * 0.31, 1.0);
            for i in 0..9 {
                let d = vec3(w.d.from(-1.0, 1.0), w.d.from(-1.0, 1.0), w.d.from(-1.0, 1.0)).normalize_or(Z);
                let c = vec3(0.0, 0.0, 0.5) + d * w.d.from(0.05, 0.46);
                let r = w.d.from(0.015, 0.026);
                b.egg(j, if i % 3 == 0 { ACCENT } else { MAIN }, c, vec3(r, r * 1.9, r), Quat::IDENTITY);
                if i % 3 == 0 {
                    b.egg(j, GLOW, c + Y * r * 1.4, Vec3::splat(r * 0.8), Quat::IDENTITY);
                }
                for s in [-1.0f32, 1.0] {
                    b.sheet(j, PALE, 2, 2, 0.001, &|q, u| c + vec3(s * r * 3.2 * q, (u - 0.5) * r * 1.8 * (q * PI * 0.9 + 0.2).sin(), r * (0.6 + q)));
                }
            }
        }
        b.stride = 1.0;
        b.beat = (1.6, 0.9);
        return;
    }
    if w.has(&["moth", "bee ", "hornet", "firefly", "wasp", "silk"]) || w.name == "bee" {
        return flyer(b, w, if w.has(&["moth", "silk"]) { 3 } else { 2 });
    }
    // a beetle: two shining wing cases, a horn
    b.melt = 0.02;
    let z = 0.19;
    let root = b.bone(None, vec3(0.0, 0.0, z));
    b.slide(root, Z, 0.008, 0.012, 0.0, 2.0);
    b.lump(root, DARK, vec3(0.0, -0.10, z), 0.14, vec3(0.0, 0.18, z), 0.14);
    for s in [-1.0f32, 1.0] {
        let c = b.bone(Some(root), vec3(s * 0.02, -0.08, z + 0.10));
        b.turn(c, Y, 0.02 * s, 0.03 * s, 0.0, 2.0);
        b.egg(c, MAIN, vec3(s * 0.085, 0.10, z + 0.04), vec3(0.125, 0.25, 0.155), Quat::from_rotation_z(-s * 0.06));
        b.egg(c, WHITE, vec3(s * 0.10, 0.02, z + 0.185), vec3(0.020, 0.060, 0.008), Quat::from_rotation_y(s * 0.2));
        for k in 0..3 {
            let f = k as f32 / 2.0;
            let a = vec3(s * 0.12, mix(-0.13, 0.17, f), z - 0.05);
            let d = vec3(s, mix(-0.55, 0.65, f), 0.0).normalize();
            let l = b.limb(root, DARK, &[(a, 0.026), (a + d * 0.12 + Z * 0.05, 0.022), ((a + d * 0.24).with_z(0.006), 0.008)]);
            let ph = ((k % 2) as f32 + if s > 0.0 { 1.0 } else { 0.0 }) * 0.5;
            b.turn(l[0], Z, 0.0, 0.32, ph, 1.0);
            b.turn(l[0], Y, 0.0, 0.12 * s, ph + 0.25, 1.0);
        }
    }
    b.egg(root, MAIN, vec3(0.0, -0.18, z + 0.03), vec3(0.17, 0.10, 0.12), Quat::IDENTITY);
    let head = b.bone(Some(root), vec3(0.0, -0.26, z));
    b.turn(head, Z, 0.08, 0.05, 0.0, 1.0);
    b.ball(head, DARK, vec3(0.0, -0.29, z), 0.078);
    let horn = if w.f.track == "Horn" { 0.16 + 0.22 * w.t } else { 0.05 };
    let p = vec3(0.0, -0.33, z + 0.04);
    b.horn(head, ACCENT, p, p + vec3(0.0, -horn, 0.0), p + vec3(0.0, -horn * 0.9, horn * 1.2), 0.036);
    if w.t > 0.3 {
        let p = vec3(0.0, -0.22, z + 0.13);
        b.horn(root, ACCENT, p, p + vec3(0.0, -0.06, 0.14), p + vec3(0.0, -0.22, 0.17), 0.034);
    }
    b.eyes(head, vec3(0.0, -0.335, z + 0.02), 0.052, 0.024, false);
    if w.royal() {
        crown(b, head, vec3(0.0, -0.27, z + 0.10), 0.05);
    }
    b.stride = 0.35;
    b.beat = (3.0, 0.55);
}

pub(super) fn oddity(b: &mut Body, w: &mut Way) {
    b.melt = 0.03;
    let st = w.f.stage as usize;
    match w.f.track.as_str() {
        "Gaze" => {
            let c = vec3(0.0, 0.0, 0.60);
            let root = b.bone(None, c);
            b.slide(root, Z, 0.03, 0.04, 0.0, 1.0);
            b.turn(root, Z, 0.16, 0.08, 0.0, 1.0);
            b.ball(root, MAIN, c + Y * 0.03, 0.235);
            b.eye(root, c - Y * 0.055, 0.205, -Y, true);
            // its lids
            for up in [1.0f32, -1.0] {
                b.grid(root, MAIN, 6, 20, &|i, j| {
                    let a = mix(-1.45, 1.45, if up > 0.0 { j } else { 1.0 - j });
                    let v = mix(0.50, 1.35, i) * up;
                    c + vec3(a.sin() * v.cos().max(0.12), -a.cos() * v.cos().max(0.12), v.sin()) * 0.275
                });
            }
            let n = 3 + st.min(9);
            for k in 0..n {
                let a = (k as f32 / (n - 1) as f32 - 0.5) * 3.4;
                let d = vec3(a.sin(), 0.35, a.cos() * 0.9 + 0.1).normalize();
                let p = c + d * 0.20;
                let l = b.limb(root, MAIN, &[(p, 0.032), (p + d * 0.12 + vec3(0.0, 0.03, 0.02), 0.022), (p + d * 0.22 + vec3(0.0, -0.03, 0.03), 0.020)]);
                for (i, j) in l.iter().enumerate() {
                    b.turn(*j, X, 0.14, 0.14, i as f32 * 0.2 + k as f32 * 0.23, 1.0);
                }
                b.eye(l[2], p + d * 0.24 + vec3(0.0, -0.035, 0.03), 0.036, vec3(d.x * 0.5, -1.0, 0.1), true);
            }
            let l = b.limb(root, ACCENT, &[(c + vec3(0.0, 0.18, -0.12), 0.045), (c + vec3(0.03, 0.26, -0.28), 0.028), (c + vec3(-0.02, 0.24, -0.46), 0.008)]);
            b.turn(l[0], X, 0.10, 0.2, 0.2, 1.0);
        }
        "Page" => {
            let root = b.bone(None, vec3(0.0, 0.0, 0.55));
            b.slide(root, Z, 0.04, 0.05, 0.0, 1.0);
            for s in [-1.0f32, 1.0] {
                let cover = b.bone(Some(root), vec3(0.0, 0.04, 0.55));
                b.turn(cover, Z, 0.12 * s, 0.26 * s, 0.0, 1.0);
                b.sheet(cover, MAIN, 2, 2, 0.014, &|i, j| vec3(s * 0.32 * i, 0.05 - 0.13 * i, 0.55 + (j - 0.5) * 0.54));
                for k in 0..4 {
                    let kf = k as f32;
                    b.sheet(cover, WHITE, 6, 2, 0.003, &|i, j| vec3(s * 0.29 * i, 0.01 - 0.12 * i - (0.018 + 0.015 * kf) * (i * PI).sin() - 0.012 * kf, 0.55 + (j - 0.5) * 0.49));
                    // its writing
                    b.sheet(cover, DARK, 6, 1, 0.001, &|i, j| { let i = 0.18 + i * 0.68; vec3(s * 0.29 * i, 0.003 - 0.12 * i - 0.063 * (i * PI).sin() - 0.036, 0.40 - 0.035 * kf + 0.008 * j) });
                    let p = vec3(s * (0.05 + 0.05 * kf), -0.085 - 0.012 * kf, 0.50 - 0.005 * kf);
                    b.horn(cover, BONE, p, p - Z * 0.02, p - Z * 0.06, 0.013);
                }
                for z in [0.26f32, -0.26] {
                    b.egg(cover, ACCENT, vec3(s * 0.31, -0.075, 0.55 + z), Vec3::splat(0.030), Quat::IDENTITY);
                }
                b.eye(cover, vec3(s * 0.13, -0.105, 0.64), 0.045, vec3(s * 0.2, -1.0, 0.0), true);
            }
            for k in 0..(st + 2).min(10) {
                let a = k as f32 * 2.4;
                let c = vec3(a.cos() * 0.46, a.sin() * 0.40, 0.42 + 0.05 * k as f32);
                let j = b.bone(Some(root), c);
                b.slide(j, Z, 0.05, 0.06, k as f32 * 0.21, 1.0);
                b.turn(j, X, 0.4, 0.5, k as f32 * 0.17, 1.0);
                b.sheet(j, if k % 3 == 0 { GLOW } else { PALE }, 2, 2, 0.002, &|i, q| c + vec3((i - 0.5) * 0.10, 0.0, (q - 0.5) * 0.14));
            }
        }
        "Glass" => {
            let c = vec3(0.0, 0.0, 0.55);
            let root = b.bone(None, c);
            b.slide(root, Z, 0.03, 0.04, 0.0, 1.0);
            b.turn(root, Z, 0.14, 0.10, 0.0, 1.0);
            b.grid(root, ACCENT, 8, 40, &|i, j| {
                let (v, u) = (i * TAU, -j * TAU);
                let r = 1.0 + 0.14 * v.cos();
                c + vec3(u.cos() * 0.26 * r, 0.035 * v.sin(), u.sin() * 0.40 * r)
            });
            for (f, y) in [(1.0f32, -0.012f32), (-1.0, 0.012)] {
                b.grid(root, if f > 0.0 { GLOW } else { DARK }, 4, 40, &|i, j| c + vec3((j * TAU).cos() * 0.25 * i, y, -(j * TAU * f).sin() * 0.385 * i));
            }
            for s in [-1.0f32, 1.0] {
                b.egg(root, BLACK, c + vec3(s * 0.08, -0.016, 0.08), vec3(0.030, 0.008, 0.050), Quat::from_rotation_y(s * 0.3));
            }
            b.egg(root, BLACK, c + vec3(0.0, -0.016, -0.09), vec3(0.075, 0.008, 0.024), Quat::IDENTITY);
            for k in 0..(4 + st).min(14) {
                let a = k as f32 * 2.4;
                let p = c + vec3(a.cos() * 0.45, a.sin() * 0.22, 0.32 * (a * 1.3).sin());
                let j = b.bone(Some(root), p);
                b.slide(j, Z, 0.05, 0.05, k as f32 * 0.19, 1.0);
                b.turn(j, Y, 0.5, 0.6, k as f32 * 0.13, 1.0);
                b.horn(j, PALE, p, p + vec3(0.02, 0.0, 0.05), p + vec3(0.01, 0.0, 0.12), 0.028);
                b.horn(j, PALE, p, p - Z * 0.03, p - Z * 0.06, 0.028);
            }
        }
        "Dream" => {
            // a sleeping cloud, a box of puzzles under it, stars round it
            let root = b.bone(None, vec3(0.0, 0.0, 0.55));
            b.slide(root, Z, 0.04, 0.05, 0.0, 1.0);
            for k in 0..9 {
                let a = k as f32 * 2.4;
                let q = 0.075 * (k as f32).sqrt();
                b.ball(root, if k % 3 == 0 { PALE } else { MAIN }, vec3(a.cos() * q * 1.3, a.sin() * q, 0.60 + 0.03 * (k % 3) as f32), 0.13);
            }
            for s in [-1.0f32, 1.0] {
                // eyes shut
                b.grid(root, BLACK, 4, 10, &|i, j| {
                    let a = mix(0.3, PI - 0.3, j);
                    let v = i * TAU;
                    vec3(s * 0.085 + a.cos() * 0.042, -0.285 + 0.006 * v.sin(), 0.625 - a.sin() * 0.026 + 0.006 * v.cos())
                });
                let p = vec3(s * 0.15, 0.0, 0.75);
                b.horn(root, ACCENT, p, p + vec3(s * 0.12, 0.05, 0.03), p + vec3(s * 0.10, -0.03, -0.09), 0.040);
            }
            let cube = b.bone(Some(root), vec3(0.0, 0.0, 0.25));
            b.turn(cube, Z, 0.8, 1.0, 0.0, 1.0);
            b.slide(cube, Z, 0.03, 0.03, 0.5, 1.0);
            for k in 0..8usize {
                let o = vec3((k & 1) as f32 - 0.5, ((k >> 1) & 1) as f32 - 0.5, (k >> 2) as f32 - 0.5) * 0.115;
                let c = vec3(0.0, 0.0, 0.25) + o;
                b.boxy(cube, [ACCENT, MAIN, DARK, GLOW][k * 3 % 4], c - Vec3::splat(0.052), c + Vec3::splat(0.052));
            }
            for k in 0..3 + st {
                let a = k as f32 * 2.4;
                let c = vec3(a.cos() * 0.40, a.sin() * 0.34, 0.45 + 0.03 * k as f32);
                let j = b.bone(Some(root), c);
                b.slide(j, Z, 0.06, 0.06, k as f32 * 0.21, 1.0);
                for q in 0..5 {
                    let u = q as f32 / 5.0 * TAU + FRAC_PI_2;
                    let d = vec3(u.cos(), 0.0, u.sin());
                    b.horn(j, GLOW, c, c + d * 0.018, c + d * 0.042, 0.012);
                }
            }
        }
        _ => return ghost(b, w, true),
    }
    b.stride = 0.8;
    b.beat = (3.6, 1.4);
}
