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
| 18 | Abilities, effects, tags and combo windows (ideas only, from public descriptions of gameplay ability systems); closest points of two segments (Ericson, *Real-Time Collision Detection*, 2005, 5.1.9); the separating axis test for turned boxes (Gottschalk, Lin and Manocha, *OBBTree*, SIGGRAPH 1996); golden-section search (Kiefer, 1953) | our own code | `hearth-ability` | done |

## Ideas from public talks, papers and docs (no code copied)

| What | From | Where it went |
|------|------|---------------|
| A world cut into a streamed grid with data layers and merged far proxies (HLOD) | Unreal Engine's public World Partition and HLOD documentation | `hearth-game::world_grid` |
| Meshes and textures made ready off the main thread so streaming never stalls a frame | Unreal Engine 5.8's Fast Geometry Streaming (public release notes) | `hearth-render::Uploader`, `hearth-game::models::prepare` |
| Pieces picked and culled on the graphics card into one indirect draw; pieces streamed a group at a time in pages | Brian Karis, "Nanite: A Deep Dive" (SIGGRAPH 2021 Advances in Real-Time Rendering) | `hearth-render::detail_gpu`, `hearth_detail::pages` |
| Rule graphs that scatter things over ground and along splines, hand edits kept | Unreal Engine's public PCG framework documentation | `hearth-game::pcg` |
| Voxel cuts in a height terrain for tunnels, caves and overhangs | Unreal Engine 5.8's mesh terrain (public release notes); surface nets (S. Gibson, "Constrained Elastic Surface Nets", 1998) | `hearth-game::terrain_cuts` |
| Trees grown toward points of light, thickness by the pipe model | A. Runions, B. Lane, P. Prusinkiewicz, "Modeling Trees with a Space Colonization Algorithm" (2007); K. Shinozaki et al., the pipe model (1964) | `hearth-game::trees` |
