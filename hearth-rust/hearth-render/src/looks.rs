//! Shared looks for things every game draws: molten rock and falling water. Each is a material shader (WGSL that
//! changes the surface before it's lit) made once per renderer; a game asks for a material and puts it on its own mesh.
//! Lit, shadowed and fogged like everything else, outdoors and underground alike.

use crate::{Material, MaterialShaderId, Renderer};

/// Molten rock's WGSL (`fn hearth_surface`).
pub const LAVA_WGSL: &str = include_str!("lava.wgsl");
/// Falling water's WGSL (`fn hearth_surface`).
pub const FALLS_WGSL: &str = include_str!("falls.wgsl");

/// Molten rock. Its mesh's uv is in metres, uv.x running downstream (a lake: its world x and y, and no flow).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lava {
    /// The glow at its hottest (linear, bright: 9, 2.6, 0.5 is a hot orange).
    pub glow: [f32; 3],
    /// How fast it flows along uv.x (metres a second): 0 a lake that only churns, 0.3 a slow river, 2 or more a fall.
    pub flow: f32,
    /// How big a crust plate is (metres).
    pub plate: f32,
    /// How hot it is overall: 0 mostly dark crust with thin cracks, 1 mostly molten.
    pub heat: f32,
}

impl Default for Lava {
    fn default() -> Self {
        Lava { glow: [9.0, 2.6, 0.5], flow: 0.0, plate: 1.6, heat: 0.35 }
    }
}

/// Falling water. Its mesh's uv is in metres, uv.x running down the fall from its lip, uv.y across it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Falls {
    /// How fast it falls (metres a second).
    pub speed: f32,
    /// How much white water (0 to 1).
    pub white: f32,
    /// How solid the sheet is (0 see-through, 1 solid).
    pub solid: f32,
}

impl Default for Falls {
    fn default() -> Self {
        Falls { speed: 6.0, white: 0.6, solid: 0.6 }
    }
}

impl Renderer {
    /// The material shader made from `code`, made the first time it's asked for.
    fn shared_shader(&mut self, code: &str) -> Result<MaterialShaderId, String> {
        if let Some((id, _)) = self.kept.material_shaders.iter().find(|(_, c)| c.as_str() == code) {
            return Ok(MaterialShaderId(*id));
        }
        self.add_material_shader(code)
    }

    /// A shader for ground lit by molten rock beside it: the material's emissive (its colour times its emissive
    /// picture, the heat) lights the ground's own colour, as the lava's light would, instead of laying a flat wash
    /// over it, so the rock's detail still shows in the glow.
    pub fn heat_glow_shader(&mut self) -> Result<MaterialShaderId, String> {
        self.shared_shader(HEAT_GLOW_WGSL)
    }

    /// Molten rock pouring down a cliff (uv as `falls_material`'s: metres down the fall and across it): hot streaks
    /// racing down with dark strands of crust among them, brightest where it tips over the lip. `flow` is how fast
    /// it falls (metres a second), `heat` how much of it glows; `glow` its brightest colour.
    pub fn lavafall_material(&mut self, lava: Lava) -> Result<Material, String> {
        let shader = self.shared_shader(LAVAFALL_WGSL)?;
        Ok(Material { color: [lava.flow, lava.heat, 0.0, 1.0], emissive: lava.glow, roughness: 0.8, shader: Some(shader), double_sided: true, ..Material::default() })
    }

    /// A material for molten rock: slow-drifting dark crust plates, bright cracks, banded anime heat.
    pub fn lava_material(&mut self, lava: Lava) -> Result<Material, String> {
        let shader = self.shared_shader(LAVA_WGSL)?;
        Ok(Material { color: [lava.flow, lava.plate, lava.heat, 1.0], emissive: lava.glow, roughness: 0.9, shader: Some(shader), ..Material::default() })
    }

    /// A material for a waterfall's sheet: white streaks racing down a clear blue-green body (give it a see-through
    /// look by drawing it double-sided; it writes its own alpha).
    pub fn falls_material(&mut self, falls: Falls) -> Result<Material, String> {
        let shader = self.shared_shader(FALLS_WGSL)?;
        Ok(Material { color: [falls.speed, falls.white, falls.solid, 1.0], roughness: 0.3, shader: Some(shader), double_sided: true, ..Material::default() })
    }
}

const LAVAFALL_WGSL: &str = include_str!("lavafall.wgsl");

const HEAT_GLOW_WGSL: &str = r#"
fn hearth_surface(s: Surface) -> Surface {
    var o = s;
    let heat = o.emissive;
    // lit by the heat: the ground's colour, a touch of the bare glow where it's hottest
    // (dark rock gets a little of the bare glow too, or it would stay black beside the brightest lava)
    o.emissive = heat * (o.albedo * 2.4 + vec3<f32>(0.14)) + heat * heat * 0.25;
    // and a rim of the glow along edges seen side-on (a bank's crest against the lava beyond it), as anime lights
    // an outline from behind
    let v = normalize(frame.camera.xyz - o.world);
    let rim = pow(1.0 - clamp(abs(dot(normalize(o.normal), v)), 0.0, 1.0), 6.0);
    o.emissive += heat * smoothstep(0.15, 0.45, length(heat)) * rim * 0.6;
    return o;
}
"#;
