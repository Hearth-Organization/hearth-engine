//! Atom in Rust: Hearth Engine's renderer, on wgpu (Vulkan on Linux, any graphics card, or Mesa's software
//! driver when there's none, which is how GitHub renders the test pictures).
//!
//! What it draws today: meshes with physically based materials (colour, metal, roughness, glow, a colour texture
//! with mipmaps), a sun with soft shadows, up to 16 point lights, a sky that lights the scene and shows in
//! reflections, depth and ACES tone mapping, into an image. Next: normal maps, the Nanite-style detail from
//! hearth-detail, a window, then the rest of what Atom does.

pub mod shapes;
mod ao;
pub mod atmosphere;
pub mod clusters;
pub mod probes;
pub mod afr;
mod decals;
mod detail_gpu;
pub mod gpu_times;
pub mod compute;
pub mod gpu_particles;
pub mod instancing;
pub mod crowd;
pub mod many_lights;
pub mod gi;
pub mod accum;
pub mod fog;
pub mod clipmap;
mod particles;
mod post;
pub mod rt;
mod ssr;
pub mod water;
pub mod looks;
pub mod vt;
pub use compute::{ComputeId, ComputeRun};
pub use gpu_particles::{GpuCollide, GpuEmitter};
pub use instancing::{Instanced, InstancesId};
pub use crowd::{of_person, BakedAnimId, BakedClip, BakedFrames, CrowdDraw};
pub use many_lights::LampShadows;
pub use gi::GiVolume;
pub use accum::MovieLens;
pub use fog::{FogQuality, FogVolume, VolumetricFog};
pub use clipmap::SunClipmap;
pub use post::{halton_jitter, halton_jitter_n, Post, Upscale};
pub use water::{Ocean, Water};

use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3, Vec4};
use wgpu::util::DeviceExt;

/// Lamps lit at once (the nearest to the camera: `hearth-game`'s extract sorts them). Noclip Protocol's Level 0 has
/// hundreds of ceiling lights in the chunks round the player; 64 covers the ones that light what's in view.
pub const MAX_LIGHTS: usize = 64;
const COLOR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
/// How an interface reads the picture: its bytes as they are (egui turns them linear itself).
const INTERFACE: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const HDR: wgpu::TextureFormat = post::HDR;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// How far each pixel moved since last frame (screen fractions): per-object motion blur.
const VELOCITY: wgpu::TextureFormat = wgpu::TextureFormat::Rg16Float;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}

/// How often (frames) the far sun shadow is drawn again when its view hasn't changed: for things moving across it.
const SUN_FAR_EVERY: u32 = 8;

/// When the frame began, its parts' processor times so far, and the last whole frame's.
type CpuMarks = (Option<std::time::Instant>, Vec<(&'static str, f32)>, Vec<(&'static str, f32)>);

/// Draw calls sent since the last frame began (every renderer in the process: there's one).
static DRAW_CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[derive(Clone, Debug, Default)]
pub struct MeshData {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    /// For skinned (animated) meshes: up to four bones per vertex (indices into the joint list) and how much each
    /// moves it. Empty for meshes that don't bend.
    pub joints: Vec<[u8; 4]>,
    pub weights: Vec<[f32; 4]>,
}

/// How a picture takes a new colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DyeHow {
    /// Its light and dark on the new colour (hair, eyes).
    Tint = 1,
    /// Moved by how far the new colour is from its own (skin: blush and warm shading stay).
    Ratio = 2,
    /// Like `Tint`, but white linen, gold thread and leather stay as they are.
    Cloth = 3,
    /// A far figure's (`hearth-game::figure`): each dot's alpha says which of the person's colours it takes.
    Figure = 4,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DyeTo {
    /// This colour (linear).
    Color([f32; 3]),
    /// This one of each person's own (`BakedFrames::colors`, `crowd::of_person`); worn by nobody in particular, the
    /// picture's own colour.
    Person(u8),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dye {
    pub how: DyeHow,
    /// The picture's own colour (linear): what becomes the new one.
    pub from: [f32; 3],
    pub to: DyeTo,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    /// Linear colour and alpha.
    pub color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub emissive: [f32; 3],
    /// A colour texture (multiplied by `color`).
    pub texture: Option<TextureId>,
    /// Bumps and dents (a normal map, added with `add_data_texture(.., DataKind::Normal)`).
    pub normal_map: Option<TextureId>,
    /// How rough (green) and how metal (blue), multiplied by `roughness` and `metallic` (glTF's layout; add it
    /// with `DataKind::Linear`).
    pub metal_rough_map: Option<TextureId>,
    /// Where it glows (multiplied by `emissive`; a colour texture).
    pub emissive_map: Option<TextureId>,
    /// The rough-and-metal map's red holds ambient occlusion (glTF's packed occlusion-rough-metal pictures):
    /// creases and corners darkened in the light from all round.
    pub occlusion_in_red: bool,
    /// Pictures laid on in the world's metres (one repeat every this many metres, along whichever way the surface
    /// faces), so walls of any size show the same pattern; 0 uses the model's own picture coordinates.
    pub uv_scale: f32,
    /// How deep the bumps look (the normal map's strength: 0 flat, 1 as drawn, 2 twice as deep).
    pub normal_strength: f32,
    /// Wear: old paper or paint turned yellow (0 to 1), and damp patches (0 to 1 of the surface, darker and less
    /// rough), placed by the world position so neighbouring walls continue.
    pub yellowing: f32,
    pub damp: f32,
    /// Paler where stains (the scene's decals) are, as paper faded round a mark.
    pub fade_under_stains: bool,
    /// Damp patches only this high up from the floor (metres; 0: anywhere), and how soft their edges are (0 to 1).
    pub damp_height: f32,
    pub damp_softness: f32,
    /// Under cover (indoors, under a roof): the scene's weather doesn't reach it.
    pub sheltered: bool,
    /// Casts no shadow (grass, small ground cover): left out of the sun's and the lamps' shadow views. A field of
    /// grass cards threw a ragged, saw-toothed shadow edge a long way in a low sun.
    pub no_shadow: bool,
    /// Close-up depth (Iron Horizon's ballast, cobbles, rock): a height map (white high) the surface is traced into,
    /// so stones stand up and hide what's behind them as you move; `height_scale` metres deep. Fades out by 20 m.
    pub height_map: Option<TextureId>,
    pub height_scale: f32,
    /// Blends into the scene's ground (`Scene::ground`) over this many metres up from it: a rock or a tree trunk
    /// that looks grown out of the terrain, not set on it (0: no blend).
    pub ground_blend: f32,
    /// Sways in the scene's wind (grass, crops, branches): how far a point 1 m up bends for 1 m/s of wind (0.02 is
    /// grass in a breeze); the higher up, the more, measured from the object's own place (make the mesh's origin its foot).
    pub sway: f32,
    /// The material's own shader (`Renderer::add_material_shader`): a game's WGSL that changes the surface.
    pub shader: Option<MaterialShaderId>,
    /// Atom's material types: standard, enhanced (a clear coat over it), skin (light soaking in and coming out
    /// reddened round the shadow's edge), eye (a wet clear cornea over the iris, a dark ring at its edge), hair
    /// (Kajiya-Kay: the shine runs along strands; the mesh's normals are the strands' direction), glass (thin and
    /// clear: mostly reflection at a glance, see-through face on; give it some see-through alpha).
    pub kind: MaterialKind,
    /// The clear coat's strength (enhanced and eye: 0 none, 1 a glossy varnish; skin: its oil's shine, and above 0 it's
    /// drawn as living skin, the red of its rough-metal picture then being how thin it is (1 an ear, 0 a forehead) and
    /// the blue how strong its finest grain is, with `height_scale` the metres of skin its pictures cover;
    /// glass: its shine shown in full however clear it is).
    pub clear_coat: f32,
    /// Skin: the colour light comes out as after soaking in (linear), and an occlusion picture of its own (red
    /// channel: how open each point is to light from all round).
    pub scatter: [f32; 3],
    pub occlusion_map: Option<TextureId>,
    /// Its colour from the renderer's virtual texture (`Renderer::set_virtual_texture`: a huge ground picture
    /// streamed in pages), by where it is on the ground, instead of its own picture.
    pub virtual_texture: bool,
    /// The height map really moves the surface (a finer copy of the mesh, pushed in by `height_scale` metres where
    /// the map is low) within `FINE_DISTANCE` of the camera, instead of only looking deep (parallax).
    pub displace: bool,
    /// Cut out where the colour's alpha (the picture's times `color`'s) is under this (leaves, needles, grass cards,
    /// fences): the rest is drawn solid and casts its own shadow. 0: off.
    pub alpha_cutoff: f32,
    /// Both sides drawn (leaves, needles and grass cards, thin sheets): seen from behind it's lit as its back.
    pub double_sided: bool,
    /// Toon materials: drawn with the scene's ink lines (`Post::ink`). Anime draws lines on characters and props,
    /// not on the painted background (ground, hills, trees, sky): turn it off for those.
    pub ink: bool,
    /// Lies flat on another surface (a street's paving over the ground): drawn as if this much of its distance nearer
    /// (0.0015: 1.8 inches at 100 feet), so the one beneath never shows through in flickering patches far off, where the
    /// card can't tell an inch apart. 0: where it is.
    pub lies_on: f32,
    /// Toon materials: painted detail for blurry pictures (a model made from one picture, its texture stretched over
    /// a whole building): the picture sharpened where it's seen up close, and fine painted grain laid on in the
    /// world's metres by what the colour is (plaster, timber, roof tiles), so walls stay crisp near the camera
    /// (0 off, 1 full).
    pub painted_detail: f32,
    /// (Toon materials use `clear_coat` as anime hair's shine band: 0 none, 1 the usual ring across the hair.)
    /// Toon materials: the colour the shadow side is painted (times the colour picture), as VRM models (VRoid
    /// Studio) give it; none: the scene's own cool shadow tone.
    pub shade: Option<[f32; 3]>,
    /// Cloth, strands and skin: how much light comes through from behind (0 none, 1 thin linen, lace, fine hair).
    /// Toon with a `shade`: above 0 it's anime skin (a warm soft-edged shadow, a gentle roundness and sheen).
    pub through: f32,
    /// Its picture worn in another colour, its light and dark kept.
    pub dye: Option<Dye>,
}

/// A material shader (`Renderer::add_material_shader`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MaterialShaderId(u32);

/// The vertex layouts every surface pipeline uses (the same as the built-in ones): vertices, bones, copies.
fn vertex_layouts() -> [Option<wgpu::VertexBufferLayout<'static>>; 3] {
    const VERTEX: [wgpu::VertexAttribute; 3] = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2];
    const SKIN: [wgpu::VertexAttribute; 2] = wgpu::vertex_attr_array![3 => Uint8x4, 4 => Unorm8x4];
    const PLACE: [wgpu::VertexAttribute; 4] = wgpu::vertex_attr_array![5 => Float32x4, 6 => Float32x4, 7 => Float32x4, 8 => Float32x4];
    [
        Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Vertex>() as wgpu::BufferAddress, step_mode: wgpu::VertexStepMode::Vertex, attributes: &VERTEX }),
        Some(wgpu::VertexBufferLayout { array_stride: 8, step_mode: wgpu::VertexStepMode::Vertex, attributes: &SKIN }),
        Some(wgpu::VertexBufferLayout { array_stride: 64, step_mode: wgpu::VertexStepMode::Instance, attributes: &PLACE }),
    ]
}

/// The built-in surface shader with a material's own `hearth_surface` in place of the plain one.
pub fn material_shader_source(code: &str) -> Result<String, String> {
    let base = include_str!("shader.wgsl");
    let (a, b) = (base.find("// HEARTH_SURFACE_BEGIN"), base.find("// HEARTH_SURFACE_END"));
    let (Some(a), Some(b)) = (a, b) else { return Err("the built-in shader has lost its place for material shaders".into()) };
    if !code.contains("fn hearth_surface") {
        return Err("a material shader needs `fn hearth_surface(s: Surface) -> Surface`".into());
    }
    Ok(format!("{}{}\n{}", &base[..a], code, &base[b..]))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MaterialKind {
    #[default]
    Standard,
    Enhanced,
    Skin,
    Eye,
    Hair,
    Glass,
    /// Anime cel shading: flat tones with a hard shadow edge, a rim of light and a sharp highlight (pair it with the
    /// scene's `Post::ink` and `Post::flat_tone` for the drawn look).
    Toon,
    /// Cloth and leather goods: threads run along the picture coordinates' v. `clear_coat` is how silky it is (0
    /// cotton and wool, 1 satin: the shine stretched across the threads), `scatter` its fuzz's colour (black: none),
    /// `through` how much light comes through it from behind.
    Cloth,
    /// Strands of hair or fur, as thin ribbons (`clear_coat` 1: uv.x the strand's own number after the point and how
    /// deep it lies before it, 0 to 15; uv.y along it; `color` at the root, `scatter` at the tip) or as cards with a
    /// picture (`clear_coat` 0; v along the hair). The mesh's normals are the way the head of hair faces.
    Strands,
}

impl MaterialKind {
    pub const ALL: [MaterialKind; 9] = [MaterialKind::Standard, MaterialKind::Enhanced, MaterialKind::Skin, MaterialKind::Eye, MaterialKind::Hair, MaterialKind::Glass, MaterialKind::Toon, MaterialKind::Cloth, MaterialKind::Strands];
    pub fn name(self) -> &'static str {
        match self {
            MaterialKind::Standard => "standard",
            MaterialKind::Enhanced => "enhanced",
            MaterialKind::Skin => "skin",
            MaterialKind::Eye => "eye",
            MaterialKind::Hair => "hair",
            MaterialKind::Glass => "glass",
            MaterialKind::Toon => "toon",
            MaterialKind::Cloth => "cloth",
            MaterialKind::Strands => "strands",
        }
    }
    pub fn from_name(n: &str) -> MaterialKind {
        MaterialKind::ALL.into_iter().find(|k| k.name() == n).unwrap_or_default()
    }
}

impl Default for Material {
    fn default() -> Material {
        Material { color: [0.8, 0.8, 0.8, 1.0], metallic: 0.0, roughness: 0.5, emissive: [0.0; 3], texture: None, normal_map: None, metal_rough_map: None, emissive_map: None, occlusion_in_red: false, uv_scale: 0.0, normal_strength: 1.0, yellowing: 0.0, damp: 0.0, fade_under_stains: false, damp_height: 0.0, damp_softness: 0.12, sheltered: false, no_shadow: false, height_map: None, height_scale: 0.05, ground_blend: 0.0, sway: 0.0, shader: None, kind: MaterialKind::Standard, clear_coat: 0.0, scatter: [0.9, 0.3, 0.2], occlusion_map: None, virtual_texture: false, displace: false, alpha_cutoff: 0.0, double_sided: false, ink: true, lies_on: 0.0, painted_detail: 0.0, shade: None, through: 0.0, dye: None }
    }
}

/// Stains the shader knows about (for `Material::fade_under_stains`): the first ones in the scene's decals.
pub const MAX_STAIN_SPOTS: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextureId(u32);

impl TextureId {
    /// A stand-in for one that isn't on the graphics card yet (something made on another thread, given its real ids after).
    pub fn stand_in(k: u32) -> TextureId {
        TextureId(0xF000_0000 | k)
    }

    /// Which stand-in this is, if it's one.
    pub fn stands_in(self) -> Option<u32> {
        (self.0 >= 0xF000_0000).then_some(self.0 & 0x0FFF_FFFF)
    }
}

/// The sky: colours straight up, at the horizon and below, or (with `physical`) the real thing worked out from
/// where the sun is. It lights the scene and shows in reflections.
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct Sky {
    pub zenith: [f32; 3],
    pub horizon: [f32; 3],
    pub ground: [f32; 3],
    /// Work the sky out from the sun (blue by day, orange at sunset, dark at night); the colours above are then
    /// only the ground's.
    #[serde(default)]
    pub physical: bool,
    /// How bright the stars are when the sun is down (0 = none).
    #[serde(default)]
    pub stars: f32,
    /// How much of the physical sky is covered by cloud (0 = clear, 1 = overcast); they drift with time.
    #[serde(default)]
    pub clouds: f32,
    /// How bright the moon is (0 = none). It rises opposite the sun.
    #[serde(default)]
    pub moon: f32,
}

/// Fog that's thickest low down and thins with height (O3DE's height fog): mist in a valley, a flooded basement's
/// haze. Distant things fade into its colour.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Fog {
    /// Linear colour.
    pub color: [f32; 3],
    /// How thick it is at `base_height` (0.01 light, 0.05 thick, 0.2 can't see far).
    pub density: f32,
    /// How fast it thins going up (0 = the same at every height).
    pub height_falloff: f32,
    pub base_height: f32,
    /// The most it can hide (1 = everything far enough away).
    pub max: f32,
    /// Sunlight glowing through it when looking toward the sun.
    pub sun_glow: f32,
}

impl Default for Fog {
    fn default() -> Fog {
        Fog { color: [0.6, 0.65, 0.7], density: 0.03, height_falloff: 0.2, base_height: 0.0, max: 1.0, sun_glow: 0.5 }
    }
}

impl Default for Sky {
    fn default() -> Sky {
        Sky { zenith: [0.15, 0.3, 0.7], horizon: [0.7, 0.75, 0.8], ground: [0.15, 0.13, 0.12], physical: false, stars: 0.0, clouds: 0.0, moon: 0.0 }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub eye: Vec3,
    pub target: Vec3,
    pub up: Vec3,
    /// Vertical field of view, in degrees.
    pub fov: f32,
    pub near: f32,
    pub far: f32,
}

impl Default for Camera {
    fn default() -> Camera {
        Camera { eye: Vec3::new(0.0, -4.0, 1.5), target: Vec3::ZERO, up: Vec3::Z, fov: 60.0, near: 0.05, far: 500.0 }
    }
}

impl Camera {
    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        // wgpu's clip space is DirectX-style (depth 0 to 1, Y up).
        glam::camera::rh::proj::directx::perspective(self.fov.to_radians(), aspect, self.near, self.far) * glam::camera::rh::view::look_at_mat4(self.eye, self.target, self.up)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Sun {
    /// The way the light travels (down and across).
    pub direction: Vec3,
    pub color: [f32; 3],
    pub intensity: f32,
}

/// God rays: beams of sunlight in the air, through windows, gaps and trees. Real light shafts: every pixel steps
/// through the air toward the camera and checks the sun's shadow at each step, so they work with the sun
/// off-screen too. Needs `shadows` on (without them the air is evenly hazy).
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct GodRays {
    /// How thick the air is (dust, mist): 0.02 is clear, 0.1 hazy, 0.3 foggy.
    pub density: f32,
    /// How bright the beams are.
    pub strength: f32,
    /// Steps through the air for each pixel: more is smoother and slower (16 for handhelds, 32 normally, 64 best).
    pub steps: u32,
    /// How much brighter the beams are when looking toward the sun (0 = the same all round, 0.8 = much brighter).
    pub toward_sun: f32,
    /// The farthest the beams reach (metres).
    pub distance: f32,
}

impl Default for GodRays {
    fn default() -> GodRays {
        GodRays { density: 0.06, strength: 1.0, steps: 32, toward_sun: 0.5, distance: 120.0 }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PointLight {
    pub position: Vec3,
    pub color: [f32; 3],
    pub intensity: f32,
    pub range: f32,
    /// A spot light (a torch, a ceiling spot): only shines in a cone. None shines all round.
    pub spot: Option<Spot>,
    /// An all-round lamp casts shadows (spots always do). Costs six views of the scene, so only the first
    /// POINT_SHADOWS of these get them.
    pub shadows: bool,
    /// The glowing part's size (metres across; 0 = a point): a ball of light, whose shine on smooth things is a
    /// soft patch the size of the lamp instead of a pin-prick (an area light).
    pub size: f32,
    /// A long light (a fluorescent tube): half its length, as the way it lies (0 = not long). With `across` too, a
    /// flat panel (a ceiling panel, a window's glow) whose sides are these two halves; it shines from the side
    /// `across` × `along` points to (its -Z when made from a lamp entity). Not for spots.
    pub along: Vec3,
    pub across: Vec3,
}

/// A light's cone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    /// The way it points.
    pub direction: Vec3,
    /// Full brightness inside this angle from the middle (degrees)...
    pub inner: f32,
    /// ...fading out to nothing at this one.
    pub outer: f32,
}

/// What a data texture holds (not colours: kept exactly, not as sRGB).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataKind {
    /// A normal map (bumps): kept the right length at every size.
    Normal,
    /// Anything else (rough and metal maps, masks).
    Linear,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MeshId(u32);

impl MeshId {
    /// A stand-in for one that isn't on the graphics card yet (something made on another thread, given its real ids after).
    pub fn stand_in(k: u32) -> MeshId {
        MeshId(0xF000_0000 | k)
    }

    /// Which stand-in this is, if it's one.
    pub fn stands_in(self) -> Option<u32> {
        (self.0 >= 0xF000_0000).then_some(self.0 & 0x0FFF_FFFF)
    }
}

#[derive(Clone, Debug)]
pub struct Object {
    pub mesh: MeshId,
    pub transform: Mat4,
    pub material: Material,
}

/// A model with Nanite-style detail (hearth-detail), placed in the scene.
#[derive(Clone, Debug)]
pub struct DetailObject {
    pub detail: DetailId,
    pub transform: Mat4,
    pub material: Material,
    /// How many pixels a simplification may move the shape on screen (1 is hard to see).
    pub max_pixels: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DetailId(u32);

#[derive(Clone, Debug)]
pub struct Scene {
    pub camera: Camera,
    pub sun: Option<Sun>,
    pub ambient: [f32; 3],
    pub lights: Vec<PointLight>,
    pub objects: Vec<Object>,
    pub details: Vec<DetailObject>,
    /// Linear background colour.
    pub clear: [f32; 4],
    pub exposure: f32,
    /// Drawn behind everything and used for light and reflections (instead of `ambient`).
    pub sky: Option<Sky>,
    /// The sun casts shadows.
    pub shadows: bool,
    /// Beams of sunlight in the air (off when `None`).
    pub god_rays: Option<GodRays>,
    /// Bloom, colour grading, vignette, grain.
    pub post: Post,
    /// Animated (skinned) models.
    pub skinned: Vec<SkinnedObject>,
    /// Use ray tracing where the graphics card has it (sharp sun shadows through the real triangles).
    pub ray_tracing: bool,
    /// Particles (the game simulates them).
    pub particles: Vec<ParticleBatch>,
    /// Debug lines (physics shapes, paths): seen through walls when `on_top`.
    pub lines: Vec<Line>,
    /// Stains, splats and marks painted onto surfaces.
    pub decals: Vec<Decal>,
    /// Height fog (off when `None`).
    pub fog: Option<Fog>,
    /// Solid things drawn as their triangles' edges (the editor's Wireframe; cards that can't draw them as usual).
    pub wireframe: bool,
    /// Seconds the game has run (clouds drift with it).
    pub time: f32,
    /// A second, sharper sun shadow close to the camera in big places (cascaded shadows); the whole place keeps
    /// the first.
    pub shadow_cascades: bool,
    /// Particles simulated on the graphics card (spray, mist, steam, smoke, sparks: thousands each), kept there
    /// between frames by each emitter's id.
    pub gpu_particles: Vec<GpuEmitter>,
    /// The wind (metres a second): it carries GPU particles (each emitter says how much).
    pub wind: Vec3,
    /// The game's compute shaders to run this frame, in order, before anything is drawn (their results are
    /// textures the materials use: waves, ruts). See `Renderer::add_compute`.
    pub compute: Vec<ComputeRun>,
    /// Water surfaces: the bottom seen through them, reflections, caustics, foam.
    pub water: Vec<Water>,
    /// The ground (a terrain): its colour and heights over an area, for things that blend into it
    /// (`Material::ground_blend`).
    pub ground: Option<Ground>,
    /// Meshes drawn at every place in a set of copies (trees, grass, rocks by the million), only the ones in view.
    pub instanced: Vec<Instanced>,
    /// People and animals by the hundred, their places new every frame (`crowd::Crowds`).
    pub crowds: crowd::Crowds,
    /// The weather on every material out in it (rain making things wet and puddles, snow lying on what faces up,
    /// dirt): Iron Horizon's weather drives it; a `sheltered` material keeps out of it.
    pub weather: Weather,
    /// Where (0, 0, 0) is in the whole world (a huge world's floating origin): when it moves, GPU particles move
    /// back with everything else.
    pub origin: glam::DVec3,
    /// Reflection and light probes (probes.rs): what's round them reflected and lighting what's inside their reach.
    pub probes: Vec<probes::Probe>,
    /// Shadows for many lamps (many_lights.rs): past the first 4 spots and 2 lamps, the lamps that matter most
    /// share an atlas of small shadow views, a few drawn again a frame. Off: only those first few.
    pub lamp_shadows: LampShadows,
    /// Light from all round worked out in the world (gi.rs): a grid of light probes round the camera, a few
    /// photographed again a frame (indoors lit by the room, not the sky; colour off walls; off screen too).
    pub gi: GiVolume,
    /// Volumetric fog (fog.rs): the height fog and the fog volumes worked out in a grid in front of the camera, lit
    /// by the sun through its shadow and by the lamps (beams, glowing lamps in the mist). Off: height fog and god
    /// rays as before.
    pub volumetric: VolumetricFog,
    /// Boxes of mist (a pit, steam over a yard), seen with `volumetric` on (the first MAX_FOG_VOLUMES).
    pub fog_volumes: Vec<FogVolume>,
    /// The sun's shadow as rings of maps round the camera (clipmap.rs), sharp close up and reaching far in big worlds;
    /// Off: the whole-place map with the near (and middle) cascades.
    pub sun_clipmap: SunClipmap,
}

/// The ground under everything (a terrain): its colour and its heights over an area of the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    /// Its colour, seen from above, over the area.
    pub color: TextureId,
    /// Its heights over the area (red: 0 the lowest, 1 the highest), a data texture; none: flat at the lowest.
    pub height: Option<TextureId>,
    /// The area: its corner (lowest x and y) and size (metres).
    pub min: [f32; 2],
    pub size: [f32; 2],
    /// The lowest and highest heights (metres).
    pub heights: [f32; 2],
}

/// Weather on every material out in it (each 0 to 1).
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Weather {
    /// Rain: darker, shinier surfaces.
    pub wetness: f32,
    /// Puddles on flat ground (how much of it, once wet).
    pub puddles: f32,
    /// Snow lying on whatever faces up.
    pub snow: f32,
    /// Dirt and mud splashed on, in patches.
    pub dirt: f32,
}

/// A decal: the unit box placed by `transform` paints the surfaces inside it (projected along the box's -Z).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Decal {
    pub transform: Mat4,
    /// Linear colour and how strong.
    pub color: [f32; 4],
    /// A picture, or (none) a shape worked out from `shape` and `seed`.
    pub texture: Option<TextureId>,
    pub shape: DecalShape,
    /// Changes the shape's pattern.
    pub seed: f32,
    /// Cover what's there (blood, paint) instead of tinting it (dirt, mould, water marks).
    pub paint: bool,
    /// Makes what it covers shine like a wet floor (0 = as it was, 1 = a puddle's mirror), in the reflections.
    pub shine: f32,
    /// Skips surfaces turned more than this many degrees away from facing back up its box (its +Z): a floor
    /// stain doesn't run up the walls. 180 paints everything in the box.
    pub max_angle: f32,
    /// Changes the surface's bumps where it paints: raised (above 0: thick paint, mould) or sunk in (below 0:
    /// scratches, gouges), lit by the sun from its side. 0 = flat, as before.
    pub bump: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum DecalShape {
    Blot,
    Splat,
    Stain,
}

/// A straight debug line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub a: Vec3,
    pub b: Vec3,
    /// Linear colour and alpha.
    pub color: [f32; 4],
    /// Drawn over everything (seen through walls); otherwise hidden behind things.
    pub on_top: bool,
}

/// One particle this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Particle {
    pub position: Vec3,
    /// Across, in metres.
    pub size: f32,
    /// Linear colour (brighter than 1 glows) and how see-through.
    pub color: [f32; 4],
    /// Turn, in radians.
    pub rotation: f32,
}

/// Particles drawn the same way.
#[derive(Clone, Debug, Default)]
pub struct ParticleBatch {
    pub particles: Vec<Particle>,
    /// A picture for each particle (smoke puffs, sparks); none draws soft round dots.
    pub texture: Option<TextureId>,
    /// Added to what's behind (sparks, fire, magic) instead of covering it (smoke, dust, blood).
    pub glow: bool,
}

/// A skinned mesh and its bones this frame: for each bone, from the mesh's resting shape to where it is now, in the
/// mesh's own space (the bone's place, times its inverse bind matrix, seen from the mesh).
#[derive(Clone, Debug)]
pub struct SkinnedObject {
    pub object: Object,
    pub bones: Vec<Mat4>,
}

impl Default for Scene {
    fn default() -> Scene {
        Scene { camera: Camera::default(), sun: None, ambient: [0.03; 3], lights: Vec::new(), objects: Vec::new(), details: Vec::new(), clear: [0.0, 0.0, 0.0, 1.0], exposure: 1.0, sky: None, shadows: true, god_rays: None, post: Post::default(), skinned: Vec::new(), ray_tracing: true, particles: Vec::new(), lines: Vec::new(), decals: Vec::new(), fog: None, time: 0.0, shadow_cascades: true, wireframe: false, gpu_particles: Vec::new(), wind: Vec3::ZERO, compute: Vec::new(), water: Vec::new(), ground: None, instanced: Vec::new(), crowds: Default::default(), weather: Weather::default(), origin: glam::DVec3::ZERO, probes: Vec::new(), lamp_shadows: LampShadows::Off, gi: GiVolume::Off, volumetric: VolumetricFog::default(), fog_volumes: Vec::new(), sun_clipmap: SunClipmap::Off }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuLight {
    pos_range: [f32; 4],
    color: [f32; 4],
    /// The way a spot points, and the cosine of its outer angle.
    spot: [f32; 4],
    /// The cosine of its inner angle, and 1 when it's a spot.
    spot_more: [f32; 4],
    /// A tube's or panel's half sides, and its kind (along.w: 1 a tube, 2 a panel).
    along: [f32; 4],
    across: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuFrame {
    view_proj: [[f32; 4]; 4],
    inv_view_proj: [[f32; 4]; 4],
    light_view_proj: [[f32; 4]; 4],
    camera: [f32; 4],
    sun_dir: [f32; 4],
    sun_color: [f32; 4],
    ambient: [f32; 4],
    counts: [f32; 4],
    sky_zenith: [f32; 4],
    sky_horizon: [f32; 4],
    sky_ground: [f32; 4],
    shadow: [f32; 4],
    rays: [f32; 4],
    rays_more: [f32; 4],
    fog: [f32; 4],
    fog_color: [f32; 4],
    sky_more: [f32; 4],
    sun_near_view_proj: [[f32; 4]; 4],
    /// The near sun shadow: on, its bias, how far from the camera it's used.
    cascade: [f32; 4],
    spot_view_proj: [[[f32; 4]; 4]; SPOT_SHADOWS],
    point_view_proj: [[[f32; 4]; 4]; POINT_SHADOWS * 6],
    lights: [GpuLight; MAX_LIGHTS],
    /// Where the stains are (centre and reach), and how many.
    stains: [[f32; 4]; MAX_STAIN_SPOTS],
    stain_count: [f32; 4],
    /// Wetness, snow, dirt, puddles.
    weather: [f32; 4],
    /// The wind (m/s) and the time (s), for swaying.
    wind: [f32; 4],
    /// Clustered lamps (clusters.rs): the camera's forward and the first slice's depth; the last slice's depth, the
    /// picture's width and height, and whether there are any.
    cluster: [f32; 4],
    cluster_more: [f32; 4],
    /// Drawing the mirror view for planar water reflections: on, the water's height (what's below it isn't drawn).
    mirror: [f32; 4],
    /// The probes photographed so far: where each is and its reach; how many, and their smallest size's level.
    probes: [[f32; 4]; probes::MAX_PROBES],
    probe_count: [f32; 4],
    /// The camera's view and projection now (without TAA's jitter) and last frame: each pixel's movement.
    plain_view_proj: [[f32; 4]; 4],
    prev_view_proj: [[f32; 4]; 4],
    /// Virtual texturing (vt.rs): the ground area it covers (min x, min y, size x, size y); its pages across, sizes,
    /// on, and the cache's pages across.
    vt: [f32; 4],
    vt_more: [f32; 4],
    sun_mid_view_proj: [[f32; 4]; 4],
    cascade_mid: [f32; 4],
    /// The light probe grid (gi.rs): its lowest cell and spacing; its size and whether it's on.
    gi: [f32; 4],
    gi_more: [f32; 4],
    /// Volumetric fog: on, slices, the grid's near and far ends (metres).
    froxel: [f32; 4],
    /// The sun's clipmap rings' views, and how many, the first one's reach, the maps' size, their depth (metres).
    clip_view_proj: [[[f32; 4]; 4]; clipmap::MAX_LEVELS],
    clip_info: [f32; 4],
}

pub const SHADOW_SIZE: u32 = 2048;
/// Things with `Material::displace` closer than this (metres, to their box) are drawn with their finer mesh.
pub const FINE_DISTANCE: f32 = 25.0;
/// A finer mesh is made only for meshes up to this many triangles (it has 16 times as many).
pub const FINE_MAX_TRIANGLES: usize = 8192;
/// Bones a skinned mesh can have.
pub const MAX_BONES: usize = 256;
/// Spot lights that cast shadows at once (the first ones in the scene's list).
pub const SPOT_SHADOWS: usize = 4;
pub const SPOT_SHADOW_SIZE: u32 = 1024;
/// All-round lamps that cast shadows at once (each looks six ways, like a cube).
pub const POINT_SHADOWS: usize = 2;
pub const POINT_SHADOW_SIZE: u32 = 512;
const SHADOW_VIEWS: usize = SPOT_SHADOWS + POINT_SHADOWS * 6;
/// The near sun shadow's view, after the lights' ones.
const SUN_NEAR_SLOT: usize = SHADOW_VIEWS;
/// How far toward the sun (and past the camera) the near sun shadows look, for a scene `whole` across from its middle.
fn sun_reach(whole: f32) -> f32 {
    (whole * 2.0).min(4000.0)
}

/// The middle sun shadow's view (a game's wider ring round the camera, `mid_shadow_radius`), after that.
const SUN_MID_SLOT: usize = SHADOW_VIEWS + 1;
/// The sun's clipmap rings' views, after those.
const CLIP_SLOT: usize = SHADOW_VIEWS + 2;
/// How far round the camera the near sun shadow reaches (metres).
pub const NEAR_SHADOW_RADIUS: f32 = 24.0;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuObject {
    model: [[f32; 4]; 4],
    normal: [[f32; 4]; 4],
    color: [f32; 4],
    params: [f32; 4],
    emissive: [f32; 4],
    /// Texture scale (metres, 0: the model's), bump strength, yellowing, damp.
    wear: [f32; 4],
    /// Fade under stains (1 or 0).
    more: [f32; 4],
    /// Height map depth (metres), has one, ground blend (metres), has a ground.
    relief: [f32; 4],
    /// The ground's area (min x, min y, size x, size y) and its heights (lowest, highest).
    ground: [f32; 4],
    ground_z: [f32; 4],
    /// Sway in the wind.
    motion: [f32; 4],
    /// Where it was last frame (per-object motion blur).
    prev_model: [[f32; 4]; 4],
    /// The material's type (0 standard, 1 enhanced, 2 skin, 3 eye, 4 hair, 5 glass), clear coat, has an occlusion
    /// picture; the skin's scattered colour.
    kind: [f32; 4],
    scatter: [f32; 4],
    /// The picture's own colour and how it's dyed; the new colour (or which of a person's, and their first row).
    dye: [f32; 4],
    dye_to: [f32; 4],
}

/// Virtual texturing on the card: the page cache (CPU side), the page slots' texture and the page table.
struct VtGpu {
    cache: vt::VtCache,
    atlas: wgpu::Texture,
    table: wgpu::Texture,
    atlas_view: wgpu::TextureView,
    table_view: wgpu::TextureView,
    /// The page table version on the card.
    sent: u64,
}


/// One thing to draw this frame.
/// The shared buffer of every thing's numbers (`GpuObject`s, each at a multiple of the card's uniform alignment) and
/// the bindings for each set of pictures, kept while the buffer stays.
#[derive(Default)]
struct ObjectPool {
    buffer: Option<wgpu::Buffer>,
    /// how many things it holds
    capacity: u64,
    stride: u64,
    data: Vec<u8>,
    groups: HashMap<GroupKey, wgpu::BindGroup>,
    /// The bending things' skeletons, written again each frame (one for all the parts that share a pose), and the
    /// bindings for each set of pictures with each of them.
    skeletons: Vec<wgpu::Buffer>,
    skinned_groups: HashMap<(GroupKey, usize), wgpu::BindGroup>,
}

/// A material's pictures and the ground's: what a binding depends on (besides the shared buffer).
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct GroupKey([Option<TextureId>; 8], Option<BakedAnimId>);

struct Item {
    vb: wgpu::Buffer,
    skin: wgpu::Buffer,
    ib: wgpu::Buffer,
    count: u32,
    group: wgpu::BindGroup,
    /// Where its numbers are in the group's buffer.
    offset: u32,
    /// Both sides drawn.
    two_sided: bool,
    /// Copies' far, simple meshes (a forest past its near trees): left out of shadows, the depth pass, probes and
    /// reflections, where they cost the most and show the least.
    far_copies: bool,
    /// Its material casts no shadow.
    no_shadow: bool,
    /// Where its copies are (one, at its own place, for an ordinary thing), how many, and (instanced) the culled
    /// copies' draw counted on the card (every pass draws those).
    places: wgpu::Buffer,
    copies: u32,
    /// The first of its copies in `places`.
    first: u32,
    culled: Option<(wgpu::Buffer, wgpu::Buffer)>,
    /// Instanced: the copies culled to the near sun shadow's box (drawn there instead of the camera's).
    near_culled: Option<(wgpu::Buffer, wgpu::Buffer)>,
    /// Drawn with a material shader instead of the built-in one.
    shader: Option<MaterialShaderId>,
    /// Not see-through (drawn in the depth pass too).
    opaque: bool,
    /// How far its middle is from the camera (see-through things are drawn farthest first).
    far: f32,
    /// The ball round it in the world (its middle and reach), for leaving it out of views it isn't in; none for
    /// copies (culled on the card) and bending things (their bones can take them past their mesh's box).
    ball: Option<(Vec3, f32)>,
}

/// Whether an item can be seen by a view: inside the first `sides` of its planes (4: the sides only, for a light's
/// view, where something behind its near plane still casts a shadow into it).
fn item_in(item: &Item, planes: &[Vec4; 6], sides: usize) -> bool {
    match item.ball {
        Some((c, r)) => planes[..sides].iter().all(|p| p.truncate().dot(c) + p.w >= -r),
        None => true,
    }
}

struct GpuMesh {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    skin: wgpu::Buffer,
    count: u32,
    /// The mesh's box (min, max), for fitting the sun's shadow to the scene.
    bounds: (Vec3, Vec3),
}


pub struct Renderer {
    spot_pipeline: wgpu::RenderPipeline,
    /// Many lamps' shadows (many_lights.rs): the atlas (one layer per view; one tiny layer while off) at its
    /// setting, the views the shader reads, a buffer and binding per view drawn in a frame, the bookkeeping, and this
    /// frame's first view per lamp (by its place in the scene's list).
    atlas_map: wgpu::Texture,
    atlas_array: wgpu::TextureView,
    atlas_setting: LampShadows,
    atlas_views: wgpu::Buffer,
    atlas_view_bufs: Vec<wgpu::Buffer>,
    atlas_groups: Vec<wgpu::BindGroup>,
    atlas: many_lights::Atlas,
    atlas_first: HashMap<usize, u32>,
    /// The light probe grid (gi.rs): its setting, bookkeeping, what's on the card, and a frame buffer per view drawn.
    gi_setting: GiVolume,
    gi_grid: gi::GiGrid,
    gi_gpu: gi::GiGpu,
    gi_frames: Vec<wgpu::Buffer>,
    /// Volumetric fog's grid and passes (a tiny one while off).
    fog_pass: fog::FogPass,
    /// The sun's clipmap: the rings' maps (one tiny layer while off), their setting, bookkeeping and this frame's views.
    clip_map: wgpu::Texture,
    clip_array: wgpu::TextureView,
    clip_setting: SunClipmap,
    clip: clipmap::Clipmap,
    clip_views: Vec<Mat4>,
    spot_map: wgpu::Texture,
    spot_views: Vec<wgpu::Buffer>,
    spot_groups: Vec<wgpu::BindGroup>,
    window: Option<WindowTarget>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    /// The same, for see-through things: they don't hide what's drawn after them.
    see_through_pipeline: wgpu::RenderPipeline,
    /// Solid things drawn on both sides (leaves, cards), and their depth.
    two_sided_pipeline: wgpu::RenderPipeline,
    depth_two_sided_pipeline: wgpu::RenderPipeline,
    /// Lines for triangles (the editor's Wireframe), where the card can.
    wire_pipeline: Option<wgpu::RenderPipeline>,
    shadow_pipeline: wgpu::RenderPipeline,
    sky_pipeline: wgpu::RenderPipeline,
    object_layout: wgpu::BindGroupLayout,
    frame_buffer: wgpu::Buffer,
    frame_layout: wgpu::BindGroupLayout,
    /// The lamps past MAX_LIGHTS, and the clusters' lists of them (clusters.rs).
    cluster_lights: wgpu::Buffer,
    cluster_ranges: wgpu::Buffer,
    cluster_items: wgpu::Buffer,
    /// Planar water reflections: the frame as the mirror camera sees it, and its picture and depth (half size).
    mirror_frame: wgpu::Buffer,
    mirror: Option<(wgpu::Texture, wgpu::Texture, [u32; 2])>,
    probes: probes::ProbeKit,
    /// Each thing's place last frame and the camera's view then (per-object motion blur), and the velocity picture.
    prev_places: HashMap<(MeshId, u32), Mat4>,
    /// Every thing's numbers for this frame in one buffer, and the bindings of its pictures kept between frames
    /// (made again only for a new set of pictures): no buffer or binding made per thing per frame.
    object_pool: std::sync::Mutex<ObjectPool>,
    /// The processor's time for each part of the last frame's drawing (between the graphics card's marks), and when
    /// the current part began: what to make quicker when drawing holds a frame up.
    cpu_marks: std::sync::Mutex<CpuMarks>,
    prev_view_proj: Option<Mat4>,
    velocity: Option<(wgpu::Texture, [u32; 2])>,
    /// Bound instead of the probes while drawing into them.
    probe_none: wgpu::TextureView,
    /// Virtual texturing: the page cache and its textures (None: a picture of one texel each, bound for nothing).
    vt: Option<VtGpu>,
    vt_none: (wgpu::TextureView, wgpu::TextureView),
    shadow_view: wgpu::TextureView,
    spot_array: wgpu::TextureView,
    point_map: wgpu::Texture,
    point_array: wgpu::TextureView,
    shadow_sampler: wgpu::Sampler,
    ao: ao::AoPass,
    depth_pipeline: wgpu::RenderPipeline,
    shadow_frame_group: wgpu::BindGroup,
    shadow_map: wgpu::Texture,
    meshes: HashMap<MeshId, GpuMesh>,
    /// Finer copies of meshes (each triangle in 16) for displaced materials up close, made when first needed.
    fine: HashMap<MeshId, GpuMesh>,
    textures: HashMap<TextureId, wgpu::TextureView>,
    /// Textures replaced every frame (video), with their size.
    video_textures: HashMap<TextureId, (wgpu::Texture, u32, u32)>,
    details: HashMap<DetailId, detail_gpu::Pool>,
    /// Detail models picked on the graphics card (a compute pass, one indirect draw each); off: the processor picks
    /// them and makes their index lists each frame (the fallback for weak cards).
    pub detail_on_gpu: bool,
    /// How many pages (about 64 KB each) a streamed detail model keeps on the card: the quality setting (the laptop's
    /// Low: 64; the strong PC: 1024).
    pub detail_pool_pages: u32,
    /// How many pages a streamed detail model reads at once.
    pub detail_pages_at_once: usize,
    detail_cut: detail_gpu::CutPass,
    /// Each placed detail model's index lists this frame, by its place in the scene's list.
    detail_lists: HashMap<usize, detail_gpu::Lists>,
    /// Triangles drawn in the last frame (all objects and the detail models' chosen pieces).
    pub last_triangles: u64,
    /// Things drawn in the last frame (about one draw call each, before shadows).
    pub last_draws: u64,
    /// Draw calls sent in the last frame, every pass counted (shadows, depth, the picture, reflections).
    pub last_draw_calls: u64,
    /// The far sun shadow as last drawn: its view and the frames since. It covers the whole place and barely changes
    /// (only things moving across it), so it's drawn again only when its view changes or every SUN_FAR_EVERY frames.
    sun_far_kept: Option<(Mat4, u32)>,
    /// How far the sharp sun shadow reaches round the camera (metres; NEAR_SHADOW_RADIUS unless a game wants more:
    /// a wide outdoor view wants its trees' shadows on the ground further off).
    pub near_shadow_radius: f32,
    /// A wider ring of sun shadow between the near one and the whole place's (metres; 0, none, unless a game sets
    /// it): trees' shadows on a hillside a few hundred metres off.
    pub mid_shadow_radius: f32,
    /// The middle ring as drawn (its view, frames since), and this frame's: drawn every other frame, the view it
    /// was drawn with kept until the next (the near ring covers what moves close by).
    mid_kept: Option<(Mat4, u32)>,
    mid_now: Option<(Mat4, bool)>,
    /// The graphics card's own timings of each part of the frame (cards that can stamp inside a frame).
    /// (Behind a lock: marks are made while the frame's draw list still borrows the renderer.)
    gpu_times: Option<std::sync::Mutex<gpu_times::GpuTimes>>,
    white: wgpu::TextureView,
    /// A flat normal map (no bumps).
    flat: wgpu::TextureView,
    /// Bone matrices for things that don't bend.
    no_bones: wgpu::Buffer,
    /// Stands in for a crowd's baked animation where there's none (binding 11).
    no_anim: wgpu::TextureView,
    /// Crowds' baked animations (`add_baked_animation`).
    baked: HashMap<BakedAnimId, wgpu::TextureView>,
    /// Where their people's own colours start, for those that have them.
    color_rows: HashMap<BakedAnimId, u32>,
    sampler: wgpu::Sampler,
    next_mesh: u32,
    pub width: u32,
    pub height: u32,
    /// The size the 3D picture is drawn at: `width` by `height`, or smaller with the upscaler on
    /// (`Post::upscale`); the finished picture is always `width` by `height`.
    render_size: [u32; 2],
    color: wgpu::Texture,
    depth: wgpu::Texture,
    post: post::PostChain,
    particle_pass: particles::ParticlePass,
    gpu_particle_pass: gpu_particles::GpuParticlePass,
    water_pass: water::WaterPass,
    cull_pass: instancing::CullPass,
    instance_sets: HashMap<InstancesId, instancing::Set>,
    /// Each instanced mesh's culled copies this frame (by its place in `Scene::instanced`).
    culled: HashMap<usize, instancing::Culled>,
    /// The same copies culled to the near sun shadow's box instead (the near shadow is a few dozen metres across;
    /// the camera's copies reach hundreds).
    near_culled: HashMap<usize, instancing::Culled>,
    /// One copy at its own place (what every ordinary thing is drawn with).
    one_place: wgpu::Buffer,
    /// This frame's crowds' places, all in one (made again only when there are more than fit).
    crowd_places: Option<(wgpu::Buffer, usize)>,
    /// This frame's ground (object bind groups read it).
    ground_now: Option<Ground>,
    /// The pipeline layout surfaces are drawn with, for material shaders made later.
    pbr_layout: wgpu::PipelineLayout,
    /// Material shaders: (solid, see-through) pipelines, and their code (kept for a lost device).
    material_shaders: HashMap<MaterialShaderId, (wgpu::RenderPipeline, wgpu::RenderPipeline)>,
    compute_layout: wgpu::BindGroupLayout,
    computes: HashMap<ComputeId, compute::GameCompute>,
    decal_pass: decals::DecalPass,
    ssr: ssr::SsrPass,
    line_pipelines: [wgpu::RenderPipeline; 2],
    line_layout: wgpu::BindGroupLayout,
    line_view: wgpu::Buffer,
    /// What graphics card (or software driver) it's drawing with.
    pub adapter_name: String,
    /// The graphics system it draws through ("Vulkan", "Metal", "Dx12", "Gl").
    pub graphics_api: String,
    /// Whether ray tracing is on, or why it isn't.
    pub ray_tracing_note: String,
    rt: Option<rt::RayTracing>,
    /// Each mesh's triangles for rays (only with ray tracing).
    rt_meshes: HashMap<MeshId, rt::MeshBlas>,
    /// Detail models' full-detail triangles, for the rays.
    rt_details: HashMap<DetailId, rt::MeshBlas>,
    /// Kept to make a new device on (a lost one), with the window's surface.
    instance: wgpu::Instance,
    /// Set by the card's driver when the device is lost (a driver reset, a card pulled, a crash): why.
    lost: std::sync::Arc<std::sync::Mutex<Option<String>>>,
    /// What's on the card, kept here to put back on a new device after a lost one.
    kept: Kept,
    /// An id to use for the next thing added (putting things back with their own ids).
    forced_id: Option<u32>,
    /// How many times the device was lost and made again.
    pub recoveries: u32,
    rt_shadow: wgpu::Texture,
}

fn uniform_layout(device: &wgpu::Device, label: &str, visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        }],
    })
}

fn texture_entry(binding: u32, sample_type: wgpu::TextureSampleType) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture { sample_type, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
        count: None,
    }
}

fn sampler_entry(binding: u32, kind: wgpu::SamplerBindingType) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(kind), count: None }
}

/// The height of the water planar reflections are drawn for: the mirror-water nearest the camera that it's above
/// (the water you look out over; the larger wins between equally near), None if none wants them. Waters within half
/// a metre of that height share the mirror (a river's reaches, a lake bent by the world's curve).
pub fn mirror_height(scene: &Scene) -> Option<f32> {
    let eye = scene.camera.eye;
    let away = |w: &Water| {
        let d = (glam::Vec2::new(eye.x, eye.y) - w.center.truncate()).abs() - glam::Vec2::from(w.size) * 0.5;
        d.max(glam::Vec2::ZERO).length()
    };
    // Water out of the picture, or a small stretch of it far off, isn't worth drawing everything twice for. (The
    // picture taken as wide as the widest screens; its waves are allowed for.)
    let planes = instancing::frustum_planes(scene.camera.view_proj(2.4));
    let in_sight = |w: &Water| {
        let half = Vec3::new(w.size[0] * 0.5, w.size[1] * 0.5, w.ocean.map_or(w.waves, |o| o.height * 1.5) + 0.5);
        let seen = planes.iter().all(|p| p.truncate().dot(w.center) + p.truncate().abs().dot(half) + p.w >= 0.0);
        seen && (away(w) < 450.0 || away(w) < (w.size[0] * w.size[1]).sqrt() * 3.0)
    };
    scene
        .water
        .iter()
        .filter(|w| w.planar && eye.z > w.center.z + 0.05 && in_sight(w))
        .min_by(|a, b| (away(a) - (a.size[0] * a.size[1]).sqrt() * 1e-3).total_cmp(&(away(b) - (b.size[0] * b.size[1]).sqrt() * 1e-3)))
        .map(|w| w.center.z)
}

/// The camera reflected in a level surface at height `h` (an upright camera below it, looking up as the
/// reflection does).
pub fn mirror_camera(c: &Camera, h: f32) -> Camera {
    let flip = |p: Vec3| Vec3::new(p.x, p.y, 2.0 * h - p.z);
    Camera { eye: flip(c.eye), target: flip(c.target), up: Vec3::Z, ..*c }
}

fn storage_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None }, count: None }
}

fn storage_buffer(device: &wgpu::Device, label: &str, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: size.max(16), usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false })
}

/// A lamp as the shaders read it (no shadow slots: those are set by the caller).
fn gpu_light(l: &PointLight) -> GpuLight {
    let (spot, spot_more) = match l.spot {
        Some(s) => {
            let d = s.direction.normalize_or(Vec3::NEG_Z);
            let outer = s.outer.clamp(0.5, 89.0);
            let inner = s.inner.clamp(0.0, outer - 0.25);
            ([d.x, d.y, d.z, outer.to_radians().cos()], [inner.to_radians().cos(), 1.0, 0.0, 0.0])
        }
        None => ([0.0; 4], [0.0; 4]),
    };
    let kind = if l.along.length_squared() < 1e-8 { 0.0 } else if l.across.length_squared() < 1e-8 { 1.0 } else { 2.0 };
    GpuLight { pos_range: [l.position.x, l.position.y, l.position.z, l.range.max(0.01)], color: [l.color[0] * l.intensity, l.color[1] * l.intensity, l.color[2] * l.intensity, l.size.max(0.0) * 0.5], spot, spot_more, along: [l.along.x, l.along.y, l.along.z, kind], across: [l.across.x, l.across.y, l.across.z, 0.0] }
}

fn uniform_entry() -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding: 0,
        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
        ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
        count: None,
    }
}

fn targets(device: &wgpu::Device, width: u32, height: u32) -> (wgpu::Texture, wgpu::Texture) {
    (color_target(device, width, height), depth_target(device, width, height))
}

/// The finished picture.
fn color_target(device: &wgpu::Device, width: u32, height: u32) -> wgpu::Texture {
    let size = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("hearth colour"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: COLOR,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[INTERFACE],
    })
}

/// The 3D picture's depth (its size: `Renderer::render_size`).
fn depth_target(device: &wgpu::Device, width: u32, height: u32) -> wgpu::Texture {
    let size = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("hearth depth"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: DEPTH,
        // Copied for the water (it sees what's under it).
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

impl Renderer {
    /// A renderer that draws into an image (no window): for tools, tests and thumbnails.
    pub fn headless(width: u32, height: u32) -> Result<Renderer, String> {
        Renderer::build(wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle()), None, width, height)
    }

    /// A renderer without a window on the other graphics card when there are two (a laptop's built-in one beside
    /// its own card): the power-saving one. On a computer with one card, that card.
    pub fn headless_second_card(width: u32, height: u32) -> Result<Renderer, String> {
        Renderer::build_with(wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle()), None, width, height, wgpu::PowerPreference::LowPower)
    }

    /// A renderer that draws into a window. `display` is the windowing system's display (winit's
    /// `OwnedDisplayHandle`), `window` the window itself (an `Arc<winit::window::Window>`).
    pub fn for_window<D>(display: D, window: impl Into<wgpu::SurfaceTarget<'static>>, width: u32, height: u32) -> Result<Renderer, String>
    where
        D: wgpu::rwh::HasDisplayHandle + std::fmt::Debug + Send + Sync + 'static,
    {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_with_display_handle(Box::new(display)));
        let surface = instance.create_surface(window).map_err(|e| format!("can't draw into the window: {e}"))?;
        Renderer::build(instance, Some(surface), width, height)
    }

    fn build(instance: wgpu::Instance, surface: Option<wgpu::Surface<'static>>, width: u32, height: u32) -> Result<Renderer, String> {
        Renderer::build_with(instance, surface, width, height, wgpu::PowerPreference::HighPerformance)
    }

    fn build_with(instance: wgpu::Instance, surface: Option<wgpu::Surface<'static>>, width: u32, height: u32, power: wgpu::PowerPreference) -> Result<Renderer, String> {
        if width == 0 || height == 0 {
            return Err("the picture needs a size".into());
        }
        let options = wgpu::RequestAdapterOptions { compatible_surface: surface.as_ref(), power_preference: power, ..Default::default() };
        let adapter = pollster::block_on(instance.request_adapter(&options))
            .map_err(|e| format!("no graphics card was found ({e}); on a computer without one, install Mesa's Vulkan driver (lavapipe)"))?;
        let adapter_name = adapter.get_info().name;
        let graphics_api = format!("{:?}", adapter.get_info().backend);
        // Ray tracing when the card has it (it's still marked experimental in wgpu, so it's asked for only then).
        let rt_capable = adapter.features().contains(wgpu::Features::EXPERIMENTAL_RAY_QUERY) && std::env::var_os("HEARTH_NO_RAY_TRACING").is_none();
        // The card's own timings when it can stamp inside a frame (the Profiler's graphics part).
        let timed = adapter.features().contains(gpu_times::GpuTimes::FEATURES);
        // Wireframes (the editor's Wireframe view) where the card can draw lines for triangles.
        let wire = adapter.features().contains(wgpu::Features::POLYGON_MODE_LINE);
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("hearth"),
            required_features: (if rt_capable { wgpu::Features::EXPERIMENTAL_RAY_QUERY } else { wgpu::Features::empty() }) | (if timed { gpu_times::GpuTimes::FEATURES } else { wgpu::Features::empty() }) | (if wire { wgpu::Features::POLYGON_MODE_LINE } else { wgpu::Features::empty() }),
            // everything the card can do (big and scaled screens, huge worlds' pictures and copies), not the
            // downlevel set's 2048-pixel pictures
            required_limits: adapter.limits(),
            experimental_features: if rt_capable { unsafe { wgpu::ExperimentalFeatures::enabled() } } else { wgpu::ExperimentalFeatures::disabled() },
            memory_hints: wgpu::MemoryHints::Performance,
            trace: wgpu::Trace::Off,
        }))
        .map_err(|e| format!("the graphics card wouldn't start: {e}"))?;
        let lost = std::sync::Arc::new(std::sync::Mutex::new(None::<String>));
        {
            let l = lost.clone();
            device.set_device_lost_callback(move |reason, message| {
                // Dropping our own device (a renderer closed, or replaced after a loss) isn't a loss.
                if !matches!(reason, wgpu::DeviceLostReason::Destroyed) {
                    if let Ok(mut g) = l.lock() {
                        g.get_or_insert_with(|| format!("{reason:?}: {message}"));
                    }
                }
            });
        }

        let (rt, rt_note) = if rt_capable {
            match rt::RayTracing::new(&device) {
                Ok(r) => (Some(r), "ray tracing: on".to_string()),
                Err(e) => (None, e),
            }
        } else {
            (None, "ray tracing: this graphics card doesn't have it (shadow maps and screen-space effects instead)".to_string())
        };
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("hearth pbr"), source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()) });
        let frame_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("frame"),
            entries: &[
                uniform_entry(),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2Array, multisampled: false },
                    count: None,
                },
                sampler_entry(2, wgpu::SamplerBindingType::Comparison),
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2Array, multisampled: false },
                    count: None,
                },
                texture_entry(4, wgpu::TextureSampleType::Float { filterable: true }),
                texture_entry(6, wgpu::TextureSampleType::Float { filterable: true }),
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2Array, multisampled: false },
                    count: None,
                },
                storage_entry(7),
                storage_entry(8),
                storage_entry(9),
                wgpu::BindGroupLayoutEntry { binding: 10, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2Array, multisampled: false }, count: None },
                sampler_entry(11, wgpu::SamplerBindingType::Filtering),
                // virtual texturing: the page cache and the page table (every size a level)
                texture_entry(12, wgpu::TextureSampleType::Float { filterable: true }),
                texture_entry(13, wgpu::TextureSampleType::Float { filterable: true }),
                // many lamps' shadows: the atlas and its views
                wgpu::BindGroupLayoutEntry { binding: 14, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2Array, multisampled: false }, count: None },
                storage_entry(15),
                // the light probe grid
                storage_entry(16),
                // volumetric fog, added up from the camera (read with the probes' sampler)
                wgpu::BindGroupLayoutEntry { binding: 17, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D3, multisampled: false }, count: None },
                // the sun's clipmap rings
                wgpu::BindGroupLayoutEntry { binding: 18, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2Array, multisampled: false }, count: None },
            ],
        });
        let shadow_frame_layout = uniform_layout(&device, "shadow frame", wgpu::ShaderStages::VERTEX_FRAGMENT);
        let object_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("object"),
            entries: &[
                // each thing's own numbers: its part of one shared buffer, picked by an offset when it's drawn
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: true, min_binding_size: wgpu::BufferSize::new(std::mem::size_of::<GpuObject>() as u64) },
                    count: None,
                },
                texture_entry(1, wgpu::TextureSampleType::Float { filterable: true }),
                // the sampler and the height map are read where the corners are too (displacement up close)
                wgpu::BindGroupLayoutEntry { binding: 2, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
                texture_entry(3, wgpu::TextureSampleType::Float { filterable: true }),
                texture_entry(4, wgpu::TextureSampleType::Float { filterable: true }),
                texture_entry(5, wgpu::TextureSampleType::Float { filterable: true }),
                wgpu::BindGroupLayoutEntry {
                    binding: 6,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                // A height map (close-up depth), and the scene's ground: its colour and heights.
                wgpu::BindGroupLayoutEntry { binding: 7, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None },
                texture_entry(8, wgpu::TextureSampleType::Float { filterable: true }),
                texture_entry(9, wgpu::TextureSampleType::Float { filterable: true }),
                // an occlusion picture of its own
                texture_entry(10, wgpu::TextureSampleType::Float { filterable: true }),
                // a crowd's baked animation (crowd.rs): every clip's bones, read where the corners are
                wgpu::BindGroupLayoutEntry { binding: 11, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None },
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("hearth pbr"), bind_group_layouts: &[Some(&frame_layout), Some(&object_layout)], immediate_size: 0 });
        let shadow_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("hearth shadow"), bind_group_layouts: &[Some(&shadow_frame_layout), Some(&object_layout)], immediate_size: 0 });
        let sky_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("hearth sky"), bind_group_layouts: &[Some(&frame_layout)], immediate_size: 0 });
        let attributes = [
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 12, shader_location: 1 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 24, shader_location: 2 },
        ];
        let skin_attributes = [
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Uint8x4, offset: 0, shader_location: 3 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Unorm8x4, offset: 4, shader_location: 4 },
        ];
        // Where each copy is (instancing: one copy at the object's own place for everything else).
        let place_attributes = [
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 0, shader_location: 5 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 16, shader_location: 6 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 32, shader_location: 7 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 48, shader_location: 8 },
        ];
        let buffers = [
            Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Vertex>() as wgpu::BufferAddress, step_mode: wgpu::VertexStepMode::Vertex, attributes: &attributes }),
            Some(wgpu::VertexBufferLayout { array_stride: 8, step_mode: wgpu::VertexStepMode::Vertex, attributes: &skin_attributes }),
            Some(wgpu::VertexBufferLayout { array_stride: 64, step_mode: wgpu::VertexStepMode::Instance, attributes: &place_attributes }),
        ];
        let pbr = |label: &str, writes_depth: bool, lines: bool, two_sided: bool| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_main"), compilation_options: Default::default(), buffers: &buffers },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_main"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState { format: HDR, blend: Some(wgpu::BlendState::ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL })],
                }),
                primitive: if lines { wgpu::PrimitiveState { polygon_mode: wgpu::PolygonMode::Line, ..Default::default() } } else { wgpu::PrimitiveState { cull_mode: if two_sided { None } else { Some(wgpu::Face::Back) }, ..Default::default() } },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(writes_depth),
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let pipeline = pbr("hearth pbr", true, false, false);
        let two_sided_pipeline = pbr("hearth pbr two-sided", true, false, true);
        let see_through_pipeline = pbr("hearth pbr see-through", false, false, false);
        let wire_pipeline = wire.then(|| pbr("hearth wireframe", true, true, false));
        // Depth first (for ambient occlusion, and so hidden surfaces aren't lit for nothing).
        let depth_with = |two_sided: bool| device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(if two_sided { "hearth depth two-sided" } else { "hearth depth" }),
            layout: Some(&layout),
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_main"), compilation_options: Default::default(), buffers: &buffers },
            // Also each surface's facing and shine (for reflections).
            fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some("fs_prepass"), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format: ssr::SURFACE, blend: None, write_mask: wgpu::ColorWrites::ALL }), Some(wgpu::ColorTargetState { format: ssr::TINT, blend: None, write_mask: wgpu::ColorWrites::ALL }), Some(wgpu::ColorTargetState { format: VELOCITY, blend: None, write_mask: wgpu::ColorWrites::ALL })] }),
            primitive: wgpu::PrimitiveState { cull_mode: if two_sided { None } else { Some(wgpu::Face::Back) }, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState { format: DEPTH, depth_write_enabled: Some(true), depth_compare: Some(wgpu::CompareFunction::Less), stencil: Default::default(), bias: Default::default() }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let depth_pipeline = depth_with(false);
        let depth_two_sided_pipeline = depth_with(true);
        let shadow_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("hearth shadow"),
            layout: Some(&shadow_layout),
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_shadow"), compilation_options: Default::default(), buffers: &buffers },
            // only to cut out leaves and other cut-out materials (it writes no colour)
            fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some("fs_shadow"), compilation_options: Default::default(), targets: &[] }),
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: wgpu::DepthBiasState { constant: 2, slope_scale: 2.0, clamp: 0.0 },
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let spot_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("hearth spot shadow"), source: wgpu::ShaderSource::Wgsl(include_str!("spot_shadow.wgsl").into()) });
        let spot_view_layout = uniform_layout(&device, "spot view", wgpu::ShaderStages::VERTEX);
        let spot_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("hearth spot shadow"), bind_group_layouts: &[Some(&spot_view_layout), Some(&object_layout)], immediate_size: 0 });
        let spot_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("hearth spot shadow"),
            layout: Some(&spot_layout),
            vertex: wgpu::VertexState { module: &spot_shader, entry_point: Some("vs_spot_shadow"), compilation_options: Default::default(), buffers: &buffers },
            fragment: None,
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: wgpu::DepthBiasState { constant: 2, slope_scale: 2.0, clamp: 0.0 },
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let spot_map = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("hearth spot shadows"),
            size: wgpu::Extent3d { width: SPOT_SHADOW_SIZE, height: SPOT_SHADOW_SIZE, depth_or_array_layers: SPOT_SHADOWS as u32 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let point_map = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("hearth lamp shadows"),
            size: wgpu::Extent3d { width: POINT_SHADOW_SIZE, height: POINT_SHADOW_SIZE, depth_or_array_layers: (POINT_SHADOWS * 6) as u32 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let spot_views: Vec<wgpu::Buffer> = (0..CLIP_SLOT + clipmap::MAX_LEVELS)
            .map(|_| device.create_buffer(&wgpu::BufferDescriptor { label: Some("spot view"), size: 64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false }))
            .collect();
        let spot_groups: Vec<wgpu::BindGroup> = spot_views
            .iter()
            .map(|b| device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("spot view"), layout: &spot_view_layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: b.as_entire_binding() }] }))
            .collect();
        let atlas_view_bufs: Vec<wgpu::Buffer> = (0..many_lights::MOST_PER_FRAME)
            .map(|_| device.create_buffer(&wgpu::BufferDescriptor { label: Some("lamp atlas view"), size: 64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false }))
            .collect();
        let atlas_groups: Vec<wgpu::BindGroup> = atlas_view_bufs
            .iter()
            .map(|b| device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("lamp atlas view"), layout: &spot_view_layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: b.as_entire_binding() }] }))
            .collect();
        let atlas_views = storage_buffer(&device, "lamp atlas views", (LampShadows::Max.layers() as usize * std::mem::size_of::<many_lights::AtlasView>()) as u64);
        let (atlas_map, atlas_array) = atlas_target(&device, LampShadows::Off);
        let gi_gpu = gi::GiGpu::new(&device, GiVolume::Off, HDR, DEPTH);
        let fog_pass = fog::FogPass::new(&device, FogQuality::Off);
        let (clip_map, clip_array) = clip_target(&device, SunClipmap::Off);
        let gi_frames: Vec<wgpu::Buffer> = (0..gi::MOST_PER_FRAME * 6).map(|_| device.create_buffer(&wgpu::BufferDescriptor { label: Some("gi probe frame"), size: std::mem::size_of::<GpuFrame>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false })).collect();
        let sky_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("hearth sky"),
            layout: Some(&sky_layout),
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_sky"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_sky"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: HDR, blend: None, write_mask: wgpu::ColorWrites::ALL })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let frame_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("frame"),
            size: std::mem::size_of::<GpuFrame>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let shadow_map = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("hearth shadow map"),
            // The whole place, near the camera, and (when a game asks) a wider ring round it.
            size: wgpu::Extent3d { width: SHADOW_SIZE, height: SHADOW_SIZE, depth_or_array_layers: 3 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let shadow_view = shadow_map.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
        let shadow_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("hearth shadow"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let spot_array = spot_map.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
        let point_array = point_map.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
        let shadow_frame_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shadow frame"),
            layout: &shadow_frame_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: frame_buffer.as_entire_binding() }],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("hearth textures"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 8,
            ..Default::default()
        });
        let white = upload_texture(&device, &queue, &[[255, 255, 255, 255]], 1, 1, None);
        let flat = upload_texture(&device, &queue, &[[128, 128, 255, 255]], 1, 1, Some(DataKind::Normal));
        let (color, depth) = targets(&device, width, height);
        let post = post::PostChain::new(&device, COLOR, width, height);
        let ao = ao::AoPass::new(&device, width, height);
        let rt_shadow = rt_shadow_target(&device, width, height);
        let particle_pass = particles::ParticlePass::new(&device, HDR, DEPTH);
        let gpu_particle_pass = gpu_particles::GpuParticlePass::new(&device, HDR, DEPTH);
        let compute_layout = compute::layout(&device);
        let water_pass = water::WaterPass::new(&device, HDR, DEPTH);
        let cull_pass = instancing::CullPass::new(&device);
        let detail_cut = detail_gpu::CutPass::new(&device);
        let one_place = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("one copy"), contents: bytemuck::cast_slice(&Mat4::IDENTITY.to_cols_array()), usage: wgpu::BufferUsages::VERTEX });
        let decal_pass = decals::DecalPass::new(&device, HDR);
        let ssr = ssr::SsrPass::new(&device, HDR, width, height);
        let line_layout = uniform_layout(&device, "lines", wgpu::ShaderStages::VERTEX);
        let line_view = device.create_buffer(&wgpu::BufferDescriptor { label: Some("line view"), size: 64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let line_pipelines = {
            let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("hearth lines"), source: wgpu::ShaderSource::Wgsl(include_str!("lines.wgsl").into()) });
            let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("lines"), bind_group_layouts: &[Some(&line_layout)], immediate_size: 0 });
            let attrs = [wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 }, wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 12, shader_location: 1 }];
            let make = |compare: wgpu::CompareFunction| {
                device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some("hearth lines"),
                    layout: Some(&pl),
                    vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_line"), compilation_options: Default::default(), buffers: &[Some(wgpu::VertexBufferLayout { array_stride: 28, step_mode: wgpu::VertexStepMode::Vertex, attributes: &attrs })] },
                    fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some("fs_line"), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format: HDR, blend: Some(wgpu::BlendState::ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL })] }),
                    primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::LineList, ..Default::default() },
                    depth_stencil: Some(wgpu::DepthStencilState { format: DEPTH, depth_write_enabled: Some(false), depth_compare: Some(compare), stencil: Default::default(), bias: Default::default() }),
                    multisample: wgpu::MultisampleState::default(),
                    multiview_mask: None,
                    cache: None,
                })
            };
            [make(wgpu::CompareFunction::LessEqual), make(wgpu::CompareFunction::Always)]
        };
        let no_bones = device.create_buffer(&wgpu::BufferDescriptor { label: Some("no bones"), size: (MAX_BONES * 64) as u64, usage: wgpu::BufferUsages::UNIFORM, mapped_at_creation: false });
        let window = match surface {
            Some(surface) => Some(WindowTarget::new(&device, &adapter, surface, width, height)?),
            None => None,
        };
        let gpu_times = timed.then(|| std::sync::Mutex::new(gpu_times::GpuTimes::new(&device, &queue)));
        let cluster_lights = storage_buffer(&device, "cluster lamps", (std::mem::size_of::<GpuLight>() * clusters::MAX_CLUSTERED) as u64);
        let cluster_ranges = storage_buffer(&device, "cluster ranges", (8 * clusters::CLUSTERS) as u64);
        let cluster_items = storage_buffer(&device, "cluster items", (4 * clusters::CLUSTERS * clusters::PER_CLUSTER) as u64);
        let mirror_frame = device.create_buffer(&wgpu::BufferDescriptor { label: Some("mirror frame"), size: std::mem::size_of::<GpuFrame>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let probe_kit = probes::ProbeKit::new(&device, HDR, DEPTH, std::mem::size_of::<GpuFrame>() as u64);
        let vt_none = {
            let one = |label, format| device.create_texture(&wgpu::TextureDescriptor { label: Some(label), size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format, usage: wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[] }).create_view(&Default::default());
            (one("no virtual texture", wgpu::TextureFormat::Rgba8UnormSrgb), one("no page table", wgpu::TextureFormat::Rgba8Unorm))
        };
        let probe_none = device
            .create_texture(&wgpu::TextureDescriptor { label: Some("no probes"), size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 6 }, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: HDR, usage: wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[] })
            .create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
        let no_anim = crowd::upload(&device, &queue, &BakedFrames::default());
        Ok(Renderer {
            spot_pipeline,
            atlas_map,
            atlas_array,
            atlas_setting: LampShadows::Off,
            atlas_views,
            atlas_view_bufs,
            atlas_groups,
            atlas: many_lights::Atlas::default(),
            atlas_first: HashMap::new(),
            gi_setting: GiVolume::Off,
            gi_grid: gi::GiGrid::new(GiVolume::Off),
            gi_gpu,
            gi_frames,
            fog_pass,
            clip_map,
            clip_array,
            clip_setting: SunClipmap::Off,
            clip: clipmap::Clipmap::default(),
            clip_views: Vec::new(),
            spot_map,
            spot_views,
            spot_groups,
            window,
            device,
            queue,
            pipeline,
            see_through_pipeline,
            two_sided_pipeline,
            depth_two_sided_pipeline,
            wire_pipeline,
            shadow_pipeline,
            sky_pipeline,
            object_layout,
            frame_buffer,
            frame_layout,
            cluster_lights,
            cluster_ranges,
            cluster_items,
            mirror_frame,
            mirror: None,
            probes: probe_kit,
            prev_places: HashMap::new(),
            object_pool: std::sync::Mutex::new(ObjectPool::default()),
            cpu_marks: std::sync::Mutex::new((None, Vec::new(), Vec::new())),
            prev_view_proj: None,
            velocity: None,
            probe_none,
            vt: None,
            vt_none,
            shadow_view,
            spot_array,
            point_map,
            point_array,
            shadow_sampler,
            ao,
            depth_pipeline,
            shadow_frame_group,
            shadow_map,
            meshes: HashMap::new(),
            fine: HashMap::new(),
            textures: HashMap::new(),
            video_textures: HashMap::new(),
            details: HashMap::new(),
            last_triangles: 0,
            last_draws: 0,
            last_draw_calls: 0,
            sun_far_kept: None,
            near_shadow_radius: NEAR_SHADOW_RADIUS,
            mid_shadow_radius: 0.0,
            mid_kept: None,
            mid_now: None,
            white,
            flat,
            no_bones,
            no_anim,
            baked: HashMap::new(),
            color_rows: HashMap::new(),
            sampler,
            next_mesh: 1,
            width,
            height,
            render_size: [width, height],
            color,
            depth,
            post,
            particle_pass,
            gpu_particle_pass,
            water_pass,
            cull_pass,
            detail_cut,
            detail_lists: HashMap::new(),
            detail_on_gpu: true,
            detail_pool_pages: 512,
            detail_pages_at_once: 4,
            instance_sets: HashMap::new(),
            culled: HashMap::new(),
            near_culled: HashMap::new(),
            one_place,
            crowd_places: None,
            ground_now: None,
            pbr_layout: layout.clone(),
            material_shaders: HashMap::new(),
            compute_layout,
            computes: HashMap::new(),
            decal_pass,
            ssr,
            line_pipelines,
            line_layout,
            line_view,
            adapter_name,
            graphics_api,
            ray_tracing_note: rt_note,
            gpu_times,
            rt,
            rt_meshes: HashMap::new(),
            rt_details: HashMap::new(),
            rt_shadow,
            instance,
            lost,
            kept: Kept::default(),
            forced_id: None,
            recoveries: 0,
        })
    }

    /// The next id for something added (or the one it had, when it's being put back after a lost device).
    fn next_id(&mut self) -> u32 {
        match self.forced_id.take() {
            Some(i) => i,
            None => {
                let i = self.next_mesh;
                self.next_mesh += 1;
                i
            }
        }
    }

    /// Why the graphics device was lost, when it was (it's made again on the next frame by itself).
    pub fn lost(&self) -> Option<String> {
        self.lost.lock().ok().and_then(|l| l.clone())
    }

    /// Loses the device on purpose (tests, and the editor's "check recovery"): the next frame makes it again.
    pub fn simulate_device_loss(&self) {
        if let Ok(mut l) = self.lost.lock() {
            *l = Some("lost on purpose (a test)".into());
        }
        self.device.destroy();
    }

    /// Makes the graphics device again after it was lost (Iron Horizon: a driver reset or a card that fell over
    /// comes back, not a black screen): a new device on the same window, and everything that was on the card put
    /// back with the same ids (meshes, detail models, textures, video textures, compute shaders; GPU particles and
    /// compute shaders start afresh). The frame calls this by itself.
    pub fn recover(&mut self) -> Result<(), String> {
        let why = self.lost().unwrap_or_default();
        let window = self.window.take().map(|w| (w.surface, w.config.width, w.config.height, w.config.present_mode));
        let (surface, size, mode) = match window {
            Some((s, w, h, m)) => (Some(s), Some((w, h)), Some(m)),
            None => (None, None, None),
        };
        let mut fresh = Renderer::build(self.instance.clone(), surface, self.width, self.height).map_err(|e| format!("the graphics card was lost ({why}) and couldn't be started again: {e}"))?;
        fresh.detail_on_gpu = self.detail_on_gpu;
        fresh.detail_pool_pages = self.detail_pool_pages;
        fresh.detail_pages_at_once = self.detail_pages_at_once;
        if let (Some((w, h)), Some(m)) = (size, mode) {
            fresh.resize_window(w, h);
            fresh.set_vsync(m != wgpu::PresentMode::AutoNoVsync);
        }
        if self.kept.none {
            return Err("the graphics card stopped answering, and this world is too big to keep a second copy of: start the game again".into());
        }
        let kept = std::mem::take(&mut self.kept);
        let mut problems = Vec::new();
        for (id, m) in &kept.meshes {
            fresh.forced_id = Some(*id);
            if let Err(e) = fresh.add_mesh(m) {
                problems.push(e);
            }
        }
        for (id, d) in &kept.details {
            fresh.forced_id = Some(*id);
            if let Err(e) = fresh.add_detail(d.clone()) {
                problems.push(e);
            }
        }
        for (id, path) in &kept.detail_files {
            fresh.forced_id = Some(*id);
            if let Err(e) = fresh.add_detail_file(path) {
                problems.push(e);
            }
        }
        for (id, (rgba, w, h, kind)) in &kept.textures {
            fresh.forced_id = Some(*id);
            if let Err(e) = fresh.add_texture_as(rgba, *w, *h, *kind) {
                problems.push(e);
            }
        }
        for (id, (w, h)) in &kept.videos {
            fresh.forced_id = Some(*id);
            if let Err(e) = fresh.add_video_texture(*w, *h) {
                problems.push(e);
            }
        }
        for (id, (wgsl, w, h)) in &kept.computes {
            fresh.forced_id = Some(*id);
            if let Err(e) = fresh.add_compute(wgsl, *w, *h) {
                problems.push(e);
            }
        }
        for (id, code) in &kept.material_shaders {
            fresh.forced_id = Some(*id);
            if let Err(e) = fresh.add_material_shader(code) {
                problems.push(e);
            }
        }
        for (id, places) in &kept.instances {
            fresh.forced_id = Some(*id);
            if let Err(e) = fresh.add_instances(places) {
                problems.push(e);
            }
        }
        for (id, frames) in &kept.baked {
            fresh.forced_id = Some(*id);
            if let Err(e) = fresh.add_baked_animation(frames) {
                problems.push(e);
            }
        }
        fresh.forced_id = None;
        fresh.next_mesh = self.next_mesh;
        fresh.recoveries = self.recoveries + 1;
        *self = fresh;
        if problems.is_empty() {
            Ok(())
        } else {
            Err(format!("the graphics card was lost ({why}) and started again, but some things couldn't be put back: {}", problems.join("; ")))
        }
    }

    /// Puts a mesh on the graphics card.
    pub fn add_mesh(&mut self, mesh: &MeshData) -> Result<MeshId, String> {
        check_mesh(mesh)?;
        let rays = if self.rt.is_some() { wgpu::BufferUsages::BLAS_INPUT } else { wgpu::BufferUsages::empty() };
        let vertices = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("vertices"), contents: bytemuck::cast_slice(&mesh.vertices), usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST | rays });
        let indices = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("indices"), contents: bytemuck::cast_slice(&mesh.indices), usage: wgpu::BufferUsages::INDEX | rays });
        // Bones: four indices and four weights (0 to 255) a vertex; zeros for meshes that don't bend.
        let skin = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("skin"), contents: &skin_bytes(mesh), usage: wgpu::BufferUsages::VERTEX });
        let id = MeshId(self.next_id());
        let (lo, hi) = mesh.vertices.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(lo, hi), v| {
            let p = Vec3::from(v.pos);
            (lo.min(p), hi.max(p))
        });
        if self.rt.is_some() && !mesh.indices.is_empty() {
            let b = rt::RayTracing::add_mesh(&self.device, &self.queue, &vertices, &indices, mesh.vertices.len() as u32, mesh.indices.len() as u32, std::mem::size_of::<Vertex>() as u64);
            self.rt_meshes.insert(id, b);
        }
        self.meshes.insert(id, GpuMesh { vertices, indices, skin, count: mesh.indices.len() as u32, bounds: (lo, hi) });
        if !self.kept.none || mesh.indices.len() / 3 <= FINE_MAX_TRIANGLES || !mesh.joints.is_empty() && self.rt.is_some() {
            self.kept.meshes.insert(id.0, mesh.clone());
        }
        Ok(id)
    }

    /// A helper that puts meshes and textures on the graphics card from other threads (fast geometry streaming:
    /// a streamed part's buffers and pictures, mipmaps and all, are made off the window's thread). What it makes is
    /// handed back here with `add_ready_mesh` / `add_ready_texture`, which only file it under an id.
    pub fn uploader(&self) -> Uploader {
        Uploader { device: self.device.clone(), queue: self.queue.clone(), rays: self.rt.is_some(), generation: self.recoveries }
    }

    /// Which graphics device this is (it changes when a lost device is made again); an `Uploader` from an older
    /// one is replaced.
    pub fn generation(&self) -> u32 {
        self.recoveries
    }

    /// Files a mesh an `Uploader` made. One made for a lost device is made again here from its kept data.
    pub fn add_ready_mesh(&mut self, ready: ReadyMesh) -> Result<MeshId, String> {
        if ready.generation != self.recoveries || ready.rays != self.rt.is_some() {
            return self.add_mesh(&ready.data);
        }
        let id = MeshId(self.next_id());
        if self.rt.is_some() {
            let b = rt::RayTracing::add_mesh(&self.device, &self.queue, &ready.vertices, &ready.indices, ready.data.vertices.len() as u32, ready.data.indices.len() as u32, std::mem::size_of::<Vertex>() as u64);
            self.rt_meshes.insert(id, b);
        }
        self.meshes.insert(id, GpuMesh { vertices: ready.vertices, indices: ready.indices, skin: ready.skin, count: ready.data.indices.len() as u32, bounds: ready.bounds });
        if !self.kept.none || ready.data.indices.len() / 3 <= FINE_MAX_TRIANGLES {
            self.kept.meshes.insert(id.0, ready.data);
        }
        Ok(id)
    }

    /// Files a texture an `Uploader` made (made again here when it was for a lost device).
    pub fn add_ready_texture(&mut self, ready: ReadyTexture) -> Result<TextureId, String> {
        if ready.generation != self.recoveries {
            return self.add_texture_as(&ready.rgba, ready.width, ready.height, ready.data);
        }
        let id = TextureId(self.next_id());
        self.textures.insert(id, ready.view);
        if !self.kept.none {
            self.kept.textures.insert(id.0, (ready.rgba, ready.width, ready.height, ready.data));
        }
        Ok(id)
    }

    /// Puts a Nanite-style detail model (from hearth-detail) on the graphics card.
    pub fn add_detail(&mut self, detail: hearth_detail::Detail) -> Result<DetailId, String> {
        if detail.clusters.is_empty() {
            return Err("the detail model has no pieces".into());
        }
        let pool = detail_gpu::Pool::new(&self.device, &self.queue, hearth_detail::pages::Paged::from_detail(&detail, hearth_detail::pages::PAGE_BYTES), 0, None)?;
        let id = DetailId(self.next_id());
        // In the rays: the full detail's triangles (the pieces of level 0).
        if self.rt.is_some() {
            let full: Vec<u32> = detail.clusters.iter().filter(|c| c.level == 0).flat_map(|c| detail.indices[c.first_index as usize..(c.first_index + c.index_count) as usize].iter().copied()).collect();
            let points: Vec<[f32; 3]> = detail.vertices.iter().map(|v| v.pos).collect();
            if let Some(b) = self.rt_positions(&points, &full) {
                self.rt_details.insert(id, b);
            }
        }
        self.kept.details.insert(id.0, detail);
        self.details.insert(id, pool);
        Ok(id)
    }

    /// A detail model from a `.hdetail` file. A paged one (`hearth-detail --pages`) streams: only its table and its
    /// coarsest pieces are read now, the finer pages come in from the file on another thread as the camera wants
    /// them, up to `detail_pool_pages` kept on the card. A whole one is read at once.
    pub fn add_detail_file(&mut self, path: &std::path::Path) -> Result<DetailId, String> {
        let mut head = [0u8; 4];
        {
            use std::io::Read;
            let mut f = std::fs::File::open(path).map_err(|e| format!("can't open {}: {e}", path.display()))?;
            f.read_exact(&mut head).map_err(|e| format!("{}: {e}", path.display()))?;
        }
        if !hearth_detail::pages::is_paged(&head) {
            let bytes = std::fs::read(path).map_err(|e| format!("can't read {}: {e}", path.display()))?;
            return self.add_detail(hearth_detail::format::read(&bytes)?);
        }
        let paged = detail_gpu::open(path)?;
        let pool = detail_gpu::Pool::new(&self.device, &self.queue, paged, self.detail_pool_pages, Some(path.to_path_buf()))?;
        let id = DetailId(self.next_id());
        self.kept.detail_files.insert(id.0, path.to_path_buf());
        self.details.insert(id, pool);
        Ok(id)
    }

    /// Detail models still reading pages (or holding read ones until what they need is in).
    pub fn detail_streaming(&self) -> bool {
        self.details.values().any(|d| d.busy())
    }

    /// A detail model's pages on the card and in all.
    pub fn detail_pages(&self, id: DetailId) -> Option<(usize, usize)> {
        self.details.get(&id).map(|d| (d.paged.resident_pages(), d.paged.pages.len()))
    }

    /// What went wrong streaming detail pages (a page that couldn't be read), since last asked.
    pub fn take_detail_notes(&mut self) -> Vec<String> {
        self.details.values_mut().flat_map(|d| std::mem::take(&mut d.notes)).collect()
    }

    /// Triangles the graphics card drew for the scene's detail model at `index` in the last frame (read back from
    /// its draw: slow, for tests and the profiler). None when it was picked by the processor.
    pub fn detail_drawn(&self, index: usize) -> Result<Option<u32>, String> {
        let Some(lists) = self.detail_lists.get(&index) else { return Ok(None) };
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor { label: Some("detail: read back"), size: 20, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("detail: read back") });
        encoder.copy_buffer_to_buffer(&lists.args, 0, &readback, 0, 20);
        self.queue.submit(Some(encoder.finish()));
        let slice = readback.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| format!("the graphics card stopped: {e}"))?;
        rx.recv().map_err(|_| "the count never came back".to_string())?.map_err(|e| format!("the count couldn't be read: {e}"))?;
        let view = slice.get_mapped_range().map_err(|e| format!("the count couldn't be read: {e}"))?;
        let n = u32::from_le_bytes([view[0], view[1], view[2], view[3]]);
        Ok(Some(n / 3))
    }

    /// Picks each placed detail model's pieces on the graphics card (before anything is drawn), after taking in the
    /// pages read since last frame and asking for the ones the camera wants next.
    fn cut_details(&mut self, scene: &Scene, encoder: &mut wgpu::CommandEncoder) {
        self.detail_lists.retain(|k, _| *k < scene.details.len());
        let ppu = self.render_size[1] as f32 * 0.5 / (scene.camera.fov.to_radians() * 0.5).tan();
        for o in &scene.details {
            if let Some(d) = self.details.get_mut(&o.detail) {
                let camera = o.transform.inverse().transform_point3(scene.camera.eye);
                d.seen_from = Some((camera.to_array(), ppu, o.max_pixels.max(0.05)));
            }
        }
        let at_once = self.detail_pages_at_once.max(1);
        for d in self.details.values_mut() {
            d.stream(&self.queue, at_once);
        }
        if !self.detail_on_gpu || scene.details.is_empty() {
            self.detail_lists.clear();
            return;
        }
        let vp = scene.camera.view_proj(self.width as f32 / self.height.max(1) as f32);
        let planes = instancing::frustum_planes(vp).map(|p| p.to_array());
        // the near sun shadow's box, at its sides only (what's behind its near plane still casts into it)
        let near_planes = self.sun_near_view(scene).filter(|_| scene.shadows && scene.sun.is_some()).map(|m| {
            let mut p = instancing::frustum_planes(m).map(|p| p.to_array());
            p[4] = [0.0, 0.0, 0.0, 1.0];
            p[5] = [0.0, 0.0, 0.0, 1.0];
            p
        });
        let mut work: Vec<(wgpu::BindGroup, (u32, u32))> = Vec::new();
        for (k, o) in scene.details.iter().enumerate() {
            let Some(d) = self.details.get(&o.detail) else { continue };
            let camera = o.transform.inverse().transform_point3(scene.camera.eye).to_array();
            let max = o.max_pixels.max(0.05);
            let n = d.paged.clusters.len() as u32;
            let cap = d.capacity();
            if self.detail_lists.get(&k).is_none_or(|l| l.capacity != cap || l.shadow.is_some() != near_planes.is_some()) {
                self.detail_lists.insert(k, detail_gpu::Lists::new(&self.device, cap, near_planes.is_some()));
            }
            let Some(lists) = self.detail_lists.get_mut(&k) else { continue };
            lists.triangles = d.paged.triangle_count(&d.cut(camera, ppu, max)) as u32;
            let mut jobs = vec![(&lists.args, &lists.uniform, Some(planes), 0u32)];
            if let (Some((a, u)), Some(np)) = (&lists.shadow, near_planes) {
                jobs.push((a, u, Some(np), cap as u32));
            }
            for (args, uniform, pl, offset) in jobs {
                let u = detail_gpu::params(&o.transform, pl, camera, ppu, max, n, offset);
                self.queue.write_buffer(uniform, 0, bytemuck::bytes_of(&u));
                self.queue.write_buffer(args, 0, bytemuck::cast_slice(&[0u32, 1, offset, 0, 0]));
                let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("detail: cut"),
                    layout: &self.detail_cut.layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 1, resource: d.clusters().as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 2, resource: d.indices().as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 3, resource: lists.out.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 4, resource: args.as_entire_binding() },
                    ],
                });
                work.push((group, detail_gpu::groups(n)));
            }
        }
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("hearth detail: cut"), timestamp_writes: None });
        pass.set_pipeline(&self.detail_cut.pipeline);
        for (g, (x, y)) in &work {
            pass.set_bind_group(0, g, &[]);
            pass.dispatch_workgroups(*x, *y, 1);
        }
    }

    /// Triangles (points and three corners each) as a ray tracing structure, or None without ray tracing or with no
    /// whole triangles.
    fn rt_positions(&self, points: &[[f32; 3]], indices: &[u32]) -> Option<rt::MeshBlas> {
        self.rt.as_ref()?;
        if indices.is_empty() || !indices.len().is_multiple_of(3) || indices.iter().any(|&i| i as usize >= points.len()) {
            return None;
        }
        let usage = wgpu::BufferUsages::BLAS_INPUT;
        let vb = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("ray points"), contents: bytemuck::cast_slice(points), usage });
        let ib = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("ray corners"), contents: bytemuck::cast_slice(indices), usage });
        Some(rt::RayTracing::add_mesh(&self.device, &self.queue, &vb, &ib, points.len() as u32, indices.len() as u32, 12))
    }

    /// A bending character as its bones hold it this frame, for the rays (bent here on the processor, as the
    /// vertex shader bends it for drawing). None when its mesh isn't kept or doesn't bend.
    fn rt_bent(&self, s: &SkinnedObject) -> Option<rt::MeshBlas> {
        let m = self.kept.meshes.get(&s.object.mesh.0)?;
        if m.joints.len() != m.vertices.len() || m.weights.len() != m.vertices.len() || s.bones.is_empty() {
            return None;
        }
        let points = bend_points(m, &s.bones);
        self.rt_positions(&points, &m.indices)
    }

    /// Puts a colour texture on the graphics card (RGBA, 8 bits a channel, sRGB, top row first), with its mipmaps
    /// made the light-correct way (hearth-texture).
    pub fn add_texture(&mut self, rgba: &[u8], width: u32, height: u32) -> Result<TextureId, String> {
        self.add_texture_as(rgba, width, height, None)
    }

    /// What it holds on the graphics card, in words: meshes and pictures, how many and how much.
    pub fn holds(&self) -> String {
        let gb = |b: u64| b as f64 / 1e9;
        let meshes: u64 = self.meshes.values().map(|m| m.vertices.size() + m.indices.size() + m.skin.size()).sum();
        let mut pictures = 0u64;
        let mut big: std::collections::BTreeMap<u32, (u32, u64)> = Default::default();
        for v in self.textures.values() {
            let t = v.texture();
            let b: u64 = (0..t.mip_level_count()).map(|k| (t.width() >> k).max(1) as u64 * (t.height() >> k).max(1) as u64 * t.depth_or_array_layers() as u64).sum::<u64>() * 4;
            pictures += b;
            let e = big.entry(t.width().max(t.height())).or_default();
            (e.0, e.1) = (e.0 + 1, e.1 + b);
        }
        format!("{} meshes {:.2} GB, {} pictures {:.2} GB ({})", self.meshes.len(), gb(meshes), self.textures.len(), gb(pictures), big.iter().rev().map(|(s, (n, b))| format!("{n} of {s}: {:.2}", gb(*b))).collect::<Vec<_>>().join(", "))
    }

    /// A texture of data, not colours: a normal map, or a rough-and-metal map.
    pub fn add_data_texture(&mut self, rgba: &[u8], width: u32, height: u32, kind: DataKind) -> Result<TextureId, String> {
        self.add_texture_as(rgba, width, height, Some(kind))
    }

    fn add_texture_as(&mut self, rgba: &[u8], width: u32, height: u32, data: Option<DataKind>) -> Result<TextureId, String> {
        if width == 0 || height == 0 || rgba.len() != (width * height * 4) as usize {
            return Err(format!("the texture's pixels don't match its size ({width} x {height})"));
        }
        let pixels: Vec<[u8; 4]> = rgba.as_chunks::<4>().0.to_vec();
        let view = upload_texture(&self.device, &self.queue, &pixels, width, height, data);
        let id = TextureId(self.next_id());
        self.textures.insert(id, view);
        if !self.kept.none {
            self.kept.textures.insert(id.0, (rgba.to_vec(), width, height, data));
        }
        Ok(id)
    }

    /// One of the game's compute shaders (see the `compute` module for what its WGSL gets), with a `width` x
    /// `height` texture it writes every frame it's run (`Scene::compute`). Gives its id and the texture's, which
    /// a material can use at once (zero until the first run). Err says what's wrong with the shader; the game
    /// carries on without it.
    pub fn add_compute(&mut self, wgsl: &str, width: u32, height: u32) -> Result<(ComputeId, TextureId), String> {
        let mut c = compute::make(&self.device, &self.queue, &self.compute_layout, wgsl, width, height, TextureId(self.next_mesh))?;
        let out = TextureId(self.next_id());
        c.out = out;
        self.kept.computes.insert(out.0, (wgsl.to_string(), width, height));
        let id = ComputeId(out.0);
        self.textures.insert(out, c.views[c.current].clone());
        self.computes.insert(id, c);
        Ok((id, out))
    }

    /// Lets a compute shader go (its texture too).
    pub fn remove_compute(&mut self, id: ComputeId) {
        if let Some(c) = self.computes.remove(&id) {
            self.textures.remove(&c.out);
        }
        self.kept.computes.remove(&id.0);
    }

    /// Runs the scene's compute shaders, in order (each one's latest result is what materials and the next ones see).
    fn run_computes(&mut self, scene: &Scene, encoder: &mut wgpu::CommandEncoder) {
        for r in &scene.compute {
            let input = r.input.and_then(|t| self.textures.get(&t).cloned()).unwrap_or_else(|| self.white.clone());
            let Some(c) = self.computes.get_mut(&r.id) else { continue };
            compute::run(&self.device, &self.queue, encoder, &self.compute_layout, c, &r.params, &input, &self.sampler, scene.time);
            self.textures.insert(c.out, c.views[c.current].clone());
        }
    }

    /// A colour texture made to be replaced every frame (a video playing on a screen): one level, no mipmaps.
    pub fn add_video_texture(&mut self, width: u32, height: u32) -> Result<TextureId, String> {
        self.add_live_texture(width, height, wgpu::TextureFormat::Rgba8UnormSrgb)
    }

    /// The same for data, not colours: waves' tilt, a mask (`update_video_texture` replaces it).
    pub fn add_live_data_texture(&mut self, width: u32, height: u32) -> Result<TextureId, String> {
        self.add_live_texture(width, height, wgpu::TextureFormat::Rgba8Unorm)
    }

    fn add_live_texture(&mut self, width: u32, height: u32, format: wgpu::TextureFormat) -> Result<TextureId, String> {
        if width == 0 || height == 0 || width > 8192 || height > 8192 {
            return Err(format!("a video can't be {width} x {height}"));
        }
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("video"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let id = TextureId(self.next_id());
        self.textures.insert(id, texture.create_view(&wgpu::TextureViewDescriptor::default()));
        self.video_textures.insert(id, (texture, width, height));
        self.kept.videos.insert(id.0, (width, height));
        Ok(id)
    }

    /// Replaces a video texture's picture (RGBA, 8 bits a channel, sRGB, top row first, its own size).
    pub fn update_video_texture(&mut self, id: TextureId, rgba: &[u8]) -> Result<(), String> {
        let (texture, w, h) = self.video_textures.get(&id).ok_or("that isn't a video texture")?;
        if rgba.len() != (*w * *h * 4) as usize {
            return Err(format!("the picture isn't {w} x {h}"));
        }
        self.queue.write_texture(
            texture.as_image_copy(),
            rgba,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(*w * 4), rows_per_image: Some(*h) },
            wgpu::Extent3d { width: *w, height: *h, depth_or_array_layers: 1 },
        );
        Ok(())
    }

    /// Moves a mesh's corners (cloth, water, anything that changes shape each frame): the same number of corners
    /// and the same triangles as when it was added. (Ray traced shadows keep its first shape.)
    pub fn update_mesh(&mut self, id: MeshId, vertices: &[Vertex]) -> Result<(), String> {
        let m = self.meshes.get_mut(&id).ok_or("that mesh isn't on the graphics card")?;
        let size = std::mem::size_of_val(vertices) as u64;
        if size != m.vertices.size() {
            return Err(format!("the mesh had {} corners, not {}", m.vertices.size() / std::mem::size_of::<Vertex>() as u64, vertices.len()));
        }
        self.queue.write_buffer(&m.vertices, 0, bytemuck::cast_slice(vertices));
        self.fine.remove(&id);
        if let Some(k) = self.kept.meshes.get_mut(&id.0) {
            k.vertices = vertices.to_vec();
        }
        m.bounds = vertices.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(lo, hi), v| (lo.min(Vec3::from(v.pos)), hi.max(Vec3::from(v.pos))));
        Ok(())
    }

    /// Lets a texture go (one that's made again, like a terrain's ground picture after a brush stroke).
    /// From now on no second copy is kept of big meshes, pictures and baked moves, and the ones there are go: a whole city's
    /// took ten gigabytes of the PC's memory. The price: if the graphics card stops, the game says so and has to be
    /// started again, instead of carrying on. Gives how many bytes that freed.
    pub fn keep_no_copies(&mut self) -> u64 {
        self.kept.none = true;
        let rays = self.rt.is_some();
        let size = |m: &MeshData| (m.vertices.len() * std::mem::size_of::<Vertex>() + m.indices.len() * 4 + m.joints.len() * 4 + m.weights.len() * 16) as u64;
        let mut freed: u64 = self.kept.textures.values().map(|t| t.0.len() as u64).sum();
        self.kept.textures.clear();
        self.kept.baked.clear();
        self.kept.meshes.retain(|_, m| {
            let stays = m.indices.len() / 3 <= FINE_MAX_TRIANGLES || rays && !m.joints.is_empty();
            if !stays {
                freed += size(m);
            }
            stays
        });
        give_back_memory();
        freed
    }

    /// How many of each thing the renderer holds (for finding leaks).
    pub fn holding(&self) -> String {
        format!(
            "meshes {} fine {} rt {} textures {} prev {} groups {} kept: meshes {} textures {}",
            self.meshes.len(),
            self.fine.len(),
            self.rt_meshes.len(),
            self.textures.len(),
            self.prev_places.len(),
            self.object_pool.lock().map(|p| p.groups.len()).unwrap_or(0),
            self.kept.meshes.len(),
            self.kept.textures.len()
        )
    }

    pub fn remove_texture(&mut self, id: TextureId) {
        // bindings made for it would keep the picture alive on the card
        self.object_pool.lock().unwrap_or_else(|e| e.into_inner()).groups.retain(|k, _| !k.0.contains(&Some(id)));
        self.object_pool.lock().unwrap_or_else(|e| e.into_inner()).skinned_groups.retain(|k, _| !k.0 .0.contains(&Some(id)));
        self.textures.remove(&id);
        self.video_textures.remove(&id);
        self.kept.textures.remove(&id.0);
        self.kept.videos.remove(&id.0);
    }

    pub fn remove_mesh(&mut self, id: MeshId) {
        self.fine.remove(&id);
        self.rt_meshes.remove(&id);
        self.meshes.remove(&id);
        self.kept.meshes.remove(&id.0);
    }

    /// Changes the picture size.
    /// The picture and the window both (a game drawn over the whole window).
    pub fn resize(&mut self, width: u32, height: u32) {
        self.resize_picture(width, height);
        self.resize_window(width, height);
    }

    /// Only the picture the scene is drawn into (an editor's view inside a panel).
    pub fn resize_picture(&mut self, width: u32, height: u32) {
        if width > 0 && height > 0 && (width, height) != (self.width, self.height) {
            self.color = color_target(&self.device, width, height);
            (self.width, self.height) = (width, height);
            // the 3D picture at its own size again (the next frame shrinks it if the upscaler is on)
            self.set_render_size(width, height);
        }
    }

    /// The size the 3D picture is drawn at now (smaller than `width` by `height` with the upscaler on).
    pub fn render_size(&self) -> (u32, u32) {
        (self.render_size[0], self.render_size[1])
    }

    /// Draws the 3D picture at this size (the upscaler's smaller one, or the finished picture's): its depth,
    /// shadows-by-rays, occlusion, reflections and the high-range picture are made again at it.
    fn set_render_size(&mut self, w: u32, h: u32) {
        let (w, h) = (w.max(1), h.max(1));
        let fresh = [w, h] != self.render_size;
        if fresh || self.depth.width() != w || self.depth.height() != h {
            self.depth = depth_target(&self.device, w, h);
            self.rt_shadow = rt_shadow_target(&self.device, w, h);
            self.ao.resize(&self.device, w, h);
            self.ssr.resize(&self.device, w, h);
            self.render_size = [w, h];
        }
        self.post.resize(&self.device, w, h, self.width, self.height);
    }

    /// Only the window.
    pub fn resize_window(&mut self, width: u32, height: u32) {
        if let Some(w) = &mut self.window {
            if width > 0 && height > 0 && (width, height) != (w.config.width, w.config.height) {
                w.config.width = width;
                w.config.height = height;
                w.surface.configure(&self.device, &w.config);
            }
        }
    }

    /// Draws the scene into the window and shows it. A frame the window can't take right now (minimised,
    /// covered, just resized) is skipped quietly; `Ok(false)` says it was skipped.
    pub fn present(&mut self, scene: &Scene) -> Result<bool, String> {
        if self.window.is_none() {
            return Err("this renderer has no window (it was made headless)".into());
        }
        self.draw_offscreen(scene)?;
        self.present_with(true, |_, _, _, _| {})
    }

    /// Shows a frame in the window: the renderer's picture over the whole window (when `show_picture`), then
    /// whatever `overlay` draws on top (an interface: the editor's panels, a game's menus).
    /// The same picture `present_with` would show (the 3D view and the overlay drawn over it), drawn into a picture of
    /// its own instead of the window and read back, for a screenshot that has the interface on it: (width, height,
    /// RGBA). The window isn't drawn this frame.
    pub fn capture_with(&self, overlay: impl FnOnce(&wgpu::Device, &wgpu::Queue, &mut wgpu::CommandEncoder, &wgpu::TextureView)) -> Result<(u32, u32, Vec<u8>), String> {
        let Some(w) = &self.window else { return Err("this renderer has no window (it was made headless)".into()) };
        let (width, height) = (w.config.width.max(1), w.config.height.max(1));
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("hearth capture"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: w.view_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let target = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let picture = self.color.create_view(&wgpu::TextureViewDescriptor::default());
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("capture"),
            layout: &w.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&picture) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&w.sampler) },
            ],
        });
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("hearth capture") });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("hearth capture"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.02, g: 0.02, b: 0.025, a: 1.0 }), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&w.pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.draw(0..3, 0..1);
        }
        overlay(&self.device, &self.queue, &mut encoder, &target);
        self.queue.submit(Some(encoder.finish()));
        let mut rgba = self.read_rgba(&texture)?;
        // a window's picture is often blue-green-red
        if matches!(w.view_format, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb) {
            for px in rgba.as_chunks_mut::<4>().0 {
                px.swap(0, 2);
            }
        }
        Ok((width, height, rgba))
    }

    pub fn present_with(&self, show_picture: bool, overlay: impl FnOnce(&wgpu::Device, &wgpu::Queue, &mut wgpu::CommandEncoder, &wgpu::TextureView)) -> Result<bool, String> {
        let Some(w) = &self.window else { return Err("this renderer has no window (it was made headless)".into()) };
        // Suboptimal (a scaled screen, a window being moved): still drawable; the window is set up again once this
        // frame is shown (never while its picture is held: that's a graphics error that stops the game).
        let mut set_up_again = false;
        let asked = std::time::Instant::now();
        let got = w.surface.get_current_texture();
        self.cpu_note("(processor) waiting for the window's picture", asked.elapsed().as_secs_f32() * 1000.0);
        let frame = match got {
            wgpu::CurrentSurfaceTexture::Success(t) => t,
            wgpu::CurrentSurfaceTexture::Suboptimal(t) => {
                set_up_again = true;
                t
            }
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => return Ok(false),
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                w.surface.configure(&self.device, &w.config);
                return Ok(false);
            }
            wgpu::CurrentSurfaceTexture::Validation => return Err("the window's picture couldn't be got (a graphics error)".into()),
        };
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("hearth present") });
        let target = frame.texture.create_view(&wgpu::TextureViewDescriptor { format: Some(w.view_format), ..Default::default() });
        let picture = self.color.create_view(&wgpu::TextureViewDescriptor::default());
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("present"),
            layout: &w.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&picture) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&w.sampler) },
            ],
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("hearth present"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.02, g: 0.02, b: 0.025, a: 1.0 }), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
                multiview_mask: None,
            });
            if show_picture {
                pass.set_pipeline(&w.pipeline);
                pass.set_bind_group(0, &group, &[]);
                pass.draw(0..3, 0..1);
            }
        }
        overlay(&self.device, &self.queue, &mut encoder, &target);
        let showing = std::time::Instant::now();
        self.queue.submit(Some(encoder.finish()));
        self.queue.present(frame);
        self.cpu_note("(processor) showing it in the window", showing.elapsed().as_secs_f32() * 1000.0);
        if set_up_again {
            w.surface.configure(&self.device, &w.config);
        }
        Ok(true)
    }

    /// How the window shows frames, and the ways it could (for a log: "Fifo of [Fifo, Mailbox]").
    pub fn present_info(&self) -> Option<String> {
        self.window.as_ref().map(|w| format!("{:?} (frames ahead {}) of {:?}", w.config.present_mode, w.config.desired_maximum_frame_latency, w.modes))
    }

    /// Whether frames wait for the screen (no tearing, the default) or go out as fast as they're drawn.
    pub fn set_vsync(&mut self, on: bool) {
        if let Some(w) = &mut self.window {
            let want = if on { wgpu::PresentMode::AutoVsync } else { wgpu::PresentMode::AutoNoVsync };
            if w.config.present_mode != want {
                w.config.present_mode = want;
                w.surface.configure(&self.device, &w.config);
            }
        }
    }

    /// The box around everything in the scene.
    fn scene_bounds(&self, scene: &Scene) -> Option<(Vec3, Vec3)> {
        let mut b: Option<(Vec3, Vec3)> = None;
        let boxes = scene.objects.iter().chain(scene.skinned.iter().map(|s| &s.object)).filter_map(|o| self.meshes.get(&o.mesh).map(|m| (m.bounds, o.transform)));
        let detail_boxes = scene.details.iter().filter_map(|o| self.details.get(&o.detail).map(|d| (d.bounds, o.transform)));
        for ((lo, hi), transform) in boxes.chain(detail_boxes) {
            for k in 0..8 {
                let c = Vec3::new(if k & 1 == 0 { lo.x } else { hi.x }, if k & 2 == 0 { lo.y } else { hi.y }, if k & 4 == 0 { lo.z } else { hi.z });
                let p = transform.transform_point3(c);
                b = Some(match b {
                    Some((a, z)) => (a.min(p), z.max(p)),
                    None => (p, p),
                });
            }
        }
        b
    }

    /// The near sun shadow's view: a box round what's in front of the camera, moved only in whole shadow-map
    /// pixels (so its edges don't crawl as the camera moves). None when the place is small enough for one.
    fn sun_near_view(&self, scene: &Scene) -> Option<Mat4> {
        self.sun_box_view(scene, self.near_shadow_radius)
    }

    /// The middle sun shadow's view: the same, `mid_shadow_radius` round (None when that's 0, as it is unless a
    /// game sets it).
    fn sun_mid_view(&self, _scene: &Scene) -> Option<Mat4> {
        self.mid_now.map(|(m, _)| m)
    }

    /// This frame's middle ring: a fresh view (drawn) every other frame, else the one drawn last frame.
    fn choose_mid(&mut self, scene: &Scene) {
        let fresh = if self.mid_shadow_radius > self.near_shadow_radius { self.sun_box_view(scene, self.mid_shadow_radius) } else { None };
        self.mid_now = match (fresh, self.mid_kept) {
            (None, _) => None,
            (Some(_), Some((kept, 0))) => Some((kept, false)),
            (Some(m), _) => Some((m, true)),
        };
        self.mid_kept = match self.mid_now {
            Some((m, true)) => Some((m, 0)),
            Some((m, false)) => Some((m, 1)),
            None => None,
        };
    }

    fn sun_box_view(&self, scene: &Scene, r: f32) -> Option<Mat4> {
        // the clipmap's rings take the near and middle cascades' place
        if !scene.shadow_cascades || !scene.shadows || (scene.sun_clipmap != SunClipmap::Off && scene.sun.is_some()) {
            return None;
        }
        let sun = scene.sun?;
        let (lo, hi) = self.scene_bounds(scene)?;
        let whole = (hi - lo).length() * 0.5;
        if whole < r * 2.5 {
            return None;
        }
        let cam = scene.camera;
        let ahead = (cam.target - cam.eye).normalize_or(Vec3::Y);
        let centre = cam.eye + ahead * r * 0.5;
        let d = sun.direction.normalize_or(Vec3::NEG_Z);
        let up = if d.z.abs() > 0.99 { Vec3::Y } else { Vec3::Z };
        // Back far enough to catch everything between the sun and here that can cast onto it.
        // (but no farther than can matter: over a land fifty miles wide its depths were too coarse, and all the ground
        // near the camera lay in a faint shadow of its own)
        let back = sun_reach(whole);
        let view = glam::camera::rh::view::look_at_mat4(centre - d * back, centre, up);
        let m = glam::camera::rh::proj::directx::orthographic(-r, r, -r, r, 0.01, back * 2.0) * view;
        let o = m * glam::Vec4::new(0.0, 0.0, 0.0, 1.0);
        let texels = glam::Vec2::new(o.x, o.y) * (SHADOW_SIZE as f32 * 0.5);
        let snap = (texels.round() - texels) / (SHADOW_SIZE as f32 * 0.5);
        Some(Mat4::from_translation(Vec3::new(snap.x, snap.y, 0.0)) * m)
    }

    /// The sun's view: an orthographic box around the whole scene, looking along the sun.
    fn sun_view(&self, scene: &Scene) -> Option<Mat4> {
        let sun = scene.sun?;
        let (lo, hi) = self.scene_bounds(scene)?;
        let centre = (lo + hi) * 0.5;
        let radius = ((hi - lo).length() * 0.5).max(0.01);
        let d = sun.direction.normalize_or(Vec3::NEG_Z);
        let up = if d.z.abs() > 0.99 { Vec3::Y } else { Vec3::Z };
        let eye = centre - d * radius * 2.0;
        let view = glam::camera::rh::view::look_at_mat4(eye, centre, up);
        let proj = glam::camera::rh::proj::directx::orthographic(-radius, radius, -radius, radius, 0.01, radius * 4.0);
        Some(proj * view)
    }

    fn frame_data(&self, scene: &Scene) -> GpuFrame {
        // The stains' spots: each decal box's middle, and half its widest side.
        let mut stains = [[0.0f32; 4]; MAX_STAIN_SPOTS];
        let mut stain_count = 0;
        for d in scene.decals.iter().take(MAX_STAIN_SPOTS) {
            let (scale, _, at) = d.transform.to_scale_rotation_translation();
            stains[stain_count] = [at.x, at.y, at.z, scale.abs().max_element() * 0.5];
            stain_count += 1;
        }
        let mut lights = [GpuLight { pos_range: [0.0; 4], color: [0.0; 4], spot: [0.0; 4], spot_more: [0.0; 4], along: [0.0; 4], across: [0.0; 4] }; MAX_LIGHTS];
        let spot_shadow_layers = spot_shadow_list(scene);
        let point_shadow_slots = point_shadow_list(scene);
        let mut point_view_proj = [[[0.0f32; 4]; 4]; POINT_SHADOWS * 6];
        for (slot, &k) in point_shadow_slots.iter().enumerate() {
            for (face, m) in point_matrices(&scene.lights[k]).iter().enumerate() {
                point_view_proj[slot * 6 + face] = m.to_cols_array_2d();
            }
        }
        let mut spot_view_proj = [[[0.0f32; 4]; 4]; SPOT_SHADOWS];
        for (layer, &k) in spot_shadow_layers.iter().enumerate() {
            spot_view_proj[layer] = spot_matrix(&scene.lights[k]).to_cols_array_2d();
        }
        for (k, (g, l)) in lights.iter_mut().zip(scene.lights.iter().take(MAX_LIGHTS)).enumerate() {
            *g = gpu_light(l);
            if let (Some(_), true) = (l.spot, scene.shadows) {
                if let Some(layer) = spot_shadow_layers.iter().position(|&x| x == k) {
                    g.spot_more[2] = layer as f32 + 1.0;
                }
            }
            if let (None, true) = (l.spot, scene.shadows) {
                if let Some(slot) = point_shadow_slots.iter().position(|&x| x == k) {
                    g.spot_more[3] = slot as f32 + 1.0;
                }
            }
            if let Some(first) = self.atlas_first.get(&k) {
                g.across[3] = *first as f32 + 1.0;
            }
        }
        let (sun_dir, sun_color) = match scene.sun {
            Some(s) => {
                let d = s.direction.normalize_or(Vec3::NEG_Z);
                ([d.x, d.y, d.z, 0.0], [s.color[0] * s.intensity, s.color[1] * s.intensity, s.color[2] * s.intensity, 1.0])
            }
            None => ([0.0, 0.0, -1.0, 0.0], [0.0; 4]),
        };
        let e = scene.camera.eye;
        // Drawn a fraction of a pixel off each frame when TAA is on (post.rs `jitter`).
        let vp = self.post.jitter(&scene.post, self.render_size[0], self.render_size[1]) * scene.camera.view_proj(self.width as f32 / self.height as f32);
        let light = if scene.shadows { self.sun_view(scene) } else { None };
        let near = if light.is_some() { self.sun_near_view(scene) } else { None };
        let mid = if light.is_some() { self.sun_mid_view(scene) } else { None };
        let sky = scene.sky;
        // The physical sky lights the scene with its own colours, straight up and at the horizon.
        let to_sun = scene.sun.map(|s| -s.direction.normalize_or(Vec3::NEG_Z)).unwrap_or(Vec3::new(0.3, 0.2, 0.9).normalize());
        let sky_colours = match sky {
            Some(s) if s.physical => {
                let up = atmosphere::atmosphere(Vec3::Z, to_sun);
                let mut around = Vec3::ZERO;
                for k in 0..8 {
                    let a = k as f32 / 8.0 * std::f32::consts::TAU;
                    around += atmosphere::atmosphere(Vec3::new(a.cos(), a.sin(), 0.08).normalize(), to_sun);
                }
                (up.to_array(), (around / 8.0).to_array(), s.ground)
            }
            Some(s) => (s.zenith, s.horizon, s.ground),
            None => ([0.0; 3], [0.0; 3], [0.0; 3]),
        };
        let c3 = |c: [f32; 3], on: bool| [c[0], c[1], c[2], if on { 1.0 } else { 0.0 }];
        GpuFrame {
            view_proj: vp.to_cols_array_2d(),
            inv_view_proj: vp.inverse().to_cols_array_2d(),
            light_view_proj: light.unwrap_or(Mat4::IDENTITY).to_cols_array_2d(),
            camera: [e.x, e.y, e.z, 1.0],
            sun_dir,
            sun_color,
            ambient: [scene.ambient[0], scene.ambient[1], scene.ambient[2], 0.0],
            counts: [scene.lights.len().min(MAX_LIGHTS) as f32, scene.exposure, if self.rt.is_some() && scene.ray_tracing && scene.shadows { scene.lights.len().min(rt::TRACED_LAMPS) as f32 } else { 0.0 }, 0.0],
            sky_zenith: c3(sky_colours.0, sky.is_some()),
            sky_horizon: c3(sky_colours.1, sky.is_some()),
            // w: 1 for the physical sky; the stars' brightness rides along in rays_more.y.
            sky_ground: [sky_colours.2[0], sky_colours.2[1], sky_colours.2[2], if sky.is_some_and(|s| s.physical) { 1.0 } else { 0.0 }],
            shadow: [if light.is_some() { 1.0 } else { 0.0 }, 0.0015, 1.0 / SHADOW_SIZE as f32, if scene.post.ao > 0.0 { 1.0 } else { 0.0 }],
            rays: match (scene.god_rays, scene.sun) {
                (Some(g), Some(_)) => [g.density.max(0.0), g.steps.clamp(1, 128) as f32, g.toward_sun.clamp(-0.95, 0.95), g.strength.max(0.0)],
                _ => [0.0; 4],
            },
            rays_more: [scene.god_rays.map(|g| g.distance.max(0.1)).unwrap_or(0.0), sky.map(|s| s.stars).unwrap_or(0.0), to_sun.x, if self.rt.is_some() && scene.ray_tracing && scene.shadows && scene.sun.is_some() { 1.0 } else { 0.0 }],
            fog: scene.fog.map(|f| [f.density.max(0.0), f.height_falloff.max(0.0), f.base_height, f.max.clamp(0.0, 1.0)]).unwrap_or([0.0; 4]),
            fog_color: scene.fog.map(|f| [f.color[0], f.color[1], f.color[2], f.sun_glow.max(0.0)]).unwrap_or([0.0; 4]),
            sky_more: [sky.map(|s| s.clouds.clamp(0.0, 1.0)).unwrap_or(0.0), scene.time, sky.map(|s| s.moon.max(0.0)).unwrap_or(0.0), 0.0],
            sun_near_view_proj: near.unwrap_or(Mat4::IDENTITY).to_cols_array_2d(),
            // The bias is in the box's depth: about 10 cm of it.
            cascade: match (near, self.scene_bounds(scene)) {
                (Some(_), Some((lo, hi))) => [1.0, 0.1 / (sun_reach((hi - lo).length() * 0.5) * 2.0 + 0.01), self.near_shadow_radius * 1.4, 0.0],
                _ => [0.0; 4],
            },
            spot_view_proj,
            point_view_proj,
            lights,
            stains,
            stain_count: [stain_count as f32, 0.0, 0.0, 0.0],
            weather: { let w = scene.weather; [w.wetness.clamp(0.0, 1.0), w.snow.clamp(0.0, 1.0), w.dirt.clamp(0.0, 1.0), w.puddles.clamp(0.0, 1.0)] },
            wind: scene.wind.extend(scene.time).to_array(),
            cluster: {
                let f = (scene.camera.target - scene.camera.eye).normalize_or(Vec3::Y);
                [f.x, f.y, f.z, clusters::depth_range(&scene.camera).0]
            },
            cluster_more: [clusters::depth_range(&scene.camera).1, self.render_size[0] as f32, self.render_size[1] as f32, if scene.lights.len() > MAX_LIGHTS { 1.0 } else { 0.0 }],
            mirror: [0.0; 4],
            probes: {
                let mut out = [[0.0f32; 4]; probes::MAX_PROBES];
                for (k, p) in scene.probes.iter().enumerate().take(probes::MAX_PROBES) {
                    out[k] = [p.position.x, p.position.y, p.position.z, if self.probes.captured[k] == Some(*p) { p.radius.max(0.01) } else { 0.0 }];
                }
                out
            },
            probe_count: [scene.probes.len().min(probes::MAX_PROBES) as f32, (probes::PROBE_MIPS - 1) as f32, 0.0, 0.0],
            plain_view_proj: scene.camera.view_proj(self.width as f32 / self.height.max(1) as f32).to_cols_array_2d(),
            prev_view_proj: self.prev_view_proj.unwrap_or_else(|| scene.camera.view_proj(self.width as f32 / self.height.max(1) as f32)).to_cols_array_2d(),
            vt: self.vt.as_ref().map(|v| [v.cache.area.min.x, v.cache.area.min.y, v.cache.area.size.x, v.cache.area.size.y]).unwrap_or([0.0; 4]),
            sun_mid_view_proj: mid.unwrap_or(Mat4::IDENTITY).to_cols_array_2d(),
            cascade_mid: match (mid, self.scene_bounds(scene)) {
                (Some(_), Some((lo, hi))) => [1.0, 0.15 / (sun_reach((hi - lo).length() * 0.5) * 2.0 + 0.01), self.mid_shadow_radius * 1.4, 0.0],
                _ => [0.0; 4],
            },
            vt_more: self.vt.as_ref().map(|v| [v.cache.pages as f32, v.cache.mips as f32, 1.0, v.cache.cache_pages as f32]).unwrap_or([0.0; 4]),
            gi: {
                let b = self.gi_grid.base;
                [b.x as f32, b.y as f32, b.z as f32, self.gi_grid.spacing()]
            },
            gi_more: {
                let d = self.gi_grid.dims();
                [d[0] as f32, d[1] as f32, d[2] as f32, if self.gi_setting != GiVolume::Off && self.gi_grid.ready() > 0 { 1.0 } else { 0.0 }]
            },
            clip_view_proj: {
                let mut m = [[[0.0f32; 4]; 4]; clipmap::MAX_LEVELS];
                for (k, v) in self.clip_views.iter().take(clipmap::MAX_LEVELS).enumerate() {
                    m[k] = v.to_cols_array_2d();
                }
                m
            },
            clip_info: if self.clip_setting != SunClipmap::Off && !self.clip_views.is_empty() {
                [self.clip_views.len() as f32, self.clip_setting.first(), self.clip_setting.size() as f32, clipmap::DEPTH]
            } else {
                [0.0; 4]
            },
            froxel: if scene.volumetric.quality != FogQuality::Off && self.fog_pass.quality() == scene.volumetric.quality {
                [1.0, scene.volumetric.quality.dims()[2] as f32, fog::FOG_NEAR, scene.volumetric.distance.max(fog::FOG_NEAR * 4.0)]
            } else {
                [0.0; 4]
            },
        }
    }

    /// A thing's numbers for the shader.
    fn object_data(&self, transform: &Mat4, prev: &Mat4, m: &Material, bones: Option<&[Mat4]>) -> GpuObject {
        GpuObject {
            model: transform.to_cols_array_2d(),
            normal: transform.inverse().transpose().to_cols_array_2d(),
            color: m.color,
            params: [m.metallic, m.roughness, if m.normal_map.is_some() { 1.0 } else { 0.0 }, if bones.is_some() { 1.0 } else { 0.0 }],
            emissive: [m.emissive[0], m.emissive[1], m.emissive[2], if m.occlusion_in_red && m.metal_rough_map.is_some() { 1.0 } else { 0.0 }],
            wear: [m.uv_scale.max(0.0), m.normal_strength, m.yellowing.clamp(0.0, 1.0), m.damp.clamp(0.0, 1.0)],
            more: [if m.fade_under_stains { 1.0 } else { 0.0 }, m.damp_height.max(0.0), m.damp_softness.clamp(0.01, 1.0), if m.sheltered || bones.is_some() { 1.0 } else { 0.0 }],
            relief: [m.height_scale.max(0.0), if m.height_map.is_some() { 1.0 } else { 0.0 }, m.ground_blend.max(0.0), if self.ground_now.is_some() { 1.0 } else { 0.0 }],
            ground: self.ground_now.map(|g| [g.min[0], g.min[1], g.size[0].max(0.001), g.size[1].max(0.001)]).unwrap_or([0.0, 0.0, 1.0, 1.0]),
            // no height map: flat at the lowest (the white stand-in reads as 1)
            motion: [m.sway.max(0.0), m.alpha_cutoff.clamp(0.0, 1.0), match m.kind {
                MaterialKind::Toon => m.clear_coat.clamp(0.0, 2.0),
                MaterialKind::Cloth | MaterialKind::Strands | MaterialKind::Skin => m.through.clamp(0.0, 1.0),
                _ => 0.0,
            }, if m.kind == MaterialKind::Toon { m.painted_detail.clamp(0.0, 1.0) } else { 0.0 }],
            prev_model: prev.to_cols_array_2d(),
            kind: [m.kind as u32 as f32, if m.kind == MaterialKind::Toon { if m.ink { 1.0 } else { 0.0 } } else { m.clear_coat.clamp(0.0, 1.0) }, if m.occlusion_map.is_some() { 1.0 } else { 0.0 }, if m.virtual_texture { 1.0 } else { 0.0 }],
            scatter: match (m.kind, m.shade) {
                (MaterialKind::Toon, Some(c)) => [c[0], c[1], c[2], if m.through > 0.0 { 3.0 } else { 2.0 }],
                _ => [m.scatter[0], m.scatter[1], m.scatter[2], if m.displace && m.height_map.is_some() { 1.0 } else { 0.0 }],
            },
            dye: m.dye.map(|d| [d.from[0], d.from[1], d.from[2], if matches!(d.to, DyeTo::Person(_)) { 0.0 } else { d.how as u32 as f32 }]).unwrap_or([0.0; 4]),
            dye_to: match m.dye.map(|d| d.to) {
                Some(DyeTo::Color(c)) => [c[0], c[1], c[2], -1.0],
                Some(DyeTo::Person(k)) => [k as f32, 0.0, 0.0, 0.0],
                None => [0.0, 0.0, 0.0, -1.0],
            },
            ground_z: self.ground_now.map(|g| [g.heights[0], if g.height.is_some() { g.heights[1] } else { g.heights[0] }, 0.0, 0.0]).map(|z| [z[0], z[1], m.lies_on.max(0.0), 0.0]).unwrap_or([0.0, 0.0, m.lies_on.max(0.0), 0.0]),
        }
    }

    fn group_key(&self, m: &Material, anim: Option<BakedAnimId>) -> GroupKey {
        GroupKey([m.texture, m.normal_map, m.metal_rough_map, m.emissive_map, m.height_map, m.occlusion_map, self.ground_now.map(|g| g.color), self.ground_now.and_then(|g| g.height)], anim)
    }

    /// A thing's binding: its pictures, and `buffer` (its numbers at the offset it's drawn with; bones for a skinned
    /// one).
    fn object_group_with(&self, buffer: &wgpu::Buffer, m: &Material, bones: Option<&wgpu::Buffer>, anim: Option<BakedAnimId>) -> Result<wgpu::BindGroup, String> {
        let anim_view = match anim {
            Some(a) => self.baked.get(&a).ok_or_else(|| format!("a crowd uses baked animation {a:?}, which isn't on the graphics card"))?,
            None => &self.no_anim,
        };
        let get = |t: Option<TextureId>, missing: &'static str| -> Result<&wgpu::TextureView, String> {
            match t {
                Some(t) => self.textures.get(&t).ok_or_else(|| format!("a material uses texture {t:?}, which isn't on the graphics card")),
                None => Ok(if missing == "flat" { &self.flat } else { &self.white }),
            }
        };
        let view = get(m.texture, "white")?;
        let normal = get(m.normal_map, "flat")?;
        let metal_rough = get(m.metal_rough_map, "white")?;
        let glow = get(m.emissive_map, "white")?;
        let height = get(m.height_map, "white")?;
        let occlusion = get(m.occlusion_map, "white")?;
        let ground_color = get(self.ground_now.map(|g| g.color), "white")?;
        let ground_height = get(self.ground_now.and_then(|g| g.height), "white")?;
        let bones_binding = bones.unwrap_or(&self.no_bones).as_entire_binding();
        Ok(self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("object"),
            layout: &self.object_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer, offset: 0, size: wgpu::BufferSize::new(std::mem::size_of::<GpuObject>() as u64) }) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(normal) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(metal_rough) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(glow) },
                wgpu::BindGroupEntry { binding: 6, resource: bones_binding },
                wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::TextureView(height) },
                wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::TextureView(ground_color) },
                wgpu::BindGroupEntry { binding: 9, resource: wgpu::BindingResource::TextureView(ground_height) },
                wgpu::BindGroupEntry { binding: 10, resource: wgpu::BindingResource::TextureView(occlusion) },
                wgpu::BindGroupEntry { binding: 11, resource: wgpu::BindingResource::TextureView(anim_view) },
            ],
        }))
    }

    /// Everything to draw this frame: (vertices, indices, index count, object bind group).
    fn items(&self, scene: &Scene) -> Result<Vec<Item>, String> {
        let mut items = Vec::with_capacity(scene.objects.len() + scene.details.len());
        // Room in the shared buffer for every thing this frame (made bigger, and the bindings made again, only when
        // it's too small).
        let mut pool = self.object_pool.lock().unwrap_or_else(|e| e.into_inner());
        let align = self.device.limits().min_uniform_buffer_offset_alignment.max(1) as u64;
        let size = std::mem::size_of::<GpuObject>() as u64;
        pool.stride = size.div_ceil(align) * align;
        let wanted = (scene.objects.len() + scene.skinned.len() + scene.details.len() + scene.instanced.len() + scene.crowds.draws.len()) as u64;
        if pool.buffer.is_none() || pool.capacity < wanted.max(1) {
            let capacity = wanted.max(256).next_power_of_two();
            pool.buffer = Some(self.device.create_buffer(&wgpu::BufferDescriptor { label: Some("objects"), size: capacity * pool.stride, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false }));
            pool.capacity = capacity;
            pool.groups.clear();
            pool.skinned_groups.clear();
        }
        if pool.groups.len() > 8192 {
            pool.groups.clear();
        }
        if pool.skinned_groups.len() > 16384 {
            pool.skinned_groups.clear();
        }
        pool.data.clear();
        let buffer = pool.buffer.clone().expect("made above");
        // one thing's numbers into the shared buffer and its binding (kept for its pictures): (binding, offset)
        let place = |pool: &mut ObjectPool, transform: &Mat4, prev: &Mat4, m: &Material, crowd: Option<CrowdDraw>| -> Result<(wgpu::BindGroup, u32), String> {
            let offset = pool.data.len() as u64;
            let mut data = self.object_data(transform, prev, m, None);
            // a crowd's copies: their baked clips (2) or their impostor pictures (3)
            data.params[3] = match crowd {
                Some(CrowdDraw::Baked(_)) => 2.0,
                Some(CrowdDraw::Impostor) => 3.0,
                None => data.params[3],
            };
            // (a crowd's people each in their own colours: rows under their clips)
            if let (Some(CrowdDraw::Baked(a)), Some(Dye { how, to: DyeTo::Person(_), .. })) = (crowd, m.dye) {
                if let Some(first) = self.color_rows.get(&a) {
                    data.dye[3] = how as u32 as f32;
                    data.dye_to[3] = *first as f32;
                }
            }
            pool.data.extend_from_slice(bytemuck::bytes_of(&data));
            pool.data.resize((offset + pool.stride) as usize, 0);
            let anim = match crowd {
                Some(CrowdDraw::Baked(a)) => Some(a),
                _ => None,
            };
            let key = self.group_key(m, anim);
            let group = match pool.groups.get(&key) {
                Some(g) => g.clone(),
                None => {
                    let g = self.object_group_with(&buffer, m, None, anim)?;
                    pool.groups.insert(key, g.clone());
                    g
                }
            };
            Ok((group, offset as u32))
        };
        let eye = scene.camera.eye;
        let far = |t: &Mat4, (lo, hi): (Vec3, Vec3)| t.transform_point3((lo + hi) * 0.5).distance(eye);
        let ball = |t: &Mat4, (lo, hi): (Vec3, Vec3)| {
            let (scale, _, _) = t.to_scale_rotation_translation();
            Some((t.transform_point3((lo + hi) * 0.5), (hi - lo).length() * 0.5 * scale.abs().max_element()))
        };
        let mut seen: HashMap<MeshId, u32> = HashMap::new();
        for o in &scene.objects {
            let mesh = self.meshes.get(&o.mesh).ok_or_else(|| format!("a thing in the scene uses mesh {:?}, which isn't on the graphics card", o.mesh))?;
            // Displaced up close: its finer mesh, pushed by its height map; farther, the mesh as it is (and parallax).
            let fine = if self.wants_fine(o, eye) { self.fine.get(&o.mesh) } else { None };
            let mesh = fine.unwrap_or(mesh);
            let mut material = o.material;
            material.displace = fine.is_some();
            let o = &Object { material, ..*o };
            // Where it was last frame: the same mesh's same turn in the list (the scene's order is the world's).
            let n = seen.entry(o.mesh).or_insert(0);
            let prev = self.prev_places.get(&(o.mesh, *n)).copied().unwrap_or(o.transform);
            *n += 1;
            let (group, offset) = place(&mut pool, &o.transform, &prev, &o.material, None)?;
            items.push(Item { vb: mesh.vertices.clone(), skin: mesh.skin.clone(), ib: mesh.indices.clone(), count: mesh.count, group, offset, two_sided: o.material.double_sided, no_shadow: o.material.no_shadow, far_copies: false, opaque: o.material.color[3] >= 0.999, far: far(&o.transform, mesh.bounds), places: self.one_place.clone(), copies: 1, first: 0, culled: None, near_culled: None, shader: o.material.shader, ball: ball(&o.transform, mesh.bounds) });
        }
        let mut posed: Vec<(&[Mat4], usize)> = Vec::new();
        for s in &scene.skinned {
            let o = &s.object;
            let mesh = self.meshes.get(&o.mesh).ok_or_else(|| format!("a thing in the scene uses mesh {:?}, which isn't on the graphics card", o.mesh))?;
            // its skeleton: the same buffer as another part's that has the same pose (a character's parts mostly do;
            // they come one after another)
            let skeleton = match posed.iter().rev().take(24).find(|(b, _)| *b == s.bones.as_slice()) {
                Some((_, k)) => *k,
                None => {
                    let k = posed.len();
                    if pool.skeletons.len() == k {
                        pool.skeletons.push(self.device.create_buffer(&wgpu::BufferDescriptor { label: Some("skeleton"), size: (MAX_BONES * std::mem::size_of::<Mat4>()) as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false }));
                    }
                    self.queue.write_buffer(&pool.skeletons[k], 0, bytemuck::cast_slice(&s.bones[..s.bones.len().min(MAX_BONES)]));
                    posed.push((s.bones.as_slice(), k));
                    k
                }
            };
            let offset = pool.data.len() as u64;
            pool.data.extend_from_slice(bytemuck::bytes_of(&self.object_data(&o.transform, &o.transform, &o.material, Some(&s.bones))));
            let room = (offset + pool.stride) as usize;
            pool.data.resize(room, 0);
            let key = (self.group_key(&o.material, None), skeleton);
            let group = match pool.skinned_groups.get(&key) {
                Some(g) => g.clone(),
                None => {
                    let g = self.object_group_with(&buffer, &o.material, Some(&pool.skeletons[skeleton]), None)?;
                    pool.skinned_groups.insert(key, g.clone());
                    g
                }
            };
            let offset = offset as u32;
            items.push(Item { vb: mesh.vertices.clone(), skin: mesh.skin.clone(), ib: mesh.indices.clone(), count: mesh.count, group, offset, two_sided: o.material.double_sided, no_shadow: o.material.no_shadow, far_copies: false, opaque: o.material.color[3] >= 0.999, far: far(&o.transform, mesh.bounds), places: self.one_place.clone(), copies: 1, first: 0, culled: None, near_culled: None, shader: o.material.shader, ball: None });
        }
        // Detail models: the pieces for this camera (full detail near, far fewer triangles far away), picked on the
        // graphics card (cut_details) or, as the fallback, here.
        let pixels_per_unit = self.render_size[1] as f32 * 0.5 / (scene.camera.fov.to_radians() * 0.5).tan();
        for (k, o) in scene.details.iter().enumerate() {
            let d = self.details.get(&o.detail).ok_or_else(|| format!("a thing in the scene uses detail model {:?}, which isn't on the graphics card", o.detail))?;
            if let Some(lists) = self.detail_lists.get(&k).filter(|_| self.detail_on_gpu) {
                if lists.triangles == 0 {
                    continue;
                }
                let (group, offset) = place(&mut pool, &o.transform, &o.transform, &o.material, None)?;
                let shadow = lists.shadow.as_ref().map(|(a, _)| (self.one_place.clone(), a.clone()));
                items.push(Item { vb: d.vertices.clone(), skin: d.skin.clone(), ib: lists.out.clone(), count: lists.triangles * 3, group, offset, two_sided: o.material.double_sided, no_shadow: o.material.no_shadow, far_copies: false, opaque: o.material.color[3] >= 0.999, far: far(&o.transform, d.bounds), places: self.one_place.clone(), copies: 1, first: 0, culled: Some((self.one_place.clone(), lists.args.clone())), near_culled: shadow, shader: o.material.shader, ball: ball(&o.transform, d.bounds) });
                continue;
            }
            let camera = o.transform.inverse().transform_point3(scene.camera.eye);
            let indices = d.indices_of(&d.cut(camera.to_array(), pixels_per_unit, o.max_pixels.max(0.05)));
            if indices.is_empty() {
                continue;
            }
            let ib = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("detail indices"), contents: bytemuck::cast_slice(&indices), usage: wgpu::BufferUsages::INDEX });
            let (group, offset) = place(&mut pool, &o.transform, &o.transform, &o.material, None)?;
            items.push(Item { vb: d.vertices.clone(), skin: d.skin.clone(), ib, count: indices.len() as u32, group, offset, two_sided: o.material.double_sided, no_shadow: o.material.no_shadow, far_copies: false, opaque: o.material.color[3] >= 0.999, far: far(&o.transform, d.bounds), places: self.one_place.clone(), copies: 1, first: 0, culled: None, near_culled: None, shader: o.material.shader, ball: ball(&o.transform, d.bounds) });
        }
        // Many copies of a mesh: the ones in view, culled and counted on the card (cull_instanced).
        for (k, inst) in scene.instanced.iter().enumerate() {
            let mesh = self.meshes.get(&inst.mesh).ok_or_else(|| format!("instanced copies use mesh {:?}, which isn't on the graphics card", inst.mesh))?;
            let Some(set) = self.instance_sets.get(&inst.set) else { return Err(format!("instanced copies use set {:?}, which isn't on the graphics card", inst.set)) };
            let Some(c) = self.culled.get(&k) else { continue };
            if set.count == 0 {
                continue;
            }
            let (group, offset) = place(&mut pool, &Mat4::IDENTITY, &Mat4::IDENTITY, &inst.material, inst.crowd)?;
            items.push(Item { vb: mesh.vertices.clone(), skin: mesh.skin.clone(), ib: mesh.indices.clone(), count: mesh.count, group, offset, two_sided: inst.material.double_sided, no_shadow: inst.material.no_shadow, far_copies: inst.min_distance > 0.0, opaque: inst.material.color[3] >= 0.999, far: 0.0, places: set.src.clone(), copies: set.count, first: 0, culled: Some((c.dst.clone(), c.args.clone())), near_culled: self.near_culled.get(&k).map(|n| (n.dst.clone(), n.args.clone())), shader: inst.material.shader, ball: None });
        }
        // Crowds: every one's place in one buffer, sent once; whoever's in view was picked already.
        if let (Some((places, _)), false) = (&self.crowd_places, scene.crowds.draws.is_empty()) {
            for d in &scene.crowds.draws {
                let Some(mesh) = self.meshes.get(&d.mesh).filter(|_| d.count > 0 && (d.first + d.count) as usize <= scene.crowds.places.len()) else { continue };
                let (group, offset) = place(&mut pool, &Mat4::IDENTITY, &Mat4::IDENTITY, &d.material, Some(d.moves))?;
                items.push(Item { vb: mesh.vertices.clone(), skin: mesh.skin.clone(), ib: mesh.indices.clone(), count: mesh.count, group, offset, two_sided: d.material.double_sided, no_shadow: d.material.no_shadow, far_copies: d.far, opaque: d.material.color[3] >= 0.999, far: 0.0, places: places.clone(), copies: d.count, first: d.first, culled: None, near_culled: None, shader: d.material.shader, ball: None });
            }
        }
        if !pool.data.is_empty() {
            self.queue.write_buffer(&buffer, 0, &pool.data);
        }
        Ok(items)
    }

    /// Culls each instanced mesh's copies to the ones the camera sees, on the card (before anything is drawn).
    fn cull_instanced(&mut self, scene: &Scene, encoder: &mut wgpu::CommandEncoder) {
        let people = &scene.crowds.places;
        if !people.is_empty() {
            if self.crowd_places.as_ref().is_none_or(|b| b.1 < people.len()) {
                let room = (people.len() * 3 / 2).next_multiple_of(1024);
                self.crowd_places = Some((self.device.create_buffer(&wgpu::BufferDescriptor { label: Some("crowds"), size: room as u64 * 64, usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false }), room));
            }
            let data: Vec<[[f32; 4]; 4]> = people.iter().map(|m| m.to_cols_array_2d()).collect();
            if let Some((b, _)) = &self.crowd_places {
                self.queue.write_buffer(b, 0, bytemuck::cast_slice(&data));
            }
        }
        self.culled.retain(|k, _| *k < scene.instanced.len());
        self.near_culled.retain(|k, _| *k < scene.instanced.len());
        if scene.instanced.is_empty() {
            return;
        }
        let vp = scene.camera.view_proj(self.width as f32 / self.height.max(1) as f32);
        let planes = instancing::frustum_planes(vp).map(|p| p.to_array());
        // the near sun shadow's box, at its sides only (what's behind its near plane still casts into it)
        let near_planes = self.sun_near_view(scene).filter(|_| scene.shadows && scene.sun.is_some()).map(|m| {
            let mut p = instancing::frustum_planes(m).map(|p| p.to_array());
            p[4] = [0.0, 0.0, 0.0, 1.0];
            p[5] = [0.0, 0.0, 0.0, 1.0];
            p
        });
        if near_planes.is_none() {
            self.near_culled.clear();
        }
        let mut pass_groups = Vec::new();
        for (k, inst) in scene.instanced.iter().enumerate() {
            let (Some(mesh), Some(set)) = (self.meshes.get(&inst.mesh), self.instance_sets.get(&inst.set)) else { continue };
            if set.count == 0 {
                continue;
            }
            if self.culled.get(&k).map(|c| c.count != set.count).unwrap_or(true) {
                self.culled.insert(k, instancing::new_culled(&self.device, set.count));
            }
            let Some(c) = self.culled.get(&k) else { continue };
            let (lo, hi) = mesh.bounds;
            let center = (lo + hi) * 0.5;
            let u = instancing::Cull { planes, center_radius: center.extend((hi - lo).length() * 0.5).to_array(), eye_max: scene.camera.eye.extend(inst.max_distance.max(0.0)).to_array(), near: [inst.min_distance.max(0.0), 0.0, 0.0, 0.0], count: [set.count, mesh.count, 0, 0] };
            self.queue.write_buffer(&c.uniform, 0, bytemuck::bytes_of(&u));
            self.queue.write_buffer(&c.args, 0, bytemuck::cast_slice(&[mesh.count, 0u32, 0, 0, 0]));
            let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("instances: cull"),
                layout: &self.cull_pass.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: c.uniform.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: set.src.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 2, resource: c.dst.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 3, resource: c.args.as_entire_binding() },
                ],
            });
            pass_groups.push((group, set.count));
            // and into the near shadow's list (far copies never cast shadows: none for them)
            if let Some(np) = near_planes.filter(|_| inst.min_distance <= 0.0) {
                if self.near_culled.get(&k).map(|c| c.count != set.count).unwrap_or(true) {
                    self.near_culled.insert(k, instancing::new_culled(&self.device, set.count));
                }
                let Some(c) = self.near_culled.get(&k) else { continue };
                let u = instancing::Cull { planes: np, ..u };
                self.queue.write_buffer(&c.uniform, 0, bytemuck::bytes_of(&u));
                self.queue.write_buffer(&c.args, 0, bytemuck::cast_slice(&[mesh.count, 0u32, 0, 0, 0]));
                let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("instances: cull for the near shadow"),
                    layout: &self.cull_pass.layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: c.uniform.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 1, resource: set.src.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 2, resource: c.dst.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 3, resource: c.args.as_entire_binding() },
                    ],
                });
                pass_groups.push((group, set.count));
            } else {
                self.near_culled.remove(&k);
            }
        }
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("hearth instances: cull"), timestamp_writes: None });
        pass.set_pipeline(&self.cull_pass.pipeline);
        for (g, n) in &pass_groups {
            pass.set_bind_group(0, g, &[]);
            pass.dispatch_workgroups(n.div_ceil(64), 1, 1);
        }
    }

    /// A material shader from the game's WGSL: it defines `fn hearth_surface(s: Surface) -> Surface`, which gets the
    /// surface as the material made it (albedo, alpha, rough, metallic, emissive, normal, world, uv, time) and gives
    /// it back changed, before it's lit (lava that glows by its cracks, scrolling signs, rust spreading). It's put in
    /// the built-in shader, so it's lit, shadowed and fogged like everything else. Err says what's wrong with it.
    pub fn add_material_shader(&mut self, code: &str) -> Result<MaterialShaderId, String> {
        let source = material_shader_source(code)?;
        let scope = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let module = self.device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("material shader"), source: wgpu::ShaderSource::Wgsl(source.into()) });
        let buffers = vertex_layouts();
        let make = |label: &str, writes_depth: bool| {
            self.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&self.pbr_layout),
                vertex: wgpu::VertexState { module: &module, entry_point: Some("vs_main"), compilation_options: Default::default(), buffers: &buffers },
                fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some("fs_main"), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format: HDR, blend: Some(wgpu::BlendState::ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL })] }),
                primitive: wgpu::PrimitiveState { cull_mode: Some(wgpu::Face::Back), ..Default::default() },
                depth_stencil: Some(wgpu::DepthStencilState { format: DEPTH, depth_write_enabled: Some(writes_depth), depth_compare: Some(wgpu::CompareFunction::LessEqual), stencil: Default::default(), bias: Default::default() }),
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let solid = make("material shader", true);
        let see = make("material shader see-through", false);
        if let Some(err) = pollster::block_on(scope.pop()) {
            return Err(format!("the material shader has a mistake: {err}"));
        }
        let id = MaterialShaderId(self.next_id());
        self.material_shaders.insert(id, (solid, see));
        self.kept.material_shaders.insert(id.0, code.to_string());
        Ok(id)
    }

    /// Puts a set of copies' places on the graphics card (trees, grass, rocks: a million is fine): drawn wherever
    /// `Scene::instanced` names it, only the ones in view.
    pub fn add_instances(&mut self, places: &[Mat4]) -> Result<InstancesId, String> {
        if places.len() > instancing::MAX_COPIES {
            return Err(format!("{} copies is more than a set can hold ({}); split them into sets (by area, say)", places.len(), instancing::MAX_COPIES));
        }
        let id = InstancesId(self.next_id());
        self.instance_sets.insert(id, instancing::new_set(&self.device, places));
        self.kept.instances.insert(id.0, places.to_vec());
        Ok(id)
    }

    /// Replaces a set's places (the same number: moved in place; a different number: made again).
    pub fn update_instances(&mut self, id: InstancesId, places: &[Mat4]) -> Result<(), String> {
        let set = self.instance_sets.get(&id).ok_or("that set of copies isn't on the graphics card")?;
        if set.count as usize == places.len() && !places.is_empty() {
            let data: Vec<[[f32; 4]; 4]> = places.iter().map(|m| m.to_cols_array_2d()).collect();
            self.queue.write_buffer(&set.src, 0, bytemuck::cast_slice(&data));
        } else {
            self.instance_sets.insert(id, instancing::new_set(&self.device, places));
        }
        self.kept.instances.insert(id.0, places.to_vec());
        Ok(())
    }

    /// A crowd's clips, baked (`crowd::BakedFrames`): its copies play them on the card, each from its own start
    /// and at its own speed (`Instanced::crowd`, `crowd::crowd_place`), with no bones sent per copy.
    pub fn add_baked_animation(&mut self, frames: &BakedFrames) -> Result<BakedAnimId, String> {
        frames.check(self.device.limits().max_texture_dimension_2d)?;
        let id = BakedAnimId(self.next_id());
        self.baked.insert(id, crowd::upload(&self.device, &self.queue, frames));
        if !frames.colors.is_empty() {
            self.color_rows.insert(id, frames.rows());
        }
        self.kept.baked.insert(id.0, frames.clone());
        Ok(id)
    }

    pub fn remove_baked_animation(&mut self, id: BakedAnimId) {
        self.baked.remove(&id);
        self.color_rows.remove(&id);
        self.kept.baked.remove(&id.0);
    }

    pub fn remove_instances(&mut self, id: InstancesId) {
        self.instance_sets.remove(&id);
        self.kept.instances.remove(&id.0);
    }

    /// Draws items into a pass. Copies (trees, grass) are always the ones the cull kept, near and far meshes as the
    /// camera sees them: shadows, probes and reflections drawing every copy of a million-tree forest at full detail
    /// cost a hundred times the picture itself (Iron Horizon, Dec 7). `all_copies` is kept for callers that ask; it
    /// only matters for copies that weren't culled.
    fn draw_items<'a>(pass: &mut wgpu::RenderPass<'_>, items: impl IntoIterator<Item = &'a Item>, all_copies: bool) {
        Renderer::draw_items_as(pass, items, all_copies, false);
    }

    /// `near_shadow`: copies drawn from their near-shadow lists (`near_culled`).
    fn draw_items_as<'a>(pass: &mut wgpu::RenderPass<'_>, items: impl IntoIterator<Item = &'a Item>, all_copies: bool, near_shadow: bool) {
        // the callers asking for every copy are the shadow, probe and reflection passes: far copies are left out of them
        let shadow_like = all_copies;
        let mut n = 0u64;
        for it in items {
            if shadow_like && it.far_copies {
                continue;
            }
            n += 1;
            pass.set_bind_group(1, &it.group, &[it.offset]);
            pass.set_vertex_buffer(0, it.vb.slice(..));
            pass.set_vertex_buffer(1, it.skin.slice(..));
            pass.set_index_buffer(it.ib.slice(..), wgpu::IndexFormat::Uint32);
            let culled = if near_shadow && it.near_culled.is_some() { &it.near_culled } else { &it.culled };
            match culled {
                Some((dst, args)) => {
                    pass.set_vertex_buffer(2, dst.slice(..));
                    pass.draw_indexed_indirect(args, 0);
                }
                None => {
                    pass.set_vertex_buffer(2, it.places.slice(..));
                    pass.draw_indexed(0..it.count, 0, it.first..it.first + it.copies);
                }
            }
        }
        DRAW_CALLS.fetch_add(n, std::sync::atomic::Ordering::Relaxed);
    }

    /// Draws the scene's depth from one light's view into one layer of a shadow map.
    fn shadow_view(&self, encoder: &mut wgpu::CommandEncoder, map: &wgpu::Texture, layer: usize, slot: usize, m: Mat4, items: &[Item]) {
        self.queue.write_buffer(&self.spot_views[slot], 0, bytemuck::cast_slice(&m.to_cols_array()));
        let view = map.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2), base_array_layer: layer as u32, array_layer_count: Some(1), ..Default::default() });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("hearth light shadow"),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &view, depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }), stencil_ops: None }),
            occlusion_query_set: None,
            timestamp_writes: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.spot_pipeline);
        pass.set_bind_group(0, &self.spot_groups[slot], &[]);
        let planes = instancing::frustum_planes(m);
        Renderer::draw_items_as(&mut pass, items.iter().filter(|i| !i.no_shadow && item_in(i, &planes, 4)), true, slot == SUN_NEAR_SLOT);
    }

    /// Draws one view of a lamp's shadow into its atlas layer (`i`: which of the frame's buffers to use).
    fn atlas_view(&self, encoder: &mut wgpu::CommandEncoder, i: usize, layer: u32, m: Mat4, items: &[Item]) {
        let (Some(buf), Some(group)) = (self.atlas_view_bufs.get(i), self.atlas_groups.get(i)) else { return };
        self.queue.write_buffer(buf, 0, bytemuck::cast_slice(&m.to_cols_array()));
        let view = self.atlas_map.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2), base_array_layer: layer, array_layer_count: Some(1), ..Default::default() });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("hearth lamp atlas shadow"),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &view, depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }), stencil_ops: None }),
            occlusion_query_set: None,
            timestamp_writes: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.spot_pipeline);
        pass.set_bind_group(0, group, &[]);
        let planes = instancing::frustum_planes(m);
        // copies' far meshes too: a lamp's view is short, so only the near copies are in it anyway
        Renderer::draw_items_as(&mut pass, items.iter().filter(|it| !it.no_shadow && item_in(it, &planes, 4)), true, false);
    }

    /// Plans this frame's many-lamp shadows: the atlas made for the scene's setting, the lamps that get views,
    /// the views' list sent to the card; returns the views to draw (layer, matrix).
    fn plan_lamp_shadows(&mut self, scene: &Scene) -> Vec<(u32, Mat4)> {
        let setting = if scene.shadows { scene.lamp_shadows } else { LampShadows::Off };
        if setting != self.atlas_setting {
            (self.atlas_map, self.atlas_array) = atlas_target(&self.device, setting);
            self.atlas_setting = setting;
        }
        self.atlas_first.clear();
        if setting == LampShadows::Off || scene.lights.is_empty() {
            return Vec::new();
        }
        let lights = &scene.lights[..scene.lights.len().min(MAX_LIGHTS + clusters::MAX_CLUSTERED)];
        let mut skip = spot_shadow_list(scene);
        skip.extend(point_shadow_list(scene));
        let chosen = many_lights::choose(lights, &skip, &scene.camera, self.width as f32 / self.height.max(1) as f32, setting.layers());
        let plan = self.atlas.plan(lights, &chosen, setting.layers(), setting.per_frame(), setting.size());
        if !plan.views.is_empty() {
            self.queue.write_buffer(&self.atlas_views, 0, bytemuck::cast_slice(&plan.views));
        }
        self.atlas_first = plan.first;
        plan.draw
    }

    /// Makes the light probe grid for the scene's setting and moves it with the camera (forgotten probes cleared).
    fn follow_gi(&mut self, scene: &Scene) {
        if scene.gi != self.gi_setting {
            self.gi_gpu = gi::GiGpu::new(&self.device, scene.gi, HDR, DEPTH);
            self.gi_grid = gi::GiGrid::new(scene.gi);
            self.gi_setting = scene.gi;
        }
        if scene.gi == GiVolume::Off {
            return;
        }
        let forgotten = self.gi_grid.follow(scene.camera.eye);
        let zero = [0u8; gi::PROBE_BYTES as usize];
        if forgotten.len() == scene.gi.probes() {
            let all = vec![0u8; scene.gi.probes() * gi::PROBE_BYTES as usize];
            self.queue.write_buffer(&self.gi_gpu.probes, 0, &all);
        } else {
            for s in forgotten {
                self.queue.write_buffer(&self.gi_gpu.probes, s as u64 * gi::PROBE_BYTES, &zero);
            }
        }
    }

    /// Photographs this frame's share of the light probe grid (the scene's solid things, lit as usual, the grid's
    /// own light included so light bounces more each time) and turns the views into the probes' colours.
    fn photograph_gi(&mut self, scene: &Scene, encoder: &mut wgpu::CommandEncoder, items: &[Item]) {
        let jobs = self.gi_grid.pick(scene.camera.eye, scene.gi.per_frame().min(gi::MOST_PER_FRAME));
        if jobs.is_empty() {
            return;
        }
        let depth_view = self.gi_gpu.depth.create_view(&Default::default());
        let c = scene.clear;
        let reach = self.gi_grid.spacing() * self.gi_grid.dims()[0] as f32;
        let base = self.frame_data(scene);
        for (j, (_, cell)) in jobs.iter().enumerate() {
            let at = self.gi_grid.position(*cell);
            for (face, (f, up)) in probes::FACES.into_iter().enumerate() {
                let fcam = Camera { eye: at, target: at + f, up, fov: 90.0, near: 0.05, far: reach };
                let fvp = fcam.view_proj(1.0);
                let mut ff = base;
                ff.view_proj = fvp.to_cols_array_2d();
                ff.inv_view_proj = fvp.inverse().to_cols_array_2d();
                ff.camera = [at.x, at.y, at.z, 1.0];
                ff.shadow[3] = 0.0; // the screen's occlusion and traced shadows are the main view's
                ff.rays_more[3] = 0.0;
                ff.counts[2] = 0.0;
                ff.cluster_more[3] = 0.0; // the clusters are the main view's: the first lamps light it
                ff.probe_count[0] = 0.0;
                ff.froxel[0] = 0.0;
                let buf = &self.gi_frames[j * 6 + face];
                self.queue.write_buffer(buf, 0, bytemuck::bytes_of(&ff));
                let group = self.frame_group_with(buf, &self.probe_none);
                let target = self.gi_gpu.view(j, face);
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("hearth gi probe"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &target, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color { r: c[0] as f64, g: c[1] as f64, b: c[2] as f64, a: 1.0 }), store: wgpu::StoreOp::Store } })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &depth_view, depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }), stencil_ops: None }),
                    occlusion_query_set: None,
                    timestamp_writes: None,
                    multiview_mask: None,
                });
                pass.set_bind_group(0, &group, &[]);
                if scene.sky.is_some() {
                    pass.set_pipeline(&self.sky_pipeline);
                    pass.draw(0..3, 0..1);
                }
                pass.set_pipeline(&self.pipeline);
                let planes = instancing::frustum_planes(fvp);
                Renderer::draw_items(&mut pass, items.iter().filter(|i| i.opaque && i.shader.is_none() && !i.far_copies && item_in(i, &planes, 6)), true);
            }
        }
        let slots: Vec<usize> = jobs.iter().map(|(s, _)| *s).collect();
        self.gi_gpu.reduce(&self.device, &self.queue, encoder, &slots);
        self.gpu_mark(encoder, "light probe grid");
    }

    /// Light probes in the grid photographed so far.
    pub fn gi_probes_ready(&self) -> usize {
        if self.gi_setting == GiVolume::Off {
            0
        } else {
            self.gi_grid.ready()
        }
    }

    /// Plans this frame's sun clipmap rings (the maps made for the scene's setting); the rings to draw again.
    fn plan_clipmap(&mut self, scene: &Scene) -> Vec<(usize, Mat4)> {
        let setting = match (scene.shadows, scene.sun) {
            (true, Some(_)) => scene.sun_clipmap,
            _ => SunClipmap::Off,
        };
        if setting != self.clip_setting {
            (self.clip_map, self.clip_array) = clip_target(&self.device, setting);
            self.clip_setting = setting;
        }
        let Some(sun) = scene.sun.filter(|_| setting != SunClipmap::Off) else {
            self.clip_views.clear();
            return Vec::new();
        };
        let cam = scene.camera;
        let (views, draw) = self.clip.plan(setting, sun.direction, cam.eye, cam.target - cam.eye);
        self.clip_views = views;
        draw
    }

    /// Lamps casting shadows from the many-lamp atlas in the last frame.
    pub fn atlas_lamps(&self) -> usize {
        self.atlas_first.len()
    }

    fn frame_group(&self) -> wgpu::BindGroup {
        self.frame_group_with(&self.frame_buffer, &self.probes.view)
    }

    fn frame_group_with(&self, frame: &wgpu::Buffer, probe_view: &wgpu::TextureView) -> wgpu::BindGroup {
        let ao_view = self.ao.result.create_view(&wgpu::TextureViewDescriptor::default());
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("frame"),
            layout: &self.frame_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: frame.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&self.shadow_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.shadow_sampler) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&self.spot_array) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&ao_view) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(&self.point_array) },
                wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(&self.rt_shadow.create_view(&wgpu::TextureViewDescriptor::default())) },
                wgpu::BindGroupEntry { binding: 7, resource: self.cluster_lights.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 8, resource: self.cluster_ranges.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 9, resource: self.cluster_items.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 10, resource: wgpu::BindingResource::TextureView(probe_view) },
                wgpu::BindGroupEntry { binding: 11, resource: wgpu::BindingResource::Sampler(&self.probes.sampler) },
                wgpu::BindGroupEntry { binding: 12, resource: wgpu::BindingResource::TextureView(self.vt.as_ref().map(|v| &v.atlas_view).unwrap_or(&self.vt_none.0)) },
                wgpu::BindGroupEntry { binding: 13, resource: wgpu::BindingResource::TextureView(self.vt.as_ref().map(|v| &v.table_view).unwrap_or(&self.vt_none.1)) },
                wgpu::BindGroupEntry { binding: 14, resource: wgpu::BindingResource::TextureView(&self.atlas_array) },
                wgpu::BindGroupEntry { binding: 15, resource: self.atlas_views.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 16, resource: self.gi_gpu.probes.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 17, resource: wgpu::BindingResource::TextureView(&self.fog_pass.integrated_view) },
                wgpu::BindGroupEntry { binding: 18, resource: wgpu::BindingResource::TextureView(&self.clip_array) },
            ],
        })
    }

    /// Whether a thing is drawn with its finer mesh this frame (displaced, close enough, small enough).
    fn wants_fine(&self, o: &Object, eye: Vec3) -> bool {
        if !(o.material.displace && o.material.height_map.is_some() && o.material.height_scale > 0.0) {
            return false;
        }
        let Some(m) = self.meshes.get(&o.mesh) else { return false };
        let centre = o.transform.transform_point3((m.bounds.0 + m.bounds.1) * 0.5);
        let reach = o.transform.transform_vector3((m.bounds.1 - m.bounds.0) * 0.5).length();
        (centre.distance(eye) - reach) < FINE_DISTANCE && (m.count as usize / 3) <= FINE_MAX_TRIANGLES
    }

    /// Makes the finer meshes this frame needs (once each).
    fn make_fine_meshes(&mut self, scene: &Scene) {
        let eye = scene.camera.eye;
        let need: Vec<MeshId> = scene.objects.iter().filter(|o| self.wants_fine(o, eye) && !self.fine.contains_key(&o.mesh)).map(|o| o.mesh).collect();
        for id in need {
            let Some(src) = self.kept.meshes.get(&id.0) else { continue };
            let fine = shapes::subdivide(src, 2);
            let vertices = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("fine vertices"), contents: bytemuck::cast_slice(&fine.vertices), usage: wgpu::BufferUsages::VERTEX });
            let indices = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("fine indices"), contents: bytemuck::cast_slice(&fine.indices), usage: wgpu::BufferUsages::INDEX });
            let mut skin_bytes = vec![0u8; fine.vertices.len() * 8];
            for (k, (j, w)) in fine.joints.iter().zip(&fine.weights).enumerate() {
                let total: f32 = w.iter().sum::<f32>().max(1e-6);
                skin_bytes[k * 8..k * 8 + 4].copy_from_slice(j);
                for c in 0..4 {
                    skin_bytes[k * 8 + 4 + c] = ((w[c] / total).clamp(0.0, 1.0) * 255.0).round() as u8;
                }
            }
            let skin = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("fine skin"), contents: &skin_bytes, usage: wgpu::BufferUsages::VERTEX });
            let bounds = self.meshes.get(&id).map(|m| m.bounds).unwrap_or((Vec3::ZERO, Vec3::ZERO));
            self.fine.insert(id, GpuMesh { vertices, indices, skin, count: fine.indices.len() as u32, bounds });
        }
    }

    /// How many finer meshes are on the card (made for displaced things up close).
    pub fn fine_meshes(&self) -> usize {
        self.fine.len()
    }

    /// Streams a huge ground picture (vt.rs) onto every material with `virtual_texture` on, by where it is on the
    /// ground (`area`, world metres). Pages load on other threads and come in a few a frame.
    pub fn set_virtual_texture(&mut self, source: std::sync::Arc<dyn vt::PageSource>, area: vt::VtArea) {
        let fits = (self.device.limits().max_texture_dimension_2d / vt::PAGE).min(vt::CACHE_PAGES);
        let cache = vt::VtCache::with_cache(source, area, fits);
        let side = cache.cache_pages * vt::PAGE;
        let atlas = self.device.create_texture(&wgpu::TextureDescriptor { label: Some("virtual texture pages"), size: wgpu::Extent3d { width: side, height: side, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Rgba8UnormSrgb, usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST, view_formats: &[] });
        let table = self.device.create_texture(&wgpu::TextureDescriptor { label: Some("virtual texture page table"), size: wgpu::Extent3d { width: cache.pages, height: cache.pages, depth_or_array_layers: 1 }, mip_level_count: cache.mips, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Rgba8Unorm, usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST, view_formats: &[] });
        let atlas_view = atlas.create_view(&Default::default());
        let table_view = table.create_view(&Default::default());
        self.vt = Some(VtGpu { cache, atlas, table, atlas_view, table_view, sent: u64::MAX });
    }

    /// No virtual texture any more.
    pub fn clear_virtual_texture(&mut self) {
        self.vt = None;
    }

    /// How many virtual texture pages are on the card now (None: no virtual texture).
    pub fn virtual_texture_pages(&self) -> Option<usize> {
        self.vt.as_ref().map(|v| v.cache.resident.len().saturating_sub(v.cache.pending_uploads()))
    }

    /// Asks for and uploads the virtual texture's pages this camera needs, without drawing (a loading screen, or a
    /// still that should be sharp from its first frame).
    pub fn stream_virtual_texture(&mut self, cam: &Camera) {
        self.update_virtual_texture(cam);
        // hand the uploads to the card now (with no frame drawn they'd pile up in staging memory)
        self.queue.submit([]);
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
    }

    fn update_virtual_texture(&mut self, cam: &Camera) {
        let Some(v) = self.vt.as_mut() else { return };
        let ppr = self.render_size[1].max(1) as f32 / cam.fov.to_radians().max(0.01);
        v.cache.update_view(cam.eye, Some(cam.target - cam.eye), ppr);
        for _ in 0..vt::UPLOADS_PER_FRAME {
            let Some((slot, texels)) = v.cache.uploads.pop_front() else { break };
            let cp = v.cache.cache_pages;
            let origin = wgpu::Origin3d { x: (slot % cp) * vt::PAGE, y: (slot / cp) * vt::PAGE, z: 0 };
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo { texture: &v.atlas, mip_level: 0, origin, aspect: wgpu::TextureAspect::All },
                &texels,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(vt::PAGE * 4), rows_per_image: Some(vt::PAGE) },
                wgpu::Extent3d { width: vt::PAGE, height: vt::PAGE, depth_or_array_layers: 1 },
            );
            v.cache.mark_uploaded(slot);
        }
        v.cache.refresh_table();
        if v.sent != v.cache.table_version {
            // (a table just made is sent whole: its first build says all of it changed)
            for (m, [x0, y0, x1, y1]) in v.cache.take_changed() {
                let n = (v.cache.pages >> m).max(1);
                let level = &v.cache.table[m as usize];
                let bytes: Vec<u8> = (y0..y1).flat_map(|y| level[(y * n + x0) as usize..(y * n + x1) as usize].iter().flatten().copied()).collect();
                self.queue.write_texture(
                    wgpu::TexelCopyTextureInfo { texture: &v.table, mip_level: m, origin: wgpu::Origin3d { x: x0, y: y0, z: 0 }, aspect: wgpu::TextureAspect::All },
                    &bytes,
                    wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some((x1 - x0) * 4), rows_per_image: Some(y1 - y0) },
                    wgpu::Extent3d { width: x1 - x0, height: y1 - y0, depth_or_array_layers: 1 },
                );
            }
            v.sent = v.cache.table_version;
        }
    }

    /// Every probe photographs what's round it again (on the next frames, one a frame): after the level changed.
    pub fn recapture_probes(&mut self) {
        self.probes.captured.iter_mut().for_each(|c| *c = None);
    }

    /// Draws the scene into the renderer's picture.
    fn draw(&mut self, scene: &Scene, encoder: &mut wgpu::CommandEncoder) -> Result<(), String> {
        if let Ok(mut c) = self.cpu_marks.lock() {
            let done = std::mem::take(&mut c.1);
            c.2 = done;
            c.0 = Some(std::time::Instant::now());
        }
        // The upscaler: the 3D picture drawn smaller (or at full size again when it's turned off).
        let (rw, rh) = scene.post.upscale.render_size(self.width, self.height);
        if [rw, rh] != self.render_size {
            self.set_render_size(rw, rh);
        }
        self.choose_mid(scene);
        self.update_virtual_texture(&scene.camera);
        self.make_fine_meshes(scene);
        let atlas_draw = self.plan_lamp_shadows(scene);
        self.follow_gi(scene);
        let clip_draw = self.plan_clipmap(scene);
        if scene.volumetric.quality != self.fog_pass.quality() {
            self.fog_pass = fog::FogPass::new(&self.device, scene.volumetric.quality);
        }
        self.queue.write_buffer(&self.frame_buffer, 0, bytemuck::bytes_of(&self.frame_data(scene)));
        // The lamps past the first MAX_LIGHTS, listed in the clusters they reach.
        if scene.lights.len() > MAX_LIGHTS {
            let extra = &scene.lights[MAX_LIGHTS..];
            let gpu: Vec<GpuLight> = extra
                .iter()
                .take(clusters::MAX_CLUSTERED)
                .enumerate()
                .map(|(j, l)| {
                    let mut g = gpu_light(l);
                    if let Some(first) = self.atlas_first.get(&(MAX_LIGHTS + j)) {
                        g.across[3] = *first as f32 + 1.0;
                    }
                    g
                })
                .collect();
            let binned = clusters::bin(extra, &scene.camera, self.width as f32 / self.height.max(1) as f32);
            self.queue.write_buffer(&self.cluster_lights, 0, bytemuck::cast_slice(&gpu));
            self.queue.write_buffer(&self.cluster_ranges, 0, bytemuck::cast_slice(&binned.ranges));
            if !binned.items.is_empty() {
                self.queue.write_buffer(&self.cluster_items, 0, bytemuck::cast_slice(&binned.items));
            }
        }
        if let Some(Ok(mut t)) = self.gpu_times.as_ref().map(|t| t.lock()) {
            t.begin(&self.device, encoder);
        }
        // The game's compute shaders first: their results are textures the solid things are drawn with.
        if !scene.compute.is_empty() {
            self.run_computes(scene, encoder);
            self.gpu_mark(encoder, "game compute shaders");
        }
        self.ground_now = scene.ground;
        self.cull_instanced(scene, encoder);
        self.cut_details(scene, encoder);
        let items = self.items(scene)?;
        if let Ok(mut c) = self.cpu_marks.lock() {
            let now = std::time::Instant::now();
            if let Some(from) = c.0 {
                c.1.push(("(processor) getting ready: culling, the things' numbers", (now - from).as_secs_f32() * 1000.0));
            }
            c.0 = Some(now);
        }
        // Where everything is now, for next frame's motion blur.
        let mut places = HashMap::with_capacity(scene.objects.len());
        let mut seen: HashMap<MeshId, u32> = HashMap::new();
        for o in &scene.objects {
            let n = seen.entry(o.mesh).or_insert(0);
            places.insert((o.mesh, *n), o.transform);
            *n += 1;
        }
        let this_view = scene.camera.view_proj(self.width as f32 / self.height.max(1) as f32);
        self.last_triangles = items.iter().map(|i| i.count as u64 / 3).sum();
        self.last_draws = items.len() as u64;
        // What the camera can see: the depth pass and the picture draw only these.
        let cam_planes = instancing::frustum_planes(this_view);
        let in_cam: Vec<&Item> = items.iter().filter(|i| item_in(i, &cam_planes, 6)).collect();
        self.last_draw_calls = DRAW_CALLS.swap(0, std::sync::atomic::Ordering::Relaxed);
        // The sun's shadow map first (kept from an earlier frame while its view hasn't changed: see sun_far_kept).
        let sun_m = if scene.shadows && scene.sun.is_some() { self.sun_view(scene) } else { None };
        let keep_far = match (sun_m, self.sun_far_kept) {
            (Some(m), Some((was, n))) => was == m && n + 1 < SUN_FAR_EVERY,
            _ => false,
        };
        self.sun_far_kept = match (sun_m, keep_far) {
            (Some(m), true) => self.sun_far_kept.map(|(_, n)| (m, n + 1)),
            (Some(m), false) => Some((m, 0)),
            (None, _) => None,
        };
        if !keep_far {
            let shadow_view = self.shadow_map.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2), base_array_layer: 0, array_layer_count: Some(1), ..Default::default() });
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("hearth shadow"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &shadow_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                occlusion_query_set: None,
                timestamp_writes: None,
                multiview_mask: None,
            });
            if scene.shadows && scene.sun.is_some() {
                pass.set_pipeline(&self.shadow_pipeline);
                pass.set_bind_group(0, &self.shadow_frame_group, &[]);
                match sun_m {
                    Some(m) => {
                        let planes = instancing::frustum_planes(m);
                        Renderer::draw_items(&mut pass, items.iter().filter(|i| !i.no_shadow && item_in(i, &planes, 4)), true);
                    }
                    None => Renderer::draw_items(&mut pass, items.iter().filter(|i| !i.no_shadow), true),
                }
            }
        }
        // The near sun shadow, sharper, in the map's second layer.
        if let Some(near) = self.sun_near_view(scene).filter(|_| self.sun_view(scene).is_some()) {
            self.shadow_view(encoder, &self.shadow_map, 1, SUN_NEAR_SLOT, near, &items);
        }
        if let Some((mid, true)) = self.mid_now.filter(|_| self.sun_view(scene).is_some()) {
            self.shadow_view(encoder, &self.shadow_map, 2, SUN_MID_SLOT, mid, &items);
        }
        // The sun's clipmap: this frame's rings.
        for (k, m) in &clip_draw {
            self.shadow_view(encoder, &self.clip_map, *k, CLIP_SLOT + k, *m, &items);
        }
        // Each shadowed spot light's view of the scene, then each shadowed lamp's six.
        if scene.shadows {
            for (layer, &k) in spot_shadow_list(scene).iter().enumerate() {
                self.shadow_view(encoder, &self.spot_map, layer, layer, spot_matrix(&scene.lights[k]), &items);
            }
            for (slot, &k) in point_shadow_list(scene).iter().enumerate() {
                for (face, m) in point_matrices(&scene.lights[k]).into_iter().enumerate() {
                    self.shadow_view(encoder, &self.point_map, slot * 6 + face, SPOT_SHADOWS + slot * 6 + face, m, &items);
                }
            }
            // Many lamps' shadows: this frame's share of the atlas's views.
            for (i, (layer, m)) in atlas_draw.iter().enumerate() {
                self.atlas_view(encoder, i, *layer, *m, &items);
            }
        }
        self.gpu_mark(encoder, "shadows");
        // Volumetric fog: the grid in front of the camera, lit through the sun's shadow just drawn.
        if scene.volumetric.quality != FogQuality::Off {
            let cam = scene.camera;
            let input = fog::FogInput { settings: &scene.volumetric, fog: scene.fog.as_ref(), volumes: &scene.fog_volumes, view_proj: cam.view_proj(self.width as f32 / self.height.max(1) as f32), eye: cam.eye, forward: (cam.target - cam.eye).normalize_or(Vec3::Y) };
            self.fog_pass.run(&self.device, &self.queue, encoder, &input, &self.frame_buffer, &self.shadow_view, &self.shadow_sampler);
            self.gpu_mark(encoder, "volumetric fog");
        }
        // Probes: one not yet photographed (or moved, or asked to look again) photographs its six views this frame.
        for c in self.probes.captured.iter_mut().skip(scene.probes.len().min(probes::MAX_PROBES)) {
            *c = None;
        }
        if let Some((k, p)) = scene.probes.iter().copied().enumerate().take(probes::MAX_PROBES).find(|(k, p)| self.probes.captured[*k] != Some(*p)) {
            let depth_view = self.probes.depth.create_view(&Default::default());
            let c = scene.clear;
            for face in 0..6 {
                let fcam = probes::face_camera(&p, face);
                let fvp = fcam.view_proj(1.0);
                let mut ff = self.frame_data(scene);
                ff.view_proj = fvp.to_cols_array_2d();
                ff.inv_view_proj = fvp.inverse().to_cols_array_2d();
                ff.camera = [p.position.x, p.position.y, p.position.z, 1.0];
                ff.shadow[3] = 0.0;
                ff.rays_more[3] = 0.0;
                ff.counts[2] = 0.0; // the traced lamp shadows are the main view's
                ff.cluster_more[3] = 0.0;
                ff.probe_count[0] = 0.0; // no probe lights its own photograph
                ff.froxel[0] = 0.0; // the fog grid is the main view's
                self.queue.write_buffer(&self.probes.frames[face], 0, bytemuck::bytes_of(&ff));
                let group = self.frame_group_with(&self.probes.frames[face], &self.probe_none);
                let target = self.probes.face_view((k * 6 + face) as u32, 0);
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("hearth probe"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &target, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color { r: c[0] as f64, g: c[1] as f64, b: c[2] as f64, a: 1.0 }), store: wgpu::StoreOp::Store } })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &depth_view, depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }), stencil_ops: None }),
                    occlusion_query_set: None,
                    timestamp_writes: None,
                    multiview_mask: None,
                });
                pass.set_bind_group(0, &group, &[]);
                if scene.sky.is_some() {
                    pass.set_pipeline(&self.sky_pipeline);
                    pass.draw(0..3, 0..1);
                }
                pass.set_pipeline(&self.pipeline);
                Renderer::draw_items(&mut pass, items.iter().filter(|i| i.opaque && i.shader.is_none()), true);
            }
            self.probes.make_smaller(&self.device, encoder, k);
            self.probes.captured[k] = Some(p);
            self.gpu_mark(encoder, "probe");
        }
        // The light probe grid: this frame's few probes photographed, six tiny views each, then turned into colours.
        if self.gi_setting != GiVolume::Off {
            self.photograph_gi(scene, encoder, &items);
        }
        let frame_group = self.frame_group();
        let depth_view = self.depth.create_view(&wgpu::TextureViewDescriptor::default());
        let surface_view = self.ssr.surface.create_view(&wgpu::TextureViewDescriptor::default());
        let tint_view = self.ssr.tint.create_view(&wgpu::TextureViewDescriptor::default());
        let vsize = [self.render_size[0].max(1), self.render_size[1].max(1)];
        if self.velocity.as_ref().is_none_or(|v| v.1 != vsize) {
            let t = self.device.create_texture(&wgpu::TextureDescriptor { label: Some("velocity"), size: wgpu::Extent3d { width: vsize[0], height: vsize[1], depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: VELOCITY, usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC, view_formats: &[] });
            self.velocity = Some((t, vsize));
        }
        let velocity_view = self.velocity.as_ref().map(|v| v.0.create_view(&Default::default())).expect("made above");
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("hearth depth"),
                color_attachments: &[
                    Some(wgpu::RenderPassColorAttachment { view: &surface_view, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store } }),
                    Some(wgpu::RenderPassColorAttachment { view: &tint_view, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::WHITE), store: wgpu::StoreOp::Store } }),
                    Some(wgpu::RenderPassColorAttachment { view: &velocity_view, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store } }),
                ],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &depth_view, depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }), stencil_ops: None }),
                occlusion_query_set: None,
                timestamp_writes: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.depth_pipeline);
            pass.set_bind_group(0, &frame_group, &[]);
            Renderer::draw_items(&mut pass, in_cam.iter().copied().filter(|i| i.opaque && !i.two_sided && !i.far_copies), false);
            pass.set_pipeline(&self.depth_two_sided_pipeline);
            Renderer::draw_items(&mut pass, in_cam.iter().copied().filter(|i| i.opaque && i.two_sided && !i.far_copies), false);
        }
        self.gpu_mark(encoder, "depth");
        // Ray tracing (only with ray tracing hardware): the sun's and lamps' shadows, and reflections and bounced
        // light that see what the screen can't (off screen, or behind something).
        let shadows_traced = scene.shadows && (scene.sun.is_some() || !scene.lights.is_empty());
        let light_traced = scene.post.reflections > 0.0 || scene.post.bounce > 0.0;
        let mut traced_light = false;
        if let (Some(rtx), true, true) = (&self.rt, scene.ray_tracing, shadows_traced || light_traced) {
            // bending characters as their bones hold them this frame (their resting shape if that can't be made)
            let bent: Vec<Option<rt::MeshBlas>> = scene.skinned.iter().map(|s| self.rt_bent(s)).collect();
            let mut things: Vec<TracedThing> = scene
                .objects
                .iter()
                .filter_map(|o| self.rt_meshes.get(&o.mesh).map(|b| (&b.blas, o.transform, traced_look(&o.material), !o.material.no_shadow)))
                .chain(scene.skinned.iter().zip(&bent).filter_map(|(s, b)| b.as_ref().or_else(|| self.rt_meshes.get(&s.object.mesh)).map(|b| (&b.blas, s.object.transform, traced_look(&s.object.material), !s.object.material.no_shadow))))
                .chain(scene.details.iter().filter_map(|d| self.rt_details.get(&d.detail).map(|b| (&b.blas, d.transform, traced_look(&d.material), !d.material.no_shadow))))
                .collect();
            // (only shadows traced: what casts none needn't be there at all)
            if !light_traced {
                things.retain(|t| t.3);
            }
            let placed: Vec<(&wgpu::Blas, Mat4, bool)> = things.iter().map(|t| (t.0, t.1, t.3)).collect();
            let looks: Vec<([f32; 3], [f32; 3])> = things.iter().map(|t| t.2).collect();
            let vp = scene.camera.view_proj(self.width as f32 / self.height.max(1) as f32);
            let out = self.rt_shadow.create_view(&wgpu::TextureViewDescriptor::default());
            // with shadows off, nothing is traced toward the sun or lamps (the shadow picture stays all lit)
            let lamps: Vec<Option<Vec3>> = if scene.shadows { scene.lights.iter().take(rt::TRACED_LAMPS).map(|l| l.shadows.then_some(l.position)).collect() } else { Vec::new() };
            let to_sun = if scene.shadows { scene.sun.map(|s| -s.direction) } else { None };
            let (reflected, bounced) = (self.ssr.rt_reflected.create_view(&Default::default()), self.ssr.rt_bounced.create_view(&Default::default()));
            let light = rt::TracedLight {
                eye: scene.camera.eye,
                sun_light: scene.sun.map(|s| Vec3::from(s.color) * s.intensity).unwrap_or(Vec3::ZERO),
                to_sun: scene.sun.map(|s| -s.direction),
                ambient: Vec3::from(scene.ambient),
                reflections: scene.post.reflections > 0.0,
                bounce: scene.post.bounce,
                bounce_reach: scene.post.bounce_reach,
                looks: &looks,
                reflected: &reflected,
                bounced: &bounced,
            };
            rtx.sun_shadows(&self.device, &self.queue, encoder, &placed, &self.depth, &self.ssr.surface, vp, to_sun, &lamps, &out, light_traced.then_some(&light));
            if light_traced {
                self.ssr.rt_traced();
                traced_light = true;
            }
        }
        if !traced_light {
            self.ssr.forget_rt(encoder);
        }
        if scene.post.ao > 0.0 {
            let c = scene.camera;
            let proj = glam::camera::rh::proj::directx::perspective(c.fov.to_radians(), self.width as f32 / self.height.max(1) as f32, c.near, c.far);
            self.ao.run(&self.device, &self.queue, encoder, &self.depth, proj, scene.post.ao_radius, scene.post.ao);
        } else {
            self.ao.clear(encoder);
        }
        let color_view = self.post.hdr.create_view(&wgpu::TextureViewDescriptor::default());
        let c = scene.clear;
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("hearth main"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &color_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color { r: c[0] as f64, g: c[1] as f64, b: c[2] as f64, a: c[3] as f64 }), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &depth_view,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            }),
            occlusion_query_set: None,
            timestamp_writes: None,
            multiview_mask: None,
        });
        pass.set_bind_group(0, &frame_group, &[]);
        if scene.sky.is_some() {
            pass.set_pipeline(&self.sky_pipeline);
            pass.draw(0..3, 0..1);
        }
        // Solid things first, then see-through ones farthest first (so nearer glass shows what's behind it,
        // nearer glass included), not hiding what's drawn after them.
        let mut see_through: Vec<&Item> = in_cam.iter().copied().filter(|i| !i.opaque).collect();
        see_through.sort_by(|a, b| b.far.total_cmp(&a.far));
        let solid = match (&self.wire_pipeline, scene.wireframe) {
            (Some(w), true) => w,
            _ => &self.pipeline,
        };
        for (k, (pipeline, list)) in [(solid, in_cam.iter().copied().filter(|i| i.opaque).collect::<Vec<_>>()), (&self.see_through_pipeline, see_through)].into_iter().enumerate() {
            pass.set_pipeline(pipeline);
            let two_sided_here = k == 0 && !scene.wireframe;
            Renderer::draw_items(&mut pass, list.iter().copied().filter(|i| i.shader.is_none() && !(two_sided_here && i.two_sided)), false);
            if two_sided_here {
                pass.set_pipeline(&self.two_sided_pipeline);
                Renderer::draw_items(&mut pass, list.iter().copied().filter(|i| i.shader.is_none() && i.two_sided), false);
            }
            // Material shaders: each one's things with its own pipeline (the wireframe view keeps the built-in one).
            for (id, (solid_p, see_p)) in &self.material_shaders {
                let mine: Vec<&Item> = list.iter().copied().filter(|i| i.shader == Some(*id)).collect();
                if mine.is_empty() {
                    continue;
                }
                pass.set_pipeline(if scene.wireframe { pipeline } else if k == 0 { solid_p } else { see_p });
                Renderer::draw_items(&mut pass, mine, false);
            }
        }
        drop(pass);
        self.gpu_mark(encoder, "ray traced shadows, sky and solid things");
        // Planar reflections: the scene drawn again from under the nearest mirror-water's surface (the camera
        // reflected in it), only what's above the water, at half size; the water reads it where it reflects.
        let mirror_water = mirror_height(scene);
        if let Some(h) = mirror_water {
            let size = [(self.render_size[0] / 2).max(1), (self.render_size[1] / 2).max(1)];
            if self.mirror.as_ref().is_none_or(|m| m.2 != size) {
                let make = |label, format, usage| {
                    self.device.create_texture(&wgpu::TextureDescriptor { label: Some(label), size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format, usage, view_formats: &[] })
                };
                self.mirror = Some((make("mirror picture", HDR, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING), make("mirror depth", DEPTH, wgpu::TextureUsages::RENDER_ATTACHMENT), size));
            }
            let mcam = mirror_camera(&scene.camera, h);
            let mvp = mcam.view_proj(size[0] as f32 / size[1] as f32);
            let mut mf = self.frame_data(scene);
            mf.view_proj = mvp.to_cols_array_2d();
            mf.inv_view_proj = mvp.inverse().to_cols_array_2d();
            mf.camera = [mcam.eye.x, mcam.eye.y, mcam.eye.z, 1.0];
            mf.shadow[3] = 0.0; // the screen's occlusion and ray-traced shadows are the main view's
            mf.rays_more[3] = 0.0;
            mf.counts[2] = 0.0;
            mf.cluster_more[3] = 0.0; // the nearest lamps light it
            mf.mirror = [1.0, h, 0.0, 0.0];
            mf.froxel[0] = 0.0;
            self.queue.write_buffer(&self.mirror_frame, 0, bytemuck::bytes_of(&mf));
            let group = self.frame_group_with(&self.mirror_frame, &self.probes.view);
            if let Some((mc, md, _)) = &self.mirror {
                let mcv = mc.create_view(&Default::default());
                let mdv = md.create_view(&Default::default());
                let mut mp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("hearth mirror"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &mcv, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color { r: c[0] as f64, g: c[1] as f64, b: c[2] as f64, a: 1.0 }), store: wgpu::StoreOp::Store } })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &mdv, depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }), stencil_ops: None }),
                    occlusion_query_set: None,
                    timestamp_writes: None,
                    multiview_mask: None,
                });
                mp.set_bind_group(0, &group, &[]);
                if scene.sky.is_some() {
                    mp.set_pipeline(&self.sky_pipeline);
                    mp.draw(0..3, 0..1);
                }
                mp.set_pipeline(&self.pipeline);
                Renderer::draw_items(&mut mp, items.iter().filter(|i| i.opaque && i.shader.is_none()), true);
            }
            self.gpu_mark(encoder, "mirror (planar reflections)");
        }
        let cam = scene.camera;
        let textures = |t: Option<TextureId>| -> Option<wgpu::TextureView> {
            match t {
                Some(t) => self.textures.get(&t).cloned(),
                None => Some(self.white.clone()),
            }
        };
        // Decals onto the solid things (they read the depth picture to find the surfaces).
        let plain = cam.view_proj(self.width as f32 / self.height.max(1) as f32);
        let vp = self.post.jitter(&scene.post, self.render_size[0], self.render_size[1]) * plain;
        let sun_dir = scene.sun.as_ref().map(|s| -s.direction.normalize_or_zero()).unwrap_or(Vec3::new(0.3, -0.4, 0.85).normalize());
        self.decal_pass.draw(&self.device, &self.queue, encoder, [&color_view, &surface_view], &self.depth, &scene.decals, vp, self.render_size, sun_dir, &textures, &self.sampler);
        // Light bouncing off what's near (walls lit red light the floor red), then reflections in shiny surfaces.
        if scene.post.bounce > 0.0 {
            self.ssr.run_bounce(&self.device, &self.queue, encoder, &self.depth, &self.post.hdr, vp, cam.eye, scene.post.bounce, scene.post.bounce_reach);
        }
        if scene.post.reflections > 0.0 {
            self.ssr.run(&self.device, &self.queue, encoder, &self.depth, &self.post.hdr, vp, cam.eye, scene.post.reflections, scene.post.reflection_reach);
        }
        self.gpu_mark(encoder, "decals, bounced light and reflections");
        // Water, from copies of the picture and depth as they are now (it sees the bottom and what's around).
        if !scene.water.is_empty() {
            let sun_color = scene.sun.as_ref().map(|s| Vec3::from(s.color) * s.intensity).unwrap_or(Vec3::ZERO);
            let (zenith, horizon) = match &scene.sky {
                Some(s) if !s.physical => (Vec3::from(s.zenith), Vec3::from(s.horizon)),
                Some(_) => {
                    let k = (sun_dir.z * 2.0 + 0.1).clamp(0.02, 1.0) * 1.5;
                    (Vec3::new(0.15, 0.35, 0.75) * k, Vec3::new(0.6, 0.7, 0.85) * k)
                }
                None => (Vec3::from(scene.ambient) * 3.0, Vec3::from(scene.ambient) * 3.0),
            };
            let mirror = match (mirror_water, &self.mirror) {
                (Some(h), Some((mc, _, size))) => Some((mc.create_view(&Default::default()), mirror_camera(&cam, h).view_proj(size[0] as f32 / size[1] as f32), h)),
                _ => None,
            };
            let around = water::Around { view_proj: vp, eye: cam.eye, time: scene.time, sun_dir, sun_color, ambient: Vec3::from(scene.ambient), zenith, horizon, mirror };
            self.water_pass.draw(&self.device, encoder, &self.post.hdr, &self.depth, &scene.water, &around, &textures, &self.sampler);
            self.gpu_mark(encoder, "water");
        }
        // Particles on the graphics card: moved (they bump into what the depth picture shows), then drawn.
        if !scene.gpu_particles.is_empty() || self.gpu_particle_pass.capacity() > 0 {
            // The far sun shadow (layer 0) and the view it was drawn from, for particles darkened in the shade.
            let sun_layer = self.shadow_map.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2), base_array_layer: 0, array_layer_count: Some(1), ..Default::default() });
            let sun_shadow = self.sun_far_kept.filter(|_| scene.shadows && scene.sun.is_some()).map(|(m, _)| (&sun_layer, m));
            let fv = gpu_particles::FrameView {
                view_proj: vp,
                eye: cam.eye,
                forward: (cam.target - cam.eye).normalize_or(Vec3::Y),
                up: cam.up,
                size: self.render_size,
                time: scene.time,
                origin: scene.origin,
                wind: scene.wind,
                sun_dir,
                sun_color: scene.sun.as_ref().map(|s| Vec3::from(s.color) * s.intensity).unwrap_or(Vec3::ZERO),
                ambient: Vec3::from(scene.ambient),
                depth: &self.depth,
                sun_shadow,
            };
            self.gpu_particle_pass.simulate(&self.device, &self.queue, encoder, &scene.gpu_particles, &fv);
            self.gpu_particle_pass.draw(&self.device, &self.queue, encoder, &color_view, &scene.gpu_particles, &fv, &textures, &self.sampler);
            self.gpu_mark(encoder, "GPU particles");
        }
        // Particles and debug lines last, over everything solid (hidden behind walls by the depth picture).
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("hearth over"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &color_view, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store } })],
            // Kept: the lens (depth of field, motion blur) reads it after.
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &depth_view, depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }), stencil_ops: None }),
            occlusion_query_set: None,
            timestamp_writes: None,
            multiview_mask: None,
        });
        self.particle_pass.draw(&self.device, &self.queue, &mut pass, &scene.particles, cam.view_proj(self.width as f32 / self.height.max(1) as f32), cam.eye, (cam.target - cam.eye).normalize_or(Vec3::Y), cam.up, &textures, &self.sampler);
        // Debug lines: hidden behind things, then the ones seen through walls.
        if !scene.lines.is_empty() {
            self.queue.write_buffer(&self.line_view, 0, bytemuck::cast_slice(&cam.view_proj(self.width as f32 / self.height.max(1) as f32).to_cols_array()));
            let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("lines"), layout: &self.line_layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: self.line_view.as_entire_binding() }] });
            for (k, on_top) in [false, true].into_iter().enumerate() {
                let data: Vec<f32> = scene.lines.iter().filter(|l| l.on_top == on_top).flat_map(|l| [l.a.x, l.a.y, l.a.z, l.color[0], l.color[1], l.color[2], l.color[3], l.b.x, l.b.y, l.b.z, l.color[0], l.color[1], l.color[2], l.color[3]]).collect();
                if data.is_empty() {
                    continue;
                }
                let vb = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("lines"), contents: bytemuck::cast_slice(&data), usage: wgpu::BufferUsages::VERTEX });
                pass.set_pipeline(&self.line_pipelines[k]);
                pass.set_bind_group(0, &group, &[]);
                pass.set_vertex_buffer(0, vb.slice(..));
                pass.draw(0..(data.len() / 7) as u32, 0..1);
            }
        }
        drop(pass);
        self.gpu_mark(encoder, "particles and lines");
        // The finishing pass: from high range to the picture.
        let out = self.color.create_view(&wgpu::TextureViewDescriptor::default());
        let lens = post::LensView { view_proj: vp, plain_view_proj: plain, eye: cam.eye, time: scene.time };
        self.post.run(&self.device, &self.queue, encoder, &scene.post, scene.exposure, &out, &self.depth, &velocity_view, &surface_view, lens);
        self.prev_places = places;
        self.prev_view_proj = Some(this_view);
        self.gpu_mark(encoder, "finishing (bloom, lens, colour)");
        if let Some(Ok(mut t)) = self.gpu_times.as_ref().map(|t| t.lock()) {
            t.end(encoder);
        }
        Ok(())
    }

    /// The processor's time for a step outside the graphics card's parts (sending, waiting for the window), shown
    /// with the next frame's parts.
    fn cpu_note(&self, name: &'static str, ms: f32) {
        if let Ok(mut c) = self.cpu_marks.lock() {
            c.1.push((name, ms));
        }
    }

    fn gpu_mark(&self, encoder: &mut wgpu::CommandEncoder, name: &'static str) {
        if let Some(Ok(mut t)) = self.gpu_times.as_ref().map(|t| t.lock()) {
            t.mark(encoder, name);
        }
        if let Ok(mut c) = self.cpu_marks.lock() {
            let now = std::time::Instant::now();
            if let Some(from) = c.0 {
                c.1.push((name, (now - from).as_secs_f32() * 1000.0));
            }
            c.0 = Some(now);
        }
    }

    /// The processor's time for each part of the last frame's drawing (milliseconds, under the graphics card's
    /// names for the parts; "getting ready" is everything before the first).
    pub fn cpu_times(&self) -> Vec<(&'static str, f32)> {
        self.cpu_marks.lock().map(|c| c.2.clone()).unwrap_or_default()
    }

    /// The graphics card's own time for each part of a recent frame (milliseconds), newest read back; empty on cards
    /// that can't time inside a frame.
    pub fn gpu_times(&self) -> Vec<(&'static str, f32)> {
        self.gpu_times.as_ref().and_then(|t| t.lock().ok().map(|t| t.last.clone())).unwrap_or_default()
    }

    /// Whether this card gives its own timings.
    /// The card can draw wireframes.
    pub fn can_wireframe(&self) -> bool {
        self.wire_pipeline.is_some()
    }

    pub fn gpu_timed(&self) -> bool {
        self.gpu_times.is_some()
    }

    /// Draws the scene and gives back the picture: RGBA, 8 bits a channel, sRGB, top row first.
    pub fn render(&mut self, scene: &Scene) -> Result<Vec<u8>, String> {
        self.draw_offscreen(scene)?;
        self.read_rgba(&self.color)
    }

    /// Draws the scene into the renderer's own picture (for the editor's view, or before `present_with`).
    pub fn draw_offscreen(&mut self, scene: &Scene) -> Result<(), String> {
        // A lost device is made again first (a frame late, not a black screen for good).
        if self.lost().is_some() {
            self.recover()?;
        }
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("hearth frame") });
        self.draw(scene, &mut encoder)?;
        let sending = std::time::Instant::now();
        let commands = encoder.finish();
        let finished = std::time::Instant::now();
        self.queue.submit(Some(commands));
        self.cpu_note("(processor) finishing the frame's commands", (finished - sending).as_secs_f32() * 1000.0);
        self.cpu_note("(processor) sending to the card", finished.elapsed().as_secs_f32() * 1000.0);
        if let Some(Ok(mut t)) = self.gpu_times.as_ref().map(|t| t.lock()) {
            t.sent();
        }
        Ok(())
    }

    /// The renderer's picture (what `draw_offscreen` drew), to show inside an interface.
    pub fn picture(&self) -> &wgpu::Texture {
        &self.color
    }

    /// How to show the picture (or a copy of it) in an interface: egui takes a texture's bytes as they are, so the usual
    /// view, which makes them linear on the way, came out much too dark there.
    pub fn interface_view(picture: &wgpu::Texture) -> wgpu::TextureView {
        picture.create_view(&wgpu::TextureViewDescriptor { format: Some(INTERFACE), usage: Some(wgpu::TextureUsages::TEXTURE_BINDING), ..Default::default() })
    }

    /// A texture the picture can be copied into (`copy_picture_to`) and shown in an interface: the editor's split
    /// views each keep one, drawn in turn with their own camera.
    pub fn picture_copy_target(&self, width: u32, height: u32) -> wgpu::Texture {
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("hearth picture copy"),
            size: wgpu::Extent3d { width: width.max(1), height: height.max(1), depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: COLOR,
            usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[INTERFACE],
        })
    }

    /// Copies the picture into `target` (made by `picture_copy_target`). False (nothing copied) when the sizes
    /// differ, as they do for a frame after the view was resized.
    pub fn copy_picture_to(&self, target: &wgpu::Texture) -> bool {
        let size = target.size();
        if (size.width, size.height) != (self.width, self.height) || target.format() != COLOR {
            return false;
        }
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("hearth picture copy") });
        encoder.copy_texture_to_texture(self.color.as_image_copy(), target.as_image_copy(), size);
        self.queue.submit(Some(encoder.finish()));
        true
    }

    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    /// The format the window is drawn in (None when headless).
    /// Ray tracing is working on this graphics card.
    pub fn ray_tracing(&self) -> bool {
        self.rt.is_some()
    }

    pub fn window_format(&self) -> Option<wgpu::TextureFormat> {
        self.window.as_ref().map(|w| w.view_format)
    }

    /// The mesh's box in its own space (min, max), for picking things with the mouse.
    pub fn mesh_bounds(&self, id: MeshId) -> Option<(Vec3, Vec3)> {
        self.meshes.get(&id).map(|m| m.bounds)
    }

    /// Reads an RGBA8 texture back (it needs COPY_SRC): 8 bits a channel, top row first.
    /// How far each pixel moved on screen last frame (picture fractions; per-object motion blur's input), read back:
    /// for tests and the profiler's look at it.
    pub fn velocity_picture(&self) -> Option<Vec<[f32; 2]>> {
        let t = &self.velocity.as_ref()?.0;
        let raw = self.read_rgba(t).ok()?;
        let half = |lo: u8, hi: u8| -> f32 {
            let h = u16::from_le_bytes([lo, hi]);
            let sign = if h & 0x8000 != 0 { -1.0 } else { 1.0 };
            let e = ((h >> 10) & 0x1F) as i32;
            let m = (h & 0x3FF) as f32;
            sign * match e {
                0 => m / 1024.0 * 2f32.powi(-14),
                31 => f32::INFINITY,
                _ => (1.0 + m / 1024.0) * 2f32.powi(e - 15),
            }
        };
        Some(raw.chunks(4).map(|c| [half(c[0], c[1]), half(c[2], c[3])]).collect())
    }

    pub fn read_rgba(&self, texture: &wgpu::Texture) -> Result<Vec<u8>, String> {
        let (width, height) = (texture.width(), texture.height());
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("hearth read back") });
        // Rows are copied 256 bytes aligned; the padding is taken off after.
        let row = width * 4;
        let padded = row.div_ceil(256) * 256;
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: (padded * height) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo { buffer: &readback, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(padded), rows_per_image: Some(height) } },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );
        self.queue.submit(Some(encoder.finish()));
        let slice = readback.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| format!("the graphics card stopped: {e}"))?;
        rx.recv().map_err(|_| "the picture never came back".to_string())?.map_err(|e| format!("the picture couldn't be read: {e}"))?;
        let mut out = Vec::with_capacity((row * height) as usize);
        {
            let view = slice.get_mapped_range().map_err(|e| format!("the picture couldn't be read: {e}"))?;
            for y in 0..height as usize {
                let start = y * padded as usize;
                out.extend_from_slice(&view[start..start + row as usize]);
            }
        }
        readback.unmap();
        Ok(out)
    }
}

/// A bending mesh's points where its bones hold them (the same blend as the vertex shader's `bone_matrix`: up to four
/// bones, weights made to add up to one, bone numbers past the last one using the last).
pub fn bend_points(m: &MeshData, bones: &[Mat4]) -> Vec<[f32; 3]> {
    let last = bones.len().saturating_sub(1).min(MAX_BONES - 1);
    m.vertices
        .iter()
        .zip(m.joints.iter().zip(&m.weights))
        .map(|(v, (j, w))| {
            let total: f32 = w.iter().sum::<f32>().max(1e-6);
            let mut blend = Mat4::ZERO;
            for c in 0..4 {
                blend += bones[(j[c] as usize).min(last)] * (w[c] / total);
            }
            blend.transform_point3(Vec3::from(v.pos)).to_array()
        })
        .collect()
}

/// A thing in the rays: its triangles, where it is, its look (`traced_look`), and whether it casts a shadow.
type TracedThing<'a> = (&'a wgpu::Blas, Mat4, ([f32; 3], [f32; 3]), bool);

/// What a ray tracing ray sees of a thing: its colour (rgb, a metal shows its own colour) and what it gives off.
fn traced_look(m: &Material) -> ([f32; 3], [f32; 3]) {
    ([m.color[0], m.color[1], m.color[2]], m.emissive)
}

fn rt_shadow_target(device: &wgpu::Device, w: u32, h: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("hearth ray traced shadows"),
        size: wgpu::Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: rt::SHADOW,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    })
}

/// The sun clipmap's maps for a setting (one tiny layer while off, so there's always something bound).
fn clip_target(device: &wgpu::Device, s: SunClipmap) -> (wgpu::Texture, wgpu::TextureView) {
    let (size, layers) = if s == SunClipmap::Off { (1, 1) } else { (s.size(), s.levels() as u32) };
    let t = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("hearth sun clipmap"),
        size: wgpu::Extent3d { width: size, height: size, depth_or_array_layers: layers },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: DEPTH,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let v = t.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
    (t, v)
}

/// The many-lamp shadow atlas for a setting (one tiny layer while off, so there's always something bound).
fn atlas_target(device: &wgpu::Device, s: LampShadows) -> (wgpu::Texture, wgpu::TextureView) {
    let (size, layers) = if s == LampShadows::Off { (1, 1) } else { (s.size(), s.layers()) };
    let t = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("hearth lamp shadow atlas"),
        size: wgpu::Extent3d { width: size, height: size, depth_or_array_layers: layers },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: DEPTH,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let v = t.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
    (t, v)
}

/// Which lights get a spot shadow (their places in the scene's list): the first spots, up to SPOT_SHADOWS.
fn spot_shadow_list(scene: &Scene) -> Vec<usize> {
    scene.lights.iter().take(MAX_LIGHTS).enumerate().filter(|(_, l)| l.spot.is_some()).map(|(k, _)| k).take(SPOT_SHADOWS).collect()
}

/// Which all-round lamps get shadows: the first with `shadows` on, up to POINT_SHADOWS.
fn point_shadow_list(scene: &Scene) -> Vec<usize> {
    scene.lights.iter().take(MAX_LIGHTS).enumerate().filter(|(_, l)| l.spot.is_none() && l.shadows).map(|(k, _)| k).take(POINT_SHADOWS).collect()
}

/// A lamp's six views: +x, -x, +y, -y, +z, -z (a little wider than a quarter turn, so the edges overlap).
fn point_matrices(l: &PointLight) -> [Mat4; 6] {
    let proj = glam::camera::rh::proj::directx::perspective(92.0f32.to_radians(), 1.0, 0.05, l.range.max(0.1));
    let faces = [(Vec3::X, Vec3::Z), (Vec3::NEG_X, Vec3::Z), (Vec3::Y, Vec3::Z), (Vec3::NEG_Y, Vec3::Z), (Vec3::Z, Vec3::Y), (Vec3::NEG_Z, Vec3::Y)];
    faces.map(|(d, up)| proj * glam::camera::rh::view::look_at_mat4(l.position, l.position + d, up))
}

/// A spot light's view: from the light, along its direction, as wide as its cone.
fn spot_matrix(l: &PointLight) -> Mat4 {
    let s = l.spot.unwrap_or(Spot { direction: Vec3::NEG_Z, inner: 30.0, outer: 45.0 });
    let d = s.direction.normalize_or(Vec3::NEG_Z);
    let up = if d.z.abs() > 0.99 { Vec3::Y } else { Vec3::Z };
    let view = glam::camera::rh::view::look_at_mat4(l.position, l.position + d, up);
    let fov = (s.outer.clamp(0.5, 89.0) * 2.0 + 4.0).min(176.0).to_radians();
    glam::camera::rh::proj::directx::perspective(fov, 1.0, 0.05, l.range.max(0.1)) * view
}

/// The window: its surface, and the small pass that copies the finished picture onto it.
/// Hands memory that's no longer used back to the PC (what was needed only to load a place stays with the program otherwise).
pub fn give_back_memory() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        unsafe extern "C" {
            fn malloc_trim(pad: usize) -> i32;
        }
        // SAFETY: glibc's own call; it takes a number and touches only free memory
        unsafe { malloc_trim(0) };
    }
}

/// What's on the card, kept to put back on a new device (after a lost one), by id.
#[derive(Default)]
struct Kept {
    /// No copies of the big things (`Renderer::keep_no_copies`).
    none: bool,
    meshes: std::collections::BTreeMap<u32, MeshData>,
    details: std::collections::BTreeMap<u32, hearth_detail::Detail>,
    detail_files: std::collections::BTreeMap<u32, std::path::PathBuf>,
    textures: std::collections::BTreeMap<u32, (Vec<u8>, u32, u32, Option<DataKind>)>,
    videos: std::collections::BTreeMap<u32, (u32, u32)>,
    computes: std::collections::BTreeMap<u32, (String, u32, u32)>,
    instances: std::collections::BTreeMap<u32, Vec<Mat4>>,
    baked: std::collections::BTreeMap<u32, BakedFrames>,
    material_shaders: std::collections::BTreeMap<u32, String>,
}

struct WindowTarget {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    view_format: wgpu::TextureFormat,
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    /// The ways this window can show frames.
    modes: Vec<wgpu::PresentMode>,
}

impl WindowTarget {
    fn new(device: &wgpu::Device, adapter: &wgpu::Adapter, surface: wgpu::Surface<'static>, width: u32, height: u32) -> Result<WindowTarget, String> {
        let caps = surface.get_capabilities(adapter);
        let mut config = surface.get_default_config(adapter, width, height).ok_or("this graphics card can't draw into the window")?;
        // An sRGB view, so the picture's colours come out right whatever the window's own format.
        config.format = caps.formats.iter().copied().find(|f| f.is_srgb()).unwrap_or(config.format);
        let view_format = config.format.add_srgb_suffix();
        if view_format != config.format {
            config.view_formats = vec![view_format];
        }
        config.present_mode = wgpu::PresentMode::AutoVsync;
        surface.configure(device, &config);
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("present"),
            entries: &[texture_entry(0, wgpu::TextureSampleType::Float { filterable: true }), sampler_entry(1, wgpu::SamplerBindingType::Filtering)],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("hearth present"), source: wgpu::ShaderSource::Wgsl(include_str!("present.wgsl").into()) });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("present"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("hearth present"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_present"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_present"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: view_format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor { label: Some("present"), mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });
        Ok(WindowTarget { surface, config, view_format, pipeline, layout, sampler, modes: caps.present_modes.clone() })
    }
}

/// Whole triangles, every corner a real vertex, and bones for every vertex when it has any.
fn check_mesh(mesh: &MeshData) -> Result<(), String> {
    if mesh.indices.is_empty() || !mesh.indices.len().is_multiple_of(3) {
        return Err("a mesh needs whole triangles".into());
    }
    if let Some(bad) = mesh.indices.iter().find(|&&i| i as usize >= mesh.vertices.len()) {
        return Err(format!("a triangle uses vertex {bad}, but the mesh has {}", mesh.vertices.len()));
    }
    if !mesh.joints.is_empty() && (mesh.joints.len() != mesh.vertices.len() || mesh.weights.len() != mesh.vertices.len()) {
        return Err("a skinned mesh needs bones and weights for every vertex".into());
    }
    Ok(())
}

/// Bones as the vertex shader reads them: four indices and four weights (0 to 255) a vertex; zeros for meshes that
/// don't bend.
fn skin_bytes(mesh: &MeshData) -> Vec<u8> {
    let mut bytes = vec![0u8; mesh.vertices.len() * 8];
    if mesh.joints.len() == mesh.vertices.len() && mesh.weights.len() == mesh.vertices.len() {
        for (k, (j, w)) in mesh.joints.iter().zip(&mesh.weights).enumerate() {
            let total: f32 = w.iter().sum::<f32>().max(1e-6);
            bytes[k * 8..k * 8 + 4].copy_from_slice(j);
            for c in 0..4 {
                bytes[k * 8 + 4 + c] = ((w[c] / total).clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
    }
    bytes
}

/// Makes meshes' buffers and textures (with their mipmaps) on the graphics card from any thread (Unreal 5.8's
/// fast geometry streaming idea, our own build): the slow part of bringing a streamed piece of the world in happens
/// off the window's thread, and the window only files the result (`Renderer::add_ready_mesh`, `add_ready_texture`).
/// Cheap to clone; one per thread is fine.
#[derive(Clone)]
pub struct Uploader {
    device: wgpu::Device,
    queue: wgpu::Queue,
    rays: bool,
    generation: u32,
}

/// A mesh on the graphics card, waiting to be filed under an id (`Renderer::add_ready_mesh`).
pub struct ReadyMesh {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    skin: wgpu::Buffer,
    bounds: (Vec3, Vec3),
    data: MeshData,
    rays: bool,
    generation: u32,
}

impl ReadyMesh {
    /// Its triangles.
    pub fn triangles(&self) -> usize {
        self.data.indices.len() / 3
    }
}

/// A texture on the graphics card, waiting to be filed under an id (`Renderer::add_ready_texture`).
pub struct ReadyTexture {
    view: wgpu::TextureView,
    rgba: Vec<u8>,
    width: u32,
    height: u32,
    data: Option<DataKind>,
    generation: u32,
}

impl Uploader {
    /// Which graphics device it makes things for (`Renderer::generation`).
    pub fn generation(&self) -> u32 {
        self.generation
    }

    /// A mesh's buffers (checked as `Renderer::add_mesh` checks it).
    pub fn mesh(&self, mesh: &MeshData) -> Result<ReadyMesh, String> {
        check_mesh(mesh)?;
        let rays = if self.rays { wgpu::BufferUsages::BLAS_INPUT } else { wgpu::BufferUsages::empty() };
        let vertices = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("streamed vertices"), contents: bytemuck::cast_slice(&mesh.vertices), usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST | rays });
        let indices = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("streamed indices"), contents: bytemuck::cast_slice(&mesh.indices), usage: wgpu::BufferUsages::INDEX | rays });
        let skin = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("streamed skin"), contents: &skin_bytes(mesh), usage: wgpu::BufferUsages::VERTEX });
        let bounds = mesh.vertices.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(lo, hi), v| (lo.min(Vec3::from(v.pos)), hi.max(Vec3::from(v.pos))));
        Ok(ReadyMesh { vertices, indices, skin, bounds, data: mesh.clone(), rays: self.rays, generation: self.generation })
    }

    /// A texture with its whole mip chain (`None`: colours, sRGB; or a kind of data).
    pub fn texture(&self, rgba: &[u8], width: u32, height: u32, data: Option<DataKind>) -> Result<ReadyTexture, String> {
        if width == 0 || height == 0 || rgba.len() != (width * height * 4) as usize {
            return Err(format!("the texture's pixels don't match its size ({width} x {height})"));
        }
        let pixels: Vec<[u8; 4]> = rgba.as_chunks::<4>().0.to_vec();
        let view = upload_texture(&self.device, &self.queue, &pixels, width, height, data);
        Ok(ReadyTexture { view, rgba: rgba.to_vec(), width, height, data, generation: self.generation })
    }
}

/// A texture with its whole mip chain (made by hearth-texture: averaged as light, sharp without ringing).
fn upload_texture(device: &wgpu::Device, queue: &wgpu::Queue, pixels: &[[u8; 4]], width: u32, height: u32, data: Option<DataKind>) -> wgpu::TextureView {
    use hearth_texture::mips::{chain, Image, Options};
    let top = Image { width: width as usize, height: height as usize, pixels: pixels.iter().map(|p| [p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0, p[3] as f32 / 255.0]).collect() };
    let options = match data {
        None => Options::default(),
        Some(DataKind::Normal) => Options { srgb: false, normal_map: true, ..Options::default() },
        Some(DataKind::Linear) => Options { srgb: false, ..Options::default() },
    };
    let levels = chain(&top, &options);
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("hearth texture"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: levels.len() as u32,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: if data.is_some() { wgpu::TextureFormat::Rgba8Unorm } else { wgpu::TextureFormat::Rgba8UnormSrgb },
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for (mip, level) in levels.iter().enumerate() {
        let bytes: Vec<u8> = if mip == 0 {
            pixels.iter().flatten().copied().collect()
        } else {
            level.pixels.iter().flat_map(|p| p.map(|c| (c.clamp(0.0, 1.0) * 255.0 + 0.5) as u8)).collect()
        };
        queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &texture, mip_level: mip as u32, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &bytes,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(level.width as u32 * 4), rows_per_image: Some(level.height as u32) },
            wgpu::Extent3d { width: level.width as u32, height: level.height as u32, depth_or_array_layers: 1 },
        );
    }
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

/// Saves an RGBA picture as a PNG.
pub fn save_png(path: &std::path::Path, rgba: &[u8], width: u32, height: u32) -> Result<(), String> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let f = std::fs::File::create(path).map_err(|e| format!("can't save {}: {e}", path.display()))?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(f), width, height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().map_err(|e| e.to_string())?;
    w.write_image_data(rgba).map_err(|e| e.to_string())
}
