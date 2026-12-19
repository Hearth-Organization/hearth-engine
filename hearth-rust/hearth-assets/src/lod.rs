//! Fewer-triangle copies of a mesh for far away (LODs), made on import. Edge collapse by error (meshoptimizer's
//! simplifier, MIT): the edges whose removal changes the shape least go first, and only the points kept are used, so
//! their UVs, normals and bone weights are exactly the full mesh's (a character bends the same at every LOD). When
//! that can't get small enough (a mesh of loose bits), points close together are merged on a grid instead.

use std::collections::HashMap;

use hearth_render::MeshData;

/// The shares of the triangles each LOD keeps (after the full mesh): each about half the one before, so a
/// million-triangle model is a few thousand when it's small on screen.
pub const SHARES: [f32; 5] = [0.5, 0.25, 0.12, 0.05, 0.02];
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

/// Only the points the triangles use, in the order they're first used (fast for the graphics card), weights kept.
fn compact(mesh: &MeshData, indices: &[u32]) -> MeshData {
    let skinned = !mesh.joints.is_empty() && mesh.joints.len() == mesh.vertices.len();
    let mut map = vec![u32::MAX; mesh.vertices.len()];
    let mut out = MeshData::default();
    for &i in indices {
        let i = i as usize;
        if map[i] == u32::MAX {
            map[i] = out.vertices.len() as u32;
            out.vertices.push(mesh.vertices[i]);
            if skinned {
                out.joints.push(mesh.joints[i]);
                out.weights.push(mesh.weights.get(i).copied().unwrap_or([1.0, 0.0, 0.0, 0.0]));
            }
        }
        out.indices.push(map[i]);
    }
    out
}

/// About `share` of the triangles by edge collapse (None when it can't get to within half again of that).
fn collapse(mesh: &MeshData, share: f32) -> Option<MeshData> {
    let have = mesh.indices.len() / 3;
    let want = ((have as f32) * share).max(1.0) as usize * 3;
    let pos: Vec<[f32; 3]> = mesh.vertices.iter().map(|v| v.pos).collect();
    let bytes: &[u8] = unsafe { std::slice::from_raw_parts(pos.as_ptr() as *const u8, pos.len() * 12) };
    let adapter = meshopt::VertexDataAdapter::new(bytes, 12, 0).ok()?;
    // UV seams split points, so a plain collapse would open cracks there: collapse on one point per place
    // (a shadow index list), then draw with the real points.
    let shadow = {
        let mut first: std::collections::HashMap<[u32; 3], u32> = std::collections::HashMap::new();
        let remap: Vec<u32> = pos.iter().enumerate().map(|(i, p)| *first.entry([p[0].to_bits(), p[1].to_bits(), p[2].to_bits()]).or_insert(i as u32)).collect();
        mesh.indices.iter().map(|&i| remap[i as usize]).collect::<Vec<u32>>()
    };
    let kept = meshopt::simplify(&shadow, &adapter, want, 1.0, meshopt::SimplifyOptions::None, None);
    if kept.len() >= mesh.indices.len() || kept.len() > want * 3 / 2 || kept.len() < 3 {
        return None;
    }
    // Each shadow point is a real point (the first at its place), so it draws with that point's UV and weights:
    // one side of each seam keeps its UVs, which far away can't be seen.
    Some(compact(mesh, &kept))
}

/// A copy with about `share` of the triangles (never more than the mesh has); None when the mesh is too small to
/// be worth it or nothing smaller can be made.
pub fn simplify(mesh: &MeshData, share: f32) -> Option<MeshData> {
    let have = mesh.indices.len() / 3;
    if have < MIN_TRIANGLES || mesh.vertices.is_empty() {
        return None;
    }
    if let Some(m) = collapse(mesh, share.clamp(0.005, 1.0)) {
        return Some(m);
    }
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

/// The LODs for a mesh, smallest share last (empty when it isn't worth it). A mesh gets as many as take it down to
/// about `FEWEST` triangles; each is made from the one before (quicker, and the shape degrades smoothly).
pub fn lods(mesh: &MeshData) -> Vec<MeshData> {
    let have = mesh.indices.len() / 3;
    let mut out: Vec<MeshData> = Vec::new();
    for &s in SHARES.iter() {
        let want = (have as f32 * s) as usize;
        if want < FEWEST && !out.is_empty() {
            break;
        }
        let from = out.last().unwrap_or(mesh);
        let from_have = from.indices.len() / 3;
        let Some(m) = simplify(from, (want as f32 / from_have.max(1) as f32).min(1.0)) else { break };
        if m.indices.len() / 3 >= from_have {
            break;
        }
        out.push(m);
    }
    out
}

/// A LOD isn't made below this many triangles (except the first).
pub const FEWEST: usize = 400;

/// Past how far (in multiples of the model's size) each LOD is used: about twice as far for each half of the
/// triangles (a part covers a quarter of the screen's height at about 2 sizes away).
pub const SWITCH_AT: [f32; 5] = [6.0, 12.0, 24.0, 48.0, 96.0];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lods_keep_fewer_triangles_and_the_shape() {
        let sphere = hearth_render::shapes::sphere(48, 64);
        let full = sphere.indices.len() / 3;
        let made = lods(&sphere);
        assert!(made.len() >= 2, "LODs for a big enough mesh: {}", made.len());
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

    #[test]
    fn a_heavy_mesh_goes_down_to_a_few_hundred_triangles_with_its_weights() {
        // about 1.2 million triangles, every point weighted to a bone by its height
        let mut ball = hearth_render::shapes::sphere(600, 1000);
        ball.joints = ball.vertices.iter().map(|v| [if v.pos[1] > 0.0 { 1 } else { 0 }, 0, 0, 0]).collect();
        ball.weights = ball.vertices.iter().map(|_| [1.0, 0.0, 0.0, 0.0]).collect();
        let full = ball.indices.len() / 3;
        let t = std::time::Instant::now();
        let made = lods(&ball);
        let took = t.elapsed().as_secs_f32();
        let last = made.last().expect("LODs").indices.len() / 3;
        assert!(full > 1_000_000 && last < full / 30, "{full} → {last}");
        assert!(took < 60.0, "made in {took:.1} s");
        for m in &made {
            assert_eq!(m.joints.len(), m.vertices.len(), "weights kept");
            for (v, j) in m.vertices.iter().zip(&m.joints) {
                assert_eq!(j[0], if v.pos[1] > 0.0 { 1 } else { 0 }, "each point keeps its own bone");
            }
        }
        eprintln!("{full} → {:?} in {took:.1} s", made.iter().map(|m| m.indices.len() / 3).collect::<Vec<_>>());
    }
}
