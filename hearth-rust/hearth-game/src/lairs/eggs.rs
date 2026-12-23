//! Hidden things for those who look: small places and oddities, each a wink at a story somebody loves. All of them are our
//! own shapes; none carries a name, a sign or a likeness of anything.

use super::*;
use crate::grand::lantern;

pub const ALL: [&str; 24] = ["mausoleum", "kicked-wall", "bath-house", "walking-house", "sword-field", "twin-kings", "arena", "leaf-stop", "lone-door", "sun-hat", "cord-shrine", "great-slab", "star-marble", "noodle-cart", "glowing-box", "owl-post", "hot-spring", "hundred-floors", "guardian", "cabbages", "fallen-one", "training-post", "red-scarf", "lost-signs"];

/// One of them by name; `seed` also says which, where there are several (the star marbles: how many stars).
pub fn egg(name: &str, seed: u64) -> Option<Lair> {
    let mut m = Make { b: Builder::new(), s: seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1, spots: Vec::new(), fires: Vec::new() };
    let mut tints: Vec<(Surface, [f32; 3])> = vec![(Surface::Glass, [0.035, 0.03, 0.04]), (Surface::Frame, [0.86, 0.80, 0.68])];
    let v = vec3;
    let up = Vec3::Z;
    let radius = match name {
        // a black and white tomb of steps, four watchers round it, a way down with a light at the bottom
        "mausoleum" => {
            tints.push((Surface::Slate, [0.10, 0.10, 0.13]));
            for k in 0..5 {
                let (w, z) = (22.0 - k as f32 * 3.4, k as f32 * 2.0);
                m.b.boxa(if k % 2 == 0 { Surface::PaleStone } else { Surface::Slate }, v(-w / 2.0, -w / 2.0, z - 0.5), v(w / 2.0, w / 2.0, z + 2.0));
            }
            m.b.boxa(Surface::PaleStone, v(-3.2, -3.2, 10.0), v(3.2, 3.2, 14.5));
            for (x, y) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                m.b.cyl(Surface::Slate, v(x * 3.3, y * 3.3, 10.0), 0.45, 5.0, 10, true);
                m.statue(v(x * 15.5, y * 15.5, 0.0), 6.5, y.atan2(x), Surface::Slate);
            }
            m.b.cone(Surface::Slate, v(0.0, 0.0, 14.5), 4.6, 5.0, 4);
            m.skull(v(0.0, -3.5, 13.0), 0.8, -FRAC_PI_2, false);
            m.b.boxa(Surface::Glass, v(-2.2, -11.06, 0.0), v(2.2, -10.8, 4.6));
            for k in 0..8 {
                m.b.boxa(Surface::Slate, v(-2.2, -11.2 - k as f32 * 0.6, -0.4), v(2.2, -11.2 - k as f32 * 0.6 + 0.6, 1.6 - k as f32 * 0.2));
            }
            m.b.boxa(Surface::LitGlass, v(-0.5, -11.1, 1.8), v(0.5, -11.0, 2.6));
            for x in [-1.0f32, 1.0] {
                m.torch(v(x * 3.4, -12.0, 0.0), 3.4);
            }
            m.scatter(10, 14.0, 22.0);
            24.0
        }
        // a stretch of enormous wall, a hole kicked through its foot, and the footprint
        "kicked-wall" => {
            let n = 26;
            for k in 0..n {
                let a = -FRAC_PI_2 + (k as f32 / (n - 1) as f32 - 0.5) * 0.9;
                let c = round(a, 75.0) + v(0.0, 75.0, 0.0);
                let off = (k as f32 - n as f32 / 2.0 + 0.5).abs();
                let (lo, hi) = if off < 3.0 { (11.5 - off * off * 0.9, 24.0) } else { (-1.0, 24.0 - (off - 9.0).max(0.0) * m.r(1.6, 4.4)) };
                if hi > lo {
                    m.b.boxr(Surface::Stone, c + up * (lo + hi) / 2.0, v(2.75, 5.0, hi - lo), Quat::from_rotation_z(a + FRAC_PI_2));
                    if k % 2 == 0 && hi > 23.0 {
                        m.b.boxr(Surface::Stone, c + up * (hi + 0.7), v(1.4, 5.2, 1.4), Quat::from_rotation_z(a + FRAC_PI_2));
                    }
                }
            }
            for k in 0..34 {
                let (p, z) = (v(m.r(-12.0, 12.0), m.r(3.0, 24.0), 0.0), m.r(0.7, 3.2));
                m.rock(Surface::Stone, p + up * z * 0.25, v(z, z * 0.8, z * 0.7), 3);
                if k % 9 == 0 {
                    m.spots.push((p + v(3.5, 0.0, 0.0), -FRAC_PI_2));
                }
            }
            // a foot thirty feet long, five toes, pressed into the ground
            tints.push((Surface::Timber, [0.10, 0.075, 0.055]));
            for (x, y, a, b) in [(0.0f32, -16.0f32, 2.3f32, 2.6f32), (0.3, -12.5, 1.9, 3.0), (0.1, -9.0, 2.5, 2.5)] {
                m.rock(Surface::Timber, v(x, y - 3.0, -0.28), v(a, b, 0.42), 5);
            }
            for t in 0..5 {
                let r = 1.05 - t as f32 * 0.13;
                m.rock(Surface::Timber, v(-1.9 + t as f32 * 1.0, -8.7 - (t as f32 - 1.0).powi(2) * 0.18, -0.20), v(r * 0.62, r, 0.36), 4);
            }
            30.0
        }
        // a tall house of many roofs over a red bridge, its lamps lighting by themselves
        "bath-house" => {
            tints.extend([(Surface::Shutter, [0.62, 0.07, 0.05]), (Surface::Terracotta, [0.20, 0.42, 0.40]), (Surface::Awning, [0.85, 0.80, 0.70])]);
            for k in 0..4 {
                let (w, z) = (17.0 - k as f32 * 3.2, k as f32 * 4.6);
                m.b.boxa(Surface::Plaster, v(-w / 2.0, 3.0 + k as f32, z - 0.5), v(w / 2.0, 15.0 - k as f32, z + 4.0));
                for x in 0..=6 {
                    let q = (x as f32 / 6.0 - 0.5) * w;
                    m.b.boxa(Surface::Shutter, v(q - 0.18, 2.75 + k as f32, z - 0.5), v(q + 0.18, 3.05 + k as f32, z + 4.0));
                    if x < 6 {
                        m.b.boxa(Surface::LitGlass, v(q + 0.45, 2.9 + k as f32, z + 1.1), v(q + w / 6.0 - 0.45, 3.02 + k as f32, z + 3.0));
                    }
                }
                m.eaves(v(0.0, 9.0, z + 4.0), w + 3.4, 15.4 - k as f32 * 2.0, if k == 3 { 4.4 } else { 2.0 }, k == 3);
            }
            // its chimney
            m.b.cyl(Surface::Brick, v(10.6, 11.0, -0.5), 1.0, 21.0, 12, true);
            // the bridge
            let n = 14;
            for k in 0..n {
                let at = |t: f32| v(0.0, -17.0 + 19.0 * t, 0.2 + 1.9 * (t * PI).sin());
                let (p, q) = (at(k as f32 / n as f32), at((k + 1) as f32 / n as f32));
                m.b.boxr(Surface::Shutter, (p + q) / 2.0, v(4.2, p.distance(q) + 0.03, 0.25), Quat::from_rotation_x((q.z - p.z).atan2(q.y - p.y)));
                for x in [-2.05f32, 2.05] {
                    bar(&mut m.b, Surface::Shutter, p + v(x, 0.0, 0.0), p + v(x, 0.0, 1.25), 0.20);
                    bar(&mut m.b, Surface::Shutter, p + v(x, 0.0, 1.15), q + v(x, 0.0, 1.15), 0.20);
                    if k % 5 == 2 {
                        lantern(&mut m.b, p + v(x, 0.0, 1.35), 0.7);
                    }
                }
            }
            for x in [-1.0f32, 1.0] {
                for y in 0..3 {
                    let p = v(x * (3.6 + y as f32 * 2.2), 1.2, 0.0);
                    bar(&mut m.b, Surface::Timber, p, p + up * 3.0, 0.14);
                    m.paper_lamp(p + up * 2.6 - Vec3::Y * 0.3, 0.42);
                }
            }
            m.b.boxa(Surface::Awning, v(-2.0, 2.6, 2.3), v(2.0, 2.7, 3.5));
            m.scatter(7, 5.0, 14.0);
            m.spots.retain(|s| s.0.y < -1.0 && s.0.x.abs() > 3.0);
            m.spots.extend([(v(-1.0, -18.4, 0.0), FRAC_PI_2), (v(1.2, -19.0, 0.0), FRAC_PI_2), (v(4.0, -14.0, 0.0), FRAC_PI_2), (v(-4.0, -12.0, 0.0), FRAC_PI_2)]);
            19.0
        }
        // a crooked house of many rooms asleep with its legs folded under it
        "walking-house" => {
            for (x, y, z, w, d, h, s) in [(0.0f32, 0.0f32, 4.0f32, 9.0f32, 7.5f32, 5.0f32, Surface::Timber), (-3.6, 0.6, 7.6, 5.0, 5.0, 4.2, Surface::Plaster), (3.4, -0.6, 7.0, 4.4, 5.4, 3.4, Surface::Brick), (0.4, 1.0, 10.4, 4.6, 4.4, 3.6, Surface::Timber), (5.2, 0.6, 4.8, 3.0, 4.0, 3.2, Surface::Iron), (-5.6, -0.8, 4.6, 2.6, 3.4, 3.0, Surface::Stone)] {
                let q = Quat::from_rotation_y(m.r(-0.07, 0.07));
                m.b.boxr(s, v(x, y, z + h / 2.0 - 1.0), v(w, d, h), q);
                m.b.boxr(Surface::LitGlass, v(x - w * 0.18, y - d / 2.0 - 0.03, z + h * 0.35), v(0.9, 0.1, 1.1), q);
                m.b.boxr(Surface::LitGlass, v(x + w * 0.22, y - d / 2.0 - 0.03, z + h * 0.30), v(0.7, 0.1, 0.9), q);
                let peak = m.r(1.6, 2.8);
                m.eaves(v(x, y, z + h - 1.0), w + 0.9, d + 0.9, peak, true);
            }
            for (x, y, h) in [(-3.8f32, 1.4f32, 4.0f32), (2.0, 1.8, 5.0), (4.6, 0.0, 3.6), (0.2, -0.6, 3.4)] {
                m.b.cyl(Surface::Iron, v(x, y, 10.0), 0.36, h, 10, true);
                m.b.cone(Surface::Iron, v(x, y, 10.2 + h), 0.60, 0.5, 10);
            }
            // the legs, folded, three great claws on each
            for (x, y) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let (hip, knee, foot) = (v(x * 3.6, y * 2.6, 3.6), v(x * 7.6, y * 3.6, 4.4), v(x * 6.0, y * 4.6, 0.4));
                bar(&mut m.b, Surface::Iron, hip, knee, 0.75);
                bar(&mut m.b, Surface::Iron, knee, foot, 0.60);
                m.rock(Surface::Iron, knee, Vec3::splat(0.62), 3);
                for k in -1i32..=1 {
                    let d = round(y.atan2(x) + k as f32 * 0.6, 1.0);
                    bar(&mut m.b, Surface::Iron, foot, foot + d * 1.5 - up * 0.1, 0.34);
                    bar(&mut m.b, Surface::Iron, foot + d * 1.5 - up * 0.1, foot + d * 2.1 - up * 0.45, 0.18);
                }
            }
            m.b.boxa(Surface::Door, v(-0.7, -3.95, 2.6), v(0.7, -3.70, 4.9));
            for k in 0..6 {
                m.b.boxa(Surface::Timber, v(-0.8, -4.3 - k as f32 * 0.45, 2.3 - k as f32 * 0.42), v(0.8, -3.9 - k as f32 * 0.45, 2.5 - k as f32 * 0.42));
            }
            m.scatter(6, 9.0, 11.0);
            11.0
        }
        // a hill of swords standing in the ground
        "sword-field" => {
            for k in 0..90 {
                let p = round(k as f32 * 2.4, 1.75 * (k as f32 + 1.0).sqrt());
                let (h, a, lean) = (m.r(1.0, 1.9), m.r(0.0, PI), v(m.r(-0.22, 0.22), m.r(-0.22, 0.22), 1.0).normalize());
                m.sword(p, lean, a, h, 0.09);
            }
            m.rock(Surface::Stone, v(0.0, 2.0, 0.1), v(1.6, 1.2, 0.8), 4);
            m.sword(v(0.0, 2.0, 0.7), v(0.05, 0.02, 1.0).normalize(), 0.0, 2.6, 0.15);
            m.scatter(6, 3.0, 16.0);
            18.0
        }
        // two stone kings, each with a hand up to the other
        "twin-kings" => {
            for x in [-1.0f32, 1.0] {
                m.b.boxa(Surface::Stone, v(x * 26.0 - 6.0, -6.0, -2.0), v(x * 26.0 + 6.0, 6.0, 5.0));
                m.statue(v(x * 26.0, 0.0, 5.0), 30.0, if x < 0.0 { 0.0 } else { PI }, Surface::Stone);
            }
            for _ in 0..18 {
                let (p, z) = (v(m.r(-24.0, 24.0), m.r(-14.0, 14.0), 0.0), m.r(0.5, 2.2));
                m.rock(Surface::Stone, p, Vec3::splat(z), 3);
            }
            m.scatter(8, 4.0, 14.0);
            34.0
        }
        // a square ring of tiles, cracked across, seats round it, a scoreboard stuck far past its top
        "arena" => {
            m.b.boxa(Surface::PaleStone, v(-13.0, -13.0, -0.5), v(13.0, 13.0, 1.1));
            for k in 0..9 {
                let t = k as f32 / 9.0;
                let p = v(-12.0 + 24.0 * t, -5.0 + 7.0 * (t * 9.0).sin(), 1.13);
                let q = v(-12.0 + 24.0 * (t + 0.115), -5.0 + 7.0 * ((t + 0.111) * 9.0).sin(), 1.13);
                bar(&mut m.b, Surface::Glass, p, q, 0.34);
                bar(&mut m.b, Surface::Glass, q, q + round(k as f32 * 1.9, 2.4), 0.18);
            }
            m.rock(Surface::PaleStone, v(4.0, 2.0, 1.0), v(3.0, 2.6, 0.6), 5);
            for tier in 0..5 {
                let (r, z) = (19.0 + tier as f32 * 1.7, tier as f32 * 1.0);
                for k in 0..30 {
                    let a = (k as f32 + 0.5) / 30.0 * TAU;
                    if (a - 1.5 * PI).abs() < 0.28 {
                        continue;
                    }
                    m.b.boxr(Surface::Stone, round(a, r) + up * (z / 2.0), v(TAU * r / 30.0 + 0.06, 1.7, z + 1.4), Quat::from_rotation_z(a + FRAC_PI_2));
                    if tier == 2 && k % 5 == 0 {
                        m.spots.push((round(a, r) + up * (z + 0.72), a + PI));
                    }
                }
            }
            // the board: nine lamps to a digit, every one of them lit
            for x in [-6.0f32, 6.0] {
                bar(&mut m.b, Surface::Timber, v(x, 28.5, 0.0), v(x, 28.5, 15.0), 0.6);
            }
            m.b.boxa(Surface::Door, v(-7.0, 28.2, 9.0), v(7.0, 28.6, 15.4));
            for d in 0..4 {
                for (x, z) in [(0.0f32, 0.0f32), (0.7, 0.0), (1.4, 0.0), (1.4, 0.95), (1.4, 1.9), (1.4, 2.85), (1.4, 3.8), (0.7, 3.8), (0.0, 3.8), (0.0, 2.85), (0.0, 1.9), (0.7, 1.9)] {
                    m.b.boxa(Surface::LitGlass, v(-6.3 + d as f32 * 3.4 + x, 28.0, 10.2 + z), v(-5.8 + d as f32 * 3.4 + x, 28.25, 10.7 + z));
                }
            }
            m.spots.extend([(v(-4.0, 0.0, 1.13), 0.0), (v(5.5, -2.0, 1.13), PI)]);
            30.0
        }
        // a bench under a little roof by the road, an umbrella left on it, and one very large leaf
        "leaf-stop" => {
            tints.extend([(Surface::Shutter, [0.62, 0.10, 0.08]), (Surface::Awning, [0.12, 0.34, 0.08])]);
            for x in [-1.4f32, 1.4] {
                bar(&mut m.b, Surface::Timber, v(x, 0.7, -0.2), v(x, 0.7, 2.7), 0.16);
                bar(&mut m.b, Surface::Timber, v(x, -0.7, -0.2), v(x, -0.7, 2.4), 0.16);
            }
            m.b.boxr(Surface::Terracotta, v(0.0, 0.0, 2.68), v(3.7, 2.2, 0.14), Quat::from_rotation_x(0.2));
            m.b.boxa(Surface::Door, v(-1.4, 0.62, 0.0), v(1.4, 0.72, 2.4));
            m.b.boxa(Surface::Door, v(-1.2, 0.05, 0.45), v(1.2, 0.55, 0.55));
            bar(&mut m.b, Surface::Timber, v(2.3, -0.6, -0.2), v(2.3, -0.6, 2.3), 0.12);
            m.b.cyl(Surface::Iron, v(2.3, -0.6, 2.1), 0.42, 0.1, 16, true);
            // the umbrella, open on the ground
            m.b.cone(Surface::Shutter, v(-2.3, -0.6, 0.1), 0.85, 0.5, 9);
            bar(&mut m.b, Surface::Timber, v(-2.3, -0.6, 0.1), v(-2.3, -0.6, 0.9), 0.05);
            // the leaf
            for s in [-1.0f32, 1.0] {
                poly(&mut m.b, Surface::Awning, &[v(0.9, -1.2, 0.08), v(1.5, -1.2 - 0.6, 0.12), v(1.5, -1.2 - 1.5, 0.10), v(0.9, -1.2 - 2.2, 0.16), v(0.3, -1.2 - 1.5, 0.10), v(0.3, -1.2 - 0.6, 0.12)], up * s);
            }
            // round prints, much too big, going off into the trees
            tints.push((Surface::Slate, [0.09, 0.10, 0.10]));
            for k in 0..5 {
                let p = v(3.6 + k as f32 * 1.7, 1.4 + k as f32 * 1.5, -0.10) + if k % 2 == 0 { v(0.7, -0.7, 0.0) } else { v(-0.7, 0.7, 0.0) };
                m.rock(Surface::Slate, p, v(0.75, 0.55, 0.14), 4);
                for t in -1i32..=1 {
                    m.rock(Surface::Slate, p + v(0.62, 0.62, 0.0) + v(-1.0, 1.0, 0.0) * 0.26 * t as f32, v(0.17, 0.17, 0.13), 2);
                }
            }
            m.spots.push((v(0.0, -2.0, 0.0), -FRAC_PI_2));
            7.0
        }
        // a door standing by itself, a bell over it, a light behind it
        "lone-door" => {
            m.b.boxa(Surface::PaleStone, v(-1.2, -1.1, -0.3), v(1.2, 0.5, 0.12));
            for x in [-0.85f32, 0.85] {
                m.b.boxa(Surface::Timber, v(x - 0.14, -0.14, 0.1), v(x + 0.14, 0.14, 2.75));
            }
            m.b.boxa(Surface::Timber, v(-1.05, -0.17, 2.6), v(1.05, 0.17, 2.9));
            m.b.boxa(Surface::Door, v(-0.72, -0.08, 0.12), v(0.72, 0.08, 2.62));
            m.b.boxa(Surface::LitGlass, v(-0.30, -0.10, 1.65), v(0.30, 0.10, 2.15));
            m.rock(Surface::Gold, v(0.52, -0.16, 1.25), Vec3::splat(0.075), 3);
            // a cat over the door in black iron
            m.b.boxa(Surface::Iron, v(-0.30, -0.05, 2.92), v(0.25, 0.05, 3.18));
            m.b.boxa(Surface::Iron, v(0.18, -0.05, 3.10), v(0.42, 0.05, 3.36));
            for x in [0.20f32, 0.36] {
                m.b.cone(Surface::Iron, v(x, 0.0, 3.36), 0.06, 0.12, 4);
            }
            bar(&mut m.b, Surface::Iron, v(-0.28, 0.0, 3.1), v(-0.52, 0.0, 3.5), 0.05);
            lantern(&mut m.b, v(1.25, -0.25, 1.9), 0.55);
            m.spots.push((v(0.0, -2.2, 0.0), FRAC_PI_2));
            4.0
        }
        // a wide woven sun hat, sea-green ribbon and a gull's feather in it, nailed to a post, a cup set down under it
        "sun-hat" => {
            tints.extend([(Surface::Plaster, [0.80, 0.60, 0.20]), (Surface::Shutter, [0.05, 0.40, 0.36])]);
            bar(&mut m.b, Surface::Timber, -up * 0.3, up * 2.2, 0.34);
            // (a tall flat crown and a brim that dips in front, hung a little crooked)
            let q = Quat::from_rotation_x(0.35) * Quat::from_rotation_y(0.18);
            for k in 0..18 {
                let (a, b) = (k as f32 / 18.0 * TAU, (k + 1) as f32 / 18.0 * TAU);
                let on = |a: f32, r: f32, z: f32| up * 2.30 + q * v(a.cos() * r, a.sin() * r, z);
                let dip = |a: f32| -0.10 - 0.09 * (-a.sin()).max(0.0);
                for (s, f) in [(Surface::Plaster, [on(a, 0.24, 0.0), on(a, 0.70, dip(a)), on(b, 0.70, dip(b)), on(b, 0.24, 0.0)]), (Surface::Shutter, [on(a, 0.262, 0.0), on(b, 0.262, 0.0), on(b, 0.255, 0.09), on(a, 0.255, 0.09)]), (Surface::Plaster, [on(a, 0.25, 0.08), on(b, 0.25, 0.08), on(b, 0.19, 0.34), on(a, 0.19, 0.34)]), (Surface::Plaster, [on(a, 0.19, 0.34), on(b, 0.19, 0.34), on(b, 0.0, 0.32), on(a, 0.0, 0.32)])] {
                    let out = q * v(((a + b) / 2.0).cos(), ((a + b) / 2.0).sin(), 0.8);
                    poly(&mut m.b, s, &f[..3], out);
                    poly(&mut m.b, s, &[f[0], f[2], f[3]], out);
                    poly(&mut m.b, s, &f[..3], -out);
                    poly(&mut m.b, s, &[f[0], f[2], f[3]], -out);
                }
            }
            let f = up * 2.34 + q * v(0.26, -0.05, 0.03);
            m.b.boxr(Surface::Frame, f + q * v(0.10, 0.02, 0.20), v(0.075, 0.012, 0.42), q * Quat::from_rotation_y(0.45));
            m.b.cyl(Surface::Door, v(0.5, -0.4, 0.0), 0.30, 0.6, 12, true);
            m.b.cyl(Surface::Iron, v(0.5, -0.4, 0.6), 0.07, 0.12, 10, true);
            m.spots.push((v(0.0, -1.8, 0.0), FRAC_PI_2));
            3.0
        }
        // a gate and a little shrine tied with a long red cord
        "cord-shrine" => {
            tints.push((Surface::Shutter, [0.72, 0.05, 0.08]));
            for y in [-7.0f32, -3.5] {
                for x in [-1.9f32, 1.9] {
                    m.b.cyl(Surface::Timber, v(x, y, -0.3), 0.20, 4.1, 10, true);
                }
                m.b.boxa(Surface::Timber, v(-2.8, y - 0.2, 3.7), v(2.8, y + 0.2, 4.05));
                m.b.boxa(Surface::Timber, v(-2.2, y - 0.12, 2.9), v(2.2, y + 0.12, 3.15));
            }
            m.b.boxa(Surface::Stone, v(-1.8, -0.4, -0.3), v(1.8, 2.8, 0.6));
            m.b.boxa(Surface::Timber, v(-1.2, 0.2, 0.6), v(1.2, 2.2, 2.4));
            m.b.boxa(Surface::Glass, v(-0.6, 0.14, 0.8), v(0.6, 0.22, 2.0));
            m.eaves(v(0.0, 1.2, 2.4), 3.6, 3.2, 1.1, true);
            // the cord: from gate to gate to shrine, sagging, its ends in a bow
            let line = [v(-1.9, -7.0, 2.6), v(1.9, -7.0, 2.6), v(1.9, -3.5, 2.5), v(-1.9, -3.5, 2.5), v(-1.2, 0.2, 1.9), v(1.2, 0.2, 1.9)];
            for w in line.windows(2) {
                for k in 0..8 {
                    let at = |t: f32| w[0].lerp(w[1], t) - up * 0.45 * (t * PI).sin();
                    bar(&mut m.b, Surface::Shutter, at(k as f32 / 8.0), at((k + 1) as f32 / 8.0), 0.085);
                }
            }
            for s in [-1.0f32, 1.0] {
                bar(&mut m.b, Surface::Shutter, v(0.0, 0.1, 1.45), v(s * 0.35, 0.05, 1.7), 0.09);
                bar(&mut m.b, Surface::Shutter, v(0.0, 0.1, 1.45), v(s * 0.22, 0.05, 0.9), 0.08);
            }
            m.spots.push((v(0.0, -9.0, 0.0), FRAC_PI_2));
            9.0
        }
        // a slab of iron too big to be called a sword
        "great-slab" => {
            m.rock(Surface::Stone, v(0.0, 0.0, 0.1), v(2.4, 2.0, 1.1), 5);
            let lean = v(0.18, 0.05, 1.0).normalize();
            m.b.boxr(Surface::Iron, v(0.0, 0.0, 0.7) + lean * 1.7, v(0.75, 0.16, 3.6), Quat::from_rotation_y(0.18));
            m.b.boxr(Surface::Iron, v(0.0, 0.0, 0.7) + lean * 3.55, v(1.05, 0.24, 0.24), Quat::from_rotation_y(0.18));
            bar(&mut m.b, Surface::Timber, v(0.0, 0.0, 0.7) + lean * 3.6, v(0.0, 0.0, 0.7) + lean * 4.7, 0.13);
            for k in 0..9 {
                let p = round(k as f32 * 0.7, 3.2);
                m.sword(p, v(0.3, 0.2, 1.0).normalize(), k as f32, 0.7, 0.07);
            }
            m.spots.push((v(0.0, -4.0, 0.0), FRAC_PI_2));
            5.0
        }
        // a ball of night-blue glass with a small constellation of gold in it, ringed like a star globe: one to a continent
        "star-marble" => {
            tints.push((Surface::Shutter, [0.03, 0.07, 0.30]));
            m.b.cyl(Surface::PaleStone, -up * 0.3, 0.9, 0.55, 8, true);
            m.b.cyl(Surface::PaleStone, up * 0.2, 0.34, 0.8, 8, false);
            m.b.cyl(Surface::PaleStone, up * 1.0, 0.52, 0.16, 8, true);
            let c = up * 1.66;
            for f in [1.0f32, -1.0] {
                dome(&mut m.b, Surface::Shutter, c, 0.36, f, 22);
            }
            for (tilt, r) in [(0.4f32, 0.47f32), (-0.9, 0.44)] {
                let q = Quat::from_rotation_x(tilt) * Quat::from_rotation_y(tilt * 0.6);
                for k in 0..28 {
                    let at = |k: f32| c + q * round(k / 28.0 * TAU, r);
                    bar(&mut m.b, Surface::Gold, at(k as f32), at(k as f32 + 1.0), 0.026);
                }
            }
            // its stars, joined up in the order they rise: three on the first, nine on the last
            let n = (seed % 7 + 3) as usize;
            let star = |k: usize| {
                let (a, z) = (-FRAC_PI_2 + (k as f32 / (n - 1) as f32 - 0.5) * 1.7, 0.45 * ((k as f32 * 2.3 + seed as f32).sin()));
                c + v(a.cos() * (1.0 - z * z).sqrt(), a.sin() * (1.0 - z * z).sqrt(), z) * 0.362
            };
            for k in 0..n {
                m.rock(Surface::Gold, star(k), Vec3::splat(if k == 0 { 0.034 } else { 0.022 }), 2);
                if k + 1 < n {
                    bar(&mut m.b, Surface::Gold, star(k), star(k + 1), 0.007);
                }
            }
            m.spots.push((v(0.0, -2.2, 0.0), FRAC_PI_2));
            4.0
        }
        // a cook's cart with stools and a red lamp, bowls stacked much too high
        "noodle-cart" => {
            tints.extend([(Surface::Shutter, [0.70, 0.07, 0.05]), (Surface::Awning, [0.86, 0.20, 0.14])]);
            m.b.boxa(Surface::Door, v(-1.7, -0.6, 0.5), v(1.7, 0.7, 1.25));
            m.b.boxa(Surface::Timber, v(-1.9, -0.95, 1.25), v(1.9, 0.8, 1.35));
            for x in [-1.75f32, 1.75] {
                for y in [-0.7f32, 0.7] {
                    bar(&mut m.b, Surface::Timber, v(x, y, 0.0), v(x, y, 2.9), 0.11);
                }
                m.wheel(v(x * 1.08, 0.1, 0.55), 0.55);
            }
            m.eaves(v(0.0, 0.0, 2.85), 4.6, 2.9, 0.8, true);
            for k in 0..5 {
                let x = -1.5 + k as f32 * 0.62;
                m.b.boxa(Surface::Awning, v(x, -0.95, 2.15), v(x + 0.54, -0.92, 2.8));
            }
            m.b.cyl(Surface::Iron, v(-1.0, 0.2, 1.35), 0.42, 0.5, 14, true);
            for (k, n) in [(0, 13), (1, 8), (2, 3)] {
                for b in 0..n {
                    m.b.cone(Surface::Frame, v(0.4 + k as f32 * 0.42, -0.5, 1.49 + b as f32 * 0.07), 0.17, -0.13, 12);
                }
            }
            for k in 0..3 {
                m.b.cyl(Surface::Door, v(-1.1 + k as f32 * 1.1, -1.6, 0.0), 0.24, 0.6, 10, true);
            }
            m.paper_lamp(v(2.15, -0.9, 2.2), 0.34);
            m.spots.extend([(v(0.0, 1.4, 0.0), -FRAC_PI_2), (v(-2.8, -1.8, 0.0), 0.4)]);
            4.5
        }
        // a glowing metal box of bottles in the middle of nowhere
        "glowing-box" => {
            tints.push((Surface::Shutter, [0.62, 0.66, 0.72]));
            m.b.boxa(Surface::Shutter, v(-0.62, -0.42, 0.0), v(0.62, 0.42, 2.05));
            m.b.boxa(Surface::LitGlass, v(-0.52, -0.45, 0.95), v(0.52, -0.42, 1.92));
            for (r, s) in [Surface::Terracotta, Surface::Slate, Surface::Gold].into_iter().enumerate() {
                for k in 0..6 {
                    m.b.cyl(s, v(-0.42 + k as f32 * 0.168, -0.49, 1.02 + r as f32 * 0.30), 0.045, 0.19, 8, true);
                }
            }
            m.b.boxa(Surface::Iron, v(-0.42, -0.45, 0.22), v(0.42, -0.41, 0.50));
            m.b.boxa(Surface::Iron, v(0.38, -0.45, 0.66), v(0.50, -0.41, 0.86));
            m.loot(v(1.6, 0.6, 0.0), 5);
            m.spots.push((v(0.0, -1.9, 0.0), FRAC_PI_2));
            4.0
        }
        // a post for owls, one letter still in it
        "owl-post" => {
            bar(&mut m.b, Surface::Timber, -up * 0.3, up * 3.0, 0.24);
            for (z, l) in [(2.9f32, 1.2f32), (2.3, 0.9), (1.75, 0.7)] {
                bar(&mut m.b, Surface::Timber, v(-l, 0.0, z), v(l, 0.0, z), 0.10);
            }
            m.owl(v(-0.8, 0.0, 2.95), Surface::Frame);
            m.owl(v(0.62, 0.0, 2.35), Surface::Timber);
            m.b.boxa(Surface::Door, v(-0.35, -0.30, 0.95), v(0.35, -0.05, 1.4));
            m.b.boxr(Surface::Frame, v(0.1, -0.34, 1.42), v(0.42, 0.02, 0.28), Quat::from_rotation_y(0.2));
            m.rock(Surface::Terracotta, v(0.1, -0.36, 1.42), Vec3::splat(0.04), 2);
            m.spots.push((v(0.0, -2.0, 0.0), FRAC_PI_2));
            3.0
        }
        // a steaming pool in the rocks, buckets, towels, and a flag on it
        "hot-spring" => {
            tints.extend([(Surface::Slate, [0.10, 0.50, 0.56]), (Surface::Awning, [0.85, 0.25, 0.20])]);
            m.b.cyl(Surface::Slate, -up * 0.6, 5.2, 1.05, 36, true);
            for k in 0..30 {
                let (a, z) = (k as f32 / 30.0 * TAU, m.r(0.5, 1.15));
                let q = m.r(5.2, 5.9);
                m.rock(Surface::Stone, round(a, q), v(z, z, z * 0.9), 3);
            }
            for (x, y) in [(6.8f32, -2.6f32), (7.3, -1.7), (6.6, -1.4)] {
                m.b.cyl(Surface::Door, v(x, y, 0.0), 0.28, 0.4, 12, true);
            }
            for k in 0..4 {
                m.b.boxa(Surface::Frame, v(-7.2, -2.2, 0.1 + k as f32 * 0.09), v(-6.5, -1.7, 0.18 + k as f32 * 0.09));
            }
            bar(&mut m.b, Surface::Timber, v(-5.8, 3.0, 0.0), v(-5.8, 3.0, 4.2), 0.12);
            m.b.boxa(Surface::Awning, v(-5.7, 2.98, 2.9), v(-4.0, 3.02, 4.1));
            for k in 0..8 {
                bar(&mut m.b, Surface::Timber, v(-7.5 + k as f32 * 2.1, 7.4, 0.0), v(-7.5 + k as f32 * 2.1, 7.4, 2.3), 0.16);
            }
            m.b.boxa(Surface::Door, v(-7.6, 7.45, 0.2), v(7.4, 7.55, 2.1));
            // those already in: only their heads and backs out of the water
            for k in 0..4 {
                m.spots.push((round(k as f32 * 1.4 + 0.5, 3.0) + up * 0.22, k as f32 * 1.4 + 0.5 + PI));
            }
            8.5
        }
        // a tower of a hundred floors
        "hundred-floors" => {
            tints.push((Surface::Slate, [0.55, 0.62, 0.78]));
            for k in 0..100 {
                let t = k as f32 / 100.0;
                let (r, z) = (15.0 * (1.0 - t * 0.74) + 0.7 * ((k % 10) == 0) as u32 as f32, k as f32 * 1.7);
                let big = k % 10 == 0;
                m.b.cyl(if big { Surface::Slate } else { Surface::PaleStone }, up * (z - if k == 0 { 1.5 } else { 0.0 }), r, 1.25 + if k == 0 { 1.5 } else { 0.0 }, 24, true);
                m.b.cyl(Surface::Glass, up * (z + 1.2), r * 0.93, 0.5, 24, false);
                if k != 74 {
                    for j in 0..(3 + (k % 3)) {
                        let a = j as f32 * 2.1 + k as f32 * 0.7;
                        m.b.boxr(Surface::LitGlass, round(a, r - 0.05) + up * (z + 0.65), v(0.7, 0.25, 0.7), Quat::from_rotation_z(a + FRAC_PI_2));
                    }
                }
            }
            m.b.cone(Surface::Gold, up * 170.0, 3.2, 14.0, 12);
            m.b.boxa(Surface::Door, v(-1.9, -15.95, 0.0), v(1.9, -15.4, 4.2));
            // a plaque for each floor by the door
            for k in 0..100 {
                let (x, z) = (4.2 + (k % 10) as f32 * 0.42, 0.8 + (k / 10) as f32 * 0.34);
                m.b.boxa(if k == 74 { Surface::Iron } else { Surface::Gold }, v(x, -16.75, z), v(x + 0.32, -16.68, z + 0.24));
            }
            m.b.boxa(Surface::Stone, v(3.9, -16.7, -0.2), v(8.7, -16.4, 4.5));
            for x in [-1.0f32, 1.0] {
                m.torch(v(x * 3.0, -17.4, 0.0), 2.6);
            }
            m.scatter(8, 18.0, 23.0);
            24.0
        }
        // a mossy stone guardian sitting still for a nest on its shoulder
        "guardian" => {
            tints.push((Surface::Awning, [0.16, 0.34, 0.10]));
            let s = Surface::Stone;
            m.rock(s, up * 1.5, v(1.7, 1.3, 1.6), 5);
            m.rock(s, up * 3.4, v(1.25, 1.0, 0.6), 4);
            m.rock(s, v(0.0, -0.2, 4.5), v(0.85, 0.80, 0.70), 5);
            for x in [-0.32f32, 0.32] {
                m.b.cyl(Surface::Glass, v(x, -0.92, 4.45), 0.14, 0.05, 10, true);
                m.rock(Surface::Glass, v(x, -0.88, 4.55), Vec3::splat(0.15), 3);
            }
            m.rock(Surface::LitGlass, v(-0.32, -0.98, 4.55), Vec3::splat(0.07), 2);
            for x in [-1.0f32, 1.0] {
                for (p, q, w) in [(v(x * 0.95, 0.0, 3.45), v(x * 2.3, -0.3, 1.5), 0.58f32), (v(x * 2.4, -0.3, 1.4), v(x * 1.9, -1.8, 0.5), 0.42), (v(x * 0.8, -0.6, 0.7), v(x * 1.2, -2.5, 0.5), 0.55)] {
                    bar(&mut m.b, s, p, q, w);
                    m.rock(s, q, Vec3::splat(w * 0.72), 3);
                }
            }
            // moss on everything that faces up
            for (p, r) in [(v(0.05, -0.1, 4.92), v(0.72, 0.68, 0.34)), (v(-0.85, 0.1, 3.68), v(0.62, 0.60, 0.36)), (v(0.7, 0.35, 3.72), v(0.55, 0.55, 0.32)), (v(-0.2, 0.5, 2.6), v(1.35, 0.95, 0.55)), (v(-2.35, -0.3, 1.66), v(0.36, 0.36, 0.22)), (v(2.4, -0.25, 1.64), v(0.34, 0.36, 0.22)), (v(1.0, -1.6, 0.92), v(0.34, 0.60, 0.20)), (v(-1.15, -2.2, 0.90), v(0.30, 0.42, 0.18))] {
                m.rock(Surface::Awning, p, r, 5);
            }
            m.b.cyl(Surface::Timber, v(1.5, 0.0, 3.35), 0.42, 0.24, 12, true);
            for k in 0..3 {
                m.rock(Surface::Frame, v(1.42 + k as f32 * 0.12, -0.08 + 0.1 * (k % 2) as f32, 3.62), v(0.08, 0.08, 0.11), 3);
            }
            m.spots.push((v(0.0, -5.0, 0.0), FRAC_PI_2));
            5.0
        }
        // somebody's cabbages, again
        "cabbages" => {
            tints.push((Surface::Awning, [0.30, 0.56, 0.12]));
            m.b.boxr(Surface::Door, v(0.0, 0.0, 0.75), v(2.6, 1.5, 0.14), Quat::from_rotation_x(1.05));
            for x in [-1.2f32, 1.2] {
                bar(&mut m.b, Surface::Timber, v(x, -0.2, 0.3), v(x * 0.9, 2.6, 0.12), 0.10);
            }
            m.wheel(v(-1.5, 0.45, 1.1), 0.55);
            m.wheel(v(2.6, -1.4, 0.55), 0.55);
            for k in 0..34 {
                let (p, z) = (v(0.3, -1.6, 0.16) + round(k as f32 * 2.4, 0.42 * (k as f32).sqrt()), m.r(0.17, 0.25));
                m.rock(Surface::Awning, p, Vec3::splat(z), 3);
            }
            m.spots.push((v(-2.4, -1.0, 0.0), 0.0));
            5.0
        }
        // where somebody in armour landed: their own shape in the ground, cracks all round
        "fallen-one" => {
            tints.push((Surface::Timber, [0.055, 0.045, 0.04]));
            let hole = |m: &mut Make, p: Vec3, q: Vec3, w: f32| {
                let d = (q - p).normalize();
                let s = d.cross(up) * w;
                poly(&mut m.b, Surface::Glass, &[p - s, q - s, q + s, p + s], up);
            };
            let z = up * 0.05;
            hole(&mut m, v(0.0, -0.5, 0.0) + z, v(0.0, 0.85, 0.0) + z, 0.36);
            hole(&mut m, v(0.0, 0.9, 0.0) + z, v(0.0, 1.45, 0.0) + z, 0.22);
            for x in [-1.0f32, 1.0] {
                hole(&mut m, v(x * 0.2, 0.7, 0.0) + z, v(x * 1.35, 1.25, 0.0) + z, 0.15);
                hole(&mut m, v(x * 0.16, -0.4, 0.0) + z, v(x * 0.62, -1.75, 0.0) + z, 0.18);
                hole(&mut m, v(x * 0.14, 1.35, 0.0) + z, v(x * 0.42, 1.85, 0.0) + z, 0.07);
            }
            for k in 0..11 {
                let a = k as f32 / 11.0 * TAU;
                let (p, q) = (round(a, 1.7) + z, round(a + m.r(-0.3, 0.3), m.r(3.0, 5.0)) + z);
                let w = (q - p).cross(up).normalize() * m.r(0.07, 0.13);
                let bend = p.lerp(q, 0.5) + w * m.r(-3.0, 3.0);
                poly(&mut m.b, Surface::Glass, &[p - w, bend - w * 0.7, bend + w * 0.7, p + w], up);
                poly(&mut m.b, Surface::Glass, &[bend - w * 0.7, q, bend + w * 0.7], up);
                let (e, h) = (round(a + 0.3, m.r(3.0, 3.9)), m.r(0.18, 0.42));
                m.rock(Surface::Timber, e, v(h, h, h * 0.6), 3);
            }
            m.spots.push((v(0.0, -4.0, 0.0), FRAC_PI_2));
            5.0
        }
        // a log beaten half through, weights on the ground that have sunk a foot into it
        "training-post" => {
            tints.push((Surface::Plaster, [0.80, 0.74, 0.60]));
            for k in 0..3 {
                let x = (k as f32 - 1.0) * 2.2;
                m.b.cyl(Surface::Timber, v(x, 0.0, -0.3), 0.30, 3.0, 12, true);
                m.b.cyl(Surface::Plaster, v(x, 0.0, 0.8 + k as f32 * 0.2), 0.33, 0.8, 12, false);
                m.b.boxr(Surface::Glass, v(x, -0.30, 1.5), v(0.40, 0.14, 0.25), Quat::from_rotation_y(0.3));
            }
            for (x, y) in [(-1.4f32, -2.0f32), (-0.5, -2.2), (3.6, -1.0), (4.3, -1.5)] {
                m.b.cyl(Surface::Iron, v(x, y, -0.25), 0.30, 0.62, 14, true);
                m.b.cyl(Surface::Glass, v(x, y, 0.0), 0.44, 0.03, 14, true);
            }
            for k in 0..6 {
                bar(&mut m.b, Surface::Door, v(-3.6, -1.0 - k as f32 * 0.18, 0.05), v(-3.0, -1.1 - k as f32 * 0.18, 0.09), 0.07);
            }
            m.spots.push((v(0.0, -1.9, 0.0), FRAC_PI_2));
            5.0
        }
        // a red scarf tied to a leaning post
        "red-scarf" => {
            tints.push((Surface::Shutter, [0.62, 0.03, 0.04]));
            let (p, q) = (-up * 0.3, v(0.25, 0.0, 1.9));
            bar(&mut m.b, Surface::Timber, p, q, 0.13);
            let c = p.lerp(q, 0.78);
            m.b.cyl(Surface::Shutter, c - up * 0.12, 0.13, 0.24, 10, false);
            let mut a = c;
            for k in 0..7 {
                let e = a + v(0.24, 0.05, 0.03 * (k as f32 * 1.7).sin() - 0.05);
                poly(&mut m.b, Surface::Shutter, &[a, e, e - up * 0.22, a - up * 0.22], -Vec3::Y);
                poly(&mut m.b, Surface::Shutter, &[a, e, e - up * 0.22, a - up * 0.22], Vec3::Y);
                a = e;
            }
            for k in 0..6 {
                m.rock(Surface::Stone, round(k as f32 * 1.05, 0.5), Vec3::splat(0.2), 2);
            }
            m.spots.push((v(0.0, -2.0, 0.0), FRAC_PI_2));
            3.0
        }
        // a signpost whose arms all point different ways, footprints going round and round it
        _ if name == "lost-signs" => {
            tints.push((Surface::Slate, [0.10, 0.085, 0.07]));
            bar(&mut m.b, Surface::Timber, -up * 0.3, up * 3.4, 0.22);
            for k in 0..9 {
                let (a, z) = (k as f32 * 2.4, 1.1 + k as f32 * 0.25);
                m.b.boxr(Surface::Door, round(a, 0.75) + up * z, v(1.3, 0.07, 0.22), Quat::from_rotation_z(a));
                let t = round(a, 1.4) + up * z;
                let s = round(a + FRAC_PI_2, 0.035);
                for f in [-1.0f32, 1.0] {
                    m.b.tri(Surface::Door, t + up * 0.16 + s * f, t - up * 0.16 + s * f, t + round(a, 0.26) + s * f, s.normalize() * f);
                }
            }
            for k in 0..46 {
                let a = k as f32 * 0.42;
                let r = 2.0 + k as f32 * 0.05 + if k % 2 == 0 { 0.16 } else { -0.16 };
                let p = round(a, r);
                m.b.boxr(Surface::Slate, p + up * 0.012, v(0.12, 0.30, 0.03), Quat::from_rotation_z(a));
            }
            for k in 0..3 {
                m.sword(v(2.6, 1.2, 0.0) + round(k as f32 * 2.1, 0.28), v(0.1 * k as f32, 0.1, 1.0).normalize(), k as f32, 1.0, 0.06);
            }
            m.spots.push((v(-2.0, -2.4, 0.0), 2.0));
            5.0
        }
        _ => return None,
    };
    Some(Lair { building: m.b.finish(), tints, spots: m.spots, fires: m.fires, radius })
}

impl Make {
    /// A tiled roof lifting at its corners; `top` closes it to a ridge.
    fn eaves(&mut self, c: Vec3, w: f32, d: f32, h: f32, top: bool) {
        let k = if top { 0.18 } else { 0.72 };
        let q = |x: f32, y: f32, t: f32| c + vec3(x * w / 2.0 * mixed(1.0, k, t), y * d / 2.0 * mixed(1.0, if top { 0.02 } else { 0.78 }, t), h * t * t.sqrt() + if t < 0.01 { 0.35 * h.min(1.6) * (x * y).abs() } else { 0.0 });
        for (a, b) in [((-1.0f32, -1.0f32), (1.0f32, -1.0f32)), ((1.0, -1.0), (1.0, 1.0)), ((1.0, 1.0), (-1.0, 1.0)), ((-1.0, 1.0), (-1.0, -1.0))] {
            let m = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
            let want = vec3(m.0, m.1, 0.9);
            for step in 0..4 {
                let (t0, t1) = (step as f32 / 4.0, (step + 1) as f32 / 4.0);
                for (p, r) in [(a, m), (m, b)] {
                    let f = [q(p.0, p.1, t0), q(r.0, r.1, t0), q(r.0, r.1, t1), q(p.0, p.1, t1)];
                    poly(&mut self.b, Surface::Terracotta, &[f[0], f[1], f[2]], want);
                    poly(&mut self.b, Surface::Terracotta, &[f[0], f[2], f[3]], want);
                    if step == 0 {
                        poly(&mut self.b, Surface::Timber, &[f[0], f[1], f[2]], -want);
                        poly(&mut self.b, Surface::Timber, &[f[0], f[2], f[3]], -want);
                    }
                }
            }
        }
        if !top {
            return;
        }
        bar(&mut self.b, Surface::Terracotta, c + vec3(-w * 0.13, 0.0, h), c + vec3(w * 0.13, 0.0, h), 0.30);
    }

    fn paper_lamp(&mut self, c: Vec3, r: f32) {
        self.rock(Surface::Shutter, c, vec3(r, r, r * 1.2), 4);
        self.b.cyl(Surface::LitGlass, c - Vec3::Z * r * 1.05, r * 0.45, r * 0.12, 10, true);
        self.b.cyl(Surface::Iron, c + Vec3::Z * r * 0.95, r * 0.40, r * 0.2, 10, true);
    }

    fn wheel(&mut self, c: Vec3, r: f32) {
        for k in 0..14 {
            let at = |k: f32| c + vec3(0.0, (k / 14.0 * TAU).cos(), (k / 14.0 * TAU).sin()) * r;
            bar(&mut self.b, Surface::Timber, at(k as f32), at(k as f32 + 1.0), 0.09);
            if k % 2 == 0 {
                bar(&mut self.b, Surface::Timber, c, at(k as f32), 0.05);
            }
        }
    }

    /// A sword standing on its point in the ground.
    fn sword(&mut self, p: Vec3, lean: Vec3, yaw: f32, h: f32, w: f32) {
        let turn = Quat::from_rotation_arc(Vec3::Z, lean) * Quat::from_rotation_z(yaw);
        self.b.boxr(Surface::Iron, p + lean * h * 0.36, vec3(w, w * 0.22, h * 0.76), turn);
        self.b.boxr(Surface::Gold, p + lean * h * 0.75, vec3(w * 3.6, w * 0.5, w * 0.5), turn);
        bar(&mut self.b, Surface::Timber, p + lean * h * 0.75, p + lean * h, w * 0.42);
        self.rock(Surface::Gold, p + lean * h * 1.02, Vec3::splat(w * 0.36), 2);
    }

    fn owl(&mut self, p: Vec3, s: Surface) {
        self.rock(s, p + Vec3::Z * 0.24, vec3(0.17, 0.15, 0.25), 4);
        self.rock(s, p + vec3(0.0, -0.02, 0.52), vec3(0.16, 0.15, 0.14), 4);
        for x in [-0.07f32, 0.07] {
            self.rock(Surface::Gold, p + vec3(x, -0.14, 0.55), Vec3::splat(0.052), 3);
            self.rock(Surface::Glass, p + vec3(x, -0.18, 0.55), Vec3::splat(0.028), 2);
            self.b.cone(s, p + vec3(x * 1.4, 0.0, 0.62), 0.05, 0.12, 5);
        }
        self.b.cone(Surface::Gold, p + vec3(0.0, -0.18, 0.46), 0.03, 0.07, 4);
    }

    /// A hooded king of stone, `h` tall, looking toward `yaw`: one hand on a sword, the other raised, palm out.
    fn statue(&mut self, c: Vec3, h: f32, yaw: f32, s: Surface) {
        let (f, l) = (round(yaw, 1.0), round(yaw + FRAC_PI_2, 1.0));
        let at = |x: f32, y: f32, z: f32| c + (l * x + f * y + Vec3::Z * z) * h;
        // the robe, falling in folds
        for k in 0..12 {
            let t = k as f32 / 12.0;
            let r = mixed(0.165, 0.092, t.sqrt());
            self.b.cyl(s, at(0.0, 0.0, t * 0.62), r * h, 0.62 / 12.0 * h + 0.01 * h, 16, true);
        }
        for k in 0..10 {
            let a = k as f32 / 10.0 * TAU;
            let d = |r: f32| (l * a.cos() + f * a.sin()) * r * h;
            bar(&mut self.b, s, c + d(0.172), c + d(0.098) + Vec3::Z * h * 0.60, 0.030 * h);
        }
        self.rock(s, at(0.0, 0.0, 0.70), vec3(0.135, 0.135, 0.125) * h, 6);
        for x in [-1.0f32, 1.0] {
            self.rock(s, at(x * 0.12, 0.0, 0.755), Vec3::splat(0.062 * h), 5);
        }
        // the hood, a crown over it, a face in shadow
        self.rock(s, at(0.0, -0.008, 0.895), vec3(0.078, 0.078, 0.095) * h, 6);
        self.rock(Surface::Glass, at(0.0, 0.040, 0.885), vec3(0.050, 0.050, 0.062) * h, 5);
        self.rock(s, at(0.0, 0.062, 0.878), vec3(0.036, 0.036, 0.052) * h, 5);
        for k in 0..7 {
            let a = k as f32 / 7.0 * TAU;
            self.b.cone(s, at(a.cos() * 0.060, a.sin() * 0.060, 0.955), 0.017 * h, 0.06 * h, 5);
        }
        // the arms
        let limb = |m: &mut Make, p: Vec3, q: Vec3, w: f32| {
            bar(&mut m.b, s, p, q, w * h);
            m.rock(s, q, Vec3::splat(w * 0.70 * h), 4);
        };
        limb(self, at(0.13, 0.0, 0.75), at(0.19, 0.06, 0.58), 0.060);
        limb(self, at(0.19, 0.06, 0.58), at(0.10, 0.19, 0.50), 0.050);
        limb(self, at(-0.13, 0.0, 0.75), at(-0.18, 0.13, 0.68), 0.060);
        limb(self, at(-0.18, 0.13, 0.68), at(-0.17, 0.27, 0.80), 0.048);
        for k in 0..4 {
            let x = -0.17 + (k as f32 - 1.5) * 0.017;
            bar(&mut self.b, s, at(x, 0.28, 0.81), at(x * 1.02, 0.285, 0.875), 0.014 * h);
        }
        // the sword it leans on
        self.b.boxr(s, at(0.10, 0.20, 0.23), vec3(0.052, 0.020, 0.50) * h, Quat::from_rotation_z(yaw + FRAC_PI_2));
        self.b.boxr(s, at(0.10, 0.20, 0.485), vec3(0.16, 0.030, 0.028) * h, Quat::from_rotation_z(yaw + FRAC_PI_2));
        bar(&mut self.b, s, at(0.10, 0.20, 0.49), at(0.10, 0.20, 0.60), 0.026 * h);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_hidden_thing_can_be_made() {
        for name in ALL {
            for seed in 0..7 {
                let e = egg(name, seed).unwrap_or_else(|| panic!("no {name}"));
                let tris: usize = e.building.parts.iter().map(|(_, m)| m.indices.len() / 3).sum();
                assert!(tris > 50 && tris < 60_000, "{name}: {tris}");
                assert!(!e.spots.is_empty(), "{name}: nowhere to look from");
                assert!(e.building.parts.iter().flat_map(|(_, m)| &m.vertices).all(|v| v.pos.iter().chain(&v.normal).all(|c| c.is_finite())), "{name}");
            }
        }
        assert!(egg("nothing", 1).is_none());
    }
}
