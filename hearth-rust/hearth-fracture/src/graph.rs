//! Setting up destruction as a graph of steps (the idea of a dataflow graph): each node takes what the nodes wired
//! into it made and makes something new (a mesh, sites, a collection). The editor draws it and shows the pieces;
//! "Bake" saves the result as a `.hfracture` file the game loads. The usual graph is the thing's own mesh, sites
//! spread through it, the fracture, bond strength, anchoring to the ground and small pieces joined to neighbours.

use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::collection::Collection;
use crate::geom::{box_mesh, Tri};
use crate::voronoi::{clustered_sites, fracture, site_box, uniform_sites};

/// What a node does.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    /// The thing's own mesh (given when the graph runs).
    OwnMesh,
    /// A box (half sizes).
    Box { half: Vec3 },
    /// Sites spread evenly through the mesh wired in.
    Uniform { count: u32, seed: u64 },
    /// Sites crowded round a point (where it'll be hit), in the mesh's own space.
    Clustered { count: u32, seed: u64, around: Vec3, spread: f32 },
    /// Breaks the mesh (first wire) at the sites (second wire).
    Fracture,
    /// How strong the bonds are: damage to break a square metre of shared face.
    Strength { per_square_metre: f32 },
    /// Pieces at or below this height (in its own space) stay put.
    Anchor { below: f32 },
    /// Pieces smaller than this (cubic metres) join a neighbour.
    MergeSmall { volume: f32 },
}

impl Step {
    pub fn name(&self) -> &'static str {
        match self {
            Step::OwnMesh => "Its own mesh",
            Step::Box { .. } => "Box",
            Step::Uniform { .. } => "Sites spread evenly",
            Step::Clustered { .. } => "Sites round a point",
            Step::Fracture => "Fracture",
            Step::Strength { .. } => "Bond strength",
            Step::Anchor { .. } => "Anchor to the ground",
            Step::MergeSmall { .. } => "Join small pieces",
        }
    }

    /// How many wires it takes.
    pub fn inputs(&self) -> usize {
        match self {
            Step::OwnMesh | Step::Box { .. } => 0,
            Step::Fracture => 2,
            _ => 1,
        }
    }
}

/// A node: its step and the nodes wired into it (by index).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub step: Step,
    pub inputs: Vec<usize>,
    /// Where the editor draws it.
    pub at: [f32; 2],
}

/// What a node made.
#[derive(Clone, Debug, PartialEq)]
pub enum Made {
    Mesh(Vec<Tri>),
    Sites(Vec<Vec3>, Vec<Tri>),
    Pieces(Collection),
}

impl Made {
    pub fn kind(&self) -> &'static str {
        match self {
            Made::Mesh(_) => "a mesh",
            Made::Sites(..) => "sites",
            Made::Pieces(_) => "pieces",
        }
    }
}

/// A destruction set-up.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Graph {
    pub nodes: Vec<Node>,
    /// The node whose pieces are the result.
    pub output: usize,
}

impl Default for Graph {
    fn default() -> Graph {
        Graph::standard(24, 1)
    }
}

impl Graph {
    /// The usual chain: own mesh → sites → fracture → strength → anchor → join small pieces.
    pub fn standard(count: u32, seed: u64) -> Graph {
        let n = |step: Step, inputs: Vec<usize>, x: f32, y: f32| Node { step, inputs, at: [x, y] };
        Graph {
            nodes: vec![
                n(Step::OwnMesh, vec![], 0.0, 0.0),
                n(Step::Uniform { count, seed }, vec![0], 0.0, 110.0),
                n(Step::Fracture, vec![0, 1], 220.0, 55.0),
                n(Step::Strength { per_square_metre: 400.0 }, vec![2], 440.0, 55.0),
                n(Step::Anchor { below: f32::MIN }, vec![3], 660.0, 55.0),
                n(Step::MergeSmall { volume: 0.0005 }, vec![4], 880.0, 55.0),
            ],
            output: 5,
        }
    }

    /// Runs one node (and what's wired into it). `own`: the thing's mesh, for `OwnMesh`.
    pub fn run_node(&self, k: usize, own: &[Tri]) -> Result<Made, String> {
        let mut seen = vec![false; self.nodes.len()];
        self.eval(k, own, &mut seen)
    }

    /// Runs the graph: the output's pieces.
    pub fn run(&self, own: &[Tri]) -> Result<Collection, String> {
        match self.run_node(self.output, own)? {
            Made::Pieces(c) if c.parts.is_empty() => Err("the fracture made no pieces: are the sites inside the mesh?".into()),
            Made::Pieces(c) => Ok(c),
            other => Err(format!("the last node makes {}, not pieces: end with Fracture or a step after it", other.kind())),
        }
    }

    fn eval(&self, k: usize, own: &[Tri], seen: &mut [bool]) -> Result<Made, String> {
        let node = self.nodes.get(k).ok_or_else(|| format!("a wire goes to node {}, which isn't there", k + 1))?;
        if seen[k] {
            return Err(format!("{} is wired into itself (a loop)", node.step.name()));
        }
        if node.inputs.len() < node.step.inputs() {
            return Err(format!("{} needs {} wire{} in", node.step.name(), node.step.inputs(), if node.step.inputs() == 1 { "" } else { "s" }));
        }
        seen[k] = true;
        let mut ins = Vec::new();
        for &i in node.inputs.iter().take(node.step.inputs()) {
            ins.push(self.eval(i, own, seen)?);
        }
        seen[k] = false;
        let mesh_of = |m: &Made| match m {
            Made::Mesh(t) | Made::Sites(_, t) => Ok(t.clone()),
            other => Err(format!("{} needs a mesh wired in, not {}", node.step.name(), other.kind())),
        };
        let pieces_of = |m: Made| match m {
            Made::Pieces(c) => Ok(c),
            other => Err(format!("{} needs pieces wired in, not {}", node.step.name(), other.kind())),
        };
        Ok(match &node.step {
            Step::OwnMesh => {
                if own.is_empty() {
                    return Err("there's no mesh: the thing has no shape or model to break".into());
                }
                Made::Mesh(own.to_vec())
            }
            Step::Box { half } => Made::Mesh(box_mesh(*half)),
            Step::Uniform { count, seed } => {
                let m = mesh_of(&ins[0])?;
                let (lo, hi) = site_box(&m);
                Made::Sites(uniform_sites(lo, hi, (*count).clamp(1, 512) as usize, *seed), m)
            }
            Step::Clustered { count, seed, around, spread } => {
                let m = mesh_of(&ins[0])?;
                let (lo, hi) = site_box(&m);
                Made::Sites(clustered_sites(lo, hi, (*count).clamp(1, 512) as usize, *seed, *around, *spread), m)
            }
            Step::Fracture => {
                let m = mesh_of(&ins[0])?;
                let Made::Sites(sites, _) = &ins[1] else {
                    return Err(format!("Fracture's second wire needs sites, not {}", ins[1].kind()));
                };
                Made::Pieces(Collection::from_pieces(&fracture(&m, sites), 400.0))
            }
            Step::Strength { per_square_metre } => {
                let mut c = pieces_of(ins.remove(0))?;
                c.set_strength(*per_square_metre);
                Made::Pieces(c)
            }
            Step::Anchor { below } => {
                let mut c = pieces_of(ins.remove(0))?;
                c.anchor_below(*below);
                Made::Pieces(c)
            }
            Step::MergeSmall { volume } => {
                let mut c = pieces_of(ins.remove(0))?;
                c.merge_small(*volume);
                Made::Pieces(c)
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_standard_graph_breaks_a_box() {
        let mut g = Graph::standard(16, 4);
        let own = box_mesh(Vec3::new(1.0, 0.2, 1.0));
        g.nodes[4].step = Step::Anchor { below: -1.0 };
        let c = g.run(&own).unwrap();
        assert!(c.parts.len() >= 8, "{}", c.parts.len());
        assert!(c.parts.iter().any(|p| p.anchored));
        assert!(c.bonds.iter().all(|b| (b.strength - b.area * 400.0).abs() < 1e-3));
        // A node's own result, for the editor's preview.
        assert!(matches!(g.run_node(1, &own), Ok(Made::Sites(s, _)) if s.len() == 16));
    }

    #[test]
    fn mistakes_are_explained() {
        let mut g = Graph::standard(8, 1);
        assert!(g.run(&[]).unwrap_err().contains("no mesh"));
        g.nodes[2].inputs = vec![0];
        assert_eq!(g.run(&box_mesh(Vec3::ONE)).unwrap_err(), "Fracture needs 2 wires in");
        g.nodes[2].inputs = vec![0, 0];
        assert_eq!(g.run(&box_mesh(Vec3::ONE)).unwrap_err(), "Fracture's second wire needs sites, not a mesh");
        g.nodes[2].inputs = vec![0, 1];
        g.nodes[1].inputs = vec![5];
        assert!(g.run(&box_mesh(Vec3::ONE)).unwrap_err().contains("loop"));
        let mut g = Graph::standard(8, 1);
        g.output = 1;
        assert!(g.run(&box_mesh(Vec3::ONE)).unwrap_err().contains("not pieces"));
        let json = serde_json::to_string(&Graph::default()).unwrap();
        assert_eq!(serde_json::from_str::<Graph>(&json).unwrap(), Graph::default());
    }
}
