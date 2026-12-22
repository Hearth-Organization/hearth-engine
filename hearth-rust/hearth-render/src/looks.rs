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

/// Falling water, drawn as strands. Its mesh's uv: x is metres down the fall from its lip (negative along the stream
/// above it), y packs the strand and the place across it: y = f + 4 k, f from -1 to 1 across strand number k
/// (`falls_uv`). Each strand is drawn solid with torn edges and holes cut out of it; build several, a few metres
/// apart, for depth. Falls cast no shadow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Falls {
    /// How fast it falls (metres a second).
    pub speed: f32,
    /// How much white water (0 to 1).
    pub white: f32,
    /// How far it falls (metres): the white water thickens toward its foot.
    pub height: f32,
}

/// The uv.y of a fall's or lavafall's strand: `f` from -1 to 1 across strand number `k`.
pub fn falls_uv(f: f32, k: u32) -> f32 {
    f.clamp(-1.0, 1.0) + 4.0 * k as f32
}

impl Default for Falls {
    fn default() -> Self {
        Falls { speed: 6.0, white: 0.6, height: 60.0 }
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

    /// Molten rock pouring down a cliff in thick ropes (uv as `falls_material`'s, a strand a rope): lit hottest down
    /// each rope's middle, dark crust plates riding down and cracking, white-hot over the lip. `flow` is how fast it
    /// moves (metres a second), `heat` how much of it glows, `glow` its hottest orange; `height` how far it falls.
    pub fn lavafall_material(&mut self, lava: Lava, height: f32) -> Result<Material, String> {
        let shader = self.shared_shader(LAVAFALL_WGSL)?;
        Ok(Material { color: [lava.flow, lava.heat, height, 1.0], emissive: lava.glow, roughness: 0.8, shader: Some(shader), double_sided: true, no_shadow: true, ..Material::default() })
    }

    /// Where a fall lands: churning white water pushing outward (or, `lava`, a bright spreading pool), on a disc whose
    /// uv is x metres out from its middle and y metres round; `radius` the disc's.
    pub fn splash_material(&mut self, lava: Option<[f32; 3]>, radius: f32) -> Result<Material, String> {
        let shader = self.shared_shader(SPLASH_WGSL)?;
        Ok(Material { color: [if lava.is_some() { 1.0 } else { 0.0 }, radius, 0.0, if lava.is_some() { 0.98 } else { 1.0 }], emissive: lava.unwrap_or([0.0; 3]), roughness: 1.0, shader: Some(shader), double_sided: true, ..Material::default() })
    }

    /// A material for molten rock: slow-drifting dark crust plates, bright cracks, banded anime heat.
    pub fn lava_material(&mut self, lava: Lava) -> Result<Material, String> {
        let shader = self.shared_shader(LAVA_WGSL)?;
        Ok(Material { color: [lava.flow, lava.plate, lava.heat, 1.0], emissive: lava.glow, roughness: 0.9, shader: Some(shader), ..Material::default() })
    }

    /// A small stream running downhill, in the lake's clean tones with white flow lines and foam, for a ribbon whose uv
    /// is x metres along it (downstream) and y metres across from its middle; `deep` its deep water colour.
    pub fn stream_material(&mut self, deep: [f32; 3]) -> Result<Material, String> {
        let shader = self.shared_shader(STREAM_WGSL)?;
        Ok(Material { color: [deep[0], deep[1], deep[2], 0.9], roughness: 0.4, shader: Some(shader), double_sided: true, no_shadow: true, ..Material::default() })
    }

    /// Rock dark and wet with a waterfall's spray: for a thin layer laid just in front of the cliff beside and behind
    /// the fall (uv x metres across from its middle, y metres down from its lip), darkening the rock in streaks down
    /// the face, moss low down; `reach` how far out to either side (metres), `length` how far down.
    pub fn wet_rock_material(&mut self, reach: f32, length: f32) -> Result<Material, String> {
        let shader = self.shared_shader(WET_ROCK_WGSL)?;
        Ok(Material { color: [reach, length, 0.0, 0.9], roughness: 1.0, kind: crate::MaterialKind::Toon, ink: false, shader: Some(shader), double_sided: true, no_shadow: true, ..Material::default() })
    }

    /// A material for a waterfall's sheet: white streaks racing down a clear blue-green body (give it a see-through
    /// look by drawing it double-sided; it writes its own alpha).
    pub fn falls_material(&mut self, falls: Falls) -> Result<Material, String> {
        let shader = self.shared_shader(FALLS_WGSL)?;
        Ok(Material { color: [falls.speed, falls.white, falls.height, 1.0], roughness: 1.0, shader: Some(shader), double_sided: true, no_shadow: true, ..Material::default() })
    }

    /// Real falling water (`hearth_game::flow::Fall::mesh`): torn licks of water in flat anime tones; `deep` its colour
    /// in the shade.
    pub fn flow_material(&mut self, deep: [f32; 3]) -> Result<Material, String> {
        let shader = self.shared_shader(FLOW_WGSL)?;
        Ok(Material { color: [deep[0], deep[1], deep[2], 1.0], roughness: 1.0, shader: Some(shader), double_sided: true, no_shadow: true, ..Material::default() })
    }
}

const FLOW_WGSL: &str = include_str!("flow.wgsl");
const LAVAFALL_WGSL: &str = include_str!("lavafall.wgsl");
const SPLASH_WGSL: &str = include_str!("splash.wgsl");
const WET_ROCK_WGSL: &str = include_str!("wet_rock.wgsl");
const STREAM_WGSL: &str = include_str!("stream.wgsl");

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
