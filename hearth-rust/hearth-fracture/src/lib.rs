//! Hearth Engine's destruction, our own: Voronoi fracture (pieces cut from a mesh with the planes between
//! scattered points, each closed with a cap), geometry collections (pieces held by bonds as strong as the face they
//! share; damage breaks bonds; what's still joined falls as one body, what's anchored stays), and a graph of steps
//! to set it up (the editor's Destruction tab). Done offline in the editor (`Graph::run`, saved as `.hfracture`)
//! or while the game runs (`runtime`: sites crowded round the hit). `hearth-game::destruction` puts the pieces into
//! Rapier and tidies the debris away.
//!
//! Cheap by design (the i3 laptop): a few dozen pieces, hulls for physics (never meshes), and pieces merged
//! until none is a crumb.

pub mod collection;
pub mod geom;
pub mod graph;
pub mod voronoi;

pub use collection::{Bond, Collection, Part};
pub use geom::{box_mesh, from_indexed, Plane, Tri};
pub use graph::{Graph, Made, Node, Step};
pub use voronoi::{clustered_sites, fracture, uniform_sites, Piece};

/// Breaks a mesh while the game runs: `count` pieces crowded round `hit` (in the mesh's own space), bonds of
/// `strength` a square metre, anchored at or below `anchor_below`, crumbs joined to neighbours.
pub fn runtime(mesh: &[Tri], hit: glam::Vec3, count: usize, seed: u64, strength: f32, anchor_below: f32) -> Collection {
    let (lo, hi) = voronoi::site_box(mesh);
    let spread = (hi - lo).length() * 0.25;
    let sites = clustered_sites(lo, hi, count.clamp(2, 128), seed, hit, spread);
    let mut c = Collection::from_pieces(&fracture(mesh, &sites), strength);
    c.anchor_below(anchor_below);
    let total: f32 = c.parts.iter().map(|p| p.volume).sum();
    c.merge_small(total / (count.max(1) as f32 * 40.0));
    c
}
