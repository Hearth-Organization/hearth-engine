//! Every great city's own palace. All stand on the same terraces (`super::terraces`: who's at court, the stairs and the
//! forecourt fit every one), and each has its own plan, its own roofs and its own skyline, so no two cities look alike.
//! Their colours come from their region (its materials' tints). Our own designs.

use super::*;
use std::cell::Cell;

/// How a people roofs its towers: the city's walls, gate and palace all follow it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// Tall slate cones.
    Cone,
    /// Swelling domes drawn to a point.
    Onion,
    /// Low round domes with a small lantern on top.
    Dome,
    /// Needles rising out of a wide flared skirt.
    Spire,
    /// Bent horns round a black point.
    Horn,
    /// An open platform with crenels and a fire basket.
    Fire,
    /// Roofs one over another, their eaves turned up.
    Tiers,
    /// A lantern room: a glass drum under a small dome.
    Light,
    /// A steep four-sided timber hat.
    Hat,
}

thread_local! {
    static WAY: Cell<Way> = const { Cell::new(Way::Cone) };
}

/// Builds with towers roofed the way of `way`.
pub fn in_the_way_of<T>(way: Way, make: impl FnOnce() -> T) -> T {
    let was = WAY.replace(way);
    let made = make();
    WAY.set(was);
    made
}

/// The current way's roof on a round tower; false for the plain cone.
pub(super) fn crown(b: &mut Builder, c: Vec3, r: f32, h: f32, segs: u32) -> bool {
    let line = |b: &mut Builder, r: f32| lathe(b, Gold, c, &[(r * 0.96, -0.02), (r * 1.02, 0.0), (r * 1.02, 0.16), (r * 0.96, 0.2)], segs, false);
    match WAY.get() {
        Way::Cone => return false,
        Way::Onion => {
            let h = h.min(r * 2.6);
            line(b, r);
            lathe(b, PaleStone, c, &[(r * 0.80, 0.0), (r * 0.80, h * 0.16), (r * 0.88, h * 0.18)], segs, false);
            onion(b, c + Vec3::Z * h * 0.17, r * 0.80, h * 0.83, segs);
        }
        Way::Dome => {
            line(b, r);
            lathe(b, PaleStone, c, &[(r * 0.90, 0.0), (r * 0.90, r * 0.22), (r * 0.96, r * 0.26)], segs, false);
            round_dome(b, c + Vec3::Z * r * 0.26, r * 0.92, r * 0.95, segs);
        }
        Way::Spire => {
            let h = h * 1.45;
            let prof: Vec<(f32, f32)> = [(1.30f32, -0.03f32), (1.0, 0.035), (0.74, 0.08), (0.56, 0.15), (0.42, 0.27), (0.29, 0.45), (0.16, 0.70), (0.05, 0.95), (0.0, 1.0)].map(|(q, t)| (q * r, t * h)).to_vec();
            smooth_cone(b, Slate, c, &prof, segs, 1.0 + r * 0.1);
            lathe(b, Gold, c + Vec3::Z * h * 0.27, &[(r * 0.40, -0.1), (r * 0.50, 0.0), (r * 0.50, 0.15), (r * 0.38, 0.3)], segs, false);
            finial(b, c + Vec3::Z * h * 0.96, (h * 0.12).clamp(1.0, 4.0));
        }
        Way::Horn => {
            let prof: Vec<(f32, f32)> = [(1.0f32, 0.0f32), (0.62, 0.10), (0.40, 0.26), (0.25, 0.48), (0.12, 0.76), (0.0, 1.0)].map(|(q, t)| (q * r, t * h)).to_vec();
            smooth_cone(b, Slate, c, &prof, segs, 1.0 + r * 0.1);
            let n = if r > 3.0 { 6 } else { 4 };
            for k in 0..n {
                horn(b, c, k as f32 / n as f32 * TAU + 0.3, r * 0.86, r * 0.20, h * 0.42);
            }
        }
        Way::Fire => {
            lathe(b, PaleStone, c, &[(r * 0.9, 0.0), (r * 1.08, r * 0.12), (r * 1.08, r * 0.5), (r * 0.9, r * 0.5), (r * 0.9, r * 0.12), (0.0, r * 0.12)], segs, false);
            ring_merlons(b, c + Vec3::Z * r * 0.5, (r * 0.90, r * 1.08), r * 0.26, ((TAU * r / 2.2) as u32).clamp(6, 24));
            lathe(b, Iron, c + Vec3::Z * r * 0.12, &[(r * 0.10, 0.0), (r * 0.08, r * 0.55), (r * 0.36, r * 0.75), (r * 0.42, r * 1.0), (r * 0.34, r * 1.0), (0.0, r * 0.82)], 10, false);
            flame(b, c + Vec3::Z * r * 1.0, r * 0.34, r * 0.95);
        }
        Way::Tiers => {
            // (roof over roof, each on a shorter storey)
            let mut z = 0.0;
            for k in 0..3 {
                let q = r * (1.0 - 0.24 * k as f32);
                let up = h * 0.23;
                eaves(b, c + Vec3::Z * z, q * 1.12, q * 0.62, up * 0.72, 8);
                lathe(b, PaleStone, c, &[(q * 0.60, z + up * 0.5), (q * 0.60, z + up * 1.05)], 8, true);
                z += up;
            }
            eaves(b, c + Vec3::Z * z, r * 0.42, 0.06, h * 0.30, 8);
            finial(b, c + Vec3::Z * (z + h * 0.28), (h * 0.14).clamp(1.0, 3.5));
        }
        Way::Light => {
            line(b, r);
            let q = r * 0.62;
            lathe(b, LitGlass, c, &[(q, 0.0), (q, q * 1.5)], 12, true);
            for k in 0..12 {
                let f = Fr::round(c, (k as f32 + 0.5) / 12.0 * TAU, q * 1.0);
                fbox(b, Iron, &f, (-0.08, 0.08), (-0.1, 0.12), (0.0, q * 1.5));
            }
            lathe(b, PaleStone, c, &[(q * 1.0, q * 1.5), (q * 1.16, q * 1.55), (q * 1.16, q * 1.70), (q * 0.98, q * 1.74)], segs, false);
            round_dome(b, c + Vec3::Z * q * 1.72, q * 1.0, q * 0.9, segs);
        }
        Way::Hat => {
            let h = h * 0.95;
            eaves(b, c, r * 1.18, 0.10, h, 4);
            finial(b, c + Vec3::Z * h * 0.97, (h * 0.15).clamp(1.0, 3.5));
        }
    }
    true
}

/// A swelling dome drawn to a point, a gold needle on it.
fn onion(b: &mut Builder, c: Vec3, r: f32, h: f32, segs: u32) {
    let prof: Vec<(f32, f32)> = [(0.92f32, 0.0f32), (1.06, 0.09), (1.14, 0.20), (1.12, 0.31), (1.00, 0.43), (0.80, 0.54), (0.56, 0.64), (0.34, 0.74), (0.17, 0.85), (0.06, 0.96), (0.0, 1.0)].map(|(q, t)| (q * r, t * h)).to_vec();
    smooth_cone(b, Slate, c, &prof, segs.max(20), 1.0 + r * 0.12);
    // gold ribs up it
    for k in 0..8 {
        let a = k as f32 / 8.0 * TAU;
        let at = |(q, z): (f32, f32)| c + Vec3::new(a.cos(), a.sin(), 0.0) * (q + 0.02 * r) + Vec3::Z * z;
        for w in prof[..9].windows(2) {
            bar(b, Gold, at(w[0]), at(w[1]), (r * 0.035).max(0.05));
        }
    }
    finial(b, c + Vec3::Z * h * 0.97, (h * 0.26).clamp(1.0, 5.0));
}

fn round_dome(b: &mut Builder, c: Vec3, r: f32, h: f32, segs: u32) {
    let prof: Vec<(f32, f32)> = (0..=9).map(|k| { let t = k as f32 / 9.0 * FRAC_PI_2; (r * t.cos(), h * t.sin()) }).collect();
    smooth_cone(b, Slate, c, &prof, segs.max(20), 1.0 + r * 0.12);
    for k in 0..12 {
        let a = k as f32 / 12.0 * TAU;
        let at = |(q, z): (f32, f32)| c + Vec3::new(a.cos(), a.sin(), 0.0) * (q + 0.015 * r) + Vec3::Z * z;
        for w in prof[..9].windows(2) {
            bar(b, Gold, at(w[0]), at(w[1]), (r * 0.022).max(0.05));
        }
    }
    // the small lantern on its crown
    let q = r * 0.17;
    lathe(b, PaleStone, c + Vec3::Z * h * 0.985, &[(q * 1.3, 0.0), (q * 1.3, q * 0.4), (q * 1.0, q * 0.5)], 8, true);
    lathe(b, LitGlass, c + Vec3::Z * h * 0.985, &[(q * 0.9, q * 0.45), (q * 0.9, q * 2.2)], 8, true);
    lathe(b, Gold, c + Vec3::Z * h * 0.985, &[(q * 1.2, q * 2.2), (q * 1.2, q * 2.5), (q * 0.6, q * 3.2), (0.0, q * 3.6)], 8, false);
    finial(b, c + Vec3::Z * (h * 0.985 + q * 3.4), (r * 0.30).clamp(0.8, 4.5));
}

/// A horn growing out of a tower's top at compass angle `a`, bending up and in.
fn horn(b: &mut Builder, c: Vec3, a: f32, out: f32, r: f32, h: f32) {
    let d = Vec3::new(a.cos(), a.sin(), 0.0);
    let n = 9;
    let at = |t: f32| c + d * (out + h * 0.42 * (t * 2.3).sin() * (1.0 - t * 0.55)) + Vec3::Z * (h * (t + 0.25 * t * t) - r);
    tapering(b, Slate, &(0..=n).map(|k| at(k as f32 / n as f32)).collect::<Vec<_>>(), &|t| r * (1.0 - t).powf(0.8) + 0.02, 8);
}

/// A tube along a line, thinner as it goes.
pub(super) fn tapering(b: &mut Builder, s: Surface, line: &[Vec3], r: &dyn Fn(f32) -> f32, segs: u32) {
    let n = line.len();
    let ring = |i: usize| -> (Vec<Vec3>, Vec<Vec3>) {
        let way = (line[(i + 1).min(n - 1)] - line[i.saturating_sub(1)]).normalize_or(Vec3::Z);
        let u = way.cross(if way.z.abs() > 0.9 { Vec3::X } else { Vec3::Z }).normalize_or(Vec3::X);
        let v = way.cross(u);
        let q = r(i as f32 / (n - 1) as f32);
        let ns: Vec<Vec3> = (0..=segs).map(|k| { let a = k as f32 / segs as f32 * TAU; u * a.cos() + v * a.sin() }).collect();
        (ns.iter().map(|d| line[i] + *d * q).collect(), ns)
    };
    let mut run = 0.0;
    for i in 0..n - 1 {
        let ((p, pn), (q, qn)) = (ring(i), ring(i + 1));
        let len = line[i].distance(line[i + 1]);
        for k in 0..segs as usize {
            let uv = |k: usize, l: f32| [k as f32 / segs as f32, l / s.tile()];
            patch(b, s, [p[k], p[k + 1], q[k + 1], q[k]], [pn[k], pn[k + 1], qn[k + 1], qn[k]], [uv(k, run), uv(k + 1, run), uv(k + 1, run + len), uv(k, run + len)]);
        }
        run += len;
    }
}

/// Fire: a few glowing tongues.
fn flame(b: &mut Builder, c: Vec3, r: f32, h: f32) {
    if r < 1.5 {
        return b.fire(c, r, h);
    }
    for (x, y, k) in [(0.0f32, 0.0f32, 1.0f32), (0.45, 0.2, 0.62), (-0.4, 0.3, 0.7), (0.05, -0.45, 0.55)] {
        smooth_cone(b, LitGlass, c + Vec3::new(x * r, y * r, 0.0), &[(r * 0.45 * k, 0.0), (r * 0.62 * k, h * 0.18 * k), (r * 0.42 * k, h * 0.45 * k), (r * 0.16 * k, h * 0.75 * k), (0.0, h * k)], 7, 1.0);
    }
}

/// One roof of `sides` sides with its eaves flung out and turned up at the corners, from `r` in to `r1`, `h` tall.
fn eaves(b: &mut Builder, c: Vec3, r: f32, r1: f32, h: f32, sides: u32) {
    let grow = 1.0 / (PI / sides as f32).cos();
    let steps = 5;
    // (t up the roof, w along a side from -1 to 1)
    let at = |k: u32, t: f32, w: f32| {
        let a = (k as f32 + 0.5) / sides as f32 * TAU - FRAC_PI_2;
        let half = PI / sides as f32;
        let q = r + (r1 - r) * (1.0 - (1.0 - t).powf(1.7));
        let d = Vec3::new(a.cos(), a.sin(), 0.0);
        let u = Vec3::new(-a.sin(), a.cos(), 0.0);
        c + d * q + u * (q * half.tan() * w) + Vec3::Z * (h * t + r * 0.16 * w.abs().powi(3) * (1.0 - t).powi(3))
    };
    let _ = grow;
    for k in 0..sides {
        let out = (at(k, 0.0, 0.0) - c).normalize_or(Vec3::X);
        for i in 0..steps {
            let (t0, t1) = (i as f32 / steps as f32, (i + 1) as f32 / steps as f32);
            for j in 0..6 {
                let (w0, w1) = (j as f32 / 3.0 - 1.0, (j + 1) as f32 / 3.0 - 1.0);
                let q = [at(k, t0, w0), at(k, t0, w1), at(k, t1, w1), at(k, t1, w0)];
                poly(b, Slate, &[q[0], q[1], q[2]], out + Vec3::Z * 0.6);
                poly(b, Slate, &[q[0], q[2], q[3]], out + Vec3::Z * 0.6);
                if i == 0 {
                    let low = Vec3::Z * (r * 0.05).clamp(0.12, 0.5);
                    poly(b, Gold, &[q[0] - low, q[1] - low, q[1], q[0]], out);
                    let inn = |p: Vec3| Vec3::new(c.x, c.y, p.z) + (p - Vec3::new(c.x, c.y, p.z)) * 0.62 - low * 0.2;
                    poly(b, Timber, &[q[0] - low, q[1] - low, inn(q[1]), inn(q[0])], -Vec3::Z);
                }
            }
        }
        // the corner's rib
        let l: Vec<Vec3> = (0..=steps).map(|i| at(k, i as f32 / steps as f32, 1.0)).collect();
        for w in l.windows(2) {
            bar(b, Gold, w[0], w[1], (r * 0.045).clamp(0.08, 0.4));
        }
    }
}
use Surface::Timber;

/// A drum of tall lit windows between slim shafts, standing at `c`: `r` across half, `h` tall.
fn drum(b: &mut Builder, c: Vec3, r: f32, h: f32, bays: u32) {
    let segs = (bays * 3).max(24);
    lathe(b, PaleStone, c, &[(r + 0.5, -1.0), (r + 0.5, 0.8), (r, 1.0), (r, h - 1.2), (r + 0.5, h - 0.8), (r + 0.5, h - 0.3), (r + 0.9, h), (0.0, h)], segs, false);
    for k in 0..bays {
        let a = -FRAC_PI_2 + (k as f32 + 0.5) / bays as f32 * TAU;
        let w = TAU * r / bays as f32;
        lancet(b, &Fr::round(c, a, r - 0.02), 0.0, 1.8, w * 0.50, h - 4.0, PaleStone);
        let q = Fr::round(c, a + PI / bays as f32, r + 0.15);
        lathe(b, PaleStone, q.o, &[(w * 0.13, 0.0), (w * 0.13, 1.4), (w * 0.085, 1.8), (w * 0.085, h - 2.0), (w * 0.15, h - 1.2)], 8, false);
    }
}

/// A ring of columns round `c` carrying a rail of stone.
fn colonnade(b: &mut Builder, c: Vec3, r: f32, h: f32, n: u32) {
    for k in 0..n {
        let p = c + Vec3::new((k as f32 / n as f32 * TAU).cos(), (k as f32 / n as f32 * TAU).sin(), 0.0) * r;
        lathe(b, PaleStone, p, &[(0.75, 0.0), (0.75, 0.4), (0.50, 0.7), (0.44, h - 1.0), (0.72, h - 0.5), (0.72, h)], 10, false);
    }
    lathe(b, PaleStone, c, &[(r - 0.9, h), (r + 0.9, h), (r + 0.9, h + 0.7), (r + 1.2, h + 0.9), (r + 1.2, h + 1.3), (r - 0.9, h + 1.3), (r - 0.9, h)], (n * 2).max(32), false);
}

/// A plain great block with lit windows in rows and a crenelled or railed top: from `lo` to `hi`.
fn block(b: &mut Builder, lo: Vec3, hi: Vec3, rows: u32, rail: bool) {
    b.boxa(PaleStone, lo - Vec3::Z, hi);
    let mid = (lo + hi) * 0.5;
    for k in 0..4 {
        let f = Fr::new(Vec3::new(mid.x, mid.y, lo.z), k as f32 * FRAC_PI_2);
        let (half, out) = if k % 2 == 0 { ((hi.x - lo.x) / 2.0, (hi.y - lo.y) / 2.0) } else { ((hi.y - lo.y) / 2.0, (hi.x - lo.x) / 2.0) };
        let f = f.at(0.0, out, 0.0);
        let h = hi.z - lo.z;
        let n = ((half * 2.0 / 5.2) as u32).max(1);
        for j in 0..rows {
            let rh = h / rows as f32;
            for i in 0..n {
                lancet(b, &f, (i as f32 + 0.5) / n as f32 * half * 2.0 - half, rh * j as f32 + rh * 0.22, 1.5, rh * 0.58, PaleStone);
            }
            fbox(b, PaleStone, &f, (-half - 0.25, half + 0.25), (-0.1, 0.30), (rh * (j + 1) as f32 - 0.7, rh * (j + 1) as f32 - 0.2));
        }
        if rail {
            balustrade(b, f.p(-half, -0.2, h), f.p(half, -0.2, h), 1.2, 0.8, 5);
        } else {
            let m = (half * 2.0 / 2.2) as u32;
            for i in 0..m {
                let x = (i as f32 + 0.5) / m as f32 * half * 2.0 - half;
                fbox(b, PaleStone, &f, (x - 0.62, x + 0.62), (-0.7, 0.12), (h, h + 1.3));
            }
        }
    }
}

/// Whose palace.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Order {
    /// Varenhold's palace-cathedral.
    Varen,
    /// Port Meridia: a great dome over the harbour between lantern towers, a beacon behind.
    Meridia,
    /// Lakeholm: a chateau, all cones and chimneys round a court.
    Silver,
    /// Qasira: a golden onion dome between four minarets.
    Sun,
    /// Zahrat: gardens in steps up to a shrine.
    Crown,
    /// Dunehold: a warden's fort of square towers and beacons.
    Dune,
    /// Corallis: domes like shells, and a tower like a whorl.
    Coral,
    /// Saltreach: a galleon's hull for a hall on a fort of beacons.
    Salt,
    /// Lirendel: a ring of needles round the tallest, bridges between.
    Moon,
    /// Sylvarith: two halves of a star.
    Star,
    /// Cinderhold: a crown of horns round a burning keep.
    Ember,
    /// Nyxmoor: a thicket of black spires.
    Nyx,
    /// Skarnheim: a mead hall under roofs like overturned ships.
    Jarl,
    /// Frostgate: a hold of square towers in timber hats.
    Frost,
    /// Khazrun: stepped stone with a door for giants.
    Khaz,
    /// Windholt: open towers for the wind to sing in.
    Wind,
    /// Ruhn Kar: a golden tent of stone.
    Khan,
    /// Mirescale: a hall inside a dead leviathan's ribs, its skull the door.
    Mire,
}

impl Order {
    pub fn named(name: &str) -> Option<Order> {
        use Order::*;
        Some(match name { "varen" => Varen, "mire" => Mire, "meridia" => Meridia, "silver" => Silver, "sun" => Sun, "crown" => Crown, "dune" => Dune, "coral" => Coral, "salt" => Salt, "moon" => Moon, "star" => Star, "ember" => Ember, "nyx" => Nyx, "jarl" => Jarl, "frost" => Frost, "khaz" => Khaz, "wind" => Wind, "khan" => Khan, _ => return None })
    }
    /// How its city roofs its towers.
    pub fn way(self) -> Way {
        use Order::*;
        match self { Varen | Silver => Way::Cone, Meridia => Way::Light, Sun | Khan => Way::Onion, Crown | Coral => Way::Dome, Dune | Salt | Khaz => Way::Fire, Moon | Star => Way::Spire, Ember | Nyx => Way::Horn, Jarl | Frost => Way::Hat, Wind | Mire => Way::Tiers }
    }
    pub const ALL: [Order; 18] = [Order::Varen, Order::Mire, Order::Meridia, Order::Silver, Order::Sun, Order::Crown, Order::Dune, Order::Coral, Order::Salt, Order::Moon, Order::Star, Order::Ember, Order::Nyx, Order::Jarl, Order::Frost, Order::Khaz, Order::Wind, Order::Khan];
}

/// The city's gate, in its own way.
pub fn gate(o: Order, seed: u64) -> Building {
    in_the_way_of(o.way(), || great_gate(seed))
}

/// A tower of the city's wall, in its own way.
pub fn wall_tower(o: Order, seed: u64) -> Building {
    in_the_way_of(o.way(), || city_tower(seed))
}

/// The palace: like `grand_castle`, it faces -Y and stands on z = 0 inside x -85..85 and y -60..60.
pub fn palace(o: Order, seed: u64) -> Building {
    if o == Order::Varen {
        return grand_castle(seed);
    }
    in_the_way_of(o.way(), || {
        let mut b = Builder::new();
        terraces(&mut b);
        // the round towers at the side terraces' corners, in every one
        let mut s = seed.wrapping_mul(0x9E3779B97F4A7C15) | 1;
        for sd in [-1.0f32, 1.0] {
            for y in [-25.0f32, 50.0] {
                tower(&mut b, Vec3::new(sd * 80.0, y, 0.0), 4.4, 19.0 + rnd(&mut s) * 2.0, 10.0, Top::Walk, true, 24, &mut s);
            }
        }
        body(&mut b, o, &mut s);
        b.finish()
    })
}

fn body(b: &mut Builder, o: Order, s: &mut u64) {
    let v = Vec3::new;
    let t = 20.0f32;
    let front = Fr::new(v(0.0, 0.0, t), 0.0);
    match o {
        Order::Varen => {}
        Order::Meridia => {
            // the rotunda: a ring of columns, a drum of light, the great dome
            block(b, v(-22.0, -2.0, t), v(22.0, 42.0, t + 14.0), 2, true);
            colonnade(b, v(0.0, 20.0, t + 14.0), 19.5, 9.0, 24);
            drum(b, v(0.0, 20.0, t + 13.0), 16.0, 21.0, 16);
            round_dome(b, v(0.0, 20.0, t + 34.0), 16.6, 17.0, 48);
            portal(b, &front.at(0.0, 2.0, 0.0), 4.6, 5.0, 3);
            // lantern towers at its corners, long halls to both sides
            for sd in [-1.0f32, 1.0] {
                for (y, h) in [(-4.0f32, 30.0f32), (44.0, 34.0)] {
                    tower(b, v(sd * 24.0, y, t), 3.6, h, 9.0, Top::Walk, false, 24, s);
                }
                hall(b, &Fr::new(v(sd * 40.0, 20.0, 0.0), 0.0), (-13.0, 13.0), 9.0, (t, t + 13.0), 9.0, 4, if sd > 0.0 { [false, true] } else { [true, false] });
                banner(b, &front.at(sd * 12.0, 2.3, 12.6), 2.6, 9.5, sd);
            }
            // the beacon: the harbour's tallest light
            tower(b, v(0.0, 48.0, t), 6.2, 74.0, 22.0, Top::Walk, true, 32, s);
        }
        Order::Silver => {
            // wings round a court, a tower at every corner, the tallest at the back
            hall(b, &Fr::new(v(0.0, 38.0, 0.0), 0.0), (-34.0, 34.0), 9.0, (t, t + 17.0), 14.0, 8, [true, true]);
            for sd in [-1.0f32, 1.0] {
                hall(b, &Fr::new(v(sd * 30.0, 12.0, 0.0), sd * FRAC_PI_2), (-18.0, 18.0), 7.5, (t, t + 13.0), 12.0, 5, [true, true]);
                for (x, y, r, h, c) in [(38.0f32, -7.0f32, 4.6f32, 25.0f32, 17.0f32), (22.0, -7.0, 3.4, 20.0, 13.0), (39.0, 34.0, 4.0, 33.0, 17.0), (36.0, 48.0, 3.2, 27.0, 14.0), (14.0, 48.5, 3.6, 38.0, 17.0), (21.0, 27.0, 2.6, 29.0, 12.0)] {
                    tower(b, v(sd * x, y, t), r, h + rnd(s) * 3.0, c, if r > 4.2 { Top::Walk } else { Top::Plain }, false, 24, s);
                }
                fbox(b, PaleStone, &Fr::new(v(sd * 13.5, -9.0, t), 0.0), (-8.5, 8.5), (-1.0, 1.0), (-1.0, 7.5));
                balustrade(b, v(sd * 5.0, -9.0, t + 7.5), v(sd * 22.0, -9.0, t + 7.5), 1.2, 0.7, 5);
            }
            tower(b, v(0.0, 44.0, t), 7.0, 52.0, 32.0, Top::Walk, true, 36, s);
            tower(b, v(0.0, 28.0, t), 5.0, 36.0, 22.0, Top::Plain, false, 28, s);
            portal(b, &Fr::new(v(0.0, 28.6, t), 0.0).at(0.0, 5.0, 0.0), 3.8, 4.4, 3);
        }
        Order::Sun => {
            // a great arched front, the golden dome over it, four minarets
            block(b, v(-24.0, 2.0, t), v(24.0, 46.0, t + 17.0), 2, false);
            let g = front.at(0.0, 0.0, 0.0);
            let hole = Hole { x: 0.0, sill: 0.0, spring: 12.0, r: 7.5, k: 1.7, segs: 32 };
            holed_wall(b, PaleStone, &g, (-12.0, 12.0), (0.0, 29.0), hole, 5.0);
            pane(b, LitGlass, &g, Hole { r: 7.4, ..hole }, -4.9);
            band(b, Gold, &g, hole, 0.9, -0.2, 0.35);
            band(b, PaleStone, &g, Hole { r: 9.2, ..hole }, 0.5, -0.1, 0.45);
            b.boxa(PaleStone, v(-12.0, 0.0, t), v(-11.0, 8.0, t + 29.0));
            b.boxa(PaleStone, v(11.0, 0.0, t), v(12.0, 8.0, t + 29.0));
            b.boxa(PaleStone, v(-12.0, 5.0, t), v(12.0, 8.0, t + 29.0));
            fbox(b, Gold, &g, (-12.3, 12.3), (-8.0, 0.4), (28.8, 29.6));
            drum(b, v(0.0, 25.0, t + 16.0), 13.5, 12.0, 16);
            onion(b, v(0.0, 25.0, t + 28.0), 14.0, 37.0, 48);
            for sd in [-1.0f32, 1.0] {
                for (x, y, r, h) in [(17.0f32, 8.0f32, 4.0f32, 8.0f32), (17.0, 41.0, 4.0, 8.0)] {
                    drum(b, v(sd * x, y, t + 16.5), r, h, 8);
                    onion(b, v(sd * x, y, t + 16.5 + h), r * 1.02, r * 2.7, 24);
                }
                for y in [-6.0f32, 49.0] {
                    minaret(b, v(sd * 38.0, y, t), 2.7, 58.0);
                }
                block(b, v((sd * 26.0).min(sd * 44.0), 8.0, t), v((sd * 26.0).max(sd * 44.0), 40.0, t + 9.0), 1, false);
                for y in [16.0f32, 32.0] {
                    round_dome(b, v(sd * 35.0, y, t + 9.0), 5.6, 5.2, 28);
                }
            }
        }
        Order::Crown => {
            // steps of a mountain, each with its garden and its arches, a gilded shrine at the top
            let mut z = t;
            for (k, half) in [30.0f32, 24.0, 18.0, 12.5].into_iter().enumerate() {
                let h = [13.0f32, 12.0, 11.0, 10.0][k];
                let c = 21.0;
                for (p, q) in [((-half, -half), (half, -half)), ((half, -half), (half, half)), ((half, half), (-half, half)), ((-half, half), (-half, -half))] {
                    arcade(b, v(p.0, c + p.1, z + h), v(q.0, c + q.1, z + h), h, 6.0, Edge::Balusters, 2);
                }
                poly(b, Stone, &[v(-half, c - half, z + h), v(half, c - half, z + h), v(half, c + half, z + h), v(-half, c + half, z + h)], Vec3::Z);
                for i in 0..4 {
                    let f = Fr::new(v(0.0, c, z + h), i as f32 * FRAC_PI_2);
                    for j in -2i32..=2 {
                        planted(b, f.p(j as f32 * half * 0.38, half - 2.6, 0.0), 1.5, s);
                    }
                }
                z += h;
            }
            colonnade(b, v(0.0, 21.0, z), 7.5, 8.0, 12);
            drum(b, v(0.0, 21.0, z), 5.0, 9.0, 8);
            round_dome(b, v(0.0, 21.0, z + 9.3), 8.4, 8.0, 32);
            portal(b, &Fr::new(v(0.0, -9.6, t), 0.0), 4.0, 4.6, 3);
            for sd in [-1.0f32, 1.0] {
                tower(b, v(sd * 44.0, 0.0, t), 4.2, 24.0, 10.0, Top::Walk, false, 24, s);
                tower(b, v(sd * 44.0, 42.0, t), 4.2, 30.0, 10.0, Top::Walk, false, 24, s);
            }
        }
        Order::Dune => {
            // a square fort in a fort, beacons at every corner
            block(b, v(-32.0, -4.0, t), v(32.0, 48.0, t + 13.0), 1, false);
            block(b, v(-17.0, 12.0, t + 12.0), v(17.0, 40.0, t + 31.0), 2, false);
            block(b, v(-8.0, 18.0, t + 30.0), v(8.0, 34.0, t + 48.0), 2, false);
            tower(b, v(0.0, 26.0, t + 47.0), 4.6, 12.0, 6.0, Top::Plain, false, 24, s);
            for (x, y, h) in [(32.0f32, -4.0f32, 25.0f32), (32.0, 48.0, 28.0), (17.0, 12.0, 41.0), (17.0, 40.0, 44.0)] {
                for sd in [-1.0f32, 1.0] {
                    square_tower(b, v(sd * x, y, t), if x > 20.0 { 5.0 } else { 3.6 }, h);
                }
            }
            portal(b, &front.at(0.0, 4.0, 0.0), 4.6, 5.2, 3);
        }
        Order::Coral => {
            // shells: domes leaning one behind another, and a whorled tower
            for (k, (y, r)) in [(4.0f32, 11.0f32), (18.0, 15.0), (34.0, 19.0)].into_iter().enumerate() {
                shell(b, v(0.0, y, t), r, r * 1.55, 0.25 + k as f32 * 0.1);
            }
            portal(b, &front.at(0.0, 8.0, 0.0), 4.0, 4.4, 3);
            for sd in [-1.0f32, 1.0] {
                shell(b, v(sd * 25.0, 12.0, t), 10.0, 15.0, 0.3);
                shell(b, v(sd * 34.0, 32.0, t), 12.0, 19.0, 0.35);
                tower(b, v(sd * 48.0, -6.0, t), 3.8, 22.0, 9.0, Top::Walk, false, 24, s);
                colonnade(b, v(sd * 46.0, 14.0, t), 6.0, 6.0, 10);
                round_dome(b, v(sd * 46.0, 14.0, t + 7.3), 6.8, 5.0, 28);
            }
            whorl(b, v(0.0, 47.0, t), 8.0, 66.0);
        }
        Order::Mire => {
            // the hall, long and low, its lamps showing between the bones
            block(b, v(-15.0, 2.0, t), v(15.0, 52.0, t + 13.0), 2, true);
            for k in 0..3 {
                eaves(b, v(0.0, 12.0 + k as f32 * 15.0, t + 13.0), 11.0, 2.4, 6.5, 8);
                lathe(b, LitGlass, v(0.0, 12.0 + k as f32 * 15.0, t + 19.0), &[(1.7, 0.0), (1.7, 2.6), (0.0, 3.4)], 8, true);
            }
            let bone = |b: &mut Builder, line: &[Vec3], r0: f32, r1: f32| {
                let n = line.len() - 1;
                for (k, w) in line.windows(2).enumerate() {
                    bar(b, PaleStone, w[0], w[1], mix(r0, r1, k as f32 / n as f32));
                }
            };
            // the spine, rising from the neck and curling down to the tail, a spur on every joint
            let spine = |u: f32| v(0.0, mix(0.0, 56.0, u), t + 27.0 + 15.0 * (u * PI * 0.95 + 0.12).sin());
            for k in 0..22 {
                let (p, q) = (spine(k as f32 / 22.0), spine((k + 1) as f32 / 22.0));
                bar(b, PaleStone, p, q, 1.5);
                lathe(b, PaleStone, p - Vec3::Z * 1.5, &[(0.0, 0.0), (1.9, 0.5), (1.9, 2.4), (0.6, 3.2), (0.0, 6.6)], 8, false);
            }
            // the ribs, out and round and in at the foot
            for k in 0..9 {
                let u = 0.06 + k as f32 * 0.105;
                let top = spine(u);
                let wide = 16.0 + 12.0 * (u * PI).sin();
                for sd in [-1.0f32, 1.0] {
                    let line: Vec<Vec3> = (0..=11).map(|i| {
                        let w = i as f32 / 11.0;
                        let a = w * PI * 0.86;
                        v(sd * wide * a.sin().powf(0.8), top.y - 3.0 * (w * PI).sin(), top.z - (top.z - t + 1.0) * (1.0 - (a * 1.163).cos()) / 2.0)
                    }).collect();
                    bone(b, &line, 1.9, 0.9);
                }
            }
            // the skull at the front, jaws open over the steps: the way in
            let c = v(0.0, -6.0, t + 17.0);
            lathe(b, PaleStone, c - Vec3::Z * 6.0, &[(0.0, 0.0), (8.0, 0.4), (11.5, 3.0), (12.5, 7.0), (11.4, 11.0), (8.0, 14.4), (3.5, 16.2), (0.0, 16.6)], 20, true);
            for sd in [-1.0f32, 1.0] {
                // eyes, still lit, under heavy brows
                let e = Fr::round(c, -FRAC_PI_2 + sd * 0.52, 12.35);
                let ring: Vec<Vec3> = (0..12).map(|i| e.p((i as f32 / 12.0 * TAU).cos() * 2.7, 0.05, 2.6 + (i as f32 / 12.0 * TAU).sin() * 2.1)).collect();
                for i in 1..11 {
                    poly(b, LitGlass, &[ring[0], ring[i], ring[i + 1]], e.n);
                }
                bone(b, &[e.p(-3.6, 0.3, 4.4), e.p(0.0, 1.5, 5.8), e.p(3.8, 0.3, 4.2)], 1.5, 1.2);
                // the upper jaw, long and tapering, teeth down it
                let jaw: Vec<Vec3> = (0..=8).map(|i| { let w = i as f32 / 8.0; v(sd * mix(9.0, 2.0, w * w), mix(-10.0, -34.0, w), t + mix(13.5, 11.5, w)) }).collect();
                bone(b, &jaw, 3.0, 1.7);
                for (i, p) in jaw.iter().enumerate().skip(1) {
                    let long = if i == 6 { 5.6 } else { 3.2 };
                    lathe(b, PaleStone, *p - Vec3::Z * long, &[(0.0, 0.0), (0.45, long * 0.5), (0.72, long)], 6, true);
                }
                // the lower one, lying along the stairs
                let low: Vec<Vec3> = (0..=8).map(|i| { let w = i as f32 / 8.0; v(sd * mix(11.5, 7.0, w * w), mix(-6.0, -31.0, w), t + 0.6 + 6.0 * (1.0 - w).powi(3)) }).collect();
                bone(b, &low, 1.9, 1.3);
                for p in low.iter().skip(2) {
                    lathe(b, PaleStone, *p + Vec3::Z * 0.6, &[(0.62, 0.0), (0.40, 1.2), (0.0, 2.7)], 6, true);
                }
                // horns swept back from the brow
                let h: Vec<Vec3> = (0..=8).map(|i| { let w = i as f32 / 8.0; c + v(sd * (8.0 + 15.0 * w), 2.0 + 13.0 * w * w, 7.0 + 17.0 * w - 3.0 * w * w) }).collect();
                bone(b, &h, 2.4, 0.5);
            }
            // (the snout's top joins them)
            for i in 0..6 {
                let w = i as f32 / 6.0;
                bar(b, PaleStone, v(0.0, mix(-12.0, -31.0, w), t + mix(18.0, 13.0, w)), v(0.0, mix(-12.0, -31.0, w + 0.17), t + mix(18.0, 13.0, w + 0.17)), mix(4.6, 2.6, w));
            }
            // lantern towers in the marsh's own way at the four corners, the tallest behind
            for (x, y, r, h) in [(-38.0f32, 4.0f32, 4.6f32, 24.0f32), (38.0, 4.0, 4.6, 28.0), (-36.0, 48.0, 5.2, 38.0), (36.0, 48.0, 5.8, 50.0)] {
                tower(b, v(x, y, t), r, h, 16.0, Top::Plain, true, 24, s);
            }
            portal(b, &front.at(0.0, 2.2, 0.0), 4.4, 5.2, 3);
        }
        Order::Salt => {
            block(b, v(-30.0, -2.0, t), v(30.0, 46.0, t + 12.0), 1, false);
            hull(b, v(0.0, 22.0, t + 15.0), 58.0, 17.0, 13.0);
            for (x, y, r, h) in [(-32.0f32, -4.0f32, 5.0f32, 24.0f32), (32.0, -4.0, 5.0, 28.0), (-32.0, 46.0, 5.0, 34.0), (32.0, 46.0, 4.4, 26.0)] {
                tower(b, v(x, y, t), r, h, 8.0, Top::Walk, true, 24, s);
            }
            portal(b, &front.at(0.0, 2.0, 0.0), 4.2, 4.6, 2);
        }
        Order::Moon => {
            // seven needles in a ring round the eighth, slender bridges from each to it
            let c = v(0.0, 20.0, t);
            for k in 0..7 {
                let a = -FRAC_PI_2 + (k as f32 + 0.5) / 7.0 * TAU;
                let h = 30.0 + 9.0 * ((k as f32 * 2.1).sin() + 1.0);
                let p = c + v(a.cos() * 27.0, a.sin() * 23.0, 0.0);
                tower(b, p, 3.4, h, 17.0, Top::Plain, false, 24, s);
                let d = v(a.cos() * 27.0, a.sin() * 23.0, 0.0);
                let fl = Fr { o: c, u: d.normalize(), n: d.normalize().cross(Vec3::Z) };
                flyer(b, &fl, d.length() - 3.0, 14.0, 7.6, 27.0, 1.2);
            }
            lathe(b, PaleStone, c, &[(17.0, -1.0), (17.0, 9.0), (17.6, 9.4), (17.6, 10.2), (0.0, 10.2)], 40, false);
            for k in 0..14 {
                lancet(b, &Fr::round(c, k as f32 / 14.0 * TAU - FRAC_PI_2 + 0.22, 16.98), 0.0, 1.2, 2.6, 6.8, PaleStone);
            }
            drum(b, c + Vec3::Z * 10.0, 9.5, 17.0, 12);
            tower(b, c + Vec3::Z * 26.0, 6.6, 34.0, 30.0, Top::Plain, false, 32, s);
            portal(b, &Fr::new(v(0.0, 3.4, t), 0.0), 3.8, 5.0, 3);
        }
        Order::Star => {
            // two tall crescents of towers facing each other, a gate of light between
            for sd in [-1.0f32, 1.0] {
                for k in 0..6 {
                    let f = k as f32 / 5.0;
                    let a = mix(-1.15, 1.15, f);
                    let p = v(sd * (13.0 + 24.0 * a.cos()), 20.0 + 25.0 * a.sin(), t);
                    let h = 22.0 + 34.0 * (1.0 - (f - 0.62).abs() * 1.45);
                    tower(b, p, 3.0 + 1.2 * (1.0 - (f - 0.6).abs()), h, 15.0, Top::Plain, false, 24, s);
                    if k < 5 {
                        let a2 = mix(-1.15, 1.15, (k + 1) as f32 / 5.0);
                        let q = v(sd * (13.0 + 24.0 * a2.cos()), 20.0 + 25.0 * a2.sin(), t);
                        let (m, d) = ((p + q) * 0.5, q - p);
                        let g = Fr::new(m, d.y.atan2(d.x));
                        let half = d.length() / 2.0;
                        fbox(b, PaleStone, &g, (-half, half), (-1.6, 1.6), (-1.0, 15.0));
                        for w in [-1.0f32, 1.0] {
                            lancet(b, &Fr { n: g.n * w, u: g.u * w, ..g }.at(0.0, 1.6, 0.0), 0.0, 2.0, 3.4, 10.5, PaleStone);
                        }
                        balustrade(b, g.p(-half, 0.0, 15.0), g.p(half, 0.0, 15.0), 1.2, 0.8, 5);
                    }
                }
            }
            let c = v(0.0, 24.0, t);
            colonnade(b, c, 11.5, 12.0, 16);
            drum(b, c, 7.5, 24.0, 10);
            for k in 0..8 {
                let a = (k as f32 + 0.5) / 8.0 * TAU;
                pinnacle(b, c + v(a.cos() * 11.5, a.sin() * 11.5, 13.3), a, 1.3, 9.0);
            }
            crown(b, c + Vec3::Z * 24.0, 8.4, 30.0, 32);
            portal(b, &Fr::new(v(0.0, 12.4, t), 0.0), 3.6, 5.0, 3);
        }
        Order::Ember => {
            // a keep that burns inside, great horns closing over it
            let c = v(0.0, 22.0, t);
            for (k, (r, h)) in [(22.0f32, 14.0f32), (16.0, 14.0), (10.5, 18.0)].into_iter().enumerate() {
                let z = [0.0f32, 13.0, 26.0][k];
                lathe(b, PaleStone, c, &[(r + 1.5, z - 1.0), (r, z + 1.5), (r * 0.94, z + h - 1.5), (r * 1.05, z + h - 0.8), (r * 1.05, z + h), (r * 0.6, z + h)], 8, true);
                for j in 0..8 {
                    let f = Fr::new(c, j as f32 / 8.0 * TAU).at(0.0, r * 0.955, z);
                    lancet(b, &f, 0.0, 2.6, r * 0.34, h - 5.2, PaleStone);
                }
            }
            flame(b, c + Vec3::Z * 43.0, 7.0, 17.0);
            for k in 0..8 {
                let a = (k as f32 + 0.5) / 8.0 * TAU;
                big_horn(b, c, a, 23.0, 2.7, 58.0 + 8.0 * (k as f32 * 1.7).sin());
            }
            for sd in [-1.0f32, 1.0] {
                for (x, y, h) in [(36.0f32, -4.0f32, 26.0f32), (42.0, 22.0, 34.0), (36.0, 47.0, 30.0)] {
                    tower(b, v(sd * x, y, t), 4.0, h, 17.0, Top::Walk, true, 24, s);
                }
            }
            portal(b, &Fr::new(v(0.0, 0.4, t), 0.0).at(0.0, 1.0, 0.0), 4.6, 5.4, 4);
        }
        Order::Nyx => {
            // spires crowding up to the tallest, a red rose in the front
            gable_shell(b, &front.at(0.0, 3.0, 0.0), 9.5, 27.0, 17.0, 2.2);
            rose(b, &front.at(0.0, 3.0, 0.0), 0.0, 21.0, 6.6, -0.06, 14);
            portal(b, &front.at(0.0, 3.0, 0.0), 4.4, 4.8, 4);
            hall(b, &Fr::new(v(0.0, 22.0, 0.0), FRAC_PI_2), (-24.0, 24.0), 9.0, (t, t + 26.0), 20.0, 7, [false, true]);
            tower(b, v(0.0, 30.0, t), 6.4, 58.0, 38.0, Top::Plain, false, 32, s);
            for sd in [-1.0f32, 1.0] {
                for (x, y, r, h, c) in [(13.5f32, -3.0f32, 3.8f32, 40.0f32, 22.0f32), (15.0, 14.0, 3.0, 34.0, 18.0), (16.0, 32.0, 3.6, 46.0, 24.0), (14.0, 47.0, 3.0, 37.0, 19.0), (25.0, 4.0, 3.2, 27.0, 17.0), (28.0, 22.0, 3.4, 33.0, 20.0), (26.0, 41.0, 3.0, 29.0, 17.0), (38.0, -6.0, 3.6, 21.0, 15.0), (41.0, 16.0, 2.8, 19.0, 13.0), (39.0, 38.0, 3.4, 24.0, 16.0)] {
                    tower(b, v(sd * x, y, t), r, h + rnd(s) * 5.0, c, if r > 3.5 { Top::Walk } else { Top::Plain }, false, 20, s);
                }
                let fl = Fr::new(v(0.0, 14.0, t), 0.0);
                flyer(b, &fl, sd * 24.0, 12.0, sd * 17.6, 26.0, 1.2);
                block(b, v((sd * 17.0).min(sd * 40.0), 6.0, t), v((sd * 17.0).max(sd * 40.0), 44.0, t + 12.0), 1, false);
            }
        }
        Order::Jarl => {
            // three great roofs one over another, dragons' heads at their ends
            for (z, half, long, rise) in [(0.0f32, 19.0f32, 32.0f32, 17.0f32), (14.0, 13.0, 26.0, 15.0), (26.0, 7.5, 19.0, 17.0)] {
                let f = Fr::new(v(0.0, 21.0, t + z), FRAC_PI_2);
                fbox(b, Timber, &f, (-long, long), (-half * 0.92, half * 0.92), (-1.0, 11.0));
                for k in -6i32..=6 {
                    for w in [-1.0f32, 1.0] {
                        let x = k as f32 * long / 6.6;
                        fbox(b, Timber, &f, (x - 0.45, x + 0.45), (w * half * 0.92 - 0.35, w * half * 0.92 + 0.35), (-1.0, 11.0));
                        let g = Fr { u: f.u * w, n: f.n * w, ..f }.at(0.0, half * 0.93, 0.0);
                        if k < 6 {
                            lancet(b, &g, w * (x + long / 13.2), 2.5, 1.6, 6.0, PaleStone);
                        }
                    }
                }
                pitched(b, &f, (-long, long), half, 10.0, rise, 2.2, [true, true], Slate);
                for e in [-1.0f32, 1.0] {
                    dragon(b, f.p(e * (long + 1.0), 0.0, 10.0 + rise), f.u * e, 5.0);
                }
            }
            let g = Fr::new(v(0.0, -12.0, t), 0.0);
            portal(b, &g, 4.6, 5.0, 3);
            for sd in [-1.0f32, 1.0] {
                for (x, y, h) in [(26.0f32, -8.0f32, 24.0f32), (30.0, 48.0, 28.0), (46.0, 18.0, 20.0)] {
                    square_tower(b, v(sd * x, y, t), 4.0, h);
                }
            }
        }
        Order::Frost => {
            block(b, v(-26.0, 2.0, t), v(26.0, 46.0, t + 20.0), 2, false);
            block(b, v(-12.0, 14.0, t + 19.0), v(12.0, 38.0, t + 40.0), 2, false);
            eaves(b, v(0.0, 26.0, t + 41.0), 14.5, 0.3, 26.0, 4);
            finial(b, v(0.0, 26.0, t + 66.0), 5.0);
            for (x, y, w, h) in [(27.0f32, 1.0f32, 5.2f32, 32.0f32), (27.0, 47.0, 5.2, 36.0), (44.0, 12.0, 3.8, 22.0), (44.0, 38.0, 3.8, 24.0), (13.0, 13.0, 3.2, 46.0), (13.0, 39.0, 3.2, 48.0)] {
                for sd in [-1.0f32, 1.0] {
                    square_tower(b, v(sd * x, y, t), w, h + rnd(s) * 2.0);
                }
            }
            portal(b, &front.at(0.0, -2.0, 0.0), 5.2, 6.0, 4);
            for sd in [-1.0f32, 1.0] {
                banner(b, &front.at(sd * 14.0, -1.7, 18.0), 3.0, 11.0, sd);
            }
        }
        Order::Khaz => {
            // one great stepped mass, a door for giants, fires on every step
            let mut z = 0.0;
            for (half, deep, h) in [(38.0f32, 26.0f32, 16.0f32), (30.0, 21.0, 15.0), (21.0, 15.5, 14.0), (12.0, 10.0, 16.0)] {
                block(b, v(-half, 21.0 - deep, t + z), v(half, 21.0 + deep, t + z + h), 1, false);
                for sd in [-1.0f32, 1.0] {
                    for y in [21.0 - deep + 2.4, 21.0 + deep - 2.4] {
                        crown(b, v(sd * (half - 2.4), y, t + z + h), 2.2, 4.0, 12);
                    }
                }
                z += h - 1.0;
            }
            let g = Fr::new(v(0.0, -5.0, t), 0.0);
            let hole = Hole { x: 0.0, sill: 0.0, spring: 15.0, r: 7.0, k: 1.0, segs: 28 };
            holed_wall(b, PaleStone, &g.at(0.0, 5.0, 0.0), (-13.0, 13.0), (0.0, 27.0), hole, 5.0);
            pane(b, Door, &g.at(0.0, 5.0, 0.0), hole, -4.6);
            band(b, Gold, &g.at(0.0, 5.0, 0.0), hole, 1.1, -0.3, 0.5);
            voussoirs(b, PaleStone, &g.at(0.0, 5.0, 0.0), Hole { r: 8.3, ..hole }, 1.6, -0.2, 0.7, 17);
            fbox(b, PaleStone, &g, (-13.6, 13.6), (-1.0, 5.6), (27.0, 29.0));
            for sd in [-1.0f32, 1.0] {
                fbox(b, PaleStone, &g, (sd * 13.0 - 0.5, sd * 13.0 + 0.5), (-1.0, 5.0), (0.0, 27.0));
                axe(b, &g.at(sd * 19.0, 1.0, 0.0), 24.0);
            }
        }
        Order::Wind => {
            // tall open towers, pennants from each, bridges high between them
            for (k, (x, y, h)) in [(0.0f32, 30.0f32, 62.0f32), (-20.0, 14.0, 44.0), (20.0, 14.0, 48.0), (-32.0, 38.0, 36.0), (32.0, 38.0, 33.0), (-9.0, 0.0, 28.0), (9.0, 0.0, 28.0), (-44.0, 10.0, 24.0), (44.0, 10.0, 26.0)].into_iter().enumerate() {
                open_tower(b, v(x, y, t), if k == 0 { 6.5 } else { 4.2 }, h);
            }
            for (p, q, z) in [((-20.0f32, 14.0f32), (0.0f32, 30.0f32), 33.0f32), ((20.0, 14.0), (0.0, 30.0), 33.0), ((-32.0, 38.0), (0.0, 30.0), 25.0), ((32.0, 38.0), (0.0, 30.0), 25.0), ((-44.0, 10.0), (-20.0, 14.0), 17.0), ((44.0, 10.0), (20.0, 14.0), 17.0)] {
                let (p, q) = (v(p.0, p.1, t + z), v(q.0, q.1, t + z));
                let d = q - p;
                let g = Fr::new(p.lerp(q, 0.5), d.y.atan2(d.x));
                let half = d.length() / 2.0;
                fbox(b, PaleStone, &g, (-half, half), (-1.5, 1.5), (-0.7, 0.0));
                for w in [-1.4f32, 1.4] {
                    balustrade(b, g.p(-half, w, 0.0), g.p(half, w, 0.0), 1.1, 0.8, 5);
                }
            }
            block(b, v(-26.0, 4.0, t), v(26.0, 44.0, t + 9.0), 1, true);
            portal(b, &front.at(0.0, -4.0, 0.0), 3.8, 4.6, 3);
        }
        Order::Khan => {
            // a tent of gold and stone: a low wide drum, a roof swept up to a crown, smaller ones round it
            for (x, y, r, h) in [(0.0f32, 22.0f32, 25.0f32, 13.0f32), (-40.0, 8.0, 10.0, 8.0), (40.0, 8.0, 10.0, 8.0), (-42.0, 38.0, 11.0, 8.0), (42.0, 38.0, 11.0, 8.0)] {
                let c = v(x, y, t);
                drum(b, c, r, h, ((r * 0.8) as u32).max(8));
                let up = r * 1.25;
                let prof: Vec<(f32, f32)> = [(1.10f32, -0.02f32), (0.86, 0.13), (0.60, 0.30), (0.38, 0.50), (0.23, 0.72), (0.18, 0.80)].map(|(q, k)| (q * r, k * up)).to_vec();
                smooth_cone(b, Slate, c + Vec3::Z * h, &prof, 40, 1.0 + r * 0.08);
                for k in 0..16 {
                    let a = k as f32 / 16.0 * TAU;
                    let at = |(q, z): (f32, f32)| c + v(a.cos() * (q + 0.06), a.sin() * (q + 0.06), h + z);
                    for w in prof.windows(2) {
                        bar(b, Gold, at(w[0]), at(w[1]), r * 0.018 + 0.05);
                    }
                }
                lathe(b, LitGlass, c + Vec3::Z * (h + up * 0.78), &[(r * 0.17, 0.0), (r * 0.17, up * 0.13)], 12, true);
                onion(b, c + Vec3::Z * (h + up * 0.91), r * 0.20, r * 0.52, 20);
            }
            for sd in [-1.0f32, 1.0] {
                for y in [-8.0f32, 50.0] {
                    minaret(b, v(sd * 26.0, y, t), 2.3, 36.0);
                }
            }
            portal(b, &Fr::new(v(0.0, -3.0, t), 0.0).at(0.0, 0.6, 0.0), 4.4, 5.0, 3);
        }
    }
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// A slender tower with two balconies and a small onion on top.
fn minaret(b: &mut Builder, c: Vec3, r: f32, h: f32) {
    lathe(b, PaleStone, c, &[(r * 1.4, -1.0), (r * 1.4, h * 0.10), (r * 1.1, h * 0.12), (r, h * 0.14), (r * 0.86, h * 0.52), (r * 1.5, h * 0.56), (r * 1.5, h * 0.575), (r * 0.80, h * 0.575), (r * 0.70, h * 0.82), (r * 1.25, h * 0.85), (r * 1.25, h * 0.865), (r * 0.6, h * 0.865), (r * 0.6, h * 0.95), (r * 0.8, h * 0.96)], 20, false);
    for (z, q) in [(0.575f32, 1.45f32), (0.865, 1.2)] {
        for k in 0..12 {
            let f = Fr::round(c, k as f32 / 12.0 * TAU, r * q);
            fbox(b, PaleStone, &f, (-0.12, 0.12), (-0.12, 0.12), (h * z, h * z + 1.1));
        }
        lathe(b, PaleStone, c + Vec3::Z * (h * z + 1.1), &[(r * q - 0.18, 0.0), (r * q + 0.18, 0.0), (r * q + 0.18, 0.2), (r * q - 0.18, 0.2), (r * q - 0.18, 0.0)], 20, false);
    }
    for (z, n) in [(0.22f32, 4u32), (0.40, 4), (0.66, 4)] {
        for k in 0..n {
            lancet(b, &Fr::round(c, k as f32 / n as f32 * TAU - FRAC_PI_2, r * mix(1.0, 0.76, z)), 0.0, h * z, r * 0.4, h * 0.07, PaleStone);
        }
    }
    onion(b, c + Vec3::Z * h * 0.955, r * 0.80, r * 2.6, 20);
}

/// A square tower, `w` half across, `h` to its walk, roofed the way of the city.
fn square_tower(b: &mut Builder, c: Vec3, w: f32, h: f32) {
    block(b, c - Vec3::new(w, w, 0.0), c + Vec3::new(w, w, h), ((h / 9.0) as u32).max(2), false);
    for k in 0..4 {
        let f = Fr::new(c, k as f32 * FRAC_PI_2);
        fbox(b, PaleStone, &f, (-w - 0.5, w + 0.5), (w - 0.4, w + 0.5), (h - 1.4, h));
        fbox(b, PaleStone, &f.at(w - 0.3, w - 0.3, 0.0), (-0.7, 0.7), (-0.7, 0.7), (-1.0, h - 1.4));
    }
    crown(b, c + Vec3::Z * (h + 0.2), w * 0.98, w * 3.2, 24);
}

/// A tower of open arches in storeys, a pennant flying from it.
fn open_tower(b: &mut Builder, c: Vec3, r: f32, h: f32) {
    let floors = ((h / (r * 2.6)) as u32).max(2);
    let fh = h / floors as f32;
    for k in 0..floors {
        let z = k as f32 * fh;
        lathe(b, PaleStone, c, &[(r * 1.12, z - 0.4), (r * 1.18, z), (r * 1.18, z + 0.5), (r * 0.4, z + 0.5)], 24, false);
        lathe(b, PaleStone, c, &[(r * 0.34, z), (r * 0.34, z + fh)], 12, false);
        for j in 0..8 {
            let a = (j as f32 + 0.5) / 8.0 * TAU;
            let p = c + Vec3::new(a.cos() * r, a.sin() * r, z + 0.5);
            lathe(b, PaleStone, p, &[(r * 0.15, 0.0), (r * 0.15, 0.4), (r * 0.10, 0.7), (r * 0.09, fh * 0.62), (r * 0.16, fh * 0.70)], 8, false);
            let f = Fr::round(c, a + PI / 8.0, r * 0.93);
            let half = r * (PI / 8.0).tan();
            holed_wall(b, PaleStone, &f, (-half, half), (z + fh * 0.55, z + fh), Hole { x: 0.0, sill: z + fh * 0.55, spring: z + fh * 0.62, r: half * 0.78, k: 1.3, segs: 12 }, 0.5);
        }
    }
    lathe(b, PaleStone, c, &[(r * 1.12, h - 0.4), (r * 1.2, h), (r * 1.2, h + 0.5), (0.0, h + 0.5)], 24, false);
    crown(b, c + Vec3::Z * (h + 0.5), r * 1.15, r * 4.2, 24);
    // the pennant
    let f = Fr::round(c + Vec3::Z * (h * 0.92), -FRAC_PI_2, r * 1.1);
    banner(b, &f, r * 0.62, h * 0.30, r);
}

/// A dome like half a shell: ribs fanning up it, leaning back a little.
fn shell(b: &mut Builder, c: Vec3, r: f32, h: f32, lean: f32) {
    let (rows, cols) = (14usize, 60usize);
    let at = |i: usize, k: usize| {
        let (t, a) = (i as f32 / rows as f32, k as f32 / cols as f32 * TAU - FRAC_PI_2);
        let rib = 1.0 + 0.055 * (a * 15.0).cos() * (1.0 - t).powf(0.4);
        let q = r * (1.0 - t.powf(2.1)).max(0.0).powf(0.62) * rib;
        c + Vec3::new(a.cos() * q, a.sin() * q + lean * r * t * t, h * t)
    };
    for i in 0..rows {
        for k in 0..cols {
            let p = [at(i, k), at(i, k + 1), at(i + 1, k + 1), at(i + 1, k)];
            let out = (p[0] + p[2]) * 0.5 - (c + Vec3::Z * h * 0.25);
            let mut n = (p[2] - p[0]).cross(p[3] - p[1]);
            if n.length_squared() < 1e-9 {
                continue;
            }
            if n.dot(out) < 0.0 {
                n = -n;
            }
            let n = n.normalize();
            let uv = |i: usize, k: usize| [k as f32 / cols as f32 * TAU * r / 3.0, i as f32 / rows as f32 * h / 3.0];
            patch(b, if i < 2 { PaleStone } else { Slate }, p, [n; 4], [uv(i, k), uv(i, k + 1), uv(i + 1, k + 1), uv(i + 1, k)]);
        }
    }
    for k in 0..15 {
        let j = k * cols / 15;
        for i in 2..rows - 1 {
            bar(b, Gold, at(i, j), at(i + 1, j), r * 0.02);
        }
    }
    for k in 0..15 {
        let a = (k as f32 + 0.5) / 15.0 * TAU - FRAC_PI_2;
        lancet(b, &Fr::round(c, a, r * 0.965), 0.0, 1.0, r * 0.20, h * 0.10 + 1.6, PaleStone);
    }
    finial(b, at(rows, 0), r * 0.28);
}

/// A tower wound like a sea snail's shell, a ramp of windows climbing it.
fn whorl(b: &mut Builder, c: Vec3, r: f32, h: f32) {
    let turns = 6.0f32;
    let line: Vec<Vec3> = (0..=150).map(|k| { let t = k as f32 / 150.0; let a = t * turns * TAU; let q = r * 0.62 * (1.0 - t).powf(0.75); c + Vec3::new(a.cos() * q, a.sin() * q, h * (t * 0.86 + 0.06)) }).collect();
    tapering(b, PaleStone, &line, &|t| r * 0.62 * (1.0 - t).powf(0.7) + 0.15, 14);
    smooth_cone(b, PaleStone, c, &[(r * 1.05, -1.0), (r * 0.95, h * 0.06), (r * 0.7, h * 0.3), (r * 0.3, h * 0.7), (0.0, h * 0.94)], 24, 1.0);
    for k in 3..26 {
        let t = k as f32 / 30.0;
        let a = t * turns * TAU;
        let q = r * 0.62 * (1.0 - t).powf(0.75) + r * 0.62 * (1.0 - t).powf(0.7);
        lancet(b, &Fr::round(c + Vec3::Z * h * (t * 0.86 + 0.06), a, q - 0.04), 0.0, -r * 0.18, r * 0.16, r * 0.42, PaleStone);
    }
    finial(b, c + Vec3::Z * h * 0.91, 6.0);
}

/// A galleon's hull set on blocks as a hall: its bow to +X, a deck, a high stern of lit windows, three masts.
fn hull(b: &mut Builder, c: Vec3, long: f32, tall: f32, half: f32) {
    harbor::ship_hull(b, c, long, tall, half);
    // her masts still stand, flags on them
    for (x, h) in [(-0.27f32, 0.42f32), (0.02, 0.60), (0.27, 0.46)] {
        let foot = c + Vec3::new(x * long, 0.0, tall * 0.7);
        let top = foot + Vec3::Z * h * long;
        tapering(b, Timber, &[foot, foot.lerp(top, 0.5), top], &|t| mix(0.75, 0.25, t), 9);
        lathe(b, Timber, foot.lerp(top, 0.62), &[(0.6, -0.8), (1.7, 0.0), (1.8, 1.0), (1.6, 1.0), (1.5, 0.1), (0.0, 0.1)], 14, false);
        for (t, w) in [(0.40f32, 0.20f32), (0.82, 0.13)] {
            let p = foot.lerp(top, t);
            tapering(b, Timber, &[p - Vec3::X * w * long * 0.8, p, p + Vec3::X * w * long * 0.8], &|t| 0.36 * (1.2 - (t - 0.5).abs()), 7);
        }
        banner(b, &Fr::new(foot.lerp(top, 0.80) - Vec3::Y * 0.2, 0.0), long * 0.075, long * 0.15, x * 9.0);
        finial(b, top, 3.0);
        for sd in [-1.0f32, 1.0] {
            for k in 0..4 {
                bar(b, Iron, foot.lerp(top, 0.62), c + Vec3::new(x * long + (k as f32 - 1.5) * 1.6, sd * half * 0.92, tall), 0.09);
            }
        }
    }
    for x in [-0.34f32, -0.16, 0.06, 0.26] {
        for y in [-1.0f32, 1.0] {
            b.boxr(Timber, c + Vec3::new(x * long, y * half * 0.75, -tall * 0.30), Vec3::new(1.0, 1.0, tall * 0.9), Quat::from_rotation_x(y * 0.30));
        }
    }
}

/// A planted urn: a round stone tub with a green tree in it.
fn planted(b: &mut Builder, c: Vec3, r: f32, s: &mut u64) {
    lathe(b, PaleStone, c, &[(r * 0.7, 0.0), (r, r * 0.6), (r * 1.1, r * 0.65), (r * 1.1, r * 0.8), (0.0, r * 0.8)], 10, false);
    lathe(b, Timber, c, &[(r * 0.12, r * 0.7), (r * 0.09, r * 2.2)], 6, false);
    let q = 1.0 + rnd(s) * 0.5;
    smooth_cone(b, Surface::Shutter, c + Vec3::Z * r * 1.7, &[(r * 0.3, 0.0), (r * 0.95 * q, r * 0.5), (r * 0.9 * q, r * 1.3), (r * 0.5, r * 2.1), (0.0, r * 2.5)], 9, 1.0);
}

/// A horn as tall as a keep, springing from the ground and closing over it.
fn big_horn(b: &mut Builder, c: Vec3, a: f32, out: f32, r: f32, h: f32) {
    let d = Vec3::new(a.cos(), a.sin(), 0.0);
    let line: Vec<Vec3> = (0..=16).map(|k| { let t = k as f32 / 16.0; c + d * (out * (1.0 + 0.30 * (t * PI * 0.95).sin() - 0.80 * t * t)) + Vec3::Z * (h * t - 1.0) }).collect();
    tapering(b, Slate, &line, &|t| r * (1.0 - t * t).max(0.0).powf(0.7) + 0.04, 10);
    for k in 1..7 {
        let i = k * 2;
        let t = i as f32 / 16.0;
        let q = r * (1.0 - t * t).powf(0.7);
        lathe(b, Gold, line[i], &[(q * 1.02, -0.3), (q * 1.14, 0.0), (q * 1.02, 0.3)], 12, false);
    }
}

/// A carved dragon's head on a gable's end, neck and jaws, looking along `way`.
fn dragon(b: &mut Builder, p: Vec3, way: Vec3, h: f32) {
    let at = |x: f32, z: f32| p + way * x * h + Vec3::Z * z * h;
    tapering(b, Timber, &[at(-0.5, -0.2), at(0.0, 0.05), at(0.30, 0.45), at(0.35, 0.85), at(0.60, 1.10), at(1.0, 1.06)], &|t| h * mix(0.15, 0.075, t), 8);
    tapering(b, Timber, &[at(0.62, 1.04), at(0.85, 0.92), at(1.0, 0.90)], &|t| h * mix(0.055, 0.02, t), 6);
    for z in [0.16f32, -0.16] {
        let side = way.cross(Vec3::Z) * z * h;
        tapering(b, Gold, &[at(0.52, 1.15) + side * 0.5, at(0.30, 1.35) + side, at(0.08, 1.38) + side * 1.4], &|t| h * mix(0.045, 0.01, t), 6);
        b.boxr(LitGlass, at(0.74, 1.13) + side * 0.45, Vec3::splat(h * 0.05), Quat::IDENTITY);
    }
}

/// A great stone axe standing on its haft beside a door.
fn axe(b: &mut Builder, f: &Fr, h: f32) {
    fbox(b, PaleStone, f, (-2.4, 2.4), (-2.4, 2.4), (-1.0, 3.0));
    fbox(b, PaleStone, f, (-0.7, 0.7), (-0.7, 0.7), (3.0, h));
    for sd in [-1.0f32, 1.0] {
        let g = |x: f32, d: f32, z: f32| f.p(sd * x, d, z);
        for (d, n) in [(0.55f32, f.n), (-0.55, -f.n)] {
            poly(b, Gold, &[g(0.6, d, h * 0.72), g(4.4, d * 0.2, h * 0.62), g(5.0, d * 0.2, h * 0.80), g(4.4, d * 0.2, h * 0.98), g(0.6, d, h * 0.88)], n);
        }
    }
    lathe(b, Gold, f.p(0.0, 0.0, h), &[(0.8, 0.0), (0.9, 0.4), (0.0, 2.2)], 8, false);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_city_has_its_own_palace() {
        let mut seen = Vec::new();
        for o in Order::ALL {
            let b = palace(o, 7);
            let (mut lo, mut hi, mut tris) = (Vec3::MAX, Vec3::MIN, 0);
            for (s, m) in &b.parts {
                tris += m.indices.len() / 3;
                for v in &m.vertices {
                    assert!(v.pos.iter().chain(&v.normal).chain(&v.uv).all(|c| c.is_finite()), "{o:?} {s:?}");
                    lo = lo.min(v.pos.into());
                    hi = hi.max(v.pos.into());
                }
            }
            assert!(lo.x >= -92.0 && hi.x <= 92.0 && lo.y >= -62.0 && hi.y <= 62.0, "{o:?} {lo} {hi}");
            assert!(hi.z > 60.0 && hi.z < 135.0, "{o:?} is {} tall", hi.z);
            assert!(tris < 420_000, "{o:?}: {tris}");
            assert!(!seen.contains(&(hi.z * 100.0)), "{o:?}");
            seen.push(hi.z * 100.0);
            assert!(!gate(o, 3).parts.is_empty() && !wall_tower(o, 3).parts.is_empty());
        }
        assert_eq!(WAY.get(), Way::Cone);
    }
}
