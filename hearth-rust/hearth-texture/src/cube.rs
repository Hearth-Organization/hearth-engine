//! Cube maps (O3DE's image processor's cubemap presets): a sky or reflection picture made into the six faces the
//! graphics card samples by direction. From a panorama (equirectangular, 2:1: all the way round across, straight
//! up to straight down top to bottom).
//!
//! The faces are in the usual order and orientation (+X, -X, +Y, -Y, +Z, -Z, as DDS and every graphics API keep
//! them, +Y up), so any tool opens them. Hearth's world is Z-up: the renderer turns the lookup direction.

/// The direction a face's pixel looks along (u, v from -1 to 1 across the face, v down).
pub fn face_direction(face: usize, u: f32, v: f32) -> [f32; 3] {
    let d = match face {
        0 => [1.0, -v, -u],
        1 => [-1.0, -v, u],
        2 => [u, 1.0, v],
        3 => [u, -1.0, -v],
        4 => [u, -v, 1.0],
        _ => [-u, -v, -1.0],
    };
    let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    d.map(|x| x / len)
}

/// Six square faces of `size` pixels (RGB floats, three a pixel, row by row) from a panorama.
pub fn from_panorama(pano: &[f32], width: usize, height: usize, size: usize) -> Vec<Vec<f32>> {
    let sample = |dir: [f32; 3]| -> [f32; 3] {
        // Longitude round from -Z towards +X, latitude from +Y (top) down.
        let lon = dir[0].atan2(-dir[2]);
        let lat = dir[1].clamp(-1.0, 1.0).acos();
        let x = ((lon / std::f32::consts::TAU + 0.5) * width as f32 - 0.5).rem_euclid(width as f32);
        let y = (lat / std::f32::consts::PI * height as f32 - 0.5).clamp(0.0, height as f32 - 1.0);
        // Bilinear, wrapping round across.
        let (x0, y0) = (x.floor() as usize % width, y.floor() as usize);
        let (x1, y1) = ((x0 + 1) % width, (y0 + 1).min(height - 1));
        let (fx, fy) = (x - x.floor(), y - y.floor());
        let at = |x: usize, y: usize, c: usize| pano.get((y * width + x) * 3 + c).copied().unwrap_or(0.0);
        [0, 1, 2].map(|c| {
            let top = at(x0, y0, c) * (1.0 - fx) + at(x1, y0, c) * fx;
            let bottom = at(x0, y1, c) * (1.0 - fx) + at(x1, y1, c) * fx;
            top * (1.0 - fy) + bottom * fy
        })
    };
    (0..6)
        .map(|face| {
            let mut out = Vec::with_capacity(size * size * 3);
            for j in 0..size {
                for i in 0..size {
                    let (u, v) = ((i as f32 + 0.5) / size as f32 * 2.0 - 1.0, (j as f32 + 0.5) / size as f32 * 2.0 - 1.0);
                    out.extend_from_slice(&sample(face_direction(face, u, v)));
                }
            }
            out
        })
        .collect()
}

/// Halves a face (RGB floats), for its mipmaps.
pub fn half(face: &[f32], size: usize) -> Vec<f32> {
    let n = (size / 2).max(1);
    let mut out = Vec::with_capacity(n * n * 3);
    for j in 0..n {
        for i in 0..n {
            for c in 0..3 {
                let at = |x: usize, y: usize| face[((y.min(size - 1)) * size + x.min(size - 1)) * 3 + c];
                out.push((at(i * 2, j * 2) + at(i * 2 + 1, j * 2) + at(i * 2, j * 2 + 1) + at(i * 2 + 1, j * 2 + 1)) * 0.25);
            }
        }
    }
    out
}
