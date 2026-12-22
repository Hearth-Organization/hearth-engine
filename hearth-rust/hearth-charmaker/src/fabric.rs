//! Cloth, leather, knit and lace for any outfit: small pictures that repeat (colour, bumps, and how open, rough and
//! metal each spot is), worked out thread by thread, so a close-up shows the weave and the smaller sizes the graphics
//! card makes of them are the cheap version for far away. Every picture is this engine's own drawing.
//!
//! A garment's mesh carries its picture coordinates in metres of cloth (from its pattern); `Fabric::tile` is how many
//! metres one repeat covers, so a thread is the same size on every garment.

use glam::{Vec2, Vec3, vec2, vec3};

/// One repeat of a fabric: `n` by `n` pictures (RGBA, 8 bits).
#[derive(Clone)]
pub struct Fabric {
    pub n: usize,
    /// Metres of cloth one repeat covers (across, along).
    pub tile: Vec2,
    /// sRGB colour (multiplied by the material's colour) and how solid (lace has holes).
    pub color: Vec<u8>,
    pub normal: Vec<u8>,
    /// Red: open to light from all round; green: rough; blue: metal.
    pub orm: Vec<u8>,
}

/// How threads cross.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Weave {
    /// Over one, under one (linen, canvas).
    Plain,
    /// Over two, under two, a step along each row (wool serge, denim's slanting lines).
    Twill,
    /// Slanting lines that turn back on themselves.
    Herringbone,
    /// Over two, under two in pairs.
    Basket,
}

impl Weave {
    /// The warp (the threads along the cloth) is on top where column `x` crosses row `y`.
    fn warp_up(self, x: i32, y: i32) -> bool {
        match self {
            Weave::Plain => (x + y).rem_euclid(2) == 0,
            Weave::Twill => (x + y).rem_euclid(4) < 2,
            Weave::Herringbone => {
                let k = x.rem_euclid(16);
                let s = if k < 8 { k } else { 15 - k };
                (s + y).rem_euclid(4) < 2
            }
            Weave::Basket => (x.div_euclid(2) + y.div_euclid(2)).rem_euclid(2) == 0,
        }
    }
}

/// A yarn: how it looks up close.
#[derive(Clone, Copy, Debug)]
pub struct Yarn {
    /// Colour (linear) of the threads along the cloth and across it.
    pub warp: Vec3,
    pub weft: Vec3,
    /// How much of its place a thread fills (1: touching its neighbour).
    pub full: f32,
    /// Thick and thin places and lighter and darker threads (0 machine-even, 1 hand-spun).
    pub uneven: f32,
    /// The spun twist's slanting lines (0 none, 1 strong).
    pub twist: f32,
    pub rough: f32,
}

// ---------- small tools ----------

fn hash(x: i32, y: i32, k: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(374_761_393) ^ (y as u32).wrapping_mul(668_265_263) ^ k.wrapping_mul(2_246_822_519);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^= h >> 16;
    (h & 0xff_ffff) as f32 / 16_777_215.0
}

/// Smooth noise (0..1) that repeats every `px` by `py` cells.
fn noise(x: f32, y: f32, px: i32, py: i32, k: u32) -> f32 {
    let (xi, yi) = (x.floor() as i32, y.floor() as i32);
    let (fx, fy) = (x - x.floor(), y - y.floor());
    let (ux, uy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let at = |a: i32, b: i32| hash(a.rem_euclid(px.max(1)), b.rem_euclid(py.max(1)), k);
    let (a, b, c, d) = (at(xi, yi), at(xi + 1, yi), at(xi, yi + 1), at(xi + 1, yi + 1));
    let top = a + (b - a) * ux;
    top + (c + (d - c) * ux - top) * uy
}

/// A few sizes of it on top of each other.
fn fbm(u: f32, v: f32, cells: i32, octaves: u32, k: u32) -> f32 {
    let (mut sum, mut amp, mut c, mut all) = (0.0, 0.5, cells, 0.0);
    for o in 0..octaves {
        sum += amp * noise(u * c as f32, v * c as f32, c, c, k + o * 31);
        all += amp;
        amp *= 0.5;
        c *= 2;
    }
    sum / all
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn srgb(x: f32) -> u8 {
    let x = x.clamp(0.0, 1.0);
    let s = if x <= 0.003_130_8 { x * 12.92 } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 };
    (s * 255.0 + 0.5) as u8
}

/// What's drawn at one spot. Heights are in metres.
#[derive(Clone, Copy)]
pub struct Spot {
    pub height: f32,
    pub color: Vec3,
    pub rough: f32,
    pub metal: f32,
    pub alpha: f32,
    /// How open to light from all round.
    pub open: f32,
}

impl Default for Spot {
    fn default() -> Spot {
        Spot { height: 0.0, color: Vec3::ONE, rough: 0.8, metal: 0.0, alpha: 1.0, open: 1.0 }
    }
}

/// A grid of spots that wraps round at its edges.
pub struct Canvas {
    pub n: usize,
    pub tile: Vec2,
    pub spots: Vec<Spot>,
}

impl Canvas {
    /// Every spot worked out by `f(u, v)` (0..1 across and along), on every core.
    pub fn new(n: usize, tile: Vec2, f: impl Fn(f32, f32) -> Spot + Sync) -> Canvas {
        let mut spots = vec![Spot::default(); n * n];
        let threads = std::thread::available_parallelism().map(|x| x.get()).unwrap_or(4);
        let rows = n.div_ceil(threads);
        std::thread::scope(|s| {
            for (k, chunk) in spots.chunks_mut(rows * n).enumerate() {
                let f = &f;
                s.spawn(move || {
                    for (i, sp) in chunk.iter_mut().enumerate() {
                        let (x, y) = (i % n, k * rows + i / n);
                        *sp = f((x as f32 + 0.5) / n as f32, (y as f32 + 0.5) / n as f32);
                    }
                });
            }
        });
        Canvas { n, tile, spots }
    }

    /// Draws along a line of points (0..1 of the tile, wrapped), `half(t)` wide each side at `t` (0..1 along it) in
    /// metres: `paint(old, across -1..1, along in metres, t)` gives each spot under it its new look. A spot is painted
    /// once, by the nearest part of the line.
    pub fn stroke(&mut self, pts: &[Vec2], wrap: (bool, bool), half: impl Fn(f32) -> f32, paint: impl Fn(Spot, f32, f32, f32) -> Spot) {
        if pts.len() < 2 {
            return;
        }
        let m: Vec<Vec2> = pts.iter().map(|p| *p * self.tile).collect();
        let mut run = vec![0.0f32];
        for w in m.windows(2) {
            run.push(run[run.len() - 1] + w[0].distance(w[1]));
        }
        let total = run[run.len() - 1].max(1e-9);
        let step = self.tile / self.n as f32;
        let mut best: std::collections::HashMap<(i64, i64), (f32, f32, f32)> = Default::default();
        for (k, w) in m.windows(2).enumerate() {
            let r = half(run[k] / total).max(half(run[k + 1] / total)).max(half((run[k] + run[k + 1]) * 0.5 / total));
            let (lo, hi) = (w[0].min(w[1]) - r, w[0].max(w[1]) + r);
            let d = w[1] - w[0];
            let len2 = d.length_squared().max(1e-18);
            let side = vec2(-d.y, d.x) / len2.sqrt();
            for y in (lo.y / step.y).floor() as i64..=(hi.y / step.y).ceil() as i64 {
                for x in (lo.x / step.x).floor() as i64..=(hi.x / step.x).ceil() as i64 {
                    let p = vec2(x as f32 + 0.5, y as f32 + 0.5) * step;
                    let t = ((p - w[0]).dot(d) / len2).clamp(0.0, 1.0);
                    let off = p - (w[0] + d * t);
                    let along = run[k] + (run[k + 1] - run[k]) * t;
                    let h = half(along / total);
                    let dist = off.length();
                    if h <= 0.0 || dist > h {
                        continue;
                    }
                    let a = dist / h * off.dot(side).signum();
                    let e = best.entry((x, y)).or_insert((f32::MAX, 0.0, 0.0));
                    if dist < e.0 {
                        *e = (dist, a, along);
                    }
                }
            }
        }
        let n = self.n as i64;
        for ((x, y), (_, across, along)) in best {
            if (!wrap.0 && (x < 0 || x >= n)) || (!wrap.1 && (y < 0 || y >= n)) {
                continue;
            }
            let i = (y.rem_euclid(n) * n + x.rem_euclid(n)) as usize;
            self.spots[i] = paint(self.spots[i], across, along, along / total);
        }
    }

    /// The pictures: bumps from the heights (`deep` times as deep as they really are), hollows darker.
    pub fn finish(self, deep: f32) -> Fabric {
        let n = self.n;
        let at = |x: i64, y: i64| self.spots[(y.rem_euclid(n as i64) * n as i64 + x.rem_euclid(n as i64)) as usize].height;
        let step = self.tile / n as f32;
        let (mut color, mut normal, mut orm) = (vec![0u8; n * n * 4], vec![0u8; n * n * 4], vec![0u8; n * n * 4]);
        // how much higher the surface round a spot is, a few texels out: hollows between threads get less light
        let ring: [(i64, i64); 8] = [(3, 0), (-3, 0), (0, 3), (0, -3), (5, 5), (-5, 5), (5, -5), (-5, -5)];
        for y in 0..n as i64 {
            for x in 0..n as i64 {
                let i = (y as usize * n + x as usize) * 4;
                let s = self.spots[i / 4];
                let dx = (at(x + 1, y) - at(x - 1, y)) / (2.0 * step.x) * deep;
                let dy = (at(x, y + 1) - at(x, y - 1)) / (2.0 * step.y) * deep;
                // glTF's way: green up the picture (v runs down)
                let nn = vec3(-dx, dy, 1.0).normalize();
                let mut shut = 0.0;
                for (a, b) in ring {
                    let reach = vec2(a as f32, b as f32) * step;
                    shut += ((at(x + a, y + b) - s.height) * deep / reach.length()).clamp(0.0, 1.5);
                }
                let open = (s.open * (1.0 - shut / ring.len() as f32 * 0.75)).clamp(0.05, 1.0);
                // a little of the hollows' dark goes in the colour, so the threads still read in flat light
                let shade = 0.45 + 0.55 * open;
                for (k, c) in s.color.to_array().into_iter().enumerate() {
                    color[i + k] = srgb(c * shade);
                    normal[i + k] = ((nn.to_array()[k] * 0.5 + 0.5) * 255.0 + 0.5) as u8;
                }
                color[i + 3] = (s.alpha.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                normal[i + 3] = 255;
                orm[i] = (open * 255.0) as u8;
                orm[i + 1] = (s.rough.clamp(0.03, 1.0) * 255.0) as u8;
                orm[i + 2] = (s.metal.clamp(0.0, 1.0) * 255.0) as u8;
                orm[i + 3] = 255;
            }
        }
        Fabric { n, tile: self.tile, color, normal, orm }
    }
}

// ---------- woven cloth ----------

/// The thread on top at a crossing-by-crossing place (`x`, `y` in threads): (height, across -1..1, along in threads,
/// is it the warp, its number), or none where there's a gap. Heights in thread widths.
fn woven(w: Weave, x: f32, y: f32, yarn: &Yarn, nx: i32, ny: i32) -> Option<(f32, f32, f32, bool, i32)> {
    let (ix, iy) = (x.floor() as i32, y.floor() as i32);
    let mut top: Option<(f32, f32, f32, bool, i32)> = None;
    // up or down between two crossings, smoothly
    let ride = |here: f32, next: f32, f: f32| here + (next - here) * smooth(0.18, 0.82, f);
    for d in -1..=1 {
        // the warp thread of column ix + d
        let c = ix + d;
        let id = c.rem_euclid(nx);
        let wander = (noise(y * 0.35, id as f32 + 0.5, (ny as f32 * 0.35) as i32, nx, 3) - 0.5) * 0.22 * yarn.uneven;
        let thick = 0.5 * yarn.full * (1.0 + (noise(y * 0.5, id as f32 + 0.5, (ny as f32 * 0.5) as i32, nx, 5) - 0.5) * 0.5 * yarn.uneven);
        let a = (x - (c as f32 + 0.5 + wander)) / thick;
        if a.abs() < 1.0 {
            let fy = y - 0.5;
            let k = fy.floor() as i32;
            let up = |r: i32| if w.warp_up(c, r) { 1.0 } else { -1.0 };
            let h = ride(up(k), up(k + 1), fy - k as f32) * 0.24 + thick * (1.0 - a * a).sqrt() * 0.8;
            if top.is_none_or(|t| h > t.0) {
                top = Some((h, a, y, true, id));
            }
        }
        // the weft thread of row iy + d
        let c = iy + d;
        let id = c.rem_euclid(ny);
        let wander = (noise(x * 0.35, id as f32 + 0.5, (nx as f32 * 0.35) as i32, ny, 7) - 0.5) * 0.22 * yarn.uneven;
        let thick = 0.5 * yarn.full * (1.0 + (noise(x * 0.5, id as f32 + 0.5, (nx as f32 * 0.5) as i32, ny, 9) - 0.5) * 0.5 * yarn.uneven);
        let a = (y - (c as f32 + 0.5 + wander)) / thick;
        if a.abs() < 1.0 {
            let fx = x - 0.5;
            let k = fx.floor() as i32;
            let up = |r: i32| if w.warp_up(r, c) { -1.0 } else { 1.0 };
            let h = ride(up(k), up(k + 1), fx - k as f32) * 0.24 + thick * (1.0 - a * a).sqrt() * 0.8;
            if top.is_none_or(|t| h > t.0) {
                top = Some((h, a, x, false, id));
            }
        }
    }
    top
}

/// Woven cloth: `threads` across and along one repeat, each `pitch` metres apart.
pub fn cloth(n: usize, weave: Weave, threads: i32, pitch: f32, yarn: Yarn) -> Fabric {
    let tile = Vec2::splat(threads as f32 * pitch);
    Canvas::new(n, tile, |u, v| {
        let (x, y) = (u * threads as f32, v * threads as f32);
        let Some((h, a, along, warp, id)) = woven(weave, x, y, &yarn, threads, threads) else {
            // a gap between threads: dark, down in the cloth
            return Spot { height: -0.5 * pitch, color: (yarn.warp + yarn.weft) * 0.5 * 0.25, rough: 1.0, open: 0.35, ..Spot::default() };
        };
        let base = if warp { yarn.warp } else { yarn.weft };
        // the spun fibres run slanting round the thread
        let fibre = (along * 2.6 + a.clamp(-0.98, 0.98).asin() * 0.75 + id as f32 * 0.37) * std::f32::consts::TAU;
        let ply = fibre.sin() * 0.5 + 0.5;
        let fine = noise(along * 7.0, a * 3.0 + id as f32 * 11.0, threads * 7, 4096, 11);
        let own = (hash(id, warp as i32, 21) - 0.5) * 0.34 * yarn.uneven;
        let light = 1.0 + own + (ply - 0.5) * 0.22 * yarn.twist + (fine - 0.5) * 0.25 * yarn.twist;
        let height = (h + ply * 0.05 * yarn.twist + fine * 0.03 * yarn.twist) * pitch;
        Spot { height, color: base * light.max(0.0), rough: (yarn.rough + (0.5 - ply) * 0.1).min(1.0), open: 1.0 - 0.45 * a.abs().powi(4), ..Spot::default() }
    })
    .finish(1.5)
}

/// Natural linen, a little uneven, as shirts are made of.
pub fn linen() -> Fabric {
    cloth(512, Weave::Plain, 20, 0.000_62, Yarn { warp: vec3(0.80, 0.75, 0.65), weft: vec3(0.74, 0.69, 0.59), full: 0.93, uneven: 0.75, twist: 0.6, rough: 0.8 })
}

/// Woollen twill in two colours of yarn.
pub fn wool(warp: Vec3, weft: Vec3) -> Fabric {
    cloth(512, Weave::Twill, 24, 0.000_62, Yarn { warp, weft, full: 1.0, uneven: 0.55, twist: 1.0, rough: 0.86 })
}

/// Satin or silk: long floats lying side by side, so fine they read as a sheen with faint streaks along the cloth.
pub fn satin(n: usize, warp: Vec3, weft: Vec3, rough: f32) -> Fabric {
    let threads = 72;
    let pitch = 0.000_26;
    let tile = Vec2::splat(threads as f32 * pitch);
    Canvas::new(n, tile, |u, v| {
        let (x, y) = (u * threads as f32, v * threads as f32);
        let ix = x.floor() as i32;
        let a = (x - ix as f32 - 0.5) * 2.0;
        // each warp float dips under one weft in eight, a different one from its neighbour's
        let fy = y / 8.0 + (ix * 3).rem_euclid(8) as f32 / 8.0;
        let dip = 1.0 - smooth(0.0, 0.09, (fy - fy.floor() - 0.5).abs());
        let id = ix.rem_euclid(threads);
        let own = hash(id, 1, 77) - 0.5;
        let slub = noise(id as f32 + 0.5, v * 5.0, threads, 5, 79) - 0.5;
        let color = warp.lerp(weft, dip * 0.35) * (1.0 + own * 0.12 + slub * 0.12);
        let height = ((1.0 - a * a).max(0.0).sqrt() * 0.32 - dip * 0.10 + own * 0.12) * pitch;
        Spot { height, color, rough: rough + dip * 0.15 + own * 0.05, open: 1.0 - dip * 0.15, ..Spot::default() }
    })
    .finish(0.5)
}

// ---------- knitting ----------

/// Knitted yarn, each stitch a real loop: `ribs` columns of plain stitches then the same of stitches seen from the
/// back (0: all plain, smooth stocking stitch). `across` stitches a repeat, each `gauge` metres wide.
pub fn knit(n: usize, across: i32, ribs: i32, gauge: f32, yarn: Yarn) -> Fabric {
    let rows = (across as f32 / 0.78).round() as i32;
    let row_h = across as f32 / rows as f32;
    let tile = Vec2::splat(across as f32 * gauge);
    // one stitch's loop, in stitch widths: a wave that leans over its own neighbours and reaches into the next row
    let loop_at = |t: f32| -> Vec3 {
        let tau = std::f32::consts::TAU;
        let p = t * tau;
        vec3(t + 0.185 * (2.0 * p).sin(), -row_h * 0.86 * p.cos() * 0.98, 0.19 * (2.0 * p).cos() * -1.0)
    };
    let samples: Vec<Vec3> = (0..=40).map(|k| loop_at(k as f32 / 40.0)).collect();
    Canvas::new(n, tile, |u, v| {
        let (x, y) = (u * across as f32, v * rows as f32 * row_h);
        let (cx, cy) = (x.floor() as i32, (y / row_h).floor() as i32);
        let mut top: Option<(f32, f32, f32, i32, i32, bool)> = None;
        for dy in -2..=2 {
            for dx in -1..=1 {
                let (sx, sy) = (cx + dx, cy + dy);
                let back = ribs > 0 && sx.rem_euclid(ribs * 2) >= ribs;
                let o = vec2(sx as f32, (sy as f32 + 0.5) * row_h);
                let (ix, iy) = (sx.rem_euclid(across), sy.rem_euclid(rows));
                let r = 0.205 * yarn.full * (1.0 + (hash(ix, iy, 31) - 0.5) * 0.16 * yarn.uneven);
                let jit = vec2(hash(ix, iy, 33) - 0.5, hash(ix, iy, 34) - 0.5) * 0.07 * yarn.uneven;
                let p = vec2(x, y) - o - jit;
                for (k, w) in samples.windows(2).enumerate() {
                    let (a, b) = (w[0], w[1]);
                    let d = (b - a).truncate();
                    let t = ((p - a.truncate()).dot(d) / d.length_squared().max(1e-9)).clamp(0.0, 1.0);
                    let c = a + (b - a) * t;
                    let off = p - c.truncate();
                    let dist = off.length();
                    if dist >= r {
                        continue;
                    }
                    let z = if back { -c.z - 0.30 } else { c.z };
                    let h = z + (r * r - dist * dist).sqrt();
                    if top.is_none_or(|q| h > q.0) {
                        let side = (d.x * off.y - d.y * off.x).signum() * dist / r;
                        top = Some((h, side, (k as f32 + t) / 40.0, ix, iy, back));
                    }
                }
            }
        }
        let Some((h, a, along, ix, iy, back)) = top else {
            return Spot { height: -0.75 * gauge, color: yarn.warp * 0.10, rough: 1.0, open: 0.15, ..Spot::default() };
        };
        // three plies twisted round each other, and the fuzz
        let fibre = (along * 9.0 + a.clamp(-0.98, 0.98).asin() * 0.62) * std::f32::consts::TAU;
        let ply = fibre.sin() * 0.5 + 0.5;
        let fine = noise(along * 90.0 + ix as f32 * 90.0, a * 4.0 + iy as f32 * 9.0, across * 90, 4096, 35);
        let own = (hash(ix, iy, 37) - 0.5) * 0.12 * yarn.uneven;
        let light = 1.0 + own + (ply - 0.5) * 0.30 * yarn.twist + (fine - 0.5) * 0.3;
        let deep = smooth(-0.45, 0.15, h);
        Spot {
            height: (h + ply * 0.045 * yarn.twist + fine * 0.02) * gauge,
            color: yarn.warp.lerp(yarn.weft, if back { 0.5 } else { 0.0 }) * light,
            rough: yarn.rough,
            open: (0.35 + 0.65 * deep) * (1.0 - 0.35 * a.abs().powi(3)),
            ..Spot::default()
        }
    })
    .finish(1.35)
}

// ---------- leather ----------

/// Leather: small pebbles of grain divided by creases, pores, soft cloudy dye. `grain` metres across a pebble;
/// `worn` rubs the tops paler and smoother.
pub fn leather(n: usize, tile: f32, grain: f32, color: Vec3, worn: f32, rough: f32) -> Fabric {
    let cells = ((tile / grain).round() as i32).max(4);
    let pebbles = |x: f32, y: f32, c: i32, k: u32| -> (f32, f32) {
        let (ix, iy) = (x.floor() as i32, y.floor() as i32);
        let (mut f1, mut f2, mut id) = (9.0f32, 9.0f32, 0.0);
        for dy in -1..=1 {
            for dx in -1..=1 {
                let (a, b) = (ix + dx, iy + dy);
                let (ra, rb) = (a.rem_euclid(c), b.rem_euclid(c));
                let p = vec2(a as f32 + 0.15 + 0.7 * hash(ra, rb, k), b as f32 + 0.15 + 0.7 * hash(ra, rb, k + 1));
                let d = p.distance(vec2(x, y));
                if d < f1 {
                    f2 = f1;
                    f1 = d;
                    id = hash(ra, rb, k + 2);
                } else if d < f2 {
                    f2 = d;
                }
            }
        }
        (f2 - f1, id)
    };
    Canvas::new(n, Vec2::splat(tile), |u, v| {
        // the grid the pebbles sit on is pushed about, so they aren't in rows
        let warp = vec2(fbm(u, v, 5, 3, 41) - 0.5, fbm(u, v, 5, 3, 43) - 0.5) * 1.6;
        let (x, y) = (u * cells as f32 + warp.x, v * cells as f32 + warp.y);
        let (e, id) = pebbles(x, y, cells, 45);
        let (e2, _) = pebbles(x * 2.0 + 0.3, y * 2.0 + 0.7, cells * 2, 55);
        let top = smooth(0.0, 0.42, e);
        let fine = smooth(0.0, 0.4, e2);
        let cloud = fbm(u, v, 3, 4, 61);
        let pore = {
            let (px, py) = (u * cells as f32 * 1.7, v * cells as f32 * 1.7);
            let (a, b) = (px.floor(), py.floor());
            let c = (cells as f32 * 1.7).round() as i32;
            let (ra, rb) = ((a as i32).rem_euclid(c), (b as i32).rem_euclid(c));
            let at = vec2(a + 0.3 + 0.4 * hash(ra, rb, 63), b + 0.3 + 0.4 * hash(ra, rb, 64));
            if hash(ra, rb, 65) > 0.72 { 1.0 - smooth(0.04, 0.13, at.distance(vec2(px, py))) } else { 0.0 }
        };
        let height = (top * 0.26 + fine * 0.06 - pore * 0.09 + (id - 0.5) * 0.05) * grain;
        let rub = worn * smooth(0.35, 0.9, top * (0.6 + 0.4 * id)) * smooth(0.35, 0.75, cloud);
        let light = 0.88 + 0.12 * top + (id - 0.5) * 0.08 + (cloud - 0.5) * 0.45;
        Spot { height, color: color * light + (color * 0.7 + Vec3::splat(0.05)) * rub * 0.6, rough: (rough + 0.18 * (1.0 - top) - rub * 0.10 + (cloud - 0.5) * 0.12).clamp(0.2, 1.0), open: 0.75 + 0.25 * top, ..Spot::default() }
    })
    .finish(1.0)
}

// ---------- drawn lines: lace and embroidery ----------

/// A smooth curve through points.
pub fn curve(p: &[Vec2], steps: usize) -> Vec<Vec2> {
    if p.len() < 3 {
        return p.to_vec();
    }
    let at = |i: i64| p[i.clamp(0, p.len() as i64 - 1) as usize];
    let mut out = Vec::new();
    for i in 0..p.len() as i64 - 1 {
        let (a, b, c, d) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        for s in 0..steps {
            let t = s as f32 / steps as f32;
            out.push(0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t + (3.0 * b - a - 3.0 * c + d) * t * t * t));
        }
    }
    out.push(p[p.len() - 1]);
    out
}

/// A leaf or petal from `at`, `len` long, `wide` at its middle, bending by `bend`: its middle line and its outline.
fn leaf(at: Vec2, angle: f32, len: f32, wide: f32, bend: f32) -> (Vec<Vec2>, Vec<Vec2>) {
    let mut mid = Vec::new();
    let (mut p, mut a) = (at, angle);
    let steps = 18;
    for _ in 0..=steps {
        mid.push(p);
        p += vec2(a.cos(), a.sin()) * len / steps as f32;
        a += bend / steps as f32;
    }
    let edge = |s: f32| -> Vec<Vec2> {
        (0..=steps)
            .map(|i| {
                let t = i as f32 / steps as f32;
                let d = (mid[(i + 1).min(steps)] - mid[i.saturating_sub(1)]).normalize_or(Vec2::X);
                mid[i] + vec2(-d.y, d.x) * s * wide * 0.5 * (std::f32::consts::PI * t.powf(0.8)).sin().max(0.0)
            })
            .collect()
    };
    let mut out = edge(1.0);
    out.extend(edge(-1.0).into_iter().rev());
    (mid, out)
}

/// A raised cord of lace (the thick thread round a flower): twisted, round.
fn cord(c: &mut Canvas, pts: &[Vec2], wrap: (bool, bool), half: f32, thread: Vec3) {
    c.stroke(pts, wrap, |_| half, |old, a, along, _| {
        let h = (1.0 - a * a).sqrt() * half * 1.5 + 0.000_1;
        if h < old.height && old.alpha > 0.5 {
            return old;
        }
        let ply = ((along / (half * 2.6) + a.clamp(-0.98, 0.98).asin() * 0.5) * std::f32::consts::TAU).sin() * 0.5 + 0.5;
        Spot { height: h + ply * half * 0.12, color: thread * (0.78 + 0.26 * ply), rough: 0.62, alpha: 1.0, open: 1.0 - 0.3 * a.abs().powi(3), metal: 0.0 }
    });
}

/// Fills a leaf with close threads (cloth stitch): rows of fine thread across it, small gaps between.
fn fill(c: &mut Canvas, mid: &[Vec2], wrap: (bool, bool), wide: f32, thread: Vec3, tight: f32) {
    let len = mid.windows(2).map(|w| (w[0] * c.tile).distance(w[1] * c.tile)).sum::<f32>();
    let _ = len;
    c.stroke(mid, wrap, |t| wide * 0.5 * (std::f32::consts::PI * t.powf(0.8)).sin().max(0.0), |old, a, along, _| {
        let pitch = 0.000_42;
        let row = (along / pitch).fract() - 0.5;
        let col = (a * wide * 0.5 / (pitch * 1.25)).fract().abs() - 0.5;
        let r = (1.0 - (row / (0.5 * tight)).powi(2)).max(0.0).sqrt();
        let q = (1.0 - (col / (0.42 * tight)).powi(2)).max(0.0).sqrt() * 0.8;
        let h = r.max(q);
        if h <= 0.02 {
            return if old.alpha > 0.5 { old } else { Spot { alpha: 0.0, ..old } };
        }
        Spot { height: h * pitch * 0.6, color: thread * (0.80 + 0.2 * h), rough: 0.72, alpha: 1.0, open: 0.8 + 0.2 * h, metal: 0.0 }
    });
}

/// The fine net lace is worked on: six-sided holes, `cells` across a repeat.
fn net(n: usize, tile: Vec2, cells: i32, half: f32, thread: Vec3) -> Canvas {
    let size = tile.x / cells as f32;
    let rows = (tile.y / (size * 0.866)).round().max(2.0) as i32 / 2 * 2;
    let rh = tile.y / rows as f32;
    Canvas::new(n, tile, move |u, v| {
        let p = vec2(u * tile.x, v * tile.y);
        // the two nearest hole centres: a thread runs halfway between them
        let (mut d1, mut d2) = (f32::MAX, f32::MAX);
        let iy = (p.y / rh).floor() as i32;
        for y in iy - 1..=iy + 2 {
            let shift = if y.rem_euclid(2) == 0 { 0.0 } else { 0.5 };
            let ix = (p.x / size - shift).floor() as i32;
            for x in ix - 1..=ix + 2 {
                let d = p.distance(vec2((x as f32 + shift) * size, y as f32 * rh));
                if d < d1 {
                    d2 = d1;
                    d1 = d;
                } else if d < d2 {
                    d2 = d;
                }
            }
        }
        let a = (d2 - d1) * 0.5 / half;
        if a >= 1.0 {
            return Spot { height: 0.0, color: thread, alpha: 0.0, ..Spot::default() };
        }
        Spot { height: (1.0 - a * a).sqrt() * half, color: thread * 0.92, rough: 0.7, alpha: 1.0, open: 0.9, metal: 0.0 }
    })
}

/// A lace with a pattern of our own that repeats both ways: long curling fronds sweeping across a fine net, open
/// flowers where they turn, each leaf filled with close stitches and drawn round with a thicker cord.
pub fn lace(n: usize, thread: Vec3) -> Fabric {
    let tile = vec2(0.085, 0.085);
    let mut c = net(n, tile, 50, 0.000_10, thread);
    let w = (true, true);
    let stems: [(&[(f32, f32)], f32); 5] = [
        (&[(0.05, 1.02), (0.13, 0.84), (0.10, 0.62), (0.22, 0.42), (0.42, 0.36), (0.55, 0.48), (0.50, 0.62), (0.38, 0.62), (0.36, 0.52)], 1.0),
        (&[(0.22, 0.42), (0.34, 0.22), (0.56, 0.12), (0.78, 0.18), (0.88, 0.34), (0.80, 0.46), (0.70, 0.42), (0.72, 0.34)], 1.0),
        (&[(0.56, 0.12), (0.74, 0.02), (0.92, 0.00), (1.05, 0.02)], 0.9),
        (&[(0.55, 0.48), (0.70, 0.60), (0.90, 0.62), (1.02, 0.74), (0.98, 0.88), (0.88, 0.88), (0.87, 0.79)], 0.95),
        (&[(0.13, 0.84), (0.28, 0.80), (0.42, 0.86), (0.50, 0.98), (0.44, 1.08)], 0.85),
    ];
    let mut leaves: Vec<(Vec2, f32, f32, f32, f32)> = Vec::new();
    let mut cords: Vec<Vec<Vec2>> = Vec::new();
    for (k, (s, big)) in stems.iter().enumerate() {
        let s = curve(&s.iter().map(|p| vec2(p.0, p.1)).collect::<Vec<_>>(), 14);
        let mut i = 7;
        let mut side = if k % 2 == 0 { 1.0 } else { -1.0 };
        while i + 6 < s.len() {
            let d = (s[i + 1] - s[i - 1]).normalize_or(Vec2::X);
            let t = i as f32 / s.len() as f32;
            let size = big * (1.15 - 0.55 * t) * (0.85 + 0.3 * hash(i as i32, k as i32, 5));
            leaves.push((s[i], d.y.atan2(d.x) + side * 0.72, 0.150 * size, 0.050 * size, -side * 1.15));
            side = -side;
            i += 7;
        }
        cords.push(s);
    }
    for (at, r, turn, petals) in [(vec2(0.36, 0.52), 0.080, 0.3f32, 6), (vec2(0.72, 0.34), 0.072, 0.9, 6), (vec2(0.87, 0.79), 0.066, 0.1, 5), (vec2(0.72, 0.84), 0.095, 0.5, 6)] {
        for k in 0..petals {
            let a = turn + k as f32 * std::f32::consts::TAU / petals as f32;
            leaves.push((at + vec2(a.cos(), a.sin()) * r * 0.22, a, r, r * 0.66, 0.25));
        }
    }
    for &(at, a, len, wide, bend) in &leaves {
        let (mid, out) = leaf(at, a, len, wide, bend);
        fill(&mut c, &mid, w, wide * tile.x, thread, 0.80);
        cord(&mut c, &out, w, 0.000_21, thread);
        cord(&mut c, &mid[..mid.len() * 4 / 5], w, 0.000_15, thread);
    }
    for s in &cords {
        cord(&mut c, s, w, 0.000_30, thread);
    }
    for (p, r) in [(vec2(0.36, 0.52), 0.0010), (vec2(0.72, 0.34), 0.0009), (vec2(0.87, 0.79), 0.0009), (vec2(0.72, 0.84), 0.0011)] {
        c.stroke(&[p, p + vec2(0.0005, 0.0)], w, |_| r, |_, a, _, _| Spot { height: (1.0 - a * a).max(0.0).sqrt() * r * 0.8, color: thread, rough: 0.6, alpha: 1.0, open: 1.0, metal: 0.0 });
    }
    c.finish(1.8)
}

/// A lace edging: repeats along its length (u), its top a straight sewn band (v = 0), its bottom a row of scallops
/// with little loops, nothing below them. `deep` metres from band to loops.
pub fn lace_edge(n: usize, thread: Vec3, deep: f32) -> Fabric {
    let tile = vec2(deep * 1.5, deep);
    let mut c = net(n, tile, 34, 0.000_10, thread);
    // two scallops a repeat: cut the net away below them
    let scallop = |u: f32| 0.70 + 0.20 * (std::f32::consts::PI * (u * 2.0).fract()).sin().powf(0.6);
    for (i, s) in c.spots.iter_mut().enumerate() {
        let (u, v) = ((i % n) as f32 / n as f32, (i / n) as f32 / n as f32);
        if v > scallop(u) {
            s.alpha = 0.0;
            s.height = 0.0;
        }
    }
    let w = (true, false);
    for k in 0..2 {
        let o = vec2(k as f32 * 0.5, 0.0);
        // a fan of petals in each scallop, a small star above where two meet
        for j in -2..=2 {
            let a = std::f32::consts::FRAC_PI_2 + j as f32 * 0.50;
            let len = 0.47 - 0.05 * (j as f32).abs();
            // (the tile is wider than deep: angles drawn in metres)
            let d = vec2(a.cos(), a.sin());
            let start = o + vec2(0.25, 0.30);
            let mid: Vec<Vec2> = (0..=16).map(|i| start + d * vec2(1.0 / 1.5, 1.0) * (0.03 + len * i as f32 / 16.0)).collect();
            let wide = 0.125 * deep;
            fill(&mut c, &mid, w, wide, thread, 0.88);
            let out: Vec<Vec2> = [1.0f32, -1.0]
                .iter()
                .flat_map(|&s| {
                    let mut e: Vec<Vec2> = (0..=16)
                        .map(|i| {
                            let t = i as f32 / 16.0;
                            mid[i] + vec2(-d.y, d.x) * s * vec2(1.0 / 1.5, 1.0) * 0.125 * 0.5 * (std::f32::consts::PI * t.powf(0.8)).sin()
                        })
                        .collect();
                    if s < 0.0 {
                        e.reverse();
                    }
                    e
                })
                .collect();
            cord(&mut c, &out, w, 0.000_24, thread);
        }
        for j in 0..6 {
            let a = j as f32 * std::f32::consts::TAU / 6.0;
            let p0 = o + vec2(0.0, 0.36);
            cord(&mut c, &[p0, p0 + vec2(a.cos() / 1.5, a.sin()) * 0.085], w, 0.000_30, thread);
        }
        // the scalloped rim and its loops
        let rim: Vec<Vec2> = (0..=40).map(|i| { let u = i as f32 / 40.0 * 0.5; vec2(u, scallop(u.min(0.4999))) + o }).collect();
        cord(&mut c, &rim, w, 0.000_42, thread);
        for j in 1..8 {
            let u = j as f32 / 8.0 * 0.5;
            let at = o + vec2(u, scallop(u) + 0.028);
            let ring: Vec<Vec2> = (0..=14).map(|i| { let a = i as f32 / 14.0 * std::f32::consts::TAU; at + vec2(a.cos() / 1.5, a.sin()) * 0.030 }).collect();
            cord(&mut c, &ring, w, 0.000_20, thread);
        }
    }
    for v in [0.03, 0.12] {
        cord(&mut c, &[vec2(0.0, v), vec2(0.5, v), vec2(1.0, v)], w, 0.000_40, thread);
    }
    // the band's own cross threads
    for k in 0..36 {
        let u = (k as f32 + 0.5) / 36.0;
        cord(&mut c, &[vec2(u, 0.03), vec2(u + 0.012, 0.12)], w, 0.000_22, thread);
    }
    c.finish(1.8)
}

/// Embroidery in shining thread on cloth: satin stitch, close threads laid across the shape, domed.
fn stitch(c: &mut Canvas, pts: &[Vec2], wrap: (bool, bool), half: impl Fn(f32) -> f32 + Copy, thread: Vec3, metal: f32, slant: f32) {
    c.stroke(pts, wrap, half, |old, a, along, t| {
        let h = half(t);
        let pitch = 0.000_34;
        let s = (along + a * h * slant) / pitch;
        let row = s.fract().abs() - 0.5;
        let id = s.floor() as i32;
        let dome = (1.0 - a * a).max(0.0).sqrt();
        let one = (1.0 - (row * 1.9).powi(2)).max(0.0).sqrt();
        let own = hash(id, 0, 91) - 0.5;
        let height = old.height.max(0.0) + dome * (h * 0.42).min(0.000_9) + one * pitch * 0.45;
        Spot { height, color: thread * (0.80 + 0.22 * one + own * 0.18), rough: 0.34 + own * 0.08, metal, alpha: 1.0, open: 0.55 + 0.45 * dome * (0.6 + 0.4 * one) }
    });
}

/// An embroidered trim (a braid sewn along hems, collars and cuffs): repeats along u; a curling vine with leaves and
/// small suns between two corded borders, metal thread on fine cloth. `wide` metres across.
pub fn trim(n: usize, wide: f32, ground: Vec3, thread: Vec3, second: Vec3, metal: f32) -> Fabric {
    let tile = vec2(wide * 2.0, wide);
    let threads = 96;
    let yarn = Yarn { warp: ground, weft: ground * 0.9, full: 0.98, uneven: 0.4, twist: 0.6, rough: 0.72 };
    let mut c = Canvas::new(n, tile, |u, v| {
        let (x, y) = (u * threads as f32, v * threads as f32 / 2.0);
        match woven(Weave::Twill, x, y, &yarn, threads, threads / 2) {
            Some((h, a, _, warp, id)) => Spot { height: h * tile.x / threads as f32 * 0.7, color: (if warp { yarn.warp } else { yarn.weft }) * (1.0 + (hash(id, warp as i32, 3) - 0.5) * 0.15), rough: 0.72, open: 1.0 - 0.4 * a.abs().powi(4), ..Spot::default() },
            None => Spot { height: 0.0, color: ground * 0.3, open: 0.4, ..Spot::default() },
        }
    });
    let w = (true, false);
    let m = wide;
    // the vine: one long wave a repeat, a curl in each bend
    let wave = |u: f32| 0.5 + 0.20 * (u * std::f32::consts::TAU).sin();
    let vine: Vec<Vec2> = (0..=64).map(|i| { let u = i as f32 / 64.0; vec2(u, wave(u)) }).collect();
    for (k, u0) in [(0, 0.25f32), (1, 0.75)] {
        let up = if k == 0 { -1.0 } else { 1.0 };
        // the curl turns back into the bend
        let mid = vec2(u0, 0.5 - up * -0.02);
        let curl: Vec<Vec2> = (0..=48)
            .map(|i| {
                let t = i as f32 / 48.0;
                let a = up * (std::f32::consts::FRAC_PI_2) - up * t * 8.4;
                let r = 0.235 * (1.0 - t * 0.80);
                mid + vec2(a.cos() * 0.5, a.sin()) * r
            })
            .collect();
        stitch(&mut c, &curl, w, |t| m * (0.034 - 0.016 * t), thread, metal, 0.5);
        // leaves off the outside of the bend
        for (da, len, bend) in [(-0.7f32, 0.24f32, 0.9f32), (0.0, 0.27, 0.0), (0.7, 0.24, -0.9)] {
            let at = vec2(u0 + da * 0.10, wave(u0 + da * 0.10));
            let dir = up * std::f32::consts::FRAC_PI_2 * -1.0 + da * -up;
            let mut p = Vec::new();
            let (mut q, mut a) = (at, -dir);
            for _ in 0..=12 {
                p.push(q);
                q += vec2(a.cos() * 0.5, a.sin()) * len / 13.0 * 0.72;
                a += bend * up / 13.0;
            }
            stitch(&mut c, &p, w, move |t| m * 0.052 * (std::f32::consts::PI * (0.06 + 0.94 * t).powf(0.7)).sin().max(0.02), if da == 0.0 { second } else { thread }, metal, 1.1);
        }
        // a small sun in the curl's heart
        for j in 0..8 {
            let a = j as f32 * std::f32::consts::TAU / 8.0;
            let d = vec2(a.cos() * 0.5, a.sin());
            stitch(&mut c, &[mid + d * 0.012, mid + d * 0.062], w, move |t| m * 0.016 * (1.0 - 0.6 * t), second, metal, 0.2);
        }
    }
    stitch(&mut c, &vine, w, move |_| m * 0.036, thread, metal, 0.5);
    // borders: a wide cord with a thin one inside
    for (v, half) in [(0.045, 0.036), (0.955, 0.036), (0.125, 0.012), (0.875, 0.012)] {
        stitch(&mut c, &[vec2(0.0, v), vec2(0.5, v), vec2(1.0, v)], w, move |_| m * half, if half > 0.02 { thread } else { second }, metal, 0.8);
    }
    c.finish(0.8)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn yarn() -> Yarn {
        Yarn { warp: vec3(0.4, 0.3, 0.2), weft: vec3(0.35, 0.28, 0.2), full: 0.95, uneven: 0.5, twist: 0.8, rough: 0.85 }
    }

    /// Every fabric repeats without a seam: the step over the edge is no bigger than the steps inside.
    #[test]
    fn repeats() {
        let all = [cloth(128, Weave::Plain, 8, 0.0008, yarn()), cloth(128, Weave::Twill, 16, 0.0008, yarn()), knit(128, 4, 0, 0.003, yarn()), leather(128, 0.03, 0.0015, vec3(0.3, 0.15, 0.08), 0.5, 0.5)];
        for f in all {
            let n = f.n;
            let px = |x: usize, y: usize| f.normal[(y * n + x) * 4] as i32;
            let inside: i32 = (0..n).map(|y| (px(n / 2, y) - px(n / 2 + 1, y)).abs()).sum();
            let edge: i32 = (0..n).map(|y| (px(n - 1, y) - px(0, y)).abs()).sum();
            assert!(edge < inside * 4 + 1200, "edge {edge} inside {inside}");
        }
    }

    /// Lace has holes and thread; its edging has nothing below the loops.
    #[test]
    fn lace_has_holes() {
        let l = lace(256, Vec3::ONE);
        let solid = l.color.chunks(4).filter(|c| c[3] > 127).count() as f32 / (256.0 * 256.0);
        assert!((0.2..0.85).contains(&solid), "{solid}");
        let e = lace_edge(256, Vec3::ONE, 0.03);
        assert!(e.color[(255 * 256) * 4..].chunks(4).all(|c| c[3] < 128));
    }
}
