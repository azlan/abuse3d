# Abuse3D

A from-scratch rewrite of **Abuse** (Crack dot Com, 1995/1996) in **Rust + wgpu**, keeping the
original's side-scrolling run-and-gun gameplay while presenting it in **2.5D**: the simulation
stays on a strict 2D plane, but the world is extruded into 3D, the camera is a perspective
side-view, and the characters are real 3D rigs.

This is an independent implementation. No engine code or artwork from the original was reused;
the 1995 game at `../Abuse_2026` was studied for its gameplay model (tile collisions, 360° mouse
aiming, camera behaviour, enemy/weapon feel). Everything here - textures, models, levels, code -
is generated or authored from scratch.

![title](docs/title.png)

![screenshot](docs/screenshot.png)

## Status: playable vertical slice

Implemented:

- **2.5D renderer** (wgpu 31): instanced extruded tile geometry, dynamic primitive meshes,
  perspective side camera, depth buffer, up to 16 point lights, fog, ACES tonemapping, HUD pass.
- **Procedural art**: all 10 material textures are generated at startup (tileable value-noise
  metal, rust, concrete, grating, hazard stripes, organic growth, pipes, neon, background panels,
  console screens). No bitmap assets ship with the game.
- **Three-sector campaign** (`assets/level01.txt` … `level03.txt`) painted by
  `tools/make_levels.py` and validated for reachability: docking wing with catwalks, spike
  hazards, a vertical shaft and upper offices; then a reactor core with a hazard core, ladders,
  security doors and a side lab; finally the hive gate arena against a boss (below). Finishing
  a sector loads the next; finishing the third completes the campaign.
- **Title screen and campaign flow**: start screen (Enter or left click to deploy), sector
  progression, pause menu (keyboard or mouse), F1 FPS/frame-time overlay, F2 SFX and F3 music
  toggles, death and mission-complete states.
- **Player**: 3D alien-hunter rig matching the original protagonist — wild swept-back two-tone
  mane with a leather brow band, heavy brow, deep sockets with glowing amber eyes and mandible
  tusks, violet-black chest armour with layered silver pauldrons, belt and trim, bare tan arms
  with steel bracers, brown cargo trousers with steel knee guards and greaves, dark boots, and
  blue-steel energy weapons. Built from capsule limbs with IK-driven legs/arms, a two-handed
  grip, and dedicated run/jump/crouch/dash/back-view ladder/death poses. Gameplay: run, jump
  (coyote time + jump buffering + short-hop), crouch, dash, ladder climbing, 360° mouse aim,
  four weapons (pistol, shotgun, plasma rifle, arc grenade launcher with area explosions)
  with spread, recoil and ammo, damage with invulnerability, knockback, death and restart.
  Checkpoint pads (c) set the respawn point on death, keeping weapons and ammo.
- **Enemies** (capsule-limb rigs matching the player's construction): alien walkers with
  patrol, ledge/wall detection, line-of-sight, chase and projectile attacks; hovering eye
  drones that seek the player and fire; stationary turrets that charge a visible telegraph
  then fire a three-round burst; hulking brutes with heavy orbs; and a boss brute that fires
  three-way spreads, summons drones, and enrages at half health. Hit reactions, death bursts,
  and drops (brutes/turrets/boss) included.
- **Doors and ladders**: proximity-opened blast doors (contiguous cells open as one unit, never
  closing on the player) and climbable ladders with a dedicated animation state.
- **Combat simulation**: substepped projectiles, tile and entity collisions, sparks, smoke,
  muzzle flashes, dynamic lights, camera shake, hitstop.
- **Sound & music**: fully synthesized SFX (layered voices, filter sweeps and echo tails for
  each weapon, jumps, dashes, doors, pickups, explosions, deaths) plus a seamless 24-second
  dark ambient music loop (Am–F–C–G pads, pulsing bass, arp, soft percussion and a bell motif),
  all generated as PCM at startup and played via `aplay` — no audio assets ship either.
- **Persistence**: campaign progress, volume and mouse sensitivity are saved to
  `~/.config/abuse3d/config.txt` (`$XDG_CONFIG_HOME` respected); adjust volume/sensitivity
  in-game with `F6`–`F9`. Mission-complete screen shows time, kills and a rank.
- **HUD**: health bar, four weapon slots, ammo, dash cooldown, crosshair, damage vignette, and a
  hand-rolled 5x7 bitmap font for weapon/ammo readouts and the title / game-over /
  mission-complete screens.
- **Tests**: tile collision (landing, walls, one-way platforms), level parsing/coordinates/
  line-of-sight, and world integration tests (movement, shooting, projectile damage, exits,
  ladder climbing, door opening, grenade explosions, turret bursts, boss summons/enrage,
  checkpoint respawn, campaign progression through sector 3 to completion, wav synthesis,
  and a 2400-frame randomized session that checks the player never escapes the level).

Not in this slice (good next steps): the original Lisp scripting layer, co-operative/
netplay, and more sectors beyond the current three.

## Build & run

Requires Rust 1.85+ and a Vulkan/GL/Metal/DX12-capable GPU.

```bash
cargo run --release
```

Windowed controls:

| Action | Binding |
|---|---|
| Move | `A` / `D` or arrows |
| Jump | `Space`, `W` or `Up` |
| Crouch | `S` / `Down` |
| Climb ladder | `W` / `S` while on a ladder (`Space` hops off) |
| Aim | Mouse |
| Fire | Left mouse |
| Dash | Right mouse |
| Switch weapon | `Q` / `E`, mouse wheel, `1`–`4` |
| FPS / frame-time overlay | `F1` |
| Toggle sound effects / music | `F2` / `F3` |
| Volume / mouse sensitivity | `F6` / `F7`, `F8` / `F9` |
| Restart (dead / finished) | `R` |
| Pause | `P` / `Esc` (menu clickable with mouse) |
| Deploy from title | `Enter` or left click |
| Fullscreen | `F11` |
| Gamepad | Left stick/D-pad move, right stick aim, `RT` fire, `A` jump, `B`/left trigger dash, `X` switch weapon, Start pause/deploy |

Headless screenshots (no window, useful for CI):

```bash
cargo run -- --screenshot out.png --frames 108
cargo run -- --screenshot level2.png --frames 220 --level 2
cargo run -- --screenshot boss.png --frames 120 --level 3 --at 40,3
cargo run -- --screenshot title.png --frames 0 --overlay title
cargo run -- --screenshot dead.png --frames 108 --overlay dead
cargo run -- --screenshot fps.png --frames 60 --overlay fps
cargo run -- --screenshot door.png --frames 60 --level 2 --at 10,3   # debug teleport
```

Tests:

```bash
cargo test
```

## Architecture

```
src/
  main.rs            entry point: windowed game or headless screenshot
  app.rs             winit 0.30 application, input mapping, fixed-step loop, title/pause,
                     settings + campaign-save persistence
  audio.rs           procedural wav SFX + ambient music loop synthesis, aplay playback
  headless.rs        scripted demo -> offscreen render -> PNG
  gfx/
    renderer.rs      wgpu device/pipelines/buffers, windowed + offscreen backends
    scene.rs         Camera (2.5D), lights, instances, dynamic mesh vertices, HUD quads
    mesh.rs          cube mesh + primitive builder (boxes, spheres, ellipsoids, capsules)
    textures.rs      procedural material texture array
  game/
    world.rs         entity orchestration, combat, doors, camera follow, pickups, exit
    level.rs         ASCII level format, tile queries, line-of-sight
    collision.rs     AABB-vs-tile physics, one-way platforms
    player.rs        movement, ladders, weapons, aiming, damage
    enemy.rs         alien walker and flying drone AI
    character.rs     3D player/enemy rigs built from primitives each frame
    render.rs         world -> render scene (tiles, entities, lights, HUD, title)
    font.rs           5x7 bitmap font
    particles.rs      sparks, bursts, smoke
    input.rs / rng.rs
  shaders/
    world.wgsl       lit instanced tiles + dynamic mesh
    hud.wgsl         screen-space HUD
assets/level01.txt   hand-designed sector 1 (docking wing)
assets/level02.txt   hand-designed sector 2 (reactor core)
assets/level03.txt   hand-designed sector 3 (hive gate boss arena)
tools/make_levels.py level painter / spawn validator
```

Gameplay is simulated at a fixed 120 Hz and is completely decoupled from rendering: the world
produces a scene description, which the renderer consumes. That is what makes the headless
screenshot mode and the logic tests possible.

## Credits

- Original game: Crack dot Com (Jonathan Clark, Dave Taylor, and others); the 1995 source was
  released to the public domain.
- This rewrite: new Rust/wgpu implementation, procedural art and hand-painted levels.

## License

Copyright (C) 2026 azlan

This project is free software: you can redistribute it and/or modify it under the terms of the
GNU General Public License as published by the Free Software Foundation, either version 3 of the
License, or (at your option) any later version. It is distributed in the hope that it will be
useful, but WITHOUT ANY WARRANTY; without even the implied warranty of MERCHANTABILITY or
FITNESS FOR A PARTICULAR PURPOSE. See [LICENSE](LICENSE) for the full text, or
<https://www.gnu.org/licenses/>.
