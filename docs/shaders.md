# Shader packs

The game describes its world. A shader pack turns that into the picture, camera included.
The built-in pack is [shaders/kestrel](../shaders/kestrel). It covers everything from fullbright PvP to ray-traced light.

## Make one

1. Next to the game's saves, make a folder such as `players/shaders/mine`.
2. Copy `pack.json` from the built-in pack into it. Any other file is optional. Kestrel's own takes the place of missing ones.
3. Choose the pack in Settings, Look.

Edited files take effect within a second while the game runs. If a shader doesn't compile, the last working picture stays and the pause menu shows the error. The Original look never uses a pack.

## Settings

`pack.json` defines every settings page. A control is a `slider`, `toggle` or `choice`. `when` hides it until another control has a given value. Presets list the values that differ from the defaults.

Each control is available to every shader as a number with the same name, such as `opt.fog`. Toggles are 0 or 1. Choices are their position in the list.

The renderer reads these itself: `fov`, `hand_fov`, `hand`, `bobbing`, `distance`, `shoulder`, `scale`, `smoothing`, `shadows`, `shadow_detail`, `shadow_range`, `bounce`, `shafts`, `bloom`, `sunlight` and `night`. A pack that leaves one out gets Kestrel's default. For `shadow_detail`, the first choice is 1024 pixels and each further one doubles that.

## Files

| File | What it does |
| --- | --- |
| `materials.json` | Glow, roughness and metal by block number |
| `common.wgsl` | Shared data and helpers: sky color, light levels, rays through the block grid |
| `surface.wgsl` | Records color, direction, roughness and light level of each visible point |
| `shadow.wgsl` | Depth as seen from the sun or moon |
| `bounce.wgsl` | Ray-traced indirect light |
| `air.wgsl` | Light shafts and haze |
| `light.wgsl` | Combines all light, and draws sky, clouds, stars and fog |
| `water.wgsl` | Water and ice |
| `game.wgsl` | Adds what a game drew itself, such as creatures and the hand in the original game |
| `hand.wgsl` | Held item |
| `lens.wgsl` | Smoothing over time, exposure, bloom, tone, blur and sharpening |

The passes and what each one reads are fixed for now. Packs can't add passes or textures yet.

## What the game provides

- The eye: position, direction, first or third person, walking movement, and sprint zoom
- Block numbers and light levels for the loaded blocks: 96 × 256 × 96 in the Rust game, 256 × 256 × 256 in the original. Shaders get the size as `WORLD`. Use `block_at` to read a block safely
- Triangles for terrain, creatures, items, fluids and the held item, with their tiles
- Direction of the sun, world position, time, any fluid around the eye, and how hard it rains
- Whether this is the Overworld, the Nether or the End, how far a blinded player sees, the strength of night vision, and blocks being broken. Shaders read these from `frame.mood` and `frame.cracks`

[crates/render](../crates/render/src/draw.rs) defines this as `Scene`, and as `Given` for a game that shares the drawing. Any game that fills it in can use the renderer.

The Rust game still draws fire, particles, experience orbs, explosions, cracks and the block outline over the finished picture.
