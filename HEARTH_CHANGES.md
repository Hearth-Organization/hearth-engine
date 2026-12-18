# What's new in Hearth Engine

## 1.1 (in progress)

The whole engine in Hearth's own look, built from the approved mockups:

- Hearth colours, the Geist font, rounded cards and pill buttons in every window and tool.
- The Hearth flame in place of the O3DE logo.
- New splash screen with real startup progress, and a new About box.
- One window: Voice Studio, Animation, Level Generator and every other Hearth tool open as tabs beside the 3D view (World), never as windows of their own unless you want one: drag a tab off the row (or right-click it › Open in its own window) and it becomes its own window; Put back in the tabs returns it. Play always goes back to World.
- Capes, skirts and coats on characters (Rust engine): hung from the bones, swinging as they walk and run, never through the body; a cloth quality setting (Off, Low, High).
- One window, many games: a row of game tabs on top. + opens another game in this window; each game runs in its own engine and shows inside its tab, so switching is instant. On computers under 12 GB the games you aren't looking at pause after half a minute, and when memory runs short the one used longest ago is saved and closed (its tab says so; a click reopens it).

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
  and save it as a plant for the terrain brush.
- Detail models (Nanite-style) are now picked by the graphics card each frame, and big ones stream in from their file
  a page at a time as you come close (the laptop keeps fewer pages; weak cards fall back to the processor).

## Abilities and combat (Dec 18, 2026)

- Fighting for the anime RPG and Noclip Protocol's weapons (`hearth-rust/hearth-ability`): health, stamina, mana and
  ammo; effects that hit, heal, buff, slow, stun, burn and stack; abilities with costs and cooldowns that say why
  they can't be used; hit boxes on weapons and hurt boxes on bodies (head shots count double); sword combos that
  chain when you press inside the animation's window; guns with a fire rate, a magazine and reloading.
- Put a Fighter on a character in the editor; Level › Abilities and combat edits everything and "Try it" plays the
  combo on a training dummy. Hearth Script and Lua scripts can use abilities and hear every hit.

## 1.0

- First Hearth Engine .deb: the engine SDK built on GitHub, `hearth-engine`, `hearth-engine-editor` and
  `hearth-engine-assets` commands, and a log of every run in `~/O3DE/HearthEngine/logs`.

## The HearthRust gem (Nov 28, 2026)

Hearth Engine's Rust parts in the game, built by cargo as part of the engine (`Gems/HearthRust`, Rust in
`hearth-rust/hearth-ffi`):

- **Hearth Script** component: runs a `.hs` file on an entity (`position()`, `move_to(x, y, z)`, `time()`,
  `send(name, ...)` to the game), fires `start` and `tick(dt)`, reloads within a second of the file being saved
  (the last good version keeps running on a mistake). Script Canvas and Lua: `HearthScriptRequestBus.Fire` /
  `Reload`, and `HearthScriptNotificationBus` (`OnScriptSent`, `OnScriptMistake`, `OnScriptSaid`).
- **Detail Mesh** component: Nanite-style detail for a `.glb`, `.obj` or `.hdetail` model with a standard material.
  The pieces to draw are picked from the camera ten times a second; full detail up close, far fewer triangles far
  away, no cracks. Shows in game mode (Play) for now.
