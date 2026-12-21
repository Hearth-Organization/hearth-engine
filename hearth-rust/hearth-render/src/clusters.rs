//! Many lamps at once (clustered lighting): the view is cut into 16 x 9 tiles across the screen and 24 slices in depth
//! (closer slices thinner), and each lamp past the first `MAX_LIGHTS` (the nearest, which keep their shadows) is listed
//! in the clusters its reach touches. A pixel then lights itself with only the lamps of its own cluster, so a level
//! with a thousand ceiling lights (Noclip Protocol's Level 0) costs about what a few dozen do.

use glam::{Mat4, Vec3, Vec4};

use crate::{Camera, PointLight};

pub const TILES_X: u32 = 16;
pub const TILES_Y: u32 = 9;
pub const SLICES: u32 = 24;
pub const CLUSTERS: usize = (TILES_X * TILES_Y * SLICES) as usize;
/// Lamps one cluster lists (a cave or a town lit by hundreds of soft lamps needs room). When more reach it, the
/// weakest there are left out (see `bin`).
pub const PER_CLUSTER: usize = 160;
/// Lamps the clusters can hold in all.
pub const MAX_CLUSTERED: usize = 4096;

/// The depth slices' range (metres from the camera).
pub fn depth_range(cam: &Camera) -> (f32, f32) {
    let near = cam.near.max(0.1);
    (near, cam.far.clamp(near * 2.0, 400.0f32.max(near * 2.0)))
}

/// Which slice a view depth falls in (logarithmic: near slices thin, far ones thick).
pub fn slice_of(z: f32, near: f32, far: f32) -> u32 {
    if z <= near {
        return 0;
    }
    (((z / near).ln() / (far / near).ln()) * SLICES as f32).floor().clamp(0.0, SLICES as f32 - 1.0) as u32
}

pub fn index(x: u32, y: u32, s: u32) -> usize {
    ((s * TILES_Y + y) * TILES_X + x) as usize
}

/// The lamps' lists: for each cluster, where its list starts in `items` and how long it is, and the items (indices
/// into the lamps given).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Binned {
    pub ranges: Vec<[u32; 2]>,
    pub items: Vec<u32>,
}

/// Bins lamps (their position and range) into the clusters of a camera's view.
pub fn bin(lights: &[PointLight], cam: &Camera, aspect: f32) -> Binned {
    let vp: Mat4 = cam.view_proj(aspect);
    let forward = (cam.target - cam.eye).normalize_or(Vec3::Y);
    let (near, far) = depth_range(cam);
    let mut lists: Vec<Vec<u32>> = vec![Vec::new(); CLUSTERS];
    // Strongest first, so that where more lamps reach a cluster than it can list, the ones left out are the faintest
    // (whose loss shows least) rather than whichever came last; a lamp's strength is judged by its brightness and
    // reach, and by how near the camera it is.
    let mut order: Vec<usize> = (0..lights.len().min(MAX_CLUSTERED)).collect();
    let weight = |l: &PointLight| {
        let lum = l.intensity * (l.color[0] * 0.3 + l.color[1] * 0.59 + l.color[2] * 0.11);
        lum * l.range.max(0.01) / (1.0 + (l.position - cam.eye).length() * 0.05)
    };
    order.sort_by(|&a, &b| weight(&lights[b]).total_cmp(&weight(&lights[a])));
    for k in order {
        let l = &lights[k];
        let r = l.range.max(0.01);
        let z = (l.position - cam.eye).dot(forward);
        if z + r < near || z - r > far {
            continue; // wholly behind the camera or past the last slice
        }
        let (s0, s1) = (slice_of((z - r).max(near), near, far), slice_of(z + r, near, far));
        // the reach's box on screen (all of it when the box crosses the camera's plane)
        let (mut x0, mut x1, mut y0, mut y1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        let mut whole = false;
        for c in 0..8 {
            let corner = l.position + Vec3::new(if c & 1 == 0 { -r } else { r }, if c & 2 == 0 { -r } else { r }, if c & 4 == 0 { -r } else { r });
            let p: Vec4 = vp * corner.extend(1.0);
            if p.w <= near * 0.5 {
                whole = true;
                break;
            }
            let (nx, ny) = (p.x / p.w, p.y / p.w);
            x0 = x0.min(nx);
            x1 = x1.max(nx);
            y0 = y0.min(ny);
            y1 = y1.max(ny);
        }
        if whole {
            (x0, x1, y0, y1) = (-1.0, 1.0, -1.0, 1.0);
        }
        if x1 < -1.0 || x0 > 1.0 || y1 < -1.0 || y0 > 1.0 {
            continue; // off screen
        }
        let tile_x = |n: f32| (((n.clamp(-1.0, 1.0) + 1.0) * 0.5 * TILES_X as f32) as u32).min(TILES_X - 1);
        // screen y runs down, clip y up
        let tile_y = |n: f32| (((1.0 - n.clamp(-1.0, 1.0)) * 0.5 * TILES_Y as f32) as u32).min(TILES_Y - 1);
        let (tx0, tx1, ty0, ty1) = (tile_x(x0), tile_x(x1), tile_y(y1), tile_y(y0));
        for s in s0..=s1 {
            for y in ty0..=ty1 {
                for x in tx0..=tx1 {
                    let list = &mut lists[index(x, y, s)];
                    if list.len() < PER_CLUSTER {
                        list.push(k as u32);
                    }
                }
            }
        }
    }
    if std::env::var("CLUSTER_STATS").is_ok() {
        let full = lists.iter().filter(|l| l.len() >= PER_CLUSTER).count();
        eprintln!("clusters: {} lamps, fullest {}, {} full", lights.len(), lists.iter().map(|l| l.len()).max().unwrap_or(0), full);
    }
    let mut out = Binned { ranges: Vec::with_capacity(CLUSTERS), items: Vec::new() };
    for list in lists {
        out.ranges.push([out.items.len() as u32, list.len() as u32]);
        out.items.extend(list);
    }
    out
}

/// The cluster a world point falls in (as the shader works it out), for tests: its pixel and view depth.
pub fn cluster_at(px: f32, py: f32, width: f32, height: f32, z: f32, cam: &Camera) -> usize {
    let (near, far) = depth_range(cam);
    let x = ((px / width * TILES_X as f32) as u32).min(TILES_X - 1);
    let y = ((py / height * TILES_Y as f32) as u32).min(TILES_Y - 1);
    index(x, y, slice_of(z, near, far))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lamp(x: f32, y: f32, z: f32) -> PointLight {
        PointLight { position: Vec3::new(x, y, z), color: [1.0; 3], intensity: 10.0, range: 9.0, spot: None, shadows: false, size: 0.6, along: Vec3::ZERO, across: Vec3::ZERO }
    }

    #[test]
    fn each_lamp_is_listed_where_its_reach_is_and_a_pixel_finds_the_lamps_that_reach_it() {
        let cam = Camera { eye: Vec3::new(0.0, 0.0, 1.6), target: Vec3::new(0.0, 10.0, 1.6), up: Vec3::Z, fov: 70.0, near: 0.05, far: 200.0 };
        let mut lights = Vec::new();
        for x in -15..15 {
            for y in -15..15 {
                lights.push(lamp(x as f32 * 4.0 + 2.0, y as f32 * 4.0 + 2.0, 3.0));
            }
        }
        let b = bin(&lights, &cam, 16.0 / 9.0);
        assert_eq!(b.ranges.len(), CLUSTERS);
        // Lamps behind the camera (well past their reach) are in no cluster.
        let behind = lights.iter().position(|l| l.position.y < -20.0).unwrap() as u32;
        assert!(!b.items.contains(&behind));
        // A point on the floor ahead: every lamp that reaches it is in its cluster.
        let (w, h) = (1280.0, 720.0);
        let p = Vec3::new(2.0, 14.0, 0.0);
        let clip = cam.view_proj(w / h) * p.extend(1.0);
        let (px, py) = ((clip.x / clip.w + 1.0) * 0.5 * w, (1.0 - clip.y / clip.w) * 0.5 * h);
        let z = (p - cam.eye).dot(Vec3::Y);
        let c = cluster_at(px, py, w, h, z, &cam);
        let [start, count] = b.ranges[c];
        let listed: Vec<u32> = b.items[start as usize..(start + count) as usize].to_vec();
        for (k, l) in lights.iter().enumerate() {
            if (l.position - p).length() < l.range {
                assert!(listed.contains(&(k as u32)), "lamp {k} at {:?} reaches {p:?} but isn't listed", l.position);
            }
        }
        assert!(count as usize <= PER_CLUSTER && count > 0);
        // Slices: near ones thin, far ones thick, all in range.
        assert_eq!(slice_of(0.01, 0.1, 200.0), 0);
        assert_eq!(slice_of(500.0, 0.1, 200.0), SLICES - 1);
        assert!(slice_of(2.0, 0.1, 200.0) < slice_of(20.0, 0.1, 200.0));
    }
}
