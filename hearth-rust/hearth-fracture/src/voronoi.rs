//! Voronoi fracture: points (sites) are scattered through a mesh, and each piece is the part of the mesh nearer to
//! its site than to any other, cut out with the planes halfway between sites. Pieces that share a cut face are
//! neighbours, with that face's area (the bond that holds them together).

use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::geom::{area, bounds, clip, volume_and_centre, Plane, Tri};

/// A cell while it is cut: its triangles, and its neighbours with how much face it shares with each.
type Cell = (Vec<Tri>, Vec<(usize, f32)>);

/// Small, fast and the same everywhere (xorshift64*).
#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// From 0 to 1.
    pub fn unit(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// Sites spread evenly through a box.
pub fn uniform_sites(lo: Vec3, hi: Vec3, count: usize, seed: u64) -> Vec<Vec3> {
    let mut r = Rng::new(seed);
    (0..count).map(|_| lo + (hi - lo) * Vec3::new(r.unit(), r.unit(), r.unit())).collect()
}

/// Sites crowded round an impact (small pieces there, big ones further off), kept inside the box.
pub fn clustered_sites(lo: Vec3, hi: Vec3, count: usize, seed: u64, around: Vec3, spread: f32) -> Vec<Vec3> {
    let mut r = Rng::new(seed);
    let mut out = Vec::with_capacity(count);
    for k in 0..count {
        // Half near the impact, the rest anywhere (so the far side still breaks into a few big pieces).
        let p = if k.is_multiple_of(2) {
            let dir = Vec3::new(r.unit() * 2.0 - 1.0, r.unit() * 2.0 - 1.0, r.unit() * 2.0 - 1.0).normalize_or_zero();
            let d = spread * r.unit() * r.unit();
            around + dir * d
        } else {
            lo + (hi - lo) * Vec3::new(r.unit(), r.unit(), r.unit())
        };
        out.push(p.clamp(lo, hi));
    }
    out
}

/// A piece of a fractured mesh.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Piece {
    pub triangles: Vec<Tri>,
    pub centre: Vec3,
    pub volume: f32,
    /// Neighbouring pieces (indices) and the area of the face shared with each.
    pub neighbours: Vec<(usize, f32)>,
}

/// Breaks a closed mesh into one piece per site (sites outside the mesh, or too close to another, give nothing).
pub fn fracture(mesh: &[Tri], sites: &[Vec3]) -> Vec<Piece> {
    // Sites closer than a millimetre to an earlier one are dropped (their pieces would be slivers).
    let mut s: Vec<Vec3> = Vec::new();
    for p in sites {
        if !s.iter().any(|q| (*q - *p).length_squared() < 1e-6) {
            s.push(*p);
        }
    }
    let mut cells: Vec<Cell> = Vec::with_capacity(s.len());
    for (i, si) in s.iter().enumerate() {
        // Nearest sites first: their planes cut the most, so later ones are skipped sooner.
        let mut order: Vec<usize> = (0..s.len()).filter(|&j| j != i).collect();
        order.sort_by(|&a, &b| (s[a] - *si).length_squared().total_cmp(&(s[b] - *si).length_squared()));
        // Each triangle remembers which neighbour's plane made it (None: the mesh's own surface).
        let mut cur: Vec<(Tri, Option<usize>)> = mesh.iter().map(|t| (*t, None)).collect();
        for j in order {
            if cur.is_empty() {
                break;
            }
            let plane = Plane::new(s[j] - *si, (*si + s[j]) * 0.5);
            // Wholly inside: this plane doesn't touch the piece.
            if cur.iter().all(|(t, _)| t.iter().all(|p| plane.side(*p) <= 1e-6)) {
                continue;
            }
            cur = clip_tagged(&cur, &plane, j);
        }
        let mut touching: Vec<(usize, f32)> = Vec::new();
        for (t, tag) in &cur {
            if let Some(j) = tag {
                match touching.iter_mut().find(|(k, _)| k == j) {
                    Some(e) => e.1 += area(t),
                    None => touching.push((*j, area(t))),
                }
            }
        }
        cells.push((cur.into_iter().map(|(t, _)| t).collect(), touching));
    }
    // Empty cells go; neighbours are renumbered, and the shared area is the smaller of the two sides' (a later cut
    // can trim one side's face).
    let keep: Vec<Option<usize>> = {
        let mut n = 0;
        cells
            .iter()
            .map(|(t, _)| {
                let (v, _) = volume_and_centre(t);
                if t.len() >= 4 && v > 1e-9 {
                    n += 1;
                    Some(n - 1)
                } else {
                    None
                }
            })
            .collect()
    };
    let mut out = Vec::new();
    for (i, (tris, touching)) in cells.iter().enumerate() {
        if keep[i].is_none() {
            continue;
        }
        let (volume, centre) = volume_and_centre(tris);
        let mut neighbours = Vec::new();
        for (j, a) in touching {
            let Some(nj) = keep[*j] else { continue };
            let back = cells[*j].1.iter().find(|(k, _)| *k == i).map(|(_, b)| *b).unwrap_or(0.0);
            let shared = a.min(back);
            if shared > 1e-8 {
                neighbours.push((nj, shared));
            }
        }
        out.push(Piece { triangles: tris.clone(), centre, volume, neighbours });
    }
    out
}

/// `clip`, keeping each triangle's tag (the cap gets `tag`).
fn clip_tagged(cur: &[(Tri, Option<usize>)], plane: &Plane, tag: usize) -> Vec<(Tri, Option<usize>)> {
    // Clip the whole piece once for the cap, then each tag group for its surviving parts.
    let all: Vec<Tri> = cur.iter().map(|(t, _)| *t).collect();
    let (_, cap) = clip(&all, plane);
    let mut out: Vec<(Tri, Option<usize>)> = Vec::new();
    let mut groups: Vec<Option<usize>> = cur.iter().map(|(_, g)| *g).collect();
    groups.sort();
    groups.dedup();
    for g in groups {
        let part: Vec<Tri> = cur.iter().filter(|(_, x)| *x == g).map(|(t, _)| *t).collect();
        let (kept, own_cap) = clip(&part, plane);
        // Only the triangles that were there before (not this group's own cap: the whole piece's cap is used).
        let n = kept.len() - own_cap.len();
        out.extend(kept.into_iter().take(n).map(|t| (t, g)));
    }
    out.extend(cap.into_iter().map(|t| (t, Some(tag))));
    out
}

/// The box round a mesh, a little bigger (sites on its edge still cut).
pub fn site_box(mesh: &[Tri]) -> (Vec3, Vec3) {
    let (lo, hi) = bounds(mesh);
    let pad = (hi - lo) * 0.001;
    (lo - pad, hi + pad)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::box_mesh;

    #[test]
    fn a_box_breaks_into_pieces_that_fill_it() {
        let cube = box_mesh(Vec3::new(1.0, 0.5, 2.0));
        let (lo, hi) = site_box(&cube);
        let sites = uniform_sites(lo, hi, 12, 7);
        let pieces = fracture(&cube, &sites);
        assert!(pieces.len() >= 10, "{}", pieces.len());
        let total: f32 = pieces.iter().map(|p| p.volume).sum();
        assert!((total - 8.0).abs() < 0.02, "the pieces fill the box: {total}");
        // Neighbours on both sides, sharing the same face.
        for (i, p) in pieces.iter().enumerate() {
            assert!(p.volume > 0.0);
            for (j, a) in &p.neighbours {
                let back = pieces[*j].neighbours.iter().find(|(k, _)| *k == i).map(|(_, b)| *b);
                assert!(back.is_some_and(|b| (b - a).abs() < 1e-4), "{i}-{j}: {a} and {back:?}");
            }
        }
        // The same seed, the same pieces.
        assert_eq!(fracture(&cube, &uniform_sites(lo, hi, 12, 7)), pieces);
    }

    #[test]
    fn sites_crowd_round_the_impact() {
        let (lo, hi) = (Vec3::splat(-1.0), Vec3::splat(1.0));
        let around = Vec3::new(1.0, 0.0, 0.0);
        let s = clustered_sites(lo, hi, 40, 3, around, 0.4);
        let near = s.iter().filter(|p| (**p - around).length() < 0.45).count();
        assert!(near >= 18, "{near}");
        assert!(s.iter().all(|p| p.cmpge(lo).all() && p.cmple(hi).all()));
    }
}
