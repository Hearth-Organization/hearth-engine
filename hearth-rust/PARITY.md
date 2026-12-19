# Hearth Engine in Rust: one for one with the current Hearth Engine

The owner, Nov 28, 2026: the Rust Hearth Engine "needs to be on par, a 1 to 1 with the current Hearth Engine". The
rewrite is done only when every line here is `[x]`. Nothing is dropped or cut down without the owner saying so.

How to read it: `[x]` done in Rust (the crate, and what proves it), `[~]` started (what's still missing), `[ ]` not
started. "The current Hearth Engine" is what `engine.json` builds today (O3DE 26.10 with Hearth's changes), the Hearth
tools in `Code/Editor/Hearth*`, and the 35 approved engine screens (`noclip-protocol/notes/hearth-engine-1.1-checklist`
in hearth-workspace).

Count (Dec 7): 117 done, 1 started (the .deb: the owner's version), 1 not started (Noclip Protocol on it), of 119.

## The engine's core (O3DE's framework)

- [x] Entities, components, parents, systems (AzCore, AzFramework entity contexts): `hearth-world`; events between
  components (EBus: queued `send`/`send_to`/`read`, and `listen`/`notify` heard at once), components needing others
  (`require`) and starting and stopping in order (`on_add`, `on_remove`; test
  `components_talk_through_events_need_each_other_and_start_in_order`). Systems on every core: `World::par_for_each_mut` and `par_join` (scoped threads; particles use them).
- [x] Saving and loading the world (serialize context): `hearth-world::scene`, `hearth-game::levels`; older saves
  brought up to date (version converters: `Registry::upgrade` steps per component, levels record each component's
  version, a newer save is refused rather than read wrong; test `older_levels_are_brought_up_to_date_and_newer_ones_refused`).
- [x] Prefabs (Prefab, PrefabBuilder): `hearth-game::prefabs` (groups saved as files, copies that follow the file,
  changes per copy, prefabs in prefabs, unpacking; editor Edit › Save as a prefab, Add › Prefab; test
  `prefabs_place_copies_...`); copies remade the moment their file is saved (from anywhere; `PrefabWatch`); a copy's
  parts changed in place kept as its own changes (`keep_part_changes`, done by the editor's settings; test
  `a_prefab_copys_part_changed_in_place_keeps_the_change`).
- [x] Input (keyboard, mouse, controllers; StartingPointInput): `hearth-game::input`; input contexts (a context's
  own bindings win while it's on, one can block what's below: menus, driving), touch with gestures (tap, double tap,
  long press, swipe, pinch, two-finger drag; Gestures) and an on-screen controller (stick and buttons;
  VirtualGamepad), `hearth-game::touch`; tests in `hearth-game/tests/touch.rs`. Barrier remote input: `hearth-game::barrier` (Barrier/Synergy protocol 1.6, console `barrier host`; test `tests/barrier.rs`).
- [x] Windows and the game launcher (AzFramework windowing, LauncherUnified): `hearth-game::run`; the launcher as
  its own program (`hearth-launcher LEVEL.json`, `hearth-game::launch`: a camera added when the level has none,
  this run's size and full screen); windowed, borderless or exclusive full screen on a chosen screen, the screens'
  resolutions and refresh rates (`Screen`), changed while playing (`Screen::request`); the game's settings file
  (`Settings::path`, `load`, `save`: only changes, the rest of the file kept, never over a broken file); tests in
  `hearth-game/tests/launch.rs`.
- [x] File reading in the background and streaming (AZ::IO Streamer, Streamer gem): `ModelCache::preload` reads
  models in the background; `hearth-game::streaming` (parts of the world in their own level files, read on another
  thread when the camera comes near and added from their anchor, nearest and most important first, a few at a
  time, taken away when far; their models loaded on the window's next frame; test
  `parts_of_the_world_come_in_near_the_camera_and_go_far_from_it`).
- [x] World grid streaming and far proxies (Unreal 5.8's World Partition, HLOD and Fast Geometry Streaming; Iron
  Horizon's continent, Dec 18): `hearth-game::world_grid`. `split` cuts a level into square cells sized by themselves
  (per data layer, the smallest power-of-two size where things share a cell with `per_cell` others, so a town decides
  it and the empty country round it doesn't), each cell its own level streamed by `StreamedLevel` in whole-world
  double-precision places (works with the floating origin); data layers (`DataLayer`) stream on their own and switch
  on and off while playing (`set_layer`); `AlwaysLoaded`, cameras, the sun, terrain, rails and trains stay in the
  level; `gather` brings it all back to edit. Far proxies (HLOD): each cell's things merged into one simplified
  model, a part per colour (pictures averaged in), small things left out, drawn past the loaded cells out to
  `proxies_within` and hidden the moment the cell is in. Quality: `WorldGrid::range` (the laptop's Low: 0.6) and
  `far_proxies` off. Background upload: `hearth-render::Uploader` makes meshes' buffers and textures (mipmaps and
  all) on the reading thread, `ModelCache` makes LODs there too, and streaming places a part's models only once
  they're ready, so the window never waits for a file or an upload. Editor: Level › World grid (Split, Bring back,
  Build the far proxies). Tests `a_big_level_is_cut_into_cells_sized_by_how_busy_it_is_and_comes_back_whole`,
  `a_far_proxy_is_one_simple_model_a_part_per_colour_without_the_small_things`,
  `the_grid_streams_cells_near_the_camera_far_proxies_beyond_and_layers_switch`,
  `models_go_on_the_graphics_card_off_the_window_thread_and_draw_the_same`,
  `far_proxies_look_like_the_town_with_far_fewer_triangles_and_draws` (pictures `world-grid-before-everything.png`,
  `world-grid-after-far-proxies.png`), `a_level_splits_into_a_world_grid_and_comes_back_from_the_level_menu`.
- [x] Archives and compression (Archive, Compression): `hearth-vfs` reads a game's files out of .pak archives (zip,
  as O3DE's) at run time: every pak next to the game mounted in name order, later paks win, loose files win over paks,
  models load from them (`hearth-assets::load`), `hearth-pack pak FOLDER OUT.pak` makes one (already-compressed files
  stored, the rest deflated); test `paks_read_like_a_folder`.
- [x] Jobs and task graph (many cores): `hearth-game::jobs::par_map` (navigation maps build on every core) and
  `jobs::Graph` (jobs that wait for others, side by side on the cores, a failed one skipping what waits for it; test
  `jobs_wait_for_the_ones_they_need_run_side_by_side_and_skip_after_a_failure`). The game's own systems side by side: `World::par_for_each_mut`/`par_join` split a system's components over the cores.
- [x] Logs and crash reports (CrashReporting, CrashHandler): `hearth-logs` reads them; `hearth-game::crash`
  writes a report when a game or the editor panics (message, where, thread, the steps) or crashes outside Rust's
  checks (a driver's memory fault, an abort: a signal handler writes what's safe, then the crash goes on as before),
  in the game's own folder; the editor shows the newest once; tests in `hearth-game/tests/crash.rs`.
- [x] Console commands and variables (CVars, the in-game console): `hearth-game::console` (settings and commands,
  help, history; ` opens it); settings and keys bound to commands (`bind F5 quicksave`, `unbind`, `binds`)
  remembered in the game's file (`Game::remember_console`: only what was changed, defaults taken out, merged,
  atomic with a backup, never over a file that can't be read); tests in `hearth-game/tests/console.rs`.
- [x] Remote tools and remote console (RemoteTools, RemoteConsole): `hearth-game::remote` (`Game::listen_remote`:
  console lines from this computer; `listen_remote_open`: other computers too, with a password, and a beacon on the
  network; `watch`: the game's notes as they happen; `running` and `find_on_network`: the editor finds games) and
  the editor's Remote console window; tests `the_remote_console_runs_lines...`, `hearth-game/tests/remote.rs`.
- [x] Save data (SaveData): `hearth-save` (atomic writes, backup, slots; tests in `hearth-save/tests`).

## Assets

- [x] The Asset Processor (watches files, builds them for the game, keeps a cache, shows progress):
  `hearth-processor` (pictures to DDS textures with mipmaps, BC1/BC3/BC5 by kind; models checked; the rest copied;
  only changed files built again; `hearth-processor --watch`; tests in `hearth-processor/tests`) and its editor
  window, laid out as approved (File › Asset Processor: Working · N at a time, Pause, Process changed files now;
  Done, Left to do with the time left, Failed, Memory used against the safe limit; the queue with each file's kind,
  bar and state (Working, Waiting, Done, Failed: `run_watched` says when each starts); the failed file with why, how
  many times in a row it failed (`Database::tries`), what needs it, Open its log, Try again; keep watching; failures
  go in Console and logs; `asset-processor.png`). Let Claude fix it sends the failure to Claude.
- [x] Model import (SceneAPI, SceneProcessing): `hearth-assets` (glTF, GLB, with skins and animations), `hearth-import`
  (checks), import settings saved per file (`ImportSettings` in `<file>.import.json`: size, Z-up, turn, lights; the
  editor's Import settings, Save and bring it in again; test `model_files_keep_their_import_settings_next_to_them`).
  LODs made on import (`hearth-assets::lod`: two fewer-triangle copies, half and a fifth, by merging close points
  with seams kept; drawn past 12 and 30 times the part's size; `Lods` on each part; Import settings › Fewer
  triangles far away; test `lods_keep_fewer_triangles_and_the_shape`). FBX and OBJ through ufbx (`hearth-assets::fbx`: meshes
  split by material, materials, textures inside the file or beside it, the node tree, in glTF's axes and metres; the
  editor's Import and the asset processor take them; test `obj_and_fbx_models_come_in_as_meshes_split_by_material`),
  with their skeletons (each corner's four strongest bones; test `a_corner_keeps_its_four_strongest_bones`) and
  every animation in the file baked into keys on the bones (Mixamo and the like).
- [x] Textures (ImageProcessingAtom): `hearth-texture` (BC1–BC5, mips, normal maps; BC7 and HDR BC6H by
  Hearth's own encoders, read back by an independent reader in the tests; cube maps from panoramas; presets per
  kind of picture: albedo, normals, greyscale masks, packed maps, emissive, skies), used by `hearth-processor`
  (DX10 DDS for BC7, sRGB and cube maps; Radiance .hdr skies); tests in `hearth-texture/tests` and
  `masks_go_to_bc4_packed_maps_to_bc7_and_skies_to_bc6h_cube_maps`.
- [x] Shaders (ShaderCompiler, AZSL): material shaders from the game's WGSL (`Renderer::add_material_shader`, a
  material file's `shader`): `fn hearth_surface(s: Surface) -> Surface` changes the surface before it's lit, put into
  the built-in shader so it's lit, shadowed and fogged like everything else; mistakes are said, not crashes (test
  `a_material_shader_changes_the_surface_and_a_broken_one_is_said`). Compute shaders: `Renderer::add_compute`.
- [x] Asset bundles and packaging (AssetBundler, BundleLauncher, DeltaCataloger): `hearth-pack` (`hearth-pack pak`),
  bundles read at run time (`hearth-vfs`: .pak files mounted as one folder, later ones win, loose files win), patches
  (`hearth-vfs::make_patch`, `hearth-pack patch`: only what changed or is new since the shipped paks, and what's gone
  taken away once the patch is mounted; test `patches_hold_only_what_changed_and_take_away_what_went`).
- [x] Python asset builders (PythonAssetBuilder), asset validation (AssetValidation): a project's `builders/<extension>.py` builds every file of that kind (`python3 builder.py <file> <folder>`, what it writes are the products, "note:" lines notes, "problem:" lines fail the file's checks; a changed builder builds them again; test `a_projects_own_python_builder_builds_its_files_and_checks_them`).

## Rendering (Atom)

- [x] Layered materials (beyond the current engine; Substrate's idea of slabs, our own build): `hearth-game::layered`
  (`name.layered.json`: whole materials stacked base first, each on top everywhere, as a clear coat, where a picture
  says, in tiling patches or along the surface; worked out once into colour and rough/metal pictures at 128 to 1024
  (the laptop's cheap path), then drawn as one material of the base's kind, so no slower; `UseMaterial` takes them
  like any material file, cached until the file changes; examples: painted steel worn to rust, mossy stone, varnished
  wood), and the editor's Layered materials tab (files and examples, each slab's material and where it goes, the
  pictures, a lit ball, how much each slab shows, the pictures' size). Tests in `layered`, `hearth-game/tests/layered.rs`
  (picture `layered-materials.png`) and the editor's `layered_materials_show_their_slabs_and_what_they_work_out_to`
  (picture `screen-layered-materials.png`).
- [x] The renderer (Atom): `hearth-render` (PBR, sun with soft shadows, 16 lamps, sky lighting and reflections,
  textures with mips, windows), with every part below it done (Particles' own item waits only for a look).
- [x] Nanite-style detail (Meshlets): `hearth-detail` + `hearth-render::add_detail` (render test: 14716 → 4980 → 2246
  triangles by distance).
- [x] The GPU-driven half of Nanite and cluster streaming (Unreal 5.8 parity, Dec 18): each detail model's pieces sit
  in a pool of page slots on the card with a table of its pieces; a compute pass (`detail_cut.wgsl`, one workgroup a
  piece) picks the pieces for the camera by the same rule as the processor, culls them to the view (and to the near
  sun shadow's box for its own list) and writes their triangles into an index list drawn with one indirect draw.
  Paged `.hdetail` files (`hearth-detail --pages`, `hearth_detail::pages`): pieces packed a group at a time into
  pages of about 64 KB, coarsest first; only the table and the coarsest pages are read at first, the rest stream in
  from the file on another thread as the camera wants them (`Renderer::add_detail_file`), the page used longest ago
  that nothing needs let go when the pool is full, and every mix of pages in memory draws without cracks. Quality:
  `Renderer::detail_pool_pages` (pages kept on the card), `detail_on_gpu` off is the processor fallback for weak
  cards. Tests `pages_stream_in_coarse_first_and_every_mix_of_pages_draws_without_cracks`,
  `detail_pieces_are_picked_on_the_graphics_card_like_the_processor_and_stream_from_a_paged_file` (pictures
  `detail-gpu-cut.png`, `detail-cpu-cut.png`, `detail-streamed-start.png`, `detail-streamed-settled.png`).
- [x] Ray tracing (the owner wants it on in every level): `hearth-render::rt` switches itself on on graphics cards
  with ray tracing (sun shadows traced through the real triangles; the shader checked on the build machines by
  `the_ray_tracing_shader_is_valid...`), shadow maps elsewhere; the editor says which and has a switch. The build machines'
  software graphics card has ray tracing too, so `ray_traced_sun_shadows_match_the_shadow_maps` draws them there
  (needs testing on a device: the owner's RTX 5070). Lamp shadows traced too (the nearest three lamps; render test `rt-lamp-shadow.png`). Reflections and bounced light traced too (`fs_rt_light`: one ray along the mirror direction and four
  round each surface, coloured by what they hit, lit by the sun with a shadow ray and by the light from all round; used
  where the screen can't see; render test `rt-reflection.png`, `rt-bounce.png`). Detail models in the rays (their full detail) and bending characters as
  their bones hold them each frame (`bend_points`, the vertex shader's blend; test
  `a_bending_character_is_bent_for_the_rays_as_its_bones_hold_it`).
- [x] Global illumination (DiffuseProbeGrid): `hearth-render` bounced light from what's on screen (a lit red wall
  tints the floor; test `bounce-light.png`). Light probes that remember bounced light from off screen: the reflection probes light what's in their reach (irradiance from their blurriest sizes; test `a_probe_shows_a_red_roof_off_screen...`). Ray traced bounces on cards with ray tracing (they see off screen and behind; test `ray_traced_reflections_and_bounced_light_see_what_is_off_screen`; needs testing on a device).
- [x] Reflection probes and screen-space reflections: `hearth-render` screen-space reflections (shiny and wet floors,
  metal tinted by its colour; test `reflections.png`). Reflection probes: `hearth-render::probes` (8 probes, six views each at 128 px with every size kept, one photographed a frame, blended by reach; render test `probe-reflection.png`).
- [x] Post effects: `hearth-render` finishing pass (bloom, ACES tone mapping, saturation, contrast, warmth, vignette,
  film grain; render test `bloom.png`), ambient occlusion (`ambient-occlusion.png`), FXAA edge smoothing
  (`edges-smooth.png`), the lens (`lens.wgsl`: depth of field that keeps sharp things in front sharp-edged, motion
  blur from the camera's movement; `depth-of-field.png`, `motion-blur.png`), eye adaptation (exposure following the
  picture's brightness over time, within limits; `eye-adapted.png`), TAA (`Post::temporal`, taa.wgsl: each frame
  drawn a fraction of a pixel off on Halton offsets, blended with the frames before where the camera lines them up,
  kept within the pixel's neighbours so nothing ghosts; render test `taa-on.png`); in the editor's Finish. Motion blur from things moving on their own: each thing's place last frame gives every pixel its movement (velocity picture), and a moving thing smears over what's round it too (render test `motion-blur-objects.png`).
- [x] Lights: `hearth-render` spot lights with shadows (up to 4 at once; render test `spot-shadow.png`), shadows from
  all-round lamps (up to 2 at once; `lamp-shadows.png`), cascaded sun shadows (a second, sharper map round the
  camera in big places, moved in whole pixels; render test `near-shadow.png`), lamps with a size (balls of light:
  a soft, wide shine on smooth things the size of the lamp; `Lamp::size`; render test `area-light.png`), tubes and
  panels (`Lamp::length` and `width`: lit from the light's nearest point, the shine where the reflection meets it,
  a panel only from its front; the editor's Lamp › Tube length, Panel width; render test `tube-light.png`,
  `panel-light.png`).
- [x] Materials: `hearth-render` normal, rough-and-metal and glow maps (from glTF too; render test `normal-map.png`),
  material files (`hearth-game::materials`), see-through things drawn after solid ones, farthest first, without
  hiding each other (render test `see-through.png`), baked occlusion from packed occlusion-rough-metal pictures
  (glTF's, and material files' `occlusion_in_red`; render test `occlusion-map.png`). Material types (`MaterialKind`: enhanced with a clear coat, skin with light through it, eye, hair, glass; render test of skin and clear coat), height maps (parallax, and displacement up close), occlusion in a picture of its own (`occlusion_map`).
- [x] Decals: `hearth-render` decals (blot, splat and stain shapes, or a picture; tint or cover), `hearth-game::Stain`
  (blood, mould, wet presets) in levels and the editor (test `decals.png`); wet decals that shine in the reflections
  and decals kept to surfaces facing their way (a floor stain stays off the walls; render test `wet-decal.png`).
  Bumps: raised or sunk-in decals tilt the surface where they paint, lit from the sun's side (`Decal::bump`, `Stain::bump`, the Stain's Bumps slider; test `decals_tint_and_paint_the_floor`, picture `decals-bump.png`).
- [x] Fog and god rays: `hearth-render` god rays (render test `god-rays.png`), height fog (thickest low down,
  worked out exactly along each ray, sun glow through it; `Environment::fog`, the editor's Fog settings; render test
  `fog.png`); the beams' grain is spread into fine noise per pixel.
- [x] Sky (SkyAtmosphere, Stars): `hearth-render` physical sky (sunlight scattered by air and haze, from where the
  sun is; sun disc; stars at night; it lights the scene; tests `sky-noon.png`, `sky-sunset.png`, `sky-night.png`),
  drifting clouds lit by the sun and sky (`Sky::clouds`, `sky-clouds.png`), the moon opposite the sun
  (`Sky::moon`, `sky-moon.png`), or a colour gradient; set in the editor's Sky and light.
- [x] Mesh to rigged character (5.8, Dec 18): `hearth-game::autorig::auto_rig` puts the humanoid skeleton (VRM
  names) into any standing model without one (Tripo3D, Hearth Forge), found from the body's shape in slices (crotch,
  arms, neck, hands, feet), and paints its skin weights (nearest bones on its own side); the result walks in crowds,
  wears cloth and takes retargeted motion. MetaHuman DNA files: `hearth-assets::dna` reads a rig's descriptor and
  definition (joints, hierarchy, neutral pose, face controls, blend-shape channels, meshes) following OpenRigLogic's
  layout (MIT, notice in `hearth-assets/OPENRIGLOGIC-LICENSE.txt`), and writes them. Tests
  `a_model_without_a_skeleton_gets_one_where_its_joints_really_are`, `the_rigged_model_bends_with_its_new_bones_and_is_drawn`,
  `a_dna_rig_reads_back_as_it_was_written`, `a_damaged_or_wrong_file_is_said_in_plain_words`; picture
  `autorig-posed.png`. Dressed models (Dec 18 follow-up): a long skirt, dress or coat that closes the gap between the
  legs down near the floor is noticed (`autorig::legs_hidden`) and the hips and tops of the legs are then placed by
  the character maker's skeleton proportions instead of at the hem (said in the model's notes); test
  `a_long_skirt_hiding_the_legs_puts_the_hips_by_proportion_not_at_its_hem`.
- [x] Skinned meshes (animated characters drawn): `hearth-render` bends meshes by up to 128 bones on the graphics
  card, shadows included (`hearth-game` test `skinned-bent.png`).
- [x] Face sculpting and expressions (5.8's face sculpt tools; anime RPG, Dec 18): `hearth-charmaker::sculpt`: a sculpt
  layer over a mesh (offsets, undo and redo), brushes Grab, Inflate, Smooth, Flatten and Pinch with radius, strength,
  soft edge and mirroring across the face; what's sculpted becomes a face shape (`capture`), mirrored for the other
  side (`mirror_map`, `mirror`) and mixed by strength (`apply`). Tests
  `brushes_shape_only_within_their_reach_mirror_and_undo`, `smoothing_evens_out_a_bump_and_flatten_presses_to_a_plane`,
  `an_expression_is_captured_mirrored_and_mixed_by_strength`, `a_face_is_sculpted_and_given_a_smile_then_drawn`;
  picture `face-sculpt.png`.
- [x] Hair (AtomTressFX): `hearth-game::hair` (strands grown on a patch, falling, swinging, blowing in the wind,
  springing back towards how they grew, keeping their length, bumping off solid things; drawn as thin ribbons facing
  the camera; saved in levels; test `hair_falls_springs_back_blows_and_keeps_its_length`). Strands following a skinned head's bones: `Hair::bone` (test `hair_grows_on_a_skinned_heads_bone_and_follows_it`). TressFX's own shading: strands carry their direction and are drawn as `MaterialKind::Hair` (Kajiya-Kay: two shines along the strand, light wrapping round it and coming through it from behind).
- [x] Cloth (NvCloth): `hearth-game::cloth` (a grid of linked points: pinned by an edge, corners or not at all;
  gravity, wind and force regions; kept out of balls, capsules, cylinders and boxes; both sides drawn, its mesh moved
  each frame with `Renderer::update_mesh`; in levels, the editor and games; tests in `hearth-game/tests/cloth.rs`).
- [x] Cloth worn on characters (Chaos Cloth on skeletal meshes; anime RPG capes and skirts, Dec 18):
  `hearth-game::worn_cloth::WornCloth` (Cape, Skirt, Coat; sized from a humanoid's skeleton by `for_humanoid`): its
  top pinned to bones, the rest falling and swinging, pushed out of capsules on the body, legs and arms, and kept
  within a reach of where it would hang stiff (NvCloth-style motion constraints, more toward the hem) so it never
  tangles or flies off; `ClothQuality` Off (stiff on the bones), Low (laptop) and High; saved in levels, drawn in
  games and the editor. Tests `a_skirt_and_a_cape_swing_with_the_body_and_never_go_inside_it`,
  `a_caped_girl_in_a_skirt_and_one_in_a_coat_are_drawn`; picture `worn-cloth.png`.
- [x] Particles (OpenParticleSystem): `hearth-game::ParticleEmitter` (sparks, dust, smoke, rain presets; rate,
  bursts, cones, gravity, drag, size and colour over life) drawn by `hearth-render` (see-through sorted, or glowing;
  test `particles.png`), in levels and the editor; pictures on particles from files (`picture`), bumping into things
  and bouncing or ending there (`collide`, `bounce`, `die_on_hit`), lit by the lamps, sun and ambient light (`lit`)
  (test `particles_bump_into_things_are_lit_by_lamps_and_wear_pictures`); size and colour over life as curves
  (`size_over_life`, `color_over_life`; test `curves_over_life_go_straight_between_their_points`) and the particle
  editor (its own window: the curves drawn and dragged, points added and taken away, ready-made curves, the colour
  along a life, the main settings, starting from sparks, dust, smoke or rain; test
  `curve_points_stay_in_order_and_inside`). GPU particles (Iron Horizon, Dec 5): `hearth-render::GpuEmitter`
  (`gpu_particles.rs`), tens of thousands per emitter simulated by a compute pass each frame (gravity, drag, wind,
  ground and water planes, bouncing off what's on screen through the depth picture), lit by the sun and sky, soft
  where they meet surfaces; spray, mist, steam, smoke and sparks presets; `ParticleEmitter::gpu` with radius,
  wind, soft, floor, water in the editor (tests `gpu_particles_rise_fall_and_stop_on_the_ground_and_the_water`,
  `gpu_particles_bounce_off_what_is_on_screen`). See-through GPU particles are sorted far to near on the GPU
  (a counting sort by distance in 1024 slices, `gpu_particles_sort.wgsl`) and lit ones are darkened in the sun's
  shadow (`sorted`, `shadowed`; the smoke preset has both; off on the i3 laptop's cheapest setting by leaving them
  unticked; test `gpu_smoke_is_sorted_and_darkened_in_the_shade`). Effects made of modules (Niagara's idea, our own
  build, Dec 18): `hearth-game::fx::Fx`, emitters as stacks of spawn, birth and update modules, events (death, floor
  hit, birth) that start another emitter there, drawn as sorted sprites, a ribbon (trails, sword arcs) or meshes
  (instanced copies that cast shadows); in levels, the editor's Effects tab (the stack, Add under each, a preview
  playing beside it) and the inspector; tests `effects_play_on_entities_and_are_drawn` (`fx-effects.png`),
  `the_effect_editor_shows_the_stack_and_plays_it` (`screen-effects.png`). There's no mockup of the particle editor, so it's laid out as the approved screens are (the
  flame, the emitter's name, how many a second and where they're worked out, Close; Start from Sparks, Dust, Smoke
  or Rain).
- [x] Water (Iron Horizon, Dec 5): `hearth-render::Water` surfaces: the bottom seen through them, bent by the waves
  and fading with depth into the water's colour (per-colour absorption), reflections traced across the screen and
  the sky, the sun's glitter, caustics on the bottom, foam in the shallows and from a foam map, the game's own
  waves from a compute shader's normal map; river and clear-lake presets (test
  `water_shows_the_bottom_fading_with_depth_reflects_and_foams_in_the_shallows`). Planar reflections for what's off screen (a half-size mirror view; render test `water-planar.png`) and big waves that move the surface itself (Gerstner waves on a grid, `wave_at` for floating things; test `big_waves_move_the_water_surface...`).
- [x] Automation (Iron Horizon, Dec 5): the remote console's console lines from outside the game, plus `log [N]`
  (what the game said, a problem repeated a thousand times on one line) and `screenshot [FILE]`; watchers get a
  repeat only at 10, 100, 1000 times (tests `a_problem_repeated_a_thousand_times_is_one_line`,
  `the_console_gives_the_log_and_asks_for_a_screenshot`).
- [x] Huge worlds without jitter (Iron Horizon, Dec 5): a floating origin. `hearth_world::Origin` (double precision)
  with `World::shift_origin`, `global` and `local`; `Physics::shift_origin`; hearth-game's `FloatingOrigin` moves the
  world, its physics, CPU and GPU particles back under the camera every 2 km (in 100 m steps), says so
  (`OriginShifted`), and levels save their origin (tests `a_huge_world_keeps_what_is_near_exact_by_moving_its_origin`,
  `far_out_on_a_long_line_the_world_moves_back_under_the_camera`).
- [x] Weather on every material (Iron Horizon, Dec 5): `Scene::weather` (`Environment::weather` in levels): rain
  darkens and shines surfaces, puddles on flat ground, snow lies on what faces up (less on slopes, none on walls),
  dirt in patches; `Material::sheltered` keeps it off (test
  `rain_darkens_snow_lies_on_what_faces_up_and_shelter_keeps_it_off`).
- [x] Rails and the same physics on every machine (Iron Horizon, Dec 5): `rails::Track` (a measured Catmull-Rom curve,
  loops too) and `rails::RailVehicle` held to it, moved each fixed step by traction, brakes, rolling resistance,
  grade and air drag in double precision, in the same order everywhere; coupled cars keep their gaps; buffers at the
  ends; Rapier built with enhanced determinism (tests
  `a_train_on_its_rails_runs_the_same_on_every_machine_and_its_cars_keep_their_gaps`,
  `a_train_stops_at_the_buffers_and_brakes_never_push_it_back`).
- [x] Instancing and meshes along curves (Iron Horizon, Dec 5): `Renderer::add_instances` (up to 2 million copies a
  set) drawn by `Scene::instanced`, culled on the card each frame to the copies in view and within `max_distance`
  (a near detailed mesh and a far simple one share a set with `min_distance`), drawn with one indirect draw; every
  thing goes through the same copy-aware shaders. `rails::bend_along` lays a mesh (track, road, fence, wire) end to
  end along a curve (tests `many_copies_draw_like_separate_things_and_only_the_near_ones_when_asked`,
  `a_rail_piece_bends_along_a_curve_end_to_end`). `Material::sway` bends grass, crops and branches in the scene's wind. Plants (`foliage::Plants` on a terrain: kinds of model, where each grows, near and far models, sway) are painted with the terrain brush in the editor (Plant <kind>, Ctrl takes away) and drawn as copies (tests `the_brush_plants_evenly_on_the_ground_and_clears_where_it_rubs`, `plants_painted_on_a_terrain_are_drawn_as_copies_near_and_far`).
- [x] Animated crowds (Mass crowds, 5.8's Collections-style switch; anime RPG towns, Noclip hordes, Dec 18):
  `hearth-render::crowd` bakes a character's clips into a picture of bone matrices (`BakedFrames`,
  `Renderer::add_baked_animation`) and plays them on the card per copy of an instanced set (`Instanced::crowd`,
  `crowd_place`: each copy its own clip, speed and start, two frames mixed; impostor cards with `impostor_place`).
  `hearth-game::crowd`: people walking the `hearth-rts` flow fields (stepping apart, sliding along walls, walk or
  stand with feet matched to speed), each drawn by distance as a full character (the nearest few, picked up at the
  same moment of the same clip and handed back when they walk off: `CrowdView::sync_full`), a baked copy, an impostor
  (the character drawn from 8 or 16 sides by its walk's poses, `bake_impostors`) or not at all; `CrowdQuality` Off,
  Low (i3 laptop: 4 full within 6 m, copies to 25 m, impostors to 80 m) and High; `humanoid_walk_and_idle` makes a
  walk for any VRM character. Tests `crowd_copies_play_their_baked_clips_on_the_card`,
  `a_crowd_of_copies_each_in_its_own_time_and_far_impostor_cards`,
  `baked_bones_are_the_bones_the_character_itself_is_drawn_with`,
  `a_crowd_of_anime_characters_walks_drawn_full_baked_and_as_impostors_by_distance`; pictures `crowd-lod.png`,
  `crowd-baked.png`, `crowd-impostor-atlas.png`.
- [x] The ground up close (Iron Horizon, Dec 5): `Material::height_map` traces the view into a height map (parallax
  occlusion: ballast and cobbles stand up and hide what's behind them, fading out by 20 m), and
  `Material::ground_blend` with `Scene::ground` makes a rock's or trunk's foot take the terrain's colour (test
  `stones_stand_up_close_and_a_rock_grows_out_of_the_ground`). Virtual texturing: `hearth-render::vt` (huge ground pictures in 128-texel pages at every size, a page cache sized to the card and a page table, pages loading on other threads; render test `virtual-texture.png`); displacement up close (a finer mesh, each triangle in 16, pushed by the height map within 25 m; render test `displaced.png`).
- [x] Safe asset swaps (Iron Horizon, Dec 5): the asset processor says it's building (`hearth_save::building`,
  ignored when its process is gone) and puts each asset's files in together (`hearth_processor::commit`); the game
  asks `models::assets_building`, waits to bring changed models in until it's done, and reads a changed file whole
  before swapping, keeping the old one when it's half written (tests
  `the_game_can_ask_whether_assets_are_still_building_and_never_sees_half_an_asset`,
  `a_changed_model_waits_for_the_asset_processor_and_a_half_written_one_is_never_loaded`).
- [x] A lost graphics device comes back (Iron Horizon, Dec 5): `Renderer::lost`, and the next frame makes a new
  device on the same window with every mesh, detail model, texture, video texture and compute shader put back under
  its own id (test `a_lost_graphics_device_comes_back_with_everything_on_it`).
- [x] Game compute shaders (Iron Horizon, Dec 5): `Renderer::add_compute` runs the game's WGSL every frame
  (`Scene::compute`), keeping its state between frames; its result is a texture materials use. Comes with WAVES
  (bow waves and wakes), RUTS (snow and mud tracks) and NORMALS (bumps from either) (test
  `game_compute_shaders_run_every_frame_and_their_result_is_a_texture`).
- [x] Terrain (Terrain, GradientSignal, SurfaceData, FastNoise): `hearth-game::Terrain` (hills from layered noise,
  built in chunks, drawn and solid, saved as settings, rebuilt when they change; test `terrain.png`); heightmaps from
  pictures (16-bit PNGs too) and heights painted by hand (`Terrain::paint`, saved with the level; test
  `terrain_comes_from_a_heightmap_and_can_be_painted_by_hand`), steep ground drawn as rock (`rock_slope`; test
  `steep_terrain_is_rock_and_gentle_ground_is_grass`), and the editor's brush (Terrain › Paint the ground in the
  view: drag to raise, Ctrl or Dig down to lower, a ring on the ground, each stroke one Undo; `Terrain::hit`).
  Painted kinds of ground (`Terrain::layers`, `paint_layer`: mud, path, sand, gravel, each its own colour and
  roughness, winning over rock; the brush paints and rubs out; test in
  `terrain_comes_from_a_heightmap_and_can_be_painted_by_hand`). Blended edges: the ground drawn with one picture
  per terrain (`Terrain::ground_picture`, `blend_at`): painted kinds fade into each other across a square, rock
  fades in over a few degrees, roughness blended too; made again after each stroke, the old one let go (test in
  the same). Pictures on each kind (`TerrainLayer::picture`, `ground_picture`, `rock_picture`: streamed as the virtual texture, sharp up close however big; test `each_kind_of_ground_wears_its_own_picture...`), distant detail (each chunk with every 2nd and 4th point far off, skirted; test in `terrain_...`), vegetation (`hearth-game::foliage`: plants painted on, drawn as copies, far models).
- [x] Mesh terrain: tunnels, cuttings, caves and overhangs (Unreal 5.8 parity; Iron Horizon's rail tunnels, Dec 18):
  `hearth-game::terrain_cuts`. `Terrain::cuts` (Dig, Fill, Tunnel) make the ground inside their box a field of
  voxels, meshed with the character maker's surface nets (now shared: `hearth_charmaker::nets`), drawn as ground and
  rock and solid for physics (a mesh body); the height grid drops under the box there. `rail_tunnel` cuts a bore
  9 m across with a flat floor at the rails. Editor: Terrain › Paint the ground › Caves and overhangs (drag digs,
  Ctrl adds rock; each stroke one Undo; Fill every cut in). Quality: `cut_cell` (voxel size). Tests
  `a_rail_tunnel_runs_through_a_hill_open_from_portal_to_portal_and_solid_round_it`,
  `a_tunnel_is_drawn_into_the_hillside` (pictures `terrain-tunnel-before.png`, `terrain-tunnel-after.png`). No seam
  where the two meet (Dec 18 follow-up): the grid leaves a hole exactly where it drops (`Terrain::cut_hole`) instead
  of drawing the drop, the cut part is drawn over just that hole (`terrain_cuts::drawn_triangles`) wearing the
  grid's own ground picture, and the grid's normals and rock blend follow the ground itself, not the drop (they made a
  bright line round the box); test `where_the_voxels_meet_the_height_terrain_no_seam_shows` (pictures
  `terrain-tunnel-seam-*.png`, the plain round the box drawn as it was without the tunnel).
- [x] Rule-based scatter (Unreal 5.8's PCG; Iron Horizon's rail-side, Dec 18): `hearth-game::pcg`. A graph of rules
  on an entity (`PcgGraph`): sources (on the ground, along a track, in a box), filters (slope, height, distance
  from a track, noise clumps, spacing), changes (turn, size, nudge, onto the ground), merge and without, and place (a
  model file or a shape). The same seed always gives the same things with ids that stay put; hand edits to placed
  things (moved, deleted) are kept on top and survive any rule change; placed things aren't saved (made from the
  rules). `PcgGraph::rail_side` (trees off the line, a fence and poles along it). Quality: `density`. Editor: Add ›
  Scatter rules (PCG) and the rules' graph in the inspector (each rule a box with its settings and what feeds it,
  Add a rule, Rail-side preset, Forget the hand edits). Tests
  `scatter_rules_place_rail_side_trees_fences_and_poles_the_same_every_time_and_keep_hand_edits`,
  `scatter_rules_picture_before_and_after` (pictures `pcg-before.png`, `pcg-after.png`).
- [x] Procedural vegetation (Unreal 5.8's procedural vegetation; Dec 18): `hearth-game::trees`. `GrownTree` grows
  trees and bushes by space colonization (points of light in the crown's shape, shifted toward the light; branches
  grow toward them and the light), thickness by the pipe model, shaded twigs drop off; pruned by hand (branch numbers
  that stay put for a seed) or below a height, sculpted by crown shape (round, cone, column), size and lean; drawn as
  bark and leaf cards (leaves sway), as Nanite-style detail models when asked, and saved as a .glb for the terrain's
  plants (`save_model`). Presets tree, bush, fir. Quality: `points`. Editor: Add › Grown tree and its box in the
  inspector. Tests `trees_grow_toward_the_light_thicken_by_what_they_carry_and_can_be_pruned_and_shaped`,
  `a_grown_tree_picture_before_and_after_light_pruning_and_lean` (pictures `trees-before.png`, `trees-after.png`).
  Dec 18 follow-up: the bark is welded (each branch one continuous tube from its fork to a closed tip, rings shared
  at the joints), so as a detail model it really simplifies far away (the test asks for at least a quarter fewer
  triangles); pruning below a height keeps each low fork's main way on (raising the crown) instead of only cutting
  branches off the bare trunk, which took the whole crown.
- [x] Video playback (VideoPlaybackFramework): `hearth-video` (H.264 films, raw or in .mp4, played at their own
  speed, looping or not; pictures made into a film with `Recorder`; test `pictures_make_a_film_and_the_film_plays...`)
  and `hearth-game::video` (`VideoScreen`: a film on a model, glowing like a screen, in games and the editor; test
  `a_film_plays_on_a_screen`).
- [x] Debug drawing in the world (DebugDraw): `hearth-game::debug::DebugDraw` (lines, boxes, spheres, capsules,
  arrows, text at a place in the world, for a frame or for a while, through walls or not; test
  `debug_text_sits_where_its_point_is_and_wears_off`).
- [x] Rendering on two graphics cards (AFR): `hearth-render::afr` (a renderer on each card, meshes and pictures on both, frames shared out in turn; render test). Needs testing on a computer with two cards.
- [x] Built-in shapes and textures (PrimitiveAssets, DevTextures, AtomContent): `hearth-render::shapes` (cube, ball,
  plane, cylinder, cone, capsule, ring, ramp; test `the_built_in_shapes_are_closed_face_outward...`), the editor's Add
  menu with each (solid with matching physics shapes: cylinders and cones in `hearth-physics` too), the dev grid
  texture (`shapes::dev_grid`), the default material library (`materials::library`: concrete, brick, wood, metals,
  glass, water, the Backrooms' carpet, wallpaper and lights...; the editor's Add the default material library, never
  over the project's own files; test `the_default_material_library_goes_into_a_project_without_overwriting`).

### Past 1-for-1: Unreal Engine 5.8's rendering (the owner, Dec 18, 2026: "All of them")

Our own versions, from public papers and talks (credited in BORROWED.md), never Unreal's code. Each has an off
switch and a cheap setting for the i3/Intel laptop.

- [x] Temporal upscaler (TSR-style): `Post::upscale` Off / Quality (67 %) / Balanced (58 %) / Performance (50 %),
  `Post::upscale_sharpen`; the 3D picture is drawn smaller a whole drawn pixel off each frame (a longer Halton
  cycle), and `tsr.wgsl` rebuilds it at full size from the full-size history (Catmull-Rom fetch, variance clip,
  each sample weighted by how close it lands, movement from the velocity picture, frames' worth kept in alpha);
  depth of field and motion blur run before it on the small picture, bloom and grading after it at full size.
  The player's choice in the game's screen settings (`Settings::upscale`), the editor's Finish › Upscaler. Render
  tests `tests/upscale.rs` (`upscale-before-*.png`, `upscale-after-*.png`: closer to full size than a plain
  stretch at every quality, no trail while moving). Not yet: texture mip bias at the smaller size.
- [x] Many shadowed lamps (MegaLights-style): `Scene::lamp_shadows` / `Environment::lamp_shadows` Off / Low (24
  views of 128 px, 3 drawn a frame: the laptop) / Medium (64, 8) / High (128, 16) / Max (256, 32);
  `hearth-render::many_lights`: past the first 4 spots and 2 lamps, the lamps that matter most to the camera (bright,
  near, in view) share an atlas of shadow views (a spot or panel one, a ball or tube six), keep their views while
  chosen, new or moved lamps drawn first and the rest again in turn; a view not drawn yet shines unshadowed. All
  4096 clustered lamps can take part. The editor's Sky and light › Shadows for many lamps. Unit tests (choice,
  budget, moved lamps) and render test `tests/many_lights.rs` (a ceiling of 100 panels: `many-lamps-before.png`,
  `many-lamps-after-low.png`, `many-lamps-after-high.png`). Not yet: ray-traced lamp shadows past the nearest three.
- [~] World-space light from all round (Lumen Lite-style): `Scene::gi` / `Environment::gi` Off / Low (12 x 12 x 6
  probes 3 m apart, 1 a frame, 8 px views: the laptop) / Medium (16 x 16 x 8, 2 m, 3) / High (24 x 24 x 12, 1.5 m,
  8); `hearth-render::gi`: a probe grid round the camera that moves in whole cells (only the slots falling off one
  side are forgotten), each probe six tiny views drawn with the scene's own lighting (the grid's included: more
  bounces each time) and averaged on the card into an ambient cube; points lit by the eight probes round them
  (those behind the surface count little); near probes come round every few frames, far ones now and then; on top
  of the sky, the reflection probes and screen-space bounce. The editor's Sky and light › Light from all round.
  Unit tests (the grid following the camera, the order) and render test `tests/gi.rs` (a closed room under a bright
  sky: `gi-before.png`, `gi-after.png`; red bounced across the room: `gi-lamp-before.png`, `gi-lamp-after.png`).
  Not yet: the ray-traced update on RT cards (rays instead of the six views), probes moved out of walls.
- [x] Accumulation depth of field and both shapes from one movie render (Movie Render Queue-style): `Cinematic::lens`
  (`hearth-render::MovieLens`: focal length, f-number, focus distance, pictures per frame, shutter) averages several
  pictures per frame in linear light (`hearth-render::accum`): the camera moved across the lens's opening looking at
  the focus point (true lens blur), and moments across the shutter (motion blur). `Cinematic::vertical` (on by
  default, the owner's rule): each frame drawn once as an open-gate square, the landscape film its middle rows and
  the vertical (9:16) film its middle columns (`render_movie_shapes`; the editor writes `name.h264` and
  `name-vertical.h264`). The editor's Cinematics › Movie lens. Unit tests (the focus plane stays still, linear
  averaging, the crops) and render test `tests/accum.rs` (`movie-dof-before.png`, `movie-dof-after.png`,
  `movie-landscape.png`, `movie-vertical.png`); the editor's film test checks the vertical film.
- [x] Volumetric fog (froxels) with fog volumes and light scattering: `Scene::volumetric` / `Environment::volumetric`
  (`hearth-render::fog`: Off / Low 80 x 45 x 32, the first 8 lamps: the laptop / Medium 120 x 68 x 48 / High 160 x 90 x
  64, every lamp of the first 64; reach, beams toward the light (Henyey-Greenstein), brightness, lamps on or off),
  `Scene::fog_volumes` from `FogBox` components (saved in levels): a compute pass fills a grid in front of the camera
  with the height fog and the boxes, lit by the sun through its shadow map, the lamps and the light from all round;
  a second adds it up from the camera; every surface and the sky look it up (it takes the height fog's and god rays'
  place while on; reflection probes, the probe grid and the water mirror keep the plain height fog). The editor's
  Fog › Volumetric fog. Unit tests (the slices, the shaders valid) and render test `tests/fog.rs` (sunlit air
  brighter than the air under a roof: `fog-volumetric-before.png`, `fog-volumetric-after.png`; a lamp glowing in
  the mist and a fog box: `fog-lamp-before.png`, `fog-lamp-after.png`). Not yet: lamp shadows in the air, smoothing
  the grid over frames.
- [x] Sun shadows for big worlds (a clipmap, the idea behind virtual shadow maps' clipmap levels): `Scene::sun_clipmap`
  / `Environment::sun_clipmap` Off / Low (4 rings of 1024 px from 10 m: the laptop) / High (6 of 2048 from 8 m,
  256 m) / Max (8 rings, 1 km); `hearth-render::clipmap`: rings round the camera each twice as wide, moved in whole
  pixels, the first drawn every frame and wider ones every 2, 4, 8... frames (at once when the camera nears a ring's
  edge or the sun moves), the view each was drawn with kept until it's drawn again; points use the sharpest ring
  holding them, blended into the next near its edge; the whole-place map past the last ring; the near and middle
  cascades step aside. The editor's Sky and light › Sun shadows far off. Unit tests (rings double and hold the camera,
  wide rings drawn less often, whole-pixel moves) and render test `tests/clipmap.rs` (a field of poles 1.2 km of
  ground: `sun-clipmap-before.png`, `sun-clipmap-after-low.png`, `sun-clipmap-after-high.png`). Not yet: virtual
  pages (only drawing the parts of each ring that changed).

## Physics (PhysX)

- [x] Physics (PhysX Common, Core): `hearth-physics` (Rapier: bodies, balls, boxes, capsules, meshes, rays, pushes,
  touches, a character controller: `Physics::walk`; collision layers, each shape on one and bumping into the ones it
  picks, followed when they change; joints (weld, hinge with stops and a motor, ball, slider, rope, spring) to another
  body by name or to the world, that can break, saved in levels and set in the editor; heightfield ground, which
  terrain now uses; rays with the point and the surface's facing, swept shapes and overlaps, each on chosen layers;
  tests `layers_say_what_bumps_into_what...`, `sweeps_and_overlaps...`, `joints_hinge_hang_weld_and_break`,
  `a_grid_of_heights_is_solid_ground...`); force regions (wind, fans, a push out from a middle, water's drag;
  test `force_regions_blow_push_out_and_slow_things`); ragdolls (`hearth-game::ragdoll`: a capsule per bone,
  ball joints, the bones following them, the animation waiting; test `a_ragdolled_leg_falls_over...`); ball joints
  held within a swing limit, which ragdolls use for how far each joint bends (`Joint::swing`, `Ragdoll::bend`; test
  `ball_joints_swing_only_as_far_as_their_limit`); a project's own collision layer names (`collision-layers.json`,
  `layers::Names`, shown in the editor; tests `projects_name_their_own_collision_layers`,
  `a_projects_layer_names_come_from_its_folder`).
- [x] Physics debug view (PhysX Debug): `DebugDraw::draw_physics`, console `physics_view 1` (test `physics-view.png`).
- [x] Destruction (beyond the current engine; the ideas of Chaos destruction and its Dataflow set-up, our own
  build): `hearth-fracture` (Voronoi fracture of closed meshes with capped cuts, L-shaped and slanted sections
  filled; geometry collections whose bonds are as strong as the face two pieces share; damage that breaks bonds;
  clusters that fall as one body while anchored ones stand; crumbs joined to neighbours; `.hfracture` files; a graph
  of steps: own mesh or box, sites spread or round a hit, fracture, strength, anchor, join small pieces; tests in the
  crate), Rapier pieces (`ShapeKind::Hulls`: convex hulls as one body, `StartVelocity`, `Physics::is_sleeping`),
  `hearth-game::destruction` (`Destructible` saved in levels; baked in the editor or broken round the hit while
  playing; `Damage` / `blast`; chunks split when their bonds part and are thrown from the blast; debris rests, then
  shrinks away, never more than `DestructionSettings::most_debris`; tests `hearth-game/tests/destruction.rs`, picture
  `destruction-wall.png`), and the editor's Destruction tab (steps as dragged nodes with wires, the pieces drawn
  pulled apart, Bake; the Breaks section and part; test `destruction_breaks_the_picked_wall_and_bakes_its_pieces`,
  picture `screen-destruction.png`).

## Sound

- [x] Sound (AudioSystem, MiniAudio): `hearth-audio` (3D sound on entities, muffled behind walls, room echo);
  mixing (`hearth-audio::mixer`: buses with their own loudness and mute, ducking, music fading from song to song;
  saved in levels; the editor's Mixing and Music settings and each sound's bus; test
  `buses_mix_duck_and_music_fades_from_song_to_song`); sound events and banks (`hearth-audio::events`: an event picks
  one of its sounds, never the same twice in a row, at a loudness and pitch between limits, through its bus; a bank
  file lists sound files and events; test `events_pick_a_different_sound_each_time_and_banks_load_them`). The Audio
  controls window (banks: sound files by name and events, each event's sounds, loudness, pitch, bus and range,
  problems said as they're made, Try it, saved atomically and never over a broken bank; test
  `banks_are_found_checked_and_saved_never_over_a_broken_one`). Its approved look: the Audio window (Audio and mixing,
  below).
- [x] Microphone (Microphone): `hearth-audio::microphone` (the default input device as mono samples, how loud it is
  now, the last ten seconds kept; no microphone is a plain reason; test `the_microphone_is_heard_or_its_absence...`).
- [x] Sound graphs (beyond the current engine; the MetaSounds idea, our own build): `hearth-audio::graph` (nodes:
  parameters the game sets while it plays, oscillators, white and pink noise, envelopes, swept state-variable
  filters, gain, mixing, echoes, drive, value ranges; checked for loops and missing wires in plain words; played
  through Kira by `Audio::play_graph` with a handle that sets parameters and stops it, no allocation while playing;
  rendered offline and saved as `.wav`; `.hsound` files; templates: engine hum by rpm, laser shot, wind by strength,
  footstep), and the editor's Sound graphs tab (files and templates, the node graph to drag and wire, the picked
  node's settings and wires, the parameters to try, the waveform, how much work it is, Play and Stop, Save and Save
  as .wav). Tests in `graph`, `tests/audio.rs` (`sound_graphs_play_through_kira_and_are_drawn`, picture
  `sound-graph-templates.png`) and the editor's `sound_graphs_show_the_nodes_and_the_waveform` (pictures
  `screen-sound-graph-engine.png`, `screen-sound-graph-laser.png`).

## Animation and cinematics

- [x] Animation (EMotionFX): `hearth-anim` (state machines, blends), `hearth-game::Animator` (glTF skeletons and
  clips played on the bones, saved in levels), crossfades between clips, blend spaces on real bones (clips along a
  value, kept in step), root motion (the clip walks the model, feet planted), two-bone IK (`TwoBoneIk`: a foot or
  hand reaching a point, bending towards a pole), the ragdoll link (`hearth-game::ragdoll`); tests in
  `hearth-game/tests/animation.rs`; longer IK chains (`ChainIk`, FABRIK: spines, tails, cables) and look-at
  (`LookAt`, turning a head at most so far), saved in levels (test `chains_reach_and_heads_look_within_their_limit`);
  a full-body IK solver and a small Control Rig (Dec 18): `hearth-game::rig::ControlRig` (saved in levels), steps run
  on the pose after the animation each frame: `Reach` gathers where hands, feet and hips should be, `FullBody`
  solves them together (`solve_full_body`: the hips shift as freely as allowed while the legs keep their feet,
  the upper body leans toward a hand out of reach, each limb reaches exactly with knees forward and elbows back),
  `LookAt`, `Offset` by game values, and `Physics` (Control Rig Physics: a tail, ponytail or charm swinging and
  springing back inside the rig); places from game values (`values`), bones or fixed points; a missing bone is
  said in `notes`; the rig starts from the animation every frame. Tests
  `the_whole_body_leans_to_reach_further_than_an_arm_can_and_keeps_its_feet`,
  `the_hips_drop_to_crouch_when_the_feet_go_down_and_the_knees_bend_forward`,
  `a_tail_swings_behind_when_the_body_moves_and_springs_back`, `rig_steps_read_values_and_say_what_is_missing`,
  `a_girl_reaches_down_for_a_point_with_her_whole_body_and_looks_at_it`; picture `rig-reach.png`.
  animation graphs (`hearth-game::AnimGraph`: states with a clip each, rules tested on values the game sets, "*"
  from any state, only at a clip's end, blended with the crossfade; console `anim_value`; saved in levels; tests
  `the_graph_follows_its_rules_and_tells_the_animator`, `a_broken_graph_says_what_is_wrong`) and the editor's
  Animation graph window (boxes and arrows, dragged and picked, values tried while playing; test
  `states_are_made_renamed_and_taken_away_with_their_rules`), blend trees inside a state (clips along a value, in
  the window too). Its approved look: the Animation screen (Animation editor, below; Change the rules opens the
  graph, which has no mockup of its own).
- [x] Webcam motion capture and live motion (Live Link, 5.8's webcam mocap; Dec 18): `hearth-game::vmc` speaks the
  VMC protocol (OSC over UDP, port 39539) that webcam capture apps (XR Animator's full-body webcam capture, VSeeFace,
  Webcam Motion Capture) send: `VmcReceiver` (never blocks), `VmcSender` (streams a pose out), and `LiveLink` on a
  character (saved in levels) turning its bones as they arrive, with a plain status (listening, nothing heard yet,
  live, a port in use). `hearth-game::mocap` solves a body tracker's landmarks (MediaPipe Pose's numbering,
  `from_mediapipe`) into bone turns (`solve_body`: the body's facing, each limb aimed) and face landmarks into face
  shapes (`solve_face`: blinks, the mouth open, a smile). The tracker itself runs as a separate app. Tests
  `osc_messages_and_bundles_read_back_as_they_were_sent`, `a_pose_sent_over_the_network_arrives_as_it_was`,
  `landmarks_pose_the_body_and_the_face`, `a_pose_streamed_in_over_vmc_turns_her_bones`; picture `mocap-pose.png`.
- [x] Motion matching (MotionMatching): `hearth-game::motion_matching` (every moment of every clip described by the
  root's speed and where it's heading; a few times a second the best match for how the game wants the body to move
  is blended to; test `the_moment_that_matches_how_the_player_moves_is_played`).
  Stronger (Dec 18): each moment described by the root's trajectory 0.2, 0.4 and 0.8 s on and which way it faces
  then, its speed, and the feet's places and speeds (`features`), each kind scaled by its spread and weight
  (`FeatureWeights`); what the game wants becomes a trajectory along a critically damped spring from a steered body
  (`predict`, `MotionMatching::facing` for strafing), searched in a k-d tree (`KdTree`, the same answer as trying
  every moment); the playing moment is kept unless another is better by `switch_bias`; `predicted` for the debug
  view. Tests `the_kd_tree_finds_the_same_nearest_as_trying_every_one`,
  `the_trajectory_eases_toward_what_is_wanted_and_turns_to_face_it`, `the_pose_keeps_a_stride_going_when_the_trajectories_tie`,
  `turning_and_strafing_are_picked_by_where_the_body_will_go_and_face`.
- [x] Cinematics (Maestro): `hearth-anim` timeline and `hearth-game::cinematics` (saved in levels: camera cuts,
  things moved and turned between eased keys, console lines at moments; the game sees through the shot's camera).
  Rendering a movie (`cinematics::render_movie`, the editor's Render a movie: an H.264 film through the shots'
  cameras; test `a_cinematic_renders_to_a_film_that_plays_back`); tracks for any number in any saved component
  (`ValueTrack`: a lamp dimming, a joint's motor; test `a_cinematic_dims_a_lamp_through_a_component_track`), keyed and
  shown in the editor's Cinematics window.
  A skeletal animation track (Sequencer's, Dec 18): `Cinematic::animations` (`AnimTrack`: clips placed on the
  timeline per character, each with its start in the clip, speed, looping, and a blend from the clip before;
  `AnimTrack::weights`, `apply_animations`; a missing clip or character is said); saved in levels. Test
  `a_cinematic_plays_clips_on_a_character_and_blends_from_one_to_the_next`; picture `cine-skeletal-track.png`.
- [x] Retargeting with chains (5.8's IK Retargeter, Dec 18): `hearth-game::retarget_chains`: a `ChainMap` (spine,
  head, arms, legs or any added; saved; `check` says what doesn't fit) over `retarget`'s turn-for-turn match; IK
  chains put hands and feet where the motion's went, scaled by the character's own limb length (differing
  proportions), bending the limb to reach (`reach`); planted feet found in the motion (`contacts`) stay exactly where
  they were put down. The chain editor (`hearth-editor::retarget_pane::chain_map_ui`: drop-downs of the joints that
  exist, Reach and Planted feet switches, chains added and taken away). Tests
  `chains_are_made_checked_and_said_when_they_dont_fit`,
  `feet_land_where_the_motions_did_scaled_to_her_legs_and_planted_feet_never_slide`,
  `the_chain_editor_shows_every_chain_and_says_what_doesnt_fit`. Its own editor tab (Game › Retargeting…, Dec 18
  follow-up): pick the character (models with humanoid bones) and the motion (the project's .bvh files or the
  standing pose that comes with the engine), Fill the standard chains, Try it, Save (kept with the character's import
  settings, never over a broken file); test `retargeting_has_its_own_tab_where_the_chains_are_set_tried_and_saved`
  (picture `screen-retargeting.png`). Controllers move about every editor panel (`hearth-editor::pad`: D-pad moves the
  focus, bumpers step through, A presses, B backs out).
- [x] Tweens (ScriptedEntityTweener): `hearth-game::Tweens` (move, turn, size; six easings; once, loop, there and
  back; delays; saved in levels; test `tweens_states_and_popups`).

## Scripting

- [x] Scripts: `hearth-script` (Hearth Script, reloads when saved), run in the game (`hearth-game::scripting`: a
  `Script` on an entity hears start, tick, touches, presses, timers and other scripts' events, and moves, hides,
  destroys, sends events, waits, runs console lines; mistakes are notes and the last good version keeps running),
  script events (ScriptEvents: `send`, `when`), expression evaluation (ExpressionEvaluation: `evaluate`, `eval`);
  tests in `hearth-game/tests/scripting.rs`. Lua (the game's existing Lua): `hearth-game::lua` (Lua 5.4, O3DE-style tables with OnActivate, OnTick, OnDeactivate, OnEvent; reloaded when saved).
- [x] Script Canvas (visual scripting: ScriptCanvas, ScriptCanvasPhysics, ScriptCanvasDeveloper, ScriptCanvasTesting):
  started as script blocks (stacks that become Hearth Script); node graphs with wires (`hearth-editor::graph`: When,
  Say, Set, Change, If with yes and no, Repeat, Do boxes; wires followed into blocks and Hearth Script; circles and
  boxes nothing reaches said; the editor's Script graph window: drag boxes, click a way out then a box to wire;
  saved as `.graph.json` beside the `.hs`; graph tests `a_graph_follows_its_wires_into_a_script_that_runs`,
  `circles_and_boxes_nothing_reaches_are_said`), physics boxes through the game's events (`touched`) and actions
  (`push`). And the approved Script Canvas (File › Script Canvas): blocks with plain names on a dotted canvas
  ("When the player enters" with its trigger and who; "Has the keycard?" with Yes and No; "Open the door" with its
  sound and seconds; "Say a line"), wires from each way out, dragged and panned; the Blocks list (When: Player enters
  an area, A light dies, An entity sees the player; Do: Play a sound or line, Open close move, Send to another level,
  Shift the rooms; more by searching Add a block), added after the chosen block and wired on; saved by itself with
  its script, which goes on its trigger; while playing the block that just ran lights up (`ran`, `ScriptTrace`).
  Describe it, Claude builds it opens the Claude panel with the ask begun. In the game: `has`, `give`, `take`, `play`,
  `open`, `close`, `go_to` (the launcher opens that level), `shift_rooms` (the generated rooms built again),
  `light_died` and `sees_player` (from hunters) events, lines said shown as subtitles. Tests
  `canvas_blocks_read_plainly_and_only_run_for_the_player`, `keycards_doors_dying_lights_and_lines_work_in_scripts`,
  `the_script_canvas_builds_the_exit_door`, picture `screen-script-canvas.png`.
- [x] Python in the editor (EditorPythonBindings) and automation (ScriptAutomation): `hearth_editor.py` (written next to the editor's session) drives the open editor through its link (`Editor().level()`, `place`, `screenshot`, ...); View › Python scripts runs the project's `scripts/*.py` (test `the_bridge_checks_its_token_and_hands_requests_to_the_frame`). Not QtForPython (the editor isn't Qt).

## Game systems

- [x] Cameras (Camera, CameraFramework, StartingPointCamera): `hearth-game::View`, `Fly`, `FirstPerson`, and
  `hearth-game::cameras`: `Follow` (behind a thing, turning with it, catching up, coming in front of walls),
  `Orbit` (round a thing with the look controls and zoom, between pitch and distance limits), `Shake` (trauma that
  wears off; the console's `camera_shake` turns it down or off), and `Cameras` (cut or blend between cameras;
  cinematics' shots still cut in); saved in levels; tests in `hearth-game/tests/cameras.rs`.
- [x] Movement (StartingPointMovement): `hearth-game::Fly`, `FirstPerson` and `Walker` (walk, sprint, crouch, jump,
  steps, slopes, walls; test `the_player_falls_walks_climbs_a_step_stops_at_a_wall_and_jumps`), `hearth-kits`
  platformer.
- [x] Navigation (RecastNavigation): `hearth-nav` (maps built from levels with physics rays, stacked floors, kept
  from walls, no ledges; A* straightened; `Navigator` walks monsters there: test `a_monster_walks_itself_through_
  the_doorway`), `hearth-rts` flow fields, walkers steering round each other (`Navigator::room`; test
  `walkers_coming_at_each_other_steer_round_and_both_arrive`), jump, ladder and drop links that ways use and
  navigators cross (`NavMap::add_link`; test `links_take_walkers_up_ladders_and_across_gaps`), part of the map
  rebuilt when something moves (`NavMap::rebuild`: a door shuts, a crate is pushed; test
  `part_of_the_map_is_rebuilt_when_a_door_shuts_and_opens`).
- [x] Game UI (LyShine, LyShineExamples, UiBasics, TextureAtlas): `hearth-game::ui` (interface layers over the game,
  the pointer freed for menus, HUD bars, crosshair, prompts; test `hud.png`), texture atlases (`hearth-texture::atlas`:
  pictures packed into one texture with bleed-free borders, found by name, an index kept beside it; test
  `pictures_pack_into_one_texture_and_are_found_again`), UI canvases in files (`hearth-game::canvas`: panels, text
  with the game's values, bars, buttons the game hears, placed by anchors at any window size, the "canvases" layer;
  test `canvases_from_files_place_their_parts_show_values_and_hear_buttons`). Pictures on canvases (`Kind::Picture`,
  from the canvas file's folder, tinted; a missing one said on the screen), made in the Game UI editor. The military HUD look
  (Noclip Protocol's approved Player HUD: `hearth-game::military_hud`, Game UI editor › Start from the military HUD;
  compass tapes and lit blocks (`Kind::Compass`, `Kind::Segments`), panels that fade, words aligned and wrapped in
  their box, the mockup's own icons; tests `the_military_hud_has_every_part_of_the_approved_picture_and_fits_the_screen`,
  `the_military_hud_shows_the_games_values`, picture `screen-military-hud.png`, needs checking against the mockup).
- [x] Game states (GameState, GameStateSamples): `hearth-game::states::GameStates` (a stack; pausing states stop
  gameplay while menus still run).
- [x] Message popups (MessagePopup): `hearth-game::popups::Popups` (title, message, buttons, answers by id).
- [x] Achievements, local users, presence, in-app purchases (Achievements, LocalUser, Presence, InAppPurchases):
  `hearth-game::achievements`: achievements with goals, kept per local player (up to four, each with a controller
  and a folder; atomic, a backup, never over a broken file), "Achievement unlocked" notes, console commands, and
  presence written for Hearth OS, and the list screen in the game (done ones first, then the nearest, with progress
  bars; hidden ones stay "???" until unlocked; console `achievements_screen`). In-app purchases (`hearth-game::store_link`: products, buy, restore, consume; the test store keeps them in the player's folder) and Steam achievements (Steam's own library opened when the game runs from Steam; needs testing on a device; tests `tests/store_link.rs`).
- [x] Multiplayer (Multiplayer, MultiplayerCompression, AzNetworking, CertificateManager): `hearth-net` (GGRS rollback
  for order-based games) and `hearth-game::net` (a host and joining games: entities marked `Replicate` sent as they
  change with their components, parents and removal, moving things gliding between updates, each player's held
  actions and axes read by the host, messages both ways, a password, larger messages deflated; tests in
  `hearth-game/tests/net.rs`), the joining player's own movement predicted (`ControlledBy`, `Predicted`: moved by
  their input at once, eased back only when it drifts from the host; test
  `the_joining_players_own_thing_moves_at_once_and_is_only_corrected_when_it_drifts`). The co-op lobby is the editor's Co-op window.
  Encryption of the link itself: X25519 keys, HKDF-SHA256 with the password, ChaCha20-Poly1305 (protocol 3; test in `tests/net.rs`).
- [x] Networking upgrades (beyond the current engine; our own build of the ideas of relevancy, RPCs, lag
  compensation and dedicated servers, protocol 4): relevance (`Host::radius`, a thing's own `Relevance` with its own
  reach or kept to its owner; nearest first, far things updated every few updates, things out of reach leave a
  player's game and come back; the Co-op window's "Each player gets"), calls on a component both ways (`Join::rpc`,
  `Host::rpc`, the host's `RpcRules`: on the caller's own things or from anyone, refusals in plain words), lag-
  compensated shots (`hearth-game::lagcomp`: the last second of where shared things with body shapes were, a shot
  checked where its player saw them, up to `Host::max_rewind`; `Join::shoot`, `NetEvent::Shot`, `Host::rewound_ray`),
  and a dedicated server (`hearth-game::server`, the `hearth-server` command: no window, software graphics when there
  are any, a password needed). Tests `tests/net_upgrades.rs` and `lagcomp`'s own.
- [x] Genre kits (Hearth's): `hearth-rts`, `hearth-kits`, `hearth-levelgen` (tests in each crate).

## Gameplay, physics, tools and audio (beyond the current engine: the UE 5.8 audit, Dec 18, 2026)

Our own builds of ideas the audit (`hearth-workspace` `hearth/research/2026-12-18-engine-vs-ue58`) found missing;
never Unreal code. Each has a cheap path for the i3 laptop.

- [x] Gameplay abilities and combat (the Gameplay Ability System's ideas): `hearth-ability`. Dotted, counted tags
  with queries; attributes with base and current values, limits and caps from other attributes (health under max
  health); instant, lasting and periodic effects with modifiers (add, multiply, set), stacking, cleansing and tags;
  abilities with costs, cooldowns, needed and blocking tags, cancelling, effects on the user, at the end and on
  what's hit, scaled by an attribute; armor; hit and hurt boxes (spheres, capsules, turned boxes), swept swings,
  one hit per swing on the best hurt box (head shots), shots along a line; combos driven by the clips' windows
  (`hit`, `combo`, any other) with an input buffer, following the animation's clock (hit stops); every refusal in
  plain words; the abilities file (`abilities.json`, atomic with a backup, never over a broken file). In the game:
  `hearth-game::combat` (`Combatant` saved in levels, weapons held in a named part, the player's buttons, a move
  plays its clip, the file reloads when saved); Hearth Script (`use_ability`, `press`, `apply_effect`, `attribute`,
  `has_tag`, …; `when hit(…)`, `when died(…)`, …) and Lua (`Ability.*`, `OnEvent`). Editor: Level › Abilities and
  combat (abilities, effects, combos on a timeline, attributes, problems, Try it on a dummy) and the Fighter section
  and part. Tests: `hearth-ability` (units, `tests/fight.rs`: the sword combo, a dodge, burning, the rifle),
  `hearth-game/tests/combat.rs`, editor `abilities_and_combat_show_the_combo_and_try_it_on_a_dummy`; pictures
  `ability-combo.png`, `screen-abilities-combo.png`, `screen-abilities-heavy-slash.png`.

## The editor (O3DE's editor and tools)

- [x] Sandboxes (beyond the current engine; the idea of UE 5.8's editor Sandboxes, our own build): `hearth-editor::sandbox`
  and the Sandbox tab (Level › Sandbox): start one over a saved level (each thing gets a tag, so it's known again
  after undo), every change listed (added, removed, changed and which parts, moved to another parent), the ticked
  ones merged into the level's file (no tags in it) while the rest stay to try, Save keeps the sandbox (never the
  level), several kept per level next to it (`.sandboxes/<level>/`), throw it away and the level comes back. Tests
  in `sandbox` (changes by tag whatever the numbers, selective merge, files) and the editor's
  `a_sandbox_keeps_changes_apart_and_merges_only_the_ticked_ones` (picture `screen-sandbox.png`).
- [x] The editor: `hearth-editor` (the level view, list, settings, undo and redo, copy, delete, Play and Stop, click to
  pick, Move/Turn/Size handles, spot lights, the finish and god ray settings, save and open), with every part below.
- [x] Project Manager (ProjectManager): `hearth-project` (projects, engines, gems, `create`, `register`) and the
  editor's File › Projects window: the projects, each one's engine and problems, gems switched on and off safely,
  new projects, working on a project's levels, each project's picture (from its project settings), building its
  files (the Asset Processor on it), taking one off the list with its folder kept (test
  `a_project_comes_off_the_list_and_its_folder_stays`). Its approved look: the Hub, which replaces the Project
  Manager (the owner, Nov 25), below.
- [x] Lua editor (LuaIDE): the editor's Scripts window for Hearth Script (Hearth's Lua): the folder's scripts,
  colours, checked as you type with the mistake's line underlined and how to fix it, saved atomically, new scripts.
  Finding where a name is used (whole words, across the folder's scripts; click to open; test
  `a_name_is_found_where_it_is_used_as_a_whole_word`). Stepping through a script while the game runs: stop points on lines, the run recorded with its values, Step, Step over, Step out, Back and Continue while the game waits (`hearth-script::debug`; tests `hearth-script/tests/debugger.rs` and the editor's).
- [x] Grey-box modelling (WhiteBox): editing shapes' faces and edges: `hearth-game::whitebox` (faces pushed, pulled,
  extruded, made smaller or bigger; drawn and solid; saved in levels) and the editor's Add › Grey box (Alt+click a
  face, then Pull out, Push in, Extrude, Smaller, Bigger); edges and corners moved, faces cut in two (the faces round
  them kept closed), boxes joined, a grey box written as a glTF model (test
  `grey_boxes_move_edges_and_corners_cut_join_and_become_models`; the editor's Cut in two and Make a model file of
  it, a handle on the picked face to drag it out or in, a handle on each of its edges to raise or lower it (ramps,
  sloped roofs; Shift: out or in across the face), and Join another grey box into this one). It has no mockup of its own: its handles are the approved viewport's
  (ember, with light edge handles), its settings in the Inspector as the approved screens are.
- [x] Profiler (Profiler, ImGui's views): `hearth-game::profile::Profile` (each system, physics, walking, drawing;
  frame-time graph), recordings (every frame's parts kept, saved, and looked through: the slowest frames, each
  part's average and worst; the Profiler tab's Record and Look through; test
  `a_profiler_recording_is_kept_saved_and_looked_through`); graphics card timings of each part of the frame
  (`hearth-render::gpu_times`: shadows, depth, solid things, decals and reflections, particles and lines, the
  finishing pass; read back without waiting; the Profiler tab's Graphics card; test
  `parts_are_the_time_between_marks`, and `the_graphics_card_times_its_frame` where the card can), kept as
  "graphics card: …" parts in the profile and its recordings (the editor and games). Each thread's work in a frame as lanes (main first; work spread over cores and graph jobs timed only while the Profiler is open: `profile::timed`, `frame_timeline`; tests `each_threads_work_is_timed_only_while_the_timeline_is_on`, `threads_go_in_lanes_main_first`).
- [x] In-game debug views (ImGui): console `stats 1` (frames a second and the frame's parts over the game), console
  `world_view 1` (every thing in the world with its parts, and the picked one's settings, while playing; test
  `the_world_view_lists_things_with_their_parts`).
- [x] The debug overlay (HearthDebugOverlay), as approved: `hearth-game::debug_overlay`, F3 over any game: frames a
  second (smooth, uneven, slow) with the last frames drawn, frame, graphics card, memory, lights on screen and the
  game's own numbers; the game's values (`DebugOverlay::set`) and debug switches (each a console setting,
  `DebugOverlay::switch`); Fly (noclip, F4: the playtest's free camera, or its own); Save a bug report (F8: the values,
  how it runs, the camera, the switches and the console's last lines to a file, and a screenshot in a playtest); test
  `the_debug_overlay_shows_how_it_runs_and_the_games_values` (picture `debug-overlay.png`) and
  `the_overlay_reads_how_it_runs_and_saves_a_report`.
- [x] The system order viewer (TickBusOrderViewer): `Game::frame_order` and the editor's System order tab: every
  system in the order it runs (fixed steps, once a frame, interface layers) with last frame's time.
- [x] Tests runner (AzTestRunner, TestImpactFramework) as an editor tool: `hearth-game::testing` (the project's
  `*.test.hs` scripts' `test_…` functions with `expect`, and every level checked to load cleanly) and the editor's
  Tests window (File › Tests: Run all, what failed and why); test `the_projects_tests_run_and_say_what_failed`;
  running only the tests a change touches (`testing::run_changed`: a test's own script, the script it's named after
  and the files it names; failures always run again; the Tests window's Run what changed; test `only_the_tests_a_change_touches_run_again`).
- [x] The serialize tools (SerializeContextTools): `hearth-game::serialize` and `hearth-serialize types | check FOLDER |
  dump FILE | resave FILE` (re-saving refuses anything that would lose a part), and the editor's "Check every level
  and prefab file here"), blanks and fields of each type (`Registry::blank`, `Registry::fields`; `hearth-serialize
  blank TYPE`, `fields TYPE`; test `blanks_and_fields_of_saved_types`).

## Hearth's own editor tools (`Code/Editor/Hearth*`)

- [x] One window with tabs, tools pulled out into windows (HearthEditorShell, HearthWorkspace): `hearth-editor` is
  one window. The tool tabs (every open tool a tab beside the level; dragged down or from its menu it's pulled out into a window, and back), game tabs (Open in a new tab: many games in one window, the hidden ones paused); `hearth-editor::tabs`, tests in it.
- [x] Hearth's look (Geist font, Hearth colours, cards, pill buttons, the flame): `hearth-editor::look` puts the
  approved screens' look on every window and panel (Geist and Geist Mono from the engine's own copies, the warm
  panels, the ember with dark words, rounded corners; ember and pill buttons, cards, chips, the flame tile; test
  `hearths_look_loads_its_fonts_and_colours`); the editor's header as approved (the flame and what's open; File,
  Edit, View, Level, Build; Search or run a command (Ctrl K); the build chip; Build; the Play full screen split
  button with Play in viewport (Ctrl G), Standalone game window (Ctrl F11) and Co-op test; Let Claude drive, a
  switch that lets Claude hold the game's controls and look around through the link's `drive` while playing, off each
  time the editor starts: `input::Driven`, test `claude_holds_controls_for_their_seconds_then_lets_go`) and the view's round tool bar; the Hub's cover, buttons and cards as
  approved; the Claude panel under the Inspector on the right, as approved (View › Claude). Every screen's CI picture
  was checked beside its mockup on Dec 7 (`hearth-workspace/tools/engine-screens-vs-mockups.py`): what ran off the
  window's edge or didn't fill its tab was fixed (`look::beside`, `tabs::fill`).
- [x] Command palette (HearthCommandPalette): `hearth-editor::palette`, Ctrl+P, Ctrl+Shift+P or F1; every menu item
  is a command, found from a few letters, with its keys; ones that can't be used now are left out; recent commands
  first (test `recent_commands_come_first`); the project's levels (opened), prefabs and models (added) and the
  editor's settings are found in it too (test `levels_files_and_settings_are_found_too`). The approved look (Ctrl+K:
  an icon, the name and its menu, the keys; > commands, @ assets, # things in the level (picked and looked at), ?
  help; test `a_starting_letter_finds_one_kind`) and the approved menus' keys and Level menu (Ctrl+N new level,
  Ctrl+O open, Ctrl+Shift+L Level Generator, Ctrl+B build; keys shown on the right).
- [x] Asset browser and summary (HearthAssetBrowser, HearthAssetsSummary): `hearth-editor::files`, the left panel's
  Files tab: the level folder's levels, prefabs, models, pictures, sounds and scripts, a summary with sizes, search;
  click a level to open it, a model or prefab to add it; small pictures of the pictures; models and prefabs dragged
  into the view land where they're dropped; renaming and moving files (right-click), with their import settings,
  and the levels and prefabs that use them changed to the new name (test
  `renaming_a_file_moves_its_settings_and_changes_the_levels_that_use_it`). And the approved Assets window
  (`hearth-editor::assets_pane`, View › Assets, and the asset tiles): the project's folders with each one's
  materials, textures, models, sounds and prefabs, Recently changed, Problems (the Asset Processor's failures and
  materials that can't be read); All / Materials / Textures / Models / Sounds / Prefabs, search, tiles or a list; the
  chosen file's picture, where it is, Used in, Status (the Asset Processor's), its textures or size, when it
  changed, Used by (levels, prefabs and materials that name it, from their own folder or the project's); Open in
  material editor (or open the prefab or level, add the model, a material from a picture, Audio and mixing,
  Scripts), Show in level (greyed when the open level doesn't use it), Import and New asset (a material, a level, a
  prefab from the chosen thing). Materials are their own kind now, and settings files (import settings, banks,
  project.json) and the Cache are no longer listed as levels. Test `assets_know_their_folders_users_problems_and_kinds`,
  picture `screen-assets.png`.
- [x] Import (HearthImportPane): `hearth-import` checks and the editor's Import window as approved (File › Import:
  files dropped on the window or picked with Add more files, folders too; each looked at: a texture's size and the
  material it makes, a model's meshes, materials, rig and animations, a sound's rate and length; Ready, Check scale
  or Won't import with why; where they go; the scale for models that need it, materials from textures by their
  names, a prefab per model, compressing textures and the largest size (`hearth_processor::TextureSettings`, kept
  beside each picture and used when it's built), converting DDS to PNG; Import copies them in, never over a file
  that's there, a glTF with its own files, and builds them; tests `the_import_window_finds_and_checks_model_files`,
  `files_are_looked_at_and_brought_in_with_materials_and_prefabs`,
  `a_pictures_import_settings_keep_it_smaller_or_sharper`).
- [x] Asset processing (HearthProcessingPane): the Asset Processor window's progress, how long is left, what
  failed and why, what each failed file holds up (the levels and prefabs that name it), and trying the failed ones
  again (tests `failed_files_are_tried_again_and_say_what_they_hold_up`, `time_left_is_said_once_there_is_enough_to_tell`).
  Pausing (files being built finish, the rest wait; test `a_paused_run_leaves_the_rest_for_next_time`) and the
  memory used against the computer's. Laid out as approved (see the Asset Processor above).
- [x] Level dialogs (HearthLevelDialogs): `hearth-editor::level_dialogs`, as approved: New level (its name; start
  from Empty, a Backrooms level (the generator, a player that hears and is hunted, the room's sound and look), a
  Foundation site (an indoor room with ceiling lights) or a copy of this level; saved straight into the project's
  Levels); Open level (the project's levels found by a few letters, each with its look and when it changed); Save
  first (what changed since saving, in words; Don't save, Cancel, Save) before a new level, another one, or closing
  the editor; Save as stays a box. Test `what_changed_since_saving_is_said_and_templates_make_levels`.
- [x] Level Generator (HearthLevelGenerator): `hearth-levelgen`, `hearth-game::generated` (the place built with
  pillars, a clear forward base at the spawn, lights working, flickering, dying or dead in the dark zones, stains;
  kept on the level as `GeneratedLevel`; a new seed every run when asked, built when the game starts) and the
  approved window: the map from above with the key, reachable cells, walls and lights per chunk, the clear view at
  the spawn; the seed (another one, new every run), Layout (openness, open room chance, pillar chance, forward base
  size), Horror (darkness, dark zone size, stains, flickering and dying lights; Room shifting greyed: not in the Rust
  engine yet); Run layout tests, Walk it in Play, Apply to level. Tests
  `the_place_is_dressed_connected_and_has_a_clear_base`, `layout_tests_pass_for_the_usual_place`,
  `the_generated_place_is_built_as_one_solid_grey_box`, picture `screen-levelgen.png`.
- [x] Lighting and look (HearthLookPane): editor's "Sky and light" and "God rays", and the approved Lighting and
  look window (View › Lighting and look: changed live in the view, a before and after split with a handle; exposure,
  colour temperature, fog by how far you can see, film grain, vignette, bloom, ambient occlusion, shadows; the
  lights in the level, working, flickering (`view::Flicker`, the `flickering lights` system) and dead; four looks
  to start from and the project's own (Save as preset, `looks/*.look.json`); Apply, or Close puts it back; test
  `a_look_goes_on_the_level_and_comes_back_the_same`). The Level Generator places working, flickering, dying and
  dead lights by its Horror settings (Darkness, Flickering lights, Dying lights; `hearth-game::generated`).
- [x] Material editor and material canvas (HearthMaterialPane, HearthMaterialCanvasPane): `hearth-game::materials`
  (material files with colour, metal, rough, glow and four pictures; things use one with UseMaterial and follow it
  when it changes) and the approved Material screen (`hearth-editor::material_pane`): its name (a menu: other
  materials, a new one, use it on the chosen thing), saved or not, Live in the level (the level shows changes before
  they're saved: `MaterialCache::live`), Revert, Save; the preview drawn by the engine itself on a sphere, wall or
  cube in the level's light, a studio's or a dark zone's (drag to turn, scroll to zoom); Surface (tint, roughness,
  metallic, normal strength, texture scale in metres: pictures laid on in the world), Wear (yellowing, damp patches,
  fade where stains are: in the renderer's shader, `Material::{uv_scale, normal_strength, yellowing, damp,
  fade_under_stains}`), Cost on this laptop or computer (shader weight, texture memory, things using it), the
  texture cards with Add a texture (a file picker, or drop pictures on a card). Tests
  `a_material_file_is_shared_and_previewed`, `what_the_material_costs_and_its_colour_and_pictures`,
  `wear_yellows_dampens_and_fades_round_stains`, picture `screen-material.png`. The approved Material canvas
  (`hearth-editor::matcanvas_pane`, Edit › Material canvas): blocks and wires (Texture, Noise, Blend "Darken where
  damp" with amount and softness, Height and distance, the Surface output's base colour, roughness and normal), drag
  blocks, click a way out then a way in to wire, right-click to take one away; whether it compiles ("Compiles for
  Vulkan · light on this laptop") or what's wrong in plain words; the engine's preview on a wall; Save as a material
  type (a material file with its blocks kept; damp limited to a height from the floor: `Material::{damp_height,
  damp_softness}`). Flicker with nearby light (the surface dims with the nearest flickering lamp within its reach,
  no wires needed: `MaterialFile::flicker_follow`, `view::FollowFlicker`; tests
  `a_flicker_block_makes_the_surface_follow_flickering_lamps`, `a_surface_dims_with_the_nearest_flickering_lamp_within_reach`),
  Describe a look for Claude (opens the Claude panel with the ask begun). Tests `the_damp_wallpaper_compiles_into_a_material`, `the_material_canvas_makes_a_damp_wallpaper_type`,
  picture `screen-material-canvas.png` (checked beside the mockup, Dec 7).
- [x] Physics settings (HearthPhysicsPane): editor's Physics and Collision shape, and the approved Physics window
  (Level › Physics: what collides with what, the project's collision matrix (`hearth_physics::Settings`, used with
  each shape's own layers); gravity and physics steps a second; kept in the project's physics.json as they change,
  the rest of the file kept, never over one it can't read, and used by the editor and the launcher; the player's body
  read from the level's player; Show colliders in the viewport; tests
  `the_projects_collision_matrix_and_gravity_are_used_and_kept`, `the_player_body_is_read_from_the_level`).
- [x] Audio and mixing (HearthAudioPane): the editor's Mixing and Music settings (buses, ducking, songs), the
  Audio controls window (banks and events, Try it), and the approved Audio window (View › Audio and mixing: the
  mixer, master and each bus with its fader, muting and how busy it is; every sound in the level (Emitters grouped,
  the banks' events) with where it plays from, its bus, how loud, Playing, Waiting or Silent (`Audio::stats`: asked
  to play and heard, `audible`); the picked sound's waveform, length, 3D range and why it can't be heard; Add sound
  copies files into the project's bank as events). The editor plays the level's sound while it plays in the view, and
  the launcher loads the project's sound banks (`load_project_banks`). Tests
  `sounds_are_listed_with_where_they_play_and_why_they_cant_be_heard`,
  `a_sound_that_cant_be_heard_is_told_apart_and_a_projects_banks_are_found`.
- [x] Prefab editing (HearthPrefabPane): `hearth-editor::prefab_pane`: Edit the prefab opens it on its own (the
  level waits, with its undo), Save the prefab (Ctrl+S), Back to the level (every copy made again from the file); a
  copy's own changes listed, each can be put back, or made the file's (`prefabs::apply_to_file`, Make these the
  file's: every copy gets them; test `one_copys_change_becomes_the_files_and_every_copy_gets_it`); a copy's parts
  changed in place kept as its own. Its own screen as approved: the level and the prefab, how many copies follow
  it, Back to the level, Save to all; what's in it; the view with only the prefab and a green edge (Flicker once,
  Show around it); the picked part in short (light, colour, flicker, sound, model), what changed here against the
  file (`prefab_pane::changed`), and what saving does; its settings below to change them. Test
  `what_changed_in_a_prefab_is_said_in_words`.
- [x] Animation editor (HearthAnimationPane): the approved Animation screen (`hearth-editor::anim_pane`): the chosen
  thing's clips with their lengths; the thing drawn by the engine playing the clip, as its mesh, its skeleton or
  both (drag to turn, scroll to zoom); the timeline (play or pause, where it is, Speed and Loop, the body's and the
  legs' keys, the clip's events: footstep sounds played as the clip passes them (`hearth-game::animation::AnimEvents`,
  saved in levels; double-click the row to add one, change its sound, right-click to take it off); Space and the
  arrows); What it does when (the animation graph's rules in words: "Run → Lunge within 3 m"; click one to see its
  clip; Change the rules opens the graph); Import clips; Try it in the level. Describe a behaviour for Claude opens
  the Claude panel with the ask begun. Tests `the_animation_editor_shows_a_models_clips_and_moves_through_them`,
  `rows_rules_and_parts_read_plainly`, `clip_events_play_as_the_clip_passes_them`, picture `screen-animation.png`.
  Making clips and keying parts (`hearth-game::made_clips`): Make a clip (part of the clip shown, faster or slower,
  named), Key a part (turn a part of the body at a moment, easing in and out; diamonds on the timeline,
  right-click to take one off; a model file's own clips stay as they came, so only made clips can be keyed, said
  when greyed), kept beside the model as `<model>.clips.json` (atomic, a backup, never over a broken file) and
  baked into real clips when the model loads. Tests `made_clips_cut_speed_up_and_turn_parts`, picture
  `screen-animation-made-clip.png`.
- [x] Cinematics (HearthCinematicsPane): the approved Cinematics screen (`hearth-editor::cine_pane`): the cutscene
  drawn by the engine through the shot's camera (the shot's name, the words being said); the timeline with play and
  where it is, and its rows: Cameras (shots), Voices (Voice Studio's lines: a line made longer or shorter there moves
  everything after it), Sound (files), Lights (lamps flickering, going out or dimming for a while, then back as they
  were), each thing's keys, each number's keys, Moments (console lines); clips dragged along, clicked to see them,
  right-clicked to take them away; the chosen shot's camera, move (push in or pull out, metres), lens (mm), length and
  line; Add camera shot (a new camera where the view is when there's none); Watch full screen; Render a movie; key
  the picked thing or one of its numbers here. In the game: `cinematics::{Shot::push, Shot::lens, VoiceClip,
  SoundClip, LightClip, Subtitles, ShotLook}`, the subtitles layer, voice lines through the voice bus
  (`Audio::play_file`). Tests `cinematics_cut_between_cameras_and_move_things_between_keys`,
  `cinematics_say_lines_move_cameras_and_flicker_lamps`, `shots_read_plainly_and_voice_lines_follow_voice_studio`,
  picture `screen-cinematics.png`.
- [x] Script blocks (HearthScriptBlocksPane): `hearth-editor::blocks`: When stacks of say, set, change, if/else,
  repeat and do blocks, turned into Hearth Script as you go (checked, tried, saved as name.blocks.json and name.hs).
  Blocks dragged by their grip to another place in their list (test `a_dragged_block_lands_where_it_is_let_go`).
  Dragged into another list too (another When, an if's then or else, a repeat's body; empty ones show "drop here"
  while dragging; never into itself; test `a_block_moves_into_another_list_but_never_into_itself`). There's no mockup
  of this window (the approved Script Canvas is the newer way to script), so it's laid out as the approved screens
  are (the flame, the script's name and whether it's saved, Close). The do block lists every game action with what
  it's given (`hearth_game::scripting::ACTIONS`); any other name can be typed.
- [x] Script console (HearthScriptConsole): `hearth-script` CLI and the Scripts window's "Try it" (fire an event with
  a value, see what the script says), and Send to the level (every script on the open level's things hears it and
  does what it does; test `a_console_line_reaches_the_scripts_in_the_open_level`). And the approved Script console
  (View › Script console: Hearth Script on the open level a line at a time, things, find, where, count, move, turn,
  hide, show, destroy, light, volume, console, say; each line and what came of it; one Undo per line; Saved scripts
  with how often they're used; what Claude may do there; Ctrl Enter hands the line to the Claude panel; test
  `a_line_looks_at_the_level_and_asks_for_changes`). Python itself isn't in the Rust engine: Hearth Script is.
- [x] Console and logs (HearthConsolePane): `hearth-editor::console_pane`, View › Console and logs, as approved:
  every message kept in this run's log file as it comes (`~/.local/state/hearth-engine/logs`), by source (Editor,
  Game, Asset processing, Build, Hub and setup) and level (errors, warnings, info), filtered, earlier runs with their
  errors (opened to look through), the console's commands at the bottom, the picked message with Copy for chat;
  test `messages_are_sorted_kept_and_read_back`. The Asset processing source has each run's failures and how it
  finished; the Build source each step as it starts and where it stopped or Build OK (`BuildState::said`; test
  `the_hub_build_checks_each_step_and_says_where_it_stopped`). Let Claude fix it sends the picked message to Claude.
- [x] Settings (HearthSettingsPane): `hearth-editor::settings`, Edit › Settings: flying and turning speed, text
  size, vsync, opening the last level, recent levels; saved with `hearth-save` (atomic, a backup, only changed keys,
  never over a broken file, defaults never written by themselves). The approved look (`settings_pane`: the pages,
  This laptop with Battery, Balanced and Full power, Memory safety, Viewport, the Engine and Claude cards; picture
  `screen-settings.png`). Engine-wide settings: Graphics in the view (ray tracing, the sharper near shadow,
  particles, the air; only ever lighter than the level asks), Sound while playing in the editor and its volume
  (`Audio::set_volume`), and every command's keys changeable (`hearth-editor::keys`: press the new keys, Usual,
  None, give any other command keys; keys another command had move over and it says so; the usual keys stop
  answering for a changed command; menus show the person's keys). Tests `keys_read_write_and_move_between_commands`
  and the viewport keys test.
- [x] Project settings and engine parts (HearthProjectPane): `hearth-project`; engine parts turned on and off from
  the Hub's Engine parts card; the Project settings window (File › Project settings: the project's name, the name
  people see, its picture and first level, in project.json with everything else kept and never over a broken one;
  tests `project_settings_change_only_their_own_keys_and_never_a_broken_file`,
  `the_project_settings_window_saves_and_refuses_a_broken_file`), laid out as approved (The game: Name, Engine, First
  level, Players, Icon, Code and game repo; Engine parts as switches in three columns with how many are on; what's
  not saved, and Save in place of the C++ engine's Rebuild on GitHub, since parts in Rust need no rebuild).
- [x] Package the game (HearthPackagePane): `hearth-pack`, and the editor's Package window (File › Package the game:
  name, the version the owner types, Hearth Store AppImage with SHA256SUMS.txt, Steam depot or a .tar.gz to try, the
  level it starts in, a picture; the project's files with the launcher, made on its own thread; test
  `the_package_window_makes_a_game_to_try_from_the_project`), laid out as approved (Where it's for as three cards,
  What goes in with Levels, Starts in, Version ("Ask Dragongamer9"), Leave out editor-only files; Checks before
  packaging; the Estimate and Last package). Build on GitHub (32-core) is shown greyed: packaging is on this computer,
  and the paid machines need the owner's go-ahead. The Estimate as approved: Download size, Time on GitHub and Cost
  for GitHub's 32-core machine at its published rate (`github_estimate`; test
  `the_github_estimate_reads_like_the_approved_one`), noting that made here it costs nothing.
- [x] Monster pathing (HearthPathingPane): `hearth-rts` flow fields, `hearth-nav` walk maps, monsters that hunt
  (`hearth_nav::hunt`: a Hunter hears footsteps, voice chat and other noises in its hearing range, sees Prey in its sight range,
  halved in the dark, with no wall between, hunts, searches where it heard something, hides in working lights when
  it shies from them, wanders otherwise; saved in levels; test `a_hunter_hears_footsteps_sees_prey_and_hides_from_lights`),
  and the editor's Monster pathing window as approved (Game › Monster pathing: the top view with the walk area, the
  paths, what they heard and how far they see; rooms loaded and how long the build took; Rebuild; Test with a
  monster (plays the level with them hunting, adding one when there's none); the monsters in the test and what each
  is doing; walk area size, max climb, rebuild as rooms load, and the picked monster's hearing, sight and keeping out
  of lights; tests `the_pathing_window_builds_the_walk_map_and_finds_a_way_through_the_door`,
  `monster_pathing_shows_the_walk_area_and_who_hunts`, picture `screen-pathing.png`); voice chat is heard too (`hunt::Voice`, the microphone's level).
- [x] Profiler (HearthProfilerPane): `hearth-editor::profiler_pane`, View › Profiler, as approved: frames a second,
  the worst frame, memory, how busy the graphics card is, things drawn (`Renderer::last_draws`); the last 60 frames as
  bars against the 30 a second line, the memory line, a frame picked by clicking; where its time went (the frame;
  game logic, drawing, the editor, waiting; each system and graphics card part; a system's own parts "system/part");
  What to fix worked out from the frames (a jump and the part that jumped, the biggest part, a busy graphics card, or
  that it runs steadily); Show CPU, GPU, Memory, Network, Asset loads; Record, Pause, Save capture; test
  `the_time_is_broken_down_and_what_to_fix_is_found`, picture `screen-profiler.png`. Ask Claude to explain sends the picked frame's breakdown and the advice to Claude (test `ask_claude_to_explain_sends_the_slowest_parts_first`).
- [x] Tests (HearthTestsPane): the editor's Tests window, a tab beside Console and Build as the approved editor shows
  it; it has no mockup of its own, so it's laid out as the approved screens are (the flame and what it's about, Run
  all, Run what changed and Close on the right, passed, failed and time as stat cards, each result as a row with
  why it failed).
- [x] Full-screen playtest and its overlay (HearthPlaytestOverlay): `hearth-playtest` reports, `hearth-game::run`.
  Play full screen from the editor (F11 or Game › Full screen: the level as it is, in the game launcher's own
  window, nothing in the editor changed) with the playtest overlay (`hearth-game::playtest`: "Testing · level", fps,
  frame time, the game's memory, Back to editor (Esc); the keys; F8 pause, F9 screenshot into user/shots, F10 free
  camera, F11 windowed; test `the_playtest_knows_its_level_and_where_shots_go`), as approved: the bar at the top
  (Testing · the level, the generated level's seed, frames a second, Back to editor Esc), the frame time, chunks and
  the game's memory at the bottom left, the keys at the bottom right (each clickable), and "… is driving" while
  someone else plays through the remote console (`drive WHO doing`, `press KEY`, `release KEY`, `undrive`: the keys
  they hold light up; Take back control lets every key go).
- [x] Co-op test lobby (HearthCoopPane): the editor's Co-op test as approved (opening it plays and hosts the level
  with a fresh password; Players: you, each joined player from this computer or where from with their ping, Ready or
  Joining (`Host::player_info`: pings every two seconds, ready once their game has the world), empty seats up to
  four; the join log, also in Console and logs with what players say; Test settings: the level, the seed every
  player gets (`Host::send_seed`, `net::Seed`), start together in the spawn room, fake network lag and packet loss
  (`Host::fake_lag_ms`, `fake_loss`), monsters on or off (console `monsters`), a second window on this computer;
  Copy invite, Start for everyone; tests `the_co_op_lobby_hosts_the_playtest...`,
  `the_lobby_sees_each_players_ping_and_readiness_and_tests_lag_and_loss`, `seeds_and_invites_read_easily`), and the
  launcher's `--host` / `--join`. A joining player's share of the world so far ("Joining 42%": a big world goes
  over in parts of `MOST_PER_UPDATE`, parents first; test `a_big_world_comes_over_in_parts_and_the_host_sees_how_far_along`).
  Other players' games send what went wrong to the host (`net::LOG`), shown in the join log under the player and in
  Console and logs.
- [x] Add component (HearthAddComponent): `hearth-editor::add_component`, as approved (Level › Add component, and
  Add component… on a picked thing): Suggested for this thing, the game's own scripts (marked with its name), Lights,
  Physics, Audio, AI and pathing, Scripting, Rendering, Camera and animation, UI, each with what it does; found by a
  few letters; arrow keys, Enter adds, Shift+Enter adds and keeps it open, Esc closes; one Undo. A canvas on a thing
  (`canvas::ShowCanvas`) shows while the thing does. Tests `parts_are_found_suggested_and_added`,
  `a_canvas_on_a_thing_shows_while_the_thing_does`, picture `screen-add-component.png`.
- [x] Viewport (HearthViewport): `hearth-editor::viewport`, as approved ("toolbar, gizmos and camera"): the tool box
  (choose, move, turn, size, paint the chosen terrain; Q W E R and 1 2 3), the bar (World or Local (X), Snap 0.5 m
  and 15° (click for on or off, right-click for how far; Ctrl flips it while dragging), Perspective, Top, Front or
  Side, Lit or Wireframe (greyed with why where the graphics card can't draw lines: `Renderer::can_wireframe`)), the
  axis gizmo (click an axis to look along it) with the camera's speed, the handle's "x +2.50 m" while dragging,
  the status bar (the chosen thing, x y z, fps), Focus F and Play here (the player starts at the camera), the ground
  grid and the lights' icons (click to choose), Split 2 and Split 4 (top, front and side views, each drawn with its
  own camera: `Renderer::copy_picture_to`; scroll, right-drag, click to choose), and View › Viewport options (the
  shortcuts, gizmo size, Show grid, Show light icons), all kept in the editor's settings. Tests
  `the_viewport_has_its_tools_split_views_and_options`, `snapping_and_what_the_handle_says`,
  `split_views_tile_the_view_and_look_their_way`, `the_grid_lies_on_the_ground_around_the_camera`,
  `the_picture_is_copied_for_split_views_only_at_its_size`, `wireframe_draws_the_edges_where_the_card_can`;
  pictures `screen-viewport.png`, `screen-viewport-split.png`.
- [x] Game UI editor (HearthUiEditor): the approved Game UI editor (`hearth-editor::ui_pane`): the canvas file (a menu
  of the project's canvases); Layers with groups (their parts placed in the group's box, moved and hidden with it,
  folded shut), duplicate, show or hide, reorder, remove; Add (Text, Image, Bar, Button, List, Meter) into the chosen
  group; the canvas on a screen picked at the top (1920 × 1080, Steam Deck, ROG Ally at 150 %, Vertical) with a grid,
  parts dragged and sized in 8 point steps; the chosen part's anchor (a 3 × 3 grid: it stays where it is on this
  screen), position from the anchor, size, fill colour, Bound to (the game value), Pulse when low (below 25 %),
  Shows on gamepad (a key prompt hides while a controller is used: `Input::gamepad`), words on a dark pill, which
  group it's in; Preview in game (plays the level with it on the screen and the values tried); Save. In the game:
  `canvas::{Kind::Group, Kind::Meter, Kind::List, Element::parent, pulse_below, gamepad, backed, CanvasTexts,
  draw_with}`. Tests `groups_place_their_parts_and_words_fill_in`, `layers_list_groups_with_their_parts`,
  `sample_values_are_read_from_words`, `the_game_ui_editor_shows_layers_and_a_bound_meter`, picture
  `screen-ui-editor.png`.
- [x] Voice Studio (HearthVoiceStudio): `hearth-helper`'s voice ops and the approved screen (`hearth-editor::voice_pane`,
  View › Voice Studio): the voices on the Hearth server (New voice designs one from a description), the lines by
  scene with who says them, how, the words and whether they're made (Made 3.2 s, Changed, Not made yet: the helper's
  own digest); the chosen line's recording (its waveform; click to play), words, mood (Calm, Urgent, Whisper, Over
  radio), speed and room, subtitles, lip sync, where it's used; Generate again; Keep 3 takes, pick the best (each take
  kept beside the line, Use this one); Generate changed lines (N); the server's state (Voice Studio on your Hearth
  server · its graphics card, or what's wrong, click to ask again). The lines are `<project>/Voice/voice_lines.json`
  (the helper's file), written atomically with a backup, everything else in it kept, never over one that can't be
  read. Test `lines_are_kept_and_changed_ones_found`.
- [x] Claude in the editor (HearthClaudePane): `hearth-editor::claude_pane` (View › Claude: the conversation from
  `user/ClaudeBridge/chat/`, connected / ready / not connected, Lately, Claude can, Describe a change… which goes to
  Claude through claude.ai with the report saved) and the editor's link for Claude (`hearth-editor::bridge`: 127.0.0.1,
  a token in session.json only this user can read, the heartbeat; open levels, save, Play and Stop, open tools, find,
  select, place and move things, the console, pictures of the view; each done goes in activity.jsonl). Let Claude fix
  it works in the log, the crash screen, asset processing and the cards. Tests
  `the_bridge_checks_its_token_and_hands_requests_to_the_frame`, `the_chat_reads_both_sides_in_order`,
  `levels_are_found_by_name` (needs testing on a device).
- [x] The Hearth Engine agent (HearthAgentClient, `scripts/hearth/agent`): `hearth-helper`, driving either editor:
  the Rust editor found by its program, started on the game's latest level (`editor_start`, or with `"rust": true`),
  saved and stopped through its link (`editor_stop`), and every one of its link's requests through `editor`
  ({"do": "open_level" | "play" | "stop" | "place" | "move" | "find" | "select" | "screenshot" | ...}, each behind
  its Hearth Settings › Claude switch); tests in `hearth-helper/src/ops/rust_editor.rs` (needs testing on a device).
- [x] Startup splash with real progress, About box, first-run setup, crash and error screen: `hearth-editor`'s About
  box, a welcome on the first run, and `crash` (a panic writes a report with the steps that led there; the next start
  shows it once, with Copy). The splash with real progress, as approved (`hearth-editor::splash`: drawn between each real step of starting:
  the ember's light, the flame tile, the name and version, what it's doing and how far along, Opening the project
  bottom left, "All in Rust (Apache 2.0 or MIT)" bottom right where the mockup says it's built on O3DE, since this
  one isn't; tests `the_splash_moves_with_each_real_step`, `the_splash_draws_as_approved`, picture `screen-splash.png`). Sending the report from the crash
  screen with a note (to Hearth's log service, as Hearth OS's Send logs; test `a_note_fits_in_a_header`). The About
  box and the crash screen as approved: when it closed and what it was doing (`crash::doing`), the level's backup
  (`hearth-editor::backup`: a level with changes is backed up every two minutes, apart from the level; Just reopen
  opens it with its changes waiting to be saved; test `a_backup_is_kept_apart_and_dropped_when_saved`), What the log
  says; the cards at the top right (`toasts`: Build failed with Open build log, Memory is getting low, something that
  went wrong with Open the log). The first-run setup as approved (`firstrun`: six steps, Your laptop with
  what this computer has and how hard to push; picture `screen-first-run.png`). Let Claude fix it sends the problem to
  Claude.
- [x] The Hub (games, news, start page): `hearth-editor::hub`, the editor's start page (File › The Hub, shown when
  it starts): the project card with the level's picture, Play and Open editor; editor memory, levels and parts
  switched on; the engine parts with their switches; the crash card; a low-memory notice. Build (the project read, every level
  and prefab checked, its files built, the launcher found: "Build OK · 4/4 steps" or where it stopped and why;
  test `the_hub_build_checks_each_step_and_says_where_it_stopped`), Play standalone, and the game's memory measured
  while it runs. Laid out as approved (one Open editor that opens the last level when none is open, parts the
  project always needs shown on and greyed, even stat cards; picture `screen-hub.png`). Games and news aren't in the
  approved Hub, so they're left out as approved.
- [x] Hearth Script and Detail in the editor (the HearthRust gem): in Rust from the start (`hearth-script`,
  `hearth-detail`).

## Asked for on Dec 7 (the owner: "did we build in Live editing into the engine and controller controlls for games",
## "add it and finish the Engine, Also add the ability for more AI control specificly you so you can write new parts
## into the engine without needing a full rebuild")

- [x] Any AI drives the engine over the Model Context Protocol (the audit's "5.8 MCP plugin", our own build):
  `hearth-link::mcp` and the `hearth-mcp` command (MCP over stdio, versions 2025-06-18, 2025-03-26 and 2024-11-05):
  13 editor tools through Hearth Link (level, open, save, Play, Stop, tools, selection, find, select, place, move,
  console, a picture of the view as an image) and one tool for each of the helper's 47 operations through its request
  files, so the game's token and Settings › Claude's switches apply to every AI; nothing listens on the network and
  tokens never come back in answers. The Claude panel's "Copy the set-up for any AI app (MCP)". Tests in
  `hearth-link` (the protocol, a stand-in helper, every helper operation a tool) and the editor's
  `the_claude_panel_offers_the_mcp_set_up` (picture `screen-claude-mcp.png`).
- [x] Controller rumble: `Input::rumble(strong, weak, seconds)` from the game (both motors, at most ten seconds),
  played by the game window on every controller that can rumble (gilrs force feedback), never when the player
  turned it off (`Input::rumble_off`); test `rumbles_are_kept_for_the_window_within_limits_and_never_when_turned_off`
  (needs testing on a device).
- [x] Keeping changes made while playing (Godot's and Unity's): the Inspector's Keep after Play on a thing while
  playing (or Claude's `keep` through the editor's link): what changed in it stays when Play stops, as the editor's
  own change (undo takes it back); everything else goes back; something the game made while playing can't be kept
  and says so (`keep_from_play`; test `only_things_marked_keep_their_changes_from_play`).
- [x] Game code in Rust that reloads while the game runs (Fyrox's hot reload): live parts (`hearth-game::parts`), each
  a small Rust library in the project's `parts/<name>/`; saving its code (in the editor's Live parts window, or any
  code editor) builds only that part, in seconds, and the new build takes over on the next frame while playing (the
  old one's stop, then the new one's start). Code that doesn't build leaves the last good build running and shows its
  errors (file:line); a part that panics is stopped and said in the console, never taking the editor or game down;
  a part made for another API version isn't loaded. Parts reach the world through a fixed API (things by name,
  components as level JSON, the game's named values, the console: `part_api.rs`, given to each part as
  `src/hearth.rs`). No Rust on the PC: Live parts › Get Rust installs it. Test `a_part_is_built_loaded_run_and_swapped_while_playing`
  (builds real parts in CI) (needs testing on a device).
- [x] Claude writes new parts into the engine without a full rebuild: the editor's link's `part_write` (a part's whole
  `src/lib.rs`) and `parts` (how each build went, its errors, what parts said), also through the helper's `editor`
  op and `hearth_editor.py`. A part's own data lives in the game's named values or the components the game has; a
  new component type still needs the engine built (needs testing on a device).

## The approved screens

Every part of every one of the 35 approved engine screens (the 1.1 checklist) is built in the Rust editor too,
exactly as shown, before this list can be finished.

## Shipping

- [~] The .deb (`hearth-engine`, `hearth-engine-editor`, `hearth-engine-assets` commands), built on GitHub:
  `packaging/make-deb.sh` and Actions › Hearth Engine Rust .deb (run with the owner's version; the .deb as the run's
  artifact): every program in /opt/hearth-engine-rust, a desktop entry, crash reports in
  ~/.local/state/hearth-engine. Missing: the owner's version and go-ahead; the commands carry "-rust" beside the C++
  engine's until Noclip Protocol moves over (then the names switch, his call).
- [ ] Noclip Protocol runs on the Rust engine, with everything it uses today.
