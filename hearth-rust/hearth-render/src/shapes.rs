//! Simple shapes for tests, placeholders and the editor (Z is up).

use crate::{MeshData, Vertex};

pub fn sphere(rings: u32, segments: u32) -> MeshData {
    let (rings, segments) = (rings.max(2), segments.max(3));
    let mut m = MeshData::default();
    for r in 0..=rings {
        let v = r as f32 / rings as f32;
        let theta = v * std::f32::consts::PI;
        for s in 0..=segments {
            let u = s as f32 / segments as f32;
            let phi = u * std::f32::consts::TAU;
            let n = [theta.sin() * phi.cos(), theta.sin() * phi.sin(), theta.cos()];
            m.vertices.push(Vertex { pos: n, normal: n, uv: [u, v] });
        }
    }
    let row = segments + 1;
    for r in 0..rings {
        for s in 0..segments {
            let (a, b) = (r * row + s, (r + 1) * row + s);
            // Counter-clockwise from outside.
            m.indices.extend([a, b, a + 1, a + 1, b, b + 1]);
        }
    }
    m
}

/// A flat square, `size` wide, facing up.
pub fn plane(size: f32) -> MeshData {
    let h = size / 2.0;
    let n = [0.0, 0.0, 1.0];
    MeshData {
        vertices: vec![
            Vertex { pos: [-h, -h, 0.0], normal: n, uv: [0.0, 0.0] },
            Vertex { pos: [h, -h, 0.0], normal: n, uv: [1.0, 0.0] },
            Vertex { pos: [h, h, 0.0], normal: n, uv: [1.0, 1.0] },
            Vertex { pos: [-h, h, 0.0], normal: n, uv: [0.0, 1.0] },
        ],
        indices: vec![0, 1, 2, 0, 2, 3],
        ..MeshData::default()
    }
}

/// A box 1 unit on each side, centred.
pub fn cube() -> MeshData {
    let mut m = MeshData::default();
    let faces: [([f32; 3], [f32; 3], [f32; 3]); 6] = [
        ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
        ([-1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0]),
        ([0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
        ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
        ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        ([0.0, 0.0, -1.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
    ];
    for (n, u, v) in faces {
        let base = m.vertices.len() as u32;
        for (a, b) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let p = [0.5 * (n[0] + a * u[0] + b * v[0]), 0.5 * (n[1] + a * u[1] + b * v[1]), 0.5 * (n[2] + a * u[2] + b * v[2])];
            m.vertices.push(Vertex { pos: p, normal: n, uv: [(a + 1.0) / 2.0, (b + 1.0) / 2.0] });
        }
        m.indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    m
}

/// A ring of points round the Z axis (cos, sin), `segments` + 1 so the seam has its own texture coordinates.
fn ring(segments: u32) -> Vec<(f32, f32, f32)> {
    (0..=segments).map(|s| {
        let u = s as f32 / segments as f32;
        let a = u * std::f32::consts::TAU;
        (a.cos(), a.sin(), u)
    }).collect()
}

/// Adds a flat disc at height `z` facing up (`up`) or down.
fn cap(m: &mut MeshData, segments: u32, radius: f32, z: f32, up: bool) {
    let n = [0.0, 0.0, if up { 1.0 } else { -1.0 }];
    let centre = m.vertices.len() as u32;
    m.vertices.push(Vertex { pos: [0.0, 0.0, z], normal: n, uv: [0.5, 0.5] });
    for (c, s, _) in ring(segments) {
        m.vertices.push(Vertex { pos: [c * radius, s * radius, z], normal: n, uv: [0.5 + c * 0.5, 0.5 + s * 0.5] });
    }
    for k in 0..segments {
        let (a, b) = (centre + 1 + k, centre + 2 + k);
        m.indices.extend(if up { [centre, a, b] } else { [centre, b, a] });
    }
}

/// A cylinder 1 across and 1 high, centred, standing up.
pub fn cylinder(segments: u32) -> MeshData {
    let segments = segments.max(3);
    let mut m = MeshData::default();
    for (c, s, u) in ring(segments) {
        for (z, v) in [(-0.5f32, 0.0f32), (0.5, 1.0)] {
            m.vertices.push(Vertex { pos: [c * 0.5, s * 0.5, z], normal: [c, s, 0.0], uv: [u, v] });
        }
    }
    for k in 0..segments {
        let (a, b) = (k * 2, k * 2 + 2);
        m.indices.extend([a, b, a + 1, a + 1, b, b + 1]);
    }
    cap(&mut m, segments, 0.5, 0.5, true);
    cap(&mut m, segments, 0.5, -0.5, false);
    m
}

/// A cone 1 across at the bottom and 1 high, centred, point up.
pub fn cone(segments: u32) -> MeshData {
    let segments = segments.max(3);
    let mut m = MeshData::default();
    // The side's facing leans up by the slope (radius 0.5 over height 1).
    let (nz, nr) = (0.5f32 / 1.25f32.sqrt(), 1.0 / 1.25f32.sqrt());
    for (c, s, u) in ring(segments) {
        let n = [c * nr, s * nr, nz];
        m.vertices.push(Vertex { pos: [c * 0.5, s * 0.5, -0.5], normal: n, uv: [u, 0.0] });
        m.vertices.push(Vertex { pos: [0.0, 0.0, 0.5], normal: n, uv: [u, 1.0] });
    }
    for k in 0..segments {
        let (a, b) = (k * 2, k * 2 + 2);
        m.indices.extend([a, b, a + 1]);
    }
    cap(&mut m, segments, 0.5, -0.5, false);
    m
}

/// A capsule 1 high and 0.5 across (a body's shape): a cylinder with round ends.
pub fn capsule(segments: u32, rings: u32) -> MeshData {
    let (segments, half_rings) = (segments.max(3), (rings / 2).max(1));
    let (radius, half) = (0.25f32, 0.25f32);
    let mut m = MeshData::default();
    // The bottom half-ball's rings (pole to equator), then the top's (equator to pole): joining the two equators
    // makes the straight middle.
    let mut rows = 0u32;
    for (lift, from, to) in [(-half, std::f32::consts::PI, std::f32::consts::FRAC_PI_2), (half, std::f32::consts::FRAC_PI_2, 0.0)] {
        for r in 0..=half_rings {
            let theta = from + (to - from) * r as f32 / half_rings as f32;
            let (st, ct) = (theta.sin(), theta.cos());
            let v = (ct * radius + lift + 0.5).clamp(0.0, 1.0);
            for (c, s, u) in ring(segments) {
                let n = [st * c, st * s, ct];
                m.vertices.push(Vertex { pos: [n[0] * radius, n[1] * radius, n[2] * radius + lift], normal: n, uv: [u, v] });
            }
            rows += 1;
        }
    }
    let row = segments + 1;
    for r in 0..rows - 1 {
        for s in 0..segments {
            let (a, b) = (r * row + s, (r + 1) * row + s);
            // Rows go up here (the sphere's go down), so the other way round to face outward.
            m.indices.extend([a, a + 1, b, a + 1, b + 1, b]);
        }
    }
    m
}

/// A ring doughnut 1 across: `thickness` is the tube's width.
pub fn torus(segments: u32, sides: u32, thickness: f32) -> MeshData {
    let (segments, sides) = (segments.max(3), sides.max(3));
    let tube = (thickness * 0.5).clamp(0.01, 0.25);
    let major = 0.5 - tube;
    let mut m = MeshData::default();
    for (c, s, u) in ring(segments) {
        for (tc, ts, v) in ring(sides) {
            let n = [c * tc, s * tc, ts];
            m.vertices.push(Vertex { pos: [c * (major + tube * tc), s * (major + tube * tc), tube * ts], normal: n, uv: [u, v] });
        }
    }
    let row = sides + 1;
    for k in 0..segments {
        for j in 0..sides {
            let (a, b) = (k * row + j, (k + 1) * row + j);
            m.indices.extend([a, b, a + 1, a + 1, b, b + 1]);
        }
    }
    m
}

/// A ramp 1 on each side: the bottom and the back (-Y) are flat, the slope rises toward -Y.
pub fn wedge() -> MeshData {
    let mut m = MeshData::default();
    let mut quad = |p: [[f32; 3]; 4], n: [f32; 3]| {
        let base = m.vertices.len() as u32;
        for (k, pos) in p.into_iter().enumerate() {
            let uv = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]][k];
            m.vertices.push(Vertex { pos, normal: n, uv });
        }
        m.indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    };
    let s = 1.0 / 2.0f32.sqrt();
    quad([[-0.5, -0.5, -0.5], [-0.5, 0.5, -0.5], [0.5, 0.5, -0.5], [0.5, -0.5, -0.5]], [0.0, 0.0, -1.0]);
    quad([[0.5, -0.5, -0.5], [0.5, -0.5, 0.5], [-0.5, -0.5, 0.5], [-0.5, -0.5, -0.5]], [0.0, -1.0, 0.0]);
    quad([[-0.5, -0.5, 0.5], [0.5, -0.5, 0.5], [0.5, 0.5, -0.5], [-0.5, 0.5, -0.5]], [0.0, s, s]);
    let base = m.vertices.len() as u32;
    for (pos, n) in [([0.5, -0.5, -0.5], [1.0, 0.0, 0.0]), ([0.5, 0.5, -0.5], [1.0, 0.0, 0.0]), ([0.5, -0.5, 0.5], [1.0, 0.0, 0.0]), ([-0.5, -0.5, -0.5], [-1.0, 0.0, 0.0]), ([-0.5, -0.5, 0.5], [-1.0, 0.0, 0.0]), ([-0.5, 0.5, -0.5], [-1.0, 0.0, 0.0])] {
        m.vertices.push(Vertex { pos, normal: n, uv: [pos[1] + 0.5, pos[2] + 0.5] });
    }
    m.indices.extend([base, base + 1, base + 2, base + 3, base + 4, base + 5]);
    m
}

/// The dev texture (O3DE's DevTextures): a grey grid with a line every metre and a stronger one every four, so sizes
/// and distances read at a glance on anything blocked out. RGBA8, `size` pixels square, one metre a tile.
pub fn dev_grid(size: u32) -> Vec<u8> {
    let size = size.max(8);
    let mut px = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let line = |c: u32, every: u32, width: u32| c % (size / every).max(1) < width;
            let major = line(x, 1, 3) || line(y, 1, 3);
            let minor = line(x, 4, 1) || line(y, 4, 1);
            let v: u8 = if major { 60 } else if minor { 100 } else { 150 };
            px.extend([v, v, v.saturating_add(6), 255]);
        }
    }
    px
}

/// Each triangle split into four at its sides' middles (shared middles made once), `times` times: a finer mesh for
/// displacement up close (wgpu has no tessellation). Skinned meshes keep their bones' weights from the nearer end.
pub fn subdivide(mesh: &MeshData, times: u32) -> MeshData {
    let mut m = mesh.clone();
    for _ in 0..times {
        let mut verts = m.vertices.clone();
        let mut joints = m.joints.clone();
        let mut weights = m.weights.clone();
        let mut mids: std::collections::HashMap<(u32, u32), u32> = std::collections::HashMap::new();
        let mut mid = |a: u32, b: u32, verts: &mut Vec<Vertex>, joints: &mut Vec<[u8; 4]>, weights: &mut Vec<[f32; 4]>| -> u32 {
            let key = (a.min(b), a.max(b));
            if let Some(&k) = mids.get(&key) {
                return k;
            }
            let (va, vb) = (verts[a as usize], verts[b as usize]);
            let avg3 = |x: [f32; 3], y: [f32; 3]| [(x[0] + y[0]) * 0.5, (x[1] + y[1]) * 0.5, (x[2] + y[2]) * 0.5];
            let n = glam::Vec3::from(avg3(va.normal, vb.normal)).normalize_or(glam::Vec3::Z);
            verts.push(Vertex { pos: avg3(va.pos, vb.pos), normal: n.to_array(), uv: [(va.uv[0] + vb.uv[0]) * 0.5, (va.uv[1] + vb.uv[1]) * 0.5] });
            if !joints.is_empty() {
                joints.push(joints[a as usize]);
                weights.push(weights[a as usize]);
            }
            let k = verts.len() as u32 - 1;
            mids.insert(key, k);
            k
        };
        let mut indices = Vec::with_capacity(m.indices.len() * 4);
        for t in m.indices.chunks(3) {
            let (a, b, c) = (t[0], t[1], t[2]);
            let ab = mid(a, b, &mut verts, &mut joints, &mut weights);
            let bc = mid(b, c, &mut verts, &mut joints, &mut weights);
            let ca = mid(c, a, &mut verts, &mut joints, &mut weights);
            indices.extend_from_slice(&[a, ab, ca, ab, b, bc, ca, bc, c, ab, bc, ca]);
        }
        m.vertices = verts;
        m.joints = joints;
        m.weights = weights;
        m.indices = indices;
    }
    m
}
