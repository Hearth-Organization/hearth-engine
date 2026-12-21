//! Standing on Neverdeep's world: a spot of a continent at real 1 to 1 scale, built from the world map's export
//! (height.png, ground.png, view.txt from world_map.py EXPORT=folder) with the small detail the map can't hold added
//! by rules: rolling ground, grass, anime trees where the map has woods, and a few of the town's houses and the
//! castle gate for the map's place. The land around runs out to the horizon, bending with the planet (Earth-sized).
//!
//! `world_ground <land folder> <pictures folder> [shots]`; PLACE=lon,lat picks the spot (default Greywatch, on the
//! Crown Spine's southern slopes). Shots: stand, look, high.

use glam::{Mat4, Quat, Vec3};
use hearth_render::{Camera, Fog, Material, MaterialKind, MeshData, MeshId, Object, Post, Renderer, Scene, Sky, Sun, Vertex};

const R_M: f64 = 6_371_000.0;
const M_PER_DEG: f64 = 111_320.0;

struct Land {
    lon0: f64,
    lon1: f64,
    lat0: f64,
    lat1: f64,
    h: image::ImageBuffer<image::Luma<u16>, Vec<u16>>,
    g: image::RgbaImage,
}

impl Land {
    fn uv(&self, lon: f64, lat: f64) -> (f32, f32) {
        (((lon - self.lon0) / (self.lon1 - self.lon0)) as f32, ((self.lat1 - lat) / (self.lat1 - self.lat0)) as f32)
    }
    fn bilinear<F: Fn(u32, u32) -> [f32; 4]>(w: u32, h: u32, u: f32, v: f32, p: F) -> [f32; 4] {
        let x = (u * (w - 1) as f32).clamp(0.0, (w - 1) as f32);
        let y = (v * (h - 1) as f32).clamp(0.0, (h - 1) as f32);
        let (x0, y0) = (x.floor() as u32, y.floor() as u32);
        let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let (a, b, c, d) = (p(x0, y0), p(x1, y0), p(x0, y1), p(x1, y1));
        std::array::from_fn(|i| (a[i] + (b[i] - a[i]) * fx) * (1.0 - fy) + (c[i] + (d[i] - c[i]) * fx) * fy)
    }
    /// The map's height in metres above the sea (the shore at 0; the map's peaks are about 16,000 ft).
    fn height(&self, lon: f64, lat: f64) -> f32 {
        let (u, v) = self.uv(lon, lat);
        let (w, h) = self.h.dimensions();
        let raw = Self::bilinear(w, h, u, v, |x, y| [self.h.get_pixel(x, y).0[0] as f32 / 65535.0, 0.0, 0.0, 0.0])[0];
        if raw >= 0.25 { (raw - 0.25) / 0.75 * 5000.0 } else { (raw - 0.25) * 400.0 }
    }
    /// The map's painted ground colour (linear).
    fn colour(&self, lon: f64, lat: f64) -> [f32; 3] {
        let (u, v) = self.uv(lon, lat);
        let (w, h) = self.g.dimensions();
        let c = Self::bilinear(w, h, u, v, |x, y| {
            let p = self.g.get_pixel(x, y).0;
            [p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0, 1.0]
        });
        [c[0].powf(2.2), c[1].powf(2.2), c[2].powf(2.2)]
    }
}

/// Smooth noise from a fixed table (the same hills every time), 0 to 1.
fn hash(x: i64, y: i64, k: u64) -> f32 {
    let mut h = (x as u64).wrapping_mul(0x9E3779B97F4A7C15) ^ (y as u64).wrapping_mul(0xC2B2AE3D27D4EB4F) ^ k.wrapping_mul(0x165667B19E3779F9);
    h ^= h >> 31;
    h = h.wrapping_mul(0xBF58476D1CE4E5B9);
    h ^= h >> 29;
    (h & 0xFFFFFF) as f32 / 16777215.0
}
fn vnoise(x: f64, y: f64, k: u64) -> f32 {
    let (xi, yi) = (x.floor() as i64, y.floor() as i64);
    let (fx, fy) = ((x - xi as f64) as f32, (y - yi as f64) as f32);
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let a = hash(xi, yi, k) + (hash(xi + 1, yi, k) - hash(xi, yi, k)) * sx;
    let b = hash(xi, yi + 1, k) + (hash(xi + 1, yi + 1, k) - hash(xi, yi + 1, k)) * sx;
    a + (b - a) * sy
}
fn fbm(x: f64, y: f64, k: u64, oct: u32) -> f32 {
    let (mut s, mut a, mut f, mut t) = (0.0, 1.0, 1.0, 0.0);
    for o in 0..oct {
        s += vnoise(x * f, y * f, k + o as u64) * a;
        t += a;
        a *= 0.5;
        f *= 2.03;
    }
    s / t
}

/// The spot: the map's land round a place, with the rules that add what the map can't hold.
struct Spot {
    land: Land,
    clon: f64,
    clat: f64,
    coslat: f64,
    base: f64,
}

impl Spot {
    /// Longitude and latitude of a point x metres east and y north of the place.
    fn lonlat(&self, x: f64, y: f64) -> (f64, f64) {
        (self.clon + x / (M_PER_DEG * self.coslat), self.clat + y / M_PER_DEG)
    }
    /// Rolling ground the map is too coarse to hold: hills a few hundred feet, bumps a few feet.
    fn detail(&self, x: f64, y: f64) -> f32 {
        (fbm(x / 1800.0, y / 1800.0, 11, 5) - 0.5) * 90.0 + (fbm(x / 90.0, y / 90.0, 23, 3) - 0.5) * 3.0
    }
    /// Mountains the map only holds as broad swells: ridges and peaks raised in proportion to the height there.
    fn peaks(&self, x: f64, y: f64, h: f64) -> f64 {
        let amp = (h / 4200.0).clamp(0.0, 1.0).powf(1.5) * 2400.0;
        if amp <= 0.0 {
            return 0.0;
        }
        let ridge = |s: f64, k: u64| { let n = fbm(x / s, y / s, k, 4) as f64; let r = 1.0 - (2.0 * n - 1.0).abs(); r * r };
        (ridge(9000.0, 101) * 0.7 + ridge(2600.0, 131) * 0.3 - 0.35) * amp
    }
    /// Height above the sea (metres), with the mountains' peaks.
    fn elevation(&self, x: f64, y: f64) -> f64 {
        let (lo, la) = self.lonlat(x, y);
        let hm = self.land.height(lo, la) as f64;
        hm + self.peaks(x, y, hm)
    }
    /// The ground's height in the local frame (the place at 0), bending away with the planet.
    fn ground_z(&self, x: f64, y: f64, fine: bool) -> f32 {
        let (lo, la) = self.lonlat(x, y);
        let hm = self.land.height(lo, la) as f64;
        let h = hm + self.peaks(x, y, hm) - self.base - self.peaks(0.0, 0.0, self.base);
        let drop = (x * x + y * y) / (2.0 * R_M);
        (h - drop) as f32 + if fine { self.detail(x, y) } else { 0.0 }
    }
}

/// A painted ground picture (seamless, n x n, sRGB RGBA) for a kind of ground, in the anime look: flat colour in
/// soft patches, then brush marks (grass blades, pebbles, rock facets and cracks, snow sparkle) drawn wrapping round.
fn painted(kind: usize, n: usize) -> Vec<u8> {
    let mut img = vec![[0f32; 3]; n * n];
    // periodic noise, so the picture repeats without a seam
    let pn = |x: f32, y: f32, cells: i64, k: u64| -> f32 {
        let (gx, gy) = (x * cells as f32, y * cells as f32);
        let (xi, yi) = (gx.floor() as i64, gy.floor() as i64);
        let (fx, fy) = (gx - xi as f32, gy - yi as f32);
        let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
        let h = |a: i64, b: i64| hash(a.rem_euclid(cells), b.rem_euclid(cells), k);
        let a = h(xi, yi) + (h(xi + 1, yi) - h(xi, yi)) * sx;
        let b = h(xi, yi + 1) + (h(xi + 1, yi + 1) - h(xi, yi + 1)) * sx;
        a + (b - a) * sy
    };
    let (base, dark, lite): ([f32; 3], [f32; 3], [f32; 3]) = match kind {
        // (as they're stored: the colours of real ground in photos, not cartoon green)
        0 => ([0.37, 0.43, 0.22], [0.23, 0.29, 0.13], [0.54, 0.57, 0.31]), // grass
        1 => ([0.46, 0.35, 0.24], [0.30, 0.22, 0.15], [0.62, 0.50, 0.36]), // dirt
        2 => ([0.50, 0.49, 0.50], [0.30, 0.30, 0.33], [0.70, 0.70, 0.71]), // rock
        4 => ([0.66, 0.59, 0.40], [0.47, 0.41, 0.27], [0.80, 0.73, 0.52]), // dry, golden grass
        5 => ([0.36, 0.35, 0.24], [0.22, 0.22, 0.15], [0.50, 0.46, 0.32]), // scrub and heather
        _ => ([0.90, 0.93, 0.98], [0.70, 0.78, 0.90], [1.00, 1.00, 1.00]), // snow
    };
    for j in 0..n {
        for i in 0..n {
            let (u, v) = (i as f32 / n as f32, j as f32 / n as f32);
            let patch = pn(u, v, 4, 3 + kind as u64) * 0.6 + pn(u, v, 9, 5 + kind as u64) * 0.4;
            let t = ((patch - 0.5) * 2.2).clamp(-1.0, 1.0);
            let c = if t < 0.0 { [base[0] + (dark[0] - base[0]) * -t * 0.5, base[1] + (dark[1] - base[1]) * -t * 0.5, base[2] + (dark[2] - base[2]) * -t * 0.5] } else { [base[0] + (lite[0] - base[0]) * t * 0.35, base[1] + (lite[1] - base[1]) * t * 0.35, base[2] + (lite[2] - base[2]) * t * 0.35] };
            img[j * n + i] = c;
        }
    }
    let mut put = |x: f32, y: f32, c: [f32; 3], a: f32| {
        let (xi, yi) = ((x.round() as i64).rem_euclid(n as i64) as usize, (y.round() as i64).rem_euclid(n as i64) as usize);
        let p = &mut img[yi * n + xi];
        for k in 0..3 {
            p[k] += (c[k] - p[k]) * a;
        }
    };
    let mut seed = 0x51EDu64 + kind as u64 * 7919;
    let mut rnd = || { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); ((seed >> 33) as f32) / (1u64 << 31) as f32 };
    match kind {
        0 | 4 | 5 => {
            // grass blades: short curved strokes leaning one way, dark ones under, light ones on top
            for pass in 0..2 {
                for _ in 0..(n * n / 30) {
                    let (x, y) = (rnd() * n as f32, rnd() * n as f32);
                    let len = 5.0 + rnd() * 9.0;
                    let lean = -0.5 + rnd() * 0.5;
                    let c = if pass == 0 { [dark[0] * (0.9 + rnd() * 0.2), dark[1], dark[2]] } else { [lite[0] * (0.85 + rnd() * 0.2), lite[1] * (0.9 + rnd() * 0.15), lite[2]] };
                    let steps = (len * 1.5) as usize;
                    for s in 0..steps {
                        let f = s as f32 / steps as f32;
                        put(x + lean * f * len + f * f * 2.0 * lean, y - f * len, c, 0.75 * (1.0 - f * 0.5));
                    }
                }
            }
        }
        1 => {
            for _ in 0..(n * n / 260) {
                let (x, y, r) = (rnd() * n as f32, rnd() * n as f32, 1.5 + rnd() * 3.5);
                let c = [lite[0] * (0.8 + rnd() * 0.3), lite[1] * (0.8 + rnd() * 0.3), lite[2] * (0.8 + rnd() * 0.3)];
                for dy in -(r as i32) - 1..=(r as i32) + 1 {
                    for dx in -(r as i32) - 1..=(r as i32) + 1 {
                        let d = ((dx * dx + dy * dy) as f32).sqrt();
                        if d <= r {
                            let shade = if dy < 0 { 1.0 } else { 0.8 };
                            put(x + dx as f32, y + dy as f32, [c[0] * shade, c[1] * shade, c[2] * shade], 0.9);
                        }
                    }
                }
            }
        }
        2 => {
            // facets: flat lit and shaded planes, then dark cracks
            for j in 0..n {
                for i in 0..n {
                    let (u, v) = (i as f32 / n as f32, j as f32 / n as f32);
                    let f = pn(u * 1.0 + pn(u, v, 3, 41) * 0.2, v, 6, 43);
                    let band = ((f * 5.0).floor() / 5.0 - 0.5) * 0.35;
                    let p = &mut img[j * n + i];
                    for k in 0..3 {
                        p[k] *= 1.0 + band;
                    }
                    let crack = (pn(u, v, 7, 47) - 0.5).abs();
                    if crack < 0.012 {
                        for k in 0..3 {
                            p[k] = dark[k] * 0.6;
                        }
                    }
                }
            }
        }
        _ => {
            for _ in 0..(n * n / 400) {
                put(rnd() * n as f32, rnd() * n as f32, [1.0, 1.0, 1.0], 1.0);
            }
        }
    }
    img.iter().flat_map(|c| [(c[0].clamp(0.0, 1.0) * 255.0) as u8, (c[1].clamp(0.0, 1.0) * 255.0) as u8, (c[2].clamp(0.0, 1.0) * 255.0) as u8, 255]).collect()
}

/// The ground's pages for the renderer's virtual texture: each texel the painted pictures blended by what the ground
/// is there (grass, worn dirt, bare rock on the heights and steep slopes, snow up top), sharp right up close.
struct GroundPages {
    spot: std::sync::Arc<Spot>,
    half: f64,
    pages: u32,
    /// The kinds' pictures (sRGB RGBA), their size in pixels, the metres each covers, and their average colour.
    pics: Vec<(Vec<u8>, usize, f32, [f32; 3])>,
}

impl GroundPages {
    /// The ground's colour seen from far off (the kinds' average colours by their weights, sRGB 0..255): the far
    /// land and the near ground's first picture use it, so they match the pages where they meet.
    fn far_colour(&self, x: f64, y: f64) -> [f32; 3] {
        let w = self.weights(x, y);
        let mut c = [0f32; 3];
        for k in 0..6 {
            for ch in 0..3 {
                c[ch] += self.pics[k].3[ch] * w[k];
            }
        }
        c
    }

    /// How much of each kind (green grass, dirt, rock, snow, dry golden grass, scrub) at a point. Like real land
    /// seen from the air: green meadows in the damp hollows, golden dry grass on the open slopes, dark scrub in
    /// patches, bare soil where it's worn, rock and snow up high.
    fn weights(&self, x: f64, y: f64) -> [f32; 6] {
        let s = &self.spot;
        let e = s.elevation(x, y) + (fbm(x / 700.0, y / 700.0, 61, 4) as f64 - 0.5) * 600.0;
        let d = 6.0;
        let slope = (((s.ground_z(x + d, y, true) - s.ground_z(x - d, y, true)) as f64).powi(2) + ((s.ground_z(x, y + d, true) - s.ground_z(x, y - d, true)) as f64).powi(2)).sqrt() / (2.0 * d);
        let snow = ((e - 3800.0) / 250.0).clamp(0.0, 1.0) as f32;
        let rock = (((e - 3000.0) / 600.0).clamp(0.0, 1.0).max(((slope - 0.55) / 0.25).clamp(0.0, 1.0))) as f32 * (1.0 - snow);
        let dirt = ((fbm(x / 35.0, y / 35.0, 77, 4) - 0.64) * 5.0).clamp(0.0, 1.0) * (1.0 - rock) * (1.0 - snow);
        let rest = (1.0 - snow - rock - dirt).max(0.0);
        // dry and damp land in big swathes (miles across), damp where the ground lies low
        let damp = fbm(x / 5200.0, y / 5200.0, 151, 4) + fbm(x / 900.0, y / 900.0, 157, 3) * 0.35 - ((s.elevation(x, y) - 800.0) / 3000.0) as f32; // (the same rule as the far land's colours, so they meet without a seam)
        let dry = ((0.20 - damp) * 4.0).clamp(0.0, 1.0);
        let scrub = ((fbm(x / 260.0, y / 260.0, 163, 4) - 0.6) * 4.0).clamp(0.0, 1.0) * 0.8;
        let grass = rest * (1.0 - dry) * (1.0 - scrub);
        let golden = rest * dry * (1.0 - scrub);
        [grass, dirt, rock, snow, golden, rest * scrub]
    }
}

impl hearth_render::vt::PageSource for GroundPages {
    fn pages(&self) -> u32 {
        self.pages
    }
    fn page(&self, mip: u32, px: u32, py: u32) -> Option<Vec<u8>> {
        use hearth_render::vt::PAGE;
        let n = (self.pages >> mip).max(1);
        if px >= n || py >= n {
            return None;
        }
        let size = 2.0 * self.half;
        let page_size = size / n as f64;
        let texel = (page_size / PAGE as f64) as f32;
        let (x0, y0) = (-self.half + px as f64 * page_size, -self.half + py as f64 * page_size);
        // the kinds' weights on a 9 x 9 grid over the page, smoothly between
        const GN: usize = 9;
        let grid: Vec<[f32; 6]> = (0..GN * GN).map(|k| self.weights(x0 + page_size * (k % GN) as f64 / (GN - 1) as f64, y0 + page_size * (k / GN) as f64 / (GN - 1) as f64)).collect();
        let mut out = vec![0u8; (PAGE * PAGE * 4) as usize];
        if std::env::var("VTDBG").is_ok() {
            let c = [[255u8, 0, 0], [255, 160, 0], [255, 255, 0], [0, 255, 0], [0, 255, 255], [0, 0, 255], [160, 0, 255], [255, 0, 255], [255, 255, 255], [0, 0, 0], [90, 90, 90]][mip.min(10) as usize];
            for (i, t) in out.chunks_mut(4).enumerate() {
                let edge = i % 128 < 3 || i / 128 < 3;
                t.copy_from_slice(&[if edge { 0 } else { c[0] }, if edge { 0 } else { c[1] }, if edge { 0 } else { c[2] }, 255]);
            }
            return Some(out);
        }
        for ty in 0..PAGE {
            for tx in 0..PAGE {
                let (fx, fy) = ((tx as f64 + 0.5) / PAGE as f64, (ty as f64 + 0.5) / PAGE as f64);
                let (wx, wy) = (x0 + fx * page_size, y0 + fy * page_size);
                let (gx, gy) = (fx * (GN - 1) as f64, fy * (GN - 1) as f64);
                let (i0, j0) = ((gx as usize).min(GN - 2), (gy as usize).min(GN - 2));
                let (ax, ay) = ((gx - i0 as f64) as f32, (gy - j0 as f64) as f32);
                // the large-scale light and dark patches the eye reads from far off
                let patch = 0.86 + fbm(wx / 80.0, wy / 80.0, 141, 3) * 0.28;
                let mut c = [0f32; 3];
                for k in 0..6 {
                    let w = (grid[j0 * GN + i0][k] * (1.0 - ax) + grid[j0 * GN + i0 + 1][k] * ax) * (1.0 - ay) + (grid[(j0 + 1) * GN + i0][k] * (1.0 - ax) + grid[(j0 + 1) * GN + i0 + 1][k] * ax) * ay;
                    if w <= 1e-4 {
                        continue;
                    }
                    let (pic, pn, metres, avg) = &self.pics[k];
                    let per = metres / *pn as f32;
                    let _ = per;
                    let p = if texel > metres / 4.0 {
                        *avg
                    } else {
                        let u = (wx as f32 / metres).rem_euclid(1.0);
                        let v = 1.0 - (wy as f32 / metres).rem_euclid(1.0);
                        let (ix, iy) = (((u * *pn as f32) as usize).min(pn - 1), ((v * *pn as f32) as usize).min(pn - 1));
                        let o = (iy * pn + ix) * 4;
                        [pic[o] as f32, pic[o + 1] as f32, pic[o + 2] as f32]
                    };
                    for ch in 0..3 {
                        c[ch] += p[ch] * w;
                    }
                }
                // a patchwork of meadows a few hundred feet across, each its own shade: lusher, more olive, sun-bleached
                let m = fbm(wx / 120.0, wy / 120.0, 171, 3);
                let tint = if m < 0.5 { let f = (0.5 - m) * 2.0; [1.0 - 0.10 * f, 1.0 + 0.02 * f, 1.0 - 0.12 * f] } else { let f = (m - 0.5) * 2.0; [1.0 + 0.10 * f, 1.0 + 0.02 * f, 1.0 + 0.04 * f] };
                let o = ((ty * PAGE + tx) * 4) as usize;
                for ch in 0..3 {
                    out[o + ch] = (c[ch] * patch * tint[ch]).round().clamp(0.0, 255.0) as u8;
                }
                out[o + 3] = 255;
            }
        }
        Some(out)
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let folder = std::path::PathBuf::from(args.get(1).expect("the land folder"));
    let out = std::path::PathBuf::from(args.get(2).cloned().unwrap_or_else(|| "world-ground".into()));
    let shots: Vec<String> = args.get(3).map(|s| s.split(',').map(String::from).collect()).unwrap_or_else(|| vec!["stand".into()]);
    std::fs::create_dir_all(&out).expect("the pictures' folder");
    let (w, ht) = std::env::var("SIZE").ok().and_then(|v| v.split_once('x').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))).unwrap_or((1920u32, 1080u32));
    let view: Vec<f64> = std::fs::read_to_string(folder.join("view.txt")).expect("view.txt").split_whitespace().filter_map(|t| t.parse().ok()).collect();
    let land = Land {
        lon0: view[0],
        lon1: view[1],
        lat0: view[2],
        lat1: view[3],
        h: image::open(folder.join("height.png")).expect("height.png").into_luma16(),
        g: image::open(folder.join("ground.png")).expect("ground.png").into_rgba8(),
    };
    let (clon, clat): (f64, f64) = std::env::var("PLACE").ok().and_then(|v| v.split_once(',').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))).unwrap_or((-14.0, 55.2));
    let coslat = clat.to_radians().cos();
    let base = land.height(clon, clat) as f64;
    // a local frame at the spot: x east, y north, metres; the planet bends away (drop = d² / 2R)
    let spot = std::sync::Arc::new(Spot { land, clon, clat, coslat, base });
    let land = &spot.land;
    let lonlat = |x: f64, y: f64| spot.lonlat(x, y);
    let peaks = |x: f64, y: f64, h: f64| spot.peaks(x, y, h);
    let ground_z = |x: f64, y: f64, fine: bool| spot.ground_z(x, y, fine);

    // the near ground: 10 km across at 20 m; the far land: 600 km across at 1.2 km, its middle cut out
    // Destructible ground (hearth_game::terrain_cuts::GroundCuts, like Iron Horizon's tunnels): a blast crater and a
    // smaller one by the road, and a pit dug down beside it. The near ground leaves a hole of whole squares under them
    // and the dug surface fills it, its height taken from the near ground's own triangles so the two meet exactly.
    let near_n = 500usize;
    let near_half = 5000.0;
    let near_step = 2.0 * near_half / near_n as f64;
    let mesh_z = |x: f64, y: f64| -> f32 {
        // the near mesh's height inside its square, on the same two triangles it's drawn with
        let (gx, gy) = ((x + near_half) / near_step, (y + near_half) / near_step);
        let (i, j) = (gx.floor(), gy.floor());
        let (fx, fy) = ((gx - i) as f32, (gy - j) as f32);
        let corner = |di: f64, dj: f64| ground_z(-near_half + (i + di) * near_step, -near_half + (j + dj) * near_step, true);
        let (za, zb, zc, zd) = (corner(0.0, 0.0), corner(1.0, 0.0), corner(0.0, 1.0), corner(1.0, 1.0));
        if fx + fy <= 1.0 { za + (zb - za) * fx + (zc - za) * fy } else { zd + (zc - zd) * (1.0 - fx) + (zb - zd) * (1.0 - fy) }
    };
    let mut cuts = hearth_game::terrain_cuts::GroundCuts::new(0.5);
    if std::env::var("NOCUTS").is_err() {
        use hearth_game::terrain_cuts::CutEdit;
        let at = |x: f32, y: f32, below: f32| [x, y, mesh_z(x as f64, y as f64) - below];
        // a blast throws its earth up into a raised lip round the crater, then digs the bowl
        // (wide, low balls mostly under the ground, close together: a smooth bank, not lumps)
        for k in 0..28 {
            let a = k as f32 / 28.0 * std::f32::consts::TAU;
            let (x, y) = (-14.0 + a.cos() * 8.6, -116.0 + a.sin() * 8.6);
            cuts.cut(CutEdit::Fill { at: at(x, y, 3.6 - (k % 4) as f32 * 0.15), radius: 4.4 });
        }
        cuts.cut(CutEdit::Dig { at: at(-14.0, -116.0, 3.5), radius: 8.0 });
        cuts.cut(CutEdit::Dig { at: at(13.0, -126.0, 1.6), radius: 3.6 });
        for k in 0..4 {
            cuts.cut(CutEdit::Dig { at: at(8.0, -100.0, k as f32 * 2.6), radius: 2.2 });
        }
    }
    let cut = cuts.surface(&|x, y| mesh_z(x as f64, y as f64), near_step as f32);
    let skip = cut.as_ref().map(|c| c.hole);
    let make = |half: f64, n: usize, hole: f64, fine: bool| -> MeshData {
        let mut verts = Vec::with_capacity((n + 1) * (n + 1));
        let step = 2.0 * half / n as f64;
        for j in 0..=n {
            for i in 0..=n {
                let (x, y) = (-half + i as f64 * step, -half + j as f64 * step);
                let z = ground_z(x, y, fine);
                let zx = ground_z(x + step * 0.5, y, fine) - ground_z(x - step * 0.5, y, fine);
                let zy = ground_z(x, y + step * 0.5, fine) - ground_z(x, y - step * 0.5, fine);
                let nrm = Vec3::new(-zx / step as f32, -zy / step as f32, 1.0).normalize();
                verts.push(Vertex { pos: [x as f32, y as f32, z - if fine { 0.0 } else { 3.0 }], normal: nrm.into(), uv: [i as f32 / n as f32, 1.0 - j as f32 / n as f32] });
            }
        }
        let mut idx = Vec::new();
        for j in 0..n {
            for i in 0..n {
                let (x, y) = (-half + (i as f64 + 0.5) * step, -half + (j as f64 + 0.5) * step);
                if hole > 0.0 && x.abs() < hole && y.abs() < hole {
                    continue;
                }
                if let (true, Some(h)) = (fine, skip) {
                    if x > h[0] as f64 && x < h[2] as f64 && y > h[1] as f64 && y < h[3] as f64 {
                        continue; // under the cuts: the dug surface is drawn here
                    }
                }
                let a = (j * (n + 1) + i) as u32;
                let (b, c) = (a + 1, a + (n + 1) as u32);
                idx.extend([a, b, c, b, c + 1, c]);
            }
        }
        MeshData { vertices: verts, indices: idx, ..MeshData::default() }
    };
    let far_half = 300_000.0;
    let near_mesh = make(near_half, near_n, 0.0, true);
    let far_mesh = make(far_half, 500, near_half - 1300.0, false);

    // their ground pictures: the map's colour, with grass and soil worked in close up
    // the painted ground pictures, streamed sharp up close over the near ground (hearth_render::vt)
    let pics: Vec<(Vec<u8>, usize, f32, [f32; 3])> = [(0usize, 6.0f32), (1, 5.0), (2, 10.0), (3, 8.0), (4, 6.0), (5, 7.0)].iter().map(|&(k, metres)| {
        let n = 512;
        let p = painted(k, n);
        let mut avg = [0f32; 3];
        for c in p.chunks(4) {
            for ch in 0..3 {
                avg[ch] += c[ch] as f32;
            }
        }
        (p, n, metres, avg.map(|v| v / (n * n) as f32))
    }).collect();
    let pages = GroundPages { spot: spot.clone(), half: near_half, pages: 1024, pics };
    let picture = |half: f64, n: usize, fine: bool| -> Vec<u8> {
        let mut px = Vec::with_capacity(n * n * 4);
        for j in 0..n {
            for i in 0..n {
                let (x, y) = (-half + (i as f64 + 0.5) / n as f64 * 2.0 * half, half - (j as f64 + 0.5) / n as f64 * 2.0 * half);
                let (lo, la) = lonlat(x, y);
                let map = land.colour(lo, la);
                let hm = land.height(lo, la) as f64;
                let elev = hm + peaks(x, y, hm);
                // the ground's own colours by height (meadow, high pasture, bare rock, snow), tinted by the map
                let t = |a: [f32; 3], b: [f32; 3], f: f32| -> [f32; 3] { let f = f.clamp(0.0, 1.0); [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f, a[2] + (b[2] - a[2]) * f] };
                // real ground's colours as photos from the air show them (stored sRGB, made linear): green only in
                // the damp lowlands, olive and straw on the open slopes, brown scrub, grey rock, snow
                let lin = |r: f32, g: f32, b: f32| [(r / 255.0).powf(2.2), (g / 255.0).powf(2.2), (b / 255.0).powf(2.2)];
                let meadow = lin(84.0, 100.0, 52.0);
                let olive = lin(112.0, 112.0, 68.0);
                let straw = lin(152.0, 136.0, 92.0);
                let pasture = lin(104.0, 98.0, 66.0);
                let rock = lin(118.0, 113.0, 106.0);
                let snow = lin(236.0, 240.0, 246.0);
                let wob = (fbm(x / 700.0, y / 700.0, 61, 4) as f64 - 0.5) * 700.0;
                let e = (elev + wob) as f32;
                let damp = fbm(x / 5200.0, y / 5200.0, 151, 4) + fbm(x / 900.0, y / 900.0, 157, 3) * 0.35 - ((elev - 800.0) / 3000.0) as f32;
                let dry = ((0.20 - damp) * 4.0).clamp(0.0, 1.0);
                let low = t(t(meadow, olive, dry * 1.6), straw, (dry - 0.6) * 2.5);
                let mut c = t(low, pasture, (e - 1500.0) / 1200.0);
                c = t(c, rock, (e - 2900.0) / 700.0);
                c = t(c, snow, (e - 3900.0) / 300.0);
                if hm < 2.0 {
                    c = map; // the sea and its shore keep the map's colours
                } else {
                    // the same colours the near ground's pages are made of (sRGB bytes, made linear here)
                    let g = pages.far_colour(x, y);
                    c = [(g[0] / 255.0).powf(2.2), (g[1] / 255.0).powf(2.2), (g[2] / 255.0).powf(2.2)];
                    c = t(c, map, 0.08);
                }
                if fine {
                    // grass in patches of lighter and darker green, worn soil here and there
                    let pat = fbm(x / 60.0, y / 60.0, 41, 4);
                    let fleck = vnoise(x / 3.0, y / 3.0, 57);
                    let lift = 0.82 + pat * 0.36 + (fleck - 0.5) * 0.08;
                    c = [c[0] * lift, c[1] * lift * 1.02, c[2] * lift * 0.95];
                    let soil = ((fbm(x / 140.0, y / 140.0, 77, 3) - 0.68) * 6.0).clamp(0.0, 1.0);
                    c = [c[0] + (0.20 - c[0]) * soil * 0.5, c[1] + (0.14 - c[1]) * soil * 0.5, c[2] + (0.08 - c[2]) * soil * 0.5];
                }
                for k in 0..3 {
                    px.push((c[k].clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8);
                }
                px.push(255);
            }
        }
        px
    };
    let mut r = Renderer::headless(w, ht).expect("a graphics card (or lavapipe)");
    let toon = |c: [f32; 3]| Material { color: [c[0], c[1], c[2], 1.0], roughness: 0.9, kind: MaterialKind::Toon, ink: false, ..Material::default() };
    let near_tex = r.add_texture(&picture(near_half, 2048, true), 2048, 2048).expect("near ground");
    let far_tex = r.add_texture(&picture(far_half, 2048, false), 2048, 2048).expect("far ground");
    if std::env::var("DUMP").is_ok() {
        use hearth_render::vt::PageSource;
        for (k, (p, n, _, _)) in pages.pics.iter().enumerate() {
            image::save_buffer(format!("/tmp/wg/pic{k}.png"), p, *n as u32, *n as u32, image::ColorType::Rgba8).unwrap();
        }
        let mut d: Vec<f32> = Vec::new();
        for j in 0..60 {
            for i in 0..60 {
                let (x, y) = (-60_000.0 + i as f64 * 2000.0, -60_000.0 + j as f64 * 2000.0);
                let e = pages.spot.elevation(x, y);
                d.push(fbm(x / 5200.0, y / 5200.0, 151, 4) + fbm(x / 900.0, y / 900.0, 157, 3) * 0.35 - ((e - 800.0) / 3000.0) as f32);
            }
        }
        d.sort_by(|a, b| a.partial_cmp(b).unwrap());
        eprintln!("damp percentiles 10/30/50/70/90: {:?}", [d[360], d[1080], d[1800], d[2520], d[3240]]);
        for mip in [0u32, 2, 4] {
            let n = 1024 >> mip;
            let pg = pages.page(mip, n / 2, n / 2 - 1).unwrap();
            image::save_buffer(format!("/tmp/wg/page{mip}.png"), &pg, 128, 128, image::ColorType::Rgba8).unwrap();
        }
        return;
    }
    r.set_virtual_texture(std::sync::Arc::new(pages), hearth_render::vt::VtArea { min: glam::Vec2::splat(-near_half as f32), size: glam::Vec2::splat(2.0 * near_half as f32) });
    let mut objs: Vec<Object> = vec![
        Object { mesh: r.add_mesh(&near_mesh).unwrap(), transform: Mat4::IDENTITY, material: Material { texture: Some(near_tex), virtual_texture: true, shade: Some([0.62, 0.68, 0.86]), ..toon([1.0, 1.0, 1.0]) } },
        Object { mesh: r.add_mesh(&far_mesh).unwrap(), transform: if std::env::var("NOFAR").is_ok() { Mat4::from_translation(Vec3::new(0.0, 0.0, -1.0e5)) } else { Mat4::IDENTITY }, material: Material { texture: Some(far_tex), shade: Some([0.62, 0.68, 0.86]), ..toon([1.0, 1.0, 1.0]) } },
    ];

    // the dug surface: what's still at the old ground's level is ground (the streamed pages), what's dug or thrown up is soil
    if let Some(c) = &cut {
        let mut nrm = vec![Vec3::ZERO; c.positions.len()];
        for t in c.indices.chunks(3) {
            let (a, b, d) = (c.positions[t[0] as usize], c.positions[t[1] as usize], c.positions[t[2] as usize]);
            let f = (b - a).cross(d - a);
            for &k in t {
                nrm[k as usize] += f;
            }
        }
        let verts: Vec<Vertex> = c.positions.iter().zip(&nrm).map(|(p, n)| {
            let n = if n.z < 0.0 { -n.normalize_or_zero() } else { n.normalize_or_zero() };
            Vertex { pos: p.to_array(), normal: n.to_array(), uv: [(p.x + p.z * 0.6) / 4.0, (p.y + p.z * 0.6) / 4.0] }
        }).collect();
        let (mut top, mut dug) = (Vec::new(), Vec::new());
        for t in c.indices.chunks(3) {
            let m = (c.positions[t[0] as usize] + c.positions[t[1] as usize] + c.positions[t[2] as usize]) / 3.0;
            let in_dig = cuts.cuts.iter().any(|c| matches!(c, hearth_game::terrain_cuts::CutEdit::Dig { at, radius } if m.distance(Vec3::from(*at)) < radius + 0.6));
            if in_dig || (m.z - mesh_z(m.x as f64, m.y as f64)).abs() > 0.3 { dug.extend_from_slice(t) } else { top.extend_from_slice(t) }
        }
        let soil = r.add_texture(&painted(1, 512), 512, 512).expect("soil");
        eprintln!("dug ground: {} triangles", c.indices.len() / 3);
        objs.push(Object { mesh: r.add_mesh(&MeshData { vertices: verts.clone(), indices: top, ..MeshData::default() }).unwrap(), transform: Mat4::IDENTITY, material: Material { texture: Some(near_tex), virtual_texture: true, shade: Some([0.62, 0.68, 0.86]), ..toon([1.0, 1.0, 1.0]) } });
        objs.push(Object { mesh: r.add_mesh(&MeshData { vertices: verts, indices: dug, ..MeshData::default() }).unwrap(), transform: Mat4::IDENTITY, material: Material { texture: Some(soil), shade: Some([0.55, 0.58, 0.78]), ..toon([0.92, 0.86, 0.80]) } });
    }

    // anime trees where the map's ground is wooded (dark green), in clumps, thinning to single trees at the edges
    let leaf_tex = r.add_texture(&hearth_game::anime_trees::leaf_picture(256), 256, 256).unwrap();
    let variants: Vec<[MeshId; 5]> = (0..6u64).map(|k| {
        let t = hearth_game::anime_trees::anime_tree(k * 31 + 7, 1.0);
        [r.add_mesh(&t.bark).unwrap(), r.add_mesh(&t.cores).unwrap(), r.add_mesh(&t.leaves).unwrap(), r.add_mesh(&t.flecks).unwrap(), r.add_mesh(&t.shadow_leaves).unwrap()]
    }).collect();
    let mut trees = 0;
    let cell = 16.0;
    let reach: f64 = std::env::var("TREES_M").ok().and_then(|v| v.parse().ok()).unwrap_or(1300.0);
    let mut gy = -reach;
    while gy < reach {
        let mut gx = -reach;
        while gx < reach {
            let (jx, jy) = (hash(gx as i64, gy as i64, 3) as f64, hash(gx as i64, gy as i64, 5) as f64);
            let (x, y) = (gx + jx * cell, gy + jy * cell);
            gx += cell;
            if x.abs() < 90.0 && (-40.0..160.0).contains(&y) {
                continue; // the castle and its road
            }
            if let Some(h) = skip {
                if x > h[0] as f64 - 8.0 && x < h[2] as f64 + 8.0 && y > h[1] as f64 - 8.0 && y < h[3] as f64 + 8.0 {
                    continue; // not standing in the craters
                }
            }
            let (lo, la) = lonlat(x, y);
            // woods in clumps on the lower slopes, thinning out toward the tree line
            let hm = land.height(lo, la) as f64;
            let elev = (hm + peaks(x, y, hm)) as f32;
            let below_line = ((3300.0 - elev) / 500.0).clamp(0.0, 1.0);
            let clumps = fbm(x / 220.0, y / 220.0, 91, 4);
            let p = ((clumps - 0.42) * 2.4).clamp(0.0, 0.75) * below_line;
            if hash(x as i64, y as i64, 9) > p {
                continue;
            }
            let z = ground_z(x, y, true);
            let k = (hash(x as i64, y as i64, 13) * 997.0) as usize;
            let size = 7.0 + hash(x as i64, y as i64, 17) * 6.0;
            let [bark, cores, leaves, flecks, dark] = variants[k % variants.len()];
            let t = Mat4::from_scale_rotation_translation(Vec3::splat(size), Quat::from_rotation_z(k as f32 * 1.7), Vec3::new(x as f32, y as f32, z - 0.3));
            let shade = Some([0.18, 0.32, 0.58]);
            let lit = [[0.40, 0.58, 0.14], [0.45, 0.60, 0.16], [0.36, 0.54, 0.15]][k % 3];
            objs.push(Object { mesh: bark, transform: t, material: Material { shade: Some([0.5, 0.5, 0.65]), ..toon([0.30, 0.22, 0.17]) } });
            objs.push(Object { mesh: cores, transform: t, material: Material { shade: Some([0.55, 0.65, 0.85]), ..toon([0.06, 0.15, 0.10]) } });
            objs.push(Object { mesh: leaves, transform: t, material: Material { texture: Some(leaf_tex), alpha_cutoff: 0.5, double_sided: true, shade, ..toon(lit) } });
            objs.push(Object { mesh: dark, transform: t, material: Material { texture: Some(leaf_tex), alpha_cutoff: 0.5, double_sided: true, shade: Some([0.6, 0.7, 0.85]), ..toon([0.07, 0.17, 0.11]) } });
            objs.push(Object { mesh: flecks, transform: t, material: Material { texture: Some(leaf_tex), alpha_cutoff: 0.5, double_sided: true, shade, ..toon([0.56, 0.70, 0.22]) } });
            trees += 1;
        }
        gy += cell;
    }
    eprintln!("{trees} trees");

    // the place itself: its gate and wall (hearth_game::town::city_gate) and houses inside, on the ground's height
    {
        use hearth_game::town::{city_gate, house, HouseSpec, Pictures, Surface};
        let pics = Pictures::make(1024);
        let mut mats = std::collections::HashMap::new();
        for (surf, rgba) in &pics.pictures {
            let t = r.add_texture(rgba, pics.size, pics.size).expect("a picture");
            mats.insert(*surf, Material { texture: Some(t), shade: Some([0.62, 0.64, 0.80]), roughness: if *surf == Surface::Glass { 0.3 } else { 0.9 }, ..toon([1.0, 1.0, 1.0]) });
        }
        let z0 = ground_z(0.0, 0.0, true);
        let g = city_gate(7);
        for (surf, mesh) in &g.parts {
            let id = r.add_mesh(mesh).unwrap();
            let mut m = mats[surf].clone();
            if *surf == Surface::Awning {
                m.color = [0.62, 0.16, 0.16, 1.0];
            }
            objs.push(Object { mesh: id, transform: Mat4::from_translation(Vec3::new(0.0, 0.0, z0 - 0.5)), material: m });
        }
        let mut k = 0u64;
        for row in 0..3 {
            for side in [-1.0f32, 1.0] {
                for n in 0..5 {
                    k += 1;
                    let spec = HouseSpec::random(k * 7919 + 3);
                    let b = house(&spec);
                    let (x, y) = (side * (12.0 + row as f32 * 16.0), 20.0 + n as f32 * (spec.width + 2.5) + row as f32 * 3.0);
                    let z = ground_z(x as f64, y as f64, true);
                    let t = Mat4::from_translation(Vec3::new(x, y, z - 0.3)) * Mat4::from_rotation_z(if side < 0.0 { -std::f32::consts::FRAC_PI_2 } else { std::f32::consts::FRAC_PI_2 });
                    for (surf, mesh) in &b.parts {
                        let id = r.add_mesh(mesh).unwrap();
                        objs.push(Object { mesh: id, transform: t, material: mats[surf].clone() });
                    }
                }
            }
        }
    }

    for shot in &shots {
        let z0 = ground_z(0.0, -120.0, true);
        let (eye, target) = match shot.as_str() {
            // on the road below the gate, looking up at it and the mountains behind
            "stand" => (Vec3::new(8.0, -120.0, z0 + 1.7), Vec3::new(0.0, 200.0, ground_z(0.0, 200.0, true) + 40.0)),
            // the third-person camera (over the shoulder, a few feet behind and above the player), walking up the road
            // the blast crater and the dug pit, from just behind the player
            "crater" => (Vec3::new(4.0, -146.0, ground_z(4.0, -146.0, true) + 3.2), Vec3::new(-2.0, -112.0, ground_z(-2.0, -112.0, true) - 1.5)),
            "third" => (Vec3::new(1.2, -150.0, ground_z(1.2, -150.0, true) + 2.4), Vec3::new(0.4, -138.0, ground_z(0.4, -138.0, true) + 1.5)),
            // up the valley toward the Crown Spine's peaks
            "peaks" => (Vec3::new(-150.0, -400.0, ground_z(-150.0, -400.0, true) + 1.7), Vec3::new(2000.0, 40_000.0, ground_z(2000.0, 40_000.0, false) + 1200.0)),
            // turned round: down over the foothills toward the lowlands
            "look" => (Vec3::new(-20.0, -60.0, ground_z(-20.0, -60.0, true) + 1.7), Vec3::new(-1200.0, -6000.0, ground_z(-1200.0, -6000.0, true) - 200.0)),
            // from a bird's height
            _ => (Vec3::new(-600.0, -2500.0, z0 + 900.0), Vec3::new(0.0, 30_000.0, ground_z(0.0, 30_000.0, false) + 600.0)),
        };
        let scene = Scene {
            camera: Camera { eye, target, fov: 60.0, near: 0.2, far: 400_000.0, ..Camera::default() },
            sun: Some(Sun { direction: Vec3::new(0.5, 0.35, -0.55).normalize(), color: [1.0, 0.95, 0.88], intensity: 3.0 }),
            ambient: [0.32, 0.36, 0.48],
            sky: Some(Sky { zenith: [0.06, 0.28, 0.80], horizon: [0.78, 0.86, 0.96], ground: [0.2, 0.3, 0.15], physical: false, stars: 0.0, clouds: 0.8, moon: 0.0 }),
            fog: Some(Fog { color: [0.78, 0.86, 0.96], density: 0.000035, height_falloff: 0.00025, base_height: 0.0, max: 0.75, sun_glow: 0.2 }),
            shadows: true,
            ray_tracing: false,
            exposure: 1.0,
            objects: objs.clone(),
            post: Post { ink: 0.0, flat_tone: true, bloom: 0.08, bloom_threshold: 0.85, saturation: 1.05, contrast: 1.05, warmth: 0.05, vignette: 0.08, ao: 0.6, smooth_edges: true, reflections: 0.0, bounce: 0.0, ..Post::default() },
            ..Scene::default()
        };
        // the ground's pages stream in over a few frames: draw until they've settled
        let mut last = usize::MAX;
        let mut same = 0;
        // (asked for and uploaded without drawing frames: a frame of this many trees takes seconds on the CPU)
        for _ in 0..3000 {
            r.stream_virtual_texture(&scene.camera);
            let now = r.virtual_texture_pages().unwrap_or(0);
            same = if now == last && now > 1 { same + 1 } else { 0 };
            last = now;
            if same >= 20 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
        eprintln!("{} ground pages", last);
        let img = r.render(&scene).expect("a frame");
        let f = out.join(format!("{shot}.png"));
        image::save_buffer(&f, &img, w, ht, image::ColorType::Rgba8).expect("saving");
        println!("saved {}", f.display());
    }
}
