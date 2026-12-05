//! Fewer-triangle copies of a mesh for far away (LODs), made on import: points close together are merged
//! (vertex clustering on a grid sized to hit the wanted share of triangles), and triangles that collapse are left
//! out. UVs, normals and bone weights follow the point kept for each cell.

use std::collections::HashMap;

use hearth_render::MeshData;

/// The shares of the triangles each LOD keeps (after the full mesh).
pub const SHARES: [f32; 2] = [0.5, 0.2];
/// Meshes smaller than this many triangles aren't worth a LOD.
pub const MIN_TRIANGLES: usize = 64;

/// The mesh merged on a grid of `cells` cells across its longest side.
fn cluster(mesh: &MeshData, cells: f32) -> MeshData {
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for v in &mesh.vertices {
        for a in 0..3 {
            lo[a] = lo[a].min(v.pos[a]);
            hi[a] = hi[a].max(v.pos[a]);
        }
    }
    let size = (0..3).map(|a| hi[a] - lo[a]).fold(0.0f32, f32::max).max(1e-6);
    let step = size / cells.max(1.0);
    let cell_of = |p: [f32; 3]| [((p[0] - lo[0]) / step) as i32, ((p[1] - lo[1]) / step) as i32, ((p[2] - lo[2]) / step) as i32];
    // Each cell keeps one point: the first seen, moved to the cell's average place, normal averaged. Points whose
    // UVs differ a lot (a seam) stay apart so textures don't smear.
    let mut cells_seen: HashMap<([i32; 3], [i32; 2]), u32> = HashMap::new();
    let mut sums: Vec<([f32; 3], [f32; 3], f32)> = Vec::new();
    let mut out = MeshData::default();
    let mut remap = Vec::with_capacity(mesh.vertices.len());
    let skinned = !mesh.joints.is_empty() && mesh.joints.len() == mesh.vertices.len();
    for (i, v) in mesh.vertices.iter().enumerate() {
        let uv_cell = [(v.uv[0] * 4.0).floor() as i32, (v.uv[1] * 4.0).floor() as i32];
        let key = (cell_of(v.pos), uv_cell);
        let k = *cells_seen.entry(key).or_insert_with(|| {
            out.vertices.push(*v);
            if skinned {
                out.joints.push(mesh.joints[i]);
                out.weights.push(mesh.weights.get(i).copied().unwrap_or([1.0, 0.0, 0.0, 0.0]));
            }
            sums.push(([0.0; 3], [0.0; 3], 0.0));
            (out.vertices.len() - 1) as u32
        });
        let s = &mut sums[k as usize];
        for a in 0..3 {
            s.0[a] += v.pos[a];
            s.1[a] += v.normal[a];
        }
        s.2 += 1.0;
        remap.push(k);
    }
    for (v, (p, n, c)) in out.vertices.iter_mut().zip(&sums) {
        v.pos = p.map(|x| x / c);
        let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-6);
        v.normal = n.map(|x| x / l);
    }
    let mut seen = std::collections::HashSet::new();
    for k in 0..mesh.indices.len() / 3 {
        let t = &mesh.indices[k * 3..k * 3 + 3];
        let (a, b, c) = (remap[t[0] as usize], remap[t[1] as usize], remap[t[2] as usize]);
        if a == b || b == c || a == c {
            continue;
        }
        // The same triangle twice (two merged into one place) is drawn once.
        let mut key = [a, b, c];
        key.sort_unstable();
        if seen.insert(key) {
            out.indices.extend_from_slice(&[a, b, c]);
        }
    }
    out
}

/// A copy with about `share` of the triangles (never more than the mesh has); None when the mesh is too small to
/// be worth it or nothing smaller can be made.
pub fn simplify(mesh: &MeshData, share: f32) -> Option<MeshData> {
    let have = mesh.indices.len() / 3;
    if have < MIN_TRIANGLES || mesh.vertices.is_empty() {
        return None;
    }
    let want = ((have as f32) * share.clamp(0.01, 1.0)) as usize;
    // Finer grids keep more triangles: search for the coarsest grid that still keeps about `want`.
    let (mut lo, mut hi) = (2.0f32, 1024.0f32);
    let mut best: Option<MeshData> = None;
    for _ in 0..14 {
        let mid = (lo * hi).sqrt();
        let m = cluster(mesh, mid);
        let n = m.indices.len() / 3;
        if n > want {
            hi = mid;
        } else {
            lo = mid;
            if n > 0 {
                best = Some(m);
            }
        }
        if (hi / lo) < 1.05 {
            break;
        }
    }
    best.filter(|m| m.indices.len() / 3 < have && m.indices.len() >= 3)
}

/// The LODs for a mesh, smallest share last (empty when it isn't worth it).
pub fn lods(mesh: &MeshData) -> Vec<MeshData> {
    SHARES.iter().filter_map(|&s| simplify(mesh, s)).collect()
}

/// Past how far (in multiples of the model's size) each LOD is used: the first LOD beyond 12 sizes, the second
/// beyond 30.
pub const SWITCH_AT: [f32; 2] = [12.0, 30.0];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lods_keep_fewer_triangles_and_the_shape() {
        let sphere = hearth_render::shapes::sphere(48, 64);
        let full = sphere.indices.len() / 3;
        let made = lods(&sphere);
        assert_eq!(made.len(), 2, "two LODs for a big enough mesh");
        let (a, b) = (made[0].indices.len() / 3, made[1].indices.len() / 3);
        assert!(a < full && b < a, "fewer and fewer: {full} → {a} → {b}");
        assert!(a as f32 <= full as f32 * 0.6 && b as f32 <= full as f32 * 0.3, "about the shares asked: {full} → {a} → {b}");
        // Still the same ball: every point about as far from the middle.
        for v in &made[1].vertices {
            let r = (v.pos[0] * v.pos[0] + v.pos[1] * v.pos[1] + v.pos[2] * v.pos[2]).sqrt();
            assert!((r - 1.0).abs() < 0.15, "still round: {r}");
        }
        for i in &made[1].indices {
            assert!((*i as usize) < made[1].vertices.len());
        }
        // A small mesh isn't worth it.
        assert!(lods(&hearth_render::shapes::cube()).is_empty());
    }
}
