# What Hearth Engine borrows from open-source engines

The owner, Nov 28, 2026: "Anything we can rip / steal and build into Hearth engine is worth a shot so do it", then
"Add all that stuff to Hearth engine". Open-source code only, under licences that allow it, with their licence
notices kept next to the code (ideas only from closed engines).

| # | What | From (licence) | Where it goes | Status |
|---|------|----------------|---------------|--------|
| 1 | The graphics card picks each piece's detail (Nanite-style, GPU-driven) | Bevy's meshlet renderer (MIT/Apache-2.0) | Detail Mesh, Atom | done as our own build from Nanite's public talks (`hearth-render::detail_gpu`, `hearth_detail::pages`); no Bevy code used |
| 2 | Sound muffled behind walls, echoes in halls | Steam Audio (Apache-2.0) | an audio gem | planned |
| 3 | Edit the game while it runs; see the running game's things and their values live | Godot (MIT) | editor + game | planned |
| 4 | Jolt physics (fast, used by Godot 4) | Jolt Physics (MIT), Rust bindings | physics, the rewrite | planned |
| 5 | Levels from a few example tiles (Wave Function Collapse) | WFC (MIT) | hearth-levelgen | done (`hearth-levelgen::wfc`) |
| 6 | Rollback netcode for smooth co-op | GGRS (MIT/Apache-2.0) | co-op, the RTS kit | done (`hearth-net`, proven by GGRS's rollback check and a two-player test) |
| 7 | Game code in Rust that reloads while running; an animation state editor | Fyrox (MIT) | Hearth Script / Rust game code, animation | animation states done (`hearth-anim::states`); Rust game code reload planned |
| 8 | Linked prefabs: change one, every copy follows, copies keep their own tweaks | Stride (MIT) | editor | the linking done (`hearth-anim::prefab`); the editor part planned |
| 9 | Build and test levels inside Blender | Armory3D (zlib) | a Blender add-on | planned |
| 10 | 2D tile map editor | Godot (MIT) | editor, 2D games | planned |
| 11 | Frame profiler: what makes a frame slow | Tracy (BSD-3) | engine + editor | planned |
| 12 | Clean ray-traced and baked lighting | Open Image Denoise (Apache-2.0) | Atom | planned |
| 13 | The Rust editor's tool panels; the audio rewrite | egui, Kira (MIT/Apache-2.0) | the rewrite | planned |
| 14 | Instant reloads, a simple node tree, an animate-anything timeline, a light laptop mode | Godot (MIT), Bevy | editor + engine | the timeline done (`hearth-anim::timeline`); the rest planned |
| 15 | Godot as a second engine inside Hearth Engine (in a game tab) | Godot (MIT) | game tabs | planned |
| 16 | ECS and scenes for the rewrite; Godot's 2D | Bevy, Godot | the rewrite | planned |
| 17 | FBX and OBJ models (meshes, materials, textures, node trees) | ufbx (MIT or Unlicense), through its Rust bindings | `hearth-assets::fbx` | done (meshes, materials, skeletons and animations) |
| 18 | Live motion over the VMC protocol (OSC over UDP) | The published VMC protocol (open, by the VMC protocol project) and OSC 1.0 specification; no code taken | `hearth-game::vmc` | done |
| 18 | MetaHuman DNA files (face rigs: joints, controls, blend-shape channels) | OpenRigLogic's DNA layout (MIT), our own reader; notice in `hearth-assets/OPENRIGLOGIC-LICENSE.txt` | `hearth-assets::dna` | done (descriptor and definition) |
| 18 | Animated crowds: clips baked into a picture of bones, played per copy on the card; impostor cards far away | The idea from GPU Gems 3 ch. 2 "Animated Crowd Rendering" (NVIDIA, 2007) and the published UE 5.8 Collections overview; no code taken | `hearth-render::crowd`, `hearth-game::crowd` | done |
| 18 | Full-body IK and a Control Rig-style step list with physics chains | The published ideas: FABRIK (Aristidou and Lasenby, 2011) and UE's documented Control Rig and Control Rig Physics; no code taken | `hearth-game::rig` | done |
| 18 | Motion matching with trajectory, feet and a k-d tree search; spring-predicted trajectory | The published method: Clavet (GDC 2016), Holden et al. "Learned Motion Matching" (SIGGRAPH 2020), Holden's "Spring-It-On" article; no code taken | `hearth-game::motion_matching` | done |
| 18 | Abilities, effects, tags and combo windows (ideas only, from public descriptions of gameplay ability systems); closest points of two segments (Ericson, *Real-Time Collision Detection*, 2005, 5.1.9); the separating axis test for turned boxes (Gottschalk, Lin and Manocha, *OBBTree*, SIGGRAPH 1996); golden-section search (Kiefer, 1953) | our own code | `hearth-ability` | done |
| 19 | Destruction: Voronoi fracture by clipping with the planes between sites, bonds broken by damage, pieces that fall as clusters, a node graph to set it up (ideas only, from public talks and papers on game destruction and Chaos/Dataflow's public docs); ear clipping (Meisters, 1975) | our own code | `hearth-fracture`, `hearth-game::destruction` | done |
| 20 | Interest management (relevancy), component RPCs and lag compensation by rewinding hit shapes (ideas only, from public write-ups such as Valve's "Source Multiplayer Networking" and Bernier's "Latency Compensating Methods in Client/Server In-game Protocol Design and Optimization", GDC 2001) | our own code | `hearth-game::net`, `lagcomp`, `server` | done |
| 21 | The Model Context Protocol (the open MCP specification, modelcontextprotocol.io): JSON-RPC 2.0 over stdio, tools with JSON schemas, image results | our own code (the spec only) | `hearth-link::mcp`, `hearth-mcp` | done |
| 22 | Sound graphs (the MetaSounds idea, ideas only); the topology-preserving state-variable filter (Zavalishin, *The Art of VA Filter Design*, 2012; Simper's SVF notes); Paul Kellet's economy pink-noise filter (public, 1999) | our own code | `hearth-audio::graph`, the editor's Sound graphs | done |
| 24 | Effects as stacks of modules with events between emitters; ribbons and mesh particles; GPU particles sorted and shadowed | Niagara's ideas from Epic's public talks and docs (no code), GPU Gems 3 ch. 23 (soft, sorted particles), counting sort | `hearth-game::fx`, `hearth-render::gpu_particles*` | done |
| 23 | Layered materials: slabs mixed horizontally and stacked vertically with a clear coat (Substrate's idea, from public talks; ideas only), baked to pictures | our own code | `hearth-game::layered`, the editor's Layered materials | done |
| 24 | LODs by edge collapse for bending models (characters): only points removed, so bone weights stay exact | meshoptimizer (MIT), via the meshopt crate (MIT/Apache-2.0) | `hearth-assets::lod` | done |

## Ideas from papers and talks (our own code; no engine's code copied)

| What | From | Where |
|------|------|-------|
| Temporal upscaler: jittered history with a neighbourhood clamp; variance clipping; Catmull-Rom history in five taps; samples weighted by where they land | Karis, "High Quality Temporal Supersampling" (SIGGRAPH 2014); Salvi, "An Excursion in Temporal Supersampling" (GDC 2016); Jimenez, "Filmic SMAA" (SIGGRAPH 2016); public temporal-upscaler write-ups | `hearth-render/src/tsr.wgsl` |
| Many shadowed lamps: an atlas of shadow views shared by the most important lamps, cached and redrawn on a budget | Shadow atlases and cached local-light shadow maps (a long-standing public technique); the idea of a fixed per-frame cost for many lights from Epic's public MegaLights notes (idea only) | `hearth-render/src/many_lights.rs` |
| World-space light probe grid: probes round the camera scrolling in whole cells, a few updated a frame, ambient cubes, probes behind a surface weighted down | Majercik et al., "Dynamic Diffuse Global Illumination with Ray-Traced Irradiance Fields" (JCGT 2019; the probe grid and the facing weight); McTaggart, "Half-Life 2 / Valve Source Shading" (GDC 2004; the ambient cube) | `hearth-render/src/gi.rs`, `gi.wgsl` |
| Accumulated depth of field and motion blur (pictures through a lens's opening and across the shutter, averaged); open-gate framing for two shapes | Haeberli and Akeley, "The Accumulation Buffer: Hardware Support for High-Quality Rendering" (SIGGRAPH 1990); film open-gate practice | `hearth-render/src/accum.rs`, `hearth-game::cinematics::render_movie_shapes` |
| Volumetric fog in a camera-aligned grid (froxels), lit through the shadow map, added up front to back with the energy-keeping step | Wronski, "Volumetric Fog: Unified Compute Shader-Based Solution to Atmospheric Scattering" (SIGGRAPH 2014); Hillaire, "Physically Based and Unified Volumetric Rendering in Frostbite" (SIGGRAPH 2015) | `hearth-render/src/fog.rs`, `fog.wgsl` |
| Sun shadow clipmap: rings doubling in size round the camera, moved in whole texels, wide rings updated less often | Clipmaps (Tanner, Migdal and Jones, "The Clipmap", SIGGRAPH 1998); stable cascaded shadow maps (texel snapping, public GPU Gems 3 / Microsoft "Cascaded Shadow Maps" notes); the clipmap levels in Epic's public virtual shadow map docs (idea only) | `hearth-render/src/clipmap.rs` |

## Ideas from public talks, papers and docs (no code copied)

| What | From | Where it went |
|------|------|---------------|
| A world cut into a streamed grid with data layers and merged far proxies (HLOD) | Unreal Engine's public World Partition and HLOD documentation | `hearth-game::world_grid` |
| Meshes and textures made ready off the main thread so streaming never stalls a frame | Unreal Engine 5.8's Fast Geometry Streaming (public release notes) | `hearth-render::Uploader`, `hearth-game::models::prepare` |
| Pieces picked and culled on the graphics card into one indirect draw; pieces streamed a group at a time in pages | Brian Karis, "Nanite: A Deep Dive" (SIGGRAPH 2021 Advances in Real-Time Rendering) | `hearth-render::detail_gpu`, `hearth_detail::pages` |
| Rule graphs that scatter things over ground and along splines, hand edits kept | Unreal Engine's public PCG framework documentation | `hearth-game::pcg` |
| Voxel cuts in a height terrain for tunnels, caves and overhangs | Unreal Engine 5.8's mesh terrain (public release notes); surface nets (S. Gibson, "Constrained Elastic Surface Nets", 1998) | `hearth-game::terrain_cuts` |
| Trees grown toward points of light, thickness by the pipe model | A. Runions, B. Lane, P. Prusinkiewicz, "Modeling Trees with a Space Colonization Algorithm" (2007); K. Shinozaki et al., the pipe model (1964) | `hearth-game::trees` |
| Welded branch tubes whose rings never twist (each ring carried along from the last) | R. L. Bishop, "There is more than one way to frame a curve" (1975), parallel transport frames | `hearth-game::trees` |
