//! Weapons and shields by number, each made from its parts: blades with bevels and fullers, guards, wrapped grips and
//! pommels; axe heads, maces, hammers; spears, halberds, tridents, glaives; staffs with crystals; bows with a quiver;
//! shields with painted fields, rims and bosses. Each stands grip at 0, its business end up (+Y), its flat facing +Z.
//! `carry` puts one on a body: at the belt in its sheath, on the back, on the arm or in the hand.

use std::f32::consts::{PI, TAU};

use glam::{Mat3, Vec2, Vec3, vec2, vec3};

use crate::garments::{Corner, Dummy, Garment, Metal, Pattern, Pick, Stuff, mix, smooth};

fn corner(p: Vec3, uv: Vec2) -> Corner {
    Corner { p, uv, bend: Vec::new() }
}

/// A turned part round +Y at `at`: (radius, height) from its foot up; `flat` squashes it front to back.
fn turned(g: &mut Garment, s: Stuff, at: Vec3, prof: &[(f32, f32)], cols: usize, flat: f32) {
    let mut run = 0.0;
    let along: Vec<f32> = prof.iter().enumerate().map(|(i, p)| { if i > 0 { run += vec2(p.0 - prof[i - 1].0, p.1 - prof[i - 1].1).length(); } run }).collect();
    g.sheet(s, prof.len(), cols, true, &|r, k| {
        let a = -(k as f32) / cols as f32 * TAU;
        corner(at + vec3(a.sin() * prof[r].0, prof[r].1, a.cos() * prof[r].0 * flat), vec2(a / TAU * 0.25, along[r]))
    });
}

fn tube(g: &mut Garment, s: Stuff, line: &[Vec3], r: &dyn Fn(f32) -> f32, flat: f32, cols: usize) {
    let n = line.len();
    let mut far = vec![0.0f32];
    for w in line.windows(2) {
        far.push(far[far.len() - 1] + w[0].distance(w[1]));
    }
    let whole = far[n - 1].max(1e-4);
    g.sheet(s, n, cols, true, &|i, k| {
        let way = (line[(i + 1).min(n - 1)] - line[i.saturating_sub(1)]).normalize_or(Vec3::Y);
        let side = way.cross(Vec3::Z).normalize_or(Vec3::X);
        let up = side.cross(way);
        let a = k as f32 / cols as f32 * TAU;
        let q = r(far[i] / whole);
        corner(line[i] + side * a.cos() * q + up * a.sin() * q * flat, vec2(k as f32 / cols as f32 * 0.1, far[i]))
    });
}

fn ball(g: &mut Garment, s: Stuff, c: Vec3, r: Vec3) {
    g.sheet(s, 9, 14, true, &|row, k| {
        let (v, u) = (row as f32 / 8.0 * PI, k as f32 / 14.0 * TAU);
        corner(c + vec3(v.sin() * u.sin(), v.cos(), v.sin() * u.cos()) * r, vec2(u * 0.02, v * 0.02))
    });
}

/// A cut stone: long points up and down, flat faces.
fn gem(g: &mut Garment, s: Stuff, c: Vec3, r: Vec3, sides: usize) {
    let rows = [(0.0f32, 1.0f32), (0.62, 0.52), (1.0, 0.10), (0.80, -0.30), (0.0, -1.0)];
    for w in rows.windows(2) {
        for k in 0..sides {
            let at = |(q, y): (f32, f32), k: usize| { let a = k as f32 / sides as f32 * TAU; c + vec3(a.sin() * q, y, a.cos() * q) * r };
            let v = [at(w[0], k), at(w[0], k + 1), at(w[1], k), at(w[1], k + 1)];
            let uv = vec2(k as f32 * 0.09, w[0].1 * 0.07);
            g.add(s, v.map(|p| corner(p, uv)).to_vec(), vec![[0, 2, 1], [1, 2, 3]]);
        }
    }
}

/// A flat head cut to an outline round `mid`, thick in the middle and thin at its edges (`edge`, how far in the bevel goes).
fn head(g: &mut Garment, s: Stuff, rim: Stuff, outline: &[Vec2], mid: Vec2, thick: f32, edge: f32) {
    let n = outline.len();
    for face in [1.0f32, -1.0] {
        g.sheet(s, 4, n, true, &|r, k| {
            let k = if face > 0.0 { k % n } else { (n - k % n) % n };
            let o = outline[k] - mid;
            let l = o.length().max(1e-4);
            let q = match r { 0 => 0.0, 1 => ((l - edge * 1.6) / l).max(0.2), 2 => ((l - edge) / l).max(0.3), _ => 1.0 };
            let z = match r { 0 | 1 => thick, 2 => thick * 0.86, _ => 0.0008 };
            let p = mid + o * q;
            corner(vec3(p.x, p.y, z * face), vec2(p.x, p.y + if r == 3 { 0.03 } else { 0.0 }))
        });
    }
    let _ = rim;
}

// ---------------------------------------------------------------------------------------------------- blades

#[derive(Clone, Copy, Debug)]
struct Blade {
    long: f32,
    wide: f32,
    /// 0 straight, 1 leaf-shaped, 2 broad to the point, 3 wavy, 4 widening to a hook (falchion).
    shape: u32,
    /// How far its point bends back (metres).
    curve: f32,
    fuller: bool,
    /// Sharp on one side only.
    single: bool,
    point: f32,
}

fn blade(g: &mut Garment, s: Stuff, inlay: Option<Stuff>, b: &Blade, y0: f32, grow: f32) {
    let rows = 26;
    let spine = |t: f32| vec3(-b.curve * t * t, y0 + b.long * t, 0.0);
    let half = |t: f32| -> (f32, f32) {
        // (front edge, back edge) from the spine line
        let tip = if t > 1.0 - b.point { ((1.0 - t) / b.point).clamp(0.0, 1.0).powf(0.72) } else { 1.0 };
        let w = b.wide * match b.shape {
            1 => mix(0.78, 1.18, (t * PI * 0.92).sin().powi(2)),
            2 => mix(1.05, 0.92, t),
            3 => mix(1.0, 0.72, t) + 0.16 * (t * 30.0).sin(),
            4 => mix(0.72, 1.35, smooth(0.25, 0.85, t)),
            _ => mix(1.0, 0.70, t),
        };
        if b.single { (w * tip, w * 0.72 * mix(1.0, tip, 0.35) * if t > 0.995 { 0.0 } else { 1.0 }) } else { (w * tip, w * tip) }
    };
    let th = (b.wide * 0.20).clamp(0.0022, 0.0060) + grow;
    // across: the edge, where the bevel starts, the fuller's lip and its floor, and back again
    let across: &[(f32, f32)] = if b.fuller { &[(1.0, 0.0), (0.62, 0.92), (0.26, 1.0), (0.14, 0.45), (0.0, 0.36)] } else { &[(1.0, 0.0), (0.66, 0.74), (0.34, 0.90), (0.12, 1.0), (0.0, 1.0)] };
    let m = across.len();
    for face in [1.0f32, -1.0] {
        // (shaded flat by face, as a painted blade is: each strip has its own corners)
        for side in [1.0f32, -1.0] {
            for i in 0..m - 1 {
                g.sheet(s, rows, 2, false, &|r, k| {
                    let t = r as f32 / (rows - 1) as f32;
                    let first = (k == 0) == (face * side > 0.0);
                    let (x, z) = across[if first { i } else { i + 1 }];
                    let (f, bk) = half(t);
                    let w = if side > 0.0 { f } else { bk } + grow;
                    let end = if b.fuller { smooth(0.80, 0.62, t) } else { 1.0 };
                    let z = if i >= 2 { mix(1.0, z, end) } else { z };
                    let blunt = b.single && side < 0.0;
                    let z = if blunt { z.max(0.62) } else { z };
                    let thin = mix(1.0, 0.55, t);
                    let p = spine(t) + vec3(side * x * w, 0.0, face * z * th * thin);
                    // the edge catches the light, the flat is darker
                    let shine = [0.02, 0.11, 0.20, 0.30, 0.34][i.min(4)];
                    corner(p, vec2(shine + side * 0.02, t * b.long * 0.5 + if i == 0 { 0.07 } else { 0.0 }))
                });
            }
        }
    }
    if let Some(gold) = inlay {
        for face in [1.0f32, -1.0] {
            let line: Vec<Vec3> = (0..18).map(|k| { let t = mix(0.03, 0.52, k as f32 / 17.0); spine(t) + vec3(0.18 * b.wide * (k as f32 * 1.35).sin(), 0.0, face * th * mix(1.0, 0.55, t) * if b.fuller { 0.55 } else { 1.0 }) }).collect();
            tube(g, gold, &line, &|t| 0.0013 * (1.0 - t * 0.5), 0.6, 5);
        }
    }
}

fn grip(g: &mut Garment, wrap: Stuff, wire: Stuff, y0: f32, y1: f32, r: f32) {
    turned(g, wrap, Vec3::ZERO, &[(r * 0.92, y0), (r * 1.06, mix(y0, y1, 0.35)), (r, mix(y0, y1, 0.7)), (r * 0.90, y1)], 12, 0.78);
    // cord wound round it
    let turns = ((y1 - y0) / 0.017).max(3.0);
    let n = (turns * 9.0) as usize;
    let line: Vec<Vec3> = (0..=n).map(|k| { let t = k as f32 / n as f32; let a = t * turns * TAU; let q = r * mix(0.98, 1.05, (t * PI).sin()); vec3(a.cos() * q, mix(y0, y1, t), a.sin() * q * 0.80) }).collect();
    tube(g, wire, &line, &|_| 0.0017, 1.0, 4);
}

/// The same on a haft that isn't straight: `way` is where the haft's middle is at a height.
fn grip_on(g: &mut Garment, wrap: Stuff, wire: Stuff, y0: f32, y1: f32, r: f32, way: &dyn Fn(f32) -> Vec3) {
    // (in short lengths, so it follows the bend)
    let n = ((y1 - y0) / 0.03).ceil() as usize;
    let mut one = Garment::default();
    let rows: Vec<(f32, f32)> = (0..=n).map(|k| (r, mix(y0, y1, k as f32 / n as f32))).collect();
    turned(&mut one, wrap, Vec3::ZERO, &rows, 12, 0.9);
    let turns = ((y1 - y0) / 0.017).max(3.0);
    let m = (turns * 9.0) as usize;
    let line: Vec<Vec3> = (0..=m).map(|k| { let t = k as f32 / m as f32; let a = t * turns * TAU; vec3(a.cos() * r, mix(y0, y1, t), a.sin() * r * 0.92) }).collect();
    tube(&mut one, wire, &line, &|_| 0.0017, 1.0, 4);
    g.join(one, &|p| p + way(p.y) * vec3(1.0, 0.0, 1.0));
}

/// Where a line of points is at a height.
fn at_height(line: &[Vec3], y: f32) -> Vec3 {
    let i = line.partition_point(|p| p.y < y).clamp(1, line.len() - 1);
    line[i - 1].lerp(line[i], ((y - line[i - 1].y) / (line[i].y - line[i - 1].y)).clamp(0.0, 1.0))
}

fn guard(g: &mut Garment, style: u32, s: Stuff, jewel: Stuff, wide: f32, y: f32) {
    match style {
        // straight, ending in knobs
        0 => {
            for sd in [-1.0f32, 1.0] {
                tube(g, s, &[vec3(0.0, y, 0.0), vec3(sd * wide * 0.5, y, 0.0), vec3(sd * wide, y, 0.0)], &|t| mix(0.0095, 0.0062, t), 0.9, 10);
                ball(g, s, vec3(sd * wide, y, 0.0), Vec3::splat(0.0105));
            }
        }
        // swept toward the point, or toward the hand
        1 | 2 => {
            let up = if style == 1 { 0.045 } else { -0.030 };
            for sd in [-1.0f32, 1.0] {
                let line: Vec<Vec3> = (0..10).map(|k| { let t = k as f32 / 9.0; vec3(sd * wide * 1.05 * t, y + up * t.powf(1.8), 0.0) }).collect();
                tube(g, s, &line, &|t| mix(0.0105, 0.0030, t.powf(1.3)), 0.85, 10);
            }
        }
        // a round plate
        3 => turned(g, s, vec3(0.0, y, 0.0), &[(0.010, -0.005), (0.036, -0.0045), (0.042, -0.001), (0.042, 0.002), (0.036, 0.005), (0.010, 0.0055)], 24, 0.90),
        // a basket round the hand
        4 => {
            for a0 in [0.0f32, 0.75, -0.75, 1.5] {
                let line: Vec<Vec3> = (0..14).map(|k| { let t = k as f32 / 13.0; let out = 0.052 * (t * PI).sin().powf(0.7); vec3(out * a0.cos(), y - 0.115 * t, out * a0.sin()) }).collect();
                tube(g, s, &line, &|_| 0.0036, 1.0, 7);
            }
            tube(g, s, &[vec3(-wide * 0.8, y, 0.0), vec3(0.0, y, 0.0), vec3(wide * 0.8, y, 0.0)], &|_| 0.0060, 1.0, 8);
        }
        // wings either side
        _ => {
            for sd in [-1.0f32, 1.0] {
                for k in 0..3 {
                    let f = k as f32;
                    let pts: Vec<Vec2> = (0..12).map(|i| { let a = i as f32 / 12.0 * TAU; let q = vec2(a.cos() * wide * (0.50 - f * 0.09), a.sin() * 0.011); let r = 0.30 + f * 0.34; vec2(q.x * r.cos() - q.y * r.sin(), q.x * r.sin() + q.y * r.cos()) + vec2(wide * (0.48 - f * 0.09) * r.cos(), wide * (0.48 - f * 0.09) * r.sin()) }).map(|p| vec2(p.x * sd, y + p.y)).collect();
                    let mid = pts.iter().copied().sum::<Vec2>() / 12.0;
                    let pts = if sd > 0.0 { pts } else { pts.into_iter().rev().collect() };
                    head(g, s, s, &pts, mid, 0.0055 - f * 0.0012, 0.004);
                }
            }
        }
    }
    ball(g, jewel, vec3(0.0, y, 0.0085), vec3(0.0085, 0.0095, 0.0060));
    ball(g, jewel, vec3(0.0, y, -0.0085), vec3(0.0085, 0.0095, 0.0060));
}

fn pommel(g: &mut Garment, style: u32, s: Stuff, jewel: Stuff, y: f32) {
    match style {
        0 => ball(g, s, vec3(0.0, y - 0.013, 0.0), vec3(0.019, 0.018, 0.016)),
        1 => {
            // a wheel, a stone in its middle
            let pts: Vec<Vec2> = (0..24).map(|k| { let a = k as f32 / 24.0 * TAU; vec2(a.cos() * 0.023, y - 0.020 + a.sin() * 0.023) }).collect();
            head(g, s, s, &pts, vec2(0.0, y - 0.020), 0.0100, 0.006);
            for f in [1.0f32, -1.0] {
                ball(g, jewel, vec3(0.0, y - 0.020, f * 0.0100), vec3(0.010, 0.010, 0.004));
            }
        }
        2 => {
            turned(g, s, vec3(0.0, y, 0.0), &[(0.0, -0.034), (0.010, -0.028), (0.018, -0.014), (0.012, -0.003), (0.010, 0.0)], 8, 0.9);
        }
        _ => {
            turned(g, s, vec3(0.0, y, 0.0), &[(0.008, -0.014), (0.015, -0.010), (0.013, 0.0)], 12, 0.9);
            gem(g, jewel, vec3(0.0, y - 0.032, 0.0), vec3(0.015, 0.024, 0.015), 6);
        }
    }
}

// ---------------------------------------------------------------------------------------------------- all of them

/// The kinds weapons come in, and how each is carried.
pub const KINDS: &[(&str, Carry)] = &[
    ("swords", Carry::Hip), ("sabres", Carry::Hip), ("daggers", Carry::Hip), ("rapiers", Carry::Hip), ("greatswords", Carry::Back),
    ("axes", Carry::Hip), ("greataxes", Carry::Back), ("maces", Carry::Hip), ("hammers", Carry::Back),
    ("spears", Carry::Hand), ("halberds", Carry::Hand), ("tridents", Carry::Hand), ("glaives", Carry::Hand), ("staffs", Carry::Hand),
    ("bows", Carry::Back), ("shields", Carry::Arm),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Carry {
    Hip,
    Back,
    Hand,
    /// On the left forearm.
    Arm,
}

pub(crate) fn numbered(name: &str) -> Option<(&'static str, Carry, u32)> {
    let at = name.find(|c: char| c.is_ascii_digit())?;
    let n = name[at..].parse().ok()?;
    KINDS.iter().find(|k| k.0 == &name[..at]).map(|k| (k.0, k.1, n))
}

const GEMS: &[Stuff] = &[Stuff::Gem(0), Stuff::Gem(1), Stuff::Gem(2), Stuff::Gem(3), Stuff::Gem(4)];

/// How fine a weapon's made (0 to 1): under 0.35 plain iron, over 0.80 a treasure's metal.
pub fn fineness(name: &str) -> f32 {
    numbered(name).map_or(0.0, |(kind, _, n)| Pick::new(kind, n).unit())
}

/// A weapon by its name ("swords12"). `sheathed`: in its scabbard, for one that has one.
pub fn weapon(name: &str, sheathed: bool) -> Garment {
    let mut g = Garment::default();
    let Some((kind, _, n)) = numbered(name) else { return g };
    let mut q = Pick::new(kind, n);
    let fine = q.unit();
    // plain iron for most, better steel for some, a few treasures
    let metal = if fine < 0.35 { Metal::Iron } else if fine < 0.80 { Metal::Steel } else { q.of(&[Metal::Moon, Metal::Black, Metal::Blued, Metal::Gold]) };
    let steel = Stuff::Plate(metal, false);
    let mount = if fine < 0.35 { Stuff::Plate(Metal::Iron, false) } else { q.of(&[Stuff::Gold, Stuff::Gold, Stuff::Plate(Metal::Steel, false), Stuff::Plate(Metal::Bronze, false)]) };
    let jewel = if fine < 0.35 { mount } else { q.of(GEMS) };
    let wrap = q.of(&[Stuff::Leather, Stuff::Leather, Stuff::Second(Pattern::Plain)]);
    let wire = if fine > 0.6 { Stuff::Gold } else { Stuff::Leather };
    let wood = Stuff::Wood;
    match kind {
        "swords" | "sabres" | "daggers" | "rapiers" | "greatswords" => {
            let hand = match kind { "greatswords" => 0.27, "daggers" => 0.095, _ => q.from(0.105, 0.150) };
            let b = match kind {
                "swords" => Blade { long: q.from(0.62, 0.86), wide: q.from(0.020, 0.031), shape: q.of(&[0, 0, 1, 2, 3]), curve: 0.0, fuller: q.maybe(0.6), single: false, point: q.from(0.12, 0.28) },
                "sabres" => Blade { long: q.from(0.62, 0.82), wide: q.from(0.016, 0.026), shape: q.of(&[0, 2, 4]), curve: q.from(0.06, 0.20), fuller: q.maybe(0.4), single: true, point: q.from(0.10, 0.22) },
                "daggers" => Blade { long: q.from(0.18, 0.30), wide: q.from(0.012, 0.021), shape: q.of(&[0, 1, 3]), curve: q.of(&[0.0, 0.0, 0.03]), fuller: q.maybe(0.4), single: q.maybe(0.3), point: 0.35 },
                "rapiers" => Blade { long: q.from(0.86, 0.98), wide: q.from(0.0085, 0.012), shape: 0, curve: 0.0, fuller: false, single: false, point: 0.10 },
                _ => Blade { long: q.from(1.02, 1.28), wide: q.from(0.034, 0.055), shape: q.of(&[0, 2, 3, 4]), curve: q.of(&[0.0, 0.0, 0.10]), fuller: q.maybe(0.7), single: false, point: q.from(0.10, 0.20) },
            };
            let b = Blade { single: b.single || b.shape == 4, ..b };
            let style = match kind { "rapiers" => 4, "sabres" => q.of(&[3, 4, 1]), "daggers" => q.of(&[0, 1, 3]), _ => q.of(&[0, 0, 1, 2, 3, 5]) };
            let y0 = hand * 0.5;
            if sheathed && kind != "greatswords" {
                // the scabbard: the blade's own shape, leather, with mounts at its mouth and point
                let sc = Blade { shape: if b.shape == 3 { 0 } else { b.shape }, fuller: false, point: b.point.min(0.14), ..b };
                blade(&mut g, q.of(&[Stuff::Leather, Stuff::Main(Pattern::Plain), Stuff::Second(Pattern::Plain)]), None, &Blade { single: false, ..sc }, y0 + 0.012, 0.0062);
                for (a, z) in [(0.0f32, 0.055f32), (0.30, 0.018), (0.93, 0.075)] {
                    let part = |t: f32| vec3(-b.curve * t * t, y0 + 0.012 + b.long * t, 0.0);
                    let w = b.wide + 0.0095;
                    let line: Vec<Vec3> = (0..5).map(|k| part(a + k as f32 / 4.0 * z / b.long)).collect();
                    tube(&mut g, mount, &line, &|t| w * if a > 0.9 { mix(0.86, 0.34, t) } else { 1.0 }, 0.42, 16);
                }
            } else {
                blade(&mut g, steel, (fine > 0.7).then_some(Stuff::Gold), &b, y0 + 0.004, 0.0);
            }
            guard(&mut g, style, mount, jewel, match kind { "daggers" => 0.045, "greatswords" => 0.15, _ => q.from(0.075, 0.115) }, y0);
            grip(&mut g, wrap, wire, -hand * 0.5, y0 - 0.004, if kind == "greatswords" { 0.0165 } else { 0.0140 });
            pommel(&mut g, q.of(&[0, 1, 2, 3]), mount, jewel, -hand * 0.5);
        }
        "axes" | "greataxes" => {
            let big = kind == "greataxes";
            let (lo, hi) = if big { (-0.62, 0.66) } else { (-0.16, 0.40) };
            let bow = q.from(0.0, 0.03);
            let line: Vec<Vec3> = (0..12).map(|k| { let t = k as f32 / 11.0; vec3(bow * (t * TAU).sin(), mix(lo, hi, t), 0.0) }).collect();
            tube(&mut g, wood, &line, &|t| if big { 0.0165 } else { mix(0.0155, 0.0125, t) }, 0.85, 10);
            let size = if big { q.from(1.45, 1.95) } else { q.from(0.85, 1.15) };
            let (y, beard, horn) = (hi - 0.075 * size, q.from(0.0, 0.075), q.from(0.0, 0.045));
            // the bit: from the eye out to a curved edge
            let bit = |sd: f32| -> Vec<Vec2> {
                let mut p = Vec::new();
                let reach = 0.105 * size;
                let (top, low) = (0.058 * size + horn, 0.058 * size + beard);
                for k in 0..=12 {
                    let t = k as f32 / 12.0;
                    let a = mix(1.0, -1.0, t);
                    p.push(vec2(reach + 0.028 * size * (1.0 - a * a), if a > 0.0 { a * top } else { a * low }));
                }
                for k in 1..=6 {
                    let t = k as f32 / 6.0;
                    p.push(vec2(mix(reach, 0.012, t), -mix(low, 0.026 * size, t.powf(0.45))));
                }
                for k in 0..6 {
                    let t = 1.0 - k as f32 / 6.0;
                    p.push(vec2(mix(reach, 0.012, t), mix(top, 0.026 * size, t.powf(0.45))));
                }
                let p: Vec<Vec2> = p.into_iter().rev().map(|v| vec2(v.x * sd, v.y + y)).collect();
                if sd > 0.0 { p } else { p.into_iter().rev().collect() }
            };
            let two = q.maybe(if big { 0.55 } else { 0.15 });
            for sd in if two { vec![1.0f32, -1.0] } else { vec![1.0] } {
                head(&mut g, steel, mount, &bit(sd), vec2(sd * 0.062 * size, y - beard * 0.2), 0.0085 * size.sqrt(), 0.020 * size);
            }
            if !two {
                // a spike or a hammer behind
                if q.maybe(0.6) {
                    turned_side(&mut g, steel, vec3(-0.012, y, 0.0), -1.0, &[(0.015 * size, 0.0), (0.012 * size, 0.02), (0.0, 0.085 * size)]);
                } else {
                    turned_side(&mut g, steel, vec3(-0.010, y, 0.0), -1.0, &[(0.013, 0.0), (0.013, 0.025), (0.021, 0.030), (0.021, 0.052), (0.0, 0.053)]);
                }
            }
            turned(&mut g, mount, vec3(0.0, y, 0.0), &[(0.020, -0.034 * size), (0.0225, -0.030 * size), (0.0225, 0.030 * size), (0.020, 0.034 * size)], 14, 0.95);
            turned(&mut g, mount, vec3(0.0, hi, 0.0), &[(0.017, -0.012), (0.017, 0.006), (0.010, 0.014), (0.0, 0.03)], 12, 0.95);
            grip_on(&mut g, wrap, wire, if big { -0.30 } else { lo + 0.02 }, if big { -0.02 } else { lo + 0.15 }, 0.0178, &|y| at_height(&line, y));
            turned(&mut g, mount, vec3(0.0, lo, 0.0), &[(0.0, -0.022), (0.015, -0.016), (0.0185, 0.0), (0.0165, 0.012)], 12, 0.9);
        }
        "maces" => {
            let (lo, hi) = (-0.14, q.from(0.32, 0.50));
            let big = q.from(0.85, 1.25);
            tube(&mut g, q.of(&[wood, steel, wood]), &[vec3(0.0, lo, 0.0), vec3(0.0, 0.1, 0.0), vec3(0.0, hi, 0.0)], &|_| 0.0125, 1.0, 10);
            let y = hi - 0.02;
            if q.maybe(0.5) {
                let flanges = q.of(&[5, 6, 7, 8]);
                let (wide, tall, lean) = (q.from(0.044, 0.068) * big, q.from(0.042, 0.064), q.from(-0.018, 0.020));
                turned(&mut g, mount, vec3(0.0, y, 0.0), &[(0.016, -0.055), (0.021, -0.05), (0.021, 0.05), (0.014, 0.060), (0.0, 0.082)], 14, 1.0);
                for k in 0..flanges {
                    let a = k as f32 / flanges as f32 * TAU;
                    let turn = Mat3::from_rotation_y(a);
                    let pts = [vec2(0.016, -tall), vec2(wide * 0.68, -tall * 0.68), vec2(wide, lean), vec2(wide * 0.68, tall * 0.68), vec2(0.016, tall)];
                    let mut one = Garment::default();
                    head(&mut one, steel, steel, &pts, vec2(0.030, 0.0), 0.0042, 0.008);
                    g.join(one, &|p| turn * p + vec3(0.0, y, 0.0));
                }
            } else {
                let (r, n, long) = (0.044 * big, q.of(&[12usize, 16, 20, 26]), q.from(0.018, 0.044));
                ball(&mut g, steel, vec3(0.0, y + 0.015, 0.0), Vec3::splat(r));
                for k in 0..n {
                    let f = (k as f32 + 0.5) / n as f32;
                    let (v, u) = ((1.0 - 2.0 * f).acos(), k as f32 * 2.399_963);
                    let way = vec3(v.sin() * u.sin(), v.cos(), v.sin() * u.cos());
                    spike(&mut g, mount, vec3(0.0, y + 0.015, 0.0) + way * r * 0.92, way, 0.0085, long);
                }
            }
            grip(&mut g, wrap, wire, lo + 0.01, lo + 0.15, 0.0155);
            pommel(&mut g, q.of(&[0, 2, 3]), mount, jewel, lo);
        }
        "hammers" => {
            let (lo, hi) = (-0.60, 0.60);
            tube(&mut g, wood, &[vec3(0.0, lo, 0.0), vec3(0.0, 0.0, 0.0), vec3(0.0, hi, 0.0)], &|_| 0.0170, 1.0, 10);
            let (w, r) = (q.from(0.10, 0.16), q.from(0.042, 0.062));
            for sd in [-1.0f32, 1.0] {
                if sd < 0.0 && q.maybe(0.4) {
                    turned_side(&mut g, steel, vec3(-0.02, hi - 0.03, 0.0), -1.0, &[(r * 0.72, 0.0), (r * 0.55, 0.05), (r * 0.25, 0.12), (0.0, 0.19)]);
                } else {
                    turned_side(&mut g, steel, vec3(0.0, hi - 0.03, 0.0), sd, &[(r * 0.74, 0.0), (r * 0.74, w * 0.62), (r, w * 0.70), (r, w * 0.96), (r * 0.86, w), (0.0, w + 0.004)]);
                    turned_side(&mut g, mount, vec3(0.0, hi - 0.03, 0.0), sd, &[(r * 0.78, w * 0.30), (r * 0.84, w * 0.33), (r * 0.84, w * 0.42), (r * 0.78, w * 0.45)]);
                }
            }
            turned(&mut g, mount, vec3(0.0, hi - 0.03, 0.0), &[(0.024, -r * 0.95), (r * 0.62, -r * 0.82), (r * 0.62, r * 0.82), (0.022, r), (0.0, r + 0.05)], 8, 1.0);
            grip_on(&mut g, wrap, wire, -0.32, 0.0, 0.0195, &|_| Vec3::ZERO);
            pommel(&mut g, q.of(&[0, 2]), mount, jewel, lo);
        }
        "spears" | "halberds" | "tridents" | "glaives" => {
            let (lo, hi) = (-0.98, q.from(0.88, 1.10));
            tube(&mut g, wood, &[vec3(0.0, lo, 0.0), vec3(0.0, 0.0, 0.0), vec3(0.0, hi, 0.0)], &|_| 0.0145, 1.0, 10);
            turned(&mut g, mount, vec3(0.0, lo, 0.0), &[(0.0, -0.07), (0.010, -0.03), (0.0165, 0.0), (0.0165, 0.05)], 10, 1.0);
            turned(&mut g, mount, vec3(0.0, hi, 0.0), &[(0.0165, -0.10), (0.0190, -0.095), (0.0165, -0.03), (0.0205, -0.01), (0.014, 0.012)], 12, 1.0);
            match kind {
                "spears" => {
                    let b = Blade { long: q.from(0.20, 0.36), wide: q.from(0.020, 0.036), shape: q.of(&[1, 1, 0, 3]), curve: 0.0, fuller: q.maybe(0.5), single: false, point: 0.42 };
                    blade(&mut g, steel, (fine > 0.7).then_some(Stuff::Gold), &b, hi, 0.0);
                    if q.maybe(0.4) {
                        for sd in [-1.0f32, 1.0] {
                            let line: Vec<Vec3> = (0..8).map(|k| { let t = k as f32 / 7.0; vec3(sd * 0.085 * t, hi + 0.004 + 0.045 * t * t, 0.0) }).collect();
                            tube(&mut g, mount, &line, &|t| mix(0.0085, 0.0015, t), 0.6, 8);
                        }
                    }
                }
                "glaives" => blade(&mut g, steel, (fine > 0.6).then_some(Stuff::Gold), &Blade { long: q.from(0.40, 0.58), wide: q.from(0.026, 0.040), shape: 4, curve: q.from(0.03, 0.10), fuller: false, single: true, point: 0.22 }, hi, 0.0),
                "tridents" => {
                    for sd in [-1.0f32, 0.0, 1.0] {
                        let long = if sd == 0.0 { 0.30 } else { 0.23 };
                        if sd != 0.0 {
                            let line: Vec<Vec3> = (0..10).map(|k| { let a = k as f32 / 9.0 * PI * 0.5; vec3(sd * 0.075 * a.sin(), hi + 0.065 * (1.0 - a.cos()), 0.0) }).collect();
                            tube(&mut g, steel, &line, &|_| 0.0078, 1.0, 8);
                        }
                        let mut one = Garment::default();
                        blade(&mut one, steel, None, &Blade { long, wide: 0.0125, shape: 1, curve: 0.0, fuller: false, single: false, point: 0.4 }, 0.0, 0.0);
                        g.join(one, &|p| p + vec3(sd * 0.075, hi + if sd == 0.0 { 0.0 } else { 0.062 }, 0.0));
                    }
                }
                _ => {
                    blade(&mut g, steel, None, &Blade { long: 0.26, wide: 0.0145, shape: 0, curve: 0.0, fuller: false, single: false, point: 0.5 }, hi, 0.0);
                    let size = q.from(1.3, 1.75);
                    let (reach, y) = (0.115 * size, hi - 0.06);
                    let dip = q.from(-0.030, 0.035);
                    let mut p: Vec<Vec2> = (0..=12).map(|k| { let a = mix(-1.0, 1.0, k as f32 / 12.0); vec2(reach + dip * (1.0 - a * a), a * 0.078 * size) }).collect();
                    p.extend([vec2(0.05 * size, 0.040 * size), vec2(0.012, 0.030 * size), vec2(0.012, -0.030 * size), vec2(0.05 * size, -0.040 * size)]);
                    let p: Vec<Vec2> = p.into_iter().map(|v| v + vec2(0.0, y)).collect();
                    head(&mut g, steel, mount, &p, vec2(0.055 * size, y), 0.0080, 0.022);
                    turned_side(&mut g, steel, vec3(-0.010, y, 0.0), -1.0, &[(0.018, 0.0), (0.013, 0.05), (0.0, 0.15)]);
                }
            }
            // a tassel or a pennant under the head
            match q.of(&[0, 0, 1, 2]) {
                1 => {
                    for k in 0..12 {
                        let a = k as f32 / 12.0 * TAU;
                        let line: Vec<Vec3> = (0..6).map(|i| { let t = i as f32 / 5.0; vec3(a.cos() * (0.018 + 0.030 * (t * 2.0).sin()), hi - 0.10 - 0.15 * t, a.sin() * (0.018 + 0.030 * (t * 2.0).sin())) }).collect();
                        tube(&mut g, Stuff::Main(Pattern::Plain), &line, &|t| 0.0058 * (1.0 - t * 0.6), 1.0, 5);
                    }
                }
                2 => {
                    let y = hi - 0.13;
                    g.sheet(Stuff::Main(Pattern::Plain), 7, 12, false, &|r, k| {
                        let (v, u) = (r as f32 / 6.0, k as f32 / 11.0);
                        let tall = 0.115 * (1.0 - u * 0.35);
                        // (forked: its middle cut back)
                        let out = u * (0.27 - 0.10 * (1.0 - (v * 2.0 - 1.0).abs()) * u);
                        corner(vec3(-0.014 - out, y - 0.02 * u - (v + u * 0.17) * tall, 0.026 * (u * 7.0 + v).sin() * u), vec2(out, -v * 0.12))
                    });
                }
                _ => {}
            }
            grip_on(&mut g, wrap, wire, -0.16, 0.16, 0.0175, &|_| Vec3::ZERO);
        }
        "staffs" => {
            let hi = q.from(0.70, 0.90);
            let lo = -0.98;
            let gnarl = q.of(&[0.0, 0.0, 0.014, 0.022]);
            let line: Vec<Vec3> = (0..26).map(|k| { let t = k as f32 / 25.0; vec3((t * 17.0).sin() * gnarl, mix(lo, hi, t), (t * 13.0 + 1.0).sin() * gnarl) }).collect();
            tube(&mut g, wood, &line, &|t| mix(0.0125, 0.0185, t) + gnarl * 0.12 * (t * 60.0).sin(), 1.0, 10);
            turned(&mut g, mount, vec3(line[0].x, lo, line[0].z), &[(0.0, -0.03), (0.013, -0.02), (0.017, 0.0), (0.017, 0.05)], 10, 1.0);
            let end = line[25];
            let stone = q.of(GEMS);
            turned(&mut g, mount, end, &[(0.021, -0.07), (0.024, -0.06), (0.020, -0.01), (0.029, 0.005), (0.018, 0.022)], 14, 1.0);
            let c = end + Vec3::Y * 0.12;
            match q.of(&[0, 1, 2, 3, 4]) {
                0 => {
                    // claws holding a long crystal
                    gem(&mut g, stone, c + Vec3::Y * 0.02, vec3(0.038, 0.105, 0.038), 6);
                    for k in 0..4 {
                        let a = k as f32 / 4.0 * TAU + 0.4;
                        let l: Vec<Vec3> = (0..9).map(|i| { let t = i as f32 / 8.0; end + vec3(a.cos(), 0.0, a.sin()) * (0.052 * (t * PI * 0.80).sin() + 0.012) + Vec3::Y * (0.01 + 0.155 * t) }).collect();
                        tube(&mut g, mount, &l, &|t| mix(0.0085, 0.0028, t), 1.0, 7);
                    }
                }
                1 => {
                    // a crescent round a globe
                    let l: Vec<Vec3> = (0..22).map(|i| { let a = mix(-0.35, PI * 2.0 - 1.75, i as f32 / 21.0) - 0.6; c + vec3(a.cos() * 0.092, a.sin() * 0.092 - 0.0, 0.0) }).collect();
                    tube(&mut g, mount, &l, &|t| 0.0135 * (t * PI).sin().max(0.12), 0.6, 9);
                    ball(&mut g, stone, c, Vec3::splat(0.040));
                    tube(&mut g, mount, &[end + Vec3::Y * 0.01, end + Vec3::Y * 0.05, c - Vec3::Y * 0.036], &|t| mix(0.014, 0.008, t), 1.0, 8);
                }
                2 => {
                    // a ring with rays
                    let l: Vec<Vec3> = (0..=30).map(|i| { let a = i as f32 / 30.0 * TAU - PI * 0.5; c + vec3(a.cos() * 0.078, a.sin() * 0.078 - 0.01, 0.0) }).collect();
                    tube(&mut g, mount, &l, &|_| 0.0078, 1.0, 8);
                    gem(&mut g, stone, c - Vec3::Y * 0.01, vec3(0.028, 0.048, 0.022), 6);
                    for k in 0..8 {
                        let a = k as f32 / 8.0 * TAU;
                        let w = vec3(a.cos(), a.sin(), 0.0);
                        spike(&mut g, mount, c - Vec3::Y * 0.01 + w * 0.080, w, 0.0090, if k % 2 == 0 { 0.055 } else { 0.034 });
                    }
                }
                3 => {
                    // the wood itself curling round a stone
                    let l: Vec<Vec3> = (0..40).map(|i| { let t = i as f32 / 39.0; let a = -PI * 0.5 + t * TAU * 1.35; let r = mix(0.092, 0.046, t); c + vec3(a.cos() * r + 0.02 * (1.0 - t), a.sin() * r, 0.004 * (t * 9.0).sin()) }).collect();
                    tube(&mut g, wood, &l, &|t| mix(0.0175, 0.0065, t), 1.0, 9);
                    gem(&mut g, stone, c, vec3(0.022, 0.034, 0.022), 8);
                }
                _ => {
                    // a globe caged in gold, close on its mount
                    let c = end + Vec3::Y * 0.072;
                    ball(&mut g, stone, c, Vec3::splat(0.046));
                    for k in 0..6 {
                        let a = k as f32 / 6.0 * TAU;
                        let l: Vec<Vec3> = (0..12).map(|i| { let t = i as f32 / 11.0 * PI; c + vec3(a.cos() * t.sin(), -t.cos(), a.sin() * t.sin()) * 0.056 }).collect();
                        tube(&mut g, mount, &l, &|_| 0.0036, 1.0, 6);
                    }
                    spike(&mut g, mount, c + Vec3::Y * 0.052, Vec3::Y, 0.012, 0.06);
                }
            }
            grip_on(&mut g, wrap, wire, -0.10, 0.12, 0.0190, &|y| at_height(&line, y));
        }
        "bows" => {
            let (half, bend, tip) = (q.from(0.52, 0.72), q.from(0.13, 0.20), q.from(0.03, 0.085));
            // (its belly toward +X, its string on the far side)
            let line: Vec<Vec3> = (0..41).map(|k| { let t = k as f32 / 40.0 * 2.0 - 1.0; let a = t.abs(); vec3(bend * (1.0 - a.powf(1.8)) - tip * 0.0 + tip * smooth(0.82, 1.0, a), t * half, 0.0) }).collect();
            tube(&mut g, wood, &line, &|t| { let a = (t * 2.0 - 1.0).abs(); mix(0.0165, 0.0062, a.powf(0.8)) }, 1.35, 10);
            for t in [0.10f32, 0.30, 0.70, 0.90] {
                let i = (t * 40.0) as usize;
                tube(&mut g, mount, &line[i - 1..=i + 1], &|_| mix(0.0185, 0.0105, (t * 2.0 - 1.0).abs()), 1.3, 10);
            }
            tube(&mut g, wrap, &line[18..=22], &|_| 0.0205, 1.3, 12);
            tube(&mut g, Stuff::Linen, &[line[0], line[0].lerp(line[40], 0.5), line[40]], &|_| 0.0018, 1.0, 5);
            // the quiver beside it, full of arrows
            let c = vec3(-0.14, 0.02, 0.055);
            turned(&mut g, Stuff::Leather, c, &[(0.0, -0.30), (0.036, -0.30), (0.044, -0.28), (0.050, 0.18), (0.053, 0.20), (0.048, 0.205), (0.045, 0.16)], 18, 0.75);
            for (y, r) in [(-0.27f32, 0.0465f32), (0.17, 0.0530)] {
                turned(&mut g, mount, c + Vec3::Y * y, &[(r, -0.012), (r + 0.003, -0.008), (r + 0.003, 0.008), (r, 0.012)], 18, 0.75);
            }
            for k in 0..7 {
                let a = k as f32 * 2.4;
                let r = 0.026 * ((k as f32 + 0.5) / 7.0).sqrt();
                let b = c + vec3(a.cos() * r, 0.10, a.sin() * r * 0.75);
                let top = b + vec3(a.cos() * 0.012, 0.21 + 0.02 * (k % 3) as f32, a.sin() * 0.010);
                tube(&mut g, wood, &[b, b.lerp(top, 0.5), top], &|_| 0.0030, 1.0, 5);
                for v in 0..3 {
                    let w = v as f32 / 3.0 * TAU + a;
                    let o = vec3(w.cos(), 0.0, w.sin());
                    g.sheet(if k % 3 == 0 { Stuff::Main(Pattern::Plain) } else { Stuff::Linen }, 4, 2, false, &|r, c| {
                        let t = r as f32 / 3.0;
                        corner(top - Vec3::Y * (0.075 - 0.070 * t) + o * c as f32 * 0.0125 * [0.2, 1.0, 1.0, 0.75][r] - Vec3::Y * c as f32 * 0.010, vec2(c as f32 * 0.01, t * 0.07))
                    });
                }
            }
        }
        _ => shield(&mut g, &mut q, steel, mount, jewel),
    }
    g
}

/// A turned part lying along +X or -X.
fn turned_side(g: &mut Garment, s: Stuff, at: Vec3, way: f32, prof: &[(f32, f32)]) {
    let cols = 14;
    g.sheet(s, prof.len(), cols, true, &|r, k| {
        let a = k as f32 / cols as f32 * TAU * way;
        corner(at + vec3(way * prof[r].1, a.cos() * prof[r].0, a.sin() * prof[r].0), vec2(a / TAU * 0.2, prof[r].1 + prof[r].0))
    });
}

fn spike(g: &mut Garment, s: Stuff, at: Vec3, way: Vec3, r: f32, long: f32) {
    let x = way.any_orthonormal_vector();
    let y = way.cross(x);
    g.sheet(s, 3, 8, true, &|i, k| {
        let t = i as f32 / 2.0;
        let a = k as f32 / 8.0 * TAU;
        corner(at + way * t * long + (x * a.cos() + y * a.sin()) * r * (1.0 - t), vec2(a * 0.01, t * long))
    });
}

/// A shield facing +Z, its middle at 0: round, kite, heater, tower or buckler; its field painted, a rim, a boss or a sign.
fn shield(g: &mut Garment, q: &mut Pick, steel: Stuff, mount: Stuff, jewel: Stuff) {
    let shape = q.of(&[0, 0, 1, 2, 2, 3, 4]);
    let size = q.from(0.92, 1.12);
    // how far out its edge is each way (from straight up, toward +X)
    let edge = |a: f32| -> Vec2 {
        let (s, c) = (a.sin(), a.cos());
        let p = match shape {
            0 => vec2(s, c) * 0.33,
            4 => vec2(s, c) * 0.19,
            1 => { let w = if c > 0.0 { 0.25 } else { 0.25 * (1.0 - (-c).powf(1.7) * 0.82) }; vec2(s * w, if c > 0.0 { c * 0.24 } else { c * 0.52 }) }
            2 => { let y = if c > 0.0 { 0.24 * c.powf(0.22).min(1.0) } else { c * 0.38 }; let w = if c > 0.0 { 0.255 * s.abs().powf(0.35) } else { 0.255 * (1.0 - (-c).powf(2.0) * 0.92) * s.abs().powf(0.62) }; vec2(s.signum() * w, y) }
            _ => { let sq = |v: f32| v.signum() * v.abs().powf(0.30); vec2(sq(s) * 0.25, sq(c) * 0.46) }
        };
        p * size
    };
    // (how far from the middle its edge is, looking toward `p`)
    let ring: Vec<Vec2> = (0..=96).map(|k| edge(k as f32 / 96.0 * TAU)).collect();
    let reach = |p: Vec2| -> f32 {
        let d = p.normalize_or(Vec2::Y);
        ring.windows(2).filter_map(|w| {
            let e = w[1] - w[0];
            let den = d.perp_dot(e);
            let (t, k) = (w[0].perp_dot(e) / den, w[0].perp_dot(d) / den);
            (den.abs() > 1e-9 && t > 0.0 && (-1e-3..=1.001).contains(&k)).then_some(t)
        }).fold(f32::MAX, f32::min).min(1.0)
    };
    let bulge = |p: Vec2| -> f32 { if shape == 3 { 0.11 - 1.5 * p.x * p.x } else { 0.075 - 0.62 * (p.x * p.x + p.y * p.y * if shape == 0 || shape == 4 { 1.0 } else { 0.35 }) } };
    let field = if steel_shield(q) { steel } else { Stuff::Main(q.of(&[Pattern::Plain, Pattern::Plain, Pattern::Plain, Pattern::Plain, Pattern::Plain, Pattern::Diamonds, Pattern::Chevrons])) };
    let cols = 48;
    for face in [1.0f32, -1.0] {
        g.sheet(if face > 0.0 { field } else { Stuff::Wood }, 9, cols, true, &|r, k| {
            let a = k as f32 / cols as f32 * TAU * -face;
            let p = edge(a) * (r as f32 / 8.0);
            corner(vec3(p.x, p.y, bulge(p) + if face > 0.0 { 0.006 } else { -0.006 }), p)
        });
    }
    let on = |p: Vec2, lift: f32| vec3(p.x, p.y, bulge(p) + 0.006 + lift);
    let rim: Vec<Vec3> = (0..=cols).map(|k| { let p = edge(k as f32 / cols as f32 * TAU); vec3(p.x, p.y, bulge(p)) }).collect();
    tube(g, mount, &rim, &|_| 0.0125, 1.0, 9);
    if shape != 4 {
        for k in 0..12 {
            let p = edge((k as f32 + 0.5) / 12.0 * TAU) * 0.90;
            ball(g, mount, on(p, 0.002), vec3(0.0075, 0.0075, 0.005));
        }
    }
    let second = Stuff::Second(Pattern::Plain);
    let mut stripe = |s: Stuff, a: Vec2, b: Vec2, side: Vec2| {
        g.sheet(s, 17, 5, false, &|r, k| {
            let p = a.lerp(b, r as f32 / 16.0) + side * (k as f32 / 2.0 - 1.0);
            // (cut to the shield's own edge)
            let e = reach(p);
            let l = p.length();
            let p = if l > e * 0.97 { p * (e * 0.97 / l) } else { p };
            corner(on(p, 0.0028), p)
        });
    };
    let mut band = |s: Stuff, a: Vec2, b: Vec2, wide: f32| stripe(s, a, b, (b - a).perp().normalize() * wide);
    let (up, down, wide) = (edge(0.0).y, edge(PI).y, edge(PI * 0.5).x);
    let sign = q.of(&[0, 1, 2, 3, 4, 5, 6, 7]);
    match sign {
        0 => {
            band(second, vec2(0.0, up), vec2(0.0, down), 0.045);
            band(second, vec2(-wide, up * 0.25), vec2(wide, up * 0.25), 0.045);
        }
        1 => band(second, vec2(-wide, up), vec2(wide, down * 0.8), 0.055),
        2 => {
            // (cut upright where the two meet)
            let side = vec2(0.0, 0.056);
            stripe(second, vec2(-wide, down * 0.35), vec2(0.0, up * 0.40), side);
            stripe(second, vec2(0.0, up * 0.40), vec2(wide, down * 0.35), side);
        }
        3 => {
            // the sun
            for k in 0..12 {
                let a = k as f32 / 12.0 * TAU;
                let w = vec2(a.sin(), a.cos());
                let (i, o) = (0.052, if k % 2 == 0 { 0.150 } else { 0.108 } * size * if shape == 4 { 0.6 } else { 1.0 });
                let t = w.perp() * 0.016;
                let v = [w * i + t, w * i - t, w * o];
                g.add(Stuff::Gold, v.map(|p| corner(on(p, 0.0045), p)).to_vec(), vec![[0, 1, 2], [2, 1, 0]]);
            }
        }
        4 => {
            // a tree with its roots
            let k = size * if shape == 4 { 0.5 } else { 1.0 };
            for (a, b, r) in [((0.0f32, -0.16f32), (0.0f32, 0.06f32), 0.016f32), ((0.0, -0.02), (-0.09, 0.09), 0.010), ((0.0, -0.02), (0.09, 0.09), 0.010), ((0.0, 0.04), (-0.05, 0.16), 0.009), ((0.0, 0.04), (0.05, 0.16), 0.009), ((0.0, 0.05), (0.0, 0.17), 0.009), ((0.0, -0.14), (-0.07, -0.20), 0.009), ((0.0, -0.14), (0.07, -0.20), 0.009)] {
                let l: Vec<Vec3> = (0..5).map(|i| { let p = vec2(a.0, a.1).lerp(vec2(b.0, b.1), i as f32 / 4.0) * k; on(p, 0.003) }).collect();
                tube(g, Stuff::Gold, &l, &|_| r * k, 0.4, 7);
                if b.1 > 0.08 {
                    ball(g, Stuff::Gold, on(vec2(b.0, b.1) * k, 0.003), vec3(0.024, 0.024, 0.006) * k);
                }
            }
        }
        5 => {
            // halved down the middle
            for k in 0..4 {
                let x = wide * (k as f32 + 0.5) / 4.0;
                band(second, vec2(x, up), vec2(x, down), wide / 8.0);
            }
        }
        6 => {
            // bars across
            for f in [0.62f32, 0.0, -0.62] {
                let y = if f > 0.0 { up * f } else { -down * f };
                band(second, vec2(-wide, y), vec2(wide, y), 0.032 * size);
            }
        }
        _ => {}
    }
    if sign != 4 || shape == 0 && q.maybe(0.3) {
        let r = if shape == 4 { 0.055 } else { 0.062 };
        let c = on(Vec2::ZERO, 0.0);
        g.sheet(mount, 8, 24, true, &|i, k| {
            let (t, a) = (i as f32 / 7.0, -(k as f32) / 24.0 * TAU);
            let (q, z) = if i == 7 { (0.0, 0.034) } else { let v = t * PI * 0.5 * 7.0 / 6.0; (v.cos().max(0.0), v.sin() * 0.034) };
            corner(c + vec3(a.sin() * q * r, a.cos() * q * r, z), vec2(a * 0.03, t * 0.06))
        });
        ball(g, jewel, c + Vec3::Z * 0.034, vec3(0.017, 0.017, 0.008));
    }
}

fn steel_shield(q: &mut Pick) -> bool {
    q.maybe(0.25)
}

/// Puts a weapon on a body the way it's carried.
pub fn carry(d: &Dummy, name: &str) -> Option<Garment> {
    let (kind, how, _) = numbered(name)?;
    let w = weapon(name, true);
    let mut out = Garment::default();
    let (x, y, z) = (Vec3::X, Vec3::Y, Vec3::Z);
    let (bone, turn, at) = match how {
        // the left hip: its point down and back, its hilt in front
        Carry::Hip => {
            let left = !matches!(kind, "axes" | "maces" | "daggers");
            let s = if left { 1.0 } else { -1.0 };
            let a = if left { 1.15 } else { -1.15 };
            let (r, mid) = d.out(d.waist - 0.03, a);
            let at = vec3(mid.x + a.sin() * (r + 0.060), d.waist - 0.035, mid.y + a.cos() * (r + 0.060) + 0.015);
            let down = if left { vec3(0.10 * s, -0.86, -0.50) } else { vec3(0.05 * s, -1.0, -0.06) }.normalize();
            // (a blade points down its sheath; an axe hangs by its head, haft down)
            let up = if matches!(kind, "axes" | "maces") { -down } else { down };
            let face = (x * s - up * (x * s).dot(up)).normalize();
            (d.bones.hips, Mat3::from_cols(up.cross(face), up, face), if matches!(kind, "axes" | "maces") { at + up * -0.26 } else { at })
        }
        Carry::Back => {
            let p = d.out(d.chest - 0.02, PI);
            let lean = if kind == "bows" { 0.42f32 } else { -0.62 };
            let up = vec3(lean.sin(), lean.cos(), 0.0) * if kind == "bows" { 1.0 } else { 1.0 };
            let face = -z;
            let mid = if kind == "bows" { 0.0 } else if kind == "greatswords" { -0.36 } else { -0.05 };
            // (a great sword's hilt over the shoulder: its point down)
            let up = if kind == "greatswords" { -up } else { up };
            let c = vec3(0.0, d.chest - 0.10, p.1.y - p.0 - 0.055);
            (d.bones.chest, Mat3::from_cols(up.cross(face), up, face), c + up * mid)
        }
        Carry::Hand => {
            // held upright beside her: along the arm, which hangs down
            let side = -1.0;
            let c = vec3(side * (d.wrist.x + 0.075), d.wrist.y - 0.030, d.wrist.z + 0.030);
            let up = x;
            (d.hand(false), Mat3::from_cols(up.cross(z), up, z), c)
        }
        Carry::Arm => {
            let c = vec3(mix(d.shoulder.x, d.wrist.x, mix(d.elbow, 1.0, 0.45)), d.wrist.y + 0.075, d.wrist.z);
            // (its face out of the arm's upper side, which is the outside when the arm hangs; its top toward the elbow)
            (d.forearm(true), Mat3::from_cols((-x).cross(y), -x, y), c)
        }
    };
    out.join(w, &|p| turn * p + at);
    out.bend_all(bone);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_weapon_is_whole_and_its_own() {
        for (kind, _) in KINDS {
            let mut seen = std::collections::HashSet::new();
            for n in 0..60 {
                for sheathed in [false, true] {
                    let w = weapon(&format!("{kind}{n}"), sheathed);
                    let (pts, tris) = w.shape();
                    assert!(tris > 60 && tris < 14_000, "{kind}{n}: {tris} triangles");
                    let (lo, hi) = pts.iter().fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
                    assert!(lo.is_finite() && hi.is_finite(), "{kind}{n}");
                    let long = (hi - lo).max_element();
                    assert!((0.2..2.8).contains(&long), "{kind}{n}: {long} m long");
                    if !sheathed {
                        seen.insert(format!("{lo:.4}{hi:.4}{tris}"));
                    }
                }
            }
            assert!(seen.len() > 55, "{kind}: only {} different", seen.len());
        }
    }
}
