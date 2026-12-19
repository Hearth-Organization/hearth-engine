# What's new in Hearth Engine

## 1.1 (in progress)

The whole engine in Hearth's own look, built from the approved mockups:

- Hearth colours, the Geist font, rounded cards and pill buttons in every window and tool.
- Better retargeting (Rust engine): motions are matched chain by chain (a chain editor), hands and feet land where the motion's did on characters of any build, and planted feet never slide.
- The Hearth flame in place of the O3DE logo.
- Full-body IK and Control Rig (Rust engine): characters reach with their whole body (hips drop, the body leans, feet stay planted), heads look at things, and tails or ponytails swing inside the rig.
- New splash screen with real startup progress, and a new About box.
- Better motion matching (Rust engine): it looks ahead at where the body will go and face, keeps the feet's stride going, and searches thousands of moments quickly; strafing keeps the body facing where you aim.
- One window: Voice Studio, Animation, Level Generator and every other Hearth tool open as tabs beside the 3D view (World), never as windows of their own unless you want one: drag a tab off the row (or right-click it › Open in its own window) and it becomes its own window; Put back in the tabs returns it. Play always goes back to World.
- Capes, skirts and coats on characters (Rust engine): hung from the bones, swinging as they walk and run, never through the body; a cloth quality setting (Off, Low, High).
- One window, many games: a row of game tabs on top. + opens another game in this window; each game runs in its own engine and shows inside its tab, so switching is instant. On computers under 12 GB the games you aren't looking at pause after half a minute, and when memory runs short the one used longest ago is saved and closed (its tab says so; a click reopens it).
- Animated crowds (Rust engine): thousands of people walking their own way, whole characters up close, animated copies drawn by the graphics card further out and flat pictures far away, switching without a jump; a Crowds setting (Off, Low for the laptop, High).

## Any AI can drive the engine (MCP) (Dec 18, 2026)

- `hearth-mcp`: Claude Desktop, Claude Code or any app that speaks the Model Context Protocol can open levels, place
  and move things, Play, read logs, build and use every helper operation, with the same token and the same
  Settings › Claude switches as Claude. The Claude panel copies the set-up to paste into the app.

## Sound graphs (Dec 18, 2026)

- Sounds built from wired nodes instead of recordings (View › Sound graphs): an engine that rises with its rpm, wind
  that follows its strength, lasers, footsteps. Try the game's values with sliders, see the waveform, Play, Save,
  or save a `.wav`. The game sets the values while the sound plays.

## Online play upgrades (Dec 18, 2026)

- Big worlds online: each player is sent only what's near them (the Co-op window's "Each player gets"), nearest
  first, so the link stays light.
- Calls on things both ways (open this door, play this effect), which the host only takes when its rules allow.
- Shots are checked where the shooter saw their target, so hits that land on your screen land on the host.
- `hearth-server`: run a game's host on a spare PC or server with no window (a password is required).

## Worlds and geometry (Dec 18, 2026)

- **World grid** for huge worlds (Iron Horizon's continent): Level › World grid › Split cuts the level into cells that
  stream in around the camera, sized by how busy each part of the world is; data layers switch on and off while
  playing; far away each cell is one merged model (far proxies), so the land still shows to the horizon. Bring the
  cells back in to edit, split again after.
- Streamed models and pictures go on the graphics card on their own thread, so loading never stalls the game.
- Tunnels, cuttings, caves and overhangs in the terrain: dig them with the terrain brush (Caves and overhangs), or
  cut a rail tunnel through a hill; trains run through, and the rock round them is solid.
- Scatter rules (Add › Scatter rules): trees, fences, poles and buildings placed by rules on the ground and along
  the rails; move or delete any of them by hand and that stays, whatever you change in the rules.
- Grown trees and bushes (Add › Grown tree): they grow toward the light; prune branches, shape the crown, lean it,
  and save it as a plant for the terrain brush. Pruning below a height now raises the crown (it used to cut the
  whole crown away), and far-away trees drawn as detail models really get lighter.
- No more faint bright line where a tunnel's or cave's ground meets the rest of the terrain.
- Auto-rigging a dressed model: a long skirt or coat no longer puts the hips at its hem.
- Retargeting has its own tab (Game › Retargeting…): pick a character and a motion, set the chains, try them, save.
- The editor's panels work with a game controller: the D-pad moves between controls, the bumpers step through them,
  A presses and B backs out.
- Detail models (Nanite-style) are now picked by the graphics card each frame, and big ones stream in from their file
  a page at a time as you come close (the laptop keeps fewer pages; weak cards fall back to the processor).

## Destruction (Dec 18, 2026)

- Walls, crates and rocks break apart (`hearth-rust/hearth-fracture`): set up how in the editor's Destruction tab
  (steps you wire together, the pieces shown pulled apart, Bake), or let them break round wherever they're hit.
- The pieces fall with real physics, what's built into the ground keeps standing, and small debris tidies itself
  away once it has come to rest, so a long fight stays light on the laptop.

## Rendering past Unreal Engine 5.8's list (Dec 18, 2026, in progress)

- **Temporal upscaler** (like Unreal's TSR): the 3D picture is drawn at 67 %, 58 % or 50 % of the window and
  rebuilt to full size over a few frames, much sharper than stretching it. Settings: Off, Quality, Balanced,
  Performance (the laptop's pick), and sharpening; in the editor's Finish and the game's screen settings.
- **Shadows for many lamps** (like Unreal's MegaLights): hundreds of lamps can cast shadows, not just the first
  six. The lamps nearest and brightest in view share a set of small shadow pictures, a few redrawn each frame.
  Noclip Protocol's fluorescent ceilings and Iron Horizon's yards at night. Off, Low (the laptop), Medium, High, Max
  in the editor's Sky and light.
- **Light from all round, worked out in the world** (like Unreal's Lumen Lite): a grid of light probes follows the
  camera and remembers the light reaching each one, so a closed room is lit by the room, not the sky, and colour
  bounces off walls even off screen. A few probes are refreshed each frame. Off, Low (the laptop), Medium, High in
  the editor's Sky and light.
- **Movie render: real lens blur, motion blur, and both shapes.** A cinematic's movie can use a lens (focal length,
  f-number, focus) and a shutter: each frame is several pictures averaged, so out-of-focus things blur like a real
  camera and moving things streak. Every movie also comes out vertical (9:16) beside the landscape one, cut from the
  same render. In the editor's Cinematics › Movie lens.
- **Volumetric fog**: the fog is lit by the sun through its shadows (beams through windows and trees), lamps glow
  in the mist, and fog boxes put mist just where you want it (a pit, steam over a yard). Off, Low (the laptop),
  Medium, High in the editor's Fog.
- **Sun shadows that reach far** (like Unreal's virtual shadow maps' rings): rings of shadow maps round the camera,
  each twice as wide, so shadows stay sharp close up and still show hundreds of metres off in big worlds (Iron
  Horizon). Off, Low (the laptop), High, Max in the editor's Sky and light.

## Abilities and combat (Dec 18, 2026)

- Fighting for the anime RPG and Noclip Protocol's weapons (`hearth-rust/hearth-ability`): health, stamina, mana and
  ammo; effects that hit, heal, buff, slow, stun, burn and stack; abilities with costs and cooldowns that say why
  they can't be used; hit boxes on weapons and hurt boxes on bodies (head shots count double); sword combos that
  chain when you press inside the animation's window; guns with a fire rate, a magazine and reloading.
- Put a Fighter on a character in the editor; Level › Abilities and combat edits everything and "Try it" plays the
  combo on a training dummy. Hearth Script and Lua scripts can use abilities and hear every hit.

## Layered materials (Dec 18, 2026)

- Materials made of whole materials stacked (View › Layered materials): paint over steel with rust coming through,
  moss on stone, dirt rising up a wall, a clear varnish over wood. Worked out once into pictures, so they draw as fast
  as any other material (the pictures' size is the laptop's setting).

## Effects (Dec 18, 2026)

- Effects made of modules: each emitter is a stack (how many come, how they start, what happens to them as they live, what they set off, how they're drawn). Sparks can leave smoke where they land, fireworks burst, a sword leaves a glowing arc, guns throw real shell casings. Edit them in the Effects tab with a preview playing beside the stack.
- GPU smoke and mist are sorted far to near and fall dark in the sun's shadow (tick Sorted and In the shade; leave them off for the lightest laptops).

## Sandboxes (Dec 18, 2026)

- Level › Sandbox: try changes to a level without touching it. Every change is listed; tick the ones you like and
  merge them into the level, keep the rest to try later, or throw them away. Save keeps the sandbox, never the level.

## 1.0

- First Hearth Engine .deb: the engine SDK built on GitHub, `hearth-engine`, `hearth-engine-editor` and
  `hearth-engine-assets` commands, and a log of every run in `~/O3DE/HearthEngine/logs`.
- Mesh to rigged character (Rust engine, Dec 18): a Tripo or Forge model with no skeleton gets one and its skin weights automatically; MetaHuman DNA face rigs can be read.

## Characters and animation, live (Rust engine, Dec 18)

- Live motion: a character can be moved live by webcam motion-capture apps (XR Animator, VSeeFace and others that send VMC), and a tracker's body and face points become a pose, blinks and a smile.

## The HearthRust gem (Nov 28, 2026)

Hearth Engine's Rust parts in the game, built by cargo as part of the engine (`Gems/HearthRust`, Rust in
`hearth-rust/hearth-ffi`):

- Face sculpting (Rust engine, Dec 18): shape a character's face with brushes (grab, swell, smooth, flatten, pinch; both sides at once), undo stroke by stroke, and turn what you sculpt into expressions that mix by strength.
- **Hearth Script** component: runs a `.hs` file on an entity (`position()`, `move_to(x, y, z)`, `time()`,
  `send(name, ...)` to the game), fires `start` and `tick(dt)`, reloads within a second of the file being saved
  (the last good version keeps running on a mistake). Script Canvas and Lua: `HearthScriptRequestBus.Fire` /
  `Reload`, and `HearthScriptNotificationBus` (`OnScriptSent`, `OnScriptMistake`, `OnScriptSaid`).
- Cinematics animate characters (Rust engine, Dec 18): clips placed on the timeline per character, blending from one to the next.
- **Detail Mesh** component: Nanite-style detail for a `.glb`, `.obj` or `.hdetail` model with a standard material.
  The pieces to draw are picked from the camera ten times a second; full detail up close, far fewer triangles far
  away, no cracks. Shows in game mode (Play) for now.
