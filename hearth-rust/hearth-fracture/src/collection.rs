//! A geometry collection: a broken-up thing's pieces and the bonds between neighbours. Damage weakens the bonds
//! near it; a bond that takes more than its strength breaks. The pieces still joined form clusters: a cluster with
//! an anchored piece (resting on the ground, built into a wall) stays put, the others fall as one body each.
//! Saved as a `.hfracture` file (made in the editor, offline) or made while the game runs.

use std::path::Path;

use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::geom::{corners, Tri};
use crate::voronoi::Piece;

/// A piece in a collection.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub triangles: Vec<Tri>,
    pub centre: Vec3,
    pub volume: f32,
    /// Held in place (part of the ground, the wall it's built into).
    pub anchored: bool,
}

/// Two neighbouring pieces held together.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bond {
    pub a: usize,
    pub b: usize,
    /// The area of the face they share (square metres).
    pub area: f32,
    /// How much damage breaks it.
    pub strength: f32,
    /// How much it has taken.
    pub damage: f32,
}

impl Bond {
    pub fn broken(&self) -> bool {
        self.damage >= self.strength
    }
}

/// A broken-up thing.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Collection {
    pub parts: Vec<Part>,
    pub bonds: Vec<Bond>,
}

impl Collection {
    /// From fractured pieces, each bond as strong as `per_square_metre` times its face's area.
    pub fn from_pieces(pieces: &[Piece], per_square_metre: f32) -> Collection {
        let parts = pieces.iter().map(|p| Part { triangles: p.triangles.clone(), centre: p.centre, volume: p.volume, anchored: false }).collect();
        let mut bonds = Vec::new();
        for (i, p) in pieces.iter().enumerate() {
            for (j, area) in &p.neighbours {
                if i < *j {
                    bonds.push(Bond { a: i, b: *j, area: *area, strength: area * per_square_metre, damage: 0.0 });
                }
            }
        }
        Collection { parts, bonds }
    }

    /// Every bond's strength set again from its area.
    pub fn set_strength(&mut self, per_square_metre: f32) {
        for b in &mut self.bonds {
            b.strength = b.area * per_square_metre;
        }
    }

    /// Anchors the pieces with a corner at or below `height` (in the collection's own space).
    pub fn anchor_below(&mut self, height: f32) {
        for p in &mut self.parts {
            p.anchored = p.triangles.iter().flat_map(|t| t.iter()).any(|v| v.z <= height + 1e-4);
        }
    }

    /// Pieces smaller than `volume` join their biggest neighbour (no crumbs that cost a body each).
    pub fn merge_small(&mut self, volume: f32) {
        loop {
            let bonded = |k: usize| self.bonds.iter().any(|b| b.a == k || b.b == k);
            let Some(small) = (0..self.parts.len()).filter(|&k| self.parts[k].volume < volume && bonded(k)).min_by(|&a, &b| self.parts[a].volume.total_cmp(&self.parts[b].volume)) else { break };
            let into = self.bonds.iter().filter(|b| b.a == small || b.b == small).map(|b| if b.a == small { b.b } else { b.a }).max_by(|&a, &b| self.parts[a].volume.total_cmp(&self.parts[b].volume));
            let Some(into) = into else { break };
            let gone = self.parts[small].clone();
            let keep = &mut self.parts[into];
            let v = keep.volume + gone.volume;
            keep.centre = (keep.centre * keep.volume + gone.centre * gone.volume) / v.max(1e-12);
            keep.volume = v;
            keep.anchored |= gone.anchored;
            // The faces they shared are inside now; the rest of the small piece's skin joins.
            keep.triangles.extend(gone.triangles);
            // Bonds move over, the one between them goes, doubles are added together.
            let mut bonds: Vec<Bond> = Vec::new();
            for mut b in std::mem::take(&mut self.bonds) {
                if (b.a == small && b.b == into) || (b.a == into && b.b == small) {
                    continue;
                }
                if b.a == small {
                    b.a = into;
                }
                if b.b == small {
                    b.b = into;
                }
                let (a, c) = (b.a.min(b.b), b.a.max(b.b));
                b.a = a;
                b.b = c;
                match bonds.iter_mut().find(|x| x.a == b.a && x.b == b.b) {
                    Some(x) => {
                        x.area += b.area;
                        x.strength += b.strength;
                    }
                    None => bonds.push(b),
                }
            }
            // The small piece's place is taken by the last one.
            let last = self.parts.len() - 1;
            self.parts.swap_remove(small);
            for b in &mut bonds {
                if b.a == last {
                    b.a = small;
                }
                if b.b == last {
                    b.b = small;
                }
            }
            self.bonds = bonds;
        }
    }

    /// Damage at a point (falling off to nothing at `radius`). Returns how many bonds broke.
    pub fn damage(&mut self, at: Vec3, radius: f32, amount: f32) -> usize {
        let all: Vec<usize> = (0..self.parts.len()).collect();
        self.damage_among(&all, at, radius, amount)
    }

    /// Damage to the bonds between these pieces only (one chunk that has moved: `at` in the collection's space).
    pub fn damage_among(&mut self, parts: &[usize], at: Vec3, radius: f32, amount: f32) -> usize {
        let mut inside = vec![false; self.parts.len()];
        for &k in parts {
            if let Some(x) = inside.get_mut(k) {
                *x = true;
            }
        }
        let mut broke = 0;
        for b in &mut self.bonds {
            if b.broken() || !inside[b.a] || !inside[b.b] {
                continue;
            }
            let mid = (self.parts[b.a].centre + self.parts[b.b].centre) * 0.5;
            let d = (mid - at).length();
            if d < radius {
                b.damage += amount * (1.0 - d / radius.max(1e-6));
                if b.broken() {
                    broke += 1;
                }
            }
        }
        broke
    }

    /// The pieces still joined, as groups (each sorted; the groups in order of their first piece).
    pub fn clusters(&self) -> Vec<Vec<usize>> {
        let n = self.parts.len();
        let mut up: Vec<usize> = (0..n).collect();
        fn root(up: &mut [usize], mut k: usize) -> usize {
            while up[k] != k {
                up[k] = up[up[k]];
                k = up[k];
            }
            k
        }
        for b in self.bonds.iter().filter(|b| !b.broken()) {
            let (ra, rb) = (root(&mut up, b.a), root(&mut up, b.b));
            if ra != rb {
                up[ra.max(rb)] = ra.min(rb);
            }
        }
        let mut groups: Vec<Vec<usize>> = Vec::new();
        let mut which = vec![usize::MAX; n];
        for k in 0..n {
            let r = root(&mut up, k);
            if which[r] == usize::MAX {
                which[r] = groups.len();
                groups.push(Vec::new());
            }
            groups[which[r]].push(k);
        }
        groups
    }

    /// Whether a group holds an anchored piece.
    pub fn anchored(&self, group: &[usize]) -> bool {
        group.iter().any(|&k| self.parts[k].anchored)
    }

    /// A group's centre of mass and its volume.
    pub fn centre_of(&self, group: &[usize]) -> (Vec3, f32) {
        let v: f32 = group.iter().map(|&k| self.parts[k].volume).sum();
        let c = group.iter().map(|&k| self.parts[k].centre * self.parts[k].volume).sum::<Vec3>() / v.max(1e-12);
        (c, v)
    }

    /// Each piece of a group as the corners of its hull, from `origin` (a physics body's shapes).
    pub fn hulls(&self, group: &[usize], origin: Vec3) -> Vec<Vec<Vec3>> {
        group.iter().map(|&k| corners(&self.parts[k].triangles).into_iter().map(|p| p - origin).collect()).collect()
    }

    /// A group's surface, from `origin`, flat-shaded: (positions, normals, triangles).
    pub fn surface(&self, group: &[usize], origin: Vec3) -> (Vec<Vec3>, Vec<Vec3>, Vec<[u32; 3]>) {
        let mut pos = Vec::new();
        let mut nor = Vec::new();
        let mut tri = Vec::new();
        for &k in group {
            for t in &self.parts[k].triangles {
                let n = (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero();
                let base = pos.len() as u32;
                for p in t {
                    pos.push(*p - origin);
                    nor.push(n);
                }
                tri.push([base, base + 1, base + 2]);
            }
        }
        (pos, nor, tri)
    }

    pub fn load(path: &Path) -> Result<Collection, String> {
        match hearth_save::load(path) {
            hearth_save::Loaded::Good(v) | hearth_save::Loaded::FromBackup(v) => serde_json::from_value(v).map_err(|e| format!("{}: {e}", path.display())),
            hearth_save::Loaded::Missing => Err(format!("{} isn't there: make it in the editor's Destruction tab (Bake)", path.display())),
            hearth_save::Loaded::Broken(why) => Err(why),
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let v = serde_json::to_value(self).map_err(|e| e.to_string())?;
        hearth_save::save_whole(path, &v, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::box_mesh;
    use crate::voronoi::{fracture, site_box, uniform_sites};

    fn wall() -> Collection {
        let mesh = box_mesh(Vec3::new(2.0, 0.15, 1.5));
        let (lo, hi) = site_box(&mesh);
        let mut c = Collection::from_pieces(&fracture(&mesh, &uniform_sites(lo, hi, 24, 11)), 100.0);
        c.anchor_below(-1.5);
        c
    }

    #[test]
    fn damage_breaks_bonds_and_splits_the_wall() {
        let mut c = wall();
        assert_eq!(c.clusters().len(), 1, "whole at first");
        assert!(c.parts.iter().any(|p| p.anchored) && c.parts.iter().any(|p| !p.anchored));
        let weakest = c.bonds.iter().map(|b| b.strength).fold(f32::MAX, f32::min);
        assert_eq!(c.damage(Vec3::new(0.0, 0.0, 0.5), 0.9, weakest * 0.5), 0, "a tap breaks nothing");
        let broke = c.damage(Vec3::new(0.0, 0.0, 0.5), 0.9, 1e6);
        assert!(broke > 0);
        let groups = c.clusters();
        assert!(groups.len() > 1, "{groups:?}");
        assert!(groups.iter().any(|g| c.anchored(g)), "what's left standing");
        assert!(groups.iter().any(|g| !c.anchored(g)), "what falls");
        let pieces: usize = groups.iter().map(|g| g.len()).sum();
        assert_eq!(pieces, c.parts.len(), "every piece in one group");
    }

    #[test]
    fn small_pieces_join_their_neighbours() {
        let mut c = wall();
        let total: f32 = c.parts.iter().map(|p| p.volume).sum();
        let smallest = c.parts.iter().map(|p| p.volume).fold(f32::MAX, f32::min);
        c.merge_small(smallest * 4.0);
        assert!(c.parts.iter().all(|p| p.volume >= smallest * 4.0 - 1e-6) || c.parts.len() == 1);
        let after: f32 = c.parts.iter().map(|p| p.volume).sum();
        assert!((after - total).abs() < 1e-3);
        assert!(c.bonds.iter().all(|b| b.a < c.parts.len() && b.b < c.parts.len() && b.a != b.b));
        assert_eq!(c.clusters().len(), 1, "still in one piece");
    }

    #[test]
    fn a_collection_saves_and_loads() {
        let dir = std::env::temp_dir().join(format!("hearth-fracture-{}", std::process::id()));
        let file = dir.join("wall.hfracture");
        let c = wall();
        c.save(&file).unwrap();
        assert_eq!(Collection::load(&file).unwrap(), c);
        assert!(Collection::load(&dir.join("nothing.hfracture")).unwrap_err().contains("Bake"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
