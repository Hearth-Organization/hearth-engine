//! Decals on entities ("stains": blood, mould, water marks, dirt), saved in levels. The entity's box (its place,
//! turn and size) paints the surfaces inside it, projected along its -Z.

use hearth_render::{Decal, DecalShape};
use hearth_world::{GlobalTransform, World};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stain {
    pub shape: DecalShape,
    /// Linear colour and how strong.
    pub color: [f32; 4],
    /// Changes the pattern.
    pub seed: f32,
    /// Covers what's there (blood, paint) instead of tinting it (dirt, mould, wet).
    pub paint: bool,
    /// Shines like a wet floor in the reflections (0 = not at all, 1 = a puddle).
    pub shine: f32,
    /// Skips surfaces turned further than this (degrees) from facing back up its box: a floor stain stays off the
    /// walls. 180 paints everything inside.
    pub max_angle: f32,
    /// Raised (above 0: thick paint, mould) or sunk in (below 0: scratches, gouges); 0 = flat.
    pub bump: f32,
}

impl Default for Stain {
    fn default() -> Stain {
        Stain { shape: DecalShape::Stain, color: [0.3, 0.3, 0.2, 0.8], seed: 1.0, paint: false, shine: 0.0, max_angle: 180.0, bump: 0.0 }
    }
}

impl Stain {
    pub fn blood() -> Stain {
        Stain { shape: DecalShape::Splat, color: [0.22, 0.01, 0.01, 0.95], seed: 1.0, paint: true, shine: 0.35, ..Stain::default() }
    }
    pub fn mould() -> Stain {
        Stain { shape: DecalShape::Stain, color: [0.3, 0.33, 0.15, 0.9], seed: 1.0, paint: false, bump: 0.4, ..Stain::default() }
    }
    pub fn wet() -> Stain {
        Stain { shape: DecalShape::Blot, color: [0.55, 0.5, 0.4, 0.7], seed: 1.0, paint: false, shine: 0.9, max_angle: 60.0, bump: 0.0 }
    }
}

pub fn decals(w: &World) -> Vec<Decal> {
    w.query::<Stain>()
        .filter_map(|(e, s)| {
            let m = w.get::<GlobalTransform>(e)?.0;
            Some(Decal { transform: m, color: s.color, texture: None, shape: s.shape, seed: s.seed, paint: s.paint, shine: s.shine, max_angle: s.max_angle, bump: s.bump })
        })
        .collect()
}
